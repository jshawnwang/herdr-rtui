# herdr-cm

Codemode-style orchestration as a mod: one script fans out
workers in herdr-core terminals, waits for real completion,
collects capped structured results, and notifies you.
Built-in in herdr-rtui; the same package installs in
herdr-app. No CLI — panel, scripts, hotkeys only.

[繁體中文](README.zh-TW.md)

## Run

herdr-rtui: open from the mod picker (`prefix+m`) or

```sh
cargo run -p herdr-rtui -- --mod mods/herdr-cm/mod.js
```

herdr-app: copy this directory to
`~/.config/herdr-app/mods/herdr-cm/`, rename `mod.js` to
`main.js`, keep `mod.json` and `lib/`.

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
  `scripts/llm-review.js`. The pi-ai subset is vendored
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

```toml
[models]
fast = "openai/gpt-4o-mini"
allow = ["openai/*", "anthropic/*"]  # empty = any configured

[providers.openai]
kind = "openai-compatible"
# base_url = "http://localhost:11434/v1"
api_key_env = "OPENAI_API_KEY"
input_cost_per_mtok = 0.15
output_cost_per_mtok = 0.6

[budgets]
max_llm_calls_per_job = 20
max_concurrent_llm = 4
# max_output_tokens = 4096
```
