use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub type CoreStream = UnixStream;

pub fn connect_core(path: &Path) -> std::io::Result<CoreStream> {
    UnixStream::connect(path)
}

/// Minimal HTTP/1.1 GET over a Unix socket (tailscaled LocalAPI).
/// Returns the response body on HTTP 200, an error naming the status
/// otherwise. No SDK, no HTTP crate: one request shape only.
pub fn http_get_unix(socket: &Path, request_path: &str) -> Result<String, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| format!("whois: cannot connect {}: {e}", socket.display()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    // LocalAPI requires this Host value; it is not a real hostname.
    let request = format!(
        "GET {request_path} HTTP/1.1\r\nHost: local-tailscaled.sock\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("whois: write failed: {e}"))?;
    let mut raw = String::new();
    stream
        .read_to_string(&mut raw)
        .map_err(|e| format!("whois: read failed: {e}"))?;
    let (head, body) = raw
        .split_once("\r\n\r\n")
        .ok_or_else(|| "whois: malformed LocalAPI response".to_string())?;
    let status = head.lines().next().unwrap_or("");
    if !status.contains(" 200") {
        return Err(format!("whois: LocalAPI answered {status:?}"));
    }
    // tailscaled answers with Content-Length, not chunked, for whois.
    // If that ever changes, fail plainly instead of misparsing.
    if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        return Err("whois: chunked LocalAPI response not supported".into());
    }
    Ok(body.to_string())
}

/// Local hc socket candidates, mirroring herdr-rtui's discovery
/// (`crates/herdr-rtui/src/hc.rs`, which follows upstream paths.rs):
/// explicit socket, `$HC_SOCKET`, herdr-core config `socket`, then
/// session paths. Duplicated, not shared, so this crate carries no
/// TUI dependency and can move into herdr-core as-is.
pub fn socket_candidates(
    socket_override: Option<&Path>,
    session_override: Option<&str>,
) -> Vec<PathBuf> {
    socket_candidates_from(socket_override, session_override, &|v| {
        std::env::var(v).ok()
    })
}

fn socket_candidates_from(
    socket_override: Option<&Path>,
    session_override: Option<&str>,
    get: &dyn Fn(&str) -> Option<String>,
) -> Vec<PathBuf> {
    let session = session_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            get("HC_SESSION")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "default".into());
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    // An explicit socket is authoritative: never fall through to a
    // discovered core, which could be a different session than the
    // operator meant to expose.
    if let Some(p) = socket_override {
        return vec![p.to_path_buf()];
    }
    if let Some(p) = get("HC_SOCKET").filter(|v| !v.is_empty()) {
        return vec![PathBuf::from(p)];
    }
    if let Some(socket) = core_config_socket(get) {
        push(socket);
    }
    if valid_session_name(&session) {
        let sock = format!("{session}.sock");
        if let Some(dir) = get("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
            push(PathBuf::from(dir).join("herdr-core").join(&sock));
        }
        if let Some(dir) = get("TMPDIR").filter(|v| !v.is_empty()) {
            push(PathBuf::from(dir).join("herdr-core").join(&sock));
        }
        if let Some(prefix) = get("PREFIX").filter(|v| !v.is_empty()) {
            push(PathBuf::from(prefix).join("tmp/herdr-core").join(&sock));
        }
        if let Some(uid) = own_uid() {
            push(PathBuf::from(format!("/run/user/{uid}/herdr-core/{sock}")));
        }
        let state_home = get("XDG_STATE_HOME")
            .filter(|v| Path::new(v).is_absolute())
            .map(PathBuf::from)
            .or_else(|| {
                get("HOME")
                    .filter(|v| Path::new(v).is_absolute())
                    .map(|h| PathBuf::from(h).join(".local/state"))
            });
        if let Some(state) = state_home {
            push(state.join("herdr-core").join(&session).join(&sock));
        }
    }
    out
}

/// Top-level `socket = "…"` in herdr-core's config.toml (minimal
/// parse, same as herdr-rtui's; the core reports a broken config).
fn core_config_socket(get: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let config_home = get("XDG_CONFIG_HOME")
        .filter(|v| Path::new(v).is_absolute())
        .map(PathBuf::from)
        .or_else(|| {
            get("HOME")
                .filter(|v| Path::new(v).is_absolute())
                .map(|h| PathBuf::from(h).join(".config"))
        })?;
    let text = std::fs::read_to_string(config_home.join("herdr-core/config.toml")).ok()?;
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

fn valid_session_name(session: &str) -> bool {
    !session.is_empty()
        && session != "."
        && session != ".."
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn own_uid() -> Option<String> {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1).map(str::to_string))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_order_and_session() {
        let get = |v: &str| match v {
            "HC_SOCKET" => Some("/env/hc.sock".into()),
            "XDG_RUNTIME_DIR" => Some("/run/user/1000".into()),
            "HOME" => Some("/home/u".into()),
            _ => None,
        };
        // Explicit socket / $HC_SOCKET are authoritative, no fallthrough.
        let got = socket_candidates_from(Some(Path::new("/explicit.sock")), Some("work"), &get);
        assert_eq!(got, [PathBuf::from("/explicit.sock")]);
        let got = socket_candidates_from(None, Some("work"), &get);
        assert_eq!(got, [PathBuf::from("/env/hc.sock")]);
        let get = |v: &str| match v {
            "XDG_RUNTIME_DIR" => Some("/run/user/1000".into()),
            "HOME" => Some("/home/u".into()),
            _ => None,
        };
        let got = socket_candidates_from(None, Some("work"), &get);
        assert!(got.contains(&PathBuf::from("/run/user/1000/herdr-core/work.sock")));
        assert!(got.contains(&PathBuf::from(
            "/home/u/.local/state/herdr-core/work/work.sock"
        )));
    }

    #[test]
    fn invalid_session_derives_no_path() {
        let get = |v: &str| match v {
            "HOME" => Some("/home/u".into()),
            _ => None,
        };
        let got = socket_candidates_from(None, Some("../escape"), &get);
        assert!(got.iter().all(|p| !p.to_string_lossy().contains("escape")));
    }
}
