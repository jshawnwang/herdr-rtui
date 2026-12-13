//! Headless QuickJS runtime seam (refs #193 PR2, slice A).
//!
//! This runs a real herdr-app-style mod without GPUI: QuickJS loads
//! the module, a `View` subclass renders through a small explicit
//! builder surface, and the result is recorded into the upstream
//! semantic [`SpecArena`] and frozen as a [`RenderSnapshot`]. Click
//! dispatch goes through the snapshot generation's callback table;
//! `cx.notify()` re-renders.
//!
//! Slice A (expand runtime surface) adds the module/lifecycle/async
//! core, matching upstream `engine/quickjs/{lifecycle,scheduler}.rs`
//! and `typings.rs` shapes:
//! - relative imports (`./`, `../`) resolved inside a host-supplied
//!   mod root, containment enforced after canonicalization (symlink
//!   escape rejected); no root means an explicit error, never a cwd
//!   fallback (cwd mods never auto-run);
//! - real props delivered to `init(props, cx)` (upstream host
//!   creation constructs the view with no arguments), plus
//!   `update(props)` via [`HeadlessRuntime::set_props`] — a root-view
//!   host channel upstream only gives retained nested views;
//! - async `init`/`render`/click handler/`close`, pumped to
//!   settlement within the existing wall-clock budgets; rejection
//!   surfaces as an error, never a silent pending state. Intentional
//!   divergence: upstream discards async init/handler promises and
//!   hard-errors on async render; this seam awaits them so headless
//!   verification is deterministic. Mods must not rely on it for
//!   herdr-app compatibility;
//! - `cx.spawn(body, opts?) -> Task { cancel, is_done }`,
//!   `cx.sleep(ms?) -> Promise`, `cx.timer.after/every(ms, fn,
//!   opts?) -> Task`, with upstream cancellation semantics (a
//!   cancelled sleep's promise stays pending forever).
//!
//! Time is a virtual clock: it only moves when the host calls
//! [`HeadlessRuntime::poll`] (or while an awaited lifecycle call is
//! settling, bounded by that call's budget). That is a temporary
//! divergence forced by the headless seam — upstream runs on GPUI's
//! foreground executor; the adapter maps real elapsed time onto
//! `poll(advance)`. Deterministic tests need no wall-clock sleeps.
//!
//! Honest scope: only the builder/theme surface implemented in the
//! prelude below exists. Unknown modules, exports, methods, theme
//! tokens, and stale callback ids are errors, never silent no-ops.
//! Engine/materialize/typings remain cfg'd out; this seam is where
//! they attach next. No host effects exist in this slice, so timer
//! and task callbacks gain no privileges by running later.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Component as PathComponent, Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail, Result};
use rquickjs::CatchResultExt;
use serde_json::Value as Json;

/// Props object type for [`HeadlessRuntime::load_with_props`] /
/// [`HeadlessRuntime::set_props`] (re-exported so hosts without a
/// direct serde_json dependency can still construct props).
pub use serde_json::Value as PropsValue;
use smallvec::SmallVec;

use crate::{
    snapshot::RenderSnapshot,
    spec::{CallbackId, Component, SpecArena, SpecId, SpecOp},
    value::Bridged,
};

const LOAD_BUDGET: Duration = Duration::from_millis(1000);
const CLICK_BUDGET: Duration = Duration::from_millis(250);
const MAX_JOBS: usize = 1000;
const MAX_TIMER_FIRINGS: usize = 10_000;
const JS_MEMORY_LIMIT: usize = 64 * 1024 * 1024;
const JS_STACK_LIMIT: usize = 1024 * 1024;
const MAX_SOURCE: usize = 1024 * 1024;
const MAX_TREE_JSON: usize = 4 * 1024 * 1024;

const PRELUDE: &str = r##"
globalThis.__headless = (() => {
  const state = {
    view: null, props: {}, dirty: false, handlers: new Map(),
    pending: null, renders: 0, now: 0, timers: [], seq: 0,
    disposed: false, rendering: false, errors: [], op: null,
  };
  const themeTokens = Object.freeze({
    background: "#101216", raised: "#1c1f26", foreground: "#e6e8ee",
    muted: "#9aa3b2", accent: "#7cc7ff", blocked: "#ff7a7a",
    working: "#ffd479", hover: "#262b36", border: "#2c313c",
  });
  function theme() { return themeTokens; }
  function describe(e) {
    return String(e) + ((e && e.stack) ? "\n" + e.stack : "");
  }
  function needNumber(name, v) {
    if (typeof v !== "number" || !Number.isFinite(v)) throw new TypeError(name + " expects a finite number");
    return v;
  }
  function needColor(name, v) {
    if (typeof v !== "string" || !/^#[0-9a-fA-F]{3,8}$/.test(v)) throw new TypeError(name + " expects a #hex color (theme token missing?)");
    return v;
  }
  function needMs(api, ms) {
    if (typeof ms !== "number" || !Number.isFinite(ms) || ms < 0)
      throw new TypeError(api + " expects a non-negative number of milliseconds, got " + ms);
    return ms;
  }
  // opts.owner: undefined = current view, null = outlives the view.
  // Any other owner is refused, as upstream refuses a view it cannot
  // resolve; this seam hosts exactly one view.
  function ownerNull(opts) {
    if (!opts || typeof opts !== "object") return false;
    if (opts.owner === undefined) return false;
    if (opts.owner === null) return true;
    if (state.view && opts.owner === state.view) return false;
    throw new TypeError("opts.owner must be the current view instance, or null for a task that outlives every view");
  }
  function checkLive(task) {
    if (state.disposed) throw new Error("headless runtime is disposed; cx is no longer valid");
  }
  function checkTaskLive(task, api) {
    checkLive(task);
    if (task && task.cancelled) throw new Error(api + " from a cancelled task");
  }
  function addTimer(entry) {
    entry.seq = ++state.seq;
    entry.cancelled = false;
    state.timers.push(entry);
    return entry;
  }
  function cancelEntry(entry) {
    entry.cancelled = true;
    const i = state.timers.indexOf(entry);
    if (i >= 0) state.timers.splice(i, 1);
  }
  function makeTask(ownerIsNull) {
    const task = { cancelled: false, done: false, ownerNull: ownerIsNull, entries: new Set() };
    task.handle = {
      cancel() {
        if (task.done) return;
        task.cancelled = true;
        task.done = true;
        for (const e of [...task.entries]) cancelEntry(e);
        task.entries.clear();
      },
      is_done() { return task.done; },
    };
    return task;
  }
  function finishTask(task) {
    task.done = true;
    for (const e of [...task.entries]) cancelEntry(e);
    task.entries.clear();
  }
  function makeCx(task) {
    const cx = {
      notify(target) {
        if (target !== undefined)
          throw new Error("cx.notify(entity) unsupported in headless runtime (no retained entities yet)");
        checkLive(task);
        if (state.rendering) throw new Error("cx.notify() during render is a loop; notify from a handler or task");
        state.dirty = true;
      },
      spawn(body, opts) {
        checkTaskLive(task, "cx.spawn");
        if (typeof body !== "function") throw new TypeError("cx.spawn(fn) expects a function");
        const child = makeTask(ownerNull(opts));
        let started;
        try {
          started = body(makeCx(child));
        } catch (e) {
          // Upstream adopts the failure: reported, task done, the
          // handle still returns. Here it surfaces on the next poll.
          state.errors.push("error in cx.spawn: " + describe(e));
          finishTask(child);
          return child.handle;
        }
        if (started && typeof started.then === "function") {
          started.then(
            () => { if (!child.cancelled) finishTask(child); },
            (e) => {
              if (child.cancelled) return;
              state.errors.push("unhandled rejection in cx.spawn: " + describe(e));
              finishTask(child);
            });
        } else {
          finishTask(child);
        }
        return child.handle;
      },
      sleep(ms) {
        checkLive(task);
        const delay = needMs("cx.sleep(ms)", ms === undefined ? 0 : ms);
        // A cancelled task's sleep stays pending forever, as upstream.
        if (task && task.cancelled) return new Promise(() => {});
        return new Promise((resolve) => {
          const entry = addTimer({
            due: state.now + delay, resolve, handler: null, repeat: null,
            task, ownerNull: task ? task.ownerNull : false,
          });
          if (task) task.entries.add(entry);
        });
      },
      timer: {
        after(ms, handler, opts) { return scheduleTimer("cx.timer.after(ms, fn)", ms, handler, opts, null); },
        every(ms, handler, opts) { return scheduleTimer("cx.timer.every(ms, fn)", ms, handler, opts, needMs("cx.timer.every(ms, fn)", ms)); },
      },
    };
    function scheduleTimer(api, ms, handler, opts, repeat) {
      checkTaskLive(task, api);
      const delay = needMs(api, ms);
      if (typeof handler !== "function") throw new TypeError(api + " expects a handler function");
      const timerTask = makeTask(ownerNull(opts));
      const entry = addTimer({
        due: state.now + delay, resolve: null, handler, repeat,
        task: timerTask, ownerNull: timerTask.ownerNull,
      });
      timerTask.entries.add(entry);
      return timerTask.handle;
    }
    return cx;
  }
  const cx = makeCx(null);
  class El {
    constructor(kind, id) {
      this.kind = kind; this.id = id || null;
      this.props = {}; this.children = []; this.handler = null;
    }
    child(c) {
      if (typeof c === "string" || typeof c === "number") this.children.push({kind:"text", text:String(c), props:{}, children:[]});
      else if (c instanceof El) this.children.push(c);
      else throw new TypeError("child expects string, number, or element");
      return this;
    }
    children(list) {
      if (!Array.isArray(list)) throw new TypeError("children expects an array");
      for (const c of list) this.child(c);
      return this;
    }
    p(v){ this.props.p = needNumber("p", v); return this; }
    px(v){ this.props.px = needNumber("px", v); return this; }
    py(v){ this.props.py = needNumber("py", v); return this; }
    gap(v){ this.props.gap = needNumber("gap", v); return this; }
    size(v){ this.props.size = needNumber("size", v); return this; }
    text_size(v){ this.props.text_size = needNumber("text_size", v); return this; }
    rounded(v){ this.props.rounded = needNumber("rounded", v); return this; }
    bg(v){ this.props.bg = needColor("bg", v); return this; }
    text_color(v){ this.props.text_color = needColor("text_color", v); return this; }
    font_semibold(){ this.props.font_semibold = true; return this; }
    flex_1(){ this.props.flex_1 = true; return this; }
    flex_none(){ this.props.flex_none = true; return this; }
    truncate(){ this.props.truncate = true; return this; }
    items_center(){ this.props.items_center = true; return this; }
    cursor_pointer(){ this.props.cursor_pointer = true; return this; }
    hover(fn){
      if (typeof fn !== "function") throw new TypeError("hover expects a function");
      const probe = new El("hover-probe"); fn(probe);
      this.props.hover = probe.props; return this;
    }
    when(cond, fn){
      if (typeof fn !== "function") throw new TypeError("when expects a function");
      if (cond) fn(this);
      return this;
    }
    on_click(fn){
      if (typeof fn !== "function") throw new TypeError("on_click expects a function");
      if (this.handler) throw new Error("duplicate on_click on " + (this.id || this.kind));
      this.handler = fn; return this;
    }
    toJSON(){
      const out = {kind:this.kind, props:this.props, children:this.children.map(c => c.toJSON ? c.toJSON() : c)};
      if (this.id) out.id = this.id;
      if (this.text !== undefined) out.text = this.text;
      if (this.handler) out.on_click = this.id;
      return out;
    }
  }
  class View {
    constructor(props){ this.props = props || {}; }
    render(){ throw new Error("View subclass must implement render(cx)"); }
  }
  const div = () => new El("div");
  const v_flex = () => new El("v_flex");
  const h_flex = () => new El("h_flex");
  const Button = { new(id){
    if (typeof id !== "string" || !id) throw new TypeError("Button.new expects a non-empty string id");
    return new El("Button", id);
  }};
  function collectHandlers(node, map){
    if (node.handler) {
      if (!node.id) throw new Error("on_click element needs an id for headless dispatch");
      if (map.has(node.id)) throw new Error("duplicate button id " + node.id);
      map.set(node.id, node.handler);
    }
    for (const c of node.children) if (c instanceof El) collectHandlers(c, map);
  }
  async function renderOnce(){
    state.renders++;
    state.rendering = true;
    let tree;
    try {
      tree = await state.view.render(cx);
    } finally {
      state.rendering = false;
    }
    if (!(tree instanceof El)) throw new TypeError("render(cx) must return an element");
    const pending = new Map();
    collectHandlers(tree, pending);
    const json = JSON.stringify(tree);
    state.pending = pending;
    return json;
  }
  async function rerenderIfDirty(){
    if (!state.dirty) return JSON.stringify({rerendered:false});
    let json = null;
    for (let i = 0; i < 8 && state.dirty; i++) {
      state.dirty = false;
      json = await renderOnce();
    }
    if (state.dirty) throw new Error("notify loop exceeded 8 renders");
    state.handlers = state.pending; state.pending = null;
    return JSON.stringify({rerendered:true, tree:JSON.parse(json)});
  }
  function beginOp(fn) {
    const op = { done: false, error: null, result: null };
    state.op = op;
    (async () => {
      try { op.result = await fn(); }
      catch (e) { op.error = describe(e); }
      op.done = true;
    })();
  }
  function cancelViewWork(includeOwnerNull) {
    for (const entry of [...state.timers]) {
      if (includeOwnerNull || !entry.ownerNull) {
        if (entry.task) entry.task.handle.cancel();
        else cancelEntry(entry);
      }
    }
  }
  return {
    View, div, v_flex, h_flex, Button, theme,
    beginMount(DefaultExport, propsJson){
      beginOp(async () => {
        if (typeof DefaultExport !== "function" || !(DefaultExport.prototype instanceof View))
          throw new Error("headless runtime expects a default-exported View subclass");
        // Reload semantics: the previous view's tasks/timers stop;
        // owner:null work outlives the view, as upstream.
        cancelViewWork(false);
        const props = JSON.parse(propsJson);
        state.props = props;
        // Upstream host creation constructs with no arguments and
        // delivers props to init(props, cx) only.
        state.view = new DefaultExport();
        state.view.props = props;
        if (state.view.init) await state.view.init(props, cx);
        state.dirty = false;
        const json = await renderOnce();
        state.handlers = state.pending; state.pending = null;
        return json;
      });
    },
    beginClick(id){
      beginOp(async () => {
        const fn = state.handlers.get(id);
        if (!fn) throw new Error("no handler " + JSON.stringify(id) + " in current generation");
        state.dirty = false;
        const event = {click_count:1, modifiers:{shift:false,control:false,alt:false,platform:false,function:false}};
        await fn(event, cx);
        return await rerenderIfDirty();
      });
    },
    beginSetProps(propsJson){
      beginOp(async () => {
        if (!state.view) throw new Error("set_props before load");
        const props = JSON.parse(propsJson);
        state.props = props;
        state.view.props = props;
        if (state.view.update) await state.view.update(props);
        state.dirty = true;
        return await rerenderIfDirty();
      });
    },
    beginRender(){
      beginOp(async () => await rerenderIfDirty());
    },
    beginClose(){
      beginOp(async () => {
        if (state.view && state.view.close) await state.view.close(cx);
        return "null";
      });
    },
    dispose(){
      state.disposed = true;
      cancelViewWork(true);
      state.handlers = new Map();
    },
    opStatus(){
      const op = state.op;
      if (!op) return JSON.stringify({done:true, error:"no operation in progress", result:null});
      return JSON.stringify(op);
    },
    now(){ return state.now; },
    nextDue(){
      let best = null;
      for (const e of state.timers) if (best === null || e.due < best) best = e.due;
      return best;
    },
    // Fire the earliest timer due at or before targetMs; the clock
    // lands on its due time. Returns false when none is due.
    fireDue(targetMs){
      let best = null;
      for (const e of state.timers) {
        if (e.due <= targetMs && (best === null || e.due < best.due ||
            (e.due === best.due && e.seq < best.seq))) best = e;
      }
      if (!best) return false;
      if (best.due > state.now) state.now = best.due;
      if (best.resolve) {
        cancelEntry(best);
        if (best.task) best.task.entries.delete(best);
        best.resolve();
      } else if (best.repeat !== null && best.repeat !== undefined) {
        // Interval measured from the end of the handler, as upstream.
        try { best.handler(makeCx(best.task)); }
        catch (e) { state.errors.push("error in cx.timer.every handler: " + describe(e)); }
        if (!best.cancelled && !state.disposed) {
          best.due = state.now + best.repeat;
          best.seq = ++state.seq;
        } else {
          cancelEntry(best);
        }
      } else {
        cancelEntry(best);
        const task = best.task;
        try { best.handler(makeCx(task)); }
        catch (e) { state.errors.push("error in cx.timer.after handler: " + describe(e)); }
        if (task && !task.cancelled) finishTask(task);
      }
      return true;
    },
    advanceTo(targetMs){ if (targetMs > state.now) state.now = targetMs; },
    dirty(){ return state.dirty; },
    takeErrors(){
      const errors = state.errors;
      state.errors = [];
      return JSON.stringify(errors);
    },
    renders(){ return state.renders; },
  };
})();
"##;

const GPUI_KIT_MODULE: &str = "export const View = globalThis.__headless.View; export const div = globalThis.__headless.div;";
const GPUI_BASE_MODULE: &str = "export const v_flex = globalThis.__headless.v_flex; export const h_flex = globalThis.__headless.h_flex; export const Button = globalThis.__headless.Button;";
const HERDR_MODULE: &str = "export const theme = globalThis.__headless.theme;";

/// Mod root shared with the QuickJS resolver/loader. `None` means
/// relative imports error explicitly — there is no cwd fallback.
type SharedRoot = Rc<RefCell<Option<PathBuf>>>;

fn canonical_root(root: &Path) -> std::result::Result<PathBuf, String> {
    root.canonicalize()
        .map_err(|e| format!("mod root {} is not readable: {e}", root.display()))
}

/// Resolve a root-relative candidate to its canonical path, enforcing
/// containment inside the canonical root (symlink escape rejected).
fn contained_file(root: &Path, rel: &Path) -> std::result::Result<PathBuf, String> {
    let canon_root = canonical_root(root)?;
    let candidate = canon_root.join(rel);
    let canon = candidate
        .canonicalize()
        .map_err(|e| format!("module {} not found under mod root: {e}", rel.display()))?;
    if !canon.starts_with(&canon_root) {
        return Err(format!(
            "module {} resolves outside the mod root",
            rel.display()
        ));
    }
    if !canon.is_file() {
        return Err(format!("module {} is not a file", rel.display()));
    }
    Ok(canon)
}

/// Lexically normalize `base_dir/name` (both `/`-separated, root
/// relative). Returns `None` when it escapes the root lexically.
fn normalize_relative(base_dir: &str, name: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in base_dir.split('/').chain(name.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

struct Resolver {
    root: SharedRoot,
}
impl rquickjs::loader::Resolver for Resolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &rquickjs::Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        match name {
            "gpui-kit" | "gpui-base" | "herdr" => return Ok(name.to_string()),
            _ => {}
        }
        let err = |msg: String| rquickjs::Error::new_resolving_message(base, name, msg);
        if !(name.starts_with("./") || name.starts_with("../") || name == "." || name == "..") {
            return Err(err(format!(
                "unknown module \"{name}\" in headless runtime; available: \"gpui-kit\", \"gpui-base\", \"herdr\", or a relative import inside the mod root"
            )));
        }
        let root = self.root.borrow().clone().ok_or_else(|| {
            err(format!(
                "relative import \"{name}\" requires a mod root (HeadlessRuntime::with_mod_root); no cwd fallback"
            ))
        })?;
        let base_dir = match base.rfind('/') {
            Some(i) => &base[..i],
            None => "",
        };
        if matches!(base, "gpui-kit" | "gpui-base" | "herdr") {
            return Err(err(format!(
                "relative import \"{name}\" from built-in module \"{base}\" is not supported"
            )));
        }
        let rel = normalize_relative(base_dir, name).ok_or_else(|| {
            err(format!(
                "module \"{name}\" resolves outside the mod root"
            ))
        })?;
        // Upstream tries the exact path, then with a `.js` extension.
        let canon_root = canonical_root(&root).map_err(err)?;
        for candidate in [rel.clone(), format!("{rel}.js")] {
            if let Ok(canon) = contained_file(&root, Path::new(&candidate)) {
                let rel_path = canon
                    .strip_prefix(&canon_root)
                    .map_err(|_| err(format!("module \"{name}\" resolves outside the mod root")))?;
                let mut module_name = String::new();
                for part in rel_path.components() {
                    if let PathComponent::Normal(os) = part {
                        if !module_name.is_empty() {
                            module_name.push('/');
                        }
                        module_name.push_str(&os.to_string_lossy());
                    }
                }
                return Ok(module_name);
            }
        }
        // Distinguish escape from missing for an honest error.
        let joined = canon_root.join(&rel);
        if let Ok(canon) = joined.canonicalize() {
            if !canon.starts_with(&canon_root) {
                return Err(err(format!(
                    "module \"{name}\" resolves outside the mod root"
                )));
            }
        }
        Err(err(format!(
            "module \"{name}\" not found under mod root (tried \"{rel}\" and \"{rel}.js\")"
        )))
    }
}

struct Loader {
    root: SharedRoot,
}
impl rquickjs::loader::Loader for Loader {
    fn load<'js>(
        &mut self,
        ctx: &rquickjs::Ctx<'js>,
        name: &str,
        _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<rquickjs::Module<'js, rquickjs::module::Declared>> {
        let builtin = match name {
            "gpui-kit" => Some(GPUI_KIT_MODULE),
            "gpui-base" => Some(GPUI_BASE_MODULE),
            "herdr" => Some(HERDR_MODULE),
            _ => None,
        };
        if let Some(source) = builtin {
            return rquickjs::Module::declare(ctx.clone(), name, source);
        }
        let err = |msg: String| rquickjs::Error::new_loading_message(name, msg);
        let root = self
            .root
            .borrow()
            .clone()
            .ok_or_else(|| err("relative import requires a mod root".to_string()))?;
        let path = contained_file(&root, Path::new(name)).map_err(err)?;
        let meta = std::fs::metadata(&path)
            .map_err(|e| err(format!("module \"{name}\" metadata: {e}")))?;
        if meta.len() > MAX_SOURCE as u64 {
            return Err(err(format!(
                "module \"{name}\" exceeds {MAX_SOURCE} bytes"
            )));
        }
        let source = std::fs::read_to_string(&path)
            .map_err(|e| err(format!("module \"{name}\" is not readable UTF-8: {e}")))?;
        rquickjs::Module::declare(ctx.clone(), name, source)
    }
}

/// Host context seam: what the adapter supplies instead of GPUI
/// `Window`/`App`. Today: identity + callback retirement hook.
#[derive(Clone, Default)]
pub struct HeadlessHost {
    pub name: String,
}

/// One headless mod runtime: QuickJS + spec/snapshot + callbacks.
pub struct HeadlessRuntime {
    // Context before runtime: drop order matters to QuickJS.
    context: rquickjs::Context,
    runtime: rquickjs::Runtime,
    deadline: Rc<Cell<Option<Instant>>>,
    root: SharedRoot,
    generation: u64,
    callbacks: HashMap<String, CallbackId>,
    next_callback: CallbackId,
    retired: Rc<Cell<u64>>,
    snapshot: Option<RenderSnapshot>,
    disposed: bool,
    pub host: HeadlessHost,
}

impl HeadlessRuntime {
    pub fn new(host: HeadlessHost) -> Result<Self> {
        let runtime = rquickjs::Runtime::new().map_err(|e| anyhow!("quickjs runtime: {e}"))?;
        runtime.set_memory_limit(JS_MEMORY_LIMIT);
        runtime.set_max_stack_size(JS_STACK_LIMIT);
        let deadline = Rc::new(Cell::new(None));
        let handler_deadline = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            handler_deadline
                .get()
                .map(|d| Instant::now() >= d)
                .unwrap_or(false)
        })));
        let root: SharedRoot = Rc::new(RefCell::new(None));
        runtime.set_loader(
            Resolver { root: root.clone() },
            Loader { root: root.clone() },
        );
        let context =
            rquickjs::Context::full(&runtime).map_err(|e| anyhow!("quickjs context: {e}"))?;
        context
            .with(|ctx| quickjs_jit_stdlib::init(&ctx))
            .map_err(|e| anyhow!("quickjs stdlib init: {e}"))?;
        let this = Self {
            context,
            runtime,
            deadline,
            root,
            generation: 0,
            callbacks: HashMap::new(),
            next_callback: 1,
            retired: Rc::new(Cell::new(0)),
            snapshot: None,
            disposed: false,
            host,
        };
        this.set_deadline(LOAD_BUDGET);
        this.eval_unit(PRELUDE)?;
        Ok(this)
    }

    /// Supply the mod root relative imports resolve inside. Additive:
    /// existing construction without a root keeps working, and
    /// relative imports then error explicitly.
    pub fn with_mod_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.set_mod_root(root);
        self
    }

    pub fn set_mod_root(&mut self, root: impl Into<PathBuf>) {
        *self.root.borrow_mut() = Some(root.into());
    }

    fn set_deadline(&self, budget: Duration) {
        self.deadline.set(Some(Instant::now() + budget));
    }

    fn eval_unit(&self, code: &str) -> Result<()> {
        self.context.with(|ctx| {
            ctx.eval::<(), _>(code)
                .catch(&ctx)
                .map_err(|e| anyhow!("headless JS error: {e}"))
        })
    }

    fn eval_string(&self, code: &str) -> Result<String> {
        self.context.with(|ctx| {
            ctx.eval::<String, _>(code)
                .catch(&ctx)
                .map_err(|e| anyhow!("headless JS error: {e}"))
        })
    }

    fn pump_jobs(&self) -> Result<()> {
        for _ in 0..MAX_JOBS {
            match self.runtime.execute_pending_job() {
                Ok(true) => {}
                Ok(false) => return Ok(()),
                Err(e) => bail!("headless JS job error: {e:?}"),
            }
        }
        bail!("headless JS job budget exceeded ({MAX_JOBS})")
    }

    fn check_live(&self) -> Result<()> {
        if self.disposed {
            bail!("headless runtime is disposed");
        }
        Ok(())
    }

    /// Drive the JS operation started by a `begin*` prelude call to
    /// settlement. Virtual time advances through due timers only as
    /// far as the operation needs, capped by `budget` of virtual
    /// time; the wall-clock interrupt deadline applies throughout.
    fn drive_op(&self, budget: Duration) -> Result<String> {
        let budget_ms = budget.as_secs_f64() * 1000.0;
        let mut virtual_used = 0.0f64;
        for _ in 0..MAX_TIMER_FIRINGS {
            self.pump_jobs()?;
            let status: Json =
                serde_json::from_str(&self.eval_string("globalThis.__headless.opStatus()")?)?;
            if status["done"] == Json::Bool(true) {
                if let Some(error) = status["error"].as_str() {
                    bail!("headless JS error: {error}");
                }
                return Ok(status["result"].as_str().unwrap_or("null").to_string());
            }
            let now: f64 = self
                .eval_string("String(globalThis.__headless.now())")?
                .parse()
                .map_err(|_| anyhow!("headless clock read failed"))?;
            let next = self.eval_string(
                "(() => { const d = globalThis.__headless.nextDue(); return d === null ? '' : String(d); })()",
            )?;
            if next.is_empty() {
                bail!(
                    "async operation did not settle in headless runtime (no timers pending; awaited promise never resolves)"
                );
            }
            let due: f64 = next
                .parse()
                .map_err(|_| anyhow!("headless timer read failed"))?;
            let step = (due - now).max(0.0);
            if virtual_used + step > budget_ms {
                bail!(
                    "async operation exceeded its {budget_ms:.0}ms virtual-time budget in headless runtime"
                );
            }
            virtual_used += step;
            self.eval_unit(&format!("globalThis.__headless.fireDue({due})"))?;
        }
        bail!("headless timer firing budget exceeded ({MAX_TIMER_FIRINGS})")
    }

    fn take_task_errors(&self) -> Result<Vec<String>> {
        let raw = self.eval_string("globalThis.__headless.takeErrors()")?;
        let errors: Vec<String> = serde_json::from_str(&raw)?;
        Ok(errors)
    }

    /// Load a mod module source and render its first snapshot.
    /// Props are `{}`; see [`Self::load_with_props`].
    pub fn load(&mut self, name: &str, source: &str) -> Result<RenderSnapshot> {
        self.load_with_props(name, source, &Json::Object(Default::default()))
    }

    /// Load with real props, delivered to `init(props, cx)` as
    /// upstream delivers them. `name` is the entry module name; with
    /// a mod root set it should be root-relative (`"main.js"`) so
    /// relative imports resolve against it.
    pub fn load_with_props(
        &mut self,
        name: &str,
        source: &str,
        props: &Json,
    ) -> Result<RenderSnapshot> {
        self.check_live()?;
        if !props.is_object() {
            bail!("props must be a JSON object");
        }
        if source.len() > MAX_SOURCE {
            bail!("mod source exceeds {MAX_SOURCE} bytes");
        }
        self.set_deadline(LOAD_BUDGET);
        self.context.with(|ctx| -> Result<()> {
            let module = rquickjs::Module::declare(ctx.clone(), name, source)
                .catch(&ctx)
                .map_err(|e| anyhow!("headless JS error: {e}"))?;
            let (module, promise) = module
                .eval()
                .catch(&ctx)
                .map_err(|e| anyhow!("headless JS error: {e}"))?;
            let ns = module
                .namespace()
                .catch(&ctx)
                .map_err(|e| anyhow!("headless JS error: {e}"))?;
            ctx.globals()
                .set("__headless_ns", ns)
                .catch(&ctx)
                .map_err(|e| anyhow!("headless JS error: {e}"))?;
            ctx.globals()
                .set("__headless_promise", promise)
                .catch(&ctx)
                .map_err(|e| anyhow!("headless JS error: {e}"))?;
            ctx.eval::<(), _>(
                "globalThis.__headless_module = {done:false,error:null};\
                 globalThis.__headless_promise.then(\
                   () => { globalThis.__headless_module.done = true; },\
                   (e) => { globalThis.__headless_module.done = true;\
                            globalThis.__headless_module.error = String(e) + ((e && e.stack) ? '\\n' + e.stack : ''); });",
            )
            .catch(&ctx)
            .map_err(|e| anyhow!("headless JS error: {e}"))?;
            Ok(())
        })?;
        // Module evaluation may itself await (top-level await /
        // relative imports); drive it like any other operation.
        let mut virtual_used = 0.0f64;
        loop {
            self.pump_jobs()?;
            let status = self.eval_string(
                "JSON.stringify({done:globalThis.__headless_module.done,error:globalThis.__headless_module.error})",
            )?;
            let status: Json = serde_json::from_str(&status)?;
            if status["done"] == Json::Bool(true) {
                if let Some(error) = status["error"].as_str() {
                    bail!("headless JS error: {error}");
                }
                break;
            }
            let now: f64 = self
                .eval_string("String(globalThis.__headless.now())")?
                .parse()
                .map_err(|_| anyhow!("headless clock read failed"))?;
            let next = self.eval_string(
                "(() => { const d = globalThis.__headless.nextDue(); return d === null ? '' : String(d); })()",
            )?;
            if next.is_empty() {
                bail!("async module load did not settle in headless runtime");
            }
            let due: f64 = next
                .parse()
                .map_err(|_| anyhow!("headless timer read failed"))?;
            let step = (due - now).max(0.0);
            if virtual_used + step > LOAD_BUDGET.as_secs_f64() * 1000.0 {
                bail!("async module load exceeded its virtual-time budget in headless runtime");
            }
            virtual_used += step;
            self.eval_unit(&format!("globalThis.__headless.fireDue({due})"))?;
        }
        let props_json = serde_json::to_string(&serde_json::to_string(props)?)?;
        self.eval_unit(&format!(
            "globalThis.__headless.beginMount(globalThis.__headless_ns.default, {props_json})"
        ))?;
        let tree_json = self.drive_op(LOAD_BUDGET)?;
        self.freeze(tree_json)
    }

    /// Dispatch a click to the current generation's handler. Async
    /// handlers are awaited within the click budget (see module
    /// docs for the divergence note).
    pub fn click(&mut self, button_id: &str) -> Result<RenderSnapshot> {
        self.check_live()?;
        if !self.callbacks.contains_key(button_id) {
            bail!(
                "no handler {button_id:?} in generation {}",
                self.generation
            );
        }
        self.set_deadline(CLICK_BUDGET);
        let id_json = serde_json::to_string(button_id)?;
        self.eval_unit(&format!("globalThis.__headless.beginClick({id_json})"))?;
        let out = self.drive_op(CLICK_BUDGET)?;
        self.freeze_rerender(&out)
    }

    /// Deliver new props: `update(props)` if the view defines it,
    /// then re-render. Upstream gives this channel to retained
    /// nested views; the root-view host channel here is an extension
    /// for the adapter.
    pub fn set_props(&mut self, props: &Json) -> Result<RenderSnapshot> {
        self.check_live()?;
        if !props.is_object() {
            bail!("props must be a JSON object");
        }
        self.set_deadline(CLICK_BUDGET);
        let props_json = serde_json::to_string(&serde_json::to_string(props)?)?;
        self.eval_unit(&format!(
            "globalThis.__headless.beginSetProps({props_json})"
        ))?;
        let out = self.drive_op(CLICK_BUDGET)?;
        self.freeze_rerender(&out)
    }

    /// Advance the virtual clock by `advance`, firing due timers and
    /// pumping tasks. Returns the new snapshot when a task/timer
    /// notified and the view re-rendered, `None` otherwise. Spawned
    /// task failures surface here as errors.
    pub fn poll(&mut self, advance: Duration) -> Result<Option<RenderSnapshot>> {
        self.check_live()?;
        self.set_deadline(CLICK_BUDGET);
        let now: f64 = self
            .eval_string("String(globalThis.__headless.now())")?
            .parse()
            .map_err(|_| anyhow!("headless clock read failed"))?;
        let target = now + advance.as_secs_f64() * 1000.0;
        for _ in 0..MAX_TIMER_FIRINGS {
            self.pump_jobs()?;
            let fired = self.eval_string(&format!(
                "String(globalThis.__headless.fireDue({target}))"
            ))?;
            if fired != "true" {
                break;
            }
        }
        self.eval_unit(&format!("globalThis.__headless.advanceTo({target})"))?;
        self.pump_jobs()?;
        let errors = self.take_task_errors()?;
        let dirty = self.eval_string("String(globalThis.__headless.dirty())")? == "true";
        let snapshot = if dirty {
            self.eval_unit("globalThis.__headless.beginRender()")?;
            let out = self.drive_op(CLICK_BUDGET)?;
            Some(self.freeze_rerender(&out)?)
        } else {
            None
        };
        if !errors.is_empty() {
            bail!("headless task error: {}", errors.join("\n"));
        }
        Ok(snapshot)
    }

    /// Virtual time until the next timer is due, if any. The adapter
    /// uses this to schedule its next `poll`.
    pub fn next_timer_in(&mut self) -> Result<Option<Duration>> {
        let next = self.eval_string(
            "(() => { const d = globalThis.__headless.nextDue(); return d === null ? '' : String(d - globalThis.__headless.now()); })()",
        )?;
        if next.is_empty() {
            return Ok(None);
        }
        let ms: f64 = next
            .parse()
            .map_err(|_| anyhow!("headless timer read failed"))?;
        Ok(Some(Duration::from_secs_f64((ms / 1000.0).max(0.0))))
    }

    /// Current virtual clock reading.
    pub fn virtual_now(&mut self) -> Result<Duration> {
        let ms: f64 = self
            .eval_string("String(globalThis.__headless.now())")?
            .parse()
            .map_err(|_| anyhow!("headless clock read failed"))?;
        Ok(Duration::from_secs_f64((ms / 1000.0).max(0.0)))
    }

    /// Close the view (`close(cx)` if defined, awaited within the
    /// click budget, as upstream awaits it at host close), then
    /// cancel every task/timer. Nothing fires after dispose; later
    /// `load`/`click`/`poll`/`set_props` error explicitly.
    pub fn dispose(&mut self) -> Result<()> {
        if self.disposed {
            return Ok(());
        }
        self.set_deadline(CLICK_BUDGET);
        let close_result = (|| -> Result<()> {
            if self.snapshot.is_none() {
                return Ok(());
            }
            self.eval_unit("globalThis.__headless.beginClose()")?;
            self.drive_op(CLICK_BUDGET)?;
            Ok(())
        })();
        self.disposed = true;
        let _ = self.eval_unit("globalThis.__headless.dispose()");
        close_result
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    fn freeze_rerender(&mut self, out: &str) -> Result<RenderSnapshot> {
        let out: Json = serde_json::from_str(out)?;
        if out["rerendered"] != Json::Bool(true) {
            return self
                .snapshot
                .clone()
                .ok_or_else(|| anyhow!("rerender before load"));
        }
        let tree_json = serde_json::to_string(&out["tree"])?;
        self.freeze(tree_json)
    }

    pub fn snapshot(&self) -> Option<RenderSnapshot> {
        self.snapshot.clone()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn retired_generations(&self) -> u64 {
        self.retired.get()
    }

    pub fn renders(&self) -> Result<u32> {
        self.set_deadline(CLICK_BUDGET);
        Ok(self
            .eval_string("String(globalThis.__headless.renders())")?
            .parse()?)
    }

    fn freeze(&mut self, tree_json: String) -> Result<RenderSnapshot> {
        if tree_json.len() > MAX_TREE_JSON {
            bail!("render tree exceeds {MAX_TREE_JSON} bytes");
        }
        let tree: Json = serde_json::from_str(&tree_json)?;
        let mut arena = SpecArena::new();
        let mut callbacks = HashMap::new();
        let root = self.record(&mut arena, &tree, &mut callbacks)?;
        self.generation += 1;
        let generation = self.generation;
        let retired = self.retired.clone();
        let snapshot = RenderSnapshot::new_headless(
            generation,
            root,
            arena,
            Some(Rc::new(move |_gen| retired.set(retired.get() + 1))),
        );
        self.callbacks = callbacks;
        self.snapshot = Some(snapshot.clone());
        Ok(snapshot)
    }

    fn record(
        &mut self,
        arena: &mut SpecArena,
        node: &Json,
        callbacks: &mut HashMap<String, CallbackId>,
    ) -> Result<SpecId> {
        let kind = node["kind"]
            .as_str()
            .ok_or_else(|| anyhow!("render node missing kind"))?;
        let component = match kind {
            "div" => Component::Div,
            "v_flex" => Component::VFlex,
            "h_flex" => Component::HFlex,
            "text" => Component::Text(
                node["text"].as_str().unwrap_or_default().to_string(),
            ),
            "Button" => Component::Button(
                node["id"]
                    .as_str()
                    .ok_or_else(|| anyhow!("Button node missing id"))?
                    .to_string(),
            ),
            other => bail!("unsupported element kind {other:?} in headless runtime"),
        };
        let id = arena.push(component);
        if let Some(props) = node["props"].as_object() {
            for (name, value) in props {
                let bridged = match value {
                    Json::Number(n) => Bridged::Number(n.as_f64().unwrap_or_default()),
                    Json::String(s) => Bridged::Str(s.clone()),
                    Json::Bool(b) => Bridged::Bool(*b),
                    Json::Object(_) => Bridged::Str(value.to_string()),
                    _ => bail!("unsupported prop {name:?} value in headless runtime"),
                };
                // Method names are a closed set from the prelude;
                // leak is bounded by that set, matching SpecOp's
                // &'static str contract.
                let name: &'static str = match name.as_str() {
                    "p" => "p",
                    "px" => "px",
                    "py" => "py",
                    "gap" => "gap",
                    "size" => "size",
                    "text_size" => "text_size",
                    "rounded" => "rounded",
                    "bg" => "bg",
                    "text_color" => "text_color",
                    "font_semibold" => "font_semibold",
                    "flex_1" => "flex_1",
                    "flex_none" => "flex_none",
                    "truncate" => "truncate",
                    "items_center" => "items_center",
                    "cursor_pointer" => "cursor_pointer",
                    "hover" => "hover",
                    other => bail!("unsupported prop {other:?} in headless runtime"),
                };
                let mut args = SmallVec::new();
                args.push(bridged);
                arena
                    .push_op(id, SpecOp::ParamStyle(name, args))
                    .map_err(|e| anyhow!("spec record: {e:?}"))?;
            }
        }
        if let Some(button_id) = node["on_click"].as_str() {
            let callback = self.next_callback;
            self.next_callback += 1;
            callbacks.insert(button_id.to_string(), callback);
            arena
                .push_op(id, SpecOp::Callback("on_click", callback))
                .map_err(|e| anyhow!("spec record: {e:?}"))?;
        }
        if let Some(children) = node["children"].as_array() {
            for child in children {
                let child_id = self.record(arena, child, callbacks)?;
                arena
                    .attach(id, child_id)
                    .map_err(|e| anyhow!("spec attach: {e:?}"))?;
            }
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COUNTER: &str = include_str!("../../../mods/example-counter/mod.js");

    fn err_of<T>(r: Result<T>) -> String {
        match r {
            Ok(_) => panic!("expected error"),
            Err(e) => e.to_string(),
        }
    }

    fn runtime() -> HeadlessRuntime {
        HeadlessRuntime::new(HeadlessHost::default()).unwrap()
    }

    fn temp_mod(files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "hr-headless-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for (rel, contents) in files {
            let path = dir.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, contents).unwrap();
        }
        dir
    }

    #[test]
    fn counter_mod_renders_and_clicks_headless() {
        let mut rt = runtime();
        let snap = rt.load("example-counter/mod.js", COUNTER).unwrap();
        let tree = snap.debug_tree();
        assert!(tree.contains("counter"), "{tree}");
        assert!(tree.contains("0 click(s) this session"), "{tree}");
        let snap = rt.click("counter-inc").unwrap();
        assert!(snap.debug_tree().contains("1 click(s) this session"));
        let snap = rt.click("counter-inc").unwrap();
        assert!(snap.debug_tree().contains("2 click(s) this session"));
        let snap = rt.click("counter-reset").unwrap();
        let tree = snap.debug_tree();
        assert!(tree.contains("3 click(s) this session"), "{tree}");
        assert_eq!(rt.generation(), 4);
    }

    #[test]
    fn unknown_module_and_stale_click_error_honestly() {
        let mut rt = runtime();
        let err = err_of(rt
            .load("bad.js", "import { x } from \"nope\"; export default class V {}"));
        assert!(err.contains("unknown module"), "{err}");
        let mut rt = runtime();
        rt.load("example-counter/mod.js", COUNTER).unwrap();
        assert!(err_of(rt.click("nope")).contains("no handler"));
    }

    #[test]
    fn relative_import_diamond_shares_one_module_instance() {
        let root = temp_mod(&[
            ("shared.js", "export const state = { evals: 0 }; state.evals++;"),
            ("a.js", "import { state } from \"./shared.js\"; export const a = state;"),
            ("b.js", "import { state } from \"./shared\"; export const b = state;"),
        ]);
        let mut rt = runtime().with_mod_root(&root);
        let snap = rt
            .load(
                "main.js",
                r#"
                import { View, div } from "gpui-kit";
                import { a } from "./a.js";
                import { b } from "./b.js";
                export default class V extends View {
                  render() { return div().child("evals=" + a.evals + " same=" + (a === b)); }
                }
                "#,
            )
            .unwrap();
        assert!(snap.debug_tree().contains("evals=1 same=true"), "{}", snap.debug_tree());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn relative_import_escape_and_symlink_escape_rejected() {
        let root = temp_mod(&[("main.js", "")]);
        let outside = temp_mod(&[("secret.js", "export const x = 1;")]);
        let mut rt = runtime().with_mod_root(&root);
        let err = err_of(rt
            .load(
                "main.js",
                "import { x } from \"../secret.js\"; import { View, div } from \"gpui-kit\"; export default class V extends View { render() { return div().child(String(x)); } }",
            ));
        assert!(err.contains("outside the mod root"), "{err}");

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("secret.js"), root.join("link.js")).unwrap();
            let mut rt = runtime().with_mod_root(&root);
            let err = err_of(rt
                .load(
                    "main.js",
                    "import { x } from \"./link.js\"; import { View, div } from \"gpui-kit\"; export default class V extends View { render() { return div().child(String(x)); } }",
                ));
            assert!(err.contains("outside the mod root"), "{err}");
        }
        std::fs::remove_dir_all(root).ok();
        std::fs::remove_dir_all(outside).ok();
    }

    #[test]
    fn relative_import_without_mod_root_errors_no_cwd_fallback() {
        let mut rt = runtime();
        let err = err_of(rt
            .load(
                "main.js",
                "import { x } from \"./helper.js\"; import { View, div } from \"gpui-kit\"; export default class V extends View { render() { return div().child(String(x)); } }",
            ));
        assert!(err.contains("requires a mod root"), "{err}");
    }

    #[test]
    fn circular_relative_imports_work() {
        let root = temp_mod(&[
            ("a.js", "import { b } from \"./b.js\"; export const a = () => \"a\"; export const via = () => b();"),
            ("b.js", "import { a } from \"./a.js\"; export const b = () => \"b\" + a();"),
        ]);
        let mut rt = runtime().with_mod_root(&root);
        let snap = rt
            .load(
                "main.js",
                r#"
                import { View, div } from "gpui-kit";
                import { via } from "./a.js";
                export default class V extends View {
                  render() { return div().child(via()); }
                }
                "#,
            )
            .unwrap();
        assert!(snap.debug_tree().contains("ba"), "{}", snap.debug_tree());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn props_delivered_to_init_and_update() {
        let mut rt = runtime();
        let snap = rt
            .load_with_props(
                "main.js",
                r#"
                import { View, div } from "gpui-kit";
                export default class V extends View {
                  constructor(props) { super(props); this.ctorProps = props; }
                  init(props, cx) { this.label = props.label; }
                  update(props) { this.label = props.label + "!"; }
                  render() { return div().child(this.label + " ctor=" + String(this.ctorProps)); }
                }
                "#,
                &serde_json::json!({"label": "hello"}),
            )
            .unwrap();
        // Upstream host creation constructs with no arguments.
        assert!(snap.debug_tree().contains("hello ctor=undefined"), "{}", snap.debug_tree());
        let snap = rt.set_props(&serde_json::json!({"label": "bye"})).unwrap();
        assert!(snap.debug_tree().contains("bye!"), "{}", snap.debug_tree());
    }

    #[test]
    fn async_init_render_and_handler_settle() {
        let mut rt = runtime();
        let snap = rt
            .load(
                "main.js",
                r#"
                import { View, div } from "gpui-kit";
                import { Button } from "gpui-base";
                export default class V extends View {
                  async init(props, cx) { await cx.sleep(30); this.n = 1; }
                  async render(cx) {
                    await cx.sleep(10);
                    return div().child("n=" + this.n)
                      .child(Button.new("inc").on_click(async (e, cx) => {
                        await cx.sleep(20);
                        this.n++;
                        cx.notify();
                      }).child("inc"));
                  }
                }
                "#,
            )
            .unwrap();
        assert!(snap.debug_tree().contains("n=1"), "{}", snap.debug_tree());
        let snap = rt.click("inc").unwrap();
        assert!(snap.debug_tree().contains("n=2"), "{}", snap.debug_tree());
    }

    #[test]
    fn async_rejection_surfaces_as_error() {
        let mut rt = runtime();
        let err = err_of(rt
            .load(
                "main.js",
                r#"
                import { View, div } from "gpui-kit";
                export default class V extends View {
                  async init(props, cx) { await cx.sleep(5); throw new Error("init boom"); }
                  render() { return div().child("x"); }
                }
                "#,
            ));
        assert!(err.contains("init boom"), "{err}");
    }

    #[test]
    fn async_budget_exceeded_errors() {
        let mut rt = runtime();
        let err = err_of(rt
            .load(
                "main.js",
                r#"
                import { View, div } from "gpui-kit";
                export default class V extends View {
                  async init(props, cx) { await cx.sleep(60000); }
                  render() { return div().child("x"); }
                }
                "#,
            ));
        assert!(err.contains("virtual-time budget"), "{err}");
    }

    #[test]
    fn spawn_sleep_and_timer_rerender_via_poll() {
        let mut rt = runtime();
        let snap = rt
            .load(
                "main.js",
                r#"
                import { View, div } from "gpui-kit";
                export default class V extends View {
                  init(props, cx) {
                    this.msg = "waiting";
                    this.ticks = 0;
                    cx.spawn(async (cx) => {
                      await cx.sleep(100);
                      this.msg = "awake";
                      cx.notify();
                    });
                    this.timer = cx.timer.every(50, (cx) => {
                      this.ticks++;
                      if (this.ticks >= 2) this.timer.cancel();
                      cx.notify();
                    });
                  }
                  render() { return div().child(this.msg + " ticks=" + this.ticks); }
                }
                "#,
            )
            .unwrap();
        assert!(snap.debug_tree().contains("waiting ticks=0"), "{}", snap.debug_tree());
        assert_eq!(rt.next_timer_in().unwrap(), Some(Duration::from_millis(50)));
        let snap = rt.poll(Duration::from_millis(50)).unwrap().expect("timer rerender");
        assert!(snap.debug_tree().contains("waiting ticks=1"), "{}", snap.debug_tree());
        let snap = rt.poll(Duration::from_millis(50)).unwrap().expect("spawn rerender");
        assert!(snap.debug_tree().contains("awake ticks=2"), "{}", snap.debug_tree());
        assert_eq!(rt.next_timer_in().unwrap(), None);
        assert!(rt.poll(Duration::from_millis(500)).unwrap().is_none());
    }

    #[test]
    fn spawn_rejection_surfaces_on_poll() {
        let mut rt = runtime();
        rt.load(
            "main.js",
            r#"
            import { View, div } from "gpui-kit";
            export default class V extends View {
              init(props, cx) {
                cx.spawn(async (cx) => { await cx.sleep(10); throw new Error("task boom"); });
              }
              render() { return div().child("x"); }
            }
            "#,
        )
        .unwrap();
        let err = err_of(rt.poll(Duration::from_millis(10)));
        assert!(err.contains("task boom"), "{err}");
    }

    #[test]
    fn cancellation_and_dispose_stop_timers() {
        let mut rt = runtime();
        rt.load(
            "main.js",
            r#"
            import { View, div } from "gpui-kit";
            import { Button } from "gpui-base";
            export default class V extends View {
              init(props, cx) {
                this.n = 0;
                this.task = cx.spawn(async (cx) => {
                  await cx.sleep(100);
                  this.n = 99;
                  cx.notify();
                });
                this.timer = cx.timer.after(100, (cx) => { this.n = 55; cx.notify(); });
              }
              render(cx) {
                return div().child("n=" + this.n + " done=" + this.task.is_done())
                  .child(Button.new("cancel").on_click((e, cx) => {
                    this.task.cancel();
                    this.timer.cancel();
                    cx.notify();
                  }).child("cancel"));
              }
            }
            "#,
        )
        .unwrap();
        let snap = rt.click("cancel").unwrap();
        assert!(snap.debug_tree().contains("n=0 done=true"), "{}", snap.debug_tree());
        assert!(rt.poll(Duration::from_millis(500)).unwrap().is_none());
        rt.dispose().unwrap();
        assert!(rt.is_disposed());
        assert!(rt.poll(Duration::from_millis(1)).is_err());
        assert!(rt.click("cancel").is_err());
        rt.dispose().unwrap();
    }

    #[test]
    fn dispose_calls_close_and_nothing_fires_after() {
        let mut rt = runtime();
        rt.load(
            "main.js",
            r#"
            import { View, div } from "gpui-kit";
            export default class V extends View {
              init(props, cx) {
                cx.timer.after(100, (cx) => cx.notify());
              }
              async close(cx) { await cx.sleep(10); }
              render() { return div().child("x"); }
            }
            "#,
        )
        .unwrap();
        rt.dispose().unwrap();
        assert_eq!(rt.next_timer_in().unwrap(), None);
    }
}
