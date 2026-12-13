// example-clock — async clock with date, uptime and a tick bar.
// Shows: render-function mod, setInterval, module state that
// survives host refreshes, herdr live/source status.
// Run: cargo run -p herdr-rtui -- --mod mods/example-clock/mod.js
import { source, live } from "herdr";
import { v_flex, h_flex, div, text, paragraph, button } from "ratatui-shell";

const started = Date.now();
let ticks = 0;
setInterval(() => { ticks++; }, 1000);

const pad = (n) => String(n).padStart(2, "0");
function uptime(s) {
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
  return h > 0 ? `${h}h ${pad(m)}m ${pad(s % 60)}s` : `${m}m ${pad(s % 60)}s`;
}

export default function render() {
  const now = new Date();
  const clock = `${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`;
  const bar = "#".repeat(now.getSeconds() % 30).padEnd(30, ".");
  return v_flex([
    text("clock", { bold: true }),
    div([text(clock, { bold: true, fg: "#39ff14" })], { title: " local time ", padding: 1 }),
    paragraph(now.toDateString()),
    paragraph(`uptime ${uptime(Math.floor((Date.now() - started) / 1000))}  ticks ${ticks}`),
    text(`[${bar}]`, { fg: "#00d4ff" }),
    paragraph(live() ? "hc: live" : "hc: demo (" + source() + ")"),
    h_flex([button("Refresh (r)", "refresh"), button("Quit (Ctrl+B q)", "quit")], { gap: 2 }),
  ], { gap: 1 });
}
