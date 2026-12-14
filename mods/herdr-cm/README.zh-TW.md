# herdr-cm

以 mod 形式提供的 codemode 風格編排：一支腳本在
herdr-core 終端機中展開多個 worker、等待真正的完成、
收集有上限的結構化結果，並通知你。內建於 herdr-rtui；
同一套件也可安裝到 herdr-app。沒有 CLI — 只有面板、
腳本與快捷鍵。

[English](README.md)

## 執行

herdr-rtui：從 mod picker（`prefix+m`）開啟，或

```sh
cargo run -p herdr-rtui -- --mod mods/herdr-cm/mod.js
```

herdr-app：將此目錄複製到
`~/.config/herdr-app/mods/herdr-cm/`，把 `mod.js` 改名為
`main.js`，保留 `mod.json` 與 `lib/`。

## 目前範圍（誠實）

- 工作面板，清楚顯示 live/demo 與設定狀態 — demo 會
  明確標示 demo，絕不假裝 live。
- 透過受限的 `tools` 物件執行內附範例腳本
  （`tools.herdr.list`、`tools.herdr.notify`），附稽核
  紀錄、工具呼叫預算、store/結果上限與協作式取消。
  腳本執行器是 vendored pi-codemode 子集（MIT，
  `vendor/UPSTREAM.md`）加上 same-realm launcher：腳本
  也看得到 `ALL_TOOLS`、`text`/`console`/`exit`、同步
  `store`/`load` 與 `sleep`。fan-out 範例：
  `scripts/fan-out.js`。
- `tools.herdr.spawn/wait/inspect` 在 client 提供 typed
  `hc` binding 且 hc live 時，透過 `terminal.run` /
  `terminal.wait` / `terminal.read`+`list` 執行；demo 或
  沒有該 binding 的 client 會拋出清楚的錯誤，不會假造
  結果。`tools.llm.*` 仍待其 host binding 切片。herdr-app
  對等性：adapter 在有 `hc()`/`notify()` 時以相同形狀
  呼叫；herdr-app GUI 行為未驗證（UNVERIFIED）。設計與
  M0 spike 見 `docs/herdr-cm.md`（英文）。

- Worker worktree：`tools.herdr.worktree.create/list/
  remove/collect`、`tools.herdr.spawn({argv, worktree:
  {job, worker, base}})`（先建立 worktree，再在其中 spawn
  並帶 job/worker/branch 標籤）、以及
  `tools.herdr.collect({terminal, job, worker})`（wait +
  inspect 尾段 + diff 摘要，有上限、不回傳 patch 文字）。
  Repo／路徑／branch 都由 host 衍生（選取終端機的 repo；
  `<worktrees.directory 或 ~/.config/herdr-rtui/worktrees>/
  <repo>-<hash>/<job>/<worker>`，branch 為
  `herdr-cm/<job>/<worker>`）——腳本不能自選 repo，也不能
  自己跑 git。移除預設 `cleanup: "ask"`（回傳結構化
  needsConfirm），dirty 需明確 `force`，刪 branch 只用
  `git branch -d`，prune 只做 dry-run。Demo 與沒有此
  binding 的 client 會清楚拋錯。

腳本看得到 `tools`、`ALL_TOOLS`、`text`/`console`/`exit`、
`store`/`load` 與 `sleep`。這是 API 限制，
不是安全沙箱：腳本在受信任的 mod realm 中執行，每段
同步執行由 host interrupt 界定。只執行你信任來源的腳本。

## 設定

自有設定，兩個 client 共用：
`~/.config/herdr-cm/config.toml`。密鑰永不寫入檔案，
只寫環境變數參照（`api_key_env = "OPENAI_API_KEY"`）。
找不到設定檔時面板會明示，並套用預設值。
