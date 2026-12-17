#!/usr/bin/env python3
"""Real-hc PTY evidence for space instances (#459).

Isolated HOME/session: seeds one hc terminal in a workdir,
drives herdr-rtui in a PTY:
  prefix+n (new space same workdir, inline rename typing)
  prefix+c (inherits space identity labels)
  prefix+, (rename later)
  Alt+Shift+Down (cycle spaces)
  prefix+n + Enter (keeps folder name; duplicate allowed)
  help/locked guards (prefix+n does not create)
  restart (labels persist, spaces still distinct)
Labels are checked with `hc get --json`, not screen text
alone. Usage:
  python3 scripts/test-space-instances-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass.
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

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
BASE = pathlib.Path("/tmp/rtui-space-instances")
shutil.rmtree(BASE, ignore_errors=True)
WORK = BASE / "proj"
WORK.mkdir(parents=True)
for d in ("home", "rt", "state", "cfg", "cache"):
    (BASE / d).mkdir()
ENV = {
    **os.environ,
    "HOME": str(BASE / "home"),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "spaceinst",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV, capture_output=True, text=True)


def terminals():
    out = hc("ls", "--json").stdout
    try:
        return json.loads(out).get("terminals", [])
    except Exception:
        return []


def labels(name):
    out = hc("get", name, "--json").stdout
    try:
        return json.loads(out).get("labels", {})
    except Exception:
        return {}


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


def run_tui(sends, cols=100):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave, stderr=slave,
        env=ENV, cwd=str(WORK), close_fds=True)
    os.close(slave)
    out = b""

    def drain(sec=0.8):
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

    deadline = time.time() + 10
    while b"Pane" not in out and time.time() < deadline:
        drain(0.2)
    drain(0.8)
    frames = []
    for data in sends:
        os.write(master, data)
        drain(1.0)
        frames.append(strip(out))
        out = b""
    if proc.poll() is None:
        os.write(master, b"\x02q")
        drain(0.5)
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
    os.close(master)
    return frames


# Seed: one legacy terminal in the workdir.
r = hc("run", "--bg", "--name", "seed", "--cwd", str(WORK), "/bin/sh")
check("seed terminal", r.returncode == 0, r.stderr.strip())
time.sleep(1)
check("seed listed", len(terminals()) == 1, str(terminals()))

PREFIX = b"\x02"
frames = run_tui([
    PREFIX + b"n",          # new space, inline rename (folder pre-selected)
    b"alpha",               # typing replaces default
    b"\r",                  # Enter commits
    PREFIX + b"c",          # new pane inherits space
])
check("prefix+n status", "new space" in frames[0], frames[0][-200:])
terms = terminals()
check("3 terminals after n+c", len(terms) == 3, str([t.get("name") for t in terms]))
labs = [labels(t["name"]) for t in terms if t.get("name") != "seed"]
ids = {l.get("rtui.space.id") for l in labs}
names = {l.get("rtui.space.name") for l in labs}
check("inherit same instance id", len(ids) == 1 and None not in ids, str(labs))
check("renamed alpha labels", names == {"alpha"}, str(labs))
check("seed still legacy", labels("seed") == {}, str(labels("seed")))

frames = run_tui([
    PREFIX + b",",                  # rename current (alpha)
    b"\x7f\x7f\x7f\x7f\x7fbeta",    # erase + type beta
    b"\r",
    b"\x1b[1;4B",                   # Alt+Shift+Down cycle space
    PREFIX + b"n",                  # another space same workdir
    b"\r",                          # Enter keeps folder name proj
])
terms = terminals()
labs = [labels(t["name"]) for t in terms]
all_ids = [l.get("rtui.space.id") for l in labs if l.get("rtui.space.id")]
all_names = sorted(l.get("rtui.space.name", "") for l in labs if l)
check("rename beta labels", "beta" in all_names, str(labs))
check("second instance proj", "proj" in all_names, str(labs))
# beta = legacy seed adopted on rename; alpha + proj = prefix+n instances
check("three distinct instances", len(set(all_ids)) == 3, str(all_ids))
count_before = len(terms)

# Guards: help open, then prefix+n must not create.
run_tui([PREFIX + b"?", PREFIX + b"n", b"\x1b"])
check("help guard no create", len(terminals()) == count_before,
      f"{len(terminals())} vs {count_before}")
# Locked: Ctrl+g, prefix+n goes to program, no create.
run_tui([b"\x07", PREFIX + b"n", b"\x07"])
check("locked guard no create", len(terminals()) == count_before,
      f"{len(terminals())} vs {count_before}")

# Restart persistence: sidebar shows both spaces.
frames = run_tui([b"r"])
check("restart shows beta", "beta" in frames[0])
check("restart shows proj", "proj" in frames[0])

for t in terminals():
    hc("kill", t["name"])
    hc("rm", t["name"])
hc("server", "stop")
print("RESULT", "PASS" if not FAIL else f"FAIL {FAIL}")
sys.exit(1 if FAIL else 0)
