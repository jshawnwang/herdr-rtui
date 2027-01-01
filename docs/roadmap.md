# Roadmap

**English** | [繁體中文](roadmap.zh-TW.md)

GUI is nice. But we're CLI people. Terminal-first, mod-powered —
and now the desktop comes to the terminal, not the other way round.

Honest labels: **shipped** means merged and in the tree;
**roadmap** means planned, not shipped; **UNVERIFIED** means no
real run has proved it yet.

## 0.3.0 — DeskDive base (in development, not yet released)

Latest release is v0.2.15. No 0.3.0 tag/npm yet.

Shipped in the tree (refs #811):

- DeskDive v0.5.2 vendored as a crate under
  `crates/vendor/deskdive/` — pin/sync log, numbered local
  patches, licenses kept. No fork to babysit.
- Ratatui 0.30 + crossterm 0.29; the current TUI is unchanged
  and stays a static musl binary with no GUI stack.
- Headless daemon imports the vendored crate behind the
  `desktop` Cargo feature: `--headless --desktop` shows the rtui
  phase (COMMAND/HANDOVER/BLOCKED, from daemon state) on a
  desktop HUD. Observe/phase only, no actuation.
- AlmaLinux 8 daemon build proof in CI (glibc ≤ 2.28); the musl
  thin build names the desktop feature unavailable.
- TUI real-run evidence on the merged base: real hc panes,
  COMMAND pill, TYPE typing not stolen, stack panes.

UNVERIFIED: real desktop run, Wayland/COSMIC portal, IME,
Windows/macOS/Android desktop faces, HUD label placement on a
real display, daemon tarball packaging.

## Next (roadmap, not shipped)

1. **QuickJS into the daemon core.** Mods run daemon-side;
   faces (TUI, web, desktop) render declarative panels. No JS
   in faces.
2. **Thin TUI face.** The TUI becomes one face of the daemon,
   beside web and desktop — same panes, same mods, every
   surface, degraded honestly named.
3. **Pi built-in.** Agent runtime inside the daemon QuickJS,
   tools injected host-side; keys never leave the host.
4. **Desktop eyes/hands slices.** Observe first, annotate,
   then actuation with explicit consent — each slice earned by
   a real run, never demo dressed as real.

## Principles that do not move

- Keyboard-first, mouse-friendly, typing never stolen.
- Space is expensive: every cell earns its place.
- Phase/mode truth is explicit, never guessed.
- Compatibility at the boundary (config, mod API, hc);
  our own product model inside.
- Quality outranks speed: real-run evidence before
  ready-to-review, UNVERIFIED stated plainly.
