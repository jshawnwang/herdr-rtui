// example-monitor — watch the sidebar-selected terminal.
// Shows: pty_pane, selected()/focused(), live/source status,
// mod hotkeys (prefix+m refresh, prefix+enter focus).
// Select with j/k, Enter focuses the pane, type + Enter sends a
// line (live hc) or echoes (demo), Esc unfocuses.
// Run: cargo run -p herdr-rtui -- --mod mods/example-monitor/mod.js
import { terminals, machines, selected, focused, source, live } from "herdr";
import { v_flex, h_flex, text, paragraph, pty_pane, button } from "ratatui-shell";

export const hotkeys = {
  "prefix+m": "refresh",
  "prefix+enter": "focus",
  "prefix+esc": "unfocus",
};

export default function render() {
  const sel = selected();
  const term = terminals().find((t) => (t.address || t.label) === sel);
  return v_flex([
    text("monitor — " + (term ? term.label : "no terminal selected"), { bold: true }),
    paragraph(
      `selected: ${sel ?? "-"}  focused: ${focused() ? "yes" : "no"}  ` +
      `terminals: ${terminals().length}  machines: ${machines().length}`),
    paragraph(live() ? "hc live, events on" : "demo data: " + source()),
    // No argument: follows the sidebar selection.
    pty_pane({ weight: 6 }),
    h_flex([button("Refresh (r)", "refresh"), button("Quit (Ctrl+B q)", "quit")], { gap: 2 }),
  ], { gap: 1 });
}
