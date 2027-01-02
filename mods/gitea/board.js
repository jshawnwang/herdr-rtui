// gitea board logic (refs #795): pure functions, no host
// calls, so scripts/test-gitea-board.mjs can test them
// with fixture payloads. Provider shapes: GitHub REST
// issues and Gitea/Forgejo API issues, normalised to one
// plan-item contract. Read-only: this file only builds
// GET URLs and maps responses.

export const DEFAULT_COLUMNS = {
  "needs-you": ["ready-to-review"],
  doing: ["in-progress"],
  blocked: ["blocked"],
};

export const COLUMNS = ["needs-you", "doing", "next", "blocked", "unsorted"];

// Column from labels + local mapping (refs #795 pick 4):
// needs-you wins over everything (the verdict queue
// cannot hide), other conflicting status labels land in
// Unsorted named, no status label is Next. Closed items
// are filtered by the caller (API state=open).
export function columnFor(labels, mapping) {
  const map = mapping || DEFAULT_COLUMNS;
  const hits = [];
  for (const column of ["needs-you", "doing", "blocked"]) {
    const wanted = map[column] || [];
    if (labels.some((l) => wanted.includes(l))) hits.push(column);
  }
  if (hits.includes("needs-you")) return "needs-you";
  if (hits.length > 1) return "unsorted";
  if (hits.length === 1) return hits[0];
  return "next";
}

function slug(text) {
  return String(text).toLowerCase().replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

function shortHash(text) {
  let h = 5381;
  for (let i = 0; i < text.length; i++) {
    h = ((h << 5) + h + text.charCodeAt(i)) >>> 0;
  }
  return h.toString(36);
}

// Stable plan-item id, capped at the brain's 64 chars.
export function itemId(kind, repo, number) {
  const base = "gitea-" + kind + "-" + slug(repo) + "-" + number;
  if (base.length <= 64) return base;
  return base.slice(0, 56) + "-" + shortHash(base);
}

function labelNames(raw) {
  if (!Array.isArray(raw)) return [];
  return raw
    .map((l) => (typeof l === "string" ? l : l && l.name))
    .filter((l) => typeof l === "string" && l.length > 0)
    .slice(0, 16);
}

// Normalise one GitHub or Gitea issue/PR payload.
// Returns null for closed or malformed rows (named by
// the caller count, never guessed into the board).
export function normalizeIssue(kind, repo, raw) {
  if (!raw || typeof raw !== "object") return null;
  if (raw.state && raw.state !== "open") return null;
  const number = raw.number;
  const title = typeof raw.title === "string" ? raw.title.trim() : "";
  if (!Number.isInteger(number) || !title) return null;
  const labels = labelNames(raw.labels);
  const isPr = !!(raw.pull_request || raw.is_pull_request);
  if (isPr && !labels.includes("pr")) labels.push("pr");
  return {
    kind,
    repo,
    number,
    title,
    labels,
    isPr,
    url: typeof raw.html_url === "string" ? raw.html_url : null,
    assignee: raw.assignee && typeof raw.assignee.login === "string"
      ? raw.assignee.login : null,
    updatedAt: typeof raw.updated_at === "string" ? raw.updated_at : null,
  };
}

// One normalised issue -> one plan item for webPublish.
export function planItem(issue, space, mapping) {
  const column = columnFor(issue.labels, mapping);
  const title = ("#" + issue.number + " " + issue.title).slice(0, 240);
  const item = {
    id: itemId(issue.kind, issue.repo, issue.number),
    title,
    column,
    space,
    provider: issue.kind,
    labels: issue.labels.slice(0, 16),
    body: issue.repo + " #" + issue.number +
      (issue.isPr ? " (pull request)" : "") +
      (issue.assignee ? " · @" + issue.assignee : "") +
      (issue.updatedAt ? " · updated " + issue.updatedAt : ""),
    actions: [],
  };
  if (issue.url) {
    item.url = issue.url;
    item.actions.push({ kind: "open", label: "open", url: issue.url });
  }
  return item;
}

// API page URL for one provider config. GitHub needs no
// base_url; a self-hosted Gitea base_url is local config
// only and is never logged by the mod.
export function issuesUrl(provider, page) {
  const repo = provider.repo.split("/").map(encodeURIComponent).join("/");
  if (provider.kind === "github") {
    const base = (provider.base_url || "https://api.github.com")
      .replace(/\/+$/, "");
    return base + "/repos/" + repo +
      "/issues?state=open&per_page=100&page=" + page;
  }
  if (provider.kind === "gitea") {
    const base = String(provider.base_url || "").replace(/\/+$/, "");
    return base + "/api/v1/repos/" + repo +
      "/issues?state=open&limit=100&page=" + page;
  }
  throw new Error("gitea: unknown provider kind " + provider.kind);
}

// Validate local config; errors name the field, never a
// token value (config holds env-var names only).
export function parseConfig(text) {
  let cfg;
  try {
    cfg = JSON.parse(text);
  } catch (e) {
    throw new Error("gitea config is not JSON: " + e.message);
  }
  if (!cfg || typeof cfg !== "object" || !Array.isArray(cfg.spaces)
      || cfg.spaces.length === 0) {
    throw new Error("gitea config needs spaces: [{space, providers: [...]}]");
  }
  const pollSecs = cfg.poll_secs === undefined ? 120 : cfg.poll_secs;
  if (!Number.isInteger(pollSecs) || pollSecs < 30 || pollSecs > 3600) {
    throw new Error("gitea config poll_secs must be 30..3600");
  }
  for (const entry of cfg.spaces) {
    if (!entry || typeof entry.space !== "string" || !entry.space
        || !Array.isArray(entry.providers) || entry.providers.length === 0) {
      throw new Error("gitea config space needs space + providers[]");
    }
    for (const p of entry.providers) {
      if (!p || !["github", "gitea"].includes(p.kind)) {
        throw new Error("gitea config provider kind must be github|gitea");
      }
      if (typeof p.repo !== "string" || !/^[^/\s]+\/[^/\s]+$/.test(p.repo)) {
        throw new Error("gitea config provider repo must be owner/name");
      }
      if (p.kind === "gitea"
          && (typeof p.base_url !== "string" || !/^https?:\/\//.test(p.base_url))) {
        throw new Error("gitea config gitea provider needs base_url https://…");
      }
      if (p.token_env !== undefined
          && (typeof p.token_env !== "string"
            || !/^[A-Za-z_][A-Za-z0-9_]*$/.test(p.token_env))) {
        throw new Error(
          "gitea config token_env must be an env var NAME, never the token");
      }
      if (p.token !== undefined) {
        throw new Error(
          "gitea config must not contain a token; use token_env");
      }
    }
  }
  return { pollSecs, columns: cfg.columns || null, spaces: cfg.spaces };
}

// Merge column mapping: provider override wins over the
// top-level mapping, which wins over defaults.
export function mappingFor(cfg, provider) {
  return provider.columns || cfg.columns || DEFAULT_COLUMNS;
}
