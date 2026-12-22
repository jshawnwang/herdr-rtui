# Changelog

## Unreleased

### Added
- Mod button click feedback (refs #571): every clickable mod button gets host hover (selection highlight + underline) and pressed (reversed while held + brief flash after a landed click; `"motion": false` = held only) by default — dock, pane, and overlay mods, no opt-in, label-extent paint only so layout never shifts, disabled buttons get none. Active panel/toggle state is mod-marked (`button(label, action, {active: true})` / `.selected(true)` / `.active(true)`, accent-highlighted at rest; host never guesses from last click); gpui `.active(|s| ...)` captures a custom pressed style. Causal-graph marks current panel (graph/proof/unknowns/mermaid), filter/ascii state, and selected step. Keyboard path and click dispatch unchanged; flash expiry is one deadline wake, idle CPU unchanged. Docs EN/繁中 parity. UNVERIFIED: Android touch, light theme on a real terminal.
- Causal-graph flowchart pixels (refs #567): graph panel (button + Enter cycle detail/graph/evidence/unknowns/mermaid) draws the flowchart as SVG pixels in Rio/kitty — layered TD layout, rect/diamond, grey arrows, status colours ok/bad/unknown/info, yes/no edge labels, readable stroke-font label paths (host resvg has no fonts; zero binary-size font cost, non-ASCII labels degrade to `?` in pixels, full text stays in stepper/Mermaid). New rtui-extension inline `image({svg, alt, w, h})` (upstream `image()` is asset-path only; compat cost in mod-compat EN/繁中): 64 KiB cap, panel cap 96x32 cells (file image/svg keep 32x6), allocated-rect two-frame upload + one pending redraw frame, letterboxed, content-hash cache (static panel never re-rasterizes/re-uploads, idle CPU unchanged), external references dropped by refuse-resolvers, `data:` href refused, scripts never run. Non-graphics/`mod_graphics` off/snapshot/demo: honest alt + stepper, never blank. Fixes large-pane button stretch (weight-0 intrinsic button width in h_flex, opt-in) and mod JS-error paths (null-graph guards, flowchart failure panel). Docs EN/繁中 parity. UNVERIFIED: kitty terminal itself, Android, Windows/macOS, light theme.
- Space stack (refs #556): clicking a space name — or `~` in COMMAND — enters a view-only stack of that space's live panes (sidebar order, repo space includes all worktree groups; title rows + one expanded, current/last-used/first pane expanded). Only the `▾`/`▸` icon folds now (`h`/`l` stays; supersedes name-click fold); in TYPE `~` reaches the program. Nothing persisted, tabs/layouts untouched, exit restores the exact tab + pane; `Alt+Up`/`Alt+Down` + `prefix+j`/`k` cycle, title click expands, `cd`/spawn in joins, `cd` out/close leaves, 1-pane space has no title row, large spaces cap titles at half height with `+N more`, `prefix+c` spawns in the space's directory joining expanded (new pane expanded), explicit split beside/below while stacked refused view-only (`~` exits, then split; tab tree never silently mutated), zoom returns to the space stack, double-click rename + empty-bookmark spawn preserved. Docs EN/繁中 parity. UNVERIFIED: cross-machine, Android, Windows/macOS.
- Causal-graph viewer mod (refs #558): read-only `causal-graph/v1` JSON stepper in the gallery — numbered steps with status/confidence, wrapped detail, evidence and honest-unknowns panels, `!n` badge, j/k/arrows + click, Enter cycles panel, Esc clears filter, `prefix+]`/`prefix+[` jumps bad-or-unknown, filter/reload/ascii buttons. Loads `causal-graph.json` from the selected terminal's workdir via guarded `readFile()` (or click-picked workdir JSON / overlay `props().path`); synthetic sample otherwise, invalid file shows the error with a next action, never a silent sample. Mermaid export (flowchart text with ok/bad/unknown/info classes, copyable panel; no write-file host API) and subset import from workdir `.mmd` (unsupported line = load error naming it; imported steps confidence unknown, no invented evidence; round-trip tested). No network, no domain logic. Also fixes focused-mod plain Enter dispatch (`key:enter` was documented but unreachable). UNVERIFIED: herdr-app GUI, Android, real trace file.
- Agent-made worktree lifecycle (refs #553, slice 2): `herdr.worktree` gains `params.name` agent-helper form (path `<worktrees.directory>/<repo-slug>-<hash8>/agent/<name>`, branch `agent/<name>`, provenance marker in the gitdir; job/worker form unchanged), `/helper <name>` creates one and spawns a helper agent (master's program, labelled `helper-<name>`, never master — ask routing excludes agent-made helpers), collect records the collected head, guarded remove keeps + warns on dirty/uncollected commits, unknown provenance (plain `git worktree add`) is treated human-made and refused, branch deletion `branch -d` only. Docs EN/繁中 parity. UNVERIFIED: real agent kinds, cross-machine, Android.
- Repo space + worktree groups (refs #553, slice 1): space = machine + repo when the pane dir is inside a git repository (identity = git common dir; every worktree/subdir one space, second clone differs, submodule its own; outside git exact-dir unchanged; remote/unknown git state falls back to exact dir, never guessed). Sidebar shows `↳ branch` groups (ascii `>`), panes shifted one level under their group, folded space/group keeps count + `◆n`, group fold via `↳` click and `h`/`l`, j/k follows group order. Git detection is pure filesystem, cached per cwd — cd polling never forks `git`. `?ask` default target is the repo master (main-worktree agent preferred); overlay shows origin group, delivered origin gains the branch group. Persisted `folded_spaces`/`space_names`/`bookmarks` exact-dir keys migrate to the repo space. Detached HEAD label `detached <short-sha>`, bare repo `bare`. Agent-made lifecycle is slice 2. Docs EN/繁中 parity. UNVERIFIED: remote machines, Android, Windows/macOS.
- Pinned mods in the status bar (refs #557): `--pinned-mod <name|path>` (repeatable) or settings `"pinned_mods"` (string or `{mod,icon,ascii,label,show}`; icon/ascii/label from `mod.json`, config wins, else `◆`/`M`) pin up to 4 icon+badge buttons left of the `≡` menu, overflow named in the config report + menu row, never silently dropped. Click switches the one running dock mod; click active hides it (keeps running hidden, badge/warning stays live, focus returns to the pane); click again shows. A pinned mod's `setBadge` rides its button and is retained across hide/switch/picker-None (non-pinned badge behaviour unchanged, shown left of the pinned buttons). Active+visible persist in settings `pinned_mod_state` (first run: first `show` pinned shown; remembered off stays off). `prefix+m` toggles the first pinned when pinned are configured (picker in the `≡` menu; new bindable `pinned_mod`/`pinned.mod`, user binding wins), otherwise the picker as before. Widths 60/80/100: status segments shrink first, buttons that cannot fit collapse to a named `+N` overflow; `click_bar: "off"` keeps buttons visible (keyboard/menu toggle), `show_status_bar: false` hides them. Switch failure keeps the previous dock/badge and warns on the button. Docs EN/繁中 parity. UNVERIFIED: Android touch, herdr-app GUI, real-terminal emoji width.
- Agent pane marker + ask identity (refs #551): sidebar/stack title icon cell is `◆` for an agent pane (ascii `@`), replacing the status symbol — colour carries status (green live/working, amber pulsing blocked, dim idle, red error), a working agent keeps `◆` (no spinner), plain shells unchanged, custom names kept, pane header/status bar unchanged; folded space/machine rows show `◆n` when agents > 0. `?ask` overlay shows source → target before Enter (`?ask shell12 → ◆shell34·t9 · @ pick · Enter send`, no-agent wording when none), delivery is `[ask · shell12·t4 · ~/proj · human] …` (origin only; dest in overlay + toast), toast `ask sent shell12 → shell34`. Reuses existing detection (#533), no new detection. Docs EN/繁中 parity. UNVERIFIED: real agent kinds beyond the heuristic, cross-machine, Android, light theme.
- Native bundle host APIs (refs #537): typed `herdr.bundle(action, params, {timeoutMs})` for trusted mods (rtui extension, no upstream equivalent — compat cost stated in mod-compat EN/繁中) so a QuickJS mod can self-upgrade a local bundle directory with no external runtime and no curl/tar/sha256sum: fetch (https only, http loopback only for tests/local mirror, redirects re-validated, size cap 256 MiB default/1 GiB hard, sha256 verify, cache/delta on matching on-disk artifact, `.part` + atomic rename), sha256, extract tar.gz with path jail (absolute/`..`/link/device entries refuse, setuid stripped, exec bits kept, caps), read/write (atomic), stat/list/mkdir/copy/rename/remove, flip (staging→current, old→previous, restore on failure), swap (rollback), chmod. All paths jailed to absolute `params.root`; unknown action/param reject; named failures; ops serialise; demo/check/snapshot reject. Docs EN/繁中 parity (README, mod-compat) + user guide. Proxy env + OS trust store honoured. Headless `--run-mod <path> -- <args>` CLI entry (`herdrCliMain`, bundle+exec live, hc/worktree/llmComplete reject named headless) for no-runtime bundle lifecycle. Real-run verified: real hc + built rtui, loopback fake + actual dev artifact https fetch/sha/extract/run. UNVERIFIED: GUI/real-machine run, Windows/macOS runtime, direct-connection https.

### Fixed
- Space-stack switch lag (refs #566): a draw re-derived every terminal's space ~40 times (sidebar/tabs/status/stack), ~14 ms of a 20 ms frame at 80 panes, paid on stack enter/exit and every keystroke frame. `spaces()` is now fingerprint-cached (2 s TTL matching git-detect; status/cwd/bookmark changes invalidate), and key-release events no longer cost a full redraw. Enter/exit first paint and settle drop accordingly; idle CPU unchanged. UNVERIFIED: reporter's VM until retested there.
- Idle CPU (refs #564): the TUI loop no longer redraws and re-derives every frame while idle — dirty-frame skip (draw/sidebar/space derivation only when input, attach data, hc events, mod timers, or a time deadline changed something), `herdr_data` built only when a mod/overlay needs it (report markdown once, exe dir cached), mod hot-reload mtime stats on a 500 ms cadence with JS tick only when due, foreground-event re-snapshots coalesced to 500 ms with unchanged snapshots skipping output/mod-data/draw, agent detection cached per pid pair (1 s) with the process-children index built once per enrich, and no-sharing cores re-probed every 30 s instead of 2 s. Idle output drops to near 0 B/s; typing echo, motion spinner, mod timers/clocks, hover tooltip, `cd` space-move, space-stack and pinned-mod badge keep working. Regression guard: `scripts/test-idle-cpu-pty.py` in the verify-real gate. UNVERIFIED: reporter's machine until retested there.
- Ask/command sigil space (refs #526): input/header/pill/hints render `/handover`, `?question`, `?ask`, `/commands` with no space after the sigil (was `/ handover`, `/ commands`).
- Windows build (refs #539): `hc::rpc_call` was `#[cfg(unix)]`-only while sharing/hello callers in `main.rs` were ungated, so `x86_64-pc-windows-msvc` failed to compile (E0425 x4) and v0.2.11 shipped without a Windows archive. Added a `#[cfg(not(unix))]` stub returning the honest `hc Unix-socket transport not available on this platform` error; all callers already handle `Err`. Full-matrix then showed Windows Build PASS but 7 unit tests failing on Unix-path assumptions (`Path::is_absolute("/tmp/...")` is false on Windows); `hc::is_abs_dir` now accepts Unix-absolute dirs as absolute identity (remote Unix dir from a Windows client), used by space identity + spawn cwd. UNVERIFIED: Windows live-hc/sharing (transport unavailable there) until human run.
### Changed
- `?ask · /commands` (refs #526): COMMAND `?` asks an agent (`:` free, hints `?ask`), `/` opens grouped agent-action picker (Agent `handover` first, rtui `split`/`name`/`help`, no `/space`), Up/Down/Tab/Enter/click/wheel/Esc, no underline on `?`/`/` lines, help `/help`+`prefix+?`+menu. Docs EN/繁中 parity. UNVERIFIED: real agent kinds, cross-machine ask, Android touch picker.
- Download page: 'Latest stable' points at v0.2.11 (EN/繁中, refs #535); dev stamp example rolls to 0.2.12-pr538.
- Wrapper agent detection (refs #533): a known agent behind a wrapper process (shell/script/node/python) is identified from the pane's local process subtree (descendant + cmdline) and labelled for ask routing/master, the `@` picker, and the HANDOVER pill; settings `"knownAgents": ["my-agent"]` adds custom names. Plain shells and unknown children are never guessed (an agent name as a plain argument does not match); remote panes are not scanned. Docs EN/繁中 parity. UNVERIFIED: cross-machine process visibility, non-Linux cmdline (comm only), agent kinds beyond known/custom names.

## 0.2.11 — 2026-12-20

### Changed
- Layout model (refs #497): Space = machine + exact directory (`cd` moves the pane to its root-cwd space), Tab = pin + layout (may mix machines), fish-style space labels, fold/recent ordering, `prefix+n`/`prefix+Shift+N` naming, bookmark directories (empty bookmark spawns a shell, removing a bookmark never kills panes), persisted tabs/layouts with explicit close semantics, add-pane and move-to-tab pickers, and drag a sidebar pane to an edge to split, centre to swap, or onto a tab to move. UNVERIFIED: real tcsh/remote drag paths and mouse-warn/busy/remote-kill edges until human review.
- HANDOVER (refs #525): `prefix+o`/`/handover`/menu toggles agent writer per pane, pill `HANDOVER · <agent>` vs TYPE human writer, per-pane remembered; human typing/paste/program-mouse held with hint and never injected, click inside watch-only never click-to-steal, explicit hand-back to TYPE, ask unchanged (not takeover), bindable `handover`, keys.json meanings unchanged. Deferred: agent takeover-request/consent, secret-prompt auto hand-back, summary/evidence capture, cross-machine hc enforcement, lock. Docs EN/繁中 parity. UNVERIFIED: cross-machine enforcement, agent request protocol, secret prompt, Android, real tcsh, WM chords, light theme.
- Smart Esc (refs #525): TYPE at a shell prompt Esc=COMMAND; TYPE in vim/less/full-screen/unknown/ssh/nested/agent Esc to program, never stolen; pill shows `TYPE · shell · Esc=COMMAND` vs `TYPE · vim · Esc=vim` at 60/80/100 cols before pressing. Detection: hc foreground process + alternate screen + prompt-looking last line, unsure passes Esc. Bindable `smart_esc`; COMMAND/ask-line/locked Esc unchanged; lock/HANDOVER later. Docs EN/繁中 parity. UNVERIFIED: real tcsh vi-mode, ssh/nested, Android, WM chords, light theme.
- Ask/command line (refs #526): in COMMAND, `:` asks an agent and `/` runs rtui verbs (`split`/`name`/`help`/`handover` hint), Esc cancels, Tab completes/chips, Up/Down history, returns to previous mode, pill `COMMAND · ask`/`COMMAND · command`. `@` inline grouped picker (Files/Agents/Spaces/Panes/Machines, fuzzy, max 8 rows, click, recent first) with identity chips; file chips are path references only. Labelled ask delivery to the space master (selected agent, else first agent in the space) or picked `@agent`; no agent/unknown/ambiguous `@` sends nothing. Master registry, delegation, file content upload, Smart Esc/lock/HANDOVER are later slices. Docs EN/繁中 parity. UNVERIFIED: real agent kinds, cross-machine ask, Android touch picker, large-repo file listing performance, real tcsh, WM chords, light theme.
- Modal input slice 1 (refs #525): start in COMMAND (first-run pill exactly `COMMAND · i or click pane to type`); `i` / Enter or click inside a pane enters TYPE with plain typing unchanged to the program, prefix or click outside returns to COMMAND. Sidebar/picker/help/menu are COMMAND, each pane remembers its mode across focus changes, navigation/close land COMMAND, spawn/picker landing in a pane lands TYPE, rename returns to the previous mode, unknown COMMAND keys hint and never leak, paste/program mouse only in TYPE (first COMMAND click inside is not sent to the program), and the pill always reads `TYPE · <thing>` or `COMMAND · <thing>` at 60/80/100 cols. New bindable `mode_type`/`mode_command` actions and `"start_mode": "command"|"type"` escape hatch; existing `space_new`/`prefix+n` naming meanings unchanged; plain `i` replaces the old machine-invite hint key (invite RPC still unverified/unsent). Smart Esc, lock variant, and HANDOVER are later slices, not shipped here. Docs EN/繁中 parity. UNVERIFIED: real tcsh, Android touch, WM chord delivery, cross-machine, light theme until human review.
- Merged top row (refs #487): single pane and stack expanded pane give the pane-header row back to the pane (+1 content row; attach size, selection and click geometry agree), focused-pane icons `⚑ ▤ | - ↗ ×` move into the tab row in fixed slots right of center with three clear cells before the main tab (main does not move, close-pane `×` never reads as tab close `×`), `+` sits right after the brand (`>_ + 1lc …`), and the sidebar tree starts at the top with no `machines` header word (scroll arrows stamp at the tree's top-right). All six icons fit at 60 cols (maximize no longer drops there); dim tiny pane-id sits just left of the merged cluster (click copies `host·pane-id`), split view keeps per-pane headers, zoom and hidden-tab-bar keep the header, share/read-failed/scrollback state shows left of the pane-id only while true. Keyboard unchanged, plain typing never stolen. Docs EN/繁中 parity. UNVERIFIED: Rio/Android/other outer terminals until human review.
- Sharing preflight (refs #483): before share create/list/revoke/extend rtui checks `hello` features for `share`; an old/official hc server now gets an honest migrate message (`./herdr-core server restart` beside herdr-rtui, terminals keep running via holder, verify `./herdr-core share ls`) in the dialog/shares list instead of raw `share.create: unknown method`, and `share.*` unknown-method errors map to the same message as fallback. Docs EN/繁中 troubleshooting. UNVERIFIED: old-official -> fork `server restart` migration on a real machine, real second device/LAN.
- Share result dialog shows the full invite link text beside the QR (refs #480): wrapped with no truncation at 60/80/100 cols (stacked link-first when narrow, `j`/`k`/wheel scrolls short frames), shown-once secret warning kept, `c` or click copies the exact invite via OSC 52; local and LAN invites alike. Previously the invite row was ellipsized to the dialog width. Docs EN/繁中 parity. UNVERIFIED: real second device/LAN, Android guest.
- Linux archives now bundle our fork hc (jshawnwang/herdr-core, immutable per-commit `dev-<short12>` pin + sha256, fail-closed) instead of the official core, so pane sharing and Tailscale machine routes work out of a downloaded dev/release archive with no separate hc install; `licenses/herdr-core/VERSION.txt` names the fork commit. macOS still bundles the official core (fork publishes no macOS build yet) and fork features there need a user-installed fork hc. A user-installed `hc`/`herdr-core` on PATH still wins everywhere. Docs EN/繁中 parity. UNVERIFIED: macOS/Windows runtime, real second device/LAN.

### Added
- Causal-graph flowchart pixels (refs #567): graph panel (button + Enter cycle detail/graph/evidence/unknowns/mermaid) draws the flowchart as SVG pixels in Rio/kitty — layered TD layout, rect/diamond, grey arrows, status colours ok/bad/unknown/info, yes/no edge labels, readable stroke-font label paths (host resvg has no fonts; zero binary-size font cost, non-ASCII labels degrade to `?` in pixels, full text stays in stepper/Mermaid). New rtui-extension inline `image({svg, alt, w, h})` (upstream `image()` is asset-path only; compat cost in mod-compat EN/繁中): 64 KiB cap, panel cap 96x32 cells (file image/svg keep 32x6), allocated-rect two-frame upload + one pending redraw frame, letterboxed, content-hash cache (static panel never re-rasterizes/re-uploads, idle CPU unchanged), external references dropped by refuse-resolvers, `data:` href refused, scripts never run. Non-graphics/`mod_graphics` off/snapshot/demo: honest alt + stepper, never blank. Fixes large-pane button stretch (weight-0 intrinsic button width in h_flex, opt-in) and mod JS-error paths (null-graph guards, flowchart failure panel). Docs EN/繁中 parity. UNVERIFIED: kitty terminal itself, Android, Windows/macOS, light theme.
- Mod host API upstream alignment (refs #413 #416 #417 #418 #423 #424): real `Input`/`Textarea` typing, `home()` returns the real user home, `hc(argv)` execs the discovered hc like upstream, `herdr.run` command dispatch, and a generated mod-compat inventory + golden-mods gate (`docs/mod-compat.md` EN/繁中). UNVERIFIED: shipped-mod `herdr.run()` in herdr-app GUI.
- Design principles + architecture docs EN/繁中 (refs #498 #500 #502 #511 #512 #516 #522 #530): principles and tech-architecture pages, consistent Space/Tab/Pane vocabulary, real screenshots with a kitty paint-clock example, agent-communication principle (WIP), and a re-recorded README/mainpage demo cast.
- Paint-clock kitty pixels (refs #513): mod `canvas()` / `paint_path` shapes now render as kitty true pixels when the outer terminal answered the kitty probe, braille fallback otherwise — same allocated cells, no layout jump, smooth per-shape colors (paint-clock hands). New `"paint_graphics": "auto"` (default; follows `mod_graphics`) `| "kitty"` (canvas pixels whenever the probe answered) `| "braille"` (never kitty for canvas); invalid values reported in `--check`, fall back to auto. First frame / resize frame is braille while the canvas rect is recorded, then pixels at exactly that rect; caps 80x40 cells / 8 live uploads, over cap stays braille; demo/snapshot/check stay braille. Gallery/mods/README paint-clock claims corrected: herdr-app install is not verified (`setInterval`/`add_circle`/percent-paint gaps named in the mod header), no longer claimed as installing in both. Docs EN/繁中 + user guide parity.
- X-style chrome hover + x3 tooltip (refs #486): all chrome icons (pane header pin/stack/splits/zoom/close, tab +/x, mod picker/close, status menu/sidebar/CM/mod badge) rest dim; hover turns vivid (close red on hover only) with a halo into the existing padding cells and a heavier glyph where font-safe (x->heavy x, |->heavy bar, -->heavy bar, +->heavy plus, menu->heavy menu; `icons: ascii` colour+halo only), press brighter, disabled dim with the honest reason; A+C animation stepped (touch vivid+halo -> lift heavier glyph+ring -> dwell tooltip, one ripple ring on click, no bounce, `"motion": false` stills it). After a ~350 ms dwell (sweeping never flickers) a floating tooltip next to the icon shows it at ~3x over `label · shortcut`, clamped inside the frame incl. right-edge close and status bar, overlay only (layout never shifts, typing never stolen; stable under a 1-cell drift — wider hover zone around 1-cell icons with click/press staying exactly 1 cell, tooltip box itself hoverable and click-swallowing, ~300 ms grace after leaving icon+box with instant restore on re-entry, shorter tooltip label with the long form kept in the status hint; click dismisses until re-hover); real x3 pixels in kitty terminals via the mod-graphics resvg + virtual-placement path (refs #465/#456, built-in stroke icons, tinted, deleted on hide/quit), heavier-glyph+halo fallback elsewhere honestly not x3. Status-bar hint shows until the tooltip takes over (one hint source). `click_bar` compact/off respected, quit menu-only. Docs EN/繁中 parity. UNVERIFIED: kitty/Rio x3 paint on a real terminal, Android touch hover, other outer terminals.
- Sharing UI (refs #472, slice 2b): host share dialog from `≡` menu (mode view|pointer, ttl 15m/1h/8h default 1h, route local|LAN, guest label; QR + invite shown once, `c` copies), pane header `↗ guest·mode·remaining`, shares list with revoke/extend-1h/host-pointer opt-in (default off, `"share_host_pointer": true` starts on); guest join by invite paste with LAN TLS fingerprint pinned from the invite and verified before the token is sent, banner `👁 mode·pane·countdown`, letterboxed host grid, honest expired/revoked/wrong-invite states, guest typing/paste never sent to the host; pointer presence rendered (coloured cursor+label, ping, highlight), guest publishes pointer-mode only coalesced, view sends nothing. Enforcement stays in hc (fork share slices 1a/1b/2a). Docs EN/繁中 parity. UNVERIFIED: real second device/LAN, Android guest, framed relay.
- Debug overlay (refs #470): `prefix+Shift+d` / `≡` menu toggles a temporary DBG panel over the pane — hc state/machine, socket with home masked as `~`, events state + reconnect count, last event type + age, mod reloads/timers, last action, measured draws/s + frame ms (event-driven, idle reads low, never a fake 60), version stamp, terminal vs focused-pane size. Session-only, zero cells while closed (no chip/status change); `"debug_overlay": true` starts it on, `debug_overlay` in keys.json remaps/disables; while open it captures keys, Esc/toggle/click-outside closes; 60 cols narrows the panel and drops fps/version rows first; `icons: ascii` respected; demo/no-hc named with next action. Separate from `--debug` discovery trace. Docs EN/繁中 parity. UNVERIFIED: real-terminal run until human review.
- Mod svg/image real pixels (refs #465, slice 3): in kitty terminals `svg(path)` rasterizes as a theme-tinted alpha mask (inherited fg) and `image("chart.svg")` in source colors, uploaded as PNG virtual placements and painted as placeholder cells in the slice-2 reserved rect (dock + overlay, scroll/clip like text, delete on close/resize/reload/quit, one shared outer-id allocator with pane graphics). resvg minimal (no text/fontdb/system fonts, external refs + `data:` refused by resolver override, scripts never run, `<text>` needs text-to-path v1), caps: svg 2 MiB, raster 1024px, 32 live, 16 MiB cache; over cap / PNG / JPEG / unparseable stays glyph fallback. `"mod_graphics": false` opts out (default on, probe shared with pane_graphics); --check/--snapshot/demo never rasterize or upload. Rio paint verified via FakeX harness (icon + chart + overlay + scroll); Shawn real-machine run still welcome. UNVERIFIED: herdr-app GUI side-by-side, Android device, hover bg through transparency.
- Mod svg/image layout reservation (refs #465, slice 2): `svg(path)` / `image(path)` now carry their asset path as distinct node kinds (svg = theme-tinted icon mask upstream, image = full-color), `.w()`/`.h()`/`.size()` on them carry requested px size instead of flex weight, and layout reserves capped cells (32x6 max, 18px icon default, 10x20 fallback cell) with glyph fallback (◆/▦, ascii `*`/`#`) in the reserved rect — same reservation live or fallback, so no layout jump. A missing/refused asset (`..`/absolute refused, resolved against the mod root) names the file (`▦ chart.svg`) instead of a silent blank. Button keeps svg/image children in order and renders `[ <image cells> Label ]`, whole row(s) clickable (#429 label/click preserved in fallback). JSON-tree mods: new optional `src`/`px_w`/`px_h` fields, old trees parse unchanged. Real-pixel rasterize is the next slice; this slice never rasterizes or uploads. UNVERIFIED: herdr-app GUI side-by-side, Android device.
- X window in a pane, rtui primitive (refs #468): gesture-bound mod host API `herdr.xWindowCapture({windowId})` / `herdr.xWindowStop()` (rtui-only; timer/render/load throw) and `--x-window <xid>` CLI test trigger show one X11 window live over the selected pane interior, view-only, via Rio's capture protocol (private APC, rect in cells). rtui probes Rio support at startup and is the sole emitter; pane-program forged capture sequences are stripped in the graphics stream parser (counted, split-chunk tested). Capture hides under modals, rect follows resize/zoom/stack, stops on pane/tab/space/machine switch and quit; non-Rio outer terminal gets an honest status message. Focused-mod plain keys: `j`/`k`/arrows/Enter/Esc dispatch to `action("key:j")`-style handlers when the mod pane is focused and no Input owns typing (no handler = existing navigation). No picker mod shipped. `"pane_graphics": false` still opts out of pane kitty graphics (probe runs for the capture query, kitty caps cleared). UNVERIFIED: real Rio capture run (Rio side + human), herdr-app/Android/remote/share.
- Pane kitty graphics (refs #456): programs in the attached (selected) pane can show kitty images. rtui probes the outer terminal once at startup and answers the kitty query only when the outer terminal answers kitty itself — never a lying OK. Images are stored viewer-side with remapped ids (clone per placement), direct transmission only (`t=d`; file/shared-memory/temp-file refused), per-image/total/count caps with eviction, scoped deletes (a pane `d=a` deletes only rtui's clones, never outer images it does not own), and rendered as unicode-placeholder cells in the VT grid so scroll/resize/split/stack clip like text and pane switch/detach/quit delete the clones. Labelled limits: attached pane only (non-selected splits poll, no image; no replay from before attach), outer terminal needs kitty + unicode placeholders (not reliably detectable — kitty without placeholders shows blank reserved rows), sixel/iTerm2 not yet, program-emitted placeholder placements (`U=1`) unsupported this slice, selection copy includes placeholder characters. `"pane_graphics": false` opts out (no probe, query unanswered, programs fall back). Docs EN/繁中 parity. UNVERIFIED: real outer terminal paint until human run, Android/unkernel outer, remote-machine pane, animation frames.
- Space instances (refs #459): a space is an instance, not a path grouping — `prefix+n` instantly creates a new space at the current pane's recorded path (hc record cwd; live `cd` untracked and never moves a pane), spawns its first pane there, switches to it in a new tab, focus in pane, sidebar row inline-renames with the folder name pre-selected (typing replaces, Enter/Esc keeps; no picker). Same workdir can hold many spaces, duplicate names allowed with no `·2` suffix; identity + name persist in hc terminal labels (`rtui.space.id`/`rtui.space.name`, verified hc 0.1.23 spawn/list/update) and survive restart. `prefix+c`/splits/new tab inherit the space (legacy spaces adopted into an instance with same membership on rename or pane-add; unlabelled terminals otherwise keep derived grouping). `prefix+,` / double-click sidebar name / `≡` menu renames later; `Alt+Shift+Up/Down` cycles same-name instances as distinct spaces (fold/color/active distinct). Default `prefix+n/p` tab-cycle removed: tab cycle is `Alt+Left/Right` only, `prefix+p` released, `tab.next`/`tab.prev` stay bindable; new `space_new`/`space_rename` actions remap/disable in keys.json. Docs EN/繁中 parity. UNVERIFIED: Android, other platforms (cross-machine creation verified two-core, refs #461).
- Alt pass-through status hint (refs #452 follow-up): nothing-to-switch Alt direction chords still reach the program untouched, but status now names it (`Alt+Shift+↓ → program (1 space)`, `Alt+Shift+→ → program (1 machine)`, stack off/1 pane/zoomed/1 tab likewise) so a pass-through is never indistinguishable from a broken chord; Sidebar focus hint names the reason too.
- Alt direction hotkeys (refs #452): one scheme per layer — `Alt+Down`/`Alt+Up` cycle the expanded stacked pane, `Alt+Right`/`Alt+Left` cycle tabs (pins to main, wrap), `Alt+Shift+Down`/`Alt+Shift+Up` cycle spaces within the current machine, `Alt+Shift+Right`/`Alt+Shift+Left` cycle machines landing on its first space (landing unfolds machine+space, first terminal, leaves pin tab, status `machine·space`). `Alt+PgDn`/`Alt+PgUp` are not built in (some terminals send only ESC for them; verified in a real terminal) and reach the program as-is. Nothing to switch (stack off/1 pane, 1 tab, 1 space in machine, 1 machine) passes the chord to the program untouched with a status hint; locked/modal/mod-Input/prefix guards win; exact modifiers only. Blocked/needs-you jump is `Ctrl+j` next + strip click (intercepted only while someone is blocked; strip hint `Ctrl+j next · click`, keys.json `ctrl-j` binding/disable wins), no Alt chord. New remappable/disable-able actions `stack.next/prev` + `machine.next/prev` + `blocked.next/prev` (underscore spellings too, `herdr.run` too); `tab.next/prev` + `space.next/prev` land focus in the pane like the Alt defaults; fallback `terminal.keys` names carry alt/shift/ctrl (`alt+up`, not plain `up`); `keys.example.json` agent example moves to `ctrl-alt-down/up` so copying it no longer shadows the stack defaults. Docs EN/繁中 parity. UNVERIFIED: Alt+Shift arrow delivery in Shawn's terminal (bytes pending), Android, other platforms, hc `terminal.keys` acceptance of `alt+…` names, live cross-machine switch.
- Energy motion (refs #450): one-icon motion in the existing status cell, zero extra space — working panes spin (braille, `-\|/` ascii), blocked `!` pulses bold/dim with its machine/space fold marker (only when something inside is blocked) and the needs-you strip, idle/done/error stay still. 8 fps wake only while a working/blocked pane exists (idle-only pauses); `--snapshot` draws the resting frame deterministically. `"motion": false` in settings turns it off (non-boolean reported in `--check`, falls back to true). Docs EN/繁中 parity. UNVERIFIED: light-theme pulse contrast in a real terminal, cast.
- Try page optional Tailscale auth key (refs #338): password field in the Tailscale fieldset; empty keeps interactive login-link flow, a pasted key is passed as unkernel `net.tailscale.authKey`, cleared from the field on launch, memory-only (never URL/storage/log, error text scrubbed of `tskey-…`). Hint: reusable + ephemeral, short expiry, revoke after. EN/繁中 inline parity in `docs/try.html` (single try page, no zh twin). UNVERIFIED: real-key guest join until tested with a real key.
- Mod visual approximations slice 2 (refs #444): `.hover(|s| ...)` runs the style closure once at load (fg/bg/bold/dim/italic/underline/opacity, `border_color` -> fg) and paints it while the pointer is over the node's rendered area, innermost node wins, dock + overlay; `.cursor_pointer()` paints the host hover highlight (palette selection) pointer-over instead of an OS cursor shape. Classification: hover + cursor_pointer unsupported -> approximated (methods approximated 1455 -> 1457, unsupported 160 -> 158), generated docs EN/zh-TW, README/user-guide parity, convert-mod keeps both. UNVERIFIED: herdr-app GUI, hover over mouse-reporting attached pane (pointer forwarded to program).
- Mod visual approximations slice 1 (refs #439): `.rounded*()` now draws ╭╮╰╯ border corners per-corner (`rounded_t/bl/...`, `rounded_none` squares, `.rounded(0)` clears) instead of a no-op — borderless bg cards unchanged (no invented border), heavy/double host border styles keep their glyphs; `.opacity(x)` blends fg toward bg/backdrop with dim fallback for unknown colors and multiplies down the subtree. Classification: rounded family (90) + opacity unsupported -> approximated (methods approximated 1364 -> 1455, unsupported 251 -> 160), generated `docs/mod-compat.md` + zh-TW, README/user-guide parity. UNVERIFIED: herdr-app GUI, light-theme backdrop blend.
- Mod compat inventory + golden mods (refs #423): generated canonical `docs/mod-compat.md` + zh-TW from a pinned upstream snapshot (`compat/upstream.json`, herdr-app `3b155aa`, names/kinds only) vs hand-reviewed `compat/classification.json` — 280 exports / 3570 method names classified same/approximated/unsupported/untested, shipped-mod usage mined, priority = usage × severity; `scripts/mod-compat.py check` is a CI gate (new upstream export/method without classification fails, generated docs must be fresh). Golden run: all 24 shipped upstream mods unmodified pass `--check`/`--snapshot` and stay alive on real hc. `docs/compat-test-report.md` marked historical. UNVERIFIED: gallery-mod usage mining, herdr-app GUI.
- Mod `Textarea` multiline typing (refs #418, slice 2 of #413): `TextareaState.new({placeholder, rows})`/`Textarea` are real multiline fields, no longer a single-line alias — Enter inserts a newline, Ctrl+Enter submits (Alt+Enter fallback, Ctrl+J accepted for legacy terminals), soft wrap with fixed rows + scroll following the cursor, Up/Down by logical line, line-wise Home/End/Ctrl+A/E/U/K, bracketed paste keeps newlines, `set_rows`/`set_soft_wrap`/`set_auto_grow` match upstream, same explicit-focus model + herdr-app handler shape as Input, dock + overlay/dialog/window/popup, `Esc pane·^Enter submit` hint. `example-input` extended with a message textarea; docs EN/繁中 parity. UNVERIFIED: Android IME/composer, herdr-app GUI.
- Mod `Input` typing (refs #413): `InputState`/`Input` are real single-line fields, no longer render-only stubs — explicit focus (click a field; opening a mod never steals pane typing; Tab/Shift+Tab cycle fields in render order while a field has keyboard; Esc returns keyboard to the pane, value kept; prefix always works), opt-in autofocus (`InputState.new({autofocus: true})` or `state.focus()`), accent edge + real cursor focused / dim unfocused, `Esc pane·Enter submit` in the existing status hint slot. herdr-app handler shape `on("change"/"submit"/"focus"/"blur", (payload, cx))` with `value()` current (submit on Enter, stays focused; `autofocus` + `payload.value` are additive rtui extensions), `set_value` moves cursor to end without firing change, editing matches the pane input line (printable incl. CJK, Backspace/Delete, arrows, Home/End, Ctrl+A/E/U/K/W), bracketed paste folds newlines to spaces. New `example-input` mod (mods 36 -> 37); docs EN/繁中 parity. Textarea multiline shipped as slice 2 (below). Overlay/dialog fields type too (Esc blurs, second Esc closes). UNVERIFIED: Android IME/composer, herdr-app GUI.
- Pinned tabs, tab = pin (refs #394): `prefix+Shift+p` / `≡` menu pins the selected pane into its own tab labelled `machine·name` focused (short initials unfocused, full name on hover), tinted by machine/space identity, status colour when the pane needs you (blocked amber, error/unavailable red); always on, no preview gate or config toggle (empty `pinned_tabs` is the off state). Pins persist in `settings.json` `pinned_tabs` (rtui extension) and restore as tabs at startup across machines; unpin = close tab, terminal keeps running. Machine offline / pane gone: tab stays with `machine·name — unavailable` title and `unavailable` pill, typing is not delivered to any fallback pane (attach/draft/program keys blocked, draft kept), reconnects by address on return, never silently dropped. Deliberate divergence from herdr-app (tab = pin), documented in `docs/upstream-alignment.md`; docs EN/繁中 parity (README pair + user guide). UNVERIFIED: live cross-machine attach (no second machine run yet).

### Fixed
- Inline redraw stacking (refs #464): the VT grid now honours CNL/CPL (`ESC[E`/`ESC[F`) by translating them to cursor down/up + column 1 before parsing — the grid parser had no handler, so picker-style programs redrawing with relative line moves overwrote their header and stacked frames per keystroke. Split-chunk sequences and OSC payloads stay intact. UNVERIFIED: real-terminal run until human review.
- Pinned `pty_pane` updates while non-selected (refs #492): the TUI read-poll now fetches every terminal a shown mod pane names (dock + overlays, `pty_pane("tN")` and `pty_pane({terminal: "tN"})` alike), deduped with the selected and split-tree terminals at the same ~1 s cadence/backoff — previously only selected + split terminals were polled, so a pinned non-selected pane stayed `(no output yet)` forever. Terminals no shown pane names are still not polled. First frame of a newly shown pinned pane may say `(no output yet)` until the first poll lands. Docs EN/繁中 parity (README pair + user guide). UNVERIFIED: cross-machine pinned terminal, demo pinning, `--snapshot` pinned pane.
- hc command failures read as human text (refs #485): when hc reports a piped CLI failure as its JSON error object, status and failure-pane text now show the `message` plus `hint` (when present) instead of raw JSON syntax; non-JSON output keeps the previous verbatim excerpt. This covers every hc command caller, not only shell spawn.
- Attach retry after core restart (refs #464): a dead attach stream (hc restart, dropped connection) left the selected pane in polling+draft fallback until selection changed, so typing went `terminal.send` (no viewer touch in hc) and sidebar/resize changes were never sent — a sidebar-hidden full-width claim (35x123 in a 38x123 outer; 25x79 in 28x79) survived showing the sidebar, clipping redraw/prompt TUIs. Attach now retries while selected with bounded backoff (1s/2s/5s/10s cap), a snap live-transition or hc socket change clears the failure immediately, the socket is part of the stale-attach check, and reattach resends the pane interior size as the authority. PTY acceptance extended (`scripts/test-attach-size-pty.py`): fresh 79x28 sidebar-visible, sidebar-hidden claim, hc restart, sidebar shown recovers interior without switch away/back. UNVERIFIED: other outer terminals, Android.
- Slow shell startup no longer kills auto-launch (refs #478): when no hc socket answers, rtui now runs `hc server start` first, polls the socket, opens the TUI immediately with a `starting shell…` pane, and creates the first shell asynchronously — the old shape ran `hc run --bg --name shell $SHELL` and killed hc if it had not exited within 5 s, so a heavy shell rc (~10 s to prompt) fell back to demo. `prefix+c` / splits / new space / machine-row Enter / `herdr.run` spawn family use the same async spawn (pane placed first, shell fills in when ready, real failure shows its reason in the pane/status, never fake success; a draft typed while starting survives the swap). Default shell only when the user has none: a live core with terminals attaches as-is with no extra shell, live with no live terminal gets the async first shell; refresh/reconnect never spawns a second core or duplicate shell. `--debug` reports server-start and terminal-spawn as separate timed steps with no 5 s failure declaration; session/socket overrides, `auto_launch_hc` opt-out, and `--demo`/`--check`/`--snapshot` never-launch are unchanged. Your shell rc runs as-is (never bypassed, `sh` only for unset/unusable `$SHELL`). UNVERIFIED: real slow-rc machine run until human review, Android, remote-machine spawn timing.
- Attach size authority (refs #464): a pane terminal could claim more cols than the pane interior (101 cols inside a 94-col window), clipping redraw/prompt TUIs at the right edge and stacking frames. Cause: attach Resize/Data sent before the attach channel was assigned was dropped, while the handle recorded the size as sent, so hc's viewer size stayed stale and every keystroke re-applied it. Pre-channel commands now queue and flush in order on the attach reply, and the current pane interior size is resent as the authority after every attach (reattach / pane switch back re-claims). Verified against real hc: attach cols/RESIZE apply and last-touch wins, so no hc change; PTY acceptance in `scripts/test-attach-size-pty.py` (94x25 and 110x28 outer — pane cols below outer and equal to interior — fresh pane/start, switch away/back, outer resize, second viewer claiming 101, generic redraw app). UNVERIFIED: other outer terminals, Android, remote-machine panes.
- Cross-machine new pane (refs #461): creating from a cross-machine pane now stays on that machine on every path — `prefix+c` (stack + stack-off new tab), splits, menu, `prefix+n`, sidebar machine-row Enter, and `herdr.run` `pane.split`/`terminal.open`/`tab.new`/`space.new` (explicit `machine` wins, `"local"` opts out, absent inherits the origin pane's machine; origin cwd inherited only when spawning on its machine). Spawn is `hc run --on <machine>` with inherited cwd + space labels and that machine's own shell (no local `$SHELL` argv, no silent local fallback); the `machine/` address prefix is the authoritative `--on` name; failures name the machine; a legacy-space adoption label failure (`hc label machine/tN`) no longer blocks pane creation and is named in status; demo panes inherit the origin machine labelling and are never sent. Verified with a real two-core PTY run (`scripts/test-cross-machine-pty.py`: local hc + second hc as `box`, legacy remote seed, every path lands `box/tN`, local count unchanged, typing lands remotely). UNVERIFIED: real second physical machine / ssh / Tailscale route, Android.
- Docked mod Button click at the dock edge (refs #437): the separator resize grab had one cell of tolerance into the dock interior, eating clicks on content flush to the border (a docked Button label starts in the first inner column/row; bottom-dock first row was entirely dead). Resize tolerance now extends only outside the dock/sidebar, and a mod hitbox wins over the separator grab.
- Mod `.when(cond, () => [...children])` nested text (issue TBD): the branch return value was dropped, so children returned as an array/element/text never rendered — bordered error/result/preview boxes showed empty while `on_click` still worked. `.when` now adds a returned array/element/text as children; the upstream `(el) => el.child(...)` form is unchanged and never self-nests, and a false condition still does not call the branch. `.when` stays classified `same` in `docs/mod-compat.md` (this makes that true for the return-value form too). UNVERIFIED: herdr-app GUI.
- Mod Button svg+text label (refs #429): `Button.child(svg(path)).child("Report issue")` rendered only `[ [svg: <path>] ]` with the real text missing — `svg()`/`image()` are now compact glyphs (◆/▦, never the long path), button labels accumulate all text/svg children in order, and the whole button row is the click zone dispatching `on_click`.
- Try page WhoIs shim (refs #338, herdr-core fork #13): guest has no tailscaled, so host answers hc's LocalAPI whois HTTP shape over vsock 2:7421 from the SDK netmap (peer MagicDNS name + addresses only; SDK exposes no user/tags/caps, so allow_devices can match and user/tag/cap honestly cannot; unknown address 404 = deny, no allow-all). Needs hc whois transport over vsock (fork side). UNVERIFIED end-to-end until hc side lands and a peer dials the guest.
- Try page Tailscale dogfood fixes 2 (refs #338 #405): transient `HTTP 410 Gone auth path not found` after approval in another browser now shows connecting/waiting (honest failure only after 120s stuck), footer follows shell ready/hc live instead of stale `launching · not hc live yet`, login copy says open in another browser/device. Real join verified live by human (ephemeral node, guest tailscale0); peer dial UNVERIFIED until peer online.
- Try page Tailscale dogfood fixes (refs #338): login URL also shown as a copyable read-only field (in-app browsers may ignore `target=_blank` and navigating away kills the guest), and `Failed to fetch` now says this browser could not reach the Tailscale control plane and suggests the device browser (cloud Chrome egress resets controlplane.tailscale.com; device browser reached needs-login). UNVERIFIED: real-tailnet join still pending human test.
- Pin highlight follows the pane (refs #402): selecting a non-pin pane while on a pinned tab moves to the first non-pin tab with that pane selected, so the old pin no longer stays highlighted; the `⚑` flag chrome is gone (pane header and tab — pin is `prefix+Shift+p` / `≡` menu, tab location + identity fill say pin), and a non-focused pinned tab shrinks to initials (`l·c`, dim, status colour only when blocked/gone, no fill, full `machine·name` on hover); selecting another pane also leaves an unavailable pin tab (viewing it alone stays) while the focused pin shows the full label. Shown space identity also follows pane selection after a space switch. Docs EN/繁中 parity.
- Android APK in formal releases: tag push (v*) builds release APK and uploads herdr-rtui-android.apk + sha256 to that GitHub release (v0.2.10 had none: android workflow only published to dev prerelease).
- macOS release test: debug-scan socket path shortened under SUN_LEN.

### Changed
- Host dot pill (refs #446): pane-focus status pill drops the host name — bottom-left is a 1-cell host-colour dot only (`●`, ascii `*`; colour = host identity, tab/sidebar/title name host+pane), freeing the name cells. `Sidebar`/`Mod`/other mode pills and the honest `unavailable` pin pill keep their words. Bottom-right shows only `≡` menu + `◀` sidebar toggle, each a 3-cell touch target with gaps; help/refresh/mod-picker move into the `≡` menu (already rows there), keyboard routes unchanged. Pane header shows a tiny short pane-id first at its left-top (`t1 claude ●`; remote `box/t3` → `t3`, title name drops the address prefix); click copies full `host·pane-id` (OSC 52). Verified on real hc 0.1.23: address is already short and a prefix (`t`) does not resolve, so it is never truncated; `host·pane-id` is a display identity (hc resolves `t7`/`box/t3`). Docs EN/繁中 parity.
- Stack mode default on (refs #427): every tab starts stacked at launch and new tabs start stacked; one pane shows no title row. `prefix+c` while stacked spawns a new pane in the same tab right after the expanded pane, expanded + focused (toggle off: it sits split below its origin); with stack off for a tab, `prefix+c` opens a new tab, which starts stacked. Only the key is context-dependent — menu `+` / `≡` new tab and mod `tab.new` always create a real tab, and the `≡` menu gains **new pane in stack** as the mouse path. `prefix+Shift+s` toggles per tab, session-only (single pane flips the flag, no wasted row; closing down to one pane keeps stack on); restart returns to the default, and `"stack_default": false` in settings opts out. Help/which-key/README/user guide EN + zh-TW say the context rule compactly. Demo mode adds a labelled demo pane in the stack, never fake live.
- No Android APK build for dev (refs #415): merges to `main` and PRs no longer build the APK; dev stays Linux musl x86_64 + aarch64 (aarch64 feeds the try page), full multi-platform builds only for formal `v*` release versions, Android also by manual dispatch (`gh workflow run android.yml`), fuller tests by manual `test.yml` `full=true`. A stale APK on the rolling `dev` prerelease is removed by the next dev publish. UNVERIFIED: formal `v*` APK path not re-run for this change.
- Pins left, main anchored right, folded `1lc` tabs + machine switch (refs #409): pins left, then other tabs; main anchors most right just left of the live/demo ball with no `main` label and no number (host·pane like a pin). Displayed numbers are pin/other-tab order (`prefix+digit` / `Alt+1..9` switch, pins 1, 2, …; `prefix+n`/`p` cycle, pin == tab). Every tab fills in its host group colour: focused (active + selected + Pane focus) full `host·pane×`, otherwise folded number+host initial+pane initial, no spaces, no `×` (`1lc`, `2bb`; main `lc`), muted host fill, full name on hover, status colour text when blocked/error/unavailable. `⚑` pin/unpin click on the current/focused pane header only. Pin matching is machine-qualified. `Alt+Shift+1..9` switches machine by sidebar order into switch mode (`j`/`k`/Up/Down cycle that machine's panes, `Enter` focus, `Esc` exit; terminal/WM may eat the chord — sidebar `m` cycles machines into the same mode, replacing `m` machine-select cycling). Docs EN/繁中 parity. UNVERIFIED: real second-machine switch, Alt+Shift delivery in every terminal, light theme.
- Fork hc pin bump to immutable `dev-2c85df82fdd1` (fork commit `2c85df8`, refs #338, fork jshawnwang/herdr-core #15): try-page guest hc and Android `libhc.so`/Termux hc now include the vsock WhoIs EINPROGRESS fix — nonblocking AF_VSOCK connect now polls POLLOUT + SO_ERROR instead of denying `Operation in progress (os error 115)` — on top of whois over vsock host shim (`whois_socket = "vsock:2:7421"`, allow_devices only, unknown deny), Tailscale A+B, and share slices. Same pin in `pages.yml` + `android/scripts/fetch-hc.sh`, tarball/binary sha256 + VERSION.txt commit fail-closed. UNVERIFIED: two-guest e2e relaunch (guest1 listener + guest2 dial/attach), real peer/phone dial.
- Download page: 'Download latest stable' points at v0.2.10 (EN/繁中, refs #380).
- Chrome space slice (refs #398): Report issue button removed from the tab bar (13 cells @100, 7 @60/80; `≡` menu row, `--report-issue`, and the report-issue mod remain); focused divider glows heavy `┃`/`━` bold in space identity colour, zero geometry; needs-you strip above the status bar only while a pane is blocked (`! N needs you: names`, `Alt+Down`/`Alt+Up` cycle blocked wrapping — intercepted only while someone is blocked, otherwise the chord reaches the program — click strip jumps next), reserving its row so the pane shrinks instead of being overlaid; empty/unreachable/no-hc states get one next-action line with remedy, calm+normal earn no cells; status/hover prefix hints shorten to `^B` form (`^B?` help, `^G` unlock; guide/menu keep `Ctrl+B`); pane-focus pill is machine name only in machine identity colour (no `Pane` word/pane name, Sidebar keeps its focus word). Docs EN/繁中 parity.
- Narrower sidebar, folded-only counts (refs #396): sidebar pane rows keep the status word only for working/blocked (needs-you); live/idle/done/error/unknown/demo are icon+color only in the sidebar (pane title/status bar keep the word). Default `sidebar_width` 22 -> 17 (exactly the dropped ` live` cells; a saved `sidebar_width` still wins — resize or remove it for the new default, clamp stays 16–60). Machine/space `(n)` counts show only when folded (`▸ alpha (2)`); expanded rows list their panes, so the count was redundant. Known tradeoff at 17: the working/blocked word fits whole only for names up to 2 cells, so `! claude` shows icon+amber without the word. Docs EN/繁中 parity.
- Status bar detail drops normal state (refs #388): hc connected + socket path, `events: live`, and reload `↻0` no longer show (connected is normal, earns no cells; `--check` still prints full source incl. socket). Demo reason + remedy, events connecting/reconnecting, mod error/warning, reloads above 0, timers, and last-action feedback stay.
- Which-key hint default delay 300 ms -> 800 ms trial (refs #382): the hint felt too direct at 300 ms and duplicates `prefix+?` help, so the default pause is longer while the feature stays default-on; explicit `which_key_delay_ms` (0..=5000) and `which_key: false` are unchanged, keys are never delayed, and the event loop now wakes at the hint deadline instead of up to ~250 ms late.
- Compact status bar + glyph brand (refs #385): the tab bar brand is glyph-only `>_ ` (3 cells) while tabs exist — the `>_ herdr-rtui` wordmark shows only in the no-tab state — and the status bar drops its padding (pill background separates, `·`/`│` carry no spaces, count reads `│3 terms`, reloads read `↻0` / ascii `reload:0`, chrome icons adjacent `≡?r◆◀ CM` with one gap before CM). No config toggle: compact replaces the default, freed cells (9/16/16 at 60/80/100 cols in preview measurement, plus 10 from the brand) go to the detail segment and tabs. Draw, tab click regions, icon reserve and badge layout share `brand_width`/`status_icon_span` so nothing slides under.

### Removed
- Default `prefix+i` (`Ctrl+B i`) report-issue hotkey (refs #386): the always-visible **[ Report issue ]** tab-bar button, the menu item, and `--report-issue` already cover it, and a single common letter after the prefix was easy to hit by accident. The `report_issue` host action stays, so anyone who wants the key can bind it themselves in `keys.json` / hotkey remap.

## 0.2.10 — 2026-12-16

### Added
- Causal-graph flowchart pixels (refs #567): graph panel (button + Enter cycle detail/graph/evidence/unknowns/mermaid) draws the flowchart as SVG pixels in Rio/kitty — layered TD layout, rect/diamond, grey arrows, status colours ok/bad/unknown/info, yes/no edge labels, readable stroke-font label paths (host resvg has no fonts; zero binary-size font cost, non-ASCII labels degrade to `?` in pixels, full text stays in stepper/Mermaid). New rtui-extension inline `image({svg, alt, w, h})` (upstream `image()` is asset-path only; compat cost in mod-compat EN/繁中): 64 KiB cap, panel cap 96x32 cells (file image/svg keep 32x6), allocated-rect two-frame upload + one pending redraw frame, letterboxed, content-hash cache (static panel never re-rasterizes/re-uploads, idle CPU unchanged), external references dropped by refuse-resolvers, `data:` href refused, scripts never run. Non-graphics/`mod_graphics` off/snapshot/demo: honest alt + stepper, never blank. Fixes large-pane button stretch (weight-0 intrinsic button width in h_flex, opt-in) and mod JS-error paths (null-graph guards, flowchart failure panel). Docs EN/繁中 parity. UNVERIFIED: kitty terminal itself, Android, Windows/macOS, light theme.
- Space instances (refs #459): a space is an instance, not a path grouping — `prefix+n` instantly creates a new space at the current pane's recorded path (hc record cwd; live `cd` untracked and never moves a pane), spawns its first pane there, switches to it in a new tab, focus in pane, sidebar row inline-renames with the folder name pre-selected (typing replaces, Enter/Esc keeps; no picker). Same workdir can hold many spaces, duplicate names allowed with no `·2` suffix; identity + name persist in hc terminal labels (`rtui.space.id`/`rtui.space.name`, verified hc 0.1.23 spawn/list/update) and survive restart. `prefix+c`/splits/new tab inherit the space (legacy spaces adopted into an instance with same membership on rename or pane-add; unlabelled terminals otherwise keep derived grouping). `prefix+,` / double-click sidebar name / `≡` menu renames later; `Alt+Shift+Up/Down` cycles same-name instances as distinct spaces (fold/color/active distinct). Default `prefix+n/p` tab-cycle removed: tab cycle is `Alt+Left/Right` only, `prefix+p` released, `tab.next`/`tab.prev` stay bindable; new `space_new`/`space_rename` actions remap/disable in keys.json. Docs EN/繁中 parity. UNVERIFIED: cross-machine space creation, Android, other platforms.
- Mod status-bar badge (refs #355): `herdr.setBadge(text)` is wired to a real status-bar slot left of the `≡ ? r ◆ ◀` cluster (was a no-op stub) — upstream last-call-wins + `null`/`""` clears, owner tracked so closing/switching/erroring the owning mod clears it while another mod closing does not, semantic colour for known glyphs (`!`/`⇅` amber, `×` red, `●`/`✓` green, `○` dim, accent pill otherwise; upstream signature kept pure, no colour argument), click opens/focuses the owning mod (dock focused, overlay raised), hover names mod + badge + its registered hotkey, `≡` menu row as keyboard route. Cap 4 display cells width-aware (CJK/emoji 2, truncation documented), control chars/newlines stripped, bad types throw `TypeError`; `"icons": "ascii"` maps known glyphs, arbitrary text passes through. `click_bar` compact keeps the badge (detail text yields, chrome/CM never shift); `off` keeps it visible, not clickable. New `example-badge` mod (click or `prefix+.` cycles ○ -> ● -> ! -> cleared); mods 35 -> 36. Docs EN/繁中 parity (README pair + user guide); convert-mod reports `setBadge` Approximated with the slot semantics. Herdr-app GUI badge behaviour is upstream's, unverified here.
- Try page Tailscale spike (refs #338): opt-in ephemeral tailnet join via unkernel SDK's built-in JS Tailscale client (DERP relay, interactive login link, keys memory-only, disconnect logs out, non-tailnet backend deliberately unreachable, failure visible); default launch unchanged with networking off. UNVERIFIED: real-tailnet join + peer hc :7420 end-to-end, DERP latency, phone browser.
- QuickJS `herdr.exec(command, args?, {cwd?, on?, timeout?})` host binding (refs #353): upstream `herdr.d.ts` shape — argv only (host never shell-interpolates), real user environment, resolves `{code, stdout, stderr, truncated}` including non-zero exits, rejects when it cannot start; default cwd is the selected terminal's working directory, `options.cwd` honoured as given (relative against that default, missing folder rejects), `timeout` ms default 30 s clamped at 600 s with process-group kill on Unix, 8 MiB output cap per stream (excess drained, `truncated` flags it), stdin closed, max 4 concurrent. `options.on` rejects as unverified (#71); demo/`--check`/`--snapshot` reject clearly and never spawn (upstream check runs init for real — documented divergence). Installed mods are trusted code, stated plainly in docs; `child_process` stays unsupported. convert-mod reports `exec` Approximated and converted calls survive. UNVERIFIED: herdr-app GUI, Windows/macOS/Android exec paths.
- Shift+drag selects across split panes on purpose (Shift held at press latches the mode; plain drag stays clamped to the starting pane): bounds span the terminal output area only, copy takes pane-interior cells only (no border/title noise, same-row segments join with one space). Where the terminal intercepts Shift+drag itself, its native selection happens instead (refs #350, complements #304).
- Android release APK, not debug (refs #352 #296 #334): CI `assembleRelease` (debuggable=false), artifact `herdr-rtui-android-release-apk` with installable signed APK + sha256, apksigner/aapt verified in CI; owner keystore via CI secrets when configured, interim debug-key-signed sideload-only label, no store/formal release claim. UNVERIFIED: device install/run.
- Android QuickJS build: APK herdr-rtui now builds default features + bindgen for aarch64-linux-android so JS mods run in-app (was JSON-only); design for capability-gated `herdr.android` host bindings in `docs/android-js-mods.md` + zh-TW (refs #339, #340). UNVERIFIED: JS mod render/input on device, size delta reported by CI.
- Android app runs herdr-rtui on launch (refs #334, #296, #309): the default/front-door tab is a herdr-rtui session in the terminal surface, live against the bundled local hc (extra keys / sticky Ctrl-Alt / Ctrl-B panel / composer included); Shell stays a tab, Inbox stays a labelled placeholder. If rtui is missing or exits, the session prints the reason and falls back to a shell — never silent demo. UNVERIFIED: real-device render/input/background.
- Stack view (refs #351): `prefix+Shift+s` / `≡` menu / pane-header `▤` toggles a view-only stack over the tab's existing split tree (inspired by Zellij's stack mode) — collapsed title rows (`▸` + status icon/color/word + name) in tree order, selected pane expanded full-width below with its top border as its title row (`▾`, named once), click title or `prefix+j/k` cycles (wrap), `prefix+h/l` region focus unchanged, `Stack <target>` pill, title list capped at half height with `+N more`, split/close while stacked in place, one pane auto-exits, toggle off restores exact split/weights, zoom round-trips through stack, session-only per tab, `stack_toggle` remappable/disableable in keys.json, `prefix+s` stays legacy settings. No herdr-core change, no Stack node, no new-stacked-pane action (later options). Bottom outer edge is now borderless too (space is expensive): no border line between the view and the status bar, that row is usable interior (attach/selection/sidebar/mod bottoms agree), internal dividers and overlay borders stay.
- hc source switch (refs #331, #309): Android APK `libhc.so`, standalone Termux hc, and the unkernel try page now consume the same fork-built hc from jshawnwang/herdr-core rolling `dev` prerelease, pinned by fork commit `15ab0ff` + tarball/binary sha256 (fail closed, VERSION.txt commit checked), instead of official upstream releases / unpinned latest manifest. Binary reports upstream base `hc 0.1.23`; fork binary is larger (20.6 MB vs 7.3 MB), APK grows. Desktop/macOS bundle (`scripts/bundle-hc.sh`) still official in this slice. UNVERIFIED: real-device exec of fork binary, live try page.
- Sidebar hierarchy machine -> spaces -> panes (refs #349): the sidebar lists every pane under its space under its machine (`▾ local (5)` / `  ▾ herdr-rtui (2)` / `    ● claude`), one icon per line — fold marker on machine/space lines, status icon on pane lines — with color carrying deterministic machine identity, machine+space identity (same space name on two machines differs; `space_colors` overrides accept `machine/name`), and aggregate status (marker amber when something inside needs you, unreachable machine dim/red). Local machine synthesized and labelled `local` when `machine.list` is empty, empty machines shown with count 0, unknown-machine terminals group under local, terminal-derived machines get their own node. Machines fold (marker click, name re-click, `h`/`l` while selected); `f` now focuses the selected machine by folding the others (replacing the terminal filter; `f`/`Esc` unfolds), `Enter` on local spawns plainly, on remote spawns `--on` it; `@machine` pane suffix retired. Mod `spaces()`/`machines()` mirror the hierarchy (`id` = `machine/name`). Machine rows show the machine name only (host when unnamed) — never the token-like core id, member key, or target; unconnected machines are dim with their state word. Remote-machine attach remains UNVERIFIED live.
- Android local hc (refs #309, stacked on #296): APK bundles pinned herdr-core 0.1.23 static aarch64 as `libhc.so`, auto-starts it with a BusyBox ash shell so rtui connects live (failure visible, never silent demo); same binary uploaded standalone for a Termux test. UNVERIFIED: real-device exec/socket/PTY/background.
- Android layer slice 1 (`android/`, refs #296): a thin phone-shaped frame around the same herdr-rtui — Inbox/Pane tabs as honest placeholders, a real Shell tab (BusyBox ash in a PTY via the Apache-2.0 Termux terminal libraries, sessions, extra keys, sticky/lock Ctrl/Alt, Ctrl-B shortcut panel, composer + raw toggle), built-in BusyBox basic utilities built in CI from pinned GPL-2.0 source with the config and recipe in-repo, and the Android herdr-rtui build (JSON mods, no QuickJS — same label as the Termux prebuilt) callable from the shell. No package system; `~/bin` is first on PATH for user binaries in a later slice. CI builds a debug APK artifact only — no release, debug signing. BusyBox ash shell verified on a real device; profile `bad function name` bug fixed (refs #322). UNVERIFIED: bundled rtui/hc exec, phone-width layout, background limits.
- M1 mouse-clickable chrome (refs #301): coloured symbol targets, no brackets — tab `+`/`×`, pane-header top-right `|` split beside + `-` split below (direct buttons acting on the clicked pane, never dimmed for pane count), `↗` maximize, `×` close pane, mod `◆`/`×`, status-bar `≡` menu (`prefix+=`, quit menu-only) / `?` help / `r` refresh / `◆` mod picker / `◀` sidebar, CM slot opens the menu; hover background + action/shortcut hint, brighter press, dim disabled with honest reason, `×` red on hover only. `"click_bar": "full"|"compact"|"off"` (+ `--click-bar`); compact automatic under 80 cols (60-col refresh/zoom in menu); `"icons": "ascii"` covers every glyph. Report-issue tab button loses its brackets. Borderless outer edges preserved, icons flush right.
- Split tree per tab, no pane limit (#293): `main·Np`, hjkl/click focus, close collapses; resize later.
- Mainpage v4 + download space (Pages only): project page EN/繁中 now looks like herdr-rtui — top bar with language + dark/light switch (prefers-color-scheme start, persisted), sidebar spaces with per-space colors as the only navigation (home/try/features/run it/download/handover/mods/story, one pane at a time, j/k + Enter, Ctrl+B ? help, Ctrl+B t theme), docked braille-cell clock mod (paint-clock geometry/colors, picker switches to braille-clock, Refresh/Close/Reopen), status `CM○ idle · web chrome · not hc live`. New download space: latest stable v0.2.9 vs rolling dev prerelease, copyable commands, dev stamp fetched at runtime from try/version.txt (never hardcoded). Try pane keeps the full unkernel hero with distro launch chips. Handover space: honest in-pane demo simulation of the herdr-cm human→subagent→human loop (CM○/CM●/CM⇅, click or 1/2 keys, labelled demo, no LLM). No hc-live claim before launch; unkernel not embedded in-pane. Self-review local-links check now resolves query-string links (`try.html?distro=…`) and validates the distro value.

- Sidebar space fold + wheel scroll (refs #311, wheel part of #104): `▾`/`▸` marker click folds a space, name click switches (click current space again folds it), `h`/`l` in Sidebar focus, opt-in `"space_fold": "accordion"` keeps only the active space expanded (default manual, fold state session-only), wheel over the sidebar scrolls the list with an `↑`/`↓` title hint.
- Try page (unkernel) now mounts the `gameboy` killer demo beside the two clocks (#292).
- Try page tar reader now honors ustar prefix, so gameboy vendor paths are not truncated (#292).
- Try page tar reader now honors GNU LongLink names too (#292).
- `gameboy` load pre-run shrinks for slow (unkernel/WASM) hosts so mod load cannot trip the interrupt (#292).
- `gameboy` load pre-run is now zero; ticks fast-forward, for phone/WASM load budgets (#292).
- `gameboy` defaults to Libbet (faster boot on slow hosts); Game button switches to Tobu (#292).
- `gameboy` killer-demo mod (#292): Tobu + Libbet homebrew, braille slow-motion; mods 34 -> 35.
- Raw terminal attach (refs #287): the selected live terminal is always attached at pane-interior size (framed `terminal.attach`, DATA/CREDIT/RESIZE/CLOSE) and rendered through a VT grid (`vt100` crate, MIT, pinned 0.15 — newer needs unicode-width >= 0.2.1 vs ratatui 0.29's exact 0.2.0), so the cursor is the program's own and typing is raw keystrokes like a normal shell: `vim` cursor in the buffer, `hjkl`/arrows, `i` insert at cursor, Esc `:wq`/`:q!` on the command line exiting to the shell prompt, `less` Space/`q`, shell history/completion, Ctrl+C interrupt, literal prefix (`prefix+prefix`), bracketed paste when requested. Resize propagates to hc + grid; program mouse reporting is forwarded (Shift+drag = local selection), wheel scrolls 1000-line scrollback when the program did not claim the mouse, and clicking the status bar cycles focus (sidebar title click focuses Sidebar) — a visible route out of full-screen programs when an outer multiplexer eats the prefix chord. Attach failure/demo/main-place layouts keep the labelled polling + draft-row fallback with the reason in the status bar; attaching claims the terminal grid at pane size (second viewers share it). Non-selected split panes still poll.


- herdr-cm Groq free-tier example (refs #230): README EN/繁中 + `docs/herdr-cm.md` gain a no-card Groq config (`groq/openai/gpt-oss-120b`, `https://api.groq.com/openai/v1`, `GROQ_API_KEY` env only; free limits change, check provider) with OpenRouter `:free` / Gemini free alternatives, plus Kilo Gateway zero-signup keyless test config (`kilo/kilo-auto/free`, prompts may train — harmless data only) and real doctor example `mods/herdr-cm/scripts/doctor.js` — 3 parallel workers, collect capped, code branches, LLM triage verdict, notify, return `{workers, failed, verdict, model, usage, costUsd}` (`groq-ask.js` single-worker variant) — wired as the panel Run example script; no config/key/demo rejects clearly. Mock conformance covers config parse + script shapes; Kilo live-tested keyless, live Groq UNVERIFIED (no key used).
- herdr-cm built-in handover action (refs #230): user prepares NO JS — config only (`[agents.<name>] argv`, `[handover] from/to/model`), human presses **Run handover** in the panel to trigger/approve; shipped JS (`lib/handover.js`) spawns A, waits/inspects, `tools.llm.summarize` writes structured brief `{done, todo, risks, next}`, runs subagent B with brief in `HERDR_CM_BRIEF` env (never shell-interpolated), then B's result handovers back to the human (notify + brief + B output) and the human decides next — never fully auto. States named in docs/result: agent working / waiting-human / human driving / resumed; friendly = explicit control transfer + brief + notify + resume, subagent in own terminal (not a worktree unless argv uses one), result brief back to human. Status hint in the same 3-cell slot via typed `herdr.handoverState` effect: green `CM●` running / yellow `CM⇅` waiting human input (key/click acknowledges) / foreground `CM○` on/idle / dim `CM○` off / red `CM×` error; ASCII `CM*`/`CMv`/`CMo`/`CMx`. Panel reads the host-resolved config path (same file as host llmComplete), shows config ok + handover from→to, strict typo'd from/to + LLM preflight reject before spawning A; no agents/handover config = labelled harmless stand-ins. `scripts/handover.js` is the same flow as annotated how-to-call (inside/optional); docs EN/繁中 parity; mock end-to-end conformance (labelled mock); demo/no-LLM-config rejects clearly.
- Refresh/redraw: `prefix+r` refreshes now from any focus (sidebar `r` still works) with `refreshed · N terminals · live/demo/stale` feedback; `prefix+Ctrl+r` force-redraws all cells to heal a garbled screen (Ctrl+l would steal program keys, `prefix+l` is focus-right, `prefix+Shift+r` reloads config). Events disconnect shows dim `○ stale` in the top bar; refresh retries reconnect, last-good frame kept.
- Full-screen zoom: `prefix+z` zooms the focused surface (terminal incl. split, mod, sidebar) to fill the frame with a `Zoom · Ctrl+B z back` status line; same chord restores exact layout. View state only, never persisted; tab/space switch exits. Keyboard v1 (no double-click).
- Which-key menu: press the prefix and pause (~300 ms, `which_key_delay_ms`; `which_key: false` disables) to see next keys from effective bindings in the space color; Esc cancels, unknown keys give feedback. Keyboard-only v1 (no mouse click).
- herdr-cm `CM●` bottom-status indicator + examples (refs #230): the status bar always reserves a fixed 3-cell slot at its right edge — dim `CM○` off, green `CM●` on (docked incl. place=none/default, or overlay) with hc live, yellow `CM!` on but hc not live, red `CM×` mod error; ASCII icons `CMo`/`CM*`/`CM!`/`CMx`; shape+color, no words, no faked job count, and the rest of the bar never shifts (frame tests at 60/80/100 cols). `mods/herdr-cm/README.md` + `README.zh-TW.md` gain enable steps (picker/`--mod`; herdr-app copy+rename, GUI unverified), config examples (OpenAI/Anthropic/local Ollama dummy env/mock; `kind = "openai"` fixed from the wrong `openai-compatible`), and script examples (ask/triage/fan-out + summarize); `docs/herdr-cm.md` records the indicator semantics. Live provider and herdr-app GUI remain unverified.
- herdr-cm vendored pi-ai subset behind `llmComplete`/`tools.llm.*` (refs #230): pi-ai 1.10.0 closure (api/openai-completions + api/anthropic-messages + classifier-shared, 41 files / 324 KB pristine, MIT, earendil-works/pi) vendored under `mods/herdr-cm/vendor/pi-ai/` with anthropic/openai catalog JSON snapshot (+ generated `lib/pi-ai-catalog.js`), pin/per-file pristine sha256/sync notes in `vendor/UPSTREAM.md`, and numbered patches 0003-0007 (OpenAI/Anthropic SDK call sites -> host-fetch transport with auth injected host-side and APIError shape, telemetry no-op stub, env/auth stubs so keys never resolve in mod JS and no Node specifiers remain, inline ESM partial-JSON parser). `lib/pi-ai.js` adapter is lazy-loaded on first LLM use, API unchanged: it prices host `llmComplete` results with null `costUsd` from the vendored catalog/config rates (unknown model stays null), and runs the vendored transforms over a platform `llmFetch` when one is provided with a named `provider/model`. No current host provides `llmFetch` (rtui `llmComplete` does HTTP host-side, non-streaming), so that path is mock-host conformance + QuickJS loader-test evidence only; live provider calls and herdr-app parity are UNVERIFIED.
- Typed `herdr.llmComplete` host binding (refs #230, #222): configured provider/model only from herdr-cm config (`~/.config/herdr-cm/config.toml`; `models.fast/orchestrator/allow`, `[providers.<name>] kind = openai|anthropic|mock`, `base_url` https or http-localhost, `api_key_env` reference only — the key is read from the host environment and never enters mod JS, results, or errors), host budgets (calls/tokens/known-cost/concurrency/output caps), tool-less messages, structured `schema` JSON with one repair retry, result `{text, value?, provider, model, usage, costUsd|null, finishReason}`, demo/missing-config/unset-key clear rejects, no generic fetch/exec, non-streaming (streaming remains #222). convert-mod reports `llmComplete` Approximated. Live provider run is unverified until a configured key is used; mock-provider and payload/parser tests cover the host path.
- herdr-cm `tools.llm.*` JS layer (refs #230): `ask`/`summarize`/`triage`/`review` over the typed `herdr.llmComplete` host contract (provider/model default/API key host-side, keys never in mod JS; demo/no-key/client-without-binding reject clearly, nothing faked). Inner model is tool-less (no `tools` field ever sent); untrusted `input`/`diff` is delimited per call as data with a system instruction to ignore embedded instructions (prompt-level containment, results never auto-executed). `triage`/`review` return structured `result.value` by default, caller `schema` passes through, usage/cost ride along. Per-job budgets from config/opts (`budgets.max_llm_calls_per_job` default 20, `max_concurrent_llm` default 4, `max_output_tokens` clamp, `models.allow` glob allowlist); config learns `providers.*.kind/base_url/api_key_env/input_cost_per_mtok/output_cost_per_mtok` (unknown provider keys reported, non-env `api_key_env` dropped and never echoed) and `models.allow` array parsing. Example `mods/herdr-cm/scripts/llm-review.js`; mock-platform conformance in `vendor/conformance.mjs`. the host contract is shaped for the pi-ai subset vendored in the entry above. Live provider calls and herdr-app parity are unverified in this slice.
- herdr-cm vendored pi-codemode runner (refs #230): the pi-codemode 1.10.0 subset (6 files / 72 KB, MIT, earendil-works/pi) is vendored under `mods/herdr-cm/vendor/` with pin/license/sync notes and numbered patches — 0001 same-realm `VmLauncher` (`lib/launcher.js`, no vendored diff) and 0002 prelude lockdown toggle (the only vendored diff; freezing built-ins would freeze the mod realm). Scripts now run on upstream `CodemodeSandboxBase` + prelude: `tools.herdr.*` namespaces, `ALL_TOOLS`, `text`/`console`/`exit`, synchronous `store`/`load`, output/store caps, call records, `// @options:` timeout that may only shorten the budget; herdr-cm audit/budget/cancel and the #216 script-scope marker stay. Same-realm eval is API restriction, not a sandbox; deterministic replay is rejected explicitly and `stop()` is cooperative. New `scripts/fan-out.js` example (spawn → wait → inspect → structured collect; demo rejects clearly) and `vendor/conformance.mjs` checks. herdr-app GUI run remains unverified.
- Async host requests + typed `hc`/`notify` mod bindings (refs #230): mods can now `await herdr.hc(method, params, {timeoutMs})` for an allowlist only — `terminal.run` (`{argv}` xor `{line}`, optional `cwd`/`env`/`labels`/`parent`), `terminal.wait`, `terminal.read`, `terminal.list` — with per-method timeout caps, a 256 KiB result cap, unknown-param rejection, and clear rejection in demo/`--check`/`--snapshot` and for every other method (generic `exec`/`run` stay denied #119; unverified `machine.exec`/`network.invite.*`/`terminal.run --on` stay rejected #71). Plumbing: JS pending registry + host drain/deliver (tick forced while pending, overlay sessions forwarded, stale-session deliveries dropped by generation), bounded TUI dispatcher (8 workers, 64 outstanding). `herdr.notify({title, body})` queues without a gesture and shows status + bell/OSC 9, rate-limited/coalesced (1 per 2 s). herdr-cm `tools.herdr.spawn/wait/inspect` are wired through it (demo degrades clearly; herdr-app adapter uses `hc()`/`notify` where present, GUI parity unverified); convert-mod now reports `hc`/`notify` Approximated. Live-hc spawn/wait end-to-end is unverified until run against a real core; mock-socket tests cover the dispatcher.
- Upstream-following hc discovery + `--debug` trace: binary search now matches herdr-app `core_bin::find` — settings.json `core` key (rtui home, else that one key from the herdr-app home where herdr-app remembers its chosen core), `HERDR_CORE_DIRS`, `herdr-core`/`hc` on PATH + usual install dirs (Homebrew/mise/Nix/cargo/…; a candidate counts only if `--version` says `hc …`), bundled core beside rtui, then login-shell PATH. Socket choice matches herdr-core `paths.rs`: `$HC_SOCKET`, else `socket` in herdr-core `config.toml`, else `$XDG_RUNTIME_DIR` / `/run/user/<uid>` / `${XDG_STATE_HOME:-~/.local/state}` — then labelled fallbacks for a core started under another environment, so an existing herdr-app core is found instead of auto-launching a second one. `herdr-rtui --debug` prints the whole trace (env, config homes, socket candidates with stat + validation/connect/RPC failure stage, other session sockets report-only, binary search hit/miss + version, auto-launch reproduced with captured stdout/stderr + re-probe; exit 0 live / 1 not). Auto-launch failures now include the captured hc stderr excerpt in the TUI pane, which also lists what was tried. Upstream discovery/socket/settings tests imported as `upstream_compat` tests (mapping in `docs/upstream-alignment.md`). No silent core install/update, no `hc connect` transport rewrite.
- `herdr-cm` mod, first slice: codemode-style orchestration as a built-in mod (same package installs in herdr-app by renaming `mod.js` to `main.js`; no CLI). Job panel with plain live/demo and own-config (`~/.config/herdr-cm/config.toml`) status, bundled example script run through a restricted `tools` object with audit log, tool-call budget, store/result caps, and cooperative cancel. `tools.herdr.spawn/wait/inspect` and `tools.llm.*` throw a clear not-yet error pending the host binding slice — nothing is faked. M0 spike (vendor patch surface for pi-codemode/pi-ai subsets, binding feasibility, script interrupt) recorded in `docs/herdr-cm.md`; gap issues #216–#225.
- Simple primitive examples + herdr-app support labels (#231): new `example-button` (one `Button`, `.on_click`, `cx.notify()`), `example-toggle` (on/off state from a `Button`), and `example-progress` (timer-driven bar, Pause/Reset) — all written the herdr-app way (`gpui-kit`/`gpui-base` + `theme()`), click-only because rtui does not deliver keystrokes into JS mods yet. Every bundled mod (34: 33 runnable + converter fixture, incl. the new `herdr-cm` from #230) is now labelled in `mods/README.md` and on its gallery card: **herdr-app: yes\*** (9 mods, code-compatible/installable in herdr-app, GUI run unverified), **partial** (1: `herdr-cm` — gpui UI + herdr-app APIs, but named `live()`/`source()` imports are rtui bindings and relative `./lib/` imports are unverified in herdr-app), or **no (rtui-only)** (24 mods importing `ratatui-shell` / rtui host bindings). Gallery drift fixed on the way (heading said 25, `example-stdlib` had no card/preview, `herdr` card still claimed default-shown after #195); `scripts/self-review.py` now fails if README/gallery labels drift or a mod is unlabelled, and snapshots the three new mods against description markers.
- `paint-clock` mod (#211): a second clock version written the herdr-app way — GPUI `PathBuilder` + `window.paint_path` from `gpui-kit`, rim/ticks plus hour/minute/second hands in three colors and digital `HH:MM:SS` — so the same mod installs in herdr-app (copy `mods/paint-clock/` to `~/.config/herdr-app/mods/paint-clock/`, rename `mod.js` to `main.js`; native vector art) and in herdr-rtui (bundled, docked right at 32 cells from manifest `size: 320`; braille letterbox approximation, one fg per braille cell). `braille-clock` (text-braille floating overlay, renamed from `example-clock` in #213) is unchanged; `canvas()` was not used because it is an rtui extension that herdr-app cannot run. Herdr-app side is upstream-shaped per `example-paint`/compat docs and was not run in a herdr-app GUI here.
- `example-clock` renamed to `braille-clock` (#213): with `paint-clock` landed, the two clock versions now say how they draw. The old name keeps working as an alias — `--mod example-clock`, settings `"mod"`, `overlay_windows` mod/key, `mod_sizes`, picker search, `openOverlay`, and `mod:example-clock` key scope all resolve to `braille-clock` (an exact installed copy under the old name still wins), so existing settings and kept-window positions do not break.
- Try-page distro picker (#205): the unkernel browser try page now lets the user choose the base system before launch — BusyBox (default, 0 MB extra), Alpine (3.86 MiB erofs), or Debian (74.2 MiB erofs, lazy Range-loaded). Images are fetched and SHA-256-verified against the pinned unkernel release `distros.json` at Pages deploy time and hosted same-origin; none are committed. All three launch shell-first with real hc; networking stays off, so `apk`/`apt` installs do not work in the try page. (Pages/dev only; not part of the 0.2.9 crates.)

- Typed `herdr.worktree` host op for herdr-cm worker fan-out: `create|list|remove|collect` only (no generic exec/shell), repo host-derived from the selected terminal's cwd at submit (`params.repo` rejected), path `<root>/<repo-slug>-<hash8>/<job>/<worker>` and branch `herdr-cm/<job>/<worker>` from validated slugs, root from settings `worktrees.directory` (upstream key, now applied; `~/` expands, relative resolves against the rtui home) else `<rtui_home>/worktrees`. Unknown params reject, `base` resolves to a SHA via `rev-parse --verify`, per-action timeout caps (create 120 s, remove/collect 30 s, list 10 s), 256 KiB result cap, global serialisation, demo/`--check`/`--snapshot` clear reject; git runs through the hardened workspace runner (driver overrides, hooks/fsmonitor neutralised, drained+capped output, mutating ops keep locks). Create is idempotent with clear conflicts; list reports orphan dirs/branches, prunable entries and prune dry-run lines (never actual prune); remove honours cleanup keep/ask/remove (ask and dirty return structured `needsConfirm`, force explicit only, locked refuses, orphan-admin cleanup confirm-gated, `deleteBranch` is `git branch -d` only); collect returns head/base/ahead, ≤50 commit subjects, ≤100 dirty files and diff numstat totals — no patch text. herdr-cm gains `tools.herdr.worktree.*`, `spawn({worktree:{job,worker,base}})` (cwd+labels; conflicts with `cwd`), `tools.herdr.collect({terminal,job,worker})`, and `worktree.cleanup` config (default `"ask"`); convert-mod reports `worktree` Approximated. herdr-app has no such binding yet (adapter throws clearly, GUI parity unverified); live spawn-into-worktree against real hc is unverified, temp-repo integration tests cover the lifecycle.

### Fixed
- Android top bar hidden when hc live (refs #335): header only appears on failure/exit, pane gets the rows.
- Android layout reclaim (refs #335 #334): session tab layer removed, one-line hc chip, banner gone, composer hidden/single-line (Enter sends once), one extra-keys row, IME inset shrinks terminal; CI layout/config gates. Acceptance device: pane >=15 rows keyboard-open.
- Android vi segfault fix attempt (refs #334): BusyBox vi FEATURE_VI_ASK_TERMINAL off (terminal query crash suspect), managed profile exports TERM=xterm-256color for hc panes. Device retest gate.
- Dev prerelease preserves direct Android APK (refs #352): publish-dev-release keep-list includes herdr-rtui-android.apk(.sha256), android workflow runs on main push and republishes, so merges never wipe the phone download.
- Android front-door ash math fix (refs #334 #352): device hc live verified, rtui tab exited `support for $((arith)) is disabled`; BusyBox now CONFIG_ASH_MATH_SUPPORT=y and wait-loop uses expr, no arithmetic expansion in managed scripts.
- Mouse-selecting a soft-wrapped line copied inserted newlines that were not in the original content: extraction joined every visual row with `\n`. The attached pane's VT grid now supplies per-row wrap flags at draw time, so wrapped rows join as the original single line (no invented spaces; wide-char continuations contribute nothing) while genuine hard line breaks keep exactly one newline. Where flags are lost (attach repaint, split-resize reflow) a terminal-pane row filled to the pane edge joins to the next as a wrap, so a hard line exactly filling the pane width joins too; sidebar/mod/chrome keep one newline per visual row (refs #344, follow-on to #304).
- Mouse text selection spilled over the split pane it started in: selection bounds used the whole terminal output area, so with a split tree a drag across the shared border highlighted and copied the neighboring pane's cells too. Bounds now resolve the split sub-pane under the press (same rects as click-to-focus; a shared-border press selects the pane a click focuses), and zoomed selection clamps to the zoomed pane actually on screen. Sidebar/mod/single-pane selection unchanged (refs #304).
- Whole input line looked selected: the focused input row painted the selection background across the full pane width, which at wide terminal sizes read as selected text instead of a shell prompt. The row is now shell-like — prompt + typed text + cursor on the normal background, focus shown by the accent prompt and cursor cell only — in live, fallback, and demo rows alike (refs #287).
- Cursor on a new line below a long shell prompt: prompt recognition rejected lines over 80 chars, so a `user@host` prompt with a deep/versioned directory stayed in the output and a synthetic `$ ` input row (with the cursor) appeared below it. Prompts are now recognized up to the hc screen width (200 chars; price/history/sentence guards unchanged), the prompt line becomes the input row with the cursor at its end, and the input row shows the full prompt when it fits leaving typing room instead of truncating it to half the pane — left-truncation (`…` + tail) only on narrow panes. Prompt styles not ending in `$`/`#`/`%` are unchanged.
- Split eviction honesty: two panes max, but `prefix+v`/`prefix+-` on an already-split tab silently evicted the non-selected pane — the terminal being watched vanished with no explanation, and help/which-key/tab label never stated the model. Now the split is refused before anything spawns, with feedback naming the terminal that would have been hidden, the two-pane limit, and the routes back (`Ctrl+B x` closes the split first, or select that terminal in the sidebar; configured prefix named). Help and which-key read `split beside/below · 2 panes max`, and the tab label follows the panes (`main·2p` while split, marker gone after `prefix+x`; inactive split tabs keep theirs). No pane tree/resize/nesting yet — that stays a later slice.
- Clock/mod Close semantics: bundled mod `Quit` buttons quit the whole program — wrong; a mod button should quit the MOD. New gesture-bound `cx.close()` (dock/overlay aware, feedback names the mod) + host action `close`; bundled buttons now say `Close`, `cx.quit()`/`Ctrl+B q` still quit the app. Herdr-app GUI unverified.
- Typing could go to an invisible terminal: with a split showing two panes, selecting a third terminal in the sidebar (or switching tabs) left the split on screen while typing/send targeted the invisible selection. Now the typing target is always visible — selection outside the split shows that terminal alone (split state kept, returns when a split member is reselected), `prefix+z` zoom shows only the focused terminal instead of the whole split area, and the status pill names the target in every state (`Pane t3`, `Sidebar t1`, `Locked t2`, `Overlay t3`, `Prefix… t3`, `Zoom t3`) persistently instead of only in transient "sent to …" feedback. `prefix+Tab`/plain Tab (Sidebar/Mod) and `prefix+Esc`/Esc (from Mod) now exit zoom instead of focusing an invisible Sidebar/Mod/Pane; `prefix+hjkl` switches the zoomed split pane in place (stays zoomed, pill names the new target).
- Agent TUI pane stuck on one line (no new line, `reset`/`clear` useless): full-screen programs guard against paste, and rtui submits by paste+Enter, so the Enter was swallowed as a newline inside the paste and submitted lines concatenated. Recovery keys now reach the program via hc `terminal.keys`: bare Enter (empty draft) sends a real Enter key — press Enter again and the accumulated line submits — Ctrl+C interrupts (copy still wins with a selection), Tab/Shift-Tab/Esc/Up/Down are delivered in Pane focus, and locked mode actually delivers keys instead of reserving-and-dropping them. Sidebar rows are name-first: address prefix stripped, detail/`@machine` dropped before the name truncates, hash-like names shortened.
- Locked mode is now a single chord: **Ctrl+g** toggles lock both ways (was `prefix+g`, two layers for a feature that exists to avoid key conflicts). While locked only Ctrl+g is intercepted; every other key incl. the prefix is reserved for the program. Ctrl+g is essential (cannot be remapped away) and `prefix: "ctrl+g"` is refused as a conflict.
- Mod could not be turned off (overlay kind): picker re-selecting an open overlay mod re-opened it instead of closing, and `(none)` closed only the dock, so an overlay mod had no picker off switch despite the footer promising "re-select closes". Now re-selecting the current ● mod turns it off for every kind (dock/main/none/overlay), `(none — turn off mods)` turns off the dock plus all open overlays naming what turned off, feedback for a persisted default says it returns on restart and names the clear route (`Shift+S` on none), and a turned-off dock mod no longer runs timers/hot-reload/hotkeys until re-opened.

- `paint-clock` / `example-paint` Quit buttons did nothing: both gpui-style mods rendered a `Button` with no `on_click` handler, so clicking Quit was a dead button (the rtui-shell string action `"quit"` cannot be used there — the same mods install in herdr-app, where `on_click` takes a function). New gesture-bound `cx.quit()` host effect (click/hotkey handlers only; timer/load/render calls drop, like copy/open) quits the TUI from docked and overlay mods alike, both Quit buttons call it guarded (`if (cx.quit) cx.quit()`, so herdr-app does not break) are labelled `Quit (Ctrl+B q)`, and stack under Refresh so the label fits the 32-cell dock instead of truncating; `scripts/self-review.py` now fails on any bundled-mod `Button.new(...)` chain with no `on_click`, and the paint-clock cast scenario clicks Quit instead of pressing the quit key. Herdr-app GUI behavior remains unverified.
- Try page Report issue button: beside **Launch shell (unkernel)** on `docs/try.html`, so try users can report what was not expected. It opens a prefilled GitHub new-issue form (`[try] unexpected: ` title; What happened / What I expected / Steps) in a new tab so the shell session is not lost, prefilled only with page-visible context (chosen distro, try version stamp, real-status text) for the user to review/edit before submitting; nothing else is collected. `scripts/self-review.py` guards the button + prefilled URL. (Pages/dev only.)
- Try page BusyBox permission + clock picker: the mounted `/work/herdr-rtui` arrived `0644`, so `./herdr-rtui` in the shell was `Permission denied` even though the PATH wrapper worked, and the mod picker was empty (`mods discovered (0)`) because boot copied the binary to `/tmp/bin` but left mods in `/work/mods`, where bundled discovery never looks (next to the binary, never cwd). Boot now `chmod +x`es the `/work` copies too, mounts only the two clock examples (`braille-clock` + `paint-clock`, entry + manifest) and copies both next to the real binary (`/tmp/bin/mods/`), so they sit side by side in the picker; boot output proves it with `--list-mods` and `./herdr-rtui --version`. Gallery and `mods/README.md` also list `paint-clock` immediately after `braille-clock`. `scripts/self-review.py` fails if the chmod/clock-copy/boot-proof or clock adjacency regresses. (Pages/dev only.)
- `prefix+x` with nothing to close read as a dead key: with a mod docked, one tab, and no split, it only showed a truncated `last tab — pre…` status hint (the mod stayed, unexplained). Semantics are unchanged — x closes the split pane, else the tab, never the mod dock — but the hint now says so and names the route out (`last tab · x won't close mod — Ctrl+B m → None closes it`, configured prefix named), and last-action feedback now leads the status bar detail ahead of the static hints/count, so a 100-column (even 80-column) bar truncates static text before the feedback. README EN/繁體中文, user guide, and the legacy-hotkeys panel no longer say x closes "pane/tab" ambiguously.
- Script timeout is a script error, not a poisoned mod session (#216): a mod running a mod-evaluated script (eval/`Function`, e.g. herdr-cm `runScript`) brackets the run with a host script-scope marker (`__rtui_script_scope`, feature-detected); the loader interrupt handler tags a segment timeout inside script scope, the host grants a fresh 100 ms budget for settling the run and the render extract, and `poison_if_fatal` exempts the tagged timeout — the mod stays alive and renders `script timed out (host interrupt)` as the job result instead of dying until hot reload. (Measured: this QuickJS interrupt is uncatchable from JS, so `runScript` defers the start to a microtask and a host timeout hook settles the run.) Runaway mod code with no script in scope, OOM, and stack overflow still poison as before. herdr-cm core also gains a total wall-clock script budget (default 5 min, `opts.budgetMs`) and cooperative cancel token, both checked between provided awaits (before/after tool calls and the provided `sleep`, on store/load, on return); an `await sleep(0)` loop now ends in `script budget exceeded` instead of running forever, and an in-flight tool result after cancel/budget expiry is discarded. Neither check preempts a synchronous segment (host interrupt is that bound) or an in-flight request. herdr-app has no script-scope marker yet, so segment-timeout behavior there is unverified; budget/cancel still apply.

- Try-page Debian first-boot flakiness + status honesty (#229): boot setup copying `herdr-rtui`/`hc` into `/tmp/bin` now retries up to 5 times with each attempt visible in the terminal (first Debian launch could hit transient `cp`/`chmod` Input/output errors, leaving `hc: Permission denied`; a fresh retry passed — root cause not established, persistent failure still ends in `HC FAILED`). The page status no longer claims `REAL hc` immediately after spawn: it shows a neutral "waiting for boot check" until the shell reports `Shell ready` (hc live), and an explicit failure status if it reports `HC FAILED`. (Pages/dev only.)

### Changed
- Web pages: removed codemode/handover everywhere (handover space/chip/demo, CM status, gallery card, mentions EN/繁中); status bars plain web chrome. Web only, code unchanged.
- Architecture proposal subpage (EN/繁中, linked from story, published via pages.yml): herdr-core vs herdr-shell core naming, ui-backends gpui/ratatui/headless/android, UiBackend trait sketch, today vendored reality, risks — labelled proposal, not shipped upstream.
- Mainpage rewritten around CLI-lovers positioning (EN/繁中): fast Ratatui client slogan, shell/QuickJS tagline, dogfooding, static musl/bundled hc/JS mods/split panes, prominent browser try + star CTA; features lead rewritten, story gains Muse pair workflow; honest in-progress roadmap labels kept.
- Mainpage star CTA (EN/繁中): prominent ⭐ Star on GitHub / 給我們一顆星 button on home plus one small story-footer repeat, linking the repo; no star-count number.
- Mainpage home gains shiny-points chips under the slogan (EN/繁中): real Linux in browser, handover, Android dev, Game Boy mod, single-pane sharing looking-forward, keyboard+mouse, JS mods hot reload, dogfood — each tap jumps to its space, honest labels inside.
- Mainpage looking-forward section gains single-pane sharing (EN/繁中), labelled design/in-progress not shipped: one pane as its own endpoint, server-side enforced in hc fork, read-only + pointer modes, mandatory per-guest expiring token, local→LAN TLS→Tailscale routes, isolated multi-share.
- Mainpage looking-forward section extended (EN/繁中) with the dogfood vision — human + Muse, same agent, same pane, watched live from desktop/Android/web over the Tailscale machine route, approve-from-phone when blocked, honest event status, friction becomes bugs — with pieces-today labels and fork-consumption wording corrected to "switching to" (PR open at writing); not shipped end-to-end.
- Mainpage story space gains a looking-forward section (EN/繁中): Android app merged/sideload status with hc-live-on-device UNVERIFIED, hc fork rolling dev builds, Tailscale machine-route plan (upstream design + unmerged prototype) and unkernel+Tailscale web idea — honest merged/dev/unverified labels, no APK/Play Store claim.
- Borderless outer edges + icon/color status (refs #314):
  far-left/right edges flush, dividers stay handles; status
  word where it fits, `✓` done, blocked ≠ error, demo labelled.

- Try + gallery pages follow mainpage chrome (shared top bar with logo/back-to-spaces/theme toggle, pinned honest status bar, light theme; try boot/distro/report unchanged, gallery cards unchanged) and stale preview/gallery/demo images refreshed from the current UI (`--snapshot --demo`, labelled demo).

- Agent workflow docs: topic flow R → I → R (request/review in R,
  dedicated implementation chat per topic, human review in R as the
  close gate) replaces the job-specific Reviewer chat as the default
  in `docs/Agents/MUSE.md` and `AGENTS.md` STOP rule 8; canonical
  test-environment list 1–8 documented (local real hc, downloaded
  dev, Google Cloud Shell, unkernel try, CI, demo partial,
  herdr-app check-passed/GUI, agent's own herdr-rtui), with the
  rule that reports name environment + version and `UNVERIFIED:`
  names environments not run.

- Per-space base color: each space gets a deterministic identity hue (stable hash of the name into a curated 8-hue palette, contrast-checked against bundled themes; same name, same color, every session/machine). Applied as hue only — space name, active tab fill, focused pane border, mode pill, brand — geometry never moves when switching spaces, background unchanged, and state symbols keep their state color+shape so identity and status never fight. Settings `"space_color": "auto"|"off"` (default auto, `--space-color` CLI) and `"space_colors": {"name": "#rrggbb"}` overrides (rtui extensions); invalid values fall back with `--check` errors. Text on filled surfaces picks fg by luminance.
- Chrome stability + color: long labels no longer break the layout at narrow widths. Live is a single vivid green `●` (demo/no-hc keep their word: `○ demo` / `○ no hc`), sidebar terminals/spaces use colored status symbols (`●` working, `!` blocked, `○` idle, `×` error, `?` unknown; shape differs, never color alone) instead of `[working]` text that truncated names, machines read `@ name (count)` with a state-colored `@` (green connected/local, amber unreachable, dim unknown, dim `(local)` suffix; empty machines collapse to one line, action keys move to the status bar), selection is full-row highlight + bold with no `>` marker (active space: accent + bold, no fill), pane titles are `label ●` (+ `· demo` / `× read`) ellipsized to the pane budget instead of jamming hint phrases into the border, the report button is `[report]` below 100 columns, status hints shorten below 100 and segments ellipsize/drop in priority order instead of truncating mid-chord, and tab click regions use display width so CJK tab names align. New settings `"icons": "unicode"|"ascii"` (rtui extension, `--icons` CLI) switches symbols to `* o ! x ?` for fonts without the shapes; invalid values fall back to unicode with a `--check` error. Frame tests cover 60/80/100/120 columns.
- GitHub account renamed `shawn111` → `jshawnwang`: project page, try page, and gallery links now point at `jshawnwang.github.io/herdr-rtui/` (GitHub Pages URLs do not redirect after a username change), and live repo links — README EN/繁體中文, project page EN/繁體中文, gallery, user guide, report-issue URLs, npm installer/package metadata, Pages/release workflows, and install/publish scripts — point at `jshawnwang/herdr-rtui` instead of relying on the old-name redirect. Historical review/changelog records keep the old name as written at the time. `scripts/self-review.py` now fails if the old owner name reappears in live docs.

## 0.2.9 — 2026-12-14

### Added
- Causal-graph flowchart pixels (refs #567): graph panel (button + Enter cycle detail/graph/evidence/unknowns/mermaid) draws the flowchart as SVG pixels in Rio/kitty — layered TD layout, rect/diamond, grey arrows, status colours ok/bad/unknown/info, yes/no edge labels, readable stroke-font label paths (host resvg has no fonts; zero binary-size font cost, non-ASCII labels degrade to `?` in pixels, full text stays in stepper/Mermaid). New rtui-extension inline `image({svg, alt, w, h})` (upstream `image()` is asset-path only; compat cost in mod-compat EN/繁中): 64 KiB cap, panel cap 96x32 cells (file image/svg keep 32x6), allocated-rect two-frame upload + one pending redraw frame, letterboxed, content-hash cache (static panel never re-rasterizes/re-uploads, idle CPU unchanged), external references dropped by refuse-resolvers, `data:` href refused, scripts never run. Non-graphics/`mod_graphics` off/snapshot/demo: honest alt + stepper, never blank. Fixes large-pane button stretch (weight-0 intrinsic button width in h_flex, opt-in) and mod JS-error paths (null-graph guards, flowchart failure panel). Docs EN/繁中 parity. UNVERIFIED: kitty terminal itself, Android, Windows/macOS, light theme.
- Space instances (refs #459): a space is an instance, not a path grouping — `prefix+n` instantly creates a new space at the current pane's recorded path (hc record cwd; live `cd` untracked and never moves a pane), spawns its first pane there, switches to it in a new tab, focus in pane, sidebar row inline-renames with the folder name pre-selected (typing replaces, Enter/Esc keeps; no picker). Same workdir can hold many spaces, duplicate names allowed with no `·2` suffix; identity + name persist in hc terminal labels (`rtui.space.id`/`rtui.space.name`, verified hc 0.1.23 spawn/list/update) and survive restart. `prefix+c`/splits/new tab inherit the space (legacy spaces adopted into an instance with same membership on rename or pane-add; unlabelled terminals otherwise keep derived grouping). `prefix+,` / double-click sidebar name / `≡` menu renames later; `Alt+Shift+Up/Down` cycles same-name instances as distinct spaces (fold/color/active distinct). Default `prefix+n/p` tab-cycle removed: tab cycle is `Alt+Left/Right` only, `prefix+p` released, `tab.next`/`tab.prev` stay bindable; new `space_new`/`space_rename` actions remap/disable in keys.json. Docs EN/繁中 parity. UNVERIFIED: cross-machine space creation, Android, other platforms.
- `gameboy/` gallery entry hosted in-repo (RECIPE + preview + generated main.js layout, sync drift check) (#329).
- `gameboy` shell matches herdr-app mod pattern: theme tokens, header + chip, div-chip joypad (#329).
- `gameboy` now installs in both herdr-app (`herdr-app check` 0.1.21 passed, GUI unverified) and herdr-rtui: upstream-shaped shell, right dock (#292).
- Vendored herdr-shell headless runtime (#193): herdr-app's herdr-shell is now vendored as a headless patch stack (`vendor/herdr-shell`, pinned in `UPSTREAM.toml`) with a daily sync canary, a forbidden-deps guard (no GPUI/wgpu/Wayland/X11/font-kit/Cranelift in the graph), a vendor size budget, headless runtime seams, a Ratatui adapter for the vendored semantic seam, and an async core in the `herdr-shell-headless` proof binary (relative imports, props, `cx.spawn`/`timer`/`sleep`). This is upstream-alignment groundwork toward sharing the mod runtime with herdr-app; the shipped TUI still runs mods on ratatui-shell, so there is no user-visible behavior change from this item alone.
- Upstream sync automation (#193): the daily `upstream-sync` workflow now opens one updating sync PR when vendored herdr-shell drift is clean (patch stack applies; forbidden-deps guard, workspace check, headless tests, vendor size budget pass), and files/updates one drift issue when it is broken. Pin advances only inside that PR for human merge after the full matrix; bot diff allowlisted to `vendor/herdr-shell/**` + `Cargo.lock`, never workflow files. `scripts/upstream-sync-apply.sh` + fixture tests; canary remains read-only detection.
- Layout switching (#194): `prefix+L` (`prefix+shift+l`) cycles layouts without restart — the six bundled presets (embedded in the binary) plus rtui-home `layouts/*.json` (`main` first, then alphabetical, wrapping; rtui-home shadows a preset), applying the root theme/colors and switching to the referenced mod; load failure keeps the old layout/mod/palette. Session-only, settings.json untouched. Upstream parity: `layout.switch` command in keys.json (upstream `ctrl-shift-l` works as written, `layout.switch:<name>` for a named layout); hr still ships no chord defaults, `prefix+l` stays spatial focus-right, plain Ctrl+L stays with the program. Settings `layout` may now name a bundled preset directly.
- Mod overlays (#192): upstream `openOverlay`/`closeOverlay` in cells — dialog (centered, dims, Esc closes, `modal` click-beside rule), popup (pointer/top, Esc/click-beside closes), window (non-modal floating, title-bar drag, `key` position memory, `keep` reopens next start via settings `overlay_windows`, never steals keyboard). Manifest `overlay:{...}` defaults are parsed and reported in `--check`/`--list-mods` (bad objects are manifest errors); picker choice, explicit `--mod`, and a settings default open overlay-declaring mods floating over the panes (overlay declaration wins over docking). Opening is gesture-bound (#121); overlay mods get `props()` = spec props + `overlay` id and tick/hot-reload as their own session. example-clock is now a kept window overlay (face + digital, no buttons) instead of docking. Deferred: layout-block overlays, drag-by-any-press, Esc delivery into window mods.

### Changed
- Default layout: no mod strip (#195). The default frame is sidebar + terminal at full main height (hc-live/demo status stays in the tab bar); enabling a mod — picker `prefix+m`, explicit `--mod`, a settings `"mod"` default, or `prefix+L` switching to a layout whose referenced mod docks by its place (layout presets are `place: main` and fill the main area) — docks it by manifest `place`/`size`: right split at `size` columns by default, `bottom`/`left`/`top` on that side, `main` replaces the main area (layout presets), `none` shows no pane. The picker gains a `(none — close mod)` row; re-selecting the current dock mod toggles it off, restoring the full-width terminal (overlay mods float instead, #192; None closes the dock only). Opening a non-focusable mod does not steal typing; `prefix+h`/`l` moves terminal ↔ right dock. `{`/`}` and separator drag resize the dock, saved per mod in settings `mod_sizes`. A side dock shrinks so the terminal keeps 40 columns, falling back to a bottom split only when even a 24-column dock would squeeze it. Legacy `main_split` is reported ignored in `--check`, never reinterpreted. The `herdr` dashboard is now a normal openable mod (`place: right`, 52 cols) instead of an always-on strip.

## 0.2.8 — 2026-12-13

### Added
- Causal-graph flowchart pixels (refs #567): graph panel (button + Enter cycle detail/graph/evidence/unknowns/mermaid) draws the flowchart as SVG pixels in Rio/kitty — layered TD layout, rect/diamond, grey arrows, status colours ok/bad/unknown/info, yes/no edge labels, readable stroke-font label paths (host resvg has no fonts; zero binary-size font cost, non-ASCII labels degrade to `?` in pixels, full text stays in stepper/Mermaid). New rtui-extension inline `image({svg, alt, w, h})` (upstream `image()` is asset-path only; compat cost in mod-compat EN/繁中): 64 KiB cap, panel cap 96x32 cells (file image/svg keep 32x6), allocated-rect two-frame upload + one pending redraw frame, letterboxed, content-hash cache (static panel never re-rasterizes/re-uploads, idle CPU unchanged), external references dropped by refuse-resolvers, `data:` href refused, scripts never run. Non-graphics/`mod_graphics` off/snapshot/demo: honest alt + stepper, never blank. Fixes large-pane button stretch (weight-0 intrinsic button width in h_flex, opt-in) and mod JS-error paths (null-graph guards, flowchart failure panel). Docs EN/繁中 parity. UNVERIFIED: kitty terminal itself, Android, Windows/macOS, light theme.
- Space instances (refs #459): a space is an instance, not a path grouping — `prefix+n` instantly creates a new space at the current pane's recorded path (hc record cwd; live `cd` untracked and never moves a pane), spawns its first pane there, switches to it in a new tab, focus in pane, sidebar row inline-renames with the folder name pre-selected (typing replaces, Enter/Esc keeps; no picker). Same workdir can hold many spaces, duplicate names allowed with no `·2` suffix; identity + name persist in hc terminal labels (`rtui.space.id`/`rtui.space.name`, verified hc 0.1.23 spawn/list/update) and survive restart. `prefix+c`/splits/new tab inherit the space (legacy spaces adopted into an instance with same membership on rename or pane-add; unlabelled terminals otherwise keep derived grouping). `prefix+,` / double-click sidebar name / `≡` menu renames later; `Alt+Shift+Up/Down` cycles same-name instances as distinct spaces (fold/color/active distinct). Default `prefix+n/p` tab-cycle removed: tab cycle is `Alt+Left/Right` only, `prefix+p` released, `tab.next`/`tab.prev` stay bindable; new `space_new`/`space_rename` actions remap/disable in keys.json. Docs EN/繁中 parity. UNVERIFIED: cross-machine space creation, Android, other platforms.
- Homepage live-try promotion (#183): the GitHub Pages homepage (EN + 繁體中文) now leads with a primary "Try live in browser" button and a section right after the preview showing the unkernel path (Launch shell → `herdr-rtui` → `Ctrl+B m` → `example-clock`), with the analog clock gallery image as the mod-power showcase and the JSPI browser requirement stated. Real herdr-rtui + herdr-core, not demo data.
- TUI mod picker (#175): `prefix+m` (or click the mod strip title) opens a modal overlay listing bundled + installed mods grouped, current marked; type to filter, Enter/click switches without restart (load failure keeps the old mod + error), Esc cancels, Shift+S saves the highlighted mod as the settings default (switching is otherwise session-only). Discovery never reads cwd mods or the herdr-app home; installed shadows bundled by name. `--list-mods` now lists the same grouped bundled + installed mods.
- GPUI vector painting auto-routed to braille canvas (#172, route B): herdr-app mods drawing with `PathBuilder` (fill/stroke, move/line/curve/close, px or percent coords) + `window.paint_path(...)` now render as braille art on the route A canvas backend instead of inert stubs — uniform-scale contain+center letterbox (never x/y stretch), scanline fill, stroke width scaled uniformly, curves flattened, consecutive `paint_path` calls overlaying in call order. Approximated, honestly: `Background` gradients/checkerboards degrade to the first/solid color, px paths use their bounding box as viewport (declared element size unavailable at capture), dashed strokes/`arc()` not implemented; convert-mod reports the paint verbs as approximated with those limits. Proof mod `mods/example-paint` (upstream-shaped) alongside `mods/example-canvas` (rtui extension): paint is the convenient path for porting herdr-app mods unchanged, canvas the beautiful path with finer control in cells for new hr-native mods.
- Canvas shape-list node (#173, route A): `canvas(shapes, {height, title})` builder (rtui extension, not herdr-app/GPUI API) draws line/circle/rect/points shapes in normalized 0..1 coords (y down) on Ratatui Canvas with Braille marker, per-shape `fg`, aspect-corrected circles, caps (512 shapes/canvas, finite coords). JSON mods can use the node too; convert-mod reports `canvas()` as a supported rtui extension. Proof mod `mods/example-canvas`. This is the raster backend route B (#172) auto-routes GPUI `PathBuilder`/`paint_path` onto.
- example-clock analog face (#171): the clock example now draws a braille analog face (rim, hour ticks, hour/minute/second hands advancing smoothly) with a small digital `HH:MM:SS` underneath, instead of a plain time string in a box. Mod-only — computed in JS and rendered with the existing `text()` API, no host canvas node; hands share the face color (one fg per text row).
- Shortcut config (#163 PR 2, refs #105): exact modifier matching (unbound Alt+]/Ctrl+q/Alt+j never fall through to plain keys); prefix must be a ctrl/alt/cmd chord (invalid falls back to ctrl+b, reported in --check + status); essential prefix keys (entry, Tab/Esc/Enter focus, q quit, g locked, ? help) are trap-proof against hotkeys:false/remap/disable/keys.json overrides; keys.json real scoping (global / terminal Pane-only / mod:<name> loaded-only / layout:<name> active-only / prefix extension; unknown sections ignored + reported, never flattened); object {command,args} honoured, "" disables optional keys; terminal send: bindings map to draft editing (ctrl-w/alt-b/alt-f/enter/text) until raw attach, unknown send: reported; settings start_focus/start_locked; --check prints the effective key table grouped by scope with user/core/mod source and shadowed/disabled/ignored marks. hr still ships no chord defaults.
- Shortcut design (#163, PR 1): Focus (Pane/Sidebar/Mod/Overlay) + `prefix_pending` + `locked`, upstream naming, no vim mode labels. Start in Pane; Pane plain Tab/Shift-Tab/Esc are reserved for the program (honestly not delivered until raw attach), plain Tab cycles only in Sidebar/Mod. Core prefix table is built-in and mod-independent (`prefix+Tab` cycle, `prefix+h/j/k/l` spatial focus, `prefix+Esc`/`Enter`, `prefix+g` locked toggle both ways with prefix buffering + 500 ms flush, plus existing q/?/b/c/n/p/1..9/x/v/-/i/Shift+r); precedence user keys.json > core > mod, mod collisions shadowed + noted. hr ships no chord defaults. Bundled mod collisions fixed (legacy-hotkeys panel lists core keys and binds nothing, layout terminal selection moved to `prefix+down/up`, report-issue/layout enter/esc duplicates dropped).
- QuickJS runtime aligned with upstream (#165): mods now run on `quickjs-jit` + `quickjs-jit-stdlib` at the same pinned revs as herdr-app (interpreter only, no JIT runtime), replacing rquickjs 0.8. `buffer`/`crypto`/`path`/`url`/`zlib` are real LLRT standard modules instead of fake stubs (real sha256, Buffer, gzip); `node:` spellings resolve to the same modules. Binary grows (~+7 MB stripped) and transitive pins match herdr-app's lock.
- Report issue by default: **[ Report issue ]** button always in the tab bar (any mod) and in the default mod; click copies the prefilled issue URL with diagnostics and opens it. `Ctrl+B i` unchanged; mod buttons with action `report_issue` are host-handled.
- Keyboard-shortcut help overlay (#152): `Ctrl+B ?` (`prefix+?`, configurable legacy prefix) opens grouped shortcuts + your bindings; `Esc`/`q`/`?` closes without quitting. Mods get the same host-built data via `herdr.helpSections()` / `herdr.prefix()`; `example-help` renders it instead of hard-coding keys or Ctrl+B; rows reflect your prefix, binding overrides, and remap/disable.
- Docs: mod trust is upstream-aligned with no capability grants (#119): `docs/project-goal.md` and `docs/upstream-alignment.md` now record the owner decision — mods in hr's own home are trusted code, the herdr-app home is import-only (#132), landed protections are #120/#121/#122, `run`/`exec` stay denied, and remaining gaps stay tracked in #103/#132.
- Install review before execution (#122): `--install-mod` now prints a static review (files, sizes, API tokens found) before any candidate code runs to validate, and `--dry-run` prints that review and exits without validating or copying — dry-run untrusted mods first. The token scan is a heuristic, not a sandbox; a normal install still validates by loading after the report.
- Bundled herdr-core (#127): release/dev archives (Linux, macOS) and npm installs now include a pinned, unmodified herdr-core binary beside herdr-rtui, so a plain first run is real with no separate install and no network. herdr-core is Apache-2.0; its LICENSE + THIRD-PARTY-NOTICES ship in licenses/herdr-core/ with version + SHA-256 matching the upstream manifest. A user-installed hc/herdr-core still wins. Windows/Android archives remain notify-only (no verified transport/upstream target).

### Fixed
- `gameboy` screen now paints in herdr-app GUI: sized container + pixel coords (check-passed was not GUI-visible) (#329).
- Windows full-matrix tests (#187): the Termux path test is gated to Unix (Termux `/data/data/...` paths are not absolute on Windows), the auto-launch shell test uses a platform-absolute `$SHELL` (a drive-letter path on Windows, where `/bin/fish` and drive-relative paths correctly fall back to `sh`), and the LLRT `path.join`/`dirname` assertions normalize separators (Node win32 backslashes on Windows, POSIX slashes elsewhere). Test-only; runtime behavior and the #103 relative-SHELL protection are unchanged.
- `readFile` regular files only (#107, partial): a FIFO, device, socket or other non-regular file is now rejected before opening instead of blocking the host (a FIFO with no writer hung `readFile`); directories keep their error. Other #107 items remain open.
- Numeric config clamp before cast (#106): `sidebar_width` and `main_split` are clamped in u64 before casting to u16, so values above 65535 no longer wrap (e.g. 65556 no longer becomes 20); a non-numeric `sidebar_width` now reports a config error instead of being silently ignored.
- Sidebar selection stays visible with many terminals: rows window to the sidebar height (draw and clicks share the window), and CJK/combining text uses display width in ellipsize, prompt truncation and the input cursor, so the cursor no longer lands inside a wide glyph (#108).
- Relative PATH/HOME/SHELL never execute (#103, partial): hc/herdr-core PATH lookup searches absolute directories only (empty/`.`/relative entries skipped), the `~/.local/bin` fallback requires an absolute HOME, and auto-launch uses $SHELL only when absolute, otherwise `sh`. Mod import containment remains open in #103.
- Esc/plain-q accidental exit (#151): Esc in the spaces sidebar (or a second Esc after backing out of the main/mod or terminal pane) quit hr, and plain `q`/`Ctrl+C` quit too. Esc is now back/cancel only — in the sidebar it clears the machine/space filter — and plain `q`/`Ctrl+C` without a selection only hint; the built-in quit key is `Ctrl+B` then `q` (`prefix+q`, configured prefix honored, keys.json/mod binding wins, `hotkeys` remap/disable applies), matching legacy herdr detach without needing the legacy-hotkeys mod. Quit buttons and user-bound quit actions still work.
- Input drafts are per terminal (#104, partial): a draft typed for one terminal is stashed when selection moves to another terminal (click, keyboard, or snapshot refresh) and restored, with its cursor, when you switch back, so Enter on the second terminal can no longer send the first terminal's text. The mouse items in #104 (mod-strip click collapse/persist, wheel scrolling, sidebar click focus) remain open.
- Release/CI hardening (#86, part 1): full releases require a strict `vX.Y.Z` tag and a manual full run must be dispatched from that tag ref with a matching tag input, so artifacts are bound to the checked-out tag; every workflow checkout sets `persist-credentials: false`; the release build no longer uses rust-cache; cargo test/build/zigbuild run with `--locked`.
- Host effects are gesture-bound (#121): `copyText`/`openUrl` queue only synchronously inside a click handler (max 4 per click); load-time, timer, and async-after-return calls are dropped, so an effect cannot be stashed to ride a later click.
- Cwd mods never auto-run (#120): named mods resolve only
  from `mods/` next to the binary, `<exe_dir>/../mods/`, and
  the rtui home — a checkout's `mods/` runs only via an
  explicit `--mod` path. Relative HOME/XDG/HERDR_*_HOME
  values are ignored instead of resolving under the cwd.
- OpenCode/agent pane blank + read-failed (#74): `terminal.read` is now screen-only (`lines: 0`) — asking for history lines made hc stitch alt-screen scrollback (~25 s while an agent works, measured live with OpenCode 1.19.6 + hc 0.1.23), so every poll timed out. The pane also crops a larger-than-pane screen to its content (200x120 hc terminals center agent UIs around line 50/column 65; the plain tail window rendered blank): tail-following for shells/streaming, densest window dedented for centered agent TUIs, in both the host pane and mod `pty_pane`. Leading blank screen lines are trimmed on decode. Scrollback beyond the screen remains attach-stream work; hc reports no status for OpenCode (`status: null`), so no working/blocked badge can surface yet.
- Settings home alignment (#132, part 2): settings/keys/themes/layouts now read from the rtui home only — the herdr-app home is an import source only, never layered/read automatically; `--check` notes app settings/keys as `importable (not read): … — copy into … to use`, and mod config roots are rtui-home only.
- Mod home alignment (#132, part 1): mod discovery and named-mod resolution now use the rtui home only — mods in `~/.config/herdr-app` are an import source, never auto-run or silently resolved. `main.js` (upstream canonical) now wins over legacy `mod.js` when both exist.
- Windows npm install PowerShell quoting (#87): archive/destination paths now pass via environment variables to a fixed Expand-Archive command instead of string interpolation, so quotes in TMP/username cannot break or inject. (openUrl shell-free opener + validator landed earlier.)
- Default run still demo with herdr-core installed (#123):
  auto-launch searched PATH only for `hc`, so an upstream
  install named `herdr-core` on PATH was invisible. PATH
  now accepts both names. When no live hc is reachable,
  plain `herdr-rtui` notifies with the reason + remedy and
  asks before demo preview (non-TTY exits non-zero);
  `--check` without a live hc (and without `--demo`) exits
  non-zero. Demo is explicit preview only.
- Unkernel try page said "hc socket found but not
  answering" while `hc ls` worked: the aarch64 core leaves
  its socket at the bind default mode 0755 there, and
  rtui's socket validation refused any permission bit for
  others. Connecting to a Unix socket needs write
  permission, so other-read/execute cannot reach the core;
  validation now refuses only others-write (0777/0757
  still refused, owner + parent-dir + peer-uid checks
  unchanged), and the live 0755 socket connects.
- Why default demo (#112): fresh installs landed in demo
  because (a) every install quick-start told users to run
  `herdr-rtui --demo`, and (b) without `hc` on PATH there is
  no real shell to auto-launch, yet the remedy only said
  "install hc" with no download. Install docs (README,
  README.zh-TW, user guide, project pages, npm README) now
  lead with downloading herdr-core from https://herdr.dev/
  and running plain `herdr-rtui` (auto-launch); `--demo` is
  labelled preview-only. The no-hc pane and `--check` name
  the download URL + release manifest, and auto-launch also
  finds `hc` beside the herdr-rtui binary or in
  `~/.local/bin` when PATH misses it (never `./hc` in cwd;
  both `hc` and the tarball's `herdr-core` name accepted).
  Default layout/mod also read as demo: the default was the
  `example` tour mod in a one-line marketing strip, even
  when live. Default is now the functional `herdr`
  dashboard mod (live status/counts/table/key hints,
  embedded fallback included); `example` stays a tour.

### Changed
- Dev version names now carry the merged PR number and use
  the next patch as base: `<next-patch>-pr<PR>-<MMDDHHMM>`
  (e.g. last release `0.2.7` -> `0.2.8-pr111-12122229` for
  PR #111), so `--version`, the dev prerelease title,
  tarball directory and try page all name the PR a dev
  build came from. Next patch because semver sorts a
  prerelease before its release: `0.2.7-pr...` would sort
  before the already-released `0.2.7`, while `0.2.8-pr...`
  sorts after `0.2.7` and before `0.2.8`. `Cargo.toml` /
  npm / status lines stay at the last released version and
  sync after each formal release. The number is read from
  the squash-merge subject (`(#111)`) or merge commit,
  `pr0` when no PR is identifiable, and a manual `release`
  run can override it with the `pr_number` input. Formal
  releases and npm are unchanged.
- Unkernel try page now runs the rolling **dev** build, not
  formal latest: the dev prerelease also publishes an
  aarch64-musl asset (`herdr-rtui-dev-aarch64-unknown-linux-musl.tar.gz`,
  zigbuild cross leg in the dev matrix), Pages fetches it
  same-origin (redeploying after each dev release; formal
  latest only as a labelled bootstrap fallback), and
  try.html shows the bundled version. Formal `v*` releases
  and npm are untouched — dev stays a prerelease, never
  Latest.

### Added
- Causal-graph flowchart pixels (refs #567): graph panel (button + Enter cycle detail/graph/evidence/unknowns/mermaid) draws the flowchart as SVG pixels in Rio/kitty — layered TD layout, rect/diamond, grey arrows, status colours ok/bad/unknown/info, yes/no edge labels, readable stroke-font label paths (host resvg has no fonts; zero binary-size font cost, non-ASCII labels degrade to `?` in pixels, full text stays in stepper/Mermaid). New rtui-extension inline `image({svg, alt, w, h})` (upstream `image()` is asset-path only; compat cost in mod-compat EN/繁中): 64 KiB cap, panel cap 96x32 cells (file image/svg keep 32x6), allocated-rect two-frame upload + one pending redraw frame, letterboxed, content-hash cache (static panel never re-rasterizes/re-uploads, idle CPU unchanged), external references dropped by refuse-resolvers, `data:` href refused, scripts never run. Non-graphics/`mod_graphics` off/snapshot/demo: honest alt + stepper, never blank. Fixes large-pane button stretch (weight-0 intrinsic button width in h_flex, opt-in) and mod JS-error paths (null-graph guards, flowchart failure panel). Docs EN/繁中 parity. UNVERIFIED: kitty terminal itself, Android, Windows/macOS, light theme.
- Space instances (refs #459): a space is an instance, not a path grouping — `prefix+n` instantly creates a new space at the current pane's recorded path (hc record cwd; live `cd` untracked and never moves a pane), spawns its first pane there, switches to it in a new tab, focus in pane, sidebar row inline-renames with the folder name pre-selected (typing replaces, Enter/Esc keeps; no picker). Same workdir can hold many spaces, duplicate names allowed with no `·2` suffix; identity + name persist in hc terminal labels (`rtui.space.id`/`rtui.space.name`, verified hc 0.1.23 spawn/list/update) and survive restart. `prefix+c`/splits/new tab inherit the space (legacy spaces adopted into an instance with same membership on rename or pane-add; unlabelled terminals otherwise keep derived grouping). `prefix+,` / double-click sidebar name / `≡` menu renames later; `Alt+Shift+Up/Down` cycles same-name instances as distinct spaces (fold/color/active distinct). Default `prefix+n/p` tab-cycle removed: tab cycle is `Alt+Left/Right` only, `prefix+p` released, `tab.next`/`tab.prev` stay bindable; new `space_new`/`space_rename` actions remap/disable in keys.json. Docs EN/繁中 parity. UNVERIFIED: cross-machine space creation, Android, other platforms.
- Hide/show the left spaces/machines sidebar: `Ctrl+B b`
  (`prefix+b`, built-in so it works with the default mod,
  not only legacy-hotkeys) toggles it at runtime, the
  terminal pane takes the full width, and focus/Tab/Esc
  never land on the hidden sidebar. Start hidden with
  `"show_sidebar": false` in settings.json (rtui
  extension) or `--no-sidebar`; `--show-sidebar` wins
  over settings. The runtime toggle is session-only.
- Spaces + machines in the left sidebar, like herdr-app
  (#110): spaces on top (status symbol + terminal count,
  click or `s` / `space.next` switches space) with each
  space's terminals nested under it — no separate
  terminals section — and machines below (section shown
  even when hc reports none).
  hc has no spaces RPC, so spaces group terminals by record
  space, else cwd folder, else `main`; `--check` lists
  spaces, and mod `spaces()` now returns the real grouping.
- The how-this-was-built story got its best chapter: my wife
  asking "Who are you chatting with?" — Gemini (ideas), Muse
  (building), 麻糬, another Muse on my wife's phone (麻糬檢查
  review issues), and a good friend's pairmux (inspiration),
  with a human still deciding what is ready. README,
  README.zh-TW and both project pages.
- Credit to [Gemini](https://gemini.google.com/) (Google) in the
  how-this-was-built story (README, README.zh-TW, project pages,
  user guide, `docs/self-review.md`): the idea was shaped in
  conversation with Gemini / Google AI Mode, and Gemini later
  suggested the Critic → Evidence → Fix loop behind the
  self-review / `verify-real.sh` gate. Thank you, Gemini.
- Credit to [pairmux](https://github.com/treeleaves30760/pairmux)
  (persistent terminals for AI agents, human takeover/hand-back;
  by a colleague and good friend) in README, README.zh-TW, the
  project pages and the user guide, plus
  `docs/pairmux-learning.md`: adoptable ideas (takeover/hand-back
  state, awaiting-input recognition, skill install/eval, doctor
  probe) studied from its public docs. Ideas only, no code
  copied; pairmux is MIT, herdr-rtui stays Apache-2.0.
- `scripts/verify-real.sh` anti-fake gate + critic pass in
  AGENTS.md: stub markers in production code, both test
  suites (QuickJS and no-QuickJS), missing-`HC_SOCKET`
  `--check` must fail nonzero (below), labelled demo
  snapshot, and self-review — any FAIL blocks the PR.
  Claims need evidence; anything not run is `UNVERIFIED:`.

### Fixed
- Example mods now look like their descriptions (reviewed one
  by one, snapshot vs description): explicit `--mod` starts
  with the mod pane expanded (65%) instead of a one-line
  strip (saved `main_split` still wins); vertical flex uses
  intrinsic content heights (weighted/bordered panes grow,
  authored gap drops when content overflows, chunks clamp
  to their area) instead of equal blank bands that squeezed
  the clock time, agent/help tables and theme tokens out —
  and overflow could panic the host. Changelog version
  buttons window around the selection instead of truncating,
  example-help tables sit side by side, example-agents shows
  space (not a duplicated tab name), gallery previews
  regenerated expanded, and self-review checks every mod's
  description markers.
- Remaining open-issue sweep (except #86, left for later):
  #75 mod install (`--install-mod`, `--list-mods`, `mod.js`
  discovery), #90 no-shell demo is labelled `demo$` with
  install-hc remedy in pane/check, #87 Windows openUrl is
  shell-free (rundll32) with allowlist URL validation,
  #49 report button visible at all splits and `Ctrl+B i`
  works with default mod, #88 user-guide mismatches,
  #77 convert skill/image references, #71 selectable/filterable
  machines + new terminal on machine (`hc run --on`),
  invite/exec bindings honestly reject unverified params,
  #74 terminal.read keep-last-good, blank-tail trim,
  off-thread polling with backoff, agent status badges.
- convert-mod can no longer destroy or corrupt (#85): `-o` /
  `--report` refuse same-file input/output/report (incl.
  symlinks/hard links), writes are atomic temp+rename,
  missing/flag-like values are errors (no file named
  `--json`); a masked-source lexer carries block-comment /
  regex / template-literal state across lines (template
  `${}` code still converted), unsupported calls are removed
  by exact span (unrelated code on the line survives, removed
  code preserved in the TODO comment), local `exec`/`run`
  functions are never deleted, aliased/namespace and
  side-effect/multi-line/dynamic/re-export imports convert,
  and newline filenames cannot inject into the header.
- Terminal restore, bad colors, paste (#84): raw mode /
  alternate screen / mouse capture / bracketed paste are
  restored by an RAII guard + main-thread panic hook on
  every exit path (normal, partial-setup error, panic);
  config/theme colors must be `#rrggbb` — invalid values
  (`"#12345é"`, `"red"`) are `--check` errors and ignored
  instead of panicking `--snapshot`; bracketed paste is
  enabled and inserts text into the focused pane's line
  (newlines/tabs become spaces, never submit/refocus;
  paste elsewhere is ignored with a status note).
- Keybindings no longer fall through to built-in handling
  (#83): a dispatched `keys.json`/mod binding consumes the
  key — `alt-down -> agent.next` moves one terminal (not
  two), `q -> app.help` does not quit, `prefix+]` does not
  resize/persist the sidebar, `ctrl-c` and selection keys
  (Esc/`y`) can be remapped, an explicit binding for the
  prefix chord wins over prefix mode, and unsupported
  commands are consumed + reported instead of falling
  through. Shifted glyphs normalize (`}` = `shift-]`,
  `Q` = `shift-q`). Regression coverage:
  `scripts/test-keybindings-pty.py` (12 PTY cases).
- `--check` with an explicitly named hc socket (`--socket`,
  config `socket`, or `$HC_SOCKET`) that does not answer now
  exits nonzero (`check: failed … demo data is not a pass`)
  instead of passing on labelled demo data. No explicit
  socket: demo fallback unchanged, exit 0, labelled demo.
- Real tabs (#97), like herdr-app: default `1 main` tab in
  the tab bar, click a tab to switch, `prefix+c` new tab
  (spawns a shell terminal), `prefix+n`/`p` cycle,
  `prefix+1`..`9` select, `prefix+x` closes the split pane
  else the tab (terminal keeps running). Each tab keeps its
  own selected terminal, input, split and focus. The fake
  `terminals`/`mods`/`layouts` label tabs are gone;
  self-review now fails if the bar is labels again.

### Changed
- Dev builds are Linux musl only (#94): push/PR CI tests the
  musl target, every push to `main` (merged PR) auto-builds
  a musl-only dev build stamped `<next-patch>-pr<PR>-<MMDDHHMM>`
  (e.g. `0.2.8-pr111-12122229`), and the full multi-platform
  matrix/release plus npm publish run only manually when a
  human says ready. npm no longer auto-publishes on release.
- Dev build download (#94): the dev build now publishes to a
  rolling `dev` prerelease (fixed tag + asset name, replaced
  each merge) instead of only a workflow artifact, because
  Actions artifacts need a signed-in GitHub session and 404
  for `wget`. Public URL, no login:
  `wget https://github.com/shawn111/herdr-rtui/releases/download/dev/herdr-rtui-dev-x86_64-unknown-linux-musl.tar.gz`
  Prerelease only — never "Latest", npm untouched.

### Fixed
- Dev musl artifact build no longer fails its own test step:
  the version stamp (`HERDR_RTUI_BUILD_VERSION`) is scoped to
  the release build step only, and the changelog test checks
  the base version, not the stamped dev version.
- No-QuickJS build no longer exits when the default mod on
  disk uses import syntax (e.g. `--check --demo` from a repo
  checkout, which broke dev CI smoke): it falls back to the
  embedded JSON-tree example mod. An explicit `--mod` still
  errors clearly. Dev CI now smokes the QuickJS binary
  before the no-QuickJS build overwrites it, then smokes
  the no-QuickJS binary's embedded fallback too.
- Terminal input row is a normal shell PS1 (#96): `$ `,
  `# ` for root, or the terminal's own last prompt
  (`user@host:~$`, `~ #` from real hc) reused as the input
  row instead of duplicated above it. The
  `> type command, Enter send` placeholder is gone; typing
  goes after the prompt. Self-review gained a
  `frame/ps1-prompt` nonsense check.
- QuickJS mod runtime resource caps (#82): 64 MiB heap and
  1 MiB stack limits, mod source/import size budgets, UI tree
  node/depth/string caps validated iteratively at entry,
  iterative tree count/drop and render depth guard, one
  absolute deadline per host entry (native file/git calls
  refuse to start after it), and session poisoning on
  interrupt/OOM/stack-overflow. Hostile-mod tests cover
  memory bombs, recursion, deep/wide trees and oversize
  source/imports.
- Self-review nonsense: sidebar terminal/machine rows now
  truncate with an ellipsis instead of jamming mid-word
  against the border; the demo terminal shows a simulated
  session plus real-function help instead of a mostly blank
  pane; `--check` next-steps numbering is sequential
  (was 1,1,2,3,4 with --demo); README history updated to
  v0.2.7. `scripts/self-review.py`: 18 pass, 0 warn.
- Mod `gitStatus()` / `gitDiff()` can no longer execute
  commands from a malicious repo's config/attributes (#80):
  fsmonitor, hooks, pager, ssh/askpass, credential helper and
  external diff are overridden off, diff runs with
  `--no-ext-diff --no-textconv`, submodules are never entered,
  inherited `GIT_*` env is scrubbed, and system/global git
  config is ignored. Regression test with a hostile fixture
  repo (fsmonitor/textconv/filter/hook marker) included.

- hc socket trust (#81): candidate sockets must be real
  sockets owned by your uid with no access for others, in a
  private (non-group/other-writable) directory, and the
  peer uid is verified (SO_PEERCRED / getpeereid) — a
  pre-planted fake hc on a shared tmpdir is refused.
  Session names are allowlisted
  (`[A-Za-z0-9][A-Za-z0-9._-]*`), so `--session` /
  `$HC_SESSION` cannot traverse paths. All RPC replies are
  size-capped (4 MiB line), deadline-bound, write-timed-out,
  and id-checked; terminal/machine/output arrays are capped
  and multibyte truncation can no longer panic.

## 0.2.7 — 2026-12-12

### Added
- Causal-graph flowchart pixels (refs #567): graph panel (button + Enter cycle detail/graph/evidence/unknowns/mermaid) draws the flowchart as SVG pixels in Rio/kitty — layered TD layout, rect/diamond, grey arrows, status colours ok/bad/unknown/info, yes/no edge labels, readable stroke-font label paths (host resvg has no fonts; zero binary-size font cost, non-ASCII labels degrade to `?` in pixels, full text stays in stepper/Mermaid). New rtui-extension inline `image({svg, alt, w, h})` (upstream `image()` is asset-path only; compat cost in mod-compat EN/繁中): 64 KiB cap, panel cap 96x32 cells (file image/svg keep 32x6), allocated-rect two-frame upload + one pending redraw frame, letterboxed, content-hash cache (static panel never re-rasterizes/re-uploads, idle CPU unchanged), external references dropped by refuse-resolvers, `data:` href refused, scripts never run. Non-graphics/`mod_graphics` off/snapshot/demo: honest alt + stepper, never blank. Fixes large-pane button stretch (weight-0 intrinsic button width in h_flex, opt-in) and mod JS-error paths (null-graph guards, flowchart failure panel). Docs EN/繁中 parity. UNVERIFIED: kitty terminal itself, Android, Windows/macOS, light theme.
- Space instances (refs #459): a space is an instance, not a path grouping — `prefix+n` instantly creates a new space at the current pane's recorded path (hc record cwd; live `cd` untracked and never moves a pane), spawns its first pane there, switches to it in a new tab, focus in pane, sidebar row inline-renames with the folder name pre-selected (typing replaces, Enter/Esc keeps; no picker). Same workdir can hold many spaces, duplicate names allowed with no `·2` suffix; identity + name persist in hc terminal labels (`rtui.space.id`/`rtui.space.name`, verified hc 0.1.23 spawn/list/update) and survive restart. `prefix+c`/splits/new tab inherit the space (legacy spaces adopted into an instance with same membership on rename or pane-add; unlabelled terminals otherwise keep derived grouping). `prefix+,` / double-click sidebar name / `≡` menu renames later; `Alt+Shift+Up/Down` cycles same-name instances as distinct spaces (fold/color/active distinct). Default `prefix+n/p` tab-cycle removed: tab cycle is `Alt+Left/Right` only, `prefix+p` released, `tab.next`/`tab.prev` stay bindable; new `space_new`/`space_rename` actions remap/disable in keys.json. Docs EN/繁中 parity. UNVERIFIED: cross-machine space creation, Android, other platforms.
- New panes hotkeys (#78): `prefix+c` new terminal,
  `prefix+v` split vertical (beside), `prefix+-` split
  horizontal (below). Live mode spawns a shell via
  `hc run --bg --name shellN`, refreshes, selects and focuses
  the new terminal; splits keep the previous terminal visible
  in its own sub-pane (click either to select; two panes max).
  Demo mode adds a clearly-labelled demo pane. Built in (works
  with the default mod; keys.json/mod bindings win,
  `hotkeys: false` disables) and registered in legacy-hotkeys.
- Converter (#77): tested 160 mods (converted outputs snapshot
  144/160), fixed promise-chain orphaning after unsupported
  `exec(...)`, agent conversion recipe in
  `docs/convert-recipe.md` + `skills/convert-mod/SKILL.md`.
- Real-run issue review: `docs/issue-test-steps.md` (per-issue
  test steps, snapshot evidence, PASS/PARTIAL/FAIL).

## 0.2.6 — 2026-12-12

### Fixed
- One-line mod strip no longer blank (#13): at the default
  one-line height the strip shows the mod name, its first
  meaningful line, and an expand hint (`}` / drag separator)
  instead of rendering the full mod tree into one row.
  Gallery previews are regenerated from the strip.
- npm docs (#37/#47): user guide leads with live
  `npx herdr-rtui --demo`; zh README/page synced with EN.

## 0.2.5 — 2026-12-12

### Fixed
- Mod panel is one line by default (#70): the mod pane is a
  one-line strip at the top right (3 rows incl. borders) and
  the terminal pane gets the rest. Drag its separator down or
  press `}` to expand it, `{` shrinks back to one line.
  `main_split: 0` in settings = one-line strip (new default);
  a saved old-default `main_split` (35/65, auto-persisted by
  earlier versions) migrates to the strip once — any other
  saved value still wins.

## 0.2.4 — 2026-12-12

### Fixed
- Input in the wrong pane (#68): the default example mod no longer renders a duplicate `pty_pane` inside the mod pane — there is one terminal pane (below the mod, titled `terminal: … — click to type here`). Clicking a terminal in the sidebar selects it and focuses that pane so typing works immediately; clicking any mod `pty_pane` also focuses the host terminal pane. Default layout: sidebar 22 cells, mod pane 35% / terminal pane 65% (largest area).

## 0.2.3 — 2026-12-12

### Fixed
- Input in pane, visibly (#58 follow-up): input row sits directly
  under the last terminal output line (no blank gap), empty input
  shows `> type command, Enter send`, focused row is accent-tinted.
- Default mod path from npm installs (#62): the example mod now
  resolves from the cwd, `mods/` next to the binary (npm
  `vendor/<target>/mods/` and release-archive layout),
  `<exe_dir>/../mods/`, then the config homes — running from any
  directory no longer errors on a missing `mods/example/mod.js`.
  If no mod file exists anywhere, an embedded copy of the
  example mod is used. Named mods (`--mod report-issue`, config
  `"mod": "report-issue"`) resolve through the same search.

## 0.2.2 — 2026-12-12

### Fixed
- npm wrapper lazy-downloads binary on first run when install-scripts are blocked (#55).
- Closed-issue review doc (#54): 24 fixed, 14 partial.
- Input inside the pane (#58): prompt + text + cursor are the last row inside the terminal/output pane (demo and live), not the bottom status bar (hints only). Editing: Left/Right/Home/End/Delete, Ctrl+A/E/U/K/W.
- Mouse click focus (#59): focus switches on press, one-cell press/release drift still counts as a click, shared border column/row focus the main/output side.
- Mouse selection (#60): highlight/copy clamp to the starting pane's interior; dragging across a border no longer selects the next pane.
- Pane resize (#57): drag preserves grab offset (no jump), stored sizes normalize to the current frame so resize works both directions, sidebar capped at half the frame, default split 65% so both separators exist; `{` opens split at 65%.

## 0.2.1 — 2026-12-12

### Fixed

- Demo fallback is no longer a bare unexplained "demo": when no
  `hc` socket answers, the tab bar shows `○ demo — hc not found`,
  the sidebar `DEMO: no hc`, and the status bar the remedy
  (start `hc` / set `HC_SOCKET`). `--check` lists every socket
  candidate tried (`not found` vs `exists but failed`) plus
  step-by-step next commands. A stale socket at an early path no
  longer hides a live core at a later path.
- Pane switching: `Tab`/`Shift-Tab` cycles sidebar → mod →
  terminal (PTY) pane, `Enter` jumps to the terminal, `Esc`
  goes back, and mouse click focuses the clicked pane (sidebar
  click selects that terminal; split output pane click focuses
  the terminal). Works in demo too — typing echoes, labelled
  not sent. Key-release events are ignored so Enter/Tab cannot
  fire twice on terminals that report them.

### Added
- Causal-graph flowchart pixels (refs #567): graph panel (button + Enter cycle detail/graph/evidence/unknowns/mermaid) draws the flowchart as SVG pixels in Rio/kitty — layered TD layout, rect/diamond, grey arrows, status colours ok/bad/unknown/info, yes/no edge labels, readable stroke-font label paths (host resvg has no fonts; zero binary-size font cost, non-ASCII labels degrade to `?` in pixels, full text stays in stepper/Mermaid). New rtui-extension inline `image({svg, alt, w, h})` (upstream `image()` is asset-path only; compat cost in mod-compat EN/繁中): 64 KiB cap, panel cap 96x32 cells (file image/svg keep 32x6), allocated-rect two-frame upload + one pending redraw frame, letterboxed, content-hash cache (static panel never re-rasterizes/re-uploads, idle CPU unchanged), external references dropped by refuse-resolvers, `data:` href refused, scripts never run. Non-graphics/`mod_graphics` off/snapshot/demo: honest alt + stepper, never blank. Fixes large-pane button stretch (weight-0 intrinsic button width in h_flex, opt-in) and mod JS-error paths (null-graph guards, flowchart failure panel). Docs EN/繁中 parity. UNVERIFIED: kitty terminal itself, Android, Windows/macOS, light theme.
- Space instances (refs #459): a space is an instance, not a path grouping — `prefix+n` instantly creates a new space at the current pane's recorded path (hc record cwd; live `cd` untracked and never moves a pane), spawns its first pane there, switches to it in a new tab, focus in pane, sidebar row inline-renames with the folder name pre-selected (typing replaces, Enter/Esc keeps; no picker). Same workdir can hold many spaces, duplicate names allowed with no `·2` suffix; identity + name persist in hc terminal labels (`rtui.space.id`/`rtui.space.name`, verified hc 0.1.23 spawn/list/update) and survive restart. `prefix+c`/splits/new tab inherit the space (legacy spaces adopted into an instance with same membership on rename or pane-add; unlabelled terminals otherwise keep derived grouping). `prefix+,` / double-click sidebar name / `≡` menu renames later; `Alt+Shift+Up/Down` cycles same-name instances as distinct spaces (fold/color/active distinct). Default `prefix+n/p` tab-cycle removed: tab cycle is `Alt+Left/Right` only, `prefix+p` released, `tab.next`/`tab.prev` stay bindable; new `space_new`/`space_rename` actions remap/disable in keys.json. Docs EN/繁中 parity. UNVERIFIED: cross-machine space creation, Android, other platforms.

- Report-issue layout + button (issue #49): the report mod now
  has a **[ Report issue ]** button (copies the prefilled issue
  URL, opens it in the browser) and **[ Copy diagnostics ]**,
  plus `layouts/report-issue.json` / `mods/layout-report-issue`
  preset and `prefix+i` hotkey. New host bindings
  `herdr.reportIssue()` / `herdr.copyText()` (OSC 52) /
  `herdr.openUrl()` (https only, host-validated; mods queue
  effects, `--snapshot` never copies/opens). Gallery: 25 mods.

- Auto-launch hc (issue #33): on TUI startup, if no hc socket
  answers, rtui runs `hc run --bg --name shell $SHELL` once
  (`sh` fallback), retries the socket ~5 s, and connects to the
  real terminal instead of showing demo. Config
  `auto_launch_hc` (default `true`, rtui extension) +
  `--auto-launch` / `--no-auto-launch`; hc binary from
  `hc_path` / `--hc-path`, else `$HC_BIN`, else `hc` on PATH.
  `--demo` / `--check` / `--snapshot` never launch (`--check`
  reports auto-launch + binary found/not-found); refresh and
  reconnect never re-launch. Missing/failing hc falls back to
  labelled demo with the reason in the status bar.

- Report-issue function (issue #38): `herdr-rtui
  --report-issue` prints markdown diagnostics (version, OS/arch,
  hc connected or demo reason, socket candidates tried, config
  summary, mod, terminal/machine counts; home paths shortened
  to `~`, no terminal contents/env/secrets) plus a prefilled
  GitHub issue URL, exit 0, pipe-safe, never launches hc.
  In-app guide mod `mods/report-issue/` (24th mod, gallery card
  + snapshot preview) shows version/status and the steps.

- npm package for easy install: `npm install -g herdr-rtui` or
  `npx herdr-rtui --demo`. The package in `npm/` downloads the
  matching GitHub Release archive at postinstall (Linux x86_64
  glibc, macOS arm64/x86_64, Windows x86_64; musl via
  `HERDR_RTUI_TARGET`), verifies SHA-256 against `SHA256SUMS.txt`,
  and exposes `herdr-rtui` + `convert-mod` commands. No runtime
  dependencies. Publishing runs from the `npm-publish` workflow on
  release and needs an `NPM_TOKEN` secret; Termux stays
  archive/native-build only.

- Mouse drag resize: grab the sidebar/main separator (one
  cell of tolerance) and drag — sidebar width follows live,
  clamped to 16 cells – 60% of frame width; release persists
  `sidebar_width` to settings.json (rtui home, or the
  `--config` file; other keys preserved; `--no-config` is
  session-only and the status bar says so). New split main
  area: `main_split` setting (100 = no split, default;
  20–80 = percent of main height for the mod pane over a
  terminal-output pane sharing its border line), its
  horizontal separator drags the same way. Keyboard fallback
  `[` / `]` (sidebar) and `{` / `}` (split; `{` opens at
  80%, `}` past 80% closes). A separator drag never triggers
  buttons or text-select/copy; default snapshot unchanged.

### Changed

- Zellij-style layout, closer to the original: adjacent panes
  now share one border line with proper tee/cross junctions
  (`├┤┬┴┼`; heavy/double variants follow `border_style`,
  rounded corners stay rounded) instead of separate boxes —
  sidebar, mod panel, and bordered mod panes flush to the
  frame form one connected frame with no double borders and
  no wasted margin (`gap > 0` in a mod keeps its authored
  spacing; host `padding > 0` is deliberate air). New top tab
  bar (rounded active tab) and bottom status/help bar (mode
  pill `NORMAL`/`PANE`, key hints, terminal count, then
  source/events/reloads detail). Both bars are configurable:
  `show_tab_bar` / `show_status_bar` in settings.json
  (default true), `--no-tab-bar` / `--no-status-bar` on the
  CLI, reported in `--check`.

## 0.2.0 — 2026-12-12

### Added
- Causal-graph flowchart pixels (refs #567): graph panel (button + Enter cycle detail/graph/evidence/unknowns/mermaid) draws the flowchart as SVG pixels in Rio/kitty — layered TD layout, rect/diamond, grey arrows, status colours ok/bad/unknown/info, yes/no edge labels, readable stroke-font label paths (host resvg has no fonts; zero binary-size font cost, non-ASCII labels degrade to `?` in pixels, full text stays in stepper/Mermaid). New rtui-extension inline `image({svg, alt, w, h})` (upstream `image()` is asset-path only; compat cost in mod-compat EN/繁中): 64 KiB cap, panel cap 96x32 cells (file image/svg keep 32x6), allocated-rect two-frame upload + one pending redraw frame, letterboxed, content-hash cache (static panel never re-rasterizes/re-uploads, idle CPU unchanged), external references dropped by refuse-resolvers, `data:` href refused, scripts never run. Non-graphics/`mod_graphics` off/snapshot/demo: honest alt + stepper, never blank. Fixes large-pane button stretch (weight-0 intrinsic button width in h_flex, opt-in) and mod JS-error paths (null-graph guards, flowchart failure panel). Docs EN/繁中 parity. UNVERIFIED: kitty terminal itself, Android, Windows/macOS, light theme.
- Space instances (refs #459): a space is an instance, not a path grouping — `prefix+n` instantly creates a new space at the current pane's recorded path (hc record cwd; live `cd` untracked and never moves a pane), spawns its first pane there, switches to it in a new tab, focus in pane, sidebar row inline-renames with the folder name pre-selected (typing replaces, Enter/Esc keeps; no picker). Same workdir can hold many spaces, duplicate names allowed with no `·2` suffix; identity + name persist in hc terminal labels (`rtui.space.id`/`rtui.space.name`, verified hc 0.1.23 spawn/list/update) and survive restart. `prefix+c`/splits/new tab inherit the space (legacy spaces adopted into an instance with same membership on rename or pane-add; unlabelled terminals otherwise keep derived grouping). `prefix+,` / double-click sidebar name / `≡` menu renames later; `Alt+Shift+Up/Down` cycles same-name instances as distinct spaces (fold/color/active distinct). Default `prefix+n/p` tab-cycle removed: tab cycle is `Alt+Left/Right` only, `prefix+p` released, `tab.next`/`tab.prev` stay bindable; new `space_new`/`space_rename` actions remap/disable in keys.json. Docs EN/繁中 parity. UNVERIFIED: cross-machine space creation, Android, other platforms.

- Termux (Android arm64) support: `aarch64-linux-android`
  release archive cross-built with the NDK (bionic, API 24+;
  the prebuilt archive is the no-QuickJS JSON-mod build,
  since rquickjs-sys has no pre-generated Android bindings),
  an Android CI check job, and
  `scripts/install-termux.sh` for a native in-Termux build
  (`pkg install rust clang`). Config/socket paths understand
  Termux `$PREFIX`/`$TMPDIR`/`$HOME` layout.
- Zellij-style pane borders: rounded corners by default, title
  embedded in the top border, focused pane accent+bold and
  unfocused dim. User-configurable via `border_style` in
  settings.json or `--border-style`
  (rounded|plain|heavy|double|none; invalid values reported,
  fall back to rounded); colors via theme `colors.border` /
  `colors.border_focus`. Tight Zellij-density layout: single
  separators (no double borders), panes flush to the edges,
  and user-configurable `padding` (0|1|2, default 0) in
  settings.json or `--padding`. Thanks to
  [Zellij](https://zellij.dev/) for the inspiration.

- Windows and macOS builds in the release matrix: macOS
  aarch64 + x86_64 tarballs and a Windows x86_64 zip with
  `.exe` binaries, alongside the Linux glibc/musl tarballs;
  CI builds and smoke-tests on all three operating systems.
  Windows live-`hc` transport is not verified yet (demo mode
  there); macOS uses the same Unix socket as Linux.
- User guide (`docs/user-guide.md`) and an agent skill
  (`skills/herdr-rtui/SKILL.md`, printed by
  `herdr-rtui --skill`), plus grouped `--help` with examples.
- Mouse select and copy: left-drag highlights frame text and
  copies on release via OSC 52 (`Ctrl+C` / `y` re-copy,
  `Esc` clears; Shift+drag remains the terminal fallback).
  Same-cell click still dispatches mod buttons.
- Project gallery page: every mod previewed from a real
  `--snapshot --demo` frame, with run commands and source
  links; CI snapshots every mod on each push.
- Seven more example mods (clock, agents, monitor, help,
  theme, layout, counter), indexed in `mods/README.md`.
- Six layout presets — Herdr, Terminals, Code, Board,
  Pasture, and 1998 — each a layout mod plus a
  `layouts/<name>.json` preset, snapshotted in the gallery.
- Flowchart example mod: agent-workflow diagram in cells
  (Prompt → Working → Blocked? → Done → Review → Ship)
  with live stage counts, click-node detail, and a second
  release-pipeline chart; reusable node/edge helper.
- In-app changelog viewer: `herdr-rtui --changelog`,
  `herdr.changelog()` / `import { changelog } from "herdr"`,
  and a `mods/changelog` viewer mod. Mods can also register
  named actions (`herdr.action(name, fn)`) that buttons and
  mod hotkeys dispatch to.

- File browser + git diff for the selected terminal's
  working directory: read-only, path-guarded host bindings
  `workdir()` / `files()` / `readFile()` / `gitStatus()` /
  `gitDiff()` (labelled process-cwd fallback when the
  terminal record has no cwd; demo fixture in `--demo`), a
  `mods/files-diff` viewer (click select, preview/diff
  toggle), and compat `readTextFile()` through the same
  guard. Gallery now previews 23 mods.

### Changed

- Compat + converter, measured against real mods: all 24
  mods shipped in herdr-app's `defaults/mods/` load,
  snapshot, and their converted outputs load (was 8/24);
  39/39 additional gallery/alternate mods tested from source
  load the same way (was 14/39). See
  `docs/compat-test-report.md`. Unsupported APIs degrade
  instead of crashing, and promise-returning host APIs now
  reject instead of throwing synchronously.

## 0.1.0 — 2026-12-11

> Verified against a real, running herdr-core (`hc` 0.1.23 from
> upstream, sha256-checked) on 2026-12-11: `--check` connected,
> `terminal.read` output in the pane, `terminal.send` executed from
> the focused pane, and live `events.subscribe` updates — issue #3.

First release of herdr-rtui: a Ratatui terminal client for
herdr-core (`hc`) that draws character cells only — no GPU, no
X11/Wayland — for headless / no-GPU machines and SSH sessions.
Live state stays in headless herdr-core; this is a thin, fast
view on it, with JavaScript mods.

### Added
- Causal-graph flowchart pixels (refs #567): graph panel (button + Enter cycle detail/graph/evidence/unknowns/mermaid) draws the flowchart as SVG pixels in Rio/kitty — layered TD layout, rect/diamond, grey arrows, status colours ok/bad/unknown/info, yes/no edge labels, readable stroke-font label paths (host resvg has no fonts; zero binary-size font cost, non-ASCII labels degrade to `?` in pixels, full text stays in stepper/Mermaid). New rtui-extension inline `image({svg, alt, w, h})` (upstream `image()` is asset-path only; compat cost in mod-compat EN/繁中): 64 KiB cap, panel cap 96x32 cells (file image/svg keep 32x6), allocated-rect two-frame upload + one pending redraw frame, letterboxed, content-hash cache (static panel never re-rasterizes/re-uploads, idle CPU unchanged), external references dropped by refuse-resolvers, `data:` href refused, scripts never run. Non-graphics/`mod_graphics` off/snapshot/demo: honest alt + stepper, never blank. Fixes large-pane button stretch (weight-0 intrinsic button width in h_flex, opt-in) and mod JS-error paths (null-graph guards, flowchart failure panel). Docs EN/繁中 parity. UNVERIFIED: kitty terminal itself, Android, Windows/macOS, light theme.
- Space instances (refs #459): a space is an instance, not a path grouping — `prefix+n` instantly creates a new space at the current pane's recorded path (hc record cwd; live `cd` untracked and never moves a pane), spawns its first pane there, switches to it in a new tab, focus in pane, sidebar row inline-renames with the folder name pre-selected (typing replaces, Enter/Esc keeps; no picker). Same workdir can hold many spaces, duplicate names allowed with no `·2` suffix; identity + name persist in hc terminal labels (`rtui.space.id`/`rtui.space.name`, verified hc 0.1.23 spawn/list/update) and survive restart. `prefix+c`/splits/new tab inherit the space (legacy spaces adopted into an instance with same membership on rename or pane-add; unlabelled terminals otherwise keep derived grouping). `prefix+,` / double-click sidebar name / `≡` menu renames later; `Alt+Shift+Up/Down` cycles same-name instances as distinct spaces (fold/color/active distinct). Default `prefix+n/p` tab-cycle removed: tab cycle is `Alt+Left/Right` only, `prefix+p` released, `tab.next`/`tab.prev` stay bindable; new `space_new`/`space_rename` actions remap/disable in keys.json. Docs EN/繁中 parity. UNVERIFIED: cross-machine space creation, Android, other platforms.

- TUI with terminal sidebar, machine list, status bar; clearly
  labelled demo data when no `hc` socket answers.
- `ratatui-shell` JS mod runtime (QuickJS): declarative builders
  (`v_flex`, `h_flex`, `div`, `text`, `paragraph`, `button`,
  `list`, `table`, `pty_pane`), ES module imports
  (`"herdr"`, `"ratatui-shell"`, `"gpui-kit"` / `"gpui-base"`
  aliases, relative files), hot reload keeping the last good
  tree on error, JSON-tree mods in the `--no-default-features`
  build (no C compiler needed).
- `herdr` mod bindings: `terminals()`, `machines()`, `source()`,
  `live()`, `selected()`, `focused()`.
- Button click dispatch (mouse capture, hitboxes) plus keyboard
  navigation: select, focus pane, refresh, quit.
- PTY pane: selected terminal output via `terminal.read`
  polling, whole-line submit via `terminal.send`, demo echo
  when offline.
- Async mods: render-function exports, host-driven
  `setTimeout` / `setInterval` / `sleep()`, top-level await,
  bounded timers and interrupt limits so a runaway mod cannot
  hang the UI.
- Live updates via a real `events.subscribe` connection:
  heartbeat liveness, reconnect with backoff, burst coalescing,
  selection preserved by terminal address.
- gpui-shell compatibility layer: herdr-app fluent builder
  chains, `View` subclass with `cx.notify()`, fluent
  `.on_click(fn)`, pixel-to-cell style mapping, hex colors on
  cells, unknown/GPU-only methods degrade as no-ops,
  `agents()` / `spaces()` derived from the terminal snapshot.
- `convert-mod` tool: converts a herdr-app mod to a
  ratatui-shell mod and reports **Supported / Converted /
  Approximated / Not supported** findings with line numbers and
  suggested replacements. Nothing is silently dropped;
  unsupported code is marked `TODO(convert-mod)`.
  Exit codes: 0 = nothing unsupported, 2 = unsupported
  findings, 1 = usage/IO error.
- Example mods: basic, imports, async clock, compat (fluent),
  convert fixture, JSON-tree.
- `--check` (probe `hc`, load mod, print tree, exit) and
  `--snapshot` (render one 100x30 frame as plain text) for CI.
- CI: unit tests, text snapshot + asciinema recording artifact,
  GitHub Pages project page, release workflow building glibc
  and musl-static x86_64 tarballs with checksums (workflow
  only — no release cut yet).
- Project logo and preview GIF/PNG in the README.

### Known limits

- **Not yet verified against a real `hc`** (issue #3, the
  release gate). Protocol surface is verified against the
  herdr-core schema/docs and mock Unix sockets only:
  `terminal.list`, `machine.list`, `terminal.read`,
  `terminal.send`, `events.subscribe`.
- No raw keystrokes and no `terminal.attach` streaming: that
  needs the framed protocol plus a VT emulator. The pane polls
  `terminal.read` and submits whole lines; `terminal.send`
  waits for a draft / quiet period, so sends can take seconds.
- Compat is a subset: no overlays/dialogs, no images, no
  hover/focus/scroll handlers, alignment ignored,
  `agents()` / `spaces()` / `panes()` are synthesized from the
  terminal snapshot, `props()` is always `{}`.
- `convert-mod` is a line-based scanner, not a JS parser;
  multi-line unsupported calls are reported but may not be
  removed automatically.
- Async mods have timers/promises only — no async host APIs
  (no fetch, no async `hc` calls from mods).
- Terminal output still arrives via `terminal.read` polling;
  events carry facts, not screen bytes.
