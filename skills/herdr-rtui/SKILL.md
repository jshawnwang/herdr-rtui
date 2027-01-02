---
name: herdr-rtui
description: Run, configure, diagnose, and write mods for herdr-rtui, the Ratatui character-cell client for herdr-core (hc), including rtui-only modal TYPE/COMMAND/HANDOVER input, ?ask/@ and /commands, Alt navigation, stack and repo spaces, hover/clickable chrome, kitty SVG/image/canvas graphics, pane sharing, pinned/dir/project mods, the --headless protocol (snapshot + focus/ask/send/handover commands) for frontends, and the internal web dashboard (daemon brain + browser face, publish-card/report/html, declared approve/choose). Use for --debug/--check/--snapshot/--list-mods verification, config (settings.json/keys.json/themes/mods), JS mods (imports, async, herdr-app compat), convert-mod audits, and demo-vs-live hc troubleshooting.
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

## Our own features (rtui-only index)

rtui surface agents miss; shared/compat is labelled shared in
the table below — do not tell a user rtui lacks these. Detail:
`docs/user-guide.md` (same names). Compat/convert-mod is below.

Input + agents (guide: Using the TUI; Keyboard, mouse, and legacy hotkeys)

- Modal input: TYPE / COMMAND / HANDOVER (`prefix+o`), pill always
  names mode+thing, Smart Esc, click in=TYPE / out=COMMAND (#525).
- COMMAND `?ask` with `@` grouped picker (Files/Agents/Spaces/
  Panes/Machines) to the space master or `@agent`; `/commands`
  agent-action picker; `:` free; help `/help` + `prefix+?` (#526).
- Agent hint `◆` (ascii `@`) in sidebar/stack, colour = which
  agent (own hue per agent, known helper = dimmer master hue
  family, `agent_colors` override; status = word + vivid/dim,
  amber blocked / red error override) (#592);
  wrapper agents detected (`knownAgents` adds names), plain/unknown
  never guessed (#533).
- Blocked jump: needs-you strip + `Ctrl+j` only while blocked.

Layout + spaces (guide: Using the TUI; Configuration)

- Tab = pin + flagged layout (`prefix+Shift+p` multi-pane: name prompt, copy tree+stack+selected to named numbered tab, persists `flagged:true` in `layout_tabs`, unflag keeps panes running; single pane pins; #631). Clicking the active tab or its Alt+number restores its layout when selection is outside the tree (remembered in-tree pane, else first live tree pane; inside-tree no-op; main unchanged; save/load keep layout tabs in-tree, stranded persisted selection repaired on load; #639). Leaving a pin tab by selecting another pane lands on that pane's owning layout/flagged tab (layout shown, pane selected) or main when unowned — never first non-pin, no other tab's saved selection rewritten (#642). Stack persisted per layout/flagged tab (main session-only) (`stack_default` only new tabs/main), restart lands last active tab (`active` row, else main), restore dedupes pins/flagged first-wins, rejects second ordinary main / pin+flagged hybrid / empty-address pin with status+`--check` notice, `pinned_tabs`-only pins merge in, dead single-pane tab = unavailable slot, dead main `main·unavailable` (#645). Many tabs window around active with a `+N` overflow marker; clicking it opens the ≡ menu listing every tab as a switch row (full name, active marked, dead unavailable, menu windows to selection), so tabs past 9 stay reachable; every visible tab hovers its full name with an honest hint (Alt+1..9 only), close `×` only in label-reserved cells (folded/main/capped get none), merged suffix reserves cells, ⚑ works chrome-off/narrow/Shift+click (#646). Persisted `layout_tabs`/`pinned_tabs`,
  unavailable slot remove-only; provably-dead leaves
  auto-pruned from main/ordinary at startup+refresh, status
  `pruned N unavailable`, flagged/pin keep slot grouped under
  owning layout, ≡ menu `?N unavailable · remove all` clears
  every layout incl pin tabs (lone pin stays), stack cycle
  skips slots, offline proves
  nothing, #754); Space = machine + repo (worktrees
  are `↳ branch` groups), exact dir outside git; `cd` moves the
  pane; branch row is a door (hover vivid+tooltip, click or
  `j`/`k`+Enter stacks that worktree view-only, `↳` folds only,
  never a git checkout) and plain idle panes collapse to
  `◆`/`○`/`!` summary counts on the space/branch row (singular
  drops the number, pane row only with news: working/blocked/
  error/unknown, read error/unavailable, renamed, selected;
  count click expands in place, `sidebar_idle_panes: "show"`
  restores every row) (#768); bookmarks (`prefix+B`, `bookmarks`); naming `prefix+n` /
  `prefix+Shift+N` (`space_names`) (#497/#553).
- Close pane (`×` / menu) kills everywhere, lands on the
  previous remaining pane in the same tab, count drops, no
  ghost title there; other layouts keep an unavailable slot,
  pin tabs unchanged; `prefix+x` removes from layout only
  (#629). Unavailable pane (slot/attach-refused): sidebar
  row right-edge `×` when selected/hovered, menu close
  always enabled, `prefix+x` closes that pane only, never
  the tab; slot leaves every layout, live killed
  everywhere (#638).
  (#629). Main anchor unremovable/unrenamable: `prefix+x`
  outside its tree + menu remove-only on main say
  `main tab stays`; rename ordinary tab to `main` refused
  with hint, flagged/pin `main` works (#640). Closing an
  inactive tab keeps active tab/selection/focus; move/drag
  targets exclude pin tabs, pinned pane moved out leaves
  the pin enterable, move-to-new-tab lands on the new tab
  even if a flagged tab shares the pane, last pane out
  leaves no empty tab (main/pin stay) (#643).
- Stack is a layout-tree node (partial/multi-stack, #723); new tabs start root-stacked (`"stack_default": false` starts split; restored tabs keep saved tree, #645),
  `prefix+c` = new stacked pane focused-based, never a new tab; `prefix+Shift+s`/icon = Stack all / Unstack, never spawns; space stack `~` / click space
  name, view-only (#427/#556). No split limit; splitting a
  pane outside the active tree follows it to its own tab
  (owning layout tab, else new tab named for the pane),
  previous tree preserved (#630).
- Divider mouse resize (#300/#723, rtui-only): drag internal divider incl. beside a stack node (1-cell tolerance, hover vivid + status hint), neighbours only, live, clamp 8x4 feedback, no focus/typing/selection steal, weights persist with layout tab; keyboard resize slice 2 pending.
- Floatable pane (`prefix+f`, #667): focused split pane floats as
  a window over the tiled area, siblings fill its slot, one per
  tab, drag title/corner resize, rect persisted `float_pane_rect`,
  unfloat restores exact slot; single pane/stack/zoom refuse.
- Alt layers: Alt+↑/↓ pane, Alt+←/→ tab, Alt+Shift+↑/↓ space,
  Alt+Shift+←/→ machine; nothing-to-switch passes to the program
  (#457). Stable sidebar order, never reorders under you.

Mouse + graphics (guide: Keyboard, mouse, and legacy hotkeys; Mods)

- Clickable chrome (colour marks, no `[]`), X-style hover + halo +
  dwell tooltip, `"icons": "ascii"`, `"motion": false`,
  `"click_bar": "full"|"compact"|"off"` (#301/#486).
- Right-click context menu per target (#780, rtui-only host UI;
  upstream equivalent UNVERIFIED): pane/tab/space/mod rows reuse
  ≡ actions, empty/status = general menu minus quit; open/cancel
  changes no selection/mode/focus/layout, chosen row acts on the
  clicked target; program keeps right-click in TYPE body with
  mouse reporting (pane menu via header/sidebar row, or body in
  COMMAND / TYPE without mouse reporting; Shift+right local
  where delivered, per-terminal UNVERIFIED); locked/HANDOVER/
  guest/open modal wins; no paste-on-right/middle/mod hook v1.
- Kitty pixels: pane graphics, mod `svg()`/`image()`,
  canvas/`paint_path` (`pane_graphics`/`mod_graphics`/
  `paint_graphics`), braille/glyph fallback, no layout jump
  (#456/#465/#513).
- Inline `image({svg, alt, w, h, regions})`: real SVG pixels,
  system-font `<text>` with stroke fallback, click regions select
  (causal-graph/flowchart node click) (#567/#570/#571/#573);
  causal-graph also imports generic flow JSON (decision diamond,
  `end` terminal box, monitor badge, inputs panel, guide;
  empty-nodes manifest imports with honest no-nodes note, no
  graph) (#625/#773); steps preview (#778): detail chips,
  graph glyph strip (click unfolds), doing step producer-marked
  only (`flow.current` / `status: "running"`, `▶` + label,
  distinct from selected, never guessed).
- Cell flowchart (refs #690): `flowchart(nodes, edges)` rtui
  extension — declarative nodes/edges, host paints layered
  status boxes + orthogonal edges in terminal cells (no
  graphics protocol; SSH/Android/plain, click rects, viewport
  follows selection, wide layers pan). Host mouse pan
  (#774): drag pans both axes (from a node too; release
  within 1 cell still clicks), wheel / Shift+wheel scroll,
  double-click empty resets to selection, pan clamps, a
  selection change outside the manual view resyncs (j/k).
  `wheel_up`/`wheel_down` node opts dispatch mod actions
  on wheel over that area (step list scrolls itself).
  causal-graph graph panel is cells by default,
  `cells|pixels` toggle keeps the SVG path; node data
  rides the panel wire (#686). Loop/back edges (#848)
  never count for layer depth (no stranded first node)
  and draw as a labelled side return (`retry ↩`) in
  cells + SVG, return lane under boxes in VS Code;
  forward layout unchanged.
- Host button feedback: every mod button gets hover/pressed/active
  by default; disabled gets none (#571). Bracket-free clickable
  words: `button(label, fn, {plain: true})` / `.plain()` /
  `div().child(label).on_click(fn).plain()` — label only, accent
  at rest, intrinsic `h_flex` width, same dispatch (#742).

Mods (host) (guide: Mod discovery; Mods)

- Pinned mods (up to 4, badge, hidden-running), mod picker
  `prefix+m`, `--list-mods` (#557).
- Dir mods (`dir_mods`) + project mods (`.herdr-mods/`, trust
  prompt, no code runs on discovery) badge + `prefix+d`
  (#576/#582); a project mod's `"primary": true` in
  `mod.json` chooses the badge over first-by-name
  (boolean true only, other types ignored; several
  primaries = first by name among them + `--check`
  names the conflict; refused/denied primary keeps the
  badge, no fall-through) (#598).
- Typed host APIs: `herdr.hc`, `herdr.worktree`, `herdr.exec`,
  `herdr.child` (long-lived argv-only child session, LF-framed
  stdin/stdout, `onLine`/`onStderr`/`onExit`, 4/mod, unload kills
  the process group, demo/snapshot/check never spawn, refs #812),
  `herdr.llmComplete`, `herdr.bundle`, overlay windows, canvas(),
  Input/Textarea, files/git read-only, changelog(), notify().
- Gallery mods (41; `mods/README.md` is the index): `herdr`,
  `example`, `braille-clock`, `paint-clock`, `gameboy`,
  `example-canvas`, `example-paint`, `herdr-cm`, `example-agents`,
  `example-monitor`, `example-help`, `example-theme`,
  `example-layout`, `example-flowchart`, `example-counter`,
  `example-button`, `example-input`, `example-toggle`,
  `example-badge`, `example-panel`, `example-progress`, `example-async`,
  `example-child`,
  `example-badge`, `example-panel`, `example-plan`, `example-progress`, `example-async`,
  `example-imports`, `example-compat`, `example-stdlib`,
  `example-json`, `example-convert`, `legacy-hotkeys`,
  `layout-herdr`, `layout-terminals`, `layout-code`,
  `layout-board`, `layout-pasture`, `layout-1998`, `causal-graph`,
  `files-diff`, `changelog`, `report-issue`, `layout-report-issue`,
  `deskdive` (applet, observe-only, #796).

Sharing + machines (guide: Sharing a pane)

- Share a pane by invite (`hc-share://` LAN TLS fingerprint-pinned,
  `hc-share-local://` same machine), join via `≡` menu; needs the
  fork hc (#472/#483). Cross-machine spawn stays on that machine.

Diagnostics (guide: Diagnostics)

- `--debug` hc discovery trace, DBG overlay `prefix+Shift+d`,
  `--check`/`--snapshot`/`--list-mods`, `--report-issue`.

Headless protocol (guide: Headless protocol)

- `--headless` protocol v1 for frontends (#617/#620/#626/#673):
  0600 Unix socket JSON-lines `hello`/`snapshot` +
  `focus`/`space` (per-frontend), `ask` (master-agent
  resolution, `[ask · <frontend> · <space> · human]`),
  `send` (text/file/selection payloads), `handover`
  (one writer, disconnect releases), `open-terminal`,
  UniView = public universal view name (define once,
  every face TUI/web/HUD/Android/VSCode/roam, honest
  degrade; UiNode internal protocol type stays, ours).
  universal mods: snapshot `mods[]` badge/state/commands
  (badge `"!"` broken/missing, live `setBadge` once a
  backend panel instance runs) + `mod` open (new hc pane,
  rtui `--mod`) + declarative panel B1+B2 (`mod` panel /
  panel-action / panel-input: mod's own render tree as
  text/button/input/image/group/canvas rows, one backend
  instance shared by frontends, `panel.changed`
  broadcast; panel mods fed live `HerdrData` + 250 ms
  background ticker, push only on change (refs #686
  slice 0); async `herdr.hc`/`exec`/`llmComplete`/
  `worktree`/`bundle` run on the TUI bounded
  dispatcher + executors (typed hc allowlist,
  argv-only exec, llm `api_key_env` names only,
  per-mod in-flight cap 4, no-live-hc named reject,
  deliver + `panel.changed` push; refs #686 async);
  project mods in catalog trust-gated
  (source project, trust/dir fields, commands trusted
  only, verb revalidates hash+trust, trust via TUI,
  refs #686);
  images capped data URIs; canvas shapes validated
  on wire (512/8192 caps, over cap honest
  `unsupported` with counts) rendered inline SVG in
  webview — paint-clock/example-canvas/gameboy
  universal (refs #686); pty read-only text snapshot
  rows (capped/escape-stripped); panel.html escape
  hatch backend-served on panel open (refs #770:
  sidecar `herdr.universal.json` > mod.json `universal`
  > legacy `"panel"` string; `panel_html {html,label,
  hash}` + named `panel_html_refusal`, in-mod-dir only,
  256 KiB cap, project-trust gated; extension sandboxed
  iframe, snapshot push without rebuild on ticks,
  refused = declarative fallback + refusal shown, no
  fallback = Partial webview-only label; desktop VS
  Code GUI/Android WebView/herdr-app GUI UNVERIFIED);
  static universal verdict (refs #772: source scan only,
  no mod code runs, labelled static, capped Compatible
  never Full, reasons named; picker/`--list-mods`
  `uni:Compatible`/`uni:Partial`/`uni:—`, install review
  + `--check` verdict/reasons, headless `mods[]`
  `verdict {rtui,webview,universal,scope:"static",
  reasons}`, VS Code tree description/tooltip;
  panel.html no fallback caps webview/universal
  Partial; broken manifest/missing entry = no verdict +
  error named; project mods static-read before trust,
  trust first + gates runs);
  example `mods/example-panel`,
  `vscode/examples/example-panel-html/`)
  commands + `snapshot.invalidated`/`notify`/
  `handover.changed` events; unknown verb errors, never
  demo data; VS Code extension in `vscode/` (`.vsix` ships
  with release/dev assets at matching version, GUI UNVERIFIED).

Upstream vs ours (shared = shared; herdr-app GUI not run by us,
so upstream GUI behaviour is UNVERIFIED unless a source in-repo
says otherwise — `docs/compat-test-report.md`, user guide):

| Feature | upstream (herdr-app / hc) | rtui (ours) |
|---|---|---|
| Config/keys/themes | shared `settings.json`/`keys.json`/themes/layouts/mods format + settings mod (herdr-app GUI UNVERIFIED); font/sounds/zoom/telemetry keys have no cell equivalent (reported, not applied) | same format + rtui-extension keys (gate-checked list below), ASCII icon/motion escape hatches, `/config` Settings\|Keys hub (#636) |
| JS mods | gpui-style mods, `main.js`; gallery `yes*` = code-compatible, GUI UNVERIFIED | `mod.js` (rename to install upstream) + host extensions: pinned/dir/project mods (project `"primary": true` chooses the badge, #598), `herdr.bundle`, `herdr.username()` (#766), canvas/`svg()`/inline image regions, `flowchart()` cell node with host mouse pan (#690/#774), `wheel_up`/`wheel_down` areas (#774), `herdr.child` long-lived child sessions (refs #812: argv-only, LF-framed stdin/stdout for background agents/adapters, 4/mod, unload kills the process group), Pi built-in codemode proof `--codemode-proof` (fresh daemon QuickJS context, fake tools/provider only, refs #821) , Pi durable proof `--durable-proof <dir> <start|resume|open|export-package>` (vendored pi-durable subset in daemon QuickJS over host JSONL storage, fake provider/tools, kill/resume proof, router-first generation `--durable-ask <dir> <role> <prompt>` + `setup pi` check/init/plan/apply/token/verify with secret HANDOVER, generic custom provider/router, live provider UNVERIFIED, refs #846) |
| DeskDive applet | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | ours: pinned dock mod remote-controls a separate pinned DeskDive process over MCP, observe-only slice 1 (status dot colour-wins, discovery config→PATH→beside rtui, semantic-first observe, dashboard card; no actuation) (#796) |
| Desktop HUD (daemon) | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | ours: headless daemon HUD auto-on in glibc desktop builds (plain `--headless` / TUI-spawned daemon tries it; `--desktop` explicit-on, `--no-desktop` opt-out) shows rtui phase (COMMAND/HANDOVER/BLOCKED) on the vendored DeskDive HUD, dev x86_64 glibc (GLIBC ≤2.28) is the default dev download; daemon QuickJS mods get `herdr.desktop.*` observe/annotate/hud free, plan propose-only id+hash, act only after human approve exact id+hash (v1 steps annotate/hud/observe), thin/Android (musl, desktop feature off) named unavailable (#811/#820/#839); HUD Stop/pencil wired (#849): Stop = desktop runtime switch off with real release (HUD thread stops, overlay/display released, `desktop.*` named unavailable), way back via TUI menu / web card with bounded present-ack before claiming on and failure named in menu/toast/web, remembered off, `--no-desktop` wins for the run, thin/Android switch disabled named; pencil Enter asks the focused space master `[ask · hud · space · human]` with visible sending/sent-or-named-error notice (empty Enter cancels to pill), Resume on BLOCKED re-checks hc |
| Input | prefix + hotkeys, `layout.switch` | modal TYPE/COMMAND/HANDOVER, `?ask`/`@`, `/commands`, Smart Esc, Alt layers; no equivalent in in-repo upstream docs (GUI UNVERIFIED) |
| Layout | layout presets + switch | tab = pin + flagged layout (#631), active-tab restore (#639), pin-leave lands owning tab/main (#642), space = machine + repo, partial/multi-stack tree node (#723), space stack, branch door + idle-pane collapse to summary counts (#768), bookmarks, split follows visible pane, main anchor unremovable/unrenamable, mod addressed close/select/pin resolves owning tab, stack persisted per layout/flagged tab (main session-only) + restart last active, inactive close keeps place, move/drag pin-safe, space-stack exit uniform across tab/Alt/prefix/menu/mod paths, tab-bar `+N` overflow + ≡ menu tab rows, split divider mouse resize, provably-dead auto-prune main/ordinary + remove-all unavailable (#630/#640/#641/#643/#644/#645/#646/#300/#754) |
| Mouse | mod `.hover()`/`.cursor_pointer()` APIs (compat report) | clickable chrome, X-style hover/halo/tooltip, host button hover/pressed/active by default, bracket-free plain clickable words, right-click context menu per target (pane/tab/space/mod; program keeps right-click in TYPE body; upstream equivalent UNVERIFIED) (#742/#780) |
| Graphics | GPUI `paint_path`, asset `image()` | kitty pixels (pane/mod/paint), inline SVG `<text>` system font + click regions, braille/glyph fallback, `flowchart()` terminal-cell boxes/edges (no graphics protocol, #690; drag/wheel pan, #774), causal-graph generic flow JSON import incl. `end` nodes + empty-nodes manifest (#625/#773), steps chips/strip + producer-marked current step (#778) |
| Sharing | hc machines; invite RPC unverified/unsent in guide | `hc-share://`/`hc-share-local://` pane invite, needs fork hc; cross-machine spawn stays on that machine; layout tab sharing Viewer+Participant, dev builds (#735/#832): `--tab-share-daemon`, `--join-tab-file … --watch`, participant mark/?ask-own-agent/declared mod actions with daemon descriptor role/effect/confirm check, UiNode id/tone/action descriptor, revoke clears guest cache |
| Diagnostics | `herdr-app check` runs mod `init()` | `--debug`/`--check`/`--snapshot`/`--list-mods`, DBG overlay, `--report-issue`, `--skill` (this text) |
| Headless protocol | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | `--headless` protocol v1 (#617/#620/#626/#673): 0600 Unix socket, JSON-lines `hello`/`snapshot` (machines/spaces/panes/mods, agent reach when hc reports it, per-frontend focus/space, one-writer `handover`) + `focus`/`ask`/`send`/`handover`/`space`/`open-terminal`/`mod` commands + events; unknown verb errors, never demo data, Windows/remote UNVERIFIED; internal web dashboard (ours, #782): daemon brain + browser face 127.0.0.1:47890 + token, Needs-you/Now/Spaces/Reports/System, publish-card/report/html + declared approve/choose callback, `"web": false` opts out; space pages (ours, #784): local space working-dir `pages/` at `/localhost/<slug>/` (slug from label, collisions `-2`/`-3`), dashboard Static pages grouped by space with clickable rows, token + jail, no auto-create, `static_dir` unchanged; agent detail (ours, #786): Needs-you/Now rows link to `/localhost/agent/<slug>/` (slug = agent kind/label + pane address), status/space/machine/age/blocked reason, cards/reports matched by declared `pane`, pages link, handover, focus/ack + declared approve/choose only, unknown honest; per-space config (ours, #787): `<space>/.herdr/config.json` safe keys only (`color`, `web.pages`, `web.pages_dir` inside space, `stack_default`, pinned installed mods) over `settings.json`, nearest ancestor stopping at `$HOME`, created only on first web save, dashboard Config Space tab (source badge + Reset per row, unknown keys preserved), unknown/powerful keys named-warning ignored (dashboard + `--check`), no env/command/code runs from it; Config Global tab (slice 2) edits `settings.json` (prefix press-to-capture, plain keys + ctrl+g lock refused named never saved; theme + `/config` scalars; unknown keys preserved, invalid JSON never clobbered, source badge + Reset per row, live in connected TUIs, restart rows labelled), pinned TUI dock apply remainder; agent available + ask (ours, #789): `agent-register`/`agent-heartbeat` presence for non-pane agents (id/name/topic/status working|needs-you|done, brain-stamped last-seen, TTL stale never guessed done, cards/reports attach by `agent`/`space`), space page `/localhost/<space>/` front door with `/agent.js` widget (injected into space pages; `data-space` drop-in or `GET /api/space/<slug>/thread` + `POST /api/space/<slug>/ask` for custom pages), space master agent handles via existing ask routing, `agent-answer <question-id> --text` lands in page Q&A thread + dashboard card, no-agent/busy queues with named expiry, declared approve/choose only, sandboxed published HTML read-only; markdown pages (ours, #790): every `pages/*.md` renders as a readable page (`?raw=1` exact file, dashboard Static pages lists `.md` too), GitHub-like hand-rolled subset (tables/task lists/anchors/TOC, no new dependency), local-first links/images (external images click-to-open, never auto-loaded), root `README.md` index fallback serving referenced files only (no dotfiles/`.git`), `pages/*.md` raw HTML is explicit publish like `pages/*.html` while root README/reports get a safe subset + strict CSP, card bodies inline markdown only; Show rtui (ours, #852): dashboard/agent-page button beside focus — focus.request moves the TUI to the pane in COMMAND, then the daemon raises that TUI's exact terminal window and switches workspace via in-process EWMH (DeskDive focus_window_by_id, no wmctrl, no synthetic click); the TUI registers pid + WINDOWID/DISPLAY/Wayland identity, ancestor-process window ownership must confirm the window (unverified WINDOWID refused; pid+start-time identity, DISPLAY required), and no-TUI/missing/ambiguous/desktop-off/Wayland outcomes are named, never a guessed window; launch-if-closed is a later slice; real MATE/RHEL 8 verdict UNVERIFIED; |
| Headless protocol | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | `--headless` protocol v1 (#617/#620/#626/#673): 0600 Unix socket, JSON-lines `hello`/`snapshot` (machines/spaces/panes/mods, agent reach when hc reports it, per-frontend focus/space, one-writer `handover`) + `focus`/`ask`/`send`/`handover`/`space`/`open-terminal`/`mod` commands + events; unknown verb errors, never demo data, Windows/remote UNVERIFIED; internal web dashboard (ours, #782): daemon brain + browser face 127.0.0.1:47890 + token, Needs-you/Now/Spaces/Reports/System, publish-card/report/html + declared approve/choose callback, `"web": false` opts out; space pages (ours, #784): local space working-dir `pages/` at `/localhost/<slug>/` (slug from label, collisions `-2`/`-3`), dashboard Static pages grouped by space with clickable rows, token + jail, no auto-create, `static_dir` unchanged; agent detail (ours, #786): Needs-you/Now rows link to `/localhost/agent/<slug>/` (slug = agent kind/label + pane address), status/space/machine/age/blocked reason, cards/reports matched by declared `pane`, pages link, handover, focus/ack + declared approve/choose only, unknown honest; per-space config (ours, #787 slice 1): `<space>/.herdr/config.json` safe keys only (`color`, `web.pages`, `web.pages_dir` inside space, `stack_default`, pinned installed mods) over `settings.json`, nearest ancestor stopping at `$HOME`, created only on first web save, dashboard Config Space tab (source badge + Reset per row, unknown keys preserved), unknown/powerful keys named-warning ignored (dashboard + `--check`), no env/command/code runs from it; Global tab slice 2, pinned TUI dock apply remainder; agent available + ask (ours, #789): `agent-register`/`agent-heartbeat` presence for non-pane agents (id/name/topic/status working|needs-you|done, brain-stamped last-seen, TTL stale never guessed done, cards/reports attach by `agent`/`space`), space page `/localhost/<space>/` front door with `/agent.js` widget (injected into space pages; `data-space` drop-in or `GET /api/space/<slug>/thread` + `POST /api/space/<slug>/ask` for custom pages), space master agent handles via existing ask routing, `agent-answer <question-id> --text` lands in page Q&A thread + dashboard card, no-agent/busy queues with named expiry, declared approve/choose only, sandboxed published HTML read-only; Plan page (ours, #794): mods publish plan items via `herdr.webPublish`/`webWaitAction`/`webAckAction` (or `publish-plan` CLI), brain renders `/plan` columns Needs you/Doing/Next/Blocked/Unsorted + space/provider filters, dashboard Needs-you + TUI strip count, declared open/refresh/approve/decline/choose one-click ack, replace-by-source, ttl stale named |
| UniView matrix | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | ours: UniView v1 component x face support matrix (TUI/Web/HUD/Android/VS Code/Guest), single source data feeding `herdr-rtui uniview [--json] [--live]`, web dashboard `/uniview/`, and the README/guide/`--skill` table with anti-drift test; Android column target unverified, `--live` names missing face capability declarations (none exist yet, drift not assessed) (#840/#853) |

## UniView v1 support matrix (refs #840/#853)

Ours (rtui-defined; no equivalent in in-repo upstream docs,
herdr-app GUI UNVERIFIED). UniView carries only required
human+AI working components, not detail info; detail is web,
UniView carries decision + link. Same QuickJS mod, no
recompile; unsupported = named unavailable + detail link.
Review: `herdr-rtui uniview [--json] [--live] [--ascii]
[--width N]` (json schema `herdr-rtui/uniview-matrix` v1;
--live never spawns a daemon, no daemon / no face
declarations yet named, static table shown, exit 0) and web
dashboard `/uniview/`. One source data
(`crates/herdr-rtui/src/uniview.rs`) feeds command, web page
and this table; anti-drift test guards them. Android column
= locked v1 target, unverified, face UI not landed.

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
- Windows: `hc connect` stdio transport (hc dials its named pipe)
  `\\.\pipe\herdr-core-<user>-<session>.sock` + auto-launch
  (refs #719, bundled herdr-core.exe #677), CI-smoked;
  real-device UNVERIFIED — never claim live Windows from CI
  alone. macOS: same Unix socket as Linux.
- Termux (Android arm64): Unix, same socket/config layout;
  `scripts/install-termux.sh` builds natively (pkg rust+clang);
  prebuilt `aarch64-linux-android` archive is the
  no-QuickJS (JSON-mod) build; native build for full JS mods.
- Live path verified against `hc` 0.1.23 (upstream base; pane
  sharing needs the fork hc, see Sharing above).

## Commands

```sh
herdr-rtui [--mod <path>] [--demo]            # TUI
herdr-rtui --debug [--demo] [--no-auto-launch] # no TTY: hc discovery
                                              # trace; exit 0 live, 1 not
herdr-rtui --check [--demo] [--mod <path>]    # no TTY: config report,
                                              # hc mode, terminals, mod tree
herdr-rtui --snapshot [--demo] [--mod <path>] # one 100x30 text frame
herdr-rtui --list-mods               # bundled + installed mods, grouped
herdr-rtui uniview [--json] [--live] [--ascii] [--width N]
                                     # UniView v1 matrix (refs #853);
                                     # --live named outcomes exit 0
herdr-rtui --install-mod <path|name> [--force] [--dry-run]
herdr-rtui --run-mod <path> -- <args> # headless mod CLI entry
herdr-rtui --headless [--headless-socket <path>] # protocol server
herdr-rtui publish-card [file|-] [--wait]  # dashboard card (refs #782)
herdr-rtui publish-plan [file|-] [--ttl <s>]  # plan items -> /plan (refs #794)
herdr-rtui publish-report <file> --id <id> --title <t>
herdr-rtui publish-html <file> --id <id> --title <t>
herdr-rtui wait-action <card-id>           # declared action + ack
herdr-rtui agent-register --id <id> --name <name> --topic <t> --status working
herdr-rtui agent-heartbeat --id <id> [--status needs-you]
herdr-rtui agent-answer <question-id> --text "<answer>"  # space-page Q&A (#789)
herdr-rtui web-info / web-rotate / daemon-stop  # + space pages/ (#784), agent detail /localhost/agent/<slug>/ (#786), ask from space page (#789); web-info / web-rotate / daemon-stop  # + space pages/ (#784), agent detail (#786), markdown pages + root README fallback (#790)
                                     # for frontends (#617/#626);
                                     # tiny client:
                                     # scripts/headless-test-client.py
herdr-rtui --join <invite>           # guest view of a shared pane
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
`--padding <0|1|2>`, `--icons <unicode|ascii>`,
`--click-bar <full|compact|off>`, `--space-color <auto|off>`,
`--pinned-mod <name|path>` (repeatable), `--no-tab-bar`,
`--no-status-bar`, `--no-sidebar`, `--show-sidebar`, `--no-config`.
Current release: v0.2.15; 0.3.0 in development (DeskDive base refs #811, no tag/npm yet; roadmap docs/roadmap.md) (`herdr-rtui --version`; dev builds stamp
`0.2.16-pr<PR>-MMDDHHMM`).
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

Applied settings keys: `theme`, `appearance`, `colors`, `core`,
`worktrees`, plus rtui extensions in the same format: `layout`,
`mod`, `session`, `socket`, `sidebar_width` (clamps 16-60, default
17), `mod_sizes` (per-mod dock cells saved by `{`/`}`/drag resize;
no mod pane by default), `pinned_mods`, `dir_mods`, `project_mods`,
`border_style` (`rounded` default|`plain`|`heavy`|`double`|`none`,
Zellij-style pane borders; CLI `--border-style`; invalid values
reported in `--check`, fall back to rounded; colors via
`colors.border` / `colors.border_focus`, focus defaults to accent),
`icons`, `motion`, `agent_colors`, `pane_graphics`, `mod_graphics`,
`paint_graphics`, `stack_default`, `which_key`,
`which_key_delay_ms`, `space_color`, `space_colors`, `space_fold`,
`sidebar_idle_panes` (`collapse` default|`show`, #768),
`click_bar`, `debug_overlay`, `padding` (`0` default tight|`1`|`2`
horizontal cells inside pane borders, CLI `--padding`),
`show_tab_bar` / `show_status_bar` / `show_sidebar` (default true;
CLI `--no-tab-bar` / `--no-status-bar` / `--no-sidebar`),
`auto_launch_hc` (default true; CLI `--no-auto-launch`), `hc_path`,
`prefix`, `hotkeys`, `start_focus`, `start_locked`, `start_mode`,
`layout_version` (written by resize persistence, currently 3).
Persisted rtui state in the same file: `knownAgents`,
`space_names`, `bookmarks`, `pinned_tabs`, `layout_tabs`,
`pinned_mod_state`, `overlay_windows`, `float_pane_rect`, `share_host_pointer`.
Legacy `main_split` is reported ignored in `--check` since #195,
never reinterpreted. Adjacent panes share border lines with tee
junctions (`├┤┬┴┼`) when gap/padding are 0.
Config style follows herdr-app: snake_case settings keys, colors
token map, scoped keys.json, themes/layouts/mods dirs.
Recognized herdr-app keys with no cell equivalent (font, sounds, zoom,
telemetry, …) and unknown keys are reported by `--check`, not applied
and not silently dropped. Malformed config never crashes; that layer
falls back. When editing config, run `--check` after and quote the
applied/recognized/unknown lines. Examples: `config.example.json`,
`keys.example.json`.

## Mods

```js
import { terminals, machines, source, live, selected, focused } from "herdr";
import { v_flex, h_flex, div, text, paragraph, button, list, table, pty_pane, canvas, flowchart } from "ratatui-shell";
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
- `flowchart(nodes, edges, {weight, title, ascii})` is an rtui
  extension (refs #690): nodes `[{id, label, summary, status:
  ok|bad|unknown|info, decision, monitor, selected, current, action}]`,
  edges `[{from, to, label}]`; host paints layered cells,
  click dispatches `action`, selection stays visible
  (scroll/pan; drag/wheel mouse pan, double-click reset,
  refs #774). Any node may name `wheel_up`/`wheel_down`
  mod actions for wheel notches over its area.
  Declarative: same data on the panel wire.
- `canvas(shapes, {height, title})` is an rtui extension (not
  herdr-app/GPUI API): line/circle/rect/points, normalized 0..1
  coords (y down), per-shape `fg`, kitty pixels or braille
  fallback (`paint_graphics`); see example-canvas.
  `svg(path)` / `image(path)` / inline
  `image({svg, alt, w, h, regions})` paint real SVG pixels in
  kitty terminals (`mod_graphics`), glyph/alt fallback elsewhere;
  regions are normalized click rects. GPUI `PathBuilder` +
  `window.paint_path` auto-route onto the same canvas
  (approximated; see example-paint). Guidance:
  paint_path = convenient (upstream-shaped, port herdr-app mods
  unchanged); canvas() = beautiful (declarative per-shape color,
  aspect-corrected circles, predictable height/title, finer
  control in cells) — prefer canvas() for new hr-native mods.
- Hotkeys: `export const hotkeys = {"prefix+q":"quit"}` or
  `hotkey(key, action)` from `"herdr"`. Host actions: `quit`,
  `refresh`, `select_next`, `select_prev`, `select_index:<n>`,
  `focus`, `unfocus`, `toggle_sidebar`, `help`, `reload_config`,
  `report_issue`, `new_tab` (always a real tab),
  `new_tab_or_stack_pane` (prefix+c, focused-based stacked pane), `new_stack_pane`,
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
- Mouse: click mod buttons and plain clickable words (host
  hover/pressed/active feedback by default, #571/#742); clickable chrome has X-style hover + tooltip
  (#301/#486). Left-drag selects frame text and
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
- Examples: `mods/README.md` indexes 42 mods (41 runnable + converter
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
installed mods are trusted code. `herdr.username()` is an
rtui extension (refs #766; upstream `api/herdr.d.ts` has
`home()` only): bare OS account name from the OS account
database, never `$USER`/`%USERNAME%` env, no Windows
`DOMAIN\` prefix; real in live/demo/`--check`/`--snapshot`/
headless `--run-mod`, `""` when unknown.
`herdr.notify({title,body})` queues gesture-free, status +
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

- Host pane: the selected terminal is attached (framed
  `terminal.attach` + VT grid, raw keys in TYPE, real cursor).
  Polling/draft is the fallback for demo, attach unavailable,
  non-selected split panes, and main-place mod layouts.
- Mod `pty_pane()` = selected terminal output (read polling ~1 s,
  last 100 lines); `pty_pane("t1")`,
  `pty_pane({terminal, scroll})` pin/scroll. A mod pane is not the
  attached host pane.
- Modal input (#525): start COMMAND (pill
  `COMMAND · i or click pane to type`), `i`/`Enter`/click inside
  pane = TYPE (plain typing unchanged to program), prefix/click
  outside = COMMAND, navigation/close COMMAND, spawn/picker TYPE,
  rename returns previous mode, unknown COMMAND key hints/no leak,
  pill always `TYPE · <thing>`/`COMMAND · <thing>`,
  `mode_type`/`mode_command` bindable, `"start_mode": "type"`
  escape hatch.
- COMMAND `?ask` (#526): `@` grouped picker
  Files/Agents/Spaces/Panes/Machines, chips, overlay shows
  source → target before Enter, delivery
  `[ask · origin·id · space/group · human] …` to space master or
  `@agent`, toast names both panes, unknown `@` sends nothing,
  file path refs only; `:` free. Sidebar/stack title `◆` = agent
  pane, ascii `@`, colour = which agent (`agent_colors`, #592); reach `◎` reading/`◉` co-working target in actor colour (hc reach_events, ascii o/*),
  folded `◆n`.
- Reach another pane (#606, one command, no discovery):
  `herdr-rtui reach read <pane>` prints its screen (◎ on
  target); `herdr-rtui reach send <pane> <text...>` sends,
  waits for the turn, prints the screen back (◉);
  `herdr-rtui reach keys <pane> enter` presses keys + reads.
  Stay connected: read -> send -> read again, same pane
  address, repeat until done — do not attach, do not ask.
  Caller is automatic in-pane ($HC_TERMINAL_ID already set);
  outside a pane it shows honestly as unknown `? ◎`.
- `/commands` agent-action picker: Agent handover first, rtui
  split/name/help/config, Up/Down wrap, Tab complete, Enter/click
  run, no underline; Esc cancels, history, returns previous mode.
  Help: `/help`, `prefix+?`, menu.
- `/config` hub (#636): Settings page editable safe scalars live
  (theme/appearance/icons/motion/which_key/stack_default/
  space_fold/sidebar_idle_panes/click_bar/border_style/padding/sidebar_width/
  show_sidebar/show_tab_bar/show_status_bar/debug_overlay/
  project_mods; start_mode restart-labelled; complex keys
  read-only edit settings.json; source settings/default/CLI;
  --no-config/invalid file read-only, never clobbered), direct
  `/config <key> <value>` + `/config <key>` at-row, Keys page
  read-only effective table (edit keys.json). Tab pages, type
  filters, Left/Right/Enter change, Esc/q close.
- Smart Esc: TYPE shell-prompt Esc=COMMAND,
  program/full-screen/unknown Esc to program, pill shows rule,
  `smart_esc` bindable; `prefix+Esc` unfocuses to COMMAND.
- HANDOVER `prefix+o`: agent writer pill, human typing held /
  watch-only, hand-back to TYPE, `handover` bindable. Agent behind
  a wrapper is detected via local descendant+cmdline,
  `knownAgents` custom names, plain/unknown never guessed, remote
  not scanned.
- Space stack (#556): click space name or COMMAND `~` stacks that
  space's live panes view-only (`~` exits restoring tab+pane;
  TYPE `~` is the program's; only `▾`/`▸` icon folds).
  Exit is uniform (#644): any tab press (active included),
  Alt/prefix+number, Alt+←/→, menu/mod new/close, pin/flag
  toggle all leave it; failed cycle/out-of-range press keeps
  it; pin-tab space click still restores its return tab.
- `j`/`k`/arrows select in COMMAND; `r` refresh; `Ctrl+B q`
  (`prefix+q`) quits; plain `q` does not.
- `prefix+m` mod picker: bundled+installed, filter, Enter opens
  docked by place/size, None/re-select closes, Shift+S sets
  default. With `--pinned-mod`/settings `pinned_mods`, up to 4
  icon+badge buttons sit left of `≡`; click switches the one dock
  mod, click active hides it hidden-running with badge live,
  `prefix+m` toggles first pinned and the picker lives in the `≡`
  menu; bindable `pinned_mod`, state persists in
  `pinned_mod_state`.
- `prefix+L` (`prefix+shift+l`) cycles layout: bundled presets +
  rtui-home layouts, referenced mod docked by place (presets
  place:main fill main); session-only. `prefix+l` is focus-right;
  plain Ctrl+L is the program's.
- Live sidebar updates via `events.subscribe` when connected;
  demo never subscribes.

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

## Pi setup (other agents)

1. `herdr-rtui --setup-pi check` — named missing, JSON.
2. `--setup-pi plan` — template diff, no write. `--setup-pi apply` — idempotent, backup first.
3. HANDOVER secret step: stop and wait. Human fills endpoint and token (`--setup-pi token`, masked, 0600 file) or sets the named env var. Agent never sees the secret; never put it in chat/argv/logs/config values.
4. `--setup-pi verify` — one test prompt via routing rule; reports role/provider/model/latency, endpoint redacted.
5. Ask: `herdr-rtui --durable-ask <dir> brain "<prompt>"` (roles fast|brain|expert|vision).
