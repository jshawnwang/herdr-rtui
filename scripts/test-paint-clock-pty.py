#!/usr/bin/env python3
"""Real-hc PTY evidence for paint-clock backend (refs #513).

Plain PTY = no kitty answer, so this is the honest braille
fallback path: clock face in braille, digital time ticking,
no kitty placeholder cells, typing reaches the pane, quit
works, 60/80/100 cols do not crash. Kitty pixels are
verified in the Rio fork (screenshot evidence), not here.

Usage: python3 scripts/test-paint-clock-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass.
"""
import fcntl, os, pathlib, pty, re, select, shutil, struct, subprocess, sys, termios, time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
REPO = pathlib.Path(__file__).resolve().parent.parent
BASE = pathlib.Path("/tmp/rtui-paint-clock")
shutil.rmtree(BASE, ignore_errors=True)
for d in ("home", "rt", "state", "cfg", "cache"):
    (BASE / d).mkdir(parents=True)
ENV = {**os.environ, "HOME": str(BASE / "home"),
       "XDG_RUNTIME_DIR": str(BASE / "rt"),
       "XDG_STATE_HOME": str(BASE / "state"),
       "XDG_CONFIG_HOME": str(BASE / "cfg"),
       "XDG_CACHE_HOME": str(BASE / "cache"),
       "HC_SESSION": "paint513pty", "TERM": "xterm-256color",
       "SHELL": "/bin/sh", "PS1": "PAINTPROMPT$ "}
FAIL = []
def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok: FAIL.append(name)

master, slave = pty.openpty()
def winsz(fd, cols, rows=30):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
winsz(slave, 100)
proc = subprocess.Popen(
    [BIN, "--hc-path", HC, "--mod", str(REPO / "mods/paint-clock/mod.js")],
    stdin=slave, stdout=slave, stderr=slave, env=ENV, cwd=str(REPO),
    start_new_session=True)
os.close(slave)
buf = b""
def drain(seconds):
    global buf
    end = time.time() + seconds
    while time.time() < end:
        r, _, _ = select.select([master], [], [], 0.2)
        if r:
            try: data = os.read(master, 65536)
            except OSError: break
            if not data: break
            buf += data
    return buf.decode("utf-8", "replace")

try:
    text = drain(8)
    check("paint clock docked", "paint clock" in text)
    check("braille face fallback", any("\u2801" <= c <= "\u28ff" for c in text))
    check("no kitty placeholders in plain PTY", "\U00010eeee" not in text)
    check("digital time", re.search(r"\d{2}:\d{2}:\d{2}", text) is not None)
    check("backend label", "kitty/braille auto" in text)
    # Typing reaches the pane (plain typing never stolen).
    os.write(master, b"echo paint513-typing-ok\n")
    text = drain(3)
    check("typing reaches pane", "paint513-typing-ok" in text)
    for cols in (60, 80, 100):
        winsz(master, cols)
        os.kill(proc.pid, 28)  # SIGWINCH
        text = drain(2)
        check(f"resize {cols} cols alive", proc.poll() is None)
    check("still braille after resizes",
          any("\u2801" <= c <= "\u28ff" for c in text))
    os.write(master, b"\x02q")  # prefix+q quit
    drain(3)
    check("quit exits", proc.wait(timeout=5) == 0)
finally:
    if proc.poll() is None:
        proc.kill()
    subprocess.run([HC, "server", "stop"], env=ENV, capture_output=True)
print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
