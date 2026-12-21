#!/usr/bin/env python3
"""Real-hc PTY evidence for agent pane marker + ask identity (#551).

Usage:
  python3 scripts/test-agent-marker-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc + sh.
Pane titles are NOT agent names: a wrapper script launches a
fake known agent child in `agentpane`; `plainpane` is a plain
shell in the same space. Only the wrapper pane may show `◆`.
Ask from the plain pane must name origin -> target in the
overlay and the sent toast; delivered text is origin only.
"""
import fcntl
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
BASE = pathlib.Path("/tmp/rtui-agent551")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
WORK = BASE / "work"
BIN_DIR = BASE / "bin"
for d in (HOME, WORK, BIN_DIR, BASE / "rt", BASE / "state",
          BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
# Fake known agent child: echo what it receives.
(BIN_DIR / "claude").write_text(
    "#!/bin/sh\n"
    "echo claude-ready\n"
    "while IFS= read -r line; do echo \"GOT-$line\"; done\n")
(BIN_DIR / "claude").chmod(0o755)
# Wrapper: foreground shell script, agent is its child.
(BIN_DIR / "wrap-claude.sh").write_text(
    f"#!/bin/sh\necho wrapper-start\n{BIN_DIR}/claude\n")
(BIN_DIR / "wrap-claude.sh").chmod(0o755)
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "agent551",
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


def run_tui(sends, cols=100, settle=0.9, extra=()):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC, *extra], stdin=slave, stdout=slave,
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

    deadline = time.time() + 10
    while b"COMMAND" not in out and time.time() < deadline:
        drain(0.2)
    drain(1.2)
    # Force a full redraw: incremental diffs split the
    # sidebar text this script checks for.
    for w in (cols - 2, cols):
        fcntl.ioctl(master, termios.TIOCSWINSZ,
                    struct.pack("HHHH", 30, w, 0, 0))
        os.kill(proc.pid, signal.SIGWINCH)
        drain(0.6)
    frames = [strip(out)]
    out = b""
    for data in sends:
        if isinstance(data, tuple) and data[0] == "resize":
            fcntl.ioctl(master, termios.TIOCSWINSZ,
                        struct.pack("HHHH", 30, data[1], 0, 0))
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
        drain(0.5)
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
    os.close(master)
    return frames


# Seed: wrapper agent first, plain shell second, same space.
seeds = [
    ("agentpane", ["/bin/sh", str(BIN_DIR / "wrap-claude.sh")]),
    ("plainpane", ["/bin/sh"]),
]
for name, argv in seeds:
    r = hc("run", "--bg", "--name", name, "--cwd", str(WORK), *argv)
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# Sidebar: wrapper agent gets ◆, plain shell does not.
frames = run_tui([])
joined = "".join(frames)
check("wrapper agent pane shows ◆",
      re.search(r"◆\s+agentpane", joined) is not None, joined[-600:])
check("plain shell pane has no ◆",
      re.search(r"◆\s+plainpane", joined) is None, joined[-600:])

# Ask from the plain pane: overlay names source -> target
# before Enter; toast names both panes after send.
frames = run_tui([b"j", b"?", 0.8, b"hello551\r", 2.0,
                  ("resize", 98), ("resize", 100)])
joined = "".join(frames)
check("ask overlay source -> target",
      re.search(r"plainpane → ◆agentpane·t\d+", joined) is not None,
      joined[-800:])
check("ask sent toast names both panes",
      "ask sent plainpane → agentpane" in joined, joined[-800:])

# Delivered text in the agent pane carries the origin only
# (name + short pane id, no dest).
r = hc("read", "agentpane", "--lines", "50")
delivered = r.stdout + r.stderr
check("delivered ask origin only with id",
      re.search(
          r"\[ask · plainpane·t\d+ · [^]]+ · human\] hello551",
          delivered) is not None
      and "→ agentpane" not in delivered,
      delivered[-600:])

# Folded space row shows the agent count; expanded does not.
frames = run_tui([b"\t", b"h", 0.8])
joined = "".join(frames)
check("folded space shows ◆1", "◆1" in joined, joined[-800:])

# Ascii icon set: @ marker, folded @1.
frames = run_tui([b"\t", b"h", 0.8], extra=("--icons", "ascii"))
joined = "".join(frames)
check("ascii agent pane shows @",
      re.search(r"@\s+agentpane", joined) is not None, joined[-800:])
check("ascii folded space shows @1", "@1" in joined, joined[-800:])

if FAIL:
    print(f"agent-marker PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("agent-marker PTY: PASS (all cases)")
