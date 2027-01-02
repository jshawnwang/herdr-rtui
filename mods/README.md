# Example mods

Small, runnable mods showing one idea each, plus six layout
presets (`layout-*`, paired with `layouts/<name>.json`).
42 mods in all (41 runnable + the `example-convert` fixture).

The **herdr-app** column says whether the mod, as written,
also installs in herdr-app (copy the directory to
`~/.config/herdr-app/mods/<name>/`, rename `mod.js` to
`main.js`, keep `mod.json`):

- **yes\*** — written the herdr-app way (`gpui-kit` /
  `gpui-base` + compat `herdr` bindings only), so it is
  code-compatible with herdr-app. `\*` = not run in a
  herdr-app GUI by us; treat the GUI side as unverified
  until you run it there. In rtui these render in cells
  with honest approximations (hover/rounded no-op,
  `paint_path` braille letterbox; `exec()` runs in the live
  TUI and rejects in demo, `notify()` is status + bell).
- **partial** — gpui UI + herdr-app APIs, but something in
  the package is unverified or rtui-side, so herdr-app
  install is not claimed as-is. Today only `herdr-cm`:
  named `live()`/`source()` imports are rtui host bindings
  (calls are guarded, but a missing named export can fail
  module linking in herdr-app), relative `./lib/` imports
  are unverified there, `notify`/config file-read are
  feature-detected, and `spawn`/`wait`/`llm` need typed
  host bindings herdr-app does not provide yet (clear
  errors there, never faked).
- **no (rtui-only)** — imports `ratatui-shell` and/or rtui
  host bindings (`live()`/`source()`, `pty_pane`, `canvas()`,
  `files()`/`gitDiff()`, `changelog()`, `helpSections()`,
  `reportIssue()`, …) that herdr-app does not provide, so
  it will not load in herdr-app as-is. `convert-mod` can
  audit a herdr-app mod for rtui; going the other way is a
  rewrite of the UI layer (the data ideas usually carry).

Run any of them with:

```sh
cargo run -p herdr-rtui -- --mod mods/<name>/mod.js
# add --demo to force demo data, --check to validate without a TTY
```

Edit a mod file while herdr-rtui runs and it hot-reloads.

| Mod | Shows | herdr-app | Run |
| --- | --- | --- | --- |
| [herdr](herdr/mod.js) | Dashboard mod: live hc status, agent counts/table, key hints — not shown by default (#195); docks right at 52 cols when opened | no (rtui-only) | picker `prefix+m` / `--mod herdr` |
| [example](example/mod.js) | The tour: imports, `terminals()`, clickable buttons, list — type in the host terminal pane below | no (rtui-only) | `--mod mods/example/mod.js` |
| [braille-clock](braille-clock/mod.js) | Analog clock in a floating window overlay (#192): braille face + digital time, render function, `setInterval`; drag title bar, × closes, kept across restarts; renamed from `example-clock`, old name still works as an alias | no (rtui-only) | `--mod mods/braille-clock/mod.js` |
| [paint-clock](paint-clock/mod.js) | Analog clock written the herdr-app way (`PathBuilder` + `window.paint_path`, per-hand colors + digital time): herdr-rtui auto backend — kitty true pixels in kitty terminals, braille letterbox fallback otherwise (`"paint_graphics": "auto"\|"kitty"\|"braille"`, refs #513) — the second clock version next to `braille-clock`'s text-braille overlay. herdr-app install not verified (`setInterval`/`add_circle`/percent-paint gaps, see mod header) | no (rtui-only) | `--mod mods/paint-clock/mod.js` |
| [gameboy](gameboy/mod.js) | Killer demo, just for fun: real Game Boy games (Libbet zlib by default + Tobu Tobu Girl MIT/CC BY, ROMs embedded, Game button switches) in both herdr-app (copy to `~/.config/herdr-app/mods/gameboy/`, rename `mod.js` to `main.js`; `herdr-app check` 0.1.21 passed, GUI unverified) and herdr-rtui (canvas kitty/braille auto) — upstream-shaped shell (`cx.timer.every` + `paint_path` shade-run rects + div-chip joypad, [recipe](../docs/herdr-app-mod-recipe.md)), vendored JS core (roblouie, ISC), slow-motion attract (header ms/frame; not realtime), tap = short press. Not an emulator product: no ROM loading, sound, or saves | yes\* | `--mod mods/gameboy/mod.js` |
| [example-canvas](example-canvas/mod.js) | Canvas shapes: `canvas()` line/circle/rect/points, per-shape color (rtui extension, not GPUI API) — kitty pixels in kitty terminals, braille fallback; the beautiful path: declarative, finer control in cells | no (rtui-only) | `--mod mods/example-canvas/mod.js` |
| [example-paint](example-paint/mod.js) | GPUI painting: `PathBuilder` fill/stroke + `window.paint_path` auto-routed to canvas — kitty pixels in kitty terminals, braille fallback; the convenient path: upstream-shaped, herdr-app mods port unchanged | yes\* | `--mod mods/example-paint/mod.js` |
| [herdr-cm](herdr-cm/mod.js) | Codemode-style orchestration mod: job panel, plain live/demo + config status, example script via restricted `tools` object on the vendored pi-codemode runner; same package intended for herdr-app (rename `mod.js` to `main.js`), spawn/wait/inspect via typed `hc` binding and `tools.llm.*` via typed `herdr.llmComplete` when live/configured, see `docs/herdr-cm.md` | partial | `--mod mods/herdr-cm/mod.js` |
| [example-agents](example-agents/mod.js) | Agents dashboard: `agents()`, status counts + theme colors, table | no (rtui-only) | `--mod mods/example-agents/mod.js` |
| [example-monitor](example-monitor/mod.js) | Selected-terminal monitor: `pty_pane`, `selected()`/`focused()`, mod hotkeys | no (rtui-only) | `--mod mods/example-monitor/mod.js` |
| [example-help](example-help/mod.js) | Keybinding help panel rendered from host `helpSections()` (configured prefix, no hard-coded keys) | no (rtui-only) | `--mod mods/example-help/mod.js` |
| [example-theme](example-theme/mod.js) | `theme()` token palette in herdr-app compat fluent style | yes\* | `--mod mods/example-theme/mod.js` |
| [example-layout](example-layout/mod.js) | Layout: flex weights, columns, titled panels, table + lists | no (rtui-only) | `--mod mods/example-layout/mod.js` |
| [example-flowchart](example-flowchart/mod.js) | Flowchart in cells: decision diamond, needs-you loop, live `agents()` counts, clickable nodes + detail, release pipeline | no (rtui-only) | `--mod mods/example-flowchart/mod.js` |
| [example-counter](example-counter/mod.js) | `View` class click counter: `.on_click`, `cx.notify()` | yes\* | `--mod mods/example-counter/mod.js` |
| [example-button](example-button/mod.js) | The smallest clickable mod: one `Button`, `.on_click`, `cx.notify()` (click-only; for typing see `example-input`) | yes\* | `--mod mods/example-button/mod.js` |
| [example-input](example-input/mod.js) | Real text fields: `InputState`/`Input` single-line + `TextareaState`/`Textarea` multiline (Enter = newline, Ctrl+Enter submits), click-to-focus (opening never steals pane typing), Tab/Shift+Tab cycle, Esc back to pane, `change` per edit — upstream herdr-app shape only (`(payload, cx)` handlers, `state.value()`; no rtui `autofocus`/`payload.value` extensions used) | yes\* | `--mod mods/example-input/mod.js` |
| [example-toggle](example-toggle/mod.js) | On/off switch from a `Button`: boolean state, label + color follow it | yes\* | `--mod mods/example-toggle/mod.js` |
| [example-badge](example-badge/mod.js) | Status-bar badge: `setBadge(text)` cycles ○ -> ● -> ! -> cleared via click or `prefix+.` hotkey; clicking the badge focuses the mod, hover names mod + badge + hotkey (refs #355) | no (rtui-only) | `--mod mods/example-badge/mod.js` |
| [example-panel](example-panel/mod.js) | Declarative panel: one render tree as TUI cells + VS Code webview rows/buttons/inputs/images/groups via headless panel host; counter + name input + live badge (refs #673) | no (rtui-only) | `--mod mods/example-panel/mod.js` |
| [example-plan](example-plan/mod.js) | Plan page publisher: `webPublish` fixture items to the web `/plan` columns (Needs you/Doing/Next), refresh declared action round-trips via `webWaitAction`/`webAckAction`, needs-you badge (refs #794) | no (rtui-only) | `--mod mods/example-plan/mod.js` |
| [gitea](gitea/mod.js) | Gitea board: GitHub + self-hosted Gitea open issues/PRs read-only via `httpGet` GET-only (token by env-var name), label-mapped Plan columns, per-provider errors named, needs-you badge (refs #795) | no (rtui-only) | `--mod mods/gitea/mod.js` |
| [example-progress](example-progress/mod.js) | Timer-driven progress bar: `setInterval` + `cx.notify()`, Pause/Reset buttons | yes\* | `--mod mods/example-progress/mod.js` |
| [example-async](example-async/mod.js) | Async basics: clock + counter, timers survive refresh | no (rtui-only) | `--mod mods/example-async/mod.js` |
| [example-child](example-child/mod.js) | Child session: `herdr.child()` long-lived argv-only child, LF-framed stdin/stdout (cat echo), Ping writes one JSON line (refs #812) | no (rtui-only) | `--mod mods/example-child/mod.js` |
| [example-imports](example-imports/mod.js) | ES imports + relative `./helper.js`, hot reload of helpers | no (rtui-only) | `--mod mods/example-imports/mod.js` |
| [example-compat](example-compat/mod.js) | herdr-app-style mod (View, fluent chains) running in cells | yes\* | `--mod mods/example-compat/mod.js` |
| [example-stdlib](example-stdlib/mod.js) | Real LLRT standard modules: `crypto`/`buffer`/`zlib`/`path`/`url` (same as herdr-app, #165) | no (rtui-only) | `--mod mods/example-stdlib/mod.js` |
| [example-json](example-json/mod.js) | JSON-tree mod, works without QuickJS (`--no-default-features`) | no (rtui-only) | `--mod mods/example-json/mod.js` |
| [example-convert](example-convert/input.js) | Converter fixture: `convert-mod` report input | yes\* | `cargo run -p convert-mod -- mods/example-convert/input.js` |
| [legacy-hotkeys](legacy-hotkeys/mod.js) | Legacy prefix (`ctrl+b`) hotkeys as a mod | no (rtui-only) | `--mod mods/legacy-hotkeys/mod.js` |
| [layout-herdr](layout-herdr/mod.js) | Layout 1 **Herdr**: agents beside selected `pty_pane`, status line | no (rtui-only) | `--mod mods/layout-herdr/mod.js` |
| [layout-terminals](layout-terminals/mod.js) | Layout 2 **Terminals**: terminal cards grid + selected pane | no (rtui-only) | `--mod mods/layout-terminals/mod.js` |
| [layout-code](layout-code/mod.js) | Layout 3 **Code**: explorer (agents) / read-only output / terminal | no (rtui-only) | `--mod mods/layout-code/mod.js` |
| [layout-board](layout-board/mod.js) | Layout 4 **Board**: kanban columns working/blocked/idle/done | no (rtui-only) | `--mod mods/layout-board/mod.js` |
| [layout-pasture](layout-pasture/mod.js) | Layout 5 **Pasture**: agents as sheep, fence line + status counts | no (rtui-only) | `--mod mods/layout-pasture/mod.js` |
| [layout-1998](layout-1998/mod.js) | Layout 6 **1998**: teal/gray window chrome, Start taskbar | no (rtui-only) | `--mod mods/layout-1998/mod.js` |
| [causal-graph](causal-graph/mod.js) | Read-only `causal-graph/v1` viewer (refs #558): pane causal stepper + drawn flowchart panel (graph button / Enter: terminal cells by default via host `flowchart()` node, refs #690 — no graphics protocol, wide layers pan to selection, drag/wheel mouse pan + double-click reset + steps-chip wheel scroll (refs #774); `cells|pixels` toggle for SVG pixels in Rio/kitty via inline `image({svg, regions})`; click a node selects its step in both modes), numbered steps + evidence + honest unknowns, `causal-graph.json`/`causal-graph.mmd` in the workdir or click-picked workdir JSON/Mermaid, synthetic sample otherwise, j/k + click, Enter detail/graph/evidence/unknowns/mermaid, `prefix+]`/`prefix+[` bad-or-unknown, ascii toggle, `!n` badge; Mermaid export is copyable flowchart text (no write-file host API), import is the documented subset in `causal-graph/mermaid.js` (unsupported line = load error, imported steps confidence unknown, no invented evidence); generic flow/manifest JSON import (refs #625/#773: decision diamond, `end` terminal box, monitor badge, inputs panel, guide, empty-nodes manifest imports with honest no-nodes note and no graph, tolerant edges, dangling/unknown-kind = named load error; steps preview refs #778: detail wrapping step chips, graph one glyph strip click-to-unfold, doing step producer-marked only via `flow.current`/`status: "running"` shown `▶` + label distinct from selected, never guessed, honest no-current label; synthetic `causal-graph/example-flow.json` + `causal-graph/example-flow-empty.json`), simple flowchart example in `causal-graph/example.mmd` — copy it to `causal-graph.mmd` in a terminal's workdir to try the import | no (rtui-only) | `--mod mods/causal-graph/mod.js` |
| [files-diff](files-diff/mod.js) | File browser + git diff of the selected terminal's working directory: `workdir()`/`files()`/`readFile()`/`gitStatus()`/`gitDiff()`, click select, `prefix+d` preview/diff, `prefix+u` up | no (rtui-only) | `--mod mods/files-diff/mod.js` |
| [changelog](changelog/mod.js) | In-app changelog viewer: `changelog()` entries, version buttons, `herdr.action` + mod hotkeys (`prefix+]`/`prefix+[`) | no (rtui-only) | `--mod mods/changelog/mod.js` (plain text: `herdr-rtui --changelog`) |
| [report-issue](report-issue/mod.js) | Report an issue: [ Report issue ] button copies prefilled URL + opens browser, [ Copy diagnostics ] | no (rtui-only) | `--mod mods/report-issue/mod.js` (CLI: `herdr-rtui --report-issue`) |
| [layout-report-issue](layout-report-issue/mod.js) | Report-issue layout preset | no (rtui-only) | `--mod mods/layout-report-issue/mod.js` (pairs with `layouts/report-issue.json`) |
| [deskdive](deskdive/mod.js) | DeskDive applet: pinned dock remote control for a separate pinned DeskDive process over MCP, observe-only slice 1 — status dot colour-wins, discovery config→PATH→beside rtui, health/version/start/stop, semantic-first observe (unchanged ROI = no image), dashboard card, named unavailable state; no actuation (refs #796) | no (rtui-only) | pin `"deskdive"` / `--mod mods/deskdive/mod.js` |

Most mod directories also have a `mod.json` manifest
(`place` / `size` / `focusable` / `title` / `overlay`, herdr-app
format) so the mod can be dropped into a config mods directory
as-is; the exceptions (`example-async`, `example-compat`,
`example-imports`, `example-json`, `example-convert`) use
manifest defaults. A manifest `overlay:{kind:"dialog"|"popup"|"window",...}`
with `place:"none"` makes the mod open as an overlay from the
picker / explicit `--mod` instead of docking (#192).

Writing your own: start from `example-button` (smallest
clickable), `braille-clock` (async), or `example-agents`
(data). Import builders from `"ratatui-shell"` for an
rtui-only mod, or `"gpui-kit"` / `"gpui-base"` for a mod
that also installs in herdr-app (the **yes\*** rows above),
and data from `"herdr"`. Unsupported herdr-app APIs throw a clear error;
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
