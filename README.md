# herdr-rtui

<p align="center"><strong>English</strong> | <a href="README.zh-TW.md">繁體中文</a></p>

<p align="center"><img src="assets/logo.png" alt="herdr-rtui logo" width="220"></p>

<p align="center"><strong>GUI is nice. But we're CLI people.</strong></p>

<p align="center">Terminal-first, mod-powered.</p>

A character-cell frontend of **herdr-core (`hc`)**: a Ratatui
terminal client, built for machines where **herdr-app is too
slow** — GPUI/wgpu rendering falls back to software (llvmpipe) on
headless / no-GPU machines. This client draws character cells only —
no GPUI, no wgpu, no X11/Wayland — and works over SSH. Live state
(terminals, agents) stays in headless herdr-core; this is a thin, fast
view on it, with JS mods.

**Compatibility is a core goal, not a side feature.** herdr-app is
effectively our upstream: hr stays as compatible with it as the
terminal allows — same config, keys, and mods. herdr-app mods should
be reusable as-is where possible, or usable after conversion with
`convert-mod` (which reports supported / converted / approximated /
not supported; nothing is silently dropped). Apart from the
UI/rendering layer, functionality is meant to be shareable with
herdr-app, so a future merge-back upstream is a move, not a rewrite.
Where hr must differ, the difference is labelled: UI-forced (character
cells cannot do it), a tracked temporary gap, or an intentional rtui
extension. See [docs/project-goal.md](docs/project-goal.md) for the
full goal, priorities, and success criteria.

<p align="center">
  <a href="https://jshawnwang.github.io/herdr-rtui/"><b>Project page</b></a> ·
  <a href="https://jshawnwang.github.io/herdr-rtui/try.html"><b>Try in browser</b></a> ·
  <a href="https://jshawnwang.github.io/herdr-rtui/gallery.html"><b>Mod gallery</b></a> ·
  <a href="docs/user-guide.md"><b>User guide</b></a> ·
  <a href="https://github.com/jshawnwang/herdr-rtui/releases"><b>Releases / downloads</b></a>
</p>

- **Project page:** <https://jshawnwang.github.io/herdr-rtui/> — overview,
  preview, and install options (繁體中文:
  <https://jshawnwang.github.io/herdr-rtui/index.zh-TW.html>).
- **Mod gallery:** <https://jshawnwang.github.io/herdr-rtui/gallery.html> —
  every mod previewed from a real `--snapshot`, with its run command.
- **User guide:** [docs/user-guide.md](docs/user-guide.md) — step-by-step
  install, config, keys/mouse, mods, layouts, and troubleshooting.
- **Releases:** <https://github.com/jshawnwang/herdr-rtui/releases> —
  prebuilt archives for Linux, macOS, Windows, and Termux/Android,
  with `SHA256SUMS.txt`.

[![herdr-rtui preview](assets/preview.gif)](https://asciinema.org/a/jU0Owq3fmGNrTTSh)

![Real herdr-rtui frame: sidebar fish-label spaces ~/p/alpha with bookmark star, ~/p/beta, ~/p/a/src, panes, main tab beside the green ball](assets/layout-spaces-live.png)

Real frame, dev 0.2.11-pr510-12190838 + real herdr-core, status bar
cropped. Not demo data.

![Kitty picture painted inside a pane: colour bar chart with sun, sidebar space ~/p/alpha](assets/example-kitty-pane.png)

Kitty picture in a pane, same dev build in the Rio fork, real
herdr-core. Status bar cropped.

![paint-clock mod docked: smooth analog clock with per-hand colours, digital time, kitty/braille auto](assets/example-paint-clock-kitty.png)

paint-clock, real Rio run, dev 0.2.11-pr521-12191202: kitty true
pixels when the terminal answers the kitty probe, braille fallback
at the same cells otherwise.

Watch it run: [herdr-rtui on asciinema](https://asciinema.org/a/jU0Owq3fmGNrTTSh)
(recorded 2026-12-19 against a real hc-live dev build, PR #510).

**Documentation:** [user guide](docs/user-guide.md) (install, config,
keys, mods, troubleshooting) ·
[gallery](https://jshawnwang.github.io/herdr-rtui/gallery.html)
(every mod previewed from a real snapshot, incl. the six layout
presets: Herdr / Terminals / Code / Board / Pasture / 1998) · agent skill: `herdr-rtui --skill`
([skills/herdr-rtui/SKILL.md](skills/herdr-rtui/SKILL.md)) ·
`herdr-rtui --help` for grouped flags and examples.

Status: **v0.3.0 in development** (latest release v0.2.15; no 0.3.0 tag/npm yet). Sidebar + terminal by default (no mod pane until
one is enabled, docked right by manifest `place`/`size`, #195), Zellij-style connected
borders, tab bar, and status bar; ES module imports for mods, a PTY
pane, async mods, live updates via `events.subscribe`, a gpui-shell
compatibility layer for herdr-app-style mods, a `convert-mod` tool
that reports supported / converted / approximated /
not supported, herdr-app-like
config, legacy prefix hotkeys, mouse select-and-copy, six layout
presets, a files + git-diff viewer, an in-app changelog viewer, a
per-space identity colors (deterministic hue per space,
`"space_color": "off"` to disable), compact colored status symbols (`◆` = agent pane in the sidebar/stack title list, colour = which agent — each agent gets its own hue from an 8-colour palette, stable across restarts (a known helper in an agent-made worktree instead gets a dimmer variant of its master's hue; unknown provenance or no master keeps its own colour), `"agent_colors": {"claude": "violet"}` to override; status is the word + vivid working / dim idle, amber pulsing blocked and red error override the identity colour, ascii `@`; when an agent reaches into another pane (hc reach events), the target row shows `◎` reading / `◉` co-working in that agent's colour (ring = your pane, centre = the agent; ascii `o`/`*`, unknown actor grey + `?`), the status bar names who → where, blocked amber still wins, and agents reach in one command (`herdr-rtui reach read <pane>` / `reach send <pane> <text...>` send+wait+read, caller automatic in-pane); plain shells keep `●` live/working, `!` blocked,
`○` idle/demo, `✓` done, `×` error, `?` unknown — icon + color
everywhere, plus the status word where there is room;
"icons": "ascii"` for fonts without the shapes; one-icon motion
in the same cell — working spins, blocked `!` and its machine/space
marker pulse, idle still, 8 fps only while active,
`"motion": false` turns it off),
mouse-clickable chrome symbols in accent colour, no brackets
(merged top row, refs #487/#627: `>_ +` then pins left, main
identity always full `t81·local·shell` immediately left of the
focused-pane icons `▤ | - ↗ ×`, which stay fixed at the right
edge beside the live ball — a longer identity grows leftward
and never moves the icons, focus changes vividness only, and
at narrow widths the pane name ellipsizes first; `⚑` beside
the active tab label; single/stack panes give the header row
back to the pane and the sidebar tree starts at the top with
no `machines` header; clicking the `t81` in the identity
copies `local·t81`, split panes keep the tiny pane-id at the
header's left-top) — splits act
on the clicked/focused pane —
status-bar only `≡` menu / `◀` sidebar as 3-cell touch targets
(help/refresh/mod picker live in the `≡` menu, keyboard unchanged), CM opens the menu; a mod can set its own status-bar
badge icon with `setBadge(text)` (semantic colour, click focuses
the mod, hover names mod + hotkey); pinned mods
(`--pinned-mod <name|path>` repeatable, or settings
`"pinned_mods": ["clock", {"mod":"files","icon":"F","ascii":"fil","label":"Files"}]`,
cap 4 shown, overflow named in the menu) sit as icon+badge
buttons left of `≡` — click switches the one running dock mod,
click the active one hides it (it keeps running hidden so its
badge/warning stays live), `prefix+m` toggles the first pinned
(picker moves to the `≡` menu; bindable `pinned_mod`), hidden/
active remembered in settings, first run shown; dir mods
(settings `"dir_mods": [{"dir":"~/work/app","mod":"files"}]`,
refs #576) badge the status bar when the focused local pane
cd's into a configured dir/subdir — longest match wins, others
named in the `≡` menu, badge only (never auto-open, no mod code
until click or `prefix+d`, claimed only when configured), cd
out removes the badge and never closes an open dock, a missing
mod badges `!` and `--check` reports it; project mods
(refs #582) live in the project itself —
`<project>/.herdr-mods/<name>/mod.json` + `mod.js`, like
`AGENTS.md` — and badge on cd-in (nearest `.herdr-mods/`
wins, subdirs inherit, walk stops at `$HOME`; the mod
with `"primary": true` in its `mod.json` badges (refs
#598), else first by name, others in the `≡` menu),
badge only, no mod code running on cd/badge/hover/`--check`; first click
or `prefix+d` asks trust (**mods are not sandboxed**),
allow remembers project dir + whole-directory content
hash in the rtui home so any file change asks again,
deny is remembered and quiet, revoke in the `≡` menu,
settings `dir_mods` wins the badge, name collisions label
`(project)`, symlink escapes are refused,
`"project_mods": false` disables discovery; chrome icons rest dim and
hover X-style — vivid colour (close `×` red on hover only), halo
into the padding cells, heavier glyph (`×`→`✕`, `|`→`┃`, `-`→`━`,
`+`→`✚`, `≡`→`☰`), press brighter, disabled dim with the reason —
lift+ring on hover and one ripple ring on click (stepped, no bounce; `"motion": false` stills it), and after a short dwell a floating tooltip next to the icon shows
it at ~3x over `label · shortcut` (real pixels in kitty terminals
via the mod-graphics path, heavier-glyph + halo fallback
elsewhere, overlay only, layout never shifts, stable under a
1-cell drift — wider hover zone (click stays 1 cell), the tooltip
box itself hoverable, a short grace before it goes; the status-bar hint
shows until the tooltip takes over, never both), quit is `Ctrl+B q` or the `≡` menu, `"click_bar": "compact"|"off"` or
`--click-bar` trims/removes them, compact is automatic under
80 columns; report issue lives in the `≡` menu plus
`--report-issue` diagnostics + prefilled issue URL, no mod
to load), and 41 bundled mods (40 runnable + the converter fixture; start
from the tiny `example-button` / `example-toggle` /
`example-progress` / `example-input`), each snapshotted in CI, previewed in the
gallery, and labelled there and in `mods/README.md` for
herdr-app support (yes = code-compatible, GUI unverified;
partial = herdr-cm only; no = rtui-only). The `deskdive` mod (refs #796) is an observe-only applet for a separate pinned DeskDive process over MCP (never embedded): pin it for a colour-wins status dot, discovery config→PATH→beside rtui with named unavailable state, health/version/start/stop, semantic-first observe (unchanged ROI = no image), dashboard card; no actuation in slice 1, overlay pointing X11 first / Wayland later. The `causal-graph` mod is a read-only causal stepper for `causal-graph/v1` JSON with a drawn flowchart panel (terminal cells by default — no graphics protocol, works SSH/Android/plain; in cells mode drag pans a large flow, wheel / Shift+wheel scroll, double-click empty resets to the selection, and wheel over the steps chips scrolls them only, refs #774; `cells|pixels` toggle for SVG pixels in Rio/kitty; clickable nodes select their step in both modes; loop/back edges never inflate layers and draw as a labelled side return `retry ↩`, refs #848), generic flow/manifest JSON import (decision = diamond, `kind: "end"` terminal box, monitor badge, inputs panel, guide text; an empty-nodes manifest imports with title/agent/guide/inputs and an honest no-nodes note, no graph, refs #773; steps preview refs #778: detail panel wrapping step chips, graph panel one glyph strip — click to unfold — and the doing step producer-marked only via `flow.current` / `status: "running"`, shown `▶` + label distinct from the selected step, never guessed, honest "no current marked" without a marker; try `mods/causal-graph/example-flow.json` and `mods/causal-graph/example-flow-empty.json`), Mermaid flowchart export (copyable text) and subset import from workdir `.mmd` files (try it: copy
`mods/causal-graph/example.mmd` to `causal-graph.mmd` in a
terminal's workdir). Mod text fields
are real: `InputState`/`Input` (single-line) and
`TextareaState`/`Textarea` (multiline, Enter = newline,
Ctrl+Enter submits) type with explicit focus
(click or opt-in `autofocus`, Tab cycles, Esc back to the
pane, prefix never trapped), herdr-app handler shape
(`change`/`submit`/`focus`/`blur`, value via
`state.value()`), in dock mods and overlays alike —
start from `mods/example-input/`. Builds for Linux (glibc + musl), macOS (Apple Silicon +
Intel), Windows x86_64, and Android arm64 (Termux; prebuilt archive
is the no-QuickJS JSON-mod build, native build for full JS).
Windows live `hc` spawns `hc connect` (hc dials its named pipe)
`\\.\pipe\herdr-core-<user>-<session>.sock` with auto-launch
(refs #719); real-Windows-device run is still UNVERIFIED.

Verified against a real `hc` (upstream 0.1.23): `--check` connected,
`terminal.read` output in the pane, `terminal.send` executed from the
focused pane, and live `events.subscribe` updates. When no hc socket
answers, sidebar data is demo data and is labelled as such. Step-by-step
instructions for every feature: the
[user guide's feature index](docs/user-guide.md#feature-index-by-issue)
and [feature tour](docs/user-guide.md#feature-tour-step-by-step).

**0.3.0 — daemon brain, many faces (in development, not yet
released; latest release is v0.2.15).** GUI is nice. But we're CLI
people — the daemon is the brain, TUI / web / desktop are its faces,
and the terminal stays the first-class face: DeskDive is vendored as a crate
(`crates/vendor/deskdive/`, refs #811) and the headless daemon can
show the rtui phase (COMMAND/HANDOVER/BLOCKED, from daemon state) on
a desktop HUD: plain `--headless` tries it automatically in glibc
desktop builds (`--desktop` explicit-on, `--no-desktop` opt-out;
Stop/pencil wired, refs #849: Stop switches the desktop runtime off
with real release, the pencil asks the focused space master; no
actuation). The rolling dev x86_64 download
is that glibc desktop build (GLIBC ≤2.28, refs #839); aarch64 musl
(try page) and Android stay musl with the desktop feature off, and
the thin TUI build stays static musl with no GUI stack. Next on the [roadmap](docs/roadmap.md):
QuickJS mods move into the daemon core, a thin TUI face, and Pi
built-in — labelled roadmap, not shipped. UNVERIFIED: real desktop
run, Wayland/COSMIC, IME, Windows/macOS/Android desktop faces.

## Our own features beside upstream's

herdr-app is our upstream and compatibility is the goal, so shared
things are labelled shared — not claimed as ours. The rtui column is
what this terminal client adds. We do not run the herdr-app GUI, so
upstream GUI behaviour is **UNVERIFIED** unless a source in this repo
says otherwise (`docs/compat-test-report.md`, the
[user guide](docs/user-guide.md#our-own-features-beside-upstreams));
never read "no equivalent in in-repo upstream docs" as "upstream
can't". The same table lives in the user guide and in
`herdr-rtui --skill` (`skills/herdr-rtui/SKILL.md`); keep all three
in sync when a feature ships or changes (refs #595).

| Feature | upstream (herdr-app / hc) | rtui (ours) |
|---|---|---|
| Config/keys/themes | shared `settings.json`/`keys.json`/themes/layouts/mods format + settings mod (herdr-app GUI UNVERIFIED); font/sounds/zoom/telemetry keys have no cell equivalent (reported, not applied) | same format + rtui-extension keys (listed in the guide), ASCII icon/motion escape hatches, `/config` Settings\|Keys hub: scalar keys editable live + saved, Keys effective table read-only (#636) |
| JS mods | gpui-style mods, `main.js`; gallery `yes*` = code-compatible, GUI UNVERIFIED | `mod.js` (rename to install upstream) + host extensions: `herdr.bundle`, `herdr.username()` (#766), canvas/`svg()`/inline image regions, `flowchart()` cell node with host mouse pan (#690/#774), `wheel_up`/`wheel_down` areas (#774), typed `herdr.hc`/`herdr.exec`/`herdr.llmComplete`, `herdr.child` long-lived child sessions (refs #812: argv-only, LF-framed stdin/stdout for background agents/adapters, 4/mod, unload kills the process group), Pi built-in codemode proof `--codemode-proof` (fresh daemon QuickJS context, fake tools/provider only, refs #821) , Pi durable proof `--durable-proof` (vendored pi-durable subset in daemon QuickJS over host JSONL storage, fake provider/tools, kill/resume proof only, refs #846) |
| Input | prefix + hotkeys, `layout.switch` | modal TYPE/COMMAND/HANDOVER, `?ask`/`@`, `/commands`, Smart Esc, Alt layers, per-agent `◆` colour + `◎`/`◉` reach indicator + `reach read/send` verb (#525/#526/#457/#592/#606); no equivalent in in-repo upstream docs (GUI UNVERIFIED) |
| Layout | layout presets + switch | tab = pin + flagged layout (#631), space = machine + repo (worktree `↳` groups), partial/multi-stack layout-tree node with focused `prefix+c` + Stack all/Unstack toggle (#723), space stack, bookmarks, split follows visible pane to its tab, active-tab click/Alt+number restores its layout, leaving a pin lands on the pane's owning tab or main, main anchor unremovable/unrenamable, mod addressed close/select/pin resolves the owning tab, layout tree + expanded panes + restore tree persisted per layout/flagged tab (main session-only) + restart lands last active tab, inactive tab close keeps place, move/drag cannot break pins, space-stack exit uniform across tab/Alt/prefix/menu/mod paths, branch row as door (click/`j`/`k`+Enter stacks the worktree, `↳` folds only) + plain idle panes collapsed to `◆`/`○`/`!` summary counts (singular drops the number, count click expands in place, `sidebar_idle_panes: "show"` restores every row) (#768), tab-bar `+N` overflow + ≡ menu tab rows, divider mouse resize incl. beside a stack, provably-dead leaves auto-pruned from main/ordinary tabs + `?N unavailable · remove all` for flagged/pin-tab slots (#723/#497/#553/#556/#630/#639/#640/#641/#642/#643/#644/#645/#646/#300/#754) |
| Mouse | mod `.hover()`/`.cursor_pointer()` APIs (compat report) | clickable chrome, X-style hover/halo/tooltip, host button hover/pressed/active by default, bracket-free plain clickable words, right-click context menu per target (pane/tab/space/mod; program keeps right-click in TYPE body; upstream equivalent UNVERIFIED) (#301/#486/#571/#742/#780) |
| Graphics | GPUI `paint_path`, asset `image()` | kitty pixels (pane/mod/paint), inline SVG `<text>` system font + click regions, braille/glyph fallback (#456/#465/#567/#573), `flowchart()` terminal-cell boxes/edges (no graphics protocol, #690; drag/wheel pan, #774), causal-graph generic flow JSON import incl. `end` nodes + empty-nodes manifest (#625/#773), steps chips/strip + producer-marked current step (#778) |
| Sharing | hc machines; invite RPC unverified/unsent in guide | `hc-share://`/`hc-share-local://` pane invite, needs fork hc; cross-machine spawn stays on that machine (#472/#483); layout tab sharing Viewer+Participant, dev builds (#735/#832) |
| Diagnostics | `herdr-app check` runs mod `init()` | `--debug`/`--check`/`--snapshot`/`--list-mods`, DBG overlay, `--report-issue`, `--skill` |
| Pinned/dir/project mods | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | pinned mods (up to 4, badge, hidden-running, #557); dir mods badge on cd-in (#576); project mods in `.herdr-mods/` with trust prompt, `"primary": true` chooses the badge (#582/#598) |
| DeskDive applet | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | ours: pinned dock mod remote-controls a separate pinned DeskDive process over MCP, observe-only slice 1 (status dot colour-wins, discovery config→PATH→beside rtui, semantic-first observe, dashboard card; no actuation) (#796) |
| Desktop HUD (daemon) | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | ours: headless daemon HUD auto-on in glibc desktop builds (plain `--headless` / TUI-spawned daemon tries it; `--desktop` explicit-on, `--no-desktop` opt-out) shows rtui phase (COMMAND/HANDOVER/BLOCKED) on the vendored DeskDive HUD, dev x86_64 glibc (GLIBC ≤2.28) is the default dev download; daemon QuickJS mods get `herdr.desktop.*` observe/annotate/hud free, plan propose-only id+hash, act only after human approve exact id+hash (v1 steps annotate/hud/observe), thin/Android (musl, desktop feature off) named unavailable (#811/#820/#839); HUD Stop/pencil wired (#849): Stop = desktop runtime switch off with real release (HUD thread stops, overlay/display released, `desktop.*` named unavailable), way back via TUI menu / web card, remembered off, `--no-desktop` wins for the run, thin/Android switch disabled named; pencil Enter asks the focused space master `[ask · hud · space · human]`, Resume on BLOCKED re-checks hc |
| Headless protocol | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | `--headless` protocol v1 for frontends: 0600 Unix socket, JSON-lines `hello`/`snapshot` (machines/spaces/panes) + `focus`/`ask`/`send`/`handover`/`space`/`open-terminal` commands + universal mods `mods[]` badge/state/commands + `mod` open/panel declarative tree with live data + background ticker + async host requests + read-only pty snapshots + backend-served panel.html escape hatch + static universal verdict in picker/`--list-mods`/install review/`--check`/`mods[]` (no mod code runs, capped Compatible, reasons named) (#617/#620/#626/#673/#686/#770/#772); internal web dashboard (ours, #782): daemon brain + browser face on 127.0.0.1:47890 + token, Needs-you/Now/Spaces/Reports/System, publish-card/report/html + declared approve/choose callback, `"web": false` opts out; space pages (ours, #784): local space working-dir `pages/` at `/localhost/<slug>/`, dashboard Static pages grouped by space, token + jail, never auto-created; agent detail (ours, #786): Needs-you/Now rows link to `/localhost/agent/<slug>/` — status/space/machine/age/blocked reason, matched cards/reports, pages link, focus/ack + declared approve/choose only; per-space config (ours, #787): `<space>/.herdr/config.json` safe keys only (`color`, `web.pages`, `web.pages_dir` inside the space, `stack_default`, pinned installed mods) over global `settings.json`, nearest-ancestor discovery stopping at `$HOME`, no auto-create until first web save, dashboard Config Space tab editor with source badge + Reset per row, unknown/powerful keys ignored with a named warning (dashboard + `--check`), no env/command/code ever runs from this file; Config Global tab (slice 2) edits `settings.json` — prefix press-to-capture (plain keys + Ctrl+g lock refused by name, never saved), theme picker, `/config` scalar toggles — unknown keys preserved, invalid JSON never clobbered, source badge + Reset per row, applied live in connected TUIs (restart-labelled rows named); pinned-mods TUI dock apply is a named remainder (stored + validated only); agent available + ask (ours, #789): non-pane agents register/heartbeat by CLI (brain-stamped last-seen, stale after TTL, never guessed done) beside pane agents, and a space page `/localhost/<space>/` is the front door — agent widget (`/agent.js`, injected into space pages, drop-in/API for custom pages) asks the space master agent via the existing ask routing, answer in the page Q&A thread + dashboard card, no-agent/busy queues with named expiry, declared actions only, sandboxed published HTML read-only; markdown pages (ours, #790): every `pages/*.md` renders as a readable page (`?raw=1` exact file, dashboard Static pages lists `.md` too), GitHub-like hand-rolled subset (tables/task lists/anchors/TOC, no new dependency), local-first links/images (external images click-to-open, never auto-loaded), root `README.md` index fallback serving referenced files only (no dotfiles/`.git`), `pages/*.md` raw HTML is explicit publish like `pages/*.html` while root README/reports get a safe subset + strict CSP, card bodies inline markdown only; Show rtui (ours, #852): dashboard/agent-page button beside focus — focus.request moves the TUI to the pane in COMMAND, then the daemon raises that TUI's exact terminal window and switches workspace via in-process EWMH (DeskDive focus_window_by_id, no wmctrl, no synthetic click); the TUI registers pid + WINDOWID/DISPLAY/Wayland identity, ancestor-process window ownership must confirm the window (unverified WINDOWID refused; pid+start-time identity, DISPLAY required), and no-TUI/missing/ambiguous/desktop-off/Wayland outcomes are named, never a guessed window; launch-if-closed is a later slice; real MATE/RHEL 8 verdict UNVERIFIED; |
| UniView matrix | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | ours: UniView v1 component x face support matrix (TUI/Web/HUD/Android/VS Code/Guest), single source data feeding `herdr-rtui uniview [--json] [--live]`, web dashboard `/uniview/`, and the README/guide/`--skill` table with anti-drift test; Android column target unverified, `--live` names missing face capability declarations (none exist yet, drift not assessed) (#840/#853) |
| Gallery mods | herdr-app mods are the compat target; `convert-mod` audits porting | 41 bundled mods (40 runnable + converter fixture), each snapshotted in CI and labelled in `mods/README.md` for herdr-app support (yes = code-compatible, GUI unverified; no = rtui-only) |
| Headless protocol | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | `--headless` protocol v1 for frontends: 0600 Unix socket, JSON-lines `hello`/`snapshot` (machines/spaces/panes) + `focus`/`ask`/`send`/`handover`/`space`/`open-terminal` commands + universal mods `mods[]` badge/state/commands + `mod` open/panel declarative tree with live data + background ticker + async host requests + read-only pty snapshots + backend-served panel.html escape hatch + static universal verdict in picker/`--list-mods`/install review/`--check`/`mods[]` (no mod code runs, capped Compatible, reasons named) (#617/#620/#626/#673/#686/#770/#772); internal web dashboard (ours, #782): daemon brain + browser face on 127.0.0.1:47890 + token, Needs-you/Now/Spaces/Reports/System, publish-card/report/html + declared approve/choose callback, `"web": false` opts out; space pages (ours, #784): local space working-dir `pages/` at `/localhost/<slug>/`, dashboard Static pages grouped by space, token + jail, never auto-created; agent detail (ours, #786): Needs-you/Now rows link to `/localhost/agent/<slug>/` — status/space/machine/age/blocked reason, matched cards/reports, pages link, focus/ack + declared approve/choose only; per-space config (ours, #787 slice 1): `<space>/.herdr/config.json` safe keys only (`color`, `web.pages`, `web.pages_dir` inside the space, `stack_default`, pinned installed mods) over global `settings.json`, nearest-ancestor discovery stopping at `$HOME`, no auto-create until first web save, dashboard Config Space tab editor with source badge + Reset per row, unknown/powerful keys ignored with a named warning (dashboard + `--check`), no env/command/code ever runs from this file; Global tab is slice 2, pinned-mods TUI dock apply is a named remainder (stored + validated only); agent available + ask (ours, #789): non-pane agents register/heartbeat by CLI (brain-stamped last-seen, stale after TTL, never guessed done) beside pane agents, and a space page `/localhost/<space>/` is the front door — agent widget (`/agent.js`, injected into space pages, drop-in/API for custom pages) asks the space master agent via the existing ask routing, answer in the page Q&A thread + dashboard card, no-agent/busy queues with named expiry, declared actions only, sandboxed published HTML read-only; Plan page (ours, #794): mods publish plan items via `herdr.webPublish`/`webWaitAction`/`webAckAction` (or `publish-plan` CLI), brain renders `/plan` columns Needs you/Doing/Next/Blocked/Unsorted + space/provider filters, dashboard Needs-you + TUI strip count, declared open/refresh/approve/decline/choose one-click ack, replace-by-source, ttl stale named |
| Gallery mods | herdr-app mods are the compat target; `convert-mod` audits porting | 40 bundled mods (39 runnable + converter fixture), each snapshotted in CI and labelled in `mods/README.md` for herdr-app support (yes = code-compatible, GUI unverified; no = rtui-only) |

## Headless protocol (refs #617/#620/#626)

`herdr-rtui --headless` serves other frontends (the VS Code-family
extension in `vscode/` in this repo is the first; its `.vsix`
ships with the rtui release/dev assets at the matching version
(no marketplace); the TUI itself is not a protocol client) over an owner-only
(`0600`) Unix socket,
JSON-lines, same-machine only. Default socket:
`$XDG_RUNTIME_DIR/herdr-rtui/<session>.sock`, else
`${XDG_STATE_HOME:-~/.local/state}/herdr-rtui/<session>.sock`
(`--headless-socket <path>` overrides; `--session`/`--socket`
still choose the hc session/socket). It never auto-launches hc
and never serves demo data: with no hc answering it reports
`live:false` with empty machines/spaces/panes and picks hc up
when it appears. A live socket is never stolen; a stale one is
replaced. Ctrl-C/SIGTERM removes the socket file.

```jsonc
-> {"id":1,"type":"hello","version":1,"frontend":"vscode","capabilities":["snapshot","events"]}
<- {"id":1,"type":"hello","version":1,"capabilities":["snapshot","events","notify","focus","ask","send","handover","space","open-terminal","mods"],"read_only":false,"frontend":"vscode"}
-> {"id":2,"type":"snapshot"}
<- {"id":2,"type":"snapshot","version":1,"live":true,"source":"hc connected (...)",
    "machines":[{"id":"local","label":"local","status":"local","pane_status":null,"panes":1,"agents":0}],
    "spaces":[{"id":"local/dir:/home/u/proj","label":"~/proj","machine":"local","dir":"/home/u/proj","status":null,"panes":1}],
    "panes":[{"address":"t1","label":"shell","cwd":"/home/u/proj","status":null,
              "machine":"local","space":"local/dir:/home/u/proj","agent":null}],
    "handover":null,"frontend":{"name":"vscode","focus":null,"space":null}}
<- {"type":"event","event":"snapshot.invalidated"}   // re-request snapshot
<- {"type":"event","event":"notify","pane":"t2","status":"blocked","label":"claude"}
-> {"id":3,"type":"focus","pane":"t1"}
<- {"id":3,"type":"ok","verb":"focus","pane":"t1"}
```

Spaces are derived exactly like the TUI (machine + repo / exact
dir / legacy name). `agent` is `null` unless detection knows the
agent kind or hc reported a live reach lease into the pane
(`reach`: `reading`/`co-working`, `reach_actor`: reaching pane);
unknown stays `null`, never guessed. Commands (refs #626):
`focus` and `space` switch are per-frontend (each connection
has its own focus/space, echoed as `frontend` in its snapshot
reply); `ask` delivers `[ask · <frontend> · <space> · human]
<text>` to a pane or the space's master agent (no known agent
is an honest error); `send` delivers `text`/`file`/`selection`
payloads (file is a path reference, contents are never read
server-side); `handover` request/release is one writer across
frontends — sending to a pane handed over to someone else
errors naming the owner, ask is never blocked, disconnect
releases; `open-terminal` spawns a real terminal through hc.
**UniView** is the public name for the universal view: define a
mod view once, every face renders it — TUI, web, desktop HUD,
Android, VS Code, roam — with honest degrade where a face cannot
show a node. `UiNode` stays the internal protocol type name
(ours; no upstream compat break). From TUI/desktop to universal
mod: one declarative tree, many faces.

**UniView v1 support matrix** (ours, refs #840/#853): UniView
carries only the components human + AI need to work together —
needs-you, approve/choose, ask, status/badge, switch,
progress/step strip, link to detail — not detail info; detail
belongs on web pages/reports/mod pages, UniView carries the
decision + link. The same QuickJS mod runs on every supporting
face without recompile; unsupported components degrade by name
with a detail link, never faked. Review it from the product:
`herdr-rtui uniview` (readable table, `--ascii`/`--width <cols>`,
settings `"icons": "ascii"` respected), `herdr-rtui uniview
--json` (agents/scripts, schema `herdr-rtui/uniview-matrix`
version 1), `herdr-rtui uniview --live` (asks the daemon, never
spawns one; no daemon, or no face capability declarations yet,
is named honestly and the static locked table is still shown,
exit 0), or the web dashboard `/uniview/` page (same token
auth). One source data in code
(`crates/herdr-rtui/src/uniview.rs`) feeds the command, the web
page and this table; an anti-drift test fails if they disagree.
The Android column is the locked v1 target, unverified —
Android face UI has not landed, so it is not existing UI.
Face capability declarations in the daemon protocol do not
exist yet; `--live` names every face missing one and drift is
not assessed (not none) until that protocol slice lands.

<!-- uniview-matrix:begin generated from crates/herdr-rtui/src/uniview.rs (refs #853); do not hand-edit -->

| Component | TUI | Web | HUD | Android | VS Code | Guest |
|---|---|---|---|---|---|---|
| **Core - every face** | | | | | | |
| text / heading / badge (`text-heading-badge`) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| status (`status`) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| button / action (`button-action`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| switch (`switch`) | ✓ | ✓ | ~ | ✓ | ✓ | ~ |
| link to detail (`link`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| progress / step strip (`progress-step-strip`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| needs-you card (`needs-you`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| **Input - most faces** | | | | | | |
| ask / input (`ask-input`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| textarea (`textarea`) | ✓ | ✓ | — | ✓ | ✓ | ✓ |
| choose / picker (`choose-picker`) | ✓ | ✓ | — | ✓ | ✓ | ✓ |
| **Layout - simple only** | | | | | | |
| group / row / column (`group-row-column`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| short list (`short-list`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| **Face capability - not core UniView** | | | | | | |
| canvas / flowchart full (`canvas-flowchart-full`) | ✓ | ✓ | — | ~ | ~ | ~ |
| image / svg (`image-svg`) | ~ | ✓ | — | ✓ | ✓ | ~ |
| pty pane (`pty-pane`) | ✓ | ~ | — | ~ | ~ | ~ |
| panel.html (`panel-html`) | — | ✓ | — | ~ | ✓ | — |

`✓` native · `~` reduced · `—` named unavailable + detail link. HUD ask/input is ✎ editor only. Android: v1 target, unverified — Android face UI not landed. In `--json`, `verified: true` means a renderer/code path exists for that face in this build, not real-device verification (HUD/VS Code/guest rows still need real-device checks); `verified: false` means target only, no face UI yet.

<!-- uniview-matrix:end -->

Universal mods (refs #673): snapshot `mods[]` lists every
bundled/installed mod with `label`/`icon`/`ascii`, `badge`
(`"!"` only for broken/missing, else `null`, until a backend
panel instance runs it — then its live `setBadge` shows),
`state` (source, `pinned`, `pinned-active`, `dir-triggered`,
`panel`), and `commands` (`["open","panel"]` when openable);
`{"type":"mod","action":"open","mod":"<name>"}` opens it in a
new hc pane running rtui `--mod`. Declarative panel (slices
B1+B2): `{"action":"panel"}` returns the mod's own render tree —
the same tree the TUI dock paints as cells — as text/button/
input/image/group rows from one backend instance shared by
every frontend; `{"action":"panel-action","button":"<button>"}`
clicks it and `{"action":"panel-input","input":"<id>",
"value":"…"}` submits a field (`panel.changed` broadcasts).
Panel mods are fed live hc data (terminals/agents/files —
the same `HerdrData` the TUI dock gets; no global selection
headless, workdir follows the first pane, labelled) and
ticked in the background (250 ms while a panel runs, zero
idle cost with none), pushing `panel.changed` only on
actual tree/badge change — clocks and data boards stay
live without clicks (refs #686 slice 0). Async host
requests (`herdr.hc`/`exec`/`llmComplete`/`worktree`/
`bundle`) run in the panel on the same bounded
dispatcher + executors as the TUI dock — typed hc
allowlist, argv-only exec (no shell), llm key from
`api_key_env` name only (never in mod JS/wire),
worktree allowlist, same timeouts/caps, per-mod
in-flight cap 4 — delivered backend-side, then
`panel.changed` pushes the new tree; no live hc
rejects by name (refs #686 async slice).
Project mods
(refs #686): `.herdr-mods/` discovered from live pane cwds
joins `mods[]` with `source:"project"`, `trust`
(trusted/untrusted/denied/changed) and `dir`; commands only
when trusted, entry path withheld before trust, every mod
verb revalidates hash+trust, trust itself stays a TUI
decision (no frontend prompt).
Images travel as capped data URIs (svg sanitized, raster
magic-sniffed; oversize/unknown stays honest `unsupported`).
Canvas shapes travel validated (512 shapes / 8192 points
cap, over cap honest `unsupported` naming counts;
paint-clock/example-canvas/gameboy render as inline SVG
in the webview, refs #686). `pty_pane` nodes travel as
read-only text snapshots (tail lines capped, escapes
stripped, headless read-polls only terminals an open panel
shows; no typing in the panel — open the terminal). A mod may
declare `panel.html` (sidecar `herdr.universal.json`, mod.json
`universal`, or legacy `"panel": "panel.html"`): the backend
serves it once on panel open (`panel_html {html,label,hash}`,
in-mod-dir only, 256 KiB cap, project-trust gated; refused
html falls back to the declarative tree with a named refusal),
the extension renders it in a sandboxed iframe and pushes
snapshots in without rebuilding it on ticks; no declarative
fallback = Partial (webview-only) label (refs #770;
desktop VS Code GUI / Android WebView / herdr-app GUI
UNVERIFIED). Every mod also carries a static universal
verdict (refs #772): source scan only, no mod code runs,
labelled static and capped at Compatible (never Full),
reasons named — `uni:Compatible`/`uni:Partial`/`uni:—`
in the TUI picker and `--list-mods`, verdict + reasons in
the `--install-mod` review (before validation executes
the candidate) and `--check`, `verdict
{rtui,webview,universal,scope:"static",reasons}` in
headless `mods[]`, and the VS Code Mods tree
description/tooltip. panel.html without a declarative
fallback caps webview/universal Partial; a broken
manifest or missing entry is no verdict plus the error
named; project mods verdict from the static read before
trust, with trust shown first and still gating runs. Unknown mod/command/button/input errors. The VS Code extension renders a
Mods view + panel webview; no mod logic lives in the client.
Try `mods/example-panel`.
Replies are `{"type":"ok","verb":...}` or a named
`{"type":"error",...}`; unknown fields are ignored, unknown
verbs error, malformed JSON errors without closing the
connection. Full reference: user guide, Headless protocol.
Windows
named pipe and any remote exposure are later and UNVERIFIED;
the socket is not a network service. Try it against a running
hc: `herdr-rtui --headless` in one terminal, then
`python3 scripts/headless-test-client.py` in another.

## Sharing a pane (refs #472)

Share one pane with one guest, enforced in hc (fork), not by
hiding UI: `≡` menu → **share pane** — mode `view|pointer`,
ttl `15m|1h|8h` (default 1h), route `local|LAN|tailnet`, guest
label. The result dialog shows the QR and the full invite
link text side by side (wrapped, never truncated; stacked
link-first on narrow terminals, `j`/`k`/wheel scrolls),
shown once — `c` or click copies the exact invite; it is
a secret, send it privately. The merged top row (split: pane header) shows
`↗ guest·mode·remaining`; `≡` → **shares (n)** lists live
shares (`x` revoke — guests cut at once, `e` extend 1h
before expiry, `p` host-pointer opt-in, default off;
`"share_host_pointer": true` starts it on). Expired shares
are dead forever; create a new one.

Join: `≡` → **join shared pane**, paste the invite. LAN
invites (`hc-share://…`) pin the certificate fingerprint
from the invite — verified in the TLS handshake before the
token is sent. The guest sees a banner (`👁 mode · pane ·
countdown`), the host grid letterboxed, and coloured
pointer presence (cursor+label, ping on click, drag
highlight) in pointer mode only; view mode sends nothing.
Guest typing/paste is never sent to the host program.
Local invites (`hc-share-local://…`) work on the same
machine. Tailnet route (refs #600) names this machine's
system-Tailscale `100.x` address in the invite (same
transport/policy; embedded tsnet is a later opt-in
provider); if Tailscale is not up the create refuses
honestly instead of issuing a LAN invite. UNVERIFIED:
real second device/LAN/tailnet, Android guest.

Troubleshooting (refs #483): sharing needs the fork hc. If
the connected hc server is an old/official build, rtui
checks `hello` features before create/list/revoke/extend
and says so honestly instead of `unknown method`:
migrate with `./herdr-core server restart` beside
herdr-rtui (terminals keep running via holder), then
verify `./herdr-core share ls` and share again.

## Sharing a tab/layout (refs #735)

Layout tab sharing is in dev builds (not a formal
release yet). A headless daemon hosts one shared
tab (the layout tree: splits, stacks, float); guests join
in rtui as Viewer (point only) or Participant (refs #832):
mark pane points, `?ask` their own bound agent (never the
owner's; the owner cannot read or answer it), and invoke
declared mod actions the daemon checks by descriptor
role/effect/confirm before host QuickJS dispatch. Typing
is never sent to host panes; Editor HANDOVER and desktop
access are later slices, refused by name today.

Host (daemon): `herdr-rtui --tab-share-daemon` (owner and
guest sockets are separate; `--tab-share-listen <addr>`
additionally serves LAN/tailnet guests over TLS 1.3 —
private/tailnet/loopback addresses only, public refused,
certificate fingerprint pinned in the invite). Owner verbs
create/update/revoke shares and mint guests (1h default,
per-guest token shown once, hash-only storage, individual
revoke). Named-member invites can require host accept
before any snapshot is served. Included mods relay their
declarative panel as guest footer text; private mods are
excluded unless the host explicitly includes them with a
warning; mod code never runs guest-side.

Guest: `herdr-rtui --join-tab-file <invite-file> --watch`
(or `--join-tab-env <var>`; token off argv). `q`/`Esc`
leaves, mouse move points, stale state is labelled when
the connection drops. Participant keys: `?` private ?ask
draft (local until Enter), `m`/click mark, `M` clear
marks, `1`-`9` declared mod actions (confirm asks y/n).
Revoke/expiry clears the guest cache and shows
access-ended. Mod panels relay as declarative UiNode
trees (stable node id, semantic tone, action descriptor
`{id,label,role,effect,confirm}`); canvas/pty/image/
flowchart/input degrade by name on the text-grid face.
The guest view is a character grid for now — styled
grid/cursor and full panel-tree rendering are later
slices.

UNVERIFIED: real second device on LAN/tailnet, Android
guest, Windows daemon, browser guest, idle-CPU and
4 panes × 5 guests measure. Shares are memory-only and
end when the daemon restarts.
UNVERIFIED: old-official -> fork `server restart`
migration on a real machine.

## Layout

```
crates/ratatui-shell/   declarative UiNode tree -> Ratatui cells,
                        QuickJS mod loader (quickjs-jit + stdlib, same revs as herdr-app), hot reload
crates/herdr-rtui/      the binary: sidebar + terminal + optional mod dock,
                        hc socket adapter with demo fallback
crates/convert-mod/     herdr-app mod -> ratatui-shell mod converter
                        + supported/converted/approximated/not-supported report
mods/example/mod.js     real-JS example mod (import style)
mods/example-imports/   relative-import example (mod.js + helper.js)
mods/example-async/     async mod: clock + counter (render function
                        + setInterval)
mods/example-json/      JSON-tree mod (no-JS-engine builds)
mods/example-compat/    herdr-app-style mod (View class, fluent
                        gpui chains) running via the compat layer
mods/example-convert/   converter fixture (mixed supported /
                        approximated / not-supported APIs)
mods/legacy-hotkeys/    legacy herdr prefix hotkeys as a mod
config.example.json     example settings.json (herdr-app format
                        + rtui keys)
keys.example.json       example keys.json (herdr-app format)
.github/workflows/test.yml  CI: build + unit tests + --check smoke,
                        both default and --no-default-features
.github/workflows/snapshot.yml  CI: --snapshot text frame +
                        asciinema recording of the TUI, uploaded
                        as the herdr-rtui-snapshot artifact
```

## Build & run

Needs a Rust toolchain; the default build also needs a C compiler
(gcc/clang) because quickjs-jit compiles QuickJS.

```sh
cargo run -p herdr-rtui              # TUI: COMMAND start, i/Enter TYPE, Ctrl+B q quit
cargo run -p herdr-rtui -- --check   # no TTY: probe hc, load mod, print tree
cargo run -p herdr-rtui -- --snapshot --demo  # one frame as plain text
cargo run -p herdr-rtui -- --demo    # force demo sidebar data
cargo run -p herdr-rtui -- --mod mods/example-json/mod.js
cargo run -p herdr-rtui -- --mod mods/example-imports/mod.js
cargo run -p herdr-rtui -- --mod mods/example-async/mod.js
cargo run -p herdr-rtui -- --mod mods/example-compat/mod.js
cargo run -p convert-mod -- mods/example-convert/input.js -o /tmp/converted.js
cargo run -p herdr-rtui -- --mod mods/legacy-hotkeys/mod.js  # ctrl+b prefix keys
cargo test
```

### Install via npm (easiest)

Real terminals need **herdr-core (`hc`)** — herdr-rtui is a
frontend of herdr-core. Linux/macOS/Windows archives and npm installs
bundle a pinned herdr-core beside herdr-rtui, so just run it:
it auto-launches `hc` + a shell. On Linux the bundled core is
our fork ([jshawnwang/herdr-core](https://github.com/jshawnwang/herdr-core),
pinned per commit), so fork features — pane sharing, Tailscale
machine routes — work out of the archive; macOS bundles the
official core (the fork has no macOS build yet), so those
features need your own fork `hc` there. A user-installed
`hc`/`herdr-core` on `PATH` still wins over the bundled one. No `--demo` — that flag
forces fake demo data.

```sh
npm install -g herdr-rtui   # downloads + SHA-256-verifies the binary for your platform
herdr-rtui                  # real: auto-launches bundled hc
herdr-rtui --check          # diagnose: hc found? socket? next steps?
herdr-rtui --debug          # full hc discovery/auto-launch trace
# preview only, no hc needed (fake data, labelled demo):
npx herdr-rtui --demo
```

Supported via npm: Linux x86_64 (glibc; musl/Alpine/old glibc:
`HERDR_RTUI_TARGET=x86_64-unknown-linux-musl npm install -g herdr-rtui`),
macOS Apple Silicon + Intel, Windows x86_64. `convert-mod` is
installed too. Update with `npm update -g herdr-rtui`, remove with
`npm uninstall -g herdr-rtui`. Termux/Android is not via npm —
see the archive/native options below.

### Downloads

Prebuilt archives on the
[releases page](https://github.com/jshawnwang/herdr-rtui/releases)
(each contains `herdr-rtui`, `convert-mod`, README, CHANGELOG,
and `mods/`; verify with `SHA256SUMS.txt`):

| Platform | Archive |
| --- | --- |
| Linux x86_64 (glibc) | `herdr-rtui-<tag>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux x86_64 (musl, static) | `herdr-rtui-<tag>-x86_64-unknown-linux-musl.tar.gz` |
| macOS Apple Silicon | `herdr-rtui-<tag>-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `herdr-rtui-<tag>-x86_64-apple-darwin.tar.gz` |
| Windows x86_64 | `herdr-rtui-<tag>-x86_64-pc-windows-msvc.zip` or `herdr-rtui-<tag>-x86_64-pc-windows-msvc.tar.gz` (same contents — pick either) |
| Android arm64 (Termux) | `herdr-rtui-<tag>-aarch64-linux-android.tar.gz` |
| VS Code extension | `herdr-rtui-<version>.vsix` (version matches the release; `code --install-extension`) |

Dev build (Linux x86_64 glibc desktop default, GLIBC ≤2.28,
desktop feature built in + HUD auto-on, refs #839; rebuilt on
every merge to `main`, rolling `dev` prerelease — not the stable
release, no GitHub login needed). aarch64 musl (try page) and
Windows dev assets ride along; Android stays musl-based with the
desktop feature off and no dev APK:

```sh
wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz
wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/herdr-rtui-0.2.16.vsix
wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt
tar xzf herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz
./herdr-rtui-v*/herdr-rtui --version   # e.g. herdr-rtui 0.2.16-prNNN-MMDDHHMM
```

Version ordering is `0.2.16` > `0.2.16-prNNN` > `0.2.15`: the hyphen
makes the dev stamp a semver prerelease of the next patch (`0.2.16`),
so it sorts after the last release (`0.2.15`) and before `0.2.16` itself.
A tilde (`0.2.16~prNNN`) is Debian-style ordering, not semver, and a dot
form would sort after `0.2.15`, so neither is used.

Platform notes, honestly: macOS talks to `hc` over the same Unix
socket as Linux. Windows bundles fork herdr-core.exe + ConPTY
(refs #677) and talks to it via `hc connect` stdio (hc dials its named pipe)
`\\.\pipe\herdr-core-<user>-<session>.sock` — RPC, events,
attach, and auto-launch (`herdr-core.exe server start` + first
shell) included (refs #719), CI-smoked against the bundled
core. Real-Windows-device run is still UNVERIFIED; until that
evidence lands, treat Windows live mode as unproven on real
hardware — mods, config, and the converter all work. Config home on Windows is
`%USERPROFILE%\.config\herdr-app` / `herdr-rtui`, matching
herdr-app's `~/.config` layout on every OS. Termux (Android
arm64) is Unix, so config homes, mods, mouse/touch clicks, and
the `hc` Unix socket all work the same way; the Android archive
is cross-built with the NDK (bionic, API 24+) and ships from
v0.2.0. The prebuilt Termux archive is the no-QuickJS (JSON-mod) build; for full JS mods build natively in Termux
instead (also the fallback if the archive does not run on your
device):

```sh
pkg install git
git clone https://github.com/jshawnwang/herdr-rtui
cd herdr-rtui
sh scripts/install-termux.sh   # pkg rust+clang, build, install to $PREFIX/bin
herdr-rtui --demo
```

Small phone screen: set `"sidebar_width": 16` (default 17) and
`"border_style": "none"` in `~/.config/herdr-rtui/settings.json`
for more room. See the user guide's Termux section for touch,
OSC 52 copy, and reaching `hc` over SSH.

Compiler-free / smallest build (JSON-tree mods only):

```sh
cargo build --no-default-features -p herdr-rtui
./target/debug/herdr-rtui --check --mod mods/example-json/mod.js
```

Edit the mod file while the TUI runs — it hot-reloads on save
(mtime polling every 250 ms tick; files the mod imports are
watched too; last good tree is kept on error, and the status bar
shows reload count / last error).

### On headless / no-GPU machines

- Character cells only, so no GPU / Mesa / Vulkan / font stack.
- Deps are deliberately light: ratatui, crossterm, serde/serde_json,
  rquickjs (optional). Edition 2021.
- If a C compiler is awkward, use `--no-default-features`
  and JSON-tree mods until QuickJS is worth it.
- First run: `./target/debug/herdr-rtui --check` — if hc is
  running it should say `hc connected (<socket>)` and list real
  terminals; if it says `demo data (...)`, the reason is in brackets.

## Mods

A mod is a real ES module default-exporting a tree — or a
render function, for async/stateful mods (see Async mods below).
Import style, herdr-app fashion:

```js
import { terminals, machines, source, live } from "herdr";
import { v_flex, text, table, button } from "ratatui-shell";
import { helper } from "./helper.js"; // relative to the mod file

const rows = terminals().map(t => [t.label, t.detail]);
export default v_flex([
  text(live() ? "live" : "demo: " + source()),
  table([["terminal", "detail"], ...rows]),
  button("Refresh", "refresh"),
], { gap: 1 });
```

Virtual modules provided by the host:

- `"herdr"` — `terminals` / `machines` / `source` / `live` /
  `selected` / `focused` named exports, plus a default export
  object with the same. They read the host's current herdr-core
  snapshot, refreshed on load, hot reload, selection/focus
  changes, output polls, and refresh (key `r` or clicking a
  `refresh` button): `terminals()` returns
  `[{label, detail, address, output}, ...]` (`output` = recent
  output lines), `selected()` is the sidebar-selected terminal
  address, `focused()` whether its pane has keyboard focus,
  `source()` is a string, and `live()` says whether the data is
  live or clearly-labelled demo. Static-tree mods are
  re-evaluated in a fresh QuickJS runtime on refresh, so their
  tree never caches a stale snapshot; render-function mods keep
  their runtime (state/timers) and just see the new snapshot.
- `"ratatui-shell"` — the builders (`v_flex`, `h_flex`, `div`,
  `text`, `paragraph`, `button`, `list`, `table`, `pty_pane`,
  `canvas`, `flowchart`) as named exports,
  plus a default export object with all of them.
- `"gpui-kit"`, `"gpui-base"`, and `"gpui"` — herdr-app compat
  aliases: fluent builders, `View`, `cx`, gpui-base components
  (`Button.new(id)`, `TextView`, …). See the compat section.

Relative imports (`./helper.js`, `../shared.js`) resolve from the
importing file's directory; only `.js` / `.mjs` files load (an
extensionless specifier tries `.js`, then `.mjs`). Imported files
are watched, so editing a helper hot-reloads the mod. Any other
bare specifier is a load error naming the module; unknown module,
missing file, and syntax errors all keep the last good tree and
show in the status bar / `--check` output. See
`mods/example-imports/` for a relative-import example.

Backwards compatible: the builder globals and the `herdr` global
are still injected, so pre-import mods keep working, and a plain
JSON object as the default export also works — that JSON-tree form
is the only one supported in `--no-default-features` builds,
where imports report that they need the quickjs feature. Buttons
record hitboxes while rendering; clicking one dispatches its
`on_click` action — the host handles `refresh`, `close` (close
this mod only, program keeps running), `quit`, and
`report_issue` (copy + open the prefilled issue URL),
fluent `.on_click(fn)` handlers registered by the mod run with
`(event, cx)` (`cx.close()` closes the mod, `cx.quit()` quits
the TUI, both gesture-bound), and keyboard `r`/`q` keep working.
Bundled mod buttons say `Close`, not Quit — `Ctrl+B q` quits.

Nodes: `v_flex`, `h_flex`, `div`, `text`, `paragraph`, `button`,
`list`, `table`, `pty_pane`, `canvas`, `flowchart`. `gap`/`padding`
are cells, not pixels. Unknown node types render as a visible
placeholder instead of crashing. `flowchart(nodes, edges)` is an
rtui extension (refs #690): declarative nodes
(`{id, label, summary, status, decision, monitor, selected, current,
action}`) + edges (`{from, to, label}`) painted by the host as
layered terminal-cell boxes with orthogonal edges — no graphics
protocol, click a box to dispatch its action, the viewport
scrolls/pans so the selected node stays visible (wide layers
pan, never overlap). Mouse pan is host-owned (refs #774):
drag pans both axes (drag from a box pans, release within
1 cell still clicks it), wheel scrolls, Shift+wheel pans
sideways, double-click empty graph resets to the selection,
pan clamps at the bounds, and a selection change outside
the manual view resyncs to follow. Any node may also name
`wheel_up`/`wheel_down` mod actions for wheel notches over
its area (e.g. a step list scrolling itself). `canvas(shapes, {height})` is an rtui
extension (not herdr-app API): line/circle/rect/points in
normalized 0..1 coords (y down), per-shape `fg`; see
`mods/example-canvas/`. GPUI `PathBuilder` + `paint_path`
(herdr-app vector art) auto-route onto the same canvas:
uniform-scale letterbox, fill + stroke, gradients degrade
to their first color; convert-mod reports the limits; see
`mods/example-paint/` and `mods/paint-clock/` (kitty-pixel
clock in kitty terminals, braille fallback otherwise;
herdr-app install not verified — see its header). Canvas
backend is auto (refs #513): kitty true pixels when the
outer terminal answered the kitty probe, braille otherwise,
same cells either way. Which to
use: `paint_path` is the
convenient path (upstream-shaped, herdr-app mods port
unchanged); `canvas()` is the beautiful path (declarative
per-shape color, aspect-corrected circles, predictable
height/title, finer control in cells) — new hr-native mods
wanting beauty/control prefer `canvas()`.

### gpui-shell compatibility (herdr-app mods)

A mod written herdr-app style runs here, within honest limits.
Verified against herdrdev/herdr-app master `api/herdr.d.ts`
(564 lines), `api/gpui-kit.d.ts` (gpui-shell 0.7.1 declarations,
~22k lines: `div()`/`v_flex()`/`h_flex()` fluent `NativeElement`
chains, `.child(string)` text, abstract `View` with
`init(props, cx)` / `render(cx)`, `cx.notify()` / `cx.spawn` /
`cx.timer` / `cx.sleep`), and a shipped mod
(`defaults/mods/toast/main.js`). See `mods/example-compat/`:

```js
import { View, div } from "gpui-kit";
import { v_flex, Button } from "gpui-base";
import { agents, theme, platform } from "herdr";

export default class M extends View {
  init(props, cx) { this.clicks = 0; }
  render(cx) {
    const t = theme();
    return v_flex().p(16).gap(12).bg(t.background)
      .child(div().font_semibold().child("agents: " + agents().length))
      .child(Button.new("count").px(12).rounded(6)
        .hover((s) => s.bg(t.hover))
        .on_click((_e, cx) => { this.clicks++; cx.notify(); })
        .child("Count"));
  }
}
```

What works: fluent chains (`.child` / `.children` / `.when` /
`.map`), string children, `View` subclass default export
(instantiated once, `init` once, `render(cx)` per re-render),
`cx.notify()` re-render, `cx.spawn` / `cx.timer` / `cx.sleep`
on the host tick, `.on_click(fn)` dispatched by mouse click,
gpui-base components approximated (`Button`/`Link`/`Checkbox`/
`Switch`/`Tab` as buttons, `Tabs` as a row, `TextView` as a
paragraph), gpui `list(id, count, get_key, render)` rendered
eagerly, `image()`/`svg()` as compact glyphs (◆/▦, never
the long path; a Button's text children all join its label).

Pixel→cell mapping: lengths are pixels in gpui, cells here —
`gap`/`p`/`px`/`pl`/`pr` map at ~8 px per cell (positive
lengths at least 1), `py`/`pt`/`pb` at most 1 row, tailwind
suffixes (`gap_2` = 8 px) likewise; `w`/`h`/`size` become flex
weights, `flex_1` is weight 3; `bg`/`text_color` hex colors
apply to cells; `font_semibold` and up, and `text_size` ≥ 16,
are bold, `text_size` ≤ 11 and light weights are dim;
`border` draws a cell border box. Alignment
(`items_*` / `justify_*`), margins, min/max sizes are ignored.

Unknown style methods are no-ops returning the element (Proxy),
so a herdr-app mod degrades instead of crashing — shadows,
absolute positioning, mouse-move /
key / scroll handlers are all in that bucket. That silence is
exactly what `convert-mod` exists to audit (below).

`herdr` compat mappings: `agents()` is derived from terminals
(status parsed from the snapshot; pane/space/tab synthesized),
`spaces()` is one synthetic space with terminals as tabs,
`panes()` is derived from terminals (cwd from the record when
present, branch null),
`props()` is `{}`, `theme()` is a fixed rtui palette with the
same token names, `platform()` returns `"rtui"` so a mod can
branch, `shared`/`setShared` are in-memory only. Differences
to know: rtui `focused()` is a bool (pane keyboard focus),
herdr-app's returns an object|null; `machines()` entries carry
both rtui (`label`/`detail`) and herdr-app (`name`/`layout`)
fields. File/git access is read-only and bounded:
`workdir()` / `files()` / `readFile()` / `gitStatus()` /
`gitDiff()` operate on the selected terminal's working
directory (labelled process-cwd fallback; demo fixture in
`--demo`), paths guarded to the workdir/config homes, reads
capped at 64 KiB — see `mods/files-diff/`. Compat
`readTextFile` resolves through the same guard.
`herdr.home()` returns the user's home directory (upstream
shape; `"/"` when none is known) — the real value in live,
demo, `--check` and `--snapshot` alike, since it is pure
information with no side effect. Beside it,
`herdr.username()` (rtui extension, refs #766; upstream
`api/herdr.d.ts` has `home()` only) returns the bare OS
account name from the OS account database — never
`$USER`/`%USERNAME%` env, no Windows `DOMAIN\` prefix —
real in live, demo, `--check`, `--snapshot` and headless
`--run-mod` alike; `""` when the account is unknown.
`herdr.hc(args[])` is the upstream form: it execs the
discovered hc binary exactly like herdr-app — cwd = home,
30 s, 8 MiB per stream (excess dropped), nonzero exit
resolves as `code` in `{code, stdout, stderr}`, rejects
only when hc cannot start or times out; every command/flag
passes through (`machine ls`, `network status`, `label`,
`--on`, …). `--check` runs it for real like upstream
(`herdr.checking()` is true there); demo/`--snapshot`
reject clearly. The typed form
`herdr.hc(method, params, {timeoutMs})` stays as an rtui
extension — allowlisted `terminal.run` / `terminal.wait` /
`terminal.read` / `terminal.list` only, per-method timeout
caps, 256 KiB result cap, bounded dispatcher; it rejects
in demo/`--check`/`--snapshot` and for any other method.
`herdr.run(name, args)` dispatches upstream commands
(37 of 82 mapped; table in docs/mod-compat.md): known-command
arg validation throws synchronously like upstream, dispatch is
async (any context, max 16 pending) and failures surface as
status/toast — never fake success. Unsupported/unknown
commands toast honestly. `herdr.commands()` lists the
supported subset; `run("refresh")` is an rtui extension.
Addressed `tab.close`/`pane.close`/`tab.select`/`terminal.pin`
resolve the target pane's owning tab or refuse honestly —
never the active tab by accident; close is view-only (the
terminal keeps running, `terminal.kill` kills), pinning does
not switch tabs, and `space.select` by id leaves a pin tab
like the index route (refs #641).
Visual approximations: `.rounded*()` draws ╭╮╰╯ border corners
(per-corner variants; borderless cards unchanged, no invented
border; flush-shared corners stay frame junctions), `.opacity(x)` blends fg toward bg/backdrop with a dim
fallback and multiplies down the subtree, `.hover(|s| ...)`
captures the style closure and paints it pointer-over
(innermost wins), `.cursor_pointer()` paints the host hover
highlight pointer-over (no OS cursor shape in cells). Mod buttons get click
feedback from the host by default (refs #571): hover paints
the selection highlight + underline, pressed paints reversed
while held plus a brief flash after a landed click
(`"motion": false` = held highlight only, no flash), and a
mod-marked active button (`button(label, action, {active:
true})`, or fluent `.selected(true)` / `.active(true)`) stays
accent-highlighted at rest — panel/toggle state the host never
guesses from the last click. `.active(|s| ...)` captures a
custom pressed style like `.hover(|s| ...)`; disabled buttons
get no hover/pressed paint. Paint is label-extent colour only,
layout never shifts, keyboard path unchanged. Bracket-free clickable words (refs #742, rtui
extension): `button("dm", fn, {plain: true})` or fluent
`.plain()` (also `div().child("dm").on_click(fn).plain()`,
either order; JSON `"plain": true`) renders the label only —
no `[ ]` chrome — accent at rest (mod `fg` wins), same
hover/pressed/active paint and click dispatch, intrinsic
width in `h_flex` so `dm · pair · details` stays one compact
line (separator `text(" · ", {weight: 0})`). Default buttons
keep `[ label ]` unchanged.
Mods are trusted code, not sandboxed — same as upstream.
`herdr.worktree(action, params, {timeoutMs})` is the same
shape for worktrees — `create` / `list` / `remove` /
`collect` only, repo host-derived from the selected
terminal's cwd. Agent-made helpers take `params.name`:
path `<worktrees.directory>/<repo-slug>-<hash8>/agent/<name>`,
branch `agent/<name>`, provenance marker in the gitdir
(creator decides lifetime, refs #553; plain
`git worktree add` = unknown provenance, treated
human-made, never auto-removed). The older job/worker form
still works. `/helper <name>` in COMMAND creates one and
spawns a helper agent (master's program, labelled
`helper-<name>`, never master). Removal is guarded:
confirm-gated (`ask` default), dirty or uncollected
commits keep + warn until collect records the head,
explicit force overrides, branch deletion `git branch -d`
only, prune dry-run only; collect returns capped
summaries, never patch text; it rejects in
demo/`--check`/`--snapshot` like `hc`.
`herdr.llmComplete(params, {timeoutMs})` is the typed LLM
binding: configured provider/model only (herdr-cm config
`~/.config/herdr-cm/config.toml`, `models.allow` enforced),
OpenAI-compatible / Anthropic / explicit `mock`, keys
host-side via `api_key_env` (never in mod JS), host budgets
(calls/tokens/cost/concurrency), structured `value` +
usage/cost, demo/no-key clear reject, non-streaming (#222).
No generic fetch: the only download primitive is the typed
`herdr.bundle(action, params, {timeoutMs})` host op (refs
#537, rtui extension — upstream has no equivalent, so mods
using it do not run unmodified upstream), which lets a
trusted mod self-upgrade a local bundle directory with no
external runtime and no `curl`/`tar`/`sha256sum` programs:
`fetch` (https only, http only on loopback for tests/local
mirror; size cap default 256 MiB, sha256 verify, proxy env honoured
(`HTTPS_PROXY`/`NO_PROXY`, loopback bypass), cached
when the on-disk artifact already matches), `sha256`,
`extract` (`tar.gz` with a path jail — absolute/`..`/link
entries refuse, exec bits kept), `read`/`write` (atomic),
`stat`/`list`/`mkdir`/`copy`/`rename`/`remove`, `flip`
(staging → current, old current → previous, restore on
failure), `swap` (rollback) and `chmod`. Every path is
relative to the absolute bundle `params.root` and jailed
to it (symlink escapes refuse); unknown actions/params
reject, failures are named `herdr.bundle: <action>: ...`,
ops serialise process-wide, and demo/`--check`/`--snapshot`
reject without touching network or disk. Components come
from the mod's own config — nothing is hardcoded.
Headless lifecycle: `herdr-rtui --run-mod <path> -- <args>`
(no TTY/hc/demo) calls `globalThis.herdrCliMain(args)` and
pumps `herdr.bundle` + `herdr.exec` live (`herdr.hc`/
worktree/llmComplete reject named headless); it prints the
returned `{code, output}` and exits with that code (throw
= 1, missing entry = 2), so a bundle launcher needs no
external runtime for doctor/upgrade/rollback/uninstall.
`herdr.exec(command, args?, {cwd?, on?,
timeout?})` is the upstream-shaped program runner (#353):
argv only (no host shell interpolation), real user
environment, resolves `{code, stdout, stderr, truncated}`
including non-zero exits, rejects when it cannot start;
default cwd is the selected terminal's working directory,
`timeout` ms defaults to 30 s and clamps at 600 s (process
group killed on Unix), output caps at 8 MiB per stream with
`truncated` flagging excess, stdin closed, max 4 concurrent.
`options.on` rejects as unverified (#71); demo/`--check`/
`--snapshot` reject and never spawn. An installed mod is
trusted code: `exec` runs with your environment and
permissions, like upstream — only install mods you trust.
`child_process` stays unsupported. `herdr.notify({title, body})` queues without a gesture and
shows in the status bar with bell/OSC 9, rate-limited and
coalesced (1 per 2 s). Generic `run` stays denied.
Other host APIs with no rtui equivalent — file pickers,
`writeTextFile`, `nextCommand`, `watchFolder`,
`terminalRows` — throw a clear "not supported in
herdr-rtui" error if called, never silently pretend.

Mod overlays (#192, upstream `openOverlay` semantics): a mod can
float above the panes as a dialog (centered, dims, Esc closes), a
popup (at the pointer or top, Esc/click-beside closes), or a
window (non-modal, drag its title bar, × closes, never steals the
keyboard). Declare `place:"none"` + `overlay:{kind,key,keep}` in
`mod.json` (braille-clock is a kept window: picker or explicit
`--mod` opens it floating, position remembered, reopens next
start), or call `openOverlay({mod, kind, props})` from a
click/hotkey handler — gesture-bound like `copyText` (#121); the
overlay mod reads `props()` (spec props + `overlay` id) and
closes itself with `closeOverlay(props().overlay)`. Sizes are px
(~8px/cell) or ≤1 = share of the frame; small terminals clamp.
Layout-block overlays are not supported yet and throw clearly.

### convert-mod: audit a herdr-app mod

```sh
cargo run -p convert-mod -- path/to/herdr-app-mod.js -o converted.js
cargo run -p convert-mod -- path/to/mod.js --json --report report.json
```

The report lists four groups — **Supported**, **Converted**
(gpui imports rewritten to `"ratatui-shell"`), **Approximated**
(pixel→cell styles, synthesized agents/spaces, …), and
**Not supported** — each finding with line numbers and a
suggested replacement where one exists. Nothing is silently
dropped: unsupported chain links are removed and unsupported
statements commented out, both marked `TODO(convert-mod)`, so
the converted file still loads (`--check` it). Exit code: `0`
nothing unsupported, `2` unsupported findings present, `1`
usage/IO error. It is a line-based scanner (imports, fluent
method calls, known `herdr`/`cx` calls), not a full JS parser —
unknown methods are listed as not supported because the runtime
no-ops them. Try it on `mods/example-convert/input.js` (a
fixture with findings in every group; exit 2) or on
`mods/example-compat/mod.js`.

Tested against the real thing: all 24 mods shipped in
herdr-app's `defaults/mods/` load and snapshot in rtui, and
their converted outputs load too — matrix, top unsupported
APIs, and gallery/layout notes in
[docs/mod-compat.md](docs/mod-compat.md) (generated inventory +
golden shipped mods); the 2026-12-11 matrix is historical in
[docs/compat-test-report.md](docs/compat-test-report.md).

### Async mods

Export a render *function* instead of a tree, and the host keeps
the mod's QuickJS runtime alive — module state and timers
survive host refreshes, and `render()` is re-called when a timer
fires, promise jobs settle, or herdr data changes:

```js
import { terminals } from "herdr";
import { v_flex, text, list } from "ratatui-shell";

let ticks = 0;
setInterval(() => { ticks++; }, 1000);

export default function render() {
  return v_flex([
    text("ticks: " + ticks),
    list(terminals().map(t => t.label)),
  ]);
}
```

`export function render() { ... }` works too, and `render` may
be `async`. Timers are host-driven: `setTimeout` / `setInterval`
/ `clearTimeout` / `clearInterval` (extra callback arguments
pass through), plus a `sleep(ms)` helper (global, and a
`"ratatui-shell"` export). They only fire while the TUI loop
ticks — the loop wakes at the next timer deadline, so input,
clicks, and PTY polling are not blocked. Promise/microtask jobs
are pumped on the same tick, so top-level `await sleep(100)`,
`await` in timer callbacks, and async `render` all work; until
a mod first settles it shows a `mod loading…` placeholder.
See `mods/example-async/` for a clock + counter.

Bounds, so a mod cannot hang or flood the host: at most 64 live
timers, `setInterval` clamped to at least 50 ms, missed interval
beats skipped (no catch-up burst), at most 256 timer firings
and 1000 promise jobs per tick, and each JS entry (load / tick /
render) is interrupt-bounded — a runaway callback keeps the
last good tree, surfaces in the status bar, and the session is
not re-entered until hot reload. A timer or render error also
keeps the last good tree; an interval whose callback throws is
cancelled. Hot reload always starts a fresh runtime, resetting
state and timers. Static-tree mods keep the old semantics
(re-evaluated on refresh; timers they set are discarded then) —
use a render function for anything stateful. `--check` /
`--snapshot` evaluate once and never wait for timers: a
render-function mod shows its first render, a mod still
awaiting a timer shows the loading placeholder, and a top-level
`await` that can never settle (no timers pending) is a load
error, not a hang. There are still no async *host* APIs (no
fetch, no async hc calls from mods) — timers and promises only.

### PTY pane

`pty_pane()` shows the sidebar-selected terminal's output;
`pty_pane("t1")` and `pty_pane({terminal: "t1", scroll: 5})`
(`scroll` = lines up from the tail) pin a terminal / scrollback
offset. A pinned pane keeps updating while another terminal is
selected — the host polls every terminal a shown mod pane names
about once a second; the first frame may say `(no output yet)`
until the first poll lands. In the TUI: modal input (refs #525 slice 1) —
start in **COMMAND** (pill `COMMAND · i or click pane to type`);
`i` / Enter or click inside a pane enters **TYPE** (plain typing
unchanged to the program), prefix or click outside returns to
COMMAND. Sidebar/picker/help/menu are COMMAND, each pane remembers
its mode, navigation/close land COMMAND, spawn/picker landing in a
pane lands TYPE, rename returns to the previous mode, and an unknown
COMMAND key hints instead of leaking. In COMMAND, `?` asks an
agent (`:` is free, hints `?ask`) and `/` opens the agent-action
commands picker (Agent first: `handover`; rtui: `split`/`name`/
`help`; no `/space`, delegate/review omitted until real): `@`
opens a grouped picker (Files/Agents/Spaces/Panes/Machines,
fuzzy, Up/Down wrap, Tab completes/chips, Enter runs selected
or chips, click/wheel, Esc cancels, max 8 rows, no underline,
returns to previous mode). Help: `/help`, `prefix+?`, menu. The `?ask` overlay names source → target before Enter (`?ask shell12 → ◆shell34·t9 · @ pick · Enter send`; no agent: `?ask shell12 → no agent in this space`), delivery carries the origin only (`[ask · shell12·t4 · ~/proj · human] …` — the receiving agent is the dest), and the toast names both panes (`ask sent shell12 → shell34`). Asks go to the
space master (selected agent, else first agent in the space)
or a picked `@agent`; no agent or unknown `@` sends nothing. Agent detection (refs #533) also looks behind wrapper processes: a known agent in the pane's local process subtree (descendant + cmdline, e.g. shell/script/node/python wrapping it) is identified by label for ask routing, the `@` picker, and the HANDOVER pill; add custom names with settings `"knownAgents": ["my-agent"]`. Plain shells and unknown children are never guessed; remote panes are not scanned (their pids are not local).
File chips are path references only. The pill always reads
`TYPE · <thing>`, `COMMAND · <thing>`, or `HANDOVER · <agent>`.
`prefix+o` (or `/handover`, menu) toggles HANDOVER: one writer per
pane, agent writer visible, human typing/paste/program-mouse held
and never injected, click inside watch-only, explicit hand-back
`prefix+o` returns TYPE human writer; ask is not takeover.
Deferred: agent takeover-request/consent, secret-prompt auto
hand-back, summary capture, cross-machine hc enforcement, lock. In TYPE,
Tab/Shift-Tab/Up/Down go to the program; Smart Esc: TYPE shell prompt Esc=COMMAND, vim/less/full-screen/unknown/ssh/nested/agent Esc to program, pill `TYPE · shell · Esc=COMMAND` vs `TYPE · vim · Esc=vim` (detection limits: tcsh vi-mode, ssh shell, agent TUI can fool it; unsure passes Esc); in COMMAND plain Tab
cycles focus. `prefix+Tab`/`prefix+h/j/k/l`/`prefix+Esc` move focus
in COMMAND, `prefix+Enter` enters TYPE, `Ctrl+g` toggles locked,
prefix pause shows which-key, `prefix+z` zoom,
`prefix+Shift+s` stack on/off (default on, below),
`prefix+f` floats/unfloats the focused split pane as a window over the tiled area (one per tab; siblings fill its slot, drag title to move, corner to resize, rect remembered in `float_pane_rect`, `float_toggle` remaps it; refs #667),
`prefix+m` opens the mod picker (bundled + installed mods,
type to filter, Enter opens the mod docked by its manifest
`place`/`size` — right split by default; the None row or
re-selecting the current mod closes it; with pinned mods
configured `prefix+m` toggles the first pinned dock instead
and the picker lives in the `≡` menu),
`prefix+L` (`prefix+shift+l`) cycles layouts (six bundled
presets + rtui-home `layouts/*.json`, root look + referenced
mod docked by its place — layout presets are `place: main`
and fill the main area; session-only; `prefix+l` stays
focus-right, plain Ctrl+L stays with the program),
typing edits a line buffer, Enter submits the line
(bare Enter with an empty draft sends a real Enter key —
the recovery when a paste-guarding agent TUI swallowed the
submit Enter and lines piled onto one input line; Ctrl+C
interrupts the program, copy wins with a selection),
Ctrl+B q (`prefix+q`) quits; plain q does not. Mouse click inside a pane enters TYPE (first click is not sent to the program); click outside, including a sidebar row, is COMMAND.
The sidebar is a hierarchy — machine -> spaces -> all panes
(`▾ local` / `  ▾ ~/p/herdr-rtui` / `    ◆ claude`; folded
rows keep their count plus the agent count when > 0,
`▸ ~/proj (12) ◆2`, ascii `@2`), one icon per line
with color carrying machine/space identity. Sidebar pane
rows keep the status word only for working/blocked —
live/idle/done/error/unknown are icon+color only there
(pane title/status keep the word) — and the default
sidebar is 17 cells wide (was 22; a saved `sidebar_width`
still wins, resize or remove it for the new default)
and aggregate status; the local machine is synthesized when
hc lists none, and the same space name on two machines is two
spaces. Only the `▾`/`▸` marker folds (or `h`/`l` in Sidebar
focus) — its rows hide, count stays, the marker turns amber
when something inside needs you. Clicking a space name
enters that space's stack (refs #556): its live panes as
title rows with one expanded, view-only and nothing
persisted — `~` in COMMAND is the keyboard door for the
current pane's space (`~` again exits, restoring the exact
tab + pane; in TYPE `~` stays the program's key),
`Alt+↑`/`Alt+↓` and `prefix+j`/`k` cycle, clicking a title
expands it, `cd`/spawn in joins and `cd` out/close leaves,
a repo space stacks all its worktree panes, a 1-pane space
shows no title row, large spaces cap titles at half height
with `+N more`, and `prefix+c` spawns in the space's
directory joining expanded; explicit split beside/below while
stacked is refused (view-only — `~` exits, then split in the
tab). Any tab press (the active tab included),
`Alt+1..9` / `prefix+1..9`, `Alt+←`/`Alt+→`, menu/mod
new/close tab, and pin/flag toggle leave the stack the
same way (refs #644) — a failed cycle or out-of-range
press keeps it, and exit restores the return tab + pane
even when the space click started on a pin tab.
Double-click a space name still
renames; an empty bookmark click still spawns there.
`m` switches machine (`j`/`k` its panes, `Enter` TYPE;
`Alt+Shift+1..9` direct), `f` focuses it by folding the others. The mouse wheel over the
sidebar scrolls the list when it is too long (title shows
`↑`/`↓`); `"space_fold": "accordion"` in settings.json keeps
only the active space expanded (default `"manual"`; dir-space
folds are remembered per machine+dir in settings
`folded_spaces`, refs #497).
The branch row is a door (refs #768): hover turns it vivid
with a tooltip, click — or `j`/`k` to the branch + `Enter` —
stacks that worktree's panes view-only (never a git
checkout; only the `↳` marker folds). Plain idle panes get
no row: they collapse into `◆`/`○`/`!` summary counts on
the space/branch row (icon alone = one, number from 2 up;
ascii `@`/`o`/`!`), a pane row stays only with news
(working/blocked/error, read error/unavailable, renamed,
selected), and clicking the count expands the plain panes
in place (click again re-collapses).
`"sidebar_idle_panes": "show"` lists every pane row.
Alt direction keys switch by layer: `Alt+↓`/`Alt+↑` cycle
the stacked pane, `Alt+→`/`Alt+←` cycle tabs (pins to main),
`Alt+Shift+↓`/`Alt+Shift+↑` cycle spaces within the
current machine, `Alt+Shift+→`/`Alt+Shift+←` cycle
machines (landing on its first space; status names
`machine·space`). Nothing to switch — stack off or
1 pane, 1 tab, 1 space in the machine, 1 machine — and
the chord reaches the program untouched, so shell
word-jump and friends keep working (status names it,
e.g. `Alt+Shift+↓ → program (1 space)`). `Alt+PgDn`/
`Alt+PgUp` are not built in (some terminals send only
ESC for them) and reach the program as-is. All eight
are remappable/disable-able actions in keys.json
(`stack.next/prev`, `tab.next/prev`, `space.next/prev`,
`machine.next/prev`); `blocked.next/prev` remap too.
Vocabulary: a pane is a real terminal on a machine; a
tab is a pin (one pane) or a layout (many panes); a stack
is a node in the layout tree (partial/multi-stack, refs #723); main is the single-pane tab beside the
green ball, following the sidebar. A space is machine +
repo, derived (refs #553; outside git, machine + exact
dir, refs #497): panes whose root process (the
shell/agent owning the pane) sits anywhere in the same
git repository on the same machine are one space —
worktrees are `↳ branch` groups inside it (ascii `>`),
panes shifted one level under their group, one master
agent per repo space and helpers per worktree. A second
clone is a different space, a submodule is its own, and
the same repo on another machine is a different space.
`cd` at the prompt moves the pane (into a subdir or a
sibling worktree it stays in the space and the group
follows; no shell config needed — hc reports the root
process cwd; tcsh/bash alike); a foreground child's
internal `cd` does not move it. Remote or unknown git
state falls back to exact dir, never guessed. Creator
decides worktree lifetime: human-made stays until you
remove it, agent-made is a helper sandbox (collect,
remove if clean, keep + warn if dirty/unpushed), unknown
provenance is treated human-made and never auto-deleted. The sidebar label is
fish-style (`~/p/h/src`: parents abbreviated, last dir
full, `~` only for the local home); hovering the row shows
the full path in the status hint. Spaces inside a machine
are stable alphabetical by dir, never reordering
on focus or status change; a folded space keeps its count and its
marker takes the worst status color inside. `prefix+n`
names the focused thing (display label only, identity
never changes, nothing is created): sidebar space row
(click it, or `s` to switch to it) renames the space
label, stored per machine+dir in settings `space_names`
and shown instead of the fish label (hover still shows
the full path; empty name clears back to fish); pane
focus or a sidebar pane row renames the pane (`rtui.name`
hc label; empty clears). `prefix+,` renames the current
space, and double-clicking a space row does the same.
`prefix+Shift+N` opens the name picker (space / pane /
tab rows with current names, arrows + Enter, Esc
cancels) for the discoverable path, including tab/layout
rename, persisted with the tab (main tab stays
anchored and keeps its name; renaming an ordinary tab
to `main` is refused with a hint — flagged/pin tabs
may use the name; Mod focus and a selected machine row say so
honestly for `prefix+n`). Bookmark dirs (refs #497):
`prefix+Shift+B` (or menu) saves/removes the current
space's machine+dir in settings `bookmarks`, shown with
a star; an empty bookmark stays as a space row and
click/Enter spawns a pane there; removing never kills a
pane; a deleted dir or offline machine shows an honest
unavailable row and remove still works. Tabs/layouts
persist across restart (settings `layout_tabs`: name,
focus, stack, split tree, last-active marker; main stays
anchored, follows the sidebar, and its tree is session-only — flag the layout to keep it); restart lands the last
active tab, each tab keeps its saved layout tree (stack nodes, expanded panes, weights, unstack-restore tree)
(`stack_default` is only for new tabs and main), duplicate
pins/flagged layouts dedupe first-wins and a second ordinary
`main`, a pin+flagged hybrid, or an empty-address pin is
rejected with a status/`--check` notice, and pins only in
`pinned_tabs` merge in instead of being ignored (refs #645);
a gone pane — including a dead single-pane tab's pane — is
an honest unavailable slot, remove-only, never replaced,
and dead main reads `main·unavailable`, never a wrong pane.
Provably-dead leaves (machine answering, pane absent) are
auto-pruned from main and ordinary tabs at startup and on
refresh — the status line says `pruned N unavailable` and the
persisted layout writes clean — while flagged layouts and
pins keep their honest slot, grouped under the owning layout
in the sidebar; the `≡` menu's `?N unavailable · remove all`
clears every slot from every layout, pin tabs included, in
one click (kills nothing, a lone unavailable pin stays), stack cycling skips slots, and an
offline machine proves nothing, so its slots stay (refs #754). Close
semantics: closing a tab kills its unshared panes,
shared panes survive; mouse tab close warns first when
multi-pane or busy (dies/survives listed, Cancel
default), hotkey `prefix+Shift+X` closes directly; pane × kills
everywhere — closing the focused pane lands on the previous
remaining pane in the same tab, the count drops, and no ghost
title stays there (other layouts keep an unavailable slot);
remove-from-layout and menu remove-tab-only keep panes running;
neither removes the main anchor (`prefix+x` outside its
tree and menu remove-only on main say `main tab stays`).
An unavailable pane (gone slot or attach refused) shows a
`×` at its sidebar row's right edge while selected/hovered;
that `×`, menu "close pane" (always enabled for it), and
`prefix+x` close/remove that pane only, never the tab —
slot leaves every layout, live terminal killed everywhere
(refs #638). `prefix+a` adds an existing pane
(by machine/dir) or a new pane to the layout — already
present focuses it, once per layout; `prefix+Shift+M`
moves the focused pane to another/new tab, move only.
Closing an inactive tab (its `×`, or the close warning)
keeps your place: active tab, selection, and focus do not
move. Move/drag targets exclude pin tabs (a pin keeps one
pane; dropping on a pin refuses honestly), moving a pinned
pane out leaves the pin enterable, move-to-new-tab lands on
the new tab even if a flagged tab shares the pane, and
moving the last pane out leaves no empty tab (main/pin
stay) (refs #643).
Drag a sidebar pane into the layout: edge splits,
centre swaps, drop on a tab moves there; ghost preview
shows the zone, Esc/outside cancels.
Terminals with no known dir (demo, old hc) keep the legacy
grouping (record space, else cwd folder, else `main`) and
rename through the same keys. New panes spawn in
the origin pane's current root dir. Limits, honestly: if
rtui starts (or restarts) while a foreground child runs,
the pane groups by its launch dir until the root shell is
foreground again; a root agent that `cd`s itself while its
tool child runs is stale until the child exits; real tcsh
and remote-machine root cwd are UNVERIFIED. Interactive
shell foreground counts even when its pid differs from
the root (subshell/wrapper), so `cd` moves the pane
live; a nested interactive shell's `cd` also moves it,
while `sh -c`, scripts, and non-shell children never do.
Creating from a cross-machine pane stays on that machine:
`prefix+c`, splits, new tab, menu, sidebar
machine-row Enter, and `herdr.run` spawn paths inherit the
origin pane's machine (`hc run --on <machine>` and its
current root dir; that machine's own shell, never a silent
local fallback, and failures name the machine). Verified
against two real hc cores (refs #461); a real second
physical machine / ssh / Tailscale route is UNVERIFIED.
When a pane is blocked (needs you), a strip above the
status bar names it (`! 1 needs you: codex — Ctrl+j next · click`);
`Ctrl+j` jumps to the next blocked pane (only intercepted
while someone is blocked, otherwise it reaches the
program), clicking the strip jumps to the next one, and the
pane shrinks by that row only while the strip shows. Empty
or unreachable states get one next-action line the same
way; calm and normal earn no cells. Status hints use the short `^B` prefix form (`^B?` = `Ctrl+B ?`). The focused divider
glows heavy (`┃`) in the space identity color.
Mouse: right-click a pane, tab, space, or the mod dock for
a context menu for that thing (empty area / status bar: the
general menu minus quit — quit stays in the `≡` menu).
Opening or cancelling (Esc / click outside) changes no
selection, mode, focus, or layout; a chosen row acts on the
clicked thing. The pane program keeps right-click in TYPE
when it asked for mouse reporting, so the pane menu route
then is its header or sidebar row (body right-click opens
it in COMMAND, or in TYPE when the program did not claim
the mouse; Shift+right stays local where the terminal
delivers it, per-terminal UNVERIFIED). Locked, HANDOVER,
guest sharing, and open modals win — no menu over them.
Click the coloured chrome symbols (above) or mod
buttons; drag an internal pane divider — including beside a stack node —
(hover makes it vivid with a status hint, 1-cell grab
tolerance) to resize only the two neighbouring panes,
live, clamped at 8x4 with feedback — focus/typing are
not stolen, weights persist with the layout tab, and
the divider beside a stack resizes its slot (refs #723); keyboard resize is still slice 2
(refs #300). Left-drag elsewhere selects text clamped to
the pane it started in (never over a neighboring split pane)
and copies on release via OSC 52 — a soft-wrapped line copies
as the original single line, hard line breaks stay (`copied N chars` in the status
bar; Ctrl+C/y re-copy a selection, Esc clears it). Plain drag
stays in the starting pane; **Shift+drag** (Shift held at press)
selects across split panes on purpose — copy takes pane-interior
text only, no border/title noise. Where your terminal intercepts
Shift+drag itself, its own native selection happens instead
(borders included); rtui never sees those events.

How it talks to hc, honestly: the selected live terminal is
**attached** — framed `terminal.attach` at the pane-interior
size, raw bytes both ways, rendered through a VT grid
(`vt100` crate, MIT) with the program's own cursor. Typing is
raw keystrokes like a normal shell: shell history/completion,
`vim`/`less` at their cursor, Esc/`:q!`, Ctrl+C interrupt,
resize propagates (RESIZE frames), program mouse reporting
is forwarded (Shift+drag stays local selection), wheel
scrolls scrollback when the program did not claim the mouse,
and clicking the status bar cycles focus — a visible route
out of a full-screen program even when an outer multiplexer
eats the prefix chord. Attaching claims the terminal grid at
pane size, so a second viewer of the same terminal shares
that size. Kitty graphics work in the attached pane (refs
#456): rtui probes your terminal once at startup and only
then answers the program's kitty query; images render as
unicode-placeholder cells, so scroll/resize/split clip
them like text. Limits, honestly: attached (selected)
pane only — non-selected splits are polling and show no
image, and nothing replays from before you attached; your
terminal needs kitty graphics *with* unicode placeholders
(some kitty terminals don't advertise placeholders, so a
kitty terminal without them shows blank reserved rows);
direct transmission only (`t=d`, file/shared-memory
refused), sixel/iTerm2 not yet, and programs emitting
their own placeholder placements are unsupported this
slice. `"pane_graphics": false` in settings opts out.
Mod `svg(path)` / `image(path)` render as real pixels in
kitty terminals too: `svg` is a theme-tinted icon mask
(inherits text color), `image("chart.svg")` keeps source
colors; layout reserves capped cells (32x6 max) either way,
so glyph fallback (◆/▦) never jumps. Assets resolve against
the mod root (`..`/absolute refused, missing file named),
external SVG references and scripts never load, `<text>`
labels render in the system sans font (host loads system
fonts once; on a machine with no usable font, `<text>`
renders nothing, so keep a text-to-path or mod `text()`
fallback for labels that must never vanish),
PNG/JPEG `image()` stays glyph for now.
`"mod_graphics": false` opts out. Mod `canvas()` /
`paint_path` shapes use the same kitty path (refs #513):
`"paint_graphics": "auto"` (default; kitty pixels when the
probe answered and `mod_graphics` is on, braille
otherwise), `"kitty"` (canvas pixels whenever the probe
answered, even with `mod_graphics: false`), or
`"braille"` (never kitty for canvas). No mode paints
placeholders into a terminal that did not answer the
probe; demo/snapshot/check stay braille. First frame and
the frame after a resize are braille while the canvas
rect is recorded, then pixels at exactly that rect.
`terminal.read` polling (screen only, about once
a second) still feeds the sidebar/mod data, the non-selected
split pane, and the fallback: demo mode, attach refused/
unavailable (status bar says why), and main-place mod layouts
keep the labelled draft input row + `terminal.send` line
submit, cropping a larger-than-pane screen to its content
(#74). In demo mode the pane shows clearly-labelled simulated
output and submitted lines echo into it, so the interaction
is testable offline.

### Live updates

When an hc socket answers, the TUI holds a background
`events.subscribe {}` subscription on its own dedicated
plain-mode connection — the documented shape: the reply is a
snapshot (`{seq, terminals, channel: null}` in plain mode) and
"this connection now carries only notifications"
(`schema/README.md`, Events). No framed connection is needed.
Notifications are JSON-RPC without an id: `event {seq, type,
terminal, data}`, `heartbeat {seq}` every 15 s, and
`missed {seq, terminals}` for a subscriber that fell behind.

On a relevant fact change (`created`, `lost`, `restarted`,
`keep`, `finished`, `removed`, `status`, `turn`, `title`,
`labels`, or `missed`) the host re-snapshots
(`terminal.list` + `machine.list` + selected `terminal.read`)
and re-renders mods with fresh `herdr` data — deltas are not
applied incrementally, so `missed` needs no special case.
Bursts coalesce into at most one refresh per TUI tick.
`foreground` (~2/s), `size`, and `doc` events are not
displayed and do not trigger refreshes. The sidebar selection
is preserved by terminal address across refreshes. The status
bar shows `events: live`, `events: reconnecting (…)`, or
`events: demo`. A dropped connection retries with backoff
(0.5 s doubling to a 10 s cap, reset on a successful
subscribe); 45 s without a heartbeat also reconnects. Errors
never crash the TUI, and demo mode never subscribes.
`--check` / `--snapshot` are one-shot and do not subscribe.

Honest limits: this is verified against the schema and a mock
socket, not a live core. Terminal *output* still arrives via
`terminal.read` polling (events carry facts, not screen
bytes); attach streaming remains the next step there.

### Debug overlay (DBG)

`prefix+Shift+d` (or the `≡` menu **debug overlay** row)
toggles a temporary DBG panel over the pane: hc state and
machine, socket path with home masked as `~`
(screenshot-safe), events state + reconnect count, last
event type + age, mod reloads/timers, last action,
measured draws/s + frame ms (event-driven loop, so idle
honestly reads low — never a fake 60), version stamp, and
terminal vs focused-pane size. Session-only and zero
cells while closed (no chip, no status-bar change);
`"debug_overlay": true` in settings starts it on,
`debug_overlay` in keys.json remaps/disables the chord.
While open it captures keys; Esc, the same toggle, or a
click outside closes it. At 60 cols the panel narrows and
the fps/version rows drop first. This is separate from
`--debug`, the no-TTY hc discovery trace. Demo/no-hc
states say so in the panel, with the next action
(start hc) instead of fake live fields (refs #470).

### Config: herdr-app-like (`settings.json`, `keys.json`, themes)

rtui reads the same config files as herdr-app (verified against
herdrdev/herdr-app master, 2026-12-11: `src/settings.rs`,
`src/mods.rs::app_dir`, `defaults/keys.json`,
`defaults/AGENTS.md`):

- App home (import source only, #132): `$HERDR_APP_HOME`, else `$XDG_CONFIG_HOME/herdr-app`,
  else `~/.config/herdr-app`, holding `settings.json` (the
  person: theme, colors, fonts, sounds, zoom, ...), `keys.json`
  (scoped chord -> command), `themes/<name>.json`,
  `layouts/<name>.json`, and `mods/<name>/main.js` + `mod.json`
  (`place`, `size`, `focusable`, `palette`, `link_handlers`).
- rtui home: `$HERDR_RTUI_HOME`, else
  `$XDG_CONFIG_HOME/herdr-rtui`, else `~/.config/herdr-rtui`,
  same file names/format. Precedence per key:
  **CLI flag > rtui home > defaults**; the app home is never layered/read automatically — copy its settings/keys/themes/layouts/mods into the rtui home to use them (#132)
  (`--config <file>` layers one more settings file on top;
  `--app-home`, `--theme`, `--session`, `--socket`, `--no-config`
  also exist). Missing/malformed files are reported and that
  layer falls back — never a crash. In COMMAND, `/config`
  opens the Settings|Keys hub (refs #636): Tab switches
  page, typing filters, Left/Right/Enter changes a safe
  scalar (theme/appearance/icons/motion/which_key/
  stack_default/space_fold/sidebar_idle_panes/click_bar/border_style/padding/
  sidebar_width/show_sidebar/show_tab_bar/show_status_bar/
  debug_overlay/project_mods) live through the reload path
  and saves it to settings.json preserving unknown keys;
  `start_mode` is labelled restart, complex keys
  (colors/pinned_mods/dir_mods/space_colors/hotkeys/
  knownAgents) are read-only `edit settings.json`,
  `prefix` is set in the web Config Global tab
  (press-to-capture) or `/config prefix ctrl+a`, a
  CLI-overridden row says CLI wins, `--no-config` and an
  invalid settings.json are read-only and never clobbered.
  `/config <key> <value>` sets directly (invalid/unknown
  saves nothing and hints), `/config <key>` opens at that
  row. The Keys page is the read-only effective binding
  table (Prefix core / user scopes / mod / Locked, source +
  shadowed/disabled honest; edit keys.json — editable keys
  are a later slice). `--check` prints the full
  report: applied keys, recognized herdr-app keys with no cell
  equivalent (fonts, sounds, zoom, ...), unknown keys ignored,
  keybindings accepted/ignored, and mods discovered.

Applied today: `theme` (presets `graphite`/`ink`/`moss`/`paper`
with herdr-app's palettes, `{light, dark}` pairs with
`appearance`, or `themes/<name>.json`), `colors` token overrides
(accent/background/foreground/chrome/selection/border/dim), a
named `layout`'s root theme/colors (a bundled preset name
or rtui-home `layouts/<name>.json`, rtui-home shadows the
preset), default `mod` (name or
path; docked at startup — without it no mod pane shows, and a
merely discovered installed mod does not auto-open; herdr-app-home mods are import-only, never auto-run — #132), `mod_sizes` (per-mod dock size saved by resize),
`session`/`socket` for hc, `sidebar_width`, `prefix`,
`border_style`/`padding` (below), `space_fold`
(`"manual"` default / `"accordion"`, above),
`sidebar_idle_panes` (`"collapse"` default / `"show"`,
above), `click_bar`
(`"full"` default / `"compact"` / `"off"`, above), and
`hotkeys` enable/disable/remap (below). `keys.json` bindings
whose command has an rtui equivalent dispatch live
(`agent.next/prev/select`, `tab.next/prev/select`,
`pane.go:down/up/left/right`, `layout.toggle`, `layout.switch`
(upstream `ctrl-shift-l` binding works as written in your
keys.json; hr ships no chord default), `app.help`,
`window.close`); the rest are listed as ignored in `--check`,
not silently dropped. See `config.example.json` /
`keys.example.json`.

The layout is Zellij-style by default: a top tab bar (`>_` glyph
brand, rounded active tab `╭ main ╮` — the wordmark shows only
with no tabs), a compact bottom mode/help status bar
(`TYPE · <thing>` / `COMMAND · <thing>` mode pill, key hints, `│3 terms` count,
`≡`/`◀` 3-cell touch chrome icons; space is expensive, the freed
cells go to the detail segment), and one
connected pane frame — adjacent panes share a single border
line with tee junctions (`├┤┬┴┼`), rounded corners
(`╭─╮│╰─╯`), the pane title embedded in the top border, the
far-left/far-right/bottom screen edges borderless (content
flush to the edge, saving the column/row — space is
expensive; no border line between the view and the status
bar, that row is usable interior; borders belong to
internal dividers, which stay the resize handle), the
focused pane's border accent-colored and bold, unfocused panes
dim. Hide the bars with `"show_tab_bar": false` /
`"show_status_bar": false` in `settings.json` (or
`--no-tab-bar` / `--no-status-bar`).

**Pinned + flagged tabs (tab = pin/layout).** Pins and flagged layouts sit left, then other
tabs; main has no `main` label and no number — it always
reads full `t-id·host·pane` (for example `t81·local·shell`)
immediately left of the fixed top-right icons, focused or
not, growing leftward so the icons never move (refs #627). Numbers are the displayed
pin/other-tab order (`prefix+digit` / `Alt+1..9` switch,
pins are 1, 2, …; tab cycle is `Alt+←`/`→`, pin == tab).
Many tabs window around the active tab with a `+N` overflow
marker (refs #646) — never silently dropped: clicking `+N`
opens the `≡` menu, which lists **every** tab as a switch
row (full name, active marked, dead tabs named unavailable),
so tabs past 9 stay reachable; the menu windows to the
selection on short terminals. Every visible tab hovers its
full name (folded/ellipsized/active flagged/inactive plain/
dead alike) with an honest route hint (`Alt+1..9` only —
past 9 points at the menu), the close `×` only sits in a
cell the label reserved for it (folded `10b·4p`, main
identity and capped labels get none; close those via the
menu/`prefix+x` after switching), the merged-row abnormal
suffix (share/read/scrollback) reserves its cells instead
of stamping over a label, and the `⚑` cell works with click
chrome off, narrow, or Shift+clicked.
Every tab fills in its host's group colour. Focused
(active tab + selected pane + Pane focus) a tab reads
full `host·pane×`; otherwise a pin folds to
number+host initial+pane initial with no spaces and no
`×` (`1lc`, `2bb`), muted host fill — main never folds,
full name on hover — status colour text when the pane
needs you (blocked amber, error/unavailable red).
`prefix+Shift+p`, the `≡` menu row, or the `⚑`
beside the active tab label (always visible, focus or
not; menu/hover name the target honestly) flags or
pins: a multi-pane tab flags the **layout** (refs
#631) — a name prompt first (prefilled suggestion,
type the name, Enter flags, Esc/empty flags nothing),
then a copy of the whole split/stack tree + stack mode
+ selected pane lands in a named numbered tab on the
left (`1 bronco·4p` active, folded `1b·4p` inactive,
full name on hover) and switches to it; main stays
free to follow selection. Flagging the same layout
again switches to its tab, no duplicate; unflag on the
flagged tab removes it, panes keep running, and lands
on main. A single pane pins the selected pane into its
own tab, as before. Flagged layouts persist in
`layout_tabs` (`flagged: true`) across restart;
`Alt+<number>` returns. Clicking the active tab, or pressing
its `Alt+<number>`, restores its layout when selection sits
outside the tree (refs #639): selection returns to the tab's
remembered in-tree pane (first live tree pane if that is gone),
focus lands in COMMAND, status reads `tab 2 name·3p — layout
restored`; selection already inside the tree is a no-op, and
main follows selection unchanged. Saving/loading a flagged or
ordinary layout tab likewise keeps its selection in-tree
(remembered focus, else first live leaf; a stranded persisted
selection is repaired on load), main exempt.
Selecting another pane while on a pin tab lands on that
pane's owning layout/flagged tab — layout shown, pane
selected — or on main when no layout owns it, even from an
unavailable pin (refs #642); it never lands on the first
non-pin tab, and no other tab's saved selection is
rewritten by the landing. `Alt+Shift+1..9`
switches machine (sidebar order; some terminals/WMs eat
it — sidebar `m` is the fallback), then `j`/`k`/↑/↓ cycle
that machine's panes in COMMAND and `Enter` enters TYPE.
Pins persist in `settings.json` `pinned_tabs` (rtui extension)
and restore as tabs on restart, across machines. Unpin =
close the tab (`prefix+Shift+p` on it, or tab `×`); the
terminal keeps running — killing a pane stays separate. If
the machine is offline or the pane is gone, the pinned tab
stays with an honest `machine·name — unavailable` state
(pill reads `COMMAND · unavailable`, typing is not delivered to any
fallback pane, draft kept) and reconnects by address when
the pane returns; it is never silently dropped. This is a
deliberate divergence from herdr-app: here a tab can be a
pin. `pin_toggle` in keys.json remaps/disables it.

It is user-configurable, not hard-coded: set
`"border_style": "rounded" | "plain" | "heavy" | "double" | "none"`
in `settings.json` or pass `--border-style <style>` (invalid
values are reported in `--check` and fall back to rounded).
Border colors come from theme `colors`: `border` (unfocused)
and `border_focus` (focused; defaults to `accent`). Margins
are tight by default: 0 outer margin, no double borders
(sidebar, terminal, docked mod, and flush mod panes share border lines;
a mod's `gap > 0` keeps its authored spacing), 0 vertical
padding. `"padding": 0 | 1 | 2` (or `--padding <n>`) adds that
many horizontal cells inside pane borders if you want air.
`border_style` follows the herdr config pattern (snake_case
key in `settings.json`, colors as tokens); it and the other
rtui-only keys (`layout`, `mod`, `session`, `socket`,
`sidebar_width`, `prefix`, `hotkeys`, `padding`, `show_tab_bar`,
`show_status_bar`, `space_fold`, `sidebar_idle_panes`, `click_bar`) are extensions in the
same file/format — see the audit table in the user guide.

Not applied (recognized, reported): fonts/font sizes, sounds,
zoom, terminal metrics/opacity/scroll speed, clipboard,
telemetry, updates, worktrees, layout structure itself (rtui
has one sidebar + terminal + optional mod dock surface, not herdr-app's layout
tree), programs.json. Legacy herdr's `~/.config/herdr/config.toml`
is **not** parsed — its hotkeys ship as a mod instead.

### Mod hotkeys + legacy herdr hotkeys

Mods register hotkeys two ways (host dispatch, config can
disable/remap, `keys.json` wins conflicts):

```js
export const hotkeys = { "prefix+q": "quit", "ctrl-r": "refresh" };
// or, during load:
import { hotkey } from "herdr";
hotkey("prefix+n", "select_next");
```

Key specs accept herdr-app chords (`ctrl-shift-p`, `alt-j`),
legacy prefix sequences (`prefix+q`, `prefix+shift+n`), and
plain keys. Actions: `quit`, `refresh`, `select_next`,
`select_prev`, `select_index:<n>`, `focus`, `unfocus`,
`toggle_sidebar`, `help`, `reload_config`. While the PTY pane
is focused, plain typing is never stolen — only the prefix key
and ctrl/alt/cmd chords are intercepted. Config:
`"prefix": "ctrl+b"`, `"hotkeys": false`, or
`"hotkeys": {"remap": {"prefix+c": "refresh"},
"disable": ["prefix+b"]}` in settings.json. The prefix must
be a ctrl/alt/cmd chord (invalid values fall back to
`ctrl+b`, reported in `--check` and the status bar).
Essential prefix keys — entry, `prefix+Tab`/`Esc`/`Enter`
focus, `prefix+q` quit, `Ctrl+g` locked, `prefix+?`
help — always work: `hotkeys: false`, remap/disable, and
keys.json `""`/overrides cannot trap you (attempts are
refused and reported); optional core/mod keys still
disable. `keys.json` sections are really scoped:
`global` always, `terminal` Pane-focus only,
`mod:<name>` loaded-mod only (not focus-gated),
`layout:<name>` active-layout only, `prefix` for prefix
sequences; unknown sections are ignored and reported,
never flattened. Object `{command, args}` args are
honoured (`index`/`dir`), `""` disables, and terminal
`send:` bindings map to draft editing until raw attach
(`send:ctrl-w` word-delete, `send:alt-b`/`alt-f` word
motion, `send:enter` submit, plain text inserts; unknown
`send:` is reported, not faked). Unbound ctrl/alt/cmd
chords never fall through to their plain key. `--check`
prints the effective key table grouped by scope with
user/core/mod source and shadowed/disabled/ignored marks.
Settings also accept `"start_focus": "pane"|"sidebar"`,
`"start_mode": "command"|"type"` (default command; type is the
pre-modal start escape hatch), and `"start_locked": true`
(Pane focus only). `mode_type` / `mode_command` (aliases
`mode.type` / `mode.command`) are bindable in keys.json; existing
`space_new` / `prefix+n` naming meanings are unchanged.

`mods/legacy-hotkeys/` ships the legacy herdr (TUI) defaults
as a mod — prefix `ctrl+b` (verified against herdrdev/herdr
master `src/config/model.rs`): `prefix+q` quit (detach),
`prefix+n` name focused thing (space/pane, refs #497), `prefix+N` name picker (space/pane/tab), `prefix+B` bookmark space dir, `prefix+,` rename current space (tab cycle `Alt+←`/`→`), `prefix+1..9` select,
`prefix+h/j/k/l` spatial focus, `prefix+tab` /
`prefix+shift+tab` cycle focus, `Ctrl+g` locked toggle,
`prefix+esc`/`prefix+enter` unfocus/focus, `prefix+b` toggle sidebar, `prefix+?`
help, `prefix+shift+r` reload config, and new panes/tabs
(#78, #97, #427): `prefix+c` new stacked pane, focused-based, never a new tab (menu/`tab.new` always a real tab), `prefix+v` split beside the focused node/stack,
`prefix+minus` split horizontal (below), `prefix+x` / `prefix+shift+x`
close the split pane, else the tab — never the mod dock
(`prefix+m` → None closes that; the terminal keeps running) — live mode spawns a
shell via `hc run --bg`, selects and focuses it, splits keep
the previous terminal visible (click either pane to select;
split tree with no pane limit (herdr-app layout model: same-axis splits reuse the parent, other-axis splits nest) — tab label shows `·Np` (e.g. `main·4p`), `prefix+hjkl` focus any pane in COMMAND, click inside enters TYPE, `Ctrl+B x` closes the focused pane and collapses its parent, nothing is ever silently evicted (a split that cannot render at 8x4 cells per pane is refused before spawning); selecting a terminal outside the tree shows it alone so typing target is always visible, and splitting it follows the visible pane to its own tab (its layout tab if it has one, else a new tab named for the pane) with the previous tab's tree preserved exactly (refs #630), status pill names mode + thing in every state (`TYPE · <thing>` / `COMMAND · <thing>`); `prefix+Tab`/plain Tab and `prefix+Esc`/Esc exit zoom rather than focusing invisible pane; `prefix+hjkl` switches zoomed split pane in place; a stack is a node in the layout tree (refs #723): partial and multi-stack layouts (`Stack[agents] | Stack[logs]`) are normal, each stack with its own expanded pane; new tabs start as a root stack (`"stack_default": false` starts split; one pane shows no title row); `prefix+c` is focused-based — inside a stack it joins that stack, on a plain pane it turns that slot into a stack, split stays, never a new tab; `prefix+v`/`-` splits beside/below the whole focused stack; `prefix+Shift+s` and the stack icon toggle Stack all / Unstack and never spawn (unstack restores the previous tree and weights, reconciling panes added/closed while stacked; born-stacked unstacks to a split column), icon filled/half/outline = all/partial/split with the next action in the tooltip; collapsed title rows (`▸` + status icon/color/word + name) sit on top of each stack slot, cap at half its height with an honest `+N more`, click a title to expand it, `prefix+j/k` cycles only the focused stack, `prefix+hjkl` moves between visible panes, collapsed panes are never resized to one row, tree + expanded panes + weights + restore tree persist per layout/flagged tab (refs #645); main tab tree is session-only — flag the layout to keep it, `stack_toggle` in keys.json remaps/disables it, `prefix+s` stays legacy settings; also in the `≡` menu; demo
mode adds a labelled demo pane. The new-pane keys and
`prefix+?` are also built in, so they work with the default
mod — precedence is user keys.json > core prefix table >
mod hotkeys, so a mod binding for a core chord is shadowed
and noted (`hotkeys: false` or a remap/disable turns
optional core keys off; essential keys always work). hr ships no chord defaults; chords in your own
keys.json still work:
`Ctrl+B ?` opens a keyboard-shortcut help overlay listing
the grouped keys plus your own bindings, naming the
configured prefix (legacy-herdr prefix, `"prefix"` in
settings.json, default `ctrl+b`); `Esc`/`q`/`?` closes it
without quitting (#152). Mods get the same host-built data
via `herdr.helpSections()` / `herdr.prefix()` —
`example-help` renders it, so no mod hard-codes keys; the table is dynamic under your config (prefix, binding overrides, remap/disable). Legacy bindings with no rtui
equivalent yet (zoom, pickers, resize, settings, scrollback,
copy mode) are
listed in the mod's panel, not registered.


## herdr-core surface: verified vs unverified

Verified 2026-12-11 against public master of
[herdrdev/herdr-core](https://github.com/herdrdev/herdr-core) and
[herdrdev/herdr-app](https://github.com/herdrdev/herdr-app)
(GitHub API + raw files; both Apache-2.0):

- `schema/hc.openrpc.json` + `schema/README.md`: the hc API is
  OpenRPC; `hc schema` or the `rpc.discover` method returns it from a
  running core. Plain mode is JSON-RPC 2.0, one message per line,
  over a Unix socket; `hc connect` speaks it over stdin/stdout
  (`ssh box hc connect`). Schema README example:
  `terminal.list` → `{terminals:[...], hidden_finished, machines:[]}`.
- 47 RPC methods, including `hello`, `terminal.list`, `terminal.read`,
  `terminal.send`, `terminal.attach`, `machine.list`, `machine.exec`,
  `network.status`, `network.invite.create/list/cancel`,
  `events.subscribe`, `rpc.discover`.
- PTY-pane methods (schema + `schema/README.md` + `docs/commands.md`,
  re-checked 2026-12-11): `terminal.read {terminal, lines}` →
  `{text, complete, how}`; `terminal.send {terminal, text, force?,
  if?, wait?}` pastes then presses Enter (draft/quiet wait, refuses
  blocked unless `force`); `terminal.keys {terminal, keys[]}` presses
  named keys after ~3 s of quiet. `terminal.attach {terminal, cols,
  rows, observe?, history?}` needs a framed connection (`hello`
  with `framed: true`): frames are
  `[channel u32 LE][kind u8][len u32 LE][payload]`, DATA (0) carries
  raw terminal bytes, CREDIT/CLOSE/RESIZE/FOCUS/FACTS control the
  stream, and attach returns the stream `channel`. `Terminal`
  records carry `address` (`t7`), `name`, `status {state, ...}`,
  `state`, `cols`/`rows`.
- There is **no** `agents.list` / `spaces.list` RPC. `agents()`,
  `spaces()`, `terminals()`, `exec()`, `hc()` are **herdr-app mod
  APIs** (`api/herdr.d.ts`, 564 lines), and default mods
  (`defaults/mods/*/main.js`) import them from `"herdr"` and UI
  builders from `"gpui-kit"` / `"gpui-base"`. herdr-shell
  (`crates/herdr-shell`) is the QuickJS host for those mods.
- Compat surface (re-checked 2026-12-11): `api/gpui-kit.d.ts`
  declares modules `gpui-kit` (div/svg/image/list/uniform_list,
  `View`, `Context`/`AsyncContext` with `notify`/`spawn`/
  `timer`/`sleep`), `gpui` (alias of gpui-kit), `gpui-base`
  (v_flex/h_flex, Button/Link/Checkbox/Switch/TextView/Tabs/
  Tab/Progress components), plus node-ish modules (`fs/promises`,
  `net`, …) that rtui does not provide. Fluent element methods
  return the element; a string child is text. Shipped mods
  (`defaults/mods/*/main.js`, e.g. toast) subclass `View` and
  chain pixel styles (`.px(18).gap(12).bg(t.popover)
  .hover(...).on_click(...)`).
- `docs/commands.md` (675 lines, generated): `hc ls`, `hc run --on`,
  `hc attach`, `hc exec`, `hc send`, `hc read`, `hc connect`,
  `hc schema`, `hc machine ls`, … No `hc invite` CLI listed there,
  though `network.invite.*` exists in RPC.
- Live updates (schema + `schema/README.md` Events, checked
  2026-12-11): `events.subscribe {terminal?, children_of?,
  labels?, docs?}` replies `{seq, terminals, channel}` —
  `channel` is null in plain mode and the connection then
  carries only notifications (`event` / `heartbeat` every
  15 s / `missed` + fresh snapshot), no id on notifications.
  Event types: created, lost, restarted, keep, finished,
  removed, status, turn, title, labels, size, foreground, doc.
- Socket paths (upstream herdr-core rule): `$HC_SOCKET` overrides;
  else `socket` in herdr-core `config.toml`; else
  `$XDG_RUNTIME_DIR/herdr-core/<session>.sock`, else
  `/run/user/<uid>/herdr-core/…` when it exists, else
  `${XDG_STATE_HOME:-~/.local/state}/herdr-core/<session>/` —
  then labelled fallbacks for a core started under another
  environment. Session from `$HC_SESSION`, default `default`.
  Binary discovery also follows upstream herdr-app: settings
  `core` key, PATH + usual install dirs (`--version` checked),
  bundled core, login-shell PATH; `herdr-rtui --debug` traces it.

Verified live (upstream `hc` 0.1.23): `terminal.list` decoding,
`terminal.read` polling, `terminal.send` line submit,
`events.subscribe` updates, and framed `terminal.attach`
(raw keys, vim insert/resize/exit, VT grid cursor).

Unverified / not claimed:

- Attach on non-selected split panes and inside main-place mod
  layouts (those still poll `terminal.read` + draft row); agent-TUI
  behavior under attach beyond shell/vim/less basics. The adapter
  decodes defensively and falls back to polling + draft.
- Windows live `hc` on a real device (`hc connect` transport +
  auto-launch implemented and CI-smoked, refs #719; human
  machine evidence pending). Invite expiry, non-admin peer
  rights.
- Anything in the Google AI Mode proposal beyond the above
  (crate layout, compatibility claims) — treated as design input,
  not fact.

The socket adapter itself only connects to an existing socket, with an
800 ms read timeout. Separately, TUI startup auto-launches `hc` when no
socket answers (unless disabled; `--check` / `--snapshot` / `--demo`
never launch) — see the install section above.

Architecture, from where you sit (Rio) down — name at each
block's top-left is whose it is, what it does below; bottom
blocks split, faces are replaceable:

```text
Rio · where you sit — your terminal, typing never stolen
├─ ours · TUI face — Ratatui below, Zellij style here only
├─ ours · web face — dashboard, declarative cards
└─ DeskDive vendored · desktop face — HUD phase, Stop switch, pencil ask
ours · daemon brain — one brain, every face renders it
   (QuickJS mods into the core: roadmap, not shipped)
├─ upstream · herdr-core (hc) — live terminals + agents
└─ roadmap · Pi built-in — agent in daemon QuickJS, not shipped
```

## Roadmap

See [docs/roadmap.md](docs/roadmap.md) — shipped 0.3.0 base,
next slices (QuickJS into daemon core, thin TUI, Pi built-in),
and what stays UNVERIFIED until a real run proves it.

## Next steps

1. **Windows live hc device evidence** — verify the `hc connect`
   transport + auto-launch on a real Windows machine (refs #719).

## Credits / inspiration

- [Zellij](https://zellij.dev/) — a great terminal workspace
  project; its pane border style (rounded corners, title in the
  top border, focused pane highlighted) is the inspiration for
  herdr-rtui's default borders above, and its stack mode inspired
  the view-only stack toggle (`prefix+Shift+s`).
- [herdr-app / herdr-core](https://herdr.dev/) — the app this
  client complements on headless machines, and the source of the
  config/mod formats rtui reads. herdr-core is a separate
  Apache-2.0 project by the herdr team; Linux/macOS archives and
  npm installs bundle an unmodified herdr-core binary, with its
  LICENSE + THIRD-PARTY-NOTICES in licenses/herdr-core/ and
  version/SHA-256 matching the upstream release manifest.
- [Ratatui](https://ratatui.rs/) — the character-cell UI library
  everything here is drawn with.
- [Gemini](https://gemini.google.com/) (Google) — the idea for
  this project was shaped in conversation with Gemini / Google
  AI Mode before a line was built (see the story below), and
  Gemini later suggested the Critic → Evidence → Fix loop behind
  our self-review / `scripts/verify-real.sh` gate. Thank you for
  helping us think it through — and for insisting "looks done"
  is not done.
- [pairmux](https://github.com/treeleaves30760/pairmux) — persistent
  terminals for AI coding agents, with human takeover and
  hand-back, by a colleague and good friend. Its handoff design
  (watch, take over, hand back with a note; never auto-answer a
  secret prompt) is an inspiration we are learning from — see
  [docs/pairmux-learning.md](docs/pairmux-learning.md). Thank you
  for building in the open.

## How this was built — true vibe coding

This project was not planned in a doc. It happened in one evening
of talking, mostly by voice from a phone, on 2026-12-11.

It started with a simple constraint: **herdr-app is too slow on a
headless, no-GPU machine.** A GPU app on software rendering is the
wrong shape for that kind of environment. A terminal client that
draws character cells is the right shape.

So instead of forking herdr-app, I took a conversation I'd been
having with Gemini (Google AI Mode) — "is it possible build an herdr-tui
built also support mod but just for ratatui", "I like 1+3",
"could we create ratatui-shell", "or a whole new project?" — and
dropped the link into the chat: *instead herdr-app, how about this?*

From there it was pure vibe coding, in the honest sense:

- I said "scaffold the herdr-rtui MVP for me", and Muse
  (Meta's personal agent) checked what herdr-core actually exposes
  before building on a guess, then scaffolded this workspace:
  ratatui-shell, the TUI, QuickJS mods with hot reload, an hc
  adapter with clearly-labelled demo fallback, and unit tests.
- I said "create a repo for it" — public. The GitHub connector
  couldn't create it (403), so it was created through my browser
  as jshawnwang, and the files were uploaded the same way, directory
  by directory, because connector push was blocked too. Even
  `.gitignore` had to be recreated in the web editor. Nothing about
  that was clean; it worked anyway.
- I said "also build GitHub action to unit test" — so CI runs
  `cargo build` + `cargo test` on every push. First run: green.
- I said "use GitHub action to do for it and take snapshot maybe
  with asciinema" — so `--snapshot` was added, and a second
  workflow records the real TUI with asciinema and uploads
  `snapshot.txt`, `check.txt`, and `herdr-rtui.cast` as an artifact.
  First snapshot run: green in 38s.
- And then: "update the readme about how we built the project.
  For me it is a true vibe coding." So this section exists.

No roadmap meeting, no spec, no pretending the AI-generated parts
were hand-crafted line by line. A human with a direction, talking to AIs, steering, correcting typos and wrong
turns ("Heather Cole" was herdr-core's herd invite, not a person),
insisting on tests and a snapshot so it had to prove itself in CI.

What it is not, yet: tested against a real `hc`. That is
the next step, and it may break assumptions in the adapter. The
vibe got it built; verification is what will make it real.

— Shawn (jshawnwang), 2026-12-11

Update: it was then tested against a real upstream `hc` 0.1.23
(issue #3), shipped as v0.1.0, and grew to v0.2.15 — see the
changelog. The vibe got it built; verification made it real.

And the verification itself got help: when the project kept
shipping things that were "good for demo" but not quite real,
Gemini suggested a closed loop — Critic → Evidence → Fix — with
one deterministic gate before anyone may claim done. Adapted to
this repo, that became `scripts/verify-real.sh` plus the critic
pass in `AGENTS.md` / `docs/self-review.md`: evidence per claim,
anything not run labelled `UNVERIFIED:`, demo never upgrading a
live claim. So the story is honestly multi-AI: Gemini helped
shape the idea and later how we check ourselves, Muse built
and maintains it with me steering, and a human still decides
what is ready. Thank you, Gemini.

Then the cast grew, and my wife looked over and asked the obvious
question: *"Who are you chatting with?"*

Fair question. The honest answer took a while: Gemini helped shape
the idea, Muse was building it with me, and then **麻糬** — another
Muse, on my wife's phone — started reviewing the result and filing
issues labelled 麻糬檢查 ("麻糬 checks"). Not gentle ones, either:
real P1s about git config execution, socket impersonation, and
QuickJS running without caps. Meanwhile a colleague and good
friend's [pairmux](https://github.com/treeleaves30760/pairmux) kept
showing us how human takeover and hand-back should feel.

So now the code reviews arrive from my wife's phone, the ideas
arrive from Gemini, the building happens with Muse, the inspiration
arrives from a friend — and a human still decides what is ready,
what ships, and when to stop for dinner.

If my wife asks again who I'm chatting with, the honest answer is:
everybody. Thank you, 麻糬 — and thank you to my wife for lending
her Muse to the project.

## License

Apache-2.0. See [LICENSE](LICENSE).
