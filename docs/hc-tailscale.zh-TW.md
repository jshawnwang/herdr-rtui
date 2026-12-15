# hc-tailscale（原型 bridge）

[English](hc-tailscale.md) · 設計文件：[hc-tailscale-design.md](hc-tailscale-design.md)（英文）

`hc-tailscale` 是跑在 `hc`（herdr-core）那台機器上的小型原型 daemon。
它只監聽**一個 tailnet 位址**，向 tailscaled 詢問每個連入 peer 的身分
（LocalAPI WhoIs），檢查 allowlist，然後把**原始 bytes** 轉送到本機
hc Unix socket。它完全不解析 RPC。

長期而言，Tailscale 支援應該住在 herdr-core 裡面——本機 hc 用
`hc machine add --tailscale <host>` 加入 peer、peer 端 hc 跑 opt-in
tailnet listener、client 不用改。該設計已在上游提案：
[herdrdev/herdr-core#644](https://github.com/herdrdev/herdr-core/issues/644)；
這個 bridge（refs #310）讓 peer 端在上游落地前就能對現行 hc 做
end-to-end 測試，並固定 wire contract。

這只是 **peer/server 端**。它不是 client、不是 Android app，也不是
herdr-rtui 的 transport 變更。

## 介面 contract

**TCP `host:port` 上的原始 hc RPC byte stream**（預設 port 7420）。
Plain JSON-RPC lines、framed `terminal.attach`、第二條 events 連線
全部原樣通過，一條 TCP 連線對一條 hc socket 連線。被拒絕的 peer 會
收到一行 JSON-RPC error（`data.kind = "denied"`）然後連線關閉。
這就是本機 hc（或 fallback TCP client）要 dial 的全部 contract。

Port 7420 是好記、避開常見服務的預設值，不是正式註冊的 port。
衝突時用 `port` 改掉。

## 安全模型——先讀這段

- **hc RPC 等同 shell。** 被放行的人可以用你的帳號跑指令、讀
  terminal、送輸入。只 allowlist 你願意給 shell 的身分。
- **Allowlist 是主要的門。** Allowlist 全空 = bridge 拒絕啟動。
  Peer 身分不明 = 拒絕。沒有 allow-everyone 模式。
- **只 bind 一個 tailnet IP，永遠不要 `0.0.0.0`。** Bridge 會拒絕
  unspecified bind；非 tailnet bind 會大聲警告；loopback 會標示為
  partial/test only。
- **Tailnet ACL 是第二道門。** 限制誰能碰到這個 port（範例在下）。
  預設 allow-all tailnet policy 表示 tailnet 上每台裝置都能碰到
  port 並被 allowlist 檢查——請收緊它。
- **永遠不要用 Tailscale Funnel。** Funnel 把 port 暴露到公開
  網際網路；allowlist 不是設計來面對它的。
- **Auth 是 Tailscale 身分，不是密碼。** 本機 socket 不需要 auth
  （同一帳號）；跨網路時，每條連線都檢查 WhoIs + allowlist。
  沒有共用密碼、沒有 per-connection code。用
  `hc-tailscale allow --remove user <login>` 撤銷。One-time
  pairing code 目前只有設計（見設計文件）；`hc-tailscale pair`
  會明說，不假裝可用。
- **Audit log：** 每條連線一行 stderr——時間、peer 位址、WhoIs
  身分、allow/deny、原因。在 systemd 下會進 journal。

## 安裝（原型）

尚無正式 release；從這個 repo build：

```sh
cargo build --release -p hc-tailscale
install -m755 target/release/hc-tailscale ~/.local/bin/
```

目前只有 Unix（Linux 已驗證；macOS 未測試，Windows 未實作——
那邊的 tailscaled LocalAPI 是 named pipe）。

## 設定

設定是 TOML 的 `[tailscale]` table——和提案中 herdr-core
`~/.config/herdr-core/config.toml` 相同的 table 與 keys，所以檔案
之後可以原樣併入上游。原型讀 `~/.config/hc-tailscale/config.toml`
（或 `--config <path>`）；該檔案不存在時，改讀 herdr-core config
裡的 `[tailscale]` table 作為 fallback。

```toml
[tailscale]
enabled = true
bind = "100.64.0.1"          # 這台機器的 tailnet IP：tailscale ip -4
port = 7420
# socket = "/run/user/1000/herdr-core/default.sock"  # 預設：自動探索
# session = "default"        # 預設：$HC_SESSION，否則 "default"
# whois_socket = "/var/run/tailscale/tailscaled.sock"
allow_users = ["someone@example.com"]
allow_devices = ["phone.example.ts.net"]
allow_tags = ["tag:phone"]
allow_capabilities = ["example.com/cap/hc"]
```

任一維度（user / device / tag / capability）符合就放行。未知 key
會報錯，打錯字不會默默放寬或收窄這道門。

也可以用指令，名稱對應提案中的上游
`hc tailscale enable|status|allow` 介面：

```sh
hc-tailscale enable --bind "$(tailscale ip -4)"
hc-tailscale allow user someone@example.com
hc-tailscale status
hc-tailscale serve            # 前景執行；systemd unit 在下
```

`enable`/`allow` 會重寫原型 config 檔案（註解會遺失）。它們永遠
不寫入 herdr-core 的 config。

Socket 探索比照 herdr-rtui：明確的 `socket`/`--socket`（權威，
不 fallthrough）、否則 `$HC_SOCKET`、否則 herdr-core config 的
`socket`、否則 `$XDG_RUNTIME_DIR`、`$TMPDIR`、`/run/user/<uid>`、
`~/.local/state/herdr-core/<session>/` 底下的 session 路徑。
hc 連不上時，被放行的 peer 會收到 `kind = "unavailable"` 的
error line，而不是掛著的連線。

## Tailnet ACL（第二道門）

最小權限 grant 範例——只有你的 user（或 tagged 裝置）能碰到這台
機器的 bridge port。名稱請自行調整；這是示意，不是可直接貼上的
policy：

```json
{
  "grants": [
    {
      "src": ["someone@example.com"],
      "dst": ["tag:hc-host"],
      "ip": ["tcp:7420"]
    }
  ]
}
```

把 hc 機器 tag 成 `tag:hc-host`，其他維持預設 deny，不要加
Funnel/`funnel` attribute。

## systemd user unit

```ini
# ~/.config/systemd/user/hc-tailscale.service
[Unit]
Description=hc-tailscale bridge (prototype)
After=network-online.target

[Service]
ExecStart=%h/.local/bin/hc-tailscale serve
Restart=on-failure

[Install]
WantedBy=default.target
```

```sh
systemctl --user daemon-reload
systemctl --user enable --now hc-tailscale
journalctl --user -u hc-tailscale -f   # audit log
```

## 限制 / UNVERIFIED

- 真實 tailnet 那段 UNVERIFIED：已用 mock WhoIs + mock hc 測試，
  也用真實 hc 0.1.23 經 loopback 測試（partial）。在真實 tailnet
  host 上用真實 tailscaled WhoIs 跑過之前，不要依賴它。
- 沒有 per-method 授權：放行 = 完整 RPC。該粒度是 in-core 設計
  的工作（在 RPC dispatch 附上身分）。
- 尚無 hello/version handshake（提案在設計文件；現在加會弄壞
  plain/framed client）。
- macOS 未測試；Windows 未實作。
- 一個 bridge 對一個 hc session/socket；不同 session 跑不同
  instance（不同 port/config）。
