// Generic flow JSON import for causal-graph (refs #625).
// Pure function, no host APIs: mod.js renders, this converts
// a workflow/manifest definition into causal-graph/v1 so the
// stepper, flowchart panel, node click and Mermaid export all
// work unchanged. Generic shape only:
//
//   { "schema": 1, "title": "...", "agent": "...",
//     "inputs": [{ "id", "label", "type": "text|paths",
//                  "required": true, "placeholder" }],
//     "flow": { "nodes": [{ "id", "label",
//                 "kind": "step|decision|job", "monitor": true }],
//               "edges": [...] } }
//
// Mapping: decision = diamond, step/job = box, monitor =
// badge. Title/agent go to the header, inputs to their own
// panel (values are never required or read). No status in
// the file = unknown, never invented ok/bad; an optional
// node status (ok/bad/unknown/info) is honoured. Edges are
// tolerant: edges|links|transitions arrays with from/to or
// source/target and optional label/on, plus node-level
// next/yes/no branch fields. Anything unsupported or
// dangling is a load error naming it — never a silent
// partial graph. Steps are node order, confidence unknown,
// evidence empty: a flow definition claims neither.

export const FLOW_NOTE =
  "imported from flow JSON: no evidence/confidence in source";
const STATUSES = ["ok", "bad", "unknown", "info"];
const KINDS = ["step", "decision", "job"];

const str = (v) => (typeof v === "string" ? v.trim() : "");
const isObj = (v) => !!v && typeof v === "object" && !Array.isArray(v);

export function isFlowJson(g) {
  return isObj(g) && isObj(g.flow) && Array.isArray(g.flow.nodes);
}

export function parseFlow(g, sourceName) {
  const fail = (why) => { throw new Error(sourceName + ": " + why); };
  if (!isObj(g)) fail("not a JSON object");
  if (g.schema !== undefined && g.schema !== 1 && g.schema !== "1")
    fail("schema is " + JSON.stringify(g.schema) +
      ", want 1 (generic flow) or \"causal-graph/v1\"");
  if (!isObj(g.flow)) fail("flow{} missing");
  const rawNodes = g.flow.nodes;
  if (!Array.isArray(rawNodes) || !rawNodes.length)
    fail("flow.nodes[] missing or empty");

  const nodes = [], byId = new Map();
  rawNodes.forEach((raw, i) => {
    if (!isObj(raw)) fail("flow.nodes[" + i + "] is not an object");
    const id = str(raw.id) || (typeof raw.id === "number" ? String(raw.id) : "");
    if (!id) fail("flow.nodes[" + i + "] has no id");
    if (byId.has(id)) fail("duplicate node id " + JSON.stringify(id));
    const kind = str(raw.kind) || "step";
    if (!KINDS.includes(kind))
      fail("node " + id + ": kind " + JSON.stringify(raw.kind) +
        " (want step|decision|job)");
    let status = "unknown";
    if (raw.status !== undefined) {
      if (!STATUSES.includes(raw.status))
        fail("node " + id + ": status " + JSON.stringify(raw.status) +
          " (want ok|bad|unknown|info)");
      status = raw.status;
    }
    const monitor = raw.monitor === true;
    const node = {
      id,
      label: str(raw.label) || str(raw.title) || id,
      status,
      kind,
      monitor,
      shape: kind === "decision" ? "diamond" : "rect",
      summary: [kind === "step" ? "" : kind, monitor ? "monitor" : ""]
        .filter(Boolean).join(" · "),
      detail: str(raw.detail) || str(raw.description) ||
        ("Imported from flow JSON (" + sourceName + ")."),
    };
    byId.set(id, node); nodes.push(node);
  });

  const edges = [], seenEdge = new Set();
  const addEdge = (from, to, label, where) => {
    if (!byId.has(from))
      fail(where + ": dangling edge from unknown node " +
        JSON.stringify(from));
    if (!byId.has(to))
      fail(where + ": dangling edge to unknown node " +
        JSON.stringify(to) + " (from " + JSON.stringify(from) + ")");
    const key = from + "\0" + to + "\0" + label;
    if (seenEdge.has(key)) return;
    seenEdge.add(key);
    edges.push({ from, to, label, status: byId.get(to).status });
  };
  const edgeId = (v) =>
    str(v) || (typeof v === "number" ? String(v) : "");

  for (const key of ["edges", "links", "transitions"]) {
    const list = g.flow[key];
    if (list === undefined) continue;
    if (!Array.isArray(list)) fail("flow." + key + " is not an array");
    list.forEach((raw, i) => {
      const where = "flow." + key + "[" + i + "]";
      if (!isObj(raw)) fail(where + " is not an object");
      const from = edgeId(raw.from ?? raw.source);
      const to = edgeId(raw.to ?? raw.target);
      if (!from || !to)
        fail(where + ": unsupported edge shape " +
          JSON.stringify(raw) + " (want from/to or source/target)");
      addEdge(from, to, str(raw.label) || str(raw.on), where);
    });
  }
  // Node-level branch fields: next (plain), yes/no (decision).
  rawNodes.forEach((raw) => {
    const from = edgeId(raw.id);
    for (const field of ["next", "yes", "no"]) {
      const v = raw[field];
      if (v === undefined || v === null) continue;
      const targets = Array.isArray(v) ? v : [v];
      for (const t of targets) {
        const to = edgeId(isObj(t) ? (t.to ?? t.target ?? t.id) : t);
        if (!to)
          fail("node " + from + ": unsupported " + field + " target " +
            JSON.stringify(t));
        addEdge(from, to,
          field === "next" ? (isObj(t) ? str(t.label) || str(t.on) : "")
            : field,
          "node " + from + "." + field);
      }
    }
  });

  const inputs = [];
  if (g.inputs !== undefined) {
    if (!Array.isArray(g.inputs)) fail("inputs is not an array");
    g.inputs.forEach((raw, i) => {
      if (!isObj(raw)) fail("inputs[" + i + "] is not an object");
      const id = str(raw.id) || "input" + (i + 1);
      const type = str(raw.type) || "text";
      if (type !== "text" && type !== "paths")
        fail("input " + id + ": type " + JSON.stringify(raw.type) +
          " (want text|paths)");
      inputs.push({
        id,
        label: str(raw.label) || id,
        type,
        required: raw.required === true,
        placeholder: str(raw.placeholder),
      });
    });
  }

  return {
    schema: "causal-graph/v1",
    meta: {
      title: str(g.title) || sourceName,
      agent: str(g.agent),
      confidence: "unknown",
      verdict: FLOW_NOTE,
    },
    inputs,
    nodes, edges,
    steps: nodes.map((n, i) => ({
      n: i + 1, ref: n.id, confidence: "unknown", evidence_ids: [],
      claim: n.summary ? n.label + " (" + n.summary + ")" : n.label,
    })),
    evidence: [],
    unknowns: [{ question: FLOW_NOTE,
      why_stopped: "Flow definition has no evidence or confidence fields.",
      next_check: "Record evidence in causal-graph/v1 JSON if needed." }],
  };
}
