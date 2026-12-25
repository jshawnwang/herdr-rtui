//! Sharing UI state + guest transport (refs #472 slice 2b; preflight refs #483).
//!
//! Host side talks to the local hc over the existing plain
//! RPC socket (`share.create/list/revoke/extend/pointer`).
//! Guest side joins a share endpoint directly: LAN invites
//! (`hc-share://ip:port/id?fp=…&token=…`) over TLS 1.3 with
//! the certificate fingerprint pinned from the invite —
//! verified in the handshake, before the token is sent —
//! and local invites (`hc-share-local://id?socket=…&token=…`)
//! over the share's unix socket. Pointer presence is
//! presence only: nothing here ever sends program input.
//!
//! Principle: Agent communication.
//! Class: generic-adoptable.
//! Boundary: scoped single-pane share: token mandatory, expiry first-class, observe/pointer only, never program input; private semantics stay out.
//! Stock upstream: unavailable honestly on stock hc, with the migrate/restart next action.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct ShareInfo {
    pub id: String,
    pub terminal: String,
    pub mode: String,
    pub endpoint: String,
    pub lan_addr: Option<String>,
    pub remaining_ms: Option<u64>,
    pub joins: u64,
    pub guest_label: String,
}

impl ShareInfo {
    pub fn from_json(v: &Value) -> Option<Self> {
        Some(ShareInfo {
            id: v.get("id")?.as_str()?.to_string(),
            terminal: v
                .get("terminal")
                .and_then(Value::as_str)
                .unwrap_or("")
                .into(),
            mode: v
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("view")
                .into(),
            endpoint: v
                .get("endpoint")
                .and_then(Value::as_str)
                .unwrap_or("")
                .into(),
            lan_addr: v
                .get("lan")
                .and_then(|l| l.get("addr"))
                .and_then(Value::as_str)
                .map(str::to_string),
            remaining_ms: v.get("remaining_ms").and_then(Value::as_u64),
            joins: v.get("joins").and_then(Value::as_u64).unwrap_or(0),
            guest_label: v
                .get("guests")
                .and_then(Value::as_array)
                .and_then(|g| g.first())
                .and_then(|g| g.get("label"))
                .and_then(Value::as_str)
                .unwrap_or("guest")
                .into(),
        })
    }
    /// Compact pane-header state: `↗ alice·pointer·57m`.
    pub fn header(&self, ascii: bool) -> String {
        let arrow = if ascii { ">" } else { "\u{2197}" };
        format!(
            "{arrow} {}\u{b7}{}\u{b7}{}",
            self.guest_label,
            self.mode,
            fmt_remaining(self.remaining_ms)
        )
    }
}

pub fn fmt_remaining(ms: Option<u64>) -> String {
    match ms {
        None => "until stopped".into(),
        Some(ms) => {
            let s = ms / 1000;
            if s >= 3600 {
                format!("{}h{:02}m", s / 3600, (s % 3600) / 60)
            } else if s >= 60 {
                format!("{}m", s / 60)
            } else {
                format!("{s}s")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Presence {
    pub share: String,
    pub terminal: String,
    pub label: String,
    pub color: String,
    pub host: bool,
    pub kind: String,
    pub x: u16,
    pub y: u16,
    pub x2: Option<u16>,
    pub y2: Option<u16>,
    pub seen: Instant,
}

impl Presence {
    pub fn from_json(v: &Value) -> Option<Self> {
        let guest = v.get("guest")?;
        Some(Presence {
            share: v.get("share")?.as_str()?.into(),
            terminal: v
                .get("terminal")
                .and_then(Value::as_str)
                .unwrap_or("")
                .into(),
            label: guest
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("guest")
                .into(),
            color: guest
                .get("color")
                .and_then(Value::as_str)
                .unwrap_or("teal")
                .into(),
            host: guest.get("host").and_then(Value::as_bool).unwrap_or(false),
            kind: v
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("move")
                .into(),
            x: v.get("x").and_then(Value::as_u64).unwrap_or(0) as u16,
            y: v.get("y").and_then(Value::as_u64).unwrap_or(0) as u16,
            x2: v.get("x2").and_then(Value::as_u64).map(|n| n as u16),
            y2: v.get("y2").and_then(Value::as_u64).map(|n| n as u16),
            seen: Instant::now(),
        })
    }
    pub fn fresh(&self) -> bool {
        self.seen.elapsed() < Duration::from_secs(15) && self.kind != "clear"
    }
}

/// Presence colour name (hc palette) → ratatui colour.
pub fn presence_color(name: &str) -> ratatui::style::Color {
    use ratatui::style::Color;
    match name {
        "red" => Color::Red,
        "orange" => Color::Rgb(255, 140, 0),
        "yellow" => Color::Yellow,
        "green" => Color::Green,
        "blue" => Color::Blue,
        "purple" => Color::Magenta,
        "pink" => Color::Rgb(255, 105, 180),
        _ => Color::Cyan, // teal + unknown
    }
}

/// Letterbox: fit host grid (cols×rows) into area, centred,
/// never stretched. Returns the drawn rect.
pub fn letterbox(area: ratatui::layout::Rect, cols: u16, rows: u16) -> ratatui::layout::Rect {
    let w = cols.min(area.width).max(1);
    let h = rows.min(area.height).max(1);
    ratatui::layout::Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}


// ---- preflight: connected hc must speak sharing ------------

/// Honest next action when the connected hc server is an
/// old/official build without sharing (refs #483): never
/// surface the raw `unknown method` from `share.*`.
pub const NO_SHARING_MSG: &str = "connected hc lacks sharing (old/official server) \u{2014} migrate: run `./herdr-core server restart` beside herdr-rtui (terminals keep running via holder), then verify `./herdr-core share ls` and share again";

/// `hello` advertises fork features; sharing needs `share`
/// (pointer presence additionally `share-pointer`).
pub fn hello_has_sharing(hello: &Value) -> bool {
    hello
        .get("features")
        .and_then(Value::as_array)
        .is_some_and(|f| f.iter().any(|x| x.as_str() == Some("share")))
}

pub fn preflight_error(hello: &Value) -> Option<String> {
    (!hello_has_sharing(hello)).then(|| NO_SHARING_MSG.to_string())
}

fn is_unknown_method(err: &str) -> bool {
    let e = err.to_ascii_lowercase();
    e.contains("unknown method")
        || e.contains("method not found")
        || e.contains("no such method")
        || e.contains("-32601")
}

/// Fallback mapping (server swapped under us): a `share.*`
/// unknown-method error becomes the honest migrate message.
pub fn map_share_error(method: &str, err: String) -> String {
    if method.starts_with("share.") && is_unknown_method(&err) {
        NO_SHARING_MSG.to_string()
    } else {
        err
    }
}

// ---- invite parsing -------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Invite {
    Lan {
        addr: std::net::SocketAddr,
        share_id: String,
        fingerprint: [u8; 32],
        token: String,
    },
    Local {
        share_id: String,
        socket: String,
        token: String,
    },
}

fn query_get(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key && !v.is_empty()).then(|| percent_decode(v))
    })
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(n) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn local_invite(share_id: &str, socket: &str, token: &str) -> String {
    format!(
        "hc-share-local://{share_id}?socket={}&token={}",
        percent_encode(socket),
        percent_encode(token)
    )
}

/// Host route chosen in the create dialog. `Tailnet`
/// and `Lan` both ask hc for a network endpoint; they
/// differ only in which host address the invite names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Local,
    Lan,
    Tailnet,
}

impl Route {
    pub fn label(self) -> &'static str {
        match self {
            Route::Local => "local",
            Route::Lan => "LAN",
            Route::Tailnet => "tailnet",
        }
    }
    pub fn cycle(self, dir: i64) -> Self {
        let all = [Route::Local, Route::Lan, Route::Tailnet];
        let at = all.iter().position(|r| *r == self).unwrap_or(1) as i64;
        all[(at + dir).rem_euclid(3) as usize]
    }
    pub fn network(self) -> bool {
        self != Route::Local
    }
}

/// Tailscale CGNAT range 100.64.0.0/10.
pub fn is_tailnet_ip(ip: std::net::Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 100 && (64..128).contains(&o[1])
}

/// Provider status: this machine's tailnet address from
/// the system Tailscale provider, if it is up. `None`
/// is honest "not joined / not running" — never guess.
#[cfg(unix)]
pub fn tailnet_addr() -> Option<std::net::Ipv4Addr> {
    unsafe {
        let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut ifap) != 0 {
            return None;
        }
        let mut found = None;
        let mut cur = ifap;
        while !cur.is_null() {
            let addr = (*cur).ifa_addr;
            if !addr.is_null() && (*addr).sa_family as i32 == libc::AF_INET {
                let sin = &*(addr as *const libc::sockaddr_in);
                let ip = std::net::Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
                if is_tailnet_ip(ip) {
                    found = Some(ip);
                    break;
                }
            }
            cur = (*cur).ifa_next;
        }
        libc::freeifaddrs(ifap);
        found
    }
}
#[cfg(not(unix))]
pub fn tailnet_addr() -> Option<std::net::Ipv4Addr> {
    None
}

/// Point a network invite at `host`, preserving port,
/// share id, fingerprint and token. Used so a tailnet
/// invite names the 100.x address even when hc picked
/// the LAN address for its endpoint.
pub fn rewrite_invite_host(invite: &str, host: std::net::Ipv4Addr) -> Option<String> {
    let rest = invite.strip_prefix("hc-share://")?;
    let (authority, tail) = rest.split_once('/')?;
    let port = authority.rsplit(':').next()?;
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("hc-share://{host}:{port}/{tail}"))
}

pub fn parse_invite(text: &str) -> Result<Invite, String> {
    let bad =
        || "not a share invite — paste the whole hc-share://… invite the host gave you".to_string();
    let text = text.trim();
    if let Some(rest) = text.strip_prefix("hc-share-local://") {
        let (share_id, query) = rest.split_once('?').ok_or_else(bad)?;
        if share_id.is_empty() {
            return Err(bad());
        }
        return Ok(Invite::Local {
            share_id: share_id.into(),
            socket: query_get(query, "socket").ok_or_else(bad)?,
            token: query_get(query, "token").ok_or_else(bad)?,
        });
    }
    let rest = text.strip_prefix("hc-share://").ok_or_else(bad)?;
    let (authority, rest) = rest.split_once('/').ok_or_else(bad)?;
    let addr: std::net::SocketAddr = authority.parse().map_err(|_| bad())?;
    let (share_id, query) = rest.split_once('?').ok_or_else(bad)?;
    if share_id.is_empty() || share_id.len() > 64 {
        return Err(bad());
    }
    let fp_hex = query_get(query, "fp").ok_or_else(bad)?;
    if fp_hex.len() != 64 {
        return Err(bad());
    }
    let mut fingerprint = [0u8; 32];
    for (i, pair) in fp_hex.as_bytes().chunks(2).enumerate() {
        fingerprint[i] = u8::from_str_radix(std::str::from_utf8(pair).map_err(|_| bad())?, 16)
            .map_err(|_| bad())?;
    }
    Ok(Invite::Lan {
        addr,
        share_id: share_id.into(),
        fingerprint,
        token: query_get(query, "token").ok_or_else(bad)?,
    })
}

/// QR of the invite as unicode half-block lines (shown once
/// in the create dialog; the invite text is the fallback).
pub fn qr_lines(text: &str) -> Vec<String> {
    match qrcode::QrCode::new(text.as_bytes()) {
        Ok(code) => code
            .render::<qrcode::render::unicode::Dense1x2>()
            .quiet_zone(true)
            .build()
            .lines()
            .map(str::to_string)
            .collect(),
        Err(_) => Vec::new(),
    }
}

// ---- guest transport ------------------------------------------------

trait Stream: Read + Write + Send {
    fn set_read_timeout(&self, _d: Option<Duration>) {}
}
impl Stream for std::net::TcpStream {
    fn set_read_timeout(&self, d: Option<Duration>) {
        let _ = std::net::TcpStream::set_read_timeout(self, d);
    }
}
#[cfg(unix)]
impl Stream for std::os::unix::net::UnixStream {
    fn set_read_timeout(&self, d: Option<Duration>) {
        let _ = std::os::unix::net::UnixStream::set_read_timeout(self, d);
    }
}
impl Stream for rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream> {
    fn set_read_timeout(&self, d: Option<Duration>) {
        let _ = self.sock.set_read_timeout(d);
    }
}

/// One JSON-RPC connection to a share endpoint. Notifications
/// (pointer events) arriving between replies are stashed.
pub struct GuestConn {
    reader: BufReader<Box<dyn Stream>>,
    next_id: u64,
    pub notes: Vec<Value>,
}

impl GuestConn {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let req = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        self.reader
            .get_mut()
            .write_all(format!("{req}\n").as_bytes())
            .map_err(|e| format!("share connection lost: {e}"))?;
        self.reader.get_mut().flush().ok();
        loop {
            let mut line = String::new();
            let n = self
                .reader
                .read_line(&mut line)
                .map_err(|e| format!("share connection lost: {e}"))?;
            if n == 0 {
                return Err("share closed — expired, revoked, or pane exited; ask the host for a new invite".into());
            }
            let v: Value = serde_json::from_str(&line)
                .map_err(|_| "share sent an unreadable reply".to_string())?;
            if v.get("id") == Some(&json!(id)) {
                if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
                    let msg = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("denied");
                    let hint = err
                        .get("data")
                        .and_then(|d| d.get("hint"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    return Err(if hint.is_empty() {
                        msg.to_string()
                    } else {
                        format!("{msg} — {hint}")
                    });
                }
                return Ok(v.get("result").cloned().unwrap_or(Value::Null));
            }
            self.notes.push(v);
        }
    }
    /// Non-blocking-ish drain of pending notifications.
    fn drain_notes(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.notes)
    }
}

#[derive(Debug)]
struct PinnedVerifier {
    fingerprint: [u8; 32],
    provider: std::sync::Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        leaf: &rustls::pki_types::CertificateDer<'_>,
        _chain: &[rustls::pki_types::CertificateDer<'_>],
        _server: &rustls::pki_types::ServerName<'_>,
        _ocsp: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        use sha2::Digest;
        let presented: [u8; 32] = sha2::Sha256::digest(leaf.as_ref()).into();
        // Constant-time-ish compare; fingerprint is public,
        // but keep the habit from core.
        let mut diff = 0u8;
        for i in 0..32 {
            diff |= presented[i] ^ self.fingerprint[i];
        }
        if diff == 0 {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            ))
        }
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General(
            "share invites require TLS 1.3".into(),
        ))
    }
    fn verify_tls13_signature(
        &self,
        msg: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        sig: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            msg,
            cert,
            sig,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn connect_guest(invite: &Invite) -> Result<GuestConn, String> {
    let stream: Box<dyn Stream> = match invite {
        Invite::Local { socket, .. } => {
            #[cfg(unix)]
            {
                let s = std::os::unix::net::UnixStream::connect(socket).map_err(|e| {
                    format!("cannot reach the share endpoint: {e} — expired/revoked, or wrong machine; ask the host for a new invite")
                })?;
                s.set_read_timeout(Some(Duration::from_secs(5))).ok();
                s.set_write_timeout(Some(Duration::from_secs(5))).ok();
                Box::new(s)
            }
            #[cfg(not(unix))]
            {
                let _ = socket;
                return Err("local share invites need a unix socket (this build has none); ask the host for a LAN invite".into());
            }
        }
        Invite::Lan {
            addr, fingerprint, ..
        } => {
            let sock = std::net::TcpStream::connect_timeout(addr, Duration::from_secs(5))
                .map_err(|e| {
                    format!("cannot reach the share at {addr}: {e} — same LAN or tailnet as the host? system Tailscale up on both? AP isolation/firewall can block; invite goes stale if host IP changed")
                })?;
            sock.set_read_timeout(Some(Duration::from_secs(5))).ok();
            sock.set_write_timeout(Some(Duration::from_secs(5))).ok();
            let provider = std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider());
            let verifier = std::sync::Arc::new(PinnedVerifier {
                fingerprint: *fingerprint,
                provider: provider.clone(),
            });
            let config = rustls::ClientConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&rustls::version::TLS13])
                .map_err(|e| e.to_string())?
                .dangerous()
                .with_custom_certificate_verifier(verifier)
                .with_no_client_auth();
            let name = rustls::pki_types::ServerName::IpAddress(addr.ip().into());
            let conn = rustls::ClientConnection::new(std::sync::Arc::new(config), name)
                .map_err(|e| format!("TLS setup failed: {e}"))?;
            let mut tls = rustls::StreamOwned::new(conn, sock);
            // Handshake first: fingerprint checked here, token
            // is only sent after this succeeds.
            while tls.conn.is_handshaking() {
                tls.conn.complete_io(&mut tls.sock).map_err(|e| {
                format!("TLS handshake failed: {e} — certificate does not match the invite fingerprint (wrong share, or someone in the middle); no token was sent")
                })?;
            }
            Box::new(tls)
        }
    };
    Ok(GuestConn {
        reader: BufReader::new(stream),
        next_id: 0,
        notes: Vec::new(),
    })
}

/// Live guest session: grant + latest pane text + presence.
/// Polls `terminal.read`; presence arrives on a second
/// connection's `events.subscribe` snapshot + notifications
/// stashed between RPC replies.
pub struct GuestSession {
    conn: GuestConn,
    events: Option<GuestConn>,
    pub share_id: String,
    pub terminal: String,
    pub mode: String,
    pub label: String,
    pub color: String,
    pub remaining_ms: Option<u64>,
    pub lines: Vec<String>,
    pub cols: u16,
    pub rows: u16,
    pub presence: Vec<Presence>,
    pub error: Option<String>,
    token: String,
    last_poll: Instant,
    last_pointer: Instant,
}

impl std::fmt::Debug for GuestSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "GuestSession({} {} {})",
            self.share_id, self.terminal, self.mode
        )
    }
}

impl GuestSession {
    pub fn join(invite: &Invite) -> Result<Self, String> {
        let token = match invite {
            Invite::Lan { token, .. } | Invite::Local { token, .. } => token.clone(),
        };
        let mut conn = connect_guest(invite)?;
        let hello = conn.call("hello", json!({"share_token": token, "framed": false}))?;
        if let Some(e) = preflight_error(&hello) {
            return Err(e);
        }
        let grant = hello
            .get("share")
            .ok_or("endpoint did not report a share grant — wrong invite?")?;
        let mut session = GuestSession {
            conn,
            events: None,
            share_id: grant.get("id").and_then(Value::as_str).unwrap_or("").into(),
            terminal: grant
                .get("terminal")
                .and_then(Value::as_str)
                .unwrap_or("")
                .into(),
            mode: grant
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("view")
                .into(),
            label: grant
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("guest")
                .into(),
            color: grant
                .get("color")
                .and_then(Value::as_str)
                .unwrap_or("teal")
                .into(),
            remaining_ms: grant.get("remaining_ms").and_then(Value::as_u64),
            lines: Vec::new(),
            cols: 80,
            rows: 24,
            presence: Vec::new(),
            error: None,
            token: token.clone(),
            last_poll: Instant::now() - Duration::from_secs(1),
            last_pointer: Instant::now() - Duration::from_secs(1),
        };
        // Presence on a second connection: after
        // events.subscribe a plain connection is
        // notifications-only, so it cannot share the RPC conn.
        if let Ok(mut ev) = connect_guest(invite) {
            if ev
                .call("hello", json!({"share_token": token, "framed": false}))
                .is_ok()
            {
                if let Ok(sub) = ev.call("events.subscribe", json!({})) {
                    if let Some(list) = sub.get("presence").and_then(Value::as_array) {
                        session.presence = list.iter().filter_map(Presence::from_json).collect();
                    }
                }
                ev.reader
                    .get_ref()
                    .set_read_timeout(Some(Duration::from_millis(30)));
                session.events = Some(ev);
            }
        }
        session.poll(true);
        if let Some(e) = &session.error {
            return Err(e.clone());
        }
        Ok(session)
    }

    pub fn banner(&self, ascii: bool) -> String {
        let eye = if ascii { "view" } else { "\u{1f441}" };
        format!(
            "{eye} {} \u{b7} {} \u{b7} {} \u{b7} Esc leave",
            self.mode,
            self.terminal,
            fmt_remaining(self.remaining_ms)
        )
    }

    /// Refresh pane text + presence. Errors become the
    /// honest ended state, never a silent freeze.
    pub fn poll(&mut self, force: bool) {
        if self.error.is_some() {
            return;
        }
        if !force && self.last_poll.elapsed() < Duration::from_millis(400) {
            return;
        }
        self.last_poll = Instant::now();
        match self
            .conn
            .call("terminal.read", json!({"terminal": self.terminal}))
        {
            Ok(result) => {
                if let Ok(lines) = crate::hc::decode_read_result(&result) {
                    self.rows = (lines.len() as u16).clamp(1, 200);
                    self.cols = lines
                        .iter()
                        .map(|l| l.chars().count() as u16)
                        .max()
                        .unwrap_or(80)
                        .clamp(1, 400);
                    self.lines = lines;
                }
                if let Some(ms) = self.remaining_ms {
                    self.remaining_ms = Some(ms.saturating_sub(400));
                }
            }
            Err(e) => self.error = Some(e),
        }
        let mut notes = self.conn.drain_notes();
        if let Some(ev) = &mut self.events {
            loop {
                let mut line = String::new();
                match ev.reader.read_line(&mut line) {
                    Ok(n) if n > 0 => {
                        if let Ok(v) = serde_json::from_str::<Value>(&line) {
                            notes.push(v);
                        }
                    }
                    _ => break,
                }
            }
        }
        for note in notes {
            if let Some(p) = note
                .get("params")
                .and_then(|p| p.get("data"))
                .and_then(Presence::from_json)
            {
                self.presence
                    .retain(|q| !(q.share == p.share && q.label == p.label && q.host == p.host));
                if p.kind != "clear" {
                    self.presence.push(p);
                }
            }
        }
        self.presence.retain(|p| p.fresh());
    }

    /// Publish pointer presence (pointer mode only; core
    /// denies view guests too). Coalesced client-side.
    pub fn pointer(&mut self, kind: &str, x: u16, y: u16, x2: Option<u16>, y2: Option<u16>) {
        if self.mode != "pointer" || self.error.is_some() {
            return;
        }
        if kind == "move" && self.last_pointer.elapsed() < Duration::from_millis(33) {
            return;
        }
        self.last_pointer = Instant::now();
        if let Err(e) = self.conn.call(
            "share.pointer",
            json!({"kind": kind, "x": x, "y": y, "x2": x2, "y2": y2}),
        ) {
            let mapped = map_share_error("share.pointer", e);
            if mapped == NO_SHARING_MSG {
                self.error = Some(mapped);
            }
        }
    }
}

// ---- dialog + state -------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    Create {
        terminal: String,
        mode: String,
        ttl_secs: u64,
        route: Route,
        label: String,
        field: usize,
        error: Option<String>,
    },
    Created {
        invite: String,
        qr: Vec<String>,
        summary: String,
        scroll: usize,
    },
    List {
        sel: usize,
        error: Option<String>,
    },
    Join {
        invite: String,
        error: Option<String>,
    },
}

/// Hard-wrap text to `width` cells with no loss: joining
/// the chunks reproduces the input exactly (invite links
/// have no spaces to break on, and a truncated invite is
/// useless — refs #480).
pub fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut rows = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if cur.chars().count() >= width {
            rows.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
    }
    if !cur.is_empty() || rows.is_empty() {
        rows.push(cur);
    }
    rows
}

/// Created-dialog rows at a given inner width (refs #480):
/// QR and the full invite link side by side when the right
/// column stays readable, otherwise stacked with the link
/// first so it is visible without scrolling; the QR
/// follows and the dialog scrolls (j/k/wheel) on short
/// frames. The link is wrapped, never ellipsized.
pub fn created_rows(summary: &str, qr: &[String], invite: &str, width: usize) -> Vec<String> {
    let width = width.max(20);
    let qr_w = qr.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let right_w = width.saturating_sub(qr_w + 2);
    if !qr.is_empty() && right_w >= 24 {
        let mut right = wrap_text(summary, right_w);
        right.push("invite link".into());
        right.extend(wrap_text("shown once, secret", right_w));
        right.push(String::new());
        right.extend(wrap_text(invite, right_w));
        right.push(String::new());
        right.push("c copy · Esc close".into());
        right.push("j/k scroll".into());
        let n = qr.len().max(right.len());
        (0..n)
            .map(|i| {
                let q = qr.get(i).map(String::as_str).unwrap_or("");
                let pad = qr_w - q.chars().count();
                match right.get(i) {
                    Some(r) => format!("{q}{}  {r}", " ".repeat(pad)),
                    None => q.to_string(),
                }
            })
            .collect()
    } else {
        let mut rows = vec![
            summary.to_string(),
            "invite link (shown once, secret):".into(),
        ];
        rows.extend(wrap_text(invite, width));
        rows.push("c copy invite · j/k scroll · Esc close".into());
        if !qr.is_empty() {
            rows.push(String::new());
            // Narrow frame: crop quiet-zone margins so the
            // QR itself fits instead of being ellipsized.
            let qr_w = qr.iter().map(|l| l.chars().count()).max().unwrap_or(0);
            let skip = qr_w.saturating_sub(width) / 2;
            rows.extend(qr.iter().map(|l| {
                l.chars().skip(skip).take(width).collect::<String>()
            }));
        }
        rows
    }
}

impl Dialog {
    pub fn create(terminal: String) -> Self {
        Dialog::Create {
            terminal,
            mode: "pointer".into(),
            ttl_secs: 3600,
            route: Route::Lan,
            label: "guest".into(),
            field: 0,
            error: None,
        }
    }
    /// Rows for rendering + click hit-testing.
    pub fn rows(&self, state: &State) -> Vec<String> {
        self.rows_w(state, 76)
    }
    pub fn rows_w(&self, state: &State, width: usize) -> Vec<String> {
        match self {
            Dialog::Create {
                terminal,
                mode,
                ttl_secs,
                route,
                label,
                error,
                ..
            } => {
                let mut rows = vec![
                    format!("share pane {terminal}"),
                    format!("mode    {}  (←/→ view|pointer)", mode),
                    format!(
                        "ttl     {}  (←/→ 15m|1h|8h)",
                        fmt_remaining(Some(ttl_secs * 1000))
                    ),
                    format!(
                        "route   {}  (←/→ local|LAN|tailnet{})",
                        route.label(),
                        if *route == Route::Tailnet {
                            match tailnet_addr() {
                                Some(ip) => format!(" {ip}"),
                                None => " — system Tailscale not up".into(),
                            }
                        } else {
                            String::new()
                        }
                    ),
                    format!("guest   {label}"),
                    "Enter create · Esc cancel".into(),
                ];
                if let Some(e) = error {
                    rows.extend(wrap_text(&format!("! {e}"), width.max(20)));
                }
                rows
            }
            Dialog::Created {
                invite,
                qr,
                summary,
                ..
            } => created_rows(summary, qr, invite, width),
            Dialog::List { error, .. } => {
                let mut rows = vec!["shares (x revoke · e extend 1h · p host pointer)".into()];
                if state.shares.is_empty() {
                    rows.push("no live shares — ≡ menu → share pane".into());
                }
                for s in &state.shares {
                    rows.push(format!(
                        "{} {} {} {} joins:{} {}",
                        &s.id[..s.id.len().min(8)],
                        s.terminal,
                        s.mode,
                        fmt_remaining(s.remaining_ms),
                        s.joins,
                        s.lan_addr.as_deref().unwrap_or("local")
                    ));
                }
                rows.push(format!(
                    "host pointer {} (p toggles; off = guests don't see you)",
                    if state.host_pointer { "on" } else { "off" }
                ));
                if state.no_sharing {
                    rows.extend(wrap_text(
                        &format!("! {NO_SHARING_MSG}"),
                        width.max(20),
                    ));
                }
                if let Some(e) = error {
                    rows.extend(wrap_text(&format!("! {e}"), width.max(20)));
                }
                rows
            }
            Dialog::Join { invite, error } => {
                let mut rows = vec![
                    "join a shared pane".into(),
                    "paste invite (hc-share://…):".into(),
                ];
                if invite.is_empty() {
                    rows.push("…".into());
                } else {
                    rows.extend(wrap_text(invite, width.max(20)));
                }
                rows.push("Enter join · Esc cancel".into());
                if let Some(e) = error {
                    rows.extend(wrap_text(&format!("! {e}"), width.max(20)));
                }
                rows
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct State {
    pub dialog: Option<Dialog>,
    pub shares: Vec<ShareInfo>,
    pub presence: Vec<Presence>,
    pub guest: Option<GuestSession>,
    /// Host pointer publish opt-in (default off).
    pub host_pointer: bool,
    /// Connected hc lacks sharing (refs #483 preflight).
    pub no_sharing: bool,
    last_poll: Option<Instant>,
    last_host_pointer: Option<Instant>,
}

impl State {
    pub fn share_for(&self, terminal: &str) -> Option<&ShareInfo> {
        self.shares.iter().find(|s| s.terminal == terminal)
    }
    pub fn due_poll(&self) -> bool {
        // A core without sharing stays without it until it
        // is replaced (refs #564): re-probe rarely instead
        // of two RPCs every 2 s forever.
        let interval = if self.no_sharing {
            Duration::from_secs(30)
        } else {
            Duration::from_secs(2)
        };
        self.last_poll.is_none_or(|t| t.elapsed() >= interval)
    }
    pub fn mark_poll(&mut self) {
        self.last_poll = Some(Instant::now());
    }
    pub fn host_pointer_due(&mut self) -> bool {
        let due = self
            .last_host_pointer
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(33));
        if due {
            self.last_host_pointer = Some(Instant::now());
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_parse_lan_local_and_junk() {
        let fp = "07".repeat(32);
        let inv = parse_invite(&format!(
            "hc-share://192.168.1.20:51234/abc123?fp={fp}&token=<redacted>"
        ))
        .unwrap();
        assert!(matches!(inv, Invite::Lan { .. }));
        let local = local_invite("abc", "/tmp/a b.sock", "tok/en");
        match parse_invite(&local).unwrap() {
            Invite::Local { socket, token, .. } => {
                assert_eq!(socket, "/tmp/a b.sock");
                assert_eq!(token, "tok/en");
            }
            _ => panic!("local"),
        }
        assert!(parse_invite("hello").is_err());
        assert!(parse_invite("hc-share://x/y?fp=00&token=<redacted>").is_err());
    }

    #[test]
    fn route_tailnet_and_invite_rewrite() {
        assert_eq!(Route::Lan.cycle(1), Route::Tailnet);
        assert_eq!(Route::Tailnet.cycle(1), Route::Local);
        assert_eq!(Route::Local.cycle(-1), Route::Tailnet);
        assert!(is_tailnet_ip("100.101.2.3".parse().unwrap()));
        assert!(!is_tailnet_ip("100.200.2.3".parse().unwrap()));
        assert!(!is_tailnet_ip("192.168.1.2".parse().unwrap()));
        let fp = "07".repeat(32);
        let inv = format!("hc-share://192.168.1.20:51234/abc?fp={fp}&token=<redacted>");
        let out = rewrite_invite_host(&inv, "100.101.2.3".parse().unwrap()).unwrap();
        assert!(out.starts_with("hc-share://100.101.2.3:51234/abc?fp="));
        match parse_invite(&out).unwrap() {
            Invite::Lan { addr, .. } => assert_eq!(addr.to_string(), "100.101.2.3:51234"),
            _ => panic!("lan"),
        }
        assert!(rewrite_invite_host("hc-share-local://x?socket=/tmp/s", "100.1.1.1".parse().unwrap()).is_none());
    }

    #[test]
    fn header_banner_letterbox_qr() {
        let s = ShareInfo {
            id: "abcdef123456".into(),
            terminal: "t3".into(),
            mode: "pointer".into(),
            endpoint: "/tmp/s.sock".into(),
            lan_addr: None,
            remaining_ms: Some(57 * 60 * 1000),
            joins: 1,
            guest_label: "alice".into(),
        };
        assert_eq!(s.header(false), "\u{2197} alice\u{b7}pointer\u{b7}57m");
        assert_eq!(fmt_remaining(None), "until stopped");
        let area = ratatui::layout::Rect::new(0, 0, 100, 30);
        assert_eq!(
            letterbox(area, 80, 24),
            ratatui::layout::Rect::new(10, 3, 80, 24)
        );
        assert_eq!(letterbox(area, 200, 40).width, 100);
        assert!(!qr_lines("hc-share://127.0.0.1:1/x?fp=00&token=<redacted>").is_empty());
    }

    #[test]
    fn invite_link_wrapped_no_loss_all_widths() {
        // LAN + local invites, frame widths 60/80/100
        // (inner 56/76/96): every chunk present in order,
        // no row wider than the dialog, join == invite.
        let fp = "07".repeat(32);
        let invites = [
            format!("hc-share://192.168.1.20:51234/abc123?fp={fp}&token=<redacted>"),
            local_invite("abc123", "/run/user/1000/herdr-core/default.share-abc.sock", "tok"),
        ];
        for invite in &invites {
            let qr = qr_lines(invite);
            for width in [56usize, 76, 96] {
                let chunks = wrap_text(invite, width);
                assert_eq!(chunks.concat(), *invite);
                let rows = created_rows("sharing t1 · pointer · 59m", &qr, invite, width);
                assert!(rows.iter().all(|r| r.chars().count() <= width), "{width}");
                // every wrapped chunk appears verbatim
                let joined = rows.join("\n");
                let qr_w = qr.iter().map(|l| l.chars().count()).max().unwrap_or(0);
                let right_w = width.saturating_sub(qr_w + 2);
                let wrap_w = if right_w >= 24 { right_w } else { width };
                for chunk in wrap_text(invite, wrap_w) {
                    assert!(joined.contains(&chunk), "{width} missing chunk");
                }
                assert!(joined.contains("shown once") && joined.contains("secret"), "{width}");
                assert!(joined.contains("c copy"), "{width}");
            }
        }
    }

    #[test]
    fn preflight_old_hc_honest_message() {
        // Old/official hello: no share feature.
        let old = json!({"features": ["framed", "attach", "events"]});
        assert!(!hello_has_sharing(&old));
        let e = preflight_error(&old).unwrap();
        assert!(e.contains("./herdr-core server restart"), "{e}");
        assert!(e.contains("./herdr-core share ls"), "{e}");
        assert!(!e.contains("unknown method"), "{e}");
        let fork = json!({"features": ["share", "share-pointer"]});
        assert!(hello_has_sharing(&fork));
        assert!(preflight_error(&fork).is_none());
        assert!(preflight_error(&json!({})).is_some());
        // Fallback: share.* unknown method maps, others pass.
        assert_eq!(
            map_share_error("share.create", "share.create: unknown method".into()),
            NO_SHARING_MSG
        );
        assert_eq!(
            map_share_error("share.list", "method not found (-32601)".into()),
            NO_SHARING_MSG
        );
        assert_eq!(
            map_share_error("share.create", "share.create: denied".into()),
            "share.create: denied"
        );
        assert_eq!(
            map_share_error("terminal.list", "unknown method".into()),
            "unknown method"
        );
    }

    #[test]
    fn presence_parse_and_color() {
        let v = json!({"share":"s1","terminal":"t3","guest":{"label":"alice","color":"pink","host":false},"kind":"ping","x":3,"y":4,"x2":null,"y2":null});
        let p = Presence::from_json(&v).unwrap();
        assert_eq!(p.label, "alice");
        assert!(p.fresh());
        assert_eq!(
            presence_color("pink"),
            ratatui::style::Color::Rgb(255, 105, 180)
        );
    }
}
