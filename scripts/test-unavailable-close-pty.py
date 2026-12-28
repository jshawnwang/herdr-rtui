#!/usr/bin/env python3
"""Real-hc PTY evidence for unavailable-row close (refs #638).

Usage:
  python3 scripts/test-unavailable-close-pty.py <rtui-bin> <hc-bin> [cast-out]
Exit 0 = all pass. Isolated HOME/session; real hc + sh.

Three shells seed in one space; the third is killed in hc
before rtui starts, while persisted layout tabs still
reference it — the flagged layout keeps it as an honest
`unavailable` slot row grouped under that layout (refs
#754: main/ordinary leaves auto-prune, flagged keep), outside
the active work tab's
tree, with another tab open (the reported trap state).
Phase 1 closes it via the sidebar row `x` (selected row,
right edge). Phase 2 re-seeds and closes via `prefix+x`.
Both must remove only the slot: the work tab and its two
live panes stay, status says "unavailable slot removed".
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
BASE = pathlib.Path("/tmp/rtui-unavail638")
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
    "HC_SESSION": "unavail638",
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


# Seed a1/a2/dead, then kill dead in hc: the slot is a
# pane referenced by layouts but gone from the core.
ids = {}
for name in ("a1pane", "a2pane", "deadpane"):
    before = {term_id(t) for t in terminals()}
    r = hc("run", "--bg", "--name", name, "--cwd", str(ALPHA), "/bin/sh")
    new = wait_for(lambda b=before: [term_id(t) for t in terminals()
                                     if term_id(t) not in b] or None) or []
    check(f"seed {name}", r.returncode == 0 and len(new) == 1,
          f"{r.stderr.strip()} new={new}")
    if new:
        ids[name] = new[0]
dead = ids.get("deadpane", "")
r = hc("kill", dead)
gone = wait_for(lambda: dead not in {term_id(t) for t in terminals()} or None)
check("kill deadpane in hc", r.returncode == 0 and bool(gone),
      r.stderr.strip())
live = [ids.get("a1pane", ""), ids.get("a2pane", "")]


def seed_settings():
    settings = {
        "sidebar_width": 24,
        "layout_tabs": [
            {"name": "work", "selected": live[1], "stack": False,
             "split": {"row": [[0.5, {"leaf": live[0]}],
                                [0.5, {"leaf": live[1]}]]},
             "pin": None, "flagged": False},
            {"name": "shared", "selected": live[1], "stack": False,
             "split": {"row": [[0.5, {"leaf": live[1]}],
                                [0.5, {"leaf": dead}]]},
             "pin": None, "flagged": True},
        ],
    }
    (RTUI_HOME / "settings.json").write_text(json.dumps(settings))


def run_phase(label, close):
    seed_settings()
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
    check(f"{label}: tui starts COMMAND", b"COMMAND" in out[0])
    drain(1.0)
    # Work tab (prefix+1): tree a1/a2, slot outside it.
    send(b"\x021", 0.8)
    # Slot row reads just "unavailable" under the main
    # space (address prefix stripped in row text).
    text = frame_wait(lambda t: "unavailable" in t)
    check(f"{label}: unavailable slot row visible",
          "unavailable" in text)
    check(f"{label}: work tab 2p", "2p" in text)
    # Select the slot row: sidebar rows machine/alpha/
    # a1/a2/shared/slot at y=1..6 (0-based), click (5,6).
    # The synthesized slot groups under its owning
    # flagged layout (refs #754), not fake main.
    def click(x, y):
        send(f"\x1b[<0;{x + 1};{y + 1}M".encode(), 0.4)
        send(f"\x1b[<0;{x + 1};{y + 1}m".encode(), 0.6)
    click(5, 6)
    text = frame()
    check(f"{label}: slot still there after select",
          "unavailable" in text)
    if close == "row-x":
        # Row x at the sidebar right edge (width 24,
        # divider at x=23, x cell at x=22), slot row y=6.
        click(22, 6)
    else:
        send(b"\x02x", 0.9)
    text = frame_wait(lambda t: "unavailable slot removed" in t)
    check(f"{label}: status says slot removed",
          "unavailable slot removed" in text)
    text = frame()
    check(f"{label}: slot row gone",
          "?  unavailable" not in text
          and "?   unavailable" not in text)
    check(f"{label}: work tab still 2p", "2p" in text)
    alive = {term_id(t) for t in terminals()}
    check(f"{label}: live panes untouched in hc",
          all(a in alive for a in live), f"alive={sorted(alive)}")
    if proc.poll() is None:
        send(b"\x02q", 0.5)
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
    os.close(master)


run_phase("row-x", "row-x")
run_phase("prefix-x", "prefix-x")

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
