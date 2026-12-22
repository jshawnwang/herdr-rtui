#!/usr/bin/env node
// Round-trip + subset tests for mods/causal-graph/mermaid.js
// (refs #558). Run: node scripts/test-causal-graph-mermaid.mjs
import { readFileSync } from "node:fs";
import { mermaidExport, parseMermaid, IMPORT_NOTE }
  from "../mods/causal-graph/mermaid.js";

let pass = 0, fail = 0;
const check = (name, ok, extra = "") => {
  console.log((ok ? "PASS " : "FAIL ") + name + (ok ? "" : " " + extra));
  ok ? pass++ : fail++;
};
const sample = JSON.parse(readFileSync(
  new URL("../mods/causal-graph/sample.json", import.meta.url), "utf8"));

// Export shape
const out = mermaidExport(sample);
check("export header", out.text.startsWith("flowchart TD\n"));
check("export not fallback", out.fallback === false &&
  out.text.includes("%% edges: from source"));
check("export classDefs", ["ok", "bad", "unknown", "info"].every(
  (c) => out.text.includes("classDef " + c + " ")));
check("export label+summary",
  out.text.includes('config["Config value · stale value"]'));
check("export edge label", out.text.includes("writer -->|write| config"));
check("export class lines", out.text.includes("class input ok") &&
  out.text.includes("class writer unknown"));

// Round-trip: same node ids/labels/summary/status + edges
const back = parseMermaid(out.text, "roundtrip.mmd");
const nodeKey = (n) => [n.id, n.label, n.summary || "", n.status].join("|");
check("round-trip nodes",
  JSON.stringify(back.nodes.map(nodeKey).sort()) ===
  JSON.stringify(sample.nodes.map(nodeKey).sort()),
  JSON.stringify(back.nodes.map(nodeKey)));
const edgeKey = (e) => [e.from, e.to, e.label || ""].join("|");
check("round-trip edges",
  JSON.stringify(back.edges.map(edgeKey).sort()) ===
  JSON.stringify(sample.edges.map(edgeKey).sort()),
  JSON.stringify(back.edges.map(edgeKey)));
check("import honest unknowns", back.unknowns[0].question === IMPORT_NOTE &&
  back.steps.every((s) => s.confidence === "unknown" &&
    s.evidence_ids.length === 0) && back.evidence.length === 0);
check("import steps node order",
  back.steps.map((s) => s.ref).join(",") ===
  back.nodes.map((n) => n.id).join(","));

// Step-chain fallback labelled
const noEdges = { ...sample, edges: [] };
const fb = mermaidExport(noEdges);
check("fallback labelled", fb.fallback === true &&
  fb.text.includes("step-chain fallback") &&
  fb.text.includes("input -->|then| config"));

// Import subset forms
const sub = parseMermaid(`%% comment
graph LR
  a["Alpha"]:::ok -->|goes| b(Beta):::bad
  b --- c{Gamma}
  d[Delta]
  class c,d info
  classDef info fill:#000
`, "sub.mmd");
check("subset forms", sub.nodes.length === 4 &&
  sub.nodes.find((n) => n.id === "a").status === "ok" &&
  sub.nodes.find((n) => n.id === "b").label === "Beta" &&
  sub.nodes.find((n) => n.id === "c").status === "info" &&
  sub.edges.length === 2 && sub.edges[0].label === "goes");
check("no class = unknown",
  parseMermaid("flowchart TD\n  x[X]\n", "x.mmd").nodes[0].status === "unknown");

// Unsupported lines error honestly, naming the line
for (const [name, src] of [
  ["subgraph", "flowchart TD\n  subgraph S\n  a[A]\n  end\n"],
  ["bad direction", "flowchart BT\n  a[A]\n"],
  ["bad class", "flowchart TD\n  a[A]:::warn\n"],
  ["style", "flowchart TD\n  a[A]\n  style a fill:#f00\n"],
  ["click", "flowchart TD\n  a[A]\n  click a \"https://example.invalid\"\n"],
]) {
  try {
    parseMermaid(src, "bad.mmd");
    check("unsupported " + name, false, "no error");
  } catch (e) {
    check("unsupported " + name, /line \d+/.test(e.message), e.message);
  }
}

// Shipped simple flowchart example imports honestly
const example = parseMermaid(readFileSync(
  new URL("../mods/causal-graph/example.mmd", import.meta.url), "utf8"),
  "example.mmd");
check("example nodes/status", example.nodes.length === 4 &&
  example.nodes.map((n) => n.id + ":" + n.status).join(",") ===
  "start:ok,check:unknown,run:ok,fail:bad",
  JSON.stringify(example.nodes));
check("example edges", example.edges.length === 3 &&
  example.edges.map(edgeKey).join(",") ===
  "start|check|,check|run|yes,check|fail|no",
  JSON.stringify(example.edges));
check("example honest import",
  example.unknowns[0].question === IMPORT_NOTE &&
  example.steps.length === 4 &&
  example.steps.every((s) => s.confidence === "unknown" &&
    s.evidence_ids.length === 0) && example.evidence.length === 0);

console.log(`\n${pass} pass, ${fail} fail`);
process.exit(fail ? 1 : 0);
