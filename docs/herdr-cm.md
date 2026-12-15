# herdr-cm — design + M0 spike

herdr-cm is a mod, not a CLI: built-in in herdr-rtui, same
package in herdr-app (`mods/herdr-cm/`, rename `mod.js` to
`main.js`). One codemode-style script fans out workers in
herdr-core (`hc`) terminals via `tools.herdr.*`, waits for
real completion (exit code first, OSC 7501 status second),
collects capped structured results, uses `tools.llm.*` for
judgment, and notifies through the client. Own config:
`~/.config/herdr-cm/config.toml`, secrets by env reference
only. Gap issues: #216–#225 (label `herdr-cm`).

## M0 spike verdicts (measured 2026-12-14)

### Vendor pi-codemode + pi-ai: vendor + C is reasonable

Measured on the actual v1.10.0 packages (MIT):

- pi-codemode (551 KB unpacked, 18 JS files / 3,313 LOC):
  Node-only imports in only 3/18 files, all in the dropped
  transport layer. Kept subset (execution + prelude-source +
  names + source + declarations): 6 files / 1,683 LOC /
  72 KB, 0 Node imports, 0 bare deps. `CodemodeSandboxBase`
  takes a `VmLauncher` — one substantive patch swaps the
  QuickJS-WASM launcher for host-QuickJS eval with a
  restricted `tools` object; one small patch toggles the
  prelude built-in freeze off for same-realm eval.
- pi-ai (4.90 MB unpacked, 227 files / 23,224 LOC): static
  `node:*` in only 5/227 files. Kept subset
  (openai-completions + anthropic-messages +
  classifier-shared): ~41 files / 7,138 LOC / 324 KB.
  Provider SDKs cannot and need not vendor: each is used at
  one call site; patch to a host-fetch transport
  (150–300 LOC) that also keeps API keys host-side.
- Combined shipped size ≈388 KB lean / ≈481 KB full,
  0 runtime deps after 7 numbered patches. Vendor tree +
  patch stack: `mods/herdr-cm/vendor/UPSTREAM.md`.
- A-internal engine (Node process) remains the fallback
  only if script isolation is required — same-realm eval is
  API restriction, not a sandbox.

### rtui host bindings: one new mechanism, then small bindings

At spike time `exec`/`hc`/`notify` were throw/reject stubs;
no `fetch`/`llmComplete`, no HTTP client dep. Existing patterns
(sync host-call envelope, gesture-bound queued effects)
cannot resolve a Promise from a host thread. The one new
mechanism is async request plumbing (JS pending registry +
`take_requests`/`deliver` + worker dispatcher, ~400–600 LOC
once), shared by `hc` (~80–150 LOC, `hc::rpc_call` exists),
`exec` (~200–350), `notify` (~80–150), `fetch` (~200–350 +
dep decision), `llmComplete` (~250–450, host-side keys).
Note the standing decision that generic `run`/`exec` stay
denied for mods (#119): herdr-cm should get a typed,
allowlisted surface, not a general shell.

### Script interrupt/cancel (#216): script error, not a dead mod

The loader interrupt handler is runtime-wide with a shared
deadline (1 s load, 250 ms tick/click), heap/stack/timer
caps. A mod-evaluated script inherits the bound per
synchronous segment. Landed fix: `runScript` brackets the
run with a host script-scope marker
(`__rtui_script_scope(true/false)`, native, feature-detected
so the same package still loads in herdr-app). The interrupt
handler tags a deadline expiry inside script scope host-side
(a JS-global marker could itself interrupt when written
after the deadline); the host entry then grants a fresh
small budget (100 ms) for settling the run and the
status/extract render, and `poison_if_fatal` exempts the
tagged timeout. Measured wrinkle: this QuickJS interrupt
bypasses async-function try/catch and propagates to the
nearest synchronous frame, so `runScript` starts the script
inside a synchronous catch (initial segment) and registers
a `__rtui_script_on_timeout` hook the host calls under the
recovery budget to settle a post-await segment. A runaway
script segment is therefore a script error (`script timed
out (host interrupt): …` in the job result; uncaught
generic cases surface the same label in `last_error`) and
the mod session stays alive and renders it. Limits, honestly: the marker is
cooperative trusted-mod plumbing, not a sandbox; it covers
the whole run including segments after awaits, so a runaway
render while a script is suspended is attributed to the
script for that entry (recovery is bounded, and an interrupt
first seen in extract or after a recovery still poisons);
OOM/stack overflow always poison; a runaway mod with no
script in scope still poisons exactly as before.

Total budget + cancel are cooperative in `lib/core.js`:
`runScript(source, platform, job, { budgetMs })` (default
5 min) checks elapsed wall-clock and the cancel token
(`job.cancelled`, set by the Cancel button) between awaits
the runner provides — before/after every tool call,
before/after the provided `sleep(ms)`, on store/load, and
on return. An `await sleep(0)` loop therefore ends in
`script budget exceeded`, and cancel lands at the next
check. Neither preempts a synchronous segment (the host
interrupt is that bound) or an in-flight tool/host request
(it runs to its own timeout; its result is then discarded
by the after-await check, delivery dropped). Scripts
awaiting their own promises/global sleep bypass the
between-await checks until the next tool/sleep/store call.
In herdr-app there is no script-scope marker yet: budget
and cancel still apply, segment-timeout behavior there is
unverified.

## Slices

1. This slice: panel, plain live/demo + config status,
   example script via restricted tools, audit/budgets/caps,
   cooperative cancel. spawn/wait/llm throw clearly.
2. Loader interrupt-as-script-error fix (#216, landed:
   script-scope marker + recovery budget + total budget /
   cooperative cancel in core), then async request plumbing
   + typed `hc`/`notify` bindings (landed in this slice):
   JS pending registry + `take_requests`/`deliver` (tick
   forced while pending, overlay forwarding, generation-
   tagged stale-drop), bounded dispatcher in the TUI
   (8 workers, 64 outstanding), typed allowlist
   `terminal.run/wait/read/list` with per-method timeout
   caps + 256 KiB result cap + demo/snapshot/check clear
   reject (generic `exec`/`run` stay denied at that slice;
   exec landed later as #353, unverified
   methods rejected), `notify` queued without a gesture,
   rate-limited/coalesced status + bell/OSC 9.
   `tools.herdr.spawn/wait/inspect` wired through the mod's
   platform adapter; herdr-app adapter uses `hc()`/`notify`
   where present, clear degrade otherwise, GUI parity
   UNVERIFIED. Live-hc end-to-end spawn/wait is UNVERIFIED
   until run against a real core (mock-socket tests cover
   the dispatcher path).
3. Vendor import (landed): pi-codemode 1.10.0 subset
   (6 files, MIT, `mods/herdr-cm/vendor/`) +
   same-realm launcher (patch 0001, `lib/launcher.js`) +
   prelude lockdown toggle (patch 0002, the only vendored
   diff). Scripts now run on upstream
   `CodemodeSandboxBase` + prelude: `tools.herdr.*`
   namespaces, `ALL_TOOLS`, `text/console/exit`,
   synchronous `store/load`, output/store caps, call
   records, `// @options:` timeout (may only shorten the
   budget). Honest limit unchanged: same-realm eval is API
   restriction, not isolation; deterministic replay is
   rejected explicitly; `stop()` is cooperative.
   Conformance: `vendor/conformance.mjs` + loader tests.
   Worktrees + result contract landed next (below).
4. `llmComplete` host binding (landed, below) +
   `tools.llm.*` with budgets; pi-ai subset vendor landed
   after that (below); ask overlay still after that.

## llmComplete slice (landed)

Typed host op `herdr.llmComplete(params, {timeoutMs})` on
the async request plumbing. Config is herdr-cm's own
(`$HERDR_CM_HOME`, else `$XDG_CONFIG_HOME/herdr-cm`, else
`~/.config/herdr-cm/config.toml`), read host-side per call:

```toml
[models]
fast = "openai/gpt-4o-mini"      # default for llm.*
allow = ["openai/*", "anthropic/*"]
[providers.openai]
kind = "openai"                  # OpenAI-compatible
api_key_env = "OPENAI_API_KEY"   # reference only
# base_url = "http://localhost:11434/v1"  # local server
# input_cost_per_mtok = 0.15
# output_cost_per_mtok = 0.60
[providers.anthropic]
kind = "anthropic"
api_key_env = "ANTHROPIC_API_KEY"
[budgets]
max_llm_calls_per_job = 20
max_concurrent_llm = 4
```

Params `{model?, provider?, system?, prompt?, input?,
messages?, schema?, maxTokens?, temperature?}`; unknown
params (including any apiKey) reject, roles are
system/user/assistant only (tool-less inner LLM), provider
must be configured and pass `models.allow`, `base_url` is
https or http-localhost only. The key is read from the host
environment named by `api_key_env`; it never enters mod JS,
results, or error text (provider errors are truncated and
redacted). Host budgets: process-wide calls/tokens/
known-cost/concurrency + output cap. Result `{text,
value?, provider, model, usage:{inputTokens,outputTokens,
totalTokens}, costUsd|null, finishReason}`; `schema`
requests JSON, parses it, retries once on invalid JSON.
Demo/`--check`/`--snapshot`, missing config, unconfigured
provider, allowlist miss, and unset key env all reject
clearly — nothing faked (`kind = "mock"` exists only when
explicitly configured, for tests/local dev). Non-streaming
(timeout cap 300 s); streaming/abort granularity is #222,
cooperative script cancel discards an in-flight result.
No generic fetch for mods (`herdr.exec` exists since #353;
llmComplete itself never execs). Live provider run remains
UNVERIFIED until run with a real configured key; mock +
payload/parser tests cover the host path.

## Worktrees slice (landed)

Typed host op `herdr.worktree(action, params, {timeoutMs})`,
actions `create|list|remove|collect` only — the op itself
takes no shell string. Scripts use `tools.herdr.worktree.{create,list,
remove,collect}`, `tools.herdr.spawn({argv, worktree:
{job, worker, base}})` (creates first, spawns with
cwd = worktree path + `herdr-cm.job/worker/branch` labels;
`cwd` + `worktree` together throw), and
`tools.herdr.collect({terminal, job, worker, base, lines})`
(wait → inspect tail capped at 8000 chars → worktree
collect; wait/inspect failures captured, worktree failure
throws).

Host-derived, never mod-supplied: the repo is the git
toplevel of the workdir captured at submit (selected
terminal cwd, else process cwd; `params.repo` is rejected),
the root is settings `worktrees.directory` (upstream key,
now applied: `~/` expands, relative resolves against the
rtui home) else `<rtui_home>/worktrees`, the path is
`<root>/<repo-slug>-<hash8>/<job>/<worker>`, the branch
`herdr-cm/<job>/<worker>`. Job/worker are slugs
(`^[a-z0-9][a-z0-9-]{0,31}$`, no trailing `-`). Unknown
params reject; `base` is shape-validated then resolved to a
SHA via `rev-parse --verify <base>^{commit}`. Per-action
timeout caps (create 120 s, remove/collect 30 s, list
10 s; `timeoutMs` may ask less, more clamps), 256 KiB
result cap, ops serialised on a global mutex, demo/
`--check`/`--snapshot` reject like `herdr.hc`. Git runs
through the hardened workspace runner (driver overrides,
hooks/fsmonitor neutralised, env allowlist, stdout+stderr
drained and capped; mutating ops keep git's locks).
herdr-cm config `worktree.cleanup` defaults `"ask"`
(validated keep|remove|ask); `worktree.root` /
`branch_prefix` remain known-but-unapplied because the
host derives both.

Semantics:

- `create {job, worker, base?}` (base default `HEAD`):
  idempotent when the same path+branch already exist
  (`existing: true`); conflicts are clear errors (path on
  another branch, branch checked out elsewhere, branch
  exists with no worktree, unknown directory at the path).
- `list {}`: porcelain entries (herdr-cm ones tagged with
  job/worker), orphan dirs under this repo's root, orphan
  `herdr-cm/*` branches not checked out, prunable entries,
  and `pruneDryRun` lines (`git worktree prune --dry-run
  --verbose --expire now` — reported, never actually
  pruned). Lists cap at 100 with truncated flags.
- `remove {job, worker, cleanup?, confirm?, force?,
  deleteBranch?}`: `keep` no-ops; `ask` (default) without
  `confirm` returns structured `needsConfirm` (with dirty
  state) instead of removing; dirty without `force`
  returns `needsConfirm` with dirty files; `force` is
  explicit only and reported `forced: true`; locked
  worktrees refuse; a missing directory (orphan admin)
  needs `confirm` even under `cleanup: "remove"`;
  `deleteBranch` is `git branch -d` only — an unmerged
  branch stays and the result says why
  (`branchDeleted: false` + `branchDeleteError`).
- `collect {job, worker, base?}`: head/base SHAs (base
  default: merge-base with the main worktree HEAD), ahead
  count, ≤50 commit subjects, ≤100 dirty files, committed
  + working-tree diff numstat totals, truncated flags.
  No patch text ever leaves the host.

Limits, honestly: checkout runs with filter drivers
neutralised (hardened runner), so smudge-filtered files
land raw in worker worktrees; the repo follows the
selected terminal at submit time, so switching selection
mid-script re-points later calls; herdr-app has no
`herdr.worktree` binding yet — the mod adapter throws
clearly there (GUI parity UNVERIFIED). Live end-to-end
(spawn into a created worktree against real hc) is
UNVERIFIED until run against a real core; temp-repo
integration tests cover create/idempotent/dirty-collect/
ask/force/orphan/deleteBranch/locked.

## LLM tools slice (JS layer)

`tools.llm.ask/summarize/triage/review` in `lib/core.js`,
over `platform.llmComplete(params)`; the mod adapter maps
that to the typed host op
`herdr.llmComplete(params, {timeoutMs})` (`timeoutMs` moves
to the options argument). Host contract: params
`{model?, system?, prompt?, input?, messages?, schema?,
maxTokens?, temperature?, timeoutMs?}` resolve
`{text, value?, provider, model, usage: {inputTokens,
outputTokens, totalTokens}, costUsd: number|null,
finishReason}`. Provider selection, the model default, and
API keys are host-side (config `providers.*` /
`api_key_env`); demo / no provider or key reject host-side
and propagate unchanged, and a client without the binding
(herdr-app today) throws clearly in the adapter — parity
UNVERIFIED, never faked. This JS layer never sends the
host `input` field: untrusted content is delimited into
`prompt`/`messages` here, where the delimiting is testable.

Semantics:

- **Tool-less.** The JS layer only ever sends `{model?,
  system, prompt|messages, schema?, maxTokens?,
  temperature?, timeoutMs?}` — never `tools`/`toolChoice`,
  so the inner model cannot call `tools.herdr.*` or
  anything else. Unknown tool options throw (typos are not
  silently ignored).
- **Untrusted input is data.** `input`/`text`/`diff` is
  wrapped in per-call `<<<HERDR_CM_UNTRUSTED_INPUT_n>>>` /
  `..._DIFF_n>>>` markers chosen absent from the content
  (the content cannot forge its own closing marker), and
  the system prompt orders the model to ignore embedded
  instructions/role changes/tool requests. The script
  author's `prompt`/`system` stay outside the markers.
  This is prompt-level containment, not a proof: results
  are data for the script and are never auto-executed.
- **Structured by default where it matters.** `triage`
  defaults to `{category, priority, summary, nextAction}`
  (`categories` enum-constrains `category`); `review`
  defaults to `{verdict, summary, findings: [{severity,
  file?, line?, message}]}`. A caller `schema` replaces
  the default and passes through; the parsed value is
  `result.value`, usage/cost ride along in every result.
  `ask` also accepts `messages` passthrough (with
  `input` appended as a delimited user message).
- **Per-job budgets.** `runScript(source, platform, job,
  {config, maxLlmCalls, maxConcurrentLlm,
  maxOutputTokens, modelsAllow})`: explicit opts win, then
  parsed config (`budgets.max_llm_calls_per_job` default
  20, `budgets.max_concurrent_llm` default 4 in config
  defaults, `budgets.max_output_tokens` clamps
  `maxTokens`, `models.allow` glob allowlist checked
  before dispatch when a model is named; a host-chosen
  default model is the host's responsibility). The call
  counter increments synchronously before any await, so
  parallel calls cannot race past it; validation/
  allowlist/unavailable failures throw before dispatch and
  do not burn budget. Concurrency is a per-job semaphore
  (not global across jobs); a call cancelled while queued
  throws at the after-acquire check. Audit names are
  `llm.ask` etc., and each call also counts against the
  generic tool-call budget. Malformed budget/config
  values are script errors, never silently widened.
- **Config.** `lib/config.js` knows `providers.<name>.kind/
  base_url/api_key_env/input_cost_per_mtok/
  output_cost_per_mtok` (anything else under `providers.*`
  is reported unknown), `budgets.max_concurrent_llm/
  max_output_tokens`, and `models.allow` as a TOML array
  of patterns (multi-line allowed). `api_key_env` must
  look like an env var name; otherwise it is dropped and
  reported by key name only, never echoed.
- **pi-ai: vendored** (next section). The subset sits
  behind the host contract above without changing
  `tools.llm.*`.

Example: `mods/herdr-cm/scripts/llm-review.js` (structured
diff review + summary notify; the sample diff contains an
injection line that must be reviewed, not obeyed).
Conformance: `vendor/conformance.mjs` mock-platform checks
(ask/summarize/triage/review, delimiting asserted,
tool-less params, budget exceeded from config/opts/default,
unavailable + host rejection, allowlist/clamp/concurrency,
config parsing). Live provider calls are UNVERIFIED in
this slice (mock platform only; the host binding slice
owns live verification).

## pi-ai vendor slice (landed)

The pi-ai 1.10.0 subset from the M0 spike is vendored under
`mods/herdr-cm/vendor/pi-ai/` (MIT; pin, per-file pristine
sha256, and sync notes in `vendor/UPSTREAM.md`): import
closure of `api/openai-completions` +
`api/anthropic-messages` + `api/classifier-shared`
(41 files / 7,138 LOC / 324 KB pristine) plus the
anthropic/openai catalog JSON snapshot (42 KB; also shipped
as generated `lib/pi-ai-catalog.js` because the mod realm
cannot import JSON). Patches continue the pi-codemode
numbering, all local-only with why in each patch file:
0003 OpenAI SDK -> host-fetch transport, 0004 Anthropic SDK
-> host-fetch transport + APIError shape (federation/OAuth
client variants deleted), 0005 telemetry no-op stub, 0006
env/auth stubs (keys host-side; every guarded Node
specifier gone) + classifier json-request host-fetch auth,
0007 inline ESM partial-JSON parser replacing the CommonJS
dependency. After patches: 0 bare imports, 0 Node
specifiers; the only `process` reads are
`utils/identity.js` behind a `typeof process` guard.

Wiring, honestly (`lib/pi-ai.js`, lazy-loaded by
`lib/core.js` on first LLM use so the subset is not parsed
at mod load; `tools.llm.*` API unchanged):

- **Cost enrichment (live in rtui today).** When a host
  `llmComplete` result has `costUsd: null`, the adapter
  prices its usage with the vendored `calculateCost` over
  the catalog snapshot or config `providers.*` rates.
  Unknown model stays null — never a faked 0. If the
  adapter cannot load in a client, the plain host result
  stands.
- **Host-fetch completion (mock-verified only).** When a
  platform provides `llmFetch` — a host fetch that injects
  auth host-side — and the model is named `provider/model`,
  `tools.llm.*` runs the vendored transforms/streaming
  parsers over it (tool-less, delimited input, schema with
  one repair retry, same result shape; no API key or
  authorization header in mod JS). No current host provides
  `llmFetch`: herdr-rtui's typed `llmComplete` does HTTP
  host-side, non-streaming, and herdr-app parity is
  UNVERIFIED. A completion failure after dispatch
  propagates; there is no silent second call. An unnamed
  model (host default) always uses `llmComplete`.
- Host globals the subset needs (TextDecoder, Headers,
  structuredClone, AbortController, performance) are
  shimmed by the adapter when the realm lacks them.

Evidence: `vendor/conformance.mjs` pi-ai section (29 checks
total: vendor-tree import grep, calculateCost tiers,
transformMessages, classifier usage/post, partial JSON,
stubs, catalog/enrichment, mock host-fetch OpenAI +
Anthropic SSE, schema repair, provider error shape, core
wiring) and a Rust loader test running the llmFetch +
enrichment paths in the real QuickJS realm. Live provider
calls are UNVERIFIED (mock only, no key, no network).

## Status indicator + examples

Bottom status bar, right edge: a fixed 3-cell slot, always
reserved so the rest of the bar never shifts — `CM` +
symbol (CM = CodeMode). Dim `CM○` = herdr-cm not
enabled; foreground `CM○` = enabled (docked any place
incl. place=none and the persisted default, or open as
overlay), hc live, idle; green `CM●` = handover
subagent running; yellow `CM⇅` = handed back, waiting
human input (any key/click acknowledges); yellow `CM!`
= enabled but hc not live (demo/no hc, jobs cannot
run); red `CM×` = error (another mod's error is never
attributed to CM). ASCII icons:
`CMo`/`CM*`/`CMv`/`CM!`/`CMx`. Shape and color
both carry state. No job count: running-job state is not
host-visible, so none is shown rather than faked. Enable:
mod picker (`prefix+m`) → herdr-cm, or `--mod
mods/herdr-cm/mod.js`; herdr-app copy + rename `main.js`
(GUI UNVERIFIED). Config examples (OpenAI / Anthropic / Groq free tier
`groq/openai/gpt-oss-120b` via
`https://api.groq.com/openai/v1` + `GROQ_API_KEY` env /
local Ollama dummy env / mock; OpenRouter `:free` and
Gemini free alternatives noted) and script examples
(ask / triage / fan-out + summarize, plus real
end-to-end `scripts/doctor.js` = panel Run example:
3 parallel workers, collect capped, code branches, LLM
triage verdict, notify, return `{workers, failed,
verdict, model, usage, costUsd}`; `groq-ask.js` single-
worker variant; Kilo keyless zero-signup config noted
(prompts may train — harmless data only), live-tested;
live Groq call UNVERIFIED, no key used) live in
`mods/herdr-cm/README.md` + `README.zh-TW.md`.

## Magic example: handover (built-in, config only)

The user prepares NO JS and stays in the loop
(refs #230): human triggers/approves, codemode runs
subagent B with the brief, B's result handovers back to
the human (notify + brief), human decides next — never
fully auto. Friendly = explicit control transfer +
brief + notify + resume: agent working ->
waiting-human (blocked/needs human, notify) -> human
driving (human decides/directs) -> resumed (subagent
continues from the brief). Subagent runs in its own
own terminal (not a worktree unless the agent argv
itself uses one); result brief back to human. Result carries
`state: "waiting-human"` + the state list. Status hint
in the same 3-cell CM slot, host-visible via the typed
`herdr.handoverState("running"|"waiting"|"idle"|"error")` effect
(allowlisted, display only): green `CM●` subagent
running, yellow `CM⇅` waiting human input (any
key/click acknowledges), foreground `CM○` on/idle,
dim `CM○` off, red `CM×` error (`CM!` blocked/no-hc
kept; handover error wins over blocked); ASCII
`CM*`/`CMv`/`CMo`/`CMx`. Off wins over the hint. Handover is a
built-in panel action
(**Run handover**): config
`[agents.<name>] argv` + `[handover] from/to/model` in
`~/.config/herdr-cm/config.toml`, press the button. The
shipped JS (`lib/handover.js`, `handoverScript(config)`)
spawns A -> wait (real exit code) -> inspect capped tail
-> `tools.llm.summarize` brief `{done, todo, risks, next}`
-> spawns B with the brief in `HERDR_CM_BRIEF` env (never
shell-interpolated) -> wait/inspect B -> notify
`handover A -> B -> you` -> structured `{brief,
humanDecidesNext, a:{exitCode}, b:{exitCode, output},
model, usage}` back to the human. No
agents/handover config at all = harmless stand-in
shell commands, labelled `(stand-ins)` in the panel;
config present is strict (typo'd from/to rejects
pre-spawn). The panel reads the host-resolved config
path (`herdr.herdrCmConfig()`, same file host
llmComplete reads; config dir is a read root) and
reloads it per run; preflight (live hc, llm binding,
agents, LLM provider/model) rejects before spawning A.
A's output is untrusted data, delimited by
`tools.llm.*`. Demo / no LLM config rejects clearly.
`scripts/handover.js` is the same flow as an annotated
how-to-call example (inside/optional reading, not
user-authored). Docs EN/繁中 parity in
`mods/herdr-cm/README.md` + `README.zh-TW.md`; mock
end-to-end in `vendor/conformance.mjs` (labelled mock).
