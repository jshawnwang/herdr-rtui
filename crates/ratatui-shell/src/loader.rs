//! Mod loading + hot reload (mtime polling; no watcher daemon, no
//! extra dependency — cheap on small machines).
//!
//! MOD FORMAT — `mod.js` is a real ES module, evaluated by QuickJS
//! (rquickjs, default feature), default-exporting a UI tree:
//!
//! ```js
//! import { terminals, live, source } from "herdr";
//! import { v_flex, text, table, button } from "ratatui-shell";
//! import { helper } from "./helper.js"; // relative to the mod file
//!
//! const rows = terminals().map(t => [t.label, t.detail]);
//! export default v_flex([
//!   text(live() ? "live" : "demo: " + source()),
//!   table([["terminal", "detail"], ...rows]),
//!   button("Refresh", "refresh"),
//! ]);
//! ```
//!
//! Virtual modules provided by the host:
//! - `"herdr"` — named exports `terminals` / `machines` / `source` /
//!   `live` / `selected` / `focused` / `changelog` / `action` /
//!   `workdir` / `files` / `readFile` / `gitStatus` / `gitDiff`,
//!   plus a default export object with the same. They read the
//!   host's current herdr-core snapshot (`terminals()` ->
//!   `[{label, detail, address, output}, ...]`; `output` is
//!   recent output lines for `pty_pane`, `selected()` the
//!   sidebar-selected address). `changelog()` returns the
//!   embedded changelog as `[{version, date, title, body, lines,
//!   sections, current}, ...]`, newest first (see
//!   [`crate::changelog`]). `action(name, fn)` registers a named
//!   handler that a `button(label, name)` click or a mod hotkey
//!   bound to `name` dispatches to. `workdir()` / `files(dir?)` /
//!   `readFile(path)` / `gitStatus()` / `gitDiff(path?)` are
//!   read-only host bindings for the selected terminal's working
//!   directory (process cwd when the record has no cwd; a
//!   labelled fixture in demo) — see [`crate::workspace`] for the
//!   path guard and caps. Compat `readTextFile(path)` resolves
//!   through the same guard; `watchFolder` stays unsupported.
//! - `"ratatui-shell"` — the builder functions (`v_flex`, `h_flex`,
//!   `div`, `text`, `paragraph`, `button`, `list`, `table`,
//!   `pty_pane`) as named
//!   exports, plus a default export object with all of them.
//! - `"gpui-kit"`, `"gpui-base"`, `"gpui"` — herdr-app compat
//!   aliases: fluent builders (`.child()`, pixel styles mapped
//!   to cells, unknown methods no-op via Proxy), `View` class,
//!   `cx` (notify/spawn/timer/sleep), gpui-base components.
//!   `"herdr"` also carries compat `agents`/`spaces`/`panes`/
//!   `props`/`theme`/`platform` mappings; unsupported host APIs
//!   throw clearly. See README compat + convert-mod sections.
//!
//! Relative imports (`./helper.js`, `../shared.js`) resolve from the
//! importing file's directory on disk. Only `.js` / `.mjs` files are
//! loaded (an extensionless specifier tries `.js`, then `.mjs`).
//! Any other bare specifier is an error naming the module. Loaded
//! files are tracked, so editing an imported helper hot-reloads the
//! mod just like editing the mod itself; the last good tree is kept
//! on any load error (unknown module, missing file, syntax error).
//!
//! Backwards compatible: builder globals (`v_flex`, …) and the
//! `herdr` global are still injected, so pre-import mods keep
//! working, and a plain JSON object as the default export also
//! works — that JSON-tree form is the only one supported with
//! `--no-default-features` (no C compiler needed then; the
//! extractor is brace-based, so no `{`/`}` in strings in that mode,
//! and imports are not available there).
//!
//! ASYNC MODS — export a render *function* instead of a tree:
//!
//! ```js
//! import { terminals } from "herdr";
//! import { v_flex, text, list } from "ratatui-shell";
//! let ticks = 0;
//! setInterval(() => { ticks++; }, 1000);
//! export default function render() {
//!   return v_flex([text("ticks: " + ticks),
//!                  list(terminals().map(t => t.label))]);
//! }
//! ```
//!
//! (`export function render() { ... }` works too, and `render` may
//! be `async`.) The host keeps that mod's QuickJS runtime alive:
//! module state and timers survive host refreshes (`set_data`
//! swaps the `herdr` snapshot and re-renders; it does not
//! re-evaluate the module). Timers are host-driven —
//! `setTimeout` / `setInterval` / `clearTimeout` /
//! `clearInterval`, plus a `sleep(ms)` helper (global, and a
//! `"ratatui-shell"` export) — and only fire when the host ticks
//! ([`ModWatcher::tick`] / `poll`, which the TUI loop calls every
//! frame). Promise/microtask jobs are pumped on the same tick, so
//! top-level `await sleep(100)` and `await` in timer callbacks /
//! async `render` work: the mod shows a `mod loading…` placeholder
//! until it first settles. Bounds: at most 64 live timers per mod,
//! `setInterval` is clamped to at least 50 ms, missed interval
//! beats are skipped (no catch-up burst), at most 256 timer
//! firings and 1000 promise jobs per tick, and each JS entry
//! (load / tick / render) is interrupt-bounded so a runaway
//! callback cannot hang the host. A timer or render error keeps
//! the last good tree and lands in `last_error`; an interval
//! whose callback throws is cancelled.
//!
//! Static-tree mods keep the old semantics: `set_data`
//! re-evaluates the whole module graph in a fresh runtime, so
//! their tree always reflects the latest snapshot (and any timers
//! a static mod sets are discarded on refresh — use a render
//! function for stateful/async mods). Hot reload always starts a
//! fresh runtime, resetting state and timers. One-shot loads
//! (`--check` / `--snapshot`) evaluate once and never wait for
//! timers: a render-function mod shows its first render, a mod
//! still awaiting a timer shows the loading placeholder.

use crate::{HerdrData, UiNode};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
#[cfg(feature = "quickjs")]
use std::time::Instant;

/// How a loaded mod produces its tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModKind {
    /// Default export is a tree. Host refresh re-evaluates the
    /// module so the tree reflects the latest snapshot.
    Static,
    /// Default (or named `render`) export is a function. The
    /// runtime stays alive; state/timers survive refresh, and
    /// the host re-renders on timer ticks and data changes.
    Render,
    /// Module is still evaluating (top-level `await` on a timer).
    /// A loading placeholder is shown until it settles.
    Pending,
}

/// A loaded mod: tree + hot-reload deps + (QuickJS builds) the
/// live session, kept so timers/state survive between ticks.
struct LoadedMod {
    node: UiNode,
    deps: Vec<PathBuf>,
    kind: ModKind,
    /// Mod-registered hotkeys: (key spec, action name). From
    /// `export const hotkeys = { "prefix+q": "quit", ... }`
    /// and/or `herdr.hotkey(key, action)` calls during load.
    hotkeys: Vec<(String, String)>,
    #[cfg(feature = "quickjs")]
    session: Option<ModSession>,
    /// Vendored semantic adapter session (refs #193 PR3),
    /// present only on the explicit opt-in path.
    semantic: Option<crate::SemanticMod>,
    adapter_warnings: Vec<String>,
}

impl LoadedMod {
    fn statik(node: UiNode, deps: Vec<PathBuf>) -> Self {
        LoadedMod {
            node,
            deps,
            kind: ModKind::Static,
            hotkeys: Vec::new(),
            #[cfg(feature = "quickjs")]
            session: None,
            semantic: None,
            adapter_warnings: Vec::new(),
        }
    }
}

pub fn parse_mod_source(src: &str) -> Result<UiNode, String> {
    parse_mod_source_with(src, &HerdrData::default())
}

/// Like [`parse_mod_source`], with `data` exposed to JS mods via the
/// `"herdr"` module and the `herdr` global. JSON-tree mods ignore
/// it, so the `--no-default-features` path keeps working unchanged.
/// Relative imports in a bare source string resolve against the
/// current directory; prefer [`load_mod_with`] for file mods.
pub fn parse_mod_source_with(src: &str, data: &HerdrData) -> Result<UiNode, String> {
    parse_tracked(src, data, None).map(|(node, _deps)| node)
}

/// Parse and also return every file the module graph loaded
/// (entry file first, then relative imports), for hot reload.
fn parse_tracked(
    src: &str,
    data: &HerdrData,
    entry: Option<&Path>,
) -> Result<(UiNode, Vec<PathBuf>), String> {
    // One-shot: the session (if any) is dropped, so timers never
    // fire and nothing waits — --check / --snapshot stay prompt.
    load_session_tracked(src, data, entry).map(|loaded| (loaded.node, loaded.deps))
}

fn load_session_tracked(
    src: &str,
    data: &HerdrData,
    entry: Option<&Path>,
) -> Result<LoadedMod, String> {
    load_session_tracked_requests(src, data, entry, false)
}

/// `host_requests`: a real dispatcher will drain async host
/// requests (TUI). False for --check/--snapshot/one-shot, so
/// `herdr.hc` rejects clearly there instead of hanging.
fn load_session_tracked_requests(
    src: &str,
    data: &HerdrData,
    entry: Option<&Path>,
    host_requests: bool,
) -> Result<LoadedMod, String> {
    load_session_tracked_with_adapter(
        src,
        data,
        entry,
        crate::semantic_adapter_enabled(),
        host_requests,
    )
}

fn load_session_tracked_with_adapter(
    src: &str,
    data: &HerdrData,
    entry: Option<&Path>,
    semantic_adapter: bool,
    host_requests: bool,
) -> Result<LoadedMod, String> {
    if src.len() > MAX_MOD_SOURCE {
        return Err(format!(
            "mod: source over {MAX_MOD_SOURCE} bytes (rejected, #82)"
        ));
    }
    if semantic_adapter {
        // Explicit opt-in only (HERDR_RTUI_SEMANTIC_ADAPTER=1):
        // run through vendored herdr-shell semantic seam and
        // materialize to UiNode. Unsupported mods error here;
        // no silent fallback to the compat loader, so evidence
        // about the seam cannot be faked by the old path.
        let name = entry
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "mod.js".to_string());
        let semantic = crate::SemanticMod::load(&name, src)?;
        let mut warnings = semantic.warnings().to_vec();
        warnings.push(
            "semantic adapter: HerdrData refresh, timers, hotkeys, and host effects are not wired in PR3"
                .to_string(),
        );
        return Ok(LoadedMod {
            node: semantic.node().clone(),
            deps: entry_deps(entry),
            kind: ModKind::Render,
            hotkeys: Vec::new(),
            #[cfg(feature = "quickjs")]
            session: None,
            semantic: Some(semantic),
            adapter_warnings: warnings,
        });
    }
    #[cfg(feature = "quickjs")]
    match ModSession::load(src, data, entry, host_requests) {
        Ok(loaded) => return Ok(loaded),
        Err(js_err) => {
            // Import-using and async/render-function mods get the
            // JS/module error as-is: the JSON-tree fallback would
            // only mask it. Plain mods still fall back, keeping
            // the JS error visible if the fallback fails too.
            if has_imports(src) || looks_like_js_program(src) {
                return Err(js_err);
            }
            return parse_json_tree(src)
                .map(|node| LoadedMod::statik(node, entry_deps(entry)))
                .map_err(|json_err| format!("{js_err}; fallback: {json_err}"));
        }
    }
    #[cfg(not(feature = "quickjs"))]
    {
        let _ = data;
        if has_imports(src) {
            return Err(
                "mod: import syntax needs the quickjs feature; \
                 this build only supports JSON-tree mods"
                    .into(),
            );
        }
        parse_json_tree(src).map(|node| LoadedMod::statik(node, entry_deps(entry)))
    }
}

/// Cheap scan for JS-program mods (render functions, timers,
/// top-level await). Only used to decide error reporting, never
/// to decide whether code runs — QuickJS parses the real thing.
#[cfg(feature = "quickjs")]
fn looks_like_js_program(src: &str) -> bool {
    if src.contains("setTimeout(")
        || src.contains("setInterval(")
        || src.contains("export default ()")
        || src.contains("export default async")
    {
        return true;
    }
    src.lines().any(|line| {
        let t = line.trim_start();
        false
            || t.starts_with("export default function")
            || t.starts_with("export default async")
            || t.starts_with("export function render")
            || t.starts_with("export async function render")
            || t.starts_with("await ")
    })
}

fn entry_deps(entry: Option<&Path>) -> Vec<PathBuf> {
    entry.map(|p| vec![p.to_path_buf()]).unwrap_or_default()
}

/// Cheap scan for import statements (static or dynamic). Only used
/// to decide error reporting / the no-quickjs message, never to
/// decide whether code runs — QuickJS parses the real thing.
fn has_imports(src: &str) -> bool {
    src.lines().any(|line| {
        let t = line.trim_start();
        t.starts_with("import ")
            || t.starts_with("import{")
            || t.starts_with("import\"")
            || t.starts_with("import'")
            || t.starts_with("import(")
            || t.starts_with("export ") && t.contains(" from ")
    })
}

fn parse_json_tree(src: &str) -> Result<UiNode, String> {
    let start = src.find('{').ok_or("mod: no JSON object found")?;
    let end = src.rfind('}').ok_or("mod: no closing } found")?;
    if end <= start {
        return Err("mod: malformed object".into());
    }
    let node: UiNode = serde_json::from_str(&src[start..=end])
        .map_err(|e| format!("mod: invalid tree JSON: {e}"))?;
    node.validate()?;
    Ok(node)
}

/// Builder + `herdr` globals and the gpui-shell compatibility
/// layer, injected before the mod runs. Builders return fluent
/// Proxy-wrapped node objects in exactly the [`UiNode`] JSON
/// shape: the rtui call style (`v_flex([children], {gap: 1})`)
/// and the herdr-app/gpui fluent style (`v_flex().gap(12)
/// .child("text")`, verified against herdrdev/herdr-app
/// `api/gpui-kit.d.ts` + `defaults/mods/toast/main.js`) both
/// work, and can be mixed. Pixel lengths map to cells
/// (~8 px per cell horizontally; tailwind suffixes are 4 px
/// units, so `gap_2` = 8 px = 1 cell). Known style methods with
/// no cell equivalent are no-ops; *unknown* methods are also
/// no-ops returning the element (Proxy), so a herdr-app mod
/// degrades instead of crashing — the `convert-mod` tool lists
/// what was approximated / not supported. The virtual modules
/// delegate to these globals.
#[cfg(feature = "quickjs")]
const PRELUDE: &str = r##"
globalThis.__rtui_click_handlers = new Map();
globalThis.__rtui_click_seq = 0;
globalThis.__rtui_dirty = false;
globalThis.__rtui_shared = new Map();
globalThis.__rtui_effects = [];
globalThis.__rtui_gesture = false;
globalThis.__rtui_overlay_seq = 0;
// Async host requests (herdr.hc): JS mints an id, parks the
// promise here, queues [id, op, paramsJson] for the host to
// drain (ModWatcher::take_requests); the host settles via
// __rtui_deliver after off-thread execution. Not
// gesture-bound (fan-out happens in async continuations);
// the pending cap + host-side allowlist/caps are the bound.
// __rtui_host_requests is set by the host only when a real
// dispatcher will drain the queue (TUI); in
// --check/--snapshot/demo it stays false and bindings
// reject clearly instead of hanging.
globalThis.__rtui_pending = new Map();
globalThis.__rtui_requests = [];
globalThis.__rtui_request_seq = 0;
globalThis.__rtui_host_requests = false;
globalThis.__rtui_host_request = (op, paramsJson) => {
  if (globalThis.__rtui_pending.size >= 64)
    return Promise.reject(new Error(
      "herdr." + op + ": too many host requests outstanding (max 64)"));
  const id = ++globalThis.__rtui_request_seq;
  return new Promise((resolve, reject) => {
    globalThis.__rtui_pending.set(id, { resolve, reject });
    globalThis.__rtui_requests.push([id, String(op), String(paramsJson)]);
  });
};
// Settle one pending request. Unknown id (stale session,
// already settled, cancelled) is a no-op returning false.
globalThis.__rtui_deliver = (id, ok, json) => {
  const entry = globalThis.__rtui_pending.get(id);
  if (!entry) return false;
  globalThis.__rtui_pending.delete(id);
  globalThis.__rtui_dirty = true;
  if (ok) {
    try { entry.resolve(JSON.parse(json)); }
    catch (e) { entry.reject(e); }
  } else {
    entry.reject(new Error(String(json)));
  }
  return true;
};
// Child sessions (herdr.child, refs #812): JS mints a
// child id, parks its handlers here, and queues
// childSpawn/Write/Close/Kill host requests; the host
// streams events back via __rtui_child_event. Exit is
// delivered exactly once and removes the entry.
globalThis.__rtui_children = new Map();
globalThis.__rtui_child_seq = 0;
globalThis.__rtui_child_event = (id, kind, payloadJson) => {
  const entry = globalThis.__rtui_children.get(id);
  if (!entry) return "\u0000unknown";
  let payload;
  try { payload = JSON.parse(payloadJson); }
  catch (e) { return "herdr.child: bad event payload: " + e; }
  globalThis.__rtui_dirty = true;
  try {
    if (kind === "line") { if (entry.onLine) entry.onLine(payload); }
    else if (kind === "stderr") {
      if (entry.onStderr) entry.onStderr(payload);
    } else if (kind === "exit") {
      globalThis.__rtui_children.delete(id);
      entry.exited = true;
      if (entry.onExit) entry.onExit(payload);
    }
  } catch (e) {
    return String(e) + ((e && e.stack) ? "\n" + e.stack : "");
  }
  return "";
};
globalThis.platform = "rtui";
// herdr-app mods use web-style localStorage for small UI state
// (pins, folded groups, panel choices). In-memory per mod
// session: reads/writes work, nothing persists across restarts
// (documented compat limit; converter flags it approximated).
if (typeof globalThis.localStorage === "undefined") {
  const store = new Map();
  globalThis.localStorage = {
    getItem: (k) => (store.has(String(k)) ? store.get(String(k)) : null),
    setItem: (k, v) => { store.set(String(k), String(v)); },
    removeItem: (k) => { store.delete(String(k)); },
    clear: () => { store.clear(); },
    key: (i) => [...store.keys()][i] ?? null,
    get length() { return store.size; },
  };
}
(() => {
  const px = (v) => {
    if (typeof v === "string") {
      const n = parseFloat(v);
      if (!Number.isFinite(n)) return 0;
      return v.includes("rem") ? n * 16 : n;
    }
    const n = Number(v);
    return Number.isFinite(n) ? n : 0;
  };
  // ~8px per terminal cell; at least 1 cell for a positive length.
  const cells = (v) => { const p = px(v); return p <= 0 ? 0 : Math.max(1, Math.round(p / 8)); };
  const tailwindPx = (suffix) => {
    if (suffix === "px") return 1;
    if (suffix === "full" || suffix === "auto") return 0;
    const n = parseFloat(String(suffix).replace("p", "."));
    return Number.isFinite(n) ? n * 4 : 0;
  };
  const inherit = (t, child) => {
    if (child && typeof child === "object") {
      for (const k of ["fg", "bg", "bold", "dim", "italic", "underline"])
        if (t[k] !== undefined && child[k] === undefined) child[k] = t[k];
    }
    return child;
  };
  const normalize = (c) => {
    if (c === null || c === undefined || c === false) return null;
    if (typeof c === "string" || typeof c === "number" || c === true)
      return { type: "text", text: String(c === true ? "" : c) };
    if (Array.isArray(c)) return c.map(normalize).filter(Boolean);
    if (c && c.type) return c;
    if (c && c.__rtui_entity) return normalize(c.instance.render(globalThis.__rtui_cx));
    if (c && typeof c.render === "function")
      return normalize(c.render(globalThis.__rtui_cx));
    return c;
  };
  const addChild = (t, c) => {
    const n = normalize(c);
    if (n === null) return;
    if (Array.isArray(n)) { n.forEach((x) => addChild(t, x)); return; }
    if (t.type === "button" && n.type === "text"
        && !(t.children || []).some((c) => c.type === "svg" || c.type === "image")) {
      // Plain text label accumulates in order (#429):
      // Button.child("Report issue") shows the text.
      // Once an svg/image child exists, children are kept as
      // nodes in order instead (refs #465) so the image can
      // render in its reserved cells, not merged into the label.
      const part = String(n.text ?? "").trim();
      if (part) t.text = t.text ? t.text + " " + part : part;
      return;
    }
    if (!Array.isArray(t.children)) t.children = [];
    // Consecutive paint_path siblings overlay in one canvas
    // node (#172): upstream paints face + hands into the same
    // element; stacking them as separate flex rows would
    // misplace every part after the first. Percent paths
    // share the 100x100 viewport, so they align exactly; px
    // paths keep their own bbox viewport inside the shared
    // box (relative position approximate — documented limit).
    const last = t.children[t.children.length - 1];
    if (n.__rtui_paint && last && last.__rtui_paint
        && Array.isArray(last.shapes) && Array.isArray(n.shapes)) {
      last.shapes = last.shapes.concat(n.shapes).slice(0, 512);
      return;
    }
    t.children.push(inherit(t, n));
  };
  const styleKids = (t) => {
    for (const c of t.children || []) inherit(t, c);
  };
  // Image click regions (refs #573, rtui extension):
  // [{id, action, x, y, w, h, active}] normalized 0..1
  // over the picture content. action is a handler name
  // or a function (registered like .on_click(fn)).
  // Invalid entries drop here; the host validates caps.
  const normRegions = (list) => (Array.isArray(list) ? list : [])
    .slice(0, 256)
    .map((r) => {
      if (!r || typeof r !== "object") return null;
      let action = r.action ?? r.on_click;
      if (typeof action === "function") {
        const id = "compat-click-" + (++globalThis.__rtui_click_seq);
        globalThis.__rtui_click_handlers.set(id, action);
        action = id;
      }
      const num = (v) => {
        const n = Number(v);
        return Number.isFinite(n) ? n : NaN;
      };
      const out = { id: String(r.id ?? ""), action: String(action ?? ""),
        x: num(r.x), y: num(r.y), w: num(r.w), h: num(r.h),
        active: !!r.active };
      return out.action && out.w > 0 && out.h > 0
        && [out.x, out.y, out.w, out.h].every(Number.isFinite)
        ? out : null;
    })
    .filter(Boolean);
  // Flowchart nodes/edges (refs #690, rtui extension):
  // declarative data, host paints cells. Node action is
  // a handler name or a function (registered like
  // .on_click(fn)); shape:"diamond" = decision.
  const normFlowNodes = (list) => (Array.isArray(list) ? list : [])
    .slice(0, 256)
    .map((n) => {
      if (!n || typeof n !== "object") return null;
      let action = n.action ?? n.on_click;
      if (typeof action === "function") {
        const id = "compat-click-" + (++globalThis.__rtui_click_seq);
        globalThis.__rtui_click_handlers.set(id, action);
        action = id;
      }
      const out = { id: String(n.id ?? ""), label: String(n.label ?? n.id ?? ""),
        summary: String(n.summary ?? ""), status: String(n.status ?? ""),
        decision: !!(n.decision || n.shape === "diamond"),
        monitor: !!n.monitor, selected: !!(n.selected || n.active),
        current: !!(n.current || n.running) };
      if (action !== undefined && action !== null && String(action))
        out.action = String(action);
      return out;
    })
    .filter(Boolean);
  const normFlowEdges = (list) => (Array.isArray(list) ? list : [])
    .slice(0, 1024)
    .map((e) => (e && typeof e === "object")
      ? { from: String(e.from ?? ""), to: String(e.to ?? ""),
          label: String(e.label ?? ""), status: String(e.status ?? "") }
      : null)
    .filter((e) => e && e.from && e.to);
  const METHODS = {
    child: (t, c) => addChild(t, c),
    children: (t, cs) => { for (const c of cs || []) addChild(t, c); },
    when: (t, cond, fn) => {
      if (!cond || typeof fn !== "function") return;
      const el = fluent(t);
      const r = fn(el);
      // Upstream form returns the element itself (already
      // mutated through el); real mods also return the
      // children to add — an array, one element, or text
      // (.when(cond, () => [div()...])). Honor that return
      // instead of dropping it (empty bordered boxes);
      // returning el/t must not nest the node in itself.
      if (r !== undefined && r !== null && r !== false
          && r !== el && r !== t) addChild(t, r);
    },
    content: (t, c) => addChild(t, c),
    header: (t, c) => addChild(t, c),
    footer: (t, c) => addChild(t, c),
    panel: (t, c) => addChild(t, c),
    trigger: (t, c) => addChild(t, c),
    fallback: (t, c) => addChild(t, c),
    id: (t, v) => { t.id = String(v); },
    key: () => {},
    gap: (t, v) => { t.gap = cells(v); },
    p: (t, v) => { t.padding = cells(v); },
    px: (t, v) => { t.padding = Math.max(t.padding || 0, cells(v)); },
    py: (t, v) => { t.padding = Math.max(t.padding || 0, Math.min(1, cells(v))); },
    pt: (t, v) => { t.padding = Math.max(t.padding || 0, Math.min(1, cells(v))); },
    pb: (t, v) => { t.padding = Math.max(t.padding || 0, Math.min(1, cells(v))); },
    pl: (t, v) => { t.padding = Math.max(t.padding || 0, cells(v)); },
    pr: (t, v) => { t.padding = Math.max(t.padding || 0, cells(v)); },
    m: () => {}, mx: () => {}, my: () => {}, mt: () => {}, mb: () => {},
    ml: () => {}, mr: () => {},
    flex_1: (t) => { t.weight = 3; },
    flex_auto: (t) => { t.weight = 1; },
    flex_initial: (t) => { t.weight = 1; },
    flex_none: (t) => { t.weight = 1; },
    flex_grow: (t, n) => { t.weight = Math.max(1, (Number(n) || 1) + 1); },
    flex_grow_0: (t) => { t.weight = 1; },
    flex_grow_1: (t) => { t.weight = 2; },
    flex_shrink: () => {}, flex_shrink_0: () => {}, flex_shrink_1: () => {},
    flex_col: (t) => { if (t.type === "div") t.type = "v_flex"; },
    flex_row: (t) => { if (t.type === "div") t.type = "h_flex"; },
    flex: () => {}, flex_wrap: () => {}, flex_nowrap: () => {},
    // .w/.h/.size on svg/image carry requested px size
    // (refs #465); every other node keeps flex weight.
    w: (t, v) => {
      if (t.type === "svg" || t.type === "image") { const p = Math.round(px(v)); if (p > 0) t.px_w = p; }
      else t.weight = Math.min(5, Math.max(1, Math.round(px(v) / 80) || 1));
    },
    h: (t, v) => {
      if (t.type === "svg" || t.type === "image") { const p = Math.round(px(v)); if (p > 0) t.px_h = p; }
      else t.weight = Math.min(5, Math.max(1, Math.round(px(v) / 80) || 1));
    },
    size: (t, v) => {
      if (t.type === "svg" || t.type === "image") {
        const p = Math.round(px(v)); if (p > 0) { t.px_w = p; t.px_h = p; }
      } else t.weight = Math.min(5, Math.max(1, Math.round(px(v) / 80) || 1));
    },
    w_full: (t) => { t.weight = 5; },
    h_full: (t) => { t.weight = 5; },
    size_full: (t) => { t.weight = 5; },
    min_w: () => {}, min_h: () => {}, max_w: () => {}, max_h: () => {},
    bg: (t, c) => { t.bg = String(c); styleKids(t); },
    text_color: (t, c) => { t.fg = String(c); styleKids(t); },
    border_color: (t, c) => { t.fg = String(c); },
    font_bold: (t) => { t.bold = true; styleKids(t); },
    font_semibold: (t) => { t.bold = true; styleKids(t); },
    font_extrabold: (t) => { t.bold = true; styleKids(t); },
    font_black: (t) => { t.bold = true; styleKids(t); },
    font_medium: () => {},
    font_normal: () => {},
    font_light: (t) => { t.dim = true; styleKids(t); },
    font_thin: (t) => { t.dim = true; styleKids(t); },
    font_extralight: (t) => { t.dim = true; styleKids(t); },
    font_family: () => {},
    font_weight: (t, n) => { if (Number(n) >= 600) { t.bold = true; styleKids(t); } },
    italic: (t) => { t.italic = true; styleKids(t); },
    underline: (t) => { t.underline = true; styleKids(t); },
    text_size: (t, n) => {
      const s = px(n);
      if (s >= 16) { t.bold = true; styleKids(t); }
      else if (s > 0 && s <= 11) { t.dim = true; styleKids(t); }
    },
    text_xs: (t) => { t.dim = true; styleKids(t); },
    text_sm: () => {}, text_base: () => {},
    text_lg: (t) => { t.bold = true; styleKids(t); },
    text_xl: (t) => { t.bold = true; styleKids(t); },
    border: (t) => { if (t.title === undefined) t.title = ""; },
    // Toggle/panel state (refs #571): selected/checked mark
    // the node active so the host paints it highlighted at
    // rest (bold alone was too quiet to read as "current").
    selected: (t, v) => { t.active = v === undefined || !!v;
      if (t.active) { t.bold = true; styleKids(t); } },
    checked: (t, v) => { t.active = v === undefined || !!v;
      if (t.active) { t.bold = true; styleKids(t); } },
    disabled: (t, v) => { t.disabled = v === undefined || !!v;
      if (t.disabled) { t.dim = true; styleKids(t); } },
    // Bracket-free clickable word (refs #742): .plain()
    // before or after .on_click(fn) — the flag rides the
    // node through the div->button conversion. Also
    // button(label, fn, {plain: true}) / JSON "plain": true.
    plain: (t, v) => { t.plain = v === undefined || !!v; },
    // Roam UiNode protocol (refs #832, rtui extension):
    // semantic tone + declared action descriptor
    // {id,label,role,effect,confirm}; the daemon checks
    // role/effect before any handler runs guest-side.
    tone: (t, v) => { t.tone = String(v); },
    action: (t, a) => {
      if (a && typeof a === "object") {
        t.action = { role: "participant", effect: "mod", ...a };
        if (t.action.id) t.on_click = String(t.action.id);
      }
    },
    on_click: (t, fn) => {
      if (typeof fn === "string") { t.on_click = fn; return; }
      if (typeof fn === "function") {
        const id = "compat-click-" + (++globalThis.__rtui_click_seq);
        globalThis.__rtui_click_handlers.set(id, fn);
        t.on_click = id;
        if (t.type === "div" || t.type === "v_flex" || t.type === "h_flex") {
          // Clickable container: render as a button row carrying
          // its text. The copied first text child is removed,
          // else render paints label + child = "details details"
          // (refs #742 real-frame catch); other children stay.
          const kids = t.children || [];
          const firstText = kids.find((c) => c.type === "text");
          if (!t.text && firstText) {
            t.text = firstText.text;
            t.children = kids.filter((c) => c !== firstText);
          }
          t.type = "button";
        }
      }
    },
    // div().paint_path(path, bg): append the captured canvas
    // node as a child (#172; window.paint_path is the usual form).
    paint_path: (t, path, bg) => {
      if (typeof globalThis.__rtui_paint_path === "function") {
        addChild(t, globalThis.__rtui_paint_path(path, bg));
      }
    },
    // Known gpui methods with no cell equivalent: deliberate
    // no-ops (the converter lists them as approximated / not
    // supported). Handlers other than on_click are not called.
    // .hover(|s| ...): run the closure once on a style-only
    // node, capture fg/bg/bold/dim/italic/underline/opacity
    // (B1); host paints it while pointer is over the node.
    // Closure errors / unsupported style methods swallow.
    hover: (t, fn) => {
      if (typeof fn !== "function") return;
      const s = {};
      try { fn(fluent(s)); } catch (_e) { /* style-only */ }
      const h = {};
      for (const k of ["fg", "bg", "bold", "dim", "italic",
                       "underline", "opacity"])
        if (s[k] !== undefined) h[k] = s[k];
      t.hover = h;
    },
    // .cursor_pointer(): C2 hover-highlight affordance.
    cursor_pointer: (t) => { t.cursor_pointer = true; },
    // .regions([...]) / .click_regions([...]): image
    // click regions (refs #573); see normRegions.
    regions: (t, list) => { t.click_regions = normRegions(list); },
    click_regions: (t, list) => { t.click_regions = normRegions(list); },
    // .active(|s| ...) is gpui's pressed pseudo-class: capture
    // the style like .hover (refs #571). .active(true/false)
    // marks toggle/panel state, same as button(..., {active}).
    active: (t, v) => {
      if (typeof v === "function") {
        const st = {};
        try { v(fluent(st)); } catch (_e) { /* style-only */ }
        const h = {};
        for (const k of ["fg", "bg", "bold", "dim", "italic",
                         "underline", "opacity"])
          if (st[k] !== undefined) h[k] = st[k];
        t.pressed_style = h;
      } else {
        t.active = v === undefined || !!v;
      }
    },
    focus: () => {},
    on_mouse_down: () => {}, on_mouse_up: () => {},
    on_mouse_down_out: () => {}, on_mouse_move: () => {},
    on_key_down: () => {}, on_key_up: () => {},
    on_scroll_wheel: () => {}, on_hover: () => {},
    tooltip: () => {}, truncate: () => {},
    overflow_hidden: () => {}, overflow_scroll: () => {},
    overflow_x_scroll: () => {}, overflow_y_scroll: () => {},
    items_center: () => {}, items_start: () => {}, items_end: () => {},
    items_baseline: () => {}, items_stretch: () => {},
    justify_center: () => {}, justify_start: () => {},
    justify_end: () => {}, justify_between: () => {},
    justify_around: () => {}, justify_evenly: () => {},
    relative: () => {}, absolute: () => {}, inset_0: () => {},
    // .opacity(x): stored, render blends fg toward bg /
    // backdrop + dim fallback, multiplies down subtree.
    opacity: (t, v) => {
      const n = Number(v);
      if (Number.isFinite(n)) t.opacity = Math.min(1, Math.max(0, n));
    },
    shadow: () => {}, shadow_sm: () => {},
    shadow_md: () => {}, shadow_lg: () => {},
    track_focus: () => {}, tab_index: () => {},
    role: () => {}, aria_label: () => {},
    visible: () => {}, invisible: () => {},
  };
  const fluent = (node) => {
    const p = new Proxy(node, {
      get(t, prop) {
        if (typeof prop !== "string") return undefined;
        // Method names win over same-named fields (.children()
        // vs the children array); data fields keep working.
        if (METHODS[prop] && !["type","text","title","gap","padding",
            "weight","items","rows","lines","scroll","focused",
            "terminal","on_click","fg","bg","bold","dim","italic",
            "underline","id","shapes","height","input_id",
            "placeholder","cursor","rounded_corners"].includes(prop))
          return (...args) => { METHODS[prop](t, ...args); return p; };
        if (prop in t) return t[prop];
        if (prop === "then") return undefined;
        if (prop === "toJSON") return () => {
          const out = {};
          for (const k of Object.keys(t)) {
            const v = t[k];
            if (v === undefined || typeof v === "function") continue;
            out[k] = k === "children" && Array.isArray(v)
              ? v.map((c) => (c && typeof c === "object"
                  ? JSON.parse(JSON.stringify(c)) : c))
              : v;
          }
          return out;
        };
        if (prop === "map") return (fn) => fn(p);
        // .rounded*(): per-corner mask TL=1 TR=2 BL=4 BR=8.
        // rounded/rounded_full/lg/... = all, _t/_b/_l/_r sides,
        // _tl/_tr/_bl/_br single, *_none clears those corners,
        // .rounded(0) clears all. Borderless = ignored at
        // render (A1, no invented border).
        if (/^rounded(_|$)/.test(prop))
          return (...args) => {
            const rest = prop.slice("rounded".length).replace(/^_/, "");
            const parts = rest ? rest.split("_") : [];
            const side = { t: 3, b: 12, l: 5, r: 10,
                           tl: 1, tr: 2, bl: 4, br: 8 };
            let mask = 15;
            if (parts.length && side[parts[0]] !== undefined)
              mask = side[parts[0]];
            const none = parts.includes("none")
              || (args.length && Number(args[0]) === 0);
            const cur = t.rounded_corners ?? 0;
            t.rounded_corners = none ? (cur & ~mask) : (cur | mask);
            return p;
          };
        const tw = /^(gap|p|px|py|pt|pb|pl|pr|m|mx|my|mt|mb|ml|mr|w|h|size)_(.+)$/.exec(prop);
        if (tw && METHODS[tw[1]])
          return () => { METHODS[tw[1]](t, tailwindPx(tw[2])); return p; };
        if (/^(rounded|border|cursor|z|inset|top|bottom|left|right|leading|tracking|line_clamp|whitespace|text_align|object|grid|col|row|basis|order|self|content|place|stroke|fill|rotate|scale|translate|transition|duration|ease|delay|animate|origin|pointer|select|resize|scroll|snap|touch|will|break|hyphens|list_style|decoration|outline|ring|divide|space|gap_x|gap_y)(_|$)/.test(prop))
          return () => p;
        const m = METHODS[prop];
        if (m) return (...args) => { m(t, ...args); return p; };
        // Unknown method: no-op, keep the chain alive.
        return () => p;
      },
    });
    return p;
  };
  globalThis.__rtui_fluent = fluent;
  const kids = (children) => {
    if (children === undefined || children === null) return [];
    const arr = Array.isArray(children) ? children : [children];
    const holder = { type: "div", children: [] };
    for (const c of arr) addChild(holder, c);
    return holder.children;
  };
  const container = (kind) => (children, o = {}) => {
    if (children && typeof children === "object" && !Array.isArray(children)
        && !children.type && o && Object.keys(o).length === 0
        && ("gap" in children || "padding" in children || "title" in children
            || "weight" in children)) {
      o = children; children = [];
    }
    return fluent({ type: kind, children: kids(children), ...o });
  };
  globalThis.v_flex = container("v_flex");
  globalThis.h_flex = container("h_flex");
  globalThis.div = container("div");
  globalThis.text = (text, o = {}) => fluent({ type: "text", text: String(text ?? ""), ...o });
  globalThis.paragraph = (text, o = {}) =>
    fluent({ type: "paragraph", text: String(text ?? ""), ...o });
  // button(label, handler, {action:{id,label,role,effect,
  // confirm}, tone, id}) — descriptor opts refs #832.
  globalThis.button = (text, on_click, o = {}) => {
    const node = { type: "button", text: String(text ?? ""), ...o };
    const p = fluent(node);
    if (on_click !== undefined) p.on_click(on_click);
    if (node.action && typeof node.action === "object") {
      node.action = { role: "participant", effect: "mod",
                      label: String(text ?? ""), ...node.action };
      if (!node.action.id && node.on_click) node.action.id = node.on_click;
    }
    return p;
  };
  globalThis.list = (...args) => {
    // gpui-kit list(id, item_count, get_key, render)
    if (typeof args[3] === "function") {
      const items = [];
      const count = Math.max(0, Math.min(Number(args[1]) || 0, 500));
      for (let i = 0; i < count; i++) {
        const el = normalize(args[3](i, globalThis.__rtui_cx));
        const texts = [];
        const walk = (n) => {
          if (!n || typeof n !== "object") return;
          if (n.text) texts.push(n.text);
          (n.children || []).forEach(walk);
        };
        walk(el);
        items.push(texts.join(" ") || String(args[2] ? args[2](i) : i));
      }
      return fluent({ type: "list", items });
    }
    const [items, o = {}] = args;
    return fluent({ type: "list", items: (items || []).map(String), ...o });
  };
  globalThis.uniform_list = globalThis.list;
  globalThis.table = (rows, o = {}) =>
    fluent({ type: "table", rows: (rows || []).map((r) => r.map(String)), ...o });
  // canvas(shapes, {height, title, fg, bg}) — rtui extension,
  // NOT an upstream GPUI API (herdr-app mods draw with
  // PathBuilder/paint_path, auto-routed onto this same node
  // kind as "path" shapes, #172). Shapes use normalized
  // coords, x right / y down, 0..1: {type:"line",x1,y1,x2,y2,fg}
  // {type:"circle",cx,cy,r,fg} {type:"rect",x,y,w,h,fg}
  // {type:"points",points:[[x,y],...],fg}. Rendered as braille
  // (2x4 dots/cell); r is a fraction of the smaller dot
  // dimension so circles stay round.
  globalThis.canvas = (shapes, o = {}) =>
    fluent({ type: "canvas", shapes: Array.isArray(shapes) ? shapes : [], ...o });
  // flowchart(nodes, edges, {weight, title, ascii}) —
  // rtui extension (refs #690), NOT an upstream GPUI API:
  // declarative nodes [{id, label, summary, status:
  // ok|bad|unknown|info, decision, monitor, selected,
  // current (doing, refs #778; running alias),
  // action}] + edges [{from, to, label}], painted by the
  // host as terminal cells (layered boxes, orthogonal
  // edges, click rects, viewport follows selection; wide
  // layers pan). Host mouse pan (refs #774): drag pans,
  // wheel / Shift+wheel scroll, double-click empty
  // resets to the selection. Any node may also name
  // {wheel_up, wheel_down} mod actions for wheel notches
  // over its area (refs #774). No graphics protocol
  // needed. The same node data rides the panel wire for
  // other frontends.
  globalThis.flowchart = (nodes, edges, o = {}) => {
    const { ascii, ...rest } = o || {};
    return fluent({ type: "flowchart",
      flow_nodes: normFlowNodes(nodes),
      flow_edges: normFlowEdges(edges),
      ...(ascii ? { flow_ascii: true } : {}), ...rest });
  };
  // svg/image carry their asset path (refs #465); text is
  // the compact fallback glyph only, never the long path
  // (it ate button labels + row width, #429). svg() is a
  // theme-tinted icon mask upstream, image() full-color.
  globalThis.svg = (path, o = {}) => {
    const node = { type: "svg", src: String(path ?? ""), text: "\u25c6",
      children: [] };
    if (o && o.regions) node.click_regions = normRegions(o.regions);
    if (o && o.on_click !== undefined)
      fluent(node).on_click(o.on_click);
    return fluent(node);
  };
  // image({svg, alt, w, h, weight, regions}) = inline SVG
  // text (refs #567, rtui extension: upstream image()
  // takes an asset path only). Dynamic pictures built
  // from mod data rasterize host-side (refuse-resolvers,
  // 64 KiB cap, panel cap 96x32 cells, allocated-rect
  // upload); alt is the honest no-graphics fallback
  // label. regions = click rects over the picture
  // (refs #573, also on image(path, {regions}) / svg()).
  globalThis.image = (path, o = {}) => {
    if (path && typeof path === "object") {
      const opts = path;
      const node = { type: "image", svg_text: String(opts.svg ?? ""),
        text: String(opts.alt ?? "inline svg (no graphics)"), children: [] };
      if (opts.w > 0) node.px_w = Math.round(opts.w);
      if (opts.h > 0) node.px_h = Math.round(opts.h);
      if (opts.weight > 0) node.weight = opts.weight;
      if (opts.regions) node.click_regions = normRegions(opts.regions);
      if (opts.on_click !== undefined)
        fluent(node).on_click(opts.on_click);
      return fluent(node);
    }
    const node = { type: "image", src: String(path ?? ""), text: "\u25a6",
      children: [] };
    if (o && o.regions) node.click_regions = normRegions(o.regions);
    if (o && o.on_click !== undefined)
      fluent(node).on_click(o.on_click);
    return fluent(node);
  };
  // pty_pane() | pty_pane("t1") | pty_pane({terminal:"t1", title, scroll, ...})
  globalThis.pty_pane = (arg, o = {}) => {
    const opts = (arg && typeof arg === "object") ? { ...arg, ...o } : { ...o };
    const d = globalThis.__herdr_data || {};
    const terms = d.terminals || [];
    const wanted = (typeof arg === "string" ? arg : opts.terminal) || d.selected
      || (terms[0] && (terms[0].address || terms[0].label)) || "";
    const term = terms.find((t) => t.address === wanted || t.label === wanted)
      || terms.find((t) => t.label && t.label.startsWith(wanted + " "));
    const { terminal: _t, ...rest } = opts;
    return fluent({ type: "pty_pane",
      terminal: term ? (term.address || term.label) : String(wanted),
      lines: term && term.output ? term.output.map(String) : [],
      focused: !!d.focused && !!term && (term.address || term.label) === d.selected,
      ...rest });
  };
  // gpui View base class + cx (herdr-app: subclass View,
  // default-export it, render(cx) returns an element/string;
  // cx.notify() re-renders, cx.spawn/timer/sleep for tasks).
  globalThis.View = class View {
    constructor(props) { this.props = props; }
    render(_cx) { return ""; }
  };
  const cx = {
    platform: "rtui",
    notify: () => { globalThis.__rtui_dirty = true; },
    // Quit the TUI (host effect, gesture-bound like
    // copyText/openUrl): only a click/hotkey handler may
    // quit; load/timer/render calls drop. Mods that also
    // install in herdr-app call it guarded
    // (`if (cx.quit) cx.quit()`), since herdr-app's cx may
    // not offer it.
    quit: () => {
      if (globalThis.__rtui_gesture
          && globalThis.__rtui_effects
            .filter((e) => e[0] !== "notify" && e[0] !== "setBadge").length < 4)
        globalThis.__rtui_effects.push(["quit"]);
      return null;
    },
    // Close THIS mod only (dock pane / overlay), program
    // keeps running. Gesture-bound like quit: only a
    // click/hotkey handler may close; load/timer/render
    // calls drop. Guarded call (`if (cx.close) cx.close()`)
    // for herdr-app, whose cx may not offer it.
    close: () => {
      if (globalThis.__rtui_gesture
          && globalThis.__rtui_effects
            .filter((e) => e[0] !== "notify" && e[0] !== "setBadge").length < 4)
        globalThis.__rtui_effects.push(["close"]);
      return null;
    },
    spawn: (fn) => {
      let done = false;
      Promise.resolve().then(() => fn(cx)).then(
        () => { done = true; }, () => { done = true; });
      return { cancel: () => {}, is_done: () => done };
    },
    sleep: (ms) => globalThis.sleep(ms || 0),
    timer: {
      after: (ms, fn) => {
        const id = setTimeout(() => fn(cx), ms);
        return { cancel: () => clearTimeout(id), is_done: () => false };
      },
      every: (ms, fn) => {
        const id = setInterval(() => fn(cx), ms);
        return { cancel: () => clearInterval(id), is_done: () => false };
      },
    },
    theme: () => globalThis.herdr.theme(),
    stop_propagation: () => {},
    propagate: () => {},
    write_to_clipboard: () => {},
    read_from_clipboard: () => undefined,
    focus_handle: () => ({
      focus: () => {}, is_focused: () => false, release: () => false,
    }),
    bind_keys: () => 0,
    open_url: () => {},
    new: (Cls, props) => {
      const instance = new Cls(props);
      if (typeof instance.init === "function") instance.init(props, cx);
      return {
        __rtui_entity: true,
        instance,
        set_props: (p) => {
          instance.props = p;
          if (typeof instance.update === "function") instance.update(p);
          globalThis.__rtui_dirty = true;
        },
        release: () => false,
      };
    },
  };
  globalThis.__rtui_cx = cx;
  globalThis.cx = cx;
  // gpui-base components (Button.new(id).child("Save")...).
  const component = (kind) => ({
    new: (id) => fluent({ type: kind, text: "", children: [], id: String(id ?? "") }),
  });
  globalThis.Button = component("button");
  globalThis.Link = component("button");
  globalThis.Checkbox = component("button");
  globalThis.Switch = component("button");
  globalThis.Tabs = component("h_flex");
  globalThis.Tab = component("button");
  globalThis.Progress = component("div");
  globalThis.TextView = {
    markdown: (_id, md) => globalThis.paragraph(String(md ?? "")),
    html: (_id, html) =>
      globalThis.paragraph(String(html ?? "").replace(/<[^>]*>/g, "")),
  };
  // gpui-base stateful components used by shipped herdr-app
  // mods (changes/files/help/picker/prompt/spaces/tabs/...).
  // Input is real (#413, below); Editor renders its text;
  // scroll handles are inert.
  // State objects: unknown methods (set_auto_grow, on, ...)
  // degrade to no-ops instead of "not a function" (gallery mods).
  const stateProxy = (obj) => new Proxy(obj, {
    get: (t, prop) => {
      if (prop in t) return t[prop];
      if (prop === "then") return undefined;
      return () => {};
    },
  });
  globalThis.__rtui_state_proxy = stateProxy;
  // Real single-line Input (#413, design A): explicit focus,
  // opt-in autofocus. State lives in this registry keyed by
  // id; Input.new(state) renders an `input` node carrying
  // value/cursor/focused, the host routes keys to the focused
  // id via __rtui_input, and change/submit handlers fire
  // here with value() already current. Opening a mod never
  // steals typing: nothing is focused unless the mod asked
  // (autofocus / focus()) or the user clicked the field.
  globalThis.__rtui_inputs = new Map();
  globalThis.__rtui_input_seq = 0;
  const inputClean = (v) => String(v ?? "")
    .replace(/\r\n|\r|\n|\t/g, " ")
    .replace(/[\u0000-\u001f\u007f]/g, "")
    .slice(0, 16384);
  // Textarea keeps newlines (paste too); tabs fold to two
  // spaces so cursor cells stay 1:1 with chars.
  const textareaClean = (v) => String(v ?? "")
    .replace(/\r\n|\r/g, "\n")
    .replace(/\t/g, "  ")
    .replace(/[\u0000-\u0009\u000b-\u001f\u007f]/g, "")
    .slice(0, 16384);
  const cleanFor = (rec, v) =>
    rec.multiline ? textareaClean(v) : inputClean(v);
  // herdr-app handler shape (vendor herdr-shell
  // dispatch_input_event): handler(payload, cx); payload is
  // {} for change/focus/blur and {secondary, shift} for
  // submit; the value is read via state.value(), already
  // current. Additive: payload.value carries the same value
  // for rtui-first mods; upstream mods ignore the field.
  const inputFire = (rec, ev) => {
    const payload = ev === "submit"
      ? { secondary: false, shift: false, value: rec.value }
      : { value: rec.value };
    let error = null;
    for (const fn of rec.handlers[ev] || []) {
      try {
        const r = fn(payload, globalThis.__rtui_cx);
        if (r && typeof r.catch === "function")
          r.catch(() => { globalThis.__rtui_dirty = true; });
      } catch (e) { if (!error) error = e; }
    }
    return error;
  };
  globalThis.__rtui_input_fire = inputFire;
  const inputFocus = (rec, on) => {
    let changed = false;
    if (on) {
      for (const other of globalThis.__rtui_inputs.values())
        if (other !== rec && other.focused) {
          other.focused = false; changed = true;
          inputFire(other, "blur");
        }
    }
    if (rec.focused !== on) {
      rec.focused = on; changed = true;
      inputFire(rec, on ? "focus" : "blur");
    }
    if (changed) globalThis.__rtui_dirty = true;
    return changed;
  };
  globalThis.__rtui_input_focus = inputFocus;
  // One factory for Input + Textarea: same registry (focus
  // is exclusive across both), same upstream handler shape.
  // Textarea adds rows/soft-wrap/auto-grow (upstream
  // set_rows/set_soft_wrap/set_auto_grow) and multiline
  // editing in __rtui_input.
  const makeTextState = (multiline) => (opts = {}) => {
      const rec = {
        id: "input-" + (++globalThis.__rtui_input_seq),
        multiline,
        rows: Math.max(1, Math.min(20,
          Number(opts.rows) || 4)),
        soft_wrap: true,
        auto_grow: null,
        value: "",
        cursor: 0,
        placeholder: String(opts.placeholder ?? ""),
        handlers: { change: [], submit: [], focus: [],
                    blur: [], paste_other: [] },
        focused: false,
        masked: false,
      };
      rec.value = cleanFor(rec, opts.value ?? "");
      rec.cursor = [...rec.value].length;
      globalThis.__rtui_inputs.set(rec.id, rec);
      if (opts.autofocus) inputFocus(rec, true);
      const api = {
        placeholder: rec.placeholder,
        value: () => rec.value,
        set_value: (v) => {
          rec.value = cleanFor(rec, v);
          rec.cursor = [...rec.value].length;
          globalThis.__rtui_dirty = true;
        },
        on: (ev, fn) => {
          // Upstream event names; unknown throws, like
          // herdr-app. paste_other never fires in cells
          // (no clipboard image); subscribing is accepted.
          if (!Object.hasOwn(rec.handlers, ev))
            throw new TypeError("unknown input event `" + ev +
              "`; expected one of: change, submit, focus, blur, paste_other");
          if (typeof fn === "function") rec.handlers[ev].push(fn);
          return true;
        },
        focus: () => inputFocus(rec, true),
        blur: () => inputFocus(rec, false),
        // Upstream InputState surface beyond value/on/focus:
        // masked renders bullets; step/min/max/loading are
        // NumberInput/spinner state with no cell meaning
        // (accepted, stored, not rendered); token methods
        // degrade to plain text (no token content in cells).
        set_masked: (m) => {
          rec.masked = Boolean(m);
          globalThis.__rtui_dirty = true;
        },
        set_step: (v) => { rec.step = v; },
        set_min: (v) => { rec.min = v; },
        set_max: (v) => { rec.max = v; },
        set_loading: (v) => { rec.loading = Boolean(v); },
        content: () => rec.value,
        tokens: () => [],
        replace: (t) => {
          const chars = [...rec.value];
          const clean = [...cleanFor(rec, t)];
          chars.splice(rec.cursor, 0, ...clean);
          rec.value = chars.slice(0, 16384).join("");
          rec.cursor += clean.length;
          globalThis.__rtui_dirty = true;
          inputFire(rec, "change");
        },
        replace_with_token: () => {},
        replace_range_with_token: () => {},
        selected_range: () => [rec.cursor, rec.cursor],
        set_selected_range: (range) => {
          const end = Array.isArray(range) ? range[1] : range;
          if (Number.isFinite(end))
            rec.cursor = Math.max(0,
              Math.min(end, [...rec.value].length));
          globalThis.__rtui_dirty = true;
        },
        release: () => {
          inputFocus(rec, false);
          globalThis.__rtui_inputs.delete(rec.id);
          globalThis.__rtui_dirty = true;
          return true;
        },
        __rtui_input_id: rec.id,
        __rtui_handlers: rec.handlers,
      };
      if (multiline) Object.assign(api, {
        set_rows: (rows) => {
          rec.rows = Math.max(1, Math.min(20,
            Number(rows) || rec.rows));
          globalThis.__rtui_dirty = true;
        },
        set_soft_wrap: (wrap) => {
          rec.soft_wrap = Boolean(wrap);
          globalThis.__rtui_dirty = true;
        },
        set_auto_grow: (min_rows, max_rows) => {
          rec.auto_grow = [
            Math.max(1, Number(min_rows) || 1),
            Math.max(1, Math.min(20, Number(max_rows) || 20)),
          ];
          globalThis.__rtui_dirty = true;
        },
      });
      return stateProxy(api);
  };
  globalThis.InputState = { new: makeTextState(false) };
  globalThis.TextareaState = { new: makeTextState(true) };
  globalThis.Input = {
    new: (state) => {
      const rec = state && state.__rtui_input_id
        ? globalThis.__rtui_inputs.get(state.__rtui_input_id) : null;
      if (!rec) {
        const v = state && typeof state.value === "function" ? state.value() : "";
        const node = globalThis.paragraph(v || (state && state.placeholder) || "");
        if (!v) node.dim = true;
        return node;
      }
      const lines = rec.value.split("\n").length;
      const rows = rec.multiline
        ? (rec.auto_grow
            ? Math.max(rec.auto_grow[0],
                Math.min(rec.auto_grow[1], lines))
            : rec.rows)
        : 1;
      return fluent({
        type: rec.multiline ? "textarea" : "input",
        text: rec.masked && !rec.multiline
          ? "\u2022".repeat([...rec.value].length) : rec.value,
        placeholder: rec.placeholder,
        input_id: rec.id,
        cursor: rec.cursor,
        focused: rec.focused,
        input_rows: rows,
        soft_wrap: rec.soft_wrap,
        children: [],
      });
    },
  };
  globalThis.EditorState = {
    new: (opts = {}) => stateProxy({
      value: String(opts.value ?? ""),
      language: opts.language,
      release: () => false,
    }),
  };
  globalThis.Editor = {
    new: (state) => globalThis.paragraph(
      String((state && state.value) ?? "").slice(0, 4000)),
  };
  globalThis.ScrollHandle = {
    new: () => stateProxy({
      scroll_to_item: () => {},
      scroll_to: () => {},
      offset: () => ({ x: 0, y: 0 }),
      viewport_size: () => ({ width: 0, height: 0 }),
      release: () => false,
    }),
  };
  globalThis.Scrollbar = {
    vertical: (_id) => fluent({ type: "div", children: [] }),
    horizontal: (_id) => fluent({ type: "div", children: [] }),
  };
  // Gallery mods (t3/skillshare/powertools/agenttrail): more
  // gpui-base components. Popup/HoverCard/Popover are overlays
  // in herdr-app; in cells their content renders inline as a
  // bordered div (no floating layer). Textarea is Input with
  // rows; VirtualListScrollHandle is a ScrollHandle; Slider
  // renders its value as text; Select/NumberInput are buttons.
  const overlay = {
    new: (_id, child) => fluent({
      type: "div",
      children: child === undefined ? [] : [normalize(child)].flat(),
    }),
  };
  globalThis.Popup = overlay;
  globalThis.HoverCard = overlay;
  globalThis.Popover = overlay;
  globalThis.Textarea = globalThis.Input;
  globalThis.VirtualListScrollHandle = globalThis.ScrollHandle;
  globalThis.SliderState = {
    new: (opts = {}) => {
      let value = Number(opts.value ?? 0);
      const handlers = {};
      return stateProxy({
        value: () => value,
        set_value: (v) => { value = Number(v ?? 0); },
        on: (ev, fn) => { handlers[ev] = fn; },
        min: Number(opts.min ?? 0), max: Number(opts.max ?? 1),
        release: () => false,
      });
    },
  };
  const slider = {
    new: (state) => {
      const v = state && typeof state.value === "function"
        ? state.value() : Number(state ?? 0);
      return globalThis.paragraph(`[${v}]`);
    },
  };
  globalThis.Slider = slider;
  globalThis.SliderTrack = component("div");
  globalThis.SliderThumb = component("div");
  globalThis.SliderIndicator = component("div");
  globalThis.Select = component("button");
  globalThis.NumberInput = component("button");
  // v_virtual_list(id, count, row_height, get_key, render_range)
  globalThis.v_virtual_list = (_id, count, _h, _key, render) => {
    const n = Math.max(0, Math.min(Number(count) || 0, 500));
    let kids = [];
    if (typeof render === "function") {
      try { kids = kids.concat(normalize(render({ start: 0, end: n })) || []); }
      catch { kids = []; }
    }
    return fluent({ type: "v_flex", children: kids.flat ? kids.flat() : kids });
  };
  // Vector painting (#172): GPUI PathBuilder/paint_path captured
  // as data in the UiNode tree and rasterized host-side as
  // braille (see CanvasShape "path" in lib.rs / path_dots in
  // render.rs). Commands record into subpaths; curves flatten
  // here (24 segments); paint_path returns a canvas node at
  // that spot in the tree. Coordinates may be px numbers or
  // percent strings ("50%"); percent paths keep a 100x100
  // viewport, px paths use their bounding box as viewport.
  // Background gradients/checkerboards degrade to their first
  // color (solid). Caps mirror the host (#82): 512 subpaths,
  // 4096 points per subpath; excess is dropped, never thrown.
  const NAMED_COLORS = {
    black: "#000000", white: "#ffffff", red: "#ff0000",
    green: "#008000", blue: "#0000ff", yellow: "#ffff00",
    cyan: "#00ffff", magenta: "#ff00ff", gray: "#808080",
    grey: "#808080", orange: "#ffa500", purple: "#800080",
    pink: "#ffc0cb", transparent: null,
  };
  const colorOf = (v, depth = 0) => {
    if (v === null || v === undefined || depth > 4) return null;
    if (typeof v === "string") {
      const s = v.trim().toLowerCase();
      if (/^#[0-9a-f]{3,8}$/.test(s)) return s;
      if (s in NAMED_COLORS) return NAMED_COLORS[s];
      const rgb = /^rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)/.exec(s);
      if (rgb) {
        const hex = (n) => Math.min(255, Number(n)).toString(16).padStart(2, "0");
        return "#" + hex(rgb[1]) + hex(rgb[2]) + hex(rgb[3]);
      }
      return null;
    }
    if (typeof v === "number" && Number.isFinite(v)) {
      return "#" + (v & 0xffffff).toString(16).padStart(6, "0");
    }
    if (Array.isArray(v)) {
      for (const item of v) {
        const c = colorOf(item, depth + 1);
        if (c) return c;
      }
      return null;
    }
    if (typeof v === "object") {
      for (const key of ["__rtui_bg", "color", "solid", "fill", "stop", "value"]) {
        if (key in v) {
          const c = colorOf(v[key], depth + 1);
          if (c) return c;
        }
      }
      if (["r", "g", "b"].every((k) => typeof v[k] === "number")) {
        const hex = (n) => Math.max(0, Math.min(255, Math.round(n)))
          .toString(16).padStart(2, "0");
        // GPUI Rgba channels are 0..1 floats; >1 means 0..255.
        const scale = Math.max(v.r, v.g, v.b) <= 1 ? 255 : 1;
        return "#" + hex(v.r * scale) + hex(v.g * scale) + hex(v.b * scale);
      }
    }
    return null;
  };
  const coordOf = (v) => {
    if (typeof v === "number") return { v, pct: false };
    if (typeof v === "string") {
      const s = v.trim();
      if (s.endsWith("%")) return { v: parseFloat(s), pct: true };
      return { v: parseFloat(s), pct: false }; // "10px" / "10"
    }
    if (v && typeof v === "object") {
      if ("value" in v) {
        const inner = coordOf(v.value);
        return { v: inner.v, pct: inner.pct || v.unit === "%" || v.percent === true };
      }
      if ("percent" in v) return { v: Number(v.percent), pct: true };
      if ("px" in v) return { v: Number(v.px), pct: false };
    }
    return { v: Number(v), pct: false };
  };
  const pointOf = (a, b) => {
    let x, y;
    if (Array.isArray(a)) { [x, y] = a; }
    else if (a && typeof a === "object" && ("x" in a || "y" in a)) {
      x = a.x; y = a.y;
    } else { x = a; y = b; }
    const cx = coordOf(x), cy = coordOf(y);
    if (!Number.isFinite(cx.v) || !Number.isFinite(cy.v)) return null;
    return { x: cx.v, y: cy.v, pct: cx.pct || cy.pct };
  };
  const pointsOf = (args) => {
    // (x, y, x, y, ...) | ({x,y}, {x,y}) | ([x,y], [x,y])
    const out = [];
    for (let i = 0; i < args.length; i++) {
      const a = args[i];
      if (a && typeof a === "object") {
        const p = pointOf(a);
        if (p) out.push(p);
      } else if (i + 1 < args.length) {
        const p = pointOf(a, args[i + 1]);
        if (p) out.push(p);
        i++;
      }
    }
    return out;
  };
  const makePath = (mode, widthArg) => {
    const width = (() => {
      const w = widthArg && typeof widthArg === "object"
        ? (widthArg.width ?? widthArg.stroke_width)
        : widthArg;
      const n = coordOf(w).v;
      return Number.isFinite(n) && n > 0 ? n : null;
    })();
    const state = { mode, width, percent: false, subpaths: [], cur: null };
    const push = (p) => {
      if (!p) return;
      if (p.pct) state.percent = true;
      if (!state.cur) {
        if (state.subpaths.length >= 512) return;
        state.cur = { points: [], closed: false };
        state.subpaths.push(state.cur);
      }
      if (state.cur.points.length < 4096) {
        state.cur.points.push([p.x, p.y]);
      }
    };
    const current = () => {
      const pts = state.cur && state.cur.points;
      return pts && pts.length ? { x: pts[pts.length - 1][0], y: pts[pts.length - 1][1] } : null;
    };
    const flattenQuad = (c, end) => {
      const start = current() || c;
      for (let i = 1; i <= 24; i++) {
        const t = i / 24, u = 1 - t;
        push({ x: u * u * start.x + 2 * u * t * c.x + t * t * end.x,
               y: u * u * start.y + 2 * u * t * c.y + t * t * end.y,
               pct: c.pct || end.pct });
      }
    };
    const flattenCubic = (c1, c2, end) => {
      const start = current() || c1;
      for (let i = 1; i <= 24; i++) {
        const t = i / 24, u = 1 - t;
        push({ x: u*u*u*start.x + 3*u*u*t*c1.x + 3*u*t*t*c2.x + t*t*t*end.x,
               y: u*u*u*start.y + 3*u*u*t*c1.y + 3*u*t*t*c2.y + t*t*t*end.y,
               pct: c1.pct || c2.pct || end.pct });
      }
    };
    const polygon = (pts, closed) => {
      state.cur = null;
      for (const p of pts) push(p);
      if (state.cur) state.cur.closed = closed !== false;
      state.cur = null;
      return proxy;
    };
    const api = {
      move_to: (...args) => { state.cur = null; push(pointsOf(args)[0]); return proxy; },
      line_to: (...args) => { for (const p of pointsOf(args)) push(p); return proxy; },
      curve_to: (...args) => {
        const [c, end] = pointsOf(args);
        if (c && end) flattenQuad(c, end);
        return proxy;
      },
      quad_to: (...args) => api.curve_to(...args),
      quadratic_curve_to: (...args) => api.curve_to(...args),
      cubic_to: (...args) => {
        const [c1, c2, end] = pointsOf(args);
        if (c1 && c2 && end) flattenCubic(c1, c2, end);
        return proxy;
      },
      cubic_bezier_to: (...args) => api.cubic_to(...args),
      cubic_curve_to: (...args) => api.cubic_to(...args),
      bezier_to: (...args) => api.cubic_to(...args),
      close: () => {
        if (state.cur) state.cur.closed = true;
        state.cur = null;
        return proxy;
      },
      close_path: () => api.close(),
      add_polygon: (pts, closed) => polygon(
        (Array.isArray(pts) ? pts : []).map((p) => pointOf(p)).filter(Boolean),
        closed),
      add_circle: (cx, cy, r) => {
        const c = pointOf(cx, cy);
        const radius = coordOf(r).v;
        if (!c || !Number.isFinite(radius)) return proxy;
        const pts = [];
        for (let i = 0; i < 48; i++) {
          const a = (i / 48) * Math.PI * 2;
          pts.push({ x: c.x + Math.cos(a) * radius, y: c.y + Math.sin(a) * radius, pct: c.pct });
        }
        return polygon(pts, true);
      },
      add_ellipse: (cx, cy, rx, ry) => {
        const c = pointOf(cx, cy);
        const [a, b] = [coordOf(rx).v, coordOf(ry).v];
        if (!c || !Number.isFinite(a) || !Number.isFinite(b)) return proxy;
        const pts = [];
        for (let i = 0; i < 48; i++) {
          const t = (i / 48) * Math.PI * 2;
          pts.push({ x: c.x + Math.cos(t) * a, y: c.y + Math.sin(t) * b, pct: c.pct });
        }
        return polygon(pts, true);
      },
      add_rect: (x, y, w, h) => {
        const o = pointOf(x, y);
        const [ww, hh] = [coordOf(w).v, coordOf(h).v];
        if (!o || !Number.isFinite(ww) || !Number.isFinite(hh)) return proxy;
        return polygon([
          o,
          { x: o.x + ww, y: o.y, pct: o.pct },
          { x: o.x + ww, y: o.y + hh, pct: o.pct },
          { x: o.x, y: o.y + hh, pct: o.pct },
        ], true);
      },
      rect: (...args) => api.add_rect(...args),
      build: () => ({
        __rtui_path: true,
        mode: state.mode,
        width: state.width,
        percent: state.percent,
        subpaths: state.subpaths
          .filter((sp) => sp.points.length > 0)
          .map((sp) => ({ points: sp.points.map((p) => [...p]), closed: sp.closed })),
      }),
    };
    const proxy = new Proxy(api, {
      get(t, prop) {
        if (typeof prop !== "string") return undefined;
        if (prop in t) return t[prop];
        if (prop === "then") return undefined;
        // Unknown builder verb: no-op, keep the chain alive.
        return () => proxy;
      },
    });
    return proxy;
  };
  globalThis.PathBuilder = {
    fill: () => makePath("fill"),
    stroke: (width) => makePath("stroke", width),
    new: (mode, width) => makePath(
      mode === "stroke" || (mode && mode.stroke !== undefined) ? "stroke" : "fill",
      width ?? (mode && mode.stroke)),
  };
  globalThis.Background = {
    // Gradients/checkerboards degrade to the first color.
    linear_gradient: (_angle, ...stops) => ({ __rtui_bg: colorOf(stops) }),
    checkerboard: (a, _b, _size) => ({ __rtui_bg: colorOf(a) }),
    solid: (c) => ({ __rtui_bg: colorOf(c) ?? String(c) }),
  };
  const paintPath = (path, background) => {
    const data = path && typeof path.build === "function" ? path.build() : path;
    const subpaths = (data && data.subpaths) || [];
    const fg = colorOf(background);
    if (!subpaths.length) return fluent({ type: "canvas", shapes: [], __rtui_paint: true });
    // One viewport for the whole path, so subpaths keep their
    // relative geometry. Separate paint_path calls each get
    // their own node/viewport (relative position between calls
    // is not preserved — documented limitation, #172).
    let viewW = 100, viewH = 100, originX = 0, originY = 0;
    if (!data.percent) {
      let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
      for (const sp of subpaths) {
        for (const [x, y] of sp.points) {
          minX = Math.min(minX, x); minY = Math.min(minY, y);
          maxX = Math.max(maxX, x); maxY = Math.max(maxY, y);
        }
      }
      originX = minX; originY = minY;
      viewW = maxX - minX; viewH = maxY - minY;
    }
    const shapes = subpaths.slice(0, 512).map((sp) => ({
      type: "path",
      points: sp.points.slice(0, 4096)
        .map(([x, y]) => [x - originX, y - originY]),
      fill: data.mode !== "stroke",
      closed: !!sp.closed,
      ...(data.mode === "stroke"
        ? { width: data.width ?? 1 }
        : {}),
      view_w: viewW,
      view_h: viewH,
      ...(fg ? { fg } : {}),
    }));
    return fluent({ type: "canvas", shapes, __rtui_paint: true, ...(fg ? { fg } : {}) });
  };
  globalThis.paint_path = paintPath;
  globalThis.__rtui_paint_path = paintPath;
  if (typeof globalThis.window === "undefined") {
    globalThis.window = { paint_path: paintPath };
  } else if (typeof globalThis.window.paint_path !== "function") {
    globalThis.window.paint_path = paintPath;
  }
})();
"##;

/// The `herdr` global, (re-)built from `globalThis.__herdr_data`.
/// Re-evaluated on host refresh for render-function mods, so
/// `herdr.terminals()` and the `"herdr"` module (which delegates
/// to this global at call time) see the new snapshot without
/// re-evaluating the mod. Includes the gpui/herdr-app compat
/// mappings (`agents` / `spaces` / `panes` / `props` / `theme` /
/// `platform`); host APIs with no rtui equivalent throw a clear
/// "not supported" error instead of silently doing nothing.
#[cfg(feature = "quickjs")]
const HERDR_GLOBAL: &str = r##"
globalThis.herdr = (() => {
  const d = globalThis.__herdr_data || {};
  const statusOf = (detail) => {
    const s = String(detail || "").toLowerCase();
    for (const w of ["blocked", "working", "done", "idle"])
      if (s.includes(w)) return w;
    return "idle";
  };
  const copy = (rows) => (rows || []).map((r) => ({
    label: String(r.label ?? ""), detail: String(r.detail ?? ""),
    address: String(r.address ?? ""),
    output: (r.output || []).map(String),
    cwd: r.cwd ?? null,
    machine: r.machine ?? null,
    space: r.space ?? null,
    // herdr-app-shaped aliases (api/herdr.d.ts):
    name: String(r.label ?? ""), title: String(r.label ?? ""),
    // #74: explicit status.state wins over guessing from detail.
    status: r.status ? String(r.status) : statusOf(r.detail),
    selection: null,
  }));
  const terminals = () => copy(d.terminals);
  const machines = () => (d.machines || []).map((r) => ({
    label: String(r.label ?? ""), detail: String(r.detail ?? ""),
    address: String(r.address ?? ""), output: [],
    name: String(r.label ?? ""),
    status: r.status ? String(r.status) : String(r.detail ?? ""),
    selected: !!d.selected_machine
      && ((r.address || r.label) === d.selected_machine
        || r.label === d.selected_machine
        || r.machine === d.selected_machine),
    layout: d.live ? "ready" : "unavailable",
  }));
  // #71: machine.exec / network.invite.* exist in the hc
  // schema method list, but their params are unverified in
  // rtui — reject clearly instead of inventing a call.
  const unverifiedRpc = (method) => () => Promise.reject(new Error(
    method + " exists in the hc schema, but its params are "
    + "unverified in herdr-rtui — not sent (see #71)"));
  const unsupported = (name) => () => {
    throw new Error("herdr." + name + " is not supported in herdr-rtui "
      + "(platform rtui); see the convert-mod report");
  };
  // Promise-returning host APIs reject instead of throwing
  // synchronously, so mods' .catch() degradation paths work
  // (gallery mods call exec() in init with .catch attached).
  const unsupportedAsync = (name) => () => Promise.reject(new Error(
    "herdr." + name + " is not supported in herdr-rtui "
    + "(platform rtui); see the convert-mod report"));
  // Read-only workspace host bindings (files/git for the
  // selected terminal's working directory). The native side
  // enforces the path guard + caps and returns a JSON envelope.
  const gestureEffects = () => globalThis.__rtui_effects
    .filter((e) => e[0] !== "notify" && e[0] !== "setBadge").length;
  const hostCall = (op, arg) => {
    if (typeof globalThis.__rtui_host_call !== "function")
      throw new Error("herdr." + op + " is not available in this build");
    const env = JSON.parse(globalThis.__rtui_host_call(
      op, arg === undefined || arg === null ? null : String(arg)));
    if (!env.ok) throw new Error(env.error || ("herdr." + op + " failed"));
    return env.result;
  };
  const theme = () => ({
    background: "#0e131f", surface: "#161e30", canvas: "#0e131f",
    chrome: "#161e30", popover: "#1c2740", raised: "#26324d",
    hover: "#26324d", selected: "#2e3d5f", border: "#26324d",
    input: "#161e30", foreground: "#e8ecf4", muted: "#9aa7bd",
    dim: "#6b7a94", accent: "#39ff14", accent_foreground: "#0e131f",
    solid: "#e8ecf4", solid_foreground: "#0e131f",
    selection: "#2e3d5f", working: "#39ff14", blocked: "#ff5555",
    done: "#00d4ff", idle: "#9aa7bd", unknown: "#9aa7bd",
  });
  return {
    terminals, machines, theme,
    source: () => String(d.source ?? ""),
    live: () => !!d.live,
    selected: () => d.selected ?? null,
    selectedMachine: () => d.selected_machine ?? null,
    machineExec: unverifiedRpc("machine.exec"),
    runOn: unverifiedRpc("terminal.run (--on)"),
    inviteCreate: unverifiedRpc("network.invite.create"),
    inviteList: unverifiedRpc("network.invite.list"),
    inviteCancel: unverifiedRpc("network.invite.cancel"),
    // NOTE: rtui focused() is a bool (pane keyboard focus);
    // herdr-app focused() returns an object|null. Documented
    // difference; converter flags it as approximated.
    focused: () => !!d.focused,
    platform: () => "rtui",
    // Universal capability map (refs #692 slice 4): surface +
    // registry/vocabulary counts, gate-checked against
    // compat/classification.json + compat/vocabulary.json by
    // scripts/mod-compat.py check. Verdict is computed by
    // verify, never declared by the mod or this map.
    capabilities: () => ({
      surface: "rtui", vocabulary: 1,
      wireRows: ["button", "canvas", "flowchart", "group", "image",
                 "input", "pty", "text", "unsupported"],
      nodeKinds: 15,
      exports: { same: 4, approximated: 86,
                 unsupported: 73, untested: 117 },
      rtuiOnly: 38, verdict: "computed-by-verify",
    }),
    hotkey: (key, action) => {
      globalThis.__rtui_hotkey_regs.push([String(key), String(action)]);
      return null;
    },
    // Embedded changelog entries (host-injected once at load;
    // survives set_data because only __herdr_data is swapped).
    // Deep copy so a mod cannot mutate the shared entries.
    changelog: () => JSON.parse(JSON.stringify(
      globalThis.__rtui_changelog || [])),
    // desktop.* (refs #820, rtui extension): daemon-core
    // QuickJS only; observe/annotate/hud free, plan
    // propose-only id+hash, act only after human approve
    // exact id+hash. Thin/Android: named unavailable error.
    desktop: {
      observe: () => hostCall("desktop.observe", null),
      annotate: (spec) => hostCall("desktop.annotate",
        JSON.stringify(spec || {})),
      hud: (text) => hostCall("desktop.hud",
        JSON.stringify({ text: String(text ?? "") })),
      plan: (steps) => hostCall("desktop.plan",
        JSON.stringify({ steps: steps || [] })),
      act: (planId, hash) => hostCall("desktop.act",
        JSON.stringify({ planId: String(planId ?? ""),
                         hash: String(hash ?? "") })),
    },
    // Named mod action: button(label, name) clicks and mod
    // hotkeys bound to `name` dispatch here (same handler map
    // as compat .on_click). Handler gets (event, cx).
    action: (name, fn) => {
      if (typeof fn !== "function")
        throw new TypeError("herdr.action(name, fn): fn must be a function");
      globalThis.__rtui_click_handlers.set(String(name), fn);
      return null;
    },
    // Host effects: gesture-bound -- queued only synchronously
    // inside a click handler (max 4); load/timer/async calls drop.
    copyText: (text) => {
      if (globalThis.__rtui_gesture && gestureEffects() < 4) globalThis.__rtui_effects.push(["copy", String(text ?? "")]);
      return null;
    },
    openUrl: (url) => {
      if (globalThis.__rtui_gesture && gestureEffects() < 4) globalThis.__rtui_effects.push(["open", String(url ?? "")]);
      return null;
    },
    // Configured prefix label (Ctrl+B by default) + the host's
    // shortcut help sections (#152): the same data the built-in
    // prefix+? overlay renders, so help mods never hard-code a
    // key list or the prefix. Deep copy, like changelog().
    prefix: () => String(d.prefix_label ?? ""),
    helpSections: () => JSON.parse(JSON.stringify(
      d.help_sections || [])),
    // Host-computed diagnostics + prefilled issue URL.
    reportIssue: () => ({
      markdown: String(d.report_markdown ?? ""),
      url: String(d.report_url ?? ""),
    }),
    checking: () => !!d.checking,
    // Per-instance props (#192): openOverlay spec props plus
    // overlay=<id> for overlay mods; {} for the strip mod.
    // Deep copy, like helpSections(), so a mod cannot mutate
    // the host snapshot for the next render.
    props: () => JSON.parse(JSON.stringify(d.props || {})),
    agents: () => terminals().map((t, i) => ({
      address: t.address || t.label, pane: "", space: t.space || "main",
      space_name: t.space || "main", tab: String(i + 1),
      tab_index: i + 1, tab_name: t.label, status: t.status,
      since: null, app: null,
      program: { key: "agent", name: t.label, icon: null,
                 tint: false, tile: null, color: null,
                 shell: false, agent: true },
      title: t.label, pane_name: null, seq: i, pinned: false,
      focused: !!d.selected && (t.address || t.label) === d.selected,
    })),
    spaces: () => {
      // #110/#349: real grouping — terminals carry their
      // resolved machine id (`local` included) + space
      // (record space / cwd folder / main, host-filled),
      // so the same space name on two machines is two
      // spaces, exactly like the sidebar hierarchy.
      const groups = new Map();
      terminals().forEach((t, i) => {
        const machine = t.machine || "local";
        const name = t.space || "main";
        const id = machine + "/" + name;
        if (!groups.has(id)) groups.set(id, { machine, name, rows: [] });
        groups.get(id).rows.push([t, i]);
      });
      if (!groups.size)
        groups.set("local/main", { machine: "local", name: "main", rows: [] });
      return [...groups.entries()].map(([id, g], gi) => {
        const { machine, name, rows } = g;
        return {
        id, index: gi + 1, name, named: name !== "main",
        folder: "", machine, branch: null,
        active: d.active_space
          ? id === d.active_space || name === d.active_space
          : rows.some(([t]) => !!d.selected
              && (t.address || t.label) === d.selected),
        status: rows.some(([t]) => t.status === "blocked") ? "blocked"
          : rows.some(([t]) => t.status === "working") ? "working"
          : rows.length ? "idle" : null,
        tabs: rows.map(([t, i]) => ({
          id: String(i + 1), index: i + 1, name: t.label, named: false,
          active: !!d.selected && (t.address || t.label) === d.selected,
          status: t.status, panes: 1, zoomed: false, settled: false,
          settled_at: null, changed_at: null, working_since: null,
        })),
        };
      });
    },
    panes: () => terminals().map((t, i) => ({
      pane: String(i + 1), terminal: t.address || t.label,
      tab: String(i + 1), title: t.label, name: null, cwd: t.cwd ?? null,
      branch: null, status: t.status, app: null,
      program: { key: "agent", name: t.label, icon: null,
                 tint: false, tile: null, color: null,
                 shell: false, agent: true },
      focused: !!d.focused
        && !!d.selected && (t.address || t.label) === d.selected,
      zoomed: false, movable: false, scroll: null,
      program_background: null,
    })),
    shared: (k) => globalThis.__rtui_shared.get(String(k)),
    setShared: (k, v) => {
      globalThis.__rtui_shared.set(String(k), v);
      globalThis.__rtui_dirty = true;
      return null;
    },
    // herdr.run(name, args) (refs #424): upstream command
    // dispatch. Known-command arg validation throws sync
    // exactly like upstream (unknown keys, non-object args,
    // non-string id/pane/space/terminal/target); dispatch is
    // async via a capped host-effect queue (any context, max
    // 16 pending) and failures surface as host status/toast,
    // never fake success and never throw back to the mod.
    // Supported subset is listed by commands(); unsupported
    // upstream/unknown/<mod>.<command> names queue too so the
    // host can toast honestly. refresh = rtui extension.
    run: (name, args) => {
      if (typeof name !== "string")
        throw new TypeError("herdr.run(name, args): name must be a string");
      if (name === "refresh") { globalThis.__rtui_dirty = true; return null; }
      const TABLE = [["space.new",[["name",false],["folder",false],["tab",false],["argv",false],["task",false],["machine",false],["focus",false]]],["space.close",[["id",false],["confirmed",false]]],["space.rename",[["id",false],["name",false]]],["space.move",[["id",true],["index",true]]],["tab.new",[["name",false],["space",false],["folder",false],["argv",false],["task",false],["mod",false],["props",false],["focus",false]]],["tab.close",[["id",false],["confirmed",false]]],["tab.rename",[["id",false],["name",false]]],["tab.move",[["id",false],["index",false],["by",false]]],["pane.split",[["direction",true],["pane",false],["argv",false],["mod",false],["props",false]]],["pane.close",[["pane",false]]],["terminal.open",[["argv",false],["folder",false],["place",false],["name",false]]],["terminal.keep",[["terminal",true],["place",false]]],["terminal.park",[["terminal",true]]],["terminal.right_click",[["to",true],["terminal",false]]],["terminal.pin",[["terminal",true],["pinned",true]]],["terminal.kill",[["terminal",true]]],["space.select",[["index",false],["id",false]]],["space.next",[]],["space.prev",[]],["tab.select",[["index",false],["id",false]]],["tab.settle",[["id",false]]],["tab.unsettle",[["id",false]]],["tab.next",[]],["tab.prev",[]],["pane.zoom",[["pane",false]]],["pane.rename",[["pane",false],["name",false]]],["pane.focus",[["pane",false],["terminal",false]]],["pane.go",[["direction",true]]],["pane.resize",[["direction",true],["pane",false],["px",false]]],["pane.swap",[["direction",false],["pane",false],["target",false]]],["terminal.peek",[["terminal",true]]],["terminal.show",[["terminal",false],["pane",false]]],["terminal.select_all",[["terminal",false]]],["terminal.select",[["terminal",false],["at",false],["to",false],["mode",false]]],["terminal.adjust_selection",[["terminal",false],["direction",true]]],["terminal.clear_selection",[["terminal",false]]],["terminal.copy",[]],["terminal.scroll",[["lines",false],["pages",false],["to",false],["terminal",false]]],["terminal.send_key",[["keys",true],["terminal",false]]],["terminal.paste",[]],["terminal.paste_image",[]],["terminal.search",[]],["agent.focus",[["terminal",true]]],["agent.next",[]],["agent.prev",[]],["agent.select",[["index",true]]],["layout.switch",[["name",false]]],["layout.clone",[["name",true],["as",false]]],["mod.clone",[["name",true],["as",false]]],["layout.set",[["layout",true]]],["layout.toggle",[["id",true]]],["layout.show",[["id",true]]],["layout.hide",[["id",true]]],["layout.resize",[["id",true],["px",false],["weight",false]]],["layout.select",[["stack",true],["child",true]]],["layout.reset",[["name",false]]],["mod.open",[["name",true]]],["overlay.close",[["id",false]]],["app.help",[]],["app.welcome",[]],["app.whats_new",[]],["app.feedback",[["message",false],["from",false]]],["app.palette",[]],["app.settings",[["section",false]]],["app.check_updates",[]],["app.download_update",[]],["app.test_notification",[]],["app.update_core",[]],["app.reset",[]],["app.theme",[["name",true]]],["app.zoom_in",[]],["app.zoom_out",[]],["app.zoom_reset",[]],["app.update",[]],["app.restart",[]],["app.quit",[]],["app.hide",[]],["app.hide_others",[]],["app.show_all",[]],["window.close",[]],["window.minimize",[]],["window.maximize",[]]];
      let cmdName = name, cmdArgs = args;
      const colon = name.indexOf(":");
      if (colon > 0) {
        const base = name.slice(0, colon), value = name.slice(colon + 1);
        const spec = TABLE.find((c) => c[0] === base);
        if (spec) {
          if (!spec[1].length)
            throw new Error(base + ": unexpected shorthand argument; valid arguments: none");
          const num = /^\d+$/.test(value) && spec[1].some((a) => a[0] === "index");
          const short = num ? { index: Number(value) }
            : { [spec[1][0][0]]: value };
          cmdName = base;
          cmdArgs = Object.assign(short,
            (args && typeof args === "object" && !Array.isArray(args)) ? args : {});
          if (args !== undefined && args !== null
              && (typeof args !== "object" || Array.isArray(args)))
            throw new Error(base + ": arguments must be an object; valid arguments: "
              + spec[1].map((a) => a[0]).join(", "));
        }
      }
      const spec = TABLE.find((c) => c[0] === cmdName);
      if (spec) {
        const valid = spec[1].length ? spec[1].map((a) => a[0]).join(", ") : "none";
        if (cmdArgs !== undefined && cmdArgs !== null) {
          if (typeof cmdArgs !== "object" || Array.isArray(cmdArgs))
            throw new Error(cmdName + ": arguments must be an object; valid arguments: " + valid);
          const unknown = Object.keys(cmdArgs)
            .filter((k) => !spec[1].some((a) => a[0] === k));
          if (unknown.length)
            throw new Error(cmdName + ": unknown argument(s): "
              + unknown.join(", ") + "; valid arguments: " + valid);
          for (const [k, v] of Object.entries(cmdArgs)) {
            if (["id","pane","space","terminal","target"].includes(k)
                && v !== null && typeof v !== "string")
              throw new Error(cmdName + ": argument " + k
                + " must be a string (or null to omit it)");
          }
        }
      }
      const pending = globalThis.__rtui_effects
        .filter((e) => e[0] === "run").length;
      if (pending >= 16)
        throw new Error("herdr.run: too many pending commands (max 16)");
      let argsJson;
      try { argsJson = JSON.stringify(cmdArgs ?? null); }
      catch (e) { throw new TypeError("herdr.run: args must be JSON-serializable"); }
      if (argsJson.length > 16384)
        throw new Error("herdr.run: args too large (max 16 KiB)");
      globalThis.__rtui_effects.push(["run", cmdName, argsJson]);
      return null;
    },
    // Upstream home(): the user's home directory, host-
    // supplied (d.home). Real in demo/check/snapshot too —
    // pure info, never silently faked as "".
    home: () => String(d.home ?? ""),
    // rtui extension username() (refs #766; upstream
    // herdr.d.ts has home() only): bare OS account name,
    // host-supplied (d.username), "" when unknown. Pure
    // info — real in demo/check/snapshot/headless too.
    username: () => String(d.username ?? ""),
    // rtui extension exeDir() (refs #796): directory of the
    // running binary, host-supplied (d.exe_dir), "" when
    // unknown. Pure info — real in every mode.
    exeDir: () => String(d.exe_dir ?? ""),
    // Host-resolved herdr-cm config path (same file host
    // llmComplete reads); "" when host did not supply one.
    herdrCmConfig: () => String(d.herdr_cm_config ?? ""),
    appHome: () => "",
    layouts: () => [],
    layout: () => null,
    layoutOptions: () => ({}),
    commands: () => {
      const TABLE = [["space.new",[["name",false],["folder",false],["tab",false],["argv",false],["task",false],["machine",false],["focus",false]]],["space.close",[["id",false],["confirmed",false]]],["space.rename",[["id",false],["name",false]]],["space.move",[["id",true],["index",true]]],["tab.new",[["name",false],["space",false],["folder",false],["argv",false],["task",false],["mod",false],["props",false],["focus",false]]],["tab.close",[["id",false],["confirmed",false]]],["tab.rename",[["id",false],["name",false]]],["tab.move",[["id",false],["index",false],["by",false]]],["pane.split",[["direction",true],["pane",false],["argv",false],["mod",false],["props",false]]],["pane.close",[["pane",false]]],["terminal.open",[["argv",false],["folder",false],["place",false],["name",false]]],["terminal.keep",[["terminal",true],["place",false]]],["terminal.park",[["terminal",true]]],["terminal.right_click",[["to",true],["terminal",false]]],["terminal.pin",[["terminal",true],["pinned",true]]],["terminal.kill",[["terminal",true]]],["space.select",[["index",false],["id",false]]],["space.next",[]],["space.prev",[]],["tab.select",[["index",false],["id",false]]],["tab.settle",[["id",false]]],["tab.unsettle",[["id",false]]],["tab.next",[]],["tab.prev",[]],["pane.zoom",[["pane",false]]],["pane.rename",[["pane",false],["name",false]]],["pane.focus",[["pane",false],["terminal",false]]],["pane.go",[["direction",true]]],["pane.resize",[["direction",true],["pane",false],["px",false]]],["pane.swap",[["direction",false],["pane",false],["target",false]]],["terminal.peek",[["terminal",true]]],["terminal.show",[["terminal",false],["pane",false]]],["terminal.select_all",[["terminal",false]]],["terminal.select",[["terminal",false],["at",false],["to",false],["mode",false]]],["terminal.adjust_selection",[["terminal",false],["direction",true]]],["terminal.clear_selection",[["terminal",false]]],["terminal.copy",[]],["terminal.scroll",[["lines",false],["pages",false],["to",false],["terminal",false]]],["terminal.send_key",[["keys",true],["terminal",false]]],["terminal.paste",[]],["terminal.paste_image",[]],["terminal.search",[]],["agent.focus",[["terminal",true]]],["agent.next",[]],["agent.prev",[]],["agent.select",[["index",true]]],["layout.switch",[["name",false]]],["layout.clone",[["name",true],["as",false]]],["mod.clone",[["name",true],["as",false]]],["layout.set",[["layout",true]]],["layout.toggle",[["id",true]]],["layout.show",[["id",true]]],["layout.hide",[["id",true]]],["layout.resize",[["id",true],["px",false],["weight",false]]],["layout.select",[["stack",true],["child",true]]],["layout.reset",[["name",false]]],["mod.open",[["name",true]]],["overlay.close",[["id",false]]],["app.help",[]],["app.welcome",[]],["app.whats_new",[]],["app.feedback",[["message",false],["from",false]]],["app.palette",[]],["app.settings",[["section",false]]],["app.check_updates",[]],["app.download_update",[]],["app.test_notification",[]],["app.update_core",[]],["app.reset",[]],["app.theme",[["name",true]]],["app.zoom_in",[]],["app.zoom_out",[]],["app.zoom_reset",[]],["app.update",[]],["app.restart",[]],["app.quit",[]],["app.hide",[]],["app.hide_others",[]],["app.show_all",[]],["window.close",[]],["window.minimize",[]],["window.maximize",[]]];
      const SUPPORTED = new Set(["space.new", "tab.new", "tab.close", "tab.rename", "tab.move", "pane.split", "pane.close", "terminal.open", "terminal.pin", "terminal.kill", "space.select", "space.next", "space.prev", "tab.select", "tab.next", "tab.prev", "pane.zoom", "pane.focus", "pane.go", "terminal.peek", "agent.focus", "agent.next", "agent.prev", "agent.select", "layout.switch", "layout.toggle", "layout.show", "layout.hide", "layout.resize", "mod.open", "overlay.close", "app.help", "app.feedback", "app.palette", "app.theme", "app.quit", "window.close"]);
      return TABLE.filter((c) => SUPPORTED.has(c[0])).map((c) => ({
        name: c[0],
        args: c[1].map((a) => ({ name: a[0], required: a[1] })),
        about: "supported in herdr-rtui (see docs/mod-compat.md)",
      }));
    },
    keys: () => [],
    fonts: () => [],
    themes: () => [{ name: "rtui", light: false, colors: theme() }],
    settings: () => (d.prefix ? { prefix: String(d.prefix) } : {}),
    window: () => null,
    placement: () => null,
    setWindowTitle: () => null,
    // Status-bar badge (refs #355): upstream setBadge puts
    // text on the app icon; in cells it is a slot in the
    // status bar. Not gesture-bound (set at load / on state
    // change, like notify). null/undefined/"" clears; a
    // number stringifies (setBadge(3)); anything else is a
    // TypeError, never a crash. Queued calls coalesce to
    // the last one — last call wins, even before the host
    // drains. The host sanitizes + caps (<= 4 cells).
    setBadge: (text) => {
      let s;
      if (text === null || text === undefined || text === "") s = "";
      else if (typeof text === "string") s = text.slice(0, 64);
      else if (typeof text === "number") s = String(text).slice(0, 64);
      else throw new TypeError(
        "herdr.setBadge(text): text must be a string or null");
      globalThis.__rtui_effects = globalThis.__rtui_effects
        .filter((e) => e[0] !== "setBadge");
      globalThis.__rtui_effects.push(["setBadge", s]);
      return null;
    },
    playSound: () => null,
    setAgentOrder: () => null,
    // Overlay host effects (#192, upstream OverlaySpec):
    // openOverlay is gesture-bound like copyText/openUrl
    // (#121) -- a click/hotkey handler may open one, timer/
    // render/load code may not spam windows. It returns the
    // id synchronously, minted here; the host validates the
    // spec and owns the window. closeOverlay is allowed for
    // the mod's own overlay (props().overlay) from anywhere
    // (a timer closing its own dialog is upstream-shaped),
    // and for any id inside a gesture.
    openOverlay: (spec) => {
      if (!spec || typeof spec !== "object" || Array.isArray(spec))
        throw new TypeError("herdr.openOverlay(spec): spec must be an object");
      if (spec.layout !== undefined)
        throw new Error("herdr.openOverlay: layout overlays are not supported in herdr-rtui yet (#192); pass {mod: \"<name>\"}");
      if (!globalThis.__rtui_gesture)
        throw new Error("herdr.openOverlay is gesture-bound in herdr-rtui (#121): call it from a click/hotkey handler, not a timer/render/load");
      if (gestureEffects() >= 4)
        throw new Error("herdr.openOverlay: too many host effects in one gesture (max 4)");
      const id = "overlay-" + (++globalThis.__rtui_overlay_seq);
      globalThis.__rtui_effects.push(["openOverlay", id, JSON.stringify(spec)]);
      return id;
    },
    closeOverlay: (id) => {
      const own = d.props && d.props.overlay;
      if (globalThis.__rtui_gesture || String(id) === String(own)) {
        if (gestureEffects() < 4)
          globalThis.__rtui_effects.push(["closeOverlay", String(id ?? "")]);
      }
      return null;
    },
    // X window capture (refs #468, rtui-only): gesture-bound
    // like openOverlay, and stricter in effect — the host
    // is the sole emitter of the Rio capture sequence, so
    // only a real click/hotkey/key in a mod can start one.
    // Timer/render/load calls throw. windowId: number or
    // decimal/0x string, nonzero 32-bit XID.
    xWindowCapture: (spec) => {
      if (!spec || typeof spec !== "object" || Array.isArray(spec))
        throw new TypeError("herdr.xWindowCapture({windowId}): argument must be an object");
      const raw = spec.windowId;
      let id = null;
      if (typeof raw === "number" && Number.isInteger(raw))
        id = raw;
      else if (typeof raw === "string" && /^0[xX][0-9a-fA-F]+$/.test(raw.trim()))
        id = parseInt(raw.trim(), 16);
      else if (typeof raw === "string" && /^\d+$/.test(raw.trim()))
        id = parseInt(raw.trim(), 10);
      if (id === null || id <= 0 || id > 4294967295)
        throw new TypeError("herdr.xWindowCapture({windowId}): windowId must be a nonzero 32-bit X window id (number, decimal, or 0x string)");
      if (!globalThis.__rtui_gesture)
        throw new Error("herdr.xWindowCapture is gesture-bound in herdr-rtui (#468): call it from a click/hotkey/key handler, not a timer/render/load");
      if (gestureEffects() >= 4)
        throw new Error("herdr.xWindowCapture: too many host effects in one gesture (max 4)");
      globalThis.__rtui_effects.push(["xWindowCapture", String(id)]);
      return null;
    },
    xWindowStop: () => {
      if (!globalThis.__rtui_gesture)
        throw new Error("herdr.xWindowStop is gesture-bound in herdr-rtui (#468): call it from a click/hotkey/key handler, not a timer/render/load");
      if (gestureEffects() >= 4)
        throw new Error("herdr.xWindowStop: too many host effects in one gesture (max 4)");
      globalThis.__rtui_effects.push(["xWindowStop", ""]);
      return null;
    },
    workdir: () => hostCall("workdir"),
    files: (dir) => hostCall("files", dir),
    readFile: (path) => hostCall("readFile", path),
    gitStatus: () => hostCall("gitStatus"),
    gitDiff: (path) => hostCall("gitDiff", path),
    // Upstream exec binding (#353, herdr.d.ts shape):
    // exec(command, args?, {cwd?, on?, timeout?}) resolves
    // {code, stdout, stderr, truncated} incl. non-zero
    // exits, rejects when it cannot start. Argv only — the
    // host never shell-interpolates. Real user environment,
    // 8 MiB/stream output cap, timeout ms default 30000
    // capped at 600000 (host clamps), stdin closed, max 4
    // concurrent. Not gesture-bound: gallery mods call it
    // in init with .catch. options.on (another machine via
    // herdr-core) rejects: unverified (#71). Demo/snapshot/
    // check reject clearly and never spawn (upstream check
    // runs init for real; rtui check stays side-effect
    // free). Validated again host-side; child_process
    // stays unsupported.
    exec: (command, args, options) => {
      const bad = (msg) => Promise.reject(new TypeError(msg));
      if (typeof command !== "string" || command.length === 0
          || command.length > 4096 || command.includes("\0"))
        return bad("herdr.exec(command, args?, options?): "
          + "command must be a non-empty string up to 4096 chars");
      const argv = (args === undefined || args === null) ? [] : args;
      if (!Array.isArray(argv) || argv.length > 256
          || argv.some((a) => typeof a !== "string"
              || a.length > 16384 || a.includes("\0")))
        return bad("herdr.exec: args must be an array of up to "
          + "256 strings, each up to 16384 chars");
      const opts = (options === undefined || options === null)
        ? {} : options;
      if (typeof opts !== "object" || Array.isArray(opts))
        return bad("herdr.exec: options must be an object");
      for (const k of Object.keys(opts))
        if (!["cwd", "on", "timeout"].includes(k))
          return bad("herdr.exec: unknown option " + JSON.stringify(k)
            + " rejected (allowed: cwd, on, timeout)");
      if (opts.on !== undefined && opts.on !== null)
        return Promise.reject(new Error(
          "herdr.exec: options.on (run on another machine) "
          + "is not supported in herdr-rtui yet — its "
          + "herdr-core params are unverified (#71)"));
      if (opts.cwd !== undefined && opts.cwd !== null
          && (typeof opts.cwd !== "string" || opts.cwd.length === 0
              || opts.cwd.length > 4096 || opts.cwd.includes("\0")))
        return bad("herdr.exec: options.cwd must be a non-empty "
          + "string up to 4096 chars");
      if (opts.timeout !== undefined && opts.timeout !== null
          && (typeof opts.timeout !== "number"
              || !Number.isFinite(opts.timeout) || opts.timeout <= 0))
        return bad("herdr.exec: options.timeout must be a "
          + "positive number of milliseconds");
      if (!globalThis.__rtui_host_requests)
        return Promise.reject(new Error(
          "herdr.exec is not available in demo/snapshot/check "
          + "(no host request dispatcher); run the TUI with live hc"));
      if (!d.live)
        return Promise.reject(new Error(
          "herdr.exec is not available in demo (no live hc)"));
      return globalThis.__rtui_host_request("exec", JSON.stringify({
        command, args: argv,
        options: {
          cwd: opts.cwd ?? null,
          on: null,
          timeout: opts.timeout ?? null,
        },
      }));
    },
    // Child session (refs #812, rtui extension): long-lived
    // argv-only child with LF-framed stdin/stdout, for
    // background agents/adapters speaking JSONL. Returns a
    // handle synchronously; spawn/write failures surface
    // through onExit({code: null, signal: null, error})
    // (spawn) or onStderr (write/close/kill), never as a
    // silent drop. Demo/snapshot/check throw and never
    // spawn, like exec. Caps: 4 live per mod (host also
    // enforces), 8 MiB per line named-fatal host-side.
    child: (spec) => {
      if (!spec || typeof spec !== "object" || Array.isArray(spec))
        throw new TypeError(
          "herdr.child({command, args?, cwd?, onLine?, "
          + "onStderr?, onExit?}): argument must be an object");
      for (const k of Object.keys(spec))
        if (!["command", "args", "cwd", "onLine", "onStderr",
              "onExit"].includes(k))
          throw new TypeError("herdr.child: unknown option "
            + JSON.stringify(k) + " rejected (allowed: command, "
            + "args, cwd, onLine, onStderr, onExit)");
      const command = spec.command;
      if (typeof command !== "string" || command.length === 0
          || command.length > 4096 || command.includes("\0"))
        throw new TypeError("herdr.child: command must be a "
          + "non-empty string up to 4096 chars");
      const argv = (spec.args === undefined || spec.args === null)
        ? [] : spec.args;
      if (!Array.isArray(argv) || argv.length > 256
          || argv.some((a) => typeof a !== "string"
              || a.length > 16384 || a.includes("\0")))
        throw new TypeError("herdr.child: args must be an array "
          + "of up to 256 strings, each up to 16384 chars");
      if (spec.cwd !== undefined && spec.cwd !== null
          && (typeof spec.cwd !== "string" || spec.cwd.length === 0
              || spec.cwd.length > 4096 || spec.cwd.includes("\0")))
        throw new TypeError("herdr.child: cwd must be a "
          + "non-empty string up to 4096 chars");
      for (const name of ["onLine", "onStderr", "onExit"])
        if (spec[name] !== undefined && spec[name] !== null
            && typeof spec[name] !== "function")
          throw new TypeError(
            "herdr.child: " + name + " must be a function");
      if (!globalThis.__rtui_host_requests)
        throw new Error("herdr.child is not available in "
          + "demo/snapshot/check (no host request dispatcher); "
          + "run the TUI with live hc");
      if (!d.live)
        throw new Error(
          "herdr.child is not available in demo (no live hc)");
      if (globalThis.__rtui_children.size >= 4)
        throw new Error("herdr.child: too many live child "
          + "sessions for this mod (max 4); close or kill one first");
      const id = ++globalThis.__rtui_child_seq;
      const entry = {
        onLine: spec.onLine ?? null,
        onStderr: spec.onStderr ?? null,
        onExit: spec.onExit ?? null,
        exited: false,
      };
      globalThis.__rtui_children.set(id, entry);
      const failExit = (e) => {
        if (entry.exited) return;
        entry.exited = true;
        globalThis.__rtui_children.delete(id);
        globalThis.__rtui_dirty = true;
        if (entry.onExit) entry.onExit({
          code: null, signal: null,
          error: String(e && e.message ? e.message : e),
        });
      };
      const failStderr = (e) => {
        if (entry.exited) return;
        globalThis.__rtui_dirty = true;
        if (entry.onStderr) entry.onStderr(
          String(e && e.message ? e.message : e));
      };
      globalThis.__rtui_host_request("childSpawn", JSON.stringify({
        child: id, command, args: argv, cwd: spec.cwd ?? null,
      })).catch(failExit);
      return {
        // One write = one LF frame (host adds the LF).
        write: (line) => {
          if (typeof line !== "string")
            throw new TypeError(
              "herdr.child write(line): line must be a string");
          if (line.includes("\n") || line.includes("\r"))
            throw new TypeError("herdr.child: write(line) takes "
              + "one line without LF/CR; the host adds the LF frame");
          if (entry.exited) return false;
          globalThis.__rtui_host_request("childWrite",
            JSON.stringify({ child: id, line })).catch(failStderr);
          return true;
        },
        // Graceful stdin EOF; lines may keep arriving.
        close: () => {
          if (entry.exited) return false;
          globalThis.__rtui_host_request("childClose",
            JSON.stringify({ child: id })).catch(failStderr);
          return true;
        },
        // Terminate the process group.
        kill: () => {
          if (entry.exited) return false;
          globalThis.__rtui_host_request("childKill",
            JSON.stringify({ child: id })).catch(failStderr);
          return true;
        },
      };
    },
    // Web publish bridge (refs #794, rtui-only): a mod
    // publishes plan items to the daemon brain, which
    // renders the web Plan page + dashboard needs-you.
    // webPublish(items, {ttlSecs?, note?}) replaces this
    // mod's items by stable id; brain stamps source/time,
    // caps + stale are brain-side. Declared actions only:
    // webWaitAction(id, timeoutMs?) resolves when a web
    // click lands (one click wins), webAckAction(id)
    // acks it. Demo/snapshot/check reject clearly.
    webPublish: (items, options) => {
      const bad = (msg) => Promise.reject(new TypeError(msg));
      if (!Array.isArray(items) || items.length > 200)
        return bad("herdr.webPublish(items): items must be an array of up to 200 plan items");
      const opts = (options === undefined || options === null) ? {} : options;
      if (typeof opts !== "object" || Array.isArray(opts))
        return bad("herdr.webPublish: options must be an object");
      for (const k of Object.keys(opts))
        if (!["ttlSecs", "note"].includes(k))
          return bad("herdr.webPublish: unknown option " + JSON.stringify(k)
            + " rejected (allowed: ttlSecs, note)");
      if (!globalThis.__rtui_host_requests)
        return Promise.reject(new Error(
          "herdr.webPublish is not available in demo/snapshot/check "
          + "(no host request dispatcher); run the TUI with live hc"));
      if (!d.live)
        return Promise.reject(new Error(
          "herdr.webPublish is not available in demo (no live hc)"));
      return globalThis.__rtui_host_request("webPublish", JSON.stringify({
        items, ttl_secs: opts.ttlSecs ?? null, note: opts.note ?? null,
      }));
    },
    webWaitAction: (id, timeoutMs) => {
      if (typeof id !== "string" || id.length === 0 || id.length > 64)
        return Promise.reject(new TypeError(
          "herdr.webWaitAction(id): id must be a plan item id string"));
      if (!globalThis.__rtui_host_requests || !d.live)
        return Promise.reject(new Error(
          "herdr.webWaitAction is not available in demo/snapshot/check"));
      return globalThis.__rtui_host_request("webWaitAction", JSON.stringify({
        card: id, timeout_ms: timeoutMs ?? 120000,
      }));
    },
    webAckAction: (id) => {
      if (typeof id !== "string" || id.length === 0 || id.length > 64)
        return Promise.reject(new TypeError(
          "herdr.webAckAction(id): id must be a plan item id string"));
      if (!globalThis.__rtui_host_requests || !d.live)
        return Promise.reject(new Error(
          "herdr.webAckAction is not available in demo/snapshot/check"));
      return globalThis.__rtui_host_request("webAckAction", JSON.stringify({
        card: id,
      }));
    },
    // httpGet (refs #795, rtui-only): GET-only JSON fetch
    // for board/gitea mods. Token by env-var NAME only —
    // the host reads it and sets Authorization itself;
    // the value never enters JS. https anywhere, http
    // loopback only, no redirects, 2MiB cap. Read-only
    // by construction: no method/body/header params.
    httpGet: (params) => {
      const bad = (msg) => Promise.reject(new TypeError(msg));
      if (!params || typeof params !== "object" || Array.isArray(params))
        return bad("herdr.httpGet({url, tokenEnv?, timeoutMs?}): params object required");
      for (const k of Object.keys(params))
        if (!["url", "tokenEnv", "timeoutMs"].includes(k))
          return bad("herdr.httpGet: unknown field " + JSON.stringify(k)
            + " rejected (allowed: url, tokenEnv, timeoutMs)");
      if (typeof params.url !== "string" || params.url.length === 0
          || params.url.length > 2048)
        return bad("herdr.httpGet: url must be a string up to 2048 chars");
      if (!globalThis.__rtui_host_requests || !d.live)
        return Promise.reject(new Error(
          "herdr.httpGet is not available in demo/snapshot/check"));
      return globalThis.__rtui_host_request("httpGet", JSON.stringify({
        url: params.url,
        tokenEnv: params.tokenEnv ?? null,
        timeoutMs: params.timeoutMs ?? null,
      }));
    },
    // hc, two shapes. Upstream argv form hc(args[]):
    // execs the discovered hc binary exactly like
    // herdr-app (cwd=home, 30 s, 8 MiB/stream truncated
    // silently, nonzero resolves as code, rejects only
    // spawn failure/timeout; --check runs it for real,
    // checking() tells the mod). Every command/flag
    // passes through (machine ls, network status,
    // label, --on, ...). Non-string entries are dropped
    // and a non-array means no args, matching upstream
    // strings(); rtui bounds argv count/length like
    // exec. Demo/snapshot reject (no upstream
    // equivalent; fake data must not claim real).
    // Typed hc(method, params) below is the rtui
    // extension: allowlisted terminal.run/wait/read/list
    // only, per-method timeout + 256 KiB caps,
    // demo/check/snapshot reject. Trusted mods, not a
    // sandbox — same model as upstream and exec.
    hc: (method, params, opts) => {
      if (typeof method !== "string") {
        const argv = (Array.isArray(method) ? method : [])
          .filter((a) => typeof a === "string");
        if (argv.length > 256
            || argv.some((a) => a.length > 16384
                || a.includes("\0")))
          return Promise.reject(new TypeError(
            "herdr.hc(args): args must be up to 256 strings, "
            + "each up to 16384 chars"));
        if (!globalThis.__rtui_host_requests)
          return Promise.reject(new Error(
            "herdr.hc is not available in snapshot "
            + "(no host request dispatcher); run the TUI "
            + "with live hc or --check"));
        if (d.demo || (!d.live && !d.checking))
          return Promise.reject(new Error(
            "herdr.hc is not available in demo (no live hc)"));
        return globalThis.__rtui_host_request("hc",
          JSON.stringify({ argv }));
      }
      const m = method;
      const allowed = ["terminal.run", "terminal.wait",
        "terminal.read", "terminal.list"];
      if (!allowed.includes(m))
        return Promise.reject(new Error(
          "herdr.hc(\"" + m + "\") is not allowed in herdr-rtui: "
          + "typed allowlist is " + allowed.join(", ")
          + " (unverified methods are not sent, #71)"));
      if (!globalThis.__rtui_host_requests)
        return Promise.reject(new Error(
          "herdr.hc is not available in demo/snapshot/check "
          + "(no host request dispatcher); run the TUI with live hc"));
      if (!d.live)
        return Promise.reject(new Error(
          "herdr.hc is not available in demo (no live hc)"));
      const p = params === undefined || params === null ? {} : params;
      if (typeof p !== "object" || Array.isArray(p))
        return Promise.reject(new TypeError(
          "herdr.hc(method, params): params must be an object"));
      let timeoutMs = null;
      if (opts && opts.timeoutMs !== undefined) {
        timeoutMs = Number(opts.timeoutMs);
        if (!Number.isFinite(timeoutMs) || timeoutMs <= 0)
          return Promise.reject(new TypeError(
            "herdr.hc opts.timeoutMs must be a positive number"));
        timeoutMs = Math.floor(timeoutMs);
      }
      return globalThis.__rtui_host_request("hc",
        JSON.stringify({ method: m, params: p, timeout_ms: timeoutMs }));
    },
    // Typed worktree binding: create/list/remove/collect
    // only, repo host-derived from the selected terminal's
    // cwd (params.repo rejected host-side), validated again
    // host-side with per-action timeout + result caps.
    // Generic run stays denied (#119). Demo/check/
    // snapshot reject clearly, like hc.
    worktree: (action, params, opts) => {
      const a = String(action ?? "");
      const allowed = ["create", "list", "remove", "collect"];
      if (!allowed.includes(a))
        return Promise.reject(new Error(
          "herdr.worktree(\"" + a + "\") is not allowed in herdr-rtui: "
          + "typed actions are " + allowed.join(", ")));
      if (!globalThis.__rtui_host_requests)
        return Promise.reject(new Error(
          "herdr.worktree is not available in demo/snapshot/check "
          + "(no host request dispatcher); run the TUI with live hc"));
      if (!d.live)
        return Promise.reject(new Error(
          "herdr.worktree is not available in demo (no live hc)"));
      const p = params === undefined || params === null ? {} : params;
      if (typeof p !== "object" || Array.isArray(p))
        return Promise.reject(new TypeError(
          "herdr.worktree(action, params): params must be an object"));
      let timeoutMs = null;
      if (opts && opts.timeoutMs !== undefined) {
        timeoutMs = Number(opts.timeoutMs);
        if (!Number.isFinite(timeoutMs) || timeoutMs <= 0)
          return Promise.reject(new TypeError(
            "herdr.worktree opts.timeoutMs must be a positive number"));
        timeoutMs = Math.floor(timeoutMs);
      }
      return globalThis.__rtui_host_request("worktree",
        JSON.stringify({ action: a, params: p, timeout_ms: timeoutMs }));
    },
    // Typed llmComplete binding: configured provider/model
    // only, keys host-side (api_key_env in herdr-cm config),
    // budgets host-enforced. No generic fetch, no key
    // ever in mod JS (unknown params incl. apiKey reject
    // host-side). Demo/check/snapshot reject clearly.
    llmComplete: (params, opts) => {
      if (!globalThis.__rtui_host_requests)
        return Promise.reject(new Error(
          "herdr.llmComplete is not available in demo/snapshot/check "
          + "(no host request dispatcher); run the TUI live"));
      if (!d.live)
        return Promise.reject(new Error(
          "herdr.llmComplete is not available in demo (no live hc)"));
      const p = params === undefined || params === null ? {} : params;
      if (typeof p !== "object" || Array.isArray(p))
        return Promise.reject(new TypeError(
          "herdr.llmComplete(params): params must be an object"));
      let timeoutMs = null;
      const t = (opts && opts.timeoutMs !== undefined)
        ? opts.timeoutMs : p.timeoutMs;
      if (t !== undefined) {
        timeoutMs = Number(t);
        if (!Number.isFinite(timeoutMs) || timeoutMs <= 0)
          return Promise.reject(new TypeError(
            "herdr.llmComplete opts.timeoutMs must be a positive number"));
        timeoutMs = Math.floor(timeoutMs);
      }
      const { timeoutMs: _drop, ...rest } = p;
      return globalThis.__rtui_host_request("llmComplete",
        JSON.stringify({ params: rest, timeout_ms: timeoutMs }));
    },
    // Typed bundle binding (refs #537, rtui extension, no
    // upstream equivalent): native fetch/sha256/extract/flip
    // primitives jailed to params.root, so a trusted mod can
    // self-upgrade a bundle dir with no external runtime or
    // curl/tar/sha256sum. Not a generic fetch/fs: typed
    // actions only, unknown params reject host-side, https
    // only (http loopback for tests/local mirror), size caps
    // host-enforced. Demo/check/snapshot reject clearly.
    bundle: (action, params, opts) => {
      const a = String(action ?? "");
      const allowed = ["fetch", "sha256", "extract", "read",
        "write", "stat", "list", "mkdir", "copy", "rename",
        "remove", "flip", "swap", "chmod"];
      if (!allowed.includes(a))
        return Promise.reject(new Error(
          "herdr.bundle(\"" + a + "\") is not allowed in herdr-rtui: "
          + "typed actions are " + allowed.join(", ")));
      if (!globalThis.__rtui_host_requests)
        return Promise.reject(new Error(
          "herdr.bundle is not available in demo/snapshot/check "
          + "(no host request dispatcher); run the TUI with live hc"));
      if (!d.live)
        return Promise.reject(new Error(
          "herdr.bundle is not available in demo (no live hc)"));
      const p = params === undefined || params === null ? {} : params;
      if (typeof p !== "object" || Array.isArray(p))
        return Promise.reject(new TypeError(
          "herdr.bundle(action, params): params must be an object"));
      if (typeof p.root !== "string" || p.root.length === 0)
        return Promise.reject(new TypeError(
          "herdr.bundle(action, params): params.root must be an "
          + "absolute bundle directory path"));
      let timeoutMs = null;
      const t = (opts && opts.timeoutMs !== undefined)
        ? opts.timeoutMs : p.timeoutMs;
      if (t !== undefined && t !== null) {
        timeoutMs = Number(t);
        if (!Number.isFinite(timeoutMs) || timeoutMs <= 0)
          return Promise.reject(new TypeError(
            "herdr.bundle opts.timeoutMs must be a positive number"));
        timeoutMs = Math.floor(timeoutMs);
      }
      return globalThis.__rtui_host_request("bundle",
        JSON.stringify({ action: a, params: p, timeout_ms: timeoutMs }));
    },
    // Compat: same guarded read as readFile(), promise of text.
    readTextFile: (path) => {
      try { return Promise.resolve(hostCall("readFile", path).text); }
      catch (e) { return Promise.reject(e); }
    },
    writeTextFile: unsupportedAsync("writeTextFile"),
    knownAgents: unsupported("knownAgents"),
    pickFolder: unsupportedAsync("pickFolder"),
    pickFiles: unsupportedAsync("pickFiles"),
    // Notify: queue without a gesture (async completion
    // notifications); host rate-limits/coalesces, shows
    // status + bell/OSC. Returns true if queued, false if
    // the queue is full (dropped, never throws). Accepts
    // {title, body} or (title, body).
    notify: (a, b) => {
      let title = "", body = "";
      if (a && typeof a === "object") {
        title = String(a.title ?? "");
        body = String(a.body ?? a.message ?? "");
      } else {
        title = String(a ?? "");
        body = String(b ?? "");
      }
      if (!title && !body) return false;
      const queued = globalThis.__rtui_effects
        .filter((e) => e[0] === "notify").length;
      if (queued >= 8) return false;
      globalThis.__rtui_effects.push(
        ["notify", title.slice(0, 200), body.slice(0, 1000)]);
      return true;
    },
    // Handover hint: display-only state for the host CM
    // slot. Allowlist only; anything else is dropped.
    handoverState: (state) => {
      const s = String(state ?? "");
      if (!["running", "waiting", "idle", "error"].includes(s))
        return false;
      globalThis.__rtui_effects.push(["handoverState", s]);
      return true;
    },
    nextCommand: unsupportedAsync("nextCommand"),
    watchFolder: unsupportedAsync("watchFolder"),
    terminalRows: unsupportedAsync("terminalRows"),
    updates: unsupportedAsync("updates"),
    telemetry: () => null,
  };
})();
"##;

/// Host-driven timers + render extraction, injected before the
/// mod runs. The clock is virtual (`__rtui_now`, ms since load):
/// the host advances it on each tick, so timers only fire when
/// the host ticks and tests can advance time deterministically.
/// Bounds: 64 live timers, interval >= 50 ms, 256 firings/tick,
/// missed interval beats skipped, throwing interval cancelled.
#[cfg(feature = "quickjs")]
const ASYNC_RUNTIME: &str = r#"
globalThis.__rtui_now = 0;
globalThis.__rtui_module = { done: false, error: null, ns: null };
globalThis.__rtui_render_state = null;
globalThis.__rtui_hotkey_regs = [];
globalThis.__rtui_hotkeys_json = () => {
  const out = [];
  const add = (k, a) => { if (typeof k === "string" && typeof a === "string") out.push([k, a]); };
  const ns = globalThis.__rtui_module && globalThis.__rtui_module.ns;
  const hk = ns && ns.hotkeys;
  if (Array.isArray(hk)) for (const e of hk) {
    if (Array.isArray(e)) add(e[0], e[1]);
    else if (e && typeof e === "object") add(e.key, e.action);
  } else if (hk && typeof hk === "object")
    for (const [k, a] of Object.entries(hk)) add(k, a);
  for (const [k, a] of globalThis.__rtui_hotkey_regs) add(k, a);
  return JSON.stringify(out);
};
(() => {
  const timers = new Map();
  let nextId = 1;
  const MAX_TIMERS = 64, MIN_INTERVAL = 50, MAX_FIRINGS = 256;
  const schedule = (cb, delay, interval, args) => {
    if (typeof cb !== "function")
      throw new TypeError("setTimeout/setInterval: callback must be a function");
    if (timers.size >= MAX_TIMERS)
      throw new Error("mod: too many timers (max " + MAX_TIMERS + " live)");
    let d = Number(delay);
    if (!Number.isFinite(d) || d < 0) d = 0;
    d = Math.min(d, 2147483647);
    if (interval) d = Math.max(d, MIN_INTERVAL);
    const id = nextId++;
    timers.set(id, { due: globalThis.__rtui_now + d,
                     interval: interval ? d : null, cb, args });
    return id;
  };
  globalThis.setTimeout = (cb, delay, ...args) => schedule(cb, delay, false, args);
  globalThis.setInterval = (cb, delay, ...args) => schedule(cb, delay, true, args);
  globalThis.clearTimeout = (id) => { timers.delete(id); };
  globalThis.clearInterval = (id) => { timers.delete(id); };
  globalThis.sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  if (typeof globalThis.queueMicrotask !== "function")
    globalThis.queueMicrotask = (cb) => { Promise.resolve().then(cb); };
  const errText = (e) => String(e) + ((e && e.stack) ? "\n" + e.stack : "");
  globalThis.__rtui_fire_due = (now) => {
    globalThis.__rtui_now = now;
    let fired = 0, firstError = null;
    while (fired < MAX_FIRINGS) {
      let best = null, bestId = null;
      for (const [id, t] of timers) {
        if (t.due <= now && (best === null || t.due < best.due ||
            (t.due === best.due && id < bestId))) { best = t; bestId = id; }
      }
      if (best === null) break;
      if (best.interval === null) timers.delete(bestId);
      else best.due = now + best.interval; // skip missed beats
      fired++;
      try { best.cb(...best.args); }
      catch (e) {
        if (firstError === null) firstError = errText(e);
        timers.delete(bestId); // a throwing interval is cancelled
      }
    }
    return JSON.stringify({ fired, error: firstError, timers: timers.size });
  };
  globalThis.__rtui_status = () => {
    let nextDue = null;
    for (const t of timers.values())
      if (nextDue === null || t.due < nextDue) nextDue = t.due;
    const rs = globalThis.__rtui_render_state;
    return JSON.stringify({
      module_done: !!globalThis.__rtui_module.done,
      module_error: globalThis.__rtui_module.error,
      render_pending: !!rs && !rs.done,
      render_done: !!rs && rs.done,
      timers: timers.size,
      pending_requests: globalThis.__rtui_pending
        ? globalThis.__rtui_pending.size : 0,
      children: globalThis.__rtui_children
        ? globalThis.__rtui_children.size : 0,
      dirty: !!globalThis.__rtui_dirty,
      next_due: nextDue,
      now: globalThis.__rtui_now,
    });
  };
  // Extract the current tree as a JSON envelope:
  // {tree, kind} | {pending, kind} | {error}. A render function
  // is called; an async render is started once and its result
  // collected on a later extract (host ticks in between).
  globalThis.__rtui_extract = () => {
    try {
      const m = globalThis.__rtui_module;
      if (m.error) return JSON.stringify({ error: m.error });
      if (!m.done) return JSON.stringify({ pending: true, kind: "pending" });
      const rs = globalThis.__rtui_render_state;
      if (rs) {
        if (!rs.done) return JSON.stringify({ pending: true, kind: "render" });
        globalThis.__rtui_render_state = null;
        if (rs.error) return JSON.stringify({ error: rs.error });
        return JSON.stringify({ tree: rs.json, kind: "render" });
      }
      globalThis.__rtui_dirty = false;
      const ns = m.ns || {};
      let cand = ns.default !== undefined ? ns.default
        : ns.render !== undefined ? ns.render : ns.tree;
      if (cand === undefined)
        return JSON.stringify({ error: "mod: JS error: mod has no default export" });
      const normTree = (v) => {
        if (typeof v === "string" || typeof v === "number")
          return { type: "text", text: String(v) };
        if (v && v.type) return v;
        if (v && v.__rtui_entity) return normTree(v.instance.render(globalThis.__rtui_cx));
        if (v && typeof v.render === "function")
          return normTree(v.render(globalThis.__rtui_cx));
        return v;
      };
      globalThis.__rtui_norm_tree = normTree;
      // gpui View subclass default export: instantiate once,
      // init(props, cx) once, render(cx) on each extract.
      if (typeof cand === "function" && cand.prototype
          && typeof cand.prototype.render === "function") {
        if (!globalThis.__rtui_view_instance) {
          const inst = new cand({});
          globalThis.__rtui_view_instance = inst;
          if (typeof inst.init === "function")
            inst.init({}, globalThis.__rtui_cx);
        }
        const inst = globalThis.__rtui_view_instance;
        cand = () => inst.render(globalThis.__rtui_cx);
      } else if (cand && typeof cand.render === "function" && !cand.type && cand.constructor !== Object) {
        const inst = cand;
        cand = () => inst.render(globalThis.__rtui_cx);
      }
      if (typeof cand === "function") {
        const result = cand(globalThis.__rtui_cx);
        if (result && typeof result.then === "function") {
          const state = { done: false, error: null, json: null };
          globalThis.__rtui_render_state = state;
          result.then(
            (v) => { state.done = true;
                     try { state.json = JSON.stringify(globalThis.__rtui_norm_tree(v)); }
                     catch (e) { state.error = "mod: JS error: " + errText(e); }
                     if (state.json === undefined && !state.error)
                       state.error = "mod: JS error: render() returned undefined"; },
            (e) => { state.done = true;
                     state.error = "mod: JS error: " + errText(e); });
          return JSON.stringify({ pending: true, kind: "render" });
        }
        const json = JSON.stringify(normTree(result));
        if (json === undefined)
          return JSON.stringify({ error: "mod: JS error: render() returned undefined" });
        return JSON.stringify({ tree: json, kind: "render" });
      }
      const json = JSON.stringify(normTree(cand));
      if (json === undefined)
        return JSON.stringify({ error: "mod: JS error: default export is not a tree" });
      return JSON.stringify({ tree: json, kind: "static" });
    } catch (e) {
      return JSON.stringify({ error: "mod: JS error: " + errText(e) });
    }
  };
  // Host key/click routing into a mod Input (#413). Ops:
  // focus|blur|insert(text)|paste(text)|backspace|delete|
  // left|right|home|end|kill_line|kill_to_end|delete_word|
  // set|submit. Editing matches the pane input line (Ctrl+A/E/
  // U/K/W). change fires per value edit with value()
  // already current; submit stays focused, the mod decides
  // clear/blur. Paste folds newlines to spaces, capped.
  globalThis.__rtui_input = (id, op, text) => {
    const rec = globalThis.__rtui_inputs
      ? globalThis.__rtui_inputs.get(id) : null;
    if (!rec) return JSON.stringify({ handled: false });
    const errText2 = (e) => String(e) + ((e && e.stack) ? "\n" + e.stack : "");
    let error = null;
    const fire = (ev) => {
      const e = globalThis.__rtui_input_fire(rec, ev);
      if (e && !error) error = errText2(e);
    };
    globalThis.__rtui_effects = globalThis.__rtui_effects
      .filter((e) => e[0] === "notify" || e[0] === "setBadge" || e[0] === "run");
    globalThis.__rtui_gesture = true;
    try {
      const chars = [...rec.value];
      rec.cursor = Math.max(0, Math.min(rec.cursor, chars.length));
      let edited = false;
      const setChars = (next, cursor) => {
        rec.value = next.join("");
        rec.cursor = Math.max(0, Math.min(cursor, next.length));
        edited = true;
      };
      switch (op) {
        case "focus": globalThis.__rtui_input_focus(rec, true); break;
        case "blur": globalThis.__rtui_input_focus(rec, false); break;
        case "insert":
        case "paste": {
          const clean = [...(rec.multiline
            ? String(text ?? "").replace(/\r\n|\r/g, "\n")
                .replace(/\t/g, "  ")
                .replace(/[\u0000-\u0009\u000b-\u001f\u007f]/g, "")
            : String(text ?? "").replace(/\r\n|\r|\n|\t/g, " ")
                .replace(/[\u0000-\u001f\u007f]/g, ""))]
            .slice(0, 16384);
          if (clean.length) {
            chars.splice(rec.cursor, 0, ...clean);
            setChars(chars.slice(0, 16384), rec.cursor + clean.length);
          }
          break;
        }
        case "backspace":
          if (rec.cursor > 0) {
            chars.splice(rec.cursor - 1, 1);
            setChars(chars, rec.cursor - 1);
          }
          break;
        case "delete":
          if (rec.cursor < chars.length) {
            chars.splice(rec.cursor, 1);
            setChars(chars, rec.cursor);
          }
          break;
        case "left": rec.cursor = Math.max(0, rec.cursor - 1); break;
        case "right":
          rec.cursor = Math.min(chars.length, rec.cursor + 1); break;
        case "newline":
          if (rec.multiline) {
            chars.splice(rec.cursor, 0, "\n");
            setChars(chars.slice(0, 16384), rec.cursor + 1);
          }
          break;
        case "up":
        case "down": {
          if (!rec.multiline) break;
          // Logical-line movement, same column (soft-wrap
          // visual rows are render-only; documented).
          const before = chars.slice(0, rec.cursor);
          const lineStart = before.lastIndexOf("\n") + 1;
          const col = rec.cursor - lineStart;
          if (op === "up") {
            if (lineStart === 0) { rec.cursor = 0; break; }
            const prevEnd = lineStart - 1;
            const prevStart =
              chars.slice(0, prevEnd).lastIndexOf("\n") + 1;
            rec.cursor = Math.min(prevStart + col, prevEnd);
          } else {
            const nl = chars.indexOf("\n", rec.cursor);
            if (nl < 0) { rec.cursor = chars.length; break; }
            const nextStart = nl + 1;
            let nextEnd = chars.indexOf("\n", nextStart);
            if (nextEnd < 0) nextEnd = chars.length;
            rec.cursor = Math.min(nextStart + col, nextEnd);
          }
          break;
        }
        case "home":
          rec.cursor = rec.multiline
            ? chars.slice(0, rec.cursor).lastIndexOf("\n") + 1
            : 0;
          break;
        case "end": {
          if (!rec.multiline) { rec.cursor = chars.length; break; }
          const nl = chars.indexOf("\n", rec.cursor);
          rec.cursor = nl < 0 ? chars.length : nl;
          break;
        }
        case "kill_line": {
          if (!rec.multiline) {
            if (chars.length) setChars([], 0);
            break;
          }
          const start =
            chars.slice(0, rec.cursor).lastIndexOf("\n") + 1;
          if (start < rec.cursor)
            setChars(chars.slice(0, start)
              .concat(chars.slice(rec.cursor)), start);
          break;
        }
        case "kill_to_end": {
          const end = rec.multiline
            ? (() => { const nl = chars.indexOf("\n", rec.cursor);
                       return nl < 0 ? chars.length : nl; })()
            : chars.length;
          if (rec.cursor < end)
            setChars(chars.slice(0, rec.cursor)
              .concat(chars.slice(end)), rec.cursor);
          break;
        }
        case "delete_word": {
          let start = rec.cursor;
          while (start > 0 && /\s/.test(chars[start - 1])) start--;
          while (start > 0 && !/\s/.test(chars[start - 1])) start--;
          if (start < rec.cursor)
            setChars(chars.slice(0, start).concat(chars.slice(rec.cursor)), start);
          break;
        }
        case "set": {
          // Replace the whole value (panel wire submit,
          // refs #673 B2): same cleaning/cap as paste,
          // change fires via `edited`.
          const clean = [...(rec.multiline
            ? String(text ?? "").replace(/\r\n|\r/g, "\n")
                .replace(/\t/g, "  ")
                .replace(/[\u0000-\u0009\u000b-\u001f\u007f]/g, "")
            : String(text ?? "").replace(/\r\n|\r|\n|\t/g, " ")
                .replace(/[\u0000-\u001f\u007f]/g, ""))]
            .slice(0, 16384);
          setChars(clean, clean.length);
          break;
        }
        case "submit": fire("submit"); break;
        default: return JSON.stringify({ handled: false });
      }
      if (edited) fire("change");
      globalThis.__rtui_dirty = true;
      return JSON.stringify({ handled: true, error });
    } catch (e) {
      return JSON.stringify({ handled: true, error: errText2(e) });
    } finally {
      globalThis.__rtui_gesture = false;
    }
  };
  // Dispatch a compat on_click handler by its generated id.
  // Handler receives (event, cx) herdr-app style; cx.notify()
  // marks dirty so the host re-renders.
  globalThis.__rtui_click = (action) => {
    const fn = globalThis.__rtui_click_handlers.get(action);
    if (!fn) return JSON.stringify({ handled: false });
  // Preserve queued notify/setBadge effects (not
  // gesture-bound); stale gesture effects from an
  // undrained entry drop.
  globalThis.__rtui_effects = globalThis.__rtui_effects
    .filter((e) => e[0] === "notify" || e[0] === "setBadge" || e[0] === "run");
  globalThis.__rtui_gesture = true;
    try {
      const r = fn({ click_count: 1,
                     modifiers: { shift: false, control: false,
                                  alt: false, platform: false,
                                  function: false } },
                   globalThis.__rtui_cx);
      if (r && typeof r.catch === "function")
        r.catch((e) => { globalThis.__rtui_dirty = true; });
      return JSON.stringify({ handled: true });
    } catch (e) {
      return JSON.stringify({ handled: true, error: errText(e) });
  } finally {
    // Async continuations after the handler returns are not a gesture.
    globalThis.__rtui_gesture = false;
  }
  };
})();
"#;

/// Source of the virtual `"herdr"` module. Functions delegate to
/// the `herdr` global at call time, so they always see this
/// load's snapshot data. Includes herdr-app compat exports
/// (`agents` / `spaces` / `panes` / `props` / `theme` /
/// `platform`); unsupported host APIs throw clearly.
#[cfg(feature = "quickjs")]
const HERDR_MODULE: &str = r#"
const h = () => globalThis.herdr;
export const terminals = () => h().terminals();
export const machines = () => h().machines();
export const source = () => h().source();
export const live = () => h().live();
export const selected = () => h().selected();
export const selectedMachine = () => h().selectedMachine();
export const machineExec = (...a) => h().machineExec(...a);
export const runOn = (...a) => h().runOn(...a);
export const inviteCreate = (...a) => h().inviteCreate(...a);
export const inviteList = (...a) => h().inviteList(...a);
export const inviteCancel = (...a) => h().inviteCancel(...a);
export const focused = () => h().focused();
export const platform = () => h().platform();
export const capabilities = () => h().capabilities();
export const hotkey = (k, a) => h().hotkey(k, a);
export const changelog = () => h().changelog();
export const action = (n, fn) => h().action(n, fn);
export const copyText = (t) => h().copyText(t);
export const openUrl = (u) => h().openUrl(u);
export const reportIssue = () => h().reportIssue();
export const prefix = () => h().prefix();
export const helpSections = () => h().helpSections();
export const workdir = () => h().workdir();
export const files = (dir) => h().files(dir);
export const readFile = (path) => h().readFile(path);
export const gitStatus = () => h().gitStatus();
export const gitDiff = (path) => h().gitDiff(path);
export const agents = () => h().agents();
export const spaces = () => h().spaces();
export const panes = () => h().panes();
export const props = () => h().props();
export const theme = () => h().theme();
export const themes = () => h().themes();
export const shared = (k) => h().shared(k);
export const setShared = (k, v) => h().setShared(k, v);
export const run = (n, a) => h().run(n, a);
export const checking = () => h().checking();
export const home = () => h().home();
export const username = () => h().username();
export const exeDir = () => h().exeDir();
export const herdrCmConfig = () => h().herdrCmConfig();
export const appHome = () => h().appHome();
export const layouts = () => h().layouts();
export const layout = () => h().layout();
export const layoutOptions = () => h().layoutOptions();
export const commands = () => h().commands();
export const keys = () => h().keys();
export const fonts = () => h().fonts();
export const settings = () => h().settings();
export const window = () => h().window();
export const placement = () => h().placement();
export const setWindowTitle = (x) => h().setWindowTitle(x);
export const setBadge = (x) => h().setBadge(x);
export const playSound = (x) => h().playSound(x);
export const setAgentOrder = (x) => h().setAgentOrder(x);
export const closeOverlay = (x) => h().closeOverlay(x);
export const telemetry = () => h().telemetry();
export const exec = (...a) => h().exec(...a);
export const child = (spec) => h().child(spec);
export const webPublish = (...a) => h().webPublish(...a);
export const webWaitAction = (...a) => h().webWaitAction(...a);
export const webAckAction = (...a) => h().webAckAction(...a);
export const httpGet = (...a) => h().httpGet(...a);
export const hc = (...a) => h().hc(...a);
export const worktree = (...a) => h().worktree(...a);
export const llmComplete = (...a) => h().llmComplete(...a);
export const bundle = (...a) => h().bundle(...a);
export const readTextFile = (...a) => h().readTextFile(...a);
export const writeTextFile = (...a) => h().writeTextFile(...a);
export const knownAgents = (...a) => h().knownAgents(...a);
export const pickFolder = (...a) => h().pickFolder(...a);
export const pickFiles = (...a) => h().pickFiles(...a);
export const openOverlay = (...a) => h().openOverlay(...a);
export const xWindowCapture = (...a) => h().xWindowCapture(...a);
export const xWindowStop = (...a) => h().xWindowStop(...a);
export const notify = (...a) => h().notify(...a);
export const handoverState = (...a) => h().handoverState(...a);
export const nextCommand = (...a) => h().nextCommand(...a);
export const watchFolder = (...a) => h().watchFolder(...a);
export const terminalRows = (...a) => h().terminalRows(...a);
export const updates = () => h().updates();
export default globalThis.herdr;
"#;

/// Virtual builder modules. `"ratatui-shell"` is the native
/// vocabulary; `"gpui-kit"` / `"gpui"` / `"gpui-base"` are the
/// herdr-app compat aliases (fluent builders, `View`, `cx`
/// helpers, gpui-base components). Extra exports beyond the
/// real gpui modules are harmless conveniences.
#[cfg(feature = "quickjs")]
const BUILDERS_MODULE: &str = r#"
export const v_flex = globalThis.v_flex;
export const h_flex = globalThis.h_flex;
export const div = globalThis.div;
export const text = globalThis.text;
export const paragraph = globalThis.paragraph;
export const button = globalThis.button;
export const list = globalThis.list;
export const uniform_list = globalThis.uniform_list;
export const table = globalThis.table;
export const pty_pane = globalThis.pty_pane;
export const canvas = globalThis.canvas;
export const flowchart = globalThis.flowchart;
export const paint_path = globalThis.paint_path;
export const svg = globalThis.svg;
export const image = globalThis.image;
export const sleep = globalThis.sleep;
export const View = globalThis.View;
export const cx = globalThis.__rtui_cx;
export const platform = "rtui";
export const Button = globalThis.Button;
export const Link = globalThis.Link;
export const Checkbox = globalThis.Checkbox;
export const Switch = globalThis.Switch;
export const Tabs = globalThis.Tabs;
export const Tab = globalThis.Tab;
export const Progress = globalThis.Progress;
export const TextView = globalThis.TextView;
export const InputState = globalThis.InputState;
export const Input = globalThis.Input;
export const EditorState = globalThis.EditorState;
export const Editor = globalThis.Editor;
export const ScrollHandle = globalThis.ScrollHandle;
export const Scrollbar = globalThis.Scrollbar;
export const v_virtual_list = globalThis.v_virtual_list;
export const PathBuilder = globalThis.PathBuilder;
export const Background = globalThis.Background;
export const Popup = globalThis.Popup;
export const HoverCard = globalThis.HoverCard;
export const Popover = globalThis.Popover;
export const TextareaState = globalThis.TextareaState;
export const Textarea = globalThis.Textarea;
export const VirtualListScrollHandle = globalThis.VirtualListScrollHandle;
export const SliderState = globalThis.SliderState;
export const Slider = globalThis.Slider;
export const SliderTrack = globalThis.SliderTrack;
export const SliderThumb = globalThis.SliderThumb;
export const SliderIndicator = globalThis.SliderIndicator;
export const Select = globalThis.Select;
export const NumberInput = globalThis.NumberInput;
export default { v_flex, h_flex, div, text, paragraph, button, list,
  uniform_list, table, pty_pane, canvas, flowchart, paint_path, svg, image, sleep,
  View, cx, platform,
  Button, Link, Checkbox, Switch, Tabs, Tab, Progress, TextView,
  InputState, Input, EditorState, Editor, ScrollHandle, Scrollbar,
  v_virtual_list, PathBuilder, Background, Popup, HoverCard, Popover,
  TextareaState, Textarea, VirtualListScrollHandle, SliderState,
  Slider, SliderTrack, SliderThumb, SliderIndicator, Select,
  NumberInput };
"#;

/// Node builtin stub modules for the names with no real
/// implementation yet (fs, os, child_process, util, events).
/// buffer/crypto/path/url/zlib are real now, via
/// `quickjs-jit-stdlib` (see STDLIB_MODULES). rtui mods have
/// no file/process access: reads degrade to empty,
/// writes/process spawning throw a clear error. This lets
/// such mods load and render their UI instead of failing
/// module resolution.
#[cfg(feature = "quickjs")]
const NODE_STUB_MODULE: &str = r#"
const unsupported = (what) => () => {
  throw new Error(what + " is not supported in herdr-rtui mods");
};
export const readFile = async () => "";
export const readdir = async () => [];
export const stat = async () => { throw new Error("ENOENT (rtui stub)"); };
export const lstat = stat;
export const access = async () => { throw new Error("ENOENT (rtui stub)"); };
export const writeFile = unsupported("fs.writeFile");
export const mkdir = unsupported("fs.mkdir");
export const unlink = unsupported("fs.unlink");
export const rm = unsupported("fs.rm");
export const rename = unsupported("fs.rename");
export const copyFile = unsupported("fs.copyFile");
export const readFileSync = () => "";
export const readdirSync = () => [];
export const existsSync = () => false;
export const statSync = () => { throw new Error("ENOENT (rtui stub)"); };
export const writeFileSync = unsupported("fs.writeFileSync");
export const mkdirSync = unsupported("fs.mkdirSync");
export const constants = {};
export const promises = { readFile, readdir, stat, writeFile, mkdir, unlink };
export const platform = () => "linux";
export const homedir = () => "/";
export const tmpdir = () => "/tmp";
export const arch = () => "x64";
export const hostname = () => "rtui";
export const cpus = () => [];
export const totalmem = () => 0;
export const freemem = () => 0;
export const spawn = unsupported("child_process.spawn");
export const exec = unsupported("child_process.exec");
export const execFile = unsupported("child_process.execFile");
export const execSync = unsupported("child_process.execSync");
export const spawnSync = unsupported("child_process.spawnSync");
export const promisify = (fn) => (...a) => Promise.resolve(fn(...a));
export const inspect = (v) => String(v);
export class EventEmitter {
  constructor() { this._h = {}; }
  on(ev, fn) { (this._h[ev] ||= []).push(fn); return this; }
  once(ev, fn) { return this.on(ev, fn); }
  emit(ev, ...a) { for (const fn of this._h[ev] || []) fn(...a); return true; }
  removeAllListeners() { this._h = {}; return this; }
}
export default { readFile, readdir, stat, writeFile, mkdir, unlink,
  readFileSync, readdirSync, existsSync, statSync, writeFileSync,
  constants, promises, platform, homedir, tmpdir, arch, hostname,
  spawn, exec, execFile, promisify, inspect, EventEmitter };
"#;

#[cfg(feature = "quickjs")]
const NODE_MODULES: &[&str] = &[
    "fs", "fs/promises", "node:fs", "node:fs/promises", "os",
    "node:os", "child_process", "node:child_process", "util",
    "node:util", "events", "node:events",
];

/// Real standard modules from `quickjs-jit-stdlib` (LLRT), the
/// same facade upstream herdr-app registers: buffer, crypto,
/// path, url, zlib. `node:` spellings resolve to the same
/// module (hr mods used them against the old stubs; upstream
/// only registers the bare names).
#[cfg(feature = "quickjs")]
const STDLIB_MODULES: &[&str] = &["buffer", "crypto", "path", "url", "zlib"];

#[cfg(feature = "quickjs")]
const VIRTUAL_MODULES: &[&str] =
    &["herdr", "ratatui-shell", "gpui-kit", "gpui-base", "gpui"];

/// Resolve a relative specifier against the importing module's
/// path. Returns the canonical file path. Only `.js` / `.mjs`
/// files load; an extensionless specifier tries `.js`, then `.mjs`.
#[cfg(feature = "quickjs")]
fn resolve_relative(base: &str, name: &str) -> Result<PathBuf, String> {
    let base_dir = Path::new(base)
        .parent()
        .map(|p| p.to_path_buf())
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));
    let joined = base_dir.join(name);
    let candidates: Vec<PathBuf> = match joined.extension().and_then(|e| e.to_str()) {
        Some("js") | Some("mjs") => vec![joined.clone()],
        Some(other) => {
            return Err(format!(
                "only .js/.mjs modules can be imported, not .{other} ({})",
                joined.display()
            ))
        }
        None => vec![joined.with_extension("js"), joined.with_extension("mjs")],
    };
    for cand in &candidates {
        if let Ok(canon) = std::fs::canonicalize(cand) {
            if canon.is_file() {
                return Ok(canon);
            }
        }
    }
    Err(format!(
        "cannot find module file {} (imported as \"{name}\")",
        candidates[0].display()
    ))
}

#[cfg(feature = "quickjs")]
struct ModResolver;

#[cfg(feature = "quickjs")]
impl rquickjs::loader::Resolver for ModResolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &rquickjs::Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        if VIRTUAL_MODULES.contains(&name) || NODE_MODULES.contains(&name) {
            return Ok(name.to_string());
        }
        let bare = name.strip_prefix("node:").unwrap_or(name);
        if STDLIB_MODULES.contains(&bare) {
            return Ok(bare.to_string());
        }
        if name.starts_with("./") || name.starts_with("../") {
            return resolve_relative(base, name).map(|p| p.to_string_lossy().into_owned()).map_err(
                |msg| rquickjs::Error::new_resolving_message(base, name, msg),
            );
        }
        Err(rquickjs::Error::new_resolving_message(
            base,
            name,
            format!(
                "unknown module \"{name}\"; available: {} and relative ./ ../ .js files",
                VIRTUAL_MODULES
                    .iter()
                    .map(|m| format!("\"{m}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ))
    }
}

#[cfg(feature = "quickjs")]
struct ModLoader {
    /// Files read from disk, shared with the caller for hot reload.
    loaded: std::rc::Rc<std::cell::RefCell<Vec<PathBuf>>>,
    /// Import budget spent so far (count, total bytes) (#82).
    import_budget: std::rc::Rc<std::cell::Cell<(usize, usize)>>,
}

#[cfg(feature = "quickjs")]
impl rquickjs::loader::Loader for ModLoader {
    fn load<'js>(
        &mut self,
        ctx: &rquickjs::Ctx<'js>,
        name: &str,
        attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<rquickjs::Module<'js, rquickjs::module::Declared>> {
        if STDLIB_MODULES.contains(&name) {
            return quickjs_jit_stdlib::loader().load(ctx, name, attributes);
        }
        let source: &str = match name {
            "herdr" => HERDR_MODULE,
            "ratatui-shell" | "gpui-kit" | "gpui-base" | "gpui" => BUILDERS_MODULE,
            n if NODE_MODULES.contains(&n) => NODE_STUB_MODULE,
            path => {
                // Resolved relative import: name is a canonical path.
                // Cap count/total bytes before reading (#82):
                // metadata size first so a huge file is never
                // slurped into host memory.
                let (count, total) = self.import_budget.get();
                let size = std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
                if count + 1 > MAX_IMPORT_COUNT
                    || total.saturating_add(size) > MAX_IMPORT_TOTAL
                    || size > MAX_MOD_SOURCE
                {
                    return Err(rquickjs::Error::new_loading_message(
                        name,
                        format!(
                            "import budget exceeded (max {MAX_IMPORT_COUNT} files / \
                             {MAX_IMPORT_TOTAL} bytes total, #82)"
                        ),
                    ));
                }
                self.import_budget.set((count + 1, total + size));
                let src = std::fs::read_to_string(path).map_err(|e| {
                    rquickjs::Error::new_loading_message(name, format!("cannot read: {e}"))
                })?;
                self.loaded.borrow_mut().push(PathBuf::from(path));
                return rquickjs::Module::declare(ctx.clone(), name, src);
            }
        };
        rquickjs::Module::declare(ctx.clone(), name, source)
    }
}

/// JS entry budgets: a runaway mod (infinite loop in a timer or
/// render) is interrupted instead of hanging the host.
#[cfg(feature = "quickjs")]
const LOAD_BUDGET: Duration = Duration::from_millis(1000);
#[cfg(feature = "quickjs")]
const TICK_BUDGET: Duration = Duration::from_millis(250);
/// Fresh budget granted for status/extract after a script-scoped
/// timeout abort (#216): the entry deadline is already past when
/// the interrupt lands, so without this the mod's own catch /
/// render would interrupt again and poison the session. Small on
/// purpose — it is for rendering the script error, not for more
/// script work; a runaway render inside it still poisons.
#[cfg(feature = "quickjs")]
const SCRIPT_RECOVERY_BUDGET: Duration = Duration::from_millis(100);
/// Promise jobs pumped per tick/load before yielding to the host.
#[cfg(feature = "quickjs")]
const MAX_JOBS: usize = 1000;
/// QuickJS heap cap (#82): a mod allocating multi-GB strings/
/// ArrayBuffers inside the time budget must hit a JS OOM error,
/// not host OOM. 64 MiB is far above shipped/gallery mods.
#[cfg(feature = "quickjs")]
const JS_MEMORY_LIMIT: usize = 64 * 1024 * 1024;
/// QuickJS stack cap (#82): JS recursion errors out instead of
/// overflowing the host thread stack.
#[cfg(feature = "quickjs")]
const JS_STACK_LIMIT: usize = 1024 * 1024;
/// Mod entry source cap; imports share a total budget (#82).
const MAX_MOD_SOURCE: usize = 1024 * 1024;
#[cfg(feature = "quickjs")]
const MAX_IMPORT_COUNT: usize = 64;
#[cfg(feature = "quickjs")]
const MAX_IMPORT_TOTAL: usize = 4 * 1024 * 1024;
/// Extracted tree JSON cap, checked before parsing (#82).
#[cfg(feature = "quickjs")]
const MAX_EXTRACT_JSON: usize = 4 * 1024 * 1024;

#[cfg(feature = "quickjs")]
#[derive(serde::Deserialize)]
struct ExtractEnvelope {
    #[serde(default)]
    tree: Option<String>,
    #[serde(default)]
    pending: bool,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

#[cfg(feature = "quickjs")]
#[derive(serde::Deserialize)]
struct StatusEnvelope {
    module_done: bool,
    #[serde(default)]
    module_error: Option<String>,
    #[serde(default)]
    render_done: bool,
    #[serde(default)]
    dirty: bool,
    timers: usize,
    #[serde(default)]
    pending_requests: usize,
    #[serde(default)]
    children: usize,
    #[serde(default)]
    next_due: Option<u64>,
}

#[cfg(feature = "quickjs")]
#[derive(serde::Deserialize)]
struct FireEnvelope {
    fired: u32,
    #[serde(default)]
    error: Option<String>,
}

/// A live QuickJS runtime for one mod. Kept by [`ModWatcher`] so
/// render-function mods retain state and timers between ticks;
/// dropped (with its timers) on hot reload / static refresh.
/// Field order matters: context drops before runtime.
#[cfg(feature = "quickjs")]
struct ModSession {
    context: rquickjs::Context,
    runtime: rquickjs::Runtime,
    loaded: std::rc::Rc<std::cell::RefCell<Vec<PathBuf>>>,
    deadline: std::rc::Rc<std::cell::Cell<Option<Instant>>>,
    /// Script-scope marker (#216): set by the mod (herdr-cm
    /// core.js) via `__rtui_script_scope(true)` for the whole
    /// run of a mod-evaluated script, cleared when it settles.
    /// Shared with the interrupt handler so a timeout inside
    /// script scope is tagged as a script error, not a runaway
    /// mod. Cooperative/trusted-mod only, not a sandbox.
    script_active: std::rc::Rc<std::cell::Cell<bool>>,
    /// Set by the interrupt handler when the deadline passes
    /// while `script_active`; consumed by the host entry that
    /// recovers (fresh extract budget, no poison).
    script_timeout: std::rc::Rc<std::cell::Cell<bool>>,
    /// A script-timeout recovery already happened in the current
    /// host entry; a further interrupt in that entry (e.g. a
    /// runaway render during extract) is not exempt from poison.
    script_recovered: bool,
    /// Virtual clock (ms since load), advanced by host ticks.
    now_ms: u64,
    last_real: Instant,
    kind: ModKind,
    module_done: bool,
    /// Set after an interrupt (runaway JS): no further JS entry
    /// until hot reload replaces the session.
    poisoned: Option<String>,
    timers: usize,
    /// Outstanding async host requests (JS pending registry),
    /// cached from status; forces tick entry while > 0 so a
    /// mod awaiting only a host reply still pumps jobs.
    pending_requests: usize,
    /// Live `herdr.child` sessions (refs #812), cached
    /// from status; keeps tick entry while > 0 so a mod
    /// awaiting only child events still pumps jobs.
    children: usize,
    next_due_ms: Option<u64>,
    hotkeys: Vec<(String, String)>,
    /// Workspace context for file/git host bindings; shared with
    /// the native `__rtui_host_call` closure and re-pointed on
    /// `set_data` when the selected terminal changes.
    workspace: std::rc::Rc<std::cell::RefCell<crate::workspace::WorkspaceContext>>,
}

#[cfg(feature = "quickjs")]
impl ModSession {
    fn load(
        src: &str,
        data: &HerdrData,
        entry: Option<&Path>,
        host_requests: bool,
    ) -> Result<LoadedMod, String> {
        use rquickjs::CatchResultExt;

        let runtime =
            rquickjs::Runtime::new().map_err(|e| format!("mod: quickjs: {e}"))?;
        runtime.set_memory_limit(JS_MEMORY_LIMIT);
        runtime.set_max_stack_size(JS_STACK_LIMIT);
        let deadline = std::rc::Rc::new(std::cell::Cell::new(None));
        let script_active = std::rc::Rc::new(std::cell::Cell::new(false));
        let script_timeout = std::rc::Rc::new(std::cell::Cell::new(false));
        let handler_deadline = deadline.clone();
        let handler_script_active = script_active.clone();
        let handler_script_timeout = script_timeout.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            let expired = handler_deadline
                .get()
                .map(|d| Instant::now() >= d)
                .unwrap_or(false);
            if expired && handler_script_active.get() {
                // Tag it host-side: after the deadline, JS-side
                // marker writes may themselves interrupt, so the
                // marker cannot live only in a JS global (#216).
                handler_script_timeout.set(true);
            }
            expired
        })));
        let loaded = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        runtime.set_loader(
            ModResolver,
            ModLoader {
                loaded: loaded.clone(),
                import_budget: std::rc::Rc::new(std::cell::Cell::new((0, 0))),
            },
        );
        let context =
            rquickjs::Context::full(&runtime).map_err(|e| format!("mod: quickjs: {e}"))?;
        // Buffer/URL/Crypto globals, same install upstream
        // herdr-shell does per context.
        context
            .with(|ctx| quickjs_jit_stdlib::init(&ctx))
            .map_err(|e| format!("mod: quickjs stdlib init: {e}"))?;
        let mut session = ModSession {
            context,
            runtime,
            loaded,
            deadline,
            script_active,
            script_timeout,
            script_recovered: false,
            now_ms: 0,
            last_real: Instant::now(),
            kind: ModKind::Pending,
            module_done: false,
            poisoned: None,
            timers: 0,
            pending_requests: 0,
            children: 0,
            next_due_ms: None,
            hotkeys: Vec::new(),
            workspace: std::rc::Rc::new(std::cell::RefCell::new(
                crate::workspace::WorkspaceContext::from_data(data),
            )),
        };
        let data_json =
            serde_json::to_string(data).map_err(|e| format!("mod: herdr data: {e}"))?;
        // Entry module name is its (canonical) file path, so
        // relative imports resolve from its directory. Bare source
        // strings get a placeholder name in the current directory.
        let entry_name = match entry {
            Some(p) => std::fs::canonicalize(p)
                .unwrap_or_else(|_| p.to_path_buf())
                .to_string_lossy()
                .into_owned(),
            None => "mod.js".to_string(),
        };
        session.set_deadline(LOAD_BUDGET);
        session.eval_unit(&format!("globalThis.__herdr_data = {data_json};"))?;
        // Embedded changelog, injected once; set_data swaps only
        // __herdr_data, so herdr.changelog() survives refreshes.
        session.eval_unit(&format!(
            "globalThis.__rtui_changelog = {};",
            crate::changelog::entries_json()
        ))?;
        // Native read-only workspace bindings (files/git). The
        // closure shares `session.workspace`, so set_data can
        // re-point it at another terminal's cwd without
        // re-registering. Returns a JSON envelope string; the
        // JS wrapper in HERDR_GLOBAL parses/throws.
        {
            let workspace = session.workspace.clone();
            let host_deadline = session.deadline.clone();
            session.context.with(|ctx| -> Result<(), String> {
                use rquickjs::CatchResultExt;
                let fail = |e: rquickjs::CaughtError| format!("mod: JS error: {e}");
                let func = rquickjs::Function::new(
                    ctx.clone(),
                    move |op: String, arg: Option<String>| -> String {
                        // Native calls are not interruptible
                        // (#82): refuse to start one after the
                        // entry deadline, so a tick cannot stack
                        // several budgets of git/file work.
                        if host_deadline
                            .get()
                            .map(|d| Instant::now() >= d)
                            .unwrap_or(false)
                        {
                            return "{\"ok\":false,\"error\":\"mod deadline exceeded before host call (#82)\"}"
                                .to_string();
                        }
                        if op.starts_with("desktop.") {
                            crate::desktop::host_call(&op, arg.as_deref())
                        } else {
                            crate::workspace::host_call(
                                &workspace.borrow(),
                                &op,
                                arg.as_deref(),
                            )
                        }
                    },
                )
                .catch(&ctx)
                .map_err(fail)?;
                ctx.globals()
                    .set("__rtui_host_call", func)
                    .catch(&ctx)
                    .map_err(fail)?;
                // Script-scope marker (#216): a mod running a
                // mod-evaluated script (eval/Function, e.g.
                // herdr-cm core.js runScript) brackets the run
                // with __rtui_script_scope(true/false). Returns
                // the previous value so nested runs can restore.
                // Absent in other hosts; callers feature-detect.
                let scope_cell = session.script_active.clone();
                let scope = rquickjs::Function::new(
                    ctx.clone(),
                    move |active: bool| -> bool {
                        let prev = scope_cell.get();
                        scope_cell.set(active);
                        prev
                    },
                )
                .catch(&ctx)
                .map_err(fail)?;
                ctx.globals()
                    .set("__rtui_script_scope", scope)
                    .catch(&ctx)
                    .map_err(fail)?;
                Ok(())
            })?;
        }
        session.eval_unit(PRELUDE)?;
        session.eval_unit(&format!(
            "globalThis.__rtui_host_requests = {host_requests};"
        ))?;
        session.eval_unit(ASYNC_RUNTIME)?;
        session.eval_unit(HERDR_GLOBAL)?;
        session.context.with(|ctx| -> Result<(), String> {
            let fail = |e: rquickjs::CaughtError| format!("mod: JS error: {e}");
            let module =
                rquickjs::Module::declare(ctx.clone(), entry_name.as_str(), src)
                    .catch(&ctx)
                    .map_err(fail)?;
            let (module, promise) = module.eval().catch(&ctx).map_err(fail)?;
            let ns = module.namespace().catch(&ctx).map_err(fail)?;
            ctx.globals().set("__rtui_ns", ns).catch(&ctx).map_err(fail)?;
            ctx.globals()
                .set("__rtui_promise", promise)
                .catch(&ctx)
                .map_err(fail)?;
            ctx.eval::<(), _>(
                "globalThis.__rtui_module = { done: false, error: null, \
                 ns: globalThis.__rtui_ns }; \
                 globalThis.__rtui_promise.then( \
                   () => { globalThis.__rtui_module.done = true; }, \
                   (e) => { globalThis.__rtui_module.done = true; \
                            globalThis.__rtui_module.error = \
                              'mod: JS error: ' + String(e) + ((e && e.stack) ? '\\n' + e.stack : ''); });",
            )
            .catch(&ctx)
            .map_err(fail)?;
            Ok(())
        })?;
        let (_jobs, job_error) = session.pump_jobs();
        if let Some(e) = job_error {
            return Err(e);
        }
        let (node, kind, pending) = session.extract()?;
        session.kind = kind;
        session.refresh_status_cache();
        let node = match (node, pending) {
            (Some(node), _) => node,
            (None, _) => {
                // Still awaiting something. If no timer/job can
                // ever settle it, that is a load error, not a hang
                // or an eternal placeholder.
                session.refresh_status_cache();
                if session.timers == 0
                    && session.pending_requests == 0
                    && session.children == 0
                    && !session.runtime.is_job_pending()
                {
                    return Err(
                        "mod: JS error: module did not finish evaluating \
                         (top-level await / async render never settles; \
                         no timers pending)"
                            .into(),
                    );
                }
                crate::text("mod loading…")
            }
        };
        let mut deps = entry_deps(entry);
        for p in session.loaded.borrow().iter() {
            if !deps.contains(p) {
                deps.push(p.clone());
            }
        }
        let hotkeys = session.hotkeys.clone();
        Ok(LoadedMod {
            node,
            deps,
            kind,
            hotkeys,
            session: Some(session),
            semantic: None,
            adapter_warnings: Vec::new(),
        })
    }

    fn set_deadline(&self, budget: Duration) {
        self.deadline.set(Some(Instant::now() + budget));
    }

    /// Start a host entry (tick/click/set_data): one absolute
    /// deadline for all sub-steps (#82), and any script-timeout
    /// marker left from a previous entry is stale — that entry
    /// already recovered from it or surfaced it.
    fn begin_entry(&mut self, budget: Duration) {
        self.script_timeout.set(false);
        self.script_recovered = false;
        self.set_deadline(budget);
    }

    /// If the interrupt handler tagged a script-scoped timeout
    /// in this entry, consume the marker and grant a fresh
    /// small budget so the script's catch/finally jobs and the
    /// status/extract render can run (#216). Returns true if
    /// recovered. A later interrupt in the same entry re-tags
    /// the marker and may recover again (bounded by the call
    /// sites), but `script_recovered` stays set so poison
    /// exemption does not apply twice.
    fn recover_script_timeout(&mut self) -> bool {
        if !self.script_timeout.get() {
            return false;
        }
        self.script_timeout.set(false);
        self.script_recovered = true;
        self.set_deadline(SCRIPT_RECOVERY_BUDGET);
        // Measured (#216): the QuickJS interrupt is
        // uncatchable from JS and propagates to the host
        // entry, so an aborted script segment never settles
        // its promise by itself. Give the runner
        // a chance to settle the run as a script error under
        // the recovery budget: core.js registers
        // __rtui_script_on_timeout per run. Cleared before the
        // call so it fires at most once; errors are ignored
        // (the script error is already being surfaced).
        let _ = self.eval_string(
            "(function(){var h=globalThis.__rtui_script_on_timeout;             globalThis.__rtui_script_on_timeout=null;             if(h)h();return '';})()",
        );
        true
    }

    /// Name an uncaught script-scoped interrupt as the script
    /// timeout it is, for last_error surfacing (#216).
    fn script_timeout_error(e: String) -> String {
        // Job aborts surface as the generic rquickjs
        // "Job raised an exception", with no "interrupted".
        if (e.to_lowercase().contains("interrupted")
            || e.contains("Job raised an exception"))
            && !e.contains("script timed out")
        {
            format!("script timed out (host interrupt): {e}")
        } else {
            e
        }
    }

    /// Poison the session on interrupt / OOM / stack overflow
    /// (#82): the runtime state is untrusted after any of
    /// these, so no further JS entry until hot reload. Returns
    /// true if poisoned. Exemption (#216): a deadline interrupt
    /// tagged script-scoped by the handler is a script error,
    /// not a dead mod — unless a recovery already happened in
    /// this entry (then the interrupt is in mod/render code
    /// after the abort) or it is OOM/stack overflow, which
    /// always poison.
    fn poison_if_fatal(&mut self, e: &str) -> bool {
        let lower = e.to_lowercase();
        let hard = lower.contains("out of memory")
            || lower.contains("stack overflow")
            || lower.contains("maximum call stack");
        let timed_out = self
            .deadline
            .get()
            .map(|d| Instant::now() >= d)
            .unwrap_or(false)
            || lower.contains("interrupted");
        let script_exempt = timed_out
            && !hard
            && self.script_timeout.get()
            && !self.script_recovered;
        let fatal = hard || (timed_out && !script_exempt);
        if fatal && self.poisoned.is_none() {
            self.poisoned = Some(e.to_string());
            self.timers = 0;
            self.pending_requests = 0;
            self.next_due_ms = None;
        }
        fatal
    }

    fn eval_unit(&self, code: &str) -> Result<(), String> {
        use rquickjs::CatchResultExt;
        self.context.with(|ctx| {
            ctx.eval::<(), _>(code)
                .catch(&ctx)
                .map_err(|e| format!("mod: JS error: {e}"))
        })
    }

    fn eval_string(&self, code: &str) -> Result<String, String> {
        use rquickjs::CatchResultExt;
        self.context.with(|ctx| {
            ctx.eval::<String, _>(code)
                .catch(&ctx)
                .map_err(|e| format!("mod: JS error: {e}"))
        })
    }

    /// Pump the QuickJS job queue (promise/microtask jobs),
    /// bounded. Returns (jobs run, first error).
    fn pump_jobs(&self) -> (usize, Option<String>) {
        // No deadline reset (#82): the host entry that called
        // us (load/tick/click/set_data) owns one absolute
        // deadline for all its sub-steps.
        let mut ran = 0;
        while ran < MAX_JOBS {
            match self.runtime.execute_pending_job() {
                Ok(true) => ran += 1,
                Ok(false) => break,
                Err(e) => return (ran, Some(format!("mod: JS error: {e}"))),
            }
        }
        (ran, None)
    }

    fn status(&self) -> Result<StatusEnvelope, String> {
        let json = self.eval_string("globalThis.__rtui_status()")?;
        serde_json::from_str(&json).map_err(|e| format!("mod: status: {e}"))
    }

    fn refresh_status_cache(&mut self) {
        if let Ok(json) = self.eval_string("globalThis.__rtui_hotkeys_json()") {
            if let Ok(hk) = serde_json::from_str::<Vec<(String, String)>>(&json) {
                self.hotkeys = hk;
            }
        }
        if let Ok(st) = self.status() {
            self.module_done = st.module_done;
            self.timers = st.timers;
            self.pending_requests = st.pending_requests;
            self.children = st.children;
            self.next_due_ms = st.next_due;
            // Anchor the virtual clock to real time at
            // every host-entry end (refs #564): timers
            // scheduled during load/click/set_data are due
            // relative to now_ms, and next_timer_in counts
            // real elapsed from this anchor — without the
            // reset, a slow load makes a fresh 100 ms
            // timer look already due.
            self.last_real = Instant::now();
        }
    }

    /// Extract the current tree. `(None, kind, true)` means the
    /// mod/render is still pending on a timer or promise.
    fn extract(&self) -> Result<(Option<UiNode>, ModKind, bool), String> {
        // No deadline reset (#82): see pump_jobs.
        let json = self.eval_string("globalThis.__rtui_extract()")?;
        let env: ExtractEnvelope =
            serde_json::from_str(&json).map_err(|e| format!("mod: extract: {e}"))?;
        if let Some(e) = env.error {
            return Err(e);
        }
        let kind = match env.kind.as_deref() {
            Some("render") => ModKind::Render,
            Some("static") => ModKind::Static,
            _ => ModKind::Pending,
        };
        if env.pending {
            return Ok((None, kind, true));
        }
        let tree = env
            .tree
            .ok_or_else(|| "mod: JS error: mod produced no tree".to_string())?;
        if tree.len() > MAX_EXTRACT_JSON {
            return Err(format!(
                "mod: extracted tree over {MAX_EXTRACT_JSON} bytes (rejected, #82)"
            ));
        }
        let node: UiNode = serde_json::from_str(&tree)
            .map_err(|e| format!("mod: JS tree is not a UiNode: {e}"))?;
        node.validate()?;
        Ok((Some(node), kind, false))
    }

    /// Advance the virtual clock, fire due timers, pump promise
    /// jobs, and re-render if anything could have changed.
    /// Returns (new tree if produced, error if any). On error the
    /// caller keeps the last good tree.
    fn tick_after(&mut self, elapsed: Duration) -> (Option<UiNode>, Option<String>) {
        if let Some(e) = &self.poisoned {
            return (None, Some(e.clone()));
        }
        self.now_ms = self
            .now_ms
            .saturating_add(elapsed.as_millis().min(u64::MAX as u128) as u64);
        self.last_real = Instant::now();
        let was_module_done = self.module_done;
        self.begin_entry(TICK_BUDGET);
        // Script-scoped timeout (#216) seen in this entry, and
        // the uncaught error to surface with the rendered tree
        // if the mod did not catch it into its own state.
        let mut script_timeout_seen = false;
        let mut script_error: Option<String> = None;
        let fire_json =
            match self.eval_string(&format!("globalThis.__rtui_fire_due({})", self.now_ms)) {
                Ok(j) => j,
                Err(e) => {
                    if self.script_timeout.get() {
                        // Interrupt escaped the timer loop after
                        // aborting a script segment: recover with
                        // a fresh budget and render, do not poison.
                        // Unfired due timers fire next tick.
                        script_timeout_seen = true;
                        script_error = Some(Self::script_timeout_error(e));
                        self.recover_script_timeout();
                        "{\"fired\":1,\"error\":null}".to_string()
                    } else {
                        // Only an interrupt (runaway callback) can
                        // fail here; poison the session so the host
                        // does not re-enter it every frame. Hot
                        // reload recovers.
                        self.poisoned = Some(e.clone());
                        self.timers = 0;
                        self.next_due_ms = None;
                        return (None, Some(e));
                    }
                }
            };
        let fire: FireEnvelope = match serde_json::from_str(&fire_json) {
            Ok(f) => f,
            Err(e) => return (None, Some(format!("mod: timers: {e}"))),
        };
        // Recover before pumping: the deadline is already past,
        // so the script's catch job would interrupt again if it
        // ran under the expired entry budget.
        if self.recover_script_timeout() {
            script_timeout_seen = true;
        }
        let (mut jobs, mut job_error) = self.pump_jobs();
        if self.recover_script_timeout() {
            // A script segment aborted in a timer/job: let its
            // catch/finally jobs run under the fresh budget so
            // the mod can record the script error, then recover
            // once more if that pump aborted another segment.
            script_timeout_seen = true;
            let (more, err) = self.pump_jobs();
            jobs += more;
            if job_error.is_none() {
                job_error = err;
            }
            if self.recover_script_timeout() {
                script_timeout_seen = true;
            }
        }
        self.refresh_status_cache();
        if let Some(e) = fire.error {
            if script_timeout_seen && e.to_lowercase().contains("interrupted") {
                // Uncaught script timeout in a timer: surface it
                // with the extract below, session stays alive.
                if script_error.is_none() {
                    script_error = Some(Self::script_timeout_error(
                        format!("mod: JS error: {e}"),
                    ));
                }
            } else {
                // Timer threw: keep last good tree this tick (the
                // interval, if any, was already cancelled in JS).
                return (None, Some(format!("mod: JS error: {e}")));
            }
        }
        if let Some(e) = job_error {
            if script_timeout_seen
                && (e.to_lowercase().contains("interrupted")
                    || e.contains("Job raised an exception"))
            {
                // The abort itself; the catch job already ran in
                // the recovery pump above. Render its result.
                // Scope cleared by the recovery pump means the
                // script settled and the mod recorded the error
                // itself; scope still active means nobody caught
                // it, so surface it here.
                if script_error.is_none() && self.script_active.get() {
                    script_error = Some(Self::script_timeout_error(e));
                }
            } else {
                self.poison_if_fatal(&e);
                return (None, Some(e));
            }
        }
        let status = match self.status() {
            Ok(s) => s,
            Err(e) => return (None, Some(e)),
        };
        if let Some(e) = status.module_error {
            return (None, Some(e));
        }
        let need_extract = fire.fired > 0
            || jobs > 0
            || status.dirty
            || status.render_done
            || script_timeout_seen
            || (status.module_done && !was_module_done);
        if !need_extract {
            return (None, script_error);
        }
        match self.extract() {
            Ok((node, kind, _pending)) => {
                if kind != ModKind::Pending {
                    self.kind = kind;
                }
                self.refresh_status_cache();
                (node, script_error)
            }
            Err(e) => {
                if !script_timeout_seen {
                    // Interrupt first seen in extract is render
                    // code, even if a script is suspended in
                    // scope: not exempt from poison (#216).
                    self.script_timeout.set(false);
                }
                self.poison_if_fatal(&e);
                (None, Some(e))
            }
        }
    }

    /// Dispatch a compat `on_click` handler (generated
    /// `compat-click-N` id). Returns (handled, new tree, error).
    fn click(&mut self, action: &str) -> (bool, Option<UiNode>, Option<String>) {
        let arg = serde_json::to_string(action).unwrap_or_else(|_| "\"\"".into());
        self.dispatch_envelope(&format!("globalThis.__rtui_click({arg})"), "click")
    }

    /// Dispatch one mod `input` event (#413: focus/blur/edit/
    /// submit/paste into an `InputState` by id). Same envelope
    /// and recovery as a click: typing is a user gesture, so
    /// handler effects (close/quit/notify) drain the same way.
    fn input(
        &mut self,
        id: &str,
        op: &str,
        text: &str,
    ) -> (bool, Option<UiNode>, Option<String>) {
        let arg = |v: &str| serde_json::to_string(v).unwrap_or_else(|_| "\"\"".into());
        self.dispatch_envelope(
            &format!(
                "globalThis.__rtui_input({}, {}, {})",
                arg(id),
                arg(op),
                arg(text)
            ),
            "input",
        )
    }

    fn dispatch_envelope(
        &mut self,
        script: &str,
        label: &str,
    ) -> (bool, Option<UiNode>, Option<String>) {
        if let Some(e) = &self.poisoned {
            return (false, None, Some(e.clone()));
        }
        #[derive(serde::Deserialize)]
        struct ClickEnvelope {
            handled: bool,
            #[serde(default)]
            error: Option<String>,
        }
        self.begin_entry(TICK_BUDGET);
        let mut script_error: Option<String> = None;
        let json = match self.eval_string(script) {
            Ok(j) => j,
            Err(e) => {
                if self.script_timeout.get() {
                    // Script abort escaped the click wrapper:
                    // recover and render the script error state
                    // instead of poisoning the session (#216).
                    script_error = Some(Self::script_timeout_error(e));
                    self.recover_script_timeout();
                    "{\"handled\":true}".to_string()
                } else {
                    self.poison_if_fatal(&e);
                    return (false, None, Some(e));
                }
            }
        };
        let env: ClickEnvelope = match serde_json::from_str(&json) {
            Ok(e) => e,
            Err(e) => return (false, None, Some(format!("mod: {label}: {e}"))),
        };
        if !env.handled {
            return (false, None, None);
        }
        // Script timeout in the handler or its jobs (#216):
        // recover before pump/extract so the catch can record
        // the script error and the render can show it. An
        // uncaught sync abort arrives as env.error; a caught
        // async abort settles in the recovery pump and is
        // already in the mod's state, so it is not re-surfaced.
        let mut script_timeout_seen = script_error.is_some();
        if self.recover_script_timeout() {
            script_timeout_seen = true;
        }
        let _ = self.pump_jobs();
        if self.recover_script_timeout() {
            script_timeout_seen = true;
            let _ = self.pump_jobs();
            if self.recover_script_timeout() {
                script_timeout_seen = true;
            }
        }
        match self.extract() {
            Ok((node, kind, _pending)) => {
                if kind != ModKind::Pending {
                    self.kind = kind;
                }
                self.refresh_status_cache();
                let error = script_error.or_else(|| {
                    env.error.map(|e| {
                        let e = format!("mod: JS error: {e}");
                        if script_timeout_seen {
                            Self::script_timeout_error(e)
                        } else {
                            e
                        }
                    })
                });
                (true, node, error)
            }
            Err(e) => {
                if !script_timeout_seen {
                    self.script_timeout.set(false);
                }
                self.poison_if_fatal(&e);
                (true, None, Some(e))
            }
        }
    }

    /// Drain queued host effects, validating openUrl targets.
    fn take_effects(&mut self) -> Vec<crate::HostEffect> {
        // Drained after tick/click, whose deadline may already
        // be past (script abort, #216): the splice is trivial,
        // grant it the small recovery budget rather than
        // dropping queued effects to an interrupt.
        if self
            .deadline
            .get()
            .map(|d| Instant::now() >= d)
            .unwrap_or(false)
        {
            self.set_deadline(SCRIPT_RECOVERY_BUDGET);
        }
        let json = self.eval_string(
            "JSON.stringify(globalThis.__rtui_effects.splice(0))")
            .unwrap_or_else(|_| "[]".into());
        let rows: Vec<Vec<String>> =
            serde_json::from_str(&json).unwrap_or_default();
        rows.into_iter().filter_map(|row| {
            let kind = row.first().map(String::as_str).unwrap_or("");
            let value = row.get(1).cloned().unwrap_or_default();
            match kind {
                "copy" if value.len() <= 65536 =>
                    Some(crate::HostEffect::CopyText(value)),
                "open" if crate::validate_open_url(&value).is_ok() =>
                    Some(crate::HostEffect::OpenUrl(value)),
                "openOverlay" => row.get(2).cloned().map(|spec| {
                    crate::HostEffect::OpenOverlay { id: value, spec }
                }),
                "closeOverlay" => Some(crate::HostEffect::CloseOverlay(value)),
                // XID re-validated host-side (refs #468):
                // decimal, nonzero, 32-bit. Anything else
                // drops, never reaches the capture emitter.
                "xWindowCapture"
                    if value.parse::<u32>().is_ok_and(|id| id != 0) =>
                    Some(crate::HostEffect::XWindowCapture {
                        window_id: value,
                    }),
                "xWindowStop" => Some(crate::HostEffect::XWindowStop),
                "handoverState"
                    if ["running", "waiting", "idle", "error"]
                        .contains(&value.as_str()) =>
                    Some(crate::HostEffect::HandoverState(value)),
                "quit" => Some(crate::HostEffect::Quit),
                "close" => Some(crate::HostEffect::CloseSelf),
                // Badge text is capped again host-side
                // (sanitize + <= 4 cells); "" clears.
                "setBadge" if value.len() <= 256 => Some(
                    crate::HostEffect::SetBadge(
                        (!value.is_empty()).then_some(value),
                    ),
                ),
                "run" if value.len() <= 128 => row.get(2).cloned()
                    .filter(|args| args.len() <= 16384)
                    .map(|args| crate::HostEffect::RunCommand {
                        name: value,
                        args,
                    }),
                "notify" if value.len() <= 200 => row.get(2).cloned()
                    .filter(|body| body.len() <= 1000)
                    .map(|body| crate::HostEffect::Notify {
                        title: value,
                        body,
                    }),
                _ => None,
            }
        }).collect()
    }

    /// Drain queued async host requests, validating shape and
    /// size. Malformed/oversize rows are settled with an
    /// error immediately so their promise never hangs.
    fn take_requests(&mut self) -> Vec<crate::HostRequest> {
        if self
            .deadline
            .get()
            .map(|d| Instant::now() >= d)
            .unwrap_or(false)
        {
            self.set_deadline(SCRIPT_RECOVERY_BUDGET);
        }
        let json = self
            .eval_string("JSON.stringify(globalThis.__rtui_requests.splice(0))")
            .unwrap_or_else(|_| "[]".into());
        let rows: Vec<(u64, String, String)> =
            serde_json::from_str(&json).unwrap_or_default();
        let mut out = Vec::new();
        for (id, op, params) in rows.into_iter().take(64) {
            if op != "hc" && op != "worktree" && op != "llmComplete"
                && op != "exec" && op != "bundle"
                && op != "childSpawn" && op != "childWrite"
                && op != "childClose" && op != "childKill"
                && op != "webPublish" && op != "webWaitAction"
                && op != "webAckAction" && op != "httpGet"
            {
                let _ = self.deliver(
                    id,
                    Err(format!("herdr.{op}: unknown host request op")),
                );
            } else if params.len() > if op == "childWrite" {
                // One stdin line may reach the 8 MiB line cap;
                // JSON escaping can expand it.
                16 * 1024 * 1024
            } else if op == "bundle" {
                // bundle write text alone may reach 1 MiB.
                8 * 1024 * 1024
            } else if op == "llmComplete" || op == "exec"
                || op == "childSpawn" || op == "webPublish"
            {
                // exec argv alone may reach 128 KiB (host cap);
                // webPublish carries up to 200 plan items.
                256 * 1024
            } else {
                64 * 1024
            } {
                let _ = self.deliver(
                    id,
                    Err(format!("herdr.{op}: params over cap")),
                );
            } else {
                out.push(crate::HostRequest { id, op, params });
            }
        }
        self.refresh_status_cache();
        out
    }

    /// Settle one pending host request and re-render.
    /// Returns (settled, new tree, error): settled is false
    /// for an unknown id (stale/already settled — a no-op,
    /// never an error). Script-scope timeouts during the
    /// continuation follow the click/tick recovery (#216).
    fn deliver(
        &mut self,
        id: u64,
        result: Result<String, String>,
    ) -> (bool, Option<UiNode>, Option<String>) {
        if self.poisoned.is_some() {
            return (false, None, None);
        }
        self.begin_entry(TICK_BUDGET);
        let (ok, payload) = match &result {
            Ok(json) => (true, json.clone()),
            Err(e) => (false, e.clone()),
        };
        let arg = serde_json::to_string(&payload)
            .unwrap_or_else(|_| "\"\"".into());
        let settled = match self.eval_string(&format!(
            "String(globalThis.__rtui_deliver({id}, {ok}, {arg}))"
        )) {
            Ok(s) => s == "true",
            Err(e) => {
                if self.script_timeout.get() {
                    self.recover_script_timeout();
                    true
                } else {
                    self.poison_if_fatal(&e);
                    return (false, None, Some(e));
                }
            }
        };
        if !settled {
            self.refresh_status_cache();
            return (false, None, None);
        }
        let mut script_timeout_seen = false;
        if self.recover_script_timeout() {
            script_timeout_seen = true;
        }
        let _ = self.pump_jobs();
        if self.recover_script_timeout() {
            script_timeout_seen = true;
            let _ = self.pump_jobs();
            if self.recover_script_timeout() {
                script_timeout_seen = true;
            }
        }
        match self.extract() {
            Ok((node, kind, _pending)) => {
                if kind != ModKind::Pending {
                    self.kind = kind;
                }
                self.refresh_status_cache();
                (true, node, None)
            }
            Err(e) => {
                if !script_timeout_seen {
                    self.script_timeout.set(false);
                }
                self.poison_if_fatal(&e);
                self.refresh_status_cache();
                (true, None, Some(e))
            }
        }
    }

    /// Deliver one child-session event (`herdr.child`,
    /// refs #812) into JS and re-render. Returns
    /// (handled, new tree, error); unknown child id (stale
    /// session / already exited) is a no-op.
    fn deliver_child(
        &mut self,
        child_id: u64,
        kind: &str,
        payload: &str,
    ) -> (bool, Option<UiNode>, Option<String>) {
        if self.poisoned.is_some() {
            return (false, None, None);
        }
        self.begin_entry(TICK_BUDGET);
        let kind_json = serde_json::to_string(kind)
            .unwrap_or_else(|_| "\"\"".into());
        let payload_json = serde_json::to_string(payload)
            .unwrap_or_else(|_| "\"\"".into());
        let handler_error = match self.eval_string(&format!(
            "String(globalThis.__rtui_child_event(\
             {child_id}, {kind_json}, {payload_json}))"
        )) {
            Ok(s) if s == "\u{0}unknown" => {
                self.refresh_status_cache();
                return (false, None, None);
            }
            Ok(s) if s.is_empty() => None,
            Ok(s) => Some(s),
            Err(e) => {
                if self.script_timeout.get() {
                    self.recover_script_timeout();
                    None
                } else {
                    self.poison_if_fatal(&e);
                    return (false, None, Some(e));
                }
            }
        };
        let _ = self.pump_jobs();
        if self.recover_script_timeout() {
            let _ = self.pump_jobs();
        }
        match self.extract() {
            Ok((node, kind, _pending)) => {
                if kind != ModKind::Pending {
                    self.kind = kind;
                }
                self.refresh_status_cache();
                (true, node, handler_error)
            }
            Err(e) => {
                self.poison_if_fatal(&e);
                self.refresh_status_cache();
                (true, None, Some(e))
            }
        }
    }

    /// Start headless CLI entry (refs #537): call
    /// `globalThis.herdrCliMain(args)` once, store settlement in
    /// `__rtui_cli`. Missing/non-function is recorded, not thrown
    /// into extract, so host can exit 2 named.
    fn start_cli(&mut self, args: &[String]) -> Result<(), String> {
        if let Some(e) = &self.poisoned {
            return Err(e.clone());
        }
        self.begin_entry(TICK_BUDGET);
        let args_json = serde_json::to_string(args)
            .map_err(|e| format!("--run-mod: args: {e}"))?;
        self.eval_unit(&format!(
            r#"globalThis.__rtui_cli = {{ done: false, missing: false, code: 0, output: "", error: null }};
            (() => {{
              const main = globalThis.herdrCliMain;
              if (typeof main !== "function") {{
                globalThis.__rtui_cli.done = true;
                globalThis.__rtui_cli.missing = true;
                return;
              }}
              const settle = (v) => {{
                const c = globalThis.__rtui_cli;
                if (typeof v === "number") c.code = v;
                else if (typeof v === "string") c.output = v;
                else if (v && typeof v === "object") {{
                  if (typeof v.code === "number") c.code = v.code;
                  if (typeof v.output === "string") c.output = v.output;
                  else if (v.output !== undefined && v.output !== null)
                    c.output = String(v.output);
                }} else if (v !== undefined && v !== null) c.output = String(v);
                c.done = true;
              }};
              const fail = (e) => {{
                const c = globalThis.__rtui_cli;
                c.error = String(e && e.message ? e.message : e)
                  + ((e && e.stack) ? "\n" + e.stack : "");
                c.done = true;
              }};
              try {{
                const r = main({args_json});
                if (r && typeof r.then === "function") r.then(settle, fail);
                else settle(r);
              }} catch (e) {{ fail(e); }}
            }})();"#
        ))?;
        let (_jobs, job_error) = self.pump_jobs();
        self.refresh_status_cache();
        if let Some(e) = job_error {
            // Settlement handler records JS errors; a job error here
            // is only fatal if cli never settled.
            if self.cli_result()?.is_none() {
                return Err(e);
            }
        }
        Ok(())
    }

    /// Poll headless CLI settlement. None = still running.
    /// Some(Err) = missing herdrCliMain (host exit 2) or throw
    /// (host exit 1; message prefixed to distinguish).
    fn cli_result(&mut self) -> Result<Option<Result<(i32, String), String>>, String> {
        self.begin_entry(TICK_BUDGET);
        let json = self.eval_string(
            "JSON.stringify(globalThis.__rtui_cli || {done:false})",
        )?;
        #[derive(serde::Deserialize)]
        struct CliEnvelope {
            #[serde(default)]
            done: bool,
            #[serde(default)]
            missing: bool,
            #[serde(default)]
            code: f64,
            #[serde(default)]
            output: String,
            #[serde(default)]
            error: Option<String>,
        }
        let env: CliEnvelope = serde_json::from_str(&json)
            .map_err(|e| format!("--run-mod: result: {e}"))?;
        if !env.done {
            return Ok(None);
        }
        if env.missing {
            return Ok(Some(Err(
                "missing:mod does not set globalThis.herdrCliMain(args)                  (headless --run-mod entry)"
                    .into(),
            )));
        }
        if let Some(e) = env.error {
            return Ok(Some(Err(format!("throw:{e}"))));
        }
        let code = if env.code.is_finite() {
            env.code.trunc().clamp(0.0, 255.0) as i32
        } else {
            1
        };
        Ok(Some(Ok((code, env.output))))
    }

    /// Swap the `herdr` snapshot and re-render, preserving module
    /// state and timers (render-function / pending mods only;
    /// static mods are re-evaluated by the watcher instead).
    fn set_data(&mut self, data: &HerdrData) -> Result<Option<UiNode>, String> {
        if let Some(e) = &self.poisoned {
            return Err(e.clone());
        }
        let data_json =
            serde_json::to_string(data).map_err(|e| format!("mod: herdr data: {e}"))?;
        *self.workspace.borrow_mut() =
            crate::workspace::WorkspaceContext::from_data(data);
        self.begin_entry(TICK_BUDGET);
        self.eval_unit(&format!("globalThis.__herdr_data = {data_json};"))?;
        self.eval_unit(HERDR_GLOBAL)?;
        if !self.module_done {
            // Still loading; render will see the new data when it
            // settles on a later tick.
            self.refresh_status_cache();
            return Ok(None);
        }
        let (node, kind, _pending) = match self.extract() {
            Ok(v) => v,
            Err(e) => {
                // No script segment runs during set_data, so an
                // interrupt here is render code even if a script
                // is suspended in scope: not exempt (#216).
                self.script_timeout.set(false);
                self.poison_if_fatal(&e);
                return Err(e);
            }
        };
        if kind != ModKind::Pending {
            self.kind = kind;
        }
        self.refresh_status_cache();
        Ok(node)
    }
}

pub fn load_mod(path: &Path) -> Result<UiNode, String> {
    load_mod_with(path, &HerdrData::default())
}

pub fn load_mod_with(path: &Path, data: &HerdrData) -> Result<UiNode, String> {
    load_mod_tracked(path, data).map(|loaded| loaded.node)
}

fn load_mod_tracked(path: &Path, data: &HerdrData) -> Result<LoadedMod, String> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("mod: cannot read {}: {e}", path.display()))?;
    load_session_tracked(&src, data, Some(path))
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Watches one mod file plus every file it imports (relative
/// imports). Call `poll()` each frame/tick: it hot-reloads when a
/// watched file's mtime changes, otherwise it ticks the mod's
/// timers/promise jobs (async mods) with real elapsed time. The
/// last good tree is kept on any error.
pub struct ModWatcher {
    pub path: PathBuf,
    pub node: UiNode,
    pub reloads: u64,
    pub last_error: Option<String>,
    /// Watched files (mod first, then imported helpers) with the
    /// mtime last seen for each.
    seen: Vec<(PathBuf, Option<SystemTime>)>,
    data: HerdrData,
    kind: ModKind,
    /// Hotkeys the mod registered (key spec -> action name).
    pub hotkeys: Vec<(String, String)>,
    /// Embedded fallback source (issue #62): when set, reloads
    /// re-evaluate this source instead of reading `path` (which
    /// is only a display label), so a bare binary with no mods/
    /// beside it still starts instead of erroring.
    embedded: Option<&'static str>,
    /// A host dispatcher drains async requests for this
    /// watcher (TUI only; see `herdr.hc`).
    host_requests: bool,
    /// Session generation: bumps on every successful reload
    /// (new JS session). Hosts tag dispatched requests with
    /// it and drop deliveries whose generation no longer
    /// matches (hot reload / mod switch / overlay close).
    generation: u64,
    #[cfg(feature = "quickjs")]
    session: Option<ModSession>,
    semantic: Option<crate::SemanticMod>,
    /// Approximation/limit warnings from the semantic adapter
    /// opt-in path; empty on the default loader path.
    pub adapter_warnings: Vec<String>,
}

impl ModWatcher {
    pub fn new(path: PathBuf) -> Result<Self, String> {
        Self::new_with(path, HerdrData::default())
    }

    pub fn new_with(path: PathBuf, data: HerdrData) -> Result<Self, String> {
        Self::new_with_requests(path, data, false)
    }

    /// Watcher whose async host requests (`herdr.hc`) will be
    /// drained + delivered by the host (the TUI dispatcher).
    pub fn new_with_host_requests(
        path: PathBuf,
        data: HerdrData,
    ) -> Result<Self, String> {
        Self::new_with_requests(path, data, true)
    }

    fn new_with_requests(
        path: PathBuf,
        data: HerdrData,
        host_requests: bool,
    ) -> Result<Self, String> {
        let src = std::fs::read_to_string(&path)
            .map_err(|e| format!("mod: cannot read {}: {e}", path.display()))?;
        let loaded =
            load_session_tracked_requests(&src, &data, Some(&path), host_requests)?;
        Ok(ModWatcher {
            seen: watch_list(&path, &loaded.deps),
            path,
            node: loaded.node,
            reloads: 0,
            last_error: None,
            data,
            kind: loaded.kind,
            hotkeys: loaded.hotkeys,
            embedded: None,
            host_requests,
            generation: 1,
            #[cfg(feature = "quickjs")]
            session: loaded.session,
            semantic: loaded.semantic,
            adapter_warnings: loaded.adapter_warnings,
        })
    }

    /// Watcher over embedded mod source (no file on disk).
    /// `label` is shown where a path would be; nothing is
    /// watched for hot reload, and `set_data` re-evaluates the
    /// source like a static file mod.
    pub fn new_embedded(
        label: PathBuf,
        src: &'static str,
        data: HerdrData,
    ) -> Result<Self, String> {
        Self::new_embedded_requests(label, src, data, false)
    }

    /// Embedded watcher with a host request dispatcher (TUI).
    pub fn new_embedded_host_requests(
        label: PathBuf,
        src: &'static str,
        data: HerdrData,
    ) -> Result<Self, String> {
        Self::new_embedded_requests(label, src, data, true)
    }

    fn new_embedded_requests(
        label: PathBuf,
        src: &'static str,
        data: HerdrData,
        host_requests: bool,
    ) -> Result<Self, String> {
        let loaded =
            load_session_tracked_requests(src, &data, None, host_requests)?;
        Ok(ModWatcher {
            seen: Vec::new(),
            path: label,
            node: loaded.node,
            reloads: 0,
            last_error: None,
            data,
            kind: loaded.kind,
            hotkeys: loaded.hotkeys,
            embedded: Some(src),
            host_requests,
            generation: 1,
            #[cfg(feature = "quickjs")]
            session: loaded.session,
            semantic: loaded.semantic,
            adapter_warnings: loaded.adapter_warnings,
        })
    }

    /// Directory svg/image assets resolve against (refs #465):
    /// the mod entry file's directory (upstream app root).
    pub fn asset_root(&self) -> PathBuf {
        self.path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// Refresh `asset_missing` on svg/image nodes from disk
    /// (refs #465). Hosts call before draw; one stat per image
    /// node, so a file appearing/disappearing updates live.
    pub fn refresh_asset_states(&mut self) {
        let root = self.asset_root();
        crate::mark_missing_assets(&mut self.node, &root);
    }

    /// Files currently watched for hot reload (mod + imports).
    pub fn watched_files(&self) -> Vec<PathBuf> {
        self.seen.iter().map(|(p, _)| p.clone()).collect()
    }

    /// Static tree, render function, or still loading (async).
    pub fn kind(&self) -> ModKind {
        self.kind
    }

    /// Live timers in the mod (0 for JSON/static one-shot mods).
    pub fn timer_count(&self) -> usize {
        #[cfg(feature = "quickjs")]
        {
            self.session.as_ref().map(|s| s.timers).unwrap_or(0)
        }
        #[cfg(not(feature = "quickjs"))]
        {
            0
        }
    }

    /// Time until the next timer fires, if any — hosts can cap
    /// their event-poll timeout with this so timers fire on time
    /// without busy-looping.
    pub fn next_timer_in(&self) -> Option<Duration> {
        #[cfg(feature = "quickjs")]
        {
            let session = self.session.as_ref()?;
            let due = session.next_due_ms?;
            // The virtual clock only advances on tick; hosts
            // that skip idle ticks (refs #564) still need the
            // real time left, so count elapsed real time too.
            let elapsed = session.last_real.elapsed().as_millis() as u64;
            Some(Duration::from_millis(
                due.saturating_sub(session.now_ms.saturating_add(elapsed)),
            ))
        }
        #[cfg(not(feature = "quickjs"))]
        {
            None
        }
    }

    /// Replace the `herdr` snapshot data (host refresh). Static
    /// mods are re-evaluated so their tree reflects the new data;
    /// render-function/pending mods keep state and timers, swap
    /// the snapshot, and re-render. Keeps the last good tree on
    /// error. Returns true on success.
    pub fn set_data(&mut self, data: HerdrData) -> bool {
        self.data = data;
        if self.semantic.is_some() {
            // PR3 seam has theme only; HerdrData is not wired.
            // Keep the semantic tree and say so in warnings
            // instead of re-evaluating through the old loader.
            self.last_error = None;
            return true;
        }
        #[cfg(feature = "quickjs")]
        if self.kind != ModKind::Static {
            if let Some(session) = &mut self.session {
                return match session.set_data(&self.data.clone()) {
                    Ok(node) => {
                        self.kind = session.kind;
                        self.hotkeys = session.hotkeys.clone();
                        if let Some(node) = node {
                            self.node = node;
                        }
                        self.last_error = None;
                        true
                    }
                    Err(e) => {
                        self.last_error = Some(e);
                        false
                    }
                };
            }
        }
        self.reload()
    }

    pub fn data(&self) -> &HerdrData {
        &self.data
    }

    /// Dispatch a button action to a compat `on_click` handler
    /// registered by the mod (fluent `.on_click(fn)`). Returns
    /// true if a handler ran (tree updated in place); false for
    /// plain named actions ("refresh" / "quit") the host owns.
    pub fn click(&mut self, action: &str) -> bool {
        if let Some(semantic) = &mut self.semantic {
            fn has_action(node: &UiNode, action: &str) -> bool {
                node.on_click.as_deref() == Some(action)
                    || node.children.iter().any(|c| has_action(c, action))
            }
            if !has_action(&self.node, action) {
                return false;
            }
            return match semantic.click(action) {
                Ok(_) => {
                    self.node = semantic.node().clone();
                    self.adapter_warnings = semantic.warnings().to_vec();
                    self.adapter_warnings.push(
                        "semantic adapter: HerdrData refresh, timers, hotkeys, and host effects are not wired in PR3"
                            .to_string(),
                    );
                    self.last_error = None;
                    true
                }
                Err(e) => {
                    self.last_error = Some(e);
                    true
                }
            };
        }
        #[cfg(feature = "quickjs")]
        if let Some(session) = &mut self.session {
            let (handled, node, error) = session.click(action);
            if handled {
                self.kind = session.kind;
                if let Some(node) = node {
                    self.node = node;
                }
                self.last_error = error;
                return true;
            }
        }
        let _ = action;
        false
    }

    /// Dispatch one mod `input` event (#413) into the
    /// `InputState` with this id: op is focus|blur|insert|
    /// paste|backspace|delete|left|right|home|end|kill_line|
    /// kill_to_end|delete_word|set|submit, `text` carries
    /// insert/paste payload. Returns true if the state exists
    /// (tree updated in place). Semantic-adapter and
    /// no-QuickJS mods have no input states: false.
    pub fn input(&mut self, id: &str, op: &str, text: &str) -> bool {
        if self.semantic.is_some() {
            return false;
        }
        #[cfg(feature = "quickjs")]
        if let Some(session) = &mut self.session {
            let (handled, node, error) = session.input(id, op, text);
            if handled {
                self.kind = session.kind;
                if let Some(node) = node {
                    self.node = node;
                }
                self.last_error = error;
                return true;
            }
        }
        let _ = (id, op, text);
        false
    }

    /// Drain host effects queued by the last click/hotkey/tick.
    pub fn take_effects(&mut self) -> Vec<crate::HostEffect> {
        #[cfg(feature = "quickjs")]
        if let Some(session) = &mut self.session {
            return session.take_effects();
        }
        Vec::new()
    }

    /// Session generation for tagging dispatched host
    /// requests; a delivery for an older generation is stale
    /// (session replaced) and must be dropped by the host.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Outstanding async host requests in this session.
    pub fn pending_requests(&self) -> usize {
        #[cfg(feature = "quickjs")]
        {
            self.session
                .as_ref()
                .map(|s| s.pending_requests)
                .unwrap_or(0)
        }
        #[cfg(not(feature = "quickjs"))]
        {
            0
        }
    }

    /// Drain async host requests queued by the mod
    /// (`herdr.hc`). The host executes them off-thread and
    /// settles each with [`ModWatcher::deliver`], tagged by
    /// [`ModWatcher::generation`].
    pub fn take_requests(&mut self) -> Vec<crate::HostRequest> {
        #[cfg(feature = "quickjs")]
        if let Some(session) = &mut self.session {
            return session.take_requests();
        }
        Vec::new()
    }

    /// Settle one host request: `Ok(json)` resolves the JS
    /// promise with the parsed value, `Err(msg)` rejects it.
    /// Returns true if a pending promise settled; unknown /
    /// stale ids are a no-op (false). Tree updates in place.
    pub fn deliver(
        &mut self,
        id: u64,
        result: Result<String, String>,
    ) -> bool {
        #[cfg(feature = "quickjs")]
        if let Some(session) = &mut self.session {
            let (settled, node, error) = session.deliver(id, result);
            if settled {
                self.kind = session.kind;
                if let Some(node) = node {
                    self.node = node;
                }
                if error.is_some() {
                    self.last_error = error;
                }
            }
            return settled;
        }
        let _ = (id, result);
        false
    }

    /// Live `herdr.child` sessions in this mod session.
    pub fn child_count(&self) -> usize {
        #[cfg(feature = "quickjs")]
        {
            self.session.as_ref().map(|s| s.children).unwrap_or(0)
        }
        #[cfg(not(feature = "quickjs"))]
        {
            0
        }
    }

    /// Deliver one child-session event (refs #812): kind
    /// is `line` / `stderr` / `exit`, payload a JSON
    /// string. Tree updates in place; returns true when a
    /// live handler received it.
    pub fn deliver_child(
        &mut self,
        child_id: u64,
        kind: &str,
        payload: &str,
    ) -> bool {
        #[cfg(feature = "quickjs")]
        if let Some(session) = &mut self.session {
            let (handled, node, error) =
                session.deliver_child(child_id, kind, payload);
            if handled {
                self.kind = session.kind;
                if let Some(node) = node {
                    self.node = node;
                }
                if error.is_some() {
                    self.last_error = error;
                }
            }
            return handled;
        }
        let _ = (child_id, kind, payload);
        false
    }

    /// Start headless CLI entry `herdrCliMain(args)` (refs #537).
    pub fn start_cli(&mut self, args: &[String]) -> Result<(), String> {
        #[cfg(feature = "quickjs")]
        if let Some(session) = &mut self.session {
            return session.start_cli(args);
        }
        let _ = args;
        Err("--run-mod: QuickJS not compiled in this build              (--no-default-features); use a QuickJS build"
            .into())
    }

    /// Poll headless CLI settlement; see session `cli_result`.
    pub fn cli_result(
        &mut self,
    ) -> Result<Option<Result<(i32, String), String>>, String> {
        #[cfg(feature = "quickjs")]
        if let Some(session) = &mut self.session {
            return session.cli_result();
        }
        Ok(Some(Err(
            "missing:--run-mod: QuickJS not compiled in this build".into(),
        )))
    }

    /// Hot-reload if a watched file changed, else tick timers
    /// with real elapsed time. Returns true if the tree changed
    /// (reloaded or re-rendered).
    pub fn poll(&mut self) -> bool {
        if self.poll_mtime() {
            return true;
        }
        self.tick()
    }

    /// Hot-reload check only (refs #564): stat the watched
    /// files and reload when one changed, without entering JS
    /// to tick timers. Hosts run this on a cadence instead of
    /// every frame; timers tick via `tick` when due. Returns
    /// true when a reload produced a new tree.
    pub fn poll_mtime(&mut self) -> bool {
        let changed = self
            .seen
            .iter()
            .any(|(p, seen)| mtime(p) != *seen);
        changed && self.reload()
    }

    /// A timer is due now (real time counted, refs #564), so
    /// the host should `tick` this frame instead of skipping
    /// the mod entirely while idle.
    pub fn timer_due(&self) -> bool {
        self.next_timer_in().is_some_and(|d| d.is_zero())
    }

    /// The host should tick this frame (refs #564): a timer
    /// is due, a host request is outstanding, promise jobs
    /// are queued, or an async module is still loading.
    /// Otherwise idle frames skip JS entry entirely.
    pub fn needs_tick(&self) -> bool {
        if self.timer_due() || self.pending_requests() > 0
            || self.child_count() > 0
        {
            return true;
        }
        #[cfg(feature = "quickjs")]
        {
            self.session.as_ref().is_some_and(|session| {
                !session.module_done || session.runtime.is_job_pending()
            })
        }
        #[cfg(not(feature = "quickjs"))]
        {
            false
        }
    }

    /// Tick timers/promise jobs with real elapsed time since the
    /// last tick. Returns true if the tree changed.
    pub fn tick(&mut self) -> bool {
        #[cfg(feature = "quickjs")]
        {
            let elapsed = self
                .session
                .as_ref()
                .map(|s| s.last_real.elapsed())
                .unwrap_or_default();
            self.tick_after(elapsed)
        }
        #[cfg(not(feature = "quickjs"))]
        {
            false
        }
    }

    /// Tick timers/promise jobs, advancing the mod's virtual
    /// clock by `elapsed` (deterministic; hosts normally use
    /// `tick`/`poll`). Timer/render errors keep the last good
    /// tree and land in `last_error`. Returns true if the tree
    /// changed.
    pub fn tick_after(&mut self, elapsed: Duration) -> bool {
        #[cfg(feature = "quickjs")]
        {
            let Some(session) = &mut self.session else {
                return false;
            };
            if session.timers == 0
                && session.pending_requests == 0
                && session.children == 0
                && session.module_done
            {
                // Still advance the clock so later-scheduled
                // timers (e.g. from set_data render) are relative
                // to now, but skip JS entry when nothing can fire
                // and no promise is outstanding. Async renders in
                // flight have a timer or pending jobs; check jobs.
                if !session.runtime.is_job_pending() {
                    session.now_ms = session
                        .now_ms
                        .saturating_add(elapsed.as_millis() as u64);
                    session.last_real = Instant::now();
                    return false;
                }
            }
            let (node, error) = session.tick_after(elapsed);
            self.kind = session.kind;
            // A tick can both render and surface an error (a
            // script timeout the mod rendered, #216): apply the
            // tree and keep the error, instead of discarding
            // the tree because last_error is set.
            let changed = match node {
                Some(node) if node != self.node => {
                    self.node = node;
                    true
                }
                _ => false,
            };
            self.last_error = error;
            changed
        }
        #[cfg(not(feature = "quickjs"))]
        {
            let _ = elapsed;
            false
        }
    }

    fn reload(&mut self) -> bool {
        let result = match self.embedded {
            Some(src) => load_session_tracked_requests(
                src,
                &self.data,
                None,
                self.host_requests,
            ),
            None => match std::fs::read_to_string(&self.path) {
                Ok(src) => load_session_tracked_requests(
                    &src,
                    &self.data,
                    Some(&self.path),
                    self.host_requests,
                ),
                Err(e) => Err(format!(
                    "mod: cannot read {}: {e}",
                    self.path.display()
                )),
            },
        };
        match result {
            Ok(loaded) => {
                self.node = loaded.node;
                self.kind = loaded.kind;
                self.hotkeys = loaded.hotkeys;
                #[cfg(feature = "quickjs")]
                {
                    self.session = loaded.session;
                }
                self.semantic = loaded.semantic;
                self.adapter_warnings = loaded.adapter_warnings;
                self.reloads += 1;
                // New JS session: in-flight host requests for
                // the old one are stale; hosts drop their
                // deliveries by generation.
                self.generation = self.generation.wrapping_add(1);
                self.last_error = None;
                if self.embedded.is_none() {
                    self.seen = watch_list(&self.path, &loaded.deps);
                }
                true
            }
            Err(e) => {
                // Keep last good tree AND its live session, so a
                // broken edit does not kill running timers.
                self.last_error = Some(e);
                // Record current mtimes so the same broken state is
                // not retried every tick; the next edit (to the mod
                // or a watched helper) triggers a fresh attempt.
                for (p, seen) in &mut self.seen {
                    *seen = mtime(p);
                }
                false
            }
        }
    }
}

fn watch_list(entry: &Path, deps: &[PathBuf]) -> Vec<(PathBuf, Option<SystemTime>)> {
    let mut files = vec![entry.to_path_buf()];
    for d in deps {
        // Entry may appear again canonicalised; compare loosely by
        // canonical form when possible.
        let dup = files.iter().any(|f| {
            f == d
                || std::fs::canonicalize(f).ok().as_deref() == Some(d.as_path())
        });
        if !dup {
            files.push(d.clone());
        }
    }
    files.into_iter().map(|p| {
        let seen = mtime(&p);
        (p, seen)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("rtui-test-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_default_export() {
        let n = parse_mod_source(
            "// hi\nexport default {\"type\":\"v_flex\",\"children\":[{\"type\":\"text\",\"text\":\"hi\"}]};",
        )
        .unwrap();
        assert_eq!(n.kind, "v_flex");
        assert_eq!(n.count(), 2);
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn semantic_adapter_opt_in_loads_counter_and_clicks() {
        let src = include_str!("../../../mods/example-counter/mod.js");
        let mut loaded = load_session_tracked_with_adapter(
            src,
            &HerdrData::default(),
            None,
            true,
            false,
        )
        .unwrap();
        assert_eq!(loaded.kind, ModKind::Render);
        assert!(loaded.semantic.is_some());
        assert!(!loaded.adapter_warnings.is_empty());
        let semantic = loaded.semantic.as_mut().unwrap();
        assert!(semantic.click("counter-inc").unwrap());
        assert!(
            format!("{:?}", semantic.node()).contains("1 click(s) this session")
        );
        // Unsupported seam mods error, never fall back silently.
        assert!(load_session_tracked_with_adapter(
            "import { Input } from \"gpui-base\"; export default class V {}",
            &HerdrData::default(),
            None,
            true,
            false,
        )
        .is_err());
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn evaluates_real_js_with_builders() {
        // Old global style, no imports: must keep working.
        let n = parse_mod_source(
            "const rows=[['t1','working']]; export default v_flex([text('hi'), table([['id','s'],...rows])]);",
        )
        .unwrap();
        assert_eq!(n.children[1].rows[1], vec!["t1", "working"]);
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn canvas_builder_and_json_tree_extract_shapes() {
        // canvas() is an rtui extension builder; shapes/height
        // survive JS extraction, and a plain JSON tree (the
        // no-QuickJS fallback) carries the same node.
        let n = parse_mod_source(
            "import { v_flex, canvas } from \"ratatui-shell\";\n\
             export default v_flex([canvas([\n\
               {type:\"circle\",cx:0.5,cy:0.5,r:0.45,fg:\"#39ff14\"},\n\
               {type:\"points\",points:[[0.5,0.5]]},\n\
             ], {height: 13, title: \" face \"})]);",
        )
        .unwrap();
        let c = &n.children[0];
        assert_eq!(c.kind, "canvas");
        assert_eq!(c.height, 13);
        assert_eq!(c.shapes.len(), 2);
        assert_eq!(c.shapes[0].kind, "circle");
        assert_eq!(c.shapes[0].r, Some(0.45));
        assert_eq!(c.shapes[1].points, vec![[0.5, 0.5]]);
        let n = parse_mod_source(
            "{\"type\":\"canvas\",\"height\":7,\"shapes\":[{\"type\":\"line\",\"x1\":0,\"y1\":0,\"x2\":1,\"y2\":1}]}",
        )
        .unwrap();
        assert_eq!(n.kind, "canvas");
        assert_eq!(n.height, 7);
        assert_eq!(n.shapes[0].x2, Some(1.0));
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn flowchart_builder_and_json_tree_extract_nodes() {
        // flowchart() is an rtui extension builder (refs
        // #690); nodes/edges/ascii survive extraction, and
        // the JSON-tree form carries the same data.
        let n = parse_mod_source(
            "import { v_flex, flowchart } from \"ratatui-shell\";\n\
             export default v_flex([flowchart(\n\
               [{id:'a', label:'Start', status:'ok', action:'pick:a'},\n\
                {id:'b', label:'Valid?', shape:'diamond', monitor:true}],\n\
               [{from:'a', to:'b', label:'go'}], {weight: 9, ascii: true})]);",
        )
        .unwrap();
        let f = &n.children[0];
        assert_eq!(f.kind, "flowchart");
        assert_eq!(f.weight, 9);
        assert!(f.flow_ascii);
        assert_eq!(f.flow_nodes.len(), 2);
        assert_eq!(f.flow_nodes[0].action.as_deref(), Some("pick:a"));
        assert!(f.flow_nodes[1].decision);
        assert!(f.flow_nodes[1].monitor);
        assert_eq!(f.flow_edges[0].label, "go");
        let n = parse_mod_source(
            "{\"type\":\"flowchart\",\"flow_nodes\":[{\"id\":\"a\",\"label\":\"A\"}],\"flow_edges\":[]}",
        )
        .unwrap();
        assert_eq!(n.kind, "flowchart");
        assert_eq!(n.flow_nodes[0].label, "A");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn herdr_binding_data_reaches_js_mod() {
        use crate::HerdrEntry;
        let data = HerdrData {
            source: "demo data (test)".into(),
            live: false,
            terminals: vec![
                HerdrEntry::new("t1 claude", "working (demo)"),
                HerdrEntry::new("t2 codex", "blocked (demo)"),
            ],
            machines: vec![HerdrEntry::new("this machine", "demo")],
            ..Default::default()
        };
        let n = parse_mod_source_with(
            "export default v_flex([\n\
               text(herdr.live() ? 'live' : herdr.source()),\n\
               table([['terminal','detail'], ...herdr.terminals().map(t => [t.label, t.detail])]),\n\
               list(herdr.machines().map(m => m.label)),\n\
             ]);",
            &data,
        )
        .unwrap();
        assert_eq!(n.children[0].text.as_deref(), Some("demo data (test)"));
        assert_eq!(n.children[1].rows[1], vec!["t1 claude", "working (demo)"]);
        assert_eq!(n.children[1].rows[2], vec!["t2 codex", "blocked (demo)"]);
        assert_eq!(n.children[2].items, vec!["this machine"]);

        // Live flag + empty data are visible to mods too, and a mod
        // written defensively (typeof check) still loads.
        let live = HerdrData { live: true, source: "hc connected".into(), ..Default::default() };
        let n = parse_mod_source_with(
            "export default text(typeof herdr !== 'undefined' && herdr.live() ? herdr.source() : 'fallback');",
            &live,
        )
        .unwrap();
        assert_eq!(n.text.as_deref(), Some("hc connected"));
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn help_sections_and_prefix_reach_js_mod() {
        // #152: mods render the host's help data instead of
        // hard-coding keys / Ctrl+B. Import + global forms, and
        // settings().prefix carries the raw configured chord.
        let data = HerdrData {
            prefix: "ctrl+a".into(),
            prefix_label: "Ctrl+A".into(),
            help_sections: vec![crate::HelpSection {
                title: "Prefix: Ctrl+A, then".into(),
                rows: vec![["?".into(), "this help (toggle)".into()]],
            }],
            ..Default::default()
        };
        let n = parse_mod_source_with(
            "import { prefix, helpSections, settings } from \"herdr\";\n\
             const s = helpSections();\n\
             s[0].rows.push(['x', 'mutated copy only']);\n\
             export default text(prefix() + ' ' + settings().prefix + ' '\n\
               + s[0].title + ' ' + s[0].rows[0].join('=') + ' '\n\
               + herdr.helpSections()[0].rows.length);",
            &data,
        )
        .unwrap();
        assert_eq!(
            n.text.as_deref(),
            Some("Ctrl+A ctrl+a Prefix: Ctrl+A, then ?=this help (toggle) 1")
        );
        // No host data: empty, not a hard-coded fallback.
        let n = parse_mod_source(
            "import { prefix, helpSections } from \"herdr\";\n\
             export default text(JSON.stringify([prefix(), helpSections()]));",
        )
        .unwrap();
        assert_eq!(n.text.as_deref(), Some("[\"\",[]]"));
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn host_effects_copy_open_report() {
        let dir = temp_dir("effects");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, copyText, openUrl, reportIssue } from \"herdr\";\n",
            "import { button } from \"ratatui-shell\";\n",
            "copyText('load-time'); setTimeout(() => copyText('timer'), 0);\n",
            "action(\"go\", () => { const r = reportIssue();",
            " copyText(r.url); openUrl(r.url);",
            " openUrl(\"http://example.com/\");",
            " openUrl(\"javascript:alert(1)\"); });\n",
            "export default () => button(\"[ Report issue ]\", \"go\");\n",
        )).unwrap();
        let data = HerdrData {
            report_markdown: "## Diagnostics".into(),
            report_url: "https://github.com/jshawnwang/herdr-rtui/issues/new?title=x".into(),
            ..Default::default()
        };
        let mut w = ModWatcher::new_with(p, data).unwrap();
        // Load-time and timer effects drop: only a click is a gesture.
        w.tick_after(Duration::from_millis(10));
        assert!(w.take_effects().is_empty(), "load/timer queue nothing");
        assert!(w.click("go"));
        assert_eq!(w.take_effects(), vec![
            crate::HostEffect::CopyText(
                "https://github.com/jshawnwang/herdr-rtui/issues/new?title=x".into()),
            crate::HostEffect::OpenUrl(
                "https://github.com/jshawnwang/herdr-rtui/issues/new?title=x".into()),
        ], "http/javascript URLs dropped");
        assert!(crate::validate_open_url("https://example.com/x").is_ok());
        assert!(crate::validate_open_url("https://exa mple.com/").is_err());
        assert!(crate::validate_open_url("file:///etc/passwd").is_err());
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn set_badge_effects_queue_coalesce_clear() {
        // #355: setBadge is not gesture-bound (load/timer
        // queue like notify), queued calls coalesce to the
        // last one, null/"" clears, numbers stringify, bad
        // types throw TypeError, and a click does not drop
        // a queued badge.
        let dir = temp_dir("badge");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, setBadge } from \"herdr\";\n",
            "import { text, button } from \"ratatui-shell\";\n",
            "let log = 'load';\n",
            "setBadge('○'); setBadge('●');\n",
            "setTimeout(() => setBadge('!'), 0);\n",
            "action(\"count\", () => setBadge(3));\n",
            "action(\"clear\", () => setBadge(null));\n",
            "action(\"empty\", () => setBadge(''));\n",
            "action(\"bad\", () => {\n",
            "  try { setBadge({}); log = 'bad-allowed'; }\n",
            "  catch (e) { log = 'bad=' + e.constructor.name; }\n",
            "});\n",
            "export default () => text(log);\n",
        )).unwrap();
        let mut w = ModWatcher::new_with(p, HerdrData::default()).unwrap();
        // Load calls coalesced: only the last survives.
        assert_eq!(w.take_effects(), vec![
            crate::HostEffect::SetBadge(Some("●".into())),
        ]);
        // Timer call queues without a gesture.
        w.tick_after(Duration::from_millis(10));
        assert_eq!(w.take_effects(), vec![
            crate::HostEffect::SetBadge(Some("!".into())),
        ]);
        // Click handler: number stringifies.
        assert!(w.click("count"));
        assert_eq!(w.take_effects(), vec![
            crate::HostEffect::SetBadge(Some("3".into())),
        ]);
        // null and "" both clear.
        assert!(w.click("clear"));
        assert_eq!(w.take_effects(), vec![
            crate::HostEffect::SetBadge(None),
        ]);
        assert!(w.click("empty"));
        assert_eq!(w.take_effects(), vec![
            crate::HostEffect::SetBadge(None),
        ]);
        // Bad type throws, queues nothing.
        assert!(w.click("bad"));
        assert!(w.take_effects().is_empty());
        assert!(w.node.text.as_deref().unwrap().contains("bad=TypeError"),
                "{:?}", w.node.text);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn herdr_run_validation_queue_and_commands_424() {
        // #424 Q1/Q11: known-command arg errors throw sync
        // (upstream), unknown/unsupported queue for host
        // toast, any context queues (load/timer/click),
        // cap 16 pending, shorthand name:value, commands()
        // lists only the supported subset (37).
        let dir = temp_dir("run424");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, run, commands } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "let log = '';\n",
            "const t = (label, fn) => { try { fn(); log += label + '=ok '; }\n",
            "  catch (e) { log += label + '=throw:' + e.message + ' '; } };\n",
            "run('app.help');\n",
            "setTimeout(() => run('tab.next'), 0);\n",
            "t('unknownkey', () => run('tab.new', {bogus: 1}));\n",
            "t('nonobject', () => run('tab.new', 'x'));\n",
            "t('arrayargs', () => run('tab.new', []));\n",
            "t('badid', () => run('tab.close', {id: 3}));\n",
            "t('nullid', () => run('tab.close', {id: null}));\n",
            "t('nonstring', () => run(3));\n",
            "t('shorthand-none', () => run('app.help:x'));\n",
            "run('space.select:2');\n",
            "run('app.theme:dark');\n",
            "run('app.settings', {section: 'general'});\n",
            "run('no.such.command', {any: 1});\n",
            "run('mymod.hello');\n",
            "const cmds = commands();\n",
            "log += 'cmds=' + cmds.length\n",
            "  + ' has-help=' + cmds.some(c => c.name === 'app.help')\n",
            "  + ' has-settings=' + cmds.some(c => c.name === 'app.settings')\n",
            "  + ' theme-args=' + JSON.stringify(\n",
            "      cmds.find(c => c.name === 'app.theme').args);\n",
            "action('cap', () => {\n",
            "  let n = 0;\n",
            "  try { for (let i = 0; i < 40; i++) { run('tab.next'); n++; } }\n",
            "  catch (e) { log += ' cap=' + n + ':' + e.message; }\n",
            "});\n",
            "action('big', () => t('big',\n",
            "  () => run('tab.new', {name: 'x'.repeat(20000)})));\n",
            "export default () => text(log);\n",
        )).unwrap();
        let mut w = ModWatcher::new_with(p, HerdrData::default()).unwrap();
        let rc = |name: &str, args: &str| crate::HostEffect::RunCommand {
            name: name.into(), args: args.into(),
        };
        // Load-time queue (any context), in call order;
        // sync throws queued nothing.
        assert_eq!(w.take_effects(), vec![
            rc("app.help", "null"),
            rc("tab.close", "{\"id\":null}"),
            rc("space.select", "{\"index\":2}"),
            rc("app.theme", "{\"name\":\"dark\"}"),
            rc("app.settings", "{\"section\":\"general\"}"),
            rc("no.such.command", "{\"any\":1}"),
            rc("mymod.hello", "null"),
        ]);
        let log = w.node.text.clone().unwrap_or_default();
        assert!(log.contains("unknownkey=throw:tab.new: unknown argument(s): bogus"), "{log}");
        assert!(log.contains("nonobject=throw:tab.new: arguments must be an object"), "{log}");
        assert!(log.contains("arrayargs=throw:"), "{log}");
        assert!(log.contains("badid=throw:tab.close: argument id must be a string"), "{log}");
        assert!(log.contains("nullid=ok"), "{log}");
        assert!(log.contains("nonstring=throw:"), "{log}");
        assert!(log.contains("shorthand-none=throw:app.help: unexpected shorthand"), "{log}");
        assert!(log.contains("cmds=37 has-help=true has-settings=false"), "{log}");
        assert!(log.contains("theme-args=[{\"name\":\"name\",\"required\":true}]"), "{log}");
        // Timer context queues too.
        w.tick_after(Duration::from_millis(10));
        assert_eq!(w.take_effects(), vec![rc("tab.next", "null")]);
        // Cap: 16 pending then throw.
        assert!(w.click("cap"));
        assert_eq!(w.take_effects().len(), 16);
        let log = w.node.text.clone().unwrap_or_default();
        assert!(log.contains("cap=16:herdr.run: too many pending"), "{log}");
        // Oversized args throw sync, queue nothing.
        assert!(w.click("big"));
        assert!(w.take_effects().is_empty());
        let log = w.node.text.clone().unwrap_or_default();
        assert!(log.contains("big=throw:herdr.run: args too large"), "{log}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn overlay_effects_gesture_bound_and_props_192() {
        // #192: openOverlay queues only inside a gesture and
        // returns its id; timer/load calls throw; layout
        // overlays throw clearly; props() carries spec props
        // + overlay id; self-close queues from anywhere.
        let dir = temp_dir("overlay-effects");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, openOverlay, closeOverlay, props } from \"herdr\";\n",
            "import { text, button } from \"ratatui-shell\";\n",
            "let log = 'props=' + JSON.stringify(props());\n",
            "try { openOverlay({mod: 'x'}); log += ' load-opened'; }\n",
            "catch (e) { log += ' load-threw'; }\n",
            "setTimeout(() => { try { openOverlay({mod: 'x'}); }\n",
            "  catch (e) { log += ' timer-threw'; } }, 0);\n",
            "action(\"open\", () => {\n",
            "  const id = openOverlay({mod: 'braille-clock', kind: 'window', props: {a: 1}});\n",
            "  log += ' opened=' + id;\n",
            "  try { openOverlay({layout: []}); } catch (e) { log += ' layout-threw'; }\n",
            "});\n",
            "action(\"close-self\", () => closeOverlay(props().overlay));\n",
            "export default () => text(log);\n",
        )).unwrap();
        let data = HerdrData {
            props: serde_json::json!({"overlay": "overlay-9", "a": 1}),
            ..Default::default()
        };
        let mut w = ModWatcher::new_with(p, data).unwrap();
        assert_eq!(
            w.node.text.as_deref(),
            Some("props={\"a\":1,\"overlay\":\"overlay-9\"} load-threw")
        );
        w.tick_after(Duration::from_millis(10));
        assert!(w.take_effects().is_empty(), "timer queues nothing");
        assert!(w.click("open"));
        let effects = w.take_effects();
        assert_eq!(effects.len(), 1, "{effects:?}");
        match &effects[0] {
            crate::HostEffect::OpenOverlay { id, spec } => {
                assert!(id.starts_with("overlay-"), "{id}");
                assert!(spec.contains("braille-clock"), "{spec}");
            }
            other => panic!("expected OpenOverlay, got {other:?}"),
        }
        assert!(w.node.text.as_deref().unwrap().contains("timer-threw"));
        assert!(w.node.text.as_deref().unwrap().contains("layout-threw"));
        assert!(w.click("close-self"));
        assert_eq!(
            w.take_effects(),
            vec![crate::HostEffect::CloseOverlay("overlay-9".into())]
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn xwindow_capture_gesture_bound_468() {
        // #468: capture start/stop queue only inside a
        // gesture (click/key handler); load/timer/render
        // throw; windowId validated (number/decimal/0x).
        let dir = temp_dir("xwindow468");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, xWindowCapture, xWindowStop } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "let log = '';\n",
            "try { xWindowCapture({windowId: 42}); log += 'load-queued '; }\n",
            "catch (e) { log += 'load-threw '; }\n",
            "setTimeout(() => { try { xWindowCapture({windowId: 42}); }\n",
            "  catch (e) { log += 'timer-threw '; } }, 0);\n",
            "action('key:enter', () => xWindowCapture({windowId: '0x2a'}));\n",
            "action('stop', () => xWindowStop());\n",
            "action('bad', () => {\n",
            "  for (const v of [0, -1, 4294967296, 'x', null]) {\n",
            "    try { xWindowCapture({windowId: v}); log += 'bad-queued '; }\n",
            "    catch (e) { log += 'bad-threw '; } } });\n",
            "export default () => {\n",
            "  try { xWindowStop(); } catch (e) { log += 'render-threw '; }\n",
            "  return text(log); };\n",
        )).unwrap();
        let mut w = ModWatcher::new_with(p, HerdrData::default()).unwrap();
        assert!(w.take_effects().is_empty(), "load queues nothing");
        w.tick_after(Duration::from_millis(10));
        assert!(w.take_effects().is_empty(), "timer queues nothing");
        assert!(w.click("key:enter"));
        assert_eq!(w.take_effects(), vec![
            crate::HostEffect::XWindowCapture { window_id: "42".into() },
        ]);
        assert!(w.click("stop"));
        assert_eq!(w.take_effects(), vec![crate::HostEffect::XWindowStop]);
        assert!(w.click("bad"));
        assert!(w.take_effects().is_empty());
        let log = w.node.text.clone().unwrap_or_default();
        assert!(log.contains("load-threw"), "{log}");
        assert!(log.contains("timer-threw"), "{log}");
        assert!(!log.contains("bad-queued"), "{log}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn host_requests_deliver_settles_and_rejects_clearly() {
        // Async plumbing: herdr.hc queues a request, host
        // drains + delivers, promise settles and re-renders.
        // Demo/no-dispatcher and non-allowlisted methods
        // reject clearly; notify queues without a gesture.
        let dir = temp_dir("host-requests");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, hc, notify } from \"herdr\";\n",
            "import { text, button } from \"ratatui-shell\";\n",
            "let log = 'idle';\n",
            "notify({title: 'load', body: 'no gesture needed'});\n",
            "action(\"go\", async () => {\n",
            "  try {\n",
            "    const r = await hc(\"terminal.list\", {});\n",
            "    log = 'listed=' + r.terminals.length;\n",
            "  } catch (e) { log = 'err=' + e.message; }\n",
            "});\n",
            "action(\"bad\", async () => {\n",
            "  try { await hc(\"machine.exec\", {}); log = 'bad-allowed'; }\n",
            "  catch (e) { log = 'bad=' + e.message; }\n",
            "});\n",
            "export default () => text(log);\n",
        )).unwrap();
        let live = HerdrData {
            live: true,
            source: "hc connected (test)".into(),
            ..Default::default()
        };
        // No dispatcher (check/snapshot shape): clear reject.
        let mut w = ModWatcher::new_with(p.clone(), live.clone()).unwrap();
        assert!(w.click("go"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("not available in demo/snapshot/check"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        // Notify queued at load without a gesture.
        assert_eq!(w.take_effects(), vec![
            crate::HostEffect::Notify {
                title: "load".into(),
                body: "no gesture needed".into(),
            },
        ]);

        // With dispatcher + live: queue, drain, deliver, settle.
        let mut w =
            ModWatcher::new_with_host_requests(p.clone(), live).unwrap();
        let _ = w.take_effects();
        assert!(w.click("go"));
        let reqs = w.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert_eq!(reqs[0].op, "hc");
        assert!(reqs[0].params.contains("terminal.list"), "{}", reqs[0].params);
        assert_eq!(w.pending_requests(), 1);
        // Unknown id: no-op, promise untouched.
        assert!(!w.deliver(9999, Ok("{}".into())));
        assert_eq!(w.pending_requests(), 1);
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"terminals\":[{\"address\":\"t1\"}]}".into()),
        ));
        assert_eq!(w.pending_requests(), 0);
        assert_eq!(w.node.text.as_deref(), Some("listed=1"));
        // Settling twice is a no-op.
        assert!(!w.deliver(reqs[0].id, Ok("{}".into())));
        // Non-allowlisted method rejects in JS, queues nothing.
        assert!(w.click("bad"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap().contains("not allowed"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());

        // Demo data with dispatcher: still a clear reject.
        let demo = HerdrData {
            live: false,
            source: "demo data (test)".into(),
            ..Default::default()
        };
        let mut w = ModWatcher::new_with_host_requests(p, demo).unwrap();
        assert!(w.click("go"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("not available in demo (no live hc)"),
            "{:?}", w.node.text
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn worktree_binding_queues_op_and_rejects_in_demo() {
        // herdr.worktree queues op "worktree" for the host
        // dispatcher; bad actions reject in JS; demo rejects
        // clearly instead of touching git.
        let dir = temp_dir("worktree-binding");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, worktree } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "let log = 'idle';\n",
            "action(\"go\", async () => {\n",
            "  try {\n",
            "    const r = await worktree(\"list\", {});\n",
            "    log = 'entries=' + r.entries.length;\n",
            "  } catch (e) { log = 'err=' + e.message; }\n",
            "});\n",
            "action(\"bad\", async () => {\n",
            "  try { await worktree(\"exec\", {}); log = 'bad-allowed'; }\n",
            "  catch (e) { log = 'bad=' + e.message; }\n",
            "});\n",
            "export default () => text(log);\n",
        )).unwrap();
        let live = HerdrData {
            live: true,
            source: "hc connected (test)".into(),
            ..Default::default()
        };
        let mut w =
            ModWatcher::new_with_host_requests(p.clone(), live).unwrap();
        assert!(w.click("go"));
        let reqs = w.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert_eq!(reqs[0].op, "worktree");
        assert!(reqs[0].params.contains("\"list\""), "{}", reqs[0].params);
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"entries\":[{\"path\":\"/repo\"}]}".into()),
        ));
        assert_eq!(w.node.text.as_deref(), Some("entries=1"));
        // Non-allowlisted action rejects in JS, queues nothing.
        assert!(w.click("bad"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap().contains("not allowed"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        // Demo data with dispatcher: clear reject.
        let demo = HerdrData {
            live: false,
            source: "demo data (test)".into(),
            ..Default::default()
        };
        let mut w = ModWatcher::new_with_host_requests(p, demo).unwrap();
        assert!(w.click("go"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("herdr.worktree is not available in demo"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn llm_complete_binding_queues_op_and_rejects_in_demo() {
        let dir = temp_dir("llm-binding");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, llmComplete } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "let log = 'idle';\n",
            "action(\"go\", async () => {\n",
            "  try {\n",
            "    const r = await llmComplete({prompt: 'hi'});\n",
            "    log = 'text=' + r.text;\n",
            "  } catch (e) { log = 'err=' + e.message; }\n",
            "});\n",
            "export default () => text(log);\n",
        )).unwrap();
        let live = HerdrData {
            live: true,
            source: "hc connected (test)".into(),
            ..Default::default()
        };
        let mut w =
            ModWatcher::new_with_host_requests(p.clone(), live).unwrap();
        assert!(w.click("go"));
        let reqs = w.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert_eq!(reqs[0].op, "llmComplete");
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"text\":\"yo\"}".into()),
        ));
        assert_eq!(w.node.text.as_deref(), Some("text=yo"));
        let demo = HerdrData {
            live: false,
            source: "demo data (test)".into(),
            ..Default::default()
        };
        let mut w = ModWatcher::new_with_host_requests(p, demo).unwrap();
        assert!(w.click("go"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("herdr.llmComplete is not available in demo"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn cli_main_settles_code_output_throw_and_missing() {
        // Headless --run-mod entry (refs #537): herdrCliMain
        // args/code/output, host request queueing, throw and
        // missing-main are distinct settlements.
        let dir = temp_dir("cli-main");
        std::fs::write(
            dir.join("helper.js"),
            "export const helper = 'from-helper';\n",
        )
        .unwrap();
        let p = dir.join("cli.js");
        std::fs::write(&p, concat!(
            "import { helper } from \"./helper.js\";\n",
            "globalThis.herdrCliMain = async (args) => {\n",
            "  const r = await herdr.bundle('stat', {root: '/tmp/b', path: '.'});\n",
            "  if (args[0] === 'throw') throw new Error('boom-cli');\n",
            "  return { code: args[0] === 'fail' ? 7 : 0,\n",
            "    output: 'args=' + args.join(',') + ' ' + helper + ' exists=' + r.exists };\n",
            "};\n",
            "export default 'cli';\n",
        )).unwrap();
        let live = HerdrData {
            live: true,
            source: "headless --run-mod (test)".into(),
            ..Default::default()
        };
        let mut w =
            ModWatcher::new_with_host_requests(p.clone(), live.clone()).unwrap();
        w.start_cli(&["ok".into(), "x".into()]).unwrap();
        let reqs = w.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert_eq!(reqs[0].op, "bundle");
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"exists\":true,\"kind\":\"dir\",\"bytes\":0}".into()),
        ));
        w.tick_after(Duration::from_millis(10));
        assert_eq!(
            w.cli_result().unwrap(),
            Some(Ok((0, "args=ok,x from-helper exists=true".into())))
        );
        // Throw settles as throw:, missing as missing:.
        let mut w2 =
            ModWatcher::new_with_host_requests(p.clone(), live.clone()).unwrap();
        w2.start_cli(&["throw".into()]).unwrap();
        let reqs = w2.take_requests();
        assert!(w2.deliver(reqs[0].id, Ok("{\"exists\":true}".into())));
        w2.tick_after(Duration::from_millis(10));
        match w2.cli_result().unwrap() {
            Some(Err(e)) => assert!(e.starts_with("throw:boom-cli"), "{e}"),
            other => panic!("expected throw, got {other:?}"),
        }
        let p3 = dir.join("nomain.js");
        std::fs::write(&p3, "export default 'x';\n").unwrap();
        let mut w3 =
            ModWatcher::new_with_host_requests(p3, live).unwrap();
        w3.start_cli(&[]).unwrap();
        match w3.cli_result().unwrap() {
            Some(Err(e)) => assert!(e.starts_with("missing:"), "{e}"),
            other => panic!("expected missing, got {other:?}"),
        }
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn bundle_binding_queues_op_and_rejects_clearly() {
        // herdr.bundle (#537) queues op "bundle" for the host
        // dispatcher; bad actions reject in JS; demo rejects
        // clearly instead of fetching/writing.
        let dir = temp_dir("bundle-binding");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, bundle } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "let log = 'idle';\n",
            "action(\"go\", async () => {\n",
            "  try {\n",
            "    const r = await bundle(\"stat\", {root: '/tmp/b', path: '.'});\n",
            "    log = 'exists=' + r.exists;\n",
            "  } catch (e) { log = 'err=' + e.message; }\n",
            "});\n",
            "action(\"bad\", async () => {\n",
            "  try { await bundle(\"nuke\", {root: '/tmp/b'}); log = 'bad-allowed'; }\n",
            "  catch (e) { log = 'bad=' + e.message; }\n",
            "});\n",
            "action(\"noroot\", async () => {\n",
            "  try { await bundle(\"stat\", {path: '.'}); log = 'bad-allowed'; }\n",
            "  catch (e) { log = 'noroot=' + e.message; }\n",
            "});\n",
            "export default () => text(log);\n",
        )).unwrap();
        let live = HerdrData {
            live: true,
            source: "hc connected (test)".into(),
            ..Default::default()
        };
        let mut w =
            ModWatcher::new_with_host_requests(p.clone(), live).unwrap();
        assert!(w.click("go"));
        let reqs = w.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert_eq!(reqs[0].op, "bundle");
        assert!(reqs[0].params.contains("\"stat\""), "{}", reqs[0].params);
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"exists\":true,\"kind\":\"dir\",\"bytes\":0}".into()),
        ));
        assert_eq!(w.node.text.as_deref(), Some("exists=true"));
        // Non-allowlisted action + missing root reject in JS.
        assert!(w.click("bad"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap().contains("not allowed"),
            "{:?}", w.node.text
        );
        assert!(w.click("noroot"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap().contains("params.root"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        // Demo data with dispatcher: clear reject, no queue.
        let demo = HerdrData {
            live: false,
            source: "demo data (test)".into(),
            ..Default::default()
        };
        let mut w = ModWatcher::new_with_host_requests(p, demo).unwrap();
        assert!(w.click("go"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("herdr.bundle is not available in demo"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn hc_argv_form_queues_pure_b_and_gates_demo_snapshot() {
        // Pure B (#417): hc(["machine","ls"]) queues argv
        // untouched; non-strings drop (upstream strings());
        // empty/non-array means no args; demo rejects,
        // snapshot (no dispatcher) rejects, --check
        // (checking, not live) queues for real execution.
        let dir = temp_dir("hc-argv");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { hc, checking, action } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "let log = 'checking=' + checking();\n",
            "action(\"go\", async () => {\n",
            "  try {\n",
            "    const r = await hc([\"machine\", \"ls\", 3, \"--json\"]);\n",
            "    log = 'code=' + r.code + ' out=' + r.stdout.trim();\n",
            "  } catch (e) { log = 'err=' + e.message; }\n",
            "});\n",
            "action(\"empty\", async () => {\n",
            "  const r = await hc();\n",
            "  log = 'empty=' + r.code;\n",
            "});\n",
            "export default () => text(log);\n",
        )).unwrap();
        let live = HerdrData {
            live: true,
            source: "hc connected (test)".into(),
            ..Default::default()
        };
        let mut w =
            ModWatcher::new_with_host_requests(p.clone(), live.clone()).unwrap();
        assert_eq!(w.node.text.as_deref(), Some("checking=false"));
        assert!(w.click("go"));
        let reqs = w.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert_eq!(reqs[0].op, "hc");
        assert_eq!(
            reqs[0].params,
            "{\"argv\":[\"machine\",\"ls\",\"--json\"]}"
        );
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"code\":0,\"stdout\":\"[]\\n\",\"stderr\":\"\"}".into()),
        ));
        assert_eq!(w.node.text.as_deref(), Some("code=0 out=[]"));
        assert!(w.click("empty"));
        let reqs = w.take_requests();
        assert_eq!(reqs[0].params, "{\"argv\":[]}");
        // Snapshot shape: no dispatcher rejects clearly.
        let mut w = ModWatcher::new_with(p.clone(), live).unwrap();
        assert!(w.click("go"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("not available in snapshot"),
            "{:?}", w.node.text
        );
        // Demo rejects; check (checking, not live) queues.
        let demo = HerdrData {
            live: false,
            demo: true,
            checking: true,
            source: "demo data (test)".into(),
            ..Default::default()
        };
        let mut w =
            ModWatcher::new_with_host_requests(p.clone(), demo).unwrap();
        assert!(w.click("go"));
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("not available in demo"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        let check = HerdrData {
            live: false,
            checking: true,
            source: "hc connected (test)".into(),
            ..Default::default()
        };
        let mut w = ModWatcher::new_with_host_requests(p, check).unwrap();
        assert_eq!(w.node.text.as_deref(), Some("checking=true"));
        assert!(w.click("go"));
        assert_eq!(w.take_requests().len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn exec_binding_queues_op_and_rejects_clearly() {
        // herdr.exec (#353) queues op "exec" for the host
        // dispatcher and resolves {code, stdout, stderr};
        // bad types and options.on reject in JS and queue
        // nothing; demo and no-dispatcher (check/snapshot
        // shape) reject clearly and never spawn. Init-time
        // call (gallery shape) queues without a gesture.
        let dir = temp_dir("exec-binding");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, exec } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "let log = 'idle';\n",
            "exec(\"ls\", []).then((r) => { log = 'init=' + r.code; })\n",
            "  .catch((e) => { log = 'init-err=' + e.message; });\n",
            "action(\"go\", async () => {\n",
            "  try {\n",
            "    const r = await exec(\"echo\", [\"hi;there\"],\n",
            "      {timeout: 5000});\n",
            "    log = 'code=' + r.code + ' out=' + r.stdout.trim();\n",
            "  } catch (e) { log = 'err=' + e.message; }\n",
            "});\n",
            "action(\"bad\", async () => {\n",
            "  const cases = [\n",
            "    () => exec(3), () => exec(\"echo\", \"x\"),\n",
            "    () => exec(\"echo\", [1]),\n",
            "    () => exec(\"echo\", [], {on: \"box\"}),\n",
            "    () => exec(\"echo\", [], {timeout: 0}),\n",
            "    () => exec(\"echo\", [], {shell: true}),\n",
            "  ];\n",
            "  let msgs = [];\n",
            "  for (const c of cases) {\n",
            "    try { await c(); msgs.push(\'ALLOWED\'); }\n",
            "    catch (e) { msgs.push(e.message); }\n",
            "  }\n",
            "  log = msgs.join(\" | \");\n",
            "});\n",
            "export default () => text(log);\n",
        )).unwrap();
        let live = HerdrData {
            live: true,
            source: "hc connected (test)".into(),
            ..Default::default()
        };
        // No dispatcher (check/snapshot shape): the init
        // call rejects clearly instead of spawning/hanging.
        let mut w = ModWatcher::new_with(p.clone(), live.clone()).unwrap();
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("not available in demo/snapshot/check"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        // With dispatcher + live: init call queues op exec.
        let mut w =
            ModWatcher::new_with_host_requests(p.clone(), live).unwrap();
        let reqs = w.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert_eq!(reqs[0].op, "exec");
        assert!(reqs[0].params.contains("\"ls\""), "{}", reqs[0].params);
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"code\":0,\"stdout\":\"\",\"stderr\":\"\",\"truncated\":false}".into()),
        ));
        assert_eq!(w.node.text.as_deref(), Some("init=0"));
        // Action call resolves the delivered result.
        assert!(w.click("go"));
        let reqs = w.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert!(reqs[0].params.contains("hi;there"), "{}", reqs[0].params);
        assert!(reqs[0].params.contains("5000"), "{}", reqs[0].params);
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"code\":0,\"stdout\":\"hi;there\\n\",\"stderr\":\"\",\"truncated\":false}".into()),
        ));
        assert_eq!(
            w.node.text.as_deref(),
            Some("code=0 out=hi;there")
        );
        // Host rejection (cannot start) settles as a reject.
        assert!(w.click("go"));
        let reqs = w.take_requests();
        assert!(w.deliver(
            reqs[0].id,
            Err("herdr.exec: cannot start \"echo\": No such file".into()),
        ));
        assert!(
            w.node.text.as_deref().unwrap().contains("cannot start"),
            "{:?}", w.node.text
        );
        // Bad types / on / timeout / unknown option reject
        // in JS, queue nothing.
        assert!(w.click("bad"));
        w.tick_after(Duration::from_millis(10));
        let log = w.node.text.clone().unwrap();
        assert!(!log.contains("ALLOWED"), "{log}");
        assert!(log.contains("command must be"), "{log}");
        assert!(log.contains("options.on"), "{log}");
        assert!(log.contains("unknown option"), "{log}");
        assert!(w.take_requests().is_empty());
        // Demo data with dispatcher: clear reject, no spawn.
        let demo = HerdrData {
            live: false,
            source: "demo data (test)".into(),
            ..Default::default()
        };
        let mut w = ModWatcher::new_with_host_requests(p, demo).unwrap();
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("herdr.exec is not available in demo"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn child_binding_queues_ops_and_delivers_events() {
        // herdr.child (#812) queues childSpawn/Write/Close
        // host requests, delivers line/stderr/exit events
        // into handlers exactly once, and throws named in
        // demo / no-dispatcher instead of spawning.
        let dir = temp_dir("child-binding");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, child } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "let log = 'idle';\n",
            "let session = null;\n",
            "action(\"start\", () => {\n",
            "  try {\n",
            "    session = child({\n",
            "      command: \"cat\", args: [],\n",
            "      onLine: (l) => { log = 'line:' + l; },\n",
            "      onStderr: (l) => { log = 'stderr:' + l; },\n",
            "      onExit: (e) => {\n",
            "        log = 'exit:' + e.code + ':' + e.error;\n",
            "        session = null;\n",
            "      },\n",
            "    });\n",
            "    log = 'started';\n",
            "  } catch (e) { log = 'err:' + e.message; }\n",
            "});\n",
            "action(\"ping\", () => {\n",
            "  log = 'write:' + session.write('{\"ping\":1}');\n",
            "});\n",
            "action(\"bad\", () => {\n",
            "  const cases = [\n",
            "    () => child({}),\n",
            "    () => child({command: \"cat\", shell: true}),\n",
            "    () => child({command: \"cat\", onLine: 3}),\n",
            "    () => session.write('a\\nb'),\n",
            "  ];\n",
            "  let msgs = [];\n",
            "  for (const c of cases) {\n",
            "    try { c(); msgs.push('ALLOWED'); }\n",
            "    catch (e) { msgs.push(e.message); }\n",
            "  }\n",
            "  log = msgs.join(' | ');\n",
            "});\n",
            "export default () => text(log);\n",
        )).unwrap();
        let live = HerdrData {
            live: true,
            source: "hc connected (test)".into(),
            ..Default::default()
        };
        // No dispatcher (check/snapshot shape): named
        // throw, nothing queued, never spawns.
        let mut w = ModWatcher::new_with(p.clone(), live.clone()).unwrap();
        assert!(w.click("start"));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("not available in demo/snapshot/check"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        // Demo data with dispatcher: same named refusal.
        let demo = HerdrData {
            live: false,
            source: "demo data (test)".into(),
            ..Default::default()
        };
        let mut w =
            ModWatcher::new_with_host_requests(p.clone(), demo).unwrap();
        assert!(w.click("start"));
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("herdr.child is not available in demo"),
            "{:?}", w.node.text
        );
        assert!(w.take_requests().is_empty());
        // Live: spawn queues, ack settles, write queues,
        // events deliver in order, exit exactly once.
        let mut w =
            ModWatcher::new_with_host_requests(p, live).unwrap();
        assert!(w.click("start"));
        assert_eq!(w.node.text.as_deref(), Some("started"));
        assert_eq!(w.child_count(), 1);
        let reqs = w.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert_eq!(reqs[0].op, "childSpawn");
        assert!(reqs[0].params.contains("\"cat\""), "{}", reqs[0].params);
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"child\":1,\"pid\":42}".into()),
        ));
        assert!(w.click("ping"));
        assert_eq!(w.node.text.as_deref(), Some("write:true"));
        let reqs = w.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        assert_eq!(reqs[0].op, "childWrite");
        assert!(
            reqs[0].params.contains("ping"),
            "{}", reqs[0].params
        );
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"child\":1}".into()),
        ));
        assert!(w.deliver_child(1, "line", "\"{\\\"ping\\\":1}\""));
        assert_eq!(
            w.node.text.as_deref(),
            Some("line:{\"ping\":1}")
        );
        assert!(w.deliver_child(1, "stderr", "\"oops\""));
        assert_eq!(w.node.text.as_deref(), Some("stderr:oops"));
        assert!(w.deliver_child(
            1,
            "exit",
            "{\"code\":0,\"signal\":null,\"error\":null}",
        ));
        assert_eq!(w.node.text.as_deref(), Some("exit:0:null"));
        assert_eq!(w.child_count(), 0);
        // Second exit / unknown id: no-op, log unchanged.
        assert!(!w.deliver_child(
            1,
            "exit",
            "{\"code\":9,\"signal\":null,\"error\":null}",
        ));
        assert_eq!(w.node.text.as_deref(), Some("exit:0:null"));
        // Bad shapes throw named, queue nothing. (session
        // is null after exit, so restart first for write.)
        assert!(w.click("start"));
        let reqs = w.take_requests();
        assert!(w.deliver(
            reqs[0].id,
            Ok("{\"child\":2,\"pid\":43}".into()),
        ));
        assert!(w.click("bad"));
        let log = w.node.text.clone().unwrap();
        assert!(!log.contains("ALLOWED"), "{log}");
        assert!(log.contains("command must be"), "{log}");
        assert!(log.contains("unknown option"), "{log}");
        assert!(log.contains("one line without"), "{log}");
        assert!(w.take_requests().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn host_request_pending_cap_rejects() {
        // 64 outstanding max; the 65th rejects immediately
        // instead of queueing without bound.
        let dir = temp_dir("host-request-cap");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { action, hc } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "let log = 'idle';\n",
            "action(\"flood\", async () => {\n",
            "  let queued = 0, rejected = '';\n",
            "  for (let i = 0; i < 70; i++) {\n",
            "    hc(\"terminal.list\", {}).then(\n",
            "      () => {}, (e) => { rejected = e.message; });\n",
            "    queued++;\n",
            "  }\n",
            "  await sleep(0);\n",
            "  log = 'tried=' + queued + ' rejected=' + rejected;\n",
            "});\n",
            "export default () => text(log);\n",
        )).unwrap();
        let live = HerdrData {
            live: true,
            source: "hc connected (test)".into(),
            ..Default::default()
        };
        let mut w = ModWatcher::new_with_host_requests(p, live).unwrap();
        assert!(w.click("flood"));
        w.tick_after(Duration::from_millis(60));
        assert_eq!(w.take_requests().len(), 64);
        assert_eq!(w.pending_requests(), 64);
        assert!(
            w.node.text.as_deref().unwrap()
                .contains("too many host requests outstanding"),
            "{:?}", w.node.text
        );
        std::fs::remove_dir_all(&dir).ok();
    }

#[cfg(feature = "quickjs")]
    #[test]
    fn stdlib_modules_are_real_llrt() {
        // buffer/crypto/path/url/zlib come from
        // quickjs-jit-stdlib (same facade/revs as herdr-app),
        // not the old fake stubs: sha256 known-answer, base64,
        // gzip round-trip, node: alias canonicalized. Path
        // separators normalized: LLRT path is Node win32 on
        // Windows (backslashes), POSIX elsewhere (#187).
        let n = parse_mod_source(
            "import { createHash } from \"crypto\";\n\
             import { Buffer } from \"node:buffer\";\n\
             import { join } from \"path\";\n\
             import { gzipSync, gunzipSync } from \"zlib\";\n\
             import { text } from \"ratatui-shell\";\n\
             export default text(\
               createHash('sha256').update('herdr').digest('hex') + ' '\
               + Buffer.from('herdr-rtui', 'utf8').toString('base64') + ' '\
               + gunzipSync(gzipSync('hello cells')).toString() + ' '\
               + join('a', 'b', 'c.js').split('\\\\').join('/') + ' '\
               + typeof URL);",
        )
        .unwrap();
        assert_eq!(
            n.text.as_deref(),
            Some(
                "78193ef266c1e3c2ce4ea2a86d7fc87e8c52799653faaac8536533a1c9300f82 \
                 aGVyZHItcnR1aQ== hello cells a/b/c.js function"
            )
        );
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn desktop_mod_api_plan_approve_act_820() {
        let _guard = crate::desktop::TEST_LOCK.lock().unwrap();
        crate::desktop::set_available(true, "");
        let dir = temp_dir("desktop820");
        let p = dir.join("mod.js");
        std::fs::write(&p, "import { text } from \"ratatui-shell\";\n\
          let out = \"\";\n\
          try { const plan = herdr.desktop.plan([{kind:\"hud\",text:\"x\"}]);\n\
            out = plan.planId + \":\" + plan.hash.length;\n\
            try { herdr.desktop.act(plan.planId, plan.hash); out += \":acted-early\"; }\n\
            catch (e) { out += \":refused\"; }\n\
          } catch (e) { out = \"err:\" + e.message; }\n\
          export default function render() { return text(out); }\n").unwrap();
        let w = ModWatcher::new_with(p, HerdrData::default()).unwrap();
        let mut texts: Vec<String> = w.node.children.iter()
            .filter_map(|n| n.text.clone()).collect();
        if let Some(text) = &w.node.text { texts.push(text.clone()); }
        crate::desktop::set_available(false, "");
        std::fs::remove_dir_all(&dir).ok();
        assert!(texts.iter().any(|t| t.contains(":64:refused")), "{texts:?}");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn changelog_binding_and_named_action() {
        // Import + global forms, current-version marking, and a
        // named action dispatched like a button click / hotkey.
        let dir = temp_dir("changelog");
        let p = dir.join("mod.js");
        std::fs::write(
            &p,
            "import { changelog, action } from \"herdr\";\n\
             import { v_flex, text, button } from \"ratatui-shell\";\n\
             let picked = changelog()[0].version;\n\
             action(\"pick_current\", () => {\n\
               picked = changelog().find(e => e.current).version;\n\
             });\n\
             export default function render() {\n\
               const entries = changelog();\n\
               const cur = entries.find(e => e.current);\n\
               return v_flex([\n\
                 text(entries.map(e => e.version).join(\",\")),\n\
                 text(\"current=\" + cur.version + \" date=\" + cur.date),\n\
                 text(\"global=\" + herdr.changelog().length),\n\
                 text(\"picked=\" + picked),\n\
                 button(\"current\", \"pick_current\"),\n\
               ]);\n\
             }\n",
        )
        .unwrap();
        let mut w = ModWatcher::new_with(p, HerdrData::default()).unwrap();
        let texts = |w: &ModWatcher| -> Vec<String> {
            w.node
                .children
                .iter()
                .filter_map(|n| n.text.clone())
                .collect()
        };
        let before = texts(&w);
        // Unreleased, or the next patch's release-prep section
        // (version lines sync only after it ships), may precede
        // the current release entry.
        let first = before[0].split(',').next().unwrap_or_default();
        let next_patch = {
            let mut parts = crate::changelog::CURRENT_VERSION.split('.');
            let (major, minor, patch) = (
                parts.next().unwrap_or("0"),
                parts.next().unwrap_or("0"),
                parts.next().unwrap_or("0").parse::<u64>().unwrap_or(0),
            );
            format!("{major}.{minor}.{}", patch + 1)
        };
        assert!(
            first == crate::changelog::CURRENT_VERSION
                || first == "Unreleased"
                || first == next_patch,
            "{before:?}"
        );
        // Version switched ahead of release: current entry is
        // Unreleased and the version has no changelog section yet.
        let expected_current =
            if crate::changelog::CHANGELOG_MD
                .contains(&format!("## {}", crate::changelog::CURRENT_VERSION))
            {
                crate::changelog::CURRENT_VERSION
            } else {
                "Unreleased"
            };
        assert!(before[0].contains(expected_current), "{before:?}");
        assert!(
            before[1].starts_with(&format!("current={expected_current} date=")),
            "{before:?}"
        );
        assert_eq!(before[3], format!("picked={first}"));
        // Named action dispatch (button click / mod hotkey path).
        assert!(w.click("pick_current"));
        assert_eq!(texts(&w)[3], format!("picked={expected_current}"));
        // Changelog survives a data refresh (set_data).
        assert!(w.set_data(HerdrData::default()));
        assert!(texts(&w)[0].contains(expected_current));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn workspace_bindings_demo_and_live() {
        // Demo: labelled fixture, no disk access.
        let n = parse_mod_source(
            "import { workdir, files, readFile, gitStatus, gitDiff } from \"herdr\";\n\
             export default text(workdir().path + ' ' + workdir().source + ' '\n\
               + files().map(f => f.path).join(',') + ' '\n\
               + readFile('src/main.rs').text.includes('demo') + ' '\n\
               + gitStatus().branch + ' ' + gitStatus().entries.length + ' '\n\
               + gitDiff('src/main.rs').lines.some(l => l.kind === 'add'));",
        )
        .unwrap();
        assert_eq!(
            n.text.as_deref(),
            Some("demo-workspace demo fixture src,notes,Cargo.toml,README.md true main 3 true")
        );
        // Live: real workdir from HerdrData; guard rejects escape;
        // compat readTextFile resolves text through the same guard.
        let dir = temp_dir("workspace-live");
        std::fs::write(dir.join("hello.txt"), "hello live\n").unwrap();
        let data = HerdrData {
            source: "hc connected (test)".into(),
            live: true,
            selected: Some("t1".into()),
            workdir: Some(dir.to_string_lossy().into_owned()),
            workdir_source: "selected terminal cwd".into(),
            ..Default::default()
        };
        let n = parse_mod_source_with(
            "import { workdir, files, readFile, readTextFile } from \"herdr\";\n\
             let escaped = 'no';\n\
             try { readFile('/etc/passwd'); } catch (e) { escaped = 'blocked'; }\n\
             let viaCompat = 'pending';\n\
             readTextFile('hello.txt').then(t => { viaCompat = t.trim(); });\n\
             export default () => text(workdir().source + ' '\n\
               + files().map(f => f.path).join(',') + ' '\n\
               + readFile('hello.txt').text.trim() + ' ' + escaped + ' ' + viaCompat);",
            &data,
        )
        .unwrap();
        assert_eq!(
            n.text.as_deref(),
            Some("selected terminal cwd hello.txt hello live blocked hello live"),
            "{n:?}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn herdr_cm_config_path_and_handover_error_state() {
        // Host-resolved config path reaches JS verbatim;
        // handoverState("error") drains (red CM×), bogus
        // states drop.
        let dir = temp_dir("cm-config");
        let p = dir.join("mod.js");
        std::fs::write(&p, concat!(
            "import { herdrCmConfig, handoverState } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "handoverState('error');\n",
            "handoverState('bogus');\n",
            "export default () => text(herdrCmConfig());\n",
        )).unwrap();
        let data = HerdrData {
            live: true,
            source: "hc connected (test)".into(),
            herdr_cm_config: "/tmp/cm-home/config.toml".into(),
            ..Default::default()
        };
        let mut w = ModWatcher::new_with(p, data).unwrap();
        assert_eq!(
            w.node.text.as_deref(),
            Some("/tmp/cm-home/config.toml")
        );
        assert_eq!(w.take_effects(), vec![
            crate::HostEffect::HandoverState("error".into()),
        ]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn home_returns_host_supplied_user_home() {
        // Upstream home(): real user home, also in demo data
        // (pure info, never the old "" stub).
        let data = HerdrData {
            live: false,
            source: "demo data (test)".into(),
            home: "/home/example".into(),
            ..Default::default()
        };
        let n = parse_mod_source_with(
            "import { home } from \"herdr\";\n\
             import { text } from \"ratatui-shell\";\n\
             export default () => text(home());",
            &data,
        )
        .unwrap();
        assert_eq!(n.text.as_deref(), Some("/home/example"));
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn username_returns_host_supplied_account_name() {
        // rtui extension username() (refs #766): host-supplied
        // bare account name, also in demo data (pure info);
        // unsupplied/unknown stays honest "".
        let data = HerdrData {
            live: false,
            source: "demo data (test)".into(),
            username: "alice".into(),
            ..Default::default()
        };
        let n = parse_mod_source_with(
            "import { username } from \"herdr\";\n\
             import { text } from \"ratatui-shell\";\n\
             export default () => text(username());",
            &data,
        )
        .unwrap();
        assert_eq!(n.text.as_deref(), Some("alice"));
        let n = parse_mod_source_with(
            "import { username } from \"herdr\";\n\
             import { text } from \"ratatui-shell\";\n\
             export default () => text('[' + username() + ']');",
            &HerdrData::default(),
        )
        .unwrap();
        assert_eq!(n.text.as_deref(), Some("[]"));
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn exe_dir_returns_host_supplied_binary_dir() {
        // rtui extension exeDir() (refs #796): host-supplied
        // binary directory, also in demo data (pure info);
        // unsupplied stays honest "".
        let data = HerdrData {
            live: false,
            source: "demo data (test)".into(),
            exe_dir: "/opt/rtui".into(),
            ..Default::default()
        };
        let n = parse_mod_source_with(
            "import { exeDir } from \"herdr\";\n\
             import { text } from \"ratatui-shell\";\n\
             export default () => text(exeDir());",
            &data,
        )
        .unwrap();
        assert_eq!(n.text.as_deref(), Some("/opt/rtui"));
        let n = parse_mod_source_with(
            "import { exeDir } from \"herdr\";\n\
             import { text } from \"ratatui-shell\";\n\
             export default () => text('[' + exeDir() + ']');",
            &HerdrData::default(),
        )
        .unwrap();
        assert_eq!(n.text.as_deref(), Some("[]"));
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn imports_herdr_and_ratatui_shell() {
        use crate::HerdrEntry;
        let data = HerdrData {
            source: "demo data (test)".into(),
            live: false,
            terminals: vec![HerdrEntry::new("t1 claude", "working (demo)")],
            machines: vec![HerdrEntry::new("this machine", "demo")],
            ..Default::default()
        };
        let n = parse_mod_source_with(
            "import { terminals, machines, source, live } from \"herdr\";\n\
             import { v_flex, text, table, list, button } from \"ratatui-shell\";\n\
             export default v_flex([\n\
               text(live() ? 'live' : source()),\n\
               table([['terminal','detail'], ...terminals().map(t => [t.label, t.detail])]),\n\
               list(machines().map(m => m.label)),\n\
               button('Refresh', 'refresh'),\n\
             ]);",
            &data,
        )
        .unwrap();
        assert_eq!(n.children[0].text.as_deref(), Some("demo data (test)"));
        assert_eq!(n.children[1].rows[1], vec!["t1 claude", "working (demo)"]);
        assert_eq!(n.children[2].items, vec!["this machine"]);
        assert_eq!(n.children[3].on_click.as_deref(), Some("refresh"));

        // Default exports of both virtual modules work too.
        let n = parse_mod_source_with(
            "import herdr from \"herdr\";\n\
             import shell from \"ratatui-shell\";\n\
             export default shell.text(herdr.terminals()[0].label);",
            &data,
        )
        .unwrap();
        assert_eq!(n.text.as_deref(), Some("t1 claude"));
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn imports_gpui_aliases() {
        for alias in ["gpui-kit", "gpui-base"] {
            let n = parse_mod_source(&format!(
                "import {{ v_flex, text }} from \"{alias}\";\n\
                 export default v_flex([text('via {alias}')]);"
            ))
            .unwrap();
            assert_eq!(n.children[0].text.as_deref(), Some(format!("via {alias}").as_str()));
        }
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn relative_imports_and_watcher_tracks_helpers() {
        let dir = temp_dir("imports");
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(
            dir.join("shared.js"),
            "export const label = 'shared v1';\n\
             import { terminals } from \"herdr\";\n\
             export const first = () => terminals()[0]?.label ?? 'none';\n",
        )
        .unwrap();
        std::fs::write(
            sub.join("helper.js"),
            "import { text } from \"ratatui-shell\";\n\
             export const greeting = (s) => text('hello ' + s);\n",
        )
        .unwrap();
        let p = sub.join("mod.js");
        std::fs::write(
            &p,
            "import { v_flex } from \"ratatui-shell\";\n\
             import { greeting } from \"./helper.js\";\n\
             import { label, first } from \"../shared.js\";\n\
             export default v_flex([greeting(label), greeting(first())]);",
        )
        .unwrap();
        let data = HerdrData {
            terminals: vec![crate::HerdrEntry::new("t7", "working")],
            ..Default::default()
        };
        let mut w = ModWatcher::new_with(p.clone(), data).unwrap();
        assert_eq!(w.node.children[0].text.as_deref(), Some("hello shared v1"));
        // Helpers can import "herdr" themselves.
        assert_eq!(w.node.children[1].text.as_deref(), Some("hello t7"));
        // Mod + both helpers are watched.
        assert_eq!(w.watched_files().len(), 3);
        assert!(!w.poll());

        // Editing only the helper hot-reloads the mod.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(
            dir.join("shared.js"),
            "export const label = 'shared v2';\n\
             import { terminals } from \"herdr\";\n\
             export const first = () => terminals()[0]?.label ?? 'none';\n",
        )
        .unwrap();
        assert!(w.poll(), "helper edit should reload: {:?}", w.last_error);
        assert_eq!(w.node.children[0].text.as_deref(), Some("hello shared v2"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn import_errors_are_clear() {
        // Unknown bare module.
        let e = parse_mod_source(
            "import { x } from \"nope\"; export default text('hi');",
        )
        .unwrap_err();
        assert!(e.contains("nope"), "error should name module: {e}");

        // Missing relative file.
        let dir = temp_dir("missing");
        let p = dir.join("mod.js");
        std::fs::write(
            &p,
            "import { x } from \"./missing.js\"; export default text('hi');",
        )
        .unwrap();
        let e = load_mod(&p).unwrap_err();
        assert!(e.contains("missing.js"), "error should name file: {e}");

        // Syntax error in an import-using mod is not masked by the
        // JSON-tree fallback.
        let e = parse_mod_source(
            "import { text } from \"ratatui-shell\"; export default text(;",
        )
        .unwrap_err();
        assert!(e.contains("JS error"), "syntax error expected: {e}");

        // Importing a name the virtual module does not export.
        let e = parse_mod_source(
            "import { nopeExport } from \"herdr\"; export default text('hi');",
        )
        .unwrap_err();
        assert!(e.contains("nopeExport"), "error should name export: {e}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn watcher_keeps_last_good_on_import_error() {
        let dir = temp_dir("lastgood");
        std::fs::write(dir.join("helper.js"), "export const label = 'ok';").unwrap();
        let p = dir.join("mod.js");
        std::fs::write(
            &p,
            "import { text } from \"ratatui-shell\";\n\
             import { label } from \"./helper.js\";\n\
             export default text(label);",
        )
        .unwrap();
        let mut w = ModWatcher::new(p).unwrap();
        assert_eq!(w.node.text.as_deref(), Some("ok"));
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(dir.join("helper.js"), "export const label = ;").unwrap();
        assert!(!w.poll());
        assert_eq!(w.node.text.as_deref(), Some("ok"), "last good tree kept");
        assert!(w.last_error.is_some());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn watcher_set_data_reevaluates_mod() {
        use crate::HerdrEntry;
        let dir = temp_dir("data");
        let p = dir.join("mod.js");
        // Import style: set_data must not serve stale module state.
        std::fs::write(
            &p,
            "import { terminals } from \"herdr\";\n\
             import { list } from \"ratatui-shell\";\n\
             export default list(terminals().map(t => t.label));",
        )
        .unwrap();
        let mut w = ModWatcher::new_with(p, HerdrData::default()).unwrap();
        assert!(w.node.items.is_empty());
        let data = HerdrData {
            terminals: vec![HerdrEntry::new("t9", "working")],
            ..Default::default()
        };
        assert!(w.set_data(data));
        assert_eq!(w.node.items, vec!["t9"]);
        assert_eq!(w.data().terminals.len(), 1);
        // And back to empty: no caching of the previous snapshot.
        assert!(w.set_data(HerdrData::default()));
        assert!(w.node.items.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn pty_pane_builder_embeds_host_output() {
        let mut entry = crate::HerdrEntry::new("t1 claude", "working (demo)");
        entry.address = "t1".into();
        entry.output = vec!["$ echo hi".into(), "hi".into()];
        let data = HerdrData {
            terminals: vec![entry],
            selected: Some("t1".into()),
            focused: true,
            ..Default::default()
        };
        // Import style, no argument: selected terminal, focused.
        let n = parse_mod_source_with(
            "import { pty_pane } from \"ratatui-shell\";\n\
             import { selected, focused } from \"herdr\";\n\
             export default pty_pane({weight: 3});",
            &data,
        )
        .unwrap();
        assert_eq!(n.kind, "pty_pane");
        assert_eq!(n.terminal.as_deref(), Some("t1"));
        assert_eq!(n.lines, vec!["$ echo hi", "hi"]);
        assert!(n.focused);
        assert_eq!(n.weight, 3);
        // gpui alias + explicit terminal + scroll, global style.
        let n = parse_mod_source_with(
            "import { pty_pane } from \"gpui-kit\";\n\
             export default pty_pane(\"t1\", {scroll: 1});",
            &data,
        )
        .unwrap();
        assert_eq!(n.scroll, 1);
        assert_eq!(n.lines.len(), 2);
        // Unknown terminal: empty pane, no crash.
        let n = parse_mod_source_with(
            "export default pty_pane(\"t99\");",
            &data,
        )
        .unwrap();
        assert_eq!(n.terminal.as_deref(), Some("t99"));
        assert!(n.lines.is_empty());
        assert!(!n.focused);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_mod_source("no object here").is_err());
        assert!(parse_mod_source("{not json}").is_err());
    }

    #[cfg(not(feature = "quickjs"))]
    #[test]
    fn imports_report_missing_quickjs() {
        let e = parse_mod_source(
            "import { text } from \"ratatui-shell\"; export default text('hi');",
        )
        .unwrap_err();
        assert!(e.contains("quickjs"), "{e}");
    }

    #[test]
    fn watcher_reloads_on_change_and_keeps_last_good() {
        let dir = temp_dir("watch");
        let p = dir.join("mod.js");
        std::fs::write(&p, r#"export default {"type":"text","text":"one"}"#).unwrap();
        let mut w = ModWatcher::new(p.clone()).unwrap();
        assert!(!w.poll());
        // Ensure a distinct mtime even on coarse filesystems.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&p, r#"export default {"type":"text","text":"two"}"#).unwrap();
        assert!(w.poll());
        assert_eq!(w.node.text.as_deref(), Some("two"));
        assert_eq!(w.reloads, 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    fn async_watcher(tag: &str, src: &str) -> (PathBuf, ModWatcher) {
        let dir = temp_dir(tag);
        let p = dir.join("mod.js");
        std::fs::write(&p, src).unwrap();
        let w = ModWatcher::new(p).unwrap();
        (dir, w)
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn interval_timer_rerenders_render_function() {
        let (dir, mut w) = async_watcher(
            "async-interval",
            "import { text } from \"ratatui-shell\";\n\
             let ticks = 0;\n\
             setInterval(() => { ticks++; }, 100);\n\
             export default function render() { return text('ticks: ' + ticks); }",
        );
        assert_eq!(w.kind(), ModKind::Render);
        assert_eq!(w.node.text.as_deref(), Some("ticks: 0"));
        assert_eq!(w.timer_count(), 1);
        // Real elapsed counts too (refs #564), so this is
        // at most the 100 ms interval, never exactly it
        // on a loaded box.
        let next = w.next_timer_in().unwrap();
        assert!(next <= Duration::from_millis(100) && !next.is_zero());
        assert!(!w.tick_after(Duration::from_millis(99)));
        assert_eq!(w.node.text.as_deref(), Some("ticks: 0"));
        assert!(w.tick_after(Duration::from_millis(1)));
        assert_eq!(w.node.text.as_deref(), Some("ticks: 1"));
        // Missed beats are skipped, not burst-fired.
        assert!(w.tick_after(Duration::from_millis(1000)));
        assert_eq!(w.node.text.as_deref(), Some("ticks: 2"));
        assert!(w.last_error.is_none(), "{:?}", w.last_error);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn next_timer_in_counts_real_elapsed_564() {
        // Idle hosts skip ticks (refs #564); the reported
        // time-to-timer must still shrink in real time, or a
        // clock mod would never become due.
        let (dir, w) = async_watcher(
            "async-timer-real-elapsed",
            "setInterval(() => {}, 60000);\n\
             export default () => text('x');",
        );
        let first = w.next_timer_in().unwrap();
        assert!(first <= Duration::from_millis(60000));
        std::thread::sleep(Duration::from_millis(30));
        let later = w.next_timer_in().unwrap();
        assert!(later < first, "{later:?} !< {first:?}");
        assert!(!w.timer_due());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn poll_mtime_reloads_without_ticking_timers_564() {
        // The mtime cadence check must not enter JS: a due
        // timer stays unfired until the host ticks (refs #564).
        let (dir, mut w) = async_watcher(
            "async-poll-mtime",
            "let ticks = 0;\n\
             setInterval(() => { ticks++; }, 100);\n\
             export default () => text('ticks: ' + ticks);",
        );
        assert!(!w.poll_mtime(), "unchanged file, no reload");
        assert_eq!(w.node.text.as_deref(), Some("ticks: 0"));
        std::thread::sleep(Duration::from_millis(1100));
        std::fs::write(
            dir.join("mod.js"),
            "export default () => text('reloaded');",
        )
        .unwrap();
        assert!(w.poll_mtime(), "changed file reloads");
        assert_eq!(w.node.text.as_deref(), Some("reloaded"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn timeout_once_clear_and_args() {
        let (dir, mut w) = async_watcher(
            "async-clear",
            "let n = 0, msg = 'waiting';\n\
             const id = setInterval(() => { n++; }, 100);\n\
             setTimeout((m) => { msg = m; clearInterval(id); }, 250, 'done');\n\
             const cancelled = setTimeout(() => { msg = 'should not happen'; }, 300);\n\
             clearTimeout(cancelled);\n\
             export default () => text(msg + ' n=' + n);",
        );
        assert_eq!(w.node.text.as_deref(), Some("waiting n=0"));
        assert!(w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("waiting n=1"));
        assert!(w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("waiting n=2"));
        // t=300: timeout (due 250) fires first and clears the
        // interval before its t=300 beat.
        assert!(w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("done n=2"));
        assert_eq!(w.timer_count(), 0);
        assert!(!w.tick_after(Duration::from_millis(1000)));
        assert_eq!(w.node.text.as_deref(), Some("done n=2"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn timer_error_keeps_last_good_and_cancels_interval() {
        let (dir, mut w) = async_watcher(
            "async-timer-error",
            "let n = 0;\n\
             setInterval(() => { n++; if (n === 2) throw new Error('boom'); }, 100);\n\
             export default () => text('n=' + n);",
        );
        assert!(w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("n=1"));
        assert!(!w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("n=1"), "last good tree kept");
        assert!(
            w.last_error.as_deref().unwrap_or("").contains("boom"),
            "{:?}",
            w.last_error
        );
        assert_eq!(w.timer_count(), 0, "throwing interval cancelled");
        assert!(!w.tick_after(Duration::from_millis(1000)));
        assert_eq!(w.node.text.as_deref(), Some("n=1"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn render_error_keeps_last_good() {
        let (dir, mut w) = async_watcher(
            "async-render-error",
            "let bad = false;\n\
             setTimeout(() => { bad = true; }, 100);\n\
             export function render() {\n\
               if (bad) throw new Error('render boom');\n\
               return text('ok');\n\
             }",
        );
        assert_eq!(w.kind(), ModKind::Render);
        assert_eq!(w.node.text.as_deref(), Some("ok"));
        assert!(!w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("ok"));
        assert!(
            w.last_error.as_deref().unwrap_or("").contains("render boom"),
            "{:?}",
            w.last_error
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn top_level_await_sleep_and_async_render() {
        // Top-level await on a timer: placeholder first, tree on tick.
        let (dir, mut w) = async_watcher(
            "async-tla",
            "import { sleep, text } from \"ratatui-shell\";\n\
             await sleep(100);\n\
             export default text('awake');",
        );
        assert_eq!(w.kind(), ModKind::Pending);
        assert_eq!(w.node.text.as_deref(), Some("mod loading…"));
        assert!(w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("awake"));
        assert_eq!(w.kind(), ModKind::Static);
        std::fs::remove_dir_all(&dir).ok();

        // Async render function.
        let (dir, mut w) = async_watcher(
            "async-render",
            "export default async function render() {\n\
               await sleep(50);\n\
               return text('async render');\n\
             }",
        );
        assert_eq!(w.node.text.as_deref(), Some("mod loading…"));
        assert!(w.tick_after(Duration::from_millis(50)));
        assert_eq!(w.node.text.as_deref(), Some("async render"));
        assert_eq!(w.kind(), ModKind::Render);
        std::fs::remove_dir_all(&dir).ok();

        // One-shot parse never waits: placeholder, promptly.
        let n = parse_mod_source(
            "await sleep(60000); export default text('never in check');",
        )
        .unwrap();
        assert_eq!(n.text.as_deref(), Some("mod loading…"));
        // Await that can never settle (no timers) is an error.
        let e = parse_mod_source(
            "await new Promise(() => {}); export default text('x');",
        )
        .unwrap_err();
        assert!(e.contains("never settles"), "{e}");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn promise_jobs_pumped_on_tick() {
        let (dir, mut w) = async_watcher(
            "async-jobs",
            "let n = 0;\n\
             setTimeout(() => { Promise.resolve().then(() => { n = 42; }); }, 100);\n\
             export default () => text('n=' + n);",
        );
        assert!(w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("n=42"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn set_data_preserves_render_mod_state_and_timers() {
        let dir = temp_dir("async-set-data");
        let p = dir.join("mod.js");
        std::fs::write(
            &p,
            "import { terminals } from \"herdr\";\n\
             import { text } from \"ratatui-shell\";\n\
             let ticks = 0;\n\
             setInterval(() => { ticks++; }, 100);\n\
             export default function render() {\n\
               const first = terminals()[0]?.label ?? 'none';\n\
               return text('ticks=' + ticks + ' first=' + first);\n\
             }",
        )
        .unwrap();
        let mut w = ModWatcher::new(p).unwrap();
        assert_eq!(w.node.text.as_deref(), Some("ticks=0 first=none"));
        assert!(w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("ticks=1 first=none"));
        // Refresh: new snapshot, state + timer survive (no reload).
        let data = HerdrData {
            terminals: vec![crate::HerdrEntry::new("t9", "working")],
            ..Default::default()
        };
        assert!(w.set_data(data));
        assert_eq!(w.node.text.as_deref(), Some("ticks=1 first=t9"));
        assert_eq!(w.reloads, 0);
        assert_eq!(w.timer_count(), 1);
        assert!(w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("ticks=2 first=t9"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn mod_hotkeys_export_and_registration() {
        let dir = std::env::temp_dir().join(format!("rtui-hotkeys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mod.js");
        std::fs::write(
            &path,
            "import { hotkey } from \"herdr\";\n\
             export const hotkeys = { \"prefix+q\": \"quit\" };\n\
             hotkey(\"prefix+n\", \"select_next\");\n\
             export default function render() { return text(\"hi\"); }",
        )
        .unwrap();
        let watcher = ModWatcher::new(path).unwrap();
        assert!(watcher.hotkeys.contains(&("prefix+q".into(), "quit".into())), "{:?}", watcher.hotkeys);
        assert!(watcher.hotkeys.contains(&("prefix+n".into(), "select_next".into())));
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn timer_bounds_enforced() {
        // Interval clamped to >= 50 ms.
        let (dir, mut w) = async_watcher(
            "async-clamp",
            "let n = 0;\n\
             setInterval(() => { n++; }, 1);\n\
             export default () => text('n=' + n);",
        );
        assert!(!w.tick_after(Duration::from_millis(49)));
        assert!(w.tick_after(Duration::from_millis(1)));
        assert_eq!(w.node.text.as_deref(), Some("n=1"));
        std::fs::remove_dir_all(&dir).ok();

        // At most 64 live timers.
        let e = parse_mod_source(
            "for (let i = 0; i < 65; i++) setTimeout(() => {}, 1000);\n\
             export default () => text('x');",
        )
        .unwrap_err();
        assert!(e.contains("too many timers"), "{e}");

        // Non-function callback is a clear error.
        let e = parse_mod_source(
            "setTimeout('nope', 10); export default () => text('x');",
        )
        .unwrap_err();
        assert!(e.contains("callback"), "{e}");
    }


    #[cfg(feature = "quickjs")]
    #[test]
    fn hostile_mod_memory_bomb_is_capped() {
        // Multi-GB allocation attempt inside the time budget
        // must hit the QuickJS heap cap (#82), not host OOM.
        let err = parse_mod_source(
            "const a = []; while (true) { a.push(new ArrayBuffer(1024*1024)); }\n\
             export default text('never');",
        )
        .unwrap_err();
        assert!(
            err.to_lowercase().contains("out of memory") || err.contains("JS error"),
            "{err}"
        );
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn hostile_mod_recursion_is_capped() {
        let err = parse_mod_source(
            "function f() { return f() + 1; } f(); export default text('never');",
        )
        .unwrap_err();
        assert!(err.contains("JS error"), "{err}");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn hostile_mod_deep_and_wide_trees_rejected() {
        // Deep tree: built iteratively in JS, rejected at
        // extract validation (depth cap), host stays alive.
        let err = parse_mod_source(
            "let n = text('leaf'); for (let i = 0; i < 500; i++) n = div([n]);\
             export default n;",
        )
        .unwrap_err();
        // Rejected either by JS stack cap during extract
        // stringify or by host depth validation — never a crash.
        assert!(
            err.contains("deeper")
                || err.to_lowercase().contains("stack")
                || err.to_lowercase().contains("interrupted"),
            "{err}"
        );
        // Wide tree over node cap.
        let err = parse_mod_source(
            "export default v_flex(Array.from({length: 20000}, () => text('x')));",
        )
        .unwrap_err();
        assert!(
            err.contains("nodes")
                || err.contains("bytes")
                || err.to_lowercase().contains("interrupted"),
            "{err}"
        );
        // Giant string over per-string cap.
        let err = parse_mod_source(
            "export default text('x'.repeat(200000));",
        )
        .unwrap_err();
        assert!(
            err.contains("string") || err.to_lowercase().contains("interrupted"),
            "{err}"
        );
    }

    #[test]
    fn hostile_oversize_source_rejected() {
        let src = format!("//{}\nexport default text('x');", "x".repeat(MAX_MOD_SOURCE));
        let err = parse_mod_source(&src).unwrap_err();
        assert!(err.contains("source over"), "{err}");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn hostile_import_budget_rejected() {
        let dir = temp_dir("import-budget");
        // One import over the per-file source cap.
        std::fs::write(
            dir.join("big.js"),
            format!("//{}\nexport const x = 1;", "x".repeat(MAX_MOD_SOURCE)),
        )
        .unwrap();
        std::fs::write(
            dir.join("mod.js"),
            "import { x } from './big.js'; export default text(String(x));",
        )
        .unwrap();
        let err = load_mod(&dir.join("mod.js")).unwrap_err();
        assert!(err.contains("import budget"), "{err}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn deep_tree_count_validate_drop_iterative() {
        // Programmatically built 100k-deep tree: count,
        // validate and drop must not recurse (#82).
        let mut n = crate::text("leaf");
        for _ in 0..100_000 {
            n = crate::div(vec![n]);
        }
        assert_eq!(n.count(), 100_001);
        assert!(n.validate().unwrap_err().contains("deeper"));
        drop(n); // iterative Drop: no stack overflow
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn runaway_timer_callback_is_interrupted() {
        let (dir, mut w) = async_watcher(
            "async-runaway",
            "setTimeout(() => { while (true) {} }, 100);\n\
             export default () => text('alive');",
        );
        assert_eq!(w.node.text.as_deref(), Some("alive"));
        // Interrupt budget bounds this tick; last good tree kept.
        assert!(!w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("alive"));
        assert!(w.last_error.is_some(), "interrupt should surface");
        // Poisoned session: further ticks do not re-enter JS.
        assert!(!w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("alive"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Watcher over a mod importing the real herdr-cm core.js
    /// (copied into the temp mod dir), for script-runner tests.
    #[cfg(feature = "quickjs")]
    fn herdr_cm_watcher(tag: &str, src: &str) -> (PathBuf, ModWatcher) {
        let dir = temp_dir(tag);
        // Copy the real herdr-cm lib + vendored subsets
        // (pi-codemode + pi-ai) so script-runner tests
        // exercise the shipped files, not a fixture copy.
        fn copy_tree(src: &Path, dst: &Path) {
            std::fs::create_dir_all(dst).unwrap();
            for entry in std::fs::read_dir(src).unwrap() {
                let entry = entry.unwrap();
                let to = dst.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy_tree(&entry.path(), &to);
                } else {
                    std::fs::copy(entry.path(), &to).unwrap();
                }
            }
        }
        let cm = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../mods/herdr-cm");
        copy_tree(&cm.join("lib"), &dir.join("lib"));
        copy_tree(&cm.join("vendor"), &dir.join("vendor"));
        let p = dir.join("mod.js");
        std::fs::write(&p, src).unwrap();
        let w = ModWatcher::new(p).unwrap();
        (dir, w)
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn script_runaway_sync_loop_is_script_error_not_poison() {
        // #216: a mod-evaluated script (Function) with a
        // runaway synchronous loop times out as a script
        // error; the mod session stays alive and renders the
        // error, then renders again on the next tick. Contrast
        // runaway_timer_callback_is_interrupted (no script
        // scope: poisoned).
        let (dir, mut w) = herdr_cm_watcher(
            "cm-runaway",
            "import { runScript } from './lib/core.js';\n\
             let state = 'idle';\n\
             const platform = { listTerminals: async () => [],\
               notify: async () => ({}) };\n\
             setTimeout(() => {\
               runScript('while (true) {}', platform, { cancelled: false })\
                 .then((r) => { state = (r.ok ? 'ok' : 'error') + ': ' + r.text; });\
             }, 100);\n\
             setTimeout(() => { state = 'alive again'; }, 200);\n\
             export default () => text(state);",
        );
        assert_eq!(w.node.text.as_deref(), Some("idle"));
        // Segment interrupt (250 ms budget) -> script error
        // rendered in the same tick via the recovery budget.
        assert!(
            w.tick_after(Duration::from_millis(100)),
            "node={:?} last_error={:?}",
            w.node.text, w.last_error
        );
        let shown = w.node.text.clone().unwrap_or_default();
        assert!(shown.contains("error"), "{shown}");
        assert!(shown.contains("script timed out"), "{shown}");
        assert!(w.last_error.is_none(), "{:?}", w.last_error);
        // Session alive: the next timer renders normally.
        assert!(w.tick_after(Duration::from_millis(100)));
        assert_eq!(w.node.text.as_deref(), Some("alive again"));
        assert!(w.last_error.is_none(), "{:?}", w.last_error);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn script_runaway_after_await_is_script_error_not_poison() {
        // #216: the interrupt bypasses async try/catch, so a
        // runaway segment after an await is settled by the
        // host timeout hook under the recovery budget; the
        // mod renders the script error and stays alive.
        let (dir, mut w) = herdr_cm_watcher(
            "cm-runaway-await",
            "import { runScript } from './lib/core.js';\n\
             let state = 'idle';\n\
             const platform = { listTerminals: async () => [],\
               notify: async () => ({}) };\n\
             setTimeout(() => {\
               runScript('await sleep(0); while (true) {}', platform,\
                 { cancelled: false })\
                 .then((r) => { state = (r.ok ? 'ok' : 'error') + ': ' + r.text; });\
             }, 100);\n\
             setTimeout(() => { state = 'alive again'; }, 300);\n\
             export default () => text(state);",
        );
        // t=100: script starts and suspends in sleep(0).
        w.tick_after(Duration::from_millis(100));
        assert_eq!(w.node.text.as_deref(), Some("idle"));
        // t=101: sleep resolves, segment loops, interrupt
        // settles the run as a script error in the same tick.
        assert!(
            w.tick_after(Duration::from_millis(1)),
            "node={:?} last_error={:?}",
            w.node.text, w.last_error
        );
        let shown = w.node.text.clone().unwrap_or_default();
        assert!(shown.contains("script timed out"), "{shown}");
        assert!(w.last_error.is_none(), "{:?}", w.last_error);
        // Session alive on later ticks.
        assert!(w.tick_after(Duration::from_millis(200)));
        assert_eq!(w.node.text.as_deref(), Some("alive again"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn script_await_loop_hits_total_budget() {
        // #216: `await sleep(0)` forever never trips the
        // per-segment interrupt; the total wall-clock budget
        // in runScript, checked between awaits, ends it as a
        // script error and the session stays alive.
        let (dir, mut w) = herdr_cm_watcher(
            "cm-await-loop",
            "import { runScript } from './lib/core.js';\n\
             let state = 'idle';\n\
             const platform = { listTerminals: async () => [],\
               notify: async () => ({}) };\n\
             setTimeout(() => {\
               runScript('while (true) { await sleep(0); }', platform,\
                 { cancelled: false }, { budgetMs: 1 })\
                 .then((r) => { state = (r.ok ? 'ok' : 'error') + ': ' + r.text; });\
             }, 100);\n\
             setTimeout(() => { state = 'alive again'; }, 10000);\n\
             export default () => text(state);",
        );
        w.tick_after(Duration::from_millis(100));
        // The 1 ms budget may already fire inside this tick
        // (vendored execution deadline + between-await
        // checks); either way it must land within a few.
        let mut shown = w.node.text.clone().unwrap_or_default();
        for _ in 0..500 {
            w.tick_after(Duration::from_millis(1));
            shown = w.node.text.clone().unwrap_or_default();
            if shown.contains("script budget exceeded") {
                break;
            }
        }
        assert!(shown.contains("error"), "{shown}");
        assert!(shown.contains("script budget exceeded"), "{shown}");
        // Session alive after the budget error.
        assert!(w.tick_after(Duration::from_millis(10000)));
        assert_eq!(w.node.text.as_deref(), Some("alive again"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn script_cancel_between_awaits() {
        // #216: cooperative cancel token set while the script
        // is suspended at an await; the next check (after
        // sleep, before the tool call) ends the script as
        // cancelled and the tool is never called.
        let (dir, mut w) = herdr_cm_watcher(
            "cm-cancel",
            "import { runScript } from './lib/core.js';\n\
             let state = 'idle', listed = false;\n\
             const job = { cancelled: false };\n\
             const platform = {\
               listTerminals: async () => { listed = true; return []; },\
               notify: async () => ({}) };\n\
             setTimeout(() => {\
               runScript('await sleep(100); await tools.herdr.list(); return 1;',\
                 platform, job)\
                 .then((r) => { state = (r.ok ? 'ok' : 'error') + ': ' + r.text\
                   + ' listed=' + listed; });\
             }, 100);\n\
             setTimeout(() => { job.cancelled = true; }, 150);\n\
             export default () => text(state);",
        );
        // t=100: script starts, suspends in sleep(100).
        w.tick_after(Duration::from_millis(100));
        // t=150: Cancel sets the token while suspended.
        w.tick_after(Duration::from_millis(50));
        // t=200: sleep resolves, cancel check fires.
        assert!(w.tick_after(Duration::from_millis(50)));
        let shown = w.node.text.clone().unwrap_or_default();
        assert!(shown.contains("cancelled"), "{shown}");
        assert!(shown.contains("listed=false"), "{shown}");
        assert!(w.last_error.is_none(), "{:?}", w.last_error);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn script_vendored_codemode_fanout_and_second_run() {
        // Vendored pi-codemode runner: tools.herdr.* namespace
        // fan-out (spawn+wait in parallel), prelude
        // text/store/load, structured result; then a second
        // run in the same realm (prelude globals must not
        // poison the mod realm or block redefinition).
        let (dir, mut w) = herdr_cm_watcher(
            "cm-vendor-fanout",
            "import { runScript } from './lib/core.js';\n\
             let state = 'idle';\n\
             const platform = {\n\
               listTerminals: async () => [],\n\
               notify: async () => ({}),\n\
               spawn: async (o) => ({ terminal: 't-' + o.argv[1] }),\n\
               wait: async (o) => ({ exit_code: 0, terminal: o.terminal }),\n\
               inspect: async (o) => ({ terminal: o.terminal, status: 'done' }) };\n\
             const src = \"const ws = await Promise.all(['a','b'].map(async (n) => {\" +\n\
               \"const s = await tools.herdr.spawn({argv: ['sh', n]});\" +\n\
               \"const w = await tools.herdr.wait({terminal: s.terminal});\" +\n\
               \"return {n, code: w.exit_code};}));\" +\n\
               \"text('fanned'); store('k', ws.length);\" +\n\
               \"return {ws, k: load('k'), all: ALL_TOOLS.length};\";\n\
             setTimeout(() => {\n\
               runScript(src, platform, { cancelled: false })\n\
                 .then((r) => { state = (r.ok ? 'ok' : 'error') + ' ' +\n\
                   JSON.stringify(r.output) + ' ' + r.text.replace(/\\s+/g, '');\n\
                   return runScript('return 2;', platform, { cancelled: false }); })\n\
                 .then((r2) => { state += ' second=' + r2.text; });\n\
             }, 100);\n\
             export default () => text(state);",
        );
        assert_eq!(w.node.text.as_deref(), Some("idle"));
        for _ in 0..50 {
            w.tick_after(Duration::from_millis(10));
            let shown = w.node.text.clone().unwrap_or_default();
            if shown.contains("second=2") {
                assert!(shown.contains("ok"), "{shown}");
                assert!(shown.contains("fanned"), "{shown}");
                assert!(shown.contains("\"k\":2"), "{shown}");
                assert!(shown.contains("\"all\":14"), "{shown}");
                assert!(w.last_error.is_none(), "{:?}", w.last_error);
                std::fs::remove_dir_all(&dir).ok();
                return;
            }
        }
        panic!("fanout never settled: node={:?} last_error={:?}",
            w.node.text, w.last_error);
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn script_vendored_pi_ai_llm_fetch_and_cost_enrichment() {
        // Vendored pi-ai in the real QuickJS realm: first LLM
        // use lazy-loads lib/pi-ai.js + the vendor tree
        // (dynamic import), tools.llm.ask with a named model
        // rides the mock host fetch (no key, no authorization
        // header), then a host llmComplete result with null
        // costUsd is priced from the vendored catalog.
        let (dir, mut w) = herdr_cm_watcher(
            "cm-vendor-pi-ai",
            "import { runScript } from './lib/core.js';\n\
             let state = 'idle';\n\
             let seenAuth = 'unset';\n\
             const sse = 'data: ' + JSON.stringify({ id: 'c1',\n\
               model: 'gpt-4.1', choices: [{ index: 0,\n\
                 delta: { content: 'via pi-ai' },\n\
                 finish_reason: 'stop' }],\n\
               usage: { prompt_tokens: 3,\n\
                 completion_tokens: 2, total_tokens: 5 } })\n\
               + '\\n\\ndata: [DONE]\\n\\n';\n\
             const platform = {\n\
               listTerminals: async () => [],\n\
               notify: async () => ({}),\n\
               llmFetch: async (url, init) => {\n\
                 seenAuth = String(init.headers.authorization);\n\
                 return { status: 200, headers: {}, body: sse };\n\
               },\n\
               llmComplete: async () => ({ text: 'host',\n\
                 provider: 'anthropic',\n\
                 model: 'anthropic/claude-opus-4-8',\n\
                 usage: { inputTokens: 1000000,\n\
                   outputTokens: 0, totalTokens: 1000000 },\n\
                 costUsd: null, finishReason: 'stop' }) };\n\
             setTimeout(() => {\n\
               runScript(\"return await tools.llm.ask({prompt: 'hi', model: 'openai/gpt-4.1'});\",\n\
                 platform, { cancelled: false })\n\
                 .then((r) => { state = (r.ok ? 'ok' : 'error')\n\
                   + ' ' + r.text.replace(/\\s+/g, '')\n\
                   + ' auth=' + seenAuth;\n\
                   return runScript(\"return await tools.llm.ask('hi');\",\n\
                     platform, { cancelled: false }); })\n\
                 .then((r2) => { state += ' host=' + r2.text.replace(/\\s+/g, ''); });\n\
             }, 100);\n\
             export default () => text(state);",
        );
        assert_eq!(w.node.text.as_deref(), Some("idle"));
        for _ in 0..200 {
            w.tick_after(Duration::from_millis(10));
            let shown = w.node.text.clone().unwrap_or_default();
            if shown.contains("host=") {
                assert!(shown.contains("viapi-ai"), "{shown}");
                assert!(shown.contains("auth=undefined"), "{shown}");
                assert!(!shown.contains("\"costUsd\":null"), "{shown}");
                assert!(w.last_error.is_none(), "{:?}", w.last_error);
                std::fs::remove_dir_all(&dir).ok();
                return;
            }
        }
        panic!("pi-ai run never settled: node={:?} last_error={:?}",
            w.node.text, w.last_error);
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn poison_if_fatal_exempts_script_timeout_marker() {
        // #216 unit check: the marker exempts a deadline
        // interrupt (once, before recovery); without it, or
        // for OOM, the session still poisons.
        let (dir, mut w) = async_watcher(
            "cm-poison-exempt",
            "export default () => text('alive');",
        );
        let session = w.session.as_mut().unwrap();
        session.script_timeout.set(true);
        assert!(!session.poison_if_fatal("mod: JS error: interrupted"));
        assert!(session.poisoned.is_none());
        // OOM is never exempt, marker or not.
        assert!(session.poison_if_fatal("mod: JS error: out of memory"));
        assert!(session.poisoned.is_some());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn compat_fluent_chains_and_style_mapping() {
        // herdr-app fluent style: no-arg builders, .child(string),
        // pixel gap/padding -> cells, hex colors, font weight.
        let n = parse_mod_source(
            "import { div } from \"gpui-kit\";\n\
             import { v_flex, h_flex } from \"gpui-base\";\n\
             export default v_flex().p(16).gap(12).bg(\"#0e131f\")\n\
               .child(div().font_semibold().text_size(16)\n\
                 .text_color(\"#e8ecf4\").child(\"title\"))\n\
               .child(h_flex().gap_2().items_center()\n\
                 .child(div().flex_1().truncate().child(\"row\"))\n\
                 .child(div().text_size(11).child(\"idle\")))\n\
               .when(true, (el) => el.child(div().child(\"shown\")))\n\
               .when(false, (el) => el.child(div().child(\"hidden\")));",
        )
        .unwrap();
        assert_eq!(n.kind, "v_flex");
        assert_eq!(n.padding, 2, "16px -> 2 cells");
        assert_eq!(n.gap, 2, "12px -> 2 cells (rounded)");
        assert_eq!(n.bg.as_deref(), Some("#0e131f"));
        assert_eq!(n.children.len(), 3);
        let title = &n.children[0];
        assert!(title.bold, "font_semibold/text_size 16 -> bold");
        assert_eq!(title.fg.as_deref(), Some("#e8ecf4"));
        assert_eq!(title.children[0].text.as_deref(), Some("title"));
        assert!(title.children[0].bold, "style inherits to text child");
        let row = &n.children[1];
        assert_eq!(row.gap, 1, "gap_2 = 8px -> 1 cell");
        assert_eq!(row.children[0].weight, 3, "flex_1 -> weight");
        assert!(row.children[1].dim, "text_size 11 -> dim");
        assert_eq!(n.children[2].children[0].text.as_deref(), Some("shown"));
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn rounded_and_opacity_methods_parse() {
        let n = parse_mod_source(
            "import { div } from \"gpui-kit\";\n\
             export default div()\n\
               .child(div().border().rounded(8).opacity(0.5).child(\"a\"))\n\
               .child(div().border().rounded_t().child(\"b\"))\n\
               .child(div().border().rounded_full().rounded_bl_none().child(\"c\"))\n\
               .child(div().border().rounded().rounded(0).opacity(2).child(\"d\"));",
        ).unwrap();
        assert_eq!(n.children[0].rounded_corners, Some(15));
        assert_eq!(n.children[0].opacity, Some(0.5));
        assert_eq!(n.children[1].rounded_corners, Some(3));
        assert_eq!(n.children[2].rounded_corners, Some(15 & !4));
        assert_eq!(n.children[3].rounded_corners, Some(0));
        assert_eq!(n.children[3].opacity, Some(1.0), "clamped");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn when_branch_return_value_children_render() {
        // Real-mod form: .when(cond, () => [...children])
        // returns the children instead of mutating el. The
        // return must be added, not dropped (bordered boxes
        // rendered empty); el-form must not self-nest, and
        // a false condition must not call the branch.
        let n = parse_mod_source(
            "import { div } from \"gpui-kit\";\n\
             import { v_flex } from \"gpui-base\";\n\
             let calls = 0;\n\
             export default v_flex()\n\
               .when(true, () => [div().border().child(\"array-text\")])\n\
               .when(true, () => div().child(\"single-text\"))\n\
               .when(true, () => \"bare-text\")\n\
               .child(div().border()\n\
                 .when(true, () => [div().child(\"nested-text\")]))\n\
               .when(true, (el) => el.child(div().child(\"el-text\")))\n\
               .when(false, () => { calls++; return [div().child(\"hidden\")]; })\n\
               .child(div().child(\"calls=\" + calls));",
        )
        .unwrap();
        let texts: Vec<String> = {
            fn walk(n: &UiNode, out: &mut Vec<String>) {
                if let Some(t) = &n.text { out.push(t.clone()); }
                for c in &n.children { walk(c, out); }
            }
            let mut v = Vec::new(); walk(&n, &mut v); v
        };
        for want in ["array-text", "single-text", "bare-text",
                     "nested-text", "el-text", "calls=0"] {
            assert!(texts.iter().any(|t| t == want), "{want} in {texts:?}");
        }
        assert!(!texts.iter().any(|t| t == "hidden"), "{texts:?}");
        // Exactly the 6 added children: el-form added one,
        // no self-nesting duplicate.
        assert_eq!(n.children.len(), 6, "{texts:?}");
    }


    #[cfg(feature = "quickjs")]
    #[test]
    fn compat_shipped_mod_components_and_local_storage() {
        // Stubs exercised by herdr-app defaults/mods (agents,
        // changes, files, help, picker, spaces, tabs, win98...):
        // InputState/Input, Editor/EditorState, ScrollHandle,
        // Scrollbar, v_virtual_list, PathBuilder/Background,
        // window.paint_path, localStorage.
        let n = parse_mod_source(
            "import { div, PathBuilder, Background } from \"gpui-kit\";\n\
             import { v_flex, InputState, Input, Editor, EditorState,\
               ScrollHandle, Scrollbar, v_virtual_list } from \"gpui-base\";\n\
             localStorage.setItem(\"pins\", \"[1]\");\n\
             const pins = JSON.parse(localStorage.getItem(\"pins\"));\n\
             localStorage.removeItem(\"pins\");\n\
             const input = InputState.new({ placeholder: \"filter\" });\n\
             input.on(\"change\", () => {}); input.focus(); input.blur();\n\
             const scroll = ScrollHandle.new(); scroll.scroll_to_item(2);\n\
             const rect = PathBuilder.fill().move_to(\"0%\", \"0%\")\
               .line_to(\"100%\", \"0%\").close().build();\n\
             export default v_flex()\
               .child(div().child(\"pins=\" + pins.length))\
               .child(Input.new(input))\
               .child(Editor.new(EditorState.new({ value: \"code\" })))\
               .child(v_virtual_list(\"l\", 2, 20, (i) => String(i),\
                 (r) => [div().child(\"row\" + r.start), div().child(\"row2\")]))\
               .child(Scrollbar.vertical(\"l\"))\
               .child(window.paint_path(rect,\
                 Background.linear_gradient(90, \"#000\", \"#fff\")));",
        )
        .unwrap();
        let texts: Vec<String> = {
            fn walk(n: &UiNode, out: &mut Vec<String>) {
                if let Some(t) = &n.text { out.push(t.clone()); }
                for c in &n.children { walk(c, out); }
            }
            let mut v = Vec::new(); walk(&n, &mut v); v
        };
        assert!(texts.iter().any(|t| t == "pins=1"), "{texts:?}");
        assert_eq!(n.children[1].kind, "input");
        assert_eq!(n.children[1].placeholder.as_deref(), Some("filter"));
        assert!(!n.children[1].focused, "focus()+blur() ends blurred");
        assert!(texts.iter().any(|t| t == "code"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "row0"), "{texts:?}");
    }


    #[cfg(feature = "quickjs")]
    #[test]
    fn mod_input_focus_edit_change_submit() {
        // #413 design A: no focus on open, click-focus op,
        // typing edits + change, Enter submit stays focused,
        // set_value fires no change, paste folds newlines.
        let dir = temp_dir("input413");
        let p = dir.join("mod.js");
        std::fs::write(&p, r#"
import { View, div } from "gpui-kit";
import { v_flex, Input, InputState } from "gpui-base";
export default class M extends View {
  init(props, cx) {
    this.q = InputState.new({ placeholder: "filter…" });
    this.n = InputState.new({ placeholder: "name", autofocus: false });
    this.log = [];
    this.q.on("change", (e, cx) => { this.log.push("c:" + e.value + ":" + this.q.value()); cx.notify(); });
    this.q.on("submit", (e, cx) => { this.log.push("s:" + e.secondary + "/" + e.shift + ":" + this.q.value()); cx.notify(); });
    this.q.on("focus", (_e, cx) => { this.log.push("f"); cx.notify(); });
    this.q.on("blur", (_e, cx) => { this.log.push("b"); cx.notify(); });
    this.n.on("submit", (_e, cx) => { this.log.push("n:" + this.n.value()); this.n.set_value(""); cx.notify(); });
  }
  render(cx) {
    return v_flex()
      .child(Input.new(this.q))
      .child(Input.new(this.n))
      .child(div().child("log=" + this.log.join("|")));
  }
}
"#).unwrap();
        let mut w = ModWatcher::new_with(p, HerdrData::default()).unwrap();
        let ids = w.node.input_ids();
        assert_eq!(ids.len(), 2, "render order ids: {ids:?}");
        assert_eq!(w.node.focused_input_id(), None, "open never steals typing");
        let (q, n) = (ids[0].clone(), ids[1].clone());
        assert!(w.input(&q, "focus", ""));
        assert_eq!(w.node.focused_input_id().as_deref(), Some(q.as_str()));
        for ch in ["h", "i", "\u{4e2d}"] {
            assert!(w.input(&q, "insert", ch));
        }
        assert_eq!(w.node.children[0].text.as_deref(), Some("hi\u{4e2d}"));
        assert_eq!(w.node.children[0].cursor, Some(3));
        assert!(w.input(&q, "left", ""));
        assert!(w.input(&q, "backspace", ""));
        assert_eq!(w.node.children[0].text.as_deref(), Some("h\u{4e2d}"));
        assert!(w.input(&q, "paste", "a\nb\tc"));
        assert_eq!(w.node.children[0].text.as_deref(), Some("ha b c\u{4e2d}"));
        assert!(w.input(&q, "submit", ""));
        assert_eq!(w.node.focused_input_id().as_deref(), Some(q.as_str()),
            "submit stays focused");
        assert!(w.input(&n, "focus", ""));
        assert_eq!(w.node.focused_input_id().as_deref(), Some(n.as_str()));
        assert!(!w.node.children[0].focused);
        assert!(w.input(&n, "insert", "x"));
        assert!(w.input(&n, "submit", ""));
        assert_eq!(w.node.children[1].text.as_deref(), Some(""));
        assert!(w.input(&n, "blur", ""));
        assert_eq!(w.node.focused_input_id(), None);
        let log = w.node.children[2].children[0].text.clone().unwrap();
        assert!(log.contains("c:h:h"), "{log}");
        assert!(log.contains("s:false/false:ha b c\u{4e2d}"),
            "submit payload flags + value() current: {log}");
        assert!(log.starts_with("log=f|"), "focus event first: {log}");
        assert!(log.contains("|b|"), "blur event on switch: {log}");
        assert!(log.contains("n:x"), "{log}");
        assert!(!w.input("input-999", "focus", ""), "unknown id no-op");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn mod_textarea_multiline_edit_submit() {
        // Slice 2: Enter newline op, paste keeps newlines,
        // up/down logical lines, line home/end/kill, submit
        // payload, rows/auto-grow node fields.
        let dir = temp_dir("textarea");
        let p = dir.join("mod.js");
        std::fs::write(&p, r#"
import { View, div } from "gpui-kit";
import { v_flex, Textarea, TextareaState } from "gpui-base";
export default class M extends View {
  init(props, cx) {
    this.t = TextareaState.new({ placeholder: "msg", rows: 3 });
    this.log = [];
    this.t.on("change", (_e, cx) => { this.log.push("c"); cx.notify(); });
    this.t.on("submit", (e, cx) => { this.log.push("s:" + JSON.stringify(this.t.value())); cx.notify(); });
  }
  render(cx) {
    return v_flex()
      .child(Textarea.new(this.t))
      .child(div().child("log=" + this.log.join("|")));
  }
}
"#).unwrap();
        let mut w = ModWatcher::new(p).unwrap();
        let field = &w.node.children[0];
        assert_eq!(field.kind, "textarea");
        assert_eq!(field.input_rows, Some(3));
        assert_eq!(field.placeholder.as_deref(), Some("msg"));
        assert!(!field.focused, "no focus steal on open");
        let id = field.input_id.clone().unwrap();
        assert!(w.input(&id, "focus", ""));
        for c in ["h", "i"] { assert!(w.input(&id, "insert", c)); }
        assert!(w.input(&id, "newline", ""));
        assert!(w.input(&id, "paste", "a\r\nb\tc"));
        assert_eq!(w.node.children[0].text.as_deref(),
            Some("hi\na\nb  c"));
        // Cursor at end; up keeps column on previous line.
        assert!(w.input(&id, "up", ""));
        assert!(w.input(&id, "insert", "X"));
        assert_eq!(w.node.children[0].text.as_deref(),
            Some("hi\naX\nb  c"));
        assert!(w.input(&id, "down", ""));
        assert!(w.input(&id, "home", ""));
        assert!(w.input(&id, "kill_to_end", ""));
        assert_eq!(w.node.children[0].text.as_deref(),
            Some("hi\naX\n"));
        assert!(w.input(&id, "submit", ""));
        let log = w.node.children[1].children[0].text.clone().unwrap();
        assert!(log.contains("s:\"hi\\naX\\n\""), "{log}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn button_svg_text_children_label_and_click() {
        // Button.child(svg).child(text): label is glyph +
        // text (never the svg path), on_click dispatches.
        let dir = temp_dir("svgbtn");
        let p = dir.join("mod.js");
        std::fs::write(&p, r#"
import { View, div, svg } from "gpui-kit";
import { v_flex, Button } from "gpui-base";
export default class M extends View {
  init(props, cx) { this.n = 0; }
  render(cx) {
    return v_flex()
      .child(div().child("clicks: " + this.n))
      .child(Button.new("report")
        .child(svg("mods/report-issue/bug.svg"))
        .child("Report issue")
        .on_click((_e, cx) => { this.n++; cx.notify(); }))
      .child(Button.new("plain").child("Plain")
        .on_click((_e, cx) => { this.n += 10; cx.notify(); }));
  }
}
"#,
        )
        .unwrap();
        let mut w = ModWatcher::new(p).unwrap();
        let btn = &w.node.children[1];
        assert_eq!(btn.kind, "button");
        // #465: svg child is kept as a node (src carried), text
        // child kept in order; label composes glyph + text.
        assert_eq!(btn.children.len(), 2);
        assert_eq!(btn.children[0].kind, "svg");
        assert_eq!(
            btn.children[0].src.as_deref(),
            Some("mods/report-issue/bug.svg")
        );
        assert_eq!(btn.children[1].text.as_deref(), Some("Report issue"));
        assert_eq!(btn.button_label(), "\u{25c6} Report issue");
        let action = btn.on_click.clone().expect("on_click id");
        assert!(w.click(&action));
        assert_eq!(
            w.node.children[0].children[0].text.as_deref(),
            Some("clicks: 1")
        );
        assert_eq!(w.node.children[2].text.as_deref(), Some("Plain"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn svg_image_carry_src_and_px_size() {
        // #465: distinct kinds, src carried, .w/.h are px on
        // image nodes (flex weight elsewhere unchanged).
        let n = parse_mod_source(
            "import { div, svg, image } from \"gpui-kit\";\n\
             export default div()\
               .child(image(\"chart.svg\").w(288).h(108))\
               .child(svg(\"bug.svg\").size(18))\
               .child(div().w(288));",
        )
        .unwrap();
        let chart = &n.children[0];
        assert_eq!(chart.kind, "image");
        assert_eq!(chart.src.as_deref(), Some("chart.svg"));
        assert_eq!((chart.px_w, chart.px_h), (Some(288), Some(108)));
        assert_eq!(chart.weight, 1, "px size is not flex weight");
        let icon = &n.children[1];
        assert_eq!(icon.kind, "svg");
        assert_eq!((icon.px_w, icon.px_h), (Some(18), Some(18)));
        assert!(n.children[2].weight > 1, "div .w keeps weight");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn image_object_form_carries_inline_svg() {
        // #567 rtui extension: image({svg, alt, w, h}).
        let n = parse_mod_source(
            "import { div, image } from \"ratatui-shell\";\n\
             export default div().child(image({\
               svg: \"<svg><rect/></svg>\", alt: \"flow\",\
               w: 640, h: 520, weight: 9 }));",
        )
        .unwrap();
        let img = &n.children[0];
        assert_eq!(img.kind, "image");
        assert_eq!(img.svg_text.as_deref(), Some("<svg><rect/></svg>"));
        assert_eq!(img.text.as_deref(), Some("flow"));
        assert_eq!((img.px_w, img.px_h), (Some(640), Some(520)));
        assert_eq!(img.weight, 9);
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn image_click_regions_carry_actions() {
        // #573 rtui extension: regions on inline + file
        // image, string + function actions, invalid dropped.
        let n = parse_mod_source(
            "import { div, image } from \"ratatui-shell\";\n\
             export default div()\n\
               .child(image({ svg: \"<svg/>\", alt: \"flow\", w: 100, h: 80,\n\
                 regions: [\n\
                   { id: \"a\", action: \"pick:a\", x: 0.1, y: 0.2,\n\
                     w: 0.3, h: 0.4, active: true },\n\
                   { action: () => {}, x: 0.5, y: 0.5, w: 0.2, h: 0.2 },\n\
                   { action: \"bad\", x: 0, y: 0, w: 0, h: 1 },\n\
                   { x: 0, y: 0, w: 1, h: 1 } ] }))\n\
               .child(image(\"chart.svg\", { regions: [\n\
                 { id: \"c\", action: \"pick:c\", x: 0, y: 0, w: 1, h: 1 } ] })\n\
                 .regions([{ id: \"d\", action: \"pick:d\",\n\
                   x: 0.25, y: 0.25, w: 0.5, h: 0.5 }]));",
        )
        .unwrap();
        let img = &n.children[0];
        assert_eq!(img.click_regions.len(), 2, "invalid dropped: {img:?}");
        assert_eq!(img.click_regions[0].id, "a");
        assert_eq!(img.click_regions[0].action, "pick:a");
        assert!(img.click_regions[0].active);
        assert!(img.click_regions[1].action.starts_with("compat-click-"));
        // Fluent .regions replaces the options form.
        let file = &n.children[1];
        assert_eq!(file.click_regions.len(), 1);
        assert_eq!(file.click_regions[0].action, "pick:d");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn compat_unknown_methods_are_noops() {
        // Unknown / GPU-only methods degrade, never crash.
        let n = parse_mod_source(
            "import { div } from \"gpui-kit\";\n\
             export default div().rounded(8).shadow_lg().cursor_pointer()\n\
               .hover((s) => s.bg(\"#ffffff\")).some_future_method(1, 2)\n\
               .child(\"still here\");",
        )
        .unwrap();
        assert_eq!(n.children[0].text.as_deref(), Some("still here"));
        assert_eq!(n.bg, None, "hover not resting bg");
        assert_eq!(n.hover.as_ref().and_then(|h| h.bg.as_deref()),
            Some("#ffffff"), "hover closure captured");
        assert!(n.cursor_pointer, "cursor_pointer captured");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn button_active_disabled_pressed_style_captured() {
        // Refs #571: {active} option, .selected/.active(bool),
        // .disabled, gpui .active(|s|) pressed style.
        let n = parse_mod_source(
            "import { v_flex, button } from \"ratatui-shell\";\n\
             export default v_flex([\n\
               button(\"graph\", \"g\", { active: true }),\n\
               button(\"proof\", \"p\").selected(true),\n\
               button(\"off\", \"o\").disabled(true),\n\
               button(\"press\", \"x\")\
                 .active((s) => s.bg(\"#ff0000\")),\n\
             ]);",
        )
        .unwrap();
        assert!(n.children[0].active, "active option");
        assert!(n.children[1].active, "selected marks active");
        assert!(n.children[2].disabled, "disabled flag");
        assert!(!n.children[3].active, "pressed style is not toggle");
        assert_eq!(
            n.children[3].pressed_style.as_ref()
                .and_then(|h| h.bg.as_deref()),
            Some("#ff0000"), "pressed style captured");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn button_action_descriptor_tone_id_832() {
        // Roam UiNode protocol (refs #832): descriptor
        // opts + fluent .action()/.tone(), stable id.
        let n = parse_mod_source(
            "import { v_flex, button, text } from \"ratatui-shell\";\n\
             export default v_flex([\n\
               button(\"Refresh\", \"refresh\", { id: \"btn-refresh\", tone: \"ok\",\n\
                 action: { id: \"refresh\", role: \"participant\",\n\
                           effect: \"mod\", confirm: true } }),\n\
               button(\"Stop\", \"stop\")\n\
                 .action({ id: \"stop\", effect: \"desktop\" }).tone(\"bad\"),\n\
               text(\"hi\", { tone: \"dim\" }),\n\
             ]);",
        )
        .unwrap();
        let refresh = &n.children[0];
        assert_eq!(refresh.id.as_deref(), Some("btn-refresh"));
        assert_eq!(refresh.tone.as_deref(), Some("ok"));
        let action = refresh.action.as_ref().unwrap();
        assert_eq!(action.id, "refresh");
        assert_eq!(action.label, "Refresh");
        assert_eq!(action.role, "participant");
        assert_eq!(action.effect, "mod");
        assert!(action.confirm);
        let stop = n.children[1].action.as_ref().unwrap();
        assert_eq!(stop.effect, "desktop");
        assert_eq!(stop.role, "participant", "default role filled");
        assert_eq!(n.children[1].tone.as_deref(), Some("bad"));
        assert_eq!(n.children[2].tone.as_deref(), Some("dim"));
        // JSON form rides serde with defaults.
        let n: crate::UiNode = serde_json::from_str(
            r#"{"type":"button","text":"Go","on_click":"go","id":"b1","tone":"warn","action":{"id":"go"}}"#,
        )
        .unwrap();
        let action = n.action.as_ref().unwrap();
        assert_eq!(action.role, "participant");
        assert_eq!(action.effect, "mod");
        assert!(!action.confirm);
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn plain_button_option_fluent_and_div_order() {
        // Refs #742: {plain:true} option, .plain() fluent,
        // and div().on_click(fn).plain() / .plain() first —
        // the flag rides the div->button conversion.
        let n = parse_mod_source(
            "import { v_flex, h_flex, div, text, button } from \"ratatui-shell\";\n\
             export default v_flex([\n\
               button(\"dm\", \"dm\", { plain: true }),\n\
               button(\"pair\", \"pair\").plain(),\n\
               div().child(\"details\")\
                 .on_click((_e, cx) => cx.notify()).plain(),\n\
               div().child(\"rename\").plain()\
                 .on_click((_e, cx) => cx.notify()),\n\
               button(\"Go\", \"go\"),\n\
               button(\"off\", \"off\").plain(true).plain(false),\n\
             ]);",
        )
        .unwrap();
        for (i, label) in ["dm", "pair", "details", "rename"].iter().enumerate() {
            let c = &n.children[i];
            assert_eq!(c.kind, "button", "{label} kind");
            assert!(c.plain, "{label} plain");
            assert!(c.on_click.is_some(), "{label} on_click kept");
        }
        assert_eq!(n.children[2].button_label(), "details",
            "div label not duplicated");
        assert!(!n.children[4].plain, "default button not plain");
        assert!(!n.children[5].plain, ".plain(false) clears");
        // JSON form rides serde: "plain": true.
        let n: crate::UiNode = serde_json::from_str(
            r#"{"type":"button","text":"dm","on_click":"dm","plain":true}"#,
        )
        .unwrap();
        assert!(n.plain);
        let s = serde_json::to_string(&n).unwrap();
        assert!(s.contains(r#""plain":true"#), "{s}");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn compat_view_class_click_and_notify() {
        let dir = temp_dir("compat-view");
        let p = dir.join("mod.js");
        std::fs::write(
            &p,
            "import { View, div } from \"gpui-kit\";\n\
             import { v_flex, Button } from \"gpui-base\";\n\
             export default class M extends View {\n\
               init(props, cx) { this.n = 0; }\n\
               render(cx) {\n\
                 return v_flex()\n\
                   .child(div().child(\"n=\" + this.n))\n\
                   .child(Button.new(\"b\")\n\
                     .on_click((_e, cx) => { this.n++; cx.notify(); })\n\
                     .child(\"Count\"));\n\
               }\n\
             }",
        )
        .unwrap();
        let mut w = ModWatcher::new(p).unwrap();
        assert_eq!(w.kind(), ModKind::Render);
        assert_eq!(w.node.children[0].children[0].text.as_deref(), Some("n=0"));
        let button = &w.node.children[1];
        assert_eq!(button.kind, "button");
        assert_eq!(button.text.as_deref(), Some("Count"));
        let action = button.on_click.clone().expect("compat click id");
        assert!(action.starts_with("compat-click-"), "{action}");
        // Host dispatch runs the handler; cx.notify re-renders.
        assert!(w.click(&action));
        assert_eq!(w.node.children[0].children[0].text.as_deref(), Some("n=1"));
        assert!(w.click(&action));
        assert_eq!(w.node.children[0].children[0].text.as_deref(), Some("n=2"));
        // Plain named actions are not claimed by the watcher.
        assert!(!w.click("refresh"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn cx_quit_button_queues_quit_effect_gesture_bound() {
        // paint-clock/example-paint Quit regression: a gpui-style
        // Button handler calling cx.quit() must queue the host
        // Quit effect; load/timer cx.quit() must not.
        let dir = temp_dir("cx-quit");
        let p = dir.join("mod.js");
        std::fs::write(
            &p,
            "import { View } from \"gpui-kit\";\n\
             import { v_flex, Button } from \"gpui-base\";\n\
             export default class M extends View {\n\
               init(props, cx) {\n\
                 cx.quit();\n\
                 setTimeout(() => cx.quit(), 0);\n\
               }\n\
               render(cx) {\n\
                 return v_flex()\n\
                   .child(Button.new(\"quit\")\n\
                     .on_click((_e, cx) => { if (cx.quit) cx.quit(); })\n\
                     .child(\"Quit (Ctrl+B q)\"));\n\
               }\n\
             }",
        )
        .unwrap();
        let mut w = ModWatcher::new(p).unwrap();
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.take_effects().is_empty(),
            "load/timer cx.quit() queues nothing"
        );
        let button = &w.node.children[0];
        assert_eq!(button.kind, "button");
        assert_eq!(button.text.as_deref(), Some("Quit (Ctrl+B q)"));
        let action = button
            .on_click
            .clone()
            .expect("Quit button must carry a click action");
        assert!(w.click(&action));
        assert_eq!(w.take_effects(), vec![crate::HostEffect::Quit]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn cx_close_button_queues_close_effect_gesture_bound() {
        // Clock Close semantics: a gpui-style Button handler
        // calling cx.close() must queue CloseSelf (close the
        // mod, not the program); load/timer cx.close() must
        // not. cx.quit() stays available separately.
        let dir = temp_dir("cx-close");
        let p = dir.join("mod.js");
        std::fs::write(
            &p,
            "import { View } from \"gpui-kit\";\n\
             import { v_flex, Button } from \"gpui-base\";\n\
             export default class M extends View {\n\
               init(props, cx) {\n\
                 if (cx.close) cx.close();\n\
                 setTimeout(() => { if (cx.close) cx.close(); }, 0);\n\
               }\n\
               render(cx) {\n\
                 return v_flex()\n\
                   .child(Button.new(\"close\")\n\
                     .on_click((_e, cx) => { if (cx.close) cx.close(); })\n\
                     .child(\"Close\"));\n\
               }\n\
             }",
        )
        .unwrap();
        let mut w = ModWatcher::new(p).unwrap();
        w.tick_after(Duration::from_millis(10));
        assert!(
            w.take_effects().is_empty(),
            "load/timer cx.close() queues nothing"
        );
        let button = &w.node.children[0];
        assert_eq!(button.kind, "button");
        assert_eq!(button.text.as_deref(), Some("Close"));
        let action = button
            .on_click
            .clone()
            .expect("Close button must carry a click action");
        assert!(w.click(&action));
        assert_eq!(w.take_effects(), vec![crate::HostEffect::CloseSelf]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn herdr_capabilities_map() {
        // refs #692 slice 4: surface + registry counts;
        // gate-checked against compat/ by mod-compat.py.
        let n = parse_mod_source(
            "import { capabilities } from \"herdr\";\n\
             const c = capabilities();\n\
             export default text(c.surface + ' v' + c.vocabulary\n\
               + ' rows=' + c.wireRows.length\n\
               + ' kinds=' + c.nodeKinds\n\
               + ' rtuiOnly=' + c.rtuiOnly\n\
               + ' ' + c.verdict);",
        )
        .unwrap();
        assert_eq!(
            n.text.as_deref(),
            Some("rtui v1 rows=9 kinds=15 rtuiOnly=38 computed-by-verify")
        );
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn compat_herdr_agents_spaces_platform() {
        use crate::HerdrEntry;
        let data = HerdrData {
            source: "demo data (test)".into(),
            live: false,
            terminals: vec![
                HerdrEntry::new("t1 claude", "working (demo)"),
                HerdrEntry::new("t2 codex", "blocked (demo)"),
            ],
            machines: vec![HerdrEntry::new("this machine", "demo")],
            selected: Some("t1 claude".into()),
            ..Default::default()
        };
        let n = parse_mod_source_with(
            "import { agents, spaces, panes, theme, platform, props } from \"herdr\";\n\
             export default text(platform() + ' ' + agents().length + ' '\n\
               + agents()[1].status + ' ' + spaces()[0].status + ' '\n\
               + spaces()[0].tabs.length + ' ' + panes().length + ' '\n\
               + theme().accent + ' ' + JSON.stringify(props()));",
            &data,
        )
        .unwrap();
        assert_eq!(
            n.text.as_deref(),
            Some("rtui 2 blocked blocked 2 2 #39ff14 {}")
        );
        // exec in demo/no-dispatcher rejects clearly (mods'
        // .catch degradation works, #353); sync unsupported
        // APIs throw.
        let n = parse_mod_source(
            "import { exec } from \"herdr\";\n\
             let msg = 'pending';\n\
             exec('ls').catch((e) => { msg = e.message; });\n\
             export default () => text(msg);",
        )
        .unwrap();
        assert!(format!("{n:?}").contains("pending")
            || format!("{n:?}").contains("not available"), "{n:?}");
        // notify queues without a gesture now (returns true);
        // genuinely unsupported sync APIs still throw.
        let n = parse_mod_source(
            "import { notify } from \"herdr\";\n\
             export default text(String(notify({title: 'x'})));",
        )
        .unwrap();
        assert_eq!(n.text.as_deref(), Some("true"));
        let e = parse_mod_source(
            "import { knownAgents } from \"herdr\"; knownAgents(); export default text('x');",
        )
        .unwrap_err();
        assert!(e.contains("not supported"), "{e}");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn machine_bindings_status_and_unverified_rpc() {
        use crate::HerdrEntry;
        let mut term = HerdrEntry::new("box/t3 opencode", "working");
        term.address = "box/t3".into();
        term.status = Some("blocked".into());
        term.machine = Some("box".into());
        let mut mach = HerdrEntry::new("box", "connected");
        mach.address = "box".into();
        let data = HerdrData {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![term],
            machines: vec![mach],
            selected_machine: Some("box".into()),
            ..Default::default()
        };
        let n = parse_mod_source_with(
            "import { terminals, machines, selectedMachine, inviteCreate } from \"herdr\";\n\
             let msg = 'pending';\n\
             inviteCreate().catch((e) => { msg = e.message; });\n\
             export default () => text(terminals()[0].status + ' '\
               + terminals()[0].machine + ' ' + machines()[0].selected\
               + ' ' + selectedMachine() + ' ' + msg);",
            &data,
        )
        .unwrap();
        let flat = format!("{n:?}");
        assert!(flat.contains("blocked box true box"), "{flat}");
        // Rejection may land after first render; either the
        // clear reason or the pending marker, never a fake ok.
        assert!(
            flat.contains("pending") || flat.contains("unverified"),
            "{flat}"
        );
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn compat_example_mod_loads() {
        use crate::HerdrEntry;
        let data = HerdrData {
            source: "demo data (test)".into(),
            live: false,
            terminals: vec![HerdrEntry::new("t1 claude", "working (demo)")],
            machines: vec![HerdrEntry::new("this machine", "demo")],
            ..Default::default()
        };
        let path = Path::new("../../mods/example-compat/mod.js");
        let n = load_mod_with(path, &data).unwrap();
        assert_eq!(n.kind, "v_flex");
        let flat = format!("{n:?}");
        assert!(flat.contains("herdr-app style, in cells (rtui)"), "{flat}");
        assert!(flat.contains("t1 claude"), "{flat}");
        assert!(flat.contains("Count (click me)"), "{flat}");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn gallery_components_and_node_builtins_load() {
        // Gallery mods (t3/skillshare/powertools/agenttrail):
        // Popup/HoverCard/Textarea/Slider/Select gpui-base
        // exports and Node builtin imports from sibling files.
        let n = parse_mod_source(
            "import { v_flex, Popup, HoverCard, TextareaState, Textarea,\
               VirtualListScrollHandle, SliderState, Slider, Select } from \"gpui-base\";\n\
             import * as fs from \"fs/promises\";\n\
             import { Buffer } from \"buffer\";\n\
             import { createHash } from \"crypto\";\n\
             import { join, dirname } from \"path\";\n\
             const ta = TextareaState.new({ placeholder: \"msg\" });\n\
             const vs = VirtualListScrollHandle.new(); vs.scroll_to_item(1);\n\
             const sl = SliderState.new({ min: 0, max: 100, value: 42 });\n\
             export default v_flex()\
               .child(Popup.new(\"tip\", v_flex().child(\"popup body\")))\
               .child(HoverCard.new(\"card\", v_flex().child(\"hover body\")))\
               .child(Textarea.new(ta))\
               .child(Slider.new(sl))\
               .child(Select.new(\"unit\"))\
               .child(join(dirname(\"/a/b/c.js\"), \"d.js\")\
                 .split(\"\\\\\").join(\"/\") + \" \"\
                 + Buffer.from(\"hi\").length + \" \"\
                 + createHash(\"sha256\").update(\"x\").digest().length);",
        )
        .unwrap();
        let flat = format!("{n:?}");
        assert!(flat.contains("popup body"), "{flat}");
        assert!(flat.contains("hover body"), "{flat}");
        // Real LLRT crypto: digest() is a 32-byte Buffer
        // (the old fake stub returned 64 hex chars). Path
        // separators normalized above: win32 backslashes on
        // Windows, POSIX slashes elsewhere (#187).
        assert!(flat.contains("/a/b/d.js 2 32"), "{flat}");
        // Writes/process spawning throw clearly, not silently.
        let e = parse_mod_source(
            "import { spawn } from \"child_process\"; spawn(\"ls\");\
             export default text(\"x\");",
        )
        .unwrap_err();
        assert!(e.contains("not supported"), "{e}");
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn pathbuilder_clock_fixture_captures_percent_and_px() {
        // Deterministic PathBuilder clock (#172): percent fill
        // face (curve), px stroke hands, gradient degrades to
        // its first stop. Zero mod-code changes from the
        // upstream shape.
        let n = parse_mod_source(
            "import { v_flex, PathBuilder, Background } from \"gpui-kit\";\n\
             const face = PathBuilder.fill()\n\
               .move_to(\"50%\", \"5%\")\n\
               .curve_to(\"95%\", \"5%\", \"95%\", \"50%\")\n\
               .curve_to(\"95%\", \"95%\", \"50%\", \"95%\")\n\
               .curve_to(\"5%\", \"95%\", \"5%\", \"50%\")\n\
               .curve_to(\"5%\", \"5%\", \"50%\", \"5%\")\n\
               .close().build();\n\
             const hands = PathBuilder.stroke(3)\n\
               .move_to(50, 50).line_to(50, 15)\n\
               .move_to(50, 50).line_to(75, 60).build();\n\
             export default v_flex()\n\
               .child(window.paint_path(face,\n\
                 Background.linear_gradient(90, \"#39ff14\", \"#000000\")))\n\
               .child(window.paint_path(hands, Background.solid(\"#ff0000\")));",
        )
        .unwrap();
        // Consecutive paint_path siblings overlay in ONE
        // canvas node (face + hands), not stacked rows.
        assert_eq!(n.children.len(), 1, "{n:?}");
        let face = &n.children[0];
        assert_eq!(face.kind, "canvas");
        assert_eq!(face.shapes.len(), 3, "face + 2 hand subpaths");
        let s = &face.shapes[0];
        assert_eq!(s.kind, "path");
        assert!(s.fill && s.closed, "fill+closed: {s:?}");
        assert_eq!(s.view_w, Some(100.0));
        assert_eq!(s.view_h, Some(100.0));
        assert_eq!(s.fg.as_deref(), Some("#39ff14"), "gradient first stop");
        assert!(s.points.len() > 50, "curves flattened: {}", s.points.len());
        let h = &face.shapes[1];
        assert!(!h.fill, "stroke");
        assert_eq!(h.width, Some(3.0));
        assert_eq!(h.fg.as_deref(), Some("#ff0000"));
        // px viewport = bounding box of the whole path
        // (x 50..75, y 15..60), origin subtracted.
        assert_eq!(h.view_w, Some(25.0));
        assert_eq!(h.view_h, Some(45.0));
        assert_eq!(h.points[0], [0.0, 35.0]);
        assert_eq!(face.shapes[2].points[1], [25.0, 45.0]);
        assert!(n.validate().is_ok());
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn pathbuilder_caps_and_unknown_verbs_degrade() {
        // Unknown builder verbs no-op; point cap truncates
        // instead of rejecting the whole mod.
        let n = parse_mod_source(
            "import { PathBuilder } from \"gpui-kit\";\n\
             const pts = Array.from({length: 5000}, (_, i) => [i % 100, i % 50]);\n\
             const b = PathBuilder.stroke(2).wobble(1, 2).add_polygon(pts, false);\n\
             export default window.paint_path(b.build(), \"#00d4ff\");",
        )
        .unwrap();
        assert_eq!(n.kind, "canvas");
        assert_eq!(n.shapes[0].points.len(), 4096, "point cap");
        assert_eq!(n.shapes[0].fg.as_deref(), Some("#00d4ff"));
        assert!(n.validate().is_ok());
    }
}
