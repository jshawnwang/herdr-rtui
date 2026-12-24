#!/usr/bin/env python3
"""Real-hc PTY evidence for the main anchor guard (refs #640).

Usage:
  python3 scripts/test-main-anchor-pty.py <rtui-bin> <hc-bin> [cast-out]
Exit 0 = all pass. Isolated HOME/session; real hc + sh.

Seed one shell (main), open a second tab via the menu, switch
back to main, then:
- prefix+x outside the tree keeps main (honest status),
- menu remove-tab-only on main is disabled with the honest
  hint and Enter reports it, main + other tab both remain,
- renaming the ordinary tab to "main" is refused with a hint
  and the old name is kept.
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
CAST = sys.argv[3] if len(sys.argv) > 3 else None
BASE = pathlib.Path("/tmp/rtui-mainanchor640")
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
    "HC_SESSION": "mainanchor640",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []
CAST_EVENTS = []
T0 = time.time()


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV, capture_output=True, text=True)


def terminals():
    r = hc("ls", "--json")
    try:
        data = json.loads(r.stdout)
    except Exception:
        return []
    if isinstance(data, dict):
        data = data.get("terminals", [])
    return data if isinstance(data, list) else []


def wait_for(fn, timeout=25.0, step=0.4):
    end = time.time() + timeout
    val = fn()
    while not val and time.time() < end:
        time.sleep(step)
        val = fn()
    return val


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
r = hc("run", "--bg", "--name", "seedpane", "--cwd", str(WORK), "/bin/sh")
seeded = wait_for(lambda: terminals() or None)
check("seed pane", r.returncode == 0 and bool(seeded), r.stderr.strip())

proc = subprocess.Popen(
    [BIN, "--hc-path", HC], stdin=slave, stdout=slave,
    stderr=slave, env=ENV, cwd=str(WORK), close_fds=True)
os.close(slave)
out = b""


def drain(sec):
    global out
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
            CAST_EVENTS.append([round(time.time() - T0, 3), "o",
                                chunk.decode(errors="replace")])


def send(data, settle=0.9):
    os.write(master, data)
    CAST_EVENTS.append([round(time.time() - T0, 3), "i",
                        data.decode(errors="replace")])
    drain(settle)


def frame():
    global out
    out = b""
    for w in (98, 100):
        fcntl.ioctl(master, termios.TIOCSWINSZ,
                    struct.pack("HHHH", 30, w, 0, 0))
        os.kill(proc.pid, signal.SIGWINCH)
        drain(0.6)
    text = strip(out)
    out = b""
    return text


def frame_wait(pred, timeout=25.0):
    end = time.time() + timeout
    text = frame()
    while not pred(text) and time.time() < end:
        drain(0.5)
        text = frame()
    return text


deadline = time.time() + 25
while b"COMMAND" not in out and time.time() < deadline:
    drain(0.2)
check("tui starts COMMAND", b"COMMAND" in out)
drain(1.0)

# Menu "new tab" (row 3) spawns a real second tab.
send(b"\x02=", 0.8)
text = frame_wait(lambda t: "new tab" in t)
check("menu shows new tab", "new tab" in text)
send(b"jjj", 0.5)
send(b"\r", 0.8)
wait_for(lambda: len(terminals()) >= 2 or None)
text = frame_wait(lambda t: "tab 2/2" in t or "2/2" in t)
check("second tab opened", len(terminals()) >= 2,
      f"terminals={len(terminals())}")

# Back to main: Alt+Left cycles tabs.
send(b"\x1b[1;3D", 0.8)
text = frame()
check("back on main (tab 1/2 or main label)",
      "tab 1/2" in text or "main" in text, text[-200:])

# prefix+x on main, outside any tree: main stays, honestly.
send(b"\x02x", 0.8)
text = frame_wait(lambda t: "main tab stays" in t)
check("prefix+x on main says main tab stays", "main tab stays" in text)
check("both panes still running after prefix+x",
      len(terminals()) >= 2, f"terminals={len(terminals())}")

# Menu remove-tab-only on main: row 8, disabled + honest hint.
send(b"\x02=", 0.8)
text = frame_wait(lambda t: "remove tab only" in t)
check("menu shows remove tab only", "remove tab only" in text)
check("remove-only hint on main is honest",
      "main tab stays" in text)
send(b"j" * 8, 0.5)
send(b"\r", 0.8)
text = frame_wait(lambda t: "remove tab only: main tab stays" in t)
check("remove-only Enter reports refusal",
      "remove tab only: main tab stays" in text)
check("both panes still running after remove-only",
      len(terminals()) >= 2, f"terminals={len(terminals())}")

# Ordinary tab rename to "main" refused: Alt+Right to tab 2,
# prefix+Shift+N picker, tab row, clear, type main, Enter.
send(b"\x1b[1;3C", 0.8)
send(b"\x02N", 0.8)
text = frame_wait(lambda t: "tab:" in t)
check("name picker shows tab row", "tab:" in text)
send(b"jj", 0.5)
send(b"\r", 0.8)
send(b"\x7f" * 24, 0.5)
send(b"main", 0.5)
send(b"\r", 0.8)
text = frame_wait(lambda t: "anchor" in t)
check("rename to main refused with anchor hint", "anchor" in text,
      text[-300:])
check("no tab renamed to main in status",
      "tab renamed: main" not in text)

if proc.poll() is None:
    send(b"\x02q", 0.5)
try:
    proc.wait(timeout=3)
except subprocess.TimeoutExpired:
    proc.kill()
os.close(master)

if CAST:
    with open(CAST, "w") as f:
        f.write(json.dumps({"version": 2, "width": 100, "height": 30,
                            "timestamp": int(T0),
                            "env": {"TERM": "xterm-256color"}}) + "\n")
        for ev in CAST_EVENTS:
            f.write(json.dumps(ev) + "\n")
    print(f"cast: {CAST}")

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
