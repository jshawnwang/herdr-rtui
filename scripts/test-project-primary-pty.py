#!/usr/bin/env python3
"""Real-hc PTY test for project mod "primary" (refs #598).

Usage:
  python3 scripts/test-project-primary-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session/socket; real hc
+ sh. Each project mod writes a marker file the moment
its code runs, so "no code before trust + open" and
"the badge opened THIS mod" are proved, not claimed.
Proves: "primary": true badges over name order and
prefix+d opens it (others stay menu rows), no-primary
first-by-name fallback, non-boolean primary ignored,
multiple primaries badge first-by-name among them with
--check naming the conflict, refused primary (symlink
escape) and trust-denied primary keep the badge with no
fall-through, broken manifest cannot claim primary,
settings dir_mods still wins, 60/80/100 + ascii, idle
CPU <1% of one core + ~0 B/s with the primary badge.
Cast: /tmp/herdr-rtui-project598.cast (asciinema v2).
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
BASE = pathlib.Path("/tmp/rtui-project598")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
for d in (HOME / ".config/herdr-rtui", BASE / "rt", BASE / "state",
          BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
SETTINGS = HOME / ".config/herdr-rtui/settings.json"
SETTINGS.write_text(json.dumps({"sidebar_width": 22}))
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "project598",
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


def marker(name):
    return BASE / f"{name}-ran"


def project(app_name, mods):
    """mods: list of (name, icon, ascii, manifest-extra|None,
    manifest-text|None). Returns the app dir."""
    app = BASE / "work" / app_name
    (app / "src").mkdir(parents=True)
    for name, icon, ascii_, extra, raw in mods:
        d = app / ".herdr-mods" / name
        d.mkdir(parents=True)
        if raw is not None:
            (d / "mod.json").write_text(raw)
        else:
            manifest = {"place": "right", "size": 30,
                        "focusable": True, "title": name,
                        "icon": icon, "ascii": ascii_,
                        "label": name}
            manifest.update(extra or {})
            (d / "mod.json").write_text(json.dumps(manifest))
        (d / "mod.js").write_text(
            'import { v_flex, text } from "ratatui-shell";\n'
            'import { exec } from "herdr";\n'
            f'exec("/bin/sh", ["-c", "touch {marker(name)}"]);\n'
            f'export default function render() '
            f'{{ return v_flex([text("PROJMOD-{name}")]); }}\n')
    return app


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
        elif isinstance(data, tuple) and data[0] == "idle":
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
            print(f"idle primary badge: cpu={cpu:.2f}% of one "
                  f"core, out={bps:.0f} B/s")
            check("idle cpu <1% with primary badge", cpu < 1.0,
                  f"{cpu:.2f}%")
            check("idle output ~0 with primary badge", bps < 100,
                  f"{bps:.0f} B/s")
        elif isinstance(data, tuple) and data[0] == "marker":
            check(data[2], marker(data[1]).exists() == data[3],
                  f"{data[1]} marker exists="
                  f"{marker(data[1]).exists()}")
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


def check_report(app):
    proc = subprocess.run([BIN, "--check", "--hc-path", HC],
                          env=ENV, cwd=str(app / "src"),
                          capture_output=True, text=True, timeout=30)
    return proc.stdout


# 1. Primary wins over name; prefix+d opens the primary.
app = project("primary", [
    ("alpha", "α", "alp", None, None),
    ("wave", "W", "wav", {"primary": True}, None),
])
frames = run_tui([
    b"i", cd(app / "src"),
    ("marker", "wave", "no primary code ran on cd/badge", False),
    ("marker", "alpha", "no alpha code ran on cd/badge", False),
    ("idle", 5.0),
    b"\x02=", b"\x1b",          # menu: both, primary first
    b"\x02d",                   # trust prompt for wave
    ("marker", "wave", "no code before trust allow", False),
    b"y",                       # allow -> wave dock
    ("resize", 60), ("resize", 80), ("resize", 100),
])
check("primary wave badges over alpha, lock, no auto-open",
      "W" in frames[2] and "🔒" in frames[2]
      and "α" not in frames[2] and "PROJMOD" not in frames[2],
      frames[2][-200:])
check("menu names both, primary first",
      "project mod: wave" in frames[6]
      and "project mod: alpha" in frames[6]
      and frames[6].index("project mod: wave")
      < frames[6].index("project mod: alpha"), frames[6][-300:])
check("prefix+d prompts trust for wave, not alpha",
      "not sandboxed" in frames[8] and "wave" in frames[8],
      frames[8][-300:])
check("allow opens wave dock; alpha never ran",
      "PROJMOD-wave" in frames[10] and marker("wave").exists()
      and not marker("alpha").exists(), frames[10][-200:])
for i, w in ((11, 60), (12, 80), (13, 100)):
    check(f"primary dock honest at {w} cols",
          "PROJMOD-wave" in frames[i])

# Ascii: primary badge label is wave's, with L lock.
# (Trust is allowed now, so close the dock state by using
# a fresh project with the same shape.)
app_ascii = project("primary-ascii", [
    ("alpha", "α", "alp", None, None),
    ("wave", "W", "wav", {"primary": True}, None),
])
SETTINGS.write_text(json.dumps(
    {"sidebar_width": 22, "icons": "ascii"}))
frames = run_tui([b"i", cd(app_ascii)])
check("ascii primary badge wavL, not alpL",
      "wavL" in frames[2] and "alpL" not in frames[2],
      frames[2][-200:])
SETTINGS.write_text(json.dumps({"sidebar_width": 22}))

# 2. No primary: first by name, unchanged.
app = project("plain", [
    ("wave", "W", "wav", None, None),
    ("alpha", "α", "alp", None, None),
])
frames = run_tui([b"i", cd(app)])
check("no primary: alpha badges first by name",
      "α" in frames[2] and "W" not in frames[2].split("α")[0][-30:],
      frames[2][-200:])

# 3. Non-boolean primary ignored; mod still loads (menu).
app = project("typo", [
    ("alpha", "α", "alp", None, None),
    ("zeta", "Z", "zet", {"primary": "yes"}, None),
])
frames = run_tui([b"i", cd(app), b"\x02=", b"\x1b"])
check('"primary": "yes" ignored: alpha badges',
      "α" in frames[2] and "Z" not in frames[2], frames[2][-200:])
check("typo mod still loads in menu",
      "project mod: zeta" in frames[3], frames[3][-300:])
report = check_report(app)
check("--check: typo primary not marked primary/conflict",
      "primary conflict" not in report
      and "zeta trust=untrusted primary" not in report,
      report[-400:])

# 4. Multiple primaries: first by name among them badges,
# --check names the conflict and the winner.
app = project("multi", [
    ("alpha", "α", "alp", None, None),
    ("wave", "W", "wav", {"primary": True}, None),
    ("beta", "β", "bet", {"primary": True}, None),
])
frames = run_tui([b"i", cd(app)])
check("multiple primaries: beta badges (first by name)",
      "β" in frames[2] and "α" not in frames[2], frames[2][-200:])
report = check_report(app)
check("--check names primary conflict + winner",
      "primary conflict: beta, wave" in report
      and "beta wins the badge" in report, report[-500:])

# 5. Refused primary (symlink escape): badge stays on it
# with !, prefix+d refused, alpha never opens/runs.
app = project("refused", [
    ("alpha", "α", "alp", None, None),
    ("zzz", "E", "evl", {"primary": True}, None),
])
outside = BASE / "outside.js"
outside.write_text(
    'import { exec } from "herdr";\n'
    f'exec("/bin/sh", ["-c", "touch {marker("outside")}"]);\n'
    'export default function render() { return null; }\n')
entry = app / ".herdr-mods/zzz/mod.js"
entry.unlink()
entry.symlink_to(outside)
frames = run_tui([b"i", cd(app), b"\x02d"])
check("refused primary badges E!, no fall-through to alpha",
      "E!" in frames[2] and "α" not in frames[2], frames[2][-200:])
check("refused primary open refused, no code ran",
      "refused" in frames[3] and "symlink" in frames[3]
      and "PROJMOD" not in frames[3]
      and not marker("outside").exists()
      and not marker("alpha").exists(), frames[3][-300:])

# 6. Trust-denied primary: badge stays, quiet, no prompt
# again, alpha never opens.
app = project("denied", [
    ("alpha", "α", "alp", None, None),
    ("wave", "W", "wav", {"primary": True}, None),
])
frames = run_tui([b"i", cd(app), b"\x02d", b"n", b"\x02d"])
check("deny primary: prompt was for wave",
      "not sandboxed" in frames[3] and "wave" in frames[3],
      frames[3][-300:])
check("denied primary badge stays, no fall-through",
      "W" in frames[4] and "α" not in frames[4]
      and "PROJMOD" not in frames[4], frames[4][-200:])
check("denied primary: prefix+d quiet, no second prompt/dock",
      "not sandboxed" not in frames[5]
      and "PROJMOD" not in frames[5], frames[5][-200:])

# 7. Broken manifest cannot claim primary: wave primary
# badges over aaa-broken; --check says the error plainly.
app = project("broken", [
    ("aaa-broken", "?", "brk", None, "{nope"),
    ("wave", "W", "wav", {"primary": True}, None),
])
frames = run_tui([b"i", cd(app)])
check("broken manifest does not claim badge; primary wave does",
      "W" in frames[2] and "🔒" in frames[2], frames[2][-200:])
report = check_report(app)
check("--check names broken manifest error + wave primary",
      "aaa-broken" in report and "mod.json" in report
      and "wave trust=untrusted primary" in report,
      report[-500:])

# 8. Settings dir_mods still wins over a primary.
app = project("settings-win", [
    ("alpha", "α", "alp", None, None),
    ("wave", "W", "wav", {"primary": True}, None),
])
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
    "dir_mods": [{"dir": str(app),
                  "mod": str(installed / "mod.js")}],
}))
frames = run_tui([b"i", cd(app), b"\x02=", b"\x1b", b"\x02d"])
check("settings dir_mods wins badge over primary",
      "F" in frames[2] and "W" not in frames[2], frames[2][-200:])
check("primary still named in menu under settings win",
      "project mod: wave" in frames[3], frames[3][-300:])
check("prefix+d opens settings mod first",
      "DIRMOD-files" in frames[5], frames[5][-200:])

cast = pathlib.Path("/tmp/herdr-rtui-project598.cast")
with cast.open("w") as f:
    f.write(json.dumps({
        "version": 2, "width": 100, "height": 30,
        "timestamp": int(STARTED),
        "title": "herdr-rtui project mod primary (real hc, "
                 "refs #598)",
        "env": {"TERM": "xterm-256color"},
    }) + "\n")
    for event in CAST_EVENTS:
        f.write(json.dumps(event) + "\n")
print(f"cast: {cast} ({cast.stat().st_size} bytes)")
sys.exit(1 if FAIL else 0)
