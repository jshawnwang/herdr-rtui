#!/usr/bin/env python3
"""Real-hc PTY evidence for the DBG overlay (refs #470).

Drives herdr-rtui in a PTY against a real hc:
  start          no DBG panel (zero normal-mode cells)
  prefix+Shift+d panel: live hc, home-masked socket,
                 events/reconnects, last event, reloads/
                 timers, act, measured draws/s+frame ms,
                 version, term/pane size
  typing open    captured, never reaches the pane shell
  Esc            closes; typing reaches the pane again
  menu Enter     debug overlay row opens it
  click outside  closes it
  toggle again   prefix+Shift+d closes it
  60 cols        panel narrows, fps row drops
  settings       "debug_overlay": true starts it on

Usage: python3 scripts/test-debug-overlay-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. UNVERIFIED: other outer terminals, Android,
remote-machine panes.
"""
import fcntl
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
BASE = pathlib.Path("/tmp/rtui-debug-overlay")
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
    "HC_SESSION": "dbgoverlay1",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV, capture_output=True, text=True)


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


r = hc("run", "--bg", "--name", "shell", "--cwd", str(BASE / "proj"), "/bin/sh")
check("seed shell", r.returncode == 0, r.stderr.strip())
time.sleep(1)


class Tui:
    def __init__(self, cols=100, rows=30):
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.proc = subprocess.Popen(
            [BIN, "--hc-path", HC], stdin=slave, stdout=slave, stderr=slave,
            env=ENV, cwd=str(BASE / "proj"), close_fds=True)
        os.close(slave)
        self.out = b""
        self.drain(2.5)

    def drain(self, sec=0.8):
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

    def send(self, data, sec=1.2):
        self.out = b""
        os.write(self.master, data)
        self.drain(sec)
        return strip(self.out)

    def resize(self, cols, rows):
        fcntl.ioctl(self.master, termios.TIOCSWINSZ,
                    struct.pack("HHHH", rows, cols, 0, 0))
        self.out = b""
        self.drain(1.2)
        return strip(self.out)

    def quit(self):
        self.send(b"\x02q", 0.5)
        try:
            self.proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            self.proc.kill()
        os.close(self.master)


tui = Tui()
frame = strip(tui.out)
check("start: no DBG panel", "DBG" not in frame)

frame = tui.send(b"\x02D", 1.5)
check("prefix+Shift+d opens DBG", "DBG" in frame)
check("hc live field", "live" in frame)
check("socket home-masked", ".sock" in frame and str(BASE / "home") not in frame,
      frame[frame.find("sock"):frame.find("sock") + 60] if "sock" in frame else "")
check("events + reconnects", "reconnects" in frame)
check("last event row", "last" in frame)
check("reloads/timers", "reloads" in frame and "timers" in frame)
check("act row", "act" in frame)
check("measured fps", "draws/s" in frame and "frame" in frame)
check("version row", "ver" in frame)
check("size term vs pane", "term 100" in frame and "pane" in frame)

frame = tui.send(b"echo SHOULD_NOT_RUN\r", 1.2)
check("typing captured while open", "SHOULD_NOT_RUN" not in frame)

frame = tui.send(b"\x1b", 1.2)
esc_off = "debug overlay off" in frame
frame = tui.send(b"echo MARKER_AFTER_CLOSE\r", 1.5)
check("Esc closes", esc_off or "MARKER_AFTER_CLOSE" in frame)
check("typing reaches pane after close", "MARKER_AFTER_CLOSE" in frame)

# Menu route: prefix+=, j to the debug overlay row, Enter.
frame = tui.send(b"\x02=", 1.2)
check("menu lists debug overlay", "debug overlay" in frame)
tui.send(b"j" * 16, 0.8)
frame = tui.send(b"\r", 1.5)
check("menu Enter opens DBG", "DBG" in frame)

# Click outside (bottom-left, clear of the panel) closes; typing then
# reaching the pane is the proof if the status text was overwritten.
frame = tui.send(b"\x1b[<0;5;28M\x1b[<0;5;28m", 1.2)
click_off = "debug overlay off" in frame
frame = tui.send(b"echo MARKER_AFTER_CLICK\r", 1.5)
check("click outside closes", click_off or "MARKER_AFTER_CLICK" in frame)

# Toggle chord closes too.
tui.send(b"\x02D", 1.2)
frame = tui.send(b"\x02D", 1.2)
check("toggle chord closes", "debug overlay off" in frame)

# 60 cols: panel narrows, fps row drops first.
tui.resize(60, 24)
frame = tui.send(b"\x02D", 1.5)
check("60 cols panel opens", "DBG" in frame)
check("60 cols fps dropped", "draws/s" not in frame)
tui.send(b"\x1b", 0.8)
tui.quit()

# Settings: debug_overlay true starts it on.
rtui_home = BASE / "cfg" / "herdr-rtui"
rtui_home.mkdir(parents=True, exist_ok=True)
(rtui_home / "settings.json").write_text('{"debug_overlay": true}\n')
tui = Tui()
frame = strip(tui.out)
check("settings debug_overlay starts on", "DBG" in frame)
frame = tui.send(b"\x1b", 1.2)
check("settings-on Esc closes", "debug overlay off" in frame)
tui.quit()

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
