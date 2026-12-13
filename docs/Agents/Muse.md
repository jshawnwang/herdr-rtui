# Working with Muse

Muse-specific operating details for this repo. `AGENTS.md` stays
the canonical maintenance rulebook (issues, PRs, review, releases);
this file only records how Muse sessions are organized around
that work. If the two ever disagree, `AGENTS.md` and the human's
latest instruction win.

## Chat topology

Side chat is a Muse function: separate 1:1 threads with their
own context, alongside the main chat. Use them so parallel work
does not tangle one long conversation.

- **Main chat** — direction, decisions, priorities, and final
  reports. The human steers here; results come back here.
- **One side chat per PR.** When a PR is opened (or is about to
  be), create a side chat named `PR #<number> <short title>`.
  Seed it with: the issue, branch, goal, current status, evidence
  links, and `UNVERIFIED:` items. PR discussion, CI watching,
  review fixes, and close-out for that PR live in its side chat,
  not in main and not in another PR's chat.
- **Topic side chats** for design/UX threads that span several
  PRs (e.g. mod design, user experience, docs parity). Topic
  chats decide direction; the PRs they spawn still get their own
  PR side chats.
- **No duplicate work.** Before starting, check existing side
  chats and open PRs/issues for the same work. If a PR side chat
  already exists, continue there instead of opening a second one.
- **Report back.** When a PR merges or blocks, report to the main
  chat (and the spawning topic chat if any): PR link, CI result,
  merge commit, evidence links, `UNVERIFIED:` items, and the next
  human action. A side chat finishing silently is a lost result.

## Browser mode, auto-run

The human works with Muse in the browser, logged in to GitHub.
For routine repo mechanics, just run it — do not ask for approval
first:

- Create issues, branches, PRs; watch CI; squash-merge when green.
- Ask only when a product decision is genuinely the human's:
  scope, UX choice, release, or a tradeoff with no clear default.
- Merging is not closing. Comment how/why + evidence on the
  issue, label `ready-to-review`, and leave the close to the
  human (AGENTS.md STOP rule 7).
- **Which browser.** Default is the in-app browser on the
  human's device, already logged in to GitHub; the human can
  watch or take over the live session. Use a cloud browser only
  when the human asks or the device browser is unavailable, and
  say which one a task ran in when it matters.
- **What browser mode does.** GitHub web actions end to end:
  file issues, create branches, edit files in the web editor
  (one commit per file is fine), open PRs, watch CI checks,
  squash-merge when green, comment how/why on the issue, apply
  `ready-to-review`. Also verify live surfaces after merge:
  GitHub Pages (EN/中文), try page / unkernel, release assets.
- **One window per PR.** Each PR side chat drives its own browser
  window/task. Never mix two PRs, or a PR and an unrelated site
  task, in one window; updates for a running task go to that
  task, not a new window.
- **Deltas mid-flight.** If the human corrects wording or scope
  while a browser task runs, send the delta to that same task
  with exact replacement text; do not restart the task or open a
  competing PR.
- **Browser is not evidence by itself.** A page looking right is
  a check, not proof. Pair it with VM verification (tests, real
  run, cast) per the evidence tiers, and report both.

## VM / local computer

Muse also has its own Linux VM with a terminal, filesystem, and
internet. Browser and VM divide the work:

- **VM builds and verifies.** Clone the repo, install toolchains,
  run `cargo test` and `scripts/verify-real.sh`, run real
  `herdr-rtui` + `hc` scenarios, and record asciinema casts.
  Clean-environment runs (fresh `HOME`, controlled `PATH`) are
  how first-run behavior is proven — e.g. only `herdr-core` on
  PATH, or no `hc` at all.
- **Browser acts on GitHub.** Logged-in web actions (issues, PRs,
  merges, labels) go through the browser. One browser window per
  task; do not mix two PRs in one window.
- **GitHub is the source of truth.** VM clones go stale. Sync
  from `main` before starting, and never treat a local checkout,
  patch file, or cast on disk as the deliverable — the PR, issue
  comment, and uploaded cast link are.
- **One workspace per PR/topic.** Parallel side chats must not
  share a checkout. Use a per-PR or per-topic directory under
  `~/workspace/` (e.g. `~/workspace/hr-pr-<number>/`) so builds,
  branches, and evidence do not collide.
- **Evidence leaves the VM.** Upload casts to asciinema.org and
  link them; do not hand over `.cast` files or VM paths as
  evidence. Local files are working material, not results.
- **Care with code execution.** Building/running this repo on the
  VM is owner-authorized. Untrusted code (third-party mods,
  unknown scripts, pasted commands) is not: inspect first, and
  never put secrets in chat, files, casts, or PR bodies.

## Evidence the human can read

- **TUI behavior:** upload the asciinema cast to asciinema.org
  and link it in the PR/issue, with a timestamp for the key
  moment. Do not hand over a raw `.cast` file as evidence.
  Note: unclaimed uploads expire in 7 days.
- **Logic:** tests, named in the PR with results.
- **Docs:** link/path check, plus English/中文 parity —
  `README.md` ↔ `README.zh-TW.md` and `docs/index.html` ↔
  `docs/index.zh-TW.html` — verified live on GitHub Pages after
  merge when Pages content changed.
- **Real over demo.** Demo data is explicit preview only
  (`--demo`, or the user choosing it at the no-hc notice). A
  claim about live behavior needs a real herdr-core run; demo
  proof never upgrades a live claim. If no live `hc` is
  reachable, say the actual reason instead of showing demo.

## Terminology

- `hr` is this project (herdr-rtui), a frontend **of
  herdr-core** (`hc`). Never call it a frontend "for herdr".
- `herdr` alone means the legacy herdr TUI, a different thing.
- herdr-app is effectively the upstream: keep compatibility as
  much as possible; herdr-app mods should be reusable directly
  or via `convert-mod`.

## Handoff checklist (per PR side chat)

Before calling a PR done, its side chat should be able to state:

1. Issue and PR links, branch, merge commit (or why not merged).
2. CI result, named checks, not just "green".
3. Evidence links (cast, snapshot, tests) per AGENTS.md tiers.
4. `UNVERIFIED:` list — what was not checked, plainly.
5. Next human action: usually verify on their environment and
   close the issue.
