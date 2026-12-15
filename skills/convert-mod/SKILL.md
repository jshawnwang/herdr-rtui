---
name: convert-mod
description: Convert a herdr-app (GPUI) mod to herdr-rtui (Ratatui cells) with convert-mod, verify by snapshot, and report supported/converted/approximated/not-supported counts. Use when asked to port, convert, audit, or test a herdr mod in rtui.
---

# convert-mod skill

Full recipe: `docs/convert-recipe.md`. Evidence:
`docs/compat-test-report.md` (160 mods, 2026-12-12).

## Procedure

1. Clone the public mod repo to `/tmp` only — never vendor
   upstream/gallery code into this repo. Record repo + commit.
2. Baseline first (compat runtime loads most mods unchanged):
   `herdr-rtui --snapshot --demo --no-config --mod <dir>/main.js`
   A load failure here (missing export / unknown module) is a
   compat gap conversion cannot fix — report it exactly.
3. Convert **every** `.js` in the mod dir, not just `main.js`:
   `convert-mod <file> --json --report <file>.report.json -o <file>.converted.js`
   Exit `2` = unsupported findings (normal), `0` = clean,
   `1` = error (stop).
4. Verify converted snapshots at least as well as the original:
   `herdr-rtui --snapshot --demo --no-config --mod <main.js.converted.js>`
   Converted-fails-but-original-loads = converter bug: minimize,
   add a unit test in `crates/convert-mod`, fix, re-run.
5. Triage `TODO(convert-mod)` markers: visual-only
   (`.rounded/.hover/.cursor_pointer/.tooltip/.opacity`,
   absolute positioning) stays removed; host actions
   (`run/nextCommand/watchFolder`; `openOverlay`
   works since #192, gesture-bound, no `spec.layout`;
   `exec` works since #353 Approximated — argv/real env,
   caps, `options.on` + demo reject; `notify`/`hc`
   Approximated)
   have no rtui equivalent — keep the TODO and report the
   behavior loss, never fake it; key/focus handlers become
   hotkeys or button `on_click` where possible.
6. Install only on request:
   `~/.config/herdr-rtui/mods/<name>/main.js`, then
   `herdr-rtui --snapshot --demo --mod <name>`.

## Report (always)

Counts are distinct API items per file, not call sites.

```
Mod: <repo>@<commit> <path>
supported S / converted C / approximated A / not supported U
Original snapshot: PASS|FAIL <error>
Converted snapshot: PASS|FAIL <error>
Top unsupported + behavior lost: …
```

Nothing silently dropped: unsupported items stay listed with
line numbers in the report JSON and as TODOs in the output.
