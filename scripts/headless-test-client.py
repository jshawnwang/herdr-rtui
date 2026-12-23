#!/usr/bin/env python3
"""Tiny test client for the read-only headless protocol (refs #617).

Stdlib only. Connects to a `herdr-rtui --headless` Unix socket,
sends hello + snapshot, prints both replies as JSON, and can
then wait for a pushed event (snapshot.invalidated / notify).

Usage:
  scripts/headless-test-client.py [--socket PATH] [--wait SECONDS]
                                  [--send '{"id":9,"type":"send"}']

Default socket: $XDG_RUNTIME_DIR/herdr-rtui/<session>.sock, else
${XDG_STATE_HOME:-~/.local/state}/herdr-rtui/<session>.sock, with
session from $HC_SESSION or "default" — same default as the server.
--send sends one extra raw JSON line after snapshot and prints the
reply (e.g. an unknown verb, which must come back as an error).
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
        line = f.readline()
        if not line:
            raise IOError("server closed the connection")
        return json.loads(line)

    try:
        hello = request({"id": 1, "type": "hello", "version": 1,
                         "frontend": "headless-test-client",
                         "capabilities": ["snapshot", "events", "notify"]})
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
            f.write((args.send + "\n").encode())
            line = f.readline()
            print("send-reply:", line.decode(errors="replace").strip())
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
