//! WhoIs via tailscaled's LocalAPI: `GET /localapi/v0/whois?addr=<ip:port>`
//! over its Unix socket. Minimal and self-contained, no Tailscale SDK.
//! Unknown or unparsable identity is an error, and errors deny.

use crate::allowlist::Identity;
use crate::platform;
use serde_json::Value;
use std::net::SocketAddr;
use std::path::PathBuf;

pub trait WhoIs: Send + Sync {
    fn whois(&self, peer: SocketAddr) -> Result<Identity, String>;
}

pub struct LocalApiWhoIs {
    pub socket: PathBuf,
}

impl WhoIs for LocalApiWhoIs {
    fn whois(&self, peer: SocketAddr) -> Result<Identity, String> {
        let body =
            platform::http_get_unix(&self.socket, &format!("/localapi/v0/whois?addr={peer}"))?;
        parse_whois(&body)
    }
}

/// Tolerant parse of the LocalAPI whois response. Field spellings seen
/// in tailscaled: `Node.Name`, `Node.Tags`, `Node.CapMap`,
/// `UserProfile.LoginName`, top-level `CapMap`. Anything missing is
/// simply absent from the identity (and therefore cannot match).
pub fn parse_whois(body: &str) -> Result<Identity, String> {
    let v: Value =
        serde_json::from_str(body).map_err(|e| format!("whois: bad LocalAPI JSON: {e}"))?;
    let node = v.get("Node");
    let user = v
        .pointer("/UserProfile/LoginName")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let device = node
        .and_then(|n| n.get("Name"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            node.and_then(|n| n.pointer("/Hostinfo/Hostname"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });
    let tags = node
        .and_then(|n| n.get("Tags"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut capabilities: Vec<String> = Vec::new();
    for cap_map in [v.get("CapMap"), node.and_then(|n| n.get("CapMap"))] {
        if let Some(map) = cap_map.and_then(Value::as_object) {
            for key in map.keys() {
                if !capabilities.contains(key) {
                    capabilities.push(key.clone());
                }
            }
        }
    }
    let identity = Identity {
        user,
        device,
        tags,
        capabilities,
    };
    if identity.is_empty() {
        return Err("whois: LocalAPI returned no identity for this peer".into());
    }
    Ok(identity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_localapi_shape() {
        let id = parse_whois(
            r#"{"Node":{"Name":"phone.example.ts.net.","Tags":["tag:phone"],
                 "CapMap":{"example.com/cap/hc":[{}]}},
                "UserProfile":{"LoginName":"someone@example.com"},
                "CapMap":{"example.com/cap/hc":[{}]}}"#,
        )
        .unwrap();
        assert_eq!(id.user.as_deref(), Some("someone@example.com"));
        assert_eq!(id.device.as_deref(), Some("phone.example.ts.net."));
        assert_eq!(id.tags, ["tag:phone"]);
        assert_eq!(id.capabilities, ["example.com/cap/hc"]);
    }

    #[test]
    fn empty_or_bad_identity_is_an_error() {
        assert!(parse_whois("{}").is_err());
        assert!(parse_whois("not json").is_err());
        assert!(parse_whois(r#"{"Node":{},"UserProfile":{}}"#).is_err());
    }
}
