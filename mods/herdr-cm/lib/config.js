// herdr-cm own config: ~/.config/herdr-cm/config.toml
// (shared by herdr-rtui and herdr-app). Secrets are never in
// the file, only env references like api_key_env = "OPENAI_API_KEY".
// This skeleton parses the small TOML subset the schema uses
// (sections + string/number/bool values) and reports unknown
// keys instead of failing silently.

export const DEFAULTS = {
  config_version: 1,
  models: { fast: "", orchestrator: "", classifier: "" },
  budgets: {
    max_llm_calls_per_job: 20,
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
};

const KNOWN = new Set([
  "config_version",
  "models.fast", "models.orchestrator", "models.classifier",
  "models.allow", "models.thinking",
  "budgets.max_llm_calls_per_job", "budgets.max_input_tokens",
  "budgets.max_cost_usd_per_job", "budgets.max_concurrent_panes",
  "budgets.script_timeout_ms",
  "notify.backend", "notify.min_duration_ms", "notify.redact",
  "worktree.root", "worktree.branch_prefix", "worktree.cleanup",
  "hc.socket", "hc.session", "hc.auto_start",
  "policy.recursion_guard",
]);

export function parseConfig(text) {
  const out = JSON.parse(JSON.stringify(DEFAULTS));
  const unknown = [];
  let section = "";
  for (const raw of String(text).split("\n")) {
    const line = raw.replace(/#.*$/, "").trim();
    if (!line) continue;
    const sec = line.match(/^\[([a-z0-9_.-]+)\]$/i);
    if (sec) { section = sec[1]; continue; }
    const kv = line.match(/^([a-z0-9_]+)\s*=\s*(.+)$/i);
    if (!kv) { unknown.push(line); continue; }
    const key = section ? section + "." + kv[1] : kv[1];
    if (!KNOWN.has(key) && !key.startsWith("providers.")) {
      unknown.push(key);
      continue;
    }
    let v = kv[2].trim();
    if (/^".*"$/.test(v)) v = v.slice(1, -1);
    else if (/^-?\d+$/.test(v)) v = parseInt(v, 10);
    else if (/^-?\d+\.\d+$/.test(v)) v = parseFloat(v);
    else if (v === "true" || v === "false") v = v === "true";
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
  return { config: out, unknown };
}

// status: { state: "missing"|"ok"|"unreadable", detail, config }
export async function loadConfig(readTextFile, home) {
  const path = (home || "~") + "/.config/herdr-cm/config.toml";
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
