// example-help — keybinding help panel.
// Shows: static pretty mod, tables side by side, no state.
// Ctrl+B ? opens the built-in help overlay (#152) anywhere;
// pair with mods/legacy-hotkeys for the full legacy bindings.
// Run: cargo run -p herdr-rtui -- --mod mods/example-help/mod.js
import { v_flex, h_flex, div, text, paragraph, table } from "ratatui-shell";

export default v_flex([
  text("herdr-rtui keys", { bold: true }),
  h_flex([
    div([table([
      ["key", "action"],
      ["j / k, up / down", "select terminal"],
      ["s / m", "space / machine"],
      ["Enter", "focus pty pane"],
      ["Esc", "unfocus (back)"],
      ["type + Enter", "send line"],
      ["} / {", "expand mod"],
      ["r", "refresh snapshot"],
            ["mouse click", "mod buttons"],
    ])], { title: " built-in ", padding: 0, weight: 1 }),
    div([table([
      ["ctrl+b then", "action"],
      ["c", "new tab"],
      ["n / p", "next / prev tab"],
      ["1..9", "tab by index"],
      ["v / -", "split pane"],
      ["b", "toggle sidebar"],
      ["i", "report issue"],
      ["?", "help overlay (built-in)"],
      ["q", "quit"],
    ])], { title: " prefix keys ", padding: 0, weight: 1 }),
  ], { gap: 1, weight: 4 }),
  paragraph("Edit a mod file and save: it hot-reloads. " +
            "Config: ~/.config/herdr-app/settings.json + keys.json. " +
            "See mods/README.md for all examples."),
], { gap: 1 });
