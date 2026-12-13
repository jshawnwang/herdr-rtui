// layout-1998 — preset 6 "1998": retro window chrome in cells.
// Teal desktop, gray windows, navy title bars, a Start button.
// The agents list and status are real; the nostalgia is free.
// Pair with layouts/1998.json (win98-ish root colors);
// run standalone:
//   herdr-rtui --demo --mod mods/layout-1998/mod.js
import { agents, terminals, selected, source, live } from "herdr";
import { v_flex, h_flex, div, text, paragraph, list, button, pty_pane } from "ratatui-shell";

// #163: prefix+enter/esc are core focus/unfocus.
export const hotkeys = {};

const TEAL = "#008080", GRAY = "#c0c0c0", NAVY = "#000080", WHITE = "#ffffff";
const BLACK = "#000000", DARK = "#404040";

export default function render() {
  const rows = agents();
  const sel = selected();
  const count = (s) => rows.filter((a) => a.status === s).length;
  const titleBar = (label) => text(` ${label}   [_] [□] [x] `,
    { bold: true, fg: WHITE, bg: NAVY });
  return v_flex([
    text("6 · 1998 — herdr-rtui, now with window chrome",
      { bold: true, fg: WHITE, bg: TEAL }),
    h_flex([
      div([
        titleBar("Agents"),
        list(rows.map((a) =>
          `${a.focused ? ">" : " "} ${a.title} — ${a.status}`),
          { title: " my agents ", weight: 5 }),
        paragraph(`${count("working")} working · ${count("blocked")} blocked\n` +
          `${count("idle")} idle · ${terminals().length} terminal(s)`,
          { fg: DARK }),
      ], { title: " window ", padding: 1, weight: 2, bg: GRAY, fg: BLACK }),
      div([
        titleBar("Terminal — " + (sel ?? "none")),
        pty_pane({ weight: 6 }),
        paragraph("Enter focuses · prefix+Esc back · type + Enter sends",
          { fg: DARK }),
      ], { title: " window ", padding: 1, weight: 3, bg: GRAY, fg: BLACK }),
    ], { gap: 1, weight: 8 }),
    // The taskbar. Start is a joke button (refresh); the clock
    // slot shows the honest source instead of a fake time.
    h_flex([
      button("[ Start ]", "refresh", { weight: 2, bold: true, fg: BLACK, bg: GRAY }),
      button("Agents", "refresh", { weight: 2, fg: BLACK, bg: GRAY }),
      button("Quit (Ctrl+B q)", "quit", { weight: 2, fg: BLACK, bg: GRAY }),
      paragraph((live() ? "hc live" : source()) + " ", { fg: BLACK, bg: GRAY, weight: 4 }),
    ], { gap: 1 }),
    paragraph("no drivers were harmed. drag-select + copy still works (OSC 52).",
      { fg: WHITE, bg: TEAL }),
  ], { gap: 1, bg: TEAL });
}
