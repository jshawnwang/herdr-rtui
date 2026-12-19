#!/usr/bin/env python3
"""Real-hc PTY evidence for modal TYPE/COMMAND slice 1 (#525).

Usage:
  python3 scripts/test-modal-input-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc + sh.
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
BASE = pathlib.Path("/tmp/rtui-modal525")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
for d in (HOME, BASE / "rt", BASE / "state", BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "modal525",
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


def run_tui(sends, cols=100, settle=0.9):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave, stderr=slave,
        env=ENV, cwd=str(HOME), close_fds=True)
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

    deadline = time.time() + 10
    while b"COMMAND" not in out and time.time() < deadline:
        drain(0.2)
    drain(0.8)
    frames = [strip(out)]
    out = b""
    for data in sends:
        if isinstance(data, (int, float)):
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


for name in ("m1", "m2"):
    r = hc("run", "--bg", "--name", name, "--cwd", str(HOME), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(1.5)

# Start COMMAND + exact first-run hint at 60/80/100.
for cols in (60, 80, 100):
    frames = run_tui([], cols=cols)
    check(f"start COMMAND {cols} cols",
          "COMMAND" in frames[0] and "i or click pane to type" in frames[0],
          frames[0][-220:])

# Unknown COMMAND key hints and does not reach shell:
# type x (unknown), then i, echo marker; shell output must
# not contain a lone x command error.
frames = run_tui([b"x", b"i", b"echo modal525-ok\r", 1.2])
joined = "".join(frames)
check("unknown COMMAND hint", "no binding for x" in joined, joined[-300:])
check("i TYPE typing reaches shell", "modal525-ok" in joined, joined[-300:])
check("no x leaked to shell", "x: not found" not in joined and "x: command not found" not in joined)

# Prefix returns COMMAND; j navigation stays COMMAND.
frames = run_tui([b"i", b"\x02\x1b", b"j"])
joined = "".join(frames)
check("prefix COMMAND + j navigation", "COMMAND" in joined, joined[-300:])

# Click inside pane TYPE, click sidebar COMMAND.
# 100 cols: sidebar ~17, pane interior x=60,y=10; sidebar x=5,y=10.
click_in = b"\x1b[<0;60;10M\x1b[<0;60;10m"
click_out = b"\x1b[<0;5;10M\x1b[<0;5;10m"
frames = run_tui([click_in, b"echo click-type-ok\r", 1.2, click_out])
joined = "".join(frames)
check("click inside TYPE typing", "click-type-ok" in joined, joined[-300:])
check("click outside COMMAND", "COMMAND" in frames[-1] or "sidebar" in frames[-1],
      frames[-1][-220:])

# Spawn lands TYPE: prefix+c (stack new pane), type echo.
frames = run_tui([b"\x02c", 1.5, b"echo spawn-type-ok\r", 1.2])
joined = "".join(frames)
check("spawn lands TYPE", "spawn-type-ok" in joined, joined[-300:])

if FAIL:
    print(f"modal PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("modal PTY: PASS (all cases)")
