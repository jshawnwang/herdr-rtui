#!/usr/bin/env python3
"""Real-hc PTY evidence for tab-bar overflow (refs #646).

16 dead pinned tabs + main against a real hc: widths
60/80/100 show a +N overflow marker (never silently
dropped tabs) with main identity + active flag intact;
hovering a folded pin names it unavailable; clicking
+N opens the menu listing every tab as a switch row;
j-ing past 9 and Enter switches to that tab. Optional
--cast PATH writes an asciicast v2 of the 100-col run.

Usage: python3 scripts/test-tab-overflow-pty.py <rtui-bin> <hc-bin> [--cast PATH]
Exit 0 = all pass. UNVERIFIED: Android/macOS/Windows,
kitty x3 tooltip pixels (plain PTY fallback here).
"""
import fcntl
import json
import os
import pathlib
import pty
import re
import select
import shutil
import struct
import subprocess
import sys
import termios
import time
import unicodedata

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
CAST = None
if "--cast" in sys.argv:
    CAST = pathlib.Path(sys.argv[sys.argv.index("--cast") + 1])
BASE = pathlib.Path("/tmp/rtui-tab-overflow")
shutil.rmtree(BASE, ignore_errors=True)
for d in ("home", "rt", "state", "cfg/herdr-rtui", "cache", "proj"):
    (BASE / d).mkdir(parents=True)
# 16 pinned tabs whose panes are gone: honest dead pins,
# folded labels, main stays active. Real hc still runs
# the main shell pane.
pins = [
    {"machine": "local", "space": "alpha",
     "address": f"t{90 + n}", "name": f"pane{n:02d}"}
    for n in range(1, 17)
]
(BASE / "cfg/herdr-rtui/settings.json").write_text(
    json.dumps({"pinned_tabs": pins}))
ENV = {
    **os.environ,
    "HOME": str(BASE / "home"),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "taboverflow1",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
    "PS1": "OVERFLOWPROMPT$ ",
}
FAIL = []
CAST_EVENTS = []
CAST_T0 = None


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail and not ok else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV, capture_output=True, text=True)


def terminals():
    try:
        return json.loads(hc("ls", "--json").stdout).get("terminals", [])
    except Exception:
        return []


class Screen:
    """Minimal VT grid: CSI cursor/erase, OSC/APC/DCS skip."""

    def __init__(self, cols, rows):
        self.resize(cols, rows)
        self.pending = ""

    def resize(self, cols, rows):
        # Preserve overlapping cells: the app diff-redraws
        # on resize, a cleared grid would lose unchanged
        # rows the app does not repaint.
        old = getattr(self, "grid", [])
        self.cols, self.rows = cols, rows
        self.grid = [
            (old[r][:cols] + [" "] * cols)[:cols]
            if r < len(old) else [" "] * cols
            for r in range(rows)
        ]
        self.r = self.c = 0

    def line(self, r):
        return "".join(self.grid[r]).rstrip()

    def text(self):
        return "\n".join(self.line(r) for r in range(self.rows))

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
                if nxt == "[":
                    m = re.match(r"\x1b\[([0-9;?<>]*)([A-Za-z@`~])", s[i:])
                    if not m:
                        self.pending = s[i:]
                        return
                    self._csi(m.group(1), m.group(2))
                    i += m.end()
                    continue
                if nxt in "]_P":
                    end = s.find("\x07", i) if nxt == "]" else -1
                    st = s.find("\x1b\\", i)
                    ends = [e for e in (end, st) if e >= 0]
                    if not ends:
                        self.pending = s[i:]
                        return
                    i = min(ends) + (1 if min(ends) == end else 2)
                    continue
                i += 2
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
        clean = params.lstrip("?<>")
        nums = [int(p) if p else 0 for p in clean.split(";")] if clean else []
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


def move(x, y):
    return f"\x1b[<35;{x};{y}M".encode()


def click(x, y):
    return f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode()


class Tui:
    def __init__(self, cols=123, rows=30):
        self.cols, self.rows = cols, rows
        self.screen = Screen(cols, rows)
        self.raw = b""
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ,
                    struct.pack("HHHH", rows, cols, 0, 0))
        self.proc = subprocess.Popen(
            [BIN, "--hc-path", HC],
            stdin=slave, stdout=slave, stderr=slave,
            env=ENV, cwd=str(BASE / "proj"), close_fds=True)
        os.close(slave)
        self.drain(2.5)

    def drain(self, sec):
        global CAST_T0
        end = time.time() + sec
        while time.time() < end:
            ready, _, _ = select.select([self.master], [], [], 0.05)
            if ready:
                try:
                    chunk = os.read(self.master, 65536)
                except OSError:
                    break
                if not chunk:
                    break
                self.raw += chunk
                if CAST is not None and self.cols == 100:
                    if CAST_T0 is None:
                        CAST_T0 = time.time()
                    CAST_EVENTS.append(
                        [round(time.time() - CAST_T0, 3), "o",
                         chunk.decode("utf-8", "replace")])
                self.screen.feed(chunk.decode("utf-8", "replace"))

    def wait_for(self, text, timeout=8):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if text in self.screen.text():
                return True
            self.drain(0.15)
        return text in self.screen.text()

    def send(self, data, sec=1.0):
        os.write(self.master, data)
        self.drain(sec)

    def resize(self, cols, rows=30):
        # Rows+1 then back: a resize forces a full redraw,
        # so the emulator grid sees the whole new frame
        # instead of a diff against the old width.
        for r in (rows + 1, rows):
            self.cols, self.rows = cols, r
            fcntl.ioctl(self.master, termios.TIOCSWINSZ,
                        struct.pack("HHHH", r, cols, 0, 0))
            self.screen.resize(cols, r)
            self.drain(0.9)

    def quit(self):
        try:
            self.send(b"\x02q", 0.5)
            self.proc.wait(timeout=3)
        except Exception:
            self.proc.kill()
        os.close(self.master)



hc("server", "stop")
time.sleep(0.5)
tui = None
for width in (60, 80, 100):
    tui = Tui(cols=width)
    check(f"{width} real hc shell", tui.wait_for("OVERFLOWPROMPT", 15),
          tui.screen.text()[-300:])
    top = tui.screen.line(0)
    m = re.search(r"\+(\d+)", top)
    check(f"{width} +N overflow marker", m is not None, top)
    check(f"{width} main identity + flag intact",
          "⚑" in top and "·local·" in top, top)
    check(f"{width} active main not windowed out",
          "●" in top, top)
    if width != 100:
        tui.quit()

# 100 cols: hover a folded dead pin, click +N, menu rows,
# switch past 9.
top = tui.screen.line(0)
pin_x = top.find("1lp")
check("folded dead pin label 1lp", pin_x >= 0, top)
if pin_x >= 0:
    tui.send(move(50, 10), 0.3)
    tui.send(move(pin_x + 1, 1), 0.2)
    tui.send(move(pin_x + 2, 1), 0.6)
    check("hover folded pin names unavailable",
          tui.wait_for("unavailable", 5), tui.screen.text()[-400:])
    tui.send(move(50, 10), 0.4)
top = tui.screen.line(0)
m = re.search(r"\+(\d+)", top)
check("marker still there before click", m is not None, top)
if m:
    tui.send(click(m.start() + 1, 1), 1.0)
    text = tui.screen.text()
    check("click +N opens menu tab rows",
          "tab: local·pane01" in text and "unavailable" in text,
          text[-600:])
    # Menu opened on first tab row; j to tab 11 (past 9).
    for _ in range(10):
        tui.send(b"j", 0.25)
    text = tui.screen.text()
    check("menu windows to past-9 row",
          "pane11" in text, text[-600:])
    tui.send(b"\r", 1.2)
    top = tui.screen.line(0)
    check("Enter switches to past-9 tab (active, flagged)",
          "⚑" in top and ("11lp" in top or "pane11" in tui.screen.text()),
          top + " || " + tui.screen.text()[-300:])
    # Dead-pin view drops the merged cluster, so all
    # folded pins may fit again — marker only while
    # tabs are actually hidden; active tab must show.
    check("active past-9 tab visible after switch",
          "11lp" in top and "·local·" in top, top)
tui.quit()
hc("server", "stop")
if CAST is not None and CAST_EVENTS:
    CAST.parent.mkdir(parents=True, exist_ok=True)
    with CAST.open("w") as f:
        f.write(json.dumps({
            "version": 2, "width": 100, "height": 30,
            "timestamp": int(time.time()),
            "title": "herdr-rtui tab overflow +N / menu rows (refs #646, real hc)",
            "env": {"TERM": "xterm-256color"},
        }) + "\n")
        for ev in CAST_EVENTS:
            f.write(json.dumps(ev) + "\n")
    print(f"cast: {CAST} ({len(CAST_EVENTS)} events)")
print(f"{'FAIL' if FAIL else 'PASS'} tab-overflow-646: {FAIL or 'all'}")
sys.exit(1 if FAIL else 0)
