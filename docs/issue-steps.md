# Step-by-step user instructions — closed issues #1–#19

Draft comments to post on each closed issue, derived from the user
guide's [Feature index by issue](user-guide.md#feature-index-by-issue)
and [Feature tour, step by step](user-guide.md#feature-tour-step-by-step).
Each section is one ready-to-post comment: numbered how-to steps, why
the feature exists, and its honest limit. Commands assume
`herdr-rtui` / `convert-mod` on PATH (release archive) or a repo
checkout (`cargo run -p herdr-rtui -- ...`). Demo mode needs no `hc`;
steps that need a live core say so.

## #1 ES module imports for mods

How to use it, step by step:

1. Run `herdr-rtui --demo --mod mods/example-imports/mod.js`.
2. Open `mods/example-imports/mod.js`: it imports from `"herdr"`,
   `"ratatui-shell"`, and `./helper.js`.
3. Edit `helper.js` and save — the TUI hot-reloads (imported files
   are watched); break it on purpose and the last good tree stays,
   with the error in the status bar. `Ctrl+B` then `q` quits.

Why: mods should be real ES modules — import host bindings
explicitly and split code across relative files — instead of relying
on injected globals alone, with hot reload while you edit.

Honest limit: only `"herdr"`, `"ratatui-shell"`, the gpui compat
aliases (`"gpui-kit"`, `"gpui-base"`, `"gpui"`), and relative
`.js`/`.mjs` files resolve; unknown modules keep the last good tree
and report in the status bar / `--check`. `--no-default-features`
builds have no JS engine, so imports there report they need the
quickjs feature (JSON-tree mods only).

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #2 PTY pane (read polling + line send)

How to use it, step by step:

1. Run `herdr-rtui --demo` (or plain `herdr-rtui` against live hc).
2. `j`/`k` select a terminal; `Enter` focuses its PTY pane.
3. Type a line and press `Enter` to submit it (`terminal.send`:
   paste + Enter; in demo it echoes). `Esc` unfocuses (never quits), `Ctrl+B` then `q` quits.

Why: you need to see a terminal's output and send it commands from
the TUI without leaving for the GPU app.

Honest limit: output is `terminal.read` polling (~1 s), not raw
`terminal.attach` streaming, and sending is whole lines
(paste + Enter), not raw keystrokes — plain-mode hc RPC has no
raw-keystroke send. Attach streaming needs a VT emulator (future
work). `terminal.send` also has hc-side draft/quiet waits and is
refused for a blocked program; the status bar shows the outcome.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #3 Verified against real `hc`

How to use it, step by step:

1. Start herdr-core yourself (rtui never starts a server).
2. Run `herdr-rtui --check`; look for `hc: hc connected (<socket>)`.
   `demo data (<reason>)` means no socket answered — read the reason.
3. Wrong session? `herdr-rtui --check --session <name>` or
   `--socket <path>`. End-to-end kit: `scripts/test-real-hc.sh`
   (needs `hc` on PATH; creates one throwaway terminal, asserts
   `hc connected`, cleans up).

Why: demo data proves the UI; only a real core proves the socket,
RPC, read/send, and events paths — so a release is gated on a real
`hc` run (v0.1.0 was verified against upstream `hc` 0.1.23).

Honest limit: rtui never starts or manages `hc` and never shells
out to it; if no socket answers you get clearly-labelled demo data,
not an error. Socket search order is `--socket`/`socket` setting,
`$HC_SOCKET`, `$XDG_RUNTIME_DIR`, `$TMPDIR`, `/run/user/<uid>`,
`~/.local/state/herdr-core/<session>/`.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #4 Async mods (timers, render function)

How to use it, step by step:

1. Run `herdr-rtui --demo --mod mods/example-async/mod.js` and watch
   the clock/counter tick (render function + `setInterval`).
2. In your own mod: `export default function render() { ... }` plus
   `setTimeout`/`setInterval`/`sleep(ms)`; top-level `await` works.
   State survives refreshes because the host keeps the runtime alive.

Why: live mods (clocks, counters, pollers) need state and timers
that persist between renders, not a one-shot static tree.

Honest limit: ≤64 timers, intervals ≥50 ms, missed beats skipped,
JS entries interrupt-bounded (a runaway mod keeps the last good
tree). No fetch/async host APIs — timers/promises only.
`--check`/`--snapshot` evaluate once and never wait for timers;
hot reload resets state/timers.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #5 herdr-app compat layer

How to use it, step by step:

1. Run `herdr-rtui --demo --mod mods/example-compat/mod.js` — a
   herdr-app-style `View` + fluent chains mod, in cells.
2. Point `--mod` at a herdr-app mod; GPU-only calls (hover, rounded)
   degrade as no-ops, unsupported host APIs (`exec`, `run`,
   `openOverlay`) throw a clear error instead of crashing.

Why: existing herdr-app mods should run in the cell client where
they can, and degrade visibly where they cannot. All 24 mods shipped
in herdr-app's `defaults/mods/` load and snapshot in rtui.

Honest limit: it is a subset — pixel→cell styles (~8 px/cell),
`agents()`/`spaces()`/`panes()` synthesized from the terminal
snapshot, `props()` is `{}`, `theme()` a fixed rtui palette, and
host APIs with no equivalent (`exec`, `hc`, `run`, `openOverlay`,
`notify`, file pickers, `watchFolder`, …) throw a clear
"not supported in herdr-rtui" error. `platform()` returns `"rtui"`
so mods can branch.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #6 Live updates via `events.subscribe`

How to use it, step by step:

1. With hc running, run `herdr-rtui`; status bar shows `events: live`.
2. Create/finish a terminal in hc — sidebar and mods refresh
   automatically, selection preserved by terminal address.
   Reconnect is automatic with backoff; demo mode never subscribes
   and says so.

Why: the view should track the core in real time instead of
needing manual refresh (`r` still works).

Honest limit: events trigger a full re-snapshot, and terminal
output itself is still read polling (#2), not streamed. If the
subscription drops, the status bar shows `reconnecting` with the
reason (0.5 s → 10 s backoff; 45 s heartbeat silence also
reconnects).

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #7 `convert-mod` audit + convert

How to use it, step by step:

1. Run `convert-mod path/to/herdr-app-mod.js -o converted.js`.
2. Read the four groups (Supported / Converted / Approximated /
   Not supported) with line numbers; unsupported code is marked
   `TODO(convert-mod)`, never silently dropped.
3. Verify: `herdr-rtui --check --demo --mod converted.js`.
   Exit codes: 0 clean, 2 unsupported found, 1 usage/IO error.
   `--json --report report.json` for machine-readable output.

Why: before porting a herdr-app mod you should see exactly what
carries over, what is rewritten, and what has no equivalent — a
report that lists what is not supported, not a silent best-effort.

Honest limit: it is a line-based scanner, not a full JS parser;
unknown methods are listed as not supported because the runtime
no-ops them. The converted file still loads, but approximated
styles need an eyeball check (`--snapshot --demo`).

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #8 herdr-app-like config

How to use it, step by step:

1. Run `herdr-rtui --check` and read applied/recognized/unknown keys.
2. Edit `~/.config/herdr-rtui/settings.json` (rtui home wins over
   `~/.config/herdr-app`), e.g. `{"theme": "ink", "sidebar_width": 24}`.
3. Re-run `--check` to confirm; CLI flags beat files, `--no-config`
   ignores them all. See the settings table in the guide.

Why: an existing herdr-app setup (settings, keys, themes, layouts,
mods) should carry over to rtui instead of needing a second config
format; precedence is CLI > `--config` file > rtui home >
herdr-app home > defaults.

Honest limit: many herdr-app keys (font, sounds, zoom, …) are
recognized and reported in `--check` but not applied — they have no
cell equivalent. Layout structure is not applied (root theme/colors
+ mod refs only), and legacy `~/.config/herdr/config.toml` is not
parsed. rtui-only keys are marked **rtui extension** in the guide.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #9 Legacy prefix hotkeys mod

How to use it, step by step:

1. Run `herdr-rtui --demo --mod mods/legacy-hotkeys/mod.js`.
2. Press `ctrl+b` then `n`/`p` (next/prev), `1`–`9` (select),
   `?` (help), `q` (quit). Also `h`/`j`/`k`/`l`, `tab` cycle,
   `b` toggle sidebar, `shift+r` reload config.
3. Change the prefix with `"prefix"` in settings; disable/remap via
   `"hotkeys"` (`false`, or `{enabled, disable, remap}`).

Why: muscle memory from the legacy herdr TUI should work, shipped
as a mod (not hard-coded) so it can be configured or replaced.

Honest limit: legacy bindings with no rtui equivalent yet (splits,
close, zoom, new tab, pickers, settings) are listed in the mod's
panel, not registered. While the PTY pane is focused, plain typing
is never stolen — only the prefix and ctrl/alt/cmd chords dispatch.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #10 Windows + macOS builds

How to use it, step by step:

1. Download your archive from the releases page; verify
   `SHA256SUMS.txt` (`sha256sum -c SHA256SUMS.txt` on Linux/macOS).
2. macOS: extract and `./herdr-rtui --check` against a running hc
   (same Unix socket as Linux). Apple Silicon and Intel archives.
3. Windows: extract the zip and run `herdr-rtui.exe --demo`.

Why: a headless cell client should not be Linux-only; release
archives cover Linux gnu/musl, macOS arm64/Intel, Windows x86_64
(and Termux, #19), with cross-platform CI smoke tests.

Honest limit: Windows live-hc transport is not verified yet (named
pipe / TCP unverified), so Windows is demo-only for live data;
mods, config (`%USERPROFILE%\.config\...`), and `convert-mod.exe`
work. Binaries are unsigned, so Gatekeeper / SmartScreen may warn
on first run.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #11 This guide + agent skill

How to use it, step by step:

1. `herdr-rtui --help` — grouped flags and examples.
2. `herdr-rtui --skill` — agent-readable skill text (same as
   `skills/herdr-rtui/SKILL.md`). The user guide is the human version.
3. `herdr-rtui --check` / `--snapshot --demo` / `--changelog` for
   no-TTY diagnostics (CI- and agent-friendly).

Why: humans and coding agents both need an accurate, discoverable
reference that ships with the binary, not just a repo README.

Honest limit: `--skill` prints the embedded skill text, so it
matches the binary version you run; the online guide tracks `main`
and may describe unreleased (Unreleased changelog) features.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #12 Mouse select + copy (OSC 52)

How to use it, step by step:

1. Run `herdr-rtui --demo`; left-drag over any frame text
   (sidebar, mod panel, status bar).
2. Release — selection copies via OSC 52, status shows `copied N chars`.
3. `Ctrl+C`/`y` re-copies, `Esc` clears; same-cell click still
   presses mod buttons, and a drag starting on a button selects
   instead of triggering it.

Why: copying text out of a TUI should not require leaving mouse
mode or screenshotting the terminal.

Honest limit: OSC 52 support varies — some terminals disable it
(tmux needs `set -g set-clipboard on`), and over SSH every hop must
pass it through. Fallback: Shift+drag uses your terminal's own
selection. Any other keypress or a terminal resize clears the
selection.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #13 Gallery: every mod snapshotted

How to use it, step by step:

1. Open https://shawn111.github.io/herdr-rtui/gallery.html — all 23
   mods previewed from real `--snapshot --demo` frames.
2. Copy a card's run command and paste it in a terminal.
3. Locally, reproduce any preview with
   `herdr-rtui --snapshot --demo --mod mods/<name>/mod.js`.

Why: every mod should be visible before you run it, and a broken
mod should fail CI — so CI snapshots every mod and the gallery
shows those exact frames.

Honest limit: previews are demo-data frames at a fixed size, not
live-hc screenshots; a mod can look different with real terminals
or a different terminal size/theme.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #14 In-app changelog viewer

How to use it, step by step:

1. `herdr-rtui --changelog` prints the embedded changelog.
2. `herdr-rtui --demo --mod mods/changelog/mod.js` for the in-app
   viewer; click a version or `ctrl+b` then `]`/`[`. The running
   version is marked `(current)`.
3. Mods can read it too: `changelog()` from `"herdr"` returns
   `[{version, date, title, body, lines, sections, current}]`.

Why: "what's new in this build" should be answerable from the
binary itself, offline, in the TUI or on the command line.

Honest limit: it shows the changelog embedded at build time
(Unreleased first on dev builds); long entries have no scrolling
in the viewer panel yet.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #15 Six layout presets

How to use it, step by step:

1. Try each: `herdr-rtui --demo --mod mods/layout-<name>/mod.js` for
   `herdr`, `terminals`, `code`, `board`, `pasture`, `1998`.
2. To make one default: copy `layouts/<name>.json` to
   `<home>/layouts/`, the mod to `<home>/mods/` as `main.js`, and set
   `{"layout": "<name>", "mod": "layout-<name>"}` in settings.
   The layout JSON's root theme/colors then cascade over settings.

Why: the herdr-app layout picker (Herdr, Terminals, Code, Board,
Pasture, 1998) should have cell equivalents you can pick from,
each snapshot-tested and previewed in the gallery.

Honest limit: layout *structure* is not applied by the host — rtui
has one sidebar + mod panel surface, so the preset mod itself is
the layout. The Code preset's explorer is agents; real files+diff
is `mods/files-diff` (#16).

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #16 Files + git diff of terminal cwd

How to use it, step by step:

1. Run `herdr-rtui --demo --mod mods/files-diff/mod.js` (labelled
   demo fixture) or against live hc for the selected terminal's cwd.
2. Click a file/directory; `ctrl+b` then `d` toggles preview / git
   diff, `u` goes up. Sidebar selection re-points it at that
   terminal's working directory.

Why: clicking a terminal should show that terminal's
working-directory files and what changed there, without leaving
the TUI.

Honest limit: read-only and path-guarded (paths must stay under
the workdir or config homes; `../`/symlink escapes rejected; file
list ≤500, preview ≤64 KiB). Diff is unstaged only, no scrolling
for long content yet. If the hc terminal record carries no `cwd`,
it falls back to the process cwd and labels it as such.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #17 Flowchart example mod

How to use it, step by step:

1. Run `herdr-rtui --demo --mod mods/example-flowchart/mod.js`.
2. Click a node (or `ctrl+b` then `]`/`[`) for its detail panel;
   stage counts come from live `agents()` when connected. It draws
   the agent workflow (Prompt → Working → ◆ Blocked? → Needs you
   loop / Done → Review → Ship) plus a release-pipeline chart.
3. Edit its `NODES`/`EDGES` arrays to chart your own process.

Why: a worked example that charts a real process in cells —
decision diamond, loop, live counts, click detail — is the fastest
way to learn the mod API beyond tables and buttons.

Honest limit: it is an example, not a diagram editor — layout is
hand-placed in the mod source, and stage counts are only as live
as the `agents()` snapshot (demo data in `--demo`).

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #18 Zellij-style borders + tight padding

How to use it, step by step:

1. Run `herdr-rtui --demo` — rounded connected borders, title in the
   top border, focused pane accent+bold, unfocused dim, tight
   (padding 0) by default, with Zellij-style tab/status bars.
2. Try `--border-style plain|heavy|double|none` and `--padding 1`.
3. Persist in settings: `{"border_style": "rounded", "padding": 0}`;
   colors via `colors.border` / `colors.border_focus`. Hide the bars
   with `--no-tab-bar` / `--no-status-bar` (or `show_tab_bar` /
   `show_status_bar`: false). `--check` reports invalid values and
   falls back instead of crashing.

Why: Zellij's border-line layout is beautiful and dense — shared
border lines, no wasted margin — and it should be user-configurable
in the herdr config pattern. (Zellij is credited in the README.)

Honest limit: `padding > 0` is deliberate air, so mod panes no
longer share the frame's side borders; `border_style: none` drops
pane glyphs (titles remain as headings). The tab bar labels are
chrome for the one surface rtui has today, not yet switchable
workspaces.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md

## #19 Termux (Android arm64)

How to use it, step by step:

1. Prebuilt: extract `herdr-rtui-<tag>-aarch64-linux-android.tar.gz`
   (from v0.2.0) in Termux and run `./herdr-rtui --demo`. It is the
   no-QuickJS (JSON-mod) build.
2. Full JS: `pkg install git`, clone the repo,
   `sh scripts/install-termux.sh`, then `herdr-rtui --demo`. The
   script installs rust/clang if missing, builds `--release`,
   installs to `$PREFIX/bin`, and seeds mods + a small-screen
   `settings.json` on first run.
3. Small screen: `"sidebar_width": 18`, `"border_style": "none"`,
   landscape for table-heavy mods; touch works as mouse.

Why: a cell-only client belongs on a phone terminal too — same
config homes, mods, and `hc` Unix socket as Linux, with Termux
`$HOME`/`$PREFIX`/`$TMPDIR` paths handled.

Honest limit: the prebuilt archive is the no-QuickJS build because
rquickjs-sys has no pre-generated Android bindings, and it is
build-verified in CI but cannot be smoke-run there — if it does not
run on your device, use the native build and report it. herdr-core
is not packaged for Termux here; for live data, SSH from Termux to
a machine running hc + rtui.

Docs: https://github.com/shawn111/herdr-rtui/blob/main/docs/user-guide.md
