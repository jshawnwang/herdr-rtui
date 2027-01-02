# Vendored DeskDive — upstream pin and sync log

Refs #811. This directory is vendored upstream source, not a fork:
local changes live only as numbered patches in `patches/` (see
`patches/README.md`), so re-vendoring stays a mechanical sync.

## Pin

- Upstream: https://github.com/lymvista/DeskDive
- Version: 0.5.2
- Commit: `68349a83f7df0d822dd96dd9ac20d9a7d2ed553c`
- License: MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`,
  `NOTICE`, `THIRD_PARTY_LICENSES/` kept from upstream)

## What is vendored, what is not

Vendored: the whole upstream tree at the pin (490 files), except:

- `.github/` — upstream workflows must not nest in this repo
- `site/` — upstream website, not part of the crate
- `Cargo.lock` — the workspace lockfile governs
- `.gitignore`, `.config/` — this repo's ignore rules govern;
  upstream nextest config is not used here

Ours, not upstream: this file and `patches/`. The sync script
preserves both.

## Sync procedure

```sh
sh scripts/vendor-deskdive.sh <upstream-commit>
cargo update -p deskdive   # refresh the workspace lockfile
cargo check -p deskdive
```

The script extracts the clean upstream tree at the given commit,
then reapplies every `patches/[0-9]*.patch` in order with
`git apply`. A patch that no longer applies is a sync finding:
fix the patch, never hand-edit the vendored tree without a patch.
Update the pin above and add a sync-log row in the same PR.

## Local patches applied

- `0001-workspace-fit.patch` — `publish = false`; drop upstream
  `[profile.release*]` (cargo ignores profiles in non-root
  workspace members and warns). Local-only, not upstreamable.
- `0002-empty-enter-submits.patch` — editor Enter always emits
  `SubmitCommand` (empty included) so empty Enter visibly
  cancels instead of silently doing nothing (refs #849).
  Upstreamable.

## Fork patches NOT in this tree (honest list, 2027-01-01)

Slice 1 vendors clean upstream. None of the `jshawnwang/DeskDive`
fork changes are applied yet:

- `cd1278f` static musl CI (#2) — CI/release only, not vendored;
  the daemon build gets its own workflow in a later slice.
- `fa1e491` `$HOME` fallback when the account is not in passwd
  (#4) — code; candidate numbered patch in a later slice.
- `f7b6952` X11 pinned-virtual-desktop scoping (#6) — code;
  candidate numbered patch in a later slice.
- `8c5d81d` slim features + dynamic glibc build (#11/#12) —
  build/CI; slimming is a later slice.
- Unmerged fork lanes #7 (HUD state), #8 (session_status),
  #9 (annotate TTL/mark-back), #10 (plan id+hash) — not in;
  each is re-evaluated as a numbered patch when picked.

## Gates

- Build: `cargo check -p deskdive` (CI job `vendor-deskdive`).
- This path is excluded from our fmt/clippy/rustdoc gates and
  from the thin-workspace forbidden-deps guard: it is the one
  allowed desktop stack, and upstream style is not ours to
  reformat. Existing workspace CI uses
  `--workspace --exclude deskdive`; the vendored crate builds
  only when named (`-p deskdive`) or depended on.
- `default-members` in the root `Cargo.toml` keeps plain
  `cargo build`/`cargo test` on the thin TUI workspace.

## Sync log

| Date | Pin | Version | Note |
| --- | --- | --- | --- |
| 2027-01-01 | `68349a8` | 0.5.2 | Initial vendor (refs #811 slice 1), patch 0001 only |
