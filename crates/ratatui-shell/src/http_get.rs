//! Typed `herdr.httpGet({url, tokenEnv?, timeoutMs?})`
//! host op (refs #795): GET-only JSON fetch for mods
//! that read a forge/board API. Read-only by
//! construction — there is no method, body, or header
//! parameter a mod can turn into a write.
//!
//! Token stays host-side: the mod names an environment
//! variable (`tokenEnv`, the `api_key_env` pattern from
//! `llmComplete`); the host reads it at call time and
//! sets `Authorization: Bearer …` itself. The token
//! value never enters mod JS, argv, results, or error
//! messages. Errors name the host only, never the full
//! URL (a self-hosted base URL is local config).
//!
//! Bounds: https anywhere, http on loopback only
//! (named limit), no redirects (a redirect is a named
//! error, never silently followed with a token), 2 MiB
//! response cap, timeout default 15 s capped at 30 s,
//! at most 4 concurrent. Demo/snapshot/check reject.

use serde_json::{json, Value};
use std::io::Read as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub const MAX_BODY: usize = 2 * 1024 * 1024;
const TIMEOUT_DEFAULT_MS: u64 = 15_000;
const TIMEOUT_CAP_MS: u64 = 30_000;
const MAX_CONCURRENT: usize = 4;

static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

struct Slot;
impl Drop for Slot {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone)]
pub struct HttpGetContext {
    pub live: bool,
}

fn host_of(url: &str) -> &str {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or("")
}

fn validate_url(url: &str) -> Result<(), String> {
    if url.len() > 2048
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(
            "herdr.httpGet: url over 2048 chars or has whitespace/control"
                .into(),
        );
    }
    let (scheme, rest) = if let Some(rest) = url.strip_prefix("https://") {
        ("https", rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        ("http", rest)
    } else {
        return Err("herdr.httpGet: url must start https:// (http loopback only)".into());
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("herdr.httpGet: url needs a host and no userinfo".into());
    }
    if scheme == "http" {
        let host = authority
            .rsplit_once(':')
            .map(|(h, _)| h)
            .unwrap_or(authority)
            .trim_matches(|c| c == '[' || c == ']');
        if !matches!(host, "127.0.0.1" | "localhost" | "::1") {
            return Err(format!(
                "herdr.httpGet: http is loopback only (host {host}); use https for a self-hosted forge"
            ));
        }
    }
    Ok(())
}

fn valid_env_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.chars().next().is_some_and(|c| c.is_ascii_digit())
}

/// Execute one httpGet request. `params_json` is the JS
/// binding's `{url, tokenEnv, timeoutMs}` object;
/// unknown fields reject, never forwarded on a guess.
pub fn execute(params_json: &str, ctx: &HttpGetContext) -> Result<Value, String> {
    if !ctx.live {
        return Err("herdr.httpGet is not available in demo (no live hc)".into());
    }
    let v: Value = serde_json::from_str(params_json)
        .map_err(|e| format!("herdr.httpGet: bad params: {e}"))?;
    let obj = v
        .as_object()
        .ok_or("herdr.httpGet: params must be an object")?;
    for key in obj.keys() {
        if !["url", "tokenEnv", "timeoutMs"].contains(&key.as_str()) {
            return Err(format!(
                "herdr.httpGet: unknown field {key:?} rejected (allowed: url, tokenEnv, timeoutMs)"
            ));
        }
    }
    let url = obj
        .get("url")
        .and_then(Value::as_str)
        .ok_or("herdr.httpGet({url}): url must be a string")?;
    validate_url(url)?;
    let token = match obj.get("tokenEnv") {
        None | Some(Value::Null) => None,
        Some(raw) => {
            let name = raw
                .as_str()
                .filter(|n| valid_env_name(n))
                .ok_or("herdr.httpGet: tokenEnv must be an env var name")?;
            match std::env::var(name) {
                Ok(value) if !value.trim().is_empty() => {
                    Some(value.trim().to_string())
                }
                _ => {
                    return Err(format!(
                        "herdr.httpGet: token env {name} is not set (set it in the environment rtui starts from; never put the token in config)"
                    ))
                }
            }
        }
    };
    let timeout_ms = match obj.get("timeoutMs") {
        None | Some(Value::Null) => TIMEOUT_DEFAULT_MS,
        Some(raw) => raw
            .as_u64()
            .filter(|ms| *ms > 0)
            .ok_or("herdr.httpGet: timeoutMs must be a positive number")?
            .min(TIMEOUT_CAP_MS),
    };
    // Concurrency cap: reject, never queue.
    let mut cur = IN_FLIGHT.load(Ordering::SeqCst);
    loop {
        if cur >= MAX_CONCURRENT {
            return Err(format!(
                "herdr.httpGet: too many requests in flight (max {MAX_CONCURRENT})"
            ));
        }
        match IN_FLIGHT.compare_exchange_weak(
            cur,
            cur + 1,
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) {
            Ok(_) => break,
            Err(next) => cur = next,
        }
    }
    let _slot = Slot;
    // Honour HTTP(S)_PROXY like bundle fetch (corporate
    // egress); loopback never proxied. Proxy credentials
    // in env never appear in errors/results.
    let proxy = crate::bundle::proxy_for("httpGet", url, &|name| {
        std::env::var(name).ok()
    })
    .map_err(|_| {
        "herdr.httpGet: proxy env unparsable — fix or unset HTTP(S)_PROXY"
            .to_string()
    })?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(proxy)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_global(Some(Duration::from_millis(timeout_ms)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into();
    let mut req = agent
        .get(url)
        .header("user-agent", "herdr-rtui-httpget")
        .header("accept", "application/json");
    if let Some(token) = &token {
        req = req.header("authorization", &format!("Bearer {token}"));
    }
    let host = host_of(url).to_string();
    let mut resp = req.call().map_err(|e| {
        // ureq errors can embed the URL; keep host only.
        let _ = e;
        format!(
            "herdr.httpGet: GET {host} failed (network/TLS/timeout after {timeout_ms}ms) — check the forge is reachable"
        )
    })?;
    let status = resp.status().as_u16();
    if matches!(status, 301 | 302 | 303 | 307 | 308) {
        return Err(format!(
            "herdr.httpGet: GET {host} returned HTTP {status} redirect — redirects are not followed (token safety); configure the final base URL"
        ));
    }
    let header = |name: &str| {
        resp.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let headers = json!({
        "rate-limit-remaining": header("x-ratelimit-remaining"),
        "rate-limit-reset": header("x-ratelimit-reset"),
        "retry-after": header("retry-after"),
        "link": header("link"),
    });
    let mut body = Vec::new();
    resp.body_mut()
        .as_reader()
        .take((MAX_BODY + 1) as u64)
        .read_to_end(&mut body)
        .map_err(|_| format!("herdr.httpGet: reading body from {host} failed"))?;
    if body.len() > MAX_BODY {
        return Err(format!(
            "herdr.httpGet: response from {host} over 2MiB cap — narrow the query (pagination)"
        ));
    }
    Ok(json!({
        "status": status,
        "body": String::from_utf8_lossy(&body),
        "headers": headers,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::net::TcpListener;

    fn serve_once(response: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            let _ = stream.write_all(response.as_bytes());
            req
        });
        (format!("http://127.0.0.1:{port}/api"), handle)
    }

    #[test]
    fn get_with_token_env_and_named_errors() {
        let ctx = HttpGetContext { live: true };
        // Validation names, no network.
        assert!(execute(r#"{"url":"http://example.com/x"}"#, &ctx)
            .unwrap_err()
            .contains("loopback only"));
        assert!(execute(r#"{"url":"https://example.com/x","method":"POST"}"#, &ctx)
            .unwrap_err()
            .contains("unknown field"));
        assert!(execute(
            r#"{"url":"https://example.com/x","tokenEnv":"HERDR_RTUI_TEST_TOKEN_MISSING_794"}"#,
            &ctx
        )
        .unwrap_err()
        .contains("is not set"));
        assert!(execute(r#"{"url":"https://example.com/x"}"#,
            &HttpGetContext { live: false })
        .unwrap_err()
        .contains("demo"));
        // Real GET against a fixture server (labelled fixture):
        // token arrives as Authorization, never in the result.
        std::env::set_var("HERDR_RTUI_TEST_TOKEN_795", "fixture-token-value");
        let (url, handle) = serve_once(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
             X-RateLimit-Remaining: 42\r\nContent-Length: 11\r\n\r\n{\"ok\":true}",
        );
        let out = execute(
            &json!({"url": url, "tokenEnv": "HERDR_RTUI_TEST_TOKEN_795"})
                .to_string(),
            &ctx,
        )
        .unwrap();
        assert_eq!(out["status"], 200);
        assert_eq!(out["body"], "{\"ok\":true}");
        assert_eq!(out["headers"]["rate-limit-remaining"], "42");
        assert!(!out.to_string().contains("fixture-token-value"));
        let req = handle.join().unwrap();
        assert!(req.starts_with("GET /api "), "{req}");
        assert!(
            req.to_lowercase()
                .contains("authorization: bearer fixture-token-value"),
            "{req}"
        );
        // Redirect named, not followed.
        let (url, handle) = serve_once(
            "HTTP/1.1 302 Found\r\nLocation: https://example.com/\r\nContent-Length: 0\r\n\r\n",
        );
        let err = execute(&json!({"url": url}).to_string(), &ctx).unwrap_err();
        assert!(err.contains("redirect"), "{err}");
        let _ = handle.join();
    }
}
