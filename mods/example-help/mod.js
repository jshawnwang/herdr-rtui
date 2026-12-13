// example-help — keybinding help panel.
// Shows: rendering host data (herdr.helpSections() /
// herdr.prefix()) as tables side by side. Nothing is
// hard-coded here: the host builds the sections from the
// configured prefix + your bindings, the same data behind
// the built-in prefix+? overlay, so this panel can never
// drift from the real keys or claim the wrong prefix.
// Run: cargo run -p herdr-rtui -- --mod mods/example-help/mod.js
import { helpSections, prefix } from "herdr";
import { v_flex, h_flex, div, text, paragraph, table } from "ratatui-shell";

export default function render() {
  const sections = helpSections();
  const p = prefix();
  if (!sections.length) {
    return v_flex([
      text("herdr-rtui keys", { bold: true }),
      paragraph("This host did not supply help sections. " +
                (p ? `Press ${p} then ? for the built-in help overlay.`
                   : "Press your prefix then ? for the built-in help overlay.")),
    ], { gap: 1 });
  }
  // Split sections into two columns, each section to the
  // currently shorter column, so the layout follows whatever
  // sections/rows the host sends (custom config = more rows).
  const columns = [[], []];
  const heights = [0, 0];
  for (const s of sections) {
    const i = heights[0] <= heights[1] ? 0 : 1;
    columns[i].push(s);
    heights[i] += s.rows.length + 2;
  }
  const column = (list) => v_flex(list.map((s) =>
    div([table(s.rows)],
        { title: ` ${s.title} `, padding: 0, weight: s.rows.length + 2 })),
    { gap: 1, weight: 1 });
  return v_flex([
    text("herdr-rtui keys", { bold: true }),
    h_flex(columns.map(column), { gap: 1, weight: 4 }),
    paragraph("Hot-reloads on save. Prefix/bindings: " +
              "settings.json + keys.json in your herdr-rtui home."),
  ], { gap: 1 });
}
