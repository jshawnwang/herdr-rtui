# Changelog fragments

One file per PR, so parallel PRs never conflict on `CHANGELOG.md`
or the docs What's new section. Do not hand-edit the
`CHANGELOG.md` Unreleased section or the generated What's new
section in `docs/index.html` / `docs/index.zh-TW.html`.

## Add an entry

Create `changelog.d/<issue>.md`:

```md
### Added
- English entry, user-facing, with limits (refs #123). UNVERIFIED: ...
<!-- zh-TW -->
### Added
- 繁中條目，面向使用者，含限制（refs #123）。UNVERIFIED: ...
```

Rules (gate: `python3 scripts/changelog.py check`, also in CI):

- Categories: `Added`, `Changed`, `Deprecated`, `Removed`,
  `Fixed`, `Security`. Same categories, same order, same bullet
  counts on the EN and 繁中 sides — parity is enforced, not hoped.
- At least one bullet references `#<issue>` matching the filename.
- Bullets are one line each (wrap with a two-space indent).
- Then regenerate the docs section and commit the result:
  `python3 scripts/changelog.py docs-index --write`
  (two PRs regenerating it can still touch the same lines — if that
  conflicts, re-run the command after rebase; never hand-merge it).

## No user-facing change

Create `changelog.d/<issue>.skip.md` with one reason line
(CI-only, typo, internal refactor with no behaviour change).
Vendored upstream-sync PRs (`vendor/**` + `Cargo.lock` only) are
exempt automatically.

## Release assembly

Only the release PR touches `CHANGELOG.md`:

```sh
python3 scripts/changelog.py assemble --version 0.2.14 --date 2026-12-26
python3 scripts/changelog.py assemble --version 0.2.14 --date 2026-12-26 --write
```

Dry-run first. `--write` merges the existing Unreleased entries +
all fragments into a dated section, resets Unreleased, deletes the
fragments/skips, and regenerates the docs What's new section.
