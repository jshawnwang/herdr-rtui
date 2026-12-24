#!/usr/bin/env python3
"""Real-hc PTY evidence for pin-leave landing (#642).

Usage:
  python3 scripts/test-pin-leave-pty.py <rtui-bin> <hc-bin>
  CAST_OUT=/path/file.cast python3 scripts/test-pin-leave-pty.py ...
Exit 0 = all pass. Isolated HOME/session; real hc + sh.
Seeds pane1/pane2/pane3/zpane/pinme, pins `pinme` as its
own tab (tab 1), builds a 3-pane tree in main (prefix+c
x2, stack off) and flags it as `bronco` (tab 2), then
from the pin tab:
  1. sidebar-click a bronco-owned pane -> bronco tab,
     layout shown, that pane selected;
  2. back on the pin, sidebar-click an unowned pane ->
     main (bronco folded, its saved selection intact);
  3. Alt+2 -> bronco layout back, in-tree pane selected.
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
CAST_OUT = os.environ.get("CAST_OUT")
BASE = pathlib.Path("/tmp/rtui-tab642")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
ALPHA = BASE / "alpha"
for d in (HOME, ALPHA, BASE / "rt", BASE / "state",
          BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "tab642",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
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


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


def click(x, y):
    return f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode()


def run_steps(steps, cols=100, rows=30):
    """steps: [(label, bytes, settle)] -> {label: frame}.

    A resize pair after each step forces a full redraw so
    the captured frame is the whole screen, not a diff.
    """
    global CAST_T0
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ,
                struct.pack("HHHH", rows, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave,
        stderr=slave, env=ENV, cwd=str(ALPHA), close_fds=True)
    os.close(slave)
    CAST_T0 = time.time()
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
                if CAST_OUT:
                    CAST_EVENTS.append([
                        round(time.time() - CAST_T0, 3), "o",
                        chunk.decode(errors="replace"),
                    ])

    deadline = time.time() + 15
    while b"COMMAND" not in out and time.time() < deadline:
        drain(0.2)
    drain(1.2)
    frames = {}
    for label, data, settle in steps:
        os.write(master, data)
        drain(settle)
        out = b""
        for w in (cols - 2, cols):
            fcntl.ioctl(master, termios.TIOCSWINSZ,
                        struct.pack("HHHH", rows, w, 0, 0))
            os.kill(proc.pid, signal.SIGWINCH)
            drain(0.6)
        frames[label] = strip(out)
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


for name in ("pane1", "pane2", "pane3", "zpane", "pinme"):
    r = hc("run", "--bg", "--name", name, "--cwd", str(ALPHA), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# Sidebar rows (100x30): tab=1 machine=2 space=3, then
# terminals in address order: pane1 t1 row4, pane2 t2
# row5, pane3 t3 row6, zpane t4 row7, pinme t5 row8;
# prefix+c spawns t6/t7 below them. Bronco tree = t1+t6+t7.
frames = run_steps([
    ("pickpinme", click(10, 8), 1.0),  # pinme alone on main
    ("pinned", b"\x02P", 1.5),         # single pane: pin tab 1
    ("main", b"\x1b[1;3C", 1.0),       # Alt+Right: pin -> main
    ("pickpane1", click(10, 4), 1.0),  # pane1 alone on main
    ("spawn1", b"\x02c", 2.0),
    ("spawn2", b"\x02c", 2.0),
    ("stackoff", b"\x02S", 1.0),
    ("flagprompt", b"\x02P", 1.0),
    ("flagged", b"bronco\r", 1.5),     # bronco tab 2
    ("backpin", b"\x1b1", 1.0),        # Alt+1: pin tab
    ("owned", click(10, 4), 1.5),      # pane1: bronco-owned
    ("backpin2", b"\x1b1", 1.0),       # Alt+1: pin tab again
    ("unowned", click(10, 5), 1.5),    # pane2: in no layout
    ("return", b"\x1b2", 1.5),         # Alt+2: bronco again
])
for label, frame in frames.items():
    print(f"--- {label} top: {frame.splitlines()[0][:110] if frame.splitlines() else ''!r}")

check("flagged 3-pane tab built (bronco·3p active)",
      "bronco\u00b73p" in frames["flagged"], frames["flagged"][-900:])
check("pinme pinned as own tab (local·pinme active)",
      "local\u00b7pinme" in frames["pinned"], frames["pinned"][-900:])
check("pin -> bronco-owned pane lands bronco layout",
      "bronco\u00b73p" in frames["owned"]
      and "2b\u00b73p" not in frames["owned"],
      frames["owned"][-900:])
check("Alt+1 returns to pin tab",
      "local\u00b7pinme" in frames["backpin"]
      and "2b\u00b73p" in frames["backpin"], frames["backpin"][-900:])
check("pin -> unowned pane lands main, bronco folded",
      "t2\u00b7local\u00b7pane2" in frames["unowned"]
      and "2b\u00b73p" in frames["unowned"]
      and "bronco\u00b73p" not in frames["unowned"],
      frames["unowned"][-900:])
check("bronco saved selection uncorrupted (layout back in-tree)",
      "bronco\u00b73p" in frames["return"]
      and "COMMAND \u00b7 pane1" in frames["return"],
      frames["return"][-900:])

if CAST_OUT:
    header = {
        "version": 2, "width": 100, "height": 30,
        "timestamp": int(CAST_T0),
        "env": {"TERM": "xterm-256color"},
    }
    with open(CAST_OUT, "w") as f:
        f.write(json.dumps(header) + "\n")
        for ev in CAST_EVENTS:
            f.write(json.dumps(ev) + "\n")
    print(f"cast: {CAST_OUT} ({len(CAST_EVENTS)} events)")

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
