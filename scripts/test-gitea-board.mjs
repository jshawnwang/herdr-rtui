#!/usr/bin/env node
// Fixture tests for mods/gitea/board.js (refs #795).
// Payloads are fake fixtures shaped like GitHub/Gitea
// issue API rows; no network, no real forge.
// Run: node scripts/test-gitea-board.mjs
import {
  columnFor, normalizeIssue, planItem, issuesUrl, parseConfig, itemId,
} from "../mods/gitea/board.js";

let pass = 0, fail = 0;
const check = (name, ok, extra = "") => {
  console.log((ok ? "PASS " : "FAIL ") + name + (ok ? "" : " " + extra));
  ok ? pass++ : fail++;
};
const throws = (name, fn, needle) => {
  try { fn(); check(name, false, "no throw"); }
  catch (e) { check(name, String(e.message).includes(needle), e.message); }
};

// Column mapping: needs-you wins, conflicts unsorted,
// unlabelled next, custom mapping honoured.
check("needs-you wins over doing",
  columnFor(["in-progress", "ready-to-review"]) === "needs-you");
check("doing", columnFor(["in-progress", "enhancement"]) === "doing");
check("blocked", columnFor(["blocked"]) === "blocked");
check("conflict unsorted",
  columnFor(["in-progress", "blocked"]) === "unsorted");
check("unlabelled next", columnFor(["enhancement"]) === "next");
check("custom mapping",
  columnFor(["waiting"], { "needs-you": ["waiting"] }) === "needs-you");

// GitHub fixture row (PR included in issues endpoint).
const gh = normalizeIssue("github", "owner/repo", {
  number: 12, title: "Fixture PR", state: "open",
  labels: [{ name: "ready-to-review" }],
  pull_request: { url: "https://api.example/pr/12" },
  html_url: "https://example.com/owner/repo/pull/12",
  assignee: { login: "someone" }, updated_at: "2026-12-31T00:00:00Z",
});
check("github pr normalised", gh && gh.isPr && gh.labels.includes("pr"));
const ghItem = planItem(gh, "proj");
check("github item column/id/actions",
  ghItem.column === "needs-you"
  && ghItem.id === "gitea-github-owner-repo-12"
  && ghItem.actions[0].kind === "open"
  && ghItem.title.startsWith("#12 "));

// Gitea fixture row.
const gt = normalizeIssue("gitea", "team/proj", {
  number: 41, title: "Fixture issue", state: "open",
  labels: [{ name: "in-progress" }],
  html_url: "https://git.example.com/team/proj/issues/41",
});
check("gitea item doing",
  planItem(gt, "proj").column === "doing");
check("closed hidden",
  normalizeIssue("github", "o/r", { number: 1, title: "x", state: "closed" }) === null);
check("malformed null", normalizeIssue("github", "o/r", { title: "x" }) === null);
check("long id capped",
  itemId("gitea", "a".repeat(40) + "/" + "b".repeat(40), 999).length <= 64);

// URLs.
check("github url", issuesUrl({ kind: "github", repo: "o/r" }, 2)
  === "https://api.github.com/repos/o/r/issues?state=open&per_page=100&page=2");
check("gitea url", issuesUrl(
  { kind: "gitea", repo: "o/r", base_url: "https://git.example.com/" }, 1)
  === "https://git.example.com/api/v1/repos/o/r/issues?state=open&limit=100&page=1");

// Config validation: token literal refused, env name only.
const cfg = parseConfig(JSON.stringify({
  poll_secs: 60,
  spaces: [{ space: "proj", providers: [
    { kind: "github", repo: "o/r", token_env: "GH_TOKEN" },
    { kind: "gitea", repo: "o/r", base_url: "https://git.example.com" },
  ] }],
}));
check("config ok", cfg.pollSecs === 60 && cfg.spaces.length === 1);
throws("literal token refused", () => parseConfig(JSON.stringify({
  spaces: [{ space: "p", providers: [
    { kind: "github", repo: "o/r", token: "secret" }] }],
})), "must not contain a token");
throws("gitea needs base_url", () => parseConfig(JSON.stringify({
  spaces: [{ space: "p", providers: [{ kind: "gitea", repo: "o/r" }] }],
})), "base_url");
throws("bad repo", () => parseConfig(JSON.stringify({
  spaces: [{ space: "p", providers: [{ kind: "github", repo: "nope" }] }],
})), "owner/name");

console.log(`gitea board: ${pass} pass, ${fail} fail`);
process.exit(fail ? 1 : 0);
