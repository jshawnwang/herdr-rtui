# Write a mod for both herdr-app and herdr-rtui — recipe

Learned shipping `gameboy` (#292/#323/#326). Pattern source:
herdr-app's own default mods (`agents`, `changes`,
`workspace-status`) — match their pattern, don't copy code.

## Match the pattern

- `theme()` from `herdr`: `background/foreground/border/
  raised/hover/dim/muted`. No hardcoded chrome colors
  (content colors, e.g. a game palette, stay yours).
- Header: `h_flex().h(42).px(14).gap(8).items_center()
  .border_b(1).border_color(t.border)`, title
  `font_semibold`, small bordered chip (`px5 py1 rounded4
  border_1 text_size(10) text_color(t.muted)`), dim status.
- Text 11–13px; padding px 8–14; gaps 6–9.
- Controls are div chips, not `Button`:
  `div().id(..).px(8).py(4).rounded(7).bg(t.raised)
  .hover(s => s.bg(t.hover)).cursor_pointer()
  .text_size(12.5).on_click(..)`.
- Dim footer line `text_size(11).text_color(t.dim)`.
- Empty/error states say what happened + next action.

## Both-host shell rules

- `export default class X extends View`, `init(props, cx)`,
  `render(cx)`. Relative `./` imports work in both hosts.
- Timers: `cx.timer.every(ms, cx => { tick(); cx.notify(); })`.
  `setInterval` fails herdr-app check. Guard re-init
  (`if (!state) reset()`) — rtui compat may re-init.
- Drawing: upstream `cx.paint_path(path, Background.solid(c))`,
  rtui compat `window.paint_path` — use
  `(cx.paint_path || window.paint_path)`. Rects via
  `PathBuilder.fill().move_to/line_to/close` percent coords.
  `add_rect/add_circle` are rtui extensions, not upstream.
  A full-screen bg rect fills every braille dot in rtui —
  paint it upstream-only.
- `mod.json`: `{"place":"right","size":320,"title":"…",
  "focusable":false}`. Keep rows narrow enough for a
  ~32-cell rtui dock.
- No plain keys to mods; clicks only. No audio.

## Install + check

```sh
# herdr-app: copy folder, rename entry
cp -r mods/<name> ~/.config/herdr-app/mods/<name>
mv ~/.config/herdr-app/mods/<name>/mod.js \
   ~/.config/herdr-app/mods/<name>/main.js
herdr-app check ~/.config/herdr-app/mods/<name>   # rc0 = loads
# herdr-rtui
herdr-rtui --snapshot --demo --no-config --mod mods/<name>/mod.js
```

Label honestly: **check-passed ≠ GUI-verified**. Only a
running herdr-app screenshot (`herdr-app shot`) earns
"GUI verified", with exact version named.

## GUI shot (headless)

Verified 2026-12-15 herdr-app 0.1.21: Xvfb + lavapipe
(`VK_ICD_FILENAMES=.../lvp_icd.json`), isolated HOME,
hc on PATH, `pane.split --direction right --mod <name>`,
wait, `herdr-app shot out.png`. Percent path coords did
not paint upstream; pixel coords in a sized relative
container (`div().relative().h(288)`, layers
`.absolute().top(0).left(0).size_full()`) did.

## Common fails

- `setInterval is not available` → `cx.timer.every`.
- `cannot resolve module ratatui-shell` → upstream builtins
  are `gpui-kit/gpui/gpui-base/gpui-shell/gpui-fps/
  gpui-component/herdr` + own files.
- Check passed but no screen in GUI → paint_path height 0 /
  percent coords; sized container + pixel coords.
- Solid braille block → bg rect painted in rtui route.
- Game/state resets forever → unguarded `init` reset.
- `reload stranded cx.timer.every` WARN: known rtui reload
  limit; guard registration once, accept + list in PR.
