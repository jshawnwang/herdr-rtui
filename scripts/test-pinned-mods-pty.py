#!/usr/bin/env python3
"""Real-hc PTY test for pinned mods in the status bar (#557).

Usage:
  python3 scripts/test-pinned-mods-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc + sh;
two fake pinned mods in a temp dir (fake data only):
alpha (icon A, ascii alp, badge counts up every second) and
beta (icon B, ascii bet, badge !2). Proves: first-run dock
shown, click active hides (badge keeps counting hidden),
click other switches+shows (previous badge retained, only one
dock rendered), prefix+m toggles first pinned, widths
60/80/100 keep buttons, restart remembers state, remembered
off shows buttons with no dock, ascii labels.
Cast: /tmp/herdr-rtui-pinned557.cast (asciinema v2).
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
BASE = pathlib.Path("/tmp/rtui-pinned557")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
WORK = BASE / "work"
for d in (HOME / ".config/herdr-rtui", WORK, BASE / "rt",
          BASE / "state", BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)

def fake_mod(name, icon, ascii_, badge_js):
    d = BASE / "mods" / name
    d.mkdir(parents=True)
    (d / "mod.json").write_text(json.dumps({
        "place": "right", "size": 30, "focusable": True,
        "title": name, "icon": icon, "ascii": ascii_,
        "label": name}))
    (d / "mod.js").write_text(
        'import { setBadge } from "herdr";\n'
        'import { v_flex, text } from "ratatui-shell";\n'
        + badge_js
        + f'export default function render() '
          f'{{ return v_flex([text("PINNED-{name}")]); }}\n')
    return str(d / "mod.js")

ALPHA = fake_mod("alpha", "A", "alp",
                 "let n = 0; setBadge('0');\n"
                 "setInterval(() => { n += 1; "
                 "setBadge(String(n % 10)); }, 1000);\n")
BETA = fake_mod("beta", "B", "bet", "setBadge('!2');\n")
SETTINGS = HOME / ".config/herdr-rtui/settings.json"
SETTINGS.write_text(json.dumps({
    "sidebar_width": 22,
    "pinned_mods": [ALPHA, BETA],
}))
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "pinned557",
    "HERDR_RTUI_HOME": str(HOME / ".config/herdr-rtui"),
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []
CAST_EVENTS = []
STARTED = time.time()


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name
          + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ",
                  b).decode(errors="replace")


def click(x, y=30):
    return f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode()


def run_tui(sends, cols=100, settle=0.9):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ,
                struct.pack("HHHH", 30, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave,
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
                CAST_EVENTS.append(
                    [round(time.time() - STARTED, 3), "o",
                     chunk.decode("utf-8", "replace")])

    def frame():
        nonlocal out
        for w in (cols - 2, cols):
            fcntl.ioctl(master, termios.TIOCSWINSZ,
                        struct.pack("HHHH", 30, w, 0, 0))
            os.kill(proc.pid, signal.SIGWINCH)
            drain(0.5)
        text = strip(out)
        out = b""
        return text

    deadline = time.time() + 15
    while b"COMMAND" not in out and time.time() < deadline:
        drain(0.2)
    drain(1.2)
    frames = [frame()]
    for data in sends:
        if isinstance(data, tuple) and data[0] == "resize":
            cols = data[1]
            fcntl.ioctl(master, termios.TIOCSWINSZ,
                        struct.pack("HHHH", 30, cols, 0, 0))
            os.kill(proc.pid, signal.SIGWINCH)
            drain(settle)
        elif isinstance(data, (int, float)):
            drain(data)
        else:
            os.write(master, data)
            drain(settle)
        frames.append(frame())
    alive = proc.poll() is None
    if alive:
        os.write(master, b"\x02q")
        drain(0.6)
    try:
        rc = proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
        rc = proc.wait()
    os.close(master)
    check("prefix+q quits rc0", alive and rc == 0, f"rc={rc}")
    return frames


# Buttons at 100 cols: block ends 1 gap left of the menu
# cluster; A<n> then B!2. Click coords are 1-based; the
# exact cells are asserted via frame text, clicks land on
# the right side of the bar where the buttons sit.
frames = run_tui([
    click(85),          # alpha button: hide active
    2.4,                # badge counts while hidden
    click(88),          # beta button: switch+show
    click(83),          # alpha button: switch back (B!2 widened block)
    b"\x02m",           # prefix+m: hide first pinned
    b"\x02m",           # prefix+m: show again
    ("resize", 60),
    ("resize", 80),
    ("resize", 100),
])
check("first run alpha dock shown + buttons",
      "PINNED-alpha" in frames[0] and "B!2" not in frames[0]
      and re.search(r"A\d", frames[0]) is not None,
      frames[0][-200:])
check("click active hides dock, buttons stay",
      "PINNED-alpha" not in frames[1]
      and re.search(r"A\d", frames[1]) is not None)
badges = re.findall(r"A(\d)", frames[1] + frames[2])
check("badge counts while hidden", len(set(badges)) > 1,
      f"badges={badges}")
check("click beta switches+shows, one dock only",
      "PINNED-beta" in frames[3]
      and "PINNED-alpha" not in frames[3]
      and "B!2" in frames[3]
      and re.search(r"A\d", frames[3]) is not None,
      "(alpha badge retained while beta active)")
check("click alpha switches back, beta badge retained",
      "PINNED-alpha" in frames[4] and "B!2" in frames[4])
check("prefix+m hides first pinned",
      "PINNED-alpha" not in frames[5]
      and re.search(r"A\d", frames[5]) is not None)
check("prefix+m shows first pinned",
      "PINNED-alpha" in frames[6])
for i, w in ((7, 60), (8, 80), (9, 100)):
    check(f"buttons fit at {w} cols",
          re.search(r"A\d", frames[i]) is not None
          and "B!2" in frames[i])
saved = json.loads(SETTINGS.read_text())
check("state persisted active+visible",
      saved.get("pinned_mod_state") == {
          "active": "alpha", "visible": True}
      and saved.get("sidebar_width") == 22,
      f"settings={saved}")

# Restart remembers shown alpha.
frames = run_tui([])
check("restart remembers active+shown",
      "PINNED-alpha" in frames[0])

# Remembered off: buttons, no dock.
saved["pinned_mod_state"] = {"active": None, "visible": False}
SETTINGS.write_text(json.dumps(saved))
frames = run_tui([])
check("remembered off: buttons, no dock",
      "PINNED-alpha" not in frames[0]
      and "PINNED-beta" not in frames[0]
      and "B" in frames[0])

# Ascii labels.
saved["icons"] = "ascii"
saved["pinned_mod_state"] = {"active": "alpha", "visible": True}
SETTINGS.write_text(json.dumps(saved))
frames = run_tui([])
check("ascii button labels",
      "alp" in frames[0] and "bet" in frames[0],
      frames[0][-200:])

cast = pathlib.Path("/tmp/herdr-rtui-pinned557.cast")
with cast.open("w") as f:
    f.write(json.dumps({
        "version": 2, "width": 100, "height": 30,
        "timestamp": int(STARTED),
        "title": "herdr-rtui pinned mods status bar (real hc, refs #557)",
        "env": {"TERM": "xterm-256color"},
    }) + "\n")
    for event in CAST_EVENTS:
        f.write(json.dumps(event) + "\n")
print(f"cast: {cast} ({cast.stat().st_size} bytes)")
sys.exit(1 if FAIL else 0)
