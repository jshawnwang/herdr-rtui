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

Today `exec`/`hc`/`notify` are throw/reject stubs; no
`fetch`/`llmComplete`, no HTTP client dep. Existing patterns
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

### Script interrupt/cancel (#216): bounded, one sharp edge

The loader interrupt handler is runtime-wide with a shared
deadline (1 s load, 250 ms tick/click), heap/stack/timer
caps. A mod-evaluated script inherits the bound per
synchronous segment; no total wall-clock budget (a
`sleep(0)` loop runs forever, UI-safe). Sharp edge: an
interrupt poisons the whole mod session — recovery only via
hot reload/switch/restart. Script timeout must become a
script error, not a dead mod (~50–120 LOC loader fix,
prerequisite for running model-written scripts).
Cancel-from-UI is cooperative between awaits; the 250 ms
budget is the preemption for synchronous segments.

## Slices

1. This slice: panel, plain live/demo + config status,
   example script via restricted tools, audit/budgets/caps,
   cooperative cancel. spawn/wait/llm throw clearly.
2. Loader interrupt-as-script-error fix (#216) + async
   request plumbing + typed `hc`/`notify` bindings.
3. Vendor import (pi-codemode subset + launcher patch),
   spawn/wait/inspect, worktrees, result contract.
4. `llmComplete` host binding + pi-ai subset vendor,
   `tools.llm.*` with budgets; ask overlay after that.
