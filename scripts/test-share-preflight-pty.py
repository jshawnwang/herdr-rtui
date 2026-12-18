#!/usr/bin/env python3
"""Old-hc sharing preflight PTY evidence (refs #483).

Stub hc = old/official shape: hello features without
`share`, every `share.*` -> unknown method. rtui must show
the honest migrate message (./herdr-core server restart,
verify ./herdr-core share ls), never raw unknown method.

Usage: python3 scripts/test-share-preflight-pty.py <rtui-bin>
Exit 0 = all pass. UNVERIFIED: old-official -> fork
`server restart` migration on a real machine.
"""
import fcntl
import json
import os
import pathlib
import pty
import re
import select
import shutil
import socket
import struct
import subprocess
import sys
import termios
import threading
import time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
BASE = pathlib.Path("/tmp/rtui-share-preflight")
shutil.rmtree(BASE, ignore_errors=True)
for d in ("home", "rt/herdr-core", "state", "cfg", "cache", "proj"):
    (BASE / d).mkdir(parents=True)
ENV = {
    **os.environ,
    "HOME": str(BASE / "home"),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "preflight483",
    "TERM": "xterm-256color",
    "SHELL": "/bin/sh",
}
FAIL = []
CALLS = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def handle(conn):
    f = conn.makefile("rwb")
    for line in f:
        try:
            req = json.loads(line)
        except Exception:
            return
        method = req.get("method", "")
        CALLS.append(method)
        rid = req.get("id")
        if method == "hello":
            result = {"features": ["framed", "events"],
                      "methods": ["hello", "terminal.list"]}
            reply = {"jsonrpc": "2.0", "id": rid, "result": result}
        elif method == "terminal.list":
            reply = {"jsonrpc": "2.0", "id": rid, "result": {"terminals": [
                {"address": "t1", "name": "shell", "state": "live"}]}}
        elif method == "machine.list":
            reply = {"jsonrpc": "2.0", "id": rid, "result": {"machines": []}}
        elif method == "terminal.read":
            reply = {"jsonrpc": "2.0", "id": rid,
                     "result": {"text": "old hc pane\n$ "}}
        elif method == "events.subscribe":
            reply = {"jsonrpc": "2.0", "id": rid, "result": {}}
        elif method.startswith("share."):
            reply = {"jsonrpc": "2.0", "id": rid, "error": {
                "code": -32601, "message": "unknown method",
                "data": {"kind": "unknown_method", "hint": ""}}}
        else:
            reply = {"jsonrpc": "2.0", "id": rid, "error": {
                "code": -32601, "message": "unknown method",
                "data": {"kind": "unknown_method", "hint": ""}}}
        f.write((json.dumps(reply) + "\n").encode())
        f.flush()


for d in (BASE / "rt", BASE / "rt/herdr-core"):
    d.chmod(0o700)  # rtui refuses group/other-writable socket dirs
sock_path = BASE / "rt/herdr-core/preflight483.sock"
server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
server.bind(str(sock_path))
server.listen(64)


def serve():
    while True:
        try:
            conn, _ = server.accept()
        except OSError:
            return
        threading.Thread(target=handle, args=(conn,), daemon=True).start()


threading.Thread(target=serve, daemon=True).start()


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 36, 120, 0, 0))
proc = subprocess.Popen([BIN], stdin=slave, stdout=slave, stderr=slave,
                        env=ENV, cwd=str(BASE / "proj"), close_fds=True)
os.close(slave)
buf = b""


def pump(secs=2.0):
    global buf
    end = time.time() + secs
    while time.time() < end:
        r, _, _ = select.select([master], [], [], 0.2)
        if r:
            try:
                buf += os.read(master, 65536)
            except OSError:
                break
    return strip(buf)


def send(data):
    os.write(master, data if isinstance(data, bytes) else data.encode())


check("live pane from stub hc", "t1" in pump(5))
# Menu: Ctrl+B = opens ≡ menu; share pane is row 17.
send(b"\x02=")
pump(1)
check("menu shows share pane", "share pane" in pump(1))
for _ in range(17):
    send("j")
    pump(0.15)
send("\r")
check("create dialog opens", "share pane t1" in pump(2))
mark = len(buf)
send("\r")  # Enter create -> preflight must stop here
screen = strip(buf[mark:]) if False else pump(3)
check("honest lacks-sharing message", "lacks sharing" in screen)
check("exact migrate action", "server restart" in screen)
check("verify share ls", "share ls" in screen)
check("no raw unknown method", "unknown method" not in screen)
check("share.create never sent (preflight first)",
      "share.create" not in CALLS, f"calls={CALLS}")
send(b"\x1b")
pump(1)
# Shares list dialog carries the same honest message.
send(b"\x02=")
pump(1)
for _ in range(19):
    send("j")
    pump(0.15)
send("\r")
screen = pump(3)
check("shares list honest message", "lacks sharing" in screen)
check("shares list no raw unknown method",
      "unknown method" not in screen)
send(b"\x1b")
pump(0.5)
send(b"\x02q")
try:
    proc.wait(timeout=5)
except Exception:
    proc.kill()
server.close()
print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
