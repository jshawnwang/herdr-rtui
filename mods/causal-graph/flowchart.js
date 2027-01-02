// Flowchart for causal-graph/v1: terminal cells by
// default (host `flowchart` node, refs #690), SVG pixels
// behind a toggle (refs #567).
// Pure function: graph -> inline SVG text for image({svg})
// (host rasterizes, kitty pixels in Rio; honest alt fallback
// elsewhere). Layered top-down layout from nodes/edges;
// step-chain fallback edges when the source has none, same
// rule as the Mermaid export.
//
// Labels (refs #570): real SVG <text> in the system sans
// (host resvg loads system fonts once), so non-ASCII/CJK
// render where a covering font exists. Every label is
// emitted twice, in marker-delimited layers: the host
// keeps the text layer when it found system fonts and
// the stroke-font path layer (tiny ASCII vector font
// below) when it did not, so a no-font machine gets
// readable stroke labels, never silently blank ones.
// The stepper and Mermaid panels keep the full label.

const STATUS = {
  ok: { fill: "#12351f", stroke: "#39ff14" },
  bad: { fill: "#3d1620", stroke: "#ff5f56" },
  unknown: { fill: "#2a2f3a", stroke: "#9aa7bd" },
  info: { fill: "#12303d", stroke: "#00d4ff" },
};
const INK = "#e8ecf4";
const MUTED = "#9aa7bd";
const BG = "#0b0e14"; // approved preview look (#567)

// Stroke glyphs on a 5x7 grid: polylines of "xy" points,
// ";" separates strokes. ASCII printable subset.
const GLYPH = {
  A: "05 24 45;13 33", B: "00 05;00 30 41 32 30 03;03 30 42 34 30 05",
  C: "41 10 01 05 44", D: "00 05;00 30 44 05 00", E: "40 00 05 45;03 23",
  F: "40 00 05;03 23", G: "41 10 01 05 45 43 23", H: "00 05;40 45;03 43",
  I: "10 30;20 25;15 35", J: "30 35 05 04", K: "00 05;40 03 45;13 40",
  L: "00 05 45", M: "05 00 23 40 45", N: "05 00 45 40",
  O: "10 30 45 15 04 10", P: "05 00 30 42 30 03", Q: "10 30 45 15 04 10;33 45",
  R: "05 00 30 42 30 03;23 45", S: "41 10 03 43 35 05",
  T: "00 40;20 25", U: "00 04 15 35 44 40", V: "00 25 40",
  W: "00 15 23 35 40", X: "00 45;40 05", Y: "00 23 40;23 25",
  Z: "00 40 05 45",
  a: "43 43 45;32 12 03 05 45", b: "00 05;03 33 45 05 03",
  c: "42 12 04 44", d: "40 45;33 12 03 05 45", e: "03 43 32 12 03 04 44",
  f: "40 20 25;12 32", g: "42 12 03 05 45 46 16",
  h: "00 05;03 33 45", i: "20 22;22 25", j: "30 32 35 06",
  k: "00 05;42 03 45", l: "20 25", m: "02 05;02 22 25;22 42 45",
  n: "02 05;02 32 45", o: "11 31 42 44 15 02 11", p: "02 06;02 32 44 02 03",
  q: "42 46;32 12 03 05 45", r: "02 05;02 32", s: "42 12 03 43 35 05",
  t: "20 24 35;12 32", u: "02 04 15 35 42 45;42 42",
  v: "02 25 42", w: "02 15 23 35 42", x: "02 45;42 05",
  y: "02 23 42;23 26 06", z: "02 42 05 45",
  0: "10 30 45 15 04 10;32 13", 1: "12 22 25;15 35",
  2: "10 31 42 03 05 45", 3: "10 31 42 23 43 35 05",
  4: "32 35;03 33 43", 5: "40 00 03 32 44 35 05",
  6: "31 10 03 44 35 33 03", 7: "00 40 15 25",
  8: "12 32 43 33 12 03 44 35 12", 9: "42 33 12 03 32 44 35 14",
  " ": "", "?": "10 31 42 23 24;25 25", ".": "25 25", ",": "25 26",
  ":": "22 22;25 25", ";": "22 22;25 26", "-": "03 43", "_": "05 45",
  "/": "05 40", "\\": "00 45", "(": "31 10 04 35", ")": "11 30 44 15",
  "[": "30 10 15 35", "]": "10 30 45 15", "{": "31 20 13 03 05 35",
  "}": "11 20 33 43 45 15", "+": "23 43;20 25", "*": "12 32;02 42;42 02",
  "=": "02 42;04 44", "#": "12 15;32 35;02 42;04 44",
  "%": "05 40;00 10 11 01 00;34 44 45 35 34", "!": "20 24;25 25",
  "'": "20 21", '"': "10 11;30 31", "<": "40 03 45", ">": "00 43 05",
  "|": "20 25", "&": "32 12 03 45;23 43", "@": "32 12 03 04 44 42 23",
  "$": "32 12 03 43 35 05;20 26", "~": "03 13 33 43",
  "`": "10 21", "^": "13 20 33",
};
const CHAR_W = 4.8; // grid units incl. tracking (monospace-ish)
// Stroke-layer width (fallback only).
export function strokeWidth(s, size) {
  return [...String(s)].length * CHAR_W * (size / 7);
}
// Estimated real-font width: JS cannot measure the host's
// system sans, so estimate per character class and keep
// headroom in the fit below. Wide (CJK etc.) = 1em,
// narrow punctuation/space ~0.3em, caps ~0.68em, rest
// ~0.58em — typical sans advances, slightly generous
// (measured against DejaVu/Noto: icon must not touch).
const charEm = (ch) => {
  const cp = ch.codePointAt(0);
  if (cp >= 0x1100 && (cp <= 0x115f || cp >= 0x2e80)) return 1;
  if ("iljtf.,:;'|! ".includes(ch)) return 0.34;
  if ("mwMW".includes(ch)) return 0.92;
  if (ch >= "A" && ch <= "Z") return 0.72;
  return 0.58;
};
export function textWidth(s, size) {
  return [...String(s)].reduce((a, ch) => a + charEm(ch), 0) * size;
}
// Fit s into maxW under one layer's metric: shrink size
// to minSize, then ellipsis. Each label layer fits
// independently, so the wide stroke fallback never forces
// the real-font layer to shrink or truncate (refs #570).
export function fitText(s, size, maxW, minSize = 11, metric = textWidth) {
  let text = String(s);
  let sz = size;
  while (sz > minSize && metric(text, sz) > maxW) sz -= 1;
  if (metric(text, sz) > maxW) {
    while (text.length > 1 && metric(text + "...", sz) > maxW)
      text = [...text].slice(0, -1).join("");
    text += "...";
  }
  return { text, size: sz, width: metric(text, sz) };
}
const escText = (s) => String(s).replace(/&/g, "&amp;")
  .replace(/</g, "&lt;").replace(/>/g, "&gt;")
  .replace(/"/g, "&quot;");
// Real-font label. Baseline at y; anchor middle|start.
export function textEl(s, x, y, size, color, anchor) {
  if (!String(s)) return "";
  return `<text x="${x.toFixed(1)}" y="${y.toFixed(1)}" ` +
    `font-family="sans-serif" font-size="${size}" fill="${color}"` +
    (anchor === "middle" ? ` text-anchor="middle"` : "") +
    `>${escText(s)}</text>`;
}
// Stroke text as SVG paths, baseline at y, left at x.
export function textPath(s, x, y, size, color, anchor) {
  const scale = size / 7;
  const w = strokeWidth(s, size);
  let cx = anchor === "middle" ? x - w / 2 : x;
  const parts = [];
  for (const ch of String(s)) {
    const glyph = GLYPH[ch] ?? GLYPH["?"];
    for (const stroke of glyph.split(";")) {
      if (!stroke.trim()) continue;
      const pts = stroke.trim().split(/\s+/).map((p) =>
        (cx + Number(p[0]) * scale).toFixed(1) + " " +
        (y - (7 - Number(p[1])) * scale).toFixed(1));
      parts.push("M" + pts.join(" L"));
    }
    cx += CHAR_W * scale;
  }
  if (!parts.length) return "";
  return `<path d="${parts.join(" ")}" fill="none" stroke="${color}" ` +
    `stroke-width="${Math.max(1.2, size / 8).toFixed(1)}" ` +
    `stroke-linecap="round" stroke-linejoin="round"/>`;
}
const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;")
  .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
// Keep non-ASCII for the real-font layer; the stroke
// layer degrades unknown glyphs to "?" in textPath.
const clean = (s) => String(s == null ? "" : s)
  .replace(/[\u0000-\u001f\u007f]/g, " ").replace(/\s+/g, " ").trim();

// Shared node/edge normalization for both painters
// (cells #690, SVG #567): cap 40 nodes, step-chain
// fallback edges when the source has none, edge-only
// ids become honest unknown nodes. The result is the
// declarative data the host flowchart node consumes.
export function flowchartData(g) {
  const nodesIn = (Array.isArray(g.nodes) ? g.nodes : []).slice(0, 40);
  let edges = (Array.isArray(g.edges) ? g.edges : [])
    .filter((e) => e && e.from && e.to);
  let fallback = false;
  if (!edges.length) {
    fallback = true;
    const refs = (g.steps || []).map((s) => s.ref).filter(Boolean);
    edges = refs.slice(1).map((to, i) => ({ from: refs[i], to, label: "then" }));
  }
  const byId = new Map(nodesIn.map((n) => [n.id, n]));
  for (const e of edges)
    for (const id of [e.from, e.to])
      if (!byId.has(id)) byId.set(id, { id, label: id, status: "unknown" });
  return { nodes: [...byId.values()], edges, fallback };
}

// Loop/back edges (refs #848): DFS from indegree-zero
// roots first (then remaining nodes in order); an edge
// into a node still on the DFS stack is a back edge.
// Back edges never count for layer depth in either
// painter (cells host mirrors this rule), so a retry
// loop cannot strand the first node above empty layers;
// they draw as a labelled side return instead. Returns
// a Set of edge indexes. Acyclic graphs: empty set,
// layout exactly as before.
export function backEdges(nodes, edges) {
  const ids = new Set(nodes.map((n) => n.id));
  const adj = new Map(nodes.map((n) => [n.id, []]));
  const indegree = new Map(nodes.map((n) => [n.id, 0]));
  edges.forEach((e, i) => {
    if (!ids.has(e.from) || !ids.has(e.to)) return;
    adj.get(e.from).push(i);
    if (e.from !== e.to) indegree.set(e.to, indegree.get(e.to) + 1);
  });
  const state = new Map(); // 1 = on stack, 2 = done
  const back = new Set();
  const roots = [
    ...nodes.filter((n) => indegree.get(n.id) === 0),
    ...nodes.filter((n) => indegree.get(n.id) > 0),
  ];
  for (const root of roots) {
    if (state.has(root.id)) continue;
    state.set(root.id, 1);
    const stack = [[root.id, 0]];
    while (stack.length) {
      const top = stack[stack.length - 1];
      const out = adj.get(top[0]);
      if (top[1] >= out.length) {
        state.set(top[0], 2);
        stack.pop();
        continue;
      }
      const ei = out[top[1]++];
      const to = edges[ei].to;
      if (to === top[0] || state.get(to) === 1) back.add(ei);
      else if (!state.has(to)) {
        state.set(to, 1);
        stack.push([to, 0]);
      }
    }
  }
  return back;
}

// selectedRef = looking (ring), currentRef = doing
// (refs #778: ▶ label prefix + vivid status stroke;
// bad stroke still wins, ring stays selection-only).
export function flowchartSvg(g, selectedRef, sourceLabel, currentRef) {
  const { nodes, edges, fallback } = flowchartData(g);
  if (!nodes.length) {
    // Empty-nodes manifest (refs #773): honest empty
    // picture, never a layout over zero layers.
    const title = clean((g.meta && g.meta.title) || "causal graph");
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" ` +
      `viewBox="0 0 320 96" width="320" height="96">` +
      `<rect width="320" height="96" fill="${BG}"/>` +
      textEl("causal-graph - flowchart", 24, 36, 20, INK, "start") +
      textEl("no nodes in this flow manifest", 24, 64, 15, MUTED, "start") +
      `</svg>`;
    return { svg, width: 320, height: 96, fallback: false,
      title: esc(title), regions: [] };
  }
  const byId = new Map(nodes.map((n) => [n.id, n]));

  // Layered layout: longest-path depth over forward
  // edges only (refs #848); loop/back edges draw as a
  // side return and never inflate layers.
  const back = backEdges(nodes, edges);
  const depth = new Map(nodes.map((n) => [n.id, 0]));
  for (let pass = 0; pass < nodes.length; pass++) {
    let moved = false;
    edges.forEach((e, i) => {
      if (back.has(i) || !depth.has(e.from) || !depth.has(e.to)) return;
      const d = depth.get(e.from) + 1;
      if (d > depth.get(e.to) && d <= nodes.length) {
        depth.set(e.to, d); moved = true;
      }
    });
    if (!moved) break;
  }
  // Any edge still not pointing down a layer also draws
  // as a side return instead of pointing up.
  edges.forEach((e, i) => {
    if (depth.has(e.from) && depth.has(e.to) &&
        depth.get(e.to) <= depth.get(e.from)) back.add(i);
  });
  const backList = [...back].sort((a, b) => a - b);
  const laneOf = new Map(backList.map((ei, lane) => [ei, lane]));
  const backLabel = (e) => {
    const label = clean(e.label || "");
    return label ? label + " \u21a9" : "\u21a9";
  };
  const layers = [];
  for (const n of nodes) {
    const d = depth.get(n.id);
    (layers[d] = layers[d] || []).push(n);
  }
  const LABEL = 20, SUB = 15;
  const isDiamond = (n) => n.shape === "diamond" ||
    clean(n.label || "").endsWith("?");
  const boxW = (n) => {
    const w = Math.max(textWidth(clean(n.label || n.id), LABEL) + 24,
      textWidth(clean(n.summary || ""), SUB)) + 36;
    return Math.ceil(Math.max(isDiamond(n) ? 240 : 170, Math.min(320, w)));
  };
  const boxH = (n) => (isDiamond(n) ? 104 : n.summary ? 56 : 48);
  const GAP_X = 44, GAP_Y = 52, PAD = 24, TITLE_H = 64;
  const layerW = layers.map((row) =>
    row.reduce((a, n) => a + boxW(n), 0) + GAP_X * (row.length - 1));
  // Left gutter for side returns (refs #848): label zone
  // + one lane per back edge; 0 when acyclic, so the
  // forward layout is byte-identical without a loop.
  const labelZone = backList.length
    ? Math.ceil(Math.max(...backList.map((ei) =>
        Math.min(150, textWidth(backLabel(edges[ei]), SUB))))) + 12
    : 0;
  const gutter = backList.length
    ? labelZone + 16 * backList.length + 10 : 0;
  const title = clean((g.meta && g.meta.title) || "causal graph") +
    (fallback ? " (step chain)" : "");
  const subtitle = clean(sourceLabel || title) + " - ok / unknown / bad";
  const width = Math.ceil(Math.max(320,
    Math.max(...layerW) + gutter + PAD * 2,
    Math.min(760, textWidth(subtitle, 15) + PAD * 2),
    textWidth("causal-graph - flowchart", 20) + PAD * 2));
  const layerH = layers.map((row) => Math.max(...row.map(boxH)));
  const height = TITLE_H + layerH.reduce((a, b) => a + b, 0) +
    GAP_Y * (layers.length - 1) + PAD * 2;
  const pos = new Map();
  layers.forEach((row, d) => {
    let x = gutter + (width - gutter - layerW[d]) / 2;
    const y = TITLE_H + PAD +
      layerH.slice(0, d).reduce((a, b) => a + b + GAP_Y, 0);
    for (const n of row) {
      pos.set(n.id, { x, y, w: boxW(n), h: boxH(n), cx: x + boxW(n) / 2 });
      x += boxW(n) + GAP_X;
    }
  });

  const out = [`<svg xmlns="http://www.w3.org/2000/svg" ` +
    `viewBox="0 0 ${width} ${height}" width="${width}" height="${height}">`,
    `<rect width="${width}" height="${height}" fill="${BG}"/>`];
  // Label layers (refs #570): host keeps ONE, by font
  // availability. Collected and appended last so labels
  // paint over boxes/edges in either layer.
  const textLayer = [], strokeLayer = [];
  const label2 = (s, x, y, size, color, anchor, maxW, minSize) => {
    const ft = fitText(s, size, maxW, minSize, textWidth);
    const fs = fitText(s, size, maxW, minSize, strokeWidth);
    if (ft.text) textLayer.push(textEl(ft.text, x, y, ft.size, color, anchor));
    if (fs.text) strokeLayer.push(textPath(fs.text, x, y, fs.size, color, anchor));
    return ft;
  };
  label2("causal-graph - flowchart", PAD, 36, 20, INK, "start",
    width - PAD * 2, 14);
  label2(subtitle, PAD, 60, 15, MUTED, "start", width - PAD * 2, 11);

  const edgesByTo = new Map();
  edges.forEach((e, i) => {
    const list = edgesByTo.get(e.to) || [];
    list.push(i); edgesByTo.set(e.to, list);
  });
  edges.forEach((e, edgeIdx) => {
    const a = pos.get(e.from), b = pos.get(e.to);
    if (!a || !b) return;
    const st = STATUS[byId.get(e.to)?.status] || STATUS.unknown;
    if (back.has(edgeIdx)) {
      // Side return (refs #848): out the source's left
      // side, up its gutter lane, into the target's left
      // side; label left of the lane, both font layers.
      const laneX = PAD + labelZone + 8 + 16 * laneOf.get(edgeIdx);
      const sy = a.y + a.h / 2, ty = b.y + b.h / 2;
      out.push(`<path d="M${a.x} ${sy} L${laneX} ${sy} ` +
        `L${laneX} ${ty} L${b.x - 8} ${ty}" fill="none" ` +
        `stroke="${MUTED}" stroke-width="2"/>`);
      out.push(`<polygon points="${b.x - 10},${ty - 6} ` +
        `${b.x - 10},${ty + 6} ${b.x},${ty}" fill="${MUTED}"/>`);
      const label = backLabel(e);
      const maxW = Math.max(30, labelZone - 6);
      const ft = fitText(label, SUB, maxW, 11, textWidth);
      const fs = fitText(label, SUB, maxW, 11, strokeWidth);
      const fw = Math.max(ft.width, fs.width);
      const lx = PAD + labelZone - fw / 2 - 4;
      const ly = (sy + ty) / 2 + 4;
      out.push(`<rect x="${(lx - fw / 2 - 4).toFixed(1)}" ` +
        `y="${ly - 13}" width="${(fw + 8).toFixed(1)}" ` +
        `height="18" fill="${BG}"/>`);
      textLayer.push(textEl(ft.text, lx, ly, ft.size, st.stroke, "middle"));
      strokeLayer.push(textPath(fs.text, lx, ly, fs.size, st.stroke, "middle"));
      return;
    }
    const srcNode = byId.get(e.from);
    const diamondSrc = srcNode && isDiamond(srcNode);
    const x1 = diamondSrc ? a.cx + Math.sign(b.cx - a.cx) * a.w * 0.33 : a.cx;
    const y1 = diamondSrc ? a.y + a.h * 0.72 : a.y + a.h;
    const x2 = b.cx, y2 = b.y;
    const midY = (y1 + y2) / 2;
    out.push(`<path d="M${x1} ${y1} L${x1} ${midY} L${x2} ${midY} ` +
      `L${x2} ${y2 - 8}" fill="none" stroke="${MUTED}" ` +
      `stroke-width="2"/>`);
    out.push(`<polygon points="${x2 - 6},${y2 - 10} ${x2 + 6},${y2 - 10} ` +
      `${x2},${y2}" fill="${MUTED}"/>`);
    const label = clean(e.label || "");
    if (label) {
      // Same-target edge labels share a midY; spread them
      // vertically instead of painting over each other.
      const siblings = edgesByTo.get(e.to) || [edgeIdx];
      const labelDy = siblings.length > 1
        ? (siblings.indexOf(edgeIdx) - (siblings.length - 1) / 2) * 26
        : 0;
      const labelY = midY + labelDy;
      // Fit first (cap keeps the tag inside the panel),
      // then size the background rect to the fitted label.
      const maxW = Math.max(60, Math.min(180, width - PAD * 2));
      const ft = fitText(label, SUB, maxW, 11, textWidth);
      const fs = fitText(label, SUB, maxW, 11, strokeWidth);
      const fw = Math.max(ft.width, fs.width);
      const lx = Math.max(PAD + fw / 2,
        Math.min(width - PAD - fw / 2, x2 + fw / 2 + 10));
      const lw = fw + 8;
      out.push(`<rect x="${(lx - lw / 2).toFixed(1)}" y="${labelY - 9}" ` +
        `width="${lw.toFixed(1)}" height="18" fill="${BG}"/>`);
      textLayer.push(textEl(ft.text, lx, labelY + 4, ft.size, st.stroke, "middle"));
      strokeLayer.push(textPath(fs.text, lx, labelY + 4, fs.size, st.stroke, "middle"));
    }
  });
  for (const n of nodes) {
    const p = pos.get(n.id);
    const st = STATUS[n.status] || STATUS.unknown;
    const sel = n.id === selectedRef;
    const cur = !!currentRef && n.id === currentRef;
    const sw = sel || cur ? 3.5 : 2;
    const diamond = isDiamond(n);
    if (sel) {
      // Selected ring outside the node (refs #573):
      // unmistakable next to status-colour borders.
      if (diamond) {
        out.push(`<polygon points="${p.cx},${p.y - 7} ${p.x + p.w + 7},${p.y + p.h / 2} ` +
          `${p.cx},${p.y + p.h + 7} ${p.x - 7},${p.y + p.h / 2}" fill="none" ` +
          `stroke="${INK}" stroke-width="2"/>`);
      } else {
        out.push(`<rect x="${p.x - 6}" y="${p.y - 6}" width="${p.w + 12}" ` +
          `height="${p.h + 12}" rx="12" fill="none" stroke="${INK}" ` +
          `stroke-width="2"/>`);
      }
    }
    if (diamond) {
      out.push(`<polygon points="${p.cx},${p.y} ${p.x + p.w},${p.y + p.h / 2} ` +
        `${p.cx},${p.y + p.h} ${p.x},${p.y + p.h / 2}" fill="${st.fill}" ` +
        `stroke="${n.status === "bad" ? st.stroke : sel ? INK : st.stroke}" stroke-width="${sw}"/>`);
    } else {
      out.push(`<rect x="${p.x}" y="${p.y}" width="${p.w}" height="${p.h}" ` +
        `rx="8" fill="${st.fill}" stroke="${n.status === "bad" ? st.stroke : sel ? INK : st.stroke}" ` +
        `stroke-width="${sw}"/>`);
    }
    const label = (cur ? "▶ " : "") + clean(n.label || n.id);
    const summary = clean(n.summary || "") ||
      (diamond ? "? " + (n.status || "unknown") : "");
    let icon = { ok: "check", bad: "cross", unknown: "?", info: "i" }[n.status] || "?";
    if (icon === "?" && label.endsWith("?")) icon = ""; // no "??"
    const ly = p.y + p.h / 2 + (summary ? -2 : 5);
    // Label+icon as one centred group; usable width is
    // narrower inside a diamond. Fit shrinks/ellipsizes
    // instead of overflowing the box (refs #570).
    const usable = diamond ? p.w * 0.72 : p.w - 24;
    const maxLabelW = Math.max(40, usable - 22);
    // Per-layer fit + centring; icon duplicated per layer
    // so it sits right after that layer's label.
    for (const [layer, metric, emit] of [
      [textLayer, textWidth, textEl],
      [strokeLayer, strokeWidth, textPath],
    ]) {
      const f = fitText(label, LABEL, maxLabelW, 12, metric);
      const iconW = icon ? 24 : 0;
      const lx = p.cx - (f.width + iconW) / 2;
      layer.push(emit(f.text, lx, ly, f.size, INK, "start"));
      const ix = lx + f.width + 10;
      if (icon === "check")
        layer.push(`<path d="M${ix.toFixed(1)} ${ly - 5} L${(ix + 5).toFixed(1)} ${ly} L${(ix + 13).toFixed(1)} ${ly - 12}" fill="none" stroke="${INK}" stroke-width="2.4" stroke-linecap="round"/>`);
      else if (icon === "cross")
        layer.push(`<path d="M${ix.toFixed(1)} ${ly - 11} L${(ix + 11).toFixed(1)} ${ly} M${(ix + 11).toFixed(1)} ${ly - 11} L${ix.toFixed(1)} ${ly}" fill="none" stroke="${INK}" stroke-width="2.4" stroke-linecap="round"/>`);
      else if (icon)
        layer.push(emit(icon, ix + 4, ly, LABEL, INK, "middle"));
    }
    if (summary)
      label2(summary, p.cx, ly + 22, SUB, MUTED, "middle",
        Math.max(40, diamond ? p.w * 0.55 : p.w - 24), 11);
    if (n.monitor) {
      // Monitor badge (refs #625): pill on the node's
      // top-right corner, eye dot + label, both font layers.
      const bw = 74, bx = p.x + p.w - bw + 10, by = p.y - 11;
      out.push(`<rect x="${bx}" y="${by}" width="${bw}" height="22" rx="11" ` +
        `fill="#12303d" stroke="#00d4ff" stroke-width="1.5"/>`);
      out.push(`<circle cx="${bx + 14}" cy="${by + 11}" r="4" fill="#00d4ff"/>`);
      label2("monitor", bx + 24, by + 16, 13, INK, "start", bw - 28, 10);
    }
  }
  out.push("<!--hr-font-text-->", ...textLayer, "<!--/hr-font-text-->");
  out.push("<!--hr-font-fallback-->", ...strokeLayer,
    "<!--/hr-font-fallback-->");
  out.push("</svg>");
  // Click regions (refs #573): normalized node rects over
  // the SVG content; host maps them through the
  // letterbox. Diamond hit area is its bounding box.
  const regions = nodes.map((n) => {
    const p = pos.get(n.id);
    return { id: n.id, x: p.x / width, y: p.y / height,
      w: p.w / width, h: p.h / height,
      active: n.id === selectedRef,
      current: !!currentRef && n.id === currentRef };
  });
  return { svg: out.join("\n"), width, height, fallback,
    title: esc(title), regions };
}
