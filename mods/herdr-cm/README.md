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

## First slice (honest scope)

- Job panel with plain live/demo and config status — demo is
  labelled demo, never presented as live.
- Run the bundled example script through the restricted
  `tools` object (`tools.herdr.list`, `tools.herdr.notify`),
  with audit log, tool-call budget, store/result caps, and
  cooperative cancel.
- `tools.herdr.spawn/wait/inspect` and `tools.llm.*` need the
  host binding slice; they throw a clear error today instead
  of faking results. Design + M0 spike: `docs/herdr-cm.md`.

Scripts see only `tools`, `store`, `load`. That is API
restriction, not a security sandbox: scripts run in the
trusted mod realm, bounded per synchronous segment by the
host interrupt. Run scripts from sources you trust.

## Config

Own config, shared by both clients:
`~/.config/herdr-cm/config.toml`. Secrets never go in the
file, only env references (`api_key_env = "OPENAI_API_KEY"`).
Missing config is reported in the panel and defaults apply.
