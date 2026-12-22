#!/usr/bin/env python3
"""Real-hc PTY test for dir mods badge (#576).

Usage:
  python3 scripts/test-dir-mods-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc + sh;
two fake mods (alpha icon α/ascii alp, beta icon β/ascii bet)
and one missing mod. dir_mods: work/app -> alpha,
work -> beta (overlap: longest wins, other named in menu),
work/other -> nope-mod (missing: badge warns).
Proves: no badge outside, cd into subdir badges winner only
(no auto-open), menu names both matches, prefix+d opens,
shown dock suppresses badge, cd out keeps dock open and
removes badge, close in-dir brings badge back, click badge
opens, missing mod badge + --check report,
60/80/100 + ascii.
Focus-switch/background-pane/remote derivation is
unit-covered (dir_mod_badge_winner_layout_and_menu_576),
not in this PTY script.
Cast: /tmp/herdr-rtui-dir576.cast (asciinema v2).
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
BASE = pathlib.Path("/tmp/rtui-dir576")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
WORK = BASE / "work"
APP = WORK / "app"
for d in (HOME / ".config/herdr-rtui", APP / "src", WORK / "other",
          BASE / "rt", BASE / "state", BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)

def fake_mod(name, icon, ascii_):
    d = BASE / "mods" / name
    d.mkdir(parents=True)
    (d / "mod.json").write_text(json.dumps({
        "place": "right", "size": 30, "focusable": True,
        "title": name, "icon": icon, "ascii": ascii_,
        "label": name}))
    (d / "mod.js").write_text(
        'import { v_flex, text } from "ratatui-shell";\n'
        f'export default function render() '
        f'{{ return v_flex([text("DIRMOD-{name}")]); }}\n')
    return str(d / "mod.js")

ALPHA = fake_mod("alpha", "α", "alp")
BETA = fake_mod("beta", "β", "bet")
SETTINGS = HOME / ".config/herdr-rtui/settings.json"
SETTINGS.write_text(json.dumps({
    "sidebar_width": 22,
    "dir_mods": [
        {"dir": str(APP), "mod": ALPHA},
        {"dir": str(WORK), "mod": BETA},
        {"dir": str(WORK / "other"), "mod": "nope-mod"},
    ],
}))
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "dir576",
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


def run_tui(sends, cols=100, settle=1.0):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ,
                struct.pack("HHHH", 30, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave,
        stderr=slave, env=ENV, cwd=str(BASE), close_fds=True)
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


def cd(path):
    return f"cd {path}\n".encode()


# Badge cell at 100 cols: right edge is the menu cluster
# (status_icon_span 8 + 3 = x 89 0-based right), badge one
# gap left: x=87 0-based = click 88 1-based, row 30.
frames = run_tui([
    b"i",                       # TYPE in pane
    cd(APP / "src"),            # subdir: alpha wins over beta
    b"\x02=",                   # menu: both matches named
    b"\x1b",                    # close menu
    b"\x02d",                   # prefix+d opens alpha
    click(40, 15),              # click pane -> TYPE
    cd(BASE),                   # cd out: dock stays, badge gone
    cd(APP),                    # cd back in: dock open, no badge
    b"\x02m",                   # picker (no pinned)
    0.5,                        # (none) row highlighted first
    b"\r",                      # picker none -> closes dock
                                # (j+Enter is fragile: bundled
                                # mods list before installed)
    click(88),                  # click badge -> opens again
    ("resize", 60),
    ("resize", 80),
    ("resize", 100),
])
check("no badge outside configured dirs",
      "α" not in frames[0] and "β" not in frames[0]
      and "DIRMOD" not in frames[0], frames[0][-200:])
check("cd into subdir badges longest winner only, no auto-open",
      "α" in frames[2] and "β" not in frames[2]
      and "DIRMOD" not in frames[2], frames[2][-200:])
check("menu names winner + other match",
      "dir mod: alpha" in frames[3] and "dir mod: beta" in frames[3],
      frames[3][-300:])
check("prefix+d opens alpha dock, badge suppressed while shown",
      "DIRMOD-alpha" in frames[5] and "α" not in frames[5],
      frames[5][-200:])
check("cd out keeps dock open, badge gone",
      "DIRMOD-alpha" in frames[7] and "α" not in frames[7]
      and "β" not in frames[7], frames[7][-200:])
check("cd back in with dock open: still no badge",
      "DIRMOD-alpha" in frames[8] and "α" not in frames[8])
check("closing mod in-dir brings badge back",
      "DIRMOD-alpha" not in frames[11] and "α" in frames[11],
      frames[11][-300:])
check("click badge opens alpha again",
      "DIRMOD-alpha" in frames[12], frames[12][-200:])
for i, w in ((13, 60), (14, 80), (15, 100)):
    check(f"dock honest at {w} cols", "DIRMOD-alpha" in frames[i])

# Missing mod: cd into work/other (also under work -> beta
# is shorter, nope-mod longest) badges with warning.
frames = run_tui([
    b"i",
    cd(WORK / "other"),
    b"\x02d",                   # open attempt: names problem
])
check("missing mod badge warns",
      "◆!" in frames[2] or "!" in frames[2][-120:],
      frames[2][-200:])
check("missing mod open names problem, no dock",
      "not found" in frames[3] and "DIRMOD" not in frames[3],
      frames[3][-300:])

# --check reports the missing mod (nonzero).
proc = subprocess.run([BIN, "--check", "--hc-path", HC],
                      env=ENV, cwd=str(BASE),
                      capture_output=True, text=True, timeout=30)
check("--check reports missing dir mod",
      "nope-mod not found" in proc.stdout
      and "dir_mods" in proc.stdout and proc.returncode != 0,
      f"rc={proc.returncode}")

# Ascii badge label.
saved = json.loads(SETTINGS.read_text())
saved["icons"] = "ascii"
SETTINGS.write_text(json.dumps(saved))
frames = run_tui([b"i", cd(APP)])
check("ascii badge label", "alp" in frames[2], frames[2][-200:])

cast = pathlib.Path("/tmp/herdr-rtui-dir576.cast")
with cast.open("w") as f:
    f.write(json.dumps({
        "version": 2, "width": 100, "height": 30,
        "timestamp": int(STARTED),
        "title": "herdr-rtui dir mods badge (real hc, refs #576)",
        "env": {"TERM": "xterm-256color"},
    }) + "\n")
    for event in CAST_EVENTS:
        f.write(json.dumps(event) + "\n")
print(f"cast: {cast} ({cast.stat().st_size} bytes)")
sys.exit(1 if FAIL else 0)
