# Vendored upstream: pi-codemode + pi-ai (both imported)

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

## pi-ai — imported 2026-12-14

- Upstream: earendil-works/pi, `@earendil-works/pi-ai`
  **1.10.0**, tag `v1.10.0`, commit
  `23b38e60d3506a7fefc2b31db65e680f4d7a8350`, MIT
  (Copyright (c) 2026 Earendil Inc.; `pi-ai/LICENSE` carried
  with the subset — the npm tarball ships no LICENSE, so it
  comes from the git tag, same file as pi-codemode's).
- Source of the copies: npm tarball
  `@earendil-works/pi-ai@1.10.0` (tarball sha256
  `f420440083d4019e957ebaa8cad67d81873c666232f088b9bc4dd4ae558d7c11`).
  Dist JS is vendored, not TS src, for the same reason as
  pi-codemode: the mod loader loads `.js` relative imports
  and there is no build step in the mod package.
- Kept subset: import closure of
  `api/openai-completions` + `api/anthropic-messages` +
  `api/classifier-shared` — 41 files / 7,138 LOC /
  324,184 B pristine — plus catalog data
  `dist/providers/data/{anthropic,openai}.json` (42,384 B,
  pinned snapshot; upstream regenerates it, refresh on
  sync). After patches + the two herdr-cm files
  (`dist/api/host-fetch.js`, `dist/utils/partial-json.js`)
  the shipped `pi-ai/` tree is 46 files / 360,630 B.
  The catalog also ships as generated JS
  (`lib/pi-ai-catalog.js`, 43,255 B, chat models only,
  inputLimits dropped) because the mod realm cannot import
  JSON; regenerate it from the JSON snapshot on sync.
  OpenAI catalog entries are the Responses API upstream;
  the adapter re-labels them openai-completions (same
  baseUrl/cost) for the vendored completions transport.
- Dropped: every other provider API/factory, OAuth flows,
  Bedrock/Google/Mistral/Codex APIs, images, `cli.js`,
  `compat.js`, proxy agents, and the SDK dependencies
  (`openai`, `@anthropic-ai/sdk`, `@google/genai`, AWS,
  `partial-json`, `@earendil-works/pi-telemetry`,
  `@earendil-works/pi-schema` was never in the closure).
  `.d.ts`/sourcemaps not kept (inert `sourceMappingURL`
  comments remain).
- Patches (`patches/`, numbering continues the pi-codemode
  stack, each with why; all local-only):
  - `0003-openai-host-fetch-transport.patch` — drop the
    `openai` SDK; host-fetch POST + SSE chunks over the
    vendored SseDecoder; auth injected host-side.
  - `0004-anthropic-host-fetch-transport.patch` — drop
    `@anthropic-ai/sdk`; host-fetch POST, APIError shape,
    federation/OAuth client variants deleted.
  - `0005-telemetry-stub.patch` — no-op
    `observeModelRequest`; drops pi-telemetry.
  - `0006-env-auth-stub.patch` — env/auth resolution finds
    nothing (keys host-side); removes every guarded Node
    specifier; classifier json-request host-fetch auth.
  - `0007-partial-json-esm.patch` — inline ESM partial-JSON
    parser (herdr-cm code) replacing the CommonJS dep.
  After patches the subset has 0 bare imports and 0 Node
  specifiers; the only `process` reads left are
  `utils/identity.js` behind a `typeof process` guard
  (browser fallback UA). Host globals it needs
  (TextDecoder, Headers, structuredClone, AbortController,
  performance) are shimmed by `lib/pi-ai.js`
  `ensurePiAiGlobals` when the realm lacks them.
- Wiring (honest): `lib/pi-ai.js` is lazy-loaded by
  `lib/core.js` on first LLM use. Today it (a) prices host
  `llmComplete` results whose `costUsd` is null via the
  vendored `calculateCost` + catalog/config rates (unknown
  model stays null), and (b) runs the vendored transforms
  over an injected `platform.llmFetch` when a platform
  provides one and the model is named `provider/model`.
  No current host provides `llmFetch` — herdr-rtui's typed
  `llmComplete` does HTTP host-side, non-streaming — so
  (b) is mock-host conformance + QuickJS loader-test
  evidence only, not a live provider path. `tools.llm.*`
  API is unchanged either way.
- Pristine sha256 (pre-patch; patched files differ by
  0003-0007, new herdr-cm files have no pristine hash):
  - `dist/api/anthropic-messages.js` 70365 B sha256 `88582e72b2243d94ee7483530b60c5c85dbe0e15abdbc3267148f02d6d9712bf`
  - `dist/api/classifier-shared.js` 2211 B sha256 `5fa28958e17f8b47f5123e677f3d33d9d189edecad66223b75e3638cad2c23de`
  - `dist/api/constrained-sampling.js` 11507 B sha256 `9a619022c698206e572ba650f9da0a35e762719507adc636d957c0546aaf4429`
  - `dist/api/github-copilot-headers.js` 1133 B sha256 `cd09a447ea282f5df02aab057f372d48ab95d72adb1d9d74510a2b5e1c7d78b3`
  - `dist/api/json-request.js` 5424 B sha256 `607949ea34dca0312bafe5bd7a703f2bac18cc18229a75dc66abc36b72ce7bce`
  - `dist/api/lazy.js` 3417 B sha256 `8b8cdd13fdc49ff6e1785ecbdc8e20e86206892a18079a4349ca2910afb4d4b4`
  - `dist/api/openai-completions-reasoning.js` 6044 B sha256 `9188638416d32f14c56ef89c757e0d2d1aa00e29874c4e8619a4e8265023a4cf`
  - `dist/api/openai-completions.js` 64607 B sha256 `528d9347477e0362545abf35a84a59bb8f5e74d3627011564f77b67f28c12a1c`
  - `dist/api/openai-prompt-cache.js` 392 B sha256 `cdb4c30de4e8918994e18556529077ee5d952db0d6960bb299a76f6d8d139d2a`
  - `dist/api/simple-options.js` 4493 B sha256 `7e80e985f50d968dfd4422ed501d87280236470bff996c8f05f18d220dce1e53`
  - `dist/api/strict-tool-limits.js` 2594 B sha256 `4fa8f0bf3c3bfcf2fca52c49d7c7e72ea2d8f52ba95fa8237f419806a695e6a8`
  - `dist/api/transform-messages.js` 9595 B sha256 `5654d81fdacdf3f3e9ca9eb89c4dfa71b742b852163ecd49ba38307f876db63e`
  - `dist/auth/context.js` 1666 B sha256 `5d0ea91a2fd2acf84e3b9717ce59e75006933c68d8efa91873894a9d963d41a0`
  - `dist/auth/credential-store.js` 2045 B sha256 `7e47b1a35815d04d9798ba7d8b9870409eeb522c36752c97a4c67416caaf2358`
  - `dist/auth/resolve.js` 6696 B sha256 `3fcec09018831324d9c7fb02f4aea707e8a9e4fec5a2bdf1b3d84d716fd3091e`
  - `dist/env-api-keys.js` 8163 B sha256 `08f297d487f11a3de954fc9f94e3475c5c60fb54e6e15a8e5c643bad8980018b`
  - `dist/models-store.js` 587 B sha256 `bbce61b3123d849c711a64051b37166a2180ba379bc6c8e20b360f08787d2b5d`
  - `dist/models.js` 34327 B sha256 `9ae4c0e59640369a510d9c88875808db3bf0502719c490848a5f5f0dd5197ee5`
  - `dist/session-resources.js` 640 B sha256 `9228618eeaebc6b5a1746d28d1859b1e23f0f65e978dc9f6e20eb29d65b17e2a`
  - `dist/telemetry.js` 8504 B sha256 `a641b38b2701ffc267a379e0a3f5ad8cde7e594de8792c260a2c8dffbc47fc2f`
  - `dist/utils/abort.js` 1551 B sha256 `17326034a23e443ca216f0b6ecb73db1dfd36a06698643ef77dc3ba9401f0636`
  - `dist/utils/diagnostics.js` 964 B sha256 `698070e564b12f303927b0c28845a0ec51f2f3dd29434724dcdffddd31b0b469`
  - `dist/utils/error-body.js` 7045 B sha256 `801ecb214fdd46b059454c515f09624c3c968eb669722dcec846b79017bd04f2`
  - `dist/utils/estimate.js` 3752 B sha256 `b5b606011ab0dce2a5db309dd812c9b8ddd0bbcbc9416de699fb9cd087cc84d6`
  - `dist/utils/event-stream.js` 4027 B sha256 `fe0d774b75db25ff0149d4267884bc4fd34db82d53c26843758d0eda2467ce65`
  - `dist/utils/hash.js` 595 B sha256 `7dd6b602e479f30b32d1babeacb1fcb96bd234b13355991caa169013f7885d57`
  - `dist/utils/headers.js` 694 B sha256 `69a355967b3e735a9b22d46f4cf41b901eb2ce29c2c438b20d46de67668533c7`
  - `dist/utils/identity.js` 6754 B sha256 `32b45824054a8a6125a7f3caedd9ff1c594f1a109fd2af4fa1b5729f4578ab62`
  - `dist/utils/json-parse.js` 4327 B sha256 `ffb5960ed8ba38a01ea338e129dbca589088c211c9da623ffb61102a1d27ce56`
  - `dist/utils/model-operations.js` 2053 B sha256 `56264f6289f4822db8bed91a2e47aee387bfa70383b724e58f6aa6b96a0f4358`
  - `dist/utils/models-error.js` 677 B sha256 `7c8f802c2c77671f4b1721a07f3fefd007a2b332b222cd644ba285b3a74d9693`
  - `dist/utils/openrouter-cost.js` 1482 B sha256 `bbfe526825fb9338ee3ca58ee3822171736b0521e4716a9ae018fd04884e05a3`
  - `dist/utils/openrouter-finish-reason.js` 2387 B sha256 `22b107a975b0cf0694a065b3de6da067fa7c939b4104551084026d748c4f9360`
  - `dist/utils/provider-env.js` 1696 B sha256 `e1f64c60f0fde39a3a649e541d8248a85fdeefe414ff8b4dddf5f1be962d47e6`
  - `dist/utils/provider-retry.js` 4434 B sha256 `98477eb5e02c33d7d46c35ed2b781a76a8f77093c4805eae59ee947cb0c388ca`
  - `dist/utils/sanitize-unicode.js` 1204 B sha256 `77cb844b43f502cc24b25ef284ec5a6f6ac375ac994bcf688275848e1475bc80`
  - `dist/utils/sse.js` 3012 B sha256 `fc4d385578633bf02b65f9ba25008a38e42512207b0b90eafad2e99b5ee19eb3`
  - `dist/utils/streaming-json.js` 21209 B sha256 `3691cb5d87570a0f3491cb58df90ad6d6e345066d70d4bda89c986b5ec646baf`
  - `dist/utils/text.js` 1943 B sha256 `f27664e8761b986b64adc7c5aedf98449f68aa6b6b94e9fae43aa05b0a73aa52`
  - `dist/utils/transcript.js` 9787 B sha256 `f01f0d0350ad47b6b91ce5ff788a3321deb40f3a7ac657cce360a91e1590f74d`
  - `dist/utils/version.js` 181 B sha256 `3c99d12692dfe33e46f7eddf1e7fdb0f36da3a22879ae75d90be38cdf9b4c61c`
  - `dist/providers/data/anthropic.json` 11589 B sha256 `92dc9019e1043d3581e7eb1ac008ce6cb68191d92e4611017a89256cd4cb7b1a`
  - `dist/providers/data/openai.json` 30795 B sha256 `9619636a6169548a555e402058fedfcdfa8b39e618c20fa4fda4ddc0d639f167`
  - `LICENSE` 1069 B sha256 `4780a6e9d4b2213784027092b8f305d49059728495fab1ddb93f3c6fb8b283c7`
- Conformance: `conformance.mjs` pi-ai section (vendor-tree
  import grep, calculateCost tiers, transformMessages,
  classifier usage/post, partial JSON, stubs, catalog/cost
  enrichment, mock host-fetch OpenAI + Anthropic SSE,
  schema repair, provider error shape, core llmFetch +
  enrichment wiring) + a Rust loader test running the same
  paths in the real QuickJS realm. Upstream tests are
  vitest+TS and are adapted, not vendored as-is. Live
  provider calls are UNVERIFIED (mock only, no key).
- Sync: bump pin here, re-copy the 41 dist paths + 2
  catalog JSON files from the new tarball, re-apply
  0003-0007, regenerate `lib/pi-ai-catalog.js`, run
  conformance + loader tests + mod check/snapshot.
