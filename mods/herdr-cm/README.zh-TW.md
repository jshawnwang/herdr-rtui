# herdr-cm

以 mod 形式提供的 codemode 風格編排：一支腳本在
herdr-core 終端機中展開多個 worker、等待真正的完成、
收集有上限的結構化結果，並通知你。內建於 herdr-rtui；
同一套件也可安裝到 herdr-app。沒有 CLI — 只有面板、
腳本與快捷鍵。

[English](README.md)

## 執行

herdr-rtui：不需安裝 — 開啟 mod picker（`Ctrl+B` 再按
`m`，或你設定的 prefix + `m`）並選擇 **herdr-cm**，
或直接帶著它啟動：

```sh
herdr-rtui --mod mods/herdr-cm/mod.js   # 在 repo checkout 中
```

底部狀態列右端永遠保留 3 格給 `CM` + 一個符號（CM =
CodeMode），不用開面板就知道它是否開啟：暗色 `CM○`
關閉、綠色 `CM●` 開啟且 hc live、黃色 `CM!` 開啟但
hc 未 live（demo／無 hc — job 無法執行）、紅色 `CM×`
mod 錯誤。ASCII icons 設定：`CMo`／`CM*`／`CM!`／
`CMx`。顏色與形狀同時表達狀態；不顯示 job 數量
（host 看不到，就不假造）。

herdr-app：將此目錄複製到
`~/.config/herdr-app/mods/herdr-cm/`，把 `mod.js` 改名為
`main.js`，保留 `mod.json` 與 `lib/`（GUI 未驗證）。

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
  結果。herdr-app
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

- LLM 判斷：`tools.llm.ask/summarize/triage/review`
  透過 typed `herdr.llmComplete` host binding 執行
  （provider、預設 model 與 API key 都在 host 端；密鑰
  永不進入 mod JS）。內層 model 沒有工具 — 永不送出
  `tools` 欄位 — 且不受信任的 `input`/`diff` 會以分隔
  標記包成資料，並以 system 指令要求忽略其中埋藏的
  指令（這是 prompt 層級的 containment，不是證明；
  結果是資料，永不自動執行）。`triage`/`review` 預設
  回傳結構化 `result.value`；呼叫端給的 `schema` 會
  直接傳遞。每個 job 的預算來自設定
  （`budgets.max_llm_calls_per_job`，預設 20；
  `max_concurrent_llm` 預設 4；`max_output_tokens`
  會夾住 `maxTokens`；`models.allow` 為 glob allowlist）。
  Demo、沒有 provider/key、或 client 沒有此 binding 時
  會清楚拒絕 — 不會假造。範例：`scripts/llm-review.js`。
  pi-ai 子集已 vendored（MIT，`vendor/pi-ai/`，patch
  0003-0007 見 `vendor/UPSTREAM.md`），首次使用 LLM 時
  才 lazy-load：它會用 vendored catalog 為 `costUsd` 為
  null 的 host 結果計價（未知 model 維持 null），並在
  platform 提供 host fetch 時以 vendored OpenAI/
  Anthropic transforms 執行（auth 由 host 端注入，需
  指定 `provider/model`）。目前沒有 host 提供該 fetch
  — rtui 的 `llmComplete` 在 host 端做 HTTP — 所以該
  路徑只有 mock 驗證，不是 live provider 路徑。
  `tools.llm.*` API 不變。

腳本看得到 `tools`、`ALL_TOOLS`、`text`/`console`/`exit`、
`store`/`load` 與 `sleep`。這是 API 限制，
不是安全沙箱：腳本在受信任的 mod realm 中執行，每段
同步執行由 host interrupt 界定。只執行你信任來源的腳本。

## 設定

自有設定，兩個 client 共用：
`~/.config/herdr-cm/config.toml`。密鑰永不寫入檔案，
只寫環境變數參照（`api_key_env = "OPENAI_API_KEY"`；
不是環境變數名稱的值會被丟棄，且只以 key 名稱回報）。
找不到設定檔時面板會明示，並套用預設值。

在啟動 client 的 shell 中 export 密鑰（設定檔只寫環境
變數名稱）。設定每次呼叫時讀取，修改不需重啟；新
export 的環境變數則需要。`kind` 為 `openai`
（OpenAI-compatible）、`anthropic` 或 `mock`。
`base_url` 必須是 https，或僅 localhost 可用 http。

```toml
# OpenAI
[models]
fast = "openai/gpt-4o-mini"          # tools.llm.* 預設
allow = ["openai/*"]                 # 空 = 任何已設定者
[providers.openai]
kind = "openai"
api_key_env = "OPENAI_API_KEY"       # 環境變數名稱，永不是密鑰
# input_cost_per_mtok = 0.15
# output_cost_per_mtok = 0.6
[budgets]
max_llm_calls_per_job = 20
max_concurrent_llm = 4
# max_output_tokens = 4096
```

```toml
# Anthropic
[models]
fast = "anthropic/claude-sonnet-4-5"
allow = ["anthropic/*"]
[providers.anthropic]
kind = "anthropic"
api_key_env = "ANTHROPIC_API_KEY"
```

```toml
# 本地 Ollama（OpenAI-compatible；dummy 環境變數值）
[models]
fast = "local/qwen3:8b"
allow = ["local/*"]
[providers.local]
kind = "openai"
base_url = "http://localhost:11434/v1"
api_key_env = "LOCAL_LLM_KEY"        # export LOCAL_LLM_KEY=dummy
```

```toml
# Mock — 無密鑰試面板／腳本；明確是假的
[models]
fast = "mock/mock"
allow = ["mock/*"]
[providers.mock]
kind = "mock"
```

找不到設定檔、環境變數未設定、或 model 不在
`models.allow` 內時會清楚拒絕 — 不會假造。

## 腳本範例

內附：`scripts/list-terminals.js`、`scripts/fan-out.js`、
`scripts/llm-review.js`。其他形狀（從面板執行）：

```js
// ask — 一個問題，結構化結果
const r = await tools.llm.ask({
  prompt: "Pick the riskiest file to refactor first",
  input: fileList,
});
return r.value;
```

```js
// triage — 分類不受信任的 log 文字（以分隔標記包成資料）
const t = await tools.llm.triage({ input: logTail });
if (t.value.priority === "high" || t.value.priority === "urgent") {
  await tools.herdr.notify({
    title: "herdr-cm triage",
    body: t.value.summary,
  });
}
return t.value;
```

```js
// 在 worktree 中展開 worker，再摘要
const results = await Promise.all(workers.map(async (w) => {
  const s = await tools.herdr.spawn({
    argv: w.argv,
    worktree: { job, worker: w.name },
  });
  return tools.herdr.collect({
    terminal: s.terminal, job, worker: w.name,
  });
}));
const sum = await tools.llm.summarize({
  input: JSON.stringify(results), maxWords: 40,
});
await tools.herdr.notify({ title: "herdr-cm done", body: sum.text });
return { results, costUsd: sum.costUsd };
```
