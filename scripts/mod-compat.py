#!/usr/bin/env python3
"""Mod compat inventory: upstream .d.ts surface vs rtui bindings.

Subcommands:
  update --upstream <herdr-app checkout>   refresh compat/upstream.json
                                            (pinned commit, exports,
                                            members, shipped-mod usage)
  generate                                  write docs/mod-compat.md +
                                            docs/mod-compat.zh-TW.md +
                                            crates/herdr-rtui/src/
                                            verdict_tables.rs (static
                                            verdict registry, refs #772)
  check                                     CI gate: every upstream
                                            export/member classified,
                                            docs fresh, loader bindings
                                            match classification claims,
                                            baseline pin fresh (refs #692)
  baseline                                  write compat/baseline.json
                                            (measured pin + hashes)
  (check also gates compat/vocabulary.json, refs #692 slice 2:
   every produced UiNode kind + emitted wire row kind registered
   with surface classes/fallback, caps match headless.rs)
  trace --bin <herdr-rtui> [--check]        headless panel-open
                                            trace of shipped corpus
                                            + verdict (refs #692
                                            slice 3); --check gates
                                            dynamic drift
  golden --upstream <checkout> --bin <herdr-rtui> [--hc <herdr-core>]
                                            run shipped upstream mods
                                            unmodified (check/snapshot,
                                            real hc when --hc given),
                                            write compat/golden.json

Classification lives in compat/classification.json (hand-reviewed):
  exports: {"<module>.<name>": {"class": ..., "note": ...}}
  methods: {"<name>": "<class>"}   (fluent/interface member names)
Classes: same / approximated / unsupported / untested.
A new upstream export or method with no classification fails `check`.
Only names/kinds are snapshotted from upstream (Apache-2.0); no
upstream source is vendored.
"""
import argparse, collections, hashlib, json, os, re, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
COMPAT = os.path.join(ROOT, "compat")
UPSTREAM_JSON = os.path.join(COMPAT, "upstream.json")
CLASS_JSON = os.path.join(COMPAT, "classification.json")
GOLDEN_JSON = os.path.join(COMPAT, "golden.json")
BASELINE_JSON = os.path.join(COMPAT, "baseline.json")
VOCAB_JSON = os.path.join(COMPAT, "vocabulary.json")
VOCAB_CLASSES = ("full", "approximated", "unsupported", "untested")
CLASSES = ("same", "approximated", "unsupported", "untested")
SEVERITY = {"unsupported": 10, "untested": 3, "approximated": 1, "same": 0}
# JS builtin names whose call sites cannot be told apart from fluent
# methods by mining; excluded from priority (still classified).
BUILTIN_METHODS = {"map","filter","forEach","find","findIndex","some",
  "every","reduce","slice","splice","join","split","trim","replace",
  "replaceAll","includes","indexOf","startsWith","endsWith","toString",
  "push","pop","shift","unshift","sort","reverse","keys","values",
  "entries","then","catch","finally","test","match","get","set","has",
  "delete","add","clear","log","warn","error","stringify","parse"}

# ---------- upstream parsing ----------

def module_blocks(text):
    """Yield (module, body) for `declare module "x" { ... }`."""
    for m in re.finditer(r'declare module "([^"]+)" \{', text):
        i, depth, j = m.end(), 1, m.end()
        while depth and j < len(text):
            depth += (text[j] == "{") - (text[j] == "}")
            j += 1
        yield m.group(1), text[i:j - 1]

EXPORT_RE = re.compile(
    r"^(\s*)export (?:declare )?(?:abstract )?"
    r"(function|interface|type|class|const|enum|namespace) (\w+)", re.M)
MEMBER_RE = re.compile(r"^(\s+)(?:readonly )?(\w+)\s*[<?:(]")

def parse_dts(module, text, member_indent):
    """Exports + interface/class members (by indent, generated .d.ts
    is uniformly formatted). Returns (exports, members)."""
    exports, members, owner = [], [], None
    for line in text.splitlines():
        m = EXPORT_RE.match(line)
        if m and len(m.group(1)) < member_indent:
            kind, name = m.group(2), m.group(3)
            exports.append({"module": module, "name": name, "kind": kind})
            owner = name if kind in ("interface", "class") else None
            continue
        mm = MEMBER_RE.match(line)
        if mm and len(mm.group(1)) == member_indent and owner:
            members.append({"module": module, "owner": owner,
                            "name": mm.group(2)})
    return exports, members

def parse_upstream(checkout):
    exports, members = [], []
    herdr = open(os.path.join(checkout, "api/herdr.d.ts")).read()
    e, m = parse_dts("herdr", herdr, 2)
    exports += e; members += m
    kit = open(os.path.join(checkout, "api/gpui-kit.d.ts")).read()
    for module, body in module_blocks(kit):
        e, m = parse_dts(module, body, 4)
        exports += e; members += m
    # de-dupe (overloads / re-exports), keep first kind
    seen, ex = set(), []
    for e in exports:
        k = (e["module"], e["name"])
        if k not in seen:
            seen.add(k); ex.append(e)
    seen, me = set(), []
    for m in members:
        k = (m["module"], m["owner"], m["name"])
        if k not in seen:
            seen.add(k); me.append(m)
    return ex, me

def mine_usage(checkout):
    """Call-site counts in shipped upstream mods (defaults/mods)."""
    mods_dir = os.path.join(checkout, "defaults/mods")
    imports, methods, mod_files = collections.Counter(), collections.Counter(), {}
    for name in sorted(os.listdir(mods_dir)):
        d = os.path.join(mods_dir, name)
        if not os.path.isdir(d):
            continue
        files = [f for f in sorted(os.listdir(d)) if f.endswith(".js")]
        mod_files[name] = files
        for f in files:
            src = open(os.path.join(d, f), errors="replace").read()
            for imp in re.finditer(
                    r'import\s*\{([^}]+)\}\s*from\s*"(herdr|gpui-kit|gpui-base|gpui|gpui-shell)"', src):
                for part in imp.group(1).split(","):
                    part = part.strip().split(" as ")[0].strip()
                    if part:
                        imports[f"{imp.group(2)}.{part}"] += 1
            for call in re.finditer(r"\.(\w+)\s*\(", src):
                methods[call.group(1)] += 1
    return {"imports": dict(imports.most_common()),
            "methods": dict(methods.most_common()),
            "mods": mod_files}

def cmd_update(args):
    commit = subprocess.run(["git", "-C", args.upstream, "rev-parse", "HEAD"],
                            capture_output=True, text=True).stdout.strip()
    exports, members = parse_upstream(args.upstream)
    data = {
        "upstream": "herdrdev/herdr-app",
        "commit": commit,
        "license": "Apache-2.0 (names/kinds only; no source vendored)",
        "exports": exports,
        "members": [f"{m['module']}|{m['owner']}|{m['name']}"
                    for m in members],
        "usage": mine_usage(args.upstream),
    }
    os.makedirs(COMPAT, exist_ok=True)
    with open(UPSTREAM_JSON, "w") as f:
        json.dump(data, f, indent=1, sort_keys=False)
        f.write("\n")
    print(f"upstream {commit[:12]}: {len(exports)} exports, "
          f"{len(members)} members, {len(data['usage']['mods'])} shipped mods")

# ---------- rtui bindings ----------

def loader_bindings():
    src = open(os.path.join(
        ROOT, "crates/ratatui-shell/src/loader.rs")).read()
    def section(name):
        m = re.search(r"const %s: &str = r#*\"(.*?)\n\"#;" % name, src, re.S)
        return m.group(1) if m else ""
    herdr_mod = re.findall(r"^export const (\w+)", section("HERDR_MODULE"), re.M)
    builders = re.findall(r"^export const (\w+)", section("BUILDERS_MODULE"), re.M)
    return {"herdr_module": sorted(set(herdr_mod)),
            "builders_module": sorted(set(builders))}

# ---------- classification / docs ----------

def load_all():
    up = json.load(open(UPSTREAM_JSON))
    cls = json.load(open(CLASS_JSON))
    golden = json.load(open(GOLDEN_JSON)) if os.path.exists(GOLDEN_JSON) else None
    return up, cls, golden


# ---------- universal verdict surfaces (refs #692) ----------
# Per-surface classes derived by stated rules from the hand-reviewed
# rtui classification; universal stays untested until slice 2/3 trace
# evidence exists per export (declarative panel alone is not a verdict).
SURFACE_CLASSES = ("full", "approximated", "denied", "missing", "untested")
DENIED_RE = re.compile(r"throw|reject|denied|refus", re.I)

def surface_classes(cls_, note=""):
    if cls_ == "same":
        rtui = "full"
    elif cls_ == "approximated":
        rtui = "approximated"
    elif cls_ == "unsupported":
        rtui = "denied" if DENIED_RE.search(note or "") else "missing"
    else:
        rtui = "untested"
    universal = rtui if rtui in ("denied", "missing") else "untested"
    return {"app": "full", "rtui": rtui, "universal": universal}

def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()

def sha256_file(path):
    return sha256_bytes(open(path, "rb").read())

def canonical_sha(obj):
    return sha256_bytes(json.dumps(obj, sort_keys=True,
                                   separators=(",", ":")).encode())

def vendor_pin():
    pin = {}
    path = os.path.join(ROOT, "vendor/herdr-shell/UPSTREAM.toml")
    for line in open(path):
        m = re.match(r'(\w+) = "([^"]*)"', line.strip())
        if m:
            pin[m.group(1)] = m.group(2)
    return pin

def build_baseline(up, cls, golden):
    pin = vendor_pin()
    return {
        "_comment": "Measured baseline pin (refs #692 slice 0). "
                    "Regenerate: scripts/mod-compat.py baseline. "
                    "check fails when any pinned value drifts.",
        "upstream": {
            "repo": up["upstream"],
            "commit": up["commit"],
            "exports": len(up["exports"]),
            "members": len(up["members"]),
            "shipped_mods": sorted(up["usage"]["mods"]),
            "typings_snapshot_sha256": canonical_sha(
                {"exports": up["exports"], "members": up["members"]}),
            "corpus_index_sha256": canonical_sha(up["usage"]["mods"]),
            "usage_sha256": canonical_sha(up["usage"]),
        },
        "vendor": {
            "path": "vendor/herdr-shell",
            "repo": pin.get("repo"), "pin_rev": pin.get("pin_rev"),
            "quickjs_rev": pin.get("quickjs_rev"),
            "stdlib_rev": pin.get("stdlib_rev"),
            "upstream_toml_sha256": sha256_file(os.path.join(
                ROOT, "vendor/herdr-shell/UPSTREAM.toml")),
        },
        "files_sha256": {
            "compat/upstream.json": sha256_file(UPSTREAM_JSON),
            "compat/classification.json": sha256_file(CLASS_JSON),
            "compat/golden.json": sha256_file(GOLDEN_JSON)
                if os.path.exists(GOLDEN_JSON) else None,
        },
        "golden": {
            "binary": golden.get("binary") if golden else None,
            "upstream_commit": golden.get("upstream_commit")
                if golden else None,
            "mods": len(golden.get("mods", {})) if golden else 0,
        },
        "manifest_parser": {
            "rtui_mod_json": "unknown fields ignored: "
                "crates/herdr-rtui/src/config.rs apply_manifest reads "
                "known keys from a JSON Value; test "
                "manifest_unknown_fields_ignored_universal_metadata",
            "upstream_app_mod_json": "UNVERIFIED: upstream mod.json "
                "parser is not in this tree (only names/kinds are "
                "snapshotted); obtain by reading herdr-app source at "
                "the pinned commit or running herdr-app with an "
                "unknown-field mod.json",
            "gpui_shell_json": "unknown fields rejected: "
                "vendor/herdr-shell/src/plugin.rs PluginManifest::"
                "parse_inner (different manifest, not mod.json)",
            "design": "sidecar-safe: universal metadata must not be "
                "required inside mod.json until upstream behaviour is "
                "verified; additive fields or a sidecar file both "
                "remain possible (slice 4 decides)",
        },
        "absent": [
            "raw api/herdr.d.ts + api/gpui-kit.d.ts bytes/hash: not "
            "vendored (names/kinds snapshot only); obtain from a "
            "herdr-app checkout at the pinned commit via "
            "scripts/mod-compat.py update",
            "shipped-mod corpus source/hash: not vendored; corpus "
            "index above covers names + .js file lists only",
        ],
    }

def cmd_baseline(_args):
    up, cls, golden = load_all()
    with open(BASELINE_JSON, "w") as f:
        json.dump(build_baseline(up, cls, golden), f, indent=1)
        f.write("\n")
    print("wrote compat/baseline.json")
    return 0

def classified(up, cls):
    """Return (rows, errors). Row: item + class + note + usage."""
    errors, rows = [], []
    usage_i, usage_m = up["usage"]["imports"], up["usage"]["methods"]
    for e in up["exports"]:
        key = f"{e['module']}.{e['name']}"
        c = cls["exports"].get(key)
        if not c:
            errors.append(f"unclassified export {key} ({e['kind']})")
            continue
        if c["class"] not in CLASSES:
            errors.append(f"bad class for {key}: {c['class']}")
        rows.append({**e, "key": key, "class": c["class"],
                     "note": c.get("note", ""),
                     "scope": c.get("scope", "generic-adoptable"),
                     "surfaces": surface_classes(c["class"],
                                                 c.get("note", "")),
                     "usage": usage_i.get(key, 0)})
    known = {f"{e['module']}.{e['name']}" for e in up["exports"]}
    for key in cls["exports"]:
        if key not in known:
            errors.append(f"stale classification for removed export {key}")
    method_rows = {}
    for raw in up["members"]:
        module, owner, name = raw.split("|")
        m = {"module": module, "owner": owner, "name": name}
        c = cls["methods"].get(m["name"])
        if not c:
            errors.append(f"unclassified method {m['module']}.{m['owner']}.{m['name']}")
            continue
        r = method_rows.setdefault(m["name"], {
            "name": m["name"], "class": c, "owners": set(),
            "scope": "generic-adoptable",
            "surfaces": surface_classes(c),
            "usage": usage_m.get(m["name"], 0)})
        r["owners"].add(f"{m['module']}.{m['owner']}")
    for name in cls["methods"]:
        if name not in method_rows:
            errors.append(f"stale classification for removed method {name}")
    return rows, sorted(method_rows.values(), key=lambda r: r["name"]), errors

def counts(rows):
    c = collections.Counter(r["class"] for r in rows)
    return {k: c.get(k, 0) for k in CLASSES}

def priority(rows, methods):
    items = [(r["usage"] * SEVERITY[r["class"]], r["key"], r["class"], r["usage"])
             for r in rows if r["class"] != "same" and r["usage"]]
    items += [(r["usage"] * SEVERITY[r["class"]], f".{r['name']}()",
               r["class"], r["usage"])
              for r in methods if r["class"] != "same" and r["usage"]
              and r["name"] not in BUILTIN_METHODS]
    return sorted(items, reverse=True)

L = {
 "en": dict(title="Mod compat inventory", gen="Generated by `scripts/mod-compat.py generate` — do not hand-edit. Classification is hand-reviewed in `compat/classification.json`; a new upstream export/method without a classification fails CI (`scripts/mod-compat.py check`).",
   upstream="Upstream", exports="Exports", methods="Interface/fluent methods (by name)",
   usage="shipped-mod usage", priority="Priority gaps (usage × severity)",
   golden="Golden shipped mods (unmodified in rtui)", item="item", cls="class",
   note="note", score="score", mod="mod", check="--check", snap="--snapshot",
   real="real hc", same="same", approximated="approximated",
   unsupported="unsupported", untested="untested",
   classes="Classes: **same** = upstream shape/behaviour; **approximated** = works with documented cell/shape differences (incl. honest stubs); **unsupported** = throws/rejects/absent; **untested** = present or type-only, not yet verified against upstream.",
   golden_note="Run with `scripts/mod-compat.py golden --upstream <herdr-app checkout> --bin <herdr-rtui> [--hc <herdr-core>]`. Check/snapshot use demo data; real-hc column is a live PTY run when recorded. herdr-app GUI is UNVERIFIED unless stated."),
 "zh": dict(title="Mod 相容性清單", gen="由 `scripts/mod-compat.py generate` 產生 — 請勿手改。分類在 `compat/classification.json` 人工審核；upstream 新增 export/method 未分類會讓 CI 失敗（`scripts/mod-compat.py check`）。",
   upstream="Upstream", exports="Exports", methods="Interface/fluent methods（依名稱）",
   usage="shipped-mod 使用次數", priority="優先缺口（使用次數 × 嚴重度）",
   golden="Golden shipped mods（未修改直接在 rtui 跑）", item="項目", cls="分類",
   note="說明", score="分數", mod="mod", check="--check", snap="--snapshot",
   real="real hc", same="same（相同）", approximated="approximated（近似）",
   unsupported="unsupported（不支援）", untested="untested（未驗證）",
   classes="分類：**same** = 與 upstream 形狀/行為相同；**approximated** = 可用但有文件化的 cell/形狀差異（含誠實 stub）；**unsupported** = throw/reject/不存在；**untested** = 存在或僅型別，尚未對 upstream 驗證。",
   golden_note="以 `scripts/mod-compat.py golden --upstream <herdr-app checkout> --bin <herdr-rtui> [--hc <herdr-core>]` 執行。Check/snapshot 用 demo 資料；real-hc 欄為有記錄時的 live PTY 執行。herdr-app GUI 未註明即為 UNVERIFIED。"),
}

RUN_TABLE = {"en": '## herdr.run commands (refs #424)\n\nUpstream semantics: known-command arg validation throws synchronously; dispatch is async and failures surface as status/toast, never fake success. `commands()` lists the supported subset. `refresh` is a herdr-rtui extension.\n\n| class | commands |\n|---|---|\n| same | `layout.switch`, `app.help`, `window.close` |\n| approximated | `space.new` (spawn new space instance, labels rtui.space.id/name), `tab.new`, `tab.close`/`pane.close` (view-close, terminal keeps running), `tab.rename` (local), `tab.move`, `pane.split`, `terminal.open`, `terminal.pin` (local pin), `terminal.kill`, `space.select/next/prev`, `tab.select/next/prev`, `pane.zoom`, `pane.focus`, `pane.go`, `terminal.peek` (focus), `agent.focus/next/prev/select`, `layout.toggle/show/hide/resize` (sidebar only), `mod.open` (open-only), `overlay.close`, `app.feedback`, `app.palette` (menu), `app.theme` (preset or themes/<name>.json), `app.quit` |\n| unsupported (honest toast) | `app.settings`, `layout.select/set/clone/reset`, `space.move/close/rename`, `pane.rename/resize/swap`, `tab.settle/unsettle`, `window.minimize/maximize`, `app.welcome/whats_new/check_updates/download_update/test_notification/update_core/reset/zoom_in/zoom_out/zoom_reset/update/restart/hide/hide_others/show_all`, `terminal.keep/park/right_click/show/select_all/select/adjust_selection/clear_selection/copy/scroll/send_key/paste/paste_image/search`, `mod.clone`, `<mod>.<command>`, unknown names |\n', "zh": '## herdr.run 指令（refs #424）\n\nUpstream 語意：已知指令的參數驗證同步 throw；dispatch 非同步，失敗以 status/toast 呈現，絕不假裝成功。`commands()` 列出支援子集。`refresh` 是 herdr-rtui 擴充。\n\n| 分類 | 指令 |\n|---|---|\n| same | `layout.switch`、`app.help`、`window.close` |\n| approximated | `space.new`（spawn 新 space instance，labels rtui.space.id/name）、`tab.new`、`tab.close`/`pane.close`（只關 view，terminal 繼續跑）、`tab.rename`（local）、`tab.move`、`pane.split`、`terminal.open`、`terminal.pin`（local pin）、`terminal.kill`、`space.select/next/prev`、`tab.select/next/prev`、`pane.zoom`、`pane.focus`、`pane.go`、`terminal.peek`（focus）、`agent.focus/next/prev/select`、`layout.toggle/show/hide/resize`（僅 sidebar）、`mod.open`（只開）、`overlay.close`、`app.feedback`、`app.palette`（menu）、`app.theme`（preset 或 themes/<name>.json）、`app.quit` |\n| unsupported（誠實 toast） | `app.settings`、`layout.select/set/clone/reset`、`space.move/close/rename`、`pane.rename/resize/swap`、`tab.settle/unsettle`、`window.minimize/maximize`、`app.welcome/whats_new/check_updates/download_update/test_notification/update_core/reset/zoom_in/zoom_out/zoom_reset/update/restart/hide/hide_others/show_all`、`terminal.keep/park/right_click/show/select_all/select/adjust_selection/clear_selection/copy/scroll/send_key/paste/paste_image/search`、`mod.clone`、`<mod>.<command>`、未知名稱 |\n'}

RTUI_EXTENSIONS = {"en": "## herdr-rtui extensions (no upstream equivalent)\n\n| item | class | note |\n|---|---|---|\n| `xWindowCapture({windowId})` / `xWindowStop()` | rtui-only | gesture-bound X11 window capture over the selected pane via Rio (refs #468); timer/render/load throw; non-Rio outer terminal = honest status, no fake |\n| `bundle(action, params, {timeoutMs})` | rtui-only | typed native bundle self-upgrade primitives (refs #537): fetch (https only, http loopback only, size cap, sha256, cache), sha256, extract tar.gz path-jail, read/write/stat/list/mkdir/copy/rename/remove, flip/swap/chmod; all paths jailed to params.root, unknown action/param reject, demo/check/snapshot reject. No upstream equivalent — mods using it do not run unmodified upstream (compat cost) |\n| `--run-mod <path> -- <args>` / `globalThis.herdrCliMain(args)` | rtui-only | headless QuickJS CLI entry (refs #537): no TTY/hc/demo, bundle+exec live, hc/worktree/llmComplete reject named headless, {code,output} exit code. No upstream equivalent |\n| `image({svg, alt, w, h})` inline SVG | rtui-only | dynamic inline SVG string panel (refs #567): 64 KiB cap, panel cap 96x32 cells, allocated-rect kitty upload, alt fallback, external/data: refs refused. Upstream `image()` is asset-path only — mods using the object form do not run unmodified upstream (compat cost) |\n| `image({regions})` / `image(path, {regions})` / `.regions([...])` click regions | rtui-only | normalized 0..1 rects over the picture content dispatch actions like buttons (refs #573): host maps through the inline-SVG letterbox (resize-safe), last region wins overlaps, hover/pressed outline in the raster + #571 cell paint, active is mod-marked. Upstream `image()` has no region hit-test — mods using regions do not run unmodified upstream (compat cost) |\n| `button(label, action, {active: true})` | rtui-only | mod-marked toggle/panel button state painted accent-highlighted at rest (refs #571); host hover/pressed feedback is automatic for every clickable button. Upstream toggle state is `.selected(bool)` (also honoured here) — the options-object form does not run unmodified upstream (compat cost) |\n| `action(\"key:j\")` etc. | rtui-only | focused-mod plain keys j/k/arrows/Enter/Esc dispatch to `key:j`/`key:k`/`key:up`/`key:down`/`key:enter`/`key:esc` handlers when no Input is focused (refs #468) |\n", "zh": "## herdr-rtui 擴充（upstream 無對應）\n\n| 項目 | 分類 | 說明 |\n|---|---|---|\n| `xWindowCapture({windowId})` / `xWindowStop()` | rtui-only | gesture-bound，經 Rio 把 X11 視窗顯示在選取 pane 上（refs #468）；timer/render/load 會 throw；非 Rio 外層 terminal 誠實顯示 status，不假裝 |\n| `bundle(action, params, {timeoutMs})` | rtui-only | typed native bundle 自我升級原語（refs #537）：fetch（僅 https、http 僅 loopback、size cap、sha256、cache）、sha256、extract tar.gz path-jail、read/write/stat/list/mkdir/copy/rename/remove、flip/swap/chmod；所有路徑 jail 在 params.root、未知 action/param 拒絕、demo/check/snapshot 拒絕。Upstream 無對應——使用它的 mod 無法未修改直接在 upstream 跑（compat cost） |\n| `--run-mod <path> -- <args>` / `globalThis.herdrCliMain(args)` | rtui-only | headless QuickJS CLI entry（refs #537）：無 TTY/hc/demo，bundle+exec live，hc/worktree/llmComplete 以 headless 名義拒絕，{code,output} exit code。Upstream 無對應 |\n| `image({svg, alt, w, h})` inline SVG | rtui-only | dynamic inline SVG string panel（refs #567）：64 KiB cap、panel cap 96x32 cells、allocated-rect kitty upload、alt fallback、external/data: refs 拒絕。Upstream `image()` 只有 asset-path——使用 object form 的 mod 無法未修改直接在 upstream 跑（compat cost） |\n| `image({regions})` / `image(path, {regions})` / `.regions([...])` click regions | rtui-only | normalized 0..1 rects over the picture content，dispatch action 如 button（refs #573）：host 經 inline-SVG letterbox mapping（resize-safe），overlap 以最後一個 region 為準，hover/pressed 在 raster 描邊 + #571 cell paint，active 由 mod 標記。Upstream `image()` 無 region hit-test——使用 regions 的 mod 無法未修改直接在 upstream 跑（compat cost） |\n| `button(label, action, {active: true})` | rtui-only | mod 標記的 toggle/panel button 狀態，靜止時 accent highlight（refs #571）；host hover/pressed feedback 對每個可點 button 自動生效。Upstream toggle 狀態是 `.selected(bool)`（這裡也支援）——options-object 形式無法未修改直接在 upstream 跑（compat cost） |\n| `action(\"key:j\")` 等 | rtui-only | mod pane focus 且無 Input focus 時，plain j/k/方向鍵/Enter/Esc dispatch 到 `key:j`/`key:k`/`key:up`/`key:down`/`key:enter`/`key:esc` handler（refs #468） |\n"}


def load_vocab():
    return json.load(open(VOCAB_JSON)) if os.path.exists(VOCAB_JSON) else None

def vocabulary_errors(vocab):
    """Declarative vocabulary gate (refs #692 slice 2): static scan
    only, no candidate execution. Every UiNode kind produced by
    ratatui-shell builders / loader JS / headless panel arms, and
    every wire row kind emitted by panel_rows, must be registered
    in compat/vocabulary.json with surface classes + fallback;
    caps must match headless.rs constants."""
    if vocab is None:
        return ["compat/vocabulary.json missing (refs #692 slice 2)"]
    errors = []
    if vocab.get("vocab_version") != 1:
        errors.append("vocabulary vocab_version must be 1")
    nodes = {n.get("kind"): n for n in vocab.get("nodes", [])}
    wire = {r.get("kind"): r for r in vocab.get("wire_rows", [])}
    if len(nodes) != len(vocab.get("nodes", [])):
        errors.append("vocabulary nodes have duplicate kinds")
    if len(wire) != len(vocab.get("wire_rows", [])):
        errors.append("vocabulary wire_rows have duplicate kinds")
    lib = open(os.path.join(
        ROOT, "crates/ratatui-shell/src/lib.rs")).read()
    loader = open(os.path.join(
        ROOT, "crates/ratatui-shell/src/loader.rs")).read()
    headless = open(os.path.join(
        ROOT, "crates/herdr-rtui/src/headless.rs")).read()
    produced = set(re.findall(
        r'UiNode::(?:container|leaf)\("([a-z_]+)"', lib))
    loader_types = set(re.findall(r'type: ?"([a-z_]+)"', loader))
    shapes = set(vocab.get("canvas_shapes", []))
    for kind in sorted(loader_types - shapes):
        produced.add(kind)
    panel = headless[headless.index("pub const PANEL_ROW_LIMIT"):
                     headless.index("fn panel_row_ids")]
    # Node-kind arms live in panel_rows only; scanning the whole
    # panel slice also matches canvas shape kinds and the named
    # -color allowlist in panel_color, which are not UiNode kinds
    # (shapes are registered via canvas_shapes).
    rows_fn = panel[panel.index("pub fn panel_rows"):]
    for arm in re.findall(r'^\s+((?:"[a-z_]+" ?\|? ?)+) =>',
                          rows_fn, re.M):
        produced.update(re.findall(r'"([a-z_]+)"', arm))
    for kind in sorted(produced - set(nodes)):
        errors.append(f"UiNode kind {kind} produced in source but "
                      "missing from compat/vocabulary.json nodes")
    for kind in sorted(set(nodes) - produced):
        errors.append(f"vocabulary node {kind} not produced by "
                      "builder/loader/panel source (stale entry)")
    emitted = set(re.findall(r'"kind": "([a-z]+)"', panel))
    for kind in sorted(emitted - set(wire)):
        errors.append(f"wire row kind {kind} emitted in headless.rs "
                      "but missing from vocabulary wire_rows")
    for kind in sorted(set(wire) - emitted):
        errors.append(f"vocabulary wire row {kind} not emitted by "
                      "panel_rows (stale entry)")
    for kind, n in nodes.items():
        surfaces = n.get("surfaces", {})
        if set(surfaces) != {"rtui", "webview", "universal"}:
            errors.append(f"vocabulary node {kind} surfaces must be "
                          "rtui/webview/universal")
        for surface, cls_ in surfaces.items():
            if cls_ not in VOCAB_CLASSES:
                errors.append(f"vocabulary node {kind} {surface}="
                              f"{cls_} not in {VOCAB_CLASSES}")
        for field in ("wire", "carried", "dropped", "fallback"):
            if not n.get(field):
                errors.append(f"vocabulary node {kind} lacks {field}")
        for token in re.split(r"[| ]", n.get("wire", "")):
            if token and token != "flatten" and token not in wire:
                errors.append(f"vocabulary node {kind} wire token "
                              f"{token} not a registered wire row")
    for kind, r in wire.items():
        for field in ("fields", "producer", "fallback"):
            if not r.get(field):
                errors.append(f"vocabulary wire row {kind} lacks {field}")
    caps = vocab.get("caps", {})
    for name, key in (("PANEL_ROW_LIMIT", "panel_row_limit"),
                      ("PANEL_TEXT_LIMIT", "panel_text_limit_chars"),
                      ("PANEL_INPUT_LIMIT", "panel_input_limit_chars"),
                      ("PANEL_GROUP_DEPTH", "panel_group_depth"),
                      ("PANEL_CANVAS_SHAPES", "panel_canvas_shapes"),
                      ("PANEL_CANVAS_POINTS", "panel_canvas_points"),
                      ("PANEL_PTY_LINE_LIMIT", "panel_pty_line_limit"),
                      ("PANEL_PTY_TERMINAL_LIMIT",
                       "panel_pty_terminal_limit")):
        m = re.search(rf"pub const {name}: usize = (\d+);", headless)
        if not m or caps.get(key) != int(m.group(1)):
            errors.append(f"vocabulary cap {key} != headless {name}")
    m = re.search(r"pub const PANEL_IMAGE_LIMIT: usize = "
                  r"(\d+) \* (\d+);", headless)
    if not m or caps.get("panel_image_limit_bytes") != \
            int(m.group(1)) * int(m.group(2)):
        errors.append("vocabulary cap panel_image_limit_bytes != "
                      "headless PANEL_IMAGE_LIMIT")
    m = re.search(r"id\.len\(\) <= (\d+)", panel)
    if not m or caps.get("panel_id_max_len") != int(m.group(1)):
        errors.append("vocabulary cap panel_id_max_len != panel_id_ok")
    for verb in vocab.get("verbs", []):
        if f'"{verb.get("action")}"' not in headless:
            errors.append(f"vocabulary verb {verb.get('action')} not "
                          "in headless.rs dispatch")
    for event in vocab.get("events", []):
        if f'"{event.get("event")}"' not in headless:
            errors.append(f"vocabulary event {event.get('event')} "
                          "not in headless.rs")
    return errors

def vocabulary_section(lang):
    """Declarative vocabulary table (refs #692 slice 2), generated
    from compat/vocabulary.json so docs cannot drift from the gate."""
    vocab = load_vocab()
    if vocab is None:
        return ""
    zh = lang == "zh"
    caps = vocab["caps"]
    lines = [
        "## " + ("Declarative vocabulary v1（refs #692 slice 2）" if zh
                 else "Declarative vocabulary v1 (refs #692 slice 2)"),
        "",
        ("`compat/vocabulary.json` 是宣告式 UI 詞彙合約：mod 可產生的 "
         "UiNode kind、headless 攤平成的 panel wire row、caps、id 規則、"
         "verb/event 與 fallback 規則。新增 kind 未登記（或 caps 與 "
         "`headless.rs` 不符）CI gate 失敗。分類：full = 攜帶欄位全 honoured、"
         "approximated = 可用但有列明的 dropped 欄位/fallback、"
         "unsupported = 誠實 unsupported row 且 universal verdict 上限 Partial、"
         "untested = 未驗證。"
         if zh else
         "`compat/vocabulary.json` is the declarative UI vocabulary "
         "contract: UiNode kinds a mod can produce, the panel wire "
         "rows headless flattens them to, caps, id rules, verbs/events "
         "and fallback rules. A new unregistered kind (or caps "
         "drifting from `headless.rs`) fails the CI gate. Classes: "
         "full = all carried fields honoured, approximated = usable "
         "with the listed dropped fields/fallback, unsupported = "
         "honest unsupported row capping a universal verdict at "
         "Partial, untested = not yet verified."),
        "",
        (f"Caps：rows {caps['panel_row_limit']}、text "
         f"{caps['panel_text_limit_chars']} chars、input "
         f"{caps['panel_input_limit_chars']} chars、group depth "
         f"{caps['panel_group_depth']}、image "
         f"{caps['panel_image_limit_bytes']} bytes、id "
         f"≤{caps['panel_id_max_len']} chars（ASCII alnum + `_-. :`）。"
         if zh else
         f"Caps: {caps['panel_row_limit']} rows, text "
         f"{caps['panel_text_limit_chars']} chars, input "
         f"{caps['panel_input_limit_chars']} chars, group depth "
         f"{caps['panel_group_depth']}, image "
         f"{caps['panel_image_limit_bytes']} bytes, id "
         f"≤{caps['panel_id_max_len']} chars (ASCII alnum + `_-. :`)."),
        "",
        "| node | wire | rtui | webview | universal | fallback |",
        "|---|---|---|---|---|---|",
    ]
    for n in vocab["nodes"]:
        s = n["surfaces"]
        lines.append(
            f"| `{n['kind']}` | `{n['wire']}` | {s['rtui']} | "
            f"{s['webview']} | {s['universal']} | "
            f"{n['fallback'].replace('|', chr(92) + '|')} |")
    lines += ["", "| wire row | fields |", "|---|---|"]
    for r in vocab["wire_rows"]:
        lines.append(f"| `{r['kind']}` | "
                     f"{', '.join(r['fields']).replace('|', chr(92) + '|')} |")
    lines += [
        "",
        ("Verb：`mod` open / panel / panel-action（`button` id）/ "
         "panel-input（`input` id + `value`）；event：`panel.changed`、"
         "`snapshot.invalidated`、`notify`。未知 kind/id 一律 explicit "
         "error 或 unsupported row，絕不 silent no-op。`panel.html` "
         "escape hatch 的 host/SDK 已實作，backend auto-serving "
         "已接上（refs #770）；它必須有本詞彙的 declarative fallback，"
         "否則誠實標 Partial/webview-only；它本身不升級 verdict。"
         if zh else
         "Verbs: `mod` open / panel / panel-action (`button` id) / "
         "panel-input (`input` id + `value`); events: "
         "`panel.changed`, `snapshot.invalidated`, `notify`. Unknown "
         "kinds/ids are explicit errors or unsupported rows, never "
         "silent no-ops. The `panel.html` escape hatch host/SDK "
         "is implemented and backend auto-serving is wired "
         "(refs #770); it requires a declarative fallback in this "
         "vocabulary or an honest Partial/webview-only label; it "
         "never upgrades a verdict by itself."),
        "",
        ('UNVERIFIED：upstream mod.json parser strictness、真實 browser / VS Code GUI 渲染、Android WebView、herdr-app GUI panel.html、live multi-client session、run/exec partial policy、live hc、gesture/action/input 路徑、upstream shipped corpus、canvas live frame（load 下）、live pty input/stream（僅 read-only snapshot）。'
         if zh else
         'UNVERIFIED: upstream mod.json parser strictness, real browser / VS Code GUI rendering, Android WebView, herdr-app GUI panel.html, live multi-client session, run/exec partial policy, live hc, gesture/action/input paths, upstream shipped corpus, canvas live frame under load, live pty input/stream (read-only snapshot only).'),
        "",
    ]
    return "\n".join(lines)

def baseline_section(lang, up, cls, golden, rows, methods):
    """Baseline pin + per-surface verdict counts + manifest parser
    findings (refs #692 slices 0+1)."""
    b = build_baseline(up, cls, golden)
    zh = lang == "zh"
    def sc(items, surface):
        c = collections.Counter(r["surfaces"][surface] for r in items)
        return " / ".join(f"{k} {c.get(k, 0)}" for k in SURFACE_CLASSES)
    rtui_only = cls.get("rtui_only", {})
    lines = [
        "## " + ("Baseline pin 與 universal verdict（refs #692）" if zh
                 else "Baseline pin + universal verdict (refs #692)"),
        "",
        ("`compat/baseline.json` 記錄量測到的 pin：upstream "
         f"`{b['upstream']['repo']}` @ `{b['upstream']['commit'][:12]}`"
         f"（{b['upstream']['exports']} exports、{b['upstream']['members']} members、"
         f"{len(b['upstream']['shipped_mods'])} shipped mods）、vendored "
         f"herdr-shell pin `{str(b['vendor']['pin_rev'])[:12]}`、typings "
         "snapshot 與 corpus index 的 sha256。原始 `.d.ts` 與 shipped-mod "
         "corpus 原始碼未 vendor（僅 names/kinds 快照），baseline 內列為 absent。"
         if zh else
         "`compat/baseline.json` records the measured pin: upstream "
         f"`{b['upstream']['repo']}` @ `{b['upstream']['commit'][:12]}` "
         f"({b['upstream']['exports']} exports, {b['upstream']['members']} "
         f"members, {len(b['upstream']['shipped_mods'])} shipped mods), "
         f"vendored herdr-shell pin `{str(b['vendor']['pin_rev'])[:12]}`, "
         "sha256 of the typings snapshot + corpus index. Raw `.d.ts` and "
         "shipped-mod corpus source are not vendored (names/kinds only) "
         "and are listed absent in the baseline."),
        "",
        ("Per-surface verdict 由 hand-reviewed 分類以明示規則推導："
         "app = upstream 本身（full；GUI UNVERIFIED）、rtui = same→full / "
         "approximated / unsupported→denied（throw/reject）或 missing / "
         "untested、universal = denied/missing 沿用、其餘 untested，"
         "直到 slice 2/3 有 per-export trace 證據。Universal 是 verify "
         "算出的 verdict，不是作者宣告，也不是 #673 的 mod badge。"
         if zh else
         "Per-surface verdict classes derive by stated rules from the "
         "hand-reviewed classification: app = upstream itself (full; "
         "GUI UNVERIFIED), rtui = same→full / approximated / "
         "unsupported→denied (throw/reject) or missing / untested, "
         "universal = denied/missing carried over, otherwise untested "
         "until slice 2/3 per-export trace evidence exists. Universal "
         "is a verdict computed by verify, not an author declaration "
         "and not #673's mod badge."),
        "",
        f"| surface | exports ({len(rows)}) | methods ({len(methods)}) |",
        "|---|---|---|",
    ]
    for surface in ("app", "rtui", "universal"):
        lines.append(f"| {surface} | {sc(rows, surface)} | "
                     f"{sc(methods, surface)} |")
    lines += [
        "",
        (f"rtui-only（just-us）host API：{len(rtui_only)} 個 loader "
         "binding 無 upstream 對應，逐一登記在 registry `rtui_only`；"
         "新增 binding 未登記、或 convert-mod 表出現 registry 外名稱，"
         "CI gate 失敗。"
         if zh else
         f"rtui-only (just-us) host APIs: {len(rtui_only)} loader "
         "bindings with no upstream equivalent, each registered in "
         "the registry `rtui_only` section; a new unregistered "
         "binding, or a convert-mod table name outside the registry, "
         "fails the CI gate."),
        "",
        ("Manifest parser：rtui `mod.json` 忽略未知欄位"
         "（`config.rs` apply_manifest，含 universal metadata 的測試）；"
         "upstream app `mod.json` parser 不在此 tree，UNVERIFIED；"
         "vendored `gpui-shell.json` parser 拒絕未知欄位（不同 manifest）。"
         "結論：sidecar-safe — universal metadata 在 upstream 行為驗證前"
         "不得要求放進 `mod.json`。"
         if zh else
         "Manifest parser: rtui `mod.json` ignores unknown fields "
         "(`config.rs` apply_manifest, tested with universal "
         "metadata); the upstream app `mod.json` parser is not in "
         "this tree, UNVERIFIED; the vendored `gpui-shell.json` "
         "parser rejects unknown fields (a different manifest). "
         "Conclusion: sidecar-safe — universal metadata must not be "
         "required inside `mod.json` until upstream behaviour is "
         "verified."),
        "",
    ]
    return "\n".join(lines)

def render(lang, up, cls, rows, methods, golden):
    t = L[lang]
    out = [f"# {t['title']}", "", t["gen"], "",
           f"{t['upstream']}: `{up['upstream']}` @ `{up['commit'][:12]}` "
           f"({up['license']}).", "", t["classes"], ""]
    ec, mc = counts(rows), counts(methods)
    out += [f"## {t['exports']} ({len(rows)})", "",
            "| " + " | ".join(t[c] for c in CLASSES) + " |",
            "|" + "---|" * 4,
            "| " + " | ".join(str(ec[c]) for c in CLASSES) + " |", ""]
    by_mod = collections.defaultdict(list)
    for r in rows:
        by_mod[r["module"]].append(r)
    for module in sorted(by_mod):
        out += [f"### `{module}`", "",
                f"| {t['item']} | {t['cls']} | {t['usage']} | {t['note']} |",
                "|---|---|---|---|"]
        for r in sorted(by_mod[module], key=lambda r: r["name"]):
            note = r["note"].replace("|", "\\|")
            out.append(f"| `{r['name']}` ({r['kind']}) | {r['class']} | "
                       f"{r['usage'] or ''} | {note} |")
        out.append("")
    out += [f"## {t['methods']} ({len(methods)})", "",
            "| " + " | ".join(t[c] for c in CLASSES) + " |",
            "|" + "---|" * 4,
            "| " + " | ".join(str(mc[c]) for c in CLASSES) + " |", ""]
    used = [r for r in methods if r["usage"]]
    out += [f"| {t['item']} | {t['cls']} | {t['usage']} | owners |",
            "|---|---|---|---|"]
    for r in sorted(used, key=lambda r: -r["usage"]):
        owners = ", ".join(sorted(r["owners"])[:3])
        out.append(f"| `.{r['name']}()` | {r['class']} | {r['usage']} | {owners} |")
    unused = [r for r in methods if not r["usage"]]
    out += ["", f"Unused by shipped mods ({len(unused)}): " +
            ", ".join(f"`{r['name']}`:{r['class']}" for r in unused), ""]
    out += [f"## {t['priority']}", "",
            f"| {t['score']} | {t['item']} | {t['cls']} | {t['usage']} |",
            "|---|---|---|---|"]
    for score, key, cls_, usage in priority(rows, methods)[:30]:
        out.append(f"| {score} | `{key}` | {cls_} | {usage} |")
    out.append("")
    out += [baseline_section(lang, up, cls, golden, rows, methods),
            vocabulary_section(lang), trace_section(lang),
            manifest_types_section(lang, cls),
            RUN_TABLE[lang], RTUI_EXTENSIONS[lang], ""]
    if golden:
        out += [f"## {t['golden']}", "", t["golden_note"], "",
                f"Binary: `{golden['binary']}`; upstream @ "
                f"`{golden['upstream_commit'][:12]}`; real hc: "
                f"{golden.get('real_hc') or 'not run'}.", "",
                f"| {t['mod']} | {t['check']} | {t['snap']} | {t['real']} |",
                "|---|---|---|---|"]
        for name in sorted(golden["mods"]):
            g = golden["mods"][name]
            out.append(f"| {name} | {g['check']} | {g['snapshot']} | "
                       f"{g.get('real_hc', '')} |")
        out.append("")
    return "\n".join(out) + "\n"

def cmd_generate(_args):
    up, cls, golden = load_all()
    rows, methods, errors = classified(up, cls)
    if errors:
        print("\n".join(errors[:50])); return 1
    for lang, path in (("en", "docs/mod-compat.md"),
                       ("zh", "docs/mod-compat.zh-TW.md")):
        with open(os.path.join(ROOT, path), "w") as f:
            f.write(render(lang, up, cls, rows, methods, golden))
        print("wrote", path)
    with open(DTS_PATH, "w") as f:
        f.write(render_dts(up, cls, rows))
    print("wrote compat/herdr.d.ts")
    with open(VERDICT_TABLES_RS, "w") as f:
        f.write(render_verdict_tables(cls, load_vocab()))
    print("wrote crates/herdr-rtui/src/verdict_tables.rs")
    return 0

def cmd_check(_args):
    up, cls, golden = load_all()
    rows, methods, errors = classified(up, cls)
    # loader claims: herdr exports classified same/approximated must
    # exist in the "herdr" module; unsupported must not claim same.
    bindings = loader_bindings()
    # baseline pin fresh (refs #692 slice 0)
    if not os.path.exists(BASELINE_JSON):
        errors.append("compat/baseline.json missing; run "
                      "scripts/mod-compat.py baseline")
    elif json.load(open(BASELINE_JSON)) != build_baseline(up, cls, golden):
        errors.append("compat/baseline.json stale; run "
                      "scripts/mod-compat.py baseline")
    # rtui-only registry section == loader-only bindings (just-us)
    upstream_herdr = {e["name"] for e in up["exports"]
                      if e["module"] == "herdr"}
    loader_only = set(bindings["herdr_module"]) - upstream_herdr
    rtui_only = cls.get("rtui_only", {})
    for name in sorted(loader_only - set(rtui_only)):
        errors.append(f"rtui-only binding {name} not in registry "
                      "rtui_only section")
    for name in sorted(set(rtui_only) - loader_only):
        errors.append(f"stale rtui_only registry entry {name} "
                      "(not a loader-only binding)")
    for name, c in rtui_only.items():
        if c.get("scope") != "just-us":
            errors.append(f"rtui_only {name} scope must be just-us")
        if c.get("class") not in CLASSES:
            errors.append(f"bad class for rtui_only {name}")
    # declarative vocabulary registry (refs #692 slice 2)
    errors += vocabulary_errors(load_vocab())
    errors += trace_errors()
    errors += manifest_gate_errors()
    errors += capabilities_errors(cls)
    have_dts = open(DTS_PATH).read() if os.path.exists(DTS_PATH) else ""
    if have_dts != render_dts(up, cls, rows):
        errors.append("compat/herdr.d.ts stale; run "
                      "scripts/mod-compat.py generate")
    # static verdict registry tables (refs #772): generated
    # from classification + vocabulary; drift fails here so
    # the binary never verdicts against a stale registry.
    have_tables = open(VERDICT_TABLES_RS).read() \
        if os.path.exists(VERDICT_TABLES_RS) else ""
    if have_tables != render_verdict_tables(cls, load_vocab()):
        errors.append("crates/herdr-rtui/src/verdict_tables.rs "
                      "stale; run scripts/mod-compat.py generate")
    # convert-mod table must resolve against the registry (refs #692)
    convert_src = open(os.path.join(
        ROOT, "crates/convert-mod/src/main.rs")).read()
    sec = convert_src[convert_src.index("const HERDR_APIS"):]
    sec = sec[:sec.index("];")]
    for name in re.findall(r'^\s*\("(\w+)", Category::', sec, re.M):
        if name not in upstream_herdr and name not in rtui_only:
            errors.append(f"convert-mod API {name} not in registry "
                          "(upstream herdr exports + rtui_only)")
    # every row carries a valid per-surface verdict class
    for r in rows + methods:
        for surface, cls_ in r["surfaces"].items():
            if cls_ not in SURFACE_CLASSES:
                errors.append(f"bad surface class {r.get('key', r['name'])}"
                              f" {surface}={cls_}")
    for r in rows:
        if r["module"] == "herdr" and r["kind"] == "function":
            present = r["name"] in bindings["herdr_module"]
            if r["class"] in ("same", "approximated") and not present:
                errors.append(f"{r['key']} classified {r['class']} but "
                              "absent from loader HERDR_MODULE")
            if r["class"] == "unsupported" and present:
                pass  # explicit throwing stub is fine
    for lang, path in (("en", "docs/mod-compat.md"),
                       ("zh", "docs/mod-compat.zh-TW.md")):
        want = render(lang, up, cls, rows, methods, golden)
        have = open(os.path.join(ROOT, path)).read() \
            if os.path.exists(os.path.join(ROOT, path)) else ""
        if have != want:
            errors.append(f"{path} stale; run scripts/mod-compat.py generate")
    if errors:
        print("mod-compat check FAILED:")
        print("\n".join(errors[:80]))
        return 1
    print(f"mod-compat check ok: {len(rows)} exports {counts(rows)}, "
          f"{len(methods)} methods {counts(methods)}")
    return 0


# ---------- manifest / types / capabilities (refs #692 slice 4) ----------
# Universal metadata is sidecar-safe: herdr.universal.json beside
# mod.json (schema: compat/manifest-schema.json). rtui mod.json
# ignores unknown fields, so an additive mod.json "universal"
# object with the same shape is also read; sidecar wins when both
# exist. Upstream app parser strictness stays UNVERIFIED, so the
# sidecar is the portable form. The verdict is computed by verify,
# never author-declared.
SIDECAR = "herdr.universal.json"
SCHEMA_JSON = os.path.join(COMPAT, "manifest-schema.json")
DTS_PATH = os.path.join(COMPAT, "herdr.d.ts")
RENDERERS = ("declarative", "panel-html", "tui")
FORBIDDEN_MANIFEST = ("verdict", "universalVerdict", "universal_verdict",
                      "badge", "universal")

def manifest_errors(obj, source):
    errs = []
    if not isinstance(obj, dict):
        return [f"{source}: universal manifest must be a JSON object"]
    for k in obj:
        if k in FORBIDDEN_MANIFEST:
            errs.append(f"{source}: '{k}' is computed by verify, "
                        "not author-declared; remove it")
        elif k not in ("version", "renderers", "ui", "panel", "$schema"):
            errs.append(f"{source}: unknown field '{k}' "
                        "(compat/manifest-schema.json)")
    if obj.get("version") != 1:
        errs.append(f"{source}: version must be 1")
    renderers = obj.get("renderers")
    if (not isinstance(renderers, list) or not renderers
            or len(set(renderers)) != len(renderers)
            or any(r not in RENDERERS for r in renderers)):
        errs.append(f"{source}: renderers must be a non-empty unique "
                    f"subset of {list(RENDERERS)}")
        renderers = []
    ui = obj.get("ui", {})
    if not isinstance(ui, dict) or set(ui) - {"vocabulary"}:
        errs.append(f"{source}: ui may only carry 'vocabulary'")
    elif "vocabulary" in ui and ui["vocabulary"] != load_vocab().get(
            "vocab_version"):
        errs.append(f"{source}: ui.vocabulary {ui['vocabulary']} != "
                    f"vocabulary v{load_vocab().get('vocab_version')}")
    panel = obj.get("panel")
    if "panel-html" in renderers and not panel:
        errs.append(f"{source}: renderer panel-html requires panel.html")
    if panel is not None:
        if not isinstance(panel, dict) or set(panel) - {
                "html", "fallback", "label"}:
            errs.append(f"{source}: panel may only carry "
                        "html/fallback/label")
            panel = {}
        html = panel.get("html", "")
        if (not isinstance(html, str) or not html.endswith(".html")
                or html.startswith("/") or ".." in html.split("/")):
            errs.append(f"{source}: panel.html must be a relative "
                        ".html path inside the mod dir")
        if panel.get("fallback") not in (None, "declarative", "none"):
            errs.append(f"{source}: panel.fallback must be "
                        "declarative|none")
        if panel.get("label") not in (None, "partial", "webview-only"):
            errs.append(f"{source}: panel.label must be "
                        "partial|webview-only")
        if (panel.get("fallback") != "declarative"
                and panel.get("label") not in ("partial",
                                               "webview-only")):
            errs.append(f"{source}: panel.html requires declarative "
                        "fallback or honest Partial/webview-only label")
        if "panel-html" not in renderers:
            errs.append(f"{source}: panel declared but panel-html "
                        "not in renderers")
    return errs

def read_universal_manifest(mod_dir):
    """(obj, source) or (None, None). Sidecar wins over mod.json."""
    side = os.path.join(mod_dir, SIDECAR)
    if os.path.exists(side):
        return json.load(open(side)), side
    mj = os.path.join(mod_dir, "mod.json")
    if os.path.exists(mj):
        obj = json.load(open(mj)).get("universal")
        if obj is not None:
            return obj, mj + " universal"
    return None, None

def manifest_gate_errors():
    errs = []
    try:
        schema = json.load(open(SCHEMA_JSON))
        if schema.get("$id") != "herdr-universal-manifest-v1":
            errs.append("compat/manifest-schema.json $id drift")
    except Exception as e:
        errs.append(f"compat/manifest-schema.json unreadable: {e}")
    mods = os.path.join(ROOT, "mods")
    for name in sorted(os.listdir(mods)):
        d = os.path.join(mods, name)
        if not os.path.isdir(d):
            continue
        try:
            obj, source = read_universal_manifest(d)
        except Exception as e:
            errs.append(f"mods/{name}: universal manifest "
                        f"unreadable: {e}")
            continue
        if obj is not None:
            errs += manifest_errors(obj, f"mods/{name}")
    # Fixtures: valid shapes pass, invalid fail by name.
    valid = [
        {"version": 1, "renderers": ["declarative"],
         "ui": {"vocabulary": load_vocab()["vocab_version"]}},
        {"version": 1, "renderers": ["declarative", "panel-html"],
         "panel": {"html": "panel.html", "fallback": "declarative"}},
        {"version": 1, "renderers": ["panel-html"],
         "panel": {"html": "ui/panel.html", "label": "partial"}},
    ]
    invalid = [
        ({"version": 1, "renderers": ["declarative"],
          "verdict": "Full"}, "computed by verify"),
        ({"version": 1, "renderers": ["panel-html"],
          "panel": {"html": "panel.html"}}, "requires declarative"),
        ({"version": 1, "renderers": ["panel-html"],
          "panel": {"html": "../panel.html", "label": "partial"}},
         "relative"),
        ({"version": 2, "renderers": ["declarative"]}, "version"),
        ({"version": 1, "renderers": ["magic"]}, "renderers"),
    ]
    for obj in valid:
        errs += [f"manifest fixture valid rejected: {e}"
                 for e in manifest_errors(obj, "fixture")]
    for obj, needle in invalid:
        got = manifest_errors(obj, "fixture")
        if not any(needle in e for e in got):
            errs.append(f"manifest fixture invalid accepted "
                        f"(want '{needle}'): {obj}")
    return errs

def capabilities_map(cls):
    vocab = load_vocab()
    return {
        "surface": "rtui",
        "vocabulary": vocab["vocab_version"],
        "wireRows": [r["kind"] for r in vocab["wire_rows"]],
        "nodeKinds": len(vocab["nodes"]),
        "exports": counts([{"class": v["class"]}
                           for v in cls["exports"].values()]),
        "rtuiOnly": len(cls.get("rtui_only", {})),
        "verdict": "computed-by-verify",
    }

def capabilities_errors(cls):
    """Loader herdr.capabilities() literal must match registry."""
    src = open(os.path.join(
        ROOT, "crates/ratatui-shell/src/loader.rs")).read()
    m = re.search(r"capabilities: \(\) => \(\{(.*?)\}\),", src, re.S)
    if not m:
        return ["herdr.capabilities() missing from loader HERDR_GLOBAL"]
    body, want, errs = m.group(1), capabilities_map(cls), []
    for key in ("vocabulary", "nodeKinds", "rtuiOnly"):
        got = re.search(rf"{key}: (\d+)", body)
        if not got or int(got.group(1)) != want[key]:
            errs.append(f"capabilities {key} drift: loader "
                        f"{got.group(1) if got else '?'} != {want[key]}")
    for cls_name, n in want["exports"].items():
        got = re.search(rf"{cls_name}: (\d+)", body)
        if not got or int(got.group(1)) != n:
            errs.append(f"capabilities exports.{cls_name} drift")
    for row in want["wireRows"]:
        if f'"{row}"' not in body:
            errs.append(f"capabilities wireRows missing {row}")
    if "export const capabilities" not in src:
        errs.append("capabilities not exported from herdr module")
    return errs

def render_dts(up, cls, rows):
    out = ["// Generated by scripts/mod-compat.py generate — do not edit.",
           "// One herdr.d.ts for mod authors (refs #692 slice 4),",
           "// generated from compat/classification.json +",
           "// compat/vocabulary.json. Names/kinds snapshot of upstream",
           f"// {up['upstream']} @ {up['commit'][:12]} (Apache-2.0);",
           "// signatures are intentionally loose (any) — the compat",
           "// class annotation is the contract, not the arity.",
           "// @compat same|approximated|unsupported|untested per export;",
           "// rtui-only APIs are marked just-us. Verdict is computed",
           "// by verify, never declared here.", ""]
    by_mod = collections.defaultdict(list)
    for r in rows:
        by_mod[r["module"]].append(r)
    for module in sorted(by_mod):
        out.append(f'declare module "{module}" {{')
        for r in sorted(by_mod[module], key=lambda r: r["name"]):
            note = " ".join(r["note"].split())[:120]
            out.append(f"  /** @compat {r['class']} "
                       f"rtui={r['surfaces']['rtui']} "
                       f"universal={r['surfaces']['universal']}"
                       + (f" — {note}" if note else "") + " */")
            if r["kind"] == "function":
                out.append(f"  export function {r['name']}"
                           "(...args: any[]): any;")
            elif r["kind"] == "class":
                out.append(f"  export class {r['name']} "
                           "{ [key: string]: any; }")
            elif r["kind"] == "const":
                out.append(f"  export const {r['name']}: any;")
            elif r["kind"] == "type":
                out.append(f"  export type {r['name']} = any;")
            else:
                out.append(f"  export interface {r['name']} "
                           "{ [key: string]: any; }")
        if module == "herdr":
            out += ["  /** @compat same just-us — surface + registry "
                    "capability map; verdict computed by verify. */",
                    "  export interface HerdrCapabilities {",
                    "    surface: string; vocabulary: number;",
                    "    wireRows: string[]; nodeKinds: number;",
                    "    exports: Record<string, number>;",
                    "    rtuiOnly: number; verdict: string; }",
                    "  export function capabilities(): "
                    "HerdrCapabilities;"]
            for name in sorted(cls.get("rtui_only", {})):
                if name == "capabilities":
                    continue
                note = " ".join(
                    cls["rtui_only"][name].get("note", "").split())[:100]
                out.append(f"  /** @compat same just-us (rtui-only)"
                           + (f" — {note}" if note else "") + " */")
                out.append(f"  export function {name}"
                           "(...args: any[]): any;")
        out += ["}", ""]
    return "\n".join(out)

def manifest_types_section(lang, cls):
    cap = capabilities_map(cls)
    if lang == "zh":
        return "\n".join([
            "## Universal manifest / types / capabilities（slice 4）", "",
            f"Sidecar `{SIDECAR}`（schema `compat/manifest-schema.json`）"
            "宣告 renderers/ui/panel；sidecar 優先於 mod.json additive "
            "`universal` 物件（rtui 忽略 unknown fields，upstream parser "
            "UNVERIFIED，所以 portable 形式是 sidecar）。Verdict 由 verify "
            "計算，作者宣告 verdict/badge 會被 gate 拒絕。`panel.html` "
            "必須有 declarative fallback 或誠實 Partial/webview-only label。",
            "",
            "`compat/herdr.d.ts` 由 registry 生成（280 exports 標註 "
            "@compat class，rtui-only 標 just-us），drift 時 check 失敗。"
            f"`herdr.capabilities()` 回傳 surface=rtui、vocabulary "
            f"v{cap['vocabulary']}、{cap['nodeKinds']} node kinds、"
            f"{len(cap['wireRows'])} wire rows、exports {cap['exports']}、"
            f"rtuiOnly {cap['rtuiOnly']}。convert-mod 輸出附 sidecar + "
            "computed verdict note。", "",
            "`run`/`exec` 為 approximated、不是 denied：`run` 對應 "
            "37/82 upstream commands（其餘 honest toast），`exec` 為 "
            "真實 argv 執行（demo/snapshot/check 拒絕）；partial "
            "policy 仍列 UNVERIFIED。", ""])
    return "\n".join([
        "## Universal manifest / types / capabilities (slice 4)", "",
        f"Sidecar `{SIDECAR}` (schema `compat/manifest-schema.json`) "
        "declares renderers/ui/panel; sidecar wins over an additive "
        "mod.json `universal` object (rtui ignores unknown fields, "
        "upstream parser UNVERIFIED, so the sidecar is the portable "
        "form). The verdict is computed by verify — author-declared "
        "verdict/badge fields are rejected by the gate. `panel.html` "
        "requires a declarative fallback or an honest "
        "Partial/webview-only label.", "",
        "`compat/herdr.d.ts` is generated from the registry (280 "
        "exports annotated @compat class, rtui-only marked just-us); "
        "check fails on drift. `herdr.capabilities()` returns "
        f"surface=rtui, vocabulary v{cap['vocabulary']}, "
        f"{cap['nodeKinds']} node kinds, {len(cap['wireRows'])} wire "
        f"rows, exports {cap['exports']}, rtuiOnly {cap['rtuiOnly']}. "
        "convert-mod output carries the sidecar + computed verdict "
        "note.", "",
        "`run`/`exec` are approximated, not denied: `run` maps "
        "37/82 upstream commands (the rest honest-toast), `exec` "
        "runs real argv (demo/snapshot/check reject); the partial "
        "policy stays UNVERIFIED.", ""])

def cmd_manifest(args):
    obj, source = read_universal_manifest(args.dir)
    if obj is None:
        print(f"no universal manifest in {args.dir} "
              f"({SIDECAR} or mod.json universal)")
        return 1
    errs = manifest_errors(obj, source)
    if errs:
        print("\n".join(errs)); return 1
    print(f"universal manifest ok: {source}")
    return 0

# ---------- trace harness + verdict (refs #692 slice 3) ----------
TRACE_JSON = os.path.join(COMPAT, "trace-baseline.json")
VERDICTS = ("Full", "Compatible", "Partial", "Unsupported")
# Static builder identifier -> UiNode kind (loader BUILDERS + gpui
# component names mods actually call). Dynamic wire rows are the
# exercised evidence; this scan only names kinds the source can emit.
BUILDER_KINDS = {
    "v_flex": "v_flex", "h_flex": "h_flex", "div": "div",
    "text": "text", "paragraph": "paragraph", "button": "button",
    "input": "input", "textarea": "textarea", "image": "image",
    "svg": "svg", "list": "list", "table": "table",
    "canvas": "canvas", "flowchart": "flowchart",
    "pty_pane": "pty_pane", "Input": "input",
}

VERDICT_TABLES_RS = os.path.join(
    ROOT, "crates/herdr-rtui/src/verdict_tables.rs")

def render_verdict_tables(cls, vocab):
    """Generated Rust registry for the static verdict engine
    (refs #772): herdr.* API classes (classification exports
    + rtui_only, same lookup as api_class), declarative node
    surface classes (vocabulary), and builder-name -> kind.
    `generate` writes it; `check` fails on drift, so the
    binary can never verdict against a stale registry."""
    apis = {}
    for key, entry in cls["exports"].items():
        if key.startswith("herdr."):
            apis[key[len("herdr."):]] = entry["class"]
    for name in cls.get("rtui_only", {}):
        apis[name] = "rtui-only"
    lines = [
        "//! Generated registry tables for the static universal",
        "//! verdict engine (refs #772). Do not hand-edit:",
        "//! `python3 scripts/mod-compat.py generate` rewrites",
        "//! this file from compat/classification.json +",
        "//! compat/vocabulary.json, and `check` fails on drift.",
        "//!",
        "//! Principle: Honesty (primary), Mods fit the layout (secondary).",
        "//! Class: just-us.",
        "//! Boundary: data tables only; verdict rules live in verdict.rs.",
        "//! Stock upstream: no equivalent in in-repo upstream docs (GUI UNVERIFIED).",
        "",
        "/// herdr.* name -> registry class (same / approximated /",
        "/// unsupported / untested / rtui-only).",
        "pub(crate) const API_CLASSES: &[(&str, &str)] = &[",
    ]
    for name in sorted(apis):
        lines.append(f'    ("{name}", "{apis[name]}"),')
    lines += [
        "];",
        "",
        "/// Declarative node kind -> (rtui, webview, universal)",
        "/// surface classes from compat/vocabulary.json.",
        "pub(crate) const NODE_SURFACES: &[(&str, &str, &str, &str)] = &[",
    ]
    for node in sorted(vocab["nodes"], key=lambda n: n["kind"]):
        s = node["surfaces"]
        lines.append(
            f'    ("{node["kind"]}", "{s["rtui"]}", '
            f'"{s["webview"]}", "{s["universal"]}"),')
    lines += [
        "];",
        "",
        "/// Static builder identifier -> UiNode kind (mirrors",
        "/// BUILDER_KINDS in scripts/mod-compat.py).",
        "pub(crate) const BUILDER_KINDS: &[(&str, &str)] = &[",
    ]
    for name in sorted(BUILDER_KINDS):
        lines.append(f'    ("{name}", "{BUILDER_KINDS[name]}"),')
    lines += ["];", ""]
    return "\n".join(lines)

def corpus_mods():
    """Shipped corpus: mods/<name>/ with a mod.js/main.js entry
    (the headless catalog shape). example-convert (input.js only,
    a convert fixture) is not a runnable mod and is excluded."""
    out = {}
    mods_dir = os.path.join(ROOT, "mods")
    for name in sorted(os.listdir(mods_dir)):
        d = os.path.join(mods_dir, name)
        if not os.path.isdir(d):
            continue
        entry = next((e for e in ("mod.js", "main.js")
                      if os.path.exists(os.path.join(d, e))), None)
        if entry:
            out[name] = {"dir": d, "entry": entry}
    return out

def corpus_source_sha(mod_dir):
    """Deterministic hash of top-level .js/.json sources (vendor/
    and rom payloads excluded: not mod logic, would churn)."""
    h = hashlib.sha256()
    for f in sorted(os.listdir(mod_dir)):
        p = os.path.join(mod_dir, f)
        if os.path.isfile(p) and f.rsplit(".", 1)[-1] in ("js", "json"):
            h.update(f.encode()); h.update(open(p, "rb").read())
    return h.hexdigest()

def static_scan(mod_dir, _seen=None):
    """Host API + builder names referenced in top-level .js,
    following relative imports into sibling mod dirs (layout
    presets re-export another mod). Comments are not stripped:
    a name in a comment over-reports (caps verdict below Full),
    never under-reports. `tools.herdr.*` agent-tool strings and
    `herdr.d.ts` paths are not host API references."""
    _seen = _seen if _seen is not None else set()
    real = os.path.realpath(mod_dir)
    if real in _seen:
        return [], []
    _seen.add(real)
    apis, kinds = set(), set()
    for f in sorted(os.listdir(mod_dir)):
        if not f.endswith(".js"):
            continue
        src = open(os.path.join(mod_dir, f),
                   encoding="utf-8", errors="replace").read()
        apis.update(a for a in re.findall(
            r"(?<![\w.])herdr\.(\w+)", src) if a != "d")
        for imp in re.findall(
                r"import\s*\{([^}]*)\}\s*from\s*[\"']herdr[\"']", src):
            for part in imp.split(","):
                name = part.strip().split(" as ")[0].strip()
                if name:
                    apis.add(name)
        for name, kind in BUILDER_KINDS.items():
            if re.search(rf"\b{re.escape(name)}\s*\(", src):
                kinds.add(kind)
        # JSON-tree mods declare kinds as {"type": "v_flex"}.
        kinds.update(k for k in re.findall(
            r'"type"\s*:\s*"([a-z_]+)"', src)
            if k in BUILDER_KINDS.values())
        for rel in re.findall(
                r"from\s*[\"'](\.[^\"']+)[\"']", src):
            target = os.path.normpath(os.path.join(mod_dir, rel))
            target_dir = target if os.path.isdir(target) \
                else os.path.dirname(target)
            if os.path.isdir(target_dir) and \
                    os.path.commonpath([ROOT, target_dir]) == ROOT:
                a2, k2 = static_scan(target_dir, _seen)
                apis.update(a2); kinds.update(k2)
    return sorted(apis), sorted(kinds)

def api_class(name, cls):
    """Registry class for a herdr.* name, or rtui-only/unknown."""
    entry = cls["exports"].get(f"herdr.{name}")
    if entry:
        return entry["class"]
    if name in cls.get("rtui_only", {}):
        return "rtui-only"
    return "unknown"

def compute_verdict(trace, cls, vocab):
    """Per-surface verdict from exercised trace + registry.
    Rules (stated, refs #692): start Full; approximated API/node
    caps Compatible; untested API caps Compatible; unknown or
    unsupported (denied/missing) API, rtui-only API on
    webview/universal, or unsupported node caps Partial; panel
    error/timeout = Unsupported on webview/universal, Partial on
    rtui (dock path not exercised here); no rows exercised caps
    Partial. Scope: panel-open render only."""
    nodes = {n["kind"]: n for n in vocab["nodes"]}
    rank = {v: i for i, v in enumerate(VERDICTS)}
    verdict = {}
    for surface in ("rtui", "webview", "universal"):
        cap = "Full"
        def lower(to):
            nonlocal cap
            if rank[to] > rank[cap]:
                cap = to
        if trace.get("error"):
            lower("Partial" if surface == "rtui" else "Unsupported")
        if not trace.get("wire_rows"):
            lower("Partial")
        for name in trace.get("apis", []):
            c = api_class(name, cls)
            if c == "approximated" or c == "untested":
                lower("Compatible")
            elif c == "unsupported" or c == "unknown":
                lower("Partial")
            elif c == "rtui-only" and surface != "rtui":
                lower("Partial")
        for kind in trace.get("node_kinds_static", []):
            node = nodes.get(kind)
            if node is None:
                lower("Partial")
            elif node["surfaces"][surface] == "approximated":
                lower("Compatible")
            elif node["surfaces"][surface] in ("unsupported",
                                               "untested"):
                lower("Partial")
        for node_kind in trace.get("unsupported_nodes", []):
            if surface != "rtui":
                lower("Partial")
        verdict[surface] = cap
    return verdict

def row_kinds(rows, acc, unsupported):
    for r in rows or []:
        if isinstance(r, dict):
            if r.get("kind"):
                acc.add(r["kind"])
            if r.get("kind") == "unsupported" and r.get("node"):
                unsupported.add(r["node"])
            if isinstance(r.get("rows"), list):
                row_kinds(r["rows"], acc, unsupported)
    return acc, unsupported

def run_trace(bin_path, timeout=5):
    """Dynamic trace: one isolated headless instance (no hc,
    live:false), panel-open per corpus mod. No button/input
    dispatch, so gesture-bound effects cannot fire; the reply's
    ignored_effects are recorded by name."""
    import socket as sock_mod, time
    corpus = corpus_mods()
    results = {}
    with tempfile.TemporaryDirectory(prefix="mod-trace-") as root:
        home = os.path.join(root, "home")
        os.makedirs(os.path.join(home, "mods"))
        os.makedirs(os.path.join(root, "run"))
        for name, m in corpus.items():
            os.symlink(m["dir"], os.path.join(home, "mods", name))
        env = dict(os.environ, HOME=root, HERDR_RTUI_HOME=home,
                   XDG_RUNTIME_DIR=os.path.join(root, "run"),
                   XDG_STATE_HOME=os.path.join(root, "state"),
                   XDG_CONFIG_HOME=os.path.join(root, "config"),
                   HC_SESSION="mod-trace")
        env.pop("HC_SOCKET", None)
        sock_path = os.path.join(root, "headless.sock")
        proc = subprocess.Popen(
            [os.path.abspath(bin_path), "--headless",
             "--headless-socket", sock_path],
            env=env, stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL)
        try:
            for _ in range(100):
                if os.path.exists(sock_path) or proc.poll() is not None:
                    break
                time.sleep(0.1)
            s = sock_mod.socket(sock_mod.AF_UNIX, sock_mod.SOCK_STREAM)
            s.settimeout(timeout)
            s.connect(sock_path)
            f = s.makefile("rwb", buffering=0)
            def request(obj):
                f.write((json.dumps(obj) + "\n").encode())
                while True:
                    line = f.readline()
                    if not line:
                        raise IOError("headless closed connection")
                    msg = json.loads(line)
                    if msg.get("type") != "event":
                        return msg
            request({"id": 1, "type": "hello"})
            snap = request({"id": 2, "type": "snapshot"})
            catalog = {m["name"]: m for m in snap.get("mods", [])}
            for name, m in corpus.items():
                apis, kinds = static_scan(m["dir"])
                trace = {
                    "entry": m["entry"],
                    "source_sha256": corpus_source_sha(m["dir"]),
                    "apis": apis,
                    "node_kinds_static": kinds,
                    "wire_rows": [], "unsupported_nodes": [],
                    "ignored_effects": [], "truncated": False,
                    "error": None,
                }
                cat = catalog.get(name)
                if cat is None:
                    trace["error"] = "not in headless catalog"
                elif cat.get("error"):
                    trace["error"] = f"catalog: {cat['error']}"[:200]
                else:
                    try:
                        reply = request({"id": 3, "type": "mod",
                                         "action": "panel",
                                         "mod": name})
                        panel = reply.get("panel") or {}
                        rows = panel.get("rows") or []
                        kinds_seen, unsupported = row_kinds(
                            rows, set(), set())
                        trace["wire_rows"] = sorted(kinds_seen)
                        trace["unsupported_nodes"] = sorted(unsupported)
                        trace["ignored_effects"] = sorted(
                            reply.get("ignored_effects") or [])
                        trace["truncated"] = bool(
                            panel.get("truncated"))
                        if reply.get("error"):
                            trace["error"] = str(reply["error"])[:200]
                    except Exception as e:  # timeout / closed socket
                        trace["error"] = f"{type(e).__name__}: {e}"[:200]
                        # A wedged instance must not poison the
                        # rest of the corpus silently: record and
                        # stop; remaining mods get the same error
                        # named, never a fake pass.
                        results[name] = trace
                        for rest in corpus:
                            if rest not in results:
                                a2, k2 = static_scan(corpus[rest]["dir"])
                                results[rest] = {
                                    "entry": corpus[rest]["entry"],
                                    "source_sha256": corpus_source_sha(
                                        corpus[rest]["dir"]),
                                    "apis": a2, "node_kinds_static": k2,
                                    "wire_rows": [],
                                    "unsupported_nodes": [],
                                    "ignored_effects": [],
                                    "truncated": False,
                                    "error": "not run: headless "
                                             "instance wedged on "
                                             f"{name}",
                                }
                        break
                results[name] = trace
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
    return results

def build_trace_baseline(bin_path):
    _up, cls, _golden = load_all()
    vocab = load_vocab()
    mods = {}
    for name, trace in sorted(run_trace(bin_path).items()):
        trace = dict(trace)
        trace["api_classes"] = {a: api_class(a, cls)
                                for a in trace["apis"]}
        trace["verdict"] = compute_verdict(trace, cls, vocab)
        mods[name] = trace
    counts = {s: dict(collections.Counter(
        m["verdict"][s] for m in mods.values()))
        for s in ("rtui", "webview", "universal")}
    return {
        "_comment": "Trace baseline (refs #692 slice 3). Regenerate: "
                    "scripts/mod-compat.py trace --bin <herdr-rtui>. "
                    "check fails on corpus/verdict drift; "
                    "trace --check fails on dynamic drift.",
        "trace_version": 1,
        "scope": "panel-open render only, headless, no live hc "
                 "(live:false), no button/input dispatch; "
                 "gesture-bound effects recorded via "
                 "ignored_effects, never fired",
        "corpus": "mods/*/mod.js|main.js shipped corpus",
        "verdict_rules": "Full > Compatible > Partial > "
                         "Unsupported; approximated/untested API or "
                         "node caps Compatible; unknown/unsupported "
                         "API, rtui-only API off-rtui, unsupported "
                         "node caps Partial; panel error = "
                         "Unsupported webview/universal, Partial "
                         "rtui; no rows caps Partial",
        "counts": counts,
        "mods": mods,
    }

def trace_errors():
    """Static gate: baseline present, corpus source hashes fresh,
    verdicts recompute from recorded trace + registry."""
    if not os.path.exists(TRACE_JSON):
        return ["compat/trace-baseline.json missing; run "
                "scripts/mod-compat.py trace --bin <herdr-rtui>"]
    base = json.load(open(TRACE_JSON))
    _up, cls, _golden = load_all()
    vocab = load_vocab()
    errors = []
    corpus = corpus_mods()
    for name in sorted(set(corpus) - set(base.get("mods", {}))):
        errors.append(f"trace baseline missing corpus mod {name}")
    for name in sorted(set(base.get("mods", {})) - set(corpus)):
        errors.append(f"trace baseline stale mod {name}")
    for name, trace in base.get("mods", {}).items():
        if name in corpus and trace.get("source_sha256") != \
                corpus_source_sha(corpus[name]["dir"]):
            errors.append(f"trace baseline stale for {name} "
                          "(source changed); re-run trace")
        want = compute_verdict(trace, cls, vocab)
        if trace.get("verdict") != want:
            errors.append(f"trace verdict drift for {name}: "
                          f"{trace.get('verdict')} != {want}")
        for a, c in trace.get("api_classes", {}).items():
            if c != api_class(a, cls):
                errors.append(f"trace api class drift {name} {a}")
    return errors

def trace_section(lang):
    if not os.path.exists(TRACE_JSON):
        return ""
    base = json.load(open(TRACE_JSON))
    zh = lang == "zh"
    lines = [
        "## " + ("Trace harness 與 universal verdict（refs #692 slice 3）"
                 if zh else
                 "Trace harness + universal verdict (refs #692 slice 3)"),
        "",
        ("`scripts/mod-compat.py trace --bin <herdr-rtui>` 以 isolated "
         "headless instance（無 live hc、live:false）逐一 panel-open "
         "shipped corpus，記錄 wire rows、unsupported nodes、"
         "ignored_effects 與 error；static scan 記錄 herdr.* API 與 "
         "builder node kinds。Verdict 由 trace + registry + vocabulary "
         "以明示規則計算（Full > Compatible > Partial > Unsupported；"
         "approximated/untested 上限 Compatible；unknown/unsupported "
         "API、rtui-only API 在非 rtui surface、unsupported node 上限 "
         "Partial；panel error 在 webview/universal 為 Unsupported、"
         "rtui 為 Partial）。範圍僅 panel-open render：button/input "
         "gesture 路徑未 exercised，gesture-bound effects 只記錄不觸發。"
         "`compat/trace-baseline.json` 為 committed baseline；corpus "
         "source、verdict 或 dynamic trace 漂移 gate 失敗。"
         if zh else
         "`scripts/mod-compat.py trace --bin <herdr-rtui>` panel-opens "
         "each shipped corpus mod in one isolated headless instance "
         "(no live hc, live:false), recording wire rows, unsupported "
         "nodes, ignored_effects and errors; a static scan records "
         "herdr.* APIs and builder node kinds. The verdict is computed "
         "from trace + registry + vocabulary by stated rules "
         "(Full > Compatible > Partial > Unsupported; "
         "approximated/untested caps Compatible; unknown/unsupported "
         "API, rtui-only API off-rtui, unsupported node caps Partial; "
         "panel error is Unsupported on webview/universal, Partial on "
         "rtui). Scope is panel-open render only: button/input gesture "
         "paths are not exercised and gesture-bound effects are "
         "recorded, never fired. `compat/trace-baseline.json` is the "
         "committed baseline; corpus source, verdict or dynamic trace "
         "drift fails the gate."),
        "",
        ("Static verdict（refs #772）：binary 內建同一套 static scan + "
         "規則（registry/vocabulary 由本 script generate 成 Rust "
         "tables，drift gate 失敗），不執行 mod code，labelled static、"
         "上限 Compatible、永遠不是 Full，reasons 逐項命名；"
         "panel.html 無 declarative fallback 時 webview/universal "
         "上限 Partial（webview-only）；manifest 壞掉或 entry 缺失 = "
         "無 verdict + error 命名。顯示位置：TUI picker 的 "
         "`uni:Compatible`/`uni:Partial`/`uni:—`、`--list-mods`、"
         "`--install-mod` review（validation 執行 candidate 之前）、"
         "`--check`（resolved mod + reasons）、headless `mods[]` 的 "
         "`verdict {rtui,webview,universal,scope:\"static\",reasons}`、"
         "VS Code Mods tree description/tooltip。Project mod 在 trust "
         "之前也以 static read 計算，trust 仍排前面且 gate 執行。"
         "Corpus gate：shipped mods 的 static verdict 對照本 baseline，"
         "差異只准 named dynamic reasons（trace Full vs static cap、"
         "panel error、no wire rows、unsupported wire nodes）。"
         if zh else
         "Static verdict (refs #772): the binary carries the same "
         "static scan + rules (registry/vocabulary generated into "
         "Rust tables by this script, drift fails the gate), runs "
         "no mod code, is labelled static, capped at Compatible, "
         "never Full, with reasons named; panel.html without a "
         "declarative fallback caps webview/universal Partial "
         "(webview-only); a broken manifest or missing entry is "
         "no verdict plus the error named. Shown in the TUI picker "
         "(`uni:Compatible`/`uni:Partial`/`uni:—`), `--list-mods`, "
         "the `--install-mod` review (before validation executes "
         "the candidate), `--check` (resolved mod + reasons), "
         "headless `mods[]` as `verdict {rtui,webview,universal,"
         "scope:\"static\",reasons}`, and the VS Code Mods tree "
         "description/tooltip. Project mods verdict from the "
         "static read before trust; trust stays first and gates "
         "execution. Corpus gate: shipped mods' static verdicts "
         "vs this baseline, differences only by named dynamic "
         "reasons (trace Full vs static cap, panel error, no wire "
         "rows, unsupported wire nodes)."),
        "",
        "| mod | rtui | webview | universal | wire rows | unsupported | error |",
        "|---|---|---|---|---|---|---|",
    ]
    for name in sorted(base["mods"]):
        m = base["mods"][name]
        v = m["verdict"]
        lines.append(
            f"| {name} | {v['rtui']} | {v['webview']} | "
            f"{v['universal']} | {', '.join(m['wire_rows'])} | "
            f"{', '.join(m['unsupported_nodes'])} | "
            f"{(m['error'] or '').replace('|', chr(92) + '|')} |")
    lines += [
        "",
        ("UNVERIFIED：live hc、GUI/WebView 實際渲染、gesture/action/input "
         "路徑、upstream shipped corpus（不在 tree）。"
         if zh else
         "UNVERIFIED: live hc, actual GUI/WebView rendering, "
         "gesture/action/input paths, upstream shipped corpus "
         "(not in tree)."),
        "",
    ]
    return "\n".join(lines)

def cmd_trace(args):
    fresh = build_trace_baseline(args.bin)
    if args.check:
        if not os.path.exists(TRACE_JSON):
            print("trace check FAILED: compat/trace-baseline.json "
                  "missing")
            return 1
        base = json.load(open(TRACE_JSON))
        if fresh == base:
            print(f"trace check ok: {len(fresh['mods'])} mods, "
                  f"universal {fresh['counts']['universal']}")
            return 0
        print("trace check FAILED: dynamic drift vs "
              "compat/trace-baseline.json")
        for name in sorted(set(fresh["mods"]) | set(base["mods"])):
            if fresh["mods"].get(name) != base["mods"].get(name):
                print(f"  {name}: baseline "
                      f"{base['mods'].get(name, {}).get('verdict')} "
                      f"wire={base['mods'].get(name, {}).get('wire_rows')} "
                      f"error={base['mods'].get(name, {}).get('error')!r} "
                      f"-> fresh "
                      f"{fresh['mods'].get(name, {}).get('verdict')} "
                      f"wire={fresh['mods'].get(name, {}).get('wire_rows')} "
                      f"error={fresh['mods'].get(name, {}).get('error')!r}")
        return 1
    with open(TRACE_JSON, "w") as f:
        json.dump(fresh, f, indent=1, sort_keys=True)
        f.write("\n")
    print(f"wrote compat/trace-baseline.json: {len(fresh['mods'])} "
          f"mods, universal {fresh['counts']['universal']}")
    return cmd_generate(args)

# ---------- golden ----------

def run_one(bin_path, mod_js, mode, env, timeout=30):
    cmd = [bin_path, mode, "--no-config", "--mod", mod_js]
    if mode in ("--check", "--snapshot"):
        cmd.insert(2, "--demo")
    try:
        p = subprocess.run(cmd, capture_output=True, text=True,
                           env=env, timeout=timeout)
        tail = (p.stdout + p.stderr).strip().splitlines()
        return f"rc{p.returncode}" + (f": {tail[-1][:100]}" if p.returncode and tail else "")
    except subprocess.TimeoutExpired:
        return "timeout"

def cmd_golden(args):
    commit = subprocess.run(["git", "-C", args.upstream, "rev-parse", "HEAD"],
                            capture_output=True, text=True).stdout.strip()
    version = subprocess.run([args.bin, "--version"], capture_output=True,
                             text=True).stdout.strip()
    mods_dir = os.path.join(args.upstream, "defaults/mods")
    results = {}
    with tempfile.TemporaryDirectory() as home:
        env = dict(os.environ, HOME=home,
                   XDG_CONFIG_HOME=os.path.join(home, "config"),
                   XDG_STATE_HOME=os.path.join(home, "state"),
                   XDG_RUNTIME_DIR=os.path.join(home, "run"))
        os.makedirs(env["XDG_RUNTIME_DIR"], exist_ok=True)
        for name in sorted(os.listdir(mods_dir)):
            main = os.path.join(mods_dir, name, "main.js")
            if not os.path.exists(main):
                continue
            results[name] = {
                "check": run_one(args.bin, main, "--check", env),
                "snapshot": run_one(args.bin, main, "--snapshot", env),
            }
            print(name, results[name])
    data = {"binary": version, "upstream_commit": commit,
            "real_hc": None, "mods": results}
    if args.hc:
        data["real_hc"] = golden_real_hc(args, results)
    with open(GOLDEN_JSON, "w") as f:
        json.dump(data, f, indent=1); f.write("\n")
    print("wrote compat/golden.json")
    return cmd_generate(args)

def golden_real_hc(args, results):
    """Live PTY run per mod against isolated real hc; records whether
    the TUI stayed up with the mod pane (no crash) for ~3s each."""
    import pty, select, time, fcntl, termios, struct
    root = tempfile.mkdtemp(prefix="golden-hc-")
    for d in ("home", "config", "state", "run", "bin"):
        os.makedirs(os.path.join(root, d))
    for n in ("herdr-core", "hc"):
        os.symlink(os.path.abspath(args.hc), os.path.join(root, "bin", n))
    env = dict(os.environ, HOME=f"{root}/home",
               XDG_CONFIG_HOME=f"{root}/config",
               XDG_STATE_HOME=f"{root}/state",
               XDG_RUNTIME_DIR=f"{root}/run", HC_SESSION="golden",
               PATH=f"{root}/bin:" + os.environ["PATH"],
               TERM="xterm-256color")
    env.pop("HC_SOCKET", None)
    subprocess.run([args.hc, "run", "--bg", "--name", "shell", "sh"],
                   env=env, capture_output=True, timeout=30)
    mods_dir = os.path.join(args.upstream, "defaults/mods")
    for name in sorted(results):
        main = os.path.join(mods_dir, name, "main.js")
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ,
                    struct.pack("HHHH", 40, 140, 0, 0))
        p = subprocess.Popen([args.bin, "--mod", main], env=env,
                             stdin=slave, stdout=slave, stderr=slave,
                             close_fds=True)
        os.close(slave)
        buf, start = b"", time.time()
        while time.time() - start < 3:
            r, _, _ = select.select([master], [], [], 0.3)
            if r:
                try:
                    data = os.read(master, 65536)
                except OSError:
                    break
                if not data:
                    break
                buf += data
            if p.poll() is not None:
                break
        alive = p.poll() is None
        live = b"hc live" in buf or b"live" in buf.lower()
        results[name]["real_hc"] = (
            "alive+live" if alive and live else
            "alive" if alive else f"exited rc{p.returncode}")
        print(name, results[name]["real_hc"])
        if alive:
            try:
                os.write(master, b"\x02q"); p.wait(timeout=5)
            except Exception:
                p.kill()
        os.close(master)
    subprocess.run([args.hc, "server", "stop"], env=env,
                   capture_output=True, timeout=15)
    return f"isolated session, {len(results)} mods, 3s PTY each"

def main():
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest="cmd", required=True)
    u = sub.add_parser("update"); u.add_argument("--upstream", required=True)
    sub.add_parser("generate")
    sub.add_parser("check")
    sub.add_parser("baseline")
    g = sub.add_parser("golden")
    g.add_argument("--upstream", required=True)
    g.add_argument("--bin", required=True)
    g.add_argument("--hc")
    tr = sub.add_parser("trace")
    tr.add_argument("--bin", required=True)
    tr.add_argument("--check", action="store_true")
    mf = sub.add_parser("manifest"); mf.add_argument("dir")
    args = ap.parse_args()
    fn = {"update": cmd_update, "generate": cmd_generate,
          "check": cmd_check, "golden": cmd_golden,
          "baseline": cmd_baseline, "trace": cmd_trace,
          "manifest": cmd_manifest}[args.cmd]
    sys.exit(fn(args) or 0)

if __name__ == "__main__":
    main()
