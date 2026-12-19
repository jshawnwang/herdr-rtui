// example-canvas — canvas shape list (rtui extension):
// kitty pixels in kitty terminals, braille fallback (#513).
// Shows: canvas() with line/circle/rect/points shapes in
// normalized coords (x right, y down, 0..1), per-shape fg,
// explicit height in rows. canvas is NOT an upstream GPUI API:
// herdr-app mods draw with PathBuilder/paint_path, which route B
// auto-routes onto this same backend (mods/example-paint).
// Which example do you want? This one (A) is the beautiful
// path: declarative per-shape color, normalized coords,
// aspect-corrected circles, predictable height/title — finer
// control in cells, preferred for new hr-native mods.
// example-paint (B) is the convenient path: upstream-shaped,
// so herdr-app mods port unchanged. Note normalized x/y
// stretch with the pane; only the circle radius is aspect-
// corrected (fraction of the smaller dot dimension), so the
// sun stays round at any pane size while lines/rects stretch.
// Run: cargo run -p herdr-rtui -- --mod mods/example-canvas/mod.js
import { v_flex, h_flex, paragraph, button, canvas } from "ratatui-shell";

let ticks = 0;
setInterval(() => { ticks++; }, 1000);

const line = (x1, y1, x2, y2, fg) => ({ type: "line", x1, y1, x2, y2, fg });

export default function render() {
  const now = new Date();
  const pad = (n) => String(n).padStart(2, "0");
  const clock = `${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`;
  return v_flex([
    canvas([
      { type: "rect", x: 0.01, y: 0.03, w: 0.98, h: 0.94, fg: "#2e3d5f" },
      // Sun: round at any aspect (host aspect-corrects r).
      { type: "circle", cx: 0.8, cy: 0.3, r: 0.2, fg: "#ffc440" },
      // Stars.
      { type: "points", fg: "#e8ecf4", points: [
        [0.08, 0.15], [0.18, 0.3], [0.3, 0.12], [0.42, 0.25],
        [0.55, 0.14], [0.64, 0.32], [0.25, 0.42], [0.5, 0.4],
      ] },
      // Mountains.
      line(0.03, 0.88, 0.32, 0.45, "#39ff14"),
      line(0.32, 0.45, 0.52, 0.78, "#39ff14"),
      line(0.52, 0.78, 0.72, 0.52, "#00d4ff"),
      line(0.72, 0.52, 0.97, 0.88, "#00d4ff"),
      // House: rect walls + line roof + point window.
      { type: "rect", x: 0.1, y: 0.66, w: 0.13, h: 0.22, fg: "#ff5555" },
      line(0.08, 0.66, 0.165, 0.54, "#ff5555"),
      line(0.165, 0.54, 0.25, 0.66, "#ff5555"),
      { type: "points", points: [[0.165, 0.77]], fg: "#ffc440" },
    ], { height: 9, title: " canvas scene " }),
    paragraph(`${clock}  ticks ${ticks}  line/circle/rect/points, kitty/braille auto`),
    h_flex([button("Refresh (r)", "refresh"), button("Close", "close")], { gap: 2 }),
  ], { gap: 1 });
}
