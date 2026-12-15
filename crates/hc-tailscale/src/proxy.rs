//! The listener: WhoIs, allowlist, then a dumb raw byte proxy to the
//! local hc socket. No RPC parsing anywhere — plain lines, framed
//! attach, and events connections are all just bytes. In-core, this
//! module is what gets replaced by RPC dispatch with identity.

use crate::allowlist::Allowlist;
use crate::audit;
use crate::config::TailscaleConfig;
use crate::platform;
use crate::whois::WhoIs;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One JSON-RPC error line, upstream error shape
/// (`code` + `data.kind`/`data.hint`, cf. herdr-core `rpc.rs`).
pub fn error_line(kind: &str, message: &str, hint: &str) -> String {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": null,
        "error": {"code": -32000, "message": message,
                  "data": {"kind": kind, "hint": hint}}
    })
    .to_string()
        + "\n"
}

pub struct Bridge {
    pub config: TailscaleConfig,
    pub allowlist: Allowlist,
    pub whois: Arc<dyn WhoIs>,
    /// Local hc socket candidates, tried in order per connection so a
    /// core that starts after the bridge is still found.
    pub socket_candidates: Vec<PathBuf>,
}

impl Bridge {
    pub fn new(config: TailscaleConfig, whois: Arc<dyn WhoIs>) -> Bridge {
        let allowlist = Allowlist::from(&config);
        let socket_candidates = platform::socket_candidates(
            config.socket.as_deref().map(Path::new),
            config.session.as_deref(),
        );
        Bridge {
            config,
            allowlist,
            whois,
            socket_candidates,
        }
    }

    pub fn serve(self: Arc<Self>, listener: TcpListener) -> std::io::Result<()> {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    let bridge = Arc::clone(&self);
                    std::thread::spawn(move || bridge.handle(stream));
                }
                Err(e) => eprintln!("hc-tailscale: accept failed: {e}"),
            }
        }
        Ok(())
    }

    pub fn handle(&self, mut peer_stream: TcpStream) {
        let peer = match peer_stream.peer_addr() {
            Ok(peer) => peer,
            Err(_) => return,
        };
        let identity = match self.whois.whois(peer) {
            Ok(identity) => identity,
            Err(reason) => {
                audit::log(peer, None, "deny", &reason);
                let _ = peer_stream.write_all(
                    error_line(
                        "denied",
                        "denied by hc-tailscale: peer identity unknown",
                        "connect from an allowlisted tailnet device",
                    )
                    .as_bytes(),
                );
                return;
            }
        };
        let Some(matched) = self.allowlist.check(&identity) else {
            audit::log(peer, Some(&identity), "deny", "not on the allowlist");
            let _ = peer_stream.write_all(
                error_line(
                    "denied",
                    "denied by hc-tailscale allowlist",
                    "ask the machine owner to run `hc-tailscale allow …`",
                )
                .as_bytes(),
            );
            return;
        };
        // Connect to local hc before admitting: an allowed peer with
        // no core running gets a plain error, not a hanging socket.
        let mut core = None;
        let mut last_err = String::new();
        for candidate in &self.socket_candidates {
            match platform::connect_core(candidate) {
                Ok(stream) => {
                    core = Some(stream);
                    break;
                }
                Err(e) => last_err = format!("{}: {e}", candidate.display()),
            }
        }
        let Some(core) = core else {
            audit::log(
                peer,
                Some(&identity),
                "deny",
                &format!("local hc socket unreachable ({last_err})"),
            );
            let _ = peer_stream.write_all(
                error_line(
                    "unavailable",
                    "local hc is not reachable from hc-tailscale",
                    "start hc on that machine, or check [tailscale] socket/session",
                )
                .as_bytes(),
            );
            return;
        };
        audit::log(peer, Some(&identity), "allow", &matched);
        proxy_both(peer_stream, core);
    }
}

/// Raw bytes both ways until either side closes; half-close is
/// propagated so framed attach and events behave as on the socket.
fn proxy_both(peer: TcpStream, core: platform::CoreStream) {
    let Ok(mut peer_read) = peer.try_clone() else {
        return;
    };
    let Ok(mut core_read) = core.try_clone() else {
        return;
    };
    let mut peer_write = peer;
    let mut core_write = core;
    let up = std::thread::spawn(move || {
        let _ = std::io::copy(&mut peer_read, &mut core_write);
        let _ = core_write.shutdown(Shutdown::Write);
    });
    let _ = std::io::copy(&mut core_read, &mut peer_write);
    let _ = peer_write.shutdown(Shutdown::Write);
    let _ = up.join();
}

// Read is used by io::copy's bounds; keep the import explicit.
#[allow(dead_code)]
fn _read_bound<T: Read>(_: T) {}
