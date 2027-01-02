# Upstream alignment: herdr-rtui vs herdr-app

Audit for issue #45, 2026-12-12. Source: public GitHub API tree of
`herdrdev/herdr-app` (`master`, 1,735 paths) plus raw `Cargo.toml`,
`AGENTS.md`, `api/herdr.d.ts`, `docs/mods.md`, `justfile`, and
`.github/workflows/ci.yml`. No upstream code was cloned or vendored.

Goal: keep herdr-rtui shaped like herdr-app where the shape is shared
(config, mods, API surface, naming, workflow), so a future merge-back
upstream is a move, not a rewrite — while keeping the deliberate
difference: Ratatui character cells instead of GPUI pixels, for
headless / no-GPU machines.

## Short answer

Yes, mostly. Config paths, mod layout, license, changelog/agents/skill
conventions, and the QuickJS mod model already follow herdr-app. The
divergences are: crate naming (`ratatui-shell` vs `herdr-shell`),
no root package / `src/` app crate, shipped defaults at repo root
(`mods/`, `layouts/`) instead of `defaults/`, no locked `api/*.d.ts`,
Rust edition 2021 vs 2024, and a few missing community files
(`CONTRIBUTING.md` added with this audit; `SECURITY.md`, issue
templates, `deny.toml`, `justfile` still missing).

## Mapping

| Area | herdr-app | herdr-rtui | Status |
| --- | --- | --- | --- |
| License | Apache-2.0, root `LICENSE`, `license.workspace` | Apache-2.0, root `LICENSE`, workspace license | aligned |
| Workspace | Root package `herdr-app` + `crates/ghostty-sys`, `crates/herdr-shell`; vendored GPUI excluded | Virtual workspace: `crates/herdr-rtui`, `crates/ratatui-shell`, `crates/convert-mod` | close — same `crates/` idea, no root `src/` app |
| App entry | `src/main.rs` + modules (`settings.rs`, `keys.rs`, `layout.rs`, `mods.rs`, `hc.rs`, `terminal.rs`, …) | `crates/herdr-rtui/src/{main,config,hc,tests,layout,header,command,space,sidebar,status,draw,cli,agent,picker,chrome,app,host,pane_io,input,run_tui}.rs` (main.rs 241 lines after the domain-module split, refs #653) | close — same names where shared (`hc`), `config` vs `settings`/`keys` split |
| Shell / mod engine | `crates/herdr-shell` (QuickJS engine, host API, component registry) | `crates/ratatui-shell` (loader/render/workspace) | divergent name, same role — rename candidate, see steps |
| Terminal backend | `crates/ghostty-sys` + GPUI/wgpu vendored | crossterm + ratatui, no GPU | divergent by design — do not change |
| Mod API types | `api/herdr.d.ts` + `api/gpui-kit.d.ts`, locked copies in `api/released/`, compat check in CI | No `api/`; API documented in guide/skill, compat via converter report | divergent — biggest merge-back gap |
| Shipped defaults | `defaults/{mods,layouts,themes,keys.json,keys.macos.json,programs.json,AGENTS.md,herdr.d.ts}` built into app, written to app home | `mods/`, `layouts/` at root; `config.example.json`, `keys.example.json`; themes are built-in presets | close content, divergent location/naming |
| Mod format | `defaults/mods/<name>/{main.js,mod.json}` | `mods/<name>/{main.js,mod.json}` | aligned — `main.js` is the canonical entry (#132) |
| Layouts | `defaults/layouts/{main,terminals,win98}.json` | `layouts/{herdr,terminals,code,board,pasture,1998}.json` | aligned concept, own preset names |
| App home / config | `~/.config/herdr-app` with `settings.json`, `keys.json`, `themes/`, `layouts/`, `mods/` | Own home `~/.config/herdr-rtui` with the same structure and file names/keys, rtui extensions marked; the herdr-app home is not layered or auto-loaded — sharing is import-only | aligned — own home, import-only (explicit import flow tracked in #132) |
| Keys | `defaults/keys.json` + `keys.macos.json`, chord → command | `keys.example.json`, herdr-app chord spelling parsed | close — no macOS variant file |
| Agent docs | Root `AGENTS.md`, `defaults/AGENTS.md` written to user home, `src/SKILL.md` via `--skill` | Root `AGENTS.md`, `skills/herdr-rtui/SKILL.md` via `--skill` | aligned idea, skill path differs |
| Docs | `docs/{mods,commands,labels,security}.md`, guide is `defaults/AGENTS.md` | `docs/user-guide.md` + gallery/report pages | close |
| Community files | `CONTRIBUTING.md`, `SECURITY.md`, `.github/ISSUE_TEMPLATE/{bug,mod-api,config}.yml`, `dependabot.yml` | PR template only (CONTRIBUTING added in this audit) | divergent — cheap to fix |
| CI | `.github/workflows/{ci,release}.yml`, pinned Rust 1.95.0, cargo-deny, concurrency cancel | `test/snapshot/pages/npm-publish/release.yml`, no toolchain pin, no deny | close — naming/pinning differ |
| Rust edition | 2024, `publish = false` workspace | 2021 | divergent — bump when toolchain allows |
| Style config | No `rustfmt.toml`/`clippy.toml` (defaults), `justfile` task runner, `deny.toml` | No rustfmt/clippy config (defaults), scripts/ + workflows | aligned on style defaults |
| Tests | Root `tests/` integration (api_lock, kitchen_sink, skill, commands) + crate tests | Unit tests in crates, snapshot CI over every mod | close — no root integration dir |
| Distribution | `distribution/` installers, `scripts/install-*` | GitHub Releases + npm package + Termux script | close, different channels |

## What NOT to change

- **Ratatui vs GPUI.** No GPUI/wgpu/X11/Wayland dependency, no pixel
  layout, no vendored crates. That is the product difference.
- **Cell approximations.** Pixel→cell conversion, unsupported-API
  reporting in the converter, and demo fallback stay honest limits,
  not upstream-parity bugs.
- **rtui config extensions** (`border_style`, `padding`,
  `auto_launch_hc`, …) stay, marked as extensions; upstream keys keep
  upstream meaning.
- **Tab = pin (slice 2).** herdr-app tabs are layout containers;
  rtui additionally lets a tab *be* a pinned pane (`⚑
  machine·name`, persisted `pinned_tabs` settings extension,
  unavailable state when the machine/pane is gone). Deliberate
  divergence, owner-chosen: pinning a pane cross-machine into
  the tab bar is the rtui workflow; the sidebar hierarchy
  (machine -> spaces -> panes) stays herdr-app-shaped.
- **Own preset/mod names** where they are rtui features (report-issue,
  flowchart, Zellij-style borders). Alignment is structure, not
  feature removal.

## Small-PR alignment steps, ordered

1. **Community files** (docs only): `SECURITY.md`,
   `.github/ISSUE_TEMPLATE/{bug,mod-api}.yml`, `dependabot.yml`.
   (`CONTRIBUTING.md` landed with this audit.)
2. **`api/herdr-rtui.d.ts`**: declare the mod API rtui actually
   implements, generated/checked against the loader; note per-symbol
   parity with `api/herdr.d.ts` (implemented / approximated /
   unsupported). Later: `api/released/` lock + CI compat check,
   mirroring upstream `just api-update` / `api-bless`.
3. **Mod entry filename**: accept `main.js` everywhere (already partly
   true), then rename shipped `mod.js` → `main.js` mod by mod with
   snapshot evidence. Keep `mod.js` as a fallback alias.
4. **`defaults/` layout**: move shipped `mods/` + `layouts/` under
   `defaults/` with `defaults/keys.json` (+ `keys.macos.json`) and
   `defaults/themes/*.json` extracted from built-in presets; keep
   root paths working for one release. Bigger move — own PR, gallery
   and release packaging updated together.
5. **Split `main.rs`** along upstream module lines where natural
   (`settings`/`keys` out of `config.rs` only if it stays simpler;
   otherwise keep `config.rs` and document why).
6. **Edition 2024 + toolchain pin** in CI (`RUST_TOOLCHAIN` env like
   upstream), `publish = false` on workspace packages that are not
   published to crates.io.
7. **Rename `ratatui-shell` → `herdr-shell`** only if upstream
   merge-back becomes real: it is the highest-churn, lowest-value
   rename today (imports, docs, gallery, skill). Until then, document
   the equivalence: ratatui-shell is rtui's herdr-shell.
8. **`justfile`** mirroring upstream task names (`check`, `test`,
   `api-update`) wrapping existing scripts, if contributors ask.

Each step: issue first, small PR, CI green (or Signoff v1/v2
local evidence per AGENTS.md), squash merge, how/why
comment before closing — same workflow as the rest of the repo.

## Mod trust model

Owner decision (#119): hr follows upstream herdr-app trust instead of
inventing capability grants. A mod installed in hr's own home
(`~/.config/herdr-rtui/mods/<name>/main.js`) is trusted code — there is no
capability declaration in `mod.json`, no per-API grant prompt, and no
trust-by-source tier. The herdr-app home is not layered or auto-loaded;
sharing a mod is import-only, so installing it into hr's home is the trust
decision. Honestly, this is not a sandbox: only install mods you trust.
`run` stays denied (`PermissionDenied`). `exec` matches
upstream `herdr.d.ts` since #353 (argv, real env,
`{code, stdout, stderr}` + rtui `truncated` flag, 8 MiB/stream,
timeout 30 s/600 s cap, `options.on` rejected unverified
#71, demo/check/snapshot reject where upstream check runs
init for real).

Protections that have landed, keeping untrusted code from running or
acting unprompted:

- cwd mods never auto-run: a mod in the current directory (or a parent)
  is not loaded unless it is installed in hr's own home (#120, PR #144).
- `openUrl`/`copyText` effects are gesture-bound: a mod cannot fire them
  from a timer or background callback, only from a user gesture (#121,
  PR #145).
- Install review precedes execution: `--install-mod` shows what will be
  installed and validates it without side effects before anything runs
  (#122, PR #147).

Remaining gaps, tracked honestly rather than papered over:

- #103: hardening still open around hostile launch environments and mod
  reach (e.g. relative `PATH`/`$SHELL` handling, import containment, and
  `readFile` scope). The landed protections above narrow it; they do not
  close it.
- #132: the explicit import flow from a herdr-app home (and the remaining
  own-home structure work) is not built yet; until it lands, importing is
  a manual copy into hr's own home, which is itself the trust decision.


## Vendored herdr-shell sync automation (#193)

`vendor/herdr-shell/` is a pinned, patched copy of upstream
`crates/herdr-shell` (pin in `vendor/herdr-shell/UPSTREAM.toml`,
local changes in `patches/herdr-shell/*.patch`). The daily
`upstream-sync` workflow keeps it current without silent drift:

- Clean drift (patch stack applies, forbidden-deps guard,
  workspace check, headless tests, and vendor size budget pass,
  diff allowlist validated): one updating sync PR on
  `bot/upstream-sync-herdr-shell`, regenerated from `main`
  daily, which then squash auto-merges itself (owner decision
  2026-12-22, refs #602; supersedes the #193 human-merge
  non-goal for the clean path). Auto-merge is fenced to that
  bot branch, the exact head SHA the gates ran on, and an
  unmoved `main`. The `pin_rev` advance is recorded in the PR
  body and merge commit — never silent. The full platform
  matrix stays human-dispatched, not a daily gate.
- Broken drift (patch, guard, check, test, or size failure, or
  auto-merge refused): no merge; one updating
  `upstream sync drift: herdr-shell` issue carries the report
  for a human patch-stack rebase. Nothing is forced.
- No relevant drift (upstream moved outside the vendored crate
  and its manifests): quiet, pin not advanced, moot sync PR
  closed.
- The bot diff is allowlisted to `vendor/herdr-shell/**` +
  `Cargo.lock`. It never pushes workflow files, scripts, or
  patches, so its token needs no workflow permission; upstream
  workflow changes are flagged in the PR/issue as a manual path.
- `scripts/upstream-sync-canary.sh` remains the read-only
  detect-and-report half; `scripts/upstream-sync-apply.sh` is
  the write half the workflow uses (fixture-tested by
  `scripts/test-upstream-sync-apply.sh`).

### Sync token setup (`UPSTREAM_SYNC_TOKEN`)

The workflow publishes the sync PR / drift issue with the
`UPSTREAM_SYNC_TOKEN` repository secret when set, and falls back
to the default `github.token` when it is not. The fallback works,
but GitHub suppresses `pull_request` workflow triggers for PRs
created with `github.token`, so a fallback sync PR gets no
automatic PR CI; the workflow's own guard/check/test/size steps
on the exact sync tree are the auto-merge gate either way.
Setting the secret makes sync PR CI run automatically (direct
merge may then queue as GitHub auto-merge until required checks
pass). Create it once, as the repo owner:

1. Create a fine-grained personal access token: GitHub profile
   picture -> **Settings** -> **Developer settings** ->
   **Personal access tokens** -> **Fine-grained tokens** ->
   **Generate new token**
   (<https://github.com/settings/personal-access-tokens/new>).
   - Token name: `herdr-rtui upstream-sync`
   - Expiration: 90 days is a reasonable balance; rotate before
     it expires (GitHub emails a reminder). An expired token
     still occupies the secret, so publish steps fail loudly on
     the next drift instead of falling back — a failed daily
     run is the signal to rotate.
   - Resource owner: the account that owns this repo.
   - Repository access: **Only select repositories** -> this
     repo only.
   - Repository permissions, exactly these and nothing else:
     **Contents** read and write (push the sync branch),
     **Pull requests** read and write (open/update the sync PR),
     **Issues** read and write (drift issue), **Metadata**
     read-only (auto-selected). **Workflows** stays **No
     access** on purpose: the bot must never modify workflow
     files, matching the sync diff allowlist above.
2. Store it as a repository secret: repo **Settings** ->
   **Secrets and variables** -> **Actions** -> **New repository
   secret**, name `UPSTREAM_SYNC_TOKEN`, value the token
   (shown once at creation, starts with `github_pat_`). Never
   paste the token into chat, issues, or commits.
3. Verify: dispatch the `upstream-sync` workflow manually on
   `main`. With no upstream drift it finishes quiet and green,
   which proves the workflow runs but not the token (publish
   steps only run on drift). Full proof is the first real drift:
   a sync PR authored by the token owner with CI already
   running. Until then, token validity is honestly unverified.

## Core discovery alignment (2026-12-14)

Pinned upstream: herdrdev/herdr-app
`3b155aa71d8945d8fc3c5fbeb2be9ac711ce7885`
(`src/core_bin.rs`, `src/hc.rs`, `src/settings.rs`,
`src/setup.rs`), herdrdev/herdr-core
`2df14d7dde7cbe1160e536e544d3c96f52bd3225`
(`crates/herdr-core/src/paths.rs`, `config.rs`,
`platform/unix.rs`, `docs/security.md`). Both Apache-2.0,
same as rtui. Sync note: re-diff `core_bin::find_host`,
`usual_dirs`, `login_shell_path`, and `paths::Paths::from_env`
against this section when upstream moves; imported tests live
in `crates/herdr-rtui/src/hc.rs` (`upstream_compat`) and
`config.rs` (`core_setting_from_rtui_and_app_home`).

| Step | Upstream | rtui before | rtui now |
| --- | --- | --- | --- |
| Bundled core | App does not carry one; installs core's release to `~/.local/bin` / `$HC_INSTALL_DIR` on consent | Bundled beside rtui (#127) | Kept (rtui extension, labelled); no silent install |
| Configured binary | settings.json `core` (setup remembers chosen/installed core there), `~/` expands, unusable falls through | `core` recognized-but-ignored; app home never read | `core` honored: rtui settings, else that one key from herdr-app home (#132 exception, connection info only); falls through |
| Test override | `HERDR_CORE_DIRS` replaces PATH/usual/login | none | Same (beside-exe bundled still checked after, labelled) |
| Quick places | PATH dirs + usual dirs (`~/.local/bin`, Homebrew, `/usr/local/bin`, mise shims, Nix profile + system, cargo; macOS bundle dirs; Windows Programs), per dir `herdr-core` before `hc`, candidate counts only if `--version` says `hc …` | `hc` then `herdr-core` on PATH, beside exe, `~/.local/bin`; no version check | Upstream order + version check (bounded 2 s; upstream unbounded) |
| Login-shell PATH | Last resort in find; macOS `fill_path` for Dock launches | none | Last resort, 3 s cap, framed probe, cached once/process |
| Explicit override | — | `hc_path`/`--hc-path`/`$HC_BIN`, unusable = stop | Kept first, labelled rtui extension, still stops |
| Socket choice | `HC_SOCKET` > `socket` in herdr-core config.toml > `$XDG_RUNTIME_DIR/herdr-core/<session>.sock` > `/run/user/<uid>/…` if exists > `${XDG_STATE_HOME:-~/.local/state}/herdr-core/<session>/<session>.sock` | Fixed candidate list, no config.toml, no `XDG_STATE_HOME`, `$TMPDIR` early | Upstream chosen path first (labelled), then labelled fallbacks (other runtime/state, `$TMPDIR`/Termux) so a core started under another env is found; same socket validation |
| Session | `$HC_SESSION` trimmed, default `default`; app uses default | `--session`/settings/`$HC_SESSION`, strict allowlist | Trimming added; stricter allowlist kept (#81, divergence) |
| Connection | `hc connect` framed stdio spawn, hello generation/version/methods check (`core_min` 0.1.11), setup screens install/update | Socket dial + `hc run --bg` auto-launch, no hello check | Unchanged transport (deliberate: no transport rewrite in a discovery PR); `--debug` reports found `hc --version`; generation check + `hc connect` are follow-up candidates |
| Diagnostics | Setup screens name the failure | `--check` probe-only, launch output discarded | `--debug` traces every step above + captured auto-launch output; pane shows trace + stderr excerpt |

Deliberate divergences: absolute-only PATH/HOME/$SHELL
(#103, upstream uses entries as-is); stricter session
allowlist (#81); explicit `hc_path`/`$HC_BIN` stops instead
of falling through; beside-exe bundled core; socket
fallbacks after upstream's chosen path; other-session
sockets reported, never auto-connected; no install/update
flow, no WSL, no PATH rewriting (`use_core`/`path_for_core`),
no macOS Dock `fill_path` (login-shell PATH is searched
directly instead, on every Unix).

### Imported upstream tests

Imported/adapted (7): `a_login_shell_answer_is_the_path_inside_the_frame`
(cases verbatim), `only_a_binary_that_says_hc_counts`
(adapted fixtures; pins upstream `starts_with("hc ")` rule),
`find_order_matches_upstream` (from `find_host` order),
`usual_dirs_and_names_match_upstream`,
`socket_rule_matches_upstream` (from `paths.rs`; upstream has
no unit test for socket choice — integration coverage is
`tests/settings.rs` custom-socket, not ported as a process
test), `session_name_trimmed_and_must_fit_in_a_path`
(adapted, stricter rtui allowlist),
`core_setting_from_rtui_and_app_home` (from settings
`ConnectionChoices` parse test).

Not ported, with reason: `path_for_core`/`pathext_names`/
cli-link/bundle-completion tests (rtui does not rewrite PATH,
Windows transport demo-only, no macOS bundle install);
`setup_can_replace_an_unusable_core_before_reconnecting` and
`hc.rs` hello/generation `check` tests (no `hc connect`
transport or setup flow in rtui — follow-up candidate);
setup install/update screen tests (no silent install);
herdr-core process/integration tests (`tests/settings.rs`
etc. — they test the core binary, not a client; socket rule
ported as unit tests instead). Broader upstream suites
(config/mods/keys) are a follow-up candidate, not this PR.

## Layout tree alignment (2026-12-15, #293)

Pinned upstream: herdrdev/herdr-app
`3b155aa71d8945d8fc3c5fbeb2be9ac711ce7885`
(`src/layout.rs`). rtui's per-tab split is now the same
tree shape, adapted from pixels to cells:

| Step | Upstream | rtui |
| --- | --- | --- |
| Node | Block / Row{children} / Column{children} / Stack | Leaf(address) / Row / Column; no Stack (no stacked-pane UI yet) |
| Split | Same-axis parent reused, insert after target, new pane takes half the target's weight; otherwise wrap target in a new container | Same (`PaneTree::split(target, dir, new)`, target-addressed so a later mouse slice can split any clicked pane) |
| Remove | Share returns to previous neighbor (else next); single-child row/column collapses; stack/root identity kept | Same share/collapse; per-tab root may collapse to a leaf (= single pane, `App.split = None`) |
| Limit | No pane-count limit | No limit; a split that would render a pane under 8x4 cells is refused before spawning, with feedback |
| Geometry | Weights -> pixel rects | Weights -> cell rects, siblings share the border line |
| Resize | Drag separator adjusts weights | Not yet — separate follow-up issue; weights are stored so resize needs no model change |

Imported/adapted upstream tests (in
`crates/herdr-rtui/src/tests.rs`):
`splits_reuse_a_same_axis_parent_and_wrap_otherwise`,
`closing_a_split_gives_its_share_back_to_the_pane_it_came_from`,
`removing_collapses_single_children_but_keeps_stacks_and_the_root`
(adapted: no Stack, root collapses to leaf). Sync note:
re-diff `layout.rs` split/remove against this section
when upstream moves.
