# Vendored upstream: pi-codemode (imported) + pi-ai (planned)

## pi-codemode — imported 2026-12-14

- Upstream: earendil-works/pi, `@earendil-works/pi-codemode`
  **1.10.0**, tag `v1.10.0`, commit
  `23b38e60d3506a7fefc2b31db65e680f4d7a8350`, MIT
  (Copyright (c) 2026 Earendil Inc.; `pi-codemode/LICENSE`
  carried with the subset — the npm tarball ships no
  LICENSE, so it comes from the git tag).
- Source of the copies: npm tarball
  `@earendil-works/pi-codemode@1.10.0` (registry sha1
  `4ca6d237c0bf98034203a7856e1a01b104e024f1`, verified).
  Dist JS is vendored, not TS src: the mod loader loads
  `.js` relative imports and there is no build step in the
  mod package (same package copies to herdr-app).
- Kept subset (6 files, 1,683 LOC, 72,478 B pristine,
  0 Node imports, 0 bare deps):
  `dist/{declarations,names,source}.js` +
  `dist/runtime/{execution,prelude-source,protocol}.js`.
  What they give herdr-cm unmodified: `CodemodeSandboxBase`
  host state machine (tool registry, JSON tool boundary,
  call records, deadline/abort), prelude (`tools.*`
  namespaces, `ALL_TOOLS`, `text/image/exit/console`,
  synchronous `store/load`, output/store caps),
  `// @options:` parsing, JSON-Schema declaration rendering.
- Dropped: index/portable/cloudflare/discovery/ranking/wasm
  + `runtime/{host,inline,remote,vm,worker}` — the
  worker/QuickJS-WASM transport and with it the only
  dependency (`quickjs-wasi`). Discovery/ranking (BM25 tool
  search) can vendor later unpatched if tool count
  justifies it. `dist/types.js` is `export {}`; not kept.
  `.d.ts`/sourcemaps not kept (inert `sourceMappingURL`
  comments remain).
- Patches (`patches/`, numbered, each with why):
  - `0001-same-realm-launcher.md` — new code
    (`lib/launcher.js`), no diff to vendored files:
    `VmLauncher` over host-QuickJS eval + restricted tools.
  - `0002-prelude-lockdown-toggle.patch` — the only diff
    to a vendored file: skip the prelude built-in freeze
    same-realm (it would freeze the mod realm).
- Pristine sha256 (pre-patch; prelude differs by 0002):
  declarations `eb2f9166…`, names `942cf2f2…`,
  source `d663e105…`, execution `6399d177…`,
  prelude-source `ac9fa259…`, protocol `7adbeb01…`,
  LICENSE `4780a6e9…`.
- Conformance: `conformance.mjs` (node-runnable, adapted
  from upstream source/declarations/sandbox test shapes)
  + Rust loader tests over the real core/launcher/vendor
  files. Upstream tests are vitest+TS and are adapted, not
  vendored as-is; worker/isolation/deterministic cases are
  dropped because same-realm cannot claim them.
- Sync: bump pin here, re-copy the six paths from the new
  tarball, re-apply 0002, run conformance + loader tests +
  mod check/snapshot. Patch discipline: minimal, numbered,
  each upstreamable (file PR) or marked local-only with
  reason (0001/0002 are local-only, reasons in the patch
  files).

## pi-ai — planned, pending approval (not vendored)

Status: NOT vendored. Importing the tarball is gated on
approval of its execution-risk check; until then
`tools.llm.*` runs on the typed `herdr.llmComplete` host
contract, shaped so this subset can sit behind it later
without changing the JS tools (see `docs/herdr-cm.md`).

Kept subset measured in the M0 spike (`docs/herdr-cm.md`):
api/openai-completions + api/anthropic-messages +
classifier-shared (~41 files, ~7,138 LOC). Patches: SDK
call sites → host-fetch transport (keys stay host-side),
telemetry/env stubs, partial-json ESM. Not yet imported.
