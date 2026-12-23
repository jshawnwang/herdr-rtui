#!/usr/bin/env python3
"""Real-hc PTY evidence for reach indicator (#592 slice 2b).

Usage: python3 scripts/test-reach-pty.py <rtui-bin> <hc-bin>
Needs hc with reach_events (fork slice 2a). Isolated HOME/session.
Actor agent pane reads then sends to a plain target pane while
rtui runs: sidebar target shows ◎ then ◉, pill names who->where,
lease end clears. Unknown actor shows ? pill.
"""
import fcntl, json, os, pathlib, pty, select, shutil, signal, struct
import subprocess, sys, termios, time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
BASE = pathlib.Path("/tmp/rtui-reach592")
shutil.rmtree(BASE, ignore_errors=True)
for d in ("home", "work", "bin", "rt", "state", "cfg", "cache"):
    (BASE / d).mkdir(parents=True)
(BASE / "bin/claude").write_text(
    "#!/bin/sh\necho claude-ready\nwhile IFS= read -r l; do echo GOT-$l; done\n")
(BASE / "bin/claude").chmod(0o755)
(BASE / "bin/wrap.sh").write_text(f"#!/bin/sh\necho wrapper\n{BASE}/bin/claude\n")
ENV = {**os.environ, "HOME": str(BASE/"home"),
       "XDG_RUNTIME_DIR": str(BASE/"rt"), "XDG_STATE_HOME": str(BASE/"state"),
       "XDG_CONFIG_HOME": str(BASE/"cfg"), "XDG_CACHE_HOME": str(BASE/"cache"),
       "HC_SESSION": "reach592", "TERM": "xterm-256color", "SHELL": "/bin/sh"}
FAIL = []
def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok: FAIL.append(name)
def hc(*args, extra=None):
    e = dict(ENV); e.update(extra or {})
    return subprocess.run([HC, *args], env=e, capture_output=True, text=True)

r = hc("run", "--bg", "--name", "actorpane", "--cwd", str(BASE/"work"),
       "/bin/sh", str(BASE/"bin/wrap.sh"))
actor = json.loads(r.stdout)["address"]
r = hc("run", "--bg", "--name", "targetpane", "--cwd", str(BASE/"work"), "/bin/sh")
target = json.loads(r.stdout)["address"]
time.sleep(1)

master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
proc = subprocess.Popen([BIN], env=ENV, stdin=slave, stdout=slave,
                        stderr=slave, close_fds=True)
os.close(slave)
buf = b""
def drain(secs):
    global buf
    end = time.time() + secs
    while time.time() < end:
        rl, _, _ = select.select([master], [], [], 0.2)
        if rl:
            try: buf += os.read(master, 65536)
            except OSError: break
    return buf.decode(errors="replace")

drain(3)
check("actor + target rows render", "actorpane" in buf.decode(errors="replace"))
buf = b""
hc("read", target, extra={"HC_TERMINAL_ID": actor})
out = drain(2)
check("◎ reading on target + pill", "◎" in out and "reading" in out)
buf = b""
hc("send", target, "echo reach-write", extra={"HC_TERMINAL_ID": actor})
out = drain(2)
check("◉ co-working upgrade", "◉" in out and "co-working" in out)
buf = b""
out = drain(4)
check("lease end clears (done toast)", "done" in out, out[-400:].replace(chr(27),"ESC"))
buf = b""
hc("read", target)  # no caller env: unknown actor
out = drain(2)
check("unknown actor ? ◎", "?" in out and "◎" in out)
proc.send_signal(signal.SIGTERM)
print("reach PTY:", "FAIL " + str(FAIL) if FAIL else "PASS (all cases)")
sys.exit(1 if FAIL else 0)
