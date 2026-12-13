#!/usr/bin/env python3
"""PTY regression test for the TUI mod picker (#175).

Copies the binary into a temp dir with `mods/` symlinked
beside it (the archive/unkernel layout, so bundled discovery
sees the shipped mods), runs --demo in a PTY, then:
default frame has no mod pane (#195), prefix+m opens the
picker (None row first), typing "clock" filters, Enter opens
example-clock as a floating window overlay (#192, not docked)
without restart, re-selecting it replaces it in place, the
None row closes the dock but leaves the overlay window,
reopen + Shift+S sets the default mod in
settings.json, prefix+q quits.

Usage: python3 scripts/test-mod-picker-pty.py [path-to-herdr-rtui]
Default binary: target/debug/herdr-rtui (build it first).
Exit 0 = all pass, 1 = a case failed. Demo data only.
A cast of the session is written to /tmp/herdr-rtui-picker.cast
(asciinema v2) for evidence upload.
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
CAST = pathlib.Path("/tmp/herdr-rtui-picker.cast")
FAILURES = []


def check(name, condition, detail=""):
    print(f"{'PASS' if condition else 'FAIL'} {name} {detail}".rstrip())
    if not condition:
        FAILURES.append(name)


work = pathlib.Path("/tmp/rtui-mod-picker")
shutil.rmtree(work, ignore_errors=True)
(work / "home/.config/herdr-rtui").mkdir(parents=True)
settings = work / "home/.config/herdr-rtui/settings.json"
settings.write_text(json.dumps({"sidebar_width": 22}))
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


# Wait for the first frame before sending keys (#151 lesson).
deadline = time.time() + 10
while b"terminal:" not in segment and time.time() < deadline:
    drain(0.2)
drain(0.6)
take_segment()
check("tui starts", proc.poll() is None)
text = resize()
check("default frame no mod pane", "mod:" not in text and "terminal:" in text)

send(b"\x02m")  # prefix+m
text = resize()
check("picker opens", "mods — dock or float, None closes dock" in text
      and "(none — close mod)" in text
      and "Bundled" in text and "example-clock" in text)

send(b"clock")
text = resize()
check("filter narrows to clock", "filter: clock" in text
      and "example-clock" in text
      and "example-counter" not in text)

send(b"\r", 1.2)
text = resize()
check("enter floats example-clock overlay",
      "Clock" in text and "×" in text
      and re.search(r"\b\d{2}:\d{2}:\d{2}\b", text) is not None
      and "mod:" not in text,
      "(floating window, no dock pane)")

send(b"\x02m")
text = resize()
check("picker reopens on clock", "example-clock ●" in text)
# Re-selecting an overlay mod replaces it in place (#192
# same-key window), it does not toggle off like a dock mod.
send(b"\r", 1.2)
text = resize()
check("re-select keeps clock floating",
      "Clock" in text and "terminal:" in text)
# None row closes the dock (#195) but leaves overlay
# windows open (#192 keep behavior).
send(b"\x02m")
text = resize()
send(b"\x1b[A")  # up to the None row (first row)
send(b"\r", 1.2)
text = resize()
check("none closes dock, clock stays floating",
      "Clock" in text and "terminal:" in text)

send(b"\x02m")
send(b"clock")
text = send(b"S")
saved = json.loads(settings.read_text())
check("shift+s sets default",
      "default mod: example-clock" in text
      and saved.get("mod") == "example-clock"
      and saved.get("sidebar_width") == 22
      and any(w.get("mod") == "example-clock"
              for w in saved.get("overlay_windows", [])),
      f"settings={saved}")
send(b"\x1b")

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

with CAST.open("w") as f:
    f.write(json.dumps({
        "version": 2, "width": 120, "height": 30,
        "timestamp": int(started),
        "title": "herdr-rtui mod picker dock/float prefix+m (demo, refs #192 #195)",
        "env": {"TERM": "xterm-256color"},
    }) + "\n")
    for event in cast_events:
        f.write(json.dumps(event) + "\n")
print(f"cast: {CAST} ({CAST.stat().st_size} bytes)")

sys.exit(1 if FAILURES else 0)
