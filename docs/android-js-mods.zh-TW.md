# Android JS mods：QuickJS + `herdr.android` host bindings（設計）

狀態：設計，2026-12-15。Refs #296、#334、#339、#340。English:
[android-js-mods.md](android-js-mods.md)。

問題：需要 Android 專屬 JS 讓 mod 適合 Android 嗎？
答案分兩部分：先讓*同一批* JS mods 能在 APK 裡跑（QuickJS
build），再加一個窄的、capability-gated 的 Android host API
處理手機專屬功能。不做第二個 Kotlin hc client；Android layer
保持 thin frame。

## 1. APK 裡的 JS mods（QuickJS build）

目前 APK 的 herdr-rtui 是 `--no-default-features`：只有
JSON-tree mods，JS mods（clocks、gameboy、herdr-cm）在 app
裡跑不起來，app/docs 也誠實標示。

`ratatui-shell` 已有 `bindgen` feature，文件註明給沒有
pre-generated QuickJS bindings 的 target 用，例如
`aarch64-linux-android`。所以 Android workflow 改建 default
features（QuickJS interpreter，與 herdr-app 同一個 pinned
quickjs-jit/herdr-shell seam）加 `bindgen`，NDK clang 當
compiler/linker，libclang 給 bindgen。

需要的證據：CI android green、APK + `libherdr-rtui.so` 相對
JSON-only build 的 size delta、然後 device pass（JS mod 在
手機上 render / input）——在此之前 UNVERIFIED。如果 build
卡住，app/docs label 寫明確切 blocker，不默默降級。Termux
prebuilt 維持誠實的 JSON-only label，直到它自己的 build 改。

## 2. `herdr.android` host bindings（capability-gated）

Mod 用 feature-detect；desktop 與 herdr-app 回誠實的
unsupported error（或文件註明的 no-op）：

```js
if (herdr.android) {
  await herdr.android.notify({ title: "Done", body: "build finished" });
}
```

建議 surface，依 slice 順序：

1. `notify({title, body, id?})` — Android 通知，點按開 app
   （之後：點按 action 回到 mod）；`vibrate(ms)`；
   `clipboard.read()` / `clipboard.write(text)`。
2. `share({text, url?})` — 系統 share sheet；
   `status()` — 電量 / 網路 / 充電 snapshot；
   lifecycle events `onForeground` / `onBackground`；
   mod 可見時 `keepAwake(bool)`。
3. `openUrl(url)` — 只允許 allowlist scheme（https）；
   `ui.ask({title, choices})` — bottom-sheet 選擇，codemode
   `tools.ui.*` 方向，答案 resume script。

命名沿用現有 host shape（`herdr.*` bindings，codemode script
的 `tools.herdr.*` 對應 `tools.android.*` 同一 surface）。
herdr-app mod API parity 優先：upstream 已有的（notify、
clipboard）盡量保留 upstream 名稱與語意。

## 3. 安全

- 每個 mod 在 `mod.json` 宣告 permission，例如
  `"permissions": ["android.notify", "android.clipboard"]`；
  未宣告的 capability 直接拒絕，不 prompt。
- 已宣告 capability 首次使用時 prompt 使用者（grant / deny，
  per mod 記住，可在 app 撤銷）。
- 窄 Kotlin bridge：只有 typed messages，沒有任意 intents、
  沒有 JS-bridge eval、沒有 allowlist 外的 file/URL 存取。
  rtui host binding 擁有 API；Kotlin 只執行 platform call。
- 每個 granted call 本地 audit log（mod、capability、時間），
  比照 herdr-cm tool calls。

## 4. Slices

1. QuickJS Android build in CI + size report + label update。
2. 設計文件（本檔）+ `herdr.android` notify/vibrate/clipboard
   behind permissions。
3. Share/status/lifecycle/keep-awake。
4. `ui.ask` bottom sheet with codemode。

UNVERIFIED：所有 device 行為直到手機 pass；QuickJS
size/API-level 成本直到 CI 報告。
