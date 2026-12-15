# hc-tailscale (prototype bridge)

[繁體中文](hc-tailscale.zh-TW.md) · Design: [hc-tailscale-design.md](hc-tailscale-design.md) (English)

`hc-tailscale` is a small prototype daemon for the machine that runs
`hc` (herdr-core). It listens on **one tailnet address**, asks
tailscaled who each connecting peer is (LocalAPI WhoIs), checks an
allowlist, and then proxies **raw bytes** to the local hc Unix socket.
It never parses RPC.

Long term, Tailscale support belongs inside herdr-core itself — a
local hc adding a peer with `hc machine add --tailscale <host>`, the
peer hc running an opt-in tailnet listener, clients unchanged. That
design is proposed upstream in
[herdrdev/herdr-core#644](https://github.com/herdrdev/herdr-core/issues/644);
this bridge (refs #310) makes the peer side testable against current
hc before upstream lands, and pins the wire contract.

This is the **peer/server side only**. It is not a client, not an
Android app, and not a transport change in herdr-rtui.

## Interface contract

**Raw hc RPC byte stream over TCP `host:port`** (default port 7420).
Plain JSON-RPC lines, framed `terminal.attach`, and a second events
connection all pass through unchanged, one TCP connection per hc
socket connection. A denied peer receives one JSON-RPC error line
(`data.kind = "denied"`) and the connection closes. That is the whole
contract a local hc (or a fallback TCP client) dials.

Port 7420 is a memorable default chosen to avoid common services; it
is not a registered assignment. Change it with `port` if it conflicts.

## Security model — read this first

- **hc RPC is shell-equivalent.** Anyone admitted can run commands,
  read terminals, and send input as your account. Only allowlist
  identities you would trust with a shell.
- **The allowlist is the gate.** Empty allowlist = the bridge refuses
  to start. Unknown peer identity = denied. There is no
  allow-everyone mode.
- **Bind one tailnet IP, never `0.0.0.0`.** The bridge refuses
  unspecified binds; a non-tailnet bind warns loudly; loopback is
  labelled partial/test only.
- **Tailnet ACL is the second gate.** Restrict who can even reach the
  port (example below). The default allow-all tailnet policy means
  every device on your tailnet can reach the port and be checked
  against the allowlist — tighten it.
- **Never use Tailscale Funnel** for this. Funnel exposes the port to
  the public internet; the allowlist was not designed to face it.
- **Auth is Tailscale identity, not a password.** The local socket
  needs no auth (same account); across the network, WhoIs +
  allowlist is checked on every connection. No shared password, no
  per-connection code. Revoke with
  `hc-tailscale allow --remove user <login>`. One-time pairing codes
  are design-only for now (see design doc); `hc-tailscale pair`
  says so instead of faking it.
- **Audit log:** one stderr line per connection — time, peer address,
  WhoIs identity, allow/deny, reason. Under systemd it lands in the
  journal.

## Install (prototype)

No formal release yet; build from this repo:

```sh
cargo build --release -p hc-tailscale
install -m755 target/release/hc-tailscale ~/.local/bin/
```

Unix only for now (Linux verified; macOS untested, Windows
not implemented — tailscaled LocalAPI there is a named pipe).

## Configure

Config is TOML with a `[tailscale]` table — the same table and keys
proposed for herdr-core's `~/.config/herdr-core/config.toml`, so the
file can merge upstream unchanged. The prototype reads
`~/.config/hc-tailscale/config.toml` (or `--config <path>`); if that
file is absent, a `[tailscale]` table in herdr-core's config is read
as a fallback.

```toml
[tailscale]
enabled = true
bind = "100.64.0.1"          # this machine's tailnet IP: tailscale ip -4
port = 7420
# socket = "/run/user/1000/herdr-core/default.sock"  # default: discovery
# session = "default"        # default: $HC_SESSION, else "default"
# whois_socket = "/var/run/tailscale/tailscaled.sock"
allow_users = ["someone@example.com"]
allow_devices = ["phone.example.ts.net"]
allow_tags = ["tag:phone"]
allow_capabilities = ["example.com/cap/hc"]
```

Any one matching dimension (user / device / tag / capability) admits
the peer. Unknown keys are an error, so a typo cannot silently widen
or narrow the gate.

Or use the commands, which mirror the proposed upstream
`hc tailscale enable|status|allow` surface:

```sh
hc-tailscale enable --bind "$(tailscale ip -4)"
hc-tailscale allow user someone@example.com
hc-tailscale status
hc-tailscale serve            # foreground; systemd unit below
```

`enable`/`allow` rewrite the prototype config file (comments are
lost). They never write into herdr-core's config.

Socket discovery mirrors herdr-rtui: explicit `socket`/`--socket`
(authoritative, no fallthrough), else `$HC_SOCKET`, else herdr-core
config `socket`, else session paths under `$XDG_RUNTIME_DIR`,
`$TMPDIR`, `/run/user/<uid>`, `~/.local/state/herdr-core/<session>/`.
If hc is not reachable, an allowed peer gets a `kind = "unavailable"`
error line instead of a hanging connection.

## Tailnet ACL (second gate)

Least-privilege grant example — only your user (or a tagged device)
may reach this machine's bridge port. Adapt names; this is an
illustration, not a copy-paste policy:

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

Tag the hc machine `tag:hc-host`, keep the default deny for
everything else, and do not add a Funnel/`funnel` attribute.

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

## Limits / UNVERIFIED

- Real-tailnet leg UNVERIFIED: tested with mock WhoIs + mock hc, and
  with real hc 0.1.23 over loopback (partial). Needs a run on a real
  tailnet host with real tailscaled WhoIs before anyone relies on it.
- No per-method authorization: admitted = full RPC. That granularity
  is the in-core design's job (identity at RPC dispatch).
- No hello/version handshake yet (proposal in the design doc; adding
  one now would break plain/framed clients).
- macOS untested; Windows not implemented.
- One bridge per hc session/socket; run separate instances (separate
  ports/configs) for separate sessions.
