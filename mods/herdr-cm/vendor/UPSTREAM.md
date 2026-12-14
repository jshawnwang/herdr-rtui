# Vendored upstream: pi-codemode + pi-ai (planned)

Status: M0 spike done, vendor tree not yet imported.
See `docs/herdr-cm.md` for measured numbers and verdict.

- Upstream: earendil-works/pi, tag v1.10.0 (MIT).
- pi-codemode kept subset: execution + prelude-source + names
  + source + declarations (6 files, ~1,683 LOC, 0 Node imports).
  One patch: VM launcher -> host-QuickJS eval with restricted
  tools. One small patch: prelude freeze toggle for same-realm.
- pi-ai kept subset: api/openai-completions +
  api/anthropic-messages + classifier-shared (~41 files,
  ~7,138 LOC). Patches: SDK call sites -> host-fetch transport
  (keys stay host-side), telemetry/env stubs, partial-json ESM.
- Patch discipline: numbered patches in `patches/`, each with
  why + upstream issue/PR link or local-only reason; sync =
  update pin, re-apply, run conformance tests + mod snapshot.
