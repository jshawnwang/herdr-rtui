// gitea — GitHub + self-hosted Gitea issue board,
// read-only (refs #795). Polls configured forges with
// herdr.httpGet (GET only, token by env-var name,
// host-side Authorization) and publishes plan items via
// herdr.webPublish to the web Plan page (#794); the dock
// shows the same board compactly, needs-you first.
//
// Config is local only: ~/.config/herdr-rtui/gitea.json
// (see README.md in this folder). Tokens are env-var
// names in config, never values; a self-hosted base_url
// stays in that local file and is never logged here.
// Zero writes to either gitea: httpGet cannot write,
// declared actions are open (link) + refresh (local).
//
// Polling runs while this mod is the active pinned dock
// in a live TUI; when it stops, the brain marks items
// stale by ttl — named, never silently live.
import {
  action, home, httpGet, live, readFile, setBadge,
  webPublish, webWaitAction, webAckAction,
} from "herdr";
import { v_flex, text, paragraph, button } from "ratatui-shell";
import {
  parseConfig, mappingFor, issuesUrl, normalizeIssue, planItem, COLUMNS,
} from "./board.js";

const CONFIG_PATH = () => home() + "/.config/herdr-rtui/gitea.json";

let cfg = null;
let configError = null;
let items = [];            // last published plan items
let providerState = {};    // key -> {error, count, at}
let lastPollAt = null;
let polling = false;
let started = false;
let status = live() ? "loading config…" : "demo: gitea needs live hc";

function providerKey(space, p) {
  return space + "|" + p.kind + "|" + p.repo;
}

function loadConfig() {
  const file = readFile(CONFIG_PATH());
  const text = file && typeof file.text === "string" ? file.text : "";
  if (!text) {
    throw new Error(
      "no config at ~/.config/herdr-rtui/gitea.json — see mods/gitea/README.md");
  }
  return parseConfig(text);
}

async function fetchProvider(space, provider) {
  const mapping = mappingFor(cfg, provider);
  const out = [];
  for (let page = 1; page <= 5; page++) {
    const reply = await httpGet({
      url: issuesUrl(provider, page),
      tokenEnv: provider.token_env || null,
      timeoutMs: 20000,
    });
    if (reply.status === 401 || reply.status === 403) {
      const remaining = reply.headers
        && reply.headers["rate-limit-remaining"];
      if (remaining === "0") {
        const reset = reply.headers["rate-limit-reset"];
        throw new Error(provider.kind + " rate limit hit"
          + (reset ? " (resets " + reset + ")" : "")
          + " — other providers keep working");
      }
      throw new Error(provider.kind + " HTTP " + reply.status
        + " — check token_env is set and has read access to "
        + provider.repo);
    }
    if (reply.status === 404) {
      throw new Error(provider.kind + " HTTP 404 — repo "
        + provider.repo + " not found or token cannot see it");
    }
    if (reply.status === 429) {
      throw new Error(provider.kind + " HTTP 429 rate limited"
        + (reply.headers && reply.headers["retry-after"]
          ? " (retry after " + reply.headers["retry-after"] + "s)" : ""));
    }
    if (reply.status < 200 || reply.status >= 300) {
      throw new Error(provider.kind + " HTTP " + reply.status
        + " for " + provider.repo);
    }
    let rows;
    try {
      rows = JSON.parse(reply.body);
    } catch (e) {
      throw new Error(provider.kind + " returned non-JSON for "
        + provider.repo);
    }
    if (!Array.isArray(rows)) {
      throw new Error(provider.kind + " returned unexpected shape for "
        + provider.repo);
    }
    for (const raw of rows) {
      const issue = normalizeIssue(provider.kind, provider.repo, raw);
      if (issue) out.push(planItem(issue, space, mapping));
    }
    if (rows.length < 100) break;
  }
  return out;
}

async function poll(reason) {
  if (polling || !cfg) return;
  polling = true;
  try {
    const nextByKey = {};
    const errors = [];
    for (const entry of cfg.spaces) {
      for (const provider of entry.providers) {
        const key = providerKey(entry.space, provider);
        try {
          const got = await fetchProvider(entry.space, provider);
          nextByKey[key] = got;
          providerState[key] = {
            error: null, count: got.length, at: Date.now(),
            label: provider.kind + " " + provider.repo,
          };
        } catch (e) {
          // Per-provider failure honesty: keep last good
          // items for this provider (stale by ttl if it
          // stays down), name the error, others continue.
          errors.push(e.message);
          const prev = providerState[key] || {};
          providerState[key] = {
            error: e.message, count: prev.count || 0,
            at: prev.at || null,
            label: provider.kind + " " + provider.repo,
          };
          nextByKey[key] = items.filter(
            (it) => it.space === entry.space
              && it.provider === provider.kind
              && it.body.startsWith(provider.repo + " #"));
        }
      }
    }
    items = Object.values(nextByKey).flat();
    // Stable order: column order, then provider/space/id.
    const rank = (c) => COLUMNS.indexOf(c);
    items.sort((a, b) =>
      rank(a.column) - rank(b.column)
      || String(a.provider).localeCompare(String(b.provider))
      || String(a.space).localeCompare(String(b.space))
      || a.id.localeCompare(b.id));
    // Refresh declared action on the first item (or a
    // named empty-board item) so the web page can ask
    // this mod to re-poll; acked after the next poll.
    const publishItems = items.map((it) => ({ ...it }));
    if (publishItems.length === 0) {
      publishItems.push({
        id: "gitea-empty", title: "Gitea: no open issues",
        column: "unsorted", space: cfg.spaces[0].space,
        provider: "gitea", labels: [],
        body: "All configured forges returned no open issues.",
        actions: [{ kind: "refresh", label: "refresh" }],
      });
    } else {
      publishItems[0].actions = [
        ...publishItems[0].actions,
        { kind: "refresh", label: "refresh board" },
      ];
    }
    const needsYou = items.filter((i) => i.column === "needs-you").length;
    const note = errors.length
      ? "error: " + errors.join("; ")
      : "polled " + new Date().toLocaleTimeString();
    await webPublish(publishItems, {
      ttlSecs: cfg.pollSecs * 3,
      note,
    });
    lastPollAt = Date.now();
    status = items.length + " open · " + needsYou + " needs you"
      + (errors.length ? " · " + errors.length + " provider error(s)" : "")
      + " · " + reason;
    setBadge(needsYou > 0 ? "!" + needsYou : errors.length ? "!" : null);
    waitRefresh(publishItems[0].id);
  } catch (e) {
    status = "poll failed: " + e.message;
    setBadge("!");
  } finally {
    polling = false;
  }
}

let waitingOn = null;
function waitRefresh(id) {
  if (waitingOn === id) return;
  waitingOn = id;
  webWaitAction(id, cfg.pollSecs * 1000)
    .then(async () => {
      waitingOn = null;
      await webAckAction(id).catch(() => {});
      poll("web refresh");
    })
    .catch(() => { waitingOn = null; });
}

function start() {
  try {
    cfg = loadConfig();
    configError = null;
  } catch (e) {
    configError = e.message;
    status = "config: " + e.message;
    setBadge("!");
    return;
  }
  poll("first poll");
  setInterval(() => poll("timer"), cfg.pollSecs * 1000);
}

action("gitea_refresh", () => {
  if (!cfg) start();
  else poll("manual refresh");
});

export default function render() {
  if (!started && live()) {
    started = true;
    start();
  }
  const counts = {};
  for (const c of COLUMNS) {
    counts[c] = items.filter((i) => i.column === c).length;
  }
  const rows = [
    text("gitea — issue board (read-only)", { bold: true }),
    paragraph(status),
    paragraph(COLUMNS.map((c) => c + " " + counts[c]).join(" · ")
      + (lastPollAt
        ? " · polled " + new Date(lastPollAt).toLocaleTimeString() : "")),
  ];
  for (const state of Object.values(providerState)) {
    if (state.error) {
      rows.push(paragraph("! " + state.label + ": " + state.error));
    }
  }
  if (configError) {
    rows.push(paragraph("Config: ~/.config/herdr-rtui/gitea.json"));
    rows.push(paragraph("Example in mods/gitea/README.md; "
      + "tokens are env-var names only."));
  }
  const needsYou = items.filter((i) => i.column === "needs-you").slice(0, 8);
  for (const item of needsYou) {
    rows.push(paragraph("! " + item.title + "  (" + item.provider
      + " · " + item.space + ")"));
  }
  if (items.length > 0 && needsYou.length === 0) {
    rows.push(paragraph("nothing needs you — full board on web Plan page"));
  }
  rows.push(button("Refresh (r)", "gitea_refresh"));
  rows.push(button("Close", "close"));
  return v_flex(rows, { gap: 1 });
}
export const hotkeys = { "r": "gitea_refresh" };
