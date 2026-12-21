#!/usr/bin/env python3
"""Real-hc PTY evidence for wrapper agent detection (#533).

Usage:
  python3 scripts/test-wrapper-agent-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc + sh.
Pane titles are NOT agent names: a wrapper script launches a
fake known agent child, a custom knownAgents child, an unknown
child, and a plain shell. Only the first two may be identified.
Ask sigil on this base is `:` (picker ? ask is a later merge).
"""
import fcntl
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
BASE = pathlib.Path("/tmp/rtui-wrapper533")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
WORK = BASE / "work"
BIN_DIR = BASE / "bin"
for d in (HOME, WORK, BIN_DIR, BASE / "rt", BASE / "state",
          BASE / "cfg", BASE / "cache",
          BASE / "cfg" / "herdr-rtui"):
    d.mkdir(parents=True)
(BASE / "cfg" / "herdr-rtui" / "settings.json").write_text(
    '{"knownAgents": ["myhelper"]}\n')
# Fake agent/custom/unknown children: echo what they receive.
for name in ("claude", "myhelper", "mystery"):
    (BIN_DIR / name).write_text(
        "#!/bin/sh\n"
        f"echo {name}-ready\n"
        "while IFS= read -r line; do echo \"GOT-$line\"; done\n")
    (BIN_DIR / name).chmod(0o755)
# Wrapper: foreground shell script, agent is its child.
for name in ("claude", "myhelper", "mystery"):
    (BIN_DIR / f"wrap-{name}.sh").write_text(
        f"#!/bin/sh\necho wrapper-start\n{BIN_DIR}/{name}\n")
    (BIN_DIR / f"wrap-{name}.sh").chmod(0o755)
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "wrapper533",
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


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


def run_tui(sends, cols=100, settle=0.9):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave, stderr=slave,
        env=ENV, cwd=str(WORK), close_fds=True)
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

    deadline = time.time() + 10
    while b"COMMAND" not in out and time.time() < deadline:
        drain(0.2)
    drain(1.2)
    frames = [strip(out)]
    out = b""
    for data in sends:
        if isinstance(data, (int, float)):
            drain(data)
        else:
            os.write(master, data)
            drain(settle)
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


# Seed: wrapped known agent first (selected/master), then
# custom, unknown, plain shell. Titles are not agent names.
seeds = [
    ("wrapped", ["/bin/sh", str(BIN_DIR / "wrap-claude.sh")]),
    ("custompane", ["/bin/sh", str(BIN_DIR / "wrap-myhelper.sh")]),
    ("unknownpane", ["/bin/sh", str(BIN_DIR / "wrap-mystery.sh")]),
    ("plainpane", ["/bin/sh"]),
]
for name, argv in seeds:
    r = hc("run", "--bg", "--name", name, "--cwd", str(WORK), *argv)
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# Picker identifies wrapper agent by label, not pane title.
frames = run_tui([b"?@cl", 0.8, b"\t", 0.8, b"\x1b"])
joined = "".join(frames)
check("wrapper agent in @ picker",
      "wrapped" in joined and "agent" in joined, joined[-600:])

# Custom knownAgents child identified.
frames = run_tui([b"?@myh", 0.8, b"\t", 0.8, b"\x1b"])
joined = "".join(frames)
check("custom knownAgents in @ picker",
      "custompane" in joined and "agent" in joined, joined[-300:])

# Unknown child is a pane, never an agent.
frames = run_tui([b"?@unknownpane hi533\r", 0.8, b"\x1b"])
joined = "".join(frames)
check("unknown child not agent",
      "unknown" in joined and "GOT-" not in joined, joined[-300:])

# Plain shell is a pane, never an agent.
frames = run_tui([b"?@plainpane hi533\r", 0.8, b"\x1b"])
joined = "".join(frames)
check("plain shell not agent",
      "unknown" in joined and "GOT-" not in joined, joined[-300:])

# Master ask (current `:` sigil) routes labelled to the
# wrapper agent child, which echoes it back.
frames = run_tui([b"?hello-wrapper533\r", 2.0])
joined = "".join(frames)
check("master ask reaches wrapper agent",
      "GOT-" in joined and "hello-wrapper533" in joined, joined[-600:])

# Direct @claude ask routes to the wrapped pane.
frames = run_tui([b"?@claude direct533\r", 2.0])
joined = "".join(frames)
check("direct @claude ask reaches wrapper agent",
      "GOT-" in joined and "direct533" in joined, joined[-600:])

# HANDOVER pill labels the detected agent.
frames = run_tui([b"\x02o", 0.8, b"\x02o"])
joined = "".join(frames)
check("handover pill agent label",
      "HANDOVER" in joined and "claude" in joined, joined[-600:])

if FAIL:
    print(f"wrapper-agent PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("wrapper-agent PTY: PASS (all cases)")
