#!/usr/bin/env python3
"""Real-hc PTY evidence for repo space + worktree groups (#553 slice 1).

Usage:
  python3 scripts/test-repo-space-pty.py <rtui-bin> <hc-bin>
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
BASE = pathlib.Path("/tmp/rtui-repo553")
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
    "HC_SESSION": "repo553",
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


# Seed: master in main worktree, helper + plain in linked
# worktree, plain in non-git notes.
seeds = [
    ("masterpane", REPO, ["/bin/sh", str(BIN_DIR / "wrap-claude.sh")]),
    ("helperpane", WT, ["/bin/sh", str(BIN_DIR / "wrap-codex.sh")]),
    ("plainpane", WT, ["/bin/sh"]),
    ("notespane", NOTES, ["/bin/sh"]),
]
for name, cwd, argv in seeds:
    r = hc("run", "--bg", "--name", name, "--cwd", str(cwd), *argv)
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# Sidebar at 60/80/100: one repo space, two ↳ groups,
# agents marked, non-git notes space separate.
for cols in (60, 80, 100):
    frames = run_tui([], cols=cols)
    joined = "".join(frames)
    check(f"{cols} cols ↳ main group", "↳ main" in joined, joined[-600:])
    check(f"{cols} cols ↳ fix-x group", "↳ fix-x" in joined, joined[-600:])
    check(f"{cols} cols master ◆",
          re.search(r"◆\s+masterp", joined) is not None, joined[-600:])
    check(f"{cols} cols helper ◆",
          re.search(r"◆\s+helperp", joined) is not None, joined[-600:])
    check(f"{cols} cols plain no ◆",
          re.search(r"◆\s+plainpane", joined) is None, joined[-600:])
    check(f"{cols} cols notes pane present", "notespane" in joined,
          joined[-600:])

# Ask from the plain worktree shell (j j from master in
# group order): overlay origin group -> repo master, toast
# names both, delivered origin+branch to master only.
frames = run_tui([b"j", b"j", b"?", 0.8, b"hello553\r", 2.0,
                  ("resize", 98), ("resize", 100)])
joined = "".join(frames)
check("ask overlay origin group -> repo master",
      re.search(r"plainpane/fix-x → ◆masterpane·t\d+", joined) is not None,
      joined[-800:])
check("ask sent toast names both panes",
      "ask sent plainpane → masterpane" in joined, joined[-800:])
r = hc("read", "masterpane", "--lines", "50")
delivered = r.stdout + r.stderr
check("delivered ask origin with branch group",
      re.search(r"\[ask · plainpane·t\d+ · [^]]*/fix-x · human\] hello553",
                delivered) is not None,
      delivered[-600:])
r = hc("read", "helperpane", "--lines", "50")
check("helper did not receive the ask",
      "hello553" not in (r.stdout + r.stderr), (r.stdout + r.stderr)[-400:])

# cd across groups: plain shell cd to the main worktree;
# space stays the repo, origin group becomes main.
r = hc("send", "plainpane", f"cd {REPO}")
check("cd plainpane to main worktree", r.returncode == 0, r.stderr.strip())
time.sleep(2)
# Group order now: master, plain (main), helper (fix-x).
frames = run_tui([b"j", b"?", 0.8])
joined = "".join(frames)
check("after cd origin group is main",
      "plainpane/main" in joined, joined[-800:])
check("after cd still one repo space with ↳ groups",
      "↳ main" in joined and "↳ fix-x" in joined, joined[-800:])

# Ascii icon set: > groups, @ agents.
frames = run_tui([], extra=("--icons", "ascii"))
joined = "".join(frames)
check("ascii > main group", "> main" in joined, joined[-600:])
check("ascii > fix-x group", "> fix-x" in joined, joined[-600:])
check("ascii master @",
      re.search(r"@\s+masterp", joined) is not None, joined[-600:])

if FAIL:
    print(f"repo-space PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("repo-space PTY: PASS (all cases)")
