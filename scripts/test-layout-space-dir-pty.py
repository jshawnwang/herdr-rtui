#!/usr/bin/env python3
"""Real-hc PTY evidence for space = machine + exact dir (#497 slice 1).

Steps written from the docs (README/user-guide space section):
  same dir = one space, subdir = another, fish label ~/p/alpha
  cd at the prompt moves the pane to its new space (live, TUI running)
  foreground child internal cd does NOT move the pane
  prefix+n names focused thing: pane rename (rtui.name label),
  space-row rename label survives restart + cd away/back,
  empty clears back to fish label, no new terminal/space
  fold remembered per machine+dir across restart (settings.json)
  hover space row shows full path in status hint
  60/80/100 cols render the fish label
Recent-first order is unit-tested (space_recent_first_on_focus_only_497);
stream order in a PTY diff is not a reliable oracle for it.
Usage:
  python3 scripts/test-layout-space-dir-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass.
"""
import fcntl
import json
import os
import pathlib
import pty
import re
import select
import shutil
import struct
import subprocess
import sys
import termios
import time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
BASE = pathlib.Path("/tmp/rtui-layout-space-dir")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
ALPHA = HOME / "projects" / "alpha"
SRC = ALPHA / "src"
BETA = HOME / "projects" / "beta"
for d in (ALPHA, SRC, BETA, BASE / "rt", BASE / "state", BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "layout497",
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


def terminals():
    out = hc("ls", "--json").stdout
    try:
        return json.loads(out).get("terminals", [])
    except Exception:
        return []


def get(name):
    out = hc("get", name, "--json").stdout
    try:
        return json.loads(out)
    except Exception:
        return {}


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


def run_tui(sends, cols=100, settle=1.0):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC], stdin=slave, stdout=slave, stderr=slave,
        env=ENV, cwd=str(ALPHA), close_fds=True)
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
    while b"Pane" not in out and time.time() < deadline:
        drain(0.2)
    drain(0.8)
    frames = [strip(out)]
    out = b""
    for data in sends:
        if isinstance(data, (int, float)):
            drain(data)
        elif callable(data):
            data()
            drain(settle)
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


# Seed: two panes in alpha, one in alpha/src, one in beta.
for name, cwd in [("a1", ALPHA), ("a2", ALPHA), ("s1", SRC), ("b1", BETA)]:
    r = hc("run", "--bg", "--name", name, "--cwd", str(cwd), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(1.5)
check("4 terminals seeded", len(terminals()) == 4, str([t.get("name") for t in terminals()]))

# hc record shape the derivation relies on (pid + foreground).
rec = get("a1")
check("hc record pid", isinstance(rec.get("pid"), int), str(rec.get("pid")))
fg = rec.get("foreground") or {}
check("hc foreground is root shell", fg.get("pid") == rec.get("pid"), str(fg))
check("hc foreground cwd = alpha", fg.get("cwd") == str(ALPHA), str(fg.get("cwd")))

PREFIX = b"\x02"
BS = b"\x7f" * 24
frames = run_tui([PREFIX + b"\r", PREFIX + b"n", BS + b"mypane\r"])
check("fish label alpha", "~/p/alpha" in frames[0])
check("fish label subdir separate", "~/p/a/src" in frames[0])
check("fish label beta", "~/p/beta" in frames[0])
check("prefix+n pane rename editor", "rename pane" in frames[2], frames[2][-200:])
check("pane renamed in sidebar", "mypane" in "".join(frames).replace(" ", "").replace("\u2588", "") or (get("a1").get("labels") or {}).get("rtui.name") == "mypane", frames[3][-200:])
check("pane rtui.name label", (get("a1").get("labels") or {}).get("rtui.name") == "mypane",
      str(get("a1").get("labels")))
check("no new terminal from prefix+n", len(terminals()) == 4)

# Space-row rename: click first space row (y=3), prefix+n.
CLICK_SPACE = b"\x1b[<0;5;3M\x1b[<0;5;3m"
frames = run_tui([CLICK_SPACE, PREFIX + b"n", BS + b"alphaproj\r"])
check("prefix+n space rename editor", "rename space" in frames[2].replace(" ", "") or "Enter keeps" in frames[2], frames[2][-200:])
# Fresh frame oracle: immediate diff frame can drop cells.
frames = run_tui([])
check("space label shown", "alphaproj" in frames[0], frames[0][-200:])
settings = list((BASE / "cfg").rglob("settings.json")) + list(HOME.rglob("settings.json"))
names = []
for pth in settings:
    try:
        names += json.loads(pth.read_text()).get("space_names", [])
    except Exception:
        pass
check("space_names persisted machine+dir+name",
      any(e.get("dir") == str(ALPHA) and e.get("name") == "alphaproj" for e in names),
      str(names))
frames = run_tui([])
check("space label survives restart", "alphaproj" in frames[0])
# cd away and back: label follows the dir, not the pane.
hc("send", "a1", f"cd {BETA}")
time.sleep(1.5)
hc("send", "a1", f"cd {ALPHA}")
time.sleep(1.5)
frames = run_tui([])
check("space label after cd away/back", "alphaproj" in frames[0])
# Empty clears back to fish label.
frames = run_tui([CLICK_SPACE, PREFIX + b"n", BS + b"\r"])
frames = run_tui([])
check("empty clears to fish label", "~/p/alpha" in frames[0] and "alphaproj" not in frames[0])

# Name picker: prefix+Shift+N chord reaches rtui in PTY.
frames = run_tui([PREFIX + b"N", b"\x1b[B\x1b[B", b"\r"])
check("prefix+N picker opens", "name picker" in frames[1], frames[1][-300:])
check("picker rows current names",
      "space:" in frames[1] and "pane:" in frames[1] and "tab:" in frames[1],
      frames[1][-300:])
check("picker tab main anchored hint", "#497" in frames[3] or "anchored" in frames[3].replace(" ", ""), frames[3][-200:])
frames = run_tui([PREFIX + b"N", b"\x1b[B", b"\r", BS + b"pickerpane\r"])
check("picker pane rename only pane",
      (get("a1").get("labels") or {}).get("rtui.name") == "pickerpane",
      str(get("a1").get("labels")))
# Mouse click picker pane row (rect x=63,y=1; pane row y=4).
frames = run_tui([PREFIX + b"N", b"\x1b[<0;70;4M\x1b[<0;70;4m", BS + b"mousepane\r"])
check("picker mouse row rename pane",
      (get("a1").get("labels") or {}).get("rtui.name") == "mousepane",
      str(get("a1").get("labels")))
frames = run_tui([PREFIX + b"N", b"\x1b"])
check("picker Esc cancels", "closed" in frames[2].replace(" ", "") or "name picker:" not in frames[2], frames[2][-200:])

# cd at the prompt moves the pane, live while TUI runs.
frames = run_tui([
    lambda: hc("send", "a2", f"cd {BETA}"),
    1.5,
])
joined = "".join(frames)
check("cd moves pane (beta space gains pane)", "~/p/beta" in joined)
rec = get("a2")
check("hc foreground cwd now beta",
      (rec.get("foreground") or {}).get("cwd") == str(BETA),
      str((rec.get("foreground") or {}).get("cwd")))

# Foreground child internal cd must not move the pane.
frames = run_tui([
    lambda: hc("send", "a1", "sh -c 'cd /tmp; sleep 6'"),
    2.0,
])
rec = get("a1")
fg = rec.get("foreground") or {}
check("child foreground cwd is /tmp", fg.get("cwd") == "/tmp", str(fg))
check("child pid != root pid", fg.get("pid") != rec.get("pid"), str(fg))
joined = "".join(frames)
check("pane stays in alpha during child cd", "~/p/alpha" in joined)
check("no /tmp space from child", "/tmp" not in joined.replace("cd /tmp", ""))

# Nested interactive shell cd moves pane (#546 A):
# bash -i foreground pid != root, cd back to alpha.
frames = run_tui([
    lambda: hc("send", "a2", "bash -i"),
    1.0,
    lambda: hc("send", "a2", f"cd {ALPHA}"),
    1.5,
])
rec = get("a2")
fg = rec.get("foreground") or {}
check("bash -i foreground pid != root or shell argv",
      fg.get("pid") != rec.get("pid") or "bash" in str(fg.get("argv")), str(fg))
check("nested bash cd moves pane to alpha", "~/p/alpha" in "".join(frames))
hc("send", "a2", "exit")
time.sleep(0.5)

# Hover the first space row: full path in status hint.
# Tab row (0) + machine row (1) + space row (2) -> y=3 (1-based).
frames = run_tui([b"\x1b[<35;5;3M"])
# Diff rendering drops unchanged cells (cursor moves become
# spaces), so accept the full path as a subsequence.
squashed = frames[1].replace(" ", "")
def mostly(needle, hay):
    # LCS ratio: diff rendering may drop a few unchanged cells.
    prev = [0] * (len(hay) + 1)
    for c in needle:
        cur = [0]
        for j, h in enumerate(hay, 1):
            cur.append(prev[j - 1] + 1 if c == h else max(prev[j], cur[-1]))
        prev = cur
    return prev[-1] >= 0.9 * len(needle)
check("hover shows full path",
      any(mostly(str(d), squashed) for d in (ALPHA, BETA, SRC)),
      frames[1][-300:])

# Bookmarks (slice 2): prefix+Shift+B saves current dir.
frames = run_tui([PREFIX + b"B"])
check("bookmark saved hint", "bookmark" in frames[1] and "saved" in frames[1].replace(" ", ""), frames[1][-200:])
settings = list((BASE / "cfg").rglob("settings.json")) + list(HOME.rglob("settings.json"))
marks = []
for pth in settings:
    try:
        marks += json.loads(pth.read_text()).get("bookmarks", [])
    except Exception:
        pass
check("bookmarks persisted machine+dir",
      any(e.get("dir") == str(ALPHA) for e in marks), str(marks))
frames = run_tui([])
check("bookmark star shown", "\u2605" in frames[0], frames[0][:400])
frames = run_tui([PREFIX + b"B"])
check("bookmark removed panes keep running", len(terminals()) == 4)
# Empty + gone bookmarks seeded in settings.
GAMMA = HOME / "projects" / "gamma"
GAMMA.mkdir(parents=True, exist_ok=True)
for pth in settings:
    try:
        data = json.loads(pth.read_text())
    except Exception:
        continue
    data["bookmarks"] = [
        {"machine": "local", "dir": str(GAMMA)},
        {"machine": "local", "dir": str(HOME / "gone-497")},
        {"machine": "box", "dir": "/srv/x"},
    ]
    pth.write_text(json.dumps(data))
frames = run_tui([])
check("empty bookmark row shown", "~/p/gamma" in frames[0], frames[0][:600])
check("gone bookmark unavailable mark", "\u26a0" in frames[0], frames[0][:600])
check("offline machine bookmark shown", "box" in frames[0], frames[0][:600])
# Click gamma row: spawns pane there (row order recent-first,
# so scan sidebar rows until a pane appears).
for y in range(8, 16):
    if len(terminals()) == 5:
        break
    run_tui([f"\x1b[<0;5;{y}M\x1b[<0;5;{y}m".encode(), 1.5])
    time.sleep(0.5)
cwds = [str((get(t["name"]).get("foreground") or {}).get("cwd")) for t in terminals() if t.get("name")]
check("empty bookmark click spawns there",
      len(terminals()) == 5 and str(GAMMA) in cwds, str(cwds))

# Fold selected space (sidebar focus h), quit, settings remember it.
run_tui([PREFIX + b"h", b"h"])
settings = list((BASE / "cfg").rglob("settings.json")) + \
    list(HOME.rglob("settings.json"))
folded = []
for p in settings:
    try:
        folded += json.loads(p.read_text()).get("folded_spaces", [])
    except Exception:
        pass
check("fold persisted machine+dir", len(folded) >= 1
      and all(set(e) == {"machine", "dir"} for e in folded), str(folded))
frames = run_tui([])
check("restart still renders spaces", "~/p/alpha" in frames[0] or "~/p/beta" in frames[0])

# Persistence/close (slice 3): seeded layout tab restores,
# gone leaf unavailable slot, hotkey close kills unshared.
settings = list((BASE / "cfg").rglob("settings.json")) + list(HOME.rglob("settings.json"))
gamma_name = None
for t in terminals():
    if (get(t["name"]).get("foreground") or {}).get("cwd") == str(GAMMA):
        gamma_name = t["name"]
for pth in settings:
    try:
        data = json.loads(pth.read_text())
    except Exception:
        continue
    data["layout_tabs"] = [{
        "name": "work2", "selected": gamma_name, "stack": False,
        "split": {"row": [[0.5, {"leaf": gamma_name}], [0.5, {"leaf": "gone-addr"}]]},
        "pin": None,
    }]
    pth.write_text(json.dumps(data))
frames = run_tui([b"\x1b[<0;10;1M\x1b[<0;10;1m"])
check("layout tab restored", "work2" in frames[0], frames[0][:400])
check("unavailable slot shown", "unavailable" in frames[1], frames[1][:600])
frames = run_tui([b"\x1b[<0;10;1M\x1b[<0;10;1m", PREFIX + b"X", 1.5])
time.sleep(1.0)
check("hotkey close kills unshared pane",
      len(terminals()) == 4 and gamma_name not in [t.get("name") for t in terminals()],
      str([t.get("name") for t in terminals()]))

# Picker/move (slice 4).
frames = run_tui([PREFIX + b"a"])
check("add pane picker shown", "add pane" in frames[1] and "new pane here" in frames[1], frames[1][:400])
frames = run_tui([PREFIX + b"a", b"jj\r"])
check("picker adds existing pane", "added" in frames[2] or "2p" in frames[2], frames[2][:400])
frames = run_tui([PREFIX + b"M"])
check("move picker shown", "move pane" in frames[1], frames[1][:400])
frames = run_tui([PREFIX + b"M", b"\r"])
check("move to tab only", "moved" in "".join(frames) or "tab" in frames[2], frames[2][:400])

# Drag (slice 5): sidebar pane -> output right edge split.
drag_ok = False
for y in range(3, 16):
    frames = run_tui([
        f"\x1b[<0;5;{y}M".encode(),
        b"\x1b[<32;90;15M",
        b"\x1b[<0;90;15m",
    ])
    if "split right" in "".join(frames) or "already in layout" in "".join(frames) or "2p" in frames[3]:
        drag_ok = True
        break
check("drag edge split", drag_ok, frames[3][:400])

# Widths: fish label survives 60/80/100.
for cols in (60, 80, 100):
    frames = run_tui([], cols=cols)
    check(f"{cols} cols fish label", "~/p/" in frames[0])

for t in terminals():
    if t.get("name"):
        hc("kill", t["name"])
        hc("rm", t["name"])
hc("server", "stop")
print("RESULT", "PASS" if not FAIL else f"FAIL {FAIL}")
sys.exit(1 if FAIL else 0)
