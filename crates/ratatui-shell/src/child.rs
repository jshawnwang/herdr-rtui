//! `herdr.child({...})` host op (refs #812): a long-lived
//! child session for QuickJS mods — the streaming sibling of
//! one-shot [`crate::exec`]. A mod spawns an argv-only child
//! (no shell), writes LF-framed lines to its stdin, and gets
//! stdout/stderr lines plus one exit event back through the
//! host's event drain. Built for background agents/adapters
//! that speak JSONL over stdin/stdout; nothing here knows
//! any agent protocol.
//!
//! Trust model matches `exec` (#353/#119): an installed mod
//! is trusted code, the child inherits the real environment,
//! and `cwd` is honoured as given. Bounds are about
//! accidents: argv validation, a per-owner + global session
//! cap, a per-line cap with a named error (a line is never
//! truncated — a truncated JSON line is worse than a dead
//! child), a bounded event queue with backpressure (a
//! flooding child blocks on its pipe instead of growing
//! host memory), a bounded stdin queue, and clear refusal
//! in demo/`--snapshot`/`--check` (never spawn).
//!
//! Ownership: every session belongs to an owner string the
//! host derives from the mod session (`dock:<generation>`,
//! `overlay:<id>:<generation>`, `panel:<name>:<generation>`).
//! Hosts sweep with [`retain_owners`] each drain, so a hot
//! reload, mod switch, overlay close, panel close, or
//! daemon stop kills the process group — no orphans.
//! Windows has no process groups here: `kill` terminates
//! the direct child only (grandchildren UNVERIFIED there).

use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Live child sessions one mod session may hold.
pub const MAX_PER_OWNER: usize = 4;
/// Live child sessions process-wide.
pub const MAX_TOTAL: usize = 16;
/// Per-line cap, stdout and stderr (bytes, before the LF).
/// Matches the `exec` 8 MiB stream cap; an agent event line
/// past this is a bug, and it is named, never truncated.
pub const LINE_CAP: usize = 8 * 1024 * 1024;
/// Bounded host event queue. Reader threads block when it
/// is full (backpressure into the child's pipe), so a
/// flooding child cannot grow host memory without bound.
pub const EVENT_QUEUE_CAP: usize = 1024;
/// Bounded stdin queue (lines) per session.
pub const STDIN_QUEUE_CAP: usize = 64;
/// Grace between SIGTERM and SIGKILL to the process group.
const KILL_GRACE: Duration = Duration::from_secs(2);

const MAX_ARGS: usize = 256;
const MAX_COMMAND_LEN: usize = 4096;
const MAX_ARG_LEN: usize = 16_384;
const MAX_ARGV_BYTES: usize = 128 * 1024;
const MAX_CWD_LEN: usize = 4096;

/// Host-derived context for one child spawn. Nothing here
/// comes from the mod.
#[derive(Debug, Clone)]
pub struct ChildContext {
    /// Default cwd (selected terminal's cwd captured at
    /// submit, else process cwd); a relative `cwd`
    /// resolves against this, like `exec`.
    pub workdir: PathBuf,
    /// Live only, like `exec`: demo rejects and never spawns.
    pub live: bool,
}

/// One event for the host to deliver into JS. `kind` is
/// `line` / `stderr` / `exit`; `payload` is a JSON string
/// (the line as a JSON string, exit as a JSON object
/// `{code, signal, error}` with `null`s where unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildEvent {
    pub owner: String,
    pub child_id: u64,
    pub kind: String,
    pub payload: String,
}

enum StdinMsg {
    Line(String),
    Close,
}

struct Session {
    stdin_tx: std::sync::mpsc::SyncSender<StdinMsg>,
    pid: u32,
    exited: Arc<AtomicBool>,
}

struct Registry {
    sessions: HashMap<(String, u64), Arc<Session>>,
    events: VecDeque<ChildEvent>,
}

static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);
static EVENT_SPACE: Condvar = Condvar::new();

fn with_registry<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    let mut guard = REGISTRY.lock().unwrap();
    let registry = guard.get_or_insert_with(|| Registry {
        sessions: HashMap::new(),
        events: VecDeque::new(),
    });
    f(registry)
}

/// Push one event, blocking while the queue is full
/// (backpressure). Exit events bypass the cap: losing one
/// would hang the mod's session accounting forever, and
/// there is at most one per session.
fn push_event(event: ChildEvent) {
    let mut guard = REGISTRY.lock().unwrap();
    loop {
        let registry = guard.get_or_insert_with(|| Registry {
            sessions: HashMap::new(),
            events: VecDeque::new(),
        });
        if event.kind == "exit"
            || registry.events.len() < EVENT_QUEUE_CAP
        {
            registry.events.push_back(event);
            return;
        }
        guard = EVENT_SPACE.wait(guard).unwrap();
    }
}

/// Drain queued events whose owner starts with `prefix`
/// (hosts drain only their own surface: `dock:`,
/// `overlay:`, `panel:`), at most `limit`.
pub fn drain_events(prefix: &str, limit: usize) -> Vec<ChildEvent> {
    let out = with_registry(|registry| {
        let mut out = Vec::new();
        let mut kept = VecDeque::new();
        while let Some(event) = registry.events.pop_front() {
            if out.len() < limit && event.owner.starts_with(prefix) {
                out.push(event);
            } else {
                kept.push_back(event);
            }
        }
        registry.events = kept;
        out
    });
    if !out.is_empty() {
        EVENT_SPACE.notify_all();
    }
    out
}

/// Live sessions for one owner (tests + host accounting).
pub fn live_count(owner: &str) -> usize {
    with_registry(|registry| {
        registry
            .sessions
            .keys()
            .filter(|(o, _)| o == owner)
            .count()
    })
}

fn kill_group(pid: u32, hard: bool) {
    #[cfg(unix)]
    {
        // SAFETY: kill(2) with a negative pid targets the
        // process group the child leads (process_group(0)
        // at spawn). ESRCH (already gone) is fine.
        let signal = if hard { libc::SIGKILL } else { libc::SIGTERM };
        unsafe {
            libc::kill(-(pid as i32), signal);
        }
    }
    #[cfg(windows)]
    {
        // No process groups: taskkill /T takes the tree,
        // /F only on hard kill (after grace). Best effort;
        // already-gone is fine. Windows UNVERIFIED.
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T"]);
        if hard {
            cmd.arg("/F");
        }
        let _ = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (pid, hard);
    }
}

fn terminate(session: &Session) {
    if session.exited.load(Ordering::SeqCst) {
        return;
    }
    kill_group(session.pid, false);
    let pid = session.pid;
    let exited = session.exited.clone();
    std::thread::spawn(move || {
        std::thread::sleep(KILL_GRACE);
        if !exited.load(Ordering::SeqCst) {
            kill_group(pid, true);
        }
    });
}

/// Kill every session of one owner (mod unload/close).
pub fn kill_owner(owner: &str) {
    let sessions: Vec<Arc<Session>> = with_registry(|registry| {
        registry
            .sessions
            .iter()
            .filter(|((o, _), _)| o == owner)
            .map(|(_, s)| s.clone())
            .collect()
    });
    for session in sessions {
        terminate(&session);
    }
}

/// Kill sessions whose owner starts with `prefix` but is
/// not in `live` — the host sweep that makes hot reload /
/// switch / close leave no orphans. Returns how many
/// owners were swept.
pub fn retain_owners(prefix: &str, live: &[String]) -> usize {
    let stale: Vec<String> = with_registry(|registry| {
        let mut owners: Vec<String> = registry
            .sessions
            .keys()
            .map(|(o, _)| o.clone())
            .filter(|o| o.starts_with(prefix) && !live.contains(o))
            .collect();
        owners.sort();
        owners.dedup();
        owners
    });
    for owner in &stale {
        kill_owner(owner);
    }
    stale.len()
}

fn check_str(what: &str, s: &str, max: usize) -> Result<(), String> {
    if s.len() > max {
        return Err(format!("herdr.child: {what} over {max} chars"));
    }
    if s.contains('\0') {
        return Err(format!("herdr.child: {what} contains NUL"));
    }
    Ok(())
}

struct SpawnRequest {
    child_id: u64,
    command: String,
    args: Vec<String>,
    cwd: Option<String>,
}

fn parse_spawn(params_json: &str) -> Result<SpawnRequest, String> {
    let v: Value = serde_json::from_str(params_json)
        .map_err(|e| format!("herdr.child: bad request params: {e}"))?;
    let obj = v
        .as_object()
        .ok_or("herdr.child: request must be an object")?;
    for key in obj.keys() {
        if !["child", "command", "args", "cwd"].contains(&key.as_str()) {
            return Err(format!(
                "herdr.child: unknown field {key:?} rejected"
            ));
        }
    }
    let child_id = obj
        .get("child")
        .and_then(|c| c.as_u64())
        .filter(|id| *id > 0)
        .ok_or("herdr.child: child id must be a positive integer")?;
    let command = obj
        .get("command")
        .and_then(|c| c.as_str())
        .ok_or(
            "herdr.child({command, args?, cwd?}): command must be a string",
        )?
        .to_string();
    if command.is_empty() {
        return Err("herdr.child: command must not be empty".into());
    }
    check_str("command", &command, MAX_COMMAND_LEN)?;
    let mut args = Vec::new();
    if let Some(raw) = obj.get("args") {
        if !raw.is_null() {
            let arr = raw
                .as_array()
                .ok_or("herdr.child: args must be an array of strings")?;
            if arr.len() > MAX_ARGS {
                return Err(format!(
                    "herdr.child: args over {MAX_ARGS} entries"
                ));
            }
            let mut total = command.len();
            for arg in arr {
                let arg = arg.as_str().ok_or(
                    "herdr.child: args must be an array of strings",
                )?;
                check_str("arg", arg, MAX_ARG_LEN)?;
                total += arg.len();
                if total > MAX_ARGV_BYTES {
                    return Err(format!(
                        "herdr.child: command + args over {MAX_ARGV_BYTES} bytes"
                    ));
                }
                args.push(arg.to_string());
            }
        }
    }
    let mut cwd = None;
    if let Some(raw) = obj.get("cwd") {
        if !raw.is_null() {
            let raw = raw
                .as_str()
                .ok_or("herdr.child: cwd must be a string")?;
            if raw.is_empty() {
                return Err("herdr.child: cwd must not be empty".into());
            }
            check_str("cwd", raw, MAX_CWD_LEN)?;
            cwd = Some(raw.to_string());
        }
    }
    Ok(SpawnRequest {
        child_id,
        command,
        args,
        cwd,
    })
}

fn parse_child_ref(
    params_json: &str,
) -> Result<(u64, Option<String>), String> {
    let v: Value = serde_json::from_str(params_json)
        .map_err(|e| format!("herdr.child: bad request params: {e}"))?;
    let obj = v
        .as_object()
        .ok_or("herdr.child: request must be an object")?;
    let child_id = obj
        .get("child")
        .and_then(|c| c.as_u64())
        .filter(|id| *id > 0)
        .ok_or("herdr.child: child id must be a positive integer")?;
    let line = match obj.get("line") {
        Some(raw) => Some(
            raw.as_str()
                .ok_or("herdr.child: line must be a string")?
                .to_string(),
        ),
        None => None,
    };
    Ok((child_id, line))
}

fn session_for(
    owner: &str,
    child_id: u64,
) -> Result<Arc<Session>, String> {
    with_registry(|registry| {
        registry
            .sessions
            .get(&(owner.to_string(), child_id))
            .cloned()
    })
    .ok_or_else(|| {
        format!(
            "herdr.child: no live child session {child_id} \
             (already exited or killed)"
        )
    })
}

/// Spawn one child session for `owner`. Returns the ack
/// JSON for the host-request promise; lines/exit arrive
/// later through [`drain_events`].
pub fn spawn(
    owner: &str,
    params_json: &str,
    ctx: &ChildContext,
) -> Result<String, String> {
    if !ctx.live {
        return Err(
            "herdr.child is not available in demo (no live hc); \
             demo/snapshot/check never spawn"
                .into(),
        );
    }
    let req = parse_spawn(params_json)?;
    // Cap check + spawn + insert under one lock hold:
    // spawn is fast, and this keeps the caps exact under
    // concurrent host workers.
    let mut guard = REGISTRY.lock().unwrap();
    let registry = guard.get_or_insert_with(|| Registry {
        sessions: HashMap::new(),
        events: VecDeque::new(),
    });
    let mine = registry
        .sessions
        .keys()
        .filter(|(o, _)| o == owner)
        .count();
    if mine >= MAX_PER_OWNER {
        return Err(format!(
            "herdr.child: too many live child sessions for this mod \
             (max {MAX_PER_OWNER}); close or kill one first"
        ));
    }
    if registry.sessions.len() >= MAX_TOTAL {
        return Err(format!(
            "herdr.child: too many live child sessions \
             (max {MAX_TOTAL} process-wide)"
        ));
    }
    if registry
        .sessions
        .contains_key(&(owner.to_string(), req.child_id))
    {
        return Err(format!(
            "herdr.child: child session {} already live for this mod",
            req.child_id
        ));
    }
    let cwd = match &req.cwd {
        Some(raw) => {
            let path = PathBuf::from(raw);
            if path.is_absolute() {
                path
            } else {
                ctx.workdir.join(path)
            }
        }
        None => ctx.workdir.clone(),
    };
    let mut command = Command::new(&req.command);
    command
        .args(&req.args)
        .current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Own process group: kill/unload takes the whole
        // tree, never just the leader.
        command.process_group(0);
    }
    let mut child: Child = command.spawn().map_err(|e| {
        format!(
            "herdr.child: cannot start {:?}: {e}",
            req.command
        )
    })?;
    let pid = child.id();
    let stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let (stdin_tx, stdin_rx) =
        std::sync::mpsc::sync_channel::<StdinMsg>(STDIN_QUEUE_CAP);
    let exited = Arc::new(AtomicBool::new(false));
    let fatal: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let session = Arc::new(Session {
        stdin_tx,
        pid,
        exited: exited.clone(),
    });
    registry
        .sessions
        .insert((owner.to_string(), req.child_id), session.clone());
    drop(guard);

    // Stdin writer: one line + LF per message, flush each.
    std::thread::spawn(move || {
        let mut stdin = stdin;
        while let Ok(msg) = stdin_rx.recv() {
            match msg {
                StdinMsg::Line(line) => {
                    if stdin.write_all(line.as_bytes()).is_err()
                        || stdin.write_all(b"\n").is_err()
                        || stdin.flush().is_err()
                    {
                        break;
                    }
                }
                StdinMsg::Close => break,
            }
        }
        // Dropping stdin closes the pipe (graceful EOF).
    });

    let owner_owned = owner.to_string();
    let out_thread = {
        let owner = owner_owned.clone();
        let fatal = fatal.clone();
        let session = session.clone();
        std::thread::spawn(move || {
            read_lines(stdout, |line| match line {
                Line::Text(text) => {
                    push_event(ChildEvent {
                        owner: owner.clone(),
                        child_id: req.child_id,
                        kind: "line".into(),
                        payload: json!(text).to_string(),
                    });
                    true
                }
                Line::Fatal(error) => {
                    *fatal.lock().unwrap() = Some(error);
                    terminate(&session);
                    // Stop reading: no line after a fatal
                    // frame is ever delivered.
                    false
                }
            });
        })
    };
    let err_thread = {
        let owner = owner_owned.clone();
        std::thread::spawn(move || {
            read_lines(stderr, |line| {
                match line {
                    Line::Text(text) => push_event(ChildEvent {
                        owner: owner.clone(),
                        child_id: req.child_id,
                        kind: "stderr".into(),
                        payload: json!(text).to_string(),
                    }),
                    // Stderr is diagnostics: name the cap
                    // once per oversize line, keep draining.
                    Line::Fatal(error) => push_event(ChildEvent {
                        owner: owner.clone(),
                        child_id: req.child_id,
                        kind: "stderr".into(),
                        payload: json!(error).to_string(),
                    }),
                }
                true
            });
        })
    };

    // Waiter: exit event exactly once, after both streams
    // EOF so no line arrives after exit.
    std::thread::spawn(move || {
        let status = child.wait();
        exited.store(true, Ordering::SeqCst);
        // Main child gone: take any grandchildren still in
        // the group (they may hold the pipes open).
        kill_group(pid, false);
        let _ = out_thread.join();
        let _ = err_thread.join();
        with_registry(|registry| {
            registry
                .sessions
                .remove(&(owner_owned.clone(), req.child_id));
        });
        let (code, signal) = match &status {
            Ok(status) => {
                #[cfg(unix)]
                {
                    use std::os::unix::process::ExitStatusExt;
                    (status.code(), status.signal())
                }
                #[cfg(not(unix))]
                {
                    (status.code(), None::<i32>)
                }
            }
            Err(_) => (None, None),
        };
        let error = fatal.lock().unwrap().clone().or_else(|| {
            status.as_ref().err().map(|e| {
                format!("herdr.child: wait failed: {e}")
            })
        });
        push_event(ChildEvent {
            owner: owner_owned,
            child_id: req.child_id,
            kind: "exit".into(),
            payload: json!({
                "code": code,
                "signal": signal,
                "error": error,
            })
            .to_string(),
        });
    });

    Ok(json!({ "child": req.child_id, "pid": pid }).to_string())
}

/// Write one LF-framed line to the child's stdin. The
/// line must not contain LF/CR itself: one write is one
/// frame, the host adds the LF.
pub fn write(
    owner: &str,
    params_json: &str,
) -> Result<String, String> {
    let (child_id, line) = parse_child_ref(params_json)?;
    let line = line.ok_or("herdr.child: line is required")?;
    if line.contains('\n') || line.contains('\r') {
        return Err(
            "herdr.child: write(line) takes one line without \
             LF/CR; the host adds the LF frame"
                .into(),
        );
    }
    if line.len() > LINE_CAP {
        return Err(format!(
            "herdr.child: line over {LINE_CAP} bytes (cap)"
        ));
    }
    let session = session_for(owner, child_id)?;
    match session.stdin_tx.try_send(StdinMsg::Line(line)) {
        Ok(()) => Ok(json!({ "child": child_id }).to_string()),
        Err(std::sync::mpsc::TrySendError::Full(_)) => Err(format!(
            "herdr.child: stdin queue full (max {STDIN_QUEUE_CAP} \
             lines); the child is not reading"
        )),
        Err(std::sync::mpsc::TrySendError::Disconnected(_)) => Err(
            "herdr.child: stdin closed (child exited or close() \
             was called)"
                .into(),
        ),
    }
}

/// Close the child's stdin (graceful EOF). The child may
/// keep running and emitting lines until it exits.
pub fn close(
    owner: &str,
    params_json: &str,
) -> Result<String, String> {
    let (child_id, _) = parse_child_ref(params_json)?;
    let session = session_for(owner, child_id)?;
    let _ = session.stdin_tx.try_send(StdinMsg::Close);
    Ok(json!({ "child": child_id }).to_string())
}

/// Terminate the child's process group (SIGTERM, SIGKILL
/// after the grace period on Unix).
pub fn kill(
    owner: &str,
    params_json: &str,
) -> Result<String, String> {
    let (child_id, _) = parse_child_ref(params_json)?;
    let session = session_for(owner, child_id)?;
    terminate(&session);
    Ok(json!({ "child": child_id }).to_string())
}

enum Line {
    Text(String),
    Fatal(String),
}

/// LF framing only: split on `\n`, strip one optional
/// trailing `\r`, never split on Unicode line separators.
/// A final partial line at EOF is delivered as a line.
/// Oversize/invalid-UTF-8 stdout lines are Fatal (named,
/// never truncated); the caller decides kill vs marker.
fn read_lines(
    mut stream: impl Read,
    mut emit: impl FnMut(Line) -> bool,
) {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut discarding = false;
    loop {
        let n = match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        for &byte in &chunk[..n] {
            if byte == b'\n' {
                if discarding {
                    discarding = false;
                    buf.clear();
                    continue;
                }
                let mut line = std::mem::take(&mut buf);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if !emit(decode(line)) {
                    return;
                }
            } else if !discarding {
                buf.push(byte);
                if buf.len() > LINE_CAP {
                    if !emit(Line::Fatal(format!(
                        "herdr.child: line over {LINE_CAP} bytes \
                         (cap) — not truncated"
                    ))) {
                        return;
                    }
                    discarding = true;
                    buf.clear();
                }
            }
        }
    }
    if !discarding && !buf.is_empty() {
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
        if !buf.is_empty() {
            let _ = emit(decode(buf));
        }
    }
}

fn decode(line: Vec<u8>) -> Line {
    match String::from_utf8(line) {
        Ok(text) => Line::Text(text),
        Err(_) => Line::Fatal(
            "herdr.child: line is not valid UTF-8".into(),
        ),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Child tests share the global registry/queue; run
    /// them one at a time and drain only our owner prefix.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn ctx() -> ChildContext {
        ChildContext {
            workdir: std::env::temp_dir(),
            live: true,
        }
    }

    fn owner(name: &str) -> String {
        format!("test:{name}:{}", std::process::id())
    }

    fn collect_until_exit(
        owner: &str,
        timeout: Duration,
    ) -> Vec<ChildEvent> {
        let deadline = Instant::now() + timeout;
        let mut out = Vec::new();
        loop {
            out.extend(drain_events(owner, 4096));
            if out.iter().any(|e| e.kind == "exit") {
                // One last drain for anything queued ahead.
                out.extend(drain_events(owner, 4096));
                return out;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for exit; got {out:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn lines(events: &[ChildEvent], kind: &str) -> Vec<String> {
        events
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| {
                serde_json::from_str::<String>(&e.payload).unwrap()
            })
            .collect()
    }

    fn exit_payload(events: &[ChildEvent]) -> Value {
        let exit = events
            .iter()
            .find(|e| e.kind == "exit")
            .expect("exit event");
        serde_json::from_str(&exit.payload).unwrap()
    }

    #[test]
    fn fake_jsonl_in_order_partial_and_stdin() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let owner = owner("jsonl");
        // Fake JSONL child: echoes each stdin line wrapped,
        // first reply split across two writes (partial line
        // buffering), plus a stderr line and a CRLF line.
        let script = "printf '{\"n\":0}\\r\\n'; \
             echo oops >&2; \
             while IFS= read -r line; do \
               printf '{\"echo\":'; sleep 0.05; \
               printf '%s}\\n' \"$line\"; done";
        spawn(
            &owner,
            &json!({
                "child": 1, "command": "sh",
                "args": ["-c", script],
            })
            .to_string(),
            &ctx(),
        )
        .unwrap();
        write(
            &owner,
            &json!({"child": 1, "line": "{\"a\":1}"}).to_string(),
        )
        .unwrap();
        write(
            &owner,
            &json!({"child": 1, "line": "{\"b\":2}"}).to_string(),
        )
        .unwrap();
        // Unicode line separator inside a line must not split.
        write(
            &owner,
            &json!({"child": 1, "line": "x\u{2028}y"}).to_string(),
        )
        .unwrap();
        close(&owner, &json!({"child": 1}).to_string()).unwrap();
        let events =
            collect_until_exit(&owner, Duration::from_secs(10));
        assert_eq!(
            lines(&events, "line"),
            vec![
                "{\"n\":0}",
                "{\"echo\":{\"a\":1}}",
                "{\"echo\":{\"b\":2}}",
                "{\"echo\":x\u{2028}y}",
            ]
        );
        assert_eq!(lines(&events, "stderr"), vec!["oops"]);
        let exit = exit_payload(&events);
        assert_eq!(exit["code"], 0);
        assert_eq!(exit["error"], Value::Null);
        assert_eq!(
            events.iter().filter(|e| e.kind == "exit").count(),
            1,
            "exit reported exactly once"
        );
        assert_eq!(live_count(&owner), 0);
    }

    #[test]
    fn spawn_failure_and_demo_are_named() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let owner = owner("fail");
        let err = spawn(
            &owner,
            &json!({
                "child": 1,
                "command": "herdr-child-no-such-binary-812",
            })
            .to_string(),
            &ctx(),
        )
        .unwrap_err();
        assert!(err.contains("cannot start"), "{err}");
        let demo = ChildContext {
            live: false,
            ..ctx()
        };
        let err = spawn(
            &owner,
            &json!({"child": 2, "command": "sh", "args": ["-c", "true"]})
                .to_string(),
            &demo,
        )
        .unwrap_err();
        assert!(err.contains("never spawn"), "{err}");
        assert_eq!(live_count(&owner), 0);
    }

    #[test]
    fn oversize_line_is_named_fatal_never_truncated() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let owner = owner("oversize");
        // One line past the cap, then a normal line that
        // must never be delivered as a truncated frame.
        let script = format!(
            "head -c {} /dev/zero | tr '\\0' 'x'; echo; echo after; sleep 5",
            LINE_CAP + 1
        );
        spawn(
            &owner,
            &json!({
                "child": 1, "command": "sh",
                "args": ["-c", script],
            })
            .to_string(),
            &ctx(),
        )
        .unwrap();
        let events =
            collect_until_exit(&owner, Duration::from_secs(20));
        assert!(
            lines(&events, "line").is_empty(),
            "no truncated line delivered: {events:?}"
        );
        let exit = exit_payload(&events);
        let error = exit["error"].as_str().unwrap_or_default();
        assert!(error.contains("not truncated"), "{exit}");
    }

    #[test]
    fn flooding_child_is_bounded_by_queue() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let owner = owner("flood");
        spawn(
            &owner,
            &json!({
                "child": 1, "command": "sh",
                "args": ["-c", "i=0; while [ $i -lt 5000 ]; do echo line-$i; i=$((i+1)); done"],
            })
            .to_string(),
            &ctx(),
        )
        .unwrap();
        // Do not drain for a moment: the queue must stay
        // bounded (reader backpressures into the pipe).
        std::thread::sleep(Duration::from_millis(300));
        let queued = with_registry(|r| {
            r.events
                .iter()
                .filter(|e| e.owner == owner)
                .count()
        });
        assert!(
            queued <= EVENT_QUEUE_CAP,
            "queue bounded: {queued}"
        );
        let events =
            collect_until_exit(&owner, Duration::from_secs(20));
        let got = lines(&events, "line");
        assert_eq!(got.len(), 5000);
        assert_eq!(got.first().unwrap(), "line-0");
        assert_eq!(got.last().unwrap(), "line-4999");
    }

    #[test]
    fn cap_and_kill_owner_leave_no_orphan() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let owner = owner("cap");
        for id in 1..=(MAX_PER_OWNER as u64) {
            spawn(
                &owner,
                &json!({
                    "child": id, "command": "sh",
                    "args": ["-c", "sleep 30 & wait"],
                })
                .to_string(),
                &ctx(),
            )
            .unwrap();
        }
        let err = spawn(
            &owner,
            &json!({
                "child": 99, "command": "sh",
                "args": ["-c", "true"],
            })
            .to_string(),
            &ctx(),
        )
        .unwrap_err();
        assert!(err.contains("too many live"), "{err}");
        // Mod unload: kill_owner takes the whole group
        // (the background sleep included); sessions end.
        kill_owner(&owner);
        let deadline = Instant::now() + Duration::from_secs(10);
        while live_count(&owner) > 0 {
            assert!(Instant::now() < deadline, "orphan session left");
            std::thread::sleep(Duration::from_millis(10));
        }
        let events = drain_events(&owner, 4096);
        assert_eq!(
            events.iter().filter(|e| e.kind == "exit").count(),
            MAX_PER_OWNER
        );
    }

    #[test]
    fn retain_owners_sweeps_stale_generation() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let stale = format!("testgen:{}:1", std::process::id());
        let live = format!("testgen:{}:2", std::process::id());
        for (owner, id) in [(&stale, 1), (&live, 1)] {
            spawn(
                owner,
                &json!({
                    "child": id, "command": "sh",
                    "args": ["-c", "sleep 30"],
                })
                .to_string(),
                &ctx(),
            )
            .unwrap();
        }
        let prefix = format!("testgen:{}:", std::process::id());
        assert_eq!(retain_owners(&prefix, &[live.clone()]), 1);
        let deadline = Instant::now() + Duration::from_secs(10);
        while live_count(&stale) > 0 {
            assert!(Instant::now() < deadline, "stale not swept");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(live_count(&live), 1);
        kill_owner(&live);
        let _ = collect_until_exit(&live, Duration::from_secs(10));
        let _ = drain_events(&stale, 4096);
    }

    #[test]
    fn write_validation_and_exit_code() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let owner = owner("write");
        spawn(
            &owner,
            &json!({
                "child": 1, "command": "sh",
                "args": ["-c", "cat; exit 7"],
            })
            .to_string(),
            &ctx(),
        )
        .unwrap();
        let err = write(
            &owner,
            &json!({"child": 1, "line": "a\nb"}).to_string(),
        )
        .unwrap_err();
        assert!(err.contains("one line"), "{err}");
        close(&owner, &json!({"child": 1}).to_string()).unwrap();
        let events =
            collect_until_exit(&owner, Duration::from_secs(10));
        assert_eq!(exit_payload(&events)["code"], 7);
        // Write after exit is a named error, not a panic.
        let err = write(
            &owner,
            &json!({"child": 1, "line": "late"}).to_string(),
        )
        .unwrap_err();
        assert!(err.contains("no live child"), "{err}");
    }
}
