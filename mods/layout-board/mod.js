// layout-board — preset 4 "Board": kanban columns by agent
// status — working / blocked / idle / done — one card per agent.
// Blocked first-class: that column is the one that needs you.
// Pair with layouts/board.json; run standalone:
//   herdr-rtui --demo --mod mods/layout-board/mod.js
import { agents, source, live, theme } from "herdr";
import { v_flex, h_flex, div, text, paragraph, button } from "ratatui-shell";

// #163: prefix+n new space, prefix+, rename (tab cycle Alt+Left/Right); terminal
// selection uses unreserved prefix+down/up.
export const hotkeys = { "prefix+down": "select_next", "prefix+up": "select_prev" };

export default function render() {
  const t = theme();
  const rows = agents();
  const cols = [
    ["working", t.working, "in motion"],
    ["blocked", t.blocked, "needs you"],
    ["idle", t.idle, "waiting"],
    ["done", t.done, "finished"],
  ];
  const column = ([status, color, hint]) => {
    const cards = rows.filter((a) => a.status === status);
    return div([
      text(`${status} (${cards.length})`, { bold: true, fg: color }),
      paragraph(hint, { fg: t.dim }),
      ...(cards.length
        ? cards.map((a) => div([
            paragraph(`${a.focused ? ">" : " "} ${a.title}\ntab ${a.tab} · ${a.status}`,
              { bold: a.focused, fg: color }),
          ], { title: " card ", padding: 0, weight: 2 }))
        : [paragraph("— empty —", { fg: t.dim })]),
    ], { title: ` ${status} `, padding: 1, weight: 1 });
  };
  const blocked = rows.filter((a) => a.status === "blocked").length;
  return v_flex([
    text("4 · Board — agents by status", { bold: true, fg: t.accent }),
    paragraph(blocked
      ? `${blocked} blocked — those cards need a human. ` + (live() ? "hc live" : source())
      : "nothing blocked. " + (live() ? "hc live" : source()),
      { fg: blocked ? t.blocked : t.muted, bold: blocked > 0 }),
    h_flex(cols.map(column), { gap: 1, weight: 9 }),
    paragraph("j/k moves the sidebar selection; cards follow agent status live.",
      { fg: t.muted }),
    h_flex([button("Refresh (r)", "refresh"), button("Close", "close")], { gap: 2 }),
  ], { gap: 1 });
}
