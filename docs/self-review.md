# Self-review & fix flow

Why this exists: herdr-rtui kept shipping things that were "good for
demo" but did not make sense on a real run — demo data presented where
a real `hc` was expected, a blank one-line mod strip, sidebar text cut
mid-word, stale version/count claims in docs, closed issues that were
only partially fixed. Unit tests passed through all of it. The missing
step was a **real run, looked at with fresh eyes, before calling it
done**. This flow makes that step mechanical and repeatable.

Credit where due: the shape of this loop — Critic → Evidence → Fix,
one deterministic gate (`scripts/verify-real.sh`) before anyone may
claim done, evidence per claim, and anything unrun labelled
`UNVERIFIED:` — was suggested by
[Gemini](https://gemini.google.com/) (Google) in conversation, then
adapted to this repo's real paths (`HC_SOCKET`, QuickJS/no-QuickJS,
labelled demo). Thank you, Gemini, for insisting "looks done" is
not done.

## The loop

Run it on every PR, before every release, and after any live bug
report (a live bug means the loop missed something — add a check).

```sh
sh scripts/verify-real.sh                     # anti-fake hard gate
python3 scripts/self-review.py --build        # real run + nonsense checks
python3 scripts/self-review.py --json         # machine-readable
```

`verify-real.sh` gates what self-review alone didn't, in order:
stub markers in production code (`todo!`/`unimplemented!`/TODO/
FIXME outside the documented intentional stubs), `cargo test
--workspace`, a fresh `cargo build --workspace` (so a stale
binary cannot fake-pass), `HC_SOCKET=<missing> --check` failing
nonzero with `check: failed` instead of passing on demo data, a
labelled demo snapshot, self-review itself, and finally
`cargo test --workspace --no-default-features` in a separate
target dir (the no-QuickJS / Termux-prebuilt path). It needs no
live hc, TTY, or network — which also means it proves nothing
about live hc; that stays `UNVERIFIED:` until
`scripts/test-real-hc.sh` is run. Neither script runs in CI yet;
both are local/manual gates (see review-fix-plan.md P0). After
the gate, do the critic pass (AGENTS.md): evidence per claim, an
explicit `UNVERIFIED:` list for anything not run, and a
self-critique naming what could still be nonsense.

1. **Real run.** The script runs the actual binary: `--version`,
   `--help`, unknown flag, `--check --demo`, `--snapshot --demo`, and
   `--snapshot` for **every mod**. Snapshots land in the printed
   output dir — open them, don't just read the summary.
2. **Read the frame like a user.** Screenshot/snapshot first: does the
   default screen make sense? Is the main pane the biggest thing? Is
   anything blank, cut off, or labelled wrong? Then the cast.
3. **Fix or file.** Every `FAIL` blocks the PR. Every `WARN` is either
   fixed in the PR, filed as its own issue (linked in the PR), or
   explicitly accepted in the PR's Limits section with a reason.
   Silently ignoring a WARN is how the nonsense accumulated.
4. **Add the check.** If a human found it and the script didn't, the
   fix PR also adds a script check so it can never regress silently.
5. **Evidence.** PR body carries: self-review output (pass/warn/fail
   counts), snapshot/screenshot, cast link. Issue gets how/why +
   `ready-to-review` (merged, -R final check); -R verifies in
   `main` + dev build and closes on PASS. Human judges only
   `needs-judge` decisions/device verdicts (AGENTS.md rule 7).

## What the script checks

| Check | Nonsense it catches |
|---|---|
| `cli/version`, `cli/help`, `cli/unknown-flag` | binary disagrees with Cargo.toml; broken CLI surface |
| `demo/snapshot`, `demo/labelled` | snapshot empty/fails; demo/fake data not labelled as demo |
| `demo/try-page` | try page claims REAL but spawns `--demo` (or still demo data) |
| `frame/truncation` | text cut mid-word against a border, no ellipsis |
| `frame/blank-pane` | default frame mostly blank rows |
| `frame/ps1-prompt` | input row placeholder instead of shell PS1 ($/#) |
| `frame/real-tabs` | tab bar is labels only, not real switchable tabs (#97) |
| `strip/non-blank` | one-line mod strip renders blank |
| `check/exit`, `check/numbering`, `check/bad-color` | `--check` fails; next-steps numbered 1,1,2,…; invalid `colors` value silently accepted instead of reported + nonzero exit |
| `mods/snapshot` | any mod fails to snapshot or has a blank strip |
| `docs/version-sync`, `docs/status[*]` | Cargo/npm/README/zh/guide version drift |
| `docs/stale-claims` | "coming soon" after launch, old version/count claims |
| `docs/skill-index` | `--skill` missing a guide `(rtui extension)` settings key or a `mods/README.md` mod, or stale skill release/mod-count claims (refs #591) |
| `docs/local-links` | broken local links in README/docs/Pages |
| `gallery/previews` | mod without preview, orphan preview |

`FAIL` = objectively broken (exit 1). `WARN` = looks wrong to a
human; judgment required, recorded either way.

## Beyond the script (still required)

The script cannot judge everything. Before ready-to-review:

- **Live hc, not demo**, for anything claiming real-terminal
  behaviour (`scripts/test-real-hc.sh`); demo proof is not release
  proof.
- **First-run path**: clean HOME/cwd, the documented install command,
  click/type/resize with the mouse — the exact path a new user hits.
- **Closed-issue honesty**: "closed" ≠ "good". Re-verify with a real
  run + snapshot + written test steps (`docs/issue-test-steps.md`);
  partial = reopen or file the remainder.
- **Cast review**: watch it; anything odd found while recording gets
  its own issue with cast link + timestamp.

## Current known nonsense

First run (v0.2.7) found: sidebar rows truncating mid-word,
19/26 blank interior rows, `--check` numbering `1, 1, 2, 3, 4`,
and a stale README "grew to v0.2.0" line. All four are fixed:
re-run 2026-12-12, `python3 scripts/self-review.py --skip-mods`
reports **19 pass, 0 warn, 0 fail** (truncation pass, 7/26
blank rows, numbering `[1, 2, 3, 4, 5]`, README at v0.2.7).
That is demo-frame evidence only — live hc, other platforms,
and the full mod sweep (`--skip-mods` was used) remain
`UNVERIFIED:` until run. New nonsense found by a human gets
listed here with a check added, per the loop above.
