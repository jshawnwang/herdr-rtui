#!/usr/bin/env python3
"""Real-hc PTY evidence for split mouse resize (#300 slice 1).

Usage:
  python3 scripts/test-split-resize-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session; real hc + sh.
Sidebar hidden, stack off: prefix+v splits, hover the
divider (vivid + status hint), drag it +20 cols (live
feedback names sizes), release keeps, drag far left
clamps at 8 wide with feedback, stack view hints that
resize lives in split view. A cast is written to
/tmp/herdr-rtui-split-resize.cast.
"""
import fcntl
import json
import os
import pathlib
import pty
import re
import select
import shutil
import signal
import struct
import subprocess
import sys
import termios
import time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
BASE = pathlib.Path("/tmp/rtui-split300")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
ALPHA = BASE / "alpha"
for d in (HOME / ".config/herdr-rtui", ALPHA, BASE / "rt",
          BASE / "state", BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
(HOME / ".config/herdr-rtui/settings.json").write_text(json.dumps(
    {"show_sidebar": False, "stack_default": False, "motion": False}))
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(HOME / ".config"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "split300",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []
CAST = pathlib.Path("/tmp/herdr-rtui-split-resize.cast")
cast_events = []
started = time.time()


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name +
          (f" {detail}" if detail and not ok else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV,
                          capture_output=True, text=True)


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


def mouse(kind, x, y):
    # SGR mouse, 1-based cells: 0 down, 32 drag, 35 move.
    end = "m" if kind == "up" else "M"
    code = {"down": 0, "up": 0, "drag": 32, "move": 35}[kind]
    return f"\x1b[<{code};{x};{y}{end}".encode()


def run_tui(sends, cols=100, rows=30, settle=0.9):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ,
                struct.pack("HHHH", rows, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave,
        stderr=slave, env=ENV, cwd=str(ALPHA), close_fds=True)
    os.close(slave)
    out = b""

    def drain(sec):
        nonlocal out
        end = time.time() + sec
        while time.time() < end:
            r, _, _ = select.select([master], [], [], 0.05)
            if r:
                try:
                    chunk = os.read(master, 65536)
                except OSError:
                    break
                if not chunk:
                    break
                out += chunk
                cast_events.append(
                    [round(time.time() - started, 3), "o",
                     chunk.decode(errors="replace")])

    deadline = time.time() + 15
    while b"COMMAND" not in out and time.time() < deadline:
        drain(0.2)
    drain(1.2)
    for w in (cols - 2, cols):
        fcntl.ioctl(master, termios.TIOCSWINSZ,
                    struct.pack("HHHH", rows, w, 0, 0))
        os.kill(proc.pid, signal.SIGWINCH)
        drain(0.6)
    frames = [strip(out)]
    out = b""
    for data in sends:
        if isinstance(data, tuple) and data[0] == "resize":
            fcntl.ioctl(master, termios.TIOCSWINSZ,
                        struct.pack("HHHH", rows, data[1], 0, 0))
            os.kill(proc.pid, signal.SIGWINCH)
            drain(settle)
        elif isinstance(data, (int, float)):
            drain(data)
        else:
            os.write(master, data)
            drain(settle)
        frames.append(strip(out))
        out = b""
    if proc.poll() is None:
        os.write(master, b"\x02q")
        drain(0.5)
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
    os.close(master)
    return frames


r = hc("run", "--bg", "--name", "pane1", "--cwd", str(ALPHA), "/bin/sh")
check("seed pane1", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# 100 cols, no sidebar: output 100 wide, pair 51/50,
# divider line at 0-based x=50 (SGR x=51), rows below tab.
frames = run_tui([
    b"\x02v", 2.5,                    # split beside -> 2 panes
    ("resize", 98), ("resize", 100),
    mouse("move", 51, 10), 1.0,       # hover divider
    mouse("down", 51, 10), 0.6,
    mouse("drag", 61, 10), 0.6,
    mouse("drag", 71, 10), 0.8,       # +20 cols live
    mouse("up", 71, 10), 0.8,
    ("resize", 98), ("resize", 100),
    mouse("down", 71, 10), 0.6,       # new divider x=70 (SGR 71)
    mouse("drag", 2, 10), 0.8,        # far left -> clamp 8
    mouse("up", 2, 10), 0.8,
    b"\x02S", 1.0,                    # stack view hint
    ("resize", 98), ("resize", 100),
])
joined = "".join(frames)
check("split built (2 terms)", "2 terms" in joined, joined[-700:])
check("hover hint names drag",
      "drag divider to resize" in joined, joined[-700:])
check("live drag feedback 61/40 then divider at 71",
      "61/40 cols" in joined, joined[-700:])
check("release keeps resize",
      "pane resize kept" in joined, joined[-700:])
check("clamp feedback min 8x4 at 8/93 (grab at new divider)",
      re.search(r"pane m.n 8x4", joined) is not None
      and "8/93" in joined, joined[-700:])
check("stack hint resize in split view",
      "drag resize" in joined, joined[-700:])

CAST.write_text(
    json.dumps({"version": 2, "width": 100, "height": 30,
                "timestamp": int(started),
                "env": {"TERM": "xterm-256color"}}) + "\n" +
    "\n".join(json.dumps(e) for e in cast_events) + "\n")
print("cast:", CAST)
print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
