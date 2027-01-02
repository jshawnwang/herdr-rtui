# AGENTS.md — herdr-rtui repo maintenance

How to maintain this repo: issues, PRs, review, releases. Nothing else
lives here. Product goal: `docs/project-goal.md`. User docs:
`docs/user-guide.md`. Release mechanics: `docs/release-checklist.md`.

## STOP — before any change

Agents keep missing these rules, so they are first, short, and numbered.
Do not start editing until 1–3 are true. Do not claim done until 4–9 are.

1. **Issue first.** Every change has a GitHub issue before code. No
   issue, no PR. No direct push to `main`, ever.
2. **Branch from `main`**, named for the issue. One PR = one purpose.
3. **Small PR.** If it touches unrelated things or closes a pile of
   issues at once, split it into sequential PRs. Batch related files;
   keep it reviewable.
4. **Gate green:** `sh scripts/verify-real.sh` passes (below). A FAIL
   blocks the PR.
5. **Evidence in the PR**, tiered by change type (below). No evidence,
   no claim.
6. **Critic pass** in the PR: evidence per claim + `UNVERIFIED:` list.
7. **Human judges; -R closes.** The human judges picks, architecture,
   trade-offs, breaking changes, real-device verdicts, -R/-I disputes,
   large surfaces to `main`, and formal releases — not routine
   paperwork. After merge, -I comments the merge commit; the issue
   gets how/why + `ready-to-review` (merged, waiting for the -R
   in-`main` + downloaded-dev final check; short-lived, not a parking
   lot). -R posts the final PASS and closes; a human verdict can
   reopen any issue. Waiting on the human instead? Label
   `needs-judge` and name the exact decision or device verdict
   needed. Never close by commit message alone, and never close
   your own implementation without the -R final check.
8. **Review pass in R (UI-visible changes).** Design/mock
   previews belong to the request/review side: options are
   explored and picked there, one at a time; implementation
   receives only the picked design to build and ship for
   real (see `docs/Agents/MUSE.md`, topic flow).
   Topic flow R → I → R:
   before push, the request chat R runs the exact pre-merge artifact
   (path + SHA-256 handoff) real hc-live and gives a pass/block
   verdict; blockers mean no push unless the human overrides. After
   merge, the downloaded dev build is re-checked pinned to its
   version stamp. I never passes its own work. Protocol:
   `docs/Agents/MUSE.md`, "Review in R: handoff + dev re-check".

9. **Changelog fragment, not CHANGELOG.** Every PR adds
   `changelog.d/<issue>.md`; never hand-edit the `CHANGELOG.md`
   Unreleased section or the generated What's new section in
   `docs/index*.html` — parallel PRs editing those conflict
   guaranteed. Fragment format (EN + 繁中 parity enforced):

   ```md
   ### Added
   - English entry, with limits (refs #123). UNVERIFIED: ...
   <!-- zh-TW -->
   ### Added
   - 繁中條目，含限制（refs #123）。UNVERIFIED: ...
   ```

   Categories: Added / Changed / Deprecated / Removed / Fixed /
   Security; same categories, order and bullet counts both sides;
   a bullet must reference `#<issue>` matching the filename.
   No user-facing change: `changelog.d/<issue>.skip.md` with a
   reason line (vendored upstream-sync `vendor/**` + `Cargo.lock`
   PRs are exempt). Then regenerate + gate before push:

   ```sh
   python3 scripts/changelog.py docs-index --write
   python3 scripts/changelog.py check --base origin/main
   ```

   CI runs the same gate on the PR diff and rejects direct
   `CHANGELOG.md` edits. Only the release PR assembles fragments
   into `CHANGELOG.md`:
   `python3 scripts/changelog.py assemble --version V --date YYYY-MM-DD --write`
   (dry-run without `--write` first). Detail: `changelog.d/README.md`.

Merge rule: **squash merge, CI green, PR references the issue**
(`refs #N` in title or body) — small and medium commits
excepted, see Signoff v1/v2 below. One PR = one commit on
`main`.
The squash title must end `(refs #issue) (#PR)` — check the
title in the merge box before confirming merge (refs #751).
A title ending only `(refs #issue)` loses the PR number the
dev stamp is traced by; the workflow now resolves the PR from
the commit as a safety net, but the title discipline is the
first layer, not optional.

### Signoff v1 — CI must not slow development

CI is the safety net and the builder, not a gate that makes us
wait. A **small commit** — docs, tests-only, or a single-module
fix, with no config, protocol, mod-API, workflow, release, or
platform change — merges on local evidence, without waiting for
GitHub Actions:

1. Run the relevant local targeted tests / checks for the change.
2. Post the **local CI log** as a PR comment: exact commands,
   head SHA (= PR head), test counts, exit code, duration,
   `UNVERIFIED:` list, log tail collapsed in `<details>`.
3. Post the **signoff block** with it, naming the small-commit
   class and the head SHA it covers. A new head needs a new log
   + signoff; signoff never covers a SHA it did not test.
4. Squash-merge at the serial-queue turn. No human is needed
   for signoff/CI handling.

CI still runs on `main` after merge. **Main red** after a small
commit means fix forward fast, or revert that commit — never
leave `main` red while waiting. Medium slices use Signoff v2
below. Large changes are unchanged: CI green + -R PASS +
serial merge queue, and a large surface still needs the
human's explicit go to `main`. Keep a release candidate
prepared so the human can say "release" more often and GitHub
builds the downloadable version; the release decision itself
stays human-only (STOP rule 7).

V1 limit, stated plainly: posting a gh-signoff commit status is
not wired yet (no logged-in `gh` / scoped credential on the
agent VM), so the v1 signoff record is the signoff block in the
PR comment linked to the local CI log. Do not claim a status
was posted. Status posting is the next slice and needs a
scoped credential decision.

### Signoff v2 — medium slices merge on full local CI

V2 extends v1; it does not weaken evidence. A **medium slice**
— a multi-module feature/fix, including a picked protocol or
mod-API slice — that is **already picked** (human judge picked
the design/scope) and has **-R PASS** on the exact PR head
merges without waiting for GitHub Actions, on **full local
CI** posted on the PR:

1. Targeted test suites for every touched area, plus workspace
   build/check, plus the changelog/docs gates, plus real-run
   evidence for the change (STOP rules 4–6 still apply).
2. Post the **local CI log** as a PR comment: exact commands,
   head SHA (= PR head), test counts, exit code, duration,
   `UNVERIFIED:` list, log tail collapsed in `<details>`.
3. Post the **signoff block** with it, naming the medium-slice
   class, the pick, the -R PASS, and the head SHA it covers.
   A new head needs a new log + signoff; signoff never covers
   a SHA it did not test.
4. Squash-merge at the serial-queue turn, driving the queue:
   disjoint lanes build in parallel, merges into one `main`
   stay serial, and PASS + signoff-ready merges now instead of
   waiting. No human is needed for signoff/CI handling; the
   human judges release, large surface, and picks only.

**Flake waiver, narrow:** the sole known flake #805
(`ask_delivered_to_idle_master_via_hc_socket`) is waived when
it is named as such in the log/signoff and it is the only red.
Any other red blocks the merge — classify it, fix it, or wait
for CI green; never stretch the waiver to another test.

CI still runs on `main` after merge as the safety net and
builder. **Main red** after a medium slice means fix forward
fast, or revert that commit — never leave `main` red while
waiting. -R then confirms `main` + the downloaded dev stamp,
posts PASS, and closes the issue (STOP rule 7); routine close
needs no human.

Still excluded from signoff, v1 and v2 alike:
workflow/release/platform-packaging changes, formal release,
a large new surface to `main` without the human's explicit
go, and trust/security-boundary changes that were not already
picked. Those wait for CI green + -R PASS + serial queue (and
the human's go where STOP rule 7 requires it).

## Flow: -R → human judges → -I → -R closes

```text
-R   ideas discuss + architecture discuss; human judges pick/scope
-R   file issue (pick + rejected options + boundary/owner in body)
-I   implement the picked design only, issue comment, PR
-R   review, confirm PASS / BLOCK on the exact PR head
-I   merge at serial-queue turn (CI green, or Signoff v1 small
     / v2 medium on full local CI), comment merge commit
-R   check in main + downloaded dev at exact stamp, PASS, close
```

- **Architecture discuss is in -R, before the issue**, mandatory
  when architecture is open (new surface, protocol,
  ownership/boundary, public-vs-private, own-vs-upstream, breaking
  change). A small fix inside settled architecture notes "settled
  architecture" and skips it. -I never changes architecture quietly
  in a PR: stop, back to -R, human judges, issue updated first.
  Architecture changes update every surface stating it
  (architecture, principles, README EN/zh-TW, guide, `--skill`)
  in the same or a linked PR.
- **As parallel as possible.** Architecture discuss,
  implementation, testing, review, evidence, and backlog batches
  run in parallel across topics; different repos are fully
  parallel, merges included. Serial only for merging into the same
  `main`: one at a time, next in queue rebases onto the new
  `main`, re-runs gate/CI, then merges. A true dependency is named
  in the issue; no silent queue. Judge picks are prepared in
  parallel and shown one by one. Main checks conflict risk
  (files/hotspots vs active branches/PRs) before dispatch; a
  rebase conflict in R-reviewed code goes back to R.
- **Other Muses are independent checkers only**: review, check,
  find what is missing, find inconsistencies (principles vs
  architecture vs README EN/zh-TW vs guide vs `--skill` vs
  `--help` vs real behavior vs `main`; own-vs-upstream drift; one
  vocabulary). Findings go to -R; -R verifies before filing. No
  implementing, filing, merging, or closing by checker Muses, one
  named batch each, and the main lane never waits for a reply.
  Public project only; nothing private or company-specific.
- **Roles**: users report and verify fixes on their machine;
  developers (human or their Muse) claim an issue, implement, PR;
  -R triages, architecture-discusses, confirms, checks in `main`,
  closes; the maintainer judges architecture, breaking change,
  dispute, and release.

## Working with the human

The owner (jshawnwang) works with agents in the browser, logged in.
For hr repo work, just run it — do not ask for approval first:

- **Muse details:** side-chat use (topic flow R → I → R,
  `Title -R` / `Title -I`, STOP rule 8), test environments, and
  Muse evidence / handoff conventions live in
  `docs/Agents/MUSE.md`.
- **Browser mode, auto-run.** Apply changes, open PRs, watch CI,
  and squash-merge when green (or on Signoff v1/v2 local
  evidence for a small/medium commit) — UI-visible changes only after
  review passes in R or human override (STOP rule 8) — without waiting
  for a yes. Ask only when a product decision is genuinely the
  owner's (scope, UX choice, release), not for routine repo
  mechanics.
- **Human judges; -R closes.** Merging is not closing: comment
  how/why + evidence + merge commit on the issue, label
  `ready-to-review` for the -R in-`main`/dev final check, and -R
  closes on PASS (STOP rule 7). Only a named decision or device
  verdict goes to the human, labelled `needs-judge`.
- **Evidence the human can read.** For TUI behavior, upload the
  asciinema cast to asciinema.org and link it in the PR/issue
  (with timestamp for the key moment). Do not hand over a raw
  `.cast` file as the evidence. Note unclaimed uploads expire in
  7 days.
- **Report results, not process.** PR/issue links, CI result,
  merge commit, and what changed for the user. Flag `UNVERIFIED:`
  items plainly instead of burying them.
- **Real over demo.** Demo data is explicit preview only. A claim
  about live behavior needs a real hc run; demo proof never
  upgrades a live claim.

## English / 中文 + GitHub page parity

User-facing docs come in pairs. Updating one side only is an
incomplete change, even when the code is correct — a claim fixed in
English and stale in 中文 is still shipped wrong. The pairs:

- `README.md` <-> `README.zh-TW.md` (the GitHub repo page)
- `docs/index.html` <-> `docs/index.zh-TW.html` (the GitHub Pages
  project page, live at <https://jshawnwang.github.io/herdr-rtui/>)

Rules, every docs change:

1. **Same PR, both sides.** Claims, numbers, versions, commands,
   flags, links, sections, credits, and license match. Wording may
   differ by language; facts may not.
2. **New material needs its counterpart.** A section, paragraph,
   link, or credit added to one side is added to the other in the
   same PR — or the PR states `UNVERIFIED: zh-TW parity` (or
   `EN parity`) and links a follow-up issue. Silence claims parity.
3. **Label single-language destinations.** Pages with no translation
   (`docs/user-guide.md`, `docs/gallery.html`, `docs/try.html`,
   `docs/project-goal.md`) are marked as English where a 中文 page
   links them. Never present them as translated.
4. **Switchers point at the same language.** Language links are
   reciprocal, and a 中文 page's project-page link goes to
   `index.zh-TW.html`, not the English root (and vice versa).
5. **Evidence includes parity.** Docs PRs state the parity check
   (headings / links / code blocks compared, mismatches fixed or
   listed). After merge, verify the **live** GitHub Pages pages in
   both languages, not only the repo files — deploys can lag or fail.
6. **Reviewing docs means both languages + the live page.** A review
   of only `README.md` or only the repo files is not a docs review.

## Own vs upstream

List rtui's own features beside upstream's. The upstream-vs-ours
table (Feature | upstream herdr-app/hc | rtui) stays consistent
across `skills/herdr-rtui/SKILL.md` (`--skill`), `README.md` /
`README.zh-TW.md`, and `docs/user-guide.md`. Any feature ship or
change updates the table/index on every surface in the same PR,
or a linked queued one. Shared/compat is labelled shared;
rtui-only is labelled ours with issue refs. Every upstream claim
is verified against upstream docs/source or marked UNVERIFIED
(herdr-app GUI especially) — never "upstream can't" without
evidence. The skill anti-drift gate (`docs/skill-index` in
self-review, refs #591) keeps guide rtui-extension keys and the
mods index present in `SKILL.md`.

## Issues

- **Check related work before doing.** Search issues/PRs (open and closed)
  for the same problem; read linked comments/labels for prior decisions,
  blockers, superseded direction, and who already claimed it. Cite related
  issues (`refs #N`) in new issues/PRs. Duplicate or changed decision =
  stop and surface it, do not implement from a stale issue body.
- Title states the problem or outcome, not the implementation.
- Body: why it matters, evidence (command, snapshot, cast link +
  timestamp for UI bugs), acceptance criteria, limits/`UNVERIFIED:`.
- Found a new problem while working? File its own issue; do not silently
  bundle the fix into the current PR, and do not ignore it.
- **Labels separate the list**: `user-reported` (a real user report;
  priority, answered first, reporter verifies the fix — never
  batch-closed), `needs-judge` (exact human decision/device verdict
  named in the issue), `agent-task` (internal agent work),
  `ready-to-review` (merged, -R final check only; STOP rule 7),
  plus `good first issue` / `help wanted` for contributor-ready
  work. A user report must never drown in agent tasks.
- **Claim before building**: comment on the issue (assignee when
  possible) before starting, so parallel developers do not
  duplicate work. A stale claim is released with a comment naming
  the last activity; the next developer re-claims the same way.
- Before closing: comment **how and why** it was done, with evidence
  (tests, CI runs, snapshots, merge commit, dev stamp or release)
  and the reopen path. Partial fix = reopen or file the
  remainder; "closed" must mean verified, not merged.

## Pull requests

- Title: what + `refs #N`. Body: why, what changed, evidence, limits.
- Evidence by change type:
  - **UI-visible:** snapshot + asciinema cast. CI (snapshot workflow)
    uploads the `herdr-rtui-cast` artifact — link the run/artifact, or
    upload to asciinema.org and link it. Locally:
    `python3 scripts/record-cast.py` (demo TUI, scripted keys; do not
    commit the cast file). Oddity seen in the cast = new issue with
    cast link + timestamp.
  - **Logic:** test output (new/updated tests named for the behavior).
  - **Docs:** link/version check plus the English / 中文 + GitHub page parity check above, stated in the PR.
  - **Release/CI:** asset/workflow verification output.
  - A demo cast is not evidence for a non-UI claim. Demo/mock proof
    never upgrades a live claim.
- State limits honestly in the PR (e.g. Windows live-hc demo-only,
  Termux prebuilt is no-QuickJS, PTY pane is polling + line send).
- Public writing stays generic: no private, company, or
  machine-specific details in README, docs, commits, issues, or
  release notes. Say "headless / no-GPU machines".

## Self-review gate (every PR, before claiming done)

Demo-good is not good. Run the real binary and look at it like a user —
see `docs/self-review.md`:

```sh
sh scripts/verify-real.sh               # anti-fake hard gate
python3 scripts/self-review.py --build   # real run + nonsense checks
```

`verify-real.sh` is the hard gate; any FAIL blocks the PR: no stub
markers (`todo!`/`unimplemented!`/TODO/FIXME) in production code outside
documented intentional stubs, `cargo test --workspace --exclude deskdive`,
`cargo test --no-default-features` (no-QuickJS path),
`HC_SOCKET=<missing> --check` exits nonzero and never passes on demo
data, `--snapshot --demo` renders labelled demo, and self-review.py.
The gate belongs in CI; until it runs there, paste local gate output in
the PR and state `UNVERIFIED: gate not in CI`.

Then the critic pass, in the PR / how-why comment:

- **Evidence per claim.** Every "fixed / works / live" names the
  command, output, snapshot, or cast that proves it. No evidence =
  delete or downgrade the claim.
- **`UNVERIFIED:` list.** Anything not actually run, with why (no live
  hc here, other OS not run, browser not opened). Silence about a gap
  reads as a claim — list it.
- **Self-critique.** Name what could still be nonsense: the frame you
  didn't look at, the path the script doesn't exercise, the doc that
  may now be stale. Fix it, file it, or accept it in Limits.
- Every `WARN` is fixed, filed as its own issue, or explicitly accepted
  in Limits — never silently ignored. A standing WARN nobody can fix
  in the PR is a bug in the checker; file it.
- If the gate missed a gap a human found, the fix PR adds a gate or
  self-review check for it in the same PR.
- Open the snapshots: default frame makes sense, main pane biggest,
  nothing blank/cut/mislabelled, demo always labelled demo, real means
  real hc + real shell.

## Build / test / verify

```sh
cargo build --workspace --exclude deskdive
cargo test --workspace --exclude deskdive
cargo test --workspace --exclude deskdive --no-default-features   # JSON-mod path, no C compiler
cargo check -p deskdive   # vendored desktop crate (refs #811); plain cargo build/test stays thin via default-members
cargo run -p herdr-rtui -- --check --demo
cargo run -p herdr-rtui -- --snapshot --demo
cargo run -p herdr-rtui -- --help    # grouped help
cargo run -p herdr-rtui -- --skill   # agent skill text (skills/herdr-rtui/SKILL.md)
```

- Every mod in `mods/` passes `--check --demo` and `--snapshot --demo`;
  CI snapshots every mod. New mods need a gallery card + preview
  (`scripts/gallery-previews.py`).
- Live behavior is verified against a real `hc`
  (`scripts/test-real-hc.sh`, upstream binary preferred) before it is
  claimed or released. Demo/mock proof is not release proof.
- Converter/report tools list what is **not supported** with line
  numbers; nothing silently dropped. (This is a maintenance rule: the
  report is how compat regressions get caught.)

## Releases (invariants; mechanics in docs/release-checklist.md)

- **Dev (default):** x86_64 glibc desktop build (AlmaLinux 8
  container, GLIBC ≤2.28, desktop feature built in, HUD auto-on
  with `--no-desktop` opt-out; refs #839) is the default dev
  download, + aarch64 musl for the try page + Windows; Android
  stays musl-based, desktop feature off, no dev APK (refs #415).
  Auto-built on every merge to `main`, published to the rolling
  `dev` prerelease. Never "Latest", never npm, never all
  platforms for dev. Formal release matrix unchanged.
- **Full (human-ready only):** all platforms only when a human says
  ready — manual full test matrix, then manual full release + tag,
  after the gate passes (real-hc verification, full CI green,
  snapshot + Pages). A tag push alone is not human-ready.
- **npm publish is manual + human-ready only**, after full release
  assets are verified. A GitHub Release never auto-publishes npm.
- Assemble the changelog fragments into `CHANGELOG.md`
  (`python3 scripts/changelog.py assemble --version V --date D --write`,
  dry-run first); verify every asset + `SHA256SUMS.txt` on the
  release page (checksums must verify the files users actually
  download). Version lines (`Cargo.toml` / npm / status) hold the last
  *released* version and sync after shipping, so dev stamps roll to
  the next patch — do not bump them ahead of the formal tag.

## When a rule here is wrong

Do not quietly break it. File an issue proposing the change to this
file, with the reason. Rules that live only in this file get missed;
where a rule can be checked by CI or the PR template, prefer that, and
keep this file short enough to actually read.
