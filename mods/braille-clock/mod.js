// braille-clock — analog clock face in a floating window
// overlay (#192). mod.json declares place:"none" +
// overlay:{kind:"window", key, keep}, so the picker and an
// explicit --mod open it as a non-modal window over the
// pane (drag its title bar, × closes, position remembered,
// reopens next start) instead of expanding the mod strip.
// Shows: render-function mod, setInterval ticking in an
// overlay session, module state that survives host
// refreshes. The face is drawn in JS as braille text rows
// (2x4 dots per cell) with the existing text() API — no
// host canvas node. One fg per text row: hands share the
// face color.
// Renamed from example-clock (#213, when paint-clock
// landed); the old name still works as an alias for
// --mod, settings, picker search, and kept windows.
// Run: cargo run -p herdr-rtui -- --mod mods/braille-clock/mod.js
import { v_flex, div, text } from "ratatui-shell";

setInterval(() => {}, 1000);

const pad = (n) => String(n).padStart(2, "0");

// Analog face: 20x10 cells = 40x40 braille dots, so the rim
// is round in cells about twice as tall as wide. Face +
// digital + div border = 22x12 content; the host overlay
// frame adds its border/title/× around that.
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
  ]);
}
