//! Space / machine domain: space identity
//! (machine + dir), labels, spawn placeholders,
//! rename commit, machine/space nodes, and the
//! space-stack view.
//!
//! Principle: Layout.
//! Class: identity.
//! Boundary: space is derived (machine + repo/exact dir), not a container; identity labels written to hc are additive rtui.* extensions.
//! Stock upstream: works — exact-dir fallback when repo identity is unknown.

use crate::{config, git_space, hc, App};
use crate::{MachineState, ask_is_agent, is_main_anchor, machine_state, pin_label, terminal_row_text};

/// Space stack state (refs #556): which space is
/// stacked, the expanded pane last seen (so `cd` out /
/// close of the expanded pane can land on a neighbour
/// instead of exiting), and the exact return point.
#[derive(Debug, Clone)]
pub(crate) struct SpaceStackState {
    pub(crate) space: SpaceId,
    /// Worktree branch stack (refs #768): (worktree
    /// root, branch label) when the stack is one
    /// branch's panes, entered from the branch row.
    /// None = the whole space (refs #556).
    pub(crate) group: Option<(String, String)>,
    expanded_address: String,
    expanded_pos: usize,
    pub(crate) return_tab: usize,
    pub(crate) return_address: Option<String>,
}

/// Live panes of one space in sidebar order (refs
/// #556): repo spaces list worktree groups main-first
/// then branch-alphabetical, panes in snapshot order
/// inside a group; folds never hide a member. Derived
/// per call, so `cd` in joins and `cd` out / close
/// leaves with no stored membership to stale.
pub(crate) fn space_member_indices(
    app: &App,
    snap: &hc::Snapshot,
    id: &SpaceId,
) -> Vec<usize> {
    app.visible_terminals_fold(snap, false)
        .into_iter()
        .filter(|&i| terminal_space_id(snap, &snap.terminals[i]) == *id)
        .collect()
}

/// Members of the stack `st` names (refs #556/#768):
/// the whole space, or one worktree branch of it.
pub(crate) fn stack_member_indices(
    app: &App,
    snap: &hc::Snapshot,
    st: &SpaceStackState,
) -> Vec<usize> {
    let members = space_member_indices(app, snap, &st.space);
    match &st.group {
        None => members,
        Some((key, _)) => members
            .into_iter()
            .filter(|&i| {
                terminal_git(snap, &snap.terminals[i])
                    .is_some_and(|git| &git.worktree_root == key)
            })
            .collect(),
    }
}

/// Enter the space stack for `id` (refs #556): expanded
/// is the pane you were on if it is in the space, else
/// the space's last-used pane, else the first sidebar
/// member. Entering from another space stack keeps the
/// original return point; re-entering the same space is
/// a no-op (never a fold). None: no live panes (empty
/// bookmark spawn is the caller's route).
pub(crate) fn enter_space_stack(
    app: &mut App,
    snap: &hc::Snapshot,
    id: &SpaceId,
) -> Option<String> {
    let members = space_member_indices(app, snap, id);
    enter_stack(app, snap, id, None, members, &format!("space {}", id.label()))
}

/// Enter one worktree branch's stack (refs #768): the
/// branch row is a door — click / Enter stacks that
/// worktree's panes view-only, exactly like the
/// space-name click stacks the space. Never a git
/// checkout, never a layout change; `~` exits to the
/// return point. None: no live panes in the branch.
pub(crate) fn enter_group_stack(
    app: &mut App,
    snap: &hc::Snapshot,
    id: &SpaceId,
    key: &str,
    label: &str,
) -> Option<String> {
    let members: Vec<usize> = space_member_indices(app, snap, id)
        .into_iter()
        .filter(|&i| {
            terminal_git(snap, &snap.terminals[i])
                .is_some_and(|git| git.worktree_root == key)
        })
        .collect();
    enter_stack(
        app,
        snap,
        id,
        Some((key.to_string(), label.to_string())),
        members,
        &format!("worktree {label}"),
    )
}

fn enter_stack(
    app: &mut App,
    snap: &hc::Snapshot,
    id: &SpaceId,
    group: Option<(String, String)>,
    members: Vec<usize>,
    what: &str,
) -> Option<String> {
    if members.is_empty() {
        return None;
    }
    let count = members.len();
    let plural = if count == 1 { "" } else { "s" };
    if app.space_stack.as_ref().is_some_and(|st| {
        &st.space == id
            && st.group.as_ref().map(|(k, _)| k)
                == group.as_ref().map(|(k, _)| k)
    }) {
        return Some(format!(
            "{what} stack ({count} terminal{plural}) \u{2014} ~ exits"
        ));
    }
    let expanded = if members.contains(&app.selected) {
        app.selected
    } else if let Some(addr) = app.space_last_used.get(id) {
        members
            .iter()
            .copied()
            .find(|&i| snap.terminals[i].address == *addr)
            .unwrap_or(members[0])
    } else {
        members[0]
    };
    let (return_tab, return_address) = match &app.space_stack {
        Some(st) => (st.return_tab, st.return_address.clone()),
        None => (
            app.active_tab,
            snap.terminals
                .get(app.selected)
                .map(|t| t.address.clone()),
        ),
    };
    app.active_space = Some(id.clone());
    app.selected_space_row = Some(id.clone());
    app.selected_group_row = None;
    app.selected_machine = None;
    app.folded_spaces.remove(id);
    app.folded_machines.remove(&id.machine);
    if let Some((key, _)) = &group {
        app.folded_groups.remove(&(id.clone(), key.clone()));
    }
    app.accordion_apply(snap, id);
    app.sidebar_scroll = None;
    app.selected = expanded;
    app.space_stack = Some(SpaceStackState {
        space: id.clone(),
        group,
        expanded_address: snap.terminals[expanded].address.clone(),
        expanded_pos: members
            .iter()
            .position(|&i| i == expanded)
            .unwrap_or(0),
        return_tab,
        return_address,
    });
    app.land_command(snap);
    Some(format!(
        "{what} stack ({count} terminal{plural}) \u{2014} Alt+Up/Down cycle, i type, ~ exits"
    ))
}

/// Leave the space stack without restoring (refs
/// #644): the pane/tab the user just picked stands —
/// a tab switch target, a new/closed tab's landing, a
/// cycled space/machine, a pin/flag landing. Callers
/// save the tab they leave first (stack-aware
/// `save_tab` keeps its return pane, never the
/// expanded member). None: not space-stacked.
pub(crate) fn leave_space_stack(app: &mut App) -> Option<SpaceStackState> {
    app.space_stack.take()
}

/// Exit the space stack (refs #556/#644), restoring
/// the exact tab + pane captured on entry. The active
/// tab can differ from the return tab — a sidebar
/// space click on a pin tab leaves the pin for main
/// while the stack overlays it — so restoring switches
/// back to the return tab (saving the tab left behind
/// first) and re-selects the return pane in COMMAND; a
/// return pane that closed meanwhile leaves selection
/// on the expanded pane, a return tab that is gone
/// leaves the active tab standing. None: not
/// space-stacked.
pub(crate) fn exit_space_stack(app: &mut App, snap: &hc::Snapshot) -> Option<String> {
    let st = app.space_stack.take()?;
    if st.return_tab != app.active_tab && st.return_tab < app.tabs.len() {
        app.save_tab(snap);
        app.active_tab = st.return_tab;
        app.load_tab(snap);
    }
    if app.active_tab == st.return_tab {
        if let Some(addr) = &st.return_address {
            if let Some(i) = snap
                .terminals
                .iter()
                .position(|t| &t.address == addr)
            {
                app.selected = i;
            }
        }
    }
    app.sidebar_scroll = None;
    app.land_command(snap);
    Some(match &st.group {
        Some((_, label)) => format!("worktree {label} stack off"),
        None => format!("space {} stack off", st.space.label()),
    })
}

/// `~` in COMMAND (refs #556): enter the current pane's
/// space stack, or exit when already stacked. In TYPE
/// `~` never reaches here — it is the program's key.
pub(crate) fn toggle_space_stack(app: &mut App, snap: &hc::Snapshot) -> String {
    if app.space_stack.is_some() {
        return exit_space_stack(app, snap).unwrap_or_default();
    }
    let Some(t) = snap.terminals.get(app.selected) else {
        return "~: no pane".into();
    };
    let id = terminal_space_id(snap, t);
    enter_space_stack(app, snap, &id)
        .unwrap_or_else(|| format!("space {}: no live panes to stack", id.label()))
}

/// Live-membership reconcile (refs #556), run each loop
/// from `sync_active_space`: members derive from the
/// snapshot, so this only fixes the expanded pane.
/// Expanded `cd`-ed out or closed: land on the member
/// at its old position (COMMAND — typing target changed
/// under the user). Selection moved to a pane outside
/// while the expanded pane is still a member: the user
/// navigated away, exit to it. Space emptied: exit,
/// restoring the return pane.
pub(crate) fn reconcile_space_stack(app: &mut App, snap: &hc::Snapshot) {
    let Some(st) = app.space_stack.clone() else {
        return;
    };
    let members = stack_member_indices(app, snap, &st);
    if members.is_empty() {
        exit_space_stack(app, snap);
        return;
    }
    if let Some(pos) = members.iter().position(|&i| i == app.selected) {
        if let Some(cur) = &mut app.space_stack {
            cur.expanded_address =
                snap.terminals[app.selected].address.clone();
            cur.expanded_pos = pos;
        }
        return;
    }
    let expanded_still_member = members
        .iter()
        .any(|&i| snap.terminals[i].address == st.expanded_address);
    if expanded_still_member {
        // Navigated outside (sidebar/tab/Alt/spawn):
        // exit, keeping the pane the user picked.
        leave_space_stack(app);
        return;
    }
    // Expanded left the space or closed: neighbour at
    // the old position, clamped.
    let pos = st.expanded_pos.min(members.len() - 1);
    app.selected = members[pos];
    if let Some(cur) = &mut app.space_stack {
        cur.expanded_address =
            snap.terminals[app.selected].address.clone();
        cur.expanded_pos = pos;
    }
    app.sidebar_scroll = None;
    app.land_command(snap);
}

/// Legacy space name a terminal belongs to (#110): its
/// record space / `rtui.space.name` label, else its cwd
/// folder name, else `main`. Since refs #497 this is
/// only the fallback for a terminal with no known dir
/// (demo, old hc): a known root dir is the space.
pub(crate) fn terminal_space(t: &hc::Entry) -> String {
    if let Some(sp) = &t.space {
        if !sp.trim().is_empty() {
            return sp.clone();
        }
    }
    if let Some(cwd) = &t.cwd {
        if let Some(base) = std::path::Path::new(cwd)
            .file_name()
            .map(|b| b.to_string_lossy().into_owned())
            .filter(|b| !b.is_empty())
        {
            return base;
        }
    }
    "main".to_string()
}

/// Machine-qualified space identity (refs #497, repo
/// spaces refs #553): a space is machine + repo when the
/// pane dir is inside a git repository (identity = git
/// common dir; every worktree/subdir of the repo is one
/// space, branch groups inside it), else machine + exact
/// root dir, derived — `cd` moves the pane, the same dir
/// on another machine is a different space. `name` is the
/// fish-style display label (`~/p/herdr-rtui`); `dir` is
/// the representative dir (repo root / exact dir) used for
/// bookmark spawn, hover and persisted keys. A terminal
/// with no known dir (demo, old hc) falls back to machine
/// + legacy name, `dir: None`. Remote/unknown git state
/// falls back to exact dir, never guessed.
#[derive(Debug, Clone)]
pub(crate) struct SpaceId {
    pub(crate) machine: String,
    pub(crate) name: String,
    pub(crate) dir: Option<String>,
    /// Git common dir when this is a repo space (refs
    /// #553); identity then ignores the exact pane dir.
    pub(crate) repo: Option<String>,
}

impl SpaceId {
    pub(crate) fn new(machine: &str, name: &str) -> Self {
        SpaceId {
            machine: machine.to_string(),
            name: name.to_string(),
            dir: None,
            repo: None,
        }
    }
    pub(crate) fn dir(machine: &str, dir: &str, label: &str) -> Self {
        SpaceId {
            machine: machine.to_string(),
            name: label.to_string(),
            dir: Some(dir.to_string()),
            repo: None,
        }
    }
    fn repo(machine: &str, git: &git_space::GitSpace, label: &str) -> Self {
        SpaceId {
            machine: machine.to_string(),
            name: label.to_string(),
            dir: Some(git.repo_dir.clone()),
            repo: Some(git.common_dir.clone()),
        }
    }
    /// Identity half: repo common dir, else exact dir,
    /// else legacy name.
    pub(crate) fn identity(&self) -> &str {
        self.repo
            .as_deref()
            .or(self.dir.as_deref())
            .unwrap_or(&self.name)
    }
    /// Identity kind, so a repo/dir/legacy identity with
    /// the same string never collide: legacy 0, dir 1,
    /// repo 2.
    pub(crate) fn kind(&self) -> u8 {
        if self.repo.is_some() {
            2
        } else if self.dir.is_some() {
            1
        } else {
            0
        }
    }
    /// `machine/name` — the mod-facing `active_space` and
    /// the `space_colors` override key form.
    pub(crate) fn key(&self) -> String {
        format!("{}/{}", self.machine, self.name)
    }
    /// Colour seed: identity-qualified, so two same-name
    /// instances still get different identity colours.
    pub(crate) fn color_key(&self) -> String {
        format!("{}/{}", self.machine, self.identity())
    }
    /// Human label: bare name on the local machine,
    /// `machine·name` elsewhere so a status message never
    /// hides which machine a space lives on.
    pub(crate) fn label(&self) -> String {
        if self.machine == "local" {
            self.name.clone()
        } else {
            format!("{}\u{00b7}{}", self.machine, self.name)
        }
    }
}

impl PartialEq for SpaceId {
    fn eq(&self, other: &Self) -> bool {
        self.machine == other.machine && self.identity() == other.identity()
            && self.kind() == other.kind()
    }
}
impl Eq for SpaceId {}
impl PartialOrd for SpaceId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for SpaceId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (&self.machine, self.kind(), self.identity())
            .cmp(&(&other.machine, other.kind(), other.identity()))
    }
}
impl std::hash::Hash for SpaceId {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.machine.hash(state);
        self.kind().hash(state);
        self.identity().hash(state);
    }
}

/// What an inline rename edits (refs #497): `prefix+n`
/// names the focused thing — a space (display label per
/// machine+dir, or legacy label rename) or a pane
/// (`rtui.name` hc label). Identity never changes.
/// Tab/layout has no focus state today, so it is not a
/// target yet (lands with the persistence slice).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RenameTarget {
    Space(SpaceId),
    Pane(String),
    /// Tab/layout index (picker only; main tab is
    /// anchored and not renameable until persistence).
    Tab(usize),
    /// Flag-layout name prompt (refs #631): the editor
    /// text is the new flagged tab's name; Enter copies
    /// the active multi-pane layout there, Esc/empty
    /// flags nothing. Source is the active tab (modal,
    /// so it cannot change under the prompt).
    FlagLayout,
}

/// Inline rename in progress (refs #459/#497): the
/// sidebar row is the editor. `selected_all` is the
/// just-created state — the default name is
/// pre-selected, typing replaces it, Enter/Esc keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpaceRename {
    pub(crate) target: RenameTarget,
    pub(crate) text: String,
    pub(crate) cursor: usize,
    pub(crate) selected_all: bool,
    /// Just created (Enter/Esc keeps default).
    pub(crate) fresh: bool,
}

impl SpaceRename {
    pub(crate) fn space_id(&self) -> Option<&SpaceId> {
        match &self.target {
            RenameTarget::Space(id) => Some(id),
            RenameTarget::Pane(_) | RenameTarget::Tab(_)
            | RenameTarget::FlagLayout => None,
        }
    }
}

/// One machine node in the sidebar hierarchy (refs #349).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MachineInfo {
    /// Canonical id: `local`, else the listed machine's
    /// key (address / first label word), else the name
    /// terminals carry.
    pub(crate) id: String,
    pub(crate) label: String,
    /// Index into `snap.machines` when hc listed it;
    /// None = synthesized local / terminal-derived.
    pub(crate) entry: Option<usize>,
    pub(crate) terminals: usize,
    /// Agent panes inside (refs #551 folded `◆n`).
    pub(crate) agents: usize,
    /// Aggregate: blocked > working > idle (None if empty).
    pub(crate) status: Option<String>,
    pub(crate) state: MachineState,
    pub(crate) local: bool,
}

/// Raw machine name a terminal record carries. The
/// `machine/` address prefix wins: it is the name hc
/// routes by (`hc run --on <machine>`, `hc label
/// machine/tN`), while a record `machine`/`host` field
/// may carry a hostname that `--on` would not accept.
/// The field is the fallback for address-less records
/// (demo panes). None = local/unknown (refs #349).
pub(crate) fn terminal_machine_raw(t: &hc::Entry) -> Option<String> {
    if let Some((prefix, rest)) = t.address.split_once('/') {
        if !prefix.is_empty() && !rest.is_empty() {
            return Some(prefix.to_string());
        }
    }
    t.machine
        .as_ref()
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
}

/// Machine a create path should spawn on, from the origin
/// pane: None = local, Some(name) = `hc run --on <name>`.
/// Every pane-add path (refs #461; prefix+c / splits / new tab / menu
/// / prefix+n / herdr.run) resolves through here so a
/// remote origin can never silently spawn locally.
pub(crate) fn origin_spawn_machine(snap: &hc::Snapshot, origin: Option<&hc::Entry>) -> Option<String> {
    origin
        .map(|t| terminal_machine_id(snap, t))
        .filter(|m| m != "local")
}

/// `herdr.run` spawn machine: an explicit `machine` arg
/// wins (`"local"` means local, never inherit); absent,
/// inherit the origin pane's machine — the same
/// inheritance the folder/cwd already had, so
/// pane.split/tab.new/terminal.open/space.new from a
/// remote pane land on that machine.
pub(crate) fn run_spawn_machine(explicit: Option<&str>, origin_machine: Option<&str>) -> Option<String> {
    match explicit.map(str::trim) {
        Some("local") => None,
        Some(m) if !m.is_empty() => Some(m.to_string()),
        _ => origin_machine.map(str::to_string),
    }
}

/// Spawn failure status naming the machine it was aimed
/// at, so a remote failure never reads like a local one
/// (and never hides a local fallback — there is none).
pub(crate) fn spawn_failed(what: &str, machine: Option<&str>, err: &str) -> String {
    match machine {
        Some(m) => format!("{what} on {m} failed: {err}"),
        None => format!("{what} failed: {err}"),
    }
}

/// One async terminal spawn in flight (refs #478): the
/// placeholder pane is already placed (tab/split/selection);
/// when the spawn lands the placeholder swaps for the real
/// terminal, on failure it stays as a failed pane naming
/// the reason. `rx: None` = spawn command finished ok,
/// terminal not listed yet (poll refresh).
pub(crate) struct PendingSpawn {
    pub(crate) placeholder: String,
    pub(crate) name: String,
    pub(crate) before: Vec<String>,
    pub(crate) rx: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    pub(crate) what: String,
    pub(crate) machine: Option<String>,
    pub(crate) started: std::time::Instant,
    pub(crate) last_poll: std::time::Instant,
}

/// Candidate real terminal for a finished spawn: not a
/// placeholder, not listed before the spawn, not already
/// claimed by another pending spawn's swap. Prefer the
/// spawn's name as a label word.
pub(crate) fn pending_candidate(
    snap: &hc::Snapshot,
    pending: &PendingSpawn,
    claimed: &[String],
) -> Option<String> {
    let fresh = |t: &hc::Entry| {
        !hc::is_pending_address(&t.address)
            && !pending.before.contains(&t.address)
            && !claimed.contains(&t.address)
    };
    snap.terminals
        .iter()
        .find(|t| fresh(t) && t.label.split_whitespace().any(|w| w == pending.name))
        .or_else(|| snap.terminals.iter().find(|t| fresh(t)))
        .map(|t| t.address.clone())
}

/// Swap a placeholder pane for its real terminal everywhere
/// the placeholder identity lives: split trees (active +
/// saved tabs), tab selection, input drafts/owner (a draft
/// typed while starting survives), pin address. Selection
/// follows only if the placeholder was selected — a pane
/// the user closed or left never yanks focus back.
/// Returns the placeholder's (space_id, space) so the
/// caller can apply a rename-during-starting to the real
/// terminal.
pub(crate) fn swap_placeholder(
    app: &mut App,
    snap: &mut hc::Snapshot,
    placeholder: &str,
    real: &str,
) -> (Option<String>, Option<String>) {
    let selected_addr = snap.terminals.get(app.selected).map(|t| t.address.clone());
    let mut identity = (None, None);
    if let Some(pos) = snap.terminals.iter().position(|t| t.address == placeholder) {
        let entry = snap.terminals.remove(pos);
        identity = (entry.space_id, entry.space);
    }
    if let Some(tree) = &mut app.split {
        tree.replace(placeholder, real);
    }
    if app.input_owner.as_deref() == Some(placeholder) {
        app.input_owner = Some(real.to_string());
    }
    if let Some(draft) = app.input_drafts.remove(placeholder) {
        app.input_drafts.insert(real.to_string(), draft);
    }
    // Modal mode follows the pane identity (refs #525):
    // a spawn landing TYPE stays TYPE when the real
    // terminal replaces its placeholder.
    if let Some(mode) = app.pane_modes.remove(placeholder) {
        app.pane_modes.insert(real.to_string(), mode);
    }
    if app.seen_selected.as_deref() == Some(placeholder) {
        app.seen_selected = Some(real.to_string());
    }
    for tab in &mut app.tabs {
        if let Some(tree) = &mut tab.split {
            tree.replace(placeholder, real);
        }
        if tab.selected_address.as_deref() == Some(placeholder) {
            tab.selected_address = Some(real.to_string());
        }
        if tab.input_owner.as_deref() == Some(placeholder) {
            tab.input_owner = Some(real.to_string());
        }
        if let Some(draft) = tab.input_drafts.remove(placeholder) {
            tab.input_drafts.insert(real.to_string(), draft);
        }
        if let Some(pin) = &mut tab.pin {
            if pin.address == placeholder {
                pin.address = real.to_string();
            }
        }
    }
    let target = match selected_addr.as_deref() {
        Some(a) if a == placeholder => Some(real.to_string()),
        other => other.map(str::to_string),
    };
    if let Some(addr) = target {
        if let Some(i) = snap.terminals.iter().position(|t| t.address == addr) {
            app.selected = i;
        }
    }
    app.clamp(snap.terminals.len());
    identity
}

/// Turn a placeholder into a failed pane (refs #478): the
/// reason in the pane and status, never fake success. The
/// entry is preserved across refresh so it can be read,
/// retried from (prefix+c), or closed.
pub(crate) fn fail_placeholder(
    snap: &mut hc::Snapshot,
    pending: &PendingSpawn,
    err: &str,
    prefix: &str,
) -> String {
    if let Some(t) = snap
        .terminals
        .iter_mut()
        .find(|t| t.address == pending.placeholder)
    {
        t.detail = "failed".into();
        t.status = Some("failed".into());
        // Wrap the reason: pane lines truncate, and the
        // reason (often after a long binary path) must
        // stay visible, not fall off the right edge.
        let mut output = vec!["starting shell failed:".to_string()];
        let mut line = String::new();
        for word in err.split_whitespace() {
            if !line.is_empty() && line.len() + 1 + word.len() > 64 {
                output.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if !line.is_empty() {
            output.push(line);
        }
        output.push(String::new());
        output.push(format!(
            "{prefix} c tries a new shell; {prefix} x closes this pane."
        ));
        t.output = output;
    }
    spawn_failed(&pending.what, pending.machine.as_deref(), err)
}

pub(crate) fn is_local_machine_name(raw: &str) -> bool {
    matches!(raw, "local" | "this machine" | "this")
}

/// Resolve a terminal's machine to a node id: local when
/// the record names none (or a local alias), the listed
/// machine it matches (id / label / first label word),
/// else the raw name (a terminal-derived node).
pub(crate) fn terminal_machine_id(snap: &hc::Snapshot, t: &hc::Entry) -> String {
    let Some(raw) = terminal_machine_raw(t) else {
        return "local".to_string();
    };
    if is_local_machine_name(&raw) {
        return "local".to_string();
    }
    for m in &snap.machines {
        if machine_state(m) == MachineState::Local {
            continue;
        }
        let key = App::machine_key(m);
        if raw == key || raw == m.label || Some(raw.as_str()) == m.label.split_whitespace().next() {
            return if key.is_empty() { m.label.clone() } else { key };
        }
    }
    raw
}

/// The dir that decides a pane's space (refs #497):
/// observed root cwd first, else launch cwd. Absolute
/// only — a relative or control-char dir from an
/// untrusted record never becomes identity.
pub(crate) fn terminal_dir(t: &hc::Entry) -> Option<&str> {
    t.root_cwd
        .as_deref()
        .or(t.cwd.as_deref())
        .filter(|d| {
            hc::is_abs_dir(d)
                && !d.chars().any(char::is_control)
        })
}

/// Local home dir, read once (fish label `~` folding is
/// local-only: a remote machine's home is not ours to
/// guess).
pub(crate) fn local_home() -> Option<&'static str> {
    static HOME: std::sync::OnceLock<Option<String>> =
        std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        std::env::var("HOME")
            .ok()
            .filter(|h| std::path::Path::new(h).is_absolute())
    })
    .as_deref()
}

/// Fish `prompt_pwd` label (refs #497): parents
/// abbreviated to one char, last dir full, `~` for the
/// local home. `/home/u/projects/herdr-rtui/src` with
/// home `/home/u` -> `~/p/h/src`. Root stays `/`, home
/// itself stays `~`. Space is expensive; the full path
/// is the hover/status hint, not the row.
pub(crate) fn fish_label(dir: &str, home: Option<&str>) -> String {
    let (prefix, rest) = match home {
        Some(h) if dir == h => return "~".to_string(),
        Some(h) if dir.starts_with(h)
            && dir[h.len()..].starts_with('/') =>
        {
            ("~/", &dir[h.len() + 1..])
        }
        _ => ("/", dir.trim_start_matches('/')),
    };
    let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    match parts.split_last() {
        None => {
            if prefix == "/" {
                "/".to_string()
            } else {
                "~".to_string()
            }
        }
        Some((last, parents)) => {
            let mut out = String::from(prefix);
            for p in parents {
                // Hidden dirs keep their dot: `.config`
                // abbreviates to `.c`, like fish.
                let mut chars = p.chars();
                match (chars.next(), chars.next()) {
                    (Some('.'), Some(c)) => {
                        out.push('.');
                        out.push(c);
                    }
                    (Some(c), _) => out.push(c),
                    _ => {}
                }
                out.push('/');
            }
            out.push_str(last);
            out
        }
    }
}

/// Git facts for a terminal's dir (refs #553): local
/// machine only — a remote dir is not ours to stat, so
/// remote panes keep exact-dir spaces (honest fallback,
/// never guessed). Cached per cwd in `git_space`.
pub(crate) fn terminal_git(snap: &hc::Snapshot, t: &hc::Entry) -> Option<git_space::GitSpace> {
    if terminal_machine_id(snap, t) != "local" {
        return None;
    }
    git_space::detect_cached(terminal_dir(t)?)
}

/// Space label for a repo: fish label of the repo dir,
/// with a bare repo's `.git` suffix dropped (`proj.git`
/// reads as the repo `proj`).
pub(crate) fn repo_label(git: &git_space::GitSpace, home: Option<&str>) -> String {
    let label = fish_label(&git.repo_dir, home);
    if git.bare {
        label.strip_suffix(".git").unwrap_or(&label).to_string()
    } else {
        label
    }
}

/// Resolve a persisted/bookmark exact dir to its space
/// (refs #553 migration): a dir inside a repo resolves to
/// the repo space, so old exact-dir keys land on the repo
/// space instead of orphaning. Local only, like
/// `terminal_git`.
pub(crate) fn dir_space_id(machine: &str, dir: &str) -> SpaceId {
    let home = (machine == "local").then(local_home).flatten();
    if machine == "local" {
        if let Some(git) = git_space::detect_cached(dir) {
            return SpaceId::repo(machine, &git, &repo_label(&git, home));
        }
    }
    SpaceId::dir(machine, dir, &fish_label(dir, home))
}

pub(crate) fn terminal_space_id(snap: &hc::Snapshot, t: &hc::Entry) -> SpaceId {
    let machine = terminal_machine_id(snap, t);
    match terminal_dir(t) {
        Some(dir) => {
            let home = (machine == "local").then(local_home).flatten();
            match terminal_git(snap, t) {
                Some(git) => {
                    SpaceId::repo(&machine, &git, &repo_label(&git, home))
                }
                None => SpaceId::dir(&machine, dir, &fish_label(dir, home)),
            }
        }
        None => SpaceId::new(&machine, &terminal_space(t)),
    }
}

/// Fresh space instance id (refs #459): time + pid +
/// counter, tight charset (`hc::valid_space_id`), checked
/// against the ids already in the snapshot.
pub(crate) fn new_space_instance_id(snap: &hc::Snapshot) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    loop {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let id = format!(
            "s{:x}-{:x}-{:x}",
            nanos ^ ((std::process::id() as u64) << 32),
            n,
            nanos >> 32
        );
        if !snap.terminals.iter().any(|t| t.space_id.as_deref() == Some(&id)) {
            return id;
        }
    }
}

/// Default space name for a workdir: its folder name,
/// else `main` (root / no recorded cwd).
pub(crate) fn space_default_name(cwd: Option<&str>) -> String {
    cwd.and_then(|c| {
        std::path::Path::new(c)
            .file_name()
            .map(|b| b.to_string_lossy().into_owned())
            .filter(|b| !b.is_empty() && hc::valid_space_name(b))
    })
    .unwrap_or_else(|| "main".to_string())
}

/// Space identity a spawn from `origin` should inherit.
/// Dir space (refs #497): none needed — spawning in the
/// origin dir lands in the same space by derivation, no
/// labels written. Legacy no-dir space (#459): adopted
/// into an instance (fresh id + addresses to label) so
/// membership/name survive. Returns (instance, name,
/// adopt_addresses); instance None = write no labels.
pub(crate) fn inherit_space_identity(
    snap: &hc::Snapshot,
    origin: &hc::Entry,
) -> (Option<String>, String, Vec<String>) {
    let id = terminal_space_id(snap, origin);
    match &id.dir {
        Some(_) => (None, id.name.clone(), Vec::new()),
        None => {
            let instance = new_space_instance_id(snap);
            let adopt = snap
                .terminals
                .iter()
                .filter(|t| terminal_space_id(snap, t) == id)
                .map(|t| t.address.clone())
                .filter(|a| !a.is_empty())
                .collect();
            (Some(instance), id.name.clone(), adopt)
        }
    }
}

/// hc labels for a spawn: legacy instance identity
/// only; a dir space (refs #497) writes no labels.
pub(crate) fn space_spawn_labels(
    instance: &Option<String>,
    name: &str,
) -> Vec<(String, String)> {
    match instance {
        Some(id) => vec![
            (hc::SPACE_ID_LABEL.to_string(), id.clone()),
            (hc::SPACE_NAME_LABEL.to_string(), name.to_string()),
        ],
        None => Vec::new(),
    }
}

/// Label terminals with a space identity, live or demo
/// (refs #459). Demo updates the local snapshot only and
/// says so in the caller's status; live writes hc labels
/// and the caller re-snapshots. Empty address list is a
/// no-op success (nothing to adopt).
pub(crate) fn apply_space_labels(
    cfg: &config::Config,
    snap: &mut hc::Snapshot,
    addresses: &[String],
    instance: &str,
    name: &str,
) -> Result<(), String> {
    if addresses.is_empty() {
        return Ok(());
    }
    if snap.live {
        // Placeholder panes (refs #478) have no hc terminal
        // yet: remember the identity locally; it is applied
        // to the real terminal when the spawn lands.
        for t in snap.terminals.iter_mut() {
            if hc::is_pending_address(&t.address) && addresses.contains(&t.address) {
                t.space_id = Some(instance.to_string());
                t.space = Some(name.to_string());
            }
        }
        let real: Vec<String> = addresses
            .iter()
            .filter(|a| !hc::is_pending_address(a))
            .cloned()
            .collect();
        if real.is_empty() {
            return Ok(());
        }
        hc::label_terminals(
            cfg.hc_path.as_deref(),
            cfg.core.as_deref(),
            cfg.socket.as_deref(),
            cfg.session.as_deref(),
            &real,
            &[(hc::SPACE_ID_LABEL, instance), (hc::SPACE_NAME_LABEL, name)],
        )
    } else {
        for t in snap.terminals.iter_mut() {
            if addresses.contains(&t.address) {
                t.space_id = Some(instance.to_string());
                t.space = Some(name.to_string());
            }
        }
        Ok(())
    }
}

/// Finish an inline rename (refs #459/#497) and report
/// honestly. Display label only — identity never
/// changes:
/// - dir space: label stored per machine+dir in
///   settings `space_names`; empty clears back to the
///   fish label. Fold/recent/cd untouched.
/// - legacy no-dir space: label every terminal in the
///   space with instance + new name (adopted here).
/// - pane: `rtui.name` hc label; empty clears it.
pub(crate) fn commit_rename(
    app: &mut App,
    snap: &mut hc::Snapshot,
    cfg: &config::Config,
) -> Option<String> {
    let rename = app.space_rename.take()?;
    let name = rename.text.trim().to_string();
    match &rename.target {
        RenameTarget::FlagLayout => {
            // No rename return point: the flagged tab
            // is the landing place, focus/selection are
            // already the layout's (refs #631).
            app.rename_return = None;
            Some(app.commit_flag_layout(snap, &name))
        }
        RenameTarget::Tab(idx) => {
            if !name.is_empty() && !hc::valid_space_name(&name) {
                return Some("tab name kept (too long)".into());
            }
            let Some(tab) = app.tabs.get_mut(*idx) else {
                return Some("tab name kept (tab gone)".into());
            };
            // Main is a unique anchor (refs #640): it
            // keeps its name, and an ordinary tab cannot
            // be renamed into a second "main". A
            // flagged/pinned tab named "main" is not the
            // anchor and renames freely.
            if is_main_anchor(tab) {
                return Some(
                    "main tab keeps its name \u{2014} it is the anchor".into(),
                );
            }
            if name == "main" && tab.pin.is_none() && !tab.flagged {
                return Some(
                    "tab name kept: \u{201c}main\u{201d} is the anchor tab \u{2014} pick another name (flagged/pin tabs may use it)".into(),
                );
            }
            if name.is_empty() {
                // Empty clears to the auto name: pin label
                // or selected pane's first word.
                tab.name = match &tab.pin {
                    Some(pin) => pin_label(pin),
                    None => snap
                        .terminals
                        .get(app.selected)
                        .map(|t| {
                            terminal_row_text(t, 24)
                                .split_whitespace()
                                .next()
                                .unwrap_or("tab")
                                .to_string()
                        })
                        .unwrap_or_else(|| "tab".into()),
                };
                if tab.name == "main" && tab.pin.is_none() && !tab.flagged {
                    // Auto name would mint a second anchor.
                    tab.name = "tab".into();
                }
                Some(format!("tab name cleared: {}", tab.name))
            } else {
                tab.name = name.clone();
                Some(format!("tab renamed: {name}"))
            }
        }
        RenameTarget::Pane(address) => {
            if !name.is_empty() && !hc::valid_space_name(&name) {
                return Some("pane name kept (too long)".into());
            }
            if snap.live {
                if let Err(e) = hc::label_terminals(
                    cfg.hc_path.as_deref(),
                    cfg.core.as_deref(),
                    cfg.socket.as_deref(),
                    cfg.session.as_deref(),
                    std::slice::from_ref(address),
                    &[(hc::NAME_LABEL, &name)],
                ) {
                    return Some(format!("rename failed: {e}"));
                }
            }
            for t in snap.terminals.iter_mut() {
                if &t.address == address {
                    t.name_override =
                        (!name.is_empty()).then(|| name.clone());
                }
            }
            Some(if name.is_empty() {
                "pane name cleared".into()
            } else {
                format!(
                    "pane renamed: {name}{}",
                    if snap.live { "" } else { " (demo)" }
                )
            })
        }
        RenameTarget::Space(id) => {
            if let Some(dir) = &id.dir {
                let key = (id.machine.clone(), dir.clone());
                if name.is_empty() {
                    app.space_names.remove(&key);
                } else if !hc::valid_space_name(&name) {
                    return Some(format!(
                        "space name kept: {} (too long)",
                        id.label()
                    ));
                } else {
                    app.space_names.insert(key, name.clone());
                }
                let rows: Vec<(String, String, String)> = app
                    .space_names
                    .iter()
                    .map(|((m, d), n)| (m.clone(), d.clone(), n.clone()))
                    .collect();
                let saved = cfg.persist_space_names(&rows);
                return Some(match (name.is_empty(), saved) {
                    (true, Ok(_)) => {
                        format!("space name cleared: {}", id.label())
                    }
                    (false, Ok(_)) => format!("space renamed: {name}"),
                    (true, Err(e)) => {
                        format!("space name cleared (not saved: {e})")
                    }
                    (false, Err(e)) => {
                        format!("space renamed: {name} (not saved: {e})")
                    }
                });
            }
            if !hc::valid_space_name(&name) {
                return Some(format!(
                    "space name kept: {} (empty or too long)",
                    id.label()
                ));
            }
            if name == id.name {
                return Some(format!("space {}", id.label()));
            }
            let instance = new_space_instance_id(snap);
            let addresses: Vec<String> = snap
                .terminals
                .iter()
                .filter(|t| terminal_space_id(snap, t) == *id)
                .map(|t| t.address.clone())
                .filter(|a| !a.is_empty())
                .collect();
            match apply_space_labels(cfg, snap, &addresses, &instance, &name) {
                Ok(()) => {
                    app.active_space =
                        Some(SpaceId::new(&id.machine, &name));
                    Some(format!(
                        "space renamed: {}{}",
                        if id.machine == "local" {
                            name.clone()
                        } else {
                            format!("{}\u{b7}{name}", id.machine)
                        },
                        if snap.live { "" } else { " (demo)" }
                    ))
                }
                Err(e) => Some(format!("rename failed: {e}")),
            }
        }
    }
}

pub(crate) fn status_rank(status: Option<&str>) -> u8 {
    match status {
        Some("blocked") => 3,
        Some("working" | "running") => 2,
        Some(_) => 1,
        None => 0,
    }
}

/// Machine nodes in sidebar order (refs #349): local
/// first — synthesized and labelled `local` when
/// `machine.list` is empty or lists no local machine, so
/// local panes never float without a parent — then listed
/// machines in list order (empty ones included, count 0),
/// then machines only terminals name, first-seen.
pub(crate) fn machine_nodes(snap: &hc::Snapshot) -> Vec<MachineInfo> {
    let local_entry = snap
        .machines
        .iter()
        .position(|m| machine_state(m) == MachineState::Local);
    let local_label = match local_entry {
        Some(i) if snap.machines[i].label != "this machine" => snap.machines[i].label.clone(),
        _ => "local".to_string(),
    };
    let mut nodes = vec![MachineInfo {
        id: "local".to_string(),
        label: local_label,
        entry: local_entry,
        terminals: 0,
        agents: 0,
        status: None,
        state: MachineState::Local,
        local: true,
    }];
    for (i, m) in snap.machines.iter().enumerate() {
        if Some(i) == local_entry {
            continue;
        }
        let key = App::machine_key(m);
        let id = if key.is_empty() { m.label.clone() } else { key };
        if nodes.iter().any(|n| n.id == id) {
            continue;
        }
        nodes.push(MachineInfo {
            id,
            label: m.label.clone(),
            entry: Some(i),
            terminals: 0,
            agents: 0,
            status: None,
            state: machine_state(m),
            local: false,
        });
    }
    for t in &snap.terminals {
        let id = terminal_machine_id(snap, t);
        if !nodes.iter().any(|n| n.id == id) {
            nodes.push(MachineInfo {
                label: id.clone(),
                id,
                entry: None,
                terminals: 0,
                agents: 0,
                status: None,
                state: MachineState::Unknown,
                local: false,
            });
        }
    }
    for t in &snap.terminals {
        let id = terminal_machine_id(snap, t);
        if let Some(node) = nodes.iter_mut().find(|n| n.id == id) {
            node.terminals += 1;
            if ask_is_agent(t) {
                node.agents += 1;
            }
            if status_rank(t.status.as_deref()) > status_rank(node.status.as_deref()) {
                node.status = t.status.clone();
            }
        }
    }
    nodes
}

/// One worktree branch group inside a repo space (refs
/// #553): panes whose dir is in the same worktree. Only
/// groups with panes exist — an empty worktree gets no
/// row (space is expensive; flagged for review).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GroupInfo {
    /// Worktree root: the group identity / fold key.
    pub(crate) key: String,
    /// Branch label (`main`, `fix-x`, `detached <sha>`,
    /// `bare`).
    pub(crate) label: String,
    pub(crate) terminals: usize,
    /// Agent panes inside (refs #551 folded `◆n`).
    pub(crate) agents: usize,
    /// Aggregate: blocked > working > idle (None if empty).
    pub(crate) status: Option<String>,
    /// Main worktree group sorts first; the rest are
    /// alphabetical by label (stable, refs #548 spirit).
    main: bool,
}

/// One space row in the left sidebar (#110, refs #349).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpaceInfo {
    pub(crate) id: SpaceId,
    pub(crate) name: String,
    pub(crate) terminals: usize,
    /// Agent panes inside (refs #551 folded `◆n`).
    pub(crate) agents: usize,
    /// Aggregate: blocked > working > idle (None if empty).
    pub(crate) status: Option<String>,
    /// Saved bookmark dir (refs #497 slice 2).
    pub(crate) bookmark: bool,
    /// Bookmark target gone: local dir missing or
    /// machine not listed. Honest row, remove works.
    pub(crate) unavailable: bool,
    /// Worktree groups (refs #553); empty for non-repo
    /// spaces, whose panes sit directly under the space.
    pub(crate) groups: Vec<GroupInfo>,
}

/// Spaces in hierarchy order: machine order first, then
/// first-seen within each machine. No terminals at all
/// still yields one `main` space under local, so the
/// empty frame says where a first terminal would land.
pub(crate) fn spaces_of(snap: &hc::Snapshot) -> Vec<SpaceInfo> {
    let mut out: Vec<SpaceInfo> = Vec::new();
    for node in machine_nodes(snap) {
        for t in &snap.terminals {
            let id = terminal_space_id(snap, t);
            if id.machine != node.id {
                continue;
            }
            let is_repo = id.repo.is_some();
            let pos = match out.iter().position(|sp| sp.id == id) {
                Some(i) => i,
                None => {
                    out.push(SpaceInfo {
                        name: id.name.clone(),
                        id,
                        terminals: 0,
                        agents: 0,
                        status: None,
                        bookmark: false,
                        unavailable: false,
                        groups: Vec::new(),
                    });
                    out.len() - 1
                }
            };
            out[pos].terminals += 1;
            if ask_is_agent(t) {
                out[pos].agents += 1;
            }
            if status_rank(t.status.as_deref()) > status_rank(out[pos].status.as_deref()) {
                out[pos].status = t.status.clone();
            }
            // Worktree group (refs #553): panes in the same
            // worktree share a `↳ branch` row.
            if is_repo {
                if let Some(git) = terminal_git(snap, t) {
                    let gpos = match out[pos]
                        .groups
                        .iter()
                        .position(|g| g.key == git.worktree_root)
                    {
                        Some(i) => i,
                        None => {
                            out[pos].groups.push(GroupInfo {
                                key: git.worktree_root.clone(),
                                label: git.group_label.clone(),
                                terminals: 0,
                                agents: 0,
                                status: None,
                                main: git.main_worktree,
                            });
                            out[pos].groups.len() - 1
                        }
                    };
                    let group = &mut out[pos].groups[gpos];
                    // Branch label follows the worktree: a
                    // checkout in any pane renames the group.
                    group.label = git.group_label.clone();
                    group.terminals += 1;
                    if ask_is_agent(t) {
                        group.agents += 1;
                    }
                    if status_rank(t.status.as_deref())
                        > status_rank(group.status.as_deref())
                    {
                        group.status = t.status.clone();
                    }
                }
            }
        }
    }
    // Stable group order: main worktree first, then branch
    // label alphabetical; focus/status never reorder.
    for sp in &mut out {
        sp.groups.sort_by(|a, b| {
            b.main
                .cmp(&a.main)
                .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
                .then_with(|| a.key.cmp(&b.key))
        });
    }
    if out.is_empty() {
        out.push(SpaceInfo {
            id: SpaceId::new("local", "main"),
            name: "main".into(),
            terminals: 0,
            agents: 0,
            status: None,
            bookmark: false,
            unavailable: false,
            groups: Vec::new(),
        });
    }
    out
}
