# Android JS mods: QuickJS + `herdr.android` host bindings (design)

Status: design, 2026-12-15. Refs #296, #334, #339, #340. 繁體中文:
[android-js-mods.zh-TW.md](android-js-mods.zh-TW.md).

Question: do we need Android-specific JS so mods fit Android?
Answer in two parts: first make the *same* JS mods run in the APK
(QuickJS build), then add a narrow, capability-gated Android host
API for the phone-only things. No second Kotlin hc client; the
Android layer stays a thin frame.

## 1. JS mods in the APK (QuickJS build)

Today the APK's herdr-rtui is `--no-default-features`: JSON-tree
mods only, so JS mods (clocks, gameboy, herdr-cm) do not run
in-app, and the app/docs say so honestly.

`ratatui-shell` already carries a `bindgen` feature documented for
targets without pre-generated QuickJS bindings, e.g.
`aarch64-linux-android`. The Android workflow therefore builds
default features (QuickJS interpreter, same pinned
quickjs-jit/herdr-shell seam as herdr-app) plus `bindgen`, with
NDK clang as compiler/linker and libclang for bindgen.

Evidence needed: CI android green, APK + `libherdr-rtui.so` size
delta vs the JSON-only build, then a device pass (JS mod render /
input on the phone) — UNVERIFIED until then. If the build blocks,
the exact blocker goes in the app/docs label instead of a silent
downgrade. Termux prebuilt keeps its honest JSON-only label until
its own build changes.

## 2. `herdr.android` host bindings (capability-gated)

Mods feature-detect; desktop and herdr-app return an honest
unsupported error (or no-op where that is the documented shape):

```js
if (herdr.android) {
  await herdr.android.notify({ title: "Done", body: "build finished" });
}
```

Proposed surface, in slice order:

1. `notify({title, body, id?})` — Android notification, tap opens
   the app (later: tap action back into the mod); `vibrate(ms)`;
   `clipboard.read()` / `clipboard.write(text)`.
2. `share({text, url?})` — system share sheet;
   `status()` — battery / network / charging snapshot;
   lifecycle events `onForeground` / `onBackground`;
   `keepAwake(bool)` while a mod is visible.
3. `openUrl(url)` — allowlisted schemes only (https);
   `ui.ask({title, choices})` — bottom-sheet choice, the
   codemode `tools.ui.*` direction, answer resumes the script.

Naming follows the existing host shape (`herdr.*` bindings,
`tools.herdr.*` in codemode scripts get `tools.android.*` as the
same surface). herdr-app mod API parity comes first: anything
upstream already exposes (notify, clipboard) keeps upstream names
and semantics where they exist.

## 3. Security

- Per-mod permission declaration in `mod.json`, e.g.
  `"permissions": ["android.notify", "android.clipboard"]`;
  undeclared capability = rejected, not prompted.
- First use of a declared capability prompts the user
  (grant / deny, remembered per mod, revocable in the app).
- Narrow Kotlin bridge: typed messages only, no arbitrary
  intents, no JS-bridge eval, no file/URL access beyond the
  allowlist. The rtui host binding owns the API; Kotlin only
  executes the platform call.
- Every granted call is audit-logged locally (mod, capability,
  time) like herdr-cm tool calls.

## 4. Slices

1. QuickJS Android build in CI + size report + label update.
2. Design doc (this file) + `herdr.android` notify/vibrate/
   clipboard behind permissions.
3. Share/status/lifecycle/keep-awake.
4. `ui.ask` bottom sheet with codemode.

UNVERIFIED: all device behaviour until a phone pass; QuickJS
size/API-level cost until CI reports it.
