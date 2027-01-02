//! Pi built-in via QuickJS, slice 1 proof (refs #821),
//! stacked on the QuickJS daemon core (refs #820, PR #822):
//! `tools.desktop.*` routes through the core `desktop`
//! host_call, so Pi uses core tools, not a second runtime.
//!
//! Principle: Mods fit the layout
//! Class: just-us
//! Boundary: rtui extension. The vendored pi-codemode subset
//! (MIT, earendil-works/pi v1.10.0, `mods/herdr-cm/vendor/`,
//! patches 0001/0002) is reused as-is; no re-vendoring, no
//! Node, no external Pi binary. Generic exec is not exposed
//! to codemode scripts.
//! Stock upstream: herdr-app has no codemode runner; this is
//! labelled an rtui extension, upstream GUI behaviour
//! UNVERIFIED.
//!
//! What slice 1 proves, and only this: one codemode run gets
//! a **fresh QuickJS runtime + context** owned by the daemon
//! process (not the mod realm), the vendored pi-codemode
//! subset runs inside it with host-injected fake tools and a
//! fake provider (`tools.llm.ask`), a watchdog interrupt
//! kills an infinite-loop run without poisoning the next
//! run, and oversize/flooding hits named caps. Demo,
//! snapshot and check never call this module; only an
//! explicit `--codemode-proof` run does.
//!
//! Honest limits: same-realm launcher (patch 0001) inside
//! the fresh context — API restriction plus context
//! disposal, not a security sandbox claim. Real
//! `tools.herdr.*` / `tools.desktop.*` / `tools.roam.*`,
//! the pi-ai host-fetch provider path, and the built-in
//! mod panel are later #821 slices. Keys: none here; the
//! fake provider needs no key, and no secret ever enters
//! JS (later slices keep `api_key_env` names host-side).

use serde::{Deserialize, Serialize};

/// Named caps. Every refusal names its cap so a script (and
/// the panel later) can show *which* limit it hit.
pub const CAP_SOURCE: &str = "codemode_source_cap";
pub const CAP_OUTPUT: &str = "codemode_output_cap";
pub const CAP_RESULT: &str = "codemode_result_cap";
pub const CAP_TOOL_CALLS: &str = "codemode_tool_call_cap";
pub const CAP_TOOL_ARG: &str = "codemode_tool_arg_cap";
pub const CAP_WATCHDOG: &str = "codemode_watchdog_timeout";
pub const CAP_UNAVAILABLE: &str = "codemode_unavailable_no_quickjs";

#[derive(Debug, Clone)]
pub struct CodemodeLimits {
    pub timeout_ms: u64,
    pub max_source_chars: usize,
    pub max_output_chars: usize,
    pub max_result_chars: usize,
    pub max_tool_calls: usize,
    pub max_tool_arg_chars: usize,
}

impl Default for CodemodeLimits {
    fn default() -> Self {
        CodemodeLimits {
            timeout_ms: 2_000,
            max_source_chars: 64 * 1024,
            max_output_chars: 16 * 1024,
            max_result_chars: 16 * 1024,
            max_tool_calls: 64,
            max_tool_arg_chars: 16 * 1024,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodemodeCall {
    pub name: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodemodeOutcome {
    pub ok: bool,
    /// Structured script return value (JSON), when ok.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<serde_json::Value>,
    /// Text output items (`text()` / `console.log`), capped.
    #[serde(default)]
    pub output: Vec<String>,
    /// Tool calls the host actually served, in order.
    #[serde(default)]
    pub calls: Vec<CodemodeCall>,
    /// Named error kind: a cap name above, or the vendored
    /// host's kind (`timeout`, `script`, `sandbox`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub ms: u64,
}

impl CodemodeOutcome {
    fn refused(kind: &str, message: String) -> Self {
        CodemodeOutcome {
            ok: false,
            value: None,
            output: Vec::new(),
            calls: Vec::new(),
            error_kind: Some(kind.to_string()),
            error: Some(message),
            ms: 0,
        }
    }
}

/// The slice-1 proof script: injected fake tools + fake
/// provider, structured result. Deterministic, no I/O.
pub const PROOF_SOURCE: &str = r#"
const echo = await tools.fake.echo({ text: "hello" });
const sum = await tools.fake.add({ a: 20, b: 22 });
const answer = await tools.llm.ask({ prompt: "ping" });
let desktop;
try {
  const observed = await tools.desktop.observe({});
  desktop = observed.available ? "available" : "unavailable";
} catch (e) {
  desktop = String((e && e.message) || e).includes("desktop unavailable")
    ? "unavailable" : "error";
}
text("proof: echo=" + echo.text + " sum=" + sum.total + " desktop=" + desktop);
return { echo: echo.text, total: sum.total, provider: answer.provider, reply: answer.text, desktop };
"#;

/// Run one codemode script in a fresh QuickJS context with
/// the slice-1 fake tools. Never called from demo /
/// snapshot / check paths.
pub fn run_codemode_proof(source: &str, limits: &CodemodeLimits) -> CodemodeOutcome {
    if source.chars().count() > limits.max_source_chars {
        return CodemodeOutcome::refused(
            CAP_SOURCE,
            format!(
                "{CAP_SOURCE}: source over {} chars",
                limits.max_source_chars
            ),
        );
    }
    #[cfg(feature = "quickjs")]
    {
        imp::run(source, limits)
    }
    #[cfg(not(feature = "quickjs"))]
    {
        let _ = source;
        CodemodeOutcome::refused(
            CAP_UNAVAILABLE,
            format!("{CAP_UNAVAILABLE}: built without QuickJS (--no-default-features)"),
        )
    }
}

/// Host side of the injected fake tools. Pure and
/// deterministic: no process, no network, no key. Returns
/// the JSON envelope the JS wrapper parses.
#[cfg(feature = "quickjs")]
fn fake_tool(name: &str, args: &serde_json::Value) -> Result<serde_json::Value, String> {
    match name {
        "fake__echo" => Ok(serde_json::json!({
            "text": args.get("text").and_then(|v| v.as_str()).unwrap_or(""),
        })),
        "fake__add" => {
            let a = args.get("a").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let b = args.get("b").and_then(|v| v.as_f64()).unwrap_or(0.0);
            Ok(serde_json::json!({ "total": a + b }))
        }
        // Fake provider: stands in for the pi-ai subset
        // (slice 2). No key, no fetch, labelled fake.
        "llm__ask" => Ok(serde_json::json!({
            "provider": "fake",
            "text": format!(
                "fake-provider reply to: {}",
                args.get("prompt").and_then(|v| v.as_str()).unwrap_or("")
            ),
        })),
        // Stacked on the #820 core: desktop tools go
        // through the daemon core host_call (observe free,
        // plan propose-only, act human-approved there);
        // thin builds name desktop unavailable, never fake.
        "desktop__observe" => {
            let envelope: serde_json::Value = serde_json::from_str(
                &crate::desktop::host_call("desktop.observe", Some(&args.to_string())),
            )
            .unwrap_or_else(|_| serde_json::json!({"ok": false, "error": "desktop core envelope undecodable"}));
            if envelope.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                Ok(envelope.get("result").cloned().unwrap_or(serde_json::json!({})))
            } else {
                Err(envelope
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("desktop unavailable")
                    .to_string())
            }
        }
        other => Err(format!("codemode_unknown_tool: {other}")),
    }
}

#[cfg(feature = "quickjs")]
mod imp {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    // The already-vendored subset, single source of truth.
    // Mechanical ESM strip below (import lines dropped,
    // `export ` prefix dropped) — the files themselves are
    // not edited, copied, or re-vendored.
    const NAMES_JS: &str =
        include_str!("../../../mods/herdr-cm/vendor/pi-codemode/dist/names.js");
    const PROTOCOL_JS: &str =
        include_str!("../../../mods/herdr-cm/vendor/pi-codemode/dist/runtime/protocol.js");
    const PRELUDE_JS: &str =
        include_str!("../../../mods/herdr-cm/vendor/pi-codemode/dist/runtime/prelude-source.js");
    const SOURCE_JS: &str =
        include_str!("../../../mods/herdr-cm/vendor/pi-codemode/dist/source.js");
    const EXECUTION_JS: &str =
        include_str!("../../../mods/herdr-cm/vendor/pi-codemode/dist/runtime/execution.js");
    const LAUNCHER_JS: &str = include_str!("../../../mods/herdr-cm/lib/launcher.js");

    fn strip_esm(src: &str) -> String {
        let mut out = String::with_capacity(src.len());
        let mut in_import = false;
        for line in src.lines() {
            let trimmed = line.trim_start();
            if in_import {
                if line.contains(';') {
                    in_import = false;
                }
                continue;
            }
            if trimmed.starts_with("import ") || trimmed.starts_with("import{") {
                if !line.contains(';') {
                    in_import = true;
                }
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("export ") {
                if rest.starts_with('{') {
                    continue;
                }
                out.push_str(rest);
            } else {
                out.push_str(line);
            }
            out.push('\n');
        }
        out
    }

    fn bundle() -> String {
        let mut js = String::new();
        for part in [
            NAMES_JS,
            PROTOCOL_JS,
            PRELUDE_JS,
            SOURCE_JS,
            EXECUTION_JS,
            LAUNCHER_JS,
        ] {
            js.push_str(&strip_esm(part));
            js.push('\n');
        }
        js
    }

    /// Timers for the fresh context (the mod loader installs
    /// its own virtual-clock timers in the mod realm; a
    /// codemode context must not depend on them). Real
    /// clock, host-fired from the pump loop, capped.
    const BOOTSTRAP: &str = r#"
globalThis.__codemode_result_json = null;
(() => {
  const timers = new Map();
  let nextId = 1;
  globalThis.setTimeout = (cb, delay, ...args) => {
    if (timers.size >= 64) throw new Error("codemode_timer_cap: max 64 live timers");
    const id = nextId++;
    timers.set(id, { due: Date.now() + Math.max(0, Number(delay) || 0), cb, args });
    return id;
  };
  globalThis.clearTimeout = (id) => { timers.delete(id); };
  globalThis.setInterval = (cb, delay, ...args) =>
    globalThis.setTimeout(cb, Math.max(50, Number(delay) || 0), ...args);
  globalThis.clearInterval = globalThis.clearTimeout;
  if (typeof globalThis.queueMicrotask !== "function")
    globalThis.queueMicrotask = (cb) => { Promise.resolve().then(cb); };
  globalThis.__codemode_fire_due = () => {
    const now = Date.now();
    let fired = 0;
    for (const [id, t] of [...timers]) {
      if (t.due <= now) { timers.delete(id); fired++; t.cb(...t.args); }
    }
    return JSON.stringify({ fired, timers: timers.size });
  };
})();
"#;

    const DRIVER: &str = r#"
(() => {
  const req = JSON.parse(globalThis.__codemode_request_json);
  const flat = ["fake__echo", "fake__add", "llm__ask", "desktop__observe"].map((name) => ({
    name,
    description: "tools." + name.split("__").join("."),
    execute: (args) => {
      const env = JSON.parse(
        globalThis.__codemode_host_tool(name, JSON.stringify(args || {})));
      if (!env.ok) throw new Error(env.error);
      return env.value;
    },
  }));
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  let code = req.source;
  let timeoutMs = req.timeoutMs;
  try {
    const parsed = parseCodemodeSource(req.source);
    code = parsed.code;
    const t = parsed.options && parsed.options.timeoutMs;
    if (Number.isFinite(t) && t > 0) timeoutMs = Math.min(req.timeoutMs, t);
  } catch (e) {
    if (req.source.includes("@options:")) throw e;
  }
  const sandbox = new CodemodeSandboxBase(
    { tools: flat, timeoutMs }, makeSameRealmLauncher(sleep));
  sandbox.execute(code, { timeoutMs }).then(
    (result) => {
      globalThis.__codemode_result_json = JSON.stringify(result);
    },
    (e) => {
      globalThis.__codemode_result_json = JSON.stringify({
        ok: false,
        error: { kind: "sandbox", message: String((e && e.message) || e) },
        output: [], calls: [],
      });
    });
})();
"#;

    #[derive(Deserialize)]
    struct RawResult {
        ok: bool,
        #[serde(default)]
        value: Option<serde_json::Value>,
        #[serde(default)]
        output: Vec<RawOutput>,
        #[serde(default)]
        error: Option<RawError>,
    }
    #[derive(Deserialize)]
    struct RawOutput {
        #[serde(default)]
        text: Option<String>,
    }
    #[derive(Deserialize)]
    struct RawError {
        #[serde(default)]
        kind: String,
        #[serde(default)]
        message: String,
    }

    pub fn run(source: &str, limits: &CodemodeLimits) -> CodemodeOutcome {
        use rquickjs::CatchResultExt;
        let started = Instant::now();
        let runtime = match rquickjs::Runtime::new() {
            Ok(r) => r,
            Err(e) => {
                return CodemodeOutcome::refused(
                    "codemode_runtime",
                    format!("codemode_runtime: {e}"),
                )
            }
        };
        // Same heap/stack caps as the mod loader (#82).
        runtime.set_memory_limit(64 * 1024 * 1024);
        runtime.set_max_stack_size(1024 * 1024);
        let deadline = Rc::new(Cell::new(Some(
            started + Duration::from_millis(limits.timeout_ms),
        )));
        let watchdog_fired = Rc::new(Cell::new(false));
        {
            let deadline = deadline.clone();
            let watchdog_fired = watchdog_fired.clone();
            runtime.set_interrupt_handler(Some(Box::new(move || {
                let expired = deadline
                    .get()
                    .map(|d| Instant::now() >= d)
                    .unwrap_or(false);
                if expired {
                    watchdog_fired.set(true);
                }
                expired
            })));
        }
        let context = match rquickjs::Context::full(&runtime) {
            Ok(c) => c,
            Err(e) => {
                return CodemodeOutcome::refused(
                    "codemode_runtime",
                    format!("codemode_runtime: {e}"),
                )
            }
        };
        if let Err(e) = context.with(|ctx| quickjs_jit_stdlib::init(&ctx)) {
            return CodemodeOutcome::refused(
                "codemode_runtime",
                format!("codemode_runtime: stdlib init: {e}"),
            );
        }

        // Host-injected fake tools, with named caps enforced
        // host-side (script cannot widen them).
        let calls = Rc::new(RefCell::new(Vec::<CodemodeCall>::new()));
        let cap_hit = Rc::new(RefCell::new(None::<String>));
        {
            let calls = calls.clone();
            let cap_hit = cap_hit.clone();
            let max_calls = limits.max_tool_calls;
            let max_arg = limits.max_tool_arg_chars;
            let setup = context.with(|ctx| -> Result<(), String> {
                let fail = |e: rquickjs::CaughtError| format!("codemode_runtime: {e}");
                let func = rquickjs::Function::new(
                    ctx.clone(),
                    move |name: String, args_json: String| -> String {
                        let refuse = |msg: String| {
                            serde_json::json!({ "ok": false, "error": msg }).to_string()
                        };
                        if args_json.chars().count() > max_arg {
                            let msg = format!("{CAP_TOOL_ARG}: args over {max_arg} chars");
                            *cap_hit.borrow_mut() = Some(CAP_TOOL_ARG.to_string());
                            return refuse(msg);
                        }
                        if calls.borrow().len() >= max_calls {
                            let msg =
                                format!("{CAP_TOOL_CALLS}: over {max_calls} tool calls");
                            *cap_hit.borrow_mut() = Some(CAP_TOOL_CALLS.to_string());
                            return refuse(msg);
                        }
                        let args: serde_json::Value =
                            serde_json::from_str(&args_json).unwrap_or(serde_json::json!({}));
                        match fake_tool(&name, &args) {
                            Ok(value) => {
                                calls.borrow_mut().push(CodemodeCall {
                                    name: name.replace("__", "."),
                                    status: "ok".to_string(),
                                });
                                serde_json::json!({ "ok": true, "value": value })
                                    .to_string()
                            }
                            Err(msg) => {
                                calls.borrow_mut().push(CodemodeCall {
                                    name: name.replace("__", "."),
                                    status: "error".to_string(),
                                });
                                refuse(msg)
                            }
                        }
                    },
                )
                .catch(&ctx)
                .map_err(fail)?;
                ctx.globals()
                    .set("__codemode_host_tool", func)
                    .catch(&ctx)
                    .map_err(fail)?;
                let request = serde_json::json!({
                    "source": source,
                    "timeoutMs": limits.timeout_ms,
                })
                .to_string();
                ctx.globals()
                    .set("__codemode_request_json", request)
                    .catch(&ctx)
                    .map_err(fail)?;
                Ok(())
            });
            if let Err(e) = setup {
                return CodemodeOutcome::refused("codemode_runtime", e);
            }
        }

        let eval = |code: &str| -> Result<(), String> {
            context.with(|ctx| {
                ctx.eval::<(), _>(code)
                    .catch(&ctx)
                    .map_err(|e| format!("{e}"))
            })
        };
        if let Err(e) = eval(BOOTSTRAP).and_then(|_| eval(&bundle())).and_then(|_| eval(DRIVER))
        {
            let kind = if watchdog_fired.get() {
                CAP_WATCHDOG
            } else {
                "codemode_script"
            };
            let mut out = CodemodeOutcome::refused(kind, e);
            out.calls = calls.borrow().clone();
            out.ms = started.elapsed().as_millis() as u64;
            return out;
        }

        // Pump jobs + fire due timers until the vendored
        // host settles. The watchdog interrupt breaks a
        // runaway segment; then a short recovery budget lets
        // the host's own timeout timer settle the run as a
        // structured timeout instead of hanging the daemon.
        let hard_stop = started + Duration::from_millis(limits.timeout_ms) + Duration::from_secs(2);
        let mut recovered = false;
        let raw_json = loop {
            let mut job_error: Option<String> = None;
            for _ in 0..1000 {
                match runtime.execute_pending_job() {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(e) => {
                        job_error = Some(format!("{e}"));
                        break;
                    }
                }
            }
            if watchdog_fired.get() && !recovered {
                recovered = true;
                deadline.set(Some(Instant::now() + Duration::from_secs(1)));
            }
            let _ = eval("globalThis.__codemode_fire_due()");
            let settled: Option<String> = context.with(|ctx| {
                ctx.eval::<Option<String>, _>("globalThis.__codemode_result_json")
                    .catch(&ctx)
                    .ok()
                    .flatten()
            });
            if let Some(json) = settled {
                break Some(json);
            }
            if Instant::now() >= hard_stop {
                break None;
            }
            if job_error.is_some() && !watchdog_fired.get() {
                // A job died without settling and no timer
                // can revive it; keep pumping briefly for
                // the host timeout, bounded by hard_stop.
            }
            std::thread::sleep(Duration::from_millis(1));
        };

        let ms = started.elapsed().as_millis() as u64;
        let host_calls = calls.borrow().clone();
        let Some(raw_json) = raw_json else {
            let mut out = CodemodeOutcome::refused(
                CAP_WATCHDOG,
                format!(
                    "{CAP_WATCHDOG}: run did not settle within {} ms; context discarded",
                    limits.timeout_ms
                ),
            );
            out.calls = host_calls;
            out.ms = ms;
            return out;
        };
        let raw: RawResult = match serde_json::from_str(&raw_json) {
            Ok(r) => r,
            Err(e) => {
                let mut out = CodemodeOutcome::refused(
                    "codemode_sandbox",
                    format!("codemode_sandbox: undecodable result: {e}"),
                );
                out.calls = host_calls;
                out.ms = ms;
                return out;
            }
        };

        // Output cap, named, enforced on what the host
        // collected (the prelude's own 16 MiB bound is the
        // flood backstop inside the context).
        let mut output: Vec<String> = Vec::new();
        let mut output_chars = 0usize;
        let mut output_capped = false;
        for item in &raw.output {
            if let Some(text) = &item.text {
                output_chars += text.chars().count();
                if output_chars > limits.max_output_chars {
                    output_capped = true;
                    break;
                }
                output.push(text.clone());
            }
        }
        if output_capped {
            let mut out = CodemodeOutcome::refused(
                CAP_OUTPUT,
                format!(
                    "{CAP_OUTPUT}: output over {} chars",
                    limits.max_output_chars
                ),
            );
            out.output = output;
            out.calls = host_calls;
            out.ms = ms;
            return out;
        }
        if let Some(cap) = cap_hit.borrow().clone() {
            if !raw.ok {
                let mut out = CodemodeOutcome::refused(
                    &cap,
                    raw.error
                        .as_ref()
                        .map(|e| e.message.clone())
                        .unwrap_or_else(|| cap.clone()),
                );
                out.output = output;
                out.calls = host_calls;
                out.ms = ms;
                return out;
            }
        }
        if raw.ok {
            let value_json = raw
                .value
                .as_ref()
                .map(|v| v.to_string())
                .unwrap_or_default();
            if value_json.chars().count() > limits.max_result_chars {
                let mut out = CodemodeOutcome::refused(
                    CAP_RESULT,
                    format!(
                        "{CAP_RESULT}: result over {} chars",
                        limits.max_result_chars
                    ),
                );
                out.output = output;
                out.calls = host_calls;
                out.ms = ms;
                return out;
            }
            CodemodeOutcome {
                ok: true,
                value: raw.value,
                output,
                calls: host_calls,
                error_kind: None,
                error: None,
                ms,
            }
        } else {
            let (kind, message) = match &raw.error {
                Some(e) if e.kind == "timeout" => (
                    CAP_WATCHDOG.to_string(),
                    format!("{CAP_WATCHDOG}: {}", e.message),
                ),
                Some(e) => (
                    if e.kind.is_empty() {
                        "codemode_script".to_string()
                    } else {
                        e.kind.clone()
                    },
                    e.message.clone(),
                ),
                None => ("codemode_script".to_string(), "script error".to_string()),
            };
            let mut out = CodemodeOutcome::refused(&kind, message);
            out.output = output;
            out.calls = host_calls;
            out.ms = ms;
            out
        }
    }
}

#[cfg(all(test, feature = "quickjs"))]
mod tests {
    use super::*;

    fn limits() -> CodemodeLimits {
        CodemodeLimits {
            timeout_ms: 500,
            ..CodemodeLimits::default()
        }
    }

    #[test]
    fn proof_script_calls_fake_tools_and_fake_provider() {
        let out = run_codemode_proof(PROOF_SOURCE, &limits());
        assert!(out.ok, "proof failed: {:?}", out.error);
        let value = out.value.expect("structured value");
        assert_eq!(value["echo"], "hello");
        assert_eq!(value["total"], 42.0);
        assert_eq!(value["provider"], "fake");
        assert_eq!(out.calls.len(), 4);
        assert_eq!(out.calls[0].name, "fake.echo");
        assert_eq!(out.calls[2].name, "llm.ask");
        assert_eq!(out.calls[3].name, "desktop.observe");
        // Thin/test build: core names desktop unavailable;
        // a desktop face would report available. Either is
        // honest, never faked.
        assert!(matches!(
            value["desktop"].as_str(),
            Some("available") | Some("unavailable")
        ));
        assert!(out.output.iter().any(|l| l.contains("sum=42")));
    }

    #[test]
    fn fresh_context_per_run_no_global_leak() {
        let first = run_codemode_proof(
            "globalThis.leaked = 123; store('k', 'v'); return { set: true };",
            &limits(),
        );
        assert!(first.ok, "{:?}", first.error);
        let second = run_codemode_proof(
            "return { leaked: typeof globalThis.leaked, stored: load('k') ?? null };",
            &limits(),
        );
        assert!(second.ok, "{:?}", second.error);
        let value = second.value.expect("value");
        assert_eq!(value["leaked"], "undefined");
        assert_eq!(value["stored"], serde_json::Value::Null);
    }

    #[test]
    fn infinite_loop_watchdog_then_next_run_healthy() {
        let out = run_codemode_proof("while (true) {}", &limits());
        assert!(!out.ok);
        assert_eq!(out.error_kind.as_deref(), Some(CAP_WATCHDOG));
        // The mod/daemon stays healthy: a fresh run works.
        let next = run_codemode_proof(PROOF_SOURCE, &limits());
        assert!(next.ok, "next run poisoned: {:?}", next.error);
    }

    #[test]
    fn output_flood_hits_named_cap() {
        let out = run_codemode_proof(
            "for (let i = 0; i < 200; i++) text('x'.repeat(1000)); return 1;",
            &limits(),
        );
        assert!(!out.ok);
        assert_eq!(out.error_kind.as_deref(), Some(CAP_OUTPUT));
    }

    #[test]
    fn tool_call_flood_hits_named_cap() {
        let mut lim = limits();
        lim.max_tool_calls = 4;
        let out = run_codemode_proof(
            "for (let i = 0; i < 50; i++) await tools.fake.echo({ text: 'x' }); return 1;",
            &lim,
        );
        assert!(!out.ok);
        assert_eq!(out.error_kind.as_deref(), Some(CAP_TOOL_CALLS));
        assert_eq!(out.calls.len(), 4);
    }

    #[test]
    fn oversize_source_and_result_hit_named_caps() {
        let mut lim = limits();
        lim.max_source_chars = 16;
        let out = run_codemode_proof(PROOF_SOURCE, &lim);
        assert_eq!(out.error_kind.as_deref(), Some(CAP_SOURCE));

        let mut lim = limits();
        lim.max_result_chars = 32;
        let out = run_codemode_proof("return { blob: 'y'.repeat(500) };", &lim);
        assert_eq!(out.error_kind.as_deref(), Some(CAP_RESULT));
    }

    #[test]
    fn unknown_tool_is_named_not_silent() {
        let out = run_codemode_proof(
            "return await tools.fake.nope({});",
            &limits(),
        );
        assert!(!out.ok);
        assert!(out.error.is_some());
    }
}

#[cfg(all(test, not(feature = "quickjs")))]
mod no_quickjs_tests {
    use super::*;

    #[test]
    fn no_quickjs_build_names_unavailable() {
        let out = run_codemode_proof(PROOF_SOURCE, &CodemodeLimits::default());
        assert!(!out.ok);
        assert_eq!(out.error_kind.as_deref(), Some(CAP_UNAVAILABLE));
    }
}
