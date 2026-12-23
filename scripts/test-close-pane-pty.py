#!/usr/bin/env python3
"""Real-hc PTY evidence for close-pane fallback (refs #629).

Usage:
  python3 scripts/test-close-pane-pty.py <rtui-bin> <hc-bin> [cast-out]
Exit 0 = all pass. Isolated HOME/session; real hc + sh.

Alpha space seeds one shell, beta another. Three splits make a
4-pane alpha tree with the latest pane selected; menu
"close pane" must land on the previous pane in the same tab
(count drops to 3, no unavailable ghost, typing marker lands
in an alpha pane, never beta). Then that pane is killed
externally via `hc kill`; refresh must land on the previous
remaining pane (count drops to 2, no ghost).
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
BASE = pathlib.Path("/tmp/rtui-closepane629")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
ALPHA = BASE / "alpha"
BETA = BASE / "beta"
for d in (HOME, ALPHA, BETA, BASE / "rt", BASE / "state",
          BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "closepane629",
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


def read_term(tid):
    return hc("read", tid, "--lines", "50").stdout


def wait_for(fn, timeout=25.0, step=0.4):
    """Poll fn until truthy; return its last value.

    Fixed sleeps flake under load (seed/marker races);
    every state the script asserts on is polled instead.
    """
    end = time.time() + timeout
    val = fn()
    while not val and time.time() < end:
        time.sleep(step)
        val = fn()
    return val


def wait_marker(marker, timeout=25.0):
    def probe():
        hits = [term_id(t) for t in terminals()
                if marker in read_term(term_id(t))]
        return hits or None
    return wait_for(probe, timeout) or []


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
r = hc("run", "--bg", "--name", "a1pane", "--cwd", str(ALPHA), "/bin/sh")
seeded = wait_for(lambda: terminals() or None)
check("seed a1pane", r.returncode == 0 and bool(seeded),
      r.stderr.strip())

proc = subprocess.Popen(
    [BIN, "--hc-path", HC], stdin=slave, stdout=slave,
    stderr=slave, env=ENV, cwd=str(ALPHA), close_fds=True)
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
    """Resize wiggle forces a full redraw; return its text."""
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


deadline = time.time() + 25
while b"COMMAND" not in out and time.time() < deadline:
    drain(0.2)
check("tui starts COMMAND", b"COMMAND" in out)
drain(1.0)


def frame_wait(pred, timeout=25.0):
    """Redraw frames until pred(text) holds; return text."""
    end = time.time() + timeout
    text = frame()
    while not pred(text) and time.time() < end:
        drain(0.5)
        text = frame()
    return text


# Three splits beside: 4-pane tree, latest selected.
# Poll hc until each split pane exists before the next.
for want in (2, 3, 4):
    send(b"\x02v", 0.8)
    wait_for(lambda w=want: len(terminals()) >= w or None)
text = frame_wait(lambda t: "4p" in t)
check("4-pane tree", "4p" in text, "")
check("no unavailable before close",
      not re.search(r"t\d+ unavailable", text))

# Beta pane created after the splits, so it is the closed
# latest pane's global-index successor in another space:
# index-clamp fallback would land there (the bug).
before_beta = {term_id(t) for t in terminals()}
r = hc("run", "--bg", "--name", "b1pane", "--cwd", str(BETA), "/bin/sh")
beta = wait_for(lambda: [term_id(t) for t in terminals()
                         if term_id(t) not in before_beta] or None) or []
check("seed b1pane after splits",
      r.returncode == 0 and len(beta) == 1,
      f"{r.stderr.strip()} beta={beta}")
drain(1.0)

# Stack view, then menu close pane (row 14: j x14, Enter).
send(b"\x02S", 0.8)
send(b"\x02=", 0.8)
text = frame_wait(lambda t: "close pane" in t)
check("menu shows close pane", "close pane" in text)
send(b"j" * 14, 0.5)
send(b"\r", 0.8)
text = frame_wait(lambda t: "3p" in t and "4p" not in t)
check("count drops 4p -> 3p", "3p" in text and "4p" not in text)
ghost = re.search(r".{0,40}t\d+ unavailable.{0,20}", text)
check("no ghost unavailable after menu close", not ghost,
      ghost.group(0) if ghost else "")

# Typing lands in the previous alpha pane, never beta.
send(b"i", 0.5)
send(b"echo MARK629A\r", 0.8)
marked = wait_marker("MARK629A")
if not marked:  # typing may have raced the mode switch
    send(b"echo MARK629A\r", 0.8)
    marked = wait_marker("MARK629A")
send(b"\x02\x1b", 0.8)
check("marker in exactly one pane", len(marked) == 1, str(marked))
check("marker not in beta pane",
      bool(marked) and marked[0] not in beta,
      f"marked={marked} beta={beta}")

# External death of the selected pane: same neighbor rule.
if marked:
    r = hc("kill", marked[0])
    gone = wait_for(lambda: marked[0] not in
                    {term_id(t) for t in terminals()} or None)
    check("external hc kill", r.returncode == 0 and bool(gone),
          r.stderr.strip())
    text = frame_wait(lambda t: "2p" in t and "3p" not in t)
    check("count drops 3p -> 2p after external kill",
          "2p" in text and "3p" not in text)
    # Ghost title is "<addr> unavailable"; the honest
    # "attach unavailable for tN" status toast is fine.
    ghost = re.search(r".{0,40}t\d+ unavailable.{0,20}", text)
    check("no ghost unavailable after external kill", not ghost,
          ghost.group(0) if ghost else "")
    send(b"i", 0.5)
    send(b"echo MARK629B\r", 0.8)
    marked_b = wait_marker("MARK629B")
    if not marked_b:
        send(b"echo MARK629B\r", 0.8)
        marked_b = wait_marker("MARK629B")
    send(b"\x02\x1b", 0.8)
    check("marker B in exactly one remaining pane",
          len(marked_b) == 1 and marked_b[0] != marked[0], str(marked_b))
    check("marker B not in beta pane",
          not beta or (marked_b and marked_b[0] not in beta),
          f"marked_b={marked_b} beta={beta}")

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
