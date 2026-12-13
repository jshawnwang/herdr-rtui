// example-layout — layout demo: columns, flex weights, nesting.
// Shows: h_flex/v_flex weights, titled divs, table + list +
// buttons side by side. Resize the terminal to see weights flex.
// Run: cargo run -p herdr-rtui -- --mod mods/example-layout/mod.js
import { terminals, machines } from "herdr";
import { v_flex, h_flex, div, text, paragraph, table, list, button } from "ratatui-shell";

export default function render() {
  return v_flex([
    text("layout — weights decide who grows", { bold: true }),
    h_flex([
      div([
        list(terminals().map((t) => t.label), { title: " terminals " }),
        paragraph("weight 1 column"),
      ], { title: " left (w1) ", padding: 1, weight: 1 }),
      div([
        table([["terminal", "detail"],
               ...terminals().map((t) => [t.label, t.detail])]),
        paragraph("weight 3 column: the table gets the room"),
      ], { title: " middle (w3) ", padding: 1, weight: 3 }),
      div([
        list(machines().map((m) => m.label), { title: " machines " }),
        paragraph("weight 1 column"),
      ], { title: " right (w1) ", padding: 1, weight: 1 }),
    ], { gap: 1, weight: 6 }),
    h_flex([
      button("Refresh (r)", "refresh"),
      button("Quit (Ctrl+B q)", "quit"),
      paragraph("gap 2 between buttons"),
    ], { gap: 2 }),
  ], { gap: 1 });
}
