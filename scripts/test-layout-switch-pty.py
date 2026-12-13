#!/usr/bin/env python3
"""PTY regression test for layout switching (#194).

Copies the binary into a temp dir with `mods/` symlinked
beside it (the archive/unkernel layout, so bundled discovery
sees the shipped layout mods), runs --demo in a PTY, then:
prefix+L cycles to the first layout (1998), prefix+L again
to board (both place:main presets fill the main area, #195
dock), prefix+l still focus-right, prefix+? help lists
Shift+l, Esc closes help, picker None closes the layout mod
back to the no-mod frame, prefix+q quits. Settings file
must be untouched (session-only switch).

Usage: python3 scripts/test-layout-switch-pty.py [binary] [cast]
Default binary: target/debug/herdr-rtui (build it first).
Default cast: /tmp/herdr-rtui-layout-switch.cast (asciinema v2).
Exit 0 = all pass, 1 = a case failed. Demo data only.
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
CAST = pathlib.Path(sys.argv[2] if len(sys.argv) > 2
                    else "/tmp/herdr-rtui-layout-switch.cast")
COLS, ROWS = 160, 36
FAILURES = []


def check(name, condition, detail=""):
    print(f"{'PASS' if condition else 'FAIL'} {name} {detail}".rstrip())
    if not condition:
        FAILURES.append(name)


work = pathlib.Path("/tmp/rtui-layout-switch")
shutil.rmtree(work, ignore_errors=True)
(work / "home/.config/herdr-rtui").mkdir(parents=True)
settings = work / "home/.config/herdr-rtui/settings.json"
settings.write_text(json.dumps({"sidebar_width": 22}))
shutil.copy(BIN, work / "herdr-rtui")
os.symlink(ROOT / "mods", work / "mods")

master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ,
            struct.pack("HHHH", ROWS, COLS, 0, 0))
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


def resize(rows=ROWS + 1):
    # A resize forces a full redraw, so segment asserts see
    # whole lines instead of ratatui cell diffs.
    fcntl.ioctl(master, termios.TIOCSWINSZ,
                struct.pack("HHHH", rows, COLS, 0, 0))
    drain(0.7)
    fcntl.ioctl(master, termios.TIOCSWINSZ,
                struct.pack("HHHH", ROWS, COLS, 0, 0))
    drain(0.7)
    return take_segment()


def send(data, wait=0.9):
    os.write(master, data)
    drain(wait)
    return take_segment()


# Wait for the first frame before sending keys (#151 lesson).
deadline = time.time() + 10
while b"demo" not in segment and time.time() < deadline:
    drain(0.2)
drain(0.6)
first = take_segment()
check("tui starts", proc.poll() is None)
check("default frame has no mod pane (#195)",
      "mod:" not in first and "demo" in first)

send(b"\x02L")  # prefix+L: first layout in cycle order
text = resize()
check("prefix+L switches to 1998",
      "layout: 1998" in text and "1998 — herdr-rtui" in text
      and "(layout-1998 main)" in text)

send(b"\x02L")  # prefix+L again: next layout
text = resize()
check("prefix+L again switches to board",
      "layout: board" in text and "Board — agents by status" in text
      and "(layout-board main)" in text)

text = send(b"\x02l")  # prefix+l: spatial focus, not layout
check("prefix+l stays focus-right",
      "layout:" not in text and "focus" in text)

send(b"\x02?")  # prefix+? help
text = resize()
check("help lists Shift+l switch layout",
      "Shift+l" in text and "switch layout" in text)
send(b"\x1b")  # Esc closes help

send(b"\x02m")  # prefix+m picker; None row preselected
text = resize()
check("picker None row after layout switch",
      "(none — close mod)" in text)
send(b"\r")  # Enter on None: close the layout mod
text = resize()
check("picker None closes layout mod (#195)",
      "mod closed: layout-board" in text and "mod:" not in text)

saved = json.loads(settings.read_text())
check("session-only: settings untouched",
      saved == {"sidebar_width": 22}, f"settings={saved}")

alive = proc.poll() is None
if alive:
    os.write(master, b"\x02q")  # prefix+q quits
    drain(0.6)
try:
    rc = proc.wait(timeout=3)
except subprocess.TimeoutExpired:
    proc.kill()
    rc = proc.wait()
os.close(master)
check("prefix+q quits rc0", alive and rc == 0, f"rc={rc}")

CAST.parent.mkdir(parents=True, exist_ok=True)
with CAST.open("w") as f:
    f.write(json.dumps({
        "version": 2, "width": COLS, "height": ROWS,
        "timestamp": int(started),
        "title": "herdr-rtui layout switch prefix+L (demo, refs #194)",
        "env": {"TERM": "xterm-256color"},
    }) + "\n")
    for event in cast_events:
        f.write(json.dumps(event) + "\n")
print(f"cast: {CAST} ({CAST.stat().st_size} bytes)")

sys.exit(1 if FAILURES else 0)
