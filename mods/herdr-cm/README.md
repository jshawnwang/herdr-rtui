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
  clear error instead of faking results. `tools.llm.*`
  still needs its host binding slice. herdr-app parity:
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

Scripts see `tools`, `ALL_TOOLS`, `text`/`console`/`exit`,
`store`/`load`, and `sleep`. That is API
restriction, not a security sandbox: scripts run in the
trusted mod realm, bounded per synchronous segment by the
host interrupt. Run scripts from sources you trust.

## Config

Own config, shared by both clients:
`~/.config/herdr-cm/config.toml`. Secrets never go in the
file, only env references (`api_key_env = "OPENAI_API_KEY"`).
Missing config is reported in the panel and defaults apply.
