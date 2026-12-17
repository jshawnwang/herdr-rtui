#!/usr/bin/env python3
"""Real two-core PTY evidence for cross-machine new pane (refs #461).

Local hc + a second hc (separate HOME/session) registered as
machine `box` via `hc machine add --via 'env ... sh -c'
--install`. The remote core is seeded first with a legacy
(unlabelled) terminal -- the "old session" shape -- then
herdr-rtui is driven in a PTY:

  Alt+Shift+Right  land on the remote pane
  prefix+c         new pane in stack -> box/tN, cwd inherited,
                   legacy space adopted (labels on both),
                   typing lands in the remote shell
  prefix+v         split beside -> box/tN
  prefix+-         split below -> box/tN
  stack off + prefix+c   new tab -> box/tN
  prefix+n         new space from remote pane -> box/tN,
                   distinct space instance
  sidebar click box row + Enter -> new terminal on box

Every step asserts the local terminal count never grows and
the new address is `box/tN` in `hc ls --json` (not screen
text alone). Usage:
  python3 scripts/test-cross-machine-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. A real second physical machine / ssh /
Tailscale route stays UNVERIFIED; this is two real hc cores
on one host, which is exactly the routing under test.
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
BASE = pathlib.Path("/tmp/rtui-cross-machine")
shutil.rmtree(BASE, ignore_errors=True)


def side_env(side, session):
    root = BASE / side
    for d in ("home", "rt", "state", "cfg", "cache", "proj"):
        (root / d).mkdir(parents=True, exist_ok=True)
    return {
        **os.environ,
        "HOME": str(root / "home"),
        "XDG_RUNTIME_DIR": str(root / "rt"),
        "XDG_STATE_HOME": str(root / "state"),
        "XDG_CONFIG_HOME": str(root / "cfg"),
        "XDG_CACHE_HOME": str(root / "cache"),
        "HC_SESSION": session,
        "TERM": "xterm-256color",
        "SHELL": "/bin/sh",
    }


ENV = side_env("local", "local1")
RENV = side_env("remote", "remote1")
FAIL = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def hc(*args, env=ENV):
    return subprocess.run([HC, *args], env=env, capture_output=True, text=True)


def terminals():
    try:
        return json.loads(hc("ls", "--json").stdout).get("terminals", [])
    except Exception:
        return []


def addresses():
    return [t.get("address", "") for t in terminals()]


def local_count():
    return sum(1 for a in addresses() if "/" not in a)


def labels(address):
    try:
        return json.loads(hc("get", address, "--json").stdout).get("labels", {})
    except Exception:
        return {}


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


def run_tui(sends, cols=100):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave, stderr=slave,
        env=ENV, cwd=str(BASE / "local" / "proj"), close_fds=True)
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
        if isinstance(data, (int, float)):
            drain(data)
            frames.append(strip(out))
            out = b""
            continue
        os.write(master, data)
        drain(1.2)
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


def new_box_terminal(before):
    """The one new box/tN address since `before`, else None."""
    fresh = [a for a in addresses() if a not in before]
    box = [a for a in fresh if a.startswith("box/")]
    return box[0] if len(fresh) == 1 and len(box) == 1 else None


# Seed remote first (legacy, unlabelled), then local.
r = hc("run", "--bg", "--name", "seed", "--cwd",
       str(BASE / "remote" / "proj"), "/bin/sh", env=RENV)
check("remote seed", r.returncode == 0, r.stderr.strip())
r = hc("run", "--bg", "--name", "localseed", "--cwd",
       str(BASE / "local" / "proj"), "/bin/sh")
check("local seed", r.returncode == 0, r.stderr.strip())
time.sleep(1)

via = (
    f"env HOME={BASE}/remote/home XDG_RUNTIME_DIR={BASE}/remote/rt "
    f"XDG_STATE_HOME={BASE}/remote/state XDG_CONFIG_HOME={BASE}/remote/cfg "
    f"XDG_CACHE_HOME={BASE}/remote/cache "
    f"PATH={BASE}/remote/home/.local/bin:/usr/bin:/bin sh -c"
)
r = hc("machine", "add", "--install", "--name", "box",
       "--session", "remote1", "--via", via)
check("machine add box", r.returncode == 0, r.stderr.strip())
check("seed visible as box/t1", "box/t1" in addresses(), str(addresses()))
check("one local terminal", local_count() == 1, str(addresses()))

PREFIX = b"\x02"
ALT_SHIFT_RIGHT = b"\x1b[1;4C"

# prefix+c from the remote pane (stack default on).
before = addresses()
frames = run_tui([
    ALT_SHIFT_RIGHT,                 # land on box seed
    PREFIX + b"c",                   # new pane in stack
    b"echo typed-on-box > typed.txt\r",  # typing lands remotely
    1.0,
])
addr = new_box_terminal(before)
check("prefix+c lands on box", addr is not None,
      f"{before} -> {addresses()}")
check("prefix+c no local spawn", local_count() == 1, str(addresses()))
if addr:
    term = next(t for t in terminals() if t["address"] == addr)
    check("prefix+c cwd inherited",
          term.get("cwd") == str(BASE / "remote" / "proj"), str(term))
    seed_lab, new_lab = labels("box/t1"), labels(addr)
    check("legacy remote space adopted",
          bool(seed_lab.get("rtui.space.id"))
          and seed_lab.get("rtui.space.id") == new_lab.get("rtui.space.id"),
          f"seed={seed_lab} new={new_lab}")
typed = BASE / "remote" / "proj" / "typed.txt"
check("typing landed in remote shell",
      typed.exists() and "typed-on-box" in typed.read_text(),
      str(typed))

# Splits + stack-off new tab + prefix+n, all from remote panes.
# Each run_tui restarts rtui; Alt+Shift+Right lands on box.
for name, keys in [
    ("prefix+v split beside", [PREFIX + b"v"]),
    ("prefix+- split below", [PREFIX + b"-"]),
    ("stack-off prefix+c new tab",
     [PREFIX + b"S", PREFIX + b"c"]),  # prefix+Shift+s, prefix+c
]:
    before = addresses()
    run_tui([ALT_SHIFT_RIGHT, *keys])
    check(f"{name} lands on box", new_box_terminal(before) is not None,
          f"{before} -> {addresses()}")
    check(f"{name} no local spawn", local_count() == 1, str(addresses()))

before = addresses()
run_tui([ALT_SHIFT_RIGHT, PREFIX + b"n", b"\r"])  # new space, keep name
addr = new_box_terminal(before)
check("prefix+n lands on box", addr is not None,
      f"{before} -> {addresses()}")
check("prefix+n no local spawn", local_count() == 1, str(addresses()))
if addr:
    ids = {labels(a).get("rtui.space.id") for a in addresses()
           if a.startswith("box/")}
    check("prefix+n distinct instance",
          labels(addr).get("rtui.space.id") in ids and len(ids) >= 2,
          str(ids))

# Sidebar machine row: click selects the machine, Enter spawns
# on it. Row from the live snapshot frame (100x30, same size).
snap = subprocess.run([BIN, "--hc-path", HC, "--snapshot"],
                      env=ENV, capture_output=True, text=True)
row = next((i + 1 for i, line in enumerate(snap.stdout.splitlines())
            if "box" in line and ("▾" in line or "▸" in line)), None)
check("snapshot shows box machine row", row is not None,
      snap.stdout[:400])
if row:
    before = addresses()
    click = f"\x1b[<0;6;{row}M\x1b[<0;6;{row}m".encode()
    run_tui([click, b"\r"])
    check("sidebar Enter lands on box",
          new_box_terminal(before) is not None,
          f"{before} -> {addresses()}")
    check("sidebar Enter no local spawn", local_count() == 1,
          str(addresses()))

for t in terminals():
    hc("kill", t["address"])
    hc("rm", t["address"])
hc("server", "stop")
hc("server", "stop", env=RENV)
print("RESULT", "PASS" if not FAIL else f"FAIL {FAIL}")
sys.exit(1 if FAIL else 0)
