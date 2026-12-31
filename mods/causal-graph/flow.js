// Generic flow JSON import for causal-graph (refs #625,
// tolerant import refs #773, current step refs #778).
// Pure function, no host APIs: mod.js renders, this converts
// a workflow/manifest definition into causal-graph/v1 so the
// stepper, flowchart panel, node click and Mermaid export all
// work unchanged. Generic shape only:
//
//   { "schema": 1, "title": "...", "agent": "...",
//     "guide": "..." (or ["...", ...]),
//     "inputs": [{ "id", "label", "type": "text|paths",
//                  "required": true, "placeholder" }],
//     "flow": { "current": "<node id>",
//               "nodes": [{ "id", "label",
//                 "kind": "step|decision|job|end",
//                 "monitor": true,
//                 "status": "ok|bad|unknown|info|running" }],
//               "edges": [...] } }
//
// Mapping: decision = diamond, step/job/end = box (end is
// the terminal node, summary shows "end"), monitor =
// badge. Title/agent go to the header, guide to the detail
// panel, inputs to their own panel (values are never
// required or read). A manifest whose flow.nodes is empty
// (or omitted) still imports: title/agent/guide/inputs
// show with an honest no-nodes note and no graph, instead
// of failing or being read as causal-graph/v1. No status in
// the file = unknown, never invented ok/bad; an optional
// node status (ok/bad/unknown/info) is honoured. Edges are
// tolerant: edges|links|transitions arrays with from/to or
// source/target and optional label/on, plus node-level
// next/yes/no branch fields. Anything unsupported or
// dangling is a load error naming it — never a silent
// partial graph. Steps are node order, confidence unknown,
// evidence empty: a flow definition claims neither.
//
// Current step (refs #778): which step is DOING now is
// producer-marked, never guessed. Canonical shape is
// flow.current (one node id); node status "running" is
// an accepted alias canonicalized to the same id (its
// status colour stays unknown — running is not ok/bad).
// Unknown flow.current id, more than one running node,
// or running != flow.current are named load errors. No
// marker = graph.current null and the UI says so; the
// selected (looking) step is a separate thing. Reload
// re-reads the file, so a producer updating the marker
// moves the current step live.

export const FLOW_NOTE =
  "imported from flow JSON: no evidence/confidence in source";
const STATUSES = ["ok", "bad", "unknown", "info", "running"];
const KINDS = ["step", "decision", "job", "end"];

const str = (v) => (typeof v === "string" ? v.trim() : "");
const isObj = (v) => !!v && typeof v === "object" && !Array.isArray(v);

export function isFlowJson(g) {
  // A flow{} object marks a generic manifest (refs #773),
  // even with empty/omitted nodes; a causal-graph/v1 file
  // is never re-read as a manifest.
  return isObj(g) && g.schema !== "causal-graph/v1" &&
    isObj(g.flow);
}

// Guide text (refs #773): a string, a list of strings, or
// {text|body} objects. Anything else is a named error, so
// guide content is never silently dropped.
function parseGuide(raw, fail) {
  if (raw === undefined || raw === null) return "";
  if (typeof raw === "string") return raw.trim();
  if (Array.isArray(raw)) {
    return raw.map((item, i) => {
      const line = typeof item === "string" ? item.trim()
        : isObj(item) ? str(item.text) || str(item.body) ||
            str(item.label)
        : "";
      if (!line)
        fail("guide[" + i + "] unsupported shape " +
          JSON.stringify(item) + " (want string or {text})");
      return line;
    }).join("\n");
  }
  if (isObj(raw)) {
    const text = str(raw.text) || str(raw.body);
    if (text) return text;
  }
  fail("guide unsupported shape " + JSON.stringify(raw) +
    " (want string, string[], or {text})");
}

export function parseFlow(g, sourceName) {
  const fail = (why) => { throw new Error(sourceName + ": " + why); };
  if (!isObj(g)) fail("not a JSON object");
  if (g.schema !== undefined && g.schema !== 1 && g.schema !== "1")
    fail("schema is " + JSON.stringify(g.schema) +
      ", want 1 (generic flow) or \"causal-graph/v1\"");
  if (!isObj(g.flow)) fail("flow{} missing");
  const rawNodes = g.flow.nodes === undefined ? [] : g.flow.nodes;
  if (!Array.isArray(rawNodes)) fail("flow.nodes is not an array");
  const noNodes = rawNodes.length === 0;

  const nodes = [], byId = new Map(), running = [];
  rawNodes.forEach((raw, i) => {
    if (!isObj(raw)) fail("flow.nodes[" + i + "] is not an object");
    const id = str(raw.id) || (typeof raw.id === "number" ? String(raw.id) : "");
    if (!id) fail("flow.nodes[" + i + "] has no id");
    if (byId.has(id)) fail("duplicate node id " + JSON.stringify(id));
    const kind = str(raw.kind) || "step";
    if (!KINDS.includes(kind))
      fail("node " + id + ": kind " + JSON.stringify(raw.kind) +
        " (want step|decision|job|end)");
    let status = "unknown";
    if (raw.status !== undefined) {
      if (!STATUSES.includes(raw.status))
        fail("node " + id + ": status " + JSON.stringify(raw.status) +
          " (want ok|bad|unknown|info|running)");
      // "running" marks current (refs #778), it is not a
      // status colour: keep unknown, canonicalize below.
      if (raw.status === "running") running.push(id);
      else status = raw.status;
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

  // Current step (refs #778): flow.current canonical,
  // status "running" alias; conflicts are named errors.
  let current = null;
  if (g.flow.current !== undefined && g.flow.current !== null &&
      g.flow.current !== "") {
    const cid = str(g.flow.current) ||
      (typeof g.flow.current === "number" ? String(g.flow.current) : "");
    if (!cid)
      fail("flow.current unsupported shape " +
        JSON.stringify(g.flow.current) + " (want a node id)");
    if (!byId.has(cid))
      fail("flow.current unknown node " + JSON.stringify(cid) +
        " (no such flow.nodes id)");
    current = cid;
  }
  if (running.length > 1)
    fail("multiple running nodes " +
      running.map((id) => JSON.stringify(id)).join(", ") +
      " (want one current step; use flow.current)");
  if (running.length === 1) {
    if (current && current !== running[0])
      fail("running node " + JSON.stringify(running[0]) +
        " conflicts with flow.current " + JSON.stringify(current) +
        " (want one current step)");
    current = running[0];
  }
  if (current) byId.get(current).current = true;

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

  const guide = parseGuide(g.guide ?? g.flow.guide, fail);
  return {
    schema: "causal-graph/v1",
    // Empty-manifest marker (refs #773): mod.js allows
    // empty steps only for this honest no-graph import.
    no_nodes: noNodes,
    // Current/doing step id or null (refs #778).
    current,
    meta: {
      title: str(g.title) || sourceName,
      agent: str(g.agent),
      guide,
      confidence: "unknown",
      verdict: noNodes
        ? "flow manifest with no nodes: no graph in source"
        : FLOW_NOTE,
    },
    inputs,
    nodes, edges,
    steps: nodes.map((n, i) => ({
      n: i + 1, ref: n.id, confidence: "unknown", evidence_ids: [],
      claim: n.summary ? n.label + " (" + n.summary + ")" : n.label,
    })),
    evidence: [],
    unknowns: [{ question: noNodes
        ? "flow manifest has no nodes (empty flow.nodes): " +
          "title/guide/inputs only, no graph"
        : FLOW_NOTE,
      why_stopped: "Flow definition has no evidence or confidence fields.",
      next_check: "Record evidence in causal-graph/v1 JSON if needed." }],
  };
}
