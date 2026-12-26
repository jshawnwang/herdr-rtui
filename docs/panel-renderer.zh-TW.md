# Universal mod renderer + panel.html（refs #692 slice 5）

所有 WebView surface 共用一個 declarative renderer，外加
opt-in 的 `panel.html` escape hatch。Vocabulary：slice 2
（15 種 UiNode kinds → 9 種 wire rows）；verdict：slice 3 trace。

## Shared renderer

`vscode/renderer.js` 由 headless panel snapshot 渲染全部
9 種 wire rows（group、text、button、input、image、canvas、
flowchart、pty、unsupported）。VS Code webview 與 standalone
browser client（`vscode/web/index.html`）用同一份 code；
未來 Android WebView 直接重用。所有 mod text 都 escape，
image `src` 只接受 data-URI，CSP 為 nonce-inline +
`img-src data:`。Button/input dispatch 送出
`panel-action` / `panel-input`，以 tree 內的 dispatchable
ids 驗證，host 再經既有 headless verbs 轉發。Flowchart row
以 escaped inline SVG 畫 nodes/edges（deterministic layered
layout、labels 有 cap 並 escape、unknown/self edges 丟棄、
無 mod JS）；超過 64-node/128-edge caps、或沒有可用 nodes
時，誠實顯示文字 fallback，不畫 partial painting。Canvas row 以
SVG 渲染 shapes（超過 shape/point caps 時顯示誠實 note，
不畫 partial drawing）；pty row 渲染 read-only terminal
snapshot（escape 後的 plain text、無 input — typing 留在
真實 terminal）。

Browser 無法直接開 headless Unix socket：standalone client
渲染 host 交給它的 snapshot，並顯示確切的 dispatch verb；
transport 由 host（VS Code、desktop shell、未來 bridge）負責。

## panel.html escape hatch

Mod 可在 declarative `render()` tree 旁附 `panel.html`
（範例：`vscode/examples/example-panel-html/`）。作者維護
`panel.html`；hr 維護 host（`vscode/panel-host.js`）與 SDK
（`vscode/panel-sdk.js`）：

- sandboxed iframe（`allow-scripts`，絕不
  `allow-same-origin`），CSP `default-src 'none'`；
- 無 remote code：external script/style/media、`@import`、
  remote `url()`、`javascript:` href 與 network API 都以
  名稱拒絕；
- panel JS 拿不到 token、socket 或 host object — SDK
  （`herdrPanel.action/input/onSnapshot`）是唯一 surface；
- actions 為 gesture-bound，且 allowlist 限 declarative
  tree 宣告的 ids，經既有 dispatch 轉發；
- 有 declarative fallback 時 mod 保留 Compatible 路徑；
  沒有時標示 **Partial (webview-only, no declarative
  fallback)**，絕不 universal Full。

上述 host/SDK 已實作；由 mod package auto-serving
`panel.html`（loader wiring）尚未接上，所以今天 shipped
`panel.html` 不會被自動載入。

## Multi-client rule

Single-writer + 其他 read-only（owner 可改）：第一個開啟
panel 的 frontend 持有 writer lease；其他 frontend 的
`panel-action`/`panel-input` 收到具名 read-only 拒絕並指出
writer。Reply 帶 `writer` / `writer_owner`。Lease 在
disconnect 時釋放。所有 frontend 仍收到 `panel.changed`
broadcast。

UNVERIFIED：upstream mod.json parser strictness、真實 browser / VS Code GUI 渲染、Android WebView、panel.html auto-serving/loader wiring、live multi-client session、run/exec partial policy、live hc、gesture/action/input 路徑、upstream shipped corpus、canvas live frame（load 下）、live pty input/stream（僅 read-only snapshot）。
