// herdr-cm core: restricted tools object + script runner.
//
// Option C semantics: scripts are evaluated in the mod realm
// with only `tools`, `store`, `load`, and `sleep` in scope.
// That is API restriction, NOT a security sandbox (same
// QuickJS realm as trusted mod code). See docs/herdr-cm.md.
//
// Time/cancel model (#216):
// - Each synchronous segment is bounded by the host interrupt
//   (herdr-rtui: 250 ms tick budget). runScript brackets the
//   run with the host script-scope marker
//   (`__rtui_script_scope`, feature-detected: absent in
//   herdr-app) so a segment timeout settles as a script
//   error here, not a poisoned mod session. (The interrupt
//   is uncatchable from JS in this QuickJS; runScript defers
//   the start to a microtask and the host timeout hook
//   settles the run — see runScript.)
// - The total wall-clock budget (opts.budgetMs, default
//   CAPS.scriptBudgetMs) and the cooperative cancel token
//   (`job = { cancelled: false }`; the Cancel button sets
//   `job.cancelled = true`) are checked between awaits the
//   runner provides: before and after every tool call, before
//   and after `sleep(ms)`, on store/load, and when the script
//   returns. A check failure throws into the script and is
//   reported as the script result error.
// - Cancel/budget cannot preempt a synchronous segment (the
//   host interrupt is that bound) or an in-flight tool/host
//   request: the request runs to its own timeout, then its
//   result is discarded by the after-await check instead of
//   being delivered to the script. A script awaiting its own
//   promises or the global sleep bypasses the between-await
//   checks until its next tool/sleep/store call; use the
//   provided `sleep`.
//
// Vendoring: the script runner is the vendored pi-codemode
// subset (MIT, earendil-works/pi v1.10.0, vendor/pi-codemode)
// — CodemodeSandboxBase host state machine + prelude
// (tools proxy/namespaces, store/load, text/console/exit,
// output/store caps, call records) — with the same-realm
// launcher in lib/launcher.js (patch 0001) and the prelude
// lockdown skipped same-realm (patch 0002). See
// vendor/UPSTREAM.md + vendor/patches/. Scripts also see
// ALL_TOOLS, text, console, exit from the prelude.
import { CodemodeSandboxBase } from
  "../vendor/pi-codemode/dist/runtime/execution.js";
import { parseCodemodeSource } from
  "../vendor/pi-codemode/dist/source.js";
import { makeSameRealmLauncher, ensureHostGlobals } from
  "./launcher.js";

export const CAPS = {
  storeValueBytes: 256 * 1024,
  storeTotalBytes: 1024 * 1024,
  resultChars: 20000,
  maxToolCalls: 200,
  // Total wall-clock budget for one script run, checked
  // between awaits (see header). Long worker waits count
  // against it; raise per run via opts.budgetMs.
  scriptBudgetMs: 5 * 60 * 1000,
};

export function makeStore() {
  const map = new Map();
  let total = 0;
  return {
    load(key) { return map.has(key) ? map.get(key) : null; },
    store(key, value) {
      const size = JSON.stringify(value ?? null).length;
      if (size > CAPS.storeValueBytes) {
        throw new Error("store value too large: " + size + " bytes");
      }
      const prev = map.has(key)
        ? JSON.stringify(map.get(key)).length : 0;
      if (total - prev + size > CAPS.storeTotalBytes) {
        throw new Error("store total cap exceeded");
      }
      total += size - prev;
      map.set(key, value);
      return true;
    },
  };
}

// platform: { listTerminals(), notify(opts), spawn?(opts),
//             wait?(opts), inspect?(opts),
//             worktree?(action, params, opts), llmAsk?,
//             sleep?(ms), live(): boolean, source(): string }
// spawn/wait/inspect are optional platform capabilities:
// absent (demo, a client without the typed hc binding) the
// tool throws a clear not-available error, never a fake
// result. Present, they map to the typed allowlist
// (terminal.run / terminal.wait / terminal.read+list).
// worktree is likewise optional: absent (demo, herdr-app
// until it grows the binding) tools.herdr.worktree.* and
// spawn({worktree}) throw clearly. Present, it maps to the
// typed herdr.worktree host op (create/list/remove/collect;
// repo host-derived, no generic exec).
// check: optional budget/cancel check from runScript, called
// before and after each tool call.
export function makeTools(platform, audit, job, check) {
  let calls = 0;
  const guard = (name) => {
    if (check) check();
    else if (job && job.cancelled) throw new Error("cancelled");
    calls++;
    if (calls > CAPS.maxToolCalls) {
      throw new Error("tool call budget exceeded (" +
        CAPS.maxToolCalls + ")");
    }
    audit.push(name);
  };
  // After-await check: a cancel/budget expiry that landed
  // while the tool was in flight discards its result.
  const settle = (value) => {
    if (check) check();
    return value;
  };
  const notYet = (what) => async () => {
    guard(what);
    throw new Error(what + " is not available yet: needs the " +
      "host binding slice (see docs/herdr-cm.md)");
  };
  const worktreeUnavailable = () => new Error(
    "herdr.worktree is not available: needs the typed " +
    "worktree host binding with live hc " +
    "(demo / this client cannot manage worktrees)");
  // One typed worktree call. `counted` = the caller already
  // ran guard() for this tool call (spawn/collect compose
  // several host calls under one tool-call budget entry, but
  // each still lands in the audit log).
  const worktreeCall = async (action, params, counted) => {
    if (!counted) guard("herdr.worktree." + action);
    else audit.push("herdr.worktree." + action);
    if (!platform || typeof platform.worktree !== "function")
      throw worktreeUnavailable();
    const { timeoutMs, ...rest } = params || {};
    return settle(await platform.worktree(action, rest,
      timeoutMs ? { timeoutMs } : undefined));
  };
  const worktreeTool = (action) => (params) =>
    worktreeCall(action, params || {}, false);
  return {
    herdr: {
      list: async () => {
        guard("herdr.list");
        return settle(await platform.listTerminals());
      },
      // spawn({argv|line, cwd?, env?, labels?, parent?,
      //        timeoutMs?, worktree?: {job, worker, base?,
      //        timeoutMs?}})
      // With worktree: creates the worker worktree first
      // (typed host op), then spawns with cwd = its path and
      // herdr-cm job/worker/branch labels. cwd + worktree
      // together throw — the worktree owns the cwd.
      spawn: async (opts) => {
        guard("herdr.spawn");
        const o = opts || {};
        if (!platform || typeof platform.spawn !== "function")
          throw new Error("herdr.spawn is not available: " +
            "needs the typed hc binding with live hc " +
            "(demo / this client cannot spawn)");
        if (o.worktree !== undefined) {
          if (o.cwd !== undefined)
            throw new Error("herdr.spawn: cwd and worktree " +
              "conflict — worktree sets cwd to the created path");
          const wt = o.worktree || {};
          if (!wt.job || !wt.worker)
            throw new Error("herdr.spawn: worktree.job and " +
              "worktree.worker are required");
          const created = await worktreeCall("create", {
            job: wt.job, worker: wt.worker,
            ...(wt.base !== undefined ? { base: wt.base } : {}),
            ...(wt.timeoutMs !== undefined
              ? { timeoutMs: wt.timeoutMs } : {}),
          }, true);
          const { worktree: _wt, ...rest } = o;
          const result = settle(await platform.spawn({
            ...rest,
            cwd: created.path,
            labels: {
              ...(o.labels || {}),
              "herdr-cm.job": wt.job,
              "herdr-cm.worker": wt.worker,
              "herdr-cm.branch": created.branch,
            },
          }));
          return result && typeof result === "object"
            ? { ...result, worktree: created }
            : { terminal: result, worktree: created };
        }
        return settle(await platform.spawn(o));
      },
      wait: async (opts) => {
        guard("herdr.wait");
        if (!platform || typeof platform.wait !== "function")
          throw new Error("herdr.wait is not available: " +
            "needs the typed hc binding with live hc");
        return settle(await platform.wait(opts || {}));
      },
      inspect: async (opts) => {
        guard("herdr.inspect");
        if (!platform || typeof platform.inspect !== "function")
          throw new Error("herdr.inspect is not available: " +
            "needs the typed hc binding with live hc");
        return settle(await platform.inspect(opts || {}));
      },
      // Typed worktree ops (host-derived repo/path/branch;
      // see docs/herdr-cm.md). remove defaults cleanup
      // "ask": without confirm it returns needsConfirm
      // instead of removing; dirty needs force: true.
      worktree: {
        create: worktreeTool("create"),
        list: worktreeTool("list"),
        remove: worktreeTool("remove"),
        collect: worktreeTool("collect"),
      },
      // collect({terminal?, job?, worker?, base?, lines?,
      //          timeoutMs?, waitTimeoutMs?}): the result
      // contract in one call — wait for the terminal (real
      // exit code), inspect its tail, collect the worktree
      // diff summary. Wait/inspect failures are captured
      // (the terminal may already be gone) and collection
      // still runs; a worktree collect failure throws.
      // Inspect text is capped; truncated says so.
      collect: async (opts) => {
        guard("herdr.collect");
        const o = opts || {};
        const hasTerminal = !!(o.terminal || o.address || o.id);
        const hasWorktree = !!(o.job && o.worker);
        if (!hasTerminal && !hasWorktree)
          throw new Error("herdr.collect: pass terminal " +
            "and/or job+worker");
        const out = { truncated: false };
        if (hasTerminal) {
          audit.push("herdr.wait");
          try {
            if (!platform || typeof platform.wait !== "function")
              throw new Error("herdr.wait is not available: " +
                "needs the typed hc binding with live hc");
            out.wait = settle(await platform.wait({
              terminal: o.terminal || o.address || o.id,
              ...(o.waitTimeoutMs !== undefined
                ? { timeoutMs: o.waitTimeoutMs } : {}),
            }));
          } catch (e) {
            out.waitError = String((e && e.message) || e);
          }
          audit.push("herdr.inspect");
          try {
            if (!platform || typeof platform.inspect !== "function")
              throw new Error("herdr.inspect is not available: " +
                "needs the typed hc binding with live hc");
            const inspected = settle(await platform.inspect({
              terminal: o.terminal || o.address || o.id,
              lines: o.lines ?? 50,
              ...(o.timeoutMs !== undefined
                ? { timeoutMs: o.timeoutMs } : {}),
            }));
            // Cap any long text the inspect carried (read
            // tail) so collect stays a summary, not a dump.
            const capText = (value) => {
              if (typeof value === "string" && value.length > 8000) {
                out.truncated = true;
                return value.slice(0, 8000);
              }
              if (Array.isArray(value)) return value.map(capText);
              if (value && typeof value === "object") {
                const copy = {};
                for (const [k, v] of Object.entries(value))
                  copy[k] = capText(v);
                return copy;
              }
              return value;
            };
            out.inspect = capText(inspected);
          } catch (e) {
            out.inspectError = String((e && e.message) || e);
          }
        }
        if (hasWorktree) {
          out.worktree = await worktreeCall("collect", {
            job: o.job, worker: o.worker,
            ...(o.base !== undefined ? { base: o.base } : {}),
            ...(o.timeoutMs !== undefined
              ? { timeoutMs: o.timeoutMs } : {}),
          }, true);
        }
        return out;
      },
      notify: async (opts) => {
        guard("herdr.notify");
        return settle(await platform.notify(opts || {}));
      },
    },
    llm: {
      ask: notYet("llm.ask"),
      summarize: notYet("llm.summarize"),
    },
  };
}

// job: cooperative cancel token { cancelled: boolean,
//        cancelReason?: string } owned by the caller.
// opts: { budgetMs?: number, now?: () => number }
// Returns a promise for the result object; never rejects for
// script errors (they are { ok: false, text } results).
export function runScript(source, platform, job, opts) {
  const options = opts || {};
  const budgetMs = options.budgetMs ?? CAPS.scriptBudgetMs;
  const now = options.now || (() => Date.now());
  const started = now();
  const check = () => {
    if (job && job.cancelled) {
      throw new Error("cancelled" +
        (job.cancelReason ? ": " + job.cancelReason : ""));
    }
    const elapsed = now() - started;
    if (elapsed > budgetMs) {
      throw new Error("script budget exceeded (" + budgetMs +
        " ms total, " + elapsed + " ms elapsed)");
    }
  };
  const audit = [];
  const tools = makeTools(platform, audit, job, check);
  const hostSleep = platform && typeof platform.sleep === "function"
    ? (ms) => platform.sleep(ms)
    : typeof globalThis.sleep === "function"
      ? (ms) => globalThis.sleep(ms)
      : (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const sleep = async (ms) => {
    check();
    await hostSleep(ms);
    check();
  };
  const errorResult = (e) => {
    const msg = String((e && e.message) || e);
    return {
      ok: false,
      // Host interrupt of a synchronous segment: name it as
      // the script timeout it is, not a mod failure.
      text: /interrupted/i.test(msg)
        ? "script timed out (host interrupt): " + msg
        : msg,
      truncated: false,
      audit,
      ms: now() - started,
    };
  };
  // Host script-scope marker (#216): bracket the whole run,
  // including segments after awaits, so the host interrupt
  // tags a segment timeout as a script error and grants a
  // fresh extract budget instead of poisoning the mod.
  // Feature-detected: herdr-app has no such marker, and there
  // the budget/cancel checks above still apply while segment
  // timeout behavior is the host's own.
  const scope = typeof globalThis.__rtui_script_scope === "function"
    ? globalThis.__rtui_script_scope : null;
  // Measured in herdr-rtui's QuickJS (#216): the host
  // interrupt is uncatchable from JS — it bypasses try/catch
  // in async and sync frames alike and propagates to the
  // host entry, aborting this frame. So the result promise
  // is settled from closures that survive the abort: normal
  // completion via .then, and a segment timeout via the
  // __rtui_script_on_timeout hook the host calls under its
  // recovery budget. Without that hook (herdr-app) a segment
  // timeout leaves this promise unsettled, as before.
  let done = false;
  let prevScope = false;
  let resolveResult = null;
  const resultPromise = new Promise((resolve) => {
    resolveResult = resolve;
  });
  const onTimeout = () => finish(errorResult(new Error("interrupted")));
  const finish = (result) => {
    if (done) return;
    done = true;
    if (globalThis.__rtui_script_on_timeout === onTimeout) {
      globalThis.__rtui_script_on_timeout = null;
    }
    if (scope) {
      try { scope(prevScope); } catch (_e) { /* marker is best-effort */ }
    }
    resolveResult(result);
  };
  if (scope) {
    try { prevScope = scope(true); } catch (_e) { /* see above */ }
  }
  globalThis.__rtui_script_on_timeout = onTimeout;
  // Start deferred to a microtask: runScript must return its
  // promise before any script segment runs, because a host
  // interrupt aborting the initial segment synchronously
  // would otherwise throw through the caller before it could
  // attach .then/await, and no hook could deliver the result
  // to it. Deferred, the segment aborts as a job and the
  // hook settles the already-returned promise.
  const start = () => {
    let runPromise;
    try {
      check();
      ensureHostGlobals();
      // Vendored pi-codemode host: tools registered as
      // herdr__spawn etc., so scripts call
      // tools.herdr.spawn({...}) through the prelude proxy;
      // arguments/results cross as JSON, call records and
      // output/store caps are upstream's. Our guard/audit/
      // budget checks live in makeTools above.
      const flat = [];
      const walk = (prefix, node) => {
        for (const [name, value] of Object.entries(node)) {
          const path = prefix ? prefix + "." + name : name;
          if (typeof value === "function") {
            flat.push({
              name: path.split(".").join("__"),
              description: "tools." + path,
              execute: (args) => value(args || {}),
            });
          } else if (value && typeof value === "object") {
            walk(path, value);
          }
        }
      };
      walk("", tools);
      const sandbox = new CodemodeSandboxBase(
        { tools: flat, timeoutMs: budgetMs },
        makeSameRealmLauncher(sleep),
      );
      // Upstream // @options: {timeout_ms, max_output_tokens}
      // first line: timeout_ms may only shorten the budget.
      let code = source;
      let timeoutMs = budgetMs;
      try {
        const parsed = parseCodemodeSource(source);
        code = parsed.code;
        const t = parsed.options && parsed.options.timeoutMs;
        if (Number.isFinite(t) && t > 0) {
          timeoutMs = Math.min(budgetMs, t);
        }
      } catch (e) {
        // A malformed @options line is a script error,
        // never silently run with the line as a comment.
        if (source.includes("@options:")) throw e;
      }
      runPromise = sandbox.execute(code, { timeoutMs });
    } catch (e) {
      finish(errorResult(e));
      return;
    }
    runPromise.then(
      (result) => {
        try {
          check();
          const output = (result.output || [])
            .filter((i) => i.type === "text")
            .map((i) => i.text);
          if (!result.ok) {
            const err = result.error || {};
            const msg = err.kind === "timeout"
              ? "script budget exceeded: " + err.message
              : err.message || "script error";
            finish({ ...errorResult(new Error(msg)), output,
              calls: result.calls || [] });
            return;
          }
          let text = typeof result.value === "string"
            ? result.value
            : JSON.stringify(result.value, null, 2);
          if (text === undefined) text = "(no return value)";
          const truncated = text.length > CAPS.resultChars;
          finish({
            ok: true,
            text: truncated ? text.slice(0, CAPS.resultChars) : text,
            truncated,
            audit,
            output,
            calls: result.calls || [],
            storeWrites: result.storeWrites,
            ms: now() - started,
          });
        } catch (e) {
          finish(errorResult(e));
        }
      },
      (e) => finish(errorResult(e)),
    );
  };
  if (typeof queueMicrotask === "function") queueMicrotask(start);
  else Promise.resolve().then(start);
  return resultPromise;
}
