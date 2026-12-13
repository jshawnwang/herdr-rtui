// layout-code — preset 3 "Code": explorer + editor-ish pane +
// terminal along the bottom, editor-window style.
// Honest cells: this preset's explorer lists agents/terminals
// (real data, not a fake file tree; for real files+diff see
// mods/files-diff) and the
// editor pane shows the selected terminal's recent output as
// read-only text. Pair with layouts/code.json; run standalone:
//   herdr-rtui --demo --mod mods/layout-code/mod.js
import { agents, terminals, selected, source, live, theme } from "herdr";
import { v_flex, h_flex, div, text, paragraph, list, button, pty_pane } from "ratatui-shell";

// #163: prefix+enter/esc are core focus/unfocus.
export const hotkeys = {};

export default function render() {
  const t = theme();
  const rows = agents();
  const sel = selected();
  const term = terminals().find((x) => (x.address || x.label) === sel) || terminals()[0];
  const lines = (term && term.output) || [];
  const numbered = lines.length
    ? lines.map((l, i) => String(i + 1).padStart(3) + " │ " + l).join("\n")
    : "(no output captured for the selected terminal yet)";
  return v_flex([
    text("3 · Code — explorer / editor / terminal", { bold: true, fg: t.accent }),
    h_flex([
      div([
        text("EXPLORER", { bold: true, fg: t.muted }),
        list(rows.map((a) => `${a.focused ? ">" : " "} ${a.title} [${a.status[0]}]`),
          { title: " agents ", weight: 4 }),
        paragraph("[w]orking [b]locked\n[i]dle [d]one\nfiles+diff:\nmods/files-diff", { fg: t.dim }),
      ], { title: " side bar ", padding: 0, weight: 3 }),
      div([
        text((term ? term.label : "no terminal") + " — recent output (read-only)",
          { bold: true }),
        paragraph(numbered, { weight: 6 }),
        paragraph("editing happens in the terminal below, not here.",
          { fg: t.dim }),
      ], { title: " editor ", padding: 0, weight: 4 }),
    ], { gap: 1, weight: 7 }),
    div([pty_pane({ weight: 1 })],
      { title: ` terminal: ${sel ?? "-"} · Enter focus, prefix+Esc back `, padding: 0, weight: 4 }),
    paragraph((live() ? "hc live" : source()) + " · j/k selects an agent",
      { fg: t.muted }),
    h_flex([button("Refresh (r)", "refresh"), button("Quit (Ctrl+B q)", "quit")], { gap: 2 }),
  ], { gap: 1 });
}
