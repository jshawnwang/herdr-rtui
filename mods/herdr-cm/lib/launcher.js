// herdr-cm patch 0001: same-realm VmLauncher for the
// vendored pi-codemode subset (vendor/pi-codemode, MIT).
//
// Upstream launches the script in a QuickJS-WASM VM
// (worker/inline/remote). The mod realm already IS QuickJS
// in both herdr-rtui and herdr-app, so this launcher
// evaluates the vendored prelude in-realm and compiles the
// script with only the prelude's names (tools, ALL_TOOLS,
// console, text, image, exit, store, load, registered
// globals) plus herdr-cm's checked `sleep` in scope.
//
// Honest limits (Option C): this is API restriction, NOT
// isolation. Script code runs in the trusted mod realm; it
// can reach whatever the realm can reach if it goes looking
// (e.g. via Function constructor). Bounds that do hold:
// tool/store/output caps enforced at the bridge, the host
// interrupt per synchronous segment (rtui script-scope
// marker, #216), and the caller's total budget/cancel
// checked between tool calls. `stop()` is cooperative: it
// drops later bridge messages, it cannot kill a running
// segment. Deterministic replay (`start()`) is not
// supported same-realm and is rejected explicitly.
import { PRELUDE_SOURCE } from
  "../vendor/pi-codemode/dist/runtime/prelude-source.js";

const PRELUDE_NAMES = [
  "tools", "ALL_TOOLS", "console", "text", "image", "exit",
  "store", "load",
];

// Minimal host-global shims the vendored execution host
// needs, installed only when the realm lacks them
// (quickjs-jit-stdlib in rtui; herdr-app unverified).
export function ensureHostGlobals() {
  if (typeof globalThis.performance === "undefined" ||
      typeof globalThis.performance.now !== "function") {
    globalThis.performance = { now: () => Date.now() };
  }
  if (typeof globalThis.AbortController === "undefined") {
    globalThis.AbortController = class AbortController {
      constructor() {
        const listeners = new Set();
        this.signal = {
          aborted: false,
          reason: undefined,
          addEventListener: (_t, fn) => listeners.add(fn),
          removeEventListener: (_t, fn) => listeners.delete(fn),
          _fire: () => { for (const fn of [...listeners]) fn(); },
        };
      }
      abort(reason) {
        if (this.signal.aborted) return;
        this.signal.aborted = true;
        this.signal.reason = reason;
        this.signal._fire();
      }
    };
  }
}

// sleep: herdr-cm's budget/cancel-checked sleep, put in
// script scope as a plain function (not a codemode global:
// it must stay local, not cross the JSON bridge).
export function makeSameRealmLauncher(sleep) {
  ensureHostGlobals();
  return function launch(data, events) {
    if (data.deterministic) {
      throw new Error(
        "deterministic codemode replay is not supported " +
        "by the same-realm launcher (herdr-cm patch 0001)");
    }
    let stopped = false;
    // Bridge fires synchronously inside the script stack;
    // deliver on a microtask so host handling (tool
    // dispatch, finish -> stop) never re-enters it.
    const emit = (msg) => {
      if (stopped) return;
      queueMicrotask(() => { if (!stopped) events.message(msg); });
    };
    const bridge = (kind, a, b, c) => {
      if (kind === "call" || kind === "global") {
        emit({ type: "call", id: a,
          target: kind === "call" ? "tool" : "global",
          name: b, args: c });
      } else if (kind === "output") {
        if (a === "image") {
          emit({ type: "output",
            item: { type: "image", data: b, mimeType: c } });
        } else {
          emit({ type: "output", item: { type: "text", text: b,
            ...(a === "console" ? { console: true } : {}) } });
        }
      } else if (kind === "done") {
        emit(a
          ? { type: "done", ok: true, value: b, writes: c }
          : { type: "done", ok: false, error: b });
      }
    };
    // Prelude installs its names on `globalThis`; bind that
    // name to a fresh object so the real mod realm globals
    // (console!) are untouched and a second run in the same
    // realm does not hit non-configurable redefinition.
    const fakeGlobal = {};
    // eslint-disable-next-line no-new-func
    const preludeFn = new Function(
      "globalThis", "return (" + PRELUDE_SOURCE + ");",
    )(fakeGlobal);
    const prelude = preludeFn(
      bridge,
      JSON.stringify(data.tools),
      JSON.stringify(data.globals),
      JSON.stringify(data.store),
      JSON.stringify(data.pendingNamespaces),
      true, // patch 0002: skip lockdown, same realm
    );
    const names = [...PRELUDE_NAMES];
    for (const g of data.globals) {
      const root = g.name.split(".")[0];
      if (!names.includes(root)) names.push(root);
    }
    const values = names.map((n) => fakeGlobal[n]);
    let scriptFn;
    try {
      // eslint-disable-next-line no-new-func
      scriptFn = new Function(
        ...names, "sleep",
        '"use strict"; return (async () => {\n' +
          data.code + "\n})();",
      );
    } catch (e) {
      // Syntax error is a script error, not a sandbox crash
      // (mirrors upstream vm.js describeException -> done).
      emit({ type: "done", ok: false, error: JSON.stringify({
        name: (e && e.name) || "SyntaxError",
        message: String((e && e.message) || e),
      }) });
      return {
        post: () => {},
        stop: async () => { stopped = true; },
      };
    }
    // Defer the first segment to a microtask: the channel
    // must exist before any script code runs, and a host
    // interrupt aborting the first segment then settles via
    // the caller's timeout hook instead of throwing through
    // the launcher (see core.js runScript, #216).
    queueMicrotask(() => {
      if (stopped) return;
      prelude.run(() => scriptFn(...values, sleep));
    });
    return {
      post: (msg) => {
        if (stopped || msg.type !== "result") return;
        prelude.settle(msg.id, msg.ok, msg.payload, msg.properties);
      },
      stop: async () => { stopped = true; },
    };
  };
}
