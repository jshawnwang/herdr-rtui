#!/usr/bin/env python3
"""PTY regression test for the floatable pane (#667).

Runs --demo in a PTY (stack off, so prefix+v is a plain
split), then: prefix+f on a single pane refuses honestly
(split first), prefix+v splits, prefix+f floats the new
pane over the tiled area (status names it, both pane
titles still drawn after a full redraw), typing reaches
the floating pane, prefix+f again lands it back in its
split slot, prefix+q quits.

Usage: python3 scripts/test-floatable-pane-pty.py [path-to-herdr-rtui]
Default binary: target/debug/herdr-rtui (build it first).
Exit 0 = all pass, 1 = a case failed. Demo data only.
A cast is written to /tmp/herdr-rtui-floatable-pane.cast.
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

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = pathlib.Path(sys.argv[1] if len(sys.argv) > 1
                   else ROOT / "target/debug/herdr-rtui").resolve()
CAST = pathlib.Path("/tmp/herdr-rtui-floatable-pane.cast")
FAILURES = []


def check(name, condition, detail=""):
    print(f"{'PASS' if condition else 'FAIL'} {name} {detail}".rstrip())
    if not condition:
        FAILURES.append(name)


work = pathlib.Path("/tmp/rtui-floatable-pane")
shutil.rmtree(work, ignore_errors=True)
(work / "home/.config/herdr-rtui").mkdir(parents=True)
settings = work / "home/.config/herdr-rtui/settings.json"
settings.write_text(json.dumps(
    {"sidebar_width": 22, "stack_default": False}))
shutil.copy(BIN, work / "herdr-rtui")
os.symlink(ROOT / "mods", work / "mods")

master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 120, 0, 0))
env = {**os.environ, "HOME": str(work / "home"),
       "TERM": "xterm-256color",
       "XDG_CONFIG_HOME": str(work / "home/.config"),
       "XDG_RUNTIME_DIR": str(work / "rt")}
(work / "rt").mkdir()
proc = subprocess.Popen(
    [str(work / "herdr-rtui"), "--demo"],
    stdin=slave, stdout=slave, stderr=slave,
    env=env, cwd=str(work), close_fds=True)
os.close(slave)

started = time.time()
cast_events = []
segment = b""


def drain(seconds=0.8):
    global segment
    end = time.time() + seconds
    while time.time() < end:
        ready, _, _ = select.select([master], [], [], 0.05)
        if ready:
            try:
                chunk = os.read(master, 65536)
            except OSError:
                break
            if not chunk:
                break
            segment += chunk
            cast_events.append(
                [round(time.time() - started, 3), "o",
                 chunk.decode("utf-8", "replace")])


def take_segment():
    global segment
    text = segment.decode("utf-8", "replace")
    segment = b""
    text = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", text)
    text = re.sub(r"\x1b\][^\x07]*\x07", "", text)
    return text


def resize(rows=31):
    # A resize forces a full redraw, so segment asserts see
    # whole lines instead of ratatui cell diffs.
    fcntl.ioctl(master, termios.TIOCSWINSZ,
                struct.pack("HHHH", rows, 120, 0, 0))
    drain(0.7)
    fcntl.ioctl(master, termios.TIOCSWINSZ,
                struct.pack("HHHH", 30, 120, 0, 0))
    drain(0.7)
    return take_segment()


def send(data, wait=0.9):
    os.write(master, data)
    drain(wait)
    return take_segment()


deadline = time.time() + 10
while b"terminal:" not in segment and time.time() < deadline:
    drain(0.2)
drain(0.6)
take_segment()
check("tui starts", proc.poll() is None)

text = send(b"\x02f")  # prefix+f, single pane
check("single pane refuses honestly", "split first" in text, text[-200:])

send(b"\x02v", 1.2)  # prefix+v split beside
text = resize()
check("split shows two panes", text.count("shell") >= 2, text[-200:])

text = send(b"\x02f")  # prefix+f floats the new pane
check("prefix+f floats pane", "pane floating" in text, text[-200:])
text = resize()
check("float over tiled area, both titles drawn",
      text.count("shell") >= 2, text[-200:])

# Typing reaches the floating pane (demo echo).
send(b"i", 0.5)
text = send(b"echo float667\r", 1.0)
check("typing reaches floating pane", "float667" in text, text[-200:])

text = send(b"\x02f")  # land it back in its slot
check("prefix+f lands pane tiled", "pane tiled" in text, text[-200:])
text = resize()
check("split restored after unfloat", text.count("shell") >= 2,
      text[-200:])

alive = proc.poll() is None
if alive:
    os.write(master, b"\x02q")
    drain(0.6)
try:
    rc = proc.wait(timeout=3)
except subprocess.TimeoutExpired:
    proc.kill()
    rc = proc.wait()
os.close(master)
check("prefix+q quits rc0", alive and rc == 0, f"rc={rc}")

with CAST.open("w") as f:
    f.write(json.dumps({
        "version": 2, "width": 120, "height": 30,
        "timestamp": int(started),
        "title": "herdr-rtui floatable pane prefix+f (demo, refs #667)",
        "env": {"TERM": "xterm-256color"},
    }) + "\n")
    for event in cast_events:
        f.write(json.dumps(event) + "\n")

print(f"{'FAIL' if FAILURES else 'PASS'} floatable-pane PTY "
      f"({len(FAILURES)} failures) cast={CAST}")
sys.exit(1 if FAILURES else 0)
