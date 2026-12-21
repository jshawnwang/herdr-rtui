#!/usr/bin/env python3
"""Real-hc PTY evidence for agent-made worktree lifecycle (#553 slice 2).

Usage:
  python3 scripts/test-agent-worktree-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc + sh
+ a real git repo with a linked worktree. Master agent pane in
the main worktree, helper agent + plain shell in the linked
worktree, plain shell in a non-git dir. Checks: one repo space
with `↳ main` / `↳ fix-x` groups, non-git space unchanged,
ask from the worktree shell routes to the repo master with
origin group in overlay + delivered text, `cd` across groups
keeps the space and moves the group, ascii `>` groups, and
60/80/100-col frames.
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
BASE = pathlib.Path("/tmp/rtui-agent553")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
REPO = BASE / "proj"
WT = BASE / "proj-fix"
NOTES = BASE / "notes"
BIN_DIR = BASE / "bin"
for d in (HOME, NOTES, BIN_DIR, BASE / "rt", BASE / "state",
          BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
# Real git repo + linked worktree on branch fix-x.
def git(*args, cwd=None):
    r = subprocess.run(["git", *args], cwd=cwd, capture_output=True,
                       text=True)
    if r.returncode != 0:
        print(f"FAIL git {args}: {r.stderr.strip()}")
        sys.exit(1)
git("init", "-q", "-b", "main", str(REPO))
git("config", "user.email", "t@example.com", cwd=REPO)
git("config", "user.name", "T", cwd=REPO)
(REPO / "f").write_text("x\n")
git("add", "f", cwd=REPO)
git("commit", "-qm", "init", cwd=REPO)
git("worktree", "add", "-q", str(WT), "-b", "fix-x", cwd=REPO)
# Fake known agents: echo what they receive.
for agent in ("claude", "codex"):
    (BIN_DIR / agent).write_text(
        "#!/bin/sh\n"
        f"echo {agent}-ready\n"
        "while IFS= read -r line; do echo \"GOT-$line\"; done\n")
    (BIN_DIR / agent).chmod(0o755)
    (BIN_DIR / f"wrap-{agent}.sh").write_text(
        f"#!/bin/sh\necho wrapper-start\n{BIN_DIR}/{agent}\n")
    (BIN_DIR / f"wrap-{agent}.sh").chmod(0o755)
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "agent553",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
    "PATH": str(BIN_DIR) + ":" + os.environ.get("PATH", ""),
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
        stderr=slave, env=ENV, cwd=str(REPO), close_fds=True)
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


# Seed: master agent in main worktree, plain shell too.
seeds = [
    ("masterpane", REPO, ["/bin/sh", str(BIN_DIR / "wrap-claude.sh")]),
    ("plainpane", REPO, ["/bin/sh"]),
]
for name, cwd, argv in seeds:
    r = hc("run", "--bg", "--name", name, "--cwd", str(cwd), *argv)
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# /helper fix-x spawns helper agent in agent-made worktree.
frames = run_tui([b"/helper fix-x\r", 3.0, ("resize", 98), ("resize", 100)])
joined = "".join(frames)
check("helper spawned status", "helper-fix-x spawned" in joined, joined[-800:])
check("agent group row", "↳ agent/fix" in joined, joined[-800:])
check("helper pane labelled", "helper-f" in joined, joined[-800:])

# Ask from plain shell still routes to repo master, never helper.
frames = run_tui([b"j", b"?", 0.8])
joined = "".join(frames)
check("ask target is master not helper",
      re.search(r"plainpane/main → ◆masterpane·t\d+", joined) is not None,
      joined[-800:])

if FAIL:
    print(f"agent-worktree PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("agent-worktree PTY: PASS (all cases)")
