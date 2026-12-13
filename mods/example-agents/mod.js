// example-agents — agents dashboard with status colors.
// Shows: agents() compat binding, status summary counts, table,
// clickable Refresh button. Status colors come from theme().
// Run: cargo run -p herdr-rtui -- --mod mods/example-agents/mod.js
import { agents, theme, source, live } from "herdr";
import { v_flex, h_flex, div, text, paragraph, table, button } from "ratatui-shell";

export default function render() {
  const t = theme();
  const rows = agents();
  const count = (s) => rows.filter((a) => a.status === s).length;
  const dot = { working: t.working, blocked: t.blocked, done: t.done, idle: t.idle };
  return v_flex([
    text("agents", { bold: true }),
    paragraph(
      `${rows.length} agent(s) — ${count("working")} working, ` +
      `${count("blocked")} blocked, ${count("done")} done, ${count("idle")} idle`),
    div([table([
      ["", "agent", "status", "space"],
      ...rows.map((a) => ["*", a.title, a.status, a.space_name || a.space]),
    ])], { title: " agents() ", padding: 0, weight: 5 }),
    ...rows.map((a) =>
      text(`* ${a.title} — ${a.status}${a.focused ? " (selected)" : ""}`,
           { fg: dot[a.status] || t.muted })),
    paragraph(live() ? "live" : "demo: " + source(), { fg: t.muted }),
    h_flex([button("Refresh (r)", "refresh"), button("Quit (Ctrl+B q)", "quit")], { gap: 2 }),
  ], { gap: 1 });
}
