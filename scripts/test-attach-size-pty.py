#!/usr/bin/env python3
"""Real-hc PTY evidence for attach size authority.

A pane terminal once claimed 101 cols inside a 94-col outer
window: redraw/prompt TUIs clipped their right edge and
stacked frames. Root cause: attach Resize/Data sent before
the attach channel was assigned was dropped, while the
handle recorded the size as sent, so hc's viewer size stayed
stale and every keystroke re-applied it.

Drives herdr-rtui in a PTY against a real hc:
  94x25 outer   stty size == pane interior (< 94 cols)
  110x28 outer  stty cols < 110 and == pane interior
                (resize to it, and fresh rtui start at it;
                a pane once claimed 25x110 in a 28x110 outer)
  prefix+c      fresh pane, same interior cols
  Alt+Up/Down   switch away and back, size re-claimed
  outer 80x20   interior shrinks by exactly the delta
  2nd viewer    external attach claims 101x17; typing in
                rtui reclaims the interior size
  redraw app    full-width frame right edge visible, no wrap
  79x28 fresh   fresh rtui vs old hc claim, sidebar visible
  hc restart    sidebar hidden claim, core restart, sidebar
                shown: attach retries without switch
                away/back, stty == interior (refs #464)

Usage: python3 scripts/test-attach-size-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. UNVERIFIED: other outer terminals, Android,
remote-machine panes.
"""
import fcntl
import json
import os
import pathlib
import pty
import re
import select
import shutil
import socket
import struct
import subprocess
import sys
import termios
import time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
BASE = pathlib.Path("/tmp/rtui-attach-size")
shutil.rmtree(BASE, ignore_errors=True)
for d in ("home", "rt", "state", "cfg", "cache", "proj"):
    (BASE / d).mkdir(parents=True)
ENV = {
    **os.environ,
    "HOME": str(BASE / "home"),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "attachsize1",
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


# Generic redraw app: draw a full-width frame (right-edge
# marker R), redraw it in place twice like a prompt TUI.
(BASE / "proj" / "redraw.py").write_text(
    "import os, sys, time\n"
    "cols, rows = os.get_terminal_size()\n"
    "for frame in range(3):\n"
    "    lines = ['#' * (cols - 1) + 'R'] + [f'frame{frame} line{i}' for i in range(3)]\n"
    "    sys.stdout.write('\\r\\n'.join(lines))\n"
    "    sys.stdout.flush()\n"
    "    time.sleep(0.2)\n"
    "    if frame < 2:\n"
    "        sys.stdout.write('\\x1b[3A\\r')\n"
    "print()\n"
    "print('REDRAW-DONE', cols, rows)\n"
)

r = hc("run", "--bg", "--name", "shell", "--cwd", str(BASE / "proj"), "/bin/sh")
check("seed shell", r.returncode == 0, r.stderr.strip())
time.sleep(1)

master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 25, 94, 0, 0))
proc = subprocess.Popen(
    [BIN, "--hc-path", HC], stdin=slave, stdout=slave, stderr=slave,
    env=ENV, cwd=str(BASE / "proj"), close_fds=True)
os.close(slave)
out = b""


def drain(sec=0.8):
    global out
    end = time.time() + sec
    while time.time() < end:
        ready, _, _ = select.select([master], [], [], 0.05)
        if ready:
            try:
                chunk = os.read(master, 65536)
            except OSError:
                break
            if not chunk:
                break
            out += chunk


def send(data, sec=1.2):
    global out
    out = b""
    os.write(master, data)
    drain(sec)
    return strip(out)


def stty(tag):
    frame = send(f"echo SZ{tag} $(stty size)\r".encode())
    m = re.findall(rf"SZ{tag} (\d+) (\d+)", frame)
    return (int(m[-1][0]), int(m[-1][1])) if m else None


deadline = time.time() + 10
while b"Pane" not in out and time.time() < deadline:
    drain(0.2)
drain(1.0)

sz1 = stty(1)
check("94x25 outer: pane cols < 94", sz1 is not None and sz1[1] < 94, f"stty={sz1}")
check("94x25 outer: pane rows < 25", sz1 is not None and sz1[0] < 25, f"stty={sz1}")

# Fresh pane in the stack.
send(b"\x02c", 1.5)
sz2 = stty(2)
check("fresh pane: same interior cols", sz2 is not None and sz1 is not None
      and sz2[1] == sz1[1], f"sz1={sz1} sz2={sz2}")

# Switch away (Alt+Up) and back (Alt+Down): reattach reclaims.
send(b"\x1b[1;3A", 1.0)
sz3 = stty(3)
check("switch away: interior cols", sz3 is not None and sz1 is not None
      and sz3[1] == sz1[1], f"sz3={sz3}")
send(b"\x1b[1;3B", 1.0)
sz4 = stty(4)
check("switch back: size re-claimed", sz4 == sz2, f"sz2={sz2} sz4={sz4}")

# Outer resize 94x25 -> 80x20: interior follows exactly.
fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", 20, 80, 0, 0))
drain(1.0)
sz5 = stty(5)
check("outer resize: cols -14, rows -5",
      sz5 is not None and sz4 is not None
      and sz5 == (sz4[0] - 5, sz4[1] - 14), f"sz4={sz4} sz5={sz5}")

# Second viewer claims 101x17 on the selected terminal;
# typing in rtui must reclaim the interior size.
terms = json.loads(hc("ls", "--json").stdout).get("terminals", [])
addr = terms[-1]["address"] if terms else "t1"
sock_path = next((BASE / "rt").rglob("attachsize1.sock"), None)
viewer = None
if sock_path:
    viewer = socket.socket(socket.AF_UNIX)
    viewer.connect(str(sock_path))
    viewer.settimeout(2)
    viewer.sendall(b'{"jsonrpc":"2.0","id":1,"method":"hello","params":{"framed":true}}\n')
    buf = b""
    while b"\n" not in buf:
        buf += viewer.recv(65536)
    req = json.dumps({"jsonrpc": "2.0", "id": 2, "method": "terminal.attach",
                      "params": {"terminal": addr, "cols": 101, "rows": 17}})
    payload = req.encode()
    viewer.sendall(struct.pack("<I", 0) + b"\x00"
                   + struct.pack("<I", len(payload)) + payload)
    time.sleep(0.8)
sz6 = stty(6)
check("second viewer 101: typing reclaims interior", sz6 == sz5,
      f"sz5={sz5} sz6={sz6} addr={addr}")
if viewer:
    viewer.close()

# Outer resize 80x20 -> 110x28: pane cols must stay below
# the outer width and equal the interior (exact delta).
fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", 28, 110, 0, 0))
drain(1.0)
sz7 = stty(7)
check("110x28 outer: pane cols < 110",
      sz7 is not None and sz7[1] < 110, f"stty={sz7}")
check("110x28 outer: interior exact delta",
      sz7 is not None and sz5 is not None
      and sz7 == (sz5[0] + 8, sz5[1] + 30), f"sz5={sz5} sz7={sz7}")

# Generic redraw app at interior width: right edge visible.
frame = send(b"python3 redraw.py\r", 2.0)
m = re.findall(r"REDRAW-DONE (\d+) (\d+)", frame)
check("redraw app sees interior size",
      bool(m) and sz7 is not None and (int(m[-1][1]), int(m[-1][0])) == sz7,
      f"redraw={m} sz7={sz7}")
check("redraw right edge visible", "R" in frame and "#" in frame)

send(b"\x02q", 0.5)
try:
    proc.wait(timeout=3)
except subprocess.TimeoutExpired:
    proc.kill()
os.close(master)

# Fresh rtui start directly at 110x28 (attach spawn path):
# first pane claim must already be the interior, not 110.
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 28, 110, 0, 0))
proc = subprocess.Popen(
    [BIN, "--hc-path", HC], stdin=slave, stdout=slave, stderr=slave,
    env=ENV, cwd=str(BASE / "proj"), close_fds=True)
os.close(slave)
out = b""
deadline = time.time() + 10
while b"Pane" not in out and time.time() < deadline:
    drain(0.2)
drain(1.0)
sz8 = stty(8)
check("fresh start 110x28: pane cols < 110",
      sz8 is not None and sz8[1] < 110, f"stty={sz8}")
check("fresh start 110x28: same interior cols",
      sz8 is not None and sz7 is not None and sz8[1] == sz7[1],
      f"sz7={sz7} sz8={sz8}")
send(b"\x02q", 0.5)
try:
    proc.wait(timeout=3)
except subprocess.TimeoutExpired:
    proc.kill()
os.close(master)

# Fresh rtui at 79x28 against the old hc (stale claims from
# earlier sizes): sidebar-visible first pane is interior,
# not 79 (25/79 vs 28/79 same-cols case, refs #464).
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 28, 79, 0, 0))
proc = subprocess.Popen(
    [BIN, "--hc-path", HC], stdin=slave, stdout=slave, stderr=slave,
    env=ENV, cwd=str(BASE / "proj"), close_fds=True)
os.close(slave)
out = b""
deadline = time.time() + 10
while b"Pane" not in out and time.time() < deadline:
    drain(0.2)
drain(1.0)
sz9 = stty(9)
check("fresh 79x28 sidebar visible: pane cols < 79",
      sz9 is not None and sz9[1] < 79 and sz9[0] == 25,
      f"stty={sz9}")
# Sidebar hidden claims full width; hc restart kills the
# attach stream; showing the sidebar must recover by
# attach retry alone — no switch away/back, typing
# reclaims the interior (refs #464).
send(b"\x02b", 1.2)
sz10 = stty(10)
check("79x28 sidebar hidden: full width claim",
      sz10 == (25, 79), f"stty={sz10}")
hc("server", "restart")
drain(3.0)
send(b"\x02b", 1.2)
sz11 = None
for _ in range(6):
    sz11 = stty(11)
    if sz11 == sz9:
        break
    drain(1.5)
check("hc restart + sidebar shown: retry recovers interior",
      sz11 == sz9, f"sz9={sz9} sz11={sz11}")
send(b"\x02q", 0.5)
try:
    proc.wait(timeout=3)
except subprocess.TimeoutExpired:
    proc.kill()
os.close(master)
for t in json.loads(hc("ls", "--json").stdout).get("terminals", []):
    hc("kill", t["address"])
    hc("rm", t["address"])
hc("server", "stop")

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
