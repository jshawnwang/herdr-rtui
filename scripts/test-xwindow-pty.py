#!/usr/bin/env python3
"""PTY test for X window capture primitive (refs #468).

Runs --demo --x-window 0x2a in a PTY acting as the outer
terminal: when the startup probe query arrives, reply with
the Rio capture ack + DA1, then assert rtui emits
op=start;xid=42, op=rect after a PTY resize, and op=stop
on quit. A second run answers DA1 only (non-Rio) and
asserts no start is emitted and the status says needs Rio.

Usage: python3 scripts/test-xwindow-pty.py [path-to-herdr-rtui]
Default binary: target/debug/herdr-rtui (build it first).
Exit 0 = all pass, 1 = a case failed. Demo data only; the
outer terminal is faked, real Rio capture is UNVERIFIED here.
"""
import fcntl
import os
import pathlib
import pty
import select
import shutil
import struct
import subprocess
import sys
import termios
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = pathlib.Path(sys.argv[1] if len(sys.argv) > 1
                   else ROOT / "target/debug/herdr-rtui").resolve()
FAILURES = []


def check(name, condition, detail=""):
    print(f"{'PASS' if condition else 'FAIL'} {name} {detail}".rstrip())
    if not condition:
        FAILURES.append(name)


def run(ack):
    work = pathlib.Path(f"/tmp/rtui-xwindow-{'ack' if ack else 'noack'}")
    shutil.rmtree(work, ignore_errors=True)
    (work / "home/.config/herdr-rtui").mkdir(parents=True)
    (work / "rt").mkdir()
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ,
                struct.pack("HHHH", 30, 120, 0, 0))
    # Drop COLUMNS/LINES: a recorder (asciinema) exports its
    # own size, which would pin the TUI size and swallow the
    # PTY resize this test asserts on.
    env = {k: v for k, v in os.environ.items()
           if k not in ("COLUMNS", "LINES")}
    env = {**env, "HOME": str(work / "home"),
           "TERM": "xterm-256color",
           "XDG_CONFIG_HOME": str(work / "home/.config"),
           "XDG_RUNTIME_DIR": str(work / "rt")}

    def become_controlling():
        # New session with the PTY slave as controlling tty,
        # else crossterm sizes from the recorder's terminal
        # (asciinema 140x45) and PTY resizes never land.
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    proc = subprocess.Popen(
        [str(BIN), "--demo", "--no-config", "--x-window", "0x2a"],
        stdin=slave, stdout=slave, stderr=slave,
        env=env, cwd=str(work), close_fds=True,
        preexec_fn=become_controlling)
    os.close(slave)
    out = b""
    answered = False

    def drain(seconds):
        nonlocal out, answered
        end = time.time() + seconds
        while time.time() < end:
            ready, _, _ = select.select(
                [master], [], [], min(0.05, max(0, end - time.time())))
            if not ready:
                continue
            try:
                chunk = os.read(master, 65536)
            except OSError:
                break
            if not chunk:
                break
            out += chunk
            if not answered and b"op=query" in out:
                answered = True
                reply = b""
                if ack:
                    reply += b"\x1b_XW;v=1;op=ack;ok=1\x1b\\"
                reply += b"\x1b[?62c"
                os.write(master, reply)

    def wait_for(needle, seconds=5.0):
        # Poll until the bytes arrive instead of sleeping a
        # fixed interval: under asciinema/SIGWINCH timing the
        # rect update can land well after a fixed drain.
        end = time.time() + seconds
        while needle not in out and time.time() < end:
            drain(min(0.25, max(0, end - time.time())))
        return needle in out

    wait_for(b"op=start;xid=42" if ack else b"needs Rio")
    check(f"{'ack' if ack else 'noack'}: probe query sent",
          b"op=query" in out)
    if ack:
        check("ack: op=start xid=42 emitted",
              b"op=start;xid=42" in out)
        # Resize -> rect update. If SIGWINCH delivery is
        # swallowed (seen under asciinema), resize once more
        # to a different size and keep waiting on a deadline.
        fcntl.ioctl(master, termios.TIOCSWINSZ,
                    struct.pack("HHHH", 24, 100, 0, 0))
        if not wait_for(b"op=rect;xid=42", 3.0):
            fcntl.ioctl(master, termios.TIOCSWINSZ,
                        struct.pack("HHHH", 25, 101, 0, 0))
            wait_for(b"op=rect;xid=42", 5.0)
        check("ack: op=rect after resize", b"op=rect;xid=42" in out)
    else:
        check("noack: no op=start emitted", b"op=start" not in out)
        check("noack: honest needs-Rio status",
              b"needs Rio" in out)
    # prefix+q quits; stop must be emitted on the way out.
    os.write(master, b"\x02q")
    if ack:
        wait_for(b"op=stop;xid=42", 3.0)
    else:
        drain(0.5)
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
        check("quit", False, "did not exit on prefix+q")
    if ack:
        check("ack: op=stop on quit", b"op=stop;xid=42" in out)
    os.close(master)


run(ack=True)
run(ack=False)
print("FAILURES:", FAILURES if FAILURES else "none")
sys.exit(1 if FAILURES else 0)
