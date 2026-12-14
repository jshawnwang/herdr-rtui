#!/usr/bin/env python3
"""Record a scripted demo TUI session as an asciicast v2 (.cast) file.

Every PR should carry an asciinema cast as evidence (see AGENTS.md).
This drives the real TUI in a PTY at a fixed 100x30 with demo data
only -- no live hc, no auto-launch, no user config -- and sends a
fixed key script (#163 PR2): start Pane, Tab reserved,
Alt+j unbound chord (no fallthrough), Ctrl+B Tab cycle,
Tab in Sidebar/Mod, Ctrl+B Enter focus Pane, Ctrl+B g
locked, q reserved, Ctrl+B g unlock, Ctrl+B ? help,
Esc close, Ctrl+B q quit.

If the `asciinema` CLI is available it does the recording; otherwise
this script captures the PTY itself and writes asciicast v2 JSON
lines (header + [time, "o"/"i", data] events), which asciinema
player / asciinema.org accept.

Usage:
    python3 scripts/record-cast.py [--binary PATH] [--output PATH]
                                   [--cols 100] [--rows 30]
                                   [--no-asciinema]
"""

import argparse
import codecs
import fcntl
import json
import os
import pty
import select
import shlex
import shutil
import struct
import subprocess
import sys
import termios
import time

# (delay_seconds_from_start, bytes_to_send, label)
KEY_SCRIPT = [
    (0.8, b"\t", "Tab reserved in Pane"),
    (1.6, b"\x1bj", "Alt+j unbound chord, no fallthrough"),
    (2.4, b"\x02\t", "prefix+Tab cycle focus"),
    (3.2, b"\t", "Tab in Sidebar/Mod"),
    (4.0, b"\x02\r", "prefix+Enter focus Pane"),
    (4.8, b"\x02g", "prefix+g locked"),
    (5.6, b"q", "q reserved while locked"),
    (6.4, b"\x02g", "prefix+g unlock"),
    (7.2, b"\x02?", "prefix+? help"),
    (8.4, b"\x1b", "Esc close help"),
    (9.2, b"\x02q", "prefix+q quit"),
]
TIMEOUT = 15.0

# Overlay scenario (#192): --mod braille-clock opens as a
# floating window over the demo panes (100x30: window at
# cols 39-62, rows 9-22, 1-based). Drag its title bar,
# Esc (window stays — non-modal), click beside (passes to
# the pane), close with x, quit. SGR mouse sequences.
def _sgr(btn, x, y, release=False):
    return f"\x1b[<{btn};{x};{y}{'m' if release else 'M'}".encode()

OVERLAY_SCRIPT = [
    (1.2, _sgr(0, 45, 9), "press clock title bar"),
    (1.8, _sgr(32, 55, 12), "drag clock window"),
    (2.4, _sgr(0, 55, 12, release=True), "drop clock window"),
    (3.2, b"\x1b", "Esc (window stays, non-modal)"),
    (4.0, _sgr(0, 5, 5), "click beside window"),
    (4.4, _sgr(0, 5, 5, release=True), "release beside"),
    (5.2, _sgr(0, 70, 12), "press x close"),
    (5.8, _sgr(0, 70, 12, release=True), "release x (closed)"),
    (6.6, b"\x02q", "prefix+q quit"),
]

# Paint-clock scenario (#211): --mod paint-clock docks right;
# watch it tick (second hand + digital seconds + ticks
# counter advance once a second), then click its Close
# button (100x30: "[ Close ]" at row 22) — Close quits the
# MOD only (cx.close), program stays alive; prefix+q then
# quits the TUI, proving it survived the Close click.
PAINT_CLOCK_SCRIPT = [
    (2.6, _sgr(0, 73, 22), "press paint-clock Close"),
    (3.2, _sgr(0, 73, 22, release=True), "release Close (mod off, app alive)"),
    (4.2, b"\x02q", "prefix+q quit"),
]


def set_winsize(fd, cols, rows):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))


def drive_pty(argv, cols, rows, env, script=KEY_SCRIPT):
    """Run argv in a PTY, send KEY_SCRIPT, return (exit_code, events)."""
    master, slave = pty.openpty()
    set_winsize(slave, cols, rows)
    proc = subprocess.Popen(
        argv,
        stdin=slave,
        stdout=slave,
        stderr=slave,
        env=env,
        close_fds=True,
    )
    os.close(slave)
    os.set_blocking(master, False)

    events = []
    decoder = codecs.getincrementaldecoder("utf-8")("replace")
    start = time.monotonic()
    pending = list(script)
    exit_code = None
    while True:
        now = time.monotonic() - start
        while pending and pending[0][0] <= now:
            _, data, _label = pending.pop(0)
            try:
                os.write(master, data)
            except OSError:
                pass
            events.append([round(now, 6), "i", data.decode("utf-8", "replace")])
        if now > TIMEOUT:
            proc.kill()
            exit_code = proc.wait()
            break
        readable, _, _ = select.select([master], [], [], 0.05)
        if master in readable:
            try:
                chunk = os.read(master, 65536)
            except OSError:
                chunk = b""
            if chunk:
                text = decoder.decode(chunk)
                if text:
                    events.append([round(time.monotonic() - start, 6), "o", text])
                continue
        if proc.poll() is not None:
            # Drain whatever is left, then finish.
            try:
                while True:
                    chunk = os.read(master, 65536)
                    if not chunk:
                        break
                    text = decoder.decode(chunk)
                    if text:
                        events.append(
                            [round(time.monotonic() - start, 6), "o", text]
                        )
            except OSError:
                pass
            exit_code = proc.returncode
            break
    os.close(master)
    tail = decoder.decode(b"", final=True)
    if tail:
        events.append([round(time.monotonic() - start, 6), "o", tail])
    return exit_code, events


def write_cast(path, cols, rows, title, events):
    header = {
        "version": 2,
        "width": cols,
        "height": rows,
        "title": title,
        "env": {"TERM": "xterm-256color"},
    }
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(json.dumps(header) + "\n")
        for event in events:
            fh.write(json.dumps(event) + "\n")


def validate_cast(path, cols, rows):
    with open(path, encoding="utf-8") as fh:
        lines = [line for line in fh.read().splitlines() if line.strip()]
    if len(lines) < 2:
        raise SystemExit(f"cast {path}: too few lines ({len(lines)})")
    header = json.loads(lines[0])
    if header.get("version") != 2:
        raise SystemExit(f"cast {path}: header version != 2: {header!r}")
    if header.get("width") != cols or header.get("height") != rows:
        raise SystemExit(
            f"cast {path}: size {header.get('width')}x{header.get('height')}"
            f" != {cols}x{rows}"
        )
    outputs = 0
    for line in lines[1:]:
        event = json.loads(line)
        if not (isinstance(event, list) and len(event) == 3):
            raise SystemExit(f"cast {path}: bad event {event!r}")
        if event[1] == "o" and event[2]:
            outputs += 1
    if outputs == 0:
        raise SystemExit(f"cast {path}: no output events")
    return len(lines) - 1, outputs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="./target/debug/herdr-rtui")
    parser.add_argument("--output", default="herdr-rtui.cast")
    parser.add_argument("--cols", type=int, default=100)
    parser.add_argument("--rows", type=int, default=30)
    parser.add_argument("--title", default="herdr-rtui --demo (Tab/Enter/Esc/Esc/q/Ctrl+C/Ctrl+B q)")
    parser.add_argument(
        "--scenario",
        choices=["keys", "overlay", "paint-clock"],
        default="keys",
        help="keys: #163 key script; overlay: #192 clock window drag/Esc/close; paint-clock: docked paint clock ticking, Close button closes mod only, prefix+q quits",
    )
    parser.add_argument(
        "--no-asciinema",
        action="store_true",
        help="force the built-in PTY capture even if asciinema exists",
    )
    args = parser.parse_args()

    if not os.path.isfile(args.binary):
        raise SystemExit(
            f"binary not found: {args.binary} (build first: cargo build --workspace)"
        )

    # Demo data only: deterministic, no live hc, no user config.
    tui_argv = [args.binary, "--demo", "--no-config", "--no-auto-launch"]
    script = KEY_SCRIPT
    if args.scenario == "overlay":
        tui_argv += ["--mod", "mods/braille-clock/mod.js"]
        script = OVERLAY_SCRIPT
    if args.scenario == "paint-clock":
        tui_argv += ["--mod", "mods/paint-clock/mod.js"]
        script = PAINT_CLOCK_SCRIPT
    env = dict(os.environ, TERM="xterm-256color")

    asciinema = None if args.no_asciinema else shutil.which("asciinema")
    if asciinema:
        argv = [
            asciinema,
            "rec",
            "--cols", str(args.cols),
            "--rows", str(args.rows),
            "--title", args.title,
            "--overwrite",
            "--command", shlex.join(tui_argv),
            args.output,
        ]
        exit_code, _events = drive_pty(argv, args.cols, args.rows, env, script)
        method = f"asciinema ({asciinema})"
    else:
        exit_code, events = drive_pty(tui_argv, args.cols, args.rows, env, script)
        write_cast(args.output, args.cols, args.rows, args.title, events)
        method = "built-in PTY capture (asciinema not found)"

    if exit_code != 0:
        raise SystemExit(
            f"recorded process exited {exit_code} (expected 0 via quit); "
            f"cast kept at {args.output}"
        )
    total, outputs = validate_cast(args.output, args.cols, args.rows)
    size = os.path.getsize(args.output)
    print(
        f"cast: {args.output} ({size} bytes, {args.cols}x{args.rows}, "
        f"{total} events, {outputs} output, via {method})"
    )
    print("keys: " + " ".join(label for _, _, label in script))
    return 0


if __name__ == "__main__":
    sys.exit(main())
