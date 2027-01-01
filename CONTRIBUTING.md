# Contributing to herdr-rtui

herdr-rtui is a Ratatui terminal client for herdr-core (`hc`):
character cells, no GPU, JavaScript mods. It follows herdr-app's
structure where the shape is shared — see
[docs/upstream-alignment.md](docs/upstream-alignment.md).

## Workflow

The maintainer is the judge, not the clerk: picks, architecture,
breaking changes, and releases are judged by a human; routine
review and closing are maintainer/agent (-R) work. Full flow:
[AGENTS.md](AGENTS.md), "Flow: -R → human judges → -I → -R closes".

- Every change needs an **issue first, then a PR**. No direct push
  to `main`. Use the issue templates: bug reports ask for
  version/stamp, OS, terminal, repro steps, expected vs actual;
  feature requests double as the architecture-discuss form when a
  design decision is open.
- **Claim before building**: comment on the issue (assignee when
  possible) so parallel developers do not duplicate work. Stale
  claims are released with a comment; re-claim the same way.
  Labels: `user-reported` (answered first, reporter verifies),
  `needs-judge` (a named human decision is pending),
  `agent-task` (internal), `good first issue` / `help wanted`
  (contributor-ready), `ready-to-review` (merged, final check).
- Keep each PR **small and meaningful**: one purpose, clear title and
  body (why + evidence). Split big work into sequential small PRs.
- Add a **changelog fragment** `changelog.d/<issue>.md` (EN + 繁中),
  or `changelog.d/<issue>.skip.md` with a reason — never hand-edit
  the `CHANGELOG.md` Unreleased section. See `changelog.d/README.md`.
- **Squash merge** after CI is green and review confirms: one PR =
  one commit on `main`. The squash title must end
  `(refs #issue) (#PR)` — check it in the merge box before
  confirming (refs #751); the dev build stamp is traced by that
  PR number. After merge, the issue gets a how/why comment with
  evidence and is closed once the fix is verified in `main` and a
  dev build; reopening is always welcome if it is not fixed for you.
- Security problems: do not open a public issue — see
  [SECURITY.md](SECURITY.md) for the private reporting route.

## First contribution? The lighter path

Fork, claim the issue, open a small PR with tests/evidence for
your change. You do **not** need to run the internal agent
workflow: the maintainer fills the EN/繁中 parity, changelog
fragment, and cast/snapshot gaps with you instead of gating a
first contribution on them. Say in the PR what you could not
verify (`UNVERIFIED: ...`) — honest limits beat silent gaps.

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
