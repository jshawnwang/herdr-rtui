# Working with Muse

Muse-specific session organization for this repo. `AGENTS.md` is the canonical
maintenance rulebook; if they disagree, `AGENTS.md` and the human's latest
instruction win. Keep this file short: it is read often, so every line must earn its tokens.

`docs/Agents/` holds per-agent special handling: common rules stay in
`AGENTS.md`; each agent reads only its own file (this one for Muse) so
other agents' quirks do not burn tokens here.

## Chat topology

Side chats keep topics from mixing. One topic = one request chat
and one implementation chat (below); they are not a per-PR ritual
beyond that. Separate 1:1 threads, each with its own context.

- **Main chat:** direction, decisions, priorities, final reports.
- **Stay put when the topic already matches:** if the current chat
  clearly owns the work, PR included, discussion, CI, fixes, and
  close-out live there. Do not create an empty PR side chat just
  because a PR exists.
- **Create a side chat only** when a new topic would derail the
  current thread, or parallel work needs separate context/ownership.
  Name it by topic (add `PR #<number>` when that helps find it),
  seeded with issue, branch, goal, status, evidence, `UNVERIFIED:`.
- Before starting, check existing side chats and open PRs/issues;
  continue existing work instead of duplicating it.
- Report merges/blocks back to the owning chat (and main if it
  spawned the work or a decision is needed): PR link, CI, merge
  commit, evidence, `UNVERIFIED:`, next human action. Silent
  completion is a lost result.
- **Topic flow R → I → R:** one topic = **R** (ideas +
  architecture discuss; human judges pick/scope) → R files the
  issue → **I** (implementation chat) implements the picked
  design only, issue comment, PR → review confirm PASS/BLOCK in
  R on the exact PR head → (problem → I → R) → I merges at its
  serial-queue turn (CI green, or Signoff v1/v2 local evidence
  per AGENTS.md), comments the merge commit → R
  checks in `main` + downloaded dev at exact stamp, posts final
  PASS, closes the issue → archive both chats. Human is the
  judge, not the clerk (AGENTS.md STOP rule 7): only picks,
  architecture, breaking changes, real-device verdicts, disputes,
  large surfaces, and releases need the human, labelled
  `needs-judge` with the exact decision named. Titles: `Title -R` / `Title -I`. Request and review
  live in the same chat R; that is fine. What matters is
  implementation independence: I is a dedicated chat per topic
  (never put everything into one implementation chat), builds
  independently, does not pass its own work, and hands evidence
  to R. R reviews against the spec/checklist with a real run and
  does not write I's code. Design/mock previews are R's
  job: R explores options with the human one by one and
  picks; I receives only the picked design to build/ship
  for real (no preview variants in I). `ready-to-review` means
  merged, waiting for the R in-`main`/dev final check —
  short-lived, not a parking lot. Architecture discuss is in R
  before the issue when architecture is open; I never changes
  architecture quietly in a PR. Work is as parallel as possible
  across topics/repos; serial only for merging into the same
  `main`. Other Muses are independent checkers only (review /
  check / missing / inconsistent, findings to R, R verifies
  before filing; no implementing, filing, merging, or closing;
  the main lane never waits for a reply). A separate Reviewer chat
  remains an option for risky core work, not the default.
  See "Review in R: handoff + dev re-check".
- **Lifecycle:** a topic's chats end when the topic does. Before
  archiving, leave enough on GitHub to reconstruct the work
  without the chats: issue how/why + evidence + `UNVERIFIED:`,
  PR link/merge commit, follow-up issues for anything still
  open. Once R has posted the final PASS, closed the issue, and
  that record is complete, archive both chats; never let a chat
  be the only place a decision lives.

## Avoiding side-chat conflicts

- **One owner per unit of work:** one unit = one owning chat (not
  necessarily a new one) = one branch = one VM workspace = one
  browser window. Main chat arbitrates overlaps.
- **Check related work first:** before implementing, search issues/PRs
  (open and closed) for the same problem, read linked comments/labels for
  prior decisions, blockers, or superseded direction, and cite related
  issues (`refs #N`) in the new issue/PR. Finding a duplicate or a changed decision stops the work until main/human reassigns it.
- **Forge is the coordination ledger** (GitHub here; same idea on Gitea):
  chat memory is not. Claim work on the issue (comment + `in-progress`
  label if available) before starting; if another chat owns it, stop and hand off. Check open PRs' changed files for overlap with yours.
- **Draft PR early** to reserve scope/files visibly, even before code is
  ready; link issue ↔ PR in both bodies. Two draft PRs touching the same files = serialize, don't race.
- **Merge is the serialization point:** required CI, branch protection /
  merge queue when available, squash one at a time; after each merge, waiting PRs update from `main` and re-run CI.
- **Partition files:** parallel PRs must not edit the same files.
  Shared files (`AGENTS.md`, `docs/Agents/MUSE.md`, README pair,
  `CHANGELOG.md`) serialize: one PR at a time, others wait or
  rebase after merge.
- **Sync at both ends:** branch from current `main`; before merge,
  re-check `main` moved — update branch, resolve conflicts
  (CHANGELOG: keep both entries), re-run gate/CI. Never force.
- **Isolate runtime:** unique workspace, `HOME`, `HC_SESSION`,
  socket, and evidence dir per chat; never kill a core/terminal
  another chat owns.
- **Surface collisions early:** same issue/file/branch touched by
  two chats = stop, report to main, let human/main assign owner.

## Browser mode, auto-run

Default: in-app browser on the human's device, logged in to
GitHub; human can watch/take over. Cloud browser only if asked
or device unavailable. Routine repo mechanics run without asking
approval; ask only for genuine product decisions (scope, UX,
release, unclear tradeoff).

Browser does GitHub end to end: issues, branches, web-editor
edits, PRs, CI watching, squash-merge when green — for
UI-visible changes only after review passes in R (below) or a
human override — issue how/why comment + merge commit,
`ready-to-review` for the R in-`main`/dev final check; R closes
on PASS (human judges only `needs-judge` items). Verify live surfaces after merge (Pages EN/中文, try
page/unkernel, release assets).
One browser window per parallel unit; send mid-flight deltas to the same
task with exact replacement text. Browser alone is not evidence:
pair with VM verification.

## VM / local computer

- **VM builds/verifies:** clone, toolchains, `cargo test`,
  `scripts/verify-real.sh`, real `herdr-rtui`+`hc` runs, casts.
  Prove first-run behavior with clean `HOME`/controlled `PATH`.
- **GitHub is truth:** VM clones go stale; sync `main` first.
  Local checkout/patch/cast is working material, not deliverable.
- **One workspace per parallel unit/topic** under `~/workspace/`;
  parallel chats never share a checkout.
- Evidence leaves the VM as asciinema links, never `.cast` files
  or VM paths — one internal exception: the pre-push handoff
  (binary path + SHA-256) stays in chat between I and R, never
  in public issue/PR text. Public evidence
  is links only. Repo build/run is owner-authorized; untrusted
  code is not. No secrets in chat, files, casts, or PR bodies.

## Real testing on the VM

For agent-TUI claims, run real herdr-core + real agent + real hr,
in that order. Isolated sandbox per topic: fresh clone,
`home/`, throwaway `project/` with marker file, `evidence/`.
Pin/record agent + hc versions and hr commit; build from `main`;
install agents in local prefixes, never global.

Traps: one `env.sh` sets `HOME`, `XDG_*`, `HERDR_RTUI_HOME`,
`HC_SESSION`, `PATH` from an absolute `ROOT` (after `HOME`
override, use absolute paths, not `~`). Keep `HC_SESSION` short:
deep sandbox socket paths exceed the ~107-byte unix limit.
Wrap agent runs in `timeout -k`; exhausted free tiers can hang
silently. Check the agent screen (`hc read <t> --lines 0`) for
the real reason before blaming hr.

Sequence:

1. Baseline without hr: versions, `hc run --bg`, `hc ls`,
   `hc read --lines 0`; note geometry (bg default 200x120) and
   status (`null` means hr has nothing to surface).
2. hr read path: `--check` must say hc connected and list the
   terminal; `--snapshot` must contain agent-screen text. Blank
   pane with rc=0 is FAIL.
3. Interactive: drive live TUI in a PTY at fixed size, type
   through hr keys (not `hc send`); a local slash command proves
   input without inference. Quit hr; agent must survive/reattach.
4. Working state only with a working provider; compare hr badge
   to hc truth. Hazard: `terminal.read lines>0` stitches
   alt-screen history and can take ~25s while working; `lines:0`
   is milliseconds. Measure both before claiming a read fix.
5. Geometry: centered 200x120 UIs sit near line 50+/col 65+;
   evidence must show agent UI text, not just hr chrome.

No-sign-in agents are valid fixtures for render/input/status;
only model reply needs auth, listed as `UNVERIFIED:`. Matrix
2026-12-13, one hc session, zero read-failed: OpenCode 1.19.6
(centered, status null), agy 1.5.30 (blocked/auth), Codex
0.177.4 (sign-in, null), Claude Code 2.1.346 (theme picker,
null; proxy-timeout retry), Gemini CLI 0.73.0 (trust dialog,
null), Qwen Code 0.29.10 (blocked/auth). Badges appear only
when agents report status to hc. Clean up only your named
terminal; never stop a core other chats use.

## Review in R: handoff + dev re-check

UI-visible work gets an independent review in R before it is
pushed, and a re-check of the merged dev build after. The point
is a normal-user/docs lens: run it like a user, read it like a
user, not like its author. I builds; R reviews; I never passes
its own work and R does not write I's code.

- **Quiet chatter:** handoffs, findings, and blockers only
  between I and R; no running commentary.
- **Pre-push handoff.** Before pushing, I hands R the exact
  pre-merge artifact: binary path + SHA-256 (or page/files +
  hashes for docs), issue/branch/commit, version stamp, target,
  bundled `hc` version, a focused checklist, risky areas, known
  gaps, and its evidence. Internal paths are chat-only (above);
  public evidence stays links.
- **R runs that exact artifact**, real hc-live for binaries,
  never a rebuild or demo: first-run, splits, common programs
  inside panes (vim/less), every hotkey, mouse incl.
  select/copy, stress (many terminals/spaces, rapid keys),
  small sizes (60/80 cols). Check the checklist/risky areas
  against the real run, not paper only. Docs/pages: real
  screenshots at desktop + phone sizes, dark + light.
- **R reports** findings by severity with repro steps +
  snapshot/cast/screenshot, what passed, and `UNVERIFIED:`;
  fix-first items named plainly; a clear **pass** or **block**
  verdict, to I and the human.
- **Blocker gate:** no push/merge with R blockers unless the
  human explicitly overrides. Fix in I, hand over a new artifact
  (new SHA-256), loop until pass or override.
- **Post-merge dev re-check:** after merge, R (or I, reported to
  R) downloads the dev build, pins its exact version stamp,
  verifies checksum, and re-checks blockers/claimed fixes on
  that build: fixed / still present / changed.
- **Identity discipline:** every finding is tied to an exact
  binary SHA-256 or dev version stamp. Never mix findings across
  versions; a new binary or stamp restarts the identity.
- A separate Reviewer chat may still be spun up for risky core
  work; it follows this same handoff/verdict protocol and
  reports into R.

## Test environments

Name the environment in every evidence report. Canonical list:

1. **Local real hc** — agent VM, real herdr-core + real
   herdr-rtui, isolated session. The default proof for live
   behavior.
2. **Downloaded dev build** — the rolling prerelease a user
   actually downloads; pin the exact stamp (`--version`) and
   checksum. Proves packaging/first-run as shipped.
3. **Google Cloud Shell** — browser terminal in tmux
   (`TERM=tmux-256color`); the prefix chord can be eaten by the
   outer layers, geometry is wide/short, long prompts are
   normal. Required for terminal-facing changes, with a
   plain-shell baseline in the same environment (same prompt,
   no hr) before blaming hr. Mask account/project/host in any
   screenshot before public use; synthetic/masked data only.
4. **unkernel try page** — real kernel + hc + hr in the
   browser; proves the try path, not a user's machine.
5. **CI** — build/test/snapshot per platform. Green CI is not
   live proof; platforms whose live-hc path was not run stay
   `UNVERIFIED:`.
6. **Demo / fake-hc / snapshot-only** — partial evidence only;
   never upgrades a live claim.
7. **herdr-app GUI** — required whenever a change claims
   herdr-app compatibility or mirrors its behavior (mod compat,
   host bindings, place/dock, keys, notify, upstream
   alignment). `herdr-app check` runs headless agent-side and
   is repeatable: label that level **herdr-app check-passed**,
   never "GUI verified". GUI rendering stays `UNVERIFIED:`
   until actually run. The check has already caught real mod
   incompatibilities (APIs that exist in rtui but not
   upstream) in a mod whose compatibility was assumed — that
   is why this environment is required for compat claims.
8. **Agent's own herdr-rtui** — the agent runs hr itself
   against real hc for joint live inspection / shared terminal
   with the human; screenshots must be real hc-live, never
   demo. Proves agent-side live behavior and a repro the human
   can see. Limits: agent VM geometry/terminal only; not the
   human's machines, not herdr-app GUI.

Rule: every report names environment + exact version/stamp +
steps; `UNVERIFIED:` names the environments not run that the
claim would need; R checks coverage matches the claim. The
human's own machines and human judgement in R are issue-reporting
and the judge gate, **not** a test environment — never list
them as one. Public text stays generic about environments
(e.g. "headless / no-GPU machines"); no private machine,
account, or company details.

## Evidence, terminology, handoff

- TUI: asciinema link + timestamp (unclaimed uploads expire in 7 days). Logic: named tests + results. Docs: link check and
  EN/中文 parity (`README` pair, `docs/index` pair), Pages verified live after merge when changed.
- Real over demo: demo is explicit preview only; live claims
  need real hc. No live hc: state the actual reason.
- `hr` = herdr-rtui, frontend **of herdr-core** (`hc`), never
  "for herdr" (legacy TUI). herdr-app is upstream; keep mods
  reusable directly or via `convert-mod`.
- PR handoff states: issue/PR/branch/merge commit, named CI
  checks, evidence links, `UNVERIFIED:`, next action and its
  owner (R final check + close, or the exact `needs-judge`
  decision for the human).
