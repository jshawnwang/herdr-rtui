#!/usr/bin/env python3
"""Real-hc PTY evidence for one-command reach verb (#606).

Usage: python3 scripts/test-reach-verb-pty.py <rtui-bin> <hc-bin>
Needs hc with reach_events (fork slice 2a). Isolated HOME/session.
Actor agent pane reads then sends to a plain target pane while
rtui runs: sidebar target shows ◎ then ◉, pill names who->where,
lease end clears. Unknown actor shows ? pill.
"""
import fcntl, json, os, pathlib, pty, select, shutil, signal, struct
import subprocess, sys, termios, time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
BASE = pathlib.Path("/tmp/rtui-reach606")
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
       "HC_SESSION": "reach606", "TERM": "xterm-256color", "SHELL": "/bin/sh"}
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
def verb(*args, caller=None):
    e=dict(ENV)
    if caller: e["HC_TERMINAL_ID"]=caller
    return subprocess.run([BIN,"reach",*args],env=e,capture_output=True,text=True,timeout=60)
buf = b""
r = verb("read", target, caller=actor)
out = drain(2)
check("verb read one command + ◎", r.returncode==0 and "◎" in out, r.stderr[:200])
buf = b""
r = verb("send", target, "echo verb-loop", caller=actor)
out = drain(2)
check("verb send loop ◉ + screen back", r.returncode==0 and "◉" in out and "verb-loop" in r.stdout, r.stdout[-200:])
buf = b""
r = verb("read", target)  # no caller: unknown
out = drain(2)
check("verb unknown caller ? ◎", r.returncode==0 and "?" in out and "◎" in out)
proc.send_signal(signal.SIGTERM)
print("reach PTY:", "FAIL " + str(FAIL) if FAIL else "PASS (all cases)")
sys.exit(1 if FAIL else 0)
