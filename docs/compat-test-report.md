# Compat + converter test report — real herdr-app mods

> **Historical (2026-12-11).** Numbers below predate exec/hc(argv)/
> home()/Input/Textarea and are not current compat evidence. The
> canonical, generated inventory is
> [docs/mod-compat.md](mod-compat.md) (refs #423).

Tested 2026-12-11 against herdrdev/herdr-app `defaults/mods/*`
(master at test time): every shipped mod's `main.js` (+ sibling
`.js` files) was downloaded to a scratch dir (not vendored here),
run through `convert-mod --json`, loaded in the rtui compat
runtime (`herdr-rtui --check --demo --no-config --mod <main.js>`),
snapshotted (`--snapshot --demo`), and the converted output was
loaded the same way.

## Result

**All 24 shipped mods load and snapshot in rtui, and all
24 converted outputs load.** Before this pass 8/24
loaded; the fixes below closed the rest.

Converter findings across all mods (distinct items per mod,
summed): 288 supported, 47
converted, 713 approximated,
261 not supported. Counts are distinct
API/method items, not call sites.

| mod | lines | supported | converted | approximated | not supported | compat load | converted load | top unsupported |
|---|---|---|---|---|---|---|---|---|
| agents | 474 | 13 | 2 | 53 | 12 | load+snapshot ✅ | converted load ✅ | run(), .rounded(), .hover(), .self_start() |
| changes | 336 | 14 | 2 | 40 | 18 | load+snapshot ✅ | converted load ✅ | .for(), exec(), watchFolder(), readTextFile() |
| confirm | 53 | 9 | 2 | 19 | 7 | load+snapshot ✅ | converted load ✅ | run(), .rounded(), .cursor_pointer(), .hover() |
| files | 290 | 14 | 2 | 35 | 9 | load+snapshot ✅ | converted load ✅ | .for(), exec(), watchFolder(), .localeCompare() |
| help | 140 | 11 | 2 | 26 | 5 | load+snapshot ✅ | converted load ✅ | .track_focus(), .on_key_down(), .rounded(), .cursor_pointer() |
| machine-add | 402 | 14 | 2 | 34 | 15 | load+snapshot ✅ | converted load ✅ | exec(), readTextFile(), hc(), .rounded() |
| menu | 208 | 13 | 2 | 24 | 7 | load+snapshot ✅ | converted load ✅ | exec(), openOverlay(), run(), .track_focus() |
| new-menu | 109 | 12 | 2 | 31 | 8 | load+snapshot ✅ | converted load ✅ | knownAgents(), .shared(), .rounded(), .hover() |
| pane | 93 | 10 | 2 | 29 | 4 | load+snapshot ✅ | converted load ✅ | .rounded(), .hover(), run(), .on_hover() |
| peek | 102 | 10 | 2 | 25 | 5 | load+snapshot ✅ | converted load ✅ | .rounded(), .cursor_pointer(), .hover(), .frames() |
| picker | 285 | 14 | 2 | 40 | 15 | load+snapshot ✅ | converted load ✅ | .fromEntries(), hc(), run(), .absolute() |
| prompt | 50 | 12 | 2 | 22 | 7 | load+snapshot ✅ | converted load ✅ | run(), .rounded(), .cursor_pointer(), .hover() |
| sheet-pane | 94 | 10 | 2 | 25 | 7 | load+snapshot ✅ | converted load ✅ | .rounded(), .hover(), run(), .on_hover() |
| sheet-side | 202 | 19 | 2 | 43 | 22 | load+snapshot ✅ | converted load ✅ | hc(), .rounded(), .hover(), .cursor_pointer() |
| sheet-tabs | 379 | 15 | 2 | 44 | 30 | load+snapshot ✅ | converted load ✅ | run(), .assign(), .sign(), .track_focus() |
| spaces | 573 | 13 | 2 | 41 | 28 | load+snapshot ✅ | converted load ✅ | .allSettled(), hc(), .all(), .from() |
| tabs | 157 | 11 | 2 | 34 | 11 | load+snapshot ✅ | converted load ✅ | run(), .assign(), .sign(), .rounded() |
| terminals-bar | 188 | 9 | 2 | 30 | 11 | load+snapshot ✅ | converted load ✅ | .relative(), .rounded(), .absolute(), .top() |
| terminals-pane | 62 | 9 | 2 | 22 | 4 | load+snapshot ✅ | converted load ✅ | .rounded(), .cursor_pointer(), .hover(), run() |
| toast | 49 | 11 | 2 | 23 | 6 | load+snapshot ✅ | converted load ✅ | .cursor_pointer(), .hover(), run(), .rounded() |
| win98 | 37 | 12 | 1 | 1 | 0 | load+snapshot ✅ | converted load ✅ |  |
| workspace-chrome | 56 | 10 | 2 | 29 | 11 | load+snapshot ✅ | converted load ✅ | run(), .rounded(), .hover(), .on_mouse_down() |
| workspace-status | 75 | 8 | 2 | 17 | 2 | load+snapshot ✅ | converted load ✅ | .rounded(), run() |
| worktree | 411 | 15 | 2 | 26 | 17 | load+snapshot ✅ | converted load ✅ | readTextFile(), .normalize(), .imul(), .codePointAt() |

## Top unsupported APIs (mods affected)

| count | item |
|---|---|
| 23 | `.rounded()` |
| 22 | `.hover()` |
| 19 | `run()` |
| 18 | `.cursor_pointer()` |
| 10 | `.track_focus()` |
| 10 | `.on_key_down()` |
| 8 | `openOverlay()` |
| 8 | `.absolute()` |
| 7 | `.tooltip()` |
| 7 | `.relative()` |
| 7 | `.top()` |
| 7 | `.on_mouse_down()` |
| 7 | `.opacity()` |
| 6 | `exec()` |
| 6 | `.right()` |
| 5 | `.on_size_change()` |
| 4 | `.mode()` |
| 4 | `readTextFile()` |
| 4 | `hc()` |
| 4 | `.track_scroll()` |

These degrade at runtime (Proxy no-ops / clear throws for host
APIs) rather than crashing: rounded corners, hover, cursor,
focus tracking, key/mouse handlers, overlays, absolute
positioning, tooltips, opacity, `run()`/`exec()`/`hc()` host
calls, file access (`readTextFile`, `watchFolder`). Implementing
overlays, file IO, or exec from mods is deliberately out of
scope for this pass.

## Fixes from this test pass

- Compat runtime stubs for gpui-base components used by shipped
  mods: `InputState`/`Input` (value/placeholder text),
  `EditorState`/`Editor` (text), `ScrollHandle` (inert),
  `Scrollbar`, `v_virtual_list` (range render).
- `PathBuilder` / `Background` / `window.paint_path` inert
  vector-painting stubs (machine-add, sheet-tabs, win98).
  Follow-up (#172): no longer inert — paths are captured and
  rasterized as a braille canvas (uniform-scale letterbox,
  fill + stroke, curves flattened, percent/px coords);
  gradients/checkerboards degrade to the first color, and
  convert-mod classifies the paint verbs as approximated with
  those limits. The counts above are the 2026-12-11 run and
  predate this.
- In-memory `localStorage` shim (agents, spaces, tabs,
  sheet-tabs): reads/writes work per session, not persisted.
- Converter false positives removed: `cx.stop_propagation`,
  `cx.focus_handle`, `.flex()`, `.border_t/b/l/r()`,
  `.overflow_y_scrollbar()`, `.spin()`, margins, and
  Input/ScrollHandle/localStorage methods are now
  supported/approximated instead of not-supported.
- Converter removal corruption fixed (found by loading
  converted shipped mods): nested removals
  (`.hover((s) => s.opacity(..))`), multi-byte unicode before a
  removal, and TODO comments shifting byte indices could
  corrupt converted lines; unsupported statement calls now
  become `void 0;` so unbraced `if (...) run(...)` stays valid.

## Gallery (herdr.dev/gallery)

Gallery entries tested 2026-12-11 from their source repos
(downloaded to a scratch dir, not vendored). Same method as
above per mod `main.js`: `convert-mod --json`, compat
`--check --demo --no-config`, `--snapshot --demo`, converted
output `--check`. Converter counts are distinct items in
`main.js` only (sibling files are loaded by the runtime but
not scanned by convert-mod).

**All 39 gallery/alternate mods load, snapshot, and their
converted outputs load** (before this pass: 14/39 loaded).
Fixes below closed the rest.

| entry | source | mods tested | supported | converted | approximated | not supported | load / converted |
|---|---|---|---|---|---|---|---|
| skillshare (layout) | https://github.com/runkids/skillshare (`herdr/skillshare/`) | 1 | 21 | 2 | 57 | 48 | 1/1 ✅ |
| herdr-t3 (layout) | https://github.com/JinJieBeWater/herdr-t3 (`mods/`, `extras/mods/`) | 16 | 401 | 31 | 525 | 322 | 16/16 ✅ |
| herdr-nvim (mod) | https://github.com/ChmaraX/herdr-nvim (`herdr-app/mods/`) | 2 | 26 | 3 | 26 | 9 | 2/2 ✅ |
| herdr-power-tools (layout) | given source `Yash-More/herdr-power-tools` returned 404 (clone + API); alternate tested: https://github.com/stefanoginella/herdr-powertools (`packages/*/mods/`) | 19 | 369 | 38 | 708 | 657 | 19/19 ✅ |
| agenttrail (mod) | given source `willianpinho/agenttrail` returned 404; alternate tested: https://github.com/sodiumsun/agenttrail (`herdr/agenttrail/mods/`) | 1 | 17 | 2 | 45 | 39 | 1/1 ✅ |
| pulse (layout) | `runkids/pulse` — 404 on clone + GitHub API, not tested | — | — | — | — | — | unreachable |
| pixel-hq (layout) | `yueyuxx/pixel-hq` — 404, not tested | — | — | — | — | — | unreachable |
| skillsgate (mod) | `alfredi/skillsgate` — 404, not tested | — | — | — | — | — | unreachable |

The 404 entries may be private, renamed, or removed; the
alternates are different repos with matching names/purpose,
labelled as alternates, not the gallery entries themselves.

Layouts via config reading (`settings.json` naming the
layout, layout JSON under `<app-home>/layouts/`):
skillshare `herdr-skillshare.json`, herdr-t3
`herdr-t3.json`, and powertools `herdr-powertools.json` all
read cleanly (`config: read layout …`, `config applied:
layout`, `--check` exit 0). None carries root theme/colors
(background is a token like `canvas`/`chrome`), so the
default graphite theme stayed; layout *structure* (row/
column/block/stack trees, mod refs) is not applied by rtui
— known config limit. Mod refs in the trees are the mods
tested above (plus shipped defaults mods, all loading).

Top unsupported in gallery mods: `run()` / `nextCommand()` /
`exec()` / `notify()` / `openOverlay()` host APIs, `.hover()`,
`.rounded()`, `.on_hover()`, `.absolute()`, file access via
Node builtins. These degrade (no-op / rejected promise /
clear throw) rather than crashing.

### Fixes from the gallery pass

- gpui-base component stubs: `Popup` / `HoverCard` /
  `Popover` (overlay content renders inline), `Textarea` /
  `TextareaState`, `VirtualListScrollHandle`, `Slider` /
  `SliderState` / `SliderTrack` / `SliderThumb` /
  `SliderIndicator`, `Select`, `NumberInput`.
- Node builtin stub modules (`fs`, `fs/promises`, `path`,
  `os`, `buffer`, `crypto`, `child_process`, `url`, `util`,
  `events`, with/without `node:`): pure helpers work
  approximately (path, Buffer.from, hash-for-cache-keys),
  reads degrade to empty, writes/process spawning throw a
  clear not-supported error. Gallery mods import these from
  sibling files; previously module resolution failed.
- State objects (`InputState`, `EditorState`, `ScrollHandle`,
  `SliderState`) are Proxy-backed: unknown methods
  (`set_auto_grow`, `on`, …) degrade to no-ops.
- Promise-returning host APIs (`exec`, `hc`, `readTextFile`,
  `writeTextFile`, pickers, `nextCommand`, `watchFolder`,
  `terminalRows`, `updates`) reject instead of throwing
  synchronously, so mods' `.catch()` degradation paths work.
- Converter: Node builtin imports classified
  (approximated; `child_process` not supported), new
  components approximated, `.accessibility_label()` /
  `.role()` approximated. Multi-line unsupported statement
  calls (`openOverlay({ … })` spanning lines) are now fully
  commented out — previously only line 1 was, orphaning the
  rest and corrupting converted output.

Earlier gallery note: the gallery page itself is screenshots
+ descriptions; shipped `defaults/layouts/{main,terminals,
win98}.json` and `defaults/themes/{atom-one-dark,win98}.json`
were also tested (themes apply via `--theme`; layout mod
refs all load; structure not applied).

## Reproduce

```sh
# for each downloaded mod dir:
convert-mod <mod>/main.js --json -o <mod>/converted.js
herdr-rtui --check --demo --no-config --mod <mod>/main.js
herdr-rtui --snapshot --demo --no-config --mod <mod>/main.js
herdr-rtui --check --demo --no-config --mod <mod>/converted.js
```

## More mods — 2026-12-12 (#77)

Re-ran shipped mods at herdr-app `3b155aa` and tested 136
external mod entries (`main.js` under a `mods/` tree) from 17
public repos cloned to `/tmp` only (gallery sources skillshare,
herdr-t3, herdr-nvim, powertools, agenttrail, plus 12 more
found via GitHub search: munza, cybertron288, dougcunha,
enchang1017, Lakris2407, linziyanleo,
herdr-forge, herdr-git-graph, herdr-agent-resume,
herdr-usage-limits, herdr-reviewer, herdr-auto-tabs).
Excluded: vendor examples, demo scripts, `defaults/frame/*`
(not mods). Same method: `convert-mod --json`, original
`--snapshot --demo --no-config`, converted snapshot.

**160 mods: originals snapshot 143/160, converted 144/160.**
Shipped 24/24 + 24/24 (288 supported / 47 converted /
721 approximated / 258 not supported). External 119/136 +
120/136 (2375 / 255 / 4204 / 2587).

| repo | mods | orig | converted | S/C/A/U |
|---|---|---|---|---|
| Lakris2407/herdr-mods | 22 | 22 | 22 | 312/42/738/263 |
| stefanoginella/herdr-powertools | 20 | 20 | 20 | 374/39/720/651 |
| JinJieBeWater/herdr-t3 | 16 | 16 | 16 | 401/31/528/319 |
| munza/herdr-mods | 10 | 10 | 10 | 149/17/124/65 |
| ChmaraX/herdr-nvim | 3 | 3 | 3 | 38/5/44/30 |
| linziyanleo/herdr-mods | 3 | 3 | 3 | 62/6/135/83 |
| runkids/skillshare | 2 | 2 | 2 | 42/4/116/94 |
| single-mod repos (6) | 6 | 6 | 6 | 91/11/132/94 |
| dougcunha/herdr-mods | 27 | 21 | 22 | 476/52/946/597 |
| enchang1017/herdr-mod | 11 | 8 | 8 | 190/18/153/130 |
| cybertron288/herdr-mods | 8 | 7 | 7 | 118/16/316/163 |
| greenflagged/herdr-forge | 8 | 1 | 1 | 132/15/230/102 |

Failures (17 originals): unknown module `zlib` (7, forge),
missing gpui-base exports `v_resizable`/`h_resizable` (4),
`Avatar` (1), `ProgressTrack` (2), unknown `websocket` (1),
2 runtime errors in mod code. These are compat-runtime gaps,
not converter faults; converted outputs fail identically.

Converter bug found + fixed: unsupported promise call with
`.then/.catch` chain on following lines (`exec(...)` newline
`.then(...)`) orphaned the chain after `void 0;` — 2 external
mods loaded originally but not converted. Chain lines are now
commented with TODOs; unit test
`unsupported_promise_chain_fully_commented`. One mod
(automations) fails originally but loads converted.

Top unsupported (mods affected, of 160): `.rounded()` 125,
`.hover()` 115, `run()` 114, `.cursor_pointer()` 100,
`.tooltip()` 81, `.on_key_down()` 79, `.track_focus()` 75,
`.on_mouse_down()` 73, `nextCommand()` 69, `openOverlay()` 64,
`exec()` 58, `.opacity()` 54, `.on_size_change()` 53,
`notify()` 49, `.relative()` 48, `.absolute()` 46.

Agent recipe: [convert-recipe.md](convert-recipe.md) +
[`skills/convert-mod/SKILL.md`](../skills/convert-mod/SKILL.md).
Before/after screenshot:
![convert before/after](../assets/convert-before-after.png)
