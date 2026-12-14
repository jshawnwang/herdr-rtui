# Example mods

Small, runnable mods showing one idea each, plus six layout
presets (`layout-*`, paired with `layouts/<name>.json`). Run any of them with:

```sh
cargo run -p herdr-rtui -- --mod mods/<name>/mod.js
# add --demo to force demo data, --check to validate without a TTY
```

Edit a mod file while herdr-rtui runs and it hot-reloads.

| Mod | Shows | Run |
| --- | --- | --- |
| [herdr](herdr/mod.js) | Dashboard mod: live hc status, agent counts/table, key hints — not shown by default (#195); docks right at 52 cols when opened | picker `prefix+m` / `--mod herdr` |
| [example](example/mod.js) | The tour: imports, `terminals()`, clickable buttons, list — type in the host terminal pane below | `--mod mods/example/mod.js` |
| [braille-clock](braille-clock/mod.js) | Analog clock in a floating window overlay (#192): braille face + digital time, render function, `setInterval`; drag title bar, × closes, kept across restarts; renamed from `example-clock`, old name still works as an alias | `--mod mods/braille-clock/mod.js` |
| [example-canvas](example-canvas/mod.js) | Canvas shapes: `canvas()` line/circle/rect/points in braille, per-shape color (rtui extension, not GPUI API) — the beautiful path: declarative, finer control in cells | `--mod mods/example-canvas/mod.js` |
| [example-paint](example-paint/mod.js) | GPUI painting: `PathBuilder` fill/stroke + `window.paint_path` auto-routed to braille — the convenient path: upstream-shaped, herdr-app mods port unchanged | `--mod mods/example-paint/mod.js` |
| [herdr-cm](herdr-cm/mod.js) | Codemode-style orchestration mod (first slice): job panel, plain live/demo + config status, example script via restricted `tools` object; installs in herdr-app (rename `mod.js` to `main.js`); spawn/wait/llm need host binding slice, see `docs/herdr-cm.md` | `--mod mods/herdr-cm/mod.js` |
| [paint-clock](paint-clock/mod.js) | Analog clock written the herdr-app way (`PathBuilder` + `window.paint_path`, per-hand colors + digital time): installs in both herdr-app (copy to `~/.config/herdr-app/mods/paint-clock/`, rename `mod.js` to `main.js`) and herdr-rtui (braille letterbox approximation) — the second clock version next to `braille-clock`'s text-braille overlay | `--mod mods/paint-clock/mod.js` |
| [example-agents](example-agents/mod.js) | Agents dashboard: `agents()`, status counts + theme colors, table | `--mod mods/example-agents/mod.js` |
| [example-monitor](example-monitor/mod.js) | Selected-terminal monitor: `pty_pane`, `selected()`/`focused()`, mod hotkeys | `--mod mods/example-monitor/mod.js` |
| [example-help](example-help/mod.js) | Keybinding help panel rendered from host `helpSections()` (configured prefix, no hard-coded keys) | `--mod mods/example-help/mod.js` |
| [example-theme](example-theme/mod.js) | `theme()` token palette in herdr-app compat fluent style | `--mod mods/example-theme/mod.js` |
| [example-layout](example-layout/mod.js) | Layout: flex weights, columns, titled panels, table + lists | `--mod mods/example-layout/mod.js` |
| [example-flowchart](example-flowchart/mod.js) | Flowchart in cells: decision diamond, needs-you loop, live `agents()` counts, clickable nodes + detail, release pipeline | `--mod mods/example-flowchart/mod.js` |
| [example-counter](example-counter/mod.js) | `View` class click counter: `.on_click`, `cx.notify()` | `--mod mods/example-counter/mod.js` |
| [example-async](example-async/mod.js) | Async basics: clock + counter, timers survive refresh | `--mod mods/example-async/mod.js` |
| [example-imports](example-imports/mod.js) | ES imports + relative `./helper.js`, hot reload of helpers | `--mod mods/example-imports/mod.js` |
| [example-compat](example-compat/mod.js) | herdr-app-style mod (View, fluent chains) running in cells | `--mod mods/example-compat/mod.js` |
| [example-stdlib](example-stdlib/mod.js) | Real LLRT standard modules: `crypto`/`buffer`/`zlib`/`path`/`url` (same as herdr-app, #165) | `--mod mods/example-stdlib/mod.js` |
| [example-json](example-json/mod.js) | JSON-tree mod, works without QuickJS (`--no-default-features`) | `--mod mods/example-json/mod.js` |
| [example-convert](example-convert/input.js) | Converter fixture: `convert-mod` report input | `cargo run -p convert-mod -- mods/example-convert/input.js` |
| [legacy-hotkeys](legacy-hotkeys/mod.js) | Legacy prefix (`ctrl+b`) hotkeys as a mod | `--mod mods/legacy-hotkeys/mod.js` |
| [layout-herdr](layout-herdr/mod.js) | Layout 1 **Herdr**: agents beside selected `pty_pane`, status line | `--mod mods/layout-herdr/mod.js` |
| [layout-terminals](layout-terminals/mod.js) | Layout 2 **Terminals**: terminal cards grid + selected pane | `--mod mods/layout-terminals/mod.js` |
| [layout-code](layout-code/mod.js) | Layout 3 **Code**: explorer (agents) / read-only output / terminal | `--mod mods/layout-code/mod.js` |
| [layout-board](layout-board/mod.js) | Layout 4 **Board**: kanban columns working/blocked/idle/done | `--mod mods/layout-board/mod.js` |
| [layout-pasture](layout-pasture/mod.js) | Layout 5 **Pasture**: agents as sheep, fence line + status counts | `--mod mods/layout-pasture/mod.js` |
| [layout-1998](layout-1998/mod.js) | Layout 6 **1998**: teal/gray window chrome, Start taskbar | `--mod mods/layout-1998/mod.js` |
| [files-diff](files-diff/mod.js) | File browser + git diff of the selected terminal's working directory: `workdir()`/`files()`/`readFile()`/`gitStatus()`/`gitDiff()`, click select, `prefix+d` preview/diff, `prefix+u` up | `--mod mods/files-diff/mod.js` |
| [changelog](changelog/mod.js) | In-app changelog viewer: `changelog()` entries, version buttons, `herdr.action` + mod hotkeys (`prefix+]`/`prefix+[`) | `--mod mods/changelog/mod.js` (plain text: `herdr-rtui --changelog`) |
| [report-issue](report-issue/mod.js) | Report an issue: [ Report issue ] button copies prefilled URL + opens browser, [ Copy diagnostics ], prefix+i | `--mod mods/report-issue/mod.js` (CLI: `herdr-rtui --report-issue`) |
| [layout-report-issue](layout-report-issue/mod.js) | Report-issue layout preset | `--mod mods/layout-report-issue/mod.js` (pairs with `layouts/report-issue.json`) |

Each `example-*` directory also has a `mod.json` manifest
(`place` / `size` / `focusable` / `title` / `overlay`, herdr-app
format) so the mod can be dropped into a config mods directory
as-is. A manifest `overlay:{kind:"dialog"|"popup"|"window",...}`
with `place:"none"` makes the mod open as an overlay from the
picker / explicit `--mod` instead of docking (#192).

Writing your own: start from `braille-clock` (async) or
`example-agents` (data), import builders from `"ratatui-shell"`
(or `"gpui-kit"` / `"gpui-base"` for herdr-app style) and data
from `"herdr"`. Unsupported herdr-app APIs throw a clear error;
`convert-mod` lists supported / converted / approximated /
not-supported with line numbers.

Layout presets: each `layout-<name>` mod pairs with
`layouts/<name>.json` in the repo root (herdr-app layout format:
root `theme`/`colors` cascade over settings, `root` tree + `mods`
reference the mod). The six presets are embedded in the binary:
`prefix+L` (`prefix+shift+l`) cycles them plus rtui-home
`layouts/*.json` at runtime (session-only; rtui-home shadows a
preset). To customize one, copy the JSON to `<home>/layouts/`
and edit it. To make one the startup default, set
`{"layout": "<name>", "mod": "layout-<name>"}` in `settings.json`.
Layout *structure* is not applied by rtui yet (one sidebar +
terminal + optional mod dock surface); the mod itself is the layout.
