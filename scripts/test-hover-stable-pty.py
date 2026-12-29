#!/usr/bin/env python3
"""Real-hc PTY evidence for the stable hover tooltip (refs #486).

Drives the real TUI (real hc, isolated session, 100x30)
with SGR mouse moves over the merged-row chrome icons:
  sweep     fast moves across icons: no tooltip flicker
  gap       click the gap cell between two icons: no
            mis-click (click stays exactly 1 cell)
  dwell     hover close x: short label
            `close pane \u00b7 ^B x`, no parenthetical
  drift     1 cell down onto the tooltip box, then to
            the box interior: tooltip stays (bridge)
  boxclick  click on the box: dismissed, no click-
            through (terminal count unchanged)
  grace     leave icon+box: tooltip still there inside
            ~300 ms, gone after; re-enter inside the
            grace: back immediately, no new dwell
  max       zoom view (primary repro): close x flush
            at the top-right edge, dwell/drift/grace
  split     split headers: same drift rules
  still     mouse perfectly still for several seconds
            with pane output flowing: tooltip stays
  keyboard  prefix+? help; typing untouched

Plain PTY = no kitty graphics, so the tooltip here is
the honest glyph+halo fallback, not x3 pixels.
UNVERIFIED: kitty/Rio x3 paint + still-mouse flicker
on a graphics terminal, other outer terminals,
Android touch hover.

Usage: python3 scripts/test-hover-stable-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass.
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
BASE = pathlib.Path("/tmp/rtui-hover-stable")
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
    "HC_SESSION": "hoverstable1",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
    "PS1": "STABLEPROMPT$ ",
}
FAIL = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name
          + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV,
                          capture_output=True, text=True)


def terminals():
    try:
        return json.loads(
            hc("ls", "--json").stdout).get("terminals", [])
    except Exception:
        return []


class Screen:
    """Minimal VT grid: CSI cursor/erase, OSC/APC/DCS skip."""

    def __init__(self, cols, rows):
        self.resize(cols, rows)
        self.pending = ""

    def resize(self, cols, rows):
        self.cols, self.rows = cols, rows
        self.grid = [[" "] * cols for _ in range(rows)]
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
    def __init__(self, cols=100, rows=30):
        self.cols, self.rows = cols, rows
        self.screen = Screen(cols, rows)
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
            ready, _, _ = select.select(
                [self.master], [], [], 0.02)
            if ready:
                try:
                    chunk = os.read(self.master, 65536)
                except OSError:
                    break
                if not chunk:
                    break
                self.screen.feed(
                    chunk.decode("utf-8", "replace"))

    def wait_for(self, text, timeout=8):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if text in self.screen.text():
                return True
            self.drain(0.1)
        return text in self.screen.text()

    def wait_gone(self, text, timeout=8):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if text not in self.screen.text():
                return True
            self.drain(0.1)
        return text not in self.screen.text()

    def send(self, data, sec=0.6):
        os.write(self.master, data)
        self.drain(sec)

    def quit(self):
        try:
            self.send(b"\x02q", 0.5)
            self.proc.wait(timeout=3)
        except Exception:
            self.proc.kill()
        os.close(self.master)


LABEL = "close pane \u00b7 ^B x"

hc("server", "stop")
time.sleep(0.5)
tui = Tui()
check("real hc: shell prompt in pane",
      tui.wait_for("STABLEPROMPT", 15))
check("real hc: one terminal", len(terminals()) == 1,
      f"terminals={len(terminals())}")

# Merged row icons in the tab row (row 1, 1-based):
# flag, stack, split beside, split below, zoom, close
# in fixed slots 2 cells apart.
top = tui.screen.line(0)
idx = max(top.find("\u2691 " + g + " | - \u2197 \u00d7") for g in "\u25a6\u25a4\u25a1")
check("cluster in tab row", idx >= 0, repr(top))
flag_x = idx + 1
beside_x, below_x = flag_x + 4, flag_x + 6
zoom_x, close_x = flag_x + 8, flag_x + 10
icon_y = 1

# Sweep fast across the icons: no tooltip.
for x in (flag_x, flag_x + 2, beside_x, below_x,
          zoom_x, close_x, zoom_x, below_x):
    tui.send(move(x, icon_y), 0.04)
check("sweep: no tooltip flicker",
      "\u00b7 ^B" not in tui.screen.text())

# Gap click between zoom and close clicks neither;
# gap click between the splits splits nothing.
tui.send(move(50, 15), 0.5)
tui.send(click(close_x - 1, icon_y), 0.8)
check("gap click zoom|close: no mis-click",
      len(terminals()) == 1, f"terminals={len(terminals())}")
tui.send(click(beside_x + 1, icon_y), 0.8)
check("gap click beside|below: no mis-click",
      len(terminals()) == 1, f"terminals={len(terminals())}")

# Split beside (exact cell) so close is enabled.
tui.send(click(beside_x, icon_y), 0.5)
deadline = time.time() + 10
while time.time() < deadline and len(terminals()) < 2:
    tui.drain(0.2)
check("click split beside: second real terminal",
      len(terminals()) == 2, f"terminals={len(terminals())}")
tui.drain(1.0)
top = tui.screen.line(0)
idx = top.find("\u2691")
if idx >= 0:
    flag_x = idx + 1
    close_x = flag_x + 10

# Dwell close: short label, parenthetical gone from
# the tooltip (and the status hint is replaced).
tui.send(move(50, 15), 0.6)
tui.send(move(close_x, icon_y), 0.2)
check("dwell: short close label", tui.wait_for(LABEL, 3))
check("dwell: no parenthetical while tooltip shows",
      "terminal keeps running" not in tui.screen.text())

# Drift 1 cell down onto the box, then into the box
# interior far from the icon: tooltip stays.
tui.send(move(close_x, icon_y + 1), 0.7)
check("drift 1 down onto box: tooltip stays",
      LABEL in tui.screen.text())
label_row = next(
    (r for r in range(tui.rows)
     if LABEL in tui.screen.line(r)), None)
box_x = tui.screen.line(label_row).find(LABEL) + 1 \
    if label_row is not None else close_x
tui.send(move(box_x, label_row + 1), 0.7)
check("box interior: tooltip stays",
      LABEL in tui.screen.text())

# Click on the box: dismissed, nothing clicks through.
tui.send(click(box_x, label_row + 1), 0.8)
check("box click: tooltip dismissed",
      LABEL not in tui.screen.text())
check("box click: no click-through",
      len(terminals()) == 2, f"terminals={len(terminals())}")

# Grace: dwell again, leave, still there inside the
# grace, gone after it.
tui.send(move(50, 15), 0.6)
tui.send(move(close_x, icon_y), 0.2)
check("re-hover: tooltip back", tui.wait_for(LABEL, 3))
tui.send(move(50, 15), 0.1)
check("grace: tooltip survives leaving briefly",
      LABEL in tui.screen.text())
check("grace: tooltip gone after ~300ms",
      tui.wait_gone(LABEL, 3))

# Re-enter inside the grace: back with no new dwell
# (checked well inside the 350ms dwell window).
tui.send(move(close_x, icon_y), 0.2)
check("dwell again", tui.wait_for(LABEL, 3))
tui.send(move(50, 15), 0.1)
tui.send(move(close_x, icon_y), 0.15)
check("re-enter in grace: tooltip immediate",
      LABEL in tui.screen.text())

# Still mouse, output flowing: start a ticker in the
# pane, hover close, sample for several seconds.
tui.send(move(50, 15), 0.6)
tui.send(b"for i in $(seq 1 80); do echo TICK$i; "
         b"sleep 0.1; done\r", 0.8)
tui.send(move(close_x, icon_y), 0.2)
check("still: tooltip up", tui.wait_for(LABEL, 3))
still_ok = True
ticks = set()
for _ in range(8):
    tui.drain(0.5)
    still_ok = still_ok and LABEL in tui.screen.text()
    ticks.update(re.findall(r"TICK(\d+)", tui.screen.text()))
check("still: tooltip stable 4s, mouse unmoved", still_ok)
check("still: pane output kept flowing", len(ticks) >= 3,
      f"ticks={sorted(ticks, key=int)[:3]}.."
      f"{sorted(ticks, key=int)[-3:] if ticks else []}")
tui.send(b"\x03", 0.8)

# Max/zoom view (primary repro): close x flush at the
# top-right edge, nowhere to drift but off it.
tui.send(move(50, 15), 0.6)
tui.send(b"\x02z", 1.0)
zoom_row = next(
    (r for r in range(4)
     if "\u2197" in tui.screen.line(r)
     and tui.screen.line(r).rstrip().endswith("\u00d7")), None)
check("max: header icons found", zoom_row is not None,
      repr([tui.screen.line(r) for r in range(3)]))
if zoom_row is not None:
    zline = tui.screen.line(zoom_row)
    check("max: close flush at right edge",
          zline.rstrip().endswith("\u00d7")
          and len(zline.rstrip()) == 100, repr(zline))
    zy = zoom_row + 1
    tui.send(move(100, zy), 0.2)
    check("max: dwell short label", tui.wait_for(LABEL, 3))
    tui.send(move(100, zy + 1), 0.7)
    check("max: drift 1 down onto box stays",
          LABEL in tui.screen.text())
    zlabel_row = next(
        (r for r in range(tui.rows)
         if LABEL in tui.screen.line(r)), None)
    zbox_x = tui.screen.line(zlabel_row).find(LABEL) + 1
    tui.send(move(zbox_x, zlabel_row + 1), 0.7)
    check("max: box interior stays",
          LABEL in tui.screen.text())
    tui.send(move(50, 15), 0.1)
    check("max: grace survives leaving briefly",
          LABEL in tui.screen.text())
    tui.send(move(100, zy), 0.15)
    check("max: re-enter in grace immediate",
          LABEL in tui.screen.text())
    tui.send(move(50, 15), 0.8)
    check("max: gone after grace",
          LABEL not in tui.screen.text())
tui.send(b"\x02z", 1.0)

# Split view: stack off, per-pane headers return;
# rightmost close flush right, same drift rules.
tui.send(b"\x02S", 1.0)
split_row = next(
    (r for r in range(6)
     if tui.screen.line(r).rstrip().endswith("\u00d7")
     and len(tui.screen.line(r).rstrip()) == 100), None)
check("split: header close flush right",
      split_row is not None,
      repr([tui.screen.line(r) for r in range(4)]))
if split_row is not None:
    sy = split_row + 1
    tui.send(move(50, 15), 0.6)
    tui.send(move(100, sy), 0.2)
    check("split: dwell short label", tui.wait_for(LABEL, 3))
    tui.send(move(100, sy + 1), 0.7)
    check("split: drift 1 down onto box stays",
          LABEL in tui.screen.text())
    tui.send(move(50, 15), 0.8)
    check("split: gone after grace",
          LABEL not in tui.screen.text())
tui.send(b"\x02S", 0.8)

# Keyboard unchanged: help opens, typing works.
tui.send(move(50, 15), 0.6)
tui.send(b"\x02?", 0.8)
check("keyboard: prefix+? help",
      "help" in tui.screen.text().lower())
tui.send(b"\x1b", 0.5)
tui.send(b"echo STABLE-$((40+6))\r", 0.5)
check("typing: reaches the shell",
      tui.wait_for("STABLE-46", 5))

tui.quit()
hc("server", "stop")
print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
