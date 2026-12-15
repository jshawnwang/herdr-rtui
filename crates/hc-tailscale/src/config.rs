//! `[tailscale]` config, TOML, same table and keys proposed for
//! herdr-core's `~/.config/herdr-core/config.toml`. The prototype reads
//! `~/.config/hc-tailscale/config.toml` (only the `[tailscale]` table
//! is read, so the file can later merge into herdr-core's config
//! unchanged); if that file is absent, a `[tailscale]` table in
//! herdr-core's config is read as a fallback. A missing file means
//! disabled defaults, like upstream `config::load`.

use serde::Deserialize;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};

/// Default TCP port. Chosen to be memorable and unlikely to collide
/// with a common service on a personal machine; not a registered
/// assignment, and configurable (`port`) if it ever conflicts.
pub const DEFAULT_PORT: u16 = 7420;
pub const DEFAULT_WHOIS_SOCKET: &str = "/var/run/tailscale/tailscaled.sock";

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TailscaleConfig {
    /// Opt-in listener, off by default.
    pub enabled: bool,
    /// Tailnet IP to listen on (`tailscale ip -4`), optionally with
    /// `:port`. Required to serve: there is no safe default address,
    /// and `0.0.0.0`/`::` are refused unless explicitly overridden.
    pub bind: Option<String>,
    pub port: u16,
    /// Local hc Unix socket. Default: discovered like herdr-rtui
    /// (`$HC_SOCKET`, session paths); see `platform::socket_candidates`.
    pub socket: Option<String>,
    /// hc session name (default `$HC_SESSION`, else `default`).
    pub session: Option<String>,
    /// tailscaled LocalAPI Unix socket.
    pub whois_socket: Option<String>,
    /// Allowlist. Any one matching dimension admits the peer; an
    /// entirely empty allowlist refuses to start (fail closed).
    pub allow_users: Vec<String>,
    pub allow_devices: Vec<String>,
    pub allow_tags: Vec<String>,
    pub allow_capabilities: Vec<String>,
    /// Reserved for pairing (design only, unimplemented): public keys
    /// pinned at pair time. Non-empty refuses to serve rather than
    /// pretend a check happens.
    pub allow_public_keys: Vec<String>,
    /// Reserved `[tailscale.pairing]` table (design only).
    pub pairing: PairingConfig,
}

/// Reserved pairing schema: one-time code bootstrap that records the
/// peer's WhoIs identity into the allowlist. Not implemented; see
/// docs/hc-tailscale-design.md. `enabled = true` refuses to serve.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PairingConfig {
    pub enabled: bool,
}

impl Default for TailscaleConfig {
    fn default() -> Self {
        TailscaleConfig {
            enabled: false,
            bind: None,
            port: DEFAULT_PORT,
            socket: None,
            session: None,
            whois_socket: None,
            allow_users: Vec::new(),
            allow_devices: Vec::new(),
            allow_tags: Vec::new(),
            allow_capabilities: Vec::new(),
            allow_public_keys: Vec::new(),
            pairing: PairingConfig::default(),
        }
    }
}

#[derive(Deserialize, Default)]
struct FileConfig {
    tailscale: Option<TailscaleConfig>,
}

impl TailscaleConfig {
    pub fn whois_socket(&self) -> PathBuf {
        self.whois_socket
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_WHOIS_SOCKET))
    }

    pub fn allowlist_is_empty(&self) -> bool {
        self.allow_users.is_empty()
            && self.allow_devices.is_empty()
            && self.allow_tags.is_empty()
            && self.allow_capabilities.is_empty()
    }

    /// The address to listen on, with bind safety enforced.
    /// `allow_any_bind` exists for tests only.
    pub fn listen_addr(&self, allow_any_bind: bool) -> Result<SocketAddr, String> {
        let bind = self
            .bind
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                "no bind address: set [tailscale] bind to this machine's tailnet IP \
                 (see `tailscale ip -4`), or pass --bind"
                    .to_string()
            })?;
        let addr = if let Ok(addr) = bind.parse::<SocketAddr>() {
            addr
        } else if let Ok(ip) = bind.parse::<IpAddr>() {
            SocketAddr::new(ip, self.port)
        } else {
            return Err(format!(
                "bind {bind:?}: use a tailnet IP, like \"100.64.0.1\""
            ));
        };
        if addr.ip().is_unspecified() && !allow_any_bind {
            return Err(format!(
                "refusing to bind {addr}: hc RPC is shell-equivalent, so the listener \
                 must be one tailnet IP, never every interface \
                 (--allow-any-bind overrides, for tests only)"
            ));
        }
        Ok(addr)
    }

    /// Loud warnings for a bind address that is not a tailnet address.
    pub fn bind_warnings(&self, addr: SocketAddr) -> Vec<String> {
        match classify(addr.ip()) {
            BindClass::Tailnet => Vec::new(),
            BindClass::Loopback => vec![format!(
                "WARNING: binding loopback {addr} — partial/test only, no tailnet peer can reach this"
            )],
            BindClass::Unspecified => vec![format!(
                "WARNING: binding {addr} (every interface) — tests only, never on a real machine"
            )],
            BindClass::Other => vec![format!(
                "WARNING: bind {addr} is not a tailnet address (100.64.0.0/10 or \
                 fd7a:115c:a1e0::/48); peers on other networks may reach shell-equivalent RPC"
            )],
        }
    }

    /// Fail-closed startup checks for `serve`.
    pub fn check_serve(&self, allow_any_bind: bool) -> Result<SocketAddr, String> {
        if !self.enabled {
            return Err("tailscale listener is disabled: run `hc-tailscale enable` \
                 (sets [tailscale] enabled = true), then `hc-tailscale allow …`"
                .into());
        }
        if self.pairing.enabled || !self.allow_public_keys.is_empty() {
            return Err(
                "pairing is design-only in this prototype ([tailscale.pairing] /                  allow_public_keys are reserved, unimplemented): refusing to serve                  rather than imply a check that does not happen"
                    .into(),
            );
        }
        if self.allowlist_is_empty() {
            return Err(
                "allowlist is empty, refusing to start: add at least one of \
                 allow_users / allow_devices / allow_tags / allow_capabilities \
                 (`hc-tailscale allow user <login>`)"
                    .into(),
            );
        }
        self.listen_addr(allow_any_bind)
    }

    /// Render as a `[tailscale]` TOML table. Used by `enable`/`allow`;
    /// rewrites the whole prototype config file (comments are lost).
    pub fn render(&self) -> String {
        fn list(values: &[String]) -> String {
            let items: Vec<String> = values.iter().map(|v| format!("{v:?}")).collect();
            format!("[{}]", items.join(", "))
        }
        let mut out = String::from("[tailscale]\n");
        out.push_str(&format!("enabled = {}\n", self.enabled));
        if let Some(bind) = &self.bind {
            out.push_str(&format!("bind = {bind:?}\n"));
        }
        out.push_str(&format!("port = {}\n", self.port));
        if let Some(socket) = &self.socket {
            out.push_str(&format!("socket = {socket:?}\n"));
        }
        if let Some(session) = &self.session {
            out.push_str(&format!("session = {session:?}\n"));
        }
        if let Some(whois) = &self.whois_socket {
            out.push_str(&format!("whois_socket = {whois:?}\n"));
        }
        out.push_str(&format!("allow_users = {}\n", list(&self.allow_users)));
        out.push_str(&format!("allow_devices = {}\n", list(&self.allow_devices)));
        out.push_str(&format!("allow_tags = {}\n", list(&self.allow_tags)));
        out.push_str(&format!(
            "allow_capabilities = {}\n",
            list(&self.allow_capabilities)
        ));
        if !self.allow_public_keys.is_empty() {
            out.push_str(&format!(
                "allow_public_keys = {}\n",
                list(&self.allow_public_keys)
            ));
        }
        if self.pairing.enabled {
            out.push_str("\n[tailscale.pairing]\nenabled = true\n");
        }
        out
    }
}

#[derive(Debug, PartialEq)]
pub enum BindClass {
    Tailnet,
    Loopback,
    Unspecified,
    Other,
}

/// Tailscale addresses: 100.64.0.0/10 (CGNAT range) and
/// fd7a:115c:a1e0::/48 (ULA).
pub fn classify(ip: IpAddr) -> BindClass {
    if ip.is_unspecified() {
        return BindClass::Unspecified;
    }
    if ip.is_loopback() {
        return BindClass::Loopback;
    }
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            if o[0] == 100 && (64..128).contains(&o[1]) {
                BindClass::Tailnet
            } else {
                BindClass::Other
            }
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            if s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0 {
                BindClass::Tailnet
            } else {
                BindClass::Other
            }
        }
    }
}

pub fn parse(text: &str, path: &Path) -> Result<TailscaleConfig, String> {
    let file: FileConfig =
        toml::from_str(text).map_err(|e| format!("config {}: {e}", path.display()))?;
    Ok(file.tailscale.unwrap_or_default())
}

/// Missing file means disabled defaults; a broken file is an error
/// (never silently serve with different rules than the file says).
pub fn load(path: &Path) -> Result<TailscaleConfig, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text, path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(TailscaleConfig::default()),
        Err(e) => Err(format!("config {}: {e}", path.display())),
    }
}

/// Prototype config path: `${XDG_CONFIG_HOME:-~/.config}/hc-tailscale/config.toml`.
pub fn default_config_path() -> PathBuf {
    config_home().join("hc-tailscale/config.toml")
}

/// Future in-core home of the same `[tailscale]` table.
pub fn herdr_core_config_path() -> PathBuf {
    config_home().join("herdr-core/config.toml")
}

fn config_home() -> PathBuf {
    std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|v| Path::new(v).is_absolute())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .filter(|v| Path::new(v).is_absolute())
                .map(|h| PathBuf::from(h).join(".config"))
        })
        .unwrap_or_else(|| PathBuf::from(".config"))
}

/// Which file to read: explicit `--config`, else the prototype path if
/// it exists, else herdr-core's config (read-only fallback for the
/// future `[tailscale]` table), else the prototype path.
pub fn resolve_config_path(explicit: Option<&Path>) -> PathBuf {
    if let Some(path) = explicit {
        return path.to_path_buf();
    }
    let own = default_config_path();
    if own.exists() {
        return own;
    }
    let core = herdr_core_config_path();
    if core.exists() {
        return core;
    }
    own
}

// Keep the address types named for docs/tests.
#[allow(dead_code)]
fn _addr_types(_: Ipv4Addr, _: Ipv6Addr) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(text: &str) -> TailscaleConfig {
        parse(text, Path::new("config.toml")).unwrap()
    }

    #[test]
    fn parses_tailscale_table() {
        let c = cfg("[tailscale]\nenabled = true\nbind = \"100.64.0.1\"\nallow_users = [\"a@example.com\"]\nallow_tags = [\"tag:phone\"]\n");
        assert!(c.enabled);
        assert_eq!(c.port, DEFAULT_PORT);
        assert_eq!(c.allow_users, ["a@example.com"]);
        assert_eq!(
            c.listen_addr(false).unwrap(),
            "100.64.0.1:7420".parse::<SocketAddr>().unwrap()
        );
    }

    #[test]
    fn missing_table_is_disabled_default() {
        let c = cfg("socket = \"/tmp/x.sock\"\n");
        assert!(!c.enabled);
        assert!(c.allowlist_is_empty());
    }

    #[test]
    fn unknown_key_is_an_error() {
        assert!(parse("[tailscale]\nallow_everyone = true\n", Path::new("c")).is_err());
    }

    #[test]
    fn invalid_toml_is_an_error() {
        assert!(parse("[tailscale\n", Path::new("c")).is_err());
    }

    #[test]
    fn refuses_unspecified_bind() {
        let c = cfg("[tailscale]\nenabled = true\nbind = \"0.0.0.0\"\nallow_users = [\"a\"]\n");
        assert!(c.check_serve(false).is_err());
        assert!(c.check_serve(true).is_ok());
        let c6 = cfg("[tailscale]\nenabled = true\nbind = \"::\"\nallow_users = [\"a\"]\n");
        assert!(c6.check_serve(false).is_err());
    }

    #[test]
    fn refuses_empty_allowlist_and_disabled() {
        let c = cfg("[tailscale]\nenabled = true\nbind = \"100.64.0.1\"\n");
        assert!(c
            .check_serve(false)
            .unwrap_err()
            .contains("allowlist is empty"));
        let c = cfg("[tailscale]\nbind = \"100.64.0.1\"\nallow_users = [\"a\"]\n");
        assert!(c.check_serve(false).unwrap_err().contains("disabled"));
    }

    #[test]
    fn bind_with_port_and_classify() {
        let c = cfg("[tailscale]\nbind = \"100.100.1.2:9000\"\nport = 7420\n");
        assert_eq!(c.listen_addr(false).unwrap().port(), 9000);
        assert_eq!(classify("100.127.0.1".parse().unwrap()), BindClass::Tailnet);
        assert_eq!(classify("100.128.0.1".parse().unwrap()), BindClass::Other);
        assert_eq!(
            classify("fd7a:115c:a1e0::1".parse().unwrap()),
            BindClass::Tailnet
        );
        assert_eq!(classify("127.0.0.1".parse().unwrap()), BindClass::Loopback);
        assert_eq!(classify("192.168.1.2".parse().unwrap()), BindClass::Other);
    }

    #[test]
    fn render_round_trips() {
        let c = cfg("[tailscale]\nenabled = true\nbind = \"100.64.0.1\"\nport = 7420\nallow_users = [\"a@example.com\"]\nallow_capabilities = [\"example.com/cap/hc\"]\n");
        let again = parse(&c.render(), Path::new("c")).unwrap();
        assert!(again.enabled);
        assert_eq!(again.allow_users, c.allow_users);
        assert_eq!(again.allow_capabilities, c.allow_capabilities);
    }
}

#[cfg(test)]
mod pairing_tests {
    use super::*;

    #[test]
    fn reserved_pairing_refuses_to_serve() {
        let c = parse(
            "[tailscale]\nenabled = true\nbind = \"100.64.0.1\"\nallow_users = [\"a\"]\n[tailscale.pairing]\nenabled = true\n",
            Path::new("c"),
        )
        .unwrap();
        assert!(c.check_serve(false).unwrap_err().contains("design-only"));
        let c = parse(
            "[tailscale]\nenabled = true\nbind = \"100.64.0.1\"\nallow_users = [\"a\"]\nallow_public_keys = [\"key\"]\n",
            Path::new("c"),
        )
        .unwrap();
        assert!(c.check_serve(false).is_err());
    }
}
