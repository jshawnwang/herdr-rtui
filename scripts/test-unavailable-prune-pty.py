#!/usr/bin/env python3
"""Real-hc PTY evidence for unavailable prune + remove-all (#754).

Usage:
  python3 scripts/test-unavailable-prune-pty.py <rtui-bin> <hc-bin> [cast-out]
Exit 0 = all pass. Isolated HOME/session; real hc + sh.

Two live shells and two panes killed in hc before rtui
starts. Persisted layouts reference the dead panes from an
ordinary tab (both), a flagged layout (one), and a pin
tab's tree (the other). Startup must auto-prune the
ordinary leaves (status `pruned 2 unavailable`, persisted
layout clean) and keep the flagged + pin-tab slots, then
the menu `?2 unavailable · remove all` row clears both
in one explicit action; the pin tab and live panes stay.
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
BASE = pathlib.Path("/tmp/rtui-unavail754")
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
    "HC_SESSION": "unavail754",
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
for name in ("a1pane", "a2pane", "deadone", "deadtwo"):
    before = {term_id(t) for t in terminals()}
    r = hc("run", "--bg", "--name", name, "--cwd", str(ALPHA), "/bin/sh")
    new = wait_for(lambda b=before: [term_id(t) for t in terminals()
                                     if term_id(t) not in b] or None) or []
    check(f"seed {name}", r.returncode == 0 and len(new) == 1,
          f"{r.stderr.strip()} new={new}")
    if new:
        ids[name] = new[0]
live = [ids.get("a1pane", ""), ids.get("a2pane", "")]
dead = [ids.get("deadone", ""), ids.get("deadtwo", "")]
for addr in dead:
    r = hc("kill", addr)
    gone = wait_for(lambda a=addr: a not in {term_id(t) for t in terminals()} or None)
    check(f"kill {addr} in hc", r.returncode == 0 and bool(gone),
          r.stderr.strip())

settings = {
    "sidebar_width": 24,
    "layout_tabs": [
        {"name": "work", "selected": dead[0], "stack": False,
         "split": {"row": [[0.34, {"leaf": live[0]}],
                            [0.33, {"leaf": dead[0]}],
                            [0.33, {"leaf": dead[1]}]]},
         "pin": None, "flagged": False},
        {"name": "bronco", "selected": live[1], "stack": False,
         "split": {"row": [[0.5, {"leaf": live[1]}],
                            [0.5, {"leaf": dead[0]}]]},
         "pin": None, "flagged": True},
        {"name": "local\u00b7deadpin", "selected": dead[1],
         "stack": False,
         "split": {"row": [[0.5, {"leaf": live[0]}],
                            [0.5, {"leaf": dead[1]}]]},
         "pin": {"machine": "local", "space": "alpha",
                 "address": live[0], "name": "deadpin"},
         "flagged": False},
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
        r, _, _ = select.select([master], [], [], 0.05)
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


deadline = time.time() + 25
while b"COMMAND" not in out[0] and time.time() < deadline:
    drain(0.2)
check("tui starts COMMAND", b"COMMAND" in out[0])
text = frame_wait(lambda t: "pruned 2 unavailable" in t)
check("status names prune", "pruned 2 unavailable" in text,
      text[-400:])
check("flagged slot row kept", "unavailable" in text)
check("bronco layout present", "bronco" in text)

# Persisted layout: ordinary clean, flagged keeps dead
# leaf, pin kept. (Persist loop writes on first frames.)
def saved():
    try:
        return json.loads((RTUI_HOME / "settings.json").read_text())
    except Exception:
        return {}

rows = wait_for(lambda: saved().get("layout_tabs") or None) or []
work = next((r for r in rows if r.get("name") == "work"), {})
bronco = next((r for r in rows if r.get("name") == "bronco"), {})
check("persisted ordinary clean",
      dead[0] not in json.dumps(work) and dead[1] not in json.dumps(work),
      json.dumps(work))
check("persisted flagged keeps dead leaf",
      dead[0] in json.dumps(bronco), json.dumps(bronco))
pinrow = next((r for r in rows if r.get("pin")), {})
check("pin tab tree keeps dead leaf before remove-all",
      dead[1] in json.dumps(pinrow), json.dumps(pinrow))

# Menu remove-all: prefix+= opens the menu; the row sits
# after close pane (19 j presses with 4 tab rows).
send(b"\x02=", 0.8)
text = frame_wait(lambda t: "remove all" in t)
check("menu shows ?2 unavailable remove all",
      "?2 unavailable" in text and "remove all" in text, text[-600:])
send(b"j" * 19, 0.5)
send(b"\r", 0.9)
text = frame_wait(lambda t: "removed 2 unavailable slots" in t)
check("status says removed 2", "removed 2 unavailable slots" in text,
      text[-400:])
rows = wait_for(lambda: [r for r in saved().get("layout_tabs", [])
                         if r.get("name") == "bronco"
                         and dead[0] not in json.dumps(r)] or None) or []
check("flagged tree clean after remove-all", bool(rows),
      json.dumps(saved().get("layout_tabs", [])))
rows = wait_for(lambda: [r for r in saved().get("layout_tabs", [])
                         if r.get("pin")
                         and dead[1] not in json.dumps(r)] or None) or []
check("pin tab tree clean after remove-all, pin stays",
      bool(rows) and live[0] in json.dumps(rows),
      json.dumps(saved().get("layout_tabs", [])))
alive = {term_id(t) for t in terminals()}
check("live panes untouched in hc", all(a in alive for a in live),
      f"alive={sorted(alive)}")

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
