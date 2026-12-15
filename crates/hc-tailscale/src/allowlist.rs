//! Deciding code: who a peer is (from WhoIs) vs who may connect.
//! No IO here, so it tests without processes — upstream style.

use crate::config::TailscaleConfig;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Identity {
    /// Tailscale login name, e.g. `someone@example.com`.
    pub user: Option<String>,
    /// Node/device name (MagicDNS name as tailscaled reports it).
    pub device: Option<String>,
    pub tags: Vec<String>,
    /// Capability names from the peer's CapMap keys.
    pub capabilities: Vec<String>,
}

impl Identity {
    pub fn is_empty(&self) -> bool {
        self.user.is_none()
            && self.device.is_none()
            && self.tags.is_empty()
            && self.capabilities.is_empty()
    }

    /// One line for the audit log; never includes secrets (WhoIs has none).
    pub fn describe(&self) -> String {
        format!(
            "user={} device={} tags=[{}] capabilities=[{}]",
            self.user.as_deref().unwrap_or("-"),
            self.device.as_deref().unwrap_or("-"),
            self.tags.join(","),
            self.capabilities.join(",")
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct Allowlist {
    pub users: Vec<String>,
    pub devices: Vec<String>,
    pub tags: Vec<String>,
    pub capabilities: Vec<String>,
}

impl From<&TailscaleConfig> for Allowlist {
    fn from(c: &TailscaleConfig) -> Self {
        Allowlist {
            users: c.allow_users.clone(),
            devices: c.allow_devices.clone(),
            tags: c.allow_tags.clone(),
            capabilities: c.allow_capabilities.clone(),
        }
    }
}

impl Allowlist {
    /// `Some("user someone@example.com")` naming the dimension that
    /// matched, or `None` to deny. Matching is exact; device names
    /// also match without a trailing dot (MagicDNS FQDN form).
    pub fn check(&self, id: &Identity) -> Option<String> {
        if let Some(user) = &id.user {
            if self.users.iter().any(|u| u == user) {
                return Some(format!("user {user}"));
            }
        }
        if let Some(device) = &id.device {
            let bare = device.trim_end_matches('.');
            if self.devices.iter().any(|d| d.trim_end_matches('.') == bare) {
                return Some(format!("device {device}"));
            }
        }
        for tag in &id.tags {
            if self.tags.iter().any(|t| t == tag) {
                return Some(format!("tag {tag}"));
            }
        }
        for cap in &id.capabilities {
            if self.capabilities.iter().any(|c| c == cap) {
                return Some(format!("capability {cap}"));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> Identity {
        Identity {
            user: Some("someone@example.com".into()),
            device: Some("phone.example.ts.net.".into()),
            tags: vec!["tag:phone".into()],
            capabilities: vec!["example.com/cap/hc".into()],
        }
    }

    #[test]
    fn each_dimension_admits() {
        let a = Allowlist {
            users: vec!["someone@example.com".into()],
            ..Default::default()
        };
        assert!(a.check(&id()).unwrap().starts_with("user "));
        let a = Allowlist {
            devices: vec!["phone.example.ts.net".into()],
            ..Default::default()
        };
        assert!(a.check(&id()).unwrap().starts_with("device "));
        let a = Allowlist {
            tags: vec!["tag:phone".into()],
            ..Default::default()
        };
        assert!(a.check(&id()).unwrap().starts_with("tag "));
        let a = Allowlist {
            capabilities: vec!["example.com/cap/hc".into()],
            ..Default::default()
        };
        assert!(a.check(&id()).unwrap().starts_with("capability "));
    }

    #[test]
    fn no_match_denies() {
        let a = Allowlist {
            users: vec!["other@example.com".into()],
            ..Default::default()
        };
        assert_eq!(a.check(&id()), None);
        assert_eq!(Allowlist::default().check(&id()), None);
        assert_eq!(a.check(&Identity::default()), None);
    }
}
