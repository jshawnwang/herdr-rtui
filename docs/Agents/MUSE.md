# Working with Muse

Muse-specific session organization for this repo. `AGENTS.md` is the canonical
maintenance rulebook; if they disagree, `AGENTS.md` and the human's latest
instruction win. Keep this file short: it is read often, so every line must earn its tokens.

`docs/Agents/` holds per-agent special handling: common rules stay in
`AGENTS.md`; each agent reads only its own file (this one for Muse) so
other agents' quirks do not burn tokens here.

## Chat topology

Side chats keep topics from mixing; they are not a per-PR ritual —
except the job-specific Reviewer chat for UI work (below).
Separate 1:1 threads, each with its own context.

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
- **Reviewer chat (UI jobs):** one job-specific Reviewer side chat
  per UI job, created for that job only; it ends with the job
  (lifecycle below). See "Reviewer: binary handoff + dev re-check".
- **Lifecycle:** a side chat ends when its topic does. Before
  archiving it, leave enough on GitHub to reconstruct the work
  without the chat: issue how/why + evidence + `UNVERIFIED:`, PR
  link/merge commit, follow-up issues for anything still open.
  Once the issue and PR are closed and that record is complete,
  archive the side chat; never let it be the only place a
  decision lives.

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
UI-visible changes only after a Reviewer pass (below) or a human
override — issue how/why comment, `ready-to-review`; human
closes. Verify live surfaces after merge (Pages EN/中文, try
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
  or VM paths — one internal exception: the Reviewer binary
  handoff (path + SHA-256) stays in chat between owning and
  Reviewer chats, never in public issue/PR text. Public evidence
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

## Reviewer: binary handoff + dev re-check

UI-visible work gets an independent Reviewer before it is pushed,
and a re-check of the merged dev build after. The point is a
normal-user/docs lens: run it like a user, read it like a user,
not like its author.

- **One job-specific Reviewer chat per UI job** (a bug fix counts;
  include related bugs). It looks at that job only. The Reviewer
  does not fix code, and the owning chat does not pass its own
  work. Findings too far/unrelated: file an issue and start a new
  side chat for that fix; do not expand this job's scope.
- **Quiet chatter:** handoffs, findings, and blockers only between
  owning and Reviewer chats; no running commentary.
- **Pre-push binary handoff.** Before pushing, the owning chat
  hands the Reviewer the exact pre-merge binary: workspace path +
  SHA-256, issue/branch/commit, version stamp, target, bundled
  `hc` version, a focused checklist, risky areas, known gaps, and
  its evidence. Internal paths are chat-only (above); public
  evidence stays links.
- **Reviewer runs that exact binary**, real hc-live, never a
  rebuild or demo: first-run, splits, common programs inside
  panes (vim/less), every hotkey, mouse incl. select/copy,
  stress (many terminals/spaces, rapid keys), small sizes
  (60/80 cols). Check the checklist/risky areas against the real
  run, not paper only.
- **Reviewer reports** findings by severity with repro steps +
  snapshot/cast, what passed, and `UNVERIFIED:`; fix-first items
  named plainly; a clear **pass** or **block** verdict. Report
  goes to the owning chat and the human.
- **Blocker gate:** no push/merge with Reviewer blockers unless
  the human explicitly overrides. Fix, hand over a new binary
  (new SHA-256), loop until pass or override.
- **Post-merge dev re-check:** after merge, the Reviewer
  downloads the dev build, pins its exact version stamp, verifies
  checksum, and re-checks blockers/claimed fixes on that build:
  fixed / still present / changed, reported the same way.
- **Identity discipline:** every finding is tied to an exact
  binary SHA-256 or dev version stamp. Never mix findings across
  versions; a new binary or stamp restarts the identity.

## Evidence, terminology, handoff

- TUI: asciinema link + timestamp (unclaimed uploads expire in 7 days). Logic: named tests + results. Docs: link check and
  EN/中文 parity (`README` pair, `docs/index` pair), Pages verified live after merge when changed.
- Real over demo: demo is explicit preview only; live claims
  need real hc. No live hc: state the actual reason.
- `hr` = herdr-rtui, frontend **of herdr-core** (`hc`), never
  "for herdr" (legacy TUI). herdr-app is upstream; keep mods
  reusable directly or via `convert-mod`.
- PR handoff states: issue/PR/branch/merge commit, named CI
  checks, evidence links, `UNVERIFIED:`, next human action
  (usually verify + close issue).
