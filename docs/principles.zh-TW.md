---
title: herdr-rtui 設計原則
description: GUI 很好，但我們是 CLI 派的。終端機優先，mod 驅動。版面、鍵盤、agent 溝通（WIP）、UI、fish 風格與誠實原則，標明已出貨、已選定或 UNVERIFIED。
---
<!--
  設計原則頁的人類可編輯來源。改這個檔（和 principles.md，主張要一致），
  不要改產生的 HTML — repo 裡沒有。pages.yml 會從這個檔建
  _site/principles.zh-TW.html。

  本地預覽：
      python3 scripts/build-principles.py _site
      cp -r assets _site/   # logo
      # 開啟 _site/principles.zh-TW.html

  慣例：
    # 標題                  定位句
    *副標*                  只有斜體的段落 = 副標
    [已出貨] [已選定] [已選定 · 實作中] [UNVERIFIED 未驗證]
                            badge token；只有 badge 的段落 = 圖例列
    > 文字                  淡色 tag 段落
    ## 章節 [badge]
    ::: cards ... ### 卡片標題 + 段落 ... :::   卡片格
    <!-- footer -->         放在最後一段之前
-->

# GUI 很好，但我們是 CLI 派的。

*終端機優先，mod 驅動。*

這是 herdr-rtui 背後的設計原則。在邊界上跟 upstream 對齊 — config、mod API、herdr-core — 在模型上走自己的路：*space* 和 *tab* 是什麼意思，由我們定義。跟 herdr-app 很不一樣，但這是我們的方式。

[已出貨] [已選定 · 實作中] [UNVERIFIED 未驗證]

> 下面每個主張都帶著其中一個標籤。已選定代表已決定、正在做，不代表已出貨。任何東西在 merge 並以真實執行驗證之前，都不會被寫成已出貨。

## 版面 [已出貨]

版面模型（[refs #497](https://github.com/jshawnwang/herdr-rtui/issues/497)）以小切片逐步落地。Slice 1–2 已出貨：space 身分、cd 跟隨、fish 標籤、摺疊、穩定字母排序、命名、bookmark dir。下面其餘部分在出貨前標記 [已選定 · 實作中]。

```
Pane  = 真實的東西。一個 terminal、一台 machine、
        root process 的 cwd。
Space = machine + repo（git 外是 exact dir）。
        自動推導，不是容器；worktree 是 repo space
        裡的 `↳ branch` group。
Tab   = 一個 view。1 個 pane = pin，多個 = layout，
        stack 是 layout tree 裡的 node（partial/multi-stack；切換 Stack all / Unstack，永遠不 spawn，refs #723）。
Main  = 單 pane layout，跟隨 sidebar 選擇，
        靠右貼著綠球。
```

![真實 herdr-rtui 畫面：sidebar fish 標籤 space ~/p/alpha 帶 bookmark 星號、~/p/beta、~/p/a/src、pane、main tab 貼著綠球](assets/layout-spaces-live.png)

> 真實畫面，dev 0.2.11-pr510-12190838 + 真實 herdr-core，status bar 已裁切。不是 demo 資料。

![Kitty 圖片畫在 pane 裡：彩色 bar chart 加太陽，sidebar space ~/p/alpha](assets/example-kitty-pane.png)

> Pane 裡的 kitty 圖片，同一 dev build 在 Rio fork 裡、真實 herdr-core。status bar 已裁切。

- **Space 的身分是 machine + repo。**[已選定 · 實作中，refs #553] 在 git repo 裡，space 就是 repo（git common dir）：每個 worktree 和 subdir 是同一個 space，worktree 是裡面的 `↳ branch` group（ascii `>`），pane 在 group 下再縮一層。第二個 clone 是不同 space，submodule 是自己的，git 外維持 machine + exact dir（refs #497）。不跨 machine 合併；remote 或不明 git 狀態退回 exact dir，永遠不猜。一個 repo space 一個 master，每個 worktree 有 helper；建立者決定壽命 — 人建的 worktree 留著，agent 建的是 helper sandbox（collect、乾淨就移除、dirty/unpushed 就留著並警告），不明來源當人建、永遠不自動刪除。
- **cd 會移動 pane** 到新的 space。算數的 cwd 是擁有 pane 的 root process；前景子程序自己內部的 `cd` 不會移動它。不需要任何 shell 設定。[已出貨] 在各 shell 與 remote machine 上驗證之前，標記為 [UNVERIFIED 未驗證]。
- **Space 可摺疊。**[已出貨] 摺疊依 machine + dir 記住；摺疊的列仍顯示數量與最差狀態。[已出貨] 空的 space 是 bookmark dir：可自由加刪，刪 bookmark 永遠不殺 pane，開啟空 bookmark 會在該 dir 開一個 pane。
- **只有圖示摺疊；名稱進 stack。**[本 slice，refs #556] 點擊 space 名稱（或 COMMAND 按 `~`；TYPE 裡 `~` 是程式的）進入該 space live pane 的 view-only stack——標題列、一個展開、不保存任何東西，離開回到原本的 tab + pane。`cd`/spawn 進來加入、`cd` 出去/關閉離開；repo space 把 worktree pane 一起 stack。stack 中明確 split 會被拒絕（view-only；先按 `~` 離開，再在 tab 裡 split）——絕不默默改版面。
- **Space 標籤保持短** [已出貨] — fish 風格 `~/p/h/src`，上層目錄縮寫、最後一層完整，hover 顯示完整路徑。同一台 machine 內 sidebar 依 dir 穩定字母排序，不因 focus 或狀態改變。
- **同一個 pane 可以出現在兩個 layout** [已選定 · 實作中]，但同一 layout 只出現一次。Layout 裡的 pane 可以混 machine。所有 tab 與 layout 都持久化；pane 不見了就留下誠實的 unavailable slot — 只能移除，永遠不默默替換、不自動重生。
- **用 picker + drag 建 layout。**[已選定 · 實作中]拖 pane 進來：邊緣 = split、中央 = swap、拖到 tab = move，放開前有 ghost preview。Esc 取消。Move to other tab 只移動；第二個參照來自 pin 或加入既有 pane。
- **關閉語意** [已選定 · 實作中]：關 tab 殺它未共享的 pane，與其他 layout 共享的 pane 存活。Pane 的 × 到處都殺；remove-from-layout 是另一個 menu 動作。滑鼠關閉只在多 pane 或 busy 的 kill 時警告；hotkey 關閉直接執行。滑鼠把關，hotkey 信任。

## 輸入：鍵盤 + 模式 + 滑鼠 [slice 1 已出貨]

- **模式是一種 focus。**[slice 1 已出貨，refs #525] Focus 說在哪裡；模式說在那裡按鍵怎麼解讀。啟動在 **COMMAND**（pill：`COMMAND · i or click pane to type`）；`i` / Enter 或點 pane 裡面進入 **TYPE**，一般打字原封不動進到程式。Prefix 或點 pane 外面回到 COMMAND。Sidebar、picker、help、menu 都是 COMMAND；每個 pane 跨 focus 記住自己的模式，導航與關閉落在 COMMAND，spawn/picker 落在 pane 時進 TYPE，rename 回到先前模式。COMMAND 的未知鍵只給提示，永遠不漏進 pane。Pill 永遠是 `TYPE · <thing>` 或 `COMMAND · <thing>`。Smart Esc [本 slice，refs #525]：TYPE 在 shell prompt 時 Esc=COMMAND，TYPE 在 vim/less/全螢幕/未知/ssh/巢狀/agent 時 Esc 給程式，pill 先顯示 `TYPE · shell · Esc=COMMAND` 對 `TYPE · vim · Esc=vim`；偵測用 foreground process + alternate screen + prompt，不確定就把 Esc 給程式，限制：tcsh vi-mode、ssh 遠端 shell、agent TUI 可能騙過它。HANDOVER [本 slice，refs #525]：`prefix+o` 切換 agent writer，pill `HANDOVER · <agent>`，每個 pane 一個 writer 並記住，人類打字/貼上/program-mouse 被扣住永遠不注入，點擊只看不搶，交回 TYPE；ask 不是接管。延後：agent 請求/同意、secret 自動交回、summary capture、跨機 hc 強制。Ctrl+G lock 變體是後續 slice。
- **快速路徑 + 可發現路徑。**每個命名類動作都有兩條：給目前 focus 東西的快速鍵，以及顯示選項的 picker。命名這一對：`prefix+n` 命名目前 focus 的東西（space 或 pane — 只是顯示標籤，身分不變，清空即移除），`prefix+Shift+N` 開啟命名 picker（space / pane / tab）。[已出貨] Tab 改名在持久化落地前僅限本次 session [已選定 · 實作中]；main tab 保持錨定並誠實說明。[UNVERIFIED 未驗證] Shift 組合鍵在每個真實 terminal 的傳遞。
- **`?ask · /commands`。**[本 slice，refs #526] COMMAND 裡 `?` 問 agent（只回答，永遠不接管；`:` 空著並提示 `?ask`），`/` 開 agent-action commands picker — Agent 組在前（`handover`，真的），rtui 在後（`split`/`name`/`help`/`config`，#636 Settings|Keys hub），沒有 `/space`，delegate/review 未成真前省略、永不假裝。Help 的家是 `/help` + `prefix+?` + menu；plain `?` 是 ask，不是 help。Picker：模糊篩選、Up/Down 選取（wrap）、Tab 補完/chip、Enter 執行選取（`/`）或 chip（`@`）、點擊列、wheel、Esc 取消（先關 picker），最多 8 列，`?`/`/` 行無底線（只有顏色/游標）。`@` 是通用定址 — files、agents、spaces、panes、machines — Enter 前 chip 顯示類型 + 身分，未知/模糊 `@` 報錯且不送任何東西。路由：預設 space master（選取的 agent，否則 space 內第一個 agent；尚無 registry），`?@agent` 直接送。Agent 偵測 [refs #533]：title/foreground 已知名稱，或 wrapper 後本機 process subtree（descendant + cmdline），加上 `knownAgents`；plain shell/未知永遠不猜，remote 不掃描。File chip 只是路徑參照；內容上傳、delegation、master registry、lock 是後續 slice。Agent 身分 [refs #551]：側邊欄/stack 標題圖示格 `◆` = agent pane（ascii `@`，顏色 = 狀態，working 保留 `◆`，摺疊列 > 0 時 `◆n`，pane 標題/狀態列不變）；`?ask` overlay 在 Enter 前顯示來源 → 目標，送達文字只帶來源（名稱 + 短 pane id；接收的 agent 就是 dest），toast 顯示兩個 pane。- **TYPE 裡一般打字永遠不被偷走。**[已出貨] 你在 pane 裡打字，按鍵就進到程式裡；COMMAND 裡按鍵驅動 rtui，永遠不漏進 pane。
- **TYPE 裡一般打字永遠不被偷走。**[已出貨] 你在 pane 裡打字，按鍵就進到程式裡；COMMAND 裡按鍵驅動 rtui，永遠不漏進 pane。
- **每個動作鍵盤與滑鼠都到得了。**鍵盤優先、滑鼠友善 — 哪一條都不是二等路徑。對今天的 chrome 而言[已出貨]；每個新的版面動作都必須保留兩條路徑。
- **可發現，但不收 chrome 稅：**hover 顯示 icon + label · shortcut，which-key 顯示 prefix 對照，說明就在原地。[已出貨]

## Agent 溝通（WIP）[已選定 · 實作中]

版面說工作住在哪裡；鍵盤說你怎麼到達它。第三個原則是人與 agent 在工作進行時怎麼談這份工作 — 在同一個 pane 裡，而不是在 pane 之外的旁邊頻道談它。

- **同一個 pane，同一份工作。**[已選定 · 實作中]人與 agent 一起看一個真實終端機；任一方都能直接指著所指的東西，不必憑記憶描述。
- **Presence 看得見。**[已選定 · 實作中]誰在這裡、誰在活動、誰卡住了，來自真實事件 — 永遠不靠猜畫面。
- **Point 與 claim。**[已選定 · 實作中]Point 說「就是這個」；claim 說「這個我接了」— 兩個人，或人與 agent，不會默默把同一件事做兩遍。
- **Snapshot 證據。**[已選定 · 實作中]討論以擷取到的當下狀態為據，讓「它能用」與「它壞了」指著同一個畫面。
- **即時互動，誠實標示。**[UNVERIFIED 未驗證]多個人 + agent 在同一個 pane 互動是方向；在合併並以真實執行驗證之前，這裡就保持 WIP — 已選定，不是已出貨。

## UI：空間很貴 [已出貨]

::: cards
### 每一格都要值得
外緣無邊框、不重複標題、合併頂列。一列或一個字沒有幫助，就拿掉。

### 一個地方，一份工作
Sidebar = 清單，東西住在哪裡。Tabs = 組合，你現在怎麼安排它們。

### 一眼看懂狀態
每列一個 icon，其餘交給顏色。鮮明 = 活躍或需要你，暗淡 = 閒置，狀態色優先。Unknown、dead、busy 都是誠實的狀態，並給下一步動作。

### 手與眼之下都穩定
60/80/100 欄都不溢出、不截斷。Hover 目標容忍一格的漂移；tooltip 不會因為手稍微移動就消失。

### 顏色標示可點擊
按鈕不加 `[]` 括號。顏色與 hover 說明什麼可以點，hover 會說出動作與其 shortcut。

### 不要求 icon font
預設用一般 Unicode，並有 `icons: unicode|ascii` 逃生門，給需要的 terminal 與字型。
:::

## Fish shell 風格 [已選定]

不是換掉你的 shell — 是借它的態度：

- **預設友善；**config 只是為了改變主意。Bookmark、摺疊與 layout 都自動記住。
- **Commit 前先 ghost preview：**drag ghost、split preview、picker 建議 — 先看到，再發生。
- **即時顏色回饋：**有效目標鮮明，無效的暗淡。
- **寬容：**Esc 取消，只在 kill 危險時警告，hotkey 被信任。

## 不要限制使用者

- **任意 split。**我們不應該限制你怎麼切 tab。[已出貨]
- **在一個 layout 裡混 machine**，等版面模型落地。[已選定 · 實作中]
- **可設定，好的預設優先。**功能盡可能讓使用者設定；預設本身就應該是友善的那個。[已出貨]

## Mods 融入版面 [已出貨]

- Mods **dock 或 overlay** — 它們融入版面，而不是取代版面。
- **List-first、短標籤：**mod pane 跟 chrome 一樣，要證明自己值得那些欄寬。
- **Text-first 證據：**mod 顯示的東西應該能以文字讀懂，不只是像素。

![paint-clock mod docked：平滑類比時鐘、每支針不同顏色、數位時間、kitty/braille auto](assets/example-paint-clock-kitty.png)

> paint-clock，真實 Rio 執行，dev 0.2.11-pr521-12191202：終端機回應 kitty probe 時真像素，否則同 cells braille fallback。

## 誠實

- **已出貨、已選定、UNVERIFIED 都明說** — 在這一頁，也在其他所有地方。設計方向永遠不會被寫得像已經能用。
- **邊界跟 upstream 對齊，模型走自己的路。**Config、mod API 與 herdr-core 保持相容，mods 與習慣可以帶過來；space 與 tab 的意思由我們定義。模型無法對應 upstream 時，誠實降級，不假裝。
- **Stack 是公開的，而且有標籤。**Rio fork、herdr-core fork 與 herdr-rtui — 每一層做什麼、什麼已出貨、什麼還在規劃：[技術架構](architecture.zh-TW.html#stack)。
- **真實勝過 demo。**主張以真實執行、真實 herdr-core 驗證；demo 資料標明 demo，永遠不升級任何主張。

<!-- footer -->
herdr-rtui · [首頁](index.zh-TW.html) · [架構](architecture.zh-TW.html) · [⭐ 在 GitHub 給我們一顆星](https://github.com/jshawnwang/herdr-rtui)
