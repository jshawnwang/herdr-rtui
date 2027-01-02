# herdr-rtui user guide

A Ratatui terminal client for **herdr-core (`hc`)** that draws character
cells only — no GPU, no X11/Wayland — for headless / no-GPU machines and
SSH sessions. Live state (terminals, agents) stays in headless herdr-core;
herdr-rtui is a thin, fast view on it, with JavaScript mods.

This guide is for humans. Agents: run `herdr-rtui --skill`, or read
[`skills/herdr-rtui/SKILL.md`](../skills/herdr-rtui/SKILL.md).
`herdr-rtui --help` is the short reference.

## Contents

- [Our own features beside upstream's](#our-own-features-beside-upstreams)
- [Install](#install)
- [First run: demo vs real hc](#first-run-demo-vs-real-hc)
- [Using the TUI](#using-the-tui)
- [Configuration](#configuration)
- [Keyboard, mouse, and legacy hotkeys](#keyboard-mouse-and-legacy-hotkeys)
- [The PTY pane](#the-pty-pane)
- [Mods](#mods)
- [convert-mod: auditing a herdr-app mod](#convert-mod-auditing-a-herdr-app-mod)
- [Headless protocol](#headless-protocol-refs-617)
- [Web dashboard](#web-dashboard-refs-782)
- [Diagnostics](#diagnostics)
- [Troubleshooting](#troubleshooting)
- [FAQ](#faq)
- [Feature index by issue](#feature-index-by-issue)
- [Feature tour, step by step](#feature-tour-step-by-step)

## Feature index by issue

Foundational features (#1–#19), where each is documented, and one
command to try it. Later features (auto-launch #33, report-issue
#38/#49, mod dock #195 (superseding the #70 strip), splits #78, real tabs #97) are
documented in the sections below, not in this index. Commands assume `herdr-rtui` / `convert-mod` on PATH (release
archive) or a repo checkout (`cargo run -p herdr-rtui -- ...`).

| Issue | Feature | Guide section | Try it |
| --- | --- | --- | --- |
| #1 | ES module imports for mods | [Mods](#mods) | `herdr-rtui --demo --mod mods/example-imports/mod.js` |
| #2 | PTY pane (read polling + line send) | [The PTY pane](#the-pty-pane) | `herdr-rtui --demo` then `Enter` |
| #3 | Verified against real `hc` | [First run](#first-run-demo-vs-real-hc) | `herdr-rtui --check` |
| #4 | Async mods (timers, render function) | [Async mods](#async-mods) | `herdr-rtui --demo --mod mods/example-async/mod.js` |
| #5 | herdr-app compat layer | [herdr-app compat](#herdr-app-compat) | `herdr-rtui --demo --mod mods/example-compat/mod.js` |
| #6 | Live updates via `events.subscribe` | [Using the TUI](#using-the-tui) | `herdr-rtui` (live hc; status bar: `events: live`) |
| #7 | `convert-mod` audit + convert | [convert-mod](#convert-mod-auditing-a-herdr-app-mod) | `convert-mod mods/example-convert/input.js` |
| #8 | herdr-app-like config | [Configuration](#configuration) | `herdr-rtui --check` |
| #9 | Legacy prefix hotkeys mod | [Keyboard, mouse, and legacy hotkeys](#keyboard-mouse-and-legacy-hotkeys) | `herdr-rtui --demo --mod mods/legacy-hotkeys/mod.js` |
| #10 | Windows + macOS builds | [Install](#install) | download the archive for your OS, `./herdr-rtui --demo` |
| #11 | This guide + agent skill | [Diagnostics](#diagnostics) | `herdr-rtui --help` / `herdr-rtui --skill` |
| #12 | Mouse select + copy (OSC 52) | [Keyboard, mouse, and legacy hotkeys](#keyboard-mouse-and-legacy-hotkeys) | `herdr-rtui --demo`, left-drag over text |
| #13 | Gallery: every mod snapshotted | [Mods](#mods) | open the [gallery](https://jshawnwang.github.io/herdr-rtui/gallery.html) |
| #14 | In-app changelog viewer | [Mods](#mods) | `herdr-rtui --changelog` |
| #15 | Six layout presets | [Layouts](#layouts) | `herdr-rtui --demo --mod mods/layout-board/mod.js` |
| #16 | Files + git diff of terminal cwd | [Mods](#mods) | `herdr-rtui --demo --mod mods/files-diff/mod.js` |
| #17 | Flowchart example mod | [Mods](#mods) | `herdr-rtui --demo --mod mods/example-flowchart/mod.js` |
| #18 | Zellij-style borders + tight padding | [Configuration](#configuration) | `herdr-rtui --demo --border-style rounded --padding 0` |
| #19 | Termux (Android arm64) | [Termux](#termux-android) | in Termux: `sh scripts/install-termux.sh` |

Current release: **v0.2.15**; **0.3.0 in development** (DeskDive base, refs #811; no 0.3.0 tag/npm yet). Roadmap: [roadmap.md](roadmap.md). 41 mods ship in
`mods/` (40 runnable + the converter fixture); each is
snapshotted in CI, previewed in the gallery, and labelled
for herdr-app support there and in `mods/README.md`.

## Our own features beside upstream's

herdr-app is our upstream and compatibility is the goal, so shared
things are labelled shared — not claimed as ours. The rtui column is
what this terminal client adds; each row points at the guide section
that documents it. We do not run the herdr-app GUI, so upstream GUI
behaviour is **UNVERIFIED** unless a source in this repo says
otherwise (`docs/compat-test-report.md`, this guide); never read
"no equivalent in in-repo upstream docs" as "upstream can't". The
same table lives in `README.md` / `README.zh-TW.md` and in
`herdr-rtui --skill` (`skills/herdr-rtui/SKILL.md`); keep all three
in sync when a feature ships or changes (refs #595).

| Feature | upstream (herdr-app / hc) | rtui (ours) |
|---|---|---|
| Config/keys/themes | shared `settings.json`/`keys.json`/themes/layouts/mods format + settings mod (herdr-app GUI UNVERIFIED); font/sounds/zoom/telemetry keys have no cell equivalent (reported, not applied) | same format + rtui-extension keys (settings table below), ASCII icon/motion escape hatches, `/config` Settings\|Keys hub (#636) — [Configuration](#configuration) |
| JS mods | gpui-style mods, `main.js`; gallery `yes*` = code-compatible, GUI UNVERIFIED | `mod.js` (rename to install upstream) + host extensions: `herdr.bundle`, `herdr.username()` (#766), canvas/`svg()`/inline image regions, `flowchart()` cell node with host mouse pan (#690/#774), `wheel_up`/`wheel_down` areas (#774), typed `herdr.hc`/`herdr.exec`/`herdr.llmComplete`, `herdr.child` long-lived child sessions (refs #812: argv-only, LF-framed stdin/stdout for background agents/adapters, 4/mod, unload kills the process group), Pi built-in codemode proof `--codemode-proof` (fresh daemon QuickJS context, fake tools/provider only, refs #821) — [Mods](#mods), [herdr-app compat](#herdr-app-compat) , Pi durable proof `--durable-proof <dir> <start|resume|open|export-package>` (vendored pi-durable subset in daemon QuickJS over host JSONL storage, fake provider/tools, kill/resume proof only, refs #846) — [Mods](#mods), [herdr-app compat](#herdr-app-compat) |
| Input | prefix + hotkeys, `layout.switch` | modal TYPE/COMMAND/HANDOVER, `?ask`/`@`, `/commands`, Smart Esc, Alt layers, per-agent `◆` colour (#525/#526/#457/#592); no equivalent in in-repo upstream docs (GUI UNVERIFIED) — [Using the TUI](#using-the-tui), [Keyboard, mouse, and legacy hotkeys](#keyboard-mouse-and-legacy-hotkeys) |
| Layout | layout presets + switch | tab = pin + flagged layout (#631), space = machine + repo (worktree `↳` groups), partial/multi-stack layout-tree node with focused `prefix+c` + Stack all/Unstack toggle (#723), space stack, bookmarks, split follows visible pane to its tab, active-tab click/Alt+number restores its layout, leaving a pin lands on the pane's owning tab or main, main anchor unremovable/unrenamable, mod addressed close/select/pin resolves the owning tab, layout tree + expanded panes + restore tree persisted per layout/flagged tab (main session-only) + restart lands last active tab, inactive tab close keeps place, move/drag cannot break pins, space-stack exit uniform across tab/Alt/prefix/menu/mod paths, branch row as door (click/`j`/`k`+Enter stacks the worktree, `↳` folds only) + plain idle panes collapsed to `◆`/`○`/`!` summary counts (singular drops the number, count click expands in place, `sidebar_idle_panes: "show"` restores every row) (#768), tab-bar `+N` overflow + ≡ menu tab rows, divider mouse resize incl. beside a stack, provably-dead leaves auto-pruned from main/ordinary tabs + `?N unavailable · remove all` for flagged/pin-tab slots (#723/#497/#553/#556/#630/#639/#640/#641/#642/#643/#644/#645/#646/#300/#754/#768) — [Using the TUI](#using-the-tui), [Layouts](#layouts) |
| Mouse | mod `.hover()`/`.cursor_pointer()` APIs (compat report) | clickable chrome, X-style hover/halo/tooltip, host button hover/pressed/active by default, bracket-free plain clickable words, right-click context menu per target (pane/tab/space/mod; program keeps right-click in TYPE body; upstream equivalent UNVERIFIED) (#301/#486/#571/#742/#780) — [Keyboard, mouse, and legacy hotkeys](#keyboard-mouse-and-legacy-hotkeys) |
| Graphics | GPUI `paint_path`, asset `image()` | kitty pixels (pane/mod/paint), inline SVG `<text>` system font + click regions, braille/glyph fallback (#456/#465/#567/#573), `flowchart()` terminal-cell boxes/edges (no graphics protocol, #690; drag/wheel pan, #774), causal-graph generic flow JSON import incl. `end` nodes + empty-nodes manifest (#625/#773), steps chips/strip + producer-marked current step (#778) — [Mods](#mods) |
| Sharing | hc machines; invite RPC unverified/unsent in guide | `hc-share://`/`hc-share-local://` pane invite, needs fork hc; cross-machine spawn stays on that machine (#472/#483) — [Sharing a pane](#sharing-a-pane-refs-472); layout tab sharing Viewer+Participant, dev builds (#735/#832) — [Sharing a tab/layout](#sharing-a-tablayout-refs-735) |
| Diagnostics | `herdr-app check` runs mod `init()` | `--debug`/`--check`/`--snapshot`/`--list-mods`, DBG overlay, `--report-issue`, `--skill` — [Diagnostics](#diagnostics) |
| Pinned/dir/project mods | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | pinned mods (up to 4, badge, hidden-running, #557); dir mods badge on cd-in (#576); project mods in `.herdr-mods/` with trust prompt, `"primary": true` chooses the badge (#582/#598) — [Mod discovery](#mod-discovery) |
| DeskDive applet | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | ours: pinned dock mod remote-controls a separate pinned DeskDive process over MCP, observe-only slice 1 (status dot colour-wins, discovery config→PATH→beside rtui, semantic-first observe, dashboard card; no actuation) (#796) |
| Desktop HUD (daemon) | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | ours: headless daemon HUD auto-on in glibc desktop builds (plain `--headless` / TUI-spawned daemon tries it; `--desktop` explicit-on, `--no-desktop` opt-out) shows rtui phase (COMMAND/HANDOVER/BLOCKED) on the vendored DeskDive HUD, dev x86_64 glibc (GLIBC ≤2.28) is the default dev download; daemon QuickJS mods get `herdr.desktop.*` observe/annotate/hud free, plan propose-only id+hash, act only after human approve exact id+hash (v1 steps annotate/hud/observe), thin/Android (musl, desktop feature off) named unavailable (#811/#820/#839); HUD Stop/pencil wired (#849): Stop = desktop runtime switch off with real release (HUD thread stops, overlay/display released, `desktop.*` named unavailable), way back via TUI menu / web card, remembered off, `--no-desktop` wins for the run, thin/Android switch disabled named; pencil Enter asks the focused space master `[ask · hud · space · human]`, Resume on BLOCKED re-checks hc |
| Headless protocol | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | `--headless` protocol v1 for frontends: 0600 Unix socket, JSON-lines `hello`/`snapshot` + `focus`/`ask`/`send`/`handover`/`space`/`open-terminal` commands + universal mods `mods[]`/`mod` open/panel declarative tree with live data + background ticker + read-only pty snapshots + backend-served panel.html escape hatch + static universal verdict in picker/`--list-mods`/install review/`--check`/`mods[]` (no mod code runs, capped Compatible, reasons named) (#617/#620/#626/#673/#686/#770/#772); internal web dashboard (ours, #782): daemon brain + browser face on 127.0.0.1:47890 + token, publish-card/report/html, declared approve/choose; space pages (ours, #784): local space working-dir `pages/` at `/localhost/<slug>/`; agent detail (ours, #786): Needs-you/Now rows link to `/localhost/agent/<slug>/`; per-space config (ours, #787): `<space>/.herdr/config.json` safe keys (`color`, `web.pages`, `web.pages_dir`, `stack_default`, pinned installed mods) over `settings.json`, web Config Space tab editor + Global tab editing `settings.json` (prefix press-to-capture, theme, `/config` scalars; unknown keys preserved, live in connected TUIs), pinned-mods TUI dock apply a named remainder (stored + validated only); agent available + ask (ours, #789): CLI register/heartbeat presence for non-pane agents + ask the space master agent from its page — [Web dashboard](#web-dashboard-refs-782) — [Headless protocol](#headless-protocol-refs-617); — [Web dashboard](#web-dashboard-refs-782) — [Headless protocol](#headless-protocol-refs-617); markdown pages (ours, #790): every `pages/*.md` renders as a readable page (`?raw=1` exact file, dashboard Static pages lists `.md` too), GitHub-like hand-rolled subset (tables/task lists/anchors/TOC, no new dependency), local-first links/images (external images click-to-open, never auto-loaded), root `README.md` index fallback serving referenced files only (no dotfiles/`.git`), `pages/*.md` raw HTML is explicit publish like `pages/*.html` while root README/reports get a safe subset + strict CSP, card bodies inline markdown only — [Web dashboard](#web-dashboard-refs-782) — [Headless protocol](#headless-protocol-refs-617); Show rtui (ours, #852): dashboard/agent-page button beside focus — focus.request moves the TUI to the pane in COMMAND, then the daemon raises that TUI's exact terminal window and switches workspace via in-process EWMH (DeskDive focus_window_by_id, no wmctrl, no synthetic click); the TUI registers pid + WINDOWID/DISPLAY/Wayland identity, ancestor-process window ownership resolves terminals that set no WINDOWID, and no-TUI/missing/ambiguous/desktop-off/Wayland outcomes are named, never a guessed window; launch-if-closed is a later slice; real MATE/RHEL 8 verdict UNVERIFIED; |
| UniView matrix | no equivalent in in-repo upstream docs (GUI UNVERIFIED) | ours: UniView v1 component x face support matrix (TUI/Web/HUD/Android/VS Code/Guest), single source data feeding `herdr-rtui uniview [--json] [--live]`, web dashboard `/uniview/`, and the README/guide/`--skill` table with anti-drift test; Android column target unverified, `--live` names missing face capability declarations (none exist yet, drift not assessed) (#840/#853) |
| Gallery mods | herdr-app mods are the compat target; `convert-mod` audits porting | 41 bundled mods (40 runnable + converter fixture), each snapshotted in CI and labelled in `mods/README.md` for herdr-app support (yes = code-compatible, GUI unverified; no = rtui-only) — [Mods](#mods), [convert-mod](#convert-mod-auditing-a-herdr-app-mod) |

## Install

### npm (easiest — live on the registry)

The `herdr-rtui` package is live on npm. It requires Node.js 18+ and downloads the prebuilt binary for your platform from GitHub Releases, verifying its SHA-256 against the release's `SHA256SUMS.txt` before installing. If install scripts are blocked, the first run downloads it instead.

0. **herdr-core (`hc`) is bundled on Linux/macOS** — herdr-rtui
   is a frontend of herdr-core, and Linux/macOS archives and npm
   installs include a pinned herdr-core beside herdr-rtui, so no
   separate install is needed. On Linux the bundled core is our
   fork ([jshawnwang/herdr-core](https://github.com/jshawnwang/herdr-core),
   immutable per-commit pin, `licenses/herdr-core/VERSION.txt`
   names the commit), so fork features — pane sharing
   (`hc share …`), Tailscale machine routes — work out of the
   archive. macOS bundles the official core (the fork publishes
   no macOS build yet); fork features there need your own fork
   `hc`. A user-installed `hc`/`herdr-core` on `PATH` (or
   `hc_path`/`$HC_BIN`) still wins over the bundled one — that
   is the override. On Windows/Termux,
   install `hc` manually from <https://herdr.dev/> and put it on
   `PATH`, beside `herdr-rtui`, or in `~/.local/bin`.

1. Install globally, then run it — **no `--demo`** (that flag
   forces fake data). On startup herdr-rtui auto-launches
   `hc` + a shell if no core is running:

   ```sh
   npm install -g herdr-rtui
   herdr-rtui
   herdr-rtui --check   # diagnose first run: hc found? socket?
   ```

2. Preview only, without `hc` (fake data, labelled demo):

   ```sh
   npx herdr-rtui --demo
   ```

4. Update later: `npm update -g herdr-rtui`.
   Uninstall: `npm uninstall -g herdr-rtui`.

`convert-mod` is installed alongside `herdr-rtui`. Supported via
npm: Linux x86_64 (glibc), macOS Apple Silicon + Intel, Windows
x86_64. On musl/Alpine or old-glibc Linux, force the static build:

```sh
HERDR_RTUI_TARGET=x86_64-unknown-linux-musl npm install -g herdr-rtui
```

Other platforms (Linux arm64, Termux/Android) are not supported
via npm — use a release archive or build from source below;
Termux uses `scripts/install-termux.sh`. If the download was
skipped or failed, `npm rebuild herdr-rtui` re-runs it.

### Release archives

Prebuilt archives are on the
[releases page](https://github.com/jshawnwang/herdr-rtui/releases).
Each archive contains `herdr-rtui`, `convert-mod`, `README.md`,
`CHANGELOG.md`, and `mods/`. Verify downloads against `SHA256SUMS.txt`
from the same release (`sha256sum -c SHA256SUMS.txt` on Linux/macOS).

| Platform | Archive | Notes |
| --- | --- | --- |
| Linux x86_64 (glibc) | `herdr-rtui-<tag>-x86_64-unknown-linux-gnu.tar.gz` | Normal Linux desktops/servers |
| Linux x86_64 (musl, static) | `herdr-rtui-<tag>-x86_64-unknown-linux-musl.tar.gz` | Old glibc, Alpine, containers, unknown distro — pick this if unsure |
| macOS Apple Silicon | `herdr-rtui-<tag>-aarch64-apple-darwin.tar.gz` | M-series Macs |
| macOS Intel | `herdr-rtui-<tag>-x86_64-apple-darwin.tar.gz` | Intel Macs |
| Windows x86_64 | `herdr-rtui-<tag>-x86_64-pc-windows-msvc.zip` or `herdr-rtui-<tag>-x86_64-pc-windows-msvc.tar.gz` (same contents — pick either) | `herdr-rtui.exe` + `convert-mod.exe`; see Windows note below |
| Android arm64 (Termux) | `herdr-rtui-<tag>-aarch64-linux-android.tar.gz` | From v0.2.0, no-QuickJS (JSON-mod) build; or build natively for full JS, see Termux below |

```sh
tar -xzf herdr-rtui-<tag>-x86_64-unknown-linux-musl.tar.gz
cd herdr-rtui-<tag>-x86_64-unknown-linux-musl
./herdr-rtui --demo
```

### Dev build (rolling prerelease)

Every merge to `main` auto-builds the Linux x86_64 glibc
desktop dev build (AlmaLinux 8-class, GLIBC ≤2.28, desktop
feature built in, HUD auto-on with `--no-desktop` opt-out;
refs #839) and publishes it to the rolling `dev` prerelease.
aarch64 musl (try page) and Windows dev assets ride along;
Android stays musl-based, desktop feature off, no dev APK (fixed
tag and asset name, replaced each merge; version-stamped like
`0.2.16-prNNN-MMDDHHMM` — next patch after the last release
(`0.2.15`), merged PR number, then Asia/Taipei `MMDDHHMM`,
so `--version` names the PR it came from; as a semver
prerelease of `0.2.16` it sorts after `0.2.15` and before
`0.2.16`). It is a prerelease, never the stable
"Latest" release, and npm is not published from it. Download
with plain `wget`, no GitHub login needed:

```sh
wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz
wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/herdr-rtui-0.2.16.vsix
wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt
tar xzf herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz
./herdr-rtui-v*/herdr-rtui --version
```

Platform notes, honestly:

- **macOS** talks to `hc` over the same Unix socket as Linux.
- **Windows** bundles `herdr-core.exe` + `conpty/` (refs #677)
  and talks to hc via `hc connect` stdio (hc dials its named pipe)
  `\\.\pipe\herdr-core-<user>-<session>.sock`: RPC, events,
  attach, and auto-launch (`herdr-core.exe server start`, poll
  the pipe, first shell async) work the same shape as Unix
  (refs #719), CI-smoked against the bundled core.
  `$HC_SOCKET` / config `socket` override the pipe name.
  Real-Windows-device run is still UNVERIFIED. Mods, config,
  and the converter work.
  Config home on Windows is `%USERPROFILE%\.config\herdr-app` /
  `herdr-rtui`, matching herdr-app's `~/.config` layout on every OS.
- **Termux (Android arm64)** is Unix: config homes, mods, and the
  `hc` Unix socket work as on Linux. See the Termux section below.
- Binaries are not code-signed/notarized yet, so macOS Gatekeeper and
  Windows SmartScreen may warn on first run.


### Build from source

Needs a Rust toolchain; the default build also needs a C compiler
(gcc/clang/MSVC) because rquickjs compiles QuickJS.

```sh
git clone https://github.com/jshawnwang/herdr-rtui
cd herdr-rtui
cargo run -p herdr-rtui -- --demo     # TUI with demo data
cargo run -p herdr-rtui -- --check    # no TTY: probe hc, load mod, exit
cargo test
```

Compiler-free / smallest build (JSON-tree mods only, no JS engine):

```sh
cargo build --no-default-features -p herdr-rtui
./target/debug/herdr-rtui --check --mod mods/example-json/mod.js
```

### Termux (Android)

Two ways in:

1. **Prebuilt archive** (from v0.2.0):
   `herdr-rtui-<tag>-aarch64-linux-android.tar.gz`, cross-built in
   CI with the Android NDK (bionic libc, API 24+ — Termux's
   minimum); it is the no-QuickJS (JSON-mod) build because
   rquickjs-sys has no pre-generated Android bindings. Extract
   it in Termux and run `./herdr-rtui --demo`. For full JS mods
   use the native build below.
   It is build-verified in CI but cannot be smoke-run on the CI
   runner, so if it does not run on your device, use option 2 and
   please report it.
2. **Native build in Termux** (reliable, uses Termux's own
   rust + clang for QuickJS):

   ```sh
   pkg install git
   git clone https://github.com/jshawnwang/herdr-rtui
   cd herdr-rtui
   sh scripts/install-termux.sh
   herdr-rtui --demo
   ```

   The script installs `rust`/`clang` if missing, builds
   `--release`, installs `herdr-rtui` + `convert-mod` to
   `$PREFIX/bin`, copies `mods/` into
   `~/.config/herdr-rtui/mods` (first run only), and writes a
   small-screen `settings.json` if you have none.
   `sh scripts/install-termux.sh --no-default-features` builds
   the compiler-free JSON-mod subset instead.

Paths follow the herdr pattern with Termux layout: `$HOME` is
`/data/data/com.termux/files/home`, so config is
`~/.config/herdr-app` / `~/.config/herdr-rtui` as everywhere
(if `HOME` is stripped from the environment, it is derived from
`$PREFIX`). The `hc` socket search also tries
`$TMPDIR/herdr-core/<session>.sock` and
`$PREFIX/tmp/herdr-core/<session>.sock`, since Termux has no
`$XDG_RUNTIME_DIR` or `/run/user`.

Small screen tips:

- `"sidebar_width": 16` (default 17, clamped 16–60) and
  `"border_style": "none"` in `~/.config/herdr-rtui/settings.json`
  give the mod/PTY pane more cells; rotate to landscape for
  table-heavy mods.
- Touch works as mouse: tap mod buttons, drag to select text.
  Copy on release uses OSC 52 — Termux supports it, but the
  selection goes to the Android clipboard only if Termux's
  clipboard integration is on; long-press for Termux's own
  selection as a fallback.
- The on-screen keyboard covers the status bar; the legacy
  `ctrl+b` prefix mod (`mods/legacy-hotkeys`) avoids needing
  function/arrow keys for common actions.

Reaching `hc`: the Android app bundles a local `hc` (herdr-core,
pinned official linux-aarch64 static binary) and auto-starts it, so
in the app herdr-rtui connects live. The same binary runs in
Termux: the android CI workflow uploads it as the
`herdr-rtui-hc-android` artifact (`hc` + `hc.sha256` + licences).
Unzip it, then:

```sh
sha256sum -c hc.sha256
cp hc "$PREFIX/bin/hc"
chmod +x "$PREFIX/bin/hc"
hc --version                 # hc 0.1.23
hc run --bg --name shell "$SHELL"
hc ls
herdr-rtui --check           # live hc, not demo
```

It is statically linked (no interpreter, no dynamic deps) and
keeps its socket under `$PREFIX/tmp`, which the socket search
above already tries. UNVERIFIED on a real device until a human
runs exactly this; if it fails, `--demo` and SSH from Termux to a
machine running `hc` + herdr-rtui remain the fallbacks, and there
is still no verified remote-socket forwarding path, so `--socket`
only helps for a socket that already exists on the phone.

## First run: demo vs real hc

On TUI startup, if no herdr-core socket answers, herdr-rtui
**auto-launches hc once** — `hc server start` first, poll the
socket, open the TUI immediately with a `starting shell…` pane,
and create the first shell (`$SHELL` as-is, `sh` only if `$SHELL`
is unset/unusable) asynchronously. A slow shell rc is never
killed at a deadline: the pane fills in when the shell is ready,
and a real spawn failure shows its reason in the pane. If the
core is already live with terminals, rtui attaches as-is and
creates no extra shell; live with no live terminal gets the same
async first shell. `prefix+c` / splits / new space spawn the
same way (pane first, shell when ready). The hc binary is found the way upstream
herdr-app finds it (`core_bin::find`): `hc_path` / `--hc-path` /
`$HC_BIN` (rtui extensions, explicit), else the settings.json
`core` key (rtui home, else only that key from the herdr-app home
settings — where herdr-app remembers the core it chose), else
`herdr-core`/`hc` on `PATH` and in the usual install dirs
(`~/.local/bin`, Homebrew, mise, Nix, `~/.cargo/bin`, …; a
candidate counts only if `--version` says `hc …`), else the
bundled core beside herdr-rtui, else your login shell's `PATH`
(GUI/launcher starts don't inherit it). Disable with
`"auto_launch_hc": false` in settings or `--no-auto-launch`.
`--demo`, `--check`, and `--snapshot` **never launch** (`--check`
only reports whether auto-launch would find an hc binary), and
refresh/reconnect never re-launches — at most once per process.
If hc is missing or the launch fails, it shows **clearly-labelled
demo data** instead of failing — the sidebar header, status bar,
and `--check` output always say which mode you are in and why.

```sh
herdr-rtui --demo     # force demo data, ignore any hc socket
herdr-rtui            # live; auto-launches hc once if no socket answers
herdr-rtui --check    # no TTY: print mode, config report, terminals, mod tree
herdr-rtui --debug    # no TTY: full hc discovery trace (see below)
```

`--debug` is the one to paste into a bug report when an existing
core (e.g. herdr-app's) is not found or auto-launch fails: env,
config homes, every socket candidate with stat + the
validation/connect/RPC stage it failed at, other herdr-core
session sockets on disk (report-only — rtui does not
auto-connect to a different session), every hc binary location
checked in upstream order with hit/miss and version, and
auto-launch reproduced as two separate timed steps (server
start, then terminal spawn) with captured stdout/stderr +
re-probe; no failure is declared at 5 s. Exit 0 when hc ends
up live, 1 when not. `--demo` /
`--no-auto-launch` skip the launch part. Review paths before
pasting publicly.

`--check` is the first thing to run when anything looks wrong. The
important lines:

```text
hc: hc connected (/run/user/1000/herdr-core/default.sock)   # live
hc: demo data (hc not found — start hc or set HC_SOCKET)    # demo + remedy
hc socket candidates tried:
  - /run/user/1000/herdr-core/default.sock — not found
next steps for a real terminal (not demo): …               # exact commands
events: demo (no subscription; TUI subscribes when live)
terminals (3):
  t1 claude — working (demo) (18 output lines)
mod: mods/example/mod.js (8 nodes, root=v_flex, kind=Static, timers=0)
```

Socket search order (first socket that answers wins; upstream
herdr-core's chosen path first, then labelled fallbacks for a
core started under a different environment):

1. `--socket <path>` / `socket` in settings
2. `$HC_SOCKET`
3. `socket` in `~/.config/herdr-core/config.toml`
   (`$XDG_CONFIG_HOME` wins)
4. Upstream chosen: `$XDG_RUNTIME_DIR/herdr-core/<session>.sock`,
   else `/run/user/<uid>/herdr-core/<session>.sock` when that
   dir exists, else
   `${XDG_STATE_HOME:-~/.local/state}/herdr-core/<session>/<session>.sock`
5. Fallbacks: the other runtime/state locations above,
   `$TMPDIR/herdr-core/<session>.sock` (Termux: `$PREFIX/tmp/...`)

Session name: `--session <name>`, else `session` in settings, else
`$HC_SESSION`, else `default`.

To verify against a real core end-to-end (creates one throwaway
terminal, asserts `hc connected`, cleans up):

```sh
scripts/test-real-hc.sh            # needs hc on PATH
```

v0.1.0 was verified against upstream `hc` 0.1.23: `--check` connected,
`terminal.read` output in the pane, `terminal.send` executed from the
focused pane, and live `events.subscribe` updates.

## Using the TUI

Layout, Zellij-style: a tab bar (top), one connected pane frame —
left sidebar (machine -> spaces -> all panes, like herdr-app:
`▾ local` / `  ▾ ~/p/herdr-rtui` / `    ◆ claude`; folded
rows keep their count plus the agent count when > 0
(`▸ ~/proj (12) ◆2`, ascii `@2`; expanded and zero-agent
rows show no agent suffix),
expanded rows drop it — they already list their panes —
one icon per line, the fold marker on machine/space lines and
the status icon on pane lines, color carrying machine/space
identity and aggregate status; terminal rows are name-first —
detail drops before the name truncates, hash-like names
shorten, and there is no `@machine` suffix because the
hierarchy line above already names the machine. The local
machine is synthesized and labelled `local` when hc lists no
machines; empty machines still show (folded count 0); terminals
whose record names no machine group under local, and the same
repo/dir on two machines is two spaces — space = machine + repo (exact root dir outside git), refs #553/#497, worktrees are `↳ branch` groups inside the repo space; fish label `~/p/herdr-rtui`, hover shows the full path; stable alphabetical inside a machine, never reordering on focus/status; `cd` at the prompt moves the pane (subdir/sibling worktree stays in the repo space, group follows), a foreground child's internal `cd` does not) and the terminal pane (full main height; **no mod
pane by default**, #195 — enabling a mod docks it in a new
right split by manifest `place`/`size`, or bottom/main/none)
sharing a border line, bordered mod panes sharing lines with each other and with
the frame (`├┤┬┴┼` junctions, title in the top border,
focused pane accent+bold, unfocused dim; the far-left and
far-right screen edges have no vertical border line — content
sits flush to the edge and borders belong to internal
dividers, which stay the resize handle) — and a
status/help bar (bottom). The tab bar shows real switchable
tabs (`╭ 1 main ╮` active, dim inactive; a tab showing a
split reads `main·Np` — e.g. `main·4p` for four panes;
there is no pane-count limit, and nothing is silently
hidden): many tabs window around the active tab with a `+N`
overflow marker (refs #646) — clicking `+N` opens the `≡`
menu, which lists every tab as a switch row (full name,
active marked, dead tabs named unavailable), so tabs past 9
stay reachable and the menu windows to the selection on
short terminals; every visible tab hovers its full name
with an honest route hint (`Alt+1..9` only, past 9 points
at the menu), the close `×` only sits in a cell the label
reserved for it (folded `10b·4p`, main identity and capped
labels get none — close via menu/`prefix+x` after
switching), the merged-row abnormal suffix
(share/read/scrollback) reserves its cells instead of
stamping over a label, and the `⚑` beside the active tab
works with click chrome off, narrow, or Shift+clicked.
Click a tab, or
`prefix+c` new stacked pane, focused-based, never a new tab (menu `+`/`≡` and mod `tab.new` always a real tab), `prefix+n` name focused thing (space/pane, refs #497), `prefix+N` name picker (space/pane/tab), `prefix+B` bookmark space dir (empty bookmark click/Enter spawns there, remove never kills), `prefix+,` rename current space,
cycle, `prefix+1`..`9` select, `prefix+x` removes the split
pane from the layout (the terminal keeps running in hc) else
closes the tab (unshared panes killed) — never the mod dock, and never the main anchor: `prefix+x` outside main's tree, menu remove-tab-only / close-tab, and the tab `×` on main all say `main tab stays` (in-tree `prefix+x` still removes a pane from main's layout). Renaming an ordinary tab to `main` is refused with a hint; a flagged/pinned tab may be named `main` and flags/unflags/persists as before.
Pane `×` and menu "close pane" kill the pane everywhere;
closing the focused pane lands on the previous remaining pane
in the same tab (next if none), the count drops, and no ghost
title stays in that tab (other layouts keep an unavailable
slot). An unavailable pane (gone slot, or attach refused —
`exit` cannot close it) shows a `×` at the right edge of its
sidebar row while selected or hovered; that `×`, menu
"close pane" (always enabled for it, even single-tab /
outside the active tree), and `prefix+x` each close/remove
that pane only, never the tab — a slot leaves every layout,
a live attach-refused terminal is killed everywhere, and
the status line says which happened (refs #638).
Provably-dead leaves (machine answering, pane absent) are
auto-pruned from main and ordinary tabs at startup and on
refresh (`pruned N unavailable` in the status line, persisted
layout written clean, an ordinary tab emptied by the prune is
removed); flagged layouts and pins keep their honest slot,
grouped under the owning layout in the sidebar, and the `≡`
menu row `?N unavailable · remove all` (shown only while slots
exist) clears every slot from every layout, pin tabs
included, in one action — kills nothing, a lone unavailable
pin stays. Stack cycling skips slots; an
offline/unlisted machine proves nothing, so its slots stay
(refs #754); `prefix+m` re-selecting the current mod (dock or
overlay) turns it off, and `(none — turn off mods)` turns off the
dock plus every open overlay, naming what turned off. A turned-off
mod does not run timers or hotkeys. If it is the persisted default
it returns on restart — the status line says so and names the
clear route (`Shift+S` on the none row). x on the last
tab with a mod docked says so in the status bar. Each
tab keeps its own selected terminal, input line, split and
focus. The right end shows a vivid green `●` when hc is live
(normal state stays quiet), `○ demo`, or `○ no hc` when no core
answered (abnormal state keeps its word; the status bar then
also says `demo: hc not found — start hc / set HC_SOCKET`). The
status bar leads with the mode pill — always `TYPE · <thing>` or
`COMMAND · <thing>` (refs #525 slice 1; first run reads exactly
`COMMAND · i or click pane to type`),
key hints only — the input line (prompt + text + cursor) is the last
row inside the terminal/output pane. A long shell prompt
(`user@host` plus a deep or versioned directory) is recognized and
shown in full with the cursor at its end when it fits leaving typing
room; on narrow panes it left-truncates (`…` plus the tail) so the
`$`/`#`, cursor, and typing room survive. Last-action feedback
jumps ahead of the hints/count so a narrow bar truncates
static text before feedback; then terminal count (`│3 terms`).
Normal earns no cells: hc connected (socket path), `events:
live`, and reload count `↻0` do not show — `--check` still
prints the full source incl. socket. Only what needs attention
shows: demo reason + remedy (`demo data …`, install hc / set
`hc_path` when no shell), events connecting/reconnecting, mod
error/warning, reload count once above 0 (`↻2`; ascii icons:
`reload:2`), and timer count. The bar is
compact by default with no toggle (space is expensive): the pill
background separates instead of a trailing pad, `·`/`│`
separators carry no padding, and the chrome icons sit adjacent
(` ≡   ◀  CM`: only menu + sidebar toggle, each a 3-cell touch target with gaps; help/refresh/mod picker are `≡` menu rows, keyboard unchanged) — freed cells go to the detail
segment. The tab bar brand is glyph-only `>_` while tabs exist;
the `>_ herdr-rtui` wordmark shows only in the no-tab state. Hide either
bar with `show_tab_bar` / `show_status_bar`, and the left
spaces/machines sidebar with `show_sidebar` (below) or
`Ctrl+B b` at runtime.

| Key / action | What it does |
| --- | --- |
| `i` / `Enter`, click pane | **TYPE** in the selected pane (COMMAND only): plain typing reaches the program unchanged. Start mode is COMMAND; first-run pill reads `COMMAND · i or click pane to type`. Prefix or click outside the pane returns to **COMMAND**; sidebar/picker/help/menu are COMMAND, each pane remembers its mode, navigation/close land COMMAND, spawn/picker landing in a pane lands TYPE, rename returns to the previous mode, unknown COMMAND keys hint and never leak. `mode_type`/`mode_command` are bindable; `"start_mode": "type"` is the pre-modal start escape hatch |
| `?` / `/` (COMMAND) | `?ask` opens the ask line (`:` is free, hints `?ask`; TYPE `?`/`:` untouched, user keys.json binding wins), `/commands` opens the agent-action commands picker (refs #526): Agent group first (`handover` real), rtui second (`split`/`name`/`help`), no `/space`, delegate/review omitted until real. Esc cancels (picker first), Up/Down picker selection (wrap; history when no picker), Tab completes/chips, Enter runs selected verb or chips `@`, click row runs/chips, wheel moves selection, fast-typed verb + Enter still works, returns to previous mode, pill `COMMAND · ask`/`COMMAND · commands`, no underline (colour/cursor only). Help home: `/help`, `prefix+?`, menu; plain `?` is ask not help. `@` picker groups Files/Agents/Spaces/Panes/Machines (fuzzy, max 8 rows, click works); chips show `label · agent · space` / `name · file · space` before Enter. `@file`, `@src/main.rs`, `@./`, `@../`, `@~/`, `@/abs`, `@.`/`@..`/`@~`, optional `:line`/`-end` range; path reference only, no content read/upload. The `?ask` overlay title names source → target before Enter (`?ask shell12 → ◆shell34·t9 · @ pick · Enter send`, updating on an `@agent` chip; no agent: `?ask shell12 → no agent in this space`). Ask delivery is labelled `[ask · shell12·t4 · ~/proj · human] …` (origin name + short pane id + space; dest stays in overlay + toast) to the space master (selected agent pane, else first agent in the shown space — no registry in this slice) or a picked `@agent`; no agent, unknown, or ambiguous `@` sends nothing and says so; the sent toast names both panes (`ask sent shell12 → shell34`). Agent detection (refs #533): known agent in title/foreground or behind a wrapper in the local process subtree; `knownAgents` custom names; plain/unknown never guessed, remote not scanned. `/handover` toggles agent writer (same as `prefix+o`); unknown verb hints the list. HANDOVER (refs #525): `prefix+o`/`/handover`/menu toggles agent writer, pill `HANDOVER · <agent>`, per-pane remembered, human typing/paste/program-mouse held never injected, click inside watch-only, hand-back `prefix+o` TYPE; ask is not takeover. Deferred agent request/consent, secret auto hand-back, summary capture, cross-machine hc enforcement, lock || `Tab` / `Shift-Tab` | Cycle focus in COMMAND; in TYPE, Tab/Shift-Tab/Up/Down go to the program; Smart Esc shell prompt Esc=COMMAND, program/full-screen/unknown Esc to program, pill shows rule. Start focus region is Pane when a terminal exists, Sidebar when none; start mode is COMMAND unless `start_mode: "type"` or `start_locked` |
| `Tab` / `Shift-Tab` | Cycle focus in COMMAND; in TYPE, Tab/Shift-Tab/Up/Down go to the program; Smart Esc shell prompt Esc=COMMAND, program/full-screen/unknown Esc to program, pill shows rule. Start focus region is Pane when a terminal exists, Sidebar when none; start mode is COMMAND unless `start_mode: "type"` or `start_locked` |
| `prefix+Tab` / `prefix+Shift+Tab`, `prefix+h/j/k/l`, `prefix+Esc`, `prefix+Enter` | Prefix enters COMMAND first: cycle focus, spatial focus, unfocus (COMMAND), TYPE in pane. Precedence: user keys.json > core > mod |
| `prefix+r` / `prefix+Ctrl+r` | Refresh now (any focus) / force full redraw |
| `prefix+z` | Zoom focused surface full-screen (toggle; terminal zoom shows only the focused terminal, not both split panes); tab/space switch exits; `prefix+Tab`/plain Tab (COMMAND) and `prefix+Esc`/Esc (from Mod) exit zoom instead of focusing an invisible pane, while `prefix+hjkl` switches the zoomed split pane in place (stays zoomed) |
| `prefix+Shift+s` | Stack all / Unstack toggle (refs #723, inspired by Zellij's stack): a stack is a node in the layout tree, so partial and multi-stack layouts (`Stack[agents] | Stack[logs]`) are normal, each stack with its own expanded pane. New tabs and main start as a root stack (`"stack_default": false` starts split); a restored tab keeps its saved tree, expanded panes, weights and restore tree (refs #645). `prefix+c` is focused-based and never a new tab: inside a stack the new pane joins that stack expanded + focused; on a plain pane that slot becomes a stack and the split stays; it inherits the origin terminal's current root dir (`hc run --cwd`; a live `cd` in the origin shell is tracked via hc foreground/root cwd, refs #497 — real tcsh/remote UNVERIFIED). Menu `+` / `≡` **new tab** and mod `tab.new` always create a real tab; the `≡` menu also has **new stacked pane** as the mouse path. `prefix+v`/`-` splits beside/below the whole focused stack. The toggle never spawns: partial/multi/split becomes one stack, all-stacked unstacks restoring the previous tree and weights, reconciling panes added/closed while stacked (born-stacked unstacks to a split column); icon filled/half/outline = all/partial/split, tooltip names **Stack all** / **Unstack**. One-line title rows for collapsed panes sit on top of each stack slot in stack order (`▸` + status icon/color/word + pane name/address, icon+name kept first at 60 cols), the stack's expanded pane below it; root all-stack icons merge into the tab row (refs #487; the `⚑` flag/pin sits beside the active tab label, refs #631). Click a title row to expand + enter TYPE; `prefix+j/k` cycles only the focused stack (wrap); `prefix+hjkl` moves between visible panes; typing goes only to the expanded, named pane in TYPE and the pill reads `TYPE · <target>` or `COMMAND · <target>`. Also in the `≡` menu and as the pane-header stack icon (`▦`/`▤`/`□`, ascii `S`/`s`/`o`); `stack_toggle` in keys.json remaps/disables it, `prefix+s` stays legacy settings. Unstack restores the previous tree and weights (added/closed panes reconciled, status says so); `prefix+z` zooms the focused pane full-screen and `z` again restores the tree exactly; the stack toggle while zoomed unzooms first, then toggles; closing a stack's expanded pane expands a neighbor in that stack, closing a stack down to one pane leaves that pane plain in the slot; closing the plain pane beside a stack leaves a root stack; focus always lands on a visible pane, never a collapsed title; a single-pane toggle just flips this tab's born-stacked flag (next `prefix+c` here); new tabs take `stack_default`. Many panes: each stack's title list caps at half its slot height, windowed around the selected pane with an honest `+N more` row, expanded pane keeps a usable minimum; collapsed panes are never resized to one row, and mouse selection/wheel never leaks into them. Persisted per layout/flagged tab (refs #645); main tab tree is session-only — flag the layout to keep it; older stacked tabs migrate to a root stack without losing panes or weights. Outer edges are borderless (left/right/bottom, space is expensive): no border line between the view and the status bar — that row is usable interior, separation is by background/pill; internal dividers stay |
| `prefix+f` | Float/unfloat the focused split pane (refs #667): the pane becomes a bordered window over the tiled area, siblings reflow to fill its slot, focus/typing stay with it; toggling again lands it back in its exact split slot and ratio (the tree is untouched while it floats, like stack/zoom). One float per tab; drag its title row to move, drag the bottom-right corner to resize, click it to focus; the rect is remembered in settings `float_pane_rect` and the next float reopens there (default: centered 60%). A single pane refuses honestly (split first), stack/zoom must be left first, and a second float in one tab is refused until the first lands. `float_toggle` in keys.json remaps/disables it. Session-only per tab (the float itself is not persisted across restart). UNVERIFIED: Android touch, macOS/Windows geometry |
| `prefix+Shift+p` | Flag the layout / pin the pane (refs #631/#394/#409). Multi-pane tab: **flag layout (N panes)** — name prompt first (prefilled suggestion, pre-selected; type the name, Enter flags, Esc cancels, empty flags nothing), then a copy of the whole split/stack tree + stack mode + selected pane lands in a named numbered tab on the left and switches to it (copy, not move: main stays free to follow selection); label is the typed name + auto `·Np` (`1 bronco·4p` active, folded `1b·4p` inactive, full name on hover), rename later via the name picker tab row. Already-flagged same layout (same tree + stack) switches to its tab, no prompt, no duplicate. Unflag on the flagged tab (same key/menu/`⚑`) removes the tab, panes keep running, lands on main. Flagged layouts persist in settings `layout_tabs` (`flagged: true`, with name/focus/stack/tree) and restore across restart; `Alt+<number>` returns. Single pane: pin/unpin the selected pane as its own tab, unchanged. Entry points: this key, the `≡` menu row, and the `⚑` beside the active tab label — always visible, focus or not; menu/hover wording names the target honestly (`flag layout (4 panes)` vs `pin pane as tab` vs `unflag layout (4 panes)`). Pins + flagged layouts left, then other tabs; main has no `main` label and no number and always reads full `t-id·host·pane` (for example `t81·local·shell`) immediately left of the fixed top-right icons (`▤ | - ↗ ×` beside the live/demo ball), focused or not — a longer identity grows leftward and never moves the icons, focus changes vividness only, narrow widths ellipsize the pane name first, and clicking the `t81` copies `local·t81` (refs #627; main has no close-tab `×` on the identity, close it via `prefix+x`/menu). Every tab fills in its host group colour. A focused pin (active tab + selected pane + Pane focus) reads full `host·pane×`; otherwise a pin folds to number+host initial+pane initial, no spaces, no `×` (`1lc`), muted host fill, full name on hover, status colour text when the pane needs you (blocked amber, error red); selecting another pane moves highlight to its tab, even from an unavailable pin. Also the `≡` menu row, the `⚑` beside the active tab label, and the pane-header `⚑` on the current/focused pane; `pin_toggle` / `pin.toggle` in keys.json remaps/disables it, plain typing is never stolen. Pins persist in `settings.json` `pinned_tabs` (rtui extension: `{machine, space, address, name}`) and restore as tabs at startup, across machines; restart lands the last active tab (`active` in `layout_tabs`, else main), duplicate pins/flagged layouts dedupe first-wins, a second ordinary `main`, a pin+flagged hybrid, or an empty-address pin is rejected with a status/`--check` notice, pins only in `pinned_tabs` merge in, and a dead single-pane tab lands on its unavailable slot while dead main reads `main·unavailable` (refs #645). Already-pinned switches to its tab, no duplicate. Unpin = close the tab (`prefix+Shift+p` on the pinned tab, focused tab `×`, or `prefix+x` with no split); the terminal keeps running in hc — killing a pane is separate. Machine offline / pane gone: the tab stays, pane area reads `machine·name — unavailable`, the pill reads `COMMAND · unavailable`, and typing is **not** delivered to any fallback pane (attach/draft/program keys blocked, draft kept with feedback); it reconnects by address when the pane returns and is never silently dropped |
| `prefix+Shift+d` | Debug overlay (DBG, refs #470): temporary panel over the pane — hc state/machine, socket (home masked as `~`), events state + reconnect count, last event + age, mod reloads/timers, last action, measured draws/s + frame ms (idle reads low, never a fake 60), version, terminal vs focused-pane size. Also the `≡` menu **debug overlay** row. Session-only, zero cells while closed; `"debug_overlay": true` in settings starts it on; `debug_overlay` in keys.json remaps/disables it. While open it captures keys (typing never reaches the pane); Esc, the same toggle, or click-outside closes. 60 cols: panel narrows, fps/version rows drop first, no truncation. Separate from `--debug` (no-TTY hc discovery trace). Demo/no-hc states are named in the panel with the next action |
| `Alt+1..9` | Switch tab by displayed number (refs #409): pins + flagged layouts first, then other tabs; main is unnumbered anchored right; focus lands in the pane in COMMAND. Pressing the active tab's number (or clicking the active tab) restores its layout when selection sits outside the tree (refs #639) — selection returns to the tab's remembered in-tree pane, first live tree pane if that is gone, status reads `tab 2 name·3p — layout restored`; selection already inside the tree is a no-op (`— already active`), main follows selection unchanged, a single-pane pin tab restores to its pinned pane. Saving/loading a flagged or ordinary layout tab likewise keeps its selection in-tree (remembered focus, else first live leaf; a stranded persisted selection is repaired on load), main exempt. Selecting another pane while on a pin tab (sidebar click/`j`/`k`, space/machine cycle, needs-you jump) lands on that pane's owning layout/flagged tab — layout shown, pane selected — or on main when no layout owns it (refs #642); never the first non-pin tab, and no other tab's saved selection is rewritten by the landing. `prefix+digit` does the same; tab cycle is `Alt+Left`/`Right` only by default (`prefix+n` names the focused thing, refs #497, `prefix+p` released; `tab.next`/`tab.prev` stay bindable in keys.json; pin == tab, no separate pin cycle) |
| `Alt+Down` / `Alt+Up` | Cycle the expanded stacked pane next/prev in tree order, wrapping, focus in the pane in COMMAND, status names stack position (refs #452). Intercepted only while the focused pane is inside a stack; plain pane, 1 pane, or zoomed: the chord reaches the program untouched (status names `no focused stack`). `stack.next`/`stack.prev` (or `stack_next`/`stack_prev`) in keys.json remap/disable it; binding the chord to `""` disables the default (consumed, not passed through) |
| `~` (COMMAND) / click space name / click branch name / `j`/`k` to branch + `Enter` | Space stack (refs #556) / branch stack (refs #768): the branch row is a door — hover turns it vivid with a tooltip naming the stack, click (or keyboard `Enter` on the branch) stacks that worktree's panes view-only exactly like the space-name click, never a git checkout; only the `↳` marker folds. Space stack: that space's live panes as one-line titles with one expanded (current pane, else last-used in the space, else first sidebar member), reusing stack geometry. View-only, not a tab/layout, nothing persisted; exit (`~` again, clicking a pane outside the space, or any tab press — active tab, `Alt+1..9`, `prefix+1..9`, PinTab chrome, `Alt+←`/`Alt+→` cycle) restores the exact previous tab + pane, even when the space click started on a pin tab; menu/mod new/close tab, pin/flag toggle, and space/machine cycle leave the stack at their landing, while a failed cycle, out-of-range tab press, or refused close/pin/flag keeps it (refs #644). Only the `▾`/`▸` icon folds (`h`/`l` stays); in TYPE `~` reaches the program. Members are sidebar order (repo space: all worktree groups); spawn/`cd` in joins, `cd` out/close leaves (expanded leaving lands on its neighbour). `Alt+Up`/`Alt+Down` and `prefix+j`/`k` cycle, title click expands + TYPE, `i`/Enter/click inside types only in the expanded pane, another space name stacks that space, double-click rename and empty-bookmark spawn preserved. 1-pane space: no title row; large space: half-height title cap + `+N more`. `prefix+c` spawns in the space's directory joining expanded (new pane expanded); explicit split beside/below (keys/menu/chrome/drag/picker/mod `pane.split`) while stacked is refused with feedback naming the `~` exit — the tab split tree is never silently mutated; zoom full-screens and returns to the space stack |
| `Alt+Right` / `Alt+Left` | Cycle tabs next/prev in display order (pins, other tabs, main far right), wrapping; each tab keeps its selected pane, focus lands in the pane in COMMAND, status names the tab (refs #452). Only 1 tab: the chord reaches the program untouched (shell word-jump keeps working). `tab.next`/`tab.prev` remap/disable |
| `Alt+Shift+Down` / `Alt+Shift+Up` | Cycle spaces next/prev within the current machine, wrapping; landing unfolds the space, selects its first terminal, leaves a pin tab when the target is outside it, focus in the pane in COMMAND, status names `machine·space` (refs #452). Only 1 space in the machine: the chord reaches the program untouched and status says so (`Alt+Shift+↓ → program (1 space)`; same hint for stack off/1 pane/zoomed, 1 tab, 1 machine). `Alt+PgDn`/`Alt+PgUp` are not built in — some terminals send only ESC for them — and reach the program as-is; plain PgUp/PgDn unchanged. `space.next`/`space.prev` remap/disable; sidebar `s` cycles the same way |
| `Alt+Shift+Right` / `Alt+Shift+Left` | Cycle machines next/prev in sidebar hierarchy order, wrapping, landing on that machine's first space (unfold machine+space, first terminal, leave pin tab, focus in pane, status `machine·space`). Machines with no terminals are skipped here (still reachable via `Alt+Shift+1..9` / `m`). Only 1 machine with spaces: chord reaches the program, status `Alt+Shift+→ → program (1 machine)`. New `machine.next`/`machine.prev` actions (underscore spellings too) remap/disable in keys.json and work via `herdr.run` |
| `Ctrl+j`, click needs-you strip | Jump to next blocked (needs-you) pane, wrapping (refs #398; no Alt chord since #452 follow-up — `Alt+Shift+Up/Down` is space now). The strip above the status bar shows only while someone is blocked (`! N needs you: names — Ctrl+j next · click`), reserving one row (pane shrinks, never overlaid); calm earns no cells. `Ctrl+j` is intercepted only while someone is blocked — otherwise it reaches the program untouched (newline). A keys.json `ctrl-j` binding or `""` disable wins and the strip stops claiming it; a user chord bound to `blocked.next` is named in the strip too; `blocked.next`/`blocked.prev` remain remappable actions with no Alt default. Guards for all Alt direction chords: Ctrl+g locked, help/picker/menu/modal open, mod Input focused, and prefix-pending all win — the chord does not switch; exact modifiers only (Ctrl/Super/Meta combos are never stolen). Empty/unreachable/no-hc states get one next-action line the same way (remedy + key), normal shows none. Focused divider glows heavy `┃` in space identity colour, zero geometry. Status/hover hints shorten the prefix to `^B` form (`^B?` help, `^B q` quit, `^G` unlock; non-Ctrl chords keep full label, guide/menu/help overlay keep `Ctrl+B` notation) |
| `Ctrl+g` | Locked toggle both ways (single chord, no prefix layer): only Ctrl+g is intercepted while locked; every other key incl. the prefix is delivered to the program via `terminal.keys`. Essential: cannot be remapped/disabled away; `prefix: "ctrl+g"` is refused as a conflict |
| `j` / `Down`, `k` / `Up` | Move in the sidebar: pane rows with news (working/blocked/error, read error/unavailable, renamed, selected) and branch rows are stops (refs #768); plain idle panes collapse into the `◆`/`○`/`!` counts on the space/branch row (icon alone = one, number from 2 up; ascii `@`/`o`/`!`) and are not stops — click the count (or `l` on the branch/space) to expand them in place, click again (or `h`) to re-collapse before folding, or `"sidebar_idle_panes": "show"` lists every pane row. On a branch row `Enter` stacks that worktree's panes (below), `h`/`l` folds it / expands its collapsed plain panes |
| `s` / click a space | Switch space (#110): its first terminal is selected; panes stay nested under machine -> space. Spaces group terminals by machine (record field or `machine/` address prefix, none = local) then repo (refs #553: a pane dir inside a git repository belongs to the repo space — identity is the git common dir, worktrees are `↳ branch` groups inside it, ascii `>`, panes shifted one level under their group; second clone = different space, submodule = its own; outside git, exact root dir, refs #497; root-process cwd, launch cwd until first observed; same repo/dir on another machine = different space; remote/unknown git state falls back to exact dir; no known dir = legacy record space / cwd folder / `main`); recent-first inside a machine, reordering on focus only; `s` cycles in sidebar order; `space.next`/`space.prev`/`space.select:<n>` in keys.json do the same. Clicking a space name enters that space's stack (refs #556, below) and unfolds it; only the `▾`/`▸` marker folds; hovering a space row shows its full path in the status hint |
| `h` / `l` (Sidebar), click `▾`/`▸` | Fold / unfold a space or machine (refs #311/#349): folded rows hide, the machine/space row keeps its count and its marker takes the worst (aggregate) status color inside (`icons: "ascii"` uses `v`/`>`). `h`/`l` act on the selected machine when one is selected, else the selected terminal's space, in Sidebar focus only (`prefix+h`/`l` stays spatial focus); the marker click toggles fold without switching/selecting. `j`/`k` skips folded terminals; switching to a folded space unfolds it and its machine, so selection is never hidden after a switch (the shown space also unfolds at startup). Dir-space folds are remembered per machine+dir in settings `folded_spaces` (refs #497); legacy no-dir folds are session-only. `"space_fold": "accordion"` (below) keeps only the active space expanded |
| `Alt+Shift+1..9`, `m` / click a machine | Switch machine (refs #409): `Alt+Shift+number` picks by sidebar order (local first, synthesized when hc lists none) and enters switch mode — `j`/`k`/Up/Down cycle only that machine's panes (wrap), `Enter` enters TYPE in the pane, `Esc` exits; some terminals/WMs eat Alt+Shift+number, so sidebar `m` cycles machines into the same mode (`m` again = next machine). Clicking a machine row selects it in COMMAND (clicking the selected expanded machine folds it, its marker folds without selecting); with a machine selected `h`/`l` fold/unfold it, `f` focuses it by folding every other machine (`f` again or `Esc` unfolds all), `y` copy its id, `i` enters TYPE (the old invite hint key is replaced; invite RPC remains unverified and unsent). Plain typing in TYPE is never stolen |
| `Enter` | In COMMAND, enter TYPE in the selected pane (machine/bookmark Enter spawns and lands TYPE) |
| typing (TYPE, live) | Raw keystrokes to the attached terminal, like a normal shell — shell history/completion, `vim`/`less` at their own cursor, Esc/`:q!` visible and working. Demo/fallback (attach unavailable, status bar says why): draft input row, `Enter` submits a line (`terminal.send`; demo echoes, labelled not sent) |
| `Ctrl+C` (TYPE, no selection) | Interrupt the program (raw ETX attached; `terminal.keys` ctrl+c fallback); with a selection, Ctrl+C copies instead |
| `Backspace`/`Delete`, `←`/`→`, `Home`/`End`, `Ctrl+A/E/U/K/W` (Pane) | The program's own editing keys when attached; draft-line editing in demo/fallback |
| `Ctrl+B ?` (`prefix+?`) | Keyboard-shortcut help overlay (#152): grouped keys (move/focus, prefix, terminal pane, resize/mouse) plus your own keys.json/mod bindings, naming the configured prefix; rows are dynamic — binding overrides, settings remap/disable, and `hotkeys: false` replace the default claim instead of contradicting it. Built in, works with no mod open; `Esc`/`q`/`?` or a click closes it without quitting, `j`/`k` scrolls. The prefix is the legacy-herdr prefix, configurable with `"prefix"` in settings.json (default `ctrl+b`) |
| `Ctrl+B m` (`prefix+m`) / click docked mod title | With pinned mods configured, `prefix+m` toggles the first pinned dock and the picker lives in the `≡` menu (refs #557, see pinned mods below); otherwise mod picker (#175/#195): modal overlay listing a `(none — close mod)` row first, then bundled (mods next to the binary) + installed (rtui home) mods grouped, current marked `●`; type to filter, `j`/`k` (filter empty) or arrows move, `Enter`/click opens the mod without restart: overlay-declaring mods (`overlay:{...}`, e.g. braille-clock — renamed from example-clock, old name still works as an alias in picker search, `--mod`, and settings) float as overlays (#192), other mods dock by manifest `place`/`size` (right split at `size` columns by default; `bottom`/`left`/`top` dock on that side, `main` replaces the main area for layout presets, `none` shows no pane). Choosing None or re-selecting the current dock mod closes the dock and restores the full-width terminal; open overlay windows stay. Opening a non-focusable mod does not steal typing; a focusable mod takes Focus=Mod. `prefix+h`/`l` moves terminal ↔ right dock. `Esc` cancels, `Shift+S` saves highlighted mod as settings default (on None: clears the saved default). Opening is session-only otherwise; load failure keeps the old mod and shows the error. Never lists cwd mods (#120) or herdr-app home mods (#132 import-only); installed shadows bundled by name |
| `Ctrl+B d` (`prefix+d`) / click dir/project badge | Open the dir/project mod for the focused pane's directory (refs #576/#582). Claimed only while a badge matches (or settings `dir_mods` are configured); with no badge the key is unclaimed and mod hotkeys may use it. Settings match: longest dir wins. Project match: nearest `.herdr-mods/` wins, the `"primary": true` mod badges (refs #598; else first by name), others in the `≡` menu; first open asks trust. Badge only, never auto-open. Bind `dir_mod` in keys.json to move it |
| `Ctrl+B L` (`prefix+shift+l`) | Switch layout (#194/#195): cycles the six bundled presets + rtui-home `layouts/*.json` (`main` first, then alphabetical, wrapping; rtui-home shadows a preset of the same name), applying the root theme/colors and switching to the referenced mod docked by its manifest `place`/`size` without restart — layout presets are `place: main` and fill the main area, a layout referencing a `place: right` mod opens its right dock, and a layout with no referenced mod is look-only (the current dock is left as-is). Session-only — settings.json is never rewritten, restart/reload returns to the settings layout/mod. Load failure (broken layout JSON, missing/broken mod) keeps the old layout/mod/dock/palette and reports in the status bar. `prefix+l` stays spatial focus-right (#163); plain Ctrl+L stays with the program. Upstream parity: `layout.switch` in your keys.json (e.g. upstream's `ctrl-shift-l`) does the same, `layout.switch:<name>` / `{command:"layout.switch",args:{name:"board"}}` switches to a named layout; hr ships no chord defaults. Never reads cwd layouts or the herdr-app home (#120/#132) |
| `Ctrl+B b` (`prefix+b`) | Hide/show the left machine/space/pane sidebar; the terminal pane takes the full width. Built in, keys.json/mod bindings still win, `hotkeys` remap/disable applies. Focus never stays on the hidden sidebar (Tab/Esc skip it) |
| `Esc` (Mod) | Back to the sidebar; Esc never quits — in the sidebar it clears machine focus / active space; in TYPE Smart Esc: shell prompt Esc=COMMAND, vim/less/unknown Esc to program (pill shows rule; tcsh vi-mode/ssh/agent can fool detection), `prefix+Esc` always backs out |
| `r` | Refresh snapshot + mod data |
| `Esc` (sidebar) | Clear machine focus (unfold all machines) and the active space; never quits (#151) |
| `Ctrl+B` then `q` (`prefix+q`) | Quit (built-in essential, any focus; configured prefix honored, cannot be remapped/disabled/overridden away). Plain `q`, `Esc`, and `Ctrl+C` without a selection do not quit (#151) |
| Mouse click | Coloured chrome symbols are clickable (no brackets, refs #301): tab `+` new tab (right after the brand) and `×` close tab, merged-row (single/root-stack) or pane-header `▦`/`▤`/`□` Stack all / Unstack, `\|` split beside, `-` split below, `↗` maximize, `×` close pane (splits/zoom/close act on the clicked pane; split is never dimmed just because panes already exist — only an honest size/tree refusal dims it, with the reason on hover), the pane-id stays visible (merged single/stack: as the `t81` in the main identity `t81·local·shell` immediately left of the fixed icon cluster, no standalone center id; split/zoom: first at the header's left-top, `t1 claude ●`; remote `box/t3` shows `t3`; click copies full `host·pane-id` via OSC 52 without selecting or stealing focus, hover names it), mod-header `◆` picker / `×` close mod, status-bar only `≡` menu (`prefix+=`; quit, help, refresh, mod picker live there, keyboard unchanged) and `◀`/`▶` sidebar toggle, each a 3-cell touch target with a gap, the CM slot opens the menu, and a mod badge (`setBadge`, refs #355) left of the cluster opens/focuses its owning mod. Chrome icons rest dim; hover is X-style (refs #486): vivid colour (`×` red on hover only), halo into the existing padding cells, heavier glyph where font-safe (`×`→`✕`, `-`→`━`, `|`→`┃`, `+`→`✚`, `≡`→`☰`; `"icons": "ascii"` keeps colour + halo only), press brighter than hover, disabled dim with the honest reason. Animation is A+C stepped (refs #486): touch vivid+halo, lift heavier glyph + ring above/below, one ripple ring on click, then the dwell tooltip — no bounce/wiggle/spin, smooth scaling is not claimed, and `"motion": false` jumps to the lifted state with no ripple. After a short hover dwell (~350 ms, sweeping never flickers it) a floating tooltip next to the icon shows it at ~3x over `label · shortcut`, clamped inside the frame (right-edge `×` and the status bar included), overlay only — layout never shifts, typing is never stolen, and it is stable under a 1-cell drift: the hover zone around a 1-cell icon is wider (the cells beside/above/below it, nearest icon wins) while click/press stays exactly 1 cell so the gap between neighbouring icons can never mis-click, the tooltip box itself is hoverable (drifting onto it keeps it, clicks on it never click through to the pane/program), and leaving icon+box starts a ~300 ms grace before hover/tooltip clear (re-entering the same icon inside the grace restores the tooltip with no new dwell; a different icon switches with its own dwell; click still dismisses until re-hover). The tooltip label drops a trailing parenthetical the status hint already carries (e.g. `close pane · kills everywhere`); the long form stays in the status hint. Real x3 pixels need a kitty-graphics terminal with `"mod_graphics": true` (same resvg + virtual-placement path as mod `svg()`, refs #465/#456); other terminals show the heavier glyph + halo in the same tooltip box, honestly not x3. The status-bar hint names the action + shortcut until the tooltip appears, then the tooltip is the one hint source (never both). Clicking a disabled symbol says why. `"click_bar": "compact"` (automatic under 80 columns, so at 60 refresh lives in the `≡` menu and merged-row zoom still fits; split headers drop zoom when compact; the mod badge stays) or `"off"` (keyboard only; legacy tab/sidebar/pane focus clicks stay; the mod badge stays visible, not clickable), or `--click-bar full\|compact\|off`; `"icons": "ascii"` swaps every glyph (`S x ^ < > M =`). Every mouse action has a keyboard route. Otherwise: focus the clicked pane; sidebar click also selects that terminal; zoomed sidebar title click focuses Sidebar; **status-bar click cycles focus** (route out of full-screen programs when an outer multiplexer eats the prefix); mod buttons (`refresh`, `close`, `quit`, `.on_click`) still click. In an attached pane, program mouse reporting is forwarded and wheel scrolls scrollback when the program did not claim the mouse; Shift+drag is local selection. Wheel over the sidebar scrolls the machine/space/pane rows (3 lines per notch, selection/focus unchanged; the tree top-right shows `↑`/`↓` for the directions still available, ascii `^`/`v`; any selection change — `j`/`k`, click, `s` — returns the window to the selected row) (refs #311, wheel part of #104). Wheel over a mod `flowchart()` graph pans it (Shift+wheel sideways), drag pans both axes, double-click empty graph resets to the selection; wheel over a mod wheel area (`wheel_up`/`wheel_down`, e.g. causal-graph's step list) dispatches that mod action only (refs #774) |
| Mouse right-click | Context menu for the thing under the pointer (refs #780), anchored at the pointer, edge flip/clamp, no overflow at 60/80/100, short terminals window like the `≡` menu: pane header/sidebar row/body (TYPE in pane, split beside/below, new stacked pane, maximize/unmaximize, stack/unstack, copy pane id, share pane, close pane with kills-everywhere hint), tab (switch, flag/unflag, remove tab only, close tab, new tab), space row (open, stack view, rename, bookmark/remove), mod dock (close mod, mod picker), empty/status (general menu minus quit). Open/cancel changes no selection/mode/focus/layout; chosen row acts on the clicked target; hover/wheel/`j`/`k`/arrows+Enter/left-click row, Esc/outside left-click cancels, right-click other target retargets, same target closes; disabled rows dim with reason. Program keeps right-click in TYPE body with mouse reporting (forwarded, no menu); pane menu via header/sidebar row, or body in COMMAND / TYPE without mouse reporting; Shift+right local where the terminal delivers it (UNVERIFIED per terminal). Locked/HANDOVER/guest/open modal wins. No paste-on-right, middle button, or mod `on_right_click` in v1 |
| Mouse left-drag | Dragging an internal pane divider (including beside a stack node) (hover: vivid line + status hint, 1-cell grab tolerance) resizes only the two neighbouring panes live, clamped at 8x4 with feedback naming the limit, never collapsing a pane and never stealing focus/typing/selection; weights persist with the layout/flagged tab across restart (main tab tree is session-only, as before), the divider beside a stack resizes its slot (refs #723), keyboard resize is slice 2 still in #300. Elsewhere: select text clamped to the pane the drag started in — highlight and copied text never cross into a neighboring split pane, sidebar, or mod dock; copies on release (OSC 52), soft-wrapped lines as the original single line. **Shift+drag** (Shift held at press, mode latches for that drag) selects across split panes on purpose: bounds span the terminal output area only (sidebar/mod dock/tab/status excluded), copy takes pane-interior cells only — internal border columns and pane title rows are dropped, same-row pane segments join with one space. Where the terminal intercepts Shift+drag itself, its native selection (borders included) happens and rtui never sees the events |
| Mouse drag separator | Drag the sidebar/main border to resize the sidebar (16 cells minimum, at most half the frame width, leaving the main pane at least 20 cells when the frame allows); drag the mod dock separator to resize the dock. One cell of grab tolerance; release saves to settings.json (`sidebar_width` / per-mod `mod_sizes`) |
| `[` / `]` | Narrow / widen the sidebar by 2 cells (saved) |
| `{` / `}` | Shrink / grow the mod dock by 2 columns (right/left dock, clamped 16–80) or 1 row (bottom/top, 5–30); saved per mod in `mod_sizes` (dragging the separator works too). With no mod docked they hint how to open one. Narrow handling: a side dock shrinks so the terminal keeps 40 columns; only when even a 24-column dock would squeeze it does the dock fall back to the bottom (12 rows) until the frame widens; resizing that fallback saves the height, and widening re-clamps it into the side range |
| `Ctrl+B` then `c` | New stacked pane, focused-based, never a new tab (refs #723): live spawns a shell terminal joining the focused stack expanded + focused (plain pane becomes a stack); menu `+`/`≡` new tab is the real-tab path; demo adds a labelled demo pane |
| `Ctrl+B` then `n` | Name the focused thing (refs #497, display label only, identity never changes, nothing is created): sidebar space row (click it, or `s` to switch to it) renames the space label — stored per machine+dir in settings `space_names`, shown instead of the fish label, hover still full path, empty clears back to fish, fold/recent/cd unchanged; pane focus or sidebar pane row renames the pane (`rtui.name` hc label, empty clears). `prefix+Shift+N` opens the name picker (space/pane/tab rows with current names, arrows + Enter, Esc cancels) including tab/layout rename (persisted in settings `layout_tabs` with name/focus/stack/split tree; gone pane = unavailable slot remove-only; close tab kills unshared, shared survives, mouse warns multi/busy Cancel default, hotkey direct, pane × kills everywhere, remove-tab-only keeps panes; prefix+a add existing/new pane picker, prefix+Shift+M move-to-tab picker move-only; drag sidebar pane edge-split/centre-swap/tab-move ghost Esc cancel; closing an inactive tab ×/warn-confirm keeps active tab/selection/focus, move/drag targets exclude pin tabs (drop on a pin refuses honestly, drag edge onto a pin-owned pane refuses before switching), moving a pinned pane out leaves the pin enterable, move-to-new-tab lands on the new tab even if a flagged tab shares the pane, moving the last pane out leaves no empty tab, main/pin stay (refs #643)); main tab stays anchored and keeps its name, renaming an ordinary tab to `main` is refused with a hint (flagged/pin tabs may use it), and Mod focus / a selected machine row show an honest hint for `prefix+n` instead of a fake rename. `space_new` still remaps/disables in keys.json. Spawn paths (`prefix+c`/splits/new tab/menu/sidebar machine-row Enter/`herdr.run`) from a cross-machine pane stay on that machine (`hc run --on`, origin's current root dir, that machine's shell, no silent local fallback, failures name the machine) — verified two real hc cores (refs #461), real second physical machine/ssh/Tailscale UNVERIFIED |
| `Ctrl+B` then `,` | Rename current space inline (refs #497; also double-click the sidebar space name, or `≡` menu; `prefix+n` on the space row is the same editor): type, Enter commits, Esc keeps the old name, click commits, empty clears a dir space's custom label back to the fish label. Legacy no-dir spaces keep legacy grouping (record space, else cwd folder, else `main`) and rename via labels as before |
| `Ctrl+B` then `v` / `-` | Split vertical (beside) / horizontal (below) into the tab's split tree (no pane limit; same-axis splits reuse the parent, other-axis splits nest): new terminal focused, every pane stays visible; click any pane or `prefix+hjkl` to focus it. Tab label `·Np` while split (e.g. `main·4p`); a split that would leave a pane under 8x4 cells is refused before anything spawns. `Ctrl+B x` removes the focused pane from the layout (terminal keeps running) and collapses its parent, landing on the neighbour; pane `×` / menu "close pane" instead kills the pane everywhere and lands on the previous remaining pane in the same tab. Selecting a terminal outside the tree shows it alone — typing target always visible; splitting that pane (keys, chrome `|`/`-`, menu, drag edge, pane picker, mod `pane.split`) follows it to its own tab — switching to the tab/layout that owns it, or a new tab named for the pane (e.g. `t92·2p`) — with the previous tab's tree and focus preserved exactly, layout tree kept, and only the 8x4 size refusal (and space-stack view-only) still refusing before anything spawns (refs #630), status pill names it in every state (host-colour dot in pane focus, `Sidebar t1`, `Locked t2`, `Overlay t3`, `Prefix… t3`, `Zoom t3`, `Stack t3`) |
| `Ctrl+C` / `y` (selection) | Copy the current selection again |
| `Esc` (selection) | Clear the selection |

When live, a background `events.subscribe` subscription refreshes the
sidebar and mods automatically on relevant changes (terminal created /
finished / status changed / …), with reconnect backoff. The sidebar
selection is preserved by terminal address across refreshes. Demo mode
never subscribes and says so.

Edit the mod file while the TUI runs — it hot-reloads on save (files
the mod imports are watched too). On error the last good tree stays on
screen and the status bar shows the error.

## Configuration

rtui reads config from its own home, using the same file names and
format as herdr-app. The herdr-app home is an import source only
(#132): its settings/keys/themes/layouts/mods are never layered or
read automatically — copy them into the rtui home to use them.
`--check` notes app `settings.json`/`keys.json` as
`importable (not read): … — copy into … to use`. Two homes, same
file names and format:

| Home | Location | Purpose |
| --- | --- | --- |
| herdr-app home | `$HERDR_APP_HOME`, else `$XDG_CONFIG_HOME/herdr-app`, else `~/.config/herdr-app` | Import source only — never read automatically; copy into rtui home to use |
| rtui home | `$HERDR_RTUI_HOME`, else `$XDG_CONFIG_HOME/herdr-rtui`, else `~/.config/herdr-rtui` | rtui config home — settings/keys/themes/layouts/mods read from here |

On Windows, `~` is `%USERPROFILE%`; the `.config` layout is the same.

Precedence, per key (highest first):

1. CLI flags (`--theme`, `--session`, `--socket`, `--mod`, …)
2. `--config <file>` settings file
3. rtui home `settings.json` / `keys.json`
4. Built-in defaults

`--app-home <path>` relocates the herdr-app import source (never layered/read automatically); `--no-config`
ignores all config files.

Preview (refs #193): with `HERDR_RTUI_SEMANTIC_ADAPTER=1`, mods load
through the vendored herdr-shell semantic seam and the Ratatui adapter
instead of the compat loader. Only the `div`/`v_flex`/`h_flex`/text/
`Button` subset with a closed style-prop set is supported —
`example-counter` is the verified mod — and the variable applies to
every mod load with no compat fallback, so unsupported mods/APIs error
explicitly and unrelated mods can fail to load while it is set; unset
it to revert. HerdrData refresh, timers, hotkeys, and host effects are
not wired on that path yet; adapter warnings surface in the status
line when width allows.

Missing or malformed files are reported in
`--check` and that layer falls back — config problems never crash the
TUI, and demo mode is unaffected.

In COMMAND, `/config` opens the Settings|Keys hub (refs #636; also
in the `/` picker rtui group after split/name/help, exact verb wins,
TYPE `/` untouched, a user keys.json binding still wins). Tab
switches page, typing filters, Up/Down+j/k move, wheel/click work,
Esc/q closes restoring previous focus/mode, typing never leaks to
the pane. Settings rows show effective value + source
(settings/default/CLI; CLI-overridden says CLI wins this run).
Left/Right/Enter cycles a safe scalar — theme, appearance, icons,
motion, which_key, stack_default, space_fold, sidebar_idle_panes, click_bar,
border_style, padding, sidebar_width, show_sidebar, show_tab_bar,
show_status_bar, debug_overlay, project_mods — saving through the
same settings write-back (unknown keys preserved, missing file
created) and applying live through the `prefix+Shift+r` reload
path. `start_mode` saves labelled restart-to-apply. Complex keys
(colors, pinned_mods, dir_mods, space_colors, agent_colors,
hotkeys, knownAgents) are read-only `edit settings.json`;
`prefix` is set in the web Config Global tab
(press-to-capture) or directly `/config prefix ctrl+a`
(plain keys and `ctrl+g` refused by name).
`--no-config` is read-only with the reason; an invalid/non-object
settings.json is shown and never clobbered. Direct form:
`/config theme paper` sets + saves + applies live
(`theme=paper · saved`); invalid value or unknown key saves
nothing and hints allowed values / closest keys; `/config theme`
opens the panel at that row; Tab completes key names. The Keys
page is read-only: the effective binding table (Prefix core / user
scopes / mod / Alt / Locked, chord -> action · source, shadowed/
disabled/unknown honest), filter by chord/action/scope, title
names keys.json — edit keys.json by hand; editable keys are a
later slice. No `/setting`/`/settings` aliases.

Files in the rtui home (same layout in the app home, as import source):

```text
settings.json        theme, colors, mod, session, keys below
keys.json            scoped chord -> command bindings
themes/<name>.json   custom theme {background, foreground, selection, ansi, colors}
layouts/<name>.json  layout; rtui reads root theme/colors + referenced mods
mods/<name>/main.js  a mod (+ mod.json manifest: place, size, focusable, ...)
```

### settings.json keys

Applied by rtui. Keys follow the herdr-app pattern
(snake_case in `settings.json`, `colors` token map, scoped
`keys.json`, `themes/` + `layouts/` + `mods/<name>/` dirs).
Keys marked **rtui extension** are not herdr-app settings;
they live in the same file/format so one config home works
for both, and herdr-app ignores keys it does not know.

| Key | Meaning |
| --- | --- |
| `theme` | Preset name (`graphite`, `ink`, `moss`, `paper`), `themes/<name>.json`, or `{light, dark}` pair |
| `appearance` | `system` / `light` / `dark` — picks from a `{light, dark}` theme pair (`system` is not probed from the OS yet: anything but `light` picks the dark half) |
| `colors` | Token → `#rrggbb` overrides (`accent`, `background`, `foreground`, `chrome`, `selection`, `border`, `dim`, …); merged per token across layers. Invalid values (named colors, wrong length, non-ASCII) are reported in `--check` (nonzero exit) and ignored — config problems never crash the TUI |
| `layout` (rtui extension) | Named layout; its root theme/colors cascade over settings |
| `mod` (rtui extension) | Default mod: discovered mod name or a path; docked at startup by its manifest `place`/`size`. Without it (and without `--mod`) no mod pane shows; a merely discovered installed mod does not auto-open |
| `session` (rtui extension) | hc session name |
| `socket` (rtui extension) | hc socket path |
| `sidebar_width` (rtui extension) | Sidebar width in cells (clamped 16–60 in settings, default 17, was 22 — a saved value still wins, resize or remove it for the new default; on screen also at most half the frame width); dragging the separator or `[` / `]` rewrites this key in the rtui-home settings.json (or the `--config` file), preserving other keys; under `--no-config` resize is session-only and the status bar says so |
| `mod_sizes` (rtui extension) | Per-mod dock size in cells, e.g. `{"braille-clock": 36}`: written by `{`/`}`/drag resize, wins over that mod's manifest `size` only. Manifest `size` over 100 is read as upstream pixels (~10px per cell) |
| `pinned_mods` (rtui extension) | Pinned mod buttons (refs #557): array of mod names/paths or `{mod, icon, ascii, label, show}`; cap 4 shown, overflow named in the `≡` menu; `--pinned-mod` adds more. See pinned mods below |
| `dir_mods` (rtui extension) | Dir mods (refs #576): array of `{dir, mod}`, e.g. `[{"dir":"~/work/app","mod":"files"}]`. When the focused local pane's root cwd is `dir` or a subdir, one badge shows in the status bar (longest dir wins, other matches named in the `≡` menu); click or `prefix+d` opens the mod. Badge only — never auto-opens, no mod code runs until you open it. `dir` must be absolute or `~/...` (relative refused, reported in `--check`); local machine only; a missing mod badges with `!` and `--check` reports it. See dir mods below |
| `project_mods` (rtui extension) | Project mods (refs #582), `true` (default) / `false`: discover `<project>/.herdr-mods/<name>/mod.json` + `mod.js` by walking up from the focused local pane's cwd (nearest `.herdr-mods/` wins, subdirs inherit, walk stops at `$HOME`). Badge only — no mod code runs on cd/badge/hover/`--check`; first open asks trust (mods are not sandboxed), allow remembers project dir + whole-directory content hash in the rtui home, any file change asks again, deny is remembered and quiet, revoke in the `≡` menu. A project mod with `"primary": true` in `mod.json` wins the badge over name order (refs #598). Settings `dir_mods` wins the badge; name collisions label `(project)`; symlink escapes and malformed manifests are refused with a warning badge. `false` disables discovery entirely. See project mods below |
| `main_split` (legacy, ignored) | Pre-#195 top-strip percent. `0` matches the new no-mod default; any saved value is reported ignored in `--check` and never reinterpreted as a dock size — remove it; dock sizes live in `mod_sizes` |
| `border_style` (rtui extension) | Pane border lines, Zellij-style: `rounded` (default, `╭─╮│╰─╯`), `plain`, `heavy`, `double`, or `none`; CLI `--border-style` wins; invalid values are reported in `--check` and fall back to `rounded`. Title sits in the top border; focused pane is accent+bold, unfocused dim. Colors: `colors.border` / `colors.border_focus` (rtui extension token; focus defaults to `accent`) |
| `icons` (rtui extension) | Chrome status symbols: `unicode` (default, `● ○ ! ✓ × ?`, agent pane `◆` in sidebar/stack title list) or `ascii` (`* o ! + x ?`, agent pane `@`) for fonts without the shapes; CLI `--icons` wins; invalid values are reported in `--check` and fall back to `unicode`. Plain-pane colors are semantic (green live/working/done, amber blocked, red error, dim idle/demo/unknown); an agent `◆`/`@` instead carries that agent's identity hue (see `agent_colors`), status shown by the word + vivid working / dim idle, with amber blocked and red error overriding identity. When an agent reaches into another pane (hc `reach_events`; older cores show nothing), the target row shows `◎` reading / `◉` co-working in the actor's colour — ring is your pane, centre is the agent, hollow looking in, filled inside (ascii `o`/`*`; unknown actor grey, pill `? ◎ …`). The status bar pill names who → where with +N for more reaches, toasts fire on start/op-change/end only, focus/TYPE never move, and blocked amber still wins. Attribution is self-reported caller: awareness, not security. Agents reach in one command, no socket/session discovery: `herdr-rtui reach read <pane>` (◎), `herdr-rtui reach send <pane> <text...>` sends + waits for the turn + prints the screen back (◉), `herdr-rtui reach keys <pane> enter`; stay in the read → send → read loop on the same pane address instead of attaching. Caller passes through from `$HC_TERMINAL_ID` in-pane; absent = unknown `? ◎`. Shape always differs, never color alone, and the status word joins icon+color where there is room (sidebar rows only for working/blocked — live/idle/done/error/unknown are icon+color only there; pane title and wide status bar keep the word) |
| `motion` (rtui extension) | One-icon motion (refs #450), `true` (default) / `false`: motion lives in the existing status cell, zero extra space — a working plain pane's icon spins (braille, `-\|/` ascii; a working agent keeps `◆` in its identity colour), a blocked (needs-you) `!`/`◆` pulses bold/dim and its machine/space fold marker + needs-you strip pulse with it (marker pulses only when something inside is blocked), idle/done/error stay still. 8 fps wake only while a working/blocked pane exists; idle-only pauses (no motion wake). `--snapshot` always draws the resting frame, so snapshots stay deterministic. `"motion": false` keeps every icon still; non-boolean values are reported in `--check` and fall back to `true` |
| `pane_graphics` (rtui extension) | Kitty graphics in the attached pane (refs #456), `true` (default) / `false`: rtui probes the outer terminal once at startup and answers the program's kitty query only when the outer terminal answers kitty itself; images are re-emitted as unicode-placeholder cells in the pane grid, so scroll/resize/split/stack clip them like text and pane switch deletes them. Attached (selected) pane only — non-selected split panes are polling and show no image, nothing replays from before attach. The outer terminal needs kitty graphics with unicode placeholders; that feature is not reliably detectable (some terminals never advertise it), so a kitty terminal without placeholders shows blank reserved rows instead of the image. Direct transmission only (`t=d`; file/shared-memory/temp-file refused with an error reply), per-image/total/count caps with eviction, image ids remapped so a pane program cannot delete or replace images it does not own, sixel/iTerm2 not yet, programs emitting their own placeholder placements (`U=1`) unsupported this slice, mouse-selection copy over an image includes placeholder characters. No kitty outer (or `"pane_graphics": false`): the query is never answered, programs fall back themselves, and the image rows stay reserved blank. Non-boolean values are reported in `--check` and fall back to `true` |
| `mod_graphics` (rtui extension) | Mod `svg(path)` / `image(path)` as real pixels in kitty terminals (refs #465), `true` (default) / `false`: `svg` is a theme-tinted icon mask (inherits text color), `image("chart.svg")` keeps source colors, rasterized at the reserved capped cells (32x6 max, same reservation as glyph fallback ◆/▦, no layout jump) and painted as placeholder cells in dock + overlay. Assets resolve against the mod root (`..`/absolute refused, missing file named in place), external SVG references/`data:` refused, scripts never run, `<text>` renders in the system sans font (host loads system fonts once; no usable font = `<text>` renders nothing, keep a text-to-path/mod `text()` fallback for must-not-vanish labels; `<!--hr-font-text-->`/`<!--hr-font-fallback-->` marker layers let a mod ship both and the host keeps one by font availability), PNG/JPEG `image()` stays glyph for now, caps svg 2 MiB / 32 live / 16 MiB cache with glyph fallback over cap. `--check`/`--snapshot`/demo never rasterize or upload. Non-boolean reported in `--check`, falls back to `true` |
| `paint_graphics` (rtui extension) | Canvas/`paint_path` backend (refs #513): `"auto"` (default) = kitty true pixels when the outer terminal answered the kitty probe and `mod_graphics` is on, braille otherwise; `"kitty"` = canvas pixels whenever the probe answered, even with `mod_graphics: false` (`svg`/`image` still follow `mod_graphics`, pane images still follow `pane_graphics`); `"braille"` = never kitty for canvas. Same allocated cells in both backends, no layout jump; first frame and the frame after a resize are braille while the canvas rect is recorded, then pixels at exactly that rect. Caps 80x40 cells / 8 live canvas uploads, over cap stays braille. Demo/snapshot/check never upload. Invalid values are reported in `--check` and fall back to `"auto"` |
| `stack_default` (rtui extension) | New-tab starting shape, `true` (default, root stack) / `false` (split) (refs #723/#645): `prefix+c` always adds a stacked pane focused-based in the same tab; the layout tree persists in `layout_tabs`, so restart keeps each tab's partial/multi-stack layout and lands the last active tab. A legacy `layout_tabs` row without `stack` takes this default. Non-boolean values are reported in `--check` and fall back to `true` |
| `which_key` / `which_key_delay_ms` (rtui extension) | After pressing the prefix and pausing (default 800 ms), a which-key menu lists the next keys from your effective bindings (remaps/disables honored); press a key to run it, Esc cancels. Fast typists never see it. `which_key: false` disables |
| `space_color` / `space_colors` (rtui extension) | Per-machine/space identity color: `space_color: "auto"` (default) gives each machine and each machine+space a deterministic hue from a curated palette (same machine/space, same color, every session; the same space name on two machines differs); `"off"` disables both. `space_colors: {"api": "#rrggbb"}` overrides per space name, `{"build-box/api": "#rrggbb"}` per machine+space (qualified wins). Applied to space name, active tab fill, focused border, mode pill, brand — hue only, geometry never moves; state symbols keep their state colors. CLI `--space-color auto\|off` wins; invalid values fall back to `auto` with a `--check` error |
| `agent_colors` (rtui extension) | Per-agent identity colour (refs #592): each agent pane's `◆` (ascii `@`) gets its own hue from a curated 8-colour palette (teal/blue/violet/pink/green/cyan/indigo/lime; no red/amber — reserved), deterministic per agent pane and least-used first so two live agents do not collide while a hue is free; same pane, same colour every session. Status moves off hue: the status word + vivid (live/working/done) / dim (idle/unknown) identity colour, and blocked overrides in amber pulsing `◆` (respects `"motion": false`), error in red. A known helper — an agent in an agent-made worktree (provenance marker) in a repo space with a master agent in the main worktree group — gets a dimmer variant of the master's hue (same family, lightness/saturation step in dark and light; idle adds dim on top) and consumes no palette hue; multiple helpers of one master share the dim family colour, the label tells them apart. Unknown provenance, human-made worktree, non-git space, or no master present keeps its own colour; a family is never guessed. Override per agent name: `"agent_colors": {"claude": "violet"}` (hue name or `#rrggbb`, matched case-insensitively against the detected agent program, then the pane label; an override wins even if two agents share it). Colour is never alone — `◆`/`@` shape, label and status word carry the meaning in ascii mode and light themes (light variants of each hue). Invalid entries are reported in `--check` and skipped |
| `space_fold` (rtui extension) | Sidebar space folding: `"manual"` (default) folds only on marker click or `h`/`l` (space-name click enters the space stack, refs #556); `"accordion"` keeps only the active space expanded — switching space (`s`, click, `space.next`/`prev`/`select`) or moving selection into another space folds the rest. Fold state is session-only, never persisted; invalid values are reported in `--check` and fall back to `"manual"` (refs #311) |
| `sidebar_idle_panes` (rtui extension) | Plain sidebar pane rows (refs #768): `"collapse"` (default) hides plain idle/live/done shell and idle-agent rows behind the `◆`/`○`/`!` summary counts on the expanded space (non-repo) or branch row — a pane row stays only with news (working/blocked/error/unknown, read error, unavailable, renamed, selected), rows never reorder on activity, and clicking the count expands the collapsed panes in place (click again re-collapses; session-only). Singular counts drop the number (`◆ ○2`, folded rows keep `(count) ◆`); the name ellipsizes before the counts. `"show"` lists every pane row as before. Editable live in `/config`; invalid values are reported in `--check` and fall back to `"collapse"` |
| `click_bar` (rtui extension) | Mouse-clickable chrome symbols (refs #301): `"full"` (default) shows tab `+`/`×`, merged-row/pane-header `\|`/`-`/`↗`/`×` (merged row fits all five icons at 60 cols; compact drops maximize only on split headers), mod `◆`/`×`, status only `≡`/`◀` 3-cell touch targets + CM menu (help/refresh/mod picker in the `≡` menu); `"compact"` drops maximize into the `≡` menu (also automatic under 80 columns); `"off"` removes the symbols (keyboard only, `prefix+=` menu still works). `--click-bar full\|compact\|off` mirrors it; invalid values are reported in `--check` and fall back to `"full"` |
| `debug_overlay` (rtui extension) | `false` (default): DBG overlay starts closed, `prefix+Shift+d` / `≡` menu toggles it for the session. `true`: starts open at TUI launch (refs #470). Non-boolean values are reported in `--check` and fall back to `false`. Separate from `--debug` |
| `padding` (rtui extension) | Horizontal cells inside pane borders, `0` (default, tight Zellij-style: 0 outer margin, connected shared borders) / `1` / `2`; 0 vertical padding always; CLI `--padding` wins; invalid values reported in `--check`, fall back to `0`. `padding > 0` is deliberate air: mod panes no longer share the frame's side borders |
| `show_tab_bar` (rtui extension) | Zellij-style top tab bar, `true` (default) / `false`; CLI `--no-tab-bar` wins; non-boolean values reported in `--check`, fall back to `true` |
| `show_status_bar` (rtui extension) | Bottom mode/help status bar, `true` (default) / `false`; CLI `--no-status-bar` wins; non-boolean values reported in `--check`, fall back to `true` |
| `show_sidebar` (rtui extension) | Left spaces/machines sidebar, `true` (default) / `false`; CLI `--no-sidebar` / `--show-sidebar` wins; `Ctrl+B b` toggles at runtime (session only, not persisted); non-boolean values reported in `--check`, fall back to `true` |
| `auto_launch_hc` (rtui extension) | Auto-launch hc at TUI startup when no socket answers, `true` (default) / `false`; CLI `--auto-launch` / `--no-auto-launch` wins; non-boolean values reported in `--check`, fall back to `true`. Never applies to `--demo` / `--check` / `--snapshot` |
| `core` | upstream herdr-app key: herdr-core binary to use when it isn't where discovery looks; `~/` expands; unusable value falls through to PATH/usual dirs. Also read (this key only) from the herdr-app home settings |
| `hc_path` (rtui extension) | hc binary for auto-launch, explicit: a path, or a bare name searched on `PATH`; CLI `--hc-path` wins, else `$HC_BIN`, else `core`, else upstream discovery. Unusable explicit value does not fall through |
| `worktrees` | upstream herdr-app key: `{"directory": "…"}` is the root under which `herdr.worktree` creates `<repo-slug>-<hash8>/<job>/<worker>`; `~/` expands, a relative value resolves against the rtui home; unset = `<rtui_home>/worktrees`. Other subkeys are reported not applied |
| `prefix` (rtui extension) | Legacy hotkey prefix chord (default `ctrl+b`); must be a ctrl/alt/cmd chord, invalid falls back to `ctrl+b` + reported |
| `hotkeys` (rtui extension) | `false` to disable optional core/mod hotkeys, or `{enabled, disable: [...], remap: {...}}`; essential prefix keys always work |
| `start_focus` (rtui extension) | `"pane"` (default) or `"sidebar"` |
| `start_locked` (rtui extension) | `true` starts locked in Pane focus (pill shows unlock) |
| `start_mode` (rtui extension) | `"command"` (default) or `"type"` — type is the pre-modal start escape hatch; invalid values fall back to command and are reported in `--check` |
| `layout_version` (rtui extension) | Written by resize persistence (currently `3`, the #195 dock layout). You do not need to set it by hand |

Recognized herdr-app keys with no cell equivalent — accepted, reported
in `--check`, not applied: `zoom`, `sounds`, `wsl`, `font`,
`font_size`, `font_weight`, `font_weight_bold`, `font_ligatures`,
`terminal_rtl`, `terminal_line_height`, `terminal_cell_width`,
`terminal_scroll_speed`, `ui_font`, `telemetry`, `clipboard_write`,
`copy_on_select`, `pane_scrollbars`, `minimum_contrast`,
`option_as_alt`, `updates`, `layouts`.

Anything else is **unknown**: ignored and listed in `--check`, never
silently dropped. Run `herdr-rtui --check` to see the full report:
sources read, theme/prefix, applied vs recognized vs unknown keys,
keybindings accepted/ignored, and mods discovered.

Example (trimmed; the repo's `config.example.json` carries more keys):

```json
{
  "appearance": "dark",
  "theme": "graphite",
  "colors": { "accent": "#39ff14" },
  "layout": "herdr",
  "mod": "legacy-hotkeys",
  "prefix": "ctrl+b",
  "session": "default",
  "sidebar_width": 17,
  "border_style": "rounded",
  "padding": 0,
  "show_tab_bar": true,
  "show_status_bar": true,
  "show_sidebar": true,
  "hotkeys": { "enabled": true, "disable": [], "remap": {} }
}
```

`layout` names a bundled preset (`herdr`, `terminals`, `code`,
`board`, `pasture`, `1998`) or a `layouts/<name>.json` in the
rtui home, which shadows a preset of the same name (#194).
There is no bundled `main` preset, so `"layout": "main"` only
cascades if you put `layouts/main.json` in the rtui home (see
[Layouts](#layouts)). Startup applies the root look only; set
`mod` too if you want that layout's mod by default.

#### Config style audit (herdr-app vs rtui)

| Area | herdr-app pattern | rtui |
| --- | --- | --- |
| Homes/files | `~/.config/herdr-app/{settings,keys}.json`, `themes/`, `layouts/`, `mods/<name>/main.js`+`mod.json` | Same, plus rtui home `~/.config/herdr-rtui` layered above |
| Settings keys | snake_case (`font_size`, `clipboard_write`, `copy_on_select`, …) | Same snake_case; rtui extensions also snake_case (`border_style`, `sidebar_width`) |
| Theme | `theme` name or `{light,dark}`, `appearance`, `colors` token→`#rrggbb` | Same; `colors.border_focus` is an rtui extension token |
| Keys | `keys.json` sections `global`/`terminal`/`layout:<name>`/`mod:<name>`, chords `ctrl-shift-p`, commands `agent.next` | Same sections/chords/commands; unmapped commands reported, not dropped |
| Layouts | `layouts/<name>.json` whole-window tree; `layouts` settings = per-layout choices | Reads root theme/colors + mod refs; singular `layout` (active layout) is an rtui extension, plural `layouts` recognized-not-applied |
| Mods | `mods/<name>/main.js`, `mod.json` `{place,size,focusable,palette,link_handlers,overlay}` | Same discovery/manifest fields (`title` in shipped examples is an rtui extension) |
| CLI | — | kebab-case flags mirror snake_case keys (`--border-style` ↔ `border_style`) |
| Unknown keys | — | Reported in `--check` as applied / recognized / unknown, never silently dropped |

### keys.json

Scoped sections with real scoping (#163 PR2): `global`
always applies, `terminal` only in Pane focus,
`mod:<name>` only while that mod is loaded (not
focus-gated — Pane plain typing is still never stolen by
plain bindings), `layout:<name>` only while that layout
is active, and `prefix` (hr extension) for prefix
sequences (bare `"tab"` means `prefix+Tab`). Unknown
sections are ignored and reported in `--check`, never
flattened. Specificity: prefix > terminal > mod > layout
> global; same scope+chord later wins. Chord → command;
chords look like `ctrl-shift-p`, `alt-j`, `cmd-,`.
Object form `{command, args}` (or `{action, args}`)
honours args: `{index: 2}`, `{dir: "down"}`, `[2]`, or a
scalar become `command:<arg>`; unsupported arg shapes are
reported. `""` disables a binding (consumed, shadows
core/mod) — except essential prefix keys, below.

Commands with an rtui equivalent dispatch live. Terminal/agent
selection: `agent.next`, `agent.prev`, `agent.select:<n>`;
spaces: `space.next`, `space.prev`, `space.select:<n>` (switch
the active space in the left sidebar, #110), `pane.go:down|right|up|left`,
`pane.focus` / `agent.focus`. Tabs (a different target — not
terminal selection): `tab.next`, `tab.prev`, `tab.select:<n>`,
`tab.new`, `tab.close` / `pane.close`. Direction layers
(refs #452): `stack.next`, `stack.prev` (expanded stacked
pane), `machine.next`, `machine.prev` (machine cycle),
`blocked.next`, `blocked.prev` (needs-you jump, no Alt
default; Ctrl+j next + strip click);
underscore spellings (`stack_next`, …) work too, and these
are the actions behind the `Alt+Down/Up` /
`Alt+Shift+Down/Up` / `Alt+Shift+Right/Left` defaults. Splits: `pane.split` /
`pane.split_vertical`, `pane.split_horizontal`, `pane.new` /
`terminal.new`. App: `layout.toggle`, `layout.switch` (next layout, or
`layout.switch:<name>`; see Layouts), `app.help`, `window.close` /
`app.quit`, `report.issue`. Terminal-scope `send:` bindings deliver the original key raw
in an attached Pane, and map to draft editing in fallback: `send:ctrl-w` word-delete-before,
`send:alt-b`/`alt-f` word left/right, `send:alt-d`
word-delete-after, `send:ctrl-a`/`e`/`u`/`k` line
editing, `send:enter` submit, `send:backspace`/`delete`/
`left`/`right`, plain text inserts into the draft
(upstream escape spellings like `send:\u0017` and
`send:\u001bb` work too). Unknown `send:` (e.g.
`send:tab`) is reported unsupported, never faked.
Everything else — for example
`terminal.copy`, `terminal.paste`, `app.palette`,
and bare `terminal` — has no rtui equivalent: `--check` lists it
as `keybinding ignored: … (no rtui equivalent)`, and pressing it
is consumed and reported `unsupported: …` rather than falling
through. Note the repo's `keys.example.json` includes
`terminal.copy` / `terminal.paste` under `terminal` for
herdr-app compatibility; in rtui those two bindings are ignored
(copy is mouse-drag / `Ctrl+C` / `y`, paste is bracketed paste
into the pane).

```json
{
  "global": {
    "ctrl-alt-down": "agent.next",
    "ctrl-alt-up": "agent.prev",
    "ctrl-shift-b": "layout.toggle:sidebar"
  }
}
```

### Themes

Presets `graphite` / `ink` / `moss` (dark) and `paper` (light) use
herdr-app's palettes. A custom theme is `themes/<name>.json` in either
home (rtui home wins):

```json
{ "background": "#0e131f", "foreground": "#e8ecf4",
  "selection": "#26324d", "ansi": ["#000000", "..."],
  "colors": { "accent": "#39ff14" } }
```

`background` + `foreground` are required; `ansi[4]` seeds the accent.
Select with `"theme": "<name>"` or `--theme <name>`.

### Layouts

A named layout's root look (theme/colors) cascades over settings.
Switching to a layout (`prefix+L`, #194) also enables its referenced
mod, docked by that mod's manifest `place`/`size` (#195) — the bundled
presets are `place: main`, so they fill the main area. Layout
*structure* beyond that is not applied: rtui has one sidebar +
terminal + optional mod dock surface, not herdr-app's layout tree.

`prefix+L` (`prefix+shift+l`, #194) switches layout at runtime,
mirroring upstream herdr-app's `ctrl-shift-l` → `layout.switch`
(plain Ctrl+L stays with the program; `prefix+l` stays spatial
focus-right). It cycles the six bundled presets below plus any
rtui-home `layouts/*.json` — `main` first, then alphabetical,
wrapping; an rtui-home layout shadows a preset of the same name.
Switching applies the root look and switches to the referenced
mod (bundled next to the binary or installed in the rtui home;
load failure keeps the old layout/mod/palette and reports).
It is session-only: settings.json is never rewritten, and
restart or `prefix+shift+r` reload returns to the settings
layout/mod. The active layout also drives `layout:<name>`
keys.json scoping. `layout.switch` in keys.json does the same;
`layout.switch:<name>` switches to a named layout.

Six layout presets are embedded in the binary from the repo
`layouts/` files (plus a seventh, `layouts/report-issue.json`
for the report-issue mod, deliberately not in the `prefix+L`
cycle — copy it into the rtui home to cycle to it), mirroring
the herdr-app layout picker. Each is a mod (the layout itself, in cells) paired with a
layout JSON (root theme/colors + mod reference):

| # | Preset | Mod | Layout JSON | Shows |
| --- | --- | --- | --- | --- |
| 1 | Herdr | `mods/layout-herdr/` | `layouts/herdr.json` | Agents beside selected `pty_pane`, status line |
| 2 | Terminals | `mods/layout-terminals/` | `layouts/terminals.json` | Terminal cards grid + selected pane |
| 3 | Code | `mods/layout-code/` | `layouts/code.json` | Explorer (agents; real files+diff in mods/files-diff) / read-only output / terminal |
| 4 | Board | `mods/layout-board/` | `layouts/board.json` | Kanban columns working/blocked/idle/done |
| 5 | Pasture | `mods/layout-pasture/` | `layouts/pasture.json` | Agents as sheep; fence line = status count |
| 6 | 1998 | `mods/layout-1998/` | `layouts/1998.json` | Teal/gray window chrome, Start taskbar |

Run one directly:

```sh
herdr-rtui --demo --mod mods/layout-board/mod.js
```

Or just press `prefix+L` to cycle to it. To customize a preset,
copy `layouts/board.json` to `<home>/layouts/` and edit it — the
rtui-home copy shadows the bundled preset. To make one the
startup default, set `{"layout": "board", "mod": "layout-board"}`
in `settings.json` (the layout JSON's root theme/colors cascade
over settings, and the mod is the default mod). Every preset is
snapshot-tested in CI and previewed in the gallery.

### Mod discovery

Mods are discovered in the rtui home's `mods/` directory only
(#132). Mods in the herdr-app home are an import source, never
auto-run or silently resolved. A mod directory needs `main.js`
(upstream canonical; wins if both exist) or legacy `mod.js`,
and/or `mod.json`
(`place`, `size`, `focusable`, `palette`, `link_handlers`, `overlay`).
Enabling a mod: only the `--mod` flag, a `mod` setting (name or
path), or a pinned mod (`--pinned-mod` / `pinned_mods`, refs
#557) opens one at startup, docked by its manifest `place`/`size`
(#195); with none, no mod pane shows. The picker (`prefix+m`, or
the `≡` menu when pinned mods are configured) and
layout switching (`prefix+L`) enable mods at runtime. A merely
discovered installed mod never auto-opens — discovery only feeds the
picker and `--check`. Named mods resolve in `mods/` next to the
binary (the npm `vendor/<target>/mods/` and release-archive
layout, so it works from any directory), `<exe_dir>/../mods/`,
then the rtui home (never the cwd: a checkout's `mods/`
runs only via an explicit `--mod` path).
`--mod <name>` (e.g. `--mod report-issue`) and a config
`"mod": "<name>"` resolve through the same search. `--check`
lists what was discovered,
including manifest errors.

Install a mod: `herdr-rtui --install-mod <path|name> [--force]`
copies a mod directory, a single `.js` file, or a bundled mod name
into `<rtui_home>/mods/<name>/` after validating it loads;
`herdr-rtui --list-mods` lists bundled + installed mods grouped
with their entry file — the same discovery as the mod
picker. In the TUI, the picker switches mods without
restart; `Shift+S` in the picker saves the highlighted mod as
the settings default, otherwise switching is session-only.

Machines: `Alt+Shift+1..9` or sidebar `m` switches machine
(`j`/`k`/Up/Down cycle its panes in COMMAND, `Enter` TYPE; some
terminals eat Alt+Shift+number, `m` is the fallback), click a
machine row to select it in COMMAND, `f` filters terminals to that
machine, `y` copies its address, `i` enters TYPE. Terminal
rows show a colored status symbol when hc reports one — green
`●` working, amber `!` blocked (needs you, distinct from
error), dim `○` idle, green `✓` done, red `×` error,
`?` unknown (shape differs too, never color alone; settings
`"icons": "ascii"` / `--icons ascii` switches to `* o ! + x ?`
for fonts without the shapes). An agent pane instead shows
`◆` (ascii `@`) in the sidebar/stack title icon cell,
replacing the status symbol: colour is which agent (own
identity hue per agent, see `agent_colors` below), status
is the word + vivid working / dim idle, and amber pulsing
blocked / red error override the identity colour,
a working agent keeps `◆` (no spinner), custom pane names
are kept, and pane header/status bar symbols are unchanged. The status word follows the
symbol where it fits whole (sidebar row only for
working/blocked, pane title, and the status bar on wide
terminals, where demo/stale is labelled instead of the
terminal state); tight slots and other sidebar states
keep icon+color only. Machines read `@ name (count)`: the
`@` is green when connected/local, amber when unreachable, dim
when unknown, with a dim `(local)` suffix for the local machine;
selecting one shows `state · N terminals` under it, and the
action keys live in the status bar. Selection is the full-row
highlight + bold (no `>` marker); the active space is accent +
bold with no fill. A failed `terminal.read` keeps the last good
screen and marks the pane title `× read`. Chrome has fixed
budgets: the report button is `[report]` below 100 columns,
hints shorten below 100, titles/names ellipsize with `…`, and
the live/demo marker and mode pill are never pushed off.

## Keyboard, mouse, and legacy hotkeys

Built-in keys are in [Using the TUI](#using-the-tui).

Mouse click focuses the clicked pane on press (sidebar click also
selects that terminal; output pane click focuses the terminal for
typing); a press+release within one cell is a click, so mod
buttons work even if the mouse drifts slightly.

Mouse right-click opens a context menu for the thing under the
pointer, anchored at the pointer and reusing the `≡` menu actions
(refs #780): pane (TYPE in pane, split beside/below, new stacked
pane, maximize/unmaximize, stack/unstack, copy pane id, share
pane, close pane — hint says kills everywhere), tab (switch,
flag/unflag, remove tab only, close tab, new tab), space row
(open, stack view, rename, bookmark/remove), mod dock (close mod,
mod picker), empty area / status bar (the general menu minus
quit — quit stays `≡`-only). The menu carries the clicked
target: opening or cancelling (Esc, left-click outside,
right-click the same target) changes no selection, mode, focus,
or layout; right-clicking another target retargets; hover,
wheel, `j`/`k`/arrows + Enter, or left-click a row runs it on
the clicked thing (selecting it only as part of that action).
Disabled rows stay visible, dim, with the honest reason.
The pane program keeps right-click in TYPE when it asked for
mouse reporting — it is forwarded exactly as before, no menu —
so the pane menu route then is its header or sidebar terminal
row; right-clicking the body opens the menu in COMMAND, or in
TYPE when the program did not claim the mouse. Shift+right
stays local where the terminal delivers it (per-terminal
UNVERIFIED). Locked, HANDOVER, guest sharing, and any open
modal win: no menu over them. Right-drag does nothing new;
there is no paste-on-right, no middle-button action, and no
mod `on_right_click` in v1.

Mouse select + copy: left-drag highlights text **inside the pane
where the drag started** (highlight/copy clamp at its border, even
if you drag across into another pane); releasing copies it to the
clipboard via **OSC 52** and the status bar shows
`copied N chars (OSC 52)`. Copy preserves the original line
breaks: a long line that soft-wraps across rows in a terminal
pane copies as the original single line (no inserted newline at
the wrap seam), while genuine hard line breaks keep exactly one
newline. Where wrap metadata is lost (attach repaint, split
resize), a row filled to the pane edge joins to the next as a
wrap — so a hard line exactly filling the pane width joins too.
Sidebar/mod dock copy one newline per visual row.
A drag starting on a button selects
instead of triggering it.
`Ctrl+C` or `y` (unfocused) re-copies the selection, `Esc`
clears it, and any other keypress or a terminal resize clears
it too. Without a selection, `Ctrl+C` only hints (`prefix+q` quits).

Mouse resize: pressing on a pane separator (the shared
sidebar/main border, or the mod dock separator; one cell of
tolerance either side) starts a resize drag instead of a
click or text selection — the pane follows the pointer live,
the status bar shows the new size, and releasing persists
`sidebar_width` / per-mod `mod_sizes` to settings.json
(other keys preserved; `--no-config` keeps it session-only and
says so). A resize drag never triggers a button and never
copies text. Keyboard fallback: `[` / `]` sidebar, `{` / `}`
mod dock (2 columns or 1 row per step, clamped).

OSC 52 support varies by terminal: some disable it by default
(tmux needs `set -g set-clipboard on`), and over SSH it sets
the clipboard on your local terminal only if every hop passes
it through. Fallback: **Shift+drag** — where the terminal delivers Shift
mouse events, rtui selects across split panes itself (above);
where the terminal intercepts Shift+drag, its own native
selection bypasses mouse capture instead. Either way it is the
intentional cross-pane route; plain drag stays in one pane.

On top of those,
mods register hotkeys and config can disable/remap them; `keys.json`
bindings win conflicts, duplicates are first-wins and noted in
`--check`. A dispatched binding **consumes** the key (#83): it never
also runs the built-in handler or the selection keys —
`alt-down -> agent.next` moves one terminal, `q -> app.help` does not
quit, `prefix+]` does not resize the sidebar, and even an unsupported
command (`q -> app.palette`) is consumed and reported
`unsupported: …` instead of falling through. Binding the prefix chord itself, or
disabling/remapping/overriding an essential prefix key
(entry, `prefix+Tab`/`Esc`/`Enter`, `prefix+q`,
`Ctrl+g`, `prefix+?`), is refused and reported —
config cannot trap you. Unbound ctrl/alt/cmd chords never
fall through to their plain key (exact modifier matching:
`Alt+]` does not resize, `Ctrl+q` does not hint-quit,
`Alt+j` does not select). Shifted
glyphs normalize (US layout): `}`, `shift-]` and a `}` keypress are
one chord, distinct from `]`; `Q` is `shift-q`. While the PTY pane is
focused, plain typing is never stolen — only the prefix key and
ctrl/alt/cmd chords are intercepted.

Legacy herdr (the TUI) hotkeys ship as a mod, not hard-coded:

```sh
herdr-rtui --mod mods/legacy-hotkeys/mod.js
```

Prefix `ctrl+b` (change with `"prefix"` in settings), then:
`q` quit (detach), `n`/`p` next/previous **tab**, `1`–`9`
select **tab**, `c` new **tab**, `x` remove pane from layout else
tab (#97 real tabs; also built in without this mod),
`h`/`j`/`k`/`l` unfocus/next/prev/focus, `tab`/`shift+tab`
select next/previous terminal, `b` toggle sidebar, `?` help,
`shift+r` reload config, `shift+x` close
split pane else tab,
`v` split vertical, `-` split horizontal
(#78; keys.json/mod bindings win, `hotkeys: false` disables).
`prefix+?` help, `prefix+b`, and the tab/split keys are also
built in, so they work with no mod open, without loading
legacy-hotkeys (#152).
Live new tabs/panes spawn a shell
via `hc run --bg` and are selected + focused; splits show the
previous terminal beside/below, as a split tree with no
pane limit (herdr-app layout model: splitting along the
same axis reuses the parent row/column, splitting along
the other axis nests; tab label `·Np` while split;
`prefix+hjkl`/arrows and click focus any pane;
`prefix+x` closes the focused pane, its share returns
to the neighbor it was split from, and a single-child
parent collapses; a split that would leave a pane
smaller than 8x4 cells is refused before spawning with
feedback, never silently hiding a pane);
demo mode adds a labelled demo pane instead. Legacy bindings
with no rtui equivalent yet (zoom, pickers, resize,
settings) are listed in the mod's panel, not registered. Legacy `~/.config/herdr/config.toml` is not parsed;
remap via `prefix` / `hotkeys` in settings.json instead.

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

## The PTY pane

`pty_pane()` in a mod shows the sidebar-selected terminal's output;
`pty_pane("t1")` pins a terminal, `pty_pane({terminal: "t1", scroll: 5})`
scrolls up from the tail.

Honest mechanics: a mod `pty_pane()` is **read polling** — the
host polls `terminal.read {terminal, lines: 0}` about once a
second and the mod pane shows that text. A pinned pane keeps
updating while another terminal is selected: the poll set is
the selected terminal, split panes, and every terminal named
by a `pty_pane` in a shown mod (dock or overlay), deduped.
Terminals no shown pane names are not polled, so their
`terminals()[i].output` is not refreshed. The first frame of a
newly shown pinned pane may say `(no output yet)` until the
first poll lands. The host's own selected-terminal pane is
different: it is **attached**
(framed `terminal.attach` + VT grid, raw keys, real cursor;
see README). The polling/draft path remains the fallback for
demo, attach unavailable, non-selected split panes, and
main-place mod layouts. A screen larger than the pane (hc bg terminals default to
200x120, agent TUIs center their UI) is cropped to its content:
tail-following for shells/streaming, densest window dedented for
centered agent UIs (#74); an explicit `scroll` pins the window.
In demo mode the pane shows labelled simulated output and
submitted lines echo into it.

## Mods

A mod is a real ES module default-exporting a tree — or a render
function for async/stateful mods. Start from the examples:
[`mods/README.md`](../mods/README.md) indexes 41 mods (40 runnable
plus the converter fixture)
(button, toggle, input, badge, progress, counter, clock, paint clock, canvas, agents dashboard, monitor, help, theme, layout, flowchart,
imports, async, compat, legacy hotkeys, causal-graph, …). Each row is
labelled **herdr-app: yes\*** (gpui-kit/gpui-base style,
code-compatible and installable in herdr-app by renaming
`mod.js` to `main.js`, but not run in a herdr-app GUI by
us), **partial** (gpui UI + herdr-app APIs but an
unverified/rtui-side piece — today only `herdr-cm`), or
**no (rtui-only)** (imports `ratatui-shell` / rtui
host bindings herdr-app does not provide). The gallery
cards carry the same labels; `scripts/self-review.py`
fails if the two surfaces drift or a mod is unlabelled.

The `deskdive` mod (refs #796) is an applet for a separate
pinned DeskDive process — never embedded: a small helper
(`mods/deskdive/helper.py`, needs `python3`) owns the MCP
stdio session (`deskdive mcp`), the mod is the remote
control. Pin it (`"pinned_mods": ["deskdive"]`) and the
badge rides the pinned button, live while hidden. Slice 1
is observe-only: Observe / Health / Start / Stop, no
click/type/act tool is ever called (the helper refuses
tools outside `desktop_observe` / `session_status` /
`session_stop`). Status dot, colour-wins: ○ idle dim ·
● watching · ● acting + step (display only) · ! blocked
amber · ⇅ handover · × error red, named in the panel
with workspace, target, and last observe. Discovery is
config (`~/.config/herdr-rtui/mods/deskdive/config.json`:
`{"deskdive": "/path", "workspace": "4", "target": "…"}`)
→ PATH → beside herdr-rtui; an absent binary is a named
unavailable state with the next action, never a bare
command-not-found, and demo/check/snapshot never spawn
DeskDive. Observe is semantic-first
(`include_image: false` + `since_observation_id`): an
unchanged ROI transfers no image, only a changed ROI
fetches the crop. The same status publishes as a
dashboard card through the existing `publish-card`
bridge; web face off = named gap in the panel. The
DeskDive overlay is the human–agent pointing channel,
X11 first, Wayland later (not claimed). UNVERIFIED: real
DeskDive binary on a live desktop, Windows/macOS/Android.

The `causal-graph` mod (refs #558) is a read-only stepper for
`causal-graph/v1` JSON: it loads `causal-graph.json` from the
selected terminal's workdir (guarded `readFile()`), else
`causal-flow.json`, else `causal-graph.mmd`, else a click-picked
workdir `*.json`/`*.mmd`, else the synthetic sample. A generic
flow/manifest JSON (`schema: 1`, refs #625) imports directly:
title/agent in the header, guide text in the detail panel, an
inputs panel (label/type/required; values are never required or
read), `flow.nodes` with step/decision/job/end kinds (decision =
diamond, `end` = terminal box with summary `end`, `monitor: true`
= badge; unknown kinds fail with a named error listing the
accepted kinds), tolerant edges (`edges|links|transitions`, from/to or
source/target, optional label/on, node next/yes/no branches;
dangling/unsupported = load error naming it, never a partial
graph), no status in file = unknown (optional status honoured),
stepper in node order with confidence unknown and no invented
evidence. An empty-nodes manifest (`flow.nodes: []` or omitted,
refs #773) still imports: title/agent/guide/inputs show with an
honest no-nodes note and no graph, instead of failing or being
read as causal-graph/v1; dangling edges from it still fail named.
Steps preview (refs #778): the detail panel shows wrapping
step chips — all steps at a glance, status colour, click a
chip to jump, many steps window around the selection — and
the graph panel folds steps to one glyph strip so the graph
gets the height (click the strip to unfold chips, `▾ fold
steps` to refold; `j`/`k` works folded and the strip
follows). Which step is *doing* now is producer-marked
only: `flow.current: "<node id>"` is the canonical marker,
node `status: "running"` is an accepted alias for the same
id; unknown `flow.current`, multiple running nodes, or
running ≠ `flow.current` are named load errors, reload
re-reads the file so the marker moves live, and with no
marker the strip honestly says "no current marked" — current
is never guessed from the first unknown/bad step. Chips,
strip and graph cells mark current `▶` + label (strip always
expands the current label even when you are looking
elsewhere, `looking n/n …` shown separately); the selected
step keeps its `>` marker + active paint, and bad status
colour wins over both. Empty-nodes manifest: no chips/strip
noise, the no-nodes note stays. Tests: `node
scripts/test-causal-graph-steps.mjs`.
Synthetic examples: copy `mods/causal-graph/example-flow.json`
(or `example-flow-empty.json` for the empty manifest) to
`causal-flow.json` in a terminal's workdir. Tests: `node
scripts/test-causal-graph-flow.mjs`. The mermaid panel exports flowchart
text (nodes, labelled edges, ok/bad/unknown/info classes) to
copy — there is no write-file host API, so nothing is written.
Import parses a documented Mermaid subset (`flowchart`/`graph`
TD|LR, node shapes, `-->`/`---` with optional `|label|`,
`:::`/`class`/`classDef` for the four statuses, comments);
anything else is a load error naming the line. Imported steps
are node order with confidence unknown and no evidence, stated
in the unknowns panel. Round-trip: `node
scripts/test-causal-graph-mermaid.mjs`. Simple flowchart
example: copy `mods/causal-graph/example.mmd` to
`causal-graph.mmd` in a terminal's workdir and open the mod.
The graph panel (graph button, or Enter from detail) draws
the flowchart in terminal cells by default (refs #690): the
host `flowchart()` node paints layered status-coloured boxes
with orthogonal edges, edge labels, decision as double border
+ `◆`, monitor as `●` on the top border, current (doing,
refs #778) as `▶` on the top border + bold status-colour
border (bad red wins), selected as a bold
bright border — no graphics protocol, so SSH, Android and
plain terminals all draw it, CJK labels use the terminal font
and text stays copyable. Click a box to select its step;
hover recolours cells only. The viewport scrolls/pans so the
selected node stays visible; wide layers (4+ boxes) pan,
never overlap, and dim arrows name where more graph is.
Mouse (refs #774): drag the graph to pan both axes — drag
starting on a box pans too, releasing within 1 cell still
clicks it — wheel scrolls vertically, Shift+wheel pans
sideways, double-click empty graph resets the view to the
selection, and pan clamps at the graph bounds (a dim
`drag pan · wheel · 2×click reset` hint sits in the graph
footer when it overflows). After a manual pan, j/k to a
step outside the view resyncs to selection-follow;
selecting a visible node never jumps the view. Wheel over
the step list scrolls the list window only (8-row slice,
title shows the scroll offset), selection and graph stay put. Typing is
never stolen: wheel/drag change no focus or mode beyond
the existing click-into-mod behaviour, and every mouse
action keeps its keyboard route (j/k). Loop/back edges
(refs #848, e.g. a decision's `retry` to an earlier step)
never count for layer depth — the first node is not
stranded above empty layers — and draw as a labelled side
return (`retry ↩`) in a left gutter; the forward layout
below is unchanged. The same rule applies in pixels mode
and the VS Code renderer (return lane under the boxes).
A `cells|pixels` toggle in the panel switches to SVG pixels
in Rio/kitty terminals — layered
layout, rect/diamond shapes, status colours, readable labels
(real system-font `<text>` labels, stroke-font path fallback on no-font machines) — via the
rtui-extension inline `image({svg, alt, w, h})` (64 KiB cap,
panel cap 96x32 cells, allocated-rect upload, external/`data:`
references refused, content-hash cache so a static panel
never re-uploads). Flowchart nodes are clickable (refs
#573): click a node selects its step, the selected node
is ringed, hover/pressed outlines it in the pixels.
That is general host image click regions
(`image({svg, regions})` / `image(path, {regions})` /
`.regions([...])`: normalized 0..1 rects over the
picture content, mapped through the letterbox so resize
keeps hits correct, last region wins overlaps, diamond
hit area is its bounding box). Non-graphics terminals, `mod_graphics`
off, snapshot/demo: honest alt text plus the stepper and
Mermaid text panels, never blank. Tests: `node
scripts/test-causal-graph-flowchart.mjs`.

```js
import { terminals, source, live } from "herdr";
import { v_flex, text, table, button } from "ratatui-shell";
import { helper } from "./helper.js"; // relative to the mod file

export default v_flex([
  text(live() ? "live" : "demo: " + source()),
  table([["terminal", "detail"],
         ...terminals().map(t => [t.label, t.detail])]),
  button("Refresh", "refresh"),
], { gap: 1 });
```

Host modules:

- `"herdr"` — `terminals()`, `machines()`, `source()`, `live()`,
  `selected()`, `focused()`, `changelog()`, `action(name, fn)`,
  `workdir()`, `files(dir?)`, `readFile(path)`, `gitStatus()`,
  `gitDiff(path?)`, `hc(args[])` / `hc(method, params, {timeoutMs})`,
  `worktree(action, params, {timeoutMs})`,
  `llmComplete(params, {timeoutMs})`,
  `bundle(action, params, {timeoutMs})` (rtui-only, below),
  `exec(command, args?, {cwd?, on?, timeout?})`,
  `child({command, args?, cwd?, onLine?, onStderr?, onExit?})`
  (rtui-only, below),
  `exeDir()` (rtui extension, refs #796),
  `notify({title, body})`, `setBadge(text)`,
  `xWindowCapture({windowId})` / `xWindowStop()` (rtui-only, below),
  plus compat `agents()`, `spaces()`,
  `panes()`, `props()`, `theme()`, `platform()` (`"rtui"`),
  `hotkey(key, action)`. `changelog()` returns the embedded
  changelog parsed as `[{version, date, title, body, lines,
  sections, current}]`, newest first (`date` is `null` for
  Unreleased; `current` marks this build).
  `workdir()` is `{path, source, demo, terminal}` for the
  selected terminal's working directory — its hc record `cwd`
  when present, else the process cwd, labelled in `source`
  either way (`--check` prints it too); demo mode returns a
  labelled `demo-workspace` fixture and never touches disk.
  `files()` lists `{name, path, is_dir, size}` (≤500),
  `readFile()` returns `{path, text, size, truncated}` (≤64 KiB),
  `gitStatus()` `{branch, entries:[{path, status}]}` and
  `gitDiff()` `{lines:[{kind, text}], truncated}` with kind
  add/del/hunk/meta/context. All read-only: paths must stay
  under the workdir or config homes (`../`/symlink escapes are
  rejected), and git runs only fixed `status`/`diff` commands
  with a timeout. Those bindings are read-only; running
  programs is the separate `exec()` binding below, and there
  is still no write binding. Compat
  `readTextFile(path)` resolves through the same guard;
  `watchFolder` remains unsupported. `username()` (rtui
  extension, refs #766; upstream `api/herdr.d.ts` has
  `home()` only) returns the bare OS account name from
  the OS account database — never `$USER`/`%USERNAME%`
  env, no Windows `DOMAIN\` prefix, no trailing
  whitespace — real in live, demo, `--check`,
  `--snapshot` and headless `--run-mod` alike, since it
  is pure information; `""` when the account cannot be
  resolved, never a guessed or env-derived value. `exeDir()`
(rtui extension, refs #796; no upstream equivalent) returns
the directory of the running herdr-rtui binary — pure info,
real in live, demo, `--check`, `--snapshot` and headless
alike, `""` when unknown — so a mod can find bundled
siblings (`mods/<name>/…`) and companion binaries placed
beside rtui. `hc(args[])` is the
  upstream form (pure B): it execs the discovered hc
  binary exactly like herdr-app — cwd = user home, 30 s
  limit, stdin closed, environment inherited (plus
  `HC_SOCKET` for the exact core rtui is connected to,
  and the binary's folder prepended to PATH), 8 MiB per
  stream with excess drained and dropped, nonzero exit
  resolves as `code` in `{code, stdout, stderr}` (signal
  death is `-1`), and it rejects only on spawn failure
  (`cannot run hc: …`) or timeout (child killed, never
  its process group). Every command/flag passes through
  untouched (`machine ls`, `network status`, `label`,
  `--on`, …); non-string entries drop and a non-array
  means no args, matching upstream `strings()`. rtui
  bounds argv to 256 entries / 16 KiB each. `--check`
  runs it for real like upstream (`checking()` is true
  there, bounded to 64 calls); demo and `--snapshot`
  reject clearly. Mods are trusted code, not a sandbox.
  The typed form `hc(method, params, {timeoutMs})` is an
  rtui extension, allowlisted async: only `terminal.run`
  (`{argv}` xor `{line}`, optional `cwd`/`env`/`labels`/
  `parent`), `terminal.wait` (`{terminal}`), `terminal.read`
  (`{terminal, lines?}` ≤1000), and `terminal.list` (`{}`)
  are sent — unknown params and every other method
  (including unverified `machine.exec` / `network.invite.*` /
  `terminal.run` on another machine) reject clearly, never
  forwarded on a guess. Requests run off-thread on a bounded
  dispatcher (8 workers, 64 outstanding; excess rejects),
  with per-method timeout caps (list 5 s, read 2 s default /
  5 s max, run 15 s, wait 60 s default / 300 s max;
  `timeoutMs` may ask for less, more is clamped) and a
  256 KiB serialized-result cap (oversize rejects, never
  silently truncates). In demo, `--check`, and `--snapshot`
  the typed form rejects instead of hanging — render an
  idle state synchronously. (The argv form above is the
  exception in `--check`: it runs for real.)
  Deliveries for a hot-reloaded/switched/closed session are
  dropped. Generic `run` stays denied.
  `exec(command, args?, {cwd?, on?, timeout?})` is the
  upstream-shaped program runner (#353): argv only (the host
  never shell-interpolates; metacharacters are literal args),
  real user environment inherited, resolves
  `{code, stdout, stderr, truncated}` including non-zero
  exits, rejects only when it cannot start (not installed,
  no such folder) plus timeout/validation/demo rejections.
  Default cwd is the selected terminal's working directory
  (labelled process-cwd fallback); `options.cwd` is honoured
  as given, relative resolving against that default.
  `timeout` is milliseconds, default 30 s, clamped at
  600 s, and kills the whole process group on Unix. Output
  caps at 8 MiB per stream (excess drained/discarded,
  `truncated: true` says so — the extra field is an rtui
  addition upstream mods ignore); stdin is closed; at most
  4 exec calls run at once. `options.on` (another machine
  via herdr-core) rejects as unverified (#71), and
  demo/`--check`/`--snapshot` reject clearly and never spawn
  (upstream `herdr-app check` runs `init()` for real; rtui
  check stays side-effect free). Trust model, plainly: an
  installed mod is trusted code — `exec` runs with your
  environment and permissions, like upstream; only install
  mods you trust. `child_process` stays unsupported.
  `child({command, args?, cwd?, onLine?, onStderr?, onExit?})`
  is the rtui-only long-lived sibling of `exec` (refs #812),
  for background agents/adapters that speak JSONL over
  stdin/stdout. It returns a handle synchronously —
  `{write(line), close(), kill()}` — and streams events:
  `onLine(line)` per stdout line, `onStderr(line)` per
  stderr line, `onExit({code, signal, error})` exactly once
  (`code`/`signal`/`error` are `null` where unknown; a
  spawn failure arrives as `onExit` with `code: null` and a
  named `error`). Framing is LF only: `write(line)` takes
  one line without LF/CR and the host adds the LF; inbound
  lines split on LF, strip one optional trailing CR, and
  never split on Unicode line separators; a final partial
  line at EOF is delivered. Argv only (no shell), real
  environment inherited, `cwd` as given (relative resolves
  against the selected terminal's cwd). Bounds: 4 live
  sessions per mod (16 process-wide), 8 MiB per line — an
  oversize or non-UTF-8 stdout line is a named fatal error
  on `onExit` and the child is killed, never truncated;
  oversize stderr lines are named on `onStderr` and
  draining continues. The host event queue is bounded with
  backpressure, so a flooding child blocks on its pipe
  instead of growing host memory; the stdin queue holds 64
  lines (a full queue is named on `onStderr`). `close()` is
  graceful stdin EOF (lines may keep arriving); `kill()`
  terminates the process group (SIGTERM, SIGKILL after
  2 s on Unix; Windows kills the direct child only,
  grandchildren UNVERIFIED). Mod unload/hot reload, overlay
  or panel close, and daemon stop kill the process group —
  no orphans. Events deliver on the host tick (about
  250 ms coalescing when idle). Demo/`--check`/`--snapshot`
  throw a named error and never spawn. Example:
  `mods/example-child`.
  `worktree(action, params, {timeoutMs})` is the typed
  worktree binding: `create` (`{name, base?}` agent helper,
  or `{job, worker, base?}`), `list` (`{}`), `remove`
  (`{name|job+worker, cleanup?, confirm?, force?,
  deleteBranch?}`), `collect` (`{name|job+worker, base?}`)
  only. Agent helpers live at
  `<root>/<repo-slug>-<hash8>/agent/<name>` on branch
  `agent/<name>` with a provenance marker in the gitdir
  (refs #553); unknown provenance is treated human-made
  and agent remove refuses it. `/helper <name>` creates
  one and spawns a helper agent labelled `helper-<name>`.
  Guarded remove keeps + warns on dirty or uncollected
  commits until collect records the head. The repo is host-derived from the
  selected terminal's cwd captured at submit (a `repo`
  param rejects); path is
  `<root>/<repo-slug>-<hash8>/<job>/<worker>` and branch
  `herdr-cm/<job>/<worker>` (job/worker are slugs; root is
  settings `worktrees.directory`, else
  `<rtui_home>/worktrees`). Unknown params reject, `base`
  resolves to a SHA, timeout caps are create 120 s /
  remove+collect 30 s / list 10 s, results cap at 256 KiB,
  ops serialise process-wide, and demo/`--check`/
  `--snapshot` reject like `hc()`. Create is idempotent
  with clear conflicts; list reports orphan dirs/branches,
  prunable entries and prune dry-run lines (prune itself
  never runs); remove `cleanup:"keep"` no-ops, `"ask"`
  (default) and dirty worktrees return structured
  `needsConfirm` until `confirm:true` / explicit
  `force:true`, locked worktrees refuse, orphan-admin
  cleanup is confirm-gated, and `deleteBranch` runs
  `git branch -d` only (unmerged branches stay, reported).
  Collect returns head/base SHAs, ahead count, ≤50 commit
  subjects, ≤100 dirty files and diff numstat totals —
  never patch text. `llmComplete(params, {timeoutMs})` is
  the typed LLM binding: params `{model?, provider?,
  system?, prompt?, input?, messages?, schema?, maxTokens?,
  temperature?}` (unknown params, incl. any apiKey, reject;
  roles system/user/assistant only — tool-less). Provider/
  model must be configured in `~/.config/herdr-cm/config.toml`
  (`[models] fast/orchestrator/allow`, `[providers.<name>]
  kind = openai|anthropic|mock`, `base_url`, `api_key_env`,
  optional per-Mtok pricing; `[budgets]` calls/tokens/cost/
  concurrency/output caps) and pass `models.allow`; the key
  is read from the host environment named by `api_key_env`
  and never enters mod JS, results, or errors. `base_url`
  is https, or http on localhost only (local
  OpenAI-compatible servers). Result `{text, value?,
  provider, model, usage, costUsd|null, finishReason}`;
  `schema` asks for JSON, parses it, retries once on invalid
  JSON. Demo/`--check`/`--snapshot`, missing config, and
  unset key env reject clearly; nothing is faked (`mock`
  only when explicitly configured). Non-streaming; timeout
  caps at 300 s (streaming is #222). `bundle(action, params,
  {timeoutMs})` is the typed bundle self-upgrade binding
  (refs #537, rtui extension — upstream has no equivalent,
  so mods using it do not run unmodified upstream): a
  trusted mod upgrades a local bundle directory with no
  external runtime and no `curl`/`tar`/`sha256sum`
  programs. Actions: `fetch` (`{root, url, dest, sha256?,
  maxBytes?, timeoutMs?}` → `{path, bytes, sha256, cached}`;
  https only, http only on loopback 127.0.0.1/localhost/
  [::1] for tests/local mirror, redirects re-validated so
  https never downgrades off loopback, proxy env honoured
  (`HTTPS_PROXY`/`HTTP_PROXY`/`ALL_PROXY`/`NO_PROXY`, loopback
  bypass, unparsable proxy named), size cap default
  256 MiB / hard 1 GiB, streamed to `dest.part` and
  atomically renamed only after the sha256 matches, an
  on-disk dest that already matches returns `cached:true`
  with no download), `sha256` (`{root, path}`), `extract`
  (`{root, archive, dest, maxBytes?, maxFiles?}` →
  `{files, bytes, top}`; `tar.gz` only, absolute/`..`/
  symlink/hardlink/device/fifo entries refuse by name,
  setuid bits stripped, exec bits kept, caps default
  1 GiB / 20000 files), `read` (UTF-8, default cap 1 MiB,
  hard 8 MiB), `write` (atomic tmp+rename, 1 MiB cap,
  optional `mode`), `stat` (`{exists, kind, bytes}`, `"."`
  allowed, missing root stats as missing), `list` (sorted,
  ≤1000), `mkdir`, `copy` (`{from, to, exclude?}` top-level
  exclude names, symlinks refuse, dest must not exist),
  `rename` (dest must not exist), `remove` (recursive,
  refuses the root itself), `flip` (`{staging, current,
  previous}` → `{hadCurrent}`; staging validated before
  anything moves, old current becomes previous, failure
  restores), `swap` (`{a, b}` rollback), `chmod`
  (`{path, mode}`, unix). Every params object carries an
  absolute bundle `root` (created for write-ish actions,
  never the filesystem root); all other paths are relative
  and jailed to it — absolute, `..`, and symlink-ancestor
  escapes refuse. Unknown actions/params reject, every
  failure is named `herdr.bundle: <action>: ...`, ops
  serialise process-wide, fetch timeout defaults 300 s and
  clamps at 600 s, and demo/`--check`/`--snapshot` reject
  without touching network or disk. There is still no
  generic fetch/fs: components and layout come from the
  mod's own config, nothing is hardcoded host-side.
  Headless CLI mods: `herdr-rtui --run-mod <path> -- <args>`
  (refs #537, rtui extension) loads an ES module with
  relative imports, no TTY/hc/demo, and calls
  `globalThis.herdrCliMain(args)`; it may return
  `{code, output}`, a string, a number, or a Promise of
  those. `herdr.bundle` + `herdr.exec` + `herdr.child` are live;
  `herdr.hc`/`worktree`/`llmComplete` reject named
  `headless --run-mod: herdr.<op> unavailable`. Output
  prints to stdout, exit code is the returned code
  (throw = 1, missing `herdrCliMain` = 2, 30 min cap).
  The mod still needs a default export (a plain string
  tree is enough). Git runs hardened (driver overrides,
  hooks/fsmonitor neutralised), so checkout smudge filters
  do not run in worker worktrees. `notify()`
  queues without a click gesture (async completions can
  notify), returns `false` only when its queue is full, and
  the host shows it in the status bar with bell/OSC 9,
  rate-limited to 1 per 2 s with extras coalesced and
  counted on the next shown notification. `setBadge(text)`
  is the upstream badge API (text on the app icon there;
  here a status-bar slot left of the `≡`/`◀` touch cluster,
  refs #355): the text is the mod's icon/label (`"!"`,
  `"3"`, `"●"`), `null`/`""` clears, last call wins across
  mods, and closing, switching away from, or erroring the
  owning mod clears it (another mod closing does not).
  Exception (refs #557): a pinned mod's badge rides its
  pinned button (below) and is retained across hide,
  switch, and picker-None — only that mod clearing it
  (`null`/`""`/`"○"`) removes it. It
  does not outlive the app — set it when the mod starts
  and when the text changes, not on every render. Known
  glyphs get semantic colour (`!`/`⇅` amber, `×` red,
  `●`/`✓` green, `○` dim); anything else gets an accent
  pill. The upstream signature stays pure — there is no
  colour argument. Text is capped at 4 display cells
  (width-aware: CJK/emoji count 2; wider text truncates,
  no ellipsis), control characters and newlines are
  stripped, and a non-string/non-null argument throws a
  `TypeError` instead of crashing. `"icons": "ascii"` maps
  known glyphs (`●`->`*`, `○`->`o`, `✓`->`+`, `×`->`x`,
  `⇅`->`v`); arbitrary text passes through as-is, the
  mod's responsibility. Clicking the badge opens/focuses
  the owning mod (dock pane focused, overlay raised);
  hover names the mod, the badge, and its first
  registered hotkey if it has one. `"click_bar": "off"`
  keeps the badge visible as status but not clickable
  (the `≡` menu row `open <mod> (badge …)` and the mod's
  own hotkey stay as keyboard routes); compact mode keeps
  the badge and eats detail text instead of pushing the
  chrome icons or CM slot. See `mods/example-badge/`
  (click or `prefix+.` cycles ○ -> ● -> ! -> cleared).
  Pinned mods (refs #557): `--pinned-mod <name|path>`
  (repeatable) or settings `"pinned_mods"` — an array of
  mod names/paths or `{mod, icon, ascii, label, show}`
  objects — pins up to 4 icon+badge buttons in the status
  bar immediately left of the `≡` menu (no word label;
  hover/tooltip names `<label> dock`, state, badge, and
  the shortcut). `icon`/`ascii`/`label` come from the
  mod's `mod.json` manifest fields when present, config
  object fields win, else `◆` (ascii `M`); `"icons":
  "ascii"` shows the ascii label (e.g. `clk3`). Entries
  past the cap of 4 are named in `--check` and a `≡` menu
  overflow row, never silently dropped; invalid entries
  are reported and skipped; a missing mod still gets a
  button with a `!` warning. Click a pinned button to
  switch the one running dock mod to it (the previous
  dock mod stops; overlay mods are unchanged); click the
  active shown one to hide the dock — it keeps running
  hidden so its badge/warning stays live, focus returns
  to the pane; click it again to show; click another
  while hidden to switch+show. Closing the pinned dock
  (`×`/`close_mod`/picker re-select) also hides it;
  picker None turns it off. Active+visible persist in
  settings `pinned_mod_state` per machine: first run the
  first pinned with `show` not false is active+shown
  (`"show": false` starts hidden-running), remembered
  hidden/off is honoured on restart, buttons always
  show. `prefix+m` toggles the first pinned mod when
  pinned mods are configured (the picker stays in the
  `≡` menu; bind `pinned_mod`/`pinned.mod` in keys.json
  to move it, a user `mod_picker` binding also wins);
  with none configured `prefix+m` is the picker as
  before. At 60/80/100 columns status segments shrink
  first and badges are kept; buttons that cannot fit
  collapse into a `+N` overflow button whose tooltip and
  menu rows name the rest. `"click_bar": "off"` keeps
  the buttons visible but not clickable (keyboard/menu
  still toggle); `"show_status_bar": false` hides the
  buttons entirely (keyboard/menu still work). A switch
  failure (missing file, load error, overlay-declaring
  mod) keeps the previous dock and badge and warns on
  the button.
  Dir mods (refs #576): settings `"dir_mods"` —
  `[{"dir":"~/work/app","mod":"files"}]` — declared by
  you, never by the mod, so an installed mod cannot pop
  itself open because you walked into a folder. When the
  focused local pane's root cwd (the same cd-follow
  tracking spaces use, no polling) is a configured dir or
  a subdir, one badge (manifest `icon`/`ascii`, else `◆`
  / ascii `M`) shows left of the pinned block; hover
  names mod + dir + key, click opens the mod through the
  picker route (overlay mods float, dock mods dock by
  manifest, failure keeps the previous dock). Several
  matches: the longest dir wins the badge and the other
  matches are named as `≡` menu rows. Focused pane only —
  a background pane cd-ing there never flashes chrome;
  switching focus to a pane already in the dir counts as
  entering. cd out removes the badge and never closes an
  already-open dock; closing the mod while still in the
  dir brings the badge back; while the winner is the
  shown dock or already pinned, no second badge shows
  (the menu row still names the match). `prefix+d` opens
  the winner and is claimed only when `dir_mods` are
  configured (bind `dir_mod`/`dir.mod` in keys.json to
  move it; unconfigured, the key stays free for mod
  hotkeys — note a mod hotkey on `prefix+d` is shadowed
  while `dir_mods` are configured, core beats mod).
  `dir` must be absolute or `~/...`; a relative dir is
  refused and reported in `--check`, never resolved
  against the process cwd. A missing mod still badges
  with `!` and `--check` reports it; clicking names the
  problem and keeps the previous dock. Local machine
  only in v1 — a remote pane's cwd is a remote path and
  never matches local dirs. At 60/80/100 columns status
  segments shrink first; too narrow for the badge, the
  menu row and `prefix+d` still open it.
  Project mods (refs #582): the mod lives in the project
  itself, like `AGENTS.md` — no global install, no
  settings entry:

  ```text
  ~/work/app/
    AGENTS.md
    .herdr-mods/
      waveform/   mod.json + mod.js
      trace/      mod.json + mod.js
  ```

  Discovery walks up from the focused local pane's root
  cwd; the nearest ancestor `.herdr-mods/` wins and
  subdirectories inherit. The walk stops at `$HOME`:
  `~/.herdr-mods` badges only the home directory itself,
  never every directory under it (a global mod belongs
  installed in the rtui home). Each `<name>/` with
  `mod.json` + `mod.js` (`main.js` also accepted, same
  package format as installed mods) is one project mod.
  One badge shows — deterministic, never reordering —
  with the other project mods named as `≡` menu rows;
  hover names the mod, project dir, and trust state.
  Which mod badges (refs #598): a mod whose `mod.json`
  says `"primary": true` wins regardless of name, so
  renaming a folder is not the lever. No primary
  anywhere: first by name, as before. More than one
  primary: first by name among the primaries badges,
  and `--check` names the conflict and the winner
  instead of silently picking. Only boolean `true`
  counts — `"primary": "yes"` (or any other type) is
  ignored, not an error: the mod still loads, it just
  does not claim the badge. A refused primary
  (symlink escape, oversized tree) or a trust-denied
  primary keeps the badge, honest `!` / dim-denied,
  with no silent fall-through to another mod; a
  manifest too broken to read cannot claim primary at
  all, and `--check` says the manifest error plainly.
  `primary` is a project-mod field: installed/bundled
  mods ignore it. Badge only: nothing auto-opens, and **no
  mod code runs on cd, badge, hover, or `--check`** —
  the manifest is parsed as data only (icon/label
  strings are length-capped and control chars stripped
  before they reach the terminal). Discovery stats and
  hashes on cwd/focus change only, cached, so idle CPU
  is unchanged; a `.herdr-mods/` created while sitting
  in the dir appears on the next cd/focus change or
  config reload (`prefix+Shift+r`).
  **Trust:** mods are not sandboxed (`exec` can run
  arbitrary commands), so the first open asks
  "Run project mod `waveform` from ~/work/app? Mods are
  not sandboxed." (`y` allow, `n`/`Esc`/`Enter`/`q` deny —
  deny is the safe default; the buttons are clickable
  too). Untrusted badges carry a lock marker (`🔒`,
  ascii `L`). Allow remembers the **project directory +
  hash of the whole mod directory** (every file,
  recursively — editing a helper re-prompts, not just
  `mod.js`) in `project-mod-trust.json` in the rtui
  home, never in the repo; unchanged code opens without
  asking, across restarts. Deny is remembered too: the
  badge stays but draws dim and quiet, and clicking
  names the deny instead of re-asking. The `≡` menu has
  a `revoke trust:` row for each remembered decision —
  revoking forgets it, so the next open asks again
  (revoking a running mod does not close it; it gates
  the next open). Settings `dir_mods` wins the badge
  over project mods in the same directory
  (user-declared beats repo-declared); project mods are
  still named in the menu and open from there.
  `"project_mods": false` in settings disables discovery
  entirely (no badge, `prefix+d` unclaimed when no
  `dir_mods` are configured). `prefix+d` is claimed
  only while a dir/project badge matches the focused
  pane (or `dir_mods` are configured, as before); with
  no badge it stays free for mod hotkeys — bind
  `dir_mod` in keys.json to move it, a user binding
  always wins. Honest limits v1: local machine only (a
  remote pane whose cwd happens to match a local path
  never badges); a name collision with a
  bundled/installed/pinned mod is labelled `(project)`
  everywhere and never shadows it; a symlink escaping
  the project directory, a malformed manifest, a
  missing entry, or an oversized mod tree (over 256
  files / 4 MiB / 8 levels) is refused with a `!`
  warning badge and the reason in hover/menu/`--check`
  — never a crash, never code run. `--check` run inside
  a project lists its project mods, trust state, and
  which one is primary (naming any primary conflict).
  Data is the host's current hc snapshot,
  refreshed on load, hot reload, selection/focus change, output
  polls, live events, and manual refresh. `terminals()` entries:
  `{label, detail, address, output, cwd}` (`cwd` null when the
  record carries none).
- `"ratatui-shell"` — builders `v_flex`, `h_flex`, `div`, `text`,
  `paragraph`, `button`, `list`, `table`, `pty_pane`, `canvas`,
  `flowchart`, plus `sleep`. `gap`/`padding` are cells, not
  pixels. Unknown nodes render as a visible placeholder.
  `flowchart(nodes, edges, {weight, title, ascii})` is an rtui
  extension (refs #690): declarative nodes (`{id, label,
  summary, status: ok|bad|unknown|info, decision, monitor,
  selected, current, action}`) + edges (`{from, to, label}`), painted
  by the host as layered terminal cells (click rects,
  selection-following scroll/pan, wide layers pan; host
  mouse drag/wheel pan + double-click reset, refs #774).
  Any node may name `wheel_up`/`wheel_down` mod actions
  dispatched on wheel notches over its area. The same
  node data rides the panel wire as a `flowchart` row for
  other frontends (#686). `canvas(shapes, {height})`
  is an rtui extension (not herdr-app API): line/circle/rect/points
  shapes in normalized 0..1 coords (y down), per-shape `fg`;
  see `mods/example-canvas/`. GPUI `PathBuilder` +
  `paint_path` (herdr-app vector art) auto-route onto the same
  canvas: uniform-scale letterbox, fill + stroke,
  gradients degrade to their first color; convert-mod reports
  the limits; see `mods/example-paint/`. Which to use:
  `paint_path` is the convenient path (upstream-shaped,
  herdr-app mods port unchanged); `canvas()` is the beautiful
  path (declarative per-shape color, aspect-corrected circles,
  predictable height/title, finer control in cells) — new
  hr-native mods wanting beauty/control prefer `canvas()`.
- `"gpui-kit"`, `"gpui-base"`, `"gpui"` — herdr-app compat aliases
  (fluent builders, `View`, `cx`, components). See below.

Relative imports (`./helper.js`, `../shared.js`) resolve from the
importing file; only `.js`/`.mjs` load; imported files are watched for
hot reload. Unknown modules, missing files, and syntax errors keep the
last good tree and surface in the status bar / `--check`. Builder and
`herdr` globals are still injected, so pre-import mods keep working.
A plain JSON default export works too — and is the only form in
`--no-default-features` builds, where imports report they need the
quickjs feature.

Buttons are mouse-clickable (`[ label ]` by default;
`button(label, fn, {plain: true})` / `.plain()` for a
bracket-free clickable word, refs #742 — see Visual
approximations below): host actions `refresh`, `close`
(close this mod only — dock pane or overlay, program keeps
running) and `quit` (quit the TUI), plus mod-registered fluent
`.on_click(fn)` handlers called with `(event, cx)`. Inside a
click/hotkey handler, `cx.close()` closes the mod and `cx.quit()`
quits the TUI (both gesture-bound like copy/open — a timer or
render call cannot); gpui-style mods that also install in
herdr-app should call them guarded (`if (cx.close) cx.close()`).
Bundled mods use `Close`, not Quit — `Ctrl+B q` is the app quit. A mod can also register named actions with
`action(name, fn)` from `"herdr"`; a `button(label, name)` click or
a mod hotkey bound to `name` dispatches to `fn(event, cx)`. Mods
register hotkeys with
`export const hotkeys = {"prefix+q": "quit"}` or `hotkey(key, action)`
from `"herdr"`; host actions: `quit`, `refresh`, `select_next`,
`select_prev`, `select_index:<n>`, `focus`, `unfocus`,
`toggle_sidebar`, `help`, `reload_config`, `report_issue`,
`new_tab` (always a real tab), `new_tab_or_stack_pane` (the `prefix+c` context key), `new_stack_pane`, `tab_next`, `tab_prev`, `tab_select:<n>`, `close_tab`,
`split_vertical`, `split_horizontal`, `new_terminal` — any other
name is a mod
action (reported in the status bar if the mod registered no handler).

Text fields in mods (`InputState` / `Input` single-line,
`TextareaState` / `Textarea` multiline, refs #413):
click a field to focus it — opening a mod never steals
typing from the pane. While a field has keyboard, Tab /
Shift+Tab cycle fields in render order, Esc returns
keyboard to the pane (value kept, no submit), and the
prefix chord always works. Autofocus is opt-in only:
`InputState.new({ placeholder: "filter…", autofocus: true })`
or `state.focus()` on a user-triggered open. Focused shows
an accent edge + real cursor and `Esc pane·Enter submit`
in the status hint slot; unfocused is dim with a dim
placeholder and no cursor. Handlers keep the herdr-app
shape: `state.on("change", (payload, cx) => …)` fires on
every edit with `state.value()` already current;
`state.on("submit", (payload, cx) => …)` fires on Enter
(`payload.secondary`/`payload.shift`, both false for a
plain terminal Enter) and stays focused (the mod decides
clear/blur); `focus`/`blur` events fire on transitions;
`set_value(v)` moves the cursor to the end and does not
fire `change`. Editing matches the pane input line:
printable incl. CJK wide chars, Backspace/Delete,
Left/Right, Home/End, Ctrl+A/E/U/K/W; bracketed paste
folds newlines to spaces. Fields in an overlay/dialog
type the same way: click or autofocus to focus, Esc
blurs first and a second Esc closes the overlay.
Start from `mods/example-input/` — written the herdr-app
way, unmodified. Divergences from herdr-app, all additive
or cell-shaped: `autofocus: true` option and
`payload.value` are rtui extensions (upstream ignores /
never sets them); `set_masked(true)` renders bullets;
`set_step`/`set_min`/`set_max`/`set_loading` and the token
methods are accepted but not rendered (no number-input or
token content in cells); `paste_other` never fires (no
clipboard image); unknown event names throw, like
upstream. Textarea: `TextareaState.new({ placeholder,
rows: 4 })`, Enter inserts a newline, Ctrl+Enter submits
(Alt+Enter fallback; legacy terminals send Ctrl+J, also
accepted), soft wrap with fixed rows and scroll following
the cursor, Up/Down move by logical line (soft-wrapped
visual rows are render-only), Home/End and Ctrl+A/E/U/K
are line-wise, bracketed paste keeps newlines (tabs fold
to two spaces); `set_rows` / `set_soft_wrap` /
`set_auto_grow(min, max)` match upstream; status hint
shows `Esc pane·^Enter submit`. Limits: no mouse text
selection / undo / autocomplete / Editor. Android
IME/composer and herdr-app GUI are UNVERIFIED.

Files + diff, in-app: `--mod mods/files-diff/mod.js` browses
the selected terminal's working directory — click a file or
directory, `prefix+d` toggles preview / coloured git diff,
`prefix+u` goes up. Sidebar selection re-points it at that
terminal's cwd (labelled process-cwd fallback; demo fixture
in `--demo`).

Flowchart example: `--mod mods/example-flowchart/mod.js` draws the
agent workflow (Prompt → Working → ◆ Blocked? → Needs you loop /
Done → Review → Ship) with live `agents()` counts per stage;
click a node or `prefix+]` / `prefix+[` for its detail panel. Its
`NODES`/`EDGES` arrays are the reusable part — edit them to chart
your own process (a static release-pipeline chart is included).

What's new, in-app: `--mod mods/changelog/mod.js` is a changelog
viewer (click a version, or `prefix+]` / `prefix+[`); the running
version is marked `(current)`. `herdr-rtui --changelog` prints the
same embedded changelog as plain text.

### Async mods

Export a render function and the host keeps the mod's runtime alive —
state and timers survive refreshes:

```js
let ticks = 0;
setInterval(() => { ticks++; }, 1000);
export default function render() { return text("ticks: " + ticks); }
```

`setTimeout`/`setInterval`/`clearTimeout`/`clearInterval`, `sleep(ms)`,
top-level `await`, and async `render` all work, driven by the TUI tick.
Bounds: max 64 timers, intervals ≥ 50 ms, missed beats skipped, JS
entries interrupt-bounded — a runaway mod keeps the last good tree and
reports in the status bar. Hot reload resets state/timers.
`--check`/`--snapshot` evaluate once and never wait for timers.
No fetch; async host calls are the typed `hc()`/`worktree()` bindings above
(file/git bindings are synchronous, bounded host reads). Standard modules
`buffer`/`crypto`/`path`/`url`/`zlib` are real LLRT modules via
`quickjs-jit-stdlib`, the same facade and pinned revs upstream
herdr-app uses (`node:` spellings resolve to the same modules);
`fs`/`os`/`child_process`/`util`/`events` remain honest stubs.

### herdr-app compat

Herdr-app-style mods run within honest limits: fluent chains
(`v_flex().p(16).gap(12).child("text")`), `View` subclass with
`init(props, cx)` / `render(cx)`, `cx.notify()` re-render,
`cx.spawn`/`timer`/`sleep`, `cx.close()`/`cx.quit()` in click handlers,
gpui-base components approximated,
pixel→cell style mapping (~8 px/cell, hex colors on cells, semibold =
bold). Unknown/GPU-only methods (hover, shadow, absolute,
mouse-move/key/scroll handlers) are no-ops — degrade, never crash.
`agents()`/`spaces()`/`panes()` are synthesized from the terminal
snapshot (`spaces()` groups machine+space like the sidebar:
`id` is `machine/name`, `machine` is the resolved machine id,
`active_space` is the qualified id; `machines()` lists the
hierarchy nodes, local synthesized when hc lists none, and
terminal records carry the resolved `machine` id); `props()` is `{}` for the dock mod and the spec props
plus `overlay` id for an overlay mod; `theme()` is a fixed rtui
palette with herdr-app token names; `platform()` returns `"rtui"`
so mods can branch. `hc()`/`worktree()`/`exec()`/`notify()` work within the
limits above (convert-mod reports them Approximated). Host
APIs with no equivalent (`run`, file pickers/IO,
`nextCommand`, `watchFolder`, `terminalRows`) throw a clear
"not supported in herdr-rtui" error.

Mod overlays (#192) follow upstream `openOverlay` semantics in
cells. Kinds: `dialog` (centered, dims the frame, Esc closes,
`modal:true` = click beside does not close), `popup` (at
`at:"pointer"` by default or `at:"top"` + `offset`, Esc or
click-beside closes), `window` (non-modal floating: stays until
closed, click beside does not close, drag by title bar and it
stays where dropped, `key` remembers the position and reopening
the same key replaces it in place, `keep:true` reopens next
start via settings `overlay_windows`, never takes the keyboard
on open, content-sized unless `width`/`height`). Width/height
are px (~8px/cell, ~16px/row) or ≤1 = share of the frame; small
terminals clamp the rect, never panic. Declare defaults in
`mod.json` (`place:"none"`, `overlay:{kind,width,height,modal,at,offset,key,keep}`)
— picker choice and explicit `--mod` then open the mod as an
overlay floating over the panes (braille-clock is a kept
window; overlay declaration wins over docking) — or call `openOverlay({mod, kind, props})` from a
click/hotkey handler. Opening is gesture-bound (#121): timer,
render, and load-time calls throw instead of spamming windows.
The overlay mod is its own session (timers tick, hot-reloads),
reads `props()`, and closes itself with
`closeOverlay(props().overlay)`. `--check` and `--list-mods`
report the overlay declaration; a bad `overlay` object is a
manifest error, never silently ignored. Deferred, honestly:
layout-block overlays (`spec.layout`) throw, drag is title-bar
only (not any-press), and Esc is not delivered into a window
mod (no keystroke path into JS yet) — it falls through to
normal handling and never closes the window.

X window in a pane (refs #468, rtui-only): a mod can show one
X11 window live over the selected pane interior, view-only,
when the outer terminal is Rio with capture support (probed
at startup; other terminals get an honest status message,
never a fake). `xWindowCapture({windowId})` (number, decimal,
or `0x` string) and `xWindowStop()` are gesture-bound like
`openOverlay`: only a click/hotkey/key handler may call them;
timer/render/load calls throw. herdr-rtui is the sole emitter
of the capture request — pane programs cannot trigger it
(their forged sequences are stripped) — and Rio confirms
before the first capture of a window. The terminal keeps
running underneath; capture hides under modals and stops on
pane/tab/space/machine switch or quit. `--x-window <xid>` is
the same primitive as a CLI test trigger (no picker). A mod
pane with keyboard focus and no focused Input also receives
plain `j`/`k`/arrows/Enter/Esc as `action("key:j")` /
`key:k` / `key:up` / `key:down` / `key:enter` / `key:esc`
handlers when it registers them; without a handler the keys
keep their existing navigation meaning.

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
border; flush-shared corners stay frame junctions;
heavy/double host styles keep their glyphs),
`.opacity(x)` blends fg toward bg/backdrop with a dim fallback
and multiplies down the subtree, `.hover(|s| ...)` captures
the style closure and paints it pointer-over (innermost
wins), `.cursor_pointer()` paints the host hover highlight
pointer-over (no OS cursor shape in cells). Mod buttons get click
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

Tested against the real thing: all 24 mods shipped in herdr-app's
`defaults/mods/` load and snapshot in rtui — see
[docs/mod-compat.md](mod-compat.md) (generated inventory +
golden shipped mods); the 2026-12-11 matrix is historical in
[docs/compat-test-report.md](compat-test-report.md).

## convert-mod: auditing a herdr-app mod

```sh
convert-mod path/to/herdr-app-mod.js -o converted.js
convert-mod path/to/mod.js --json --report report.json
```

The report lists four groups, each finding with line numbers and a
suggested replacement where one exists:

- **Supported** — works as-is
- **Converted** — rewritten (gpui imports → `"ratatui-shell"`)
- **Approximated** — pixel→cell styles, synthesized agents/spaces, …
- **Not supported** — no rtui equivalent (`.shadow_lg()`,
  `.on_mouse_down()`, …)

Nothing is silently dropped: unsupported chain links are removed and
unsupported statements commented out, both marked `TODO(convert-mod)`,
so the converted file still loads — verify with
`herdr-rtui --check --demo --mod converted.js`.
Exit codes: `0` nothing unsupported, `2` unsupported findings present,
`1` usage/IO error. It is a line-based scanner, not a full JS parser;
unknown methods are listed as not supported because the runtime no-ops
them.

## Headless protocol (refs #617)

`herdr-rtui --headless [--headless-socket <path>]` serves
frontends over an owner-only (`0600`) Unix socket, one JSON
object per line, same-machine only. The first frontend is the
VS Code-family extension in `vscode/` in this repo (refs
#620/#626; the `.vsix` ships with the rtui release/dev
assets at the matching version, no marketplace: spaces/panes tree, click to
focus, ask/send/handover/space/open-terminal commands, Mods view (universal mods), blocked
notifications, status bar, Open TUI escape hatch; it talks to
headless rtui, not directly to hc — see `vscode/README.md`).
The TUI registers as a frontend for the web dashboard
(refs #782, below); other protocol focus stays per-frontend.

- Default socket: `$XDG_RUNTIME_DIR/herdr-rtui/<session>.sock`,
  else `${XDG_STATE_HOME:-~/.local/state}/herdr-rtui/<session>.sock`.
  `--session`/`--socket`/config choose the hc session/socket as
  usual; the session name is validated before it becomes a path.
- Startup prints one line naming the socket + protocol version.
  A live socket is refused (never stolen); a stale socket file
  is removed and rebound. Ctrl-C/SIGTERM removes the socket.
- Never auto-launches hc, never serves demo data. No hc:
  `live:false`, empty machines/spaces/panes, a `diagnostic`
  list, and hc is picked up when it appears (hc events feed +
  ~2 s poll; bursts coalesce, and `snapshot.invalidated` is
  only pushed when the snapshot actually changed). Commands
  against a non-live snapshot error honestly, naming the verb.
- `--headless` cannot combine with `--demo`/`--check`/
  `--snapshot`/`--debug`/`--run-mod`/mod flags; the error names
  the conflict. `--headless-socket` without `--headless` errors.

Wire (v1, additive: commands joined in refs #626, version
stays 1). Requests carry any JSON `id`, echoed back; unknown
fields are ignored everywhere; lines are capped at 2 MiB
(overlong closes that client only). Command replies are
`{"type":"ok","verb":...}`; every failure is
`{"type":"error","error":"<named reason>"}` and the
connection stays open:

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
<- {"type":"event","event":"snapshot.invalidated"}
<- {"type":"event","event":"notify","pane":"t2","status":"blocked","label":"claude"}
-> {"id":3,"type":"teleport"}
<- {"id":3,"type":"error","error":"unknown verb: teleport"}
```

- `hello` with a version other than 1 is a named error. The
  `frontend` name is recorded per connection (trimmed, capped
  at 64 chars, default `frontend`) and used as the ask source
  and handover owner label. Frontends should hello first for
  capabilities.
- Machines: `local` synthesized like the sidebar, plus hc
  machines; `status` is `local`/`connected`/`unreachable`/
  `unknown`, `pane_status` the aggregate pane status.
- Spaces derived exactly like the TUI (machine + repo / exact
  dir / legacy name); `id` is `machine/{repo|dir|name}:<identity>`,
  stable across snapshots. No panes means no spaces.
- Panes: `address`, `label` (custom name wins), `cwd`
  (root cwd when observed, else launch cwd), `status`,
  `machine`, `space` (space id), `agent`. `agent` is `null`
  unless detection knows the kind or hc reported a live reach
  lease into the pane (`reach` `reading`/`co-working`,
  `reach_actor` the reaching pane); unknown fields inside
  `agent` stay `null`, never guessed.
- `frontend` in a snapshot reply is the requesting
  connection's own state (`name`/`focus`/`space`); focus and
  space are per-frontend, never shared. `handover` is `null`
  or `{"pane","owner","since"}` (one writer, below).

Commands (refs #626):

- `focus` `{"type":"focus","pane":"t1"}` — validate the pane
  exists, set this connection's focus (and its space to the
  pane's space). Reply `ok` + `pane`; a `focus.changed`
  event goes to this connection only. Unknown pane errors
  naming it.
- `space` `{"type":"space","action":"switch","space":"<id>"}`
  (`action` may be omitted) — switch this connection's
  current space only; other frontends are unaffected. Reply
  `ok` + `space`; `space.changed` to this connection only.
  This is a protocol verb, not a slash command.
- `ask` `{"type":"ask","text":"why?","pane":"t2"}` — `pane`
  optional: without it the target is the master agent of the
  current/focused space (focused agent first, else the first
  pane with a known agent kind); no known agent is an honest
  error, never a guessed shell. Delivered to the pane as
  `[ask · <frontend> · <space label> · human] <text>` (the
  TUI ask framing). Reply `ok` + target `pane`/`label`.
  Empty or over-64-KiB text errors. Ask is never blocked by
  handover (a question is not a takeover).
- `send` `{"type":"send","pane":"t1","kind":"text","text":"ls"}`
  — kinds: `text` (delivered as-is), `file`
  (`{"kind":"file","path":"/x/y.rs","text":"look"}` delivers
  `[file] /x/y.rs` plus the text on the next line; the server
  never reads the file, the payload is a reference), and
  `selection` (`[selection <path>:<start>-<end>]` header, then
  the text; path/range optional). Payload cap 64 KiB. One
  writer: sending to a pane handed over to a different
  frontend errors naming the owner; the owner may send.
- `handover` `{"type":"handover","action":"request","pane":"t1"}`
  / `{"action":"release"}` — one writer across frontends.
  Request grants when free (re-request by the owner moves the
  hold); held by another frontend it errors naming the owner
  and pane, never steals. Release is owner-only. Grant and
  release broadcast `handover.changed` to every client, and
  disconnecting releases the hold automatically.
- `open-terminal` `{"type":"open-terminal","cwd":"/x","space":"<id>"}`
  — spawn a real terminal through hc. Cwd precedence:
  explicit `cwd` (must exist and be a directory), else the
  focused pane's cwd, else the given/current space's dir,
  else hc's default. Reply `ok` + `cwd`, plus `pane` when hc
  reports the new address, else a `note` to watch
  `snapshot.invalidated`.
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

- Universal mods (refs #673): snapshot `mods[]` is
  the backend config catalog — every bundled/installed mod
  plus pinned/dir mods not installed where config can see.
  Each entry: `name`, `label` (manifest label/title, else
  name), `icon`/`ascii`, `source`, `badge`, `state`,
  `commands`, `error`. `badge` is `"!"` only for a broken
  manifest, a missing entry file, or a not-installed
  pinned/dir mod, else `null` — until a backend panel
  instance (below) runs the mod, when its live `setBadge`
  text replaces it (a mod running only in some TUI dock
  still keeps its badge in that process; never guessed).
  `state` is config truth: source (`bundled`/`installed`),
  `pinned`, `pinned-active` (remembered dock state),
  `dir-triggered`, plus `panel` while a backend panel
  instance runs; whether a mod is running in some TUI is
  unknown and not claimed. `commands` is
  `["open","panel"]` when the mod can really open, else
  empty with `error` naming why. The catalog is built at
  headless startup; a config change needs a restart.
  Project mods (refs #686): `.herdr-mods/` discovered from
  live pane cwds (nearest ancestor wins, same walk as the
  TUI) joins the catalog with `source:"project"`, `trust`
  (`trusted`/`untrusted`/`denied`/`changed`), `dir`
  (project directory) and `state` `project` + trust.
  Commands exist only when trusted with no error; the
  entry path is withheld before trust, labels are
  control-stripped, discovery runs no mod code, and every
  `mod` verb re-discovers/revalidates hash + trust before
  running anything (a changed/revoked mod is refused and
  its running panel stopped). Trust itself stays a TUI
  decision — no frontend prompt verb; untrusted/changed/
  denied errors name that. Same-name project mods from
  different dirs stay distinct: verbs accept `dir` beside
  `mod`, panel instances key on name + dir.
- `mod` `{"type":"mod","action":"open","mod":"<name>"}`
  (`action` may be omitted) — open a universal mod: a new
  hc pane running this binary with `--mod <name>` (session/
  socket ride along), so the mod runs once in a real rtui
  backend and every frontend sees the pane. Reply `ok` +
  `mod`/`label`, `pane` when hc reports it, else a `note`.
  Unknown mod, unknown command, or a mod with no `open`
  command errors naming it — never a silent no-op.
- Declarative panel (refs #673 slices B1+B2): a mod needs no
  new API — its existing `render()` tree is the panel.
  `{"type":"mod","action":"panel","mod":"<name>"}` starts
  (or reuses) one backend instance of the mod in headless
  (same QuickJS host as the TUI dock, unsandboxed like
  every mod; only catalog mods, project mods trusted only) and returns
  `panel:{mod,title,badge,rows,truncated}`: the tree
  flattened to `text` rows (bold/dim kept), `button`
  rows (`id` = the mod's action name, `label`, `active`,
  `disabled`), `input` rows (`id`, `value`, `placeholder`,
  `multiline`, `rows`), `image` rows (`alt`, `src` data
  URI) and nested `group` rows (`label`, `layout`
  row/column, `rows`; titled/`h_flex`/`div` containers,
  depth-capped — a large flowchart stays mod-level:
  cluster overview + button drill-in, not one huge tree);
  list/table become text rows, and `canvas` rows
  (`title`, `view_w`/`view_h`, validated `shapes`:
  line/circle/rect/points/path with subpaths, colors
  hex/named allowlist, numbers finite + clamped;
  normalized shapes stretch to the viewBox, circle
  radius is a fraction of the smaller dimension, path
  shapes letterbox uniform-scale like the TUI;
  consecutive same-style paths merge into subpaths).
  Canvas caps: 512 shapes / 8192 points per row —
  over cap is honest `unsupported` naming the counts,
  never a partial drawing; unknown shapes count in
  `dropped`. The VS Code webview renders canvas rows
  as inline SVG (re-validated client-side, no mod JS),
  so paint-clock ticks, example-canvas/example-paint
  draw, and gameboy shade-runs merge per shade
  (refs #686; gameboy key input is the joypad buttons,
  frame rate is slow-mo honest in the mod header).
  A `flowchart` node becomes a declarative `flowchart`
  row (sanitized nodes/edges + honest text; frontends
  that cannot paint it yet show the text, refs
  #690/#686). `pty_pane` nodes become read-only `pty`
  snapshot rows (refs #686: `terminal`, `title`, tail
  `lines` capped at 200 lines / 500 chars,
  ANSI/control stripped, `truncated_lines` flagged,
  `scroll` honoured, honest `note` — no input in the
  panel, open the terminal to type; live stream is a
  named follow-up). Headless read-polls only terminals
  an open panel shows (capped 16, last-good screen kept
  on empty/failed reads), so changed output pushes
  `panel.changed` like any data change. Images: inline svg
  sanitized (script/event/`javascript:` stripped) or an
  asset under the mod root (same refuse-`..` rule),
  raster png/jpeg/gif/webp magic-sniffed, 256 KiB cap —
  oversize/unknown/missing is `unsupported` naming why,
  never a remote fetch or a leaked path.
  `{"action":"panel-action","button":"<button>"}` clicks and
  `{"action":"panel-input","input":"<id>","value":"…"}`
  submits a field (set + submit, the TUI Enter path;
  value cleaned, 4096-char cap, newline only in textarea):
  the handler runs in the backend, reply carries the new
  tree + live `badge`, and `panel.changed` broadcasts to
  every frontend (one instance, shared counter).
  `close`/`quit` buttons stop the instance (`closed:true`).
  Panel verbs need no live hc. Row/text caps and control-
  character stripping apply server-side; unknown button
  errors. Effects: `setBadge` captured, `notify`
  broadcasts; copy/open-url/overlay/run/x-window are
  named in `ignored_effects`, never executed headless;
  async host requests (`herdr.hc`/`exec`/
  `llmComplete`/`worktree`/`bundle`, refs #686 async
  slice) run on the same bounded dispatcher (8
  workers, 64 outstanding) + executors as the TUI
  dock: typed hc allowlist (`terminal.run`/`wait`/
  `read`/`list`, per-method timeout caps, 256 KiB
  result cap) plus upstream argv `hc(args[])` via
  the discovered hc binary, argv-only exec (host
  never shell-interpolates, timeout/output caps),
  llmComplete provider/model/budgets from herdr-cm
  config with `api_key_env` names only (key values
  never enter mod JS, results, or the wire),
  worktree typed actions under the host worktree
  root, bundle typed ops with path jail. Per panel
  mod at most 4 in flight; excess and no-live-hc
  reject by name immediately, never a hanging
  promise. Execution is non-blocking (worker pool);
  results deliver on the panel host thread
  (generation-checked: hot reload/close drops stale
  deliveries) and the new tree pushes as
  `panel.changed`. Frontend supplies no params —
  mod JS does, same trusted-catalog model as the
  dock; project mods join the catalog trust-gated (above). Live data + ticker (refs #686 slice 0):
  panel instances are fed the same `HerdrData` the TUI
  dock gets (terminals/machines/output/status/space,
  home/config roots/prefix/help from config), refreshed
  on every hc snapshot change; headless has no global
  sidebar selection (focus is per-frontend), so
  `selected`/`active_space`/`focused` stay honest
  none/false and `workdir` follows the first pane's cwd,
  labelled as such (process cwd, labelled, when no pane
  cwd or no hc; `live:false` with empty terminals when
  hc is down — never demo). A background ticker polls
  running panel instances every 250 ms (host thread
  blocks with zero idle cost when no panel runs) and
  broadcasts `panel.changed` + `snapshot.invalidated`
  only when the tree/badge actually changed — clocks,
  progress and data boards advance without clicks, and
  a static panel never spams. Tick/data effects with no
  reply channel name not-executed effects in the event's
  `ignored_effects`. Example:
  `mods/example-panel` (counter + name input + image +
  group + badge).
- panel.html escape hatch (refs #770): a mod may declare
  `panel.html` beside its entry — sidecar
  `herdr.universal.json` wins, then a mod.json `universal`
  object, then the legacy mod.json `"panel": "panel.html"`
  string (example: `vscode/examples/example-panel-html/`).
  The backend serves it once on the `mod panel` reply as
  `panel_html: {html, label, hash}` (sha256 hex), or
  `panel_html: null` + a named `panel_html_refusal`
  (missing / oversize / escape / invalid declaration);
  action/input replies and `panel.changed` stay
  snapshot-only. The path must stay inside the mod dir
  (canonicalize + prefix check, symlink escape refuses),
  html is capped at 256 KiB (FIFO-safe capped reads), and
  project mods serve nothing until trusted. The VS Code
  extension renders served html in a sandboxed iframe
  (`allow-scripts`, never `allow-same-origin`, no remote
  code, SDK `herdrPanel.action/input/onSnapshot` only,
  actions allowlisted to declarative-tree ids) and pushes
  snapshots in via `postMessage` without rebuilding the
  host html on ticks (rebuild only on hash/id-set
  change). Refused html falls back to the declarative
  tree with the refusal shown, never blank; no
  declarative fallback is labelled **Partial (webview-only,
  no declarative fallback)** in the panel. Desktop VS Code
  GUI, Android WebView and herdr-app GUI are UNVERIFIED.
- Static universal verdict (refs #772): every mod is
  verdict by scanning its source (top-level .js, herdr.*
  references, builder/JSON-tree node kinds, relative
  sibling imports inside the mod tree) against the
  compat registry/vocabulary — no mod code runs, so the
  verdict is labelled static, capped at Compatible
  (never Full; Full needs the exercised trace), and the
  capping reasons are named per surface
  (rtui/webview/universal). Approximated/untested APIs
  cap Compatible; unknown/unsupported APIs, rtui-only
  APIs off-rtui, unsupported nodes, and panel.html
  without a declarative fallback (webview/universal)
  cap Partial. A broken manifest or missing entry is
  no verdict plus the error named. Shown as
  `uni:Compatible`/`uni:Partial`/`uni:—` in the TUI mod
  picker and `--list-mods`, verdict + reasons in the
  `--install-mod` review (before validation executes
  the candidate) and in `--check` for the resolved mod,
  as `verdict {rtui,webview,universal,scope:"static",
  reasons}` on headless `mods[]`, and in the VS Code
  Mods tree description/tooltip. Project mods verdict
  from the static read before trust; trust is shown
  first and still gates execution. Registry tables are
  generated (`scripts/mod-compat.py generate`); drift
  fails `check`, and the shipped-corpus static verdicts
  are gated against `compat/trace-baseline.json`
  (differences only by named dynamic reasons).
- Delivery (`ask`/`send` via hc `terminal.send`, spawn via
  `hc run`) runs on the requesting client's thread with no
  shared locks held: a slow pane can delay that client's next
  reply, never other frontends or the refresh loop.

Events: `snapshot.invalidated`, `notify` and
`panel.changed` broadcast to
every client (`notify` only on a transition into `blocked`;
already-blocked at connect is state, not a notify);
`handover.changed` broadcasts; `focus.changed`/`space.changed`
go to the owning connection only. Malformed JSON errors and
the connection stays open; unknown verbs always error.
Windows named pipe and remote access are later, UNVERIFIED.
The socket is never exposed to the network; remote frontends
will come through a separately authenticated bridge.

Try it: `herdr-rtui --headless` in one terminal (against a
running hc), then `python3 scripts/headless-test-client.py`
(stdlib only; `--wait 30` waits for the next pushed event,
`--send '<json>'` sends one extra raw line, e.g. a command).

## Web dashboard (refs #782)

The headless daemon is the dashboard brain; the browser is
its interactive face. The first TUI ensures the daemon
(auto-start, like hc), the daemon stays after the TUI
closes, and the TUI registers as a frontend so web focus
moves the real TUI and live mod badges show in the web.
Explicit stop: TUI menu or `herdr-rtui daemon-stop` (panes
keep running). A daemon from another build is named stale
with the restart route, never silently served.

- Always-on `127.0.0.1:47890` + token by default; next-free
  port fallback, actual URL in the TUI menu (open / copy
  link / rotate token / stop daemon) and in the page title
  (session named). All fallback ports busy = web off with a
  named error, TUI unaffected. Never LAN/public in v1.
- `"web": false` opts out. `"web": {"port": 47890,
  "static_dir": "~/site"}` overrides. The token persists
  per session in a `0600` file beside the headless socket;
  the copy link carries it in the URL fragment, first open
  swaps it for an HttpOnly cookie and cleans the address
  bar. Rotate kills old links and open sessions at once.
  Host/Origin are checked (DNS-rebinding defence). No-token
  page says to open/copy the link from the TUI menu.
- Sections, fixed order, stable rows: **Needs you**
  (blocked panes + needs-you cards + needs-you
  registered agents), **Now** (working agents,
  registered non-pane agents with last-seen/stale,
  reach, handover), **Spaces + machines** (local space
  rows link to their `/localhost/<slug>/` front door),
  **Reports**, **System** (hc live, daemon/web, broken
  mods, registered frontends). Live over WebSocket from
  the same headless snapshot — no second brain, the web
  never talks to hc directly. Source + stale are labelled.
- Interaction: read + focus + **Show rtui** + ack +
  declared approve/decline/choose, plus ask-the-space-agent
  from its own page (below). The one form is the
  Config Space tab below (safe keys only); no
  free-text send to an arbitrary pane, no
  terminal-in-browser, no generic exec. A generic
  blocked pane (no card) gets focus/ack only; no keys
  are ever guessed into a terminal.

**Show rtui** (refs #852) sits beside focus on
dashboard Needs-you/Now rows and the agent page:
clicking it first sends the existing `focus.request`
(the TUI moves to the pane in COMMAND, typing never
stolen), then the daemon raises that TUI's exact
terminal window and switches to its workspace. The
raise is direct in-process EWMH activation (DeskDive
`focus_window_by_id`): no `wmctrl` helper to install
(zero-install on a plain RHEL 8 desktop) and no
synthetic taskbar/window click, which could
toggle-minimize an already-active window. The TUI
registers its verified window identity with the
daemon (pid + process start time, so a reused pid is
never trusted; `WINDOWID` when the terminal sets
one; `DISPLAY`, required and parseable on both
sides; Wayland-session presence). A window is only
raised when ancestor-process ownership
(`_NET_WM_PID`) confirms it — a `WINDOWID` no
ancestor window confirms is unverified and refused,
never raised on trust, and never by title guessing.
Success means the window manager confirmed the
window active/focused, not merely that activation
was requested. Named outcomes, with the pane focus
still applied: no TUI registered (launching a
terminal is a later slice), missing/unverified
window identity, several TUIs with none uniquely
focused on the pane or several ancestor windows
(ambiguous),
desktop switch off / no desktop feature, Wayland
session, a different display, or the window manager
not confirming activation. Cards may declare a
`show-rtui` action with a `pane`, labelled
**Show rtui** by default. Real MATE/RHEL 8 verdict
is the owner's; Xvfb evidence is fixture-only.

Publish (agent/tool, same shape later for mods):

```sh
echo '{"id":"deploy","title":"Deploy?","status":"needs-you",
  "body":"ship it","actions":["approve","decline"]}' \
  | herdr-rtui publish-card - --wait
herdr-rtui publish-report report.md --id weekly --title Weekly --pane t3
herdr-rtui publish-html page.html --id status --title Status
herdr-rtui wait-action deploy --timeout 300   # then acks
herdr-rtui ack-action deploy                  # manual ack
herdr-rtui agent-register --id sidechat-r --name Mael \
  --topic "web dashboard review" --status working --space alpha
herdr-rtui agent-heartbeat --id sidechat-r --status needs-you
herdr-rtui agent-answer q-3-abc123 --text "test X failed, log line 42"
herdr-rtui web-info                           # URL + link
herdr-rtui web-rotate
herdr-rtui daemon-stop
```

Cards are declarative JSON: stable `id` updates in place,
title <=120, status `needs-you|working|done|info|error`,
body <=16KiB inline markdown only (bold/italic/code/
link/line breaks; no headings, tables, images, or raw
HTML), declared actions
`focus|show-rtui|ack|approve|decline|choose` (<=8, choose options
<=8), optional `ttl_secs`, <=200 cards/session. The brain
stamps real source + time; a publisher-supplied source is
ignored. Markdown reports <=256KiB render with the
shared renderer below, sandboxed (no scripts, no
external fetch; relative links stay plain text, there
is no jail to resolve them in). Published single-file HTML
<=1MiB serves sandboxed opaque-origin (no token/cookie
access, no external fetch in v1) with expiry + source
label. A configured `static_dir` serves under `/static/`
token-required, `index.html` for directories, no symlink
escape, no directory listing. Nothing outside the folder
or unpublished is ever served.

Space pages (refs #784): if a local space's working dir
(repo root / exact dir) contains a `pages/` folder, it
serves at `/localhost/<slug>/` — machine segment first
(other machines later), `<slug>` from the space label
(last segment, lowercased, non-alphanumerics collapse to
`-`, collisions get `-2`, `-3` in snapshot order; never
a filesystem path, unknown slug is a named 404). The
dashboard **Static pages** section groups them by space
(only spaces with `pages/`, stable order; the whole row
and each listed page are real links). Token-required,
jailed to `pages/` only (symlink/`..` escape refused),
`index.html` for directories, no directory listing,
content types like `static_dir`. Discovery is read-only:
`pages/` is never auto-created in your project, remote
spaces are absent (never faked), and configured
`web.static_dir` under `/static/` keeps working.
Renaming the folder or disabling per space is per-space
config (next paragraph); extra folders stay unbuilt.

Per-space config (refs #787): each space may
carry `<space>/.herdr/config.json` (like
`.vscode/settings.json`). Global `settings.json` is the
default layer; the space file overrides it for that
space. Discovery walks up from the space dir to the
nearest `.herdr/config.json`, stopping at `$HOME`
(`~/.herdr/config.json` applies only to the home space
itself). Opening a space never creates `.herdr/`; the
web editor creates it only on first save, and Reset
removes one key, never the file's other or unknown
keys. v1 safe keys only, no trust prompt because
nothing here can run code:

```json
{
  "color": "#39c5cf",
  "web": { "pages": true, "pages_dir": "pages" },
  "stack_default": false,
  "pinned_mods": ["clock"]
}
```

`color` (`#rrggbb`) wins over settings `space_colors`
in the dashboard and TUI sidebar (global
`space_color: false` still hides all identity colours).
`web.pages: false` stops serving that space's pages —
static content off, but the generated agent front door
and ask remain at `/localhost/<slug>/` (use global
`web: false` to turn web off);
`web.pages_dir` renames the folder and must stay inside
the space (absolute/`..`/symlink escape and `.herdr`
itself are refused). `stack_default` applies to a new
tab created while focused in that space; restored tabs
keep their saved flag. `pinned_mods` names installed
mods only and is stored/shown effective in the editor,
snapshot and `--check`; applying it to the TUI
status-bar dock is a named remainder, not yet built.
Env, commands, paths outside the space and unknown
keys are ignored with a named warning in the dashboard
and `--check` — never silently applied, and no
env/command/code ever runs from this file in v1. The
dashboard **Config** section is the default editor;
the daemon validates, applies live and writes the file.
`/config` in the TUI stays the global fallback over the
same schema; files stay the source of truth.

Global config (refs #787 slice 2): the Config
**Global** tab edits global `settings.json` — the
daemon-resolved path is shown, never client-supplied.
**Prefix** is press-to-capture: click **Press to
capture**, press the new chord (Esc cancels), or type
a chord and Save; the same validator as the settings
loader applies, so a plain key (it would steal typing)
and `ctrl+g` (the essential lock toggle) are refused
by name and never saved. **Theme** is a picker over
the presets plus `themes/<name>.json`; the other rows
are the same scalar toggles `/config` exposes. Every
row shows its source (`settings.json` / `default` /
`CLI` — a CLI flag still wins this run) and a Reset
that removes only that key. Unknown keys in
`settings.json` are preserved on every write, an
invalid existing file is refused and never clobbered,
and writes are atomic. Saves apply live in connected
TUIs (same reload as `prefix+Shift+r`); rows labelled
*restart to apply* (e.g. `start_mode`) say so instead
of faking it. Complex keys (`colors`, `hotkeys`,
`pinned_mods`, …) stay in `settings.json` by hand;
the keys editor is a later slice.

Markdown pages (refs #790): every `.md` file in
`pages/` renders as a readable page, and the
dashboard **Static pages** list includes `.md` files
too. `?raw=1` on any page URL shows the exact file.
The renderer is a GitHub-like hand-rolled subset (no
new dependency): headings with `#anchor` links,
bold/italic/strikethrough/inline code, links/images,
ordered/nested/read-only task lists, tables,
blockquote, horizontal rule, fenced code with its
language label (no syntax highlighting in v1), and
frontmatter hidden except `title:` (else the first
H1, else the filename, becomes the page title).
Rendered pages get a light nav — breadcrumb
space/file, **Raw**, **Dashboard** — and a table of
contents only when the document has at least 4
headings. Read-only in v1: edit the file, reload
(`no-store`), see the change; edit-in-web is later.
No new config: markdown is on by default,
`"web": false` still opts the whole dashboard out,
and per-space `web.pages: false` (refs #787) stops
that space's markdown/README serving and listing
too (`web.pages_dir` renames the folder the `.md`
pages are read from).

Link/image policy is local-first, the same in
reports: a relative target inside the jail works
(linked `.md` renders, `#heading` anchors jump), a
target escaping the jail or using `javascript:` /
`file:` renders as plain text, an external link
opens a new tab (`rel=noopener`), an external image
is never auto-loaded (alt text + click-to-open), and
`data:` images are allowed.

Root README fallback: a local space with no
`pages/index.html` and no `pages/README.md` but a
root `README.md` (then `readme.md`) renders that
README at `/localhost/<slug>/` and appears in
**Static pages** — index precedence is
`pages/index.html` > `pages/README.md` > root
`README.md` > the generated agent front door
(refs #789). The root README serves **referenced
files only**: assets/docs it links (and, through a
linked `.md`, that document's references) serve;
an unreferenced direct path is a 404, dotfiles and
`.git` never serve, symlink escape is refused, the
16MiB cap and token still apply, and the dashboard
listing never names unreferenced files.

Raw HTML is split by trust. `pages/*.md` is explicit
publish, exactly like `pages/*.html`: raw HTML in it
passes through, scripts included — only put markdown
there that you would publish as HTML. A root README
and published reports get a safe subset instead
(`details`/`summary`/`br`/`kbd`/`sub`/`sup` and
`p align`, links/images through the policy above;
`script`/`style`/`iframe`/`form`, event handlers and
`style`/`class`/`id` attributes are stripped or
escaped) under a strict CSP (`default-src 'none'`,
images self/`data:` only); reports keep their
sandbox. A referenced `.html`/`.svg` asset from a
root README serves sandboxed so it cannot run script
on the dashboard origin. A configured `static_dir`
renders `.md` the same explicit-publish way.

Agent detail (refs #786): Needs-you and Now rows are
real links to `/localhost/agent/<slug>/` (slug = agent
kind/label + pane address, stable while the pane lives;
unknown slug is a named 404). The detail page is the
agent center for one pane: status + how long the daemon
has seen it in that status, space/machine, blocked
reason (the matching needs-you card title, or honestly
unknown), handover owner when held, the space `pages/`
link when one exists, and the cards/reports declared
for that pane. Matching is declared only: publish with
`"pane": "<address>"` on a card/report/html page (or a
card focus/ack action naming the pane); unmatched items
stay on the dashboard, never guessed onto an agent.
Actions are the same declared set — focus, ack for a
generic blocked pane, approve/decline/choose only where
a card declared them (publisher wait/ack, one click
wins). No send-text, no terminal-in-browser, no exec,
no guessed keys. Live over the same WebSocket snapshot;
a closed pane renders agent-unknown, never stale truth.

Approve/choose delivery is declared-action callback only:
the publisher waits (`publish-card --wait` or
`wait-action`) and must ack. The brain records actor +
state `pending -> delivered -> acked/done`, or
`failed`/expired named on the card with buttons disabled —
never fake success. One click wins; a second sees
already-answered.

`register-frontend`, `publish-card`, `publish-plan`,
`publish-report`, `publish-html`, `wait-action`, `ack-action`,
`web-rotate`, `daemon-stop`. Snapshot gains `web`, `cards`,
`plan_items`, `plan_sources`, `reports`, `html_pages`,
`static_pages`, `agents`, `space_configs`, `frontends`,
`core_acks`.

UNVERIFIED: Windows/macOS/Android/GUI/LAN/phone for the
web dashboard; Windows daemon transport is named
unavailable, never faked.


## Diagnostics

```sh
herdr-rtui --help                    # grouped flags + examples
herdr-rtui --version
herdr-rtui --check [--demo] [--mod <path>] [--config <path>] [--no-config]
herdr-rtui --snapshot --demo         # one 100x30 frame as plain text
herdr-rtui --changelog               # embedded changelog, plain text
herdr-rtui --report-issue            # bug-report diagnostics + issue URL
herdr-rtui --skill                   # agent-readable skill text
convert-mod --help
```

`--check` and `--snapshot` need no TTY and terminate promptly (timers
are not waited on), which makes them CI- and agent-friendly. Exit
codes: `0` ok, `1` runtime/mod error, `2` unknown argument.

### Report an issue

Something broken? Step by step:

1. Run `herdr-rtui --report-issue`. It probes like `--check`
   (never launches hc) and prints markdown diagnostics — version,
   OS/arch, hc connected or the demo reason, socket candidates
   tried, config summary, mod, terminal/machine counts — plus a
   prefilled new-issue URL. Exit code `0`; safe to pipe.
2. Open the prefilled URL, or paste the markdown into
   <https://github.com/jshawnwang/herdr-rtui/issues/new>.
3. Add what you did, what you expected, and what happened. A
   `--snapshot` frame helps for layout bugs.

The report contains no terminal contents, no environment
variables, and no secrets (home paths are shortened to `~`), and
nothing is sent automatically — you review and paste it yourself.
In-app, by default — no mod to load: the `≡` menu has a
**report issue** row (the tab-bar button was removed,
refs #398; whatever mod is open, or none),
the `herdr` dashboard mod has the same button. Both copy
the prefilled issue URL
(diagnostics included) and open it in your browser; review,
add what happened, and submit it yourself. For the fuller
guide page, `herdr-rtui --mod mods/report-issue/mod.js` (or
the `layouts/report-issue.json` preset /
`mods/layout-report-issue`) shows this session's
version/status with **Report issue**, **[ Copy
diagnostics ]** (markdown only), and a privacy note. Host bindings for mod
authors: `herdr.reportIssue()` → `{markdown, url}`,
`herdr.copyText(text)` (OSC 52), `herdr.openUrl(url)`
(https only, validated by the host). For help panels,
`herdr.helpSections()` returns the host-built shortcut
sections behind the `prefix+?` overlay (configured prefix +
your keys.json bindings) and `herdr.prefix()` its display
label — render those (as `mods/example-help` does) instead
of hard-coding a key list or Ctrl+B in a mod.

## Troubleshooting

**It shows demo / no real terminal.**
Demo means no `hc` socket answered and auto-launch did not fix it
— the tab bar says `○ no hc` / `○ demo`;
the status bar says why (`install hc`,
`auto-launch failed`, or `socket not answering`). Step by step:

1. Just run `herdr-rtui` (no `--demo`): with auto-launch on
   (default) it runs `hc server start` once, opens with a
   `starting shell…` pane, and the shell appears when ready
   (slow shell startup is OK). Still demo? Read the
   status-bar reason.
2. `herdr-rtui --debug` — full discovery trace (env, socket
   candidates with failure stage, other session sockets, hc
   binary search in upstream order, auto-launch reproduced
   with captured output). `herdr-rtui --check` never launches;
   it reports config + probe only.
3. `hc not found — install hc`: download herdr-core from
   <https://herdr.dev/> and put `hc` on `PATH` (or beside
   `herdr-rtui`, or in `~/.local/bin`), or point
   rtui at the binary: `"core": "/path/to/herdr-core"` in
   settings (the upstream herdr-app key; also read from the
   herdr-app home settings), `"hc_path": "/path/to/hc"`,
   `--hc-path /path/to/hc`, or `$HC_BIN`.
4. `hc server status` — is the core running? Manual start:
   `hc server start`, then `hc run --bg --name shell sh`,
   then `hc ls` lists it.
5. Socket at another path/session? `HC_SOCKET=/path/to/default.sock
   herdr-rtui --check`, or `--socket <path>` / `--session <name>`
   (session must match the running core).
6. When `--check` says `hc connected (<socket>)`, run `herdr-rtui`
   (without `--demo`): sidebar lists real terminals, start is COMMAND,
   `i`/`Enter` or click inside the pane enters TYPE, typing reaches
   the program, prefix or click outside returns to COMMAND. In demo
   the same keys work, but lines only echo.
7. Don't want auto-launch? `"auto_launch_hc": false` in settings
   or `herdr-rtui --no-auto-launch`.

On Windows the same flow runs via `hc connect` stdio
`\\.\pipe\herdr-core-<user>-<session>.sock` (refs #719);
`--check` names the pipe when connected. Real-device run is
still UNVERIFIED.

**Mod does not load / old tree stays.**
That is by design on error: last good tree kept, error in status bar.
Run `--check --mod <path>` for the full error. Common causes: unknown
bare import (only `herdr`, `ratatui-shell`, `gpui-kit`, `gpui-base`,
`gpui`, and relative files exist), missing relative file, syntax
error, unsupported host API call, or imports in a
`--no-default-features` build (use a JSON-tree mod there).

**Config change has no effect.**
`--check` prints sources read and applied/recognized/unknown keys.
Remember precedence: CLI > `--config` file > rtui home > herdr-app
home. A key in the recognized list (font, sounds, zoom, …) is accepted
but has no cell equivalent. Malformed JSON is reported with the file
path and that layer falls back.

**Keys do nothing / typing is stolen.**
Check the mode pill: `TYPE · <thing>` or `COMMAND · <thing>`
(first run: `COMMAND · i or click pane to type`). In COMMAND,
`i`/`Enter` or click inside a pane enters TYPE; unknown keys hint
and never leak to the pane. In TYPE plain keys reach the program
unchanged; prefix or click outside returns to COMMAND. Plain `Tab`
cycles focus in COMMAND and belongs to the program in TYPE.
`Ctrl+B` then `q` quits (plain `q` does not). Check `keys.json` conflicts and `hotkeys` disable/remap in
settings; `--check` lists accepted/ignored bindings and mod hotkeys.

**Send seems slow or fails.**
`terminal.send` is paste + Enter with hc-side draft/quiet waits
(up to ~60 s for a person's draft, ~3 s quiet); it runs off the UI
thread and the status bar reports `sending…` / `sent` / `send failed`.
A blocked program is refused by hc.

**Events stuck reconnecting.**
Status bar shows the reason; reconnect uses backoff (0.5 s → 10 s) and
45 s of heartbeat silence also reconnects. Check the hc socket/session
as above. Demo mode never subscribes.

**Gatekeeper / SmartScreen warning.**
Binaries are unsigned for now; verify `SHA256SUMS.txt`, then use your
OS's "open anyway" flow, or build from source.

## FAQ

**Does it need a GPU / display server?** No — character cells only,
works over SSH and on headless machines.

**Does it start or manage hc?** It auto-launches hc once at TUI
startup if no socket answers (`hc server start`, then the first
shell asynchronously behind a `starting shell…` pane; disable
with `auto_launch_hc: false` / `--no-auto-launch`).
`--demo` / `--check` / `--snapshot` never launch, and it does not
manage/stop the core afterwards.

**Can I use my herdr-app config and mods?** Config yes (same files,
subset applied, rest reported). Mods mostly: compat layer runs
herdr-app-style mods with degradation, and `convert-mod` audits what
will not carry over. All 24 shipped herdr-app mods load.

**Is typing raw keystrokes?** Yes for the selected live
terminal: framed `terminal.attach` + VT grid, like a normal
shell (vim/less included). Line-based draft + `terminal.send`
remains only as the labelled fallback (demo, attach
unavailable, main-place mod layouts).

**Where do agents learn this?** `herdr-rtui --skill` prints the agent
skill; the same text lives in `skills/herdr-rtui/SKILL.md`.

## Credits / inspiration

- [Zellij](https://zellij.dev/) — pane border style and stack mode inspiration.
- [herdr-app / herdr-core](https://herdr.dev/) — the app/core this
  client complements; source of the config/mod formats.
- [Ratatui](https://ratatui.rs/) — the character-cell UI library.
- [Gemini](https://gemini.google.com/) (Google) — the project
  idea was shaped in conversation with Gemini / Google AI Mode,
  and Gemini later suggested the Critic → Evidence → Fix loop
  behind the self-review / `verify-real.sh` gate (see
  [self-review.md](self-review.md)). Thank you.
- [pairmux](https://github.com/treeleaves30760/pairmux) — persistent
  terminals for AI coding agents with human takeover/hand-back,
  by a colleague and good friend; a design we learn from, see
  [pairmux-learning.md](pairmux-learning.md).

## Feature tour, step by step

Numbered walkthroughs for each feature above. Demo mode needs no
`hc`; steps that need a live core say so.

### #1 ES imports
1. Run `herdr-rtui --demo --mod mods/example-imports/mod.js`.
2. Open `mods/example-imports/mod.js`: it imports from `"herdr"`,
   `"ratatui-shell"`, and `./helper.js`.
3. Edit `helper.js` and save — the TUI hot-reloads (imported files
   are watched); break it on purpose and the last good tree stays,
   with the error in the status bar. `Esc` clears the sidebar filter, `Ctrl+B` then `q` quits.

### #2 PTY pane
1. Run `herdr-rtui --demo` (or plain `herdr-rtui` against live hc).
2. Start Focus is Pane. `prefix+Esc` to Sidebar, `j`/`k` select
   a terminal there, plain `Tab` cycles Sidebar/Mod, `Enter`
   jumps to the Pane, or click a pane (sidebar click selects).
3. Type a line and press `Enter` to submit it (`terminal.send`:
   paste + Enter; in demo it echoes). Pane Tab/Esc are reserved
   for the program; `prefix+Esc` back, `Ctrl+B` then `q` quits.
   Pasting (bracketed paste) inserts text into the line — newlines
   and tabs become spaces, nothing is submitted or refocused until
   you press `Enter`; paste outside the pane is ignored with a
   status note.
4. Live pane is raw attach (real cursor/keys); demo/fallback
   is labelled draft + polling.

### #3 Real hc
1. Run `herdr-rtui` — it auto-launches hc if no socket answers
   (or start herdr-core yourself first).
2. Run `herdr-rtui --check`; look for `hc: hc connected (<socket>)`.
   `demo data (<reason>)` means no socket answered — read the reason.
3. Wrong session? `herdr-rtui --check --session <name>` or
   `--socket <path>`. End-to-end kit: `scripts/test-real-hc.sh`.

### #4 Async mods
1. Run `herdr-rtui --demo --mod mods/example-async/mod.js` and watch
   the clock/counter tick (render function + `setInterval`).
2. In your own mod: `export default function render() { ... }` plus
   `setTimeout`/`setInterval`/`sleep(ms)`; top-level `await` works.
3. Limits: ≤64 timers, intervals ≥50 ms, no fetch; async host
   calls via typed `hc()`/`worktree()` and upstream-shaped
   `exec()` (caps, live TUI only; demo/check/snapshot reject).

### #5 Compat
1. Run `herdr-rtui --demo --mod mods/example-compat/mod.js` — a
   herdr-app-style `View` + fluent chains mod, in cells.
2. Point `--mod` at a herdr-app mod; GPU-only calls (shadows)
   degrade as no-ops, hover/rounded/opacity approximate in cells, unsupported host APIs (`run`,
   `child_process`) throw a clear error instead of crashing;
   `exec()` runs in the live TUI and rejects in demo.

### #6 Live events
1. With hc running, run `herdr-rtui`; status bar shows `events: live`.
2. Create/finish a terminal in hc — sidebar and mods refresh
   automatically, selection preserved. Reconnect is automatic with
   backoff; demo mode never subscribes and says so.

### #7 convert-mod
1. Run `convert-mod path/to/herdr-app-mod.js -o converted.js`.
2. Read the four groups (Supported / Converted / Approximated /
   Not supported) with line numbers; unsupported code is marked
   `TODO(convert-mod)`, never silently dropped.
3. Verify: `herdr-rtui --check --demo --mod converted.js`.
   Exit codes: 0 clean, 2 unsupported found, 1 usage/IO error.

### #8 Config
1. Run `herdr-rtui --check` and read applied/recognized/unknown keys.
2. Edit `~/.config/herdr-rtui/settings.json` (rtui home wins over
   `~/.config/herdr-app`), e.g. `{"theme": "ink", "sidebar_width": 24}`.
3. Re-run `--check` to confirm; CLI flags beat files, `--no-config`
   ignores them all. See the settings table above.

### #9 Legacy hotkeys
1. Run `herdr-rtui --demo --mod mods/legacy-hotkeys/mod.js`.
2. Press `ctrl+b` then `n`/`p` (next/prev), `1`–`9` (select),
   `?` (help), `q` (quit). Change prefix with `"prefix"` in settings.

### #10 Windows / macOS
1. Download your archive from the releases page; verify
   `SHA256SUMS.txt`.
2. macOS: `./herdr-rtui --check` against a running hc (Unix socket).
3. Windows: `herdr-rtui.exe --demo` — live-hc transport is not
   verified yet, so Windows is demo-only for live data; mods, config,
   and `convert-mod.exe` work. Binaries are unsigned (Gatekeeper /
   SmartScreen may warn).

### #11 Guide + skill
1. `herdr-rtui --help` — grouped flags and examples.
2. `herdr-rtui --skill` — agent-readable skill text (same as
   `skills/herdr-rtui/SKILL.md`). This guide is the human version.

### #12 Mouse copy
1. Run `herdr-rtui --demo`; left-drag over any frame text.
2. Release — selection copies via OSC 52, status shows `copied N chars`.
3. `Ctrl+C`/`y` re-copies, `Esc` clears; same-cell click still
   presses mod buttons. Fallback: Shift+drag (terminal selection).

### #13 Gallery
1. Open <https://jshawnwang.github.io/herdr-rtui/gallery.html> — all 25
   mod entries (24 runnable + the converter fixture) previewed
   from real `--snapshot --demo` frames.
2. Copy a card's run command and paste it in a terminal.

### #14 Changelog viewer
1. `herdr-rtui --changelog` prints the embedded changelog.
2. `herdr-rtui --demo --mod mods/changelog/mod.js` for the in-app
   viewer; click a version or `ctrl+b` then `]`/`[`.

### #15 Layout presets
1. Try each: press `prefix+L` in the TUI to cycle layouts, or
   `herdr-rtui --demo --mod mods/layout-<name>/mod.js` for
   `herdr`, `terminals`, `code`, `board`, `pasture`, `1998`.
2. To make one default: set
   `{"layout": "<name>", "mod": "layout-<name>"}` in settings
   (copy `layouts/<name>.json` to `<home>/layouts/` only to
   customize it; the copy shadows the bundled preset).
   Layout structure is not applied; the mod is the layout.

### #16 Files + git diff
1. Run `herdr-rtui --demo --mod mods/files-diff/mod.js` (labelled
   demo fixture) or against live hc for the selected terminal's cwd.
2. Click a file/directory; `ctrl+b` then `d` toggles preview / git
   diff, `u` goes up. Read-only and path-guarded; unstaged diff only.

### #17 Flowchart
1. Run `herdr-rtui --demo --mod mods/example-flowchart/mod.js`.
2. Click a node (or `ctrl+b` then `]`/`[`) for its detail panel;
   stage counts come from live `agents()` when connected.
3. Edit its `NODES`/`EDGES` arrays to chart your own process.

### #18 Zellij borders + padding
1. Run `herdr-rtui --demo` — rounded connected borders, title in the
   top border, focused pane accent, tight (padding 0) by default.
2. Try `--border-style plain|heavy|double|none` and `--padding 1`.
3. Persist in settings: `{"border_style": "rounded", "padding": 0}`;
   colors via `colors.border` / `colors.border_focus`. Hide the bars
   with `--no-tab-bar` / `--no-status-bar` (or `show_tab_bar` /
   `show_status_bar`: false).

### #19 Termux
1. Prebuilt: extract `herdr-rtui-<tag>-aarch64-linux-android.tar.gz`
   (from v0.2.0) in Termux and run `./herdr-rtui --demo`. It is the
   no-QuickJS (JSON-mod) build.
2. Full JS: `pkg install git`, clone the repo,
   `sh scripts/install-termux.sh`, then `herdr-rtui --demo`.
3. Small screen: `"sidebar_width": 18`, `"border_style": "none"`.
   For live hc, SSH to a machine running hc + rtui (see above).
