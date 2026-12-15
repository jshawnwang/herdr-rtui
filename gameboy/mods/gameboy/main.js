// gameboy — killer demo mod (#292), just for fun.
//
// A real Game Boy game running in a mod pane in BOTH
// herdr-app and herdr-rtui: vendored JS emulator core,
// upstream-shaped shell (gpui-kit View + PathBuilder
// paint_path shade-run rects + gpui-base Button joypad +
// cx.timer.every), attract mode until you touch it.
// Libbet (32KB puzzle) is the default for fast boot;
// Game button switches to Tobu Tobu Girl (platformer).
//
// Install herdr-app: copy this directory to
//   ~/.config/herdr-app/mods/gameboy/, rename mod.js to
//   main.js, keep mod.json + vendor/ + rom*.js.
// herdr-rtui: bundled; Ctrl+B m picker or
//   herdr-rtui --mod mods/gameboy/mod.js
// (rtui renders paint_path as braille letterbox.)
//
// Slow-motion, honestly: JS core frame takes tens of ms,
// header shows measured ms/frame + effective game fps.
// Not an emulator product: no ROM loading, sound, saves,
// plain-key input. Tap = short press (~9 GB frames).
//
// Core: roblouie/gameboy-emulator subset, ISC, vendor/
// (UPSTREAM.md + patches/). Games: Libbet zlib, Tobu
// MIT/CC BY, official ROMs base64-embedded (mods cannot
// read binary files). No commercial ROM, no boot ROM.
import { View, div, PathBuilder, Background } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { theme } from "herdr";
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
const TICK_WORK_MS = 120;
const MAX_CYCLES_PER_TICK = 3 * 70224;
const MIN_CYCLES_PER_TICK = 70224 / 8;
// Attract title settled by each game's titleFrame.
// DMG greens with widened separation (authentic palette
// shades 0/1 are too close to read as braille dots):
// canvas bg is the lightest shade; dots are drawn for
// shades 1..3, darkest last so it wins a shared braille
// cell's single fg.
const SHADE_FG = [null, "#6e9254", "#a3c585", "#e0f8d0"];
const SCREEN_BG = "#355426";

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

function tick() {
  const t0 = Date.now();
  const ran = runCycles(cyclesPerTick);
  const elapsed = Math.max(1, Date.now() - t0);
  const ms = elapsed * CYCLES_PER_FRAME / ran;
  msPerFrame = msPerFrame ? msPerFrame * 0.8 + ms * 0.2 : ms;
  const scaled = cyclesPerTick * TICK_WORK_MS / elapsed;
  cyclesPerTick = Math.max(MIN_CYCLES_PER_TICK,
    Math.min(MAX_CYCLES_PER_TICK, scaled));
}

// Shade-run rects, percent coords (one shared viewport in
// both apps). 2x2 aggregate to darkest shade, horizontal
// runs merged, cached per frame. 4x4 aggregate: dock
// is ~32 cells wide, finer rects only cost host raster.
let pathCache = null, pathFrame = -1, timerOn = false;
function screenPaths(upstream) {
  if (pathCache && pathFrame === frame) return pathCache;
  const data = gpu.displayImageData.data;
  const builders = [null, PathBuilder.fill(), PathBuilder.fill(), PathBuilder.fill()];
  let rects = 0;
  for (let y = 0; y < H; y += 4) {
    let runShade = 0, runX = 0;
    for (let x = 0; x <= W; x += 4) {
      let shade = 0;
      if (x < W) {
        const i = (y * W + x) * 4;
        const r = Math.min(data[i], data[i + 4],
          data[i + W * 4], data[i + W * 4 + 4]);
        shade = r > 200 ? 0 : r > 128 ? 1 : r > 32 ? 2 : 3;
      }
      if (shade !== runShade) {
        if (runShade > 0) {
          // Upstream paints pixel coords; rtui braille
          // viewport is percent. Same rects, two units.
          const x0 = upstream ? runX * 2 : `${runX * 100 / W}%`;
          const x1 = upstream ? x * 2 : `${x * 100 / W}%`;
          const y0 = upstream ? y * 2 : `${y * 100 / H}%`;
          const y1 = upstream ? (y + 4) * 2 : `${(y + 4) * 100 / H}%`;
          builders[runShade].move_to(x0, y0).line_to(x1, y0)
            .line_to(x1, y1).line_to(x0, y1).close();
          rects++;
        }
        runShade = shade; runX = x;
      }
    }
  }
  pathCache = { paths: builders.map((b) => b && b.build()), rects };
  pathFrame = frame;
  return pathCache;
}

export default class Gameboy extends View {
  init(props, cx) {
    if (!cpu) reset(); // rtui compat may re-init on reload
    if (timerOn) return; // one timer; reloads strand extras
    timerOn = true;
    let n = 0;
    // Notify every 4th tick: paint_path raster is the
    // expensive part in rtui braille route.
    cx.timer.every(50, (cx) => { tick(); if (++n % 4 === 0) cx.notify(); });
  }

  render(cx) {
    // Match herdr-app default mods (agents/changes/
    // workspace-status): theme tokens, semibold header +
    // bordered chip, 11-13px text, px14 header, div chips
    // (rounded, raised, hover) instead of Button.
    const t = theme();
    const mode = attract ? "attract" : "playing";
    const gameFps = Math.round(cyclesPerTick / CYCLES_PER_FRAME * 20);
    const speed = frame < GAMES[gameIndex].titleFrame ? "booting"
      : gameFps >= 60 ? "realtime" : `slow-mo ~${gameFps}/60`;
    const chip = (id, label, fn) => div().id(id)
      .px(8).py(4).rounded(7).bg(t.raised)
      .hover((s) => s.bg(t.hover)).cursor_pointer()
      .text_size(12.5).text_color(t.foreground)
      .on_click((_e, cx) => { fn(); cx.notify(); })
      .child(label);
    const pressChip = (id, label, flag) =>
      chip(id, label, () => press(flag));
    // rtui compat marks itself; upstream has no marker.
    const upstream = typeof globalThis.__rtui_paint_path !== "function";
    const { paths } = screenPaths(upstream);
    const paint = cx.paint_path ? cx.paint_path.bind(cx) : window.paint_path;
    let el = v_flex().size_full().min_h(0).overflow_hidden()
      .bg(t.background).text_color(t.foreground).text_size(13)
      .child(h_flex().h(42).flex_none().px(14).gap(8).items_center()
        .border_b(1).border_color(t.border)
        .child(div().font_semibold().child("Gameboy"))
        .child(div().px(5).py(1).rounded(4).border_1()
          .border_color(t.border).text_size(10).text_color(t.muted)
          .child(GAMES[gameIndex].label))
        .child(div().text_size(11).text_color(t.dim)
          .child(`${mode} · ${speed}`)));
    // Sized screen container: paint_path children collapse
    // to height 0 in upstream v_flex (GUI shot #326);
    // absolute+size_full inside relative h(288) (sheet-tabs
    // pattern). Bg rect upstream-only: rtui braille route
    // would fill every dot (solid block).
    let screen = div().relative().h(288).flex_none().bg(SCREEN_BG)
      .mx(14).mt(8).rounded(8);
    const layer = (path, color) => upstream
      ? paint(path, Background.solid(color)).absolute().top(0).left(0).size_full()
      : paint(path, Background.solid(color));
    if (upstream) {
      screen = screen.child(layer(
        PathBuilder.fill().move_to(0,0).line_to(320,0).line_to(320,288).line_to(0,288).close().build(),
        SCREEN_BG));
    }
    for (let shade = 1; shade <= 3; shade++) {
      screen = screen.child(layer(paths[shade], SHADE_FG[shade]));
    }
    el = el.child(screen);
    return el
      .child(v_flex().px(14).py(8).gap(6)
        .child(h_flex().gap(6)
          .child(pressChip("gb-left", "◀", "isPressingLeft"))
          .child(pressChip("gb-up", "▲", "isPressingUp"))
          .child(pressChip("gb-down", "▼", "isPressingDown"))
          .child(pressChip("gb-right", "▶", "isPressingRight")))
        .child(h_flex().gap(6)
          .child(pressChip("gb-b", "B", "isPressingB"))
          .child(pressChip("gb-a", "A", "isPressingA")))
        .child(h_flex().gap(6)
          .child(pressChip("gb-select", "Sel", "isPressingSelect"))
          .child(pressChip("gb-start", "Start", "isPressingStart"))
          .child(chip("gb-attract", attract ? "Att✓" : "Att✗",
            () => { attract = !attract; if (attract) clearInput(); })))
        .child(h_flex().gap(6)
          .child(chip("gb-reset", "Reset", () => reset()))
          .child(div().id("gb-close").px(8).py(4).rounded(7)
            .bg(t.raised).hover((s) => s.bg(t.hover))
            .cursor_pointer().text_size(12.5)
            .on_click((_e, cx) => { if (cx.close) cx.close(); })
            .child("Close")))
        .child(h_flex().gap(6)
          .child(chip("gb-game", "Game:" + GAMES[gameIndex].label, () => {
            gameIndex = (gameIndex + 1) % GAMES.length;
            pathCache = null;
            reset();
          })))
        .child(div().text_size(11).text_color(t.dim)
          .child(`gameboy demo · ${msPerFrame.toFixed(0)}ms/frame · tap = short press`)));
  }
}
