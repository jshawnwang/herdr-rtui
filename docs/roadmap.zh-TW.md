# Roadmap（路線圖）

[English](roadmap.md) | **繁體中文**

GUI 很好，但我們是 CLI 派的。終端機優先，mod 驅動 —
daemon 是大腦；TUI、web、desktop 是它的 face。

誠實標示：**已出貨** = 已合併進 tree；**roadmap** = 規劃中、
尚未出貨；**UNVERIFIED** = 尚無真實執行證明。

## 0.3.0 — DeskDive base（開發中，尚未發布）

最新正式版是 v0.2.15。尚無 0.3.0 tag/npm。

已在 tree 中（refs #811）：

- DeskDive v0.5.2 以 crate 形式 vendored 於
  `crates/vendor/deskdive/` — pin/sync log、編號 local
  patches、licenses 保留。不用養 fork。
- Ratatui 0.30 + crossterm 0.29；現有 TUI 不變，維持
  static musl binary、無 GUI stack。
- Headless daemon 以 `desktop` Cargo feature import
  vendored crate：plain `--headless` 自動嘗試 HUD
  （`--desktop` 明確、`--no-desktop` 關閉，refs #839），把 rtui 階段
  （COMMAND/HANDOVER/BLOCKED，來自 daemon 狀態）顯示在
  桌面 HUD 上。僅觀察/階段，無操作。
- CI 含 AlmaLinux 8 daemon build proof（glibc ≤ 2.28）；
  musl thin build 具名 desktop feature unavailable。
- 合併 base 上的 TUI 真實執行證據：真實 hc panes、
  COMMAND pill、TYPE 打字不被偷、stack panes。

UNVERIFIED：真實桌面執行、Wayland/COSMIC portal、IME、
Windows/macOS/Android 桌面介面、真實顯示器上的 HUD label
位置、daemon tarball 打包。

架構，從你坐的位置（Rio）往下 — 每個 block 左上角是誰的、
做什麼寫在下面；底部 block 分開，face 可替換：

```text
Rio · 你坐的位置 — 你的終端機，打字永不被偷
├─ ours · TUI face — 下面是 Ratatui，Zellij style 只在這裡
├─ ours · web face — dashboard、declarative cards
└─ DeskDive vendored · desktop face — HUD 階段，僅觀察
ours · daemon 大腦 — 一個大腦，每個 face 渲染它
   （QuickJS mods 移入 core：roadmap，尚未出貨）
├─ upstream · herdr-core (hc) — live terminals + agents
└─ roadmap · Pi built-in — agent 在 daemon QuickJS 內，尚未出貨
```

## 下一步（roadmap，尚未出貨）

1. **QuickJS 移入 daemon core。** Mods 在 daemon 端執行；
   各 face（TUI、web、desktop）渲染 declarative panels。
   Face 裡不跑 JS。
2. **Thin TUI face。** TUI 成為 daemon 的一個 face，與 web、
   desktop 並列 — 同樣的 panes、同樣的 mods、每個 surface，
   降級誠實具名。
3. **Pi built-in。** Agent runtime 在 daemon QuickJS 內，
   tools 由 host 端注入；keys 不離開 host。
4. **桌面眼睛/雙手 slices。** 先觀察、標註，再以明確同意
   操作 — 每個 slice 靠真實執行掙得，絕不拿 demo 冒充真實。

## 不動的原則

- 鍵盤優先、滑鼠友善、打字永不被偷。
- 空間很貴：每個 cell 都要掙得它的位置。
- 階段/模式真相明確，絕不猜測。
- 邊界相容（config、mod API、hc）；內部是我們自己的
  產品模型。
- 品質勝於速度：ready-to-review 前要有真實執行證據，
  UNVERIFIED 明說。
