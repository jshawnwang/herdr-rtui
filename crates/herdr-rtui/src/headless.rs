//! Read-only headless protocol, slice 1 (refs #617).
//!
//! `herdr-rtui --headless` serves frontends (a future VS Code
//! extension first) over an owner-only (`0600`) Unix socket,
//! one JSON object per line. Slice 1 is read-only by design:
//! `hello` + full `snapshot` + pushed `snapshot.invalidated`
//! / `notify` events. No commands, no ask/send, no HANDOVER
//! ownership yet — those are later slices, and an unknown
//! verb is an error, never silently ignored. The TUI is not
//! a protocol client; it keeps its direct hc path.
//!
//! Honesty rules, same as the rest of rtui: data comes from
//! a real hc snapshot (`hc::snapshot_with`), never demo
//! data. When no hc answers the server keeps serving with
//! `live:false` and empty machines/spaces/panes, and picks
//! hc up when it appears (slow poll + the hc events feed).
//! Headless never auto-launches hc. Remote access is not
//! this socket exposed: same-machine only. Windows has no
//! transport yet (named pipe later, UNVERIFIED).

use crate::hc;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

/// Wire protocol version spoken by this build.
pub const PROTOCOL_VERSION: u64 = 1;
/// One request line cap; overlong closes that client only.
#[cfg_attr(not(unix), allow(dead_code))]
const LINE_LIMIT: usize = 1024 * 1024;

pub struct HeadlessOpts {
    /// Explicit `--headless-socket` path; None = default
    /// per-session path (see `default_socket_path`).
    pub socket: Option<PathBuf>,
    /// hc socket override (`--socket` / config), if any.
    pub hc_socket: Option<PathBuf>,
    /// hc session (`--session` / config / $HC_SESSION).
    pub session: Option<String>,
    pub known_agents: Vec<String>,
}

/// One live reach lease into a pane (refs #592): who is
/// reading / co-working there. Actor is the reaching
/// pane's address when hc reports it, else unknown.
#[derive(Debug, Clone, PartialEq)]
pub struct ReachInfo {
    pub actor: Option<String>,
    pub write: bool,
}

/// Effective session name for socket naming: explicit
/// override, else $HC_SESSION, else `default` (same order
/// as hc discovery).
fn effective_session(session_override: Option<&str>) -> String {
    session_override
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            std::env::var("HC_SESSION")
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "default".into())
        })
}

/// Default headless socket: `$XDG_RUNTIME_DIR/herdr-rtui/
/// <session>.sock`, else `${XDG_STATE_HOME:-~/.local/state}/
/// herdr-rtui/<session>.sock`. The session name becomes a
/// path component, so it is allowlisted exactly like hc
/// session names; an invalid name is a clear error, never
/// a path escape.
pub fn default_socket_path(session_override: Option<&str>) -> Result<PathBuf, String> {
    let session = effective_session(session_override);
    if !hc::valid_session_name(&session) {
        return Err(format!(
            "headless: session name {session:?} rejected \
             (allowed: [A-Za-z0-9][A-Za-z0-9._-]*, max 64)"
        ));
    }
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
    {
        return Ok(PathBuf::from(dir)
            .join("herdr-rtui")
            .join(format!("{session}.sock")));
    }
    let state = match std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
    {
        Some(dir) => PathBuf::from(dir),
        None => {
            let home = std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .ok_or("headless: no XDG_RUNTIME_DIR, XDG_STATE_HOME or HOME for the socket path; pass --headless-socket")?;
            PathBuf::from(home).join(".local").join("state")
        }
    };
    Ok(state.join("herdr-rtui").join(format!("{session}.sock")))
}

/// Stable space id for the wire: machine + identity kind +
/// identity (repo common dir / exact dir / legacy name),
/// so two same-label spaces never collide and a frontend
/// can key rows by it across snapshots.
fn space_wire_id(id: &crate::SpaceId) -> String {
    let kind = match id.kind() {
        2 => "repo",
        1 => "dir",
        _ => "name",
    };
    format!("{}/{kind}:{}", id.machine, id.identity())
}

/// Build the full snapshot object (without request `id`)
/// from an hc snapshot. Pure: unit-testable from a fixture.
/// A non-live snapshot yields empty arrays — demo terminals
/// are never dressed up as real panes.
pub fn snapshot_value(
    snap: &hc::Snapshot,
    reaches: &HashMap<String, ReachInfo>,
) -> Value {
    if !snap.live {
        return json!({
            "type": "snapshot",
            "version": PROTOCOL_VERSION,
            "live": false,
            "source": "hc not connected (headless does not auto-launch hc)",
            "diagnostic": snap.diagnostic,
            "machines": [],
            "spaces": [],
            "panes": [],
            "handover": Value::Null,
        });
    }
    let machines: Vec<Value> = crate::machine_nodes(snap)
        .iter()
        .map(|node| {
            let state = match node.state {
                crate::MachineState::Connected => "connected",
                crate::MachineState::Unreachable => "unreachable",
                crate::MachineState::Local => "local",
                crate::MachineState::Unknown => "unknown",
            };
            json!({
                "id": node.id,
                "label": node.label,
                "status": state,
                "pane_status": node.status,
                "panes": node.terminals,
                "agents": node.agents,
            })
        })
        .collect();
    // Spaces derived exactly like the TUI (machine + repo /
    // exact dir / legacy name), first-seen order, no
    // synthetic empty space: no panes means no spaces.
    let mut spaces: Vec<Value> = Vec::new();
    let mut space_pos: HashMap<String, usize> = HashMap::new();
    let mut panes: Vec<Value> = Vec::new();
    for t in &snap.terminals {
        let sid = crate::terminal_space_id(snap, t);
        let wire = space_wire_id(&sid);
        let pos = match space_pos.get(&wire) {
            Some(&i) => i,
            None => {
                spaces.push(json!({
                    "id": wire,
                    "label": sid.name,
                    "machine": sid.machine,
                    "dir": sid.dir,
                    "status": Value::Null,
                    "panes": 0,
                }));
                space_pos.insert(wire.clone(), spaces.len() - 1);
                spaces.len() - 1
            }
        };
        let count = spaces[pos]["panes"].as_u64().unwrap_or(0) + 1;
        spaces[pos]["panes"] = json!(count);
        if crate::status_rank(t.status.as_deref())
            > crate::status_rank(spaces[pos]["status"].as_str())
        {
            spaces[pos]["status"] = json!(t.status);
        }
        // Agent: kind only when detection actually knows
        // one; reach only when hc reported a live lease
        // into this pane. Never guessed.
        let kind = t.agent_name.clone().or_else(|| {
            crate::ask_is_agent(t).then(|| crate::ask_agent_label(t))
        });
        let reach = reaches.get(&t.address);
        let agent = if kind.is_some() || reach.is_some() {
            json!({
                "kind": kind,
                "reach": reach.map(|r| {
                    if r.write { "co-working" } else { "reading" }
                }),
                "reach_actor": reach.and_then(|r| r.actor.clone()),
            })
        } else {
            Value::Null
        };
        panes.push(json!({
            "address": t.address,
            "label": t.name_override.clone()
                .unwrap_or_else(|| crate::pane_title_name(t).to_string()),
            "cwd": t.root_cwd.clone().or_else(|| t.cwd.clone()),
            "status": t.status,
            "machine": crate::terminal_machine_id(snap, t),
            "space": wire,
            "agent": agent,
        }));
    }
    json!({
        "type": "snapshot",
        "version": PROTOCOL_VERSION,
        "live": true,
        "source": snap.source,
        "machines": machines,
        "spaces": spaces,
        "panes": panes,
        // Slice 1: no frontend owns typing yet, so there
        // is no handover owner to report. Honest null,
        // not an invented owner.
        "handover": Value::Null,
    })
}

/// Pane statuses by address, for notify transition checks.
fn pane_statuses(snap: &Value) -> HashMap<String, (Option<String>, String)> {
    let mut out = HashMap::new();
    if let Some(panes) = snap.get("panes").and_then(Value::as_array) {
        for p in panes {
            if let Some(addr) = p.get("address").and_then(Value::as_str) {
                out.insert(
                    addr.to_string(),
                    (
                        p.get("status")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        p.get("label")
                            .and_then(Value::as_str)
                            .unwrap_or(addr)
                            .to_string(),
                    ),
                );
            }
        }
    }
    out
}

/// Notify events for panes that transitioned into
/// `blocked` (the needs-you status the TUI already
/// treats as notify-worthy). Already-blocked at first
/// snapshot is state, not a transition: the caller
/// passes the previous map, and startup passes itself.
pub fn notify_events(
    prev: &HashMap<String, (Option<String>, String)>,
    next: &Value,
) -> Vec<Value> {
    let mut out = Vec::new();
    for (addr, (status, label)) in pane_statuses(next) {
        let was = prev.get(&addr).and_then(|(s, _)| s.as_deref());
        if status.as_deref() == Some("blocked") && was != Some("blocked") {
            out.push(json!({
                "type": "event",
                "event": "notify",
                "pane": addr,
                "status": "blocked",
                "label": label,
            }));
        }
    }
    out.sort_by(|a, b| {
        a["pane"].as_str().cmp(&b["pane"].as_str())
    });
    out
}

/// Answer one request line. `snapshot` is the current
/// full snapshot object. Unknown fields are ignored
/// everywhere; an unknown verb (including slice-2 verbs
/// like `ask`/`send`) is an error naming the verb;
/// malformed JSON is an error and the connection stays
/// open (the caller keeps reading).
pub fn handle_line(line: &str, snapshot: &Value) -> Value {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => {
            return json!({
                "id": Value::Null,
                "type": "error",
                "error": format!("malformed JSON: {e}"),
            });
        }
    };
    let id = v.get("id").cloned().unwrap_or(Value::Null);
    match v.get("type").and_then(Value::as_str) {
        Some("hello") => {
            if let Some(ver) = v.get("version") {
                if ver.as_u64() != Some(PROTOCOL_VERSION) {
                    return json!({
                        "id": id,
                        "type": "error",
                        "error": format!(
                            "unsupported protocol version: {ver} \
                             (server speaks {PROTOCOL_VERSION})"
                        ),
                    });
                }
            }
            json!({
                "id": id,
                "type": "hello",
                "version": PROTOCOL_VERSION,
                "capabilities": ["snapshot", "events", "notify"],
                "read_only": true,
            })
        }
        Some("snapshot") => {
            let mut out = snapshot.clone();
            out["id"] = id;
            out
        }
        Some(other) => json!({
            "id": id,
            "type": "error",
            "error": format!("unknown verb: {other}"),
        }),
        None => json!({
            "id": id,
            "type": "error",
            "error": "unknown verb: (missing type)",
        }),
    }
}

/// Serve until Ctrl-C / SIGTERM. Non-Unix has no
/// transport yet: a clear error, never a fake server.
#[cfg(not(unix))]
pub fn run(_opts: HeadlessOpts) -> Result<(), String> {
    Err("headless: Unix-socket transport only in slice 1; \
         Windows named pipe is later (UNVERIFIED)"
        .into())
}

#[cfg(unix)]
pub fn run(opts: HeadlessOpts) -> Result<(), String> {
    unix::run(opts)
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::io::{BufReader, Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// Set by the SIGINT/SIGTERM handler; the accept loop
    /// polls it and cleans the socket file up on the way
    /// out. No new dependency for two signals.
    static STOP: AtomicBool = AtomicBool::new(false);

    extern "C" fn on_signal(_sig: i32) {
        STOP.store(true, Ordering::SeqCst);
    }

    struct Shared {
        snapshot: Value,
        serialized: String,
        statuses: HashMap<String, (Option<String>, String)>,
        reaches: HashMap<String, ReachInfo>,
        clients: HashMap<u64, Arc<Mutex<UnixStream>>>,
    }

    type SharedState = Arc<Mutex<Shared>>;

    /// Bind the socket: create the parent dir, refuse to
    /// steal a live socket (probe connect), remove only a
    /// stale one, chmod 0600 (owner-only: the snapshot
    /// names panes, dirs and agents).
    fn bind_socket(path: &PathBuf) -> Result<UnixListener, String> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!("headless: create {}: {e}", parent.display())
            })?;
        }
        // Bind first; only on AddrInUse probe whether the
        // existing socket is live (refuse) or stale
        // (remove + rebind). Probing first would race two
        // simultaneous starters into stealing each other.
        let listener = match UnixListener::bind(path) {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                if UnixStream::connect(path).is_ok() {
                    return Err(format!(
                        "headless: {} is already served by a live \
                         headless herdr-rtui; refusing to steal it",
                        path.display()
                    ));
                }
                std::fs::remove_file(path).map_err(|e| {
                    format!(
                        "headless: remove stale {}: {e}",
                        path.display()
                    )
                })?;
                UnixListener::bind(path).map_err(|e| {
                    format!("headless: bind {}: {e}", path.display())
                })?
            }
            Err(e) => {
                return Err(format!(
                    "headless: bind {}: {e}",
                    path.display()
                ));
            }
        };
        std::fs::set_permissions(
            path,
            std::fs::Permissions::from_mode(0o600),
        )
        .map_err(|e| format!("headless: chmod 0600 {}: {e}", path.display()))?;
        Ok(listener)
    }

    fn broadcast(shared: &SharedState, line: &str) {
        let clients: Vec<(u64, Arc<Mutex<UnixStream>>)> = {
            let guard = shared.lock().unwrap();
            guard
                .clients
                .iter()
                .map(|(id, w)| (*id, w.clone()))
                .collect()
        };
        // Write outside the shared lock; a dead or slow
        // client (2 s write timeout) is dropped and never
        // blocks the others or the refresh loop.
        let mut dead = Vec::new();
        for (id, writer) in clients {
            let ok = writer
                .lock()
                .map(|mut w| {
                    w.write_all(line.as_bytes())
                        .and_then(|_| w.write_all(b"\n"))
                        .is_ok()
                })
                .unwrap_or(false);
            if !ok {
                dead.push(id);
            }
        }
        if !dead.is_empty() {
            let mut guard = shared.lock().unwrap();
            for id in dead {
                guard.clients.remove(&id);
            }
        }
    }

    /// Re-snapshot from real hc and broadcast what
    /// changed: `notify` for blocked transitions first,
    /// then one `snapshot.invalidated` when the
    /// serialized snapshot actually changed (no fragile
    /// diff protocol in v1; frontends re-request).
    /// Returns the hc socket that answered, if any.
    fn refresh(
        shared: &SharedState,
        opts: &HeadlessOpts,
        first: bool,
    ) -> Option<PathBuf> {
        let mut snap = hc::snapshot_with(
            false,
            opts.hc_socket.as_deref(),
            opts.session.as_deref(),
        );
        crate::enrich_agent_detection(&mut snap, &opts.known_agents);
        let socket = snap.socket.clone();
        let (changed, notifies) = {
            let mut guard = shared.lock().unwrap();
            if !snap.live {
                guard.reaches.clear();
            }
            let value = snapshot_value(&snap, &guard.reaches);
            let serialized = value.to_string();
            let changed = serialized != guard.serialized;
            let notifies = if first {
                Vec::new()
            } else {
                notify_events(&guard.statuses, &value)
            };
            guard.statuses = pane_statuses(&value);
            guard.snapshot = value;
            guard.serialized = serialized;
            (changed, notifies)
        };
        for n in notifies {
            broadcast(shared, &n.to_string());
        }
        if changed && !first {
            broadcast(
                shared,
                &json!({"type": "event", "event": "snapshot.invalidated"})
                    .to_string(),
            );
        }
        socket
    }

    /// Refresh loop: hc events feed when a socket is
    /// known (coalesced), plus a ~2 s poll so hc
    /// appearing/disappearing is picked up either way.
    fn refresh_loop(shared: SharedState, opts: HeadlessOpts) {
        let (tx, rx) = std::sync::mpsc::channel::<hc::LiveEvent>();
        let mut events_stop: Option<Arc<AtomicBool>> = None;
        let mut events_socket: Option<PathBuf> = None;
        // run() already did the first (notify-suppressed)
        // refresh before announcing the socket.
        let mut first = false;
        loop {
            if STOP.load(Ordering::SeqCst) {
                break;
            }
            let socket = refresh(&shared, &opts, first);
            first = false;
            if socket != events_socket {
                if let Some(stop) = events_stop.take() {
                    stop.store(true, Ordering::SeqCst);
                }
                events_socket = socket.clone();
                if let Some(path) = socket {
                    let stop = Arc::new(AtomicBool::new(false));
                    hc::spawn_events(path, tx.clone(), stop.clone());
                    events_stop = Some(stop);
                }
            }
            // Wait for an hc event or the poll tick.
            match rx.recv_timeout(Duration::from_secs(2)) {
                Ok(ev) => {
                    apply_event(&shared, ev);
                    // Coalesce bursts into one re-snapshot.
                    while let Ok(ev) =
                        rx.recv_timeout(Duration::from_millis(50))
                    {
                        apply_event(&shared, ev);
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    std::thread::sleep(Duration::from_secs(2));
                }
            }
        }
        if let Some(stop) = events_stop {
            stop.store(true, Ordering::SeqCst);
        }
    }

    fn apply_event(shared: &SharedState, ev: hc::LiveEvent) {
        match ev {
            hc::LiveEvent::Reach { actor, target, write, start } => {
                let mut guard = shared.lock().unwrap();
                if start {
                    // Co-working wins over reading when
                    // several leases target one pane.
                    let entry = guard
                        .reaches
                        .entry(target)
                        .or_insert(ReachInfo { actor: actor.clone(), write });
                    if write || !entry.write {
                        entry.actor = actor;
                        entry.write = write;
                    }
                } else {
                    guard.reaches.remove(&target);
                }
            }
            hc::LiveEvent::Subscribed | hc::LiveEvent::Disconnected(_) => {
                // Leases from a dead feed are stale.
                shared.lock().unwrap().reaches.clear();
            }
            hc::LiveEvent::Changed(_) => {}
        }
    }

    fn serve_client(
        shared: SharedState,
        id: u64,
        stream: UnixStream,
        writer: Arc<Mutex<UnixStream>>,
    ) {
        let mut reader = BufReader::new(stream);
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 8192];
        'outer: loop {
            // Read one bounded line, keeping partials.
            let line = loop {
                if let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                    let raw: Vec<u8> = buf.drain(..=pos).collect();
                    break String::from_utf8_lossy(&raw).into_owned();
                }
                if buf.len() > LINE_LIMIT {
                    let err = json!({
                        "id": Value::Null,
                        "type": "error",
                        "error": "line too long; closing this connection",
                    });
                    if let Ok(mut w) = writer.lock() {
                        let _ = w.write_all(err.to_string().as_bytes());
                        let _ = w.write_all(b"\n");
                    }
                    break 'outer;
                }
                match reader.read(&mut chunk) {
                    Ok(0) => break 'outer, // client went away
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    Err(_) => break 'outer,
                }
            };
            if line.trim().is_empty() {
                continue;
            }
            let snapshot = shared.lock().unwrap().snapshot.clone();
            let reply = handle_line(line.trim(), &snapshot);
            let ok = writer
                .lock()
                .map(|mut w| {
                    w.write_all(reply.to_string().as_bytes())
                        .and_then(|_| w.write_all(b"\n"))
                        .is_ok()
                })
                .unwrap_or(false);
            if !ok {
                break;
            }
        }
        shared.lock().unwrap().clients.remove(&id);
    }

    pub fn run(opts: HeadlessOpts) -> Result<(), String> {
        let path = match &opts.socket {
            Some(p) => p.clone(),
            None => default_socket_path(opts.session.as_deref())?,
        };
        let listener = bind_socket(&path)?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("headless: listener nonblocking: {e}"))?;
        unsafe {
            libc::signal(libc::SIGINT, on_signal as *const () as usize);
            libc::signal(libc::SIGTERM, on_signal as *const () as usize);
        }
        let shared: SharedState = Arc::new(Mutex::new(Shared {
            snapshot: snapshot_value(
                &hc::Snapshot {
                    source: String::new(),
                    live: false,
                    terminals: Vec::new(),
                    machines: Vec::new(),
                    socket: None,
                    diagnostic: vec!["starting".into()],
                    hc_missing: true,
                    stale: false,
                },
                &HashMap::new(),
            ),
            serialized: String::new(),
            statuses: HashMap::new(),
            reaches: HashMap::new(),
            clients: HashMap::new(),
        }));
        // First snapshot before announcing, so the first
        // client already sees real state (or honest
        // live:false), never a placeholder.
        refresh(&shared, &opts, true);
        println!(
            "herdr-rtui headless: protocol v{PROTOCOL_VERSION} \
             read-only, socket {}",
            path.display()
        );
        let _ = std::io::stdout().flush();
        let refresh_opts = HeadlessOpts {
            socket: opts.socket.clone(),
            hc_socket: opts.hc_socket.clone(),
            session: opts.session.clone(),
            known_agents: opts.known_agents.clone(),
        };
        let shared2 = shared.clone();
        let refresher =
            std::thread::spawn(move || refresh_loop(shared2, refresh_opts));
        let next_id = AtomicU64::new(1);
        let mut result = Ok(());
        loop {
            if STOP.load(Ordering::SeqCst) {
                break;
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream
                        .set_write_timeout(Some(Duration::from_secs(2)));
                    let writer = match stream.try_clone() {
                        Ok(w) => Arc::new(Mutex::new(w)),
                        Err(_) => continue,
                    };
                    let id = next_id.fetch_add(1, Ordering::SeqCst);
                    shared
                        .lock()
                        .unwrap()
                        .clients
                        .insert(id, writer.clone());
                    let shared3 = shared.clone();
                    std::thread::spawn(move || {
                        serve_client(shared3, id, stream, writer)
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    result = Err(format!("headless: accept: {e}"));
                    break;
                }
            }
        }
        STOP.store(true, Ordering::SeqCst);
        let _ = refresher.join();
        // Clean up our socket file; a successor may bind
        // the same path immediately.
        let _ = std::fs::remove_file(&path);
        result
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn temp_socket(name: &str) -> PathBuf {
            let dir = std::env::temp_dir().join(format!(
                "herdr-rtui-headless-test-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            dir.join("h.sock")
        }

        #[test]
        fn socket_is_0600_and_live_socket_refused() {
            let path = temp_socket("perms");
            let listener = bind_socket(&path).expect("bind");
            let mode = std::fs::metadata(&path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
            // A second bind while the first is live must
            // refuse, not steal.
            assert!(bind_socket(&path).is_err());
            drop(listener);
            // Stale socket file is removed and rebound.
            let listener2 = bind_socket(&path).expect("rebind stale");
            drop(listener2);
            let _ = std::fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(address: &str, label: &str) -> hc::Entry {
        hc::Entry {
            label: label.into(),
            detail: String::new(),
            address: address.into(),
            output: Vec::new(),
            cwd: Some("/home/u/proj".into()),
            root_cwd: None,
            status: None,
            machine: None,
            read_error: None,
            space: None,
            space_id: None,
            name_override: None,
            foreground_name: None,
            foreground_is_root: false,
            root_pid: None,
            foreground_pid: None,
            agent_name: None,
        }
    }

    fn fixture() -> hc::Snapshot {
        let mut agent = entry("t2", "t2 claude");
        agent.status = Some("blocked".into());
        agent.agent_name = Some("claude".into());
        hc::Snapshot {
            source: "hc connected (/tmp/hc.sock)".into(),
            live: true,
            terminals: vec![entry("t1", "t1 shell"), agent],
            machines: Vec::new(),
            socket: Some(PathBuf::from("/tmp/hc.sock")),
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        }
    }

    #[test]
    fn hello_echoes_id_and_advertises_read_only() {
        let snap = snapshot_value(&fixture(), &HashMap::new());
        let out = handle_line(
            r#"{"id":7,"type":"hello","version":1,"frontend":"test","capabilities":["snapshot"],"future_field":true}"#,
            &snap,
        );
        assert_eq!(out["id"], 7);
        assert_eq!(out["type"], "hello");
        assert_eq!(out["version"], 1);
        assert_eq!(out["read_only"], true);
        assert!(out["capabilities"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "snapshot"));
        // Wrong version is a named error, not a guess.
        let bad = handle_line(
            r#"{"id":"x","type":"hello","version":99}"#,
            &snap,
        );
        assert_eq!(bad["type"], "error");
        assert_eq!(bad["id"], "x");
    }

    #[test]
    fn snapshot_shape_machines_spaces_panes() {
        let mut reaches = HashMap::new();
        reaches.insert(
            "t1".to_string(),
            ReachInfo { actor: Some("t2".into()), write: false },
        );
        let snap = snapshot_value(&fixture(), &reaches);
        assert_eq!(snap["live"], true);
        assert_eq!(snap["handover"], Value::Null);
        assert_eq!(snap["machines"][0]["id"], "local");
        assert_eq!(snap["spaces"].as_array().unwrap().len(), 1);
        let panes = snap["panes"].as_array().unwrap();
        assert_eq!(panes.len(), 2);
        assert_eq!(panes[0]["address"], "t1");
        assert_eq!(panes[0]["label"], "shell");
        assert_eq!(panes[0]["cwd"], "/home/u/proj");
        assert_eq!(panes[0]["machine"], "local");
        assert_eq!(panes[0]["space"], snap["spaces"][0]["id"]);
        // Reach into t1 reported; kind unknown stays null.
        assert_eq!(panes[0]["agent"]["reach"], "reading");
        assert_eq!(panes[0]["agent"]["reach_actor"], "t2");
        assert_eq!(panes[0]["agent"]["kind"], Value::Null);
        assert_eq!(panes[1]["status"], "blocked");
        assert_eq!(panes[1]["agent"]["kind"], "claude");
        assert_eq!(panes[1]["agent"]["reach"], Value::Null);
        // Snapshot request echoes id, ignores unknown fields.
        let out = handle_line(
            r#"{"id":3,"type":"snapshot","whatever":[1,2]}"#,
            &snap,
        );
        assert_eq!(out["id"], 3);
        assert_eq!(out["panes"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn not_live_is_empty_never_demo() {
        let mut snap = fixture();
        snap.live = false;
        snap.diagnostic = vec!["/tmp/x.sock — not found".into()];
        let out = snapshot_value(&snap, &HashMap::new());
        assert_eq!(out["live"], false);
        assert!(out["panes"].as_array().unwrap().is_empty());
        assert!(out["machines"].as_array().unwrap().is_empty());
        assert!(out["spaces"].as_array().unwrap().is_empty());
    }

    #[test]
    fn unknown_verb_and_malformed_json_error() {
        let snap = snapshot_value(&fixture(), &HashMap::new());
        for line in [
            r#"{"id":1,"type":"send","text":"hi"}"#,
            r#"{"id":1,"type":"ask"}"#,
            r#"{"id":1}"#,
        ] {
            let out = handle_line(line, &snap);
            assert_eq!(out["type"], "error", "{line}");
            assert!(out["error"].as_str().unwrap().contains("unknown verb"));
        }
        let out = handle_line("not json", &snap);
        assert_eq!(out["type"], "error");
        assert_eq!(out["id"], Value::Null);
        assert!(out["error"].as_str().unwrap().contains("malformed"));
    }

    #[test]
    fn notify_only_on_blocked_transition() {
        let before = snapshot_value(
            &{
                let mut s = fixture();
                s.terminals[1].status = Some("working".into());
                s
            },
            &HashMap::new(),
        );
        let after = snapshot_value(&fixture(), &HashMap::new());
        let events = notify_events(&pane_statuses(&before), &after);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event"], "notify");
        assert_eq!(events[0]["pane"], "t2");
        assert_eq!(events[0]["status"], "blocked");
        // Already blocked: no repeat notify.
        assert!(notify_events(&pane_statuses(&after), &after).is_empty());
    }

    #[test]
    fn default_socket_path_validates_session() {
        assert!(default_socket_path(Some("../../etc")).is_err());
        assert!(default_socket_path(Some("a/b")).is_err());
        let ok = default_socket_path(Some("work-1")).unwrap();
        assert!(ok.ends_with("herdr-rtui/work-1.sock"));
    }
}
