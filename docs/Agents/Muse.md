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

## Real testing on the VM (live hc + a real agent TUI)

Demo proof never upgrades a live claim (AGENTS.md). For agent-TUI
claims (e.g. OpenCode), run the real stack on the VM: real
`herdr-core`, real agent, real `herdr-rtui` — in that order, so a
failure is attributable to one layer.

Setup, isolated per topic (never share a checkout with another
chat): fresh clone under `~/workspace/hr-<topic>/`, plus `home/`,
`project/` (throwaway git repo with a unique marker file), and
`evidence/` beside it. Pin versions and record them with the hr
commit (e.g. `opencode-ai@1.19.6` via a local npm prefix, not
global; bundled/pinned `hc`). Build hr from current `main`.

Environment traps, all hit in practice:

- Source an `env.sh` that sets `HOME`, `XDG_*`,
  `HERDR_RTUI_HOME`, `HC_SESSION`, and `PATH` from one absolute
  `ROOT`. After overriding `HOME`, `~` points into the sandbox —
  use absolute paths everywhere after that, or commands silently
  run in the wrong directory.
- `HC_SESSION` must be short (e.g. `oc1`): the socket path under a
  deep sandbox `HOME` exceeds the ~107-byte unix-socket limit and
  hc refuses with a usage error naming the length.
- Free-tier agent models can be exhausted ("Free usage exceeded,
  retrying in 21h") and `opencode run` then hangs with no output
  instead of failing. Always wrap agent runs in `timeout -k`, and
  check the agent TUI screen (`hc read <t> --lines 0`) for the
  real reason before blaming hr. A prompt round-trip needs a
  working provider; render/input/status checks do not.

Sequence:

1. Baseline without hr: agent `--version`, model list, then
   `hc run --bg --name <t> --cwd <project> <agent> -m <model>`,
   `hc ls`, `hc read <t> --lines 0`. Note `cols`/`rows` from
   `hc get` (bg terminals default to 200x120) and `status`
   (agents may report `null`; hr can only surface what hc knows).
2. hr read path: `--check --no-config` (must say hc connected and
   list the terminal), then `--snapshot --no-config`. Grep the
   snapshot for text that is on the agent screen (from step 1) —
   a blank pane with rc=0 is a FAIL, not a pass.
3. hr interactive: drive the live TUI in a PTY (adapt
   `scripts/record-cast.py`, live not demo, fixed size), focus the
   pane, and type through hr's own keys — `hc send` bypasses the
   input path under test. A local slash command (e.g. `/models`)
   proves input without needing inference. Verify the effect with
   `hc read --lines 0`, quit hr, and confirm the agent survives in
   hc and hr can reattach.
4. Working state: send a real prompt only with a working
   provider. While it works, capture `hc ls`/`hc get` status and
   an hr snapshot; compare hr's badge against hc's truth.
   Known hazard: `terminal.read` with `lines > 0` asks hc to
   stitch history above an alt-screen; while an agent is working
   that can take ~25s, far past hr's read deadline, so the pane
   shows "read failed". `lines: 0` (screen only) returns in
   milliseconds. Measure both before claiming a read bug is fixed.
5. Geometry: a 200x120 agent screen centers its UI around
   line 50+, column 65+. A pane showing the top-left region is
   blank even when every read succeeds. Snapshot evidence must
   show the agent's actual UI text, not just hr chrome.

Evidence: upload the PTY cast to asciinema.org (the `asciinema`
CLI in a venv works unlinked; uploads expire in 7 days) and link
it with a timestamp, plus snapshots, `hc` JSON, versions/commit,
and an explicit `UNVERIFIED:` list. Clean up only your named
terminal (`hc kill`/`hc rm`); never stop a core other chats use.

Multi-agent, no sign-in: agents are useful test fixtures even
unauthenticated. OpenCode (free tier exhausted) + Antigravity
CLI `agy` (not signed in) + a shell, three live terminals in one
hc session, exercised: per-agent screen geometry (centered vs
top-left anchored), status badges (agy reports
`status {state: blocked, kind: auth}` and hr surfaces
`[blocked]` + blocked count; OpenCode reports `status: null`),
and j/k pane switching with each pane rendering its own agent.
Drive the PTY across all panes and grep the capture for each
agent's marker text and zero `read failed`. A model reply is
the only thing sign-in/provider adds; say so as `UNVERIFIED:`
instead of blocking the whole test on auth.

Agent fixture matrix (2026-12-13, no sign-in, one hc session,
all rendered in hr with zero read-failed): OpenCode 1.19.6
(centered UI, status null), Antigravity agy 1.5.30 (blocked/auth),
Codex 0.177.4 (sign-in menu, status null; the VM image's bundled
codex was an incomplete alpha stub — install the packaged CLI),
Claude Code 2.1.346 (onboarding theme picker, status null; first
launch can exit on a proxy timeout, retry), Gemini CLI 0.73.0
(folder-trust dialog, status null, title reports Ready), Qwen
Code 0.29.10 (blocked/auth, Connect a Provider). Status badges
only appear for agents that report status to hc (agy, qwen);
absence is agent/hc-side, not an hr rendering bug. Install each
agent into a local prefix beside the sandbox, never global.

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
