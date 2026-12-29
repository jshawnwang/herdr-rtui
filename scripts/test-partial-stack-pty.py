#!/usr/bin/env python3
"""Real-hc PTY evidence for partial stack + split (#723).

Usage:
  python3 scripts/test-stack-restore-pty.py <rtui-bin> <hc-bin>
  CAST_OUT=/path/file.cast python3 scripts/test-stack-restore-pty.py ...
Exit 0 = all pass. Isolated HOME/session; real hc + sh.

Stack 5, split beside, second stack, join focused, Stack all/Unstack, restart restore.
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
BASE = pathlib.Path("/tmp/rtui-partial723")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
WORK = BASE / "work"
for d in (HOME, WORK, BASE / "rt", BASE / "state",
          BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "partial723",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []
CAST_EVENTS = []
CAST_T0 = time.time()


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name +
          (f" {detail}" if detail and not ok else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV,
                          capture_output=True, text=True)


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ",
                  b).decode(errors="replace")


def run_tui(sends, cols=100, rows=30, settle=1.0):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ,
                struct.pack("HHHH", rows, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave,
        stderr=slave, env=ENV, cwd=str(WORK), close_fds=True)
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
                if CAST_OUT:
                    CAST_EVENTS.append([
                        round(time.time() - CAST_T0, 3), "o",
                        chunk.decode(errors="replace"),
                    ])

    deadline = time.time() + 20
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
        drain(0.8)
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
    os.close(master)
    return frames


def settings_path():
    found = list((BASE / "cfg").rglob("settings.json")) + \
        list(HOME.rglob("settings.json"))
    return found[0] if found else None


for name in ("pane1",):
    r = hc("run", "--bg", "--name", name, "--cwd", str(WORK), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

frames = run_tui([
    b"\x02c", 2.0, b"\x02c", 2.0, b"\x02c", 2.0, b"\x02c", 2.0,
    ("resize", 98), ("resize", 100),
    b"\x02v", 2.5,
    ("resize", 98), ("resize", 100),
    b"\x02c", 2.5,
    ("resize", 98), ("resize", 100),
    b"\x02h", 1.0,
    b"\x02c", 2.5,
    ("resize", 98), ("resize", 100),
    b"\x02S", 1.0,
    ("resize", 98), ("resize", 100),
    b"\x02S", 1.0,
    ("resize", 98), ("resize", 100),
    b"\x02P", 1.0, b"partial\r", 1.5,
    ("resize", 98), ("resize", 100),
])
joined = "".join(frames)
check("stack grows to 5p", "\u00b75p" in joined, joined[-900:])
check("split beside stack = partial 6p half icon",
      "\u00b76p" in joined and "\u25a4" in joined, joined[-900:])
check("plain pane prefix+c = second stack 7p",
      "\u00b77p" in joined, joined[-900:])
check("focused stack prefix+c joins it 8p",
      "\u00b78p" in joined, joined[-900:])
check("Stack all filled icon", "\u25a6" in joined, joined[-900:])
check("Unstack restores partial half icon",
      joined.rfind("\u25a4") > joined.rfind("\u25a6"), joined[-900:])
path = settings_path()
check("settings written", path is not None)
settings = json.loads(path.read_text()) if path else {}
rows = settings.get("layout_tabs", [])
check("persisted tree has stack nodes",
      any("stack" in json.dumps(r.get("split")) for r in rows),
      json.dumps(rows)[:900])

frames = run_tui([("resize", 98), ("resize", 100)])
joined = "".join(frames)
check("restart restores partial multi-stack 8p",
      "\u00b78p" in joined and "\u25a4" in joined, joined[-900:])

if CAST_OUT:
    header = {"version": 2, "width": 100, "height": 30,
              "timestamp": int(CAST_T0),
              "env": {"TERM": "xterm-256color"}}
    with open(CAST_OUT, "w") as f:
        f.write(json.dumps(header) + "\n")
        for e in CAST_EVENTS:
            f.write(json.dumps(e) + "\n")
print("FAILURES:", FAIL or "none")
sys.exit(1 if FAIL else 0)
