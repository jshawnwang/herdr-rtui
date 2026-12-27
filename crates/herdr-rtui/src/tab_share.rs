//! Layout tab sharing: daemon share state (refs #735 slice 1a).
//!
//! Picked design: the headless daemon is the sharing host
//! (hc mostly unchanged, no hc layout scope), guests join
//! via rtui first as Viewer (watch + point, action buttons
//! hidden, typing never sent), mods run once in the daemon
//! with private mods excluded by default, and `?ask` in a
//! later Participant slice goes to the guest's own agent,
//! never the owner's. This module is the transport-free
//! state core the daemon slices build on: tab descriptor
//! validation, per-guest token/role/expiry/revoke, live
//! membership updates by revision, and default-deny guest
//! authorization checked against the current share on
//! every call. It holds no sockets and reads no panes;
//! guest transport, guest rtui rendering, and mod relay
//! are the following slices on the independent branch.
//!
//! Invariants: tokens are stored hash-only and shown once
//! at mint; a removed pane is denied immediately because
//! authorization reads the current descriptor, never a
//! cached one; shares live in daemon memory only, so a
//! daemon restart ends every share (no token
//! resurrection); a guest agent is a labelled guest
//! principal with the same Viewer role, never master.
//!
//! Principle: Agent communication (primary), Honesty (secondary).
//! Class: generic-adoptable.
//! Boundary: daemon-held tab share state, Viewer-only default-deny, hash-only per-guest tokens, private mods excluded by default; guests never reach the owner socket or hc through this state.
//! Stock upstream: works — daemon-side state over upstream terminals, no hc change needed.

#![allow(dead_code)] // Wired by the daemon transport slice.

use crate::layout::PaneTree;
use sha2::Digest as _;
use std::collections::HashMap;

/// Guest protocol version this state core speaks. A guest
/// hello with any other version is refused honestly, not
/// silently downgraded.
pub const TAB_SHARE_PROTOCOL_VERSION: u64 = 1;
/// Descriptor caps: a share is one tab a human arranged,
/// not an unbounded tree a guest or bug can inflate.
pub const MAX_SHARE_PANES: usize = 64;
pub const MAX_SHARE_DEPTH: usize = 16;
pub const MAX_SHARE_MODS: usize = 16;
pub const MAX_LABEL_CHARS: usize = 64;
/// Default guest invite lifetime: one hour, matching the
/// existing one-pane sharing default.
pub const DEFAULT_GUEST_TTL_MS: u64 = 60 * 60 * 1000;

/// Slice 1 role. Participant (`?ask` to the guest's own
/// agent, capability-gated mod clicks) and Editor
/// (host-approved HANDOVER) are later slices; parsing any
/// other role name fails instead of approximating it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestRole {
    Viewer,
}

impl GuestRole {
    pub fn parse(name: &str) -> Result<Self, ShareError> {
        match name {
            "viewer" => Ok(GuestRole::Viewer),
            other => Err(ShareError::UnsupportedRole(other.to_string())),
        }
    }
    pub fn name(self) -> &'static str {
        "viewer"
    }
}

/// Who a guest principal is. An agent guest is labelled
/// as one in the roster and gets no extra verbs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestKind {
    Human,
    Agent,
}

impl GuestKind {
    pub fn name(self) -> &'static str {
        match self {
            GuestKind::Human => "human",
            GuestKind::Agent => "agent",
        }
    }
}

/// One mod the host chose to include in the share. The
/// mod runs once in the daemon; guests only render its
/// declarative panel. Private mods are refused unless
/// the host explicitly opted in for this share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModInclusion {
    pub name: String,
    pub private: bool,
}

/// What is shared: one tab instance and its current
/// layout. `tab_id` binds the share to a tab instance,
/// not a name, so renaming or re-flagging cannot move a
/// share onto a different tab.
#[derive(Debug, Clone, PartialEq)]
pub struct TabDescriptor {
    pub tab_id: String,
    pub name: String,
    pub tree: PaneTree,
    /// Floated pane, if any; must be a pane of `tree`.
    pub float_pane: Option<String>,
    pub included_mods: Vec<ModInclusion>,
    /// Host explicitly warned-and-included private mods.
    pub allow_private_mods: bool,
}

impl TabDescriptor {
    pub fn panes(&self) -> Vec<String> {
        self.tree.terminals()
    }

    pub fn validate(&self) -> Result<(), ShareError> {
        if self.tab_id.trim().is_empty() || self.tab_id.chars().count() > MAX_LABEL_CHARS {
            return Err(ShareError::BadDescriptor("tab id".into()));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > MAX_LABEL_CHARS {
            return Err(ShareError::BadDescriptor("tab name".into()));
        }
        validate_tree(&self.tree, 0)?;
        let panes = self.panes();
        if panes.is_empty() {
            return Err(ShareError::BadDescriptor("empty layout".into()));
        }
        if panes.len() > MAX_SHARE_PANES {
            return Err(ShareError::BadDescriptor(format!(
                "layout has {} panes, cap is {MAX_SHARE_PANES}",
                panes.len()
            )));
        }
        let mut seen: Vec<&str> = Vec::new();
        for pane in &panes {
            if pane.trim().is_empty() {
                return Err(ShareError::BadDescriptor("empty pane address".into()));
            }
            if seen.contains(&pane.as_str()) {
                return Err(ShareError::BadDescriptor(format!("duplicate pane {pane}")));
            }
            seen.push(pane);
        }
        if let Some(float) = &self.float_pane {
            if !panes.iter().any(|p| p == float) {
                return Err(ShareError::BadDescriptor(format!(
                    "float pane {float} is not in the tab"
                )));
            }
        }
        if self.included_mods.len() > MAX_SHARE_MODS {
            return Err(ShareError::BadDescriptor(format!(
                "{} included mods, cap is {MAX_SHARE_MODS}",
                self.included_mods.len()
            )));
        }
        let mut mod_names: Vec<&str> = Vec::new();
        for m in &self.included_mods {
            if m.name.trim().is_empty() || m.name.chars().count() > MAX_LABEL_CHARS {
                return Err(ShareError::BadDescriptor("mod name".into()));
            }
            if mod_names.contains(&m.name.as_str()) {
                return Err(ShareError::BadDescriptor(format!(
                    "duplicate mod {}",
                    m.name
                )));
            }
            mod_names.push(&m.name);
            if m.private && !self.allow_private_mods {
                return Err(ShareError::PrivateModExcluded(m.name.clone()));
            }
        }
        Ok(())
    }
}

fn validate_tree(tree: &PaneTree, depth: usize) -> Result<(), ShareError> {
    if depth > MAX_SHARE_DEPTH {
        return Err(ShareError::BadDescriptor(format!(
            "layout deeper than {MAX_SHARE_DEPTH}"
        )));
    }
    match tree {
        PaneTree::Leaf(_) => Ok(()),
        PaneTree::Row(children) | PaneTree::Column(children) => {
            if children.len() < 2 {
                return Err(ShareError::BadDescriptor(
                    "split node with fewer than 2 children".into(),
                ));
            }
            for (weight, child) in children {
                if !weight.is_finite() || *weight <= 0.0 {
                    return Err(ShareError::BadDescriptor("split weight".into()));
                }
                validate_tree(child, depth + 1)?;
            }
            Ok(())
        }
        PaneTree::Stack(panes, active) => {
            if panes.len() < 2 {
                return Err(ShareError::BadDescriptor(
                    "stack with fewer than 2 panes".into(),
                ));
            }
            if !panes.iter().any(|p| p == active) {
                return Err(ShareError::BadDescriptor(
                    "stack active pane is not in the stack".into(),
                ));
            }
            Ok(())
        }
    }
}

/// Verbs a guest connection can present. Owner verbs are
/// named here so a guest presenting one is denied by the
/// same default-deny path as an unknown verb, never
/// routed to the owner surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestVerb {
    Hello,
    Snapshot,
    Diff,
    Pointer,
    Roster,
    // Everything below is denied for a Viewer guest.
    Input,
    Ask,
    ModClick,
    Handover,
    CreateShare,
    UpdateShare,
    RevokeShare,
    Unknown,
}

impl GuestVerb {
    pub fn parse(name: &str) -> Self {
        match name {
            "hello" => GuestVerb::Hello,
            "snapshot" => GuestVerb::Snapshot,
            "diff" => GuestVerb::Diff,
            "pointer" => GuestVerb::Pointer,
            "roster" => GuestVerb::Roster,
            "input" | "send" | "type" => GuestVerb::Input,
            "ask" => GuestVerb::Ask,
            "mod.click" => GuestVerb::ModClick,
            "handover" => GuestVerb::Handover,
            "share.create" => GuestVerb::CreateShare,
            "share.update" => GuestVerb::UpdateShare,
            "share.revoke" => GuestVerb::RevokeShare,
            _ => GuestVerb::Unknown,
        }
    }
    fn viewer_allowed(self) -> bool {
        matches!(
            self,
            GuestVerb::Hello
                | GuestVerb::Snapshot
                | GuestVerb::Diff
                | GuestVerb::Pointer
                | GuestVerb::Roster
        )
    }
    /// Verbs that name a pane and must be checked against
    /// the share's current membership.
    fn names_pane(self) -> bool {
        matches!(self, GuestVerb::Pointer)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareError {
    BadDescriptor(String),
    PrivateModExcluded(String),
    UnsupportedRole(String),
    NoSuchShare(String),
    NoSuchGuest(String),
    /// One denial shape for bad/expired/revoked tokens and
    /// out-of-share panes, so a guest cannot probe which.
    Denied,
    VersionMismatch {
        guest: u64,
        daemon: u64,
    },
    EntropyUnavailable,
}

impl std::fmt::Display for ShareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShareError::BadDescriptor(what) => write!(f, "bad tab descriptor: {what}"),
            ShareError::PrivateModExcluded(name) => {
                write!(f, "private mod {name} is excluded by default")
            }
            ShareError::UnsupportedRole(name) => {
                write!(
                    f,
                    "role {name} is not available in this slice (viewer only)"
                )
            }
            ShareError::NoSuchShare(id) => write!(f, "no such share {id}"),
            ShareError::NoSuchGuest(id) => write!(f, "no such guest {id}"),
            ShareError::Denied => write!(f, "denied"),
            ShareError::VersionMismatch { guest, daemon } => {
                write!(f, "guest protocol {guest}, daemon speaks {daemon}")
            }
            ShareError::EntropyUnavailable => write!(f, "no entropy source for a guest token"),
        }
    }
}

struct Guest {
    id: String,
    label: String,
    kind: GuestKind,
    role: GuestRole,
    color: String,
    token_hash: [u8; 32],
    expires_at_ms: u64,
    revoked: bool,
}

/// Roster row: everything a guest may see about another
/// guest. No token, no hash, by construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosterEntry {
    pub guest_id: String,
    pub label: String,
    pub kind: GuestKind,
    pub role: GuestRole,
    pub color: String,
}

struct Share {
    id: String,
    descriptor: TabDescriptor,
    revision: u64,
    guests: Vec<Guest>,
}

/// Membership change from a live descriptor update, for
/// the host notice ("pane X joined the shared tab") and
/// the guest diff. Removed panes are denied from the
/// moment the update lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipChange {
    pub revision: u64,
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

/// What a successful guest authorization proves: this
/// guest, on this share, at this revision. The transport
/// slice reads panes only after this returns Ok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Authorized {
    pub share_id: String,
    pub guest_id: String,
    pub revision: u64,
}

/// Pointer colours cycle per guest so two guests never
/// share a colour while both are on the roster.
const GUEST_COLORS: [&str; 6] = ["teal", "amber", "violet", "rose", "sky", "lime"];

/// Daemon-held share state. Memory only: dropping or
/// restarting the daemon drops this, and every token
/// with it.
#[derive(Default)]
pub struct ShareStore {
    shares: HashMap<String, Share>,
    next_share: u64,
    next_guest: u64,
}

impl ShareStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_share(&mut self, descriptor: TabDescriptor) -> Result<String, ShareError> {
        descriptor.validate()?;
        self.next_share += 1;
        let id = format!("tabshare-{}", self.next_share);
        self.shares.insert(
            id.clone(),
            Share {
                id: id.clone(),
                descriptor,
                revision: 1,
                guests: Vec::new(),
            },
        );
        Ok(id)
    }

    /// Live membership update (split/close/move/unflag in
    /// the host tab). Same tab instance only: an update
    /// naming another tab is a descriptor error, not a
    /// retarget.
    pub fn update_share(
        &mut self,
        share_id: &str,
        descriptor: TabDescriptor,
    ) -> Result<MembershipChange, ShareError> {
        descriptor.validate()?;
        let share = self
            .shares
            .get_mut(share_id)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
        if descriptor.tab_id != share.descriptor.tab_id {
            return Err(ShareError::BadDescriptor(
                "update names a different tab instance".into(),
            ));
        }
        let before = share.descriptor.panes();
        let after = descriptor.panes();
        let added: Vec<String> = after
            .iter()
            .filter(|p| !before.contains(p))
            .cloned()
            .collect();
        let removed: Vec<String> = before
            .iter()
            .filter(|p| !after.contains(p))
            .cloned()
            .collect();
        share.descriptor = descriptor;
        share.revision += 1;
        Ok(MembershipChange {
            revision: share.revision,
            added,
            removed,
        })
    }

    pub fn revoke_share(&mut self, share_id: &str) -> Result<(), ShareError> {
        self.shares
            .remove(share_id)
            .map(|_| ())
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))
    }

    /// Mint one guest invite. The token is returned once,
    /// here; only its SHA-256 is kept.
    pub fn mint_guest(
        &mut self,
        share_id: &str,
        label: &str,
        kind: GuestKind,
        ttl_ms: u64,
        now_ms: u64,
    ) -> Result<(String, String), ShareError> {
        let mut raw = [0u8; 32];
        fill_entropy(&mut raw)?;
        self.mint_guest_with_token(share_id, label, kind, ttl_ms, now_ms, &raw)
    }

    fn mint_guest_with_token(
        &mut self,
        share_id: &str,
        label: &str,
        kind: GuestKind,
        ttl_ms: u64,
        now_ms: u64,
        raw_token: &[u8; 32],
    ) -> Result<(String, String), ShareError> {
        if label.trim().is_empty() || label.chars().count() > MAX_LABEL_CHARS {
            return Err(ShareError::BadDescriptor("guest label".into()));
        }
        if ttl_ms == 0 {
            return Err(ShareError::BadDescriptor("guest ttl".into()));
        }
        let share = self
            .shares
            .get_mut(share_id)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
        self.next_guest += 1;
        let guest_id = format!("guest-{}", self.next_guest);
        let color = GUEST_COLORS[share.guests.len() % GUEST_COLORS.len()].to_string();
        share.guests.push(Guest {
            id: guest_id.clone(),
            label: label.to_string(),
            kind,
            role: GuestRole::Viewer,
            color,
            token_hash: sha256(raw_token),
            expires_at_ms: now_ms.saturating_add(ttl_ms),
            revoked: false,
        });
        Ok((guest_id, hex(raw_token)))
    }

    /// Revoke one guest; other guests on the share keep
    /// working.
    pub fn revoke_guest(&mut self, share_id: &str, guest_id: &str) -> Result<(), ShareError> {
        let share = self
            .shares
            .get_mut(share_id)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
        let guest = share
            .guests
            .iter_mut()
            .find(|g| g.id == guest_id)
            .ok_or_else(|| ShareError::NoSuchGuest(guest_id.to_string()))?;
        guest.revoked = true;
        Ok(())
    }

    pub fn roster(&self, share_id: &str, now_ms: u64) -> Result<Vec<RosterEntry>, ShareError> {
        let share = self
            .shares
            .get(share_id)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
        Ok(share
            .guests
            .iter()
            .filter(|g| !g.revoked && now_ms < g.expires_at_ms)
            .map(|g| RosterEntry {
                guest_id: g.id.clone(),
                label: g.label.clone(),
                kind: g.kind,
                role: g.role,
                color: g.color.clone(),
            })
            .collect())
    }

    pub fn descriptor(&self, share_id: &str) -> Result<&TabDescriptor, ShareError> {
        self.shares
            .get(share_id)
            .map(|s| &s.descriptor)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))
    }

    /// The one guest gate. Every guest call goes through
    /// here with the presented token, the verb, and the
    /// pane it names (if any), checked against the share
    /// as it is now — so a pane removed mid-read, a pane
    /// added before its update lands, an expired or
    /// revoked token, and any owner verb are all denied
    /// the same way.
    pub fn authorize(
        &self,
        token_hex: &str,
        verb: GuestVerb,
        pane: Option<&str>,
        now_ms: u64,
    ) -> Result<Authorized, ShareError> {
        if !verb.viewer_allowed() {
            return Err(ShareError::Denied);
        }
        let raw = unhex32(token_hex).ok_or(ShareError::Denied)?;
        let presented = sha256(&raw);
        for share in self.shares.values() {
            for guest in &share.guests {
                if !constant_time_eq(&presented, &guest.token_hash) {
                    continue;
                }
                if guest.revoked || now_ms >= guest.expires_at_ms {
                    return Err(ShareError::Denied);
                }
                if verb.names_pane() {
                    let pane = pane.ok_or(ShareError::Denied)?;
                    if !share.descriptor.tree.contains(pane) {
                        return Err(ShareError::Denied);
                    }
                }
                return Ok(Authorized {
                    share_id: share.id.clone(),
                    guest_id: guest.id.clone(),
                    revision: share.revision,
                });
            }
        }
        Err(ShareError::Denied)
    }

    /// Guest hello version gate, kept beside authorize so
    /// transport cannot forget it.
    pub fn check_hello_version(guest_version: u64) -> Result<(), ShareError> {
        if guest_version == TAB_SHARE_PROTOCOL_VERSION {
            Ok(())
        } else {
            Err(ShareError::VersionMismatch {
                guest: guest_version,
                daemon: TAB_SHARE_PROTOCOL_VERSION,
            })
        }
    }
}

/// What the daemon found at its socket path at startup.
/// The transport slice probes; this decides, so the
/// lifecycle rule is tested without a socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocketProbe {
    Absent,
    /// A live daemon answered hello with this version.
    Live {
        version: u64,
    },
    /// Socket file exists, nobody answers: crashed daemon.
    Stale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocketClaim {
    /// Bind the socket and serve.
    Claim,
    /// A live daemon of this version owns the session:
    /// use it, never steal its socket.
    UseExisting,
    /// Remove the stale socket file, then bind. Shares
    /// from the crashed daemon are gone, honestly.
    RecoverStale,
    /// A live daemon speaks another version: say so,
    /// do not kill or impersonate it.
    VersionMismatch { found: u64 },
}

pub fn decide_socket_claim(probe: SocketProbe) -> SocketClaim {
    match probe {
        SocketProbe::Absent => SocketClaim::Claim,
        SocketProbe::Stale => SocketClaim::RecoverStale,
        SocketProbe::Live { version } if version == TAB_SHARE_PROTOCOL_VERSION => {
            SocketClaim::UseExisting
        }
        SocketProbe::Live { version } => SocketClaim::VersionMismatch { found: version },
    }
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    sha2::Sha256::digest(bytes).into()
}

fn constant_time_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

#[cfg(unix)]
fn fill_entropy(buf: &mut [u8; 32]) -> Result<(), ShareError> {
    use std::io::Read as _;
    let mut f = std::fs::File::open("/dev/urandom").map_err(|_| ShareError::EntropyUnavailable)?;
    f.read_exact(buf)
        .map_err(|_| ShareError::EntropyUnavailable)
}

#[cfg(not(unix))]
fn fill_entropy(_buf: &mut [u8; 32]) -> Result<(), ShareError> {
    // Windows daemon transport is a later slice and
    // UNVERIFIED; minting must fail honestly, not guess.
    Err(ShareError::EntropyUnavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(panes: &[&str]) -> TabDescriptor {
        let tree = match panes {
            [one] => PaneTree::leaf(one),
            [a, b] => PaneTree::Row(vec![(0.5, PaneTree::leaf(a)), (0.5, PaneTree::leaf(b))]),
            _ => PaneTree::Row(panes.iter().map(|p| (1.0, PaneTree::leaf(p))).collect()),
        };
        TabDescriptor {
            tab_id: "tab-1".into(),
            name: "work".into(),
            tree,
            float_pane: None,
            included_mods: Vec::new(),
            allow_private_mods: false,
        }
    }

    fn store_with_guest() -> (ShareStore, String, String, String) {
        let mut store = ShareStore::new();
        let share = store.create_share(descriptor(&["a", "b"])).unwrap();
        let (guest, token) = store
            .mint_guest_with_token(&share, "alice", GuestKind::Human, 60_000, 1_000, &[7u8; 32])
            .unwrap();
        (store, share, guest, token)
    }

    #[test]
    fn viewer_verbs_pass_owner_and_unknown_verbs_denied_735() {
        let (store, share, guest, token) = store_with_guest();
        for verb in [
            GuestVerb::Hello,
            GuestVerb::Snapshot,
            GuestVerb::Diff,
            GuestVerb::Roster,
        ] {
            let ok = store.authorize(&token, verb, None, 2_000).unwrap();
            assert_eq!(ok.share_id, share);
            assert_eq!(ok.guest_id, guest);
            assert_eq!(ok.revision, 1);
        }
        assert!(store
            .authorize(&token, GuestVerb::Pointer, Some("a"), 2_000)
            .is_ok());
        for verb in [
            GuestVerb::Input,
            GuestVerb::Ask,
            GuestVerb::ModClick,
            GuestVerb::Handover,
            GuestVerb::CreateShare,
            GuestVerb::UpdateShare,
            GuestVerb::RevokeShare,
            GuestVerb::Unknown,
        ] {
            assert_eq!(
                store.authorize(&token, verb, Some("a"), 2_000),
                Err(ShareError::Denied),
                "{verb:?} must be denied for a Viewer"
            );
        }
        // Wire names map onto the same deny path.
        assert_eq!(GuestVerb::parse("send"), GuestVerb::Input);
        assert_eq!(GuestVerb::parse("share.revoke"), GuestVerb::RevokeShare);
        assert_eq!(GuestVerb::parse("whatever"), GuestVerb::Unknown);
    }

    #[test]
    fn pane_outside_share_and_removed_pane_denied_735() {
        let (mut store, share, _guest, token) = store_with_guest();
        // Pane outside the share.
        assert_eq!(
            store.authorize(&token, GuestVerb::Pointer, Some("secret"), 2_000),
            Err(ShareError::Denied)
        );
        // Pointer naming no pane.
        assert_eq!(
            store.authorize(&token, GuestVerb::Pointer, None, 2_000),
            Err(ShareError::Denied)
        );
        // Pane added in the host tab but not yet pushed to
        // the share: still denied.
        assert_eq!(
            store.authorize(&token, GuestVerb::Pointer, Some("c"), 2_000),
            Err(ShareError::Denied)
        );
        // Live update: b leaves, c joins.
        let change = store.update_share(&share, descriptor(&["a", "c"])).unwrap();
        assert_eq!(change.added, vec!["c".to_string()]);
        assert_eq!(change.removed, vec!["b".to_string()]);
        assert_eq!(change.revision, 2);
        // Removed pane denied immediately, even mid-session.
        assert_eq!(
            store.authorize(&token, GuestVerb::Pointer, Some("b"), 2_000),
            Err(ShareError::Denied)
        );
        let ok = store
            .authorize(&token, GuestVerb::Pointer, Some("c"), 2_000)
            .unwrap();
        assert_eq!(ok.revision, 2);
    }

    #[test]
    fn expired_revoked_and_wrong_tokens_denied_735() {
        let (mut store, share, guest, token) = store_with_guest();
        // Wrong token, malformed token.
        assert_eq!(
            store.authorize(&hex(&[9u8; 32]), GuestVerb::Snapshot, None, 2_000),
            Err(ShareError::Denied)
        );
        assert_eq!(
            store.authorize("not-a-token", GuestVerb::Snapshot, None, 2_000),
            Err(ShareError::Denied)
        );
        // Expiry boundary: minted at 1000 with 60s ttl.
        assert!(store
            .authorize(&token, GuestVerb::Snapshot, None, 60_999)
            .is_ok());
        assert_eq!(
            store.authorize(&token, GuestVerb::Snapshot, None, 61_000),
            Err(ShareError::Denied)
        );
        // Revoke one guest; a second guest keeps working.
        let (_g2, token2) = store
            .mint_guest_with_token(&share, "bob", GuestKind::Human, 60_000, 1_000, &[8u8; 32])
            .unwrap();
        store.revoke_guest(&share, &guest).unwrap();
        assert_eq!(
            store.authorize(&token, GuestVerb::Snapshot, None, 2_000),
            Err(ShareError::Denied)
        );
        assert!(store
            .authorize(&token2, GuestVerb::Snapshot, None, 2_000)
            .is_ok());
        // Roster drops revoked/expired, keeps the rest, and
        // carries no token material.
        let roster = store.roster(&share, 2_000).unwrap();
        assert_eq!(roster.len(), 1);
        assert_eq!(roster[0].label, "bob");
    }

    #[test]
    fn two_shares_are_isolated_735() {
        let mut store = ShareStore::new();
        let s1 = store.create_share(descriptor(&["a"])).unwrap();
        let mut d2 = descriptor(&["x"]);
        d2.tab_id = "tab-2".into();
        let s2 = store.create_share(d2).unwrap();
        let (_g, token) = store
            .mint_guest_with_token(&s1, "alice", GuestKind::Human, 60_000, 0, &[1u8; 32])
            .unwrap();
        // Token for share 1 cannot point at share 2's pane.
        assert_eq!(
            store.authorize(&token, GuestVerb::Pointer, Some("x"), 1),
            Err(ShareError::Denied)
        );
        assert_eq!(
            store
                .authorize(&token, GuestVerb::Pointer, Some("a"), 1)
                .unwrap()
                .share_id,
            s1
        );
        // Revoking share 2 does not touch share 1.
        store.revoke_share(&s2).unwrap();
        assert!(store
            .authorize(&token, GuestVerb::Snapshot, None, 1)
            .is_ok());
        // Revoking the share kills its tokens.
        store.revoke_share(&s1).unwrap();
        assert_eq!(
            store.authorize(&token, GuestVerb::Snapshot, None, 1),
            Err(ShareError::Denied)
        );
    }

    #[test]
    fn restart_ends_shares_no_token_resurrection_735() {
        let (_store, _share, _guest, token) = store_with_guest();
        // A restarted daemon is a fresh store.
        let restarted = ShareStore::new();
        assert_eq!(
            restarted.authorize(&token, GuestVerb::Snapshot, None, 2_000),
            Err(ShareError::Denied)
        );
    }

    #[test]
    fn descriptor_validation_attack_cases_735() {
        // Duplicate pane.
        assert!(descriptor(&["a", "a"]).validate().is_err());
        // Huge layout.
        let many: Vec<String> = (0..=MAX_SHARE_PANES).map(|i| format!("p{i}")).collect();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(descriptor(&refs).validate().is_err());
        // Empty name / tab id.
        let mut d = descriptor(&["a"]);
        d.name = "  ".into();
        assert!(d.validate().is_err());
        // Float pane outside the tab.
        let mut d = descriptor(&["a"]);
        d.float_pane = Some("elsewhere".into());
        assert!(d.validate().is_err());
        // Stack active outside the stack; one-pane stack.
        let mut d = descriptor(&["a"]);
        d.tree = PaneTree::Stack(vec!["a".into(), "b".into()], "c".into());
        assert!(d.validate().is_err());
        d.tree = PaneTree::Stack(vec!["a".into()], "a".into());
        assert!(d.validate().is_err());
        // Bad weights.
        let mut d = descriptor(&["a", "b"]);
        d.tree = PaneTree::Row(vec![
            (f32::NAN, PaneTree::leaf("a")),
            (0.5, PaneTree::leaf("b")),
        ]);
        assert!(d.validate().is_err());
        // Deep tree.
        let mut tree = PaneTree::leaf("a");
        for i in 0..=MAX_SHARE_DEPTH {
            tree = PaneTree::Row(vec![(0.5, tree), (0.5, PaneTree::leaf(&format!("d{i}")))]);
        }
        let mut d = descriptor(&["a"]);
        d.tree = tree;
        assert!(d.validate().is_err());
        // A pin tab (one leaf) and a stack tab are valid.
        assert!(descriptor(&["only"]).validate().is_ok());
        let mut d = descriptor(&["a"]);
        d.tree = PaneTree::Stack(vec!["a".into(), "b".into()], "b".into());
        d.float_pane = Some("a".into());
        assert!(d.validate().is_ok());
    }

    #[test]
    fn private_mods_excluded_by_default_735() {
        let mut d = descriptor(&["a"]);
        d.included_mods = vec![ModInclusion {
            name: "private-mod".into(),
            private: true,
        }];
        assert_eq!(
            d.validate(),
            Err(ShareError::PrivateModExcluded("private-mod".into()))
        );
        // Explicit host opt-in includes it.
        d.allow_private_mods = true;
        assert!(d.validate().is_ok());
        // Public mods need no opt-in; duplicates refused.
        d.allow_private_mods = false;
        d.included_mods = vec![
            ModInclusion {
                name: "clock".into(),
                private: false,
            },
            ModInclusion {
                name: "clock".into(),
                private: false,
            },
        ];
        assert!(d.validate().is_err());
    }

    #[test]
    fn guest_agent_is_labelled_viewer_never_master_735() {
        let mut store = ShareStore::new();
        let share = store.create_share(descriptor(&["a"])).unwrap();
        let (_g, token) = store
            .mint_guest_with_token(
                &share,
                "alice-agent",
                GuestKind::Agent,
                60_000,
                0,
                &[3u8; 32],
            )
            .unwrap();
        let roster = store.roster(&share, 1).unwrap();
        assert_eq!(roster[0].kind, GuestKind::Agent);
        assert_eq!(roster[0].role, GuestRole::Viewer);
        // No input, no ask, no handover for the agent guest.
        for verb in [GuestVerb::Input, GuestVerb::Ask, GuestVerb::Handover] {
            assert_eq!(
                store.authorize(&token, verb, Some("a"), 1),
                Err(ShareError::Denied)
            );
        }
        // Later-slice roles do not parse into Viewer.
        assert!(GuestRole::parse("participant").is_err());
        assert!(GuestRole::parse("editor").is_err());
        assert_eq!(GuestRole::parse("viewer").unwrap(), GuestRole::Viewer);
    }

    #[test]
    fn update_cannot_retarget_another_tab_735() {
        let (mut store, share, _guest, _token) = store_with_guest();
        let mut other = descriptor(&["a"]);
        other.tab_id = "tab-99".into();
        assert!(store.update_share(&share, other).is_err());
        assert!(store.update_share("nope", descriptor(&["a"])).is_err());
    }

    #[test]
    fn socket_claim_lifecycle_735() {
        assert_eq!(decide_socket_claim(SocketProbe::Absent), SocketClaim::Claim);
        assert_eq!(
            decide_socket_claim(SocketProbe::Stale),
            SocketClaim::RecoverStale
        );
        assert_eq!(
            decide_socket_claim(SocketProbe::Live {
                version: TAB_SHARE_PROTOCOL_VERSION
            }),
            SocketClaim::UseExisting
        );
        assert_eq!(
            decide_socket_claim(SocketProbe::Live { version: 99 }),
            SocketClaim::VersionMismatch { found: 99 }
        );
        assert!(ShareStore::check_hello_version(TAB_SHARE_PROTOCOL_VERSION).is_ok());
        assert!(ShareStore::check_hello_version(99).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn minted_tokens_are_random_and_hash_only_735() {
        let mut store = ShareStore::new();
        let share = store.create_share(descriptor(&["a"])).unwrap();
        let (_g1, t1) = store
            .mint_guest(&share, "alice", GuestKind::Human, DEFAULT_GUEST_TTL_MS, 0)
            .unwrap();
        let (_g2, t2) = store
            .mint_guest(&share, "bob", GuestKind::Human, DEFAULT_GUEST_TTL_MS, 0)
            .unwrap();
        assert_eq!(t1.len(), 64);
        assert_ne!(t1, t2);
        assert!(store.authorize(&t1, GuestVerb::Snapshot, None, 1).is_ok());
        // Distinct pointer colours while both are rostered.
        let roster = store.roster(&share, 1).unwrap();
        assert_ne!(roster[0].color, roster[1].color);
    }
}
