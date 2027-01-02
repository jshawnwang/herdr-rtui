# DeskDive vendor patches

Every local change to the vendored DeskDive tree is a numbered
patch here, applied in order by `scripts/vendor-deskdive.sh`
after extracting clean upstream (see `../UPSTREAM.md`).
Never hand-edit the vendored tree without adding or updating a
patch in the same PR.

Each patch states, in the table below: why it exists, and
whether it is upstreamable (could be sent to
lymvista/DeskDive) or local-only (only makes sense in this
workspace). Additive feature work (for example the planned
QuickJS `src/mods/` patch, refs #811) should touch upstream
files as little as possible — ideally one `pub mod` line and
one Cargo feature — so re-vendoring stays cheap.

| Patch | Why | Upstreamable? |
| --- | --- | --- |
| `0001-workspace-fit.patch` | `publish = false` so the vendored crate can never be published by accident; drop `[profile.release*]`, which cargo ignores (with a warning) in non-root workspace members. Daemon release profile tuning belongs in the root `Cargo.toml` when that slice lands. | Local-only |
| `0002-empty-enter-submits.patch` | Enter in the HUD editor always emits `SubmitCommand`, even empty, so the host can visibly cancel back to the pill; upstream swallowed empty Enter with no event, which reads as a silent dead key (refs #849). | Upstreamable |
