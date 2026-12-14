// herdr-cm pi-ai adapter: the vendored pi-ai subset
// (vendor/pi-ai, MIT, patches 0003-0007) behind the existing
// tools.llm.* / llmComplete contract. API unchanged: params
// in, {text, value?, provider, model, usage, costUsd,
// finishReason} out.
//
// What is real today, honestly:
// - Cost enrichment: when the host llmComplete result has
//   costUsd null, enrichLlmResult prices its usage with the
//   vendored calculateCost over the vendored catalog
//   snapshot (or config providers.* rates). Unknown model
//   stays null — never a faked 0.
// - Host-fetch completion: completeViaPiAi runs the vendored
//   openai-completions / anthropic-messages transforms and
//   streaming parsers over an injected host fetch. The fetch
//   injects auth host-side; no API key enters mod JS and no
//   authorization header is set here. No current host
//   provides that fetch binding (herdr-rtui's typed
//   llmComplete does HTTP host-side, non-streaming), so in
//   rtui today tools.llm.* still rides llmComplete and this
//   path is exercised by mock-host conformance only. It is
//   the seam a future host-fetch binding plugs into without
//   changing tools.llm.*.
// - This module is lazy-loaded by lib/core.js on first LLM
//   use so the ~370 KB vendored subset is not parsed at mod
//   load. If the lazy load fails in a client, core falls
//   back to the plain host result (documented there).
import { calculateCost } from "../vendor/pi-ai/dist/models.js";
import { streamSimple as openaiStreamSimple } from
  "../vendor/pi-ai/dist/api/openai-completions.js";
import { streamSimple as anthropicStreamSimple } from
  "../vendor/pi-ai/dist/api/anthropic-messages.js";
import { parseJsonWithRepair } from
  "../vendor/pi-ai/dist/utils/json-parse.js";
import { PI_AI_CATALOG } from "./pi-ai-catalog.js";

// Minimal host-global shims the vendored subset needs,
// installed only when the realm lacks them (rtui QuickJS
// stdlib provides some; herdr-app unverified). TextDecoder
// is a UTF-8 decoder with split-sequence carry-over;
// Headers/structuredClone cover the plain-data shapes the
// vendored code uses.
export function ensurePiAiGlobals() {
  if (typeof globalThis.performance === "undefined" ||
      typeof globalThis.performance.now !== "function") {
    globalThis.performance = { now: () => Date.now() };
  }
  if (typeof globalThis.TextDecoder === "undefined") {
    globalThis.TextDecoder = class TextDecoder {
      constructor() { this.pending = []; }
      decode(input, options) {
        const bytes = [...this.pending,
          ...(input ? [...input] : [])];
        this.pending = [];
        let out = "";
        let i = 0;
        while (i < bytes.length) {
          const b = bytes[i];
          const len = b < 0x80 ? 1 : b < 0xe0 ? 2
            : b < 0xf0 ? 3 : 4;
          if (i + len > bytes.length) {
            if (options && options.stream) {
              this.pending = bytes.slice(i);
              break;
            }
            out += "�";
            break;
          }
          let cp = len === 1 ? b
            : b & (0x7f >> len);
          for (let j = 1; j < len; j++)
            cp = (cp << 6) | (bytes[i + j] & 0x3f);
          out += String.fromCodePoint(cp);
          i += len;
        }
        return out;
      }
    };
  }
  if (typeof globalThis.Headers === "undefined") {
    globalThis.Headers = class Headers {
      constructor(init) {
        this.map = new Map();
        if (init && typeof init.entries === "function") {
          for (const [k, v] of init.entries()) this.set(k, v);
        } else if (init) {
          for (const [k, v] of Object.entries(init))
            this.set(k, v);
        }
      }
      set(name, value) {
        this.map.set(String(name).toLowerCase(),
          [String(name), String(value)]);
      }
      get(name) {
        const hit = this.map.get(String(name).toLowerCase());
        return hit ? hit[1] : null;
      }
      *entries() { yield* this.map.values(); }
    };
  }
  if (typeof globalThis.structuredClone === "undefined") {
    globalThis.structuredClone = (value) =>
      value === undefined ? undefined
        : JSON.parse(JSON.stringify(value));
  }
  if (typeof globalThis.AbortController === "undefined") {
    globalThis.AbortController = class AbortController {
      constructor() {
        const listeners = new Set();
        this.signal = {
          aborted: false,
          reason: undefined,
          addEventListener: (_t, fn) => listeners.add(fn),
          removeEventListener: (_t, fn) =>
            listeners.delete(fn),
          throwIfAborted() {
            if (this.aborted)
              throw this.reason ?? new Error("aborted");
          },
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

const KIND_API = {
  openai: "openai-completions",
  "openai-compatible": "openai-completions",
  anthropic: "anthropic-messages",
};
const DEFAULT_BASE_URL = {
  "openai-completions": "https://api.openai.com/v1",
  "anthropic-messages": "https://api.anthropic.com",
};

// Catalog entry for provider/model, re-labelled to the
// vendored transport api. Returns null when unknown.
export function lookupCatalogModel(provider, modelId) {
  const entry = PI_AI_CATALOG[provider + "/" + modelId];
  if (!entry) return null;
  const api = entry.api === "anthropic-messages"
    ? "anthropic-messages" : "openai-completions";
  return { ...entry, api };
}

function configProvider(config, provider) {
  return (config && config.providers &&
    config.providers[provider]) || {};
}

// Resolve the pi-ai model object for a completion: catalog
// entry when known (cost/context/compat ride along), else a
// synthetic entry from config kind/base_url/rates. Returns
// { model, knownCost } or throws a clear error.
export function resolvePiModel(provider, modelId, config) {
  const cfg = configProvider(config, provider);
  const catalog = lookupCatalogModel(provider, modelId);
  const api = KIND_API[cfg.kind] ||
    (catalog && catalog.api) ||
    (provider === "anthropic"
      ? "anthropic-messages" : "openai-completions");
  if (cfg.kind && !KIND_API[cfg.kind])
    throw new Error("pi-ai: provider " + provider +
      " kind " + JSON.stringify(cfg.kind) +
      " is not supported by the vendored subset " +
      "(openai|anthropic; mock stays on the host path)");
  const hasRates = typeof cfg.input_cost_per_mtok === "number" ||
    typeof cfg.output_cost_per_mtok === "number";
  const cost = hasRates ? {
    input: cfg.input_cost_per_mtok ?? 0,
    output: cfg.output_cost_per_mtok ?? 0,
    cacheRead: cfg.input_cost_per_mtok ?? 0,
    cacheWrite: cfg.input_cost_per_mtok ?? 0,
  } : catalog ? catalog.cost
    : { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 };
  const model = {
    ...(catalog || {}),
    id: modelId,
    name: (catalog && catalog.name) || modelId,
    api,
    provider,
    baseUrl: cfg.base_url ||
      (catalog && catalog.baseUrl) || DEFAULT_BASE_URL[api],
    reasoning: Boolean(catalog && catalog.reasoning),
    input: (catalog && catalog.input) || ["text"],
    cost,
    contextWindow: (catalog && catalog.contextWindow) || 128000,
    maxTokens: (catalog && catalog.maxTokens) || 8192,
    type: "chat",
  };
  return { model, knownCost: hasRates || Boolean(catalog) };
}

function priceUsage(model, usage) {
  const priced = {
    input: usage.inputTokens ?? usage.input ?? 0,
    output: usage.outputTokens ?? usage.output ?? 0,
    cacheRead: usage.cacheRead ?? 0,
    cacheWrite: usage.cacheWrite ?? 0,
    totalTokens: 0,
    cost: { input: 0, output: 0, cacheRead: 0,
      cacheWrite: 0, total: 0 },
  };
  calculateCost(model, priced);
  return priced.cost.total;
}

// Fill costUsd from the vendored catalog/config rates when
// the host left it null. Mutates nothing: returns the same
// object when there is nothing honest to add.
export function enrichLlmResult(result, config) {
  ensurePiAiGlobals();
  if (!result || typeof result !== "object" ||
      (result.costUsd !== null && result.costUsd !== undefined) ||
      !result.usage || !result.provider || !result.model)
    return result;
  const modelId = String(result.model).includes("/")
    ? String(result.model).split("/").slice(1).join("/")
    : String(result.model);
  let resolved;
  try {
    resolved = resolvePiModel(result.provider, modelId, config);
  } catch (_e) {
    return result;
  }
  if (!resolved.knownCost) return result;
  return { ...result,
    costUsd: priceUsage(resolved.model, result.usage) };
}

function toPiContext(params, model) {
  const messages = [];
  const push = (role, content) => {
    if (role === "assistant") {
      messages.push({
        role, content: [{ type: "text", text: content }],
        api: model.api, provider: model.provider,
        model: model.id, usage: { input: 0, output: 0,
          cacheRead: 0, cacheWrite: 0, totalTokens: 0,
          cost: { input: 0, output: 0, cacheRead: 0,
            cacheWrite: 0, total: 0 } },
        stopReason: "stop", timestamp: Date.now(),
      });
    } else {
      messages.push({ role, content, timestamp: Date.now() });
    }
  };
  let system = params.system || "";
  if (params.schema) {
    system += (system ? "\n\n" : "") +
      "Respond with a single JSON value matching this " +
      "JSON schema, and nothing else:\n" +
      JSON.stringify(params.schema);
  }
  if (Array.isArray(params.messages)) {
    for (const m of params.messages) {
      if (m.role === "system")
        system += (system ? "\n\n" : "") + m.content;
      else push(m.role, m.content);
    }
  } else if (typeof params.prompt === "string") {
    push("user", params.prompt);
  }
  // The vendored api/* stream functions take a transcript
  // context: the system prompt is the leading system
  // message (models.js normalizeContext folds systemPrompt
  // into exactly this shape upstream).
  if (system)
    messages.unshift({ role: "system", content: system,
      timestamp: 0 });
  return { messages };
}

async function runOnce(model, context, params, hostFetch) {
  const streamSimple = model.api === "anthropic-messages"
    ? anthropicStreamSimple : openaiStreamSimple;
  const stream = streamSimple(model, context, {
    fetch: hostFetch,
    maxTokens: params.maxTokens,
    temperature: params.temperature,
    timeoutMs: params.timeoutMs,
    maxRetries: 0,
  });
  let message;
  if (params.timeoutMs) {
    let timer;
    try {
      message = await Promise.race([
        stream.result(),
        new Promise((_resolve, reject) => {
          timer = setTimeout(() => reject(new Error(
            "pi-ai: completion timed out after " +
            params.timeoutMs + "ms")), params.timeoutMs);
        }),
      ]);
    } finally {
      clearTimeout(timer);
    }
  } else {
    message = await stream.result();
  }
  if (!message || message.stopReason === "error" ||
      message.stopReason === "aborted") {
    throw new Error("pi-ai: " + model.provider + "/" +
      model.id + " failed: " +
      ((message && message.errorMessage) || "no result"));
  }
  const text = (message.content || [])
    .filter((b) => b.type === "text")
    .map((b) => b.text).join("");
  return { message, text };
}

// Complete params (the llmDispatch shape) through the
// vendored pi-ai transforms over an injected host fetch.
// params.model must be "provider/model": the host default
// model is host-side knowledge this path cannot guess.
export async function completeViaPiAi(params, opts) {
  ensurePiAiGlobals();
  const hostFetch = opts && opts.hostFetch;
  if (typeof hostFetch !== "function")
    throw new Error("pi-ai: no host fetch available " +
      "(keys stay host-side; this path needs the host " +
      "fetch binding)");
  const named = typeof params.model === "string" &&
    params.model.includes("/")
    ? params.model : null;
  if (!named)
    throw new Error("pi-ai: params.model must name " +
      "provider/model for the host-fetch path " +
      "(the host default model is not visible to mod JS)");
  const provider = named.split("/")[0];
  const modelId = named.split("/").slice(1).join("/");
  const { model, knownCost } =
    resolvePiModel(provider, modelId, opts && opts.config);
  const context = toPiContext(params, model);
  let { message, text } =
    await runOnce(model, context, params, hostFetch);
  let value;
  if (params.schema) {
    try {
      value = parseJsonWithRepair(text);
    } catch (_e) {
      // One repair retry, mirroring the host binding.
      const repair = toPiContext({
        ...params,
        prompt: "Your previous reply was not valid JSON. " +
          "Reply with only the JSON value, nothing else.\n" +
          "Previous reply:\n" + text,
        messages: undefined,
      }, model);
      ({ message, text } =
        await runOnce(model, repair, params, hostFetch));
      value = parseJsonWithRepair(text);
    }
  }
  const usage = message.usage || {};
  return {
    text,
    ...(params.schema ? { value } : {}),
    provider,
    model: named,
    usage: {
      inputTokens: usage.input ?? 0,
      outputTokens: usage.output ?? 0,
      totalTokens: usage.totalTokens ??
        ((usage.input ?? 0) + (usage.output ?? 0)),
    },
    costUsd: knownCost && usage.cost
      ? usage.cost.total : null,
    finishReason: message.stopReason || "stop",
  };
}
