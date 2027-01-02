#!/usr/bin/env node
// Flowchart tests: cells data (refs #690) + SVG
// (refs #567/#570): preview palette/
// geometry, real-font <text> labels + stroke fallback layer
// (host keeps one by font availability), fit-to-box,
// diamond + yes/no branches, honest fallbacks.
import { readFileSync } from "node:fs";
import { flowchartData, flowchartSvg, backEdges, textPath, fitText } from "../mods/causal-graph/flowchart.js";
import { parseMermaid } from "../mods/causal-graph/mermaid.js";

let pass = 0, fail = 0;
const check = (name, ok) => {
  console.log((ok ? "PASS " : "FAIL ") + name);
  ok ? pass++ : fail++;
};
const example = parseMermaid(
  readFileSync(new URL("../mods/causal-graph/example.mmd", import.meta.url), "utf8"),
  "example.mmd");
check("diamond shape survives import",
  example.nodes.find((n) => n.id === "check")?.shape === "diamond");
check("quoted diamond label unquoted",
  example.nodes.find((n) => n.id === "check")?.label === "Config valid?");

const flow = flowchartSvg(example, "check", "causal-graph.mmd");
check("preview bg", flow.svg.includes('fill="#0b0e14"'));
check("ok palette", flow.svg.includes("#12351f") && flow.svg.includes("#39ff14"));
check("bad palette", flow.svg.includes("#3d1620") && flow.svg.includes("#ff5f56"));
check("unknown palette", flow.svg.includes("#2a2f3a") && flow.svg.includes("#9aa7bd"));
check("diamond polygon", flow.svg.includes("<polygon"));
check("arrows", (flow.svg.match(/<polygon/g) || []).length >= 4);
check("real-font text layer present",
  flow.svg.includes("<!--hr-font-text-->") &&
  flow.svg.includes('font-family="sans-serif"') &&
  flow.svg.includes(">Config valid?</text>"));
check("stroke fallback layer present",
  flow.svg.includes("<!--hr-font-fallback-->") &&
  (flow.svg.match(/stroke-linecap="round"/g) || []).length > 10);
check("svg under 64KiB cap", flow.svg.length < 64 * 1024);
check("title carried for alt", flow.title.length > 0);

const sample = JSON.parse(readFileSync(
  new URL("../mods/causal-graph/sample.json", import.meta.url), "utf8"));
const sflow = flowchartSvg(sample, "sync", "sample");
check("sample renders + under cap",
  sflow.svg.includes("<svg") && sflow.svg.length < 64 * 1024);
check("sample not step-chain fallback", sflow.fallback === false);

const noEdges = flowchartSvg(
  { meta: { title: "t" }, nodes: [], steps: [{ ref: "a" }, { ref: "b" }],
    edges: [] }, "a", "x");
check("empty edges = labelled step chain", noEdges.fallback === true);

const cycle = flowchartSvg(
  { meta: {}, nodes: [{ id: "a", label: "A", status: "ok" },
      { id: "b", label: "B", status: "bad" }],
    edges: [{ from: "a", to: "b" }, { from: "b", to: "a" }], steps: [] },
  "a", "x");
check("cycle terminates", cycle.svg.includes("<svg"));

const evil = flowchartSvg(
  { meta: { title: "<script>" },
    nodes: [{ id: "a", label: "<img onerror=x>", status: "ok" }],
    edges: [], steps: [] }, "a", "x");
check("labels never reach SVG unescaped",
  !evil.svg.includes("<script>") && !evil.svg.includes("<img"));

check("non-ascii stroke fallback degrades to ? path",
  textPath("中文", 0, 10, 14, "#fff").length > 0);
const cjk = flowchartSvg(
  { meta: { title: "測試" },
    nodes: [{ id: "a", label: "中文節點", status: "ok",
      summary: "摘要正常" }],
    edges: [], steps: [] }, "a", "x");
check("non-ascii kept in real-font layer",
  cjk.svg.includes(">中文節點</text>") && cjk.svg.includes(">摘要正常</text>"));
const long = fitText("a very long label that cannot fit the box",
  20, 160, 12);
check("long label shrinks/ellipsizes to fit",
  long.width <= 160 && long.text.endsWith("..."));
const longFlow = flowchartSvg(
  { meta: {},
    nodes: [{ id: "a", status: "ok",
      label: "a very long node label that would overflow its box",
      summary: "and a summary that is also far too long for the box" }],
    edges: [], steps: [] }, "a", "x");
check("long labels ellipsized in svg, under cap",
  longFlow.svg.includes("...</text>") && longFlow.svg.length < 64 * 1024);
check("empty graph still draws title panel",
  flowchartSvg({ meta: {}, nodes: [], edges: [], steps: [] }, null, "x")
    .svg.includes("#0b0e14"));

// Click regions (refs #573): one normalized rect per
// node, selected marked active, diamond = bounding box.
check("regions one per node", flow.regions.length === 4);
check("regions normalized",
  flow.regions.every((r) => r.x >= 0 && r.y >= 0 &&
    r.x + r.w <= 1.001 && r.y + r.h <= 1.001 && r.w > 0 && r.h > 0));
check("selected region active",
  flow.regions.find((r) => r.id === "check")?.active === true &&
  flow.regions.filter((r) => r.active).length === 1);
check("selected ring drawn", (flow.svg.match(/stroke-width="2"\/>/g) || []).length >= 1);
check("sample regions cover steps",
  sflow.regions.length === sample.nodes.length);

// Cell-mode data (refs #690): same normalization both
// painters share; 40-node graph stays declarative data,
// no SVG string and no 64 KiB cap in cells mode.
const big = {
  meta: { title: "big" },
  nodes: Array.from({ length: 40 }, (_, i) => ({
    id: "n" + i, label: "Step " + i, status: "ok", summary: "s" + i })),
  edges: Array.from({ length: 39 }, (_, i) => ({
    from: "n" + i, to: "n" + (i + 1), label: "then" })),
  steps: [],
};
const bigData = flowchartData(big);
check("cells data 40 nodes declarative",
  bigData.nodes.length === 40 && bigData.edges.length === 39 &&
  !bigData.fallback);
check("cells data sample matches svg nodes",
  flowchartData(sample).nodes.length === sflow.regions.length);
check("cells data step-chain fallback labelled",
  flowchartData({ nodes: [], edges: [],
    steps: [{ ref: "a" }, { ref: "b" }] }).fallback === true);

// Loop/back edges (refs #848): synthetic fixture
// start -> check -> decision -retry-> check plus
// staggered branch rows below. Retry must not inflate
// layers: start adjacent above check, height = forward
// layers only, side return labelled "retry \u21a9".
const loopGraph = {
  meta: { title: "loop" },
  nodes: [
    { id: "start", label: "Collect inputs", status: "ok" },
    { id: "check", label: "Preflight check", status: "ok" },
    { id: "decision", label: "Fix or stop?", status: "unknown",
      shape: "diamond" },
    { id: "left", label: "Branch left", status: "ok" },
    { id: "right", label: "Branch right", status: "ok" },
    { id: "leafL", label: "Leaf left", status: "ok" },
    { id: "leafR", label: "Leaf right", status: "ok" },
  ],
  edges: [
    { from: "start", to: "check" },
    { from: "check", to: "decision" },
    { from: "decision", to: "check", label: "retry" },
    { from: "decision", to: "left", label: "yes" },
    { from: "decision", to: "right", label: "no" },
    { from: "left", to: "leafL" },
    { from: "right", to: "leafR" },
  ],
  steps: [],
};
const loopData = flowchartData(loopGraph);
check("back edge detected exactly once",
  backEdges(loopData.nodes, loopData.edges).size === 1 &&
  backEdges(loopData.nodes, loopData.edges).has(2));
check("acyclic graph has no back edges",
  backEdges(flowchartData(sample).nodes,
    flowchartData(sample).edges).size === 0);
const loop = flowchartSvg(loopGraph, "check", "loop");
const regionY = (id) => loop.regions.find((r) => r.id === id).y;
check("loop start adjacent above check",
  regionY("start") < regionY("check") &&
  regionY("check") - regionY("start") <
    (regionY("decision") - regionY("check")) * 1.6);
const loopAcyclic = flowchartSvg(
  { ...loopGraph,
    edges: loopGraph.edges.filter((e) => e.label !== "retry") },
  "check", "loop");
check("loop height equals acyclic height (forward only)",
  loop.height === loopAcyclic.height);
check("retry side return labelled",
  loop.svg.includes(">retry \u21a9</text>"));
check("loop regions normalized + clickable",
  loop.regions.length === 7 &&
  loop.regions.every((r) => r.x >= 0 && r.x + r.w <= 1.001 &&
    r.y + r.h <= 1.001));

console.log(`\n${pass} pass, ${fail} fail`);
process.exit(fail ? 1 : 0);
