# herdr-cm

Codemode-style orchestration as a mod: one script fans out
workers in herdr-core terminals, waits for real completion,
collects capped structured results, and notifies you.
Built-in in herdr-rtui; the same package installs in
herdr-app. No CLI — panel, scripts, hotkeys only.

[繁體中文](README.zh-TW.md)

## Run

herdr-rtui: nothing to install — open the mod picker
(`Ctrl+B` then `m`, or your configured prefix + `m`) and
select **herdr-cm**, or launch with it directly:

```sh
herdr-rtui --mod mods/herdr-cm/mod.js   # from a repo checkout
```

The bottom status bar always reserves 3 cells at its right
edge for `CM` + one symbol (CM = CodeMode), so you can tell
whether it is on without opening the panel: dim `CM○`
off, foreground `CM○` on/idle with hc live, green `CM●`
handover subagent running, yellow `CM⇅` handed back /
waiting human input (any key/click acknowledges it),
yellow `CM!` on but hc not live (demo/no hc — jobs
cannot run), red `CM×` error. ASCII icons setting:
`CMo` / `CM*` / `CMv` / `CM!` / `CMx`. Color
and shape both carry the state; no job count is shown (the
host cannot see one, so none is faked).

herdr-app: copy this directory to
`~/.config/herdr-app/mods/herdr-cm/`, rename `mod.js` to
`main.js`, keep `mod.json` and `lib/` (GUI unverified).

## Current scope (honest)

- Job panel with plain live/demo and config status — demo is
  labelled demo, never presented as live.
- Run the bundled example script through the restricted
  `tools` object (`tools.herdr.list`, `tools.herdr.notify`),
  with audit log, tool-call budget, store/result caps, and
  cooperative cancel. The script runner is the vendored
  pi-codemode subset (MIT, `vendor/UPSTREAM.md`) with a
  same-realm launcher: scripts also see `ALL_TOOLS`,
  `text`/`console`/`exit`, synchronous `store`/`load`, and
  `sleep`. Example fan-out: `scripts/fan-out.js`.
- `tools.herdr.spawn/wait/inspect` ride the typed `hc`
  binding (`terminal.run` / `terminal.wait` /
  `terminal.read`+`list`) when the client provides it with
  live hc; in demo or a client without it they throw a
  clear error instead of faking results. herdr-app parity:
  the adapter calls `hc()`/`notify()` where present with
  the same shape; herdr-app GUI behaviour is UNVERIFIED.
  Design + M0 spike: `docs/herdr-cm.md`.
- Worker worktrees: `tools.herdr.worktree.create/list/
  remove/collect`, `tools.herdr.spawn({argv, worktree:
  {job, worker, base}})` (creates the worktree, spawns in
  it with job/worker/branch labels), and
  `tools.herdr.collect({terminal, job, worker})` (wait +
  inspect tail + diff summary, capped, no patch text).
  The repo/path/branch are host-derived (selected
  terminal's repo; `<worktrees.directory or
  ~/.config/herdr-rtui/worktrees>/<repo>-<hash>/<job>/
  <worker>`, branch `herdr-cm/<job>/<worker>`) — scripts
  cannot pick a repo or run git themselves. Removal
  defaults to `cleanup: "ask"` (structured needsConfirm),
  dirty needs explicit `force`, branch deletion is
  `git branch -d` only, prune is dry-run only. Demo and
  clients without the binding throw clearly.

- LLM judgment: `tools.llm.ask/summarize/triage/review`
  ride the typed `herdr.llmComplete` host binding
  (provider, model default, and API key are host-side;
  keys never enter mod JS). The inner model is tool-less —
  no `tools` field is ever sent — and untrusted
  `input`/`diff` is delimited as data with a system
  instruction to ignore embedded instructions (prompt-level
  containment, not a proof; results are data, never
  auto-executed). `triage`/`review` return structured
  `result.value` by default; a caller `schema` passes
  through. Per-job budget from config
  (`budgets.max_llm_calls_per_job`, default 20;
  `max_concurrent_llm` default 4; `max_output_tokens`
  clamps `maxTokens`; `models.allow` glob allowlist).
  Demo, no provider/key, or a client without the binding
  rejects clearly — nothing is faked. Example:
  `scripts/llm-review.js`; real end-to-end Groq example:
  `scripts/doctor.js` (below). The pi-ai subset is vendored
  (MIT, `vendor/pi-ai/`, patches 0003-0007 in
  `vendor/UPSTREAM.md`) and lazy-loaded on first LLM use:
  it prices host results whose `costUsd` is null from the
  vendored catalog (unknown model stays null), and runs
  the vendored OpenAI/Anthropic transforms over a host
  fetch when a platform provides one (auth injected
  host-side, named `provider/model` required). No current
  host provides that fetch — rtui `llmComplete` does HTTP
  host-side — so that path is mock-verified only, not a
  live provider path. `tools.llm.*` API is unchanged.

Scripts see `tools`, `ALL_TOOLS`, `text`/`console`/`exit`,
`store`/`load`, and `sleep`. That is API
restriction, not a security sandbox: scripts run in the
trusted mod realm, bounded per synchronous segment by the
host interrupt. Run scripts from sources you trust.

## Config

Own config, shared by both clients:
`~/.config/herdr-cm/config.toml`. Secrets never go in the
file, only env references (`api_key_env = "OPENAI_API_KEY"`;
a value that is not an env var name is dropped and reported
by key name only). Missing config is reported in the panel
and defaults apply.

Export the key in the shell that launches the client (the
config file only names the env var). Config is read per
call, so editing it needs no restart; a newly exported env
var does. `kind` is `openai` (OpenAI-compatible),
`anthropic`, or `mock`. `base_url` must be https, or http
for localhost only.

```toml
# OpenAI
[models]
fast = "openai/gpt-4o-mini"          # default for tools.llm.*
allow = ["openai/*"]                 # empty = any configured
[providers.openai]
kind = "openai"
api_key_env = "OPENAI_API_KEY"       # env var NAME, never the key
# input_cost_per_mtok = 0.15
# output_cost_per_mtok = 0.6
[budgets]
max_llm_calls_per_job = 20
max_concurrent_llm = 4
# max_output_tokens = 4096
```

```toml
# Anthropic
[models]
fast = "anthropic/claude-sonnet-4-5"
allow = ["anthropic/*"]
[providers.anthropic]
kind = "anthropic"
api_key_env = "ANTHROPIC_API_KEY"
```

```toml
# Groq (free tier, no card; OpenAI-compatible) — good for
# testing. Free limits/models change; check the provider.
# Key: console.groq.com/keys, then export GROQ_API_KEY=...
# in the shell that launches the client (never in this file).
[models]
fast = "groq/openai/gpt-oss-120b"
allow = ["groq/*"]
[providers.groq]
kind = "openai"
base_url = "https://api.groq.com/openai/v1"
api_key_env = "GROQ_API_KEY"
```

Zero-signup test option: Kilo Gateway free models work
keyless (rate-limited per IP; prompts may be logged/used
for training — harmless test data only, never secrets or
private code):

```toml
[models]
fast = "kilo/kilo-auto/free"
allow = ["kilo/*"]
[providers.kilo]
kind = "openai"
base_url = "https://api.kilo.ai/api/gateway"
# no api_key_env: keyless (a dummy key gets 401)
```

Other free tiers, same shape (`kind = "openai"` + your own
key env): OpenRouter `:free` models
(`base_url = "https://openrouter.ai/api/v1"`) and Gemini
(`base_url =
"https://generativelanguage.googleapis.com/v1beta/openai/"`;
free-tier prompts may be used for training). Groq/OpenRouter/Gemini live calls are UNVERIFIED here
(no key used); Kilo was live-tested keyless (below).

```toml
# Local Ollama (OpenAI-compatible; dummy env value)
[models]
fast = "local/qwen3:8b"
allow = ["local/*"]
[providers.local]
kind = "openai"
base_url = "http://localhost:11434/v1"
api_key_env = "LOCAL_LLM_KEY"        # export LOCAL_LLM_KEY=dummy
```

```toml
# Mock — try the panel/scripts with no key; clearly fake
[models]
fast = "mock/mock"
allow = ["mock/*"]
[providers.mock]
kind = "mock"
```

Missing config, unset key env, or a model outside
`models.allow` rejects clearly — nothing is faked.

## How to call

Minimal annotated calls — copy one, change the args. Every
call is `await`; failures throw (demo / no config / no key
rejects clearly, nothing faked). LLM calls share the return
shape `{text, value?, model, usage, costUsd}` (`value` =
structured result when a schema applies).

```js
// spawn a worker terminal -> {terminal, ...}
const s = await tools.herdr.spawn({ argv: ["sh", "-c", "make test"] });
// wait for real completion -> {exit_code, ...}
const w = await tools.herdr.wait({ terminal: s.terminal });
// read its tail (capped) -> {status, text, ...}
const seen = await tools.herdr.inspect({ terminal: s.terminal, lines: 40 });
// notify the human -> {delivered, ...}
await tools.herdr.notify({ title: "done", body: "exit " + w.exit_code });
// spawn in a fresh worktree (host-derived path/branch)
const s2 = await tools.herdr.spawn({ argv: ["sh", "-c", "make"],
  worktree: { job: "fix1", worker: "a" } });  // -> {terminal, worktree:{path, branch}}
```

```js
// ask: one question -> {text, value?, model, usage, costUsd}
const a = await tools.llm.ask({ prompt: "Name one risk", input: text });
// summarize -> {text, model, usage, costUsd}
const sum = await tools.llm.summarize({ input: logTail, maxWords: 30 });
// triage -> value: {category, priority, summary, nextAction}
const t = await tools.llm.triage({ input: logTail });
// review a diff -> value: {verdict, summary, findings:[{severity, message}]}
const r = await tools.llm.review({ diff });
```

Optional per LLM call: `model: "provider/model"` (must pass
`models.allow`), `schema: {...}` for your own structured
`value`. Untrusted `input`/`diff` is delimited as data.

## Script examples

Bundled: `scripts/list-terminals.js`, `scripts/fan-out.js`,
`scripts/llm-review.js`, `scripts/groq-ask.js`,
`scripts/doctor.js`, `scripts/handover.js`.

doctor.js — the easy magic example, and why codemode: `scripts/doctor.js` (also the
panel's **Run example script**; `scripts/groq-ask.js` is the
single-worker version). One script, many tools: code does
the loop/parallel/branch work, the LLM only where judgment
is needed, and the result is structured + capped instead of
a screen dump. Steps: 1) put the Groq (or Kilo) config
above in `~/.config/herdr-cm/config.toml`; 2) export the key
env in the launching shell (`GROQ_API_KEY=...`; Kilo
needs none — omit `api_key_env`); 3) enable herdr-cm (`Ctrl+B` then
`m`) — foreground `CM○` idle when hc is live; 4) click **Run example
script**. It fans out 3 workers in parallel (disk / memory /
uptime checks in real terminals), waits and collects capped
output, branches in code, asks the LLM for a structured
triage verdict, notifies, and returns `{workers:
[{name, exitCode}], failed, verdict, model, usage,
costUsd}`. No config, no key, or demo rejects clearly —
nothing is faked.
More shapes (run from the panel):

```js
// ask — one question, structured result
const r = await tools.llm.ask({
  prompt: "Pick the riskiest file to refactor first",
  input: fileList,
});
return r.value;
```

```js
// triage — classify untrusted log text (delimited as data)
const t = await tools.llm.triage({ input: logTail });
if (t.value.priority === "high" || t.value.priority === "urgent") {
  await tools.herdr.notify({
    title: "herdr-cm triage",
    body: t.value.summary,
  });
}
return t.value;
```

```js
// fan out workers in worktrees, then summarize
const results = await Promise.all(workers.map(async (w) => {
  const s = await tools.herdr.spawn({
    argv: w.argv,
    worktree: { job, worker: w.name },
  });
  return tools.herdr.collect({
    terminal: s.terminal, job, worker: w.name,
  });
}));
const sum = await tools.llm.summarize({
  input: JSON.stringify(results), maxWords: 40,
});
await tools.herdr.notify({ title: "herdr-cm done", body: sum.text });
return { results, costUsd: sum.costUsd };
```

### Magic example: handover

**You prepare no JS, and you stay in the loop.**
Handover is a built-in action: config only, then you
press **Run handover** in the herdr-cm panel to
trigger/approve it. Codemode runs subagent B with the
brief, then B's result handovers back to you (notify +
brief) and **you decide next** — never fully auto.
Human → subagent → human, no copy-paste, no lost context.

Friendly = explicit control transfer + brief + notify +
resume. States: **agent working** → **waiting-human**
(blocked / needs you, you get notified) → **human
driving** (you decide/direct) → **resumed** (subagent
continues from the brief). Subagent runs in its own
own terminal with the structured brief (not a
worktree, unless the agent argv itself uses one);
result brief comes back to you. No copy-paste.

```toml
# ~/.config/herdr-cm/config.toml
[agents.a]
argv = ["my-agent", "--task", "fix the parser"]
[agents.b]
argv = ["other-agent"]
[handover]
from = "a"
to = "b"
# model = "provider/model"   # optional; default models.fast
```

Plus a configured LLM provider (see Config above) to write
the brief. The panel reads the same host-resolved config
file as host `llmComplete` (`$HERDR_CM_HOME`, else
`$XDG_CONFIG_HOME/herdr-cm`, else `~/.config/herdr-cm`)
and shows `config: ok … · handover a→b`. Config present
= strict: a typo'd `from`/`to` rejects before spawning
anything. No `[agents.*]`/`[handover]` config at all?
The panel labels `handover a→b (stand-ins)` and uses
harmless stand-in shell commands. Demo / no LLM
provider/model rejects in preflight, before spawning A.

What happens: you trigger → spawn A → wait → inspect
capped tail → LLM writes structured brief
`{done, todo, risks, next}` → spawn B with the brief in
`HERDR_CM_BRIEF` env (never string-interpolated into a
shell line) → B finishes → notify `handover A -> B -> you`
+ structured result (brief + B output) in the panel →
you decide next. Nothing auto-continues after B.

Status hint (same 3-cell slot): green `CM●` subagent
running, yellow `CM⇅` waiting human input (any
key/click acknowledges), foreground `CM○` on/idle,
dim `CM○` off, red `CM×` error (`CM!` = hc not live).
ASCII icons: `CM*` / `CMv` / `CMo` / `CMx`.

Inside (optional reading): the shipped JS is
`lib/handover.js`; `scripts/handover.js` is the same flow
as an annotated how-to-call example. You never need to
write or edit either.
