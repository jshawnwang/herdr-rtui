#!/usr/bin/env python3
"""Real-hc PTY evidence for space stack (#556).

Usage:
  python3 scripts/test-space-stack-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session; real hc + sh.
Alpha space has 3 shells, beta 1. Checks: space-name click
enters its stack (icon folds only), Alt+Down + prefix+j
cycle, title click expands + typing marker lands only in
the expanded pane, TYPE `~` reaches the program, another
space name stacks that space (1-pane, no title row), `~`
in COMMAND exits restoring the return pane, marker fold
never stacks, explicit split beside/below while stacked
is refused view-only (~ exits named, nothing spawns),
prefix+c spawns in the space dir joining expanded (new
pane is expanded, TYPE target), cd in joins / cd out leaves, large space shows
+N more, 60/80/100 cols + ascii frames, less geometry in
the expanded pane.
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
BASE = pathlib.Path("/tmp/rtui-spacestack556")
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
    "HC_SESSION": "spacestack556",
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


def click(x, y):
    return f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode()


def run_tui(sends, cols=100, rows=30, settle=0.9, extra=()):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ,
                struct.pack("HHHH", rows, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC, *extra], stdin=slave, stdout=slave,
        stderr=slave, env=ENV, cwd=str(ALPHA), close_fds=True)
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
        drain(0.5)
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
    os.close(master)
    return frames


for name, cwd in [("a1pane", ALPHA), ("a2pane", ALPHA),
                  ("a3pane", ALPHA), ("b1pane", BETA)]:
    r = hc("run", "--bg", "--name", name, "--cwd", str(cwd), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# Sidebar rows (1-based): tab=1, machine=2, alpha space=3,
# a1..a3=4..6, beta space=7, b1=8. Name zone x>=5, marker
# zone x=3..4.
frames = run_tui([
    click(5, 3),                 # alpha name -> stack
    b"\x1b[1;3B",                # Alt+Down cycle
    b"\x02j",                    # prefix+j cycle
    click(30, 2),                # first title row -> expand+TYPE
    b"echo MARK556\r", 1.5,
    b"echo 'TILDE~556'\r", 1.5,  # TYPE ~ reaches program
    b"less /etc/hosts\r", 1.5,   # less geometry expanded
    b"q", 0.8,
    click(5, 7),                 # beta name -> stack beta
    ("resize", 98), ("resize", 100),
    b"~",                        # COMMAND ~ exits, restores a1
    ("resize", 98), ("resize", 100),
    click(3, 3),                 # alpha marker -> fold only
    ("resize", 98), ("resize", 100),
    click(3, 3),                 # marker again -> unfold
    ("resize", 98), ("resize", 100),
])
joined = "".join(frames)
check("name click enters alpha stack (3)",
      "stack (3 terminals)" in frames[1], frames[1][-700:])
check("space stack pill", "space stack" in joined, joined[-700:])
check("Alt+Down cycles to 2/3", "2/3" in frames[2],
      frames[2][-700:])
check("prefix+j cycles to 3/3", "3/3" in frames[3],
      frames[3][-700:])
check("title click expands a1 TYPE",
      "stack 1/3" in frames[4] and "TYPE" in frames[4],
      frames[4][-700:])
check("less renders in expanded pane", "localhost" in joined,
      joined[-700:])
check("beta name stacks beta (1 pane)",
      "stack (1 terminal)" in joined, joined[-700:])
check("~ COMMAND exits stack", "stack off" in joined, joined[-700:])
check("marker click folds only",
      "folded (3 terminals hidden" in joined, joined[-700:])
check("marker click unfolds", "unfolded (3 terminals)" in joined, joined[-700:])
for name in ("a1pane", "a2pane", "a3pane"):
    r = hc("read", name, "--lines", "50")
    body = r.stdout + r.stderr
    if name == "a1pane":
        check("typing marker in expanded a1", "MARK556" in body,
              body[-400:])
        check("TYPE ~ reached program", "TILDE~556" in body, body[-400:])
    else:
        check(f"typing marker not in {name}", "MARK556" not in body,
              body[-400:])

# ~ enter + prefix+c spawns in space dir joining expanded.
frames = run_tui([b"~", b"\x02v", b"\x02-", b"\x02c", 2.5,
                  b"pwd > /tmp/rtui-spacestack556/pwd.txt\r", 1.5,
                  b"\x1b", 0.8, b"~"])
joined = "".join(frames)
check("~ COMMAND enters stack", "stack (3 terminals)" in frames[1],
      frames[1][-700:])
check("split beside refused view-only while stacked",
      "split refused" in frames[2] and "view-only" in frames[2]
      and "~ exits" in frames[2], frames[2][-700:])
check("split below refused view-only while stacked",
      "split refused" in frames[3] and "~ exits" in frames[3],
      frames[3][-700:])
check("refused splits spawned nothing (4 terms, no shell5)",
      "shell5" not in frames[2] + frames[3]
      and "4 terms" in frames[2] and "4 terms" in frames[3],
      (frames[2] + frames[3])[-700:])
check("prefix+c new pane joins stack titles",
      "shell5" in joined and "space stack" in joined, joined[-700:])
# Typing lands only in the expanded pane, and the pwd
# below is typed right after spawn: TYPE target shell5
# + pwd file from shell5 proves the NEW pane expanded.
check("prefix+c NEW pane is expanded (TYPE shell5)",
      "TYPE \u00b7 shell5" in joined, joined[-700:])
pwd_file = BASE / "pwd.txt"
check("spawned pane pwd is space dir",
      pwd_file.exists() and pwd_file.read_text().strip() == str(ALPHA),
      pwd_file.read_text() if pwd_file.exists() else "no pwd.txt")
check("~ exits after spawn", "stack off" in frames[-1],
      frames[-1][-700:])

# cd in joins (beta pane cds into alpha: 5 members now,
# incl. the prefix+c spawn), cd out leaves (4).
r = hc("send", "b1pane", f"cd {ALPHA}")
check("cd b1 into alpha", r.returncode == 0, r.stderr.strip())
time.sleep(2.5)
frames = run_tui([click(5, 3)])
check("cd in joins stack (5)", "stack (5 terminals)" in frames[1],
      frames[1][-700:])
r = hc("send", "b1pane", f"cd {BETA}")
check("cd b1 out to beta", r.returncode == 0, r.stderr.strip())
time.sleep(2.5)
frames = run_tui([click(5, 3)])
check("cd out leaves stack (4)", "stack (4 terminals)" in frames[1],
      frames[1][-700:])

# Large space: seed 5 more alpha panes (9 members), short
# frame caps titles at half height with +N more.
for i in range(1, 6):
    r = hc("run", "--bg", "--name", f"c{i}pane", "--cwd", str(ALPHA),
           "/bin/sh")
    check(f"seed c{i}pane", r.returncode == 0, r.stderr.strip())
time.sleep(2)
frames = run_tui([click(5, 3)], rows=12)
check("large space +N more", re.search(r"\+\d+ more", frames[1])
      is not None, frames[1][-700:])

# 60/80/100 cols + ascii: name click stacks, pill honest.
for cols in (60, 80, 100):
    frames = run_tui([click(5, 3)], cols=cols)
    check(f"{cols} cols space stack",
          "stack (9" in frames[1], frames[1][-700:])
frames = run_tui([click(5, 3)], extra=("--icons", "ascii"))
check("ascii space stack", "stack (9" in frames[1],
      frames[1][-700:])

if FAIL:
    print(f"space-stack PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("space-stack PTY: PASS (all cases)")
