#!/usr/bin/env python3
"""Real-hc PTY evidence for split-follows-visible-pane (#630).

Usage:
  python3 scripts/test-split-visible-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session; real hc + sh.
Seeds 4 panes + 1 outside pane, builds a 4-pane tree in
main (prefix+c x3, stack off), selects the outside pane
(shown alone), then prefix+v: the split must succeed in
the outside pane's own tab (`<pane>·2p`), main's `·4p`
tree preserved, no outside-tree refusal; clicking main
restores the 4-pane layout.
"""
import fcntl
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
BASE = pathlib.Path("/tmp/rtui-split630")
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
    "HC_SESSION": "split630",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []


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


for name in ("pane1", "pane2", "pane3", "pane4", "zpane"):
    r = hc("run", "--bg", "--name", name, "--cwd", str(ALPHA), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# Build the 4-pane tree in main: prefix+c x3 (stack),
# stack off, then select zpane in the sidebar (address
# order t1..t8: tab=1 machine=2 space=3, zpane=t5 row 8).
# Resize pairs force full redraws (frames are deltas).
frames = run_tui([
    b"\x02c", 2.0,
    b"\x02c", 2.0,
    b"\x02c", 2.0,
    b"\x02S", 1.0,          # stack off -> split view 4p
    ("resize", 98), ("resize", 100),
    click(10, 8), 1.0,      # zpane alone, outside tree
    ("resize", 98), ("resize", 100),
    b"\x02v", 2.5,          # split beside zpane (#630)
    ("resize", 98), ("resize", 100),
    click(93, 1), 1.5,      # main tab (anchored right)
    ("resize", 98), ("resize", 100),
])
joined = "".join(frames)
# Frames are render deltas; assert on the joined stream
# + exact status strings instead of single frames.
check("4-pane tree built (·4p tab label)",
      "\u00b74p" in joined, joined[-700:])
check("no outside-tree refusal",
      "outside this tab" not in joined, joined[-700:])
check("split spawned in zpane's own tab (·2p, 9 terms)",
      "\u00b72p" in joined and "9 terms" in joined, joined[-700:])
check("clicking main restores 4-pane layout",
      "tab 2/2 main \u00b7 4 panes" in joined, joined[-700:])

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
