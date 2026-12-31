#!/usr/bin/env python3
"""DeskDive applet helper (refs #796, slice 1 observe-only).

Owns the DeskDive MCP stdio session so the JS mod never has to:
mod exec() is one-shot with stdin closed, while DeskDive serves
MCP as line-delimited JSON-RPC on stdio (`deskdive mcp`).
DeskDive stays a separate pinned process; nothing is embedded.

Slice 1 is observe-only. The only MCP tools this helper will
ever call are in ALLOWED_TOOLS; actuation tools are refused by
construction, not by a flag a caller can flip.

Ops (argv, JSON on stdout):
  discover --config <file> --exe-dir <dir>
  health   --bin <path>
  start    --bin <path> --state <file> --workspace <w> --target <t>
  stop     --state <file>
  observe  --bin <path> --state <file> [--roi x,y,w,h]
  card     --state <file> --out <file>
  daemon   (internal; spawned by start)
"""
import argparse
import hashlib
import json
import os
import select
import shutil
import signal
import subprocess
import sys
import time

ALLOWED_TOOLS = {"desktop_observe", "session_status", "session_stop"}

# Colour-wins priority: a worse state always beats a calmer one,
# so the dot never shows green over blocked/error.
PRIORITY = ["error", "blocked", "handover", "acting", "watching", "idle"]
DOTS = {
    "idle": ("○", "dim"),
    "watching": ("●", "green"),
    "acting": ("●", "green"),
    "blocked": ("!", "amber"),
    "handover": ("⇅", "amber"),
    "error": ("×", "red"),
    "unavailable": ("!", "amber"),
}


def map_state(raw):
    """Map a session_status payload to the applet state.

    Defensive: DeskDive's exact field names may grow; unknown
    shapes read as idle only when nothing worse is named, and
    any error/blocked/handover signal wins over acting/watching.
    """
    text = json.dumps(raw, default=str).lower() if raw is not None else ""
    found = []
    if any(k in text for k in ('"error"', "failed", "failure", "crashed")):
        found.append("error")
    if any(k in text for k in ("blocked", "needs_input", "needs-input",
                               "waiting_for_user", "paused")):
        found.append("blocked")
    if any(k in text for k in ("handover", "human_control", "taken_over",
                               "user_control")):
        found.append("handover")
    if any(k in text for k in ("acting", '"act"', "running_action")):
        found.append("acting")
    if any(k in text for k in ("watching", "observing", "monitoring")):
        found.append("watching")
    state = next((s for s in PRIORITY if s in found), "idle")
    step = ""
    if isinstance(raw, dict):
        for key in ("step", "current_step", "action", "label"):
            if isinstance(raw.get(key), str) and raw[key]:
                step = raw[key][:60]
                break
    dot, colour = DOTS[state]
    label = state + (": " + step if state == "acting" and step else "")
    return {"state": state, "dot": dot, "colour": colour,
            "label": label, "step": step}


def discover(config_path, exe_dir):
    """config -> PATH -> beside rtui. Named result either way."""
    tried = []
    cfg = {}
    if config_path and os.path.isfile(config_path):
        try:
            with open(config_path, encoding="utf-8") as f:
                cfg = json.load(f)
        except (OSError, ValueError) as e:
            return {"found": False, "state": "error",
                    "error": "deskdive config unreadable: %s" % e,
                    "tried": [config_path], "config": {}}
    pinned = cfg.get("deskdive") if isinstance(cfg, dict) else None
    if pinned:
        tried.append("config: " + str(pinned))
        if os.path.isfile(pinned) and os.access(pinned, os.X_OK):
            return {"found": True, "path": pinned, "source": "config",
                    "tried": tried, "config": cfg}
        return {"found": False, "state": "unavailable",
                "error": "configured deskdive not executable: %s" % pinned,
                "next": "fix \"deskdive\" in the applet config or remove it",
                "tried": tried, "config": cfg}
    tried.append("PATH: deskdive")
    on_path = shutil.which("deskdive")
    if on_path:
        return {"found": True, "path": on_path, "source": "PATH",
                "tried": tried, "config": cfg}
    if exe_dir:
        for name in ("deskdive", "deskdive.exe"):
            cand = os.path.join(exe_dir, name)
            tried.append("beside rtui: " + cand)
            if os.path.isfile(cand) and os.access(cand, os.X_OK):
                return {"found": True, "path": cand,
                        "source": "beside-rtui", "tried": tried,
                        "config": cfg}
    return {"found": False, "state": "unavailable",
            "error": "deskdive binary not found",
            "next": "install DeskDive, put it on PATH, place it beside "
                    "herdr-rtui, or set \"deskdive\" in the applet config",
            "tried": tried, "config": cfg}


class Mcp:
    """One stdio MCP session to a separate DeskDive process."""

    def __init__(self, binary, timeout=15):
        self.timeout = timeout
        self.proc = subprocess.Popen(
            [binary, "mcp"], stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            text=True, bufsize=1)
        self.next_id = 0
        self.call_raw("initialize", {
            "protocolVersion": "2024-11-05", "capabilities": {},
            "clientInfo": {"name": "herdr-rtui-deskdive-applet",
                           "version": "1"}})
        self.notify("notifications/initialized", {})

    def _send(self, obj):
        self.proc.stdin.write(json.dumps(obj) + "\n")
        self.proc.stdin.flush()

    def notify(self, method, params):
        self._send({"jsonrpc": "2.0", "method": method, "params": params})

    def call_raw(self, method, params):
        self.next_id += 1
        rid = self.next_id
        self._send({"jsonrpc": "2.0", "id": rid, "method": method,
                    "params": params})
        deadline = time.time() + self.timeout
        while time.time() < deadline:
            ready, _, _ = select.select(
                [self.proc.stdout], [], [],
                max(0.0, deadline - time.time()))
            if not ready:
                break
            line = self.proc.stdout.readline()
            if not line:
                break
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            if msg.get("id") != rid:
                continue
            if "error" in msg:
                raise RuntimeError("MCP %s: %s" % (method, msg["error"]))
            return msg.get("result") or {}
        raise RuntimeError("MCP %s: no reply within %ss"
                           % (method, self.timeout))

    def tool(self, name, arguments):
        if name not in ALLOWED_TOOLS:
            raise RuntimeError(
                "observe-only slice: tool %r refused" % name)
        return self.call_raw("tools/call",
                             {"name": name, "arguments": arguments})

    def close(self):
        try:
            if self.proc.poll() is None:
                self.proc.stdin.close()
                self.proc.wait(timeout=3)
        except Exception:
            try:
                self.proc.kill()
            except Exception:
                pass


def content_text(result):
    parts = []
    for item in (result or {}).get("content") or []:
        if isinstance(item, dict) and item.get("type") == "text":
            parts.append(item.get("text") or "")
    return "\n".join(parts)


def content_image_bytes(result):
    total = 0
    for item in (result or {}).get("content") or []:
        if isinstance(item, dict) and item.get("type") == "image":
            total += len(item.get("data") or "") * 3 // 4
    return total


def parse_maybe_json(text):
    try:
        return json.loads(text)
    except (ValueError, TypeError):
        return {"text": text}


def observe(binary, state, roi=None):
    """Semantic-first observe.

    First call asks for semantics only (include_image=false)
    with since_observation_id so an unchanged view transfers
    no image. Only when the semantic hash changed do we ask
    for the ROI crop image.
    """
    mcp = Mcp(binary)
    try:
        args = {"include_image": False}
        prev_id = (state.get("last_observe") or {}).get("observation_id")
        if isinstance(prev_id, int):
            args["since_observation_id"] = prev_id
        if roi:
            args["roi"] = roi
        result = mcp.tool("desktop_observe", args)
        semantic = parse_maybe_json(content_text(result))
        digest = hashlib.sha256(
            json.dumps(semantic, sort_keys=True, default=str)
            .encode()).hexdigest()[:16]
        prev = state.get("last_observe") or {}
        unchanged = digest == prev.get("semantic_hash")
        obs_id = None
        if isinstance(semantic, dict):
            for key in ("observation_id", "observationId", "id"):
                if isinstance(semantic.get(key), int):
                    obs_id = semantic[key]
                    break
        out = {
            "at": int(time.time()),
            "observation_id": obs_id,
            "semantic_hash": digest,
            "unchanged": unchanged,
            "image_bytes": 0,
            "summary": summarize_semantic(semantic),
        }
        if not unchanged:
            img_args = {"include_image": True}
            if roi:
                img_args["roi"] = roi
            if isinstance(obs_id, int):
                img_args["since_observation_id"] = obs_id
            img = mcp.tool("desktop_observe", img_args)
            out["image_bytes"] = content_image_bytes(img)
        return out
    finally:
        mcp.close()


def summarize_semantic(semantic):
    if isinstance(semantic, dict):
        for key in ("summary", "title", "window", "target", "text"):
            val = semantic.get(key)
            if isinstance(val, str) and val:
                return val[:120]
        keys = [k for k in semantic.keys()][:6]
        return "semantic: " + ", ".join(keys) if keys else "semantic: empty"
    return str(semantic)[:120]


def read_state(path):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return {}


def write_state(path, state):
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(state, f, indent=1, sort_keys=True)
    os.replace(tmp, path)


def health(binary):
    out = {"bin": binary}
    for label, argv in (("version", [binary, "--version"]),
                        ("doctor", [binary, "doctor", "--json"])):
        try:
            run = subprocess.run(argv, capture_output=True, text=True,
                                 timeout=20)
            out[label] = (run.stdout or run.stderr or "").strip()[:400]
            out[label + "_code"] = run.returncode
        except (OSError, subprocess.TimeoutExpired) as e:
            out[label] = ""
            out[label + "_code"] = -1
            out[label + "_error"] = str(e)
    out["ok"] = out.get("version_code") == 0
    return out


def daemon(binary, state_path, workspace, target):
    state = read_state(state_path)
    state.update({"pid": os.getpid(), "bin": binary,
                  "workspace": workspace, "target": target,
                  "started_at": int(time.time())})
    write_state(state_path, state)
    stopping = {"flag": False}

    def on_term(_sig, _frm):
        stopping["flag"] = True

    signal.signal(signal.SIGTERM, on_term)
    signal.signal(signal.SIGINT, on_term)
    try:
        mcp = Mcp(binary)
    except Exception as e:  # named error state, never silent
        state.update(map_state({"error": str(e)}))
        state["error"] = "deskdive mcp start failed: %s" % e
        write_state(state_path, state)
        return 1
    try:
        while not stopping["flag"]:
            try:
                result = mcp.tool("session_status", {})
                raw = parse_maybe_json(content_text(result))
                state.update(map_state(raw))
                state.pop("error", None)
            except Exception as e:
                state.update(map_state({"error": str(e)}))
                state["error"] = str(e)
            state["updated_at"] = int(time.time())
            write_state(state_path, state)
            for _ in range(50):
                if stopping["flag"]:
                    break
                time.sleep(0.1)
        try:
            mcp.tool("session_stop", {})
        except Exception:
            pass
    finally:
        mcp.close()
        state.update(map_state({}))
        state["stopped_at"] = int(time.time())
        state.pop("pid", None)
        write_state(state_path, state)
    return 0


def card_for(state):
    st = state.get("state") or "idle"
    status = {"blocked": "needs-you", "error": "error",
              "watching": "working", "acting": "working"}.get(st, "info")
    dot, _colour = DOTS.get(st, DOTS["idle"])
    body = ["%s %s" % (dot, state.get("label") or st)]
    if state.get("workspace"):
        body.append("workspace: %s" % state["workspace"])
    if state.get("target"):
        body.append("target: %s" % state["target"])
    last = state.get("last_observe") or {}
    if last:
        body.append("last observe: %s (%s, image %s B)" % (
            last.get("summary") or "-",
            "unchanged, no image" if last.get("unchanged") else "changed",
            last.get("image_bytes") or 0))
    if state.get("error"):
        body.append("error: %s" % state["error"])
    return {"id": "deskdive", "title": "DeskDive",
            "status": status, "body": "\n".join(body)[:2000],
            "actions": ["ack"]}


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("op", choices=["discover", "health", "start", "stop",
                                   "observe", "card", "daemon"])
    ap.add_argument("--config", default="")
    ap.add_argument("--exe-dir", default="")
    ap.add_argument("--bin", default="")
    ap.add_argument("--state", default="")
    ap.add_argument("--out", default="")
    ap.add_argument("--workspace", default="")
    ap.add_argument("--target", default="")
    ap.add_argument("--roi", default="")
    a = ap.parse_args(argv)
    try:
        if a.op == "discover":
            print(json.dumps(discover(a.config, a.exe_dir)))
        elif a.op == "health":
            print(json.dumps(health(a.bin)))
        elif a.op == "daemon":
            return daemon(a.bin, a.state, a.workspace, a.target)
        elif a.op == "start":
            state = read_state(a.state)
            if state.get("pid"):
                print(json.dumps({"started": False,
                                  "note": "already running",
                                  "pid": state["pid"]}))
                return 0
            proc = subprocess.Popen(
                [sys.executable, os.path.abspath(__file__), "daemon",
                 "--bin", a.bin, "--state", a.state,
                 "--workspace", a.workspace, "--target", a.target],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                start_new_session=True)
            print(json.dumps({"started": True, "pid": proc.pid}))
        elif a.op == "stop":
            state = read_state(a.state)
            pid = state.get("pid")
            if pid:
                try:
                    os.kill(int(pid), signal.SIGTERM)
                except (OSError, ValueError):
                    pass
            print(json.dumps({"stopped": bool(pid), "pid": pid}))
        elif a.op == "observe":
            state = read_state(a.state)
            roi = None
            if a.roi:
                nums = [int(x) for x in a.roi.split(",")]
                if len(nums) == 4:
                    roi = {"x": nums[0], "y": nums[1],
                           "width": nums[2], "height": nums[3]}
            state["last_observe"] = observe(a.bin, state, roi)
            state.update(map_state({"watching": True}))
            write_state(a.state, state)
            print(json.dumps(state["last_observe"]))
        elif a.op == "card":
            card = card_for(read_state(a.state))
            if a.out:
                os.makedirs(os.path.dirname(a.out) or ".", exist_ok=True)
                with open(a.out, "w", encoding="utf-8") as f:
                    json.dump(card, f)
            print(json.dumps(card))
    except Exception as e:
        print(json.dumps({"error": str(e)}))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
