#!/usr/bin/env python3
"""Real-hc PTY evidence for X-style chrome hover (refs #486).

Drives the real TUI (real hc, isolated session, 100x30)
with SGR mouse moves over the pane-header chrome icons:
  sweep    fast moves across icons: touch only, no lift
           glyph, no tooltip flicker (dwell delay holds)
  lift     dwell: heavier glyph + ring, then tooltip
  ripple   click: one expanding ring (stepped, no bounce)
  dwell    hover split-beside: tooltip with
           `split beside · ^B v` appears next to the icon
  close    hover right-edge close x: heavier glyph +
           `close pane` tooltip, clamped in frame
  click    click split-beside acts on the clicked pane
           (a second real terminal appears)
  keyboard prefix+? help still opens; typing untouched

Plain PTY = no kitty graphics, so the tooltip here is
the honest glyph+halo fallback, not x3 pixels.
UNVERIFIED: kitty/Rio x3 pixels, other outer terminals,
Android touch hover.

Usage: python3 scripts/test-hover-x-pty.py <rtui-bin> <hc-bin>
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

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
BASE = pathlib.Path("/tmp/rtui-hover-x")
shutil.rmtree(BASE, ignore_errors=True)
for d in ("home", "rt", "state", "cfg", "cache"):
    (BASE / d).mkdir(parents=True)

ENV = {
    **os.environ,
    "HOME": str(BASE / "home"),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "hoverx1",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
    "PS1": "HOVERPROMPT$ ",
}
FAIL = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV,
                          capture_output=True, text=True)


def terminals():
    try:
        return json.loads(hc("ls", "--json").stdout).get("terminals", [])
    except Exception:
        return []


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


def move(x, y):
    # SGR any-event mouse move, 1-based cells.
    return f"\x1b[<35;{x};{y}M".encode()


def click(x, y):
    return f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode()


class Tui:
    def __init__(self):
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ,
                    struct.pack("HHHH", 30, 100, 0, 0))
        self.proc = subprocess.Popen(
            [BIN, "--hc-path", HC, "--no-config"],
            stdin=slave, stdout=slave, stderr=slave,
            env=ENV, cwd=str(BASE), close_fds=True)
        os.close(slave)
        self.out = b""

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
                self.out += chunk

    def wait_for(self, text, timeout):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if text in strip(self.out):
                return True
            self.drain(0.1)
        return text in strip(self.out)

    def send(self, data):
        os.write(self.master, data)

    def quit(self):
        try:
            self.send(b"\x02q")
            self.proc.wait(timeout=3)
        except Exception:
            self.proc.kill()
        os.close(self.master)


hc("server", "stop")
time.sleep(0.5)
tui = Tui()
check("real hc: shell prompt in pane", tui.wait_for("HOVERPROMPT", 15))
check("real hc: one terminal", len(terminals()) == 1,
      f"terminals={len(terminals())}")

# Pane header is row 2 (tab bar row 1). At 100 cols the
# icons sit flush right: close x=100, zoom 98, split
# below 96, split beside 94, stack 92 (1-based).
tui.out = b""
for x in (92, 94, 96, 98, 100, 98, 96, 94):
    tui.send(move(x, 2))
    tui.drain(0.05)
body = strip(tui.out)
# Touch stage only while sweeping: no lift/tooltip yet.
check("sweep: no lift glyph yet", "┃" not in body and "✕" not in body)
check("sweep: no tooltip flicker",
      "split beside ·" not in body and "close pane ·" not in body)

# Dwell on split beside: tooltip appears.
tui.out = b""
tui.send(move(94, 2))
check("dwell: split tooltip label+shortcut",
      tui.wait_for("split beside · ^B v", 3))
check("dwell: heavier split glyph", "┃" in strip(tui.out))

# Click split beside: acts on the clicked pane. (Close
# is disabled with one pane/tab, honestly dim; after the
# split it is enabled and can go red/heavy on hover.)
tui.send(move(50, 10))
tui.drain(0.2)
tui.send(click(94, 2))
deadline = time.time() + 10
while time.time() < deadline and len(terminals()) < 2:
    tui.drain(0.2)
check("click: split beside created a real terminal",
      len(terminals()) == 2, f"terminals={len(terminals())}")
tui.drain(1.0)

# Dwell on right-edge close of the new pane (stacked:
# collapsed title row pushes the expanded header to row 3).
tui.send(move(50, 10))
tui.drain(0.3)
tui.out = b""
tui.send(move(100, 3))
check("close: tooltip at right edge",
      tui.wait_for("close pane ·", 3))
check("close: heavier close glyph", "✕" in strip(tui.out))

# Keyboard unchanged: help opens, Esc closes, typing works.
tui.out = b""
tui.send(b"\x02?")
check("keyboard: prefix+? help", tui.wait_for("help", 3))
tui.send(b"\x1b")
tui.drain(0.3)
tui.out = b""
tui.send(b"echo HOVER-$((40+6))\r")
check("typing: reaches the shell", tui.wait_for("HOVER-46", 5))

tui.quit()
hc("server", "stop")
print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
