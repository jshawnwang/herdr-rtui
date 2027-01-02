# herdr-rtui

<p align="center"><a href="README.md">English</a> | <strong>繁體中文</strong></p>

<p align="center"><img src="assets/logo.png" alt="herdr-rtui logo" width="220"></p>

<p align="center"><strong>GUI 很好，但我們是 CLI 派的。</strong></p>

<p align="center">終端機優先，mod 驅動。</p>

一個以字元格呈現的 **herdr-core（`hc`）前端**：以 Ratatui 撰寫的
終端機用戶端，專為 **herdr-app 太慢**的機器而做：GPUI/wgpu
渲染在無頭（headless）／
無 GPU 的機器上會退回軟體渲染（llvmpipe）。這個用戶端只畫字元格
（character cells）——不用 GPUI、不用 wgpu、不用 X11/Wayland——
而且可以透過 SSH 使用。即時狀態（終端機、agents）留在無頭的
herdr-core 裡；這裡只是一個薄而快的檢視介面，並支援 JS mods。

**相容性是核心目標，不是附帶功能。** herdr-app 實際上是我們的
upstream：hr 在終端機允許的範圍內盡量與它相容——相同的設定、按鍵
與 mods。herdr-app mods 應盡可能原樣重用，或經 `convert-mod`
轉換後使用（它會報告 supported / converted / approximated /
not supported；不會有東西被默默丟棄）。除了 UI／渲染層之外，功能
應能與 herdr-app 共用，所以未來合併回 upstream 是搬移，不是重寫。
當 hr 必須不同時，差異會被標示：UI 強制（字元格做不到）、已追蹤
的暫時缺口、或刻意的 rtui 擴充。完整目標、優先順序與成功標準見
[docs/project-goal.md](docs/project-goal.md)（英文）。

<p align="center">
  <a href="https://jshawnwang.github.io/herdr-rtui/index.zh-TW.html"><b>專案頁面</b></a> ·
  <a href="https://jshawnwang.github.io/herdr-rtui/try.html"><b>在瀏覽器試用（英文）</b></a> ·
  <a href="https://jshawnwang.github.io/herdr-rtui/gallery.html"><b>Mod 畫廊（英文）</b></a> ·
  <a href="docs/user-guide.md"><b>使用者指南（英文）</b></a> ·
  <a href="https://github.com/jshawnwang/herdr-rtui/releases"><b>Releases／下載</b></a>
</p>

- **專案頁面：** <https://jshawnwang.github.io/herdr-rtui/>（英文）／
  <https://jshawnwang.github.io/herdr-rtui/index.zh-TW.html>（繁體中文）——
  總覽、預覽與安裝選項。
- **Mod 畫廊（英文）：** <https://jshawnwang.github.io/herdr-rtui/gallery.html> ——
  每個 mod 都以真實的 `--snapshot` 預覽，並附執行指令。
- **使用者指南：** [docs/user-guide.md](docs/user-guide.md) —— 逐步說明
  安裝、設定、按鍵／滑鼠、mods、版面與疑難排解（目前為英文）。
- **Releases：** <https://github.com/jshawnwang/herdr-rtui/releases> ——
  Linux、macOS、Windows（封裝 fork herdr-core.exe + ConPTY，refs #677；`hc connect` 即時傳輸 refs #719，裝置 UNVERIFIED） 與 Termux/Android 的預先編譯封存檔，
  附 `SHA256SUMS.txt`。

[![herdr-rtui 預覽](assets/preview.gif)](https://asciinema.org/a/jU0Owq3fmGNrTTSh)

![真實 herdr-rtui 畫面：sidebar fish 標籤 space ~/p/alpha 帶 bookmark 星號、~/p/beta、~/p/a/src、pane、main tab 貼著綠球](assets/layout-spaces-live.png)

真實畫面，dev 0.2.11-pr510-12190838 + 真實 herdr-core，status bar
已裁切。不是 demo 資料。

![Kitty 圖片畫在 pane 裡：彩色 bar chart 加太陽，sidebar space ~/p/alpha](assets/example-kitty-pane.png)

Pane 裡的 kitty 圖片，同一 dev build 在 Rio fork 裡、真實
herdr-core。status bar 已裁切。

![paint-clock mod docked：平滑類比時鐘、每支針不同顏色、數位時間、kitty/braille auto](assets/example-paint-clock-kitty.png)

paint-clock，真實 Rio 執行，dev 0.2.11-pr521-12191202：終端機
回應 kitty probe 時真像素，否則同 cells braille fallback。

看它實際運行：[asciinema 上的 herdr-rtui](https://asciinema.org/a/jU0Owq3fmGNrTTSh)
（2026-12-19 對真實 hc-live dev build 錄製，PR #510）。

**文件：** [使用者指南](docs/user-guide.md)（安裝、設定、按鍵、
mods、疑難排解）·
[畫廊](https://jshawnwang.github.io/herdr-rtui/gallery.html)
（每個 mod 都以真實 snapshot 預覽，包含六種版面預設：
Herdr / Terminals / Code / Board / Pasture / 1998）·
agent skill：`herdr-rtui --skill`
（[skills/herdr-rtui/SKILL.md](skills/herdr-rtui/SKILL.md)）·
`herdr-rtui --help` 可看分組旗標與範例。

狀態：**v0.3.0 開發中**（最新正式版 v0.2.15；尚無 0.3.0 tag/npm）。 預設側邊欄 + 終端機（啟用 mod 前不顯示 mod 面板；
啟用後依 manifest `place`/`size` dock 在右側，#195），採 Zellij 風格的連通邊框、
分頁列與狀態列；mods 支援 ES module imports、PTY pane、async mods、
透過 `events.subscribe` 的即時更新、給 herdr-app 風格 mods 的
gpui-shell 相容層、會報告 supported / converted /
approximated / not supported
的 `convert-mod` 工具、herdr-app 風格設定、舊版 prefix 熱鍵、
滑鼠選取複製、六種版面預設、檔案 + git diff 檢視器、應用內
changelog 檢視器、每個 space 的識別色（依名稱決定、固定不變，
`"space_color": "off"` 可關閉）、精簡的彩色狀態符號（側邊欄/stack 標題列 `◆` = agent pane，顏色 = 哪個 agent——每個 agent 從 8 色 palette 分到自己的色相、重啟不變（已知 helper 在 agent-made worktree 內則用 master 色相的暗版；provenance 不明或沒有 master 時保留自己的顏色），`"agent_colors": {"claude": "violet"}` 可覆寫；狀態看文字 + working 鮮明 / idle 暗，琥珀脈動 blocked 與紅 error 覆蓋識別色，ascii `@`；當 agent 伸手進另一個 pane（hc reach events），目標列以該 agent 的顏色顯示 `◎` 讀取中 / `◉` 共同工作中（圓環 = 你的 pane、中心 = agent；ascii `o`/`*`，actor 不明時灰色 + `?`），狀態列顯示誰 → 哪裡，琥珀 blocked 仍優先，agent 一個指令就能 reach（`herdr-rtui reach read <pane>` / `reach send <pane> <text...>` 送出+等 turn+讀回，pane 內 caller 自動）；plain shell 保留 `●` live/working、`!` blocked、
`○` idle/demo、`✓` done、`×` error、`?` unknown——到處都是
icon + color，有空間時再加上狀態文字；字型缺字形時可用
"icons": "ascii"`；同一格的一圖示動態——working 旋轉、blocked
`!` 與其 machine/space marker 脈動、idle 靜止、只在 active 時 8 fps，
`"motion": false` 可關閉）、
accent 顏色的滑鼠可點 chrome 符號、無括號（合併頂列，refs #487/#627：
`>_ +` 後釘選在左、main 識別永遠完整顯示 `t81·local·shell`，緊貼在
聚焦 pane 圖示 `▤ | - ↗ ×` 左邊，圖示固定在右緣 live ball 旁——
識別變長只往左長、永不移動圖示，focus 只改變鮮明度，窄寬度先省略
pane 名；`⚑` 在 active 分頁標籤旁；單一/stack pane 把標題列還給 pane，
側邊欄樹從最上方開始、沒有 `machines` 標題；點擊識別中的 `t81`
複製 `local·t81`，split pane 則把小小 pane-id 保留在標題左上）
——分割作用在被點/聚焦的 pane——狀態列只有 `≡` 選單 / `◀` 側邊欄
3-cell touch targets（說明/重新整理/mod 選擇器在 `≡` 選單裡，鍵盤不變），CM 開啟選單；
mod 可用 `setBadge(text)` 設定自己的狀態列 badge 圖示
（語意顏色、點擊聚焦該 mod、hover 顯示 mod 名稱 + 快捷鍵）；釘選 mod
（`--pinned-mod <name|path>` 可重複，或設定
`"pinned_mods": ["clock", {"mod":"files","icon":"F","ascii":"fil","label":"Files"}]`，
最多顯示 4 個，超出者在選單中具名）以圖示+badge 按鈕位於 `≡` 左邊——
點擊切換唯一執行中的 dock mod，點擊作用中者將其隱藏（隱藏時仍執行，
badge/警告保持即時），`prefix+m` 切換第一個釘選 mod（選擇器移到 `≡`
選單；可綁定 `pinned_mod`），隱藏/作用中狀態記在設定裡，首次執行顯示；目錄 mod
（設定 `"dir_mods": [{"dir":"~/work/app","mod":"files"}]`，refs #576）
在聚焦的本機 pane cd 進設定目錄/子目錄時於狀態列顯示 badge——最長目錄勝出，
其他符合者在 `≡` 選單具名，只顯示 badge（永不自動開啟，點擊或 `prefix+d`
前不執行 mod 程式碼，`prefix+d` 只在有設定時才佔用），cd 出去 badge 消失且
永不關閉已開啟的 dock，mod 缺失時 badge 顯示 `!` 且 `--check` 會報告；專案 mod
（refs #582）住在專案本身裡——
`<project>/.herdr-mods/<name>/mod.json` + `mod.js`，像
`AGENTS.md` 一樣——cd 進去就顯示 badge（最近的 `.herdr-mods/`
勝出，子目錄繼承，往上找停在 `$HOME`；`mod.json` 裡有
`"primary": true` 的 mod 顯示 badge（refs #598），沒有的話
依名稱第一個，其他在 `≡` 選單具名），只顯示 badge，
cd/badge/hover/`--check`
都不執行 mod 程式碼；第一次點擊或 `prefix+d` 會先問信任
（**mod 不是沙箱化的**），允許會把專案目錄 + 整個 mod 目錄的
內容 hash 記在 rtui home，任何檔案變更都會再問一次，
拒絕也會被記住且 badge 保持安靜，可在 `≡` 選單撤銷信任，
設定 `dir_mods` 的 badge 優先，名稱衝突標示 `(project)`，
逃出專案目錄的 symlink 會被拒絕，
`"project_mods": false` 完全停用探索；
chrome 圖示平時轉淡、hover 時 X-style——鮮明顏色（關閉 `×` 只在
hover 時變紅）、光暈延伸到 padding 格、較粗字形（`×`→`✕`、
`|`→`┃`、`-`→`━`、`+`→`✚`、`≡`→`☰`）、按下更亮、停用轉淡並說明原因
——hover 時 lift+ring、點擊一次 ripple ring（分段呈現、無彈跳；`"motion": false` 靜止），停留一下後圖示旁浮出 tooltip，以約 3 倍大小顯示圖示 +
`label · shortcut`（kitty 終端機走 mod-graphics 路徑顯示真實像素，
其他終端機退回較粗字形 + 光暈、只 overlay、版面不移位，漂移 1 格也穩定——hover 區較寬（點擊仍是 1 格）、tooltip 框本身可 hover、離開後有短暫寬限才消失；tooltip
出現前由狀態列提示、出現後接手、永不同時顯示），quit 用 `Ctrl+B q` 或 `≡` 選單，
`"click_bar": "compact"|"off"` 或 `--click-bar` 可精簡／移除，
80 欄以下自動 compact；report issue 在 `≡` 選單裡，
另有 `--report-issue` 診斷資訊 + 預填好的
issue URL，不必載入 mod），以及 41 個內建 mods（40 個可執行 + converter fixture；可從
小巧的 `example-button` / `example-toggle` /
`example-progress` / `example-input` 開始），每個都在 CI 中 snapshot、在畫廊
預覽，並在畫廊與 `mods/README.md` 標示 herdr-app 支援
（yes = 程式碼相容、GUI 未驗證；partial = 只有 herdr-cm；no = rtui-only）。`deskdive` mod（refs #796）是獨立 pinned DeskDive 程序的 observe-only applet，經 MCP 連接（永不嵌入）：pin 後有 colour-wins 狀態點、discovery config→PATH→rtui 旁且缺 binary 時具名 unavailable、health/version/start/stop、semantic-first observe（ROI 未變 = 無 image）、dashboard card；slice 1 無 actuation，overlay pointing 為 X11 first / Wayland later。`causal-graph` mod 是 `causal-graph/v1` JSON 的唯讀因果 stepper，支援繪製的 flowchart panel（預設 terminal cells——不需 graphics protocol，SSH/Android/一般 terminal 都能跑；cells 模式可拖曳平移大型流程、wheel / Shift+wheel 捲動、雙擊空白處回到選取 node，steps chips 上 wheel 只捲 chips，refs #774；`cells|pixels` 切換 Rio/kitty 的 SVG pixels；兩種模式點 node 都選取對應 step；loop/back edge 不會膨脹 layers，畫成有 label 的側邊回程 `retry ↩`，refs #848）、generic flow/manifest JSON 匯入（decision = 菱形、`kind: "end"` 終端方框、monitor badge、inputs panel、guide 文字；空 nodes manifest 可匯入，顯示 title/agent/guide/inputs 與誠實的 no-nodes 說明、無 graph，refs #773；steps preview refs #778：detail panel 可換行 step chips、graph panel 一行 glyph strip（點擊展開），正在做的 step 只由 producer 以 `flow.current` / `status: "running"` 標記，以 `▶` + label 顯示、與選取中的 step 區分，絕不猜測，無標記時誠實顯示 "no current marked"；試 `mods/causal-graph/example-flow.json` 與 `mods/causal-graph/example-flow-empty.json`）、Mermaid flowchart 匯出（可複製文字）與從 workdir `.mmd` 檔案匯入子集（試試看：把
`mods/causal-graph/example.mmd` 複製成 terminal workdir 裡的
`causal-graph.mmd`）。Mod 文字欄位是真的：
`InputState`/`Input`（單行）與 `TextareaState`/`Textarea`
（多行，Enter 換行、Ctrl+Enter 送出）可打字，明確聚焦（點擊或 opt-in
`autofocus`、Tab 切換、Esc 回到 pane、prefix 永不被困住），
handler 形狀與 herdr-app 相同（`change`/`submit`/`focus`/`blur`，
值用 `state.value()` 讀），dock mod 與 overlay 都能用——
從 `mods/example-input/` 開始。提供 Linux（glibc + musl）、macOS
（Apple Silicon + Intel）、Windows x86_64 與 Android arm64
（Termux；預先編譯封存檔是無 QuickJS 的 JSON-mod 版本，
完整 JS 需原生編譯）的建置。Windows 即時 `hc` 走 `hc connect`（hc 自己撥 named pipe）
`\\.\pipe\herdr-core-<user>-<session>.sock` 並支援 auto-launch
（refs #719）；真實 Windows 裝置運行仍 UNVERIFIED。

已用真實 `hc`（upstream 0.1.23）驗證：`--check` 連線成功、
pane 中顯示 `terminal.read` 輸出、從聚焦的 pane 執行
`terminal.send`、以及 `events.subscribe` 即時更新。當沒有 hc
socket 回應時，側邊欄資料是 demo 資料並會如此標示。每個功能的
逐步說明：[使用者指南的功能索引](docs/user-guide.md#feature-index-by-issue)
與[功能導覽](docs/user-guide.md#feature-tour-step-by-step)。

**0.3.0 — daemon 是大腦，許多 face（開發中，尚未發布；最新正式版
v0.2.15）。** GUI 很好，但我們是 CLI 派的 — daemon 是大腦，
TUI / web / desktop 是它的 face，終端機仍是第一級 face：DeskDive 以 crate 形式 vendored
（`crates/vendor/deskdive/`，refs #811），headless daemon 可用
plain `--headless` 在 glibc desktop build 中自動嘗試把 rtui
階段（COMMAND/HANDOVER/BLOCKED，來自 daemon 狀態）顯示在桌面
HUD 上（`--desktop` 明確開啟、`--no-desktop` 關閉；Stop/鉛筆已接線，
refs #849：Stop 關閉 desktop runtime 且真的釋放，鉛筆向 focused space
master 提問；無操作）。滾動 dev x86_64 下載即該 glibc desktop build
（GLIBC ≤2.28，refs #839）；aarch64 musl（try page）與 Android
維持 musl、desktop feature 關閉，thin TUI 維持 static musl
binary、無 GUI stack。下一步見 [roadmap](docs/roadmap.zh-TW.md)：
QuickJS mods 移入 daemon core、thin TUI face、Pi built-in —
標示為 roadmap，尚未出貨。UNVERIFIED：真實桌面執行、
Wayland/COSMIC、IME、Windows/macOS/Android 桌面介面。

## 我們自己的功能，對照 upstream

herdr-app 是我們的 upstream，相容是目標，所以共享的東西標示為
共享——不宣稱是我們的。rtui 欄是這個終端機 client 新增的。
我們沒有跑 herdr-app GUI，所以 upstream GUI 行為是
**UNVERIFIED（未驗證）**，除非本 repo 內的來源另有說明
（`docs/compat-test-report.md`、[使用者指南](docs/user-guide.md#our-own-features-beside-upstreams)，英文）；
「repo 內的 upstream 文件沒有對應功能」不等於「upstream 做不到」。
同一張表也放在使用者指南與 `herdr-rtui --skill`
（`skills/herdr-rtui/SKILL.md`）；功能推出或變更時三處要同步
（refs #595）。

| 功能 | upstream（herdr-app / hc） | rtui（我們的） |
|---|---|---|
| 設定／按鍵／themes | 共享 `settings.json`/`keys.json`/themes/layouts/mods 格式 + settings mod（herdr-app GUI 未驗證）；font/sounds/zoom/telemetry 等 key 沒有 cell 對應（會回報、不套用） | 同一格式 + rtui 擴充 key（見使用者指南），ASCII 圖示／動態逃生口，`/config` Settings\|Keys hub：scalar key 可即時編輯並儲存，Keys 有效綁定表唯讀（#636） |
| JS mods | gpui 風格 mods、`main.js`；gallery `yes*` = 程式碼相容、GUI 未驗證 | `mod.js`（改名即可裝到 upstream）+ host 擴充：`herdr.bundle`、`herdr.username()`（#766）、canvas/`svg()`/inline image regions、`flowchart()` cell node 含 host 滑鼠平移（#690/#774）、`wheel_up`/`wheel_down` 區域（#774）、型別化 `herdr.hc`/`herdr.exec`/`herdr.llmComplete`、`herdr.child` 長駐 child sessions（refs #812：argv-only、LF framing stdin/stdout，供 background agents/adapters，4/mod，unload 殺 process group）、Pi built-in codemode proof `--codemode-proof`（fresh daemon QuickJS context、僅 fake tools/provider，refs #821）、Pi durable proof `--durable-proof`（daemon QuickJS 內 vendored pi-durable subset + host JSONL storage、僅 fake provider/tools、kill/resume proof，refs #846） |
| 輸入 | prefix + hotkeys、`layout.switch` | modal TYPE/COMMAND/HANDOVER、`?ask`/`@`、`/commands`、Smart Esc、Alt layers、每個 agent 自己的 `◆` 顏色 + `◎`/`◉` reach 指示 + `reach read/send` 動詞（#525/#526/#457/#592/#606）；repo 內的 upstream 文件沒有對應功能（GUI 未驗證） |
| 版面 | layout presets + switch | tab = pin + flagged layout（#631）、space = machine + repo（worktree `↳` 分組）、partial/multi-stack layout-tree node + focused `prefix+c` + Stack all/Unstack 切換（#723）、space stack、bookmarks、分割跟著可見 pane 到它的分頁、點 active 分頁／Alt+編號還原其版面、離開釘選落在 pane 所屬分頁或 main、main anchor 不可移除／不可改名、mod 指定 close/select/pin 解析所屬分頁、layout tree + expanded panes + restore tree 依 layout/flagged 分頁保存（main 只在 session 內）＋重啟回到最後 active 分頁、關非 active tab 不移動位置、move/drag 不破壞 pin、space-stack 從 tab／Alt／prefix／menu／mod 路徑離開一致、branch 列即門（點按／`j`/`k`+Enter stack 該 worktree、`↳` 只摺疊）＋一般 idle pane 收合為 `◆`/`○`/`!` 摘要計數（單數不顯示數字、點計數原地展開、`sidebar_idle_panes: "show"` 還原每一列）（#768）、tab-bar `+N` overflow + ≡ 選單分頁列、分隔線滑鼠調整大小含 stack 旁、main／一般分頁自動清除可證明已死的 leaf + flagged／pin 分頁 slot 的 `?N unavailable · remove all`（#723/#497/#553/#556/#630/#639/#640/#641/#642/#643/#644/#645/#646/#300/#754） |
| 滑鼠 | mod `.hover()`/`.cursor_pointer()` API（compat report） | 可點擊 chrome、X 風格 hover/halo/tooltip、host button 預設 hover/pressed/active、無括號 plain 可點擊文字、依目標的右鍵 context menu（pane/tab/space/mod；TYPE body 時程式保留右鍵；upstream 對應功能未驗證）（#301/#486/#571/#742/#780） |
| 圖形 | GPUI `paint_path`、asset `image()` | kitty pixels（pane/mod/paint）、inline SVG `<text>` 系統字型 + 點擊 regions、braille/glyph fallback（#456/#465/#567/#573）、`flowchart()` terminal-cell 方框/邊線（不需 graphics protocol，#690；拖曳/wheel 平移，#774）、causal-graph generic flow JSON 匯入含 `end` nodes 與空 nodes manifest（#625/#773）、steps chips/strip 與 producer 標記的 current step（#778） |
| 分享 | hc machines；invite RPC 在指南中未驗證／未送出 | `hc-share://`/`hc-share-local://` pane invite，需要 fork hc；跨機器 spawn 留在該機器（#472/#483）；layout tab 分享 Viewer+Participant，dev build（#735/#832） |
| 診斷 | `herdr-app check` 會跑 mod `init()` | `--debug`/`--check`/`--snapshot`/`--list-mods`、DBG overlay、`--report-issue`、`--skill` |
| Pinned/dir/project mods | repo 內的 upstream 文件沒有對應功能（GUI 未驗證） | pinned mods（最多 4 個、badge、隱藏時仍運行，#557）；dir mods 在 cd 進去時 badge（#576）；project mods 放在 `.herdr-mods/`、有 trust prompt、`"primary": true` 選 badge（#582/#598） |
| DeskDive applet | repo 內的 upstream 文件沒有對應功能（GUI 未驗證） | ours：pinned dock mod 以 MCP 遙控獨立的 pinned DeskDive 程序，slice 1 僅 observe（狀態點 colour-wins、discovery config→PATH→rtui 旁、semantic-first observe、dashboard card；無 actuation）（#796） |
| Desktop HUD（daemon） | repo 內的 upstream 文件沒有對應功能（GUI 未驗證） | ours：glibc desktop build 中 headless daemon HUD 預設自動開啟（plain `--headless`／TUI 啟動的 daemon 會嘗試；`--desktop` 明確開啟、`--no-desktop` 關閉），以 vendored DeskDive HUD 顯示 rtui phase（COMMAND/HANDOVER/BLOCKED），dev x86_64 glibc（GLIBC ≤2.28）為預設 dev 下載；daemon QuickJS mods 有 `herdr.desktop.*` observe/annotate/hud 免費、plan 僅 propose 含 id+hash、act 需 human approve 精確 id+hash（v1 steps annotate/hud/observe），thin/Android（musl、desktop feature 關閉）具名 unavailable（#811/#820/#839）；HUD Stop/鉛筆已接線（#849）：Stop = desktop runtime switch 關閉且真的釋放（HUD thread 停止、overlay/display 釋放、`desktop.*` 具名 unavailable），可由 TUI menu／web card 開回，關閉狀態會記住，`--no-desktop` 在該次執行全程優先，thin/Android switch 停用並具名原因；鉛筆 Enter 向 focused space master 提問 `[ask · hud · space · human]`，BLOCKED 時 Resume 會誠實重查 hc |
| Headless protocol | repo 內的 upstream 文件沒有對應功能（GUI 未驗證） | `--headless` protocol v1 給其他 frontend：0600 Unix socket、JSON-lines `hello`/`snapshot`（machines/spaces/panes）+ `focus`/`ask`/`send`/`handover`/`space`/`open-terminal` commands + universal mods `mods[]` badge/state/commands + `mod` open/panel declarative tree，含 live data + background ticker + async host requests + read-only pty snapshot + backend-served panel.html escape hatch + static universal verdict（picker/`--list-mods`/install review/`--check`/`mods[]`；不執行 mod code、上限 Compatible、reasons 具名）（#617/#620/#626/#673/#686/#770/#772）；internal web dashboard（ours，#782）：daemon brain + browser face，127.0.0.1:47890 + token，Needs-you/Now/Spaces/Reports/System，publish-card/report/html + declared approve/choose callback，`"web": false` 可關閉；space pages（ours，#784）：local space working-dir 的 `pages/` 在 `/localhost/<slug>/`，dashboard Static pages 依 space 分組，token + jail，永不自動建立；agent detail（ours，#786）：Needs-you/Now 列連到 `/localhost/agent/<slug>/` — status/space/machine/age/blocked reason、對應的 cards/reports、pages 連結，只有 focus/ack + declared approve/choose; per-space config（ours，#787）：`<space>/.herdr/config.json` 只有 safe keys（`color`、`web.pages`、space 內的 `web.pages_dir`、`stack_default`、pinned installed mods），覆蓋 global `settings.json`，nearest-ancestor discovery 停在 `$HOME`，第一次 web save 前永不自動建立，dashboard Config Space tab 編輯器含每列 source badge + Reset，unknown/powerful keys 以具名 warning 忽略（dashboard + `--check`），此檔永不執行 env/command/code；Config Global tab（slice 2）編輯 `settings.json`——prefix press-to-capture（plain keys + Ctrl+g lock 具名拒絕、永不保存）、theme picker、`/config` scalar toggles——保留 unknown keys、invalid JSON 永不覆寫、每列 source badge + Reset、在已連線 TUI 即時套用（restart-labelled 列具名）；pinned-mods 的 TUI dock 套用為具名 remainder（僅 stored + validated）；；agent available + ask（ours，#789）：non-pane agent 用 CLI register/heartbeat（brain 戳 last-seen、TTL 後 stale、永不猜 done）與 pane agent 並列，space page `/localhost/<space>/` 是 front door — agent widget（`/agent.js`，注入 space pages，custom page 可 drop-in/API）經既有 ask routing 問 space master agent，答案在 page Q&A thread + dashboard card，no-agent/busy 排隊並具名 expiry，只有 declared actions，sandboxed published HTML 只讀；markdown pages（ours，#790）：每個 `pages/*.md` 都渲染成可讀頁面（`?raw=1` 為原始檔案、dashboard Static pages 也列 `.md`），GitHub-like 手寫子集（tables/task lists/anchors/TOC、無新 dependency），local-first links/images（external image click-to-open、永不自動載入），root `README.md` index fallback 只提供被引用的檔案（無 dotfiles/`.git`），`pages/*.md` raw HTML 如 `pages/*.html` 為 explicit publish，root README/reports 則為 safe subset + strict CSP，card body 只有 inline markdown; Show rtui（ours，#852）：dashboard/agent 頁在 focus 旁的按鈕——focus.request 先讓 TUI 以 COMMAND 移到該 pane，daemon 再以 in-process EWMH （DeskDive focus_window_by_id、無 wmctrl、無合成點擊）raise 該 TUI 的確切 terminal window 並切換 workspace；TUI 註冊 pid + WINDOWID/DISPLAY/Wayland identity，未設定 WINDOWID 的 terminal 以 ancestor process 的 window ownership 解析，no-TUI/missing/ambiguous/desktop-off/Wayland 都具名，永不猜 window；launch-if-closed 為後續 slice；真實 MATE/RHEL 8 verdict UNVERIFIED； |
| UniView matrix | repo 內的 upstream 文件沒有對應功能（GUI 未驗證） | ours：UniView v1 component x face support matrix（TUI/Web/HUD/Android/VS Code/Guest），一份 source data 同時餵 `herdr-rtui uniview [--json] [--live]`、web dashboard `/uniview/` 與 README/guide/`--skill` 表格，附 anti-drift test；Android 欄為 target 未驗證，`--live` 具名缺少的 face capability declarations（尚不存在，drift not assessed）（#840/#853） |
| Gallery mods | herdr-app mods 是相容目標；`convert-mod` 稽核移植 | 41 個內建 mods（40 個可跑 + converter fixture），每個都在 CI snapshot，並在 `mods/README.md` 標示 herdr-app 支援（yes = 程式碼相容、GUI 未驗證；no = rtui-only） |
| Headless protocol | repo 內的 upstream 文件沒有對應功能（GUI 未驗證） | `--headless` protocol v1 給其他 frontend：0600 Unix socket、JSON-lines `hello`/`snapshot`（machines/spaces/panes）+ `focus`/`ask`/`send`/`handover`/`space`/`open-terminal` commands + universal mods `mods[]` badge/state/commands + `mod` open/panel declarative tree，含 live data + background ticker + async host requests + read-only pty snapshot + backend-served panel.html escape hatch + static universal verdict（picker/`--list-mods`/install review/`--check`/`mods[]`；不執行 mod code、上限 Compatible、reasons 具名）（#617/#620/#626/#673/#686/#770/#772）；internal web dashboard（ours，#782）：daemon brain + browser face，127.0.0.1:47890 + token，Needs-you/Now/Spaces/Reports/System，publish-card/report/html + declared approve/choose callback，`"web": false` 可關閉；space pages（ours，#784）：local space working-dir 的 `pages/` 在 `/localhost/<slug>/`，dashboard Static pages 依 space 分組，token + jail，永不自動建立；agent detail（ours，#786）：Needs-you/Now 列連到 `/localhost/agent/<slug>/` — status/space/machine/age/blocked reason、對應的 cards/reports、pages 連結，只有 focus/ack + declared approve/choose; per-space config（ours，#787 slice 1）：`<space>/.herdr/config.json` 只有 safe keys（`color`、`web.pages`、space 內的 `web.pages_dir`、`stack_default`、pinned installed mods），覆蓋 global `settings.json`，nearest-ancestor discovery 停在 `$HOME`，第一次 web save 前永不自動建立，dashboard Config Space tab 編輯器含每列 source badge + Reset，unknown/powerful keys 以具名 warning 忽略（dashboard + `--check`），此檔永不執行 env/command/code；Global tab 為 slice 2，pinned-mods 的 TUI dock 套用為具名 remainder（僅 stored + validated）；；agent available + ask（ours，#789）：non-pane agent 用 CLI register/heartbeat（brain 戳 last-seen、TTL 後 stale、永不猜 done）與 pane agent 並列，space page `/localhost/<space>/` 是 front door — agent widget（`/agent.js`，注入 space pages，custom page 可 drop-in/API）經既有 ask routing 問 space master agent，答案在 page Q&A thread + dashboard card，no-agent/busy 排隊並具名 expiry，只有 declared actions，sandboxed published HTML 只讀；Plan page（ours，#794）：mod 經 `herdr.webPublish`/`webWaitAction`/`webAckAction`（或 `publish-plan` CLI）發布 plan items，brain 在 `/plan` 依 Needs you/Doing/Next/Blocked/Unsorted 欄位渲染 + space/provider 篩選，dashboard Needs-you + TUI strip 計數，declared open/refresh/approve/decline/choose one-click ack，replace-by-source，ttl stale 具名 |
| Gallery mods | herdr-app mods 是相容目標；`convert-mod` 稽核移植 | 40 個內建 mods（39 個可跑 + converter fixture），每個都在 CI snapshot，並在 `mods/README.md` 標示 herdr-app 支援（yes = 程式碼相容、GUI 未驗證；no = rtui-only） |

## Headless protocol（refs #617/#620/#626）

`herdr-rtui --headless` 透過 owner-only（`0600`）Unix socket
服務其他 frontend（第一個是本 repo `vscode/` 裡的 VS Code 家族
extension；其 `.vsix` 隨 rtui release/dev assets 一起發布、
版本一致，沒有 marketplace；TUI 本身不是 protocol client），
JSON-lines，
只限同一台機器。預設 socket：
`$XDG_RUNTIME_DIR/herdr-rtui/<session>.sock`，否則
`${XDG_STATE_HOME:-~/.local/state}/herdr-rtui/<session>.sock`
（`--headless-socket <path>` 可覆寫；`--session`/`--socket`
仍決定 hc session/socket）。它永遠不會 auto-launch hc，也永遠
不送 demo 資料：沒有 hc 回應時回報 `live:false`、空的
machines/spaces/panes，hc 出現後自動接上。活著的 socket 永遠
不搶；stale 的會被取代。Ctrl-C/SIGTERM 會移除 socket 檔。

```jsonc
-> {"id":1,"type":"hello","version":1,"frontend":"vscode","capabilities":["snapshot","events"]}
<- {"id":1,"type":"hello","version":1,"capabilities":["snapshot","events","notify","focus","ask","send","handover","space","open-terminal","mods"],"read_only":false,"frontend":"vscode"}
-> {"id":2,"type":"snapshot"}
<- {"id":2,"type":"snapshot","version":1,"live":true,"source":"hc connected (...)",
    "machines":[{"id":"local","label":"local","status":"local","pane_status":null,"panes":1,"agents":0}],
    "spaces":[{"id":"local/dir:/home/u/proj","label":"~/proj","machine":"local","dir":"/home/u/proj","status":null,"panes":1}],
    "panes":[{"address":"t1","label":"shell","cwd":"/home/u/proj","status":null,
              "machine":"local","space":"local/dir:/home/u/proj","agent":null}],
    "handover":null,"frontend":{"name":"vscode","focus":null,"space":null}}
<- {"type":"event","event":"snapshot.invalidated"}   // 重新要 snapshot
<- {"type":"event","event":"notify","pane":"t2","status":"blocked","label":"claude"}
-> {"id":3,"type":"focus","pane":"t1"}
<- {"id":3,"type":"ok","verb":"focus","pane":"t1"}
```

Space 的推導跟 TUI 完全一樣（machine + repo / 精確 dir /
legacy name）。`agent` 除非偵測真的知道 agent kind，或 hc
回報有 live reach lease 進到該 pane（`reach`：
`reading`/`co-working`，`reach_actor`：伸進來的 pane），否則
是 `null`；不知道就保持 `null`，永遠不猜。Commands（refs
#626）：`focus` 和 `space` 切換是 per-frontend（每個連線有
自己的 focus/space，在它自己的 snapshot 回覆裡以 `frontend`
回報）；`ask` 把 `[ask · <frontend> · <space> · human] <text>`
送到指定 pane 或該 space 的 master agent（沒有已知 agent 就
誠實回 error）；`send` 送 `text`/`file`/`selection` payload
（file 是路徑參照，server 永遠不讀檔案內容）；`handover`
request/release 是跨 frontend 的 one writer——send 到別人
handover 中的 pane 會回 error 並指名 owner，ask 永遠不被擋，
斷線自動 release；`open-terminal` 透過 hc 開一個真的
terminal。**UniView** 是 universal view 的公開名稱：mod view 定義一次，
每個 face 都能渲染 — TUI、web、desktop HUD、Android、VS Code、
roam — face 無法顯示的 node 誠實 degrade。`UiNode` 保留為
internal protocol type 名稱（ours；不破壞 upstream compat）。
從 TUI/desktop 到 universal mod：一棵 declarative tree，多個 faces。

**UniView v1 support matrix**（ours，refs #840/#853）：UniView 只承載
human + AI 一起工作需要的 components — needs-you、approve/choose、
ask、status/badge、switch、progress/step strip、link to detail —
不承載 detail info；detail 屬於 web pages/reports/mod pages，
UniView 承載 decision + link。同一個 QuickJS mod 在每個支援的 face
上不用 recompile 就能跑；不支援的 component 以 named unavailable +
detail link 誠實 degrade，永不假裝。從產品裡 review：
`herdr-rtui uniview`（可讀 table，`--ascii`/`--width <cols>`，尊重
settings `"icons": "ascii"`）、`herdr-rtui uniview --json`
（agents/scripts，schema `herdr-rtui/uniview-matrix` version 1）、
`herdr-rtui uniview --live`（問 daemon，永不 spawn；沒有 daemon，
或尚無 face capability declarations，都具名說明，static locked
table 照樣顯示，exit 0），或 web dashboard `/uniview/` page
（相同 token auth）。Code 裡一份 source data
（`crates/herdr-rtui/src/uniview.rs`）同時餵 command、web page 與
這張表；anti-drift test 會在不一致時 fail。Android 欄是 locked v1
target，未驗證 — Android face UI 尚未落地，不是已存在的 UI。
Daemon protocol 尚無 face capability declarations；`--live` 會具名
每個缺 declaration 的 face，在該 protocol slice 落地前 drift 是
not assessed（不是 none）。

<!-- uniview-matrix:begin generated from crates/herdr-rtui/src/uniview.rs (refs #853); do not hand-edit -->

| Component | TUI | Web | HUD | Android | VS Code | Guest |
|---|---|---|---|---|---|---|
| **Core - every face** | | | | | | |
| text / heading / badge (`text-heading-badge`) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| status (`status`) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| button / action (`button-action`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| switch (`switch`) | ✓ | ✓ | ~ | ✓ | ✓ | ~ |
| link to detail (`link`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| progress / step strip (`progress-step-strip`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| needs-you card (`needs-you`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| **Input - most faces** | | | | | | |
| ask / input (`ask-input`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| textarea (`textarea`) | ✓ | ✓ | — | ✓ | ✓ | ✓ |
| choose / picker (`choose-picker`) | ✓ | ✓ | — | ✓ | ✓ | ✓ |
| **Layout - simple only** | | | | | | |
| group / row / column (`group-row-column`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| short list (`short-list`) | ✓ | ✓ | ~ | ✓ | ✓ | ✓ |
| **Face capability - not core UniView** | | | | | | |
| canvas / flowchart full (`canvas-flowchart-full`) | ✓ | ✓ | — | ~ | ~ | ~ |
| image / svg (`image-svg`) | ~ | ✓ | — | ✓ | ✓ | ~ |
| pty pane (`pty-pane`) | ✓ | ~ | — | ~ | ~ | ~ |
| panel.html (`panel-html`) | — | ✓ | — | ~ | ✓ | — |

`✓` native · `~` reduced · `—` named unavailable + detail link. HUD ask/input is ✎ editor only. Android: v1 target, unverified — Android face UI not landed. In `--json`, `verified: true` means a renderer/code path exists for that face in this build, not real-device verification (HUD/VS Code/guest rows still need real-device checks); `verified: false` means target only, no face UI yet.

<!-- uniview-matrix:end -->

Universal mods（refs #673）：snapshot
`mods[]` 列出每個 bundled/installed mod，含
`label`/`icon`/`ascii`、`badge`（只有壞掉/缺失時是 `"!"`，
否則 `null`；backend panel instance 跑起來後顯示它的 live
`setBadge`）、`state`（source、`pinned`、`pinned-active`、
`dir-triggered`、`panel`）、`commands`（可開時
`["open","panel"]`）；`{"type":"mod","action":"open","mod":"<name>"}`
在新的 hc pane 裡跑 rtui `--mod` 開它。Declarative panel
（slice B1+B2）：`{"action":"panel"}` 回傳 mod 自己的 render
tree——就是 TUI dock 畫成 cells 的同一個 tree——以
text/button/input/image/group/canvas rows 形式由一個所有 frontend
共用的 backend instance 提供，
`{"action":"panel-action","button":"<button>"}` 點擊它、
`{"action":"panel-input","input":"<id>","value":"…"}` 送出欄位
（`panel.changed` 廣播）。Panel mod 會收到 live hc data
（terminals/agents/files——與 TUI dock 相同的 `HerdrData`；
headless 沒有全域 selection，workdir 跟第一個 pane 並標明
來源），並在背景 tick（panel 運行時 250 ms、沒有 panel 時
零 idle 成本），只在 tree/badge 真的改變時 push
`panel.changed`——時鐘與 data board 不用點擊也保持 live
（refs #686 slice 0）。Async host requests
（`herdr.hc`/`exec`/`llmComplete`/`worktree`/`bundle`）
在 panel 裡跑與 TUI dock 相同的 bounded dispatcher +
executors——typed hc allowlist、argv-only exec（不用
shell）、llm key 只用 `api_key_env` 名稱（永不進 mod
JS/wire）、worktree allowlist、相同 timeout/cap、每 mod
in-flight 上限 4——結果在 backend deliver 後以
`panel.changed` push 新 tree；沒有 live hc 時指名拒絕
（refs #686 async slice）。
Project mods（refs #686）：由 live pane cwd
發現的 `.herdr-mods/` 加入 `mods[]`，帶 `source:"project"`、
`trust`（trusted/untrusted/denied/changed）與 `dir`；只有 trusted
才有 commands，trust 前不給 entry path，每個 mod verb 都重新驗證
hash+trust，trust 決定仍在 TUI（frontend 不跳 prompt）。Image 以有上限的 data URI 傳送
（svg 已消毒、raster 以 magic bytes 判型；過大/未知格式
誠實標 `unsupported`）。Canvas shape 以驗證過的形式傳送
（512 shapes / 8192 points 上限，超過誠實標 `unsupported`
並寫明數量；paint-clock/example-canvas/gameboy 在 webview
以 inline SVG 呈現，refs #686）。`pty_pane` 以 read-only
text snapshot 傳送（tail 行數有上限、escape 已剝除、
headless 只 read-poll 開著的 panel 顯示的 terminal；
panel 裡不能打字——開 terminal 本身）。Mod 可宣告
`panel.html`（sidecar `herdr.universal.json`、mod.json
`universal`、或 legacy `"panel": "panel.html"`）：backend
在 panel open 時 serve 一次（`panel_html {html,label,hash}`，
只限 mod dir 內、256 KiB 上限、project trust gate；被拒
html fallback 到 declarative tree 並具名拒絕原因），
extension 在 sandboxed iframe 渲染並 push snapshot 進去、
tick 不重建；沒有 declarative fallback = Partial
(webview-only) label（refs #770；desktop VS Code GUI /
Android WebView / herdr-app GUI UNVERIFIED）。每個 mod 也帶
static universal verdict（refs #772）：只 scan source、
不執行 mod code、labelled static、上限 Compatible
（永遠不是 Full）、reasons 具名——TUI picker 與
`--list-mods` 顯示 `uni:Compatible`/`uni:Partial`/`uni:—`，
`--install-mod` review（validation 執行 candidate 之前）
與 `--check` 顯示 verdict + reasons，headless `mods[]`
帶 `verdict {rtui,webview,universal,scope:"static",reasons}`，
VS Code Mods tree description/tooltip 也顯示。panel.html
無 declarative fallback 時 webview/universal 上限
Partial；manifest 壞掉或 entry 缺失 = 無 verdict + error
具名；project mod 在 trust 之前以 static read 計算，
trust 排前面且仍 gate 執行。未知
mod/command/button/input 回 error。VS Code extension 以 Mods view + panel webview 呈現；
client 裡沒有 mod 邏輯。試 `mods/example-panel`。回覆是 `{"type":"ok","verb":...}` 或指名的
`{"type":"error",...}`；未知欄位會被忽略，未知 verb 回
error，malformed JSON 回 error 但不關連線。完整參考：user
guide 的 Headless protocol。Windows named pipe 和
任何遠端暴露都是之後的事、UNVERIFIED；這個 socket 不是
網路服務。對著跑著的 hc 試：一個 terminal 跑
`herdr-rtui --headless`，另一個跑
`python3 scripts/headless-test-client.py`。

## 分享一個 pane（refs #472）

Linux archive 內建的 hc 就是我們的 fork
（[jshawnwang/herdr-core](https://github.com/jshawnwang/herdr-core)，
per-commit pin），分享與 Tailscale machine route 開箱可用；
macOS 內建 official core（fork 尚無 macOS build），這些功能
需要自己裝 fork `hc`。自己裝的 `hc`/`herdr-core` 在 `PATH`
上永遠優先於內建的。

把一個 pane 分享給一位 guest，由 hc（fork）在伺服器端強制，
不是只藏 UI：`≡` 選單 → **share pane** — mode
`view|pointer`、ttl `15m|1h|8h`（預設 1h）、route
`local|LAN|tailnet`、guest label。結果 dialog 並排顯示 QR 和
完整 invite link 文字（自動換行、永不截斷；窄 terminal
改上下排、link 在前，`j`/`k`/滾輪捲動），只顯示一次 —
`c` 或點擊複製完整 invite；它是 secret，請私下傳。
合併頂列（split 時 pane 標題）顯示
`↗ guest·mode·remaining`；`≡` → **shares (n)** 列出 live
shares（`x` revoke — guest 立即被切斷、`e` 在到期前 extend
1h、`p` host pointer opt-in，預設關；
`"share_host_pointer": true` 啟動即開）。到期的 share 永遠
失效，請重新建立。

Join：`≡` → **join shared pane**，貼上 invite。LAN invite
（`hc-share://…`）把憑證 fingerprint 釘在 invite 裡 — TLS
handshake 時先驗證，之後才送 token。Guest 看到 banner
（`👁 mode · pane · countdown`）、letterbox 的 host grid，
以及 pointer mode 才有的彩色 pointer presence（cursor+label、
點擊 ping、拖曳 highlight）；view mode 不送任何東西。
Guest 打字/貼上永遠不會送進 host 程式。Local invite
（`hc-share-local://…`）在同一台機器可用。Tailnet route（refs #600）把本機 system Tailscale 的 `100.x` 位址寫進 invite（相同 transport/policy；embedded tsnet 是之後的 opt-in provider）；Tailscale 未啟動時 create 會誠實拒絕，不會發 LAN invite 冒充。UNVERIFIED：真實第二台裝置/LAN/tailnet、Android guest。

疑難排解（refs #483）：分享需要 fork hc。若連到的 hc server
是舊版/official build，rtui 會在 create/list/revoke/extend
前先檢查 `hello` features，誠實提示而不是丟
`unknown method`：在 herdr-rtui 旁執行
`./herdr-core server restart` 遷移（terminal 由 holder
保持運行），再用 `./herdr-core share ls` 驗證後重新分享。

## 分享一個 tab/layout（refs #735）

Layout tab 分享已進 dev build（尚未正式 release）。Headless daemon 主持
一個共享 tab（layout tree：split、stack、float）；guest 以
Viewer（只能 point）或 Participant（refs #832）在 rtui
加入：mark pane 點、`?ask` 自己的 bound agent（永不送
owner；owner 無法讀或回答）、invoke declared mod actions
（daemon 先以 descriptor role/effect/confirm 檢查，再 host
QuickJS dispatch）。打字永遠不送到 host pane；Editor
HANDOVER 與 desktop access 為後續 slice，目前具名拒絕。

Host：`herdr-rtui --tab-share-daemon`（owner 與 guest socket
分開；`--tab-share-listen <addr>` 另外以 TLS 1.3 服務
LAN/tailnet guest——只接受 private/tailnet/loopback，拒絕
public，invite 釘住憑證 fingerprint）。Guest token 只顯示
一次、hash-only 儲存、預設 1 小時、可個別 revoke；具名
成員 invite 可要求 host accept 後才給 snapshot。包含的 mod
以 footer 文字 relay declarative panel；private mod 預設
排除，host 明確包含時會警告；mod code 永不在 guest 端執行。

Guest：`herdr-rtui --join-tab-file <invite-file> --watch`
（或 `--join-tab-env <var>`；token 不上 argv）。`q`/`Esc`
離開，滑鼠移動是 pointer，斷線時標示 stale。Participant
按鍵：`?` private ?ask draft（Enter 前只在本機）、`m`/click
mark、`M` 清除 marks、`1`-`9` declared mod actions
（confirm 先問 y/n）。Revoke/expiry 清除 guest cache 並
顯示 access-ended。Mod panel 以 declarative UiNode tree
relay（stable node id、semantic tone、action descriptor
`{id,label,role,effect,confirm}`）；canvas/pty/image/
flowchart/input 在 text-grid face 具名降級。Guest view
目前是字元 grid——styled grid/cursor 與完整 panel tree
渲染是後續 slice。

UNVERIFIED：真實第二台裝置 LAN/tailnet、Android guest、
Windows daemon、browser guest、idle CPU 與 4 pane × 5 guest
量測。分享只存在記憶體，daemon 重啟即結束。
UNVERIFIED：真實機器上 old-official -> fork
`server restart` 遷移。

## 版面結構（Layout）

```
crates/ratatui-shell/   declarative UiNode tree -> Ratatui cells,
                        QuickJS mod loader (quickjs-jit + stdlib, same revs as herdr-app), hot reload
crates/herdr-rtui/      the binary: sidebar + terminal + optional mod dock,
                        hc socket adapter with demo fallback
crates/convert-mod/     herdr-app mod -> ratatui-shell mod converter
                        + supported/converted/approximated/not-supported report
mods/example/mod.js     real-JS example mod (import style)
mods/example-imports/   relative-import example (mod.js + helper.js)
mods/example-async/     async mod: clock + counter (render function
                        + setInterval)
mods/example-json/      JSON-tree mod (no-JS-engine builds)
mods/example-compat/    herdr-app-style mod (View class, fluent
                        gpui chains) running via the compat layer
mods/example-convert/   converter fixture (mixed supported /
                        approximated / not-supported APIs)
mods/legacy-hotkeys/    legacy herdr prefix hotkeys as a mod
config.example.json     example settings.json (herdr-app format
                        + rtui keys)
keys.example.json       example keys.json (herdr-app format)
.github/workflows/test.yml  CI: build + unit tests + --check smoke,
                        both default and --no-default-features
.github/workflows/snapshot.yml  CI: --snapshot text frame +
                        asciinema recording of the TUI, uploaded
                        as the herdr-rtui-snapshot artifact
```

## 建置與執行

需要 Rust 工具鏈；預設建置還需要 C 編譯器（gcc/clang），
因為 rquickjs 會編譯 QuickJS。

```sh
cargo run -p herdr-rtui              # TUI: COMMAND 啟動, i/Enter TYPE, Ctrl+B q quit
cargo run -p herdr-rtui -- --check   # no TTY: probe hc, load mod, print tree
cargo run -p herdr-rtui -- --snapshot --demo  # one frame as plain text
cargo run -p herdr-rtui -- --demo    # force demo sidebar data
cargo run -p herdr-rtui -- --mod mods/example-json/mod.js
cargo run -p herdr-rtui -- --mod mods/example-imports/mod.js
cargo run -p herdr-rtui -- --mod mods/example-async/mod.js
cargo run -p herdr-rtui -- --mod mods/example-compat/mod.js
cargo run -p convert-mod -- mods/example-convert/input.js -o /tmp/converted.js
cargo run -p herdr-rtui -- --mod mods/legacy-hotkeys/mod.js  # ctrl+b prefix keys
cargo test
```

### 透過 npm 安裝（最簡單）

套件已發布在 npm 上：下載對應平台的預先編譯 binary，並以 SHA-256 驗證。

真實終端機需要 **herdr-core（`hc`）**——herdr-rtui 是
herdr-core 的前端。Linux/macOS 封存檔與 npm 安裝會在
herdr-rtui 旁附帶固定版本的 herdr-core，直接執行即可自動
啟動 `hc` + shell。Linux 附帶的是我們的 fork
（[jshawnwang/herdr-core](https://github.com/jshawnwang/herdr-core)，
per-commit pin），pane 分享、Tailscale machine route 開箱
可用；macOS 附帶 official core（fork 尚無 macOS build），
這些功能在 macOS 需要自己裝 fork `hc`。使用者自己裝在
`PATH` 上的 `hc`/`herdr-core` 仍優先於附帶的。不要加 `--demo`——那會強制假的
demo 資料。

```sh
npm install -g herdr-rtui
herdr-rtui                  # 真實模式：自動啟動附帶的 hc
herdr-rtui --check          # 診斷：找得到 hc 嗎？socket？下一步？
herdr-rtui --debug          # 完整的 hc discovery/auto-launch trace
npx herdr-rtui --demo       # 僅預覽：假資料（標示 demo），不需要 hc
```

npm 支援：Linux x86_64（glibc；musl/Alpine/舊 glibc：
`HERDR_RTUI_TARGET=x86_64-unknown-linux-musl npm install -g herdr-rtui`）、
macOS Apple Silicon + Intel、Windows x86_64。`convert-mod` 也會一併
安裝。用 `npm update -g herdr-rtui` 更新、
`npm uninstall -g herdr-rtui` 移除。Termux/Android 不經 npm——
請看下方的封存檔／原生選項。

### 下載

預先編譯封存檔在
[releases 頁面](https://github.com/jshawnwang/herdr-rtui/releases)
（每個都包含 `herdr-rtui`、`convert-mod`、README、CHANGELOG
與 `mods/`；用 `SHA256SUMS.txt` 驗證）：

| 平台 | 封存檔 |
| --- | --- |
| Linux x86_64（glibc） | `herdr-rtui-<tag>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux x86_64（musl，靜態） | `herdr-rtui-<tag>-x86_64-unknown-linux-musl.tar.gz` |
| macOS Apple Silicon | `herdr-rtui-<tag>-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `herdr-rtui-<tag>-x86_64-apple-darwin.tar.gz` |
| Windows x86_64 | `herdr-rtui-<tag>-x86_64-pc-windows-msvc.zip` 或 `herdr-rtui-<tag>-x86_64-pc-windows-msvc.tar.gz`（內容相同，擇一即可） |
| Android arm64（Termux） | `herdr-rtui-<tag>-aarch64-linux-android.tar.gz` |
| VS Code extension | `herdr-rtui-<version>.vsix`（版本與 release 一致；`code --install-extension`） |

Dev 建置（Linux x86_64 glibc desktop 預設，GLIBC ≤2.28、
內建 desktop feature + HUD 自動開啟，refs #839；每次合併到
`main` 自動重建，滾動式 `dev` prerelease——不是正式版，不需
登入 GitHub）。aarch64 musl（try page）與 Windows dev 資產一併
提供；Android 維持 musl、desktop feature 關閉、無 dev APK：

```sh
wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz
wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/herdr-rtui-0.2.16.vsix
wget https://github.com/jshawnwang/herdr-rtui/releases/download/dev/SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt
tar xzf herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz
./herdr-rtui-v*/herdr-rtui --version   # 例如 herdr-rtui 0.2.16-prNNN-MMDDHHMM
```

版本排序為 `0.2.16` > `0.2.16-prNNN` > `0.2.15`：連字號使 dev
版本戳記成為下一個 patch（`0.2.16`）的 semver prerelease，因此它
排在上一個正式版（`0.2.15`）之後、`0.2.16` 本身之前。波浪號
（`0.2.16~prNNN`）是 Debian 式的排序，不是 semver；點號形式則會
排在 `0.2.15` 之後，因此兩者都不採用。

平台說明，誠實版：macOS 透過與 Linux 相同的 Unix socket 與
`hc` 通訊。Windows 封裝 fork herdr-core.exe + ConPTY（refs #677），
並透過 `hc connect` stdio（hc 自己撥 named pipe） `\\.\pipe\herdr-core-<user>-<session>.sock`
與它通訊——RPC、events、attach 與 auto-launch
（`herdr-core.exe server start` + 第一個 shell）都包含
（refs #719），並以封裝的 core 做 CI smoke。真實 Windows
裝置運行仍 UNVERIFIED；在該證據出現前，Windows 即時模式
在真實硬體上仍屬未證明——mods、設定與 converter 都能用。Windows 的設定
家目錄是 `%USERPROFILE%\.config\herdr-app` / `herdr-rtui`，
與 herdr-app 在每個 OS 上的 `~/.config` 版面一致。
Termux（Android arm64）是 Unix，所以設定家目錄、mods、
滑鼠／觸控點擊與 `hc` Unix socket 都以相同方式運作；
Android 封存檔以 NDK 交叉編譯（bionic，API 24+），自 v0.2.0
起提供。預先編譯的 Termux 封存檔是無 QuickJS（JSON-mod）
版本；要完整 JS mods，請改在 Termux 內原生建置（封存檔在
你的裝置上跑不起來時也是備案）：

```sh
pkg install git
git clone https://github.com/jshawnwang/herdr-rtui
cd herdr-rtui
sh scripts/install-termux.sh   # pkg rust+clang, build, install to $PREFIX/bin
herdr-rtui --demo
```

手機小螢幕：在 `~/.config/herdr-rtui/settings.json` 設定
`"sidebar_width": 16`（預設 17）與 `"border_style": "none"`
可以多一點空間。觸控、OSC 52 複製、透過 SSH 連到 `hc`，
請看使用者指南的 Termux 章節。

免編譯器／最小建置（只有 JSON-tree mods）：

```sh
cargo build --no-default-features -p herdr-rtui
./target/debug/herdr-rtui --check --mod mods/example-json/mod.js
```

TUI 運行時編輯 mod 檔案——存檔即熱重載（每 250 ms tick
輪詢 mtime；mod import 的檔案也會被監視；出錯時保留最後
一個好的 tree，狀態列顯示重載次數／最後錯誤）。

### 在無頭／無 GPU 的機器上

- 只畫字元格，所以不需要 GPU / Mesa / Vulkan / 字型堆疊。
- 相依套件刻意輕量：ratatui、crossterm、serde/serde_json、
  rquickjs（可選）。Edition 2021。
- 若 C 編譯器不方便，先用 `--no-default-features` 與
  JSON-tree mods，等 QuickJS 值得再說。
- 第一次執行：`./target/debug/herdr-rtui --check`——若 hc
  正在運行，應顯示 `hc connected (<socket>)` 並列出真實
  終端機；若顯示 `demo data (...)`，原因寫在括號裡。

## Mods

一個 mod 是真正 ES module，預設匯出一個 tree——或是
render function，供 async／有狀態的 mods 使用（見下方
Async mods）。Import 風格，herdr-app 式：

```js
import { terminals, machines, source, live } from "herdr";
import { v_flex, text, table, button } from "ratatui-shell";
import { helper } from "./helper.js"; // relative to the mod file

const rows = terminals().map(t => [t.label, t.detail]);
export default v_flex([
  text(live() ? "live" : "demo: " + source()),
  table([["terminal", "detail"], ...rows]),
  button("Refresh", "refresh"),
], { gap: 1 });
```

Host 提供的虛擬模組：

- `"herdr"` —— `terminals` / `machines` / `source` / `live` /
  `selected` / `focused` named exports，外加一個包含相同內容的
  default export 物件。它們讀取 host 目前的 herdr-core
  snapshot，在載入、熱重載、選取／聚焦變更、輸出輪詢與
  refresh（按 `r` 或點擊 `refresh` 按鈕）時更新：
  `terminals()` 回傳 `[{label, detail, address, output}, ...]`
  （`output` = 最近的輸出列），`selected()` 是側邊欄選取的
  終端機位址，`focused()` 表示其 pane 是否有鍵盤焦點，
  `source()` 是字串，`live()` 表示資料是即時的還是清楚
  標示的 demo。Static-tree mods 在 refresh 時以全新的
  QuickJS runtime 重新求值，所以 tree 不會快取到過期
  snapshot；render-function mods 保留 runtime（狀態／
  計時器），只看到新 snapshot。
- `"ratatui-shell"` —— builders（`v_flex`、`h_flex`、`div`、
  `text`、`paragraph`、`button`、`list`、`table`、`pty_pane`、
  `canvas`、`flowchart`）作為 named exports，外加一個包含全部的 default
export 物件。
- `"gpui-kit"`、`"gpui-base"` 與 `"gpui"` —— herdr-app 相容
  別名：fluent builders、`View`、`cx`、gpui-base 元件
  （`Button.new(id)`、`TextView`、…）。見相容章節。

相對 imports（`./helper.js`、`../shared.js`）從 import
檔案的目錄解析；只載入 `.js` / `.mjs` 檔案（無副檔名的
specifier 先試 `.js`，再試 `.mjs`）。被 import 的檔案會被
監視，所以編輯 helper 會熱重載 mod。其他 bare specifier
是載入錯誤並會指出模組名稱；未知模組、缺檔案與語法錯誤
都保留最後一個好的 tree，並顯示在狀態列／`--check` 輸出。
相對 import 範例見 `mods/example-imports/`。

向下相容：builder globals 與 `herdr` global 仍會注入，
所以 import 之前的 mods 繼續能用；default export 為純
JSON 物件也可以——該 JSON-tree 形式是
`--no-default-features` 建置唯一支援的形式，在那裡
imports 會報告需要 quickjs feature。按鈕在渲染時記錄
hitboxes；點擊會派發其 `on_click` 動作——host 處理
`refresh`、`close`（只關閉這個 mod，程式繼續執行）、`quit`
與 `report_issue`（複製並開啟預填好的 issue URL），mod 註冊的
fluent `.on_click(fn)` handlers 以 `(event, cx)` 執行
（`cx.close()` 關閉 mod、`cx.quit()` 結束 TUI，兩者皆
gesture-bound），鍵盤 `r`/`q` 繼續能用。內建 mod 按鈕寫
`Close` 而非 Quit——`Ctrl+B q` 才是結束程式。

節點：`v_flex`、`h_flex`、`div`、`text`、`paragraph`、
`button`、`list`、`table`、`pty_pane`、`canvas`、`flowchart`。
`gap`/`padding` 是格（cells），不是像素。未知節點類型
渲染為可見的 placeholder，而不是當機。
`flowchart(nodes, edges)` 是 rtui extension（refs #690）：
宣告式 nodes（`{id, label, summary, status, decision,
monitor, selected, action}`）+ edges（`{from, to, label}`），
host 以分層 terminal-cell 方框 + 正交邊線繪製——不需
graphics protocol，點方框派發其 action，viewport 捲動/平移
讓選取的 node 保持可見（寬層平移，永不重疊）。滑鼠平移由
host 負責（refs #774）：拖曳雙軸平移（從方框拖曳也平移，
1 格內放開仍是點擊）、wheel 捲動、Shift+wheel 橫向平移、
雙擊空白處回到選取 node、平移夾在圖邊界內，選取移到手動
視圖外時自動跟隨。任何 node 也可指定 `wheel_up`/
`wheel_down` mod action，接收其區域內的 wheel（例如 step
清單自行捲動）。
`canvas(shapes, {height})` 是 rtui extension（不是
herdr-app API）：line/circle/rect/points、normalized
0..1 座標（y 向下）、per-shape `fg`；
見 `mods/example-canvas/`。GPUI `PathBuilder` + `paint_path`
（herdr-app 向量繪圖）會自動路由到同一個 canvas：
uniform-scale letterbox、fill + stroke、漸層降級為
第一個顏色；convert-mod 會報告這些限制；見
`mods/example-paint/` 與 `mods/paint-clock/`（kitty 終端機
真像素時鐘、其他終端機 braille fallback；herdr-app 安裝
未驗證——見其檔頭）。Canvas backend 是 auto（refs #513）：
外層終端機回應 kitty probe 時真像素，否則 braille，
兩種模式 cells 相同不跳版。怎麼選：`paint_path` 是方便的路
（upstream 形狀，herdr-app mods 不改就能搬）；`canvas()`
是漂亮的路（宣告式 per-shape 顏色、aspect-corrected 圓、
可預期的 height/title、在 cells 裡更細的控制）——想要
美觀/控制的新 hr-native mods 優先用 `canvas()`。

### gpui-shell 相容性（herdr-app mods）

以 herdr-app 風格寫的 mod 可以在這裡跑，在誠實的限制內。
已對照 herdrdev/herdr-app master 的 `api/herdr.d.ts`
（564 行）、`api/gpui-kit.d.ts`（gpui-shell 0.7.1 宣告，
約 22k 行：`div()`/`v_flex()`/`h_flex()` fluent
`NativeElement` chains、`.child(string)` 文字、抽象 `View`
含 `init(props, cx)` / `render(cx)`、`cx.notify()` /
`cx.spawn` / `cx.timer` / `cx.sleep`），以及一個隨附 mod
（`defaults/mods/toast/main.js`）驗證。見
`mods/example-compat/`：

```js
import { View, div } from "gpui-kit";
import { v_flex, Button } from "gpui-base";
import { agents, theme, platform } from "herdr";

export default class M extends View {
  init(props, cx) { this.clicks = 0; }
  render(cx) {
    const t = theme();
    return v_flex().p(16).gap(12).bg(t.background)
      .child(div().font_semibold().child("agents: " + agents().length))
      .child(Button.new("count").px(12).rounded(6)
        .hover((s) => s.bg(t.hover))
        .on_click((_e, cx) => { this.clicks++; cx.notify(); })
        .child("Count"));
  }
}
```

能用的：fluent chains（`.child` / `.children` / `.when` /
`.map`）、字串 children、`View` 子類別 default export
（實例化一次、`init` 一次、每次 re-render 呼叫
`render(cx)`）、`cx.notify()` re-render、`cx.spawn` /
`cx.timer` / `cx.sleep` 在 host tick 上、`.on_click(fn)`
由滑鼠點擊派發、gpui-base 元件近似（`Button`/`Link`/
`Checkbox`/`Switch`/`Tab` 作為按鈕、`Tabs` 作為一列、
`TextView` 作為段落）、gpui `list(id, count, get_key,
render)` eager 渲染、`image()`/`svg()` 作為精簡符號（◆/▦，永不顯示長路徑；Button 的文字子節點都會併入標籤）。

像素→格對應：gpui 的長度是像素，這裡是格——
`gap`/`p`/`px`/`pl`/`pr` 以約 8 px 一格對應（正長度至少
1），`py`/`pt`/`pb` 最多 1 列，tailwind 後綴（`gap_2` =
8 px）同理；`w`/`h`/`size` 變成 flex weights，`flex_1` 是
weight 3；`bg`/`text_color` hex 顏色套用到格；
`font_semibold` 以上與 `text_size` ≥ 16 是粗體，
`text_size` ≤ 11 與 light weights 是 dim；`border` 畫格
邊框盒。對齊（`items_*` / `justify_*`）、margins、
min/max sizes 被忽略。

未知 style 方法是回傳 element 的 no-ops（Proxy），所以
herdr-app mod 會降級而不是當機——hover、cursor、圓角、
陰影、絕對定位、mouse-move／key／scroll handlers 都在
那一類。那種沉默正是 `convert-mod` 存在的稽核理由（下方）。

`herdr` 相容對應：`agents()` 從 terminals 衍生（狀態從
snapshot 解析；pane/space/tab 合成），`spaces()` 是一個
合成 space、terminals 作為 tabs，`panes()` 從 terminals
衍生（記錄有 cwd 時用之，branch 為 null），`props()` 是
`{}`，`theme()` 是固定 rtui 調色盤、token 名稱相同，
`platform()` 回傳 `"rtui"` 讓 mod 可以分支，
`shared`/`setShared` 只有記憶體。要注意的差異：rtui
`focused()` 是 bool（pane 鍵盤焦點），herdr-app 的回傳
物件|null；`machines()` 項目同時帶 rtui（`label`/`detail`）
與 herdr-app（`name`/`layout`）欄位。檔案/git 存取是
唯讀且有界：`workdir()` / `files()` / `readFile()` /
`gitStatus()` / `gitDiff()` 操作選取終端機的工作目錄
（有標示的 process-cwd fallback；`--demo` 時 demo fixture），
路徑被守衛在 workdir/config homes 內，讀取上限 64 KiB——
見 `mods/files-diff/`。相容 `readTextFile` 透過同一守衛
解析。`herdr.home()` 回傳使用者的 home 目錄（upstream
形狀；無從得知時為 `"/"`）——live、demo、`--check`、
`--snapshot` 都回真值，因為它只是資訊、沒有副作用。
旁邊的 `herdr.username()`（rtui extension，refs #766；
upstream `api/herdr.d.ts` 只有 `home()`）從 OS 帳號資料庫
回傳裸帳號名稱——永遠不讀 `$USER`/`%USERNAME%` env、
無 Windows `DOMAIN\` 前綴——live、demo、`--check`、
`--snapshot`、headless `--run-mod` 都回真值；帳號不明時
為 `""`。
`herdr.hc(args[])` 是 upstream 形狀：跟 herdr-app 一樣
直接 exec 找到的 hc binary——cwd = home、30 秒、每串流
8 MiB（超過丟棄）、非零 exit 以 `code` resolve 在
`{code, stdout, stderr}` 裡，只在 hc 無法啟動或逾時才
reject；所有指令/flag 都透傳（`machine ls`、
`network status`、`label`、`--on`…）。`--check` 跟
upstream 一樣真的執行（那時 `herdr.checking()` 為 true）；
demo/`--snapshot` 清楚拒絕。型別化形式
`herdr.hc(method, params, {timeoutMs})` 保留為 rtui
extension——allowlist 只允許 `terminal.run` /
`terminal.wait` / `terminal.read` / `terminal.list`，有
per-method timeout 上限、256 KiB 結果上限與有界
dispatcher；demo/`--check`/`--snapshot` 與其他 method
清楚拒絕。Mod 是 trusted code、不是 sandbox——跟
upstream 一樣。
`herdr.run(name, args)` dispatch upstream 指令
（82 個中對應 37 個；表在 docs/mod-compat.zh-TW.md）：已知指令
的參數驗證跟 upstream 一樣同步 throw，dispatch 非同步
（任何 context、最多 16 個 pending），失敗以 status/toast
呈現——絕不假裝成功。不支援/未知指令誠實 toast。
`herdr.commands()` 列出支援子集；`run("refresh")` 是
rtui 擴充。指定目標的 `tab.close`/`pane.close`/`tab.select`/
`terminal.pin` 會解析目標 pane 所屬的分頁，找不到就誠實拒絕
——絕不誤動目前 active 的分頁；close 只關 view（terminal 繼續
跑，`terminal.kill` 才殺），pin 不切換分頁，`space.select` 用
id 跟用 index 一樣會離開 pin 分頁（refs #641）。
視覺近似：`.rounded*()` 畫 ╭╮╰╯ 邊框圓角（per-corner
變體；無邊框卡片不變、不發明邊框），`.opacity(x)` 將 fg
朝 bg/背景 blend、未知顏色用 dim fallback，並向下乘到子樹；
`.hover(|s| ...)` 擷取 style closure、pointer-over 時塗上
（最內層優先），`.cursor_pointer()` pointer-over 時塗 host
hover highlight（cells 無 OS cursor 形狀）。 Mod button 預設有 host click feedback（refs #571）：
hover 塗 selection highlight + underline，pressed 按住時反白、
click 成功後短暫 flash（`"motion": false` = 只有按住
highlight、無 flash），mod 標記的 active button
（`button(label, action, {active: true})`，或 fluent
`.selected(true)` / `.active(true)`）靜止時保持 accent
highlight——panel/toggle 狀態 host 永遠不從上次 click 猜。
`.active(|s| ...)` 像 `.hover(|s| ...)` 擷取自訂 pressed
style；disabled button 無 hover/pressed paint。Paint 只有
label 範圍的顏色、layout 永遠不移、keyboard 路徑不變。 無括號可點擊文字（refs #742，rtui
extension）：`button("dm", fn, {plain: true})` 或 fluent
`.plain()`（`div().child("dm").on_click(fn).plain()` 亦可，
順序不限；JSON `"plain": true`）只顯示 label——無 `[ ]`
chrome——靜止時 accent 色（mod `fg` 優先），hover/pressed/
active paint 與 click dispatch 相同，`h_flex` 中為 intrinsic
寬度，`dm · pair · details` 保持一行（分隔符
`text(" · ", {weight: 0})`）。預設 button 維持 `[ label ]` 不變。
`herdr.worktree(action, params, {timeoutMs})` 是同形狀的
worktree binding——只允許 `create` / `list` / `remove` /
`collect`，repo 由 host 從選取終端機的 cwd 衍生。
Agent 建的 helper 用 `params.name`：路徑
`<worktrees.directory>/<repo-slug>-<hash8>/agent/<name>`、
branch `agent/<name>`、provenance marker 放在 gitdir
（建立者決定壽命，refs #553；plain `git worktree add`
= 不明來源、當人建、永遠不自動移除）。舊的 job/worker
形式仍可用。COMMAND 裡 `/helper <name>` 會建立一個並
spawn helper agent（master 的程式、標籤 `helper-<name>`、
永遠不是 master）。移除有 guard：需確認（預設 `ask`）、
dirty 或未 collect 的 commit 會留著並警告、直到 collect
記錄 head、明確 force 可覆寫、刪 branch 只用
`git branch -d`、prune 只做 dry-run；collect 只回有上限
的摘要、永不回 patch 文字；demo/`--check`/`--snapshot`
時與 `hc` 一樣清楚拒絕。
`herdr.llmComplete(params, {timeoutMs})` 是 typed LLM
binding：只允許已設定的 provider/model（herdr-cm config
`~/.config/herdr-cm/config.toml`，強制 `models.allow`），
OpenAI-compatible / Anthropic / 明確設定的 `mock`，金鑰
經 `api_key_env` 留在 host 端（永不進 mod JS），host
budgets（calls/tokens/cost/concurrency），structured
`value` + usage/cost，demo/無金鑰清楚拒絕，非串流
（#222）。沒有通用 fetch：唯一的下載原語是 typed
`herdr.bundle(action, params, {timeoutMs})` host op（refs
#537，rtui 擴充——upstream 無對應，使用它的 mod 無法未修改
直接在 upstream 跑），讓 trusted mod 不靠外部 runtime、
也不靠 `curl`/`tar`/`sha256sum` 程式就能自我升級本機
bundle 目錄：`fetch`（僅 https，http 僅 loopback 供
測試/本機 mirror；size cap 預設 256 MiB、sha256 驗證、
proxy env（`HTTPS_PROXY`/`NO_PROXY`，loopback bypass）、
磁碟上 artifact 已符合時走 cache）、`sha256`、`extract`
（`tar.gz` path jail——absolute/`..`/link entries 拒絕、
保留 exec bits）、`read`/`write`（atomic）、
`stat`/`list`/`mkdir`/`copy`/`rename`/`remove`、`flip`
（staging → current、舊 current → previous、失敗還原）、
`swap`（rollback）與 `chmod`。所有路徑都相對於絕對路徑的
bundle `params.root` 並 jail 在其中（symlink 逃逸拒絕）；
未知 action/param 拒絕、失敗以
`herdr.bundle: <action>: ...` 命名、ops 全 process
serialise，demo/`--check`/`--snapshot` 拒絕且不碰網路或
磁碟。Components 來自 mod 自己的 config——沒有 hardcode。
Headless lifecycle：`herdr-rtui --run-mod <path> -- <args>`
（無 TTY/hc/demo）呼叫 `globalThis.herdrCliMain(args)`，
`herdr.bundle` + `herdr.exec` live（`herdr.hc`/worktree/
llmComplete 以 headless 名義拒絕）；印出回傳的
`{code, output}` 並以該 code exit（throw = 1、缺 entry
= 2），bundle launcher 不靠外部 runtime 就能做
doctor/upgrade/rollback/uninstall。
`herdr.exec(command, args?, {cwd?,
on?, timeout?})` 是上游形狀的程式執行 binding（#353）：
只用 argv（host 不做 shell interpolation）、繼承真實使用者
環境、resolve `{code, stdout, stderr, truncated}`（包含
非零 exit code），無法啟動時才 reject；預設 cwd 是選取
終端機的工作目錄，`timeout` 毫秒預設 30 秒、上限 clamp
600 秒（Unix 上殺整個 process group），輸出每 stream
上限 8 MiB、超過以 `truncated` 標示，stdin 關閉，最多
4 個同時執行。`options.on` 因未驗證而拒絕（#71）；
demo/`--check`/`--snapshot` 清楚拒絕且永不 spawn。
已安裝的 mod 是受信任的程式碼：`exec` 以你的環境與權限
執行，如同上游——只安裝你信任的 mod。`child_process`
仍不支援。`herdr.notify({title, body})` 不需手勢即可排隊，以狀態列
加 bell/OSC 9 顯示，並有 rate limit 與合併（每 2 秒 1 則）。
通用 `run` 仍被拒絕。其他沒有 rtui 等價物的 host
APIs——檔案選擇器、`writeTextFile`、`nextCommand`、
`watchFolder`、`terminalRows`——被呼叫時拋出清楚的
"not supported in herdr-rtui" 錯誤，永遠不默默假裝。

Mod overlays（#192，上游 `openOverlay` 語意）：mod 可以浮在
pane 上方——dialog（置中、變暗、Esc 關閉）、popup（在指標或
頂部、Esc／點旁邊關閉）、或 window（非 modal、拖標題列、
× 關閉、永不搶鍵盤）。在 `mod.json` 宣告 `place:"none"` +
`overlay:{kind,key,keep}`（braille-clock 是 kept window：
picker 或明確 `--mod` 以浮動視窗開啟、記住位置、下次啟動
重開），或在 click/hotkey handler 呼叫
`openOverlay({mod, kind, props})`——跟 `copyText` 一樣
gesture-bound（#121）；overlay mod 讀 `props()`（spec props +
`overlay` id），用 `closeOverlay(props().overlay)` 關閉自己。
尺寸是 px（約 8px/cell）或 ≤1 = frame 比例；小終端機會
clamp。Layout-block overlays 尚未支援，會清楚拋錯。

### convert-mod：稽核 herdr-app mod

```sh
cargo run -p convert-mod -- path/to/herdr-app-mod.js -o converted.js
cargo run -p convert-mod -- path/to/mod.js --json --report report.json
```

報告列出四組——**Supported**、**Converted**（gpui imports
改寫為 `"ratatui-shell"`）、**Approximated**（像素→格
styles、合成的 agents/spaces、…）與 **Not supported**——
每項發現附行號與建議替代（若有）。沒有東西被默默丟棄：
不支援的 chain links 被移除、不支援的 statements 被註解，
都標 `TODO(convert-mod)`，所以轉換後檔案仍能載入
（用 `--check` 檢查）。Exit code：`0` 無不支援、
`2` 有不支援發現、`1` usage/IO 錯誤。它是逐行 scanner
（imports、fluent method calls、已知的 `herdr`/`cx` 呼叫），
不是完整 JS parser——未知方法列為 not supported，因為
runtime 對它們是 no-op。試 `mods/example-convert/input.js`
（每組都有發現的 fixture；exit 2）或
`mods/example-compat/mod.js`。

用真東西測過：herdr-app `defaults/mods/` 隨附的全部 24 個
mods 都能在 rtui 載入並 snapshot，轉換後輸出也能載入——
矩陣、主要不支援 APIs 與畫廊／版面說明在
[docs/mod-compat.zh-TW.md](docs/mod-compat.zh-TW.md)（產生的清單 +
golden shipped mods）；2026-12-11 矩陣為歷史紀錄，見
[docs/compat-test-report.md](docs/compat-test-report.md)（英文）。

### Async mods

匯出 render *function* 而不是 tree，host 會讓 mod 的
QuickJS runtime 存活——模組狀態與計時器在 host refresh
後存續，計時器觸發、promise jobs 結算或 herdr 資料變更時
重新呼叫 `render()`：

```js
import { terminals } from "herdr";
import { v_flex, text, list } from "ratatui-shell";

let ticks = 0;
setInterval(() => { ticks++; }, 1000);

export default function render() {
  return v_flex([
    text("ticks: " + ticks),
    list(terminals().map(t => t.label)),
  ]);
}
```

`export function render() { ... }` 也可以，`render` 可以是
`async`。計時器由 host 驅動：`setTimeout` / `setInterval`
/ `clearTimeout` / `clearInterval`（額外 callback 引數會
傳遞），外加 `sleep(ms)` helper（global，也是
`"ratatui-shell"` export）。它們只在 TUI loop tick 時觸發
——loop 在下一個計時器 deadline 醒來，所以輸入、點擊與
PTY 輪詢不被阻塞。Promise/microtask jobs 在同一 tick
pump，所以 top-level `await sleep(100)`、計時器 callback
裡的 `await` 與 async `render` 都能用；mod 第一次結算前
顯示 `mod loading…` placeholder。時鐘 + 計數器範例見
`mods/example-async/`。

邊界，讓 mod 不能 hang 或淹沒 host：最多 64 個存活計時器、
`setInterval` 至少 clamp 到 50 ms、錯過的 interval beats
跳過（不 catch-up burst）、每 tick 最多 256 次計時器
觸發與 1000 個 promise jobs，且每個 JS entry（load /
tick / render）都有 interrupt 邊界——失控 callback 保留
最後一個好的 tree、在狀態列浮現，且 session 在熱重載前
不再被 re-enter。計時器或 render 錯誤也保留最後一個好的
tree；callback 拋錯的 interval 會被取消。熱重載永遠以
全新 runtime 開始，重置狀態與計時器。Static-tree mods
保留舊語意（refresh 時重新求值；它們設的計時器那時被
丟棄）——有狀態的東西請用 render function。`--check` /
`--snapshot` 求值一次、永遠不等計時器：render-function
mod 顯示第一次 render、還在等計時器的 mod 顯示 loading
placeholder、永遠無法結算的 top-level `await`（沒有
pending 計時器）是載入錯誤，不是 hang。仍然沒有 async
*host* APIs（沒有 fetch、mods 不能 async 呼叫 hc）——
只有計時器與 promises。

### PTY pane

`pty_pane()` 顯示側邊欄選取終端機的輸出；
`pty_pane("t1")` 與 `pty_pane({terminal: "t1", scroll: 5})`
（`scroll` = 從尾端往上幾行）釘住終端機／scrollback
offset。釘住的 pane 在選取其他終端機時仍會持續更新——host 約每秒
poll 每個顯示中 mod pane 指名的終端機；第一幀在第一次 poll
完成前可能顯示 `(no output yet)`。TUI 使用 modal 輸入（refs #525 slice 1）：
啟動在 **COMMAND**（pill `COMMAND · i or click pane to type`）；
`i` / Enter 或點 pane 裡面進入 **TYPE**（一般打字原封不動進到程式），
prefix 或點 pane 外面回到 COMMAND。Sidebar/picker/help/menu 都是
COMMAND，每個 pane 記住自己的模式，導航/關閉落在 COMMAND，
spawn/picker 落在 pane 時進 TYPE，rename 回到先前模式，
COMMAND 未知鍵只給提示、不漏進 pane。COMMAND 裡 `?` 問 agent
（`:` 空著，提示 `?ask`）、`/` 開 agent-action commands picker
（Agent 在前：`handover`；rtui：`split`/`name`/`help`；沒有
`/space`，delegate/review 未成真前省略）：`@` 開啟分組 picker
（Files/Agents/Spaces/Panes/Machines，模糊搜尋、Up/Down wrap、
Tab 補完/chip、Enter 執行選取或 chip、點擊/wheel、Esc 取消、
最多 8 列、無底線、回到先前模式）。Help：`/help`、`prefix+?`、menu。
`?ask` overlay 在 Enter 前顯示來源 → 目標（`?ask shell12 → ◆shell34·t9 · @ pick · Enter send`；沒有 agent：`?ask shell12 → no agent in this space`），送達文字只帶來源身分（`[ask · shell12·t4 · ~/proj · human] …`——接收的 agent 就是 dest），toast 顯示兩個 pane（`ask sent shell12 → shell34`）。Ask 送到 space master（選取的 agent，否則 space 內第一個
agent）或挑選的 `@agent`；沒有 agent 或未知 `@` 不送任何東西。Agent 偵測（refs #533）也會看 wrapper process 後面：pane 本機 process subtree 裡的已知 agent（descendant + cmdline，例如 shell/script/node/python 包住它）會以 label 識別，用於 ask 路由、`@` picker 與 HANDOVER pill；自訂名稱用 settings `"knownAgents": ["my-agent"]`。Plain shell 與未知 child 永遠不猜；remote pane 不掃描（pid 不是本機的）。
File chip 只是路徑參照。Pill 永遠是
`TYPE · <thing>`、`COMMAND · <thing>` 或 `HANDOVER · <agent>`。
`prefix+o`（或 `/handover`、menu）切換 HANDOVER：每個 pane 一個
writer，agent writer 可見，人類打字/貼上/program-mouse 被扣住、
永遠不注入，點裡面只看不搶，明確 `prefix+o` 交回 TYPE 人類
writer；ask 不是接管。延後：agent 接管請求/同意、secret prompt
自動交回、summary capture、跨機 hc 強制、lock。TYPE 裡
Tab/Shift-Tab/Up/Down 進到程式；Smart Esc：TYPE shell prompt Esc=COMMAND，vim/less/全螢幕/未知/ssh/巢狀/agent Esc 給程式，pill `TYPE · shell · Esc=COMMAND` 對 `TYPE · vim · Esc=vim`（限制：tcsh vi-mode、ssh shell、agent TUI 可能騙過偵測；不確定把 Esc 給程式）；COMMAND 裡 plain Tab 循環 focus。
`prefix+Tab`/`prefix+h/j/k/l`/`prefix+Esc` 在 COMMAND 移動 focus，
`prefix+Enter` 進入 TYPE，
`Ctrl+g` 切換 locked、prefix 停頓顯示 which-key、`prefix+z` zoom、`prefix+Shift+s` Stack all / Unstack 切換（見下），`prefix+f` 把聚焦的 split pane 浮成視窗蓋在 tiled area 上／落回原位（每分頁一個；siblings 填滿它的位置，拖標題列移動、拖角落縮放，rect 記在 `float_pane_rect`，`float_toggle` 可 remap；refs #667），`prefix+m` 開啟 mod picker
（bundled + installed mods，打字篩選，Enter 依 manifest `place`/`size` 開啟 mod 並 dock——預設右側分割；None 列或重選目前 mod 則關閉；有釘選 mod 時 `prefix+m` 改為切換第一個釘選 dock，選擇器在 `≡` 選單裡），
`prefix+L`（`prefix+shift+l`）循環切換 layout（六個 bundled
preset + rtui home 的 `layouts/*.json`，root look + 引用的
mod 依其 place dock——layout preset 是 `place: main`，填滿
main area；只限本次 session；`prefix+l` 仍是 focus-right，單獨
Ctrl+L 仍屬於程式），打字編輯行緩衝、Enter 送出行
（空草稿時單按 Enter 送出真正的 Enter 鍵——agent TUI 的
paste 防護吞掉送出 Enter、文字堆在同一行時的救援；
Ctrl+C 中斷程式，有選取時複製優先）、
Ctrl+B q（`prefix+q`）離開；單獨 q 不離開。點 pane 裡面進入 TYPE
（第一下點擊不會送進程式）；點外面（包括側邊欄列）是 COMMAND。側邊欄是階層結構——machine -> spaces -> 所有
pane（`▾ local` / `  ▾ herdr-rtui` / `    ◆ claude`；
摺疊列保留數量，agent 數 > 0 時再加 `◆n`，如 `▸ ~/proj (12) ◆2`，ascii `@2`），每行一個圖示，顏色負責
machine/space
身分與彙總狀態。側邊欄 pane 列只為 working/blocked 保留狀態
文字——live/idle/done/error/unknown 在側邊欄只有圖示+顏色
（pane 標題／狀態列仍有文字）——側邊欄預設寬 17 格（原 22；
已保存的 `sidebar_width` 仍優先，調整或移除它才用新預設）；
hc 沒有列出 machine 時會合成 local machine，
同名 space 在兩台 machine 上是兩個 space。只有 `▾`/`▸` 標記
負責摺疊（或在 Sidebar focus 按 `h`/`l`）——其列隱藏、數量
仍顯示、裡面有 pane 需要你時標記變琥珀色。點擊 space 名稱
進入該 space 的 stack（refs #556）：它的 live pane 變成標題
列、一個展開，只看不改版面、不保存任何東西——COMMAND 按
`~` 是目前 pane 所屬 space 的鍵盤入口（再按 `~` 離開，回到
原本的 tab + pane；TYPE 裡 `~` 仍是程式的鍵），
`Alt+↑`/`Alt+↓` 與 `prefix+j`/`k` 循環，點標題列展開它，
`cd`/spawn 進來就加入、`cd` 出去/關閉就離開，repo space 會
把所有 worktree pane 一起 stack，1 個 pane 的 space 不顯示
標題列，pane 很多時標題列上限半個高度並顯示 `+N more`，
`prefix+c` 在該 space 目錄 spawn 並以展開狀態加入；stack 中明確
split beside/below 會被拒絕（view-only——先按 `~` 離開，再在 tab
裡 split）。任何 tab 按壓（包含 active tab）、
`Alt+1..9`／`prefix+1..9`、`Alt+←`／`Alt+→`、menu／mod
開／關 tab、pin／flag 切換，都用同樣方式離開 stack
（refs #644）——失敗的 cycle 或超出範圍的按壓會保留
stack；即使 space 點擊是從 pin tab 開始，離開也回到
原本的 tab + pane。雙擊
space 名稱仍是改名；點空 bookmark 仍在該處 spawn。
`m` 切換 machine（`j`/`k` 選它的 pane、`Enter` 聚焦；
`Alt+Shift+1..9` 直接切），`f` 把其他 machine 摺疊來聚焦它。滑鼠滾輪在側邊欄
上可捲動過長的清單（標題顯示 `↑`/`↓`）；settings.json 的
`"space_fold": "accordion"` 只保持目前 space 展開（預設
`"manual"`；摺疊狀態只限本次 session，不保存）。
branch 列即門（refs #768）：hover 變鮮明並顯示 tooltip，
點按——或 `j`/`k` 移到 branch + `Enter`——以 view-only
方式 stack 該 worktree 的 pane（永不做 git checkout；
只有 `↳` 標記摺疊）。一般 idle pane 不占列：收合為
space/branch 列上的 `◆`/`○`/`!` 摘要計數（圖示單獨
出現 = 一個，2 以上才顯示數字；ascii `@`/`o`/`!`），
pane 列只在有消息時保留（working/blocked/error、read
error/unavailable、已改名、已選取），點計數原地展開
一般 pane（再點收合）。`"sidebar_idle_panes": "show"`
列出每一個 pane 列。
Alt 方向鍵依層級切換：`Alt+↓`/`Alt+↑` 循環 stacked pane、
`Alt+→`/`Alt+←` 循環 tab（pin 到 main）、
`Alt+Shift+↓`/`Alt+Shift+↑` 在目前 machine 內循環
space、`Alt+Shift+→`/`Alt+Shift+←` 循環 machine
（落在它的第一個 space；狀態列標明 `machine·space`）。
沒有可切換的對象——stack 關閉或只有 1 個 pane、1 個
tab、machine 內 1 個 space、1 台 machine——按鍵原樣
送到程式，shell 的 word-jump 等功能照常（狀態列會
標明，如 `Alt+Shift+↓ → program (1 space)`）。
`Alt+PgDn`/`Alt+PgUp` 不是內建鍵（有些終端機只送
ESC），原樣送到程式。八個都是 keys.json 可
remap/disable 的 action（`stack.next/prev`、`tab.next/prev`、
`space.next/prev`、`machine.next/prev`）；
`blocked.next/prev` 也可 remap。
詞彙：pane 是 machine 上的真實終端機；tab 是 pin（一個
pane）或 layout（多個 pane）；stack 是 layout tree 裡的 node（partial/multi-stack，refs #723）；main
是綠球旁的單 pane tab，跟隨 sidebar。Space = machine +
repo，自動推導（refs #553；git 外是 machine + exact
dir，refs #497）：root process（擁有 pane 的
shell/agent）在同一台 machine、同一個 git repo 裡任何
位置的 pane 是同一個 space — worktree 是裡面的
`↳ branch` group（ascii `>`），pane 在 group 下再縮一層，
一個 repo space 一個 master agent、每個 worktree 有
helper。第二個 clone 是不同 space，submodule 是自己的，
同一 repo 在另一台 machine 也是不同 space。在 prompt
`cd` 會移動 pane（進子目錄或 sibling worktree 仍在同一
space，group 跟著走；不需 shell 設定——hc 報告 root
process 的 cwd，tcsh/bash 相同）；前景子程式內部的 `cd`
不會移動它。Remote 或不明 git 狀態退回 exact dir，永遠
不猜。建立者決定 worktree 壽命：人建的留到你移除，
agent 建的是 helper sandbox（collect、乾淨就移除、
dirty/unpushed 就留著並警告），不明來源當人建、永遠不
自動刪除。側邊欄標籤是 fish 風格
（`~/p/h/src`：父目錄縮寫、最後一層完整、`~` 只用於本機
home）；hover 該列會在狀態提示顯示完整路徑。同一 machine
內的 space 依 dir 穩定字母排序，不因 focus 或 status
改變重排；摺疊的 space 保留數量，marker 帶裡面最差的
status 顏色。`prefix+n` 為目前 focus 的東西命名（只是顯示
標籤，identity 永遠不變，也不建立任何東西）：側邊欄 space
列（點它，或用 `s` 切換過去）改 space 標籤，依 machine+dir
存在設定 `space_names`，顯示時取代 fish 標籤（hover 仍顯示
完整路徑；清空名稱回到 fish 標籤）；pane focus 或側邊欄
pane 列改 pane 名（`rtui.name` hc label；清空即移除）。
`prefix+,` 改目前 space 的名，雙擊 space 列相同。
`prefix+Shift+N` 開啟命名選單（space / pane / tab 三列，
顯示目前名稱，方向鍵 + Enter，Esc 取消），是可探索的路徑，
包含 tab/layout 改名（隨 tab 持久化；main tab 保持錨定並保留名稱；把一般 tab 改名為 `main` 會被拒絕並顯示提示，flagged/pin tab 可用此名；`prefix+n` 在 Mod focus 與選到 machine 列時會明說）。
Bookmark dir（refs #497）：`prefix+Shift+B`（或選單）把目前
space 的 machine+dir 存入/移除設定 `bookmarks`，以星號標示；
空的 bookmark 保留為 space 列，點按/Enter 在該 dir 開 pane；
移除永遠不殺 pane；dir 已刪除或 machine 離線時顯示誠實的
unavailable 列，仍可移除。Tab/layout 跨重啟持久化（設定
`layout_tabs`：名稱、focus、stack、split tree、最後 active
標記；main 保持錨定並跟隨側邊欄）；重啟回到最後 active 分頁，
每個分頁保留保存的 layout tree（stack node、expanded pane、weights、unstack-restore tree）（`stack_default` 只用於
新分頁與 main），重複的 pin/旗標版面以第一個為準去重，第二個
普通 `main`、pin+旗標 hybrid、空 address 的 pin 會被拒絕並在
狀態列／`--check` 誠實告知，只在 `pinned_tabs` 的 pin 會合併
進來而非被忽略（refs #645）；消失的 pane——包括死掉的單 pane
分頁的 pane——是誠實的 unavailable slot，只能移除、永不取代，
死掉的 main 顯示 `main·unavailable`，永不冒充別的 pane。可證明已死的
leaf（machine 有回應、pane 不在清單）在啟動與 refresh 時會從 main 與
一般分頁自動清除——狀態列顯示 `pruned N unavailable`，持久化的 layout
寫入乾淨狀態——flagged layout 與 pin 保留誠實 slot，在側邊欄歸到所屬
layout 之下；`≡` 選單的 `?N unavailable · remove all` 一次清除所有
layout 的 slot，含 pin 分頁（不殺任何 pane，單獨的 unavailable pin 保留），stack 循環跳過
slot，machine 離線無法證明死亡，其 slot 保留（refs #754）。Close 語意：關 tab 殺未共享 pane，共享 pane
存活；滑鼠關 tab 在多 pane 或忙碌時先警告（列出 dies/survives，
Cancel 為預設），hotkey `prefix+Shift+X` 直接關；pane × 全域殺——關閉 focus 中的
pane 會落在同一 tab 的前一個 pane，數量減少，該 tab 不留 ghost title
（其他 layout 保留 unavailable slot）；remove-from-layout
與選單 remove-tab-only 保持 pane 運行；兩者都不移除 main anchor（在 main 的 tree 外按 `prefix+x`、或在 main 上用選單 remove-only，都會顯示 `main tab stays`）。Unavailable pane
（消失的 slot 或 attach 被拒）在選取/hover 時，側邊欄列右緣
顯示 `×`；該 `×`、選單「close pane」（對它永遠啟用）與
`prefix+x` 都只關/移除該 pane，永不關 tab——slot 從每個
layout 移除，live terminal 全域殺（refs #638）。`prefix+a` 將既有 pane（依 machine/dir）或新 pane 加入 layout — 已存在則 focus，每 layout 一次；`prefix+Shift+M` 將 focus pane 移到其他/新 tab，只移動。關閉非 active tab（它的 `×` 或關閉警告）不會移動你的位置：active tab、selection 與 focus 都不變。Move/drag 目標不含 pin tab（pin 只保留一個 pane；放到 pin 上會誠實拒絕），把 pinned pane 移出後 pin 仍可進入，move-to-new-tab 即使 flagged tab 共享該 pane 也會落在新 tab，移走最後一個 pane 不留空 tab（main/pin 保留）（refs #643）。拖側邊欄 pane 進 layout：邊緣 split、中心 swap、放到 tab 上移動；ghost 預覽顯示 zone，Esc/外面取消。沒有已知 dir 的 terminal（demo、舊
hc）保持舊分組（record space，否則 cwd 資料夾，否則
`main`），用相同按鍵改名。新 pane 在來源 pane 目前的 root dir 開啟。誠實的
限制：rtui 啟動（或重啟）時若前景子程式正在跑，pane 先依
啟動 dir 分組，直到 root shell 回到前景；root agent 在其
tool 子程式執行期間自己 `cd`，要等子程式結束才更新；真實
tcsh 與 remote machine 的 root cwd 尚未驗證（UNVERIFIED）。互動 shell 在前景時即使 pid 與 root 不同（subshell/wrapper）也算，`cd` 即時移動 pane；巢狀互動 shell 的 `cd` 也會移動，`sh -c`、script 與非 shell 子程序永遠不會。
從跨 machine 的 pane 建立新 pane 會留在該 machine：
`prefix+c`、split、新 tab、選單、側邊欄
machine 列 Enter，以及 `herdr.run` spawn 路徑都繼承來源
pane 的 machine（`hc run --on <machine>` 與其目前 root
dir；用該 machine 自己的 shell，絕不默默 fallback
到本機，失敗時狀態會指出 machine）。已用兩個真實 hc core
驗證（refs #461）；真實第二台實體 machine / ssh / Tailscale
路徑尚未驗證（UNVERIFIED）。
當 pane 被 blocked（需要你）時，狀態列上方會出現一列指出它
（`! 1 needs you: codex — Ctrl+j next · click`）；
`Ctrl+j` 跳到下一個 blocked pane（只在有人 blocked
時攔截，否則照常送到程式），點擊該列跳到下一個，pane 只在該列顯示時縮小一列。
空的或 unreachable 狀態同樣有一列下一步提示；平靜且正常時不佔
任何格子。狀態列提示用短式 `^B` prefix（`^B?` = `Ctrl+B ?`）。聚焦的分隔線以 space 身分色粗線（`┃`）發光。
滑鼠：在 pane、tab、space 或 mod dock 上按右鍵，會開啟該目標的 context menu（空白處／狀態列：不含 quit 的一般選單——quit 只在 `≡` 選單）。開啟或取消（Esc／點外面）不改變 selection、mode、focus 或版面；選了某一列才對被點的目標動作。程式在 TYPE 且要求 mouse reporting 時保留右鍵，此時 pane 選單改從它的 header 或側邊欄列開啟（COMMAND 時點 body 也可；TYPE 但程式未接管滑鼠時也可；Shift+右鍵在終端機有送出時保留本機，各終端機未驗證）。Locked、HANDOVER、guest sharing 與已開啟的 modal 優先——不會在它們上面開選單。點擊彩色 chrome 符號（見上）或 mod 按鈕；拖曳內部 pane 分隔線（包含 stack node 旁的分隔線）（hover 時亮起並有狀態提示、1 格抓取容差）即時調整相鄰兩個 pane，下限 8x4 並有提示——不偷 focus/typing，weights 隨 layout tab 保存，stack 旁的分隔線調整它的 slot（refs #723）；鍵盤調整仍是 slice 2（refs #300）。其他位置左拖選取文字時
限制在起始 pane 內（不會越過相鄰的分割 pane）、放開時透過 OSC 52 複製
（自動折行的長行複製回原本的單行，真正的換行保留）（狀態列顯示
`copied N chars`；Ctrl+C/y 重新複製選取、Esc 清除）。
一般拖曳限制在起始 pane；**Shift+拖曳**（按下時按住 Shift）
可刻意跨分割 pane 選取——複製只取 pane 內部文字，不含邊框／標題。
若你的終端機自行攔截 Shift+拖曳，則是終端機自己的原生選取
（含邊框），rtui 收不到那些事件。

它如何跟 hc 說話，誠實版：選取的即時終端機是
**attach** 的——framed `terminal.attach` 以 pane 內部
尺寸連接，原始 bytes 雙向傳輸，透過 VT grid
（`vt100` crate，MIT）渲染，游標是程式自己的。打字是
原始按鍵、像正常 shell：shell 歷史／補全、
`vim`／`less` 在它們的游標位置、Esc／`:q!`、Ctrl+C
中斷、resize 會傳播（RESIZE frames）、程式的滑鼠回報
會被轉發（Shift+拖曳保留本機選取）、程式未接管滑鼠時
滾輪捲動 scrollback，點擊狀態列切換焦點——即使外層
multiplexer 吃掉 prefix chord，也有看得見的離開
全螢幕程式路線。Attach 會以 pane 尺寸接管終端機 grid，
所以同一終端機的第二個檢視者共享該尺寸。
Attach 的 pane 支援 kitty 圖片（refs #456）：rtui 啟動時
先探測你的終端機，確認它支援 kitty 才回答程式的 kitty
query；圖片以 unicode placeholder cells 渲染，捲動／
resize／分割時像文字一樣裁切。限制誠實版：只有 attach
（選取中）的 pane——未選取的分割 pane 是輪詢、不顯示
圖片，attach 之前的圖片不會重播；你的終端機需要
kitty graphics **加** unicode placeholders（有些 kitty
終端機不宣告 placeholders，缺它時只顯示保留的空白列）；
只接受直接傳輸（`t=d`，檔案／shared-memory 會被拒絕），
sixel/iTerm2 尚未支援，程式自己送 placeholder placement
本 slice 不支援。settings 裡 `"pane_graphics": false`
可關閉。
Mod 的 `svg(path)` / `image(path)` 在 kitty 終端機也渲染
成真像素：`svg` 是繼承文字顏色的 icon mask，
`image("chart.svg")` 保留原色；版面一律保留上限 cells
（最多 32x6），glyph fallback（◆/▦）不會跳版。資產以
mod root 解析（`..`/絕對路徑拒絕、缺檔會顯示檔名），
外部 SVG 參照與 script 永不載入，`<text>` 標籤以系統
sans 字型渲染（host 只載入一次系統字型；機器上沒有
可用字型時 `<text>` 不會渲染，所以絕不能消失的標籤
請保留轉 path 或 mod `text()` fallback），PNG/JPEG `image()`
暫時維持 glyph。`"mod_graphics": false` 可關閉。Mod 的
`canvas()` / `paint_path` 形狀走同一條 kitty 路徑
（refs #513）：`"paint_graphics": "auto"`（預設；probe
有回應且 `mod_graphics` 開啟時真像素，否則 braille）、
`"kitty"`（probe 有回應就 canvas 真像素，即使
`mod_graphics: false`）、或 `"braille"`（canvas 永不用
kitty）。任何模式都不會把 placeholder 畫進沒回應 probe
的終端機；demo/snapshot/check 維持 braille。第一幀與
resize 後一幀是 braille（記錄 canvas rect），之後在
該 rect 真像素。
`terminal.read` 輪詢（只讀畫面，約每秒一次）仍供應
側邊欄／mod 資料、未選取的分割 pane 與 fallback：
demo 模式、attach 被拒／不可用（狀態列會說明原因）、
main-place mod 版面保留標示清楚的 draft 輸入列 +
`terminal.send` 行送出，並把大於 pane 的畫面裁切到
內容（#74）。Demo 模式下 pane 顯示清楚標示的模擬
輸出，送出的行 echo 進去，所以互動可以離線測試。

### 即時更新

當 hc socket 回應時，TUI 在自己的專用 plain-mode
connection 上保持背景 `events.subscribe {}` 訂閱——
文件記載的形狀：回覆是 snapshot（plain mode 下
`{seq, terminals, channel: null}`），且
"this connection now carries only notifications"
（`schema/README.md`，Events）。不需要 framed connection。
Notifications 是沒有 id 的 JSON-RPC：`event {seq, type,
terminal, data}`、每 15 秒 `heartbeat {seq}`、以及給落後
訂閱者的 `missed {seq, terminals}`。

在相關事實變更時（`created`、`lost`、`restarted`、
`keep`、`finished`、`removed`、`status`、`turn`、`title`、
`labels` 或 `missed`），host 重新 snapshot
（`terminal.list` + `machine.list` + 選取的
`terminal.read`）並以新 `herdr` 資料 re-render mods——
deltas 不增量套用，所以 `missed` 不需要特殊處理。
Bursts 合併為每 TUI tick 最多一次 refresh。`foreground`
（約 2/s）、`size` 與 `doc` 事件不顯示、不觸發 refresh。
側邊欄選取以終端機位址跨 refresh 保留。狀態列顯示
`events: live`、`events: reconnecting (...)` 或
`events: demo`。連線掉落以 backoff 重試（0.5 秒倍增到
10 秒上限，成功 subscribe 時重置）；45 秒沒有 heartbeat
也重連。錯誤永遠不讓 TUI 當機，demo 模式永遠不訂閱。
`--check` / `--snapshot` 是一次性的，不訂閱。

誠實限制：這是對照 schema 與 mock socket 驗證的，不是
即時 core。終端機*輸出*仍透過 `terminal.read` 輪詢到達
（events 帶事實，不是畫面 bytes）；attach 串流仍是那裡的
下一步。

### Debug overlay（DBG）

`prefix+Shift+d`（或 `≡` 選單的 **debug overlay** 列）
切換 pane 上方的暫時 DBG 面板：hc 狀態與 machine、socket
路徑（home 遮罩為 `~`，截圖安全）、events 狀態 + 重連
次數、最後事件類型 + 經過時間、mod reloads/timers、最後
action、實測 draws/s + frame ms（event-driven loop，閒置
時誠實偏低——絕不假裝 60）、version stamp、以及終端機
與聚焦 pane 的尺寸。只限本次 session，關閉時零 cells
（沒有 chip、status bar 不變）；settings 設
`"debug_overlay": true` 可開機即開，keys.json 的
`debug_overlay` 可 remap/disable 此 chord。開啟時捕捉
按鍵；Esc、同一個 toggle、或點擊面板外關閉。60 cols 時
面板變窄，fps/version 列先省略。這與 `--debug`（無 TTY
的 hc discovery trace）是兩回事。Demo/no-hc 狀態會在
面板中明說，並給下一步（start hc），不假裝 live
欄位（refs #470）。

### 設定：herdr-app 風格（`settings.json`、`keys.json`、themes）

rtui 讀取與 herdr-app 相同的設定檔（2026-12-11 對照
herdrdev/herdr-app master 驗證：`src/settings.rs`、
`src/mods.rs::app_dir`、`defaults/keys.json`、
`defaults/AGENTS.md`）：

- App home（僅供 import，#132）：`$HERDR_APP_HOME`，否則
  `$XDG_CONFIG_HOME/herdr-app`，否則 `~/.config/herdr-app`，
  內含 `settings.json`（人：theme、colors、fonts、sounds、
  zoom、...）、`keys.json`（scoped chord -> command）、
  `themes/<name>.json`、`layouts/<name>.json` 與
  `mods/<name>/main.js` + `mod.json`（`place`、`size`、
  `focusable`、`palette`、`link_handlers`）。
- rtui home：`$HERDR_RTUI_HOME`，否則
  `$XDG_CONFIG_HOME/herdr-rtui`，否則
  `~/.config/herdr-rtui`，相同檔名／格式。每個 key 的
  優先順序：**CLI 旗標 > rtui home > 預設值**；app home 永不自動疊加／讀取 — 將其 settings/keys/themes/layouts/mods 複製到 rtui home 才能使用（#132）
  （`--config <file>` 再疊一個 settings 檔在最上；
  `--app-home`、`--theme`、`--session`、`--socket`、
  `--no-config` 也存在）。缺失／格式錯誤的檔案會被報告，
  該層 fallback——永遠不當機。COMMAND 裡 `/config` 開
  Settings|Keys hub（refs #636）：Tab 切頁、打字篩選、
  Left/Right/Enter 即時改安全 scalar（theme/appearance/
  icons/motion/which_key/stack_default/space_fold/sidebar_idle_panes/click_bar/
  border_style/padding/sidebar_width/show_sidebar/
  show_tab_bar/show_status_bar/debug_overlay/project_mods）
  並存回 settings.json（保留未知 key）；`start_mode` 標示
  restart，複雜 key（colors/pinned_mods/dir_mods/
  space_colors/hotkeys/knownAgents）唯讀 `edit settings.json`，
  `prefix` 在 web Config Global tab（press-to-capture）或
  `/config prefix ctrl+a` 設定，
  CLI 覆寫列會說 CLI wins，`--no-config` 與無效
  settings.json 唯讀且永不覆寫。`/config <key> <value>`
  直接設定（無效／未知不存並提示），`/config <key>` 開在
  該列。Keys 頁是唯讀有效綁定表（Prefix core／user scopes／
  mod／Locked，來源 + shadowed/disabled 誠實顯示；編輯
  keys.json，可編輯 keys 是後續 slice）。`--check` 印出完整報告：
  已套用 keys、已辨識但無格等價物的 herdr-app keys
  （fonts、sounds、zoom、...）、被忽略的未知 keys、
  被接受／忽略的 keybindings、以及發現的 mods。

今日已套用：`theme`（預設主題 preset `graphite`/`ink`/`moss`/`paper`
採 herdr-app 調色盤、`{light, dark}` 配對加 `appearance`、
或 `themes/<name>.json`）、`colors` token 覆寫
（accent/background/foreground/chrome/selection/border/dim）、
具名 `layout` 的 root theme/colors（bundled preset 名稱或
rtui home 的 `layouts/<name>.json`，rtui home 覆蓋 preset）、預設 `mod`（名稱或
路徑；啟動時 dock——沒有它就不顯示 mod 面板，僅被發現的 installed mod 不會自動開啟；herdr-app home 的 mods 僅供 import，永不自動執行 — #132）、`mod_sizes`（resize 保存的 per-mod dock 尺寸）、
`session`/`socket` 給 hc、`sidebar_width`、`prefix`、
`border_style`/`padding`（下方）、`space_fold`
（`"manual"` 預設 / `"accordion"`，見上方）、
`sidebar_idle_panes`（`"collapse"` 預設 / `"show"`，
見上方）、`click_bar`
（`"full"` 預設 / `"compact"` / `"off"`，見上方）、以及 `hotkeys`
啟用／停用／remap（下方）。`keys.json` 中 command 有
rtui 等價物的綁定即時派發（`agent.next/prev/select`、
`tab.next/prev/select`、`pane.go:down/up/left/right`、
`layout.toggle`、`layout.switch`（上游 `ctrl-shift-l` 綁定
寫在你的 keys.json 可直接用；hr 不出貨 chord 預設）、
`app.help`、`window.close`）；其餘在
`--check` 列為 ignored，不默默丟棄。見
`config.example.json` / `keys.example.json`。

版面預設是 Zellij 風格：頂部 tab bar（`>_` glyph brand、
圓角 active tab `╭ main ╮`——wordmark 只在沒有 tab 時顯示）、
底部 compact 模式/help 狀態列（`TYPE · <thing>`／`COMMAND · <thing>` pill、
按鍵提示、`│3 terms` 計數、`≡`／`◀` 3-cell touch chrome icons；
space is expensive，省下的 cells 給 detail segment），以及一個連通的 pane frame
——相鄰 panes 共用單一邊框線與 tee junctions
（`├┤┬┴┼`）、圓角（`╭─╮│╰─╯`）、pane 標題嵌入上邊框、
最左／最右／底部螢幕邊無邊線（內容貼齊邊緣、省下那一欄／列
——space is expensive；view 與狀態列之間沒有邊線，那一列是可用
interior；邊框只屬於內部 divider，divider 仍是 resize handle）、
聚焦 pane 的邊框 accent 色加粗、未聚焦 panes dim。
用 `settings.json` 的 `"show_tab_bar": false` /
`"show_status_bar": false`（或 `--no-tab-bar` /
`--no-status-bar`）隱藏 bars。

**釘選 + 旗標分頁（tab = pin/layout）。** 釘選與旗標版面在左、接著其他分頁；
main 不顯示 `main` 標籤也沒有編號——永遠完整讀
`t-id·host·pane`（例如 `t81·local·shell`），緊貼固定在右上的
圖示左邊，不看 focus，往左長所以圖示永不移動（refs #627）。編號是顯示的
釘選／其他分頁順序（`prefix+digit` / `Alt+1..9` 切換，
釘選是 1、2、…；tab 循環是 `Alt+←`/`→`，pin == tab）。
分頁很多時，tab bar 會以 active 分頁為中心 windowing，並顯示
`+N` overflow 標記（refs #646）——永不默默丟棄：點 `+N`
開啟 `≡` 選單，選單把**每個**分頁都列為切換列（全名、
標記 active、dead 分頁寫明 unavailable），所以編號超過 9
的分頁仍到得了；短 terminal 上選單會 window 到選取列。
每個可見分頁 hover 都顯示全名（摺疊／ellipsized／active
旗標／inactive 一般／dead 都一樣），提示只寫存在的路徑
（只有 `Alt+1..9`——超過 9 指向選單），關閉 `×` 只放在
標籤預留的 cell（摺疊的 `10b·4p`、main identity 與被
截斷的標籤沒有 `×`；那些分頁切過去後用選單／`prefix+x`
關閉），merged row 的異常 suffix（share/read/scrollback）
會預留自己的 cells、不再蓋住標籤，`⚑` cell 在 click
chrome 關閉、窄寬或 Shift+click 時也能用。
每個分頁用其 host 的群組色填色。聚焦時（active 分頁 +
選取 pane + Pane focus）顯示全名 `host·pane×`；其他時候
釘選摺成編號+host 首字母+pane 首字母、無空格無 `×`
（`1lc`、`2bb`），host 填色轉淡、hover——main 永不摺疊，
顯示全名；pane 需要你時文字改狀態色（blocked 琥珀、
error/unavailable 紅）。`prefix+Shift+p`、`≡` 選單列、或
active 分頁標籤旁的 `⚑`（永遠可見、不看 focus；選單／hover
會誠實寫明目標）可旗標或釘選：多 pane 分頁旗標的是
**版面**（refs #631）——先跳名稱輸入（預填建議、自己打
名字、Enter 旗標、Esc／空名不旗標），再把整個 split/stack
樹 + stack 模式 + 選取 pane 複製到左邊有名字、有編號的
分頁（active 顯示 `1 bronco·4p`、inactive 摺成 `1b·4p`、
hover 顯示全名）並切過去；main 仍可自由跟隨選取。
同一個版面再旗標一次會切到它的分頁、不重複；在旗標分頁
取消旗標會移除該分頁、pane 繼續執行、回到 main。
單一 pane 則跟以前一樣，把選取的 pane 釘成自己的分頁。
旗標版面保存在 `layout_tabs`（`flagged: true`），重啟後
還原；`Alt+<編號>` 回得去。點 active 分頁、或按它的
`Alt+<編號>`，當選取在版面樹外時會還原版面（refs #639）：
選取回到該分頁記住的樹內 pane（該 pane 不在時用第一個還活著的
樹內 pane）、focus 落在 COMMAND、status 顯示
`tab 2 name·3p — layout restored`；選取已在樹內時不動作，
main 仍跟隨選取不變。儲存／載入旗標或一般版面分頁時，選取同樣
保持在樹內（記住的 focus，否則第一個還活著的 leaf；已擱淺的
persisted 選取在載入時修復），main 不受影響。在釘選分頁選取其他 pane 時，會落在該 pane 所屬的
版面／旗標分頁——顯示整個版面、選取該 pane——若沒有版面
擁有它則落在 main，unavailable 的釘選也一樣（refs #642）；
永遠不會落在第一個非釘選分頁，落點也不會改寫其他分頁
保存的選取。`Alt+Shift+1..9` 切換
machine（側邊欄順序；有些 terminal/WM 會吃掉它——側邊欄
`m` 是 fallback），接著 `j`/`k`/↑/↓ 循環該 machine 的
pane、`Enter` 聚焦。釘選保存在
`settings.json` 的 `pinned_tabs`（rtui extension），重啟後
還原成分頁，跨 machine 也一樣。取消釘選 = 關閉分頁
（在該分頁按 `prefix+Shift+p` 或分頁 `×`）；terminal 繼續
執行——kill pane 是另一件事。若 machine 離線或 pane 不在，
釘選分頁會保留並誠實顯示 `machine·name — unavailable`
（pill 顯示 `unavailable`，輸入不會送到任何 fallback
pane，draft 保留），pane 回來時依 address 重新連上；
永不默默丟棄。這是與 herdr-app 的刻意分歧：這裡分頁可以
是 pin。keys.json 的 `pin_toggle` 可 remap/disable。

它可由使用者設定、不是寫死的：在 `settings.json` 設定
`"border_style": "rounded" | "plain" | "heavy" | "double" | "none"`
或傳 `--border-style <style>`（無效值在 `--check` 報告並
fallback 到 rounded）。邊框顏色來自 theme `colors`：
`border`（未聚焦）與 `border_focus`（聚焦；預設
`accent`）。Margins 預設緊湊：0 外 margin、無雙邊框
（側邊欄、終端機、docked mod 與 flush mod panes 共用邊框線；
mod 的 `gap > 0` 保留其作者間距）、0 垂直 padding。
`"padding": 0 | 1 | 2`（或 `--padding <n>`）在 pane
邊框內加那麼多水平格，若你想要空氣。`border_style`
遵循 herdr 設定模式（`settings.json` 中 snake_case key、
顏色作為 tokens）；它與其他 rtui-only keys（`layout`、
`mod`、`session`、`socket`、`sidebar_width`、`prefix`、
`hotkeys`、`padding`、`show_tab_bar`、`show_status_bar`、`space_fold`、`sidebar_idle_panes`、`click_bar`）
是同一檔案／格式中的 extensions——見使用者指南的
稽核表。

未套用（已辨識、會報告）：fonts/字型大小、sounds、
zoom、terminal metrics/opacity/scroll speed、clipboard、
telemetry、updates、worktrees、版面結構本身（rtui 是
一個側邊欄 + 終端機 + 可選 mod dock 介面，不是 herdr-app 的版面樹）、
programs.json。舊版 herdr 的 `~/.config/herdr/config.toml`
**不**解析——它的熱鍵改以 mod 形式提供。

### Mod 熱鍵 + 舊版 herdr 熱鍵

Mods 以兩種方式註冊熱鍵（host 派發、設定可停用／remap、
`keys.json` 衝突時優先）：

```js
export const hotkeys = { "prefix+q": "quit", "ctrl-r": "refresh" };
// or, during load:
import { hotkey } from "herdr";
hotkey("prefix+n", "select_next");
```

Key specs 接受 herdr-app chords（`ctrl-shift-p`、`alt-j`）、
舊版 prefix 序列（`prefix+q`、`prefix+shift+n`）與一般鍵。
動作：`quit`、`refresh`、`select_next`、`select_prev`、
`select_index:<n>`、`focus`、`unfocus`、`toggle_sidebar`、
`help`、`reload_config`。PTY pane 聚焦時，一般打字永遠
不被偷——只攔截 prefix 鍵與 ctrl/alt/cmd chords。設定：
settings.json 中 `"prefix": "ctrl+b"`、`"hotkeys": false`，
或 `"hotkeys": {"remap": {"prefix+c": "refresh"},
"disable": ["prefix+b"]}`。Prefix 必須是 ctrl/alt/cmd
chord（無效值 fallback 到 `ctrl+b`，並在 `--check` 與
狀態列報告）。Essential prefix 鍵——進入 prefix、
`prefix+Tab`/`Esc` focus COMMAND、`prefix+Enter` TYPE、`prefix+q` 離開、
`Ctrl+g` locked、`prefix+?` help——永遠可用：
`hotkeys: false`、remap/disable、keys.json `""`/覆寫都
不能把你困住（嘗試會被拒絕並報告）；optional core/mod
鍵仍可停用。`keys.json` section 是真的 scoped：
`global` 永遠、`terminal` 只在 Pane focus、
`mod:<name>` 只在該 mod 載入時（不看 focus）、
`layout:<name>` 只在該 layout 啟用時、`prefix` 給
prefix 序列；未知 section 忽略並報告，永不攤平。
Object `{command, args}` 的 args 會生效
（`index`/`dir`），`""` 停用，terminal `send:` 綁定在
raw attach 前對應 draft 編輯（`send:ctrl-w` 刪字、
`send:alt-b`/`alt-f` 字移動、`send:enter` 送出、一般
文字插入；未知 `send:` 報告不假裝）。未綁定的
ctrl/alt/cmd chord 永不 fallthrough 到一般鍵。
`--check` 印出依 scope 分組的 effective key table，
標示 user/core/mod 來源與 shadowed/disabled/ignored。
Settings 也接受 `"start_focus": "pane"|"sidebar"`、
`"start_mode": "command"|"type"`（預設 command；type 是 pre-modal
啟動的逃生口）與 `"start_locked": true`（只在 Pane focus）。
`mode_type` / `mode_command`（別名 `mode.type` / `mode.command`）
可在 keys.json 綁定；既有 `space_new` / `prefix+n` 命名意義不變。

`mods/legacy-hotkeys/` 以 mod 形式提供舊版 herdr（TUI）
預設——prefix `ctrl+b`（對照 herdrdev/herdr master
`src/config/model.rs` 驗證）：`prefix+q` quit（detach）、
`prefix+n` 為 focus 的東西命名（space/pane，refs #497）、`prefix+N` 命名選單（space/pane/tab）、`prefix+B` bookmark space dir、`prefix+,` 改目前 space 名（tab 循環 `Alt+←`/`→`）、`prefix+1..9` 選取、
`prefix+h/j/k/l` 空間 focus、`prefix+tab`／
`prefix+shift+tab` 循環 focus、`Ctrl+g` locked 切換、
`prefix+esc`/`prefix+enter` unfocus/focus、`prefix+b` 切換側邊欄、
`prefix+?` help、`prefix+shift+r` reload config，以及新 pane／分頁
（#78、#97、#427）：`prefix+c` 新增 stacked pane（focused-based，永遠不開新分頁；選單／`tab.new` 永遠是真的新分頁）、`prefix+v` 在 focused node/stack 旁分割、
`prefix+minus` 水平分割（下方）、`prefix+x`／`prefix+shift+x`
關閉分割 pane，否則關閉分頁——不會關閉 mod dock
（`prefix+m` → None 才關閉 mod；終端機繼續運行）——即時模式透過 `hc run --bg`
啟動 shell、選取並聚焦它，分割保留前一個終端機可見（點擊任一
pane 選取；分割樹、沒有 pane 數量上限（herdr-app layout 模型：同軸分割重用父層、異軸分割巢狀）——分頁標籤顯示 `·Np`（如 `main·4p`），`prefix+hjkl` 在 COMMAND 聚焦任一 pane，點 pane 裡面進入 TYPE，`Ctrl+B x` 關閉聚焦 pane 並收合父層，絕不默默取代任何 pane（每個 pane 不足 8x4 cells 的分割會在啟動前被拒絕）；選取 split tree 外的 terminal 會單獨顯示它，typing target 永遠可見，分割它會跟著可見 pane 到它自己的分頁（有 layout 分頁就切過去，否則開一個以該 pane 命名的分頁），原分頁的樹完整保留（refs #630），status pill 在每個狀態都會標明模式 + 東西（`TYPE · <thing>`／`COMMAND · <thing>`）；`prefix+Tab`／plain Tab 與 `prefix+Esc`／Esc 會退出 zoom；`prefix+hjkl` 在 zoom 內切換 split pane；stack 是 layout tree 裡的 node（refs #723）：partial 與 multi-stack（`Stack[agents] | Stack[logs]`）是正常版面，每個 stack 有自己的 expanded pane；新分頁預設 root stack（`"stack_default": false` 則以 split 開始；單一 pane 不顯示標題列）；`prefix+c` 是 focused-based——在 stack 裡就加入該 stack，在 plain pane 上就把該 slot 變成 stack，split 保留，永遠不開新分頁；`prefix+v`/`-` 在整個 focused stack 旁／下方分割；`prefix+Shift+s` 與 stack 圖示切換 Stack all / Unstack，永遠不 spawn（unstack 還原之前的 tree 與 weights，並調和 stacked 期間新增／關閉的 pane；born-stacked unstack 成 split column），圖示 filled/half/outline = all/partial/split，tooltip 寫下一步動作；collapsed 標題列（`▸` + 狀態 icon/color/文字 + 名稱）在每個 stack slot 上方，上限為 slot 半高並有誠實的 `+N more`，點擊標題展開它，`prefix+j/k` 只循環 focused stack，`prefix+hjkl` 在可見 pane 間移動，collapsed pane 永遠不被 resize 成一列，tree + expanded panes + weights + restore tree 依分頁持久化（refs #645），keys.json 的 `stack_toggle` 可 remap/disable，`prefix+s` 仍是 legacy settings；`≡` 選單也能切換）；demo 模式
加上標示 demo 的 pane。新 pane 按鍵與 `prefix+?` 也是內建的，
所以預設 mod 下就能用（優先序：使用者 keys.json > core
prefix table > mod hotkeys；mod 綁定 core chord 會被 shadow
並註記；`hotkeys: false` 或 remap/disable 可關閉 optional core 鍵，essential 鍵永遠可用）。
hr 不出貨 chord 預設；你自己 keys.json 的 chord 仍可用：`Ctrl+B ?`
開啟鍵盤快捷鍵說明 overlay，列出分組按鍵與你自己的綁定，並
標示目前設定的 prefix（legacy herdr 的 prefix，settings.json
的 `"prefix"`，預設 `ctrl+b`）；`Esc`/`q`/`?` 關閉且不會退出
（#152）。Mod 也能透過 `herdr.helpSections()` /
`herdr.prefix()` 取得同一份 host 產生的資料——
`example-help` 直接渲染它，不再 hard-code 按鍵；表格會依你的設定（prefix、綁定覆寫、remap/disable）動態更新。還沒有 rtui 等價物的舊版綁定（zoom、
pickers、resize、settings、scrollback、copy mode）列在 mod
面板中，不註冊。

## herdr-core 介面：已驗證 vs 未驗證

2026-12-11 對照公開 master 的
[herdrdev/herdr-core](https://github.com/herdrdev/herdr-core)
與 [herdrdev/herdr-app](https://github.com/herdrdev/herdr-app)
驗證（GitHub API + raw files；兩者皆 Apache-2.0）：

- `schema/hc.openrpc.json` + `schema/README.md`：hc API 是
  OpenRPC；`hc schema` 或 `rpc.discover` 方法從運行中的
  core 回傳它。Plain mode 是 JSON-RPC 2.0、每行一則訊息、
  透過 Unix socket；`hc connect` 透過 stdin/stdout 說它
  （`ssh box hc connect`）。Schema README 範例：
  `terminal.list` → `{terminals:[...], hidden_finished, machines:[]}`。
- 47 個 RPC 方法，包含 `hello`、`terminal.list`、
  `terminal.read`、`terminal.send`、`terminal.attach`、
  `machine.list`、`machine.exec`、`network.status`、
  `network.invite.create/list/cancel`、`events.subscribe`、
  `rpc.discover`。
- PTY-pane 方法（schema + `schema/README.md` +
  `docs/commands.md`，2026-12-11 重新檢查）：
  `terminal.read {terminal, lines}` →
  `{text, complete, how}`；`terminal.send {terminal, text,
  force?, if?, wait?}` 貼上後按 Enter（draft/quiet 等待，
  除非 `force` 否則拒絕被 block 的）；`terminal.keys
  {terminal, keys[]}` 在約 3 秒安靜後按 named keys。
  `terminal.attach {terminal, cols, rows, observe?,
  history?}` 需要 framed connection（`hello` 帶
  `framed: true`）：frames 是
  `[channel u32 LE][kind u8][len u32 LE][payload]`，
  DATA (0) 帶原始終端機 bytes，CREDIT/CLOSE/RESIZE/
  FOCUS/FACTS 控制串流，attach 回傳串流 `channel`。
  `Terminal` 記錄帶 `address`（`t7`）、`name`、
  `status {state, ...}`、`state`、`cols`/`rows`。
- **沒有** `agents.list` / `spaces.list` RPC。`agents()`、
  `spaces()`、`terminals()`、`exec()`、`hc()` 是
  **herdr-app mod APIs**（`api/herdr.d.ts`，564 行），
  預設 mods（`defaults/mods/*/main.js`）從 `"herdr"`
  import 它們、從 `"gpui-kit"` / `"gpui-base"` import UI
  builders。herdr-shell（`crates/herdr-shell`）是那些
  mods 的 QuickJS host。
- 相容介面（2026-12-11 重新檢查）：`api/gpui-kit.d.ts`
  宣告模組 `gpui-kit`（div/svg/image/list/uniform_list、
  `View`、`Context`/`AsyncContext` 含 `notify`/`spawn`/
  `timer`/`sleep`）、`gpui`（gpui-kit 別名）、`gpui-base`
  （v_flex/h_flex、Button/Link/Checkbox/Switch/TextView/
  Tabs/Tab/Progress 元件），外加 rtui 不提供的 node-ish
  模組（`fs/promises`、`net`、…）。Fluent element 方法
  回傳 element；字串 child 是文字。隨附 mods
  （`defaults/mods/*/main.js`，如 toast）繼承 `View` 並
  chain 像素 styles（`.px(18).gap(12).bg(t.popover)
  .hover(...).on_click(...)`）。
- `docs/commands.md`（675 行，生成）：`hc ls`、
  `hc run --on`、`hc attach`、`hc exec`、`hc send`、
  `hc read`、`hc connect`、`hc schema`、`hc machine ls`、…
  那裡沒列 `hc invite` CLI，雖然 RPC 有
  `network.invite.*`。
- 即時更新（schema + `schema/README.md` Events，
  2026-12-11 檢查）：`events.subscribe {terminal?,
  children_of?, labels?, docs?}` 回覆
  `{seq, terminals, channel}`——plain mode 下 `channel`
  是 null，connection 之後只帶 notifications（`event` /
  每 15 秒 `heartbeat` / `missed` + 新 snapshot），
  notifications 沒有 id。事件類型：created、lost、
  restarted、keep、finished、removed、status、turn、
  title、labels、size、foreground、doc。
- Socket 路徑（upstream herdr-core 規則）：`$HC_SOCKET` 覆寫；
  否則 herdr-core `config.toml` 的 `socket`；否則
  `$XDG_RUNTIME_DIR/herdr-core/<session>.sock`，否則
  `/run/user/<uid>/herdr-core/…`（存在時），否則
  `${XDG_STATE_HOME:-~/.local/state}/herdr-core/<session>/`；
  之後是標示清楚的 fallback（core 在不同環境啟動時）。
  Session 來自 `$HC_SESSION`，預設 `default`。Binary discovery
  也跟 upstream herdr-app：settings `core` key、PATH + 常見安裝
  目錄（檢查 `--version`）、附帶的 core、login-shell PATH；
  `herdr-rtui --debug` 會印出完整 trace。

即時驗證（upstream `hc` 0.1.23）：`terminal.list` 解碼、
`terminal.read` 輪詢、`terminal.send` 行送出、
`events.subscribe` 更新，以及 framed `terminal.attach`
（原始按鍵、vim 插入／resize／離開、VT grid 游標）。

未驗證／不宣稱：

- 未選取分割 pane 與 main-place mod 版面內的 attach
  （那些仍輪詢 `terminal.read` + draft 列）；shell／vim／
  less 基本行為以外的 agent-TUI attach 行為。Adapter
  防禦性解碼並 fallback 到輪詢 + draft。
- 真實裝置上的 Windows 即時 `hc`（`hc connect` 傳輸 +
  auto-launch 已實作並 CI smoke，refs #719；人類機器證據
  待補）。Invite 過期、non-admin peer 權利。
- Google AI Mode 提案中超出上述的任何東西（crate
  版面、相容性宣稱）——視為設計輸入，不是事實。

Socket adapter 本身只連到既有 socket，讀取 timeout 800 ms。
另外，TUI 啟動時若沒有 socket 回應，會自動啟動 `hc`（除非停用；
`--check`／`--snapshot`／`--demo` 永遠不啟動）——見上方安裝章節。

架構，從你坐的位置（Rio）往下 — 每個 block 左上角是誰的、
做什麼寫在下面；底部 block 分開，face 可替換：

```text
Rio · 你坐的位置 — 你的終端機，打字永不被偷
├─ ours · TUI face — 下面是 Ratatui，Zellij style 只在這裡
├─ ours · web face — dashboard、declarative cards
└─ DeskDive vendored · desktop face — HUD 階段、Stop switch、鉛筆 ask
ours · daemon 大腦 — 一個大腦，每個 face 渲染它
   （QuickJS mods 移入 core：roadmap，尚未出貨）
├─ upstream · herdr-core (hc) — live terminals + agents
└─ roadmap · Pi built-in — agent 在 daemon QuickJS 內，尚未出貨
```

## Roadmap

見 [docs/roadmap.zh-TW.md](docs/roadmap.zh-TW.md) — 已出貨的 0.3.0 base、
下一步 slices（QuickJS 移入 daemon core、thin TUI、Pi built-in）、
以及真實執行證明前保持 UNVERIFIED 的項目。

## 下一步

1. **Windows 即時 hc 裝置證據** —— 在真實 Windows 機器上
   驗證 `hc connect` 傳輸 + auto-launch（refs #719）。

## 致謝／靈感

- [Zellij](https://zellij.dev/) —— 一個很棒的終端機
  工作區專案；它的 pane 邊框風格（圓角、標題在上邊框、
  聚焦 pane 高亮）是 herdr-rtui 上述預設邊框的靈感，
  stack mode 則啟發了 view-only stack 切換（`prefix+Shift+s`）。
- [herdr-app / herdr-core](https://herdr.dev/) —— 這個
  用戶端在無頭機器上互補的 app，也是 rtui 讀取的
  設定/mod 格式來源。herdr-core 是 herdr 團隊獨立的
  Apache-2.0 專案；Linux/macOS 封存檔與 npm 安裝附帶未修改的
  herdr-core binary，其 LICENSE + THIRD-PARTY-NOTICES 放在
  licenses/herdr-core/，版本/SHA-256 與上游 release manifest 一致。
- [Ratatui](https://ratatui.rs/) —— 這裡一切繪製所用的
  字元格 UI 函式庫。
- [Gemini](https://gemini.google.com/)（Google）—— 這個專案的
  想法在動手之前，先在與 Gemini／Google AI Mode 的對話中成形
  （見下方故事）；之後 Gemini 又建議了我們 self-review／
  `scripts/verify-real.sh` 關卡背後的 Critic → Evidence → Fix
  迴圈。謝謝你陪我們把事情想清楚——也謝謝你堅持「看起來完成」
  不等於完成。
- [pairmux](https://github.com/treeleaves30760/pairmux) —— 給 AI
  coding agent 的持久終端機，支援人類接手與交還，出自一位同事
  兼好友。它的交接設計（觀看、接手、附註交還；永不自動回答
機密提示）是我們學習的靈感——見
  [docs/pairmux-learning.md](docs/pairmux-learning.md)。謝謝你
  公開地打造它。

## 這是怎麼做出來的——真正的 vibe coding

這個專案不是在文件裡規劃出來的。它發生在一個晚上
的對話裡，大多透過手機語音，2026-12-11。

起點是一個簡單限制：**herdr-app 在無頭、無 GPU 的機器上
太慢。** GPU app 跑軟體渲染，對那種環境是錯誤的形狀。
畫字元格的終端機用戶端是正確的形狀。

所以我沒有 fork herdr-app，而是拿了一段我一直在與 Gemini
（Google AI Mode）進行的對話——"is it possible build an herdr-tui
built also support mod but just for ratatui"、"I like 1+3"、
"could we create ratatui-shell"、"or a whole new project?"
——把連結丟進聊天：*instead herdr-app, how about this?*

從那裡開始是純粹的 vibe coding，誠實意義上的：

- 我說 "scaffold the herdr-rtui MVP for me"，Muse
  （Meta 的 personal agent）在猜測之上建置之前，先檢查
  herdr-core 實際暴露什麼，然後 scaffold 了這個
  workspace：ratatui-shell、TUI、含熱重載的 QuickJS
  mods、含清楚標示 demo fallback 的 hc adapter、以及
  unit tests。
- 我說 "create a repo for it"——公開。GitHub connector
  建不了它（403），所以透過我的瀏覽器以 jshawnwang 建立，
  檔案也以同樣方式逐目錄上傳，因為 connector push 也被
  擋。連 `.gitignore` 都得在 web editor 重建。那一切
  都不乾淨；反正它能用。
- 我說 "also build GitHub action to unit test"——所以 CI
  每次 push 跑 `cargo build` + `cargo test`。第一次
  執行：綠燈。
- 我說 "use GitHub action to do for it and take snapshot
  maybe with asciinema"——所以加了 `--snapshot`，第二個
  workflow 用 asciinema 錄製真實 TUI 並上傳
  `snapshot.txt`、`check.txt` 與 `herdr-rtui.cast` 作為
  artifact。第一次 snapshot 執行：38 秒綠燈。
- 然後：「update the readme about how we built the
  project. For me it is a true vibe coding.」所以這一節
  存在。

沒有 roadmap 會議、沒有 spec、沒有假裝 AI 生成的部分
是逐行手工打造。一個有方向的人，跟 AIs 說話、掌舵、
修正錯字與錯誤轉向（"Heather Cole" 是 herdr-core 的
herd invite，不是人），堅持測試與 snapshot，讓它必須
在 CI 中證明自己。

它還不是的：用真實 `hc` 測試過。那是下一步，可能會
打破 adapter 的假設。Vibe 把它做出來；驗證會讓它成真。

— Shawn (jshawnwang), 2026-12-11

更新：之後它用真實 upstream `hc` 0.1.23 測試（issue
#3）、以 v0.1.0 發布，並成長到 v0.2.15——見 changelog。
Vibe 把它做出來；驗證讓它成真。

而驗證本身也得到了幫助：當專案一直做出「demo 很好、但還不
夠真」的東西時，Gemini 建議了一個封閉迴圈——Critic →
Evidence → Fix——在任何人宣稱完成之前，先過一道確定性的
關卡。調整到這個 repo 後，它成了 `scripts/verify-real.sh`
加上 `AGENTS.md`／`docs/self-review.md` 裡的 critic pass：
每個宣稱都要有證據、沒跑過的標 `UNVERIFIED:`、demo 永遠
不能升級成即時宣稱。所以這個故事誠實地說是多個 AI 一起的：
Gemini 幫忙形塑想法、之後也幫忙形塑我們檢查自己的方式，
Muse 在我掌舵下建置與維護，而什麼算準備好，仍由人決定。
謝謝你，Gemini。

後來陣容越來越大，我太太看了一眼，問了最合理的問題：
*「你到底在跟誰聊天？」*

問得好。誠實的答案有點長：Gemini 幫忙形塑想法，Muse 跟我
一起建置，然後**麻糬**——我太太手機上的另一個 Muse——開始
檢查成果，開了一串標著「麻糬檢查」的 issues。而且不是客氣的
那種：git config 執行、socket 冒充、QuickJS 沒有上限，全是
真的 P1。同時，一位同事兼好友的
[pairmux](https://github.com/treeleaves30760/pairmux) 一直示範
人類接手與交還應該是什麼感覺。

所以現在，code review 從我太太的手機來，想法從 Gemini 來，
建置跟 Muse 一起做，靈感來自朋友——而什麼算準備好、什麼
可以發布、什麼時候該停下來吃晚餐，仍由人決定。

如果我太太再問我在跟誰聊天，誠實的答案是：大家。謝謝麻糬
——也謝謝我太太把她的 Muse 借給這個專案。

## 授權

Apache-2.0。見 [LICENSE](LICENSE)。
