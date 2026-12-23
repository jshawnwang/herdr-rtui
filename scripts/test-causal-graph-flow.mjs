#!/usr/bin/env node
// Import tests for mods/causal-graph/flow.js (refs #625).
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
check("stepper node order, unknown confidence, no evidence",
  g.steps.map((s) => s.ref).join(",") ===
    "start,checks,build,publish,stop" &&
  g.steps.every((s) => s.confidence === "unknown" &&
    s.evidence_ids.length === 0));
check("honest unknowns note", g.unknowns[0].question === FLOW_NOTE);
const edgeKey = (e) => [e.from, e.to, e.label].join("|");
check("tolerant edges + yes/no branches",
  ["start|checks|", "checks|build|yes", "checks|stop|no",
   "build|publish|artifact"].every((k) =>
    g.edges.map(edgeKey).includes(k)),
  JSON.stringify(g.edges.map(edgeKey)));
check("mermaid export works", mermaidExport(g).text.includes(
  "checks -->|yes| build") && mermaidExport(g).fallback === false);
const svg = flowchartSvg(g, "build", "example-flow.json");
check("flowchart svg labels + monitor badge + regions",
  svg.svg.includes("Checks pass?") && svg.svg.includes("monitor") &&
  svg.regions.length === 5 &&
  svg.regions.find((r) => r.id === "build").active === true);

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
throws("bad kind named", () => parseFlow({
  flow: { nodes: [{ id: "a", kind: "task" }] },
}, "x.json"), "kind \"task\"");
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
throws("empty nodes named", () => parseFlow({
  flow: { nodes: [] },
}, "x.json"), "flow.nodes[] missing or empty");

console.log(pass + " pass, " + fail + " fail");
process.exit(fail ? 1 : 0);
