//! Audit log: one line per connection decision, to stderr (the
//! systemd journal under the example unit). Fields are the design's
//! audit contract: time, peer address, identity, decision, reason.

use crate::allowlist::Identity;
use std::io::Write;
use std::net::SocketAddr;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn format_line(
    unix_secs: u64,
    peer: SocketAddr,
    identity: Option<&Identity>,
    decision: &str,
    reason: &str,
) -> String {
    format!(
        "hc-tailscale audit time={unix_secs} peer={peer} {} decision={decision} reason={reason:?}",
        identity
            .map(|i| i.describe())
            .unwrap_or_else(|| { "user=- device=- tags=[] capabilities=[]".to_string() })
    )
}

pub fn log(peer: SocketAddr, identity: Option<&Identity>, decision: &str, reason: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = writeln!(
        std::io::stderr(),
        "{}",
        format_line(secs, peer, identity, decision, reason)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_names_peer_identity_decision() {
        let id = Identity {
            user: Some("someone@example.com".into()),
            ..Default::default()
        };
        let line = format_line(
            1_700_000_000,
            "100.64.0.2:1234".parse().unwrap(),
            Some(&id),
            "allow",
            "user someone@example.com",
        );
        assert!(line.contains("peer=100.64.0.2:1234"));
        assert!(line.contains("user=someone@example.com"));
        assert!(line.contains("decision=allow"));
    }
}
