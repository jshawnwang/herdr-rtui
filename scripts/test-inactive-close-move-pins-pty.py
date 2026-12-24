#!/usr/bin/env python3
"""Real-hc PTY evidence for inactive close + move pins (#643).

Usage:
  python3 scripts/test-inactive-close-move-pins-pty.py <rtui-bin> <hc-bin> [cast-out]
Exit 0 = all pass. Isolated HOME/session; real hc + sh.

Seeds pinpane / worka / workb and restores persisted tabs
[pin, work(2p), solo(empty), main] (an empty inactive tab
keeps its full label and close x; folded tabs have none).
Then, with work active on workb:
  1. move picker rows exclude the pin tab;
  2. clicking inactive solo's tab x closes only solo —
     work stays active on workb (place kept);
  3. moving the pinned pane to work leaves the pin tab
     enterable on pinpane.
Unit tests cover move-to-new-tab vs flagged sharing and
last-pane-out empty-tab removal (inactive_close_move_pins_643).
"""
import fcntl
import json
import os
import pathlib
import pty
import re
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
BASE = pathlib.Path("/tmp/rtui-tab643")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
ALPHA = BASE / "alpha"
RTUI_HOME = BASE / "rtui-home"
for d in (HOME, ALPHA, RTUI_HOME, BASE / "rt", BASE / "state",
          BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "HERDR_RTUI_HOME": str(RTUI_HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "tab643",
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


def term_id(t):
    return str(t.get("address") or t.get("id") or t.get("name") or "")


def wait_for(fn, timeout=25.0, step=0.4):
    end = time.time() + timeout
    val = fn()
    while not val and time.time() < end:
        time.sleep(step)
        val = fn()
    return val


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


ids = {}
for name in ("pinpane", "worka", "workb"):
    before = {term_id(t) for t in terminals()}
    r = hc("run", "--bg", "--name", name, "--cwd", str(ALPHA), "/bin/sh")
    new = wait_for(lambda b=before: [term_id(t) for t in terminals()
                                     if term_id(t) not in b] or None) or []
    check(f"seed {name}", r.returncode == 0 and len(new) == 1,
          f"{r.stderr.strip()} new={new}")
    if new:
        ids[name] = new[0]

settings = {
    "sidebar_width": 24,
    "stack_default": False,
    "layout_tabs": [
        {"name": "pinpane", "selected": ids.get("pinpane"), "stack": False,
         "split": None,
         "pin": {"machine": "local", "space": "alpha",
                 "address": ids.get("pinpane"), "name": "pinpane"},
         "flagged": False},
        {"name": "work", "selected": ids.get("workb"), "stack": False,
         "split": {"row": [[0.5, {"leaf": ids.get("worka")}],
                            [0.5, {"leaf": ids.get("workb")}]]},
         "pin": None, "flagged": False},
        {"name": "solo", "selected": None, "stack": False,
         "split": None, "pin": None, "flagged": False},
    ],
}
(RTUI_HOME / "settings.json").write_text(json.dumps(settings))

master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
proc = subprocess.Popen(
    [BIN, "--hc-path", HC], stdin=slave, stdout=slave,
    stderr=slave, env=ENV, cwd=str(ALPHA), close_fds=True)
os.close(slave)
out = [b""]


def drain(sec):
    end = time.time() + sec
    while time.time() < end:
        r, _, _ = select_ready()
        if r:
            try:
                chunk = os.read(master, 65536)
            except OSError:
                break
            if not chunk:
                break
            out[0] += chunk
            CAST_EVENTS.append([round(time.time() - T0, 3), "o",
                                chunk.decode(errors="replace")])


def select_ready():
    import select
    return select.select([master], [], [], 0.05)


def send(data, settle=0.9):
    os.write(master, data)
    CAST_EVENTS.append([round(time.time() - T0, 3), "i",
                        data.decode(errors="replace")])
    drain(settle)


def frame():
    out[0] = b""
    for w in (98, 100):
        fcntl.ioctl(master, termios.TIOCSWINSZ,
                    struct.pack("HHHH", 30, w, 0, 0))
        os.kill(proc.pid, signal.SIGWINCH)
        drain(0.6)
    text = strip(out[0])
    out[0] = b""
    return text


def frame_wait(pred, timeout=25.0):
    end = time.time() + timeout
    text = frame()
    while not pred(text) and time.time() < end:
        drain(0.5)
        text = frame()
    return text


def click(x, y):
    # 0-based cell -> SGR mouse (1-based).
    send(f"\x1b[<0;{x + 1};{y + 1}M".encode(), 0.4)
    send(f"\x1b[<0;{x + 1};{y + 1}m".encode(), 0.8)


deadline = time.time() + 25
while b"COMMAND" not in out[0] and time.time() < deadline:
    drain(0.2)
check("tui starts COMMAND", b"COMMAND" in out[0])
drain(1.0)

# Work tab active (prefix+2), selected workb.
send(b"\x022", 1.0)
text = frame_wait(lambda t: "workb" in t and "2p" in t)
check("work tab active 2p on workb", "workb" in text and "2p" in text,
      text[-700:])

# 1. Move picker excludes the pin tab.
send(b"\x02M", 1.0)
text = frame_wait(lambda t: "move to tab:" in t)
check("move picker lists solo", "move to tab: solo" in text, text[-700:])
check("move picker excludes pin tab",
      "move to tab: pinpane" not in text, text[-700:])
send(b"\x1b", 0.8)  # Esc cancels picker

# 2. Close inactive solo via its tab x. Tab bar (100 cols,
# sidebar focus so work folds): brand+plus 5, pin folded
# 1lp at 5..8, work folded with flag at 9..17, solo full
# label "  3 solo  " at 18..28, x at 26.
click(26, 0)
text = frame_wait(lambda t: "tab closed" in t)
check("inactive solo close reported", "tab closed" in text, text[-700:])
send(b"\x1b2", 1.0)  # Alt+2: work is still the active tab
text = frame_wait(lambda t: "tab 2/3" in t or "already" in t)
check("place kept: work still active, tabs 4->3",
      "tab 2/3" in text and "work" in text, text[-700:])
live = {term_id(t) for t in terminals()}
check("work panes + pinpane still alive in hc",
      {ids.get("pinpane"), ids.get("worka"), ids.get("workb")} <= live,
      f"live={live} ids={ids}")

# 3. Move pinned pane out to work; pin stays enterable.
send(b"\x021", 1.0)  # pin tab
text = frame_wait(lambda t: "pinpane" in t)
check("pin tab lands on pinpane", "pinpane" in text, text[-700:])
send(b"\x02M", 1.0)  # move picker, first row = work
text = frame_wait(lambda t: "move to tab: work" in t)
check("pin move picker lists work first",
      "move to tab: work" in text, text[-700:])
send(b"\r", 1.2)  # Enter: move pinpane to work
text = frame_wait(lambda t: "moved" in t and "work" in t)
check("pinned pane moved to work", "moved" in text, text[-700:])
text = frame()
check("work now 3p with pinpane", "3p" in text, text[-700:])
send(b"\x021", 1.0)  # back to pin tab
text = frame_wait(lambda t: "pinpane" in t)
check("pin tab still enterable on pinpane after move-out",
      "pinpane" in text, text[-700:])

if proc.poll() is None:
    send(b"\x02q", 0.5)
try:
    proc.wait(timeout=3)
except subprocess.TimeoutExpired:
    proc.kill()
os.close(master)

if CAST:
    header = {"version": 2, "width": 100, "height": 30,
              "timestamp": int(T0), "env": {"TERM": "xterm-256color"}}
    with open(CAST, "w") as f:
        f.write(json.dumps(header) + "\n")
        for ev in CAST_EVENTS:
            f.write(json.dumps(ev) + "\n")
    print(f"cast: {CAST} ({len(CAST_EVENTS)} events)")

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
