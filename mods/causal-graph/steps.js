// Steps preview for causal-graph (refs #778): pure
// label/layout helpers, no host APIs. Detail panel shows
// wrapping step chips (all steps at a glance, click
// jumps); graph panel folds steps to one glyph strip so
// the graph gets the height. Selected (looking, j/k) is
// NOT doing (current): current comes only from an
// explicit producer marker (flow.current canonical,
// status "running" alias, see flow.js), is marked ▶
// with its label always expanded in the strip, and is
// never guessed from the first unknown/bad step. No
// marker = the strip says "no current marked".
//
// Items: [{n, ref, label, status, kind, current}] in
// visible-step order. Widths are terminal cells
// (wide chars count 2); budgets are conservative so a
// 60-col pane never overflows (the mod cannot read its
// pane width, so chips wrap at a 60-col-safe budget).

export const CHIP_BUDGET = 54; // cells per chip row
export const STRIP_BUDGET = 54; // cells, one line

export function cellWidth(s) {
  let w = 0;
  for (const ch of String(s)) {
    const cp = ch.codePointAt(0);
    w += cp >= 0x1100 && (cp <= 0x115f || cp >= 0x2e80) ? 2 : 1;
  }
  return w;
}

export function truncCells(s, max, ascii = false) {
  const text = String(s || "");
  if (cellWidth(text) <= max) return text;
  const mark = ascii ? "~" : "…";
  let out = "", used = 0;
  for (const ch of text) {
    const w = cellWidth(ch);
    if (used + w + 1 > max) break;
    used += w; out += ch;
  }
  return out + mark;
}

const STATUS_ICON = {
  unicode: { ok: "✓", bad: "✗", unknown: "?", info: "i" },
  ascii: { ok: "+", bad: "x", unknown: "?", info: "i" },
};

// Chip glyph: bad wins, then decision/end shape, then
// status icon. Colour (mod-side fg) carries status too.
export function chipGlyph(item, ascii = false) {
  if (item.status === "bad") return ascii ? "x" : "✗";
  if (item.kind === "decision") return ascii ? "*" : "◆";
  if (item.kind === "end") return ascii ? "#" : "●";
  return STATUS_ICON[ascii ? "ascii" : "unicode"][item.status] || "?";
}

// Strip glyph: one cell per step at rest.
export function stripGlyph(item, ascii = false) {
  if (item.status === "bad") return ascii ? "x" : "✗";
  if (item.kind === "decision") return ascii ? "*" : "◆";
  if (item.kind === "end") return ascii ? "#" : "●";
  if (ascii) return { ok: "o", unknown: "?", info: "i" }[item.status] || "?";
  return { ok: "○", unknown: "◌", info: "◇" }[item.status] || "◌";
}

export const currentMark = (ascii = false) => (ascii ? ">>" : "▶");

// ">▶3 ✓ Build" selected+current, " ▶3 ✓ Build"
// current, ">3 ✗ Sync" selected, " 4 ○ Done" rest.
// Selected marker ">" (plus host active paint), current
// marker ▶ (ascii ">>", spaced from the selected ">").
export function chipLabel(item, opts = {}) {
  const ascii = !!opts.ascii;
  const label = truncCells(item.label || item.ref || "?",
    opts.maxLabel || 18, ascii);
  const sel = opts.selected ? ">" : " ";
  const cur = item.current
    ? (ascii ? (opts.selected ? " " : "") + ">>" : "▶")
    : "";
  return sel + cur + item.n + " " + chipGlyph(item, ascii) + " " + label;
}

// Chunk chip indices into wrapping rows: chip button
// width = label + "[ ]" chrome (4) + gap (1).
export function chipRows(items, opts = {}) {
  const budget = opts.budget || CHIP_BUDGET;
  const rows = [];
  let row = [], used = 0;
  items.forEach((item, i) => {
    const w = cellWidth(chipLabel(item, {
      ascii: opts.ascii, selected: i === opts.selected,
    })) + 5;
    if (row.length && used + w > budget) {
      rows.push(row); row = []; used = 0;
    }
    row.push(i); used += w;
  });
  if (row.length) rows.push(row);
  return rows;
}

// Window chip rows around the selected row so many
// steps scroll/follow selection instead of eating the
// panel. Returns {rows, start, total}.
export function windowRows(rows, selected, maxRows) {
  const total = rows.length;
  if (total <= maxRows) return { rows, start: 0, total };
  let selRow = rows.findIndex((r) => r.includes(selected));
  if (selRow < 0) selRow = 0;
  let start = Math.max(0, Math.min(selRow - (maxRows >> 1),
    total - maxRows));
  return { rows: rows.slice(start, start + maxRows), start, total };
}

// One-line folded strip for the graph panel, e.g.
// "○─◆─▶3 Build─○─● · looking 6/6 Done · end"
// Current segment always expands its label, even when
// selection is elsewhere; selected glyph is bracketed.
// No current: "○─✗─○ · no current marked · looking …".
// opts.currentOutside: current exists but a filter
// hides it — named, never reported as unmarked.
// Long strips window around current+selected with "…"
// gaps and stay within budget cells.
export function stripLabel(items, opts = {}) {
  const ascii = !!opts.ascii;
  const budget = opts.budget || STRIP_BUDGET;
  const sep = ascii ? "-" : "─";
  const gap = ascii ? ".." : "…";
  const total = items.length;
  if (!total) return "";
  const sel = Math.max(0, Math.min(opts.selected || 0, total - 1));
  const curIdx = items.findIndex((it) => it.current);
  const selItem = items[sel];

  const suffixFor = (labelMax) => {
    const looking = "looking " + selItem.n + "/" + total + " " +
      truncCells(selItem.label || selItem.ref || "?", labelMax, ascii) +
      (selItem.kind && selItem.kind !== "step"
        ? " · " + selItem.kind : "");
    if (curIdx === sel) return " · " + selItem.n + "/" + total;
    if (curIdx >= 0) return " · " + looking;
    if (opts.currentOutside)
      return " · " + currentMark(ascii) +
        truncCells(opts.currentOutside, labelMax, ascii) +
        " (filtered out) · " + looking;
    return " · no current marked · " + looking;
  };

  const segment = (i, labelMax) => {
    const it = items[i];
    if (i === curIdx)
      return currentMark(ascii) + it.n + " " +
        truncCells(it.label || it.ref || "?", labelMax, ascii);
    const g = stripGlyph(it, ascii);
    return i === sel ? "[" + g + "]" : g;
  };

  for (const labelMax of [14, 10, 7]) {
    const suffix = suffixFor(labelMax);
    const room = budget - cellWidth(suffix);
    const all = items.map((_, i) => segment(i, labelMax)).join(sep);
    if (cellWidth(all) <= room) return all + suffix;
    // Window: seed with current+selected, grow neighbours
    // alternately until the next segment would overflow.
    const keep = new Set([sel]);
    if (curIdx >= 0) keep.add(curIdx);
    const render = () => {
      const idx = [...keep].sort((a, b) => a - b);
      let out = "", prev = null;
      for (const i of idx) {
        if (prev !== null)
          out += (i === prev + 1 ? sep : sep + gap + sep);
        out += segment(i, labelMax);
        prev = i;
      }
      return out;
    };
    if (cellWidth(render()) > room) continue;
    let grew = true;
    while (grew) {
      grew = false;
      const idx = [...keep].sort((a, b) => a - b);
      for (const cand of [idx[0] - 1, idx[idx.length - 1] + 1,
        sel - 1, sel + 1,
        ...(curIdx >= 0 ? [curIdx - 1, curIdx + 1] : [])]) {
        if (cand < 0 || cand >= total || keep.has(cand)) continue;
        keep.add(cand);
        if (cellWidth(render()) <= room) { grew = true; }
        else keep.delete(cand);
      }
    }
    return render() + suffix;
  }
  // Tiny budget fallback: current (or selected) + suffix,
  // hard-truncated to budget so the line never overflows.
  const head = segment(curIdx >= 0 ? curIdx : sel, 6);
  return truncCells(head + suffixFor(6), budget, ascii);
}
