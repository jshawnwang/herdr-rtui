// example-panel-html — panel.html escape hatch with a
// declarative fallback (refs #692 slice 5). The render()
// tree below is the fallback every surface can show; where
// a WebView host exists it may render panel.html instead,
// sandboxed, actions through the same declared ids.
// Without this fallback the mod would be labelled
// Partial (webview-only), never universal Full.
import { action } from "herdr";
import { v_flex, text, button } from "ratatui-shell";

let count = 0;
action("panel_increment", () => { count += 1; });

export default function render() {
  return v_flex([
    text("panel.html example — count: " + count, { bold: true }),
    button("Increment", "panel_increment"),
  ]);
}
