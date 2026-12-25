#!/usr/bin/env python3
"""Real-hc PTY evidence for stack persist/restore (#645).

Usage:
  python3 scripts/test-stack-restore-pty.py <rtui-bin> <hc-bin>
  CAST_OUT=/path/file.cast python3 scripts/test-stack-restore-pty.py ...
Exit 0 = all pass. Isolated HOME/session; real hc + sh.

Phase 1: build a 3-pane tree, stack off, flag it `bronco`,
open a second tab and stack a pane into it, return to
bronco, quit.
Phase 2 (restart): lands bronco (last active) still split
(prefix+c opens a new tab, bronco stays 3p); the other tab
restarts stacked (title row, prefix+c grows it to 3p).
Phase 3 (hand-edited settings): duplicate flagged row +
second ordinary main + dead single-pane `work` tab marked
active; restart lands work on its honest unavailable slot
and names the duplicate in the status bar.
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
BASE = pathlib.Path("/tmp/rtui-tab645")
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
    "HC_SESSION": "tab645",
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


for name in ("pane1", "pane2", "pane3", "zpane"):
    r = hc("run", "--bg", "--name", name, "--cwd", str(WORK), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# Phase 1: bronco flagged split 3p + stacked tab 2p,
# back on bronco, quit.
frames = run_tui([
    b"\x02c", 2.0,          # stack pane (tree 2)
    b"\x02c", 2.0,          # stack pane (tree 3)
    b"\x02S", 1.0,          # stack off -> split view
    b"\x02P", 1.0,          # flag layout prompt
    b"bronco\r", 1.5,       # flagged, active
    b"\x02c", 2.5,          # split tab: prefix+c = new tab
    b"\x02c", 2.5,          # new tab stacked: pane in stack (2p)
    b"\x1b1", 1.5,          # Alt+1 back to bronco
    ("resize", 98), ("resize", 100),
])
joined = "".join(frames)
check("phase1 bronco flagged 3p", "bronco\u00b73p" in joined,
      joined[-900:])
path = settings_path()
check("phase1 settings written", path is not None)
settings = json.loads(path.read_text()) if path else {}
rows = settings.get("layout_tabs", [])
bronco = [r for r in rows if r.get("name") == "bronco"]
check("phase1 bronco row stack=false active=true",
      len(bronco) == 1 and bronco[0].get("stack") is False
      and bronco[0].get("active") is True
      and bronco[0].get("flagged") is True,
      json.dumps(rows))
stacked = [r for r in rows if r.get("name") != "bronco"
           and r.get("stack") is True]
check("phase1 stacked tab row stack=true", bool(stacked),
      json.dumps(rows))

# Phase 2: restart lands bronco split; other tab stacked.
frames = run_tui([
    b"\x1b2", 1.5,          # Alt+2 stacked tab
    ("resize", 98), ("resize", 100),
    b"\x02c", 2.5,          # stacked: pane in stack -> 3p
    ("resize", 98), ("resize", 100),
    b"\x1b1", 1.5,          # Alt+1 bronco
    b"\x02c", 2.5,          # split: prefix+c = new tab
    ("resize", 98), ("resize", 100),
])
check("phase2 restart lands bronco (full label, last active)",
      "bronco\u00b73p" in frames[0], frames[0][-900:])
joined = "".join(frames)
check("phase2 stacked tab restarts stacked (grows to 3p)",
      "\u00b73p" in joined and "\u25b8" in joined,
      joined[-900:])
check("phase2 bronco restarts split (prefix+c new tab, stays 3p)",
      "1b\u00b73p" in joined and "bronco\u00b74p" not in joined,
      joined[-900:])

# Phase 3: duplicate flagged + second main + dead work.
path = settings_path()
settings = json.loads(path.read_text())
rows = settings.get("layout_tabs", [])
bronco = next(r for r in rows if r.get("name") == "bronco")
for r in rows:
    r["active"] = False
rows.append(dict(bronco))  # duplicate flagged layout
rows.append({"name": "main", "selected": "t1", "stack": True,
             "split": None, "pin": None, "flagged": False,
             "active": False})
rows.append({"name": "work", "selected": "t99", "stack": True,
             "split": None, "pin": None, "flagged": False,
             "active": True})
settings["layout_tabs"] = rows
path.write_text(json.dumps(settings))

frames = run_tui([("resize", 98), ("resize", 100)])
joined = "".join(frames)
check("phase3 restart lands dead work tab on unavailable slot",
      "pane unavailable \u2014 gone, never replaced" in joined
      and "local\u00b7unavail" in joined
      and "attach unavailable for t99" in joined,
      joined[-1200:])
check("phase3 duplicate flagged named in status",
      "duplicate flagged" in joined, joined[-1200:])
check("phase3 bronco still present once (folded 1b)",
      "1b\u00b73p" in joined, joined[-1200:])

if CAST_OUT:
    header = {
        "version": 2, "width": 100, "height": 30,
        "timestamp": int(CAST_T0),
        "env": {"TERM": "xterm-256color"},
    }
    with open(CAST_OUT, "w") as f:
        f.write(json.dumps(header) + "\n")
        for ev in CAST_EVENTS:
            f.write(json.dumps(ev) + "\n")
    print(f"cast: {CAST_OUT} ({len(CAST_EVENTS)} events)")

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
