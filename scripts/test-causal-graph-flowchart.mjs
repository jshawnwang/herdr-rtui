#!/usr/bin/env node
// Flowchart SVG tests (refs #567): preview palette/geometry,
// stroke-font label paths (no <text> dependency), diamond +
// yes/no branches, sample status colours, honest fallbacks.
import { readFileSync } from "node:fs";
import { flowchartSvg, textPath } from "../mods/causal-graph/flowchart.js";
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
check("no <text> dependency (resvg has no fonts)", !flow.svg.includes("<text"));
check("labels are stroke paths",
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

check("non-ascii label degrades to ? path",
  textPath("中文", 0, 10, 14, "#fff").length > 0);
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

console.log(`\n${pass} pass, ${fail} fail`);
process.exit(fail ? 1 : 0);
