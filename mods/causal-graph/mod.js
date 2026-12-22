// causal-graph — read-only viewer for causal-graph/v1 JSON
// (refs #558): a pane causal stepper, not a drawn flowchart.
// Steps are numbered claims with status, confidence, evidence
// and honest unknowns; the detail panel wraps the full claim.
//
// Input: `causal-graph.json` in the selected terminal's
// workdir (guarded readFile(), read-only, 64 KiB cap), or any
// other workdir *.json picked by click, or props().path when
// opened as an overlay. With no file it shows the synthetic
// sample (sample.json, same data embedded below so the mod
// also runs copied alone). No network, no domain logic:
// the viewer only renders what the JSON claims.
//
// Keys (mod pane focused): j/k + arrows move, Enter cycles
// detail/evidence/unknowns, Esc clears filter, prefix+] /
// prefix+[ next/prev bad-or-unknown. Plain n/p/e/u/r are not
// delivered to mods by the host, so those are click buttons.
// Click a step row to select it. Badge !n while unknowns exist.
// Run: cargo run -p herdr-rtui -- --mod mods/causal-graph/mod.js
import { action, files, props, readFile, setBadge, theme } from "herdr";
import { v_flex, h_flex, div, text, paragraph, button } from "ratatui-shell";

const SAMPLE = {
  schema: "causal-graph/v1",
  meta: { title: "Synthetic sample trace", first_bad_time: "10:01:19",
    verdict: "A stale config value reached the worker; who wrote it is not traced.",
    confidence: "inferred" },
  nodes: [
    { id: "input", label: "Input feed", status: "ok", summary: "arriving normally",
      detail: "Input was healthy before the first bad time." },
    { id: "config", label: "Config value", status: "bad", summary: "stale value",
      detail: "The config value changed to a stale entry and stayed there." },
    { id: "sync", label: "Sync step", status: "bad", summary: "no validation",
      detail: "The sync step copied the value without validating it." },
    { id: "worker", label: "Worker", status: "bad", summary: "output wrong",
      detail: "Worker output went wrong after the stale value arrived." },
    { id: "writer", label: "Config writer", status: "unknown", summary: "not traced",
      detail: "Who wrote the stale config value is unknown." },
  ],
  edges: [],
  steps: [
    { n: 1, ref: "input", confidence: "verified", evidence_ids: ["ev1"],
      claim: "Input feed is arriving normally before the first bad time." },
    { n: 2, ref: "config", confidence: "verified", evidence_ids: ["ev2"],
      claim: "Config value becomes stale at 10:01:19 and stays stale." },
    { n: 3, ref: "sync", confidence: "verified", evidence_ids: ["ev3"],
      claim: "Sync step copies the stale value without validating it." },
    { n: 4, ref: "worker", confidence: "inferred", evidence_ids: ["ev4"],
      claim: "Worker output goes wrong after the stale value arrives." },
    { n: 5, ref: "writer", confidence: "unknown", evidence_ids: [],
      claim: "Who wrote the stale config value is not traced." },
  ],
  evidence: [
    { id: "ev1", kind: "log", ref: "synthetic log line 40", time: "10:01:00" },
    { id: "ev2", kind: "log", ref: "synthetic log line 120", time: "10:01:19" },
    { id: "ev3", kind: "code", ref: "synthetic sync module, no validation", time: null },
    { id: "ev4", kind: "log", ref: "synthetic log line 160", time: "10:01:20" },
  ],
  unknowns: [
    { question: "Who wrote the stale config value?",
      why_stopped: "Writer not identified in the available log.",
      next_check: "Enable write auditing and rerun to the first bad time." },
  ],
};

let graph = null;       // parsed causal-graph/v1 object
let sourceLabel = "";   // where graph came from, shown honestly
let loadError = "";     // invalid file: shown, never silently sampled
let selected = 0;       // index into visible steps
let panel = "detail";   // detail | evidence | unknowns
let filter = "all";     // all | bad | unknown
let ascii = false;

function validate(g) {
  if (!g || typeof g !== "object") return "not a JSON object";
  if (g.schema !== "causal-graph/v1")
    return "schema is " + JSON.stringify(g.schema || null) +
      ", want \"causal-graph/v1\"";
  if (!Array.isArray(g.steps) || !g.steps.length) return "steps[] missing or empty";
  if (!Array.isArray(g.nodes)) return "nodes[] missing";
  return "";
}

function loadFrom(path) {
  try {
    const file = readFile(path);
    if (file.truncated) throw new Error(path + " over 64 KiB cap");
    const g = JSON.parse(file.text);
    const bad = validate(g);
    if (bad) throw new Error(path + ": " + bad);
    graph = g; sourceLabel = path; loadError = "";
  } catch (e) {
    graph = null;
    loadError = String((e && e.message) || e);
  }
  selected = 0;
}

function loadSample(why) {
  graph = SAMPLE; sourceLabel = why; loadError = ""; selected = 0;
}

function loadDefault() {
  const p = props() || {};
  if (p.path) { loadFrom(String(p.path)); return; }
  let names = [];
  try { names = files(".").filter((f) => !f.is_dir).map((f) => f.path); }
  catch (e) { names = []; }
  if (names.includes("causal-graph.json")) loadFrom("causal-graph.json");
  else loadSample("sample · no causal-graph.json in workdir");
}
loadDefault();

const nodeById = () =>
  Object.fromEntries((graph.nodes || []).map((n) => [n.id, n]));
const stepStatus = (s) => {
  const node = nodeById()[s.ref];
  return (node && node.status) || (s.confidence === "unknown" ? "unknown" : "ok");
};
const visibleSteps = () => (graph.steps || []).filter((s) =>
  filter === "all" || stepStatus(s) === filter ||
  (filter === "unknown" && s.confidence === "unknown"));
const clamp = () => {
  const n = visibleSteps().length;
  selected = n ? Math.max(0, Math.min(selected, n - 1)) : 0;
};
const move = (d) => { selected += d; clamp(); };
const jumpBad = (d) => {
  const steps = visibleSteps();
  for (let k = 1; k <= steps.length; k++) {
    const i = (selected + d * k + steps.length * k) % steps.length;
    if (stepStatus(steps[i]) !== "ok") { selected = i; return; }
  }
};

action("causal_next", () => move(1));
action("causal_prev", () => move(-1));
action("causal_next_bad", () => jumpBad(1));
action("causal_prev_bad", () => jumpBad(-1));
action("causal_panel", () => {
  panel = panel === "detail" ? "evidence"
    : panel === "evidence" ? "unknowns" : "detail";
});
action("causal_evidence", () => { panel = "evidence"; });
action("causal_unknowns", () => { panel = "unknowns"; });
action("causal_filter", () => {
  filter = filter === "all" ? "bad" : filter === "bad" ? "unknown" : "all";
  selected = 0;
});
action("causal_reload", () => loadDefault());
action("causal_sample", () => loadSample("synthetic sample"));
action("causal_ascii", () => { ascii = !ascii; });
action("key:j", () => move(1));
action("key:k", () => move(-1));
action("key:down", () => move(1));
action("key:up", () => move(-1));
action("key:enter", () => {
  panel = panel === "detail" ? "evidence"
    : panel === "evidence" ? "unknowns" : "detail";
});
action("key:esc", () => { filter = "all"; panel = "detail"; selected = 0; });
export const hotkeys = {
  "prefix+]": "causal_next_bad",
  "prefix+[": "causal_prev_bad",
};

const ICON = {
  unicode: { ok: "✓", bad: "✗", unknown: "?" },
  ascii: { ok: "+", bad: "x", unknown: "?" },
};

export default function render() {
  const t = theme();
  if (!graph) {
    setBadge("!load");
    return v_flex([
      text("causal-graph · load error", { bold: true, fg: t.blocked }),
      paragraph(loadError),
      paragraph("Fix the file, then Reload. Or view the synthetic sample.",
        { fg: t.muted }),
      h_flex([
        button("Reload", "causal_reload", { weight: 10 }),
        button("Sample", "causal_sample", { weight: 10 }),
      ], { gap: 1 }),
    ], { gap: 1 });
  }

  const unknowns = graph.unknowns || [];
  setBadge(unknowns.length ? "!" + unknowns.length : null);
  const nodes = nodeById();
  const steps = visibleSteps();
  clamp();
  const step = steps[selected];
  const icon = ICON[ascii ? "ascii" : "unicode"];
  const color = { ok: t.done, bad: t.blocked, unknown: t.muted };
  const meta = graph.meta || {};

  // Click actions for the visible steps + workdir JSON picker.
  steps.forEach((s, i) => action("causal_pick:" + i, () => { selected = i; }));
  let jsonFiles = [];
  try {
    jsonFiles = files(".")
      .filter((f) => !f.is_dir && f.path.endsWith(".json"))
      .map((f) => f.path).slice(0, 4);
  } catch (e) { jsonFiles = []; }
  for (const name of jsonFiles)
    action("causal_load:" + name, () => loadFrom(name));

  const rows = steps.map((s, i) => {
    const node = nodes[s.ref] || {};
    const status = stepStatus(s);
    const label = (i === selected ? ">" : " ") + s.n + " " + icon[status] +
      " " + (node.label || s.ref || "?") +
      (node.summary ? " · " + node.summary : "");
    return button(label, "causal_pick:" + i, { weight: 1 });
  });
  if (!rows.length)
    rows.push(text("(no " + filter + " steps — Esc clears filter)",
      { fg: t.muted }));

  let panelLines;
  if (!step) {
    panelLines = [paragraph("No step selected.", { fg: t.muted })];
  } else if (panel === "evidence") {
    const byId = Object.fromEntries(
      (graph.evidence || []).map((e) => [e.id, e]));
    const ids = step.evidence_ids || [];
    panelLines = ids.length
      ? ids.map((id) => {
          const e = byId[id];
          return paragraph(e
            ? id + " · " + (e.kind || "?") + " · " + (e.ref || "") +
              (e.time ? " · " + e.time : "")
            : id + " · (missing evidence entry)");
        })
      : [paragraph("No evidence for this step — that is the honest state.",
          { fg: t.muted })];
  } else if (panel === "unknowns") {
    panelLines = unknowns.length
      ? unknowns.map((u) => paragraph(
          "? " + (u.question || "") +
          (u.why_stopped ? "\n  stopped: " + u.why_stopped : "") +
          (u.next_check ? "\n  next: " + u.next_check : "")))
      : [paragraph("No unknowns recorded.", { fg: t.muted })];
  } else {
    const node = nodes[step.ref] || {};
    panelLines = [
      paragraph(step.claim || "(no claim)"),
      paragraph((node.label || step.ref || "?") + " · " + stepStatus(step) +
        " · " + (step.confidence || "?") +
        ((step.evidence_ids || []).length
          ? " · evidence " + step.evidence_ids.join(",") : " · no evidence"),
        { fg: color[stepStatus(step)] }),
    ];
    if (node.detail) panelLines.push(paragraph(node.detail, { fg: t.muted }));
  }

  const title = "causal-graph · " + (meta.title || "untitled") +
    "  " + (steps.length ? selected + 1 : 0) + "/" + steps.length +
    (unknowns.length ? "  !" + unknowns.length + " unknown" : "");
  return v_flex([
    text(title, { bold: true, fg: t.accent }),
    paragraph(sourceLabel +
      (meta.first_bad_time ? " · first bad " + meta.first_bad_time : "") +
      (filter !== "all" ? " · filter " + filter : ""),
      { fg: t.muted }),
    paragraph("j/k · Enter panel · Esc · click · prefix+]/[ bad",
      { fg: t.muted }),
    div(rows, { title: " steps ", padding: 1, weight: 6 }),
    div(panelLines, {
      title: " " + panel + (step ? " · step " + step.n : "") + " ",
      padding: 1, weight: 5,
    }),
    h_flex([
      button("< bad", "causal_prev_bad", { weight: 9 }),
      button("bad >", "causal_next_bad", { weight: 9 }),
      button("proof", "causal_evidence", { weight: 9 }),
      button("unknowns", "causal_unknowns", { weight: 12 }),
    ], { gap: 1 }),
    h_flex([
      button("filter:" + filter, "causal_filter", { weight: 14 }),
      button("reload", "causal_reload", { weight: 10 }),
      button(ascii ? "unicode" : "ascii", "causal_ascii", { weight: 11 }),
      ...jsonFiles.map((name) =>
        button(name, "causal_load:" + name, { weight: name.length + 2 })),
    ], { gap: 1 }),
    // Main-place mods share the bottom row with the pane
    // prompt; keep a blank row there so buttons stay readable.
    text("", { fg: t.muted }),
  ], { gap: 0 });
}
