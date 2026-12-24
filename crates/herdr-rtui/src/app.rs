//! App state (split, refs #653): focus/input types,
//! the `App` struct, reach state and defaults;
//! `impl App` appends in the next commit. Moved
//! verbatim from `main.rs`; visibility widened to
//! `pub(crate)` only where the compiler required it.

use crate::{config, hc, sharing};
use crate::{Args, AskLine, ChromeKind, DebugState, HerdrData, HerdrEntry, MachineState, ModBadge, ModPicker, PaneTree, PathBuf, SpaceId, SpaceRename, SpaceStackState, TabState, agent_marker, ask_agent_label, help_sections, llm_config_path, machine_nodes, prefix_label, prefix_spec, report_issue_url, report_markdown, terminal_machine_id, terminal_space};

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
    pub(crate) selected: usize,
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
    /// Mod picker overlay (#175): Some while open (modal,
    /// like help). None = closed.
    pub(crate) picker: Option<ModPicker>,
    /// M1 chrome menu (refs #301): Some(selected row) while
    /// the ≡ menu is open (modal, like picker/help).
    pub(crate) menu: Option<usize>,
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
    /// #163 flags: prefix one-shot pending, and locked
    /// (only Ctrl+g intercepted; every other key incl. the
    /// prefix is reserved for the program until raw attach).
    pub(crate) prefix_pending: bool,
    /// When prefix was pressed (which-key delay).
    pub(crate) prefix_since: Option<std::time::Instant>,
    /// Zoomed surface (view state, never persisted layout).
    pub(crate) zoom: Option<FocusPane>,
    /// Stack mode for the active tab (refs #351/#427):
    /// the tab's split tree shown as title rows + one
    /// expanded pane; with one pane it only decides what
    /// `prefix+c` does (pane here vs new tab) and draws no
    /// title row. View state only, session-only;
    /// saved/loaded with the tab like `split`.
    pub(crate) stack: bool,
    /// Config default for stack at launch / new tabs
    /// (settings `stack_default`, refs #427). Per-tab
    /// toggles never write back here; restart re-reads it.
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
            selected: 0,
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
            picker: None,
            menu: None,
            pin_fallback_address: None,
            machine_switch: None,
            hover_chrome: None,
            hover_since: None,
            hover_left_at: None,
            chrome_ripple: None,
            pointer: None,
            attach_unavailable: None,
            pressed_chrome: None,
            pressed_button: None,
            pressed_flash: None,
            badge: None,
            pinned_active: None,
            pinned_visible: false,
            pinned_badges: Default::default(),
            pinned_errors: Default::default(),
            prefix_pending: false,
            prefix_since: None,
            zoom: None,
            stack: false,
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
