#!/usr/bin/env python3
"""Real-hc PTY evidence for HANDOVER agent writer (refs #525).

Usage:
  python3 scripts/test-handover-pty.py <rtui-bin> <hc-bin>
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
BASE = pathlib.Path("/tmp/rtui-handover525")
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
    "HC_SESSION": "handover525",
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


for name in ("claude", "m2"):
    r = hc("run", "--bg", "--name", name, "--cwd", str(HOME), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(1.5)

for cols in (60, 80, 100):
    frames = run_tui([b"\x02o"], cols=cols)
    joined = "".join(frames)
    check(f"HANDOVER pill {cols} cols", "HANDOVER" in joined and "claude" in joined, joined[-260:])

click_in = b"\x1b[<0;60;10M\x1b[<0;60;10m"
frames = run_tui([
    b"i", b"\x02o",
    b"echo zzz525\r", 1.0,
    b"\x02", b"o", 1.0, b"echo handback-ok525\r", 1.2,
])
joined = "".join(frames)
check("prefix+o HANDOVER pill", "HANDOVER" in joined, joined[-300:])
check("typing held hint", "typing held" in joined or "watch only" in joined, joined[-300:])
check("held typing not executed", "zzz525" not in joined, joined[-300:])
click_frames = run_tui([b"\x02o", click_in, b"echo click-held525\r", 1.0])
check("click watch-only stays HANDOVER", "HANDOVER" in "".join(click_frames) and "click-held525" not in "".join(click_frames), "".join(click_frames)[-260:])
ask_frames = run_tui([b"\x02o", b"?@cl", b"\t", b"hello-handover525\r", 1.5])
check("ask unchanged reaches pane", "hello-handover525" in "".join(ask_frames) and "HANDOVER" in "".join(ask_frames), "".join(ask_frames)[-300:])
check("hand-back TYPE typing works", "human writer" in joined and "TYPE" in joined, joined[-600:])

# /handover verb toggles too.
frames = run_tui([b"/handover\r", 1.0, b"/handover\r", 1.0, b"i", b"echo verb-handback525\r", 1.2])
joined = "".join(frames)
check("/handover verb + hand-back", "HANDOVER" in joined and "verb-handback525" in joined, joined[-300:])

if FAIL:
    print(f"handover PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("handover PTY: PASS (all cases)")
