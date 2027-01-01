# desktop-applet（refs #809）

[English](README.md)

desktop helper 的獨立桌面 face：一個小視窗，含狀態點、
`Desktop · <phase> · <workspace>`、detail 列，以及依 phase
出現的按鈕（Observe / Point / Stop / Resume / Approve /
Decline / Doctor / Details）。

它是**獨立的標準 graphics binary**（Iced，僅 tiny-skia，
無 wgpu），在 AlmaLinux 8 container 中以 dynamic glibc
建置（glibc symbols ≤ 2.28），以 zero-install tarball
發佈。它**不**建進 musl herdr-rtui binary——graphics、
dlopen、NSS、字型與 IME 都留在 terminal binary 之外，
rtui workspace 也 exclude 兩個 applet crates。Applet 是
可選的；沒有它 rtui 照常運作。

拆分：

```text
crates/desktop-applet-core/   pure Rust，無 GUI types、無 I/O
crates/desktop-applet/        獨立 Iced shell（本 crate）
```

Core 決定 phase、顏色（colour wins：error > blocked >
handover > acting > watching > idle）、按鈕，以及按下按鈕
代表哪個 helper op。未來的 libcosmic shell 可畫同一個
view model。

## Helper protocol

Helper 擁有 session 與 gate；applet 只是 face，永不直接
以 MCP 連 DeskDive。

- State：每 500 ms poll
  `~/.config/herdr-rtui/mods/deskdive/state.json`
  （schema 版本化；unknown major = 具名 unavailable +
  upgrade 動作；stale live state = 具名 unavailable）。
  `--state <path>` 可覆寫。
- Ops：argv-only exec 既有 helper
  （`mods/deskdive/helper.py`，discovery 為 config →
  applet 旁 → rtui home），無 shell、argv 無 token。
- Observe-only slice：Observe / Stop / Doctor 對應既有
  helper ops。Point / Resume / Approve / Decline 在
  helper 長出這些 ops 前為**具名 unavailable**——Approve
  會帶 state 中確切的 plan id + hash，永不捏造 plan。
  不做任何 actuation。

Helper 或 DeskDive 缺席時是具名 unavailable 狀態 + next
action，永不是 bare command-not-found。

## 執行

```sh
tar -xzf desktop-applet-rhel8-x86_64.tar.gz -C ~/bin
~/bin/desktop-applet            # 視窗；關閉只是隱藏
~/bin/desktop-applet            # 再跑一次：重開同一 process
~/bin/desktop-applet --doctor   # 具名 checks，exit = 最差 check
~/bin/desktop-applet --version  # dev stamp 帶 PR number
```

按鍵：Esc 隱藏（process 繼續跑）、`o` observe、`s` stop、
有 Resume 時 `r` resume。無 global hotkey；永不偷其他
app 的打字。Always-on-top 為 config opt-in，預設關。
視窗位置會記住。

Config `~/.config/herdr-rtui/desktop-applet.json`：
`{"helper": "...", "state": "...", "deskdive": "...",
"always_on_top": false, "x": 0, "y": 0}`——全部可選。

Runtime 需求（dlopen，永不出現在 `ldd`；`--doctor`
`x11-libs` 逐一具名缺席者）：`libX11.so.6`、
`libX11-xcb.so.1`、`libxcb.so.1`、`libXcursor.so.1`、
`libXi.so.6`、`libxkbcommon.so.0`、
`libxkbcommon-x11.so.0`（winit dlopen；
缺席時 `--doctor` 具名）、display，以及 CJK 標籤用的
CJK 字型（找不到時 doctor 警告）。`--fixture <phase>`
顯示具名 fixture state 供截圖；不跑 helper。

UNVERIFIED：真實 RHEL 8 機器、該機 libxkbcommon、
COSMIC/Wayland/IME、真實 DeskDive session。
