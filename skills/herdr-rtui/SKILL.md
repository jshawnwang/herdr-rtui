---
name: herdr-rtui
description: Run, configure, diagnose, and write mods for herdr-rtui, the Ratatui character-cell client for herdr-core (hc), including rtui-only modal TYPE/COMMAND/HANDOVER input, ?ask/@ and /commands, Alt navigation, stack and repo spaces, hover/clickable chrome, kitty SVG/image/canvas graphics, pane sharing, and pinned/dir/project mods. Use for --debug/--check/--snapshot/--list-mods verification, config (settings.json/keys.json/themes/mods), JS mods (imports, async, herdr-app compat), convert-mod audits, and demo-vs-live hc troubleshooting.
---

# herdr-rtui skill

`herdr-rtui --skill` prints this text. Human guide:
`docs/user-guide.md`. Short reference: `herdr-rtui --help`.

## When to use

- A human wants herdr-core terminals/agents on a headless, no-GPU, or
  SSH machine where a GPU client is too slow.
- You need machine-checkable state without a TTY: `--debug`
  (hc discovery trace), `--check`, `--snapshot`.
- In-TUI diagnostics: `prefix+Shift+d` / menu toggles the
  DBG overlay (hc/events/socket~/last event/action,
  reloads/timers, measured draws/s+frame ms, version,
  sizes); session-only, `"debug_overlay": true` starts
  it on; separate from `--debug`.
- Writing/debugging a JS mod, or auditing a herdr-app mod for rtui.

## Core facts

- Character cells only; no GPU/X11/Wayland. Works over SSH.
- Auto-launches `hc` once at TUI startup when no socket answers
  (`hc run --bg --name shell $SHELL`; `auto_launch_hc` /
  `--no-auto-launch` opts out; binary found upstream-style:
  `hc_path`/`--hc-path`/`$HC_BIN`, settings `core` key (rtui
  home, else that key only from herdr-app home), PATH + usual
  install dirs with `--version` check, bundled beside rtui,
  login-shell PATH). `--demo` / `--check` / `--snapshot` /
  `--report-issue` never launch; `--debug` reproduces
  auto-launch with captured output. Otherwise connects to an existing
  herdr-core Unix socket or shows **labelled demo data**.
  Always report which mode you observed; never present demo as live.
- Windows: no verified hc transport yet → demo mode for live data;
  mods/config/converter work. macOS: same Unix socket as Linux.
- Termux (Android arm64): Unix, same socket/config layout;
  `scripts/install-termux.sh` builds natively (pkg rust+clang);
  prebuilt `aarch64-linux-android` archive from v0.2.0 is the
  no-QuickJS (JSON-mod) build; native build for full JS mods.
- Verified against upstream `hc` 0.1.23 (v0.1.0).

## Commands

```sh
herdr-rtui [--mod <path>] [--demo]            # TUI
herdr-rtui --debug [--demo] [--no-auto-launch] # no TTY: hc discovery
                                              # trace; exit 0 live, 1 not
herdr-rtui --check [--demo] [--mod <path>]    # no TTY: config report,
                                              # hc mode, terminals, mod tree
herdr-rtui --snapshot [--demo] [--mod <path>] # one 100x30 text frame
herdr-rtui --changelog               # embedded changelog, plain text
herdr-rtui --mod mods/changelog/mod.js # in-app changelog viewer
herdr-rtui --report-issue            # markdown diagnostics + prefilled
                                     # issue URL (no terminal contents/
                                     # env/secrets); in-app guide:
                                     # --mod mods/report-issue/mod.js
herdr-rtui --help | --version | --skill
convert-mod <input.js> [-o out.js] [--report file] [--json]
```

Config flags: `--config <file>`, `--app-home <path>`, `--theme <name>`,
`--session <name>`, `--socket <path>`, `--border-style <s>`,
`--padding <0|1|2>`, `--no-tab-bar`, `--no-status-bar`, `--no-config`.
Current release: v0.2.0 (`herdr-rtui --version`).
Exit codes: herdr-rtui `0` ok, `1` runtime/mod error, `2` bad argument.
convert-mod `0` nothing unsupported, `2` unsupported findings, `1` error.
`--check`/`--snapshot` terminate promptly; timers are never waited on.

## Verify before claiming

```sh
herdr-rtui --check --demo --no-config          # deterministic demo
herdr-rtui --check                             # live? look for:
#   hc: hc connected (<socket>)     -> live
#   hc: demo data (<reason>)        -> demo, quote the reason
herdr-rtui --snapshot --demo                   # frame renders
cargo test --workspace                         # from a source checkout
cargo test --workspace --no-default-features   # JSON-mod build
scripts/test-real-hc.sh                        # real-hc end-to-end kit
```

Socket search (upstream chosen path first, then labelled
fallbacks): `--socket`/`socket` setting > `$HC_SOCKET` >
`socket` in herdr-core config.toml > `$XDG_RUNTIME_DIR/...`
else `/run/user/<uid>/...` (if exists) else
`${XDG_STATE_HOME:-~/.local/state}/herdr-core/<session>/<session>.sock`
> other runtime/state locations + `$TMPDIR/...` (Termux).
Session: `--session` > `session` setting > `$HC_SESSION` > `default`.

## Config

Homes (same files/format): herdr-app home `$HERDR_APP_HOME` >
`$XDG_CONFIG_HOME/herdr-app` > `~/.config/herdr-app`; rtui home
`$HERDR_RTUI_HOME` > `$XDG_CONFIG_HOME/herdr-rtui` >
`~/.config/herdr-rtui` (Windows: `%USERPROFILE%\.config\...`).
Precedence per key: CLI > `--config` file > rtui home >
defaults. Herdr-app home is import-only, except its settings
`core` key is read for hc discovery. Files: `settings.json`, `keys.json`,
`themes/<name>.json`, `layouts/<name>.json`, `mods/<name>/main.js`
+ `mod.json`.

Applied settings keys: `theme`, `appearance`, `colors`, `layout`,
`mod`, `session`, `socket`, `sidebar_width`, `prefix`, `hotkeys`, `start_focus`, `start_locked`, `start_mode`,
`padding` (`0` default tight|`1`|`2` horizontal cells inside pane
borders, CLI `--padding`), `border_style` (`rounded` default|`plain`|`heavy`|`double`|`none`,
Zellij-style pane borders; CLI `--border-style`; invalid values
reported in `--check`, fall back to rounded; colors via
`colors.border` / `colors.border_focus`, focus defaults to accent),
`show_tab_bar` / `show_status_bar` (Zellij-style top tab bar /
bottom mode-help bar, default true; CLI `--no-tab-bar` /
`--no-status-bar`), `mod_sizes` (per-mod dock cells saved by
`{`/`}`/drag resize; no mod pane by default, enabling a mod docks
it by manifest place/size), legacy `main_split` (reported ignored
in --check since #195, never reinterpreted), `layout_version`
(written by resize persistence, currently 3),
`auto_launch_hc` (default true; CLI `--no-auto-launch`), `hc_path`.
`sidebar_width` clamps 16-60 (default 17). Adjacent panes share border lines with tee
junctions (`├┤┬┴┼`) when gap/padding are 0.
Config style follows herdr-app: snake_case settings keys, colors
token map, scoped keys.json, themes/layouts/mods dirs; `layout`,
`mod`, `session`, `socket`, `sidebar_width`, `prefix`, `hotkeys`, `start_focus`, `start_locked`, `start_mode`,
`border_style`, `padding`, `show_tab_bar`, `show_status_bar` are rtui extensions in the same format.
Recognized herdr-app keys with no cell equivalent (font, sounds, zoom,
telemetry, …) and unknown keys are reported by `--check`, not applied
and not silently dropped. Malformed config never crashes; that layer
falls back. When editing config, run `--check` after and quote the
applied/recognized/unknown lines. Examples: `config.example.json`,
`keys.example.json`.

## Mods

```js
import { terminals, machines, source, live, selected, focused } from "herdr";
import { v_flex, h_flex, div, text, paragraph, button, list, table, pty_pane, canvas } from "ratatui-shell";
export default v_flex([text(source()), table([["terminal","detail"],
  ...terminals().map(t => [t.label, t.detail])]), button("Refresh","refresh")]);
```

- Relative imports `./helper.js` work; imported files hot-reload.
  Only `herdr`, `ratatui-shell`, `gpui-kit`, `gpui-base`, `gpui`, and
  relative `.js`/`.mjs` resolve. Errors keep the last good tree.
- Async: export a render function; `setInterval`/`setTimeout`/`sleep`,
  top-level `await` work (host-ticked, bounded: ≤64 timers, ≥50 ms).
  Static-tree mods re-evaluate on refresh; render-function mods keep
  state/timers. No fetch/async host APIs.
- `canvas(shapes, {height, title})` is an rtui extension (not
  herdr-app/GPUI API): line/circle/rect/points, normalized 0..1
  coords (y down), per-shape `fg`, braille; see example-canvas.
  GPUI `PathBuilder` + `window.paint_path` auto-route onto the
  same canvas (approximated; see example-paint). Guidance:
  paint_path = convenient (upstream-shaped, port herdr-app mods
  unchanged); canvas() = beautiful (declarative per-shape color,
  aspect-corrected circles, predictable height/title, finer
  control in cells) — prefer canvas() for new hr-native mods.
- Hotkeys: `export const hotkeys = {"prefix+q":"quit"}` or
  `hotkey(key, action)` from `"herdr"`. Host actions: `quit`,
  `refresh`, `select_next`, `select_prev`, `select_index:<n>`,
  `focus`, `unfocus`, `toggle_sidebar`, `help`, `reload_config`,
  `report_issue`, `new_tab` (always a real tab),
  `new_tab_or_stack_pane` (prefix+c context key), `new_stack_pane`,
  `tab_next`, `tab_prev`,
  `tab_select:<n>`, `close_tab`, `split_vertical`,
  `split_horizontal`, `new_terminal`.
  Any other name is a mod action: register it with
  `action(name, fn)` from `"herdr"`; `button(label, name)` clicks
  and hotkeys bound to `name` dispatch to `fn(event, cx)`.
  Legacy prefix mod: `--mod mods/legacy-hotkeys/mod.js` (`ctrl+b`).
- Changelog: `changelog()` from `"herdr"` (or `herdr.changelog()`)
  returns the embedded changelog parsed as
  `[{version, date, title, body, lines, sections, current}]`,
  newest first, `current` marking this build. Viewer mod:
  `mods/changelog/mod.js`; plain text: `herdr-rtui --changelog`.
- Mouse: click mod buttons; left-drag selects frame text and
  copies on release via OSC 52 (status `copied N chars`);
  Ctrl+C/y re-copy a selection, Esc clears, Shift+drag is the
  terminal's own selection fallback. Same-cell press+release is
  a click; a drag never triggers the button under the press.
- Files/git: `workdir()` / `files(dir?)` / `readFile(path)` /
  `gitStatus()` / `gitDiff(path?)` from `"herdr"` — read-only,
  path-guarded to the selected terminal's cwd (labelled
  process-cwd fallback; demo fixture, no disk, in `--demo`),
  64 KiB read/diff caps. Compat `readTextFile(path)` resolves
  through the same guard; `watchFolder` unsupported. Viewer:
  `mods/files-diff/mod.js` (click select, `prefix+d` toggle).
- Examples: `mods/README.md` indexes 37 mods (36 runnable + converter
  fixture), each labelled herdr-app yes* (gpui style,
  code-compatible, GUI unverified), partial (herdr-cm
  only: live/source imports + relative ./lib unverified
  in herdr-app), or no (rtui-only:
  ratatui-shell / rtui host bindings). Smallest starts:
  `example-button`, `example-toggle`, `example-progress`,
  `example-input` (real `InputState` + `TextareaState`
  typing — Textarea Enter=newline, Ctrl+Enter/Alt+Enter
  submit, rows/soft-wrap/auto-grow, paste keeps newlines;
  herdr-app handler shape `on("change"/"submit"/"focus"/
  "blur", (payload, cx))` + `state.value()`; click-focus,
  Tab cycle, Esc to pane, overlay fields type too;
  additive rtui extensions: `autofocus` opt,
  `payload.value`; refs #413). Verify any mod
  with `herdr-rtui --check --demo --no-config --mod <path>`.

## herdr-app compat + convert-mod

Compat aliases `gpui-kit`/`gpui-base`/`gpui`: fluent chains, `View`
+ `init(props,cx)`/`render(cx)`, `cx.notify()`, pixel→cell styles,
unknown/GPU methods no-op. `agents()`/`spaces()`/`panes()` synthesized
from terminals; `props()` is `{}` for the dock mod, spec props +
`overlay` id for an overlay mod; `platform()` is `"rtui"`.
`openOverlay({mod,kind,props})`/`closeOverlay(id)` work (#192:
dialog/popup/window, gesture-bound, manifest `overlay:{...}`
defaults, kept windows persist in settings `overlay_windows`;
`spec.layout` throws). `herdr.hc(method, params, {timeoutMs})`
is typed/allowlisted async (`terminal.run/wait/read/list`
only, timeout + 256 KiB result caps, rejects in
demo/check/snapshot and for other methods);
`herdr.worktree(action, params, {timeoutMs})` is typed
create/list/remove/collect for worktrees (repo host-derived
from selected terminal cwd; agent helpers `params.name` at
`<worktrees.directory>/<repo-slug>-<hash8>/agent/<name>` on
branch `agent/<name>` with gitdir provenance marker, refs
#553, unknown provenance treated human-made and never
auto-removed; job/worker form unchanged; guarded remove
keeps+warns dirty/uncollected, capped summaries, demo
rejects); `/helper <name>` spawns a helper agent there,
labelled helper, never master;
`herdr.llmComplete(params, {timeoutMs})` is typed LLM
(configured provider/model + allowlist, keys host-side via
api_key_env, budgets, structured value + usage/cost, demo/
no-key rejects, non-streaming #222, no generic fetch);
`herdr.bundle(action, params, {timeoutMs})` is rtui-only
typed bundle self-upgrade (#537: fetch https-only/http
loopback, sha256, extract tar.gz jail, read/write/stat/
list/mkdir/copy/rename/remove, flip/swap/chmod; paths
jailed to absolute params.root, demo/check/snapshot
reject; no upstream equivalent, no generic fetch/fs);
headless `herdr-rtui --run-mod <path> -- <args>` calls
`globalThis.herdrCliMain(args)` -> {code,output}, bundle+exec
live, hc/worktree/llmComplete reject named headless;
`herdr.exec(command, args?, {cwd?, on?, timeout?})` is
upstream-shaped (#353): argv only, real env, resolves
`{code,stdout,stderr,truncated}`, 8 MiB/stream, timeout
30 s default/600 s cap, max 4 concurrent, `options.on`
rejected (#71), demo/check/snapshot reject and never spawn;
installed mods are trusted code. `herdr.notify({title,body})` queues gesture-free, status +
bell/OSC 9, rate-limited. Unsupported host APIs (`run`,
file IO/pickers, `watchFolder`, `terminalRows`,
`child_process`) throw clearly.

Audit before porting — report is the deliverable, nothing silently
dropped:

```sh
convert-mod mod.js -o converted.js        # exit 2 = unsupported found
herdr-rtui --check --demo --mod converted.js
```

Report groups: Supported / Converted / Approximated / Not supported,
each with line numbers + suggested replacement. Unsupported code is
commented/removed with `TODO(convert-mod)` markers. Line-based scanner,
not a full JS parser. All 24 shipped herdr-app default mods load in
rtui; see `docs/compat-test-report.md`.

## PTY pane + input model

`pty_pane()` = selected terminal output (read polling ~1 s, last 100
lines); `pty_pane("t1")`, `pty_pane({terminal, scroll})` pin/scroll.
Keys: modal input (refs #525 slice 1) — start COMMAND
(pill `COMMAND · i or click pane to type`), `i`/`Enter`/click inside
pane = TYPE (plain typing unchanged to program), prefix/click outside
= COMMAND, navigation/close COMMAND, spawn/picker TYPE, rename returns
previous mode, unknown COMMAND key hints/no leak, pill always
`TYPE · <thing>`/`COMMAND · <thing>`, `mode_type`/`mode_command`
bindable, `"start_mode": "type"` escape hatch. COMMAND `?ask`
(@ grouped picker Files/Agents/Spaces/Panes/Machines, chips,
overlay shows source → target before Enter, delivery
`[ask · origin·id · space/group · human] …` (origin only, branch group when the origin is in a worktree) to space
master or @agent, toast names both panes, unknown @ sends
nothing, file path refs only; `:` free; sidebar/stack title
`◆` = agent pane, ascii `@`, colour = status, folded `◆n`) and `/commands`
agent-action picker (Agent handover first, rtui split/name/help,
Up/Down wrap, Tab complete, Enter/click run, no underline),
Esc cancel, history, return previous mode (refs #526).
Space stack (refs #556): click space name or COMMAND `~`
stacks that space's live panes view-only (~ exits restoring
tab+pane; TYPE `~` is program's; only `▾`/`▸` icon folds).
Help: /help, prefix+?, menu. `j`/`k`/arrows select
in COMMAND, `prefix+Esc` unfocus COMMAND (Smart Esc: TYPE shell prompt Esc=COMMAND, program/full-screen/unknown Esc to program, pill shows rule, `smart_esc` bindable; HANDOVER `prefix+o` agent writer pill, typing held/watch-only, hand-back TYPE, `handover` bindable; agent behind wrapper detected via local descendant+cmdline, `knownAgents` custom, plain/unknown never guessed, remote not scanned), `prefix+m` mod picker (bundled+installed, filter, Enter opens docked by place/size, None/re-select closes, Shift+S set default; with `--pinned-mod`/settings `pinned_mods` configured, up to 4 icon+badge buttons sit left of `≡`, click switches the one dock mod, click active hides it hidden-running with badge live, `prefix+m` toggles first pinned and picker lives in `≡` menu, bindable `pinned_mod`, active/visible persist in `pinned_mod_state`), `prefix+L` (`prefix+shift+l`) cycle layout (bundled presets + rtui-home layouts, referenced mod docked by place — presets place:main fill main; session-only; `prefix+l` focus-right, plain Ctrl+L is the program's), `r` refresh, `Ctrl+B q` (`prefix+q`) quits; plain `q` does not.No raw keystrokes; no attach/VT streaming yet. Live sidebar updates
previous mode (refs #526). `j`/`k`/arrows select
No raw keystrokes; no attach/VT streaming yet. Live sidebar updates
via `events.subscribe` when connected; demo never subscribes.

## Safety / privacy

- Do not put private, company, machine, or account details into mods,
  config examples, reports, or public docs. Keep examples generic.
- `terminal.send` types into a real terminal: only submit lines the
  user asked for; prefer demo/`--check` for verification.
- Mods run local JS (QuickJS, bounded timers/interrupts) and
  `herdr.exec` runs programs with the user's real environment
  in the live TUI; treat third-party mods as trusted code —
  read before running, audit with convert-mod.
- Never claim live hc, a platform build, or a mod works without the
  `--check`/snapshot/test output to show it.
