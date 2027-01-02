//! App state: focus/input types, the `App` struct,
//! reach state and defaults.
//!
//! Principle: Input (primary), Layout (secondary).
//! Class: identity.
//! Boundary: focus/mode and view state only; live facts come from hc snapshots, rendering lives in draw modules.
//! Stock upstream: works — rtui view state, no upstream shape changed.

use crate::{config, hc, sharing};
use crate::{Duration, GroupInfo, HOVER_GRACE_MS, MachineInfo, ModDock, RenameTarget, SidebarRow, SpaceInfo, SplitDir, dir_space_id, handover_writer_label, is_main_anchor, is_main_tab, migrate_stack_tree, pane_short_id, pin_label, pin_of, exit_space_stack, leave_space_stack, reconcile_space_stack, sidebar_rows, space_stack_view_only_refusal, spaces_of, tab_number, terminal_git, terminal_row_text, terminal_space_id};
use crate::{FocusDir, Args, AskLine, ChromeKind, ContextMenu, DebugState, DividerHit, HerdrData, HerdrEntry, MachineState, ModBadge, ModPicker, FloatPane, PaneTree, PathBuf, SpaceId, SpaceRename, SpaceStackState, TabState, agent_marker, ask_agent_label, help_sections, llm_config_path, machine_nodes, prefix_label, prefix_spec, report_issue_url, report_markdown, terminal_machine_id, terminal_space};

pub(crate) fn herdr_data(snap: &hc::Snapshot, app: &App, args: &Args) -> HerdrData {
    let cfg = &args.cfg;
    // Mod-facing terminals carry the resolved machine id
    // (`local` included) + space name, so mod `spaces()`
    // groups machine+space exactly like the sidebar
    // (refs #349).
    let terminals: Vec<HerdrEntry> = snap
        .terminals
        .iter()
        .map(|e| {
            let mut entry = HerdrEntry::new(e.label.clone(), e.detail.clone());
            entry.address = e.address.clone();
            entry.output = e.output.clone();
            entry.cwd = e.cwd.clone();
            entry.status = e.status.clone();
            entry.machine = Some(terminal_machine_id(snap, e));
            entry.space = Some(terminal_space(e));
            entry
        })
        .collect();
    // Mod-facing machines are the hierarchy nodes (local
    // synthesized when hc lists none), not the raw
    // `machine.list` — mods see what the sidebar shows.
    let machines: Vec<HerdrEntry> = machine_nodes(snap)
        .iter()
        .map(|node| {
            let detail = match node.state {
                MachineState::Connected => "connected",
                MachineState::Unreachable => "unreachable",
                MachineState::Local => "local",
                MachineState::Unknown => "unknown",
            };
            let mut entry = HerdrEntry::new(node.label.clone(), detail);
            entry.address = if node.local {
                String::new()
            } else {
                node.id.clone()
            };
            entry.machine = Some(node.id.clone());
            entry
        })
        .collect();
    // File/git bindings follow the selected terminal's working
    // directory when its hc record carries one; otherwise the
    // process cwd, labelled honestly. Demo uses a fixture.
    let (workdir, workdir_source) = if !snap.live {
        (None, "demo fixture".to_string())
    } else {
        match snap
            .terminals
            .get(app.selected)
            .and_then(|t| t.root_cwd.clone().or_else(|| t.cwd.clone()))
            .filter(|c| std::path::Path::new(c).is_dir())
        {
            Some(cwd) => (Some(cwd), "selected terminal cwd".to_string()),
            None => (
                std::env::current_dir()
                    .ok()
                    .map(|p| p.to_string_lossy().into_owned()),
                "process cwd (terminal record has no cwd)".to_string(),
            ),
        }
    };
    let report = {
        let home = std::env::var("HOME").ok();
        report_markdown(args, snap, home.as_deref())
    };
    HerdrData {
        source: snap.source.clone(),
        live: snap.live,
        terminals,
        machines,
        selected: app.selected_address(snap),
        selected_machine: app.selected_machine_key(snap),
        active_space: app.active_space.as_ref().map(|id| id.key()),
        focused: app.typing(snap),
        workdir,
        workdir_source,
        // Built once (refs #564): this used to run
        // report_markdown twice per herdr_data, each
        // re-resolving the mod path on disk.
        report_markdown: report.clone(),
        report_url: report_issue_url(&report),
        config_roots: [
            cfg.rtui_home.clone(),
            // herdr-cm config dir: panel readTextFile of the
            // host-resolved config.toml must pass the guard.
            llm_config_path()
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_default(),
        ]
        .into_iter()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().into_owned())
        .collect(),
        herdr_cm_config: llm_config_path()
            .to_string_lossy()
            .into_owned(),
        home: config::user_home().to_string_lossy().into_owned(),
        username: config::username(),
        exe_dir: config::exe_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        checking: args.check,
        demo: args.demo,
        // #152: configured prefix + host help sections, so mods
        // (example-help) render the same truth as the overlay
        // instead of hard-coding Ctrl+B / a key list. Bindings
        // here are keys.json's; the overlay additionally chains
        // the loaded mod's own hotkeys at open time.
        prefix: prefix_spec(&cfg.prefix),
        prefix_label: prefix_label(&cfg.prefix),
        help_sections: help_sections(cfg, &std::collections::BTreeMap::new()),
        props: serde_json::Value::Null,
    }
}

/// Sidebar selection + PTY-pane focus/input state. Pure transitions
/// (no TTY, no socket) so they are unit-testable; the TUI loop
/// performs the actual hc calls the transitions ask for.
/// Focus (#163, upstream naming): which region is the
/// focused thing. Mode (refs #525 slice 1) is how plain
/// keys are interpreted there: TYPE = the pane program
/// owns them, COMMAND = rtui/mod/sidebar owns them and
/// nothing leaks to the pane. Overlay (help) is app.help,
/// drawn over every focus. prefix_pending and locked (on
/// App) complete dispatch; locked is the pre-existing
/// program-owns-keys gate (lock-as-TYPE-variant is a
/// later #525 slice).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FocusPane {
    #[default]
    Sidebar,
    Mod,
    Pane,
}

impl FocusPane {
    pub(crate) fn label(self) -> &'static str {
        match self {
            FocusPane::Sidebar => "Sidebar",
            FocusPane::Mod => "Mod",
            FocusPane::Pane => "Pane",
        }
    }
}

/// Modal input mode (refs #525 slice 1). Remembered per
/// pane address in `App::pane_modes`; Sidebar/Mod and
/// every picker/help/menu overlay are always COMMAND, so
/// only a focused pane can be TYPE. A pane with no entry
/// is COMMAND (start state, navigation/close landing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum InputMode {
    Type,
    #[default]
    Command,
    /// Agent writer (refs #525 HANDOVER): human watches,
    /// typing/paste/program-mouse held, never injected.
    /// Prefix/COMMAND navigation and ask still work;
    /// prefix+o hands back to TYPE human writer.
    Handover,
}

impl InputMode {
    pub(crate) fn label(self) -> &'static str {
        match self {
            InputMode::Type => "TYPE",
            InputMode::Command => "COMMAND",
            InputMode::Handover => "HANDOVER",
        }
    }
}

/// Where rename returns to (refs #525 slice 1): the focus
/// region, selected terminal, and that pane's mode from
/// before the rename editor opened. Captured when the
/// editor starts (the prefix route passes the pre-prefix
/// mode through `App::mode_before_prefix`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct RenameReturn {
    pub(crate) focus: FocusPane,
    pub(crate) selected: usize,
    pub(crate) mode: InputMode,
}










#[derive(Debug)]
pub(crate) struct App {
    /// Real tabs (#97), default one `main` tab. The fields
    /// below are the active tab's live state; switching
    /// saves/loads them through `tabs[active_tab]`.
    pub(crate) tabs: Vec<TabState>,
    pub(crate) active_tab: usize,
    /// Status text for the last active-tab layout
    /// restore (refs #639), set by `switch_tab` and
    /// taken by the click / Alt+number caller that
    /// names the switch; cleared on every switch.
    pub(crate) tab_restore_notice: Option<String>,
    /// Honest tab-restore repairs at startup (refs
    /// #645): duplicate/rejected layout rows and pins
    /// recovered from `pinned_tabs`, named in the
    /// status bar and `--check`, never silent.
    pub(crate) restore_notices: Vec<String>,
    pub(crate) selected: usize,
    /// Attach scrollback lines above live bottom for
    /// the selected pane, mirrored each frame from the
    /// VT grid (refs #646): the merged-row suffix
    /// reserves its cells in draw and hit-test alike.
    pub(crate) attach_scrollback: usize,
    /// Sidebar-selected machine (#71), index into
    /// `machine_nodes(snap)` (local first, then listed,
    /// then terminal-derived). None = terminal selection
    /// mode. `m` cycles machines (then back to None),
    /// clicking a machine row selects it, j/k then move
    /// the machine, h/l fold/unfold it.
    pub(crate) selected_machine: Option<usize>,
    /// Machine focus (`f`, refs #349): every other
    /// machine is folded so the selected machine's spaces
    /// get the sidebar. Replaces the old terminal filter
    /// — the hierarchy already lists every pane, so focus
    /// folds rows instead of hiding terminals from j/k
    /// behind a filter header. `f` again / Esc unfolds.
    pub(crate) machine_focus: bool,
    /// Folded sidebar machines by machine id (refs #349):
    /// space/pane rows hidden, count stays on the machine
    /// row. Session-only, like space folds.
    pub(crate) folded_machines: std::collections::BTreeSet<String>,
    /// Active space (#110), machine-qualified (refs
    /// #349): the same space name on two machines is two
    /// spaces. None = no explicit switch yet (the shown
    /// space is the selected terminal's).
    pub(crate) active_space: Option<SpaceId>,
    /// Last selected terminal address seen by
    /// `sync_active_space` (refs #402): a selection
    /// change moves the shown space with it.
    pub(crate) seen_selected: Option<String>,
    pub(crate) seen_selected_space: Option<SpaceId>,
    /// Folded sidebar spaces (refs #311/#349): terminal
    /// rows hidden, count + worst status stay on the
    /// space row. Dir spaces (refs #497) are remembered
    /// per machine+dir in settings `folded_spaces`;
    /// legacy no-dir spaces fold session-only.
    pub(crate) folded_spaces: std::collections::BTreeSet<SpaceId>,
    /// Folded worktree groups (refs #553): (repo space,
    /// worktree root) — pane rows hidden, count + `◆n`
    /// stay on the `↳` row. Session-only.
    pub(crate) folded_groups: std::collections::BTreeSet<(SpaceId, String)>,
    /// Saved folds loaded from cfg once (startup), so a
    /// config reload never resurrects a fold the user
    /// just opened.
    pub(crate) folded_loaded: bool,
    /// Custom space display labels (refs #497):
    /// (machine, exact dir) -> label, from settings
    /// `space_names`. Display only; identity, fold
    /// and cd behaviour never read this.
    pub(crate) space_names: std::collections::BTreeMap<(String, String), String>,
    /// Bookmark dirs (refs #497 slice 2): (machine,
    /// exact dir) from settings `bookmarks`. Empty
    /// bookmark = space row with no panes; click/Enter
    /// spawns there; remove never kills a pane.
    pub(crate) bookmarks: std::collections::BTreeSet<(String, String)>,
    /// Empty bookmark clicked/Entered: main loop spawns
    /// a pane there (sidebar_click cannot spawn).
    pub(crate) bookmark_spawn: Option<SpaceId>,
    /// `/helper <name>` (refs #553): main loop creates the
    /// agent-made worktree and spawns the helper pane
    /// (name, agent program, repo workdir).
    pub(crate) helper_spawn: Option<(String, String, PathBuf)>,
    /// Mouse close warning (refs #497): tab idx, dies,
    /// survives. Cancel is default (Enter/Esc).
    pub(crate) close_warn: Option<(usize, Vec<String>, Vec<String>)>,
    pub(crate) picker_new_pane: bool,
    /// Sidebar drag (refs #497 slice 5): pane address
    /// being dragged + ghost preview label.
    pub(crate) drag_pane: Option<String>,
    pub(crate) drag_ghost: Option<String>,
    pub(crate) drag_target: Option<String>,
    /// Sidebar space row last clicked / space last
    /// switched to (refs #497): `prefix+n` names the
    /// focused thing, and there is no space-row cursor
    /// in j/k navigation, so this records the space
    /// row as focused until a pane row is picked.
    pub(crate) selected_space_row: Option<SpaceId>,
    /// Sidebar fold mode from settings `space_fold`
    /// (manual default, or accordion). Set from cfg where
    /// the live/snapshot App is created and on config
    /// reload.
    pub(crate) space_fold: config::SpaceFold,
    /// Sidebar plain-pane rows from settings
    /// `sidebar_idle_panes` (collapse default, or show;
    /// refs #768). Set from cfg with `space_fold`.
    pub(crate) sidebar_idle_panes: config::SidebarIdlePanes,
    /// Buckets whose collapsed plain panes are expanded
    /// in place by a count click (refs #768):
    /// (space, worktree root) — None root = the space's
    /// own panes. Session-only; click the count again
    /// to re-collapse.
    pub(crate) expanded_idle:
        std::collections::BTreeSet<(SpaceId, Option<String>)>,
    /// Branch row the sidebar keyboard cursor sits on
    /// (refs #768): (repo space, worktree root). j/k
    /// lands here, Enter stacks that worktree, h/l
    /// folds it. The selected terminal does not move
    /// until a pane row is landed on / Enter stacks.
    pub(crate) selected_group_row: Option<(SpaceId, String)>,
    /// Manual sidebar scroll offset from the mouse wheel
    /// (refs #311/#104): Some(start row) overrides the
    /// auto-window around the selection; any selection
    /// change clears it so the selected row shows again.
    pub(crate) sidebar_scroll: Option<usize>,
    /// Per-terminal input drafts for the current tab (#104): terminal
    /// address -> (draft, cursor); see `sync_input_draft`.
    pub(crate) input_drafts: std::collections::BTreeMap<String, (String, usize)>,
    /// Terminal address that owns the live `input` buffer (#104).
    pub(crate) input_owner: Option<String>,
    pub(crate) focus_pane: FocusPane,
    /// Per-pane modal mode by terminal address (refs
    /// #525 slice 1); missing = COMMAND. Session-only.
    pub(crate) pane_modes: std::collections::BTreeMap<String, InputMode>,
    /// First frame after a COMMAND start: the pill is the
    /// exact first-run hint until the first key/click.
    pub(crate) first_run_hint: bool,
    /// Mode before the current prefix sequence started,
    /// so rename (prefix+n/,) returns to it even though
    /// the prefix itself switched to COMMAND.
    pub(crate) mode_before_prefix: Option<InputMode>,
    /// Rename return point, captured at editor start.
    pub(crate) rename_return: Option<RenameReturn>,
    /// Ask/command line (refs #526), None = closed.
    pub(crate) ask_line: Option<AskLine>,
    /// Ask/command history, oldest first, sigil included.
    pub(crate) ask_history: Vec<String>,
    /// Recent chip tokens, newest first (picker boost).
    pub(crate) ask_recent: Vec<String>,
    pub(crate) split: Option<PaneTree>,
    /// Line being typed while the PTY pane is focused.
    pub(crate) input: String,
    /// Cursor position in `input`, in chars (0..=char count).
    pub(crate) input_cursor: usize,
    /// Keyboard-shortcut help overlay (#152): the lines to
    /// show while open (built at open time so the configured
    /// prefix + the user's own bindings are named), and how
    /// far it is scrolled. None = closed.
    pub(crate) help: Option<Vec<String>>,
    pub(crate) help_scroll: u16,
    /// `/config` hub panel (refs #636), None = closed.
    pub(crate) config_panel: Option<crate::ConfigPanel>,
    /// Toast for the queued ReloadConfig after a
    /// `/config` save (refs #636).
    pub(crate) config_toast: Option<String>,
    pub(crate) config_apply_key: Option<String>,
    /// Mod picker overlay (#175): Some while open (modal,
    /// like help). None = closed.
    pub(crate) picker: Option<ModPicker>,
    /// M1 chrome menu (refs #301): Some(selected row) while
    /// the ≡ menu is open (modal, like picker/help).
    pub(crate) menu: Option<usize>,
    /// Right-click context menu (refs #780): target +
    /// anchor + selected row while open. Opening or
    /// cancelling it changes no selection/mode/focus/
    /// layout; only a chosen row acts, on its target.
    pub(crate) context_menu: Option<ContextMenu>,
    /// Fallback selection address seen when the active
    /// pinned tab became unavailable (refs #402): the
    /// selection index points at some other terminal
    /// then, but that alone is not a switch away. Only
    /// a later selection change (or an explicit sidebar
    /// / needs-you pick of even that pane) leaves the
    /// unavailable pin tab.
    pub(crate) pin_fallback_address: Option<String>,
    /// Machine-switch mode: machine index whose
    /// panes j/k cycle (Alt+Shift+number / prefix+m).
    pub(crate) machine_switch: Option<usize>,
    /// Chrome symbol under the pointer (refs #301): hover
    /// highlight + status-bar hint. None = not hovering.
    pub(crate) hover_chrome: Option<ChromeKind>,
    /// When the current chrome hover started (refs #486):
    /// the x3 tooltip waits out a short delay so sweeping
    /// across icons never flickers it. None after a click
    /// on the icon (tooltip dismissed until re-hover).
    pub(crate) hover_since: Option<(ChromeKind, std::time::Instant)>,
    /// When the pointer left the hovered icon + its
    /// tooltip box (refs #486): hover/tooltip survive a
    /// short grace so a 1-cell drift (or a trip onto the
    /// box and back) never kills them; re-entering the
    /// same icon inside the grace restores the tooltip
    /// with no new dwell. None while on the icon/box.
    pub(crate) hover_left_at: Option<std::time::Instant>,
    /// Click ripple (refs #486 A+C): one expanding ring
    /// from the clicked icon cell, ~350 ms, then gone.
    /// Stored by cell so it survives the action removing
    /// the icon (close pane). No bounce/wiggle/spin.
    pub(crate) chrome_ripple: Option<(ChromeKind, u16, u16, std::time::Instant)>,
    /// Pointer cell for mod .hover()/.cursor_pointer().
    pub(crate) pointer: Option<(u16, u16)>,
    /// Split divider under the pointer / being dragged
    /// (refs #300): vivid line + status drag hint.
    /// Session-only view state, never persisted.
    pub(crate) hover_divider: Option<DividerHit>,
    /// Live terminal whose attach was refused (refs
    /// #638): the pane still exists in hc, but typing
    /// never reaches it, so close routes treat it as
    /// unavailable (kill everywhere) instead of the
    /// prefix+x tab-close trap. Cleared when attach
    /// data arrives or the hc world changes.
    pub(crate) attach_unavailable: Option<String>,
    /// Chrome symbol pressed but not yet released: fires
    /// only on same-target release, brighter while held.
    pub(crate) pressed_chrome: Option<ChromeKind>,
    /// Mod button pressed but not yet released (refs #571):
    /// (cell, action). Painted reversed while held so the
    /// click visibly lands; dispatch stays on release.
    pub(crate) pressed_button: Option<((u16, u16), String)>,
    /// Brief pressed flash after a landed mod-button click
    /// (refs #571): (cell, expiry). Motion off = no flash,
    /// held highlight only. One deadline wake, then idle.
    pub(crate) pressed_flash: Option<((u16, u16), std::time::Instant)>,
    /// Host flowchart pan state for the dock mod (refs
    /// #774): drag/wheel pins keyed by tree path, reset
    /// when the docked mod changes. Interior mutability:
    /// draw paths take `&App` (like `project_cache`).
    pub(crate) flow_views:
        std::cell::RefCell<ratatui_shell::flowchart::FlowViews>,
    /// Mod status-bar badge (refs #355): the last
    /// `setBadge(text)` across mods, with its owner so
    /// closing/erroring the owner clears it. Session-only;
    /// never persisted, never outlives the app.
    pub(crate) badge: Option<ModBadge>,
    /// Pinned mods (refs #557): active pinned name (its
    /// dock may be shown or hidden-running), remembered
    /// visibility, per-pinned retained badge text (hide /
    /// switch / picker-None never clear it), and per-pinned
    /// last switch error (button warns). Session state;
    /// active+visible persist to settings on change.
    pub(crate) pinned_active: Option<String>,
    pub(crate) pinned_visible: bool,
    pub(crate) pinned_badges: std::collections::BTreeMap<String, String>,
    pub(crate) pinned_errors: std::collections::BTreeMap<String, String>,
    /// Internal web dashboard (refs #782): actual URL +
    /// token link from the daemon brain (menu open/copy),
    /// or the named error (disabled / ports busy / stale
    /// daemon). Session-only, never persisted, token
    /// never logged or drawn except copy/open actions.
    pub(crate) web_url: Option<String>,
    pub(crate) web_link: Option<String>,
    pub(crate) web_error: Option<String>,
    /// Desktop runtime switch state from daemon-info
    /// (refs #849): None until the daemon reports it;
    /// the menu row then toggles and lets the daemon
    /// name any refusal (thin/Android, --no-desktop).
    pub(crate) desktop_on: Option<bool>,
    pub(crate) desktop_switchable: Option<bool>,
    pub(crate) desktop_reason: Option<String>,
    pub(crate) desktop_reason_short: Option<String>,
    /// Plan needs-you count from the daemon brain
    /// (refs #794); 0 = no strip row.
    pub(crate) plan_needs_you: usize,
    /// #163 flags: prefix one-shot pending, and locked
    /// (only Ctrl+g intercepted; every other key incl. the
    /// prefix is reserved for the program until raw attach).
    pub(crate) prefix_pending: bool,
    /// When prefix was pressed (which-key delay).
    pub(crate) prefix_since: Option<std::time::Instant>,
    /// Zoomed surface (view state, never persisted layout).
    pub(crate) zoom: Option<FocusPane>,
    /// Whole-tab stack for the active tab (refs
    /// #351/#427/#723): the tree is one root Stack shown
    /// as title rows + one expanded pane; with one pane
    /// it only decides what `prefix+c` does (pane here
    /// vs new tab) and draws no title row. Partial /
    /// multi-stack lives in the tree (`stack` false).
    /// Persisted per tab in `layout_tabs` (refs #645;
    /// main takes `stack_default`); saved/loaded with
    /// the tab.
    pub(crate) stack: bool,
    /// Pre-stack tree for unstack-restore (refs #723),
    /// mirrored with the active tab like `split`.
    pub(crate) stack_restore: Option<PaneTree>,
    /// Floating pane for the active tab (refs #667):
    /// one per tab, session-only; saved/loaded with
    /// the tab like `split`/`stack`.
    pub(crate) float: Option<FloatPane>,
    /// Config default for stack in new tabs and main
    /// (settings `stack_default`, refs #427/#645).
    /// Restored tabs keep their persisted flag; per-tab
    /// toggles never write back here.
    pub(crate) stack_default: bool,
    /// Space stack (refs #556): view-only stack of one
    /// space's live panes, over the current tab. Session
    /// only, never persisted; exit restores the exact
    /// tab + pane captured on entry. The tab's split
    /// tree and `stack` flag are untouched underneath.
    pub(crate) space_stack: Option<SpaceStackState>,
    /// Last selected pane address per space (refs #556):
    /// entering a space stack expands the pane you were
    /// on, else this, else the first sidebar member.
    /// Session-only, like folds.
    pub(crate) space_last_used: std::collections::BTreeMap<SpaceId, String>,
    pub(crate) locked: bool,
    /// Inline space rename in progress (refs #459).
    /// While Some, plain typing edits the name and never
    /// reaches the pane; Esc keeps the old name.
    pub(crate) space_rename: Option<SpaceRename>,

/// Name picker overlay (refs #497): selected row
    /// 0=space 1=pane 2=tab, None = closed.
    pub(crate) name_picker: Option<usize>,
    /// Pane picker (refs #497 slice 4): (move_mode, sel).
    /// Add: existing panes + new; Move: other tabs + new tab.
    pub(crate) pane_picker: Option<(bool, usize)>,
    /// Last sidebar space-name click, for double-click
    /// rename (refs #459). Single click enters the space
    /// stack (refs #556); a second click on the same
    /// space within the window starts the rename.
    pub(crate) last_space_click: Option<(SpaceId, std::time::Instant)>,
    /// Project-mod discovery cache (refs #582): keyed by
    /// focused pane cwd, so stat/hash runs on cwd/focus
    /// change only, never per frame (idle CPU, #564).
    /// Interior mutability: draw paths take `&App`.
    pub(crate) project_cache:
        std::cell::RefCell<Option<(String, config::ProjectDiscovery)>>,
    /// Trust prompt (refs #582): the project mod awaiting
    /// an allow/deny decision. Modal; no code has run.
    pub(crate) trust_prompt: Option<config::ProjectMod>,
    /// DBG overlay (refs #470), session-only.
    pub(crate) debug: DebugState,
    /// Sharing host/guest UI (refs #472), session-only.
    pub(crate) sharing: sharing::State,
    /// Live reach leases (refs #592 slice 2): who is
    /// reading/co-working in which pane, from hc reach
    /// events. Empty on old cores (no reach UI).
    pub(crate) reaches: Vec<ReachState>,
}

/// One live reach lease as rtui shows it (refs #592).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReachState {
    pub(crate) actor: Option<String>,
    pub(crate) target: String,
    pub(crate) write: bool,
}

/// Apply one reach event; returns toast text on
/// start/upgrade/end, None when nothing visibly changed.
pub(crate) fn apply_reach(
    reaches: &mut Vec<ReachState>,
    actor: Option<String>,
    target: String,
    write: bool,
    start: bool,
    snap: &hc::Snapshot,
    cfg: &config::Config,
) -> Option<String> {
    let pos = reaches
        .iter()
        .position(|r| r.actor == actor && r.target == target);
    if !start {
        let old = pos.map(|i| reaches.remove(i))?;
        return Some(reach_text(&old, snap, cfg, true));
    }
    match pos {
        Some(i) if reaches[i].write == write => None,
        Some(i) => {
            reaches[i].write = write;
            Some(reach_text(&reaches[i].clone(), snap, cfg, false))
        }
        None => {
            let r = ReachState { actor, target, write };
            let text = reach_text(&r, snap, cfg, false);
            reaches.push(r);
            Some(text)
        }
    }
}

/// `◆claude ◎ bash · reading` / `◆claude ◉ bash ·
/// co-working` / `? ◎ bash · reading` (unknown actor).
pub(crate) fn reach_text(
    r: &ReachState,
    snap: &hc::Snapshot,
    cfg: &config::Config,
    ended: bool,
) -> String {
    let name = |addr: &str| {
        snap.terminals
            .iter()
            .find(|t| t.address == addr)
            .map(|t| ask_agent_label(t))
            .unwrap_or_else(|| addr.to_string())
    };
    let who = match &r.actor {
        Some(a) => format!("{}{}", agent_marker(cfg.icons), name(a)),
        None => "?".to_string(),
    };
    let glyph = reach_glyph(r.write, cfg.icons);
    let verb = if ended {
        "done"
    } else if r.write {
        "co-working"
    } else {
        "reading"
    };
    format!("{who} {glyph} {} \u{00b7} {verb}", name(&r.target))
}

/// B1 reach glyph (refs #592): ring = human's pane,
/// centre = agent; hollow = looking in (reading),
/// filled = inside co-working (writing). Ascii o/*.
pub(crate) fn reach_glyph(write: bool, icons: config::IconSet) -> &'static str {
    match (icons, write) {
        (config::IconSet::Ascii, false) => "o",
        (config::IconSet::Ascii, true) => "*",
        (_, false) => "\u{25ce}",
        (_, true) => "\u{25c9}",
    }
}

/// Pill text for live reaches: latest first, +N more.
pub(crate) fn reach_pill(
    reaches: &[ReachState],
    snap: &hc::Snapshot,
    cfg: &config::Config,
) -> Option<String> {
    let latest = reaches.last()?;
    let mut text = reach_text(latest, snap, cfg, false);
    if reaches.len() > 1 {
        text += &format!(" +{}", reaches.len() - 1);
    }
    Some(text)
}

impl Default for App {
    fn default() -> Self {
        App {
            tabs: vec![TabState::new("main")],
            input_drafts: Default::default(),
            input_owner: None,
            active_tab: 0,
            tab_restore_notice: None,
            restore_notices: Vec::new(),
            selected: 0,
            attach_scrollback: 0,
            selected_machine: None,
            machine_focus: false,
            folded_machines: Default::default(),
            active_space: None,
            seen_selected: None,
            seen_selected_space: None,
            folded_spaces: Default::default(),
            folded_groups: Default::default(),
            folded_loaded: false,
            space_names: Default::default(),
            bookmarks: Default::default(),
            bookmark_spawn: None,
            helper_spawn: None,
            close_warn: None,
            picker_new_pane: false,
            drag_pane: None,
            drag_ghost: None,
            drag_target: None,
            selected_space_row: None,
            space_fold: config::SpaceFold::Manual,
            sidebar_idle_panes: config::SidebarIdlePanes::Collapse,
            expanded_idle: Default::default(),
            selected_group_row: None,
            sidebar_scroll: None,
            focus_pane: FocusPane::Sidebar,
            pane_modes: Default::default(),
            first_run_hint: false,
            mode_before_prefix: None,
            rename_return: None,
            ask_line: None,
            ask_history: Vec::new(),
            ask_recent: Vec::new(),
            split: None,
            input: String::new(),
            input_cursor: 0,
            help: None,
            help_scroll: 0,
            config_panel: None,
            config_toast: None,
            config_apply_key: None,
            picker: None,
            menu: None,
            context_menu: None,
            pin_fallback_address: None,
            machine_switch: None,
            hover_chrome: None,
            hover_since: None,
            hover_left_at: None,
            chrome_ripple: None,
            pointer: None,
            hover_divider: None,
            attach_unavailable: None,
            pressed_chrome: None,
            pressed_button: None,
            pressed_flash: None,
            flow_views: Default::default(),
            badge: None,
            pinned_active: None,
            pinned_visible: false,
            pinned_badges: Default::default(),
            pinned_errors: Default::default(),
            web_url: None,
            web_link: None,
            web_error: None,
            desktop_on: None,
            desktop_switchable: None,
            desktop_reason: None,
            desktop_reason_short: None,
            plan_needs_you: 0,
            prefix_pending: false,
            prefix_since: None,
            zoom: None,
            stack: false,
            stack_restore: None,
            float: None,
            stack_default: true,
            space_stack: None,
            space_last_used: Default::default(),
            locked: false,
            space_rename: None,
            name_picker: None,
            pane_picker: None,
            last_space_click: None,
            project_cache: std::cell::RefCell::new(None),
            trust_prompt: None,
            debug: DebugState::default(),
            sharing: sharing::State::default(),
            reaches: Vec::new(),
        }
    }
}

impl App {
    pub(crate) fn sync_stack_flag(&mut self) {
        if let Some(tree) = &self.split {
            self.stack = tree.stack_state() == crate::StackState::All;
            if !self.stack { self.stack_restore = None; }
        }
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.split = self.split.clone();
            tab.stack = self.stack;
            tab.stack_restore = self.stack_restore.clone();
        }
    }
    /// Seed pinned state from config at startup (refs
    /// #557): remembered active/visible, else first-run
    /// first `show` pinned active+shown. An explicit
    /// `--mod` dock wins startup, so the caller passes
    /// `explicit_mod` to leave pinned inactive then (the
    /// buttons still show; clicking switches).
    pub(crate) fn seed_pinned(&mut self, cfg: &config::Config, explicit_mod: bool) {
        self.pinned_active = None;
        self.pinned_visible = false;
        if cfg.pinned_mods.is_empty() || explicit_mod {
            return;
        }
        match &cfg.pinned_state {
            Some(state) => {
                if let Some(name) = &state.active {
                    if cfg.pinned_mods.iter().any(|p| &p.name == name) {
                        self.pinned_active = Some(name.clone());
                        self.pinned_visible = state.visible;
                    }
                }
            }
            None => {
                if let Some(first) = cfg
                    .pinned_mods
                    .iter()
                    .find(|p| p.show)
                    .or_else(|| cfg.pinned_mods.first())
                {
                    self.pinned_active = Some(first.name.clone());
                    self.pinned_visible = first.show;
                }
            }
        }
        // Missing pinned file: button warns from the start.
        for pinned in &cfg.pinned_mods {
            let missing = match &pinned.path {
                Some(path) => !path.exists(),
                None => true,
            };
            if missing {
                self.pinned_errors
                    .insert(pinned.name.clone(), format!("{} not found", pinned.mod_ref));
            }
        }
    }

    pub(crate) fn clamp(&mut self, count: usize) {
        if count == 0 {
            self.selected = 0;
            if self.focus_pane == FocusPane::Pane {
                self.focus_pane = FocusPane::Sidebar;
            }
        } else if self.selected >= count {
            self.selected = count - 1;
        }
    }
    #[cfg(test)]
    pub(crate) fn select_next(&mut self, count: usize) {
        if count > 0 {
            self.selected = (self.selected + 1).min(count - 1);
        }
    }
    #[cfg(test)]
    pub(crate) fn select_prev(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }
    /// Set/clear the chrome hover (refs #486): the tooltip
    /// delay restarts only when the hovered icon changes,
    /// so moving inside one icon never postpones it and
    /// sweeping across icons never shows it.
    pub(crate) fn set_hover_chrome(&mut self, kind: Option<ChromeKind>) {
        if self.hover_chrome != kind {
            self.hover_chrome = kind;
            self.hover_since =
                kind.map(|k| (k, std::time::Instant::now()));
        }
        if kind.is_some() {
            self.hover_left_at = None;
        }
    }
    /// Pointer-move hover tracking (refs #486): `kind`
    /// is the icon whose hover zone / tooltip box the
    /// pointer is on, None anywhere else. Leaving the
    /// icon+box starts the grace instead of clearing
    /// instantly; moving around outside never extends
    /// it. A click-dismissed hover (hover_since None)
    /// gets no grace: leaving clears it, so returning
    /// is a fresh re-hover with its own dwell, exactly
    /// as before. Switching to a different icon is
    /// immediate with its own dwell (sweeping across
    /// icons still never shows a tooltip).
    pub(crate) fn hover_pointer(
        &mut self,
        kind: Option<ChromeKind>,
        now: std::time::Instant,
    ) {
        match kind {
            Some(k) if self.hover_chrome == Some(k) => {
                // Back on the same icon/box inside the
                // grace: hover_since is untouched, so a
                // shown tooltip is simply still shown.
                self.hover_left_at = None;
            }
            Some(k) => {
                self.hover_chrome = Some(k);
                self.hover_since = Some((k, now));
                self.hover_left_at = None;
            }
            None => {
                if self.hover_chrome.is_some()
                    && self.hover_since.is_some()
                {
                    if self.hover_left_at.is_none() {
                        self.hover_left_at = Some(now);
                    }
                } else {
                    self.hover_chrome = None;
                    self.hover_since = None;
                    self.hover_left_at = None;
                }
            }
        }
    }
    /// Clear a hover whose grace ran out (refs #486).
    /// Called each loop turn before draw, so the
    /// tooltip goes ~300 ms after leaving even when
    /// the pointer then stops moving.
    pub(crate) fn expire_hover_grace(&mut self, now: std::time::Instant) {
        if self.hover_left_at.is_some_and(|left| {
            now.duration_since(left)
                >= Duration::from_millis(HOVER_GRACE_MS)
        }) {
            self.hover_chrome = None;
            self.hover_since = None;
            self.hover_left_at = None;
        }
    }
    pub(crate) fn selected_address(&self, snap: &hc::Snapshot) -> Option<String> {
        // Pinned pane unavailable: no typing target.
        // Selection index may still point at another
        // terminal (sidebar), but attach/draft/keys must
        // never silently go to that fallback.
        if self.pin_unavailable(snap).is_some() {
            return None;
        }
        snap.terminals
            .get(self.selected)
            .map(|t| t.address.clone())
            .filter(|a| !a.is_empty())
    }
    /// Key identifying a listed machine for copy/spawn:
    /// its address, else its label's first word (#71).
    pub(crate) fn machine_key(m: &hc::Entry) -> String {
        if !m.address.is_empty() {
            m.address.clone()
        } else {
            m.label.split_whitespace().next().unwrap_or("").to_string()
        }
    }
    /// Machine nodes for the hierarchy (refs #349): local
    /// first (synthesized when `machine.list` is empty or
    /// has no local entry), then listed machines, then
    /// machines only terminals name.
    pub(crate) fn machines(&self, snap: &hc::Snapshot) -> Vec<MachineInfo> {
        let mut nodes = machine_nodes(snap);
        // Bookmark on an offline/unlisted machine still
        // shows (refs #497 slice 2), state Unknown.
        for (machine, _) in &self.bookmarks {
            if !nodes.iter().any(|n| &n.id == machine) {
                nodes.push(MachineInfo {
                    label: machine.clone(),
                    id: machine.clone(),
                    entry: None,
                    terminals: 0,
                    agents: 0,
                    status: None,
                    state: MachineState::Unknown,
                    local: false,
                });
            }
        }
        nodes
    }
    pub(crate) fn selected_machine_node(&self, snap: &hc::Snapshot) -> Option<MachineInfo> {
        self.selected_machine
            .and_then(|i| machine_nodes(snap).into_iter().nth(i))
    }
    /// Selected machine id (`local` for the local node).
    pub(crate) fn selected_machine_key(&self, snap: &hc::Snapshot) -> Option<String> {
        self.selected_machine_node(snap).map(|node| node.id)
    }
    pub(crate) fn is_machine_folded(&self, id: &str) -> bool {
        self.folded_machines.contains(id)
    }
    /// `m`: cycle machine selection None -> 0 -> 1 -> … -> None.
    pub(crate) fn cycle_machine(&mut self, snap: &hc::Snapshot) {
        let count = machine_nodes(snap).len();
        self.sidebar_scroll = None;
        self.selected_machine = match self.selected_machine {
            None if count > 0 => Some(0),
            Some(i) if i + 1 < count => Some(i + 1),
            _ => None,
        };
        if self.selected_machine.is_none() && self.machine_focus {
            // Leaving machine selection ends focus too, so
            // no machine stays folded behind a filter the
            // user can no longer see or toggle.
            self.machine_focus = false;
            self.folded_machines.clear();
        }
    }
    /// Switch to machine `idx` (sidebar order),
    /// select its first pane, sidebar focus; j/k then
    /// cycle only that machine's panes, Enter focuses.
    pub(crate) fn switch_machine(&mut self, snap: &hc::Snapshot, idx: usize) -> Option<String> {
        let node = machine_nodes(snap).into_iter().nth(idx)?;
        // A machine switch leaves a space stack
        // (refs #644); no such machine keeps it.
        leave_space_stack(self);
        self.machine_switch = Some(idx);
        self.selected_machine = Some(idx);
        self.folded_machines.remove(&node.id);
        self.focus_pane = FocusPane::Sidebar;
        self.sidebar_scroll = None;
        if let Some(i) = self.machine_panes(snap, &node.id).first() {
            self.selected = *i;
        }
        Some(node.label)
    }
    fn machine_panes(&self, snap: &hc::Snapshot, machine: &str) -> Vec<usize> {
        self.visible_terminals_fold(snap, false)
            .into_iter()
            .filter(|&i| terminal_machine_id(snap, &snap.terminals[i]) == machine)
            .collect()
    }
    /// Switch mode: j/k/Up/Down cycle (wrap)
    /// only the switched machine's panes.
    pub(crate) fn cycle_machine_pane(&mut self, snap: &hc::Snapshot, forward: bool) -> bool {
        let Some(node) = self.machine_switch
            .and_then(|i| machine_nodes(snap).into_iter().nth(i))
        else { return false };
        let panes = self.machine_panes(snap, &node.id);
        if panes.is_empty() { return false; }
        let pos = panes.iter().position(|&i| i == self.selected);
        self.selected = match pos {
            Some(p) if forward => panes[(p + 1) % panes.len()],
            Some(p) => panes[(p + panes.len() - 1) % panes.len()],
            None => panes[0],
        };
        self.sidebar_scroll = None;
        true
    }
    pub(crate) fn move_machine(&mut self, snap: &hc::Snapshot, forward: bool) {
        let count = machine_nodes(snap).len();
        self.sidebar_scroll = None;
        if let Some(i) = self.selected_machine {
            self.selected_machine = Some(if forward {
                (i + 1).min(count.saturating_sub(1))
            } else {
                i.saturating_sub(1)
            });
        }
    }
    /// Toggle one machine's fold (marker click, refs
    /// #349): no selection change. Returns (terminal
    /// count, folded now).
    pub(crate) fn toggle_machine_fold(&mut self, snap: &hc::Snapshot, id: &str) -> Option<(usize, bool)> {
        let count = machine_nodes(snap)
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.terminals)?;
        let folded = if self.folded_machines.remove(id) {
            false
        } else {
            self.folded_machines.insert(id.to_string());
            true
        };
        if folded {
            self.pin_scroll_to_machine(snap, id);
        }
        Some((count, folded))
    }
    /// `h`/`l` with a machine selected: fold/unfold it.
    /// Returns (label, count, folded, changed).
    pub(crate) fn set_selected_machine_fold(
        &mut self,
        snap: &hc::Snapshot,
        fold: bool,
    ) -> Option<(String, usize, bool, bool)> {
        let node = self.selected_machine_node(snap)?;
        let changed = if fold {
            self.folded_machines.insert(node.id.clone())
        } else {
            self.folded_machines.remove(&node.id)
        };
        if fold && changed {
            self.pin_scroll_to_machine(snap, &node.id);
        }
        Some((node.label, node.terminals, fold, changed))
    }
    /// Machine-row name click (refs #349, parallel to
    /// space rows): clicking the selected, expanded
    /// machine folds it; clicking any other (or a folded)
    /// machine selects and unfolds it. Returns (count,
    /// folded now) — folded now means this click folded.
    pub(crate) fn click_machine_name(&mut self, snap: &hc::Snapshot, idx: usize) -> Option<(usize, bool)> {
        let node = machine_nodes(snap).into_iter().nth(idx)?;
        if self.selected_machine == Some(idx) && !self.is_machine_folded(&node.id) {
            self.folded_machines.insert(node.id.clone());
            self.sidebar_scroll = None;
            self.pin_scroll_to_machine(snap, &node.id);
            return Some((node.terminals, true));
        }
        self.selected_machine = Some(idx);
        self.folded_machines.remove(&node.id);
        self.sidebar_scroll = None;
        Some((node.terminals, false))
    }
    /// `f` with a machine selected (refs #349): focus it
    /// by folding every other machine; `f` again unfolds
    /// all. Returns focus-on now.
    pub(crate) fn toggle_machine_focus(&mut self, snap: &hc::Snapshot) -> Option<bool> {
        let node = self.selected_machine_node(snap)?;
        self.machine_focus = !self.machine_focus;
        if self.machine_focus {
            self.folded_machines = machine_nodes(snap)
                .into_iter()
                .map(|m| m.id)
                .filter(|id| *id != node.id)
                .collect();
        } else {
            self.folded_machines.clear();
        }
        self.sidebar_scroll = None;
        Some(self.machine_focus)
    }
    /// After folding the machine that holds the selected
    /// terminal, pin the manual scroll offset to that
    /// machine's row so the window does not jump.
    fn pin_scroll_to_machine(&mut self, snap: &hc::Snapshot, id: &str) {
        let selected_machine = snap
            .terminals
            .get(self.selected)
            .map(|t| terminal_machine_id(snap, t));
        if selected_machine.as_deref() != Some(id) {
            return;
        }
        let nodes = machine_nodes(snap);
        if let Some(idx) = nodes.iter().position(|m| m.id == id) {
            let rows = sidebar_rows(snap, self);
            if let Some(pos) = rows.iter().position(|r| *r == SidebarRow::Machine(idx)) {
                self.sidebar_scroll = Some(pos);
            }
        }
    }
    /// Spaces in hierarchy order (machine order, then
    /// recent-first within the machine, refs #497;
    /// first-seen until focus moves) with terminal
    /// counts and aggregate status (#110, refs #349).
    /// Spaces derivation, cached (refs #566): a draw
    /// called this ~40x (sidebar, tabs, status, stack),
    /// each re-deriving every terminal's space id —
    /// ~14 ms of a 20 ms frame at 80 panes, paid on
    /// stack enter/exit and every keystroke frame.
    /// Fingerprint covers every field the derivation
    /// reads; 2 s TTL matches the git-detect cache, so
    /// a repo appearing under an unchanged cwd is
    /// picked up on the same cadence as before.
    pub(crate) fn spaces(&self, snap: &hc::Snapshot) -> Vec<SpaceInfo> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for t in snap.terminals.iter().chain(snap.machines.iter()) {
            t.address.hash(&mut h);
            t.label.hash(&mut h);
            t.detail.hash(&mut h);
            t.cwd.hash(&mut h);
            t.root_cwd.hash(&mut h);
            t.status.hash(&mut h);
            t.machine.hash(&mut h);
            t.space.hash(&mut h);
            t.space_id.hash(&mut h);
            t.agent_name.hash(&mut h);
            t.foreground_name.hash(&mut h);
        }
        self.bookmarks.hash(&mut h);
        self.space_names.hash(&mut h);
        let key = h.finish();
        thread_local! {
            static CACHE: std::cell::RefCell<
                Option<(u64, std::time::Instant, Vec<SpaceInfo>)>,
            > = const { std::cell::RefCell::new(None) };
        }
        let hit = CACHE.with(|c| {
            c.borrow().as_ref().and_then(|(k, at, spaces)| {
                (*k == key
                    && at.elapsed() < Duration::from_secs(2))
                .then(|| spaces.clone())
            })
        });
        if let Some(spaces) = hit {
            return spaces;
        }
        let spaces = self.spaces_uncached(snap);
        CACHE.with(|c| {
            *c.borrow_mut() =
                Some((key, std::time::Instant::now(), spaces.clone()));
        });
        spaces
    }

    fn spaces_uncached(&self, snap: &hc::Snapshot) -> Vec<SpaceInfo> {
        let mut spaces = spaces_of(snap);
        // Bookmark dirs (refs #497 slice 2): derived
        // space stays; empty bookmark adds its row,
        // gone target is honest unavailable.
        if !self.bookmarks.is_empty() {
            let nodes = machine_nodes(snap);
            for (machine, dir) in &self.bookmarks {
                // A bookmarked dir inside a repo is the repo
                // space (refs #553): it matches the derived
                // repo row instead of adding a second row.
                let id = dir_space_id(machine, dir);
                let unavailable = if machine == "local" {
                    !std::path::Path::new(dir).is_dir()
                } else {
                    !nodes.iter().any(|n| &n.id == machine)
                };
                match spaces.iter_mut().find(|sp| sp.id == id) {
                    Some(sp) => {
                        sp.bookmark = true;
                        sp.unavailable = unavailable;
                    }
                    None => spaces.push(SpaceInfo {
                        name: id.name.clone(),
                        id,
                        terminals: 0,
                        agents: 0,
                        status: None,
                        bookmark: true,
                        unavailable,
                        groups: Vec::new(),
                    }),
                }
            }
            // Drop the synthetic empty main when real
            // bookmark rows exist and no terminals.
            if snap.terminals.is_empty() && spaces.len() > 1 {
                spaces.retain(|sp| sp.bookmark);
            }
        }
        // Custom display label (refs #497) wins over the
        // fish label; identity (machine+dir) unchanged,
        // hover still shows the full path.
        if !self.space_names.is_empty() {
            for sp in &mut spaces {
                if let Some(dir) = &sp.id.dir {
                    if let Some(name) = self
                        .space_names
                        .get(&(sp.id.machine.clone(), dir.clone()))
                    {
                        sp.name = name.clone();
                        sp.id.name = name.clone();
                    }
                }
            }
        }
        // Stable alphabetical order inside a machine
        // (refs #548/#553, supersedes recent-first):
        // alphabetical by repo/space name, then identity,
        // case-insensitive; focus and status never reorder.
        // Machine rank = first appearance. Bookmarks sort
        // in the same order.
        {
            let mut rank: std::collections::BTreeMap<String, usize> =
                Default::default();
            for sp in &spaces {
                let n = rank.len();
                rank.entry(sp.id.machine.clone()).or_insert(n);
            }
            spaces.sort_by(|a, b| {
                rank[&a.id.machine].cmp(&rank[&b.id.machine]).then_with(|| {
                    a.id.name
                        .to_lowercase()
                        .cmp(&b.id.name.to_lowercase())
                        .then_with(|| {
                            a.id.identity()
                                .to_lowercase()
                                .cmp(&b.id.identity().to_lowercase())
                        })
                })
            });
        }
        spaces
    }
    /// Space shown active: the explicit switch if set,
    /// else the selected terminal's space.
    pub(crate) fn shown_space(&self, snap: &hc::Snapshot) -> Option<SpaceId> {
        self.active_space.clone().or_else(|| {
            snap.terminals
                .get(self.selected)
                .map(|t| terminal_space_id(snap, t))
        })
    }
    /// Shown space follows the pane (refs #402):
    /// `active_space` is set by space switch/click and
    /// was never updated when the user then selected a
    /// pane in another space (sidebar j/k/click, Alt
    /// jump, tab switch), so tab fill, divider glow and
    /// the sidebar active row kept the old space's
    /// identity colour — read as the old pin staying
    /// highlighted after switching to a non-pin pane.
    /// A selection *change* moves active_space to the
    /// new pane's space; selecting an empty space does
    /// not change the selection, so it stays shown.
    /// Unavailable pin: selection is only the fallback
    /// index, shown space stays the pin's.
    pub(crate) fn sync_active_space(&mut self, snap: &hc::Snapshot) {
        // Space stack live membership (refs #556): cd in
        // joins, cd out / close leaves, selecting a pane
        // outside exits. Runs before the seen-selection
        // early return: membership can change while the
        // selection index stands still.
        reconcile_space_stack(self, snap);
        let cur = snap
            .terminals
            .get(self.selected)
            .map(|t| t.address.clone());
        // cd across spaces/groups (refs #553): the selected
        // pane's derived space can change without selection
        // moving; active space must follow it.
        let cur_space = snap
            .terminals
            .get(self.selected)
            .map(|t| terminal_space_id(snap, t));
        // Last-used pane per space (refs #556 entry pick).
        if let (Some(addr), Some(id)) = (&cur, &cur_space) {
            if !addr.is_empty() {
                self.space_last_used.insert(id.clone(), addr.clone());
            }
        }
        if cur == self.seen_selected && cur_space == self.seen_selected_space {
            return;
        }
        if self.pin_unavailable(snap).is_some() {
            // Keep seen stale: when the pin returns,
            // the fallback selection is re-evaluated.
            return;
        }
        let first = self.seen_selected.is_none();
        self.seen_selected = cur;
        self.seen_selected_space = cur_space.clone();
        if first {
            return;
        }
        if let Some(id) = cur_space {
            if self.active_space.as_ref().is_some_and(|a| a != &id) {
                self.active_space = Some(id);
            }
        }
    }
    /// Is this sidebar space folded (terminal rows hidden)?
    pub(crate) fn is_folded(&self, id: &SpaceId) -> bool {
        self.folded_spaces.contains(id)
    }
    /// Is this worktree group folded (refs #553)?
    pub(crate) fn is_group_folded(&self, id: &SpaceId, key: &str) -> bool {
        self.folded_groups
            .contains(&(id.clone(), key.to_string()))
    }
    /// Toggle one worktree group's fold (refs #553):
    /// no space switch, no selection change. Returns
    /// (label, terminal count, folded now).
    pub(crate) fn toggle_group_fold(
        &mut self,
        snap: &hc::Snapshot,
        id: &SpaceId,
        key: &str,
    ) -> Option<(String, usize, bool)> {
        let group = self
            .spaces(snap)
            .into_iter()
            .find(|sp| &sp.id == id)?
            .groups
            .into_iter()
            .find(|g| g.key == key)?;
        let fold_key = (id.clone(), key.to_string());
        let folded = if self.folded_groups.remove(&fold_key) {
            false
        } else {
            self.folded_groups.insert(fold_key);
            true
        };
        Some((group.label, group.terminals, folded))
    }
    /// Selected pane's worktree group (refs #553), when
    /// it sits in a repo space.
    pub(crate) fn selected_group(
        &self,
        snap: &hc::Snapshot,
    ) -> Option<(SpaceId, GroupInfo)> {
        // Branch keyboard cursor wins (refs #768): h/l
        // fold the branch j/k landed on, not the
        // selected pane's group.
        if let Some((id, key)) = &self.selected_group_row {
            if let Some(group) = self
                .spaces(snap)
                .into_iter()
                .find(|sp| &sp.id == id)
                .and_then(|sp| {
                    sp.groups.into_iter().find(|g| &g.key == key)
                })
            {
                return Some((id.clone(), group));
            }
        }
        let t = snap.terminals.get(self.selected)?;
        let git = terminal_git(snap, t)?;
        let id = terminal_space_id(snap, t);
        let group = self
            .spaces(snap)
            .into_iter()
            .find(|sp| sp.id == id)?
            .groups
            .into_iter()
            .find(|g| g.key == git.worktree_root)?;
        Some((id, group))
    }
    /// `h`/`l` group step (refs #553): fold/unfold the
    /// selected pane's worktree group. Returns (label,
    /// count, changed).
    pub(crate) fn set_selected_group_fold(
        &mut self,
        snap: &hc::Snapshot,
        fold: bool,
    ) -> Option<(String, usize, bool)> {
        let (id, group) = self.selected_group(snap)?;
        let key = (id, group.key.clone());
        let changed = if fold {
            self.folded_groups.insert(key)
        } else {
            self.folded_groups.remove(&key)
        };
        Some((group.label, group.terminals, changed))
    }
    /// Toggle bookmark for a dir space (refs #497
    /// slice 2). Returns Some(now bookmarked), None for
    /// legacy no-dir space. Remove never kills a pane.
    pub(crate) fn toggle_bookmark(&mut self, id: &SpaceId) -> Option<bool> {
        let dir = id.dir.clone()?;
        let key = (id.machine.clone(), dir);
        if self.bookmarks.remove(&key) {
            Some(false)
        } else {
            self.bookmarks.insert(key);
            Some(true)
        }
    }
    pub(crate) fn bookmark_rows(&self) -> Vec<(String, String)> {
        self.bookmarks.iter().cloned().collect()
    }
    /// Accordion mode: fold every space except `keep`.
    /// No-op in manual mode.
    pub(crate) fn accordion_apply(&mut self, snap: &hc::Snapshot, keep: &SpaceId) {
        if self.space_fold != config::SpaceFold::Accordion {
            return;
        }
        self.folded_spaces = self
            .spaces(snap)
            .into_iter()
            .map(|sp| sp.id)
            .filter(|id| id != keep)
            .collect();
    }
    /// Take the fold mode from cfg (startup, snapshot,
    /// config reload). Accordion folds every space except
    /// the shown one right away; manual keeps whatever
    /// folds the session already has.
    pub(crate) fn apply_space_fold_cfg(
        &mut self,
        cfg: &config::Config,
        snap: &hc::Snapshot,
    ) {
        self.space_fold = cfg.space_fold;
        self.sidebar_idle_panes = cfg.sidebar_idle_panes;
        if !self.folded_loaded {
            self.folded_loaded = true;
            // Persisted exact-dir keys migrate to the repo
            // space (refs #553): a saved dir inside a repo
            // keys by the repo representative dir, so folds,
            // names and bookmarks land on the repo space
            // instead of orphaning. Two old names for one
            // repo conflict — the first saved wins (flagged
            // for review); folds/bookmarks dedupe in their
            // sets. Pinned/layout tabs key by pane address,
            // so they need no migration.
            for (machine, dir, name) in &cfg.space_names {
                let id = dir_space_id(machine, dir);
                let key = (
                    machine.clone(),
                    id.dir.clone().unwrap_or_else(|| dir.clone()),
                );
                self.space_names.entry(key).or_insert_with(|| name.clone());
            }
            for (machine, dir) in &cfg.bookmarks {
                let id = dir_space_id(machine, dir);
                self.bookmarks.insert((
                    machine.clone(),
                    id.dir.clone().unwrap_or_else(|| dir.clone()),
                ));
            }
            for (machine, dir) in &cfg.folded_spaces {
                self.folded_spaces.insert(dir_space_id(machine, dir));
            }
        }
        if let Some(keep) = self.shown_space(snap) {
            self.folded_spaces.remove(&keep);
            self.folded_machines.remove(&keep.machine);
            self.accordion_apply(snap, &keep);
        }
    }
    /// After folding the space that holds the selected
    /// terminal, pin the manual scroll offset to that
    /// space's row so the window does not jump to the top
    /// (the selected terminal row no longer exists).
    fn pin_scroll_to_space(&mut self, snap: &hc::Snapshot, id: &SpaceId) {
        let selected_space = snap
            .terminals
            .get(self.selected)
            .map(|t| terminal_space_id(snap, t));
        if selected_space.as_ref() != Some(id) {
            return;
        }
        let spaces = self.spaces(snap);
        if let Some(idx) = spaces.iter().position(|sp| &sp.id == id) {
            let rows = sidebar_rows(snap, self);
            if let Some(pos) = rows
                .iter()
                .position(|r| *r == SidebarRow::Space(idx))
            {
                self.sidebar_scroll = Some(pos);
            }
        }
    }
    /// Toggle one space's fold (marker click, refs #311
    /// A): no space switch, no selection change. Returns
    /// (terminal count, folded now).
    pub(crate) fn toggle_space_fold(&mut self, snap: &hc::Snapshot, id: &SpaceId) -> Option<(usize, bool)> {
        let count = self
            .spaces(snap)
            .iter()
            .find(|sp| &sp.id == id)
            .map(|sp| sp.terminals)?;
        let folded = if self.folded_spaces.remove(id) {
            false
        } else {
            self.folded_spaces.insert(id.clone());
            true
        };
        if folded {
            self.pin_scroll_to_space(snap, id);
        }
        Some((count, folded))
    }
    /// `h`/`l` in Sidebar focus: fold/unfold the selected
    /// terminal's space. Returns (id, count, folded,
    /// changed).
    pub(crate) fn set_selected_space_fold(
        &mut self,
        snap: &hc::Snapshot,
        fold: bool,
    ) -> Option<(SpaceId, usize, bool, bool)> {
        let id = snap
            .terminals
            .get(self.selected)
            .map(|t| terminal_space_id(snap, t))?;
        let count = self
            .spaces(snap)
            .iter()
            .find(|sp| sp.id == id)
            .map(|sp| sp.terminals)?;
        let changed = if fold {
            self.folded_spaces.insert(id.clone())
        } else {
            self.folded_spaces.remove(&id)
        };
        if fold && changed {
            self.pin_scroll_to_space(snap, &id);
        }
        Some((id, count, fold, changed))
    }
    /// Switch to a space: select its first terminal and
    /// unfold it and its machine (selection is never
    /// hidden after a switch); accordion mode folds the
    /// other spaces. Returns the space id.
    pub(crate) fn select_space(&mut self, snap: &hc::Snapshot, id: &SpaceId) -> Option<SpaceId> {
        if !self.spaces(snap).iter().any(|sp| &sp.id == id) {
            return None;
        }
        self.active_space = Some(id.clone());
        self.selected_space_row = Some(id.clone());
        self.selected_machine = None;
        self.folded_spaces.remove(id);
        self.folded_machines.remove(&id.machine);
        self.accordion_apply(snap, id);
        self.sidebar_scroll = None;
        if let Some(i) = snap
            .terminals
            .iter()
            .position(|t| &terminal_space_id(snap, t) == id)
        {
            self.selected = i;
        }
        Some(id.clone())
    }
    /// Start inline rename of a space (refs #459): switch
    /// to it and unfold it + its machine so the row being
    /// edited is visible, name pre-selected when fresh
    /// (just created) so typing replaces the default.
    /// Returns false when the space does not exist.
    pub(crate) fn start_space_rename(&mut self, snap: &hc::Snapshot, id: &SpaceId, fresh: bool) -> bool {
        let Some(sp) = self.spaces(snap).into_iter().find(|sp| &sp.id == id) else {
            return false;
        };
        self.capture_rename_return(snap);
        self.select_space(snap, id);
        self.folded_spaces.remove(id);
        self.folded_machines.remove(&id.machine);
        self.selected_space_row = Some(sp.id.clone());
        self.space_rename = Some(SpaceRename {
            target: RenameTarget::Space(sp.id),
            cursor: sp.name.chars().count(),
            text: sp.name,
            selected_all: fresh,
            fresh,
        });
        true
    }
    /// Start inline rename of the selected pane (refs
    /// #497): editor on its sidebar row, starting from
    /// the custom name when set, else the record name.
    /// Returns false when no pane is selected.
    fn start_pane_rename(&mut self, snap: &hc::Snapshot) -> bool {
        let Some(t) = snap.terminals.get(self.selected) else {
            return false;
        };
        if t.address.is_empty() || hc::is_pending_address(&t.address) {
            return false;
        }
        self.capture_rename_return(snap);
        let text = t
            .name_override
            .clone()
            .unwrap_or_else(|| terminal_row_text(t, 64));
        self.space_rename = Some(SpaceRename {
            target: RenameTarget::Pane(t.address.clone()),
            cursor: text.chars().count(),
            text,
            selected_all: false,
            fresh: false,
        });
        true
    }
    /// `prefix+n` names the focused thing (refs #497,
    /// Shawn pick B): sidebar space row -> space label,
    /// pane focus / sidebar pane row -> pane name.
    /// Tab/layout has no focus state today, so Mod focus
    /// and a selected machine row get an honest hint,
    /// never a fake rename. Returns the status message.
    pub(crate) fn start_focused_rename(&mut self, snap: &hc::Snapshot) -> String {
        match self.focus_pane {
            FocusPane::Mod => {
                "prefix+n: use prefix+N name picker for tab (#497)"
                    .into()
            }
            FocusPane::Sidebar if self.selected_machine.is_some() => {
                "prefix+n: select a space or pane row to name it".into()
            }
            FocusPane::Sidebar => {
                if let Some(id) = self.selected_space_row.clone() {
                    if self.start_space_rename(snap, &id, false) {
                        return "rename space \u{2014} type, Enter keeps, Esc cancels, empty clears"
                            .into();
                    }
                }
                if self.start_pane_rename(snap) {
                    "rename pane \u{2014} type, Enter keeps, Esc cancels, empty clears"
                        .into()
                } else {
                    "prefix+n: no pane to name".into()
                }
            }
            FocusPane::Pane => {
                if self.start_pane_rename(snap) {
                    "rename pane \u{2014} type, Enter keeps, Esc cancels, empty clears"
                        .into()
                } else {
                    "prefix+n: no pane to name".into()
                }
            }
        }
    }
    /// Start inline rename of the active tab/layout
    /// (refs #497 picker). The main anchor keeps its
    /// name (refs #640); returns false there. A
    /// flagged/pinned tab named "main" renames freely.
    pub(crate) fn start_tab_rename(&mut self) -> bool {
        if is_main_anchor(&self.tabs[self.active_tab]) {
            return false;
        }
        let tab = &self.tabs[self.active_tab];
        let text = tab.name.clone();
        self.space_rename = Some(SpaceRename {
            target: RenameTarget::Tab(self.active_tab),
            cursor: text.chars().count(),
            text,
            selected_all: false,
            fresh: false,
        });
        true
    }
    /// Name picker rows (refs #497): current names of
    /// space / pane / tab, in menu order.
    pub(crate) fn name_picker_rows(&self, snap: &hc::Snapshot) -> [String; 3] {
        let space = self
            .shown_space(snap)
            .and_then(|id| {
                self.spaces(snap)
                    .into_iter()
                    .find(|sp| sp.id == id)
                    .map(|sp| sp.name)
            })
            .unwrap_or_else(|| "main".into());
        let pane = snap
            .terminals
            .get(self.selected)
            .map(|t| terminal_row_text(t, 32))
            .unwrap_or_else(|| "(no pane)".into());
        let tab = self.tabs[self.active_tab].name.clone();
        [
            format!("space: {space}"),
            format!("pane: {pane}"),
            format!("tab: {tab}"),
        ]
    }
    /// Activate a name picker row (refs #497): start
    /// inline rename of that label only.
    /// Move-pane targets (refs #643 F6): every other
    /// tab except pin tabs — a pin is one pane by
    /// definition, so moving a pane onto it would
    /// give it a tree and break the pin. Flagged /
    /// layout / main tabs own a tree and may receive.
    /// Picker rows, picker activation, and drag-to-tab
    /// all resolve through this one list so their
    /// row indices can never disagree.
    pub(crate) fn move_targets(&self) -> Vec<usize> {
        self.tabs.iter().enumerate()
            .filter(|(i, t)| *i != self.active_tab && t.pin.is_none())
            .map(|(i, _)| i).collect()
    }
    pub(crate) fn pane_picker_rows(&self, snap: &hc::Snapshot) -> Vec<String> {
        let Some((move_mode, _)) = self.pane_picker else { return Vec::new() };
        if move_mode {
            let mut rows: Vec<String> = self.move_targets().iter()
                .map(|&i| format!("move to tab: {}", self.tabs[i].name)).collect();
            rows.push("move to new tab".into());
            rows
        } else {
            let mut rows = vec!["new pane here".to_string()];
            for t in &snap.terminals {
                if t.status.as_deref() == Some("unavailable") { continue; }
                let space = terminal_space_id(snap, t);
                let here = self.split.as_ref().is_some_and(|tr| tr.contains(&t.address));
                rows.push(format!("{}{} \u{00b7} {} \u{00b7} {}",
                    if here { "\u{2713} " } else { "" },
                    terminal_row_text(t, 24), space.machine,
                    space.dir.as_deref().unwrap_or(&space.name)));
            }
            rows
        }
    }
    /// Activate picker row; returns message, queues
    /// new-pane spawn via bookmark_spawn-like flag:
    /// caller checks `picker_new_pane`.
    pub(crate) fn activate_pane_picker(&mut self, snap: &hc::Snapshot, sel: usize) -> String {
        let Some((move_mode, _)) = self.pane_picker.take() else { return String::new() };
        if self.space_stack.is_some() {
            // View-only (refs #556): adding/moving a pane
            // would mutate a tab layout; `~` exits first.
            return space_stack_view_only_refusal();
        }
        if move_mode {
            let Some(addr) = self.selected_address(snap) else {
                return "no pane to move".into();
            };
            let targets = self.move_targets();
            let source = self.active_tab;
            // Remove from the current layout (move only,
            // refs #643 F6). Capture what remains before
            // a one-leaf tree collapses to single-pane,
            // so the source tab keeps an honest selection
            // instead of an empty selected_address.
            self.save_tab(snap);
            let source_panes = self.tabs.get(source)
                .map(Self::tab_panes).unwrap_or_default();
            if let Some(tree) = &mut self.split {
                tree.remove(&addr);
            }
            let remaining: Vec<String> = self.split.as_ref()
                .map(|tr| tr.terminals()).unwrap_or_default();
            if matches!(self.split, Some(PaneTree::Leaf(_))) {
                self.split = None;
            }
            self.sync_stack_flag();
            let source_split = self.split.clone();
            let mut remove_source = false;
            if let Some(tab) = self.tabs.get_mut(source) {
                tab.split = source_split;
                if let Some(pin) = &tab.pin {
                    // Moving the pinned pane out shares it
                    // with the target; the pin tab keeps
                    // its pane and stays enterable, never
                    // stranded with no selection.
                    tab.selected_address = Some(pin.address.clone());
                } else if tab.selected_address.as_deref() == Some(&addr)
                    || (!remaining.is_empty()
                        && tab.selected_address.as_ref()
                            .is_some_and(|a| !remaining.contains(a)))
                {
                    tab.selected_address = tab.tree_focus.clone()
                        .filter(|a| remaining.contains(a))
                        .or_else(|| remaining.first().cloned());
                }
                if tab.tree_focus.as_deref() == Some(&addr) {
                    tab.tree_focus = remaining.first().cloned();
                }
                // Last pane moved out: no empty tab left
                // behind. The main anchor and pin tabs
                // are places, not empty layouts, and stay
                // (refs #640 / pin model).
                remove_source = remaining.is_empty()
                    && !source_panes.is_empty()
                    && source_panes.iter().all(|a| a == &addr)
                    && tab.pin.is_none()
                    && !is_main_anchor(tab);
            }
            if sel >= targets.len() {
                let mut tab = TabState::new("tab");
                tab.selected_address = Some(addr.clone());
                self.tabs.push(tab);
                let mut idx = self.tabs.len() - 1;
                if remove_source {
                    self.tabs.remove(source);
                    idx -= 1;
                }
                // Activate the new tab by identity, never
                // by searching selected_address: a flagged
                // tab sharing this pane would match first
                // after reorder and steal the landing.
                self.active_tab = idx;
                self.reorder_tabs();
                self.load_tab(snap);
                if let Some(i) = snap.terminals.iter().position(|t| t.address == addr) {
                    self.selected = i;
                }
                self.enter_type(snap);
                return format!("moved {addr} to new tab");
            }
            let mut idx = targets[sel];
            // Add to target layout beside its focus, once.
            // Targets exclude pin tabs (move_targets), so
            // this never gives a pin a tree.
            {
                let tab = &mut self.tabs[idx];
                match &mut tab.split {
                    Some(tree) => {
                        if !tree.contains(&addr) {
                            let anchor = tab.selected_address.clone()
                                .filter(|a| tree.contains(a))
                                .unwrap_or_else(|| tree.terminals()[0].clone());
                            tree.split(&anchor, SplitDir::Vertical, &addr);
                        }
                    }
                    None => {
                        if let Some(existing) = tab.selected_address.clone() {
                            if existing != addr {
                                tab.split = Some(PaneTree::pair(&existing, SplitDir::Vertical, &addr));
                            }
                        } else {
                            tab.selected_address = Some(addr.clone());
                        }
                    }
                }
                tab.selected_address = Some(addr.clone());
            }
            let name = self.tabs[idx].name.clone();
            if remove_source {
                self.tabs.remove(source);
                if source < idx {
                    idx -= 1;
                }
            }
            self.active_tab = idx;
            self.load_tab(snap);
            if let Some(i) = snap.terminals.iter().position(|t| t.address == addr) {
                self.selected = i;
            }
            self.enter_type(snap);
            return format!("moved {addr} to tab {name}");
        }
        if sel == 0 {
            self.picker_new_pane = true;
            return "new pane".into();
        }
        let panes: Vec<&hc::Entry> = snap.terminals.iter()
            .filter(|t| t.status.as_deref() != Some("unavailable")).collect();
        let Some(t) = panes.get(sel - 1) else { return "no such pane".into() };
        let addr = t.address.clone();
        if self.split.as_ref().is_some_and(|tr| tr.contains(&addr)) {
            if let Some(i) = snap.terminals.iter().position(|x| x.address == addr) {
                self.selected = i;
            }
            self.enter_type(snap);
            return format!("already in layout \u{2014} focused {addr}");
        }
        let anchor0 = self.selected_address(snap);
        // Split follows the visible pane (refs #630):
        // adding beside an anchor outside the active
        // tree lands in the anchor's tab, not a focus
        // no-op; the active tree stays untouched.
        if let Some(anchor) = &anchor0 {
            if anchor != &addr {
                self.prepare_split(snap, anchor);
            }
        }
        if self.split.as_ref().is_some_and(|tr| tr.contains(&addr)) {
            if let Some(i) = snap.terminals.iter().position(|x| x.address == addr) {
                self.selected = i;
            }
            self.enter_type(snap);
            return format!("already in layout \u{2014} focused {addr}");
        }
        match (&mut self.split, anchor0) {
            (Some(tree), Some(anchor)) if tree.contains(&anchor) => {
                tree.split(&anchor, SplitDir::Vertical, &addr);
            }
            (None, Some(anchor)) if anchor != addr => {
                self.split = Some(PaneTree::pair(&anchor, SplitDir::Vertical, &addr));
            }
            _ => {
                if let Some(i) = snap.terminals.iter().position(|x| x.address == addr) {
                    self.selected = i;
                }
                self.enter_type(snap);
                return format!("focused {addr}");
            }
        }
        if let Some(i) = snap.terminals.iter().position(|x| x.address == addr) {
            self.selected = i;
        }
        self.enter_type(snap);
        self.save_tab(snap);
        format!("added {addr} to layout")
    }
    /// Drop dragged pane (refs #497 slice 5): edge
    /// splits beside target, centre swaps with target,
    /// once per layout. Returns message.
    pub(crate) fn drop_drag(&mut self, snap: &hc::Snapshot, addr: &str, target: &str, zone: &str) -> String {
        if self.space_stack.is_some() {
            // View-only (refs #556): edge split / centre
            // swap would mutate the tab layout.
            return space_stack_view_only_refusal();
        }
        if addr == target {
            return "drag cancelled \u{2014} same pane".into();
        }
        match zone {
            "centre" => {
                // Swap: replace target leaf with addr and
                // addr leaf (if present) with target.
                if let Some(tree) = &mut self.split {
                    if tree.contains(addr) && tree.contains(target) {
                        tree.replace(addr, "\u{1}swap");
                        tree.replace(target, addr);
                        tree.replace("\u{1}swap", target);
                    } else if tree.contains(target) {
                        tree.replace(target, addr);
                    } else {
                        return "drag cancelled \u{2014} no target".into();
                    }
                } else {
                    // Single pane: centre = show dragged.
                    if let Some(i) = snap.terminals.iter().position(|t| t.address == addr) {
                        self.selected = i;
                    }
                    self.land_command(snap);
                    return format!("swapped to {addr}");
                }
                if let Some(i) = snap.terminals.iter().position(|t| t.address == addr) {
                    self.selected = i;
                }
                self.land_command(snap);
                self.save_tab(snap);
                format!("swapped {addr} with {target}")
            }
            _ => {
                let dir = if zone == "top" || zone == "bottom" {
                    SplitDir::Horizontal
                } else {
                    SplitDir::Vertical
                };
                // A pin tab keeps one pane (refs #643
                // F6): an edge drop whose split would
                // land in a pin tab refuses honestly
                // before switching anywhere, instead of
                // giving the pin a tree. A target already
                // inside the active tree splits there as
                // before, pin tab untouched.
                let pin_home = self.split_home_tab(target)
                    .is_some_and(|i| self.tabs[i].pin.is_some());
                let active_pin = self.tabs.get(self.active_tab)
                    .is_some_and(|t| t.pin.is_some());
                if pin_home || (active_pin
                    && !self.split.as_ref().is_some_and(|tr| tr.contains(target)))
                {
                    return "drag cancelled \u{2014} pin tab keeps one pane; drop in a layout or main tab".into();
                }
                // Split follows the visible pane
                // (refs #630): an edge drop on a pane
                // outside the active tree lands in that
                // pane's tab instead of cancelling.
                self.prepare_split(snap, target);
                if self.split.as_ref().is_some_and(|tr| tr.contains(addr)) {
                    if let Some(i) = snap.terminals.iter().position(|t| t.address == addr) {
                        self.selected = i;
                    }
                    self.land_command(snap);
                    return format!("already in layout \u{2014} focused {addr}");
                }
                match &mut self.split {
                    Some(tree) if tree.contains(target) => {
                        tree.split(target, dir, addr);
                    }
                    None => {
                        self.split = Some(PaneTree::pair(target, dir, addr));
                    }
                    _ => return "drag cancelled \u{2014} no target".into(),
                }
                if let Some(i) = snap.terminals.iter().position(|t| t.address == addr) {
                    self.selected = i;
                }
                self.land_command(snap);
                self.save_tab(snap);
                format!("split {zone}: added {addr}")
            }
        }
    }
    pub(crate) fn activate_name_picker(
        &mut self,
        snap: &hc::Snapshot,
        sel: usize,
    ) -> String {
        self.capture_rename_return(snap);
        let msg = match sel {
            0 => {
                if self.start_current_space_rename(snap) {
                    "rename space \u{2014} type, Enter keeps, Esc cancels, empty clears".into()
                } else {
                    "rename space: no space".into()
                }
            }
            1 => {
                if self.start_pane_rename(snap) {
                    "rename pane \u{2014} type, Enter keeps, Esc cancels, empty clears".into()
                } else {
                    "rename pane: no pane".into()
                }
            }
            _ => {
                if self.start_tab_rename() {
                    "rename tab \u{2014} type, Enter keeps, Esc cancels, empty clears".into()
                } else {
                    "main tab keeps its name \u{2014} it is the anchor".into()
                }
            }
        };
        if self.space_rename.is_none() {
            // No editor opened: no return point to keep.
            self.rename_return = None;
            self.mode_before_prefix = None;
        }
        msg
    }
    /// Rename the shown/current space (prefix+, / menu).
    pub(crate) fn start_current_space_rename(&mut self, snap: &hc::Snapshot) -> bool {
        match self.shown_space(snap) {
            Some(id) => self.start_space_rename(snap, &id, false),
            None => false,
        }
    }
    /// Current machine id: shown space's machine, else
    /// the selected terminal's, else local.
    pub(crate) fn current_machine(&self, snap: &hc::Snapshot) -> String {
        self.shown_space(snap)
            .map(|id| id.machine)
            .unwrap_or_else(|| "local".into())
    }
    /// Spaces of one machine, sidebar order.
    pub(crate) fn spaces_in_machine(&self, snap: &hc::Snapshot, machine: &str) -> Vec<SpaceInfo> {
        self.spaces(snap)
            .into_iter()
            .filter(|sp| sp.id.machine == machine)
            .collect()
    }
    /// Machines that have at least one space (a terminal
    /// to land on), sidebar hierarchy order. Empty
    /// machines stay reachable via Alt+Shift+1..9 / m.
    pub(crate) fn machines_with_spaces(&self, snap: &hc::Snapshot) -> Vec<String> {
        let spaces = self.spaces(snap);
        machine_nodes(snap)
            .into_iter()
            .map(|n| n.id)
            .filter(|id| spaces.iter().any(|sp| &sp.id.machine == id))
            .collect()
    }
    /// `s` / space.next|prev (refs #452 follow-up):
    /// cycle spaces within the current machine only,
    /// wrap. Machine change is its own chord/action.
    pub(crate) fn cycle_space(&mut self, snap: &hc::Snapshot, forward: bool) -> Option<SpaceId> {
        let machine = self.current_machine(snap);
        let spaces = self.spaces_in_machine(snap, &machine);
        if spaces.len() < 2 {
            return None;
        }
        let cur = self
            .shown_space(snap)
            .and_then(|id| spaces.iter().position(|sp| sp.id == id));
        let idx = match (cur, forward) {
            (Some(i), true) => (i + 1) % spaces.len(),
            (Some(i), false) => (i + spaces.len() - 1) % spaces.len(),
            (None, _) => 0,
        };
        let id = spaces[idx].id.clone();
        self.select_space(snap, &id)
    }
    /// machine.next|prev (refs #452 follow-up): cycle
    /// machines with spaces in hierarchy order, wrap,
    /// land on that machine's first space.
    pub(crate) fn cycle_machine_direction(
        &mut self,
        snap: &hc::Snapshot,
        forward: bool,
    ) -> Option<SpaceId> {
        let machines = self.machines_with_spaces(snap);
        if machines.len() < 2 {
            return None;
        }
        let cur_machine = self.current_machine(snap);
        let cur = machines.iter().position(|m| m == &cur_machine);
        let idx = match (cur, forward) {
            (Some(i), true) => (i + 1) % machines.len(),
            (Some(i), false) => (i + machines.len() - 1) % machines.len(),
            (None, _) => 0,
        };
        let first = self.spaces_in_machine(snap, &machines[idx]).first()?.id.clone();
        self.select_space(snap, &first)
    }
    /// Esc in the sidebar (#151): clear machine focus
    /// (unfold all machines) and the active space, never
    /// quit. Returns true if either was set.
    pub(crate) fn clear_sidebar_filter(&mut self) -> bool {
        let had_filter = self.machine_focus || self.active_space.is_some();
        if self.machine_focus {
            self.folded_machines.clear();
        }
        self.machine_focus = false;
        self.active_space = None;
        had_filter
    }
    /// Terminal indices shown in the sidebar, in
    /// hierarchy order (machine -> space -> pane, refs
    /// #349; folded machines/spaces contribute none).
    pub(crate) fn visible_terminals(&self, snap: &hc::Snapshot) -> Vec<usize> {
        self.visible_terminals_fold(snap, true)
    }
    /// As `visible_terminals`; `respect_fold` false lists
    /// folded machines'/spaces' terminals too (accordion
    /// j/k crosses into a folded space and unfolds it,
    /// refs #311 C; nearest-neighbour stepping).
    pub(crate) fn visible_terminals_fold(&self, snap: &hc::Snapshot, respect_fold: bool) -> Vec<usize> {
        let mut out = Vec::new();
        for sp in self.spaces(snap) {
            if respect_fold && (self.is_machine_folded(&sp.id.machine) || self.is_folded(&sp.id)) {
                continue;
            }
            if sp.groups.is_empty() {
                out.extend(
                    snap.terminals
                        .iter()
                        .enumerate()
                        .filter(|(_, t)| terminal_space_id(snap, t) == sp.id)
                        .map(|(i, _)| i),
                );
            } else {
                // Repo space (refs #553): j/k follows the
                // sidebar — group order, folded groups
                // skipped when folds are respected.
                for group in &sp.groups {
                    if respect_fold && self.is_group_folded(&sp.id, &group.key) {
                        continue;
                    }
                    out.extend(
                        snap.terminals
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| {
                                terminal_space_id(snap, t) == sp.id
                                    && terminal_git(snap, t).is_some_and(|git| {
                                        git.worktree_root == group.key
                                    })
                            })
                            .map(|(i, _)| i),
                    );
                }
            }
        }
        out
    }
    /// j/k over the visible terminal list: folded
    /// machines/spaces are skipped in manual mode; in
    /// accordion mode selection may cross into a folded
    /// space, which then unfolds while the others fold
    /// (refs #311). A selection inside a folded
    /// machine/space moves to the nearest visible
    /// neighbour in hierarchy order, never jumps to top.
    pub(crate) fn select_visible(&mut self, snap: &hc::Snapshot, forward: bool) {
        self.sidebar_scroll = None;
        let accordion = self.space_fold == config::SpaceFold::Accordion;
        let visible = self.visible_terminals_fold(snap, !accordion);
        if visible.is_empty() {
            return;
        }
        let pos = visible.iter().position(|&i| i == self.selected);
        self.selected = match (pos, forward) {
            (Some(p), true) => visible[(p + 1).min(visible.len() - 1)],
            (Some(p), false) => visible[p.saturating_sub(1)],
            (None, _) => {
                let full = self.visible_terminals_fold(snap, false);
                match full.iter().position(|&i| i == self.selected) {
                    Some(here) => {
                        let pick = if forward {
                            full[here..]
                                .iter()
                                .find(|i| visible.contains(i))
                        } else {
                            full[..=here]
                                .iter()
                                .rev()
                                .find(|i| visible.contains(i))
                        };
                        pick.copied().unwrap_or(self.selected)
                    }
                    None => visible[0],
                }
            }
        };
        if accordion {
            if let Some(id) = snap
                .terminals
                .get(self.selected)
                .map(|t| terminal_space_id(snap, t))
            {
                self.folded_spaces.remove(&id);
                self.folded_machines.remove(&id.machine);
                self.accordion_apply(snap, &id);
            }
        }
    }
    /// One-line machine detail for the sidebar/status
    /// (#71): state, how many terminals it owns, and
    /// honest provenance when hc did not list it.
    pub(crate) fn machine_detail(&self, snap: &hc::Snapshot) -> Option<String> {
        let node = self.selected_machine_node(snap)?;
        let state = match node.state {
            MachineState::Connected => "connected",
            MachineState::Unreachable => "unreachable",
            MachineState::Local => "local",
            MachineState::Unknown => "unknown",
        };
        let provenance = if node.entry.is_none() && node.local {
            " \u{00b7} not in machine.list"
        } else if node.entry.is_none() {
            " \u{00b7} from terminals, not in machine.list"
        } else {
            ""
        };
        Some(format!(
            "{state} \u{00b7} {} terminal{}{provenance}",
            node.terminals,
            if node.terminals == 1 { "" } else { "s" }
        ))
    }
    /// #104: keep the live input buffer owned by the selected terminal.
    /// Called at the top of every event-loop iteration (and again before
    /// drawing, after a snapshot refresh may have moved the selection),
    /// so every selection path -- keyboard, mouse click, refresh,
    /// new/split terminal, tab switch -- is covered: when the selected
    /// terminal changed, stash the current draft under its owner and load
    /// the newly selected terminal's draft (empty if none). A draft typed
    /// for one terminal can therefore never be shown for, or submitted
    /// to, another; switching back restores it with its cursor.
    pub(crate) fn sync_input_draft(&mut self, snap: &hc::Snapshot) {
        let current = self.selected_address(snap);
        if current == self.input_owner {
            return;
        }
        if let Some(owner) = self.input_owner.take() {
            let draft = std::mem::take(&mut self.input);
            self.input_drafts.insert(owner, (draft, self.input_cursor));
        }
        match current
            .as_ref()
            .and_then(|address| self.input_drafts.remove(address))
        {
            Some((draft, cursor)) => {
                self.input = draft;
                self.input_cursor = cursor;
            }
            None => {
                self.input.clear();
                self.input_cursor = 0;
            }
        }
        self.clamp_cursor();
        self.input_owner = current;
    }

    /// Take the stack default from cfg at startup
    /// (refs #427/#645): stack is persisted per tab, so
    /// the default applies only to main (and, via
    /// `new_tab`, new tabs); a restored tab keeps its
    /// saved stacked/split view. Config reload updates
    /// only the default for new tabs (see
    /// ReloadConfig), never a live tab's flag.
    pub(crate) fn apply_stack_cfg(&mut self, cfg: &config::Config) {
        self.stack_default = cfg.stack_default;
        for tab in &mut self.tabs {
            if is_main_anchor(tab) {
                tab.stack = cfg.stack_default;
            }
        }
        if let Some(tab) = self.tabs.get(self.active_tab) {
            self.stack = tab.stack;
        }
    }
    /// Record the active tab's last in-tree focus
    /// (refs #630). Cheap no-op unless selection is
    /// inside the tree and changed; called per frame
    /// and on save, so focus is captured before
    /// selection ever leaves the tree.
    pub(crate) fn note_tree_focus(&mut self, snap: &hc::Snapshot) {
        let Some(addr) = self.selected_address(snap) else { return };
        if self.split.as_ref().is_some_and(|t| t.contains(&addr)) {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if tab.tree_focus.as_deref() != Some(&addr) {
                    tab.tree_focus = Some(addr);
                }
            }
        }
    }
    /// Remembered in-tree selection for a layout tab
    /// (refs #639 F3): tree_focus, else the saved
    /// selection when it is in the tree, else the
    /// first leaf. Never an outside-tree pane.
    fn layout_saved_selection(tab: &TabState, tree: &PaneTree) -> String {
        [tab.tree_focus.clone(), tab.selected_address.clone()]
            .into_iter()
            .flatten()
            .find(|a| tree.contains(a))
            .unwrap_or_else(|| tree.terminals()[0].clone())
    }
    pub(crate) fn save_tab(&mut self, snap: &hc::Snapshot) {
        self.note_tree_focus(snap);
        // Space stack is a view-only overlay (refs
        // #644): saving its return tab keeps the return
        // pane, never the expanded member, so a switch /
        // close / persist while stacked cannot write the
        // overlay into the tab (or its persisted layout).
        let addr = match &self.space_stack {
            Some(st) if st.return_tab == self.active_tab => {
                st.return_address
                    .clone()
                    .or_else(|| self.selected_address(snap))
            }
            _ => self.selected_address(snap),
        };
        let main = is_main_tab(self, self.active_tab);
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            // A pinned tab keeps its pane address even
            // while unavailable (selected_address is None
            // then — no typing target, not no identity).
            // A flagged/ordinary layout tab never saves
            // an outside-tree selection (refs #639 F3):
            // stranded selection would corrupt the tab
            // on the next load/persist, so keep its
            // remembered in-tree focus instead. Main
            // follows selection and is exempt.
            tab.selected_address = match &tab.pin {
                Some(pin) => Some(pin.address.clone()),
                None if !main && self.split.is_some() => {
                    let tree = self.split.as_ref().unwrap();
                    match &addr {
                        Some(a) if tree.contains(a) => Some(a.clone()),
                        _ => Some(Self::layout_saved_selection(tab, tree)),
                    }
                }
                None => addr,
            };
            tab.input = self.input.clone();
            tab.input_cursor = self.input_cursor;
        tab.input_drafts = self.input_drafts.clone();
        tab.input_owner = self.input_owner.clone();
            tab.split = self.split.clone();
            tab.stack = self.stack;
            tab.stack_restore = self.stack_restore.clone();
            tab.float = self.float.clone();
            tab.focus_pane = self.focus_pane;
        }
    }
    pub(crate) fn load_tab(&mut self, snap: &hc::Snapshot) {
        let mut tab = self.tabs[self.active_tab].clone();
        self.input = tab.input.clone();
        self.input_cursor = tab.input_cursor;
        self.input_drafts = tab.input_drafts.clone();
        self.input_owner = tab.input_owner.clone();
        self.split = tab.split.clone();
        self.stack = tab.stack;
        self.stack_restore = tab.stack_restore.clone();
        self.float = tab.float.clone();
        self.focus_pane = tab.focus_pane;
        // Layout-tab load repair (refs #639 F3): a
        // flagged/ordinary layout tab lands in-tree —
        // saved selection, else tree_focus, else the
        // first live leaf — and a stranded saved
        // selection is repaired in place so the next
        // persist writes the in-tree pane. Main follows
        // selection (exempt); pin tabs land on their
        // pinned pane. No live leaf: keep the in-tree
        // unavailable slot, never an outside pane.
        if let Some(pin) = &tab.pin {
            tab.selected_address = Some(pin.address.clone());
            self.tabs[self.active_tab].selected_address =
                tab.selected_address.clone();
        } else if !is_main_tab(self, self.active_tab) {
            if let Some(tree) = &tab.split {
                let live = |a: &str| {
                    snap.terminals.iter().any(|t| t.address == a)
                };
                let candidates = [
                    tab.selected_address.clone(),
                    tab.tree_focus.clone(),
                ];
                let target = candidates
                    .iter()
                    .flatten()
                    .find(|a| tree.contains(a) && live(a))
                    .cloned()
                    .or_else(|| {
                        tree.terminals().into_iter().find(|a| live(a))
                    })
                    .or_else(|| {
                        candidates
                            .iter()
                            .flatten()
                            .find(|a| tree.contains(a))
                            .cloned()
                    })
                    .unwrap_or_else(|| tree.terminals()[0].clone());
                if live(&target) {
                    tab.tree_focus = Some(target.clone());
                }
                tab.selected_address = Some(target);
                self.tabs[self.active_tab].selected_address =
                    tab.selected_address.clone();
                self.tabs[self.active_tab].tree_focus =
                    tab.tree_focus.clone();
            }
        }
        if let Some(addr) = &tab.selected_address {
            if let Some(i) = snap.terminals.iter().position(|t| &t.address == addr) {
                self.selected = i;
            }
        }
        self.clamp(snap.terminals.len());
        self.pin_fallback_address = if self.pin_unavailable(snap).is_some() {
            snap.terminals.get(self.selected).map(|t| t.address.clone())
        } else {
            None
        };
    }
    /// Switch to tab `idx` (click / Alt+1..9 /
    /// prefix+1..9 / PinTab chrome / mod `tab.select`).
    /// False if out of range, or already active with
    /// nothing to restore (refs #639). A space stack
    /// exits here uniformly (refs #644): pressing any
    /// tab — the active one included — leaves the
    /// overlay, restoring the return tab + pane first
    /// so the tab left behind saves its return pane;
    /// an out-of-range press fails and keeps the stack.
    pub(crate) fn switch_tab(&mut self, idx: usize, snap: &hc::Snapshot) -> bool {
        self.tab_restore_notice = None;
        if idx >= self.tabs.len() {
            return false;
        }
        let exited = exit_space_stack(self, snap);
        if idx == self.active_tab {
            if let Some(msg) = exited {
                self.tab_restore_notice = Some(msg);
                return true;
            }
            return self.restore_active_tab(snap);
        }
        self.save_tab(snap);
        self.active_tab = idx;
        self.load_tab(snap);
        self.sidebar_scroll = None;
        true
    }
    /// Active-tab restore (refs #639): clicking the
    /// active tab (or its Alt+number) while selection
    /// sits outside its split tree brings the layout
    /// back — selection returns to the tab's remembered
    /// in-tree pane (`tree_focus`, else its saved
    /// selection, else the first live tree pane),
    /// focus lands in the pane in COMMAND, zoom exits
    /// so the whole layout shows. Selection already
    /// inside the tree is a no-op (selection and focus
    /// untouched). Main follows selection by design
    /// and never restores; a single-pane pin tab
    /// restores to its pinned pane; a plain single-pane
    /// tab has no tree identity and is unchanged.
    /// True only when selection actually moved back.
    fn restore_active_tab(&mut self, snap: &hc::Snapshot) -> bool {
        if is_main_tab(self, self.active_tab) {
            return false;
        }
        // Raw selected pane, not `selected_address`:
        // an unavailable pin makes that None even when
        // the view sits on a live tree pane.
        let current = snap
            .terminals
            .get(self.selected)
            .map(|t| t.address.clone());
        let tab = self.tabs[self.active_tab].clone();
        let live = |addr: &str| {
            snap.terminals.iter().any(|t| t.address == addr)
        };
        let (target, count) = match &self.split {
            Some(tree) => {
                if current.as_ref().is_some_and(|a| tree.contains(a)) {
                    return false;
                }
                let target = [tab.tree_focus.clone(), tab.selected_address.clone()]
                    .into_iter()
                    .flatten()
                    .find(|a| tree.contains(a) && live(a))
                    .or_else(|| {
                        tree.terminals().into_iter().find(|a| live(a))
                    });
                (target, tree.pane_count())
            }
            None => match &tab.pin {
                Some(pin)
                    if current.as_deref() != Some(pin.address.as_str())
                        && live(&pin.address) =>
                {
                    (Some(pin.address.clone()), 1)
                }
                _ => return false,
            },
        };
        let Some(target) = target else {
            return false;
        };
        let Some(i) = snap
            .terminals
            .iter()
            .position(|t| t.address == target)
        else {
            return false;
        };
        self.selected = i;
        self.sidebar_scroll = None;
        self.zoom = None;
        self.land_command(snap);
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.selected_address = Some(target);
        }
        let number = tab_number(self, self.active_tab)
            .map(|n| format!("tab {n} "))
            .unwrap_or_default();
        self.tab_restore_notice = Some(if count > 1 {
            format!(
                "{number}{}\u{b7}{count}p \u{2014} layout restored",
                tab.name
            )
        } else {
            format!("{number}{} \u{2014} restored", tab.name)
        });
        true
    }
    /// Status text naming a tab switch: the restore
    /// notice when the active tab's layout came back
    /// (refs #639), else the plain tab label.
    pub(crate) fn tab_switch_label(&mut self) -> String {
        self.tab_restore_notice
            .take()
            .unwrap_or_else(|| self.tab_label())
    }
    /// Tab that owns `target` (refs #630): a layout tree
    /// containing it wins (the active tab's live tree is
    /// `self.split`), then a pin for it, then an inactive
    /// non-main single-pane tab showing it. `None` = no
    /// tab owns it yet.
    fn split_home_tab(&self, target: &str) -> Option<usize> {
        if self.split.as_ref().is_some_and(|t| t.contains(target)) {
            return Some(self.active_tab);
        }
        if let Some(i) = self.tabs.iter().enumerate().position(|(i, t)| {
            i != self.active_tab
                && t.split.as_ref().is_some_and(|tr| tr.contains(target))
        }) {
            return Some(i);
        }
        if let Some(i) = self.tabs.iter().position(|t| {
            t.pin.as_ref().is_some_and(|p| p.address == target)
        }) {
            return Some(i);
        }
        (0..self.tabs.len()).find(|&i| {
            i != self.active_tab
                && self.tabs[i].pin.is_none()
                && self.tabs[i].name != "main"
                && self.tabs[i].split.is_none()
                && self.tabs[i].selected_address.as_deref() == Some(target)
        })
    }
    /// Effective (tree, stack) a split of `target` lands
    /// in (refs #630): its owning tab's tree/stack, or a
    /// fresh leaf when unowned (active single splits in
    /// place; an active tree it is outside of stays
    /// untouched and the pane gets its own tab). Stack
    /// view is kept when either side is stacked.
    /// Legacy whole-tab stack shape (stack flag + plain
    /// split tree, pre-#723 persisted/session state)
    /// migrates to a root Stack node before any split
    /// geometry/placement, so visible panes — not tiny
    /// raw column leaves — decide refusal (refs #723).
    pub(crate) fn normalize_legacy_stack(&mut self, target: &str) {
        if self.stack {
            let (tree, restore, stack) = migrate_stack_tree(
                self.split.take(), true, Some(target),
                self.stack_restore.take());
            self.split = tree;
            self.stack_restore = restore;
            self.stack = stack;
        }
    }
    pub(crate) fn split_landing(&self, target: &str) -> (PaneTree, bool) {
        let (tree, stacked) = match self.split_home_tab(target) {
            Some(i) if i == self.active_tab => (
                self.split
                    .clone()
                    .unwrap_or_else(|| PaneTree::leaf(target)),
                self.stack,
            ),
            Some(i) => (
                self.tabs[i]
                    .split
                    .clone()
                    .unwrap_or_else(|| PaneTree::leaf(target)),
                self.stack || self.tabs[i].stack,
            ),
            None => (PaneTree::leaf(target), self.stack),
        };
        let (tree, _, _) = migrate_stack_tree(
            Some(tree), stacked, Some(target), None);
        (tree.unwrap_or_else(|| PaneTree::leaf(target)), stacked)
    }
    /// Split follows the visible pane (refs #630):
    /// make `target`'s tab active before splitting it —
    /// switch to the tab that owns it, or give an
    /// unowned pane outside the active tree its own tab
    /// named for the pane (`t92`, label `t92·2p` after
    /// the split). The tab left behind keeps its tree
    /// exactly; its selection points back into that
    /// tree so clicking back restores the layout
    /// instead of the alone view. Nothing is hidden
    /// or evicted. Caller checks `split_refusal`
    /// first, so a refused split moves nothing.
    pub(crate) fn prepare_split(&mut self, snap: &hc::Snapshot, target: &str) {
        let keep_stack = self.stack;
        let prev = self.active_tab;
        // Click-back focus: the tab's remembered
        // in-tree pane (refs #630), first pane only
        // when none was ever recorded.
        let prev_tree_first = self.split.as_ref().filter(|t| !t.contains(target)).map(|t| {
            self.tabs[prev]
                .tree_focus
                .clone()
                .filter(|a| t.contains(a))
                .unwrap_or_else(|| t.terminals()[0].clone())
        });
        match self.split_home_tab(target) {
            Some(i) if i == prev => {}
            Some(i) => {
                self.switch_tab(i, snap);
                self.stack = keep_stack || self.stack;
                if let Some(first) = prev_tree_first {
                    if let Some(tab) = self.tabs.get_mut(prev) {
                        tab.selected_address = Some(first);
                    }
                }
            }
            None if self.split.is_some() => {
                self.save_tab(snap);
                if let Some(first) = prev_tree_first {
                    if let Some(tab) = self.tabs.get_mut(prev) {
                        tab.selected_address = Some(first);
                    }
                }
                let mut tab = TabState::new(pane_short_id(target));
                tab.selected_address = Some(target.to_string());
                tab.stack = keep_stack;
                tab.focus_pane = FocusPane::Pane;
                self.tabs.push(tab);
                self.input_drafts.clear();
                self.input_owner = None;
                self.active_tab = self.tabs.len() - 1;
                self.input.clear();
                self.input_cursor = 0;
                self.split = None;
                self.stack = keep_stack;
                self.focus_pane = FocusPane::Pane;
                self.reorder_tabs();
            }
            None => {}
        }
        self.normalize_legacy_stack(target);
        if let Some(i) = snap.terminals.iter().position(|t| t.address == target) {
            self.selected = i;
        }
        self.zoom = None;
    }
    pub(crate) fn cycle_tab(&mut self, forward: bool, snap: &hc::Snapshot) -> bool {
        if self.tabs.len() < 2 {
            return false;
        }
        let n = self.tabs.len();
        let idx = if forward {
            (self.active_tab + 1) % n
        } else {
            (self.active_tab + n - 1) % n
        };
        self.switch_tab(idx, snap)
    }
    /// Open a new tab (menu/mod `tab.new`, or prefix+c
    /// with stack off, after its terminal spawned) and
    /// make it active with a clean input/split. The new
    /// tab starts at the stack default (refs #427). A
    /// space stack exits first (refs #644), restoring
    /// its return tab + pane so that tab saves exactly
    /// where the overlay was entered from. (prefix+c
    /// while space-stacked joins the stack instead and
    /// never reaches here.)
    pub(crate) fn new_tab(&mut self, name: &str, snap: &hc::Snapshot) {
        exit_space_stack(self, snap);
        self.save_tab(snap);
        // Per-space `stack_default` (refs #787): a new tab
        // created while focused in a local space takes
        // that space's `.herdr/config.json` override;
        // restored/persisted tabs keep their saved flag
        // and the global setting remains the fallback.
        let stack_default = snap
            .terminals
            .get(self.selected)
            .map(|t| terminal_space_id(snap, t))
            .filter(|id| id.machine == "local")
            .and_then(|id| id.dir)
            .and_then(|dir| {
                crate::space_config::stack_default_for_dir(&dir)
            })
            .unwrap_or(self.stack_default);
        let mut tab = TabState::new(name);
        tab.stack = stack_default;
        self.tabs.push(tab);
        // A fresh tab starts with no drafts (#104); the previous tab's
        // drafts were stashed by `save_tab` above.
        self.input_drafts.clear();
        self.input_owner = None;
        self.active_tab = self.tabs.len() - 1;
        self.input.clear();
        self.input_cursor = 0;
        self.split = None;
        self.stack = stack_default;
        self.stack_restore = None;
        self.focus_pane = FocusPane::Pane;
        self.reorder_tabs();
    }
    /// Close the active tab (prefix+x with no split,
    /// menu remove-only, unpin). The main anchor is
    /// unremovable and the last tab stays (refs #640):
    /// returns false so the caller can say so honestly.
    /// A flagged/pinned tab named "main" closes as
    /// before — only the anchor is guarded. A space
    /// stack leaves with the tab (refs #644) — the
    /// landing neighbour stands, no return restore
    /// into a closed tab; a refused close keeps it.
    pub(crate) fn close_tab(&mut self, snap: &hc::Snapshot) -> bool {
        self.close_tab_at(self.active_tab, snap)
    }
    /// Close tab `idx` (tab \u{00d7} / menu, refs #643 F5).
    /// Closing an inactive tab is index-preserving:
    /// the active tab, selection, focus, split, and
    /// input stay exactly where they were — only the
    /// active index shifts when a tab before it goes.
    /// Closing the active tab lands on the neighbour
    /// as before. The main anchor is unremovable and
    /// the last tab stays (refs #640).
    pub(crate) fn close_tab_at(&mut self, idx: usize, snap: &hc::Snapshot) -> bool {
        if self.tabs.len() < 2
            || self.tabs.get(idx).map_or(true, is_main_anchor)
        {
            return false;
        }
        if idx == self.active_tab {
            leave_space_stack(self);
            self.tabs.remove(idx);
            self.active_tab = self.active_tab.min(self.tabs.len() - 1);
            self.reorder_tabs();
            self.load_tab(snap);
        } else {
            // Save stack-aware first (return pane),
            // then the stack leaves with the close
            // (refs #644); place/selection stand
            // (refs #643).
            self.save_tab(snap);
            leave_space_stack(self);
            self.tabs.remove(idx);
            if idx < self.active_tab {
                self.active_tab -= 1;
            }
            self.reorder_tabs();
        }
        true
    }
    /// Tab that owns pane `addr` for an addressed mod
    /// action (refs #641): a layout tree containing it
    /// wins (active tree first, then inactive, the
    /// split-follows order of #630), then its pin tab,
    /// then a single-pane tab showing it. `None` = no
    /// tab owns it; the caller refuses honestly instead
    /// of acting on the active tab by accident.
    pub(crate) fn owning_tab(&self, snap: &hc::Snapshot, addr: &str) -> Option<usize> {
        if self.split.as_ref().is_some_and(|t| t.contains(addr)) {
            return Some(self.active_tab);
        }
        if let Some(i) = self.tabs.iter().enumerate().position(|(i, t)| {
            i != self.active_tab
                && t.split.as_ref().is_some_and(|tr| tr.contains(addr))
        }) {
            return Some(i);
        }
        if self.float.as_ref().is_some_and(|f| f.address == addr) {
            return Some(self.active_tab);
        }
        if let Some(i) = self.tabs.iter().enumerate().position(|(i, t)| {
            i != self.active_tab
                && t.float.as_ref().is_some_and(|f| f.address == addr)
        }) {
            return Some(i);
        }
        if let Some(i) = self.tabs.iter().position(|t| {
            t.pin.as_ref().is_some_and(|p| {
                p.address == addr
                    && snap
                        .terminals
                        .iter()
                        .find(|e| e.address == addr)
                        .is_none_or(|e| self.pin_matches(snap, p, e))
            })
        }) {
            return Some(i);
        }
        if self.split.is_none()
            && self.selected_address(snap).as_deref() == Some(addr)
        {
            return Some(self.active_tab);
        }
        self.tabs.iter().position(|t| {
            t.pin.is_none()
                && t.split.is_none()
                && t.selected_address.as_deref() == Some(addr)
        })
    }
    /// Remove tab `idx` view-only (refs #641): panes
    /// keep running, main and the last tab stay, an
    /// inactive removal never moves the active tab or
    /// the selection. Err names why nothing closed.
    pub(crate) fn remove_tab_view(
        &mut self,
        snap: &hc::Snapshot,
        idx: usize,
    ) -> Result<String, String> {
        if idx >= self.tabs.len() {
            return Err("no such tab \u{2014} nothing closed".into());
        }
        if is_main_tab(self, idx) {
            return Err("main tab stays \u{2014} nothing closed".into());
        }
        if self.tabs.len() < 2 {
            return Err("last tab stays \u{2014} nothing closed".into());
        }
        let name = self.tabs[idx].name.clone();
        if idx == self.active_tab {
            self.tabs.remove(idx);
            self.active_tab = idx.min(self.tabs.len() - 1);
            self.reorder_tabs();
            self.load_tab(snap);
        } else {
            self.tabs.remove(idx);
            if idx < self.active_tab {
                self.active_tab -= 1;
            }
            self.reorder_tabs();
        }
        Ok(format!(
            "tab closed (view only, terminal keeps running): {name}"
        ))
    }
    /// Mod `pane.close` by id (refs #641): close only
    /// the addressed pane's view — remove it from its
    /// owning layout tree, or remove its single-pane
    /// (pin/ordinary) tab. Never the active tab's
    /// panes, never a kill (`terminal.kill` kills);
    /// no owning tab, main's only pane, and an
    /// unavailable slot refuse honestly.
    pub(crate) fn mod_close_pane(
        &mut self,
        snap: &hc::Snapshot,
        addr: &str,
    ) -> Result<String, String> {
        if snap.terminals.iter().any(|t| {
            t.address == addr && t.status.as_deref() == Some("unavailable")
        }) {
            return Err(format!(
                "pane {addr} unavailable \u{2014} nothing closed by mod (prefix+x removes its slot)"
            ));
        }
        let Some(owner) = self.owning_tab(snap, addr) else {
            return Err(format!(
                "no tab owns pane {addr} \u{2014} nothing closed"
            ));
        };
        let tree = if owner == self.active_tab {
            self.split.clone()
        } else {
            self.tabs[owner].split.clone()
        };
        if let Some(mut tree) = tree.filter(|t| t.contains(addr)) {
            let name = self.tabs[owner].name.clone();
            let neighbor = tree.remove(addr);
            let collapsed = match tree {
                PaneTree::Leaf(_) => None,
                tree => Some(tree),
            };
            if owner == self.active_tab {
                self.split = collapsed;
                self.sync_stack_flag();
                if let Some(tab) = self.tabs.get_mut(owner) {
                    tab.split = self.split.clone();
                    if tab.tree_focus.as_deref() == Some(addr) {
                        tab.tree_focus = neighbor.clone();
                    }
                    if tab.selected_address.as_deref() == Some(addr) {
                        tab.selected_address = neighbor.clone();
                    }
                }
                if self.selected_address(snap).as_deref() == Some(addr) {
                    if let Some(n) = &neighbor {
                        if let Some(i) =
                            snap.terminals.iter().position(|t| &t.address == n)
                        {
                            self.selected = i;
                        }
                    }
                    self.focus_pane = FocusPane::Pane;
                }
            } else if let Some(tab) = self.tabs.get_mut(owner) {
                tab.split = collapsed;
                tab.sync_stack_flag();
                if tab.tree_focus.as_deref() == Some(addr) {
                    tab.tree_focus = neighbor.clone();
                }
                if tab.selected_address.as_deref() == Some(addr) {
                    tab.selected_address = neighbor;
                }
            }
            if owner == self.active_tab
                && self.float.as_ref().is_some_and(|f| f.address == addr)
            {
                self.float = None;
            }
            if let Some(tab) = self.tabs.get_mut(owner) {
                if tab.float.as_ref().is_some_and(|f| f.address == addr) {
                    tab.float = None;
                }
            }
            return Ok(format!(
                "pane closed (view only, terminal keeps running): {addr} removed from {name}"
            ));
        }
        // Floating pane (refs #667) not in the tree:
        // close only the float view, tab/tree stay.
        let floated = if owner == self.active_tab {
            self.float.as_ref().is_some_and(|f| f.address == addr)
        } else {
            self.tabs[owner]
                .float
                .as_ref()
                .is_some_and(|f| f.address == addr)
        };
        if floated {
            let name = self.tabs[owner].name.clone();
            if owner == self.active_tab {
                self.float = None;
            }
            if let Some(tab) = self.tabs.get_mut(owner) {
                tab.float = None;
            }
            return Ok(format!(
                "pane closed (view only, terminal keeps running): {addr} float removed from {name}"
            ));
        }
        if is_main_tab(self, owner) {
            return Err(format!(
                "pane {addr} is the main tab's only pane \u{2014} main stays, nothing closed"
            ));
        }
        self.remove_tab_view(snap, owner)
    }
    /// Mod `tab.close` by id (refs #641): the id
    /// addresses a pane (synthesized tab ids are
    /// terminal ids); close that pane's owning tab
    /// view-only, or refuse. The active tab is never
    /// closed by accident.
    pub(crate) fn mod_close_tab(
        &mut self,
        snap: &hc::Snapshot,
        addr: &str,
    ) -> Result<String, String> {
        let Some(owner) = self.owning_tab(snap, addr) else {
            return Err(format!(
                "no tab owns pane {addr} \u{2014} nothing closed"
            ));
        };
        self.remove_tab_view(snap, owner)
    }
    /// Mod `tab.select` by id (refs #641): switch to
    /// the addressed pane's owning tab and select it
    /// there; an unowned pane lands on main (main
    /// follows selection), never stranded on the tab
    /// that happened to be active.
    pub(crate) fn mod_tab_select(
        &mut self,
        snap: &hc::Snapshot,
        term_idx: usize,
    ) -> Result<String, String> {
        let Some(term) = snap.terminals.get(term_idx) else {
            return Err("no such pane".into());
        };
        let addr = term.address.clone();
        let label = term.label.clone();
        let owner = self
            .owning_tab(snap, &addr)
            .or_else(|| (0..self.tabs.len()).find(|&i| is_main_tab(self, i)));
        match owner {
            Some(i) => {
                if i != self.active_tab {
                    self.switch_tab(i, snap);
                }
            }
            None => {
                // Only pin tabs: leaving the pin creates
                // main, the same landing as a sidebar pick.
                self.selected = term_idx;
                self.force_leave_pin_tab(snap);
            }
        }
        self.selected = term_idx;
        self.land_command(snap);
        Ok(format!(
            "tab: {label} ({})",
            self.tabs[self.active_tab].name
        ))
    }
    /// Mod `space.select` by id (refs #641): the same
    /// landing as the index route — force-leave a pin
    /// tab, zoom exits, focus lands in the pane in
    /// COMMAND. False when the space has no selectable
    /// terminal.
    /// Resolve a mod `space.select` id (refs #641):
    /// exact `machine/name`, name, identity (exact
    /// dir/repo), or `machine/identity` first; else a
    /// unique folder basename (`beta` or `local/beta`,
    /// the id mod `spaces()` synthesizes) — the space
    /// display name is a fish label (`/t/r/beta`), so
    /// the folder form must match too. An ambiguous
    /// basename refuses instead of guessing.
    pub(crate) fn resolve_mod_space(
        spaces: &[SpaceId],
        id: &str,
    ) -> Result<SpaceId, String> {
        if let Some(s) = spaces.iter().find(|s| {
            s.key() == id
                || s.name == id
                || s.identity() == id
                || format!("{}/{}", s.machine, s.identity()) == id
        }) {
            return Ok(s.clone());
        }
        let base = |s: &SpaceId| {
            s.identity()
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_string()
        };
        let matches: Vec<&SpaceId> = spaces
            .iter()
            .filter(|s| {
                base(s) == id
                    || format!("{}/{}", s.machine, base(s)) == id
            })
            .collect();
        match matches.as_slice() {
            [only] => Ok((*only).clone()),
            [] => Err(format!("unknown space {id:?}")),
            many => Err(format!(
                "space {id:?} is ambiguous ({} spaces) \u{2014} use the exact dir",
                many.len()
            )),
        }
    }
    pub(crate) fn mod_space_select(&mut self, snap: &hc::Snapshot, id: &SpaceId) -> bool {
        if self.select_space(snap, id).is_none() {
            return false;
        }
        // Landed mod space switch leaves a space
        // stack (refs #644).
        leave_space_stack(self);
        self.force_leave_pin_tab(snap);
        self.zoom = None;
        self.land_command(snap);
        true
    }
    /// Mod `terminal.pin` (refs #641): pin/unpin the
    /// addressed pane only — never the active pin.
    /// Pinning does not switch tabs; unpinning an
    /// inactive pin leaves the active tab and
    /// selection alone; unpinning the active pin
    /// lands on the next tab with that pane selected.
    pub(crate) fn mod_set_pinned(
        &mut self,
        snap: &hc::Snapshot,
        term_idx: usize,
        pinned: bool,
    ) -> Result<String, String> {
        let Some(term) = snap.terminals.get(term_idx) else {
            return Err("no such pane".into());
        };
        if term.address.is_empty() {
            return Err("pane has no address".into());
        }
        if hc::is_pending_address(&term.address) {
            return Err(
                "shell still starting \u{2014} pin it once it is ready".into(),
            );
        }
        let existing = self.tabs.iter().position(|tab| {
            tab.pin
                .as_ref()
                .is_some_and(|p| self.pin_matches(snap, p, term))
        });
        match (pinned, existing) {
            (true, Some(_)) => Ok(
                "terminal.pin: already pinned (local pin approx)".into(),
            ),
            (false, None) => Ok(
                "terminal.pin: already unpinned (local pin approx)".into(),
            ),
            (true, None) => {
                let pin = pin_of(snap, term);
                let label = pin_label(&pin);
                self.tabs.push(TabState::pinned(pin));
                self.reorder_tabs();
                Ok(format!("pinned {label} (local pin approx)"))
            }
            (false, Some(i)) => {
                let label = self.tabs[i].name.clone();
                if self.tabs.len() < 2 {
                    self.tabs[0].pin = None;
                    self.tabs[0].name = "main".into();
                } else {
                    let was_active = i == self.active_tab;
                    self.remove_tab_view(snap, i)?;
                    if was_active {
                        self.selected = term_idx;
                        self.land_command(snap);
                    }
                }
                Ok(format!(
                    "unpinned {label} (terminal still running, local pin approx)"
                ))
            }
        }
    }
    /// All pinned tabs, in tab order (for persistence).
    /// All pinned tabs, in tab order (for persistence).
    pub(crate) fn pinned_tabs(&self) -> Vec<config::PinnedTab> {
        self.tabs.iter().filter_map(|t| t.pin.clone()).collect()
    }
    /// Persisted tabs/layouts (refs #497 slice 3):
    /// every non-main tab, name/focus/stack/tree/pin,
    /// plus `active` on the last active tab (refs
    /// #645; main active = no row marked, restart
    /// lands main). Main stays anchored, follows
    /// sidebar, and takes `stack_default` at startup.
    pub(crate) fn layout_tabs(&mut self, snap: &hc::Snapshot) -> Vec<config::LayoutTab> {
        self.save_tab(snap);
        self.tabs.iter().enumerate()
            .filter(|(_, t)| !is_main_anchor(t))
            .map(|(i, t)| {
                // Persisted selection is in-tree for
                // layout tabs, the pin for pin tabs
                // (refs #639 F3); plain tabs unchanged.
                let selected = match (&t.pin, &t.split) {
                    (Some(pin), _) => Some(pin.address.clone()),
                    (None, Some(tree)) => Some(
                        t.selected_address
                            .clone()
                            .filter(|a| tree.contains(a))
                            .unwrap_or_else(|| {
                                Self::layout_saved_selection(t, tree)
                            }),
                    ),
                    (None, None) => t.selected_address.clone(),
                };
                // Each Stack's active pane persists
                // (refs #723); the focused stack's active
                // is the selected pane.
                let split = t.split.as_ref().map(|tr| {
                    let mut tr = tr.clone();
                    if let Some(a) = &selected {
                        tr.set_stack_active(a);
                    }
                    tr.to_json()
                });
                config::LayoutTab {
                    name: t.name.clone(),
                    selected,
                    stack: Some(t.stack),
                    split,
                    restore: t
                        .stack_restore
                        .as_ref()
                        .map(|tr| tr.to_json()),
                    pin: t.pin.clone(),
                    flagged: t.flagged,
                    active: i == self.active_tab,
                }
            })
            .collect()
    }
    /// Restore persisted tabs (refs #645): stack is
    /// per tab (legacy row without it takes
    /// `stack_default`), restart lands the last active
    /// tab (`active` row, else main), duplicate
    /// pins/flagged layouts dedupe first-wins, a second
    /// ordinary `main`, a pin+flagged hybrid, and an
    /// empty-address pin are rejected honestly
    /// (`restore_notices`, never silent), and pins only
    /// in `pinned_tabs` merge in instead of being
    /// ignored when `layout_tabs` is non-empty.
    pub(crate) fn restore_layout_tabs(&mut self, cfg: &config::Config) {
        if cfg.layout_tabs.is_empty() {
            self.restore_pins(cfg);
            return;
        }
        // First `active` row claims the landing tab,
        // even when that row is rejected/deduped (then
        // main, or the kept duplicate) — a later active
        // row never silently takes its place.
        let mut active_claimed = false;
        let mut active_idx: Option<usize> = None;
        for lt in &cfg.layout_tabs {
            let claim = lt.active && !active_claimed;
            if lt.active && active_claimed {
                self.restore_notices.push(format!(
                    "tab restore: {} also marked active; first active tab wins",
                    lt.name));
            }
            active_claimed |= lt.active;
            if lt.pin.is_some() && lt.flagged {
                self.restore_notices.push(format!(
                    "tab restore: {} is both pin and flagged; skipped",
                    lt.name));
                continue;
            }
            if let Some(pin) = &lt.pin {
                if pin.address.trim().is_empty() {
                    self.restore_notices.push(format!(
                        "tab restore: {} pin has no address; skipped",
                        lt.name));
                    continue;
                }
                if let Some(i) = self.tabs.iter().position(|t| {
                    t.pin.as_ref().is_some_and(|p| {
                        p.machine == pin.machine
                            && p.address == pin.address
                    })
                }) {
                    self.restore_notices.push(format!(
                        "tab restore: duplicate pin {} skipped",
                        pin_label(pin)));
                    if claim {
                        active_idx = Some(i);
                    }
                    continue;
                }
            } else if !lt.flagged && lt.name == "main" {
                self.restore_notices.push(
                    "tab restore: second ordinary main tab skipped (main anchor stays)"
                        .into());
                continue;
            }
            // Stack-node migration (refs #723): legacy
            // stacked flag + split tree -> root Stack
            // with the old tree kept for unstack.
            let (split, stack_restore, stack) = migrate_stack_tree(
                lt.split.as_ref().and_then(PaneTree::from_json),
                lt.stack.unwrap_or(cfg.stack_default),
                lt.selected.as_deref(),
                lt.restore.as_ref().and_then(PaneTree::from_json),
            );
            if lt.flagged {
                let dup = self.tabs.iter().position(|t| {
                    t.flagged && t.stack == stack && match (&t.split, &split) {
                        (Some(a), Some(b)) => a == b,
                        (None, None) => {
                            t.selected_address.is_some()
                                && t.selected_address == lt.selected
                        }
                        _ => false,
                    }
                });
                if let Some(i) = dup {
                    self.restore_notices.push(format!(
                        "tab restore: duplicate flagged layout {} skipped",
                        lt.name));
                    if claim {
                        active_idx = Some(i);
                    }
                    continue;
                }
            }
            let mut tab = match &lt.pin {
                Some(pin) => TabState::pinned(pin.clone()),
                None => TabState::new(&lt.name),
            };
            tab.name = lt.name.clone();
            tab.selected_address = lt.selected.clone();
            tab.stack = stack;
            tab.split = split;
            tab.stack_restore = stack_restore;
            tab.flagged = lt.flagged;
            // Persisted stranded selection repaired on
            // load (refs #639 F3): pin rows land on the
            // pin, layout rows in-tree (first leaf;
            // load_tab then falls to the first live
            // leaf).
            if let Some(pin) = &tab.pin {
                tab.selected_address = Some(pin.address.clone());
            } else if let Some(tree) = &tab.split {
                if !tab
                    .selected_address
                    .as_ref()
                    .is_some_and(|a| tree.contains(a))
                {
                    tab.selected_address =
                        Some(tree.terminals()[0].clone());
                }
            }
            if claim {
                active_idx = Some(self.tabs.len());
            }
            self.tabs.push(tab);
        }
        // `pinned_tabs` fallback merged, not ignored
        // (refs #645): the normal overlap (persist
        // writes both files) dedupes silently; a pin
        // missing from layout_tabs is recovered and
        // named. It has no saved stack, so it takes
        // the default like a legacy row.
        for pin in &cfg.pinned_tabs {
            if pin.address.trim().is_empty() {
                self.restore_notices.push(format!(
                    "tab restore: pinned_tabs entry {} has no address; skipped",
                    pin.name));
                continue;
            }
            if self.tabs.iter().any(|t| {
                t.pin.as_ref().is_some_and(|p| {
                    p.machine == pin.machine
                        && p.address == pin.address
                })
            }) {
                continue;
            }
            let mut tab = TabState::pinned(pin.clone());
            tab.stack = cfg.stack_default;
            self.tabs.push(tab);
            self.restore_notices.push(format!(
                "tab restore: pin {} recovered from pinned_tabs",
                pin_label(pin)));
        }
        if !self.tabs.iter().any(is_main_anchor) {
            self.tabs.push(TabState::new("main"));
            self.restore_notices.push(
                "tab restore: main anchor restored".into());
        }
        self.active_tab = active_idx.unwrap_or_else(|| {
            self.tabs.iter().position(is_main_anchor).unwrap_or(0)
        });
        self.reorder_tabs();
        // Live view mirrors the landing tab; the caller
        // then syncs unavailable slots + load_tab(snap)
        // to resolve the selected pane index.
        if let Some(tab) = self.tabs.get(self.active_tab) {
            self.split = tab.split.clone();
            self.stack = tab.stack;
            self.stack_restore = tab.stack_restore.clone();
            self.focus_pane = tab.focus_pane;
        }
    }
    /// Panes a tab references: split leaves, else
    /// pin/selected address. Once per layout.
    pub(crate) fn tab_panes(tab: &TabState) -> Vec<String> {
        let mut out: Vec<String> = match &tab.split {
            Some(tree) => tree.terminals(),
            None => tab.pin.as_ref().map(|p| p.address.clone())
                .or_else(|| tab.selected_address.clone())
                .into_iter().collect(),
        };
        out.dedup();
        out
    }
    /// Close plan (refs #497): (dies, survives) —
    /// unshared panes die, shared with another layout
    /// survive. Main tab never closes.
    pub(crate) fn close_plan(&self, idx: usize) -> Option<(Vec<String>, Vec<String>)> {
        let tab = self.tabs.get(idx)?;
        if is_main_anchor(tab) {
            return None;
        }
        let (mut dies, mut survives) = (Vec::new(), Vec::new());
        for addr in Self::tab_panes(tab) {
            let shared = self.tabs.iter().enumerate()
                .any(|(i, t)| i != idx && Self::tab_panes(t).contains(&addr));
            if shared { survives.push(addr) } else { dies.push(addr) }
        }
        Some((dies, survives))
    }
    /// Previous-else-next alive neighbour of `target`
    /// in `order` (refs #629, Shawn pick A: previous
    /// remaining pane, next only when no previous).
    fn neighbor_in_order(
        order: &[String],
        target: &str,
        alive: &dyn Fn(&str) -> bool,
    ) -> Option<String> {
        let pos = order.iter().position(|a| a == target)?;
        order[..pos]
            .iter()
            .rev()
            .find(|a| alive(a))
            .or_else(|| order[pos + 1..].iter().find(|a| alive(a)))
            .cloned()
    }
    /// Panes a refresh proves dead (refs #629): live
    /// before and after, absent after, and their machine
    /// still answers (local, or listed connected) — a
    /// pane absent because its machine went offline is
    /// not proven dead and keeps its unavailable slot.
    /// Synthesized unavailable slots and starting
    /// placeholders are never "gone" here.
    pub(crate) fn refresh_gone_panes(
        before: &hc::Snapshot,
        after: &hc::Snapshot,
    ) -> Vec<String> {
        if !before.live || !after.live {
            return Vec::new();
        }
        let nodes = machine_nodes(after);
        before
            .terminals
            .iter()
            .filter(|t| {
                t.status.as_deref() != Some("unavailable")
                    && !hc::is_pending_address(&t.address)
                    && !after.terminals.iter().any(|x| x.address == t.address)
            })
            .filter(|t| {
                let machine = terminal_machine_id(before, t);
                machine == "local"
                    || nodes.iter().any(|n| {
                        n.id == machine
                            && n.entry.is_some()
                            && matches!(
                                n.state,
                                MachineState::Connected | MachineState::Local
                            )
                    })
            })
            .map(|t| t.address.clone())
            .collect()
    }
    /// Close-pane fallback (refs #629, pick A), shared
    /// by pane `×`/menu kill, demo kill, unavailable
    /// slot removal, and refresh-proven external death:
    /// dead leaves leave the ACTIVE tab's tree (count
    /// drops, no ghost title there; other layouts keep
    /// their unavailable slot, pin tabs untouched).
    /// Closing a non-focused pane never moves focus.
    /// Closing the focused pane lands on the previous
    /// remaining pane in the same tab, else the next,
    /// else the previous/next pane in the same space —
    /// never the global-index successor in another
    /// space while panes remain here. Only an emptied
    /// non-main tab falls back to the previous tab, and
    /// no panes at all to the sidebar. Landing is
    /// COMMAND so typing never leaks into the neighbour.
    pub(crate) fn reconcile_gone_panes(
        &mut self,
        before: &hc::Snapshot,
        after: &hc::Snapshot,
        gone: &[String],
        selected_before: Option<&str>,
    ) -> bool {
        if gone.is_empty() {
            return false;
        }
        // Pin tab unchanged: a gone pinned pane stays an
        // honest unavailable pin, never a fallback jump.
        if self.tabs.get(self.active_tab).is_some_and(|t| t.pin.is_some()) {
            return false;
        }
        let alive = |addr: &str| {
            after.terminals.iter().any(|t| {
                t.address == addr
                    && t.status.as_deref() != Some("unavailable")
            })
        };
        let selected_before = selected_before.map(str::to_string);
        let tree_order = self
            .split
            .as_ref()
            .map(|t| t.terminals())
            .unwrap_or_default();
        let gone_leaves: Vec<String> = tree_order
            .iter()
            .filter(|a| gone.contains(a))
            .cloned()
            .collect();
        let selected_gone = selected_before
            .as_ref()
            .is_some_and(|a| gone.contains(a));
        if gone_leaves.is_empty() && !selected_gone {
            // Non-focused death outside the tree: keep
            // focus on the same pane across the refresh.
            if let Some(addr) = &selected_before {
                if let Some(i) =
                    after.terminals.iter().position(|t| &t.address == addr)
                {
                    self.selected = i;
                }
            }
            return false;
        }
        // Remove dead leaves from the active tree only.
        if let Some(tree) = &mut self.split {
            for addr in &gone_leaves {
                tree.remove(addr);
            }
            if tree.pane_count() <= 1 {
                self.split = None;
            }
        }
        self.sync_stack_flag();
        if !selected_gone {
            if let Some(addr) = &selected_before {
                if let Some(i) =
                    after.terminals.iter().position(|t| &t.address == addr)
                {
                    self.selected = i;
                }
            }
            self.clamp(after.terminals.len());
            return true;
        }
        let target = selected_before.clone().unwrap_or_default();
        // Same tab first, then same space, then (only
        // when nothing remains here) any remaining pane.
        let space_order: Vec<String> = before
            .terminals
            .iter()
            .find(|t| t.address == target)
            .map(|sel| {
                let space = terminal_space_id(before, sel);
                before
                    .terminals
                    .iter()
                    .filter(|t| terminal_space_id(before, t) == space)
                    .map(|t| t.address.clone())
                    .collect()
            })
            .unwrap_or_default();
        let global_order: Vec<String> = before
            .terminals
            .iter()
            .map(|t| t.address.clone())
            .collect();
        let tree_emptied =
            !tree_order.is_empty() && self.split.is_none()
                && tree_order.iter().all(|a| !alive(a));
        // Same tab first. An emptied tab falls back to
        // the previous tab before any same-space pane
        // outside the tab (below); no-tree views use
        // the same-space neighbour directly.
        let neighbor = Self::neighbor_in_order(&tree_order, &target, &alive);
        if let Some(addr) = neighbor {
            if let Some(i) =
                after.terminals.iter().position(|t| t.address == addr)
            {
                self.selected = i;
                self.sidebar_scroll = None;
                if let Some(t) = after.terminals.get(i) {
                    self.active_space =
                        Some(terminal_space_id(after, t));
                }
                if self.focus_pane == FocusPane::Pane {
                    self.enter_command(after);
                }
            }
            return true;
        }
        // Emptied non-main tab: previous tab, honestly.
        if tree_emptied
            && self.tabs.len() > 1
            && !is_main_tab(self, self.active_tab)
            && self.space_stack.is_none()
            && !after.terminals.is_empty()
        {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.selected_address = None;
            }
            self.active_tab = if self.active_tab > 0 {
                self.active_tab - 1
            } else {
                1
            };
            self.load_tab(after);
            // Land inside that tab's tree when it has one.
            if let Some(tree) = self.split.clone() {
                let cur = after
                    .terminals
                    .get(self.selected)
                    .map(|t| t.address.clone());
                if !cur.is_some_and(|a| tree.contains(&a)) {
                    if let Some(first) =
                        tree.terminals().into_iter().find(|a| alive(a))
                    {
                        if let Some(i) = after
                            .terminals
                            .iter()
                            .position(|t| t.address == first)
                        {
                            self.selected = i;
                        }
                    }
                }
            }
            self.sidebar_scroll = None;
            if self.focus_pane == FocusPane::Pane {
                self.enter_command(after);
            }
            return true;
        }
        if let Some(addr) =
            Self::neighbor_in_order(&space_order, &target, &alive)
                .or_else(|| {
                    Self::neighbor_in_order(&global_order, &target, &alive)
                })
        {
            if let Some(i) =
                after.terminals.iter().position(|t| t.address == addr)
            {
                self.selected = i;
                self.sidebar_scroll = None;
                if let Some(t) = after.terminals.get(i) {
                    self.active_space =
                        Some(terminal_space_id(after, t));
                }
                if self.focus_pane == FocusPane::Pane {
                    self.enter_command(after);
                }
            }
            return true;
        }
        self.clamp(after.terminals.len());
        true
    }
    /// Is this entry unavailable for close routes
    /// (refs #638)? Either a synthesized slot (pane
    /// already gone, status `unavailable`) or a live
    /// terminal whose attach was refused. Both have
    /// no typing route out (`exit` does nothing), so
    /// row `×` / menu / prefix+x close that pane
    /// only and never fall through to closing a tab.
    pub(crate) fn entry_unavailable(&self, t: &hc::Entry) -> bool {
        t.status.as_deref() == Some("unavailable")
            || self.attach_unavailable.as_deref() == Some(t.address.as_str())
    }
    /// Selected pane is unavailable (refs #638).
    pub(crate) fn selected_unavailable(&self, snap: &hc::Snapshot) -> bool {
        snap.terminals
            .get(self.selected)
            .is_some_and(|t| self.entry_unavailable(t))
    }
    /// Remove `addr` from every layout (refs #638):
    /// all tab trees (active mirror included) and
    /// stale selected addresses. Explicit removal
    /// only — pin tabs included (refs #754 follow-up:
    /// their trees hold real dead slots); auto-prune
    /// never calls this and never touches pin tabs.
    pub(crate) fn remove_pane_from_every_layout(&mut self, addr: &str) {
        for tab in &mut self.tabs {
            Self::remove_from_tab(tab, addr);
        }
        if let Some(tree) = &mut self.split {
            tree.remove(addr);
            if tree.pane_count() <= 1 {
                self.split = None;
            }
        }
        if let Some(restore) = &self.stack_restore {
            self.stack_restore = restore.without(addr)
                .filter(|t| t.pane_count() >= 2);
        }
        if self.float.as_ref().is_some_and(|f| f.address == addr) {
            self.float = None;
        }
        self.sync_stack_flag();
    }
    /// Remove one address from a tab: split
    /// tree, unstack-restore tree (a dead leaf left
    /// there would resurrect on unstack, refs #754),
    /// saved selection/focus, and float.
    fn remove_from_tab(tab: &mut TabState, addr: &str) {
        // A lone unavailable pin stays (refs #754):
        // unpin/close-tab is its removal, not slot
        // removal. Dead leaves in a pin tab's tree
        // are removable like any layout's.
        let lone_pin = tab.split.is_none()
            && tab.pin.as_ref()
                .is_some_and(|pin| pin.address == addr);
        if let Some(tree) = &mut tab.split {
            tree.remove(addr);
            if tree.pane_count() <= 1 {
                // The single survivor becomes the tab's
                // saved pane (never an empty-looking tab
                // whose live pane only the sidebar knows).
                let survivor = tree.terminals().into_iter().next();
                tab.split = None;
                if tab.selected_address.as_deref() == Some(addr)
                    || tab.selected_address.is_none()
                {
                    tab.selected_address = survivor;
                }
            }
        }
        if let Some(restore) = &tab.stack_restore {
            tab.stack_restore = restore.without(addr)
                .filter(|t| t.pane_count() >= 2);
        }
        tab.sync_stack_flag();
        if !lone_pin
            && tab.selected_address.as_deref() == Some(addr)
        {
            tab.selected_address = None;
        }
        if tab.tree_focus.as_deref() == Some(addr) {
            tab.tree_focus = None;
        }
        if tab.float.as_ref().is_some_and(|f| f.address == addr) {
            tab.float = None;
        }
    }
    /// Is `addr` provably dead (refs #754)? The
    /// snapshot is live, no live entry carries the
    /// address (a synthesized unavailable slot is not
    /// live), and its machine still answers — local,
    /// or listed connected — the same proof standard
    /// as `refresh_gone_panes`. A pane absent because
    /// its machine is offline/unlisted is not proven
    /// dead and keeps its honest slot. Pending
    /// placeholders are never dead.
    pub(crate) fn provably_dead(snap: &hc::Snapshot, addr: &str) -> bool {
        if !snap.live || addr.trim().is_empty()
            || hc::is_pending_address(addr) {
            return false;
        }
        if snap.terminals.iter().any(|t| {
            t.address == addr
                && t.status.as_deref() != Some("unavailable")
        }) {
            return false;
        }
        let machine = match addr.split_once('/') {
            Some((prefix, rest))
                if !prefix.is_empty() && !rest.is_empty() =>
            {
                if crate::space::is_local_machine_name(prefix) {
                    return true;
                }
                // Resolve the address prefix the way
                // `terminal_machine_id` resolves a
                // record: listed machine key / label /
                // first label word, else the raw name.
                let mut id = prefix.to_string();
                for m in &snap.machines {
                    let key = Self::machine_key(m);
                    if prefix == key || prefix == m.label
                        || Some(prefix) == m.label.split_whitespace().next()
                    {
                        id = if key.is_empty() {
                            m.label.clone()
                        } else {
                            key
                        };
                        break;
                    }
                }
                id
            }
            _ => return true, // bare address = local, hc answering
        };
        machine_nodes(snap).iter().any(|n| {
            n.id == machine
                && n.entry.is_some()
                && matches!(
                    n.state,
                    MachineState::Connected | MachineState::Local
                )
        })
    }
    /// Auto-prune provably-dead leaves (refs #754,
    /// pick A): main + ordinary (auto-created) tabs
    /// only — flagged layouts and pins keep their
    /// honest unavailable slot, never silently
    /// deleted. Runs at startup and on refresh, so
    /// startup-dead leaves (never seen live
    /// in-session) stop re-synthesizing forever and
    /// the persisted `layout_tabs` writes clean.
    /// An ordinary tab emptied by the prune is
    /// removed (main anchor stays); selection lands
    /// on the previous remaining live pane. Returns
    /// the pruned addresses for the status line.
    pub(crate) fn prune_dead_slots(
        &mut self,
        snap: &mut hc::Snapshot,
    ) -> Vec<String> {
        if !snap.live {
            return Vec::new();
        }
        let prunable = |tab: &TabState| tab.pin.is_none() && !tab.flagged;
        let mut candidates: Vec<String> = Vec::new();
        let push = |addr: &str, out: &mut Vec<String>| {
            if !out.iter().any(|a| a == addr) {
                out.push(addr.to_string());
            }
        };
        for tab in self.tabs.iter().filter(|t| prunable(t)) {
            if let Some(tree) = &tab.split {
                for addr in tree.terminals() {
                    push(&addr, &mut candidates);
                }
            }
            if let Some(tree) = &tab.stack_restore {
                for addr in tree.terminals() {
                    push(&addr, &mut candidates);
                }
            }
            if let Some(addr) = &tab.selected_address {
                push(addr, &mut candidates);
            }
            if let Some(addr) = &tab.tree_focus {
                push(addr, &mut candidates);
            }
            if let Some(float) = &tab.float {
                push(&float.address.clone(), &mut candidates);
            }
        }
        let active_prunable = self.tabs.get(self.active_tab)
            .is_some_and(|t| prunable(t));
        if active_prunable {
            if let Some(tree) = &self.split {
                for addr in tree.terminals() {
                    push(&addr, &mut candidates);
                }
            }
            if let Some(tree) = &self.stack_restore {
                for addr in tree.terminals() {
                    push(&addr, &mut candidates);
                }
            }
            if let Some(float) = &self.float {
                push(&float.address.clone(), &mut candidates);
            }
        }
        let dead: Vec<String> = candidates.into_iter()
            .filter(|addr| Self::provably_dead(snap, addr))
            .collect();
        if dead.is_empty() {
            return Vec::new();
        }
        let selected_before = snap.terminals.get(self.selected)
            .map(|t| t.address.clone());
        let selected_pos = self.selected;
        // Ordinary tabs this prune empties (split and
        // saved selection both gone) are removed
        // below; main stays anchored.
        let mut emptied: Vec<usize> = Vec::new();
        for (idx, tab) in self.tabs.iter_mut().enumerate() {
            if !prunable(tab) {
                continue;
            }
            let had = dead.iter().any(|addr| {
                tab.split.as_ref().is_some_and(|t| t.contains(addr))
                    || tab.selected_address.as_deref() == Some(addr)
            });
            for addr in &dead {
                Self::remove_from_tab(tab, addr);
            }
            if had && !is_main_anchor(tab)
                && tab.split.is_none()
                && tab.selected_address.is_none()
            {
                emptied.push(idx);
            }
        }
        if active_prunable {
            for addr in &dead {
                if let Some(tree) = &mut self.split {
                    tree.remove(addr);
                    if tree.pane_count() <= 1 {
                        self.split = None;
                    }
                }
                if let Some(restore) = &self.stack_restore {
                    self.stack_restore = restore.without(addr)
                        .filter(|t| t.pane_count() >= 2);
                }
                if self.float.as_ref()
                    .is_some_and(|f| &f.address == addr)
                {
                    self.float = None;
                }
            }
            self.sync_stack_flag();
        }
        // Slot entries for pruned addresses leave the
        // snapshot unless a flagged layout still
        // references them (its slot stays honest).
        let flagged_refs: Vec<String> = self.tabs.iter()
            .filter(|t| t.flagged && t.pin.is_none())
            .flat_map(|t| {
                let mut refs = t.split.as_ref()
                    .map(|tree| tree.terminals())
                    .unwrap_or_default();
                if t.split.is_none() {
                    if let Some(addr) = &t.selected_address {
                        refs.push(addr.clone());
                    }
                }
                refs
            })
            .collect();
        snap.terminals.retain(|t| {
            !(t.status.as_deref() == Some("unavailable")
                && dead.contains(&t.address)
                && !flagged_refs.contains(&t.address))
        });
        // Selection repair: same pane if it remains,
        // else previous remaining live pane, else next.
        if let Some(addr) = &selected_before {
            if let Some(i) = snap.terminals.iter()
                .position(|t| &t.address == addr)
            {
                self.selected = i;
            } else {
                let live = |t: &hc::Entry| {
                    t.status.as_deref() != Some("unavailable")
                };
                let prev = snap.terminals.iter().enumerate()
                    .filter(|(i, t)| *i < selected_pos && live(t))
                    .last().map(|(i, _)| i);
                let next = snap.terminals.iter().enumerate()
                    .find(|(i, t)| *i >= selected_pos && live(t))
                    .map(|(i, _)| i);
                if let Some(i) = prev.or(next) {
                    self.selected = i;
                    if self.focus_pane == FocusPane::Pane {
                        self.enter_command(snap);
                    }
                }
            }
        }
        self.clamp(snap.terminals.len());
        // Drop emptied ordinary tabs (never while a
        // space stack overlay holds a return tab).
        if self.space_stack.is_none() && self.tabs.len() > 1 {
            let mut active_removed = false;
            for &idx in emptied.iter().rev() {
                if self.tabs.len() <= 1 {
                    break;
                }
                self.tabs.remove(idx);
                if idx < self.active_tab {
                    self.active_tab -= 1;
                } else if idx == self.active_tab {
                    active_removed = true;
                    self.active_tab = idx.saturating_sub(1)
                        .min(self.tabs.len() - 1);
                }
            }
            if active_removed {
                self.load_tab(snap);
            }
        }
        dead
    }
    /// Visible unavailable slots (refs #754): dead
    /// leaves in every layout — pin tabs included,
    /// their trees hold real dead slots — plus a
    /// dead saved pane in a non-pin tab. A lone
    /// unavailable pin (no tree) stays: unpin/close
    /// is its removal. This is the `?N` in the
    /// menu's remove-all row.
    pub(crate) fn unavailable_slot_addresses(
        &self,
        snap: &hc::Snapshot,
    ) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let consider = |addr: &str, out: &mut Vec<String>| {
            if !addr.trim().is_empty()
                && !hc::is_pending_address(addr)
                && !snap.terminals.iter().any(|t| {
                    t.address == addr
                        && t.status.as_deref() != Some("unavailable")
                })
                && !out.iter().any(|a| a == addr)
            {
                out.push(addr.to_string());
            }
        };
        for tab in &self.tabs {
            if let Some(tree) = &tab.split {
                for addr in tree.terminals() {
                    consider(&addr, &mut out);
                }
            } else if tab.pin.is_none() {
                if let Some(addr) = &tab.selected_address {
                    consider(addr, &mut out);
                }
            }
        }
        if self.tabs.get(self.active_tab).is_some() {
            if let Some(tree) = &self.split {
                for addr in tree.terminals() {
                    consider(&addr, &mut out);
                }
            }
        }
        out
    }
    /// One-click remove-all unavailable (refs #754,
    /// pick B + pin-tab follow-up): every slot leaves
    /// every layout (flagged and pin tabs included)
    /// in one explicit action; kills nothing, a lone
    /// unavailable pin stays. Auto-prune still never
    /// touches pin tabs. Focus follows the per-slot
    /// neighbour rule.
    pub(crate) fn remove_all_unavailable_slots(
        &mut self,
        snap: &mut hc::Snapshot,
    ) -> String {
        let mut addrs = self.unavailable_slot_addresses(snap);
        // Restore-only dead leaves have no visible
        // slot, but unstack would resurrect them;
        // the same explicit action clears them.
        for tab in &self.tabs {
            if let Some(tree) = &tab.stack_restore {
                for addr in tree.terminals() {
                    if !addrs.contains(&addr)
                        && !snap.terminals.iter().any(|t| {
                            t.address == addr
                                && t.status.as_deref()
                                    != Some("unavailable")
                        })
                    {
                        addrs.push(addr);
                    }
                }
            }
        }
        if addrs.is_empty() {
            return "no unavailable slots".into();
        }
        let ordinary_with_slot: Vec<usize> = self.tabs.iter()
            .enumerate()
            .filter(|(_, t)| {
                t.pin.is_none() && !t.flagged && !is_main_anchor(t)
                    && addrs.iter().any(|addr| {
                        t.split.as_ref()
                            .is_some_and(|tree| tree.contains(addr))
                            || t.selected_address.as_deref()
                                == Some(addr)
                    })
            })
            .map(|(i, _)| i)
            .collect();
        let n = addrs.len();
        for addr in &addrs {
            self.close_unavailable_slot(snap, addr);
        }
        // Ordinary tabs emptied by the removal go
        // too (same rule as auto-prune); flagged
        // tabs stay — the name is the user's.
        if self.space_stack.is_none() && self.tabs.len() > 1 {
            let mut active_removed = false;
            for &idx in ordinary_with_slot.iter().rev() {
                if self.tabs.len() <= 1 {
                    break;
                }
                let empty = self.tabs.get(idx).is_some_and(|t| {
                    t.split.is_none() && t.selected_address.is_none()
                });
                if !empty {
                    continue;
                }
                self.tabs.remove(idx);
                if idx < self.active_tab {
                    self.active_tab -= 1;
                } else if idx == self.active_tab {
                    active_removed = true;
                    self.active_tab = idx.saturating_sub(1)
                        .min(self.tabs.len() - 1);
                }
            }
            if active_removed {
                self.load_tab(snap);
            }
        }
        if n == 1 {
            "removed 1 unavailable slot".into()
        } else {
            format!("removed {n} unavailable slots")
        }
    }
    /// Explicit unavailable-slot removal (refs #638):
    /// the slot leaves every layout, the entry leaves
    /// the snapshot, and focus follows the #629
    /// neighbour rule when the slot was selected
    /// (previous remaining pane, same tab/space).
    /// Closing a non-selected slot never moves focus.
    /// Returns the honest status line.
    pub(crate) fn close_unavailable_slot(
        &mut self,
        snap: &mut hc::Snapshot,
        addr: &str,
    ) -> String {
        let before = snap.clone();
        let selected_before = snap
            .terminals
            .get(self.selected)
            .map(|x| x.address.clone());
        // Other layouts first; the active tree stays
        // for reconcile's neighbour rule below.
        for (idx, tab) in self.tabs.iter_mut().enumerate() {
            if idx != self.active_tab {
                Self::remove_from_tab(tab, addr);
            }
        }
        snap.terminals.retain(|x| x.address != addr);
        let reconciled = self.reconcile_gone_panes(
            &before,
            snap,
            std::slice::from_ref(&addr.to_string()),
            selected_before.as_deref(),
        );
        if !reconciled {
            // Non-focused slot outside the tree, or an
            // unavailable pin tab is active: clear the
            // active layout too and keep the selection
            // on the same pane it was on.
            self.remove_pane_from_every_layout(addr);
            if let Some(sel) = &selected_before {
                if sel != addr {
                    if let Some(i) = snap
                        .terminals
                        .iter()
                        .position(|t| &t.address == sel)
                    {
                        self.selected = i;
                    }
                }
            }
            self.clamp(snap.terminals.len());
        } else {
            // Reconcile cleared the active tree; make
            // sure no layout can re-synthesize the slot.
            self.remove_pane_from_every_layout(addr);
        }
        if self.attach_unavailable.as_deref() == Some(addr) {
            self.attach_unavailable = None;
        }
        "unavailable slot removed".into()
    }
    /// Unavailable slots (refs #497/#645): split
    /// leaves whose pane is gone, and a dead
    /// single-pane ordinary/flagged/main tab's saved
    /// pane, get an honest placeholder entry,
    /// remove-only, never respawned/replaced — the
    /// tab lands on its slot, never an arbitrary live
    /// pane under its name. Pin tabs are excluded:
    /// an unavailable pin is already honest and a
    /// synthesized entry would fake it available.
    pub(crate) fn sync_unavailable_slots(&self, snap: &mut hc::Snapshot) {
        // (address, owning tab name): the slot groups
        // under its owning layout in the sidebar,
        // never under a fake main space (refs #754).
        // First owner wins; tab order puts flagged
        // layouts before ordinary/main.
        let mut missing: Vec<(String, String)> = Vec::new();
        for tab in &self.tabs {
            if let Some(tree) = &tab.split {
                for addr in tree.terminals() {
                    if !snap.terminals.iter().any(|t| t.address == addr)
                        && !missing.iter().any(|(a, _)| a == &addr) {
                        missing.push((addr, tab.name.clone()));
                    }
                }
            } else if tab.pin.is_none() {
                if let Some(addr) = &tab.selected_address {
                    if !addr.trim().is_empty()
                        && !hc::is_pending_address(addr)
                        && !snap.terminals.iter().any(|t| &t.address == addr)
                        && !missing.iter().any(|(a, _)| a == addr) {
                        missing.push((addr.clone(), tab.name.clone()));
                    }
                }
            }
        }
        if let Some(tree) = &self.split {
            let owner = self.tabs.get(self.active_tab)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "main".into());
            for addr in tree.terminals() {
                if !snap.terminals.iter().any(|t| t.address == addr)
                    && !missing.iter().any(|(a, _)| a == &addr) {
                    missing.push((addr, owner.clone()));
                }
            }
        }
        for (addr, owner) in missing {
            let mut e = hc::starting_entry(
                &addr, "unavailable", None, None, None, None);
            e.address = addr.clone();
            e.space = Some(owner);
            e.label = format!("{addr} unavailable");
            e.detail = "unavailable".into();
            e.status = Some("unavailable".into());
            e.output = vec![
                "pane unavailable \u{2014} gone, never replaced".into(),
                "prefix+x removes this slot only \u{00b7} \u{2261} menu removes all".into(),
            ];
            snap.terminals.push(e);
        }
    }
    /// Stable tab order: pins + flagged layouts left,
    /// then other tabs, main rightmost; active identity
    /// preserved. Numbers are positions, so
    /// prefix/Alt+digit follows display (left group
    /// first, main last).
    pub(crate) fn reorder_tabs(&mut self) {
        let mut order: Vec<usize> = (0..self.tabs.len()).collect();
        order.sort_by_key(|&i| {
            let t = &self.tabs[i];
            if t.pin.is_some() || t.flagged {
                0
            } else if t.name == "main" {
                2
            } else {
                1
            }
        });
        let new_active = order.iter().position(|&i| i == self.active_tab).unwrap_or(0);
        // A space stack's return tab follows its tab
        // through the reorder (refs #644), never the
        // index it happened to sit at on entry.
        if let Some(st) = &mut self.space_stack {
            if let Some(pos) = order.iter().position(|&i| i == st.return_tab) {
                st.return_tab = pos;
            }
        }
        let old = std::mem::take(&mut self.tabs);
        self.tabs = order.into_iter().map(|i| old[i].clone()).collect();
        self.active_tab = new_active;
    }
    /// Machine-qualified pin match: same
    /// address on two machines must not cross-match.
    pub(crate) fn pin_matches(&self, snap: &hc::Snapshot, pin: &config::PinnedTab, t: &hc::Entry) -> bool {
        t.address == pin.address
            && terminal_space_id(snap, t).machine == pin.machine
    }
    /// Restore persisted pins as tabs before `main`
    /// (slice 2). Active tab stays main (no `active`
    /// row exists in the pins-only legacy state); a pin
    /// whose pane is gone still gets its tab
    /// (unavailable state), never silently dropped.
    /// Duplicates dedupe and an empty-address pin is
    /// rejected honestly (refs #645); a pins-only tab
    /// has no saved stack, so it takes the default.
    pub(crate) fn restore_pins(&mut self, cfg: &config::Config) {
        for pin in &cfg.pinned_tabs {
            if pin.address.trim().is_empty() {
                self.restore_notices.push(format!(
                    "tab restore: pinned_tabs entry {} has no address; skipped",
                    pin.name));
                continue;
            }
            if self.tabs.iter().any(|t| {
                t.pin.as_ref().is_some_and(|p| {
                    p.address == pin.address
                        && p.machine == pin.machine
                })
            }) {
                self.restore_notices.push(format!(
                    "tab restore: duplicate pin {} skipped",
                    pin_label(pin)));
                continue;
            }
            let mut tab = TabState::pinned(pin.clone());
            tab.stack = cfg.stack_default;
            self.tabs.push(tab);
        }
        self.reorder_tabs();
    }
    /// Active tab's pin when its pane is absent from the
    /// snapshot (machine offline / pane gone): the tab
    /// stays, honestly unavailable, and reconnects by
    /// address when the pane returns.
    pub(crate) fn pin_unavailable(&self, snap: &hc::Snapshot) -> Option<config::PinnedTab> {
        let pin = self.tabs.get(self.active_tab)?.pin.clone()?;
        (!snap.terminals.iter().any(|t| self.pin_matches(snap, &pin, t))).then_some(pin)
    }
    /// Leaving a pinned tab by selecting another pane
    /// (sidebar j/k/click, space switch, Alt jump,
    /// needs-you click) lands on that pane's owning
    /// layout/flagged tab — its layout shown, the pane
    /// selected — or on main when no layout owns it, so
    /// the tab highlight follows the pane instead of
    /// staying on the old pin (refs #402, #642). Never
    /// the first non-pin tab: landing an unowned pane on
    /// a flagged layout showed it alone under that tab's
    /// name and rewrote the layout's saved selection.
    /// An unavailable pin stays while merely viewed
    /// (selection is only the fallback index), but
    /// selecting another pane leaves it.
    pub(crate) fn sync_pin_tab_selection(&mut self, snap: &hc::Snapshot) -> bool {
        self.leave_pin_tab(snap, false)
    }
    /// Explicit pick (sidebar terminal/space click,
    /// needs-you jump): leave the pinned tab for the
    /// picked pane even when it is the fallback
    /// selection an unavailable pin was showing.
    pub(crate) fn force_leave_pin_tab(&mut self, snap: &hc::Snapshot) -> bool {
        self.leave_pin_tab(snap, true)
    }
    fn leave_pin_tab(&mut self, snap: &hc::Snapshot, force: bool) -> bool {
        let Some(pin) = self.tabs.get(self.active_tab).and_then(|t| t.pin.clone())
        else {
            return false;
        };
        let Some(sel) = snap.terminals.get(self.selected) else {
            return false;
        };
        let addr = sel.address.clone();
        if self.pin_matches(snap, &pin, sel) {
            self.pin_fallback_address = None;
            return false;
        }
        if self.pin_unavailable(snap).is_some() && !force {
            // Opening/viewing an unavailable pin: the
            // selection index is only a fallback. Stay
            // until the selection actually changes from
            // the baseline seen on landing here; a
            // refresh reordering terminals must not
            // bounce the user off the pin (refresh keeps
            // the fallback address, see refresh_all).
            match &self.pin_fallback_address {
                None => {
                    self.pin_fallback_address = Some(addr);
                    return false;
                }
                Some(base) if *base == addr => return false,
                Some(_) => {}
            }
        }
        let focus = self.focus_pane;
        self.save_tab(snap);
        // Owning tab (refs #642, pick B): the first
        // non-pin tab whose layout tree contains the
        // picked pane — flagged layouts sit left of
        // ordinary ones, so a flagged copy wins over
        // its source tab. No owner: main, which follows
        // selection by design. Another tab's saved
        // selection is never rewritten here; load_tab
        // only repairs a stranded one in-tree (#639),
        // and the picked pane becomes the live
        // selection below (in-tree focus is then
        // remembered by note_tree_focus as usual).
        let target = match self.tabs.iter().enumerate().position(|(i, t)| {
            i != self.active_tab
                && t.pin.is_none()
                && t.split.as_ref().is_some_and(|tr| tr.contains(&addr))
        }) {
            Some(i) => i,
            None => match self.tabs.iter().position(is_main_anchor) {
                Some(i) => i,
                None => {
                    // No main anchor (pin-only restore):
                    // recreate it, anchored right.
                    self.tabs.push(TabState::new("main"));
                    self.reorder_tabs();
                    self.tabs
                        .iter()
                        .position(is_main_anchor)
                        .unwrap_or(self.tabs.len() - 1)
                }
            },
        };
        self.active_tab = target;
        self.load_tab(snap);
        if let Some(i) = snap.terminals.iter().position(|t| t.address == addr) {
            self.selected = i;
        }
        self.focus_pane = focus;
        self.sidebar_scroll = None;
        self.pin_fallback_address = None;
        true
    }
    /// Pin/unpin toggle (prefix+Shift+p / menu).
    /// On a pinned tab: unpin = close the tab (terminal
    /// keeps running; last tab converts back to main).
    /// Else pin the selected pane into a new tab and
    /// switch to it; already-pinned switches to its tab.
    /// A space stack leaves on every landing (refs
    /// #644) — pinning acts on the expanded pane the
    /// user sees, its source tab saves the return pane;
    /// a refused pin keeps the stack.
    pub(crate) fn toggle_pin(&mut self, snap: &hc::Snapshot) -> String {
        if self.tabs[self.active_tab].pin.is_some() {
            let label = self.tabs[self.active_tab].name.clone();
            if self.tabs.len() > 1 {
                self.close_tab(snap);
            } else {
                leave_space_stack(self);
                self.tabs[0].pin = None;
                self.tabs[0].name = "main".into();
            }
            return format!("unpinned {label} (terminal still running)");
        }
        let Some(t) = snap.terminals.get(self.selected) else {
            return "pin: no pane selected".into();
        };
        if t.address.is_empty() {
            return "pin: pane has no address".into();
        }
        if hc::is_pending_address(&t.address) {
            return "pin: shell still starting \u{2014} pin it once it is ready".into();
        }
        if let Some(i) = self.tabs.iter().position(|tab| {
            tab.pin
                .as_ref()
                .is_some_and(|p| self.pin_matches(snap, p, t))
        }) {
            self.switch_tab(i, snap);
            return format!("already pinned \u{2014} {}", self.tabs[i].name);
        }
        let pin = pin_of(snap, t);
        let label = pin_label(&pin);
        self.save_tab(snap);
        // A newly pinned tab is a new tab: it seeds
        // `stack_default` (refs #645), then persists
        // its own flag like every other tab.
        leave_space_stack(self);
        let mut tab = TabState::pinned(pin);
        tab.stack = self.stack_default;
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        self.reorder_tabs();
        self.load_tab(snap);
        self.focus_pane = FocusPane::Pane;
        format!("pinned {label}")
    }
    /// Panes in the active tab's layout (1 = single).
    fn active_pane_count(&self) -> usize {
        self.split.as_ref().map_or(1, |t| t.pane_count())
    }
    /// Honest flag/pin verb for the active tab (refs
    /// #631): menu row, tab flag and pane flag all name
    /// the same target — layout when multi-pane, pane
    /// when single, unflag/unpin on a flagged/pinned tab.
    pub(crate) fn flag_action_label(&self) -> String {
        let count = self.active_pane_count();
        if self.tabs[self.active_tab].flagged {
            format!("unflag layout ({count} panes)")
        } else if count > 1 {
            format!("flag layout ({count} panes)")
        } else if self.tabs[self.active_tab].pin.is_some() {
            "unpin pane".into()
        } else {
            "pin pane as tab".into()
        }
    }
    /// Selected pane inside the active tree: the live
    /// selection when it is in the tree, else the tab's
    /// saved selection, else the first leaf. A selection
    /// outside the tree (main following another pane)
    /// never strands the flagged copy on that pane.
    fn layout_selected_address(&self, snap: &hc::Snapshot) -> Option<String> {
        let tree = self.split.as_ref()?;
        self.selected_address(snap)
            .filter(|a| tree.contains(a))
            .or_else(|| {
                self.tabs[self.active_tab]
                    .selected_address
                    .clone()
                    .filter(|a| tree.contains(a))
            })
            .or_else(|| tree.terminals().into_iter().next())
    }
    /// Name suggestion for the flag prompt: the source
    /// tab's own name when it has one, else the shown
    /// space, else the selected pane's first word.
    /// Prefilled and pre-selected — typing replaces it,
    /// Enter accepts it, Esc flags nothing.
    fn flag_name_suggestion(&self, snap: &hc::Snapshot) -> String {
        let tab = &self.tabs[self.active_tab];
        if !tab.flagged && tab.pin.is_none() && tab.name != "main" && tab.name != "tab" {
            return tab.name.clone();
        }
        if let Some(id) = self.shown_space(snap) {
            if let Some(sp) = self.spaces(snap).into_iter().find(|sp| sp.id == id) {
                if !sp.name.trim().is_empty() {
                    return sp.name;
                }
            }
        }
        snap.terminals
            .get(self.selected)
            .map(|t| {
                terminal_row_text(t, 24)
                    .split_whitespace()
                    .next()
                    .unwrap_or("layout")
                    .to_string()
            })
            .unwrap_or_else(|| "layout".into())
    }
    /// Already-flagged tab with exactly this layout
    /// (same tree + stack mode), if any. Selected pane
    /// is not identity: same layout, different focus
    /// still switches there instead of duplicating.
    fn flagged_same_layout(&self) -> Option<usize> {
        self.tabs.iter().position(|t| {
            t.flagged && t.split == self.split && t.stack == self.stack
        })
    }
    /// Flag/pin toggle (prefix+Shift+p / menu / tab ⚑,
    /// refs #631). Flagged tab: unflag. Multi-pane:
    /// name prompt first, then copy (commit_flag_layout).
    /// Already-flagged same layout: switch, no prompt,
    /// no duplicate. Single pane: pin as before. A
    /// space stack leaves on every landing (refs #644)
    /// instead of refusing: unflag/pin/switch clear it
    /// at their landing, the name prompt keeps it until
    /// commit so Esc cancels back into the stack.
    pub(crate) fn toggle_flag(&mut self, snap: &hc::Snapshot) -> String {
        if self.tabs[self.active_tab].flagged {
            return self.unflag_layout(snap);
        }
        if self.active_pane_count() > 1 {
            if let Some(i) = self.flagged_same_layout() {
                self.switch_tab(i, snap);
                let count = self.active_pane_count();
                return format!(
                    "already flagged \u{2014} {}\u{b7}{count}p",
                    self.tabs[i].name
                );
            }
            if let Some(tree) = &self.split {
                if tree.terminals().iter().any(|a| {
                    a.is_empty() || hc::is_pending_address(a)
                }) {
                    return "flag layout: a pane is still starting \u{2014} flag it once it is ready".into();
                }
            }
            let suggestion = self.flag_name_suggestion(snap);
            self.space_rename = Some(SpaceRename {
                target: RenameTarget::FlagLayout,
                cursor: suggestion.chars().count(),
                text: suggestion,
                selected_all: true,
                fresh: false,
            });
            return format!(
                "{}: type the name, Enter flags, Esc cancels",
                self.flag_action_label()
            );
        }
        self.toggle_pin(snap)
    }
    /// Commit the flag name prompt (refs #631): copy
    /// tree + stack + selected pane into a flagged
    /// numbered tab on the left and switch to it. The
    /// source tab keeps its layout (copy, not move) —
    /// main stays free to follow selection. Empty name
    /// flags nothing.
    pub(crate) fn commit_flag_layout(&mut self, snap: &hc::Snapshot, name: &str) -> String {
        let name = name.trim();
        if name.is_empty() {
            return "flag layout cancelled \u{2014} empty name, nothing flagged".into();
        }
        if !hc::valid_space_name(name) {
            return "flag layout cancelled \u{2014} name too long, nothing flagged".into();
        }
        if self.active_pane_count() < 2 {
            return "flag layout: single pane \u{2014} nothing flagged".into();
        }
        if let Some(i) = self.flagged_same_layout() {
            self.switch_tab(i, snap);
            return format!(
                "already flagged \u{2014} {}\u{b7}{}p",
                self.tabs[i].name,
                self.active_pane_count()
            );
        }
        let count = self.active_pane_count();
        let selected = self.layout_selected_address(snap);
        self.save_tab(snap);
        // Flagging lands on the flagged tab; a space
        // stack leaves here (refs #644), its source tab
        // already saved with the return pane.
        leave_space_stack(self);
        let mut tab = TabState::new(name);
        tab.flagged = true;
        tab.split = self.split.clone();
        tab.stack = self.stack;
        tab.stack_restore = self.stack_restore.clone();
        tab.selected_address = selected;
        tab.focus_pane = self.focus_pane;
        tab.input = self.input.clone();
        tab.input_cursor = self.input_cursor;
        tab.input_drafts = self.input_drafts.clone();
        tab.input_owner = self.input_owner.clone();
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        self.reorder_tabs();
        self.load_tab(snap);
        format!("flagged {name}\u{b7}{count}p")
    }
    /// Unflag (refs #631): remove the flagged tab,
    /// panes keep running, land on main with the same
    /// pane selected. Main is recreated only if some
    /// other path already removed it.
    fn unflag_layout(&mut self, snap: &hc::Snapshot) -> String {
        let idx = self.active_tab;
        let name = self.tabs[idx].name.clone();
        let count = self.active_pane_count();
        let selected = self.layout_selected_address(snap)
            .or_else(|| self.selected_address(snap));
        // Unflagging lands on main; a space stack
        // leaves with the flagged tab (refs #644).
        leave_space_stack(self);
        self.tabs.remove(idx);
        let main = match (0..self.tabs.len()).find(|&i| is_main_tab(self, i)) {
            Some(i) => i,
            None => {
                let mut tab = TabState::new("main");
                tab.selected_address = selected.clone();
                tab.stack = self.stack_default;
                self.tabs.push(tab);
                self.tabs.len() - 1
            }
        };
        self.active_tab = main;
        self.reorder_tabs();
        self.load_tab(snap);
        if let Some(addr) = &selected {
            if let Some(i) = snap.terminals.iter().position(|t| &t.address == addr) {
                self.selected = i;
            }
        }
        format!("unflagged {name}\u{b7}{count}p (panes still running)")
    }
    pub(crate) fn tab_label(&self) -> String {
        // Follows the panes: a split tab names its pane
        // count wherever tabs are named (`main · 4 panes`).
        let count = self.split.as_ref().map_or(1, |t| t.pane_count());
        let panes = if count > 1 {
            format!(" \u{b7} {count} panes")
        } else {
            String::new()
        };
        format!(
            "tab {}/{} {}{}",
            self.active_tab + 1,
            self.tabs.len(),
            self.tabs[self.active_tab].name,
            panes
        )
    }
    /// Pane region is the focused thing. Typing goes
    /// there only in TYPE mode (see `typing`).
    pub(crate) fn focused(&self) -> bool {
        self.focus_pane == FocusPane::Pane
    }
    /// Remembered mode of the selected pane; a pane never
    /// entered for typing is COMMAND.
    fn pane_mode(&self, snap: &hc::Snapshot) -> InputMode {
        snap.terminals
            .get(self.selected)
            .and_then(|t| self.pane_modes.get(&t.address))
            .copied()
            .unwrap_or_default()
    }
    /// Effective mode of the focused thing: locked and a
    /// TYPE pane are TYPE; Sidebar/Mod/pane-COMMAND (and
    /// every overlay, handled by its own modal route) are
    /// COMMAND.
    pub(crate) fn mode(&self, snap: &hc::Snapshot) -> InputMode {
        if self.locked {
            InputMode::Type
        } else if self.focused() {
            self.pane_mode(snap)
        } else {
            InputMode::Command
        }
    }
    /// Plain keys reach the pane program right now.
    pub(crate) fn typing(&self, snap: &hc::Snapshot) -> bool {
        self.focused() && self.mode(snap) == InputMode::Type
    }
    fn set_selected_mode(&mut self, snap: &hc::Snapshot, mode: InputMode) {
        if let Some(t) = snap.terminals.get(self.selected) {
            self.pane_modes.insert(t.address.clone(), mode);
        }
    }
    pub(crate) fn set_pane_mode(&mut self, address: &str, mode: InputMode) {
        self.pane_modes.insert(address.to_string(), mode);
    }
    /// i/Enter/click-in/spawn landing: focus the selected
    /// pane in TYPE. False when there is no pane to type in.
    pub(crate) fn enter_type(&mut self, snap: &hc::Snapshot) -> bool {
        if snap.terminals.is_empty() || self.pin_unavailable(snap).is_some() {
            return false;
        }
        // HANDOVER click/i/Enter is watch-only, never
        // click-to-steal (refs #525).
        if self.pane_mode(snap) == InputMode::Handover {
            self.focus_pane = FocusPane::Pane;
            self.reconcile_zoom();
            return false;
        }
        self.focus_pane = FocusPane::Pane;
        self.set_selected_mode(snap, InputMode::Type);
        self.reconcile_zoom();
        true
    }
    /// Prefix/click-out/navigation/close landing: the
    /// selected pane remembers COMMAND. Focus region is
    /// the caller's (sidebar stays sidebar).
    pub(crate) fn enter_command(&mut self, snap: &hc::Snapshot) {
        // Navigation/prefix/COMMAND actions never erase
        // the agent writer; hand-back is explicit.
        if self.pane_mode(snap) != InputMode::Handover {
            self.set_selected_mode(snap, InputMode::Command);
        }
    }
    pub(crate) fn handover(&self, snap: &hc::Snapshot) -> bool {
        self.pane_mode(snap) == InputMode::Handover
    }
    /// prefix+o toggle. Returns status message.
    pub(crate) fn toggle_handover(&mut self, snap: &hc::Snapshot) -> String {
        if snap.terminals.is_empty() || self.pin_unavailable(snap).is_some() {
            return "HANDOVER: no pane".into();
        }
        self.focus_pane = FocusPane::Pane;
        if self.handover(snap) {
            self.set_selected_mode(snap, InputMode::Type);
            self.reconcile_zoom();
            "TYPE \u{b7} human writer (handed back)".into()
        } else {
            self.set_selected_mode(snap, InputMode::Handover);
            self.reconcile_zoom();
            format!("HANDOVER \u{b7} {} writer \u{b7} watch only", handover_writer_label(self, snap))
        }
    }
    /// Navigation landing in the pane itself, in COMMAND.
    pub(crate) fn land_command(&mut self, snap: &hc::Snapshot) {
        self.focus_pane = FocusPane::Pane;
        self.enter_command(snap);
        self.reconcile_zoom();
    }
    /// Capture the rename return point once (the action
    /// route captures before the editor opens, so the
    /// pre-prefix mode survives; direct routes capture
    /// here).
    pub(crate) fn capture_rename_return(&mut self, snap: &hc::Snapshot) {
        if self.rename_return.is_none() {
            self.rename_return = Some(RenameReturn {
                focus: self.focus_pane,
                selected: self.selected,
                mode: self.mode_before_prefix.unwrap_or_else(|| self.mode(snap)),
            });
        }
    }
    /// Rename commit/cancel: back to the previous focus
    /// thing and mode, never a forced TYPE pane.
    pub(crate) fn restore_rename_return(&mut self, snap: &hc::Snapshot) {
        self.mode_before_prefix = None;
        if let Some(r) = self.rename_return.take() {
            if !snap.terminals.is_empty() {
                self.selected = r.selected.min(snap.terminals.len() - 1);
                self.set_selected_mode(snap, r.mode);
            }
            self.focus_pane = r.focus;
            self.reconcile_zoom();
        }
    }
    /// Zoom shows exactly one surface; focus must never sit
    /// on an invisible one. Tab/Esc focus moves off the
    /// zoomed surface exit zoom instead of focusing a hidden
    /// Sidebar/Mod/Pane. (prefix+hjkl switches the zoomed
    /// split pane in place and never reaches here.)
    fn reconcile_zoom(&mut self) {
        if self.zoom.is_some_and(|z| z != self.focus_pane) {
            self.zoom = None;
        }
    }
    /// Enter: jump straight to the selected terminal's pane.
    pub(crate) fn focus(&mut self, count: usize) -> bool {
        if count == 0 || self.focused() {
            return false;
        }
        self.focus_pane = FocusPane::Pane;
        self.reconcile_zoom();
        true
    }
    /// Esc: back to the sidebar (or the mod pane when the
    /// sidebar is hidden - focus must never sit on an
    /// invisible pane). True if focus changed.
    #[cfg(test)]
    pub(crate) fn unfocus(&mut self) -> bool {
        self.unfocus_to(true, true)
    }
    /// Start Focus = Pane when a terminal exists, Sidebar
    /// when none; start mode COMMAND (refs #525 slice 1).
    #[cfg(test)]
    pub(crate) fn start_focus(&mut self, sidebar_visible: bool, count: usize) {
        self.start_focus_pref(
            sidebar_visible,
            count,
            config::StartFocus::Pane,
            false,
            true,
            config::StartMode::Command,
            None,
        );
    }
    /// Settings start_focus/start_locked/start_mode:
    /// Sidebar start is allowed; locked only ever with
    /// Pane focus; mode starts COMMAND unless start_mode
    /// is type or locked (the pill shows the first-run
    /// hint / unlock sequence).
    pub(crate) fn start_focus_pref(
        &mut self,
        sidebar_visible: bool,
        count: usize,
        pref: config::StartFocus,
        start_locked: bool,
        mod_shown: bool,
        start_mode: config::StartMode,
        selected_address: Option<String>,
    ) {
        if count > 0 && pref == config::StartFocus::Pane {
            self.focus_pane = FocusPane::Pane;
        } else if sidebar_visible {
            self.focus_pane = FocusPane::Sidebar;
        } else if count > 0 {
            self.focus_pane = FocusPane::Pane;
        } else if mod_shown {
            self.focus_pane = FocusPane::Mod;
        } else {
            // Nothing else visible: the (empty) terminal pane.
            self.focus_pane = FocusPane::Pane;
        }
        self.locked = start_locked && self.focus_pane == FocusPane::Pane;
        if self.locked || start_mode == config::StartMode::Type {
            if let Some(address) = selected_address {
                self.set_pane_mode(&address, InputMode::Type);
            }
            self.first_run_hint = false;
        } else {
            self.first_run_hint = true;
        }
    }
    /// #163 spatial focus, dock-aware (#195): h/l across
    /// Sidebar <-> Pane <-> right dock (mirrored for a left
    /// dock), j/k across Pane <-> bottom/top dock. A hidden
    /// or place=none mod is skipped entirely; no region in
    /// that direction = false. `dock` is the effective dock
    /// (narrow fallback already applied by geometry).
    pub(crate) fn focus_spatial(
        &mut self,
        dir: FocusDir,
        sidebar_visible: bool,
        count: usize,
        dock: ModDock,
    ) -> bool {
        use FocusDir::*;
        use FocusPane::*;
        let pane = count > 0;
        let next = match (dock, self.focus_pane, dir) {
            // Right dock: Sidebar | Pane | Mod.
            (ModDock::Right, Pane, Right) => Mod,
            (ModDock::Right, Mod, Left) if pane => Pane,
            (ModDock::Right, Pane, Left) if sidebar_visible => Sidebar,
            (ModDock::Right, Sidebar, Right) if pane => Pane,
            (ModDock::Right, Sidebar, Right) => Mod,
            (ModDock::Right, Mod, Left) if sidebar_visible => Sidebar,
            // Left dock: Sidebar | Mod | Pane.
            (ModDock::Left, Sidebar, Right) => Mod,
            (ModDock::Left, Mod, Right) if pane => Pane,
            (ModDock::Left, Pane, Left) => Mod,
            (ModDock::Left, Mod, Left) if sidebar_visible => Sidebar,
            // Bottom dock: Pane over Mod; sidebar spans both.
            (ModDock::Bottom, Pane, Down) => Mod,
            (ModDock::Bottom, Mod, Up) if pane => Pane,
            (ModDock::Bottom, Sidebar, Right) if pane => Pane,
            (ModDock::Bottom, Sidebar, Right) => Mod,
            (ModDock::Bottom, Pane, Left) if sidebar_visible => Sidebar,
            (ModDock::Bottom, Mod, Left) if sidebar_visible => Sidebar,
            // Top dock: Mod over Pane.
            (ModDock::Top, Pane, Up) => Mod,
            (ModDock::Top, Mod, Down) if pane => Pane,
            (ModDock::Top, Sidebar, Right) if pane => Pane,
            (ModDock::Top, Sidebar, Right) => Mod,
            (ModDock::Top, Pane, Left) if sidebar_visible => Sidebar,
            (ModDock::Top, Mod, Left) if sidebar_visible => Sidebar,
            // Main-place mod fills the main area (layout
            // preset; its pty_pane is the Pane).
            (ModDock::Main, Pane, Left) => Mod,
            (ModDock::Main, Mod, Right) if pane => Pane,
            (ModDock::Main, Sidebar, Right) => Mod,
            (ModDock::Main, Mod, Left) if sidebar_visible => Sidebar,
            // No mod pane: Sidebar <-> Pane only.
            (ModDock::Hidden | ModDock::None, Pane, Left) if sidebar_visible => Sidebar,
            (ModDock::Hidden | ModDock::None, Sidebar, Right) if pane => Pane,
            (cur_dock, cur, _) => {
                let _ = cur_dock;
                cur
            }
        };
        let changed = next != self.focus_pane;
        self.focus_pane = next;
        self.reconcile_zoom();
        changed
    }
    pub(crate) fn unfocus_to(&mut self, sidebar_visible: bool, mod_shown: bool) -> bool {
        let target = if sidebar_visible {
            FocusPane::Sidebar
        } else if mod_shown {
            FocusPane::Mod
        } else {
            FocusPane::Pane
        };
        let was = self.focus_pane != target;
        self.focus_pane = target;
        self.reconcile_zoom();
        was
    }
    /// Tab / Shift-Tab: cycle the visible regions in order
    /// Sidebar -> Mod (only when docked) -> Pane. With no
    /// terminals the Pane is skipped; with the sidebar
    /// hidden it is skipped too (#163: plain Tab cycles in
    /// Sidebar/Mod only; prefix+Tab uses the same cycle).
    #[cfg(test)]
    pub(crate) fn cycle_focus(&mut self, forward: bool, count: usize) {
        self.cycle_focus_sidebar(forward, count, true, true)
    }
    pub(crate) fn cycle_focus_sidebar(
        &mut self,
        forward: bool,
        count: usize,
        sidebar_visible: bool,
        mod_shown: bool,
    ) {
        use FocusPane::*;
        let mut regions: Vec<FocusPane> = Vec::new();
        if sidebar_visible {
            regions.push(Sidebar);
        }
        if mod_shown {
            regions.push(Mod);
        }
        if count > 0 {
            regions.push(Pane);
        }
        if regions.is_empty() {
            return;
        }
        let pos = regions.iter().position(|r| *r == self.focus_pane);
        let next = match pos {
            Some(i) if forward => regions[(i + 1) % regions.len()],
            Some(i) => regions[(i + regions.len() - 1) % regions.len()],
            // Focus sat on a now-hidden region: land on the
            // first visible one instead of staying invisible.
            None => regions[0],
        };
        self.focus_pane = next;
        self.reconcile_zoom();
    }
    fn cursor_byte(&self) -> usize {
        self.input
            .char_indices()
            .nth(self.input_cursor)
            .map(|(i, _)| i)
            .unwrap_or(self.input.len())
    }
    fn clamp_cursor(&mut self) {
        self.input_cursor = self.input_cursor.min(self.input.chars().count());
    }
    pub(crate) fn type_char(&mut self, c: char) {
        if self.focused() {
            self.clamp_cursor();
            let at = self.cursor_byte();
            self.input.insert(at, c);
            self.input_cursor += 1;
        }
    }
    /// Bracketed paste (#84): insert pasted text into the
    /// line buffer as text, never as keys — newlines/tabs
    /// become spaces (no submit, no focus steal), other
    /// control chars are dropped. Only while the pane is
    /// focused; elsewhere the paste is refused so text
    /// cannot land in the wrong context. Returns
    /// (chars inserted, truncated) — capped so a paste
    /// bomb cannot grow the buffer without bound.
    pub(crate) fn paste(&mut self, text: &str) -> (usize, bool) {
        const MAX_PASTE_CHARS: usize = 16_384;
        if !self.focused() {
            return (0, false);
        }
        let mut clean = String::new();
        let mut count = 0usize;
        let mut truncated = false;
        for c in text.chars() {
            let c = match c {
                '\n' | '\r' | '\t' => ' ',
                c if c.is_control() => continue,
                c => c,
            };
            if count >= MAX_PASTE_CHARS {
                truncated = true;
                break;
            }
            clean.push(c);
            count += 1;
        }
        // Collapse the \r\n pair's double space is harmless;
        // keep the text otherwise verbatim.
        let n = count;
        self.clamp_cursor();
        let at = self.cursor_byte();
        self.input.insert_str(at, &clean);
        self.input_cursor += n;
        (n, truncated)
    }
    pub(crate) fn backspace(&mut self) {
        if self.focused() && self.input_cursor > 0 {
            self.clamp_cursor();
            self.input_cursor -= 1;
            let at = self.cursor_byte();
            self.input.remove(at);
        }
    }
    pub(crate) fn delete(&mut self) {
        if self.focused() {
            self.clamp_cursor();
            let at = self.cursor_byte();
            if at < self.input.len() {
                self.input.remove(at);
            }
        }
    }
    pub(crate) fn move_cursor(&mut self, delta: i32) {
        if self.focused() {
            self.clamp_cursor();
            self.input_cursor =
                (self.input_cursor as i32 + delta).clamp(0, self.input.chars().count() as i32)
                    as usize;
        }
    }
    pub(crate) fn cursor_home(&mut self) {
        if self.focused() {
            self.input_cursor = 0;
        }
    }
    pub(crate) fn cursor_end(&mut self) {
        if self.focused() {
            self.input_cursor = self.input.chars().count();
        }
    }
    /// Ctrl+U: clear the line. Ctrl+K: kill to end.
    /// Ctrl+W: delete the word before the cursor.
    pub(crate) fn kill_line(&mut self) {
        if self.focused() {
            self.input.clear();
            self.input_cursor = 0;
        }
    }
    pub(crate) fn kill_to_end(&mut self) {
        if self.focused() {
            self.clamp_cursor();
            let at = self.cursor_byte();
            self.input.truncate(at);
        }
    }
    pub(crate) fn delete_word_before(&mut self) {
        if !self.focused() || self.input_cursor == 0 {
            return;
        }
        self.clamp_cursor();
        let chars: Vec<char> = self.input.chars().collect();
        let mut start = self.input_cursor;
        while start > 0 && chars[start - 1].is_whitespace() {
            start -= 1;
        }
        while start > 0 && !chars[start - 1].is_whitespace() {
            start -= 1;
        }
        self.input = chars[..start]
            .iter()
            .chain(chars[self.input_cursor..].iter())
            .collect();
        self.input_cursor = start;
    }
    /// send:alt-b / alt-f word motion in the draft.
    pub(crate) fn move_word(&mut self, forward: bool) {
        if !self.focused() {
            return;
        }
        self.clamp_cursor();
        let chars: Vec<char> = self.input.chars().collect();
        let mut i = self.input_cursor;
        if forward {
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
        } else {
            while i > 0 && chars[i - 1].is_whitespace() {
                i -= 1;
            }
            while i > 0 && !chars[i - 1].is_whitespace() {
                i -= 1;
            }
        }
        self.input_cursor = i;
    }
    /// send:alt-d: delete the word after the cursor.
    pub(crate) fn delete_word_after(&mut self) {
        if !self.focused() {
            return;
        }
        self.clamp_cursor();
        let chars: Vec<char> = self.input.chars().collect();
        let mut end = self.input_cursor;
        while end < chars.len() && chars[end].is_whitespace() {
            end += 1;
        }
        while end < chars.len() && !chars[end].is_whitespace() {
            end += 1;
        }
        self.input = chars[..self.input_cursor]
            .iter()
            .chain(chars[end..].iter())
            .collect();
    }
    /// Enter while focused: take the buffered line (possibly
    /// empty). The caller sends it live, or echoes it in demo.
    pub(crate) fn submit(&mut self) -> Option<String> {
        if !self.focused() {
            return None;
        }
        self.input_cursor = 0;
        Some(std::mem::take(&mut self.input))
    }
}
