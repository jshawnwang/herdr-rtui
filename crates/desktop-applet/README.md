# desktop-applet (refs #809)

[繁體中文](README.zh-TW.md)

A standalone desktop face for the desktop helper: one small
window with a status dot, `Desktop · <phase> · <workspace>`,
a detail line, and phase buttons (Observe / Point / Stop /
Resume / Approve / Decline / Doctor / Details).

It is a **separate standard graphics binary** (Iced,
tiny-skia only, no wgpu), built dynamic against glibc in an
AlmaLinux 8 container (glibc symbols ≤ 2.28) and shipped as a
zero-install tarball. It is **not** built into the musl
herdr-rtui binary — graphics, dlopen, NSS, fonts and IME stay
out of the terminal binary, and the rtui workspace excludes
both applet crates. The applet is optional; rtui works
without it.

Split:

```text
crates/desktop-applet-core/   pure Rust, no GUI types, no I/O
crates/desktop-applet/        standalone Iced shell (this crate)
```

The core decides phase, colour (colour wins: error >
blocked > handover > acting > watching > idle), buttons and
which helper operation a press means. A later libcosmic
shell can paint the same view model.

## Helper protocol

The helper owns the session and the gate; the applet is a
face and never talks MCP to DeskDive directly.

- State: polls `~/.config/herdr-rtui/mods/deskdive/state.json`
  every 500 ms (schema-versioned; unknown major = named
  unavailable + upgrade action; stale live state = named
  unavailable). `--state <path>` overrides.
- Ops: argv-only exec of the existing helper
  (`mods/deskdive/helper.py`, discovery config → beside
  applet → rtui home), no shell, no token in argv.
- Observe-only slice: Observe / Stop / Doctor map onto
  helper ops that exist. Point / Resume / Approve / Decline
  are **named unavailable** until the helper grows those
  ops — Approve would carry the exact plan id + hash from
  state, never an invented plan. Nothing actuates.

Absent helper or DeskDive is a named unavailable state with
the next action, never a bare command-not-found.

## Run

```sh
tar -xzf desktop-applet-rhel8-x86_64.tar.gz -C ~/bin
~/bin/desktop-applet            # window; close hides it
~/bin/desktop-applet            # again: reopens the same process
~/bin/desktop-applet --doctor   # named checks, exit = worst check
~/bin/desktop-applet --version  # stamp carries the PR number in dev
```

Keys: Esc hides (process keeps running), `o` observe,
`s` stop, `r` resume when present. No global hotkey; typing
in other apps is never stolen. Always-on-top is config
opt-in, default off. Window position is remembered.

Config `~/.config/herdr-rtui/desktop-applet.json`:
`{"helper": "...", "state": "...", "deskdive": "...",
"always_on_top": false, "x": 0, "y": 0}` — all optional.

Runtime needs (dlopened, never in `ldd`; `--doctor`
`x11-libs` names each missing one): `libX11.so.6`,
`libX11-xcb.so.1`, `libxcb.so.1`, `libXcursor.so.1`,
`libXi.so.6`, `libxkbcommon.so.0`,
`libxkbcommon-x11.so.0` (dlopened by winit;
`--doctor` names it when missing), a display, and a CJK
font for CJK labels (doctor warns when none is found).
`--fixture <phase>` shows labelled fixture state for
screenshots; no helper runs.

UNVERIFIED: real RHEL 8 machine, libxkbcommon presence
there, COSMIC/Wayland/IME, real DeskDive session.
