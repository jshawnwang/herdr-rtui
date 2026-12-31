#!/usr/bin/env python3
"""Real-hc PTY evidence for right-click context menu (refs #780).

Usage:
  python3 scripts/test-context-menu-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc + sh.

Covers: pane menu in COMMAND + Esc cancel (no mode/selection
change), tab menu + outside-click cancel, space-row menu,
action on the clicked (not selected) split pane, TYPE +
mouse-reporting program keeps right-click in the pane body
(no menu, bytes reach the program), pane menu via the merged
header row while TYPE, and menu rendering at 60/80/100 cols
plus a short terminal.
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
BASE = pathlib.Path("/tmp/rtui-context780")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
for d in (HOME, BASE / "rt", BASE / "state", BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "context780",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail and not ok else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV, capture_output=True, text=True)


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


def sgr(btn, x, y, release=False):
    return f"\x1b[<{btn};{x};{y}{'m' if release else 'M'}".encode()


def right(x, y):
    return sgr(2, x, y) + sgr(2, x, y, release=True)


def left(x, y):
    return sgr(0, x, y) + sgr(0, x, y, release=True)


RUN = [0]


def run_tui(sends, cols=100, rows=30, settle=0.9):
    # Fresh home/session per scenario: layout, tabs and
    # panes from one case must not leak into the next.
    RUN[0] += 1
    base = BASE / f"run{RUN[0]}"
    home = base / "home"
    for d in (home, base / "rt", base / "state", base / "cfg", base / "cache"):
        d.mkdir(parents=True)
    env = {
        **ENV,
        "HOME": str(home),
        "XDG_RUNTIME_DIR": str(base / "rt"),
        "XDG_STATE_HOME": str(base / "state"),
        "XDG_CONFIG_HOME": str(base / "cfg"),
        "XDG_CACHE_HOME": str(base / "cache"),
        "HC_SESSION": f"context780-{RUN[0]}",
    }
    r = subprocess.run(
        [HC, "run", "--bg", "--name", "alpha780", "--cwd", str(home), "/bin/sh"],
        env=env, capture_output=True, text=True)
    check(f"seed alpha780 run{RUN[0]}", r.returncode == 0, r.stderr.strip())
    time.sleep(1.2)
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave, stderr=slave,
        env=env, cwd=str(home), close_fds=True)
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

    deadline = time.time() + 15
    while b"COMMAND" not in out and time.time() < deadline:
        drain(0.2)
    drain(1.0)
    for w in (cols - 2, cols):
        fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, w, 0, 0))
        os.kill(proc.pid, signal.SIGWINCH)
        drain(0.5)
    frames = [strip(out)]
    out = b""
    for data in sends:
        if data == "redraw":
            # Resize forth/back: forces a full frame so
            # checks read the whole screen, not a diff.
            for w in (cols - 1, cols):
                fcntl.ioctl(master, termios.TIOCSWINSZ,
                            struct.pack("HHHH", rows, w, 0, 0))
                os.kill(proc.pid, signal.SIGWINCH)
                drain(0.5)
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


# Pane menu in COMMAND, Esc cancels, mode/selection unchanged.
frames = run_tui([right(60, 10), b"\x1b", "redraw"])
joined = "".join(frames)
check("pane menu rows", "TYPE in pane" in joined and "split beside" in joined
      and "close pane" in joined, joined[-400:])
check("Esc cancel keeps COMMAND", "COMMAND" in frames[-1]
      and "TYPE in pane" not in frames[-1], frames[-1][-300:])

# Tab menu: create a second tab via the tab-bar +,
# right-click its label, outside left-click cancels.
frames = run_tui([left(4, 1), 1.5, right(10, 1), left(60, 20), "redraw"])
joined = "".join(frames)
check("tab menu rows", "switch to tab" in joined and "remove tab only" in joined
      and "panes keep running" in joined, joined[-400:])
check("outside click cancels, mode unchanged",
      "remove tab only" not in frames[-1] and "TYPE" in frames[-1],
      frames[-1][-300:])

# Space-row menu (sidebar: machine row, then space row).
frames = run_tui([right(6, 3), b"\x1b"])
joined = "".join(frames)
check("space menu rows", "open space" in joined and "stack view" in joined
      and "rename space" in joined, joined[-400:])

# General menu on status bar: no quit row.
frames = run_tui([right(5, 30), b"\x1b"])
joined = "".join(frames)
check("general menu minus quit", "new tab" in joined and "quit" not in frames[1],
      frames[1][-400:])

# Action on clicked-not-selected pane: split, COMMAND via
# status-bar click, right-click the left (alpha) pane,
# Enter = TYPE in that pane, typing lands there.
frames = run_tui([
    b"\x02v", 2.0,
    left(5, 30),  # status bar: cycle focus, COMMAND
    right(40, 10),
    b"\r",
    b"echo clicked-pane-780\r", 1.2,
])
joined = "".join(frames)
check("clicked pane menu", "TYPE in pane" in joined, joined[-400:])
check("TYPE in clicked pane + typing", "TYPE" in joined
      and "clicked-pane-780" in joined, joined[-500:])

# Program keeps right-click in TYPE body with mouse
# reporting; pane menu still opens from the header row.
mouse_file = BASE / "mouse.txt"
prog = (
    "python3 -c 'import sys,tty; tty.setraw(0); "
    "sys.stdout.write(\"\\x1b[?1000h\\x1b[?1006hREADY780\\r\\n\"); "
    "sys.stdout.flush(); d=sys.stdin.buffer.read1(24); "
    f"open(\"{mouse_file}\",\"wb\").write(d)'\r"
).encode()
frames = run_tui([
    b"i", prog, 1.5,
    right(60, 10), 1.0,
    right(89, 1),  # merged header cluster: pane menu
    b"\x1b", "redraw",
])
joined = "".join(frames)
got = mouse_file.read_bytes() if mouse_file.exists() else b""
check("mouse program ready", "READY780" in joined, joined[-400:])
check("right-click forwarded to program", b"[<2;" in got, repr(got))
check("no menu over program right-click", "TYPE in pane" not in frames[4] + frames[5],
      (frames[4] + frames[5])[-400:])
check("pane menu via header, Esc keeps TYPE",
      "split beside" in frames[6] and "t1" in frames[6]
      and "TYPE" in frames[-1] and "split beside" not in frames[-1],
      frames[-1][-500:])

# Widths + short terminal: pane menu renders, Esc closes.
for cols, rows in [(60, 24), (80, 24), (100, 30), (80, 12)]:
    x = cols - 10
    y = rows - 4
    frames = run_tui([right(x, y), b"\x1b", "redraw"], cols=cols, rows=rows)
    joined = "".join(frames)
    check(f"pane menu {cols}x{rows}", "TYPE in pane" in joined
          and "TYPE in pane" not in frames[-1]
          and "COMMAND" in frames[-1], joined[-300:])

if FAIL:
    print(f"context-menu PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("context-menu PTY: PASS (all cases)")
