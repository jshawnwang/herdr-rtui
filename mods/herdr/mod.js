// herdr — functional dashboard mod (#112/#195). Not shown
// by default: open it from the picker (prefix+m) or with
// --mod herdr; it docks right (52 cols) beside the terminal.
// The terminal pane is the one place you type (#68).
import { agents, terminals, machines, live, source, prefix } from "herdr";
import { v_flex, h_flex, text, paragraph, table, button } from "ratatui-shell";

export default function render() {
  const rows = agents();
  const count = (s) => rows.filter((a) => a.status === s).length;
  const p = prefix() || "prefix";
  const head = live()
    ? `● hc live · ${terminals().length} terminal(s) · ${count("working")} working · ${count("blocked")} blocked · ${machines().length} machine(s)`
    : `○ demo — ${source()}`;
  return v_flex([
    text(head, { bold: true }),
    table([
      ["terminal", "status", "space"],
      ...rows.map((a) => [a.title, a.status, a.space_name || a.space || "main"]),
    ]),
    paragraph(
      "Click a terminal (left) or the terminal pane, type, Enter sends. " +
      `${p} then: c new tab · n/p switch tab · b sidebar · ? help · i report issue · q quit`
    ),
    // Report issue is host-handled ("report_issue", like
    // refresh/quit): copies the prefilled issue URL with
    // diagnostics and opens it. Also always in the tab bar.
    h_flex([
      button("Refresh (r)", "refresh"),
      button("Report issue", "report_issue"),
      button(`Quit (${p} q)`, "quit"),
    ], { gap: 1 }),
  ], { gap: 1 });
}
