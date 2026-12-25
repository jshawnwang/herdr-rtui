# herdr-rtui — VS Code extension（側邊欄 + commands + mods）

[English](README.md)

herdr-rtui 的 VS Code 家族 frontend。它透過 owner-only Unix socket
（JSON-lines protocol v1，refs #617）跟 `herdr-rtui --headless`
溝通——不直接連 herdr-core——並在 activity bar 顯示你的 spaces
和 panes，還有可以操作它們的 commands（refs #620/#626）。

純 JavaScript、零 runtime 相依、沒有 build 步驟。

## 它做什麼

- **Spaces 樹**：spaces 為根（machine、pane 數量、blocked
  數量），panes 在其下（label + address、status、已知時的 agent
  kind 與 reach、hover 顯示 cwd）。Status 圖示：blocked =
  warning、working = sync、idle/done = pass、其他 = 一般圓圈。
- **即時更新**：`snapshot.invalidated` 事件會重新抓 snapshot
  （debounced）；pane 進入 `blocked` 時跳出警告通知。headless
  server 消失時以 backoff 重連。
- **點擊 pane 就 focus 它**（per-frontend focus；樹上會標示
  focused pane 和目前 space）。
- **Ask**：`herdr-rtui: Ask`——選一個 pane（agents 優先）或讓
  server 解析該 space 的 master agent，輸入問題；送達時會框成
  `[ask · vscode · <space> · human] ...`。沒有已知 agent 就誠實
  回 error，永遠不猜 shell。
- **Send**：`Send Text`、`Send Selection`（editor 右鍵選單；
  路徑 + 行號範圍 + 選取文字）、`Send File`（Explorer/editor
  右鍵；只有路徑參照，永遠不讀檔案內容）。
- **Switch Space**：per-frontend 目前 space（其他 frontend
  保持自己的）。
- **Handover**：request/release 一個 pane 的 one-writer hold。
  別人 hold 中時，Send 到該 pane 會回 error 並指名 owner；Ask
  永遠不被擋。樹和 status bar 會顯示 owner；斷線自動 release。
- **Open Terminal**：透過 hc 開一個真的 terminal（cwd = 第一個
  workspace folder，否則用 server 的 focused-pane/space
  fallback）。**Open TUI in Terminal** 仍是完整 TUI 的逃生口。
- **Mods view**（universal mods，refs #673）：每個
  backend mod 的 badge/state 來自 snapshot `mods[]`
  （pinned 優先；`"!"` = 壞掉/缺失，panel 跑起來後顯示
  live `setBadge`）。點 mod（或 `Open Mod Panel`）開啟
  它的 declarative panel：webview 呈現與 TUI dock 畫成
  cells 相同的 render tree，由所有 frontend 共用的一個
  backend instance 提供；button 透過 protocol 點擊、
  input 送出（Enter 或 Submit），image/group 一併呈現，
  canvas shape 以 inline SVG 呈現（paint-clock 會走、
  example-canvas/gameboy 會畫；只用驗證過的 shape，
  沒有 mod JS），pty pane 以 read-only text snapshot
  呈現（打字開 terminal 本身），
  `panel.changed` 重新呈現（相同的 ticker tree 會跳過，
  input focus 不會被打斷；panel mod 以 live hc data +
  background ticker 運行，async
  `herdr.hc`/`exec`/`llmComplete` 在 backend 以與
  TUI dock 相同的 executors/caps 執行，refs #686）。
  Project mods（refs #686）
  顯示 trust state + project dir，只有 trusted 可點；
  untrusted/changed/denied 列會指名 TUI trust 步驟。
  `Open Mod` 仍可在新的 hc
  pane 開它。這個 client 裡沒有 mod 邏輯（也沒有 mod
  JS）。
- **Status bar**：連線、pane 數量、blocked 數量、focused
  pane、handover owner。點擊重新整理。
- 沒有預設 keybindings（永遠不偷打字）；commands 在 palette、
  view title、樹的右鍵選單、editor/Explorer 右鍵選單。Server
  error 原文顯示。

沒有 marketplace 發布：`.vsix` 隨 herdr-rtui release/dev
assets 一起發布、版本一致（同一個 GitHub release 上的
`herdr-rtui-<version>.vsix`，由其 `SHA256SUMS.txt` 涵蓋）。

## 使用

1. 對著正在跑的 herdr-core 啟動 backend：

   ```sh
   herdr-rtui --headless
   ```

   它不會自動啟動 herdr-core，也不會供應 demo 資料；hc 出現
   之前，側邊欄會誠實顯示（`live:false`）。

2. 從與 rtui binary 相同的 release/dev assets 下載
   `herdr-rtui-0.2.14.vsix`，然後安裝：

   ```sh
   code --install-extension herdr-rtui-0.2.14.vsix
   ```

   Extension 版本與 herdr-rtui release line 一致
   （0.2.14 對應 rtui 0.2.14 dev/stable），不使用自己的編號。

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
python3 ../scripts/package-vsix.py --expect-version 0.2.14 # 打包 .vsix（僅 stdlib）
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
