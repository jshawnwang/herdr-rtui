#!/usr/bin/env python3
"""Idle-CPU regression guard (refs #564).

Usage:
  python3 scripts/test-idle-cpu-pty.py <rtui-bin>

Runs the TUI in a PTY (--demo, motion off so no spinner
is legitimately animating), settles, then measures idle
CPU (% of one core, /proc stat) and output bytes/s over
5 s. Before the dirty-frame skip the loop redrew and
re-derived every frame: demo idle emitted ~1.1 KB/s.
Idle must now be near-silent, and a keypress afterwards
must still repaint at once (the skip must not eat input).
Exit 0 = pass. Linux /proc + PTY only; skips elsewhere.
"""
import fcntl
import os
import pathlib
import pty
import select
import shutil
import signal
import struct
import subprocess
import sys
import termios
import time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
BASE = pathlib.Path("/tmp/rtui-idlecpu564")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
CFG = BASE / "cfg" / "herdr-rtui"
for d in (HOME, CFG, BASE / "rt", BASE / "state", BASE / "cache"):
    d.mkdir(parents=True)
(CFG / "settings.json").write_text('{"motion": false}\n')
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def cpu_ticks(pid):
    with open(f"/proc/{pid}/stat") as f:
        parts = f.read().rsplit(") ", 1)[1].split()
    return int(parts[11]) + int(parts[12])


if not pathlib.Path("/proc/self/stat").exists():
    print("SKIP idle-cpu (no /proc)")
    sys.exit(0)

master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 35, 120, 0, 0))
proc = subprocess.Popen(
    [BIN, "--demo"],
    stdin=slave,
    stdout=slave,
    stderr=slave,
    env=ENV,
    close_fds=True,
)
os.close(slave)
out = bytearray()


def drain(dur):
    end = time.time() + dur
    while time.time() < end:
        r, _, _ = select.select([master], [], [], 0.1)
        if master in r:
            try:
                data = os.read(master, 65536)
            except OSError:
                break
            if not data:
                break
            out.extend(data)


try:
    drain(2.0)
    check("demo frame drew", len(out) > 1000, f"{len(out)} bytes")
    t0 = cpu_ticks(proc.pid)
    out0 = len(out)
    start = time.time()
    drain(5.0)
    elapsed = time.time() - start
    hz = os.sysconf("SC_CLK_TCK")
    cpu_pct = (cpu_ticks(proc.pid) - t0) / hz / elapsed * 100
    out_bps = (len(out) - out0) / elapsed
    print(f"idle: cpu={cpu_pct:.2f}% of one core, out={out_bps:.0f} B/s")
    # Generous for a debug build on a loaded CI box; the
    # pre-fix loop emitted >1 KB/s and burned whole
    # percent even in demo, far more with real hc.
    check("idle cpu < 2% of one core", cpu_pct < 2.0, f"{cpu_pct:.2f}%")
    check("idle output near 0", out_bps < 100, f"{out_bps:.0f} B/s")
    # Input still repaints at once after idle.
    before = len(out)
    os.write(master, b"\x02b")  # prefix+b: toggle sidebar
    drain(1.0)
    check("keypress repaints after idle", len(out) > before + 100,
          f"+{len(out) - before} bytes")
finally:
    try:
        proc.send_signal(signal.SIGTERM)
        proc.wait(timeout=3)
    except Exception:
        proc.kill()

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
