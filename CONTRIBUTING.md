# Contributing to herdr-rtui

herdr-rtui is a Ratatui terminal client for herdr-core (`hc`):
character cells, no GPU, JavaScript mods. It follows herdr-app's
structure where the shape is shared — see
[docs/upstream-alignment.md](docs/upstream-alignment.md).

## Workflow

- Every change needs an **issue first, then a PR**. No direct push
  to `main`.
- Keep each PR **small and meaningful**: one purpose, clear title and
  body (why + evidence). Split big work into sequential small PRs.
- Add a **changelog fragment** `changelog.d/<issue>.md` (EN + 繁中),
  or `changelog.d/<issue>.skip.md` with a reason — never hand-edit
  the `CHANGELOG.md` Unreleased section. See `changelog.d/README.md`.
- **Squash merge** after CI is green: one PR = one commit on `main`.
  The squash title must end `(refs #issue) (#PR)` — check it in
  the merge box before confirming (refs #751); the dev build
  stamp is traced by that PR number.
- Before closing an issue, comment **how and why** it was done, with
  evidence (tests, CI, snapshot, asciinema cast).

## Build and test

```sh
cargo build --workspace
cargo test --workspace
cargo test --workspace --no-default-features
cargo run -p herdr-rtui -- --check --demo
cargo run -p herdr-rtui -- --snapshot --demo
```

Every mod in `mods/` must pass `--check` and `--snapshot`; CI
snapshots every mod and records an asciinema cast per PR.

## Conventions

- Config follows the herdr pattern: `settings.json` / `keys.json`
  snake_case keys, `themes/`, `layouts/`, `mods/<name>/` with
  `mod.json`. rtui-only keys are marked **(rtui extension)**.
- Converter/report tools list what is **not supported**; nothing is
  silently dropped.
- Keep public writing generic: no private or machine-specific
  details in README, docs, commits, or issues.
- License: Apache-2.0, same as herdr-app.

See [AGENTS.md](AGENTS.md) for the full agent/contributor rules and
[docs/user-guide.md](docs/user-guide.md) for user documentation.
