// herdr-cm core: restricted tools object + script runner.
//
// Option C semantics: scripts are evaluated in the mod realm
// with only `tools` in scope. That is API restriction, NOT a
// security sandbox (same QuickJS realm as trusted mod code).
// Host interrupt bounds each synchronous segment; cooperative
// cancel is checked between tool calls. See docs/herdr-cm.md.
//
// Vendoring note: tool/store/caps shapes follow pi-codemode's
// portable host logic (MIT, earendil-works/pi); the vendored
// subset + patch stack lands in vendor/ (see vendor/UPSTREAM.md).

export const CAPS = {
  storeValueBytes: 256 * 1024,
  storeTotalBytes: 1024 * 1024,
  resultChars: 20000,
  maxToolCalls: 200,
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

// platform: { listTerminals(), notify(opts), spawn?, llmAsk?,
//             live(): boolean, source(): string }
export function makeTools(platform, audit, job) {
  let calls = 0;
  const guard = (name) => {
    calls++;
    if (calls > CAPS.maxToolCalls) {
      throw new Error("tool call budget exceeded (" +
        CAPS.maxToolCalls + ")");
    }
    if (job.cancelled) throw new Error("cancelled");
    audit.push(name);
  };
  const notYet = (what) => async () => {
    guard(what);
    throw new Error(what + " is not available yet: needs the " +
      "host binding slice (see docs/herdr-cm.md)");
  };
  return {
    herdr: {
      list: async () => {
        guard("herdr.list");
        return platform.listTerminals();
      },
      spawn: notYet("herdr.spawn"),
      wait: notYet("herdr.wait"),
      inspect: notYet("herdr.inspect"),
      notify: async (opts) => {
        guard("herdr.notify");
        return platform.notify(opts || {});
      },
    },
    llm: {
      ask: notYet("llm.ask"),
      summarize: notYet("llm.summarize"),
    },
  };
}

export async function runScript(source, platform, job) {
  const audit = [];
  const tools = makeTools(platform, audit, job);
  const store = makeStore();
  // Only `tools`, `store`, `load` are in scope for the script.
  // eslint-disable-next-line no-new-func
  const fn = new Function(
    "tools", "store", "load",
    '"use strict"; return (async () => {\n' + source + "\n})();",
  );
  const started = Date.now();
  try {
    const value = await fn(tools, store.store, store.load);
    let text = typeof value === "string"
      ? value : JSON.stringify(value, null, 2);
    if (text === undefined) text = "(no return value)";
    const truncated = text.length > CAPS.resultChars;
    return {
      ok: true,
      text: truncated ? text.slice(0, CAPS.resultChars) : text,
      truncated,
      audit,
      ms: Date.now() - started,
    };
  } catch (e) {
    return {
      ok: false,
      text: String((e && e.message) || e),
      truncated: false,
      audit,
      ms: Date.now() - started,
    };
  }
}
