// layout-terminals — preset 2 "Terminals": every terminal as a
// card in a grid, selected terminal's pane below.
// Pair with layouts/terminals.json; run standalone:
//   herdr-rtui --demo --mod mods/layout-terminals/mod.js
import { terminals, selected, source, live, theme } from "herdr";
import { v_flex, h_flex, div, text, paragraph, button, pty_pane } from "ratatui-shell";

// #163: prefix+n new space, prefix+, rename (tab cycle Alt+Left/Right); terminal
// selection uses unreserved prefix+down/up.
export const hotkeys = { "prefix+down": "select_next", "prefix+up": "select_prev" };

const statusOf = (detail) => {
  const s = String(detail || "").toLowerCase();
  for (const w of ["blocked", "working", "done", "idle"]) if (s.includes(w)) return w;
  return "idle";
};

export default function render() {
  const t = theme();
  const rows = terminals();
  const sel = selected();
  const dot = { working: t.working, blocked: t.blocked, done: t.done, idle: t.idle };
  const card = (term) => {
    const st = statusOf(term.detail);
    const isSel = (term.address || term.label) === sel;
    return div([
      paragraph(
        `${isSel ? ">" : " "} ${term.label}  * ${st}\n` +
        `${term.detail}\n` +
        ((term.output || []).slice(-2).join("\n") || "(no output yet)"),
        { fg: dot[st], bold: isSel }),
    ], { title: ` ${term.address || term.label} `, padding: 0, weight: 1 });
  };
  // Two cards per row; an odd last card gets a filler twin so
  // the grid keeps its columns.
  const grid = [];
  for (let i = 0; i < rows.length; i += 2) {
    const pair = rows.slice(i, i + 2).map(card);
    if (pair.length === 1) pair.push(div([paragraph("empty slot", { fg: t.dim })],
      { title: " — ", padding: 1, weight: 1 }));
    grid.push(h_flex(pair, { gap: 1, weight: 4 }));
  }
  return v_flex([
    text("2 · Terminals — all of them, at a glance", { bold: true, fg: t.accent }),
    paragraph(`${rows.length} terminal(s) · selected ${sel ?? "-"} · ` +
      (live() ? "hc live" : source()) + " · j/k moves",
      { fg: t.muted }),
    ...(grid.length ? grid : [paragraph("no terminals yet — start one in hc", { fg: t.muted })]),
    div([pty_pane({ weight: 1 })], { title: " selected terminal ", padding: 0, weight: 5 }),
    h_flex([button("Refresh (r)", "refresh"), button("Close", "close")], { gap: 2 }),
  ], { gap: 1 });
}
