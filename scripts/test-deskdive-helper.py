#!/usr/bin/env python3
"""Unit tests for mods/deskdive/helper.py (refs #796).

Covers discovery order (config -> PATH -> beside rtui),
colour-wins status mapping, semantic-first observe
(unchanged ROI = no image), and the no-actuation guard,
against a fake DeskDive MCP binary written to a temp dir.
"""
import importlib.util
import json
import os
import stat
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
spec = importlib.util.spec_from_file_location(
    "deskdive_helper", os.path.join(ROOT, "mods/deskdive/helper.py"))
helper = importlib.util.module_from_spec(spec)
spec.loader.exec_module(helper)

FAKE = '''#!/usr/bin/env python3
import json, sys
if sys.argv[1:] == ["--version"]:
    print("deskdive 0.0.0-fake"); raise SystemExit(0)
if sys.argv[1:] == ["doctor", "--json"]:
    print(json.dumps({"ok": True})); raise SystemExit(0)
calls = []
for line in sys.stdin:
    msg = json.loads(line)
    if "id" not in msg:
        continue
    method = msg.get("method")
    if method == "initialize":
        result = {"protocolVersion": "2024-11-05"}
    elif method == "tools/call":
        name = msg["params"]["name"]
        args = msg["params"].get("arguments") or {}
        calls.append(name)
        if name == "desktop_observe" and args.get("include_image"):
            result = {"content": [{"type": "image",
                                   "data": "aGVsbG8="}]}
        elif name == "desktop_observe":
            result = {"content": [{"type": "text", "text": json.dumps(
                {"observation_id": 7, "summary": "fake desktop",
                 "window": "FakeApp"})}]}
        elif name == "session_status":
            result = {"content": [{"type": "text", "text": json.dumps(
                {"state": "watching"})}]}
        else:
            result = {"content": [{"type": "text", "text": "{}"}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"],
                      "result": result}), flush=True)
'''


def make_exe(path, body=FAKE):
    with open(path, "w", encoding="utf-8") as f:
        f.write(body)
    os.chmod(path, os.stat(path).st_mode | stat.S_IEXEC)
    return path


def main():
    checks = []

    def check(name, cond):
        checks.append((name, bool(cond)))
        print(("PASS " if cond else "FAIL ") + name)

    with tempfile.TemporaryDirectory() as td:
        cfg_bin = make_exe(os.path.join(td, "cfg-deskdive"))
        exe_dir = os.path.join(td, "rtui")
        os.makedirs(exe_dir)
        beside = make_exe(os.path.join(exe_dir, "deskdive"))
        config = os.path.join(td, "config.json")
        with open(config, "w", encoding="utf-8") as f:
            json.dump({"deskdive": cfg_bin, "workspace": "4"}, f)

        d = helper.discover(config, exe_dir)
        check("discovery config wins", d["found"]
              and d["path"] == cfg_bin and d["source"] == "config")

        empty_cfg = os.path.join(td, "empty.json")
        with open(empty_cfg, "w", encoding="utf-8") as f:
            json.dump({}, f)
        old_path = os.environ.get("PATH", "")
        os.environ["PATH"] = td  # no deskdive here yet
        try:
            d = helper.discover(empty_cfg, exe_dir)
            check("discovery beside-rtui after PATH miss",
                  d["found"] and d["path"] == beside
                  and d["source"] == "beside-rtui")
            path_bin = make_exe(os.path.join(td, "deskdive"))
            d = helper.discover(empty_cfg, exe_dir)
            check("discovery PATH beats beside-rtui",
                  d["found"] and d["path"] == path_bin
                  and d["source"] == "PATH")
            os.remove(path_bin)
            d = helper.discover(empty_cfg, os.path.join(td, "nope"))
            check("absent binary named unavailable + next",
                  not d["found"] and d["state"] == "unavailable"
                  and "not found" in d["error"] and d["next"])
        finally:
            os.environ["PATH"] = old_path

        with open(config, "w", encoding="utf-8") as f:
            json.dump({"deskdive": os.path.join(td, "missing")}, f)
        d = helper.discover(config, exe_dir)
        check("configured-but-missing named, no silent fallback",
              not d["found"] and "not executable" in d["error"])

        # Colour-wins mapping.
        check("idle dim", helper.map_state({})["state"] == "idle"
              and helper.map_state({})["colour"] == "dim")
        check("watching green",
              helper.map_state({"state": "watching"})["colour"]
              == "green")
        check("blocked beats acting",
              helper.map_state({"acting": True, "blocked": True})
              ["state"] == "blocked")
        check("error beats blocked",
              helper.map_state({"blocked": True, "error": "x"})
              ["state"] == "error")
        check("handover amber",
              helper.map_state({"handover": True})["colour"]
              == "amber")
        acting = helper.map_state(
            {"state": "acting", "step": "open dialog"})
        check("acting shows step",
              acting["label"] == "acting: open dialog")

        # Semantic-first observe against the fake MCP binary.
        first = helper.observe(beside, {})
        check("first observe changed, crop fetched",
              not first["unchanged"] and first["image_bytes"] > 0)
        second = helper.observe(
            beside, {"last_observe": first})
        check("unchanged ROI = no image",
              second["unchanged"] and second["image_bytes"] == 0)

        # No-actuation guard.
        mcp = helper.Mcp(beside)
        try:
            try:
                mcp.tool("desktop_act", {})
                check("desktop_act refused", False)
            except RuntimeError as e:
                check("desktop_act refused",
                      "observe-only" in str(e))
            try:
                mcp.tool("overlay_annotate", {"shapes": []})
                check("overlay_annotate refused", False)
            except RuntimeError:
                check("overlay_annotate refused", True)
        finally:
            mcp.close()

        card = helper.card_for(
            {"state": "blocked", "label": "blocked",
             "workspace": "4", "last_observe": second})
        check("dashboard card needs-you + unchanged note",
              card["status"] == "needs-you"
              and "no image" in card["body"])

    failed = [n for n, ok in checks if not ok]
    print("%d/%d PASS" % (len(checks) - len(failed), len(checks)))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
