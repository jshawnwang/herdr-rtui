# Convert a herdr-app mod to herdr-rtui — agent recipe

For agents (and humans) converting a GPUI herdr-app mod (`main.js`,
pixel layout) to run in herdr-rtui (Ratatui character cells).
Companion skill: [`skills/convert-mod/SKILL.md`](../skills/convert-mod/SKILL.md). Evidence:
`docs/compat-test-report.md` (160 mods tested 2026-12-12:
24 shipped + 136 external; originals snapshot 143/160,
converted outputs snapshot 144/160).

![Before/after: shipped agents mod, original vs converted snapshot](../assets/convert-before-after.png)

## 0. Rules

- Work on a **copy** in a scratch dir. Never vendor upstream or
  gallery mod code into this repo; download to `/tmp` only.
- Nothing silently dropped: every unsupported item must stay
  listed with line numbers (`TODO(convert-mod)` in output,
  report JSON beside it).
- Convert **every** `.js` file in the mod, not just `main.js` —
  `convert-mod` scans one file; sibling imports keep their own
  unsupported calls. Relative imports still resolve at runtime.
- Exit codes: `0` nothing unsupported, `2` unsupported findings
  (normal — proceed), `1` error (stop and report).

## 1. Get the mod

```sh
mkdir -p /tmp/mod-convert && cd /tmp/mod-convert
git clone --depth 1 <mod-repo> src   # public source only
find src -name main.js -not -path '*/node_modules/*'
```

A mod dir is the folder containing `main.js` (+ `mod.json`,
sibling `.js`). Note the repo + commit for your report.

## 2. Baseline: does the original already run?

The compat runtime loads most herdr-app mods unchanged, so
snapshot first — this is your before picture and regression bar.

```sh
herdr-rtui --check    --demo --no-config --mod src/<mod>/main.js
herdr-rtui --snapshot --demo --no-config --mod src/<mod>/main.js
```

If this fails, record the exact error (missing export, unknown
module). Conversion will not fix missing runtime exports —
that is a compat-runtime gap, file it, don't hack the mod.

## 3. Convert + report

```sh
for f in src/<mod>/*.js; do
  convert-mod "$f" --json --report "$f.report.json" -o "$f.converted.js"
  echo "$f exit=$?"   # 2 = unsupported findings, expected
done
```

Read each report: four groups — `supported`, `converted`
(import rewrites `gpui-kit`/`gpui-base` → `ratatui-shell`),
`approximated` (pixel size → flex weight, colors → cell colors,
images → text placeholders), `not_supported` (removed/commented
with `TODO(convert-mod)`, line numbers in the report).
Counts are distinct API items per file, not call sites.

## 4. Verify converted output

```sh
herdr-rtui --check    --demo --no-config --mod src/<mod>/main.js.converted.js
herdr-rtui --snapshot --demo --no-config --mod src/<mod>/main.js.converted.js
```

Converted must snapshot at least as well as the original.
Diff before/after snapshots; differences should be only the
mod title path and known degradations (step 5). A converted
file that fails while the original loads is a converter bug —
minimize it, add a unit test in `crates/convert-mod`, fix.

## 5. Fix up TODOs by hand (only if behavior matters)

Search `TODO(convert-mod)`. Top unsupported across 160 mods
(mods affected): `.rounded()` 125, `.hover()` 115, `run()` 114,
`.cursor_pointer()` 100, `.tooltip()` 81, `.on_key_down()` 79,
`.track_focus()` 75, `.on_mouse_down()` 73, `nextCommand()` 69,
`openOverlay()` 64, `exec()` 58, `.opacity()` 54,
`.on_size_change()` 53, `notify()` 49, `.relative()`/`.absolute()`
48/46.

- Visual-only (rounded, hover, cursor, tooltip, opacity,
  absolute/relative): leave removed. Cells have no hover.
- Host actions (`run()`, `nextCommand()`,
  `watchFolder()`): no rtui equivalent. Keep the TODO,
  surface the loss in your report; if the mod's core purpose
  is that action, say so — don't fake it. `exec()` is
  Approximated since #353 (upstream shape, argv/real env,
  caps, `options.on` + demo/snapshot reject) and survives
  conversion; check `on:`/demo behaviour by hand. `notify()` and
  `hc()` are Approximated now: notify is status + bell/OSC 9
  rate-limited (not an OS toast); hc is a typed allowlist
  (`terminal.run/wait/read/list`, caps, demo/snapshot
  reject) — a mod calling other hc methods still gets a
  clear runtime rejection, so check its methods by hand.
  `openOverlay()`/`closeOverlay()` work since #192
  (dialog/popup/window in cells, gesture-bound, px→cells;
  `spec.layout` still unsupported) — convert-mod reports them
  Approximated/Supported, not TODO.
- Input (`on_key_down`, `track_focus`, `on_mouse_down`): use
  mod hotkeys / button `on_click` instead where possible.
- Node builtins: `path`/`buffer` approximate; `fs` reads degrade
  empty, writes/`child_process` throw clearly; `zlib`/`websocket`
  are unknown modules (load failure, not degradation).

## 6. Install + final check

```sh
mkdir -p ~/.config/herdr-rtui/mods/<name>
cp src/<mod>/*.converted.js ~/.config/herdr-rtui/mods/<name>/  # rename main.js.converted.js -> main.js
herdr-rtui --snapshot --demo --mod <name>
```

Snapshot every installed mod (gallery rule). For a PR: issue
first, small PR, cast + screenshot evidence, how/why comment,
`ready-to-review` label — -R verifies in `main` + dev build and
closes on PASS; do not close your own work without that check.

## 7. Report template

```
Mod: <repo>@<commit> <path> (<lines> lines, <n> js files)
Counts (distinct items): supported S / converted C /
  approximated A / not supported U
Original snapshot: PASS|FAIL <error>
Converted snapshot: PASS|FAIL <error>
Top unsupported: <item> (lines …), …
Behavior lost: <none | list>
```
