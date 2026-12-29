// example-panel-html — panel.html escape hatch with a
// declarative fallback (refs #692 slice 5, auto-serving
// refs #770). Declared canonically in
// herdr.universal.json beside this file (mod.json also
// carries the legacy "panel" string). The backend serves
// panel.html on panel open; the render() tree below is
// the fallback every surface can show. Where a WebView
// host exists it renders panel.html instead, sandboxed,
// actions through the same declared ids.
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
