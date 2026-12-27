#!/usr/bin/env python3
"""Real-hc PTY evidence for active-tab restore (#639).

Usage:
  python3 scripts/test-active-tab-restore-pty.py <rtui-bin> <hc-bin>
  CAST_OUT=/path/file.cast python3 scripts/test-active-tab-restore-pty.py ...
Exit 0 = all pass. Isolated HOME/session; real hc + sh.
Seeds 3 panes + 1 outside pane, builds a 3-pane tree in
main (prefix+c x2, stack off), flags it as `bronco`
(prefix+Shift+p), selects the outside pane in the sidebar
(shown alone while bronco stays the active tab), then:
  1. click the active bronco tab -> layout restored;
  2. select the outside pane again, Alt+1 -> restored;
  3. Alt+1 again inside the tree -> honest no-op.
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
BASE = pathlib.Path("/tmp/rtui-tab639")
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
    "HC_SESSION": "tab639",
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


def run_tui(sends, cols=100, rows=30, settle=1.0):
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


for name in ("pane1", "pane2", "pane3", "zpane"):
    r = hc("run", "--bg", "--name", name, "--cwd", str(ALPHA), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# Sidebar rows (100x30): tab=1 machine=2 space=3, then
# terminals in address order t1..t6 at rows 4..9, so the
# outside pane zpane (t4) is row 7. The flagged tab label
# sits at the left of the tab bar; x=10 lands on it.
frames = run_tui([
    b"\x02c", 2.0,          # stack: pane in tree (2)
    b"\x02c", 2.0,          # stack: pane in tree (3)
    b"\x02S", 1.0,          # stack off -> split view 3p
    b"\x02P", 1.0,          # flag layout: name prompt
    b"bronco\r", 1.5,       # name it, switch to tab 1
    ("resize", 98), ("resize", 100),
    click(10, 7), 1.0,      # zpane alone, outside tree
    ("resize", 98), ("resize", 100),
    click(10, 1), 1.5,      # click ACTIVE tab -> restore
    ("resize", 98), ("resize", 100),
    click(10, 7), 1.0,      # zpane alone again
    ("resize", 98), ("resize", 100),
    b"\x1b1", 1.5,          # Alt+1 active tab -> restore
    ("resize", 98), ("resize", 100),
    b"\x1b1", 1.0,          # Alt+1 inside tree -> no-op
    ("resize", 98), ("resize", 100),
])
joined = "".join(frames)
restored = "tab 1 bronco\u00b73p \u2014 layout restored"
check("flagged 3-pane tab built (bronco·3p)",
      "bronco\u00b73p" in joined, joined[-900:])
check("outside selection (t4 zpane alone) before restore",
      (m := re.search(r"t4\s+[\u25a6\u25a4\u25a1]", joined)) is not None
      and m.start() < joined.find(restored),
      joined[-900:])
check("click active tab + Alt+1 both restore layout",
      joined.count(restored) >= 2,
      f"count={joined.count(restored)} tail={joined[-900:]}")
check("Alt+1 inside tree is honest no-op (already active)",
      "already active" in joined and "no tab 1" not in joined,
      joined[-900:])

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
