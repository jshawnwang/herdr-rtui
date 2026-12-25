#!/usr/bin/env python3
"""Real-hc PTY evidence for uniform space-stack exit (#644).

Usage:
  python3 scripts/test-space-stack-exit-pty.py <rtui-bin> <hc-bin>
  CAST_OUT=/path/file.cast python3 scripts/test-space-stack-exit-pty.py ...
Exit 0 = all pass. Isolated HOME/session; real hc + sh.
Alpha + beta spaces, 2 shells each, plus a test mod.
Checks every switch path leaves the space stack the
same way: failed Alt+Right cycle (1 tab) keeps it,
pin toggle acts on the expanded pane, sidebar space
click on a pin tab + `~` restores the pin tab, Alt+1,
prefix+1, Alt+Right tab cycle, PinTab chrome click,
mod tab.select / space.select / tab.new, prefix+x
close, and flag prompt (keeps stack) -> commit /
unflag (leave it). Pill presence/absence is read from
a full redraw after each step.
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
BASE = pathlib.Path("/tmp/rtui-spaceexit644")
shutil.rmtree(BASE, ignore_errors=True)
HOME = BASE / "home"
ALPHA = BASE / "alpha"
BETA = BASE / "beta"
MOD = BASE / "mod644"
for d in (HOME, ALPHA, BETA, MOD, BASE / "rt", BASE / "state",
          BASE / "cfg", BASE / "cache"):
    d.mkdir(parents=True)
(MOD / "mod.json").write_text(json.dumps(
    {"place": "right", "size": 30, "focusable": True,
     "title": "mod644"}))
(MOD / "mod.js").write_text("""
import { action, run } from "herdr";
import { v_flex, text } from "ratatui-shell";
action("key:j", () => run("tab.select", { index: 1 }));
action("key:up", () =>
  run("space.select", { id: "/t/r/beta" }));
action("key:down", () => run("tab.new", {}));
export default v_flex([
  text("mod644 space-stack exit"),
  text("j tab.select 1"),
  text("Up space.select beta"),
  text("Down tab.new"),
]);
""")
ENV = {
    **os.environ,
    "HOME": str(HOME),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "spaceexit644",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []
CAST_EVENTS = []
CAST_T0 = None


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name
          + (f" {detail}" if detail and not ok else ""))
    if not ok:
        FAIL.append(name)


def hc(*args):
    return subprocess.run([HC, *args], env=ENV,
                          capture_output=True, text=True)


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ",
                  b).decode(errors="replace")


def click(x, y):
    return f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode()


def run_tui(steps, cols=100, rows=30):
    """steps: (label, bytes, settle). Returns label ->
    frame text incl. a resize redraw after each step."""
    global CAST_T0
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ,
                struct.pack("HHHH", rows, cols, 0, 0))
    proc = subprocess.Popen(
        [BIN, "--hc-path", HC, "--mod", str(MOD / "mod.js")],
        stdin=slave, stdout=slave, stderr=slave, env=ENV,
        cwd=str(ALPHA), close_fds=True)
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

    def redraw():
        for w in (cols - 2, cols):
            fcntl.ioctl(master, termios.TIOCSWINSZ,
                        struct.pack("HHHH", rows, w, 0, 0))
            os.kill(proc.pid, signal.SIGWINCH)
            drain(0.5)

    deadline = time.time() + 15
    while b"COMMAND" not in out and time.time() < deadline:
        drain(0.2)
    drain(1.2)
    redraw()
    frames = {"start": strip(out)}
    out = b""
    for label, data, settle in steps:
        os.write(master, data)
        drain(settle)
        redraw()
        frames[label] = strip(out)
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


for name, cwd in (("a1pane", ALPHA), ("a2pane", ALPHA),
                  ("b1pane", BETA), ("b2pane", BETA)):
    r = hc("run", "--bg", "--name", name, "--cwd", str(cwd),
           "/bin/sh")
    check(f"seed {name}", r.returncode == 0, r.stderr.strip())
time.sleep(2)

# Sidebar rows: tab=1 machine=2 alpha=3 a1=4 a2=5
# beta=6 b1=7 b2=8. Space name zone x>=5.
ALPHA_CLICK = click(5, 3)
BETA_CLICK = click(5, 6)
MOD_CLICK = click(90, 5)
frames = run_tui([
    ("pick-b1", click(10, 7), 1.0),
    ("stack-alpha", ALPHA_CLICK, 1.0),
    ("failed-tab-cycle", b"\x1b[1;3C", 1.0),   # Alt+Right, 1 tab
    ("cycle-a2", b"\x1b[1;3B", 1.0),           # Alt+Down
    ("pin-toggle", b"\x02P", 1.0),             # pin expanded a2
    ("beta-on-pin", BETA_CLICK, 1.0),
    ("tilde-exit", b"~", 1.0),
    ("stack-alpha2", ALPHA_CLICK, 1.0),
    ("alt-digit", b"\x1b1", 1.0),
    ("stack-alpha3", ALPHA_CLICK, 1.0),
    ("prefix-digit", b"\x021", 1.0),
    ("stack-alpha4", ALPHA_CLICK, 1.0),
    ("alt-tab-cycle", b"\x1b[1;3C", 1.0),      # Alt+Right
    ("stack-alpha5", ALPHA_CLICK, 1.0),
    ("pintab-click", click(7, 1), 1.0),  # truncated pin label, not the flag
    ("stack-alpha6", ALPHA_CLICK, 1.0),
    ("mod-focus", MOD_CLICK, 1.2),
    ("mod-focus-b", MOD_CLICK, 1.2),
    ("mod-tab-select", b"j", 1.2),
    ("mod-tab-select-refresh", b"r", 1.0),
    ("stack-alpha7", ALPHA_CLICK, 1.0),
    ("mod-focus2", MOD_CLICK, 1.2),
    ("mod-focus2-b", MOD_CLICK, 1.2),
    ("mod-space-select", b"\x1b[A", 1.2),
    ("stack-alpha8", ALPHA_CLICK, 1.0),
    ("mod-focus3", MOD_CLICK, 1.2),
    ("mod-focus3-b", MOD_CLICK, 1.2),
    ("mod-tab-new", b"\x1b[B", 2.5),
    ("esc-command", b"\x1b", 0.8),
    ("close-new-tab", b"\x02x", 1.5),
    ("pick-b1-again", click(10, 7), 1.0),
    ("stack-pane", b"\x02c", 2.5),
    ("esc-command2", b"\x1b", 0.8),
    ("stack-off-split", b"\x02S", 1.0),
    ("stack-alpha9", ALPHA_CLICK, 1.0),
    ("flag-prompt", b"\x02P", 1.0),
    ("flag-commit", b"bronco\r", 1.5),
    ("flag-refresh", b"r", 1.0),
    ("stack-alpha10", ALPHA_CLICK, 1.0),
    ("unflag", b"\x02P", 1.0),
    ("unflag-refresh", b"r", 1.0),
])

# Stack-on evidence is the status message naming the
# stack; exit steps replace it with their landing
# message, so absence of the stack message + the
# landing pane/tab is the exit evidence (the pill
# itself is truncated by the mod dock at 100 cols).
STACK_MSG = "stack (2 terminals)"
def has(label, *subs):
    return all(s in frames[label] for s in subs)

def lacks(label, *subs):
    return all(s not in frames[label] for s in subs)

check("space click stacks alpha (2)",
      has("stack-alpha", "alpha stack (2 terminals)"),
      frames["stack-alpha"][-900:])
check("failed Alt+Right cycle keeps stack",
      has("failed-tab-cycle", "1 tab")
      and has("cycle-a2", "stack 2/2"),
      frames["failed-tab-cycle"][-900:])
check("Alt+Down cycles expanded a2",
      has("cycle-a2", "stack 2/2", "a2pane"),
      frames["cycle-a2"][-900:])
check("pin toggle pins expanded a2, stack off",
      has("pin-toggle", "pinned", "a2pane")
      and lacks("pin-toggle", STACK_MSG),
      frames["pin-toggle"][-900:])
check("beta click on pin tab stacks beta",
      has("beta-on-pin", "beta stack (2 terminals)"),
      frames["beta-on-pin"][-900:])
check("~ exit restores pin tab + a2pane",
      has("tilde-exit", "stack off", "a2pane")
      and lacks("tilde-exit", STACK_MSG),
      frames["tilde-exit"][-900:])
check("Alt+1 exits to pin tab",
      has("alt-digit", "a2pane") and lacks("alt-digit", STACK_MSG),
      frames["alt-digit"][-900:])
check("prefix+1 exits to pin tab",
      has("prefix-digit", "a2pane")
      and lacks("prefix-digit", STACK_MSG),
      frames["prefix-digit"][-900:])
check("Alt+Right tab cycle exits to pin tab",
      has("alt-tab-cycle", "a2pane")
      and lacks("alt-tab-cycle", STACK_MSG),
      frames["alt-tab-cycle"][-900:])
check("PinTab chrome click exits to pin tab",
      has("pintab-click", "a2pane")
      and lacks("pintab-click", STACK_MSG),
      frames["pintab-click"][-900:])
check("mod focus keeps stack",
      has("mod-focus", "alpha stack (2 terminals)"),
      frames["mod-focus"][-900:])
check("mod tab.select exits to pin tab",
      (has("mod-tab-select", "a2pane")
       or has("mod-tab-select-refresh", "a2pane"))
      and lacks("mod-tab-select-refresh", STACK_MSG),
      (frames["mod-tab-select"]
       + frames["mod-tab-select-refresh"])[-900:])
check("mod space.select beta exits",
      has("mod-space-select", "beta", "b1pane")
      and lacks("mod-space-select", STACK_MSG),
      frames["mod-space-select"][-900:])
check("mod tab.new exits into new tab",
      (has("mod-tab-new", "tab.new:")
       or has("mod-tab-new", "tab.new ready:"))
      and lacks("mod-tab-new", STACK_MSG),
      frames["mod-tab-new"][-900:])
check("prefix+x closes new tab, stack stays off",
      (has("close-new-tab", "tab closed")
       or has("close-new-tab", "attach unavailable"))
      and lacks("close-new-tab", STACK_MSG),
      frames["close-new-tab"][-900:])
check("flag prompt keeps stack (commit next)",
      has("flag-prompt", "Enter flags"),
      frames["flag-prompt"][-900:])
check("flag commit lands bronco, stack off",
      (has("flag-commit", "flagged bronco")
       or has("flag-refresh", "bronco")
       or has("stack-alpha10", "bronco"))
      and lacks("flag-refresh", STACK_MSG),
      (frames["flag-commit"] + frames["flag-refresh"])[-900:])
check("unflag while stacked lands main, stack off",
      (has("unflag", "unflagged bronco")
       or has("unflag-refresh", "unflagged bronco"))
      and lacks("unflag-refresh", STACK_MSG),
      (frames["unflag"] + frames["unflag-refresh"])[-900:])

ls = hc("ls")
alive = [n for n in ("a1pane", "a2pane", "b1pane", "b2pane")
         if n in ls.stdout]
check("seeded panes still alive", len(alive) == 4,
      ls.stdout + ls.stderr)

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
