// gameboy — killer demo mod (#292), just for fun.
//
// A real Game Boy game (Tobu Tobu Girl, homebrew) running in
// a terminal pane: vendored JS emulator core in QuickJS,
// canvas() braille screen, clickable joypad + prefix hotkeys,
// attract mode until you touch it. It proves the mod runtime
// (timers + canvas + click/hotkey input, in cells, no GPU);
// it is NOT an emulator product: no ROM loading, no sound,
// no saves, no plain-key input (mods only get prefix
// hotkeys + clicks today).
//
// Slow-motion, honestly: a JS core in the QuickJS
// interpreter runs a GB frame in tens of ms, so the game
// advances slower than realtime (the header shows the
// measured ms/frame and effective game fps). Each 50 ms
// tick runs as many frames as fit a small work budget
// (at least one, at most three = realtime), skipping
// scanline drawing for all but the last frame of the tick.
// Boot fast-forwards the same way across ticks until the
// title screen, instead of blocking mod load.
//
// Core: roblouie/gameboy-emulator subset, ISC, vendored in
// vendor/ (UPSTREAM.md + patches/, incl. 0004 QuickJS
// performance). Game: Tobu Tobu Girl by Tangram Games,
// MIT code / CC BY 4.0 assets, official ROM
// base64-embedded in rom.js (mods cannot read binary files).
// No commercial ROM, no boot ROM.
//
// Run: cargo run -p herdr-rtui -- --mod mods/gameboy/mod.js
// Keys (prefix = ctrl+b default): prefix+arrows or
// prefix+w/a/s/d = d-pad, prefix+f = A, prefix+g = B,
// prefix+space = Start, prefix+e = Select. A click or
// hotkey is a short press (~9 GB frames); there is no
// key-hold delivery to mods yet, so play is tap-based and
// clunky. That is the honest demo limit; attract is the show.
import { v_flex, h_flex, text, paragraph, button, canvas } from "ratatui-shell";
import { action } from "herdr";
import { Buffer } from "buffer";
import { GPU } from "./vendor/core/gpu/gpu.js";
import { CPU } from "./vendor/core/cpu/cpu.js";
import { Memory } from "./vendor/core/memory/memory.js";
import { InterruptController } from "./vendor/core/cpu/interrupt-request-register.js";
import { TimerController } from "./vendor/core/cpu/timer-controller.js";
import { CartridgeLoader } from "./vendor/core/cartridge/cartridge-loader.js";
import { input } from "./vendor/core/input/input.js";
import { ROM_BASE64 } from "./rom.js";
import { LIBBET_ROM_BASE64 } from "./rom-libbet.js";

const W = 160, H = 144;
const CYCLES_PER_FRAME = 70224; // 154 lines x 456 dots
// Host budgets: load 1000 ms, tick 250 ms (wall). Stay well
// inside both even on a loaded machine: pre-run a slice at
// load, then adapt frames per tick to measured frame cost.
const LOAD_PRERUN_MS = 0; // phone/WASM hosts: parse+decode alone can eat the 1000ms load budget; ticks do all fast-forward
// Tick budget is 250 ms wall; a whole GB frame can exceed
// it on a loaded machine and the host interrupt freezes
// the mod. So ticks run an adaptive cycle slice (target
// ~60 ms of work), splitting frames across ticks when
// needed and running up to 3 frames/tick (= realtime)
// when the host is fast enough.
const TICK_WORK_MS = 60;
const MAX_CYCLES_PER_TICK = 3 * 70224;
const MIN_CYCLES_PER_TICK = 70224 / 8;
// Attract title settled by each game's titleFrame.
// DMG greens with widened separation (authentic palette
// shades 0/1 are too close to read as braille dots):
// canvas bg is the lightest shade; dots are drawn for
// shades 1..3, darkest last so it wins a shared braille
// cell's single fg.
const SHADE_FG = [null, "#6f8f1f", "#2f6b2f", "#0b2e13"];
const SCREEN_BG = "#cfe08a";
const XS = Array.from({ length: W }, (_, x) => (x + 0.5) / W);
const YS = Array.from({ length: H }, (_, y) => (y + 0.5) / H);

// Two embedded homebrew games: Tobu Tobu Girl (platformer,
// title eyeball) and Libbet (puzzle, big sprites, tap
// friendly). Native base64 decode: a JS loop over 350k
// chars would eat the load budget in the interpreter.
// Lazy decode: only the selected game pays decode cost at
// load (Libbet default); Tobu decodes on first switch.
const GAMES = [
  { id: "tobu", label: "Tobu", titleFrame: 420,
    size: 256 * 1024, b64: ROM_BASE64, bytes: null },
  { id: "libbet", label: "Libbet", titleFrame: 180,
    size: 32 * 1024, b64: LIBBET_ROM_BASE64, bytes: null },
];
function romBytes(g) {
  if (!g.bytes) {
    g.bytes = Buffer.from(g.b64, "base64");
    if (g.bytes.length !== g.size) {
      throw new Error("gameboy: ROM decode " + g.id +
        " " + g.bytes.length);
    }
  }
  return g.bytes;
}
let gameIndex = 1; // Libbet default: 32KB ROM-only boots far faster on slow/WASM hosts; Game button switches to Tobu

let gpu, cpu, drawScanline, frame, frameCycles, attract, msPerFrame, cyclesPerTick;
const releaseAt = {}; // input flag -> frame to release (user taps)

function clearInput() {
  input.isPressingUp = input.isPressingDown = false;
  input.isPressingLeft = input.isPressingRight = false;
  input.isPressingA = input.isPressingB = false;
  input.isPressingStart = input.isPressingSelect = false;
}

function reset() {
  const ic = new InterruptController();
  const tc = new TimerController(ic);
  gpu = new GPU(ic);
  drawScanline = gpu.drawScanline.bind(gpu);
  // Blank light screen until the LCD first draws (the
  // framebuffer starts zeroed = darkest shade).
  gpu.displayImageData.data.fill(255);
  gpu.drawImageData.data.fill(255);
  const bus = new Memory(gpu, ic, tc);
  const bytes = romBytes(GAMES[gameIndex]);
  bus.insertCartridge(CartridgeLoader.FromArrayBuffer(
    bytes.buffer.slice(bytes.byteOffset,
      bytes.byteOffset + bytes.byteLength)));
  cpu = new CPU(bus, ic, tc);
  cpu.initialize();
  bus.reset();
  clearInput();
  frame = 0;
  frameCycles = 0;
  attract = true;
  msPerFrame = 0;
  cyclesPerTick = MIN_CYCLES_PER_TICK; // grow adaptively; first tick must not trip interrupt on slow hosts
  for (const k of Object.keys(releaseAt)) delete releaseAt[k];
  // Pre-run a load-budget slice toward the title (scanline
  // drawing skipped; CPU/GPU timing and interrupts run for
  // real), then draw one frame so the first render already
  // shows the game booting. Ticks fast-forward the rest.
  gpu.drawScanline = () => {};
  const deadline = Date.now() + LOAD_PRERUN_MS;
  while (frame < GAMES[gameIndex].titleFrame && Date.now() < deadline) {
    runCycles(CYCLES_PER_FRAME / 64);
  }
  gpu.drawScanline = drawScanline;
  const t0 = Date.now();
  runCycles(CYCLES_PER_FRAME / 64);
  msPerFrame = (Date.now() - t0) * 64;
}

// Attract script, by absolute frame since reset. Deterministic:
// intro -> title (Start tap skips the fade) -> gameplay with
// d-pad/A taps. Periodic A taps also walk menus back into the
// game after a game over. Any user press ends attract.
function applyAttract(f) {
  clearInput();
  if (GAMES[gameIndex].id === "libbet") {
    // Title -> Start -> A into the puzzle, then slow
    // d-pad taps roll Libbet around the floor.
    if (f >= 120 && f < 135) { input.isPressingStart = true; return; }
    if (f >= 500 && f < 515) { input.isPressingStart = true; return; }
    const g = f - 800;
    if (g < 0) return;
    const phase = Math.floor(g / 90) % 4;
    if (g % 90 < 12) {
      input.isPressingRight = phase === 0;
      input.isPressingDown = phase === 1;
      input.isPressingLeft = phase === 2;
      input.isPressingUp = phase === 3;
    }
    return;
  }
  if (f >= 330 && f < 345) { input.isPressingStart = true; return; }
  if (f >= 520 && f < 535) { input.isPressingStart = true; return; }
  const g = f - 560; // gameplay phase
  if (g < 0) return;
  input.isPressingRight = (g % 480) < 300;
  input.isPressingLeft = (g % 480) >= 380 && (g % 480) < 440;
  input.isPressingUp = (g % 90) < 18;
  input.isPressingA = (g % 240) >= 200 && (g % 240) < 215;
}

function applyInput() {
  if (attract) applyAttract(frame);
  else {
    for (const [flag, at] of Object.entries(releaseAt)) {
      if (frame >= at) { input[flag] = false; delete releaseAt[flag]; }
    }
  }
}

// Advance up to `budget` GB cycles, crossing frame
// boundaries (input is applied per frame, as before).
function runCycles(budget) {
  let ran = 0;
  while (ran < budget) {
    if (frameCycles === 0) applyInput();
    const cycles = cpu.tick();
    gpu.tick(cycles);
    ran += cycles;
    frameCycles += cycles;
    if (frameCycles >= CYCLES_PER_FRAME) {
      frameCycles -= CYCLES_PER_FRAME;
      frame++;
    }
  }
  return ran;
}

function press(flag) {
  if (attract) { attract = false; clearInput(); }
  input[flag] = true;
  releaseAt[flag] = frame + 9; // short tap, ~9 GB frames
}

const BUTTONS = [
  ["gb_left", "isPressingLeft"], ["gb_up", "isPressingUp"],
  ["gb_down", "isPressingDown"], ["gb_right", "isPressingRight"],
  ["gb_b", "isPressingB"], ["gb_a", "isPressingA"],
  ["gb_select", "isPressingSelect"], ["gb_start", "isPressingStart"],
];
for (const [name, flag] of BUTTONS) action(name, () => press(flag));
action("gb_attract", () => {
  attract = !attract;
  if (attract) clearInput();
});
action("gb_reset", () => reset());
action("gb_game", () => {
  gameIndex = (gameIndex + 1) % GAMES.length;
  shapesCache = null;
  reset();
});

export const hotkeys = {
  "prefix+left": "gb_left", "prefix+up": "gb_up",
  "prefix+down": "gb_down", "prefix+right": "gb_right",
  "prefix+a": "gb_left", "prefix+w": "gb_up",
  "prefix+s": "gb_down", "prefix+d": "gb_right",
  "prefix+f": "gb_a", "prefix+g": "gb_b",
  "prefix+space": "gb_start", "prefix+e": "gb_select",
};

reset();

setInterval(() => {
  const t0 = Date.now();
  const ran = runCycles(cyclesPerTick);
  const elapsed = Math.max(1, Date.now() - t0);
  const ms = elapsed * CYCLES_PER_FRAME / ran;
  msPerFrame = msPerFrame ? msPerFrame * 0.8 + ms * 0.2 : ms;
  // Adapt the slice toward TICK_WORK_MS of work per tick.
  const scaled = cyclesPerTick * TICK_WORK_MS / elapsed;
  cyclesPerTick = Math.max(MIN_CYCLES_PER_TICK,
    Math.min(MAX_CYCLES_PER_TICK, scaled));
}, 50);

let shapesCache = null, shapesFrame = -1;
function screenShapes() {
  if (shapesCache && shapesFrame === frame) return shapesCache;
  const data = gpu.displayImageData.data;
  const byShade = [[], [], []];
  // Aggregate 2x2 pixels to the darkest shade: a quarter of
  // the points for the host to convert every render, still
  // finer than the braille dot grid at gallery size.
  for (let y = 0; y < H; y += 2) {
    for (let x = 0; x < W; x += 2) {
      const i = (y * W + x) * 4;
      const r = Math.min(data[i], data[i + 4],
        data[i + W * 4], data[i + W * 4 + 4]);
      const shade = r > 200 ? 0 : r > 128 ? 1 : r > 32 ? 2 : 3;
      if (shade > 0) byShade[shade - 1].push([XS[x], YS[y]]);
    }
  }
  const shapes = [];
  for (let shade = 1; shade <= 3; shade++) {
    const pts = byShade[shade - 1];
    // Host caps a points shape at 4096; split, never drop.
    for (let i = 0; i < pts.length; i += 4000) {
      shapes.push({ type: "points", fg: SHADE_FG[shade], points: pts.slice(i, i + 4000) });
    }
  }
  shapesCache = shapes;
  shapesFrame = frame;
  return shapes;
}

export default function render() {
  const mode = attract ? "attract" : "playing";
  const gameFps = Math.round(cyclesPerTick / CYCLES_PER_FRAME * 20);
  const speed = frame < GAMES[gameIndex].titleFrame ? "booting" : gameFps >= 60 ? "realtime" : `slow-mo ~${gameFps}/60`;
  const btn = (label, action) =>
    button(label, action, { weight: label.length + 4 });
  return v_flex([
    text(`gameboy demo · ${GAMES[gameIndex].label} · ${mode} · ${speed} · ${msPerFrame.toFixed(0)}ms`,
      { bold: true, fg: "#cfe08a" }),
    canvas(screenShapes(), { height: 16, bg: SCREEN_BG, title: " gameboy " }),
    h_flex([
      btn("◀", "gb_left"), btn("▲", "gb_up"),
      btn("▼", "gb_down"), btn("▶", "gb_right"),
      btn("B", "gb_b"), btn("A", "gb_a"),
    ], { gap: 0 }),
    h_flex([
      btn("Select", "gb_select"), btn("Start", "gb_start"),
      btn(attract ? "Attract:on" : "Attract:off", "gb_attract"),
    ], { gap: 0 }),
    h_flex([
      btn("Reset", "gb_reset"), btn("Close", "close"),
      btn("Game:" + GAMES[gameIndex].label, "gb_game"),
    ], { gap: 0 }),
  ], { gap: 0 });
}
