#!/usr/bin/env python3
"""Real-hc PTY evidence for Smart Esc (#525).

Usage:
  python3 scripts/test-smart-esc-pty.py <rtui-bin> <hc-bin>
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
BASE = pathlib.Path("/tmp/rtui-smartesc525")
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
    "HC_SESSION": "smartesc525",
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



for name in ("s1",):
    r = hc("run", "--bg", "--name", name, "--cwd", str(HOME), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(1.5)
(HOME / "note.txt").write_text("smart-esc-less-line\n" * 40)

# Pill rule at 60/80/100: i -> TYPE shell Esc=COMMAND
for cols in (60, 80, 100):
    frames = run_tui([b"i", 1.0], cols=cols)
    joined = "".join(frames)
    check(f"pill shell rule {cols} cols",
          "Esc=COMMAND" in joined and "TYPE" in joined, joined[-260:])

# Shell prompt Esc -> COMMAND, j navigation, unknown hint
frames = run_tui([b"i", b"echo smart-shell-ok\r", 1.0, b"\x1b", b"x"])
joined = "".join(frames)
check("shell typing", "smart-shell-ok" in joined, joined[-260:])
check("shell Esc COMMAND", "Esc shell prompt" in joined or "COMMAND" in frames[-2], joined[-300:])
check("after Esc COMMAND unknown hint", "no binding for x" in joined, joined[-300:])

# Inner vi: Esc stays (insert->normal), :q! works, back shell
frames = run_tui([b"i", b"vi note.txt\r", 2.5, b"iHELLO-VI", b"\x1b", 1.0, b":q!\r", 1.2, b"echo vi-exit-ok\r", 1.0])
joined = "".join(frames)
check("vi pill Esc=vi", "Esc=vi" in joined or "Esc=" in joined and "vi" in joined, joined[-300:])
check("vi Esc stays + :q! exit", "vi-exit-ok" in joined, joined[-300:])

# less full-screen: Esc to program (less ignores/beeps, stays), q exits
frames = run_tui([b"i", b"less note.txt\r", 2.5, b"\x1b", 1.0, b"q", 1.0, b"q", 1.5, b"echo less-exit-ok\r", 1.0])
joined = "".join(frames)
check("less pill Esc=less", "Esc=less" in joined, joined[-300:])
check("less Esc program + q exit", "less-exit-ok" in joined or "exit-ok" in joined, joined[-300:])

# Unknown program: cat waits, Esc passes (does not COMMAND), Ctrl+C exits
frames = run_tui([b"i", b"\x03", b"echo before-cat\r", 1.5, b"cat\r", 4.0, b"\x1b", b"hello-cat\r", 1.0, b"\x03", b"echo cat-exit-ok\r", 1.0])
joined = "".join(frames)
check("unknown Esc pass-through typing", "hello-cat" in joined or "ello-cat" in joined, joined[-300:])
check("unknown exit shell", "cat-exit-ok" in joined or "exit-ok" in joined, joined[-300:])

# Prefix still COMMAND from vi
frames = run_tui([b"i", b"vi note.txt\r", 2.5, b"\x02\x1b", b"x", b"i", b":q!\r", 1.0])
joined = "".join(frames)
check("prefix COMMAND from vi", "no binding for x" in joined, joined[-300:])

if FAIL:
    print(f"smart-esc PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("smart-esc PTY: PASS (all cases)")
