#!/usr/bin/env python3
"""Real-hc PTY evidence for mod target-tab resolution (#641).

Usage:
  python3 scripts/test-mod-target-tab-pty.py <rtui-bin> <hc-bin>
  CAST_OUT=/path/file.cast python3 scripts/test-mod-target-tab-pty.py ...
Exit 0 = all pass. Isolated HOME/session; real hc + sh.
Seeds 3 panes + outside zpane (alpha) + bane (beta), builds
a flagged 3-pane `bronco` tab, then a test mod (focused,
plain keys) drives addressed herdr.run commands:
  j     terminal.pin zpane      (pin tab appears, bronco stays)
  k     pane.close zpane        (pin tab view-closes only;
                                 bronco 3p + zpane survive)
  j     terminal.pin zpane      (pin again)
        click bronco tab        (pin inactive)
  Down  tab.select zpane        (switches to the pin tab)
  Up    space.select beta       (force-leaves the pin tab)
Finally every seeded terminal is still alive in hc: the
addressed close killed nothing.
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
CAST_OUT = os.environ.get("CAST_OUT")
BASE = pathlib.Path("/tmp/rtui-mod641")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
ALPHA = BASE / "alpha"
BETA = BASE / "beta"
MOD = BASE / "mod641"
for d in (HOME, ALPHA, BETA, MOD, BASE / "rt", BASE / "state",
          BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
(MOD / "mod.json").write_text(json.dumps(
    {"place": "right", "size": 30, "focusable": True,
     "title": "mod641"}))
(MOD / "mod.js").write_text("""
import { action, panes, run, spaces } from "herdr";
import { v_flex, text } from "ratatui-shell";
const addr = (name) => {
  const p = panes().find((p) => String(p.title).includes(name));
  return p ? p.terminal : name;
};
action("key:j", () =>
  run("terminal.pin", { terminal: addr("zpane"), pinned: true }));
action("key:k", () =>
  run("pane.close", { pane: addr("zpane") }));
action("key:down", () =>
  run("tab.select", { id: addr("zpane") }));
action("key:up", () => {
  const sp = spaces().find((s) =>
    s.tabs.some((t) => String(t.name).includes("bane")));
  run("space.select", { id: sp ? sp.id : "beta" });
});
export default v_flex([
  text("mod641 target-tab"),
  text("j pin zpane"),
  text("k pane.close zpane"),
  text("Down tab.select zpane"),
  text("Up space.select beta"),
]);
""")
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "mod641",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []
CAST_EVENTS = []
CAST_T0 = None


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail and not ok else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV, capture_output=True, text=True)


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


def click(x, y):
    return f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode()


def run_tui(sends, cols=100, rows=30, settle=1.0):
    global CAST_T0
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ,
                struct.pack("HHHH", rows, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC, "--mod", str(MOD / "mod.js")],
        stdin=slave, stdout=slave,
        stderr=slave, env=ENV, cwd=str(ALPHA), close_fds=True)
    os.close(slave)
    CAST_T0 = time.time()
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
                if CAST_OUT:
                    CAST_EVENTS.append([
                        round(time.time() - CAST_T0, 3), "o",
                        chunk.decode(errors="replace"),
                    ])

    deadline = time.time() + 15
    while b"COMMAND" not in out and time.time() < deadline:
        drain(0.2)
    drain(1.2)
    for w in (cols - 2, cols):
        fcntl.ioctl(master, termios.TIOCSWINSZ,
                    struct.pack("HHHH", rows, w, 0, 0))
        os.kill(proc.pid, signal.SIGWINCH)
        drain(0.6)
    frames = [strip(out)]
    out = b""
    for data in sends:
        if isinstance(data, tuple) and data[0] == "resize":
            fcntl.ioctl(master, termios.TIOCSWINSZ,
                        struct.pack("HHHH", rows, data[1], 0, 0))
            os.kill(proc.pid, signal.SIGWINCH)
            drain(settle)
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


for name, cwd in (("pane1", ALPHA), ("pane2", ALPHA),
                  ("pane3", ALPHA), ("zpane", ALPHA),
                  ("bane", BETA)):
    r = hc("run", "--bg", "--name", name, "--cwd", str(cwd), "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

MOD_CLICK = click(90, 5)
frames = run_tui([
    b"\x02c", 2.0,          # stack: pane in tree (2)
    b"\x02c", 2.0,          # stack: pane in tree (3)
    b"\x02S", 1.0,          # stack off -> split view 3p
    b"\x02P", 1.0,          # flag layout: name prompt
    b"bronco\r", 1.5,       # name it, bronco active
    ("resize", 98), ("resize", 100),
    MOD_CLICK, 0.8,         # focus the mod
    b"j", 1.2,              # terminal.pin zpane
    ("resize", 98), ("resize", 100),
    MOD_CLICK, 0.8,
    b"k", 1.2,              # pane.close zpane (outside pane)
    ("resize", 98), ("resize", 100),
    MOD_CLICK, 0.8,
    b"j", 1.2,              # pin zpane again
    ("resize", 98), ("resize", 100),
    click(24, 1), 1.0,      # bronco tab (pin is tab 1, bronco 2)
    ("resize", 98), ("resize", 100),
    MOD_CLICK, 0.8,
    b"\x1b[B", 1.2,         # Down: tab.select zpane -> pin tab
    ("resize", 98), ("resize", 100),
    MOD_CLICK, 0.8,
    b"\x1b[A", 1.2,         # Up: space.select beta, leave pin
    ("resize", 98), ("resize", 100),
])
joined = "".join(frames)
check("flagged 3-pane tab built (bronco·3p)",
      "bronco\u00b73p" in joined, joined[-1200:])
check("terminal.pin zpane: pin created, bronco stayed active",
      "pinned local\u00b7zpane" in joined
      and joined.find("pinned local\u00b7zpane")
      < joined.find("tab closed (view only"),
      joined[-1200:])
check("pane.close outside zpane: only its pin tab view-closed",
      "tab closed (view only, terminal keeps running): local\u00b7zpane"
      in joined,
      joined[-1200:])
check("bronco 3p survives the addressed close",
      joined.rfind("bronco\u00b73p")
      > joined.find("tab closed (view only"),
      joined[-1200:])
check("tab.select zpane switches to its pin tab",
      re.search(r"tab: [^\n]*zpane[^\n]*\(local\u00b7zpane\)", joined)
      is not None,
      joined[-1200:])
space_msg = re.search(r"space: [^\u00b7\n]*beta", joined)
check("space.select beta force-leaves the pin tab",
      space_msg is not None
      and space_msg.start() > joined.find("(local\u00b7zpane)"),
      joined[-1200:])
ls = hc("ls")
alive = [n for n in ("pane1", "pane2", "pane3", "zpane", "bane")
         if n in ls.stdout]
check("addressed close killed nothing (all seeded alive)",
      len(alive) == 5, ls.stdout + ls.stderr)

if CAST_OUT:
    header = {
        "version": 2, "width": 100, "height": 30,
        "timestamp": int(CAST_T0),
        "env": {"TERM": "xterm-256color"},
    }
    with open(CAST_OUT, "w") as f:
        f.write(json.dumps(header) + "\n")
        for ev in CAST_EVENTS:
            f.write(json.dumps(ev) + "\n")
    print(f"cast: {CAST_OUT} ({len(CAST_EVENTS)} events)")

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
