//! hc-tailscale: prototype peer-side Tailscale bridge for herdr-core.
//!
//! Listens on one tailnet address, asks tailscaled who the peer is
//! (LocalAPI WhoIs), checks an allowlist, and then proxies raw bytes to
//! the local hc Unix socket. It never parses RPC: plain JSON-RPC lines,
//! framed `terminal.attach`, and a second events connection all pass
//! through unchanged. The wire contract is simply the hc RPC byte
//! stream over TCP `host:port` (default port 7420).
//!
//! Long term this belongs inside herdr-core as a machine route
//! (`hc machine add --tailscale <host>`), where the byte proxy is
//! replaced by RPC dispatch with the peer identity attached. The
//! modules here are shaped for that move: deciding code (config,
//! allowlist) is separate from IO (whois, proxy), OS specifics live in
//! [`platform`], and names (`[tailscale]` config, `enable`/`status`/
//! `allow`) match the proposed upstream surface. See
//! `docs/hc-tailscale-design.md`.

pub mod allowlist;
pub mod audit;
pub mod config;
pub mod platform;
pub mod proxy;
pub mod whois;
