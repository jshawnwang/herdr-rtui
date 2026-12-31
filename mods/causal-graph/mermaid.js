// Mermaid export/import for causal-graph/v1 (refs #558).
// Pure functions, no host APIs: mod.js renders, this converts.
//
// Export: flowchart TD, node label "label · summary", edges
// with labels, classDef + class lines for ok/bad/unknown/info.
// Labels are sanitized deterministically for Mermaid text:
// " [ ] { } ( ) | ; and newlines become spaces (the " · "
// separator is kept, import splits label/summary back on it).
// Node ids keep [A-Za-z0-9_-], other chars become "_"
// (collisions get _2, _3, ...). With no edges in the source,
// export falls back to the step chain and says so in a
// %% comment; the UI labels that case too.
//
// Import subset (anything else is a load error naming the
// line, never a silent partial graph):
//   flowchart|graph TD|LR        (first statement)
//   id, id["label"], id[label], id(label), id{label}
//   a --> b, a -->|label| b, a --- b, a ---|label| b
//   (inline node definitions on either side, chains ok)
//   id:::ok|bad|unknown|info
//   class id1,id2 ok|bad|unknown|info
//   classDef ok|bad|unknown|info <style ignored>
//   %% comments and blank lines; trailing ";" optional
// Imported steps are node order, confidence unknown, no
// evidence: Mermaid carries neither, and none is invented.

export const MERMAID_CLASSES = ["ok", "bad", "unknown", "info"];
const CLASS_STYLE = {
  ok: "fill:#12351f,stroke:#39ff14,color:#e8ecf4",
  bad: "fill:#3d1620,stroke:#ff5f56,color:#e8ecf4",
  unknown: "fill:#2a2f3a,stroke:#9aa7bd,color:#e8ecf4",
  info: "fill:#12303d,stroke:#00d4ff,color:#e8ecf4",
};
export const IMPORT_NOTE =
  "imported from Mermaid: no evidence/confidence in source";

const statusOf = (n) =>
  MERMAID_CLASSES.includes(n && n.status) ? n.status : "unknown";
export const sanitizeLabel = (s) =>
  String(s == null ? "" : s).replace(/["[\]{}()|;\r\n]+/g, " ")
    .replace(/\s+/g, " ").trim();

export function mermaidExport(g) {
  const nodes = Array.isArray(g.nodes) ? g.nodes : [];
  const byId = new Map();
  const used = new Set();
  const mid = (id) => {
    if (byId.has(id)) return byId.get(id);
    let base = String(id).replace(/[^A-Za-z0-9_-]/g, "_") || "node";
    if (/^[0-9]/.test(base)) base = "n_" + base;
    let name = base, k = 2;
    while (used.has(name)) name = base + "_" + k++;
    used.add(name); byId.set(id, name);
    return name;
  };
  let edges = Array.isArray(g.edges) ? g.edges.filter((e) => e && e.from && e.to) : [];
  // Empty-nodes manifest (refs #773): no chain to fall
  // back to; export says so instead of claiming one.
  const fallback = !edges.length && nodes.length > 0;
  if (fallback) {
    const refs = (g.steps || []).map((s) => s.ref).filter(Boolean);
    edges = refs.slice(1).map((to, i) => ({ from: refs[i], to, label: "then" }));
  }
  // Edge endpoints missing from nodes[] still get a node line.
  const all = [...nodes];
  const known = new Set(nodes.map((n) => n.id));
  for (const e of edges)
    for (const id of [e.from, e.to])
      if (!known.has(id)) { known.add(id); all.push({ id, label: id, status: "unknown" }); }

  const title = sanitizeLabel((g.meta && g.meta.title) || "causal graph");
  const lines = [
    "flowchart TD",
    "  %% causal-graph/v1 export: " + title,
    fallback
      ? "  %% edges: step-chain fallback (no edges in source)"
      : nodes.length
        ? "  %% edges: from source"
        : "  %% no nodes in source (empty flow manifest)",
  ];
  for (const c of MERMAID_CLASSES)
    lines.push("  classDef " + c + " " + CLASS_STYLE[c]);
  for (const n of all) {
    const label = sanitizeLabel(n.label || n.id);
    const summary = sanitizeLabel(n.summary || "");
    lines.push("  " + mid(n.id) + "[\"" +
      (summary ? label + " · " + summary : label) + "\"]");
  }
  for (const e of edges) {
    const label = sanitizeLabel(e.label || "");
    lines.push("  " + mid(e.from) +
      (label ? " -->|" + label + "| " : " --> ") + mid(e.to));
  }
  for (const c of MERMAID_CLASSES) {
    const ids = all.filter((n) => statusOf(n) === c).map((n) => mid(n.id));
    if (ids.length) lines.push("  class " + ids.join(",") + " " + c);
  }
  return { text: lines.join("\n") + "\n", fallback };
}

const NODE_RE =
  /^([A-Za-z0-9_][A-Za-z0-9_-]*)\s*(?:\["([^"]*)"\]|\[([^\]]*)\]|\(([^)]*)\)|\{([^}]*)\})?\s*(?::::([A-Za-z]+))?$/;

export function parseMermaid(text, sourceName) {
  const nodes = [], byId = new Map(), edges = [];
  let sawHeader = false;
  const ensure = (id) => {
    if (!byId.has(id)) {
      const n = { id, label: id, status: "unknown", summary: "",
        detail: "Imported from Mermaid (" + sourceName + ")." };
      byId.set(id, n); nodes.push(n);
    }
    return byId.get(id);
  };
  const fail = (no, line, why) => {
    throw new Error(sourceName + " line " + no + ": " + why +
      " — unsupported: " + line.trim());
  };
  const parseNode = (tok, no, line) => {
    const m = NODE_RE.exec(tok.trim());
    if (!m) fail(no, line, "node syntax");
    const node = ensure(m[1]);
    const raw = m[2] ?? m[3] ?? m[4] ?? m[5];
    // Shape survives import for the flowchart panel (#567):
    // {label} diamond, (label) round, [label] rect.
    if (m[5] != null) node.shape = "diamond";
    else if (m[4] != null) node.shape = "round";
    else if (raw != null) node.shape = "rect";
    if (raw != null && raw.trim() !== "") {
      const clean = raw.replace(/&quot;/g, "\"").replace(/&amp;/g, "&").trim()
        .replace(/^"(.*)"$/, "$1");
      const cut = clean.indexOf(" · ");
      node.label = cut >= 0 ? clean.slice(0, cut) : clean;
      node.summary = cut >= 0 ? clean.slice(cut + 3) : "";
    }
    if (m[6]) {
      if (!MERMAID_CLASSES.includes(m[6]))
        fail(no, line, "class " + m[6] + " (want ok/bad/unknown/info)");
      node.status = m[6];
    }
    return node.id;
  };

  const rawLines = String(text).split(/\r?\n/);
  for (let i = 0; i < rawLines.length; i++) {
    const no = i + 1;
    let line = rawLines[i].trim();
    if (!line || line.startsWith("%%")) continue;
    if (line.endsWith(";")) line = line.slice(0, -1).trim();
    if (!sawHeader) {
      if (/^(flowchart|graph)\s+(TD|LR)$/.test(line)) { sawHeader = true; continue; }
      fail(no, rawLines[i], "first statement must be flowchart/graph TD|LR");
    }
    let m;
    if ((m = /^classDef\s+(\S+)\s+(.+)$/.exec(line))) {
      if (!MERMAID_CLASSES.includes(m[1]))
        fail(no, rawLines[i], "classDef " + m[1] + " (want ok/bad/unknown/info)");
      continue;
    }
    if ((m = /^class\s+([A-Za-z0-9_,-]+)\s+(\S+)$/.exec(line))) {
      if (!MERMAID_CLASSES.includes(m[2]))
        fail(no, rawLines[i], "class " + m[2] + " (want ok/bad/unknown/info)");
      for (const id of m[1].split(",")) ensure(id).status = m[2];
      continue;
    }
    // Node or edge chain: split keeping the operators.
    const parts = line.split(/\s*(-->|---)(?:\|([^|]*)\|)?\s*/);
    // parts: [node, op, label, node, op, label, node, ...]
    if (parts.length % 3 !== 1) fail(no, rawLines[i], "edge syntax");
    const ids = [parseNode(parts[0], no, rawLines[i])];
    for (let k = 1; k < parts.length; k += 3) {
      const to = parseNode(parts[k + 2], no, rawLines[i]);
      edges.push({ from: ids[ids.length - 1], to,
        label: (parts[k + 1] || "").trim(),
        status: byId.get(to).status });
      ids.push(to);
    }
  }
  if (!sawHeader)
    throw new Error(sourceName + ": empty or missing flowchart/graph TD|LR header");
  if (!nodes.length)
    throw new Error(sourceName + ": no nodes in Mermaid subset");
  return {
    schema: "causal-graph/v1",
    meta: { title: sourceName, confidence: "unknown", verdict: IMPORT_NOTE },
    nodes, edges,
    steps: nodes.map((n, i) => ({
      n: i + 1, ref: n.id, confidence: "unknown", evidence_ids: [],
      claim: n.summary ? n.label + ": " + n.summary : n.label,
    })),
    evidence: [],
    unknowns: [{ question: IMPORT_NOTE,
      why_stopped: "Mermaid source has no evidence or confidence fields.",
      next_check: "Record evidence in causal-graph/v1 JSON if needed." }],
  };
}
