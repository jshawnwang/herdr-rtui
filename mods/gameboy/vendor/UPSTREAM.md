# Vendored upstream: roblouie/gameboy-emulator core subset

Imported 2026-12-15 for the gameboy killer-demo mod (#292).

- Upstream: https://github.com/roblouie/gameboy-emulator,
  commit `3089bf8b5aee9a05f9ef1f364dc8581df310e74b`
  (HEAD at import), `emulator/package.json` name
  `gameboy-emulator`, version **1.1.2**, author Robert
  Louie, `"license": "ISC"`, zero runtime dependencies.
  Upstream ships no LICENSE file; the standard ISC text
  with the author's name is carried in `LICENSE` here so
  the notice travels with the subset.
- Kept subset: 34 files under `core/`, mirroring
  `emulator/src/` paths — `cartridge/` (ROM/MBC1/MBC3 +
  loader), `cpu/` (core, registers, timer, interrupts,
  all operation tables incl. CB), `gpu/` (scanline PPU),
  `helpers/` (binary helpers, byte register, framebuffer),
  `input/input.ts` (joypad register), `memory/memory.ts`.
  Pristine subset: 4,239 LOC / 122,335 B of TypeScript.
  Vendored JS: 3,855 LOC / 145,810 B including per-file
  provenance headers (type stripping shrinks code; the
  headers and preserved comments grow it back).
- Dropped: `apu/` whole tree (WebAudio worklet; the mod
  has no audio binding — patch 0001), `gameboy.ts`
  (requestAnimationFrame loop + controller/keyboard
  managers; the mod drives `cpu.tick()`/`gpu.tick()`
  itself from its 50 ms timer), `example.ts`,
  `input/{keyboard,controller}-manager.ts` (DOM/gamepad),
  `input/controller-data-register.ts` +
  `memory/memory-register.ts` (only used by dropped
  code), `helpers/cpu-debug-helpers.ts`,
  `cpu/internal-registers/cpu-flag-register-pair.ts` and
  `cpu/operations/operation.model.ts` (type-only, no
  runtime code), `*.spec.ts`, and the `ui/` +
  `simple-example/` trees.
- Form: plain JS, because the mod loader loads `.js`
  relative imports and there is no build step in the mod
  package. Each file was transpiled from the patched
  TypeScript with TypeScript 5.9.3 `transpileModule`
  (`module: ESNext`, `target: ES2020`, comments kept;
  type-only imports elided by the transpiler), then
  `@/…` and extensionless imports were rewritten to
  relative `./….js` paths, imports left unused after
  type stripping were dropped, and a provenance header
  was prepended. No other code changes.
- Patches (`patches/`, numbered, each with why; all
  local-only, applied to the TypeScript before
  transpiling):
  - `0001-memory-no-apu.patch` — drop the APU from
    `memory.ts`; sound registers + wave RAM become
    shadow bytes. No sound is produced.
  - `0002-framebuffer-no-imagedata.patch` — framebuffer
    class without DOM `ImageData`, same shape.
  - `0003-cartridge-no-dom.patch` — `alert()` becomes a
    thrown error; title decodes without `TextDecoder`.
  - `0004-quickjs-performance.patch` — interpreter
    overhead removal only (batched timer, cached IE,
    inlined range/pixel/register access, cached ROM
    size): ~130 → ~50 ms/GB frame in QuickJS, still
    slow-motion, labelled as such in the mod. Attract
    histograms identical before/after; batched timer
    verified against the per-cycle reference.
- Known upstream quirks kept as-is (demo, not accuracy):
  joypad select semantics, `ramSize` table
  (`0x8000` for code 2), scanline PPU with no per-dot
  timing, DMG only, MBC1/MBC3 only. Tobu Tobu Girl
  (MBC1+RAM+BATTERY) boots, plays, and attract-runs on
  this core; that is the claim, no more.
- Sync: clone upstream at the new pin, re-copy the 34
  paths above from `emulator/src/`, re-apply patches
  0001–0004 (anchors are exact strings; a failed anchor
  means upstream moved — re-read, don't force), transpile
  + rewrite imports as above, then run the mod
  `--check`/`--snapshot`, self-review, and a real run
  before claiming the bump. Update the pin, counts, and
  this file in the same PR. Patch discipline: minimal,
  numbered, local-only with reason, or upstreamable
  (file a PR upstream instead of carrying it).

## Bundled game (not vendored code)

`../rom.js` embeds the unmodified official Tobu Tobu Girl
ROM (Tangram Games, https://tangramgames.itch.io/tobutobugirl;
source https://github.com/SimonLarsen/tobutobugirl):
262,144 B, MBC1+RAM+BATTERY, title `TOBU`, sha256
`5d3871cae77db2287807e8914fd21f76203e73aa3fec20955489d45cb4571d8f`.
Source code MIT (Copyright (c) 2017 Tangram Games;
`../LICENSE-tobu.txt`); assets (images, text, sound,
music) Creative Commons Attribution 4.0 International
(https://creativecommons.org/licenses/by/4.0/) —
attribution: Tobu Tobu Girl © Tangram Games, embedded
unmodified, no endorsement implied. Embedded base64
because mods cannot read binary files. No commercial
ROM, no boot ROM.
