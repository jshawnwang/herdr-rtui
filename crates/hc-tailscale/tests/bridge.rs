//! End-to-end with a mock WhoIs and a mock hc Unix socket.
//! Labelled partial evidence: no real tailnet, no real hc here.

#![cfg(unix)]

use hc_tailscale::allowlist::Identity;
use hc_tailscale::config::TailscaleConfig;
use hc_tailscale::proxy::Bridge;
use hc_tailscale::whois::{LocalApiWhoIs, WhoIs};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

struct FakeWhoIs(Result<Identity, String>);

impl WhoIs for FakeWhoIs {
    fn whois(&self, _peer: SocketAddr) -> Result<Identity, String> {
        self.0.clone()
    }
}

fn identity() -> Identity {
    Identity {
        user: Some("someone@example.com".into()),
        device: Some("phone.example.ts.net.".into()),
        tags: vec!["tag:phone".into()],
        capabilities: vec!["example.com/cap/hc".into()],
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hc-tailscale-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Mock hc: echoes every byte back, per connection.
fn mock_hc(dir: &std::path::Path) -> PathBuf {
    let path = dir.join("hc.sock");
    let listener = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                loop {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if stream.write_all(&buf[..n]).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        }
    });
    path
}

fn start_bridge(cfg: TailscaleConfig, whois: FakeWhoIs) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let bridge = Arc::new(Bridge::new(cfg, Arc::new(whois)));
    std::thread::spawn(move || {
        let _ = bridge.serve(listener);
    });
    addr
}

fn config(socket: &std::path::Path) -> TailscaleConfig {
    TailscaleConfig {
        enabled: true,
        bind: Some("127.0.0.1".into()),
        socket: Some(socket.to_string_lossy().into_owned()),
        ..Default::default()
    }
}

fn round_trip(addr: SocketAddr, bytes: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(bytes).unwrap();
    let mut got = vec![0u8; bytes.len()];
    stream.read_exact(&mut got).unwrap();
    got
}

#[test]
fn allowed_user_proxies_plain_rpc() {
    let dir = temp_dir("allow-user");
    let mut cfg = config(&mock_hc(&dir));
    cfg.allow_users = vec!["someone@example.com".into()];
    let addr = start_bridge(cfg, FakeWhoIs(Ok(identity())));
    let req = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"machine.list\"}\n";
    assert_eq!(round_trip(addr, req), req);
}

#[test]
fn allowed_by_tag_device_capability() {
    for (name, mutate) in [("tag", 0), ("device", 1), ("capability", 2)] {
        let dir = temp_dir(&format!("allow-{name}"));
        let mut cfg = config(&mock_hc(&dir));
        match mutate {
            0 => cfg.allow_tags = vec!["tag:phone".into()],
            1 => cfg.allow_devices = vec!["phone.example.ts.net".into()],
            _ => cfg.allow_capabilities = vec!["example.com/cap/hc".into()],
        }
        let addr = start_bridge(cfg, FakeWhoIs(Ok(identity())));
        assert_eq!(round_trip(addr, b"ping\n"), b"ping\n", "{name}");
    }
}

#[test]
fn denied_peer_gets_error_line_and_close() {
    let dir = temp_dir("deny");
    let mut cfg = config(&mock_hc(&dir));
    cfg.allow_users = vec!["other@example.com".into()];
    let addr = start_bridge(cfg, FakeWhoIs(Ok(identity())));
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut got = String::new();
    stream.read_to_string(&mut got).unwrap();
    assert!(got.contains("\"kind\":\"denied\""), "{got}");
    assert!(got.ends_with('\n'));
}

#[test]
fn unknown_peer_denied() {
    let dir = temp_dir("unknown");
    let mut cfg = config(&mock_hc(&dir));
    cfg.allow_users = vec!["someone@example.com".into()];
    let addr = start_bridge(
        cfg,
        FakeWhoIs(Err("whois: LocalAPI answered \"HTTP/1.1 404\"".into())),
    );
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut got = String::new();
    stream.read_to_string(&mut got).unwrap();
    assert!(got.contains("peer identity unknown"), "{got}");
}

#[test]
fn framed_binary_bytes_pass_unchanged() {
    let dir = temp_dir("framed");
    let mut cfg = config(&mock_hc(&dir));
    cfg.allow_users = vec!["someone@example.com".into()];
    let addr = start_bridge(cfg, FakeWhoIs(Ok(identity())));
    // Framed-attach-shaped bytes: header, NULs, invalid UTF-8, newline.
    let frame: Vec<u8> = (0u8..=255).collect();
    assert_eq!(round_trip(addr, &frame), frame);
}

#[test]
fn second_events_connection_also_proxied() {
    let dir = temp_dir("events");
    let mut cfg = config(&mock_hc(&dir));
    cfg.allow_users = vec!["someone@example.com".into()];
    let addr = start_bridge(cfg, FakeWhoIs(Ok(identity())));
    // Hold the first (RPC) connection open while a second (events)
    // connection round-trips, then use the first again.
    let mut first = TcpStream::connect(addr).unwrap();
    first
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    first.write_all(b"rpc-1\n").unwrap();
    let mut buf = [0u8; 6];
    first.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"rpc-1\n");
    assert_eq!(
        round_trip(addr, b"events-subscribe\n"),
        b"events-subscribe\n"
    );
    first.write_all(b"rpc-2\n").unwrap();
    first.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"rpc-2\n");
}

#[test]
fn allowed_but_no_hc_is_unavailable() {
    let dir = temp_dir("no-hc");
    let mut cfg = config(&dir.join("missing.sock"));
    cfg.allow_users = vec!["someone@example.com".into()];
    let addr = start_bridge(cfg, FakeWhoIs(Ok(identity())));
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut got = String::new();
    stream.read_to_string(&mut got).unwrap();
    assert!(got.contains("\"kind\":\"unavailable\""), "{got}");
}

/// Mock tailscaled LocalAPI on a Unix socket, canned whois JSON.
#[test]
fn localapi_whois_client() {
    let dir = temp_dir("localapi");
    let path = dir.join("tailscaled.sock");
    let listener = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = String::new();
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).unwrap_or(0);
            request.push_str(&String::from_utf8_lossy(&buf[..n]));
            assert!(
                request.starts_with("GET /localapi/v0/whois?addr="),
                "{request}"
            );
            assert!(request.contains("Host: local-tailscaled.sock"), "{request}");
            let body = r#"{"Node":{"Name":"phone.example.ts.net.","Tags":["tag:phone"]},"UserProfile":{"LoginName":"someone@example.com"}}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
        }
    });
    let whois = LocalApiWhoIs { socket: path };
    let id = whois.whois("100.64.0.2:1234".parse().unwrap()).unwrap();
    assert_eq!(id.user.as_deref(), Some("someone@example.com"));
    assert_eq!(id.tags, ["tag:phone"]);
}

#[test]
fn localapi_404_denies() {
    let dir = temp_dir("localapi-404");
    let path = dir.join("tailscaled.sock");
    let listener = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let _ = write!(
                stream,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"
            );
        }
    });
    let whois = LocalApiWhoIs { socket: path };
    assert!(whois.whois("100.64.0.2:1234".parse().unwrap()).is_err());
}
