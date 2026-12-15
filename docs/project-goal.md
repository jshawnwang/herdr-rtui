# Project goal

hr (herdr-rtui) is a character-cell frontend of herdr-core (`hc`):
as compatible with herdr-app as the terminal allows — same config, keys, and mods,
reusable directly or via conversion, with all non-UI function shared —
for headless / no-GPU / SSH machines where herdr-app's GPUI rendering
is too slow.

Terminology: **herdr** alone means the legacy herdr TUI, a different
thing. hr and herdr-app are both frontends of **herdr-core**; do not
call hr a frontend "for herdr".

## Two co-primary goals

### 1. Fast terminal client where herdr-app is too slow

- Character cells only: no GPUI, no wgpu, no X11/Wayland. Works over SSH.
- Live state (terminals, agents) stays in herdr-core (`hc`); hr is a view
  and controller on it, not a replacement core and not a terminal emulator.
- "Fast" is measurable, not an adjective (see Success criteria).

### 2. Maximal compatibility with herdr-app, the upstream

- herdr-app is effectively the upstream. When hr and herdr-app differ, the
  difference is justified and labelled: **UI-forced** (character cells
  cannot do it), **temporary gap** (tracked issue), or **intentional
  extension** (rtui-only, marked as such).
- herdr-app mods should be reusable **as-is** where possible, or usable
  **after conversion** with `convert-mod`, which reports supported /
  converted / approximated / not supported — nothing silently dropped.
- Apart from the UI/rendering layer, functionality should be **shareable**
  with herdr-app: hc client, config/keys, mod host API and runtime state,
  workspace/git access, and actions belong behind a UI boundary, so GPUI
  and Ratatui are two renderers over one core. A future merge-back upstream
  should be a move, not a rewrite.
- Compatibility covers behavior, not just API names: config paths and
  precedence, key-chord spelling, mod discovery and layout, return shapes,
  and defaults.

## Priority when goals conflict

1. **Real-terminal correctness** — connecting to a real `hc`, terminal
   input/output fidelity, and never presenting demo data as real.
2. **Compatibility** — upstream config/mods/behavior work, or degrade
   honestly with a reported reason.
3. **Speed and lightness** — measured budgets (below).
4. **New rtui-only features** — welcome, but marked as extensions and never
   at the cost of 1–3.

**Mods follow upstream trust, not capability grants (owner decision, #119).**
A mod installed in hr's own home (`~/.config/herdr-rtui/mods/<name>/main.js`)
is trusted code: like upstream herdr-app, hr does not ask it to declare
capabilities and does not grant or deny individual APIs by source. The
herdr-app home is not layered or auto-loaded; sharing is import-only, and
that explicit import flow is tracked in #132. Protection comes from keeping
untrusted code from running or acting unprompted: cwd mods never auto-run
(#120), `openUrl`/`copyText` effects are gesture-bound (#121), and install
review precedes execution (#122). Honestly, this is not a sandbox: an
installed mod runs with the user's trust, so only install mods you trust.
`run` stays denied (`PermissionDenied`). `exec` is the
upstream-shaped binding (#353, superseding the #119 denial
for exec only): argv-only, real environment, bounded by
timeout/output/concurrency caps, rejected in
demo/check/snapshot — consistent with the trusted-mod model
above, since env-scrubbing would be theatre once a mod can
run a shell itself.

## Success criteria

Performance budgets are set from a first benchmark pass, then enforced in
the gate. Until the numbers exist, performance claims stay qualitative and
labelled as such:

- Startup to first frame, input-to-echo latency against local `hc`, idle
  CPU/RSS, binary size, and usable SSH round-trip time — each with a target
  and a machine class.

Compatibility, tracked per upstream release/commit:

- Every shipped herdr-app mod has a tier: **runs unchanged** /
  **runs degraded (acceptable, listed)** / **needs conversion** /
  **unsupported (reason)**. Baseline 2026-12-11: 24/24 shipped mods load
  and snapshot; converter findings 288 supported / 47 converted /
  713 approximated / 261 not supported
  ([compat-test-report.md](compat-test-report.md)). The goal is moving
  items up-tier, not only keeping "loads" green.
- Mod API surface checked mechanically against upstream `api/herdr.d.ts`
  (locked copy + CI diff); the converter's API list is generated from or
  checked against the loader, so the report cannot silently omit APIs.
- Config/keys from a real herdr-app home load without edits; rtui
  extensions are additive and marked.
- The tested-against upstream version/commit is recorded in the repo and
  updated deliberately, with a divergence log.

First run: from install to a real terminal (real `hc`, real shell) in as
few steps as possible, with `--check` diagnosing every failure honestly.

## Platform tiers

- **Tier 1 (live, gated):** Linux and macOS with a real `hc` over the Unix
  socket, including SSH use.
- **Tier 2 (supported, limits labelled):** Termux/Android (the prebuilt
  archive is the no-QuickJS build; native build for full JS mods).
- **Experimental (demo-labelled until verified):** Windows live transport
  and the browser try page. Demo data is always labelled demo, on every
  tier.

## Non-goals

- Not a terminal emulator and not a herdr-core replacement.
- Not pixel parity with GPUI: hover, rounded corners, and other pixel
  concepts degrade to honest cell approximations.
- Not a general app platform: features that serve neither the real
  terminal nor upstream compatibility need a strong reason.
