// causal-graph — read-only viewer for causal-graph/v1 JSON
// (refs #558): a pane causal stepper, not a drawn flowchart.
// Steps are numbered claims with status, confidence, evidence
// and honest unknowns; the detail panel wraps the full claim.
//
// Input: `causal-graph.json` in the selected terminal's
// workdir (guarded readFile(), read-only, 64 KiB cap; a
// generic flow/manifest JSON imports directly too, refs
// #625/#773, see flow.js: kind "end" terminal node, and
// an empty-nodes manifest shows title/agent/guide/inputs
// with an honest no-nodes note instead of a graph), else
// `causal-flow.json`, else
// `causal-graph.mmd` (Mermaid subset, see mermaid.js), or any
// other workdir *.json/*.mmd picked by click, or props().path
// when opened as an overlay. With no file it shows the
// synthetic sample (sample.json, same data embedded below).
// The mermaid button shows flowchart text to copy (export);
// there is no guarded write-file host API (writeTextFile is
// unsupported), so nothing is written. Imported Mermaid has
// no evidence/confidence and says so; unsupported lines are
// a load error naming the line, never a partial graph.
// No network, no domain logic: the viewer only renders
// what the source claims.
//
// The graph button draws the flowchart in terminal
// cells by default (host flowchart() node, refs #690:
// layered boxes + orthogonal edges, no graphics
// protocol, works SSH/Android/plain terminals, wide
// layers pan to the selection). A cells|pixels toggle
// in the graph panel switches to SVG pixels
// (image({svg}) inline, refs #567: kitty/Rio real pixels,
// honest alt + stepper/mermaid fallback elsewhere).
// Flowchart nodes are clickable in both modes (cell rect
// / image click regions, refs #573): click a node
// selects its step; selected node is bold/ringed. In
// cells mode the host widget owns mouse pan (refs #774):
// drag pans both axes (drag from a node pans, release
// within 1 cell still clicks it), wheel scrolls,
// Shift+wheel pans sideways, double-click empty graph
// resets to the selection, and j/k resyncs after a
// manual pan. Wheel over the step list scrolls the
// list window only (wheel_up/wheel_down on its div).
//
// Keys (mod pane focused): j/k + arrows move (scroll in the
// mermaid panel), Enter cycles detail/graph/evidence/
// unknowns/mermaid, Esc clears filter, prefix+] /
// prefix+[ next/prev bad-or-unknown. Plain n/p/e/u/r are not
// delivered to mods by the host, so those are click buttons.
// Click a step row to select it. Badge !n while unknowns exist.
// Run: cargo run -p herdr-rtui -- --mod mods/causal-graph/mod.js
import { action, files, props, readFile, setBadge, theme } from "herdr";
import { v_flex, h_flex, div, text, paragraph, button, image, flowchart } from "ratatui-shell";
import { mermaidExport, parseMermaid } from "./mermaid.js";
import { isFlowJson, parseFlow } from "./flow.js";
import { flowchartData, flowchartSvg } from "./flowchart.js";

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
  edges: [
    { from: "writer", to: "config", label: "write", status: "unknown" },
    { from: "config", to: "sync", label: "value", status: "bad" },
    { from: "input", to: "worker", label: "feed", status: "ok" },
    { from: "sync", to: "worker", label: "value", status: "bad" },
  ],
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
let panel = "detail";   // detail | graph | inputs | evidence | unknowns | mermaid
let graphMode = "cells"; // cells (default, #690) | pixels (#567)
let filter = "all";     // all | bad | unknown
let ascii = false;
let mermaidScroll = 0; // first export line shown in mermaid panel
let stepScroll = 0;    // first step row in the list window (#774)
let stepFollow = -1;   // selection the window last followed

function validate(g) {
  if (!g || typeof g !== "object") return "not a JSON object";
  if (g.schema !== "causal-graph/v1")
    return "schema is " + JSON.stringify(g.schema || null) +
      ", want \"causal-graph/v1\"";
  if (!Array.isArray(g.steps)) return "steps[] missing";
  // Empty steps only for an empty-nodes flow manifest
  // (refs #773); causal-graph/v1 still needs real steps.
  if (!g.steps.length && g.no_nodes !== true)
    return "steps[] missing or empty";
  if (!Array.isArray(g.nodes)) return "nodes[] missing";
  return "";
}

function loadFrom(path) {
  try {
    const file = readFile(path);
    if (file.truncated) throw new Error(path + " over 64 KiB cap");
    let g;
    if (path.endsWith(".mmd")) g = parseMermaid(file.text, path);
    else {
      const raw = JSON.parse(file.text);
      g = isFlowJson(raw) ? parseFlow(raw, path) : raw;
    }
    const bad = validate(g);
    if (bad) throw new Error(path + ": " + bad);
    graph = g; sourceLabel = path; loadError = "";
  } catch (e) {
    graph = null;
    loadError = String((e && e.message) || e);
  }
  selected = 0; stepScroll = 0; stepFollow = -1;
}

function loadSample(why) {
  graph = SAMPLE; sourceLabel = why; loadError = "";
  selected = 0; stepScroll = 0; stepFollow = -1;
}

function loadDefault() {
  const p = props() || {};
  if (p.path) { loadFrom(String(p.path)); return; }
  let names = [];
  try { names = files(".").filter((f) => !f.is_dir).map((f) => f.path); }
  catch (e) { names = []; }
  if (names.includes("causal-graph.json")) loadFrom("causal-graph.json");
  else if (names.includes("causal-flow.json")) loadFrom("causal-flow.json");
  else if (names.includes("causal-graph.mmd")) loadFrom("causal-graph.mmd");
  else loadSample("sample · no causal-graph.json/causal-flow.json/.mmd in workdir");
}
try { loadDefault(); } catch (e) {
  graph = null; loadError = String((e && e.message) || e);
}

const nodeById = () =>
  Object.fromEntries(((graph && graph.nodes) || []).map((n) => [n.id, n]));
const stepStatus = (s) => {
  const node = nodeById()[s.ref];
  return (node && node.status) || (s.confidence === "unknown" ? "unknown" : "ok");
};
const visibleSteps = () => ((graph && graph.steps) || []).filter((s) =>
  filter === "all" || stepStatus(s) === filter ||
  (filter === "unknown" && s.confidence === "unknown"));
const clamp = () => {
  const n = visibleSteps().length;
  selected = n ? Math.max(0, Math.min(selected, n - 1)) : 0;
};
const move = (d) => {
  if (panel === "mermaid" && graph) {
    const n = mermaidExport(graph).text.trimEnd().split("\n").length;
    mermaidScroll = Math.max(0, Math.min(mermaidScroll + d, n - 1));
    return;
  }
  selected += d; clamp();
};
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
const cyclePanel = () => {
  const hasInputs = graph && (graph.inputs || []).length;
  panel = panel === "detail" ? "graph"
    : panel === "graph" ? (hasInputs ? "inputs" : "evidence")
    : panel === "inputs" ? "evidence"
    : panel === "evidence" ? "unknowns"
    : panel === "unknowns" ? "mermaid" : "detail";
};
action("causal_panel", cyclePanel);
action("causal_graph", () => { panel = "graph"; });
action("causal_cells", () => { graphMode = "cells"; });
action("causal_pixels", () => { graphMode = "pixels"; });
action("causal_inputs", () => { panel = "inputs"; });
action("causal_evidence", () => { panel = "evidence"; });
action("causal_unknowns", () => { panel = "unknowns"; });
action("causal_mermaid", () => { panel = "mermaid"; mermaidScroll = 0; });
action("causal_filter", () => {
  filter = filter === "all" ? "bad" : filter === "bad" ? "unknown" : "all";
  selected = 0; stepScroll = 0; stepFollow = -1;
});
// Wheel over the step list (refs #774): scroll the list
// window only — selection and graph view stay put. The
// window follows again on the next selection change.
action("causal_steps_down", () => { stepScroll += 3; });
action("causal_steps_up", () => { stepScroll -= 3; });
action("causal_reload", () => loadDefault());
action("causal_sample", () => loadSample("synthetic sample"));
action("causal_ascii", () => { ascii = !ascii; });
action("key:j", () => move(1));
action("key:k", () => move(-1));
action("key:down", () => move(1));
action("key:up", () => move(-1));
action("key:enter", cyclePanel);
action("key:esc", () => { filter = "all"; panel = "detail"; selected = 0; });
export const hotkeys = {
  "prefix+]": "causal_next_bad",
  "prefix+[": "causal_prev_bad",
};

const ICON = {
  unicode: { ok: "✓", bad: "✗", unknown: "?", info: "i" },
  ascii: { ok: "+", bad: "x", unknown: "?", info: "i" },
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
        button("Reload", "causal_reload", { weight: 0 }),
        button("Sample", "causal_sample", { weight: 0 }),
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
  const color = { ok: t.done, bad: t.blocked, unknown: t.muted, info: t.accent };
  const meta = graph.meta || {};

  // Click actions for the visible steps + workdir JSON picker.
  steps.forEach((s, i) => action("causal_pick:" + i, () => { selected = i; }));
  // Flowchart node click (refs #573): select that node's
  // step; a filter hiding it clears so graph and stepper
  // never disagree about the selection.
  for (const n of graph.nodes || []) {
    action("causal_node:" + n.id, () => {
      let i = visibleSteps().findIndex((s) => s.ref === n.id);
      if (i < 0) {
        filter = "all";
        i = visibleSteps().findIndex((s) => s.ref === n.id);
      }
      if (i >= 0) selected = i;
    });
  }
  let jsonFiles = [];
  try {
    jsonFiles = files(".")
      .filter((f) => !f.is_dir &&
        (f.path.endsWith(".json") || f.path.endsWith(".mmd")))
      .map((f) => f.path).slice(0, 4);
  } catch (e) { jsonFiles = []; }
  for (const name of jsonFiles)
    action("causal_load:" + name, () => loadFrom(name));

  // Step list window (refs #774): at most 8 rows, so a
  // large flow leaves the graph its rows; wheel scrolls
  // the window, a selection change (j/k, click) brings
  // the selected row back into it.
  const STEP_WINDOW = 8;
  if (selected !== stepFollow) {
    stepFollow = selected;
    if (selected < stepScroll || selected >= stepScroll + STEP_WINDOW)
      stepScroll = selected - 3;
  }
  stepScroll = Math.max(0,
    Math.min(stepScroll, Math.max(0, steps.length - STEP_WINDOW)));
  const rows = steps
    .slice(stepScroll, stepScroll + STEP_WINDOW)
    .map((s, k) => {
      const i = stepScroll + k;
      const node = nodes[s.ref] || {};
      const status = stepStatus(s);
      const label = (i === selected ? ">" : " ") + s.n + " " + icon[status] +
        " " + (node.label || s.ref || "?") +
        (node.summary ? " · " + node.summary : "");
      return button(label, "causal_pick:" + i,
        { weight: 1, active: i === selected });
    });
  if (!rows.length)
    rows.push(text(graph.no_nodes
      ? "(no nodes in this flow manifest — no graph to draw)"
      : "(no " + filter + " steps — Esc clears filter)",
      { fg: t.muted }));

  let panelLines;
  if (panel === "graph" && graph.no_nodes) {
    panelLines = [
      paragraph("No nodes in this flow manifest — no graph to draw.",
        { fg: t.muted }),
      paragraph("Title, agent, guide and inputs still import; " +
        "add flow.nodes to draw a flowchart.", { fg: t.muted }),
    ];
    if (meta.guide) panelLines.push(paragraph(meta.guide));
  } else if (panel === "graph") {
    const modeRow = h_flex([
      button("cells", "causal_cells",
        { weight: 0, active: graphMode === "cells" }),
      button("pixels", "causal_pixels",
        { weight: 0, active: graphMode === "pixels" }),
      text(graphMode === "cells"
        ? " drag pan · wheel · click node · j/k"
        : " click a node · Rio/kitty pixels, fallback: alt + stepper",
        { fg: t.muted, weight: 1 }),
    ], { gap: 1 });
    try {
      if (graphMode === "cells") {
        // Declarative nodes/edges to the host flowchart
        // node (refs #690): it paints cells, click rects
        // and the selection-following viewport. No SVG is
        // built in this mode, so large graphs never hit
        // the 64 KiB inline-SVG cap.
        const data = flowchartData(graph);
        panelLines = [
          modeRow,
          flowchart(
            data.nodes.map((n) => ({
              id: n.id,
              label: n.label || n.id,
              summary: n.summary || "",
              status: n.status || "unknown",
              decision: n.shape === "diamond" ||
                String(n.label || "").trimEnd().endsWith("?"),
              monitor: !!n.monitor,
              selected: !!step && n.id === step.ref,
              action: "causal_node:" + n.id,
            })),
            data.edges,
            { weight: 9, ascii }),
        ];
      } else {
        const flow = flowchartSvg(graph, step && step.ref, sourceLabel);
        panelLines = [
          modeRow,
          image({ svg: flow.svg,
            alt: "flowchart " + flow.title +
              " (no graphics here; stepper/mermaid still work)",
            w: Math.round(flow.width), h: Math.round(flow.height),
            weight: 9,
            regions: flow.regions.map((r) => ({
              ...r, action: "causal_node:" + r.id,
            })) }),
        ];
      }
    } catch (e) {
      panelLines = [paragraph("flowchart failed: " +
        String((e && e.message) || e) + " — stepper still works",
        { fg: t.blocked })];
    }
  } else if (panel === "inputs") {
    const inputs = graph.inputs || [];
    panelLines = inputs.length
      ? [paragraph("declared inputs — values are never required or read here",
          { fg: t.muted }),
        ...inputs.map((inp) => paragraph(
          (inp.required ? "* " : "  ") + inp.label + " · " + inp.type +
          (inp.required ? " · required" : " · optional") +
          (inp.placeholder ? "\n    e.g. " + inp.placeholder : "")))]
      : [paragraph("No inputs declared in this source.", { fg: t.muted })];
  } else if (panel === "mermaid") {
    const out = mermaidExport(graph);
    const lines = out.text.trimEnd().split("\n");
    mermaidScroll = Math.max(0, Math.min(mermaidScroll, lines.length - 1));
    panelLines = [
      paragraph("Copy below (no write-file host API) · j/k scroll " +
        (mermaidScroll + 1) + "-" + lines.length + "/" + lines.length +
        (out.fallback ? " · edges: step-chain fallback" : ""),
        { fg: t.muted }),
      ...lines.slice(mermaidScroll).map((l) => paragraph(l)),
    ];
  } else if (!step) {
    panelLines = [paragraph(graph.no_nodes
      ? "No nodes in this flow manifest — no graph to draw."
      : "No step selected.", { fg: t.muted })];
    if (meta.guide) panelLines.push(paragraph(meta.guide));
    if (graph.no_nodes && (graph.inputs || []).length)
      panelLines.push(paragraph(
        "Declared inputs are in the inputs panel (Enter cycles panels).",
        { fg: t.muted }));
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
    if (meta.guide)
      panelLines.push(paragraph("guide: " + meta.guide, { fg: t.muted }));
  }

  const title = "causal-graph · " + (meta.title || "untitled") +
    "  " + (steps.length ? selected + 1 : 0) + "/" + steps.length +
    (unknowns.length ? "  !" + unknowns.length + " unknown" : "");
  return v_flex([
    text(title, { bold: true, fg: t.accent }),
    paragraph(sourceLabel +
      (meta.agent ? " · agent " + meta.agent : "") +
      (meta.first_bad_time ? " · first bad " + meta.first_bad_time : "") +
      (filter !== "all" ? " · filter " + filter : ""),
      { fg: t.muted }),
    paragraph("j/k · Enter panel · Esc · click · prefix+]/[ bad",
      { fg: t.muted }),
    div(rows, {
      // Slice range, not visible rows: flex may clip the
      // window in a short panel, so the title names the
      // scroll offset, never a visible count it cannot see.
      title: steps.length > 8
        ? " steps" + (stepScroll ? " +" + stepScroll : "") +
          " · wheel "
        : " steps ",
      padding: 1,
      weight: panel === "detail" ? 6 : 3,
      wheel_up: "causal_steps_up",
      wheel_down: "causal_steps_down",
    }),
    div(panelLines, {
      title: " " + panel + (step ? " · step " + step.n : "") + " ",
      padding: 1, weight: panel === "detail" ? 5 : 9,
    }),
    // Weight 0 = intrinsic button width (#567): rows must
    // not stretch across a large pane; spacer takes leftover.
    // Active panel button stays highlighted (refs #571):
    // host hover/pressed is automatic, active is mod-marked.
    h_flex([
      button("graph", "causal_graph",
        { weight: 0, active: panel === "graph" }),
      ...((graph.inputs || []).length
        ? [button("inputs", "causal_inputs",
            { weight: 0, active: panel === "inputs" })]
        : []),
      button("< bad", "causal_prev_bad", { weight: 0 }),
      button("bad >", "causal_next_bad", { weight: 0 }),
      button("proof", "causal_evidence",
        { weight: 0, active: panel === "evidence" }),
      button("unknowns", "causal_unknowns",
        { weight: 0, active: panel === "unknowns" }),
      text("", { weight: 1 }),
    ], { gap: 1 }),
    h_flex([
      button("filter:" + filter, "causal_filter",
        { weight: 0, active: filter !== "all" }),
      button("reload", "causal_reload", { weight: 0 }),
      button(ascii ? "unicode" : "ascii", "causal_ascii",
        { weight: 0, active: ascii }),
      button("mermaid", "causal_mermaid",
        { weight: 0, active: panel === "mermaid" }),
      text("", { weight: 1 }),
    ], { gap: 1 }),
    h_flex([
      ...jsonFiles.map((name) =>
        button(name.length > 22 ? name.slice(0, 21) + "~" : name,
          "causal_load:" + name, { weight: 0 })),
      text("", { weight: 1 }),
    ], { gap: 1 }),
    // Main-place mods share the bottom row with the pane
    // prompt; keep a blank row there so buttons stay readable.
    text("", { fg: t.muted }),
  ], { gap: 0 });
}
