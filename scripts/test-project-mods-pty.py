#!/usr/bin/env python3
"""Real-hc PTY test for project mods + trust (refs #582).

Usage:
  python3 scripts/test-project-mods-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc
+ sh. Project ~/work/app with .herdr-mods/{alpha,wave}:
alpha writes a marker file the moment its code runs, so
"no code before trust + open" is proved, not claimed.
Proves: cd into subdir badges first-by-name with lock
(no auto-open, no marker), menu names both, prefix+d
prompts (still no marker), deny remembered + quiet,
revoke in menu re-asks, allow opens + marker, cd out
keeps dock + removes badge, close in-dir brings badge
back, restart remembers allow, helper-file change
re-prompts, settings dir_mods wins badge (project still
in menu), "project_mods": false disables, name collision
labelled (project), symlink escape refused, malformed
manifest warns, --check lists trust state, 60/80/100 +
ascii, idle CPU <1% of one core + ~0 B/s with badge.
Cast: /tmp/herdr-rtui-project582.cast (asciinema v2).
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
BASE = pathlib.Path("/tmp/rtui-project582")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
APP = BASE / "work" / "app"
MARKER = BASE / "alpha-ran"
for d in (HOME / ".config/herdr-rtui", APP / "src", APP / "other",
          BASE / "rt", BASE / "state", BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)


def project_mod(name, icon, ascii_, marker=False, label=None):
    d = APP / ".herdr-mods" / name
    d.mkdir(parents=True)
    (d / "mod.json").write_text(json.dumps({
        "place": "right", "size": 30, "focusable": True,
        "title": name, "icon": icon, "ascii": ascii_,
        "label": label or name}))
    code = (
        'import { v_flex, text } from "ratatui-shell";\n'
        'import { exec } from "herdr";\n'
    )
    if marker:
        code += f'exec("/bin/sh", ["-c", "touch {MARKER}"]);\n'
    code += (
        f'export default function render() '
        f'{{ return v_flex([text("PROJMOD-{name}")]); }}\n')
    (d / "mod.js").write_text(code)
    return d


ALPHA_DIR = project_mod("alpha", "α", "alp", marker=True)
project_mod("wave", "W", "wav")
(ALPHA_DIR / "helper.js").write_text("export const x = 1;\n")
SETTINGS = HOME / ".config/herdr-rtui/settings.json"
SETTINGS.write_text(json.dumps({"sidebar_width": 22}))
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "project582",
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


def run_tui(sends, cols=100, settle=1.0, idle_measure=False):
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
        elif isinstance(data, tuple) and data[0] == "idle":
            # Idle CPU with the badge showing (refs #564):
            # /proc ticks + output bytes over the window.
            def ticks():
                with open(f"/proc/{proc.pid}/stat") as f:
                    parts = f.read().rsplit(") ", 1)[1].split()
                return int(parts[11]) + int(parts[12])
            drain(1.0)
            t0, out0, start = ticks(), len(out), time.time()
            drain(data[1])
            elapsed = time.time() - start
            hz = os.sysconf("SC_CLK_TCK")
            cpu = (ticks() - t0) / hz / elapsed * 100
            bps = (len(out) - out0) / elapsed
            print(f"idle badge: cpu={cpu:.2f}% of one core, "
                  f"out={bps:.0f} B/s")
            check("idle cpu <1% with project badge", cpu < 1.0,
                  f"{cpu:.2f}%")
            check("idle output ~0 with project badge", bps < 100,
                  f"{bps:.0f} B/s")
        elif isinstance(data, tuple) and data[0] == "marker":
            # Marker state at this exact point in the run:
            # post-run checks cannot prove "not yet".
            check(data[2], MARKER.exists() == data[1],
                  f"marker exists={MARKER.exists()}")
            drain(0.1)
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


# Run 1: badge -> prompt -> deny -> quiet -> revoke ->
# prompt again -> allow -> dock -> cd out/in -> close.
# Menu rows: 19 base rows through "close mod", then
# project alpha (19), revoke trust: alpha (20), wave.
frames = run_tui([
    b"i",                       # TYPE in pane
    cd(APP / "src"),            # subdir inherits badge
    ("marker", False, "no code ran on cd/badge"),
    ("idle", 5.0),              # idle CPU, badge showing
    b"\x02=",                   # menu: both project mods
    b"\x1b",                    # close menu
    b"\x02d",                   # prefix+d: trust prompt
    ("marker", False, "no code ran before trust allow"),
    b"n",                       # deny (remembered)
    b"\x02d",                   # again: quiet deny, no prompt
    b"\x02=",                   # menu: revoke row present
    b"j" * 20,                  # select revoke trust: alpha
    b"\r",                      # revoke decision
    b"\x02d",                   # prompt again after revoke
    ("marker", False, "no code ran after revoke re-ask"),
    b"y",                       # allow -> dock opens
    click(40, 15),              # click pane -> TYPE
    cd(BASE),                   # cd out: dock stays, badge gone
    cd(APP),                    # cd back: dock open, no badge
    b"\x02m",                   # picker
    0.5,
    b"\r",                      # (none) closes dock
    ("resize", 60),
    ("resize", 80),
    ("resize", 100),
])
check("no badge outside project, no code ran",
      "α" not in frames[0], frames[0][-200:])
check("cd into subdir badges alpha with lock, no auto-open",
      "α" in frames[2] and "🔒" in frames[2]
      and "PROJMOD" not in frames[2],
      frames[2][-200:])
check("menu names both project mods",
      "project mod: alpha" in frames[5]
      and "project mod: wave" in frames[5], frames[5][-300:])
check("prefix+d prompts trust, still no code",
      "not sandboxed" in frames[7] and "alpha" in frames[7], frames[7][-300:])
check("deny: no dock, no marker, badge stays",
      "PROJMOD" not in frames[9] and "α" in frames[9], frames[9][-200:])
check("deny remembered: no second prompt",
      "not sandboxed" not in frames[10], frames[10][-200:])
check("menu offers revoke trust after deny",
      "revoke trust: alpha" in frames[11], frames[11][-300:])
check("revoke trust in menu forgets deny",
      "trust revoked: alpha" in frames[13], frames[13][-300:])
check("revoke re-asks on next open, still no code",
      "not sandboxed" in frames[14], frames[14][-300:])
check("allow opens alpha dock, marker written only now",
      "PROJMOD-alpha" in frames[16] and MARKER.exists(),
      frames[16][-200:])
check("cd out keeps dock, badge gone",
      "PROJMOD-alpha" in frames[18] and "α" not in frames[18],
      frames[18][-200:])
check("cd back with dock open: still no badge",
      "PROJMOD-alpha" in frames[19] and "α" not in frames[19])
check("closing mod in-dir brings badge back (trusted, no lock)",
      "PROJMOD-alpha" not in frames[22] and "α" in frames[22]
      and "🔒" not in frames[22], frames[22][-300:])
for i, w in ((23, 60), (24, 80), (25, 100)):
    check(f"badge honest at {w} cols", "α" in frames[i])
trust = HOME / ".config/herdr-rtui/project-mod-trust.json"
check("trust file recorded the allow",
      trust.exists() and '"allow"' in trust.read_text(),
      trust.read_text() if trust.exists() else "missing")

# Restart: allow remembered, prefix+d opens with no prompt.
frames = run_tui([b"i", cd(APP), b"\x02d"])
check("allow remembered across restart, no prompt",
      "PROJMOD-alpha" in frames[3]
      and "not sandboxed" not in frames[3], frames[3][-300:])

# Helper-file change re-prompts.
(ALPHA_DIR / "helper.js").write_text("export const x = 2;\n")
frames = run_tui([b"i", cd(APP), b"\x02d", b"\x1b"])
check("code change re-prompts",
      "not sandboxed" in frames[3]
      and "changed" in frames[3], frames[3][-300:])
check("esc denies the changed code, no dock",
      "PROJMOD" not in frames[4], frames[4][-200:])

# Settings dir_mods wins the badge; project still in menu.
installed = BASE / "mods" / "files"
installed.mkdir(parents=True)
(installed / "mod.json").write_text(json.dumps({
    "place": "right", "icon": "F", "ascii": "fil",
    "label": "files"}))
(installed / "mod.js").write_text(
    'import { v_flex, text } from "ratatui-shell";\n'
    'export default function render() '
    '{ return v_flex([text("DIRMOD-files")]); }\n')
SETTINGS.write_text(json.dumps({
    "sidebar_width": 22,
    "dir_mods": [{"dir": str(APP), "mod": str(installed / "mod.js")}],
}))
frames = run_tui([b"i", cd(APP), b"\x02=", b"\x1b", b"\x02d"])
check("settings dir_mods wins badge over project",
      "F" in frames[2] and "α" not in frames[2], frames[2][-200:])
check("project mods still named in menu under settings win",
      "project mod: alpha" in frames[3], frames[3][-300:])
check("prefix+d opens settings mod first",
      "DIRMOD-files" in frames[5], frames[5][-200:])

# "project_mods": false disables discovery.
SETTINGS.write_text(json.dumps({
    "sidebar_width": 22, "project_mods": False}))
frames = run_tui([b"i", cd(APP)])
check("project_mods false: no badge",
      "α" not in frames[2] and "🔒" not in frames[2],
      frames[2][-200:])

# Ascii lock label.
SETTINGS.write_text(json.dumps({
    "sidebar_width": 22, "icons": "ascii"}))
frames = run_tui([b"i", cd(APP)])
check("ascii badge label with L lock", "alpL" in frames[2],
      frames[2][-200:])

# --check lists project mods + trust state from inside.
SETTINGS.write_text(json.dumps({"sidebar_width": 22}))
proc = subprocess.run([BIN, "--check", "--hc-path", HC],
                      env=ENV, cwd=str(APP / "src"),
                      capture_output=True, text=True, timeout=30)
check("--check lists project mods + trust state",
      "project mods:" in proc.stdout
      and "alpha trust=" in proc.stdout
      and "wave trust=untrusted" in proc.stdout,
      proc.stdout[-400:])

# Name collision: installed alpha in rtui home, project
# alpha must label (project) and never shadow it.
installed_alpha = HOME / ".config/herdr-rtui/mods/alpha"
installed_alpha.mkdir(parents=True)
(installed_alpha / "mod.json").write_text(json.dumps({
    "place": "right", "icon": "A", "ascii": "alp",
    "label": "alpha"}))
(installed_alpha / "mod.js").write_text(
    'import { v_flex, text } from "ratatui-shell";\n'
    'export default function render() '
    '{ return v_flex([text("INSTALLED-alpha")]); }\n')
frames = run_tui([b"i", cd(APP), b"\x02=", b"\x1b"])
check("name collision labelled (project) in menu",
      "project mod: alpha (project)" in frames[3], frames[3][-300:])

# Symlink escape: entry points outside the project.
escape_app = BASE / "work" / "escape" / "app"
escape_mod = escape_app / ".herdr-mods" / "evil"
escape_mod.mkdir(parents=True)
(escape_app / "src").mkdir(parents=True)
outside = BASE / "outside.js"
outside_marker = BASE / "outside-ran"
outside.write_text(
    'import { exec } from "herdr";\n'
    f'exec("/bin/sh", ["-c", "touch {outside_marker}"]);\n'
    'export default function render() { return null; }\n')
(escape_mod / "mod.json").write_text(json.dumps({
    "place": "right", "icon": "E", "ascii": "evl",
    "label": "evil"}))
(escape_mod / "mod.js").symlink_to(outside)
frames = run_tui([b"i", cd(escape_app / "src"), b"\x02d"])
check("symlink escape badges warning, open refused, no code",
      "E!" in frames[2] and "refused" in frames[3]
      and "symlink" in frames[3]
      and not outside_marker.exists(), frames[3][-300:])

# Malformed manifest: warning badge, refused, no code.
broken_app = BASE / "work" / "broken" / "app"
broken_mod = broken_app / ".herdr-mods" / "broken"
broken_mod.mkdir(parents=True)
(broken_app / "src").mkdir(parents=True)
broken_marker = BASE / "broken-ran"
(broken_mod / "mod.json").write_text("{nope")
(broken_mod / "mod.js").write_text(
    'import { exec } from "herdr";\n'
    f'exec("/bin/sh", ["-c", "touch {broken_marker}"]);\n'
    'export default function render() { return null; }\n')
frames = run_tui([b"i", cd(broken_app / "src"), b"\x02d"])
check("malformed manifest badges warning, open refused, no code",
      "!" in frames[2] and "refused" in frames[3]
      and "mod.json" in frames[3]
      and not broken_marker.exists(), frames[3][-300:])

cast = pathlib.Path("/tmp/herdr-rtui-project582.cast")
with cast.open("w") as f:
    f.write(json.dumps({
        "version": 2, "width": 100, "height": 30,
        "timestamp": int(STARTED),
        "title": "herdr-rtui project mods trust (real hc, refs #582)",
        "env": {"TERM": "xterm-256color"},
    }) + "\n")
    for event in CAST_EVENTS:
        f.write(json.dumps(event) + "\n")
print(f"cast: {cast} ({cast.stat().st_size} bytes)")
sys.exit(1 if FAIL else 0)
