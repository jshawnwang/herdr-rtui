# Vendored upstream: pi-codemode + pi-ai + pi-durable closure (all imported)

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

## pi-durable + chord + pi-schema + pi-telemetry — imported 2027-01-02 (refs #846 slice 2)

- Upstream: earendil-works/pi, all **1.10.0** — the same
  pin as pi-codemode/pi-ai above; the family is lockstep
  (pi-durable 1.10.0 depends on chord/pi-ai/pi-schema/
  pi-codemode/pi-telemetry exactly 1.10.0), so no family
  upgrade is mixed into this slice. Latest seen upstream
  at import: 1.12.0. MIT (Copyright (c) 2026 Earendil
  Inc.; each subset carries `LICENSE`, same file as
  pi-codemode's; pi-schema also carries
  `THIRD_PARTY_NOTICES/typebox-LICENSE` for its vendored
  TypeBox format validators).
- Source of the copies: npm tarballs, registry sha1
  verified — `@earendil-works/pi-durable@1.10.0`
  (`144b6c306b4f193a33c67bff754541512002b698`, tarball
  sha256 `7a664ebed4c6fcfc12ac7f5890afdd3ce076e98865dd8135d8c52bd2a6726ec6`),
  `@earendil-works/chord@1.10.0`
  (`10775e56c887329bb91aec948ebf299a3ab02cf3`, sha256
  `643a57293ddfad304a71fc714408d078c6e30d79a3697640938148c36fc72859`),
  `@earendil-works/pi-schema@1.10.0`
  (`8a64a1c2c8a85d2dc72cc95c37b835b37b55d306`, sha256
  `ded7720a2c28e6b51efe9b7533f5edfbdfedb643459b922c3d14fac8c554f9d8`),
  `@earendil-works/pi-telemetry@1.10.0`
  (`6bbd510bed4fe763e6a20760f38a75501b23171d`, sha256
  `f99251ba6fec486209105467907dae43087ee2c7cb368bba4fb911149e0e8aed`).
  Dist JS vendored, not TS src, same reason as above.
- Kept subset: import closure of pi-durable root +
  `storage/jsonl` + `env` — 107 new files / 25,408 LOC /
  1,167,040 B pristine: pi-durable 49 files / 739,205 B,
  chord 9 / 182,004 B (context, delta, json, output,
  watch), pi-schema 41 / 198,372 B (root + formats),
  pi-telemetry 4 / 16,893 B, plus 4 pi-ai utils the
  closure needs that were not yet vendored
  (`dist/utils/{overflow,retry,uuid,validation}.js`,
  30,566 B, same pi-ai tarball as above). Already-vendored
  leaves reused as-is: pi-ai `session-resources`,
  `utils/{estimate,identity,streaming-json,transcript}`
  (+ their `version`/`text`/`json-parse`/`partial-json`
  deps) and pi-codemode `names`. The daemon embeds the
  117-file closure (`crates/ratatui-shell/src/durable.rs`).
- Dropped: pi-durable `tools` (coding tools), `images`,
  `codemode`, `tool-search`, `testing`, sqlite/indexeddb
  storage, Node env/storage entries (the portable JSONL
  core runs over a host `FileSystem` facade instead);
  chord app/tui/web/http/react/remote/sqlite surfaces;
  pi-telemetry render/testing. `.d.ts`/sourcemaps not
  kept (inert `sourceMappingURL` comments remain).
  pi-durable's other deps (`diff`, photon, pi-images)
  are outside this closure and not vendored.
- Patches: `0008-durable-relative-imports.md` — the only
  diff: bare sibling specifiers rewritten to relative
  vendored paths (55 unique file/specifier pairs). After
  it the subset has 0 bare imports and 0 Node specifiers;
  no direct fs/net/timers in JS (host bindings for
  storage/timer/clock/random only).
- Wiring (honest): `crates/ratatui-shell/src/durable.rs`
  runs the subset in a fresh daemon QuickJS context for
  the explicit `--durable-proof` surface only, with a
  labelled fake provider and fake proof tools. It is not
  wired into the daemon agent loop, panel/ask, or real
  tools yet (later #846 slices); demo/snapshot/check
  never run it. Live provider, desktop-available,
  Windows/macOS/Android, guest faces, GUI: UNVERIFIED.
- Sync: bump every pi pin together (lockstep), re-copy
  the closure paths from the new tarballs, re-apply 0008,
  regenerate the module table
  (`crates/ratatui-shell/src/durable_modules.rs`), run
  conformance + durable tests + the kill/resume proof.

<details>
<summary>Pristine sha256 per file (pre-0008; rewritten files differ only in specifiers)</summary>

- `chord/dist/context/index.js` 4144 B sha256 `f77f6128f8be9e44746aa63cff74bfdaefbf5db6aef2fcb319002c0b8d8a9d89`
- `chord/dist/delta/apply-immutable-trusted.js` 4897 B sha256 `aa38b498448442e5894b452ef2b1f0c6534cf85dfe7484fe2362efa032e15a71`
- `chord/dist/delta/diff.js` 19187 B sha256 `acd945425d83fd133f364ab6283edf205009600025caa7fa6593030f98159726`
- `chord/dist/delta/index.js` 28910 B sha256 `bd4922b80863584ce0fb918ab2288e6430aed49192dd84582b8cb8c1d8ba2305`
- `chord/dist/delta/pending.js` 5604 B sha256 `ce752567f4e878fba4200cf1541330dcd16c099ee5de1b20339fb683c1ba4343`
- `chord/dist/delta/tracker.js` 84126 B sha256 `d7bd49369ca4afaadae9ecb7eadb62f656fd941b8811fc5029ca4dc7e00a5065`
- `chord/dist/json.js` 5161 B sha256 `671e8953a01808904e0dcaa76c964802585fe854df154b63e6c86efa80fc33e6`
- `chord/dist/output.js` 15254 B sha256 `29042b527f7c5b8eb703aff6a03b14a5b019848449a83bf8483c6ecd1d4ffe0c`
- `chord/dist/watch.js` 14721 B sha256 `0ba45354b9a059c81b91ec307aec1be961c1d63e981ef064e078fb0e01e21093`
- `pi-ai/dist/utils/overflow.js` 11440 B sha256 `5c83a55c8ab1c9a8234f8be07a5d2c686df6f4245115937b4352a088e5eac789`
- `pi-ai/dist/utils/retry.js` 14125 B sha256 `63aa19ba9d4ccfea40b329747a5be0ec384b28a678579c393c4f1120dc5caa05`
- `pi-ai/dist/utils/uuid.js` 2045 B sha256 `4e444c68e031550dfd534bf2cf2f123ba5a1053dd0953005ee720ef4e0487bf5`
- `pi-ai/dist/utils/validation.js` 2956 B sha256 `5d26e3a8b3621d895f96f94b917b69c3ffc0f5b882cd1a899ed490ebca284e3f`
- `pi-durable/dist/documents.js` 4673 B sha256 `fefed5ca89437255fe48308e2099207faeb0cbad683552de1cadde874c6c565d`
- `pi-durable/dist/entries.js` 1620 B sha256 `a7cde8863338492a298b6a7aa4df0c51cfcef372a27fd9504fa4b839e869a415`
- `pi-durable/dist/env/decode.js` 1495 B sha256 `7a64062da07da645497bc73edddfcb001d09effd90107f2c83b3247adf5b617e`
- `pi-durable/dist/env/index.js` 1393 B sha256 `853e43c6c08112d41af65a2802114d694e5843de908e9d63f561af17b12276f4`
- `pi-durable/dist/env/line-scan.js` 5583 B sha256 `0ed1fdc7a51894105ca124f72069e773403391e91cad9b3f3c7a7268abf5ce90`
- `pi-durable/dist/errors.js` 2918 B sha256 `3ec25a1dbf4eda3d7cd773de2fe3f131934a77a8a4a1e70caf33c2ceac781270`
- `pi-durable/dist/harness/agent.js` 15102 B sha256 `273c1f3dc6f8e4dca7c37633c5ab6453d6767f400a11d88c7b287e43bdd5a337`
- `pi-durable/dist/harness/compaction.js` 22099 B sha256 `5be53169f4a71ba9fce9aa9db171a48303839f875aca445b93780b14c7ff4375`
- `pi-durable/dist/harness/context.js` 15129 B sha256 `cf610240426976d92453f1c7aced3351a1a0b4469a4897acb1cdeb5f43890169`
- `pi-durable/dist/harness/define.js` 1378 B sha256 `1c83fe2c07862cae4bf710a1cc34c062214bf7d1f1be07708f20e4a5a5b2bdd2`
- `pi-durable/dist/harness/generation.js` 60724 B sha256 `3272bc1e20db12df9f68af2e268b1e08d10a80cf790c1347ba30e323d51454cc`
- `pi-durable/dist/harness/harness.js` 19909 B sha256 `d609227fdad775947555702fa75acccdee5300978f0ecc172b9e08eb26c548b5`
- `pi-durable/dist/harness/inbox.js` 6434 B sha256 `805cf9dbb0d19371bc6d7747e11f69b662de1f20aba1e20b1bd7cb8450a91436`
- `pi-durable/dist/harness/json.js` 2472 B sha256 `5b94a21d79232d2a467bf7ed1bbc67d40c497aa420619c422032cde3ee8ff86c`
- `pi-durable/dist/harness/live.js` 13269 B sha256 `5bae72c4072bbd9d757b1b3ccfcef6edf3ab60e9cd88c67bd462f44a53ffc9f8`
- `pi-durable/dist/harness/namespaces.js` 1194 B sha256 `ca37f3a60e319675853d28dcf3453b62af06512c172efa9e3ec0d9f52858ac11`
- `pi-durable/dist/harness/parks.js` 2453 B sha256 `afb577d1aa3591c6d08d4ca16b366d7929b23ac0076feb6c14d4eebfec4d654c`
- `pi-durable/dist/harness/partial-changes.js` 7748 B sha256 `8ee3572dfa79880d818900924816281f6567d84da8a1011790aad8b20554c239`
- `pi-durable/dist/harness/prompt.js` 4729 B sha256 `37880486a9cd17e5652537b60e2c9c7d3b901ee0cc795cfa564de4bc890c41bd`
- `pi-durable/dist/harness/provider.js` 1477 B sha256 `fafc49bed7124570bb9aaad979f46752b288348d80298ce866fb872fc2de175c`
- `pi-durable/dist/harness/registry-reader.js` 1192 B sha256 `bbae383ede170985853b303c4010cfe741f67dd66604bcfd931c17e47cc7bbc8`
- `pi-durable/dist/harness/registry.js` 4361 B sha256 `990a1f1b353dd89c4b255f22304cac2ba390721c7535da7b62973386b288cef9`
- `pi-durable/dist/harness/scheduler.js` 150132 B sha256 `bb028e6d009b71d75db9de729a96dd05e4e01b896c6d3e6719a30983d106428f`
- `pi-durable/dist/harness/submissions.js` 13746 B sha256 `c56f0bce029838690855670d64e67d1a8f4d68214157576341b865cc37076320`
- `pi-durable/dist/harness/task-graph.js` 10794 B sha256 `35531aedcc7c4abbd88124d473ed0219dd3ccd5d118babbf24cc6de380074bae`
- `pi-durable/dist/harness/telemetry.js` 7004 B sha256 `a61f2bb34976feafa261ca5e6c0c8c8b4203c1aca9f9e216c9df9782fa46339f`
- `pi-durable/dist/harness/tool.js` 64835 B sha256 `c7fcb49ebee2f5a6517767fa15bd1a6b174f5dad46d98ec423011862f5db7c5e`
- `pi-durable/dist/harness/transcript.js` 11965 B sha256 `81add93417390e5019012e4397d157570faccbc8ac63915f10a9c6cbf6b6070d`
- `pi-durable/dist/harness/usage.js` 2598 B sha256 `54953de44dc60b746b67fc860c942c3312e9e7b7ead1d8a5fe9f31fea0cc2a00`
- `pi-durable/dist/harness/util.js` 3014 B sha256 `73e3b33448d83fb517ffdf70b4424f5d9dd98ae588c34ede6f6abed5a1665ab7`
- `pi-durable/dist/harness/view.js` 13065 B sha256 `180c5b62ac6b856508fe4f7730e631cc5d228d93e2045b6f32acd8ec0882a457`
- `pi-durable/dist/ids.js` 1427 B sha256 `d6403ffbe26f567c0db4ec7ce9cbbd0c65955fbfc4965eb9476ed5779be657d0`
- `pi-durable/dist/index.js` 1596 B sha256 `cf40bae41b5eba7057a8e5478a0fa18a8ecc02dc2046a9ce118659aa009face1`
- `pi-durable/dist/session/cached-storage.js` 11239 B sha256 `7bfed215e03caf6544dd38e1ce00ef8e96f6ba170f6ea2bc88f7c017119b607c`
- `pi-durable/dist/session/conversation-tails.js` 4820 B sha256 `fcc8fc9feafb706b1b1c0bf3f54d939c7863d776d8b143b1d8594c0a0762e259`
- `pi-durable/dist/session/forks.js` 2333 B sha256 `86604129266616ce4f0548310768b340878009b85658a6b1e9920ddf6a7d6277`
- `pi-durable/dist/session/keys.js` 6847 B sha256 `67f7fbdbc8151ede48f2318753665ff9a22a12c67498245bcc44e055172f1752`
- `pi-durable/dist/session/session.js` 79971 B sha256 `9ff541cb0b8d79b835895daf5efe707e1ca927b716ca6de82792b1134fb01f01`
- `pi-durable/dist/session/transaction.js` 49310 B sha256 `3c80abad600bf7a3a9c2a051905897a3404ee4d145748a90355a77433a27d190`
- `pi-durable/dist/session/writer.js` 13206 B sha256 `59bcd3658b0012d226f234b80b4dfe970b53dcebe96aece7ccbf25c4c8925dc9`
- `pi-durable/dist/signals.js` 10634 B sha256 `0079224c8f6191262cd38c5d980200c4be974f3693bf453de620d4293a73a25f`
- `pi-durable/dist/storage/jsonl/index.js` 155 B sha256 `969b84b826949e44f0d488a9744a05fbb50b03a69366fa88959e321665a2b737`
- `pi-durable/dist/storage/jsonl/storage.js` 40058 B sha256 `8ce9bf86571407a9d13d3b8d5f5613e200b333ccfcc780cc010799dbed882482`
- `pi-durable/dist/storage/memory.js` 34198 B sha256 `fa8a2e85f8f3ffcdf133bae4523589970095bcfda54850abee42f3bc93b2d410`
- `pi-durable/dist/storage/scan.js` 1424 B sha256 `2550663ae0622102520bdd4ebe6b33ba3d9ba28d425f2ad9a99c04a39c4f62a5`
- `pi-durable/dist/tasks.js` 296 B sha256 `af7f4ba01cd961499f81a5f191a1232299c6ca663e9632301441d8c0f471a389`
- `pi-durable/dist/timers.js` 2725 B sha256 `623641a4fadde950d6253ee30a4e2778b85ed92439b328dfc44fc30ae0e946b7`
- `pi-durable/dist/truncate.js` 4330 B sha256 `86e342addd9e20c081058833972b70784e29fa0f531f187d03b49e42ec1a19c1`
- `pi-durable/dist/types.js` 131 B sha256 `97f31b47280808b727891f6b472b63a35f54830f617f3a86d433fd455bea5be5`
- `pi-schema/dist/annotations.js` 6364 B sha256 `53d3de194da91b1a4f5bfda3276104e5268738889f921dda2449b794726a6f94`
- `pi-schema/dist/builders.js` 5122 B sha256 `14ed03d0b8f3e52a1fcb54a9c9dc95483d9057bc3b3c72aedb7dc184a91c62ed`
- `pi-schema/dist/checks.js` 21145 B sha256 `e25767dfce1f531fea69a5de79a38fd8aaff06be375bbb7adc2e977f8b10182f`
- `pi-schema/dist/coerce.js` 27374 B sha256 `673703fda704bfc220fcfb1956c6231e4a7340aef07e39f330dfc32465317ef8`
- `pi-schema/dist/compiler.js` 26026 B sha256 `4c7639741b08745953171a9926d218ae0e335b6f37cc78663bef3d9e535c7250`
- `pi-schema/dist/explain.js` 18265 B sha256 `0f890b69886da371e9f8b02cc5a1725c2e2bf6c916663eb0d0afce6c385e125c`
- `pi-schema/dist/formats/index.js` 2160 B sha256 `19a3252baa0590645a990574183060dabf6f12af505b242ff4db2567df744ed5`
- `pi-schema/dist/formats/typebox/date.js` 1966 B sha256 `a7c8e587dbd3a0556e0a23e188fbb88515dac0b5c78ba882e67143bb90d19274`
- `pi-schema/dist/formats/typebox/date_time.js` 1689 B sha256 `c2255ce0327a7c3a8d7b6cb782456c110fe0eaaef07211199b056fac8a78a9a8`
- `pi-schema/dist/formats/typebox/duration.js` 1628 B sha256 `cfa618b74281d58fb42835850b875470f5282941c127c8a4069f61a2c290bf9b`
- `pi-schema/dist/formats/typebox/email.js` 1787 B sha256 `73593125608b24a098e99692282a0281e22061ae8345a8eadeea3384b73a2f05`
- `pi-schema/dist/formats/typebox/hostname.js` 1622 B sha256 `be2c41a4097dfae51d196800eb06cbb58b643f24697bcb866fe3381ad7c25bb0`
- `pi-schema/dist/formats/typebox/idn_email.js` 1737 B sha256 `d37ec954d7fbeac7ecbe79ab182491af10a4bcc84507d23e1fb341094bd4ff90`
- `pi-schema/dist/formats/typebox/idn_hostname.js` 1710 B sha256 `044deb17cbe3e477c68cca276846a4bab83699ef7d3fdd41bc2b66f25a20b553`
- `pi-schema/dist/formats/typebox/idna/format/bidi.js` 5798 B sha256 `2d8807e9c028eb9ec97b0134262f0f5b85798fbba72e6e9afbc7446f5fd09c6b`
- `pi-schema/dist/formats/typebox/idna/format/puny.js` 7094 B sha256 `5e03c3c0ce8a03d4f16a53b5ee145275c564876b2965c9f81fba9997a5e46a1e`
- `pi-schema/dist/formats/typebox/idna/hostname.js` 1851 B sha256 `42c3c391e1c402cdf7579ef1a643627f1d0d803e49dcf13175e45e80e0e7ec73`
- `pi-schema/dist/formats/typebox/idna/idn-hostname.js` 3492 B sha256 `b5858a4919b2d392033567654faa44e6c83dc0508bf5e64793209bf3ebf6909b`
- `pi-schema/dist/formats/typebox/idna/index.js` 1351 B sha256 `b1503198caa9222967571e071e336dcd5f22a9160729c69e36005512c00bcd05`
- `pi-schema/dist/formats/typebox/idna/label/ascii.js` 1731 B sha256 `3aac25d3d4f38c187641c4878858d1694700414f8d6028469dca1cc656e7c183`
- `pi-schema/dist/formats/typebox/idna/label/puny.js` 2518 B sha256 `011e01443ff5c159fc316480f0d94decd5b70b2adf42f12cb1b81ebb5197b97f`
- `pi-schema/dist/formats/typebox/idna/label/unicode.js` 6300 B sha256 `28ab55a282b135963e84d67fe915d2e08d32d3c1d5139791268cfa99e1aa9620`
- `pi-schema/dist/formats/typebox/idna/pattern/pattern.js` 5359 B sha256 `80c913857d485b70ccc495b845ec8b6014b19f4f2a6e9f3d55f2f63dd47bf732`
- `pi-schema/dist/formats/typebox/ipv4.js` 1565 B sha256 `4b5aa9226e02656b2f56cd353e60a6686a0310fbf3d4f898071530d893066b51`
- `pi-schema/dist/formats/typebox/ipv6.js` 2023 B sha256 `9b80dfe6eab3cbbdee5f843faa723b7e073c311fbfd69dd68aa80fa8de4e3354`
- `pi-schema/dist/formats/typebox/iri.js` 2844 B sha256 `dd41e4a7083d548631bf421cb4672913d13533185cb66e576e416e8f6d3da998`
- `pi-schema/dist/formats/typebox/iri_reference.js` 1937 B sha256 `aa45fff7fb04b6dd68d7563729f6bb5fdcf23bb41d2c600c8ee34cbe11732de6`
- `pi-schema/dist/formats/typebox/json_pointer.js` 1593 B sha256 `a8424c603ec9d0aa92fcc07ace4b8a41fec1de62f8441d8d9e76adcff84f102f`
- `pi-schema/dist/formats/typebox/json_pointer_uri_fragment.js` 1687 B sha256 `5a10a5308c45a20e815d2b4449615d0dc4b3a01bff753f84bdd19eecbff47364`
- `pi-schema/dist/formats/typebox/regex.js` 1563 B sha256 `035055fc88101b2d9e247d1676bd60ad2736bc012ef8a7949999561d838457c9`
- `pi-schema/dist/formats/typebox/relative_json_pointer.js` 1658 B sha256 `cc65348dd0cb1161e499fdc6dec4111124f446e46b871634eac11ef0db12846a`
- `pi-schema/dist/formats/typebox/time.js` 2440 B sha256 `59875c44867da7582f1dc7856724c7239262d1e362af3438dfd7f58130086c44`
- `pi-schema/dist/formats/typebox/uri.js` 3266 B sha256 `a2a7d63cac118af67cf6ffeb8fb5c6727966b161a9ebba60005e7ea7065295af`
- `pi-schema/dist/formats/typebox/uri_reference.js` 4943 B sha256 `791c0308df5dbc955af7e3857d1a33894174be5ae2e02c1372c4f9b151ff493a`
- `pi-schema/dist/formats/typebox/uri_template.js` 1802 B sha256 `edb8dcb581c516a95bd6c033a2afdd3aa8c9ac9be8c1ab3790cf69f7ff2f17fa`
- `pi-schema/dist/formats/typebox/url.js` 1549 B sha256 `768083281465268e61e143dba931df620df2a53a4089a98b1d13ff4846cef37d`
- `pi-schema/dist/formats/typebox/uuid.js` 1575 B sha256 `2de8f63e7c27d09e36ce7aa09afb005952c78d2748aabe0b0bd43f6a14106a1c`
- `pi-schema/dist/index.js` 522 B sha256 `2dff58fcad6a5ccf851fabf3367f5c931e9da6a6ee655a04b750d5a2c9278f9e`
- `pi-schema/dist/resolver.js` 8458 B sha256 `4cf71951438c1452c0271ae8e6cb4dfe733806f589d6d0f85f62ccaa75d54584`
- `pi-schema/dist/shared.js` 1216 B sha256 `2ed478ff568a6a8cc03639590527cd3b44c49d8de63bbf03900042425b4b8961`
- `pi-schema/dist/validator.js` 3642 B sha256 `51a9cb1f62d65257e7cb552212aa813c8f07dce8d5812410ca69f4692ec196bb`
- `pi-telemetry/dist/index.js` 943 B sha256 `36c7065227f131fbfb47edf0b87085d47f661c0c0d52195d1b412161114a34bd`
- `pi-telemetry/dist/memory.js` 14098 B sha256 `48b26f2d984de512dc1b0c8d4e9527089a9c4ea361b6859a06396469299e9ae6`
- `pi-telemetry/dist/metrics.js` 654 B sha256 `8774c8b24fe6beb263bfc3f1cb13cf2365101a29c30d2a7fbfb2d9ff7aca5e88`
- `pi-telemetry/dist/noop.js` 1198 B sha256 `9a7880859aacfcbfba3c765bf3b478c8cb0299c7fedb88dc649c64f103a0256a`

</details>

Trim evaluation (refs #846, -R check): stubbing
pi-telemetry like patch 0005 would save 16,893 B (1.4% of
the closure) but diverge from upstream telemetry wiring
in the harness; dropping pi-schema format validators
would risk runtime format-check divergence for ~100 KB.
Shawn picked runtime performance over package size
(2027-01-02), so the full closure is kept and the cost
is measured instead: `--durable-proof` outcome `perf`
reports module load ms, storage/harness open ms, and RSS
before/after; the closure is parsed lazily only on
explicit proof/agent start, never on TUI-only paths.
