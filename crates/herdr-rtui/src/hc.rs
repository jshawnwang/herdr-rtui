//! herdr-core (`hc`) adapter.
//!
//! VERIFIED against herdrdev/herdr-core master (2026-12-11, see README):
//! - `schema/hc.openrpc.json` + `schema/README.md`: JSON-RPC 2.0, one
//!   message per line in plain mode, over a Unix socket (or
//!   `hc connect` over stdin/stdout). Example in the schema README:
//!   `{"jsonrpc":"2.0","id":1,"method":"terminal.list","params":{}}`
//!   -> `{"result":{"terminals":[...],"hidden_finished":0,"machines":[]}}`
//! - Methods include `terminal.list`, `machine.list`, `hello`,
//!   `rpc.discover`, `network.status`, `network.invite.create`, …
//!   (47 methods). There is NO `agents.list`/`spaces.list` RPC;
//! - PTY pane (verified 2026-12-11, schema + schema/README.md +
//!   docs/commands.md): `terminal.read {terminal, lines}` ->
//!   `{text, complete, how}` (screen + history as text);
//!   `terminal.send {terminal, text}` pastes text and presses
//!   Enter (waits for a person's draft / ~3 s of quiet; refuses a
//!   blocked program unless `force`) — it is NOT raw keystrokes,
//!   and neither is `terminal.keys` (named keys, ~3 s quiet).
//!   Raw streaming is `terminal.attach {terminal, cols, rows}` on
//!   a framed connection (`hello {framed:true}`, then
//!   `[channel u32 LE][kind u8][len u32 LE][payload]` frames;
//!   DATA = raw terminal bytes both ways, RESIZE/FOCUS/CREDIT/
//!   CLOSE control it). Rendering that stream needs a VT
//!   emulator, so this client polls `terminal.read` and submits
//!   whole lines with `terminal.send` instead — see README.
//! - Live updates (verified 2026-12-11, schema + schema/README.md
//!   "Events"): `events.subscribe {}` (all filters optional:
//!   `terminal`, `children_of`, `labels`, `docs`) replies
//!   `{seq, terminals, channel}`; in plain mode `channel` is null
//!   and "this connection now carries only notifications" — no
//!   framed connection needed. Notifications are JSON-RPC without
//!   an id: `event {seq, type, terminal, data}` (types created,
//!   lost, restarted, keep, finished, removed, status, turn,
//!   title, labels, size, foreground, doc), `heartbeat {seq}`
//!   every 15 s, and `missed {seq, terminals}` + fresh snapshot
//!   for a subscriber that fell behind. So a dedicated plain
//!   connection per subscription is the documented shape.
//!   `agents()`/`spaces()`/`terminals()` are herdr-app *mod* APIs
//!   (`api/herdr.d.ts`), not hc RPC methods.
//! - Socket: `$HC_SOCKET` overrides; else `$XDG_RUNTIME_DIR/herdr-core/
//!   <session>.sock`, else `$TMPDIR/herdr-core/…` (Termux: also
//!   `$PREFIX/tmp/herdr-core/…`, no `/run/user` there), else
//!   `/run/user/<uid>/herdr-core/…`, else the session state dir
//!   `~/.local/state/herdr-core/<session>/`.
//!   Session from `$HC_SESSION`, default `default` (docs/security.md).
//!
//! `terminals[]` entries are `Terminal` records in the schema
//! (`address` "t7", `name`, `status {state, ...}`, `state`, cols/
//! rows, …), but none of this has run against a live hc here, so
//! decoding stays defensive. Nothing here invents an RPC method.

use serde_json::Value;
#[cfg(any(unix, test))]
use serde_json::json;
#[cfg(unix)]
#[cfg(test)]
use std::io::BufRead;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Entry {
    pub label: String,
    pub detail: String,
    /// Address for terminal.read/send ("t7", name, "machine/t7").
    pub address: String,
    /// Recent output lines for the PTY pane, oldest first.
    pub output: Vec<String>,
    /// Working directory from the terminal record (`cwd` /
    /// `working_directory` / `workdir`), when present. Not in
    /// the verified schema notes, so decoding is defensive and
    /// absence is normal — file/git bindings then fall back to
    /// the process cwd and label it as such.
    pub cwd: Option<String>,
    /// Agent/program status (`status.state`: working /
    /// blocked / idle / done / …), when the record carries
    /// one (#74: surfaced as a sidebar badge, not buried in
    /// `detail` where ellipsizing hid it).
    pub status: Option<String>,
    /// Owning machine name, when known: a `machine` field on
    /// the record, or the `machine/` prefix of a remote
    /// address (`box/t3`). None = local/unknown (#71 filter).
    pub machine: Option<String>,
    /// Last `terminal.read` failure for this terminal, while
    /// `output` still shows the last good screen (#74).
    pub read_error: Option<String>,
    /// Space/workspace this terminal belongs to (#110), when
    /// the record carries one (`space` / `space_name` /
    /// `workspace`). hc has no spaces RPC — spaces are a
    /// herdr-app grouping — so absence is normal and the UI
    /// groups by cwd folder, then `main`.
    pub space: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    /// "hc connected (socket path)" or "demo (no hc socket found)".
    pub source: String,
    pub live: bool,
    pub terminals: Vec<Entry>,
    pub machines: Vec<Entry>,
    /// Socket that answered, for terminal.read/send. None in demo.
    pub socket: Option<PathBuf>,
    /// Socket paths tried and what happened, for `--check`.
    pub diagnostic: Vec<String>,
    /// True when demo is because no hc answered (not `--demo`).
    pub hc_missing: bool,
}

/// Session names become path components (`<session>.sock`,
/// `herdr-core/<session>/`), so they are allowlisted (#81):
/// `^[A-Za-z0-9][A-Za-z0-9._-]*$`, max 64 chars, no `..`.
/// Anything else (`/abs/path`, `../../x`, `a/b`) is rejected
/// and derived socket paths are skipped entirely.
pub fn valid_session_name(session: &str) -> bool {
    !session.is_empty()
        && session.len() <= 64
        && !session.contains("..")
        && session.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn effective_session_name(session_override: Option<&str>) -> String {
    session_override
        .map(str::to_string)
        .unwrap_or_else(|| {
            std::env::var("HC_SESSION")
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "default".into())
        })
}

/// Truncate on a char boundary (server data is untrusted; a
/// byte slice at a fixed offset panics on multibyte text, #81).
fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    }
}

/// Caps for untrusted RPC payloads (#81): one reply line, the
/// terminal/machine arrays, and decoded output lines.
const RPC_LINE_LIMIT: usize = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 1024;
const MAX_OUTPUT_LINES: usize = 500;

#[allow(dead_code)]
pub fn socket_candidates() -> Vec<PathBuf> {
    socket_candidates_with(None, None)
}

/// Candidates with config/CLI overrides: explicit socket first,
/// then $HC_SOCKET, then session-derived paths (session from
/// override, else $HC_SESSION, else "default").
pub fn socket_candidates_with(
    socket_override: Option<&std::path::Path>,
    session_override: Option<&str>,
) -> Vec<PathBuf> {
    // /run/user/<uid> without a libc dep: read it from /proc/self.
    #[cfg(unix)]
    let uid = std::fs::read_to_string("/proc/self/status").ok().and_then(|status| {
        status
            .lines()
            .find(|l| l.starts_with("Uid:"))
            .and_then(|l| l.split_whitespace().nth(1).map(str::to_string))
    });
    #[cfg(not(unix))]
    let uid: Option<String> = None;
    socket_candidates_from(
        socket_override,
        session_override,
        &|v| std::env::var(v).ok(),
        uid.as_deref(),
    )
}

/// Pure candidate list (env injected for tests). Derived paths
/// are Unix-only; on Windows hc has no verified transport yet
/// (named pipe / TCP unverified), so only explicit overrides are
/// listed and snapshot() reports demo-only honestly instead of
/// probing nonsense paths. Termux (Android) is Unix: XDG_RUNTIME_DIR
/// is normally unset and /run/user does not exist, so $TMPDIR and
/// $PREFIX/tmp (the Termux tmp dir) are searched, and HOME falls
/// back to the sibling of a Termux $PREFIX.
fn socket_candidates_from(
    socket_override: Option<&std::path::Path>,
    session_override: Option<&str>,
    get: &dyn Fn(&str) -> Option<String>,
    uid: Option<&str>,
) -> Vec<PathBuf> {
    let session = session_override
        .map(str::to_string)
        .unwrap_or_else(|| get("HC_SESSION").filter(|v| !v.is_empty()).unwrap_or_else(|| "default".into()));
    // Invalid session: explicit socket overrides still work,
    // but no derived path may be built from it (#81 traversal).
    let session_valid = valid_session_name(&session);
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    if let Some(p) = socket_override {
        push(p.to_path_buf());
    }
    if let Some(p) = get("HC_SOCKET").filter(|v| !v.is_empty()) {
        push(PathBuf::from(p));
    }
    #[cfg(unix)]
    if session_valid {
        let sock = format!("{session}.sock");
        if let Some(x) = get("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
            push(PathBuf::from(x).join("herdr-core").join(&sock));
        }
        if let Some(x) = get("TMPDIR").filter(|v| !v.is_empty()) {
            push(PathBuf::from(x).join("herdr-core").join(&sock));
        }
        let prefix = get("PREFIX").filter(|v| !v.is_empty()).map(PathBuf::from);
        let termux = prefix.as_deref().is_some_and(|p| {
            p.components().any(|c| c.as_os_str() == "com.termux") || p.ends_with("files/usr")
        });
        if let Some(prefix) = &prefix {
            if termux {
                push(prefix.join("tmp/herdr-core").join(&sock));
            }
        }
        if !termux {
            if let Some(uid) = uid {
                push(PathBuf::from(format!("/run/user/{uid}")).join("herdr-core").join(&sock));
            }
        }
        let home = get("HOME")
            .filter(|v| Path::new(v).is_absolute())
            .map(PathBuf::from)
            .or_else(|| {
                prefix
                    .as_deref()
                    .filter(|_| termux)
                    .and_then(|p| p.parent().map(|parent| parent.join("home")))
                    .filter(|p| p.is_absolute())
            });
        if let Some(home) = home {
            push(
                home.join(".local/state/herdr-core")
                    .join(&session)
                    .join(&sock),
            );
        }
    }
    #[cfg(not(unix))]
    let _ = (session, session_valid, uid);
    out
}

#[allow(dead_code)]
fn entry_from(v: &Value) -> Entry {
    let get = |keys: &[&str]| -> Option<String> {
        keys.iter().find_map(|k| match v.get(*k) {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            Some(Value::Number(n)) => Some(n.to_string()),
            _ => None,
        })
    };
    // Schema: address is "t7" forever; name is optional.
    let address = get(&["address", "id", "name", "terminal"]).unwrap_or_default();
    let label = match (get(&["name", "title"]), address.is_empty()) {
        (Some(name), false) if name != address => format!("{address} {name}"),
        _ if !address.is_empty() => address.clone(),
        _ => "terminal".into(),
    };
    // Schema: status is an object {state: idle|working|blocked|...}.
    // Defensive: also accept a bare string status/state.
    let status = v
        .get("status")
        .and_then(|s| s.get("state"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| get(&["status", "state"]))
        .map(|s| truncate_chars(s.trim(), 64))
        .filter(|s| !s.is_empty());
    let detail = status
        .clone()
        .or_else(|| get(&["program", "cwd", "machine", "kind", "transport"]))
        .or_else(|| match (v.get("connected"), v.get("reachable")) {
            (Some(Value::Bool(true)), _) | (_, Some(Value::Bool(true))) => {
                Some("connected".into())
            }
            (Some(Value::Bool(false)), _) | (_, Some(Value::Bool(false))) => {
                Some("unreachable".into())
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            if label == "terminal" {
                truncate_chars(&v.to_string(), 60)
            } else {
                String::new()
            }
        });
    let cwd = get(&["cwd", "working_directory", "workdir"])
        .map(|c| truncate_chars(&c, 4096));
    // Owning machine (#71): explicit field wins; else the
    // `machine/` prefix of a remote address (`box/t3`).
    let machine = get(&["machine", "machine_name", "host"])
        .or_else(|| {
            address
                .split_once('/')
                .map(|(m, _)| m.to_string())
                .filter(|m| !m.is_empty())
        })
        .map(|m| truncate_chars(&m, 128));
    let space = get(&["space_name", "space", "workspace"])
        .map(|s| truncate_chars(s.trim(), 128))
        .filter(|s| !s.is_empty());
    Entry {
        space,
        label: truncate_chars(&label, 256),
        detail: truncate_chars(&detail, 256),
        address: truncate_chars(&address, 256),
        output: Vec::new(),
        cwd,
        status,
        machine,
        read_error: None,
    }
}

/// Validate an hc socket before trusting it (#81 fake-hc
/// impersonation): it must be a socket (not a symlink/regular
/// file), owned by our euid, with no write permission for
/// others, inside a parent dir we own that group/others
/// cannot write — a sticky parent (e.g. `/tmp` itself) is
/// exempt because sticky stops replacement. The peer-uid
/// check in `connect_hc` is the TOCTOU guard.
///
/// Others-write is the bit that matters: connecting to a Unix
/// socket needs write permission on the socket file, so
/// other-read/execute cannot reach the core. Real hc is
/// usually 0770 in a 0700 dir, but in the unkernel try page
/// the aarch64 core leaves its socket at the bind default
/// 0755 (umask 022, no chmod) — refusing any others bit
/// rejected that live socket as "not answering" while
/// `hc ls` worked. 0755 is accepted; 0777/0757 (others can
/// connect and send commands) are still refused.
#[cfg(unix)]
fn validate_socket_path(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
    let md = std::fs::symlink_metadata(path)
        .map_err(|e| format!("socket {}: {e}", path.display()))?;
    if !md.file_type().is_socket() {
        return Err(format!("{} is not a socket — refusing", path.display()));
    }
    let euid = unsafe { libc::geteuid() };
    if md.uid() != euid {
        return Err(format!(
            "{} owned by uid {}, not {} — refusing (possible fake hc)",
            path.display(), md.uid(), euid
        ));
    }
    let mode = md.permissions().mode();
    if mode & 0o002 != 0 {
        return Err(format!(
            "{} mode {:o} grants others write access — refusing",
            path.display(), mode & 0o777
        ));
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if let Ok(pmd) = std::fs::metadata(parent) {
            let pmode = pmd.permissions().mode();
            let sticky = pmode & 0o1000 != 0;
            if !sticky && (pmd.uid() != euid || pmode & 0o022 != 0) {
                return Err(format!(
                    "socket dir {} (owner uid {}, mode {:o}) is not private — refusing",
                    parent.display(), pmd.uid(), pmode & 0o7777
                ));
            }
        }
    }
    Ok(())
}

/// Peer uid of a connected Unix socket, where the platform
/// exposes it (SO_PEERCRED on Linux/Android, getpeereid on
/// macOS/BSD). None = cannot check; path validation still ran.
#[cfg(unix)]
fn peer_uid(stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    use std::os::unix::io::AsRawFd;
    let fd = stream.as_raw_fd();
    #[cfg(any(target_os = "linux", target_os = "android"))]
    unsafe {
        let mut cred: libc::ucred = std::mem::zeroed();
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        let rc = libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        );
        if rc == 0 { Some(cred.uid) } else { None }
    }
    #[cfg(any(
        target_os = "macos", target_os = "ios", target_os = "freebsd",
        target_os = "netbsd", target_os = "openbsd", target_os = "dragonfly"
    ))]
    unsafe {
        let (mut uid, mut gid): (libc::uid_t, libc::gid_t) = (0, 0);
        if libc::getpeereid(fd, &mut uid, &mut gid) == 0 {
            Some(uid)
        } else {
            None
        }
    }
    #[cfg(not(any(
        target_os = "linux", target_os = "android", target_os = "macos",
        target_os = "ios", target_os = "freebsd", target_os = "netbsd",
        target_os = "openbsd", target_os = "dragonfly"
    )))]
    {
        let _ = fd;
        None
    }
}

/// Connect to a validated hc socket: path ownership/mode,
/// peer uid == euid, and read/write timeouts (the socket read
/// timeout is capped at 500 ms so callers can enforce an
/// overall deadline against a trickling peer, #81).
#[cfg(unix)]
fn connect_hc(
    path: &Path,
    timeout: Duration,
) -> Result<std::os::unix::net::UnixStream, String> {
    use std::os::unix::net::UnixStream;
    validate_socket_path(path)?;
    let stream = UnixStream::connect(path).map_err(|e| e.to_string())?;
    if let Some(uid) = peer_uid(&stream) {
        let euid = unsafe { libc::geteuid() };
        if uid != euid {
            return Err(format!(
                "hc peer uid {uid} != {euid} — refusing (possible fake hc)"
            ));
        }
    }
    stream
        .set_read_timeout(Some(timeout.min(Duration::from_millis(500))))
        .ok();
    stream
        .set_write_timeout(Some(timeout.min(Duration::from_secs(5))))
        .ok();
    Ok(stream)
}

/// One bounded JSON-RPC exchange (#81): reply line capped at
/// RPC_LINE_LIMIT, overall deadline (a peer trickling bytes
/// without `\n` cannot hang or OOM us), response `id` must
/// match the request.
#[cfg(unix)]
fn rpc_exchange(
    stream: &mut std::os::unix::net::UnixStream,
    reader: &mut LineReader,
    id: u64,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let req = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
    writeln!(stream, "{req}").map_err(|e| e.to_string())?;
    let deadline = std::time::Instant::now() + timeout;
    let line = loop {
        match reader.read_line()? {
            Some(line) => break line,
            None if std::time::Instant::now() >= deadline => {
                return Err(format!("{method}: reply timed out"));
            }
            None => {}
        }
    };
    if line.trim().is_empty() {
        return Err(format!("{method}: empty reply"));
    }
    let v: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
    if v.get("id") != Some(&json!(id)) {
        return Err(format!(
            "{method}: reply id {:?} does not match request id {id} — refusing",
            v.get("id")
        ));
    }
    if let Some(err) = v.get("error") {
        // Error shape: {code, message, data:{kind, hint}}.
        let msg = err.get("message").and_then(Value::as_str).unwrap_or("error");
        let kind = err
            .get("data")
            .and_then(|d| d.get("kind"))
            .and_then(Value::as_str)
            .unwrap_or("");
        return Err(if kind.is_empty() {
            format!("{method}: {msg}")
        } else {
            format!("{method}: {msg} ({kind})")
        });
    }
    Ok(v.get("result").cloned().unwrap_or(Value::Null))
}

fn entries_capped(result: &Value, key: &str) -> Vec<Entry> {
    result
        .get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().take(MAX_ENTRIES).map(entry_from).collect())
        .unwrap_or_default()
}

#[cfg(unix)]
fn rpc_over_socket(path: &PathBuf) -> Result<(Vec<Entry>, Vec<Entry>), String> {
    let timeout = Duration::from_millis(800);
    let mut stream = connect_hc(path, timeout)?;
    let mut reader =
        LineReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let terms = rpc_exchange(
        &mut stream, &mut reader, 1, "terminal.list", json!({}), timeout,
    )?;
    let terminals = entries_capped(&terms, "terminals");
    // machine.list is best-effort; terminals are the MVP sidebar.
    let machines = rpc_exchange(
        &mut stream, &mut reader, 2, "machine.list", json!({}), timeout,
    )
    .map(|r| entries_capped(&r, "machines"))
    .unwrap_or_default();
    Ok((terminals, machines))
}

/// One plain-mode JSON-RPC call on a fresh connection.
/// `timeout_ms` is the overall reply deadline; terminal.send
/// can legitimately take seconds (draft/quiet wait), so
/// callers give it longer and run it off the UI thread.
#[cfg(unix)]
pub fn rpc_call(
    path: &PathBuf,
    method: &str,
    params: Value,
    timeout_ms: u64,
) -> Result<Value, String> {
    let timeout = Duration::from_millis(timeout_ms);
    let mut stream = connect_hc(path, timeout)?;
    let mut reader =
        LineReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    rpc_exchange(&mut stream, &mut reader, 1, method, params, timeout)
}

/// Decode a `terminal.read` result (`{text, complete, how}` in the
/// schema) into lines, defensively.
#[allow(dead_code)]
pub fn decode_read_result(result: &Value) -> Result<Vec<String>, String> {
    let cap = |lines: Vec<String>| -> Vec<String> {
        let mut lines: Vec<String> = lines
            .into_iter()
            .take(MAX_OUTPUT_LINES)
            .map(|l| truncate_chars(&l, 8192))
            .collect();
        // #74 alt-screen agent TUIs (OpenCode): a bg terminal
        // defaults to 200x120 in hc, so the agent centers its
        // UI in a sea of blank screen — long blank head and
        // tail around the real content. Trim both; an
        // all-blank screen decodes to empty so the caller
        // keeps last-good. Interior blanks stay (layout).
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        let first = lines
            .iter()
            .position(|l| !l.trim().is_empty())
            .unwrap_or(lines.len());
        lines.drain(..first);
        lines
    };
    if let Some(text) = result.get("text").and_then(Value::as_str) {
        return Ok(cap(text.lines().map(str::to_string).collect()));
    }
    if let Some(lines) = result.get("lines").and_then(Value::as_array) {
        return Ok(cap(lines
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()));
    }
    if let Some(text) = result.as_str() {
        return Ok(cap(text.lines().map(str::to_string).collect()));
    }
    Err(format!("terminal.read: unexpected result shape: {result}"))
}

/// Fetch recent output for one terminal. Live only; demo output is
/// maintained by the host. Errors are strings for the pane/status
/// bar, never panics.
/// `terminal.read` reply deadline (#74). 800 ms was too
/// short for a busy live agent TUI (EAGAIN / timed-out reads
/// blanked the pane); 2 s, and the TUI polls off-thread with
/// backoff so this never freezes the UI. The request itself
/// is screen-only (`lines: 0`): `lines` counts history above
/// the screen, and asking for any makes hc stitch alt-screen
/// history — measured ~25 s while an agent is working
/// (OpenCode 1.19.6, hc 0.1.23), so every poll timed out and
/// the pane showed "read failed". Screen-only returns in
/// milliseconds; scrollback beyond the screen is the attach
/// stream's job, not this poll's.
pub const READ_TIMEOUT_MS: u64 = 2000;

pub fn read_terminal(snap: &Snapshot, address: &str) -> Result<Vec<String>, String> {
    let path = snap
        .socket
        .as_ref()
        .ok_or("terminal.read: no hc socket (demo)")?;
    read_terminal_socket(path, address)
}

/// `terminal.read` on an explicit socket, so the TUI poll
/// thread does not need a whole snapshot clone (#74).
pub fn read_terminal_socket(path: &PathBuf, address: &str) -> Result<Vec<String>, String> {
    #[cfg(unix)]
    {
        let result = rpc_call(
            path,
            "terminal.read",
            json!({"terminal": address, "lines": 0}),
            READ_TIMEOUT_MS,
        )?;
        return decode_read_result(&result);
    }
    #[cfg(not(unix))]
    {
        let _ = (path, address);
        Err("terminal.read: hc Unix-socket transport not available on this platform".into())
    }
}

/// Submit one line with `terminal.send` (paste + Enter; may wait
/// for a draft / quiet period, hence the long timeout — run this
/// off the UI thread).
pub fn send_line(socket: &PathBuf, address: &str, text: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        rpc_call(
            socket,
            "terminal.send",
            json!({"terminal": address, "text": text}),
            65_000,
        )?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (socket, address, text);
        Err("terminal.send: hc Unix-socket transport not available on this platform".into())
    }
}

/// Messages from the live-updates thread to the TUI loop.
#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum LiveEvent {
    /// `events.subscribe` reply received; notifications follow.
    Subscribed,
    /// A relevant fact changed (event type, or "missed").
    /// The host re-snapshots rather than applying deltas, so a
    /// missed snapshot and a normal event take the same path.
    Changed(String),
    /// Connection lost / subscribe failed; thread retries with
    /// backoff. Carries a short reason for the status bar.
    Disconnected(String),
}

/// Event types that change what the sidebar/mod shows. `size`,
/// `foreground` (~2/s) and `doc` are not displayed, so they do
/// not trigger a refresh — that keeps a busy core from making
/// the host re-snapshot constantly.
#[allow(dead_code)]
pub fn event_is_relevant(kind: &str) -> bool {
    matches!(
        kind,
        "created" | "lost" | "restarted" | "keep" | "finished"
            | "removed" | "status" | "turn" | "title" | "labels"
    )
}

/// Classify one plain-mode notification line. Returns None for
/// heartbeats, irrelevant events, and anything unparseable
/// (a stray line must never kill the feed).
#[allow(dead_code)]
pub fn classify_notification(line: &str) -> Option<LiveEvent> {
    let v: Value = serde_json::from_str(line).ok()?;
    match v.get("method").and_then(Value::as_str) {
        Some("event") => {
            let kind = v
                .get("params")
                .and_then(|p| p.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if event_is_relevant(kind) {
                Some(LiveEvent::Changed(kind.to_string()))
            } else {
                None
            }
        }
        // Fell behind: fresh snapshot follows in params; the
        // host re-snapshots anyway, same as any change.
        Some("missed") => Some(LiveEvent::Changed("missed".into())),
        _ => None, // heartbeat and anything else: liveness only
    }
}

/// Reconnect backoff: double each failure, capped.
#[allow(dead_code)]
pub fn next_backoff(current: Duration) -> Duration {
    (current * 2).min(Duration::from_secs(10))
}

#[allow(dead_code)]
const EVENT_BACKOFF_START: Duration = Duration::from_millis(500);
/// Heartbeats arrive every 15 s; silence well past that means a
/// dead connection, so reconnect instead of waiting forever.
#[allow(dead_code)]
const EVENT_SILENCE_LIMIT: Duration = Duration::from_secs(45);
#[allow(dead_code)]

/// Spawn the live-updates thread: a dedicated plain-mode
/// connection holding `events.subscribe {}` (documented shape —
/// after the reply the connection carries only notifications).
/// Reconnects with backoff until `stop` is set or the receiver
/// goes away. Errors are reported, never panics.
#[cfg(unix)]
pub fn spawn_events(
    socket: PathBuf,
    tx: std::sync::mpsc::Sender<LiveEvent>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> std::thread::JoinHandle<()> {
    spawn_events_with_backoff(socket, tx, stop, EVENT_BACKOFF_START)
}

#[cfg(unix)]
fn spawn_events_with_backoff(
    socket: PathBuf,
    tx: std::sync::mpsc::Sender<LiveEvent>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    backoff_start: Duration,
) -> std::thread::JoinHandle<()> {
    use std::sync::atomic::Ordering;
    std::thread::spawn(move || {
        let mut backoff = backoff_start;
        while !stop.load(Ordering::Relaxed) {
            let outcome = (|| -> Result<(), String> {
                // Validated connect (#81); 500 ms read timeout
                // so stop/silence are checked regularly.
                let mut stream =
                    connect_hc(&socket, Duration::from_millis(500))?;
                let req = json!({"jsonrpc":"2.0","id":1,
                    "method":"events.subscribe","params":{}});
                writeln!(stream, "{req}").map_err(|e| e.to_string())?;
                let mut reader = LineReader::new(
                    stream.try_clone().map_err(|e| e.to_string())?,
                );
                // First line: the subscribe reply {seq, terminals}.
                let reply = read_line_bounded(&mut reader, &stop)?;
                let v: Value =
                    serde_json::from_str(&reply).map_err(|e| e.to_string())?;
                if v.get("id") != Some(&json!(1)) {
                    return Err("events.subscribe: reply id mismatch".into());
                }
                if let Some(err) = v.get("error") {
                    return Err(format!("events.subscribe: {err}"));
                }
                if v.get("result").and_then(|r| r.get("seq")).is_none() {
                    return Err("events.subscribe: reply has no seq".into());
                }
                if tx.send(LiveEvent::Subscribed).is_err() {
                    return Ok(()); // host gone
                }
                backoff = backoff_start;
                let mut last_heard = std::time::Instant::now();
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    match reader.read_line() {
                        Ok(Some(line)) => {
                            last_heard = std::time::Instant::now();
                            if let Some(ev) = classify_notification(&line) {
                                if tx.send(ev).is_err() {
                                    return Ok(());
                                }
                            }
                        }
                        Ok(None) => {
                            if last_heard.elapsed() > EVENT_SILENCE_LIMIT {
                                return Err("no heartbeat for 45s".into());
                            }
                        }
                        Err(e) => return Err(e),
                    }
                }
            })();
            if stop.load(Ordering::Relaxed) {
                break;
            }
            match outcome {
                Ok(()) => break, // receiver gone / stopped cleanly
                Err(e) => {
                    if tx.send(LiveEvent::Disconnected(e)).is_err() {
                        break;
                    }
                }
            }
            // Interruptible backoff sleep.
            let deadline = std::time::Instant::now() + backoff;
            while std::time::Instant::now() < deadline
                && !stop.load(Ordering::Relaxed)
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            backoff = next_backoff(backoff);
        }
    })
}

/// Read one line, retrying through read timeouts until stop.
/// Used for the subscribe reply (a wedged core must not hang quit).
#[cfg(unix)]
fn read_line_bounded(
    reader: &mut LineReader,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<String, String> {
    use std::sync::atomic::Ordering;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        match reader.read_line()? {
            Some(line) => return Ok(line),
            None if std::time::Instant::now() > deadline => {
                return Err("events.subscribe: reply timed out".into());
            }
            None => {}
        }
    }
}

/// Line reader that keeps partial lines across read timeouts, so
/// a notification split over TCP-like chunk boundaries (or a
/// timeout mid-line) is never truncated.
#[cfg(unix)]
struct LineReader {
    inner: BufReader<std::os::unix::net::UnixStream>,
    partial: Vec<u8>,
}

#[cfg(unix)]
impl LineReader {
    fn new(stream: std::os::unix::net::UnixStream) -> Self {
        LineReader { inner: BufReader::new(stream), partial: Vec::new() }
    }
    /// Ok(Some(line)) full line, Ok(None) read timeout,
    /// Err on EOF / IO error / over-long line.
    fn read_line(&mut self) -> Result<Option<String>, String> {
        use std::io::BufRead as _;
        loop {
            if let Some(pos) = self.partial.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.partial.drain(..=pos).collect();
                return Ok(Some(String::from_utf8_lossy(&line).into_owned()));
            }
            if self.partial.len() > RPC_LINE_LIMIT {
                return Err("reply line too long — refusing".into());
            }
            match self.inner.fill_buf() {
                Ok([]) => return Err("connection closed".into()),
                Ok(buf) => {
                    let buf = buf.to_vec();
                    let n = buf.len();
                    self.partial.extend_from_slice(&buf);
                    self.inner.consume(n);
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return Ok(None);
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

pub fn demo_snapshot(reason: &str) -> Snapshot {
    Snapshot {
        source: format!("demo data ({reason})"),
        live: false,
        terminals: vec![
            Entry {
                label: "t1 claude".into(),
                detail: "working (demo)".into(),
                address: "t1".into(),
                output: vec![
                    "(demo output — no live hc; simulated session)".into(),
                    "$ echo hello from t1".into(),
                    "hello from t1".into(),
                    "$ ls".into(),
                    "mods/  layouts/  docs/  README.md".into(),
                    "$ herdr-rtui --check".into(),
                    "hc: demo data (no socket probed)".into(),
                    "working… (simulated)".into(),
                    "Try the real thing:".into(),
                    "  herdr-rtui            auto-launches hc + a real shell".into(),
                    "  prefix c / v / -      new terminal / split panes".into(),
                    "  Tab, Enter            focus this pane and type".into(),
                    "  j / k                 select a terminal on the left".into(),
                    "  prefix b              hide/show the left sidebar".into(),
                    "  prefix m              open a mod (docked right); None closes".into(),
                    "  prefix i              report an issue with diagnostics".into(),
                    "  prefix ?              keyboard shortcuts (status bar names your prefix)".into(),
                    "".into(),
                    "Demo typing echoes here; it is not sent anywhere.".into(),
                ],
                cwd: None,
                status: Some("working".into()),
                machine: None,
                space: Some("herdr-rtui".into()),
                read_error: None,
            },
            Entry {
                label: "t2 codex".into(),
                detail: "blocked (demo)".into(),
                address: "t2".into(),
                output: vec![
                    "(demo output — no live hc)".into(),
                    "waiting for approval… (simulated)".into(),
                ],
                cwd: None,
                status: Some("blocked".into()),
                machine: None,
                space: Some("herdr-rtui".into()),
                read_error: None,
            },
            Entry {
                label: "t3 shell".into(),
                detail: "idle (demo)".into(),
                address: "t3".into(),
                output: vec![
                    "(demo output — no live hc)".into(),
                    "$ ".into(),
                ],
                cwd: None,
                status: Some("idle".into()),
                machine: None,
                space: Some("scratch".into()),
                read_error: None,
            },
        ],
        machines: vec![Entry {
            label: "this machine".into(),
            detail: "demo".into(),
            address: String::new(),
            output: Vec::new(),
            cwd: None,
            status: None,
            machine: None,
            space: None,
                read_error: None,
        }],
        socket: None,
        diagnostic: vec![reason.to_string()],
        hc_missing: false,
    }
}

/// #90: when hc is missing/failed there is no real shell, so
/// the first (selected) terminal pane itself must say why and
/// how to fix it — a status-bar hint alone read as "can't
/// type / no shell" with no remedy. Ends with a labelled
/// demo prompt; typing echoes, nothing is sent.
/// Where a fresh user gets hc (#112): the remedy must name
/// the download, not just say "install hc".
pub const HC_DOWNLOAD_URL: &str = "https://herdr.dev/";
pub const HC_MANIFEST_URL: &str = "https://releases.herdr.dev/core/latest.json";

fn install_hc_remedy() -> Vec<String> {
    vec![
        format!("Fix: download hc (herdr-core) from {HC_DOWNLOAD_URL}"),
        "     and put `hc` on PATH (or beside herdr-rtui, or in".into(),
        "     ~/.local/bin), or set \"hc_path\" in settings.json /".into(),
        "     $HC_BIN to the hc binary, then restart herdr-rtui".into(),
        "     (it auto-launches hc + a shell; no --demo needed).".into(),
    ]
}

fn no_shell_output(reason: &str, remedy: &[String]) -> Vec<String> {
    let mut lines = vec![
        "(demo — no real shell: hc is not connected)".to_string(),
        reason.to_string(),
    ];
    lines.extend(remedy.iter().cloned());
    lines.extend([
        "Diagnose: herdr-rtui --check".to_string(),
        "".to_string(),
        "Typing here only echoes (demo); nothing is sent to a shell.".to_string(),
        "demo$ ".to_string(),
    ]);
    lines
}

/// Demo snapshot for "hc did not answer": the reason and the
/// remedy ride in `source` so tab/status bars cannot show a
/// bare, unexplained "demo", and in the terminal pane (#90).
fn missing_hc_snapshot(diagnostic: Vec<String>, any_socket_existed: bool) -> Snapshot {
    let (reason, remedy): (&str, Vec<String>) = if any_socket_existed {
        (
            "hc socket found but not answering — start/restart hc or set HC_SOCKET",
            vec![
                "Fix: restart hc (hc server status), or point rtui at the".into(),
                "     right socket (HC_SOCKET / --socket / --session),".into(),
                "     then restart herdr-rtui.".into(),
            ],
        )
    } else {
        ("hc not found — no hc socket answered", install_hc_remedy())
    };
    let mut snap = demo_snapshot(reason);
    if let Some(first) = snap.terminals.first_mut() {
        first.output = no_shell_output(reason, &remedy);
    }
    snap.diagnostic = diagnostic;
    snap.hc_missing = true;
    snap
}

/// Live hc if a socket answers, otherwise clearly-labelled demo
/// data. This probe never starts anything; auto-launch is the
/// separate, explicit `snapshot_with_auto_launch` path (TUI only).
#[allow(dead_code)]
pub fn snapshot(force_demo: bool) -> Snapshot {
    snapshot_with(force_demo, None, None)
}

pub fn snapshot_with(
    force_demo: bool,
    socket_override: Option<&std::path::Path>,
    session_override: Option<&str>,
) -> Snapshot {
    if force_demo {
        let mut snap = demo_snapshot("--demo: hc socket not probed");
        snap.diagnostic = vec!["--demo: hc socket not probed".into()];
        return snap;
    }
    #[cfg(unix)]
    {
        // Try every candidate: a stale socket file at an early
        // path must not hide a live core at a later one.
        let mut diagnostic = Vec::new();
        let session = effective_session_name(session_override);
        if !valid_session_name(&session) {
            diagnostic.push(format!(
                "session name {session:?} rejected (allowed: [A-Za-z0-9][A-Za-z0-9._-]*, max 64) — derived socket paths skipped"
            ));
        }
        let mut any_existed = false;
        for path in socket_candidates_with(socket_override, session_override) {
            if !path.exists() {
                diagnostic.push(format!("{} — not found", path.display()));
                continue;
            }
            any_existed = true;
            match rpc_over_socket(&path) {
                Ok((terminals, machines)) => {
                    diagnostic.push(format!("{} — connected", path.display()));
                    return Snapshot {
                        source: format!("hc connected ({})", path.display()),
                        live: true,
                        terminals,
                        machines,
                        socket: Some(path.clone()),
                        diagnostic,
                        hc_missing: false,
                    };
                }
                Err(e) => diagnostic
                    .push(format!("{} — exists but failed: {e}", path.display())),
            }
        }
        if diagnostic.is_empty() {
            diagnostic.push("no socket candidates (no HOME/XDG_RUNTIME_DIR/TMPDIR)".into());
        }
        missing_hc_snapshot(diagnostic, any_existed)
    }
    #[cfg(not(unix))]
    {
        let _ = (socket_override, session_override);
        let mut snap = demo_snapshot(
            "hc transport is a Unix socket; no Windows transport \
             verified yet, demo only on this platform",
        );
        snap.diagnostic =
            vec!["Windows: no verified hc transport yet".into()];
        snap.hc_missing = true;
        snap
    }
}


/// Auto-launch settings (issue #33): when the TUI starts and no
/// hc socket answers, run `hc run --bg --name shell <shell>`
/// once — that starts the core (if needed) plus a default shell
/// terminal — then retry the socket. `--demo`, `--check`, and
/// `--snapshot` never launch; reconnect/refresh never re-launches
/// (the caller owns the once-per-process `attempted` flag).
#[derive(Debug, Clone)]
pub struct AutoLaunch {
    pub enabled: bool,
    /// Configured hc binary (`hc_path` / `--hc-path`): a path,
    /// or a bare name searched on PATH. None = $HC_BIN, else
    /// `hc` on PATH.
    pub hc_path: Option<PathBuf>,
}

impl Default for AutoLaunch {
    fn default() -> Self {
        AutoLaunch { enabled: true, hc_path: None }
    }
}

/// How long to wait for `hc run` to exit + its socket to answer.
const AUTO_LAUNCH_WAIT: Duration = Duration::from_secs(5);
const AUTO_LAUNCH_POLL: Duration = Duration::from_millis(100);

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Resolve one candidate: a value containing a path separator is
/// used as-is (must be executable); a bare name is searched on
/// PATH (from `path_var`, `:`-separated on Unix), absolute
/// directories only: empty/`.`/relative entries resolve against
/// the cwd and are skipped (#103).
fn resolve_binary(candidate: &Path, path_var: Option<&str>) -> Option<PathBuf> {
    if candidate.components().count() > 1 {
        return is_executable(candidate).then(|| candidate.to_path_buf());
    }
    let path_var = path_var?;
    #[cfg(unix)]
    let sep = ':';
    #[cfg(not(unix))]
    let sep = ';';
    for dir in path_var.split(sep).filter(|d| Path::new(d).is_absolute()) {
        let p = PathBuf::from(dir).join(candidate);
        if is_executable(&p) {
            return Some(p);
        }
    }
    None
}

/// Find the hc binary: configured `hc_path`, else $HC_BIN, else
/// `hc` on PATH. An explicit-but-missing hc_path/$HC_BIN does
/// not silently fall through to a different binary — the user
/// named that one, so report not-found and let them fix it.
pub fn find_hc_binary(configured: Option<&Path>) -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    find_hc_binary_from(configured, &|v| std::env::var(v).ok(), exe_dir.as_deref())
}

fn find_hc_binary_from(
    configured: Option<&Path>,
    get: &dyn Fn(&str) -> Option<String>,
    exe_dir: Option<&Path>,
) -> Option<PathBuf> {
    let path_var = get("PATH");
    if let Some(p) = configured {
        return resolve_binary(p, path_var.as_deref());
    }
    if let Some(p) = get("HC_BIN").filter(|v| !v.is_empty()) {
        return resolve_binary(Path::new(&p), path_var.as_deref());
    }
    if let Some(found) = resolve_binary(Path::new("hc"), path_var.as_deref()) {
        return Some(found);
    }
    // #123: upstream installs the binary as `herdr-core` on
    // PATH (not renamed to `hc`); accept that name on PATH
    // too, else auto-launch misses an installed core and the
    // TUI silently lands in demo.
    if let Some(found) =
        resolve_binary(Path::new("herdr-core"), path_var.as_deref())
    {
        return Some(found);
    }
    // #112 fresh install: hc downloaded beside herdr-rtui, or
    // to ~/.local/bin (often not on PATH in a fresh shell),
    // must still auto-launch instead of landing in demo.
    // Deliberately NOT ./hc in the cwd (untrusted directory).
    // A relative HOME is cwd-relative too: absolute only (#103).
    // The upstream tarball ships the binary as `herdr-core`,
    // not `hc` (#112) — accept both names in both places.
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = exe_dir {
        candidates.push(dir.join("hc"));
        candidates.push(dir.join("herdr-core"));
    }
    if let Some(home) = get("HOME").filter(|v| Path::new(v).is_absolute()) {
        candidates.push(PathBuf::from(&home).join(".local/bin/hc"));
        candidates.push(PathBuf::from(home).join(".local/bin/herdr-core"));
    }
    candidates.into_iter().find(|p| is_executable(p))
}

/// The shell for the default terminal: SHELL when it is an
/// absolute path (e.g. /bin/zsh), else `sh`. A relative or
/// bare SHELL would resolve against the cwd/PATH (#103), so
/// it is never executed.
fn launch_shell(get: &dyn Fn(&str) -> Option<String>) -> String {
    get("SHELL")
        .map(|v| v.trim().to_string())
        .filter(|v| Path::new(v).is_absolute())
        .unwrap_or_else(|| "sh".into())
}

/// Command construction, pure for tests:
/// `hc run --bg --name shell <shell>`.
fn launch_args(shell: &str) -> Vec<String> {
    new_terminal_args("shell", shell)
}

/// `hc run --bg --name <name> <shell>` (#78 new pane).
fn new_terminal_args(name: &str, shell: &str) -> Vec<String> {
    ["run", "--bg", "--name", name, shell]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Machine names ride an argv (`hc run --on <machine>`), so
/// they are allowlisted like session names (#71): no leading
/// `-` (flag injection), no slash/space/shell metachars.
pub fn valid_machine_name(name: &str) -> bool {
    valid_session_name(name)
}

/// `hc run --bg --name <name> --on <machine>` (#71 new
/// terminal on a selected machine). `--on` is the verified
/// CLI shape (docs/commands.md list in README: `hc run
/// --on`, `hc machine ls`); no program argument, so the
/// *remote* machine's own shell starts — passing the local
/// $SHELL path to another machine would be wrong. If an old
/// hc rejects this, its error is surfaced, never faked.
/// UNVERIFIED live: no remote machine was available here.
fn new_terminal_on_args(name: &str, machine: &str) -> Vec<String> {
    ["run", "--bg", "--name", name, "--on", machine]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Spawn one new shell terminal on the live core (#78:
/// prefix+c / prefix+v / prefix+-). Same bounded runner as
/// auto-launch; session/socket overrides ride the env so the
/// terminal lands on the core rtui is connected to. The
/// caller re-snapshots and selects the new terminal.
pub fn spawn_terminal(
    hc_path: Option<&Path>,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    name: &str,
) -> Result<(), String> {
    spawn_terminal_on(hc_path, socket_override, session_override, name, None)
}

/// Spawn a shell terminal, optionally on a selected machine
/// (#71: `hc run --bg --name <name> --on <machine>`).
pub fn spawn_terminal_on(
    hc_path: Option<&Path>,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    name: &str,
    machine: Option<&str>,
) -> Result<(), String> {
    if let Some(machine) = machine {
        if !valid_machine_name(machine) {
            return Err(format!(
                "machine name {machine:?} rejected (allowed: [A-Za-z0-9][A-Za-z0-9._-]*, max 64)"
            ));
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (hc_path, socket_override, session_override, name, machine);
        Err("no verified hc transport on this platform".into())
    }
    #[cfg(unix)]
    {
        let binary = find_hc_binary(hc_path).ok_or_else(|| {
            "no hc binary found (checked hc_path, $HC_BIN, PATH for hc/herdr-core, beside herdr-rtui, ~/.local/bin) — install hc or set hc_path"
                .to_string()
        })?;
        let args = match machine {
            Some(machine) => new_terminal_on_args(name, machine),
            None => {
                let shell = launch_shell(&|v| std::env::var(v).ok());
                new_terminal_args(name, &shell)
            }
        };
        run_hc_command(
            &binary,
            &args,
            socket_override,
            session_override,
            AUTO_LAUNCH_WAIT,
        )
    }
}

/// Why invite/exec are not sent (#71): the method names
/// `machine.exec` and `network.invite.create/list/cancel`
/// are verified in the schema method list (README), but
/// their parameter shapes are not in this repo and were not
/// verified live, so rtui must not invent params. Bindings
/// and UI surface this exact reason instead of faking it.
pub const UNVERIFIED_RPC_REASON: &str =
    "exists in the hc schema, but its params are unverified in herdr-rtui — not sent (see #71)";

/// Decision, pure for tests: launch only from the TUI path
/// (caller guarantees not --demo/--check/--snapshot), only when
/// enabled, only when hc is actually missing, and only once.
fn should_auto_launch(
    force_demo: bool,
    enabled: bool,
    snap: &Snapshot,
    attempted: bool,
) -> bool {
    !force_demo && enabled && !snap.live && snap.hc_missing && !attempted
}

/// Run `hc run --bg --name shell <shell>` and wait for it to
/// exit, bounded by `wait` (kill on timeout — startup must
/// never hang). Session/socket overrides are passed as
/// $HC_SESSION/$HC_SOCKET so the launched core is the one the
/// probe is looking for. Output is discarded; the exit status
/// is the diagnostic.
fn run_hc_launch(
    binary: &Path,
    shell: &str,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    wait: Duration,
) -> Result<(), String> {
    run_hc_command(binary, &launch_args(shell), socket_override, session_override, wait)
}

fn run_hc_command(
    binary: &Path,
    args: &[String],
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    wait: Duration,
) -> Result<(), String> {
    let mut cmd = std::process::Command::new(binary);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(session) = session_override {
        if !valid_session_name(session) {
            return Err(format!(
                "session name {session:?} rejected (allowed: [A-Za-z0-9][A-Za-z0-9._-]*, max 64)"
            ));
        }
        cmd.env("HC_SESSION", session);
    }
    if let Some(socket) = socket_override {
        cmd.env("HC_SOCKET", socket);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not run {}: {e}", binary.display()))?;
    let deadline = std::time::Instant::now() + wait;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                return Err(format!("{} exited with {status}", binary.display()))
            }
            Ok(None) if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{} did not exit within {}s (killed)",
                    binary.display(),
                    wait.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(AUTO_LAUNCH_POLL),
            Err(e) => return Err(format!("waiting for {}: {e}", binary.display())),
        }
    }
}

/// Demo snapshot for an auto-launch outcome: the reason (and
/// remedy) rides in `source` for the tab/status bars, the probe
/// diagnostic is preserved, `hc_missing` stays true.
fn auto_launch_demo(mut diagnostic: Vec<String>, note: String, reason: String) -> Snapshot {
    diagnostic.push(note);
    let mut snap = demo_snapshot(&reason);
    // #90: remedy in the pane the user is trying to type in.
    if let Some(first) = snap.terminals.first_mut() {
        first.output = no_shell_output(&reason, &install_hc_remedy());
    }
    snap.diagnostic = diagnostic;
    snap.hc_missing = true;
    snap
}

/// TUI startup snapshot with auto-launch (issue #33). Probes
/// first; if no hc answers and auto-launch is enabled and not
/// yet attempted this process, launches hc once and retries
/// the socket for up to ~5 s. Every failure path falls back to
/// clearly-labelled demo — never a crash, never a hang.
/// `attempted` is set before spawning, so refresh/reconnect
/// can never spawn a second core.
pub fn snapshot_with_auto_launch(
    force_demo: bool,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    auto: &AutoLaunch,
    attempted: &mut bool,
) -> Snapshot {
    snapshot_with_auto_launch_wait(
        force_demo,
        socket_override,
        session_override,
        auto,
        attempted,
        AUTO_LAUNCH_WAIT,
    )
}

fn snapshot_with_auto_launch_wait(
    force_demo: bool,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    auto: &AutoLaunch,
    attempted: &mut bool,
    wait: Duration,
) -> Snapshot {
    let snap = snapshot_with(force_demo, socket_override, session_override);
    if !should_auto_launch(force_demo, auto.enabled, &snap, *attempted) {
        return snap;
    }
    *attempted = true;
    #[cfg(not(unix))]
    {
        let _ = (socket_override, session_override, wait);
        return auto_launch_demo(
            snap.diagnostic,
            "auto-launch: no verified hc transport on this platform".into(),
            "hc not found — install hc (auto-launch unavailable on this platform)".into(),
        );
    }
    #[cfg(unix)]
    {
        let Some(binary) = find_hc_binary(auto.hc_path.as_deref()) else {
            let named = auto
                .hc_path
                .as_ref()
                .map(|p| format!(" (hc_path={})", p.display()))
                .unwrap_or_default();
            return auto_launch_demo(
                snap.diagnostic,
                format!("auto-launch: no hc binary found{named} (checked hc_path, $HC_BIN, PATH for hc/herdr-core, beside herdr-rtui, ~/.local/bin)"),
                "hc not found — install hc, or set hc_path / $HC_BIN".into(),
            );
        };
        let shell = launch_shell(&|v| std::env::var(v).ok());
        let launch_note = format!(
            "auto-launch: {} {}",
            binary.display(),
            launch_args(&shell).join(" ")
        );
        if let Err(e) =
            run_hc_launch(&binary, &shell, socket_override, session_override, wait)
        {
            return auto_launch_demo(
                snap.diagnostic,
                format!("{launch_note} — failed: {e}"),
                format!(
                    "hc auto-launch failed ({e}) — demo; try: hc run --bg --name shell {shell}"
                ),
            );
        }
        // Core may need a moment to create its socket: retry
        // the probe until the wait budget runs out.
        let deadline = std::time::Instant::now() + wait;
        loop {
            let retry = snapshot_with(false, socket_override, session_override);
            if retry.live {
                let mut retry = retry;
                retry.source = format!("{} — auto-launched", retry.source);
                retry.diagnostic.push(format!("{launch_note} — ok"));
                return retry;
            }
            if std::time::Instant::now() >= deadline {
                return auto_launch_demo(
                    retry.diagnostic,
                    format!("{launch_note} — ran, but no socket answered"),
                    "hc auto-launched but socket not answering — check: hc server status / HC_SOCKET"
                        .into(),
                );
            }
            std::thread::sleep(AUTO_LAUNCH_POLL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_is_labelled_demo() {
        let s = demo_snapshot("test");
        assert!(!s.live);
        assert!(s.source.contains("demo"));
        assert_eq!(s.terminals.len(), 3);
    }

    #[test]
    fn missing_hc_demo_says_what_to_do() {
        let s = missing_hc_snapshot(vec!["/run/x.sock — not found".into()], false);
        assert!(!s.live && s.hc_missing);
        assert!(s.source.contains("hc not found"), "{}", s.source);
        assert_eq!(s.diagnostic.len(), 1);
        // #90: the selected pane itself explains no-shell +
        // remedy + labelled demo prompt.
        let pane = s.terminals[0].output.join("\n");
        assert!(pane.contains("no real shell"), "{pane}");
        assert!(pane.contains("download hc"), "{pane}");
        assert!(pane.contains(HC_DOWNLOAD_URL), "{pane}");
        assert!(pane.contains("hc_path"), "{pane}");
        assert!(pane.contains("herdr-rtui --check"), "{pane}");
        assert!(pane.contains("only echoes (demo)"), "{pane}");
        assert!(s.terminals[0].output.last().unwrap().starts_with("demo$"));
        let s = missing_hc_snapshot(vec!["/run/x.sock — exists but failed: refused".into()], true);
        assert!(s.source.contains("not answering"), "{}", s.source);
        // Forced demo is not "hc missing".
        assert!(!demo_snapshot("--demo").hc_missing);
    }

    #[test]
    fn entry_decoding_is_defensive() {
        let e = entry_from(&json!({"id":"t7","status":"working"}));
        assert_eq!(e.label, "t7");
        assert_eq!(e.detail, "working");
        assert_eq!(e.address, "t7");
        // Schema shape: address + name + status object.
        let e = entry_from(&json!({
            "address":"t7","name":"reviewer",
            "status":{"state":"blocked"},"state":"live"
        }));
        assert_eq!(e.address, "t7");
        assert_eq!(e.label, "t7 reviewer");
        assert_eq!(e.detail, "blocked");
        assert_eq!(e.cwd, None);
        let e = entry_from(&json!({
            "address":"t8","cwd":"/tmp/project",
            "status":{"state":"working"}
        }));
        assert_eq!(e.cwd.as_deref(), Some("/tmp/project"));
        let e2 = entry_from(&json!({"weird":true}));
        assert_eq!(e2.label, "terminal");
    }

    #[test]
    fn read_result_decoding() {
        let lines = decode_read_result(
            &json!({"text":"one\ntwo\n","complete":true,"how":"screen"}),
        )
        .unwrap();
        assert_eq!(lines, vec!["one", "two"]);
        assert!(decode_read_result(&json!({"nope":1})).is_err());
        // #74 alt-screen: blank tail trimmed, all-blank = empty
        // (caller keeps last-good instead of blanking).
        let lines = decode_read_result(
            &json!({"text":"agent output\n\n   \n\n","complete":false}),
        )
        .unwrap();
        assert_eq!(lines, vec!["agent output"]);
        assert!(decode_read_result(&json!({"text":"\n \n\n"})).unwrap().is_empty());
        assert!(decode_read_result(&json!({"lines":["x","",""]})).unwrap() == vec!["x"]);
        // #74 centered agent UI: blank head trimmed too,
        // interior blanks (layout) preserved.
        let lines = decode_read_result(
            &json!({"text":"\n\n  logo\n\n  Ask anything\n\n\n","how":"screen"}),
        )
        .unwrap();
        assert_eq!(lines, vec!["  logo", "", "  Ask anything"]);
    }

    #[test]
    fn entry_status_and_machine_decoding() {
        // #74: status.state is its own field (sidebar badge).
        let e = entry_from(&json!({
            "address":"box/t3","name":"opencode",
            "status":{"state":"working"}
        }));
        assert_eq!(e.status.as_deref(), Some("working"));
        // #71: remote address prefix = owning machine.
        assert_eq!(e.machine.as_deref(), Some("box"));
        let e = entry_from(&json!({
            "address":"t1","machine":"laptop","status":"blocked"
        }));
        assert_eq!(e.status.as_deref(), Some("blocked"));
        assert_eq!(e.machine.as_deref(), Some("laptop"));
        // Machine record shapes are unverified live: defensive.
        let m = entry_from(&json!({"name":"box","connected":true}));
        assert_eq!(m.address, "box");
        assert_eq!(m.detail, "connected");
        let m = entry_from(&json!({"id":"box","reachable":false}));
        assert_eq!(m.detail, "unreachable");
    }

    #[test]
    fn machine_name_and_run_on_args() {
        assert!(valid_machine_name("box"));
        assert!(valid_machine_name("my-host_1.2"));
        for bad in ["", "-rf", "--on", "a/b", "a b", "a;rm", "../x"] {
            assert!(!valid_machine_name(bad), "{bad:?}");
        }
        assert_eq!(
            new_terminal_on_args("shell2", "box"),
            vec!["run", "--bg", "--name", "shell2", "--on", "box"]
        );
        // Rejected before any hc binary lookup/spawn.
        assert!(spawn_terminal_on(None, None, None, "shell2", Some("-rf")).is_err());
    }

    /// Mock hc socket: answers terminal.read / terminal.send and
    /// records the requests, so param names are pinned to the
    /// schema without a live core.
    #[cfg(unix)]
    #[test]
    fn mock_socket_read_and_send() {
        #[cfg(test)]
use std::io::BufRead;
use std::io::{BufReader, Write};
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir()
            .join(format!("rtui-hc-mock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hc.sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        chmod_private(&dir, &path);
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let req: Value = serde_json::from_str(&line).unwrap();
                let result = match req["method"].as_str() {
                    Some("terminal.read") => {
                        json!({"text":"$ ls\nfile.txt\n","complete":true,"how":"screen"})
                    }
                    Some("terminal.send") => json!({"turn":1}),
                    other => panic!("unexpected method {other:?}"),
                };
                requests.push(req);
                let mut w = stream;
                writeln!(w, "{}", json!({"jsonrpc":"2.0","id":1,"result":result}))
                    .unwrap();
            }
            requests
        });
        let snap = Snapshot {
            source: "hc connected (mock)".into(),
            live: true,
            terminals: Vec::new(),
            machines: Vec::new(),
            socket: Some(path.clone()),
            diagnostic: Vec::new(),
            hc_missing: false,
        };
        let lines = read_terminal(&snap, "t7").unwrap();
        assert_eq!(lines, vec!["$ ls", "file.txt"]);
        send_line(&path, "t7", "echo hi").unwrap();
        let requests = server.join().unwrap();
        assert_eq!(requests[0]["params"]["terminal"], "t7");
        // Screen-only (#74): lines > 0 makes hc stitch
        // alt-screen history (~25 s while an agent works).
        assert_eq!(requests[0]["params"]["lines"], 0);
        assert_eq!(requests[1]["params"]["terminal"], "t7");
        assert_eq!(requests[1]["params"]["text"], "echo hi");
        std::fs::remove_dir_all(&dir).ok();
    }
    /// Private dir+socket modes, as real hc creates them
    /// (0700 dir / 0770 socket) — connect_hc refuses others.
    #[cfg(unix)]
    fn chmod_private(dir: &Path, socket: &Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn session_name_allowlist_blocks_traversal() {
        for ok in ["default", "work", "work-1.2_x", "A9"] {
            assert!(valid_session_name(ok), "{ok}");
        }
        for bad in ["", "/abs/path", "../../x", "a/b", ".hidden", "-x",
                    "a..b", "..", "a b", "a:b", "é"] {
            assert!(!valid_session_name(bad), "{bad:?}");
        }
        assert!(!valid_session_name(&"a".repeat(65)));
        // Hostile session: no derived candidate may escape.
        let get = |var: &str| match var {
            "HOME" => Some("/home/u".into()),
            "XDG_RUNTIME_DIR" => Some("/run/user/1000".into()),
            "TMPDIR" => Some("/tmp".into()),
            "HC_SESSION" => Some("../../etc/passwd".into()),
            _ => None,
        };
        assert!(socket_candidates_from(None, None, &get, Some("1000")).is_empty());
        // Explicit socket override still honoured.
        let explicit = PathBuf::from("/tmp/hc.sock");
        assert_eq!(
            socket_candidates_from(Some(&explicit), Some("/abs"), &get, Some("1000")),
            vec![explicit]
        );
    }

    #[test]
    fn entry_multibyte_truncation_never_panics() {
        // Byte 60 straddles a multibyte char in the old &s[..60].
        let e = entry_from(&json!({"weird": "é".repeat(100)}));
        assert_eq!(e.label, "terminal");
        assert!(e.detail.chars().count() <= 61, "{}", e.detail);
        let e = entry_from(&json!({"address": "t1", "name": "é".repeat(500)}));
        assert!(e.label.chars().count() <= 257);
    }

    #[cfg(unix)]
    #[test]
    fn socket_validation_rejects_hostile_paths() {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir()
            .join(format!("rtui-hc-validate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Regular file is not a socket.
        let file = dir.join("file.sock");
        std::fs::write(&file, "x").unwrap();
        assert!(validate_socket_path(&file).is_err());
        // Symlink to a real socket is refused (lstat).
        let path = dir.join("hc.sock");
        let _ = std::fs::remove_file(&path);
        let _listener = UnixListener::bind(&path).unwrap();
        let link = dir.join("link.sock");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&path, &link).unwrap();
        chmod_private(&dir, &path);
        assert!(validate_socket_path(&link).is_err(), "symlink");
        assert!(validate_socket_path(&path).is_ok(), "private socket");
        // Others-write socket refused (others could connect).
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(validate_socket_path(&path).is_err(), "0777 socket");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o757)).unwrap();
        assert!(validate_socket_path(&path).is_err(), "0757 socket");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o770)).unwrap();
        assert!(validate_socket_path(&path).is_ok(), "0770 like real hc");
        // Unkernel try page: aarch64 hc leaves the socket at
        // the bind default 0755. Others have no write, so they
        // cannot connect — this live socket must be accepted.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(validate_socket_path(&path).is_ok(), "0755 unkernel hc");
        // Group/other-writable parent dir refused (swap attack).
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(validate_socket_path(&path).is_err(), "0777 parent");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Hostile peer: floods >4 MiB with no newline; rpc_call
    /// must refuse by size, not OOM/hang. Wrong id also refused.
    #[cfg(unix)]
    #[test]
    fn rpc_rejects_flood_and_wrong_id() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir()
            .join(format!("rtui-hc-flood-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hc.sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        chmod_private(&dir, &path);
        let server = std::thread::spawn(move || {
            // Conn 1: flood without newline.
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            let chunk = vec![b'x'; 64 * 1024];
            for _ in 0..96 {
                if stream.write_all(&chunk).is_err() { break; }
            }
            drop(stream);
            // Conn 2: reply with wrong id.
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            let _ = writeln!(stream, "{}", json!({"jsonrpc":"2.0","id":99,
                "result":{"terminals":[]}}));
        });
        let err = rpc_call(&path, "terminal.list", json!({}), 5_000).unwrap_err();
        assert!(err.contains("too long"), "{err}");
        let err = rpc_call(&path, "terminal.list", json!({}), 5_000).unwrap_err();
        assert!(err.contains("does not match"), "{err}");
        server.join().unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn notification_classification() {
        let ev = |s: &str| classify_notification(s);
        assert_eq!(
            ev(r#"{"jsonrpc":"2.0","method":"event","params":{"seq":42,"type":"status","terminal":"t7","data":{}}}"#),
            Some(LiveEvent::Changed("status".into()))
        );
        assert_eq!(
            ev(r#"{"jsonrpc":"2.0","method":"event","params":{"seq":43,"type":"created","terminal":"t8","data":{}}}"#),
            Some(LiveEvent::Changed("created".into()))
        );
        // Heartbeat: liveness only.
        assert_eq!(
            ev(r#"{"jsonrpc":"2.0","method":"heartbeat","params":{"seq":42}}"#),
            None
        );
        // Not displayed: no refresh churn.
        for kind in ["foreground", "size", "doc"] {
            let line = format!(
                r#"{{"jsonrpc":"2.0","method":"event","params":{{"seq":1,"type":"{kind}","terminal":"t7","data":{{}}}}}}"#
            );
            assert_eq!(ev(&line), None, "{kind}");
        }
        // Fell behind: refresh like any change.
        assert_eq!(
            ev(r#"{"jsonrpc":"2.0","method":"missed","params":{"seq":57,"terminals":[]}}"#),
            Some(LiveEvent::Changed("missed".into()))
        );
        assert_eq!(ev("not json"), None);
        assert_eq!(ev(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#), None);
    }

    #[test]
    fn backoff_doubles_and_caps() {
        let mut b = Duration::from_millis(500);
        b = next_backoff(b);
        assert_eq!(b, Duration::from_secs(1));
        for _ in 0..10 {
            b = next_backoff(b);
        }
        assert_eq!(b, Duration::from_secs(10));
    }

    /// Mock hc: subscribe reply, then notifications, then drop
    /// the connection; client must report Subscribed, relevant
    /// changes only, Disconnected, then reconnect and resubscribe.
    #[cfg(unix)]
    #[test]
    fn mock_socket_events_subscribe_and_reconnect() {
        #[cfg(test)]
use std::io::BufRead;
use std::io::{BufReader, Write};
        use std::os::unix::net::UnixListener;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let dir = std::env::temp_dir()
            .join(format!("rtui-hc-events-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hc.sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        chmod_private(&dir, &path);
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            // Connection 1: subscribe, notify, drop.
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            requests.push(serde_json::from_str::<Value>(&line).unwrap());
            let mut w = stream;
            writeln!(w, "{}", json!({"jsonrpc":"2.0","id":1,"result":
                {"seq":41,"terminals":[],"channel":null}})).unwrap();
            writeln!(w, "{}", json!({"jsonrpc":"2.0","method":"heartbeat",
                "params":{"seq":41}})).unwrap();
            writeln!(w, "{}", json!({"jsonrpc":"2.0","method":"event",
                "params":{"seq":42,"type":"status","terminal":"t7",
                "data":{"status":{"state":"blocked"}}}})).unwrap();
            writeln!(w, "{}", json!({"jsonrpc":"2.0","method":"event",
                "params":{"seq":43,"type":"foreground","terminal":"t7",
                "data":null}})).unwrap();
            writeln!(w, "{}", json!({"jsonrpc":"2.0","method":"missed",
                "params":{"seq":57,"terminals":[]}})).unwrap();
            drop(w);
            drop(reader);
            // Connection 2: the reconnect; subscribe again, hold
            // open until the client goes away (stop flag).
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            requests.push(serde_json::from_str::<Value>(&line).unwrap());
            let mut w = stream;
            writeln!(w, "{}", json!({"jsonrpc":"2.0","id":1,"result":
                {"seq":57,"terminals":[],"channel":null}})).unwrap();
            // Block until client disconnects.
            let mut sink = String::new();
            let _ = reader.read_line(&mut sink);
            requests
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let handle = spawn_events_with_backoff(
            path.clone(),
            tx,
            stop.clone(),
            Duration::from_millis(10),
        );
        let recv = |rx: &std::sync::mpsc::Receiver<LiveEvent>| {
            rx.recv_timeout(Duration::from_secs(5))
                .expect("event within 5s")
        };
        assert_eq!(recv(&rx), LiveEvent::Subscribed);
        assert_eq!(recv(&rx), LiveEvent::Changed("status".into()));
        // foreground filtered out; missed is next.
        assert_eq!(recv(&rx), LiveEvent::Changed("missed".into()));
        assert!(matches!(recv(&rx), LiveEvent::Disconnected(_)));
        // Reconnected + resubscribed automatically.
        assert_eq!(recv(&rx), LiveEvent::Subscribed);
        stop.store(true, Ordering::Relaxed);
        drop(rx);
        handle.join().unwrap();
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 2);
        for req in &requests {
            assert_eq!(req["method"], "events.subscribe");
            assert_eq!(req["params"], json!({}));
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn termux_socket_candidates() {
        let env = |pairs: &[(&str, &str)]| {
            let pairs: Vec<(String, String)> =
                pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            move |var: &str| pairs.iter().find(|(k, _)| k == var).map(|(_, v)| v.clone())
        };
        // Normal Termux env: TMPDIR == $PREFIX/tmp (deduped), no
        // /run/user candidate, HOME state dir last.
        let get = env(&[
            ("HOME", "/data/data/com.termux/files/home"),
            ("PREFIX", "/data/data/com.termux/files/usr"),
            ("TMPDIR", "/data/data/com.termux/files/usr/tmp"),
        ]);
        assert_eq!(
            socket_candidates_from(None, None, &get, Some("10123")),
            vec![
                PathBuf::from("/data/data/com.termux/files/usr/tmp/herdr-core/default.sock"),
                PathBuf::from(
                    "/data/data/com.termux/files/home/.local/state/herdr-core/default/default.sock"
                ),
            ]
        );
        // HOME/TMPDIR stripped: PREFIX alone still yields both.
        let get = env(&[("PREFIX", "/data/data/com.termux/files/usr")]);
        assert_eq!(
            socket_candidates_from(None, Some("work"), &get, Some("10123")),
            vec![
                PathBuf::from("/data/data/com.termux/files/usr/tmp/herdr-core/work.sock"),
                PathBuf::from(
                    "/data/data/com.termux/files/home/.local/state/herdr-core/work/work.sock"
                ),
            ]
        );
        // Desktop Linux unchanged: XDG, TMPDIR, /run/user, state.
        let get = env(&[("HOME", "/home/u"), ("XDG_RUNTIME_DIR", "/run/user/1000")]);
        assert_eq!(
            socket_candidates_from(None, None, &get, Some("1000")),
            vec![
                PathBuf::from("/run/user/1000/herdr-core/default.sock"),
                PathBuf::from("/home/u/.local/state/herdr-core/default/default.sock"),
            ]
        );
    }
    #[test]
    fn auto_launch_decision_and_command() {
        let missing = missing_hc_snapshot(vec![], false);
        let live = Snapshot { live: true, hc_missing: false, ..missing.clone() };
        assert!(should_auto_launch(false, true, &missing, false));
        assert!(!should_auto_launch(true, true, &missing, false), "--demo never launches");
        assert!(!should_auto_launch(false, false, &missing, false), "disabled");
        assert!(!should_auto_launch(false, true, &live, false), "already live");
        assert!(!should_auto_launch(false, true, &missing, true), "once per process");
        assert_eq!(
            launch_args("/bin/zsh"),
            vec!["run", "--bg", "--name", "shell", "/bin/zsh"]
        );
        let env = |pairs: &[(&str, &str)]| {
            let pairs: Vec<(String, String)> =
                pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            move |var: &str| pairs.iter().find(|(k, _)| k == var).map(|(_, v)| v.clone())
        };
        // Absolute $SHELL is honoured (#103) — spelled per
        // platform: /bin/fish is not absolute on Windows (no
        // drive prefix) and correctly falls back there (#187).
        #[cfg(unix)]
        assert_eq!(launch_shell(&env(&[("SHELL", "/bin/fish")])), "/bin/fish");
        #[cfg(windows)]
        {
            let ps = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
            assert_eq!(launch_shell(&env(&[("SHELL", ps)])), ps);
            assert_eq!(launch_shell(&env(&[("SHELL", "/bin/fish")])), "sh");
            // Drive-relative is not absolute either (#103).
            assert_eq!(launch_shell(&env(&[("SHELL", r"C:evil.exe")])), "sh");
        }
        assert_eq!(launch_shell(&env(&[])), "sh");
        assert_eq!(launch_shell(&env(&[("SHELL", "  ")])), "sh");
        // Relative/bare SHELL never executes (#103): use sh.
        assert_eq!(launch_shell(&env(&[("SHELL", "./evil")])), "sh");
        assert_eq!(launch_shell(&env(&[("SHELL", "-evil")])), "sh");
        assert_eq!(launch_shell(&env(&[("SHELL", "zsh")])), "sh");
    }

    #[cfg(unix)]
    fn fake_hc(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(dir).unwrap();
        // Private like real hc's socket dir (#81 validation).
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.join("hc");
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn find_hc_binary_order() {
        let dir = std::env::temp_dir()
            .join(format!("rtui-hc-find-{}", std::process::id()));
        let bin = fake_hc(&dir, "#!/bin/sh\nexit 0\n");
        let get = |pairs: &[(&str, &str)]| {
            let pairs: Vec<(String, String)> =
                pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            move |var: &str| pairs.iter().find(|(k, _)| k == var).map(|(_, v)| v.clone())
        };
        // Configured path wins; bare name searches PATH.
        assert_eq!(find_hc_binary_from(Some(&bin), &get(&[]), None), Some(bin.clone()));
        assert_eq!(
            find_hc_binary_from(None, &get(&[("PATH", dir.to_str().unwrap())]), None),
            Some(bin.clone())
        );
        // $HC_BIN beats PATH; explicit-but-missing does not fall through.
        assert_eq!(
            find_hc_binary_from(None, &get(&[
                ("HC_BIN", bin.to_str().unwrap()),
                ("PATH", "/nonexistent"),
            ]), None),
            Some(bin.clone())
        );
        assert_eq!(
            find_hc_binary_from(Some(Path::new("/nonexistent/hc")), &get(&[
                ("PATH", dir.to_str().unwrap()),
            ]), Some(&dir)),
            None
        );
        assert_eq!(find_hc_binary_from(None, &get(&[("PATH", "/nonexistent")]), None), None);
        // #123: `herdr-core` on PATH (upstream install name,
        // not renamed to `hc`) must be found for auto-launch.
        let core_dir = dir.join("corebin");
        let _ = fake_hc(&core_dir, "#!/bin/sh\nexit 0\n");
        let core = core_dir.join("herdr-core");
        std::fs::rename(dir.join("corebin/hc"), &core).unwrap();
        assert_eq!(
            find_hc_binary_from(None, &get(&[("PATH", core_dir.to_str().unwrap())]), None),
            Some(core)
        );
        // #112: beside the rtui binary / ~/.local/bin, PATH or not.
        assert_eq!(
            find_hc_binary_from(None, &get(&[("PATH", "/nonexistent")]), Some(&dir)),
            Some(bin.clone())
        );
        let home = dir.join("home");
        let local_bin = fake_hc(&home.join(".local/bin"), "#!/bin/sh\nexit 0\n");
        assert_eq!(
            find_hc_binary_from(None, &get(&[
                ("PATH", "/nonexistent"),
                ("HOME", home.to_str().unwrap()),
            ]), None),
            Some(local_bin)
        );
        // #103: relative/empty PATH entries and a relative HOME
        // are cwd-relative and never searched.
        for path in [".", "", "relative/bin", "./relative"] {
            assert_eq!(
                find_hc_binary_from(None, &get(&[("PATH", path)]), None),
                None,
                "PATH={path:?}"
            );
        }
        assert_eq!(
            find_hc_binary_from(
                None,
                &get(&[("PATH", "/nonexistent"), ("HOME", "relative/home")]),
                None,
            ),
            None
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Fake hc that records its invocation but creates no
    /// socket: auto-launch runs once, falls back to labelled
    /// demo, and a second call (refresh) does not re-spawn.
    #[cfg(unix)]
    #[test]
    fn auto_launch_fake_hc_once_then_demo() {
        let dir = std::env::temp_dir()
            .join(format!("rtui-hc-launch-{}", std::process::id()));
        let record = dir.join("invocations.txt");
        let bin = fake_hc(
            &dir,
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
                record.display()
            ),
        );
        let socket = dir.join("default.sock");
        let auto = AutoLaunch { enabled: true, hc_path: Some(bin) };
        let mut attempted = false;
        let snap = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_millis(300),
        );
        assert!(attempted);
        assert!(!snap.live && snap.hc_missing);
        assert!(snap.source.contains("auto-launched but socket not answering"), "{}", snap.source);
        let snap = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_millis(300),
        );
        assert!(!snap.live);
        let invocations = std::fs::read_to_string(&record).unwrap();
        assert_eq!(invocations.lines().count(), 1, "launched exactly once: {invocations}");
        assert!(invocations.starts_with("run --bg --name shell "), "{invocations}");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Fake hc that serves the socket (python3 unix-socket
    /// JSON-RPC stub): auto-launch connects to a real snapshot.
    #[cfg(unix)]
    #[test]
    fn auto_launch_fake_hc_connects() {
        let dir = std::env::temp_dir()
            .join(format!("rtui-hc-launch-live-{}", std::process::id()));
        let record = dir.join("invocations.txt");
        let pidfile = dir.join("server.pid");
        let script = format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$*\" >> '{record}'\n\
             python3 - \"$HC_SOCKET\" <<'PYEOF' &\n\
             import socket, sys, json, os\n\
             path = sys.argv[1]\n\
             try: os.unlink(path)\n\
             except OSError: pass\n\
             srv = socket.socket(socket.AF_UNIX)\n\
             srv.bind(path); os.chmod(path, 0o700); srv.listen(5)\n\
             for _ in range(10):\n\
             \x20   c, _ = srv.accept(); f = c.makefile('rw')\n\
             \x20   for line in f:\n\
             \x20       req = json.loads(line)\n\
             \x20       result = {{\"terminals\": [{{\"address\": \"t1\", \"name\": \"shell\", \"status\": {{\"state\": \"idle\"}}}}], \"machines\": []}} if req[\"method\"] == \"terminal.list\" else {{\"machines\": []}}\n\
             \x20       f.write(json.dumps({{\"jsonrpc\": \"2.0\", \"id\": req[\"id\"], \"result\": result}}) + \"\\n\"); f.flush()\n\
             \x20   c.close()\n\
             PYEOF\n\
             echo $! > '{pidfile}'\n\
             exit 0\n",
            record = record.display(),
            pidfile = pidfile.display(),
        );
        let bin = fake_hc(&dir, &script);
        let socket = dir.join("default.sock");
        let auto = AutoLaunch { enabled: true, hc_path: Some(bin) };
        let mut attempted = false;
        let snap = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_secs(5),
        );
        if let Ok(pid) = std::fs::read_to_string(&pidfile) {
            let _ = std::process::Command::new("kill")
                .arg(pid.trim())
                .status();
        }
        assert!(snap.live, "source: {} diagnostic: {:?}", snap.source, snap.diagnostic);
        assert!(snap.source.contains("auto-launched"), "{}", snap.source);
        assert_eq!(snap.terminals.len(), 1);
        assert_eq!(snap.terminals[0].label, "t1 shell");
        let invocations = std::fs::read_to_string(&record).unwrap();
        assert_eq!(invocations.lines().count(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn auto_launch_missing_or_failing_hc_is_demo_not_crash() {
        let dir = std::env::temp_dir()
            .join(format!("rtui-hc-launch-fail-{}", std::process::id()));
        let socket = dir.join("default.sock");
        // Missing binary: install guidance in the status source.
        let auto = AutoLaunch {
            enabled: true,
            hc_path: Some(PathBuf::from("/nonexistent/hc")),
        };
        let mut attempted = false;
        let snap = snapshot_with_auto_launch_wait(
            false, Some(&socket), None, &auto, &mut attempted,
            Duration::from_millis(300),
        );
        assert!(!snap.live && snap.hc_missing);
        assert!(snap.source.contains("install hc"), "{}", snap.source);
        // Failing binary: error in source, demo fallback.
        let bin = fake_hc(&dir, "#!/bin/sh\nexit 3\n");
        let auto = AutoLaunch { enabled: true, hc_path: Some(bin) };
        let mut attempted = false;
        let snap = snapshot_with_auto_launch_wait(
            false, Some(&socket), None, &auto, &mut attempted,
            Duration::from_millis(300),
        );
        assert!(!snap.live && snap.hc_missing);
        assert!(snap.source.contains("auto-launch failed"), "{}", snap.source);
        // Disabled / --demo: no attempt recorded.
        let auto = AutoLaunch { enabled: false, hc_path: None };
        let mut attempted = false;
        let snap = snapshot_with_auto_launch_wait(
            false, Some(&socket), None, &auto, &mut attempted,
            Duration::from_millis(300),
        );
        assert!(!snap.live && !attempted);
        let auto = AutoLaunch::default();
        let snap = snapshot_with_auto_launch_wait(
            true, Some(&socket), None, &auto, &mut attempted,
            Duration::from_millis(300),
        );
        assert!(!snap.live && !snap.hc_missing && !attempted);
        std::fs::remove_dir_all(&dir).ok();
    }

}
