#!/usr/bin/env python3
"""Tiny test client for the headless protocol (refs #617/#626/#673).

Stdlib only. Connects to a `herdr-rtui --headless` Unix socket,
sends hello + snapshot, prints both replies as JSON, and can
then wait for a pushed event (snapshot.invalidated / notify /
handover.changed).

Usage:
  scripts/headless-test-client.py [--socket PATH] [--wait SECONDS]
                                  [--send '{"id":9,"type":"focus","pane":"t1"}']

--send takes any one raw request line, e.g. a command:
  '{"id":9,"type":"ask","text":"why?"}'
  '{"id":9,"type":"send","pane":"t1","kind":"text","text":"ls"}'
  '{"id":9,"type":"handover","action":"request","pane":"t1"}'
  '{"id":9,"type":"space","action":"switch","space":"local/dir:/x"}'
  '{"id":9,"type":"open-terminal","cwd":"/x"}'
  '{"id":9,"type":"mod","action":"open","mod":"example-badge"}'
  '{"id":9,"type":"mod","action":"panel","mod":"example-panel"}'
  '{"id":9,"type":"mod","action":"panel-action","mod":"example-panel","button":"panel_increment"}'
  '{"id":9,"type":"mod","action":"panel-input","mod":"example-panel","input":"input-1","value":"Shawn"}'
An unknown verb must come back as an error reply.

Default socket: $XDG_RUNTIME_DIR/herdr-rtui/<session>.sock, else
${XDG_STATE_HOME:-~/.local/state}/herdr-rtui/<session>.sock, with
session from $HC_SESSION or "default" — same default as the server.
--send sends one extra raw JSON line after snapshot and prints the
reply (command ok/error; events pushed before the reply are
printed as event lines and skipped).
Exit 0 on hello+snapshot replies, 1 on any failure/timeout.
"""
import argparse
import json
import os
import socket
import sys


def default_socket():
    session = os.environ.get("HC_SESSION", "").strip() or "default"
    runtime = os.environ.get("XDG_RUNTIME_DIR", "")
    if runtime:
        return os.path.join(runtime, "herdr-rtui", session + ".sock")
    state = os.environ.get("XDG_STATE_HOME", "") or os.path.join(
        os.path.expanduser("~"), ".local", "state")
    return os.path.join(state, "herdr-rtui", session + ".sock")


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--socket", default=default_socket())
    ap.add_argument("--wait", type=float, default=0,
                    help="seconds to wait for a pushed event after snapshot")
    ap.add_argument("--send", default=None,
                    help="extra raw JSON line to send after snapshot")
    args = ap.parse_args()

    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.settimeout(10)
    try:
        sock.connect(args.socket)
    except OSError as e:
        print(f"FAIL: connect {args.socket}: {e}", file=sys.stderr)
        return 1
    f = sock.makefile("rwb", buffering=0)

    def request(obj):
        f.write((json.dumps(obj) + "\n").encode())
        while True:
            line = f.readline()
            if not line:
                raise IOError("server closed the connection")
            msg = json.loads(line)
            if msg.get("type") == "event":
                print("event:", json.dumps(msg, ensure_ascii=False))
                continue
            return msg

    try:
        hello = request({"id": 1, "type": "hello", "version": 1,
                         "frontend": "headless-test-client",
                         "capabilities": ["snapshot", "events", "notify",
                                          "focus", "ask", "send",
                                          "handover", "space",
                                          "open-terminal", "mods", "panel"]})
        print("hello:", json.dumps(hello, ensure_ascii=False))
        if hello.get("type") != "hello":
            print("FAIL: hello reply is not a hello", file=sys.stderr)
            return 1
        snap = request({"id": 2, "type": "snapshot"})
        print("snapshot:", json.dumps(snap, ensure_ascii=False))
        if snap.get("type") != "snapshot":
            print("FAIL: snapshot reply is not a snapshot", file=sys.stderr)
            return 1
        if args.send:
            reply = request(json.loads(args.send))
            print("send-reply:", json.dumps(reply, ensure_ascii=False))
        if args.wait > 0:
            sock.settimeout(args.wait)
            try:
                line = f.readline()
            except (TimeoutError, socket.timeout):
                print(f"FAIL: no event within {args.wait}s", file=sys.stderr)
                return 1
            if not line:
                print("FAIL: server closed while waiting", file=sys.stderr)
                return 1
            print("event:", line.decode(errors="replace").strip())
    except (OSError, ValueError) as e:
        print(f"FAIL: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
