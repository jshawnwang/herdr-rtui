#!/usr/bin/env python3
"""Real-hc PTY evidence for per-agent colour identity (#592 slice 1).

Usage:
  python3 scripts/test-agent-colour-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc + sh.
Two wrapper panes run fake known agents (claude, codex) behind
shell wrappers; a plain shell shares the space. Checks the SGR
foreground actually emitted for each sidebar `◆`: different
identity hues, stable across a TUI restart, vivid while live
(idle-dim is unit-tested; hc reports these panes live),
config override (`agent_colors`) wins, ascii `@` keeps the hue,
both rows render at 60/80/100 cols, and a known helper (agent-made
worktree with provenance marker) in a repo space gets a dimmer
variant of its master's hue. Blocked-amber override
is unit-tested (no hc seed for a blocked status here).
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
BASE = pathlib.Path("/tmp/rtui-agent592")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
WORK = BASE / "work"
BIN_DIR = BASE / "bin"
CFG_HOME = BASE / "cfg"
for d in (HOME, WORK, BIN_DIR, BASE / "rt", BASE / "state",
          CFG_HOME, BASE / "cache"):
    d.mkdir(parents=True)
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
    "XDG_CONFIG_HOME": str(CFG_HOME),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "agent592",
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


def run_tui(cols=100, extra=()):
    """One TUI run; returns raw output bytes after a forced redraw."""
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
    for w in (cols - 2, cols):
        fcntl.ioctl(master, termios.TIOCSWINSZ,
                    struct.pack("HHHH", 30, w, 0, 0))
        os.kill(proc.pid, signal.SIGWINCH)
        drain(0.6)
    if proc.poll() is None:
        os.write(master, b"\x02q")
        drain(0.5)
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
    os.close(master)
    return out


MARKER = "◆".encode()


def marker_fg(raw, name, marker=MARKER):
    """(fg hex, dim?) of the last `<marker> <name>` cell emitted.
    Style runs split marker and name with SGR sequences, so the
    name is matched after stripping escapes following the marker."""
    idx = -1
    pos = 0
    while True:
        found = raw.find(marker, pos)
        if found < 0:
            break
        after = re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b"",
                       raw[found + len(marker):found + len(marker) + 120])
        if after.startswith(b" " + name.encode()):
            idx = found
        pos = found + len(marker)
    if idx < 0:
        return None
    window = raw[max(0, idx - 300):idx]
    fgs = re.findall(rb"38;2;(\d+);(\d+);(\d+)", window)
    if not fgs:
        return None
    r, g, b = (int(x) for x in fgs[-1])
    # Dim = SGR 2 in the same style run (after the fg set).
    tail = window[window.rfind(b"38;2;"):]
    dim = re.search(rb"\x1b\[(?:[0-9;]*;)?2(?:;[0-9;]*)?m", tail) is not None
    return (f"#{r:02x}{g:02x}{b:02x}", dim)


seeds = [
    ("claudepane", ["/bin/sh", str(BIN_DIR / "wrap-claude.sh")]),
    ("codexpane", ["/bin/sh", str(BIN_DIR / "wrap-codex.sh")]),
    ("plainpane", ["/bin/sh"]),
]
for name, argv in seeds:
    r = hc("run", "--bg", "--name", name, "--cwd", str(WORK), *argv)
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

raw = run_tui(100)
claude = marker_fg(raw, "claudepane")
codex = marker_fg(raw, "codexpane")
check("both agents show ◆ with a colour", bool(claude and codex),
      f"claude={claude} codex={codex}")
check("two agents, different identity hues",
      bool(claude and codex and claude[0] != codex[0]),
      f"claude={claude} codex={codex}")
check("live agents are vivid identity (not dim)",
      bool(claude and codex and not claude[1] and not codex[1]),
      f"claude={claude} codex={codex}")
check("plain shell has no ◆",
      marker_fg(raw, "plainpane") is None)

# Restart: same panes, same colours.
raw = run_tui(100)
check("colours stable across TUI restart",
      marker_fg(raw, "claudepane") == claude
      and marker_fg(raw, "codexpane") == codex,
      f"claude={marker_fg(raw, 'claudepane')} codex={marker_fg(raw, 'codexpane')}")

# Widths: both rows render whole at 60/80/100.
for cols in (60, 80, 100):
    raw = run_tui(cols)
    check(f"{cols} cols both agent rows",
          marker_fg(raw, "claudepane") is not None
          and marker_fg(raw, "codexpane") is not None)

# Ascii: @ keeps the identity hue.
raw = run_tui(100, extra=("--icons", "ascii"))
check("ascii @ keeps identity hue",
      marker_fg(raw, "claudepane", b"@") == claude
      and marker_fg(raw, "codexpane", b"@") == codex,
      f"claude={marker_fg(raw, 'claudepane', b'@')}")

# Config override wins: claude -> violet (#a78bfa dark).
settings_dir = CFG_HOME / "herdr-rtui"
settings_dir.mkdir(parents=True, exist_ok=True)
settings = settings_dir / "settings.json"
existing = {}
if settings.exists():
    try:
        existing = json.loads(settings.read_text())
    except ValueError:
        existing = {}
existing["agent_colors"] = {"claude": "violet"}
settings.write_text(json.dumps(existing))
raw = run_tui(100)
check("agent_colors override wins (claude=violet)",
      (marker_fg(raw, "claudepane") or (None,))[0] == "#a78bfa",
      f"claude={marker_fg(raw, 'claudepane')}")
check("override does not steal the other agent's hue",
      (marker_fg(raw, "codexpane") or (None,))[0] != "#a78bfa",
      f"codex={marker_fg(raw, 'codexpane')}")

# Helper family: repo space, master in main worktree,
# helper in an agent-made worktree (provenance marker).
# Drop the override first so the master hue is its own.
existing.pop("agent_colors", None)
settings.write_text(json.dumps(existing))
repo = WORK / "repo"
repo.mkdir()
def git(*args, cwd=repo):
    return subprocess.run(["git", *args], cwd=cwd, env=ENV,
                          capture_output=True, text=True)
check("git init repo", git("init", "-q").returncode == 0)
git("config", "user.email", "t@example.com")
git("config", "user.name", "t")
(repo / "f.txt").write_text("x\n")
git("add", ".")
check("git commit", git("commit", "-qm", "init").returncode == 0)
helper_wt = WORK / "helper-wt"
r = git("worktree", "add", "-q", str(helper_wt), "-b", "agent/helper")
check("git worktree add", r.returncode == 0, r.stderr.strip())
marker = repo / ".git" / "worktrees" / "helper-wt" / "rtui-provenance.json"
marker.write_text(json.dumps({"creator": "agent", "name": "helper"}))
for name, argv, cwd in [
    ("master", ["/bin/sh", str(BIN_DIR / "wrap-claude.sh")], repo),
    ("helper", ["/bin/sh", str(BIN_DIR / "wrap-codex.sh")], helper_wt),
]:
    r = hc("run", "--bg", "--name", name, "--cwd", str(cwd), *argv)
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)
raw = run_tui(100)
master = marker_fg(raw, "master")
helper = marker_fg(raw, "helper")
check("master and helper show ◆ with colours",
      bool(master and helper), f"master={master} helper={helper}")


def family_hex(master_hex):
    v = int(master_hex[1:], 16)
    r, g, b = (v >> 16 & 255), (v >> 8 & 255), (v & 255)
    grey = 0.2126 * r + 0.7152 * g + 0.0722 * b
    mix = lambda c: round((c + (grey - c) * 0.30) * 0.58)
    return f"#{mix(r):02x}{mix(g):02x}{mix(b):02x}"


check("helper is dimmer master family, not own hue",
      bool(master and helper and helper[0] == family_hex(master[0])
           and helper[0] != master[0]),
      f"master={master} helper={helper} family={family_hex(master[0]) if master else None}")

if FAIL:
    print(f"agent-colour PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("agent-colour PTY: PASS (all cases)")
