// example-clock — analog clock face with date and uptime.
// Shows: render-function mod, setInterval, module state that
// survives host refreshes, herdr live/source status. The face
// is drawn in JS as braille text rows (2x4 dots per cell) and
// rendered with the existing text() API — no host canvas node,
// so the mod stays plain ratatui-shell vocabulary. One fg per
// text row is the limit: hands share the face color.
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

// Analog face: 20x10 cells = 40x40 braille dots, so the rim is
// round in a pane whose cells are about twice as tall as wide.
// Sized to fit unshrunk in the expanded snapshot pane (face +
// digital + date/uptime/hc/buttons = 17 rows) and the 32-wide
// right pane (mod.json) with the div border.
const COLS = 20, ROWS = 10, R = 19, C = 19.5;
const BITS = [[0, 0, 0x01], [0, 1, 0x02], [0, 2, 0x04], [1, 0, 0x08],
              [1, 1, 0x10], [1, 2, 0x20], [0, 3, 0x40], [1, 3, 0x80]];

function face(now) {
  const dots = Array.from({ length: ROWS * 4 }, () => new Uint8Array(COLS * 2));
  const plot = (x, y) => {
    x = Math.round(x); y = Math.round(y);
    if (x >= 0 && x < COLS * 2 && y >= 0 && y < ROWS * 4) dots[y][x] = 1;
  };
  const line = (x0, y0, x1, y1) => {
    const n = Math.ceil(Math.max(Math.abs(x1 - x0), Math.abs(y1 - y0)) * 2);
    for (let i = 0; i <= n; i++) plot(x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n);
  };
  // deg clockwise from 12 o'clock, like a real clock hand.
  const at = (deg, r) => {
    const t = deg * Math.PI / 180;
    return [C + r * Math.sin(t), C - r * Math.cos(t)];
  };
  for (let a = 0; a < 360; a++) plot(...at(a, R));            // rim
  for (let h = 0; h < 12; h++) line(...at(h * 30, R - 3), ...at(h * 30, R)); // hour ticks
  const s = now.getSeconds() + now.getMilliseconds() / 1000;
  const m = now.getMinutes() + s / 60;
  const h = (now.getHours() % 12) + m / 60;
  line(C, C, ...at(h * 30, 10));   // hour hand, advances with minutes
  line(C, C, ...at(m * 6, 15));    // minute hand, advances with seconds
  line(C, C, ...at(s * 6, 17));    // second hand
  plot(C, C);
  const rows = [];
  for (let y = 0; y < ROWS; y++) {
    let row = "";
    for (let x = 0; x < COLS; x++) {
      let v = 0;
      for (const [dx, dy, bit] of BITS) if (dots[y * 4 + dy][x * 2 + dx]) v |= bit;
      row += String.fromCodePoint(0x2800 + v);
    }
    rows.push(row);
  }
  return rows;
}

export default function render() {
  const now = new Date();
  const clock = `${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`;
  return v_flex([
    div([
      ...face(now).map((row) => text(row, { fg: "#00d4ff" })),
      text(" ".repeat(6) + clock, { bold: true, fg: "#39ff14" }),
    ], { title: " local time " }),
    paragraph(now.toDateString()),
    paragraph(`uptime ${uptime(Math.floor((Date.now() - started) / 1000))}  ticks ${ticks}`),
    paragraph(live() ? "hc: live" : "hc: demo (" + source() + ")"),
    h_flex([button("Refresh (r)", "refresh"), button("Quit (Ctrl+B q)", "quit")], { gap: 2 }),
  ], { gap: 1 });
}
