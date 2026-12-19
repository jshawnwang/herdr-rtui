#!/usr/bin/env python3
"""PTY regression tests for keybinding dispatch (#83).

A dispatched binding must consume the key: it must never also
run the built-in handler or the selection keys.
Guide examples that used to misbehave (v0.2.6, PTY 160x30
(wide enough that status detail is not truncated),
--demo): alt-down -> agent.next moved t1->t3, q -> app.help
quit anyway, prefix+] widened+persisted the sidebar.

Usage: python3 scripts/test-keybindings-pty.py [path-to-herdr-rtui]
Default binary: target/debug/herdr-rtui (build it first).
Exit 0 = all pass, 1 = a case failed. Demo data only.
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

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/debug/herdr-rtui")
FAILURES = []


def run_case(name, keys, sends, mod=None, settings=None, expect_quit=False):
    """Run the TUI in a PTY with a temp config home; return
    (alive_after_sends, stripped_output, settings_dict)."""
    home = pathlib.Path(f"/tmp/rtui-keybindings-{name}")
    shutil.rmtree(home, ignore_errors=True)
    cfg = home / ".config/herdr-rtui"
    cfg.mkdir(parents=True)
    sections = keys if keys and all(isinstance(v, dict) for v in keys.values()) else {"global": keys}
    (cfg / "keys.json").write_text(json.dumps(sections))
    (cfg / "settings.json").write_text(
        json.dumps({"sidebar_width": 22, **(settings or {})}))
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 160, 0, 0))
    env = {**os.environ, "HOME": str(home), "TERM": "xterm-256color"}
    argv = [BIN, "--demo"] + (["--mod", mod] if mod else [])
    proc = subprocess.Popen(
        argv, stdin=slave, stdout=slave, stderr=slave,
        env=env, cwd=str(ROOT), close_fds=True)
    os.close(slave)
    out = b""

    def drain(seconds=0.7):
        nonlocal out
        end = time.time() + seconds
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

    # Wait for the first frame before sending keys: under load
    # a fixed sleep loses keys sent before raw mode/event loop
    # starts, which made cases flaky (#151).
    deadline = time.time() + 8
    while b"COMMAND" not in out and time.time() < deadline:
        drain(0.2)
    drain(0.6)
    for data in sends:
        os.write(master, data)
        drain(0.9)
    # Quit can lag under CPU throttling; quit cases wait
    # for exit instead of judging on a fixed drain.
    if expect_quit:
        deadline = time.time() + 4
        while proc.poll() is None and time.time() < deadline:
            drain(0.2)
    alive = proc.poll() is None
    if alive:
        os.write(master, b"\x02q")  # prefix+q quits (#151; Ctrl+C does not)
        drain(0.4)
    try:
        proc.wait(timeout=2)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()
    os.close(master)
    text = out.decode("utf-8", "replace")
    text = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", text)
    text = re.sub(r"\x1b\][^\x07]*\x07", "", text)
    settings = json.loads((cfg / "settings.json").read_text())
    return alive, text, settings


def check(name, condition, detail=""):
    print(f"{'PASS' if condition else 'FAIL'} {name} {detail}".rstrip())
    if not condition:
        FAILURES.append(name)


def last_selected(text):
    # Modal pill names selected pane after navigation
    # (COMMAND \u00b7 codex); demo t2=codex, t1=claude.
    found = re.findall(r"(?:COMMAND \u00b7 |local\u00b7)(claude|codex|shell)", text)
    if found:
        return {"claude": "1", "codex": "2", "shell": "3"}[found[-1]]
    found = re.findall(r">\[(?:working|blocked|idle)\] t(\d)", text)
    return found[-1] if found else None


# alt-down -> agent.next: one step t1->t2, not t1->t3.
alive, text, _ = run_case(
    "alt-down", {"alt-down": "agent.next"}, [b"\x1b[1;3B"])
check("alt-down moves one", alive and last_selected(text) == "2",
      f"selected=t{last_selected(text)}")

# alt-j -> agent.next: same, built-in j must not add a step.
alive, text, _ = run_case("alt-j", {"alt-j": "agent.next"}, [b"\x1bj"])
check("alt-j moves one", alive and last_selected(text) == "2",
      f"selected=t{last_selected(text)}")

# q -> app.help: help runs, app does not quit.
alive, text, _ = run_case("q-help", {"q": "app.help"}, [b"\x02\x1b", b"q"])
check("q remap does not quit", alive and "keyboard shortcuts" in text)

# q -> unsupported command: consumed + reported, no quit.
alive, text, _ = run_case("q-unsupported", {"q": "app.palette"}, [b"\x02\x1b", b"q"])
check("q unsupported does not quit",
      alive and "app.pale" in text)  # diff-rendered fragment

# ctrl-c -> app.help: binding wins over Ctrl+C-quit.
alive, text, _ = run_case("ctrl-c", {"ctrl-c": "app.help"}, [b"\x03"])
check("ctrl-c remap does not quit", alive and "keyboard shortcuts" in text)

# enter -> refresh: refresh only, pane not focused (NORMAL).
alive, text, _ = run_case("enter", {"enter": "refresh"}, [b"\x02\x1b", b"\r"])
check("enter remap does not focus",
      alive and "COMMAND" in text.split("refresh")[-1])

# prefix+] (changelog detail): no sidebar resize/persist.
alive, text, settings = run_case(
    "prefix-bracket", {}, [b"\x02]"], mod="mods/changelog/mod.js")
check("prefix+] does not resize",
      alive and settings.get("sidebar_width") == 22
      and "hangelog" in text,  # diff-rendered fragment
      f"settings={settings}")

# #163 prefix+j is core spatial focus down, not legacy
# select_next: selection does not move.
alive, text, _ = run_case(
    "prefix-j", {}, [b"\x02j"], mod="mods/legacy-hotkeys/mod.js")
check("prefix+j spatial, no select", alive and last_selected(text) in (None, "1"),
      f"selected=t{last_selected(text)}")

# } -> app.help and shift-] -> app.help: shifted glyph binds,
# built-in split resize must not run/persist.
for name, keys in [("brace", {"}": "app.help"}),
                   ("shift-bracket", {"shift-]": "app.help"})]:
    alive, text, settings = run_case(name, keys, [b"\x02\x1b", b"}"])
    check(f"{name} binding wins", alive and "keyboard shortcuts" in text
          and "main_split" not in settings, f"settings={settings}")

# Q (shift-q) -> app.help: uppercase implies shift.
alive, text, _ = run_case("shift-q", {"shift-q": "app.help"}, [b"\x02\x1b", b"Q"])
check("shift-q binding wins", alive and "keyboard shortcuts" in text)

# Esc bound, with a mouse selection active: binding wins over
# selection-clear. Drag-select, release (copy), then Esc.
drag = [b"\x1b[<0;10;5M", b"\x1b[<32;20;5M", b"\x1b[<0;20;5m"]
alive, text, _ = run_case("esc-selection", {"esc": "refresh"}, drag + [b"\x1b"])
check("esc binding beats selection-clear",
      alive and "selection cleared" not in text)

# #151: Esc / plain q / Ctrl+C never quit; only prefix+q does.
# Esc needs a longer drain (lone ESC byte vs escape sequence).
alive, text, _ = run_case("esc-sidebar", {}, [b"\x02\x1b", b"\x1b"])
check("esc in sidebar does not quit", alive)
alive, text, _ = run_case("esc-mod-esc", {}, [b"\x02\x1b", b"\t", b"\x1b", b"\x1b"])
check("esc from mod, esc in sidebar does not quit", alive)
alive, text, _ = run_case("plain-q", {}, [b"\x02\x1b", b"q"])
check("plain q does not quit", alive and "quit" in text)  # diff-rendered fragment
alive, text, _ = run_case("ctrl-c-noquit", {}, [b"\x03"])
check("ctrl+c without selection does not quit", alive)
alive, text, _ = run_case("prefix-q", {}, [b"\x02", b"q"], expect_quit=True)
check("prefix+q quits built-in", not alive)
alive, text, _ = run_case("prefix-q-pane", {}, [b"\x02", b"q"], expect_quit=True)
check("prefix+q quits from pane focus", not alive)
# #163 PR2 trap-proof: essential prefix+q cannot be remapped
# away; the binding is refused and quit still works.
alive, text, _ = run_case("prefix-q-remap", {"prefix+q": "refresh"}, [b"\x02", b"q"], expect_quit=True)
check("prefix+q essential, remap refused, quits", not alive)

# #152: Ctrl+B ? opens the shortcut help overlay with the
# default mod (built-in prefix binding, legacy-herdr prefix).
alive, text, _ = run_case("help-default", {}, [b"\x02?"])
check("ctrl+b ? opens help", alive and "keyboard shortcuts" in text
      and "Mode / move (COMMAND)" in text)

# Esc closes help, does not exit hr.
alive, text, _ = run_case("help-esc-close", {}, [b"\x02?", b"\x1b"])
check("esc closes help, no exit", alive and "keyboard shortcuts" in text)

# q closes help, does not quit.
alive, text, _ = run_case("help-q-close", {}, [b"\x02?", b"q"])
check("q closes help, no quit", alive and "keyboard shortcuts" in text)

# Configurable prefix: settings "prefix": "ctrl+a" moves help
# to Ctrl+A ?, and the overlay names the configured prefix.
alive, text, _ = run_case(
    "help-custom-prefix", {}, [b"\x01?"], settings={"prefix": "ctrl+a"})
check("custom prefix opens help", alive
      and "keyboard shortcuts" in text and "Ctrl+A" in text)


# #525 slice 1: start COMMAND + first-run hint; unknown
# COMMAND key hints/no leak; i enters TYPE; prefix returns
# COMMAND; plain Tab cycles in COMMAND.
alive, text, _ = run_case("modal-start", {}, [])
check("start COMMAND first-run hint",
      alive and "COMMAND" in text and "i or click pane to type" in text)
alive, text, _ = run_case("modal-unknown", {}, [b"x"])
check("unknown COMMAND key hint",
      alive and "no binding for x" in text and "i type" in text)
alive, text, _ = run_case("modal-i-type", {}, [b"i", b"hello"])
check("i enters TYPE typing", alive and "TYPE" in text and "hello" in text)
alive, text, _ = run_case("modal-prefix-command", {}, [b"i", b"\x02\x1b"])
check("prefix returns COMMAND", alive and "COMMAND" in text)
alive, text, _ = run_case("prefix-tab-cycle", {}, [b"\x02\t"])
check("prefix+tab cycles focus", alive and "sidebar" in text)
alive, text, _ = run_case("sidebar-tab", {}, [b"\x02\x1b", b"\t"])
check("sidebar plain tab cycles", alive and "mod" in text)
alive, text, _ = run_case("prefix-hjkl", {}, [b"\x02h", b"\x02h"])
check("prefix+h spatial to sidebar", alive and "sidebar" in text)
# Locked: Ctrl+g locks (TYPE pill + locked hint), plain
# q/Tab reserved, Ctrl+g unlocks to TYPE.
alive, text, _ = run_case(
    "locked", {}, [b"i", b"\x07", b"q", b"\t", b"\x07"])
check("locked toggle + unlock", alive and "locked" in text and "unlocked" in text)
alive, text, _ = run_case("locked-timeout", {}, [b"i", b"\x07", b"\x02"])
check("locked prefix timeout flush", alive and "reserved for program" in text)

# #163 PR2 modifier fallthrough: unbound Alt+]/Alt+j/Ctrl+q
# in Sidebar never run plain ]/j/q.
alive, text, settings = run_case(
    "fallthrough", {}, [b"\x02\x1b", b"\x1b]", b"\x1bj", b"\x11"])
check("alt-]/alt-j/ctrl-q no fallthrough",
      alive and settings.get("sidebar_width") == 22
      and last_selected(text) in (None, "1") and "no binding" in text,
      f"settings={settings} selected=t{last_selected(text)}")
# Alt+Tab in COMMAND does not cycle focus like plain Tab.
alive, text, _ = run_case("alt-tab-pane", {}, [b"\x1b[9;3u"])
check("alt+tab no cycle in COMMAND", alive and "nobinding" in text.replace(" ", ""))
# Terminal-scope send:ctrl-w deletes draft word in TYPE only.
alive, text, _ = run_case(
    "send-ctrl-w",
    {"terminal": {"ctrl-w": "send:ctrl-w"}},
    [b"i", b"hello world", b"\x17"])
check("terminal send:ctrl-w draft word-delete",
      alive and "hello" in text)
# Unknown keys.json section ignored, never wins.
alive, text, _ = run_case(
    "unknown-section", {"bogus": {"alt-j": "quit"}}, [b"\x1bj"])
check("unknown section ignored", alive and last_selected(text) in (None, "1"))
# Object args honoured: agent.select index 2.
alive, text, _ = run_case(
    "object-args",
    {"global": {"alt-j": {"command": "agent.select", "args": {"index": 2}}}},
    [b"\x1bj"])
check("object args index honoured", alive and last_selected(text) == "2",
      f"selected=t{last_selected(text)}")
# Trap-proof: hotkeys:false still prefix+Tab cycles and
# prefix+q quits (run_case final send).
alive, text, _ = run_case(
    "hotkeys-off-essential", {}, [b"\x02\t"], settings={"hotkeys": False})
check("hotkeys:false essential prefix+tab works",
      alive and "sidebar" in text)
# Invalid plain prefix falls back to ctrl+b (help opens).
alive, text, _ = run_case(
    "bad-prefix", {}, [b"\x02?"], settings={"prefix": "x"})
check("invalid prefix falls back to ctrl+b",
      alive and "keyboard shortcuts" in text)

if FAILURES:
    print(f"keybindings PTY: FAIL ({', '.join(FAILURES)})")
    sys.exit(1)
print("keybindings PTY: PASS (all cases)")
