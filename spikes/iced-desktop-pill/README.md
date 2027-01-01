# Iced Desktop pill — dynamic RHEL 8 spike

A minimal Iced 0.14 pill (status dot, a CJK label, Observe/Stop buttons)
built **tiny-skia only** — no wgpu compiled in — to answer one question:
can a small Iced GUI face ship as a **zero-install tarball** for RHEL 8
class machines, built dynamic in an AlmaLinux 8 CI container so its
glibc symbols stay at or below 2.28?

This is a spike, not a product surface. It does not change rtui itself,
and merging it is not decided by the spike existing.

## What it proves (when CI is green)

- The crate builds `--release --locked` inside `almalinux:8`.
- Max `GLIBC_` symbol version in the binary is ≤ 2.28 (CI fails above).
- `DT_NEEDED` entries are listed, and `ldd` shows no `not found`.
- The binary starts and stays up under Xvfb in the container; CI
  reports its RSS while idle.
- A `tar.gz` + `sha256` artifact is produced (7-day retention).

## Run it (zero install)

```sh
tar -xzf iced-desktop-pill-rhel8-x86_64.tar.gz
./iced-desktop-pill
```

No package installation, no root, nothing written outside the folder
you unpacked into. It needs an X11 display (`$DISPLAY`).

## Runtime needs

Directly linked (`DT_NEEDED`, verified in CI): `libc.so.6`,
`libm.so.6`, `libdl.so.2`, `libpthread.so.0`, `libgcc_s.so.1` and
`ld-linux-x86-64.so.2` — the base glibc system libraries any RHEL 8
machine already has.

Loaded at runtime via `dlopen` (not in `DT_NEEDED`, so `ldd` will not
show them; full list from a strings scan of the CI binary):
`libX11.so.6`, `libX11-xcb.so.1`, `libxcb.so.1`, `libXcursor.so.1`,
`libXi.so.6`, `libxkbcommon.so.0` and `libxkbcommon-x11.so.0` — the
usual X11 client libraries plus winit's keyboard handling. If a
machine lacks any of them, the pill will not start; bundling the
missing ones beside the binary is the fallback to evaluate.

Fonts come from the system font database (cosmic-text/fontdb). The CJK
label needs a CJK-capable system font to render as glyphs rather than
tofu boxes; no font is bundled.

## Build it yourself

```sh
cargo build --release --locked
```

That only reproduces the RHEL 8 glibc ceiling if you build inside an
RHEL 8 / AlmaLinux 8 environment — see
`.github/workflows/iced-rhel8-spike.yml`, which is the reference build.

## UNVERIFIED

- A real RHEL 8 machine (CI proves the AlmaLinux 8 container only).
- Whether `libxkbcommon` / `libxkbcommon-x11` are present on a given
  target machine.
- CJK input method (IME) behaviour — the label is display-only here.
- Wayland / COSMIC — this spike enables the X11 backend only.
