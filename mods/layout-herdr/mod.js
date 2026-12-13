// layout-herdr — preset 1 "Herdr": the default layout.
// Agents list beside the selected terminal's pty pane, with a
// status line. Pair with layouts/herdr.json (root theme/colors
// + this mod ref); run standalone:
//   herdr-rtui --demo --mod mods/layout-herdr/mod.js
// j/k select in the sidebar, Enter focuses the pane, prefix+Esc back.
import { agents, terminals, machines, selected, focused, source, live, theme } from "herdr";
import { v_flex, h_flex, div, text, paragraph, list, button, pty_pane } from "ratatui-shell";

// #163: prefix+enter/esc are core focus/unfocus.
export const hotkeys = {};

export default function render() {
  const t = theme();
  const rows = agents();
  const sel = selected();
  const count = (s) => rows.filter((a) => a.status === s).length;
  const dot = { working: t.working, blocked: t.blocked, done: t.done, idle: t.idle };
  return v_flex([
    text("1 · Herdr — agents + selected terminal", { bold: true, fg: t.accent }),
    paragraph(
      `${rows.length} agent(s): ${count("working")} working · ` +
      `${count("blocked")} blocked · ${count("idle")} idle · ` +
      `${machines().length} machine(s) · ${live() ? "hc live" : source()}`,
      { fg: t.muted }),
    h_flex([
      div([
        ...rows.map((a) => text(
          `${a.focused ? ">" : " "} * ${a.title}\n    ${a.status}`,
          { fg: dot[a.status] || t.muted, bold: a.focused })),
        paragraph(rows.length ? "j/k in sidebar selects" : "no agents yet — start one in hc",
          { fg: t.dim }),
      ], { title: " agents ", padding: 1, weight: 2 }),
      div([pty_pane({ weight: 1 })],
        { title: ` selected: ${sel ?? "-"}${focused() ? " (focused)" : ""} `,
          padding: 0, weight: 3 }),
    ], { gap: 1, weight: 8 }),
    paragraph(`${terminals().length} terminal(s) · Enter focus pane · type + Enter sends a line · Esc unfocus`,
      { fg: t.muted }),
    h_flex([button("Refresh (r)", "refresh"), button("Quit (Ctrl+B q)", "quit")], { gap: 2 }),
  ], { gap: 1 });
}
