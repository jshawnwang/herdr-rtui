# hc-tailscale design: prototype now, upstream-able later

Status: prototype in this repo (refs #310). Upstream design issue:
[herdrdev/herdr-core#644](https://github.com/herdrdev/herdr-core/issues/644)
— Tailscale as a machine route in `hc` (`hc machine add --tailscale
<host>`), beside the SSH and network/invite routes. This document is
the bridge's contract and the exact path for it to move in-core.
Written in upstream docs style; maintainer decisions are listed at
the end, not assumed.

## Model

Peer machine: opt-in tailnet listener, WhoIs allowlist, then hc RPC.
Local machine: local hc dials the peer and presents it as a machine;
clients keep talking to local hc over the Unix socket, unchanged.

The prototype splits that model at the only seam current hc allows:
the peer side is a standalone bridge proxying raw bytes to the local
hc socket, because hc 0.1.23 has no listener or per-connection
identity to attach authorization to. Everything else — names, config,
error shape, audit fields — already uses the proposed upstream
surface so the move in-core is a relocation, not a redesign.

## Wire contract (v1, prototype)

- TCP to `host:7420` (configurable port). One TCP connection per hc
  socket connection; plain JSON-RPC lines, framed `terminal.attach`,
  and events connections are indistinguishable bytes.
- Before any byte is proxied, the peer is identified by tailscaled
  LocalAPI WhoIs and checked against the allowlist. Deny (including
  unknown identity): one JSON-RPC error line, then close:

  ```json
  {"jsonrpc":"2.0","id":null,"error":{"code":-32000,"message":"denied by hc-tailscale allowlist","data":{"kind":"denied","hint":"…"}}}
  ```

  Error shape follows herdr-core `rpc.rs` (`code` + `data.kind` /
  `data.hint`); `denied` is the kind already used upstream for
  network-peer refusals. Allowed-but-no-core is `kind:
  "unavailable"`, also an existing upstream kind.
- No hello/version handshake in v1. A pre-RPC hello line would break
  plain and framed clients that expect the socket byte stream, so
  the handshake is proposal-only (below) until both ends are hc.

## Config contract

`[tailscale]` table, TOML, keys: `enabled` (default false), `bind`
(tailnet IP, optionally `:port`; no safe default), `port` (default
7420), `socket`, `session`, `whois_socket`, `allow_users`,
`allow_devices`, `allow_tags`, `allow_capabilities`. Snake_case,
matching herdr-core `config.rs` key style; unknown keys error.
Prototype file: `~/.config/hc-tailscale/config.toml`; proposed
in-core home: the same table in `~/.config/herdr-core/config.toml`
(the prototype already reads it there as a fallback). CLI mirrors
the proposed surface: `enable`, `status`, `allow user|device|tag|
capability <value>`; `serve` is prototype-only (in-core, the core
process is the listener).

Bind safety is part of the contract: unspecified bind refused,
empty allowlist refused, non-tailnet bind warned, loopback labelled
test-only. Funnel is never a supported exposure.

## Authentication

The local hc socket has no auth and needs none: same-account Unix
socket, 0700 directories, one-time-pass-free trust. Crossing the
network with shell-equivalent RPC is different, so auth is required
here — and the primary auth is **Tailscale identity, not a
password**: WhoIs (user / device / tag / capability) checked against
the allowlist on every connection. No long-lived shared password, no
per-connection OTP. Revocation is removing the allowlist entry (and,
later, the pinned key): `hc tailscale allow --remove …`, effective
on the next connection. Roles (read-only vs full) are a later slice
on top of the same identity.

### Pairing (bootstrap UX, design only)

Manual allowlist editing is the friction; a one-time pairing code
removes it without becoming a credential:

```sh
# on the peer, at its terminal:
hc tailscale pair            # shows a short-lived single-use code / QR
# on the local machine:
hc machine add --tailscale box.tailnet.ts.net --pair <code>
```

Success records the dialing side's WhoIs identity — and, in-core, its
public key pinned — into the peer's allowlist, then invalidates the
code. Properties required: short TTL (minutes), single use,
rate-limited attempts, constant-shape failure, audit-logged (issued /
succeeded / failed / expired, with the identity recorded). The code
proves terminal access to the peer at pair time; after that, WhoIs
identity is the auth, and the code is worthless. It is never asked
per connection.

Prototype status: **design + schema reservation only.** The config
reserves `[tailscale.pairing]` and `allow_public_keys`; setting
either makes `serve` refuse rather than imply a check that does not
happen, `hc-tailscale pair` says so plainly, and `status` reports it.
Implementing pairing needs the in-core dialing side
(`machine add --tailscale`) to pair with, so it is a follow-up, not
part of the bridge slice.

## Audit contract

One line per connection decision: unix time, peer `ip:port`, WhoIs
identity (user, device, tags, capabilities), `allow`/`deny`, reason
(matched dimension, or why not). In-core this gains method class per
connection; the identity fields stay, and pairing events (issued / succeeded /
failed / expired) join the same log with the recorded identity.

## Hello/version handshake (proposal, not implemented)

When both ends are hc, the dialing core should learn what it reached
before trusting it as a machine: peer core version, protocol
generation, session name, and the node identity the listener
believes it is, checked against the identity pinned at
`machine add` time (so a reassigned MagicDNS name cannot silently
become a different machine). Shape options: a first JSON-RPC call
(`tailscale.hello` / reuse of an existing hello if the framed
`hc connect` handshake generalizes) rather than a new framing.
Mixed-version behavior — old peer, new dialer and vice versa — is a
maintainer decision. The raw-proxy prototype cannot do this without
parsing RPC, which is exactly the limitation the in-core design
removes.

## Upstream landing path

Crate layout today: `crates/hc-tailscale` with a library
(`config`, `allowlist`, `whois`, `proxy`, `audit`, `platform`) and a
thin binary adapter (`main.rs`: CLI parsing and wiring only).
Dependencies are herdr-core's own (`serde`, `serde_json`, `toml`
with `parse`+`serde`); no TUI/client dependencies; Apache-2.0, no
per-file headers, matching upstream. OS code sits behind
`platform/` with no `cfg` in shared code, per upstream rules;
deciding code (`config`, `allowlist`) is IO-free and unit-tested.

Move in-core, file by file:

- `config.rs` → a `tailscale` field/table in herdr-core `config.rs`
  (same keys; `socket`/`session`/`whois_socket` may drop if core
  already knows them).
- `allowlist.rs`, `whois.rs`, `audit.rs` → `crates/herdr-core/src/
  tailscale/` (or a sibling crate if the maintainer prefers);
  WhoIs gains the Windows named-pipe transport in `platform/`.
- `proxy.rs` → replaced, not moved: the listener hands accepted
  connections to RPC dispatch with the WhoIs identity attached,
  enabling per-method authorization (read-only vs `terminal.send`
  vs `machine.exec`) that a byte proxy cannot do. The accept →
  WhoIs → allowlist → error-line sequence carries over as-is.
- `platform/unix.rs` socket discovery → deleted (core knows its own
  socket); LocalAPI HTTP-over-Unix-socket → `platform/`.
- `main.rs` → deleted; `enable`/`status`/`allow` merge into
  `cli.rs` as `hc tailscale …` (clap derive there; the prototype
  hand-rolls parsing to avoid adding clap to this workspace), and
  `machine add --tailscale` joins the route abstraction in
  `remote/`/`network/` beside SSH/invite, including shadowed-peer
  resolution.

## Deliberate divergences (prototype-only)

- Standalone daemon + raw byte proxy (no per-method authz): forced
  by current hc; the in-core design replaces it.
- `serve` subcommand and prototype config path: exist only because
  there is no core process to own the listener yet.
- Hand-rolled CLI parsing instead of clap: keeps this workspace's
  dependency set unchanged; upstream `cli.rs` replaces it anyway.
- Edition 2021 (this workspace) vs upstream 2024: code avoids
  edition-specific idioms so the bump is mechanical.
- Audit timestamps are unix seconds (no `time` crate here);
  upstream already depends on `time` and can format properly.

## Maintainer questions (before hardening)

1. Naming: `hc tailscale enable|status|allow` and
   `machine add --tailscale` — or does this fold into `network`
   naming? Is `allow_*` the right allowlist key shape, or one
   `allow = [...]` list with prefixes?
2. Port: fixed default 7420, or advertised in the machine record?
   Who owns the number if it collides with another herdr service?
3. Authorization v1: allowlist-only (full RPC) or read-only/full
   roles from day one? Which methods are in each class?
4. Hello handshake: new method, reuse framed-connect hello, or
   none? Mixed-version behavior?
5. Identity pinning on the dialing side: pin node key, node ID, or
   user+device at `machine add`? What does a mismatch look like?
6. Windows/macOS WhoIs transports and their test story; is
   Linux-first acceptable for a first upstream slice?
7. Does the listener live in the core process or a supervised
   child, given a network-facing parser in the shell-holding
   daemon is the main security-review cost?
