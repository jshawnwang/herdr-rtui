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
//!   DATA = raw terminal bytes both ways, RESIZE/CREDIT/CLOSE
//!   control it). The selected live terminal uses it (see
//!   attach.rs, #287); polling + `terminal.send` remains the
//!   labelled fallback.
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
//!   `&lt;session&gt;.sock`, else `$TMPDIR/herdr-core/…` (Termux: also
//!   `$PREFIX/tmp/herdr-core/…`, no `/run/user` there), else
//!   `/run/user/&lt;uid&gt;/herdr-core/…`, else the session state dir
//!   `~/.local/state/herdr-core/&lt;session&gt;/`.
//!   Session from `$HC_SESSION`, default `default` (docs/security.md).
//!
//! `terminals[]` entries are `Terminal` records in the schema
//! (`address` "t7", `name`, `status {state, ...}`, `state`, cols/
//! rows, …), but none of this has run against a live hc here, so
//! decoding stays defensive. Nothing here invents an RPC method.
//!
//! Principle: Honesty.
//! Class: generic-adoptable.
//! Boundary: upstream herdr-core RPC shapes and types stop at this adapter; rtui extensions are additive rtui.* labels.
//! Stock upstream: degrades honestly — stock hc works; fork-only features report unavailable with a next action.

use serde_json::Value;
use serde_json::json;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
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
    /// Root-process working directory (refs #497), when
    /// observed: hc reports `foreground {pid, cwd}` and
    /// the record `pid` (the root process); when they are
    /// equal, `foreground.cwd` IS the root cwd, exact and
    /// live (~500 ms). None while a foreground child runs
    /// (its internal cd must not move the pane) or when
    /// hc is too old to report either — grouping then
    /// falls back to the last observed root cwd (carried
    /// across refresh by the host), else launch `cwd`.
    pub root_cwd: Option<String>,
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
    /// Space instance id (refs #459) from the hc terminal
    /// label `rtui.space.id`, when present. With the
    /// `rtui.space.name` label (decoded into `space` above)
    /// this makes a space an instance: two spaces can share
    /// a workdir and a name. None = legacy terminal, grouped
    /// by record space / cwd folder / `main` as before.
    pub space_id: Option<String>,
    /// Custom pane display name (refs #497) from the hc
    /// terminal label `rtui.name`: display only, identity
    /// (address) never changes. None = record name/title.
    /// Clearing writes an empty label value, which hc
    /// removes (verified hc 0.1.23).
    pub name_override: Option<String>,
    /// Foreground process name from hc `foreground.name`
    /// (refs #525 Smart Esc), basename only, when reported.
    pub foreground_name: Option<String>,
    /// Foreground process is the terminal root process.
    pub foreground_is_root: bool,
    /// Root process id from the record `pid` (refs #533),
    /// when reported. Local process-tree agent detection
    /// walks descendants of this pid; remote panes skip it.
    pub root_pid: Option<u64>,
    /// Foreground process id from `foreground.pid`.
    pub foreground_pid: Option<u64>,
    /// Agent program detected behind a wrapper process
    /// (refs #533): filled by host enrichment from the
    /// local process tree + cmdline, never by hc decode.
    /// None = no known agent found (never guessed).
    pub agent_name: Option<String>,
}

/// hc terminal label keys carrying space identity (#459).
/// Verified hc 0.1.23: `terminal.list` records carry
/// `labels`, `hc run --label k=v` sets them at spawn, and
/// `terminal.label` / `hc label <t> k=v` updates them;
/// values accept spaces and unicode.
pub const SPACE_ID_LABEL: &str = "rtui.space.id";
pub const SPACE_NAME_LABEL: &str = "rtui.space.name";
/// hc terminal label carrying the custom pane name (#497).
pub const NAME_LABEL: &str = "rtui.name";

/// A label-carried space instance id is trusted only in a
/// tight shape (server data is untrusted, #81): 1-64 of
/// `[A-Za-z0-9._-]`, no leading `-`/`.` (flag/path safety
/// when it rides an argv again).
pub fn valid_space_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A space name that may ride a label / sidebar row:
/// trimmed, 1-64 chars, no control characters.
pub fn valid_space_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && name.chars().count() <= 64
        && !name.chars().any(|c| c.is_control())
}

#[derive(Debug, Clone, PartialEq)]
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
    /// Events feed disconnected: data may be stale.
    pub stale: bool,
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
    // /run/user/`<uid>` without a libc dep: read it from /proc/self.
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

/// Top-level `socket = "…"` from herdr-core's config.toml
/// text (upstream paths.rs: HC_SOCKET, else `socket` in
/// config, else the runtime dir). Minimal parse: only a
/// top-level string assignment before any `[section]`;
/// anything else is ignored, never an error here — the core
/// itself reports a broken config.
fn parse_core_config_socket(text: &str) -> Option<PathBuf> {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            break;
        }
        let Some(rest) = line.strip_prefix("socket") else {
            continue;
        };
        let Some(value) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim();
        // TOML basic/literal string; trailing comment allowed.
        let quote = value.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let inner = &value[quote.len_utf8()..];
        let end = inner.find(quote)?;
        let socket = &inner[..end];
        return (!socket.is_empty()).then(|| PathBuf::from(socket));
    }
    None
}

/// herdr-core config.toml path + its `socket` setting, if any
/// (${XDG_CONFIG_HOME:-~/.config}/herdr-core/config.toml,
/// upstream paths::config_path).
fn core_config_socket_from(
    get: &dyn Fn(&str) -> Option<String>,
) -> Option<(PathBuf, PathBuf)> {
    let config_home = get("XDG_CONFIG_HOME")
        .filter(|v| Path::new(v).is_absolute())
        .map(PathBuf::from)
        .or_else(|| {
            get("HOME")
                .filter(|v| Path::new(v).is_absolute())
                .map(|h| PathBuf::from(h).join(".config"))
        })?;
    let path = config_home.join("herdr-core/config.toml");
    let text = std::fs::read_to_string(&path).ok()?;
    parse_core_config_socket(&text).map(|socket| (path, socket))
}

fn socket_candidates_from(
    socket_override: Option<&std::path::Path>,
    session_override: Option<&str>,
    get: &dyn Fn(&str) -> Option<String>,
    uid: Option<&str>,
) -> Vec<PathBuf> {
    socket_candidates_traced_from(socket_override, session_override, get, uid)
        .into_iter()
        .map(|(path, _)| path)
        .collect()
}

/// Socket candidates with their source labels (`--debug`).
/// Order follows upstream herdr-core paths.rs first — the
/// one socket the core itself would choose:
///   explicit rtui socket setting, $HC_SOCKET, `socket` in
///   herdr-core config.toml, then the upstream runtime rule
///   ($XDG_RUNTIME_DIR/herdr-core/`<session>`.sock, else
///   /run/user/`<uid>`/… when that dir exists, else
///   ${XDG_STATE_HOME:-~/.local/state}/herdr-core/`<session>`/
///   `<session>`.sock).
/// Remaining locations are labelled rtui fallbacks: a core
/// started under a different environment (GUI vs ssh, where
/// XDG_RUNTIME_DIR differs) listens at one of those, and
/// probing an existing socket read-only with the same
/// validation is how an already-running core is found
/// instead of auto-launching a second one. Upstream's
/// chosen path always wins when it answers.
/// On Windows the derived candidate is hc's named pipe
/// (refs #719); Unix derived paths are as below.
/// Termux: $TMPDIR and $PREFIX/tmp are fallbacks, HOME may
/// derive from a Termux $PREFIX.
fn socket_candidates_traced_from(
    socket_override: Option<&std::path::Path>,
    session_override: Option<&str>,
    get: &dyn Fn(&str) -> Option<String>,
    uid: Option<&str>,
) -> Vec<(PathBuf, String)> {
    let session = session_override
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            get("HC_SESSION")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "default".into())
        });
    // Invalid session: explicit socket overrides still work,
    // but no derived path may be built from it (#81 traversal).
    let session_valid = valid_session_name(&session);
    let mut out: Vec<(PathBuf, String)> = Vec::new();
    let mut push = |p: PathBuf, label: &str| {
        if !out.iter().any(|(existing, _)| *existing == p) {
            out.push((p, label.to_string()));
        }
    };
    if let Some(p) = socket_override {
        push(p.to_path_buf(), "socket setting (--socket/settings)");
    }
    if let Some(p) = get("HC_SOCKET").filter(|v| !v.is_empty()) {
        push(PathBuf::from(p), "$HC_SOCKET");
    }
    if let Some((config_path, socket)) = core_config_socket_from(get) {
        push(
            socket,
            &format!("socket in {} (herdr-core config)", config_path.display()),
        );
    }
    #[cfg(unix)]
    if session_valid {
        let sock = format!("{session}.sock");
        let prefix = get("PREFIX").filter(|v| !v.is_empty()).map(PathBuf::from);
        let termux = prefix.as_deref().is_some_and(|p| {
            p.components().any(|c| c.as_os_str() == "com.termux")
                || p.ends_with("files/usr")
        });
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
        let state_socket = |state_home: &Path| {
            state_home
                .join("herdr-core")
                .join(&session)
                .join(&sock)
        };
        let xdg_state = get("XDG_STATE_HOME")
            .filter(|v| Path::new(v).is_absolute())
            .map(PathBuf::from);
        // Upstream chosen path (paths.rs + platform endpoints).
        let runtime = get("XDG_RUNTIME_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .map(|x| x.join("herdr-core").join(&sock));
        let run_user = if termux {
            None
        } else {
            uid.map(|uid| {
                PathBuf::from(format!("/run/user/{uid}"))
                    .join("herdr-core")
                    .join(&sock)
            })
        };
        let upstream = if let Some(p) = &runtime {
            Some((p.clone(), "upstream: $XDG_RUNTIME_DIR/herdr-core"))
        } else if let Some(p) = run_user
            .as_ref()
            .filter(|p| p.parent().is_some_and(|d| {
                d.parent().is_some_and(|run| run.is_dir())
            }))
        {
            Some((p.clone(), "upstream: /run/user/<uid>/herdr-core"))
        } else if let Some(state) = &xdg_state {
            Some((
                state_socket(state),
                "upstream: $XDG_STATE_HOME/herdr-core/<session>",
            ))
        } else {
            home.as_ref().map(|home| {
                (
                    state_socket(&home.join(".local/state")),
                    "upstream: ~/.local/state/herdr-core/<session>",
                )
            })
        };
        if let Some((path, label)) = upstream {
            push(path, label);
        }
        // Labelled fallbacks (core started under another env).
        if let Some(p) = runtime {
            push(p, "fallback: $XDG_RUNTIME_DIR/herdr-core");
        }
        if let Some(x) = get("TMPDIR").filter(|v| !v.is_empty()) {
            push(
                PathBuf::from(x).join("herdr-core").join(&sock),
                "fallback: $TMPDIR/herdr-core",
            );
        }
        if termux {
            if let Some(prefix) = &prefix {
                push(
                    prefix.join("tmp/herdr-core").join(&sock),
                    "fallback: Termux $PREFIX/tmp/herdr-core",
                );
            }
        }
        if let Some(p) = run_user {
            push(p, "fallback: /run/user/<uid>/herdr-core");
        }
        if let Some(state) = &xdg_state {
            push(
                state_socket(state),
                "fallback: $XDG_STATE_HOME/herdr-core/<session>",
            );
        }
        if let Some(home) = &home {
            push(
                state_socket(&home.join(".local/state")),
                "fallback: ~/.local/state/herdr-core/<session>",
            );
        }
    }
    #[cfg(windows)]
    if session_valid {
        let _ = uid;
        push(
            windows_pipe_candidate(&session, get("USERNAME").as_deref()),
            "upstream: hc connect endpoint (named pipe \\.\\pipe\\herdr-core-<user>-<session>.sock)",
        );
    }
    #[cfg(not(any(unix, windows)))]
    let _ = (session, session_valid, uid);
    out
}

/// hc's Windows pipe name (herdr-core platform::endpoints):
/// user = USERNAME filtered to ASCII alphanumeric.
fn windows_pipe_candidate(session: &str, username: Option<&str>) -> PathBuf {
    let user: String = username
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    PathBuf::from(format!(r"\\.\pipe\herdr-core-{user}-{session}.sock"))
}

#[allow(dead_code)]
/// Known interactive shells, single source (refs #546).
pub const SHELLS: &[&str] = &[
    "sh", "bash", "zsh", "tcsh", "csh", "fish", "dash", "ksh", "nu", "ash",
];

/// Shell-like argv guard: known shell name (login
/// `-tcsh` ok, path ok) and no `-c`/`--command`/script
/// argument. Flags like -i/-l/--login are shell-like;
/// a bare non-flag arg is a script, rejected.
pub fn foreground_is_interactive_shell(fg: &Value) -> bool {
    let argv: Vec<String> = fg.get("argv").and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let name = argv.first().map(|a| a.as_str())
        .or_else(|| fg.get("name").and_then(Value::as_str))
        .map(|n| n.rsplit('/').next().unwrap_or(n).trim_start_matches('-').to_lowercase());
    if !name.as_deref().is_some_and(|n| SHELLS.contains(&n)) {
        return false;
    }
    // No argv evidence: name alone is not shell-like
    // proof for a non-root foreground.
    if argv.is_empty() {
        return false;
    }
    for arg in &argv[1..] {
        if arg == "-c" || arg == "--command" || arg.starts_with("--command=")
            || (arg.starts_with('-') && !arg.starts_with("--")
                && arg[1..].contains('c') && arg.len() > 1
                && arg[1..].chars().all(|c| c.is_ascii_alphabetic())) {
            return false;
        }
        if !arg.starts_with('-') {
            return false; // script / file argument
        }
    }
    true
}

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
    // Root cwd (refs #497, #546 picked A): foreground
    // cwd when foreground IS root (pid equal) OR is a
    // known interactive shell with shell-like argv
    // regardless of pid — interactive shells fork a
    // subshell (foreground pid = root+4), so equality
    // alone left panes stuck at launch cwd. Nested
    // interactive shell cd moves the pane (documented);
    // `sh -c`/script/non-shell foreground never does.
    let root_pid = v.get("pid").and_then(Value::as_u64);
    let root_cwd = match v.get("foreground") {
        Some(fg) if fg.get("pid").and_then(Value::as_u64) == root_pid
            && root_pid.is_some()
            || foreground_is_interactive_shell(fg) =>
        {
            fg.get("cwd")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty() && !c.chars().any(char::is_control))
                .map(|c| truncate_chars(c, 4096))
        }
        _ => None,
    };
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
    // Space instance labels (#459) win over the legacy
    // record fields: the label name is the space's name,
    // the label id is its identity. An invalid id is
    // ignored (legacy grouping), never trusted raw.
    let labels = v.get("labels");
    let label_get = |k: &str| {
        labels
            .and_then(|l| l.get(k))
            .and_then(Value::as_str)
            .map(|s| truncate_chars(s.trim(), 128))
            .filter(|s| !s.is_empty())
    };
    let space_id = label_get(SPACE_ID_LABEL).filter(|id| valid_space_id(id));
    let space = label_get(SPACE_NAME_LABEL)
        .filter(|n| valid_space_name(n))
        .or_else(|| {
            get(&["space_name", "space", "workspace"])
                .map(|s| truncate_chars(s.trim(), 128))
                .filter(|s| !s.is_empty())
        });
    let name_override = label_get(NAME_LABEL)
        .filter(|n| valid_space_name(n));
    let foreground_name = v.get("foreground")
        .and_then(|fg| fg.get("name"))
        .and_then(Value::as_str)
        .map(|n| n.rsplit('/').next().unwrap_or(n).trim().trim_start_matches('-').to_string())
        .filter(|n| !n.is_empty() && !n.chars().any(char::is_control))
        .map(|n| truncate_chars(&n, 64));
    let foreground_pid = v.get("foreground")
        .and_then(|fg| fg.get("pid")).and_then(Value::as_u64);
    let foreground_is_root = root_pid.is_some() && foreground_pid == root_pid;
    Entry {
        space,
        space_id,
        name_override,
        foreground_name,
        foreground_is_root,
        root_pid,
        foreground_pid,
        agent_name: None,
        label: truncate_chars(&label, 256),
        detail: truncate_chars(&detail, 256),
        address: truncate_chars(&address, 256),
        output: Vec::new(),
        cwd,
        root_cwd,
        status,
        machine,
        read_error: None,
    }
}

/// Decode one `machine.list` record (refs #349). MachineView
/// carries name / target / id (permanent core id, token-like)
/// / host / state / key (member public key hex). The label is
/// the name only — host when the name is empty — and NEVER
/// id/key/target: terminal-shaped decoding prefixed the
/// token-like core id to the name, so an unconnected machine
/// read as a token. Address (spawn `--on`, copy) is likewise
/// name/host, the identifier `hc run --on` takes.
fn machine_entry_from(v: &Value) -> Entry {
    let get = |keys: &[&str]| -> Option<String> {
        keys.iter().find_map(|k| match v.get(*k) {
            Some(Value::String(s)) if !s.trim().is_empty() => {
                Some(s.trim().to_string())
            }
            _ => None,
        })
    };
    let label = get(&["name", "title", "host"])
        .unwrap_or_else(|| "machine".into());
    let address = if label == "machine" {
        String::new()
    } else {
        label.clone()
    };
    // State word drives dim/red vs connected styling; accept
    // status.state, bare state/status, connected/reachable.
    let status = v
        .get("status")
        .and_then(|s| s.get("state"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| get(&["state", "status"]))
        .map(|s| truncate_chars(s.trim(), 64))
        .filter(|s| !s.is_empty())
        .or_else(|| match (v.get("connected"), v.get("reachable")) {
            (Some(Value::Bool(true)), _) | (_, Some(Value::Bool(true))) => {
                Some("connected".into())
            }
            (Some(Value::Bool(false)), _) | (_, Some(Value::Bool(false))) => {
                Some("unreachable".into())
            }
            _ => None,
        });
    Entry {
        label: truncate_chars(&label, 256),
        detail: status.clone().unwrap_or_default(),
        address: truncate_chars(&address, 256),
        output: Vec::new(),
        cwd: None,
        root_cwd: None,
        name_override: None,
        status,
        machine: if address.is_empty() {
            None
        } else {
            Some(truncate_chars(&address, 128))
        },
        space: None,
        space_id: None,
        read_error: None,
        foreground_name: None,
        foreground_is_root: false,
        root_pid: None,
        foreground_pid: None,
        agent_name: None,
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

/// Windows transport (refs #719, superseding the pipe
/// client): spawn `hc connect` and speak the same plain /
/// framed protocol over its stdio — hc dials its own named
/// pipe and autostarts, like herdr-app. One child per
/// connection (v1 cost, stated): RPC calls are short-lived,
/// events/attach hold one child each. Callers gate spawning
/// on an existing-only probe (`hc server status`) or an
/// auto-launch decision, so demo/check/snapshot never launch
/// a core through this path.
#[cfg(windows)]
pub mod connect {
    use std::io::{self, Read, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Child, ChildStdin, Command, Stdio};
    use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Duration;

    /// Binary discovery found for this process (hc_path /
    /// core setting aware), set by snapshot/auto-launch/debug
    /// before any connect spawn.
    static CONNECT_BINARY: OnceLock<PathBuf> = OnceLock::new();

    pub fn set_connect_binary(binary: &Path) {
        let _ = CONNECT_BINARY.set(binary.to_path_buf());
    }

    pub fn connect_binary() -> Option<PathBuf> {
        CONNECT_BINARY
            .get()
            .cloned()
            .or_else(|| super::find_hc_binary(None, None))
    }

    struct Inner {
        child: Mutex<Option<Child>>,
        stdin: Mutex<ChildStdin>,
        rx: Mutex<Receiver<io::Result<Vec<u8>>>>,
        buf: Mutex<(Vec<u8>, usize)>,
        timeout: Mutex<Option<Duration>>,
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            if let Some(mut child) = self.child.lock().unwrap().take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    #[derive(Clone)]
    pub struct ConnectStream {
        inner: Arc<Inner>,
    }

    impl ConnectStream {
        pub fn spawn(binary: &Path, endpoint: &Path) -> io::Result<Self> {
            let mut cmd = Command::new(binary);
            cmd.arg("connect")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            // Endpoint identity is the pipe candidate path;
            // hc honours HC_SOCKET, HC_SESSION passes through.
            cmd.env("HC_SOCKET", endpoint);
            let mut child = cmd.spawn()?;
            let stdin = child.stdin.take().expect("piped stdin");
            let mut stdout = child.stdout.take().expect("piped stdout");
            let (tx, rx) = channel();
            std::thread::spawn(move || loop {
                let mut chunk = [0u8; 16 * 1024];
                match stdout.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx.send(Ok(chunk[..n].to_vec())).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        break;
                    }
                }
            });
            Ok(ConnectStream {
                inner: Arc::new(Inner {
                    child: Mutex::new(Some(child)),
                    stdin: Mutex::new(stdin),
                    rx: Mutex::new(rx),
                    buf: Mutex::new((Vec::new(), 0)),
                    timeout: Mutex::new(None),
                }),
            })
        }

        pub fn try_clone(&self) -> io::Result<Self> {
            Ok(self.clone())
        }

        pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
            *self.inner.timeout.lock().unwrap() = timeout;
            Ok(())
        }

        pub fn set_write_timeout(&self, _timeout: Option<Duration>) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for ConnectStream {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            {
                let mut buf = self.inner.buf.lock().unwrap();
                let (data, pos) = &mut *buf;
                if *pos < data.len() {
                    let n = (data.len() - *pos).min(out.len());
                    out[..n].copy_from_slice(&data[*pos..*pos + n]);
                    *pos += n;
                    if *pos == data.len() {
                        data.clear();
                        *pos = 0;
                    }
                    return Ok(n);
                }
            }
            let timeout = *self.inner.timeout.lock().unwrap();
            let rx = self.inner.rx.lock().unwrap();
            let msg = match timeout {
                Some(t) => match rx.recv_timeout(t) {
                    Ok(m) => m,
                    Err(RecvTimeoutError::Timeout) => {
                        return Err(io::Error::from(io::ErrorKind::WouldBlock))
                    }
                    Err(RecvTimeoutError::Disconnected) => return Ok(0),
                },
                None => match rx.recv() {
                    Ok(m) => m,
                    Err(_) => return Ok(0),
                },
            }?;
            let n = msg.len().min(out.len());
            out[..n].copy_from_slice(&msg[..n]);
            if n < msg.len() {
                let mut buf = self.inner.buf.lock().unwrap();
                *buf = (msg, n);
            }
            Ok(n)
        }
    }

    impl Write for ConnectStream {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.inner.stdin.lock().unwrap().write(data)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.inner.stdin.lock().unwrap().flush()
        }
    }
}

#[cfg(unix)]
pub type HcStream = std::os::unix::net::UnixStream;
#[cfg(windows)]
pub type HcStream = connect::ConnectStream;

/// Connect to hc: Unix socket (path ownership/mode + peer
/// uid validated, #81) or Windows `hc connect` child stdio
/// (hc dials its own pipe; refs #719). Read
/// timeout capped at 500 ms so callers can enforce an
/// overall deadline against a trickling peer (#81).
#[cfg(any(unix, windows))]
pub fn connect_hc(path: &Path, timeout: Duration) -> Result<HcStream, String> {
    #[cfg(unix)]
    let stream = {
        validate_socket_path(path).map_err(|e| format!("validate: {e}"))?;
        let stream = std::os::unix::net::UnixStream::connect(path)
            .map_err(|e| format!("connect: {e}"))?;
        if let Some(uid) = peer_uid(&stream) {
            let euid = unsafe { libc::geteuid() };
            if uid != euid {
                return Err(format!(
                    "peer-uid: hc peer uid {uid} != {euid} — refusing (possible fake hc)"
                ));
            }
        }
        stream
    };
    #[cfg(windows)]
    let stream = {
        let binary = connect::connect_binary().ok_or_else(|| {
            "connect: no hc binary found for `hc connect` — install hc, or set hc_path / $HC_BIN"
                .to_string()
        })?;
        connect::ConnectStream::spawn(&binary, path)
            .map_err(|e| format!("connect: spawn {} connect: {e}", binary.display()))?
    };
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
#[cfg(any(unix, windows))]
fn rpc_exchange(
    stream: &mut HcStream,
    reader: &mut LineReader,
    id: u64,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let req = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
    writeln!(stream, "{req}")
        .map_err(|e| format!("rpc {method}: write failed: {e}"))?;
    let deadline = std::time::Instant::now() + timeout;
    let line = loop {
        match reader
            .read_line()
            .map_err(|e| format!("rpc {method}: read failed: {e}"))?
        {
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
    let v: Value = serde_json::from_str(&line)
        .map_err(|e| format!("rpc {method}: reply is not JSON: {e}"))?;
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
    // Machines decode by name/host only, never id/key
    // (refs #349); terminals keep address+name labels.
    let decode: fn(&Value) -> Entry = if key == "machines" {
        machine_entry_from
    } else {
        entry_from
    };
    result
        .get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().take(MAX_ENTRIES).map(decode).collect())
        .unwrap_or_default()
}

#[cfg(any(unix, windows))]
fn rpc_over_socket(path: &PathBuf) -> Result<(Vec<Entry>, Vec<Entry>), String> {
    let timeout = Duration::from_millis(800);
    let mut stream = connect_hc(path, timeout)?;
    let mut reader = LineReader::new(
        stream
            .try_clone()
            .map_err(|e| format!("connect: clone failed: {e}"))?,
    );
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
#[cfg(any(unix, windows))]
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

/// No-transport stub (refs #535/#719): platforms with neither
/// Unix socket nor named pipe get the honest error shape.
#[cfg(not(any(unix, windows)))]
pub fn rpc_call(
    _path: &PathBuf,
    _method: &str,
    _params: Value,
    _timeout_ms: u64,
) -> Result<Value, String> {
    Err("hc transport not available on this platform".into())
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
    #[cfg(any(unix, windows))]
    {
        let result = rpc_call(
            path,
            "terminal.read",
            json!({"terminal": address, "lines": 0, "caller": "client:herdr-rtui"}),
            READ_TIMEOUT_MS,
        )?;
        return decode_read_result(&result);
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, address);
        Err("terminal.read: hc transport not available on this platform".into())
    }
}

/// Submit one line with `terminal.send` (paste + Enter; may wait
/// for a draft / quiet period, hence the long timeout — run this
/// off the UI thread).
pub fn send_line(socket: &PathBuf, address: &str, text: &str) -> Result<(), String> {
    #[cfg(any(unix, windows))]
    {
        rpc_call(
            socket,
            "terminal.send",
            json!({"terminal": address, "text": text, "caller": "client:herdr-rtui"}),
            65_000,
        )?;
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (socket, address, text);
        Err("terminal.send: hc transport not available on this platform".into())
    }
}

/// Press named keys with `terminal.keys` (enter, esc, tab,
/// up/down, ctrl+c, single chars; verified live against hc
/// 0.1.23). This is the recovery path when a full-screen
/// program swallows the Enter that follows a `terminal.send`
/// paste (paste-guard TUIs): a separate keys call submits /
/// interrupts where re-sending text only concatenates.
pub fn send_keys(socket: &PathBuf, address: &str, keys: &[&str]) -> Result<(), String> {
    #[cfg(any(unix, windows))]
    {
        rpc_call(
            socket,
            "terminal.keys",
            json!({"terminal": address, "keys": keys, "caller": "client:herdr-rtui"}),
            65_000,
        )?;
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (socket, address, keys);
        Err("terminal.keys: hc transport not available on this platform".into())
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
    /// Reach lease (refs #592 slice 2, fork hc
    /// `reach_events`): actor (None = unknown) reading
    /// (write=false) or co-working/writing target;
    /// start=false is lease end. Old cores never send it.
    Reach {
        actor: Option<String>,
        target: String,
        write: bool,
        start: bool,
    },
}

/// Event types that change what the sidebar/mod shows. `size`
/// and `doc` are not displayed, so they do not trigger a
/// refresh. `foreground` (~2/s while things change) does
/// (refs #497): a root-shell `cd` is a foreground change,
/// and the pane must move to its new space; the host
/// coalesces bursts into one re-snapshot per tick.
#[allow(dead_code)]
pub fn event_is_relevant(kind: &str) -> bool {
    matches!(
        kind,
        "created" | "lost" | "restarted" | "keep" | "finished"
            | "removed" | "status" | "turn" | "title" | "labels"
            | "foreground"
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
            if kind == "reach" {
                let p = v.get("params")?;
                let data = p.get("data")?;
                return Some(LiveEvent::Reach {
                    actor: data
                        .get("actor")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    target: p.get("terminal")?.as_str()?.to_string(),
                    write: data.get("op").and_then(Value::as_str)
                        == Some("write"),
                    start: data.get("phase").and_then(Value::as_str)
                        != Some("end"),
                });
            }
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
#[cfg(any(unix, windows))]
pub fn spawn_events(
    socket: PathBuf,
    tx: std::sync::mpsc::Sender<LiveEvent>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> std::thread::JoinHandle<()> {
    spawn_events_with_backoff(socket, tx, stop, EVENT_BACKOFF_START)
}

#[cfg(any(unix, windows))]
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
#[cfg(any(unix, windows))]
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
#[cfg(any(unix, windows))]
struct LineReader {
    inner: BufReader<HcStream>,
    partial: Vec<u8>,
}

#[cfg(any(unix, windows))]
impl LineReader {
    fn new(stream: HcStream) -> Self {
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
                    "  prefix c / v / -      new terminal / split beside/below (tree)".into(),
                    "  i / Enter             TYPE in this pane (COMMAND start)".into(),
                    "  j / k                 select a terminal on the left".into(),
                    "  prefix b              hide/show the left sidebar".into(),
                    "  prefix m              open a mod (docked right); None closes".into(),
                    "  prefix ?              keyboard shortcuts (status bar names your prefix)".into(),
                    "".into(),
                    "Demo typing echoes here; it is not sent anywhere.".into(),
                ],
                cwd: None,
                root_cwd: None,
                name_override: None,
                status: Some("working".into()),
                machine: None,
                space: Some("herdr-rtui".into()),
                space_id: None,
                read_error: None,
        foreground_name: None,
        foreground_is_root: false,
        root_pid: None,
        foreground_pid: None,
        agent_name: None,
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
                root_cwd: None,
                name_override: None,
                status: Some("blocked".into()),
                machine: None,
                space: Some("herdr-rtui".into()),
                space_id: None,
                read_error: None,
        foreground_name: None,
        foreground_is_root: false,
        root_pid: None,
        foreground_pid: None,
        agent_name: None,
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
                root_cwd: None,
                name_override: None,
                status: Some("idle".into()),
                machine: None,
                space: Some("scratch".into()),
                space_id: None,
                read_error: None,
        foreground_name: None,
        foreground_is_root: false,
        root_pid: None,
        foreground_pid: None,
        agent_name: None,
            },
        ],
        machines: vec![Entry {
            label: "this machine".into(),
            detail: "demo".into(),
            address: String::new(),
            output: Vec::new(),
            cwd: None,
            root_cwd: None,
        name_override: None,
            status: None,
            machine: None,
            space: None,
            space_id: None,
            read_error: None,
        foreground_name: None,
        foreground_is_root: false,
        root_pid: None,
        foreground_pid: None,
        agent_name: None,
        }],
        socket: None,
        diagnostic: vec![reason.to_string()],
        hc_missing: false, stale: false,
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
        "     and put `herdr-core`/`hc` on PATH (or in a usual".into(),
        "     install dir), or set \"core\" (upstream) / \"hc_path\"".into(),
        "     in settings.json to an existing herdr-core, then".into(),
        "     restart herdr-rtui".into(),
        "     (it auto-launches hc + a shell; no --demo needed).".into(),
    ]
}

fn no_shell_output(
    reason: &str,
    remedy: &[String],
    diagnostic: &[String],
) -> Vec<String> {
    let mut lines = vec![
        "(demo — no real shell: hc is not connected)".to_string(),
        reason.to_string(),
    ];
    lines.extend(remedy.iter().cloned());
    // The probe/auto-launch trace itself, capped: a one-line
    // reason left "existing core not found" undebuggable.
    // Full trace (env, other sessions, binary search,
    // captured hc output) is `herdr-rtui --debug`.
    if !diagnostic.is_empty() {
        lines.push("What was tried:".to_string());
        for d in diagnostic.iter().take(12) {
            lines.push(format!("  {d}"));
        }
        if diagnostic.len() > 12 {
            lines.push(format!(
                "  … {} more line(s) in --debug",
                diagnostic.len() - 12
            ));
        }
    }
    lines.extend([
        "Diagnose: herdr-rtui --debug  (full trace; --check = config + probe)"
            .to_string(),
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
        first.output = no_shell_output(reason, &remedy, &diagnostic);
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
    #[cfg(any(unix, windows))]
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
            // Named pipes have no filesystem entry to stat;
            // connect itself is the existence probe (#719).
            #[cfg(unix)]
            if !path.exists() {
                diagnostic.push(format!("{} — not found", path.display()));
                continue;
            }
            any_existed = true;
            // Windows probe is existing-only (refs #719):
            // `hc connect` autostarts, so never spawn it
            // until `hc server status` (existing-only on
            // Windows) proves a core is already running.
            // Auto-launch decides separately and starts the
            // server explicitly first.
            #[cfg(windows)]
            {
                let Some(binary) = connect::connect_binary() else {
                    diagnostic.push(
                        "no hc binary found for `hc connect` — install hc, or set hc_path / $HC_BIN"
                            .into(),
                    );
                    continue;
                };
                connect::set_connect_binary(&binary);
                let probe = run_hc_command_outcome(
                    &binary,
                    &["server".into(), "status".into()],
                    Some(&path),
                    session_override,
                    Some(HC_COMMAND_WAIT),
                );
                if !probe.ok {
                    diagnostic.push(format!(
                        "{} — no running core (hc server status: {})",
                        path.display(),
                        probe.detail
                    ));
                    continue;
                }
            }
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
                        hc_missing: false, stale: false,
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
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (socket_override, session_override);
        let mut snap = demo_snapshot(
            "no hc transport on this platform, demo only",
        );
        snap.diagnostic = vec!["no hc transport on this platform".into()];
        snap.hc_missing = true;
        snap
    }
}

/// Auto-launch settings (issue #33, reshaped refs #478):
/// when the TUI starts and no hc socket answers, start the
/// core first (`hc server start`, socket polled), open the
/// TUI, and create the first shell terminal asynchronously
/// behind a `starting shell…` placeholder pane — a slow
/// shell startup (heavy rc) must never block the UI or get
/// the core killed by a bounded wait. A live core with no
/// live terminal gets the same async first shell; a live
/// core with terminals is attached as-is. `--demo`,
/// `--check`, and `--snapshot` never launch;
/// reconnect/refresh never re-launches or duplicates the
/// first shell (the caller owns the once-per-process
/// `attempted` flag, set on the first TUI snapshot).
#[derive(Debug, Clone)]
pub struct AutoLaunch {
    pub enabled: bool,
    /// Configured hc binary (`hc_path` / `--hc-path`): a path,
    /// or a bare name searched on PATH. None = $HC_BIN, else
    /// `hc` on PATH.
    pub hc_path: Option<PathBuf>,
    /// Upstream settings.json `core` value + its source
    /// (config.rs): the core an existing herdr-app install
    /// chose. Discovery step after explicit hc_path/$HC_BIN.
    pub core: Option<String>,
    pub core_source: Option<String>,
}

impl Default for AutoLaunch {
    fn default() -> Self {
        AutoLaunch {
            enabled: true,
            hc_path: None,
            core: None,
            core_source: None,
        }
    }
}

/// Socket-poll budget after `hc server start` has exited:
/// the daemon creates its socket promptly, so silence past
/// this is a real failure, reported as such.
const SOCKET_POLL_WAIT: Duration = Duration::from_secs(5);
/// Cap on waiting for a still-running `hc server start`
/// (plus its socket) before opening in labelled demo with
/// the reason. The command is never killed at the cap —
/// if the core comes up later, refresh finds it live.
/// Terminal creation has no such cap: it runs async behind
/// a placeholder pane (refs #478).
const SERVER_START_CAP: Duration = Duration::from_secs(30);
/// Bounded wait for quick hc CLI commands (label/kill):
/// these talk to a live core and must not hang the UI.
const HC_COMMAND_WAIT: Duration = Duration::from_secs(5);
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
/// the cwd and are skipped (#103). Every step is appended to
/// `trace` so `--debug` shows the search, not just the result;
/// PATH misses are summarized (searched/skipped counts), not
/// one line per directory.
fn resolve_binary_traced(
    label: &str,
    candidate: &Path,
    path_var: Option<&str>,
    trace: &mut Vec<String>,
) -> Option<PathBuf> {
    if candidate.components().count() > 1 {
        let ok = is_executable(candidate);
        trace.push(format!(
            "{label}: {} — {}",
            candidate.display(),
            if ok { "executable" } else { "not found or not executable" }
        ));
        return ok.then(|| candidate.to_path_buf());
    }
    let name = candidate.display();
    let Some(path_var) = path_var else {
        trace.push(format!("{label}: `{name}` on PATH — PATH is unset"));
        return None;
    };
    #[cfg(unix)]
    let sep = ':';
    #[cfg(not(unix))]
    let sep = ';';
    let mut searched = 0usize;
    let mut skipped = 0usize;
    for dir in path_var.split(sep) {
        if !Path::new(dir).is_absolute() {
            skipped += 1;
            continue;
        }
        searched += 1;
        let p = PathBuf::from(dir).join(candidate);
        if is_executable(&p) {
            trace.push(format!(
                "{label}: `{name}` on PATH — found {}",
                p.display()
            ));
            return Some(p);
        }
    }
    trace.push(format!(
        "{label}: `{name}` on PATH — not found \
         ({searched} absolute dir(s) searched, {skipped} relative/empty skipped)"
    ));
    None
}

/// Result of the hc binary search plus its trace (`--debug`).
#[derive(Debug, Clone)]
pub struct BinarySearch {
    pub found: Option<PathBuf>,
    pub trace: Vec<String>,
}

/// Find the hc binary, upstream herdr-app order with rtui
/// extensions labelled in the trace: hc_path, $HC_BIN,
/// settings `core`, HERDR_CORE_DIRS, PATH + usual dirs,
/// beside-exe bundled, login-shell PATH. An explicit-but-
/// missing hc_path/$HC_BIN does not fall through — the user
/// named that one; upstream `core` does fall through.
/// The trace is the same search, narrated; there is no second
/// implementation for `--debug` to drift from.
pub fn find_hc_binary_traced(
    configured: Option<&Path>,
    core: Option<&str>,
    core_source: Option<&str>,
) -> BinarySearch {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    find_hc_binary_trace_from(
        configured,
        core,
        core_source,
        &|v| std::env::var(v).ok(),
        exe_dir.as_deref(),
        &login_shell_path_cached,
    )
}

pub fn find_hc_binary(
    configured: Option<&Path>,
    core: Option<&str>,
) -> Option<PathBuf> {
    find_hc_binary_traced(configured, core, None).found
}

#[cfg(test)]
fn find_hc_binary_from(
    configured: Option<&Path>,
    get: &dyn Fn(&str) -> Option<String>,
    exe_dir: Option<&Path>,
) -> Option<PathBuf> {
    find_hc_binary_trace_from(configured, None, None, get, exe_dir, &|| None)
        .found
}

/// `hc X.Y.Z` if this binary is herdr-core and runs
/// (upstream core_bin::version: some window managers ship an
/// unrelated `hc`). Bounded: upstream has no timeout here;
/// rtui caps it so discovery cannot hang startup.
pub fn hc_version(bin: &Path) -> Option<String> {
    let outcome = run_hc_command_outcome(
        bin,
        &["--version".to_string()],
        None,
        None,
        Some(Duration::from_secs(2)),
    );
    let text = outcome.stdout.trim().to_string();
    (outcome.ok && text.starts_with("hc ")).then_some(text)
}

/// Expand a leading `~/` against HOME (upstream expand()).
fn expand_tilde(p: &str, home: Option<&Path>) -> PathBuf {
    match (p.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(p),
    }
}

/// File names tried in each directory, upstream order:
/// `herdr-core` before `hc` (core_bin::names).
fn core_names(dir: &Path) -> [PathBuf; 2] {
    let exe = std::env::consts::EXE_SUFFIX;
    [
        dir.join(format!("herdr-core{exe}")),
        dir.join(format!("hc{exe}")),
    ]
}

/// Where herdr-core gets installed (upstream
/// core_bin::usual_dirs): its own installer and Herdr 1.x's
/// (~/.local/bin), Homebrew, mise, Nix, cargo; macOS bundle
/// dirs; Windows Programs dir. Home-based entries need an
/// absolute HOME (#103); system dirs are always listed.
fn usual_dirs(home: Option<&Path>, get: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    if cfg!(windows) {
        let local = get("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| home.map(|h| h.join("AppData/Local")));
        let mut dirs = Vec::new();
        if let Some(local) = local {
            dirs.push(local.join("Programs/herdr-core"));
        }
        if let Some(home) = home {
            dirs.push(home.join(".cargo/bin"));
        }
        return dirs;
    }
    let mut dirs = Vec::new();
    if let Some(home) = home {
        dirs.push(home.join(".local/bin"));
    }
    dirs.push(PathBuf::from("/opt/homebrew/bin"));
    dirs.push(PathBuf::from("/usr/local/bin"));
    if let Some(home) = home {
        dirs.push(home.join(".local/share/mise/shims"));
        dirs.push(home.join(".nix-profile/bin"));
    }
    dirs.push(PathBuf::from("/run/current-system/sw/bin"));
    if let Some(home) = home {
        dirs.push(home.join(".cargo/bin"));
        if cfg!(target_os = "macos") {
            dirs.push(home.join(".local/share/herdr-core/current/Contents/MacOS"));
            // Older installers placed the bundle directly in herdr-core.
            dirs.push(home.join(".local/share/herdr-core/Herdr Core.app/Contents/MacOS"));
        }
    }
    dirs
}

/// First candidate in `dirs` (upstream names per dir) that is
/// a file and answers `--version` as hc. Existing-but-wrong
/// candidates are traced individually; misses are summarized
/// by the caller.
fn pick_in_dirs(
    label: &str,
    dirs: &[PathBuf],
    trace: &mut Vec<String>,
) -> Option<PathBuf> {
    for dir in dirs {
        for candidate in core_names(dir) {
            if !candidate.is_file() {
                continue;
            }
            match hc_version(&candidate) {
                Some(version) => {
                    trace.push(format!(
                        "{label}: {} — {version}",
                        candidate.display()
                    ));
                    return Some(candidate);
                }
                None => trace.push(format!(
                    "{label}: {} — exists but --version does not say `hc …` (skipped)",
                    candidate.display()
                )),
            }
        }
    }
    None
}

/// Absolute dirs on a PATH-like value; relative/empty entries
/// are cwd-relative and skipped (#103, deliberate divergence
/// from upstream split_paths).
fn absolute_dirs(path_var: &str) -> (Vec<PathBuf>, usize) {
    #[cfg(unix)]
    let sep = ':';
    #[cfg(not(unix))]
    let sep = ';';
    let mut dirs = Vec::new();
    let mut skipped = 0usize;
    for dir in path_var.split(sep) {
        if Path::new(dir).is_absolute() {
            dirs.push(PathBuf::from(dir));
        } else {
            skipped += 1;
        }
    }
    (dirs, skipped)
}

/// The PATH inside the login-shell probe's frame (upstream
/// login_path_answer): a chatty profile prints around it,
/// and a shell that doesn't speak sh answers an error,
/// nothing, or `$PATH` literally.
fn login_path_answer(out: &str) -> Option<String> {
    let (_, rest) = out.split_once("herdr-path[")?;
    let (path, _) = rest.rsplit_once("]herdr-path")?;
    (!path.is_empty() && path != "$PATH").then(|| path.to_string())
}

/// The PATH the person's login shell sets up, or None if it
/// doesn't answer quickly (upstream login_shell_path, 3 s
/// cap). A GUI/launcher-started process doesn't inherit it.
/// rtui divergence: $SHELL must be absolute (#103), else
/// /bin/sh; upstream runs $SHELL as-is.
fn login_shell_path_from(get: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if cfg!(windows) {
        return None;
    }
    let shell = get("SHELL")
        .filter(|v| Path::new(v.trim()).is_absolute())
        .unwrap_or_else(|| "/bin/sh".into());
    let outcome = run_hc_command_outcome(
        Path::new(shell.trim()),
        &[
            "-lc".to_string(),
            "printf 'herdr-path[%s]herdr-path' \"$PATH\"".to_string(),
        ],
        None,
        None,
        Some(Duration::from_secs(3)),
    );
    if !outcome.ok {
        return None;
    }
    login_path_answer(&outcome.stdout)
}

/// Login-shell PATH, probed at most once per process
/// (discovery runs on --check, TUI startup, new-terminal).
fn login_shell_path_cached() -> Option<String> {
    static CACHE: std::sync::OnceLock<Option<String>> =
        std::sync::OnceLock::new();
    CACHE
        .get_or_init(|| login_shell_path_from(&|v| std::env::var(v).ok()))
        .clone()
}

#[allow(clippy::too_many_arguments)]
fn find_hc_binary_trace_from(
    configured: Option<&Path>,
    core: Option<&str>,
    core_source: Option<&str>,
    get: &dyn Fn(&str) -> Option<String>,
    exe_dir: Option<&Path>,
    login_path: &dyn Fn() -> Option<String>,
) -> BinarySearch {
    // Discovery follows upstream herdr-app core_bin::find_host
    // (pinned in docs/upstream-alignment.md), with rtui
    // extensions first/last and labelled as such:
    //   0. hc_path / $HC_BIN (rtui extension, explicit: no
    //      fall-through when unusable)
    //   1. settings.json `core` (upstream; falls through)
    //   2. HERDR_CORE_DIRS (upstream test override: replaces
    //      PATH/usual/login-shell)
    //   3. quick places: PATH dirs, then usual install dirs
    //      (upstream; per dir herdr-core before hc, and a
    //      candidate counts only if --version says `hc …`)
    //   4. beside herdr-rtui (rtui bundled core, #127)
    //   5. login-shell PATH (upstream, slow: only if quick
    //      places have none)
    let path_var = get("PATH");
    let home = get("HOME")
        .filter(|v| Path::new(v).is_absolute())
        .map(PathBuf::from);
    let mut trace = Vec::new();
    let done = |found: Option<PathBuf>, trace: Vec<String>| BinarySearch {
        found,
        trace,
    };
    if let Some(p) = configured {
        let found = resolve_binary_traced(
            "hc_path (settings/--hc-path, rtui extension)",
            p,
            path_var.as_deref(),
            &mut trace,
        );
        if found.is_none() {
            trace.push(
                "hc_path is set but unusable — not falling through \
                 (fix or unset it)"
                    .into(),
            );
        }
        return done(found, trace);
    }
    trace.push("hc_path (settings/--hc-path, rtui extension): not set".into());
    if let Some(p) = get("HC_BIN").filter(|v| !v.is_empty()) {
        let found =
            resolve_binary_traced("$HC_BIN", Path::new(&p), path_var.as_deref(), &mut trace);
        if found.is_none() {
            trace.push(
                "$HC_BIN is set but unusable — not falling through \
                 (fix or unset it)"
                    .into(),
            );
        }
        return done(found, trace);
    }
    trace.push("$HC_BIN: not set".into());

    // 1. Upstream settings `core`.
    match core.filter(|c| !c.trim().is_empty()) {
        Some(core) => {
            let candidate = expand_tilde(core.trim(), home.as_deref());
            let label = format!(
                "core setting ({})",
                core_source.unwrap_or("settings.json")
            );
            if candidate.is_file() {
                match hc_version(&candidate) {
                    Some(version) => {
                        trace.push(format!(
                            "{label}: {} — {version}",
                            candidate.display()
                        ));
                        return done(Some(candidate), trace);
                    }
                    None => trace.push(format!(
                        "{label}: {} — exists but --version does not say `hc …`; \
                         falling through (upstream behavior)",
                        candidate.display()
                    )),
                }
            } else {
                trace.push(format!(
                    "{label}: {} — not found; falling through (upstream behavior)",
                    candidate.display()
                ));
            }
        }
        None => trace.push("core setting (settings.json): not set".into()),
    }

    // Beside-exe bundled core (rtui extension), checked after
    // the upstream places it must not shadow, and as the only
    // fallback when HERDR_CORE_DIRS replaces them.
    let beside_exe = |trace: &mut Vec<String>| -> Option<PathBuf> {
        match exe_dir {
            Some(dir) => {
                let found =
                    pick_in_dirs("beside herdr-rtui (bundled, rtui extension)", &[dir.to_path_buf()], trace);
                if found.is_none() {
                    trace.push(format!(
                        "beside herdr-rtui (bundled, rtui extension): no hc in {}",
                        dir.display()
                    ));
                }
                found
            }
            None => {
                trace.push("beside herdr-rtui: exe dir unknown".into());
                None
            }
        }
    };

    // 2. HERDR_CORE_DIRS replaces PATH/usual/login (upstream).
    if let Some(dirs_var) = get("HERDR_CORE_DIRS") {
        let (dirs, skipped) = absolute_dirs(&dirs_var);
        trace.push(format!(
            "HERDR_CORE_DIRS: {} dir(s) (replaces PATH/usual/login-shell; \
             {skipped} relative/empty skipped)",
            dirs.len()
        ));
        if let Some(found) = pick_in_dirs("HERDR_CORE_DIRS", &dirs, &mut trace) {
            return done(Some(found), trace);
        }
        trace.push("HERDR_CORE_DIRS: no usable hc".into());
        let found = beside_exe(&mut trace);
        return done(found, trace);
    }
    trace.push("HERDR_CORE_DIRS: not set".into());

    // 3. Quick places: PATH, then usual install dirs.
    let (path_dirs, skipped) = match &path_var {
        Some(p) => absolute_dirs(p),
        None => (Vec::new(), 0),
    };
    trace.push(format!(
        "PATH: {} absolute dir(s) searched ({skipped} relative/empty skipped)",
        path_dirs.len()
    ));
    if let Some(found) = pick_in_dirs("PATH", &path_dirs, &mut trace) {
        return done(Some(found), trace);
    }
    trace.push("PATH: no usable hc".into());
    let usual = usual_dirs(home.as_deref(), get);
    trace.push(format!(
        "usual install dirs: {}",
        usual
            .iter()
            .map(|d| d.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    ));
    if let Some(found) = pick_in_dirs("usual dirs", &usual, &mut trace) {
        return done(Some(found), trace);
    }
    trace.push("usual install dirs: no usable hc".into());

    // 4. Bundled beside rtui.
    if let Some(found) = beside_exe(&mut trace) {
        return done(Some(found), trace);
    }

    // 5. Login-shell PATH (slow; only when quick places miss).
    match login_path() {
        Some(login) => {
            let (dirs, skipped) = absolute_dirs(&login);
            trace.push(format!(
                "login-shell PATH: {} absolute dir(s) searched \
                 ({skipped} relative/empty skipped)",
                dirs.len()
            ));
            if let Some(found) =
                pick_in_dirs("login-shell PATH", &dirs, &mut trace)
            {
                return done(Some(found), trace);
            }
            trace.push("login-shell PATH: no usable hc".into());
        }
        None => trace.push(
            "login-shell PATH: no answer within 3s (or Windows)".into(),
        ),
    }
    done(None, trace)
}

/// The shell for the default terminal: SHELL when it is an
/// absolute path (e.g. /bin/zsh), else `sh`. A relative or
/// bare SHELL would resolve against the cwd/PATH (#103), so
/// it is never executed.
fn launch_shell(get: &dyn Fn(&str) -> Option<String>) -> String {
    if cfg!(windows) {
        // First shell on Windows (refs #719): absolute
        // PowerShell when present in the usual place, else
        // %ComSpec% (cmd.exe), never a cwd-relative name.
        let root = get("SystemRoot")
            .map(|v| v.trim().to_string())
            .filter(|v| Path::new(v).is_absolute())
            .unwrap_or_else(|| r"C:\Windows".into());
        let ps = format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe");
        if Path::new(&ps).is_file() {
            return ps;
        }
        return get("ComSpec")
            .map(|v| v.trim().to_string())
            .filter(|v| Path::new(v).is_absolute())
            .unwrap_or_else(|| format!(r"{root}\System32\cmd.exe"));
    }
    get("SHELL")
        .map(|v| v.trim().to_string())
        .filter(|v| Path::new(v).is_absolute())
        .unwrap_or_else(|| "sh".into())
}

/// Honest no-transport reason (refs #719): when discovery
/// found a binary, never say "install hc" — name the found
/// binary and the real blocker.
fn transport_unavailable_reason(binary: Option<&Path>) -> String {
    match binary {
        Some(b) => format!(
            "hc binary found ({}) but no hc transport on this platform — auto-launch unavailable here",
            b.display()
        ),
        None => "hc not found — install hc, or set hc_path / $HC_BIN".into(),
    }
}

/// Command construction, pure for tests:
/// `hc run --bg --name shell <shell>`.
fn launch_args(shell: &str) -> Vec<String> {
    new_terminal_args("shell", shell, None)
}

/// `hc run --bg --name <name> [--cwd <cwd>] <shell>`
/// (#78 new pane; #427 stack pane inherits the origin
/// pane's cwd). A non-absolute or control-char cwd is
/// dropped, never passed through.
/// Absolute dir on either family: native absolute, or
/// Unix-absolute (`/tmp/proj`) — a remote Unix machine's
/// dir viewed/spawned from a Windows client is still an
/// absolute identity, never relative (refs #539).
pub fn is_abs_dir(d: &str) -> bool {
    Path::new(d).is_absolute() || d.starts_with('/')
}

fn new_terminal_args(name: &str, shell: &str, cwd: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = ["run", "--bg", "--name", name]
        .iter()
        .map(|s| s.to_string())
        .collect();
    if let Some(cwd) = cwd.filter(|c| {
        is_abs_dir(c) && !c.chars().any(|ch| ch.is_control())
    }) {
        args.push("--cwd".into());
        args.push(cwd.to_string());
    }
    args.push(shell.to_string());
    args
}

/// Machine names ride an argv (`hc run --on <machine>`), so
/// they are allowlisted like session names (#71): no leading
/// `-` (flag injection), no slash/space/shell metachars.
pub fn valid_machine_name(name: &str) -> bool {
    valid_session_name(name)
}

/// Placeholder pane for a terminal still being created
/// (refs #478): the pane exists first, the shell arrives
/// when ready. The `pending-` address is rtui-local — it
/// must never reach hc (attach/read/send/label/kill/pin
/// all guard on `is_pending_address`), and it is swapped
/// for the real address in place when the terminal lists.
pub fn is_pending_address(address: &str) -> bool {
    address.starts_with("pending-")
}

pub fn starting_shell_entry(
    name: &str,
    cwd: Option<String>,
    machine: Option<String>,
    space_id: Option<String>,
    space_name: Option<String>,
) -> Entry {
    starting_entry(
        name,
        "starting shell\u{2026}",
        cwd,
        machine,
        space_id,
        space_name,
    )
}

pub fn starting_entry(
    name: &str,
    line: &str,
    cwd: Option<String>,
    machine: Option<String>,
    space_id: Option<String>,
    space_name: Option<String>,
) -> Entry {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
    Entry {
        label: format!("{name} starting"),
        detail: line.to_string(),
        address: format!("pending-{n}"),
        output: vec![
            line.to_string(),
            String::new(),
            "Slow shell startup is OK \u{2014} this pane fills in".into(),
            "when the shell is ready.".into(),
        ],
        root_cwd: cwd.clone(),
        name_override: None,
        cwd,
        status: Some("starting".into()),
        machine,
        space: space_name,
        space_id,
        read_error: None,
        foreground_name: None,
        foreground_is_root: false,
        root_pid: None,
        foreground_pid: None,
        agent_name: None,
    }
}

/// Spawn one new shell terminal on the live core (#78:
/// prefix+c / prefix+v / prefix+- / prefix+n), async
/// (refs #478): returns immediately with a receiver for
/// the result; the caller shows a placeholder pane first
/// and swaps in the real terminal when it lists. Labels
/// carry the space instance identity (#459) so the new
/// pane lands in its space from the first snapshot.
/// Session/socket overrides ride the env so the terminal
/// lands on the core rtui is connected to. There is no
/// bounded wait and no kill: a slow shell takes as long
/// as it takes, and a real failure arrives as `Err` with
/// its reason for the placeholder pane/status.
#[allow(clippy::too_many_arguments)]
pub fn spawn_terminal_async(
    hc_path: Option<PathBuf>,
    core: Option<String>,
    socket_override: Option<PathBuf>,
    session_override: Option<String>,
    name: String,
    machine: Option<String>,
    cwd: Option<String>,
    labels: Vec<(String, String)>,
) -> std::sync::mpsc::Receiver<Result<(), String>> {
    spawn_terminal_cmd_async(
        hc_path,
        core,
        socket_override,
        session_override,
        name,
        machine,
        cwd,
        Vec::new(),
        labels,
    )
}

/// Async `spawn_terminal_cmd` (refs #478): validation,
/// binary discovery, and the `hc run` itself all run on
/// the spawn thread, so a slow shell (or slow discovery)
/// never blocks the UI thread.
#[allow(clippy::too_many_arguments)]
pub fn spawn_terminal_cmd_async(
    hc_path: Option<PathBuf>,
    core: Option<String>,
    socket_override: Option<PathBuf>,
    session_override: Option<String>,
    name: String,
    machine: Option<String>,
    cwd: Option<String>,
    argv: Vec<String>,
    labels: Vec<(String, String)>,
) -> std::sync::mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let label_refs: Vec<(&str, &str)> = labels
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let result = spawn_terminal_cmd(
            hc_path.as_deref(),
            core.as_deref(),
            socket_override.as_deref(),
            session_override.as_deref(),
            &name,
            machine.as_deref(),
            cwd.as_deref(),
            &argv,
            &label_refs,
        );
        let _ = tx.send(result);
    });
    rx
}

/// Set space labels on existing terminals (refs #459):
/// `hc label <t> rtui.space.id=.. rtui.space.name=..` per
/// terminal — the rename / legacy-adoption write path.
/// Verified hc 0.1.23 (`terminal.label` RPC, same shape).
/// Stops at the first failure and names it; terminals
/// already labelled keep the new labels (the caller
/// re-snapshots and reports honestly).
pub fn label_terminals(
    hc_path: Option<&Path>,
    core: Option<&str>,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    addresses: &[String],
    labels: &[(&str, &str)],
) -> Result<(), String> {
    for (k, v) in labels {
        if !matches!(*k, SPACE_ID_LABEL | SPACE_NAME_LABEL | NAME_LABEL)
            || v.chars().any(|c| c.is_control())
            || v.len() > 256
        {
            return Err(format!("label {k} rejected"));
        }
    }
    {
        let binary = find_hc_binary(hc_path, core)
            .ok_or_else(|| "no hc binary found".to_string())?;
        for address in addresses {
            if address.is_empty()
                || address.starts_with('-')
                || address.chars().any(|c| c.is_control() || c.is_whitespace())
            {
                return Err(format!("terminal address {address:?} rejected"));
            }
            let mut args: Vec<String> =
                vec!["label".into(), address.clone()];
            for (k, v) in labels {
                args.push(format!("{k}={v}"));
            }
            run_hc_command(
                &binary,
                &args,
                socket_override,
                session_override,
                Some(HC_COMMAND_WAIT),
            )
            .map_err(|e| format!("label {address}: {e}"))?;
        }
        Ok(())
    }
}

/// Spawn argv construction, pure for tests. A machine
/// spawn is `hc run --bg --name <name> --on <machine>
/// [--cwd <cwd>] [--label k=v]...` with NO program argv
/// when argv is empty, so that machine's own shell starts
/// — the local $SHELL path must never ride to another
/// machine. Local with empty argv appends the local shell.
/// Explicit argv always rides after `--`, local or remote.
fn spawn_cmd_args(
    name: &str,
    machine: Option<&str>,
    cwd: Option<&str>,
    argv: &[String],
    labels: &[(&str, &str)],
    shell: &str,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "run".into(), "--bg".into(), "--name".into(), name.into(),
    ];
    if let Some(m) = machine {
        args.extend(["--on".into(), m.into()]);
    }
    if let Some(c) = cwd {
        args.extend(["--cwd".into(), c.into()]);
    }
    for (k, v) in labels {
        args.extend(["--label".into(), format!("{k}={v}")]);
    }
    if argv.is_empty() {
        if machine.is_none() {
            args.push(shell.to_string());
        }
    } else {
        args.push("--".into());
        args.extend(argv.iter().cloned());
    }
    args
}

/// Spawn a terminal for `herdr.run` space.new/tab.new/
/// terminal.open/pane.split (refs #424) and the pane-add
/// paths: `hc run --bg` with optional name/cwd/machine/
/// labels and argv (shell when argv empty, local only).
/// Task, when present, rides as the final argv entry
/// (template first-message shape). Synchronous and
/// unbounded (refs #478): terminal creation on a
/// slow-shell machine legitimately takes >5s, so there
/// is no timeout kill — UI callers go through
/// `spawn_terminal_cmd_async` behind a placeholder pane;
/// `--debug` calls this directly and reports the timing.
#[allow(clippy::too_many_arguments)]
pub fn spawn_terminal_cmd(
    hc_path: Option<&Path>,
    core: Option<&str>,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    name: &str,
    machine: Option<&str>,
    cwd: Option<&str>,
    argv: &[String],
    labels: &[(&str, &str)],
) -> Result<(), String> {
    if let Some(machine) = machine {
        if !valid_machine_name(machine) {
            return Err(format!("machine name {machine:?} rejected"));
        }
    }
    if cwd.is_some_and(|c| c.chars().any(|ch| ch.is_control())) {
        return Err("cwd rejected (control characters)".into());
    }
    for (k, v) in labels {
        if k.is_empty()
            || !k.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            || v.chars().any(|c| c.is_control())
            || v.len() > 256
        {
            return Err(format!("label {k} rejected"));
        }
    }
    if argv.len() > 64 || argv.iter().any(|a| a.len() > 4096) {
        return Err("argv must have at most 64 entries up to 4096 chars".into());
    }
    {
        let binary =
            find_hc_binary(hc_path, core).ok_or_else(|| "no hc binary found".to_string())?;
        let shell = launch_shell(&|v| std::env::var(v).ok());
        let args = spawn_cmd_args(name, machine, cwd, argv, labels, &shell);
        run_hc_command(&binary, &args, socket_override, session_override, None)
    }
}

/// `terminal.kill` for herdr.run (refs #424): hc CLI kill.
pub fn kill_terminal(
    hc_path: Option<&Path>,
    core: Option<&str>,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    terminal: &str,
) -> Result<(), String> {
    {
        let binary =
            find_hc_binary(hc_path, core).ok_or_else(|| "no hc binary found".to_string())?;
        run_hc_command(
            &binary,
            &["kill".into(), terminal.into()],
            socket_override,
            session_override,
            Some(HC_COMMAND_WAIT),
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

/// Auto-launch decision, pure for tests (refs #478):
/// only from the TUI path (caller guarantees not
/// --demo/--check/--snapshot), only when enabled, only
/// on the first snapshot of the process. No socket
/// answering = start the server, then the first shell;
/// live with no live terminal = first shell only; live
/// with terminals = attach, never an extra shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutoLaunchDecision {
    None,
    ServerThenShell,
    FirstShell,
}

fn auto_launch_decision(
    force_demo: bool,
    enabled: bool,
    snap: &Snapshot,
    attempted: bool,
) -> AutoLaunchDecision {
    if force_demo || !enabled || attempted {
        AutoLaunchDecision::None
    } else if snap.live {
        if snap.terminals.is_empty() {
            AutoLaunchDecision::FirstShell
        } else {
            AutoLaunchDecision::None
        }
    } else if snap.hc_missing {
        AutoLaunchDecision::ServerThenShell
    } else {
        AutoLaunchDecision::None
    }
}

/// Captured result of running the hc binary: exit outcome
/// plus bounded stdout/stderr excerpts. The output used to
/// be discarded (`Stdio::null`), so an auto-launch failure
/// showed only an exit status — undebuggable when a core
/// was already running under another app.
#[derive(Debug, Clone)]
pub struct HcCommandOutcome {
    pub ok: bool,
    /// "exited with exit status: 3" / "did not exit within
    /// 5s (killed)" / "could not run …: …".
    pub detail: String,
    pub stdout: String,
    pub stderr: String,
}

impl HcCommandOutcome {
    /// One-line error for status/pane text: detail plus the
    /// first stderr (else stdout) excerpt, when there is one.
    fn error_line(&self, binary: &Path) -> String {
        let excerpt = output_excerpt(if self.stderr.trim().is_empty() {
            &self.stdout
        } else {
            &self.stderr
        });
        if excerpt.is_empty() {
            format!("{} {}", binary.display(), self.detail)
        } else {
            format!("{} {}: {excerpt}", binary.display(), self.detail)
        }
    }
}

/// First lines of captured output, flattened and capped for
/// one-line status text. Full bounded capture is in --debug.
///
/// hc prints piped CLI failures as a JSON error object
/// (`{"error":{"kind":…,"message":…,"hint":…}}`, refs #485).
/// That shape is rendered as its human message plus hint;
/// anything else keeps the verbatim excerpt below.
fn output_excerpt(text: &str) -> String {
    if let Some(human) = human_hc_error(text) {
        return truncate_chars(&human, 300);
    }
    let mut parts: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        parts.push(line);
        if parts.len() >= 3 {
            break;
        }
    }
    truncate_chars(&parts.join(" | "), 300)
}

/// Human text for hc's JSON CLI error shape, when `text`
/// is exactly that shape with a non-empty message. The
/// machine `kind` is dropped; a non-empty `hint` follows
/// the message. Returns `None` for every other output so
/// callers fall back to the verbatim excerpt.
fn human_hc_error(text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(text.trim()).ok()?;
    let error = value.get("error")?;
    let message = error.get("message")?.as_str()?;
    let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
    if message.is_empty() {
        return None;
    }
    let hint = error
        .get("hint")
        .and_then(Value::as_str)
        .map(|hint| hint.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|hint| !hint.is_empty());
    Some(match hint {
        Some(hint) => format!("{message} | hint: {hint}"),
        None => message,
    })
}

/// Per-stream capture cap. Draining continues past the cap
/// (discarding) so a chatty hc never blocks on a full pipe.
const HC_OUTPUT_CAP: usize = 8 * 1024;

type CapturedOutput = std::sync::Arc<std::sync::Mutex<(Vec<u8>, usize)>>;

/// Drain a pipe into a shared bounded buffer. The buffer is
/// readable before EOF: a daemon grandchild inheriting the
/// pipe keeps it open after hc exits, and what hc already
/// printed (the failure reason) must not be lost waiting
/// for an EOF that may never come. Draining continues past
/// the cap (discarding) so the writer never blocks.
fn drain_capped<R: std::io::Read + Send + 'static>(
    mut reader: R,
) -> CapturedOutput {
    let captured: CapturedOutput = Default::default();
    let sink = captured.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let mut guard =
                        sink.lock().unwrap_or_else(|e| e.into_inner());
                    guard.1 += n;
                    if guard.0.len() < HC_OUTPUT_CAP {
                        let take =
                            (HC_OUTPUT_CAP - guard.0.len()).min(n);
                        guard.0.extend_from_slice(&buf[..take]);
                    }
                }
                Err(_) => break,
            }
        }
    });
    captured
}

fn captured_text(captured: &CapturedOutput) -> String {
    let guard = captured.lock().unwrap_or_else(|e| e.into_inner());
    let mut text = String::from_utf8_lossy(&guard.0).into_owned();
    if guard.1 > guard.0.len() {
        text.push_str(&format!(
            "\n… [truncated: {} bytes total, first {} kept]",
            guard.1,
            guard.0.len()
        ));
    }
    text
}

/// `hc server start` argv, pure for tests (refs #478):
/// start the core first — measured ~0.06s even where
/// shell startup takes ~10s — then create the shell
/// terminal asynchronously.
fn server_start_args() -> Vec<String> {
    vec!["server".into(), "start".into()]
}

/// Run an hc command and wait for it to exit. `wait`
/// bounds the wait (kill on timeout) for quick commands
/// (version probe, label/kill); `None` waits as long as
/// it takes — terminal creation on a slow-shell machine
/// legitimately exceeds any small bound, and killing it
/// was the #478 bug. Session/socket overrides are passed
/// as $HC_SESSION/$HC_SOCKET so the launched core is the
/// one the probe is looking for. Stdout/stderr are
/// captured (bounded, drained on threads). A daemon
/// grandchild may inherit the pipes and hold them open
/// after hc exits, so capture is collected with a short
/// grace timeout, never joined unconditionally — the
/// drain threads keep discarding past the cap so the
/// daemon cannot block on a full pipe.

fn run_hc_command(
    binary: &Path,
    args: &[String],
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    wait: Option<Duration>,
) -> Result<(), String> {
    let outcome = run_hc_command_outcome(binary, args, socket_override, session_override, wait);
    if outcome.ok {
        Ok(())
    } else {
        Err(outcome.error_line(binary))
    }
}

fn run_hc_command_outcome(
    binary: &Path,
    args: &[String],
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    wait: Option<Duration>,
) -> HcCommandOutcome {
    let fail = |detail: String| HcCommandOutcome {
        ok: false,
        detail,
        stdout: String::new(),
        stderr: String::new(),
    };
    if let Some(session) = session_override {
        if !valid_session_name(session) {
            return fail(format!(
                "session name {session:?} rejected (allowed: [A-Za-z0-9][A-Za-z0-9._-]*, max 64)"
            ));
        }
    }
    let mut cmd = std::process::Command::new(binary);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if let Some(session) = session_override {
        cmd.env("HC_SESSION", session);
    }
    if let Some(socket) = socket_override {
        cmd.env("HC_SOCKET", socket);
    }
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => return fail(format!("could not run: {e}")),
    };
    let stdout_cap = child.stdout.take().map(drain_capped);
    let stderr_cap = child.stderr.take().map(drain_capped);
    let deadline = wait.map(|w| std::time::Instant::now() + w);
    let (ok, detail) = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                break (status.success(), format!("exited with {status}"));
            }
            Ok(None) if deadline.is_some_and(|d| std::time::Instant::now() >= d) => {
                let _ = child.kill();
                let _ = child.wait();
                break (
                    false,
                    format!(
                        "did not exit within {}s (killed)",
                        wait.map(|w| w.as_secs()).unwrap_or(0)
                    ),
                );
            }
            Ok(None) => std::thread::sleep(AUTO_LAUNCH_POLL),
            Err(e) => break (false, format!("waiting failed: {e}")),
        }
    };
    // Short grace for the drain threads to flush what the
    // child printed; a daemon holding the pipes must not
    // hang startup, and the shared buffer keeps whatever
    // arrived (see drain_capped).
    std::thread::sleep(Duration::from_millis(50));
    HcCommandOutcome {
        ok,
        detail,
        stdout: stdout_cap.as_ref().map(captured_text).unwrap_or_default(),
        stderr: stderr_cap.as_ref().map(captured_text).unwrap_or_default(),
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
        first.output = no_shell_output(&reason, &install_hc_remedy(), &diagnostic);
    }
    snap.diagnostic = diagnostic;
    snap.hc_missing = true;
    snap
}

/// The async first shell (refs #478): placeholder pane
/// identity plus the spawn result receiver. The TUI
/// swaps the placeholder for the real terminal when it
/// lists, or shows the failure reason in the pane.
pub struct FirstShell {
    pub placeholder: String,
    pub name: String,
    pub rx: std::sync::mpsc::Receiver<Result<(), String>>,
}

/// Outcome of `hc server start` + socket polling.
struct ServerStart {
    /// Live snapshot once a socket answers.
    live: Option<Snapshot>,
    /// The command's captured outcome, when it exited
    /// before the poll ended. None = still running when
    /// the socket answered (or at the cap) — left alone,
    /// never killed.
    command: Option<HcCommandOutcome>,
    elapsed: Duration,
    /// Last probe diagnostic when no socket answered.
    diagnostic: Vec<String>,
}

/// Start the core and poll its socket (refs #478): the
/// command runs on a thread so socket polling starts at
/// once; a socket answering is success even if the
/// command has not exited yet. Failure is declared only
/// when the command failed, or no socket answered within
/// `wait` of the command exiting, or `cap` total while
/// it is still running (reported, not killed).
fn start_server_and_poll(
    binary: &Path,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    wait: Duration,
    cap: Duration,
) -> ServerStart {
    let (tx, rx) = std::sync::mpsc::channel();
    let binary_owned = binary.to_path_buf();
    let socket_owned = socket_override.map(|p| p.to_path_buf());
    let session_owned = session_override.map(|s| s.to_string());
    std::thread::spawn(move || {
        let outcome = run_hc_command_outcome(
            &binary_owned,
            &server_start_args(),
            socket_owned.as_deref(),
            session_owned.as_deref(),
            None,
        );
        let _ = tx.send(outcome);
    });
    let started = std::time::Instant::now();
    let mut command: Option<HcCommandOutcome> = None;
    // When the command outcome arrived (refs #755): the
    // socket-poll budget (`wait`) runs from here, not
    // from `started` — a start command slower than
    // `wait` must not leave the poll already expired.
    let mut command_exited_at: Option<std::time::Instant> = None;
    loop {
        let retry = snapshot_with(false, socket_override, session_override);
        if retry.live {
            return ServerStart {
                live: Some(retry),
                command,
                elapsed: started.elapsed(),
                diagnostic: Vec::new(),
            };
        }
        if command.is_none() {
            match rx.try_recv() {
                Ok(outcome) => {
                    command = Some(outcome);
                    command_exited_at = Some(std::time::Instant::now());
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    command = Some(HcCommandOutcome {
                        ok: false,
                        detail: "server start thread ended without a result".into(),
                        stdout: String::new(),
                        stderr: String::new(),
                    });
                    command_exited_at = Some(std::time::Instant::now());
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let failed = command.as_ref().is_some_and(|c| !c.ok);
        let deadline = match command_exited_at {
            Some(exited_at) => exited_at + wait,
            None => started + cap,
        };
        if failed || std::time::Instant::now() >= deadline {
            return ServerStart {
                live: None,
                command,
                elapsed: started.elapsed(),
                diagnostic: retry.diagnostic,
            };
        }
        std::thread::sleep(AUTO_LAUNCH_POLL);
    }
}

/// Create the first shell asynchronously behind a
/// placeholder pane (refs #478), appended to `snap`.
/// No hc binary = a failed placeholder naming the
/// reason, never a fake shell.
fn first_shell_async(
    binary: Option<PathBuf>,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    snap: &mut Snapshot,
) -> Option<FirstShell> {
    let name = "shell".to_string();
    let entry = starting_shell_entry(&name, None, None, None, None);
    let placeholder = entry.address.clone();
    snap.terminals.push(entry);
    let Some(binary) = binary else {
        if let Some(t) = snap.terminals.iter_mut().find(|t| t.address == placeholder) {
            t.detail = "failed".into();
            t.status = Some("failed".into());
            t.output = vec![
                "starting shell failed: no hc binary found".into(),
                String::new(),
                "Install hc, or set hc_path / $HC_BIN, then restart.".into(),
            ];
        }
        return None;
    };
    let rx = spawn_terminal_async(
        Some(binary),
        None,
        socket_override.map(|p| p.to_path_buf()),
        session_override.map(|s| s.to_string()),
        name.clone(),
        None,
        None,
        Vec::new(),
    );
    Some(FirstShell {
        placeholder,
        name,
        rx,
    })
}

/// TUI startup snapshot with auto-launch (issue #33,
/// refs #478). Probes first; on the first snapshot of
/// the process, with auto-launch enabled: no socket
/// answering = `hc server start` + socket poll, then
/// the first shell created asynchronously behind a
/// `starting shell…` placeholder; live with no live
/// terminal = the same async first shell; live with
/// terminals = attach as-is. Server-start failure
/// falls back to clearly-labelled demo with the reason.
/// `attempted` is set on that first snapshot, so
/// refresh/reconnect can never spawn a second core or
/// a duplicate first shell.
pub fn snapshot_with_auto_launch(
    force_demo: bool,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    auto: &AutoLaunch,
    attempted: &mut bool,
) -> (Snapshot, Option<FirstShell>) {
    snapshot_with_auto_launch_wait(
        force_demo,
        socket_override,
        session_override,
        auto,
        attempted,
        SOCKET_POLL_WAIT,
        SERVER_START_CAP,
    )
}

#[allow(clippy::too_many_arguments)]
fn snapshot_with_auto_launch_wait(
    force_demo: bool,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    auto: &AutoLaunch,
    attempted: &mut bool,
    wait: Duration,
    cap: Duration,
) -> (Snapshot, Option<FirstShell>) {
    #[cfg(windows)]
    if let Some(binary) = find_hc_binary(auto.hc_path.as_deref(), auto.core.as_deref()) {
        connect::set_connect_binary(&binary);
    }
    let snap = snapshot_with(force_demo, socket_override, session_override);
    let decision = auto_launch_decision(force_demo, auto.enabled, &snap, *attempted);
    if decision == AutoLaunchDecision::None {
        // The first enabled TUI snapshot still spends the
        // attempt: a core that later loses its last
        // terminal must not grow a surprise shell on
        // refresh/reconnect (refs #478).
        if !force_demo && auto.enabled {
            *attempted = true;
        }
        return (snap, None);
    }
    *attempted = true;
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (socket_override, session_override, wait, cap, decision);
        let binary = find_hc_binary(auto.hc_path.as_deref(), auto.core.as_deref());
        (
            auto_launch_demo(
                snap.diagnostic,
                "auto-launch: no hc transport on this platform".into(),
                transport_unavailable_reason(binary.as_deref()),
            ),
            None,
        )
    }
    #[cfg(any(unix, windows))]
    {
        let binary = find_hc_binary(auto.hc_path.as_deref(), auto.core.as_deref());
        if decision == AutoLaunchDecision::FirstShell {
            let mut snap = snap;
            snap.diagnostic.push(
                "auto-launch: core live with no live terminal — \
                 creating the first shell asynchronously"
                    .into(),
            );
            let first = first_shell_async(binary, socket_override, session_override, &mut snap);
            return (snap, first);
        }
        let Some(binary) = binary else {
            let named = auto
                .hc_path
                .as_ref()
                .map(|p| format!(" (hc_path={})", p.display()))
                .unwrap_or_default();
            return (
                auto_launch_demo(
                    snap.diagnostic,
                    format!("auto-launch: no hc binary found{named} (checked hc_path, $HC_BIN, core setting, PATH + usual dirs, beside herdr-rtui, login-shell PATH; herdr-rtui --debug shows the trace)"),
                    "hc not found — install hc, or set hc_path / $HC_BIN".into(),
                ),
                None,
            );
        };
        let shell = launch_shell(&|v| std::env::var(v).ok());
        let start_note = format!(
            "auto-launch: {} {}",
            binary.display(),
            server_start_args().join(" ")
        );
        let started = start_server_and_poll(&binary, socket_override, session_override, wait, cap);
        match started.live {
            Some(mut live) => {
                live.source = format!("{} — auto-launched", live.source);
                live.diagnostic.push(format!(
                    "{start_note} — socket answering after {:.1}s{}",
                    started.elapsed.as_secs_f32(),
                    if started.command.is_none() {
                        " (command not waited for, left alone)"
                    } else {
                        ""
                    }
                ));
                if live.terminals.is_empty() {
                    let first = first_shell_async(
                        Some(binary),
                        socket_override,
                        session_override,
                        &mut live,
                    );
                    (live, first)
                } else {
                    (live, None)
                }
            }
            None => {
                let (note, reason) = match &started.command {
                    Some(outcome) if !outcome.ok => {
                        let e = outcome.error_line(&binary);
                        (
                            format!("{start_note} — failed: {e}"),
                            format!(
                                "hc auto-launch failed ({e}) — demo; try: hc server start, then hc run --bg --name shell {shell}"
                            ),
                        )
                    }
                    Some(_) => (
                        format!(
                            "{start_note} — ran, but no socket answered within {:.1}s",
                            started.elapsed.as_secs_f32()
                        ),
                        "hc server started but socket not answering — check: hc server status / HC_SOCKET"
                            .into(),
                    ),
                    None => (
                        format!(
                            "{start_note} — still running after {:.1}s, no socket answering yet (not killed; refresh finds it if it comes up)",
                            started.elapsed.as_secs_f32()
                        ),
                        "hc server start still running, socket not answering yet — check: hc server status / HC_SOCKET"
                            .into(),
                    ),
                };
                (auto_launch_demo(started.diagnostic, note, reason), None)
            }
        }
    }
}

/// One-line stat summary for a socket candidate (`--debug`):
/// existence, file type, owner uid, mode, and the parent
/// dir's owner/mode — the exact inputs socket validation
/// (#81) judges, so a refusal can be read off the trace.
fn socket_stat_line(path: &Path) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
        match std::fs::symlink_metadata(path) {
            Err(e) => format!("{} — not found ({e})", path.display()),
            Ok(md) => {
                let ft = md.file_type();
                let kind = if ft.is_socket() {
                    "socket"
                } else if ft.is_symlink() {
                    "symlink"
                } else if ft.is_dir() {
                    "directory"
                } else if ft.is_file() {
                    "regular file"
                } else {
                    "other"
                };
                let parent = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .and_then(|p| {
                        std::fs::metadata(p).ok().map(|pmd| {
                            format!(
                                ", parent {} uid {} mode {:04o}",
                                p.display(),
                                pmd.uid(),
                                pmd.permissions().mode() & 0o7777
                            )
                        })
                    })
                    .unwrap_or_default();
                format!(
                    "{} — exists, {kind}, uid {}, mode {:04o}{parent}",
                    path.display(),
                    md.uid(),
                    md.permissions().mode() & 0o7777
                )
            }
        }
    }
    #[cfg(not(unix))]
    {
        if path.exists() {
            format!("{} — exists", path.display())
        } else {
            format!("{} — not found", path.display())
        }
    }
}

/// Probe one existing socket path; returns the trace line and,
/// when it answers, its terminals/machines. Stage-tagged
/// errors come from connect_hc/rpc_exchange.
#[cfg(any(unix, windows))]
fn probe_socket_line(
    path: &Path,
) -> (String, Option<(Vec<Entry>, Vec<Entry>)>) {
    match rpc_over_socket(&path.to_path_buf()) {
        Ok((terminals, machines)) => (
            format!(
                "probe: connected ({} terminal(s), {} machine(s))",
                terminals.len(),
                machines.len()
            ),
            Some((terminals, machines)),
        ),
        Err(e) => (format!("probe: failed at {e}"), None),
    }
}

/// Directories where a herdr-core socket can live, for the
/// other-session scan: runtime dirs hold `<session>.sock`
/// directly; the state root holds `<session>/<session>.sock`.
fn known_core_dirs_from(
    get: &dyn Fn(&str) -> Option<String>,
    uid: Option<&str>,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    #[cfg(unix)]
    {
        if let Some(x) = get("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
            push(PathBuf::from(x).join("herdr-core"));
        }
        if let Some(x) = get("TMPDIR").filter(|v| !v.is_empty()) {
            push(PathBuf::from(x).join("herdr-core"));
        }
        let prefix = get("PREFIX").filter(|v| !v.is_empty()).map(PathBuf::from);
        let termux = prefix.as_deref().is_some_and(|p| {
            p.components().any(|c| c.as_os_str() == "com.termux")
                || p.ends_with("files/usr")
        });
        if termux {
            if let Some(prefix) = &prefix {
                push(prefix.join("tmp/herdr-core"));
            }
        } else if let Some(uid) = uid {
            push(PathBuf::from(format!("/run/user/{uid}")).join("herdr-core"));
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
        if let Some(state) = get("XDG_STATE_HOME")
            .filter(|v| Path::new(v).is_absolute())
        {
            push(PathBuf::from(state).join("herdr-core"));
        }
        if let Some(home) = home {
            push(home.join(".local/state/herdr-core"));
        }
    }
    #[cfg(not(unix))]
    let _ = (get, uid);
    out
}

/// Other-session sockets found by the scan, with trace lines.
/// Report-only: rtui does not auto-connect to a different
/// session — that decision needs the trace from a machine
/// where an existing core (e.g. herdr-app's) was missed.
pub struct OtherSessions {
    pub lines: Vec<String>,
    pub live: Vec<PathBuf>,
}

fn scan_other_sessions_from(
    get: &dyn Fn(&str) -> Option<String>,
    uid: Option<&str>,
    exclude: &[PathBuf],
    probe: bool,
) -> OtherSessions {
    const MAX_SCANNED: usize = 32;
    let mut found: Vec<PathBuf> = Vec::new();
    let mut dir_lines: Vec<String> = Vec::new();
    for dir in known_core_dirs_from(get, uid) {
        match std::fs::read_dir(&dir) {
            Err(e) => dir_lines.push(format!("scan {} — {e}", dir.display())),
            Ok(entries) => {
                let mut paths: Vec<PathBuf> = Vec::new();
                for entry in entries.flatten() {
                    let path = entry.path();
                    let name = entry.file_name().to_string_lossy().into_owned();
                    // Skip holder sockets
                    // (`<session>`.holder.<rand>.sock): not a
                    // client endpoint, probing is noise.
                    if name.ends_with(".sock") && !name.contains(".holder.") {
                        paths.push(path);
                    } else if path.is_dir() {
                        // State layout: `<session>`/`<session>`.sock;
                        // list any *.sock inside, capped by the
                        // overall scan cap below.
                        if let Ok(inner) = std::fs::read_dir(&path) {
                            for inner in inner.flatten() {
                                let inner_name = inner
                                    .file_name()
                                    .to_string_lossy()
                                    .into_owned();
                                if inner_name.ends_with(".sock")
                                    && !inner_name.contains(".holder.")
                                {
                                    paths.push(inner.path());
                                }
                            }
                        }
                    }
                }
                paths.sort();
                let fresh: Vec<PathBuf> = paths
                    .into_iter()
                    .filter(|p| !exclude.contains(p) && !found.contains(p))
                    .collect();
                dir_lines.push(format!(
                    "scan {} — {} other socket(s)",
                    dir.display(),
                    fresh.len()
                ));
                found.extend(fresh);
            }
        }
    }
    let mut lines = dir_lines;
    let mut live = Vec::new();
    let total = found.len();
    for path in found.into_iter().take(MAX_SCANNED) {
        lines.push(format!("  {}", socket_stat_line(&path)));
        if probe {
            #[cfg(any(unix, windows))]
            {
                let (line, answered) = probe_socket_line(&path);
                lines.push(format!("    {line}"));
                if answered.is_some() {
                    live.push(path);
                }
            }
            #[cfg(not(any(unix, windows)))]
            lines.push("    probe: skipped (no hc transport)".into());
        }
    }
    if total > MAX_SCANNED {
        lines.push(format!(
            "  … {} more socket(s) not probed (scan cap {MAX_SCANNED})",
            total - MAX_SCANNED
        ));
    }
    OtherSessions { lines, live }
}

/// `--debug` result: trace lines plus the snapshot the TUI
/// would have started from (live, or labelled demo).
pub struct HcDebug {
    pub lines: Vec<String>,
    pub snapshot: Snapshot,
    /// Live other-session sockets found by the scan
    /// (report-only; also named in the verdict/next step).
    #[allow(dead_code)]
    pub other_live: Vec<PathBuf>,
}

pub fn debug_hc(
    force_demo: bool,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    auto: &AutoLaunch,
) -> HcDebug {
    #[cfg(unix)]
    let uid = std::fs::read_to_string("/proc/self/status").ok().and_then(|status| {
        status
            .lines()
            .find(|l| l.starts_with("Uid:"))
            .and_then(|l| l.split_whitespace().nth(1).map(str::to_string))
    });
    #[cfg(not(unix))]
    let uid: Option<String> = None;
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    debug_hc_from(
        force_demo,
        socket_override,
        session_override,
        auto,
        &|v| std::env::var(v).ok(),
        uid.as_deref(),
        exe_dir.as_deref(),
        SOCKET_POLL_WAIT,
        SERVER_START_CAP,
        &login_shell_path_cached,
    )
}

#[allow(clippy::too_many_arguments)]
fn debug_hc_from(
    force_demo: bool,
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    auto: &AutoLaunch,
    get: &dyn Fn(&str) -> Option<String>,
    uid: Option<&str>,
    exe_dir: Option<&Path>,
    wait: Duration,
    cap: Duration,
    login_path: &dyn Fn() -> Option<String>,
) -> HcDebug {
    let mut lines: Vec<String> = Vec::new();
    let session = session_override.map(str::to_string).unwrap_or_else(|| {
        get("HC_SESSION")
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "default".into())
    });
    lines.push(format!("effective session: {session:?}"));
    if !valid_session_name(&session) {
        lines.push(
            "session name rejected (allowed: [A-Za-z0-9][A-Za-z0-9._-]*, \
             max 64) — derived socket paths skipped"
                .into(),
        );
    }

    // --- socket candidates, probed in order (single probe:
    // the snapshot below is built from these results) ---
    let traced =
        socket_candidates_traced_from(socket_override, session_override, get, uid);
    let candidates: Vec<PathBuf> =
        traced.iter().map(|(p, _)| p.clone()).collect();
    lines.push("socket candidates (probe order):".into());
    if candidates.is_empty() {
        lines.push(
            "  (none — no override and no HOME/XDG_RUNTIME_DIR/TMPDIR)"
                .into(),
        );
    }
    let mut diagnostic: Vec<String> = Vec::new();
    let mut any_existed = false;
    let mut live_snapshot: Option<Snapshot> = None;
    for (i, (path, label)) in traced.iter().enumerate() {
        lines.push(format!(
            "  {}. [{}] {}",
            i + 1,
            label,
            socket_stat_line(path)
        ));
        if force_demo {
            lines.push("     probe: skipped (--demo)".into());
            continue;
        }
        #[cfg(unix)]
        if !path.exists() {
            diagnostic.push(format!("{} — not found", path.display()));
            continue;
        }
        any_existed = true;
        #[cfg(any(unix, windows))]
        {
            let (line, answered) = probe_socket_line(path);
            lines.push(format!("     {line}"));
            match answered {
                Some((terminals, machines)) => {
                    diagnostic
                        .push(format!("{} — connected", path.display()));
                    if live_snapshot.is_none() {
                        live_snapshot = Some(Snapshot {
                            source: format!(
                                "hc connected ({})",
                                path.display()
                            ),
                            live: true,
                            terminals,
                            machines,
                            socket: Some(path.clone()),
                            diagnostic: diagnostic.clone(),
                            hc_missing: false, stale: false,
                        });
                    }
                }
                None => {
                    let err = line
                        .strip_prefix("probe: failed at ")
                        .unwrap_or(&line)
                        .to_string();
                    diagnostic.push(format!(
                        "{} — exists but failed: {err}",
                        path.display()
                    ));
                }
            }
        }
        #[cfg(not(any(unix, windows)))]
        lines.push("     probe: skipped (no hc transport)".into());
    }

    // --- other sessions on disk (report-only) ---
    lines.push(
        "other herdr-core sockets on disk (report-only; rtui does not \
         auto-connect to a different session):"
            .into(),
    );
    let other = scan_other_sessions_from(get, uid, &candidates, !force_demo);
    lines.extend(other.lines.iter().cloned());

    // --- hc binary search ---
    let search = find_hc_binary_trace_from(auto.hc_path.as_deref(), auto.core.as_deref(), auto.core_source.as_deref(), get, exe_dir, login_path);
    lines.push("hc binary search (upstream herdr-app order; rtui extensions labelled):".into());
    for t in &search.trace {
        lines.push(format!("  {t}"));
    }
    match &search.found {
        Some(bin) => {
            lines.push(format!("  would use: {}", bin.display()));
            match hc_version(bin) {
                Some(v) => lines.push(format!("  version: {v}")),
                None => lines.push(
                    "  version: (no `hc …` --version reply)".into(),
                ),
            }
        }
        None => lines.push(
            "  would use: (none found — install herdr-core, or set the \
             settings.json `core` key / hc_path / $HC_BIN to an existing core)"
                .into(),
        ),
    }

    // --- snapshot + auto-launch reproduction ---
    let mut snapshot = if force_demo {
        let mut snap = demo_snapshot("--demo: hc socket not probed");
        snap.diagnostic = vec!["--demo: hc socket not probed".into()];
        snap
    } else if let Some(snap) = live_snapshot {
        snap
    } else {
        missing_hc_snapshot(diagnostic, any_existed)
    };

    // Auto-launch reproduction (refs #478): server start
    // and terminal spawn are separate timed steps; neither
    // declares failure at 5s. The TUI runs step 2 async
    // behind a placeholder pane — --debug waits for it so
    // the timing is in the trace.
    lines.push("auto-launch:".into());
    if snapshot.live && !snapshot.terminals.is_empty() {
        lines.push(
            "  not needed — a socket already answers with live \
             terminal(s) (existing core found)"
                .into(),
        );
    } else if force_demo {
        lines.push("  skipped — --demo never launches".into());
    } else if !auto.enabled {
        lines.push("  skipped — disabled (auto_launch_hc/--no-auto-launch)".into());
    } else if search.found.is_none() {
        lines.push("  cannot run — no hc binary found (see search above)".into());
    } else {
        {
            let binary = search.found.clone().unwrap();
            let shell = launch_shell(get);
            if let Some(s) = session_override {
                lines.push(format!("  env: HC_SESSION={s}"));
            }
            if let Some(s) = socket_override {
                lines.push(format!("  env: HC_SOCKET={}", s.display()));
            }
            let push_outcome = |lines: &mut Vec<String>, outcome: &HcCommandOutcome| {
                for (label, text) in [("stdout", &outcome.stdout), ("stderr", &outcome.stderr)] {
                    if text.trim().is_empty() {
                        lines.push(format!("    {label}: (empty)"));
                    } else {
                        lines.push(format!("    {label}:"));
                        for l in text.lines().take(20) {
                            lines.push(format!("      {l}"));
                        }
                        if text.lines().count() > 20 {
                            lines.push("      … [more lines truncated]".into());
                        }
                    }
                }
            };
            if !snapshot.live {
                lines.push(format!(
                    "  step 1 server start: {} {}",
                    binary.display(),
                    server_start_args().join(" ")
                ));
                let started =
                    start_server_and_poll(&binary, socket_override, session_override, wait, cap);
                match &started.command {
                    Some(outcome) => {
                        lines.push(format!(
                            "    result: {} ({:.1}s)",
                            outcome.detail,
                            started.elapsed.as_secs_f32()
                        ));
                        push_outcome(&mut lines, outcome);
                    }
                    None => lines.push(format!(
                        "    result: not exited within {:.1}s \
                         (not killed, not waited for)",
                        started.elapsed.as_secs_f32()
                    )),
                }
                match started.live {
                    Some(mut live) => {
                        lines.push(format!(
                            "    socket: answering after {:.1}s — {}",
                            started.elapsed.as_secs_f32(),
                            live.source
                        ));
                        live.source = format!("{} — auto-launched", live.source);
                        snapshot = live;
                    }
                    None => {
                        lines.push("    socket: still no socket answering".into());
                        for d in &started.diagnostic {
                            lines.push(format!("      {d}"));
                        }
                        let (note, reason) = match &started.command {
                            Some(outcome) if !outcome.ok => {
                                let e = outcome.error_line(&binary);
                                (
                                    format!(
                                        "auto-launch: {} server start — failed: {e}",
                                        binary.display()
                                    ),
                                    format!(
                                        "hc auto-launch failed ({e}) — demo; try: hc server start, then hc run --bg --name shell {shell}"
                                    ),
                                )
                            }
                            Some(_) => (
                                format!(
                                    "auto-launch: {} server start — ran, but no socket answered",
                                    binary.display()
                                ),
                                "hc server started but socket not answering — check: hc server status / HC_SOCKET"
                                    .into(),
                            ),
                            None => (
                                format!(
                                    "auto-launch: {} server start — still running, no socket answering yet (not killed)",
                                    binary.display()
                                ),
                                "hc server start still running, socket not answering yet — check: hc server status / HC_SOCKET"
                                    .into(),
                            ),
                        };
                        snapshot = auto_launch_demo(started.diagnostic, note, reason);
                    }
                }
            } else {
                lines.push(
                    "  step 1 server start: skipped — core already live \
                     with no live terminal"
                        .into(),
                );
            }
            if snapshot.live && snapshot.terminals.is_empty() {
                lines.push(format!(
                    "  step 2 terminal spawn: {} {}",
                    binary.display(),
                    launch_args(&shell).join(" ")
                ));
                lines.push(
                    "    (the TUI runs this asynchronously behind a \
                     starting-shell pane; --debug waits and reports \
                     the timing — no failure is declared at 5s)"
                        .into(),
                );
                let started = std::time::Instant::now();
                let outcome = run_hc_command_outcome(
                    &binary,
                    &launch_args(&shell),
                    socket_override,
                    session_override,
                    None,
                );
                lines.push(format!(
                    "    result: {} ({:.1}s)",
                    outcome.detail,
                    started.elapsed().as_secs_f32()
                ));
                push_outcome(&mut lines, &outcome);
                if outcome.ok {
                    let retry = snapshot_with(false, socket_override, session_override);
                    if retry.live {
                        lines.push(format!(
                            "    re-probe: live, {} terminal(s)",
                            retry.terminals.len()
                        ));
                        let mut retry = retry;
                        retry.source = format!("{} — auto-launched", retry.source);
                        snapshot = retry;
                    } else {
                        lines.push(
                            "    re-probe: spawn ok but socket no longer \
                             answering"
                                .into(),
                        );
                    }
                } else {
                    let e = outcome.error_line(&binary);
                    lines.push(format!(
                        "    spawn failed: {e} (the TUI shows this \
                         reason in the placeholder pane)"
                    ));
                    snapshot
                        .diagnostic
                        .push(format!("auto-launch: terminal spawn failed: {e}"));
                }
            } else if snapshot.live {
                lines.push(
                    "  step 2 terminal spawn: skipped — live \
                     terminal(s) already exist, no extra shell"
                        .into(),
                );
            }
        }
    }

    // --- verdict ---
    if snapshot.live {
        lines.push(format!(
            "verdict: LIVE — {} ({} terminal(s), {} machine(s))",
            snapshot.source,
            snapshot.terminals.len(),
            snapshot.machines.len()
        ));
        lines.push("next step: run herdr-rtui (real terminals)".into());
    } else {
        lines.push(format!("verdict: NOT LIVE — {}", snapshot.source));
        let next = if force_demo {
            "re-run without --demo to probe/launch for real".to_string()
        } else if let Some(path) = other.live.first() {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            format!(
                "an existing core answers at {} — try: herdr-rtui --session {stem} \
                 (or --socket {}); if that is your existing herdr-app core, \
                 paste this trace into the issue so discovery can learn it",
                path.display(),
                path.display()
            )
        } else if search.found.is_none() {
            "install hc, or set the settings.json \"core\" key / \
             \"hc_path\" / $HC_BIN to an existing core binary, \
             then re-run --debug"
                .to_string()
        } else if any_existed {
            "a socket exists but failed validation/connect/RPC above — \
             fix that stage (owner/mode, stale socket, core restart), \
             or point --socket/HC_SOCKET at the right socket"
                .to_string()
        } else {
            "check the session name and env above; start the core \
             (hc server start, then hc run --bg --name shell sh) or set \
             --session/--socket to where it actually listens"
                .to_string()
        };
        lines.push(format!("next step: {next}"));
    }

    HcDebug {
        lines,
        snapshot,
        other_live: other.live,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn space_labels_decode_and_validate() {
        // #459: rtui.space.id/name labels win over record
        // space; invalid id falls back to legacy grouping.
        let v = serde_json::json!({
            "address": "t9", "cwd": "/tmp/proj",
            "space": "legacy",
            "labels": {"rtui.space.id": "s-abc", "rtui.space.name": "my space"}
        });
        let e = entry_from(&v);
        assert_eq!(e.space_id.as_deref(), Some("s-abc"));
        assert_eq!(e.space.as_deref(), Some("my space"));
        let v = serde_json::json!({
            "address": "t9", "cwd": "/tmp/proj",
            "labels": {"rtui.space.id": "-bad id!", "rtui.space.name": "x"}
        });
        let e = entry_from(&v);
        assert_eq!(e.space_id, None);
        assert!(valid_space_id("s1a-2_3.x"));
        assert!(!valid_space_id(""));
        assert!(!valid_space_id("-x"));
        assert!(valid_space_name("空間 name"));
        assert!(!valid_space_name("  "));
        assert!(!valid_space_name("a\u{7}b"));
    }

    use super::*;

    #[test]
    fn windows_pipe_candidate_matches_hc_naming() {
        // refs #719: herdr-core platform::endpoints shape.
        assert_eq!(
            windows_pipe_candidate("default", Some("Shawn Wang!")),
            PathBuf::from(r"\\.\pipe\herdr-core-ShawnWang-default.sock")
        );
        assert_eq!(
            windows_pipe_candidate("ci719", None),
            PathBuf::from(r"\\.\pipe\herdr-core--ci719.sock")
        );
    }

    #[test]
    fn found_binary_notice_never_says_install_hc() {
        // refs #719: discovery succeeded, transport did not.
        let found = transport_unavailable_reason(Some(Path::new(
            r"C:\Users\u\herdr-core\herdr-core.exe",
        )));
        assert!(found.contains("hc binary found"), "{found}");
        assert!(found.contains("herdr-core.exe"), "{found}");
        assert!(!found.contains("install hc"), "{found}");
        let missing = transport_unavailable_reason(None);
        assert!(missing.contains("install hc"), "{missing}");
    }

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
        assert!(pane.contains("\"core\" (upstream) / \"hc_path\""), "{pane}");
        assert!(pane.contains("in settings.json"), "{pane}");
        assert!(pane.contains("herdr-rtui --debug"), "{pane}");
        assert!(pane.contains("What was tried:"), "{pane}");
        assert!(pane.contains("/run/x.sock — not found"), "{pane}");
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
        // Machine records decode by name/host only
        // (refs #349): id is the permanent core id
        // (token-like) and key the member public key —
        // neither may prefix or replace the name.
        let m = machine_entry_from(&json!({"name":"box","connected":true}));
        assert_eq!(m.label, "box");
        assert_eq!(m.address, "box");
        assert_eq!(m.detail, "connected");
        let m = machine_entry_from(&json!({
            "name":"build-box","target":"ssh://build-box",
            "id":"core-9f8e7d6c5b4a-tokenlike",
            "host":"build-box.lan","state":"unconnected",
            "key":"aabbccddeeff00112233445566778899"
        }));
        assert_eq!(m.label, "build-box");
        assert_eq!(m.address, "build-box");
        assert_eq!(m.detail, "unconnected");
        assert_eq!(m.status.as_deref(), Some("unconnected"));
        for token in ["core-9f8e7d6c5b4a-tokenlike", "aabbccddeeff", "ssh://"] {
            assert!(!m.label.contains(token), "label leaks {token}");
            assert!(!m.address.contains(token), "address leaks {token}");
            assert!(!m.detail.contains(token), "detail leaks {token}");
        }
        // Name empty: host is the label, still never id/key.
        let m = machine_entry_from(&json!({
            "name":"","id":"core-tokenlike","host":"spare.lan",
            "key":"00112233","state":"connected"
        }));
        assert_eq!(m.label, "spare.lan");
        assert_eq!(m.address, "spare.lan");
        // No name/host at all: honest generic, no token.
        let m = machine_entry_from(&json!({
            "id":"core-tokenlike","key":"00112233","reachable":false
        }));
        assert_eq!(m.label, "machine");
        assert_eq!(m.address, "");
        assert_eq!(m.detail, "unreachable");
    }

    #[test]
    fn machine_name_and_run_on_args() {
        assert!(valid_machine_name("box"));
        assert!(valid_machine_name("my-host_1.2"));
        for bad in ["", "-rf", "--on", "a/b", "a b", "a;rm", "../x"] {
            assert!(!valid_machine_name(bad), "{bad:?}");
        }
        // Rejected before any hc binary lookup/spawn.
        assert!(spawn_terminal_cmd(None, None, None, None, "shell2", Some("-rf"), None, &[], &[]).is_err());
        // #427: stack pane inherits origin cwd via --cwd;
        // relative/control cwd is dropped, never passed.
        assert_eq!(
            new_terminal_args("shell2", "/bin/bash", Some("/tmp/project")),
            vec!["run", "--bg", "--name", "shell2", "--cwd", "/tmp/project", "/bin/bash"]
        );
        assert_eq!(
            new_terminal_args("shell2", "/bin/bash", Some("relative")),
            vec!["run", "--bg", "--name", "shell2", "/bin/bash"]
        );
        assert_eq!(
            new_terminal_args("shell2", "/bin/bash", None),
            vec!["run", "--bg", "--name", "shell2", "/bin/bash"]
        );
        // Cross-machine spawn: --on + inherited cwd + space
        // labels, and NO local shell argv (the remote
        // machine's own shell starts).
        assert_eq!(
            spawn_cmd_args(
                "shell2",
                Some("box"),
                Some("/srv/proj"),
                &[],
                &[(SPACE_ID_LABEL, "inst1"), (SPACE_NAME_LABEL, "proj")],
                "/bin/bash",
            ),
            vec![
                "run", "--bg", "--name", "shell2", "--on", "box",
                "--cwd", "/srv/proj",
                "--label", "rtui.space.id=inst1",
                "--label", "rtui.space.name=proj",
            ]
        );
        // Local spawn unchanged: local shell appended.
        assert_eq!(
            spawn_cmd_args("shell2", None, Some("/tmp/proj"), &[], &[], "/bin/bash"),
            vec!["run", "--bg", "--name", "shell2", "--cwd", "/tmp/proj", "/bin/bash"]
        );
        // Explicit argv rides after -- on a machine too.
        assert_eq!(
            spawn_cmd_args(
                "shell2",
                Some("box"),
                None,
                &["vim".to_string(), "x.rs".to_string()],
                &[],
                "/bin/bash",
            ),
            vec![
                "run", "--bg", "--name", "shell2", "--on", "box",
                "--", "vim", "x.rs",
            ]
        );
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
            for _ in 0..3 {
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
                    Some("terminal.keys") => json!({"turn":1}),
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
            hc_missing: false, stale: false,
        };
        let lines = read_terminal(&snap, "t7").unwrap();
        assert_eq!(lines, vec!["$ ls", "file.txt"]);
        send_line(&path, "t7", "echo hi").unwrap();
        send_keys(&path, "t7", &["enter"]).unwrap();
        let requests = server.join().unwrap();
        assert_eq!(requests[0]["params"]["terminal"], "t7");
        // Screen-only (#74): lines > 0 makes hc stitch
        // alt-screen history (~25 s while an agent works).
        assert_eq!(requests[0]["params"]["lines"], 0);
        assert_eq!(requests[1]["params"]["terminal"], "t7");
        assert_eq!(requests[1]["params"]["text"], "echo hi");
        assert_eq!(requests[2]["method"], "terminal.keys");
        assert_eq!(requests[2]["params"]["keys"][0], "enter");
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
        // Foreground is displayed since refs #497 (root
        // cd moves the pane's space): it refreshes.
        assert_eq!(
            ev(r#"{"jsonrpc":"2.0","method":"event","params":{"seq":44,"type":"foreground","terminal":"t7","data":{}}}"#),
            Some(LiveEvent::Changed("foreground".into()))
        );
        // Not displayed: no refresh churn.
        for kind in ["size", "doc"] {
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
    fn root_cwd_only_when_foreground_is_root_497() {
        // Root shell in foreground: its cwd is root cwd.
        let e = entry_from(&json!({
            "address": "t1", "cwd": "/launch", "pid": 100,
            "foreground": {"pid": 100, "name": "tcsh",
                           "argv": ["tcsh"], "cwd": "/work/proj"},
        }));
        assert_eq!(e.root_cwd.as_deref(), Some("/work/proj"));
        assert_eq!(e.cwd.as_deref(), Some("/launch"));
        // Foreground child: its internal cd is NOT root
        // cwd (host carries last observed / launch).
        let e = entry_from(&json!({
            "address": "t1", "cwd": "/launch", "pid": 100,
            "foreground": {"pid": 200, "name": "make",
                           "argv": ["make"], "cwd": "/elsewhere"},
        }));
        assert_eq!(e.root_cwd, None);
        // Old hc / missing fields: honest None.
        let e = entry_from(&json!({"address": "t1", "cwd": "/launch"}));
        assert_eq!(e.root_cwd, None);
        let e = entry_from(&json!({
            "address": "t1", "pid": 100,
            "foreground": {"pid": 100, "cwd": ""},
        }));
        assert_eq!(e.root_cwd, None);
        // #546 matrix: interactive shell subshell
        // (pid != root) moves; nested shell moves;
        // sh -c / script / non-shell stay.
        for (argv, want) in [
            (vec!["bash", "-i"], true),
            (vec!["-tcsh"], true),
            (vec!["/bin/zsh", "-l"], true),
            (vec!["fish"], true),
            (vec!["nu"], true),
            (vec!["sh", "-c", "cd /x"], false),
            (vec!["bash", "--command", "cd /x"], false),
            (vec!["bash", "script.sh"], false),
            (vec!["make"], false),
            (vec!["vim", "file"], false),
        ] {
            let e = entry_from(&json!({
                "address": "t1", "cwd": "/launch", "pid": 100,
                "foreground": {"pid": 104, "name": argv[0],
                               "argv": argv, "cwd": "/moved"},
            }));
            assert_eq!(e.root_cwd.as_deref(),
                if want { Some("/moved") } else { None }, "{argv:?}");
        }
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
        // foreground refreshes since refs #497; missed follows.
        assert_eq!(recv(&rx), LiveEvent::Changed("foreground".into()));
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
        // Normal Termux env: upstream chosen path is the HOME
        // state dir (no XDG_RUNTIME_DIR, no /run/user on
        // Termux); TMPDIR == $PREFIX/tmp is a deduped fallback.
        let get = env(&[
            ("HOME", "/data/data/com.termux/files/home"),
            ("PREFIX", "/data/data/com.termux/files/usr"),
            ("TMPDIR", "/data/data/com.termux/files/usr/tmp"),
        ]);
        assert_eq!(
            socket_candidates_from(None, None, &get, Some("10123")),
            vec![
                PathBuf::from(
                    "/data/data/com.termux/files/home/.local/state/herdr-core/default/default.sock"
                ),
                PathBuf::from("/data/data/com.termux/files/usr/tmp/herdr-core/default.sock"),
            ]
        );
        // HOME/TMPDIR stripped: PREFIX alone still yields both.
        let get = env(&[("PREFIX", "/data/data/com.termux/files/usr")]);
        assert_eq!(
            socket_candidates_from(None, Some("work"), &get, Some("10123")),
            vec![
                PathBuf::from(
                    "/data/data/com.termux/files/home/.local/state/herdr-core/work/work.sock"
                ),
                PathBuf::from("/data/data/com.termux/files/usr/tmp/herdr-core/work.sock"),
            ]
        );
        // Desktop Linux: upstream XDG runtime first, state fallback.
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
        let live = Snapshot {
            live: true,
            hc_missing: false,
            stale: false,
            ..missing.clone()
        };
        let live_empty = Snapshot {
            terminals: Vec::new(),
            ..live.clone()
        };
        use AutoLaunchDecision::*;
        assert_eq!(
            auto_launch_decision(false, true, &missing, false),
            ServerThenShell
        );
        assert_eq!(
            auto_launch_decision(true, true, &missing, false),
            None,
            "--demo never launches"
        );
        assert_eq!(
            auto_launch_decision(false, false, &missing, false),
            None,
            "disabled"
        );
        assert_eq!(
            auto_launch_decision(false, true, &live, false),
            None,
            "live with terminals: attach, no extra shell"
        );
        assert_eq!(
            auto_launch_decision(false, true, &live_empty, false),
            FirstShell,
            "live, no terminal: first shell"
        );
        assert_eq!(
            auto_launch_decision(false, true, &missing, true),
            None,
            "once per process"
        );
        assert_eq!(server_start_args(), vec!["server", "start"]);
        assert_eq!(
            launch_args("/bin/zsh"),
            vec!["run", "--bg", "--name", "shell", "/bin/zsh"]
        );
        let env = |pairs: &[(&str, &str)]| {
            let pairs: Vec<(String, String)> = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            move |var: &str| pairs.iter().find(|(k, _)| k == var).map(|(_, v)| v.clone())
        };
        // Absolute $SHELL is honoured (#103) — spelled per
        // platform: /bin/fish is not absolute on Windows (no
        // drive prefix) and correctly falls back there (#187).
        #[cfg(unix)]
        assert_eq!(launch_shell(&env(&[("SHELL", "/bin/fish")])), "/bin/fish");
        #[cfg(windows)]
        {
            // Windows first shell (refs #719): $SHELL is not
            // consulted; absolute PowerShell under %SystemRoot%
            // when present, else absolute %ComSpec%.
            let ps = launch_shell(&env(&[]));
            assert!(Path::new(&ps).is_absolute(), "{ps}");
            assert!(
                ps.ends_with("powershell.exe") || ps.ends_with("cmd.exe"),
                "{ps}"
            );
            let comspec = r"C:\Windows\System32\cmd.exe";
            let got = launch_shell(&env(&[
                ("SystemRoot", r"Z:\no-such-root"),
                ("ComSpec", comspec),
                ("SHELL", "./evil"),
            ]));
            assert_eq!(got, comspec);
        }
        #[cfg(unix)]
        {
            assert_eq!(launch_shell(&env(&[])), "sh");
            assert_eq!(launch_shell(&env(&[("SHELL", "  ")])), "sh");
            // Relative/bare SHELL never executes (#103): use sh.
            assert_eq!(launch_shell(&env(&[("SHELL", "./evil")])), "sh");
            assert_eq!(launch_shell(&env(&[("SHELL", "-evil")])), "sh");
            assert_eq!(launch_shell(&env(&[("SHELL", "zsh")])), "sh");
        }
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
        let dir = std::env::temp_dir().join(format!("rtui-hc-find-{}", std::process::id()));
        let bin = fake_hc(&dir, "#!/bin/sh\necho 'hc 0.1.23'\n");
        let get = |pairs: &[(&str, &str)]| {
            let pairs: Vec<(String, String)> = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            move |var: &str| pairs.iter().find(|(k, _)| k == var).map(|(_, v)| v.clone())
        };
        // Configured path wins; bare name searches PATH.
        assert_eq!(
            find_hc_binary_from(Some(&bin), &get(&[]), None),
            Some(bin.clone())
        );
        assert_eq!(
            find_hc_binary_from(None, &get(&[("PATH", dir.to_str().unwrap())]), None),
            Some(bin.clone())
        );
        // $HC_BIN beats PATH; explicit-but-missing does not fall through.
        assert_eq!(
            find_hc_binary_from(
                None,
                &get(&[("HC_BIN", bin.to_str().unwrap()), ("PATH", "/nonexistent"),]),
                None
            ),
            Some(bin.clone())
        );
        assert_eq!(
            find_hc_binary_from(
                Some(Path::new("/nonexistent/hc")),
                &get(&[("PATH", dir.to_str().unwrap()),]),
                Some(&dir)
            ),
            None
        );
        assert_eq!(
            find_hc_binary_from(None, &get(&[("PATH", "/nonexistent")]), None),
            None
        );
        // #123: `herdr-core` on PATH (upstream install name,
        // not renamed to `hc`) must be found for auto-launch.
        let core_dir = dir.join("corebin");
        let _ = fake_hc(&core_dir, "#!/bin/sh\necho 'hc 0.1.23'\n");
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
        let local_bin = fake_hc(&home.join(".local/bin"), "#!/bin/sh\necho 'hc 0.1.23'\n");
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
    /// socket: server start runs once, falls back to
    /// labelled demo, and a second call (refresh) does not
    /// re-spawn a core or a shell (refs #478).
    #[cfg(unix)]
    #[test]
    fn auto_launch_fake_hc_once_then_demo() {
        let dir = std::env::temp_dir().join(format!("rtui-hc-launch-{}", std::process::id()));
        let record = dir.join("invocations.txt");
        let bin = fake_hc(
            &dir,
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
                record.display()
            ),
        );
        let socket = dir.join("default.sock");
        let auto = AutoLaunch {
            enabled: true,
            hc_path: Some(bin),
            ..Default::default()
        };
        let mut attempted = false;
        // wait != cap (refs #755): the poll budget runs
        // from command exit, not from command start.
        let started = std::time::Instant::now();
        let (snap, first) = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_millis(400),
            Duration::from_secs(5),
        );
        assert!(
            started.elapsed() >= Duration::from_millis(400),
            "demo only after exit + poll wait: {:?}",
            started.elapsed()
        );
        assert!(attempted);
        assert!(first.is_none());
        assert!(!snap.live && snap.hc_missing);
        assert!(
            snap.source
                .contains("server started but socket not answering"),
            "{}",
            snap.source
        );
        let (snap, first) = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_millis(400),
            Duration::from_secs(5),
        );
        assert!(!snap.live);
        assert!(first.is_none());
        let invocations = std::fs::read_to_string(&record).unwrap();
        assert_eq!(
            invocations.lines().count(),
            1,
            "launched exactly once: {invocations}"
        );
        assert_eq!(invocations.trim(), "server start", "{invocations}");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Fake hc that serves the socket (python3 unix-socket
    /// JSON-RPC stub) with a live terminal already on it:
    /// server start connects, and no extra shell is created
    /// (refs #478: default shell only when the user has
    /// none).
    #[cfg(unix)]
    #[test]
    fn auto_launch_fake_hc_connects() {
        let dir = std::env::temp_dir().join(format!("rtui-hc-launch-live-{}", std::process::id()));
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
        let auto = AutoLaunch {
            enabled: true,
            hc_path: Some(bin),
            ..Default::default()
        };
        let mut attempted = false;
        let (snap, first) = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_secs(5),
            Duration::from_secs(5),
        );
        assert!(first.is_none(), "existing terminal: no first shell");
        if let Ok(pid) = std::fs::read_to_string(&pidfile) {
            let _ = std::process::Command::new("kill").arg(pid.trim()).status();
        }
        assert!(
            snap.live,
            "source: {} diagnostic: {:?}",
            snap.source, snap.diagnostic
        );
        assert!(snap.source.contains("auto-launched"), "{}", snap.source);
        assert_eq!(snap.terminals.len(), 1);
        assert_eq!(snap.terminals[0].label, "t1 shell");
        let invocations = std::fs::read_to_string(&record).unwrap();
        assert_eq!(invocations.trim(), "server start", "{invocations}");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Slow `hc server start` (refs #755): the command
    /// itself takes longer than the socket-poll wait, and
    /// the socket answers shortly after it exits. The poll
    /// budget must start at command exit — anchoring it at
    /// command start leaves no budget and falls back to
    /// demo even though the core came up.
    #[cfg(unix)]
    #[test]
    fn auto_launch_slow_server_start_connects_after_exit() {
        let dir =
            std::env::temp_dir().join(format!("rtui-hc-launch-slow-start-{}", std::process::id()));
        let record = dir.join("invocations.txt");
        let pidfile = dir.join("server.pid");
        // server start sleeps 1.2s (> 600ms poll wait),
        // then the socket stub binds 300ms after exit.
        let script = format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$*\" >> '{record}'\n\
             sleep 1.2\n\
             python3 - \"$HC_SOCKET\" <<'PYEOF' &\n\
             import socket, sys, json, os, time\n\
             time.sleep(0.3)\n\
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
        let auto = AutoLaunch {
            enabled: true,
            hc_path: Some(bin),
            ..Default::default()
        };
        let mut attempted = false;
        let (snap, first) = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_millis(600),
            Duration::from_secs(5),
        );
        if let Ok(pid) = std::fs::read_to_string(&pidfile) {
            let _ = std::process::Command::new("kill").arg(pid.trim()).status();
        }
        assert!(first.is_none(), "existing terminal: no first shell");
        assert!(
            snap.live,
            "slow server start must connect live, not demo: source: {} diagnostic: {:?}",
            snap.source, snap.diagnostic
        );
        assert!(snap.source.contains("auto-launched"), "{}", snap.source);
        let invocations = std::fs::read_to_string(&record).unwrap();
        assert_eq!(invocations.trim(), "server start", "{invocations}");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Failed `hc server start` (refs #755): immediate
    /// labelled demo with the failure reason — the poll
    /// wait is not spent on a command that already failed.
    #[cfg(unix)]
    #[test]
    fn auto_launch_failed_server_start_demo_immediately() {
        let dir =
            std::env::temp_dir().join(format!("rtui-hc-launch-failed-{}", std::process::id()));
        let bin = fake_hc(&dir, "#!/bin/sh\necho 'boom' >&2\nexit 3\n");
        let socket = dir.join("default.sock");
        let auto = AutoLaunch {
            enabled: true,
            hc_path: Some(bin),
            ..Default::default()
        };
        let mut attempted = false;
        let started = std::time::Instant::now();
        let (snap, first) = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_secs(5),
            Duration::from_secs(5),
        );
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "failed command must not spend the poll wait: {:?}",
            started.elapsed()
        );
        assert!(first.is_none());
        assert!(!snap.live && snap.hc_missing);
        assert!(
            snap.source.contains("hc auto-launch failed"),
            "{}",
            snap.source
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Slow terminal creation (refs #478): server start
    /// answers at once with zero terminals, `run` takes
    /// 1s. The snapshot returns promptly with a
    /// placeholder pane; the spawn result arrives async.
    #[cfg(unix)]
    #[test]
    fn auto_launch_slow_terminal_creation_is_async_placeholder() {
        let dir = std::env::temp_dir().join(format!("rtui-hc-launch-slow-{}", std::process::id()));
        let record = dir.join("invocations.txt");
        let pidfile = dir.join("server.pid");
        let script = format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$*\" >> '{record}'\n\
             if [ \"$1\" = run ]; then sleep 1; exit 0; fi\n\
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
             \x20       result = {{\"terminals\": [], \"machines\": []}} if req[\"method\"] == \"terminal.list\" else {{\"machines\": []}}\n\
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
        let auto = AutoLaunch {
            enabled: true,
            hc_path: Some(bin),
            ..Default::default()
        };
        let mut attempted = false;
        let started = std::time::Instant::now();
        let (snap, first) = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_secs(5),
            Duration::from_secs(5),
        );
        assert!(
            started.elapsed() < Duration::from_millis(900),
            "snapshot must not wait for terminal creation: {:?}",
            started.elapsed()
        );
        assert!(snap.live, "source: {}", snap.source);
        assert_eq!(snap.terminals.len(), 1);
        assert!(is_pending_address(&snap.terminals[0].address));
        assert!(
            snap.terminals[0].output[0].contains("starting shell"),
            "{:?}",
            snap.terminals[0].output
        );
        let first = first.expect("async first shell");
        assert_eq!(first.placeholder, snap.terminals[0].address);
        let result = first
            .rx
            .recv_timeout(Duration::from_secs(5))
            .expect("spawn result arrives");
        assert!(result.is_ok(), "{result:?}");
        if let Ok(pid) = std::fs::read_to_string(&pidfile) {
            let _ = std::process::Command::new("kill").arg(pid.trim()).status();
        }
        let invocations = std::fs::read_to_string(&record).unwrap();
        let lines: Vec<&str> = invocations.lines().collect();
        assert_eq!(lines.len(), 2, "{invocations}");
        assert_eq!(lines[0], "server start");
        assert!(
            lines[1].starts_with("run --bg --name shell "),
            "{invocations}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn auto_launch_missing_or_failing_hc_is_demo_not_crash() {
        let dir = std::env::temp_dir().join(format!("rtui-hc-launch-fail-{}", std::process::id()));
        let socket = dir.join("default.sock");
        // Missing binary: install guidance in the status source.
        let auto = AutoLaunch {
            enabled: true,
            hc_path: Some(PathBuf::from("/nonexistent/hc")),
            ..Default::default()
        };
        let mut attempted = false;
        let (snap, _) = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_millis(300),
            Duration::from_millis(300),
        );
        assert!(!snap.live && snap.hc_missing);
        assert!(snap.source.contains("install hc"), "{}", snap.source);
        // Failing binary: error in source, demo fallback.
        let bin = fake_hc(&dir, "#!/bin/sh\nexit 3\n");
        let auto = AutoLaunch {
            enabled: true,
            hc_path: Some(bin),
            ..Default::default()
        };
        let mut attempted = false;
        let (snap, _) = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_millis(300),
            Duration::from_millis(300),
        );
        assert!(!snap.live && snap.hc_missing);
        assert!(
            snap.source.contains("auto-launch failed"),
            "{}",
            snap.source
        );
        // Disabled / --demo: no attempt recorded.
        let auto = AutoLaunch {
            enabled: false,
            hc_path: None,
            ..Default::default()
        };
        let mut attempted = false;
        let (snap, _) = snapshot_with_auto_launch_wait(
            false,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_millis(300),
            Duration::from_millis(300),
        );
        assert!(!snap.live && !attempted);
        let auto = AutoLaunch::default();
        let (snap, _) = snapshot_with_auto_launch_wait(
            true,
            Some(&socket),
            None,
            &auto,
            &mut attempted,
            Duration::from_millis(300),
            Duration::from_millis(300),
        );
        assert!(!snap.live && !snap.hc_missing && !attempted);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Upstream-compat tests: ported from herdr-app /
    /// herdr-core's own test suites so matching upstream is
    /// proven by upstream's cases, not just our reading.
    /// Pinned: herdrdev/herdr-app
    /// 3b155aa71d8945d8fc3c5fbeb2be9ac711ce7885,
    /// herdrdev/herdr-core
    /// 2df14d7dde7cbe1160e536e544d3c96f52bd3225
    /// (both Apache-2.0, same as rtui). Mapping table +
    /// not-ported list: docs/upstream-alignment.md.
    #[cfg(unix)]
    mod upstream_compat {
        use super::*;

        fn env(
            pairs: &[(&str, &str)],
        ) -> impl Fn(&str) -> Option<String> {
            let pairs: Vec<(String, String)> = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            move |var: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| k == var)
                    .map(|(_, v)| v.clone())
            }
        }

        fn fake_version_hc(dir: &Path, name: &str) -> PathBuf {
            let bin = fake_hc(
                dir,
                "#!/bin/sh\necho 'hc 0.1.23'\n",
            );
            if name != "hc" {
                let renamed = dir.join(name);
                std::fs::rename(&bin, &renamed).unwrap();
                renamed
            } else {
                bin
            }
        }

        /// Upstream: herdr-app src/core_bin.rs
        /// `a_login_shell_answer_is_the_path_inside_the_frame`
        /// (cases verbatim; OsString -> String seam).
        #[test]
        fn login_shell_answer_is_the_path_inside_the_frame() {
            for path in [
                "/opt/homebrew/bin:/usr/bin::/bin",
                ".:/custom/agents/bin:/usr/bin",
                "~/bin:/opt/$x/bin:bin",
                ":/usr/bin:",
                ":",
            ] {
                let framed =
                    format!("Welcome!\nherdr-path[{path}]herdr-path\nbye\n");
                assert_eq!(
                    login_path_answer(&framed).as_deref(),
                    Some(path),
                    "{path:?}"
                );
            }
            // What nushell answers, a shell that printed
            // nothing, and an unexpanded PATH.
            for garbage in [
                "Error: nu::parser::missing_flag_param",
                "",
                "/usr/bin:/bin",
                "herdr-path[]herdr-path",
                "herdr-path[$PATH]herdr-path",
            ] {
                assert_eq!(login_path_answer(garbage), None, "{garbage:?}");
            }
        }

        /// Upstream: herdr-app src/core_bin.rs
        /// `only_a_binary_that_says_hc_counts` (adapted:
        /// fake scripts in a temp dir instead of the
        /// tests/fixtures/core-bin pair; configured-core
        /// lookup through the trace seam).
        #[test]
        fn only_a_binary_that_says_hc_counts() {
            let dir = std::env::temp_dir()
                .join(format!("rtui-up-version-{}", std::process::id()));
            let wrong = fake_hc(&dir, "#!/bin/sh\necho 'hc (window manager)'\n");
            // Upstream fixture's wrong hc prints something not
            // starting with "hc "; a version-shaped impostor
            // is the harder case and also must not count
            // unless it says `hc X.Y.Z` — here it does say
            // `hc (`, which upstream's starts_with("hc ")
            // ACCEPTS. Pin upstream behavior honestly:
            assert_eq!(
                hc_version(&wrong).as_deref(),
                Some("hc (window manager)"),
                "upstream rule is starts_with(\"hc \") only"
            );
            let not_hc = fake_hc(
                &dir.join("other"),
                "#!/bin/sh\necho 'something else 1.0'\n",
            );
            assert_eq!(hc_version(&not_hc), None);
            let real = fake_version_hc(&dir.join("real"), "herdr-core");
            assert_eq!(hc_version(&real).as_deref(), Some("hc 0.1.23"));
            let search = find_hc_binary_trace_from(
                None,
                Some(real.to_str().unwrap()),
                Some("settings.json"),
                &env(&[("PATH", "/nonexistent")]),
                None,
                &|| None,
            );
            assert_eq!(search.found, Some(real));
        }

        /// Upstream: core_bin::usual_dirs + names order
        /// (no direct upstream unit test on Linux; macOS
        /// bundle test adapted to the full list).
        #[test]
        fn usual_dirs_and_names_match_upstream() {
            let home = Path::new("/home/test");
            let dirs = usual_dirs(Some(home), &env(&[]));
            let expected: Vec<PathBuf> = [
                "/home/test/.local/bin",
                "/opt/homebrew/bin",
                "/usr/local/bin",
                "/home/test/.local/share/mise/shims",
                "/home/test/.nix-profile/bin",
                "/run/current-system/sw/bin",
                "/home/test/.cargo/bin",
            ]
            .iter()
            .map(PathBuf::from)
            .collect();
            #[cfg(target_os = "macos")]
            let expected = {
                let mut e = expected;
                e.push(PathBuf::from(
                    "/home/test/.local/share/herdr-core/current/Contents/MacOS",
                ));
                e.push(PathBuf::from(
                    "/home/test/.local/share/herdr-core/Herdr Core.app/Contents/MacOS",
                ));
                e
            };
            assert_eq!(dirs, expected);
            assert_eq!(
                core_names(Path::new("/x")),
                [PathBuf::from("/x/herdr-core"), PathBuf::from("/x/hc")]
            );
        }

        /// Upstream find_host order (core_bin.rs): configured
        /// `core`, HERDR_CORE_DIRS replaces, PATH+usual quick
        /// places, login-shell PATH last. rtui beside-exe
        /// bundled step sits between usual and login.
        #[test]
        fn find_order_matches_upstream() {
            let root = std::env::temp_dir()
                .join(format!("rtui-up-find-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let core_bin = fake_version_hc(&root.join("corebin"), "herdr-core");
            let path_bin = fake_version_hc(&root.join("pathbin"), "hc");
            let home = root.join("home");
            let usual_bin =
                fake_version_hc(&home.join(".local/bin"), "herdr-core");
            let login_bin = fake_version_hc(&root.join("loginbin"), "hc");
            let login = {
                let dir = root.join("loginbin");
                move || Some(dir.to_string_lossy().into_owned())
            };
            let base_env = |path: &Path| {
                env(&[
                    ("PATH", path.to_str().unwrap()),
                    ("HOME", home.to_str().unwrap()),
                ])
            };
            // Configured core wins over PATH.
            let search = find_hc_binary_trace_from(
                None,
                Some(core_bin.to_str().unwrap()),
                Some("settings.json"),
                &base_env(&root.join("pathbin")),
                None,
                &login,
            );
            assert_eq!(search.found, Some(core_bin.clone()));
            // ~/ expansion in core (upstream expand()).
            let search = find_hc_binary_trace_from(
                None,
                Some("~/.local/bin/herdr-core"),
                Some("settings.json"),
                &base_env(&root.join("pathbin")),
                None,
                &login,
            );
            assert_eq!(search.found, Some(usual_bin.clone()));
            // Missing core falls through to PATH (upstream).
            let search = find_hc_binary_trace_from(
                None,
                Some("/nonexistent/herdr-core"),
                Some("herdr-app home settings.json (core key only)"),
                &base_env(&root.join("pathbin")),
                None,
                &login,
            );
            assert_eq!(search.found, Some(path_bin.clone()));
            assert!(
                search.trace.iter().any(|t| t.contains("falling through")),
                "{:?}",
                search.trace
            );
            // PATH beats usual dirs; usual beats login.
            let search = find_hc_binary_trace_from(
                None,
                None,
                None,
                &base_env(Path::new("/nonexistent")),
                None,
                &login,
            );
            assert_eq!(search.found, Some(usual_bin.clone()));
            // Login-shell PATH is last: only when quick
            // places and beside-exe miss. HOME without a core.
            let empty_home = root.join("empty-home");
            std::fs::create_dir_all(&empty_home).unwrap();
            let search = find_hc_binary_trace_from(
                None,
                None,
                None,
                &env(&[
                    ("PATH", "/nonexistent"),
                    ("HOME", empty_home.to_str().unwrap()),
                ]),
                None,
                &login,
            );
            assert_eq!(search.found, Some(login_bin.clone()));
            // HERDR_CORE_DIRS replaces PATH/usual/login.
            let env_dirs = root.join("envdirs");
            let env_bin = fake_version_hc(&env_dirs, "hc");
            let search = find_hc_binary_trace_from(
                None,
                None,
                None,
                &env(&[
                    ("PATH", root.join("pathbin").to_str().unwrap()),
                    ("HOME", home.to_str().unwrap()),
                    ("HERDR_CORE_DIRS", env_dirs.to_str().unwrap()),
                ]),
                None,
                &login,
            );
            assert_eq!(search.found, Some(env_bin));
            let empty_dirs = root.join("empty-dirs");
            std::fs::create_dir_all(&empty_dirs).unwrap();
            let search = find_hc_binary_trace_from(
                None,
                None,
                None,
                &env(&[
                    ("PATH", root.join("pathbin").to_str().unwrap()),
                    ("HOME", home.to_str().unwrap()),
                    ("HERDR_CORE_DIRS", empty_dirs.to_str().unwrap()),
                ]),
                None,
                &login,
            );
            assert_eq!(search.found, None, "HERDR_CORE_DIRS replaces: {:?}", search.trace);
            // Wrong-version hc on PATH is skipped for usual.
            let wrong_dir = root.join("wrongbin");
            let _ = fake_hc(&wrong_dir, "#!/bin/sh\necho 'nope 1.0'\n");
            let search = find_hc_binary_trace_from(
                None,
                None,
                None,
                &base_env(&wrong_dir),
                None,
                &login,
            );
            assert_eq!(search.found, Some(usual_bin));
            std::fs::remove_dir_all(&root).ok();
        }

        /// Upstream socket rule (herdr-core paths.rs +
        /// platform/unix.rs endpoints): HC_SOCKET, else
        /// config.toml socket, else XDG_RUNTIME_DIR, else
        /// /run/user/`<uid>` when it exists, else state dir
        /// (XDG_STATE_HOME wins). rtui fallbacks follow,
        /// labelled.
        #[test]
        fn socket_rule_matches_upstream() {
            // XDG_RUNTIME_DIR chosen first.
            let get = env(&[
                ("HOME", "/home/u"),
                ("XDG_RUNTIME_DIR", "/run/user/1000"),
                ("XDG_STATE_HOME", "/state"),
                ("TMPDIR", "/tmp"),
            ]);
            let traced =
                socket_candidates_traced_from(None, None, &get, Some("1000"));
            assert_eq!(
                traced[0].0,
                PathBuf::from("/run/user/1000/herdr-core/default.sock")
            );
            assert!(traced[0].1.starts_with("upstream:"), "{:?}", traced[0]);
            // No runtime dir, /run/user/`<uid>` absent:
            // XDG_STATE_HOME state socket is upstream-chosen.
            let get = env(&[
                ("HOME", "/home/u"),
                ("XDG_STATE_HOME", "/state"),
                ("TMPDIR", "/tmp"),
            ]);
            let traced =
                socket_candidates_traced_from(None, None, &get, Some("999999"));
            assert_eq!(
                traced[0].0,
                PathBuf::from("/state/herdr-core/default/default.sock")
            );
            assert!(traced[0].1.contains("XDG_STATE_HOME"), "{:?}", traced[0]);
            // Fallbacks still listed after, labelled.
            assert!(
                traced.iter().any(|(p, l)| p
                    == &PathBuf::from("/tmp/herdr-core/default.sock")
                    && l.starts_with("fallback:")),
                "{traced:?}"
            );
            // HC_SOCKET beats config/runtime; config.toml
            // socket beats runtime.
            let root = std::env::temp_dir()
                .join(format!("rtui-up-sock-{}", std::process::id()));
            let config_dir = root.join("config/herdr-core");
            std::fs::create_dir_all(&config_dir).unwrap();
            std::fs::write(
                config_dir.join("config.toml"),
                "# comment\nsocket = \"/custom/core.sock\" # trailing\n",
            )
            .unwrap();
            let get = env(&[
                ("HOME", "/home/u"),
                ("XDG_RUNTIME_DIR", "/run/user/1000"),
                ("XDG_CONFIG_HOME", root.join("config").to_str().unwrap()),
            ]);
            let traced =
                socket_candidates_traced_from(None, None, &get, Some("1000"));
            assert_eq!(traced[0].0, PathBuf::from("/custom/core.sock"));
            assert!(traced[0].1.contains("config.toml"), "{:?}", traced[0]);
            let get = env(&[
                ("HOME", "/home/u"),
                ("HC_SOCKET", "/env/core.sock"),
                ("XDG_CONFIG_HOME", root.join("config").to_str().unwrap()),
            ]);
            let traced =
                socket_candidates_traced_from(None, None, &get, Some("1000"));
            assert_eq!(traced[0].0, PathBuf::from("/env/core.sock"));
            assert_eq!(traced[1].0, PathBuf::from("/custom/core.sock"));
            std::fs::remove_dir_all(&root).ok();
            // config.toml parse: section socket is not
            // top-level; literal strings work.
            assert_eq!(
                parse_core_config_socket("[x]\nsocket = \"/no.sock\"\n"),
                None
            );
            assert_eq!(
                parse_core_config_socket("socket = '/lit.sock'\n"),
                Some(PathBuf::from("/lit.sock"))
            );
        }

        /// Upstream: herdr-core paths.rs
        /// `a_session_name_is_trimmed_and_must_fit_in_a_path`
        /// (adapted: rtui's allowlist is stricter — #81 —
        /// so upstream-allowed names with spaces/dots at
        /// the edges stay rejected; documented divergence).
        #[test]
        fn session_name_trimmed_and_must_fit_in_a_path() {
            // Trimming matches upstream (cmd's `set` space).
            let get = env(&[("HOME", "/home/u"), ("HC_SESSION", "smoke ")]);
            let candidates =
                socket_candidates_from(None, None, &get, Some("999999"));
            assert!(
                candidates[0].to_string_lossy().contains("smoke"),
                "{candidates:?}"
            );
            assert!(valid_session_name("MyTest"));
            for bad in ["a/b", "a\\b", "a:b", "..", "a\tb"] {
                assert!(!valid_session_name(bad), "{bad:?}");
            }
        }
    }

    /// --debug trace: no hc anywhere, captured auto-launch
    /// stderr, other-session socket reported with next step.
    #[cfg(unix)]
    #[test]
    fn debug_trace_reports_discovery_and_captured_stderr() {
        let root = std::env::temp_dir()
            .join(format!("rtui-debug-trace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let bin = fake_hc(
            &root.join("bin"),
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'hc 0.1.23'; exit 0; fi\necho 'boom: core already running elsewhere' >&2\nexit 3\n",
        );
        let get = |var: &str| match var {
            "HOME" => Some(home.to_string_lossy().into_owned()),
            "PATH" => Some("/nonexistent".into()),
            "SHELL" => Some("/bin/sh".into()),
            _ => None,
        };
        let auto = AutoLaunch {
            enabled: true,
            core: Some(bin.to_string_lossy().into_owned()),
            core_source: Some("settings.json".into()),
            ..Default::default()
        };
        let socket = root.join("default.sock");
        let debug = debug_hc_from(
            false,
            Some(&socket),
            None,
            &auto,
            &get,
            Some("999999"),
            None,
            Duration::from_millis(500),
            Duration::from_millis(500),
            &|| None,
        );
        let text = debug.lines.join("\n");
        assert!(!debug.snapshot.live);
        assert!(text.contains("core setting (settings.json)"), "{text}");
        assert!(
            text.contains("boom: core already running elsewhere"),
            "{text}"
        );
        assert!(text.contains("verdict: NOT LIVE"), "{text}");
        assert!(text.contains("next step:"), "{text}");
        assert!(text.contains("other herdr-core sockets"), "{text}");
        // --no-auto-launch: launch skipped, binary not run.
        let auto_off = AutoLaunch {
            enabled: false,
            ..auto.clone()
        };
        let debug = debug_hc_from(
            false,
            Some(&socket),
            None,
            &auto_off,
            &get,
            Some("999999"),
            None,
            Duration::from_millis(500),
            Duration::from_millis(500),
            &|| None,
        );
        let text = debug.lines.join("\n");
        assert!(text.contains("skipped — disabled"), "{text}");
        assert!(!text.contains("boom:"), "{text}");
        std::fs::remove_dir_all(&root).ok();
    }

    /// Other-session scan: a live core under a non-default
    /// session is reported (not auto-connected) with the
    /// --session next step.
    #[cfg(unix)]
    #[test]
    fn debug_scan_reports_other_live_session() {
        use std::io::BufRead as _;
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixListener;
        // Short /tmp path: macOS temp_dir + state path exceeds SUN_LEN (104).
        let root = std::path::PathBuf::from(format!("/tmp/rtui-dbg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let state = root.join("state/herdr-core/other");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::set_permissions(
            root.join("state/herdr-core"),
            std::fs::Permissions::from_mode(0o700),
        )
        .unwrap();
        std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o700))
            .unwrap();
        let other_sock = state.join("other.sock");
        let listener = UnixListener::bind(&other_sock).unwrap();
        std::fs::set_permissions(
            &other_sock,
            std::fs::Permissions::from_mode(0o700),
        )
        .unwrap();
        let server = std::thread::spawn(move || {
            // Scan probe: terminal.list + machine.list.
            for _ in 0..2 {
                let Ok((stream, _)) = listener.accept() else { return };
                let mut reader =
                    std::io::BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                let req: Value = serde_json::from_str(&line).unwrap();
                let result = if req["method"] == "terminal.list" {
                    json!({"terminals": [], "machines": []})
                } else {
                    json!({"machines": []})
                };
                let mut w = stream;
                let _ = writeln!(
                    w,
                    "{}",
                    json!({"jsonrpc": "2.0", "id": req["id"], "result": result})
                );
            }
        });
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let get = |var: &str| match var {
            "HOME" => Some(home.to_string_lossy().into_owned()),
            "XDG_STATE_HOME" => {
                Some(root.join("state").to_string_lossy().into_owned())
            }
            "PATH" => Some("/nonexistent".into()),
            _ => None,
        };
        let auto = AutoLaunch { enabled: false, ..Default::default() };
        let debug = debug_hc_from(
            false,
            None,
            None,
            &auto,
            &get,
            Some("999999"),
            None,
            Duration::from_millis(500),
            Duration::from_millis(500),
            &|| None,
        );
        let text = debug.lines.join("\n");
        assert_eq!(debug.other_live, vec![other_sock.clone()], "{text}");
        assert!(!debug.snapshot.live, "report-only, no auto-connect");
        assert!(text.contains("--session other"), "{text}");
        drop(server);
        std::fs::remove_dir_all(&root).ok();
    }

    /// hc's piped JSON error renders as message + hint,
    /// never JSON syntax (refs #485); other output is the
    /// verbatim excerpt it always was.
    #[test]
    fn hc_json_error_excerpt_is_human_text() {
        let with_hint = output_excerpt(
            r#"{"error":{"kind":"spawn_failed","message":"cannot start folder /missing: No such file or directory (os error 2)","hint":"check the cwd"}}"#,
        );
        assert_eq!(
            with_hint,
            "cannot start folder /missing: No such file or directory (os error 2) | hint: check the cwd"
        );
        assert!(!with_hint.contains("spawn_failed"), "{with_hint}");

        for stderr in [
            r#"{"error":{"kind":"spawn_failed","message":"cannot start \"/bin/bash\": No such file or directory (os error 2)"}}"#,
            r#"{"error":{"kind":"spawn_failed","message":"cannot start \"/bin/bash\": No such file or directory (os error 2)","hint":"  "}}"#,
        ] {
            assert_eq!(
                output_excerpt(stderr),
                "cannot start \"/bin/bash\": No such file or directory (os error 2)"
            );
        }

        assert_eq!(
            output_excerpt("plain failure\nsecond line\n"),
            "plain failure | second line"
        );
        assert_eq!(
            output_excerpt(r#"{"error":{"kind":"spawn_failed","message":""}}"#),
            r#"{"error":{"kind":"spawn_failed","message":""}}"#
        );
    }

    /// Captured hc output is bounded and deadlock-safe:
    /// chatty stderr truncates, hanging hc is killed with
    /// its stderr preserved.
    #[cfg(unix)]
    #[test]
    fn hc_command_capture_bounded_and_hanging_killed() {
        let dir = std::env::temp_dir().join(format!("rtui-hc-capture-{}", std::process::id()));
        let chatty = fake_hc(
            &dir,
            "#!/bin/sh\ni=0; while [ $i -lt 5000 ]; do echo \"line $i padding padding\" >&2; i=$((i+1)); done; exit 3\n",
        );
        let outcome =
            run_hc_command_outcome(&chatty, &[], None, None, Some(Duration::from_secs(5)));
        assert!(!outcome.ok);
        assert!(
            outcome.stderr.contains("truncated"),
            "{}",
            &outcome.stderr[..200]
        );
        assert!(outcome.stderr.len() < 16 * 1024);
        let hanging = fake_hc(
            &dir.join("hang"),
            "#!/bin/sh\necho 'starting…' >&2\nsleep 30\n",
        );
        let started = std::time::Instant::now();
        let outcome =
            run_hc_command_outcome(&hanging, &[], None, None, Some(Duration::from_millis(300)));
        assert!(!outcome.ok);
        assert!(outcome.detail.contains("killed"), "{}", outcome.detail);
        assert!(outcome.stderr.contains("starting"), "{}", outcome.stderr);
        assert!(started.elapsed() < Duration::from_secs(5));
        std::fs::remove_dir_all(&dir).ok();
    }
}

/// One-command reach (refs #606): `herdr-rtui reach
/// read|send|keys <pane> …` with zero discovery — socket
/// from the same candidates the TUI uses ($HC_SOCKET,
/// $HC_SESSION, default session), caller passthrough from
/// $HC_TERMINAL_ID (already set in-pane; absent = unknown
/// caller, honest `? ◎`, never inferred). `send` runs the
/// connected loop: send, wait for the turn, read back and
/// print the screen. Reach events fire exactly as direct
/// hc calls (same RPCs).
pub fn reach_verb(args: &[String]) -> Result<String, String> {
    let usage = "usage: herdr-rtui reach read <pane> [--lines N] | reach send <pane> <text...> | reach keys <pane> <key...>";
    let (op, pane, rest) = match args {
        [op, pane, rest @ ..] if matches!(op.as_str(), "read" | "send" | "keys") => {
            (op.as_str(), pane.as_str(), rest)
        }
        _ => return Err(usage.into()),
    };
    let socket = socket_candidates()
        .into_iter()
        .find(|p| p.exists())
        .ok_or("reach: no hc socket found (is herdr-core running? $HC_SESSION/$HC_SOCKET)")?;
    let caller = std::env::var("HC_TERMINAL_ID")
        .ok()
        .filter(|v| !v.trim().is_empty());
    let mut params = json!({"terminal": pane});
    if let Some(c) = &caller {
        params["caller"] = json!(c);
    }
    let read = |socket: &PathBuf, params: &Value| -> Result<String, String> {
        let result = rpc_call(socket, "terminal.read", params.clone(), 10_000)?;
        Ok(decode_read_result(&result)?.join("\n"))
    };
    match op {
        "read" => {
            let mut p = params.clone();
            if let Some(i) = rest.iter().position(|a| a == "--lines") {
                let n: u64 = rest
                    .get(i + 1)
                    .and_then(|v| v.parse().ok())
                    .ok_or("reach read: --lines needs a number")?;
                p["lines"] = json!(n);
            }
            read(&socket, &p)
        }
        "send" => {
            if rest.is_empty() {
                return Err(usage.into());
            }
            let mut p = params.clone();
            p["text"] = json!(rest.join(" "));
            rpc_call(&socket, "terminal.send", p, 65_000)?;
            // Wait for the turn this send started, then read
            // back: the connected loop in one command.
            let mut w = params.clone();
            w["timeout"] = json!(10.0);
            let _ = rpc_call(&socket, "terminal.wait", w, 20_000);
            read(&socket, &params)
        }
        _ => {
            if rest.is_empty() {
                return Err(usage.into());
            }
            let mut p = params.clone();
            p["keys"] = json!(rest);
            rpc_call(&socket, "terminal.keys", p, 65_000)?;
            read(&socket, &params)
        }
    }
}
