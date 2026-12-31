#!/usr/bin/env node
// Import tests for mods/causal-graph/flow.js (refs #625,
// tolerant import refs #773, current step refs #778).
// Run: node scripts/test-causal-graph-flow.mjs
import { readFileSync } from "node:fs";
import { isFlowJson, parseFlow, FLOW_NOTE }
  from "../mods/causal-graph/flow.js";
import { mermaidExport } from "../mods/causal-graph/mermaid.js";
import { flowchartSvg } from "../mods/causal-graph/flowchart.js";

let pass = 0, fail = 0;
const check = (name, ok, extra = "") => {
  console.log((ok ? "PASS " : "FAIL ") + name + (ok ? "" : " " + extra));
  ok ? pass++ : fail++;
};
const throws = (name, fn, needle) => {
  try { fn(); check(name, false, "no throw"); }
  catch (e) { check(name, String(e.message).includes(needle), e.message); }
};

const example = JSON.parse(readFileSync(
  new URL("../mods/causal-graph/example-flow.json", import.meta.url),
  "utf8"));
check("example is flow json", isFlowJson(example));
check("causal v1 is not flow json",
  !isFlowJson({ schema: "causal-graph/v1", nodes: [], steps: [] }));
check("causal v1 with stray flow{} is not flow json",
  !isFlowJson({ schema: "causal-graph/v1", flow: { nodes: [] },
    nodes: [], steps: [] }));
check("empty-nodes manifest is flow json",
  isFlowJson({ schema: 1, flow: { nodes: [] } }) &&
  isFlowJson({ schema: 1, flow: {} }));

const g = parseFlow(example, "example-flow.json");
check("title/agent header", g.meta.title === "Synthetic release flow" &&
  g.meta.agent === "example-agent");
check("inputs panel data", g.inputs.length === 2 &&
  g.inputs[0].required === true && g.inputs[0].type === "text" &&
  g.inputs[1].type === "paths" && g.inputs[1].required === false);
const byId = Object.fromEntries(g.nodes.map((n) => [n.id, n]));
check("decision diamond", byId.checks.shape === "diamond" &&
  byId.checks.kind === "decision");
check("job box + monitor badge", byId.build.shape === "rect" &&
  byId.build.monitor === true && byId.build.summary.includes("monitor"));
check("no status invented", g.nodes.every((n) => n.status === "unknown"));
check("example flow.current is build (doing, refs #778)",
  g.current === "build" && byId.build.current === true &&
  g.nodes.filter((n) => n.current).length === 1);
check("end terminal nodes: box + summary end",
  byId.done.kind === "end" && byId.done.shape === "rect" &&
  byId.done.summary === "end" && byId.stop.kind === "end" &&
  byId.stop.summary === "end");
check("guide shown from manifest", g.meta.guide.includes("Synthetic example"));
check("stepper node order, unknown confidence, no evidence",
  g.steps.map((s) => s.ref).join(",") ===
    "start,checks,build,publish,stop,done" &&
  g.steps.every((s) => s.confidence === "unknown" &&
    s.evidence_ids.length === 0));
check("honest unknowns note", g.unknowns[0].question === FLOW_NOTE);
const edgeKey = (e) => [e.from, e.to, e.label].join("|");
check("tolerant edges + yes/no branches",
  ["start|checks|", "checks|build|yes", "checks|stop|no",
   "build|publish|artifact", "publish|done|"].every((k) =>
    g.edges.map(edgeKey).includes(k)),
  JSON.stringify(g.edges.map(edgeKey)));
check("mermaid export works", mermaidExport(g).text.includes(
  "checks -->|yes| build") && mermaidExport(g).fallback === false);
const svg = flowchartSvg(g, "build", "example-flow.json");
check("flowchart svg labels + monitor badge + regions",
  svg.svg.includes("Checks pass?") && svg.svg.includes("monitor") &&
  svg.regions.length === 6 &&
  svg.svg.includes("Done") && svg.svg.includes("end") &&
  svg.regions.find((r) => r.id === "build").active === true);
const svgCur = flowchartSvg(g, "done", "example-flow.json", "build");
check("svg current marker distinct from selected ring",
  svgCur.svg.includes("▶") &&
  svgCur.regions.find((r) => r.id === "build").current === true &&
  svgCur.regions.find((r) => r.id === "done").active === true);

// links/transitions + source/target + on + next + status honoured
const alt = parseFlow({
  schema: 1, title: "Alt",
  flow: {
    nodes: [
      { id: "a", label: "A", status: "ok", next: "b" },
      { id: "b", label: "B", kind: "job" },
      { id: "c", label: "C" },
    ],
    links: [{ source: "b", target: "c", on: "done" }],
    transitions: [{ from: "a", to: "c", label: "skip" }],
  },
}, "alt.json");
check("links/transitions/next/on", alt.edges.map(edgeKey).sort().join(";") ===
  "a|b|;a|c|skip;b|c|done", JSON.stringify(alt.edges));
check("optional status honoured, rest unknown",
  alt.nodes[0].status === "ok" && alt.nodes[1].status === "unknown");

// Empty-nodes manifest imports (refs #773): title/agent/
// guide/inputs, no graph, honest note, not causal-graph/v1.
const emptyExample = JSON.parse(readFileSync(
  new URL("../mods/causal-graph/example-flow-empty.json", import.meta.url),
  "utf8"));
const empty = parseFlow(emptyExample, "example-flow-empty.json");
check("empty manifest imports title/agent/guide/inputs",
  empty.no_nodes === true && empty.nodes.length === 0 &&
  empty.steps.length === 0 && empty.edges.length === 0 &&
  empty.meta.title === "Synthetic empty flow manifest" &&
  empty.meta.agent === "example-agent" &&
  empty.meta.guide.includes("no graph") &&
  empty.meta.guide.includes("Add flow.nodes") &&
  empty.inputs.length === 1 && empty.inputs[0].required === true);
check("empty manifest honest no-nodes note",
  empty.unknowns[0].question.includes("no nodes") &&
  empty.meta.verdict.includes("no nodes"));
check("empty manifest mermaid + svg honest, no fallback chain",
  mermaidExport(empty).fallback === false &&
  mermaidExport(empty).text.includes("no nodes in source") &&
  flowchartSvg(empty, null, "x.json").regions.length === 0 &&
  flowchartSvg(empty, null, "x.json").svg.includes("no nodes"));
const omitted = parseFlow({ schema: 1, title: "Omitted", flow: {} },
  "omitted.json");
check("flow{} with omitted nodes imports as empty manifest",
  omitted.no_nodes === true && omitted.meta.title === "Omitted");

// Current step (refs #778): flow.current canonical,
// status "running" alias, conflicts named, none = null.
const cur = parseFlow({ schema: 1, flow: {
  current: "b",
  nodes: [{ id: "a", status: "ok" }, { id: "b", status: "bad" }],
} }, "cur.json");
check("flow.current canonical, bad status kept",
  cur.current === "b" && cur.nodes[1].current === true &&
  cur.nodes[1].status === "bad");
const runAlias = parseFlow({ schema: 1, flow: {
  nodes: [{ id: "a", status: "ok" }, { id: "b", status: "running" }],
} }, "run.json");
check("status running alias canonicalized, colour unknown",
  runAlias.current === "b" && runAlias.nodes[1].current === true &&
  runAlias.nodes[1].status === "unknown");
const bothSame = parseFlow({ schema: 1, flow: { current: "b",
  nodes: [{ id: "a" }, { id: "b", status: "running" }] } }, "both.json");
check("flow.current + running agreeing ok", bothSame.current === "b");
check("no marker = current null, never guessed",
  alt.current === null && alt.nodes.every((n) => !n.current));
check("empty manifest current null", empty.current === null);
// Reload moves current: re-parsing an updated file (the
// mod reload path) yields the new marker.
const moved = parseFlow({ schema: 1, flow: { current: "a",
  nodes: [{ id: "a" }, { id: "b", status: "ok" }] } }, "cur.json");
check("reload moves current", moved.current === "a" &&
  moved.nodes[0].current === true && !moved.nodes[1].current);

// Honest errors, no partial graph
throws("dangling edge named", () => parseFlow({
  flow: { nodes: [{ id: "a" }],
    edges: [{ from: "a", to: "ghost" }] },
}, "x.json"), "dangling edge to unknown node \"ghost\"");
throws("dangling branch named", () => parseFlow({
  flow: { nodes: [{ id: "a", kind: "decision", yes: "ghost" }] },
}, "x.json"), "node a.yes: dangling edge");
throws("unsupported edge shape named", () => parseFlow({
  flow: { nodes: [{ id: "a" }], edges: [{ a: "a" }] },
}, "x.json"), "unsupported edge shape");
throws("bad kind named, accepted kinds listed", () => parseFlow({
  flow: { nodes: [{ id: "a", kind: "task" }] },
}, "x.json"), "kind \"task\" (want step|decision|job|end)");
throws("bad status named", () => parseFlow({
  flow: { nodes: [{ id: "a", status: "green" }] },
}, "x.json"), "status \"green\"");
throws("bad input type named", () => parseFlow({
  inputs: [{ id: "i", type: "file" }],
  flow: { nodes: [{ id: "a" }] },
}, "x.json"), "type \"file\"");
throws("duplicate node named", () => parseFlow({
  flow: { nodes: [{ id: "a" }, { id: "a" }] },
}, "x.json"), "duplicate node id \"a\"");
throws("empty manifest dangling edge still named", () => parseFlow({
  flow: { nodes: [], edges: [{ from: "a", to: "b" }] },
}, "x.json"), "dangling edge from unknown node \"a\"");
throws("empty manifest unsupported edge shape still named", () => parseFlow({
  flow: { nodes: [], edges: [{ a: "a" }] },
}, "x.json"), "unsupported edge shape");
throws("nodes not array named", () => parseFlow({
  flow: { nodes: "a" },
}, "x.json"), "flow.nodes is not an array");
throws("unknown flow.current named", () => parseFlow({
  flow: { current: "ghost", nodes: [{ id: "a" }] },
}, "x.json"), "flow.current unknown node \"ghost\"");
throws("multiple running named", () => parseFlow({
  flow: { nodes: [{ id: "a", status: "running" },
    { id: "b", status: "running" }] },
}, "x.json"), "multiple running nodes");
throws("running vs flow.current conflict named", () => parseFlow({
  flow: { current: "a",
    nodes: [{ id: "a" }, { id: "b", status: "running" }] },
}, "x.json"), "conflicts with flow.current");
throws("flow.current bad shape named", () => parseFlow({
  flow: { current: { id: "a" }, nodes: [{ id: "a" }] },
}, "x.json"), "flow.current unsupported shape");
throws("empty manifest flow.current still named", () => parseFlow({
  flow: { current: "a", nodes: [] },
}, "x.json"), "flow.current unknown node");
throws("bad guide shape named", () => parseFlow({
  guide: 42, flow: { nodes: [] },
}, "x.json"), "guide unsupported shape 42");

console.log(pass + " pass, " + fail + " fail");
process.exit(fail ? 1 : 0);
