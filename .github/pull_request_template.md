<!-- AGENTS.md STOP rules: issue first (refs #N), branch from main, one
     small PR = one purpose, gate green, evidence, critic pass, human
     judges / -R closes the issue (rule 7), Reviewer pass before push
     for UI-visible changes (rule 8). Squash merge: one PR = one
     commit on main. First contribution? Maintainer fills EN/zh-TW
     parity, changelog and cast gaps with you (CONTRIBUTING.md). -->

## Why

<!-- The problem / user need. Link the issue: refs #N (required) -->

## What changed

<!-- Short list of the change. No unrelated bundling. Divergence from
     herdr-app? Label it: UI-forced / temporary gap (issue) / rtui
     extension. -->

## Evidence

<!-- Tiered by change type: UI = snapshot + cast; logic = tests;
     docs = link/version check (+ zh-TW parity); release/CI = asset
     verification. Demo proof never upgrades a live claim. -->

- [ ] Verify-real gate: `sh scripts/verify-real.sh` (stubs, tests,
      no-QuickJS, missing-hc check, snapshot, self-review)
- [ ] Tests: `cargo test --workspace` (count: ___ passed)
- [ ] Critic pass: evidence per claim; `UNVERIFIED:` list for
      anything not run; self-critique (what could still be nonsense)
- [ ] Self-review: `python3 scripts/self-review.py --build`
      (pass/warn/fail: ___/___/___; every WARN fixed, filed, or
      accepted in Limits below — see docs/self-review.md)
- [ ] Snapshot: `--snapshot --demo` checked / CI snapshot artifact reviewed
- [ ] Asciinema cast (UI-visible changes): CI `herdr-rtui-cast`
      artifact from this PR (link the run, or an asciinema.org upload):
      <!-- cast link / artifact: -->
- [ ] Cast reviewed; any new issue found while recording filed and linked:
- [ ] Reviewer pass (UI-visible, STOP rule 8): job-specific Reviewer ran
      the exact pre-merge binary (SHA-256: ___) real hc-live; verdict
      pass / blockers fixed / human override ___; post-merge dev
      re-check pinned to stamp ___ (fixed/still/changed)
- [ ] Docs updated where behavior changed (user guide / README)
- [ ] Changelog fragment `changelog.d/<issue>.md` (EN + 繁中) or
      `.skip.md` with reason; generated What's new regenerated
      (`python3 scripts/changelog.py docs-index --write`);
      `CHANGELOG.md` Unreleased NOT hand-edited
- [ ] Public text is generic (no private/company/machine details)

## Limits

<!-- What this does not do, demo-only or unverified parts. "None" if none.
     After merge: issue gets how/why + merge commit + ready-to-review;
     -R checks in main + dev build and closes on PASS. A named human
     decision/device verdict is labelled needs-judge instead. -->
