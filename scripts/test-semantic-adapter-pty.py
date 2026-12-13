#!/usr/bin/env python3
"""PTY: example-counter through the semantic adapter (refs #193 PR3).

HERDR_RTUI_SEMANTIC_ADAPTER=1 routes mod loading through the vendored
herdr-shell headless seam; the Ratatui adapter materializes the
snapshot. Asserts the counter renders in the dock and a real SGR mouse
click on [ +1 ] re-renders with count 1. Coordinates come from a small
VT screen grid fed every PTY chunk (ratatui emits cursor moves + runs,
not frame rows), so the click lands on the rendered button cell.
Writes /tmp/herdr-rtui-semantic-adapter.cast.
"""
import fcntl, json, os, pty, re, select, shutil, struct, subprocess
import sys, tempfile, termios, time, unicodedata

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN = os.path.join(ROOT, "target/debug/herdr-rtui")
CAST = "/tmp/herdr-rtui-semantic-adapter.cast"
COLS, ROWS = 120, 30


class Screen:
    """Minimal VT grid: CSI H/f/A/B/C/D/G/d/J/K, CR/LF, wide glyphs."""

    def __init__(self, cols, rows):
        self.cols, self.rows = cols, rows
        self.grid = [[" "] * cols for _ in range(rows)]
        self.r = self.c = 0
        self.pending = ""

    def resize(self, cols, rows):
        self.cols, self.rows = cols, rows
        self.grid = [[" "] * cols for _ in range(rows)]
        self.r = self.c = 0

    def text(self):
        return "\n".join("".join(row).rstrip() for row in self.grid)

    def find(self, needle):
        for r, row in enumerate(self.grid):
            line = "".join(row)
            idx = line.find(needle)
            if idx >= 0:
                return r, idx
        return None

    def feed(self, chunk):
        s = self.pending + chunk
        self.pending = ""
        i = 0
        while i < len(s):
            ch = s[i]
            if ch == "\x1b":
                if i + 1 >= len(s):
                    self.pending = s[i:]
                    return
                nxt = s[i + 1]
                if nxt == "[":  # CSI ... final byte @-~
                    m = re.match(r"\x1b\[([0-9;?]*)([A-Za-z@`~])", s[i:])
                    if not m:
                        self.pending = s[i:]
                        return
                    params, final = m.groups()
                    self._csi(params, final)
                    i += m.end()
                    continue
                if nxt == "]":  # OSC ... BEL or ST
                    end = s.find("\x07", i)
                    st = s.find("\x1b\\", i)
                    ends = [e for e in (end, st) if e >= 0]
                    if not ends:
                        self.pending = s[i:]
                        return
                    i = min(ends) + (1 if min(ends) == end else 2)
                    continue
                i += 2  # other escapes (charset etc.): skip pair
                continue
            if ch == "\r":
                self.c = 0
            elif ch == "\n":
                self.r = min(self.r + 1, self.rows - 1)
                self.c = 0
            elif ch == "\x08":
                self.c = max(0, self.c - 1)
            elif ch >= " ":
                w = 2 if unicodedata.east_asian_width(ch) in "WF" else 1
                if 0 <= self.r < self.rows and 0 <= self.c < self.cols:
                    self.grid[self.r][self.c] = ch
                    if w == 2 and self.c + 1 < self.cols:
                        self.grid[self.r][self.c + 1] = ""
                self.c += w
            i += 1

    def _csi(self, params, final):
        nums = [int(p) if p else 0 for p in params.lstrip("?").split(";")] \
            if params.strip("?") else []
        n = nums[0] if nums and nums[0] else 1
        if final in "Hf":
            self.r = (nums[0] - 1) if len(nums) > 0 and nums[0] else 0
            self.c = (nums[1] - 1) if len(nums) > 1 and nums[1] else 0
        elif final == "A":
            self.r = max(0, self.r - n)
        elif final == "B":
            self.r = min(self.rows - 1, self.r + n)
        elif final == "C":
            self.c = min(self.cols - 1, self.c + n)
        elif final == "D":
            self.c = max(0, self.c - n)
        elif final == "G":
            self.c = max(0, n - 1)
        elif final == "d":
            self.r = max(0, n - 1)
        elif final == "J":
            mode = nums[0] if nums else 0
            if mode >= 2:
                self.grid = [[" "] * self.cols for _ in range(self.rows)]
            elif mode == 0:
                for cc in range(self.c, self.cols):
                    self.grid[self.r][cc] = " "
                for rr in range(self.r + 1, self.rows):
                    self.grid[rr] = [" "] * self.cols
        elif final == "K":
            mode = nums[0] if nums else 0
            rng = range(self.c, self.cols) if mode == 0 else \
                range(0, self.c + 1) if mode == 1 else range(self.cols)
            for cc in rng:
                self.grid[self.r][cc] = " "
        self.r = max(0, min(self.r, self.rows - 1))
        self.c = max(0, min(self.c, self.cols))


def main():
    if not os.path.exists(BIN):
        print(f"missing {BIN}; cargo build first", file=sys.stderr)
        return 2
    tmp = tempfile.mkdtemp(prefix="hr-semantic-pty-")
    events = []
    started = time.time()
    screen = Screen(COLS, ROWS)
    try:
        home = os.path.join(tmp, "home")
        cfg = os.path.join(home, ".config/herdr-rtui")
        os.makedirs(cfg)
        with open(os.path.join(cfg, "settings.json"), "w") as f:
            json.dump({"sidebar_width": 22}, f)
        work = os.path.join(tmp, "work")
        os.makedirs(work)
        shutil.copy(BIN, os.path.join(work, "herdr-rtui"))
        os.symlink(os.path.join(ROOT, "mods"), os.path.join(work, "mods"))
        env = dict(os.environ)
        for k in list(env):
            if k.startswith("HERDR_") and k.endswith("_HOME"):
                del env[k]
        env.update(HOME=home, XDG_CONFIG_HOME=os.path.join(home, ".config"),
                   TERM="xterm-256color", HERDR_RTUI_SEMANTIC_ADAPTER="1")
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ,
                    struct.pack("HHHH", ROWS, COLS, 0, 0))
        proc = subprocess.Popen(
            ["./herdr-rtui", "--demo", "--mod", "example-counter"],
            cwd=work, env=env, stdin=slave, stdout=slave, stderr=slave,
            close_fds=True)
        os.close(slave)

        def drain(seconds):
            end = time.time() + seconds
            while time.time() < end:
                r, _, _ = select.select([master], [], [], 0.1)
                if not r:
                    continue
                try:
                    chunk = os.read(master, 65536).decode("utf-8", "replace")
                except OSError:
                    break
                if not chunk:
                    break
                events.append([round(time.time() - started, 3), "o", chunk])
                screen.feed(chunk)

        def wait_for(needle, seconds=8):
            end = time.time() + seconds
            while time.time() < end:
                drain(0.25)
                if needle in screen.text():
                    return True
            return needle in screen.text()

        def fail(msg):
            print(f"FAIL: {msg}", file=sys.stderr)
            print(screen.text(), file=sys.stderr)
            return 1

        if not wait_for("counter"):
            return fail("counter title never rendered")
        # Resize round-trip forces a full redraw into the grid.
        for rows in (ROWS + 1, ROWS):
            fcntl.ioctl(master, termios.TIOCSWINSZ,
                        struct.pack("HHHH", rows, COLS, 0, 0))
            screen.resize(COLS, rows)
            drain(0.8)
        text = screen.text()
        for needle in ("counter", "0 click(s) this session", "[ +1 ]",
                       "[ reset ]", "semantic adapter"):
            if needle not in text:
                return fail(f"missing {needle!r} after resize redraw")
        pos = screen.find("[ +1 ]")
        if pos is None:
            return fail("[ +1 ] not in grid")
        row, col = pos
        x, y = col + 3, row + 1  # SGR 1-based; '+' cell inside label
        print(f"clicking [ +1 ] at SGR x={x} y={y}")
        os.write(master, f"\x1b[<0;{x};{y}M".encode())
        drain(0.3)
        os.write(master, f"\x1b[<0;{x};{y}m".encode())
        if not wait_for("1 click(s) this session"):
            return fail("click did not re-render to 1 click(s)")
        if not re.search(r"│1\s*│", screen.text()):
            return fail("count value 1 not rendered")
        os.write(master, b"\x02q")  # prefix+q quits
        drain(0.8)
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            return fail("did not quit on prefix+q")
        print("semantic-adapter PTY ok: counter rendered via seam, "
              "click re-rendered count=1")
        return 0
    finally:
        header = {"version": 2, "width": COLS, "height": ROWS,
                  "timestamp": int(started),
                  "env": {"TERM": "xterm-256color"}}
        with open(CAST, "w") as f:
            f.write(json.dumps(header) + "\n")
            for e in events:
                f.write(json.dumps(e) + "\n")
        print(f"cast: {CAST}")
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
