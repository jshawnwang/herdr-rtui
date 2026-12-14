// herdr-cm own config: ~/.config/herdr-cm/config.toml
// (shared by herdr-rtui and herdr-app). Secrets are never in
// the file, only env references like api_key_env = "OPENAI_API_KEY".
// This skeleton parses the small TOML subset the schema uses
// (sections + string/number/bool/array values) and reports
// unknown keys instead of failing silently.
//
// LLM keys (host llmComplete binding reads the same file
// host-side; the JS layer uses budgets/models.allow):
//   [models] fast/orchestrator/classifier, allow = ["a/*"],
//            thinking
//   [providers.<name>] kind, base_url, api_key_env,
//            input_cost_per_mtok, output_cost_per_mtok
//   [budgets] max_llm_calls_per_job, max_concurrent_llm,
//            max_output_tokens, max_input_tokens,
//            max_cost_usd_per_job, ...
// Provider keys outside that list are unknown, not accepted
// silently. api_key_env must look like an env var name; a
// value that does not is dropped and reported by key name
// only (never echoed — it might be a pasted secret).

export const DEFAULTS = {
  config_version: 1,
  models: { fast: "", orchestrator: "", classifier: "",
    allow: [] },
  providers: {},
  budgets: {
    max_llm_calls_per_job: 20,
    max_concurrent_llm: 4,
    max_concurrent_panes: 8,
    script_timeout_ms: 1800000,
  },
  notify: { backend: "auto", redact: true },
  // Cleanup policy for worker worktrees: "ask" (default,
  // remove returns needsConfirm), "keep", or "remove".
  // worktree.root / branch_prefix stay known keys but are
  // not applied: the host derives root (settings
  // worktrees.directory, else <rtui_home>/worktrees) and
  // branch (herdr-cm/<job>/<worker>) — mods cannot choose.
  worktree: { cleanup: "ask" },
  // Built-in handover: user prepares no JS, config only.
  // [agents.<name>] argv = ["cmd", "arg"]
  // [handover] from = "a", to = "b", model = "p/m" (opt)
  agents: {},
  handover: {},
};

const KNOWN = new Set([
  "config_version",
  "models.fast", "models.orchestrator", "models.classifier",
  "models.allow", "models.thinking",
  "budgets.max_llm_calls_per_job", "budgets.max_input_tokens",
  "budgets.max_output_tokens", "budgets.max_concurrent_llm",
  "budgets.max_cost_usd_per_job", "budgets.max_concurrent_panes",
  "budgets.script_timeout_ms",
  "notify.backend", "notify.min_duration_ms", "notify.redact",
  "worktree.root", "worktree.branch_prefix", "worktree.cleanup",
  "hc.socket", "hc.session", "hc.auto_start",
  "policy.recursion_guard",
  "handover.from", "handover.to", "handover.model",
]);

const AGENT_KEY =
  /^agents\.([a-z0-9][a-z0-9_-]*)\.argv$/i;
const PROVIDER_KEY =
  /^providers\.([a-z0-9][a-z0-9_-]*)\.(kind|base_url|api_key_env|input_cost_per_mtok|output_cost_per_mtok)$/i;

// Strip a trailing # comment, respecting quoted strings
// (base_url may carry a fragment; prompts may carry #).
function stripComment(line) {
  let quote = null;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (quote === '"') {
      if (c === "\\") i++;
      else if (c === '"') quote = null;
    } else if (quote === "'") {
      if (c === "'") quote = null;
    } else if (c === '"' || c === "'") quote = c;
    else if (c === "#") return line.slice(0, i);
  }
  return line;
}

// One TOML-subset scalar: "str", 'str', int, float, bool.
// Returns undefined when the text is none of those.
function parseScalar(v) {
  if (/^".*"$/.test(v)) {
    try { return JSON.parse(v); } catch (_e) {
      return v.slice(1, -1);
    }
  }
  if (/^'.*'$/.test(v)) return v.slice(1, -1);
  if (/^-?\d+$/.test(v)) return parseInt(v, 10);
  if (/^-?\d+\.\d+$/.test(v)) return parseFloat(v);
  if (v === "true" || v === "false") return v === "true";
  return undefined;
}

// [ "a/*", 'b/*', 1, true ] — array of scalars, trailing
// comma allowed. Returns undefined when malformed.
function parseArray(v) {
  const inner = v.slice(1, -1).trim();
  if (!inner) return [];
  const items = [];
  let cur = "";
  let quote = null;
  const push = () => {
    const item = parseScalar(cur.trim());
    if (item === undefined) return false;
    items.push(item);
    cur = "";
    return true;
  };
  for (let i = 0; i < inner.length; i++) {
    const c = inner[i];
    if (quote === '"') {
      cur += c;
      if (c === "\\") cur += inner[++i] ?? "";
      else if (c === '"') quote = null;
    } else if (quote === "'") {
      cur += c;
      if (c === "'") quote = null;
    } else if (c === '"' || c === "'") {
      quote = c;
      cur += c;
    } else if (c === ",") {
      if (!push()) return undefined;
    } else cur += c;
  }
  if (quote) return undefined;
  if (cur.trim() && !push()) return undefined;
  return items;
}

export function parseConfig(text) {
  const out = JSON.parse(JSON.stringify(DEFAULTS));
  const unknown = [];
  let section = "";
  const lines = String(text).split("\n");
  for (let li = 0; li < lines.length; li++) {
    let line = stripComment(lines[li]).trim();
    if (!line) continue;
    const sec = line.match(/^\[([a-z0-9_.-]+)\]$/i);
    if (sec) { section = sec[1]; continue; }
    // Multi-line array value: keep joining until the
    // closing bracket (comments already stripped per line).
    while (/=\s*\[/.test(line) && !line.includes("]") &&
        li + 1 < lines.length) {
      li++;
      line += " " + stripComment(lines[li]).trim();
    }
    const kv = line.match(/^([a-z0-9_]+)\s*=\s*(.+)$/i);
    if (!kv) { unknown.push(line); continue; }
    const key = section ? section + "." + kv[1] : kv[1];
    if (!KNOWN.has(key) && !PROVIDER_KEY.test(key) &&
        !AGENT_KEY.test(key)) {
      unknown.push(key);
      continue;
    }
    const raw = kv[2].trim();
    let v;
    if (raw.startsWith("[")) {
      v = raw.endsWith("]") ? parseArray(raw) : undefined;
    } else {
      v = parseScalar(raw);
    }
    if (v === undefined) {
      unknown.push(key + " (unparsable value; ignored)");
      continue;
    }
    const parts = key.split(".");
    let node = out;
    for (let i = 0; i < parts.length - 1; i++) {
      node[parts[i]] = node[parts[i]] || {};
      node = node[parts[i]];
    }
    node[parts[parts.length - 1]] = v;
  }
  if (!["keep", "remove", "ask"].includes(out.worktree.cleanup)) {
    unknown.push("worktree.cleanup=" + out.worktree.cleanup +
      " (must be keep|remove|ask; using ask)");
    out.worktree.cleanup = "ask";
  }
  // LLM value validation: bad values are reported and reset
  // to the default (or dropped), never silently applied.
  const budgetInt = (name, min) => {
    const v = out.budgets[name];
    if (v === undefined) return;
    if (!Number.isInteger(v) || v < min) {
      unknown.push("budgets." + name + "=" + v +
        " (must be an integer >= " + min + "; using " +
        (DEFAULTS.budgets[name] ?? "unset") + ")");
      if (DEFAULTS.budgets[name] === undefined)
        delete out.budgets[name];
      else out.budgets[name] = DEFAULTS.budgets[name];
    }
  };
  budgetInt("max_llm_calls_per_job", 0);
  budgetInt("max_concurrent_llm", 1);
  budgetInt("max_output_tokens", 1);
  if (!Array.isArray(out.models.allow) ||
      out.models.allow.some((m) =>
        typeof m !== "string" || !m)) {
    unknown.push("models.allow (must be an array of model " +
      "patterns like [\"anthropic/*\"]; using [])");
    out.models.allow = [];
  }
  for (const [name, provider] of
      Object.entries(out.providers || {})) {
    if (provider.api_key_env !== undefined &&
        !/^[A-Z_][A-Z0-9_]*$/.test(provider.api_key_env)) {
      // Report the key only: the value may be a secret
      // pasted where an env reference belongs.
      unknown.push("providers." + name + ".api_key_env " +
        "(must be an env var name like \"OPENAI_API_KEY\"; " +
        "dropped)");
      delete provider.api_key_env;
    }
    for (const cost of
        ["input_cost_per_mtok", "output_cost_per_mtok"]) {
      const v = provider[cost];
      if (v !== undefined &&
          (typeof v !== "number" || !(v >= 0))) {
        unknown.push("providers." + name + "." + cost +
          " (must be a number >= 0; dropped)");
        delete provider[cost];
      }
    }
    for (const str of ["kind", "base_url"]) {
      const v = provider[str];
      if (v !== undefined && typeof v !== "string") {
        unknown.push("providers." + name + "." + str +
          " (must be a string; dropped)");
        delete provider[str];
      }
    }
  }
  for (const [name, agent] of
      Object.entries(out.agents || {})) {
    if (!Array.isArray(agent.argv) || !agent.argv.length ||
        agent.argv.some((x) => typeof x !== "string" || !x)) {
      unknown.push("agents." + name + ".argv (must be a " +
        "non-empty array of strings; dropped)");
      delete out.agents[name];
    }
  }
  for (const k of ["from", "to", "model"]) {
    if (out.handover[k] !== undefined &&
        typeof out.handover[k] !== "string") {
      unknown.push("handover." + k +
        " (must be a string; dropped)");
      delete out.handover[k];
    }
  }
  return { config: out, unknown };
}

// status: { state: "missing"|"ok"|"unreadable", detail, config }
// `homeOrPath`: the host-resolved config path when the
// client provides one (rtui: $HERDR_CM_HOME, else
// $XDG_CONFIG_HOME/herdr-cm, else ~/.config/herdr-cm —
// the exact file host llmComplete reads, so panel agents
// and host LLM never split-brain), else a home dir.
export async function loadConfig(readTextFile, homeOrPath) {
  const path = homeOrPath && homeOrPath.endsWith("config.toml")
    ? homeOrPath
    : (homeOrPath || "~") + "/.config/herdr-cm/config.toml";
  if (typeof readTextFile !== "function") {
    return {
      state: "unreadable",
      detail: "no file-read binding in this client; using defaults",
      path, config: DEFAULTS, unknown: [],
    };
  }
  try {
    const text = await readTextFile(path);
    if (!text) {
      return {
        state: "missing",
        detail: "no config at " + path + "; using defaults",
        path, config: DEFAULTS, unknown: [],
      };
    }
    const { config, unknown } = parseConfig(text);
    return { state: "ok", detail: path, path, config, unknown };
  } catch (e) {
    return {
      state: "missing",
      detail: "no config at " + path + "; using defaults",
      path, config: DEFAULTS, unknown: [],
    };
  }
}
