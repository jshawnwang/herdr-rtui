//! Internal web dashboard (refs #782): the headless
//! daemon is the brain, the browser is its interactive
//! face. This module serves one embedded dashboard page
//! plus a JSON snapshot and a WebSocket push channel on
//! `127.0.0.1` only, behind a persisted per-session
//! token (0600 file, fragment link -> HttpOnly cookie,
//! Host/Origin checked). It reuses the headless snapshot
//! the daemon already builds — there is no second brain
//! and the web layer never talks to hc directly.
//! Std-only HTTP/WebSocket: no new dependency, idle is a
//! blocking accept + condvar waits, never a poll loop.
//! Plan page (refs #794): mods publish plan items
//! (kind "plan-item" cards with a column) through the
//! generic mod -> web bridge; the brain renders them
//! grouped by column at `/plan`, tracker-agnostic.
//! Space pages (refs #784): a local space's working-dir
//! `pages/` serves at `/localhost/<slug>/`, read-only
//! discovery, never auto-created. Per-space config
//! (refs #787 slice 1): the Config section edits each
//! space's `.herdr/config.json` safe keys (color,
//! web.pages/pages_dir, stack_default, pinned installed
//! mods); the daemon validates, writes the file and
//! applies live — files stay the source of truth.
//! discovery, never auto-created. Agent presence + ask
//! (refs #789): non-pane agents register/heartbeat by
//! CLI, and a space page can ask its master agent.
//!
//! Principle: Honesty (primary), Agent communication (secondary), UI (secondary).
//! Class: just-us.
//! Boundary: loopback + token only, never LAN/public in v1; declared actions only, no generic exec, space-config safe keys only (no env/command/code from .herdr/config.json), no terminal-in-browser.
//! Stock upstream: no equivalent in in-repo upstream docs (herdr-app GUI UNVERIFIED); `"web": false` opts out entirely.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Ports tried from the configured one upward before the
/// web face gives up (named error, TUI unaffected).
const PORT_FALLBACK_TRIES: u16 = 20;
/// Request head cap; bodies are capped per route.
const HEAD_LIMIT: usize = 64 * 1024;
const BODY_LIMIT: usize = 64 * 1024;

pub fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    #[cfg(unix)]
    {
        use std::io::Read as _;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(&mut buf).is_ok() {
                return buf.iter().map(|b| format!("{b:02x}")).collect();
            }
        }
    }
    // Non-Unix / no urandom: hash time+pid+counter. Weaker
    // than urandom, named in docs; Windows is UNVERIFIED.
    use sha2::Digest as _;
    static COUNTER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let seed = format!(
        "{}-{}-{n}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        std::process::id()
    );
    let digest = sha2::Sha256::digest(seed.as_bytes());
    digest[..bytes.min(32)]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn write_token_file(path: &PathBuf, token: &str) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("web token: create {}: {e}", parent.display()))?;
    }
    std::fs::write(path, format!("{token}\n"))
        .map_err(|e| format!("web token: write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("web token: chmod 0600 {}: {e}", path.display()))?;
    }
    Ok(())
}

/// Load the persisted per-session token, creating it
/// (0600) on first use so bookmarks survive restarts.
/// A malformed/short file is replaced, never trusted.
fn load_or_create_token(path: &PathBuf) -> Result<String, String> {
    if let Ok(text) = std::fs::read_to_string(path) {
        let token = text.trim().to_string();
        if token.len() >= 32
            && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(
                    path,
                    std::fs::Permissions::from_mode(0o600),
                );
            }
            return Ok(token);
        }
    }
    let token = random_hex(32);
    write_token_file(path, &token)?;
    Ok(token)
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

/// Global config defaults under per-space overrides
/// (refs #787): settings.json values + their source
/// (`settings.json` | `default`) for the Config editor
/// badges, plus installed mod names pinned_mods may
/// name. Wired by the daemon from its config; tests and
/// a config-less daemon keep plain defaults.
#[derive(Clone)]
pub struct SpaceDefaults {
    pub stack_default: bool,
    pub stack_source: String,
    pub space_colors: std::collections::BTreeMap<String, String>,
    pub pinned_mods: Vec<String>,
    pub pinned_source: String,
    pub installed_mods: Vec<String>,
}

impl Default for SpaceDefaults {
    fn default() -> Self {
        SpaceDefaults {
            stack_default: true,
            stack_source: "default".into(),
            space_colors: std::collections::BTreeMap::new(),
            pinned_mods: Vec::new(),
            pinned_source: "default".into(),
            installed_mods: Vec::new(),
        }
    }
}

/// Shared dashboard brain state, owned by the headless
/// daemon. The refresh loop feeds it the headless
/// snapshot; web handlers and headless verbs read/write
/// cards, actions and frontend registrations here.
pub struct Brain {
    inner: Mutex<Inner>,
    changed: Condvar,
}

struct Inner {
    session: String,
    version: String,
    enabled: bool,
    requested_port: u16,
    port: Option<u16>,
    web_error: Option<String>,
    token: String,
    token_path: PathBuf,
    /// Bumped on rotate: open WebSockets with an older
    /// generation close, old cookies stop matching.
    generation: u64,
    static_dir: Option<PathBuf>,
    /// Latest headless snapshot (base, unenriched).
    snapshot: Value,
    snapshot_serialized: String,
    serial: u64,
    /// Broadcast sink into headless clients (set by the
    /// daemon): snapshot.invalidated / focus.request / …
    sink: Option<Arc<dyn Fn(Value) + Send + Sync>>,
    /// Registered frontends by headless connection id
    /// (TUI first, refs #782 slice 2): kind/name/focus/
    /// live mod badges. Removed on disconnect.
    frontends: HashMap<u64, Value>,
    /// Brain-local ack for generic blocked panes (no
    /// card): pane address -> {by, at}. Cleared when the
    /// pane stops being blocked; never types keys.
    core_acks: HashMap<String, Value>,
    /// Cached space-pages listing (refs #784): key =
    /// space id/machine/dir list, refreshed at most
    /// every 5 s so snapshot enrichment stays cheap.
    /// Direct `/localhost/<slug>/` serving is uncached.
    static_pages_cache: Option<(String, std::time::Instant, Vec<Value>)>,
    /// Brain-observed pane status age (refs #786):
    /// address -> (status, since unix secs). Age is
    /// "since the daemon first saw this status", never
    /// a guessed agent start time.
    pane_status_since: HashMap<String, (String, u64)>,
    /// Global defaults under per-space config (#787).
    space_defaults: SpaceDefaults,
    /// Per-space config read cache (refs #787): space
    /// dir -> (config path, mtime, len, parsed). An
    /// external edit changes mtime/len and applies on
    /// the next enrichment; idle stays stat-only.
    space_config_cache: HashMap<
        String,
        (
            PathBuf,
            Option<std::time::SystemTime>,
            u64,
            crate::space_config::SpaceConfig,
        ),
    >,
    /// Registered non-pane agents (refs #789): presence
    /// by CLI register + heartbeat, brain-stamped
    /// last-seen; stale after TTL, never guessed done.
    registered_agents: Vec<RegisteredAgent>,
    /// Space-page questions (refs #789): queued ->
    /// delivered -> answered, or expired named; never
    /// fake delivered.
    questions: Vec<Question>,
    /// Latest hc socket from the daemon refresh loop,
    /// for delivering a space-page question through the
    /// same terminal.send path as headless ask (#789).
    hc_socket: Option<PathBuf>,
    cards: Vec<Card>,
    /// Plan publish sources (refs #794): source ->
    /// {published_at, count, note}. Brain-stamped on
    /// every batch publish; stale is derived from the
    /// items' expiry, never guessed.
    plan_sources: HashMap<String, Value>,
    reports: Vec<Report>,
    html_pages: Vec<HtmlPage>,
    next_seq: u64,
}

#[derive(Clone)]
struct Card {
    id: String,
    title: String,
    status: String,
    body: String,
    actions: Vec<Value>,
    source: String,
    published_at: u64,
    updated_at: u64,
    expires_at: Option<u64>,
    /// Optional pane this card belongs to (refs #786
    /// agent detail matching); declared by publisher.
    pane: Option<String>,
    /// Optional declared registered-agent id / space
    /// slug this card belongs to (refs #789).
    agent: Option<String>,
    /// "card" or "plan-item" (refs #794).
    kind: String,
    /// Plan column: needs-you|doing|next|blocked|unsorted.
    column: Option<String>,
    space: Option<String>,
    provider: Option<String>,
    url: Option<String>,
    labels: Vec<String>,
    seq: u64,
    /// none|pending|delivered|acked|failed
    action_state: String,
    action: Option<Value>,
    acked_by: Option<String>,
}

#[derive(Clone)]
struct Report {
    id: String,
    title: String,
    markdown: String,
    source: String,
    published_at: u64,
    expires_at: Option<u64>,
    pane: Option<String>,
    agent: Option<String>,
    space: Option<String>,
    seq: u64,
}

#[derive(Clone)]
struct HtmlPage {
    id: String,
    title: String,
    html: String,
    source: String,
    published_at: u64,
    expires_at: Option<u64>,
    pane: Option<String>,
    agent: Option<String>,
    space: Option<String>,
    seq: u64,
}

/// One registered non-pane agent (refs #789): a sidechat
/// or tool agent with no pane. Presence only — handling
/// a space-page question stays the space master pane
/// agent's job. `last_seen` is brain-stamped on every
/// register/heartbeat; past `last_seen + ttl_secs` the
/// row is stale, never rewritten to done.
#[derive(Clone)]
struct RegisteredAgent {
    id: String,
    name: String,
    topic: String,
    status: String,
    space: Option<String>,
    source: String,
    registered_at: u64,
    last_seen: u64,
    ttl_secs: u64,
    seq: u64,
}

/// One space-page question (refs #789). Handling is
/// the space master pane agent via the existing
/// headless ask routing; the answer comes back with
/// `agent-answer` and lands in the page Q&A thread
/// plus a dashboard card for the same answer.
#[derive(Clone)]
struct Question {
    id: String,
    space_slug: String,
    space_id: String,
    space_label: String,
    text: String,
    /// queued|delivered|answered|expired|failed
    state: String,
    reason: Option<String>,
    asked_at: u64,
    expires_at: u64,
    delivered_at: Option<u64>,
    pane: Option<String>,
    answer: Option<String>,
    answered_at: Option<u64>,
    answered_by: Option<String>,
    card_id: String,
    seq: u64,
    last_try: u64,
}

fn valid_id(raw: Option<&str>, what: &str) -> Result<String, String> {
    let id = raw.unwrap_or("").trim();
    if id.is_empty()
        || id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(format!(
            "{what}: id required, [A-Za-z0-9._-] up to 64 chars"
        ));
    }
    Ok(id.to_string())
}

fn valid_title(raw: Option<&str>) -> Result<String, String> {
    let title = raw.unwrap_or("").trim();
    if title.is_empty() || title.chars().count() > 120 {
        return Err("title required, up to 120 chars".into());
    }
    Ok(title.to_string())
}

fn ttl_expiry(raw: Option<&Value>) -> Result<Option<u64>, String> {
    match raw {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let ttl = v
                .as_u64()
                .filter(|t| (1..=30 * 24 * 3600).contains(t))
                .ok_or("ttl_secs must be 1..2592000")?;
            Ok(Some(now_unix_secs() + ttl))
        }
    }
}

/// Optional declared pane ref on a card/report/page
/// (refs #786): matching key for the agent detail page,
/// never proof the pane exists (unknown stays honest).
fn valid_pane_ref(raw: Option<&Value>) -> Result<Option<String>, String> {
    match raw {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let pane = v.as_str().map(str::trim).filter(|p| {
                !p.is_empty()
                    && p.len() <= 64
                    && p.chars().all(|c| {
                        c.is_ascii_alphanumeric()
                            || matches!(c, '.' | '_' | '-' | ':' | '/')
                    })
            });
            pane.map(|p| Some(p.to_string()))
                .ok_or_else(|| "pane must be 1..64 chars [A-Za-z0-9._:/-]".into())
        }
    }
}

/// Optional declared registered-agent id on a
/// card/report/page (refs #789): attach key only, never
/// proof the agent is live (stale stays honest).
fn valid_agent_ref(raw: Option<&Value>) -> Result<Option<String>, String> {
    match raw {
        None | Some(Value::Null) => Ok(None),
        Some(v) => valid_id(v.as_str(), "agent").map(Some),
    }
}

/// Optional declared space slug (refs #789): the
/// `/localhost/<slug>/` name, never a filesystem path.
fn valid_space_ref(raw: Option<&Value>) -> Result<Option<String>, String> {
    match raw {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let slug = v.as_str().map(str::trim).filter(|s| {
                !s.is_empty()
                    && s.len() <= 64
                    && s.chars().all(|c| {
                        c.is_ascii_lowercase()
                            || c.is_ascii_digit()
                            || c == '-'
                    })
                    && !s.starts_with('-')
                    && !s.ends_with('-')
            });
            slug.map(|s| Some(s.to_string())).ok_or_else(|| {
                "space must be a slug [a-z0-9-] up to 64 chars".into()
            })
        }
    }
}

fn validate_actions(raw: Option<&Value>) -> Result<Vec<Value>, String> {
    let Some(rows) = raw else {
        return Ok(Vec::new());
    };
    let rows = rows
        .as_array()
        .ok_or("card: actions must be an array")?;
    if rows.len() > 8 {
        return Err("card: at most 8 declared actions".into());
    }
    let mut out = Vec::new();
    for row in rows {
        // Accept "approve" shorthand or {kind,label,pane,options,url}.
        let (kind, label, pane, options, url) = match row {
            Value::String(kind) => (kind.clone(), None, None, None, None),
            Value::Object(_) => (
                row.get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                row.get("label").and_then(Value::as_str).map(str::to_string),
                row.get("pane").and_then(Value::as_str).map(str::to_string),
                row.get("options").cloned(),
                row.get("url").and_then(Value::as_str).map(str::to_string),
            ),
            _ => return Err("card: action must be a string or object".into()),
        };
        if !matches!(
            kind.as_str(),
            "focus" | "ack" | "approve" | "decline" | "choose" | "open" | "refresh"
        ) {
            return Err(format!(
                "card: action {kind} invalid (focus|ack|approve|decline|choose|open|refresh)"
            ));
        }
        if kind == "focus" && pane.as_deref().unwrap_or("").is_empty() {
            return Err("card: focus action needs a pane".into());
        }
        // open is a plain link the brain renders, never a
        // callback: http/https only, no userinfo, capped.
        let url = if kind == "open" {
            let url = url.ok_or("card: open action needs a url")?;
            valid_plan_url(&url)?;
            Some(url)
        } else {
            None
        };
        let options = if kind == "choose" {
            let opts = options
                .as_ref()
                .and_then(Value::as_array)
                .ok_or("card: choose action needs options")?;
            if opts.is_empty() || opts.len() > 8 {
                return Err("card: choose options must be 1..8".into());
            }
            let mut clean = Vec::new();
            for opt in opts {
                let opt = opt
                    .as_str()
                    .filter(|o| !o.trim().is_empty() && o.chars().count() <= 80)
                    .ok_or("card: choose option must be 1..80 chars")?;
                clean.push(json!(opt));
            }
            Some(clean)
        } else {
            None
        };
        out.push(json!({
            "kind": kind,
            "label": label
                .filter(|l| l.chars().count() <= 40)
                .unwrap_or_else(|| kind.clone()),
            "pane": pane,
            "options": options,
            "url": url,
        }));
    }
    Ok(out)
}

/// Plan item / open-action URL (refs #794): http or
/// https, a real host, no userinfo, no whitespace or
/// control chars, capped. Self-hosted trackers may be
/// plain http on a private network; the link is only
/// ever rendered for the token-holding local user.
fn valid_plan_url(url: &str) -> Result<(), String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or("plan: url must start http:// or https://")?;
    if url.len() > 2048
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("plan: url over 2048 chars or has whitespace/control".into());
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("plan: url needs a host and no userinfo".into());
    }
    Ok(())
}

fn valid_short(raw: Option<&Value>, what: &str, cap: usize) -> Result<Option<String>, String> {
    match raw {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let text = v
                .as_str()
                .map(str::trim)
                .filter(|t| !t.is_empty() && t.chars().count() <= cap)
                .ok_or_else(|| format!("plan: {what} must be 1..{cap} chars"))?;
            Ok(Some(text.to_string()))
        }
    }
}

fn card_value(card: &Card, now: u64) -> Value {
    let stale = card.expires_at.is_some_and(|e| now >= e);
    json!({
        "id": card.id,
        "title": card.title,
        "status": card.status,
        "body": card.body,
        "actions": card.actions,
        "source": card.source,
        "published_at": card.published_at,
        "updated_at": card.updated_at,
        "expires_at": card.expires_at,
        "stale": stale,
        "seq": card.seq,
        "action_state": if stale
            && matches!(card.action_state.as_str(), "pending" | "delivered")
        {
            "failed"
        } else {
            card.action_state.as_str()
        },
        "action": card.action,
        "acked_by": card.acked_by,
        "pane": card.pane,
        "agent": card.agent,
        "kind": card.kind,
        "column": card.column,
        "space": card.space,
        "provider": card.provider,
        "url": card.url,
        "labels": card.labels,
    })
}

fn valid_agent_status(raw: Option<&Value>) -> Result<String, String> {
    let status = raw.and_then(Value::as_str).unwrap_or("working");
    if matches!(status, "working" | "needs-you" | "done") {
        Ok(status.to_string())
    } else {
        Err(format!(
            "agent: status {status} invalid (working|needs-you|done)"
        ))
    }
}

/// Snapshot value for one registered agent (refs
/// #789): stale is computed, status is never rewritten.
fn registered_agent_value(agent: &RegisteredAgent, now: u64) -> Value {
    json!({
        "id": agent.id,
        "name": agent.name,
        "topic": agent.topic,
        "status": agent.status,
        "space": agent.space,
        "source": agent.source,
        "registered_at": agent.registered_at,
        "last_seen": agent.last_seen,
        "ttl_secs": agent.ttl_secs,
        "stale": now > agent.last_seen.saturating_add(agent.ttl_secs),
        "seq": agent.seq,
    })
}

fn question_value(q: &Question) -> Value {
    json!({
        "id": q.id,
        "space": q.space_slug,
        "space_id": q.space_id,
        "space_label": q.space_label,
        "text": q.text,
        "state": q.state,
        "reason": q.reason,
        "asked_at": q.asked_at,
        "expires_at": q.expires_at,
        "delivered_at": q.delivered_at,
        "pane": q.pane,
        "answer": q.answer,
        "answered_at": q.answered_at,
        "answered_by": q.answered_by,
        "card": q.card_id,
        "seq": q.seq,
    })
}

/// Space master agent (refs #789): first pane in the
/// space with a known agent kind — the same rule the
/// headless ask verb uses without a focused pane.
/// Returns (address, label, status, kind).
fn master_agent(
    snapshot: &Value,
    space_id: &str,
) -> Option<(String, String, String, String)> {
    snapshot
        .get("panes")
        .and_then(Value::as_array)?
        .iter()
        .find(|p| {
            p.get("space").and_then(Value::as_str) == Some(space_id)
                && p.get("agent")
                    .and_then(|a| a.get("kind"))
                    .is_some_and(Value::is_string)
        })
        .map(|p| {
            (
                p.get("address")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                p.get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                p.get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                p.get("agent")
                    .and_then(|a| a.get("kind"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            )
        })
}

/// Upsert the dashboard card for a question (refs
/// #789): same answer on the page thread and the
/// dashboard. No declared actions on a Q&A card.
fn upsert_qa_card_locked(inner: &mut Inner, q: &Question) {
    let now = now_unix_secs();
    let title: String = format!("Q: {}", q.text).chars().take(120).collect();
    let (status, body) = match q.state.as_str() {
        "answered" => (
            "done",
            format!("Q: {}\nA: {}", q.text, q.answer.as_deref().unwrap_or("")),
        ),
        "expired" | "failed" => (
            "error",
            format!(
                "Q: {}\n{}: {}",
                q.text,
                q.state,
                q.reason.as_deref().unwrap_or("not delivered")
            ),
        ),
        _ => (
            "working",
            format!(
                "Q: {}\n{}: {}",
                q.text,
                q.state,
                q.reason.as_deref().unwrap_or("waiting for the space agent")
            ),
        ),
    };
    let source = format!("web:{}", inner.session);
    if let Some(card) = inner.cards.iter_mut().find(|c| c.id == q.card_id) {
        card.title = title;
        card.status = status.into();
        card.body = body;
        card.updated_at = now;
        card.pane = q.pane.clone();
        card.space = Some(q.space_slug.clone());
    } else {
        inner.next_seq += 1;
        let seq = inner.next_seq;
        inner.cards.push(Card {
            id: q.card_id.clone(),
            title,
            status: status.into(),
            body,
            actions: Vec::new(),
            source,
            published_at: now,
            updated_at: now,
            expires_at: None,
            pane: q.pane.clone(),
            agent: None,
            kind: "card".into(),
            column: None,
            space: Some(q.space_slug.clone()),
            provider: None,
            url: None,
            labels: Vec::new(),
            seq,
            action_state: "none".into(),
            action: None,
            acked_by: None,
        });
    }
}

impl Brain {
    pub fn new(
        session: String,
        version: String,
        settings: &crate::config::WebSettings,
        token_path: PathBuf,
    ) -> Result<Arc<Brain>, String> {
        let token = if settings.enabled {
            load_or_create_token(&token_path)?
        } else {
            String::new()
        };
        Ok(Arc::new(Brain {
            inner: Mutex::new(Inner {
                session,
                version,
                enabled: settings.enabled,
                requested_port: settings.port,
                port: None,
                web_error: if settings.enabled {
                    None
                } else {
                    Some("web disabled by config (\"web\": false)".into())
                },
                token,
                token_path,
                generation: 0,
                static_dir: settings.static_dir.clone(),
                snapshot: json!({
                    "type": "snapshot", "live": false,
                    "source": "daemon starting",
                    "machines": [], "spaces": [], "panes": [],
                    "mods": [], "handover": null,
                }),
                snapshot_serialized: String::new(),
                serial: 0,
                sink: None,
                frontends: HashMap::new(),
                core_acks: HashMap::new(),
                static_pages_cache: None,
                pane_status_since: HashMap::new(),
                space_defaults: SpaceDefaults::default(),
                space_config_cache: HashMap::new(),
                registered_agents: Vec::new(),
                questions: Vec::new(),
                hc_socket: None,
                cards: Vec::new(),
                plan_sources: HashMap::new(),
                reports: Vec::new(),
                html_pages: Vec::new(),
                next_seq: 0,
            }),
            changed: Condvar::new(),
        }))
    }

    pub fn set_sink(&self, sink: Arc<dyn Fn(Value) + Send + Sync>) {
        self.inner.lock().unwrap().sink = Some(sink);
    }

    /// Latest hc socket (daemon refresh loop, refs
    /// #789): space-page question delivery reuses the
    /// headless ask terminal.send path; None queues
    /// honestly instead of faking delivery.
    pub fn set_hc_socket(&self, socket: Option<PathBuf>) {
        self.inner.lock().unwrap().hc_socket = socket;
    }

    /// Register/update a non-pane agent's presence
    /// (refs #789). Stable id updates in place (stable
    /// row order); last-seen is brain-stamped here,
    /// never publisher-supplied.
    pub fn register_agent(
        &self,
        req: &Value,
        source: &str,
    ) -> Result<Value, String> {
        let agent = req.get("agent").unwrap_or(req);
        let id = valid_id(agent.get("id").and_then(Value::as_str), "agent")?;
        let name = agent
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|n| !n.is_empty() && n.chars().count() <= 64)
            .ok_or("agent: name required, up to 64 chars")?
            .to_string();
        let topic = agent
            .get("topic")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if topic.chars().count() > 160 {
            return Err("agent: topic up to 160 chars".into());
        }
        let status = valid_agent_status(agent.get("status"))?;
        let space = valid_space_ref(agent.get("space"))?;
        let ttl_secs = match agent.get("ttl_secs") {
            None | Some(Value::Null) => 900,
            Some(v) => v
                .as_u64()
                .filter(|t| (10..=86_400).contains(t))
                .ok_or("agent: ttl_secs must be 10..86400")?,
        };
        let now = now_unix_secs();
        let value = {
            let mut inner = self.inner.lock().unwrap();
            if let Some(existing) =
                inner.registered_agents.iter_mut().find(|a| a.id == id)
            {
                existing.name = name;
                existing.topic = topic;
                existing.status = status;
                existing.space = space;
                existing.source = source.to_string();
                existing.last_seen = now;
                existing.ttl_secs = ttl_secs;
                registered_agent_value(existing, now)
            } else {
                if inner.registered_agents.len() >= 100 {
                    return Err(
                        "agent: 100 registered agents/session cap reached"
                            .into(),
                    );
                }
                inner.next_seq += 1;
                let seq = inner.next_seq;
                inner.registered_agents.push(RegisteredAgent {
                    id,
                    name,
                    topic,
                    status,
                    space,
                    source: source.to_string(),
                    registered_at: now,
                    last_seen: now,
                    ttl_secs,
                    seq,
                });
                registered_agent_value(
                    inner.registered_agents.last().unwrap(),
                    now,
                )
            }
        };
        self.bump();
        Ok(json!({"ok": true, "agent": value}))
    }

    /// Heartbeat a registered agent (refs #789):
    /// stamps last-seen, optionally updates
    /// status/topic. Unknown id is a named error —
    /// register first, never silently created here.
    pub fn heartbeat_agent(
        &self,
        req: &Value,
        source: &str,
    ) -> Result<Value, String> {
        let agent = req.get("agent").unwrap_or(req);
        let id = valid_id(agent.get("id").and_then(Value::as_str), "agent")?;
        let status = match agent.get("status") {
            None | Some(Value::Null) => None,
            Some(_) => Some(valid_agent_status(agent.get("status"))?),
        };
        let topic = match agent.get("topic") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let topic = v.as_str().unwrap_or("").trim().to_string();
                if topic.chars().count() > 160 {
                    return Err("agent: topic up to 160 chars".into());
                }
                Some(topic)
            }
        };
        let now = now_unix_secs();
        let value = {
            let mut inner = self.inner.lock().unwrap();
            let existing = inner
                .registered_agents
                .iter_mut()
                .find(|a| a.id == id)
                .ok_or_else(|| {
                    format!(
                        "agent: unknown agent {id}; register first (agent-register --id {id} ...)"
                    )
                })?;
            if let Some(status) = status {
                existing.status = status;
            }
            if let Some(topic) = topic {
                existing.topic = topic;
            }
            existing.source = source.to_string();
            existing.last_seen = now;
            registered_agent_value(existing, now)
        };
        self.bump();
        Ok(json!({"ok": true, "agent": value}))
    }

    /// Ask the space agent from its web page (refs
    /// #789): creates the question + dashboard card,
    /// attempts delivery to the space master agent
    /// through the existing ask routing, and queues
    /// honestly (named reason + expiry) when there is
    /// no agent or it is busy. Never fake delivered.
    pub fn ask_space(
        &self,
        slug: &str,
        text: &str,
        actor: &str,
    ) -> Result<Value, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("ask: text required (non-empty)".into());
        }
        if text.len() > 4 * 1024 {
            return Err(format!(
                "ask: text {} bytes over 4KiB cap",
                text.len()
            ));
        }
        let now = now_unix_secs();
        let id = {
            let mut inner = self.inner.lock().unwrap();
            let configs = space_configs_map_locked(&mut inner);
            let entry = space_entries(&inner.snapshot, &configs)
                .into_iter()
                .find(|e| e.slug == slug)
                .ok_or_else(|| {
                    format!(
                        "ask: no such space {slug:?} (local spaces \
                         only; open from the dashboard)"
                    )
                })?;
            if inner.questions.len() >= 200 {
                return Err(
                    "ask: 200 questions/session cap reached".into(),
                );
            }
            inner.next_seq += 1;
            let seq = inner.next_seq;
            let id = format!("q-{seq}-{}", &random_hex(3));
            let question = Question {
                card_id: format!("qa-{seq}"),
                id: id.clone(),
                space_slug: entry.slug,
                space_id: entry.space_id,
                space_label: entry.label,
                text: text.to_string(),
                state: "queued".into(),
                reason: Some(format!("queued by {actor}")),
                asked_at: now,
                expires_at: now + 600,
                delivered_at: None,
                pane: None,
                answer: None,
                answered_at: None,
                answered_by: None,
                seq,
                last_try: 0,
            };
            upsert_qa_card_locked(&mut inner, &question);
            inner.questions.push(question);
            id
        };
        self.bump();
        self.try_deliver_queued();
        let inner = self.inner.lock().unwrap();
        let q = inner
            .questions
            .iter()
            .find(|q| q.id == id)
            .ok_or("ask: question vanished")?;
        Ok(json!({"ok": true, "question": question_value(q)}))
    }

    /// Retry queued questions (refs #789): throttled
    /// per question, expires past the named expiry.
    /// Called from ask/thread/snapshot/register paths
    /// — never from set_snapshot (the refresh loop
    /// holds the shared lock there; send is IO).
    pub fn try_deliver_queued(&self) {
        let now = now_unix_secs();
        let due: Vec<String> = {
            let mut inner = self.inner.lock().unwrap();
            let mut changed = false;
            for q in inner.questions.iter_mut() {
                if q.state == "queued" && now >= q.expires_at {
                    q.state = "expired".into();
                    q.reason = Some(
                        "expired before an agent could take it; \
                         ask again"
                            .into(),
                    );
                    changed = true;
                }
            }
            if changed {
                let expired: Vec<Question> = inner
                    .questions
                    .iter()
                    .filter(|q| q.state == "expired")
                    .cloned()
                    .collect();
                for q in &expired {
                    upsert_qa_card_locked(&mut inner, q);
                }
            }
            let due: Vec<String> = inner
                .questions
                .iter()
                .filter(|q| {
                    q.state == "queued"
                        && now.saturating_sub(q.last_try) >= 2
                })
                .map(|q| q.id.clone())
                .collect();
            if changed {
                drop(inner);
                self.bump();
            }
            due
        };
        for id in due {
            self.attempt_delivery(&id);
        }
    }

    fn attempt_delivery(&self, id: &str) {
        let now = now_unix_secs();
        let (question, snapshot, hc_socket) = {
            let mut inner = self.inner.lock().unwrap();
            let Some(q) = inner.questions.iter_mut().find(|q| q.id == id)
            else {
                return;
            };
            if q.state != "queued" {
                return;
            }
            q.last_try = now;
            (
                q.clone(),
                inner.snapshot.clone(),
                inner.hc_socket.clone(),
            )
        };
        // Decide outside the lock; send is IO.
        let master = master_agent(&snapshot, &question.space_id);
        let (state, reason, pane) = match master {
            None => (
                "queued",
                Some(format!(
                    "no agent in {} yet",
                    question.space_label
                )),
                None,
            ),
            Some((_, _, status, _))
                if status == "working" || status == "blocked" =>
            {
                (
                    "queued",
                    Some(format!("agent busy ({status})")),
                    None,
                )
            }
            Some((address, _, _, _)) => match hc_socket {
                None => (
                    "queued",
                    Some("hc not connected".into()),
                    None,
                ),
                Some(socket) => {
                    // Same framing family as headless ask,
                    // plus the answer route. One line:
                    // terminal.send submits the text.
                    let formatted = format!(
                        "[ask · web · {} · human] {} — \
                         [web question {}: answer with: \
                         herdr-rtui agent-answer {} \
                         --text \"<answer>\"]",
                        question.space_label,
                        question.text.replace('\n', " "),
                        question.id,
                        question.id,
                    );
                    match crate::hc::send_line(&socket, &address, &formatted)
                    {
                        Ok(()) => ("delivered", None, Some(address)),
                        Err(e) => (
                            "queued",
                            Some(format!("delivery failed: {e}")),
                            None,
                        ),
                    }
                }
            },
        };
        let changed = {
            let mut inner = self.inner.lock().unwrap();
            let Some(q) = inner.questions.iter_mut().find(|q| q.id == id)
            else {
                return;
            };
            if q.state != "queued" {
                return;
            }
            let changed = q.state != state
                || q.reason != reason
                || q.pane != pane;
            q.state = state.into();
            q.reason = reason;
            if state == "delivered" {
                q.delivered_at = Some(now);
                q.pane = pane;
            }
            let q = q.clone();
            upsert_qa_card_locked(&mut inner, &q);
            changed
        };
        if changed {
            self.bump();
        }
    }

    /// Answer a space-page question (refs #789): one
    /// answer wins; unknown/expired/already-answered
    /// are named errors. The same answer lands in the
    /// page thread and the dashboard card.
    pub fn answer_question(
        &self,
        req: &Value,
        source: &str,
    ) -> Result<Value, String> {
        let id = req
            .get("question")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let text = req
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if id.is_empty() {
            return Err("agent-answer: question id required".into());
        }
        if text.is_empty() {
            return Err("agent-answer: --text required (non-empty)".into());
        }
        if text.len() > 16 * 1024 {
            return Err(format!(
                "agent-answer: text {} bytes over 16KiB cap",
                text.len()
            ));
        }
        let now = now_unix_secs();
        let value = {
            let mut inner = self.inner.lock().unwrap();
            let q = inner
                .questions
                .iter_mut()
                .find(|q| q.id == id)
                .ok_or_else(|| {
                    format!("agent-answer: unknown question {id}")
                })?;
            if q.state == "answered" {
                return Err(format!(
                    "agent-answer: question {id} already answered \
                     by {} at {}",
                    q.answered_by.as_deref().unwrap_or("?"),
                    q.answered_at.unwrap_or(0),
                ));
            }
            if q.state == "expired" || now >= q.expires_at {
                q.state = "expired".into();
                return Err(format!(
                    "agent-answer: question {id} expired; \
                     the asker can ask again"
                ));
            }
            q.state = "answered".into();
            q.reason = None;
            q.answer = Some(text);
            q.answered_at = Some(now);
            q.answered_by = Some(source.to_string());
            let q = q.clone();
            upsert_qa_card_locked(&mut inner, &q);
            question_value(&q)
        };
        self.bump();
        Ok(json!({"ok": true, "question": value}))
    }

    /// Q&A thread + agent availability for one space
    /// page (refs #789). Retries queued delivery so a
    /// page left open delivers when the agent frees.
    pub fn space_thread(&self, slug: &str) -> Result<Value, String> {
        self.try_deliver_queued();
        let mut inner = self.inner.lock().unwrap();
        let configs = space_configs_map_locked(&mut inner);
        let entry = space_entries(&inner.snapshot, &configs)
            .into_iter()
            .find(|e| e.slug == slug)
            .ok_or_else(|| {
                format!(
                    "thread: no such space {slug:?} (local spaces \
                     only; open from the dashboard)"
                )
            })?;
        let now = now_unix_secs();
        let master = master_agent(&inner.snapshot, &entry.space_id);
        let (available, status, label, pane, reason) = match &master {
            None => (
                false,
                Value::Null,
                Value::Null,
                Value::Null,
                json!(format!("no agent in {} yet", entry.label)),
            ),
            Some((address, label, status, kind)) => {
                let busy = status == "working" || status == "blocked";
                (
                    !busy,
                    json!(status),
                    json!(format!("{kind} · {label}")),
                    json!(address),
                    if busy {
                        json!(format!("agent busy ({status})"))
                    } else {
                        Value::Null
                    },
                )
            }
        };
        let registered: Vec<Value> = inner
            .registered_agents
            .iter()
            .filter(|a| a.space.as_deref() == Some(slug))
            .map(|a| registered_agent_value(a, now))
            .collect();
        let mut questions: Vec<&Question> = inner
            .questions
            .iter()
            .filter(|q| q.space_slug == slug)
            .collect();
        questions.sort_by_key(|q| q.seq);
        let questions: Vec<Value> = questions
            .iter()
            .rev()
            .take(50)
            .rev()
            .map(|q| question_value(q))
            .collect();
        // Declared-action cards for this space (or its
        // master pane) render in the widget; clicking
        // posts the existing /api/action card route.
        let cards: Vec<Value> = inner
            .cards
            .iter()
            .filter(|c| {
                !c.actions.is_empty()
                    && (c.space.as_deref() == Some(slug)
                        || (master.is_some()
                            && c.pane.as_deref()
                                == master.as_ref().map(|m| m.0.as_str())))
            })
            .map(|c| card_value(c, now))
            .collect();
        Ok(json!({
            "space": {
                "slug": entry.slug,
                "label": entry.label,
                "href": format!("/localhost/{}/", entry.slug),
            },
            "agent": {
                "available": available,
                "status": status,
                "label": label,
                "pane": pane,
                "reason": reason,
                "registered": registered,
            },
            "questions": questions,
            "cards": cards,
        }))
    }

    fn broadcast(&self, event: Value) {
        let sink = self.inner.lock().unwrap().sink.clone();
        if let Some(sink) = sink {
            sink(event);
        }
    }

    /// Wake WebSocket writers and tell headless clients
    /// the snapshot changed. Call after any brain change
    /// that is not already a refresh-loop snapshot.
    pub fn bump(&self) {
        {
            let mut inner = self.inner.lock().unwrap();
            inner.serial += 1;
        }
        self.changed.notify_all();
        self.broadcast(json!({
            "type": "event", "event": "snapshot.invalidated",
        }));
    }

    pub fn enabled(&self) -> bool {
        self.inner.lock().unwrap().enabled
    }

    pub fn session(&self) -> String {
        self.inner.lock().unwrap().session.clone()
    }

    /// Feed the latest headless snapshot; returns the
    /// enriched snapshot (base + web/cards/…) the daemon
    /// stores and serves to headless clients.
    pub fn set_snapshot(&self, base: Value) -> Value {
        let enriched = {
            let mut inner = self.inner.lock().unwrap();
            // A core ack lives only while its pane stays
            // blocked; a new block later needs a new ack.
            let blocked: std::collections::HashSet<String> = base
                .get("panes")
                .and_then(Value::as_array)
                .map(|panes| {
                    panes
                        .iter()
                        .filter(|p| {
                            p.get("status").and_then(Value::as_str)
                                == Some("blocked")
                        })
                        .filter_map(|p| {
                            p.get("address")
                                .and_then(Value::as_str)
                                .map(str::to_string)
                        })
                        .collect()
                })
                .unwrap_or_default();
            inner.core_acks.retain(|pane, _| blocked.contains(pane));
            // Status age (refs #786): stamp when the
            // daemon first sees a pane in a status;
            // drop panes that left the snapshot.
            let now = now_unix_secs();
            let mut seen: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            if let Some(panes) = base.get("panes").and_then(Value::as_array) {
                for pane in panes {
                    let Some(addr) =
                        pane.get("address").and_then(Value::as_str)
                    else {
                        continue;
                    };
                    let status = pane
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .to_string();
                    seen.insert(addr.to_string());
                    match inner.pane_status_since.get(addr) {
                        Some((prev, _)) if *prev == status => {}
                        _ => {
                            inner.pane_status_since
                                .insert(addr.to_string(), (status, now));
                        }
                    }
                }
            }
            inner.pane_status_since.retain(|addr, _| seen.contains(addr));
            inner.snapshot = base;
            let enriched = enrich_locked(&mut inner);
            let serialized = enriched.to_string();
            if serialized != inner.snapshot_serialized {
                inner.snapshot_serialized = serialized;
                inner.serial += 1;
            }
            enriched
        };
        self.changed.notify_all();
        enriched
    }

    pub fn snapshot_value(&self) -> Value {
        // Queued space questions deliver/expire even
        // when only the dashboard is open (throttled).
        self.try_deliver_queued();
        let mut inner = self.inner.lock().unwrap();
        enrich_locked(&mut inner)
    }

    pub fn base_snapshot(&self) -> Value {
        self.inner.lock().unwrap().snapshot.clone()
    }

    /// Web status for the snapshot / daemon-info verb.
    /// `include_link` adds the token fragment link — only
    /// ever over the owner-only headless socket (TUI
    /// copy-link), never in the web snapshot itself.
    pub fn web_value(&self, include_link: bool) -> Value {
        let inner = self.inner.lock().unwrap();
        web_value_locked(&inner, include_link)
    }

    pub fn daemon_info(&self) -> Value {
        let inner = self.inner.lock().unwrap();
        json!({
            "type": "daemon-info",
            "version": inner.version,
            "protocol": crate::headless::PROTOCOL_VERSION,
            "session": inner.session,
            "web": web_value_locked(&inner, true),
        })
    }

    /// Rotate the token: old links, cookies and open
    /// WebSockets die at once. Returns the new link.
    pub fn rotate(&self) -> Result<Value, String> {
        let link = {
            let mut inner = self.inner.lock().unwrap();
            if !inner.enabled {
                return Err("web: disabled by config (\"web\": false)".into());
            }
            let token = random_hex(32);
            write_token_file(&inner.token_path, &token)?;
            inner.token = token;
            inner.generation += 1;
            inner.serial += 1;
            web_value_locked(&inner, true)
        };
        self.changed.notify_all();
        Ok(link)
    }

    /// Register/update a frontend (TUI) on its headless
    /// connection: focus + live badges flow to the web.
    pub fn register_frontend(&self, conn_id: u64, value: &Value) {
        let kind = value
            .get("kind")
            .and_then(Value::as_str)
            .filter(|k| matches!(*k, "tui" | "vscode" | "web" | "cli"))
            .unwrap_or("tui")
            .to_string();
        let name: String = value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("frontend")
            .trim()
            .chars()
            .take(64)
            .collect();
        let badges: Vec<Value> = value
            .get("badges")
            .and_then(Value::as_array)
            .map(|rows| {
                rows.iter()
                    .take(16)
                    .filter_map(|b| {
                        let module = b.get("mod")?.as_str()?;
                        let text = b.get("text")?.as_str()?;
                        Some(json!({
                            "mod": module.chars().take(64).collect::<String>(),
                            "text": text.chars().take(32).collect::<String>(),
                        }))
                    })
                    .collect()
            })
            .unwrap_or_default();
        {
            let mut inner = self.inner.lock().unwrap();
            let since = inner
                .frontends
                .get(&conn_id)
                .and_then(|f| f.get("since").cloned())
                .unwrap_or_else(|| json!(now_unix_secs()));
            inner.frontends.insert(
                conn_id,
                json!({
                    "kind": kind,
                    "name": if name.is_empty() { "frontend".into() } else { name },
                    "focus": value.get("focus").cloned().unwrap_or(Value::Null),
                    "badges": badges,
                    "since": since,
                }),
            );
            inner.serial += 1;
        }
        self.changed.notify_all();
        self.broadcast(json!({
            "type": "event", "event": "snapshot.invalidated",
        }));
    }

    pub fn unregister_frontend(&self, conn_id: u64) {
        let removed = {
            let mut inner = self.inner.lock().unwrap();
            let removed = inner.frontends.remove(&conn_id).is_some();
            if removed {
                inner.serial += 1;
            }
            removed
        };
        if removed {
            self.changed.notify_all();
            self.broadcast(json!({
                "type": "event", "event": "snapshot.invalidated",
            }));
        }
    }

    /// Web focus: validate against the brain snapshot,
    /// then broadcast `focus.request` to headless
    /// frontends; a registered TUI moves its real focus.
    /// No TUI registered = named in the reply, never fake.
    pub fn request_focus(&self, pane: &str, actor: &str) -> Result<Value, String> {
        let (space, tui_count) = {
            let inner = self.inner.lock().unwrap();
            let found = inner
                .snapshot
                .get("panes")
                .and_then(Value::as_array)
                .and_then(|panes| {
                    panes.iter().find(|p| {
                        p.get("address").and_then(Value::as_str) == Some(pane)
                    })
                })
                .ok_or_else(|| format!("focus: unknown pane {pane}"))?;
            (
                found.get("space").cloned().unwrap_or(Value::Null),
                inner
                    .frontends
                    .values()
                    .filter(|f| f.get("kind").and_then(Value::as_str) == Some("tui"))
                    .count(),
            )
        };
        self.broadcast(json!({
            "type": "event", "event": "focus.request",
            "pane": pane, "space": space, "actor": actor,
        }));
        Ok(json!({
            "ok": true, "pane": pane, "space": space,
            "tui_frontends": tui_count,
            "note": if tui_count == 0 {
                "no TUI registered; focus recorded for the next TUI"
            } else {
                "focus sent to registered TUI"
            },
        }))
    }

    /// Brain-local ack for a generic blocked pane.
    pub fn ack_pane(&self, pane: &str, actor: &str) -> Result<Value, String> {
        {
            let mut inner = self.inner.lock().unwrap();
            let blocked = inner
                .snapshot
                .get("panes")
                .and_then(Value::as_array)
                .is_some_and(|panes| {
                    panes.iter().any(|p| {
                        p.get("address").and_then(Value::as_str) == Some(pane)
                            && p.get("status").and_then(Value::as_str)
                                == Some("blocked")
                    })
                });
            if !blocked {
                return Err(format!(
                    "ack: pane {pane} is not blocked in the current snapshot"
                ));
            }
            inner.core_acks.insert(
                pane.to_string(),
                json!({"by": actor, "at": now_unix_secs()}),
            );
            inner.serial += 1;
        }
        self.changed.notify_all();
        self.broadcast(json!({
            "type": "event", "event": "snapshot.invalidated",
        }));
        Ok(json!({"ok": true, "pane": pane, "acked": true}))
    }

    /// Wire global config defaults under per-space
    /// overrides (refs #787); called by the daemon once
    /// at startup from its loaded config.
    pub fn set_space_defaults(&self, defaults: SpaceDefaults) {
        let mut inner = self.inner.lock().unwrap();
        inner.space_defaults = defaults;
        inner.space_config_cache.clear();
        inner.static_pages_cache = None;
        inner.serial += 1;
    }

    /// Web Config Space-tab write (refs #787 slice 1):
    /// resolve the space from the current snapshot (never
    /// a client-supplied path), validate + write its
    /// `.herdr/config.json` safe key (`value: None` =
    /// Reset), clear caches so it applies live, and
    /// return the updated editor entry.
    pub fn space_config_write(
        &self,
        space_id: &str,
        key: &str,
        value: Option<&Value>,
    ) -> Result<Value, String> {
        let (dir, installed) = {
            let inner = self.inner.lock().unwrap();
            let space = inner
                .snapshot
                .get("spaces")
                .and_then(Value::as_array)
                .and_then(|spaces| {
                    spaces.iter().find(|sp| {
                        sp.get("id").and_then(Value::as_str)
                            == Some(space_id)
                    })
                })
                .ok_or_else(|| {
                    format!("space config: unknown space {space_id}")
                })?;
            if space.get("machine").and_then(Value::as_str)
                != Some("local")
            {
                return Err(
                    "space config: remote spaces have no local .herdr/config.json here"
                        .into(),
                );
            }
            let dir = space
                .get("dir")
                .and_then(Value::as_str)
                .filter(|d| !d.is_empty())
                .ok_or_else(|| {
                    "space config: space has no working dir".to_string()
                })?
                .to_string();
            (dir, inner.space_defaults.installed_mods.clone())
        };
        let path = crate::space_config::write_key(
            Path::new(&dir),
            key,
            value,
            &installed,
        )?;
        let entry = {
            let mut inner = self.inner.lock().unwrap();
            inner.space_config_cache.remove(&dir);
            inner.static_pages_cache = None;
            inner.serial += 1;
            space_configs_locked(&mut inner)
                .into_iter()
                .find(|e| {
                    e.get("id").and_then(Value::as_str) == Some(space_id)
                })
                .unwrap_or(Value::Null)
        };
        self.changed.notify_all();
        self.broadcast(json!({
            "type": "event", "event": "snapshot.invalidated",
        }));
        Ok(json!({
            "ok": true,
            "path": path.display().to_string(),
            "space_config": entry,
        }))
    }

    /// Publish/update a declarative card (refs #782).
    /// Stable id updates in place (stable row order);
    /// source/time are brain-stamped, never publisher-
    /// supplied. No raw HTML: body is plain text.
    pub fn publish_card(
        &self,
        req: &Value,
        source: &str,
    ) -> Result<Value, String> {
        let card = req.get("card").unwrap_or(req);
        let id = valid_id(card.get("id").and_then(Value::as_str), "card")?;
        let title = valid_title(card.get("title").and_then(Value::as_str))?;
        let status = card
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("info");
        if !matches!(
            status,
            "needs-you" | "working" | "done" | "info" | "error"
        ) {
            return Err(format!(
                "card: status {status} invalid (needs-you|working|done|info|error)"
            ));
        }
        let body = card.get("body").and_then(Value::as_str).unwrap_or("");
        if body.len() > 16 * 1024 {
            return Err(format!(
                "card: body {} bytes over 16KiB cap",
                body.len()
            ));
        }
        let actions = validate_actions(card.get("actions"))?;
        let pane = valid_pane_ref(card.get("pane"))?;
        let agent = valid_agent_ref(card.get("agent"))?;
        let space = valid_space_ref(card.get("space"))?;
        let expires_at = ttl_expiry(card.get("ttl_secs"))?;
        let now = now_unix_secs();
        let has_callback = actions.iter().any(|a| {
            matches!(
                a.get("kind").and_then(Value::as_str),
                Some("approve" | "decline" | "choose" | "refresh")
            )
        });
        let value = {
            let mut inner = self.inner.lock().unwrap();
            if let Some(existing) =
                inner.cards.iter_mut().find(|c| c.id == id)
            {
                existing.title = title;
                existing.status = status.to_string();
                existing.body = body.to_string();
                existing.actions = actions;
                existing.source = source.to_string();
                existing.updated_at = now;
                existing.expires_at = expires_at;
                existing.pane = pane;
                existing.agent = agent;
                existing.space = space;
                existing.action_state =
                    if has_callback { "pending" } else { "none" }.into();
                existing.action = None;
                existing.acked_by = None;
                card_value(existing, now)
            } else {
                if inner.cards.len() >= 200 {
                    return Err(
                        "card: 200 cards/session cap reached; update an existing id or let cards expire"
                            .into(),
                    );
                }
                inner.next_seq += 1;
                let seq = inner.next_seq;
                inner.cards.push(Card {
                    id,
                    title,
                    status: status.to_string(),
                    body: body.to_string(),
                    actions,
                    source: source.to_string(),
                    published_at: now,
                    updated_at: now,
                    expires_at,
                    pane,
                    agent,
                    kind: "card".into(),
                    column: None,
                    space,
                    provider: None,
                    url: None,
                    labels: Vec::new(),
                    seq,
                    action_state: if has_callback {
                        "pending"
                    } else {
                        "none"
                    }
                    .into(),
                    action: None,
                    acked_by: None,
                });
                card_value(inner.cards.last().unwrap(), now)
            }
        };
        self.bump();
        Ok(json!({"ok": true, "card": value}))
    }

    /// Publish a batch of plan items (refs #794): the
    /// generic mod -> web bridge. Replace-by-source:
    /// items from this source that are absent from the
    /// batch are removed (a closed issue leaves the
    /// board), present ids update in place keeping
    /// their stable order, new ids append. Validation
    /// is all-or-nothing. Source/time brain-stamped;
    /// column meaning is the publisher's, core stays
    /// tracker-agnostic. A delivered-but-unacked action
    /// survives republish (a polling mod must not erase
    /// a click); an acked action resets for the next
    /// cycle (e.g. refresh).
    pub fn publish_plan_items(
        &self,
        req: &Value,
        source: &str,
    ) -> Result<Value, String> {
        let items = req
            .get("items")
            .and_then(Value::as_array)
            .ok_or("plan: items array required")?;
        if items.len() > 200 {
            return Err(format!(
                "plan: {} items over 200/source cap",
                items.len()
            ));
        }
        let expires_at = ttl_expiry(req.get("ttl_secs"))?;
        let note = valid_short(req.get("note"), "note", 200)?;
        struct Parsed {
            id: String,
            title: String,
            column: String,
            space: Option<String>,
            provider: Option<String>,
            url: Option<String>,
            labels: Vec<String>,
            body: String,
            actions: Vec<Value>,
            pane: Option<String>,
        }
        let mut parsed: Vec<Parsed> = Vec::new();
        for item in items {
            let id = valid_id(item.get("id").and_then(Value::as_str), "plan")?;
            if parsed.iter().any(|x: &Parsed| x.id == id) {
                return Err(format!("plan: duplicate id {id} in batch"));
            }
            let title = item
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|t| !t.is_empty() && t.chars().count() <= 240)
                .ok_or("plan: title required, up to 240 chars")?
                .to_string();
            let column = item
                .get("column")
                .and_then(Value::as_str)
                .unwrap_or("unsorted");
            if !matches!(
                column,
                "needs-you" | "doing" | "next" | "blocked" | "unsorted"
            ) {
                return Err(format!(
                    "plan: column {column} invalid (needs-you|doing|next|blocked|unsorted)"
                ));
            }
            let url = valid_short(item.get("url"), "url", 2048)?;
            if let Some(url) = &url {
                valid_plan_url(url)?;
            }
            let labels = match item.get("labels") {
                None | Some(Value::Null) => Vec::new(),
                Some(v) => {
                    let rows = v.as_array().ok_or("plan: labels must be an array")?;
                    if rows.len() > 16 {
                        return Err("plan: at most 16 labels".into());
                    }
                    let mut out = Vec::new();
                    for row in rows {
                        let label = row
                            .as_str()
                            .map(str::trim)
                            .filter(|t| !t.is_empty() && t.chars().count() <= 64)
                            .ok_or("plan: label must be 1..64 chars")?;
                        out.push(label.to_string());
                    }
                    out
                }
            };
            let body = item.get("body").and_then(Value::as_str).unwrap_or("");
            if body.len() > 4 * 1024 {
                return Err("plan: body over 4KiB cap".into());
            }
            parsed.push(Parsed {
                id,
                title,
                column: column.to_string(),
                space: valid_short(item.get("space"), "space", 128)?,
                provider: valid_short(item.get("provider"), "provider", 64)?,
                url,
                labels,
                body: body.to_string(),
                actions: validate_actions(item.get("actions"))?,
                pane: valid_pane_ref(item.get("pane"))?,
            });
        }
        let now = now_unix_secs();
        let (count, needs_you) = {
            let mut inner = self.inner.lock().unwrap();
            // Id collisions with other sources / plain
            // cards are named, never silently taken over.
            for item in &parsed {
                if let Some(existing) =
                    inner.cards.iter().find(|c| c.id == item.id)
                {
                    if existing.kind != "plan-item" || existing.source != source {
                        return Err(format!(
                            "plan: id {} already owned by {} ({})",
                            item.id, existing.source, existing.kind
                        ));
                    }
                }
            }
            let plan_total = inner
                .cards
                .iter()
                .filter(|c| c.kind == "plan-item" && c.source != source)
                .count()
                + parsed.len();
            if plan_total > 500 {
                return Err("plan: 500 plan items/session cap reached".into());
            }
            // Remove this source's items absent from batch.
            let keep: std::collections::HashSet<&str> =
                parsed.iter().map(|x| x.id.as_str()).collect();
            inner.cards.retain(|c| {
                !(c.kind == "plan-item"
                    && c.source == source
                    && !keep.contains(c.id.as_str()))
            });
            for item in parsed {
                let has_callback = item.actions.iter().any(|a| {
                    matches!(
                        a.get("kind").and_then(Value::as_str),
                        Some("approve" | "decline" | "choose" | "refresh")
                    )
                });
                if let Some(existing) =
                    inner.cards.iter_mut().find(|c| c.id == item.id)
                {
                    existing.title = item.title;
                    existing.status = if item.column == "needs-you" {
                        "needs-you".into()
                    } else if item.column == "doing" {
                        "working".into()
                    } else {
                        "info".into()
                    };
                    existing.body = item.body;
                    existing.actions = item.actions;
                    existing.updated_at = now;
                    existing.expires_at = expires_at;
                    existing.pane = item.pane;
                    existing.column = Some(item.column);
                    existing.space = item.space;
                    existing.provider = item.provider;
                    existing.url = item.url;
                    existing.labels = item.labels;
                    if existing.action_state != "delivered" {
                        existing.action_state =
                            if has_callback { "pending" } else { "none" }.into();
                        existing.action = None;
                        existing.acked_by = None;
                    }
                } else {
                    inner.next_seq += 1;
                    let seq = inner.next_seq;
                    inner.cards.push(Card {
                        id: item.id,
                        title: item.title,
                        status: if item.column == "needs-you" {
                            "needs-you".into()
                        } else if item.column == "doing" {
                            "working".into()
                        } else {
                            "info".into()
                        },
                        body: item.body,
                        actions: item.actions,
                        source: source.to_string(),
                        published_at: now,
                        updated_at: now,
                        expires_at,
                        pane: item.pane,
                        agent: None,
                        kind: "plan-item".into(),
                        column: Some(item.column),
                        space: item.space,
                        provider: item.provider,
                        url: item.url,
                        labels: item.labels,
                        seq,
                        action_state: if has_callback {
                            "pending"
                        } else {
                            "none"
                        }
                        .into(),
                        action: None,
                        acked_by: None,
                    });
                }
            }
            let count = inner
                .cards
                .iter()
                .filter(|c| c.kind == "plan-item" && c.source == source)
                .count();
            inner.plan_sources.insert(
                source.to_string(),
                json!({
                    "source": source,
                    "published_at": now,
                    "expires_at": expires_at,
                    "count": count,
                    "note": note,
                }),
            );
            let needs_you = inner
                .cards
                .iter()
                .filter(|c| {
                    c.kind == "plan-item"
                        && c.column.as_deref() == Some("needs-you")
                        && !c.expires_at.is_some_and(|e| now >= e)
                })
                .count();
            (count, needs_you)
        };
        self.bump();
        self.broadcast(json!({
            "type": "event", "event": "plan.needs-you",
            "count": needs_you, "source": source,
        }));
        Ok(json!({
            "ok": true, "source": source, "count": count,
            "needs_you": needs_you, "url": "/plan",
        }))
    }

    pub fn publish_report(
        &self,
        req: &Value,
        source: &str,
    ) -> Result<Value, String> {
        let report = req.get("report").unwrap_or(req);
        let id = valid_id(report.get("id").and_then(Value::as_str), "report")?;
        let title = valid_title(report.get("title").and_then(Value::as_str))?;
        let markdown = report
            .get("markdown")
            .and_then(Value::as_str)
            .ok_or("report: markdown required")?;
        if markdown.len() > 256 * 1024 {
            return Err(format!(
                "report: markdown {} bytes over 256KiB cap",
                markdown.len()
            ));
        }
        let expires_at = ttl_expiry(report.get("ttl_secs"))?;
        let pane = valid_pane_ref(report.get("pane"))?;
        let agent = valid_agent_ref(report.get("agent"))?;
        let space = valid_space_ref(report.get("space"))?;
        let now = now_unix_secs();
        {
            let mut inner = self.inner.lock().unwrap();
            if let Some(existing) =
                inner.reports.iter_mut().find(|r| r.id == id)
            {
                existing.title = title.clone();
                existing.markdown = markdown.to_string();
                existing.source = source.to_string();
                existing.published_at = now;
                existing.expires_at = expires_at;
                existing.pane = pane;
                existing.agent = agent;
                existing.space = space;
            } else {
                if inner.reports.len() >= 100 {
                    return Err("report: 100 reports/session cap reached".into());
                }
                inner.next_seq += 1;
                let seq = inner.next_seq;
                inner.reports.push(Report {
                    id: id.clone(),
                    title: title.clone(),
                    markdown: markdown.to_string(),
                    source: source.to_string(),
                    published_at: now,
                    expires_at,
                    pane,
                    agent,
                    space,
                    seq,
                });
            }
        }
        self.bump();
        self.broadcast(json!({
            "type": "event", "event": "report.published",
            "id": id, "title": title, "source": source,
        }));
        Ok(json!({"ok": true, "report": {"id": id, "title": title, "url": format!("/report/{id}")}}))
    }

    pub fn publish_html(
        &self,
        req: &Value,
        source: &str,
    ) -> Result<Value, String> {
        let page = req.get("page").unwrap_or(req);
        let id = valid_id(page.get("id").and_then(Value::as_str), "html")?;
        let title = valid_title(page.get("title").and_then(Value::as_str))?;
        let html = page
            .get("html")
            .and_then(Value::as_str)
            .ok_or("html: html required")?;
        if html.len() > 1024 * 1024 {
            return Err(format!(
                "html: {} bytes over 1MiB cap",
                html.len()
            ));
        }
        let expires_at = ttl_expiry(page.get("ttl_secs"))?;
        let pane = valid_pane_ref(page.get("pane"))?;
        let agent = valid_agent_ref(page.get("agent"))?;
        let space = valid_space_ref(page.get("space"))?;
        let now = now_unix_secs();
        {
            let mut inner = self.inner.lock().unwrap();
            if let Some(existing) =
                inner.html_pages.iter_mut().find(|r| r.id == id)
            {
                existing.title = title.clone();
                existing.html = html.to_string();
                existing.source = source.to_string();
                existing.published_at = now;
                existing.expires_at = expires_at;
                existing.pane = pane;
                existing.agent = agent;
                existing.space = space;
            } else {
                if inner.html_pages.len() >= 50 {
                    return Err("html: 50 pages/session cap reached".into());
                }
                inner.next_seq += 1;
                let seq = inner.next_seq;
                inner.html_pages.push(HtmlPage {
                    id: id.clone(),
                    title: title.clone(),
                    html: html.to_string(),
                    source: source.to_string(),
                    published_at: now,
                    expires_at,
                    pane,
                    agent,
                    space,
                    seq,
                });
            }
        }
        self.bump();
        self.broadcast(json!({
            "type": "event", "event": "report.published",
            "id": id, "title": title, "source": source,
        }));
        Ok(json!({"ok": true, "page": {"id": id, "title": title, "url": format!("/html/{id}")}}))
    }

    fn report_html(&self, id: &str) -> Option<(String, String, String)> {
        let inner = self.inner.lock().unwrap();
        inner
            .reports
            .iter()
            .find(|r| r.id == id)
            .map(|r| (r.title.clone(), r.source.clone(), r.markdown.clone()))
    }

    fn page_html(&self, id: &str) -> Option<String> {
        let inner = self.inner.lock().unwrap();
        inner
            .html_pages
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.html.clone())
    }

    fn static_dir(&self) -> Option<PathBuf> {
        self.inner.lock().unwrap().static_dir.clone()
    }

    /// Click a declared card action (refs #782).
    /// approve/decline/choose exist only when declared;
    /// one click wins, later clicks see already-answered.
    /// focus/ack are brain-local. Never guessed keys.
    pub fn click_card_action(
        &self,
        card_id: &str,
        kind: &str,
        option: Option<&str>,
        actor: &str,
    ) -> Result<Value, String> {
        let now = now_unix_secs();
        let result = {
            let mut inner = self.inner.lock().unwrap();
            let card = inner
                .cards
                .iter_mut()
                .find(|c| c.id == card_id)
                .ok_or_else(|| format!("card: unknown card {card_id}"))?;
            if card.expires_at.is_some_and(|e| now >= e) {
                if matches!(card.action_state.as_str(), "pending" | "delivered") {
                    card.action_state = "failed".into();
                }
                return Err(format!(
                    "card {card_id} expired; action {kind} not delivered"
                ));
            }
            let declared = card
                .actions
                .iter()
                .find(|a| a.get("kind").and_then(Value::as_str) == Some(kind))
                .cloned()
                .ok_or_else(|| {
                    format!("card {card_id}: action {kind} not declared")
                })?;
            match kind {
                "focus" => {
                    let pane = declared
                        .get("pane")
                        .and_then(Value::as_str)
                        .ok_or("card focus action has no pane")?
                        .to_string();
                    // Released below via request_focus path:
                    // encode as a marker the caller resolves.
                    json!({"ok": true, "focus_pane": pane})
                }
                "ack" => {
                    card.acked_by = Some(actor.to_string());
                    json!({"ok": true, "card": card_id, "acked": true})
                }
                "open" => {
                    return Err(format!(
                        "card {card_id}: open is a link, not a callback"
                    ))
                }
                "approve" | "decline" | "choose" | "refresh" => {
                    if kind == "choose" {
                        let option = option.ok_or("choose: option required")?;
                        let ok = declared
                            .get("options")
                            .and_then(Value::as_array)
                            .is_some_and(|opts| {
                                opts.iter().any(|o| o.as_str() == Some(option))
                            });
                        if !ok {
                            return Err(format!(
                                "choose: option {option:?} not declared on card {card_id}"
                            ));
                        }
                    }
                    if let Some(prev) = &card.action {
                        return Err(format!(
                            "card {card_id} already answered: {} by {} at {}",
                            prev.get("action")
                                .and_then(Value::as_str)
                                .unwrap_or("?"),
                            prev.get("actor")
                                .and_then(Value::as_str)
                                .unwrap_or("?"),
                            prev.get("at").and_then(Value::as_u64).unwrap_or(0),
                        ));
                    }
                    card.action = Some(json!({
                        "action": kind,
                        "option": option,
                        "actor": actor,
                        "at": now,
                    }));
                    card.action_state = "delivered".into();
                    json!({
                        "ok": true, "card": card_id,
                        "action": kind, "option": option,
                        "state": "delivered",
                        "note": "delivered to publisher wait; ack pending",
                    })
                }
                other => return Err(format!("card: unknown action {other}")),
            }
        };
        if let Some(pane) = result.get("focus_pane").and_then(Value::as_str) {
            let pane = pane.to_string();
            return self.request_focus(&pane, actor);
        }
        self.changed.notify_all();
        self.bump();
        Ok(result)
    }

    /// Publisher wait: blocks until a declared action is
    /// clicked, the card expires (failed, named), or the
    /// timeout passes (state stays pending).
    pub fn wait_action(
        &self,
        card_id: &str,
        timeout: Duration,
    ) -> Result<Value, String> {
        let deadline = std::time::Instant::now() + timeout;
        let mut inner = self.inner.lock().unwrap();
        loop {
            let now = now_unix_secs();
            let card = inner
                .cards
                .iter_mut()
                .find(|c| c.id == card_id)
                .ok_or_else(|| format!("card: unknown card {card_id}"))?;
            if let Some(action) = &card.action {
                let mut out = action.clone();
                out["card"] = json!(card_id);
                out["state"] = json!(card.action_state);
                return Ok(out);
            }
            if card.action_state == "none" {
                return Err(format!(
                    "card {card_id} declares no approve/decline/choose/refresh action"
                ));
            }
            if card.expires_at.is_some_and(|e| now >= e) {
                card.action_state = "failed".into();
                drop(inner);
                self.bump();
                return Err(format!(
                    "card {card_id} expired before an action; state failed"
                ));
            }
            if std::time::Instant::now() >= deadline {
                return Err(format!(
                    "wait-action: timeout waiting on card {card_id} (still pending)"
                ));
            }
            let wait = deadline
                .saturating_duration_since(std::time::Instant::now())
                .min(Duration::from_millis(250));
            inner = self.changed.wait_timeout(inner, wait).unwrap().0;
        }
    }

    /// Publisher ack: delivered -> acked/done. Without a
    /// delivered action this errors, never fake success.
    pub fn ack_action(&self, card_id: &str) -> Result<Value, String> {
        {
            let mut inner = self.inner.lock().unwrap();
            let card = inner
                .cards
                .iter_mut()
                .find(|c| c.id == card_id)
                .ok_or_else(|| format!("card: unknown card {card_id}"))?;
            if card.action.is_none() {
                return Err(format!(
                    "card {card_id}: nothing delivered to ack (state {})",
                    card.action_state
                ));
            }
            card.action_state = "acked".into();
        }
        self.changed.notify_all();
        self.bump();
        Ok(json!({
            "ok": true, "card": card_id,
            "state": "acked", "done": true,
        }))
    }

    fn token_ok(&self, candidate: &str) -> bool {
        let inner = self.inner.lock().unwrap();
        inner.enabled
            && !inner.token.is_empty()
            && constant_time_eq(candidate, &inner.token)
    }

    fn generation(&self) -> u64 {
        self.inner.lock().unwrap().generation
    }

    /// Named web failure (token file, all ports busy):
    /// web off, daemon and TUI unaffected.
    pub fn set_port_error(&self, error: String) {
        self.set_port(None, Some(error));
    }

    fn set_port(&self, port: Option<u16>, error: Option<String>) {
        {
            let mut inner = self.inner.lock().unwrap();
            inner.port = port;
            inner.web_error = error;
            inner.serial += 1;
        }
        self.changed.notify_all();
        self.broadcast(json!({
            "type": "event", "event": "snapshot.invalidated",
        }));
    }
}

fn web_value_locked(inner: &Inner, include_link: bool) -> Value {
    let url = inner
        .port
        .map(|p| format!("http://127.0.0.1:{p}/"));
    let link = if include_link {
        match (&url, inner.enabled) {
            (Some(url), true) => {
                Some(format!("{url}#t={}", inner.token))
            }
            _ => None,
        }
    } else {
        None
    };
    json!({
        "enabled": inner.enabled,
        "port": inner.port,
        "requested_port": inner.requested_port,
        "url": url,
        "link": link,
        "error": inner.web_error,
        "session": inner.session,
        "daemon_version": inner.version,
        "static_dir": inner.static_dir.as_ref().map(|p| p.display().to_string()),
    })
}


// --- Per-space config (refs #787 slice 1) ---

/// Cached `.herdr/config.json` for one space dir:
/// discovery stats ancestors, the parsed file is reused
/// while path+mtime+len hold, so snapshot enrichment at
/// idle never re-reads config files. An external edit
/// (mtime/len change) applies on the next enrichment.
fn space_config_cached(
    inner: &mut Inner,
    dir: &str,
) -> crate::space_config::SpaceConfig {
    let home = crate::config::user_home();
    let Some((ancestor, path)) =
        crate::space_config::find_config_path(Path::new(dir), &home)
    else {
        inner.space_config_cache.remove(dir);
        return crate::space_config::SpaceConfig::default();
    };
    let meta = std::fs::metadata(&path).ok();
    let mtime = meta.as_ref().and_then(|m| m.modified().ok());
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    if let Some((cached_path, cached_mtime, cached_len, cfg)) =
        inner.space_config_cache.get(dir)
    {
        if *cached_path == path
            && *cached_mtime == mtime
            && *cached_len == len
        {
            return cfg.clone();
        }
    }
    let cfg = crate::space_config::load_config(
        &ancestor,
        &path,
        &inner.space_defaults.installed_mods,
    );
    inner.space_config_cache.insert(
        dir.to_string(),
        (path, mtime, len, cfg.clone()),
    );
    cfg
}

/// One Config-editor entry per local space with a dir:
/// effective value + source badge per safe key
/// (`this space` | `settings.json` | `default`), the
/// config path (would-be path + `exists: false` before
/// first save), installed mods for the pinned picker,
/// and every named warning.
fn space_configs_locked(inner: &mut Inner) -> Vec<Value> {
    let spaces: Vec<Value> = inner
        .snapshot
        .get("spaces")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for space in &spaces {
        if space.get("machine").and_then(Value::as_str) != Some("local") {
            continue;
        }
        let Some(dir) = space
            .get("dir")
            .and_then(Value::as_str)
            .filter(|d| !d.is_empty())
        else {
            continue;
        };
        let label = space
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("space")
            .to_string();
        let cfg = space_config_cached(inner, dir);
        let defaults = inner.space_defaults.clone();
        let mut warnings = cfg.warnings.clone();
        // A configured pages_dir that exists but is not a
        // jailed folder inside the space (symlink escape
        // / not a dir) is refused at serve time — named
        // here too, never silent.
        if let Some(rel) = &cfg.web_pages_dir {
            let candidate = Path::new(dir).join(rel);
            if std::fs::symlink_metadata(&candidate).is_ok()
                && pages_root(dir, rel).is_none()
            {
                warnings.push(format!(
                    "space config: web.pages_dir {rel:?} for {label} refused (symlink escape or not a folder inside the space); pages not served"
                ));
            }
        }
        let color = match &cfg.color {
            Some(color) => json!({"value": color, "source": "this space"}),
            None => match defaults
                .space_colors
                .get(&format!("local/{label}"))
                .or_else(|| defaults.space_colors.get(&label))
            {
                Some(color) => {
                    json!({"value": color, "source": "settings.json"})
                }
                None => json!({"value": null, "source": "default"}),
            },
        };
        let row = |value: Value, source: &str| {
            json!({"value": value, "source": source})
        };
        let values = json!({
            "color": color,
            "web.pages": match cfg.web_pages {
                Some(b) => row(json!(b), "this space"),
                None => row(json!(true), "default"),
            },
            "web.pages_dir": match &cfg.web_pages_dir {
                Some(d) => row(json!(d), "this space"),
                None => row(json!("pages"), "default"),
            },
            "stack_default": match cfg.stack_default {
                Some(b) => row(json!(b), "this space"),
                None => row(
                    json!(defaults.stack_default),
                    &defaults.stack_source,
                ),
            },
            "pinned_mods": match &cfg.pinned_mods {
                Some(names) => row(json!(names), "this space"),
                None => row(
                    json!(defaults.pinned_mods),
                    &defaults.pinned_source,
                ),
            },
        });
        let (path, exists) = match &cfg.path {
            Some(path) => (path.display().to_string(), true),
            None => (
                Path::new(dir)
                    .join(".herdr")
                    .join("config.json")
                    .display()
                    .to_string(),
                false,
            ),
        };
        out.push(json!({
            "id": space.get("id").cloned().unwrap_or(Value::Null),
            "label": label,
            "dir": dir,
            "path": path,
            "exists": exists,
            "values": values,
            "warnings": warnings,
            "installed_mods": defaults.installed_mods,
        }));
    }
    out
}

// --- Space pages (refs #784) ---

/// One local space in the `/localhost/<slug>/`
/// namespace (refs #784 pages, #789 front door).
/// `root` is the canonical `pages/` dir when the
/// working dir has one; the slug is the URL name,
/// never a filesystem path.
struct SpaceEntry {
    slug: String,
    label: String,
    root: Option<PathBuf>,
    space_id: String,
}

/// Slug for `/localhost/<slug>/`: last label segment
/// (fish label `~/p/my-proj` -> `my-proj`), lowercased,
/// non `[a-z0-9]` runs collapse to `-`, capped, never
/// empty (`space` fallback). Collisions get `-2`, `-3`
/// in snapshot order (see `space_pages`).
fn space_slug(label: &str, dir: &str) -> String {
    let base = label
        .rsplit('/')
        .find(|part| !part.is_empty() && *part != "~" && *part != ".")
        .unwrap_or(label);
    let mut slug = String::new();
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if !slug.is_empty() {
        return slug;
    }
    // Label had no ASCII (e.g. CJK only): fall back to
    // the dir basename, then a fixed name.
    let dir_base = Path::new(dir)
        .file_name()
        .map(|b| b.to_string_lossy().into_owned())
        .unwrap_or_default();
    if dir_base != base {
        let from_dir = space_slug(&dir_base, "");
        if from_dir != "space" {
            return from_dir;
        }
    }
    "space".to_string()
}

/// Canonical pages root for a space dir + relative
/// folder (`pages` default, `web.pages_dir` override
/// refs #787), or None. Read-only: never creates the
/// folder. A symlinked folder (escape out of the
/// working dir) is refused by strict canonical
/// equality, as is a missing/non-dir folder. Remote
/// spaces never reach here (caller filters local).
fn pages_root(dir: &str, rel: &str) -> Option<PathBuf> {
    let pages = Path::new(dir).join(rel);
    let meta = std::fs::symlink_metadata(&pages).ok()?;
    if !meta.file_type().is_dir() {
        return None;
    }
    let root = pages.canonicalize().ok()?;
    let dir_canon = Path::new(dir).canonicalize().ok()?;
    if root != dir_canon.join(rel) {
        return None;
    }
    Some(root)
}

/// All local spaces with collision-safe slugs in the
/// `/localhost/<slug>/` namespace. Pass 1: spaces
/// with a served pages folder, assigned first exactly
/// as #784/#787 did, so an existing pages slug never
/// changes when a no-pages space appears. Per-space
/// config applies (refs #787): `web.pages: false`
/// means no static serving, `web.pages_dir` renames
/// the folder. Pass 2: every other local space takes
/// the remaining slugs for the #789 agent front door
/// only (`root: None`, generated page + ask, never
/// static files — a pages-off space serves no static
/// content). Remote spaces are absent, never faked.
fn space_entries(
    snapshot: &Value,
    configs: &HashMap<String, crate::space_config::SpaceConfig>,
) -> Vec<SpaceEntry> {
    let mut out: Vec<SpaceEntry> = Vec::new();
    let mut used: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    let Some(spaces) = snapshot.get("spaces").and_then(Value::as_array)
    else {
        return out;
    };
    let local: Vec<&Value> = spaces
        .iter()
        .filter(|sp| {
            sp.get("machine").and_then(Value::as_str) == Some("local")
        })
        .collect();
    // Pass 1: served-pages spaces (#784 slug order).
    // Pass 2: the rest (#789 front door only).
    for want_pages in [true, false] {
        for space in &local {
            let dir = space
                .get("dir")
                .and_then(Value::as_str)
                .unwrap_or("");
            let cfg = configs.get(dir);
            let root = if dir.is_empty()
                || cfg.and_then(|c| c.web_pages) == Some(false)
            {
                None
            } else {
                let rel = cfg
                    .and_then(|c| c.web_pages_dir.as_deref())
                    .unwrap_or("pages");
                pages_root(dir, rel)
            };
            if root.is_some() != want_pages {
                continue;
            }
            let label = space
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("space")
                .to_string();
            let base = space_slug(&label, dir);
            let mut slug = base.clone();
            let mut n = 2;
            while used.contains(&slug) {
                slug = format!("{base}-{n}");
                n += 1;
            }
            used.insert(slug.clone());
            let space_id = space
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            out.push(SpaceEntry { slug, label, root, space_id });
        }
    }
    out
}

/// Local spaces with a served pages folder, snapshot
/// order (stable rows), collision-safe slugs
/// (refs #784, per-space config refs #787). Only
/// spaces with served pages are returned; a space
/// without one is absent, never auto-created.
fn space_pages(
    snapshot: &Value,
    configs: &HashMap<String, crate::space_config::SpaceConfig>,
) -> Vec<SpaceEntry> {
    space_entries(snapshot, configs)
        .into_iter()
        .filter(|e| e.root.is_some())
        .collect()
}

fn percent_encode_segment(segment: &str) -> String {
    let mut out = String::new();
    for b in segment.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// HTML pages under a pages root for the dashboard
/// grouping: recursive, depth/entry/listing capped,
/// symlinks skipped (escape is refused at serve time
/// too), sorted by relative path for stable rows.
/// Returns (pages, truncated).
fn list_space_pages(slug: &str, root: &Path) -> (Vec<Value>, bool) {
    const MAX_DEPTH: usize = 4;
    const MAX_SCAN: usize = 1000;
    const MAX_LIST: usize = 50;
    let mut found: Vec<String> = Vec::new();
    let mut scanned = 0usize;
    let mut truncated = false;
    let mut stack: Vec<(PathBuf, usize, String)> =
        vec![(root.to_path_buf(), 0, String::new())];
    while let Some((dir, depth, prefix)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            scanned += 1;
            if scanned > MAX_SCAN {
                truncated = true;
                break;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            if file_type.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((entry.path(), depth + 1, rel));
                }
            } else if file_type.is_file() {
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".html") || lower.ends_with(".htm") {
                    found.push(rel);
                }
            }
        }
        if truncated {
            break;
        }
    }
    found.sort();
    if found.len() > MAX_LIST {
        truncated = true;
        found.truncate(MAX_LIST);
    }
    let pages = found
        .iter()
        .map(|rel| {
            let href = format!(
                "/localhost/{slug}/{}",
                rel.split('/')
                    .map(percent_encode_segment)
                    .collect::<Vec<_>>()
                    .join("/")
            );
            json!({"name": rel, "href": href})
        })
        .collect();
    (pages, truncated)
}

/// Snapshot `static_pages` values, cached 5 s per
/// space-set so 2 s snapshot refresh + WebSocket
/// enrichment never walk pages trees at idle. Slug +
/// label + href only, no absolute path, no token.
/// Per-space configs by space dir for every local
/// space in the snapshot (refs #787), through the
/// mtime cache so external edits apply live.
fn space_configs_map_locked(
    inner: &mut Inner,
) -> HashMap<String, crate::space_config::SpaceConfig> {
    let mut configs: HashMap<String, crate::space_config::SpaceConfig> =
        HashMap::new();
    if let Some(spaces) =
        inner.snapshot.get("spaces").and_then(Value::as_array).cloned()
    {
        for space in &spaces {
            if space.get("machine").and_then(Value::as_str) == Some("local")
            {
                if let Some(dir) = space
                    .get("dir")
                    .and_then(Value::as_str)
                    .filter(|d| !d.is_empty())
                {
                    let cfg = space_config_cached(inner, dir);
                    configs.insert(dir.to_string(), cfg);
                }
            }
        }
    }
    configs
}

fn static_pages_cached(inner: &mut Inner) -> Vec<Value> {
    // Per-space config (refs #787) decides pages on/off
    // + folder; its parsed values join the cache key so
    // an external edit or web save relists at once.
    let configs = space_configs_map_locked(inner);
    let config_key = configs
        .iter()
        .map(|(dir, cfg)| {
            format!(
                "{dir}|{:?}|{:?}",
                cfg.web_pages, cfg.web_pages_dir
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let key = format!(
        "{}\n{config_key}",
        inner
        .snapshot
        .get("spaces")
        .and_then(Value::as_array)
        .map(|spaces| {
            spaces
                .iter()
                .map(|s| {
                    format!(
                        "{}|{}|{}",
                        s.get("id").and_then(Value::as_str).unwrap_or(""),
                        s.get("machine").and_then(Value::as_str).unwrap_or(""),
                        s.get("dir").and_then(Value::as_str).unwrap_or("")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
    );
    if let Some((cached_key, at, values)) = &inner.static_pages_cache {
        if *cached_key == key && at.elapsed() < Duration::from_secs(5) {
            return values.clone();
        }
    }
    let values: Vec<Value> = space_pages(&inner.snapshot, &configs)
        .iter()
        .map(|sp| {
            let (pages, truncated) = list_space_pages(
                &sp.slug,
                sp.root.as_ref().expect("space_pages root"),
            );
            json!({
                "slug": sp.slug,
                "space_id": sp.space_id,
                "label": sp.label,
                "machine": "localhost",
                "href": format!("/localhost/{}/", sp.slug),
                "pages": pages,
                "truncated": truncated,
            })
        })
        .collect();
    inner.static_pages_cache =
        Some((key, std::time::Instant::now(), values.clone()));
    values
}


/// Slug piece for the agent detail URL (refs #786):
/// lowercased, non `[a-z0-9]` runs collapse to `-`,
/// capped, `fallback` when nothing ASCII survives.
fn slug_piece(raw: &str, fallback: &str) -> String {
    let mut slug = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        fallback.to_string()
    } else {
        slug
    }
}

/// Does a card belong to this pane? Declared `pane`
/// field, or a declared focus/ack action naming it.
/// Source text is never guessed into a match.
fn card_matches_pane(card: &Card, address: &str) -> bool {
    card.pane.as_deref() == Some(address)
        || card.actions.iter().any(|a| {
            a.get("pane").and_then(Value::as_str) == Some(address)
        })
}

/// Agent-center rows (refs #786 pane agents, #789
/// registered non-pane agents beside them): pane rows
/// in snapshot order, slug = label + pane address;
/// registered rows after, in registration order, slug
/// from the stable id. Collisions get `-2`/`-3`.
/// Status/space/machine/handover come from the headless
/// snapshot; pane age is brain-observed status age;
/// registered age is since brain-stamped last-seen and
/// stale past TTL (status never rewritten). Blocked
/// reason is the matching needs-you card title or
/// honestly null; pages link only when known.
fn agent_values(
    inner: &Inner,
    static_pages: &[Value],
    entries: &[SpaceEntry],
) -> Vec<Value> {
    let now = now_unix_secs();
    let spaces: HashMap<String, (String, String)> = inner
        .snapshot
        .get("spaces")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|sp| {
                    Some((
                        sp.get("id").and_then(Value::as_str)?.to_string(),
                        (
                            sp.get("label")
                                .and_then(Value::as_str)
                                .unwrap_or("space")
                                .to_string(),
                            sp.get("machine")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown")
                                .to_string(),
                        ),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let handover = inner.snapshot.get("handover").cloned().unwrap_or(Value::Null);
    let mut used: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    let mut unique_slug = |base: String,
                           used: &mut std::collections::HashSet<String>| {
        let mut slug = base.clone();
        let mut n = 2;
        while used.contains(&slug) {
            slug = format!("{base}-{n}");
            n += 1;
        }
        used.insert(slug.clone());
        slug
    };
    let mut out = Vec::new();
    let panes: Vec<Value> = inner
        .snapshot
        .get("panes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for pane in &panes {
        let Some(address) = pane.get("address").and_then(Value::as_str)
        else {
            continue;
        };
        let label = pane
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or(address)
            .to_string();
        let kind = pane
            .get("agent")
            .and_then(|a| a.get("kind"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let base = format!(
            "{}-{}",
            slug_piece(kind.as_deref().unwrap_or(&label), "agent"),
            slug_piece(address, "pane")
        );
        let slug = unique_slug(base, &mut used);
        let status = pane
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        let space_id = pane
            .get("space")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let (space_label, space_machine) = spaces
            .get(&space_id)
            .cloned()
            .unwrap_or_else(|| ("unknown".into(), "unknown".into()));
        let machine = pane
            .get("machine")
            .and_then(Value::as_str)
            .unwrap_or(&space_machine)
            .to_string();
        let status_since = inner
            .pane_status_since
            .get(address)
            .filter(|(prev, _)| *prev == status)
            .map(|(_, since)| *since);
        let blocked_reason = if status == "blocked" {
            inner
                .cards
                .iter()
                .filter(|c| {
                    c.status == "needs-you" && card_matches_pane(c, address)
                })
                .max_by_key(|c| c.seq)
                .map(|c| c.title.clone())
        } else {
            None
        };
        let pages = static_pages.iter().find(|sp| {
            sp.get("space_id").and_then(Value::as_str)
                == Some(space_id.as_str())
        });
        let pages_href = pages
            .and_then(|sp| sp.get("href").and_then(Value::as_str))
            .map(str::to_string);
        let space_slug = entries
            .iter()
            .find(|e| e.space_id == space_id)
            .map(|e| e.slug.clone());
        let held = handover.get("pane").and_then(Value::as_str)
            == Some(address);
        out.push(json!({
            "kind": "pane",
            "slug": slug,
            "href": format!("/localhost/agent/{slug}/"),
            "address": address,
            "agent_id": Value::Null,
            "label": label,
            "topic": Value::Null,
            "status": status,
            "agent_kind": kind,
            "reach": pane.get("agent")
                .and_then(|a| a.get("reach")).cloned().unwrap_or(Value::Null),
            "machine": machine,
            "space": space_id,
            "space_label": space_label,
            "space_slug": space_slug,
            "status_since": status_since,
            "age_secs": status_since.map(|since| now.saturating_sub(since)),
            "last_seen": Value::Null,
            "stale": false,
            "blocked_reason": blocked_reason,
            "pages_href": pages_href,
            "handover": if held { handover.clone() } else { Value::Null },
            "cards": inner.cards.iter()
                .filter(|c| card_matches_pane(c, address))
                .map(|c| c.id.clone()).collect::<Vec<_>>(),
            "reports": inner.reports.iter()
                .filter(|r| r.pane.as_deref() == Some(address))
                .map(|r| r.id.clone()).collect::<Vec<_>>(),
            "html_pages": inner.html_pages.iter()
                .filter(|r| r.pane.as_deref() == Some(address))
                .map(|r| r.id.clone()).collect::<Vec<_>>(),
        }));
    }
    // Registered non-pane agents (refs #789), stable
    // registration order, beside the pane agents.
    let mut registered: Vec<&RegisteredAgent> =
        inner.registered_agents.iter().collect();
    registered.sort_by_key(|a| a.seq);
    for agent in registered {
        let slug = unique_slug(slug_piece(&agent.id, "agent"), &mut used);
        let stale =
            now > agent.last_seen.saturating_add(agent.ttl_secs);
        out.push(json!({
            "kind": "registered",
            "slug": slug,
            "href": format!("/localhost/agent/{slug}/"),
            "address": Value::Null,
            "agent_id": agent.id,
            "label": agent.name,
            "topic": agent.topic,
            "status": agent.status,
            "agent_kind": Value::Null,
            "reach": Value::Null,
            "machine": "localhost",
            "space": Value::Null,
            "space_label": agent.space.clone()
                .unwrap_or_else(|| "sidechat".into()),
            "space_slug": agent.space,
            "status_since": Value::Null,
            "age_secs": now.saturating_sub(agent.last_seen),
            "last_seen": agent.last_seen,
            "registered_at": agent.registered_at,
            "ttl_secs": agent.ttl_secs,
            "stale": stale,
            "source": agent.source,
            "blocked_reason": Value::Null,
            "pages_href": agent.space.as_ref()
                .map(|slug| format!("/localhost/{slug}/")),
            "handover": Value::Null,
            "cards": inner.cards.iter()
                .filter(|c| c.agent.as_deref() == Some(agent.id.as_str()))
                .map(|c| c.id.clone()).collect::<Vec<_>>(),
            "reports": inner.reports.iter()
                .filter(|r| r.agent.as_deref() == Some(agent.id.as_str()))
                .map(|r| r.id.clone()).collect::<Vec<_>>(),
            "html_pages": inner.html_pages.iter()
                .filter(|r| r.agent.as_deref() == Some(agent.id.as_str()))
                .map(|r| r.id.clone()).collect::<Vec<_>>(),
        }));
    }
    out
}

fn enrich_locked(inner: &mut Inner) -> Value {
    let mut out = inner.snapshot.clone();
    if !out.is_object() {
        out = json!({"type": "snapshot", "live": false});
    }
    out["web"] = web_value_locked(inner, false);
    let now = now_unix_secs();
    let mut cards: Vec<&Card> = inner.cards.iter().collect();
    cards.sort_by_key(|c| c.seq);
    out["cards"] = Value::Array(
        cards.iter().map(|c| card_value(c, now)).collect(),
    );
    // Plan items (refs #794): same cards, plan view.
    // Stale = batch ttl passed (publishing mod stopped
    // or provider unreachable); named, never dropped.
    out["plan_items"] = Value::Array(
        cards
            .iter()
            .filter(|c| c.kind == "plan-item")
            .map(|c| card_value(c, now))
            .collect(),
    );
    let mut plan_sources: Vec<Value> =
        inner.plan_sources.values().cloned().collect();
    for src in plan_sources.iter_mut() {
        let stale = src
            .get("expires_at")
            .and_then(Value::as_u64)
            .is_some_and(|e| now >= e);
        src["stale"] = json!(stale);
    }
    plan_sources.sort_by(|a, b| {
        a.get("source").and_then(Value::as_str).cmp(&b.get("source").and_then(Value::as_str))
    });
    out["plan_sources"] = Value::Array(plan_sources);
    let mut reports: Vec<&Report> = inner.reports.iter().collect();
    reports.sort_by_key(|r| r.seq);
    out["reports"] = Value::Array(
        reports
            .iter()
            .map(|r| {
                json!({
                    "id": r.id, "title": r.title, "source": r.source,
                    "published_at": r.published_at,
                    "expires_at": r.expires_at,
                    "stale": r.expires_at.is_some_and(|e| now >= e),
                    "pane": r.pane,
                    "agent": r.agent,
                    "space": r.space,
                    "seq": r.seq,
                })
            })
            .collect(),
    );
    let mut pages: Vec<&HtmlPage> = inner.html_pages.iter().collect();
    pages.sort_by_key(|r| r.seq);
    out["html_pages"] = Value::Array(
        pages
            .iter()
            .map(|r| {
                json!({
                    "id": r.id, "title": r.title, "source": r.source,
                    "published_at": r.published_at,
                    "expires_at": r.expires_at,
                    "stale": r.expires_at.is_some_and(|e| now >= e),
                    "pane": r.pane,
                    "agent": r.agent,
                    "space": r.space,
                    "seq": r.seq,
                })
            })
            .collect(),
    );
    let space_configs = space_configs_locked(inner);
    // Effective per-space color (refs #787) rides on the
    // space row itself so every face shows the same
    // identity colour; null/absent = no override.
    if let Some(spaces) = out.get_mut("spaces").and_then(Value::as_array_mut)
    {
        for space in spaces.iter_mut() {
            let id = space.get("id").cloned().unwrap_or(Value::Null);
            if let Some(entry) =
                space_configs.iter().find(|e| e.get("id") == Some(&id))
            {
                if let Some(color) = entry
                    .get("values")
                    .and_then(|v| v.get("color"))
                    .and_then(|c| c.get("value"))
                    .and_then(Value::as_str)
                {
                    space["color"] = json!(color);
                }
            }
        }
    }
    out["space_configs"] = Value::Array(space_configs);
    let static_pages = static_pages_cached(inner);
    let configs = space_configs_map_locked(inner);
    let entries = space_entries(&inner.snapshot, &configs);
    out["agents"] =
        Value::Array(agent_values(inner, &static_pages, &entries));
    // Space rows gain their /localhost/<slug>/ front
    // door (refs #789); remote spaces stay slugless.
    if let Some(spaces) = out.get_mut("spaces").and_then(Value::as_array_mut)
    {
        for space in spaces.iter_mut() {
            let id = space
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if let Some(entry) = entries.iter().find(|e| e.space_id == id) {
                space["slug"] = json!(entry.slug);
                space["href"] = json!(format!("/localhost/{}/", entry.slug));
            }
        }
    }
    let mut questions: Vec<&Question> = inner.questions.iter().collect();
    questions.sort_by_key(|q| q.seq);
    out["questions"] = Value::Array(
        questions.iter().map(|q| question_value(q)).collect(),
    );
    out["static_pages"] = Value::Array(static_pages);
    let mut frontends: Vec<(u64, Value)> =
        inner.frontends.iter().map(|(k, v)| (*k, v.clone())).collect();
    frontends.sort_by_key(|(k, _)| *k);
    out["frontends"] =
        Value::Array(frontends.into_iter().map(|(_, v)| v).collect());
    out["core_acks"] = Value::Object(
        inner
            .core_acks
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    );
    // Live TUI setBadge wins over declared state in the
    // dashboard snapshot (refs #782): the badge a user
    // sees in the TUI is the badge the web shows.
    if let Some(mods) = out.get_mut("mods").and_then(Value::as_array_mut) {
        for entry in mods.iter_mut() {
            let name = entry.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            for frontend in inner.frontends.values() {
                if let Some(badges) =
                    frontend.get("badges").and_then(Value::as_array)
                {
                    for badge in badges {
                        if badge.get("mod").and_then(Value::as_str) == Some(name.as_str()) {
                            if let Some(text) =
                                badge.get("text").and_then(Value::as_str)
                            {
                                entry["badge"] = json!(text);
                                entry["live_badge"] = json!(true);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// Bind 127.0.0.1 on the configured port, falling to the
/// next free port; all busy = web off with a named error,
/// daemon/TUI unaffected. Blocking accept loop on its
/// own thread; one thread per connection.
pub fn serve(brain: Arc<Brain>) {
    if !brain.enabled() {
        return;
    }
    std::thread::spawn(move || {
        let requested = brain.inner.lock().unwrap().requested_port;
        let mut listener = None;
        let mut last_err = String::new();
        for offset in 0..PORT_FALLBACK_TRIES {
            let Some(port) = requested.checked_add(offset) else {
                break;
            };
            match TcpListener::bind(("127.0.0.1", port)) {
                Ok(l) => {
                    listener = Some((l, port));
                    break;
                }
                Err(e) => last_err = e.to_string(),
            }
        }
        let Some((listener, port)) = listener else {
            brain.set_port(
                None,
                Some(format!(
                    "web: ports {requested}-{} all busy ({last_err}); web off, TUI unaffected",
                    requested.saturating_add(PORT_FALLBACK_TRIES - 1)
                )),
            );
            return;
        };
        brain.set_port(Some(port), None);
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    let brain = brain.clone();
                    std::thread::spawn(move || {
                        handle_connection(&brain, stream, port);
                    });
                }
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    });
}

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        if let Some(pos) = buf
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
        {
            break pos + 4;
        }
        if buf.len() > HEAD_LIMIT {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return None,
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let raw_path = parts.next()?.to_string();
    let path = raw_path
        .split('?')
        .next()
        .unwrap_or("/")
        .to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(
                k.trim().to_ascii_lowercase(),
                v.trim().to_string(),
            );
        }
    }
    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if content_length > BODY_LIMIT {
        return None;
    }
    let mut body = buf[head_end..].to_vec();
    while body.len() < content_length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    body.truncate(content_length);
    Some(Request { method, path, headers, body })
}

/// DNS-rebinding defence: Host must name this loopback
/// port; Origin, when present, must be this origin.
fn host_origin_ok(req: &Request, port: u16) -> bool {
    let host_ok = req.headers.get("host").is_some_and(|h| {
        h == &format!("127.0.0.1:{port}")
            || h == &format!("localhost:{port}")
    });
    if !host_ok {
        return false;
    }
    match req.headers.get("origin") {
        None => true,
        Some(origin) => {
            origin == &format!("http://127.0.0.1:{port}")
                || origin == &format!("http://localhost:{port}")
        }
    }
}

fn cookie_token(req: &Request, port: u16) -> Option<String> {
    let cookie = req.headers.get("cookie")?;
    let name = format!("rtui_web_{port}=");
    cookie
        .split(';')
        .map(str::trim)
        .find_map(|part| part.strip_prefix(&name))
        .map(str::to_string)
}

fn authed(brain: &Brain, req: &Request, port: u16) -> bool {
    cookie_token(req, port)
        .is_some_and(|t| brain.token_ok(&t))
}

fn respond(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    extra_headers: &[(&str, String)],
) {
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn respond_json(stream: &mut TcpStream, status: &str, value: &Value) {
    respond(
        stream,
        status,
        "application/json",
        value.to_string().as_bytes(),
        &[("Cache-Control", "no-store".into())],
    );
}

const DASHBOARD_CSP: &str = "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; frame-src 'self'; base-uri 'none'; form-action 'self'";

fn handle_connection(brain: &Brain, mut stream: TcpStream, port: u16) {
    let Some(req) = read_request(&mut stream) else {
        return;
    };
    if !host_origin_ok(&req, port) {
        respond_json(
            &mut stream,
            "403 Forbidden",
            &json!({"error": "web: Host/Origin rejected (loopback dashboard only)"}),
        );
        return;
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => {
            let session = brain.session();
            if authed(brain, &req, port) {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    dashboard_html(&session).as_bytes(),
                    &[
                        ("Content-Security-Policy", DASHBOARD_CSP.into()),
                        ("Cache-Control", "no-store".into()),
                    ],
                );
            } else {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    login_html(&session).as_bytes(),
                    &[
                        ("Content-Security-Policy", DASHBOARD_CSP.into()),
                        ("Cache-Control", "no-store".into()),
                    ],
                );
            }
        }
        ("GET", "/plan") => {
            let session = brain.session();
            if authed(brain, &req, port) {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    plan_html(&session).as_bytes(),
                    &[
                        ("Content-Security-Policy", DASHBOARD_CSP.into()),
                        ("Cache-Control", "no-store".into()),
                    ],
                );
            } else {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    login_html(&session).as_bytes(),
                    &[
                        ("Content-Security-Policy", DASHBOARD_CSP.into()),
                        ("Cache-Control", "no-store".into()),
                    ],
                );
            }
        }
        ("POST", "/auth") => {
            let token = serde_json::from_slice::<Value>(&req.body)
                .ok()
                .and_then(|v| {
                    v.get("token")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_default();
            if brain.token_ok(&token) {
                respond_json_with_cookie(&mut stream, port, &token);
            } else {
                respond_json(
                    &mut stream,
                    "401 Unauthorized",
                    &json!({"error": "web: bad token; open/copy the link from the TUI menu"}),
                );
            }
        }
        ("GET", "/api/snapshot") => {
            if !authed(brain, &req, port) {
                respond_json(
                    &mut stream,
                    "401 Unauthorized",
                    &json!({"error": "web: token required; open/copy the link from the TUI menu"}),
                );
                return;
            }
            respond_json(&mut stream, "200 OK", &brain.snapshot_value());
        }
        ("POST", "/api/action") => {
            if !authed(brain, &req, port) {
                respond_json(
                    &mut stream,
                    "401 Unauthorized",
                    &json!({"error": "web: token required"}),
                );
                return;
            }
            let body: Value =
                serde_json::from_slice(&req.body).unwrap_or(Value::Null);
            let actor = format!("web:{}", brain.session());
            let result = match body.get("action").and_then(Value::as_str) {
                Some("focus") => match body.get("pane").and_then(Value::as_str) {
                    Some(pane) => brain.request_focus(pane, &actor),
                    None => Err("focus: pane required".into()),
                },
                Some("ack") => match body.get("pane").and_then(Value::as_str) {
                    Some(pane) => brain.ack_pane(pane, &actor),
                    None => Err("ack: pane required".into()),
                },
                Some("card") => {
                    match (
                        body.get("card").and_then(Value::as_str),
                        body.get("kind").and_then(Value::as_str),
                    ) {
                        (Some(card), Some(kind)) => brain.click_card_action(
                            card,
                            kind,
                            body.get("option").and_then(Value::as_str),
                            &actor,
                        ),
                        _ => Err("card action: card + kind required".into()),
                    }
                }
                Some(other) => Err(format!(
                    "web: action {other} not declared here (focus/ack or a card action)"
                )),
                None => Err("web: action required".into()),
            };
            match result {
                Ok(value) => respond_json(&mut stream, "200 OK", &value),
                Err(e) => respond_json(
                    &mut stream,
                    "400 Bad Request",
                    &json!({"error": e}),
                ),
            }
        }
        ("POST", "/api/space-config") => {
            if !authed(brain, &req, port) {
                respond_json(
                    &mut stream,
                    "401 Unauthorized",
                    &json!({"error": "web: token required"}),
                );
                return;
            }
            let body: Value =
                serde_json::from_slice(&req.body).unwrap_or(Value::Null);
            let result = match (
                body.get("space").and_then(Value::as_str),
                body.get("key").and_then(Value::as_str),
            ) {
                (Some(space), Some(key)) => {
                    let value = body.get("value").filter(|v| !v.is_null());
                    brain.space_config_write(space, key, value)
                }
                _ => Err(
                    "space config: space + key required (value null = Reset)"
                        .into(),
                ),
            };
            match result {
                Ok(value) => respond_json(&mut stream, "200 OK", &value),
                Err(e) => respond_json(
                    &mut stream,
                    "400 Bad Request",
                    &json!({"error": e}),
                ),
            }
        }
        ("GET", "/agent.js") => {
            if !authed(brain, &req, port) {
                respond_json(&mut stream, "401 Unauthorized",
                    &json!({"error": "web: token required"}));
                return;
            }
            respond(
                &mut stream,
                "200 OK",
                "text/javascript; charset=utf-8",
                agent_widget_js().as_bytes(),
                &[("Cache-Control", "no-store".into())],
            );
        }
        ("GET", path)
            if path.starts_with("/api/space/")
                && path.ends_with("/thread") =>
        {
            if !authed(brain, &req, port) {
                respond_json(&mut stream, "401 Unauthorized",
                    &json!({"error": "web: token required"}));
                return;
            }
            let slug = percent_decode(
                path.trim_start_matches("/api/space/")
                    .trim_end_matches("/thread")
                    .trim_matches('/'),
            );
            match brain.space_thread(&slug) {
                Ok(value) => respond_json(&mut stream, "200 OK", &value),
                Err(e) => respond_json(
                    &mut stream,
                    "404 Not Found",
                    &json!({"error": e}),
                ),
            }
        }
        ("POST", path)
            if path.starts_with("/api/space/")
                && path.ends_with("/ask") =>
        {
            if !authed(brain, &req, port) {
                respond_json(&mut stream, "401 Unauthorized",
                    &json!({"error": "web: token required"}));
                return;
            }
            let slug = percent_decode(
                path.trim_start_matches("/api/space/")
                    .trim_end_matches("/ask")
                    .trim_matches('/'),
            );
            let body: Value =
                serde_json::from_slice(&req.body).unwrap_or(Value::Null);
            let actor = format!("web:{}", brain.session());
            match body.get("text").and_then(Value::as_str) {
                Some(text) => match brain.ask_space(&slug, text, &actor) {
                    Ok(value) => {
                        respond_json(&mut stream, "200 OK", &value)
                    }
                    Err(e) => respond_json(
                        &mut stream,
                        "400 Bad Request",
                        &json!({"error": e}),
                    ),
                },
                None => respond_json(
                    &mut stream,
                    "400 Bad Request",
                    &json!({"error": "ask: text required"}),
                ),
            }
        }
        ("GET", "/ws") => {
            if !authed(brain, &req, port) {
                respond_json(
                    &mut stream,
                    "401 Unauthorized",
                    &json!({"error": "web: token required"}),
                );
                return;
            }
            serve_websocket(brain, &req, stream);
        }
        ("GET", path) if path.starts_with("/report/") => {
            if !authed(brain, &req, port) {
                respond_json(&mut stream, "401 Unauthorized",
                    &json!({"error": "web: token required"}));
                return;
            }
            let id = percent_decode(path.trim_start_matches("/report/"));
            match brain.report_html(&id) {
                Some((title, source, markdown)) => respond(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    markdown_html(&title, &source, &markdown).as_bytes(),
                    &[
                        ("Content-Security-Policy",
                         "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:".into()),
                        ("Cache-Control", "no-store".into()),
                    ],
                ),
                None => respond_json(&mut stream, "404 Not Found",
                    &json!({"error": "web: no such report"})),
            }
        }
        ("GET", path) if path.starts_with("/html/") => {
            if !authed(brain, &req, port) {
                respond_json(&mut stream, "401 Unauthorized",
                    &json!({"error": "web: token required"}));
                return;
            }
            let id = percent_decode(path.trim_start_matches("/html/"));
            match brain.page_html(&id) {
                // Sandboxed opaque origin: scripts may run
                // in the page, but no token/cookie access,
                // no external fetch in v1.
                Some(html) => respond(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    html.as_bytes(),
                    &[
                        ("Content-Security-Policy",
                         "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline' data: blob:; style-src 'unsafe-inline' data:; img-src data: blob:; font-src data:; connect-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'".into()),
                        ("Cache-Control", "no-store".into()),
                    ],
                ),
                None => respond_json(&mut stream, "404 Not Found",
                    &json!({"error": "web: no such html page"})),
            }
        }
        ("GET", path) if path == "/static" || path.starts_with("/static/") => {
            if !authed(brain, &req, port) {
                respond_json(&mut stream, "401 Unauthorized",
                    &json!({"error": "web: token required"}));
                return;
            }
            serve_static(brain, &mut stream, path);
        }
        ("GET", path)
            if path == "/localhost/agent"
                || path.starts_with("/localhost/agent/") =>
        {
            if !authed(brain, &req, port) {
                // Token-fragment link may land directly
                // here: login page swaps it for the
                // cookie and reloads this same path.
                respond_login(brain, &mut stream);
                return;
            }
            serve_agent_detail(brain, &mut stream, path);
        }
        ("GET", path)
            if path == "/localhost" || path.starts_with("/localhost/") =>
        {
            if !authed(brain, &req, port) {
                respond_login(brain, &mut stream);
                return;
            }
            serve_space_pages(brain, &mut stream, path);
        }
        _ => {
            respond_json(
                &mut stream,
                "404 Not Found",
                &json!({"error": "web: no such route"}),
            );
        }
    }
}

fn respond_login(brain: &Brain, stream: &mut TcpStream) {
    respond(
        stream,
        "200 OK",
        "text/html; charset=utf-8",
        login_html(&brain.session()).as_bytes(),
        &[
            ("Content-Security-Policy", DASHBOARD_CSP.into()),
            ("Cache-Control", "no-store".into()),
        ],
    );
}

fn respond_json_with_cookie(stream: &mut TcpStream, port: u16, token: &str) {
    let body = json!({"ok": true}).to_string();
    respond(
        stream,
        "200 OK",
        "application/json",
        body.as_bytes(),
        &[
            ("Cache-Control", "no-store".into()),
            (
                "Set-Cookie",
                format!(
                    "rtui_web_{port}={token}; HttpOnly; SameSite=Strict; Path=/"
                ),
            ),
        ],
    );
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && (bytes[i + 1] as char).is_ascii_hexdigit()
            && (bytes[i + 2] as char).is_ascii_hexdigit()
        {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap();
            out.push(u8::from_str_radix(hex, 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Serve a file jailed under a canonical root (refs
/// #782 static_dir, #784 space pages): token required
/// by caller, `..`/backslash refused, symlink escape
/// refused by canonical check, index.html for
/// directories, no directory listing ever, 16MiB cap.
/// `what` names the surface in errors ("static"/"page").
fn serve_jailed(
    stream: &mut TcpStream,
    root: &Path,
    raw_rel: &str,
    what: &str,
    inject_agent: bool,
) {
    let rel = percent_decode(raw_rel);
    let mut target = root.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains('\\') {
            respond_json(
                stream,
                "403 Forbidden",
                &json!({"error": format!("web: {what} path escape refused")}),
            );
            return;
        }
        target.push(part);
    }
    let Ok(root_canon) = root.canonicalize() else {
        respond_json(
            stream,
            "404 Not Found",
            &json!({"error": format!("web: {what} root does not exist")}),
        );
        return;
    };
    if target.is_dir() {
        target = target.join("index.html");
    }
    let Ok(canon) = target.canonicalize() else {
        respond_json(
            stream,
            "404 Not Found",
            &json!({"error": format!("web: no such {what} file (no directory listing)")}),
        );
        return;
    };
    if !canon.starts_with(&root_canon) || !canon.is_file() {
        respond_json(
            stream,
            "403 Forbidden",
            &json!({"error": format!("web: {what} path escape refused")}),
        );
        return;
    }
    match std::fs::read(&canon) {
        Ok(bytes) if bytes.len() <= 16 * 1024 * 1024 => {
            let content_type = match canon
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "html" | "htm" => "text/html; charset=utf-8",
                "css" => "text/css",
                "js" => "text/javascript",
                "json" => "application/json",
                "md" | "txt" => "text/plain; charset=utf-8",
                "svg" => "image/svg+xml",
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "gif" => "image/gif",
                "webp" => "image/webp",
                "wasm" => "application/wasm",
                _ => "application/octet-stream",
            };
            // Space pages get the agent widget injected
            // (refs #789 front door); static_dir and
            // sandboxed published HTML never do.
            let injected;
            let body: &[u8] = if inject_agent
                && content_type.starts_with("text/html")
            {
                match inject_agent_script(&bytes) {
                    Some(html) => {
                        injected = html.into_bytes();
                        &injected
                    }
                    None => &bytes,
                }
            } else {
                &bytes
            };
            respond(
                stream,
                "200 OK",
                content_type,
                body,
                &[("Cache-Control", "no-store".into())],
            );
        }
        Ok(_) => respond_json(
            stream,
            "413 Payload Too Large",
            &json!({"error": format!("web: {what} file over 16MiB cap")}),
        ),
        Err(e) => respond_json(
            stream,
            "404 Not Found",
            &json!({"error": format!("web: {what} read failed: {e}")}),
        ),
    }
}

/// Inject the space-agent widget script into a space
/// page (refs #789), unless the page already loads
/// it. Non-UTF8 pages serve untouched.
fn inject_agent_script(bytes: &[u8]) -> Option<String> {
    let html = std::str::from_utf8(bytes).ok()?;
    if html.contains("/agent.js") {
        return None;
    }
    let script = "<script src=\"/agent.js\" defer></script>";
    let lower = html.to_ascii_lowercase();
    if let Some(pos) = lower.rfind("</body>") {
        Some(format!("{}{script}{}", &html[..pos], &html[pos..]))
    } else {
        Some(format!("{html}{script}"))
    }
}

/// Generated front door for a local space with no
/// `pages/index.html` (refs #789): the user still
/// lands on the space agent, never a bare 404.
fn space_front_door_html(session: &str, label: &str, slug: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{label} · {session}</title>
<style>
body{{font-family:ui-monospace,SFMono-Regular,monospace;background:#101216;color:#d8dee9;margin:0;padding:1rem}}
h1{{font-size:1rem}} a{{color:#7aa2f7}} .dim{{color:#8fa3bf}}
</style></head><body>
<p><a href="/">&larr; dashboard</a></p>
<h1>{label}</h1>
<p class="dim">space agent front door · /localhost/{slug}/ — ask below;
add a <code>pages/index.html</code> in the working dir to replace
this page (the agent widget is injected there too).</p>
<script src="/agent.js" defer></script>
</body></html>"#,
        label = escape_html(label),
        session = escape_html(session),
        slug = escape_html(slug),
    )
}

/// Serve a configured static_dir under /static/ (refs
/// #782), unchanged by space pages (#784).
fn serve_static(brain: &Brain, stream: &mut TcpStream, raw_path: &str) {
    let Some(root) = brain.static_dir() else {
        respond_json(
            stream,
            "404 Not Found",
            &json!({"error": "web: no static_dir configured"}),
        );
        return;
    };
    if !root.exists() {
        respond_json(
            stream,
            "404 Not Found",
            &json!({"error": "web: static_dir does not exist"}),
        );
        return;
    }
    let rel = raw_path
        .strip_prefix("/static")
        .unwrap_or("")
        .trim_start_matches('/');
    serve_jailed(stream, &root, rel, "static", false);
}

/// Serve a local space at `/localhost/<slug>/...`
/// (refs #784 pages, #789 agent front door): machine
/// segment first (other machines later), slug is not
/// a path, unknown slug is a named 404, bare slug
/// redirects to the trailing-slash form so relative
/// links resolve. A space with `pages/` serves it
/// jailed with the agent widget injected into HTML;
/// a space without one (or without index.html) gets
/// the generated agent front door at the root only.
/// Fresh lookup per request (no cache).
fn serve_space_pages(brain: &Brain, stream: &mut TcpStream, raw_path: &str) {
    let rest = raw_path
        .strip_prefix("/localhost")
        .unwrap_or("")
        .trim_start_matches('/');
    let (slug_raw, rel) = match rest.split_once('/') {
        Some((slug, rel)) => (slug, Some(rel)),
        None => (rest, None),
    };
    let slug = percent_decode(slug_raw);
    let snapshot = brain.base_snapshot();
    // Per-space config at request time (refs #787):
    // web.pages off / pages_dir rename apply live, no
    // cache between the file and the serve decision.
    let installed = brain
        .inner
        .lock()
        .unwrap()
        .space_defaults
        .installed_mods
        .clone();
    let mut configs: HashMap<String, crate::space_config::SpaceConfig> =
        HashMap::new();
    if let Some(spaces) = snapshot.get("spaces").and_then(Value::as_array) {
        for space in spaces {
            if space.get("machine").and_then(Value::as_str) == Some("local")
            {
                if let Some(dir) = space
                    .get("dir")
                    .and_then(Value::as_str)
                    .filter(|d| !d.is_empty())
                {
                    configs.insert(
                        dir.to_string(),
                        crate::space_config::discover(
                            Path::new(dir),
                            &installed,
                        ),
                    );
                }
            }
        }
    }
    let Some(space) = space_entries(&snapshot, &configs)
        .into_iter()
        .find(|e| e.slug == slug)
    else {
        respond_json(
            stream,
            "404 Not Found",
            &json!({"error": format!(
                "web: no such space {slug:?} (local spaces only; open from the dashboard)"
            )}),
        );
        return;
    };
    match rel {
        None => respond(
            stream,
            "301 Moved Permanently",
            "text/plain; charset=utf-8",
            b"",
            &[("Location", format!("/localhost/{}/", space.slug))],
        ),
        Some(rel) => {
            let at_root = rel.is_empty() || rel == "index.html";
            match &space.root {
                Some(root) => {
                    if at_root && !root.join("index.html").is_file() {
                        respond_front_door(brain, stream, &space);
                    } else {
                        serve_jailed(stream, root, rel, "page", true);
                    }
                }
                None => {
                    if at_root {
                        respond_front_door(brain, stream, &space);
                    } else {
                        respond_json(
                            stream,
                            "404 Not Found",
                            &json!({"error": format!(
                                "web: space {slug:?} has no pages/ folder (agent front door at /localhost/{slug}/ only)"
                            )}),
                        );
                    }
                }
            }
        }
    }
}

fn respond_front_door(brain: &Brain, stream: &mut TcpStream, space: &SpaceEntry) {
    respond(
        stream,
        "200 OK",
        "text/html; charset=utf-8",
        space_front_door_html(&brain.session(), &space.label, &space.slug)
            .as_bytes(),
        &[
            ("Content-Security-Policy", DASHBOARD_CSP.into()),
            ("Cache-Control", "no-store".into()),
        ],
    );
}


/// Serve the agent detail page (refs #786) at
/// `/localhost/agent/<slug>/`: token required by
/// caller, unknown slug is a named 404, bare slug
/// redirects to the trailing-slash form. The page is
/// a live face over the same snapshot/WebSocket —
/// no second brain, no send/terminal/exec.
fn serve_agent_detail(brain: &Brain, stream: &mut TcpStream, raw_path: &str) {
    let rest = raw_path
        .strip_prefix("/localhost/agent")
        .unwrap_or("")
        .trim_start_matches('/');
    let (slug_raw, trailing) = match rest.split_once('/') {
        Some((slug, _)) => (slug, true),
        None => (rest, false),
    };
    let slug = percent_decode(slug_raw);
    let snapshot = brain.snapshot_value();
    let known = snapshot
        .get("agents")
        .and_then(Value::as_array)
        .is_some_and(|agents| {
            agents.iter().any(|a| {
                a.get("slug").and_then(Value::as_str) == Some(slug.as_str())
            })
        });
    if !known {
        respond_json(
            stream,
            "404 Not Found",
            &json!({"error": format!(
                "web: no such agent {slug:?} (open from dashboard Needs you / Now; the pane may have closed)"
            )}),
        );
        return;
    }
    if !trailing {
        respond(
            stream,
            "301 Moved Permanently",
            "text/plain; charset=utf-8",
            b"",
            &[("Location", format!("/localhost/agent/{slug}/"))],
        );
        return;
    }
    respond(
        stream,
        "200 OK",
        "text/html; charset=utf-8",
        agent_detail_html(&brain.session(), &slug).as_bytes(),
        &[
            ("Content-Security-Policy", DASHBOARD_CSP.into()),
            ("Cache-Control", "no-store".into()),
        ],
    );
}

/// Minimal safe markdown -> HTML for reports: everything
/// escaped first, then headings/lists/code/paragraphs.
/// No scripts, no external fetch (CSP also enforces).
fn markdown_html(title: &str, source: &str, markdown: &str) -> String {
    let mut body = String::new();
    let mut in_code = false;
    let mut in_list = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            if in_list {
                body.push_str("</ul>");
                in_list = false;
            }
            body.push_str(if in_code { "</code></pre>" } else { "<pre><code>" });
            in_code = !in_code;
            continue;
        }
        if in_code {
            body.push_str(&escape_html(line));
            body.push('\n');
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if in_list {
                body.push_str("</ul>");
                in_list = false;
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            if !in_list {
                body.push_str("<ul>");
                in_list = true;
            }
            body.push_str(&format!("<li>{}</li>", escape_html(rest)));
            continue;
        }
        if in_list {
            body.push_str("</ul>");
            in_list = false;
        }
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes)
            && trimmed[hashes..].starts_with(' ')
        {
            body.push_str(&format!(
                "<h{hashes}>{}</h{hashes}>",
                escape_html(trimmed[hashes..].trim())
            ));
        } else {
            body.push_str(&format!("<p>{}</p>", escape_html(trimmed)));
        }
    }
    if in_code {
        body.push_str("</code></pre>");
    }
    if in_list {
        body.push_str("</ul>");
    }
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{}</title><style>body{{font-family:ui-monospace,monospace;\
         background:#101216;color:#d8dee9;margin:2rem;line-height:1.5}}\
         pre{{background:#161a21;padding:1rem;overflow:auto;border-radius:.4rem}}\
         .dim{{color:#8fa3bf}}</style></head><body>\
         <p class=\"dim\">report · {} · sandboxed, no scripts</p>{}</body></html>",
        escape_html(title),
        escape_html(source),
        body
    )
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn login_html(session: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>herdr-rtui · {session}</title>
<style>body{{font-family:ui-monospace,monospace;background:#111;color:#ddd;margin:2rem}}a{{color:#8cf}}</style>
</head><body><h1>herdr-rtui dashboard · {session}</h1>
<p id="msg">This dashboard needs its token link. Open or copy the link
from the TUI menu (&#8801; menu &rarr; web dashboard), then open it here.</p>
<script>
const m = location.hash.match(/#t=([A-Za-z0-9_-]+)/);
if (m) {{
  fetch('/auth', {{method:'POST', headers:{{'Content-Type':'application/json'}},
    body: JSON.stringify({{token: m[1]}})}})
  .then(r => {{ if (r.ok) {{ history.replaceState(null,'',location.pathname);
      location.reload(); }}
    else document.getElementById('msg').textContent =
      'That link is no longer valid (rotated?). Copy a fresh link from the TUI menu.'; }})
  .catch(() => {{}});
}}
</script></body></html>"#,
        session = escape_html(session)
    )
}

/// Agent detail page (refs #786): one agent, live over
/// the same snapshot/WebSocket. Declared actions only
/// (focus/ack + card approve/decline/choose); unknown
/// fields are labelled unknown, never guessed. No
/// send-text, no terminal, no exec.
fn agent_detail_html(session: &str, slug: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>agent · {slug} · {session}</title>
<style>
body{{font-family:ui-monospace,SFMono-Regular,monospace;background:#101216;color:#d8dee9;margin:0;padding:1rem}}
h1{{font-size:1rem;margin:0 0 .25rem}} h2{{font-size:.85rem;text-transform:uppercase;letter-spacing:.08em;color:#8fa3bf;margin:1.2rem 0 .4rem}}
.row{{display:flex;gap:.6rem;align-items:baseline;padding:.35rem .5rem;border:1px solid #262b36;border-radius:.4rem;margin:.25rem 0;background:#161a21;flex-wrap:wrap}}
.dot{{width:.6rem;height:.6rem;border-radius:50%;background:#5b6577;flex:none;align-self:center}}
.blocked .dot,.needs-you .dot{{background:#e8b13c}} .working .dot{{background:#57c785}}
.error .dot{{background:#e05d5d}} .done .dot{{background:#4c8dff}}
.dim{{color:#8fa3bf}} .grow{{flex:1}} a{{color:#7aa2f7}} a:focus-visible,button:focus-visible{{outline:2px solid #7aa2f7;outline-offset:1px}}
button{{background:#232936;color:#d8dee9;border:1px solid #39415a;border-radius:.35rem;padding:.2rem .6rem;cursor:pointer;font:inherit}}
button:disabled{{opacity:.45;cursor:default}} .body{{white-space:pre-wrap;flex-basis:100%}}
#stale{{color:#e8b13c}}
</style></head><body>
<p><a href="/">&larr; dashboard</a></p>
<h1 id="title">agent · {slug}</h1>
<div class="dim" id="meta">connecting…</div><div id="stale"></div>
<main id="app"></main>
<script>
"use strict";
const slug = decodeURIComponent(location.pathname.split('/')[3] || '');
function el(tag, cls, text) {{ const e = document.createElement(tag);
  if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }}
function row(cls) {{ const r = el('div', 'row ' + cls);
  r.appendChild(el('span','dot')); return r; }}
function ageSecs(s) {{ if (s == null) return 'unknown';
  return s < 60 ? s + 's' : s < 3600 ? Math.floor(s/60) + 'm' : Math.floor(s/3600) + 'h'; }}
function age(ts) {{ if (!ts) return '';
  return ageSecs(Math.max(0, Math.floor(Date.now()/1000) - ts)); }}
let snap = null;
async function postAction(body, btn) {{
  if (btn) btn.disabled = true;
  try {{
    const r = await fetch('/api/action', {{method:'POST',
      headers:{{'Content-Type':'application/json'}}, body: JSON.stringify(body)}});
    const v = await r.json().catch(() => ({{}}));
    if (!r.ok) alert(v.error || ('action failed: ' + r.status));
    else if (v.note) document.getElementById('stale').textContent = v.note;
  }} catch (e) {{ alert('action failed: ' + e); }}
  if (btn) btn.disabled = false;
}}
function actionButton(label, body) {{
  const b = el('button', null, label);
  b.onclick = () => postAction(body, b);
  return b;
}}
function cardRow(c) {{
  const r = row(c.status);
  r.appendChild(el('span','grow', c.title));
  r.appendChild(el('span','dim', c.source + ' · ' + age(c.updated_at) +
    (c.stale ? ' · stale' : '') +
    (c.action_state && c.action_state !== 'none' ? ' · ' + c.action_state : '')));
  if (c.body) r.appendChild(el('div','body', c.body));
  const answered = !!c.action;
  for (const a of c.actions || []) {{
    if (a.kind === 'choose') {{
      for (const opt of a.options || []) {{
        const b = actionButton(opt, {{action:'card', card:c.id, kind:'choose', option:opt}});
        b.disabled = c.stale || answered;
        r.appendChild(b);
      }}
    }} else {{
      const b = actionButton(a.label || a.kind,
        {{action:'card', card:c.id, kind:a.kind}});
      b.disabled = c.stale ||
        (answered && ['approve','decline'].includes(a.kind));
      r.appendChild(b);
    }}
  }}
  if (c.action) r.appendChild(el('span','dim',
    'answered: ' + c.action.action +
    (c.action.option ? ' ' + c.action.option : '') +
    ' by ' + c.action.actor));
  if (c.acked_by) r.appendChild(el('span','dim','acked by ' + c.acked_by));
  return r;
}}
function render() {{
  if (!snap) return;
  const app = document.getElementById('app'); app.textContent = '';
  const a = (snap.agents || []).find(x => x.slug === slug);
  document.getElementById('meta').textContent =
    (snap.live ? 'live' : 'hc not connected') + ' · ' + (snap.source || '');
  if (!a) {{
    app.appendChild(el('div','dim',
      'agent unknown — pane closed or hc disconnected; nothing guessed'));
    return;
  }}
  const registered = a.kind === 'registered';
  document.getElementById('title').textContent = registered
    ? a.label + (a.topic ? ' · ' + a.topic : '')
    : (a.agent_kind || a.label) + ' · ' + a.address;
  const section = (title) => {{ const h = el('h2', null, title);
    app.appendChild(h); const box = el('div'); app.appendChild(box); return box; }};
  let box = section('Agent');
  const r = row(a.status === 'blocked' || a.status === 'needs-you'
    ? 'blocked' : a.status === 'working' ? 'working' :
    a.status === 'done' ? 'done' : '');
  if (registered) {{
    r.appendChild(el('span','grow',
      a.label + (a.topic ? ' · ' + a.topic : '')));
    r.appendChild(el('span','dim',
      a.status + ' · sidechat, no pane · last seen ' +
      ageSecs(a.age_secs) + ' ago' +
      (a.stale ? ' · stale (heartbeat TTL passed)' : '') +
      (a.source ? ' · ' + a.source : '')));
  }} else {{
    r.appendChild(el('span','grow', a.label + ' · ' + a.address));
    r.appendChild(el('span','dim',
      (a.agent_kind || 'agent kind unknown') + ' · ' + a.status +
      ' for ' + ageSecs(a.age_secs) +
      (a.reach ? ' · ' + a.reach : '')));
    r.appendChild(actionButton('focus', {{action:'focus', pane:a.address}}));
  }}
  if (!registered && a.status === 'blocked') {{
    const acked = snap.core_acks && snap.core_acks[a.address];
    if (acked) r.appendChild(el('span','dim','acked by ' + acked.by));
    else r.appendChild(actionButton('ack', {{action:'ack', pane:a.address}}));
  }}
  box.appendChild(r);
  const where = row('');
  where.appendChild(el('span','grow',
    a.space_label + ' · ' + a.machine));
  where.appendChild(el('span','dim', 'space · machine'));
  if (a.pages_href) {{
    const link = el('a', null, 'pages'); link.href = a.pages_href;
    where.appendChild(link);
  }}
  box.appendChild(where);
  if (a.status === 'blocked') {{
    const why = row('blocked');
    why.appendChild(el('span','grow',
      a.blocked_reason || 'blocked reason unknown — focus/ack only, no guessed keys'));
    box.appendChild(why);
  }}
  if (a.handover) {{
    const h = row('working');
    h.appendChild(el('span','grow', 'handover held by ' + a.handover.owner +
      (a.handover.since ? ' · ' + age(a.handover.since) : '')));
    box.appendChild(h);
  }}
  box = section('Cards');
  const cards = (snap.cards || []).filter(c => (a.cards || []).includes(c.id));
  if (!cards.length) box.appendChild(el('div','dim',
    registered ? 'no cards declared for this agent'
               : 'no cards declared for this pane'));
  for (const c of cards) box.appendChild(cardRow(c));
  box = section('Reports');
  let any = false;
  for (const rep of (snap.reports || []).filter(x => (a.reports || []).includes(x.id))) {{
    any = true; const rr = row('done');
    const link = el('a','grow', rep.title);
    link.href = '/report/' + encodeURIComponent(rep.id);
    rr.appendChild(link);
    rr.appendChild(el('span','dim', rep.source + ' · ' + age(rep.published_at) +
      (rep.stale ? ' · stale' : '')));
    box.appendChild(rr);
  }}
  for (const page of (snap.html_pages || []).filter(x => (a.html_pages || []).includes(x.id))) {{
    any = true; const rr = row('done');
    const link = el('a','grow', page.title);
    link.href = '/html/' + encodeURIComponent(page.id);
    rr.appendChild(link);
    rr.appendChild(el('span','dim', page.source + ' · ' + age(page.published_at) +
      (page.stale ? ' · stale' : '')));
    box.appendChild(rr);
  }}
  if (!any) box.appendChild(el('div','dim',
    registered ? 'no reports declared for this agent'
               : 'no reports declared for this pane'));
}}
function applySnapshot(next) {{ snap = next; render(); }}
fetch('/api/snapshot').then(r => r.json()).then(applySnapshot).catch(() => {{}});
let ws = null, retryMs = 500;
function connect() {{
  ws = new WebSocket('ws://' + location.host + '/ws');
  ws.onmessage = (ev) => {{ try {{ applySnapshot(JSON.parse(ev.data));
    document.getElementById('stale').textContent = ''; }} catch (e) {{}} }};
  ws.onopen = () => {{ retryMs = 500; }};
  ws.onclose = () => {{ document.getElementById('stale').textContent =
      'live updates disconnected — retrying (data may be stale)';
    setTimeout(connect, retryMs); retryMs = Math.min(retryMs * 2, 10000); }};
}}
connect();
setInterval(render, 30000);
</script></body></html>"#,
        session = escape_html(session),
        slug = escape_html(slug)
    )
}

/// Drop-in space-agent widget (refs #789), served
/// token-required at `/agent.js` and injected into
/// space pages. Custom pages: add the script tag (or
/// `data-space="<slug>"`) or call the thread/ask API
/// directly. Text-only rendering, declared card
/// actions only.
fn agent_widget_js() -> &'static str {
    r##""use strict";
/* herdr-rtui space agent widget (refs #789).
   Drop-in: <script src="/agent.js" defer></script>
   on a space page (/localhost/<space>/), or set
   data-space="<slug>" on the script tag for a custom
   page. Same-origin + token cookie only; declared
   card actions only, no generic exec/send. */
(function () {
  if (window.__rtuiAgentWidget) return;
  window.__rtuiAgentWidget = true;
  var script = document.currentScript;
  var slug = (script && script.dataset && script.dataset.space) || "";
  if (!slug) {
    var m = location.pathname.match(/^\/localhost\/([^\/]+)\//);
    if (m) slug = decodeURIComponent(m[1]);
  }
  if (!slug) return;
  function el(tag, text) {
    var e = document.createElement(tag);
    if (text != null) e.textContent = text;
    return e;
  }
  var box = el("section");
  box.setAttribute("aria-label", "space agent");
  box.style.cssText = "position:fixed;right:1rem;bottom:1rem;z-index:9999;" +
    "width:min(24rem,calc(100vw - 2rem));max-height:70vh;overflow:auto;" +
    "background:#101216;color:#d8dee9;border:1px solid #39415a;" +
    "border-radius:.5rem;padding:.7rem;font:13px ui-monospace,monospace;" +
    "box-shadow:0 4px 24px rgba(0,0,0,.45)";
  var head = el("div", "● space agent · connecting…");
  head.style.cssText = "font-weight:700;margin-bottom:.4rem";
  var thread = el("div");
  var err = el("div");
  err.style.cssText = "color:#e8b13c;white-space:pre-wrap";
  var input = el("textarea");
  input.placeholder = "ask a question…";
  input.rows = 2;
  input.style.cssText = "width:100%;box-sizing:border-box;background:#161a21;" +
    "color:#d8dee9;border:1px solid #39415a;border-radius:.35rem;padding:.4rem";
  var ask = el("button", "Ask");
  ask.style.cssText = "margin-top:.4rem;background:#232936;color:#d8dee9;" +
    "border:1px solid #39415a;border-radius:.35rem;padding:.25rem .8rem;cursor:pointer";
  box.appendChild(head); box.appendChild(thread); box.appendChild(err);
  box.appendChild(input); box.appendChild(ask);
  document.body.appendChild(box);
  function age(ts) {
    var s = Math.max(0, Math.floor(Date.now() / 1000) - ts);
    return s < 60 ? s + "s" : s < 3600 ? Math.floor(s / 60) + "m" :
      Math.floor(s / 3600) + "h";
  }
  function render(data) {
    var a = data.agent || {};
    head.textContent = "● " + (data.space.label || slug) + " agent · " +
      (a.available ? "available" : (a.reason || "not available"));
    var reg = (a.registered || []).map(function (r) {
      return r.name + " (" + r.status +
        (r.stale ? ", stale, last seen " + age(r.last_seen) + " ago" : "") + ")";
    });
    if (reg.length) head.textContent += " · " + reg.join(", ");
    thread.textContent = "";
    (data.questions || []).forEach(function (q) {
      var row = el("div");
      row.style.cssText = "border-top:1px solid #262b36;padding:.35rem 0;" +
        "white-space:pre-wrap";
      row.appendChild(el("div", "Q: " + q.text));
      if (q.state === "answered") {
        row.appendChild(el("div", "A: " + (q.answer || "")));
      } else {
        row.appendChild(el("div", q.state +
          (q.reason ? " · " + q.reason : "") +
          (q.state === "queued" && q.expires_at ?
            " · expires in " + Math.max(0, q.expires_at -
              Math.floor(Date.now() / 1000)) + "s" : "")));
      }
      thread.appendChild(row);
    });
    (data.cards || []).forEach(function (c) {
      var row = el("div");
      row.style.cssText = "border-top:1px solid #262b36;padding:.35rem 0";
      row.appendChild(el("div", c.title));
      if (c.body) row.appendChild(el("div", c.body));
      (c.actions || []).forEach(function (act) {
        var opts = act.kind === "choose" ? (act.options || []) : [null];
        opts.forEach(function (opt) {
          var b = el("button", opt || act.label || act.kind);
          b.style.cssText = ask.style.cssText + ";margin-right:.4rem";
          b.disabled = !!c.stale || !!c.action;
          b.onclick = function () {
            b.disabled = true;
            fetch("/api/action", { method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ action: "card", card: c.id,
                kind: act.kind, option: opt }) })
              .then(function (r) { return r.json().then(function (v) {
                if (!r.ok) err.textContent = v.error || "action failed";
                refresh();
              }); })
              .catch(function (e) { err.textContent = "action failed: " + e; });
          };
          row.appendChild(b);
        });
      });
      if (c.action) row.appendChild(el("div",
        "answered: " + c.action.action + " by " + c.action.actor));
      thread.appendChild(row);
    });
  }
  function refresh() {
    fetch("/api/space/" + encodeURIComponent(slug) + "/thread")
      .then(function (r) { return r.json().then(function (v) {
        if (!r.ok) { err.textContent = v.error || "agent unavailable"; return; }
        err.textContent = ""; render(v);
      }); })
      .catch(function (e) { err.textContent = "agent unavailable: " + e; });
  }
  ask.onclick = function () {
    var text = input.value.trim();
    if (!text) return;
    ask.disabled = true;
    fetch("/api/space/" + encodeURIComponent(slug) + "/ask", {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text: text }) })
      .then(function (r) { return r.json().then(function (v) {
        if (!r.ok) err.textContent = v.error || "ask failed";
        else { input.value = ""; err.textContent = ""; }
        refresh();
      }); })
      .catch(function (e) { err.textContent = "ask failed: " + e; })
      .then(function () { ask.disabled = false; });
  };
  refresh();
  setInterval(function () { if (!document.hidden) refresh(); }, 3000);
})();
"##
}

/// Plan page (refs #794): plan items published by mods,
/// grouped by column in fixed order, filters by space
/// and provider, stable seq order inside a column.
/// Brain renders; mods declare actions only. Stale
/// sources are named with age and a next action.
fn plan_html(session: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>plan · {session}</title>
<style>
body{{font-family:ui-monospace,SFMono-Regular,monospace;background:#101216;color:#d8dee9;margin:0;padding:1rem}}
h1{{font-size:1rem;margin:0 0 .25rem}} h2{{font-size:.85rem;text-transform:uppercase;letter-spacing:.08em;color:#8fa3bf;margin:1.2rem 0 .4rem}}
.row{{display:flex;gap:.6rem;align-items:baseline;padding:.35rem .5rem;border:1px solid #262b36;border-radius:.4rem;margin:.25rem 0;background:#161a21;flex-wrap:wrap}}
.dot{{width:.6rem;height:.6rem;border-radius:50%;background:#5b6577;flex:none;align-self:center}}
.needs-you .dot{{background:#e8b13c}} .working .dot{{background:#57c785}}
.error .dot{{background:#e05d5d}}
.dim{{color:#8fa3bf}} .grow{{flex:1}} a{{color:#7aa2f7}} a:focus-visible,button:focus-visible,select:focus-visible{{outline:2px solid #7aa2f7;outline-offset:1px}}
button,select{{background:#232936;color:#d8dee9;border:1px solid #39415a;border-radius:.35rem;padding:.2rem .6rem;cursor:pointer;font:inherit}}
button:disabled{{opacity:.45;cursor:default}} .body{{white-space:pre-wrap;flex-basis:100%}}
#stale{{color:#e8b13c}} .filters{{display:flex;gap:.6rem;flex-wrap:wrap;margin:.6rem 0}}
</style></head><body>
<p><a href="/">&larr; dashboard</a></p>
<h1>plan · {session}</h1>
<div class="dim" id="meta">connecting…</div><div id="stale"></div>
<div class="filters">
<label>space <select id="f-space"><option value="">all</option></select></label>
<label>provider <select id="f-provider"><option value="">all</option></select></label>
</div>
<main id="app"></main>
<script>
"use strict";
function el(tag, cls, text) {{ const e = document.createElement(tag);
  if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }}
function age(ts) {{ if (!ts) return '';
  const s = Math.max(0, Math.floor(Date.now()/1000) - ts);
  return s < 60 ? s + 's' : s < 3600 ? Math.floor(s/60) + 'm' : Math.floor(s/3600) + 'h'; }}
let snap = null;
async function postAction(body, btn) {{
  if (btn) btn.disabled = true;
  try {{
    const r = await fetch('/api/action', {{method:'POST',
      headers:{{'Content-Type':'application/json'}}, body: JSON.stringify(body)}});
    const v = await r.json().catch(() => ({{}}));
    if (!r.ok) alert(v.error || ('action failed: ' + r.status));
    else if (v.note) document.getElementById('stale').textContent = v.note;
  }} catch (e) {{ alert('action failed: ' + e); }}
  if (btn) btn.disabled = false;
}}
function fillFilter(id, values) {{
  const sel = document.getElementById(id);
  const current = sel.value;
  const want = ['', ...values];
  const have = [...sel.options].map(o => o.value);
  if (JSON.stringify(want) !== JSON.stringify(have)) {{
    sel.textContent = '';
    for (const v of want) {{ const o = el('option', null, v || 'all');
      o.value = v; sel.appendChild(o); }}
    sel.value = want.includes(current) ? current : '';
  }}
}}
function planRow(c) {{
  const r = el('div', 'row ' + (c.column === 'needs-you' ? 'needs-you' :
    c.column === 'doing' ? 'working' : c.column === 'blocked' ? 'error' : ''));
  r.appendChild(el('span','dot'));
  if (c.url) {{ const a = el('a','grow', c.title); a.href = c.url;
    a.target = '_blank'; a.rel = 'noopener noreferrer'; r.appendChild(a); }}
  else r.appendChild(el('span','grow', c.title));
  r.appendChild(el('span','dim',
    [c.provider, c.space, (c.labels || []).join(' ')].filter(Boolean).join(' · ') +
    ' · ' + c.source + ' · ' + age(c.updated_at) +
    (c.stale ? ' · stale — publisher not running? open its mod dock' : '') +
    (c.action_state && c.action_state !== 'none' ? ' · ' + c.action_state : '')));
  if (c.body) r.appendChild(el('div','body', c.body));
  for (const a of c.actions || []) {{
    if (a.kind === 'open') {{ const link = el('a', null, a.label || 'open');
      link.href = a.url; link.target = '_blank'; link.rel = 'noopener noreferrer';
      r.appendChild(link); }}
    else if (a.kind === 'choose') {{
      for (const opt of a.options || []) {{
        const b = el('button', null, opt);
        b.onclick = () => postAction({{action:'card', card:c.id, kind:'choose', option:opt}}, b);
        b.disabled = c.stale || !!c.action; r.appendChild(b);
      }}
    }} else {{
      const b = el('button', null, a.label || a.kind);
      b.onclick = () => postAction({{action:'card', card:c.id, kind:a.kind}}, b);
      b.disabled = c.stale || (!!c.action && ['approve','decline','refresh'].includes(a.kind));
      r.appendChild(b);
    }}
  }}
  if (c.action) r.appendChild(el('span','dim',
    'answered: ' + c.action.action + (c.action.option ? ' ' + c.action.option : '') +
    ' by ' + c.action.actor));
  return r;
}}
function render() {{
  if (!snap) return;
  const items = snap.plan_items || [];
  document.getElementById('meta').textContent =
    (snap.live ? 'live' : 'hc not connected') + ' · ' + items.length + ' plan items';
  fillFilter('f-space', [...new Set(items.map(c => c.space).filter(Boolean))].sort());
  fillFilter('f-provider', [...new Set(items.map(c => c.provider).filter(Boolean))].sort());
  const fSpace = document.getElementById('f-space').value;
  const fProvider = document.getElementById('f-provider').value;
  const app = document.getElementById('app'); app.textContent = '';
  for (const src of snap.plan_sources || []) {{
    const r = el('div', 'row' + (src.stale ? ' error' : ''));
    r.appendChild(el('span','dot'));
    r.appendChild(el('span','grow', src.source + ' · ' + src.count + ' items'));
    r.appendChild(el('span','dim', 'published ' + age(src.published_at) + ' ago' +
      (src.note ? ' · ' + src.note : '') +
      (src.stale ? ' · stale — publisher not running? open its mod dock' : '')));
    app.appendChild(r);
  }}
  const columns = [['needs-you','Needs you'],['doing','Doing'],['next','Next'],
    ['blocked','Blocked'],['unsorted','Unsorted']];
  for (const [column, title] of columns) {{
    const rows = items.filter(c => c.column === column &&
      (!fSpace || c.space === fSpace) && (!fProvider || c.provider === fProvider));
    const h = el('h2', null, title + ' (' + rows.length + ')');
    app.appendChild(h);
    if (!rows.length) app.appendChild(el('div','dim','none'));
    for (const c of rows) app.appendChild(planRow(c));
  }}
  if (!items.length) app.appendChild(el('div','dim',
    'no plan items published yet — open a publishing mod (its dock) or publish-plan from the CLI'));
}}
document.getElementById('f-space').onchange = render;
document.getElementById('f-provider').onchange = render;
function applySnapshot(next) {{ snap = next; render(); }}
fetch('/api/snapshot').then(r => r.json()).then(applySnapshot).catch(() => {{}});
let ws = null, retryMs = 500;
function connect() {{
  ws = new WebSocket('ws://' + location.host + '/ws');
  ws.onmessage = (ev) => {{ try {{ applySnapshot(JSON.parse(ev.data));
    document.getElementById('stale').textContent = ''; }} catch (e) {{}} }};
  ws.onopen = () => {{ retryMs = 500; }};
  ws.onclose = () => {{ document.getElementById('stale').textContent =
      'live updates disconnected — retrying (data may be stale)';
    setTimeout(connect, retryMs); retryMs = Math.min(retryMs * 2, 10000); }};
}}
connect();
setInterval(render, 30000);
</script></body></html>"#,
        session = escape_html(session)
    )
}

fn dashboard_html(session: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>herdr-rtui · {session}</title>
<style>
body{{font-family:ui-monospace,SFMono-Regular,monospace;background:#101216;color:#d8dee9;margin:0;padding:1rem}}
h1{{font-size:1rem;margin:0 0 .25rem}} h2{{font-size:.85rem;text-transform:uppercase;letter-spacing:.08em;color:#8fa3bf;margin:1.2rem 0 .4rem}}
.row{{display:flex;gap:.6rem;align-items:baseline;padding:.35rem .5rem;border:1px solid #262b36;border-radius:.4rem;margin:.25rem 0;background:#161a21;flex-wrap:wrap}}
.dot{{width:.6rem;height:.6rem;border-radius:50%;background:#5b6577;flex:none;align-self:center}}
.blocked .dot,.needs-you .dot{{background:#e8b13c}} .working .dot{{background:#57c785}}
.error .dot{{background:#e05d5d}} .done .dot{{background:#4c8dff}}
.dim{{color:#8fa3bf}} .grow{{flex:1}} a{{color:#7aa2f7}} a.row{{text-decoration:none;color:inherit;cursor:pointer}} a.row:hover{{border-color:#39415a}} a.row:focus-visible{{outline:2px solid #7aa2f7;outline-offset:1px}} a.page-link{{margin-left:1.4rem}} button{{background:#232936;color:#d8dee9;border:1px solid #39415a;border-radius:.35rem;padding:.2rem .6rem;cursor:pointer;font:inherit}}
button:disabled{{opacity:.45;cursor:default}} .body{{white-space:pre-wrap;flex-basis:100%}}
#stale{{color:#e8b13c}} iframe{{width:100%;height:24rem;border:1px solid #262b36;border-radius:.4rem;background:#fff}}
.badge{{color:#8fa3bf;border:1px solid #39415a;border-radius:.6rem;padding:.05rem .45rem;font-size:.75rem}}
input,select{{background:#232936;color:#d8dee9;border:1px solid #39415a;border-radius:.35rem;padding:.2rem .4rem;font:inherit}}
input[type=color]{{padding:0;width:2.2rem;height:1.6rem}} label{{display:inline-flex;gap:.3rem;align-items:center;margin-right:.6rem}}
</style></head><body>
<h1>herdr-rtui · {session} · <a href="/plan">plan</a></h1>
<div class="dim" id="meta">connecting…</div><div id="stale"></div>
<main id="app"></main><section id="config"></section>
<script>
"use strict";
const seenOrder = new Map(); let orderCounter = 0;
function stableSort(rows, key) {{
  for (const r of rows) if (!seenOrder.has(key(r))) seenOrder.set(key(r), orderCounter++);
  return rows.slice().sort((a,b) => seenOrder.get(key(a)) - seenOrder.get(key(b)));
}}
function el(tag, cls, text) {{ const e = document.createElement(tag);
  if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }}
function row(cls) {{ const r = el('div', 'row ' + cls);
  r.appendChild(el('span','dot')); return r; }}
function age(ts) {{ if (!ts) return '';
  const s = Math.max(0, Math.floor(Date.now()/1000) - ts);
  return s < 60 ? s + 's' : s < 3600 ? Math.floor(s/60) + 'm' : Math.floor(s/3600) + 'h'; }}
let snap = null;
async function postAction(body, btn) {{
  if (btn) btn.disabled = true;
  try {{
    const r = await fetch('/api/action', {{method:'POST',
      headers:{{'Content-Type':'application/json'}}, body: JSON.stringify(body)}});
    const v = await r.json().catch(() => ({{}}));
    if (!r.ok) alert(v.error || ('action failed: ' + r.status));
    else if (v.note) document.getElementById('stale').textContent = v.note;
  }} catch (e) {{ alert('action failed: ' + e); }}
  if (btn) btn.disabled = false;
}}
function agentLink(p) {{
  const a = (snap.agents || []).find(x => x.address === p.address);
  if (!a) return el('span','grow', p.label + ' · ' + p.address);
  const link = el('a','grow agent-link', p.label + ' · ' + p.address);
  link.href = a.href;
  return link;
}}
function actionButton(label, body) {{
  const b = el('button', null, label);
  b.onclick = () => postAction(body, b);
  return b;
}}
function registeredRow(a) {{
  const r = row(a.stale ? '' : a.status);
  const link = el('a','grow agent-link',
    a.label + (a.topic ? ' · ' + a.topic : ''));
  link.href = a.href; r.appendChild(link);
  r.appendChild(el('span','dim',
    a.status + ' · sidechat · last seen ' + age(a.last_seen) + ' ago' +
    (a.stale ? ' · stale' : '')));
  return r;
}}
function render() {{
  if (!snap) return;
  const app = document.getElementById('app'); app.textContent = '';
  const web = snap.web || {{}};
  document.getElementById('meta').textContent =
    (snap.live ? 'live' : 'hc not connected') + ' · ' + (snap.source || '') +
    ' · daemon ' + (web.daemon_version || '?') +
    (web.port ? ' · 127.0.0.1:' + web.port : '') +
    (web.error ? ' · ' + web.error : '');
  const panes = snap.panes || [], cards = snap.cards || [];
  const section = (title) => {{ const h = el('h2', null, title);
    app.appendChild(h); const box = el('div'); app.appendChild(box); return box; }};
  const empty = (box, text) => box.appendChild(el('div','dim',text));
  // Needs-you
  let box = section('Needs you'); let any = false;
  for (const p of stableSort(panes.filter(p => p.status === 'blocked'), p => 'pane:' + p.address)) {{
    any = true; const r = row('blocked');
    r.appendChild(agentLink(p));
    r.appendChild(el('span','dim', (p.agent && p.agent.kind) || 'blocked'));
    r.appendChild(actionButton('focus', {{action:'focus', pane:p.address}}));
    const acked = snap.core_acks && snap.core_acks[p.address];
    if (acked) r.appendChild(el('span','dim','acked by ' + acked.by));
    else r.appendChild(actionButton('ack', {{action:'ack', pane:p.address}}));
    box.appendChild(r);
  }}
  for (const c of cards.filter(c => c.status === 'needs-you' && c.kind !== 'plan-item')) {{
    any = true; box.appendChild(cardRow(c));
  }}
  for (const a of (snap.agents || []).filter(a =>
      a.kind === 'registered' && a.status === 'needs-you' && !a.stale)) {{
    any = true; box.appendChild(registeredRow(a));
  }}
  for (const c of (snap.plan_items || []).filter(c => c.column === 'needs-you')) {{
    any = true; box.appendChild(planRow(c));
  }}
  if (!any) empty(box, 'nothing needs you');
  // Now
  box = section('Now'); any = false;
  for (const p of stableSort(panes.filter(p => p.status === 'working'), p => 'pane:' + p.address)) {{
    any = true; const r = row('working');
    r.appendChild(agentLink(p));
    r.appendChild(el('span','dim', ((p.agent && p.agent.kind) || 'working') +
      (p.agent && p.agent.reach ? ' · ' + p.agent.reach : '')));
    r.appendChild(actionButton('focus', {{action:'focus', pane:p.address}}));
    box.appendChild(r);
  }}
  if (snap.handover) {{ any = true; const r = row('working');
    r.appendChild(el('span','grow','handover: ' + snap.handover.pane +
      ' held by ' + snap.handover.owner)); box.appendChild(r); }}
  for (const c of cards.filter(c => c.status === 'working' && c.kind !== 'plan-item')) {{
    any = true; box.appendChild(cardRow(c));
  }}
  for (const a of (snap.agents || []).filter(a =>
      a.kind === 'registered' &&
      (a.status !== 'needs-you' || a.stale))) {{
    any = true; box.appendChild(registeredRow(a));
  }}
  if (!any) empty(box, 'nothing working');
  // Spaces + machines
  box = section('Spaces + machines');
  for (const m of stableSort(snap.machines || [], m => 'machine:' + m.id)) {{
    const r = row(m.status === 'unreachable' ? 'error' : '');
    r.appendChild(el('span','grow', m.label + ' · ' + m.status));
    r.appendChild(el('span','dim', m.panes + ' panes · ' + m.agents + ' agents'));
    box.appendChild(r);
  }}
  for (const s of stableSort(snap.spaces || [], s => 'space:' + s.id)) {{
    const r = row(s.status === 'blocked' ? 'blocked' : s.status === 'working' ? 'working' : '');
    if (s.color) r.firstChild.style.background = s.color;
    r.appendChild(el('span','grow', s.label));
    if (s.href) {{ const link = el('a','grow', s.label);
      link.href = s.href; r.appendChild(link); }}
    else r.appendChild(el('span','grow', s.label));
    r.appendChild(el('span','dim', s.machine + ' · ' + s.panes + ' panes' +
      (s.status ? ' · ' + s.status : '')));
    box.appendChild(r);
  }}
  if (!(snap.machines||[]).length && !(snap.spaces||[]).length)
    empty(box, snap.live ? 'no panes' : 'hc not connected — spaces unknown');
  // Reports
  box = section('Reports'); any = false;
  for (const rep of snap.reports || []) {{ any = true;
    const r = row('done');
    const a = el('a','grow', rep.title); a.href = '/report/' + encodeURIComponent(rep.id);
    r.appendChild(a);
    r.appendChild(el('span','dim', rep.source + ' · ' + age(rep.published_at) +
      (rep.stale ? ' · stale' : '')));
    box.appendChild(r);
  }}
  for (const page of snap.html_pages || []) {{ any = true;
    const r = row('done');
    const a = el('a','grow', page.title); a.href = '/html/' + encodeURIComponent(page.id);
    r.appendChild(a);
    r.appendChild(el('span','dim', page.source + ' · ' + age(page.published_at) +
      (page.stale ? ' · stale' : '')));
    box.appendChild(r);
  }}
  for (const c of cards.filter(c => c.kind !== 'plan-item' && !['needs-you','working'].includes(c.status))) {{
    any = true; box.appendChild(cardRow(c));
  }}
  if (web.static_dir) {{ any = true; const r = row('');
    const a = el('a','grow','static files'); a.href = '/static/';
    r.appendChild(a); r.appendChild(el('span','dim', web.static_dir));
    box.appendChild(r); }}
  if (!any) empty(box, 'no reports yet');
  // Static pages (refs #784): grouped by space, only
  // spaces with a pages/ folder, stable snapshot order.
  // Whole row is a real link (click + keyboard focus),
  // page entries are links too — never JS-only.
  const staticPages = snap.static_pages || [];
  if (staticPages.length) {{
    box = section('Static pages');
    for (const sp of stableSort(staticPages, s => 'static:' + s.slug)) {{
      const a = el('a', 'row'); a.href = sp.href;
      a.appendChild(el('span','dot'));
      a.appendChild(el('span','grow', sp.label));
      const count = (sp.pages || []).length;
      a.appendChild(el('span','dim',
        count + (sp.truncated ? '+' : '') +
        (count === 1 && !sp.truncated ? ' page' : ' pages') +
        ' · open'));
      box.appendChild(a);
      for (const page of sp.pages || []) {{
        const pa = el('a', 'row page-link'); pa.href = page.href;
        pa.appendChild(el('span','dot'));
        pa.appendChild(el('span','grow', page.name));
        box.appendChild(pa);
      }}
    }}
  }}
  // System
  box = section('System');
  const sys = row(snap.live ? 'working' : 'error');
  sys.appendChild(el('span','grow', snap.live ? 'hc live' : 'hc not connected'));
  sys.appendChild(el('span','dim', snap.source || ''));
  box.appendChild(sys);
  for (const f of snap.frontends || []) {{
    const r = row('working');
    r.appendChild(el('span','grow', f.kind + ' · ' + f.name));
    r.appendChild(el('span','dim', (f.focus ? 'focus ' + f.focus : '') +
      (f.badges && f.badges.length ? ' · ' +
        f.badges.map(b => b.mod + ' ' + b.text).join(' ') : '')));
    box.appendChild(r);
  }}
  for (const m of (snap.mods || []).filter(m => m.badge === '!' || m.error)) {{
    const r = row('error');
    r.appendChild(el('span','grow', 'mod ' + m.name));
    r.appendChild(el('span','dim', m.error || 'broken'));
    box.appendChild(r);
  }}
  renderConfig();
}}

// Config (refs #787 slice 1): Space tab edits each
// space's .herdr/config.json safe keys through the
// daemon; Global tab is slice 2, labelled not faked.
// Re-render guard: unchanged entries or focus inside
// the editor keeps in-progress input across WebSocket
// snapshot updates.
let configSpaceId = null;
let configGuard = '';
async function postSpaceConfig(body, btn) {{
  if (btn) btn.disabled = true;
  try {{
    const r = await fetch('/api/space-config', {{method:'POST',
      headers:{{'Content-Type':'application/json'}}, body: JSON.stringify(body)}});
    const v = await r.json().catch(() => ({{}}));
    if (!r.ok) alert(v.error || ('space config save failed: ' + r.status));
    else {{
      configGuard = '';
      const s = await fetch('/api/snapshot');
      if (s.ok) applySnapshot(await s.json());
    }}
  }} catch (e) {{ alert('space config save failed: ' + e); }}
  if (btn) btn.disabled = false;
}}
function configRow(entry, key, label, control, readValue) {{
  const info = entry.values[key] || {{value:null, source:'default'}};
  const r = el('div','row');
  r.appendChild(el('span','grow', label));
  r.appendChild(control);
  r.appendChild(el('span','badge', info.source));
  const save = el('button', null, 'Save');
  save.onclick = () => postSpaceConfig(
    {{space: entry.id, key:key, value: readValue()}}, save);
  r.appendChild(save);
  const reset = el('button', null, 'Reset');
  reset.disabled = info.source !== 'this space';
  reset.title = 'Remove this key from .herdr/config.json (other keys kept)';
  reset.onclick = () => postSpaceConfig(
    {{space: entry.id, key:key, value:null}}, reset);
  r.appendChild(reset);
  return r;
}}
function renderConfig() {{
  const box = document.getElementById('config');
  if (!box || !snap) return;
  const entries = snap.space_configs || [];
  const guard = JSON.stringify(entries);
  if (guard === configGuard) return;
  if (box.contains(document.activeElement)) return;
  configGuard = guard;
  box.textContent = '';
  box.appendChild(el('h2', null, 'Config'));
  const tabs = el('div','row');
  const globalTab = el('button', null, 'Global (slice 2)');
  globalTab.disabled = true;
  globalTab.title = 'Global settings.json editor lands in slice 2 (#787)';
  tabs.appendChild(globalTab);
  const spaceTab = el('button', null, 'Space');
  spaceTab.disabled = true;
  tabs.appendChild(spaceTab);
  tabs.appendChild(el('span','dim',
    '.herdr/config.json safe keys; settings.json stays the global default'));
  box.appendChild(tabs);
  if (!entries.length) {{
    box.appendChild(el('div','dim',
      'no local spaces with a working dir yet'));
    return;
  }}
  const entry = entries.find(e => e.id === configSpaceId) || entries[0];
  configSpaceId = entry.id;
  const pick = el('div','row');
  pick.appendChild(el('span','grow','Space'));
  const select = document.createElement('select');
  for (const e of entries) {{
    const opt = document.createElement('option');
    opt.value = e.id; opt.textContent = e.label;
    opt.selected = e.id === entry.id;
    select.appendChild(opt);
  }}
  select.onchange = () => {{
    configSpaceId = select.value; configGuard = ''; renderConfig();
  }};
  pick.appendChild(select);
  box.appendChild(pick);
  box.appendChild(el('div','dim', entry.path + (entry.exists ? '' :
    ' — not created yet, created on first save')));
  for (const w of entry.warnings || []) {{
    const r = row('error');
    r.appendChild(el('span','grow', w));
    box.appendChild(r);
  }}
  const values = entry.values;
  // color: picker + hex text, kept in sync
  const colorWrap = el('span');
  const colorPick = document.createElement('input');
  colorPick.type = 'color';
  colorPick.value = values.color.value || '#888888';
  const colorText = document.createElement('input');
  colorText.type = 'text'; colorText.size = 8;
  colorText.placeholder = '#rrggbb';
  colorText.value = values.color.value || '';
  colorPick.oninput = () => {{ colorText.value = colorPick.value; }};
  colorText.onchange = () => {{
    if (/^#[0-9a-fA-F]{{6}}$/.test(colorText.value))
      colorPick.value = colorText.value;
  }};
  colorWrap.appendChild(colorPick);
  colorWrap.appendChild(colorText);
  box.appendChild(configRow(entry, 'color', 'color', colorWrap,
    () => colorText.value.trim()));
  const boolControl = (key) => {{
    const input = document.createElement('input');
    input.type = 'checkbox';
    input.checked = !!values[key].value;
    return input;
  }};
  const pagesBox = boolControl('web.pages');
  box.appendChild(configRow(entry, 'web.pages', 'web.pages', pagesBox,
    () => pagesBox.checked));
  const dirInput = document.createElement('input');
  dirInput.type = 'text'; dirInput.size = 16;
  dirInput.value = values['web.pages_dir'].value || 'pages';
  box.appendChild(configRow(entry, 'web.pages_dir', 'web.pages_dir',
    dirInput, () => dirInput.value.trim()));
  const stackBox = boolControl('stack_default');
  box.appendChild(configRow(entry, 'stack_default', 'stack_default',
    stackBox, () => stackBox.checked));
  const pinnedWrap = el('span');
  const pinnedBoxes = [];
  if (!(entry.installed_mods || []).length) {{
    pinnedWrap.appendChild(el('span','dim','no installed mods'));
  }}
  for (const name of entry.installed_mods || []) {{
    const label = document.createElement('label');
    const input = document.createElement('input');
    input.type = 'checkbox'; input.value = name;
    input.checked = (values.pinned_mods.value || []).includes(name);
    label.appendChild(input);
    label.appendChild(document.createTextNode(name));
    pinnedWrap.appendChild(label);
    pinnedBoxes.push(input);
  }}
  pinnedWrap.appendChild(el('span','dim',
    ' (stored + validated; TUI dock apply later)'));
  box.appendChild(configRow(entry, 'pinned_mods', 'pinned_mods',
    pinnedWrap,
    () => pinnedBoxes.filter(b => b.checked).map(b => b.value)));
}}
function planRow(c) {{
  const r = row(c.column === 'needs-you' ? 'needs-you' : c.column === 'doing' ? 'working' : '');
  if (c.url) {{ const a = el('a','grow', c.title); a.href = c.url;
    a.target = '_blank'; a.rel = 'noopener noreferrer'; r.appendChild(a); }}
  else r.appendChild(el('span','grow', c.title));
  r.appendChild(el('span','dim',
    [c.provider, c.space, (c.labels || []).join(' ')].filter(Boolean).join(' · ') +
    ' · ' + c.source + ' · ' + age(c.updated_at) + (c.stale ? ' · stale — publisher not running?' : '')));
  for (const a of c.actions || []) {{
    if (a.kind === 'open') {{ const link = el('a', null, a.label || 'open');
      link.href = a.url; link.target = '_blank'; link.rel = 'noopener noreferrer';
      r.appendChild(link); }}
    else if (a.kind === 'choose') {{
      for (const opt of a.options || []) {{
        const b = actionButton(opt, {{action:'card', card:c.id, kind:'choose', option:opt}});
        b.disabled = c.stale || !!c.action; r.appendChild(b);
      }}
    }} else {{
      const b = actionButton(a.label || a.kind, {{action:'card', card:c.id, kind:a.kind}});
      b.disabled = c.stale || (!!c.action && ['approve','decline','refresh'].includes(a.kind));
      r.appendChild(b);
    }}
  }}
  if (c.action_state && c.action_state !== 'none')
    r.appendChild(el('span','dim', c.action_state));
  return r;
}}
function cardRow(c) {{
  const r = row(c.status);
  const agent = (snap.agents || []).find(x =>
    (c.pane && x.address === c.pane) ||
    (c.agent && x.agent_id === c.agent));
  if (agent) {{ const link = el('a','grow agent-link', c.title);
    link.href = agent.href; r.appendChild(link); }}
  else r.appendChild(el('span','grow', c.title));
  r.appendChild(el('span','dim', c.source + ' · ' + age(c.updated_at) +
    (c.stale ? ' · stale' : '') +
    (c.action_state && c.action_state !== 'none' ? ' · ' + c.action_state : '')));
  if (c.body) r.appendChild(el('div','body', c.body));
  const answered = !!c.action;
  for (const a of c.actions || []) {{
    if (a.kind === 'choose') {{
      for (const opt of a.options || []) {{
        const b = actionButton(opt, {{action:'card', card:c.id, kind:'choose', option:opt}});
        b.disabled = c.stale || answered;
        r.appendChild(b);
      }}
    }} else {{
      const b = actionButton(a.label || a.kind,
        {{action:'card', card:c.id, kind:a.kind}});
      b.disabled = c.stale ||
        (answered && ['approve','decline'].includes(a.kind));
      r.appendChild(b);
    }}
  }}
  if (c.action) r.appendChild(el('span','dim',
    'answered: ' + c.action.action +
    (c.action.option ? ' ' + c.action.option : '') +
    ' by ' + c.action.actor));
  if (c.acked_by) r.appendChild(el('span','dim','acked by ' + c.acked_by));
  return r;
}}
function applySnapshot(next) {{ snap = next; render(); }}
fetch('/api/snapshot').then(r => r.json()).then(applySnapshot).catch(() => {{}});
let ws = null, retryMs = 500;
function connect() {{
  ws = new WebSocket('ws://' + location.host + '/ws');
  ws.onmessage = (ev) => {{ try {{ applySnapshot(JSON.parse(ev.data));
    document.getElementById('stale').textContent = ''; }} catch (e) {{}} }};
  ws.onopen = () => {{ retryMs = 500; }};
  ws.onclose = () => {{ document.getElementById('stale').textContent =
      'live updates disconnected — retrying (data may be stale)';
    setTimeout(connect, retryMs); retryMs = Math.min(retryMs * 2, 10000); }};
}}
connect();
setInterval(render, 30000);
</script></body></html>"#,
        session = escape_html(session)
    )
}

// --- WebSocket (RFC 6455, server side, text push) ---

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn ws_accept_key(key: &str) -> String {
    let digest = sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes());
    crate::graphics::base64_encode(&digest)
}

fn ws_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x80 | opcode];
    if payload.len() < 126 {
        frame.push(payload.len() as u8);
    } else if payload.len() <= 0xFFFF {
        frame.push(126);
        frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    frame
}

fn serve_websocket(brain: &Brain, req: &Request, mut stream: TcpStream) {
    let Some(key) = req.headers.get("sec-websocket-key") else {
        respond_json(
            &mut stream,
            "400 Bad Request",
            &json!({"error": "web: websocket key required"}),
        );
        return;
    };
    let head = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        ws_accept_key(key)
    );
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let generation = brain.generation();
    let closed = Arc::new(AtomicBool::new(false));
    // Reader: ping -> pong, close -> closed. Client data
    // frames are ignored (actions go over POST /api/action).
    if let Ok(mut reader) = stream.try_clone() {
        let closed = closed.clone();
        let writer = Arc::new(Mutex::new(
            stream.try_clone().unwrap_or_else(|_| {
                TcpStream::connect("127.0.0.1:1").unwrap()
            }),
        ));
        std::thread::spawn(move || {
            let _ = reader.set_read_timeout(Some(Duration::from_secs(30)));
            let mut head = [0u8; 2];
            loop {
                if reader.read_exact(&mut head).is_err() {
                    break;
                }
                let opcode = head[0] & 0x0F;
                let masked = head[1] & 0x80 != 0;
                let mut len = (head[1] & 0x7F) as u64;
                if len == 126 {
                    let mut b = [0u8; 2];
                    if reader.read_exact(&mut b).is_err() { break; }
                    len = u16::from_be_bytes(b) as u64;
                } else if len == 127 {
                    let mut b = [0u8; 8];
                    if reader.read_exact(&mut b).is_err() { break; }
                    len = u64::from_be_bytes(b);
                }
                if len > 1024 * 1024 {
                    break;
                }
                let mut mask = [0u8; 4];
                if masked && reader.read_exact(&mut mask).is_err() {
                    break;
                }
                let mut payload = vec![0u8; len as usize];
                if reader.read_exact(&mut payload).is_err() {
                    break;
                }
                match opcode {
                    0x8 => break, // close
                    0x9 => {
                        // ping -> pong (unmasked payload echo)
                        for i in 0..payload.len() {
                            payload[i] ^= mask[i % 4];
                        }
                        if let Ok(mut w) = writer.lock() {
                            let _ = w.write_all(&ws_frame(0xA, &payload));
                        }
                    }
                    _ => {}
                }
            }
            closed.store(true, Ordering::SeqCst);
        });
    }
    // Writer: push the full snapshot on every change.
    let mut last_serial = 0u64;
    loop {
        if closed.load(Ordering::SeqCst)
            || brain.generation() != generation
        {
            let _ = stream.write_all(&ws_frame(0x8, &[]));
            return;
        }
        let (serial, snapshot) = {
            let mut inner = brain.inner.lock().unwrap();
            (inner.serial, enrich_locked(&mut inner))
        };
        if serial != last_serial {
            last_serial = serial;
            let frame = ws_frame(0x1, snapshot.to_string().as_bytes());
            if stream.write_all(&frame).is_err() {
                return;
            }
            let _ = stream.flush();
        }
        let inner = brain.inner.lock().unwrap();
        let _ = brain
            .changed
            .wait_timeout(inner, Duration::from_secs(1))
            .unwrap();
    }
}

// --- Daemon client: ensure / handshake / TUI link ---

/// How a TUI/CLI reaches the daemon brain for a session.
#[derive(Clone, Default)]
pub struct DaemonTarget {
    pub session: Option<String>,
    pub hc_socket: Option<PathBuf>,
    pub config_file: Option<PathBuf>,
    /// Explicit headless socket (tests / --headless-socket).
    pub headless_socket: Option<PathBuf>,
}

impl DaemonTarget {
    pub fn socket_path(&self) -> Result<PathBuf, String> {
        match &self.headless_socket {
            Some(p) => Ok(p.clone()),
            None => crate::headless::default_socket_path(
                self.session.as_deref(),
            ),
        }
    }
}

/// One request/response over the owner-only headless
/// socket (hello first so the brain can stamp source).
pub fn daemon_request(
    target: &DaemonTarget,
    frontend: &str,
    request: Value,
) -> Result<Value, String> {
    daemon_request_timeout(target, frontend, request, 10)
}

#[cfg(unix)]
pub fn daemon_request_timeout(
    target: &DaemonTarget,
    frontend: &str,
    request: Value,
    timeout_secs: u64,
) -> Result<Value, String> {
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::net::UnixStream;
    let path = target.socket_path()?;
    let mut stream = UnixStream::connect(&path).map_err(|e| {
        format!("daemon: connect {}: {e}", path.display())
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(timeout_secs.max(1))));
    let hello = json!({
        "id": 0, "type": "hello", "version": crate::headless::PROTOCOL_VERSION,
        "frontend": frontend,
    });
    stream
        .write_all(format!("{hello}\n{request}\n").as_bytes())
        .map_err(|e| format!("daemon: write: {e}"))?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    // Skip hello reply + any events until our id answers.
    let want_id = request.get("id").cloned().unwrap_or(json!(1));
    for _ in 0..64 {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("daemon: read: {e}"))?;
        if n == 0 {
            break;
        }
        if let Ok(value) = serde_json::from_str::<Value>(line.trim()) {
            if value.get("id") == Some(&want_id) {
                if value.get("type").and_then(Value::as_str) == Some("error") {
                    return Err(value
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("daemon error")
                        .to_string());
                }
                return Ok(value);
            }
        }
    }
    Err("daemon: no reply (stale daemon?)".into())
}

#[cfg(not(unix))]
pub fn daemon_request_timeout(
    _target: &DaemonTarget,
    _frontend: &str,
    _request: Value,
    _timeout_secs: u64,
) -> Result<Value, String> {
    Err("daemon: Unix-socket transport only; Windows named pipe is later (UNVERIFIED)".into())
}

pub fn daemon_info(target: &DaemonTarget) -> Result<Value, String> {
    daemon_request(
        target,
        "daemon-info",
        json!({"id": 1, "type": "daemon-info"}),
    )
}

/// Ensure the headless daemon brain is running for this
/// session (hc auto-launch pattern, refs #782): connect
/// + version handshake, else spawn `herdr-rtui
/// --headless` detached and poll. A daemon from another
/// build is named stale with the restart route, never
/// silently served. The daemon stays after the TUI
/// closes; explicit stop is `daemon-stop`.
pub fn ensure_daemon(
    target: &DaemonTarget,
    version: &str,
) -> Result<Value, String> {
    match daemon_info(target) {
        Ok(info) => {
            let theirs = info
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            if theirs != version {
                return Err(format!(
                    "daemon stale: running {theirs}, this build {version}; \
                     restart it (menu: web dashboard stop, or \
                     `herdr-rtui daemon-stop`) then reopen"
                ));
            }
            return Ok(info);
        }
        Err(e) if e.contains("unknown") || e.contains("no reply") => {
            return Err(format!(
                "daemon stale: a pre-dashboard daemon answered ({e}); \
                 restart it (`herdr-rtui daemon-stop` may not exist there; \
                 stop that --headless process) then reopen"
            ));
        }
        Err(_) => {}
    }
    let exe = std::env::current_exe()
        .map_err(|e| format!("daemon: current_exe: {e}"))?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--headless");
    if let Some(session) = &target.session {
        cmd.arg("--session").arg(session);
    }
    if let Some(socket) = &target.hc_socket {
        cmd.arg("--socket").arg(socket);
    }
    if let Some(config) = &target.config_file {
        cmd.arg("--config").arg(config);
    }
    if let Some(socket) = &target.headless_socket {
        cmd.arg("--headless-socket").arg(socket);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    unsafe {
        use std::os::unix::process::CommandExt as _;
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn()
        .map_err(|e| format!("daemon: spawn --headless: {e}"))?;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match daemon_info(target) {
            Ok(info) => return Ok(info),
            Err(e) => {
                if std::time::Instant::now() >= deadline {
                    return Err(format!(
                        "daemon: spawned but not answering in 5s ({e})"
                    ));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// Events from the daemon to a registered TUI.
pub enum TuiEvent {
    Focus { pane: String },
    /// Plan needs-you count (refs #794): TUI shows the
    /// subset count in the strip; board lives on web.
    PlanNeedsYou { count: usize },
    Notice(String),
    /// Fresh daemon-info (web url/link/error for the menu).
    Info(Value),
}

/// A registered TUI's live link to the daemon brain:
/// focus requests in, focus/badge registration out.
/// Reconnects with backoff; the daemon outlives the TUI.
pub struct TuiLink {
    pub updates: std::sync::mpsc::Sender<Value>,
    pub events: std::sync::mpsc::Receiver<TuiEvent>,
    /// Explicit daemon stop pauses auto-ensure until the
    /// user opens/copies/rotates again (menu), so stop
    /// is never silently undone by reconnect.
    pub paused: Arc<AtomicBool>,
}

#[cfg(unix)]
pub fn spawn_tui_link(
    target: DaemonTarget,
    version: String,
    name: String,
) -> TuiLink {
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::net::UnixStream;
    let (update_tx, update_rx) = std::sync::mpsc::channel::<Value>();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<TuiEvent>();
    let paused = Arc::new(AtomicBool::new(false));
    let paused_thread = paused.clone();
    std::thread::spawn(move || {
        let mut noticed = false;
        loop {
            if paused_thread.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            match ensure_daemon(&target, &version) {
                Ok(info) => {
                    let _ = event_tx.send(TuiEvent::Info(info));
                    noticed = false;
                }
                Err(e) => {
                    if !noticed {
                        let _ = event_tx.send(TuiEvent::Notice(e));
                        noticed = true;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                }
            }
            let path = match target.socket_path() {
                Ok(p) => p,
                Err(e) => {
                    let _ = event_tx.send(TuiEvent::Notice(e));
                    return;
                }
            };
            let stream = match UnixStream::connect(&path) {
                Ok(s) => s,
                Err(_) => {
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };
            let mut writer = match stream.try_clone() {
                Ok(w) => w,
                Err(_) => continue,
            };
            let hello = json!({
                "id": 0, "type": "hello",
                "version": crate::headless::PROTOCOL_VERSION,
                "frontend": name,
            });
            if writer
                .write_all(format!("{hello}\n").as_bytes())
                .is_err()
            {
                continue;
            }
            // Reader: focus.request + report notices.
            let reader_event_tx = event_tx.clone();
            let reader = std::thread::spawn(move || {
                let mut lines = BufReader::new(stream).lines();
                while let Some(Ok(line)) = lines.next() {
                    let Ok(value) =
                        serde_json::from_str::<Value>(line.trim())
                    else {
                        continue;
                    };
                    match value.get("event").and_then(Value::as_str) {
                        Some("focus.request") => {
                            if let Some(pane) = value
                                .get("pane")
                                .and_then(Value::as_str)
                            {
                                let _ = reader_event_tx.send(
                                    TuiEvent::Focus {
                                        pane: pane.to_string(),
                                    },
                                );
                            }
                        }
                        Some("plan.needs-you") => {
                            let count = value
                                .get("count")
                                .and_then(Value::as_u64)
                                .unwrap_or(0) as usize;
                            let _ = reader_event_tx.send(
                                TuiEvent::PlanNeedsYou { count },
                            );
                        }
                        Some("report.published") => {
                            let title = value
                                .get("title")
                                .and_then(Value::as_str)
                                .unwrap_or("report");
                            let _ = reader_event_tx.send(
                                TuiEvent::Notice(format!(
                                    "web report: {title} (menu: web dashboard)"
                                )),
                            );
                        }
                        _ => {}
                    }
                }
            });
            // Writer: registration updates from the TUI.
            // A first empty registration names this TUI in
            // the dashboard even before badges change.
            let mut alive = writer
                .write_all(
                    format!(
                        "{}\n",
                        json!({
                            "id": 1, "type": "register-frontend",
                            "kind": "tui", "name": name,
                            "focus": null, "badges": [],
                        })
                    )
                    .as_bytes(),
                )
                .is_ok();
            while alive {
                match update_rx.recv_timeout(Duration::from_secs(1)) {
                    Ok(update) => {
                        alive = writer
                            .write_all(format!("{update}\n").as_bytes())
                            .is_ok();
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        if reader.is_finished() {
                            break;
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return;
                    }
                }
            }
            let _ = writer.shutdown(std::net::Shutdown::Both);
            let _ = reader.join();
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    TuiLink { updates: update_tx, events: event_rx, paused }
}

#[cfg(not(unix))]
pub fn spawn_tui_link(
    _target: DaemonTarget,
    _version: String,
    _name: String,
) -> TuiLink {
    let (update_tx, _update_rx) = std::sync::mpsc::channel::<Value>();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<TuiEvent>();
    let _ = event_tx.send(TuiEvent::Notice(
        "web dashboard daemon: Windows transport UNVERIFIED".into(),
    ));
    TuiLink {
        updates: update_tx,
        events: event_rx,
        paused: Arc::new(AtomicBool::new(true)),
    }
}

/// Open the dashboard in the default browser. Only our
/// own constructed loopback URL shape is accepted; the
/// mod openUrl https-only guard stays untouched.
pub fn open_dashboard(url: &str) -> Result<(), String> {
    let rest = url
        .strip_prefix("http://127.0.0.1:")
        .ok_or("web: refusing to open non-loopback dashboard URL")?;
    let (port, tail) = rest
        .split_once('/')
        .ok_or("web: malformed dashboard URL")?;
    if port.parse::<u16>().is_err()
        || !tail
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "#t=-_".contains(c))
    {
        return Err("web: malformed dashboard URL".into());
    }
    let override_cmd = std::env::var("HERDR_RTUI_OPEN_CMD").ok();
    let (prog, args) = ratatui_shell::open_url_command(
        std::env::consts::OS,
        url,
        override_cmd.as_deref(),
    );
    std::process::Command::new(prog)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("open browser failed: {e}"))
}

/// CLI surface for the dashboard brain (refs #782):
/// publish-card / publish-report / publish-html /
/// wait-action / ack-action / web-info / web-rotate /
/// daemon-stop, plus agent presence + answer (#789):
/// agent-register / agent-heartbeat / agent-answer. All talk to the daemon over the
/// owner-only headless socket; publishing ensures the
/// daemon first so an agent/tool can publish before any
/// TUI opens. Returns text to print.
pub fn cli_command(raw: &[String], version: &str) -> Result<String, String> {
    let verb = raw.first().map(String::as_str).unwrap_or("");
    let mut target = DaemonTarget::default();
    let mut source: Option<String> = None;
    let mut wait = false;
    let mut no_ack = false;
    let mut timeout_secs: u64 = 60;
    let mut id_arg: Option<String> = None;
    let mut title_arg: Option<String> = None;
    let mut ttl_secs: Option<u64> = None;
    let mut pane_arg: Option<String> = None;
    let mut name_arg: Option<String> = None;
    let mut topic_arg: Option<String> = None;
    let mut status_arg: Option<String> = None;
    let mut space_arg: Option<String> = None;
    let mut text_arg: Option<String> = None;
    let mut agent_arg: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut it = raw[1..].iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--session" => {
                target.session =
                    Some(it.next().ok_or("--session needs a name")?.clone())
            }
            "--headless-socket" => {
                target.headless_socket = Some(PathBuf::from(
                    it.next().ok_or("--headless-socket needs a path")?,
                ))
            }
            "--socket" => {
                target.hc_socket = Some(PathBuf::from(
                    it.next().ok_or("--socket needs a path")?,
                ))
            }
            "--config" => {
                target.config_file = Some(PathBuf::from(
                    it.next().ok_or("--config needs a path")?,
                ))
            }
            "--source" => {
                source = Some(it.next().ok_or("--source needs a name")?.clone())
            }
            "--id" => {
                id_arg = Some(it.next().ok_or("--id needs a value")?.clone())
            }
            "--title" => {
                title_arg =
                    Some(it.next().ok_or("--title needs a value")?.clone())
            }
            "--ttl" => {
                ttl_secs = Some(
                    it.next()
                        .ok_or("--ttl needs seconds")?
                        .parse()
                        .map_err(|_| "--ttl must be seconds")?,
                )
            }
            "--pane" => {
                pane_arg =
                    Some(it.next().ok_or("--pane needs a value")?.clone())
            }
            "--name" => {
                name_arg =
                    Some(it.next().ok_or("--name needs a value")?.clone())
            }
            "--topic" => {
                topic_arg =
                    Some(it.next().ok_or("--topic needs a value")?.clone())
            }
            "--status" => {
                status_arg =
                    Some(it.next().ok_or("--status needs a value")?.clone())
            }
            "--space" => {
                space_arg =
                    Some(it.next().ok_or("--space needs a value")?.clone())
            }
            "--text" => {
                text_arg =
                    Some(it.next().ok_or("--text needs a value")?.clone())
            }
            "--agent" => {
                agent_arg =
                    Some(it.next().ok_or("--agent needs a value")?.clone())
            }
            "--timeout" => {
                timeout_secs = it
                    .next()
                    .ok_or("--timeout needs seconds")?
                    .parse()
                    .map_err(|_| "--timeout must be seconds")?
            }
            "--wait" => wait = true,
            "--no-ack" => no_ack = true,
            other if other.starts_with("--") => {
                return Err(format!("{verb}: unknown option {other}"))
            }
            other => positional.push(other.to_string()),
        }
    }
    let frontend = source
        .unwrap_or_else(|| format!("cli:{}", crate::config::username()));
    let read_input = |path: Option<&String>| -> Result<String, String> {
        match path.map(String::as_str) {
            None | Some("-") => {
                let mut text = String::new();
                std::io::Read::read_to_string(
                    &mut std::io::stdin(),
                    &mut text,
                )
                .map_err(|e| format!("{verb}: read stdin: {e}"))?;
                Ok(text)
            }
            Some(path) => std::fs::read_to_string(path)
                .map_err(|e| format!("{verb}: read {path}: {e}")),
        }
    };
    let request = |req: Value| -> Result<Value, String> {
        daemon_request(&target, &frontend, req)
    };
    match verb {
        "web-info" => {
            let info = ensure_daemon(&target, version)?;
            Ok(serde_json::to_string_pretty(&info).unwrap())
        }
        "web-rotate" => {
            ensure_daemon(&target, version)?;
            let reply = request(json!({"id": 1, "type": "web-rotate"}))?;
            Ok(serde_json::to_string_pretty(&reply).unwrap())
        }
        "daemon-stop" => {
            let reply = request(json!({"id": 1, "type": "daemon-stop"}))?;
            Ok(serde_json::to_string_pretty(&reply).unwrap())
        }
        "publish-card" => {
            ensure_daemon(&target, version)?;
            let text = read_input(positional.first())?;
            let card: Value = serde_json::from_str(&text)
                .map_err(|e| format!("publish-card: JSON: {e}"))?;
            let card_id = card
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let reply = request(json!({
                "id": 1, "type": "publish-card", "card": card,
            }))?;
            if !wait {
                return Ok(serde_json::to_string_pretty(&reply).unwrap());
            }
            let action = request(json!({
                "id": 2, "type": "wait-action", "card": card_id,
                "timeout_ms": timeout_secs * 1000,
            }))?;
            if !no_ack {
                request(json!({
                    "id": 3, "type": "ack-action", "card": card_id,
                }))?;
            }
            Ok(serde_json::to_string_pretty(&action).unwrap())
        }
        "publish-plan" => {
            ensure_daemon(&target, version)?;
            let text = read_input(positional.first())?;
            let mut req: Value = serde_json::from_str(&text)
                .map_err(|e| format!("publish-plan: JSON: {e}"))?;
            // Accept a bare items array too.
            if req.is_array() {
                req = json!({"items": req});
            }
            if let Some(ttl) = ttl_secs {
                req["ttl_secs"] = json!(ttl);
            }
            req["id"] = json!(1);
            req["type"] = json!("publish-plan");
            let reply = request(req)?;
            Ok(serde_json::to_string_pretty(&reply).unwrap())
        }
        "publish-report" | "publish-html" => {
            ensure_daemon(&target, version)?;
            let text = read_input(positional.first())?;
            let stem = positional
                .first()
                .map(|p| {
                    std::path::Path::new(p)
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "report".into())
                })
                .unwrap_or_else(|| "report".into());
            let id = id_arg.unwrap_or_else(|| stem.clone());
            let title = title_arg.unwrap_or(stem);
            let req = if verb == "publish-report" {
                json!({
                    "id": 1, "type": "publish-report",
                    "report": {
                        "id": id, "title": title,
                        "markdown": text, "ttl_secs": ttl_secs, "pane": pane_arg,
                        "agent": agent_arg, "space": space_arg,
                    },
                })
            } else {
                json!({
                    "id": 1, "type": "publish-html",
                    "page": {
                        "id": id, "title": title,
                        "html": text, "ttl_secs": ttl_secs, "pane": pane_arg,
                        "agent": agent_arg, "space": space_arg,
                    },
                })
            };
            let reply = request(req)?;
            Ok(serde_json::to_string_pretty(&reply).unwrap())
        }
        "agent-register" => {
            ensure_daemon(&target, version)?;
            let reply = request(json!({
                "id": 1, "type": "agent-register",
                "agent": {
                    "id": id_arg.ok_or(
                        "agent-register needs --id <stable-id>")?,
                    "name": name_arg.ok_or(
                        "agent-register needs --name <name>")?,
                    "topic": topic_arg.unwrap_or_default(),
                    "status": status_arg.unwrap_or_else(
                        || "working".into()),
                    "space": space_arg,
                    "ttl_secs": ttl_secs,
                },
            }))?;
            Ok(serde_json::to_string_pretty(&reply).unwrap())
        }
        "agent-heartbeat" => {
            ensure_daemon(&target, version)?;
            let reply = request(json!({
                "id": 1, "type": "agent-heartbeat",
                "agent": {
                    "id": id_arg.ok_or(
                        "agent-heartbeat needs --id <stable-id>")?,
                    "status": status_arg,
                    "topic": topic_arg,
                },
            }))?;
            Ok(serde_json::to_string_pretty(&reply).unwrap())
        }
        "agent-answer" => {
            ensure_daemon(&target, version)?;
            let question = positional
                .first()
                .ok_or("agent-answer needs a question id")?
                .clone();
            let text = match text_arg {
                Some(text) => text,
                None => positional[1..].join(" "),
            };
            if text.trim().is_empty() {
                return Err(
                    "agent-answer needs --text \"<answer>\"".into(),
                );
            }
            let reply = request(json!({
                "id": 1, "type": "agent-answer",
                "question": question, "text": text,
            }))?;
            Ok(serde_json::to_string_pretty(&reply).unwrap())
        }
        "wait-action" => {
            let card = positional
                .first()
                .ok_or("wait-action needs a card id")?
                .clone();
            let action = request(json!({
                "id": 1, "type": "wait-action", "card": card,
                "timeout_ms": timeout_secs * 1000,
            }))?;
            if !no_ack {
                request(json!({
                    "id": 2, "type": "ack-action", "card": card,
                }))?;
            }
            Ok(serde_json::to_string_pretty(&action).unwrap())
        }
        "ack-action" => {
            let card = positional
                .first()
                .ok_or("ack-action needs a card id")?;
            let reply = request(json!({
                "id": 1, "type": "ack-action", "card": card,
            }))?;
            Ok(serde_json::to_string_pretty(&reply).unwrap())
        }
        other => Err(format!("unknown dashboard command: {other}")),
    }
}

pub const CLI_VERBS: &[&str] = &[
    "agent-register",
    "agent-heartbeat",
    "agent-answer",
    "publish-card",
    "publish-plan",
    "publish-report",
    "publish-html",
    "wait-action",
    "ack-action",
    "web-info",
    "web-rotate",
    "daemon-stop",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn test_brain(name: &str) -> Arc<Brain> {
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-web-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Brain::new(
            "test".into(),
            "0.0.0-test".into(),
            &crate::config::WebSettings::default(),
            dir.join("web-token"),
        )
        .unwrap()
    }

    #[test]
    fn token_persists_0600_and_rotate_kills_old() {
        let brain = test_brain("token");
        let link1 = brain.web_value(true)["link"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        // No port bound yet: link is null, token still on disk.
        assert!(link1.is_empty());
        let path = brain.inner.lock().unwrap().token_path.clone();
        let token1 = std::fs::read_to_string(&path).unwrap();
        assert!(token1.trim().len() >= 32);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        assert!(brain.token_ok(token1.trim()));
        brain.set_port(Some(47890), None);
        let link = brain.web_value(true)["link"].as_str().unwrap().to_string();
        assert!(link.starts_with("http://127.0.0.1:47890/#t="));
        // Web snapshot never carries the token.
        assert!(brain.web_value(false)["link"].is_null());
        assert!(!brain.snapshot_value().to_string().contains(token1.trim()));
        let rotated = brain.rotate().unwrap();
        assert!(!brain.token_ok(token1.trim()), "old token dead after rotate");
        assert_ne!(rotated["link"].as_str().unwrap(), link);
    }

    #[test]
    fn host_origin_rebinding_rejected() {
        let mut req = Request {
            method: "GET".into(),
            path: "/".into(),
            headers: HashMap::new(),
            body: Vec::new(),
        };
        req.headers.insert("host".into(), "evil.example:47890".into());
        assert!(!host_origin_ok(&req, 47890));
        req.headers.insert("host".into(), "127.0.0.1:47890".into());
        assert!(host_origin_ok(&req, 47890));
        req.headers
            .insert("origin".into(), "http://evil.example".into());
        assert!(!host_origin_ok(&req, 47890));
        req.headers
            .insert("origin".into(), "http://127.0.0.1:47890".into());
        assert!(host_origin_ok(&req, 47890));
        req.headers.insert("host".into(), "127.0.0.1:9999".into());
        assert!(!host_origin_ok(&req, 47890), "wrong port host rejected");
    }

    #[test]
    fn websocket_accept_key_rfc6455() {
        // RFC 6455 example.
        assert_eq!(
            ws_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn http_auth_cookie_and_snapshot() {
        let brain = test_brain("http");
        // Bind an ephemeral port directly for the test.
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        brain.set_port(Some(port), None);
        let brain2 = brain.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if let Ok(stream) = stream {
                    let b = brain2.clone();
                    std::thread::spawn(move || {
                        handle_connection(&b, stream, port)
                    });
                }
            }
        });
        let get = |path: &str, cookie: Option<&str>| -> String {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let mut req = format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
            );
            if let Some(c) = cookie {
                req.push_str(&format!("Cookie: {c}\r\n"));
            }
            req.push_str("\r\n");
            s.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        // No token: login page names the TUI route, no data.
        let page = get("/", None);
        assert!(page.contains("200 OK"));
        assert!(page.contains("TUI menu"));
        assert!(get("/api/snapshot", None).contains("401"));
        // Fragment token -> HttpOnly cookie -> snapshot.
        let token = brain.inner.lock().unwrap().token.clone();
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let body = json!({"token": token}).to_string();
        s.write_all(
            format!(
                "POST /auth HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                 Origin: http://127.0.0.1:{port}\r\n\
                 Content-Type: application/json\r\n\
                 Content-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.contains("HttpOnly"), "{out}");
        assert!(out.contains("SameSite=Strict"));
        let cookie = format!("rtui_web_{port}={token}");
        let snap = get("/api/snapshot", Some(&cookie));
        assert!(snap.contains("200 OK"));
        assert!(snap.contains("\"web\""));
        assert!(!snap.contains(&token), "snapshot must not leak token");
        let dash = get("/", Some(&cookie));
        assert!(dash.contains("Needs you"));
        assert!(dash.contains("Spaces + machines"));
        // Rotate kills the old cookie at once.
        brain.rotate().unwrap();
        assert!(get("/api/snapshot", Some(&cookie)).contains("401"));
    }

    #[test]
    fn port_fallback_next_free() {
        // Occupy the requested port, serve must land on next.
        let blocker = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let taken = blocker.local_addr().unwrap().port();
        if taken >= 65530 {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-web-test-{}-fallback",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let brain = Brain::new(
            "test".into(),
            "0.0.0-test".into(),
            &crate::config::WebSettings {
                enabled: true,
                port: taken,
                static_dir: None,
            },
            dir.join("web-token"),
        )
        .unwrap();
        serve(brain.clone());
        for _ in 0..100 {
            if brain.web_value(false)["port"].as_u64().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let port = brain.web_value(false)["port"].as_u64().unwrap();
        assert!(port > taken as u64, "fallback past busy port: {port} > {taken}");
        drop(blocker);
    }
    #[test]
    fn card_caps_validation_and_source_stamp() {
        let brain = test_brain("cards");
        let ok = brain
            .publish_card(
                &json!({"card": {
                    "id": "deploy", "title": "Deploy?",
                    "status": "needs-you", "body": "ship it",
                    "source": "forged",
                    "actions": ["approve", "decline",
                        {"kind": "choose", "options": ["a", "b"]}],
                }}),
                "agent:test",
            )
            .unwrap();
        assert_eq!(ok["card"]["source"], "agent:test");
        assert_eq!(ok["card"]["action_state"], "pending");
        // Update keeps seq/order, resets action state.
        let seq = ok["card"]["seq"].clone();
        let upd = brain
            .publish_card(
                &json!({"card": {"id": "deploy", "title": "Deploy v2",
                    "status": "working", "actions": ["approve"]}}),
                "agent:test",
            )
            .unwrap();
        assert_eq!(upd["card"]["seq"], seq);
        assert_eq!(brain.snapshot_value()["cards"].as_array().unwrap().len(), 1);
        // Caps + validation named.
        assert!(brain
            .publish_card(
                &json!({"card": {"id": "x", "title": "t",
                    "body": "y".repeat(16 * 1024 + 1)}}),
                "s",
            )
            .unwrap_err()
            .contains("16KiB"));
        assert!(brain
            .publish_card(
                &json!({"card": {"id": "bad id!", "title": "t"}}),
                "s",
            )
            .is_err());
        assert!(brain
            .publish_card(
                &json!({"card": {"id": "x", "title": "t",
                    "status": "bogus"}}),
                "s",
            )
            .is_err());
        assert!(brain
            .publish_card(
                &json!({"card": {"id": "x", "title": "t",
                    "actions": [{"kind": "choose", "options": []}]}}),
                "s",
            )
            .is_err());
        assert!(brain
            .publish_card(
                &json!({"card": {"id": "x", "title": "t",
                    "actions": ["exec"]}}),
                "s",
            )
            .unwrap_err()
            .contains("invalid"));
    }

    #[test]
    fn action_one_click_wait_ack_and_expire() {
        let brain = test_brain("actions");
        brain
            .publish_card(
                &json!({"card": {"id": "q", "title": "Pick",
                    "status": "needs-you",
                    "actions": [{"kind": "choose",
                        "options": ["red", "blue"]}, "decline"]}}),
                "agent:test",
            )
            .unwrap();
        // Undeclared option / action refused.
        assert!(brain
            .click_card_action("q", "choose", Some("green"), "web:test")
            .is_err());
        assert!(brain
            .click_card_action("q", "approve", None, "web:test")
            .unwrap_err()
            .contains("not declared"));
        // Ack before delivery is not fake success.
        assert!(brain.ack_action("q").is_err());
        let clicked = brain
            .click_card_action("q", "choose", Some("blue"), "web:test")
            .unwrap();
        assert_eq!(clicked["state"], "delivered");
        // One click wins.
        assert!(brain
            .click_card_action("q", "decline", None, "web:other")
            .unwrap_err()
            .contains("already answered"));
        let waited = brain
            .wait_action("q", Duration::from_millis(10))
            .unwrap();
        assert_eq!(waited["action"], "choose");
        assert_eq!(waited["option"], "blue");
        assert_eq!(waited["actor"], "web:test");
        let acked = brain.ack_action("q").unwrap();
        assert_eq!(acked["state"], "acked");
        assert_eq!(acked["done"], true);
        // Expired card: click + wait fail named, state failed.
        brain
            .publish_card(
                &json!({"card": {"id": "old", "title": "Old",
                    "actions": ["approve"], "ttl_secs": 1}}),
                "agent:test",
            )
            .unwrap();
        {
            let mut inner = brain.inner.lock().unwrap();
            let card = inner.cards.iter_mut().find(|c| c.id == "old").unwrap();
            card.expires_at = Some(now_unix_secs().saturating_sub(1));
        }
        assert!(brain
            .click_card_action("old", "approve", None, "web:test")
            .unwrap_err()
            .contains("expired"));
        assert!(brain
            .wait_action("old", Duration::from_millis(10))
            .unwrap_err()
            .contains("expired"));
        let snap = brain.snapshot_value();
        let old = snap["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "old")
            .unwrap();
        assert_eq!(old["action_state"], "failed");
        assert_eq!(old["stale"], true);
    }

    #[test]
    fn report_html_caps_and_static_jail() {
        let brain = test_brain("reports");
        assert!(brain
            .publish_report(
                &json!({"report": {"id": "r", "title": "R",
                    "markdown": "x".repeat(256 * 1024 + 1)}}),
                "s",
            )
            .unwrap_err()
            .contains("256KiB"));
        brain
            .publish_report(
                &json!({"report": {"id": "r", "title": "R",
                    "markdown": "# Hi\n\n<script>alert(1)</script>"}}),
                "agent:test",
            )
            .unwrap();
        let (title, source, md) = brain.report_html("r").unwrap();
        let html = markdown_html(&title, &source, &md);
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("<script>alert"));
        assert!(brain
            .publish_html(
                &json!({"page": {"id": "p", "title": "P",
                    "html": "x".repeat(1024 * 1024 + 1)}}),
                "s",
            )
            .unwrap_err()
            .contains("1MiB"));
        // Static jail: symlink escape + .. refused, index served.
        let base = std::env::temp_dir().join(format!(
            "herdr-rtui-web-test-{}-static",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("site");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.html"), "hello static").unwrap();
        std::fs::write(base.join("secret.txt"), "secret").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(base.join("secret.txt"), root.join("link.txt"))
            .unwrap();
        let brain2 = Brain::new(
            "test".into(),
            "0.0.0".into(),
            &crate::config::WebSettings {
                enabled: true,
                port: 47890,
                static_dir: Some(root),
            },
            base.join("web-token"),
        )
        .unwrap();
        let serve = |path: &str| -> String {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let mut client =
                TcpStream::connect(("127.0.0.1", port)).unwrap();
            let (mut server, _) = listener.accept().unwrap();
            serve_static(&brain2, &mut server, path);
            drop(server);
            let mut out = String::new();
            client.read_to_string(&mut out).unwrap();
            out
        };
        assert!(serve("/static/").contains("hello static"));
        assert!(serve("/static/../secret.txt").contains("403"));
        #[cfg(unix)]
        assert!(serve("/static/link.txt").contains("403"));
        assert!(serve("/static/missing.txt").contains("404"));
    }

    #[test]
    fn frontend_register_badge_and_core_ack() {
        let brain = test_brain("frontend");
        brain.set_snapshot(json!({
            "type": "snapshot", "live": true, "source": "hc",
            "machines": [], "spaces": [],
            "panes": [{"address": "t1", "label": "agent",
                "status": "blocked", "space": "s1",
                "machine": "local", "agent": {"kind": "x"}}],
            "mods": [{"name": "clock", "badge": null, "state": []}],
            "handover": null,
        }));
        brain.register_frontend(
            7,
            &json!({"kind": "tui", "name": "tui:1", "focus": "t1",
                "badges": [{"mod": "clock", "text": "3"}]}),
        );
        let snap = brain.snapshot_value();
        assert_eq!(snap["frontends"][0]["name"], "tui:1");
        assert_eq!(snap["mods"][0]["badge"], "3");
        assert_eq!(snap["mods"][0]["live_badge"], true);
        let focus = brain.request_focus("t1", "web:test").unwrap();
        assert_eq!(focus["tui_frontends"], 1);
        assert!(brain.request_focus("nope", "web:test").is_err());
        brain.ack_pane("t1", "web:test").unwrap();
        assert_eq!(
            brain.snapshot_value()["core_acks"]["t1"]["by"],
            "web:test"
        );
        // Ack clears when pane unblocks.
        brain.set_snapshot(json!({
            "type": "snapshot", "live": true, "source": "hc",
            "machines": [], "spaces": [],
            "panes": [{"address": "t1", "label": "agent",
                "status": "working", "space": "s1",
                "machine": "local", "agent": null}],
            "mods": [], "handover": null,
        }));
        assert!(brain.snapshot_value()["core_acks"]
            .as_object()
            .unwrap()
            .is_empty());
        brain.unregister_frontend(7);
        assert!(brain.snapshot_value()["frontends"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn space_pages_slug_grouping_jail_and_token() {
        // Slug rules: last label segment, collapse, fallback.
        assert_eq!(space_slug("~/p/My Project!", "/x/y"), "my-project");
        assert_eq!(space_slug("~/p/herdr-rtui", "/x/herdr-rtui"), "herdr-rtui");
        assert_eq!(space_slug("專案", "/x/proj-a"), "proj-a");
        assert_eq!(space_slug("專案", "/x/專案"), "space");

        let base = std::env::temp_dir().join(format!(
            "herdr-rtui-web-test-{}-space-pages",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let mk = |name: &str, pages: bool| -> PathBuf {
            let dir = base.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            if pages {
                std::fs::create_dir_all(dir.join("pages/sub")).unwrap();
                std::fs::write(
                    dir.join("pages/index.html"),
                    format!("hello {name}"),
                )
                .unwrap();
                std::fs::write(dir.join("pages/sub/flow.html"), "flow")
                    .unwrap();
                std::fs::create_dir_all(dir.join("pages/empty")).unwrap();
            }
            dir
        };
        let a = mk("a", true);
        let b = mk("b", true);
        let c = mk("c", false);
        let d = mk("d", true);
        let e = mk("e", false);
        std::fs::write(base.join("secret.txt"), "secret").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                base.join("secret.txt"),
                a.join("pages/link.txt"),
            )
            .unwrap();
            // pages/ itself symlinked outside: refused/absent.
            std::os::unix::fs::symlink(base.join("a/pages"), e.join("pages"))
                .unwrap();
        }
        let brain = test_brain("space-pages-brain");
        let space = |id: &str, label: &str, machine: &str, dir: &PathBuf| {
            json!({"id": id, "label": label, "machine": machine,
                   "dir": dir.display().to_string(), "panes": 1,
                   "status": null})
        };
        brain.set_snapshot(json!({
            "type": "snapshot", "live": true, "source": "hc",
            "machines": [], "panes": [], "mods": [], "handover": null,
            "spaces": [
                space("s1", "~/p/alpha", "local", &a),
                space("s2", "~/q/alpha", "local", &b),
                space("s3", "~/p/nopages", "local", &c),
                space("s4", "~/p/remote", "other", &d),
                space("s5", "~/p/escaped", "local", &e),
            ],
        }));
        let snap = brain.snapshot_value();
        let pages = snap["static_pages"].as_array().unwrap();
        // Grouped by space, snapshot order, collision suffix,
        // no-pages + remote + symlink-pages spaces absent.
        assert_eq!(pages.len(), 2, "{pages:?}");
        assert_eq!(pages[0]["slug"], "alpha");
        assert_eq!(pages[0]["href"], "/localhost/alpha/");
        assert_eq!(pages[1]["slug"], "alpha-2");
        assert_eq!(pages[1]["href"], "/localhost/alpha-2/");
        let names: Vec<&str> = pages[0]["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["index.html", "sub/flow.html"]);
        assert_eq!(
            pages[0]["pages"][1]["href"],
            "/localhost/alpha/sub/flow.html"
        );
        // No auto-create in the no-pages project.
        assert!(!c.join("pages").exists());

        // Route: token required, index/subpage served,
        // unknown slug named 404, traversal + symlink
        // escape 403, dir without index 404 (no listing).
        let token = brain.inner.lock().unwrap().token.clone();
        let get = |path: &str, cookie: bool| -> String {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let mut client =
                TcpStream::connect(("127.0.0.1", port)).unwrap();
            let (server, _) = listener.accept().unwrap();
            let mut req = format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
            );
            if cookie {
                req.push_str(&format!(
                    "Cookie: rtui_web_{port}={token}\r\n"
                ));
            }
            req.push_str("\r\n");
            client.write_all(req.as_bytes()).unwrap();
            handle_connection(&brain, server, port);
            let mut out = String::new();
            client.read_to_string(&mut out).unwrap();
            out
        };
        let login = get("/localhost/alpha/", false);
        assert!(login.contains("needs its token link"), "{login}");
        assert!(!login.contains("hello a"), "no page leak pre-auth");
        let alpha_page = get("/localhost/alpha/", true);
        assert!(alpha_page.contains("hello a"));
        // Agent widget injected into space pages (#789).
        assert!(alpha_page.contains("/agent.js"), "{alpha_page}");
        // No-pages local space gets the agent front door.
        let front = get("/localhost/nopages/", true);
        assert!(front.contains("200 OK"), "{front}");
        assert!(front.contains("front door"), "{front}");
        assert!(front.contains("/agent.js"));
        assert!(get("/localhost/nopages/other.html", true)
            .contains("404"));
        assert!(get("/localhost/alpha/sub/flow.html", true).contains("flow"));
        assert!(get("/localhost/alpha-2/", true).contains("hello b"));
        let redirect = get("/localhost/alpha", true);
        assert!(redirect.contains("301"), "{redirect}");
        assert!(redirect.contains("Location: /localhost/alpha/"));
        let unknown = get("/localhost/nope/", true);
        assert!(unknown.contains("404"), "{unknown}");
        assert!(unknown.contains("no such space"));
        assert!(
            get("/localhost/alpha/%2e%2e/%2e%2e/secret.txt", true)
                .contains("403")
        );
        assert!(get("/localhost/alpha/../secret.txt", true).contains("403"));
        #[cfg(unix)]
        assert!(get("/localhost/alpha/link.txt", true).contains("403"));
        assert!(get("/localhost/alpha/empty/", true).contains("404"));
        // Dashboard rows are real links, not JS-only.
        let dash = dashboard_html("test");
        assert!(dash.contains("Static pages"));
        assert!(dash.contains("a.href = sp.href"));
        assert!(dash.contains("pa.href = page.href"));
        assert!(dash.contains("el('a', 'row')"));
    }

    #[test]
    fn agent_detail_slug_matching_and_route() {
        let brain = test_brain("agent-detail");
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-web-test-{}-agent-pages",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("pages/index.html"), "pages").unwrap();
        brain.set_snapshot(json!({
            "type": "snapshot", "live": true, "source": "hc",
            "machines": [],
            "spaces": [{
                "id": "local/dir:/proj", "label": "proj",
                "machine": "local", "dir": dir.to_string_lossy(),
                "status": "blocked", "panes": 2,
            }],
            "panes": [
                {"address": "t1", "label": "claude",
                 "status": "blocked", "machine": "local",
                 "space": "local/dir:/proj",
                 "agent": {"kind": "claude", "reach": null}},
                {"address": "t2", "label": "claude",
                 "status": "working", "machine": "local",
                 "space": "local/dir:/proj",
                 "agent": {"kind": "claude", "reach": "reading"}},
                {"address": "t3", "label": "shell",
                 "status": null, "machine": "local",
                 "space": "local/dir:/proj", "agent": null},
            ],
            "mods": [],
            "handover": {"pane": "t2", "owner": "codex", "since": 1},
        }));
        brain.publish_card(&json!({"card": {
            "id": "ask", "title": "Ship it?", "status": "needs-you",
            "pane": "t1", "actions": ["approve", "decline"],
        }}), "agent:test").unwrap();
        brain.publish_card(&json!({"card": {
            "id": "other", "title": "Unmatched", "status": "needs-you",
            "actions": ["approve"],
        }}), "agent:test").unwrap();
        brain.publish_report(&json!({"report": {
            "id": "rep", "title": "Result", "markdown": "done",
            "pane": "t1",
        }}), "agent:test").unwrap();
        // Bad pane ref is a named error, never stored.
        assert!(brain.publish_card(&json!({"card": {
            "id": "bad", "title": "Bad", "pane": "t 1",
        }}), "agent:test").is_err());

        let snap = brain.snapshot_value();
        let agents = snap["agents"].as_array().unwrap();
        assert_eq!(agents.len(), 3);
        assert_eq!(agents[0]["slug"], "claude-t1");
        assert_eq!(agents[0]["href"], "/localhost/agent/claude-t1/");
        assert_eq!(agents[1]["slug"], "claude-t2");
        assert_eq!(agents[2]["status"], "unknown");
        assert_eq!(agents[0]["blocked_reason"], "Ship it?");
        assert_eq!(agents[0]["cards"], json!(["ask"]));
        assert_eq!(agents[0]["reports"], json!(["rep"]));
        assert_eq!(agents[0]["pages_href"], "/localhost/proj/");
        assert!(agents[0]["age_secs"].as_u64().is_some());
        assert_eq!(agents[1]["handover"]["owner"], "codex");
        assert!(agents[0]["handover"].is_null());
        assert_eq!(snap["cards"][0]["pane"], "t1");
        assert_eq!(snap["reports"][0]["pane"], "t1");

        let token = brain.inner.lock().unwrap().token.clone();
        let get = |path: &str, cookie: bool| -> String {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let mut client =
                TcpStream::connect(("127.0.0.1", port)).unwrap();
            let (server, _) = listener.accept().unwrap();
            let mut req = format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
            );
            if cookie {
                req.push_str(&format!(
                    "Cookie: rtui_web_{port}={token}\r\n"
                ));
            }
            req.push_str("\r\n");
            client.write_all(req.as_bytes()).unwrap();
            handle_connection(&brain, server, port);
            let mut out = String::new();
            client.read_to_string(&mut out).unwrap();
            out
        };
        let login = get("/localhost/agent/claude-t1/", false);
        assert!(login.contains("needs its token link"), "{login}");
        let detail = get("/localhost/agent/claude-t1/", true);
        assert!(detail.contains("200 OK"), "{detail}");
        assert!(detail.contains("claude-t1"));
        assert!(detail.contains("blocked reason unknown"));
        assert!(detail.contains("no cards declared for this pane"));
        let redirect = get("/localhost/agent/claude-t1", true);
        assert!(redirect.contains("301"), "{redirect}");
        assert!(redirect
            .contains("Location: /localhost/agent/claude-t1/"));
        let unknown = get("/localhost/agent/nope/", true);
        assert!(unknown.contains("404"), "{unknown}");
        assert!(unknown.contains("no such agent"));
        // Dashboard Needs-you/Now rows link to the detail.
        let dash = dashboard_html("test");
        assert!(dash.contains("agent-link"));
        assert!(dash.contains("link.href = a.href"));
        assert!(dash.contains("r.appendChild(agentLink(p))"));
    }
    #[test]
    fn space_config_editor_pages_apply_and_warnings_787() {
        let base = std::env::temp_dir().join(format!(
            "herdr-rtui-web-test-{}-space-config",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let a = base.join("alpha");
        let b = base.join("beta");
        for dir in [&a, &b] {
            std::fs::create_dir_all(dir.join("pages")).unwrap();
            std::fs::write(dir.join("pages/index.html"), "pages")
                .unwrap();
        }
        std::fs::create_dir_all(b.join("site")).unwrap();
        std::fs::write(b.join("site/index.html"), "renamed").unwrap();
        let brain = test_brain("space-config-brain");
        brain.set_space_defaults(SpaceDefaults {
            stack_default: false,
            stack_source: "settings.json".into(),
            space_colors: [("beta".to_string(), "#123456".to_string())]
                .into_iter()
                .collect(),
            pinned_mods: vec!["clock".into()],
            pinned_source: "settings.json".into(),
            installed_mods: vec!["clock".into(), "files".into()],
        });
        let space = |id: &str, label: &str, dir: &PathBuf| {
            json!({"id": id, "label": label, "machine": "local",
                   "dir": dir.display().to_string(), "panes": 1,
                   "status": null})
        };
        brain.set_snapshot(json!({
            "type": "snapshot", "live": true, "source": "hc",
            "machines": [], "panes": [], "mods": [], "handover": null,
            "spaces": [space("s1", "alpha", &a), space("s2", "beta", &b)],
        }));
        // No file yet: defaults + settings.json badges, no
        // .herdr created by reading.
        let snap = brain.snapshot_value();
        let entries = snap["space_configs"].as_array().unwrap();
        assert_eq!(entries.len(), 2, "{entries:?}");
        assert_eq!(entries[0]["exists"], false);
        assert_eq!(entries[0]["values"]["web.pages"]["source"], "default");
        assert_eq!(
            entries[0]["values"]["stack_default"]["source"],
            "settings.json"
        );
        assert_eq!(entries[1]["values"]["color"]["value"], "#123456");
        assert_eq!(snap["spaces"][1]["color"], "#123456");
        assert!(!a.join(".herdr").exists());
        assert_eq!(snap["static_pages"].as_array().unwrap().len(), 2);

        // Save color + pages off for alpha: file created on
        // first save, applies live, unknown keys preserved.
        brain
            .space_config_write("s1", "color", Some(&json!("#39c5cf")))
            .unwrap();
        assert!(a.join(".herdr/config.json").exists());
        let raw = std::fs::read_to_string(a.join(".herdr/config.json"))
            .unwrap();
        std::fs::write(
            a.join(".herdr/config.json"),
            raw.replace(
                "\"color\": \"#39c5cf\"",
                "\"color\": \"#39c5cf\", \"env\": {\"X\": \"1\"}",
            ),
        )
        .unwrap();
        brain
            .space_config_write("s1", "web.pages", Some(&json!(false)))
            .unwrap();
        let snap = brain.snapshot_value();
        assert_eq!(snap["spaces"][0]["color"], "#39c5cf");
        let pages = snap["static_pages"].as_array().unwrap();
        assert_eq!(pages.len(), 1, "{pages:?}");
        assert_eq!(pages[0]["slug"], "beta");
        // Pages off stops static serving only: the #789
        // agent front door + ask thread stay for alpha.
        assert_eq!(snap["spaces"][0]["slug"], "alpha");
        assert_eq!(snap["spaces"][0]["href"], "/localhost/alpha/");
        assert!(brain.space_thread("alpha").is_ok());
        let entry = &snap["space_configs"][0];
        assert_eq!(entry["values"]["color"]["source"], "this space");
        assert!(
            entry["warnings"][0]
                .as_str()
                .unwrap()
                .contains("\"env\""),
            "{entry:?}"
        );
        // Unknown key survived the daemon write.
        let raw: Value = serde_json::from_str(
            &std::fs::read_to_string(a.join(".herdr/config.json"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(raw["env"]["X"], "1");

        // pages_dir rename for beta serves site/ instead.
        brain
            .space_config_write(
                "s2",
                "web.pages_dir",
                Some(&json!("site")),
            )
            .unwrap();
        let snap = brain.snapshot_value();
        let pages = snap["static_pages"].as_array().unwrap();
        assert_eq!(pages.len(), 1, "{pages:?}");
        assert_eq!(pages[0]["slug"], "beta");
        assert_eq!(pages[0]["pages"][0]["name"], "index.html");
        // Renamed pages_dir keeps the front-door slug.
        assert_eq!(snap["spaces"][1]["href"], "/localhost/beta/");

        // Escape + unknown pinned + unknown space refused.
        assert!(brain
            .space_config_write(
                "s2",
                "web.pages_dir",
                Some(&json!("../outside")),
            )
            .is_err());
        assert!(brain
            .space_config_write(
                "s2",
                "pinned_mods",
                Some(&json!(["nope"])),
            )
            .is_err());
        assert!(brain
            .space_config_write("nope", "color", Some(&json!("#39c5cf")))
            .is_err());

        // Reset removes only that key; pages serve again.
        brain.space_config_write("s1", "web.pages", None).unwrap();
        let snap = brain.snapshot_value();
        assert_eq!(snap["static_pages"].as_array().unwrap().len(), 2);
        assert_eq!(
            snap["space_configs"][0]["values"]["color"]["value"],
            "#39c5cf"
        );

        // Dashboard carries the Config editor (Space tab
        // functional, Global labelled slice 2).
        let dash = dashboard_html("test");
        assert!(dash.contains("Global (slice 2)"));
        assert!(dash.contains("/api/space-config"));
        assert!(dash.contains("renderConfig"));
    }


    #[test]
    fn registered_agent_presence_heartbeat_and_stale() {
        let brain = test_brain("presence");
        // No panes at all: registered row still shows.
        brain.set_snapshot(json!({
            "type": "snapshot", "live": false, "source": "hc",
            "machines": [], "spaces": [], "panes": [],
            "mods": [], "handover": null,
        }));
        let reg = brain.register_agent(&json!({"agent": {
            "id": "sidechat-r", "name": "Mael",
            "topic": "Agent available web -R",
            "status": "working", "space": "alpha",
            "ttl_secs": 60,
        }}), "cli:test").unwrap();
        assert_eq!(reg["agent"]["stale"], false);
        assert!(reg["agent"]["last_seen"].as_u64().unwrap() > 0);
        // Validation named.
        assert!(brain.register_agent(&json!({"agent": {
            "id": "x", "name": "X", "status": "bogus",
        }}), "s").unwrap_err().contains("invalid"));
        assert!(brain.register_agent(&json!({"agent": {
            "id": "x", "name": "X", "ttl_secs": 5,
        }}), "s").unwrap_err().contains("ttl_secs"));
        assert!(brain.register_agent(&json!({"agent": {
            "id": "x", "name": "X", "space": "Not A Slug",
        }}), "s").is_err());
        // Heartbeat unknown id: named, register first.
        assert!(brain.heartbeat_agent(&json!({"agent": {
            "id": "nope",
        }}), "s").unwrap_err().contains("register first"));
        // Card/report attach by agent id + space.
        brain.publish_card(&json!({"card": {
            "id": "pick", "title": "Pick?", "status": "needs-you",
            "agent": "sidechat-r", "space": "alpha",
            "actions": ["approve", "decline"],
        }}), "cli:test").unwrap();
        brain.publish_report(&json!({"report": {
            "id": "notes", "title": "Notes", "markdown": "hi",
            "agent": "sidechat-r", "space": "alpha",
        }}), "cli:test").unwrap();
        let snap = brain.snapshot_value();
        let agents = snap["agents"].as_array().unwrap();
        assert_eq!(agents.len(), 1);
        let row = &agents[0];
        assert_eq!(row["kind"], "registered");
        assert_eq!(row["slug"], "sidechat-r");
        assert_eq!(row["href"], "/localhost/agent/sidechat-r/");
        assert_eq!(row["label"], "Mael");
        assert_eq!(row["topic"], "Agent available web -R");
        assert_eq!(row["status"], "working");
        assert_eq!(row["stale"], false);
        assert_eq!(row["pages_href"], "/localhost/alpha/");
        assert_eq!(row["cards"], json!(["pick"]));
        assert_eq!(row["reports"], json!(["notes"]));
        assert_eq!(snap["cards"][0]["agent"], "sidechat-r");
        assert_eq!(snap["cards"][0]["space"], "alpha");
        assert_eq!(snap["reports"][0]["agent"], "sidechat-r");
        // Heartbeat updates status + last-seen.
        let before = row["last_seen"].as_u64().unwrap();
        {
            let mut inner = brain.inner.lock().unwrap();
            inner.registered_agents[0].last_seen = before - 30;
        }
        let beat = brain.heartbeat_agent(&json!({"agent": {
            "id": "sidechat-r", "status": "needs-you",
        }}), "cli:test").unwrap();
        assert_eq!(beat["agent"]["status"], "needs-you");
        assert!(beat["agent"]["last_seen"].as_u64().unwrap() >= before);
        // Past TTL: stale + last-seen, status never
        // rewritten to done.
        {
            let mut inner = brain.inner.lock().unwrap();
            inner.registered_agents[0].last_seen =
                now_unix_secs().saturating_sub(3600);
        }
        let snap = brain.snapshot_value();
        let row = &snap["agents"][0];
        assert_eq!(row["stale"], true);
        assert_eq!(row["status"], "needs-you");
        assert!(row["age_secs"].as_u64().unwrap() >= 3600);
        // Re-register updates in place, keeps order/seq.
        let seq = row["seq"].clone();
        brain.register_agent(&json!({"agent": {
            "id": "sidechat-r", "name": "Mael",
            "topic": "still here", "status": "done",
        }}), "cli:test").unwrap();
        let snap = brain.snapshot_value();
        assert_eq!(snap["agents"].as_array().unwrap().len(), 1);
        assert_eq!(snap["agents"][0]["status"], "done");
        assert_eq!(snap["agents"][0]["stale"], false);
        assert_eq!(snap["agents"][0]["topic"], "still here");
        let _ = seq;
        // Dashboard/detail know registered rows.
        let dash = dashboard_html("test");
        assert!(dash.contains("registeredRow"));
        assert!(dash.contains("last seen"));
        let detail = agent_detail_html("test", "sidechat-r");
        assert!(detail.contains("sidechat, no pane"));
        assert!(detail.contains("no cards declared for this agent"));
    }

    fn qa_brain(name: &str, panes: Value) -> Arc<Brain> {
        let brain = test_brain(name);
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-web-test-{}-{name}-space",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("pages/index.html"),
            "<html><body>alpha page</body></html>",
        )
        .unwrap();
        brain.set_snapshot(json!({
            "type": "snapshot", "live": true, "source": "hc",
            "machines": [],
            "spaces": [
                {"id": "s-alpha", "label": "~/p/alpha",
                 "machine": "local",
                 "dir": dir.to_string_lossy(), "panes": 1,
                 "status": null},
                {"id": "s-beta", "label": "~/p/beta",
                 "machine": "local", "dir": "/nonexistent-beta",
                 "panes": 0, "status": null},
            ],
            "panes": panes,
            "mods": [], "handover": null,
        }));
        brain
    }

    #[test]
    fn ask_queued_no_agent_busy_expiry_and_answer() {
        // No agent pane: queued honest, named reason.
        let brain = qa_brain("qa-noagent", json!([]));
        let asked = brain
            .ask_space("alpha", "why is the build red?", "web:test")
            .unwrap();
        let q = &asked["question"];
        assert_eq!(q["state"], "queued");
        assert!(q["reason"].as_str().unwrap().contains("no agent"));
        assert!(q["expires_at"].as_u64().unwrap() > q["asked_at"].as_u64().unwrap());
        let qid = q["id"].as_str().unwrap().to_string();
        // Dashboard card for the same question.
        let snap = brain.snapshot_value();
        let card = snap["cards"].as_array().unwrap().iter()
            .find(|c| c["space"] == "alpha").unwrap();
        assert_eq!(card["status"], "working");
        assert!(card["body"].as_str().unwrap().contains("why is the build red?"));
        assert_eq!(snap["spaces"][0]["slug"], "alpha");
        assert_eq!(snap["spaces"][0]["href"], "/localhost/alpha/");
        // Unknown space / empty text named.
        assert!(brain.ask_space("nope", "hi", "web:test").is_err());
        assert!(brain.ask_space("alpha", "  ", "web:test").is_err());
        // Thread shows queued + unavailable honestly.
        let thread = brain.space_thread("alpha").unwrap();
        assert_eq!(thread["agent"]["available"], false);
        assert_eq!(thread["questions"][0]["state"], "queued");
        // Answer wins once; second is named.
        let answered = brain.answer_question(&json!({
            "question": qid, "text": "test X failed",
        }), "agent:test").unwrap();
        assert_eq!(answered["question"]["state"], "answered");
        assert!(brain.answer_question(&json!({
            "question": qid, "text": "again",
        }), "agent:test").unwrap_err().contains("already answered"));
        assert!(brain.answer_question(&json!({
            "question": "q-nope", "text": "x",
        }), "agent:test").unwrap_err().contains("unknown question"));
        let thread = brain.space_thread("alpha").unwrap();
        assert_eq!(thread["questions"][0]["answer"], "test X failed");
        let snap = brain.snapshot_value();
        let card = snap["cards"].as_array().unwrap().iter()
            .find(|c| c["space"] == "alpha").unwrap();
        assert_eq!(card["status"], "done");
        assert!(card["body"].as_str().unwrap().contains("A: test X failed"));

        // Busy master: queued with busy reason.
        let brain = qa_brain("qa-busy", json!([
            {"address": "t1", "label": "claude", "status": "working",
             "machine": "local", "space": "s-alpha",
             "agent": {"kind": "claude", "reach": null}},
        ]));
        let asked = brain.ask_space("alpha", "status?", "web:test").unwrap();
        assert_eq!(asked["question"]["state"], "queued");
        assert!(asked["question"]["reason"].as_str().unwrap()
            .contains("agent busy (working)"));
        let thread = brain.space_thread("alpha").unwrap();
        assert_eq!(thread["agent"]["available"], false);
        assert!(thread["agent"]["reason"].as_str().unwrap()
            .contains("busy"));
        // Expiry: queued past expiry -> expired, card
        // error, answer refused named.
        let qid = asked["question"]["id"].as_str().unwrap().to_string();
        {
            let mut inner = brain.inner.lock().unwrap();
            let q = inner.questions.iter_mut()
                .find(|q| q.id == qid).unwrap();
            q.expires_at = now_unix_secs().saturating_sub(1);
            q.last_try = 0;
        }
        brain.try_deliver_queued();
        let thread = brain.space_thread("alpha").unwrap();
        assert_eq!(thread["questions"][0]["state"], "expired");
        assert!(brain.answer_question(&json!({
            "question": qid, "text": "late",
        }), "agent:test").unwrap_err().contains("expired"));
        let snap = brain.snapshot_value();
        let card = snap["cards"].as_array().unwrap().iter()
            .find(|c| c["space"] == "alpha").unwrap();
        assert_eq!(card["status"], "error");
    }

    #[cfg(unix)]
    #[test]
    fn ask_delivered_to_idle_master_via_hc_socket() {
        use std::os::unix::net::UnixListener;
        let brain = qa_brain("qa-deliver", json!([
            {"address": "t1", "label": "claude", "status": "idle",
             "machine": "local", "space": "s-alpha",
             "agent": {"kind": "claude", "reach": null}},
            {"address": "t2", "label": "shell", "status": "idle",
             "machine": "local", "space": "s-alpha", "agent": null},
        ]));
        // Fake hc socket: capture the RPC line, reply ok.
        let sock_path = std::env::temp_dir().join(format!(
            "herdr-rtui-web-test-{}-hc.sock",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&sock_path);
        let listener = UnixListener::bind(&sock_path).unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
                let _ = stream.write_all(b"{\"id\":1,\"result\":{}}\n");
            }
        });
        brain.set_hc_socket(Some(sock_path.clone()));
        let asked = brain
            .ask_space("alpha", "why red?", "web:test")
            .unwrap();
        assert_eq!(asked["question"]["state"], "delivered",
            "{asked}");
        assert_eq!(asked["question"]["pane"], "t1");
        let rpc = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(rpc.contains("terminal.send"), "{rpc}");
        assert!(rpc.contains("[ask · web ·"), "{rpc}");
        assert!(rpc.contains("why red?"), "{rpc}");
        assert!(rpc.contains("agent-answer"), "{rpc}");
        let _ = std::fs::remove_file(&sock_path);
        // Thread: available master + delivered question.
        let thread = brain.space_thread("beta").unwrap();
        assert_eq!(thread["agent"]["available"], false);
        let thread = brain.space_thread("alpha").unwrap();
        assert_eq!(thread["agent"]["available"], true);
        assert_eq!(thread["questions"][0]["state"], "delivered");
    }

    #[test]
    fn agent_js_thread_ask_http_and_sandbox_no_inject() {
        let brain = qa_brain("qa-http", json!([]));
        brain.register_agent(&json!({"agent": {
            "id": "sidechat-r", "name": "Mael", "topic": "review",
            "status": "working", "space": "alpha",
        }}), "cli:test").unwrap();
        brain.publish_card(&json!({"card": {
            "id": "ship", "title": "Ship?", "status": "needs-you",
            "space": "alpha", "actions": ["approve", "decline"],
        }}), "cli:test").unwrap();
        brain.publish_html(&json!({"page": {
            "id": "pub", "title": "Pub",
            "html": "<html><body>published</body></html>",
        }}), "cli:test").unwrap();
        let token = brain.inner.lock().unwrap().token.clone();
        let req = |method: &str, path: &str, body: Option<&str>,
                   cookie: bool| -> String {
            let listener = TcpListener::bind(( "127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let mut client =
                TcpStream::connect(("127.0.0.1", port)).unwrap();
            let (server, _) = listener.accept().unwrap();
            let mut text = format!(
                "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                 Origin: http://127.0.0.1:{port}\r\n"
            );
            if cookie {
                text.push_str(&format!(
                    "Cookie: rtui_web_{port}={token}\r\n"
                ));
            }
            if let Some(body) = body {
                text.push_str(&format!(
                    "Content-Type: application/json\r\n\
                     Content-Length: {}\r\n",
                    body.len()
                ));
            }
            text.push_str("\r\n");
            if let Some(body) = body {
                text.push_str(body);
            }
            client.write_all(text.as_bytes()).unwrap();
            handle_connection(&brain, server, port);
            let mut out = String::new();
            client.read_to_string(&mut out).unwrap();
            out
        };
        // Widget: token required, then served.
        assert!(req("GET", "/agent.js", None, false).contains("401"));
        let js = req("GET", "/agent.js", None, true);
        assert!(js.contains("200 OK"), "{js}");
        assert!(js.contains("__rtuiAgentWidget"));
        assert!(js.contains("/api/space/"));
        // Thread: registered agent + declared card listed.
        assert!(req("GET", "/api/space/alpha/thread", None, false)
            .contains("401"));
        let thread = req("GET", "/api/space/alpha/thread", None, true);
        assert!(thread.contains("\"available\":false"), "{thread}");
        assert!(thread.contains("sidechat-r"), "{thread}");
        assert!(thread.contains("\"ship\""), "{thread}");
        assert!(req("GET", "/api/space/nope/thread", None, true)
            .contains("404"));
        // Ask over HTTP queues honestly (no agent pane).
        let asked = req(
            "POST",
            "/api/space/alpha/ask",
            Some("{\"text\":\"hello agent\"}"),
            true,
        );
        assert!(asked.contains("\"state\":\"queued\""), "{asked}");
        assert!(req("POST", "/api/space/alpha/ask",
            Some("{}"), true).contains("400"));
        assert!(req("POST", "/api/space/alpha/ask",
            Some("{\"text\":\"x\"}"), false).contains("401"));
        // Space page injected; sandboxed published HTML
        // stays read-only, no widget.
        let page = req("GET", "/localhost/alpha/", None, true);
        assert!(page.contains("alpha page"), "{page}");
        assert!(page.contains("/agent.js"), "{page}");
        let published = req("GET", "/html/pub", None, true);
        assert!(published.contains("published"), "{published}");
        assert!(!published.contains("/agent.js"), "{published}");
        assert!(published.contains("sandbox"), "{published}");
        // No-pages space front door over HTTP.
        let front = req("GET", "/localhost/beta/", None, true);
        assert!(front.contains("front door"), "{front}");
    }

    #[test]
    fn plan_items_publish_replace_stale_and_action_round_trip() {
        let brain = test_brain("plan");
        let reply = brain
            .publish_plan_items(
                &json!({"ttl_secs": 3600, "items": [
                    {"id": "gh-1", "title": "Fix restart", "column": "needs-you",
                     "space": "proj", "provider": "github",
                     "url": "https://example.com/issues/1",
                     "labels": ["ready-to-review"],
                     "actions": [{"kind": "open", "label": "open",
                                  "url": "https://example.com/issues/1"},
                                 {"kind": "refresh", "label": "refresh"}]},
                    {"id": "gh-2", "title": "Later", "column": "next",
                     "space": "proj", "provider": "github"},
                ]}),
                "mod:example-plan",
            )
            .unwrap();
        assert_eq!(reply["count"], 2);
        assert_eq!(reply["needs_you"], 1);
        let snap = brain.snapshot_value();
        assert_eq!(snap["plan_items"].as_array().unwrap().len(), 2);
        assert_eq!(snap["plan_items"][0]["source"], "mod:example-plan");
        assert_eq!(snap["plan_items"][0]["column"], "needs-you");
        assert_eq!(snap["plan_items"][0]["stale"], false);
        assert_eq!(snap["plan_sources"][0]["source"], "mod:example-plan");
        assert_eq!(snap["plan_sources"][0]["stale"], false);
        // Click refresh: one click wins, wait + ack round-trip.
        let clicked = brain
            .click_card_action("gh-1", "refresh", None, "web:test")
            .unwrap();
        assert_eq!(clicked["state"], "delivered");
        let err = brain
            .click_card_action("gh-1", "refresh", None, "web:test")
            .unwrap_err();
        assert!(err.contains("already answered"), "{err}");
        // Republish while delivered preserves the click;
        // absent item gh-2 is removed (replace-by-source).
        brain
            .publish_plan_items(
                &json!({"ttl_secs": 3600, "items": [
                    {"id": "gh-1", "title": "Fix restart v2",
                     "column": "needs-you",
                     "actions": [{"kind": "refresh"}]},
                ]}),
                "mod:example-plan",
            )
            .unwrap();
        let snap = brain.snapshot_value();
        assert_eq!(snap["plan_items"].as_array().unwrap().len(), 1);
        assert_eq!(snap["plan_items"][0]["title"], "Fix restart v2");
        assert_eq!(snap["plan_items"][0]["action_state"], "delivered");
        let action = brain
            .wait_action("gh-1", Duration::from_millis(10))
            .unwrap();
        assert_eq!(action["action"], "refresh");
        brain.ack_action("gh-1").unwrap();
        // After ack, republish resets for the next cycle.
        brain
            .publish_plan_items(
                &json!({"ttl_secs": 1, "items": [
                    {"id": "gh-1", "title": "Fix restart v2",
                     "column": "needs-you",
                     "actions": [{"kind": "refresh"}]},
                ]}),
                "mod:example-plan",
            )
            .unwrap();
        assert_eq!(
            brain.snapshot_value()["plan_items"][0]["action_state"],
            "pending"
        );
        // Expired batch: stale named, click named failed.
        {
            let mut inner = brain.inner.lock().unwrap();
            for card in inner.cards.iter_mut() {
                card.expires_at = Some(now_unix_secs().saturating_sub(1));
            }
        }
        let snap = brain.snapshot_value();
        assert_eq!(snap["plan_items"][0]["stale"], true);
        let err = brain
            .click_card_action("gh-1", "refresh", None, "web:test")
            .unwrap_err();
        assert!(err.contains("expired"), "{err}");
        // Validation: bad column / url / duplicate / takeover.
        assert!(brain
            .publish_plan_items(
                &json!({"items": [{"id": "x", "title": "t", "column": "bogus"}]}),
                "mod:example-plan",
            )
            .is_err());
        assert!(brain
            .publish_plan_items(
                &json!({"items": [{"id": "x", "title": "t",
                                   "url": "javascript:alert(1)"}]}),
                "mod:example-plan",
            )
            .is_err());
        assert!(brain
            .publish_plan_items(
                &json!({"items": [{"id": "gh-1", "title": "t"}]}),
                "mod:other",
            )
            .unwrap_err()
            .contains("already owned"));
        // Plan page renders columns + filters, dashboard links it.
        let page = plan_html("test");
        assert!(page.contains("Needs you"));
        assert!(page.contains("f-provider"));
        assert!(page.contains("stale — publisher not running?"));
        assert!(dashboard_html("test").contains("href=\"/plan\""));
    }
}
