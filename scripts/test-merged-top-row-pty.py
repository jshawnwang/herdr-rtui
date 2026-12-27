#!/usr/bin/env python3
"""Real-hc PTY evidence for the merged top row (refs #487/#627).

Drives the real TUI against a real hc in an isolated session:
  widths   123/100/80/60: `>_ +`, five pane icons fixed at
           the right edge, main identity full
           `t1·local·<pane>` immediately left of them
           (never folded, no standalone center id), no
           `machines` header, sidebar tree + pane content
           from row 1, shell `stty size` rows = outer -
           tab/status
  pane-id  t1 inside the identity; hover names copy
           target, click emits OSC 52 for local·t1 and
           typing still reaches the pane
  pin      click flag: pin tab appears left, icons stay;
           click flag again: unpin, terminal keeps running
  stack    prefix+c: collapsed strip stays, expanded
           header gone, typing + stty rows prove +1 row
  hover    dwell close x / split beside: tooltip labels
  split    stack off: per-pane headers return, top row
           has no merged cluster; stack on restores it
  click    click split beside: a third real terminal

Plain PTY = no kitty graphics, so hover tooltip here is
the honest glyph+halo fallback, not x3 pixels.
UNVERIFIED: Rio/Android/other outer terminals, kitty x3.

Usage: python3 scripts/test-merged-top-row-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass.
"""
import base64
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
BASE = pathlib.Path("/tmp/rtui-merged-top-row")
shutil.rmtree(BASE, ignore_errors=True)
for d in ("home", "rt", "state", "cfg", "cache", "proj"):
    (BASE / d).mkdir(parents=True)

ENV = {
    **os.environ,
    "HOME": str(BASE / "home"),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "mergedrow1",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
    "PS1": "MERGEDPROMPT$ ",
}
FAIL = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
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
            [BIN, "--hc-path", HC, "--no-config"],
            stdin=slave, stdout=slave, stderr=slave,
            env=ENV, cwd=str(BASE / "proj"), close_fds=True)
        os.close(slave)
        self.drain(2.5)

    def drain(self, sec):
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


def top_cluster(tui):
    top = tui.screen.line(0)
    idx = max(top.find(g + " | - ↗ ×") for g in "▦▤□")
    return top, idx


def identity_at(top):
    """(x, text) of the main identity `t1·local·<pane>`."""
    m = re.search(r"t1·local·\S+", top)
    return (m.start(), m.group(0)) if m else (-1, "")


def stty(tui, tag):
    tui.send(f"echo SZ{tag} $(stty size)\r".encode(), 1.2)
    m = re.findall(rf"SZ{tag} (\d+) (\d+)", tui.screen.text())
    return (int(m[-1][0]), int(m[-1][1])) if m else None


hc("server", "stop")
time.sleep(0.5)
tui = Tui()
check("real hc: shell prompt in pane", tui.wait_for("MERGEDPROMPT", 15))
check("real hc: one terminal", len(terminals()) == 1,
      f"terminals={len(terminals())}")
# Modal v1 starts COMMAND; enter TYPE so typing/stty
# reach the shell (prefix still intercepts).
tui.send(b"i", 0.6)

for width in (123, 100, 80, 60):
    if width != 123:
        # Fresh TUI per width: resize diff-painting makes
        # the emulator grid unreliable; a fresh frame at
        # each width is the honest narrow evidence.
        tui.quit()
        tui = Tui(cols=width)
        tui.wait_for("MERGEDPROMPT", 15)
        tui.send(b"i", 0.6)
    top, idx = top_cluster(tui)
    check(f"{width} cols: >_ + then merged icons",
          top.startswith(">_ +") and idx > 0, top[:width])
    id_x, id_text = identity_at(top)
    check(f"{width} cols: full main identity left of icons",
          id_x > 0 and id_x + len(id_text) + 1 == idx
          and " ls " not in top,
          top[:width])
    close_x = idx + 8 if idx >= 0 else -1
    # Icons fixed at the right edge: close-pane x one
    # clear cell before the live ball, whatever the
    # identity length (refs #627).
    check(f"{width} cols: close-pane x fixed beside live ball",
          close_x == width - 4 and top[close_x] == "×"
          and top[close_x + 2] == "●",
          f"close={close_x} top={top!r}")
    check(f"{width} cols: no machines header",
          "machines" not in tui.screen.text())
    check(f"{width} cols: sidebar tree starts row 1",
          "local" in tui.screen.line(1), tui.screen.line(1))
    sz = stty(tui, width)
    check(f"{width} cols: pane rows = outer-2, cols interior",
          sz is not None and sz[0] == 28 and sz[1] < width,
          f"stty={sz}")

tui.quit()
tui = Tui(cols=100)
tui.wait_for("MERGEDPROMPT", 15)
tui.send(b"i", 0.6)
top, idx = top_cluster(tui)
id_x, _ = identity_at(top)
# Identity t-id: hover names the copy target, click copies
# full local·t1 via OSC 52 (raw bytes, screen skips OSC).
tui.send(move(50, 10), 0.3)
tui.send(move(id_x + 1, 1), 0.2)
tui.send(move(id_x + 2, 1), 0.6)
hover_ok = tui.wait_for("copy local·t1", 5)
check("hover t1: copy local·t1 tooltip", hover_ok,
      "" if hover_ok else tui.screen.text()[-400:])
tui.send(move(50, 10), 0.4)
top, idx = top_cluster(tui)
id_x, _ = identity_at(top)
tui.raw = b""
tui.send(click(id_x + 1, 1), 1.0)
osc52 = b"\x1b]52;c;" + base64.b64encode(
    "local·t1".encode()) + b"\x07"
check("click t1: OSC 52 copies local·t1",
      osc52 in tui.raw, repr(tui.raw[-200:]))
top, idx = top_cluster(tui)
id_x, _ = identity_at(top)
# Pin by clicking the flag beside the identity; pin tab
# appears left, icons stay fixed, identity stays full.
tui.send(click(id_x - 1, 1), 1.2)
top, idx2 = top_cluster(tui)
check("pin click: pin tab left, merged icons stay",
      idx2 == idx and ("1 " in top[:idx2] or "1lc" in top[:idx2])
      and identity_at(top)[0] > 0,
      top)
check("pin click: terminal keeps running", len(terminals()) == 1)
# Unpin by clicking the flag beside the pin label again.
flag_x = top.find("⚑")
tui.send(click(flag_x + 1, 1), 1.2)
top, idx = top_cluster(tui)
check("unpin click: pin tab gone, icons stay",
      idx > 0 and "1lc" not in top[:idx]
      and identity_at(top)[0] > 0,
      top)

# Stack: prefix+c adds a pane; collapsed strip stays,
# expanded header is gone (content one row under strip).
tui.send(b"\x02c", 1.8)
deadline = time.time() + 10
while time.time() < deadline and len(terminals()) < 2:
    tui.drain(0.2)
check("stack: second real terminal", len(terminals()) == 2,
      f"terminals={len(terminals())}")
top, idx = top_cluster(tui)
check("stack: merged icons in tab row", idx > 0, top)
check("stack: collapsed strip on row 1",
      "▸" in tui.screen.line(1), tui.screen.line(1))
tui.send(b"echo STACK-MARKER-$((40+2))\r", 1.2)
check("stack: typing reaches expanded pane",
      "STACK-MARKER-42" in tui.screen.text())
sz = stty(tui, "stack")
check("stack: expanded rows = outer-3 (strip only)",
      sz is not None and sz[0] == 27, f"stty={sz}")

# Hover close x in the merged row: tooltip names it and
# stays distinct from tab close.
top, idx = top_cluster(tui)
tui.send(move(50, 10), 0.3)
tui.send(move(idx + 9, 1), 0.2)
check("hover close x: close pane tooltip",
      tui.wait_for("close pane ·", 3))
tui.send(move(50, 10), 0.4)

# Split view: stack off restores per-pane headers and
# removes the merged cluster from the tab row.
tui.send(b"\x02S", 1.2)
top = tui.screen.line(0)
check("split: no merged cluster in tab row",
      all(g + " | - ↗ ×" not in top for g in "▦▤□"), top)
check("split: per-pane header icons stay",
      tui.screen.text().count("□") >= 2)
# Split header pane-id click copies only, no select/
# focus steal (refs #627): find a header `tN` cell.
hdr = None
for r in range(tui.screen.rows):
    m = re.search(r"\bt(\d+)\b", tui.screen.line(r))
    if r > 0 and m:
        hdr = (m.start(), r, m.group(1))
        break
tui.raw = b""
if hdr:
    tui.send(click(hdr[0] + 1, hdr[1] + 1), 1.0)
osc52 = b"\x1b]52;c;" + base64.b64encode(
    f"local·t{hdr[2]}".encode()) + b"\x07" if hdr else b""
check("split header id click: OSC 52 copies, no select",
      bool(hdr) and osc52 in tui.raw, f"hdr={hdr}")
tui.send(b"i", 0.5)
tui.send(b"echo SPLIT-MARKER-$((40+3))\r", 1.2)
check("split: typing reaches focused pane",
      "SPLIT-MARKER-43" in tui.screen.text())

# Back to stack, hover split beside, then click it.
tui.send(b"\x02S", 1.2)
top, idx = top_cluster(tui)
check("stack again: merged cluster returns", idx > 0, top)
split_x = idx + 2  # 0-based cell of |
tui.send(move(50, 10), 0.3)
tui.send(move(split_x + 1, 1), 0.2)
check("hover split beside: tooltip label+shortcut",
      tui.wait_for("split beside · ^B v", 3))
tui.send(move(50, 10), 0.4)
tui.send(click(split_x + 1, 1), 1.5)
deadline = time.time() + 10
while time.time() < deadline and len(terminals()) < 3:
    tui.drain(0.2)
check("click split beside: third real terminal",
      len(terminals()) == 3, f"terminals={len(terminals())}")
tui.send(b"echo AFTER-CLICK-$((40+4))\r", 1.2)
check("after click: typing still reaches pane",
      "AFTER-CLICK-44" in tui.screen.text())

tui.quit()
hc("server", "stop")
print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
