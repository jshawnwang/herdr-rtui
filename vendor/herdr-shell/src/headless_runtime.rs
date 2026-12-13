//! Headless QuickJS runtime seam (refs #193 PR2).
//!
//! This is the first runtime slice that runs a real herdr-app-style
//! mod without GPUI: QuickJS loads the module, a `View` subclass
//! renders through a small explicit builder surface, and the result
//! is recorded into the upstream semantic [`SpecArena`] and frozen
//! as a [`RenderSnapshot`]. Click dispatch goes through the
//! snapshot generation's callback table; `cx.notify()` re-renders.
//!
//! Honest scope: only the builder/theme surface implemented in the
//! prelude below exists. Unknown modules, exports, methods, theme
//! tokens, async render/init/handlers, and stale callback ids are
//! errors, never silent no-ops. Engine/materialize/typings remain
//! cfg'd out; this seam is where they attach next.

use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail, Result};
use rquickjs::CatchResultExt;
use serde_json::Value as Json;
use smallvec::SmallVec;

use crate::{
    snapshot::RenderSnapshot,
    spec::{CallbackId, Component, SpecArena, SpecId, SpecOp},
    value::Bridged,
};

const LOAD_BUDGET: Duration = Duration::from_millis(1000);
const CLICK_BUDGET: Duration = Duration::from_millis(250);
const MAX_JOBS: usize = 1000;
const JS_MEMORY_LIMIT: usize = 64 * 1024 * 1024;
const JS_STACK_LIMIT: usize = 1024 * 1024;
const MAX_SOURCE: usize = 1024 * 1024;
const MAX_TREE_JSON: usize = 4 * 1024 * 1024;

const PRELUDE: &str = r##"
globalThis.__headless = (() => {
  const state = { view: null, dirty: false, handlers: new Map(), pending: null, renders: 0 };
  const cx = { notify() { state.dirty = true; } };
  const themeTokens = Object.freeze({
    background: "#101216", raised: "#1c1f26", foreground: "#e6e8ee",
    muted: "#9aa3b2", accent: "#7cc7ff", blocked: "#ff7a7a",
    working: "#ffd479", hover: "#262b36", border: "#2c313c",
  });
  function theme() { return themeTokens; }
  function needNumber(name, v) {
    if (typeof v !== "number" || !Number.isFinite(v)) throw new TypeError(name + " expects a finite number");
    return v;
  }
  function needColor(name, v) {
    if (typeof v !== "string" || !/^#[0-9a-fA-F]{3,8}$/.test(v)) throw new TypeError(name + " expects a #hex color (theme token missing?)");
    return v;
  }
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
  function renderOnce(){
    state.renders++;
    const tree = state.view.render(cx);
    if (tree && typeof tree.then === "function") throw new Error("async render unsupported in headless runtime");
    if (!(tree instanceof El)) throw new TypeError("render(cx) must return an element");
    const pending = new Map();
    collectHandlers(tree, pending);
    const json = JSON.stringify(tree);
    state.pending = pending;
    return json;
  }
  return {
    View, div, v_flex, h_flex, Button, theme,
    mount(DefaultExport){
      if (typeof DefaultExport !== "function" || !(DefaultExport.prototype instanceof View))
        throw new Error("headless runtime expects a default-exported View subclass");
      state.view = new DefaultExport({});
      if (state.view.init) {
        const r = state.view.init({}, cx);
        if (r && typeof r.then === "function") throw new Error("async init unsupported in headless runtime");
      }
      state.dirty = false;
      const json = renderOnce();
      state.handlers = state.pending; state.pending = null;
      return json;
    },
    click(id){
      const fn = state.handlers.get(id);
      if (!fn) throw new Error("no handler " + JSON.stringify(id) + " in current generation");
      state.dirty = false;
      const event = {click_count:1, modifiers:{shift:false,control:false,alt:false,platform:false,function:false}};
      const r = fn(event, cx);
      if (r && typeof r.then === "function") throw new Error("async handler unsupported in headless runtime");
      if (!state.dirty) return JSON.stringify({rerendered:false});
      let json = null;
      for (let i = 0; i < 8 && state.dirty; i++) {
        state.dirty = false;
        json = renderOnce();
      }
      if (state.dirty) throw new Error("notify loop exceeded 8 renders");
      state.handlers = state.pending; state.pending = null;
      return JSON.stringify({rerendered:true, tree:JSON.parse(json)});
    },
    renders(){ return state.renders; },
  };
})();
"##;

const GPUI_KIT_MODULE: &str = "export const View = globalThis.__headless.View; export const div = globalThis.__headless.div;";
const GPUI_BASE_MODULE: &str = "export const v_flex = globalThis.__headless.v_flex; export const h_flex = globalThis.__headless.h_flex; export const Button = globalThis.__headless.Button;";
const HERDR_MODULE: &str = "export const theme = globalThis.__headless.theme;";

struct Resolver;
impl rquickjs::loader::Resolver for Resolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &rquickjs::Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        match name {
            "gpui-kit" | "gpui-base" | "herdr" => Ok(name.to_string()),
            _ => Err(rquickjs::Error::new_resolving_message(
                base,
                name,
                format!(
                    "unknown module \"{name}\" in headless runtime; available: \"gpui-kit\", \"gpui-base\", \"herdr\" (relative imports unsupported in this seam)"
                ),
            )),
        }
    }
}

struct Loader;
impl rquickjs::loader::Loader for Loader {
    fn load<'js>(
        &mut self,
        ctx: &rquickjs::Ctx<'js>,
        name: &str,
        _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<rquickjs::Module<'js, rquickjs::module::Declared>> {
        let source = match name {
            "gpui-kit" => GPUI_KIT_MODULE,
            "gpui-base" => GPUI_BASE_MODULE,
            "herdr" => HERDR_MODULE,
            _ => {
                return Err(rquickjs::Error::new_loading_message(
                    name,
                    "unknown module in headless runtime",
                ))
            }
        };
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
    generation: u64,
    callbacks: HashMap<String, CallbackId>,
    next_callback: CallbackId,
    retired: Rc<Cell<u64>>,
    snapshot: Option<RenderSnapshot>,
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
        runtime.set_loader(Resolver, Loader);
        let context =
            rquickjs::Context::full(&runtime).map_err(|e| anyhow!("quickjs context: {e}"))?;
        context
            .with(|ctx| quickjs_jit_stdlib::init(&ctx))
            .map_err(|e| anyhow!("quickjs stdlib init: {e}"))?;
        let this = Self {
            context,
            runtime,
            deadline,
            generation: 0,
            callbacks: HashMap::new(),
            next_callback: 1,
            retired: Rc::new(Cell::new(0)),
            snapshot: None,
            host,
        };
        this.set_deadline(LOAD_BUDGET);
        this.eval_unit(PRELUDE)?;
        Ok(this)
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

    /// Load a mod module source and render its first snapshot.
    pub fn load(&mut self, name: &str, source: &str) -> Result<RenderSnapshot> {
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
        self.pump_jobs()?;
        let status = self.eval_string(
            "JSON.stringify({done:globalThis.__headless_module.done,error:globalThis.__headless_module.error})",
        )?;
        let status: Json = serde_json::from_str(&status)?;
        if status["done"] != Json::Bool(true) {
            bail!("async module load unsupported in headless runtime");
        }
        if let Some(error) = status["error"].as_str() {
            bail!("headless JS error: {error}");
        }
        let tree_json = self.eval_string(
            "globalThis.__headless.mount(globalThis.__headless_ns.default)",
        )?;
        self.freeze(tree_json)
    }

    /// Dispatch a click to the current generation's handler.
    pub fn click(&mut self, button_id: &str) -> Result<RenderSnapshot> {
        if !self.callbacks.contains_key(button_id) {
            bail!(
                "no handler {button_id:?} in generation {}",
                self.generation
            );
        }
        self.set_deadline(CLICK_BUDGET);
        let id_json = serde_json::to_string(button_id)?;
        let out = self.eval_string(&format!("globalThis.__headless.click({id_json})"))?;
        self.pump_jobs()?;
        let out: Json = serde_json::from_str(&out)?;
        if out["rerendered"] != Json::Bool(true) {
            return self
                .snapshot
                .clone()
                .ok_or_else(|| anyhow!("click before load"));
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

    #[test]
    fn counter_mod_renders_and_clicks_headless() {
        let mut rt = HeadlessRuntime::new(HeadlessHost::default()).unwrap();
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
        let mut rt = HeadlessRuntime::new(HeadlessHost::default()).unwrap();
        let err = rt
            .load("bad.js", "import { x } from \"nope\"; export default class V {}")
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown module"), "{err}");
        let mut rt = HeadlessRuntime::new(HeadlessHost::default()).unwrap();
        rt.load("example-counter/mod.js", COUNTER).unwrap();
        assert!(rt.click("nope").unwrap_err().to_string().contains("no handler"));
    }
}
