#!/usr/bin/env python3
"""Real-hc PTY evidence for ?ask / /commands picker (#526).

Usage:
  python3 scripts/test-ask-command-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc + sh.
Agent pane is a real shell named claude (agent heuristic);
labelled ask text must reach that pane.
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
BASE = pathlib.Path("/tmp/rtui-ask526")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
WORK = BASE / "work"
for d in (HOME, WORK, BASE / "rt", BASE / "state", BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
(WORK / "main.rs").write_text("fn main() {}\n")
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "ask526",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []
RAW = []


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
    drain(0.8)
    frames = [strip(out)]
    RAW.append(out)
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
        RAW.append(out)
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


for name in ("claude", "shell"):
    r = hc("run", "--bg", "--name", name, "--cwd", str(WORK), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(1.5)

# Picker + pill readable at 60/80/100; no underline attr.
for cols in (60, 80, 100):
    RAW.clear()
    frames = run_tui([b"?@cl", 0.6], cols=cols)
    joined = "".join(frames)
    check(f"ask picker {cols} cols",
          "COMMAND" in joined and "ask" in joined and "@claude" in joined,
          joined[-260:])
    check(f"no underline {cols} cols",
          b"\x1b[4m" not in b"".join(RAW) and b";4m" not in b"".join(RAW))

# Chip via Tab, ask reaches agent pane labelled (?@agent direct).
frames = run_tui([b"?@cl", b"\t", b"hello-ask526\r", 1.5])
joined = "".join(frames)
check("chip identity shown", "agent" in joined, joined[-300:])
check("ask labelled reaches pane",
      "ask" in joined and "hello-ask526" in joined, joined[-300:])

# Default master ask (no @).
frames = run_tui([b"?master-ask526\r", 1.5])
check("master ask reaches pane", "master-ask526" in "".join(frames))

# : is free, hint teaches ?ask (no ask line opens).
frames = run_tui([b":", 0.6])
joined = "".join(frames)
check(": free hint ?ask", "is free" in joined and "?ask" in joined,
      joined[-300:])

# Unknown @ errors, nothing sent, Esc cancels.
frames = run_tui([b"?@nope-xyz hi\r", b"\x1b"])
joined = "".join(frames)
check("unknown @ errors", "unknown" in joined and "nope" in joined, joined[-300:])

# Esc cancels with no leak; @file:120 token stays valid shape.
frames = run_tui([b"?echo leaked526", b"\x1b", 0.6])
check("esc cancel no leak", "leaked526" not in frames[-1], frames[-1][-220:])
frames = run_tui([b"?@main.rs:120 check\r", 1.5])
check("@file:120 ask sent", "main.rs:120" in "".join(frames))

# TYPE ? and : untouched reach the program.
frames = run_tui([b"i", b"echo type-q526?:ok\r", 1.2])
check("TYPE ?/: untouched", "type-q526?:ok" in "".join(frames))

# / picker: Agent group first (handover), rtui second, max rows.
for cols in (60, 80, 100):
    frames = run_tui([b"/", 0.6], cols=cols)
    joined = "".join(frames)
    check(f"/ picker groups {cols} cols",
          "Agent" in joined and "/handover" in joined
          and "rtui" in joined and "/split" in joined
          and "/help" in joined and "commands" in joined,
          joined[-320:])

# No space after sigil in input/header/pill (refs #526):
# /handover and ?question glued at 60/80/100.
for cols in (60, 80, 100):
    RAW.clear()
    frames = run_tui([b"/handover", ("resize", cols - 2), ("resize", cols), b"\x1b"], cols=cols)
    joined = "".join(frames)
    raw = b"".join(RAW)
    check(f"/handover glued {cols} cols",
          re.search(rb"/(\x1b\[[0-9;]*m)*handover", raw)
          and not re.search(rb"/ +(\x1b\[[0-9;]*m)*handover", raw)
          and "/ commands" not in joined,
          joined[-320:])
    RAW.clear()
    frames = run_tui([b"?question", ("resize", cols - 2), ("resize", cols), b"\x1b"], cols=cols)
    joined = "".join(frames)
    raw = b"".join(RAW)
    check(f"?question glued {cols} cols",
          re.search(rb"\?(\x1b\[[0-9;]*m)*question", raw)
          and not re.search(rb"\? +(\x1b\[[0-9;]*m)*question", raw)
          and "? ask" not in joined,
          joined[-320:])

# Up/Down selection moves (wrap) + Enter runs selected:
# Down x3 from handover -> help; Enter opens help.
frames = run_tui([b"/", b"\x1b[B", b"\x1b[B", b"\x1b[B", b"\r", 0.8])
joined = "".join(frames)
check("/ Down selection + Enter runs help",
      "> /help" in joined and "keyboard shortcuts" in joined, joined[-320:])
# Up wraps from handover -> help; Enter runs it.
frames = run_tui([b"/", b"\x1b[A", b"\r", 0.8])
joined = "".join(frames)
check("/ Up wrap + Enter runs help",
      "> /help" in joined and "keyboard shortcuts" in joined, joined[-320:])
# @ picker Up/Down selection moves too.
frames = run_tui([b"?@", b"\x1b[B", 0.6])
joined = "".join(frames)
check("@ Down selection moves", "> @" in joined, joined[-320:])

# Fuzzy filter + Tab completes selected verb, Enter runs it.
frames = run_tui([b"/han", b"\t", b"\r", 0.8])
joined = "".join(frames)
check("/ filter Tab complete + Enter handover",
      "HANDOVER" in joined, joined[-320:])
# Hand back via typed /handover (fast type still works).
frames = run_tui([b"/handover\r", 0.8])
check("/handover typed hand-back", "TYPE" in "".join(frames))

# Click / picker help row runs it (100x30 geometry:
# overlay x14 y20, help row y27 0-based -> SGR 21;28).
frames = run_tui([b"/", b"\x1b[<0;21;28M\x1b[<0;21;28m", 0.8])
check("/ click row runs help", "keyboard shortcuts" in "".join(frames),
      "".join(frames)[-320:])
# Wheel moves / selection.
frames = run_tui([b"/", b"\x1b[<65;20;24M", 0.6])
check("/ wheel selection", "> /split" in "".join(frames),
      "".join(frames)[-320:])

# /help typed + prefix+? help; plain ? is ask not help.
frames = run_tui([b"/help\r", 0.8, b"\x1b"])
joined = "".join(frames)
check("/help verb", "?ask" in joined and "/commands" in joined, joined[-300:])
frames = run_tui([b"\x02?", 0.8, b"\x1b"])
check("prefix+? help", "keyboard shortcuts" in "".join(frames))

# Unknown verb hints; /space does not exist.
# Prefix first: help-close may return TYPE, verb line is COMMAND.
frames = run_tui([b"\x02j", b"/bogus\r", b"\x1b\x1b"])
# Diff frames may drop unchanged cells ("unknow  verb").
check("unknown verb hints", "verb /bogus" in "".join(frames)
      and "handover split" in "".join(frames))
frames = run_tui([b"\x02j", b"/space\r", 0.6, b"\x1b\x1b"])
check("no /space", "/space" in "".join(frames)
      and "handover split" in "".join(frames),
      "".join(frames)[-300:])

# /split typed spawns (lands TYPE, typing reaches shell).
frames = run_tui([b"/split\r", 1.8, b"echo split526-ok\r", 1.2])
check("/split verb", "split526-ok" in "".join(frames))

# File chip picker.
frames = run_tui([b"?@main", 0.6, b"\x1b\x1b"])
joined = "".join(frames)
check("file picker", "@main.rs" in joined and "file" in joined, joined[-300:])

if FAIL:
    print(f"ask PTY: FAIL ({', '.join(FAIL)})")
    sys.exit(1)
print("ask PTY: PASS (all cases)")
