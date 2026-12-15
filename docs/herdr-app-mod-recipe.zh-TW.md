# 同時支援 herdr-app 與 herdr-rtui 的 mod — recipe

來自 `gameboy` 出貨經驗（#292/#323/#326）。Pattern 來源：
herdr-app 內建 mods（`agents`、`changes`、
`workspace-status`）— 學 pattern，不抄 code。

## 對齊 pattern

- `theme()`（from `herdr`）：`background/foreground/border/
  raised/hover/dim/muted`。Chrome 顏色不寫死
  （內容顏色如遊戲 palette 是自己的）。
- Header：`h_flex().h(42).px(14).gap(8).items_center()
  .border_b(1).border_color(t.border)`，標題
  `font_semibold`，小 chip（`px5 py1 rounded4 border_1
  text_size(10) text_color(t.muted)`），dim 狀態。
- 字級 11–13px；padding px 8–14；gap 6–9。
- 控制項用 div chip，不用 `Button`：
  `div().id(..).px(8).py(4).rounded(7).bg(t.raised)
  .hover(s => s.bg(t.hover)).cursor_pointer()
  .text_size(12.5).on_click(..)`。
- Dim footer：`text_size(11).text_color(t.dim)`。
- 空/錯誤狀態要說發生什麼 + 下一步。

## 雙 host shell 規則

- `export default class X extends View`、`init(props, cx)`、
  `render(cx)`。相對 `./` import 兩邊都可。
- Timer：`cx.timer.every(ms, cx => { tick(); cx.notify(); })`。
  `setInterval` 過不了 herdr-app check。`init` 要 guard
  （`if (!state) reset()`）— rtui compat 可能 re-init。
- 繪圖：upstream `cx.paint_path(path, Background.solid(c))`，
  rtui compat `window.paint_path`，用
  `(cx.paint_path || window.paint_path)`。Rect 用
  `PathBuilder.fill().move_to/line_to/close` 百分比座標。
  `add_rect/add_circle` 是 rtui extension，非 upstream。
  全屏 bg rect 在 rtui 會填滿 braille 點 — 只在 upstream 畫。
- `mod.json`：`{"place":"right","size":320,"title":"…",
  "focusable":false}`。Row 要窄到進得了 ~32 cell rtui dock。
- Mod 收不到一般按鍵；只有點擊。無音效。

## 安裝 + check

```sh
cp -r mods/<name> ~/.config/herdr-app/mods/<name>
mv ~/.config/herdr-app/mods/<name>/mod.js \
   ~/.config/herdr-app/mods/<name>/main.js
herdr-app check ~/.config/herdr-app/mods/<name>   # rc0 = 載入
herdr-rtui --snapshot --demo --no-config --mod mods/<name>/mod.js
```

誠實標示：**check 通過 ≠ GUI 驗證**。只有跑起來的
herdr-app 截圖（`herdr-app shot`）才能說 GUI verified，
並註明 exact version。

## GUI shot（headless）

2026-12-15 herdr-app 0.1.21 驗證：Xvfb + lavapipe
（`VK_ICD_FILENAMES=.../lvp_icd.json`）、isolated HOME、
hc on PATH、`pane.split --direction right --mod <name>`、
等待、`herdr-app shot out.png`。Percent path 座標在
upstream 畫不出來；sized relative container
（`div().relative().h(288)`，layer
`.absolute().top(0).left(0).size_full()`）+ pixel 座標可以。

## 常見失敗

- `setInterval is not available` → `cx.timer.every`。
- `cannot resolve module ratatui-shell` → upstream builtins
  是 `gpui-kit/gpui/gpui-base/gpui-shell/gpui-fps/
  gpui-component/herdr` + 自己檔案。
- Check 通過但 GUI 無畫面 → paint_path height 0 / percent
  座標；sized container + pixel 座標。
- Braille 實心塊 → bg rect 畫進 rtui route。
- 狀態一直 reset → `init` 沒 guard。
- `reload stranded cx.timer.every` WARN：rtui reload 已知
  限制；registration guard 一次，接受並列入 PR。
