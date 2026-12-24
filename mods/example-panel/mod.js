// example-panel — one declarative tree, every frontend
// (refs #673 slice B1). The render() tree below is what
// the TUI dock paints as cells AND what the headless
// panel host serves to VS Code as rows/buttons: same
// mod, same backend instance, no per-frontend logic.
// Increment in VS Code and the count (and badge) move
// for every frontend; open it in the TUI dock and the
// same buttons work there.
// Run: cargo run -p herdr-rtui -- --mod mods/example-panel/mod.js
import { action, setBadge } from "herdr";
import { v_flex, text, paragraph, button } from "ratatui-shell";

let count = 0;

function publish() {
  setBadge(count > 0 ? String(count) : null);
}

action("panel_increment", () => { count += 1; publish(); });
action("panel_reset", () => { count = 0; publish(); });

export default function render() {
  return v_flex([
    text("panel — one tree, every frontend", { bold: true }),
    paragraph("count: " + count),
    paragraph(
      "This tree renders as TUI cells in the dock and as " +
      "a VS Code webview panel from the headless backend."),
    button("Increment", "panel_increment"),
    button("Reset", "panel_reset"),
    button("Close", "close"),
  ], { gap: 1 });
}
