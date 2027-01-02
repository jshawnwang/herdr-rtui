//! Layout tab sharing: daemon share state (refs #735,
//! roam Participant refs #832 sub-slice 1a).
//!
//! Picked design: the headless daemon is the sharing host
//! (hc mostly unchanged, no hc layout scope), guests join
//! via rtui first as Viewer (watch + point, action buttons
//! hidden, typing never sent) or Participant (plus mark,
//! declared mod actions, and `?ask` to the guest's own
//! agent, never the owner's), mods run once in the daemon
//! with private mods excluded by default. Editor
//! (HANDOVER typing) and any desktop grant are later
//! slices and are refused by name here. This module is
//! the transport-free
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

/// Guest role (refs #832). Viewer watches and points.
/// Participant additionally marks, invokes declared mod
/// actions, and `?ask`s their own agent. Editor
/// (host-approved HANDOVER typing, one writer) is a later
/// slice; parsing it (or any other name) fails instead of
/// approximating it, so an Editor invite can never be
/// silently downgraded to a role that exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestRole {
    Viewer,
    Participant,
}

impl GuestRole {
    pub fn parse(name: &str) -> Result<Self, ShareError> {
        match name {
            "viewer" => Ok(GuestRole::Viewer),
            "participant" => Ok(GuestRole::Participant),
            other => Err(ShareError::UnsupportedRole(other.to_string())),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            GuestRole::Viewer => "viewer",
            GuestRole::Participant => "participant",
        }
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
        check_guest_text("tab name", &self.name, false)
            .map_err(|_| ShareError::BadDescriptor("tab name control characters".into()))?;
        for m in &self.included_mods {
            check_guest_text("mod name", &m.name, false)
                .map_err(|_| ShareError::BadDescriptor("mod name control characters".into()))?;
        }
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
    // Participant verbs (refs #832 sub-slice 1a).
    Mark,
    MarkClear,
    Ask,
    AskPoll,
    AskAnswer,
    ModClick,
    // Denied for every guest role in this slice, by name.
    Input,
    Handover,
    Desktop,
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
            "mark" => GuestVerb::Mark,
            "mark.clear" => GuestVerb::MarkClear,
            "ask" => GuestVerb::Ask,
            "ask.poll" => GuestVerb::AskPoll,
            "ask.answer" => GuestVerb::AskAnswer,
            "mod.click" => GuestVerb::ModClick,
            "input" | "send" | "type" => GuestVerb::Input,
            "handover" => GuestVerb::Handover,
            "desktop.observe" | "desktop.act" | "desktop" => GuestVerb::Desktop,
            "share.create" => GuestVerb::CreateShare,
            "share.update" => GuestVerb::UpdateShare,
            "share.revoke" => GuestVerb::RevokeShare,
            _ => GuestVerb::Unknown,
        }
    }
    /// Role/kind gate. `agent_for` is the participant guest
    /// id a guest agent is bound to, if any: only that
    /// agent may poll/answer that participant's `?ask`s,
    /// and an agent guest never gains human verbs (it is
    /// never silently master, and never asks itself).
    fn allowed_for(self, role: GuestRole, kind: GuestKind, agent_for: Option<&str>) -> bool {
        let watch = matches!(
            self,
            GuestVerb::Hello
                | GuestVerb::Snapshot
                | GuestVerb::Diff
                | GuestVerb::Pointer
                | GuestVerb::Roster
        );
        if watch {
            return true;
        }
        match kind {
            GuestKind::Agent => {
                agent_for.is_some() && matches!(self, GuestVerb::AskPoll | GuestVerb::AskAnswer)
            }
            GuestKind::Human => {
                role == GuestRole::Participant
                    && matches!(
                        self,
                        GuestVerb::Mark
                            | GuestVerb::MarkClear
                            | GuestVerb::Ask
                            | GuestVerb::ModClick
                    )
            }
        }
    }
    /// Named refusal for a valid guest presenting a verb
    /// their role/kind does not carry. Only ever returned
    /// after the token proved valid, so it is not a
    /// probing oracle for bad tokens.
    fn refusal(self, role: GuestRole, kind: GuestKind) -> String {
        let who = match kind {
            GuestKind::Agent => "guest agent".to_string(),
            GuestKind::Human => role.name().to_string(),
        };
        match self {
            GuestVerb::Input => {
                format!(
                    "refused: {who} cannot type into host panes (no Editor HANDOVER in this slice)"
                )
            }
            GuestVerb::Handover => {
                "refused: HANDOVER is not available in this slice (Editor is a later slice)"
                    .to_string()
            }
            GuestVerb::Desktop => {
                "refused: desktop needs its own separate grant (view tab is not view desktop)"
                    .to_string()
            }
            GuestVerb::Ask if kind == GuestKind::Agent => {
                "refused: a guest agent answers its human's ?ask, it does not ask".to_string()
            }
            GuestVerb::Ask | GuestVerb::Mark | GuestVerb::MarkClear | GuestVerb::ModClick => {
                format!("refused: {who} cannot do that (participant only)")
            }
            GuestVerb::AskPoll | GuestVerb::AskAnswer => {
                "refused: only the guest's own bound agent may poll/answer ?ask".to_string()
            }
            GuestVerb::CreateShare | GuestVerb::UpdateShare | GuestVerb::RevokeShare => {
                "refused: share management is owner-only".to_string()
            }
            _ => "refused: unknown guest verb".to_string(),
        }
    }
    /// Verbs that name a pane and must be checked against
    /// the share's current membership.
    fn names_pane(self) -> bool {
        matches!(self, GuestVerb::Pointer | GuestVerb::Mark)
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
    /// Named refusal for a proven guest whose role/kind
    /// does not carry the verb (refs #832): a Viewer
    /// `?ask`, Participant typing, desktop without its
    /// separate grant. Never returned for a bad token.
    Refused(String),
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
                    "role {name} is not available in this slice (viewer or participant)"
                )
            }
            ShareError::Refused(why) => write!(f, "{why}"),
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
    /// Named-member invites start unaccepted: hello is
    /// allowed, snapshot/diff/pointer are denied until
    /// the owner side records the recipient's accept
    /// (accept-before-snapshot). Raw invites mint
    /// accepted. Generic hook; who asks for the accept
    /// is the caller's UI, not this state.
    accepted: bool,
    /// Last pointer presence (pane, x, y, at_ms).
    /// Cleared when its pane leaves the share.
    pointer: Option<(String, u16, u16, u64)>,
    /// For a guest agent: the participant guest id whose
    /// `?ask`s this agent alone may poll/answer (the
    /// guest's own agent, never the owner's). `None` for
    /// humans and for unbound agent guests, who then get
    /// watch verbs only.
    agent_for: Option<String>,
}

/// One participant mark: a labelled point that stays
/// until cleared, revoked, expired, or its pane leaves
/// the share (refs #832 point/mark).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub guest_id: String,
    pub label: String,
    pub color: String,
    pub pane: String,
    pub x: u16,
    pub y: u16,
    pub note: Option<String>,
    pub at_ms: u64,
}

/// One `?ask` from a participant to their own bound
/// agent. Visible only to that participant and that
/// agent: never to other guests, never on the owner
/// socket, never routed to a host pane agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub id: String,
    pub from_guest: String,
    pub text: String,
    pub answer: Option<String>,
    pub at_ms: u64,
}

/// One declared mod action a participant invoked, queued
/// for the host side to dispatch to the mod's QuickJS
/// handler. The daemon checks role and that the action
/// is declared in the relayed panel before queueing;
/// guest code never runs (refs #832; action descriptor
/// role/effect/confirm formalization is sub-slice 1b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModClick {
    pub guest_id: String,
    pub mod_name: String,
    pub action: String,
    pub at_ms: u64,
}

pub const MAX_MARKS: usize = 128;
pub const MAX_ASKS: usize = 64;
pub const MAX_ASK_CHARS: usize = 2000;
pub const MAX_MARK_NOTE_CHARS: usize = 140;
pub const MAX_MOD_CLICKS: usize = 64;

/// Roster row: everything a guest may see about another
/// guest. No token, no hash, by construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosterEntry {
    pub guest_id: String,
    pub label: String,
    pub kind: GuestKind,
    pub role: GuestRole,
    pub color: String,
    pub pointer: Option<(String, u16, u16, u64)>,
    pub expires_at_ms: u64,
}

struct Share {
    id: String,
    descriptor: TabDescriptor,
    revision: u64,
    guests: Vec<Guest>,
    /// Declarative panel trees for included mods, pushed
    /// by the host side (mod runs once host-side; guests
    /// only render). Keyed by mod name.
    mod_panels: std::collections::HashMap<String, serde_json::Value>,
    /// Per-mod panel revision + declared action
    /// descriptors extracted at push (refs #832 1b).
    mod_panel_meta:
        std::collections::HashMap<String, (u64, Vec<ActionDescriptor>)>,
    marks: Vec<Mark>,
    asks: Vec<Ask>,
    mod_clicks: Vec<ModClick>,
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
    pub role: GuestRole,
    pub kind: GuestKind,
    pub agent_for: Option<String>,
}

/// One declared action descriptor extracted from a
/// relayed panel (refs #832 sub-slice 1b). The daemon
/// checks role/effect/confirm from this stored descriptor
/// before queueing a click for host QuickJS dispatch;
/// a bare `on_click` string in data payloads declares
/// nothing (1a core check replaced, -R blocker 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionDescriptor {
    pub id: String,
    pub label: String,
    pub role: String,
    pub effect: String,
    pub confirm: bool,
}

/// Annotate a relayed panel tree in place (refs #832):
/// every node object gets a stable `id` (authored id
/// kept, else tree path `mod:0.2.1`), and every node
/// with an `on_click` dispatch name gets an `action`
/// descriptor (authored descriptor kept with defaults
/// filled, else synthesized participant/mod/no-confirm).
/// Returns the descriptors. Bounded walk; panel was
/// size-capped on push.
fn annotate_panel(
    panel: &mut serde_json::Value,
    mod_name: &str,
) -> Vec<ActionDescriptor> {
    fn walk(
        value: &mut serde_json::Value,
        mod_name: &str,
        path: &str,
        depth: usize,
        out: &mut Vec<ActionDescriptor>,
    ) {
        if depth > 32 {
            return;
        }
        match value {
            serde_json::Value::Object(map) => {
                let is_node = map.contains_key("type");
                if is_node {
                    if !map.get("id").is_some_and(|v| v.is_string()) {
                        map.insert(
                            "id".into(),
                            serde_json::json!(format!("{mod_name}:{path}")),
                        );
                    }
                    let on_click = map
                        .get("on_click")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    if let Some(dispatch) = on_click {
                        let label = map
                            .get("text")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&dispatch)
                            .to_string();
                        let authored = map.get("action").and_then(|v| v.as_object()).cloned();
                        let descriptor = match authored {
                            Some(a) => ActionDescriptor {
                                // Descriptor id is the dispatch
                                // id (host handler lookup);
                                // authored role/effect/confirm/
                                // label are kept as restricted.
                                id: dispatch.clone(),
                                label: a
                                    .get("label")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(&label)
                                    .to_string(),
                                role: a
                                    .get("role")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("participant")
                                    .to_string(),
                                effect: a
                                    .get("effect")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("mod")
                                    .to_string(),
                                confirm: a
                                    .get("confirm")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(false),
                            },
                            None => ActionDescriptor {
                                id: dispatch.clone(),
                                label,
                                role: "participant".into(),
                                effect: "mod".into(),
                                confirm: false,
                            },
                        };
                        map.insert(
                            "action".into(),
                            serde_json::json!({
                                "id": descriptor.id,
                                "label": descriptor.label,
                                "role": descriptor.role,
                                "effect": descriptor.effect,
                                "confirm": descriptor.confirm,
                            }),
                        );
                        out.push(descriptor);
                    }
                }
                let keys: Vec<String> = map.keys().cloned().collect();
                for (i, key) in keys.iter().enumerate() {
                    if let Some(child) = map.get_mut(key) {
                        walk(child, mod_name, &format!("{path}.{i}"), depth + 1, out);
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for (i, item) in items.iter_mut().enumerate() {
                    walk(item, mod_name, &format!("{path}.{i}"), depth + 1, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(panel, mod_name, "0", 0, &mut out);
    out
}

/// Node kinds a text-grid guest face cannot paint fully:
/// named degradation, never silently dropped (refs #832).
fn panel_degraded(panel: &serde_json::Value) -> Vec<String> {
    fn walk(value: &serde_json::Value, depth: usize, out: &mut Vec<String>) {
        if depth > 32 {
            return;
        }
        match value {
            serde_json::Value::Object(map) => {
                if let Some(kind) = map.get("type").and_then(|v| v.as_str()) {
                    let note = match kind {
                        "canvas" => Some("canvas: text fallback on guest face"),
                        "pty_pane" => Some("pty_pane: text lines only on guest face"),
                        "image" | "svg" => {
                            Some("image/svg: fallback glyph on guest face")
                        }
                        "flowchart" => {
                            Some("flowchart: text summary on guest face")
                        }
                        "input" | "textarea" => {
                            Some("input: read-only on guest face")
                        }
                        _ => None,
                    };
                    if let Some(note) = note {
                        if !out.iter().any(|n| n == note) {
                            out.push(note.to_string());
                        }
                    }
                }
                for child in map.values() {
                    walk(child, depth + 1, out);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    walk(item, depth + 1, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(panel, 0, &mut out);
    out
}

/// Refuse terminal escape/control injection in guest-
/// supplied text (refs #832 -R blocker): mark notes, ask
/// text/answers, and guest labels are rendered in other
/// people's terminals, so ESC/C0/C1/DEL never store.
/// Ask text may keep newline/tab; nothing else.
fn check_guest_text(what: &str, text: &str, allow_newline_tab: bool) -> Result<(), ShareError> {
    let bad = text.chars().any(|c| {
        (c.is_control() && !(allow_newline_tab && matches!(c, '\n' | '\t')))
            || ('\u{80}'..='\u{9f}').contains(&c)
    });
    if bad {
        return Err(ShareError::Refused(format!(
            "refused: {what} contains terminal control characters"
        )));
    }
    Ok(())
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
    next_ask: u64,
    /// LAN endpoint (addr, cert fingerprint hex) when
    /// the daemon was started with --tab-share-listen.
    lan: Option<(String, String)>,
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
                mod_panels: std::collections::HashMap::new(),
                mod_panel_meta: std::collections::HashMap::new(),
                marks: Vec::new(),
                asks: Vec::new(),
                mod_clicks: Vec::new(),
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
        for guest in &mut share.guests {
            if let Some((pane, _, _, _)) = &guest.pointer {
                if removed.contains(pane) {
                    guest.pointer = None;
                }
            }
        }
        share.marks.retain(|m| !removed.contains(&m.pane));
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
        self.mint_guest_accept(share_id, label, kind, ttl_ms, now_ms, false)
    }

    /// Mint a named-member invite that needs an accept
    /// before any snapshot (see `Guest::accepted`).
    pub fn mint_guest_accept(
        &mut self,
        share_id: &str,
        label: &str,
        kind: GuestKind,
        ttl_ms: u64,
        now_ms: u64,
        require_accept: bool,
    ) -> Result<(String, String), ShareError> {
        self.mint_guest_role(
            share_id,
            label,
            kind,
            GuestRole::Viewer,
            None,
            ttl_ms,
            now_ms,
            require_accept,
        )
    }

    /// Mint a guest with an explicit role (refs #832).
    /// `agent_for` binds a guest agent to the participant
    /// whose `?ask`s it alone may answer; it is refused
    /// for humans and for a target that is not a live
    /// participant human on this share, so an agent can
    /// never be bound to the owner or to a Viewer.
    #[allow(clippy::too_many_arguments)]
    pub fn mint_guest_role(
        &mut self,
        share_id: &str,
        label: &str,
        kind: GuestKind,
        role: GuestRole,
        agent_for: Option<&str>,
        ttl_ms: u64,
        now_ms: u64,
        require_accept: bool,
    ) -> Result<(String, String), ShareError> {
        if let Some(target) = agent_for {
            if kind != GuestKind::Agent {
                return Err(ShareError::BadDescriptor(
                    "agent_for is only for a guest agent".into(),
                ));
            }
            let share = self
                .shares
                .get(share_id)
                .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
            let ok = share.guests.iter().any(|g| {
                g.id == target
                    && g.kind == GuestKind::Human
                    && g.role == GuestRole::Participant
                    && !g.revoked
                    && now_ms < g.expires_at_ms
            });
            if !ok {
                return Err(ShareError::BadDescriptor(
                    "agent_for must name a live participant guest on this share".into(),
                ));
            }
        }
        let mut raw = [0u8; 32];
        fill_entropy(&mut raw)?;
        self.mint_guest_with_token_role(
            share_id,
            label,
            kind,
            role,
            agent_for.map(str::to_string),
            ttl_ms,
            now_ms,
            &raw,
            require_accept,
        )
    }

    /// Record a named member's accept. Idempotent.
    pub fn accept_guest(&mut self, share_id: &str, guest_id: &str) -> Result<(), ShareError> {
        let share = self
            .shares
            .get_mut(share_id)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
        let guest = share
            .guests
            .iter_mut()
            .find(|g| g.id == guest_id)
            .ok_or_else(|| ShareError::NoSuchGuest(guest_id.to_string()))?;
        guest.accepted = true;
        Ok(())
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
        self.mint_guest_with_token_role(
            share_id,
            label,
            kind,
            GuestRole::Viewer,
            None,
            ttl_ms,
            now_ms,
            raw_token,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn mint_guest_with_token_role(
        &mut self,
        share_id: &str,
        label: &str,
        kind: GuestKind,
        role: GuestRole,
        agent_for: Option<String>,
        ttl_ms: u64,
        now_ms: u64,
        raw_token: &[u8; 32],
        require_accept: bool,
    ) -> Result<(String, String), ShareError> {
        if label.trim().is_empty() || label.chars().count() > MAX_LABEL_CHARS {
            return Err(ShareError::BadDescriptor("guest label".into()));
        }
        check_guest_text("guest label", label, false)?;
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
            role,
            color,
            token_hash: sha256(raw_token),
            expires_at_ms: now_ms.saturating_add(ttl_ms),
            revoked: false,
            accepted: !require_accept,
            pointer: None,
            agent_for,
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
        guest.pointer = None;
        // Revoke cuts the guest immediately and clears
        // everything they left in the share (refs #832):
        // marks, their ?ask thread, queued mod clicks.
        share.marks.retain(|m| m.guest_id != guest_id);
        share.asks.retain(|a| a.from_guest != guest_id);
        share.mod_clicks.retain(|c| c.guest_id != guest_id);
        Ok(())
    }

    /// Drop marks/asks/clicks/pointers of guests whose
    /// invite has expired, so expiry clears the guest
    /// cache the same way revoke does (refs #832).
    pub fn purge_expired(&mut self, share_id: &str, now_ms: u64) {
        if let Some(share) = self.shares.get_mut(share_id) {
            let dead: Vec<String> = share
                .guests
                .iter()
                .filter(|g| g.revoked || now_ms >= g.expires_at_ms)
                .map(|g| g.id.clone())
                .collect();
            if dead.is_empty() {
                return;
            }
            for guest in &mut share.guests {
                if dead.contains(&guest.id) {
                    guest.pointer = None;
                }
            }
            share.marks.retain(|m| !dead.contains(&m.guest_id));
            share.asks.retain(|a| !dead.contains(&a.from_guest));
            share.mod_clicks.retain(|c| !dead.contains(&c.guest_id));
        }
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
                pointer: g.pointer.clone(),
                expires_at_ms: g.expires_at_ms,
            })
            .collect())
    }

    /// Record pointer presence. Caller authorized the
    /// verb + pane against current membership first.
    pub fn set_pointer(
        &mut self,
        share_id: &str,
        guest_id: &str,
        pane: &str,
        x: u16,
        y: u16,
        now_ms: u64,
    ) {
        if let Some(share) = self.shares.get_mut(share_id) {
            if let Some(guest) = share.guests.iter_mut().find(|g| g.id == guest_id) {
                guest.pointer = Some((pane.to_string(), x, y, now_ms));
            }
        }
    }

    /// Host pushes an included mod's declarative panel.
    /// Mods not in the descriptor are refused, so a
    /// private/excluded mod can never relay by accident.
    pub fn set_mod_panel(
        &mut self,
        share_id: &str,
        mod_name: &str,
        mut panel: serde_json::Value,
    ) -> Result<u64, ShareError> {
        let share = self
            .shares
            .get_mut(share_id)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
        if !share
            .descriptor
            .included_mods
            .iter()
            .any(|m| m.name == mod_name)
        {
            return Err(ShareError::BadDescriptor(format!(
                "mod {mod_name} not included in this share"
            )));
        }
        if panel.to_string().len() > 64 * 1024 {
            return Err(ShareError::BadDescriptor("mod panel too large".into()));
        }
        let descriptors = annotate_panel(&mut panel, mod_name);
        let revision = share
            .mod_panel_meta
            .get(mod_name)
            .map(|(r, _)| r + 1)
            .unwrap_or(1);
        share
            .mod_panel_meta
            .insert(mod_name.to_string(), (revision, descriptors));
        share.mod_panels.insert(mod_name.to_string(), panel);
        Ok(revision)
    }

    /// Relayed panels with revision + descriptors, for
    /// snapshot/diff (refs #832): guests render the
    /// annotated tree and know its revision; descriptors
    /// say which actions exist and what they need.
    pub fn mod_panels_wire(&self, share_id: &str) -> serde_json::Value {
        let Some(share) = self.shares.get(share_id) else {
            return serde_json::json!({});
        };
        let mut out = serde_json::Map::new();
        for (name, tree) in &share.mod_panels {
            let (revision, descriptors) = share
                .mod_panel_meta
                .get(name)
                .cloned()
                .unwrap_or((0, Vec::new()));
            out.insert(
                name.clone(),
                serde_json::json!({
                    "revision": revision,
                    "tree": tree,
                    "actions": descriptors.iter().map(|d| serde_json::json!({
                        "id": d.id, "label": d.label, "role": d.role,
                        "effect": d.effect, "confirm": d.confirm,
                    })).collect::<Vec<_>>(),
                    "degraded": panel_degraded(tree),
                }),
            );
        }
        serde_json::Value::Object(out)
    }

    pub fn mod_panels(
        &self,
        share_id: &str,
    ) -> std::collections::HashMap<String, serde_json::Value> {
        self.shares
            .get(share_id)
            .map(|s| s.mod_panels.clone())
            .unwrap_or_default()
    }

    /// Named degradation notes for this share's panels
    /// on a text-grid guest face (refs #832).
    pub fn degraded_notes(&self, share_id: &str) -> Vec<String> {
        let Some(share) = self.shares.get(share_id) else {
            return Vec::new();
        };
        let mut out: Vec<String> = Vec::new();
        for tree in share.mod_panels.values() {
            for note in panel_degraded(tree) {
                if !out.contains(&note) {
                    out.push(note);
                }
            }
        }
        out
    }

    pub fn share_ids(&self) -> Vec<String> {
        self.shares.keys().cloned().collect()
    }

    pub fn included_mod_names(&self, share_id: &str) -> Vec<String> {
        self.shares
            .get(share_id)
            .map(|s| {
                s.descriptor
                    .included_mods
                    .iter()
                    .map(|m| m.name.clone())
                    .collect()
            })
            .unwrap_or_default()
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
                // Accept-before-snapshot: a pending named
                // member may hello (so the invite can be
                // shown/accepted) but sees no panes.
                if !guest.accepted && verb != GuestVerb::Hello {
                    return Err(ShareError::Denied);
                }
                // Role/kind gate (refs #832), checked only
                // after the token proved valid so a named
                // refusal never oracles a bad token.
                if !verb.allowed_for(guest.role, guest.kind, guest.agent_for.as_deref()) {
                    return Err(ShareError::Refused(verb.refusal(guest.role, guest.kind)));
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
                    role: guest.role,
                    kind: guest.kind,
                    agent_for: guest.agent_for.clone(),
                });
            }
        }
        Err(ShareError::Denied)
    }

    /// Participant mark (caller authorized verb + pane).
    pub fn add_mark(
        &mut self,
        share_id: &str,
        guest_id: &str,
        pane: &str,
        x: u16,
        y: u16,
        note: Option<String>,
        now_ms: u64,
    ) -> Result<(), ShareError> {
        if note
            .as_deref()
            .is_some_and(|n| n.chars().count() > MAX_MARK_NOTE_CHARS)
        {
            return Err(ShareError::BadDescriptor("mark note too long".into()));
        }
        if let Some(note) = note.as_deref() {
            check_guest_text("mark note", note, false)?;
        }
        let share = self
            .shares
            .get_mut(share_id)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
        let (label, color) = share
            .guests
            .iter()
            .find(|g| g.id == guest_id)
            .map(|g| (g.label.clone(), g.color.clone()))
            .ok_or_else(|| ShareError::NoSuchGuest(guest_id.to_string()))?;
        if share.marks.len() >= MAX_MARKS {
            share.marks.remove(0);
        }
        share.marks.push(Mark {
            guest_id: guest_id.to_string(),
            label,
            color,
            pane: pane.to_string(),
            x,
            y,
            note,
            at_ms: now_ms,
        });
        Ok(())
    }

    pub fn clear_marks(&mut self, share_id: &str, guest_id: &str) {
        if let Some(share) = self.shares.get_mut(share_id) {
            share.marks.retain(|m| m.guest_id != guest_id);
        }
    }

    pub fn marks(&self, share_id: &str) -> Vec<Mark> {
        self.shares
            .get(share_id)
            .map(|s| s.marks.clone())
            .unwrap_or_default()
    }

    /// Participant `?ask` to their own bound agent. The
    /// ask is stored per participant; only that
    /// participant and their bound agent can read it.
    pub fn add_ask(
        &mut self,
        share_id: &str,
        guest_id: &str,
        text: &str,
        now_ms: u64,
    ) -> Result<String, ShareError> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_ASK_CHARS {
            return Err(ShareError::BadDescriptor("ask text".into()));
        }
        check_guest_text("ask text", text, true)?;
        self.next_ask += 1;
        let id = format!("ask-{}", self.next_ask);
        let share = self
            .shares
            .get_mut(share_id)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
        if share.asks.len() >= MAX_ASKS {
            share.asks.remove(0);
        }
        share.asks.push(Ask {
            id: id.clone(),
            from_guest: guest_id.to_string(),
            text: text.to_string(),
            answer: None,
            at_ms: now_ms,
        });
        Ok(id)
    }

    /// Asks visible to one guest: a participant sees
    /// their own thread; a bound agent sees its human's.
    /// Everyone else (Viewer, other guests, owner) sees
    /// none — there is no owner read path by construction.
    pub fn asks_for(&self, share_id: &str, auth: &Authorized) -> Vec<Ask> {
        let owner = match auth.kind {
            GuestKind::Human => Some(auth.guest_id.as_str()),
            GuestKind::Agent => auth.agent_for.as_deref(),
        };
        let Some(owner) = owner else {
            return Vec::new();
        };
        if auth.kind == GuestKind::Human && auth.role != GuestRole::Participant {
            return Vec::new();
        }
        self.shares
            .get(share_id)
            .map(|s| {
                s.asks
                    .iter()
                    .filter(|a| a.from_guest == owner)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Bound agent answers one of its human's asks.
    /// Answering another participant's ask is refused.
    pub fn answer_ask(
        &mut self,
        share_id: &str,
        auth: &Authorized,
        ask_id: &str,
        text: &str,
    ) -> Result<(), ShareError> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_ASK_CHARS {
            return Err(ShareError::BadDescriptor("answer text".into()));
        }
        check_guest_text("answer text", text, true)?;
        let owner = auth.agent_for.as_deref().ok_or_else(|| {
            ShareError::Refused(GuestVerb::AskAnswer.refusal(auth.role, auth.kind))
        })?;
        let share = self
            .shares
            .get_mut(share_id)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
        let ask = share
            .asks
            .iter_mut()
            .find(|a| a.id == ask_id && a.from_guest == owner)
            .ok_or(ShareError::Denied)?;
        ask.answer = Some(text.to_string());
        Ok(())
    }

    /// Participant invokes a declared mod action. The
    /// daemon checks the stored action descriptor
    /// (refs #832 1b) before queueing for host QuickJS
    /// dispatch: mod included, descriptor declared,
    /// descriptor role carried by this guest, effect
    /// `mod` only (pane-input/desktop/owner/exec refused
    /// by name), confirm satisfied. Guest code never
    /// runs; dispatch wiring is the host-surface slice,
    /// queued clicks drain via owner `mod.clicks`.
    #[allow(clippy::too_many_arguments)]
    pub fn queue_mod_click(
        &mut self,
        share_id: &str,
        guest_id: &str,
        role: GuestRole,
        mod_name: &str,
        action: &str,
        confirmed: bool,
        now_ms: u64,
    ) -> Result<(), ShareError> {
        let share = self
            .shares
            .get_mut(share_id)
            .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
        if !share
            .descriptor
            .included_mods
            .iter()
            .any(|m| m.name == mod_name)
        {
            return Err(ShareError::Refused(format!(
                "refused: mod {mod_name} is not included in this share"
            )));
        }
        let descriptor = share
            .mod_panel_meta
            .get(mod_name)
            .and_then(|(_, ds)| ds.iter().find(|d| d.id == action).cloned());
        let Some(descriptor) = descriptor else {
            return Err(ShareError::Refused(format!(
                "refused: action {action} is not declared by mod {mod_name}"
            )));
        };
        let role_ok = match descriptor.role.as_str() {
            "viewer" => true,
            "participant" => role == GuestRole::Participant,
            other => {
                return Err(ShareError::Refused(format!(
                    "refused: action {action} needs role {other}, not available to guests"
                )))
            }
        };
        if !role_ok {
            return Err(ShareError::Refused(format!(
                "refused: action {action} needs {} (you are {})",
                descriptor.role,
                role.name()
            )));
        }
        if descriptor.effect != "mod" {
            return Err(ShareError::Refused(format!(
                "refused: action {action} effect {} is not guest-invokable (mod-local only)",
                descriptor.effect
            )));
        }
        if descriptor.confirm && !confirmed {
            return Err(ShareError::Refused(format!(
                "refused: action {action} needs confirm first"
            )));
        }
        if share.mod_clicks.len() >= MAX_MOD_CLICKS {
            share.mod_clicks.remove(0);
        }
        share.mod_clicks.push(ModClick {
            guest_id: guest_id.to_string(),
            mod_name: mod_name.to_string(),
            action: action.to_string(),
            at_ms: now_ms,
        });
        Ok(())
    }

    /// Host side drains queued participant mod clicks to
    /// dispatch to the mods' QuickJS handlers.
    pub fn drain_mod_clicks(&mut self, share_id: &str) -> Vec<ModClick> {
        self.shares
            .get_mut(share_id)
            .map(|s| std::mem::take(&mut s.mod_clicks))
            .unwrap_or_default()
    }

    /// Drain only one mod's queued clicks (dispatch loop
    /// must never drop another mod's clicks).
    pub fn drain_mod_clicks_for(
        &mut self,
        share_id: &str,
        mod_name: &str,
    ) -> Vec<ModClick> {
        let Some(share) = self.shares.get_mut(share_id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        share.mod_clicks.retain(|click| {
            if click.mod_name == mod_name {
                out.push(click.clone());
                false
            } else {
                true
            }
        });
        out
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

#[cfg(windows)]
fn fill_entropy(buf: &mut [u8; 32]) -> Result<(), ShareError> {
    // RtlGenRandom (advapi32 SystemFunction036): OS
    // CSPRNG, no extra dependency (refs #723).
    #[link(name = "advapi32")]
    extern "system" {
        fn SystemFunction036(buf: *mut u8, len: u32) -> u8;
    }
    let ok = unsafe { SystemFunction036(buf.as_mut_ptr(), buf.len() as u32) };
    if ok != 0 { Ok(()) } else { Err(ShareError::EntropyUnavailable) }
}

#[cfg(not(any(unix, windows)))]
fn fill_entropy(_buf: &mut [u8; 32]) -> Result<(), ShareError> {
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
            // Named refusal for a proven Viewer (refs
            // #832), never silently dropped.
            match store.authorize(&token, verb, Some("a"), 2_000) {
                Err(ShareError::Refused(why)) => {
                    assert!(why.starts_with("refused:"), "{verb:?}: {why}")
                }
                other => panic!("{verb:?} must be refused for a Viewer, got {other:?}"),
            }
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
        // No input, no ask, no handover for the agent
        // guest: named refusal, never silently dropped
        // (refs #832). An unbound agent cannot poll either.
        for verb in [
            GuestVerb::Input,
            GuestVerb::Ask,
            GuestVerb::Handover,
            GuestVerb::AskPoll,
            GuestVerb::ModClick,
            GuestVerb::Desktop,
        ] {
            match store.authorize(&token, verb, Some("a"), 1) {
                Err(ShareError::Refused(why)) => {
                    assert!(why.starts_with("refused:"), "{why}")
                }
                other => panic!("{verb:?} should be refused by name, got {other:?}"),
            }
        }
        // Participant parses (refs #832); Editor still
        // does not parse into a lesser role.
        assert_eq!(
            GuestRole::parse("participant").unwrap(),
            GuestRole::Participant
        );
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

    #[cfg(any(unix, windows))]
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

// ---- Slice 1b: daemon owner socket + owner verbs ----
//
// The owner socket is same-machine, owner-only (0600),
// and speaks one JSON object per line. It is a separate
// surface from the guest endpoint: guest verbs presented
// here are errors, and owner verbs presented by a guest
// are denied in `authorize` (which stays Viewer-only
// regardless of any stored role until the Participant
// slice explicitly opens verbs per role). Snapshot/diff
// payloads in the guest slice must be built only from
// descriptor membership, never guest-supplied pane lists.

/// Owner summary of one share. No token material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareSummary {
    pub share_id: String,
    pub tab_id: String,
    pub name: String,
    pub panes: Vec<String>,
    pub revision: u64,
    pub guests: usize,
}

impl ShareStore {
    pub fn list_shares(&self, now_ms: u64) -> Vec<ShareSummary> {
        let mut out: Vec<ShareSummary> = self
            .shares
            .values()
            .map(|s| ShareSummary {
                share_id: s.id.clone(),
                tab_id: s.descriptor.tab_id.clone(),
                name: s.descriptor.name.clone(),
                panes: s.descriptor.panes(),
                revision: s.revision,
                guests: s
                    .guests
                    .iter()
                    .filter(|g| !g.revoked && now_ms < g.expires_at_ms)
                    .count(),
            })
            .collect();
        out.sort_by(|a, b| a.share_id.cmp(&b.share_id));
        out
    }
}

impl TabDescriptor {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "tab_id": self.tab_id,
            "name": self.name,
            "tree": self.tree.to_json(),
            "float_pane": self.float_pane,
            "included_mods": self.included_mods.iter().map(|m| {
                serde_json::json!({"name": m.name, "private": m.private})
            }).collect::<Vec<_>>(),
            "allow_private_mods": self.allow_private_mods,
        })
    }

    pub fn from_json(v: &serde_json::Value) -> Result<Self, ShareError> {
        let bad = |what: &str| ShareError::BadDescriptor(what.to_string());
        let descriptor = TabDescriptor {
            tab_id: v
                .get("tab_id")
                .and_then(|x| x.as_str())
                .ok_or_else(|| bad("tab_id"))?
                .to_string(),
            name: v
                .get("name")
                .and_then(|x| x.as_str())
                .ok_or_else(|| bad("name"))?
                .to_string(),
            tree: PaneTree::from_json(v.get("tree").ok_or_else(|| bad("tree"))?)
                .ok_or_else(|| bad("tree"))?,
            float_pane: match v.get("float_pane") {
                None | Some(serde_json::Value::Null) => None,
                Some(x) => Some(x.as_str().ok_or_else(|| bad("float_pane"))?.to_string()),
            },
            included_mods: match v.get("included_mods") {
                None => Vec::new(),
                Some(x) => x
                    .as_array()
                    .ok_or_else(|| bad("included_mods"))?
                    .iter()
                    .map(|m| {
                        Ok(ModInclusion {
                            name: m
                                .get("name")
                                .and_then(|n| n.as_str())
                                .ok_or_else(|| bad("mod name"))?
                                .to_string(),
                            private: m.get("private").and_then(|p| p.as_bool()).unwrap_or(false),
                        })
                    })
                    .collect::<Result<Vec<_>, ShareError>>()?,
            },
            allow_private_mods: v
                .get("allow_private_mods")
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
        };
        descriptor.validate()?;
        Ok(descriptor)
    }
}

fn owner_ok(id: &serde_json::Value, result: serde_json::Value) -> String {
    serde_json::json!({"id": id, "ok": true, "result": result}).to_string()
}

fn owner_err(id: &serde_json::Value, message: &str) -> String {
    serde_json::json!({"id": id, "ok": false, "error": message}).to_string()
}

/// Handle one owner-socket request line. Pure over the
/// store (clock injected), so the wire verbs are tested
/// without a socket and the socket tests stay thin.
pub fn handle_owner_line(store: &mut ShareStore, line: &str, now_ms: u64) -> String {
    let req: serde_json::Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return owner_err(&serde_json::Value::Null, &format!("bad json: {e}")),
    };
    let id = req.get("id").cloned().unwrap_or(serde_json::Value::Null);
    let verb = req.get("verb").and_then(|v| v.as_str()).unwrap_or("");
    let str_field = |name: &str| req.get(name).and_then(|v| v.as_str()).map(str::to_string);
    // Role for guest.mint / guest.invite (refs #832):
    // default viewer; editor/unknown refused by name.
    let role_field = |req: &serde_json::Value| -> Result<GuestRole, ShareError> {
        match req.get("role").and_then(|v| v.as_str()) {
            None => Ok(GuestRole::Viewer),
            Some(name) => GuestRole::parse(name),
        }
    };
    let result: Result<serde_json::Value, ShareError> = (|| match verb {
        "hello" => {
            let version = req.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
            ShareStore::check_hello_version(version)?;
            Ok(serde_json::json!({"version": TAB_SHARE_PROTOCOL_VERSION}))
        }
        "share.create" => {
            let descriptor = TabDescriptor::from_json(
                req.get("descriptor")
                    .ok_or_else(|| ShareError::BadDescriptor("descriptor".into()))?,
            )?;
            let share_id = store.create_share(descriptor)?;
            Ok(serde_json::json!({"share": share_id, "revision": 1}))
        }
        "share.update" => {
            let share =
                str_field("share").ok_or_else(|| ShareError::BadDescriptor("share".into()))?;
            let descriptor = TabDescriptor::from_json(
                req.get("descriptor")
                    .ok_or_else(|| ShareError::BadDescriptor("descriptor".into()))?,
            )?;
            let change = store.update_share(&share, descriptor)?;
            Ok(serde_json::json!({
                "share": share,
                "revision": change.revision,
                "added": change.added,
                "removed": change.removed,
            }))
        }
        "share.revoke" => {
            let share =
                str_field("share").ok_or_else(|| ShareError::BadDescriptor("share".into()))?;
            store.revoke_share(&share)?;
            Ok(serde_json::json!({"share": share, "revoked": true}))
        }
        "share.list" => Ok(serde_json::json!({
            "shares": store.list_shares(now_ms).iter().map(|s| serde_json::json!({
                "share": s.share_id,
                "tab_id": s.tab_id,
                "name": s.name,
                "panes": s.panes,
                "revision": s.revision,
                "guests": s.guests,
            })).collect::<Vec<_>>()
        })),
        "guest.mint" => {
            let share =
                str_field("share").ok_or_else(|| ShareError::BadDescriptor("share".into()))?;
            let label = str_field("label").unwrap_or_else(|| "guest".into());
            let kind = match str_field("kind").as_deref() {
                Some("agent") => GuestKind::Agent,
                Some("human") | None => GuestKind::Human,
                Some(other) => {
                    return Err(ShareError::BadDescriptor(format!("guest kind {other}")));
                }
            };
            let ttl_ms = req
                .get("ttl_ms")
                .and_then(|v| v.as_u64())
                .unwrap_or(DEFAULT_GUEST_TTL_MS);
            let require_accept = req
                .get("require_accept")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let role = role_field(&req)?;
            let agent_for = str_field("agent_for");
            let (guest_id, token) = store.mint_guest_role(
                &share,
                &label,
                kind,
                role,
                agent_for.as_deref(),
                ttl_ms,
                now_ms,
                require_accept,
            )?;
            // Token shown once, to the owner, over the
            // owner-only socket. Never listed again. The
            // label may bind a named member identity for
            // a later accept-before-snapshot step; that
            // accept UI is not part of #735.
            Ok(serde_json::json!({
                "share": share,
                "guest": guest_id,
                "token": token,
                "role": role.name(),
                "kind": kind.name(),
                "expires_at_ms": now_ms.saturating_add(ttl_ms),
                "accepted": !require_accept,
            }))
        }
        "mod.panel" => {
            let share =
                str_field("share").ok_or_else(|| ShareError::BadDescriptor("share".into()))?;
            let mod_name =
                str_field("mod").ok_or_else(|| ShareError::BadDescriptor("mod".into()))?;
            let panel = req
                .get("panel")
                .cloned()
                .ok_or_else(|| ShareError::BadDescriptor("panel".into()))?;
            let revision = store.set_mod_panel(&share, &mod_name, panel)?;
            Ok(serde_json::json!({
                "share": share, "mod": mod_name,
                "relayed": true, "revision": revision,
            }))
        }
        "guest.invite" => {
            // Mint + package as an invite the guest can
            // join from a file/env (token off argv) or QR.
            // Local invite names the guest socket; LAN
            // invite (host:port + cert fingerprint) lands
            // with the network transport slice.
            let share =
                str_field("share").ok_or_else(|| ShareError::BadDescriptor("share".into()))?;
            let label = str_field("label").unwrap_or_else(|| "guest".into());
            let kind = match str_field("kind").as_deref() {
                Some("agent") => GuestKind::Agent,
                Some("human") | None => GuestKind::Human,
                Some(other) => {
                    return Err(ShareError::BadDescriptor(format!("guest kind {other}")));
                }
            };
            let ttl_ms = req
                .get("ttl_ms")
                .and_then(|v| v.as_u64())
                .unwrap_or(DEFAULT_GUEST_TTL_MS);
            let require_accept = req
                .get("require_accept")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let socket =
                str_field("socket").ok_or_else(|| ShareError::BadDescriptor("socket".into()))?;
            let role = role_field(&req)?;
            let agent_for = str_field("agent_for");
            let (guest_id, token) = store.mint_guest_role(
                &share,
                &label,
                kind,
                role,
                agent_for.as_deref(),
                ttl_ms,
                now_ms,
                require_accept,
            )?;
            let invite = format_local_tab_invite(&share, &socket, &token);
            Ok(serde_json::json!({
                "share": share,
                "guest": guest_id,
                "invite": invite,
                "qr": crate::sharing::qr_lines(&invite),
                "role": role.name(),
                "kind": kind.name(),
                "expires_at_ms": now_ms.saturating_add(ttl_ms),
                "accepted": !require_accept,
            }))
        }
        "guest.accept" => {
            let share =
                str_field("share").ok_or_else(|| ShareError::BadDescriptor("share".into()))?;
            let guest =
                str_field("guest").ok_or_else(|| ShareError::BadDescriptor("guest".into()))?;
            store.accept_guest(&share, &guest)?;
            Ok(serde_json::json!({"share": share, "guest": guest, "accepted": true}))
        }
        "guest.revoke" => {
            let share =
                str_field("share").ok_or_else(|| ShareError::BadDescriptor("share".into()))?;
            let guest =
                str_field("guest").ok_or_else(|| ShareError::BadDescriptor("guest".into()))?;
            store.revoke_guest(&share, &guest)?;
            Ok(serde_json::json!({"share": share, "guest": guest, "revoked": true}))
        }
        "share.roster" => {
            let share =
                str_field("share").ok_or_else(|| ShareError::BadDescriptor("share".into()))?;
            let roster = store.roster(&share, now_ms)?;
            Ok(serde_json::json!({
                "share": share,
                "roster": roster.iter().map(|r| serde_json::json!({
                    "guest": r.guest_id,
                    "label": r.label,
                    "kind": r.kind.name(),
                    "role": r.role.name(),
                    "color": r.color,
                    "expires_at_ms": r.expires_at_ms,
                })).collect::<Vec<_>>(),
                "marks": marks_json(&store.marks(&share)),
            }))
        }
        "mod.clicks" => {
            // Host drains participant-declared mod actions
            // to dispatch to QuickJS handlers host-side.
            let share =
                str_field("share").ok_or_else(|| ShareError::BadDescriptor("share".into()))?;
            let clicks = store.drain_mod_clicks(&share);
            Ok(serde_json::json!({
                "share": share,
                "clicks": clicks.iter().map(|c| serde_json::json!({
                    "guest": c.guest_id, "mod": c.mod_name,
                    "action": c.action, "at_ms": c.at_ms,
                })).collect::<Vec<_>>()
            }))
        }
        // ?ask belongs to the guest and their own agent:
        // the owner socket has no read/answer path, by name.
        "ask" | "ask.list" | "ask.poll" | "ask.answer" => Err(ShareError::Refused(
            "refused: ?ask goes to the guest's own agent; the owner cannot read or answer it"
                .into(),
        )),
        // Guest verbs do not belong on the owner socket,
        // and unknown verbs are errors, never ignored.
        "snapshot" | "diff" | "pointer" | "roster" => Err(ShareError::BadDescriptor(format!(
            "guest verb {verb} on the owner socket"
        ))),
        other => Err(ShareError::BadDescriptor(format!("unknown verb {other}"))),
    })();
    match result {
        Ok(value) => owner_ok(&id, value),
        Err(e) => owner_err(&id, &e.to_string()),
    }
}

/// Default owner socket: beside the headless socket for
/// the session, `<session>.tabshare.sock`.
pub fn default_owner_socket_path(session: Option<&str>) -> Result<std::path::PathBuf, String> {
    let headless = crate::headless::default_socket_path(session)?;
    let stem = headless
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("default")
        .to_string();
    Ok(headless.with_file_name(format!("{stem}.tabshare.sock")))
}

#[cfg(unix)]
pub mod owner_socket {
    use super::*;
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    const LINE_LIMIT: u64 = 1024 * 1024;

    fn now_ms() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    /// Probe an existing socket with hello and report the
    /// daemon version it answers, if any.
    fn probe_version(path: &Path) -> Option<u64> {
        let mut stream = UnixStream::connect(path).ok()?;
        stream
            .set_read_timeout(Some(std::time::Duration::from_millis(500)))
            .ok()?;
        let hello = serde_json::json!({
            "id": 0, "verb": "hello", "version": TAB_SHARE_PROTOCOL_VERSION
        })
        .to_string();
        writeln!(stream, "{hello}").ok()?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).ok()?;
        let v: serde_json::Value = serde_json::from_str(&line).ok()?;
        v.get("result")?.get("version")?.as_u64()
    }

    /// Bind the owner socket following `decide_socket_claim`:
    /// bind first (no probe race), on AddrInUse probe —
    /// live same-version refuses (use existing), live
    /// other-version is a mismatch, unanswered is stale
    /// and recovered. Chmod 0600 before serving.
    pub fn bind_owner_socket(path: &Path) -> Result<UnixListener, String> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("tab-share daemon: create {}: {e}", parent.display()))?;
            if parent.file_name().and_then(|n| n.to_str()) == Some("herdr-rtui") {
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let listener = match UnixListener::bind(path) {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                let probe = match probe_version(path) {
                    Some(version) => SocketProbe::Live { version },
                    None if UnixStream::connect(path).is_ok() => {
                        // Something answers but not our hello:
                        // treat as a live other-version daemon.
                        SocketProbe::Live { version: 0 }
                    }
                    None => SocketProbe::Stale,
                };
                match decide_socket_claim(probe) {
                    SocketClaim::RecoverStale => {
                        std::fs::remove_file(path).map_err(|e| {
                            format!("tab-share daemon: remove stale {}: {e}", path.display())
                        })?;
                        UnixListener::bind(path).map_err(|e| {
                            format!("tab-share daemon: bind {}: {e}", path.display())
                        })?
                    }
                    SocketClaim::UseExisting => {
                        return Err(format!(
                            "tab-share daemon: {} is already served by a live daemon; use it, refusing to steal it",
                            path.display()
                        ));
                    }
                    SocketClaim::VersionMismatch { found } => {
                        return Err(format!(
                            "tab-share daemon: {} is served by protocol version {found}, this build speaks {TAB_SHARE_PROTOCOL_VERSION}; not stealing it",
                            path.display()
                        ));
                    }
                    SocketClaim::Claim => unreachable!("probe was not absent"),
                }
            }
            Err(e) => {
                return Err(format!("tab-share daemon: bind {}: {e}", path.display()));
            }
        };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("tab-share daemon: chmod 0600 {}: {e}", path.display()))?;
        Ok(listener)
    }

    fn serve_connection(stream: UnixStream, store: Arc<Mutex<ShareStore>>) {
        let Ok(read_half) = stream.try_clone() else {
            return;
        };
        let mut writer = stream;
        let mut reader = BufReader::new(read_half);
        let mut line = String::new();
        loop {
            line.clear();
            // Per-line cap, reset every request.
            let read = reader.by_ref().take(LINE_LIMIT + 1).read_line(&mut line);
            match read {
                Ok(0) | Err(_) => return,
                Ok(_) if line.len() as u64 > LINE_LIMIT => return,
                Ok(_) => {
                    let response = {
                        let mut guard = store.lock().unwrap();
                        handle_owner_line(&mut guard, line.trim(), now_ms())
                    };
                    if writeln!(writer, "{response}").is_err() {
                        return;
                    }
                }
            }
        }
    }

    /// Serve owner connections until the listener errors.
    /// One thread per connection; the store lock is held
    /// only for one request line.
    pub fn serve_owner(
        listener: UnixListener,
        store: Arc<Mutex<ShareStore>>,
    ) -> Result<(), String> {
        for stream in listener.incoming() {
            let stream = stream.map_err(|e| format!("tab-share daemon: accept: {e}"))?;
            let store = Arc::clone(&store);
            std::thread::spawn(move || serve_connection(stream, store));
        }
        Ok(())
    }

    /// Bind + serve, removing the socket file on exit so
    /// a successor binds cleanly. Restart ends shares:
    /// the store is created fresh here, in memory only.
    pub fn run_owner_daemon(path: PathBuf) -> Result<(), String> {
        let listener = bind_owner_socket(&path)?;
        let store = Arc::new(Mutex::new(ShareStore::new()));
        let result = serve_owner(listener, store);
        let _ = std::fs::remove_file(&path);
        result
    }
}

#[cfg(all(test, unix))]
mod owner_tests {
    use super::owner_socket::*;
    use super::*;
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};

    fn descriptor_json() -> serde_json::Value {
        serde_json::json!({
            "tab_id": "tab-1", "name": "work",
            "tree": {"row": [[0.5, {"leaf": "a"}], [0.5, {"leaf": "b"}]]},
            "float_pane": null, "included_mods": [], "allow_private_mods": false
        })
    }

    fn call(stream: &mut UnixStream, req: serde_json::Value) -> serde_json::Value {
        writeln!(stream, "{req}").unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        serde_json::from_str(&line).unwrap()
    }

    #[test]
    fn owner_verbs_over_real_socket_735() {
        let dir = std::env::temp_dir().join(format!("tabshare-735-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("owner.sock");
        let listener = bind_owner_socket(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "owner socket must be owner-only");
        // Live socket refused, not stolen.
        assert!(bind_owner_socket(&path).is_err());

        let store = Arc::new(Mutex::new(ShareStore::new()));
        let serve_store = Arc::clone(&store);
        std::thread::spawn(move || {
            let _ = serve_owner(listener, serve_store);
        });

        let mut s = UnixStream::connect(&path).unwrap();
        let hello = call(
            &mut s,
            serde_json::json!({"id":1,"verb":"hello","version":1}),
        );
        assert_eq!(hello["result"]["version"], 1);
        let bad_hello = call(
            &mut s,
            serde_json::json!({"id":2,"verb":"hello","version":99}),
        );
        assert_eq!(bad_hello["ok"], false);

        let created = call(
            &mut s,
            serde_json::json!({"id":3,"verb":"share.create","descriptor":descriptor_json()}),
        );
        assert_eq!(created["ok"], true, "{created}");
        let share = created["result"]["share"].as_str().unwrap().to_string();

        let minted = call(
            &mut s,
            serde_json::json!({"id":4,"verb":"guest.mint","share":share,"label":"alice","kind":"agent"}),
        );
        assert_eq!(minted["ok"], true, "{minted}");
        assert_eq!(minted["result"]["kind"], "agent");
        assert_eq!(minted["result"]["role"], "viewer");
        let token = minted["result"]["token"].as_str().unwrap().to_string();
        let guest = minted["result"]["guest"].as_str().unwrap().to_string();
        // The minted token authorizes as Viewer in the store.
        {
            let guard = store.lock().unwrap();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64;
            assert!(guard
                .authorize(&token, GuestVerb::Pointer, Some("a"), now)
                .is_ok());
            match guard.authorize(&token, GuestVerb::Input, Some("a"), now) {
                Err(ShareError::Refused(why)) => {
                    assert!(why.contains("cannot type"), "{why}")
                }
                other => panic!("agent input must be refused by name, got {other:?}"),
            }
        }

        // List/roster carry no token material.
        let list = call(&mut s, serde_json::json!({"id":5,"verb":"share.list"}));
        assert_eq!(
            list["result"]["shares"][0]["panes"],
            serde_json::json!(["a", "b"])
        );
        assert!(!list.to_string().contains(&token));
        let roster = call(
            &mut s,
            serde_json::json!({"id":6,"verb":"share.roster","share":share}),
        );
        assert_eq!(roster["result"]["roster"][0]["label"], "alice");
        assert!(!roster.to_string().contains(&token));

        // Guest verbs and unknown verbs are errors here.
        for verb in ["snapshot", "pointer", "whatever"] {
            let r = call(&mut s, serde_json::json!({"id":7,"verb":verb}));
            assert_eq!(r["ok"], false, "{verb} must error on owner socket");
        }
        // Bad descriptor over the wire is refused.
        let mut bad = descriptor_json();
        bad["tree"] = serde_json::json!({"row": [[0.5, {"leaf": "a"}], [0.5, {"leaf": "a"}]]});
        let r = call(
            &mut s,
            serde_json::json!({"id":8,"verb":"share.create","descriptor":bad}),
        );
        assert_eq!(r["ok"], false);

        // Live update, then per-guest revoke, then share revoke.
        let mut updated = descriptor_json();
        updated["tree"] = serde_json::json!({"leaf": "a"});
        let r = call(
            &mut s,
            serde_json::json!({"id":9,"verb":"share.update","share":share,"descriptor":updated}),
        );
        assert_eq!(r["result"]["removed"], serde_json::json!(["b"]));
        assert_eq!(r["result"]["revision"], 2);
        let r = call(
            &mut s,
            serde_json::json!({"id":10,"verb":"guest.revoke","share":share,"guest":guest}),
        );
        assert_eq!(r["ok"], true);
        let roster = call(
            &mut s,
            serde_json::json!({"id":11,"verb":"share.roster","share":share}),
        );
        assert_eq!(roster["result"]["roster"].as_array().unwrap().len(), 0);
        let r = call(
            &mut s,
            serde_json::json!({"id":12,"verb":"share.revoke","share":share}),
        );
        assert_eq!(r["ok"], true);
        let list = call(&mut s, serde_json::json!({"id":13,"verb":"share.list"}));
        assert_eq!(list["result"]["shares"].as_array().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_owner_socket_recovered_735() {
        let dir = std::env::temp_dir().join(format!("tabshare-735-stale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("owner.sock");
        // Bind then drop: stale socket file remains.
        drop(bind_owner_socket(&path).unwrap());
        let listener = bind_owner_socket(&path).expect("stale socket recovered");
        drop(listener);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn descriptor_json_roundtrip_735() {
        let d = TabDescriptor::from_json(&descriptor_json()).unwrap();
        assert_eq!(d.panes(), vec!["a".to_string(), "b".to_string()]);
        let again = TabDescriptor::from_json(&d.to_json()).unwrap();
        assert_eq!(d, again);
        assert!(default_owner_socket_path(Some("work-1"))
            .unwrap()
            .to_string_lossy()
            .ends_with("work-1.tabshare.sock"));
        assert!(default_owner_socket_path(Some("../../etc")).is_err());
    }
}

#[cfg(test)]
mod accept_tests {
    use super::*;

    #[test]
    fn named_member_accept_before_snapshot_735() {
        let mut store = ShareStore::new();
        let descriptor = TabDescriptor {
            tab_id: "tab-1".into(),
            name: "work".into(),
            tree: PaneTree::leaf("a"),
            float_pane: None,
            included_mods: Vec::new(),
            allow_private_mods: false,
        };
        let share = store.create_share(descriptor).unwrap();
        let (guest, token) = store
            .mint_guest_with_token_role(
                &share,
                "member-alice",
                GuestKind::Human,
                GuestRole::Viewer,
                None,
                60_000,
                0,
                &[5u8; 32],
                true,
            )
            .unwrap();
        // Pending: hello only, no snapshot/pointer/roster.
        assert!(store.authorize(&token, GuestVerb::Hello, None, 1).is_ok());
        for verb in [GuestVerb::Snapshot, GuestVerb::Diff, GuestVerb::Roster] {
            assert_eq!(
                store.authorize(&token, verb, None, 1),
                Err(ShareError::Denied)
            );
        }
        assert_eq!(
            store.authorize(&token, GuestVerb::Pointer, Some("a"), 1),
            Err(ShareError::Denied)
        );
        // Accept opens Viewer verbs; raw invite needs none.
        store.accept_guest(&share, &guest).unwrap();
        assert!(store
            .authorize(&token, GuestVerb::Snapshot, None, 1)
            .is_ok());
        let (_g2, raw) = store
            .mint_guest_with_token(&share, "raw", GuestKind::Human, 60_000, 0, &[6u8; 32])
            .unwrap();
        assert!(store.authorize(&raw, GuestVerb::Snapshot, None, 1).is_ok());
    }
}

// ---- Slice 1c: guest protocol (local endpoint) ----
//
// Guest endpoint is a separate socket from the owner
// socket. First line must be hello {version, token};
// the session then re-authorizes every verb against
// current share state, so revoke/expire/membership
// changes bite immediately. Snapshot/diff payloads are
// built only from descriptor membership — a pane source
// may know other panes, they never enter the payload.
// LAN/tailnet invite transport wraps this same protocol
// in a later slice; local socket is the first endpoint.

/// Where pane text comes from. The daemon wires this to
/// hc reads; tests use a map. Returning None renders the
/// pane as unavailable, never invented content.
pub trait PaneSource {
    fn read_pane(&self, pane: &str) -> Option<String>;
}

impl PaneSource for std::collections::HashMap<String, String> {
    fn read_pane(&self, pane: &str) -> Option<String> {
        self.get(pane).cloned()
    }
}

/// One guest connection's state: who it proved to be at
/// hello, and what it was last sent (for diffs).
pub struct GuestSession {
    token: String,
    share_id: String,
    guest_id: String,
    last_revision: u64,
    last_panes: std::collections::HashMap<String, Option<String>>,
    /// Face capabilities declared at hello (refs #832):
    /// e.g. point/mark/ask/actions/tone. Empty = legacy
    /// face, everything allowed it could do before; a
    /// declared list missing `actions` gets mod.click
    /// refused by name (honest degradation).
    capabilities: Vec<String>,
}

fn guest_err(id: &serde_json::Value) -> String {
    // One denial shape for guests: no probing oracle.
    serde_json::json!({"id": id, "ok": false, "error": "denied"}).to_string()
}

fn guest_refused(id: &serde_json::Value, why: &str) -> String {
    // Named refusal, only for a proven guest (refs #832).
    serde_json::json!({"id": id, "ok": false, "error": why}).to_string()
}

fn snapshot_payload(
    store: &ShareStore,
    share_id: &str,
    source: &dyn PaneSource,
    now_ms: u64,
    auth: &Authorized,
) -> Result<
    (
        u64,
        serde_json::Value,
        std::collections::HashMap<String, Option<String>>,
    ),
    ShareError,
> {
    let descriptor = store.descriptor(share_id)?;
    let revision = store
        .list_shares(now_ms)
        .iter()
        .find(|s| s.share_id == share_id)
        .map(|s| s.revision)
        .ok_or_else(|| ShareError::NoSuchShare(share_id.to_string()))?;
    let mut panes = serde_json::Map::new();
    let mut sent = std::collections::HashMap::new();
    for pane in descriptor.panes() {
        let text = source.read_pane(&pane);
        panes.insert(
            pane.clone(),
            match &text {
                Some(t) => serde_json::json!({"text": t}),
                None => serde_json::json!({"unavailable": true}),
            },
        );
        sent.insert(pane, text);
    }
    let roster = store.roster(share_id, now_ms)?;
    Ok((
        revision,
        serde_json::json!({
            "revision": revision,
            "descriptor": descriptor.to_json(),
            "panes": panes,
            "roster": roster_json(&roster),
            "mods": store.mod_panels_wire(share_id),
            "marks": marks_json(&store.marks(share_id)),
            // Only this guest's own ?ask thread (or its
            // bound human's); empty for everyone else.
            "asks": asks_json(&store.asks_for(share_id, auth)),
            "role": auth.role.name(),
            "kind": auth.kind.name(),
            "degraded": store.degraded_notes(share_id),
        }),
        sent,
    ))
}

fn marks_json(marks: &[Mark]) -> serde_json::Value {
    serde_json::Value::Array(
        marks
            .iter()
            .map(|m| {
                serde_json::json!({
                    "guest": m.guest_id, "label": m.label, "color": m.color,
                    "pane": m.pane, "x": m.x, "y": m.y,
                    "note": m.note, "at_ms": m.at_ms,
                })
            })
            .collect(),
    )
}

fn asks_json(asks: &[Ask]) -> serde_json::Value {
    serde_json::Value::Array(
        asks.iter()
            .map(|a| {
                serde_json::json!({
                    "id": a.id, "from": a.from_guest, "text": a.text,
                    "answer": a.answer, "at_ms": a.at_ms,
                })
            })
            .collect(),
    )
}

fn roster_json(roster: &[RosterEntry]) -> serde_json::Value {
    serde_json::Value::Array(
        roster
            .iter()
            .map(|r| {
                serde_json::json!({
                    "guest": r.guest_id, "label": r.label,
                    "kind": r.kind.name(), "role": r.role.name(), "color": r.color,
                    "expires_at_ms": r.expires_at_ms,
                    "pointer": r.pointer.as_ref().map(|(pane, x, y, at)| {
                        serde_json::json!({"pane": pane, "x": x, "y": y, "at_ms": at})
                    }),
                })
            })
            .collect(),
    )
}

/// Handle one guest request line. `session` is None
/// until a valid hello; every later verb re-authorizes.
pub fn handle_guest_line(
    store: &mut ShareStore,
    session: &mut Option<GuestSession>,
    source: &dyn PaneSource,
    line: &str,
    now_ms: u64,
) -> String {
    let req: serde_json::Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return guest_err(&serde_json::Value::Null),
    };
    let id = req.get("id").cloned().unwrap_or(serde_json::Value::Null);
    let verb_name = req.get("verb").and_then(|v| v.as_str()).unwrap_or("");
    let verb = GuestVerb::parse(verb_name);

    if session.is_none() {
        if verb != GuestVerb::Hello {
            return guest_err(&id);
        }
        let version = req.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
        if ShareStore::check_hello_version(version).is_err() {
            return guest_err(&id);
        }
        let token = req
            .get("token")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let capabilities: Vec<String> = req
            .get("capabilities")
            .and_then(|v| v.as_array())
            .map(|rows| {
                rows.iter()
                    .filter_map(|r| r.as_str().map(str::to_string))
                    .take(16)
                    .collect()
            })
            .unwrap_or_default();
        return match store.authorize(&token, GuestVerb::Hello, None, now_ms) {
            Ok(auth) => {
                *session = Some(GuestSession {
                    token,
                    share_id: auth.share_id.clone(),
                    guest_id: auth.guest_id.clone(),
                    last_revision: 0,
                    last_panes: std::collections::HashMap::new(),
                    capabilities: capabilities.clone(),
                });
                owner_ok(
                    &id,
                    serde_json::json!({
                        "version": TAB_SHARE_PROTOCOL_VERSION,
                        "share": auth.share_id,
                        "guest": auth.guest_id,
                        "revision": auth.revision,
                        "role": auth.role.name(),
                        "kind": auth.kind.name(),
                        // UiNode protocol (refs #832): what
                        // this daemon/face pair can do, and
                        // what degrades by name.
                        "capabilities": capabilities,
                        "degraded": store.degraded_notes(&auth.share_id),
                    }),
                )
            }
            Err(_) => guest_err(&id),
        };
    }

    let sess = session.as_mut().unwrap();
    store.purge_expired(&sess.share_id.clone(), now_ms);
    // Re-authorize every verb: revoke, expiry, accept
    // state and membership are checked as they are now.
    let pane = req.get("pane").and_then(|v| v.as_str());
    let auth = match store.authorize(&sess.token, verb, pane, now_ms) {
        Ok(a) if a.share_id == sess.share_id && a.guest_id == sess.guest_id => a,
        Err(ShareError::Refused(why)) => return guest_refused(&id, &why),
        _ => return guest_err(&id),
    };
    match verb {
        GuestVerb::Hello => owner_ok(
            &id,
            serde_json::json!({"version": TAB_SHARE_PROTOCOL_VERSION, "revision": auth.revision}),
        ),
        GuestVerb::Snapshot => match snapshot_payload(store, &sess.share_id, source, now_ms, &auth)
        {
            Ok((revision, payload, sent)) => {
                sess.last_revision = revision;
                sess.last_panes = sent;
                owner_ok(&id, payload)
            }
            Err(_) => guest_err(&id),
        },
        GuestVerb::Diff => match snapshot_payload(store, &sess.share_id, source, now_ms, &auth) {
            Ok((revision, payload, sent)) => {
                let mut changed = serde_json::Map::new();
                for (pane, text) in &sent {
                    if sess.last_panes.get(pane) != Some(text) {
                        changed.insert(
                            pane.clone(),
                            match text {
                                Some(t) => serde_json::json!({"text": t}),
                                None => serde_json::json!({"unavailable": true}),
                            },
                        );
                    }
                }
                let removed: Vec<String> = sess
                    .last_panes
                    .keys()
                    .filter(|p| !sent.contains_key(*p))
                    .cloned()
                    .collect();
                let membership_changed = revision != sess.last_revision;
                sess.last_revision = revision;
                sess.last_panes = sent;
                owner_ok(
                    &id,
                    serde_json::json!({
                        "revision": revision,
                        "membership_changed": membership_changed,
                        "descriptor": if membership_changed { payload["descriptor"].clone() } else { serde_json::Value::Null },
                        "changed": changed,
                        "removed": removed,
                        "roster": payload["roster"].clone(),
                        "mods": payload["mods"].clone(),
                        "marks": payload["marks"].clone(),
                        "asks": payload["asks"].clone(),
                    }),
                )
            }
            Err(_) => guest_err(&id),
        },
        GuestVerb::Pointer => {
            let x = req.get("x").and_then(|v| v.as_u64());
            let y = req.get("y").and_then(|v| v.as_u64());
            match (pane, x, y) {
                (Some(pane), Some(x), Some(y)) if x <= u16::MAX as u64 && y <= u16::MAX as u64 => {
                    store.set_pointer(
                        &sess.share_id.clone(),
                        &sess.guest_id.clone(),
                        pane,
                        x as u16,
                        y as u16,
                        now_ms,
                    );
                    owner_ok(
                        &id,
                        serde_json::json!({"pane": pane, "x": x, "y": y, "guest": sess.guest_id}),
                    )
                }
                _ => guest_err(&id),
            }
        }
        GuestVerb::Mark => {
            let x = req.get("x").and_then(|v| v.as_u64());
            let y = req.get("y").and_then(|v| v.as_u64());
            let note = req.get("note").and_then(|v| v.as_str()).map(str::to_string);
            match (pane, x, y) {
                (Some(pane), Some(x), Some(y)) if x <= u16::MAX as u64 && y <= u16::MAX as u64 => {
                    match store.add_mark(
                        &sess.share_id.clone(),
                        &sess.guest_id.clone(),
                        pane,
                        x as u16,
                        y as u16,
                        note,
                        now_ms,
                    ) {
                        Ok(()) => owner_ok(
                            &id,
                            serde_json::json!({"pane": pane, "x": x, "y": y, "guest": sess.guest_id}),
                        ),
                        Err(ShareError::Refused(why)) => guest_refused(&id, &why),
                        Err(e) => guest_refused(&id, &e.to_string()),
                    }
                }
                _ => guest_err(&id),
            }
        }
        GuestVerb::MarkClear => {
            store.clear_marks(&sess.share_id.clone(), &sess.guest_id.clone());
            owner_ok(&id, serde_json::json!({"cleared": true}))
        }
        GuestVerb::Ask => {
            let text = req.get("text").and_then(|v| v.as_str()).unwrap_or("");
            match store.add_ask(&sess.share_id.clone(), &sess.guest_id.clone(), text, now_ms) {
                Ok(ask_id) => owner_ok(
                    &id,
                    serde_json::json!({
                        "ask": ask_id,
                        // Named routing: guest's own agent,
                        // never the owner's, never a pane.
                        "to": "your own agent",
                    }),
                ),
                Err(e) => guest_refused(&id, &e.to_string()),
            }
        }
        GuestVerb::AskPoll => owner_ok(
            &id,
            serde_json::json!({"asks": asks_json(&store.asks_for(&sess.share_id, &auth))}),
        ),
        GuestVerb::AskAnswer => {
            let ask_id = req.get("ask").and_then(|v| v.as_str()).unwrap_or("");
            let text = req.get("text").and_then(|v| v.as_str()).unwrap_or("");
            match store.answer_ask(&sess.share_id.clone(), &auth, ask_id, text) {
                Ok(()) => owner_ok(&id, serde_json::json!({"ask": ask_id, "answered": true})),
                Err(ShareError::Refused(why)) => guest_refused(&id, &why),
                Err(_) => guest_err(&id),
            }
        }
        GuestVerb::ModClick => {
            if !sess.capabilities.is_empty()
                && !sess.capabilities.iter().any(|c| c == "actions")
            {
                return guest_refused(
                    &id,
                    "refused: this face did not declare the actions capability",
                );
            }
            let mod_name = req.get("mod").and_then(|v| v.as_str()).unwrap_or("");
            let action = req.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let confirmed = req
                .get("confirm")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match store.queue_mod_click(
                &sess.share_id.clone(),
                &sess.guest_id.clone(),
                auth.role,
                mod_name,
                action,
                confirmed,
                now_ms,
            ) {
                Ok(()) => owner_ok(
                    &id,
                    serde_json::json!({"mod": mod_name, "action": action, "queued": true}),
                ),
                Err(ShareError::Refused(why)) => guest_refused(&id, &why),
                Err(_) => guest_err(&id),
            }
        }
        GuestVerb::Roster => match store.roster(&sess.share_id, now_ms) {
            Ok(roster) => owner_ok(&id, serde_json::json!({"roster": roster_json(&roster)})),
            Err(_) => guest_err(&id),
        },
        _ => guest_err(&id),
    }
}

/// Default guest socket: beside the owner socket,
/// `<session>.tabshare-guest.sock`. Local only in this
/// slice; LAN/tailnet invite transport is later and
/// never public by default.
pub fn default_guest_socket_path(session: Option<&str>) -> Result<std::path::PathBuf, String> {
    let owner = default_owner_socket_path(session)?;
    let name = owner
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("default.tabshare.sock")
        .replace(".tabshare.sock", ".tabshare-guest.sock");
    Ok(owner.with_file_name(name))
}

#[cfg(unix)]
pub mod guest_socket {
    use super::*;
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::{Arc, Mutex};

    const LINE_LIMIT: u64 = 1024 * 1024;

    fn now_ms() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    /// Bind the local guest socket with the same
    /// lifecycle rules as the owner socket.
    pub fn bind_guest_socket(path: &std::path::Path) -> Result<UnixListener, String> {
        owner_socket::bind_owner_socket(path)
    }

    pub fn serve_guest(
        listener: UnixListener,
        store: Arc<Mutex<ShareStore>>,
        source: Arc<dyn PaneSource + Send + Sync>,
    ) -> Result<(), String> {
        for stream in listener.incoming() {
            let stream = stream.map_err(|e| format!("tab-share guest: accept: {e}"))?;
            let store = Arc::clone(&store);
            let source = Arc::clone(&source);
            std::thread::spawn(move || serve_guest_connection(stream, store, source));
        }
        Ok(())
    }

    fn serve_guest_connection(
        stream: UnixStream,
        store: Arc<Mutex<ShareStore>>,
        source: Arc<dyn PaneSource + Send + Sync>,
    ) {
        let Ok(read_half) = stream.try_clone() else {
            return;
        };
        let mut writer = stream;
        let mut reader = BufReader::new(read_half);
        let mut session: Option<GuestSession> = None;
        let mut line = String::new();
        loop {
            line.clear();
            let read = reader.by_ref().take(LINE_LIMIT + 1).read_line(&mut line);
            match read {
                Ok(0) | Err(_) => return,
                Ok(_) if line.len() as u64 > LINE_LIMIT => return,
                Ok(_) => {
                    let response = {
                        let mut guard = store.lock().unwrap();
                        handle_guest_line(
                            &mut guard,
                            &mut session,
                            source.as_ref(),
                            line.trim(),
                            now_ms(),
                        )
                    };
                    if writeln!(writer, "{response}").is_err() {
                        return;
                    }
                }
            }
        }
    }
}

#[cfg(all(test, unix))]
mod guest_tests {
    use super::guest_socket::*;
    use super::*;
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};

    fn descriptor() -> TabDescriptor {
        TabDescriptor {
            tab_id: "tab-1".into(),
            name: "work".into(),
            tree: PaneTree::Row(vec![(0.5, PaneTree::leaf("a")), (0.5, PaneTree::leaf("b"))]),
            float_pane: None,
            included_mods: Vec::new(),
            allow_private_mods: false,
        }
    }

    fn call(stream: &mut UnixStream, req: serde_json::Value) -> serde_json::Value {
        writeln!(stream, "{req}").unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        serde_json::from_str(&line).unwrap()
    }

    #[test]
    fn guest_protocol_over_real_socket_735() {
        let mut store = ShareStore::new();
        let share = store.create_share(descriptor()).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let (guest, token) = store
            .mint_guest(&share, "alice", GuestKind::Human, DEFAULT_GUEST_TTL_MS, now)
            .unwrap();
        let store = Arc::new(Mutex::new(store));
        // Source knows a secret pane outside the share.
        let mut panes = std::collections::HashMap::new();
        panes.insert("a".to_string(), "hello-a".to_string());
        panes.insert("b".to_string(), "hello-b".to_string());
        panes.insert("secret".to_string(), "must-not-leak".to_string());
        let source: Arc<dyn PaneSource + Send + Sync> = Arc::new(panes);

        let dir = std::env::temp_dir().join(format!("tabshare-735-guest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("guest.sock");
        let listener = bind_guest_socket(&path).unwrap();
        let serve_store = Arc::clone(&store);
        std::thread::spawn(move || {
            let _ = serve_guest(listener, serve_store, source);
        });

        let mut s = UnixStream::connect(&path).unwrap();
        // Snapshot before hello denied.
        let r = call(&mut s, serde_json::json!({"id":1,"verb":"snapshot"}));
        assert_eq!(r["ok"], false);
        // Wrong token denied, same shape.
        let r = call(
            &mut s,
            serde_json::json!({"id":2,"verb":"hello","version":1,"token":hex(&[9u8;32])}),
        );
        assert_eq!(r["error"], "denied");
        // Owner verb as first line denied.
        let r = call(
            &mut s,
            serde_json::json!({"id":3,"verb":"share.revoke","share":share}),
        );
        assert_eq!(r["ok"], false);
        // Real hello, snapshot contains member panes only.
        let r = call(
            &mut s,
            serde_json::json!({"id":4,"verb":"hello","version":1,"token":token}),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["result"]["role"], "viewer");
        let r = call(&mut s, serde_json::json!({"id":5,"verb":"snapshot"}));
        assert_eq!(r["result"]["panes"]["a"]["text"], "hello-a");
        assert_eq!(r["result"]["panes"]["b"]["text"], "hello-b");
        assert!(!r.to_string().contains("must-not-leak"));
        assert!(r["result"]["panes"].get("secret").is_none());
        // Diff with no change: empty changed/removed.
        let r = call(&mut s, serde_json::json!({"id":6,"verb":"diff"}));
        assert_eq!(r["result"]["changed"].as_object().unwrap().len(), 0);
        assert_eq!(r["result"]["membership_changed"], false);
        // Pointer in-share ok, outside denied, input denied.
        let r = call(
            &mut s,
            serde_json::json!({"id":7,"verb":"pointer","pane":"a","x":3,"y":2}),
        );
        assert_eq!(r["ok"], true);
        let r = call(
            &mut s,
            serde_json::json!({"id":8,"verb":"pointer","pane":"secret","x":0,"y":0}),
        );
        assert_eq!(r["ok"], false);
        let r = call(
            &mut s,
            serde_json::json!({"id":9,"verb":"input","pane":"a","text":"rm"}),
        );
        assert_eq!(r["ok"], false);
        // Membership update: b removed, diff names it and
        // pointer to b is denied immediately.
        {
            let mut guard = store.lock().unwrap();
            let mut d = descriptor();
            d.tree = PaneTree::leaf("a");
            guard.update_share(&share, d).unwrap();
        }
        let r = call(&mut s, serde_json::json!({"id":10,"verb":"diff"}));
        assert_eq!(r["result"]["removed"], serde_json::json!(["b"]));
        assert_eq!(r["result"]["membership_changed"], true);
        let r = call(
            &mut s,
            serde_json::json!({"id":11,"verb":"pointer","pane":"b","x":0,"y":0}),
        );
        assert_eq!(r["ok"], false);
        // Revoke bites on the next verb.
        {
            let mut guard = store.lock().unwrap();
            guard.revoke_guest(&share, &guest).unwrap();
        }
        let r = call(&mut s, serde_json::json!({"id":12,"verb":"snapshot"}));
        assert_eq!(r["ok"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(all(test, unix))]
mod line_limit_tests {
    use super::owner_socket::*;
    use super::*;
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};

    #[test]
    fn owner_line_limit_is_per_line_not_cumulative_735() {
        let dir = std::env::temp_dir().join(format!("tabshare-735-lines-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("owner.sock");
        let listener = bind_owner_socket(&path).unwrap();
        let store = Arc::new(Mutex::new(ShareStore::new()));
        std::thread::spawn(move || {
            let _ = serve_owner(listener, store);
        });
        let mut s = UnixStream::connect(&path).unwrap();
        let mut reader = BufReader::new(s.try_clone().unwrap());
        // Many small requests, >1MiB total on one
        // connection: every one still served.
        let pad = "x".repeat(4096);
        let mut total = 0usize;
        for i in 0..400 {
            let req = serde_json::json!({"id": i, "verb": "share.list", "pad": pad});
            writeln!(s, "{req}").unwrap();
            total += req.to_string().len();
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(v["ok"], true, "request {i} after {total} bytes");
        }
        assert!(total > 1024 * 1024, "test must exceed 1MiB total: {total}");
        // One oversized line: connection closed, no ok.
        let big = "y".repeat(1024 * 1024 + 16);
        let _ = writeln!(
            s,
            "{{\"id\":999,\"verb\":\"share.list\",\"pad\":\"{big}\"}}"
        );
        let mut line = String::new();
        let n = reader.read_line(&mut line).unwrap_or(0);
        assert!(
            n == 0 || !line.contains("\"ok\":true"),
            "oversized line must not be served: {line:.80}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ---- Slice 1d: daemon CLI wiring ----
//
// `--tab-share-daemon` binds owner + guest sockets and
// serves pane text from hc `terminal.read`. Shares live
// in memory only: daemon restart ends every share.
// `--join-tab <token>` is the local guest check: hello +
// snapshot, printed. The guest TUI renders the same
// protocol in a later slice; LAN/tailnet invite wraps it
// after that, never public by default.

/// Pane text from hc. No socket (demo / hc down) reads
/// as unavailable, never invented.
pub struct HcPaneSource {
    pub socket: Option<std::path::PathBuf>,
}

impl PaneSource for HcPaneSource {
    fn read_pane(&self, pane: &str) -> Option<String> {
        let socket = self.socket.as_ref()?;
        crate::hc::read_terminal_socket(socket, pane)
            .ok()
            .map(|lines| lines.join("\n"))
    }
}

/// Convert headless panel rows (PanelHost wire shape)
/// into a declarative UiNode tree for guest relay
/// (refs #832 1d). Buttons keep dispatch id + label;
/// authored descriptor role/effect/confirm is not
/// carried through panel rows yet, so synthesized
/// descriptors stay participant/mod (named remainder).
pub fn panel_rows_to_tree(rows: &serde_json::Value) -> serde_json::Value {
    fn convert(row: &serde_json::Value) -> Option<serde_json::Value> {
        match row["kind"].as_str() {
            Some("button") => Some(serde_json::json!({
                "type": "button",
                "text": row["label"].as_str().unwrap_or("button"),
                "on_click": row["id"].as_str().unwrap_or(""),
                "id": row["node_id"],
                "tone": row["tone"],
                // Authored descriptor carried through
                // PanelHost rows (refs #832): an editor/
                // desktop action stays restricted, never
                // synthesized down to participant/mod.
                "action": row["action"],
            })),
            Some("text") => Some(serde_json::json!({
                "type": "text",
                "text": row["text"].as_str().unwrap_or(""),
            })),
            Some("group") => {
                let children: Vec<serde_json::Value> = row["rows"]
                    .as_array()
                    .map(|rows| rows.iter().filter_map(convert).collect())
                    .unwrap_or_default();
                Some(serde_json::json!({
                    "type": "div",
                    "title": row["label"],
                    "children": children,
                }))
            }
            Some(kind) => Some(serde_json::json!({
                "type": "text",
                "text": format!("({kind}: guest text fallback)"),
            })),
            None => None,
        }
    }
    let children: Vec<serde_json::Value> = rows
        .as_array()
        .map(|rows| rows.iter().filter_map(convert).collect())
        .unwrap_or_default();
    serde_json::json!({"type": "v_flex", "children": children})
}

/// Host dispatch loop (refs #832 1d): the tab-share
/// daemon hosts included mods once via PanelHost
/// (QuickJS host-side, never guest-side), relays their
/// panels, and dispatches queued participant clicks to
/// the mod handler after the daemon descriptor check
/// already ran at queue time. Mods not in the catalog
/// are named in the daemon log, never silently skipped.
#[cfg(unix)]
fn spawn_mod_dispatch(
    store: std::sync::Arc<std::sync::Mutex<ShareStore>>,
    session: Option<String>,
) {
    std::thread::spawn(move || {
        let cfg = crate::config::Config::load(&crate::config::Overrides {
            session,
            ..Default::default()
        });
        let catalog = crate::headless::mod_catalog(&cfg);
        let host = crate::headless::PanelHost::new();
        let mut announced: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let shares = store.lock().unwrap().share_ids();
            for share in shares {
                let mods = store.lock().unwrap().included_mod_names(&share);
                for mod_name in mods {
                    let Some(entry) =
                        catalog.iter().find(|e| e.name == mod_name)
                    else {
                        if announced.insert(format!("{share}/{mod_name}")) {
                            eprintln!(
                                "tab-share: mod {mod_name} not in catalog; panel/dispatch unavailable for share {share}"
                            );
                        }
                        continue;
                    };
                    // Drain queued clicks for this mod.
                    let clicks: Vec<ModClick> = store
                        .lock()
                        .unwrap()
                        .drain_mod_clicks_for(&share, &mod_name);
                    let mut outcome = None;
                    for click in &clicks {
                        match host.action(entry, &click.action) {
                            Ok(o) => outcome = Some(o),
                            Err(e) => eprintln!(
                                "tab-share: dispatch {mod_name}:{} failed: {e}",
                                click.action
                            ),
                        }
                    }
                    if outcome.is_none() {
                        match host.panel(entry) {
                            Ok(o) => outcome = Some(o),
                            Err(e) => {
                                if announced
                                    .insert(format!("panel/{share}/{mod_name}"))
                                {
                                    eprintln!(
                                        "tab-share: panel {mod_name} unavailable: {e}"
                                    );
                                }
                                continue;
                            }
                        }
                    }
                    if let Some(outcome) = outcome {
                        if outcome.changed || !clicks.is_empty() {
                            let tree =
                                panel_rows_to_tree(&outcome.tree["rows"]);
                            let _ = store
                                .lock()
                                .unwrap()
                                .set_mod_panel(&share, &mod_name, tree);
                        }
                    }
                }
            }
        }
    });
}

#[cfg(unix)]
pub fn run_daemon(
    session: &Option<String>,
    hc_socket: Option<std::path::PathBuf>,
    listen: Option<std::net::SocketAddr>,
) -> Result<(), String> {
    use std::sync::{Arc, Mutex};
    let owner_path = default_owner_socket_path(session.as_deref())?;
    let guest_path = default_guest_socket_path(session.as_deref())?;
    let owner_listener = owner_socket::bind_owner_socket(&owner_path)?;
    let guest_listener = guest_socket::bind_guest_socket(&guest_path)?;
    let store = Arc::new(Mutex::new(ShareStore::new()));
    let source: Arc<dyn PaneSource + Send + Sync> = Arc::new(HcPaneSource { socket: hc_socket });
    eprintln!(
        "tab-share daemon: owner {} guest {} (viewer/participant, local)",
        owner_path.display(),
        guest_path.display()
    );
    if let Some(addr) = listen {
        let endpoint = make_lan_endpoint(addr)?;
        let listener = std::net::TcpListener::bind(addr)
            .map_err(|e| format!("tab-share listen {addr}: {e}"))?;
        let bound = listener.local_addr().unwrap_or(addr);
        eprintln!(
            "tab-share daemon: LAN guest TLS on {bound} fp {}",
            endpoint.fingerprint_hex
        );
        store.lock().unwrap().lan = Some((bound.to_string(), endpoint.fingerprint_hex.clone()));
        let lan_store = Arc::clone(&store);
        let lan_source = Arc::clone(&source);
        std::thread::spawn(move || {
            let _ = serve_guest_tls(listener, endpoint, lan_store, lan_source);
        });
    }
    spawn_mod_dispatch(Arc::clone(&store), session.clone());
    let guest_store = Arc::clone(&store);
    std::thread::spawn(move || {
        let _ = guest_socket::serve_guest(guest_listener, guest_store, source);
    });
    owner_socket::serve_owner(owner_listener, store)
}

#[cfg(not(unix))]
pub fn run_daemon(
    _session: &Option<String>,
    _hc_socket: Option<std::path::PathBuf>,
    _listen: Option<std::net::SocketAddr>,
) -> Result<(), String> {
    Err("tab-share daemon: Unix only in this slice (Windows UNVERIFIED)".into())
}

/// Guest client: hello + snapshot over the local guest
/// socket. Returns the snapshot value; denied is an
/// honest error, not an empty tab.
#[cfg(unix)]
pub fn join_tab_snapshot(
    guest_path: &std::path::Path,
    token: &str,
) -> Result<serde_json::Value, String> {
    use std::io::{BufRead as _, BufReader, Write as _};
    let mut stream = std::os::unix::net::UnixStream::connect(guest_path)
        .map_err(|e| format!("join-tab: connect {}: {e}", guest_path.display()))?;
    let mut reader = BufReader::new(
        stream
            .try_clone()
            .map_err(|e| format!("join-tab: clone: {e}"))?,
    );
    let mut send = |value: serde_json::Value| -> Result<serde_json::Value, String> {
        writeln!(stream, "{value}").map_err(|e| format!("join-tab: send: {e}"))?;
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("join-tab: read: {e}"))?;
        if line.trim().is_empty() {
            return Err("join-tab: daemon closed the connection".into());
        }
        serde_json::from_str(&line).map_err(|e| format!("join-tab: bad reply: {e}"))
    };
    let hello = send(serde_json::json!({
        "id": 1, "verb": "hello",
        "version": TAB_SHARE_PROTOCOL_VERSION, "token": token,
    }))?;
    if hello["ok"] != true {
        return Err("join-tab: denied (bad, expired, revoked, or unaccepted token)".into());
    }
    let snapshot = send(serde_json::json!({"id": 2, "verb": "snapshot"}))?;
    if snapshot["ok"] != true {
        return Err("join-tab: snapshot denied".into());
    }
    Ok(snapshot)
}

pub fn join_tab_print(session: &Option<String>, token: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        let mut client = GuestClient::connect_input(session, token)?;
        let reply = client.call(serde_json::json!({"verb": "snapshot"}))?;
        if reply["ok"] != true {
            return Err("join-tab: snapshot denied".into());
        }
        let snapshot = reply;
        println!(
            "{}",
            serde_json::to_string_pretty(&snapshot["result"])
                .map_err(|e| format!("join-tab: print: {e}"))?
        );
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (session, token);
        Err("join-tab: Unix only in this slice (Windows UNVERIFIED)".into())
    }
}

#[cfg(all(test, unix))]
mod daemon_cli_tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[test]
    fn join_tab_snapshot_end_to_end_735() {
        let dir = std::env::temp_dir().join(format!("tabshare-735-join-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let guest_path = dir.join("guest.sock");
        let store = Arc::new(Mutex::new(ShareStore::new()));
        let (share, token) = {
            let mut guard = store.lock().unwrap();
            let descriptor = TabDescriptor {
                tab_id: "tab-1".into(),
                name: "work".into(),
                tree: crate::layout::PaneTree::Leaf("t1".into()),
                float_pane: None,
                included_mods: Vec::new(),
                allow_private_mods: false,
            };
            let share = guard.create_share(descriptor).unwrap();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64;
            let (_guest, token) = guard
                .mint_guest_accept(&share, "alice", GuestKind::Human, 3_600_000, now, false)
                .unwrap();
            (share, token)
        };
        let _ = share;
        let source: Arc<dyn PaneSource + Send + Sync> = Arc::new(HashMap::from([
            ("t1".to_string(), "hello pane".to_string()),
            ("secret".to_string(), "never".to_string()),
        ]));
        let listener = guest_socket::bind_guest_socket(&guest_path).unwrap();
        let serve_store = Arc::clone(&store);
        std::thread::spawn(move || {
            let _ = guest_socket::serve_guest(listener, serve_store, source);
        });
        let snapshot = join_tab_snapshot(&guest_path, &token).unwrap();
        let text = snapshot.to_string();
        assert!(text.contains("hello pane"), "{text}");
        assert!(!text.contains("never"), "outside-share pane leaked: {text}");
        assert!(join_tab_snapshot(&guest_path, "wrong-token").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod presence_tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn pointer_presence_relayed_and_cleared_735() {
        let mut store = ShareStore::new();
        let descriptor = TabDescriptor {
            tab_id: "tab-1".into(),
            name: "work".into(),
            tree: PaneTree::Row(vec![(0.5, PaneTree::leaf("a")), (0.5, PaneTree::leaf("b"))]),
            float_pane: None,
            included_mods: Vec::new(),
            allow_private_mods: false,
        };
        let share = store.create_share(descriptor.clone()).unwrap();
        let now = 1_000_000u64;
        let (_ga, alice) = store
            .mint_guest(&share, "alice", GuestKind::Human, 3_600_000, now)
            .unwrap();
        let (_gb, bob) = store
            .mint_guest(&share, "bob", GuestKind::Agent, 3_600_000, now)
            .unwrap();
        let source: HashMap<String, String> = HashMap::new();
        let mut alice_sess = None;
        let mut bob_sess = None;
        for (sess, token) in [(&mut alice_sess, &alice), (&mut bob_sess, &bob)] {
            let hello = handle_guest_line(
                &mut store,
                sess,
                &source,
                &serde_json::json!({"id":1,"verb":"hello","version":1,"token":token}).to_string(),
                now,
            );
            assert!(hello.contains("\"ok\":true"), "{hello}");
        }
        let pointed = handle_guest_line(
            &mut store,
            &mut alice_sess,
            &source,
            &serde_json::json!({"id":2,"verb":"pointer","pane":"a","x":3,"y":2}).to_string(),
            now + 1,
        );
        assert!(pointed.contains("\"ok\":true"), "{pointed}");
        // Bob sees alice's pointer in roster and diff.
        let roster = handle_guest_line(
            &mut store,
            &mut bob_sess,
            &source,
            &serde_json::json!({"id":3,"verb":"roster"}).to_string(),
            now + 2,
        );
        let roster: serde_json::Value = serde_json::from_str(&roster).unwrap();
        let alice_row = roster["result"]["roster"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["label"] == "alice")
            .unwrap()
            .clone();
        assert_eq!(alice_row["pointer"]["pane"], "a");
        assert_eq!(alice_row["pointer"]["x"], 3);
        assert_eq!(alice_row["pointer"]["y"], 2);
        // Removing pane a clears the pointer presence.
        let mut smaller = descriptor;
        smaller.tree = PaneTree::leaf("b");
        store.update_share(&share, smaller).unwrap();
        let roster = handle_guest_line(
            &mut store,
            &mut bob_sess,
            &source,
            &serde_json::json!({"id":4,"verb":"roster"}).to_string(),
            now + 3,
        );
        let roster: serde_json::Value = serde_json::from_str(&roster).unwrap();
        let alice_row = roster["result"]["roster"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["label"] == "alice")
            .unwrap()
            .clone();
        assert_eq!(alice_row["pointer"], serde_json::Value::Null);
    }
}

// ---- Slice 1f: guest view ----
//
// `--join-tab <token> --watch` renders the shared tab
// live: header (tab, Viewer, roster), panes by layout
// tree, other guests' pointers as ◆, stale label when
// the daemon stops answering. Typing is never sent to
// host panes; q/Esc leaves, mouse move points.

/// Pane rectangles from a descriptor tree JSON value.
pub fn guest_pane_rects(
    tree: &serde_json::Value,
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    out: &mut Vec<(String, u16, u16, u16, u16)>,
) {
    if let Some(leaf) = tree.get("leaf").and_then(|v| v.as_str()) {
        out.push((leaf.to_string(), x, y, w, h));
        return;
    }
    for (key, horizontal) in [("row", true), ("column", false)] {
        if let Some(children) = tree.get(key).and_then(|v| v.as_array()) {
            let total: f64 = children
                .iter()
                .map(|c| c.get(0).and_then(|v| v.as_f64()).unwrap_or(1.0))
                .sum();
            let mut offset = 0u16;
            for (i, child) in children.iter().enumerate() {
                let weight = child.get(0).and_then(|v| v.as_f64()).unwrap_or(1.0);
                let span = if horizontal { w } else { h };
                let size = if i + 1 == children.len() {
                    span.saturating_sub(offset)
                } else {
                    ((span as f64 * weight / total.max(f64::EPSILON)).round() as u16).max(1)
                };
                let node = child.get(1).cloned().unwrap_or(serde_json::Value::Null);
                if horizontal {
                    guest_pane_rects(&node, x + offset, y, size, h, out);
                } else {
                    guest_pane_rects(&node, x, y + offset, w, size, out);
                }
                offset += size;
            }
            return;
        }
    }
    if let Some(children) = tree.get("stack").and_then(|v| v.as_array()) {
        // Stack shows its first pane; the rest are named
        // in the pane title by the renderer.
        if let Some(first) = children.first() {
            guest_pane_rects(first, x, y, w, h, out);
        }
    }
}

fn collect_panel_text(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(text) => out.push(text.clone()),
        serde_json::Value::Array(items) => {
            for item in items {
                collect_panel_text(item, out);
            }
        }
        serde_json::Value::Object(map) => {
            for (key, item) in map {
                if key == "text" || key == "label" || key == "title" {
                    collect_panel_text(item, out);
                } else if item.is_array() || item.is_object() {
                    collect_panel_text(item, out);
                }
            }
        }
        _ => {}
    }
}

fn put_text(frame: &mut [Vec<char>], x: u16, y: u16, text: &str, max_w: u16) {
    if (y as usize) >= frame.len() {
        return;
    }
    for (i, ch) in text.chars().take(max_w as usize).enumerate() {
        let cx = x as usize + i;
        if cx < frame[y as usize].len() {
            // Defense in depth (refs #832): guest frame is
            // printed to a real terminal, so no control
            // character from pane/panel/label text reaches
            // it raw, whatever the source stored.
            frame[y as usize][cx] = if ch.is_control() || ('\u{80}'..='\u{9f}').contains(&ch) {
                '·'
            } else {
                ch
            };
        }
    }
}

/// Exact guest frame: header row + pane areas. Pure, so
/// tests pin the whole frame, not substrings.
/// Guest Participant UI state (refs #832 sub-slice 1c).
/// The `?ask` draft is private to this guest until Enter
/// submits it — it is never sent, synced, or rendered
/// for anyone else. Confirm holds one pending declared
/// action. Revoked clears snapshot cache + draft.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GuestUi {
    pub draft: Option<String>,
    pub notice: Option<String>,
    pub confirm: Option<(String, String, String)>,
    pub revoked: bool,
    pub last_pointer: Option<(String, u16, u16)>,
}

/// Declared actions a participant may invoke from this
/// snapshot: (mod, descriptor) in stable order, only
/// role participant/viewer + effect mod (daemon checks
/// again before queueing; this is render honesty).
fn guest_actions(snapshot: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
    let mut out = Vec::new();
    if let Some(mods) = snapshot["mods"].as_object() {
        let mut names: Vec<&String> = mods.keys().collect();
        names.sort();
        for name in names {
            if let Some(actions) = mods[name]["actions"].as_array() {
                for action in actions {
                    let role = action["role"].as_str().unwrap_or("participant");
                    let effect = action["effect"].as_str().unwrap_or("mod");
                    if matches!(role, "viewer" | "participant") && effect == "mod" {
                        out.push((name.clone(), action.clone()));
                    }
                }
            }
        }
    }
    out
}

fn collect_pane_leaves(tree: &serde_json::Value, out: &mut Vec<String>) {
    if let Some(leaf) = tree["leaf"].as_str() {
        out.push(leaf.to_string());
    }
    for key in ["row", "column"] {
        if let Some(items) = tree[key].as_array() {
            for item in items {
                if let Some(child) = item.get(1) {
                    collect_pane_leaves(child, out);
                }
            }
        }
    }
    if let Some(child) = tree.get("child") {
        collect_pane_leaves(child, out);
    }
}

/// Participant footer lines (refs #832 1c): actions,
/// own ?ask thread, private draft / confirm / notice,
/// help. Viewer sees no action keys (daemon refuses
/// anyway). Mod panel rows stack above these.
fn guest_footer_lines(
    snapshot: &serde_json::Value,
    role: &str,
    ui: &GuestUi,
) -> Vec<String> {
    let participant = role == "participant";
    let mut foot: Vec<String> = Vec::new();
    if participant {
        let actions = guest_actions(snapshot);
        if !actions.is_empty() {
            foot.push(
                actions
                    .iter()
                    .take(9)
                    .enumerate()
                    .map(|(i, (mod_name, action))| {
                        format!(
                            "[{} {}:{}]",
                            i + 1,
                            mod_name,
                            action["label"].as_str().unwrap_or("action")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        if let Some(asks) = snapshot["asks"].as_array() {
            if let Some(last) = asks.last() {
                let answer = last["answer"].as_str().unwrap_or("…waiting for your agent");
                foot.push(format!(
                    "? {} → {}",
                    last["text"].as_str().unwrap_or(""),
                    answer
                ));
            }
        }
    }
    if let Some((mod_name, _action, label)) = &ui.confirm {
        foot.push(format!("confirm {mod_name}:{label}? y/n"));
    } else if let Some(draft) = &ui.draft {
        foot.push(format!("?ask (private draft) {draft}▌ Enter send · Esc cancel"));
    } else if let Some(notice) = &ui.notice {
        foot.push(notice.clone());
    }
    foot.push(if participant {
        "? ask own agent · m mark · M clear marks · 1-9 action · q leave".to_string()
    } else {
        "viewer: point only · q leave".to_string()
    });
    foot
}

pub fn render_guest_frame(
    snapshot: &serde_json::Value,
    width: u16,
    height: u16,
    stale: bool,
) -> Vec<String> {
    render_guest_frame_ui(snapshot, width, height, stale, &GuestUi::default())
}

pub fn render_guest_frame_ui(
    snapshot: &serde_json::Value,
    width: u16,
    height: u16,
    stale: bool,
    ui: &GuestUi,
) -> Vec<String> {
    let width = width.max(10);
    let height = height.max(3);
    let mut frame = vec![vec![' '; width as usize]; height as usize];
    if ui.revoked {
        // Cache cleared by caller; nothing of the tab
        // remains on screen after revoke/expiry.
        put_text(&mut frame, 0, 0, "● access ended (revoked or expired)", width);
        put_text(&mut frame, 0, 1, "guest cache cleared · q leave", width);
        return frame
            .into_iter()
            .map(|row| row.into_iter().collect::<String>().trim_end().to_string())
            .collect();
    }
    let descriptor = &snapshot["descriptor"];
    let name = descriptor["name"].as_str().unwrap_or("tab");
    let roster: Vec<String> = snapshot["roster"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|r| {
                    format!(
                        "{}({}/{})",
                        r["label"].as_str().unwrap_or("?"),
                        r["color"].as_str().unwrap_or("?"),
                        match r["role"].as_str() {
                            Some("participant") => "P",
                            _ => "V",
                        }
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let role = snapshot["role"].as_str().unwrap_or("viewer");
    let header = format!(
        "● {name} · {role}{}{}",
        if roster.is_empty() {
            String::new()
        } else {
            format!(" · {}", roster.join(" "))
        },
        if stale { " · stale" } else { "" }
    );
    put_text(&mut frame, 0, 0, &header, width);
    let mut rects = Vec::new();
    guest_pane_rects(&descriptor["tree"], 0, 1, width, height - 1, &mut rects);
    for (pane, x, y, w, h) in &rects {
        if *h == 0 || *w == 0 {
            continue;
        }
        put_text(&mut frame, *x, *y, &format!("─ {pane} "), *w);
        let body = snapshot["panes"][pane]["text"]
            .as_str()
            .map(|t| t.to_string())
            .unwrap_or_else(|| "(unavailable)".to_string());
        for (i, line) in body.lines().take(h.saturating_sub(1) as usize).enumerate() {
            put_text(&mut frame, *x, y + 1 + i as u16, line, *w);
        }
    }
    // Other guests' pointers.
    if let Some(rows) = snapshot["roster"].as_array() {
        for row in rows {
            let pointer = &row["pointer"];
            let (Some(pane), Some(px), Some(py)) = (
                pointer["pane"].as_str(),
                pointer["x"].as_u64(),
                pointer["y"].as_u64(),
            ) else {
                continue;
            };
            if let Some((_, x, y, w, h)) = rects.iter().find(|(p, ..)| p == pane) {
                let cx = x + (px as u16).min(w.saturating_sub(1));
                let cy = y + 1 + (py as u16).min(h.saturating_sub(2));
                if (cy as usize) < frame.len() && (cx as usize) < frame[cy as usize].len() {
                    frame[cy as usize][cx as usize] = '◆';
                }
            }
        }
    }
    // Participant marks (✚) at pane coordinates.
    if let Some(marks) = snapshot["marks"].as_array() {
        for mark in marks {
            let (Some(pane), Some(px), Some(py)) = (
                mark["pane"].as_str(),
                mark["x"].as_u64(),
                mark["y"].as_u64(),
            ) else {
                continue;
            };
            if let Some((_, x, y, w, h)) = rects.iter().find(|(p, ..)| p == pane) {
                let cx = x + (px as u16).min(w.saturating_sub(1));
                let cy = y + 1 + (py as u16).min(h.saturating_sub(2));
                if (cy as usize) < frame.len() && (cx as usize) < frame[cy as usize].len() {
                    frame[cy as usize][cx as usize] = '✚';
                }
            }
        }
    }
    let foot = guest_footer_lines(snapshot, role, ui);
    // Included mod panels as footer lines (declarative
    // tree flattened to its text leaves, host-run only),
    // stacked above the participant footer rows.
    if let Some(mods) = snapshot["mods"].as_object() {
        let mut names: Vec<&String> = mods.keys().collect();
        names.sort();
        let mut row = height
            .saturating_sub(1)
            .saturating_sub(foot.len() as u16);
        for name in names.iter().rev() {
            let mut texts = Vec::new();
            collect_panel_text(&mods[*name]["tree"], &mut texts);
            if row == 0 {
                break;
            }
            put_text(
                &mut frame,
                0,
                row,
                &format!("▸ {name}: {}", texts.join(" · ")),
                width,
            );
            row = row.saturating_sub(1);
        }
    }
    let mut row = height;
    for line in foot.iter().rev() {
        if row == 0 {
            break;
        }
        row -= 1;
        // Clear the row first: footer owns its rows.
        for cell in frame[row as usize].iter_mut() {
            *cell = ' ';
        }
        put_text(&mut frame, 0, row, line, width);
    }
    frame
        .into_iter()
        .map(|row| row.into_iter().collect::<String>().trim_end().to_string())
        .collect()
}

#[cfg(unix)]
struct GuestClient {
    reader: std::io::BufReader<Box<dyn std::io::Read + Send>>,
    writer: Box<dyn std::io::Write + Send>,
    next_id: u64,
}

#[cfg(unix)]
impl GuestClient {
    fn connect_input(session: &Option<String>, input: &str) -> Result<Self, String> {
        use std::io::BufReader;
        let input = input.trim();
        let (reader, writer, token): (
            BufReader<Box<dyn std::io::Read + Send>>,
            Box<dyn std::io::Write + Send>,
            String,
        ) = if input.starts_with("tab-share://") {
            match parse_tab_invite(input)? {
                TabInvite::Lan {
                    addr,
                    fingerprint,
                    token,
                    ..
                } => {
                    let addr: std::net::SocketAddr = addr
                        .parse()
                        .map_err(|_| "join-tab: bad invite addr".to_string())?;
                    let tls = connect_guest_tls(&addr, &fingerprint)?;
                    let read_half = tls
                        .sock
                        .try_clone()
                        .map_err(|e| format!("join-tab: clone: {e}"))?;
                    // TLS stream owns crypto state; reading
                    // raw socket would bypass it, so keep
                    // one StreamOwned and split by buffering
                    // writes through it in call().
                    let _ = read_half;
                    return Self::connect_tls(tls, &token);
                }
                TabInvite::Local { .. } => unreachable!(),
            }
        } else {
            #[cfg(not(unix))]
            return Err("join-tab: local socket invite unsupported on this platform; use a LAN invite".into());
            #[cfg(unix)]
            let (path, token) = resolve_join_input(session, input)?;
            #[cfg(unix)]
            let stream = std::os::unix::net::UnixStream::connect(&path)
                .map_err(|e| format!("join-tab: connect {}: {e}", path.display()))?;
            let read_half = stream
                .try_clone()
                .map_err(|e| format!("join-tab: clone: {e}"))?;
            (
                BufReader::new(Box::new(read_half) as Box<dyn std::io::Read + Send>),
                Box::new(stream) as Box<dyn std::io::Write + Send>,
                token,
            )
        };
        let mut client = GuestClient {
            reader,
            writer,
            next_id: 1,
        };
        client.hello(&token)?;
        Ok(client)
    }

    fn connect_tls(
        tls: rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>,
        token: &str,
    ) -> Result<Self, String> {
        // One TLS stream for read+write: wrap in a
        // Mutex-shared adapter.
        use std::io::{Read as _, Write as _};
        use std::sync::{Arc, Mutex};
        struct Shared(
            Arc<Mutex<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>>>,
        );
        impl std::io::Read for Shared {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().read(buf)
            }
        }
        impl std::io::Write for Shared {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().write(buf)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                self.0.lock().unwrap().flush()
            }
        }
        let shared = Arc::new(Mutex::new(tls));
        let mut client = GuestClient {
            reader: std::io::BufReader::new(
                Box::new(Shared(shared.clone())) as Box<dyn std::io::Read + Send>
            ),
            writer: Box::new(Shared(shared)) as Box<dyn std::io::Write + Send>,
            next_id: 1,
        };
        client.hello(token)?;
        Ok(client)
    }

    fn hello(&mut self, token: &str) -> Result<(), String> {
        let hello = self.call(serde_json::json!({
            "verb": "hello", "version": TAB_SHARE_PROTOCOL_VERSION, "token": token,
            "capabilities": ["point", "mark", "ask", "actions", "tone", "roster"],
        }))?;
        if hello["ok"] != true {
            return Err("join-tab: denied (bad, expired, revoked, or unaccepted token)".into());
        }
        Ok(())
    }

    fn call(&mut self, mut req: serde_json::Value) -> Result<serde_json::Value, String> {
        use std::io::{BufRead as _, Write as _};
        req["id"] = serde_json::json!(self.next_id);
        self.next_id += 1;
        writeln!(self.writer, "{req}").map_err(|e| format!("join-tab: send: {e}"))?;
        self.writer.flush().ok();
        let mut line = String::new();
        self.reader
            .read_line(&mut line)
            .map_err(|e| format!("join-tab: read: {e}"))?;
        if line.trim().is_empty() {
            return Err("join-tab: daemon closed the connection".into());
        }
        serde_json::from_str(&line).map_err(|e| format!("join-tab: bad reply: {e}"))
    }
}

/// Apply a diff result onto a snapshot value in place.
pub fn apply_guest_diff(snapshot: &mut serde_json::Value, diff: &serde_json::Value) {
    if diff["membership_changed"] == true && !diff["descriptor"].is_null() {
        snapshot["descriptor"] = diff["descriptor"].clone();
    }
    if let Some(changed) = diff["changed"].as_object() {
        for (pane, value) in changed {
            snapshot["panes"][pane] = value.clone();
        }
    }
    if let Some(removed) = diff["removed"].as_array() {
        for pane in removed.iter().filter_map(|p| p.as_str()) {
            if let Some(panes) = snapshot["panes"].as_object_mut() {
                panes.remove(pane);
            }
        }
    }
    if !diff["roster"].is_null() {
        snapshot["roster"] = diff["roster"].clone();
    }
    if !diff["mods"].is_null() {
        snapshot["mods"] = diff["mods"].clone();
    }
    if !diff["marks"].is_null() {
        snapshot["marks"] = diff["marks"].clone();
    }
    if !diff["asks"].is_null() {
        snapshot["asks"] = diff["asks"].clone();
    }
    snapshot["revision"] = diff["revision"].clone();
}

pub fn join_tab_watch(session: &Option<String>, token: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        use crossterm::event::{self, Event, KeyCode, MouseEventKind};
        use crossterm::terminal::{
            disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
        };
        use crossterm::{execute, ExecutableCommand as _};
        use std::io::Write as _;
        let mut client = GuestClient::connect_input(session, token)?;
        let snapshot_reply = client.call(serde_json::json!({"verb": "snapshot"}))?;
        if snapshot_reply["ok"] != true {
            return Err("join-tab: snapshot denied".into());
        }
        let mut snapshot = snapshot_reply["result"].clone();
        let mut stdout = std::io::stdout();
        enable_raw_mode().map_err(|e| format!("join-tab: raw mode: {e}"))?;
        execute!(stdout, EnterAlternateScreen, event::EnableMouseCapture)
            .map_err(|e| format!("join-tab: screen: {e}"))?;
        let mut stale = false;
        let mut last_poll = std::time::Instant::now();
        let mut dirty = true;
        let mut ui = GuestUi::default();
        let result = (|| -> Result<(), String> {
            loop {
                let (w, h) = crossterm::terminal::size().unwrap_or((80, 24));
                let frame = render_guest_frame_ui(&snapshot, w, h, stale, &ui);
                let mut out = String::from("\x1b[H");
                for (i, line) in frame.iter().enumerate() {
                    if i > 0 {
                        out.push_str("\r\n");
                    }
                    out.push_str(line);
                    out.push_str("\x1b[K");
                }
                if dirty {
                    stdout
                        .write_all(out.as_bytes())
                        .and_then(|_| stdout.flush())
                        .map_err(|e| format!("join-tab: draw: {e}"))?;
                    dirty = false;
                }
                if event::poll(std::time::Duration::from_millis(100))
                    .map_err(|e| format!("join-tab: event: {e}"))?
                {
                    match event::read().map_err(|e| format!("join-tab: event: {e}"))? {
                        Event::Key(key) if ui.draft.is_some() => {
                            // Private ?ask draft: typing stays
                            // local until Enter submits.
                            dirty = true;
                            match key.code {
                                KeyCode::Esc => ui.draft = None,
                                KeyCode::Enter => {
                                    let text = ui.draft.take().unwrap_or_default();
                                    if !text.trim().is_empty() {
                                        match client.call(serde_json::json!({
                                            "verb": "ask", "text": text,
                                        })) {
                                            Ok(reply) if reply["ok"] == true => {
                                                ui.notice = Some(
                                                    "asked your own agent".into(),
                                                );
                                            }
                                            Ok(reply) => {
                                                ui.notice = Some(
                                                    reply["error"]
                                                        .as_str()
                                                        .unwrap_or("refused")
                                                        .to_string(),
                                                );
                                            }
                                            Err(e) => ui.notice = Some(e),
                                        }
                                    }
                                }
                                KeyCode::Backspace => {
                                    if let Some(draft) = &mut ui.draft {
                                        draft.pop();
                                    }
                                }
                                KeyCode::Char(c) if !c.is_control() => {
                                    if let Some(draft) = &mut ui.draft {
                                        if draft.chars().count() < MAX_ASK_CHARS {
                                            draft.push(c);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        Event::Key(key) if ui.confirm.is_some() => {
                            dirty = true;
                            let (mod_name, action, _label) =
                                ui.confirm.take().unwrap();
                            if key.code == KeyCode::Char('y') {
                                match client.call(serde_json::json!({
                                    "verb": "mod.click", "mod": mod_name,
                                    "action": action, "confirm": true,
                                })) {
                                    Ok(reply) if reply["ok"] == true => {
                                        ui.notice =
                                            Some(format!("sent {mod_name}:{action}"));
                                    }
                                    Ok(reply) => {
                                        ui.notice = Some(
                                            reply["error"]
                                                .as_str()
                                                .unwrap_or("refused")
                                                .to_string(),
                                        );
                                    }
                                    Err(e) => ui.notice = Some(e),
                                }
                            } else {
                                ui.notice = Some("cancelled".into());
                            }
                        }
                        Event::Key(key)
                            if matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) =>
                        {
                            return Ok(());
                        }
                        Event::Key(key) => {
                            dirty = true;
                            let participant =
                                snapshot["role"].as_str() == Some("participant");
                            match key.code {
                                KeyCode::Char('?') if participant && !ui.revoked => {
                                    ui.draft = Some(String::new());
                                    ui.notice = None;
                                }
                                KeyCode::Char('?') => {
                                    ui.notice = Some(
                                        "refused: viewer cannot ?ask (participant only)"
                                            .into(),
                                    );
                                }
                                KeyCode::Char('m') if participant && !ui.revoked => {
                                    let (pane, x, y) =
                                        ui.last_pointer.clone().unwrap_or_else(|| {
                                            let mut leaves = Vec::new();
                                            collect_pane_leaves(
                                                &snapshot["descriptor"]["tree"],
                                                &mut leaves,
                                            );
                                            (
                                                leaves
                                                    .first()
                                                    .cloned()
                                                    .unwrap_or_default(),
                                                0,
                                                0,
                                            )
                                        });
                                    match client.call(serde_json::json!({
                                        "verb": "mark", "pane": pane,
                                        "x": x, "y": y,
                                    })) {
                                        Ok(reply) if reply["ok"] == true => {
                                            ui.notice =
                                                Some(format!("marked {pane}"));
                                        }
                                        Ok(reply) => {
                                            ui.notice = Some(
                                                reply["error"]
                                                    .as_str()
                                                    .unwrap_or("refused")
                                                    .to_string(),
                                            );
                                        }
                                        Err(e) => ui.notice = Some(e),
                                    }
                                }
                                KeyCode::Char('M') if participant && !ui.revoked => {
                                    let _ = client
                                        .call(serde_json::json!({"verb": "mark.clear"}));
                                    ui.notice = Some("marks cleared".into());
                                }
                                KeyCode::Char(c @ '1'..='9')
                                    if participant && !ui.revoked =>
                                {
                                    let idx = c as usize - '1' as usize;
                                    let actions = guest_actions(&snapshot);
                                    if let Some((mod_name, action)) =
                                        actions.get(idx)
                                    {
                                        let action_id = action["id"]
                                            .as_str()
                                            .unwrap_or("")
                                            .to_string();
                                        let label = action["label"]
                                            .as_str()
                                            .unwrap_or(&action_id)
                                            .to_string();
                                        if action["confirm"] == true {
                                            ui.confirm = Some((
                                                mod_name.clone(),
                                                action_id,
                                                label,
                                            ));
                                        } else {
                                            match client.call(serde_json::json!({
                                                "verb": "mod.click",
                                                "mod": mod_name,
                                                "action": action_id,
                                            })) {
                                                Ok(reply)
                                                    if reply["ok"] == true =>
                                                {
                                                    ui.notice = Some(format!(
                                                        "sent {mod_name}:{label}"
                                                    ));
                                                }
                                                Ok(reply) => {
                                                    ui.notice = Some(
                                                        reply["error"]
                                                            .as_str()
                                                            .unwrap_or("refused")
                                                            .to_string(),
                                                    );
                                                }
                                                Err(e) => ui.notice = Some(e),
                                            }
                                        }
                                    }
                                }
                                KeyCode::Char('m' | 'M' | '1'..='9') => {
                                    ui.notice = Some(
                                        "refused: viewer cannot do that (participant only)"
                                            .into(),
                                    );
                                }
                                _ => {}
                            }
                        }
                        Event::Mouse(mouse)
                            if matches!(
                                mouse.kind,
                                MouseEventKind::Moved | MouseEventKind::Down(_)
                            ) =>
                        {
                            let mut rects = Vec::new();
                            guest_pane_rects(
                                &snapshot["descriptor"]["tree"],
                                0,
                                1,
                                w,
                                h.saturating_sub(1),
                                &mut rects,
                            );
                            if let Some((pane, x, y, _, _)) =
                                rects.iter().find(|(_, x, y, rw, rh)| {
                                    mouse.column >= *x
                                        && mouse.column < x + rw
                                        && mouse.row > *y
                                        && mouse.row < y + rh
                                })
                            {
                                let px = mouse.column - x;
                                let py = mouse.row - y - 1;
                                ui.last_pointer =
                                    Some((pane.clone(), px, py));
                                let _ = client.call(serde_json::json!({
                                    "verb": "pointer", "pane": pane,
                                    "x": px, "y": py,
                                }));
                                if matches!(mouse.kind, MouseEventKind::Down(_))
                                    && snapshot["role"].as_str()
                                        == Some("participant")
                                    && !ui.revoked
                                {
                                    let _ = client.call(serde_json::json!({
                                        "verb": "mark", "pane": pane,
                                        "x": px, "y": py,
                                    }));
                                    dirty = true;
                                }
                            }
                        }
                        Event::Resize(_, _) => dirty = true,
                        _ => {}
                    }
                }
                if last_poll.elapsed() >= std::time::Duration::from_millis(500) {
                    last_poll = std::time::Instant::now();
                    match client.call(serde_json::json!({"verb": "diff"})) {
                        Ok(reply) if reply["ok"] == true => {
                            if stale {
                                dirty = true;
                            }
                            stale = false;
                            let before = snapshot.clone();
                            apply_guest_diff(&mut snapshot, &reply["result"]);
                            if snapshot != before {
                                dirty = true;
                            }
                        }
                        Ok(reply)
                            if reply["error"].as_str() == Some("denied") =>
                        {
                            // Revoke/expiry cuts the guest:
                            // clear cache + private draft.
                            if !ui.revoked {
                                ui.revoked = true;
                                ui.draft = None;
                                ui.confirm = None;
                                snapshot = serde_json::json!({});
                                dirty = true;
                            }
                        }
                        _ => {
                            if !stale {
                                dirty = true;
                            }
                            stale = true;
                        }
                    }
                }
            }
        })();
        let _ = execute!(stdout, event::DisableMouseCapture, LeaveAlternateScreen);
        let _ = disable_raw_mode();
        let _ = stdout.execute(crossterm::cursor::Show);
        result
    }
    #[cfg(not(unix))]
    {
        let _ = (session, token);
        Err("join-tab --watch: Unix only in this slice (Windows UNVERIFIED)".into())
    }
}

#[cfg(test)]
mod guest_view_tests {
    use super::*;

    fn snapshot() -> serde_json::Value {
        serde_json::json!({
            "revision": 1,
            "descriptor": {
                "tab_id": "tab-1", "name": "work",
                "tree": {"row": [[0.5, {"leaf": "a"}], [0.5, {"leaf": "b"}]]},
                "float_pane": null, "included_mods": [], "allow_private_mods": false
            },
            "panes": {
                "a": {"text": "hello\nworld"},
                "b": {"unavailable": true}
            },
            "roster": [
                {"guest": "guest-1", "label": "alice", "kind": "human",
                 "role": "viewer", "color": "teal",
                 "pointer": {"pane": "a", "x": 2, "y": 0, "at_ms": 1}}
            ]
        })
    }

    #[test]
    fn guest_frame_exact_735() {
        let frame = render_guest_frame(&snapshot(), 40, 5, false);
        assert_eq!(
            frame,
            vec![
                "● work · viewer · alice(teal/V)",
                "─ a                 ─ b",
                "he◆lo               (unavailable)",
                "world",
                "viewer: point only · q leave",
            ]
        );
        let stale = render_guest_frame(&snapshot(), 40, 5, true);
        assert!(stale[0].ends_with("· stale"), "{}", stale[0]);
    }

    #[test]
    fn guest_diff_apply_735() {
        let mut snap = snapshot();
        apply_guest_diff(
            &mut snap,
            &serde_json::json!({
                "revision": 2, "membership_changed": false, "descriptor": null,
                "changed": {"a": {"text": "changed"}},
                "removed": ["b"],
                "roster": []
            }),
        );
        assert_eq!(snap["panes"]["a"]["text"], "changed");
        assert!(snap["panes"].get("b").is_none());
        assert_eq!(snap["revision"], 2);
    }
}

// ---- Slice 1g: tab invite format, token off argv ----
//
// Local: tab-share-local://<share>?socket=<path>&token=<hex>
// LAN (transport next slice):
//   tab-share://<host:port>/<share>?fp=<sha256 hex>&token=<hex>
// Guests join from --join-tab-file / --join-tab-env so
// the token never sits on argv (ps-visible).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabInvite {
    Local {
        share: String,
        socket: String,
        token: String,
    },
    Lan {
        addr: String,
        share: String,
        fingerprint: String,
        token: String,
    },
}

pub fn format_local_tab_invite(share: &str, socket: &str, token: &str) -> String {
    format!(
        "tab-share-local://{share}?socket={}&token={}",
        crate::sharing::percent_encode(socket),
        crate::sharing::percent_encode(token)
    )
}

pub fn format_lan_tab_invite(addr: &str, share: &str, fingerprint: &str, token: &str) -> String {
    format!(
        "tab-share://{addr}/{share}?fp={fingerprint}&token={}",
        crate::sharing::percent_encode(token)
    )
}

fn invite_query(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(percent_decode(v));
            }
        }
    }
    None
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_tab_invite(text: &str) -> Result<TabInvite, String> {
    let bad = || "not a tab-share invite — paste the whole tab-share://… invite".to_string();
    let text = text.trim();
    if let Some(rest) = text.strip_prefix("tab-share-local://") {
        let (share, query) = rest.split_once('?').ok_or_else(bad)?;
        if share.is_empty() || share.len() > 64 {
            return Err(bad());
        }
        return Ok(TabInvite::Local {
            share: share.into(),
            socket: invite_query(query, "socket").ok_or_else(bad)?,
            token: invite_query(query, "token").ok_or_else(bad)?,
        });
    }
    let rest = text.strip_prefix("tab-share://").ok_or_else(bad)?;
    let (addr, rest) = rest.split_once('/').ok_or_else(bad)?;
    let _: std::net::SocketAddr = addr.parse().map_err(|_| bad())?;
    let (share, query) = rest.split_once('?').ok_or_else(bad)?;
    if share.is_empty() || share.len() > 64 {
        return Err(bad());
    }
    let fingerprint = invite_query(query, "fp").ok_or_else(bad)?;
    if fingerprint.len() != 64 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    Ok(TabInvite::Lan {
        addr: addr.into(),
        share: share.into(),
        fingerprint,
        token: invite_query(query, "token").ok_or_else(bad)?,
    })
}

/// Resolve join input: an invite, or a bare token for
/// the default local guest socket.
pub fn resolve_join_input(
    session: &Option<String>,
    input: &str,
) -> Result<(std::path::PathBuf, String), String> {
    let input = input.trim();
    if input.starts_with("tab-share") {
        return match parse_tab_invite(input)? {
            TabInvite::Local { socket, token, .. } => Ok((socket.into(), token)),
            TabInvite::Lan { .. } => Err(
                "join-tab: LAN invite transport is the next slice (local invite works now)".into(),
            ),
        };
    }
    Ok((
        default_guest_socket_path(session.as_deref())?,
        input.to_string(),
    ))
}

#[cfg(test)]
mod invite_tests {
    use super::*;

    #[test]
    fn tab_invite_roundtrip_and_rejects_735() {
        let local =
            format_local_tab_invite("tabshare-1", "/run/user/1000/herdr-rtui/x.sock", "abc123");
        assert_eq!(
            parse_tab_invite(&local).unwrap(),
            TabInvite::Local {
                share: "tabshare-1".into(),
                socket: "/run/user/1000/herdr-rtui/x.sock".into(),
                token: "abc123".into(),
            }
        );
        let fp = "a".repeat(64);
        let lan = format_lan_tab_invite("192.168.1.5:7777", "tabshare-1", &fp, "abc123");
        assert!(matches!(
            parse_tab_invite(&lan).unwrap(),
            TabInvite::Lan { .. }
        ));
        for bad in [
            "",
            "tab-share://nope",
            "tab-share-local://x",
            "hc-share://1.2.3.4:1/x?fp=zz&token=t",
        ] {
            assert!(parse_tab_invite(bad).is_err(), "{bad}");
        }
        // QR renders for a local invite.
        assert!(!crate::sharing::qr_lines(&local).is_empty());
    }
}

// ---- Slice 1h: LAN/tailnet guest transport ----
//
// Opt-in only: `--tab-share-listen <addr>` with a
// private/loopback/tailnet address; public or
// unspecified addresses are refused (never public by
// default). TLS 1.3, self-signed cert generated per
// daemon run, SHA-256 fingerprint pinned in the invite;
// guest verifies fingerprint before sending its token.

pub fn lan_addr_allowed(addr: &std::net::SocketAddr) -> bool {
    match addr.ip() {
        std::net::IpAddr::V4(ip) => {
            ip.is_private() || ip.is_loopback() || crate::sharing::is_tailnet_ip(ip)
        }
        std::net::IpAddr::V6(ip) => ip.is_loopback(),
    }
}

pub struct LanEndpoint {
    pub addr: std::net::SocketAddr,
    pub fingerprint_hex: String,
    config: std::sync::Arc<rustls::ServerConfig>,
}

pub fn make_lan_endpoint(addr: std::net::SocketAddr) -> Result<LanEndpoint, String> {
    if !lan_addr_allowed(&addr) {
        return Err(format!(
            "tab-share listen {addr}: only private/LAN, tailnet, or loopback addresses (never public by default)"
        ));
    }
    let cert = rcgen::generate_simple_self_signed(vec!["herdr-rtui".to_string()])
        .map_err(|e| format!("tab-share cert: {e}"))?;
    let cert_der = cert.cert.der().clone();
    use sha2::Digest as _;
    let fingerprint_hex = sha2::Sha256::digest(cert_der.as_ref())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let key = rustls::pki_types::PrivateKeyDer::try_from(cert.key_pair.serialize_der())
        .map_err(|e| format!("tab-share key: {e}"))?;
    let provider = std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key)
        .map_err(|e| format!("tab-share TLS config: {e}"))?;
    Ok(LanEndpoint {
        addr,
        fingerprint_hex,
        config: std::sync::Arc::new(config),
    })
}

pub fn serve_guest_tls(
    listener: std::net::TcpListener,
    endpoint: LanEndpoint,
    store: std::sync::Arc<std::sync::Mutex<ShareStore>>,
    source: std::sync::Arc<dyn PaneSource + Send + Sync>,
) -> Result<(), String> {
    for stream in listener.incoming() {
        let stream = stream.map_err(|e| format!("tab-share LAN accept: {e}"))?;
        let config = endpoint.config.clone();
        let store = store.clone();
        let source = source.clone();
        std::thread::spawn(move || {
            let Ok(conn) = rustls::ServerConnection::new(config) else {
                return;
            };
            let mut tls = rustls::StreamOwned::new(conn, stream);
            serve_guest_stream(&mut tls, &store, source.as_ref());
        });
    }
    Ok(())
}

/// Shared guest connection loop over any stream
/// (Unix local or TLS LAN): hello-first, per-line cap,
/// per-verb re-authorize via handle_guest_line.
fn serve_guest_stream<S: std::io::Read + std::io::Write>(
    stream: &mut S,
    store: &std::sync::Arc<std::sync::Mutex<ShareStore>>,
    source: &dyn PaneSource,
) {
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    // Read byte-wise through a small buffer so the same
    // code works for Unix and TLS streams.
    struct RefStream<'a, S>(&'a mut S);
    impl<S: std::io::Read> std::io::Read for RefStream<'_, S> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(buf)
        }
    }
    let mut reader = BufReader::new(RefStream(stream));
    let mut session: Option<GuestSession> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let read = reader.by_ref().take(1024 * 1024 + 1).read_line(&mut line);
        match read {
            Ok(0) | Err(_) => return,
            Ok(_) if line.len() > 1024 * 1024 => return,
            Ok(_) => {
                let response = {
                    let mut guard = store.lock().unwrap();
                    handle_guest_line(&mut guard, &mut session, source, line.trim(), now_ms_pub())
                };
                if writeln!(reader.get_mut().0, "{response}").is_err() {
                    return;
                }
                let _ = reader.get_mut().0.flush();
            }
        }
    }
}

fn now_ms_pub() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug)]
struct TabPinnedVerifier {
    fingerprint: [u8; 32],
    provider: std::sync::Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for TabPinnedVerifier {
    fn verify_server_cert(
        &self,
        leaf: &rustls::pki_types::CertificateDer<'_>,
        _chain: &[rustls::pki_types::CertificateDer<'_>],
        _server: &rustls::pki_types::ServerName<'_>,
        _ocsp: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        use sha2::Digest as _;
        let presented: [u8; 32] = sha2::Sha256::digest(leaf.as_ref()).into();
        let mut diff = 0u8;
        for i in 0..32 {
            diff |= presented[i] ^ self.fingerprint[i];
        }
        if diff == 0 {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            ))
        }
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("tab-share requires TLS 1.3".into()))
    }
    fn verify_tls13_signature(
        &self,
        msg: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        sig: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            msg,
            cert,
            sig,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub fn connect_guest_tls(
    addr: &std::net::SocketAddr,
    fingerprint_hex: &str,
) -> Result<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>, String> {
    if fingerprint_hex.len() != 64 || !fingerprint_hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("join-tab: bad fingerprint".into());
    }
    let mut fingerprint = [0u8; 32];
    for (i, pair) in fingerprint_hex.as_bytes().chunks(2).enumerate() {
        fingerprint[i] = u8::from_str_radix(
            std::str::from_utf8(pair).map_err(|_| "bad fingerprint".to_string())?,
            16,
        )
        .map_err(|_| "bad fingerprint".to_string())?;
    }
    let sock = std::net::TcpStream::connect_timeout(addr, std::time::Duration::from_secs(5))
        .map_err(|e| format!("join-tab: cannot reach {addr}: {e} — same LAN/tailnet as host?"))?;
    let provider = std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = std::sync::Arc::new(TabPinnedVerifier {
        fingerprint,
        provider: provider.clone(),
    });
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::IpAddress(addr.ip().into());
    let conn = rustls::ClientConnection::new(std::sync::Arc::new(config), name)
        .map_err(|e| format!("join-tab TLS setup: {e}"))?;
    let mut tls = rustls::StreamOwned::new(conn, sock);
    while tls.conn.is_handshaking() {
        tls.conn.complete_io(&mut tls.sock).map_err(|e| {
            format!("join-tab TLS handshake failed: {e} — fingerprint mismatch; no token sent")
        })?;
    }
    Ok(tls)
}

#[cfg(test)]
mod lan_tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[test]
    fn lan_addr_policy_735() {
        for ok in [
            "127.0.0.1:7777",
            "192.168.1.5:7777",
            "10.0.0.2:7777",
            "100.100.1.2:7777",
        ] {
            assert!(lan_addr_allowed(&ok.parse().unwrap()), "{ok}");
        }
        for bad in ["0.0.0.0:7777", "8.8.8.8:7777", "[::]:7777"] {
            assert!(!lan_addr_allowed(&bad.parse().unwrap()), "{bad}");
        }
    }

    #[test]
    fn lan_tls_guest_roundtrip_735() {
        let mut store = ShareStore::new();
        let descriptor = TabDescriptor {
            tab_id: "tab-1".into(),
            name: "work".into(),
            tree: PaneTree::leaf("a"),
            float_pane: None,
            included_mods: Vec::new(),
            allow_private_mods: false,
        };
        let share = store.create_share(descriptor).unwrap();
        let now = now_ms_pub();
        let (_guest, token) = store
            .mint_guest(&share, "alice", GuestKind::Human, 3_600_000, now)
            .unwrap();
        let store = Arc::new(Mutex::new(store));
        let source: Arc<dyn PaneSource + Send + Sync> =
            Arc::new(HashMap::from([("a".to_string(), "lan pane".to_string())]));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let endpoint = make_lan_endpoint(addr).unwrap();
        let fp = endpoint.fingerprint_hex.clone();
        std::thread::spawn(move || {
            let _ = serve_guest_tls(listener, endpoint, store, source);
        });
        // Wrong fingerprint: handshake fails, no token sent.
        assert!(connect_guest_tls(&addr, &"b".repeat(64)).is_err());
        // Malformed fingerprints error, never panic/pad.
        for bad in [
            "b".repeat(66),
            "b".repeat(62),
            "z".repeat(64),
            String::new(),
        ] {
            let err = connect_guest_tls(&addr, &bad).unwrap_err();
            assert!(err.contains("bad fingerprint"), "{err}");
        }
        let mut tls = connect_guest_tls(&addr, &fp).unwrap();
        use std::io::{BufRead as _, BufReader, Write as _};
        writeln!(
            tls,
            "{}",
            serde_json::json!({"id":1,"verb":"hello","version":1,"token":token})
        )
        .unwrap();
        let mut reader = BufReader::new(tls);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.contains("\"ok\":true"), "{line}");
        writeln!(
            reader.get_mut(),
            "{}",
            serde_json::json!({"id":2,"verb":"snapshot"})
        )
        .unwrap();
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert!(line.contains("lan pane"), "{line}");
    }
}

#[cfg(test)]
mod mod_relay_tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn mod_panel_relay_only_included_735() {
        let mut store = ShareStore::new();
        let descriptor = TabDescriptor {
            tab_id: "tab-1".into(),
            name: "work".into(),
            tree: PaneTree::leaf("a"),
            float_pane: None,
            included_mods: vec![ModInclusion {
                name: "clock".into(),
                private: false,
            }],
            allow_private_mods: false,
        };
        let share = store.create_share(descriptor).unwrap();
        let now = 1_000_000u64;
        let (_g, token) = store
            .mint_guest(&share, "alice", GuestKind::Human, 3_600_000, now)
            .unwrap();
        // Excluded mod refused.
        assert!(store
            .set_mod_panel(&share, "secret-mod", serde_json::json!({"text": "no"}))
            .is_err());
        store
            .set_mod_panel(&share, "clock", serde_json::json!({"text": "12:00"}))
            .unwrap();
        let source: HashMap<String, String> = HashMap::new();
        let mut sess = None;
        let hello = handle_guest_line(
            &mut store,
            &mut sess,
            &source,
            &serde_json::json!({"id":1,"verb":"hello","version":1,"token":token}).to_string(),
            now,
        );
        assert!(hello.contains("\"ok\":true"), "{hello}");
        let snap = handle_guest_line(
            &mut store,
            &mut sess,
            &source,
            &serde_json::json!({"id":2,"verb":"snapshot"}).to_string(),
            now,
        );
        assert!(snap.contains("12:00"), "{snap}");
        assert!(!snap.contains("secret-mod"), "{snap}");
        // Frame footer shows the panel.
        let snap_v: serde_json::Value = serde_json::from_str(&snap).unwrap();
        let frame = render_guest_frame(&snap_v["result"], 40, 6, false);
        assert!(
            frame.iter().any(|l| l.contains("▸ clock: 12:00")),
            "{frame:?}"
        );
    }
}

/// Host TUI flow (refs #735): descriptor for the current
/// tab. Dock mod is included only when the host ticks it;
/// private inclusion needs explicit opt-in (warning in UI).
pub fn descriptor_for_tab(
    tab_id: &str,
    name: &str,
    tree: crate::layout::PaneTree,
    float_pane: Option<String>,
    dock_mod: Option<ModInclusion>,
    allow_private_mods: bool,
) -> TabDescriptor {
    TabDescriptor {
        tab_id: tab_id.to_string(),
        name: name.to_string(),
        tree,
        float_pane,
        included_mods: dock_mod.into_iter().collect(),
        allow_private_mods,
    }
}

#[cfg(not(unix))]
pub fn host_share_tab(
    _descriptor: &TabDescriptor,
    _session: Option<&str>,
    _guest_label: &str,
) -> Result<(String, Vec<String>), String> {
    Err("tab share host unsupported on this platform yet".into())
}
/// Owner-client: create share + mint local invite via the
/// daemon owner socket. Honest error when daemon absent.
#[cfg(unix)]
pub fn host_share_tab(
    descriptor: &TabDescriptor,
    session: Option<&str>,
    guest_label: &str,
) -> Result<(String, Vec<String>), String> {
    use std::io::{BufRead, BufReader, Write};
    let owner_path = default_owner_socket_path(session)?;
    let guest_path = default_guest_socket_path(session)?;
    let mut stream = std::os::unix::net::UnixStream::connect(&owner_path).map_err(|_| {
        "tab share daemon not running — start: herdr-rtui --tab-share-daemon".to_string()
    })?;
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| format!("tab share: {e}"))?);
    let mut call = |req: serde_json::Value| -> Result<serde_json::Value, String> {
        writeln!(stream, "{req}").map_err(|e| format!("tab share: {e}"))?;
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("tab share: {e}"))?;
        let v: serde_json::Value =
            serde_json::from_str(&line).map_err(|e| format!("tab share: {e}"))?;
        if v["ok"] == true {
            Ok(v["result"].clone())
        } else {
            Err(format!(
                "tab share: {}",
                v["error"].as_str().unwrap_or("daemon error")
            ))
        }
    };
    let created = call(serde_json::json!({
        "id": 1, "verb": "share.create", "descriptor": descriptor.to_json(),
    }))?;
    let share = created["share"]
        .as_str()
        .ok_or("tab share: daemon returned no share id")?
        .to_string();
    let invited = call(serde_json::json!({
        "id": 2, "verb": "guest.invite", "share": share,
        "label": guest_label,
        "socket": guest_path.to_string_lossy(),
    }))?;
    let invite = invited["invite"]
        .as_str()
        .ok_or("tab share: daemon returned no invite")?
        .to_string();
    let qr = invited["qr"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|r| r.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Ok((invite, qr))
}

/// Owner-client call helper (refs #832 1d host surface):
/// one verb over the daemon owner socket, honest error
/// when the daemon is absent.
#[cfg(unix)]
fn owner_call(
    session: Option<&str>,
    req: serde_json::Value,
) -> Result<serde_json::Value, String> {
    use std::io::{BufRead, BufReader, Write};
    let owner_path = default_owner_socket_path(session)?;
    let mut stream = std::os::unix::net::UnixStream::connect(&owner_path).map_err(|_| {
        "tab share daemon not running — start: herdr-rtui --tab-share-daemon".to_string()
    })?;
    let mut reader = BufReader::new(
        stream
            .try_clone()
            .map_err(|e| format!("tab share: {e}"))?,
    );
    writeln!(stream, "{req}").map_err(|e| format!("tab share: {e}"))?;
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("tab share: {e}"))?;
    let v: serde_json::Value =
        serde_json::from_str(&line).map_err(|e| format!("tab share: {e}"))?;
    if v["ok"] == true {
        Ok(v["result"].clone())
    } else {
        Err(format!(
            "tab share: {}",
            v["error"].as_str().unwrap_or("daemon error")
        ))
    }
}

/// Host roster for one share: guests with role/expiry,
/// marks (refs #832).
#[cfg(unix)]
pub fn host_roster(
    session: Option<&str>,
    share: &str,
) -> Result<serde_json::Value, String> {
    owner_call(
        session,
        serde_json::json!({"id": 1, "verb": "share.roster", "share": share}),
    )
}

/// Host revokes one guest immediately (marks/asks/clicks
/// cleared daemon-side, guest frame shows access-ended).
#[cfg(unix)]
pub fn host_revoke_guest(
    session: Option<&str>,
    share: &str,
    guest: &str,
) -> Result<serde_json::Value, String> {
    owner_call(
        session,
        serde_json::json!({
            "id": 1, "verb": "guest.revoke",
            "share": share, "guest": guest,
        }),
    )
}

/// Host invites a Participant (and optionally their bound
/// agent guest for ?ask) — returns (participant invite,
/// agent token when requested). Editor invites are
/// refused by the daemon by name, never downgraded.
#[cfg(unix)]
pub fn host_invite_participant(
    session: Option<&str>,
    share: &str,
    label: &str,
    with_agent: bool,
) -> Result<(String, Option<String>), String> {
    let guest_path = default_guest_socket_path(session)?;
    let invited = owner_call(
        session,
        serde_json::json!({
            "id": 1, "verb": "guest.invite", "share": share,
            "label": label, "role": "participant",
            "socket": guest_path.to_string_lossy(),
        }),
    )?;
    let invite = invited["invite"]
        .as_str()
        .ok_or("tab share: daemon returned no invite")?
        .to_string();
    let participant = invited["guest"].as_str().unwrap_or("").to_string();
    let agent_token = if with_agent && !participant.is_empty() {
        let minted = owner_call(
            session,
            serde_json::json!({
                "id": 2, "verb": "guest.mint", "share": share,
                "label": format!("{label}-agent"), "kind": "agent",
                "role": "participant", "agent_for": participant,
            }),
        )?;
        minted["token"].as_str().map(str::to_string)
    } else {
        None
    };
    Ok((invite, agent_token))
}

#[cfg(test)]
mod host_flow_tests {
    use super::*;

    #[test]
    fn descriptor_for_tab_dock_tick_735() {
        let tree = crate::layout::PaneTree::leaf("a");
        let plain = descriptor_for_tab("t1", "work", tree.clone(), None, None, false);
        assert!(plain.included_mods.is_empty());
        plain.validate().unwrap();
        let ticked = descriptor_for_tab(
            "t1",
            "work",
            tree.clone(),
            None,
            Some(ModInclusion {
                name: "clock".into(),
                private: false,
            }),
            false,
        );
        assert_eq!(ticked.included_mods.len(), 1);
        // Private ticked without opt-in refused by validation.
        let private = descriptor_for_tab(
            "t1",
            "work",
            tree,
            None,
            Some(ModInclusion {
                name: "secret".into(),
                private: true,
            }),
            false,
        );
        assert!(private.validate().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn host_share_tab_no_daemon_honest_735() {
        let dir = std::env::temp_dir().join(format!("tabshare-host-{}", std::process::id()));
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        let d = descriptor_for_tab(
            "t1",
            "work",
            crate::layout::PaneTree::leaf("a"),
            None,
            None,
            false,
        );
        let err = host_share_tab(&d, Some("no-daemon-735"), "guest").unwrap_err();
        assert!(
            err.contains("--tab-share-daemon") || err.contains("Unix only"),
            "{err}"
        );
    }
}

// ---- Roam Participant sub-slice 1a (refs #832) ----
//
// Participant role core: mark, ?ask to the guest's own
// bound agent, declared mod actions queued for host
// QuickJS dispatch, named refusals, revoke/expiry cache
// clearing. Guest Participant UI is sub-slice 1c; UiNode
// action descriptors are 1b; Editor/desktop are later
// slices and stay refused by name here.
#[cfg(test)]
mod participant_tests {
    use super::*;
    use std::collections::HashMap;

    fn descriptor() -> TabDescriptor {
        TabDescriptor {
            tab_id: "tab-1".into(),
            name: "work".into(),
            tree: PaneTree::leaf("a"),
            float_pane: None,
            included_mods: vec![ModInclusion {
                name: "clock".into(),
                private: false,
            }],
            allow_private_mods: false,
        }
    }

    fn owner(store: &mut ShareStore, req: serde_json::Value, now: u64) -> serde_json::Value {
        serde_json::from_str(&handle_owner_line(store, &req.to_string(), now)).unwrap()
    }

    fn guest(
        store: &mut ShareStore,
        sess: &mut Option<GuestSession>,
        req: serde_json::Value,
        now: u64,
    ) -> serde_json::Value {
        let source: HashMap<String, String> =
            HashMap::from([("a".to_string(), "pane text".to_string())]);
        serde_json::from_str(&handle_guest_line(
            store,
            sess,
            &source,
            &req.to_string(),
            now,
        ))
        .unwrap()
    }

    fn hello(
        store: &mut ShareStore,
        token: &str,
        now: u64,
    ) -> (Option<GuestSession>, serde_json::Value) {
        let mut sess = None;
        let reply = guest(
            store,
            &mut sess,
            serde_json::json!({"id":1,"verb":"hello","version":1,"token":token}),
            now,
        );
        (sess, reply)
    }

    fn mint(
        store: &mut ShareStore,
        share: &str,
        label: &str,
        kind: &str,
        role: &str,
        agent_for: Option<&str>,
        now: u64,
    ) -> serde_json::Value {
        owner(
            store,
            serde_json::json!({
                "id":1,"verb":"guest.mint","share":share,"label":label,
                "kind":kind,"role":role,"agent_for":agent_for,
            }),
            now,
        )
    }

    #[test]
    fn participant_ask_mark_click_and_named_refusals_832() {
        let mut store = ShareStore::new();
        let share = store.create_share(descriptor()).unwrap();
        let now = 1_000_000u64;
        // Editor mint is refused by name, not downgraded.
        let editor = mint(&mut store, &share, "ed", "human", "editor", None, now);
        assert_eq!(editor["ok"], false, "{editor}");
        assert!(
            editor["error"].as_str().unwrap().contains("editor"),
            "{editor}"
        );
        let alice = mint(
            &mut store,
            &share,
            "alice",
            "human",
            "participant",
            None,
            now,
        );
        let alice_id = alice["result"]["guest"].as_str().unwrap().to_string();
        let alice_token = alice["result"]["token"].as_str().unwrap().to_string();
        assert_eq!(alice["result"]["role"], "participant");
        let bob = mint(&mut store, &share, "bob", "human", "viewer", None, now);
        let bob_token = bob["result"]["token"].as_str().unwrap().to_string();
        // agent_for must name a live participant: viewer target refused.
        let bad_agent = mint(
            &mut store,
            &share,
            "bob-agent",
            "agent",
            "participant",
            Some(bob["result"]["guest"].as_str().unwrap()),
            now,
        );
        assert_eq!(bad_agent["ok"], false, "{bad_agent}");
        let agent = mint(
            &mut store,
            &share,
            "alice-agent",
            "agent",
            "participant",
            Some(&alice_id),
            now,
        );
        let agent_token = agent["result"]["token"].as_str().unwrap().to_string();
        let carol = mint(
            &mut store,
            &share,
            "carol",
            "human",
            "participant",
            None,
            now,
        );
        let carol_id = carol["result"]["guest"].as_str().unwrap().to_string();
        let carol_agent = mint(
            &mut store,
            &share,
            "carol-agent",
            "agent",
            "participant",
            Some(&carol_id),
            now,
        );
        let carol_agent_token = carol_agent["result"]["token"].as_str().unwrap().to_string();

        // Declared mod action in the relayed panel.
        let panel = owner(
            &mut store,
            serde_json::json!({
                "id":2,"verb":"mod.panel","share":share,"mod":"clock",
                "panel":{"type":"div","children":[
                    {"type":"button","text":"Refresh","on_click":"refresh"}
                ]},
            }),
            now,
        );
        assert_eq!(panel["ok"], true, "{panel}");

        let (mut alice_sess, hello_reply) = hello(&mut store, &alice_token, now);
        assert_eq!(hello_reply["result"]["role"], "participant");
        let (mut bob_sess, _) = hello(&mut store, &bob_token, now);
        let (mut agent_sess, _) = hello(&mut store, &agent_token, now);
        let (mut carol_agent_sess, _) = hello(&mut store, &carol_agent_token, now);

        // Viewer refusals are named, not silently dropped.
        for verb in ["ask", "mark", "mod.click", "input", "desktop.observe"] {
            let reply = guest(
                &mut store,
                &mut bob_sess,
                serde_json::json!({"id":2,"verb":verb,"pane":"a","x":1,"y":1,
                                   "text":"hi","mod":"clock","action":"refresh"}),
                now + 1,
            );
            assert_eq!(reply["ok"], false, "{verb}: {reply}");
            assert!(
                reply["error"].as_str().unwrap().starts_with("refused:"),
                "{verb}: {reply}"
            );
        }
        // Participant typing / HANDOVER / desktop refused by name.
        for verb in ["input", "handover", "desktop.act"] {
            let reply = guest(
                &mut store,
                &mut alice_sess,
                serde_json::json!({"id":3,"verb":verb,"pane":"a","text":"ls\n"}),
                now + 1,
            );
            assert_eq!(reply["ok"], false, "{verb}: {reply}");
            assert!(
                reply["error"].as_str().unwrap().starts_with("refused:"),
                "{verb}: {reply}"
            );
        }
        // Bad token stays one generic denial (no oracle).
        let (mut bad_sess, bad) = hello(&mut store, &"00".repeat(32), now);
        assert_eq!(bad["error"], "denied");
        assert!(bad_sess.is_none());

        // Alice marks; bob sees the mark, viewer cannot mark.
        let marked = guest(
            &mut store,
            &mut alice_sess,
            serde_json::json!({"id":4,"verb":"mark","pane":"a","x":2,"y":1,"note":"here"}),
            now + 2,
        );
        assert_eq!(marked["ok"], true, "{marked}");
        let bob_snap = guest(
            &mut store,
            &mut bob_sess,
            serde_json::json!({"id":5,"verb":"snapshot"}),
            now + 2,
        );
        assert_eq!(bob_snap["result"]["marks"][0]["note"], "here");
        assert_eq!(bob_snap["result"]["marks"][0]["label"], "alice");
        // Mark on an out-of-share pane is denied.
        let outside = guest(
            &mut store,
            &mut alice_sess,
            serde_json::json!({"id":6,"verb":"mark","pane":"secret","x":0,"y":0}),
            now + 2,
        );
        assert_eq!(outside["error"], "denied");

        // ?ask routes to alice's own agent only.
        let asked = guest(
            &mut store,
            &mut alice_sess,
            serde_json::json!({"id":7,"verb":"ask","text":"what is failing?"}),
            now + 3,
        );
        assert_eq!(asked["ok"], true, "{asked}");
        assert_eq!(asked["result"]["to"], "your own agent");
        let ask_id = asked["result"]["ask"].as_str().unwrap().to_string();
        // Bob's snapshot never carries alice's ask text.
        let bob_snap = guest(
            &mut store,
            &mut bob_sess,
            serde_json::json!({"id":8,"verb":"snapshot"}),
            now + 3,
        );
        assert!(!bob_snap.to_string().contains("what is failing?"));
        // Owner socket cannot read or answer asks.
        let owner_ask = owner(
            &mut store,
            serde_json::json!({"id":9,"verb":"ask.list","share":share}),
            now + 3,
        );
        assert_eq!(owner_ask["ok"], false, "{owner_ask}");
        assert!(
            owner_ask["error"].as_str().unwrap().contains("own agent"),
            "{owner_ask}"
        );
        // Carol's agent sees nothing of alice's thread and
        // cannot answer it.
        let carol_poll = guest(
            &mut store,
            &mut carol_agent_sess,
            serde_json::json!({"id":10,"verb":"ask.poll"}),
            now + 3,
        );
        assert_eq!(carol_poll["result"]["asks"].as_array().unwrap().len(), 0);
        let carol_answer = guest(
            &mut store,
            &mut carol_agent_sess,
            serde_json::json!({"id":11,"verb":"ask.answer","ask":ask_id,"text":"hijack"}),
            now + 3,
        );
        assert_eq!(carol_answer["ok"], false, "{carol_answer}");
        // Alice's own agent polls and answers; alice sees it.
        let poll = guest(
            &mut store,
            &mut agent_sess,
            serde_json::json!({"id":12,"verb":"ask.poll"}),
            now + 4,
        );
        assert_eq!(poll["result"]["asks"][0]["text"], "what is failing?");
        let answered = guest(
            &mut store,
            &mut agent_sess,
            serde_json::json!({"id":13,"verb":"ask.answer","ask":ask_id,"text":"the build"}),
            now + 4,
        );
        assert_eq!(answered["ok"], true, "{answered}");
        let alice_snap = guest(
            &mut store,
            &mut alice_sess,
            serde_json::json!({"id":14,"verb":"snapshot"}),
            now + 5,
        );
        assert_eq!(alice_snap["result"]["asks"][0]["answer"], "the build");
        assert_eq!(alice_snap["result"]["role"], "participant");

        // Declared mod action queues for host dispatch;
        // undeclared action and excluded mod refused by name.
        let clicked = guest(
            &mut store,
            &mut alice_sess,
            serde_json::json!({"id":15,"verb":"mod.click","mod":"clock","action":"refresh"}),
            now + 6,
        );
        assert_eq!(clicked["ok"], true, "{clicked}");
        for (mod_name, action) in [("clock", "explode"), ("secret-mod", "refresh")] {
            let reply = guest(
                &mut store,
                &mut alice_sess,
                serde_json::json!({"id":16,"verb":"mod.click","mod":mod_name,"action":action}),
                now + 6,
            );
            assert_eq!(reply["ok"], false, "{reply}");
            assert!(
                reply["error"].as_str().unwrap().starts_with("refused:"),
                "{reply}"
            );
        }
        let drained = owner(
            &mut store,
            serde_json::json!({"id":17,"verb":"mod.clicks","share":share}),
            now + 6,
        );
        assert_eq!(drained["result"]["clicks"].as_array().unwrap().len(), 1);
        assert_eq!(drained["result"]["clicks"][0]["action"], "refresh");
        assert_eq!(drained["result"]["clicks"][0]["guest"], alice_id);

        // Revoke cuts alice immediately and clears her
        // marks + ask thread from the share.
        let revoked = owner(
            &mut store,
            serde_json::json!({"id":18,"verb":"guest.revoke","share":share,"guest":alice_id}),
            now + 7,
        );
        assert_eq!(revoked["ok"], true, "{revoked}");
        let after = guest(
            &mut store,
            &mut alice_sess,
            serde_json::json!({"id":19,"verb":"snapshot"}),
            now + 7,
        );
        assert_eq!(after["error"], "denied");
        let bob_snap = guest(
            &mut store,
            &mut bob_sess,
            serde_json::json!({"id":20,"verb":"snapshot"}),
            now + 7,
        );
        assert_eq!(bob_snap["result"]["marks"].as_array().unwrap().len(), 0);
        assert!(
            bob_snap["result"]["roster"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["label"] != "alice"),
            "revoked guest still in roster: {bob_snap}"
        );
        let poll = guest(
            &mut store,
            &mut agent_sess,
            serde_json::json!({"id":21,"verb":"ask.poll"}),
            now + 7,
        );
        assert_eq!(poll["result"]["asks"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn guest_text_escape_injection_refused_832() {
        // OSC 52 clipboard payload + CSI, in every guest
        // text surface that renders in another terminal.
        let osc52 = "\u{1b}]52;c;aGVsbG8=\u{7}";
        let csi = "\u{1b}[2J";
        let mut store = ShareStore::new();
        let share = store.create_share(descriptor()).unwrap();
        let now = 3_000_000u64;
        // Guest label at mint.
        let bad_label = mint(
            &mut store,
            &share,
            &format!("eve{osc52}"),
            "human",
            "participant",
            None,
            now,
        );
        assert_eq!(bad_label["ok"], false, "{bad_label}");
        let alice = mint(&mut store, &share, "alice", "human", "participant", None, now);
        let alice_id = alice["result"]["guest"].as_str().unwrap().to_string();
        let alice_token = alice["result"]["token"].as_str().unwrap().to_string();
        let agent = mint(
            &mut store,
            &share,
            "alice-agent",
            "agent",
            "participant",
            Some(&alice_id),
            now,
        );
        let agent_token = agent["result"]["token"].as_str().unwrap().to_string();
        let (mut alice_sess, _) = hello(&mut store, &alice_token, now);
        let (mut agent_sess, _) = hello(&mut store, &agent_token, now);
        // Mark note.
        let marked = guest(
            &mut store,
            &mut alice_sess,
            serde_json::json!({"id":2,"verb":"mark","pane":"a","x":0,"y":0,
                               "note":format!("hi{osc52}")}),
            now + 1,
        );
        assert_eq!(marked["ok"], false, "{marked}");
        assert!(marked["error"].as_str().unwrap().contains("control"));
        assert_eq!(store.marks(&share).len(), 0);
        // Ask text (newline/tab still allowed).
        let asked = guest(
            &mut store,
            &mut alice_sess,
            serde_json::json!({"id":3,"verb":"ask","text":format!("hi{csi}")}),
            now + 1,
        );
        assert_eq!(asked["ok"], false, "{asked}");
        let asked = guest(
            &mut store,
            &mut alice_sess,
            serde_json::json!({"id":4,"verb":"ask","text":"line one\n\tline two"}),
            now + 1,
        );
        assert_eq!(asked["ok"], true, "{asked}");
        let ask_id = asked["result"]["ask"].as_str().unwrap().to_string();
        // Answer text.
        let answered = guest(
            &mut store,
            &mut agent_sess,
            serde_json::json!({"id":5,"verb":"ask.answer","ask":ask_id,
                               "text":format!("ok{osc52}")}),
            now + 2,
        );
        assert_eq!(answered["ok"], false, "{answered}");
        // Stored thread carries no escape bytes at all.
        let snap = guest(
            &mut store,
            &mut alice_sess,
            serde_json::json!({"id":6,"verb":"snapshot"}),
            now + 2,
        );
        assert!(!snap.to_string().contains("\\u001b"), "{snap}");
        assert_eq!(snap["result"]["asks"][0]["answer"], serde_json::Value::Null);
    }

    #[test]
    fn participant_expiry_clears_marks_and_asks_832() {
        let mut store = ShareStore::new();
        let share = store.create_share(descriptor()).unwrap();
        let now = 2_000_000u64;
        let (guest_id, token) = store
            .mint_guest_role(
                &share,
                "short",
                GuestKind::Human,
                GuestRole::Participant,
                None,
                1_000,
                now,
                false,
            )
            .unwrap();
        let (mut sess, _) = hello(&mut store, &token, now);
        let marked = guest(
            &mut store,
            &mut sess,
            serde_json::json!({"id":2,"verb":"mark","pane":"a","x":0,"y":0}),
            now + 1,
        );
        assert_eq!(marked["ok"], true, "{marked}");
        assert_eq!(store.marks(&share).len(), 1);
        // After expiry: denied, and purge clears the cache.
        let after = guest(
            &mut store,
            &mut sess,
            serde_json::json!({"id":3,"verb":"snapshot"}),
            now + 2_000,
        );
        assert_eq!(after["error"], "denied");
        assert_eq!(store.marks(&share).len(), 0);
        assert!(store.roster(&share, now + 2_000).unwrap().is_empty());
        let _ = guest_id;
    }
}

// ---- Roam UiNode descriptors sub-slice 1b (refs #832) ----
#[cfg(test)]
mod uinode_tests {
    use super::*;
    use std::collections::HashMap;

    fn setup() -> (ShareStore, String, String) {
        let mut store = ShareStore::new();
        let descriptor = TabDescriptor {
            tab_id: "tab-1".into(),
            name: "work".into(),
            tree: PaneTree::leaf("a"),
            float_pane: None,
            included_mods: vec![ModInclusion {
                name: "clock".into(),
                private: false,
            }],
            allow_private_mods: false,
        };
        let share = store.create_share(descriptor).unwrap();
        let (_g, token) = store
            .mint_guest_role(
                &share,
                "alice",
                GuestKind::Human,
                GuestRole::Participant,
                None,
                3_600_000,
                0,
                false,
            )
            .unwrap();
        (store, share, token)
    }

    fn guest(
        store: &mut ShareStore,
        sess: &mut Option<GuestSession>,
        req: serde_json::Value,
        now: u64,
    ) -> serde_json::Value {
        let source: HashMap<String, String> = HashMap::new();
        serde_json::from_str(&handle_guest_line(store, sess, &source, &req.to_string(), now))
            .unwrap()
    }

    #[test]
    fn descriptor_role_effect_confirm_checked_832() {
        let (mut store, share, token) = setup();
        // Panel with: confirm action, desktop-effect
        // action, editor-role action, canvas degradation,
        // and a data payload carrying on_click (declares
        // nothing — 1a nested-string check replaced).
        let revision = store
            .set_mod_panel(
                &share,
                "clock",
                serde_json::json!({
                    "type": "v_flex",
                    "children": [
                        {"type": "button", "text": "Refresh", "on_click": "refresh",
                         "action": {"id": "refresh", "label": "Refresh",
                                    "role": "participant", "effect": "mod",
                                    "confirm": true}},
                        {"type": "button", "text": "Stop", "on_click": "stop",
                         "action": {"id": "stop", "effect": "desktop"}},
                        {"type": "button", "text": "Type", "on_click": "type_it",
                         "action": {"id": "type_it", "role": "editor",
                                     "effect": "pane-input"}},
                        {"type": "canvas", "shapes": []},
                        {"type": "text", "text": "data",
                         "payload": {"on_click": "sneaky"}},
                    ]
                }),
            )
            .unwrap();
        assert_eq!(revision, 1);
        // Stable node ids assigned; authored kept.
        let wire = store.mod_panels_wire(&share);
        assert_eq!(wire["clock"]["revision"], 1);
        assert_eq!(wire["clock"]["tree"]["id"], "clock:0");
        assert_eq!(wire["clock"]["actions"].as_array().unwrap().len(), 3);
        assert!(
            wire["clock"]["degraded"]
                .to_string()
                .contains("canvas: text fallback"),
            "{wire}"
        );
        // Second push bumps revision.
        let revision = store
            .set_mod_panel(
                &share,
                "clock",
                serde_json::json!({"type": "text", "text": "12:00"}),
            )
            .unwrap();
        assert_eq!(revision, 2);
        // Restore action panel for click checks.
        store
            .set_mod_panel(
                &share,
                "clock",
                serde_json::json!({
                    "type": "v_flex",
                    "children": [
                        {"type": "button", "text": "Refresh", "on_click": "refresh",
                         "action": {"id": "refresh", "confirm": true}},
                        {"type": "button", "text": "Stop", "on_click": "stop",
                         "action": {"id": "stop", "effect": "desktop"}},
                        {"type": "button", "text": "Type", "on_click": "type_it",
                         "action": {"id": "type_it", "role": "editor",
                                     "effect": "pane-input"}},
                        {"type": "text", "text": "data",
                         "payload": {"on_click": "sneaky"}},
                    ]
                }),
            )
            .unwrap();

        let mut sess = None;
        let hello = guest(
            &mut store,
            &mut sess,
            serde_json::json!({"id":1,"verb":"hello","version":1,"token":token,
                               "capabilities":["point","mark","ask","actions","tone"]}),
            10,
        );
        assert_eq!(hello["ok"], true, "{hello}");
        // Confirm required first.
        let reply = guest(
            &mut store,
            &mut sess,
            serde_json::json!({"id":2,"verb":"mod.click","mod":"clock","action":"refresh"}),
            11,
        );
        assert!(reply["error"].as_str().unwrap().contains("needs confirm"), "{reply}");
        let reply = guest(
            &mut store,
            &mut sess,
            serde_json::json!({"id":3,"verb":"mod.click","mod":"clock",
                               "action":"refresh","confirm":true}),
            11,
        );
        assert_eq!(reply["ok"], true, "{reply}");
        // Desktop effect refused by name, never queued.
        let reply = guest(
            &mut store,
            &mut sess,
            serde_json::json!({"id":4,"verb":"mod.click","mod":"clock",
                               "action":"stop","confirm":true}),
            11,
        );
        assert!(
            reply["error"].as_str().unwrap().contains("effect desktop"),
            "{reply}"
        );
        // Editor-role descriptor refused by name.
        let reply = guest(
            &mut store,
            &mut sess,
            serde_json::json!({"id":5,"verb":"mod.click","mod":"clock",
                               "action":"type_it","confirm":true}),
            11,
        );
        assert!(
            reply["error"].as_str().unwrap().contains("needs role editor"),
            "{reply}"
        );
        // Data-payload on_click declares nothing.
        let reply = guest(
            &mut store,
            &mut sess,
            serde_json::json!({"id":6,"verb":"mod.click","mod":"clock",
                               "action":"sneaky","confirm":true}),
            11,
        );
        assert!(
            reply["error"].as_str().unwrap().contains("not declared"),
            "{reply}"
        );
        // Only the confirmed refresh queued.
        let clicks = store.drain_mod_clicks(&share);
        assert_eq!(clicks.len(), 1);
        assert_eq!(clicks[0].action, "refresh");
    }

    #[test]
    fn face_without_actions_capability_refused_by_name_832() {
        let (mut store, share, token) = setup();
        store
            .set_mod_panel(
                &share,
                "clock",
                serde_json::json!({"type": "button", "text": "Refresh",
                                   "on_click": "refresh"}),
            )
            .unwrap();
        let mut sess = None;
        guest(
            &mut store,
            &mut sess,
            serde_json::json!({"id":1,"verb":"hello","version":1,"token":token,
                               "capabilities":["point","roster"]}),
            10,
        );
        let reply = guest(
            &mut store,
            &mut sess,
            serde_json::json!({"id":2,"verb":"mod.click","mod":"clock","action":"refresh"}),
            11,
        );
        assert!(
            reply["error"]
                .as_str()
                .unwrap()
                .contains("did not declare the actions capability"),
            "{reply}"
        );
        assert_eq!(store.drain_mod_clicks(&share).len(), 0);
    }
}

// ---- Guest Participant UI sub-slice 1c (refs #832) ----
#[cfg(test)]
mod guest_ui_tests {
    use super::*;

    fn participant_snapshot() -> serde_json::Value {
        serde_json::json!({
            "revision": 3,
            "role": "participant",
            "descriptor": {
                "tab_id": "tab-1", "name": "work",
                "tree": {"leaf": "a"},
                "float_pane": null,
                "included_mods": [{"name": "clock", "private": false}],
                "allow_private_mods": false
            },
            "panes": {"a": {"text": "build ok\nsecond line"}},
            "roster": [
                {"guest": "guest-1", "label": "alice", "kind": "human",
                 "role": "participant", "color": "teal", "pointer": null},
                {"guest": "guest-2", "label": "bob", "kind": "human",
                 "role": "viewer", "color": "amber", "pointer": null}
            ],
            "marks": [
                {"guest": "guest-1", "label": "alice", "color": "teal",
                 "pane": "a", "x": 2, "y": 0, "note": "here", "at_ms": 1}
            ],
            "asks": [
                {"id": "ask-1", "from": "guest-1",
                 "text": "what is failing?", "answer": "the build", "at_ms": 1}
            ],
            "mods": {
                "clock": {
                    "revision": 1,
                    "tree": {"type": "button", "text": "Refresh",
                             "on_click": "refresh", "id": "clock:0"},
                    "actions": [
                        {"id": "refresh", "label": "Refresh",
                         "role": "participant", "effect": "mod",
                         "confirm": true},
                        {"id": "stop", "label": "Stop",
                         "role": "participant", "effect": "desktop",
                         "confirm": false}
                    ],
                    "degraded": []
                }
            }
        })
    }

    #[test]
    fn participant_frame_exact_832() {
        let frame = render_guest_frame(&participant_snapshot(), 60, 10, false);
        assert_eq!(frame[0], "● work · participant · alice(teal/P) bob(amber/V)");
        assert!(frame[2].contains('✚'), "mark glyph: {frame:?}");
        // Desktop-effect action never offered as a key.
        let joined = frame.join("\n");
        assert!(joined.contains("[1 clock:Refresh]"), "{joined}");
        assert!(!joined.contains("clock:Stop"), "{joined}");
        assert!(joined.contains("? what is failing? → the build"), "{joined}");
        assert!(
            frame[9].starts_with("? ask own agent · m mark"),
            "{frame:?}"
        );
    }

    #[test]
    fn draft_is_private_and_confirm_named_832() {
        let ui = GuestUi {
            draft: Some("secret draft".into()),
            ..Default::default()
        };
        let frame = render_guest_frame_ui(&participant_snapshot(), 60, 10, false, &ui);
        assert!(
            frame.join("\n").contains("?ask (private draft) secret draft"),
            "{frame:?}"
        );
        let ui = GuestUi {
            confirm: Some(("clock".into(), "refresh".into(), "Refresh".into())),
            ..Default::default()
        };
        let frame = render_guest_frame_ui(&participant_snapshot(), 60, 10, false, &ui);
        assert!(frame.join("\n").contains("confirm clock:Refresh? y/n"), "{frame:?}");
    }

    #[test]
    fn revoked_frame_clears_tab_832() {
        let ui = GuestUi {
            revoked: true,
            ..Default::default()
        };
        let frame = render_guest_frame_ui(&serde_json::json!({}), 60, 5, false, &ui);
        assert_eq!(frame[0], "● access ended (revoked or expired)");
        assert_eq!(frame[1], "guest cache cleared · q leave");
        assert!(!frame.join("\n").contains("work"));
    }

    #[test]
    fn viewer_frame_offers_no_actions_832() {
        let mut snap = participant_snapshot();
        snap["role"] = serde_json::json!("viewer");
        snap["asks"] = serde_json::json!([]);
        let frame = render_guest_frame(&snap, 60, 10, false);
        let joined = frame.join("\n");
        assert!(!joined.contains("[1 clock:Refresh]"), "{joined}");
        assert!(frame[9].starts_with("viewer: point only"), "{frame:?}");
    }
}

// ---- Host surface + dispatch sub-slice 1d (refs #832) ----
#[cfg(test)]
mod host_dispatch_tests {
    use super::*;

    #[test]
    fn panel_rows_to_tree_832() {
        let tree = panel_rows_to_tree(&serde_json::json!([
            {"kind": "text", "text": "12:00"},
            {"kind": "button", "id": "refresh", "label": "Refresh"},
            {"kind": "group", "label": "More", "rows": [
                {"kind": "button", "id": "stop", "label": "Stop"}
            ]},
            {"kind": "canvas"},
        ]));
        assert_eq!(tree["type"], "v_flex");
        assert_eq!(tree["children"][1]["type"], "button");
        assert_eq!(tree["children"][1]["on_click"], "refresh");
        assert_eq!(tree["children"][2]["children"][0]["on_click"], "stop");
        assert!(
            tree["children"][3]["text"]
                .as_str()
                .unwrap()
                .contains("canvas"),
            "{tree}"
        );
    }

    #[test]
    fn drain_clicks_for_one_mod_keeps_others_832() {
        let mut store = ShareStore::new();
        let descriptor = TabDescriptor {
            tab_id: "tab-1".into(),
            name: "work".into(),
            tree: PaneTree::leaf("a"),
            float_pane: None,
            included_mods: vec![
                ModInclusion {
                    name: "clock".into(),
                    private: false,
                },
                ModInclusion {
                    name: "counter".into(),
                    private: false,
                },
            ],
            allow_private_mods: false,
        };
        let share = store.create_share(descriptor).unwrap();
        for (mod_name, action) in [("clock", "refresh"), ("counter", "inc")] {
            store
                .set_mod_panel(
                    &share,
                    mod_name,
                    serde_json::json!({"type": "button", "text": action,
                                       "on_click": action}),
                )
                .unwrap();
            store
                .queue_mod_click(
                    &share,
                    "guest-1",
                    GuestRole::Participant,
                    mod_name,
                    action,
                    false,
                    1,
                )
                .unwrap();
        }
        let drained = store.drain_mod_clicks_for(&share, "clock");
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].action, "refresh");
        let rest = store.drain_mod_clicks(&share);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].mod_name, "counter");
    }
}

// ---- Authored descriptor through PanelHost (refs #832) ----
#[cfg(test)]
mod authored_descriptor_tests {
    use super::*;

    #[test]
    fn authored_editor_desktop_refused_participant_dispatches_832() {
        // PanelHost rows as headless panel_rows emits them
        // for authored descriptors: editor-role and
        // desktop-effect actions must stay restricted for
        // a Participant; participant/mod still queues.
        let rows = serde_json::json!([
            {"kind": "button", "id": "refresh", "label": "Refresh",
             "action": {"id": "refresh", "label": "Refresh",
                        "role": "participant", "effect": "mod",
                        "confirm": false}},
            {"kind": "button", "id": "type_it", "label": "Type",
             "action": {"id": "type_it", "label": "Type",
                        "role": "editor", "effect": "pane-input",
                        "confirm": false}},
            {"kind": "button", "id": "stop", "label": "Stop",
             "action": {"id": "stop", "label": "Stop",
                        "role": "participant", "effect": "desktop",
                        "confirm": false}},
        ]);
        let tree = panel_rows_to_tree(&rows);
        let mut store = ShareStore::new();
        let descriptor = TabDescriptor {
            tab_id: "tab-1".into(),
            name: "work".into(),
            tree: PaneTree::leaf("a"),
            float_pane: None,
            included_mods: vec![ModInclusion {
                name: "clock".into(),
                private: false,
            }],
            allow_private_mods: false,
        };
        let share = store.create_share(descriptor).unwrap();
        store.set_mod_panel(&share, "clock", tree).unwrap();
        for (action, needle) in [
            ("type_it", "needs role editor"),
            ("stop", "effect desktop"),
        ] {
            let err = store
                .queue_mod_click(
                    &share,
                    "guest-1",
                    GuestRole::Participant,
                    "clock",
                    action,
                    true,
                    1,
                )
                .unwrap_err();
            assert!(
                format!("{err:?}").contains(needle),
                "{action}: {err:?}"
            );
        }
        store
            .queue_mod_click(
                &share,
                "guest-1",
                GuestRole::Participant,
                "clock",
                "refresh",
                false,
                1,
            )
            .unwrap();
        let clicks = store.drain_mod_clicks(&share);
        assert_eq!(clicks.len(), 1);
        assert_eq!(clicks[0].action, "refresh");
    }
}
