# herdr-rtui — VS Code extension（唯讀側邊欄）

[English](README.md)

herdr-rtui 的 VS Code 家族 frontend。它透過 owner-only Unix socket
（JSON-lines protocol v1，refs #617）跟 `herdr-rtui --headless`
溝通——不直接連 herdr-core——並在 activity bar 顯示你的 spaces
和 panes（refs #620）。

純 JavaScript、零 runtime 相依、沒有 build 步驟。

## 它做什麼

- **Spaces 樹**：spaces 為根（machine、pane 數量、blocked
  數量），panes 在其下（label + address、status、已知時的 agent
  kind 與 reach、hover 顯示 cwd）。Status 圖示：blocked =
  warning、working = sync、idle/done = pass、其他 = 一般圓圈。
- **即時更新**：`snapshot.invalidated` 事件會重新抓 snapshot
  （debounced）；pane 進入 `blocked` 時跳出警告通知。headless
  server 消失時以 backoff 重連。
- **Status bar**：連線狀態、pane 數量、blocked 數量。點擊重新整理。
- **Open TUI in Terminal**：在整合終端機開啟完整的 herdr-rtui
  TUI——真正要互動時的逃生口。

## 它還不做什麼

唯讀就是唯讀。protocol 目前沒有任何 command，所以點擊 pane
只會顯示已知資訊：不能 focus、不能 send/ask、沒有 HANDOVER。
這些會隨後續 protocol slice 到來。沒有 marketplace 發布；
這只是內部 `.vsix`。

## 使用

1. 對著正在跑的 herdr-core 啟動 backend：

   ```sh
   herdr-rtui --headless
   ```

   它不會自動啟動 herdr-core，也不會供應 demo 資料；hc 出現
   之前，側邊欄會誠實顯示（`live:false`）。

2. 從打包好的 `.vsix` 安裝 extension：

   ```sh
   code --install-extension herdr-rtui-0.0.1.vsix
   ```

   在瀏覽器版的 VS Code 家族編輯器（例如 Cloud Shell Editor）
   中，使用它提供的「Install from VSIX」上傳功能（如果有）——
   目前在那裡 UNVERIFIED。

3. 開啟 herdr-rtui 的 activity-bar 圖示。它會在啟用時連線
   （`herdrRtui.autoConnect`，預設開啟）。

## 設定

| 設定 | 預設 | 意義 |
|---|---|---|
| `herdrRtui.socketPath` | `""` | Headless socket 路徑。空值時依 session 推導，跟 server 相同：`$XDG_RUNTIME_DIR/herdr-rtui/<session>.sock`，否則 `${XDG_STATE_HOME:-~/.local/state}/herdr-rtui/<session>.sock`。 |
| `herdrRtui.session` | `"default"` | 推導 socket 路徑用的 session 名稱；也會傳給 TUI。 |
| `herdrRtui.binaryPath` | `"herdr-rtui"` | Open TUI in Terminal 使用的 binary。 |
| `herdrRtui.autoConnect` | `true` | extension 啟用時連線。 |

## 開發

```sh
cd vscode
node --test 'test/*.test.js'   # client 單元測試，fake socket server
npx --yes @vscode/vsce package # 打包內部 .vsix
```

client 部分（`extension.js` 裡的 `HeadlessClient`）可以在沒有
VS Code 的 plain Node 下載入，測試和 real-hc evidence harness
就是這樣驅動它的。

## 限制

- 僅限同一台機器：headless socket 是本機 Unix socket，永遠不
  暴露到網路。遠端 frontend 之後會透過另外驗證的 bridge 進來。
- UNVERIFIED：VS Code GUI 實跑、Cloud Shell Editor /
  Workstations、Windows（named pipe 之後）、remote/SSH 視窗、
  marketplace。
