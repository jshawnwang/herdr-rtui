// example-panel — one declarative tree, every frontend
// (refs #673 slices B1+B2). The render() tree below is
// what the TUI dock paints as cells AND what the headless
// panel host serves to VS Code as rows: text, buttons,
// input, image and groups from the same backend instance,
// no per-frontend logic. Increment or submit a name in
// VS Code and the count/greeting (and badge) move for
// every frontend; open it in the TUI dock and the same
// buttons/field work there.
// Run: cargo run -p herdr-rtui -- --mod mods/example-panel/mod.js
import { action, setBadge } from "herdr";
import { v_flex, h_flex, text, paragraph, button, image }
  from "ratatui-shell";
import { Input, InputState } from "gpui-base";

let count = 0;
let greeting = "";
const name = InputState.new({ placeholder: "your name" });
name.on("submit", () => {
  greeting = "hello, " + name.value();
});

function publish() {
  setBadge(count > 0 ? String(count) : null);
}

action("panel_increment", () => { count += 1; publish(); });
action("panel_reset", () => { count = 0; publish(); });

const dot = "<svg xmlns='http://www.w3.org/2000/svg' " +
  "width='48' height='48'><circle cx='24' cy='24' r='18' " +
  "fill='#39ff14'/></svg>";

export default function render() {
  return v_flex([
    text("panel — one tree, every frontend", { bold: true }),
    paragraph("count: " + count),
    paragraph(
      "This tree renders as TUI cells in the dock and as " +
      "a VS Code webview panel from the headless backend."),
    h_flex([
      button("Increment", "panel_increment"),
      button("Reset", "panel_reset"),
    ], { title: "counter", gap: 1 }),
    Input.new(name),
    paragraph(greeting || "submit a name"),
    image({ svg: dot, alt: "green dot", w: 48, h: 48 }),
    button("Close", "close"),
  ], { gap: 1 });
}
