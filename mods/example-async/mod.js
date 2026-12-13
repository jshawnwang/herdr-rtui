// Async mod example: a clock + counter that updates itself.
//
// Export a render *function* (not a tree) and the host keeps this
// module alive: `ticks` and the interval survive host refreshes,
// and render() is re-called when a timer fires or herdr data
// changes. Timers are host-driven (setTimeout / setInterval /
// clearTimeout / clearInterval, plus sleep(ms)); they only fire
// while herdr-rtui's TUI loop ticks. --check / --snapshot show
// the first render and exit without waiting.
//
// Run it with:
//   cargo run -p herdr-rtui -- --mod mods/example-async/mod.js
import { terminals, source, live } from "herdr";
import { v_flex, text, paragraph, list, button, h_flex } from "ratatui-shell";

let ticks = 0;
const started = Date.now();

setInterval(() => {
  ticks++;
}, 1000);

export default function render() {
  const elapsed = Math.floor((Date.now() - started) / 1000);
  const clock = new Date().toLocaleTimeString();
  return v_flex(
    [
      text("herdr-rtui async mod — clock + counter"),
      paragraph(
        `clock: ${clock}  ticks: ${ticks}  elapsed: ${elapsed}s  ` +
          (live() ? "live" : "demo: " + source())
      ),
      list(terminals().map((t) => `${t.label} — ${t.detail}`), {
        title: " terminals ",
      }),
      h_flex([button("Refresh (r)", "refresh"), button("Quit (Ctrl+B q)", "quit")], {
        gap: 2,
      }),
    ],
    { gap: 1 }
  );
}
