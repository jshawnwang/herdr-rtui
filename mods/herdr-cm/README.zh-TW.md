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
關閉、前景色 `CM○` 開啟/idle 且 hc live、綠色 `CM●`
handover subagent 執行中、黃色 `CM⇅` 已交回／waiting
human input（任何按鍵/點擊即 acknowledge）、黃色 `CM!`
開啟但 hc 未 live（demo／無 hc — job 無法執行）、紅色
`CM×` error。ASCII icons 設定：`CMo`／`CM*`／`CMv`／
`CM!`／`CMx`。顏色與形狀同時表達狀態；不顯示 job 數量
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
  會清楚拒絕 — 不會假造。範例：`scripts/llm-review.js`、`scripts/handover.js`。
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
# Groq（免費層、免卡；OpenAI-compatible）— 適合測試。
# 免費額度／model 會變，請以 provider 公告為準。
# Key：console.groq.com/keys，然後在啟動 client 的
# shell 中 export GROQ_API_KEY=...（永不寫入此檔）。
[models]
fast = "groq/openai/gpt-oss-120b"
allow = ["groq/*"]
[providers.groq]
kind = "openai"
base_url = "https://api.groq.com/openai/v1"
api_key_env = "GROQ_API_KEY"
```

零註冊測試選項：Kilo Gateway 免費 model 可免 key
（依 IP 限流；prompt 可能被記錄／用於訓練 — 只送無害
測試資料，永不送密鑰或私人程式碼）：

```toml
[models]
fast = "kilo/kilo-auto/free"
allow = ["kilo/*"]
[providers.kilo]
kind = "openai"
base_url = "https://api.kilo.ai/api/gateway"
# no api_key_env: keyless (a dummy key gets 401)
```

其他免費層同形狀（`kind = "openai"` + 自己的 key 環境
變數）：OpenRouter `:free` models
（`base_url = "https://openrouter.ai/api/v1"`）與 Gemini
（`base_url =
"https://generativelanguage.googleapis.com/v1beta/openai/"`；
免費層 prompt 可能被用於訓練）。Groq/OpenRouter/Gemini 的 live 呼叫在此 UNVERIFIED
（未使用任何 key）；Kilo 已免 key live 測試（見下）。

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

## 如何呼叫

最小註解範例 — 複製一個、改參數即可。每個呼叫都要
`await`；失敗會 throw（demo／無設定／無 key 清楚拒絕，
不假造）。LLM 呼叫共用回傳形狀
`{text, value?, model, usage, costUsd}`（有 schema 時
`value` 為結構化結果）。

```js
// spawn worker terminal -> {terminal, ...}
const s = await tools.herdr.spawn({ argv: ["sh", "-c", "make test"] });
// 等待真實完成 -> {exit_code, ...}
const w = await tools.herdr.wait({ terminal: s.terminal });
// 讀尾端輸出（有上限）-> {status, text, ...}
const seen = await tools.herdr.inspect({ terminal: s.terminal, lines: 40 });
// 通知人 -> {delivered, ...}
await tools.herdr.notify({ title: "done", body: "exit " + w.exit_code });
// 在新 worktree 中 spawn（path/branch 由 host 推導）
const s2 = await tools.herdr.spawn({ argv: ["sh", "-c", "make"],
  worktree: { job: "fix1", worker: "a" } });  // -> {terminal, worktree:{path, branch}}
```

```js
// ask：一個問題 -> {text, value?, model, usage, costUsd}
const a = await tools.llm.ask({ prompt: "Name one risk", input: text });
// summarize -> {text, model, usage, costUsd}
const sum = await tools.llm.summarize({ input: logTail, maxWords: 30 });
// triage -> value: {category, priority, summary, nextAction}
const t = await tools.llm.triage({ input: logTail });
// review diff -> value: {verdict, summary, findings:[{severity, message}]}
const r = await tools.llm.review({ diff });
```

LLM 呼叫可選：`model: "provider/model"`（須通過
`models.allow`）、`schema: {...}` 自訂結構化 `value`。
不可信的 `input`/`diff` 會被界定為資料。

## 腳本範例

內附：`scripts/list-terminals.js`、`scripts/fan-out.js`、
`scripts/llm-review.js`、`scripts/groq-ask.js`、
`scripts/doctor.js`。

doctor.js — 簡單的魔法範例，也是為什麼 codemode：`scripts/doctor.js`（也是
面板的 **Run example script**；`scripts/groq-ask.js` 是
單 worker 版）。一個腳本、多種工具：迴圈／平行／分支由
程式碼做，LLM 只用在需要判斷的地方，結果是結構化且有
上限，不是畫面傾印。步驟：1) 把上面的 Groq（或 Kilo）
設定放進 `~/.config/herdr-cm/config.toml`；2) 在啟動
shell export key 環境變數（`GROQ_API_KEY=...`；Kilo
不需 key — 省略 `api_key_env`）；3) 啟用 herdr-cm（`Ctrl+B` 再按
`m`）— hc live 時綠色 `CM●`；4) 點 **Run example
script**。它平行 fan-out 3 個 worker（disk／memory／
uptime 檢查，真實 terminal）、等待並收集有上限的輸出、
在程式碼中分支、請 LLM 給結構化 triage verdict、只在 high priority 時通知，
並回傳 `{workers: [{name, exitCode}], failed, verdict,
model, usage, costUsd}`。無設定、無 key 或 demo 時清楚
拒絕 — 不假造。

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

### Magic example: handover（交接）

**你不用準備任何 JS，而且你一直在 loop 裡。** Handover
是內建動作：只要 config，然後由你在 herdr-cm 面板按
**Run handover** 觸發/批准。Codemode 用 brief 跑 subagent
B，B 的結果再交接回你（notify + brief），**由你決定下一步**
— 永遠不是全自動。Human → subagent → human，不用複製
貼上、不遺失 context。

友善 = 明確的 control transfer + brief + notify +
resume。States：**agent working** → **waiting-human**
（blocked / 需要你，你會收到 notify）→ **human driving**
（由你決定/指揮）→ **resumed**（subagent 依 brief 繼續）。
Subagent 在自己的 terminal 用 structured brief 跑
（不是 worktree，除非 agent argv 自己使用）；result
brief 回到你手上。不用複製貼上。

```toml
# ~/.config/herdr-cm/config.toml
[agents.a]
argv = ["my-agent", "--task", "fix the parser"]
[agents.b]
argv = ["other-agent"]
[handover]
from = "a"
to = "b"
# model = "provider/model"   # 可選；預設 models.fast
```

另外需要已設定好的 LLM provider（見上方 Config）來寫
brief。面板讀取與 host `llmComplete` 相同的 host-resolved
config 檔（`$HERDR_CM_HOME`，否則
`$XDG_CONFIG_HOME/herdr-cm`，否則 `~/.config/herdr-cm`），
並顯示 `config: ok … · handover a→b`。有 config = strict：
`from`/`to` 打錯會在 spawn 前 reject。完全沒有
`[agents.*]`/`[handover]` config？面板標示
`handover a→b (stand-ins)` 並使用無害的 stand-in shell
指令。Demo / 無 LLM provider/model 會在 preflight
reject，spawn A 之前。

流程：你觸發 → spawn A → wait → inspect capped tail →
LLM 寫出 structured brief `{done, todo, risks, next}` →
用 `HERDR_CM_BRIEF` env spawn B（永遠不字串內插進 shell
指令行）→ B 完成 → notify `handover A -> B -> you` +
面板顯示 structured result（brief + B output）→ 由你
決定下一步。B 之後不會自動繼續。

Status hint（同一個 3-cell slot）：綠色 `CM●` subagent
執行中、黃色 `CM⇅` waiting human input（任何按鍵/點擊
acknowledge）、前景色 `CM○` on/idle、dim `CM○` off、
紅色 `CM×` error（`CM!` = hc not live）。
ASCII icons：`CM*` / `CMv` / `CMo` / `CMx`。

內部（可選閱讀）：內附 JS 在 `lib/handover.js`；
`scripts/handover.js` 是同一流程的 annotated how-to-call
範例。你永遠不需要寫或改它們。
