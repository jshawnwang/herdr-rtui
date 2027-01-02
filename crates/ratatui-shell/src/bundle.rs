//! `herdr.bundle(action, params, opts?)` host op (refs #537):
//! typed native primitives so a trusted QuickJS mod can
//! self-upgrade a local bundle directory — fetch an artifact
//! over https with a size cap, verify its sha256, extract a
//! `tar.gz` with a path jail, recombine in a staging dir, and
//! flip `current`/`previous` atomically — with no external
//! runtime and no external `curl`/`tar`/`sha256sum` programs.
//!
//! This is a herdr-rtui extension: upstream herdr-app has no
//! equivalent binding, so a mod using `herdr.bundle` does not
//! run unmodified upstream (compat cost, stated in
//! `docs/mod-compat.md`). It is deliberately not a generic
//! fetch/fs API: every action is typed, every path is
//! relative to the caller-supplied bundle `root`, and unknown
//! actions/params reject.
//!
//! Trust model, stated plainly: an installed mod is trusted
//! code (upstream's model, same as `herdr.exec`). The jail
//! here is accident and archive-traversal protection — a
//! malicious archive entry or a typo'd `../` must not write
//! outside the bundle — not a sandbox against the mod itself,
//! which could `exec` anything anyway. Live TUI only:
//! demo/`--snapshot`/`--check` reject clearly and never touch
//! the network or disk (rtui check stays side-effect free).
//!
//! Every failure is named: `herdr.bundle: <action>: ...`
//! with the path/cause and, where useful, the next step.
//! Ops serialise process-wide on a mutex (like worktree), so
//! a flip never races a fetch into the same bundle.

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Fetch size cap: default and hard ceiling (bytes).
pub const FETCH_DEFAULT_MAX: u64 = 256 * 1024 * 1024;
pub const FETCH_HARD_MAX: u64 = 1024 * 1024 * 1024;
/// Extract caps: total extracted bytes / regular files.
pub const EXTRACT_DEFAULT_MAX_BYTES: u64 = 1024 * 1024 * 1024;
pub const EXTRACT_DEFAULT_MAX_FILES: u64 = 20_000;
pub const EXTRACT_HARD_MAX_FILES: u64 = 100_000;
/// Read/write text caps.
pub const READ_DEFAULT_MAX: u64 = 1024 * 1024;
pub const READ_HARD_MAX: u64 = 8 * 1024 * 1024;
pub const WRITE_MAX: usize = 1024 * 1024;
/// `list` entry cap.
pub const LIST_MAX: usize = 1000;
/// Fetch timeout: default and clamp ceiling (ms).
pub const FETCH_TIMEOUT_DEFAULT_MS: u64 = 300_000;
pub const FETCH_TIMEOUT_CAP_MS: u64 = 600_000;
const MAX_REDIRECTS: usize = 5;
const MAX_PATH_LEN: usize = 4096;
const MAX_URL_LEN: usize = 8192;

static BUNDLE_LOCK: Mutex<()> = Mutex::new(());
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub const ACTIONS: &[&str] = &[
    "fetch", "sha256", "extract", "read", "write", "stat", "list", "mkdir", "copy", "rename",
    "remove", "flip", "swap", "chmod",
];

/// Host-derived context for one bundle request. The bundle
/// `root` itself is a param (the mod owns its bundle layout);
/// nothing else comes from the host.
#[derive(Debug, Clone)]
pub struct BundleContext {
    /// Live hc only, like `herdr.exec`: demo rejects clearly.
    pub live: bool,
}

fn err(action: &str, msg: impl std::fmt::Display) -> String {
    format!("herdr.bundle: {action}: {msg}")
}

/// Allowed params per action (`root` always required).
fn allowed_params(action: &str) -> Option<&'static [&'static str]> {
    Some(match action {
        "fetch" => &["root", "url", "dest", "sha256", "maxBytes", "timeoutMs"],
        "sha256" => &["root", "path"],
        "extract" => &["root", "archive", "dest", "maxBytes", "maxFiles"],
        "read" => &["root", "path", "maxBytes"],
        "write" => &["root", "path", "text", "mode"],
        "stat" | "list" | "mkdir" | "remove" => &["root", "path"],
        "copy" => &["root", "from", "to", "exclude"],
        "rename" => &["root", "from", "to"],
        "flip" => &["root", "staging", "current", "previous"],
        "swap" => &["root", "a", "b"],
        "chmod" => &["root", "path", "mode"],
        _ => return None,
    })
}

struct Request {
    action: String,
    params: Map<String, Value>,
    timeout_ms: Option<u64>,
}

fn validate_request(params_json: &str) -> Result<Request, String> {
    let v: Value = serde_json::from_str(params_json)
        .map_err(|e| err("request", format!("bad request params: {e}")))?;
    let obj = v
        .as_object()
        .ok_or_else(|| err("request", "request must be an object"))?;
    for key in obj.keys() {
        if !["action", "params", "timeout_ms"].contains(&key.as_str()) {
            return Err(err("request", format!("unknown field {key:?} rejected")));
        }
    }
    let action = obj
        .get("action")
        .and_then(|a| a.as_str())
        .ok_or_else(|| err("request", "action must be a string"))?
        .to_string();
    let allowed = allowed_params(&action).ok_or_else(|| {
        err(
            &action,
            format!("unknown action — typed actions are {}", ACTIONS.join(", ")),
        )
    })?;
    let params = obj
        .get("params")
        .and_then(|p| p.as_object())
        .ok_or_else(|| err(&action, "params must be an object"))?
        .clone();
    for key in params.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(err(
                &action,
                format!(
                    "unknown param {key:?} rejected (allowed: {})",
                    allowed.join(", ")
                ),
            ));
        }
    }
    let timeout_ms = match obj.get("timeout_ms") {
        None | Some(Value::Null) => None,
        Some(raw) => Some(parse_timeout(&action, raw)?),
    };
    Ok(Request {
        action,
        params,
        timeout_ms,
    })
}

fn parse_timeout(action: &str, raw: &Value) -> Result<u64, String> {
    let ms = raw.as_f64().ok_or_else(|| {
        err(
            action,
            "timeoutMs must be a positive number of milliseconds",
        )
    })?;
    if !ms.is_finite() || ms <= 0.0 {
        return Err(err(
            action,
            "timeoutMs must be a positive number of milliseconds",
        ));
    }
    Ok((ms.floor() as u64).clamp(1, FETCH_TIMEOUT_CAP_MS))
}

fn req_str<'a>(action: &str, params: &'a Map<String, Value>, key: &str) -> Result<&'a str, String> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| err(action, format!("{key} must be a string")))
}

fn opt_u64(
    action: &str,
    params: &Map<String, Value>,
    key: &str,
    default: u64,
    hard_max: u64,
) -> Result<u64, String> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(raw) => {
            let n = raw
                .as_f64()
                .ok_or_else(|| err(action, format!("{key} must be a positive number")))?;
            if !n.is_finite() || n <= 0.0 || n.fract() != 0.0 {
                return Err(err(action, format!("{key} must be a positive integer")));
            }
            let n = n as u64;
            if n > hard_max {
                return Err(err(action, format!("{key} {n} over hard cap {hard_max}")));
            }
            Ok(n)
        }
    }
}

fn opt_mode(
    action: &str,
    params: &Map<String, Value>,
    required: bool,
) -> Result<Option<u32>, String> {
    match params.get("mode") {
        None | Some(Value::Null) => {
            if required {
                Err(err(action, "mode must be a number (e.g. 0o755 = 493)"))
            } else {
                Ok(None)
            }
        }
        Some(raw) => {
            let n = raw
                .as_f64()
                .ok_or_else(|| err(action, "mode must be a number (e.g. 0o755 = 493)"))?;
            if !n.is_finite() || n < 0.0 || n > 0o7777 as f64 || n.fract() != 0.0 {
                return Err(err(action, "mode must be an integer in 0..=0o7777"));
            }
            // setuid/setgid/sticky never survive the host.
            Ok(Some((n as u32) & 0o777))
        }
    }
}

/// Validate + normalise a root-relative path. Rejects
/// absolute paths, `..`, NUL, empty, and (unless `allow_dot`)
/// `"."`. Returns the normalised relative path.
fn rel_path(action: &str, key: &str, raw: &str, allow_dot: bool) -> Result<PathBuf, String> {
    if raw.is_empty() || raw.len() > MAX_PATH_LEN || raw.contains('\0') {
        return Err(err(
            action,
            format!("{key} must be a non-empty relative path up to {MAX_PATH_LEN} chars"),
        ));
    }
    if raw == "." {
        if allow_dot {
            return Ok(PathBuf::new());
        }
        return Err(err(
            action,
            format!("{key} must name a path inside the bundle root, not \".\""),
        ));
    }
    let p = Path::new(raw);
    // Windows drive/UNC shapes are absolute in intent even on
    // Unix; reject them so a bundle layout means the same
    // everywhere.
    let bytes = raw.as_bytes();
    if p.is_absolute()
        || raw.starts_with("\\\\")
        || (bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic())
    {
        return Err(err(
            action,
            format!("{key} {raw:?} is absolute — paths are relative to the bundle root"),
        ));
    }
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(c) => out.push(c),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(err(
                    action,
                    format!("{key} {raw:?} escapes the bundle root (\"..\") — refusing"),
                ));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(err(
                    action,
                    format!("{key} {raw:?} is absolute — paths are relative to the bundle root"),
                ));
            }
        }
    }
    if out.as_os_str().is_empty() {
        if allow_dot {
            return Ok(out);
        }
        return Err(err(
            action,
            format!("{key} must name a path inside the bundle root"),
        ));
    }
    Ok(out)
}

/// The bundle root: absolute, not the filesystem root.
/// Write-ish actions create it; read-ish actions name it
/// missing. Returns the canonical root every jail check is
/// measured against (a symlinked root is the caller's chosen
/// bundle dir, so its real target becomes the jail).
fn bundle_root(action: &str, params: &Map<String, Value>, create: bool) -> Result<PathBuf, String> {
    let raw = req_str(action, params, "root")?;
    if raw.is_empty() || raw.len() > MAX_PATH_LEN || raw.contains('\0') {
        return Err(err(
            action,
            format!("root must be an absolute path up to {MAX_PATH_LEN} chars"),
        ));
    }
    let root = Path::new(raw);
    if !root.is_absolute() {
        return Err(err(
            action,
            format!("root {raw:?} must be an absolute bundle directory path"),
        ));
    }
    if root.parent().is_none() {
        return Err(err(
            action,
            "root must not be the filesystem root — name a bundle directory",
        ));
    }
    if create {
        std::fs::create_dir_all(root)
            .map_err(|e| err(action, format!("cannot create bundle root {raw}: {e}")))?;
    }
    let canon = std::fs::canonicalize(root).map_err(|e| {
        err(
            action,
            format!("bundle root {raw} is not usable ({e}) — create it or fix params.root"),
        )
    })?;
    if !canon.is_dir() {
        return Err(err(action, format!("bundle root {raw} is not a directory")));
    }
    Ok(canon)
}

/// Resolve `rel` under the canonical root, rejecting any
/// existing ancestor (and, when `follow_final`, the final
/// component) that is a symlink escaping the root. Broken
/// symlinks reject when followed; unfollowed final symlinks
/// (remove/rename/flip targets) operate on the link itself.
fn resolve(action: &str, root: &Path, rel: &Path, follow_final: bool) -> Result<PathBuf, String> {
    let mut cur = root.to_path_buf();
    let comps: Vec<_> = rel.components().collect();
    for (i, comp) in comps.iter().enumerate() {
        cur.push(comp.as_os_str());
        let is_final = i + 1 == comps.len();
        if is_final && !follow_final {
            break;
        }
        if let Ok(meta) = std::fs::symlink_metadata(&cur) {
            if meta.file_type().is_symlink() {
                let target = std::fs::canonicalize(&cur).map_err(|e| {
                    err(
                        action,
                        format!(
                            "path {} is a broken symlink ({e}) — refusing",
                            rel.display()
                        ),
                    )
                })?;
                if !target.starts_with(root) {
                    return Err(err(
                        action,
                        format!(
                            "path {} escapes the bundle root through a symlink — refusing",
                            rel.display()
                        ),
                    ));
                }
            }
        }
    }
    Ok(root.join(rel))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex(&h.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_file(action: &str, path: &Path, rel: &Path) -> Result<(String, u64), String> {
    let mut f = std::fs::File::open(path)
        .map_err(|e| err(action, format!("cannot open {}: {e}", rel.display())))?;
    let mut h = Sha256::new();
    let mut total = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| err(action, format!("cannot read {}: {e}", rel.display())))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        total += n as u64;
    }
    Ok((hex(&h.finalize()), total))
}

fn kind_of(meta: &std::fs::Metadata) -> &'static str {
    if meta.is_dir() {
        "dir"
    } else if meta.is_file() {
        "file"
    } else {
        "other"
    }
}

fn tmp_sibling(dest: &Path, tag: &str) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::SeqCst);
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "bundle".into());
    dest.with_file_name(format!(".{name}.{tag}-{}-{seq}", std::process::id()))
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}
#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> std::io::Result<()> {
    Ok(())
}
#[cfg(unix)]
fn get_mode(path: &Path) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .ok()
        .map(|m| m.permissions().mode() & 0o777)
}
#[cfg(not(unix))]
fn get_mode(_path: &Path) -> Option<u32> {
    None
}

/// Validate a fetch URL: https anywhere, http only on
/// loopback (fake-server tests / a local mirror — named, not
/// a silent downgrade). No userinfo, no whitespace/control.
fn validate_url(action: &str, url: &str) -> Result<(), String> {
    if url.is_empty() || url.len() > MAX_URL_LEN || url.chars().any(|c| c.is_control() || c == ' ')
    {
        return Err(err(action, "url must be an https URL without spaces"));
    }
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| err(action, format!("url {url:?} must start with https://")))?;
    if scheme != "https" && scheme != "http" {
        return Err(err(
            action,
            format!("url scheme {scheme:?} rejected — https only (http only on loopback)"),
        ));
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(err(
            action,
            "url must name a host and carry no userinfo credentials",
        ));
    }
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return Err(err(action, "url must name a host"));
    }
    if scheme == "http" && !matches!(host, "127.0.0.1" | "localhost" | "::1") {
        return Err(err(
            action,
            format!(
                "http url host {host:?} rejected — https only (http only on loopback 127.0.0.1/localhost/[::1] for tests/local mirror)"
            ),
        ));
    }
    Ok(())
}

/// Resolve a redirect Location against the current URL
/// (absolute, root-relative, or path-relative), then apply
/// the same scheme/host rules — a redirect never downgrades
/// https to plain http off loopback.
fn resolve_redirect(action: &str, current: &str, location: &str) -> Result<String, String> {
    let next = if location.contains("://") {
        location.to_string()
    } else if let Some(rest) = location.strip_prefix("//") {
        let scheme = current.split("://").next().unwrap_or("https");
        format!("{scheme}://{rest}")
    } else if location.starts_with('/') {
        let (scheme, rest) = current.split_once("://").unwrap_or(("https", ""));
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        format!("{scheme}://{authority}{location}")
    } else {
        let base = current.split(['?', '#']).next().unwrap_or(current);
        match base.rfind('/') {
            Some(i) => format!("{}/{location}", &base[..i]),
            None => location.to_string(),
        }
    };
    validate_url(action, &next)?;
    Ok(next)
}

/// Proxy from environment, like curl/git: corporate networks
/// often only egress via HTTP(S)_PROXY, and a direct TLS
/// attempt there fails with a confusing UnknownIssuer from
/// the intercepting proxy. Honour HTTPS_PROXY/HTTP_PROXY/
/// ALL_PROXY (either case), NO_PROXY suffix list, and never
/// proxy loopback. An unparsable proxy env is a named error,
/// not a silent direct fallback.
pub(crate) fn proxy_for(
    action: &str,
    url: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<ureq::Proxy>, String> {
    let (scheme, rest) = url.split_once("://").unwrap_or(("https", ""));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    }
    .to_ascii_lowercase();
    if matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1") {
        return Ok(None);
    }
    if let Some(no_proxy) = env("NO_PROXY").or_else(|| env("no_proxy")) {
        for entry in no_proxy.split(',') {
            let entry = entry.trim().trim_start_matches('.').to_ascii_lowercase();
            if entry == "*"
                || (!entry.is_empty() && (host == entry || host.ends_with(&format!(".{entry}"))))
            {
                return Ok(None);
            }
        }
    }
    let names: &[&str] = if scheme == "https" {
        &["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
    } else {
        &["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"]
    };
    for name in names {
        if let Some(raw) = env(name).filter(|v| !v.trim().is_empty()) {
            let raw = raw.trim();
            return ureq::Proxy::new(raw).map(Some).map_err(|e| {
                err(
                    action,
                    format!("{name} proxy {raw:?} unparsable: {e} — fix or unset it"),
                )
            });
        }
    }
    Ok(None)
}

fn do_fetch(req: &Request) -> Result<Value, String> {
    let action = "fetch";
    let p = &req.params;
    let url = req_str(action, p, "url")?.to_string();
    validate_url(action, &url)?;
    let max_bytes = opt_u64(action, p, "maxBytes", FETCH_DEFAULT_MAX, FETCH_HARD_MAX)?;
    let expected_sha = match p.get("sha256") {
        None | Some(Value::Null) => None,
        Some(raw) => {
            let s = raw
                .as_str()
                .ok_or_else(|| err(action, "sha256 must be a 64-char hex string"))?;
            if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(err(action, "sha256 must be a 64-char hex string"));
            }
            Some(s.to_ascii_lowercase())
        }
    };
    let timeout_ms = match req.timeout_ms {
        Some(ms) => ms,
        None => match p.get("timeoutMs") {
            None | Some(Value::Null) => FETCH_TIMEOUT_DEFAULT_MS,
            Some(raw) => parse_timeout(action, raw)?,
        },
    };
    let root = bundle_root(action, p, true)?;
    let dest_rel = rel_path(action, "dest", req_str(action, p, "dest")?, false)?;
    let dest = resolve(action, &root, &dest_rel, true)?;
    if dest.is_dir() {
        return Err(err(
            action,
            format!("dest {} is a directory — name a file", dest_rel.display()),
        ));
    }
    // Cache/delta: an existing dest that already matches the
    // expected sha256 is not downloaded again.
    if let Some(expected) = &expected_sha {
        if dest.is_file() {
            let (actual, bytes) = sha256_file(action, &dest, &dest_rel)?;
            if &actual == expected {
                return Ok(json!({
                    "path": dest.display().to_string(),
                    "bytes": bytes,
                    "sha256": actual,
                    "cached": true,
                }));
            }
        }
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            err(
                action,
                format!("cannot create dest folder for {}: {e}", dest_rel.display()),
            )
        })?;
    }
    // Re-check the jail now the parent exists (a pre-existing
    // symlinked ancestor must not redirect the write).
    let dest = resolve(action, &root, &dest_rel, true)?;
    let part = dest.with_file_name(format!(
        "{}.part",
        dest.file_name().unwrap_or_default().to_string_lossy()
    ));
    if std::fs::symlink_metadata(&part)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        let _ = std::fs::remove_file(&part);
    }

    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let mut current_url = url.clone();
    let mut redirects = 0usize;
    let result = (|| -> Result<(u64, String), String> {
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| {
                    err(
                        action,
                        format!("timed out after {timeout_ms} ms fetching {current_url}"),
                    )
                })?;
            let proxy = proxy_for(action, &current_url, &|name| std::env::var(name).ok())?;
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .proxy(proxy)
                .tls_config(
                    ureq::tls::TlsConfig::builder()
                        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                        .build(),
                )
                .timeout_global(Some(remaining))
                .http_status_as_error(false)
                .max_redirects(0)
                .build()
                .into();
            let mut resp = agent
                .get(&current_url)
                .header("user-agent", "herdr-rtui-bundle")
                .call()
                .map_err(|e| {
                    err(action, format!("download failed for {current_url}: {e} — check network/url; bundle untouched"))
                })?;
            let status = resp.status().as_u16();
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let location = resp
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string())
                    .ok_or_else(|| {
                        err(
                            action,
                            format!("HTTP {status} redirect without Location for {current_url}"),
                        )
                    })?;
                redirects += 1;
                if redirects > MAX_REDIRECTS {
                    return Err(err(
                        action,
                        format!("too many redirects (max {MAX_REDIRECTS}) fetching {url}"),
                    ));
                }
                current_url = resolve_redirect(action, &current_url, &location)?;
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(err(
                    action,
                    format!("download HTTP {status} for {current_url} — check the url/tag; bundle untouched"),
                ));
            }
            if let Some(len) = resp
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
            {
                if len > max_bytes {
                    return Err(err(
                        action,
                        format!("download of {len} bytes over maxBytes cap {max_bytes} for {current_url} — refusing"),
                    ));
                }
            }
            let mut reader = resp.body_mut().as_reader();
            let mut file = std::fs::File::create(&part)
                .map_err(|e| err(action, format!("cannot write {}: {e}", dest_rel.display())))?;
            let mut h = Sha256::new();
            let mut total = 0u64;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = reader.read(&mut buf).map_err(|e| {
                    err(
                        action,
                        format!("download read failed for {current_url}: {e}"),
                    )
                })?;
                if n == 0 {
                    break;
                }
                total += n as u64;
                if total > max_bytes {
                    return Err(err(
                        action,
                        format!("download over maxBytes cap {max_bytes} for {current_url} — refusing, partial deleted"),
                    ));
                }
                h.update(&buf[..n]);
                file.write_all(&buf[..n]).map_err(|e| {
                    err(action, format!("cannot write {}: {e}", dest_rel.display()))
                })?;
            }
            file.sync_all().ok();
            drop(file);
            return Ok((total, hex(&h.finalize())));
        }
    })();
    let (bytes, actual_sha) = match result {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    if let Some(expected) = &expected_sha {
        if &actual_sha != expected {
            let _ = std::fs::remove_file(&part);
            return Err(err(
                action,
                format!(
                    "sha256 mismatch for {} (expected {}…, got {}…) — refusing, partial deleted; bundle untouched",
                    dest_rel.display(),
                    &expected[..12],
                    &actual_sha[..12]
                ),
            ));
        }
    }
    std::fs::rename(&part, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        err(
            action,
            format!("cannot move download into {}: {e}", dest_rel.display()),
        )
    })?;
    Ok(json!({
        "path": dest.display().to_string(),
        "bytes": bytes,
        "sha256": actual_sha,
        "cached": false,
    }))
}

fn do_extract(req: &Request) -> Result<Value, String> {
    let action = "extract";
    let p = &req.params;
    let max_bytes = opt_u64(
        action,
        p,
        "maxBytes",
        EXTRACT_DEFAULT_MAX_BYTES,
        EXTRACT_DEFAULT_MAX_BYTES,
    )?;
    let max_files = opt_u64(
        action,
        p,
        "maxFiles",
        EXTRACT_DEFAULT_MAX_FILES,
        EXTRACT_HARD_MAX_FILES,
    )?;
    let root = bundle_root(action, p, true)?;
    let archive_rel = rel_path(action, "archive", req_str(action, p, "archive")?, false)?;
    let archive = resolve(action, &root, &archive_rel, true)?;
    if !archive.is_file() {
        return Err(err(
            action,
            format!(
                "archive {} not found — fetch it first",
                archive_rel.display()
            ),
        ));
    }
    let dest_rel = rel_path(action, "dest", req_str(action, p, "dest")?, true)?;
    let dest = resolve(action, &root, &dest_rel, true)?;
    if dest.exists() && !dest.is_dir() {
        return Err(err(
            action,
            format!("dest {} exists and is not a directory", dest_rel.display()),
        ));
    }
    std::fs::create_dir_all(&dest).map_err(|e| {
        err(
            action,
            format!("cannot create dest {}: {e}", dest_rel.display()),
        )
    })?;
    // Re-check the jail now dest exists.
    resolve(action, &root, &dest_rel, true)?;

    let file = std::fs::File::open(&archive).map_err(|e| {
        err(
            action,
            format!("cannot open archive {}: {e}", archive_rel.display()),
        )
    })?;
    let gz = flate2::read::GzDecoder::new(file);
    let mut tar = tar::Archive::new(gz);
    let entries = tar.entries().map_err(|e| {
        err(
            action,
            format!(
                "archive {} is not a readable tar.gz: {e}",
                archive_rel.display()
            ),
        )
    })?;
    let mut files = 0u64;
    let mut total_bytes = 0u64;
    let mut tops: BTreeSet<String> = BTreeSet::new();
    let mut top_is_dir = false;
    let mut saw_entry = false;
    let mut dir_modes: Vec<(PathBuf, u32)> = Vec::new();
    for entry in entries {
        let mut entry = entry.map_err(|e| {
            err(
                action,
                format!("archive {} entry unreadable: {e}", archive_rel.display()),
            )
        })?;
        let entry_type = entry.header().entry_type();
        // Metadata entries the tar reader surfaces: no file.
        if matches!(
            entry_type,
            tar::EntryType::XHeader | tar::EntryType::XGlobalHeader | tar::EntryType::GNULongName
        ) {
            continue;
        }
        let raw_path = entry
            .path()
            .map_err(|e| err(action, format!("archive entry path unreadable: {e}")))?
            .into_owned();
        let raw_str = raw_path.to_string_lossy().into_owned();
        // Path jail per entry: the same rel_path rules, so
        // absolute and `..` entries reject by name.
        let rel = rel_path(action, "entry", &raw_str, true)
            .map_err(|e| format!("{e} (archive {})", archive_rel.display()))?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        saw_entry = true;
        let first = rel
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_default();
        let nested = rel.components().count() > 1;
        if entry_type.is_dir() && !nested {
            top_is_dir = true;
        }
        if nested {
            top_is_dir = true;
        }
        tops.insert(first);
        let mode = entry.header().mode().unwrap_or(0o644) & 0o777;
        if entry_type.is_dir() {
            let target_rel = dest_rel.join(&rel);
            let target = resolve(action, &root, &target_rel, true)?;
            if target.exists() && !target.is_dir() {
                return Err(err(
                    action,
                    format!(
                        "entry {} collides with an existing file in dest",
                        rel.display()
                    ),
                ));
            }
            std::fs::create_dir_all(&target).map_err(|e| {
                err(
                    action,
                    format!("cannot create folder {}: {e}", rel.display()),
                )
            })?;
            dir_modes.push((target, if mode == 0 { 0o755 } else { mode }));
            continue;
        }
        if !entry_type.is_file() {
            return Err(err(
                action,
                format!(
                    "entry {} is a {:?} — only regular files and folders extract; links/devices/fifos refuse",
                    rel.display(),
                    entry_type
                ),
            ));
        }
        files += 1;
        if files > max_files {
            return Err(err(
                action,
                format!("archive over maxFiles cap {max_files} — refusing"),
            ));
        }
        let size = entry.header().size().unwrap_or(0);
        total_bytes += size;
        if total_bytes > max_bytes {
            return Err(err(
                action,
                format!("archive extracted size over maxBytes cap {max_bytes} — refusing"),
            ));
        }
        let target_rel = dest_rel.join(&rel);
        // Ancestors must not symlink-escape; a final symlink
        // is replaced, never followed.
        let target = resolve(action, &root, &target_rel, false)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                err(
                    action,
                    format!("cannot create folder for {}: {e}", rel.display()),
                )
            })?;
        }
        let target = resolve(action, &root, &target_rel, false)?;
        if std::fs::symlink_metadata(&target)
            .map(|m| m.file_type().is_symlink() || m.is_dir())
            .unwrap_or(false)
        {
            if target.is_dir()
                && !std::fs::symlink_metadata(&target)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
            {
                return Err(err(
                    action,
                    format!(
                        "entry {} collides with an existing folder in dest",
                        rel.display()
                    ),
                ));
            }
            std::fs::remove_file(&target)
                .map_err(|e| err(action, format!("cannot replace {}: {e}", rel.display())))?;
        }
        let mut out = std::fs::File::create(&target)
            .map_err(|e| err(action, format!("cannot write {}: {e}", rel.display())))?;
        let written = std::io::copy(&mut entry, &mut out)
            .map_err(|e| err(action, format!("cannot extract {}: {e}", rel.display())))?;
        if written != size {
            return Err(err(
                action,
                format!(
                    "entry {} truncated ({written} of {size} bytes) — archive corrupt",
                    rel.display()
                ),
            ));
        }
        drop(out);
        set_mode(&target, if mode == 0 { 0o644 } else { mode })
            .map_err(|e| err(action, format!("cannot set mode on {}: {e}", rel.display())))?;
    }
    if !saw_entry {
        return Err(err(
            action,
            format!(
                "archive {} has no entries — refusing an empty bundle piece",
                archive_rel.display()
            ),
        ));
    }
    // Folder modes last (deepest first), owner rwx always
    // kept so a read-only archive folder stays usable.
    dir_modes.sort_by_key(|(p, _)| std::cmp::Reverse(p.components().count()));
    for (dir, mode) in dir_modes {
        let _ = set_mode(&dir, mode | 0o700);
    }
    let top = if tops.len() == 1 && top_is_dir {
        json!(tops.iter().next().unwrap())
    } else {
        Value::Null
    };
    Ok(json!({ "files": files, "bytes": total_bytes, "top": top }))
}

fn do_simple(req: &Request) -> Result<Value, String> {
    let action = req.action.as_str();
    let p = &req.params;
    match action {
        "sha256" => {
            let root = bundle_root(action, p, false)?;
            let rel = rel_path(action, "path", req_str(action, p, "path")?, false)?;
            let path = resolve(action, &root, &rel, true)?;
            if !path.is_file() {
                return Err(err(
                    action,
                    format!("{} not found or not a file", rel.display()),
                ));
            }
            let (sha, bytes) = sha256_file(action, &path, &rel)?;
            Ok(json!({ "sha256": sha, "bytes": bytes }))
        }
        "read" => {
            let max = opt_u64(action, p, "maxBytes", READ_DEFAULT_MAX, READ_HARD_MAX)?;
            let root = bundle_root(action, p, false)?;
            let rel = rel_path(action, "path", req_str(action, p, "path")?, false)?;
            let path = resolve(action, &root, &rel, true)?;
            let meta = std::fs::metadata(&path)
                .map_err(|e| err(action, format!("{} not readable ({e})", rel.display())))?;
            if !meta.is_file() {
                return Err(err(action, format!("{} is not a file", rel.display())));
            }
            if meta.len() > max {
                return Err(err(
                    action,
                    format!("{} is {} bytes, over maxBytes cap {max} — raise maxBytes (hard cap {READ_HARD_MAX}) or read it another way", rel.display(), meta.len()),
                ));
            }
            let bytes = std::fs::read(&path)
                .map_err(|e| err(action, format!("cannot read {}: {e}", rel.display())))?;
            let sha = sha256_hex(&bytes);
            let text = String::from_utf8(bytes)
                .map_err(|_| err(action, format!("{} is not valid UTF-8 text", rel.display())))?;
            Ok(json!({ "text": text, "bytes": text.len(), "sha256": sha }))
        }
        "write" => {
            let text = req_str(action, p, "text")?;
            if text.len() > WRITE_MAX {
                return Err(err(
                    action,
                    format!("text {} bytes over cap {WRITE_MAX}", text.len()),
                ));
            }
            let mode = opt_mode(action, p, false)?;
            let root = bundle_root(action, p, true)?;
            let rel = rel_path(action, "path", req_str(action, p, "path")?, false)?;
            let path = resolve(action, &root, &rel, false)?;
            if path.is_dir()
                && !std::fs::symlink_metadata(&path)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
            {
                return Err(err(
                    action,
                    format!("{} is a directory — name a file", rel.display()),
                ));
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    err(
                        action,
                        format!("cannot create folder for {}: {e}", rel.display()),
                    )
                })?;
            }
            let path = resolve(action, &root, &rel, false)?;
            let preserve_mode = if mode.is_none() && path.is_file() {
                get_mode(&path)
            } else {
                None
            };
            let tmp = tmp_sibling(&path, "tmp");
            let write_result = (|| -> Result<(), String> {
                let mut f = std::fs::File::create(&tmp)
                    .map_err(|e| err(action, format!("cannot write {}: {e}", rel.display())))?;
                f.write_all(text.as_bytes())
                    .map_err(|e| err(action, format!("cannot write {}: {e}", rel.display())))?;
                f.sync_all().ok();
                drop(f);
                if let Some(m) = mode.or(preserve_mode) {
                    set_mode(&tmp, m).map_err(|e| {
                        err(action, format!("cannot set mode on {}: {e}", rel.display()))
                    })?;
                }
                std::fs::rename(&tmp, &path).map_err(|e| {
                    err(
                        action,
                        format!("cannot move write into {}: {e}", rel.display()),
                    )
                })
            })();
            if write_result.is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
            write_result?;
            Ok(json!({
                "path": path.display().to_string(),
                "bytes": text.len(),
                "sha256": sha256_hex(text.as_bytes()),
            }))
        }
        "stat" => {
            // A missing root stats as missing, not an error:
            // "is there a bundle yet?" is a normal question.
            let raw_root = req_str(action, p, "root")?;
            let rel = rel_path(action, "path", req_str(action, p, "path")?, true)?;
            if !Path::new(raw_root).exists() {
                // Still validate root shape.
                if !Path::new(raw_root).is_absolute() || Path::new(raw_root).parent().is_none() {
                    return Err(err(
                        action,
                        "root must be an absolute bundle directory path, not the filesystem root",
                    ));
                }
                return Ok(json!({ "exists": false, "kind": null, "bytes": 0 }));
            }
            let root = bundle_root(action, p, false)?;
            let path = resolve(action, &root, &rel, true)?;
            match std::fs::metadata(&path) {
                Ok(meta) => Ok(json!({
                    "exists": true,
                    "kind": kind_of(&meta),
                    "bytes": if meta.is_file() { meta.len() } else { 0 },
                })),
                Err(_) => Ok(json!({ "exists": false, "kind": null, "bytes": 0 })),
            }
        }
        "list" => {
            let root = bundle_root(action, p, false)?;
            let rel = rel_path(action, "path", req_str(action, p, "path")?, true)?;
            let path = resolve(action, &root, &rel, true)?;
            if !path.is_dir() {
                return Err(err(
                    action,
                    format!("{} not found or not a directory", rel.display()),
                ));
            }
            let mut entries = Vec::new();
            let read = std::fs::read_dir(&path)
                .map_err(|e| err(action, format!("cannot list {}: {e}", rel.display())))?;
            for entry in read {
                let entry = entry
                    .map_err(|e| err(action, format!("cannot list {}: {e}", rel.display())))?;
                if entries.len() >= LIST_MAX {
                    return Err(err(
                        action,
                        format!(
                            "{} has over {LIST_MAX} entries — narrow the path",
                            rel.display()
                        ),
                    ));
                }
                let meta = entry.metadata().ok();
                let kind = match &meta {
                    Some(m) if m.is_dir() => "dir",
                    Some(m) if m.is_file() => "file",
                    _ => "other",
                };
                entries.push(json!({
                    "name": entry.file_name().to_string_lossy(),
                    "kind": kind,
                    "bytes": meta.filter(|m| m.is_file()).map(|m| m.len()).unwrap_or(0),
                }));
            }
            entries.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
            Ok(json!({ "entries": entries }))
        }
        "mkdir" => {
            let root = bundle_root(action, p, true)?;
            let rel = rel_path(action, "path", req_str(action, p, "path")?, true)?;
            let path = resolve(action, &root, &rel, true)?;
            if path.exists() && !path.is_dir() {
                return Err(err(
                    action,
                    format!("{} exists and is not a directory", rel.display()),
                ));
            }
            std::fs::create_dir_all(&path)
                .map_err(|e| err(action, format!("cannot create {}: {e}", rel.display())))?;
            Ok(json!({ "path": path.display().to_string() }))
        }
        "copy" => do_copy(req),
        "rename" => {
            let root = bundle_root(action, p, true)?;
            let from_rel = rel_path(action, "from", req_str(action, p, "from")?, false)?;
            let to_rel = rel_path(action, "to", req_str(action, p, "to")?, false)?;
            let from = resolve(action, &root, &from_rel, false)?;
            let to = resolve(action, &root, &to_rel, false)?;
            if std::fs::symlink_metadata(&from).is_err() {
                return Err(err(
                    action,
                    format!("from {} not found", from_rel.display()),
                ));
            }
            if std::fs::symlink_metadata(&to).is_ok() {
                return Err(err(
                    action,
                    format!(
                        "to {} already exists — remove it first or pick another name",
                        to_rel.display()
                    ),
                ));
            }
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    err(
                        action,
                        format!("cannot create folder for {}: {e}", to_rel.display()),
                    )
                })?;
            }
            let to = resolve(action, &root, &to_rel, false)?;
            std::fs::rename(&from, &to).map_err(|e| {
                err(
                    action,
                    format!(
                        "cannot rename {} to {}: {e}",
                        from_rel.display(),
                        to_rel.display()
                    ),
                )
            })?;
            Ok(json!({
                "from": from.display().to_string(),
                "to": to.display().to_string(),
            }))
        }
        "remove" => {
            let root = bundle_root(action, p, true)?;
            let rel = rel_path(action, "path", req_str(action, p, "path")?, false)?;
            let path = resolve(action, &root, &rel, false)?;
            let meta = std::fs::symlink_metadata(&path).map_err(|_| {
                err(
                    action,
                    format!("{} not found — nothing removed", rel.display()),
                )
            })?;
            let result = if meta.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            result.map_err(|e| err(action, format!("cannot remove {}: {e}", rel.display())))?;
            Ok(json!({ "removed": true }))
        }
        "flip" => do_flip(req),
        "swap" => {
            let root = bundle_root(action, p, true)?;
            let a_rel = rel_path(action, "a", req_str(action, p, "a")?, false)?;
            let b_rel = rel_path(action, "b", req_str(action, p, "b")?, false)?;
            if a_rel == b_rel {
                return Err(err(action, "a and b must be different paths"));
            }
            let a = resolve(action, &root, &a_rel, false)?;
            let b = resolve(action, &root, &b_rel, false)?;
            for (rel, path) in [(&a_rel, &a), (&b_rel, &b)] {
                if std::fs::symlink_metadata(path).is_err() {
                    return Err(err(
                        action,
                        format!("{} not found — swap needs both sides", rel.display()),
                    ));
                }
            }
            let tmp = tmp_sibling(&a, "swap");
            std::fs::rename(&a, &tmp).map_err(|e| {
                err(
                    action,
                    format!(
                        "cannot swap {} and {}: {e}",
                        a_rel.display(),
                        b_rel.display()
                    ),
                )
            })?;
            if let Err(e) = std::fs::rename(&b, &a) {
                let _ = std::fs::rename(&tmp, &a);
                return Err(err(
                    action,
                    format!(
                        "cannot swap {} and {}: {e} (restored)",
                        a_rel.display(),
                        b_rel.display()
                    ),
                ));
            }
            if let Err(e) = std::fs::rename(&tmp, &b) {
                // Best-effort restore; name it plainly either way.
                let restored = std::fs::rename(&a, &tmp).is_ok()
                    && std::fs::rename(&b, &a).is_ok()
                    && std::fs::rename(&tmp, &b).is_ok();
                return Err(err(
                    action,
                    format!(
                        "cannot finish swap {} and {}: {e} ({})",
                        a_rel.display(),
                        b_rel.display(),
                        if restored {
                            "restored"
                        } else {
                            "RESTORE FAILED — check the bundle dir by hand"
                        }
                    ),
                ));
            }
            Ok(json!({ "swapped": true }))
        }
        "chmod" => {
            let mode = opt_mode(action, p, true)?.unwrap();
            #[cfg(not(unix))]
            {
                let _ = mode;
                return Err(err(action, "chmod is not supported on this platform"));
            }
            #[cfg(unix)]
            {
                let root = bundle_root(action, p, false)?;
                let rel = rel_path(action, "path", req_str(action, p, "path")?, false)?;
                let path = resolve(action, &root, &rel, true)?;
                if !path.exists() {
                    return Err(err(action, format!("{} not found", rel.display())));
                }
                set_mode(&path, mode)
                    .map_err(|e| err(action, format!("cannot chmod {}: {e}", rel.display())))?;
                Ok(json!({ "path": path.display().to_string(), "mode": mode }))
            }
        }
        _ => unreachable!("allowlist checked in validate_request"),
    }
}

fn do_copy(req: &Request) -> Result<Value, String> {
    let action = "copy";
    let p = &req.params;
    let mut exclude: BTreeSet<String> = BTreeSet::new();
    if let Some(raw) = p.get("exclude") {
        if !raw.is_null() {
            let arr = raw
                .as_array()
                .ok_or_else(|| err(action, "exclude must be an array of top-level names"))?;
            if arr.len() > 256 {
                return Err(err(action, "exclude over 256 entries"));
            }
            for item in arr {
                let name = item
                    .as_str()
                    .ok_or_else(|| err(action, "exclude must be an array of top-level names"))?;
                let rel = rel_path(action, "exclude", name, false)?;
                if rel.components().count() != 1 {
                    return Err(err(
                        action,
                        format!("exclude {name:?} must be a single top-level name"),
                    ));
                }
                exclude.insert(name.to_string());
            }
        }
    }
    let root = bundle_root(action, p, true)?;
    let from_rel = rel_path(action, "from", req_str(action, p, "from")?, false)?;
    let to_rel = rel_path(action, "to", req_str(action, p, "to")?, false)?;
    if to_rel.starts_with(&from_rel) {
        return Err(err(
            action,
            format!(
                "to {} is inside from {} — refusing to copy a tree into itself",
                to_rel.display(),
                from_rel.display()
            ),
        ));
    }
    let from = resolve(action, &root, &from_rel, false)?;
    let to = resolve(action, &root, &to_rel, false)?;
    let from_meta = std::fs::symlink_metadata(&from)
        .map_err(|_| err(action, format!("from {} not found", from_rel.display())))?;
    if from_meta.file_type().is_symlink() {
        return Err(err(
            action,
            format!(
                "from {} is a symlink — copy refuses symlinks; copy the real path",
                from_rel.display()
            ),
        ));
    }
    if std::fs::symlink_metadata(&to).is_ok() {
        return Err(err(
            action,
            format!(
                "to {} already exists — remove it first or pick another name",
                to_rel.display()
            ),
        ));
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            err(
                action,
                format!("cannot create folder for {}: {e}", to_rel.display()),
            )
        })?;
    }
    let to = resolve(action, &root, &to_rel, false)?;
    let mut files = 0u64;
    let mut bytes = 0u64;
    copy_tree(action, &from, &to, &exclude, true, &mut files, &mut bytes).map_err(|e| {
        // A partial copy must not look like a finished one.
        let _ = if to.is_dir() {
            std::fs::remove_dir_all(&to)
        } else {
            std::fs::remove_file(&to)
        };
        e
    })?;
    Ok(json!({ "files": files, "bytes": bytes }))
}

fn copy_tree(
    action: &str,
    from: &Path,
    to: &Path,
    exclude: &BTreeSet<String>,
    top: bool,
    files: &mut u64,
    bytes: &mut u64,
) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(from)
        .map_err(|e| err(action, format!("cannot stat {}: {e}", from.display())))?;
    if meta.file_type().is_symlink() {
        return Err(err(
            action,
            format!("{} is a symlink — copy refuses symlinks", from.display()),
        ));
    }
    if meta.is_dir() {
        std::fs::create_dir_all(to)
            .map_err(|e| err(action, format!("cannot create {}: {e}", to.display())))?;
        let read = std::fs::read_dir(from)
            .map_err(|e| err(action, format!("cannot list {}: {e}", from.display())))?;
        for entry in read {
            let entry =
                entry.map_err(|e| err(action, format!("cannot list {}: {e}", from.display())))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if top && exclude.contains(&name) {
                continue;
            }
            copy_tree(
                action,
                &entry.path(),
                &to.join(entry.file_name()),
                exclude,
                false,
                files,
                bytes,
            )?;
        }
        if let Some(mode) = get_mode(from) {
            let _ = set_mode(to, mode | 0o700);
        }
        Ok(())
    } else if meta.is_file() {
        let n = std::fs::copy(from, to)
            .map_err(|e| err(action, format!("cannot copy {}: {e}", from.display())))?;
        if let Some(mode) = get_mode(from) {
            set_mode(to, mode)
                .map_err(|e| err(action, format!("cannot set mode on {}: {e}", to.display())))?;
        }
        *files += 1;
        *bytes += n;
        Ok(())
    } else {
        Err(err(
            action,
            format!(
                "{} is not a regular file or folder — copy refuses it",
                from.display()
            ),
        ))
    }
}

fn do_flip(req: &Request) -> Result<Value, String> {
    let action = "flip";
    let p = &req.params;
    let root = bundle_root(action, p, true)?;
    let staging_rel = rel_path(action, "staging", req_str(action, p, "staging")?, false)?;
    let current_rel = rel_path(action, "current", req_str(action, p, "current")?, false)?;
    let previous_rel = rel_path(action, "previous", req_str(action, p, "previous")?, false)?;
    if staging_rel == current_rel || staging_rel == previous_rel || current_rel == previous_rel {
        return Err(err(
            action,
            "staging, current and previous must be three different paths",
        ));
    }
    let staging = resolve(action, &root, &staging_rel, false)?;
    let current = resolve(action, &root, &current_rel, false)?;
    let previous = resolve(action, &root, &previous_rel, false)?;
    // Validate staging before touching current/previous: a
    // failed flip leaves the running bundle untouched.
    let staging_meta = std::fs::symlink_metadata(&staging).map_err(|_| {
        err(
            action,
            format!(
                "staging {} not found — assemble and smoke-check it first; current untouched",
                staging_rel.display()
            ),
        )
    })?;
    if !staging_meta.is_dir() {
        return Err(err(
            action,
            format!(
                "staging {} is not a directory; current untouched",
                staging_rel.display()
            ),
        ));
    }
    for path in [&current, &previous] {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| err(action, format!("cannot create folder for flip target: {e}")))?;
        }
    }
    let had_current = std::fs::symlink_metadata(&current).is_ok();
    if std::fs::symlink_metadata(&previous).is_ok() {
        let removed = if previous.is_dir()
            && !std::fs::symlink_metadata(&previous)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
        {
            std::fs::remove_dir_all(&previous)
        } else {
            std::fs::remove_file(&previous)
        };
        removed.map_err(|e| {
            err(
                action,
                format!(
                    "cannot clear old previous {}: {e}; current untouched",
                    previous_rel.display()
                ),
            )
        })?;
    }
    if had_current {
        std::fs::rename(&current, &previous).map_err(|e| {
            err(
                action,
                format!(
                    "cannot move current {} to previous: {e}",
                    current_rel.display()
                ),
            )
        })?;
    }
    if let Err(e) = std::fs::rename(&staging, &current) {
        let restored = !had_current || std::fs::rename(&previous, &current).is_ok();
        return Err(err(
            action,
            format!(
                "cannot flip staging {} into current {}: {e} ({})",
                staging_rel.display(),
                current_rel.display(),
                if restored {
                    "previous current restored"
                } else {
                    "RESTORE FAILED — check the bundle dir by hand"
                }
            ),
        ));
    }
    Ok(json!({ "hadCurrent": had_current }))
}

/// Execute one `herdr.bundle` host request. Demo rejects
/// clearly and never touches network/disk; ops serialise
/// process-wide.
pub fn execute(params_json: &str, ctx: &BundleContext) -> Result<Value, String> {
    let req = validate_request(params_json)?;
    if !ctx.live {
        return Err(err(
            &req.action,
            "not available in demo/snapshot/check (no live hc) — run the TUI live",
        ));
    }
    let _guard = BUNDLE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match req.action.as_str() {
        "fetch" => do_fetch(&req),
        "extract" => do_extract(&req),
        _ => do_simple(&req),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-bundle-{tag}-{}-{}",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run(root: &Path, action: &str, mut params: Value) -> Result<Value, String> {
        params["root"] = json!(root.display().to_string());
        execute(
            &json!({ "action": action, "params": params }).to_string(),
            &BundleContext { live: true },
        )
    }

    /// Fake HTTP server on loopback: routes path -> (status,
    /// headers, body). Counts hits so cache tests can prove
    /// no second download happened.
    fn fake_server(
        routes: Vec<(&'static str, u16, Vec<(&'static str, String)>, Vec<u8>)>,
    ) -> (String, std::sync::Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = std::sync::Arc::new(AtomicUsize::new(0));
        let hits2 = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                hits2.fetch_add(1, Ordering::SeqCst);
                let routes = routes.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    let _ = reader.read_line(&mut line);
                    // Drain headers.
                    loop {
                        let mut h = String::new();
                        match reader.read_line(&mut h) {
                            Ok(0) => break,
                            Ok(_) if h == "\r\n" || h == "\n" => break,
                            Ok(_) => {}
                            Err(_) => break,
                        }
                    }
                    let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let (status, headers, body) = routes
                        .iter()
                        .find(|(p, _, _, _)| *p == path)
                        .map(|(_, s, h, b)| (*s, h.clone(), b.clone()))
                        .unwrap_or((404, vec![], b"nope".to_vec()));
                    let mut out = format!(
                        "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n",
                        body.len()
                    );
                    for (k, v) in headers {
                        out.push_str(&format!("{k}: {v}\r\n"));
                    }
                    out.push_str("\r\n");
                    let mut stream = stream;
                    let _ = stream.write_all(out.as_bytes());
                    let _ = stream.write_all(&body);
                });
            }
        });
        (format!("http://{addr}"), hits)
    }

    fn make_tar_gz(entries: &[(&str, &[u8], u32, tar::EntryType)]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for (path, data, mode, entry_type) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(if *entry_type == tar::EntryType::Regular {
                data.len() as u64
            } else {
                0
            });
            header.set_mode(*mode);
            header.set_entry_type(*entry_type);
            if *entry_type == tar::EntryType::Symlink {
                header.set_link_name("target").unwrap();
            }
            // append_data validates the path; for hostile
            // fixtures write the header raw instead.
            if path.contains("..") || path.starts_with('/') {
                header.set_path("placeholder").unwrap();
                let mut raw = header.as_bytes().to_vec();
                let name = path.as_bytes();
                raw[..100].fill(0);
                raw[..name.len()].copy_from_slice(name);
                // Recompute checksum.
                raw[148..156].fill(b' ');
                let sum: u32 = raw.iter().map(|b| *b as u32).sum();
                let chk = format!("{sum:06o}\0 ");
                raw[148..156].copy_from_slice(chk.as_bytes());
                builder.get_mut().extend_from_slice(&raw);
                let mut padded = data.to_vec();
                padded.resize(data.len().div_ceil(512) * 512, 0);
                builder.get_mut().extend_from_slice(&padded);
            } else {
                builder.append_data(&mut header, path, *data).unwrap();
            }
        }
        let tar_bytes = builder.into_inner().unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&tar_bytes).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn proxy_env_honoured_no_proxy_and_loopback_bypass() {
        let env = |name: &str| match name {
            "HTTPS_PROXY" => Some("http://proxy.example:8080".to_string()),
            "NO_PROXY" => Some(".internal.example, exact.example".to_string()),
            _ => None,
        };
        assert!(proxy_for("fetch", "https://github.com/x", &env)
            .unwrap()
            .is_some());
        assert!(proxy_for("fetch", "https://a.internal.example/x", &env)
            .unwrap()
            .is_none());
        assert!(proxy_for("fetch", "https://exact.example/x", &env)
            .unwrap()
            .is_none());
        assert!(proxy_for("fetch", "http://127.0.0.1:9/x", &env)
            .unwrap()
            .is_none());
        let bad = |name: &str| match name {
            "HTTPS_PROXY" => Some("::not a proxy".to_string()),
            _ => None,
        };
        let e = proxy_for("fetch", "https://github.com/x", &bad).unwrap_err();
        assert!(e.contains("HTTPS_PROXY"), "{e}");
    }

    #[test]
    fn fetch_ok_redirect_cache_and_sha() {
        let root = temp_root("fetch");
        let body = b"artifact-bytes".to_vec();
        let sha = sha256_hex(&body);
        let (base, hits) = fake_server(vec![
            ("/old", 302, vec![("location", "/new".to_string())], vec![]),
            ("/new", 200, vec![], body.clone()),
        ]);
        let r = run(
            &root,
            "fetch",
            json!({
                "url": format!("{base}/old"),
                "dest": "cache/a.tar.gz",
                "sha256": sha,
            }),
        )
        .unwrap();
        assert_eq!(r["cached"], false);
        assert_eq!(r["bytes"], body.len());
        assert_eq!(r["sha256"], sha);
        assert_eq!(std::fs::read(root.join("cache/a.tar.gz")).unwrap(), body);
        let hits_after = hits.load(Ordering::SeqCst);
        assert_eq!(hits_after, 2, "redirect + download");
        // Cached: matching sha on disk, no network.
        let r = run(
            &root,
            "fetch",
            json!({
                "url": format!("{base}/old"),
                "dest": "cache/a.tar.gz",
                "sha256": sha,
            }),
        )
        .unwrap();
        assert_eq!(r["cached"], true);
        assert_eq!(hits.load(Ordering::SeqCst), hits_after);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn fetch_failures_are_named_and_clean() {
        let root = temp_root("fetch-fail");
        let (base, _hits) = fake_server(vec![
            ("/big", 200, vec![], vec![b'x'; 4096]),
            ("/small", 200, vec![], b"hi".to_vec()),
        ]);
        // 404 named.
        let e = run(
            &root,
            "fetch",
            json!({
                "url": format!("{base}/missing"), "dest": "a.bin",
            }),
        )
        .unwrap_err();
        assert!(
            e.contains("herdr.bundle: fetch:") && e.contains("HTTP 404"),
            "{e}"
        );
        assert!(!root.join("a.bin").exists());
        assert!(!root.join("a.bin.part").exists());
        // Oversize over cap, partial deleted.
        let e = run(
            &root,
            "fetch",
            json!({
                "url": format!("{base}/big"), "dest": "b.bin", "maxBytes": 1024,
            }),
        )
        .unwrap_err();
        assert!(e.contains("over maxBytes cap"), "{e}");
        assert!(!root.join("b.bin.part").exists());
        // Sha mismatch, partial deleted, dest untouched.
        let e = run(
            &root,
            "fetch",
            json!({
                "url": format!("{base}/small"), "dest": "c.bin",
                "sha256": "0".repeat(64),
            }),
        )
        .unwrap_err();
        assert!(e.contains("sha256 mismatch"), "{e}");
        assert!(!root.join("c.bin").exists());
        assert!(!root.join("c.bin.part").exists());
        // http off loopback rejected before any network.
        let e = run(
            &root,
            "fetch",
            json!({
                "url": "http://example.com/a.tar.gz", "dest": "d.bin",
            }),
        )
        .unwrap_err();
        assert!(e.contains("https only"), "{e}");
        // https shape passes validation (no network: bad sha
        // format fails first, proving validation order).
        let e = run(
            &root,
            "fetch",
            json!({
                "url": "https://example.com/a.tar.gz", "dest": "d.bin",
                "sha256": "xyz",
            }),
        )
        .unwrap_err();
        assert!(e.contains("64-char hex"), "{e}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn extract_ok_exec_bit_and_top() {
        let root = temp_root("extract");
        let archive = make_tar_gz(&[
            ("pkg/", b"", 0o755, tar::EntryType::Directory),
            ("pkg/tool", b"#!/bin/sh\n", 0o755, tar::EntryType::Regular),
            ("pkg/readme", b"hi", 0o644, tar::EntryType::Regular),
        ]);
        std::fs::write(root.join("a.tar.gz"), archive).unwrap();
        let r = run(
            &root,
            "extract",
            json!({
                "archive": "a.tar.gz", "dest": "staging",
            }),
        )
        .unwrap();
        assert_eq!(r["files"], 2);
        assert_eq!(r["top"], "pkg");
        assert_eq!(
            std::fs::read_to_string(root.join("staging/pkg/readme")).unwrap(),
            "hi"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(root.join("staging/pkg/tool"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn extract_rejects_hostile_entries() {
        for (tag, entries) in [
            (
                "dotdot",
                vec![("../evil", b"x".as_slice(), 0o644, tar::EntryType::Regular)],
            ),
            (
                "abs",
                vec![("/tmp/evil", b"x".as_slice(), 0o644, tar::EntryType::Regular)],
            ),
            (
                "symlink",
                vec![("pkg/link", b"".as_slice(), 0o777, tar::EntryType::Symlink)],
            ),
        ] {
            let root = temp_root(tag);
            std::fs::write(root.join("a.tar.gz"), make_tar_gz(&entries)).unwrap();
            let e = run(
                &root,
                "extract",
                json!({
                    "archive": "a.tar.gz", "dest": "staging",
                }),
            )
            .unwrap_err();
            assert!(e.contains("herdr.bundle: extract:"), "{tag}: {e}");
            assert!(!root.join("evil").exists(), "{tag}");
            std::fs::remove_dir_all(&root).ok();
        }
    }

    #[cfg(unix)]
    #[test]
    fn jail_rejects_escape_and_symlink_ancestor() {
        let root = temp_root("jail");
        let outside = temp_root("jail-outside");
        std::fs::write(outside.join("secret"), "no").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        for (action, params) in [
            ("read", json!({ "path": "../secret" })),
            ("read", json!({ "path": "/etc/passwd" })),
            ("read", json!({ "path": "link/secret" })),
            ("write", json!({ "path": "link/pwned", "text": "x" })),
            ("remove", json!({ "path": "link/secret" })),
            ("remove", json!({ "path": "." })),
        ] {
            let e = run(&root, action, params).unwrap_err();
            assert!(e.contains("herdr.bundle:"), "{action}: {e}");
        }
        assert!(!outside.join("pwned").exists());
        assert!(outside.join("secret").exists());
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&outside).ok();
    }

    #[test]
    fn fs_round_trips_and_flip_swap() {
        let root = temp_root("roundtrip");
        // write/read/sha256/stat/list/mkdir/chmod
        let r = run(
            &root,
            "write",
            json!({
                "path": "current/manifest.json", "text": "{\"v\":1}",
            }),
        )
        .unwrap();
        assert_eq!(r["bytes"], 7);
        let r = run(&root, "read", json!({ "path": "current/manifest.json" })).unwrap();
        assert_eq!(r["text"], "{\"v\":1}");
        let r = run(&root, "sha256", json!({ "path": "current/manifest.json" })).unwrap();
        assert_eq!(r["sha256"], sha256_hex(b"{\"v\":1}"));
        let r = run(&root, "stat", json!({ "path": "current" })).unwrap();
        assert_eq!(r["kind"], "dir");
        let r = run(&root, "stat", json!({ "path": "nope" })).unwrap();
        assert_eq!(r["exists"], false);
        let r = run(&root, "list", json!({ "path": "." })).unwrap();
        assert_eq!(r["entries"][0]["name"], "current");
        run(&root, "mkdir", json!({ "path": "staging/tool" })).unwrap();
        run(
            &root,
            "write",
            json!({
                "path": "staging/tool/run", "text": "#!/bin/sh\n", "mode": 0o755,
            }),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(root.join("staging/tool/run"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
            run(
                &root,
                "chmod",
                json!({ "path": "staging/tool/run", "mode": 0o700 }),
            )
            .unwrap();
            let mode = std::fs::metadata(root.join("staging/tool/run"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        // copy with exclude + rename + remove
        run(
            &root,
            "write",
            json!({ "path": "src/.git/config", "text": "x" }),
        )
        .unwrap();
        run(&root, "write", json!({ "path": "src/keep", "text": "y" })).unwrap();
        let r = run(
            &root,
            "copy",
            json!({
                "from": "src", "to": "dst", "exclude": [".git"],
            }),
        )
        .unwrap();
        assert_eq!(r["files"], 1);
        assert!(root.join("dst/keep").exists());
        assert!(!root.join("dst/.git").exists());
        run(&root, "rename", json!({ "from": "dst", "to": "dst2" })).unwrap();
        assert!(root.join("dst2/keep").exists());
        run(&root, "remove", json!({ "path": "dst2" })).unwrap();
        assert!(!root.join("dst2").exists());
        // flip: staging -> current, old current -> previous
        let r = run(
            &root,
            "flip",
            json!({
                "staging": "staging", "current": "current", "previous": "previous",
            }),
        )
        .unwrap();
        assert_eq!(r["hadCurrent"], true);
        assert!(root.join("current/tool/run").exists());
        assert!(root.join("previous/manifest.json").exists());
        assert!(!root.join("staging").exists());
        // swap back (rollback)
        run(&root, "swap", json!({ "a": "current", "b": "previous" })).unwrap();
        assert!(root.join("current/manifest.json").exists());
        assert!(root.join("previous/tool/run").exists());
        // flip with missing staging leaves current untouched
        let e = run(
            &root,
            "flip",
            json!({
                "staging": "no-staging", "current": "current", "previous": "previous",
            }),
        )
        .unwrap_err();
        assert!(e.contains("current untouched"), "{e}");
        assert!(root.join("current/manifest.json").exists());
        assert!(root.join("previous/tool/run").exists());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn validation_and_demo_reject() {
        let root = temp_root("validate");
        // Unknown action / param / relative root / demo.
        let e = execute(
            &json!({ "action": "nuke", "params": { "root": root.display().to_string() } })
                .to_string(),
            &BundleContext { live: true },
        )
        .unwrap_err();
        assert!(e.contains("unknown action"), "{e}");
        let e = run(&root, "read", json!({ "path": "x", "bogus": 1 })).unwrap_err();
        assert!(e.contains("unknown param"), "{e}");
        let e = execute(
            &json!({ "action": "read", "params": { "root": "relative", "path": "x" } }).to_string(),
            &BundleContext { live: true },
        )
        .unwrap_err();
        assert!(e.contains("absolute"), "{e}");
        let e = execute(
            &json!({ "action": "read", "params": { "root": root.display().to_string(), "path": "x" } }).to_string(),
            &BundleContext { live: false },
        ).unwrap_err();
        assert!(e.contains("not available in demo"), "{e}");
        std::fs::remove_dir_all(&root).ok();
    }
}
