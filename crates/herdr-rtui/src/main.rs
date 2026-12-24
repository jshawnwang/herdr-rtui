//! herdr-rtui: a Ratatui client for herdr-core, for machines where
//! herdr-app (GPUI/wgpu) is too slow on headless / no-GPU machines.
//!
//! Keys (#163, modal slice 1 refs #525): Focus
//! (Pane/Sidebar/Mod/Overlay) + InputMode (TYPE/COMMAND,
//! remembered per pane) + prefix_pending + locked. Start
//! COMMAND; i/Enter or click inside a pane -> TYPE (plain
//! typing reaches the program unchanged), click outside
//! or the prefix -> COMMAND (plain keys drive rtui, an
//! unknown key hints and never leaks). Sidebar/picker/
//! help/menu are COMMAND. Navigation/close land COMMAND;
//! spawn/picker landing for typing lands TYPE; rename
//! returns to the previous mode. Smart Esc: TYPE shell prompt Esc=COMMAND, program/full-screen/unknown Esc to program, pill shows rule. Lock-as-TYPE
//! variant, and HANDOVER are later #525 slices. Ctrl+g
//! toggles the existing locked gate, prefix+q quits.
//! While TYPE in the draft fallback, typing edits a line
//! buffer and Enter submits it
//! with `terminal.send` (paste + Enter — hc has no raw-keystroke
//! plain-mode RPC; see hc.rs). Mouse: click mod buttons
//! ("refresh" / "quit" actions); left-drag selects text over
//! the rendered frame and copies it on release via OSC 52
//! (Ctrl+C / y re-copy a selection, Esc clears it). Dragging a
//! pane separator resizes instead (sidebar width / mod dock,
//! persisted to settings.json; [ ] and { } are the keyboard
//! fallback). Mod file
//! hot-reloads; mods read
//! the current snapshot via the `herdr` global / "herdr" module.
//! Async mods (render-function export + setTimeout/setInterval)
//! are ticked every loop iteration; the event-poll timeout
//! shrinks to the next timer deadline so they fire on time
//! without blocking input. Live updates: when hc answers, a
//! Auto-launch (issue #33, refs #478): on TUI startup, if no
//! hc socket answers, rtui runs `hc server start` once,
//! polls the socket, opens the TUI with a `starting shell…`
//! pane, and creates the first shell asynchronously — a
//! slow shell rc is never killed at a deadline (config
//! `auto_launch_hc`, default on; `--no-auto-launch`
//! disables). Existing live terminals attach as-is, no
//! extra shell. `--demo`, `--check`, and
//! `--snapshot` never launch; `--debug` traces discovery and
//! reproduces auto-launch with captured output, no TTY;
//! refresh/reconnect never
//! re-launches. Background thread holds `events.subscribe` on a dedicated
//! plain-mode connection (see hc.rs) and relevant fact changes
//! refresh the snapshot + mods automatically, with reconnect
//! backoff; demo mode has no subscription and says so.

mod attach;
mod command;
mod cli;
mod config;
mod draw;
// Repo-space recognition (refs #553): git common-dir
// identity + worktree group labels, cached per cwd.
mod git_space;
// Pane kitty graphics (refs #456): placeholder renderer.
mod graphics;
// Mod svg()/image() rasterize + upload (refs #465).
mod mod_graphics;
mod hc;
mod header;
mod layout;
pub(crate) use layout::{
    FocusDir, SplitDir, PaneTree, TabState, pin_label, pin_folded_label, is_main_anchor, is_main_tab, flag_glyph, tab_number, tab_index_for_number, pin_of, stack_indices, stack_active, stack_layout, toggle_stack, stack_pane_route, run_spawn_opens_new_tab, cycle_stack, pane_neighbor, split_click_index, ModDock, MIN_TERMINAL_WIDTH, MIN_TERMINAL_HEIGHT, NARROW_FALLBACK_HEIGHT, dock_size_cells, clamp_dock_size, step_dock_size, LayoutState, clamp_sidebar_width, step_sidebar_width, dock_label, ResizeKind, ResizeDrag, start_resize_drag, Geometry, pane_geometry, pane_geometry_strips, zoomed_geometry, zoomed_geometry_strips, resize_hit,
};
pub(crate) use header::{
    tab_identity, tab_focused_full, tab_labels, tab_labels_snap, brand_text, brand_width, tab_regions, tab_regions_snap, tab_at, tab_at_snap, merged_top_row, MERGED_CLUSTER_W, merged_cluster_x, sidebar_title_rows, tab_bar_right, tab_bar_right_len, blend_color, draw_tab_bar,
};
pub(crate) use command::{
    AskKind, AskChipKind, AskChip, AskLine, ask_fuzzy, ask_is_agent, ask_agent_label, ask_agent_identity, ask_master, ask_source, ask_overlay_title, ask_delivered_text, ask_sent_toast, handover_writer_label, ask_expand_path, ask_picker_entries, ask_at_tokens, ask_resolve_token, ASK_VERBS, command_picker_entries, ask_refresh_picker, ask_picker_rows, ask_line_rect, draw_ask_line, ask_close_return, ask_open, run_command_verb,
};
pub(crate) use space::{
    SpaceStackState, space_member_indices, enter_space_stack, exit_space_stack, toggle_space_stack, reconcile_space_stack, terminal_space, SpaceId, RenameTarget, SpaceRename, MachineInfo, origin_spawn_machine, run_spawn_machine, spawn_failed, PendingSpawn, pending_candidate, swap_placeholder, fail_placeholder, terminal_machine_id, terminal_dir, local_home, fish_label, terminal_git, dir_space_id, terminal_space_id, space_default_name, inherit_space_identity, space_spawn_labels, apply_space_labels, commit_rename, machine_nodes, GroupInfo, SpaceInfo, spaces_of,
};
pub(crate) use sidebar::{
    SidebarRow, sidebar_rows, sidebar_window_start, sidebar_window, sidebar_scroll_by, sidebar_wheel, windowed_sidebar_rows, sidebar_inner_height, SidebarHit, pane_at, drag_zone, sidebar_click, terminal_row_text, sidebar_status_line, MachineState, machine_state, machine_row_line, group_row_line, space_row_line_rename, SPACE_HUES_DARK, SPACE_HUES_LIGHT, space_hue_index, space_color_hex, space_color_hex_id, machine_color_hex, current_space_color, fg_on, blocked_indices,
};
pub(crate) use status::{
    StatusKind, status_kind, agent_marker, status_symbol, MOTION_FRAME, set_motion_phase, motion_active, motion_symbol, pulse_dim, pulse_style, status_color_hex, palette_is_light, status_style, status_span, AGENT_HUES, agent_family_hex, AgentGitFacts, agent_colors_with, agent_colors, agent_color_hex, agent_identity_style, pane_icon_span, status_word, sidebar_word_allowed, count_suffix, fit_label, next_action_line, strip_lines, strip_rows_len, strip_lines_mod, needs_you_strip_at,
};
#[cfg(test)]
pub(crate) use status::{count_label, motion_wake, needs_you_strip};
pub(crate) use draw::{
    stamp_chrome, HOVER_TOOLTIP_DELAY_MS, hover_tooltip_target, hover_tooltip_rect, hover_tooltip_text, hover_tooltip_box_at, hover_tooltip_icon_name, hover_tooltip_svg, sharing_poll, sharing_fetch, sharing_rpc, sharing_rpc_checked, sharing_create, sharing_dialog_layout, trust_prompt_rect, pane_thing_label, mode_pill, smart_esc_rule, smart_esc_thing, reload_label, status_detail, unfocus_feedback, status_line_segments, fit_status_segments, help_sections, help_lines, which_key_visible, which_key_deadline, which_key_wake_in, which_key_entries, which_key_rows, outer_borders, pane_inner, pane_inner_merged, mask_home, debug_panel_width, debug_panel_rect, DebugFields, debug_rows, draw,
};
pub(crate) use cli::{
    BASE_VERSION, VERSION, SKILL, EMBEDDED_EXAMPLE_MOD, usage, Args, parse_args, run_mod_cmd, install_mod_cmd, list_mods_cmd, debug_cmd, check, url_encode, report_markdown, report_issue_url, report_issue, snapshot,
};
mod overlay;
mod sharing;
mod sidebar;
mod space;
mod status;
mod xwindow;

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyModifiers, MouseButton, MouseEventKind,
};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::layout::Margin;
use ratatui::widgets::{Block, Borders, Clear, List, Paragraph};
use ratatui::{Frame, Terminal};
use ratatui_shell::{HelpSection, HerdrData, HerdrEntry, Hitbox, ModWatcher, PaneStyle};
use std::io::{Stdout, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;


fn herdr_data(snap: &hc::Snapshot, app: &App, args: &Args) -> HerdrData {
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
enum FocusPane {
    #[default]
    Sidebar,
    Mod,
    Pane,
}

impl FocusPane {
    fn label(self) -> &'static str {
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
enum InputMode {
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
    fn label(self) -> &'static str {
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
struct RenameReturn {
    focus: FocusPane,
    selected: usize,
    mode: InputMode,
}



/// Built-in known agent program names (refs #526/#533).
/// Settings `knownAgents` adds more; detection never
/// guesses beyond these names.
const KNOWN_AGENTS: &[&str] = &[
    "claude", "codex", "opencode", "gemini", "aider", "cursor",
    "copilot", "bronco", "amp", "goose", "crush", "agent",
];

/// Normalize a program token to a matchable basename:
/// strip path, login `-`, script extension, lowercase.
fn agent_program_base(token: &str) -> String {
    let base = token.rsplit('/').next().unwrap_or(token)
        .trim().trim_start_matches('-').to_lowercase();
    for ext in [".js", ".mjs", ".cjs", ".py", ".sh", ".exe"] {
        if let Some(stripped) = base.strip_suffix(ext) {
            return stripped.to_string();
        }
    }
    base
}

/// Does a program basename name a known agent (built-in
/// or `knownAgents`)? Exact, or `<agent>-…` variant.
fn agent_name_matches(base: &str, known: &[String]) -> Option<String> {
    if base.is_empty() {
        return None;
    }
    for a in KNOWN_AGENTS {
        if base == *a || base.starts_with(&format!("{a}-")) {
            return Some(base.to_string());
        }
    }
    for a in known {
        if base == a || base.starts_with(&format!("{a}-")) {
            return Some(base.to_string());
        }
    }
    None
}

/// Agent named by one process cmdline (refs #533), if
/// any. Only argv0, an `env`/runner prefix target, or an
/// interpreter's script argument counts — an agent name
/// appearing as a plain argument (`grep claude`) never
/// matches. Wrapper interpreters (node/python/sh/…)
/// running an agent script match by the script basename.
fn agent_from_cmdline(argv: &[String], known: &[String]) -> Option<String> {
    let mut i = 0;
    // Skip `env [flags] [VAR=value …]` prefixes.
    while argv.get(i).map(|a| agent_program_base(a)).as_deref() == Some("env") {
        i += 1;
        while argv.get(i).is_some_and(|a| {
            a.starts_with('-') || (a.contains('=') && !a.starts_with('/'))
        }) {
            i += 1;
        }
    }
    let argv0 = agent_program_base(argv.get(i)?);
    if let Some(found) = agent_name_matches(&argv0, known) {
        return Some(found);
    }
    const INTERPRETERS: &[&str] = &[
        "node", "deno", "bun", "python", "python3", "sh", "bash",
        "zsh", "tcsh", "csh", "fish", "perl", "ruby",
    ];
    const RUNNERS: &[&str] = &["npx", "bunx", "pnpx"];
    if INTERPRETERS.contains(&argv0.as_str()) || RUNNERS.contains(&argv0.as_str()) {
        // First non-flag argument is the script/package.
        for arg in &argv[i + 1..] {
            if arg.starts_with('-') {
                continue;
            }
            // Package specs may carry @version; compare the
            // name part (scoped @scope/name keeps its name).
            let spec = arg.rsplit('/').next().unwrap_or(arg);
            let spec = spec.split('@').next().unwrap_or(spec);
            return agent_name_matches(&agent_program_base(spec), known);
        }
    }
    None
}

/// One local process: parent pid + comm basename.
#[derive(Debug, Clone)]
struct ProcInfo {
    ppid: u64,
    comm: String,
}

/// Local process table (pid -> info). Linux reads /proc
/// stat files (comm + ppid only; cmdline is read later
/// for descendants only). Other Unix falls back to `ps`.
/// Empty on failure: detection then finds nothing and
/// never guesses.
fn local_process_table() -> std::collections::HashMap<u64, ProcInfo> {
    let mut table = std::collections::HashMap::new();
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/proc") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(pid) = name.to_str().and_then(|n| n.parse::<u64>().ok())
                else { continue };
                let Ok(stat) = std::fs::read_to_string(entry.path().join("stat"))
                else { continue };
                // stat: pid (comm) state ppid …; comm may
                // contain spaces/parens, so split at last ')'.
                let Some(open) = stat.find('(') else { continue };
                let Some(close) = stat.rfind(')') else { continue };
                let comm = stat[open + 1..close].to_string();
                let mut fields = stat[close + 1..].split_whitespace();
                let _state = fields.next();
                let Some(ppid) = fields.next().and_then(|f| f.parse::<u64>().ok())
                else { continue };
                table.insert(pid, ProcInfo { ppid, comm });
            }
        }
        return table;
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        if let Ok(out) = std::process::Command::new("ps")
            .args(["-axo", "pid=,ppid=,comm="])
            .output()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let mut parts = line.split_whitespace();
                let (Some(pid), Some(ppid), Some(comm)) = (
                    parts.next().and_then(|p| p.parse::<u64>().ok()),
                    parts.next().and_then(|p| p.parse::<u64>().ok()),
                    parts.next(),
                ) else { continue };
                table.insert(pid, ProcInfo {
                    ppid,
                    comm: agent_program_base(comm),
                });
            }
        }
        return table;
    }
    #[allow(unreachable_code)]
    table
}

/// Cmdline argv for one pid (Linux /proc; else empty —
/// comm matching still applies on other platforms).
fn process_cmdline(pid: u64) -> Vec<String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(raw) = std::fs::read(format!("/proc/{pid}/cmdline")) {
            return raw.split(|b| *b == 0)
                .filter(|a| !a.is_empty())
                .map(|a| String::from_utf8_lossy(a).into_owned())
                .collect();
        }
    }
    let _ = pid;
    Vec::new()
}

/// Known agent in the process subtree rooted at `roots`
/// (refs #533): the root/foreground process itself, or
/// any descendant behind a wrapper (shell/script/node/
/// python/…). Breadth-first, depth- and count-capped.
/// Plain shell and unknown children find nothing.
#[cfg(test)]
fn agent_in_subtree(
    table: &std::collections::HashMap<u64, ProcInfo>,
    roots: &[u64],
    known: &[String],
    cmdline: &dyn Fn(u64) -> Vec<String>,
) -> Option<String> {
    let children = proc_children(table);
    agent_in_subtree_with(table, &children, roots, known, cmdline)
}

/// Parent -> children index over a process table, built
/// once per snapshot enrich (refs #564: rebuilding it per
/// terminal made idle refresh O(terminals x processes)).
fn proc_children(
    table: &std::collections::HashMap<u64, ProcInfo>,
) -> std::collections::HashMap<u64, Vec<u64>> {
    let mut children: std::collections::HashMap<u64, Vec<u64>> =
        std::collections::HashMap::new();
    for (pid, info) in table {
        children.entry(info.ppid).or_default().push(*pid);
    }
    children
}

fn agent_in_subtree_with(
    table: &std::collections::HashMap<u64, ProcInfo>,
    children: &std::collections::HashMap<u64, Vec<u64>>,
    roots: &[u64],
    known: &[String],
    cmdline: &dyn Fn(u64) -> Vec<String>,
) -> Option<String> {
    let mut queue: std::collections::VecDeque<(u64, usize)> =
        roots.iter().map(|r| (*r, 0)).collect();
    let mut seen = std::collections::HashSet::new();
    while let Some((pid, depth)) = queue.pop_front() {
        if !seen.insert(pid) || seen.len() > 512 {
            continue;
        }
        if let Some(info) = table.get(&pid) {
            if let Some(found) =
                agent_name_matches(&agent_program_base(&info.comm), known)
            {
                return Some(found);
            }
        }
        if let Some(found) = agent_from_cmdline(&cmdline(pid), known) {
            return Some(found);
        }
        if depth < 12 {
            if let Some(kids) = children.get(&pid) {
                for kid in kids {
                    queue.push_back((*kid, depth + 1));
                }
            }
        }
    }
    None
}

/// Fill `agent_name` for local panes by walking each
/// pane root/foreground process subtree (refs #533).
/// Remote panes are skipped: their pids are not local,
/// so cross-machine wrapper detection stays UNVERIFIED
/// rather than guessed.
fn enrich_agent_detection(snap: &mut hc::Snapshot, known: &[String]) {
    if !snap.live {
        return;
    }
    let roots: Vec<(usize, Vec<u64>)> = snap.terminals.iter().enumerate()
        .filter(|(_, t)| {
            t.machine.as_deref().is_none_or(|m| m == "local")
                && !t.address.contains('/')
        })
        .filter_map(|(i, t)| {
            let mut pids = Vec::new();
            if let Some(pid) = t.root_pid { pids.push(pid); }
            if let Some(pid) = t.foreground_pid {
                if !pids.contains(&pid) { pids.push(pid); }
            }
            (!pids.is_empty()).then_some((i, pids))
        })
        .collect();
    if roots.is_empty() {
        return;
    }
    // Cache per (root, foreground) pid pair for 1 s
    // (refs #564): idle foreground events re-snapshot
    // ~2/s, and each enrich walked /proc + every pane
    // subtree. A new foreground pid (agent launched from
    // the shell) is a new key, detected at once; an agent
    // appearing under a running wrapper is picked up
    // within the TTL. knownAgents changes clear it.
    type AgentCache = std::collections::HashMap<
        (u64, u64),
        (std::time::Instant, Option<String>),
    >;
    static CACHE: std::sync::Mutex<Option<(Vec<String>, AgentCache)>> =
        std::sync::Mutex::new(None);
    const TTL: Duration = Duration::from_secs(1);
    let now = std::time::Instant::now();
    let mut misses: Vec<(usize, Vec<u64>, (u64, u64))> = Vec::new();
    if let Ok(mut guard) = CACHE.lock() {
        let (cached_known, cache) =
            guard.get_or_insert_with(|| (known.to_vec(), AgentCache::new()));
        if cached_known != known {
            *cached_known = known.to_vec();
            cache.clear();
        }
        if cache.len() > 1024 {
            cache.retain(|_, (at, _)| now.duration_since(*at) < TTL);
        }
        for (i, pids) in &roots {
            let key = (
                pids.first().copied().unwrap_or(0),
                pids.get(1).copied().unwrap_or(0),
            );
            match cache.get(&key) {
                Some((at, found)) if now.duration_since(*at) < TTL => {
                    snap.terminals[*i].agent_name = found.clone();
                }
                _ => misses.push((*i, pids.clone(), key)),
            }
        }
    } else {
        misses = roots
            .iter()
            .map(|(i, pids)| {
                (
                    *i,
                    pids.clone(),
                    (
                        pids.first().copied().unwrap_or(0),
                        pids.get(1).copied().unwrap_or(0),
                    ),
                )
            })
            .collect();
    }
    if misses.is_empty() {
        return;
    }
    // Process table cached 900 ms (refs #566 reopen):
    // reading /proc for every process cost ~7 ms per
    // snapshot refresh at 80 panes; agent detection
    // already tolerates its 1 s result TTL.
    let table = {
        type TableCache = Option<(
            std::time::Instant,
            std::collections::HashMap<u64, ProcInfo>,
        )>;
        static TABLE: std::sync::Mutex<TableCache> =
            std::sync::Mutex::new(None);
        let now = std::time::Instant::now();
        let hit = TABLE.lock().ok().and_then(|guard| {
            guard.as_ref().and_then(|(at, table)| {
                (now.duration_since(*at) < Duration::from_millis(900))
                    .then(|| table.clone())
            })
        });
        match hit {
            Some(table) => table,
            None => {
                let table = local_process_table();
                if let Ok(mut guard) = TABLE.lock() {
                    *guard = Some((now, table.clone()));
                }
                table
            }
        }
    };
    if table.is_empty() {
        return;
    }
    let children = proc_children(&table);
    let mut found_now: Vec<((u64, u64), Option<String>)> = Vec::new();
    for (i, pids, key) in misses {
        let found = agent_in_subtree_with(
            &table,
            &children,
            &pids,
            known,
            &process_cmdline,
        );
        snap.terminals[i].agent_name = found.clone();
        found_now.push((key, found));
    }
    if let Ok(mut guard) = CACHE.lock() {
        if let Some((_, cache)) = guard.as_mut() {
            for (key, found) in found_now {
                cache.insert(key, (now, found));
            }
        }
    }
}




/// One row in the mod picker overlay (#175): a group header
/// or an entry (index into `ModPicker::filtered`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickerRow {
    /// "(none — turn off mods)" row (#195), always first.
    NoneEntry,
    Header(config::ModSourceKind),
    Entry(usize),
    Empty,
}

/// TUI mod picker state (#175): modal overlay listing
/// bundled + installed mods, type-to-filter, Enter switches
/// without restart. Pure state transitions (no TTY) so
/// filter/navigation are unit-testable; the TUI loop owns
/// the actual watcher swap.
#[derive(Debug, Clone)]
struct ModPicker {
    entries: Vec<config::ModInfo>,
    filter: String,
    /// Choice index: 0 is the None/close row when it is
    /// visible (filter empty or matching "none"), then the
    /// `filtered()` entries in order.
    selected: usize,
    /// Whether a mod is currently enabled (docked or
    /// place=none); drives the current marker and the
    /// preselected row.
    mod_enabled: bool,
    /// First visible row index into `rows()` (scroll window).
    scroll: usize,
    /// Last switch/set-default error, shown in the overlay;
    /// the old mod keeps running on a failed switch.
    error: Option<String>,
    /// Transient confirmation (e.g. default saved).
    notice: Option<String>,
}

impl ModPicker {
    fn new(entries: Vec<config::ModInfo>, current_name: &str, mod_enabled: bool) -> Self {
        let mut picker = ModPicker {
            entries,
            filter: String::new(),
            selected: 0,
            mod_enabled,
            scroll: 0,
            error: None,
            notice: None,
        };
        // Start on the enabled mod so Enter toggles it off
        // (#195) and the current marker is in view; with no
        // mod enabled, start on the None row.
        if mod_enabled {
            if let Some(i) = picker
                .filtered()
                .iter()
                .position(|&ei| picker.entries[ei].name == current_name)
            {
                picker.selected = i + 1;
            }
        }
        picker
    }

    /// The None/close row shows while the filter is empty or
    /// matches "none"/"close", so filtering to a mod name
    /// does not leave a stray close row in the way.
    fn none_visible(&self) -> bool {
        let f = self.filter.to_lowercase();
        f.is_empty() || "none".contains(&f) || "close".contains(&f)
    }

    fn choice_count(&self) -> usize {
        self.filtered().len() + usize::from(self.none_visible())
    }

    fn selected_is_none(&self) -> bool {
        self.none_visible() && self.selected == 0
    }

    /// Entry indices matching the filter (case-insensitive
    /// substring on the mod name), group order preserved.
    fn filtered(&self) -> Vec<usize> {
        let needle = self.filter.to_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                needle.is_empty()
                    || config::mod_name_matches_filter(&m.name, &needle)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Display rows: None/close first (#195), then Bundled
    /// header + entries, then Installed header + entries
    /// (empty groups omitted; one Empty row when nothing
    /// matches and the None row is filtered out).
    fn rows(&self) -> Vec<PickerRow> {
        let filtered = self.filtered();
        if filtered.is_empty() && !self.none_visible() {
            return vec![PickerRow::Empty];
        }
        let mut rows = Vec::new();
        if self.none_visible() {
            rows.push(PickerRow::NoneEntry);
        }
        for source in [config::ModSourceKind::Bundled, config::ModSourceKind::Installed] {
            let group: Vec<usize> = filtered
                .iter()
                .enumerate()
                .filter(|(_, &ei)| self.entries[ei].source == source)
                .map(|(fi, _)| fi)
                .collect();
            if !group.is_empty() {
                rows.push(PickerRow::Header(source));
                rows.extend(group.into_iter().map(PickerRow::Entry));
            }
        }
        rows
    }

    fn selected_entry(&self) -> Option<&config::ModInfo> {
        if self.selected_is_none() {
            return None;
        }
        let idx = self.selected - usize::from(self.none_visible());
        self.filtered().get(idx).map(|&ei| &self.entries[ei])
    }

    fn move_sel(&mut self, delta: i32) {
        let count = self.choice_count();
        if count == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as i32 + delta).clamp(0, count as i32 - 1) as usize;
    }

    fn push_filter(&mut self, c: char) {
        self.filter.push(c);
        self.selected = 0;
        self.scroll = 0;
        self.error = None;
    }

    fn pop_filter(&mut self) {
        self.filter.pop();
        self.selected = 0;
        self.scroll = 0;
        self.error = None;
    }

    /// Keep the selected row inside a `visible`-row window.
    fn ensure_visible(&mut self, visible: usize) {
        if visible == 0 {
            return;
        }
        let rows = self.rows();
        let want = if self.selected_is_none() {
            PickerRow::NoneEntry
        } else {
            PickerRow::Entry(self.selected - usize::from(self.none_visible()))
        };
        let sel_row = rows.iter().position(|r| *r == want).unwrap_or(0);
        if sel_row < visible {
            self.scroll = 0;
        } else if sel_row < self.scroll {
            self.scroll = sel_row;
        } else if sel_row >= self.scroll + visible {
            self.scroll = sel_row + 1 - visible;
        }
        self.scroll = self.scroll.min(rows.len().saturating_sub(visible));
    }
}

/// Overlay rect for the picker: centered, wide enough for
/// mod names + place, tall enough for the list up to the
/// frame. Shared by draw and mouse hit-testing.
fn picker_rect(area: ratatui::layout::Rect, row_count: usize) -> ratatui::layout::Rect {
    let width = 68.min(area.width.saturating_sub(4)).max(10);
    // border(2) + filter(1) + rows + footer(2)
    let height = ((row_count + 5) as u16)
        .min(area.height.saturating_sub(2))
        .max(7)
        .min(area.height.max(1));
    ratatui::layout::Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

/// List rows visible inside a picker of `row_count` rows on
/// a frame `frame_height` tall.
fn picker_visible_rows(frame_height: u16, row_count: usize) -> usize {
    let rect = picker_rect(
        ratatui::layout::Rect::new(0, 0, 100, frame_height),
        row_count,
    );
    rect.height.saturating_sub(5) as usize
}

/// Centered mod picker overlay (#175), drawn last like the
/// help overlay. Click a row to switch to it; Esc cancels.
fn draw_picker(
    f: &mut Frame,
    cfg: &config::Config,
    picker: &ModPicker,
    current_name: &str,
    overlay_names: &[String],
) {
    let mod_enabled = picker.mod_enabled;
    let area = f.area();
    if area.width < 10 || area.height < 5 {
        return;
    }
    let rows = picker.rows();
    let rect = picker_rect(area, rows.len());
    let visible = rect.height.saturating_sub(5) as usize;
    let scroll = picker.scroll.min(rows.len().saturating_sub(visible));
    let accent = Style::default().fg(color(&cfg.palette.accent));
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let sel_style = Style::default()
        .fg(color(&cfg.palette.accent))
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled("filter: ", dim),
        Span::styled(
            if picker.filter.is_empty() {
                "(type to filter)".to_string()
            } else {
                picker.filter.clone()
            },
            accent,
        ),
    ]));
    for row in rows.iter().skip(scroll).take(visible) {
        match row {
            PickerRow::Header(source) => lines.push(Line::from(Span::styled(
                match source {
                    config::ModSourceKind::Bundled => "Bundled",
                    config::ModSourceKind::Installed => "Installed",
                    config::ModSourceKind::Project => "Project",
                },
                accent.add_modifier(Modifier::BOLD),
            ))),
            PickerRow::Empty => lines.push(Line::from(Span::styled(
                "  (no mods match — Esc cancels)",
                dim,
            ))),
            PickerRow::NoneEntry => {
                let marker = if picker.selected_is_none() { "▸ " } else { "  " };
                let current = if mod_enabled { "" } else { " ●" };
                let text = format!("{marker}(none — turn off mods){current}");
                lines.push(Line::from(Span::styled(
                    text,
                    if picker.selected_is_none() {
                        sel_style
                    } else {
                        Style::default().fg(color(&cfg.palette.foreground))
                    },
                )));
            }
            PickerRow::Entry(fi) => {
                let entry = &picker.entries[picker.filtered()[*fi]];
                let chosen = !picker.selected_is_none()
                    && *fi == picker.selected - usize::from(picker.none_visible());
                let marker = if chosen { "▸ " } else { "  " };
                // ● = enabled dock mod (#195) or a mod open
                // as overlay (#192).
                let current = if (mod_enabled && entry.name == current_name)
                    || overlay_names.iter().any(|n| n == &entry.name)
                {
                    " ●"
                } else {
                    ""
                };
                let place = match &entry.overlay {
                    // #192: overlay mods float; label the kind.
                    Some(o) => format!("  [overlay:{}]", o.kind_or_default().label()),
                    None => entry
                        .place
                        .as_deref()
                        .map(|p| format!("  [{p}]"))
                        .unwrap_or_default(),
                };
                let broken = if entry.main.is_none() {
                    "  (no entry file)"
                } else if entry.manifest_error.is_some() {
                    "  (mod.json error)"
                } else {
                    ""
                };
                let text = format!("{marker}{}{current}{place}{broken}", entry.name);
                lines.push(Line::from(Span::styled(
                    text,
                    if chosen {
                        sel_style
                    } else {
                        Style::default().fg(color(&cfg.palette.foreground))
                    },
                )));
            }
        }
    }
    // Pad to the footer so it sits at the overlay bottom.
    while lines.len() < visible + 1 {
        lines.push(Line::from(""));
    }
    if let Some(error) = &picker.error {
        lines.push(Line::from(Span::styled(
            format!("error: {error}"),
            Style::default().fg(color("#ff5555")),
        )));
    } else if let Some(notice) = &picker.notice {
        lines.push(Line::from(Span::styled(notice.clone(), accent)));
    } else {
        lines.push(Line::from(Span::styled(
            "● = current · Enter opens, re-select closes",
            dim,
        )));
    }
    lines.push(Line::from(Span::styled(
        "j/k move · Enter open/close · Shift+S default · Esc cancel",
        dim,
    )));
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" mods — Enter open/close, none turns all off ")
        .border_style(accent)
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.background)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// Switch the running mod to a picker entry (#175): build
/// the new watcher first; only replace the old one on
/// success, so a broken mod never blanks the pane. Returns
/// the switched-to mod name.
fn switch_mod(
    watcher: &mut ModWatcher,
    entry: &config::ModInfo,
    data: HerdrData,
) -> Result<String, String> {
    let path = entry
        .main
        .clone()
        .ok_or_else(|| format!("{} has no main.js/mod.js entry", entry.name))?;
    let new_watcher = ModWatcher::new_with_host_requests(path, data)
        .map_err(|e| format!("{} failed to load: {e}", entry.name))?;
    *watcher = new_watcher;
    Ok(entry.name.clone())
}

/// M1 mouse-clickable chrome target (refs #301). One kind
/// per visible symbol; pane kinds carry the terminal index
/// of the pane they sit on, so split/zoom/close act on the
/// clicked pane, never only the focused one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChromeKind {
    NewTab,
    /// Menu-only: new pane in stack on this pane (#427).
    NewStackPane(usize),
    /// Menu-only: new space instance (#459, prefix+n).
    NewSpace,
    /// Menu-only: rename current space (#459, prefix+,).
    RenameSpace,
    /// Menu-only: bookmark toggle current space (#497).
    BookmarkSpace,
    RemoveTabOnly,
    CloseTab(usize),
    SplitBeside(usize),
    SplitBelow(usize),
    ZoomPane(usize),
    /// Stack view toggle on this pane (refs #351).
    StackPane(usize),
    /// Pin/unpin this pane as a pinned tab (menu row).
    PinPane(usize),
    /// Flag beside the active tab label (refs #631):
    /// always visible, focus or not; click flags the
    /// layout (multi-pane) / pins the pane (single) /
    /// unflags (flagged tab). Index = active tab.
    FlagTab(usize),
    /// Inactive pinned tab (refs #402): hover names the
    /// full `machine·name`, click switches to it.
    PinTab(usize),
    /// Tiny short pane-id in the pane header (refs #446):
    /// click copies full `host\u{b7}pane-id`.
    CopyPaneId(usize),
    ClosePane(usize),
    /// Sidebar unavailable-row `×` (refs #638): one
    /// cell at the row's right edge, shown when the
    /// row is selected or hovered. Click closes /
    /// removes that pane only, never the tab.
    CloseUnavailable(usize),
    ToggleSidebar,
    ModPicker,
    CloseMod,
    Menu,
    Help,
    Refresh,
    Cm,
    /// Mod status-bar badge (refs #355): click opens /
    /// focuses the owning mod.
    ModBadge,
    /// Pinned mod button (refs #557): index into
    /// cfg.pinned_mods; click switches/hides its dock.
    PinnedMod(usize),
    /// Pinned overflow `+N` (refs #557): menu names the
    /// pinned mods that do not fit / are past the cap.
    PinnedOverflow,
    /// Dir mod badge / menu row (refs #576): index into
    /// cfg.dir_mods; click opens that mod. The badge
    /// shows only for the longest match of the focused
    /// pane's dir; other matches are menu rows.
    DirMod(usize),
    /// Project mod badge / menu row (refs #582): index
    /// into the cached discovery for the focused pane;
    /// click opens it through the trust gate. The badge
    /// shows only for the first by name; others are menu
    /// rows. `usize::MAX` = discovery-level refusal.
    ProjectMod(usize),
    /// Menu-only: forget a project mod's trust decision
    /// (refs #582 revoke / re-ask path).
    ProjectRevoke(usize),
    /// Trust prompt buttons (refs #582).
    TrustAllow,
    TrustDeny,
    ReportIssue,
    /// Menu-only: DBG overlay toggle (refs #470).
    DebugOverlay,
    /// Menu-only (refs #301: quit is never a bar symbol).
    Quit,
    /// Share this pane (refs #472).
    SharePane(usize),
    /// Join a shared pane by invite (menu row).
    JoinShare,
    /// Live shares list/revoke/extend (menu row).
    SharesList,
    /// Menu-only modal TYPE (refs #525).
    ModeType,
    /// Menu-only modal COMMAND (refs #525).
    ModeCommand,
    /// Menu-only HANDOVER toggle (refs #525).
    Handover,
}

/// Which mod session owns the status-bar badge (#355).
#[derive(Debug, Clone, PartialEq, Eq)]
enum BadgeOwner {
    /// The docked mod (its name is in `ModBadge::mod_name`;
    /// a switch to another dock mod invalidates it).
    Dock,
    /// An overlay mod, by overlay id.
    Overlay(String),
}

/// One mod's status-bar badge: sanitized text (<= 4
/// cells), owner for lifecycle + click-to-open, and the
/// owner's first registered hotkey for the hover hint.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ModBadge {
    text: String,
    owner: BadgeOwner,
    mod_name: String,
    hotkey: Option<String>,
}

/// DBG overlay state (refs #470): session-only, zero
/// cells while closed. Counters are measured, never
/// faked: reconnects count feed drops, last event is
/// the last `Changed` type + when, frame ms is an EMA
/// of real `terminal.draw` time, draws/s counts real
/// draws in the last second (event-driven loop, so an
/// idle TUI honestly reads low, never a fake 60).
#[derive(Debug, Default)]
struct DebugState {
    open: bool,
    reconnects: u64,
    last_event: Option<(String, std::time::Instant)>,
    frame_ms: Option<f32>,
    draws: std::collections::VecDeque<std::time::Instant>,
    /// Last drawn panel rect, for click-outside.
    rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
}

impl DebugState {
    fn note_draw(&mut self, started: std::time::Instant, dur: Duration) {
        let ms = dur.as_secs_f32() * 1000.0;
        self.frame_ms = Some(match self.frame_ms {
            Some(prev) => prev * 0.8 + ms * 0.2,
            None => ms,
        });
        self.draws.push_back(started);
        while self
            .draws
            .front()
            .is_some_and(|t| started.duration_since(*t) > Duration::from_secs(1))
        {
            self.draws.pop_front();
        }
    }
    fn draws_per_sec(&self, now: std::time::Instant) -> usize {
        self.draws
            .iter()
            .filter(|t| now.duration_since(**t) <= Duration::from_secs(1))
            .count()
    }
}


#[derive(Debug)]
struct App {
    /// Real tabs (#97), default one `main` tab. The fields
    /// below are the active tab's live state; switching
    /// saves/loads them through `tabs[active_tab]`.
    tabs: Vec<TabState>,
    active_tab: usize,
    /// Status text for the last active-tab layout
    /// restore (refs #639), set by `switch_tab` and
    /// taken by the click / Alt+number caller that
    /// names the switch; cleared on every switch.
    tab_restore_notice: Option<String>,
    selected: usize,
    /// Sidebar-selected machine (#71), index into
    /// `machine_nodes(snap)` (local first, then listed,
    /// then terminal-derived). None = terminal selection
    /// mode. `m` cycles machines (then back to None),
    /// clicking a machine row selects it, j/k then move
    /// the machine, h/l fold/unfold it.
    selected_machine: Option<usize>,
    /// Machine focus (`f`, refs #349): every other
    /// machine is folded so the selected machine's spaces
    /// get the sidebar. Replaces the old terminal filter
    /// — the hierarchy already lists every pane, so focus
    /// folds rows instead of hiding terminals from j/k
    /// behind a filter header. `f` again / Esc unfolds.
    machine_focus: bool,
    /// Folded sidebar machines by machine id (refs #349):
    /// space/pane rows hidden, count stays on the machine
    /// row. Session-only, like space folds.
    folded_machines: std::collections::BTreeSet<String>,
    /// Active space (#110), machine-qualified (refs
    /// #349): the same space name on two machines is two
    /// spaces. None = no explicit switch yet (the shown
    /// space is the selected terminal's).
    active_space: Option<SpaceId>,
    /// Last selected terminal address seen by
    /// `sync_active_space` (refs #402): a selection
    /// change moves the shown space with it.
    seen_selected: Option<String>,
    seen_selected_space: Option<SpaceId>,
    /// Folded sidebar spaces (refs #311/#349): terminal
    /// rows hidden, count + worst status stay on the
    /// space row. Dir spaces (refs #497) are remembered
    /// per machine+dir in settings `folded_spaces`;
    /// legacy no-dir spaces fold session-only.
    folded_spaces: std::collections::BTreeSet<SpaceId>,
    /// Folded worktree groups (refs #553): (repo space,
    /// worktree root) — pane rows hidden, count + `◆n`
    /// stay on the `↳` row. Session-only.
    folded_groups: std::collections::BTreeSet<(SpaceId, String)>,
    /// Saved folds loaded from cfg once (startup), so a
    /// config reload never resurrects a fold the user
    /// just opened.
    folded_loaded: bool,
    /// Custom space display labels (refs #497):
    /// (machine, exact dir) -> label, from settings
    /// `space_names`. Display only; identity, fold
    /// and cd behaviour never read this.
    space_names: std::collections::BTreeMap<(String, String), String>,
    /// Bookmark dirs (refs #497 slice 2): (machine,
    /// exact dir) from settings `bookmarks`. Empty
    /// bookmark = space row with no panes; click/Enter
    /// spawns there; remove never kills a pane.
    bookmarks: std::collections::BTreeSet<(String, String)>,
    /// Empty bookmark clicked/Entered: main loop spawns
    /// a pane there (sidebar_click cannot spawn).
    bookmark_spawn: Option<SpaceId>,
    /// `/helper <name>` (refs #553): main loop creates the
    /// agent-made worktree and spawns the helper pane
    /// (name, agent program, repo workdir).
    helper_spawn: Option<(String, String, PathBuf)>,
    /// Mouse close warning (refs #497): tab idx, dies,
    /// survives. Cancel is default (Enter/Esc).
    close_warn: Option<(usize, Vec<String>, Vec<String>)>,
    picker_new_pane: bool,
    /// Sidebar drag (refs #497 slice 5): pane address
    /// being dragged + ghost preview label.
    drag_pane: Option<String>,
    drag_ghost: Option<String>,
    drag_target: Option<String>,
    /// Sidebar space row last clicked / space last
    /// switched to (refs #497): `prefix+n` names the
    /// focused thing, and there is no space-row cursor
    /// in j/k navigation, so this records the space
    /// row as focused until a pane row is picked.
    selected_space_row: Option<SpaceId>,
    /// Sidebar fold mode from settings `space_fold`
    /// (manual default, or accordion). Set from cfg where
    /// the live/snapshot App is created and on config
    /// reload.
    space_fold: config::SpaceFold,
    /// Manual sidebar scroll offset from the mouse wheel
    /// (refs #311/#104): Some(start row) overrides the
    /// auto-window around the selection; any selection
    /// change clears it so the selected row shows again.
    sidebar_scroll: Option<usize>,
    /// Per-terminal input drafts for the current tab (#104): terminal
    /// address -> (draft, cursor); see `sync_input_draft`.
    input_drafts: std::collections::BTreeMap<String, (String, usize)>,
    /// Terminal address that owns the live `input` buffer (#104).
    input_owner: Option<String>,
    focus_pane: FocusPane,
    /// Per-pane modal mode by terminal address (refs
    /// #525 slice 1); missing = COMMAND. Session-only.
    pane_modes: std::collections::BTreeMap<String, InputMode>,
    /// First frame after a COMMAND start: the pill is the
    /// exact first-run hint until the first key/click.
    first_run_hint: bool,
    /// Mode before the current prefix sequence started,
    /// so rename (prefix+n/,) returns to it even though
    /// the prefix itself switched to COMMAND.
    mode_before_prefix: Option<InputMode>,
    /// Rename return point, captured at editor start.
    rename_return: Option<RenameReturn>,
    /// Ask/command line (refs #526), None = closed.
    ask_line: Option<AskLine>,
    /// Ask/command history, oldest first, sigil included.
    ask_history: Vec<String>,
    /// Recent chip tokens, newest first (picker boost).
    ask_recent: Vec<String>,
    split: Option<PaneTree>,
    /// Line being typed while the PTY pane is focused.
    input: String,
    /// Cursor position in `input`, in chars (0..=char count).
    input_cursor: usize,
    /// Keyboard-shortcut help overlay (#152): the lines to
    /// show while open (built at open time so the configured
    /// prefix + the user's own bindings are named), and how
    /// far it is scrolled. None = closed.
    help: Option<Vec<String>>,
    help_scroll: u16,
    /// Mod picker overlay (#175): Some while open (modal,
    /// like help). None = closed.
    picker: Option<ModPicker>,
    /// M1 chrome menu (refs #301): Some(selected row) while
    /// the ≡ menu is open (modal, like picker/help).
    menu: Option<usize>,
    /// Fallback selection address seen when the active
    /// pinned tab became unavailable (refs #402): the
    /// selection index points at some other terminal
    /// then, but that alone is not a switch away. Only
    /// a later selection change (or an explicit sidebar
    /// / needs-you pick of even that pane) leaves the
    /// unavailable pin tab.
    pin_fallback_address: Option<String>,
    /// Machine-switch mode: machine index whose
    /// panes j/k cycle (Alt+Shift+number / prefix+m).
    machine_switch: Option<usize>,
    /// Chrome symbol under the pointer (refs #301): hover
    /// highlight + status-bar hint. None = not hovering.
    hover_chrome: Option<ChromeKind>,
    /// When the current chrome hover started (refs #486):
    /// the x3 tooltip waits out a short delay so sweeping
    /// across icons never flickers it. None after a click
    /// on the icon (tooltip dismissed until re-hover).
    hover_since: Option<(ChromeKind, std::time::Instant)>,
    /// When the pointer left the hovered icon + its
    /// tooltip box (refs #486): hover/tooltip survive a
    /// short grace so a 1-cell drift (or a trip onto the
    /// box and back) never kills them; re-entering the
    /// same icon inside the grace restores the tooltip
    /// with no new dwell. None while on the icon/box.
    hover_left_at: Option<std::time::Instant>,
    /// Click ripple (refs #486 A+C): one expanding ring
    /// from the clicked icon cell, ~350 ms, then gone.
    /// Stored by cell so it survives the action removing
    /// the icon (close pane). No bounce/wiggle/spin.
    chrome_ripple: Option<(ChromeKind, u16, u16, std::time::Instant)>,
    /// Pointer cell for mod .hover()/.cursor_pointer().
    pointer: Option<(u16, u16)>,
    /// Live terminal whose attach was refused (refs
    /// #638): the pane still exists in hc, but typing
    /// never reaches it, so close routes treat it as
    /// unavailable (kill everywhere) instead of the
    /// prefix+x tab-close trap. Cleared when attach
    /// data arrives or the hc world changes.
    attach_unavailable: Option<String>,
    /// Chrome symbol pressed but not yet released: fires
    /// only on same-target release, brighter while held.
    pressed_chrome: Option<ChromeKind>,
    /// Mod button pressed but not yet released (refs #571):
    /// (cell, action). Painted reversed while held so the
    /// click visibly lands; dispatch stays on release.
    pressed_button: Option<((u16, u16), String)>,
    /// Brief pressed flash after a landed mod-button click
    /// (refs #571): (cell, expiry). Motion off = no flash,
    /// held highlight only. One deadline wake, then idle.
    pressed_flash: Option<((u16, u16), std::time::Instant)>,
    /// Mod status-bar badge (refs #355): the last
    /// `setBadge(text)` across mods, with its owner so
    /// closing/erroring the owner clears it. Session-only;
    /// never persisted, never outlives the app.
    badge: Option<ModBadge>,
    /// Pinned mods (refs #557): active pinned name (its
    /// dock may be shown or hidden-running), remembered
    /// visibility, per-pinned retained badge text (hide /
    /// switch / picker-None never clear it), and per-pinned
    /// last switch error (button warns). Session state;
    /// active+visible persist to settings on change.
    pinned_active: Option<String>,
    pinned_visible: bool,
    pinned_badges: std::collections::BTreeMap<String, String>,
    pinned_errors: std::collections::BTreeMap<String, String>,
    /// #163 flags: prefix one-shot pending, and locked
    /// (only Ctrl+g intercepted; every other key incl. the
    /// prefix is reserved for the program until raw attach).
    prefix_pending: bool,
    /// When prefix was pressed (which-key delay).
    prefix_since: Option<std::time::Instant>,
    /// Zoomed surface (view state, never persisted layout).
    zoom: Option<FocusPane>,
    /// Stack mode for the active tab (refs #351/#427):
    /// the tab's split tree shown as title rows + one
    /// expanded pane; with one pane it only decides what
    /// `prefix+c` does (pane here vs new tab) and draws no
    /// title row. View state only, session-only;
    /// saved/loaded with the tab like `split`.
    stack: bool,
    /// Config default for stack at launch / new tabs
    /// (settings `stack_default`, refs #427). Per-tab
    /// toggles never write back here; restart re-reads it.
    stack_default: bool,
    /// Space stack (refs #556): view-only stack of one
    /// space's live panes, over the current tab. Session
    /// only, never persisted; exit restores the exact
    /// tab + pane captured on entry. The tab's split
    /// tree and `stack` flag are untouched underneath.
    space_stack: Option<SpaceStackState>,
    /// Last selected pane address per space (refs #556):
    /// entering a space stack expands the pane you were
    /// on, else this, else the first sidebar member.
    /// Session-only, like folds.
    space_last_used: std::collections::BTreeMap<SpaceId, String>,
    locked: bool,
    /// Inline space rename in progress (refs #459).
    /// While Some, plain typing edits the name and never
    /// reaches the pane; Esc keeps the old name.
    space_rename: Option<SpaceRename>,

/// Name picker overlay (refs #497): selected row
    /// 0=space 1=pane 2=tab, None = closed.
    name_picker: Option<usize>,
    /// Pane picker (refs #497 slice 4): (move_mode, sel).
    /// Add: existing panes + new; Move: other tabs + new tab.
    pane_picker: Option<(bool, usize)>,
    /// Last sidebar space-name click, for double-click
    /// rename (refs #459). Single click enters the space
    /// stack (refs #556); a second click on the same
    /// space within the window starts the rename.
    last_space_click: Option<(SpaceId, std::time::Instant)>,
    /// Project-mod discovery cache (refs #582): keyed by
    /// focused pane cwd, so stat/hash runs on cwd/focus
    /// change only, never per frame (idle CPU, #564).
    /// Interior mutability: draw paths take `&App`.
    project_cache:
        std::cell::RefCell<Option<(String, config::ProjectDiscovery)>>,
    /// Trust prompt (refs #582): the project mod awaiting
    /// an allow/deny decision. Modal; no code has run.
    trust_prompt: Option<config::ProjectMod>,
    /// DBG overlay (refs #470), session-only.
    debug: DebugState,
    /// Sharing host/guest UI (refs #472), session-only.
    sharing: sharing::State,
    /// Live reach leases (refs #592 slice 2): who is
    /// reading/co-working in which pane, from hc reach
    /// events. Empty on old cores (no reach UI).
    reaches: Vec<ReachState>,
}

/// One live reach lease as rtui shows it (refs #592).
#[derive(Debug, Clone, PartialEq)]
struct ReachState {
    actor: Option<String>,
    target: String,
    write: bool,
}

/// Apply one reach event; returns toast text on
/// start/upgrade/end, None when nothing visibly changed.
fn apply_reach(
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
fn reach_text(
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
fn reach_glyph(write: bool, icons: config::IconSet) -> &'static str {
    match (icons, write) {
        (config::IconSet::Ascii, false) => "o",
        (config::IconSet::Ascii, true) => "*",
        (_, false) => "\u{25ce}",
        (_, true) => "\u{25c9}",
    }
}

/// Pill text for live reaches: latest first, +N more.
fn reach_pill(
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

impl App {
    /// Seed pinned state from config at startup (refs
    /// #557): remembered active/visible, else first-run
    /// first `show` pinned active+shown. An explicit
    /// `--mod` dock wins startup, so the caller passes
    /// `explicit_mod` to leave pinned inactive then (the
    /// buttons still show; clicking switches).
    fn seed_pinned(&mut self, cfg: &config::Config, explicit_mod: bool) {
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

    fn clamp(&mut self, count: usize) {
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
    fn select_next(&mut self, count: usize) {
        if count > 0 {
            self.selected = (self.selected + 1).min(count - 1);
        }
    }
    #[cfg(test)]
    fn select_prev(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }
    /// Set/clear the chrome hover (refs #486): the tooltip
    /// delay restarts only when the hovered icon changes,
    /// so moving inside one icon never postpones it and
    /// sweeping across icons never shows it.
    fn set_hover_chrome(&mut self, kind: Option<ChromeKind>) {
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
    fn hover_pointer(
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
    fn expire_hover_grace(&mut self, now: std::time::Instant) {
        if self.hover_left_at.is_some_and(|left| {
            now.duration_since(left)
                >= Duration::from_millis(HOVER_GRACE_MS)
        }) {
            self.hover_chrome = None;
            self.hover_since = None;
            self.hover_left_at = None;
        }
    }
    fn selected_address(&self, snap: &hc::Snapshot) -> Option<String> {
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
    fn machine_key(m: &hc::Entry) -> String {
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
    fn machines(&self, snap: &hc::Snapshot) -> Vec<MachineInfo> {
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
    fn selected_machine_node(&self, snap: &hc::Snapshot) -> Option<MachineInfo> {
        self.selected_machine
            .and_then(|i| machine_nodes(snap).into_iter().nth(i))
    }
    /// Selected machine id (`local` for the local node).
    fn selected_machine_key(&self, snap: &hc::Snapshot) -> Option<String> {
        self.selected_machine_node(snap).map(|node| node.id)
    }
    fn is_machine_folded(&self, id: &str) -> bool {
        self.folded_machines.contains(id)
    }
    /// `m`: cycle machine selection None -> 0 -> 1 -> … -> None.
    fn cycle_machine(&mut self, snap: &hc::Snapshot) {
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
    fn switch_machine(&mut self, snap: &hc::Snapshot, idx: usize) -> Option<String> {
        let node = machine_nodes(snap).into_iter().nth(idx)?;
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
    fn cycle_machine_pane(&mut self, snap: &hc::Snapshot, forward: bool) -> bool {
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
    fn move_machine(&mut self, snap: &hc::Snapshot, forward: bool) {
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
    fn toggle_machine_fold(&mut self, snap: &hc::Snapshot, id: &str) -> Option<(usize, bool)> {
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
    fn set_selected_machine_fold(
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
    fn click_machine_name(&mut self, snap: &hc::Snapshot, idx: usize) -> Option<(usize, bool)> {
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
    fn toggle_machine_focus(&mut self, snap: &hc::Snapshot) -> Option<bool> {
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
    fn spaces(&self, snap: &hc::Snapshot) -> Vec<SpaceInfo> {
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
    fn shown_space(&self, snap: &hc::Snapshot) -> Option<SpaceId> {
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
    fn sync_active_space(&mut self, snap: &hc::Snapshot) {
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
    fn is_folded(&self, id: &SpaceId) -> bool {
        self.folded_spaces.contains(id)
    }
    /// Is this worktree group folded (refs #553)?
    fn is_group_folded(&self, id: &SpaceId, key: &str) -> bool {
        self.folded_groups
            .contains(&(id.clone(), key.to_string()))
    }
    /// Toggle one worktree group's fold (refs #553):
    /// no space switch, no selection change. Returns
    /// (label, terminal count, folded now).
    fn toggle_group_fold(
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
    fn selected_group(
        &self,
        snap: &hc::Snapshot,
    ) -> Option<(SpaceId, GroupInfo)> {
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
    fn set_selected_group_fold(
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
    fn toggle_bookmark(&mut self, id: &SpaceId) -> Option<bool> {
        let dir = id.dir.clone()?;
        let key = (id.machine.clone(), dir);
        if self.bookmarks.remove(&key) {
            Some(false)
        } else {
            self.bookmarks.insert(key);
            Some(true)
        }
    }
    fn bookmark_rows(&self) -> Vec<(String, String)> {
        self.bookmarks.iter().cloned().collect()
    }
    /// Accordion mode: fold every space except `keep`.
    /// No-op in manual mode.
    fn accordion_apply(&mut self, snap: &hc::Snapshot, keep: &SpaceId) {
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
    fn apply_space_fold_cfg(
        &mut self,
        cfg: &config::Config,
        snap: &hc::Snapshot,
    ) {
        self.space_fold = cfg.space_fold;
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
    fn toggle_space_fold(&mut self, snap: &hc::Snapshot, id: &SpaceId) -> Option<(usize, bool)> {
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
    fn set_selected_space_fold(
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
    fn select_space(&mut self, snap: &hc::Snapshot, id: &SpaceId) -> Option<SpaceId> {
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
    fn start_space_rename(&mut self, snap: &hc::Snapshot, id: &SpaceId, fresh: bool) -> bool {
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
    fn start_focused_rename(&mut self, snap: &hc::Snapshot) -> String {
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
    fn start_tab_rename(&mut self) -> bool {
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
    fn name_picker_rows(&self, snap: &hc::Snapshot) -> [String; 3] {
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
    fn pane_picker_rows(&self, snap: &hc::Snapshot) -> Vec<String> {
        let Some((move_mode, _)) = self.pane_picker else { return Vec::new() };
        if move_mode {
            let mut rows: Vec<String> = self.tabs.iter().enumerate()
                .filter(|(i, _)| *i != self.active_tab)
                .map(|(_, t)| format!("move to tab: {}", t.name)).collect();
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
    fn activate_pane_picker(&mut self, snap: &hc::Snapshot, sel: usize) -> String {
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
            let targets: Vec<usize> = self.tabs.iter().enumerate()
                .filter(|(i, _)| *i != self.active_tab).map(|(i, _)| i).collect();
            // Remove from current layout (move only).
            self.save_tab(snap);
            if let Some(tree) = &mut self.split {
                tree.remove(&addr);
                if matches!(self.split, Some(PaneTree::Leaf(_))) { self.split = None; }
            }
            self.save_tab(snap);
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if tab.selected_address.as_deref() == Some(&addr) {
                    tab.selected_address = tab.split.as_ref()
                        .and_then(|tr| tr.terminals().into_iter().next());
                }
            }
            if sel >= targets.len() {
                let mut tab = TabState::new("tab");
                tab.selected_address = Some(addr.clone());
                self.tabs.push(tab);
                self.reorder_tabs();
                let idx = self.tabs.iter().position(|t| t.selected_address.as_deref() == Some(&addr) && t.pin.is_none()).unwrap_or(self.active_tab);
                self.active_tab = idx;
                self.load_tab(snap);
                if let Some(i) = snap.terminals.iter().position(|t| t.address == addr) {
                    self.selected = i;
                }
                self.enter_type(snap);
                return format!("moved {addr} to new tab");
            }
            let idx = targets[sel];
            // Add to target layout beside its focus, once.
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
    fn drop_drag(&mut self, snap: &hc::Snapshot, addr: &str, target: &str, zone: &str) -> String {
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
    fn activate_name_picker(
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
    fn start_current_space_rename(&mut self, snap: &hc::Snapshot) -> bool {
        match self.shown_space(snap) {
            Some(id) => self.start_space_rename(snap, &id, false),
            None => false,
        }
    }
    /// Current machine id: shown space's machine, else
    /// the selected terminal's, else local.
    fn current_machine(&self, snap: &hc::Snapshot) -> String {
        self.shown_space(snap)
            .map(|id| id.machine)
            .unwrap_or_else(|| "local".into())
    }
    /// Spaces of one machine, sidebar order.
    fn spaces_in_machine(&self, snap: &hc::Snapshot, machine: &str) -> Vec<SpaceInfo> {
        self.spaces(snap)
            .into_iter()
            .filter(|sp| sp.id.machine == machine)
            .collect()
    }
    /// Machines that have at least one space (a terminal
    /// to land on), sidebar hierarchy order. Empty
    /// machines stay reachable via Alt+Shift+1..9 / m.
    fn machines_with_spaces(&self, snap: &hc::Snapshot) -> Vec<String> {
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
    fn cycle_space(&mut self, snap: &hc::Snapshot, forward: bool) -> Option<SpaceId> {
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
    fn cycle_machine_direction(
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
    fn clear_sidebar_filter(&mut self) -> bool {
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
    fn visible_terminals(&self, snap: &hc::Snapshot) -> Vec<usize> {
        self.visible_terminals_fold(snap, true)
    }
    /// As `visible_terminals`; `respect_fold` false lists
    /// folded machines'/spaces' terminals too (accordion
    /// j/k crosses into a folded space and unfolds it,
    /// refs #311 C; nearest-neighbour stepping).
    fn visible_terminals_fold(&self, snap: &hc::Snapshot, respect_fold: bool) -> Vec<usize> {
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
    fn select_visible(&mut self, snap: &hc::Snapshot, forward: bool) {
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
    fn machine_detail(&self, snap: &hc::Snapshot) -> Option<String> {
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
    fn sync_input_draft(&mut self, snap: &hc::Snapshot) {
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
    /// (refs #427): every restored tab starts at the
    /// default; later per-tab toggles are session-only.
    /// Config reload updates only the default for new
    /// tabs (see ReloadConfig), never a live tab's flag.
    fn apply_stack_cfg(&mut self, cfg: &config::Config) {
        self.stack_default = cfg.stack_default;
        self.stack = cfg.stack_default;
        for tab in &mut self.tabs {
            tab.stack = cfg.stack_default;
        }
    }
    /// Record the active tab's last in-tree focus
    /// (refs #630). Cheap no-op unless selection is
    /// inside the tree and changed; called per frame
    /// and on save, so focus is captured before
    /// selection ever leaves the tree.
    fn note_tree_focus(&mut self, snap: &hc::Snapshot) {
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
    fn save_tab(&mut self, snap: &hc::Snapshot) {
        self.note_tree_focus(snap);
        let addr = self.selected_address(snap);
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
            tab.focus_pane = self.focus_pane;
        }
    }
    fn load_tab(&mut self, snap: &hc::Snapshot) {
        let mut tab = self.tabs[self.active_tab].clone();
        self.input = tab.input.clone();
        self.input_cursor = tab.input_cursor;
        self.input_drafts = tab.input_drafts.clone();
        self.input_owner = tab.input_owner.clone();
        self.split = tab.split.clone();
        self.stack = tab.stack;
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
    /// prefix+1..9). False if out of range, or already
    /// active with nothing to restore (refs #639).
    fn switch_tab(&mut self, idx: usize, snap: &hc::Snapshot) -> bool {
        self.tab_restore_notice = None;
        if idx >= self.tabs.len() {
            return false;
        }
        if idx == self.active_tab {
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
    fn tab_switch_label(&mut self) -> String {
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
    fn split_landing(&self, target: &str) -> (PaneTree, bool) {
        match self.split_home_tab(target) {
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
        }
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
    fn prepare_split(&mut self, snap: &hc::Snapshot, target: &str) {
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
        if let Some(i) = snap.terminals.iter().position(|t| t.address == target) {
            self.selected = i;
        }
        self.zoom = None;
    }
    fn cycle_tab(&mut self, forward: bool, snap: &hc::Snapshot) -> bool {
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
    /// tab starts at the stack default (refs #427).
    fn new_tab(&mut self, name: &str, snap: &hc::Snapshot) {
        self.save_tab(snap);
        let mut tab = TabState::new(name);
        tab.stack = self.stack_default;
        self.tabs.push(tab);
        // A fresh tab starts with no drafts (#104); the previous tab's
        // drafts were stashed by `save_tab` above.
        self.input_drafts.clear();
        self.input_owner = None;
        self.active_tab = self.tabs.len() - 1;
        self.input.clear();
        self.input_cursor = 0;
        self.split = None;
        self.stack = self.stack_default;
        self.focus_pane = FocusPane::Pane;
        self.reorder_tabs();
    }
    /// Close the active tab (prefix+x with no split,
    /// menu remove-only, unpin). The main anchor is
    /// unremovable and the last tab stays (refs #640):
    /// returns false so the caller can say so honestly.
    /// A flagged/pinned tab named "main" closes as
    /// before — only the anchor is guarded.
    fn close_tab(&mut self, snap: &hc::Snapshot) -> bool {
        if self.tabs.len() < 2
            || self.tabs.get(self.active_tab).is_some_and(is_main_anchor)
        {
            return false;
        }
        self.tabs.remove(self.active_tab);
        self.active_tab = self.active_tab.min(self.tabs.len() - 1);
        self.reorder_tabs();
        self.load_tab(snap);
        true
    }
    /// All pinned tabs, in tab order (for persistence).
    fn pinned_tabs(&self) -> Vec<config::PinnedTab> {
        self.tabs.iter().filter_map(|t| t.pin.clone()).collect()
    }
    /// Persisted tabs/layouts (refs #497 slice 3):
    /// every non-main tab, name/focus/stack/tree/pin.
    /// Main stays anchored, follows sidebar.
    fn layout_tabs(&mut self, snap: &hc::Snapshot) -> Vec<config::LayoutTab> {
        self.save_tab(snap);
        self.tabs.iter()
            .filter(|t| !is_main_anchor(t))
            .map(|t| config::LayoutTab {
                name: t.name.clone(),
                // Persisted selection is in-tree for
                // layout tabs, the pin for pin tabs
                // (refs #639 F3); plain tabs unchanged.
                selected: match (&t.pin, &t.split) {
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
                },
                stack: t.stack,
                split: t.split.as_ref().map(|tr| tr.to_json()),
                pin: t.pin.clone(),
                flagged: t.flagged,
            })
            .collect()
    }
    fn restore_layout_tabs(&mut self, cfg: &config::Config) {
        if cfg.layout_tabs.is_empty() {
            self.restore_pins(cfg);
            return;
        }
        for lt in &cfg.layout_tabs {
            let mut tab = match &lt.pin {
                Some(pin) => TabState::pinned(pin.clone()),
                None => TabState::new(&lt.name),
            };
            tab.name = lt.name.clone();
            tab.selected_address = lt.selected.clone();
            tab.stack = lt.stack;
            tab.split = lt.split.as_ref().and_then(PaneTree::from_json);
            tab.flagged = lt.flagged;
            // Persisted stranded selection repaired on
            // load (refs #639 F3): pin rows land on the
            // pin, layout rows in-tree (first leaf;
            // load_tab then falls to the first live
            // leaf). A plain main row is exempt.
            if let Some(pin) = &tab.pin {
                tab.selected_address = Some(pin.address.clone());
            } else if !(tab.name == "main" && !tab.flagged) {
                if let Some(tree) = &tab.split {
                    if !tab
                        .selected_address
                        .as_ref()
                        .is_some_and(|a| tree.contains(a))
                    {
                        tab.selected_address =
                            Some(tree.terminals()[0].clone());
                    }
                }
            }
            self.tabs.push(tab);
        }
        self.reorder_tabs();
    }
    /// Panes a tab references: split leaves, else
    /// pin/selected address. Once per layout.
    fn tab_panes(tab: &TabState) -> Vec<String> {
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
    fn close_plan(&self, idx: usize) -> Option<(Vec<String>, Vec<String>)> {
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
    fn refresh_gone_panes(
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
    fn reconcile_gone_panes(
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
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.split = self.split.clone();
        }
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
    fn entry_unavailable(&self, t: &hc::Entry) -> bool {
        t.status.as_deref() == Some("unavailable")
            || self.attach_unavailable.as_deref() == Some(t.address.as_str())
    }
    /// Selected pane is unavailable (refs #638).
    fn selected_unavailable(&self, snap: &hc::Snapshot) -> bool {
        snap.terminals
            .get(self.selected)
            .is_some_and(|t| self.entry_unavailable(t))
    }
    /// Remove `addr` from every layout (refs #638):
    /// all tab trees (active mirror included) and
    /// stale selected addresses. Pin tabs stay: a
    /// pinned pane that is gone remains an honest
    /// unavailable pin, never silently dropped.
    fn remove_pane_from_every_layout(&mut self, addr: &str) {
        for tab in &mut self.tabs {
            if tab.pin.is_none() {
                if let Some(tree) = &mut tab.split {
                    tree.remove(addr);
                    if tree.pane_count() <= 1 {
                        tab.split = None;
                    }
                }
                if tab.selected_address.as_deref() == Some(addr) {
                    tab.selected_address = None;
                }
            }
        }
        if let Some(tree) = &mut self.split {
            tree.remove(addr);
            if tree.pane_count() <= 1 {
                self.split = None;
            }
        }
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            if tab.pin.is_none() {
                tab.split = self.split.clone();
            }
        }
    }
    /// Explicit unavailable-slot removal (refs #638):
    /// the slot leaves every layout, the entry leaves
    /// the snapshot, and focus follows the #629
    /// neighbour rule when the slot was selected
    /// (previous remaining pane, same tab/space).
    /// Closing a non-selected slot never moves focus.
    /// Returns the honest status line.
    fn close_unavailable_slot(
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
            if idx != self.active_tab && tab.pin.is_none() {
                if let Some(tree) = &mut tab.split {
                    tree.remove(addr);
                    if tree.pane_count() <= 1 {
                        tab.split = None;
                    }
                }
                if tab.selected_address.as_deref() == Some(addr) {
                    tab.selected_address = None;
                }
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
    /// Unavailable slots (refs #497): split leaves
    /// whose pane is gone get an honest placeholder
    /// entry, remove-only, never respawned/replaced.
    fn sync_unavailable_slots(&self, snap: &mut hc::Snapshot) {
        let mut missing: Vec<String> = Vec::new();
        for tab in &self.tabs {
            if let Some(tree) = &tab.split {
                for addr in tree.terminals() {
                    if !snap.terminals.iter().any(|t| t.address == addr)
                        && !missing.contains(&addr) {
                        missing.push(addr);
                    }
                }
            }
        }
        if let Some(tree) = &self.split {
            for addr in tree.terminals() {
                if !snap.terminals.iter().any(|t| t.address == addr)
                    && !missing.contains(&addr) {
                    missing.push(addr);
                }
            }
        }
        for addr in missing {
            let mut e = hc::starting_entry(
                &addr, "unavailable", None, None, None, None);
            e.address = addr.clone();
            e.label = format!("{addr} unavailable");
            e.detail = "unavailable".into();
            e.status = Some("unavailable".into());
            e.output = vec![
                "pane unavailable \u{2014} gone, never replaced".into(),
                "prefix+x removes this slot only".into(),
            ];
            snap.terminals.push(e);
        }
    }
    /// Stable tab order: pins + flagged layouts left,
    /// then other tabs, main rightmost; active identity
    /// preserved. Numbers are positions, so
    /// prefix/Alt+digit follows display (left group
    /// first, main last).
    fn reorder_tabs(&mut self) {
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
        let old = std::mem::take(&mut self.tabs);
        self.tabs = order.into_iter().map(|i| old[i].clone()).collect();
        self.active_tab = new_active;
    }
    /// Machine-qualified pin match: same
    /// address on two machines must not cross-match.
    fn pin_matches(&self, snap: &hc::Snapshot, pin: &config::PinnedTab, t: &hc::Entry) -> bool {
        t.address == pin.address
            && terminal_space_id(snap, t).machine == pin.machine
    }
    /// Restore persisted pins as tabs before `main`
    /// (slice 2). Active tab stays main; a pin
    /// whose pane is gone still gets its tab
    /// (unavailable state), never silently dropped.
    fn restore_pins(&mut self, cfg: &config::Config) {
        for pin in &cfg.pinned_tabs {
            if !self.tabs.iter().any(|t| {
                t.pin.as_ref().is_some_and(|p| {
                    p.address == pin.address
                        && p.machine == pin.machine
                })
            }) {
                self.tabs.push(TabState::pinned(pin.clone()));
            }
        }
        self.reorder_tabs();
    }
    /// Active tab's pin when its pane is absent from the
    /// snapshot (machine offline / pane gone): the tab
    /// stays, honestly unavailable, and reconnects by
    /// address when the pane returns.
    fn pin_unavailable(&self, snap: &hc::Snapshot) -> Option<config::PinnedTab> {
        let pin = self.tabs.get(self.active_tab)?.pin.clone()?;
        (!snap.terminals.iter().any(|t| self.pin_matches(snap, &pin, t))).then_some(pin)
    }
    /// Leaving a pinned tab by selecting another pane
    /// (sidebar j/k/click, space switch, Alt jump,
    /// needs-you click) moves to the first non-pin tab
    /// with that pane selected, so the tab highlight
    /// follows the pane instead of staying on the old
    /// pin (refs #402). An unavailable pin stays while
    /// merely viewed (selection is only the fallback
    /// index), but selecting another pane leaves it.
    fn sync_pin_tab_selection(&mut self, snap: &hc::Snapshot) -> bool {
        self.leave_pin_tab(snap, false)
    }
    /// Explicit pick (sidebar terminal/space click,
    /// needs-you jump): leave the pinned tab for the
    /// picked pane even when it is the fallback
    /// selection an unavailable pin was showing.
    fn force_leave_pin_tab(&mut self, snap: &hc::Snapshot) -> bool {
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
        let target = match self.tabs.iter().position(|t| t.pin.is_none()) {
            Some(i) => i,
            None => {
                // Main is leftmost.
                self.tabs.insert(0, TabState::new("main"));
                0
            }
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
    fn toggle_pin(&mut self, snap: &hc::Snapshot) -> String {
        if self.tabs[self.active_tab].pin.is_some() {
            let label = self.tabs[self.active_tab].name.clone();
            if self.tabs.len() > 1 {
                self.close_tab(snap);
            } else {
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
        self.tabs.push(TabState::pinned(pin));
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
    fn flag_action_label(&self) -> String {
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
    /// no duplicate. Single pane: pin as before.
    fn toggle_flag(&mut self, snap: &hc::Snapshot) -> String {
        if self.space_stack.is_some() {
            return "space stack is view-only \u{2014} ~ exits before flagging".into();
        }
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
    fn commit_flag_layout(&mut self, snap: &hc::Snapshot, name: &str) -> String {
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
        let mut tab = TabState::new(name);
        tab.flagged = true;
        tab.split = self.split.clone();
        tab.stack = self.stack;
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
    fn tab_label(&self) -> String {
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
    fn focused(&self) -> bool {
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
    fn mode(&self, snap: &hc::Snapshot) -> InputMode {
        if self.locked {
            InputMode::Type
        } else if self.focused() {
            self.pane_mode(snap)
        } else {
            InputMode::Command
        }
    }
    /// Plain keys reach the pane program right now.
    fn typing(&self, snap: &hc::Snapshot) -> bool {
        self.focused() && self.mode(snap) == InputMode::Type
    }
    fn set_selected_mode(&mut self, snap: &hc::Snapshot, mode: InputMode) {
        if let Some(t) = snap.terminals.get(self.selected) {
            self.pane_modes.insert(t.address.clone(), mode);
        }
    }
    fn set_pane_mode(&mut self, address: &str, mode: InputMode) {
        self.pane_modes.insert(address.to_string(), mode);
    }
    /// i/Enter/click-in/spawn landing: focus the selected
    /// pane in TYPE. False when there is no pane to type in.
    fn enter_type(&mut self, snap: &hc::Snapshot) -> bool {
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
    fn enter_command(&mut self, snap: &hc::Snapshot) {
        // Navigation/prefix/COMMAND actions never erase
        // the agent writer; hand-back is explicit.
        if self.pane_mode(snap) != InputMode::Handover {
            self.set_selected_mode(snap, InputMode::Command);
        }
    }
    fn handover(&self, snap: &hc::Snapshot) -> bool {
        self.pane_mode(snap) == InputMode::Handover
    }
    /// prefix+o toggle. Returns status message.
    fn toggle_handover(&mut self, snap: &hc::Snapshot) -> String {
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
    fn land_command(&mut self, snap: &hc::Snapshot) {
        self.focus_pane = FocusPane::Pane;
        self.enter_command(snap);
        self.reconcile_zoom();
    }
    /// Capture the rename return point once (the action
    /// route captures before the editor opens, so the
    /// pre-prefix mode survives; direct routes capture
    /// here).
    fn capture_rename_return(&mut self, snap: &hc::Snapshot) {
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
    fn restore_rename_return(&mut self, snap: &hc::Snapshot) {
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
    fn focus(&mut self, count: usize) -> bool {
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
    fn unfocus(&mut self) -> bool {
        self.unfocus_to(true, true)
    }
    /// Start Focus = Pane when a terminal exists, Sidebar
    /// when none; start mode COMMAND (refs #525 slice 1).
    #[cfg(test)]
    fn start_focus(&mut self, sidebar_visible: bool, count: usize) {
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
    fn start_focus_pref(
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
    fn focus_spatial(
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
    fn unfocus_to(&mut self, sidebar_visible: bool, mod_shown: bool) -> bool {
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
    fn cycle_focus(&mut self, forward: bool, count: usize) {
        self.cycle_focus_sidebar(forward, count, true, true)
    }
    fn cycle_focus_sidebar(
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
    fn type_char(&mut self, c: char) {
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
    fn paste(&mut self, text: &str) -> (usize, bool) {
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
    fn backspace(&mut self) {
        if self.focused() && self.input_cursor > 0 {
            self.clamp_cursor();
            self.input_cursor -= 1;
            let at = self.cursor_byte();
            self.input.remove(at);
        }
    }
    fn delete(&mut self) {
        if self.focused() {
            self.clamp_cursor();
            let at = self.cursor_byte();
            if at < self.input.len() {
                self.input.remove(at);
            }
        }
    }
    fn move_cursor(&mut self, delta: i32) {
        if self.focused() {
            self.clamp_cursor();
            self.input_cursor =
                (self.input_cursor as i32 + delta).clamp(0, self.input.chars().count() as i32)
                    as usize;
        }
    }
    fn cursor_home(&mut self) {
        if self.focused() {
            self.input_cursor = 0;
        }
    }
    fn cursor_end(&mut self) {
        if self.focused() {
            self.input_cursor = self.input.chars().count();
        }
    }
    /// Ctrl+U: clear the line. Ctrl+K: kill to end.
    /// Ctrl+W: delete the word before the cursor.
    fn kill_line(&mut self) {
        if self.focused() {
            self.input.clear();
            self.input_cursor = 0;
        }
    }
    fn kill_to_end(&mut self) {
        if self.focused() {
            self.clamp_cursor();
            let at = self.cursor_byte();
            self.input.truncate(at);
        }
    }
    fn delete_word_before(&mut self) {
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
    fn move_word(&mut self, forward: bool) {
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
    fn delete_word_after(&mut self) {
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
    fn submit(&mut self) -> Option<String> {
        if !self.focused() {
            return None;
        }
        self.input_cursor = 0;
        Some(std::mem::take(&mut self.input))
    }
}

/// Mouse text selection over the rendered frame. `anchor` is
/// where the left button went down, `head` where it is now (or
/// was released). A press+release on the same cell is a click
/// (button dispatch, as before); any movement is a drag-select
/// and must not trigger the button under the press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Selection {
    anchor: (u16, u16),
    head: (u16, u16),
    /// Interior of the pane the drag started in (#60):
    /// highlight/copy never cross its border. None = whole
    /// frame (unit tests / legacy paths).
    bounds: Option<ratatui::layout::Rect>,
    /// Press started in the terminal output area: copy may
    /// use the full-width-row wrap heuristic there (never
    /// in sidebar/mod/chrome, where a full row is a label).
    terminal: bool,
    /// Shift held at press inside the output area: bounds
    /// span all split panes (#350). Plain press stays in
    /// the starting pane (#304); mode latches at press.
    cross_pane: bool,
}

impl Selection {
    fn is_drag(&self) -> bool {
        // A real mouse often drifts a cell between press and
        // release; that is still a click, not a text drag.
        // Only movement beyond one cell selects text (#59).
        self.anchor.0.abs_diff(self.head.0) > 1
            || self.anchor.1.abs_diff(self.head.1) > 1
    }
    fn clamp_point(&self, pt: (u16, u16)) -> (u16, u16) {
        match self.bounds {
            Some(b) if b.width > 0 && b.height > 0 => (
                pt.0.clamp(b.x, b.x + b.width - 1),
                pt.1.clamp(b.y, b.y + b.height - 1),
            ),
            _ => pt,
        }
    }
    /// (start, end) in reading order, so dragging up/left
    /// works; both ends clamped to the starting pane (#60).
    fn ordered(&self) -> ((u16, u16), (u16, u16)) {
        let anchor = self.clamp_point(self.anchor);
        let head = self.clamp_point(self.head);
        if (anchor.1, anchor.0) <= (head.1, head.0) {
            (anchor, head)
        } else {
            (head, anchor)
        }
    }
    /// Inclusive x-range selected on row `y` of a `width`-wide
    /// frame, or None if the row is outside the selection.
    /// First/last rows are partial; middle rows are full width.
    fn row_range(&self, y: u16, width: u16) -> Option<(u16, u16)> {
        if width == 0 {
            return None;
        }
        let ((sx, sy), (ex, ey)) = self.ordered();
        if y < sy || y > ey {
            return None;
        }
        // Middle rows span the starting pane's interior,
        // not the whole frame (#60).
        let (lo, hi) = match self.bounds {
            Some(b) if b.width > 0 => (b.x, (b.x + b.width - 1).min(width - 1)),
            _ => (0, width - 1),
        };
        Some(match (y == sy, y == ey) {
            (true, true) => (sx.clamp(lo, hi), ex.clamp(lo, hi)),
            (true, false) => (sx.clamp(lo, hi), hi),
            (false, true) => (lo, ex.clamp(lo, hi)),
            (false, false) => (lo, hi),
        })
    }
}

/// Soft-wrap map for the attached pane interior, captured
/// in draw() from the same frame copy extracts from: which
/// visual rows continue onto the next row with no hard line
/// break between them. The frame buffer alone cannot tell a
/// wrapped logical line from separate lines, so without this
/// a wrapped line copies with inserted newlines that were
/// not in the original content.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SelectionWrap {
    area: ratatui::layout::Rect,
    /// One flag per row of `area`, top to bottom.
    wrapped: Vec<bool>,
}

impl SelectionWrap {
    /// Row `y` (selected through `x1`, next row selected from
    /// `next_x0`) continues onto the next row: the grid says
    /// it wraps, and the selection covers the seam. One cell
    /// of tolerance each side: selection bounds inset every
    /// border, while draw drops borderless outer edges, so
    /// bounds and grid area can differ by a column at the
    /// screen edge (and in zoom) without any grid cell
    /// between the selected spans going unselected. A
    /// selection in another pane/dock is further away than
    /// that and never joins.
    fn continues(&self, y: u16, x1: u16, next_x0: u16) -> bool {
        self.area.width > 0
            && y >= self.area.y
            && y < self.area.y + self.area.height
            && self
                .wrapped
                .get((y - self.area.y) as usize)
                .copied()
                .unwrap_or(false)
            && x1 + 1 >= self.area.x + self.area.width - 1
            && next_x0 <= self.area.x + 1
    }
}

/// Extract the selected text from a rendered buffer: symbols in
/// reading order, trailing spaces trimmed per hard line, hard
/// lines joined with `\n`. Rows the attached grid marks as
/// soft-wrapped join with no newline and no trimming, so a
/// wrapped logical line copies as the original single line.
/// The grid only knows wraps it streamed itself — attach
/// repaint and split-resize reflow lose the flags — so in a
/// terminal pane a row filled to the pane's right edge with
/// non-space, followed by a row starting non-space at the
/// left edge, also joins (the usual terminal heuristic; a
/// hard line exactly filling the pane width joins too, the
/// documented tradeoff). Sidebar/mod/chrome keep one newline
/// per visual row. Wide-char continuation cells (skip)
/// contribute nothing, so no space is invented after a wide
/// glyph.
fn selection_text(
    buffer: &ratatui::buffer::Buffer,
    sel: &Selection,
    wrap: Option<&SelectionWrap>,
    interiors: Option<&[ratatui::layout::Rect]>,
) -> String {
    let area = buffer.area;
    let ((_, sy), (_, ey)) = sel.ordered();
    // (row, x0, x1, raw text) per selected visual row.
    let mut rows: Vec<(u16, u16, u16, String)> = Vec::new();
    for y in sy..=ey.min(area.height.saturating_sub(1)) {
        let Some((x0, x1)) = sel.row_range(y, area.width) else {
            continue;
        };
        let mut line = String::new();
        if sel.cross_pane {
            // Cross-pane (#350): only pane-interior cells
            // copy — internal border columns and pane title
            // rows are not clipboard noise. Segments on one
            // visual row join with a single space; a row
            // with no selected interior cells adds nothing.
            let Some(interiors) = interiors else {
                continue;
            };
            let mut segment = String::new();
            let mut prev_x: Option<u16> = None;
            for x in x0..=x1 {
                let inside = interiors.iter().any(|r| {
                    x >= r.x && x < r.x + r.width
                        && y >= r.y && y < r.y + r.height
                });
                if !inside {
                    continue;
                }
                if prev_x.is_some_and(|px| x > px + 1) {
                    let seg = segment.trim_end();
                    if !seg.is_empty() {
                        if !line.is_empty() {
                            line.push(' ');
                        }
                        line.push_str(seg);
                    }
                    segment.clear();
                }
                let cell = &buffer[(area.x + x, area.y + y)];
                if !cell.skip {
                    segment.push_str(cell.symbol());
                }
                prev_x = Some(x);
            }
            if prev_x.is_none() {
                continue;
            }
            let seg = segment.trim_end();
            if !seg.is_empty() {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(seg);
            }
        } else {
            for x in x0..=x1 {
                let cell = &buffer[(area.x + x, area.y + y)];
                if !cell.skip {
                    line.push_str(cell.symbol());
                }
            }
        }
        rows.push((y, x0, x1, line));
    }
    // Trailing blank rows are frame padding, not content;
    // a blank row in the middle is an original empty line.
    while rows
        .last()
        .is_some_and(|(_, _, _, l)| l.trim_end().is_empty())
    {
        rows.pop();
    }
    let mut text = String::new();
    for (i, (y, x0, x1, line)) in rows.iter().enumerate() {
        let next = rows.get(i + 1);
        let continues = next.is_some_and(|(ny, nx0, nx1, nline)| {
            *ny == y + 1
                && ((wrap.is_some_and(|w| w.continues(*y, *x1, *nx0))
                        && (!sel.cross_pane
                            || wrap.is_some_and(|w| {
                                *x0 >= w.area.x
                                    && *x1 < w.area.x + w.area.width
                                    && *nx0 >= w.area.x
                                    && *nx1 < w.area.x + w.area.width
                            })))
                    || (!sel.cross_pane
                        && sel.terminal
                        && sel.bounds.is_some_and(|b| {
                            b.width > 0
                                && *x1 == b.x + b.width - 1
                                && *nx0 == b.x
                        })
                        && line.chars().last().is_some_and(|c| c != ' ')
                        && nline.chars().next().is_some_and(|c| c != ' ')))
        });
        if continues {
            // Wrapped row: keep every cell exactly as drawn,
            // join straight onto the next row.
            text.push_str(line);
        } else {
            text.push_str(line.trim_end());
            if next.is_some() {
                text.push('\n');
            }
        }
    }
    text
}

/// Highlight the selection in-place (reversed video) after the
/// frame is drawn; symbols are untouched, so extraction from
/// the same buffer still yields the plain text.
fn highlight_selection(buffer: &mut ratatui::buffer::Buffer, sel: &Selection) {
    let area = buffer.area;
    let ((_, sy), (_, ey)) = sel.ordered();
    for y in sy..=ey.min(area.height.saturating_sub(1)) {
        let Some((x0, x1)) = sel.row_range(y, area.width) else {
            continue;
        };
        for x in x0..=x1 {
            buffer[(area.x + x, area.y + y)].modifier.insert(Modifier::REVERSED);
        }
    }
}

/// OSC 52 clipboard-set escape. Terminal support varies (some
/// terminals disable it, tmux needs `set-clipboard on`); the
/// status bar reports the copy, Shift+drag is the fallback.
fn osc52_copy(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", graphics::base64_encode(text.as_bytes()))
}

/// Copy the selection from the last rendered frame to the
/// clipboard via OSC 52. Returns the status-bar message.
/// Takes the frame buffer captured inside the draw closure:
/// after `Terminal::draw` returns, ratatui has swapped buffers
/// and `current_buffer_mut()` is the reset next frame, not the
/// one on screen.
fn copy_selection(
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<Stdout>>,
    frame: Option<&ratatui::buffer::Buffer>,
    wrap: Option<&SelectionWrap>,
    interiors: Option<&[ratatui::layout::Rect]>,
    sel: &Selection,
) -> String {
    let text = frame
        .map(|b| selection_text(b, sel, wrap, interiors))
        .unwrap_or_default();
    let chars = text.chars().count();
    let backend = terminal.backend_mut();
    let _ = backend.write_all(osc52_copy(&text).as_bytes());
    let _ = backend.flush();
    format!("copied {chars} chars (OSC 52)")
}

/// Open an https URL in the default browser (validated by
/// ratatui-shell). `$HERDR_RTUI_OPEN_CMD` overrides the opener
/// (tests / headless); never goes through a shell — Windows
/// uses rundll32/FileProtocolHandler, not `cmd /C start`
/// (#87, see ratatui_shell::open_url_command).
fn open_url(url: &str) -> Result<(), String> {
    ratatui_shell::validate_open_url(url)?;
    let override_cmd = std::env::var("HERDR_RTUI_OPEN_CMD").ok();
    let (prog, args) = ratatui_shell::open_url_command(
        std::env::consts::OS,
        url,
        override_cmd.as_deref(),
    );
    let mut cmd = std::process::Command::new(prog);
    cmd.args(args);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("open browser failed: {e}"))
}

/// Copy + open the prefilled report-issue URL for this
/// session (diagnostics included, home redacted). Shared by
/// the ≡ menu item and any mod button with action
/// `report_issue` (tab-bar button removed, refs #398).
fn report_issue_effects(
    args: &Args,
    snap: &hc::Snapshot,
) -> Vec<ratatui_shell::HostEffect> {
    let home = std::env::var("HOME").ok();
    let url = report_issue_url(&report_markdown(args, snap, home.as_deref()));
    vec![
        ratatui_shell::HostEffect::CopyText(url.clone()),
        ratatui_shell::HostEffect::OpenUrl(url),
    ]
}

/// Rate limit + coalescing for `herdr.notify`: at most one
/// shown notification per window; extras are counted and
/// reported on the next admitted one, never queued to spam
/// later. Pure (clock injected) for tests.
#[derive(Default)]
struct NotifyLimiter {
    last_shown: Option<std::time::Instant>,
    coalesced: u32,
}

const NOTIFY_WINDOW: std::time::Duration = std::time::Duration::from_secs(2);

impl NotifyLimiter {
    /// Some(status) if this notification is shown now.
    fn admit(
        &mut self,
        title: &str,
        body: &str,
        now: std::time::Instant,
    ) -> Option<String> {
        if let Some(last) = self.last_shown {
            if now.duration_since(last) < NOTIFY_WINDOW {
                self.coalesced = self.coalesced.saturating_add(1);
                return None;
            }
        }
        self.last_shown = Some(now);
        let text = match (title.is_empty(), body.is_empty()) {
            (false, false) => format!("{title} — {body}"),
            (false, true) => title.to_string(),
            _ => body.to_string(),
        };
        let extra = if self.coalesced > 0 {
            format!(" (+{} coalesced)", self.coalesced)
        } else {
            String::new()
        };
        self.coalesced = 0;
        Some(format!("notify: {text}{extra}"))
    }
}

/// Bell + OSC 9 desktop notification. Mod text is stripped
/// of control characters so it cannot inject escapes.
fn osc9_notify(title: &str, body: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .to_string()
    };
    let (title, body) = (clean(title), clean(body));
    let text = match (title.is_empty(), body.is_empty()) {
        (false, false) => format!("{title}: {body}"),
        (false, true) => title,
        _ => body,
    };
    format!("\x07\x1b]9;{text}\x07")
}

/// Execute host effects queued by a mod: copy via OSC 52,
/// open https URLs, notify via status + bell/OSC 9
/// (rate-limited). Returns (status message, quit requested):
/// a mod `cx.quit()` must reach the loop at every call site,
/// never be swallowed as a status line.
fn execute_effects(
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<Stdout>>,
    effects: Vec<ratatui_shell::HostEffect>,
    notify_limiter: &mut NotifyLimiter,
) -> (Option<String>, bool) {
    let mut msgs = Vec::new();
    let mut quit = false;
    for effect in effects {
        match effect {
            ratatui_shell::HostEffect::CopyText(text) => {
                let chars = text.chars().count();
                let backend = terminal.backend_mut();
                let _ = backend.write_all(osc52_copy(&text).as_bytes());
                let _ = backend.flush();
                msgs.push(format!("copied {chars} chars (OSC 52)"));
            }
            ratatui_shell::HostEffect::OpenUrl(url) => match open_url(&url) {
                Ok(()) => msgs.push("opened issue page in browser".into()),
                Err(e) => msgs.push(e),
            },
            ratatui_shell::HostEffect::Notify { title, body } => {
                if let Some(msg) = notify_limiter.admit(
                    &title,
                    &body,
                    std::time::Instant::now(),
                ) {
                    let backend = terminal.backend_mut();
                    let _ = backend
                        .write_all(osc9_notify(&title, &body).as_bytes());
                    let _ = backend.flush();
                    msgs.push(msg);
                }
            }
            // Overlay effects (#192) need the stack + mod data;
            // the TUI loop intercepts them before this runs.
            ratatui_shell::HostEffect::OpenOverlay { .. }
            | ratatui_shell::HostEffect::CloseOverlay(_) => {
                msgs.push("overlay effect outside TUI loop (dropped)".into());
            }
            ratatui_shell::HostEffect::HandoverState(state) => {
                CM_HANDOVER.store(
                    match state.as_str() {
                        "running" => 1,
                        "waiting" => 2,
                        "error" => 3,
                        _ => 0,
                    },
                    std::sync::atomic::Ordering::Relaxed,
                );
            }
            ratatui_shell::HostEffect::Quit => quit = true,
            // CloseSelf needs the issuing session (dock vs
            // overlay id); the TUI loop intercepts it.
            ratatui_shell::HostEffect::CloseSelf => {
                msgs.push("close effect outside TUI loop (dropped)".into());
            }
            // SetBadge needs the issuing session as owner
            // (#355); the TUI loop intercepts it.
            ratatui_shell::HostEffect::SetBadge(_) => {
                msgs.push("badge effect outside TUI loop (dropped)".into());
            }
            ratatui_shell::HostEffect::RunCommand { name, .. } => {
                msgs.push(format!("{name} failed: run outside TUI loop (dropped)"));
            }
            // Capture needs loop state (rect/selection/probe);
            // the TUI loop intercepts it (refs #468).
            ratatui_shell::HostEffect::XWindowCapture { .. }
            | ratatui_shell::HostEffect::XWindowStop => {
                msgs.push("x-window capture outside TUI loop (dropped)".into());
            }
        }
    }
    (
        if msgs.is_empty() { None } else { Some(msgs.join("; ")) },
        quit,
    )
}


/// Which mod session issued a host request. Deliveries are
/// dropped when the generation no longer matches (hot
/// reload / mod switch) or the overlay closed — settling a
/// fresh session's promise with an old session's result
/// would be wrong, and the dead session's promise simply
/// never settles.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RequestTarget {
    Dock { generation: u64 },
    Overlay { id: String, generation: u64 },
}

#[derive(Clone)]
struct HostRequestJob {
    target: RequestTarget,
    request: ratatui_shell::HostRequest,
    socket: Option<PathBuf>,
    live: bool,
    /// Workdir captured at submit (selected terminal cwd,
    /// else process cwd): `herdr.worktree` derives its repo
    /// from this, never from mod-supplied params.
    workdir: Option<PathBuf>,
    /// Host worktree root (settings `worktrees.directory`,
    /// else `<rtui_home>/worktrees`; empty = unconfigured).
    worktree_root: PathBuf,
    /// herdr-cm config path (host-derived): llmComplete
    /// reads providers/budgets + api_key_env refs from it.
    llm_config_path: PathBuf,
    /// Discovered hc binary for the upstream argv form
    /// `hc(args[])` (pure B, refs #417): the same binary
    /// rtui discovery resolved, never mod-supplied.
    hc_binary: Option<PathBuf>,
    /// True for `--check` jobs: upstream check loads the
    /// mod for real, `hc(args)` included.
    checking: bool,
}

/// Worktree root for `herdr.worktree`: settings
/// `worktrees.directory` wins, else `<rtui_home>/worktrees`
/// (empty when there is no rtui home — the op then errors
/// clearly instead of writing somewhere cwd-relative).
fn worktree_root(cfg: &config::Config) -> PathBuf {
    if let Some(dir) = &cfg.worktrees_directory {
        return dir.clone();
    }
    if cfg.rtui_home.as_os_str().is_empty() {
        PathBuf::new()
    } else {
        cfg.rtui_home.join("worktrees")
    }
}

/// herdr-cm config path: $HERDR_CM_HOME, else
/// $XDG_CONFIG_HOME/herdr-cm, else ~/.config/herdr-cm.
fn llm_config_path() -> PathBuf {
    if let Some(home) = std::env::var_os("HERDR_CM_HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join("config.toml");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("herdr-cm/config.toml");
        }
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .unwrap_or_default();
    PathBuf::from(home).join(".config/herdr-cm/config.toml")
}

struct HostRequestDone {
    target: RequestTarget,
    id: u64,
    result: Result<String, String>,
}

/// Bounded worker pool for async host requests
/// (`herdr.hc` / `herdr.worktree` / `herdr.llmComplete` /
/// `herdr.exec`):
/// 8 workers, at most 64 submitted-not-done; excess is
/// rejected immediately (delivered as an error), never
/// queued without bound. Results return on mpsc and are
/// delivered on the TUI thread (JS is single-threaded).
struct HostRequestDispatcher {
    job_tx: std::sync::mpsc::Sender<HostRequestJob>,
    done_rx: std::sync::mpsc::Receiver<HostRequestDone>,
    outstanding: usize,
}

const HOST_REQUEST_WORKERS: usize = 8;
const HOST_REQUEST_MAX_OUTSTANDING: usize = 64;
/// Serialized hc result cap before delivery to JS.
const HC_RESULT_CAP: usize = 256 * 1024;

impl HostRequestDispatcher {
    fn new() -> Self {
        let (job_tx, job_rx) =
            std::sync::mpsc::channel::<HostRequestJob>();
        let (done_tx, done_rx) =
            std::sync::mpsc::channel::<HostRequestDone>();
        let job_rx = std::sync::Arc::new(std::sync::Mutex::new(job_rx));
        for _ in 0..HOST_REQUEST_WORKERS {
            let job_rx = job_rx.clone();
            let done_tx = done_tx.clone();
            std::thread::spawn(move || loop {
                let job = {
                    let rx = match job_rx.lock() {
                        Ok(rx) => rx,
                        Err(_) => return,
                    };
                    match rx.recv() {
                        Ok(job) => job,
                        Err(_) => return,
                    }
                };
                let result = execute_host_request(&job);
                let _ = done_tx.send(HostRequestDone {
                    target: job.target,
                    id: job.request.id,
                    result,
                });
            });
        }
        HostRequestDispatcher {
            job_tx,
            done_rx,
            outstanding: 0,
        }
    }

    /// Queue one request. Err(done) = rejected immediately
    /// (over cap); the caller delivers it right away.
    fn submit(
        &mut self,
        target: RequestTarget,
        request: ratatui_shell::HostRequest,
        snap: &hc::Snapshot,
        workdir: Option<PathBuf>,
        worktree_root: PathBuf,
        llm_config_path: PathBuf,
        hc_binary: Option<PathBuf>,
    ) -> Result<(), HostRequestDone> {
        if self.outstanding >= HOST_REQUEST_MAX_OUTSTANDING {
            return Err(HostRequestDone {
                target,
                id: request.id,
                result: Err(format!(
                    "herdr.{}: too many host requests outstanding (max {HOST_REQUEST_MAX_OUTSTANDING})",
                    request.op
                )),
            });
        }
        let job = HostRequestJob {
            target: target.clone(),
            request,
            socket: snap.socket.clone(),
            live: snap.live,
            workdir,
            worktree_root,
            llm_config_path,
            hc_binary,
            checking: false,
        };
        let id = job.request.id;
        match self.job_tx.send(job) {
            Ok(()) => {
                self.outstanding += 1;
                Ok(())
            }
            Err(_) => Err(HostRequestDone {
                target,
                id,
                result: Err("herdr.hc: host request dispatcher stopped".into()),
            }),
        }
    }

    fn drain_done(&mut self) -> Vec<HostRequestDone> {
        let mut out = Vec::new();
        while let Ok(done) = self.done_rx.try_recv() {
            self.outstanding = self.outstanding.saturating_sub(1);
            out.push(done);
        }
        out
    }
}

/// Per-method timeout caps (ms): (default, max). A mod may
/// ask for less via opts.timeoutMs; asking for more is
/// clamped to the cap, never honoured past it.
fn hc_timeout_cap(method: &str) -> Option<(u64, u64)> {
    match method {
        "terminal.list" => Some((5_000, 5_000)),
        "terminal.read" => Some((2_000, 5_000)),
        "terminal.run" => Some((15_000, 15_000)),
        // Wait is the long pole (worker completion); the cap
        // matches herdr-cm's default total script budget.
        "terminal.wait" => Some((60_000, 300_000)),
        _ => None,
    }
}

/// Validate a typed hc request: allowlisted method only,
/// per-method param shape, unknown fields rejected (never
/// forwarded on a guess). Generic exec/run and unverified
/// methods (#71 machine.exec, network.invite.*,
/// terminal.run --on/machine) stay rejected.
fn validate_hc_request(
    params_json: &str,
) -> Result<(String, serde_json::Value, u64), String> {
    let v: serde_json::Value = serde_json::from_str(params_json)
        .map_err(|e| format!("herdr.hc: bad request params: {e}"))?;
    let method = v
        .get("method")
        .and_then(|m| m.as_str())
        .ok_or("herdr.hc: method is required")?
        .to_string();
    let (default_timeout, max_timeout) = hc_timeout_cap(&method)
        .ok_or_else(|| {
            format!(
                "herdr.hc({method:?}) is not allowed in herdr-rtui: typed allowlist is terminal.run, terminal.wait, terminal.read, terminal.list (unverified methods are not sent, #71)"
            )
        })?;
    let timeout_ms = v
        .get("timeout_ms")
        .and_then(|t| t.as_u64())
        .map(|t| t.clamp(1, max_timeout))
        .unwrap_or(default_timeout);
    let params = v
        .get("params")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let obj = params
        .as_object()
        .ok_or("herdr.hc: params must be an object")?;
    let reject_unknown = |allowed: &[&str]| -> Result<(), String> {
        for key in obj.keys() {
            if !allowed.contains(&key.as_str()) {
                return Err(format!(
                    "herdr.hc({method}): unknown param {key:?} rejected (allowed: {})",
                    allowed.join(", ")
                ));
            }
        }
        Ok(())
    };
    let terminal = |obj: &serde_json::Map<String, serde_json::Value>| {
        obj.get("terminal")
            .and_then(|t| t.as_str())
            .filter(|t| !t.is_empty() && t.len() <= 256)
            .map(str::to_string)
            .ok_or_else(|| {
                format!("herdr.hc({method}): params.terminal (non-empty string) is required")
            })
    };
    let string_map = |name: &str,
                      value: &serde_json::Value|
     -> Result<(), String> {
        let map = value.as_object().ok_or_else(|| {
            format!("herdr.hc({method}): params.{name} must be an object of strings")
        })?;
        if map.len() > 64 {
            return Err(format!(
                "herdr.hc({method}): params.{name} over 64 entries"
            ));
        }
        for (k, val) in map {
            if k.is_empty()
                || k.len() > 128
                || val.as_str().is_none_or(|s| s.len() > 4096)
            {
                return Err(format!(
                    "herdr.hc({method}): params.{name} entries must be short strings"
                ));
            }
        }
        Ok(())
    };
    match method.as_str() {
        "terminal.list" => reject_unknown(&[])?,
        "terminal.read" => {
            reject_unknown(&["terminal", "lines"])?;
            terminal(obj)?;
            if let Some(lines) = obj.get("lines") {
                if lines.as_u64().is_none_or(|n| n > 1000) {
                    return Err(
                        "herdr.hc(terminal.read): params.lines must be an integer 0..=1000"
                            .into(),
                    );
                }
            }
        }
        "terminal.wait" => {
            reject_unknown(&["terminal"])?;
            terminal(obj)?;
        }
        "terminal.run" => {
            // Verified shape: argv xor line, cwd/env/labels/
            // parent. `machine` (--on) is unverified (#71)
            // and rejected like any unknown field.
            reject_unknown(&["argv", "line", "cwd", "env", "labels", "parent"])?;
            match (obj.get("argv"), obj.get("line")) {
                (Some(argv), None) => {
                    let argv = argv.as_array().ok_or(
                        "herdr.hc(terminal.run): params.argv must be an array of strings",
                    )?;
                    if argv.is_empty() || argv.len() > 64 {
                        return Err(
                            "herdr.hc(terminal.run): params.argv must have 1..=64 entries"
                                .into(),
                        );
                    }
                    for arg in argv {
                        if arg.as_str().is_none_or(|s| s.len() > 4096) {
                            return Err(
                                "herdr.hc(terminal.run): params.argv entries must be strings up to 4096 chars"
                                    .into(),
                            );
                        }
                    }
                }
                (None, Some(line)) => {
                    if line.as_str().is_none_or(|s| s.is_empty() || s.len() > 8192) {
                        return Err(
                            "herdr.hc(terminal.run): params.line must be a non-empty string up to 8192 chars"
                                .into(),
                        );
                    }
                }
                _ => {
                    return Err(
                        "herdr.hc(terminal.run): exactly one of params.argv / params.line is required"
                            .into(),
                    );
                }
            }
            if let Some(cwd) = obj.get("cwd") {
                if cwd.as_str().is_none_or(|s| s.is_empty() || s.len() > 4096) {
                    return Err(
                        "herdr.hc(terminal.run): params.cwd must be a non-empty string"
                            .into(),
                    );
                }
            }
            if let Some(env) = obj.get("env") {
                string_map("env", env)?;
            }
            if let Some(labels) = obj.get("labels") {
                string_map("labels", labels)?;
            }
            if let Some(parent) = obj.get("parent") {
                if parent.as_str().is_none_or(|s| s.is_empty() || s.len() > 256) {
                    return Err(
                        "herdr.hc(terminal.run): params.parent must be a non-empty string"
                            .into(),
                    );
                }
            }
        }
        _ => unreachable!("allowlist checked above"),
    }
    Ok((method, params, timeout_ms))
}

/// Cap a serialized host-request result before delivery to
/// JS (256 KiB, hc and worktree alike). Oversize rejects,
/// never silently truncates.
fn cap_host_result(
    op: &str,
    value: &serde_json::Value,
) -> Result<String, String> {
    let json = value.to_string();
    if json.len() > HC_RESULT_CAP {
        return Err(format!(
            "herdr.{op}: result over {} KiB cap ({} bytes) — narrow the request (e.g. fewer read lines)",
            HC_RESULT_CAP / 1024,
            json.len()
        ));
    }
    Ok(json)
}

fn cap_hc_result(value: &serde_json::Value) -> Result<String, String> {
    cap_host_result("hc", value)
}

/// Execute one host request on a worker thread. Demo / no
/// socket rejects clearly; nothing is faked.
fn execute_host_request(job: &HostRequestJob) -> Result<String, String> {
    if job.request.op == "exec" {
        // Same demo/live gate as hc (also enforced in JS
        // and in exec::execute): demo never spawns. The
        // result is not put through the 256 KiB hc cap —
        // exec has its own upstream 8 MiB/stream cap.
        if !job.live {
            return Err(
                "herdr.exec is not available in demo (no live hc)"
                    .into(),
            );
        }
        let workdir = job
            .workdir
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let ctx = ratatui_shell::exec::ExecContext {
            workdir,
            live: job.live,
        };
        let result =
            ratatui_shell::exec::execute(&job.request.params, &ctx)?;
        return Ok(result.to_string());
    }
    if job.request.op == "worktree" {
        // Same demo/live gate as hc (also enforced in JS and
        // in worktree::execute): demo never touches git.
        if !job.live {
            return Err(
                "herdr.worktree is not available in demo (no live hc)"
                    .into(),
            );
        }
        let workdir = job
            .workdir
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let ctx = ratatui_shell::worktree::WorktreeContext {
            workdir,
            root: job.worktree_root.clone(),
            live: job.live,
        };
        let result = ratatui_shell::worktree::execute(
            &job.request.params,
            &ctx,
        )?;
        return cap_host_result("worktree", &result);
    }
    if job.request.op == "llmComplete" {
        if !job.live {
            return Err(
                "herdr.llmComplete is not available in demo (no live hc)"
                    .into(),
            );
        }
        let ctx = ratatui_shell::llm::LlmContext {
            config_path: job.llm_config_path.clone(),
            live: job.live,
        };
        let result =
            ratatui_shell::llm::execute(&job.request.params, &ctx)?;
        return cap_host_result("llmComplete", &result);
    }
    if job.request.op == "bundle" {
        // Same demo/live gate as exec (also enforced in JS
        // and in bundle::execute): demo never fetches or
        // writes a bundle. No 256 KiB result cap — bundle
        // read has its own 8 MiB hard cap host-side.
        if !job.live {
            return Err(
                "herdr.bundle is not available in demo (no live hc)"
                    .into(),
            );
        }
        let ctx = ratatui_shell::bundle::BundleContext {
            live: job.live,
        };
        let result =
            ratatui_shell::bundle::execute(&job.request.params, &ctx)?;
        return Ok(result.to_string());
    }
    if job.request.op != "hc" {
        return Err(format!(
            "herdr.{}: unknown host request op",
            job.request.op
        ));
    }
    // Upstream argv form (pure B, refs #417): exec the
    // discovered hc binary like herdr-app; every
    // command/flag passes through. Live TUI or --check
    // (upstream check runs real); demo/snapshot never
    // reach here (JS gate + no dispatcher there).
    let argv_form = serde_json::from_str::<serde_json::Value>(
        &job.request.params,
    )
    .ok()
    .and_then(|v| v.get("argv").cloned());
    if let Some(argv) = argv_form {
        if !job.live && !job.checking {
            return Err(
                "herdr.hc is not available in demo (no live hc)".into(),
            );
        }
        let items = argv.as_array().ok_or(
            "herdr.hc(args): args must be an array of strings",
        )?;
        if items.len() > 256 {
            return Err(
                "herdr.hc(args): args over 256 entries".into(),
            );
        }
        let mut args = Vec::new();
        for item in items {
            // Upstream strings() drops non-strings; the JS
            // binding already did, host repeats it.
            if let Some(s) = item.as_str() {
                if s.len() > 16_384 || s.contains('\0') {
                    return Err(
                        "herdr.hc(args): arg over 16384 chars or contains NUL"
                            .into(),
                    );
                }
                args.push(s.to_string());
            }
        }
        let program = job.hc_binary.as_ref().ok_or(
            "cannot run hc: no hc binary found (checked hc_path, $HC_BIN, core setting, PATH + usual install dirs, beside herdr-rtui, login-shell PATH) — install hc or set hc_path/core; herdr-rtui --debug shows the trace",
        )?;
        let result = ratatui_shell::exec::execute_hc(
            program,
            &args,
            &config::user_home(),
            job.socket.as_deref(),
        )?;
        // No 256 KiB typed cap: upstream 8 MiB/stream
        // already bounded it inside execute_hc.
        return Ok(result.to_string());
    }
    let (method, params, timeout_ms) =
        validate_hc_request(&job.request.params)?;
    if !job.live {
        return Err("herdr.hc is not available in demo (no live hc)".into());
    }
    let socket = job
        .socket
        .as_ref()
        .ok_or("herdr.hc: no hc socket (demo)")?;
    #[cfg(unix)]
    {
        let result = hc::rpc_call(socket, &method, params, timeout_ms)?;
        cap_hc_result(&result)
    }
    #[cfg(not(unix))]
    {
        let _ = (method, params, timeout_ms, socket);
        Err("herdr.hc: hc Unix-socket transport not available on this platform".into())
    }
}

/// Demo-mode submit: echo the line into the terminal's simulated
/// output so interaction is visible without a live hc.
fn demo_echo(snap: &mut hc::Snapshot, selected: usize, line: &str) {
    if let Some(term) = snap.terminals.get_mut(selected) {
        term.output.push(format!("{}{line}", shell_prompt(&term.output).0));
        term.output
            .push("(demo: line not sent — no live hc)".into());
    }
}

/// Unique shell name for a new terminal (#78): shell2,
/// shell3, … skipping names/addresses already listed.
fn unique_terminal_name(snap: &hc::Snapshot) -> String {
    let taken = |name: &str| {
        snap.terminals
            .iter()
            .any(|t| t.address == name || t.label.split_whitespace().any(|w| w == name))
    };
    let mut n = snap.terminals.len() + 1;
    loop {
        let name = format!("shell{n}");
        if !taken(&name) {
            return name;
        }
        n += 1;
    }
}

/// Demo-mode new pane (#78): append a clearly-labelled demo
/// terminal and return its index. Never sent anywhere.
#[cfg(test)]
fn demo_new_terminal(snap: &mut hc::Snapshot) -> usize {
    demo_new_terminal_in(snap, None, None, None, None)
}

/// Demo pane in a space instance (refs #459): same
/// labelled demo terminal, carrying the space identity
/// the live spawn would label, so demo prefix+n / c /
/// rename behave like live (never sent anywhere).
fn demo_new_terminal_in(
    snap: &mut hc::Snapshot,
    cwd: Option<String>,
    machine: Option<String>,
    space_id: Option<String>,
    space_name: Option<String>,
) -> usize {
    let name = unique_terminal_name(snap);
    let address = format!("demo-{name}");
    snap.terminals.push(hc::Entry {
        label: format!("{name} (demo)"),
        detail: "idle (demo, new pane)".into(),
        address,
        output: vec![
            "(demo output — no live hc)".into(),
            "(new demo pane — prefix+c/v/- in demo mode)".into(),
            "$ ".into(),
        ],
        root_cwd: cwd.clone(),
        name_override: None,
        cwd,
        status: Some("idle".into()),
        machine,
        space: space_name,
        space_id,
        read_error: None,
            foreground_name: None,
            foreground_is_root: false,
            root_pid: None,
            foreground_pid: None,
            agent_name: None,
    });
    snap.terminals.len() - 1
}

/// Split panes actually on screen, as (terminal index,
/// rect) in tree order. Invariant: the typing target
/// (selected terminal) is always visible. If selection
/// moved outside the tree (sidebar select, tab switch),
/// the selected terminal takes the whole output area and
/// the tree is kept for when selection returns to a tree
/// member — typing must never go to an invisible
/// terminal. Zooming the Pane likewise shows only the
/// focused (selected) terminal. A frame too small to give
/// every pane a bordered rect falls back to the selected
/// pane alone; the tab label still reads `main·Np`, so
/// the hidden panes are signalled, never silent, and
/// widening restores the tree. (Creating a split that
/// cannot render is refused up front: `split_refusal`.)
fn visible_panes(
    app: &App,
    snap: &hc::Snapshot,
    output: ratatui::layout::Rect,
    bordered: bool,
) -> Option<Vec<(usize, ratatui::layout::Rect)>> {
    if app.zoom == Some(FocusPane::Pane) {
        return None;
    }
    // Stack view (refs #351): only the expanded pane is a
    // pane rect; collapsed panes are title rows (drawn by
    // draw(), clicked via split_click_index), never resized
    // to one row in hc. selected_pane_inner therefore
    // claims exactly the expanded interior.
    if let Some(stack) = stack_layout(app, snap, output) {
        return Some(vec![stack.expanded]);
    }
    pane_rects(app, snap, output, bordered)
}

/// Tree pane rects ignoring zoom (spatial focus switches
/// the zoomed pane in place, so it needs the conceptual
/// layout). None when there is no tree, a leaf no longer
/// resolves, selection is outside the tree, or a pane
/// rect would be smaller than a bordered 3x3.
fn pane_rects(
    app: &App,
    snap: &hc::Snapshot,
    output: ratatui::layout::Rect,
    bordered: bool,
) -> Option<Vec<(usize, ratatui::layout::Rect)>> {
    let tree = app.split.as_ref()?;
    let selected = snap.terminals.get(app.selected)?;
    if !tree.contains(&selected.address) {
        return None;
    }
    let mut out = Vec::new();
    for (address, rect) in tree.rects(output, bordered) {
        if rect.width < 3
            || rect.height < 3
            || rect.x + rect.width > output.x + output.width
            || rect.y + rect.height > output.y + output.height
        {
            return None;
        }
        let idx = snap.terminals.iter().position(|t| t.address == address)?;
        if out.iter().any(|(i, _)| *i == idx) {
            return None;
        }
        out.push((idx, rect));
    }
    (out.len() >= 2).then_some(out)
}



/// Bounded attach-retry backoff (refs #464): a dead attach
/// (hc restart, dropped stream) must not leave the selected
/// pane in polling+draft forever with a stale hc size claim
/// — typing then goes terminal.send (no viewer touch) and
/// layout resizes are never sent, so a sidebar-hidden
/// full-width claim survives showing the sidebar. Retry
/// while selected, capped so a refused attach is no storm.
fn attach_backoff(attempts: u32) -> Duration {
    match attempts {
        0 => Duration::from_secs(1),
        1 => Duration::from_secs(2),
        2 => Duration::from_secs(5),
        _ => Duration::from_secs(10),
    }
}

/// Interior rect of the selected terminal's pane, matching
/// draw() exactly (zoom, dock, split, border). Attach claims
/// this size in hc, so it must be the drawn interior — a
/// mismatch makes vim/less geometry wrong by the border.
/// None when there is no output pane (main-place mod layout):
/// attach stays off there and polling + draft remains.
fn selected_pane_inner(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    layout: &LayoutState,
    app: &App,
    snap: &hc::Snapshot,
) -> Option<ratatui::layout::Rect> {
    let strip_rows = strip_rows_len(snap, app, cfg);
    let geo = match app.zoom {
        Some(z) => zoomed_geometry_strips(frame, cfg, layout, z, strip_rows),
        None => pane_geometry_strips(frame, cfg, layout, strip_rows),
    };
    let output = geo.output?;
    let bordered = cfg.border_style.border_type().is_some();
    // Tree panes (#293) exactly as draw() lays them out:
    // the selected leaf's rect, or the whole output area
    // when zoomed / selection outside the tree / no tree /
    // frame too small (draw's selected-alone fallback).
    let area = visible_panes(app, snap, output, bordered)
        .and_then(|panes| {
            panes
                .into_iter()
                .find(|(idx, _)| *idx == app.selected)
                .map(|(_, rect)| rect)
        })
        .unwrap_or(output);
    let inner = pane_inner_merged(
        area,
        geo.pane_area,
        bordered,
        merged_top_row(&geo, cfg, app, snap),
    );
    (inner.width >= 10 && inner.height >= 3).then_some(inner)
}

/// Mouse bytes for the attached program when the event is
/// inside the selected pane interior and the program asked
/// for mouse reporting (#287). Shift is the local-selection
/// escape hatch (documented), never forwarded. None keeps
/// the local click/selection handling.
fn attach_mouse_bytes(
    grid: &attach::VtGrid,
    inner: ratatui::layout::Rect,
    mouse: &crossterm::event::MouseEvent,
) -> Option<Vec<u8>> {
    if mouse.modifiers.contains(KeyModifiers::SHIFT) {
        return None;
    }
    if mouse.column < inner.x
        || mouse.column >= inner.x + inner.width
        || mouse.row < inner.y
        || mouse.row >= inner.y + inner.height
    {
        return None;
    }
    attach::mouse_to_bytes(
        mouse.kind,
        mouse.modifiers,
        mouse.column - inner.x + 1,
        mouse.row - inner.y + 1,
        grid.mouse_mode(),
        grid.mouse_encoding(),
    )
}

/// Handle a mouse event for the attached pane (#287):
/// forward to the program when it enabled mouse reporting,
/// wheel scrolls VT scrollback when it did not. Returns
/// true when consumed; false keeps local click/selection
/// (incl. Shift+drag local selection, sidebar/mod clicks —
/// the visible focus route out of a full-screen program).
#[allow(clippy::too_many_arguments)]
fn attach_mouse_forward(
    state: &mut Option<(attach::AttachHandle, attach::VtGrid)>,
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    layout: &LayoutState,
    app: &App,
    snap: &hc::Snapshot,
    mouse: &crossterm::event::MouseEvent,
) -> bool {
    if !app.focused() || state.is_none() {
        return false;
    }
    // Modal (refs #525): program mouse only in TYPE.
    // In COMMAND a click inside first enters TYPE (the
    // general mouse route) and is never also a program
    // click; the wheel still scrolls local scrollback.
    let typing = app.typing(snap);
    let Some(inner) = selected_pane_inner(frame, cfg, layout, app, snap) else {
        return false;
    };
    let inside = mouse.column >= inner.x
        && mouse.column < inner.x + inner.width
        && mouse.row >= inner.y
        && mouse.row < inner.y + inner.height;
    if !inside {
        return false;
    }
    let (handle, grid) = state.as_mut().unwrap();
    if typing {
        if let Some(bytes) = attach_mouse_bytes(grid, inner, mouse) {
            handle.send(bytes);
            return true;
        }
    }
    match mouse.kind {
        MouseEventKind::ScrollUp => {
            grid.scroll(3);
            true
        }
        MouseEventKind::ScrollDown => {
            grid.scroll(-3);
            true
        }
        _ => false,
    }
}

/// Refresh every non-selected tree pane's output too.
fn refresh_split_output(snap: &mut hc::Snapshot, app: &App) {
    if let Some(tree) = &app.split {
        for address in tree.terminals() {
            if let Some(i) = snap.terminals.iter().position(|t| t.address == address) {
                if i != app.selected {
                    refresh_output(snap, i);
                }
            }
        }
    }
}

/// True when `output` is a real screen worth keeping, not
/// one of our own placeholder lines (#74).
fn has_last_good(output: &[String]) -> bool {
    output.iter().any(|l| {
        !l.trim().is_empty() && !l.starts_with("(terminal.read")
    })
}

/// Apply one `terminal.read` result (#74): a good read
/// replaces the screen and clears the error; an empty
/// (alt-screen) or failed read keeps the last good screen
/// and records `read_error` for the pane title — never
/// blank, never freeze. Only with no last good does the
/// placeholder line show. Returns true if anything changed.
fn apply_read_result(
    term: &mut hc::Entry,
    result: Result<Vec<String>, String>,
) -> bool {
    let before = (term.output.clone(), term.read_error.clone());
    match result {
        Ok(lines) if !lines.is_empty() => {
            term.output = lines;
            term.read_error = None;
        }
        Ok(_) => {
            term.read_error =
                Some("empty screen (alt-screen?)".into());
            if !has_last_good(&term.output) {
                term.output = vec![
                    "(terminal.read: empty screen — agent TUI may be on the alt-screen; status is in the sidebar)".into(),
                ];
            }
        }
        Err(e) => {
            if !has_last_good(&term.output) {
                term.output = vec![format!("(terminal.read failed: {e})")];
            }
            term.read_error = Some(e);
        }
    }
    (term.output.clone(), term.read_error.clone()) != before
}

/// Poll delay after `failures` consecutive read failures
/// (#74): 1 s normally, doubling to an 8 s cap, so a hung
/// agent TUI is not hammered and the UI stays responsive.
fn read_poll_delay(failures: u32) -> Duration {
    if failures == 0 {
        Duration::from_secs(1)
    } else {
        Duration::from_secs((1u64 << failures.min(3)).min(8))
    }
}

/// Collect the terminal ids named by `pty_pane` nodes in a
/// shown mod tree (refs #492). The JS builder has already
/// resolved `pty_pane("t2")` / `pty_pane({terminal: "t2"})`
/// to the terminal's address when it exists; a JSON-authored
/// tree may still carry a label, resolved by the caller.
fn collect_pty_pane_terminals(
    node: &ratatui_shell::UiNode,
    out: &mut Vec<String>,
) {
    if node.kind == "pty_pane" {
        if let Some(terminal) = node
            .terminal
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            out.push(terminal.to_string());
        }
    }
    for child in &node.children {
        collect_pty_pane_terminals(child, out);
    }
}

/// The terminals the TUI read-poll fetches (refs #492,
/// design A: poll what's shown): the selected terminal,
/// split-tree terminals, and terminals named by `pty_pane`
/// nodes in the shown dock/overlay mod trees — deduped, in
/// that order. Terminals nobody shows are not polled, so
/// `terminals()[i].output` for a non-selected, unshown
/// terminal stays as-is. Ids that no longer resolve to a
/// snapshot terminal (closed, pending placeholder, typo)
/// are skipped rather than polled into a failing read that
/// would back off every shown pane.
fn read_poll_want(
    selected: Option<String>,
    split_terminals: Vec<String>,
    shown_mod_trees: &[&ratatui_shell::UiNode],
    terminals: &[hc::Entry],
) -> Vec<String> {
    let mut want: Vec<String> = Vec::new();
    let push = |address: &str, want: &mut Vec<String>| {
        if !address.is_empty()
            && !hc::is_pending_address(address)
            && terminals.iter().any(|t| t.address == address)
            && !want.iter().any(|a| a == address)
        {
            want.push(address.to_string());
        }
    };
    if let Some(address) = &selected {
        push(address, &mut want);
    }
    for address in &split_terminals {
        push(address, &mut want);
    }
    for tree in shown_mod_trees {
        let mut named = Vec::new();
        collect_pty_pane_terminals(tree, &mut named);
        for id in &named {
            // Same resolution the JS `pty_pane` builder uses:
            // address, exact label, or label prefix ("t1" for
            // "t1 claude").
            let resolved = terminals
                .iter()
                .find(|t| t.address == *id || t.label == *id)
                .or_else(|| {
                    terminals.iter().find(|t| {
                        t.label
                            .strip_prefix(id.as_str())
                            .is_some_and(|rest| rest.starts_with(' '))
                    })
                })
                .map(|t| t.address.clone());
            if let Some(address) = resolved {
                push(&address, &mut want);
            }
        }
    }
    want
}

/// Fetch one terminal's output into the snapshot (sync;
/// one-shot paths: snapshot/check/selection change).
/// Live polling in the TUI loop is off-thread (#74).
/// Returns true if the output changed.
fn refresh_output(snap: &mut hc::Snapshot, selected: usize) -> bool {
    if !snap.live {
        return false;
    }
    let Some(term) = snap.terminals.get(selected) else {
        return false;
    };
    if term.address.is_empty() || hc::is_pending_address(&term.address) {
        return false;
    }
    let address = term.address.clone();
    let result = hc::read_terminal(snap, &address);
    apply_read_result(&mut snap.terminals[selected], result)
}

/// Status-bar label for the live-updates feed.
fn events_label<'a>(snap: &hc::Snapshot, feed_state: Option<&'a str>) -> &'a str {
    if !snap.live {
        "events: demo"
    } else {
        feed_state.unwrap_or("events: connecting…")
    }
}


fn color(hex: &str) -> Color {
    // Config colors are validated at load (#84); this stays
    // panic-free for any string anyway (no byte slicing on
    // possibly-multibyte input).
    if config::valid_hex_color(hex) {
        if let Ok(v) = u32::from_str_radix(&hex[1..], 16) {
            return Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        }
    }
    Color::Reset
}




/// Interior rect of the pane containing (x, y), for clamping
/// a mouse selection to its starting pane (#60). Borders are
/// excluded; tab/status bars clamp to their own row. Inside
/// the terminal output area the starting pane is the split
/// sub-pane under the press (#304), resolved with the same
/// rects click-to-focus uses — later panes win shared border
/// lines, so a border press selects the pane a click focuses.
/// (bounds, cross_pane). Plain press clamps to the starting
/// split pane (#304); Shift at press inside the output area
/// spans all split panes (#350) — sidebar/mod/tab/status
/// stay excluded either way.
fn selection_bounds(
    geo: &Geometry,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    x: u16,
    y: u16,
    shift: bool,
) -> (ratatui::layout::Rect, bool) {
    let inside = |r: ratatui::layout::Rect| {
        x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
    };
    // Stack title / "+N more" rows (refs #351): a
    // selection starting there clamps to that row — even
    // Shift+drag never leaks into collapsed panes.
    if geo.output.is_some_and(inside) {
        let output = geo.output.unwrap();
        if let Some(stack) = stack_layout(app, snap, output) {
            let title_row = stack
                .titles
                .iter()
                .map(|(_, r)| *r)
                .chain(stack.more.map(|(r, _)| r))
                .find(|r| inside(*r));
            if let Some(r) = title_row {
                return (r, false);
            }
        }
    }
    let cross_pane = shift && geo.output.is_some_and(inside);
    let pane = if cross_pane {
        geo.output.unwrap()
    } else if geo.output.is_some_and(inside) {
        let output = geo.output.unwrap();
        let bordered = cfg.border_style.border_type().is_some();
        visible_panes(app, snap, output, bordered)
            .and_then(|panes| {
                panes
                    .iter()
                    .rev()
                    .find(|(_, r)| inside(*r))
                    .map(|(_, r)| *r)
            })
            .unwrap_or(output)
    } else if geo.main.width > 0 && inside(geo.main) {
        geo.main
    } else if cfg.sidebar_visible && inside(geo.sidebar) {
        geo.sidebar
    } else if inside(geo.tab_bar) {
        return (geo.tab_bar, false);
    } else if inside(geo.status_bar) {
        return (geo.status_bar, false);
    } else {
        return (geo.pane_area, false);
    };
    (
        pane_inner_merged(
            pane,
            geo.pane_area,
            cfg.border_style.border_type().is_some(),
            // Merged header (refs #487) only reclaims the
            // terminal pane's top row, never sidebar/mod.
            geo.output.is_some_and(inside) && merged_top_row(geo, cfg, app, snap),
        ),
        cross_pane,
    )
}

/// Pane interiors for cross-pane copy extraction (#350):
/// visible split panes inset by their borders, or the
/// whole output interior when there is no split tree.
fn cross_pane_interiors(
    geo: &Geometry,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
) -> Vec<ratatui::layout::Rect> {
    let Some(output) = geo.output else {
        return Vec::new();
    };
    let bordered = cfg.border_style.border_type().is_some();
    let merged = merged_top_row(geo, cfg, app, snap);
    match visible_panes(app, snap, output, bordered) {
        Some(panes) => panes
            .iter()
            .map(|(_, r)| pane_inner_merged(*r, geo.pane_area, bordered, merged))
            .collect(),
        None => vec![pane_inner_merged(output, geo.pane_area, bordered, merged)],
    }
}

/// Apply a resize drag position to the layout (live).
fn apply_resize_drag(
    layout: &mut LayoutState,
    drag: ResizeDrag,
    geo: &Geometry,
    frame: ratatui::layout::Rect,
    x: u16,
    y: u16,
) {
    // Undo the grab offset: the separator follows the
    // pointer's movement, not its absolute cell.
    let ex = (x as i32 - drag.offset).max(0) as u16;
    let ey = (y as i32 - drag.offset).max(0) as u16;
    match drag.kind {
        ResizeKind::Sidebar => {
            layout.sidebar_width =
                clamp_sidebar_width(ex.saturating_sub(geo.pane_area.x) + 1, frame.width);
        }
        ResizeKind::Split => {
            // Dock size follows the separator; the effective
            // dock (incl. narrow fallback) decides the axis.
            // Resizing a fallback bottom dock saves that
            // height for the mod (documented in user guide).
            let size = match geo.dock {
                ModDock::Right => {
                    (geo.main.x + geo.main.width).saturating_sub(ex)
                }
                ModDock::Left => ex.saturating_sub(geo.main.x) + 1,
                ModDock::Bottom => {
                    (geo.main.y + geo.main.height).saturating_sub(ey)
                }
                ModDock::Top => ey.saturating_sub(geo.main.y) + 1,
                _ => layout.mod_size,
            };
            layout.mod_size = clamp_dock_size(size, geo.dock);
            if geo.dock == ModDock::Bottom && layout.mod_dock.vertical() {
                // Narrow fallback resize: remember it as a
                // bottom height only via mod_size; widening
                // re-clamps into the side range.
                layout.mod_size = layout.mod_size.clamp(5, 30);
            }
        }
    }
}



/// herdr-cm (CodeMode) bottom-status indicator: a fixed
/// 3-cell slot (`CM` + one status symbol) at the right edge
/// of the status bar, always reserved so on/off never shifts
/// the rest of the bar. TUI space is expensive — no words,
/// color + shape carry the state. Job counts are not
/// host-visible, so none are shown (never faked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CmState {
    /// herdr-cm mod not enabled: dim `CM○` (`CMo` ascii).
    Off,
    /// Enabled, hc live, idle: foreground `CM○` (`CMo`
    /// ascii) — brighter than Off's dim, so idle-on and
    /// off are distinguishable.
    On,
    /// Enabled but hc not live (demo/no hc — jobs cannot
    /// run): yellow `CM!`.
    Blocked,
    /// Enabled and the mod session last errored: red `CM×`
    /// (`CMx` ascii).
    Error,
    /// Handover subagent running: green `CM●`
    /// (`CM*` ascii).
    HandoverRunning,
    /// Handed back, waiting human input: yellow `CM⇅`
    /// (`CMv` ascii; `CM^v` would break the 3-cell slot).
    HandoverWaiting,
}

/// Host-visible handover hint set by the mod through
/// `herdr.handoverState(...)`: 0 idle, 1 running,
/// 2 waiting human. Display only, never faked: only the
/// mod's explicit call moves it.
static CM_HANDOVER: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(0);

fn cm_state(active: bool, mod_error: bool, hc_live: bool) -> CmState {
    cm_state_handover(
        active,
        mod_error,
        hc_live,
        CM_HANDOVER.load(std::sync::atomic::Ordering::Relaxed),
    )
}

fn cm_state_handover(
    active: bool,
    mod_error: bool,
    hc_live: bool,
    handover: u8,
) -> CmState {
    match (active, mod_error, hc_live, handover) {
        (false, _, _, _) => CmState::Off,
        (true, true, _, _) | (true, _, _, 3) => CmState::Error,
        (true, false, false, _) => CmState::Blocked,
        (true, false, true, 1) => CmState::HandoverRunning,
        (true, false, true, 2) => CmState::HandoverWaiting,
        (true, false, true, _) => CmState::On,
    }
}

/// Whether herdr-cm is the enabled mod: docked (any place,
/// incl. place=none and the persisted default, which docks
/// at startup) under its own name, or open as an overlay.
/// A merely loaded watcher (picker None / re-select off)
/// does not count.
/// Human input acknowledges a waiting handover: yellow
/// `CM⇅` clears to idle. Running/error are untouched.
fn cm_acknowledge() {
    let _ = CM_HANDOVER.compare_exchange(
        2,
        0,
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
    );
}

fn cm_active(
    dock_hidden: bool,
    layout_mod_name: Option<&str>,
    watcher_name: &str,
    overlay_names: &[String],
) -> bool {
    let is_cm = |name: &str| {
        config::mod_name_is(name.strip_suffix(" (embedded)").unwrap_or(name), "herdr-cm")
    };
    let docked_cm = !dock_hidden
        && (layout_mod_name.is_some_and(is_cm) || is_cm(watcher_name));
    docked_cm || overlay_names.iter().any(|n| is_cm(n))
}

/// The 3-cell indicator text for a state + icon set.
fn cm_indicator(state: CmState, icons: config::IconSet) -> String {
    // Hint semantics: green CM● running, yellow CM⇅
    // waiting human input, dim CM○ off/idle, red CM×
    // error (CM! blocked/no-hc kept). Same 3-cell slot;
    // ascii CM* / CMv / CMo / CMx.
    match (state, icons) {
        (CmState::HandoverWaiting, config::IconSet::Unicode) =>
            "CM⇅".into(),
        (CmState::HandoverWaiting, config::IconSet::Ascii) =>
            "CMv".into(),
        _ => {
            let kind = match state {
                CmState::Off | CmState::On => StatusKind::Idle,
                CmState::HandoverRunning => StatusKind::Live,
                CmState::Blocked => StatusKind::Blocked,
                CmState::Error => StatusKind::Error,
                CmState::HandoverWaiting => StatusKind::Blocked,
            };
            format!("CM{}", status_symbol(kind, icons))
        }
    }
}

fn cm_style(state: CmState, cfg: &config::Config) -> Style {
    if state == CmState::On {
        // Idle-on: foreground, not dim (dim = off).
        return Style::default()
            .fg(color(&cfg.palette.foreground))
            .add_modifier(Modifier::BOLD);
    }
    let kind = match state {
        CmState::Off | CmState::On => StatusKind::Idle,
        CmState::HandoverRunning => StatusKind::Live,
        CmState::Blocked | CmState::HandoverWaiting => StatusKind::Blocked,
        CmState::Error => StatusKind::Error,
    };
    status_style(kind, cfg)
}

/// Mod status-bar badge (refs #355): `setBadge(text)` from
/// a mod, shown left of the chrome icons so the icons and
/// the CM slot never shift — the badge eats detail text
/// (lowest priority) instead. Width cap in cells; wider
/// text truncates (documented, no ellipsis: it is an icon,
/// not a sentence).
const BADGE_MAX_CELLS: usize = 4;

/// Sanitize badge text: control chars (incl. newlines)
/// stripped, ends trimmed, capped at `BADGE_MAX_CELLS`
/// display cells (width-aware: CJK/emoji count 2, a char
/// that would overflow the cap is dropped). Empty after
/// cleaning = clear (`None`). Never panics on bad input.
fn sanitize_badge(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut used = 0usize;
    for c in text.chars() {
        if c.is_control() {
            continue;
        }
        let w = char_width(c);
        if used + w > BADGE_MAX_CELLS {
            continue;
        }
        used += w;
        out.push(c);
    }
    let out = out.trim().to_string();
    (!out.is_empty()).then_some(out)
}

/// Badge text as displayed under the icon set: ascii mode
/// maps known semantic glyphs to their ascii equivalents
/// (same table as `status_symbol` / chrome glyphs);
/// arbitrary mod text passes through as-is — the mod's
/// responsibility, documented in the user guide.
fn badge_display(text: &str, icons: config::IconSet) -> String {
    if icons == config::IconSet::Unicode {
        return text.to_string();
    }
    text.chars()
        .map(|c| match c {
            '\u{25cf}' => '*',
            '\u{25cb}' => 'o',
            '\u{2713}' => '+',
            '\u{00d7}' => 'x',
            '\u{21c5}' => 'v',
            '\u{25c6}' => 'M',
            '\u{25c0}' => '<',
            '\u{25b6}' => '>',
            '\u{2261}' => '=',
            '\u{2197}' => '^',
            other => other,
        })
        .collect()
}

/// Semantic kind for a whole-badge glyph: `!` amber
/// (blocked/needs-you), `×` red, `●`/`✓` green,
/// `○` dim, `⇅` amber. Anything else (a count, a
/// letter, arbitrary text) gets badge styling instead.
fn badge_kind(text: &str) -> Option<StatusKind> {
    match text {
        "!" | "\u{21c5}" => Some(StatusKind::Blocked),
        "\u{00d7}" => Some(StatusKind::Error),
        "\u{25cf}" => Some(StatusKind::Live),
        "\u{2713}" => Some(StatusKind::Done),
        "\u{25cb}" => Some(StatusKind::Idle),
        _ => None,
    }
}

/// Resting badge style on the chrome background: semantic
/// color for known glyphs, accent pill otherwise.
fn badge_style(text: &str, cfg: &config::Config) -> Style {
    match badge_kind(text) {
        Some(kind) => status_style(kind, cfg),
        None => {
            let accent = color(&cfg.palette.accent);
            Style::default()
                .fg(fg_on(accent))
                .bg(accent)
                .add_modifier(Modifier::BOLD)
        }
    }
}

/// Badge slot geometry for a status bar of `width` cells:
/// `(x_offset_from_bar_left, cells, display_text)`. The
/// badge sits one space left of the chrome icon cluster
/// (or of the CM slot when the cluster is off/narrow), so
/// essential chrome never moves. `None` when there is no
/// badge or the bar is too narrow to keep the mode pill
/// readable (the ≡ menu row still names it then).
fn badge_layout(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    width: u16,
) -> Option<(usize, usize, String)> {
    let badge = app.badge.as_ref()?;
    if width < 20 {
        return None;
    }
    // A pinned owner's badge rides its button (refs
    // #557), never the single slot.
    if badge.owner == BadgeOwner::Dock && cfg.pinned_mods.iter().any(|p| p.name == badge.mod_name) {
        return None;
    }
    let display = badge_display(&badge.text, cfg.icons);
    let cells = display_width(&display);
    let icons = status_icon_span(cfg, width);
    // Left of the dir badge / pinned block when present,
    // else one gap left of the icon cluster / CM slot
    // (refs #355, #576).
    let right = door_layout(cfg, app, snap, layout, width)
        .map(|(x, _, _, _)| x)
        .or_else(|| pinned_layout(cfg, app, width).first().map(|b| b.x))
        .unwrap_or_else(|| (width as usize).saturating_sub(3 + icons));
    let x = right.checked_sub( cells + 1)?;
    if x < 12 {
        return None;
    }
    Some((x, cells, display))
}

/// Whether the badge owner is still alive: dock owner =
/// dock shown under the same mod name with no mod error;
/// overlay owner = that overlay still open, no error.
/// Closing/switching/erroring the owner clears the badge;
/// another mod closing never touches it (refs #355).
fn badge_owner_alive(
    badge: &ModBadge,
    dock_hidden: bool,
    dock_mod_name: Option<&str>,
    dock_error: bool,
    overlays: &[(String, bool)],
) -> bool {
    match &badge.owner {
        BadgeOwner::Dock => {
            !dock_hidden
                && !dock_error
                && dock_mod_name
                    .map_or(true, |name| name == badge.mod_name)
        }
        BadgeOwner::Overlay(id) => overlays
            .iter()
            .any(|(oid, error)| oid == id && !error),
    }
}

/// What clicking the badge does, decided purely so the
/// mouse/menu dispatch stays a thin shell (refs #355).
#[derive(Debug, PartialEq, Eq)]
enum BadgeClick {
    /// Focus the docked mod pane.
    FocusDock,
    /// Raise this overlay to the top.
    RaiseOverlay(String),
    /// Owner has no pane to focus (place=none) or is gone;
    /// the string is the honest status feedback.
    Feedback(String),
}

fn badge_click(
    badge: &ModBadge,
    dock_hidden: bool,
    dock_shown: bool,
    overlay_open: bool,
    prefix: &str,
) -> BadgeClick {
    match &badge.owner {
        BadgeOwner::Dock if dock_shown => BadgeClick::FocusDock,
        BadgeOwner::Dock if !dock_hidden => BadgeClick::Feedback(
            format!(
                "{} badge: mod has no pane (place none) \u{2014} {prefix} m picker",
                badge.mod_name
            ),
        ),
        BadgeOwner::Overlay(id) if overlay_open => {
            BadgeClick::RaiseOverlay(id.clone())
        }
        _ => BadgeClick::Feedback(format!(
            "{} badge: mod closed \u{2014} {prefix} m picker",
            badge.mod_name
        )),
    }
}

/// Hover/menu hint for the badge: names the mod, the
/// badge, and the owner's registered hotkey if it has one.
fn badge_hint(badge: &ModBadge, cfg: &config::Config) -> String {
    let display = badge_display(&badge.text, cfg.icons);
    match &badge.hotkey {
        Some(hotkey) => format!(
            "{} badge {display} \u{00b7} click opens \u{00b7} {hotkey}",
            badge.mod_name
        ),
        None => format!(
            "{} badge {display} \u{00b7} click opens",
            badge.mod_name
        ),
    }
}

/// Route one `setBadge` effect (refs #355 + #557): a
/// pinned dock mod's badge lands on its pinned button and
/// is retained across hide/switch/off — only that mod
/// clearing it (or setting a new one) changes it. Any
/// other mod keeps the single #355 slot, last call wins.
/// An explicit clear from a non-pinned mod clears only
/// the single slot, never a pinned badge.
fn apply_set_badge(
    app: &mut App,
    cfg: &config::Config,
    owner: BadgeOwner,
    mod_name: String,
    hotkey: Option<String>,
    text: Option<&str>,
) {
    let clean = text.and_then(sanitize_badge);
    let pinned = owner == BadgeOwner::Dock && cfg.pinned_mods.iter().any(|p| p.name == mod_name);
    if pinned {
        match clean {
            // Clear mark = icon only on the button.
            Some(t) if t != "\u{25cb}" => {
                app.pinned_badges.insert(mod_name, t);
            }
            _ => {
                app.pinned_badges.remove(&mod_name);
            }
        }
        return;
    }
    app.badge = clean.map(|text| ModBadge {
        text,
        owner,
        mod_name,
        hotkey,
    });
}

/// Pinned button text (refs #557): glyph + badge suffix.
/// Error wins over badge (`!`); clear/absent badge is the
/// glyph alone. Badge kept first when capping width: the
/// glyph shortens before the badge ever drops.
fn pinned_button_text(cfg: &config::Config, app: &App, pinned: &config::PinnedMod) -> String {
    let suffix = if app.pinned_errors.contains_key(&pinned.name) {
        "!".to_string()
    } else {
        match app.pinned_badges.get(&pinned.name) {
            Some(badge) => badge_display(badge, cfg.icons),
            None => String::new(),
        }
    };
    let mut glyph = pinned.glyph(cfg.icons);
    while display_width(&glyph) + display_width(&suffix) > 8 && glyph.chars().count() > 1 {
        glyph.pop();
    }
    format!("{glyph}{suffix}")
}

/// Warning badge (refs #557): `!`/`⚠` anywhere in the
/// badge, or a switch error — amber/red wins over the
/// active/hidden colour.
fn pinned_warning(app: &App, pinned: &config::PinnedMod) -> bool {
    app.pinned_errors.contains_key(&pinned.name)
        || app
            .pinned_badges
            .get(&pinned.name)
            .is_some_and(|b| b.contains('!') || b.contains('\u{26a0}'))
}

/// One laid-out pinned button: pinned index (None = the
/// `+N` overflow button), x offset in the status bar,
/// cells, and the exact text drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PinnedButton {
    idx: Option<usize>,
    x: usize,
    cells: usize,
    text: String,
}

/// Pinned buttons geometry (refs #557): a block ending
/// one gap left of the menu cluster (or CM slot when the
/// cluster is off/narrow), buttons in config order with
/// one gap between. Status segments shrink first (the
/// reserve accounts for the block); buttons that cannot
/// fit collapse into a `+N` overflow button naming the
/// rest in its tooltip/menu row — badge text is never
/// truncated to fit. Empty when the bar is too narrow
/// for even `+N` (menu rows still name every pinned mod).
fn pinned_layout(cfg: &config::Config, app: &App, width: u16) -> Vec<PinnedButton> {
    if cfg.pinned_mods.is_empty() || !cfg.show_status_bar || width < 24 {
        return Vec::new();
    }
    let width = width as usize;
    let icons = status_icon_span(cfg, width as u16);
    // Right edge: one gap before the menu cluster / CM.
    let right = width.saturating_sub(3 + icons + 1);
    // Keep the mode pill readable: buttons start no
    // earlier than column 14 (segments yield the rest).
    let left_min = 14usize;
    if right <= left_min {
        return Vec::new();
    }
    let avail = right - left_min;
    let texts: Vec<String> = cfg
        .pinned_mods
        .iter()
        .map(|p| pinned_button_text(cfg, app, p))
        .collect();
    let overflow_total = cfg.pinned_overflow.len();
    let total: usize =
        texts.iter().map(|t| display_width(t)).sum::<usize>() + texts.len().saturating_sub(1);
    let mut placed: Vec<(Option<usize>, String)> = Vec::new();
    if total <= avail && overflow_total == 0 {
        placed = texts
            .into_iter()
            .enumerate()
            .map(|(i, t)| (Some(i), t))
            .collect();
    } else {
        // Greedy in order, always leaving room for `+N`.
        let mut used = 0usize;
        for (i, text) in texts.iter().enumerate() {
            let w = display_width(text);
            let gap = usize::from(!placed.is_empty());
            let hidden_after = texts.len() - i - 1 + overflow_total;
            let plus = format!("+{hidden_after}");
            let reserve = if hidden_after > 0 {
                1 + display_width(&plus)
            } else {
                0
            };
            if used + gap + w + reserve <= avail {
                used += gap + w;
                placed.push((Some(i), text.clone()));
            } else {
                break;
            }
        }
        let hidden = texts.len() - placed.len() + overflow_total;
        if hidden > 0 {
            let plus = format!("+{hidden}");
            let gap = usize::from(!placed.is_empty());
            if used + gap + display_width(&plus) <= avail {
                placed.push((None, plus));
            } else if placed.is_empty() {
                return Vec::new();
            }
        }
    }
    let block: usize = placed.iter().map(|(_, t)| display_width(t)).sum::<usize>()
        + placed.len().saturating_sub(1);
    let mut x = right - block;
    placed
        .into_iter()
        .map(|(idx, text)| {
            let cells = display_width(&text);
            let button = PinnedButton {
                idx,
                x,
                cells,
                text,
            };
            x += cells + 1;
            button
        })
        .collect()
}

/// Names behind the `+N` overflow button (refs #557):
/// pinned mods that did not fit at this width, plus the
/// over-cap config entries. Honest naming, never silent.
fn pinned_overflow_names(cfg: &config::Config, app: &App, width: u16) -> Vec<String> {
    let placed: Vec<usize> = pinned_layout(cfg, app, width)
        .iter()
        .filter_map(|b| b.idx)
        .collect();
    let mut names: Vec<String> = cfg
        .pinned_mods
        .iter()
        .enumerate()
        .filter(|(i, _)| !placed.contains(i))
        .map(|(_, p)| p.display_label().to_string())
        .collect();
    names.extend(cfg.pinned_overflow.iter().cloned());
    names
}

/// Pinned hover/menu hint (refs #557): state + badge +
/// the toggle route. First pinned names the actual
/// shortcut; the rest are click/menu (or a user
/// `pinned_mod` binding, named in help).
fn pinned_hint(cfg: &config::Config, app: &App, idx: usize) -> String {
    let pinned = &cfg.pinned_mods[idx];
    let state = if app.pinned_active.as_deref() == Some(pinned.name.as_str()) {
        if app.pinned_visible {
            "shown"
        } else {
            "hidden, running"
        }
    } else {
        "click to switch"
    };
    let badge = match app.pinned_errors.get(&pinned.name) {
        Some(e) => format!(" \u{b7} {e}"),
        None => match app.pinned_badges.get(&pinned.name) {
            Some(b) => format!(" \u{b7} badge {}", badge_display(b, cfg.icons)),
            None => String::new(),
        },
    };
    if idx == 0 {
        format!(
            "{state}{badge} \u{b7} {} m toggles",
            prefix_short_label(&cfg.prefix)
        )
    } else {
        format!("{state}{badge}")
    }
}

/// Dir-mod matches for the focused pane (refs #576),
/// winner first. Focused = the selected terminal: a
/// background pane cd-ing somewhere never flashes
/// chrome, switching focus/selection to a pane already
/// in the dir counts as entering. Local machine only —
/// a remote cwd is a remote path, matching it against
/// local dirs would be guessing. Pure derivation from
/// the root cwd the host already tracks for cd-follow
/// spaces: no polling, no mod code runs.
fn dir_mod_matches(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
) -> Vec<usize> {
    if cfg.dir_mods.is_empty() || app.pin_unavailable(snap).is_some() {
        return Vec::new();
    }
    let Some(t) = snap.terminals.get(app.selected) else {
        return Vec::new();
    };
    if terminal_machine_id(snap, t) != "local" {
        return Vec::new();
    }
    match terminal_dir(t) {
        Some(cwd) => cfg.dir_mod_matches(cwd),
        None => Vec::new(),
    }
}

/// The dir badge to show, if any (refs #576): the
/// longest match, unless its mod is already the shown
/// dock (the door is open; closing it in-dir brings the
/// badge back) or already pinned (its permanent button
/// is the door — one button, never two; the menu row
/// still names the dir match). cd out removes the
/// match and the badge; an open dock is never closed.
fn dir_badge_winner(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
) -> Option<usize> {
    let winner = *dir_mod_matches(cfg, app, snap).first()?;
    let entry = &cfg.dir_mods[winner];
    if layout.mod_shown()
        && layout.mod_name.as_deref() == Some(entry.name.as_str())
    {
        return None;
    }
    if cfg.pinned_mods.iter().any(|p| p.name == entry.name) {
        return None;
    }
    Some(winner)
}

/// Dir badge text (refs #576): manifest glyph, `!`
/// suffix when the mod is not installed (same warning
/// as a pinned button). Glyph shortens before the
/// warning ever drops.
fn dir_badge_text(cfg: &config::Config, entry: &config::DirMod) -> String {
    let suffix = if entry.missing() { "!" } else { "" };
    let mut glyph = entry.glyph(cfg.icons);
    while display_width(&glyph) + suffix.len() > 8
        && glyph.chars().count() > 1
    {
        glyph.pop();
    }
    format!("{glyph}{suffix}")
}

/// Project mods for the focused pane (refs #582),
/// cached by cwd: discovery (stat + manifest parse +
/// content hash) runs on cwd/focus change only, never
/// per frame and never runs mod code. Focused local
/// pane only, same rule as dir mods — a remote cwd is a
/// remote path and must not badge a local project.
fn project_mods_here(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
) -> config::ProjectDiscovery {
    let cwd = if !cfg.project_mods || app.pin_unavailable(snap).is_some() {
        None
    } else {
        snap.terminals.get(app.selected).and_then(|t| {
            if terminal_machine_id(snap, t) != "local" {
                None
            } else {
                terminal_dir(t).map(str::to_string)
            }
        })
    };
    let Some(cwd) = cwd else {
        return config::ProjectDiscovery::default();
    };
    if let Some((key, found)) = app.project_cache.borrow().as_ref() {
        if *key == cwd {
            return found.clone();
        }
    }
    let found = cfg.project_mods_for(&cwd);
    *app.project_cache.borrow_mut() = Some((cwd, found.clone()));
    found
}

/// Force re-discovery for the focused pane (refs #582):
/// opening a project mod always re-stats + re-hashes, so
/// a code change while sitting in the dir re-prompts
/// instead of trusting the badge-time cache.
fn project_mods_refresh(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
) -> config::ProjectDiscovery {
    *app.project_cache.borrow_mut() = None;
    project_mods_here(cfg, app, snap)
}

/// The one badge door for the focused pane (refs #576 +
/// #582): a settings `dir_mods` match wins over project
/// mods (user-declared beats repo-declared; project mods
/// stay named in the ≡ menu). With no settings match,
/// mods[0] badges — discovery orders primaries first
/// (refs #598), then by name — unless it is already the
/// shown dock. A refused/denied primary is still
/// mods[0]: honest badge, no fall-through. A
/// discovery-level refusal badges as a warning door so
/// it is never silent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BadgeDoor {
    Dir(usize),
    Project(usize),
    ProjectError,
}

impl BadgeDoor {
    fn kind(self) -> ChromeKind {
        match self {
            BadgeDoor::Dir(idx) => ChromeKind::DirMod(idx),
            BadgeDoor::Project(idx) => ChromeKind::ProjectMod(idx),
            BadgeDoor::ProjectError => ChromeKind::ProjectMod(usize::MAX),
        }
    }
}

fn badge_door(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
) -> Option<BadgeDoor> {
    if !dir_mod_matches(cfg, app, snap).is_empty() {
        return dir_badge_winner(cfg, app, snap, layout).map(BadgeDoor::Dir);
    }
    let found = project_mods_here(cfg, app, snap);
    if let Some(first) = found.mods.first() {
        if layout.mod_shown()
            && layout.mod_name.as_deref() == Some(first.identity().as_str())
        {
            return None;
        }
        return Some(BadgeDoor::Project(0));
    }
    if found.error.is_some() {
        return Some(BadgeDoor::ProjectError);
    }
    None
}

/// Project badge text (refs #582): manifest glyph +
/// lock marker while untrusted (`🔒` / ascii `L`),
/// `!` on refusal, plain once trusted. Denied keeps
/// the lock but draws dim (quiet). Glyph shortens
/// before the marker ever drops.
fn project_badge_text(
    cfg: &config::Config,
    entry: &config::ProjectMod,
) -> String {
    let suffix = if entry.error.is_some() {
        "!"
    } else if entry.trust == config::ProjectTrust::Allowed {
        ""
    } else if cfg.icons == config::IconSet::Ascii {
        "L"
    } else {
        "\u{1f512}"
    };
    let mut glyph = entry.glyph(cfg.icons);
    while display_width(&glyph) + display_width(suffix) > 8
        && glyph.chars().count() > 1
    {
        glyph.pop();
    }
    format!("{glyph}{suffix}")
}

fn door_text(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    door: BadgeDoor,
) -> String {
    match door {
        BadgeDoor::Dir(idx) => dir_badge_text(cfg, &cfg.dir_mods[idx]),
        BadgeDoor::Project(idx) => {
            let found = project_mods_here(cfg, app, snap);
            found
                .mods
                .get(idx)
                .map(|m| project_badge_text(cfg, m))
                .unwrap_or_default()
        }
        BadgeDoor::ProjectError => {
            if cfg.icons == config::IconSet::Ascii {
                "M!".into()
            } else {
                "\u{25c6}!".into()
            }
        }
    }
}

/// Badge door geometry (refs #576/#582): `(x, cells,
/// text, door)`, one gap left of the pinned block /
/// menu cluster, so essential chrome never moves and
/// status segments shrink first (the reserve accounts
/// for it). `None` when there is no door or the bar is
/// too narrow to keep the mode pill readable — the
/// menu row and `prefix+d` still open it then.
fn door_layout(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    width: u16,
) -> Option<(usize, usize, String, BadgeDoor)> {
    if !cfg.show_status_bar || width < 24 {
        return None;
    }
    let door = badge_door(cfg, app, snap, layout)?;
    let text = door_text(cfg, app, snap, door);
    let cells = display_width(&text);
    let icons = status_icon_span(cfg, width);
    let right = pinned_layout(cfg, app, width)
        .first()
        .map(|b| b.x)
        .unwrap_or_else(|| (width as usize).saturating_sub(3 + icons));
    let x = right.checked_sub(cells + 1)?;
    if x < 12 {
        return None;
    }
    Some((x, cells, text, door))
}

/// Settings dir badge geometry only (refs #576 tests).
#[cfg(test)]
fn dir_badge_layout(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    width: u16,
) -> Option<(usize, usize, String)> {
    match door_layout(cfg, app, snap, layout, width) {
        Some((x, cells, text, BadgeDoor::Dir(_))) => Some((x, cells, text)),
        _ => None,
    }
}

/// Dir hover/menu hint (refs #576): names the mod, the
/// configured dir, and the keyboard route. A missing
/// mod says so instead of promising an open.
fn dir_hint(cfg: &config::Config, idx: usize) -> String {
    let entry = &cfg.dir_mods[idx];
    if entry.missing() {
        format!(
            "{} not found \u{b7} dir {} \u{b7} --check reports it",
            entry.mod_ref, entry.dir
        )
    } else {
        format!(
            "dir {} \u{b7} click or {} d opens",
            entry.dir,
            prefix_short_label(&cfg.prefix)
        )
    }
}

/// Whether `prefix+d` is claimed by core right now
/// (refs #576/#582): dir_mods configured (as before), or
/// a project badge door matches the focused pane. With
/// no door the chord stays free for mod hotkeys.
fn dir_door_claimed(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
) -> bool {
    if !cfg.dir_mods.is_empty() {
        return true;
    }
    let found = project_mods_here(cfg, app, snap);
    !found.mods.is_empty() || found.error.is_some()
}

/// Project hover/menu hint (refs #582): names the
/// project dir + trust state + keyboard route. A
/// refused/denied mod says so instead of promising
/// an open.
fn project_hint(cfg: &config::Config, entry: &config::ProjectMod) -> String {
    let project = entry.project_dir.display();
    if let Some(error) = &entry.error {
        format!("project {project} \u{b7} {error}")
    } else {
        match entry.trust {
            config::ProjectTrust::Allowed => format!(
                "project {project} \u{b7} trusted \u{b7} click or {} d opens",
                prefix_short_label(&cfg.prefix)
            ),
            config::ProjectTrust::Denied => format!(
                "project {project} \u{b7} denied \u{b7} revoke trust in menu to re-ask"
            ),
            config::ProjectTrust::Untrusted => format!(
                "project {project} \u{b7} untrusted \u{b7} click or {} d asks first",
                prefix_short_label(&cfg.prefix)
            ),
        }
    }
}

/// Registered hotkey spec as the user presses it:
/// `prefix+.` -> `Ctrl+B .` (configured prefix named).
fn pretty_mod_hotkey(spec: &str, cfg: &config::Config) -> String {
    match spec.strip_prefix("prefix+") {
        Some(rest) => format!("{} {rest}", prefix_label(&cfg.prefix)),
        None => spec.to_string(),
    }
}

/// hc `terminal.keys` name for a key event, when one exists.
/// Recovery keys (enter/esc/tab/arrows/ctrl+c) and, in locked
/// mode, plain chars go to the program through this — a
/// paste-guard TUI that swallows the Enter after a
/// `terminal.send` paste can still be submitted/interrupted.
fn hc_key_name(key: &crossterm::event::KeyEvent) -> Option<String> {
    use crossterm::event::{KeyCode, KeyModifiers};
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    // Modifiers are part of the name (refs #452): an
    // Alt+Up pass-through must not reach the program as
    // plain `up`. Shift on a char is already in the glyph.
    let named = |base: &str| {
        let mut s = String::new();
        if ctrl {
            s.push_str("ctrl+");
        }
        if alt {
            s.push_str("alt+");
        }
        if shift {
            s.push_str("shift+");
        }
        s.push_str(base);
        s
    };
    Some(match key.code {
        KeyCode::Enter => named("enter"),
        KeyCode::Esc => named("esc"),
        KeyCode::Tab => named("tab"),
        KeyCode::BackTab => "shift+tab".into(),
        KeyCode::Backspace => named("backspace"),
        KeyCode::Delete => named("delete"),
        KeyCode::Up => named("up"),
        KeyCode::Down => named("down"),
        KeyCode::Left => named("left"),
        KeyCode::Right => named("right"),
        KeyCode::Home => named("home"),
        KeyCode::End => named("end"),
        KeyCode::PageUp => named("pageup"),
        KeyCode::PageDown => named("pagedown"),
        KeyCode::Char(' ') if !ctrl && !alt => "space".into(),
        KeyCode::Char(c) if ctrl || alt => {
            let mut s = String::new();
            if ctrl {
                s.push_str("ctrl+");
            }
            if alt {
                s.push_str("alt+");
            }
            s.push(c.to_ascii_lowercase());
            s
        }
        KeyCode::Char(c) => c.to_string(),
        _ => return None,
    })
}

/// Send named keys to the selected terminal off-thread;
/// returns the status-bar feedback. Demo/no-socket is honest:
/// keys are not delivered and the feedback says so.
fn dispatch_program_keys(
    snap: &hc::Snapshot,
    app: &App,
    keys: Vec<String>,
    tx: &std::sync::mpsc::Sender<String>,
) -> String {
    if let Some(pin) = app.pin_unavailable(snap) {
        return format!(
            "{}\u{b7}{} unavailable \u{2014} {} not delivered",
            pin.machine,
            pin.name,
            keys.join("+")
        );
    }
    if !snap.live {
        return format!("{} not delivered (demo)", keys.join("+"));
    }
    if app
        .selected_address(snap)
        .is_some_and(|a| hc::is_pending_address(&a))
    {
        return format!("{} not delivered (starting shell\u{2026})", keys.join("+"));
    }
    let (Some(socket), Some(address)) = (snap.socket.clone(), app.selected_address(snap)) else {
        return format!("{} not delivered (no hc socket)", keys.join("+"));
    };
    let label = keys.join("+");
    let sent_label = label.clone();
    let tx = tx.clone();
    std::thread::spawn(move || {
        let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
        let msg = match hc::send_keys(&socket, &address, &refs) {
            Ok(()) => format!("sent {sent_label} to {address}"),
            Err(e) => format!("keys failed: {e}"),
        };
        let _ = tx.send(msg);
    });
    format!("sending {label}…")
}


/// Display label for a chord (`Alt+Shift+↓`, `prefix+n`).
fn chord_label(chord: &config::Chord) -> String {
    let mut s = String::new();
    if chord.prefix {
        s.push_str("prefix+");
    }
    if chord.ctrl {
        s.push_str("Ctrl+");
    }
    if chord.alt {
        s.push_str("Alt+");
    }
    if chord.shift {
        s.push_str("Shift+");
    }
    if chord.cmd {
        s.push_str("Cmd+");
    }
    s.push_str(match chord.key.as_str() {
        "up" => "\u{2191}",
        "down" => "\u{2193}",
        "left" => "\u{2190}",
        "right" => "\u{2192}",
        "pageup" => "PgUp",
        "pagedown" => "PgDn",
        "esc" => "Esc",
        "enter" => "Enter",
        "tab" => "Tab",
        " " => "Space",
        other => other,
    });
    s
}


/// Jump: next/prev blocked index from `selected`,
/// wrapping; None when nobody is blocked.
/// Alt+Shift+1..9 digit: terminals send shifted symbol
/// (!@#...) or digit+SHIFT; accept both.
/// Alt+1..9 (no shift): switch tab by displayed
/// number; pins left, other tabs, main unnumbered
/// anchored right beside the live/demo marker.
/// Alt+PgUp/PgDn: not built in (refs #452 follow-up) —
/// the program's chord, delivered as-is from Pane focus.
fn alt_page(key: &crossterm::event::KeyEvent) -> bool {
    key.modifiers == KeyModifiers::ALT
        && matches!(
            key.code,
            crossterm::event::KeyCode::PageUp | crossterm::event::KeyCode::PageDown
        )
}

fn alt_digit(key: &crossterm::event::KeyEvent) -> Option<usize> {
    if !key.modifiers.contains(KeyModifiers::ALT)
        || key.modifiers.contains(KeyModifiers::SHIFT) {
        return None;
    }
    let crossterm::event::KeyCode::Char(c) = key.code else { return None };
    ('1'..='9').contains(&c).then(|| c as usize - '1' as usize)
}

fn alt_shift_digit(key: &crossterm::event::KeyEvent) -> Option<usize> {
    if !key.modifiers.contains(KeyModifiers::ALT) {
        return None;
    }
    let crossterm::event::KeyCode::Char(c) = key.code else { return None };
    if let Some(i) = "!@#$%^&*(".find(c) {
        return Some(i);
    }
    if key.modifiers.contains(KeyModifiers::SHIFT) && ('1'..='9').contains(&c) {
        return Some(c as usize - '1' as usize);
    }
    None
}

fn blocked_jump(snap: &hc::Snapshot, selected: usize, dir: i32) -> Option<usize> {
    let blocked = blocked_indices(snap);
    if blocked.is_empty() {
        return None;
    }
    if dir > 0 {
        Some(
            *blocked
                .iter()
                .find(|&&i| i > selected)
                .unwrap_or(&blocked[0]),
        )
    } else {
        Some(
            *blocked
                .iter()
                .rev()
                .find(|&&i| i < selected)
                .unwrap_or(blocked.last().unwrap()),
        )
    }
}

/// Built-in Alt direction chords (refs #452): one scheme
/// per layer — Alt+Up/Down stacked pane, Alt+Left/Right
/// tab, Alt+Shift+Up/Down space (within machine),
/// Alt+Shift+Left/Right machine. Alt+PgUp/PgDn removed
/// (some terminals send only ESC for it); blocked jump
/// is Ctrl+j + strip click. Exact modifier matching:
/// Alt-only and Alt+Shift are distinct; Ctrl/Super/Meta
/// combos are never stolen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AltDir {
    StackNext,
    StackPrev,
    TabNext,
    TabPrev,
    SpaceNext,
    SpacePrev,
    MachineNext,
    MachinePrev,
}

fn alt_direction(key: &crossterm::event::KeyEvent) -> Option<AltDir> {
    use crossterm::event::KeyCode;
    let alt_only = key.modifiers == KeyModifiers::ALT;
    let alt_shift = key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT);
    Some(match (key.code, alt_only, alt_shift) {
        (KeyCode::Down, true, _) => AltDir::StackNext,
        (KeyCode::Up, true, _) => AltDir::StackPrev,
        (KeyCode::Right, true, _) => AltDir::TabNext,
        (KeyCode::Left, true, _) => AltDir::TabPrev,
        (KeyCode::Down, _, true) => AltDir::SpaceNext,
        (KeyCode::Up, _, true) => AltDir::SpacePrev,
        (KeyCode::Right, _, true) => AltDir::MachineNext,
        (KeyCode::Left, _, true) => AltDir::MachinePrev,
        _ => return None,
    })
}

fn alt_direction_action(dir: AltDir) -> config::Action {
    match dir {
        AltDir::StackNext => config::Action::StackNext,
        AltDir::StackPrev => config::Action::StackPrev,
        AltDir::TabNext => config::Action::TabNext,
        AltDir::TabPrev => config::Action::TabPrev,
        AltDir::SpaceNext => config::Action::SpaceNext,
        AltDir::SpacePrev => config::Action::SpacePrev,
        AltDir::MachineNext => config::Action::MachineNext,
        AltDir::MachinePrev => config::Action::MachinePrev,
    }
}

/// Is there anything for this chord to switch to? When
/// not, the chord passes to the program untouched
/// (stack off / 1 pane, 1 tab, 1 space, 1 machine)
/// instead of being stolen for a no-op (refs #452).
fn alt_direction_can_switch(dir: AltDir, app: &App, snap: &hc::Snapshot) -> bool {
    match dir {
        AltDir::StackNext | AltDir::StackPrev => {
            stack_active(app, snap)
                && stack_indices(app, snap).is_some_and(|v| v.len() >= 2)
        }
        AltDir::TabNext | AltDir::TabPrev => app.tabs.len() >= 2,
        AltDir::SpaceNext | AltDir::SpacePrev => {
            app.spaces_in_machine(snap, &app.current_machine(snap)).len() >= 2
        }
        AltDir::MachineNext | AltDir::MachinePrev => {
            app.machines_with_spaces(snap).len() >= 2
        }
    }
}

/// What an Alt direction chord does in this state.
/// Pass-through only reaches the program from Pane focus
/// (the typing target); from Sidebar/Mod the chord is
/// consumed with a hint, never run as its plain key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AltOutcome {
    Switch,
    PassToProgram,
    NothingToSwitch,
}

/// Why an Alt direction chord has nothing to switch to,
/// named in the pass-through status hint so a silent
/// pass-through is never indistinguishable from a
/// broken chord (refs #452 follow-up).
fn alt_pass_reason(dir: AltDir, app: &App, _snap: &hc::Snapshot) -> &'static str {
    match dir {
        AltDir::StackNext | AltDir::StackPrev => {
            if !app.stack && app.space_stack.is_none() {
                "stack off"
            } else if app.zoom.is_some() {
                "zoomed"
            } else {
                "1 pane"
            }
        }
        AltDir::TabNext | AltDir::TabPrev => "1 tab",
        AltDir::SpaceNext | AltDir::SpacePrev => "1 space",
        AltDir::MachineNext | AltDir::MachinePrev => "1 machine",
    }
}

fn alt_pass_hint(
    dir: AltDir,
    key: &crossterm::event::KeyEvent,
    app: &App,
    snap: &hc::Snapshot,
) -> String {
    let label = chord_for_key(key)
        .map(|c| chord_label(&c))
        .unwrap_or_default();
    format!("{label} \u{2192} program ({})", alt_pass_reason(dir, app, snap))
}

fn alt_direction_outcome(
    dir: AltDir,
    app: &App,
    snap: &hc::Snapshot,
) -> AltOutcome {
    if alt_direction_can_switch(dir, app, snap) {
        AltOutcome::Switch
    } else if app.typing(snap) {
        AltOutcome::PassToProgram
    } else {
        AltOutcome::NothingToSwitch
    }
}

/// Modal landing after an action (refs #525 slice 1).
/// Spawn/picker/rename landings are set at their sites
/// (a refused spawn must not TYPE); this covers the
/// sticky COMMAND categories: navigation, close, focus
/// cycle/spatial, overlays, and chrome/view toggles.
/// ModeType/ModeCommand/Focus/LockedToggle/SendPrefix/
/// Draft/Mod/RunCommand/Unsupported/Disabled/Quit and
/// the spawn family keep the mode their handler set.
fn mode_after_action(action: &config::Action, app: &mut App, snap: &hc::Snapshot) {
    use config::Action as A;
    match action {
        A::SelectNext
        | A::SelectPrev
        | A::SelectIndex(_)
        | A::SpaceNext
        | A::SpacePrev
        | A::MachineNext
        | A::MachinePrev
        | A::StackNext
        | A::StackPrev
        | A::BlockedNext
        | A::BlockedPrev
        | A::SpaceSelect(_)
        | A::Unfocus
        | A::FocusNext
        | A::FocusPrev
        | A::FocusLeft
        | A::FocusDown
        | A::FocusUp
        | A::FocusRight
        | A::TabNext
        | A::TabPrev
        | A::TabSelect(_)
        | A::CloseTab
        | A::CloseTabOnly
        | A::CloseTabKill(_)
        | A::KillPane(_)
        | A::Help
        | A::Menu
        | A::ModPicker
        | A::PanePicker
        | A::MovePicker
        | A::CloseMod
        | A::ZoomToggle
        | A::StackToggle
        | A::DebugToggle
        | A::PinToggle
        | A::BookmarkToggle
        | A::ToggleSidebar
        | A::LayoutSwitch(_)
        | A::Refresh
        | A::Redraw
        | A::ReloadConfig
        | A::ReportIssue => app.enter_command(snap),
        _ => {}
    }
}

/// Unknown COMMAND key hint (refs #525): the key is
/// consumed, never leaked to the pane, and the hint
/// names the TYPE route + help.
fn unknown_command_hint(
    key: &crossterm::event::KeyEvent,
    cfg: &config::Config,
) -> String {
    let label = chord_for_key(key)
        .map(|c| chord_label(&c))
        .unwrap_or_else(|| match key.code {
            KeyCode::Char(c) => c.to_string(),
            other => format!("{other:?}").to_lowercase(),
        });
    format!(
        "COMMAND: no binding for {label} \u{2014} i type \u{b7} ?ask \u{b7} /commands \u{b7} {} ? help",
        prefix_label(&cfg.prefix)
    )
}

/// Run a direction action (Alt default, keys.json, mod
/// hotkey, or herdr.run all land the same way): focus
/// lands in the pane, zoom exits, status names the
/// target. None when there is nothing to switch to —
/// the Alt route passes the chord to the program then;
/// an explicitly bound action reports it honestly.
fn apply_direction_action(
    action: &config::Action,
    app: &mut App,
    snap: &hc::Snapshot,
) -> Option<String> {
    match action {
        config::Action::StackNext => cycle_stack(app, snap, true),
        config::Action::StackPrev => cycle_stack(app, snap, false),
        config::Action::TabNext | config::Action::TabPrev => {
            exit_space_stack(app, snap);
            if !app.cycle_tab(*action == config::Action::TabNext, snap) {
                return None;
            }
            app.zoom = None;
            app.land_command(snap);
            Some(app.tab_label())
        }
        config::Action::SpaceNext | config::Action::SpacePrev => {
            exit_space_stack(app, snap);
            let id = app.cycle_space(snap, *action == config::Action::SpaceNext)?;
            // Landing outside a pin tab leaves it, like
            // the blocked jump (refs #452).
            app.force_leave_pin_tab(snap);
            app.zoom = None;
            app.land_command(snap);
            // Always machine·space: a machine change is
            // never silent.
            Some(format!("space {}\u{b7}{}", id.machine, id.name))
        }
        config::Action::MachineNext | config::Action::MachinePrev => {
            exit_space_stack(app, snap);
            let id = app.cycle_machine_direction(
                snap,
                *action == config::Action::MachineNext,
            )?;
            app.force_leave_pin_tab(snap);
            app.zoom = None;
            app.land_command(snap);
            Some(format!("space {}\u{b7}{}", id.machine, id.name))
        }
        config::Action::BlockedNext | config::Action::BlockedPrev => {
            let dir = if *action == config::Action::BlockedNext { 1 } else { -1 };
            let idx = blocked_jump(snap, app.selected, dir)?;
            app.selected = idx;
            app.force_leave_pin_tab(snap);
            app.zoom = None;
            app.land_command(snap);
            Some(format!("needs you: {}", snap.terminals[idx].label))
        }
        _ => None,
    }
}


/// Row for the input line inside the output pane: directly
/// under the last output line, never separated by blank rows
/// (#58 follow-up). When output fills the pane, the last
/// interior row is reserved for input and output scrolls.
fn input_row_y(inner: ratatui::layout::Rect, output_len: usize) -> Option<u16> {
    if inner.height == 0 {
        return None;
    }
    let shown = output_len.min(inner.height.saturating_sub(1) as usize);
    Some(inner.y + shown as u16)
}


/// Longest prompt line we recognize (#284). hc screens are
/// 200 cells wide, so a prompt can legitimately run to that
/// (user@host plus a deep/versioned directory easily passes
/// the old 80-char cap, which left the real prompt in the
/// output and put a synthetic `$ ` row — and the cursor —
/// on a new line below it). The character/token guards below
/// still reject prices, history lines, and sentences.
const MAX_PROMPT_CHARS: usize = 200;

/// Parse a prompt-only last output line as PS1 (#96):
/// `$`, `#`, `~ #`, `user@host:~$`, `[user@host dir]$`,
/// `bash-5.2$`. Returns it with one trailing space. A normal
/// shell prompt is the input row — no placeholder text.
fn parse_shell_prompt(line: &str) -> Option<String> {
    let s = line.trim_end();
    let last = s.chars().last()?;
    if !matches!(last, '$' | '#' | '%') || s.chars().count() > MAX_PROMPT_CHARS {
        return None;
    }
    if s.len() == 1 {
        return Some(format!("{s} "));
    }
    // Prompt-ish characters only; reject sentences/prices.
    if !s.chars().all(|c| c.is_alphanumeric()
        || matches!(c, ' ' | '_' | '-' | '.' | '/' | '~' | ':' | '@' | '[' | ']' | '(' | ')' | '$' | '#' | '%'))
    {
        return None;
    }
    let body = s[..s.len() - last.len_utf8()].trim_end();
    if body.is_empty() || body.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let tokens: Vec<&str> = body.split_whitespace().collect();
    if tokens.last().is_some_and(|t| t.chars().all(|c| c.is_ascii_digit())) {
        return None; // "total 100$" is a price, not PS1
    }
    let promptish = body.contains('@') || body.contains('~')
        || body.contains('/') || body.contains(':')
        || body.starts_with('[') || tokens.len() <= 2;
    if !promptish || tokens.len() > 3 {
        return None;
    }
    Some(format!("{s} "))
}

/// Prompt for the selected terminal plus how many output
/// lines to display above it. When the terminal's last
/// non-blank line is its shell prompt (real hc shell:
/// `~ #`), that line *becomes* the input row instead of
/// being duplicated above it. Otherwise fall back to `$ `,
/// or `# ` when this process runs as root.
fn shell_prompt(output: &[String]) -> (String, usize) {
    if let Some(i) = output.iter().rposition(|l| !l.trim().is_empty()) {
        if let Some(prompt) = parse_shell_prompt(&output[i]) {
            return (prompt, i);
        }
    }
    let root = ["USER", "LOGNAME"].iter()
        .any(|k| std::env::var(k).is_ok_and(|v| v == "root"));
    (if root { "# ".into() } else { "$ ".into() }, output.len())
}

/// Cells the prompt may take in an input row of `width`
/// (#284): everything except a minimum typing room (typed
/// text scrolls horizontally past that, cursor always
/// visible), with a half-width floor so very narrow panes
/// still show the prompt tail beside some typing room.
/// The old half-pane cap truncated even prompts that fit
/// in full, leaving the cursor short of the prompt's end.
fn prompt_budget(width: u16) -> usize {
    const MIN_TYPING_CELLS: usize = 12;
    let width = width as usize;
    width
        .saturating_sub(MIN_TYPING_CELLS)
        .max(width / 2)
        .max(2)
}

/// The terminal input line, drawn *inside* the
/// terminal/output pane directly under the output (#58) —
/// PS1 prompt ($ / # / user@host:~$), typed text, cursor —
/// never in the bottom status bar.
/// Long lines scroll horizontally to keep the cursor visible.
/// Returns the cursor cell (for the real terminal cursor)
/// when the pane is focused.
fn draw_input_row(
    f: &mut Frame,
    area: ratatui::layout::Rect,
    app: &App,
    cfg: &config::Config,
    prompt: &str,
    typing: bool,
) -> Option<(u16, u16)> {
    if area.width < 3 || area.height == 0 {
        return None;
    }
    // Cursor/accent only in TYPE (refs #525); in COMMAND
    // the draft stays visible but dim, no cursor.
    let focused = typing;
    let accent = color(&cfg.palette.accent);
    let fg = color(&cfg.palette.foreground);
    // Shell-like (#287): no whole-line highlight — a plain
    // shell paints prompt + typed text + cursor on the normal
    // background, and a full-width selection fill reads as
    // selected text (worst at wide browser-terminal sizes).
    // Focus shows as the accent prompt + reversed cursor cell
    // only; the fallback/demo row matches the live row.
    let bg = color(&cfg.palette.background);
    let prompt_style = if focused {
        Style::default().fg(accent).bg(bg).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(color(&cfg.palette.dim)).bg(bg)
    };
    let text_style = Style::default().fg(fg).bg(bg);
    let chars: Vec<char> = app.input.chars().collect();
    let cursor = app.input_cursor.min(chars.len());
    // PS1 prompt (#96, #284): show it in full, cursor at its
    // end, whenever it fits leaving typing room — like the
    // shell itself. Left-truncate (…@host:~$) only when the
    // prompt would crowd typing out on a narrow pane.
    let max_prompt = prompt_budget(area.width);
    let shown_prompt: String = if display_width(prompt) > max_prompt {
        // Tail kept within max_prompt cells (#108).
        truncate_left(prompt, max_prompt)
    } else {
        prompt.to_string()
    };
    let prompt_width = display_width(&shown_prompt);
    // Cells available for text+cursor after the prompt.
    let avail = (area.width as usize).saturating_sub(prompt_width).max(1);
    let mut start = cursor;
    let mut before_width = 0;
    while start > 0 {
        let w = char_width(chars[start - 1]);
        if before_width + w >= avail {
            break;
        }
        before_width += w;
        start -= 1;
    }
    let mut spans = vec![Span::styled(shown_prompt, prompt_style)];
    if chars.is_empty() {
        // Normal shell: prompt + cursor, no placeholder (#96).
        if focused {
            spans.push(Span::styled(
                " ",
                text_style.add_modifier(Modifier::REVERSED),
            ));
        }
        f.render_widget(
            Paragraph::new(Line::from(spans)).style(Style::default().bg(bg)),
            area,
        );
        return focused.then_some((area.x + prompt_width as u16, area.y));
    }
    let before: String = chars[start..cursor].iter().collect();
    if !before.is_empty() {
        spans.push(Span::styled(before, text_style));
    }
    let cursor_char = chars.get(cursor).copied().unwrap_or(' ');
    spans.push(Span::styled(
        cursor_char.to_string(),
        if focused {
            text_style.add_modifier(Modifier::REVERSED)
        } else {
            Style::default().fg(color(&cfg.palette.dim)).bg(bg)
        },
    ));
    let mut after_end = (cursor + 1).min(chars.len());
    let mut used_width = before_width + char_width(cursor_char);
    while after_end < chars.len() {
        let w = char_width(chars[after_end]);
        if used_width + w > avail {
            break;
        }
        used_width += w;
        after_end += 1;
    }
    if cursor + 1 < after_end {
        let after: String = chars[cursor + 1..after_end].iter().collect();
        spans.push(Span::styled(after, text_style));
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(bg)),
        area,
    );
    focused.then_some((area.x + prompt_width as u16 + before_width as u16, area.y))
}

/// Short mod name for pane titles (#75): the mod directory
/// name for `mods/<name>/mod.js|main.js`, else the file stem
/// — never the full path (the path is in `--check`).
fn mod_short_name(path: &std::path::Path) -> String {
    let embedded = path.to_string_lossy().contains("(embedded)");
    let name = path.parent()
        .and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty() && n != "mods" && n != "." && n != "..")
        .unwrap_or_else(|| path.file_stem()
            .map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "mod".into()));
    if embedded {
        format!("{name} (embedded)")
    } else {
        name
    }
}

/// Terminal cell width of one char (#108): CJK/fullwidth glyphs take
/// two cells, combining/zero-width marks and controls take none.
fn char_width(c: char) -> usize {
    let cp = c as u32;
    if cp < 0x20 || (0x7f..0xa0).contains(&cp) {
        return 0;
    }
    if matches!(
        cp,
        0x0300..=0x036f
            | 0x0483..=0x0489
            | 0x0591..=0x05bd
            | 0x0610..=0x061a
            | 0x064b..=0x065f
            | 0x0670
            | 0x06d6..=0x06dc
            | 0x0e31
            | 0x0e34..=0x0e3a
            | 0x0e47..=0x0e4e
            | 0x1ab0..=0x1aff
            | 0x1dc0..=0x1dff
            | 0x200b..=0x200f
            | 0x20d0..=0x20f0
            | 0xfe00..=0xfe0f
            | 0xfe20..=0xfe2f
            | 0xfeff
    ) {
        return 0;
    }
    if matches!(
        cp,
        0x1100..=0x115f
            | 0x2e80..=0x303e
            | 0x3041..=0x33ff
            | 0x3400..=0x4dbf
            | 0x4e00..=0x9fff
            | 0xa000..=0xa4cf
            | 0xac00..=0xd7a3
            | 0xf900..=0xfaff
            | 0xfe10..=0xfe19
            | 0xfe30..=0xfe6f
            | 0xff00..=0xff60
            | 0xffe0..=0xffe6
            | 0x1f300..=0x1f64f
            | 0x1f900..=0x1f9ff
            | 0x20000..=0x2fffd
            | 0x30000..=0x3fffd
    ) {
        return 2;
    }
    1
}

fn display_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// Keep the tail of `text` within `width` cells, prefixing an ellipsis (#108).
fn truncate_left(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let mut kept: Vec<char> = Vec::new();
    let mut used = 0;
    for c in text.chars().rev() {
        let w = char_width(c);
        if used + w > width - 1 {
            break;
        }
        kept.push(c);
        used += w;
    }
    kept.reverse();
    std::iter::once('…').chain(kept).collect()
}

/// Truncate to `width` cells with a trailing ellipsis, so text
/// never jams mid-word against a border (self-review nonsense).
fn ellipsize(text: &str, width: usize) -> String {
    if display_width(text) <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = char_width(c);
        if used + w > width - 1 {
            break;
        }
        out.push(c);
        used += w;
    }
    out + "…"
}

/// Display name for the configured prefix chord (#152):
/// ctrl-b -> Ctrl+B, ctrl-shift-p -> Ctrl+Shift+P. The prefix
/// is configurable (`"prefix"` in settings.json, default
/// ctrl+b), so hints/help must name the configured chord,
/// never a hard-coded Ctrl+B.
/// Config-form prefix spec (`ctrl+b`), as written in
/// settings.json — `describe()` spells it `ctrl-b`, which is
/// display text, not a settings value mods can compare.
fn prefix_spec(prefix: &config::Chord) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if prefix.ctrl {
        parts.push("ctrl");
    }
    if prefix.alt {
        parts.push("alt");
    }
    if prefix.shift {
        parts.push("shift");
    }
    if prefix.cmd {
        parts.push("cmd");
    }
    parts.push(&prefix.key);
    parts.join("+")
}

fn prefix_label(prefix: &config::Chord) -> String {
    prefix
        .describe()
        .split('-')
        .map(|p| {
            let mut c = p.chars();
            match c.next() {
                Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Short prefix for space-expensive status/hover hints
/// (refs #398): plain Ctrl+<char> reads `^B` (so help is
/// `^B?`, 3 cells saved vs `Ctrl+B ?`); any other chord
/// keeps the full `prefix_label` so it stays honest.
/// Guide/menu/help-overlay notation stays `Ctrl+B`.
fn prefix_short_label(prefix: &config::Chord) -> String {
    let mut chars = prefix.key.chars();
    if prefix.ctrl && !prefix.alt && !prefix.shift && !prefix.cmd {
        if let (Some(c), None) = (chars.next(), chars.next()) {
            return format!("^{}", c.to_uppercase());
        }
    }
    prefix_label(prefix)
}


/// Mod `input` key mapping (#413): one key -> one
/// `ModWatcher::input` op, matching the pane input line
/// (Ctrl+A/E/U/K/W). Esc (blur to pane) and Tab/Shift+Tab
/// (cycle fields) are host-handled, not ops. `None` =
/// swallow the key: while a field has keyboard, plain
/// typing is the field's, never sidebar/mod plain keys.
fn mod_input_op(
    key: &crossterm::event::KeyEvent,
    multiline: bool,
) -> Option<(&'static str, String)> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let op = |name: &'static str| Some((name, String::new()));
    match key.code {
        // Textarea: Enter is a newline; Ctrl+Enter submits,
        // Alt+Enter fallback (legacy terminals send Ctrl+J
        // for Ctrl+Enter, handled in the ctrl-char arm).
        KeyCode::Enter if multiline && (ctrl || alt) => op("submit"),
        KeyCode::Enter if multiline => op("newline"),
        KeyCode::Enter => op("submit"),
        KeyCode::Up if multiline => op("up"),
        KeyCode::Down if multiline => op("down"),
        KeyCode::Backspace => op("backspace"),
        KeyCode::Delete => op("delete"),
        KeyCode::Left => op("left"),
        KeyCode::Right => op("right"),
        KeyCode::Home => op("home"),
        KeyCode::End => op("end"),
        KeyCode::Char(c) if ctrl && !alt => match c.to_ascii_lowercase() {
            'a' => op("home"),
            'e' => op("end"),
            'u' => op("kill_line"),
            'k' => op("kill_to_end"),
            'w' => op("delete_word"),
            'j' if multiline => op("submit"),
            _ => None,
        },
        KeyCode::Char(c)
            if !key.modifiers.intersects(
                KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER,
            ) =>
        {
            Some(("insert", c.to_string()))
        }
        _ => None,
    }
}

/// Next/prev mod `input` field id in render order (#413),
/// wrapping. `None` when the mod renders no fields.
fn mod_input_cycle(
    node: &ratatui_shell::UiNode,
    current: &str,
    forward: bool,
) -> Option<String> {
    let ids = node.input_ids();
    if ids.is_empty() {
        return None;
    }
    let pos = ids.iter().position(|id| id == current).unwrap_or(0);
    let next = if forward {
        (pos + 1) % ids.len()
    } else {
        (pos + ids.len() - 1) % ids.len()
    };
    Some(ids[next].clone())
}

/// Status hint when `prefix+x`/`prefix+shift+x` can close
/// nothing (last tab, no split). Semantics are unchanged —
/// x closes the split pane, else the tab, never the mod
/// dock — so with a mod shown the hint must say that and
/// name the way to close the mod (picker None row), or the
/// key reads as dead. `prefix` is the configured chord's
/// display name (`Ctrl+B` by default), never hard-coded.
fn close_nothing_hint(mod_shown: bool, prefix: &str) -> String {
    if mod_shown {
        format!("last tab · x won't close mod — {prefix} m → None")
    } else {
        format!("last tab — {prefix} c opens another")
    }
}

/// Refusal feedback for `prefix+v`/`prefix+-` when the
/// split cannot happen honestly (#293). There is no
/// pane-count limit and nothing is ever evicted; a
/// target outside the active tab's tree is not refused
/// — the split follows the visible pane to its own
/// tab (refs #630, see `prepare_split`), and the size
/// check runs against that landing tree. A split is
/// refused before anything spawns only when a
/// resulting pane would be smaller than 8x4 cells at
/// the current size. `output`
/// is the current terminal-pane area (None when a mod
/// fills the main area); `prefix` is the configured
/// chord's display name, never hard-coded.
/// Space stack is view-only (refs #556): explicit
/// split beside/below (keys, menu, chrome buttons,
/// drag edge, pane picker, mod pane.split) is refused
/// with feedback naming the `~` exit — never a silent
/// tab split-tree mutation. `prefix+c` stays the spawn
/// door (joins the stack expanded, tree untouched).
fn space_stack_view_only_refusal() -> String {
    "split refused \u{2014} space stack view-only; ~ exits, then split"
        .into()
}

fn split_refusal(
    app: &App,
    target: &str,
    dir: SplitDir,
    output: Option<ratatui::layout::Rect>,
    bordered: bool,
    prefix: &str,
) -> Option<String> {
    if app.space_stack.is_some() {
        return Some(space_stack_view_only_refusal());
    }
    let (mut tree, stacked) = app.split_landing(target);
    let output = match output {
        Some(output) => output,
        None => {
            return Some(
                "split refused \u{2014} no terminal pane area (mod fills main); close the mod first, nothing spawned"
                    .into(),
            )
        }
    };
    if !tree.split(target, dir, "\u{0}new-pane") {
        return Some("split refused \u{2014} target pane not in this tab".into());
    }
    // Stacked (refs #351): the new pane joins the tree
    // expanded+focused, still stacked — its rendered size
    // is the stack expanded rect (full width, height after
    // the capped title block), not its split-tree rect, so
    // the 8x4 tree check would refuse splits that render
    // fine. Refuse only when the expanded pane itself
    // would be unusable.
    if stacked && app.zoom.is_none() {
        // Collapsed title rows only; expanded header is
        // its title row (#351).
        let n = tree.pane_count().saturating_sub(1);
        let cap = ((output.height / 2) as usize).max(1).min(n);
        let block = if n <= cap { n } else { cap };
        let expanded_h = output.height.saturating_sub(block as u16);
        if output.width < 8 || expanded_h < 4 {
            return Some(format!(
                "pane too small to split here \u{2014} stacked pane needs 8x4 cells; widen the terminal or close a pane ({prefix} x), nothing spawned"
            ));
        }
        return None;
    }
    if tree
        .rects(output, bordered)
        .iter()
        .any(|(_, r)| r.width < 8 || r.height < 4)
    {
        return Some(format!(
            "pane too small to split here \u{2014} each pane needs 8x4 cells; widen the terminal or close a pane ({prefix} x), nothing spawned"
        ));
    }
    None
}

/// One visible M1 chrome symbol (refs #301): a single
/// cell (report-issue text is wider), its label + shortcut
/// hint for hover, and whether it can act right now.
/// Computed once from the same geometry draw uses, shared
/// by draw and mouse hit-testing so they never disagree.
#[derive(Debug, Clone)]
struct ChromeTarget {
    kind: ChromeKind,
    x: u16,
    y: u16,
    w: u16,
    /// Display glyph(s): one cell for chrome symbols, up
    /// to 4 cells for the mod badge (dynamic text, #355).
    glyph: String,
    label: String,
    hint: String,
    enabled: bool,
}

/// Compact chrome: configured, or forced by a narrow frame
/// (refresh/zoom drop into the ≡ menu, refs #301).
fn chrome_compact(cfg: &config::Config, width: u16) -> bool {
    cfg.click_bar == config::ClickBar::Compact || width < 80
}

fn chrome_glyph(kind: ChromeKind, cfg: &config::Config, sidebar_visible: bool) -> &'static str {
    let ascii = cfg.icons == config::IconSet::Ascii;
    match kind {
        ChromeKind::NewTab => "+",
        ChromeKind::NewStackPane(_) | ChromeKind::NewSpace => "+",
        ChromeKind::RenameSpace => if ascii { "e" } else { "\u{270e}" },
        ChromeKind::BookmarkSpace => if ascii { "*" } else { "\u{2605}" },
        ChromeKind::RemoveTabOnly => if ascii { "x" } else { "\u{00d7}" },
        ChromeKind::CloseTab(_)
        | ChromeKind::ClosePane(_)
        | ChromeKind::CloseUnavailable(_)
        | ChromeKind::ProjectRevoke(_)
        | ChromeKind::CloseMod => {
            if ascii { "x" } else { "\u{00d7}" }
        }
        ChromeKind::SplitBeside(_) => "|",
        ChromeKind::SplitBelow(_) => "-",
        ChromeKind::ZoomPane(_) => {
            if ascii { "^" } else { "\u{2197}" }
        }
        ChromeKind::StackPane(_) => {
            if ascii { "S" } else { "\u{25a4}" }
        }
        // Flag only on current/focused pane
        // header, click pin/unpin; pin tab hover glyph-free.
        ChromeKind::PinPane(_) | ChromeKind::FlagTab(_) => {
            if ascii { "*" } else { "\u{2691}" }
        }
        ChromeKind::PinTab(_) | ChromeKind::CopyPaneId(_) => "",
        ChromeKind::ToggleSidebar => match (ascii, sidebar_visible) {
            (true, true) => "<",
            (true, false) => ">",
            (false, true) => "\u{25c0}",
            (false, false) => "\u{25b6}",
        },
        ChromeKind::ModPicker => {
            if ascii { "M" } else { "\u{25c6}" }
        }
        ChromeKind::Menu => {
            if ascii { "=" } else { "\u{2261}" }
        }
        ChromeKind::Help => "?",
        // Coloured letter, not a rare glyph (refs #301).
        ChromeKind::Refresh => "r",
        ChromeKind::DebugOverlay => "D",
        ChromeKind::Cm
        | ChromeKind::ModBadge
        | ChromeKind::PinnedMod(_)
        | ChromeKind::PinnedOverflow
        | ChromeKind::DirMod(_)
        | ChromeKind::ProjectMod(_)
        | ChromeKind::TrustAllow
        | ChromeKind::TrustDeny
        | ChromeKind::ReportIssue
        | ChromeKind::ModeType
        | ChromeKind::ModeCommand
        | ChromeKind::Handover
        | ChromeKind::Quit => "",
        ChromeKind::SharePane(_) | ChromeKind::JoinShare | ChromeKind::SharesList => {
            if ascii { "S" } else { "\u{2197}" }
        }
    }
}

/// Short pane-id: hc address is already tiny (`t7`,
/// remote `box/t3` -> `t3`); verified on real hc 0.1.23
/// that a prefix (`t`) does NOT resolve, so never
/// truncate further.
fn pane_short_id(address: &str) -> &str {
    address.rsplit('/').next().unwrap_or(address)
}

/// Full copy identity `host\u{b7}pane-id` (display form;
/// hc itself resolves `t7` / `box/t3`, not this label).
fn pane_copy_id(snap: &hc::Snapshot, t: &hc::Entry) -> String {
    let id = terminal_machine_id(snap, t);
    let host = machine_nodes(snap)
        .into_iter()
        .find(|n| n.id == id)
        .map(|n| n.label)
        .unwrap_or(id);
    format!("{host}\u{b7}{}", pane_short_id(&t.address))
}

/// Pane title name without the address prefix (the tiny
/// short id sits separately in the header, refs #446).
fn pane_title_name(t: &hc::Entry) -> &str {
    t.label
        .strip_prefix(&format!("{} ", t.address))
        .unwrap_or(&t.label)
}

fn chrome_targets(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
) -> Vec<ChromeTarget> {
    // Trust prompt is modal (refs #582): only its two
    // buttons are clickable, in every click_bar mode.
    if app.trust_prompt.is_some() {
        let rect = trust_prompt_rect(frame);
        if rect.width < 30 || rect.height < 7 {
            return Vec::new();
        }
        return vec![
            ChromeTarget {
                kind: ChromeKind::TrustAllow,
                x: rect.x + 2,
                y: rect.y + 5,
                w: 22,
                glyph: "[y] Allow and remember".into(),
                label: "allow project mod".into(),
                hint: "y".into(),
                enabled: true,
            },
            ChromeTarget {
                kind: ChromeKind::TrustDeny,
                x: rect.x + 27,
                y: rect.y + 5,
                w: 12,
                glyph: "[n/Esc] Deny".into(),
                label: "deny project mod".into(),
                hint: "n / Esc".into(),
                enabled: true,
            },
        ];
    }
    if cfg.click_bar == config::ClickBar::Off || frame.width < 40 || frame.height < 5 {
        return Vec::new();
    }
    let compact = chrome_compact(cfg, frame.width);
    // Hover hints render in the status bar: short prefix.
    let prefix = prefix_short_label(&cfg.prefix);
    let strip_rows = strip_rows_len(snap, app, cfg);
    let geo = match app.zoom {
        Some(z) => zoomed_geometry_strips(frame, cfg, layout, z, strip_rows),
        None => pane_geometry_strips(frame, cfg, layout, strip_rows),
    };
    let bordered = cfg.border_style.border_type().is_some();
    let mut out: Vec<ChromeTarget> = Vec::new();
    macro_rules! push {
        ($kind:expr, $x:expr, $y:expr, $label:expr, $hint:expr, $enabled:expr $(,)?) => {{
            let kind: ChromeKind = $kind;
            out.push(ChromeTarget {
                kind,
                x: $x,
                y: $y,
                w: 1,
                glyph: chrome_glyph(kind, cfg, cfg.sidebar_visible).to_string(),
                label: $label.to_string(),
                hint: $hint,
                enabled: $enabled,
            });
        }};
    }
    // Tab bar: `+` right after the brand, pins left,
    // merged pane icons right of center (refs #487),
    // main anchored right, tab close × inside each tab.
    let cluster_x = merged_cluster_x(&geo, cfg, app, snap);
    if cfg.show_tab_bar && app.zoom.is_none() {
        let right_len = tab_bar_right_len(snap, cfg);
        let regions = tab_regions_snap(
            frame.width,
            app,
            right_len,
            Some(snap),
            cluster_x,
            true,
            cfg.icons,
        );
        for (x0, x1, i) in &regions {
            if *i != app.active_tab
                || !tab_focused_full(app, *i, Some(snap))
            {
                // Hover names the full tab: pin identity,
                // or a folded flagged layout's typed name
                // + pane count (refs #631). Click switches.
                let hover_label = if app.tabs[*i].flagged && *i != app.active_tab {
                    let count = app.tabs[*i]
                        .split
                        .as_ref()
                        .map_or(1, |t| t.pane_count());
                    Some(if count > 1 {
                        format!("{}\u{b7}{count}p", app.tabs[*i].name)
                    } else {
                        app.tabs[*i].name.clone()
                    })
                } else {
                    tab_identity(app, *i, Some(snap))
                        .as_ref()
                        .map(pin_label)
                };
                if let Some(label) = hover_label {
                    out.push(ChromeTarget {
                        kind: ChromeKind::PinTab(*i),
                        x: *x0,
                        y: geo.tab_bar.y,
                        w: x1.saturating_sub(*x0),
                        glyph: String::new(),
                        label,
                        hint: tab_number(app, *i).map_or_else(|| "main tab".into(), |n| format!("{prefix} {n}")),
                        enabled: true,
                    });
                }
            }
            let folded_pin = tab_identity(app, *i, Some(snap)).is_some()
                && !tab_focused_full(app, *i, Some(snap));
            if x1.saturating_sub(*x0) >= 6 && !folded_pin {
                push!(
                    ChromeKind::CloseTab(*i),
                    x1 - 2,
                    geo.tab_bar.y,
                    "close tab",
                    if is_main_tab(app, *i) {
                        "main tab stays".into()
                    } else if app.tabs.len() > 1 {
                        format!("{prefix} x closes pane/tab")
                    } else {
                        "last tab \u{2014} cannot close".into()
                    },
                    app.tabs.len() > 1 && !is_main_tab(app, *i),
                );
            }
        }
        // Flag beside the active tab label (refs #631):
        // always visible, focus or not. Pushed after the
        // tab hover/close targets so its cell wins the
        // hit-test; label names the honest target.
        if let Some((x0, _, _)) = regions
            .iter()
            .find(|(_, _, i)| *i == app.active_tab)
        {
            push!(
                ChromeKind::FlagTab(app.active_tab),
                *x0,
                geo.tab_bar.y,
                app.flag_action_label(),
                format!("{prefix} Shift+p"),
                true,
            );
        }
        // `+` right after the brand (`>_ + 1lc …`,
        // refs #487): a fixed home that never moves as
        // pins come and go. Main anchors right; the
        // cluster (when showing) is left of main.
        if !app.tabs.is_empty() {
            let plus_x = brand_width(true) as u16;
            let limit = cluster_x
                .map(|cx| cx as u16)
                .or_else(|| {
                    regions
                        .iter()
                        .find(|(_, _, i)| is_main_tab(app, *i))
                        .map(|(mx0, _, _)| *mx0)
                })
                .unwrap_or(frame.width.saturating_sub(right_len as u16));
            if plus_x + 1 < limit {
                // #427: `+` is always a real tab; prefix+c
                // only means that while stack is off.
                let hint = if app.stack {
                    "menu: new tab".to_string()
                } else {
                    format!("{prefix} c")
                };
                push!(ChromeKind::NewTab, plus_x, geo.tab_bar.y, "new tab", hint, true);
            }
        }
    }
    // Terminal pane icons: merged into the tab row for
    // single/stack (refs #487, fixed slots ending three
    // cells before main), else on each split pane's
    // header top-right, flush to the pane's right edge
    // (borderless outer edge, refs #314). Order either
    // way: ⚑ ▤ | - ↗ ×. Both splits are direct buttons
    // (refs #301), acting on this pane; never dimmed for
    // pane count, only for an honest split refusal.
    let merged = cluster_x.is_some();
    if let Some(output) = geo.output {
        let panes: Vec<(usize, ratatui::layout::Rect)> =
            match visible_panes(app, snap, output, bordered) {
                Some(p) => p,
                None => snap
                    .terminals
                    .get(app.selected)
                    .map(|_| vec![(app.selected, output)])
                    .unwrap_or_default(),
            };
        for (idx, area) in panes {
            if !merged && (area.width < 12 || area.height < 3) {
                continue;
            }
            // Merged: close × is the cluster's last slot;
            // the same right-to-left stepping below lands
            // every icon in its fixed slot.
            let (right, y) = if merged {
                (
                    (cluster_x.unwrap() + MERGED_CLUSTER_W - 1) as u16,
                    geo.tab_bar.y,
                )
            } else {
                (area.x + area.width - 1, area.y)
            };
            let address = snap
                .terminals
                .get(idx)
                .map(|t| t.address.clone())
                .unwrap_or_default();
            // Unavailable pane (refs #638) always
            // closes, even single-tab/outside-tree:
            // slot removal / kill that pane only.
            let unavailable = snap
                .terminals
                .get(idx)
                .is_some_and(|t| app.entry_unavailable(t));
            let slot = snap.terminals.get(idx).is_some_and(|t| {
                t.status.as_deref() == Some("unavailable")
            });
            let close_enabled = unavailable
                || app
                    .split
                    .as_ref()
                    .is_some_and(|t| t.contains(&address))
                || app.tabs.len() > 1;
            push!(
                ChromeKind::ClosePane(idx),
                right,
                y,
                "close pane",
                if slot {
                    "removes unavailable slot".into()
                } else if close_enabled {
                    "kills everywhere".into()
                } else {
                    "last pane of last tab \u{2014} cannot close".into()
                },
                close_enabled,
            );
            let mut x = right.saturating_sub(2);
            // Merged row fits all five icons at 60 cols
            // (refs #487): maximize no longer drops in
            // compact there. Split headers keep the
            // compact drop.
            if merged || (!compact && area.width >= 18) {
                push!(
                    ChromeKind::ZoomPane(idx),
                    x,
                    y,
                    if app.zoom.is_some() { "unmaximize pane" } else { "maximize pane" },
                    format!("{prefix} z"),
                    true,
                );
                x = x.saturating_sub(2);
            }
            for (kind, dir, label, key) in [
                (ChromeKind::SplitBelow(idx), SplitDir::Horizontal, "split below", "-"),
                (ChromeKind::SplitBeside(idx), SplitDir::Vertical, "split beside", "v"),
            ] {
                let refusal = split_refusal(app, &address, dir, geo.output, bordered, &prefix);
                push!(
                    kind,
                    x,
                    y,
                    label,
                    refusal.clone().unwrap_or_else(|| format!("{prefix} {key}")),
                    refusal.is_none(),
                );
                x = x.saturating_sub(2);
            }
            // Stack toggle (refs #351/#427), left of the
            // splits: acts on this pane. Single pane flips
            // the flag (decides prefix+c, no title row);
            // dim only when this pane is outside the tab's
            // 2+ tree, with the honest reason.
            let outside_tree = app.split.as_ref().is_some_and(|t| {
                t.pane_count() >= 2 && !t.contains(&address)
            });
            push!(
                ChromeKind::StackPane(idx),
                x,
                y,
                if app.space_stack.is_some() {
                    "exit space stack"
                } else if app.stack && app.zoom.is_none() {
                    "split view"
                } else {
                    "stack view"
                },
                if app.space_stack.is_some() {
                    "~ exits".into()
                } else if outside_tree {
                    "select a split pane first".into()
                } else {
                    format!("{prefix} Shift+s")
                },
                app.space_stack.is_some() || !outside_tree,
            );
            // Flag only current/focused pane — and only
            // when the tab-bar flag is not showing (refs
            // #631): exactly one flag, beside the active
            // tab label while the tab bar is up, on the
            // pane header when it is hidden/zoomed.
            let pin_shown = idx == app.selected
                && app.focus_pane == FocusPane::Pane
                && app.pin_unavailable(snap).is_none()
                && !(cfg.show_tab_bar && app.zoom.is_none());
            if pin_shown {
                push!(
                    ChromeKind::PinPane(idx),
                    x.saturating_sub(2),
                    y,
                    app.flag_action_label(),
                    format!("{prefix} Shift+p"),
                    true,
                );
            }
            // Tiny short pane-id (refs #446): split/zoom
            // first at the header's left-top (`t1 claude
            // \u{25cf}`; stack expanded: after the
            // \u{25be} marker); merged single/stack
            // (refs #487) dim just left of the icon
            // cluster, one clear cell before the flag.
            // Click copies full host\u{b7}pane-id; title
            // name drops the address prefix so the id
            // shows once.
            if let Some(t) = snap.terminals.get(idx) {
                let short = pane_short_id(&t.address);
                if !short.is_empty() {
                    let short_w = display_width(short);
                    let x = if merged {
                        cluster_x
                            .unwrap()
                            .saturating_sub(short_w + 1) as u16
                    } else {
                        let stack_off = if idx == app.selected
                            && stack_active(app, snap) { 2 } else { 0 };
                        // Title padding space + left border
                        // cell when drawn (borderless edge:
                        // padding only).
                        let border_off = if bordered
                            && area.x > geo.pane_area.x { 1 } else { 0 };
                        area.x + 1 + border_off + stack_off
                    };
                    out.push(ChromeTarget {
                        kind: ChromeKind::CopyPaneId(idx),
                        x,
                        y,
                        w: short_w as u16,
                        glyph: short.to_string(),
                        label: format!("copy {}", pane_copy_id(snap, t)),
                        hint: "click copies".into(),
                        enabled: true,
                    });
                }
            }
        }
    }
    // Sidebar unavailable-row `×` (refs #638): one
    // cell at the row's right edge, only while the
    // row is selected or the pointer is on the row,
    // so a stuck pane always shows its close route
    // without spending a cell on every row. Click
    // closes/removes that pane only (KillPane);
    // hover names slot-vs-kill honestly.
    if cfg.sidebar_visible && geo.sidebar.width >= 10 {
        let rows = windowed_sidebar_rows(
            snap,
            app,
            sidebar_inner_height(&geo, app),
        );
        let right_border = if bordered
            && outer_borders(geo.sidebar, geo.pane_area)
                .contains(Borders::RIGHT)
        {
            1
        } else {
            0
        };
        let x = geo.sidebar.x + geo.sidebar.width - 1
            - right_border
            - cfg.padding.min(2);
        for (pos, row) in rows.iter().enumerate() {
            let SidebarRow::Terminal(i) = row else { continue };
            let Some(t) = snap.terminals.get(*i) else { continue };
            if !app.entry_unavailable(t) {
                continue;
            }
            let y = geo.sidebar.y + sidebar_title_rows(app) + pos as u16;
            let hovered = app.pointer.is_some_and(|(px, py)| {
                py == y
                    && px >= geo.sidebar.x
                    && px < geo.sidebar.x + geo.sidebar.width
            });
            if *i != app.selected && !hovered {
                continue;
            }
            let slot = t.status.as_deref() == Some("unavailable");
            push!(
                ChromeKind::CloseUnavailable(*i),
                x,
                y,
                if slot {
                    "remove unavailable slot"
                } else {
                    "close unavailable pane"
                },
                if slot {
                    format!("slot only \u{b7} {prefix} x")
                } else {
                    format!("kills everywhere \u{b7} {prefix} x")
                },
                true,
            );
        }
    }
    // Mod pane header top-right: picker + close mod.
    if geo.main.width >= 12 && geo.main.height >= 3 && layout.mod_shown() {
        let right = geo.main.x + geo.main.width - 1;
        push!(
            ChromeKind::CloseMod,
            right,
            geo.main.y,
            "close mod",
            format!("{prefix} m \u{2192} None"),
            true,
        );
        if !compact {
            push!(
                ChromeKind::ModPicker,
                right.saturating_sub(2),
                geo.main.y,
                "mod picker",
                format!("{prefix} m"),
                true,
            );
        }
    }
    // Status bar right (refs #446): only \u{2261} menu +
    // sidebar toggle visible, each a 3-cell touch target
    // (glyph centred) with a gap between and before CM.
    // Help/refresh/mod-picker live in the \u{2261} menu;
    // their keyboard routes are unchanged.
    if cfg.show_status_bar && geo.status_bar.width >= 40 {
        let cm_x = geo.status_bar.x + geo.status_bar.width - 3;
        let kinds = [ChromeKind::Menu, ChromeKind::ToggleSidebar];
        for (i, kind) in kinds.iter().enumerate() {
            // [3 touch][gap][3 touch][gap][CM 3]
            let x = cm_x - 8 + (i as u16) * 4;
            let (label, hint) = match kind {
                ChromeKind::Menu => ("menu", format!("{prefix} =")),
                ChromeKind::ToggleSidebar => (
                    if cfg.sidebar_visible { "hide sidebar" } else { "show sidebar" },
                    format!("{prefix} b"),
                ),
                _ => ("", String::new()),
            };
            out.push(ChromeTarget {
                kind: *kind,
                x,
                y: geo.status_bar.y,
                w: 3,
                glyph: format!(
                    " {} ",
                    chrome_glyph(*kind, cfg, cfg.sidebar_visible)
                ),
                label: label.to_string(),
                hint,
                enabled: true,
            });
        }
        out.push(ChromeTarget {
            kind: ChromeKind::Cm,
            x: cm_x,
            y: geo.status_bar.y,
            w: 3,
            glyph: String::new(),
            label: "herdr-cm".into(),
            hint: "click opens menu".into(),
            enabled: true,
        });
        // Mod badge (refs #355): clickable slot left of
        // the icon cluster; click opens/focuses the owner.
        // Absent entirely when click_bar=off (the badge
        // still renders as status, just not clickable) —
        // chrome_targets already returned empty then.
        if let (Some(badge), Some((x, cells, display))) = (
            &app.badge,
            badge_layout(cfg, app, snap, layout, geo.status_bar.width),
        ) {
            out.push(ChromeTarget {
                kind: ChromeKind::ModBadge,
                x: geo.status_bar.x + x as u16,
                y: geo.status_bar.y,
                w: cells as u16,
                glyph: display.clone(),
                label: format!("{} badge {display}", badge.mod_name),
                hint: match &badge.hotkey {
                    Some(hotkey) => format!("click opens \u{00b7} {hotkey}"),
                    None => "click opens".into(),
                },
                enabled: true,
            });
        }
        // Pinned mod buttons (refs #557): left of the
        // menu cluster, icon+badge, tooltip names the mod
        // + state + shortcut. click_bar=off returns no
        // targets above (buttons still render, keyboard
        // and menu still toggle).
        for button in pinned_layout(cfg, app, geo.status_bar.width) {
            let (kind, label, hint) = match button.idx {
                Some(idx) => (
                    ChromeKind::PinnedMod(idx),
                    format!("{} dock", cfg.pinned_mods[idx].display_label()),
                    pinned_hint(cfg, app, idx),
                ),
                None => (
                    ChromeKind::PinnedOverflow,
                    "pinned overflow".to_string(),
                    pinned_overflow_names(cfg, app, geo.status_bar.width).join(", "),
                ),
            };
            out.push(ChromeTarget {
                kind,
                x: geo.status_bar.x + button.x as u16,
                y: geo.status_bar.y,
                w: button.cells as u16,
                glyph: button.text,
                label,
                hint,
                enabled: true,
            });
        }
        // Dir/project badge door (refs #576/#582): one
        // badge for the focused pane, left of the pinned
        // block; hover names mod + dir + trust + key,
        // click opens (project mods through the trust
        // gate). click_bar=off returns no targets above
        // (badge still renders, prefix+d and the menu
        // row still open it).
        if let Some((x, cells, text, door)) =
            door_layout(cfg, app, snap, layout, geo.status_bar.width)
        {
            let (label, hint) = match door {
                BadgeDoor::Dir(idx) => (
                    format!("{} dir mod", cfg.dir_mods[idx].display_label()),
                    dir_hint(cfg, idx),
                ),
                BadgeDoor::Project(idx) => {
                    let found = project_mods_here(cfg, app, snap);
                    match found.mods.get(idx) {
                        Some(m) => (
                            format!("{} project mod", m.display_label()),
                            project_hint(cfg, m),
                        ),
                        None => ("project mod".into(), String::new()),
                    }
                }
                BadgeDoor::ProjectError => {
                    let found = project_mods_here(cfg, app, snap);
                    (
                        "project mods refused".into(),
                        found.error.clone().unwrap_or_default(),
                    )
                }
            };
            out.push(ChromeTarget {
                kind: door.kind(),
                x: geo.status_bar.x + x as u16,
                y: geo.status_bar.y,
                w: cells as u16,
                glyph: text,
                label,
                hint,
                enabled: true,
            });
        }
    }
    out
}

fn chrome_at(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    x: u16,
    y: u16,
) -> Option<ChromeTarget> {
    chrome_targets(frame, cfg, app, snap, layout)
        .into_iter()
        .rev()
        .find(|t| y == t.y && x >= t.x && x < t.x + t.w)
}

/// Hover-only chrome target (refs #486): a 1-cell icon
/// also hovers from the cells around it (one cell each
/// side, one row above/below), so a 1-cell drift never
/// drops the hover/tooltip. Click/press stays exactly
/// `chrome_at` — the gap cell between two icons 2 cells
/// apart can hover but can never mis-click either.
/// Wider targets (pin tab, pane-id, status touch slots,
/// badge) already have their width: exact only, so a
/// tab-wide hover never spills over the pane. Nearest
/// icon wins; an exact-distance tie (the shared gap
/// cell) keeps the currently hovered icon, else the
/// left/top one — deterministic either way, and a sweep
/// across icons still restarts the dwell per icon.
fn chrome_hover_at(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    x: u16,
    y: u16,
) -> Option<ChromeTarget> {
    let mut best: Option<(u16, bool, ChromeTarget)> = None;
    for t in chrome_targets(frame, cfg, app, snap, layout) {
        let dx = if x < t.x {
            t.x - x
        } else if x >= t.x + t.w {
            x - (t.x + t.w - 1)
        } else {
            0
        };
        let dy = y.abs_diff(t.y);
        if dx > 1 || dy > 1 || (t.w > 1 && (dx > 0 || dy > 0)) {
            continue;
        }
        let dist = dx + dy;
        let current = app.hover_chrome == Some(t.kind);
        let better = match &best {
            None => true,
            Some((bd, bc, bt)) => {
                dist < *bd
                    || (dist == *bd
                        && ((current && !bc)
                            || (current == *bc
                                && (t.y, t.x) < (bt.y, bt.x))))
            }
        };
        if better {
            best = Some((dist, current, t));
        }
    }
    best.map(|(_, _, t)| t)
}

/// Status-bar icon cluster span (refs #446): two 3-cell
/// touch targets (\u{2261} + sidebar toggle) + gap between
/// + gap before the CM slot = 8, in full and compact
/// alike (0 off-or-narrow). Chrome targets, segment
/// reserve and badge layout share this so nothing
/// slides under.
fn status_icon_span(cfg: &config::Config, width: u16) -> usize {
    if cfg.click_bar == config::ClickBar::Off || width < 40 {
        0
    } else {
        8
    }
}

/// Cells the status-bar chrome icons + CM slot reserve, so
/// status segments never slide under them (refs #301).
/// The mod badge (#355) reserves its cells + one gap on
/// top, in every click_bar mode (visible as status even
/// when not clickable).
fn status_chrome_reserve(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    width: u16,
) -> usize {
    let base = 4 + status_icon_span(cfg, width);
    // Pinned block (refs #557) reserves its cells + gap;
    // segments shrink, buttons/badges never truncate.
    let pinned = pinned_layout(cfg, app, width);
    let pinned_cells = match (pinned.first(), pinned.last()) {
        (Some(first), Some(last)) => last.x + last.cells - first.x + 1,
        _ => 0,
    };
    // Dir badge (refs #576) + setBadge slot reserve
    // their cells + one gap each; segments shrink.
    base + pinned_cells
        + door_layout(cfg, app, snap, layout, width)
            .map(|(_, cells, _, _)| cells + 1)
            .unwrap_or(0)
        + badge_layout(cfg, app, snap, layout, width)
            .map(|(_, cells, _)| cells + 1)
            .unwrap_or(0)
}

/// ≡ menu rows (refs #301): less-used actions one click
/// away, refresh/zoom always here (they drop off the bar
/// when compact), quit menu-only. Disabled rows stay
/// visible and dim with the honest reason in the hint.
fn menu_items(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
) -> Vec<(String, String, ChromeKind, bool)> {
    let prefix = prefix_label(&cfg.prefix);
    let sel = app.selected;
    let address = app.selected_address(snap).unwrap_or_default();
    let bordered = cfg.border_style.border_type().is_some();
    let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
    let geo = pane_geometry(frame, cfg, layout);
    let split_hint = |dir: SplitDir, key: &str| {
        split_refusal(app, &address, dir, geo.output, bordered, &prefix)
            .map(|r| (r, false))
            .unwrap_or_else(|| (format!("{prefix} {key}"), true))
    };
    let (beside_hint, beside_ok) = split_hint(SplitDir::Vertical, "v");
    let (below_hint, below_ok) = split_hint(SplitDir::Horizontal, "-");
    // Unavailable selected pane (refs #638): menu
    // close is always enabled, including
    // single-tab/outside-tree — it removes/kills
    // that pane only, never the tab.
    let selected_unavailable = app.selected_unavailable(snap);
    let selected_slot = snap.terminals.get(sel).is_some_and(|t| {
        t.status.as_deref() == Some("unavailable")
    });
    let close_pane_ok = selected_unavailable
        || app.split.as_ref().is_some_and(|t| t.contains(&address))
        || app.tabs.len() > 1;
    // #427: new tab is always a real tab (hint names
    // prefix+c only while stack is off, when the key
    // means that); new pane in stack is the mouse path
    // for prefix+c while stacked. Outside the tree it
    // still works — the split follows the visible
    // pane to its tab (refs #630).
    let mut items = vec![
        (
            "TYPE in pane".into(),
            "i / Enter / click pane".into(),
            ChromeKind::ModeType,
            !snap.terminals.is_empty(),
        ),
        (
            "COMMAND".into(),
            format!("{prefix} / click outside"),
            ChromeKind::ModeCommand,
            true,
        ),
        (
            if app.handover(snap) { "hand back (TYPE)".into() } else { "HANDOVER to agent".into() },
            format!("{prefix} o"),
            ChromeKind::Handover,
            !snap.terminals.is_empty(),
        ),
        (
            "new tab".into(),
            if app.stack || app.space_stack.is_some() {
                "menu".into()
            } else {
                format!("{prefix} c")
            },
            ChromeKind::NewTab,
            true,
        ),
        (
            if app.space_stack.is_some() {
                "new pane in space stack".into()
            } else {
                "new pane in stack".into()
            },
            if app.space_stack.is_some() {
                format!("{prefix} c")
            } else if !app.stack {
                format!("stack off \u{2014} {prefix} Shift+s")
            } else {
                format!("{prefix} c")
            },
            ChromeKind::NewStackPane(sel),
            app.space_stack.is_some() || app.stack,
        ),
        (
            "name focused (space/pane)".into(),
            format!("{prefix} n"),
            ChromeKind::NewSpace,
            true,
        ),
        (
            "rename space".into(),
            format!("{prefix} ,"),
            ChromeKind::RenameSpace,
            true,
        ),
        (
            if app.shown_space(snap).as_ref().is_some_and(|id| {
                id.dir.as_ref().is_some_and(|d| {
                    app.bookmarks.contains(&(id.machine.clone(), d.clone()))
                })
            }) {
                "remove bookmark".into()
            } else {
                "bookmark space".into()
            },
            format!("{prefix} Shift+b"),
            ChromeKind::BookmarkSpace,
            true,
        ),
        (
            "remove tab only".into(),
            if is_main_tab(app, app.active_tab) {
                "main tab stays".into()
            } else {
                "panes keep running".into()
            },
            ChromeKind::RemoveTabOnly,
            app.tabs.len() > 1 && !is_main_tab(app, app.active_tab),
        ),
        (
            "split beside".into(),
            beside_hint,
            ChromeKind::SplitBeside(sel),
            beside_ok,
        ),
        (
            "split below".into(),
            below_hint,
            ChromeKind::SplitBelow(sel),
            below_ok,
        ),
        (
            if app.zoom.is_some() {
                "unmaximize pane".into()
            } else {
                "maximize pane".into()
            },
            format!("{prefix} z"),
            ChromeKind::ZoomPane(sel),
            true,
        ),
        (
            if app.space_stack.is_some() {
                "exit space stack".into()
            } else if app.stack && app.zoom.is_none() {
                "split view".into()
            } else {
                "stack view".into()
            },
            if app.space_stack.is_some() {
                "~ exits".into()
            } else if app.split.as_ref().is_some_and(|t| {
                t.pane_count() >= 2 && !t.contains(&address)
            }) {
                "select a split pane first".into()
            } else {
                format!("{prefix} Shift+s")
            },
            ChromeKind::StackPane(sel),
            app.space_stack.is_some()
                || !app.split.as_ref().is_some_and(|t| {
                    t.pane_count() >= 2 && !t.contains(&address)
                }),
        ),
        (
            app.flag_action_label(),
            format!("{prefix} Shift+p"),
            ChromeKind::FlagTab(app.active_tab),
            true,
        ),
        (
            "close pane".into(),
            if selected_slot {
                "removes unavailable slot".into()
            } else if close_pane_ok {
                "kills everywhere".into()
            } else {
                "last pane of last tab".into()
            },
            ChromeKind::ClosePane(sel),
            close_pane_ok,
        ),
        (
            "close tab".into(),
            if is_main_tab(app, app.active_tab) {
                "main tab stays".into()
            } else if app.tabs.len() > 1 {
                "tab \u{00d7}".into()
            } else {
                "last tab".into()
            },
            ChromeKind::CloseTab(app.active_tab),
            app.tabs.len() > 1 && !is_main_tab(app, app.active_tab),
        ),
        (
            if cfg.sidebar_visible { "hide sidebar".into() } else { "show sidebar".into() },
            format!("{prefix} b"),
            ChromeKind::ToggleSidebar,
            true,
        ),
        ("mod picker".into(),
            if cfg.pinned_mods.is_empty() { format!("{prefix} m")
            } else {
                "menu".into()
            }, ChromeKind::ModPicker, true,),
        (
            "close mod".into(),
            if layout.mod_shown() && cfg.pinned_mods.is_empty() {
                format!("{prefix} m \u{2192} None")
            } else if layout.mod_shown() {
                "picker \u{2192} None".into()
            } else {
                "no mod shown".into()
            },
            ChromeKind::CloseMod,
            layout.mod_shown(),
        ),
        ("refresh".into(), format!("{prefix} r"), ChromeKind::Refresh, true),
        ("help".into(), format!("{prefix} ?"), ChromeKind::Help, true),
        (
            if app.debug.open {
                "hide debug overlay".into()
            } else {
                "debug overlay".into()
            },
            format!("{prefix} Shift+d"),
            ChromeKind::DebugOverlay,
            true,
        ),
        (
            "share pane".into(),
            if snap.live { "menu".into() } else { "needs live hc".into() },
            ChromeKind::SharePane(sel),
            snap.live,
        ),
        ("join shared pane".into(), "menu".into(), ChromeKind::JoinShare, true),
        (
            format!("shares ({})", app.sharing.shares.len()),
            "menu".into(),
            ChromeKind::SharesList,
            snap.live,
        ),
        ("report issue".into(), "".into(), ChromeKind::ReportIssue, true),
        ("quit".into(), format!("{prefix} q"), ChromeKind::Quit, true),
    ];
    // Pinned mods (refs #557): every pinned mod is a menu
    // row (keyboard route at any width / click_bar=off),
    // overflow named, never silently dropped.
    // Right after mod picker / close mod, not past quit:
    // the menu clips on short terminals.
    let mut at = items
        .iter()
        .position(|(_, _, kind, _)| *kind == ChromeKind::CloseMod)
        .map(|i| i + 1)
        .unwrap_or(items.len());
    for (idx, pinned) in cfg.pinned_mods.iter().enumerate() {
        let badge = app
            .pinned_badges
            .get(&pinned.name)
            .map(|b| format!(" badge {}", badge_display(b, cfg.icons)))
            .unwrap_or_default();
        items.insert(
            at,
            (
                format!("pinned: {}{badge}", pinned.display_label()),
                pinned_hint(cfg, app, idx),
                ChromeKind::PinnedMod(idx),
                true,
            ),
        );
        at += 1;
    }
    if !cfg.pinned_overflow.is_empty() {
        items.insert(
            at,
            (
                format!(
                    "+{} pinned overflow: {}",
                    cfg.pinned_overflow.len(),
                    cfg.pinned_overflow.join(", ")
                ),
                format!("cap {} shown", config::PINNED_MOD_CAP),
                ChromeKind::PinnedOverflow,
                false,
            ),
        );
    }
    // Dir mods (refs #576): every match for the focused
    // pane is a menu row — the winner's badge is one
    // door, the other matches are named here (longest
    // dir wins the badge), and this is the keyboard
    // route at any width / click_bar=off.
    {
        let mut at = items
            .iter()
            .position(|(_, _, kind, _)| *kind == ChromeKind::CloseMod)
            .map(|i| i + 1 + cfg.pinned_mods.len()
                + usize::from(!cfg.pinned_overflow.is_empty()))
            .unwrap_or(items.len());
        for idx in dir_mod_matches(cfg, app, snap) {
            let entry = &cfg.dir_mods[idx];
            items.insert(
                at,
                (
                    format!("dir mod: {}", entry.display_label()),
                    dir_hint(cfg, idx),
                    ChromeKind::DirMod(idx),
                    true,
                ),
            );
            at += 1;
        }
    }
    // Project mods (refs #582): every discovered mod is
    // a menu row (the badge is one door, the rest are
    // named here — also when a settings dir mod wins
    // the badge), plus a revoke row for each remembered
    // decision. Keyboard route at any width.
    {
        let found = project_mods_here(cfg, app, snap);
        if !found.mods.is_empty() || found.error.is_some() {
            let mut at = items
                .iter()
                .position(|(_, _, kind, _)| *kind == ChromeKind::CloseMod)
                .map(|i| {
                    i + 1
                        + cfg.pinned_mods.len()
                        + usize::from(!cfg.pinned_overflow.is_empty())
                        + dir_mod_matches(cfg, app, snap).len()
                })
                .unwrap_or(items.len());
            if let Some(error) = &found.error {
                items.insert(
                    at,
                    (
                        "project mods refused".into(),
                        error.clone(),
                        ChromeKind::ProjectMod(usize::MAX),
                        true,
                    ),
                );
                at += 1;
            }
            for (idx, entry) in found.mods.iter().enumerate() {
                items.insert(
                    at,
                    (
                        format!("project mod: {}", entry.display_label()),
                        project_hint(cfg, entry),
                        ChromeKind::ProjectMod(idx),
                        true,
                    ),
                );
                at += 1;
                if entry.trust != config::ProjectTrust::Untrusted
                    || entry.changed
                {
                    items.insert(
                        at,
                        (
                            format!(
                                "revoke trust: {}",
                                entry.display_label()
                            ),
                            "forget decision; next open asks again".into(),
                            ChromeKind::ProjectRevoke(idx),
                            true,
                        ),
                    );
                    at += 1;
                }
            }
        }
    }
    // Mod badge (refs #355): keyboard route to the badge
    // owner, and where the badge is named when the bar is
    // too narrow / click_bar=off for a clickable slot.
    if let Some(badge) = &app.badge {
        items.insert(
            9,
            (
                format!("open {} (badge {})", badge.mod_name,
                        badge_display(&badge.text, cfg.icons)),
                badge_hint(badge, cfg),
                ChromeKind::ModBadge,
                true,
            ),
        );
    }
    items
}

fn menu_rect(frame: ratatui::layout::Rect, row_count: usize) -> ratatui::layout::Rect {
    let width = 36.min(frame.width.saturating_sub(2)).max(16);
    let height = ((row_count + 2) as u16).min(frame.height.saturating_sub(1)).max(3);
    ratatui::layout::Rect {
        x: frame.x + frame.width.saturating_sub(width + 1),
        y: frame.y + 1,
        width,
        height,
    }
}

/// Heavier hover glyph (refs #486): a terminal glyph is
/// one cell and cannot scale inline, so hover swaps in a
/// bolder variant where a font-safe one exists. Ascii mode
/// keeps the rest glyph (colour + halo only, no rare
/// glyphs); kinds without a heavier variant keep theirs
/// and read bigger via colour + halo + bold.
fn chrome_hover_glyph(
    kind: ChromeKind,
    cfg: &config::Config,
    rest: &str,
) -> String {
    if cfg.icons == config::IconSet::Ascii {
        return rest.to_string();
    }
    let heavy = match kind {
        ChromeKind::CloseTab(_)
        | ChromeKind::ClosePane(_)
        | ChromeKind::CloseUnavailable(_)
        | ChromeKind::CloseMod => "\u{2715}",
        ChromeKind::SplitBeside(_) => "\u{2503}",
        ChromeKind::SplitBelow(_) => "\u{2501}",
        ChromeKind::NewTab
        | ChromeKind::NewStackPane(_)
        | ChromeKind::NewSpace => "\u{271a}",
        ChromeKind::ZoomPane(_) => "\u{2922}",
        ChromeKind::Menu => " \u{2630} ",
        ChromeKind::Refresh => "R",
        _ => return rest.to_string(),
    };
    heavy.to_string()
}

fn chrome_is_close(kind: ChromeKind) -> bool {
    matches!(
        kind,
        ChromeKind::CloseTab(_)
            | ChromeKind::ClosePane(_)
            | ChromeKind::CloseUnavailable(_)
            | ChromeKind::CloseMod
    )
}

/// Vivid hover colour (refs #486): accent, red for close
/// on hover only.
fn chrome_vivid(kind: ChromeKind, cfg: &config::Config) -> Color {
    if chrome_is_close(kind) {
        status_style(StatusKind::Error, cfg)
            .fg
            .unwrap_or_else(|| color(&cfg.palette.accent))
    } else {
        color(&cfg.palette.accent)
    }
}

/// Halo background (refs #486): selection tinted toward
/// the vivid colour, painted into the icon cell and the
/// existing padding cells beside it. No cell moves.
fn chrome_halo(kind: ChromeKind, cfg: &config::Config) -> Color {
    blend_color(
        color(&cfg.palette.selection),
        chrome_vivid(kind, cfg),
        0.65,
    )
}

/// Hover animation phases (refs #486 A+C, picked:
/// lift+ring hover, one ripple on click, x3 dwell, no
/// bounce/wiggle/spin). Stepped honestly in every
/// terminal: touch (vivid+halo) -> lift (heavier glyph
/// + ring above/below) -> dwell (x3 tooltip). Smooth
/// scaling is not claimed; the x3 tooltip is the
/// graphics-terminal payoff. `"motion": false` jumps
/// straight to the lifted state, no ripple.
const HOVER_LIFT_MS: u64 = 120;
const RIPPLE_MS: u64 = 350;
/// Grace after leaving icon+tooltip box before the
/// hover/tooltip clear (refs #486).
const HOVER_GRACE_MS: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoverPhase {
    Touch,
    Lift,
}

fn hover_phase(
    app: &App,
    kind: ChromeKind,
    cfg: &config::Config,
    now: std::time::Instant,
) -> HoverPhase {
    if !cfg.motion {
        return HoverPhase::Lift;
    }
    match app.hover_since {
        Some((k, since))
            if k == kind
                && now.duration_since(since)
                    >= Duration::from_millis(HOVER_LIFT_MS) =>
        {
            HoverPhase::Lift
        }
        // Click-dismissed hover (hover_since None) is
        // already lifted; it just shows no tooltip.
        None if app.hover_chrome == Some(kind) => HoverPhase::Lift,
        _ => HoverPhase::Touch,
    }
}

/// Ripple ring step 0..=2 by age, None when done/off.
fn ripple_step(
    app: &App,
    cfg: &config::Config,
    now: std::time::Instant,
) -> Option<(ChromeKind, u16, u16, u8)> {
    if !cfg.motion {
        return None;
    }
    let (kind, x, y, since) = app.chrome_ripple?;
    let age = now.duration_since(since).as_millis() as u64;
    if age >= RIPPLE_MS {
        return None;
    }
    Some((kind, x, y, (age / 120).min(2) as u8))
}

/// Hover/ripple moments the drawn frame changes on its
/// own (lift, tooltip dwell, grace expiry, ripple steps),
/// past or future. The loop wakes for the next future one
/// and redraws once when one passes (refs #564).
fn hover_deadlines(
    app: &App,
    cfg: &config::Config,
) -> Vec<std::time::Instant> {
    let mut dues = Vec::new();
    // Grace expiry is stability, not animation: wake
    // for it even with motion off.
    if let Some(left) = app.hover_left_at {
        dues.push(left + Duration::from_millis(HOVER_GRACE_MS));
    }
    if cfg.motion {
        if let Some((_, since)) = app.hover_since {
            for ms in [HOVER_LIFT_MS, HOVER_TOOLTIP_DELAY_MS] {
                dues.push(since + Duration::from_millis(ms));
            }
        }
        if let Some((_, _, _, since)) = app.chrome_ripple {
            for ms in [120, 240, RIPPLE_MS] {
                dues.push(since + Duration::from_millis(ms));
            }
        }
        // Pressed-button flash expiry (refs #571): one
        // redraw to settle, then idle again (refs #564).
        if let Some((_, until)) = app.pressed_flash {
            dues.push(until);
        }
    }
    dues
}

fn hover_wake_in(
    app: &App,
    cfg: &config::Config,
    now: std::time::Instant,
) -> Option<Duration> {
    hover_deadlines(app, cfg)
        .into_iter()
        .filter_map(|due| due.checked_duration_since(now))
        .filter(|d| !d.is_zero())
        .min()
}

/// A time-based frame change (hover lift/tooltip/grace,
/// ripple step, which-key popup) is due: some deadline
/// passed after the last draw (refs #564). Deadlines at
/// or before the last draw are already on screen.
fn time_deadline_dirty(
    deadlines: &[std::time::Instant],
    last_draw: Option<std::time::Instant>,
    now: std::time::Instant,
) -> bool {
    deadlines.iter().any(|due| {
        *due <= now && last_draw.is_none_or(|drawn| *due > drawn)
    })
}

/// Foreground-only hc events coalesce to at most one
/// re-snapshot per this interval (refs #564): hc emits
/// them ~2/s while things change, and a root-shell `cd`
/// (a foreground change) must still move its pane
/// promptly, so the interval stays at the cd budget.
/// Other event kinds refresh at once.
const EVENT_REFRESH_MIN: Duration = Duration::from_millis(500);

fn event_refresh_now(
    last_refresh: Option<std::time::Instant>,
    now: std::time::Instant,
    foreground_only: bool,
) -> bool {
    if !foreground_only {
        return true;
    }
    last_refresh
        .is_none_or(|last| now.duration_since(last) >= EVENT_REFRESH_MIN)
}

/// Two snapshots show the same thing (refs #564): an
/// event re-snapshot that changed nothing must not
/// re-read outputs, rebuild mod data, or redraw.
/// Diagnostics/stale are bookkeeping, not display.
fn snapshot_same(a: &hc::Snapshot, b: &hc::Snapshot) -> bool {
    a.live == b.live
        && a.source == b.source
        && a.socket == b.socket
        && a.terminals == b.terminals
        && a.machines == b.machines
}




fn chord_for_key(key: &crossterm::event::KeyEvent) -> Option<config::Chord> {
    // Normalize like parse_chord (#83): uppercase implies
    // shift, a shifted glyph (`}`, `?`) is base+shift whether
    // or not the terminal reported SHIFT with it.
    let mut implied_shift = false;
    let name = match key.code {
        KeyCode::Char(c) => {
            if c.is_uppercase() {
                implied_shift = true;
                c.to_lowercase().collect()
            } else if let Some(base) = config::shifted_symbol_base(c) {
                implied_shift = true;
                base.to_string()
            } else {
                c.to_string()
            }
        }
        KeyCode::Esc => "esc".into(),
        KeyCode::Enter => "enter".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::BackTab => "tab".into(),
        KeyCode::Backspace => "backspace".into(),
        KeyCode::Delete => "delete".into(),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        KeyCode::Left => "left".into(),
        KeyCode::Right => "right".into(),
        KeyCode::Home => "home".into(),
        KeyCode::End => "end".into(),
        KeyCode::PageUp => "pageup".into(),
        KeyCode::PageDown => "pagedown".into(),
        KeyCode::F(n) => format!("f{n}"),
        _ => return None,
    };
    Some(config::Chord {
        prefix: false,
        ctrl: key.modifiers.contains(KeyModifiers::CONTROL),
        alt: key.modifiers.contains(KeyModifiers::ALT),
        shift: implied_shift
            || key.modifiers.contains(KeyModifiers::SHIFT)
            || matches!(key.code, KeyCode::BackTab),
        cmd: key.modifiers.contains(KeyModifiers::SUPER)
            || key.modifiers.contains(KeyModifiers::META),
        key: name,
    })
}

/// What one keypress means (#83): a dispatched binding always
/// consumes the key — it must never also run the built-in
/// handler or the selection keys.
#[derive(Debug, PartialEq)]
enum KeyDispatch {
    /// Run this action; skip every other handler.
    Action(config::Action),
    /// The prefix key: wait for the next key, swallow this one.
    Prefix,
    /// Prefix sequence with no binding: swallow, report it.
    Consumed(config::Chord),
    /// Prefix pending + Esc with no unfocus binding: cancel.
    PrefixCancel,
    /// No binding claimed the key: selection keys, Ctrl+C and
    /// the built-in handler may run.
    Fallthrough,
}

fn resolve_key_dispatch(
    chord: &config::Chord,
    prefix_pending: bool,
    focused: bool,
    prefix_chord: &config::Chord,
    has_prefix_bindings: bool,
    lookup: impl Fn(&config::Chord) -> Option<config::Action>,
) -> KeyDispatch {
    if prefix_pending {
        // prefix+prefix: literal prefix for the Pane,
        // reserved until raw attach (honest status, the
        // action handler must not fake delivery). A user
        // binding for the sequence still wins.
        if chord == prefix_chord {
            let mut pc = chord.clone();
            pc.prefix = true;
            if let Some(action) = lookup(&pc) {
                return KeyDispatch::Action(action);
            }
            return KeyDispatch::Action(config::Action::SendPrefix);
        }
        let mut pc = chord.clone();
        pc.prefix = true;
        return match lookup(&pc) {
            Some(action) => KeyDispatch::Action(action),
            // Esc cancels a pending prefix when no unfocus
            // binding claims it (core prefix+Esc unfocuses;
            // in Sidebar that is effectively a cancel).
            None if chord.key == "esc" && !chord.ctrl && !chord.alt && !chord.cmd => {
                KeyDispatch::PrefixCancel
            }
            None => KeyDispatch::Consumed(pc),
        };
    }
    if has_prefix_bindings && chord == prefix_chord {
        // An explicit binding for the prefix chord itself wins
        // over entering prefix mode (keys.json/mod choice).
        return match lookup(chord) {
            Some(action) => KeyDispatch::Action(action),
            None => KeyDispatch::Prefix,
        };
    }
    // While the pane is focused, plain typing is never stolen:
    // only the prefix key (above) and ctrl/alt/cmd chords are
    // intercepted.
    if !focused || chord.ctrl || chord.alt || chord.cmd {
        if let Some(action) = lookup(chord) {
            return KeyDispatch::Action(action);
        }
    }
    KeyDispatch::Fallthrough
}

/// Terminal restore (#84): raw mode + alternate screen +
/// mouse capture + bracketed paste must come off on every
/// exit path — normal return, early `?` after partial
/// setup, and panic. A static flag makes restore
/// idempotent so the panic hook and the RAII guard can
/// both attempt it; only the first actually runs.
static TERMINAL_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn restore_terminal() {
    use std::sync::atomic::Ordering;
    if !TERMINAL_ACTIVE.swap(false, Ordering::SeqCst) {
        return;
    }
    let mut out = std::io::stdout();
    out.execute(DisableBracketedPaste).ok();
    out.execute(DisableMouseCapture).ok();
    out.execute(LeaveAlternateScreen).ok();
    out.execute(crossterm::cursor::Show).ok();
    disable_raw_mode().ok();
}

/// RAII guard: restores the terminal on drop, including
/// unwind and partial-setup error returns. `restore` is
/// injectable for tests.
struct TerminalGuard {
    restore: fn(),
    armed: bool,
}

impl TerminalGuard {
    fn new() -> Self {
        TerminalGuard { restore: restore_terminal, armed: true }
    }
    fn restore_now(&mut self) {
        if self.armed {
            self.armed = false;
            (self.restore)();
        }
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        self.restore_now();
    }
}

/// Panic hook: restore the terminal *before* the default
/// hook prints, so the panic message lands on the normal
/// screen instead of vanishing into the alternate one.
/// Installed once per process, TUI only.
fn install_panic_restore_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // Only the main (TUI) thread's panic unwinds
            // run_tui; a background thread panic must not
            // tear down a still-running TUI.
            if std::thread::current().name() == Some("main") {
                restore_terminal();
            }
            prev(info);
        }));
    });
}

/// #123: plain run that cannot reach a live hc must notify
/// with the reason + remedy instead of silently dropping
/// into demo. Demo is explicit: `--demo`, or choosing it
/// here. Pure text builder for tests.
fn no_hc_notice(snap: &hc::Snapshot, binary: Option<&Path>) -> String {
    let mut out = String::new();
    out.push_str("no live herdr-core (hc) — not starting in demo.\n");
    // snap.source is labelled for the demo UI ("demo data
    // (…)"); in the notice we are NOT in demo, so show the
    // bare reason (#123).
    let reason = snap
        .source
        .strip_prefix("demo data (")
        .and_then(|r| r.strip_suffix(')'))
        .unwrap_or(&snap.source);
    out.push_str(&format!("Reason: {reason}\n"));
    match binary {
        Some(b) => out.push_str(&format!(
            "hc binary found: {} (auto-launch/socket did not connect; \
             check `hc server status`, $HC_SOCKET, or hc_path)\n",
            b.display()
        )),
        None => out.push_str(
            "hc binary: not found (checked hc_path, $HC_BIN, core \
             setting, PATH + usual install dirs, beside herdr-rtui, \
             login-shell PATH).\n\
             Install herdr-core from https://herdr.dev/ (manifest: \
             https://releases.herdr.dev/core/latest.json), or set \
             \"core\" in settings.json to an existing herdr-core, \
             then re-run: herdr-rtui\n",
        ),
    }
    out.push_str("Diagnose: herdr-rtui --debug\n");
    out
}

/// Gate before the TUI: Ok(true) = continue (live or explicit
/// demo choice), Ok(false) = user quit at the notice.
fn confirm_demo_or_quit(args: &Args, snap: &hc::Snapshot) -> Result<bool, String> {
    if args.demo || snap.live {
        return Ok(true);
    }
    let binary = hc::find_hc_binary(args.cfg.hc_path.as_deref(), args.cfg.core.as_deref());
    let notice = no_hc_notice(snap, binary.as_deref());
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err(format!(
            "{notice}Re-run with --demo for the labelled demo preview."
        ));
    }
    eprint!("{notice}");
    eprint!("Press Enter to continue in demo preview, or q + Enter to quit: ");
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(0) => Ok(false),
        Ok(_) => Ok(!matches!(line.trim(), "q" | "Q" | "quit")),
        Err(e) => Err(e.to_string()),
    }
}

fn run_tui(mut args: Args) -> Result<(), String> {
    // Auto-launch hc at most once per process (issue #33).
    let mut auto_launch_attempted = false;
    let (mut snap, first_shell) = args.snapshot_auto(&mut auto_launch_attempted);
    // Async terminal spawns in flight (refs #478).
    let mut pending_spawns: Vec<PendingSpawn> = Vec::new();
    if let Some(first) = first_shell {
        pending_spawns.push(PendingSpawn {
            placeholder: first.placeholder,
            name: first.name,
            before: snap
                .terminals
                .iter()
                .filter(|t| !hc::is_pending_address(&t.address))
                .map(|t| t.address.clone())
                .collect(),
            rx: Some(first.rx),
            what: "starting shell".into(),
            machine: None,
            started: std::time::Instant::now(),
            last_poll: std::time::Instant::now(),
        });
    }
    // #123: notify + explicit demo choice, never silent demo.
    if !confirm_demo_or_quit(&args, &snap)? {
        return Ok(());
    }
    let mut app = App::default();
    app.restore_layout_tabs(&args.cfg);
    app.clamp(snap.terminals.len());
    app.apply_space_fold_cfg(&args.cfg, &snap);
    app.apply_stack_cfg(&args.cfg);
    app.debug.open = args.cfg.debug_overlay;
    app.sharing.host_pointer = args.cfg.share_host_pointer;
    if let Some(invite) = &args.join_invite {
        match sharing::parse_invite(invite).and_then(|inv| sharing::GuestSession::join(&inv)) {
            Ok(guest) => app.sharing.guest = Some(guest),
            Err(e) => {
                app.sharing.dialog = Some(sharing::Dialog::Join {
                    invite: invite.clone(),
                    error: Some(e),
                });
            }
        }
    }
    app.seed_pinned(&args.cfg, args.mod_path.is_some());
    let mut layout = args.initial_layout();
    app.start_focus_pref(args.cfg.sidebar_visible, snap.terminals.len(), args.cfg.start_focus, args.cfg.start_locked, layout.mod_shown(), args.cfg.start_mode, snap.terminals.get(app.selected).map(|t| t.address.clone()));
    refresh_output(&mut snap, app.selected);
    // #192: explicit --mod of an overlay-declaring mod opens
    // as an overlay over the default frame; kept windows
    // (keep:true) reopen where they were dropped.
    // Explicit --mod overlay, or the settings default mod
    // (picker Shift+S) declaring an overlay: both open
    // floating over the default frame (#192).
    let explicit_overlay = args.explicit_overlay().or_else(|| {
        if args.mod_path.is_some() || !args.cfg.pinned_mods.is_empty() {
            return None;
        }
        let name = args
            .cfg
            .default_mod
            .as_ref()?
            .parent()?
            .file_name()?
            .to_str()?
            .to_string();
        config::picker_mods(config::exe_dir().as_deref(), &args.cfg.rtui_home)
            .into_iter()
            .find(|m| m.name == name && m.overlay.is_some())
    });
    let mut overlays = overlay::OverlayStack::default();
    // TUI: overlay mods get the async host-request dispatcher
    // too (snapshot/check stacks keep it off).
    overlays.host_requests = true;
    overlays.seed_remembered(&args.cfg.overlay_windows);
    let init_data = herdr_data(&snap, &app, &args);
    let mut watcher = if explicit_overlay.is_some() {
        args.default_watcher(init_data.clone(), true)?
    } else {
        args.watcher(init_data.clone(), true)?
    };
    let mut overlay_notice: Option<String> = None;
    if let Some(entry) = &explicit_overlay {
        match overlays.open_entry(
            entry,
            config::OverlaySpec::default(),
            serde_json::json!({}),
            &init_data,
            &args.cfg,
        ) {
            Ok(msg) => overlay_notice = Some(msg),
            Err(e) => overlay_notice = Some(format!("overlay failed: {e}")),
        }
    }
    for kept in args.cfg.overlay_windows.clone() {
        if explicit_overlay
            .as_ref()
            .is_some_and(|e| e.name == kept.mod_name)
        {
            continue;
        }
        let entries = config::picker_mods(
            config::exe_dir().as_deref(),
            &args.cfg.rtui_home,
        );
        if let Some(entry) = entries
            .iter()
            .find(|m| config::mod_name_is(&m.name, &kept.mod_name))
        {
            let spec = config::OverlaySpec {
                kind: Some(config::OverlayKind::Window),
                key: Some(kept.key.clone()),
                keep: true,
                ..Default::default()
            };
            if let Err(e) = overlays.open_entry(
                entry,
                spec,
                serde_json::json!({}),
                &init_data,
                &args.cfg,
            ) {
                overlay_notice = Some(format!("kept overlay {} failed: {e}", kept.mod_name));
            }
        }
    }
    let mut hitboxes: Vec<Hitbox> = Vec::new();
    // Config errors (invalid prefix, trap attempts, bad
    // start_*) surface in the status bar at startup, not
    // only in --check (#163 PR2).
    let mut last_action: Option<String> = overlay_notice
        .or_else(|| {
            args.cfg
                .report
                .errors
                .first()
                .map(|e| format!("config error: {e}"))
        })
        .or_else(|| (!pending_spawns.is_empty()).then(|| "starting shell\u{2026}".to_string()));
    // terminal.send results arrive here (sent off-thread: hc may
    // wait seconds for a draft/quiet period before delivering).
    let (send_tx, send_rx) = std::sync::mpsc::channel::<String>();
    // Raw attach (#287 mode A): selected live terminal is
    // always attached at pane-interior size; grid + real
    // cursor replace polling/draft for that pane. Failure
    // records (address, reason, retry_at, attempts) and
    // falls back honestly, then retries with bounded
    // backoff while selected (refs #464); a snap
    // live-transition or socket change clears the failure
    // immediately, and reattach resends the pane interior
    // size as the authority.
    let (attach_tx, attach_rx) = std::sync::mpsc::channel::<attach::AttachEvent>();
    let mut attach_state: Option<(attach::AttachHandle, attach::VtGrid)> = None;
    let mut attach_failed: Option<(
        String,
        String,
        std::time::Instant,
        u32,
    )> = None;
    let mut attach_prev_live = false;
    let mut attach_prev_socket: Option<std::path::PathBuf> = None;
    // Pane kitty graphics (refs #456): outer caps probed
    // once at TUI start; per-attachment store/parser reset
    // on pane switch, clones deleted from the outer
    // terminal. Uploads flush before draw, deletes after.
    let mut outer_caps: graphics::OuterCaps;
    let mut pane_graphics: Option<graphics::Graphics> = None;
    let mut graphics_parser = graphics::StreamParser::default();
    let mut graphics_for: Option<String> = None;
    let mut pending_uploads: Vec<u8> = Vec::new();
    let mut pending_deletes: Vec<u8> = Vec::new();
    // Mod svg()/image() pixels (refs #465): raster cache +
    // live uploads; prepared per frame, deletes after draw.
    let mut mod_gfx = mod_graphics::ModGraphics::new();
    // X window capture (refs #468): rtui sole emitter,
    // bytes flushed after draw like graphics deletes.
    let mut xwin = xwindow::Capture::default();
    let mut pending_xwin: Vec<u8> = Vec::new();
    let mut xwin_cli_tried = false;
    // Async host requests (herdr.hc) + notify rate limiting.
    let mut host_requests = HostRequestDispatcher::new();
    // Discovered once: config is fixed for the process,
    // and discovery probes candidates with --version.
    let hc_binary =
        hc::find_hc_binary(args.cfg.hc_path.as_deref(), args.cfg.core.as_deref());
    let mut notify_limiter = NotifyLimiter::default();
    // terminal.read poll results (#74): reads run off-thread
    // (2 s deadline) so a busy agent TUI cannot freeze the
    // UI; failures back off via read_poll_delay.
    let (read_tx, read_rx) =
        std::sync::mpsc::channel::<(String, Result<Vec<String>, String>)>();
    let mut read_in_flight: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    let mut read_failures: u32 = 0;
    let mut next_read_poll = std::time::Instant::now();
    // Event-driven re-snapshot off-thread (refs #566
    // reopen): terminal.list + machine.list carry 800 ms
    // RPC deadlines each; on the UI thread a busy core
    // froze switching ~1 s while agents ran. Worker
    // fetches, UI applies; generation drops results a
    // synchronous refresh superseded.
    let (snap_tx, snap_rx) =
        std::sync::mpsc::channel::<(u64, hc::Snapshot)>();
    let mut snap_in_flight = false;
    let mut snap_generation: u64 = 0;
    let (share_tx, share_rx) = std::sync::mpsc::channel::<(
        Option<bool>,
        Option<Vec<sharing::ShareInfo>>,
        Option<Vec<sharing::Presence>>,
    )>();
    let mut share_in_flight = false;
    // Live updates: background events.subscribe thread (live
    // only; demo never subscribes). Feed is (re)spawned whenever
    // the snapshot's socket appears/changes, stopped on demo.
    #[cfg_attr(not(unix), allow(unused_variables))]
    let (events_tx, events_rx) = std::sync::mpsc::channel::<hc::LiveEvent>();
    let mut feed: Option<(
        PathBuf,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    )> = None;
    let mut feed_state: Option<String> = None;
    let mut tick: u64 = 0;
    // Energy motion clock (#450): phase from elapsed
    // time so redraw rate (attach 30 fps, timers) never
    // changes animation speed.
    let motion_start = std::time::Instant::now();
    // Mouse text selection (drag to select, copy on release).
    let mut selection: Option<Selection> = None;
    // Mouse/keyboard pane resize (issue #22): live layout
    // seeded above from config + manifest (#195), persisted
    // on release / keypress.
    let mut resize_drag: Option<ResizeDrag> = None;
    // M1 chrome clicks (refs #301) queue the same Action
    // the keyboard would dispatch; the loop feeds them
    // through the one dispatch match next iteration, so
    // mouse and keys can never drift apart.
    let mut pending_actions: std::collections::VecDeque<config::Action> =
        std::collections::VecDeque::new();
    // Last rendered frame + attached-pane wrap map, captured
    // in the draw closure, for selection text extraction
    // (see copy_selection).
    let mut last_wrap: Option<SelectionWrap> = None;
    // Pane interiors captured at a Shift press (#350), for
    // cross-pane copy extraction.
    let mut selection_interiors: Option<Vec<ratatui::layout::Rect>> = None;
    let mut last_frame: Option<ratatui::buffer::Buffer> = None;
    // Button pressed on the hover tooltip box (refs
    // #486): its drag/release are swallowed wherever
    // they land, so a click that starts on the box can
    // never click through to the pane/program.
    let mut tooltip_pressed: Option<MouseButton> = None;

    // Terminal setup (#84): guard armed before the first
    // mode change, so a failure after raw mode / alternate
    // screen / mouse / paste still restores on drop; the
    // panic hook restores before printing a panic.
    install_panic_restore_hook();
    let mut guard = TerminalGuard::new();
    enable_raw_mode().map_err(|e| e.to_string())?;
    TERMINAL_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut stdout: Stdout = std::io::stdout();
    stdout
        .execute(EnterAlternateScreen)
        .and_then(|s| s.execute(EnableMouseCapture))
        .and_then(|s| s.execute(EnableBracketedPaste))
        .map_err(|e| e.to_string())?;
    // Probe the outer terminal before the first frame
    // (refs #456 kitty + #468 Rio capture). Demo probes
    // too: the outer terminal is real even when pane data
    // is demo, and capture is a real outer-terminal act.
    // No kitty answer = we never answer the pane program's
    // query either, and it falls back itself.
    {
        outer_caps = graphics::probe_outer(&mut stdout);
        if args.demo
            || (!args.cfg.pane_graphics
                && !args.cfg.mod_graphics
                && args.cfg.paint_graphics != config::PaintGraphics::Kitty)
        {
            // Opt-out still honoured for pane graphics;
            // the probe also carries the Rio capture query
            // (refs #468), which is a separate capability.
            // `paint_graphics: kitty` keeps the caps for
            // canvas only (refs #513): pane graphics stay
            // gated on `pane_graphics` below.
            outer_caps.kitty = false;
            outer_caps.placeholder_feature = false;
            outer_caps.cell_px = None;
        }
    }
    // Pane kitty is its own opt-in (refs #456/#513): caps
    // kept alive for mod canvas must not turn pane images
    // on when `pane_graphics: false`.
    let pane_kitty = outer_caps.kitty && args.cfg.pane_graphics && !args.demo;
    let backend = ratatui::backend::CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).map_err(|e| e.to_string())?;

    let result = (|| -> Result<(), String> {
        // Refresh snapshot + selected output + mod data together.
        // Returns whether the snapshot changed. With
        // `true`, an unchanged re-snapshot skips output
        // re-reads + mod data rebuild (refs #564, event
        // path); action paths pass false because app/cfg
        // state the mod data carries may have changed.
        macro_rules! refresh_all {
            () => {
                refresh_all!(false)
            };
            ($skip_unchanged:expr) => {{
                snap_generation = snap_generation.wrapping_add(1);
                let (fresh, _first) =
                    args.snapshot_auto(&mut auto_launch_attempted);
                apply_fresh!(fresh, $skip_unchanged, true)
            }};
        }
        macro_rules! apply_fresh {
            ($fresh:expr, $skip_unchanged:expr, $sync_output:expr) => {{
                // Keep last-good output across a re-snapshot
                // (#74: live too — a fresh snapshot has empty
                // output, and a failed read must not blank).
                let kept_output: Vec<(String, Vec<String>, Option<String>)> =
                    snap.terminals
                        .iter()
                        .map(|t| {
                            (t.address.clone(), t.output.clone(), t.read_error.clone())
                        })
                        .collect();
                // Last observed root cwd (refs #497): while
                // a foreground child runs the record cannot
                // report it, and the root shell cannot cd
                // meanwhile — carry it across refresh so
                // the pane stays in its space.
                let kept_root_cwd: Vec<(String, String)> = snap
                    .terminals
                    .iter()
                    .filter_map(|t| {
                        t.root_cwd.clone().map(|d| (t.address.clone(), d))
                    })
                    .collect();
                // Demo new panes (#78) exist only locally: keep
                // them across a refresh (demo snapshot regenerates
                // t1-t3 only).
                // Demo space identity (#459): labels applied
                // locally (rename/adopt) survive the demo
                // snapshot regenerating t1-t3.
                let demo_space: Vec<(String, Option<String>, Option<String>)> =
                    if snap.live {
                        Vec::new()
                    } else {
                        snap.terminals
                            .iter()
                            .map(|t| {
                                (t.address.clone(), t.space.clone(), t.space_id.clone())
                            })
                            .collect()
                    };
                let demo_extra: Vec<hc::Entry> = if snap.live {
                    Vec::new()
                } else {
                    snap.terminals
                        .iter()
                        .filter(|t| t.address.starts_with("demo-"))
                        .cloned()
                        .collect()
                };
                // Placeholder panes (refs #478: starting or
                // failed) exist only locally until the real
                // terminal lists: keep them across refresh,
                // live or demo.
                let pending_extra: Vec<hc::Entry> = snap
                    .terminals
                    .iter()
                    .filter(|t| hc::is_pending_address(&t.address))
                    .cloned()
                    .collect();
                // Preserve the selected terminal across the
                // re-snapshot even on an unavailable pin tab,
                // where selected_address() is None (no typing
                // target): the fallback index must not drift
                // to another pane on reorder (refs #402).
                let selected_address = app
                    .selected_address(&snap)
                    .or_else(|| snap.terminals.get(app.selected).map(|t| t.address.clone()));
                let mut fresh = $fresh;
                for extra in pending_extra {
                    if !fresh.terminals.iter().any(|t| t.address == extra.address) {
                        fresh.terminals.push(extra);
                    }
                }
                if !fresh.live {
                    for (address, space, space_id) in demo_space {
                        if let Some(t) = fresh.terminals.iter_mut().find(|t| t.address == address) {
                            t.space = space;
                            t.space_id = space_id;
                        }
                    }
                    for extra in demo_extra {
                        if !fresh.terminals.iter().any(|t| t.address == extra.address) {
                            fresh.terminals.push(extra);
                        }
                    }
                }
                for (address, dir) in kept_root_cwd {
                    if let Some(t) = fresh
                        .terminals
                        .iter_mut()
                        .find(|t| t.address == address)
                    {
                        if t.root_cwd.is_none() {
                            t.root_cwd = Some(dir);
                        }
                    }
                }
                let prev_selected = app.selected;
                // External pane death / kill refresh
                // (refs #629): while `app.selected` still
                // indexes the old snapshot, remove dead
                // leaves from the active tab and land on
                // the previous remaining pane there —
                // never the global-index successor in
                // another space. Offline-machine panes
                // are not proven dead (see helper).
                let gone = App::refresh_gone_panes(&snap, &fresh);
                if !gone.is_empty() {
                    app.reconcile_gone_panes(&snap, &fresh, &gone, selected_address.as_deref());
                }
                if let Some(address) = selected_address {
                    if let Some(i) =
                        fresh.terminals.iter().position(|t| t.address == address)
                    {
                        app.selected = i;
                    }
                }
                for (address, output, read_error) in kept_output {
                    if let Some(t) = fresh
                        .terminals
                        .iter_mut()
                        .find(|t| t.address == address)
                    {
                        if t.output.is_empty() {
                            t.output = output;
                            t.read_error = read_error;
                        }
                    }
                }
                let changed = !($skip_unchanged
                    && app.selected == prev_selected
                    && snapshot_same(&snap, &fresh));
                // Keep stale bookkeeping across an unchanged
                // swap: the feed state did not change either.
                if !changed {
                    fresh.stale = snap.stale;
                }
                snap = fresh;
                if changed {
                    app.clamp(snap.terminals.len());
                    if app
                        .selected_machine
                        .is_some_and(|i| i >= machine_nodes(&snap).len())
                    {
                        app.selected_machine = None;
                        if app.machine_focus {
                            app.machine_focus = false;
                            app.folded_machines.clear();
                        }
                    }
                    if $sync_output {
                        refresh_output(&mut snap, app.selected);
                        refresh_split_output(&mut snap, &app);
                    }
                    watcher.set_data(herdr_data(&snap, &app, &args));
                }
                ensure_feed!();
                changed
            }};
        }
        // Spawn/stop the events thread to match the snapshot.
        macro_rules! ensure_feed {
            () => {{
                let want = if snap.live { snap.socket.clone() } else { None };
                let have = feed.as_ref().map(|(s, _)| s.clone());
                if want != have {
                    if let Some((_, stop)) = feed.take() {
                        stop.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    feed_state = None;
                    if let Some(socket) = want {
                        let stop = std::sync::Arc::new(
                            std::sync::atomic::AtomicBool::new(false),
                        );
                        #[cfg(unix)]
                        hc::spawn_events(socket.clone(), events_tx.clone(), stop.clone());
                        feed = Some((socket, stop));
                    }
                }
            }};
        }
        // Persist a finished resize; status says where it
        // landed, or that it is session-only and why.
        macro_rules! persist_layout {
            ($what:expr) => {{
                last_action = Some(match args.cfg.persist_layout(
                    layout.sidebar_width,
                    layout.mod_name.as_deref(),
                    (layout.mod_shown() && layout.mod_dock != ModDock::Main)
                        .then_some(layout.mod_size),
                ) {
                    Ok(path) => format!("{} (saved to {})", $what, path.display()),
                    Err(e) => format!("{} (session only: {e})", $what),
                });
            }};
        }
        // Open the mod picker (#175) over the current mod.
        macro_rules! open_picker {
            () => {{
                app.help = None;
                app.menu = None;
                app.enter_command(&snap);
                let entries = config::picker_mods(
                    config::exe_dir().as_deref(),
                    &args.cfg.rtui_home,
                );
                // Preselect the running mod so Enter toggles
                // it off: dock mod, else the top overlay.
                let current = if layout.mod_dock != ModDock::Hidden {
                    mod_short_name(&watcher.path)
                } else {
                    overlays
                        .names()
                        .last()
                        .cloned()
                        .unwrap_or_else(|| mod_short_name(&watcher.path))
                };
                app.picker = Some(ModPicker::new(
                    entries,
                    &current,
                    layout.mod_dock != ModDock::Hidden || !overlays.names().is_empty(),
                ));
                last_action = Some(
                    "mod picker: j/k move, type to filter, Enter open/close, Esc cancel"
                        .into(),
                );
            }};
        }
        // Persist kept overlay windows (#192) after open /
        // drag / close; session-only note when unwritable.
        // Deferred to after the next draw so a just-opened
        // window persists its real rect, not (0,0).
        let mut kept_dirty = false;
        let mut last_layout_persisted: Vec<config::LayoutTab> = args.cfg.layout_tabs.clone();
        let mut last_folded_persisted: Vec<(String, String)> = args
            .cfg
            .folded_spaces
            .iter()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        macro_rules! persist_kept {
            () => {{
                kept_dirty = true;
            }};
        }
        // Host effects from any mod session (#121/#192):
        // copy/open execute; openOverlay/closeOverlay drive
        // the stack; cx.close() closes the issuing mod only
        // (source tag: None = dock, Some(id) = that overlay),
        // program keeps running. Returns (status message,
        // quit requested) — every caller must break on quit
        // (cx.quit()).
        // Persist pinned active/visible (refs #557),
        // preserving other settings keys; failure is
        // reported, never claimed saved.
        macro_rules! pinned_persist {
            () => {{
                match args
                    .cfg
                    .persist_pinned_mod_state(app.pinned_active.as_deref(), app.pinned_visible)
                {
                    Ok(_) => String::new(),
                    Err(e) => format!(" (pinned state not saved: {e})"),
                }
            }};
        }
        // Toggle/switch a pinned mod (refs #557): click
        // active+shown hides (keeps running, badge live),
        // active+hidden shows, other switches+shows and
        // stops the previous dock mod. Failure keeps the
        // previous state/badge and warns on the button.
        macro_rules! pinned_toggle {
            ($idx:expr) => {{
                app.menu = None;
                app.picker = None;
                if let Some(pinned) =
                    args.cfg.pinned_mods.get($idx).cloned()
                {
                    let is_active = app.pinned_active.as_deref()
                        == Some(pinned.name.as_str());
                    if is_active && layout.mod_shown() {
                        // Hide: dock unrendered, watcher keeps
                        // polling (badge stays live).
                        layout.mod_dock = ModDock::Hidden;
                        layout.mod_size = 0;
                        app.pinned_visible = false;
                        if app.focus_pane == FocusPane::Mod {
                            app.land_command(&snap);
                            if snap.terminals.is_empty() {
                                app.focus_pane = FocusPane::Sidebar;
                            }
                        } else {
                            app.enter_command(&snap);
                        }
                        let saved = pinned_persist!();
                        last_action = Some(format!(
                            "pinned {} hidden (still running, badge stays) \u{2014} click its button to show{saved}",
                            pinned.display_label()
                        ));
                    } else {
                        // Show or switch: validate first so a
                        // failure keeps the previous dock.
                        let entry = pinned.path.as_ref().and_then(|path| {
                            if !path.exists() {
                                return None;
                            }
                            let manifest =
                                config::manifest_for_entry(path);
                            Some(config::ModInfo {
                                name: pinned.name.clone(),
                                main: Some(path.clone()),
                                ..manifest
                            })
                        });
                        match entry {
                            None => {
                                app.pinned_errors.insert(
                                    pinned.name.clone(),
                                    format!("{} not found", pinned.mod_ref),
                                );
                                last_action = Some(format!(
                                    "pinned {} failed: {} not found \u{2014} previous dock kept",
                                    pinned.display_label(),
                                    pinned.mod_ref
                                ));
                            }
                            Some(entry) if entry.overlay.is_some() => {
                                app.pinned_errors.insert(
                                    pinned.name.clone(),
                                    "overlay mod, not a dock mod".into(),
                                );
                                last_action = Some(format!(
                                    "pinned {} is an overlay mod \u{2014} pinned buttons need a dock mod; open it from the picker",
                                    pinned.display_label()
                                ));
                            }
                            Some(entry) => {
                                let already = is_active
                                    && layout.mod_name.as_deref()
                                        == Some(pinned.name.as_str())
                                    && mod_short_name(&watcher.path)
                                        == pinned.name;
                                let switched = if already {
                                    Ok(pinned.name.clone())
                                } else {
                                    switch_mod(
                                        &mut watcher,
                                        &entry,
                                        herdr_data(&snap, &app, &args),
                                    )
                                };
                                match switched {
                                    Ok(name) => {
                                        args.mod_path = entry.main.clone();
                                        let sidebar_width =
                                            layout.sidebar_width;
                                        layout = LayoutState::docked(
                                            &args.cfg, &name, &entry,
                                        );
                                        layout.sidebar_width =
                                            sidebar_width;
                                        app.pinned_active =
                                            Some(name.clone());
                                        app.pinned_visible =
                                            layout.mod_shown();
                                        app.pinned_errors
                                            .remove(&pinned.name);
                                        app.enter_command(&snap);
                                        if entry.focusable
                                            && layout.mod_shown()
                                        {
                                            app.focus_pane =
                                                FocusPane::Mod;
                                        } else if app.focus_pane
                                            == FocusPane::Mod
                                            && !layout.mod_shown()
                                        {
                                            app.land_command(&snap);
                                            if snap.terminals.is_empty() {
                                                app.focus_pane =
                                                    FocusPane::Sidebar;
                                            }
                                        }
                                        let saved = pinned_persist!();
                                        last_action = Some(if layout
                                            .mod_shown()
                                        {
                                            format!(
                                                "pinned {} shown{saved}",
                                                pinned.display_label()
                                            )
                                        } else {
                                            format!(
                                                "pinned {} active (no pane: manifest place none){saved}",
                                                pinned.display_label()
                                            )
                                        });
                                    }
                                    Err(e) => {
                                        app.pinned_errors.insert(
                                            pinned.name.clone(),
                                            e.clone(),
                                        );
                                        last_action = Some(format!(
                                            "pinned {} failed: {e} \u{2014} previous dock kept",
                                            pinned.display_label()
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
                watcher.set_data(herdr_data(&snap, &app, &args));
            }};
        }
        macro_rules! handle_effects {
            ($effects:expr) => {{
                let mut msgs: Vec<String> = Vec::new();
                let mut plain: Vec<ratatui_shell::HostEffect> = Vec::new();
                for (source, effect) in $effects {
                    match effect {
                        ratatui_shell::HostEffect::OpenOverlay { id, spec } => {
                            match overlays.open_from_spec(
                                id,
                                &spec,
                                &herdr_data(&snap, &app, &args),
                                &args.cfg,
                            ) {
                                Ok(msg) => {
                                    persist_kept!();
                                    msgs.push(msg);
                                }
                                Err(e) => msgs.push(format!("openOverlay failed: {e}")),
                            }
                        }
                        ratatui_shell::HostEffect::CloseOverlay(id) => {
                            if let Some((name, _, keep)) = overlays.close(&id) {
                                if keep {
                                    persist_kept!();
                                }
                                msgs.push(format!("overlay closed: {name}"));
                            }
                        }
                        ratatui_shell::HostEffect::CloseSelf => {
                            // Clock Close semantics: quit the
                            // MOD, not the program.
                            match &source {
                                Some(id) => {
                                    if let Some((name, _, keep)) =
                                        overlays.close(id)
                                    {
                                        if keep {
                                            persist_kept!();
                                        }
                                        msgs.push(format!(
                                            "mod off: {name} (closed) \u{2014} {} m picker",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                    }
                                }
                                None => {
                                    if layout.mod_dock
                                        != ModDock::Hidden
                                        || app.pinned_active.is_some()
                                    {
                                        let name = layout
                                            .mod_name
                                            .clone()
                                            .unwrap_or_else(|| {
                                                mod_short_name(
                                                    &watcher.path,
                                                )
                                            });
                                        layout.close_mod();
                                        // Pinned self-close turns
                                        // it off (remembered);
                                        // badge retained (#557).
                                        if app.pinned_active.as_deref()
                                            == Some(name.as_str())
                                        {
                                            app.pinned_active = None;
                                            app.pinned_visible = false;
                                            let _ = pinned_persist!();
                                        }
                                        app.picker = None;
                                        if app.focus_pane
                                            == FocusPane::Mod
                                        {
                                            if !app.focus(
                                                snap.terminals.len(),
                                            ) {
                                                app.focus_pane =
                                                    FocusPane::Sidebar;
                                            }
                                        }
                                        let default_note = if args
                                            .cfg
                                            .default_mod_explicit
                                            && args
                                                .cfg
                                                .default_mod
                                                .as_deref()
                                                .is_some_and(|d| {
                                                    mod_short_name(d)
                                                        == name
                                                })
                                        {
                                            " \u{00b7} default mod: returns on restart (Shift+S on none clears)"
                                        } else {
                                            ""
                                        };
                                        msgs.push(format!(
                                            "mod off: {name} (closed){default_note} \u{2014} {} m picker",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                        watcher.set_data(herdr_data(
                                            &snap, &app, &args,
                                        ));
                                    }
                                }
                            }
                        }
                        ratatui_shell::HostEffect::SetBadge(text) => {
                            // Pinned owner: badge rides its
                            // button, retained across hide /
                            // switch / off (refs #557). Other
                            // mods: single #355 slot, last
                            // call wins, owner death clears.
                                    let (owner, mod_name, hotkeys) =
                                        match &source {
                                            Some(id) => (
                                                BadgeOwner::Overlay(
                                                    id.clone(),
                                                ),
                                                overlays
                                                    .overlays
                                                    .iter()
                                                    .find(|o| &o.id == id)
                                                    .map(|o| {
                                                        o.name.clone()
                                                    })
                                                    .unwrap_or_else(
                                                        || "mod".into(),
                                                    ),
                                                overlays
                                                    .watcher_mut(id)
                                                    .map(|w| {
                                                        w.hotkeys.clone()
                                                    })
                                                    .unwrap_or_default(),
                                            ),
                                            None => (
                                                BadgeOwner::Dock,
                                                layout
                                                    .mod_name
                                                    .clone()
                                                    .unwrap_or_else(|| {
                                                        mod_short_name(
                                                            &watcher.path,
                                                        )
                                            }),
                                        watcher.hotkeys.clone(),
                                    ),
                                };
                            apply_set_badge(
                                &mut app,
                                &args.cfg,
                                owner,
                                mod_name,
                                hotkeys.first().map(|(key, _)| {
                                    pretty_mod_hotkey(key, &args.cfg)                                    }),
                                text.as_deref(),
                            );
                        }
                        ratatui_shell::HostEffect::XWindowCapture { window_id } => {
                            // Gesture-bound in JS (refs #468);
                            // here: probe + selection gates,
                            // honest message, never a fake.
                            match (
                                outer_caps.rio_xwindow,
                                xwindow::parse_xid(&window_id),
                                app.selected_address(&snap),
                            ) {
                                (_, _, Some(address))
                                    if hc::is_pending_address(&address) =>
                                {
                                    msgs.push(
                                        "x-window: shell still starting \u{2014} capture once it is ready".into(),
                                    );
                                }
                                (true, Some(xid), Some(address)) => {
                                    msgs.push(xwin.start(xid, address));
                                }
                                (false, _, _) => msgs.push(
                                    "x-window: outer terminal did not answer the Rio capture probe — needs Rio with X capture support".into(),
                                ),
                                (_, None, _) => msgs.push(format!(
                                    "x-window: {window_id:?} is not a valid X window id"
                                )),
                                (_, _, None) => msgs.push(
                                    "x-window: no pane selected to show the window over".into(),
                                ),
                            }
                        }
                        ratatui_shell::HostEffect::XWindowStop => {
                            if let Some(bytes) = xwin.stop() {
                                pending_xwin.extend(bytes);
                                msgs.push("x-window: capture stopped".into());
                            }
                        }
                        ratatui_shell::HostEffect::RunCommand { name, args } => {
                            pending_actions.push_back(
                                config::Action::RunCommand(name, args));
                        }
                        other => plain.push(other),
                    }
                }
                let (msg, quit) =
                    execute_effects(&mut terminal, plain, &mut notify_limiter);
                if let Some(msg) = msg {
                    msgs.push(msg);
                }
                (
                    if msgs.is_empty() {
                        None
                    } else {
                        Some(msgs.join("; "))
                    },
                    quit,
                )
            }};
        }
        // Turn the dock mod off (picker re-select): full-width
        // terminal again; focus never stays on the vanished
        // mod pane. If it is the persisted default, say it
        // returns on restart and name the clear route.
        macro_rules! close_mod {
            ($why:expr) => {{
                let name = layout
                    .mod_name
                    .clone()
                    .unwrap_or_else(|| mod_short_name(&watcher.path));
                // Pinned active dock (refs #557): closing
                // hides it (keeps running, badge live,
                // remembered); picker None turns it off.
                if app.pinned_active.as_deref() == Some(name.as_str()) &&                layout.mod_shown() {
                    layout.mod_dock = ModDock::Hidden;
                    layout.mod_size = 0;
                    app.pinned_visible = false;
                app.picker = None;
                if app.focus_pane == FocusPane::Mod {
                    app.land_command(&snap);
                    if snap.terminals.is_empty() {
                        app.focus_pane = FocusPane::Sidebar;
                        }
                    } else {
                        app.enter_command(&snap);
                    }
                    let saved = pinned_persist!();
                    last_action = Some(format!(
                        "pinned {name} hidden ({}) \u{2014} click its button to show{saved}",
                        $why
                    ));
                    watcher.set_data(herdr_data(&snap, &app, &args));
                } else {
                    layout.close_mod();
                    app.picker = None;
                    if app.focus_pane == FocusPane::Mod {
                        app.land_command(&snap);
                        if snap.terminals.is_empty() {
                            app.focus_pane = FocusPane::Sidebar;
                        }
                    } else {                    app.enter_command(&snap);
                    }
                    let default_note = if args.cfg.default_mod_explicit
                        && args
                            .cfg
                            .default_mod
                            .as_deref()
                            .is_some_and(|d| mod_short_name(d) == name)
                    {
                        " \u{00b7} default mod: returns on restart (Shift+S on none clears)"
                    } else {
                        ""
                    };
                    last_action = Some(format!(
                        "mod off: {name} ({}){default_note} \u{2014} {} m picker",
                        $why,
                        prefix_label(&args.cfg.prefix)
                    ));
                    watcher.set_data(herdr_data(&snap, &app, &args));
                }
            }};
        }
        // Execute an M1 chrome click (refs #301): select
        // the clicked pane/tab first where the action is
        // pane-addressed (split beside/below act on THAT
        // pane), then queue the keyboard Action.
        macro_rules! chrome_execute {
            ($kind:expr) => {{
                let kind: ChromeKind = $kind;
                // Chrome is outside the pane: COMMAND
                // (refs #525). Spawn actions queued here
                // land TYPE when they finish; rename
                // returns to the pre-click mode, so
                // capture before entering COMMAND.
                if matches!(kind, ChromeKind::NewSpace | ChromeKind::RenameSpace) {
                    app.capture_rename_return(&snap);
                }
                app.enter_command(&snap);
                match kind {
                    ChromeKind::NewTab => {
                        pending_actions.push_back(config::Action::NewTab)
                    }
                    ChromeKind::NewSpace => {
                        pending_actions.push_back(config::Action::SpaceNew)
                    }
                    ChromeKind::RenameSpace => {
                        pending_actions
                            .push_back(config::Action::SpaceRename)
                    }
                    ChromeKind::BookmarkSpace => {
                        pending_actions
                            .push_back(config::Action::BookmarkToggle)
                    }
                    ChromeKind::RemoveTabOnly => {
                        pending_actions
                            .push_back(config::Action::CloseTabOnly)
                    }
                    ChromeKind::NewStackPane(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.land_command(&snap);
                        pending_actions
                            .push_back(config::Action::NewStackPane);
                    }
                    ChromeKind::CloseTab(i) => {
                        pending_actions
                            .push_back(config::Action::CloseTabKill(i));
                    }
                    ChromeKind::SplitBeside(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.land_command(&snap);
                        pending_actions
                            .push_back(config::Action::SplitVertical);
                    }
                    ChromeKind::SplitBelow(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.land_command(&snap);
                        pending_actions
                            .push_back(config::Action::SplitHorizontal);
                    }
                    ChromeKind::ZoomPane(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.land_command(&snap);
                        pending_actions
                            .push_back(config::Action::ZoomToggle);
                    }
                    ChromeKind::StackPane(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.land_command(&snap);
                        pending_actions
                            .push_back(config::Action::StackToggle);
                    }
                    ChromeKind::PinPane(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.land_command(&snap);
                        pending_actions
                            .push_back(config::Action::PinToggle);
                    }
                    ChromeKind::FlagTab(_) => {
                        // Tab flag (refs #631): act on the
                        // active tab as-is; selection stays
                        // where the layout has it.
                        pending_actions
                            .push_back(config::Action::PinToggle);
                    }
                    ChromeKind::CopyPaneId(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.land_command(&snap);
                        if let Some(t) = snap.terminals.get(i) {
                            let text = pane_copy_id(&snap, t);
                            let backend = terminal.backend_mut();
                            let _ = backend
                                .write_all(osc52_copy(&text).as_bytes());
                            let _ = backend.flush();
                            last_action =
                                Some(format!("copied {text} (OSC 52)"));
                        }
                        refresh_output(&mut snap, app.selected);
                    }
                    ChromeKind::PinTab(i) => {
                        if app.switch_tab(i, &snap) {
                            app.land_command(&snap);
                            last_action = Some(app.tab_switch_label());
                        } else if i == app.active_tab {
                            last_action = Some(format!(
                                "{} \u{2014} already active",
                                app.tab_label()
                            ));
                        }
                    }
                    ChromeKind::ClosePane(i)
                    | ChromeKind::CloseUnavailable(i) => {
                        pending_actions
                            .push_back(config::Action::KillPane(i));
                    }
                    ChromeKind::ToggleSidebar => pending_actions
                        .push_back(config::Action::ToggleSidebar),
                    ChromeKind::ModPicker => {
                        app.menu = None;
                        pending_actions
                            .push_back(config::Action::ModPicker);
                    }
                    ChromeKind::CloseMod => {
                        pending_actions
                            .push_back(config::Action::CloseMod)
                    }
                    ChromeKind::Menu | ChromeKind::Cm => {
                        app.help = None;
                        app.picker = None;
                        app.menu = if app.menu.is_some() {
                            None
                        } else {
                            Some(0)
                        };
                        last_action = Some(if app.menu.is_some() {
                            "menu: j/k move, Enter run, Esc close".into()
                        } else {
                            "menu closed".into()
                        });
                    }
                    ChromeKind::Help => {
                        app.menu = None;
                        pending_actions.push_back(config::Action::Help);
                    }
                    ChromeKind::DebugOverlay => {
                        app.menu = None;
                        pending_actions
                            .push_back(config::Action::DebugToggle);
                    }
                    ChromeKind::Refresh => pending_actions
                        .push_back(config::Action::Refresh),
                    ChromeKind::ReportIssue => {
                        pending_actions.push_back(config::Action::ReportIssue)
                    }
                    ChromeKind::Quit => pending_actions
                        .push_back(config::Action::Quit),
                    ChromeKind::ModeType => pending_actions
                        .push_back(config::Action::ModeType),
                    ChromeKind::ModeCommand => pending_actions
                        .push_back(config::Action::ModeCommand),
                    ChromeKind::Handover => pending_actions
                        .push_back(config::Action::Handover),
                    ChromeKind::SharePane(i) => {
                        app.menu = None;
                        app.selected = i;
                        if let Some(t) = snap.terminals.get(i) {
                            app.sharing.dialog =
                                Some(sharing::Dialog::create(t.address.clone()));
                            last_action = Some(
                                "share: j/k field, h/l change, Enter create, Esc cancel".into(),
                            );
                        }
                    }
                    ChromeKind::JoinShare => {
                        app.menu = None;
                        app.sharing.dialog = Some(sharing::Dialog::Join {
                            invite: String::new(),
                            error: None,
                        });
                        last_action =
                            Some("join: paste invite, Enter join, Esc cancel".into());
                    }
                    ChromeKind::SharesList => {
                        app.menu = None;
                        app.sharing.dialog =
                            Some(sharing::Dialog::List { sel: 0, error: None });
                        last_action = Some(
                            "shares: j/k, x revoke, e extend 1h, p host pointer, Esc close"
                                .into(),
                        );
                    }
                    ChromeKind::PinnedMod(idx) => {
                        pinned_toggle!(idx);
                    }
                    ChromeKind::PinnedOverflow => {
                        // Naming route: open the menu, where
                        // every pinned mod has a row.
                        app.picker = None;
                        app.menu = Some(0);
                        last_action = Some(format!(
                            "pinned overflow: {} \u{2014} pick from the menu",
                            args.cfg
                                .pinned_overflow
                                .iter()
                                .cloned()
                                .chain(
                                    args.cfg
                                        .pinned_mods
                                        .iter()
                                        .map(|p| p.display_label().to_string())
                                )
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                    ChromeKind::DirMod(idx) => {
                        dir_open!(idx);
                    }
                    ChromeKind::ProjectMod(idx) => {
                        project_open!(idx);
                    }
                    ChromeKind::ProjectRevoke(idx) => {
                        app.menu = None;
                        let entry = project_mods_here(&args.cfg, &app, &snap)
                            .mods
                            .get(idx)
                            .cloned();
                        match entry {
                            Some(entry) => {
                                match config::revoke_project_trust(
                                    &args.cfg.rtui_home,
                                    &entry.project_dir,
                                    &entry.name,
                                ) {
                                    Ok(true) => {
                                        *app.project_cache.borrow_mut() =
                                            None;
                                        last_action = Some(format!(
                                            "trust revoked: {} \u{2014} next open asks again",
                                            entry.display_label()
                                        ));
                                    }
                                    Ok(false) => {
                                        last_action = Some(format!(
                                            "no trust decision for {}",
                                            entry.display_label()
                                        ));
                                    }
                                    Err(e) => {
                                        last_action = Some(format!(
                                            "revoke trust failed: {e}"
                                        ));
                                    }
                                }
                            }
                            None => {
                                last_action = Some(
                                    "no project mod for this pane".into(),
                                );
                            }
                        }
                    }
                    ChromeKind::TrustAllow => {
                        trust_decide!(true);
                    }
                    ChromeKind::TrustDeny => {
                        trust_decide!(false);
                    }
                    ChromeKind::ModBadge => {
                        app.menu = None;
                        if let Some(badge) = app.badge.clone() {
                            let overlay_open = match &badge.owner {
                                BadgeOwner::Overlay(id) => overlays
                                    .overlays
                                    .iter()
                                    .any(|o| &o.id == id),
                                BadgeOwner::Dock => false,
                            };
                            match badge_click(
                                &badge,
                                layout.mod_dock == ModDock::Hidden,
                                layout.mod_shown(),
                                overlay_open,
                                &prefix_label(&args.cfg.prefix),
                            ) {
                                BadgeClick::FocusDock => {
                                    app.focus_pane = FocusPane::Mod;
                                    last_action = Some(format!(
                                        "mod: {} (badge)",
                                        badge.mod_name
                                    ));
                                }
                                BadgeClick::RaiseOverlay(id) => {
                                    overlays.raise(&id);
                                    last_action = Some(format!(
                                        "mod: {} (badge)",
                                        badge.mod_name
                                    ));
                                }
                                BadgeClick::Feedback(msg) => {
                                    last_action = Some(msg);
                                }
                            }
                        }
                    }
                }
                watcher.set_data(herdr_data(&snap, &app, &args));
            }};
        }
        // Picker none: turn off EVERYTHING — dock mod and all
        // open overlays — naming what turned off.
        macro_rules! turn_off_all {
            () => {{
                let mut off: Vec<String> = Vec::new();
                // Hidden pinned active is running too:
                // picker None turns it off, remembered,
                // badge retained on its button (#557).
                if layout.mod_dock == ModDock::Hidden {
                    if let Some(name) = app.pinned_active.clone() {
                        off.push(name);
                    }
                }
                if layout.mod_dock != ModDock::Hidden {
                    off.push(
                        layout
                            .mod_name
                            .clone()
                            .unwrap_or_else(|| mod_short_name(&watcher.path)),
                    );
                    layout.close_mod();
                }
                off.extend(overlays.close_all());
                let pinned_saved = if !args.cfg.pinned_mods.is_empty() {
                    app.pinned_active = None;
                    app.pinned_visible = false;
                    pinned_persist!()
                } else {
                    String::new()
                };
                persist_kept!();
                app.picker = None;
                if app.focus_pane == FocusPane::Mod {
                    app.land_command(&snap);
                    if snap.terminals.is_empty() {
                        app.focus_pane = FocusPane::Sidebar;
                    }
                } else {
                    app.enter_command(&snap);
                }
                last_action = Some(if off.is_empty() {
                    format!(
                        "mods already off \u{2014} {} m picker",
                        prefix_label(&args.cfg.prefix)
                    )
                } else if args.cfg.pinned_mods.is_empty() {
                    format!(
                        "mods off: {} \u{2014} {} m picker",
                        off.join(", "),
                        prefix_label(&args.cfg.prefix)
                    )
                } else {
                    format!(
                        "mods off: {} \u{2014} pinned buttons stay; click one to reopen{pinned_saved}",
                        off.join(", ")
                    )
                });
                watcher.set_data(herdr_data(&snap, &app, &args));
            }};
        }
        // Open a picker entry (#175): overlay-declaring mods
        // float (#192, dock untouched); other mods dock by
        // place/size (#195), or toggle off when re-selected.
        // Failure keeps the old mod and reports in the
        // overlay; success closes the picker and focuses Mod
        // only when the mod is focusable and actually shows
        // a pane — a non-focusable mod never steals typing.
        // Session only: settings change only via Shift+S.
        macro_rules! picker_choose {
            ($entry:expr) => {{
                let entry: config::ModInfo = $entry;
                if entry.overlay.is_some()
                    && overlays.names().iter().any(|n| n == &entry.name)
                {
                    // Re-selecting the current overlay mod
                    // turns it OFF (footer promise, every kind).
                    let closed = overlays.close_by_name(&entry.name);
                    persist_kept!();
                    app.picker = None;
                    app.enter_command(&snap);
                    last_action = Some(format!(
                        "mod off: {} (overlay closed) \u{2014} {} m picker",
                        closed.join(", "),
                        prefix_label(&args.cfg.prefix)
                    ));
                } else if entry.overlay.is_some() {
                    match overlays.open_entry(
                        &entry,
                        config::OverlaySpec::default(),
                        serde_json::json!({}),
                        &herdr_data(&snap, &app, &args),
                        &args.cfg,
                    ) {
                        Ok(msg) => {
                            app.picker = None;
                            app.enter_command(&snap);
                            persist_kept!();
                            last_action = Some(msg);
                        }
                        Err(e) => {
                            if let Some(picker) = &mut app.picker {
                                picker.error = Some(e.clone());
                                picker.notice = None;
                            }
                            last_action = Some(format!("overlay failed: {e}"));
                        }
                    }
                } else if layout.mod_dock != ModDock::Hidden
                    && layout.mod_name.as_deref() == Some(entry.name.as_str())
                {
                    close_mod!("re-selected");
                } else {
                    match switch_mod(
                        &mut watcher,
                        &entry,
                        herdr_data(&snap, &app, &args),
                    ) {
                        Ok(name) => {
                            args.mod_path = entry.main.clone();
                            app.picker = None;
                            let sidebar_width = layout.sidebar_width;
                            layout = LayoutState::docked(&args.cfg, &name, &entry);
                            layout.sidebar_width = sidebar_width;
                            app.enter_command(&snap);
                            if entry.focusable && layout.mod_shown() {
                                app.focus_pane = FocusPane::Mod;
                            } else if app.focus_pane == FocusPane::Mod
                                && !layout.mod_shown()
                            {
                                app.land_command(&snap);
                                if snap.terminals.is_empty() {
                                    app.focus_pane = FocusPane::Sidebar;
                                }
                            }
                            // Pinned state follows the dock
                            // (refs #557): choosing a pinned
                            // mod activates it; choosing any
                            // other dock mod deactivates
                            // pinned (badges retained).
                            if !args.cfg.pinned_mods.is_empty() {
                                if args.cfg.pinned_mods.iter().any(|p| p.name == name) {
                                    app.pinned_active = Some(name.clone());
                                    app.pinned_visible = layout.mod_shown();
                                    app.pinned_errors.remove(&name);
                                } else {
                                    app.pinned_active = None;
                                    app.pinned_visible = false;
                                }
                                let _ = pinned_persist!();
                            }
                            last_action = Some(format!(
                                "mod: {} ({}; {} m picker)",
                                layout.dock_label(),
                                entry.source.label(),
                                prefix_label(&args.cfg.prefix)
                            ));
                            watcher.set_data(herdr_data(&snap, &app, &args));
                        }
                        Err(e) => {
                            if let Some(picker) = &mut app.picker {
                                picker.error = Some(e.clone());
                                picker.notice = None;
                            }
                            last_action = Some(format!("mod switch failed: {e}"));
                        }
                    }
                }
            }};
        }
        // Open a dir mod (refs #576): badge click,
        // `prefix+d`, or its menu row. Opening reuses the
        // picker route (overlay mods float, dock mods dock
        // by manifest, failure keeps the previous dock);
        // a pinned winner shows through its pinned button
        // (never hides from the dir route), an already
        // open overlay is raised, an already shown dock
        // is focused. A missing mod names the problem and
        // keeps the previous dock, like pinned.
        macro_rules! dir_open {
            ($idx:expr) => {{
                app.menu = None;
                if let Some(entry) = args.cfg.dir_mods.get($idx).cloned() {
                    if let Some(pidx) = args
                        .cfg
                        .pinned_mods
                        .iter()
                        .position(|p| p.name == entry.name)
                    {
                        if app.pinned_active.as_deref()
                            == Some(entry.name.as_str())
                            && layout.mod_shown()
                        {
                            last_action = Some(format!(
                                "dir mod {} already shown (pinned)",
                                entry.display_label()
                            ));
                        } else {
                            pinned_toggle!(pidx);
                        }
                    } else if let Some(id) = overlays
                        .overlays
                        .iter()
                        .find(|o| o.name == entry.name)
                        .map(|o| o.id.clone())
                    {
                        overlays.raise(&id);
                        last_action = Some(format!(
                            "mod: {} (dir {})",
                            entry.display_label(),
                            entry.dir
                        ));
                    } else if layout.mod_shown()
                        && layout.mod_name.as_deref()
                            == Some(entry.name.as_str())
                    {
                        app.focus_pane = FocusPane::Mod;
                        last_action = Some(format!(
                            "mod: {} (dir {})",
                            entry.display_label(),
                            entry.dir
                        ));
                    } else if layout.mod_dock == ModDock::None
                        && layout.mod_name.as_deref()
                            == Some(entry.name.as_str())
                    {
                        last_action = Some(format!(
                            "dir mod {} already running (place none, no pane)",
                            entry.display_label()
                        ));
                    } else {
                        let resolved = entry.path.as_ref().and_then(|path| {
                            if !path.exists() {
                                return None;
                            }
                            let manifest =
                                config::manifest_for_entry(path);
                            Some(config::ModInfo {
                                name: entry.name.clone(),
                                main: Some(path.clone()),
                                ..manifest
                            })
                        });
                        match resolved {
                            Some(info) => {
                                picker_choose!(info);
                            }
                            None => {
                                last_action = Some(format!(
                                    "dir mod {} failed: {} not found \u{2014} previous dock kept; --check reports it",
                                    entry.display_label(),
                                    entry.mod_ref
                                ));
                            }
                        }
                    }
                }
                watcher.set_data(herdr_data(&snap, &app, &args));
            }};
        }
        // Open a fresh project mod entry (refs #582):
        // refusal/denied/untrusted never run code; allowed
        // reuses the picker route (overlay floats, dock by
        // manifest, failure keeps the previous dock).
        macro_rules! project_open_entry {
            ($entry:expr) => {{
                let entry: config::ProjectMod = $entry;
                if let Some(error) = &entry.error {
                    last_action = Some(format!(
                        "project mod {} refused: {error} \u{2014} previous dock kept",
                        entry.display_label()
                    ));
                } else if let Some(id) = overlays
                    .overlays
                    .iter()
                    .find(|o| o.name == entry.identity())
                    .map(|o| o.id.clone())
                {
                    overlays.raise(&id);
                    last_action = Some(format!(
                        "mod: {} (project {})",
                        entry.display_label(),
                        entry.project_dir.display()
                    ));
                } else if layout.mod_shown()
                    && layout.mod_name.as_deref()
                        == Some(entry.identity().as_str())
                {
                    app.focus_pane = FocusPane::Mod;
                    last_action = Some(format!(
                        "mod: {} (project {})",
                        entry.display_label(),
                        entry.project_dir.display()
                    ));
                } else if layout.mod_dock == ModDock::None
                    && layout.mod_name.as_deref()
                        == Some(entry.identity().as_str())
                {
                    last_action = Some(format!(
                        "project mod {} already running (place none, no pane)",
                        entry.display_label()
                    ));
                } else {
                    match entry.trust {
                        config::ProjectTrust::Allowed => {
                            let mut info = entry.info.clone();
                            info.name = entry.identity();
                            info.main = entry.entry.clone();
                            picker_choose!(info);
                        }
                        config::ProjectTrust::Denied => {
                            last_action = Some(format!(
                                "project mod {} denied \u{2014} revoke trust in the menu to re-ask",
                                entry.display_label()
                            ));
                        }
                        config::ProjectTrust::Untrusted => {
                            last_action = Some(format!(
                                "trust prompt: run project mod {} from {}? y allow, n deny",
                                entry.display_label(),
                                entry.project_dir.display()
                            ));
                            app.trust_prompt = Some(entry);
                        }
                    }
                }
            }};
        }
        // Open a project mod by badge/menu index (refs
        // #582): re-discover first (fresh hash + trust),
        // so a code change while sitting in the dir
        // re-prompts instead of running on a stale allow.
        macro_rules! project_open {
            ($idx:expr) => {{
                app.menu = None;
                let idx: usize = $idx;
                if idx == usize::MAX {
                    let found = project_mods_refresh(&args.cfg, &app, &snap);
                    last_action = Some(format!(
                        "project mods refused: {}",
                        found.error.as_deref().unwrap_or("discovery failed")
                    ));
                } else {
                    let snapshot = project_mods_here(&args.cfg, &app, &snap)
                        .mods
                        .get(idx)
                        .cloned();
                    match snapshot {
                        Some(before) => {
                            let found = project_mods_refresh(
                                &args.cfg, &app, &snap,
                            );
                            match found.mods.into_iter().find(|m| {
                                m.name == before.name
                                    && m.project_dir == before.project_dir
                            }) {
                                Some(entry) => {
                                    project_open_entry!(entry);
                                }
                                None => {
                                    last_action = Some(format!(
                                        "project mod {} is gone \u{2014} badge refreshed",
                                        before.display_label()
                                    ));
                                }
                            }
                        }
                        None => {
                            last_action = Some(
                                "no project mod for this pane".into(),
                            );
                        }
                    }
                }
                watcher.set_data(herdr_data(&snap, &app, &args));
            }};
        }
        // Trust prompt decision (refs #582): allow records
        // dir+hash then opens (re-checking the hash did
        // not change under the prompt); deny records and
        // stays quiet. A store failure is named, never
        // silent — allow still opens this once, because
        // the user just said yes to this exact code.
        macro_rules! trust_decide {
            ($allowed:expr) => {{
                let allowed: bool = $allowed;
                if let Some(entry) = app.trust_prompt.take() {
                    let recorded = match &entry.hash {
                        Some(hash) => config::record_project_trust(
                            &args.cfg.rtui_home,
                            &entry.project_dir,
                            &entry.name,
                            hash,
                            allowed,
                        )
                        .map(|_| ())
                        .map_err(|e| e),
                        None => Err("no content hash".into()),
                    };
                    *app.project_cache.borrow_mut() = None;
                    if allowed {
                        let found = project_mods_refresh(
                            &args.cfg, &app, &snap,
                        );
                        match found.mods.into_iter().find(|m| {
                            m.name == entry.name
                                && m.project_dir == entry.project_dir
                        }) {
                            Some(fresh) if fresh.hash == entry.hash => {
                                let mut fresh = fresh;
                                // The user allowed this exact
                                // hash; open even if recording
                                // it failed (named below).
                                fresh.trust = config::ProjectTrust::Allowed;
                                project_open_entry!(fresh);
                                if let Err(e) = recorded {
                                    last_action = Some(format!(
                                        "{} \u{b7} trust not remembered: {e}",
                                        last_action.take().unwrap_or_default()
                                    ));
                                }
                            }
                            Some(fresh) => {
                                last_action = Some(format!(
                                    "project mod {} changed under the prompt \u{2014} asking again",
                                    fresh.display_label()
                                ));
                                app.trust_prompt = Some(fresh);
                            }
                            None => {
                                last_action = Some(format!(
                                    "project mod {} is gone \u{2014} nothing ran",
                                    entry.display_label()
                                ));
                            }
                        }
                    } else {
                        last_action = Some(match recorded {
                            Ok(()) => format!(
                                "project mod {} denied \u{2014} badge stays quiet; revoke trust in the menu to re-ask",
                                entry.display_label()
                            ),
                            Err(e) => format!(
                                "project mod {} denied (not remembered: {e})",
                                entry.display_label()
                            ),
                        });
                    }
                }
                watcher.set_data(herdr_data(&snap, &app, &args));
            }};
        }
        // Async spawn completion (refs #478): poll receivers
        // each loop turn; a finished spawn refreshes once,
        // then swaps its placeholder for the real terminal
        // (or fails the pane with the reason). Awaiting-listing
        // spawns re-poll refresh ~2/s. Never blocks.
        // Spawn pane in empty bookmark (refs #497 slice 2).
        macro_rules! spawn_bookmark {
            () => {{
                if let Some(id) = app.bookmark_spawn.take() {
                    let dir = id.dir.clone();
                    let on = (id.machine != "local").then(|| id.machine.clone());
                    if snap.live {
                        let before: Vec<String> = snap.terminals.iter().map(|t| t.address.clone()).collect();
                        let name = unique_terminal_name(&snap);
                        let entry = hc::starting_shell_entry(&name, dir.clone(), on.clone(), None, Some(id.name.clone()));
                        let placeholder = entry.address.clone();
                        snap.terminals.push(entry);
                        app.selected = snap.terminals.len() - 1;
                        app.enter_type(&snap);
                        app.selected_machine = None;
                        let rx = hc::spawn_terminal_async(args.cfg.hc_path.clone(), args.cfg.core.clone(), args.cfg.socket.clone(), args.cfg.session.clone(), name.clone(), on.clone(), dir.clone(), Vec::new());
                        pending_spawns.push(PendingSpawn { placeholder, name: name.clone(), before, rx: Some(rx), what: "bookmark pane".into(), machine: on.clone(), started: std::time::Instant::now(), last_poll: std::time::Instant::now() });
                        last_action = Some(format!("bookmark {}: starting shell\u{2026}", id.label()));
                    } else {
                        let idx = demo_new_terminal_in(&mut snap, dir.clone(), on.clone(), None, Some(id.name.clone()));
                        app.selected = idx;
                        app.enter_type(&snap);
                        last_action = Some(format!("bookmark {}: new demo pane", id.label()));
                    }
                    refresh_output(&mut snap, app.selected);
                    watcher.set_data(herdr_data(&snap, &app, &args));
                }
            }};
        }
        macro_rules! poll_pending_spawns {
            () => {{
                if !pending_spawns.is_empty() {
                    let mut claimed: Vec<String> = Vec::new();
                    let mut i = 0;
                    while i < pending_spawns.len() {
                        enum Poll {
                            Waiting,
                            Listed,
                            Failed(String),
                        }
                        let poll = {
                            let pending = &mut pending_spawns[i];
                            // Elapsed line in the pane while
                            // starting (whole seconds).
                            let secs = pending.started.elapsed().as_secs();
                            if secs >= 2 {
                                if let Some(t) = snap.terminals.iter_mut().find(|t| {
                                    t.address == pending.placeholder
                                        && t.status.as_deref() == Some("starting")
                                }) {
                                    let line = format!("starting shell\u{2026} ({secs}s)");
                                    if t.output.first() != Some(&line) {
                                        if t.output.is_empty() {
                                            t.output.push(line);
                                        } else {
                                            t.output[0] = line;
                                        }
                                    }
                                }
                            }
                            match &pending.rx {
                                Some(rx) => match rx.try_recv() {
                                    Ok(Ok(())) => Poll::Listed,
                                    Ok(Err(e)) => Poll::Failed(e),
                                    Err(std::sync::mpsc::TryRecvError::Empty) => Poll::Waiting,
                                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                        Poll::Failed("spawn thread ended without a result".into())
                                    }
                                },
                                None => {
                                    if pending.last_poll.elapsed() >= Duration::from_millis(500) {
                                        Poll::Listed
                                    } else {
                                        Poll::Waiting
                                    }
                                }
                            }
                        };
                        match poll {
                            Poll::Waiting => i += 1,
                            Poll::Listed | Poll::Failed(_) => {
                                refresh_all!();
                                let candidate =
                                    pending_candidate(&snap, &pending_spawns[i], &claimed);
                                match (poll, candidate) {
                                    (_, Some(real)) => {
                                        claimed.push(real.clone());
                                        let pending = pending_spawns.remove(i);
                                        let (space_id, space_name) = swap_placeholder(
                                            &mut app,
                                            &mut snap,
                                            &pending.placeholder,
                                            &real,
                                        );
                                        // Rename/adopt during
                                        // starting: apply the
                                        // placeholder identity
                                        // if the real terminal
                                        // does not carry it.
                                        let mut label_note = String::new();
                                        if let (Some(id), Some(name)) = (&space_id, &space_name) {
                                            let carries = snap
                                                .terminals
                                                .iter()
                                                .find(|t| t.address == real)
                                                .is_some_and(|t| {
                                                    t.space_id.as_ref() == Some(id)
                                                        && t.space.as_ref() == Some(name)
                                                });
                                            if !carries {
                                                if let Err(e) = apply_space_labels(
                                                    &args.cfg,
                                                    &mut snap,
                                                    std::slice::from_ref(&real),
                                                    id,
                                                    name,
                                                ) {
                                                    label_note =
                                                        format!(" \u{b7} space label failed: {e}");
                                                } else {
                                                    refresh_all!();
                                                }
                                            }
                                        }
                                        let label = snap
                                            .terminals
                                            .iter()
                                            .find(|t| t.address == real)
                                            .map(|t| t.label.clone())
                                            .unwrap_or_else(|| real.clone());
                                        last_action = Some(format!(
                                            "{} ready: {label}{label_note}",
                                            pending.what
                                        ));
                                        refresh_output(&mut snap, app.selected);
                                        refresh_split_output(&mut snap, &app);
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    }
                                    (Poll::Listed, None) => {
                                        // Spawn ok, not listed
                                        // yet: keep polling.
                                        pending_spawns[i].rx = None;
                                        pending_spawns[i].last_poll = std::time::Instant::now();
                                        i += 1;
                                    }
                                    (Poll::Failed(e), None) => {
                                        let pending = pending_spawns.remove(i);
                                        last_action = Some(fail_placeholder(
                                            &mut snap,
                                            &pending,
                                            &e,
                                            &prefix_label(&args.cfg.prefix),
                                        ));
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    }
                                    (Poll::Waiting, None) => unreachable!(),
                                }
                            }
                        }
                    }
                }
            }};
        }
        ensure_feed!();
        // Mod Input (#413): last focused field id, so an
        // opt-in autofocus / focus() transition moves region
        // focus to the mod once — and prefix+Tab away is not
        // immediately stolen back.
        let mut prev_mod_input: Option<String> = None;
        // Dirty-frame skip (refs #564): the loop still
        // wakes for attach/input/timers, but draw + the
        // per-frame derivations only run when something
        // changed. Every mutation path below (input,
        // attach data, hc events, read results, mod
        // timers/effects, time deadlines) sets this.
        let mut frame_dirty = true;
        let mut last_draw_at: Option<std::time::Instant> = None;
        // Input coalescing (refs #566 reopen): a click
        // press+release (or fast typing) queued together
        // cost one full draw each (~10 ms at 80 panes,
        // 3 draws per space switch). When more input is
        // already queued at draw time, handle it first
        // and draw once; capped so a mouse-move flood
        // cannot starve paint.
        let mut draw_coalesce_skips: u32 = 0;
        // Mod hot-reload mtime stats on a cadence, not
        // per frame (refs #564).
        let mut next_mod_mtime_check = std::time::Instant::now();
        let mut last_event_refresh: Option<std::time::Instant> = None;
        let mut pending_event_refresh = false;
        let mut motion_is_active = false;
        let mut last_motion_phase: u64 = 0;
        // Last input/attach-data moment: attach wake is
        // 33 ms only while active, idle wakes at the
        // 250 ms cap (refs #564; 30 wakes/s of loop
        // bookkeeping alone cost ~1% at 80 panes).
        let mut last_activity = std::time::Instant::now();
        loop {
        // `/helper <name>` (refs #553): create the
        // agent-made worktree + spawn the helper pane on a
        // thread; the result lands as a status message.
        if let Some((name, agent, workdir)) = app.helper_spawn.take() {
            frame_dirty = true;
            let tx = send_tx.clone();
            let root = worktree_root(&args.cfg);
            let hc_path = args.cfg.hc_path.clone();
            let core = args.cfg.core.clone();
            let socket = args.cfg.socket.clone();
            let session = args.cfg.session.clone();
            std::thread::spawn(move || {
                let ctx = ratatui_shell::worktree::WorktreeContext {
                    workdir,
                    root,
                    live: true,
                };
                let params = serde_json::json!({
                    "action": "create",
                    "params": { "name": name },
                })
                .to_string();
                let msg = match ratatui_shell::worktree::execute(&params, &ctx) {
                    Ok(result) => {
                        let path = result["path"].as_str().unwrap_or_default();
                        let label = format!("helper-{name}");
                        match hc::spawn_terminal_cmd(
                            hc_path.as_deref(),
                            core.as_deref(),
                            socket.as_deref(),
                            session.as_deref(),
                            &label,
                            None,
                            Some(path),
                            std::slice::from_ref(&agent),
                            &[(hc::NAME_LABEL, &label)],
                        ) {
                            Ok(()) => format!(
                                "{label} spawned in agent/{name} \u{b7} helper, never master"
                            ),
                            Err(e) => format!(
                                "helper-{name} worktree ready, spawn failed: {e}"
                            ),
                        }
                    }
                    Err(e) => format!("helper-{name} failed: {e}"),
                };
                let _ = tx.send(msg);
            });
        }
            if !pending_spawns.is_empty() {
                // Starting-shell elapsed line + listing poll.
                frame_dirty = true;
            }
            poll_pending_spawns!();
            // #104: at the loop top, make the live input draft belong to
            // the selected terminal before anything is drawn or handled.
            // Only on a dirty frame (refs #564): selection /
            // snapshot changes are what these sync, and both
            // set frame_dirty when they happen.
            if frame_dirty {
                app.sync_pin_tab_selection(&snap);
                app.sync_active_space(&snap);
                app.sync_input_draft(&snap);
            }
            // Turned-off mod is truly off: no timers/hot-reload
            // until re-opened (watcher stays loaded for instant
            // re-open, but does not run). Exception (refs
            // #557): a hidden active pinned mod keeps running
            // so its button badge stays live.
            // Idle (refs #564): mtime stats on a 500 ms
            // cadence, JS tick only when a timer is due or
            // a host request is outstanding.
            let mod_mtime_due =
                std::time::Instant::now() >= next_mod_mtime_check;
            if mod_mtime_due {
                next_mod_mtime_check = std::time::Instant::now()
                    + Duration::from_millis(500);
            }
            let mod_running = layout.mod_dock != ModDock::Hidden
                || (app.pinned_active.is_some()
                    && app.pinned_active.as_deref() == layout.mod_name.as_deref());
            if mod_running {
                if mod_mtime_due && watcher.poll_mtime() {
                    frame_dirty = true;
                }
                if watcher.needs_tick() && watcher.tick()
                {
                    frame_dirty = true;
                }
            }
            if frame_dirty {
                let cur = if layout.mod_shown() {
                    watcher.node.focused_input_id()
                } else {
                    None
                };
                if cur.is_some() && cur != prev_mod_input {
                    app.focus_pane = FocusPane::Mod;
                }
                prev_mod_input = cur;
            }
            // Overlay sessions tick beside the dock mod
            // (#192); queued self-close/open effects drain
            // here (timer openOverlay is gesture-dropped in
            // JS, self-close is allowed).
            // Idle (refs #564): herdr_data is built only
            // when an overlay needs a poll (dirty frame,
            // timer due, mtime cadence) or a host request
            // needs the workdir — never per frame.
            {
                let mut effects: Vec<(Option<String>, ratatui_shell::HostEffect)> = watcher
                    .take_effects()
                    .into_iter()
                    .map(|e| (None::<String>, e))
                    .collect();
                let dock_requests = watcher.take_requests();
                let overlay_requests = overlays.take_requests();
                let overlay_poll = !overlays.overlays.is_empty()
                    && (frame_dirty || mod_mtime_due || overlays.timer_due());
                // Snapshot data only on a dirty frame: a
                // timer/mtime overlay poll reuses the data
                // overlays already have (refs #564).
                let data = ((overlay_poll && frame_dirty)
                    || !dock_requests.is_empty()
                    || !overlay_requests.is_empty())
                .then(|| herdr_data(&snap, &app, &args));
                if overlay_poll {
                    let (fx, changed) =
                        overlays.poll(data.as_ref(), mod_mtime_due);
                    frame_dirty |= changed;
                    effects.extend(
                        fx.into_iter().map(|(id, e)| (Some(id), e)),
                    );
                } else {
                    effects.extend(
                        overlays
                            .take_effects()
                            .into_iter()
                            .map(|(id, e)| (Some(id), e)),
                    );
                }
                if !effects.is_empty() {
                    frame_dirty = true;
                }
                let (msg, quit) = handle_effects!(effects);
                if quit {
                    break;
                }
                if let Some(msg) = msg {
                    last_action = Some(msg);
                    frame_dirty = true;
                }
                // Async host requests: dispatch queued herdr.hc
                // calls (dock + overlays) to the bounded pool,
                // then deliver finished results. Stale-session
                // deliveries (generation moved on / overlay
                // closed) are dropped, never settled into a
                // fresh session.
                let workdir = data
                    .as_ref()
                    .and_then(|d| d.workdir.clone())
                    .map(PathBuf::from);
                let dock_generation = watcher.generation();
                let mut rejected: Vec<HostRequestDone> = Vec::new();
                for req in dock_requests {
                    if let Err(done) = host_requests.submit(
                        RequestTarget::Dock {
                            generation: dock_generation,
                        },
                        req,
                        &snap,
                        workdir.clone(),
                        worktree_root(&args.cfg),
                        llm_config_path(),
                        hc_binary.clone(),
                    ) {
                        rejected.push(done);
                    }
                }
                for (overlay_id, generation, req) in overlay_requests {
                    if let Err(done) = host_requests.submit(
                        RequestTarget::Overlay {
                            id: overlay_id,
                            generation,
                        },
                        req,
                        &snap,
                        workdir.clone(),
                        worktree_root(&args.cfg),
                        llm_config_path(),
                        hc_binary.clone(),
                    ) {
                        rejected.push(done);
                    }
                }
                rejected.extend(host_requests.drain_done());
                for done in rejected {
                    match &done.target {
                        RequestTarget::Dock { generation }
                            if *generation == watcher.generation() =>
                        {
                            frame_dirty |=
                                watcher.deliver(done.id, done.result);
                        }
                        RequestTarget::Overlay { id, generation } => {
                            frame_dirty |= overlays.deliver(
                                id,
                                *generation,
                                done.id,
                                done.result,
                            );
                        }
                        _ => {}
                    }
                }
                // Deliveries may have queued notify/copy/open
                // effects from async continuations.
                let mut effects: Vec<(
                    Option<String>,
                    ratatui_shell::HostEffect,
                )> = watcher
                    .take_effects()
                    .into_iter()
                    .map(|e| (None::<String>, e))
                    .collect();
                effects.extend(
                    overlays
                        .take_effects()
                        .into_iter()
                        .map(|(id, e)| (Some(id), e)),
                );
                if !effects.is_empty() {
                    frame_dirty = true;
                }
                let (msg, quit) = handle_effects!(effects);
                if quit {
                    break;
                }
                if let Some(msg) = msg {
                    last_action = Some(msg);
                    frame_dirty = true;
                }
                // Badge owner lifecycle (#355): closing,
                // switching, or erroring the owning mod
                // clears the badge before the next draw;
                // another mod closing never touches it.
                // Owner changes are dirty-frame events
                // (refs #564), so idle frames skip this.
                if frame_dirty {
                    if let Some(badge) = &app.badge {
                        let overlay_state: Vec<(String, bool)> = overlays
                            .overlays
                            .iter()
                            .map(|o| {
                                (o.id.clone(), o.watcher.last_error.is_some())
                            })
                            .collect();
                        // Pinned badges are retained (refs
                        // #557): hide/switch/off never clear.
                        let pinned_owner = badge.owner == BadgeOwner::Dock
                            && args
                                .cfg
                                .pinned_mods
                                .iter()
                                .any(|p| p.name == badge.mod_name);
                        if !pinned_owner
                            && !badge_owner_alive(
                                badge,
                                layout.mod_dock == ModDock::Hidden,
                                layout.mod_name.as_deref(),
                                watcher.last_error.is_some(),
                                &overlay_state,
                            )
                        {
                            app.badge = None;
                        }
                    }
                }
            }
            tick += 1;
            let _ = tick;
            // Poll terminal output off-thread (#74): selected
            // + split panes + shown mod `pty_pane` terminals
            // (#492), 1 s cadence, backoff on failure.
            // A slow/hung read never blocks input or drawing.
            {
                let mut changed = false;
                while let Ok((address, result)) = read_rx.try_recv() {
                    read_in_flight.remove(&address);
                    let ok = matches!(&result, Ok(lines) if !lines.is_empty());
                    if ok {
                        read_failures = 0;
                    } else {
                        read_failures = read_failures.saturating_add(1);
                    }
                    next_read_poll = std::time::Instant::now() + read_poll_delay(read_failures);
                    if let Some(term) = snap.terminals.iter_mut().find(|t| t.address == address) {
                        changed |= apply_read_result(term, result);
                    }
                }
                if snap.live && std::time::Instant::now() >= next_read_poll {
                    if let Some(socket) = snap.socket.clone() {
                        // Poll what's shown (#492): dock tree
                        // only while its pane is shown (a
                        // hidden/none dock's watcher stays
                        // loaded but displays nothing), plus
                        // every open overlay tree.
                        let mut shown_trees: Vec<&ratatui_shell::UiNode> =
                            Vec::new();
                        if layout.mod_shown() {
                            shown_trees.push(&watcher.node);
                        }
                        shown_trees.extend(
                            overlays
                                .overlays
                                .iter()
                                .map(|o| &o.watcher.node),
                        );
                        let want = read_poll_want(
                            app.selected_address(&snap),
                            app.split
                                .as_ref()
                                .map(|tree| tree.terminals())
                                .unwrap_or_default(),
                            &shown_trees,
                            &snap.terminals,
                        );
                        for address in want {
                            if read_in_flight.insert(address.clone()) {
                                let tx = read_tx.clone();
                                let socket = socket.clone();
                                std::thread::spawn(move || {
                                    let result =
                                        hc::read_terminal_socket(&socket, &address);
                                    let _ = tx.send((address, result));
                                });
                            }
                        }
                        // Next due time is set when a result
                        // lands; until then don't respawn.
                        next_read_poll = std::time::Instant::now()
                            + read_poll_delay(read_failures);
                    }
                }
                if changed {
                    frame_dirty = true;
                    watcher.set_data(herdr_data(&snap, &app, &args));
                }
            }
            // Drain live-update notifications; coalesce a burst
            // into one re-snapshot. Foreground-only bursts
            // coalesce to EVENT_REFRESH_MIN and an unchanged
            // re-snapshot skips output/mod-data/draw
            // (refs #564); other kinds refresh at once.
            let mut events_changed = false;
            let mut foreground_only = true;
            while let Ok(ev) = events_rx.try_recv() {
                match ev {
                    hc::LiveEvent::Reach { actor, target, write, start } => {
                        if let Some(toast) = apply_reach(
                            &mut app.reaches, actor, target, write, start,
                            &snap, &args.cfg,
                        ) {
                            last_action = Some(toast);
                        }
                        frame_dirty = true;
                    }
                    hc::LiveEvent::Subscribed => {
                        app.reaches.clear();
                        snap.stale = false;
                        feed_state = Some("events: live".into());
                        frame_dirty = true;
                    }
                    hc::LiveEvent::Changed(kind) => {
                        if kind != "foreground" {
                            foreground_only = false;
                        }
                        app.debug.last_event =
                            Some((kind, std::time::Instant::now()));
                        events_changed = true;
                    }
                    hc::LiveEvent::Disconnected(e) => {
                        app.reaches.clear();
                        app.debug.reconnects =
                            app.debug.reconnects.saturating_add(1);
                        snap.stale = true;
                        feed_state =
                            Some(format!("events: reconnecting ({e})"));
                        frame_dirty = true;
                    }
                }
            }
            // Apply an off-thread re-snapshot when it lands
            // (refs #566 reopen); output arrives via the
            // read poll, so no synchronous terminal.read.
            while let Ok((generation, fresh)) = snap_rx.try_recv() {
                snap_in_flight = false;
                if generation == snap_generation
                    && apply_fresh!(fresh, true, false)
                {
                    frame_dirty = true;
                }
            }
            if events_changed || pending_event_refresh {
                let due = event_refresh_now(
                    last_event_refresh,
                    std::time::Instant::now(),
                    foreground_only || pending_event_refresh,
                );
                if due && !snap_in_flight {
                    pending_event_refresh = false;
                    last_event_refresh = Some(std::time::Instant::now());
                    snap_in_flight = true;
                    let generation = snap_generation;
                    let tx = snap_tx.clone();
                    let demo = args.demo;
                    let socket = args.cfg.socket.clone();
                    let session = args.cfg.session.clone();
                    let known = args.cfg.known_agents.clone();
                    std::thread::spawn(move || {
                        let mut fresh = hc::snapshot_with(
                            demo,
                            socket.as_deref(),
                            session.as_deref(),
                        );
                        enrich_agent_detection(&mut fresh, &known);
                        let _ = tx.send((generation, fresh));
                    });
                } else if events_changed {
                    pending_event_refresh = true;
                }
            }
            // #104: a refresh above may have moved the selection to
            // another terminal; re-sync so its draft is what is drawn
            // and what Enter would submit. Dirty frames only
            // (refs #564).
            if frame_dirty {
                app.sync_pin_tab_selection(&snap);
                app.sync_active_space(&snap);
                app.sync_input_draft(&snap);
            }
            while let Ok(msg) = send_rx.try_recv() {
                last_action = Some(msg);
                frame_dirty = true;
                if refresh_output(&mut snap, app.selected) {
                    watcher.set_data(herdr_data(&snap, &app, &args));
                }
            }
            // Attach lifecycle (#287): drain stream events,
            // then make the attachment match selection + pane
            // size. Detach on selection change/demo/no pane;
            // resize propagates to hc + grid together.
            // Graphics state follows the attachment (refs
            // #456): pane switch/detach deletes our clones
            // from the outer terminal and starts fresh, so
            // no image ghosts into another pane. Placeholder
            // cells live in the old grid, already discarded.
            {
                let current = attach_state.as_ref().map(|(h, _)| h.address.clone());
                if current != graphics_for {
                    if pane_kitty {
                        if let Some(g) = &pane_graphics {
                            for id in g.placed_outer_ids() {
                                pending_deletes
                                    .extend(graphics::delete_bytes(id));
                            }
                        }
                    }
                    pane_graphics = current.as_ref().map(|_| {
                        let mut caps = outer_caps;
                        caps.kitty = pane_kitty;
                        graphics::Graphics::new(caps, true)
                    });
                    graphics_parser = graphics::StreamParser::default();
                    graphics_for = current;
                }
            }
            while let Ok(ev) = attach_rx.try_recv() {
                match ev {
                    attach::AttachEvent::Data(address, bytes) => {
                        frame_dirty = true;
                        last_activity = std::time::Instant::now();
                        if attach_failed
                            .as_ref()
                            .is_some_and(|(a, _, _, _)| a == &address)
                        {
                            attach_failed = None;
                        }
                        if app.attach_unavailable.as_deref()
                            == Some(address.as_str())
                        {
                            app.attach_unavailable = None;
                        }
                        if let Some((handle, grid)) = &mut attach_state {
                            if handle.address == address {
                                for seg in graphics_parser.feed(&bytes) {
                                    match seg {
                                        graphics::Segment::Text(t) => {
                                            grid.process(&t)
                                        }
                                        graphics::Segment::Kitty(cmd) => {
                                            if let Some(g) = &mut pane_graphics {
                                                for ev in g.handle(
                                                    cmd, grid.cols, grid.rows,
                                                ) {
                                                    match ev {
                                                        graphics::Event::Reply(r) => {
                                                            handle.send(r)
                                                        }
                                                        graphics::Event::Place(pl) => {
                                                            // Program-emitted
                                                            // U=1 prints its
                                                            // own cells;
                                                            // documented
                                                            // unsupported
                                                            // (refs #456).
                                                            if !pl.program_virtual {
                                                                if pane_kitty {
                                                                    pending_uploads.extend(
                                                                        graphics::upload_bytes(&pl),
                                                                    );
                                                                }
                                                                let (_, col) =
                                                                    grid.cursor_pos();
                                                                let restore =
                                                                    grid.fg_restore_sgr();
                                                                let cells =
                                                                    graphics::placeholder_bytes(
                                                                        &pl,
                                                                        col,
                                                                        grid.cols,
                                                                        &restore,
                                                                        !pane_kitty,
                                                                    );
                                                                grid.process(&cells);
                                                            }
                                                        }
                                                        graphics::Event::DeleteOuter(id) => {
                                                            if pane_kitty {
                                                                pending_deletes.extend(
                                                                    graphics::delete_bytes(id),
                                                                );
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    attach::AttachEvent::Closed(address, reason) => {
                        let current = attach_state
                            .as_ref()
                            .is_some_and(|(h, _)| h.address == address);
                        if current && reason != "detached" {
                            attach_state = None;
                            let attempts = attach_failed
                                .as_ref()
                                .filter(|(a, _, _, _)| a == &address)
                                .map(|(_, _, _, n)| n + 1)
                                .unwrap_or(0);
                            attach_failed = Some((
                                address.clone(),
                                reason.clone(),
                                std::time::Instant::now()
                                    + attach_backoff(attempts),
                                attempts,
                            ));
                            frame_dirty = true;
                            // Mirror into App (refs #638)
                            // so sidebar row / menu /
                            // prefix+x close routes see
                            // the unavailable pane.
                            app.attach_unavailable =
                                Some(address.clone());
                            last_action = Some(format!(
                                "attach unavailable for {address} ({reason}) \u{2014} polling + draft row"
                            ));
                        }
                    }
                }
            }
            // Attach lifecycle derivation only when the
            // frame is dirty or a retry is due (refs #564):
            // selection/layout/size/snapshot changes are
            // dirty events, so idle wakes skip it.
            if frame_dirty
                || attach_failed.as_ref().is_some_and(|(_, _, retry_at, _)| {
                    std::time::Instant::now() >= *retry_at
                })
            {
                let frame_size = terminal.size().unwrap_or(ratatui::layout::Size {
                    width: 100,
                    height: 30,
                });
                let frame = ratatui::layout::Rect::new(0, 0, frame_size.width, frame_size.height);
                let inner = selected_pane_inner(frame, &args.cfg, &layout, &app, &snap);
                let want = if snap.live {
                    match (snap.socket.clone(), app.selected_address(&snap), inner) {
                        (Some(socket), Some(address), Some(inner))
                            if !hc::is_pending_address(&address) =>
                        {
                            Some((socket, address, inner))
                        }
                        _ => None,
                    }
                } else {
                    None
                };
                // Reconnect clears attach failure at once
                // (refs #464): snap back live, or a different
                // hc socket, is a new attach world.
                if (snap.live && !attach_prev_live)
                    || snap.socket != attach_prev_socket
                {
                    attach_failed = None;
                    app.attach_unavailable = None;
                }
                attach_prev_live = snap.live;
                attach_prev_socket = snap.socket.clone();
                match want {
                    None => {
                        attach_state = None;
                    }
                    Some((socket, address, inner)) => {
                        let stale = attach_state.as_ref().is_some_and(|(h, _)| {
                            h.address != address || h.socket != socket
                        });
                        if stale {
                            attach_state = None;
                        }
                        if attach_failed
                            .as_ref()
                            .is_some_and(|(a, _, _, _)| a != &address)
                        {
                            attach_failed = None;
                        }
                        match &mut attach_state {
                            Some((handle, grid)) => {
                                handle.resize(inner.width, inner.height);
                                grid.set_size(inner.width, inner.height);
                            }
                            None => {
                                let retry_due = attach_failed.as_ref().is_none_or(
                                    |(_, _, retry_at, _)| {
                                        std::time::Instant::now() >= *retry_at
                                    },
                                );
                                if retry_due {
                                    let handle = attach::spawn(
                                        socket,
                                        address,
                                        inner.width,
                                        inner.height,
                                        attach_tx.clone(),
                                    );
                                    let grid =
                                        attach::VtGrid::new(inner.width, inner.height);
                                    attach_state = Some((handle, grid));
                                }
                            }
                        }
                    }
                }
            }
            // Motion phase (refs #450/#564): recompute
            // active only on dirty frames (status changes
            // arrive via snapshot refresh); a phase step
            // while working/blocked dirties the frame.
            if frame_dirty {
                motion_is_active = motion_active(&snap, &args.cfg);
            }
            let motion_phase_now = if motion_is_active {
                (motion_start.elapsed().as_millis() as u64
                    / MOTION_FRAME.as_millis() as u64)
                    + 1
            } else {
                0
            };
            if motion_phase_now != last_motion_phase {
                last_motion_phase = motion_phase_now;
                frame_dirty = true;
            }
            set_motion_phase(motion_phase_now);
            // Time-based frame changes: hover lift/tooltip/
            // grace, ripple steps, which-key popup.
            {
                let mut deadlines = hover_deadlines(&app, &args.cfg);
                if let Some(due) = which_key_deadline(&app, &args.cfg) {
                    deadlines.push(due);
                }
                if args.cfg.motion {
                    if let Some(due) = overlays.pressed_deadline() {
                        deadlines.push(due);
                    }
                }
                if time_deadline_dirty(
                    &deadlines,
                    last_draw_at,
                    std::time::Instant::now(),
                ) {
                    frame_dirty = true;
                }
            }
            if sharing_poll(&mut app, &snap) {
                frame_dirty = true;
            }
            while let Ok((no_sharing, shares, presence)) =
                share_rx.try_recv()
            {
                share_in_flight = false;
                let before = (
                    app.sharing.no_sharing,
                    app.sharing.shares.clone(),
                    app.sharing.presence.clone(),
                );
                if let Some(v) = no_sharing {
                    app.sharing.no_sharing = v;
                }
                if let Some(v) = shares {
                    app.sharing.shares = v;
                }
                if let Some(v) = presence {
                    app.sharing.presence = v;
                }
                if before
                    != (
                        app.sharing.no_sharing,
                        app.sharing.shares.clone(),
                        app.sharing.presence.clone(),
                    )
                {
                    frame_dirty = true;
                }
            }
            if snap.live
                && !share_in_flight
                && app.sharing.due_poll()
            {
                if let Some(socket) = snap.socket.clone() {
                    app.sharing.mark_poll();
                    share_in_flight = true;
                    let tx = share_tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(sharing_fetch(&socket));
                    });
                }
            }
            // Debug overlay ages/counts stay honest at
            // 4 fps while open, idle otherwise (refs #564).
            if app.debug.open
                && last_draw_at.is_none_or(|t| {
                    t.elapsed() >= Duration::from_millis(250)
                })
            {
                frame_dirty = true;
            }
            if frame_dirty
                && draw_coalesce_skips < 8
                && event::poll(Duration::ZERO).unwrap_or(false)
            {
                draw_coalesce_skips += 1;
            } else if frame_dirty {
            draw_coalesce_skips = 0;
            frame_dirty = false;
            last_draw_at = Some(std::time::Instant::now());
            watcher.refresh_asset_states();
            // Mod images (refs #465) + canvas pixels (refs
            // #513): rasterize/upload before draw,
            // placeholder cells in the frame, deletes for
            // departed nodes after. Demo/snapshot/check
            // never reach here with kitty caps (no probe):
            // braille/glyph fallback, honestly labelled.
            let cell_px = outer_caps
                .cell_px
                .unwrap_or(ratatui_shell::FALLBACK_CELL_PX);
            let canvas_kitty = args
                .cfg
                .paint_graphics
                .canvas_kitty(args.cfg.mod_graphics, outer_caps.kitty)
                && !args.demo;
            let mut frame_images = if outer_caps.kitty
                && !args.demo
                && (args.cfg.mod_graphics || canvas_kitty)
            {
                let dock_root = watcher.asset_root();
                let mut trees: Vec<(&str, &ratatui_shell::UiNode, &std::path::Path)> =
                    Vec::new();
                if layout.mod_shown() {
                    trees.push(("dock", &watcher.node, dock_root.as_path()));
                }
                let overlay_trees = overlays.image_trees();
                for (id, node, root) in &overlay_trees {
                    trees.push((id.as_str(), node, root.as_path()));
                }
                let tint = match color(&args.cfg.palette.foreground) {
                    Color::Rgb(r, g, b) => (r, g, b),
                    _ => (200, 200, 200),
                    };
                    // Hovered/pressed image click region
                    // (refs #573): overlay wins over dock;
                    // pressed/flash cell wins over hover.
                    let pressed_cell = app
                        .pressed_button
                        .as_ref()
                        .map(|(c, _)| *c)
                        .or_else(|| {
                            app.pressed_flash
                                .filter(|(_, until)| {
                                    *until > std::time::Instant::now()
                                })
                                .map(|(c, _)| c)
                        });
                    let region_state = overlays.region_state().or_else(|| {
                        mod_graphics::RegionState::at(
                            &hitboxes,
                            app.pointer,
                            pressed_cell,
                        )
                    });
                    let frame = mod_gfx.prepare(
                        &trees,
                        cell_px,
                        tint,
                        args.cfg.mod_graphics,
                        canvas_kitty,
                        region_state,
                    );
                    pending_uploads.extend(&frame.uploads);
                    frame
                } else {
                    mod_graphics::FrameImages::default()
                };
            // Hover grace expiry (refs #486) before any
            // tooltip image/draw this turn.
            app.expire_hover_grace(std::time::Instant::now());
            // x3 hover tooltip image (refs #486): real
            // pixels only on a kitty terminal with
            // mod_graphics on, unicode icons, enabled
            // target; every other case deletes any live
            // upload and draw uses the glyph fallback.
            {
                let size = terminal.size().unwrap_or(
                    ratatui::layout::Size {
                        width: 100,
                        height: 30,
                    },
                );
                let frame = ratatui::layout::Rect::new(
                    0, 0, size.width, size.height,
                );
                let target = hover_tooltip_target(
                    frame,
                    &args.cfg,
                    &app,
                    &snap,
                    &layout,
                    std::time::Instant::now(),
                    overlays.top_modal().is_some(),
                );
                let want = if args.cfg.mod_graphics
                    && outer_caps.kitty
                    && !args.demo
                    && args.cfg.icons == config::IconSet::Unicode
                {
                    target
                        .as_ref()
                        .filter(|t| t.enabled)
                        .map(|t| {
                            let name =
                                hover_tooltip_icon_name(t.kind);
                            let tint =
                                match chrome_vivid(t.kind, &args.cfg)
                                {
                                    Color::Rgb(r, g, b) => (r, g, b),
                                    _ => (200, 200, 200),
                                };
                            (name, hover_tooltip_svg(name), tint)
                        })
                } else {
                    None
                };
                let (tip_id, tip_bytes) = mod_gfx.prepare_tooltip(
                    want.as_ref()
                        .map(|(n, svg, tint)| (*n, svg.as_str(), *tint)),
                    cell_px,
                );
                frame_images.tooltip = tip_id;
                pending_uploads.extend(&tip_bytes);
            }
            if !pending_uploads.is_empty() {
                let _ = terminal.backend_mut().write_all(&pending_uploads);
                let _ = terminal.backend_mut().flush();
                pending_uploads.clear();
            }
            app.note_tree_focus(&snap);
            let draw_started = std::time::Instant::now();
            terminal
                .draw(|f| {
                    last_wrap = draw(
                        f,
                        &snap,
                        &watcher,
                        &mut hitboxes,
                        last_action.as_deref(),
                        &app,
                        events_label(&snap, feed_state.as_deref()),
                        &args.cfg,
                        selection.as_ref(),
                        &layout,
                        &mut overlays,
                        attach_state.as_ref().map(|(_, g)| g),
                        &frame_images,
                        cell_px,
                    );
                    last_frame = Some(f.buffer_mut().clone());
                })
                .map_err(|e| e.to_string())?;
            app.debug.note_draw(draw_started, draw_started.elapsed());
            // Canvas rects this frame allocated (refs #513):
            // next frame uploads pixels at exactly these.
            mod_gfx.note_canvas_seen(&frame_images);
            // Allocated-rect upload (refs #513/#567): a
            // canvas/inline node recorded its rect this
            // frame with no pixels yet — draw one more
            // frame so prepare uploads at that rect, then
            // idle again (no per-frame redraw, #564).
            if frame_images.pending.get() {
                frame_dirty = true;
            }
            pending_deletes.extend(mod_gfx.take_deletes(&frame_images));
            if !pending_deletes.is_empty() {
                let _ = terminal.backend_mut().write_all(&pending_deletes);
                let _ = terminal.backend_mut().flush();
                pending_deletes.clear();
            }
            // X window capture sync (refs #468), after draw
            // so Rio paints over final cells. CLI trigger
            // starts once, on the first frame.
            if !xwin_cli_tried {
                xwin_cli_tried = true;
                if let Some(xid) = args.x_window {
                    frame_dirty = true;
                    last_action = Some(
                        match (outer_caps.rio_xwindow, app.selected_address(&snap)) {
                            (_, Some(address))
                                if hc::is_pending_address(&address) =>
                            {
                                "x-window: shell still starting \u{2014} capture once it is ready".into()
                            }
                            (true, Some(address)) => xwin.start(xid, address),
                            (false, _) => "x-window: outer terminal did not answer the Rio capture probe — needs Rio with X capture support".into(),
                            (_, None) => "x-window: no pane selected to show the window over".into(),
                        },
                    );
                }
            }
            if xwin.active() || !pending_xwin.is_empty() {
                let size = terminal.size().unwrap_or(ratatui::layout::Size {
                    width: 100,
                    height: 30,
                });
                let frame = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                let rect = selected_pane_inner(frame, &args.cfg, &layout, &app, &snap)
                    .map(xwindow::CellRect::from);
                let modal = app.help.is_some()
                    || app.picker.is_some()
                    || app.menu.is_some()
                    || app.space_rename.is_some()
                    || overlays.top_modal().is_some();
                if let Some(bytes) = xwin.sync(
                    app.selected_address(&snap).as_deref(),
                    rect,
                    modal,
                ) {
                    pending_xwin.extend(bytes);
                }
                if !pending_xwin.is_empty() {
                    let _ = terminal.backend_mut().write_all(&pending_xwin);
                    let _ = terminal.backend_mut().flush();
                    pending_xwin.clear();
                }
            }
            if kept_dirty {
                kept_dirty = false;
                let _ = args
                    .cfg
                    .persist_overlay_windows(&overlays.kept_windows());
            }
            // Remembered folds (refs #497): write dir-space
            // folds when they change; legacy folds stay
            // session-only. Failure is silent here — the
            // fold still holds for the session (--no-config
            // has nowhere to write).
            {
                let folded: Vec<(String, String)> = app
                    .folded_spaces
                    .iter()
                    .filter_map(|id| {
                        id.dir.clone().map(|d| (id.machine.clone(), d))
                    })
                    .collect();
                if folded != last_folded_persisted {
                    let _ = args.cfg.persist_folded_spaces(&folded);
                    last_folded_persisted = folded;
                }
            }
            // Persisted tabs/layouts (refs #497 slice 3):
            // write on change; unavailable slots sync.
            {
                let terminals_before = snap.terminals.len();
                app.sync_unavailable_slots(&mut snap);
                if snap.terminals.len() != terminals_before {
                    frame_dirty = true;
                }
                let tabs = app.layout_tabs(&snap);
                if tabs != last_layout_persisted {
                    let _ = args.cfg.persist_layout_tabs(&tabs);
                    let _ = args.cfg.persist_pinned_tabs(&app.pinned_tabs());
                    last_layout_persisted = tabs;
                }
            }
            } // frame_dirty draw gate (refs #564)
            // Wake for the next mod timer deadline (bounded, so
            // input/clicks/PTY polling are never starved).
            let poll_timeout = (if mod_running {
                watcher.next_timer_in()
            } else {
                None
            })
            .into_iter()
                .chain(overlays.next_timer_in())
                // Coalesced foreground refresh deadline
                // (refs #564).
                .chain(
                    (pending_event_refresh)
                        .then(|| {
                            last_event_refresh.and_then(|last| {
                                (last + EVENT_REFRESH_MIN)
                                    .checked_duration_since(
                                        std::time::Instant::now(),
                                    )
                            })
                        })
                        .flatten(),
                )
                // Attach retry deadline (refs #564).
                .chain(attach_failed.as_ref().and_then(
                    |(_, _, retry_at, _)| {
                        retry_at
                            .checked_duration_since(std::time::Instant::now())
                    },
                ))
                // Host-request deliveries land on mpsc; wake
                // sooner while any are outstanding.
                .chain(which_key_wake_in(
                    &app,
                    &args.cfg,
                    std::time::Instant::now(),
                ))
                .chain(hover_wake_in(
                    &app,
                    &args.cfg,
                    std::time::Instant::now(),
                ))
                .chain(
                    overlays
                        .pressed_deadline()
                        .and_then(|due| {
                            due.checked_duration_since(
                                std::time::Instant::now(),
                            )
                        })
                        .filter(|d| !d.is_zero()),
                )
                .chain(
                    (host_requests.outstanding > 0)
                        .then_some(Duration::from_millis(25)),
                )
                // Attach stream bytes land on mpsc; wake at
                // ~30 fps while attached AND recently active
                // so vim/less echo and cursor moves feel like
                // a normal shell. Idle attached wakes at the
                // 250 ms cap instead (refs #564): unsolicited
                // pane output is at most 250 ms late, then
                // the burst drains at 33 ms again.
                .chain(
                    (attach_state.is_some()
                        && last_activity.elapsed()
                            < Duration::from_secs(1))
                    .then_some(Duration::from_millis(33)),
                )
                // Energy motion (#450): 8 fps wake only
                // while working/blocked; paused otherwise.
                .chain(motion_is_active.then_some(MOTION_FRAME))
                .min()
                .map(|d| d.clamp(Duration::from_millis(5), Duration::from_millis(250)))
                .unwrap_or(Duration::from_millis(250));
            // Queued chrome actions (refs #301) run next
            // iteration through the same dispatch as keys,
            // via a synthetic F13 the key arm recognises.
            let synthetic = !pending_actions.is_empty();
            if synthetic
                || event::poll(poll_timeout).map_err(|e| e.to_string())?
            {
                let ev = if synthetic {
                    Event::Key(crossterm::event::KeyEvent::new(
                        KeyCode::F(13),
                        KeyModifiers::NONE,
                    ))
                } else {
                    event::read().map_err(|e| e.to_string())?
                };
                // Key release is handled by no arm (refs
                // #566): it must not cost a full redraw
                // after every keystroke / stack toggle.
                if !matches!(
                    &ev,
                    Event::Key(k)
                        if k.kind
                            == crossterm::event::KeyEventKind::Release
                ) {
                    frame_dirty = true;
                }
                last_activity = std::time::Instant::now();
                // Any human key / click acknowledges CM⇅
                // and clears the first-run mode hint
                // (refs #525; synthetic F13 does not).
                match &ev {
                    Event::Key(k)
                        if k.kind
                            != crossterm::event::KeyEventKind::Release =>
                    {
                        cm_acknowledge();
                        if !(k.code == KeyCode::F(13)
                            && !pending_actions.is_empty())
                        {
                            app.first_run_hint = false;
                        }
                    }
                    Event::Mouse(m)
                        if matches!(
                            m.kind,
                            crossterm::event::MouseEventKind::Down(_)
                        ) =>
                    {
                        cm_acknowledge();
                        app.first_run_hint = false;
                    }
                    Event::Paste(_) => {
                        app.first_run_hint = false;
                    }
                    _ => {}
                }
                match ev {
                    Event::Key(key)
                        if key.kind != crossterm::event::KeyEventKind::Release =>
                    {
                        // Locked gate: ONLY Ctrl+g is
                        // intercepted (unlocks). Every other
                        // key incl. the prefix goes to the
                        // program — raw bytes when attached
                        // (#287), terminal.keys in fallback,
                        // never typed into the draft.
                        if app.locked {
                            if chord_for_key(&key).as_ref().is_some_and(|c| {
                                config::essential_lock_action(c).is_some()
                            }) {
                                app.locked = false;
                                app.enter_type(&snap);
                                last_action = Some("unlocked \u{b7} TYPE".into());
                                watcher.set_data(herdr_data(&snap, &app, &args));
                            } else if let Some((handle, grid)) = &mut attach_state {
                                grid.reset_scroll();
                                if let Some(bytes) = attach::key_to_bytes(
                                    &key,
                                    grid.application_cursor(),
                                ) {
                                    handle.send(bytes);
                                }
                            } else if let Some(name) = hc_key_name(&key) {
                                // Locked keys really go to the
                                // program via terminal.keys —
                                // reserved-but-undelivered made
                                // a stuck TUI unrecoverable.
                                last_action = Some(dispatch_program_keys(
                                    &snap,
                                    &app,
                                    vec![name],
                                    &send_tx,
                                ));
                            }
                            continue;
                        }
                        // Ask/commands line (refs #526):
                        // while open it owns every key;
                        // nothing leaks to the pane.
                        // Esc dismisses the picker
                        // first, then cancels the line.
                        // Up/Down move picker selection
                        // (wrap), Tab completes, Enter
                        // chips (@) or runs selected (/).
                        if app.ask_line.is_some() {
                            ask_refresh_picker(&mut app, &snap);
                            let picker_open = app
                                .ask_line
                                .as_ref()
                                .is_some_and(|l| {
                                    !l.picker_dismissed
                                        && l.picker_query.is_some()
                                        && !l.picker_cache.is_empty()
                                });
                            let mut close_msg: Option<String> = None;
                            let mut keep_msg: Option<String> = None;
                            match key.code {
                                KeyCode::Esc => {
                                    if picker_open {
                                        if let Some(l) = &mut app.ask_line {
                                            l.picker_dismissed = true;
                                            l.picker_query = None;
                                            l.picker_cache.clear();
                                        }
                                        keep_msg = Some(
                                            "picker closed \u{b7} Esc cancels line".into(),
                                        );
                                    } else {
                                        close_msg = Some(
                                            "ask/commands cancelled \u{b7} nothing sent".into(),
                                        );
                                    }
                                }
                                KeyCode::Enter | KeyCode::Tab
                                    if picker_open =>
                                {
                                    let chip = app.ask_line.as_ref().and_then(|l| {
                                        l.picker_cache.get(l.picker_sel).cloned()
                                    });
                                    let is_command = app
                                        .ask_line
                                        .as_ref()
                                        .is_some_and(|l| l.kind == AskKind::Command);
                                    if let Some(chip) = chip {
                                        if is_command && key.code == KeyCode::Tab {
                                            // Tab completes the
                                            // selected verb; Enter
                                            // then runs it.
                                            let verb = chip
                                                .token
                                                .trim_start_matches('/')
                                                .to_string();
                                            if let Some(l) = &mut app.ask_line {
                                                l.text = format!("{verb} ");
                                                l.cursor =
                                                    l.text.chars().count();
                                                l.picker_query = None;
                                            }
                                            keep_msg =
                                                Some(format!("/{verb}"));
                                        } else if is_command {
                                            // Enter runs the
                                            // selected verb.
                                            let verb = chip
                                                .token
                                                .trim_start_matches('/')
                                                .to_string();
                                            let line = app
                                                .ask_line
                                                .clone()
                                                .unwrap();
                                            app.ask_history
                                                .push(format!("/{verb}"));
                                            let (close, keep, action) =
                                                run_command_verb(
                                                    &mut app,
                                                    &snap,
                                                    &args.cfg,
                                                    &args.cfg.resolve_mod_hotkeys(&watcher.hotkeys).0,
                                                    &line,
                                                    &verb,
                                                );
                                            if let Some(a) = action {
                                                pending_actions
                                                    .push_back(a);
                                            }
                                            close_msg = close;
                                            keep_msg = keep;
                                        } else {
                                            keep_msg = Some(format!(
                                                "chip {}",
                                                chip.identity
                                            ));
                                            if let Some(l) = &mut app.ask_line {
                                                l.replace_at_token(chip);
                                            }
                                        }
                                    }
                                }
                                KeyCode::Tab => {
                                    // Command verb completion;
                                    // ask Tab with no picker
                                    // completes @-less text
                                    // to nothing (hint).
                                    let completed = app.ask_line.as_mut().and_then(|l| {
                                        if l.kind != AskKind::Command {
                                            return None;
                                        }
                                        let cur = l.text.trim().to_string();
                                        let hits: Vec<&str> = ASK_VERBS
                                            .iter()
                                            .map(|(v, _, _)| *v)
                                            .filter(|v| v.starts_with(&cur))
                                            .collect();
                                        if hits.len() == 1 {
                                            l.text = format!("{} ", hits[0]);
                                            l.cursor = l.text.chars().count();
                                            Some(hits[0].to_string())
                                        } else {
                                            None
                                        }
                                    });
                                    keep_msg = Some(match completed {
                                        Some(v) => format!("/{v}"),
                                        None => {
                                            "commands: handover helper split name help".into()
                                        }
                                    });
                                }
                                KeyCode::Down if picker_open => {
                                    if let Some(l) = &mut app.ask_line {
                                        let n = l.picker_cache.len();
                                        if n > 0 {
                                            l.picker_sel =
                                                (l.picker_sel + 1) % n;
                                        }
                                    }
                                }
                                KeyCode::Up if picker_open => {
                                    if let Some(l) = &mut app.ask_line {
                                        let n = l.picker_cache.len();
                                        if n > 0 {
                                            l.picker_sel =
                                                (l.picker_sel + n - 1) % n;
                                        }
                                    }
                                }
                                KeyCode::Up | KeyCode::Down => {
                                    let up = key.code == KeyCode::Up;
                                    if let Some(l) = &mut app.ask_line {
                                        let hist: Vec<String> = app
                                            .ask_history
                                            .iter()
                                            .filter(|h| {
                                                h.starts_with(l.kind.sigil())
                                            })
                                            .cloned()
                                            .collect();
                                        if !hist.is_empty() {
                                            let idx = match l.history_idx {
                                                None if up => {
                                                    l.history_draft =
                                                        l.text.clone();
                                                    hist.len() - 1
                                                }
                                                None => hist.len(),
                                                Some(i) if up => {
                                                    i.saturating_sub(1)
                                                }
                                                Some(i) => i + 1,
                                            };
                                            if idx >= hist.len() {
                                                l.history_idx = None;
                                                l.text =
                                                    l.history_draft.clone();
                                            } else {
                                                l.history_idx = Some(idx);
                                                l.text = hist[idx]
                                                    [l.kind.sigil().len_utf8()..]
                                                    .to_string();
                                            }
                                            l.cursor =
                                                l.text.chars().count();
                                            l.picker_dismissed = false;
                                            l.picker_query = None;
                                        }
                                    }
                                }
                                KeyCode::Enter => {
                                    let line =
                                        app.ask_line.clone().unwrap();
                                    let full = format!(
                                        "{}{}",
                                        line.kind.sigil(),
                                        line.text.trim()
                                    );
                                    match line.kind {
                                        AskKind::Ask => {
                                            // Validate every @.
                                            let mut resolved: Vec<AskChip> =
                                                Vec::new();
                                            let mut err: Option<String> =
                                                None;
                                            for token in
                                                ask_at_tokens(&line.text)
                                            {
                                                if let Some(chip) = line
                                                    .chips
                                                    .iter()
                                                    .find(|c| {
                                                        c.token == token
                                                    })
                                                {
                                                    resolved
                                                        .push(chip.clone());
                                                } else {
                                                    match ask_resolve_token(
                                                        &app, &snap, &token,
                                                    ) {
                                                        Ok(chip) => {
                                                            resolved.push(chip)
                                                        }
                                                        Err(e) => {
                                                            err = Some(e);
                                                            break;
                                                        }
                                                    }
                                                }
                                            }
                                            let target = resolved
                                                .iter()
                                                .find(|c| {
                                                    c.kind
                                                        == AskChipKind::Agent
                                                })
                                                .and_then(|c| {
                                                    c.target.clone()
                                                })
                                                .or_else(|| {
                                                    ask_master(&app, &snap)
                                                        .map(|t| {
                                                            t.address.clone()
                                                        })
                                                });
                                            if let Some(e) = err {
                                                keep_msg = Some(e);
                                            } else if line
                                                .text
                                                .trim()
                                                .is_empty()
                                            {
                                                keep_msg = Some(
                                                    "ask: type a question \u{b7} @ picks agent/file".into(),
                                                );
                                            } else if target.is_none() {
                                                keep_msg = Some(
                                                    "ask: no agent in this space \u{b7} nothing sent (@ picks one)".into(),
                                                );
                                            } else {
                                                let address =
                                                    target.unwrap();
                                                let space_label = app
                                                    .shown_space(&snap)
                                                    .map(|id| id.label())
                                                    .unwrap_or_else(|| {
                                                        "main".into()
                                                    });
                                                // Origin → target
                                                // identity (refs
                                                // #551) in the
                                                // delivered text
                                                // and the toast.
                                                let source_entry =
                                                    ask_source(&line, &snap);
                                                let target_entry = snap
                                                    .terminals
                                                    .iter()
                                                    .find(|t| {
                                                        t.address == address
                                                    });
                                                let msg_text =
                                                    ask_delivered_text(
                                                        &snap,
                                                        source_entry,
                                                        &space_label,
                                                        line.text.trim(),
                                                    );
                                                let sent_toast =
                                                    ask_sent_toast(
                                                        source_entry,
                                                        target_entry,
                                                        &address,
                                                    );
                                                let route_label = sent_toast
                                                    .strip_prefix("ask sent ")
                                                    .unwrap_or(&sent_toast)
                                                    .to_string();
                                                app.ask_history.push(full);
                                                for chip in &resolved {
                                                    app.ask_recent.retain(
                                                        |r| r != &chip.token,
                                                    );
                                                    app.ask_recent.insert(
                                                        0,
                                                        chip.token.clone(),
                                                    );
                                                }
                                                app.ask_recent.truncate(24);
                                                if snap.live {
                                                    if let Some(socket) =
                                                        snap.socket.clone()
                                                    {
                                                        let tx =
                                                            send_tx.clone();
                                                        let addr =
                                                            address.clone();
                                                        std::thread::spawn(
                                                            move || {
                                                                let m = match hc::send_line(&socket, &addr, &msg_text) {
                                                                    Ok(()) => sent_toast,
                                                                    Err(e) => format!("ask failed: {e}"),
                                                                };
                                                                let _ = tx.send(m);
                                                            },
                                                        );
                                                        close_msg = Some(
                                                            format!(
                                                                "ask sending {route_label}\u{2026}"
                                                            ),
                                                        );
                                                    } else {
                                                        keep_msg = Some(
                                                            "ask: no hc socket \u{b7} nothing sent".into(),
                                                        );
                                                    }
                                                } else {
                                                    if let Some(idx) = snap
                                                        .terminals
                                                        .iter()
                                                        .position(|t| {
                                                            t.address
                                                                == address
                                                        })
                                                    {
                                                        demo_echo(
                                                            &mut snap,
                                                            idx,
                                                            &msg_text,
                                                        );
                                                    }
                                                    close_msg = Some(format!(
                                                        "ask echoed {route_label} (demo, not sent)"
                                                    ));
                                                }
                                            }
                                        }
                                        AskKind::Command => {
                                            let verb = line
                                                .text
                                                .trim()
                                                .split_whitespace()
                                                .next()
                                                .unwrap_or("")
                                                .to_lowercase();
                                            if ASK_VERBS
                                                .iter()
                                                .any(|(v, _, _)| *v == verb)
                                            {
                                                app.ask_history.push(full);
                                            }
                                            let (close, keep, action) =
                                                run_command_verb(
                                                    &mut app,
                                                    &snap,
                                                    &args.cfg,
                                                    &args.cfg.resolve_mod_hotkeys(&watcher.hotkeys).0,
                                                    &line,
                                                    &verb,
                                                );
                                            if let Some(a) = action {
                                                pending_actions.push_back(a);
                                            }
                                            close_msg = close;
                                            keep_msg = keep;
                                        }
                                    }
                                }
                                KeyCode::Backspace => {
                                    if let Some(l) = &mut app.ask_line {
                                        l.backspace();
                                    }
                                }
                                KeyCode::Delete => {
                                    if let Some(l) = &mut app.ask_line {
                                        l.delete();
                                    }
                                }
                                KeyCode::Left => {
                                    if let Some(l) = &mut app.ask_line {
                                        l.cursor = l.cursor.saturating_sub(1);
                                        l.picker_query = None;
                                    }
                                }
                                KeyCode::Right => {
                                    if let Some(l) = &mut app.ask_line {
                                        l.cursor = (l.cursor + 1).min(
                                            l.text.chars().count(),
                                        );
                                        l.picker_query = None;
                                    }
                                }
                                KeyCode::Home => {
                                    if let Some(l) = &mut app.ask_line {
                                        l.cursor = 0;
                                    }
                                }
                                KeyCode::End => {
                                    if let Some(l) = &mut app.ask_line {
                                        l.cursor =
                                            l.text.chars().count();
                                    }
                                }
                                KeyCode::Char('u')
                                    if key.modifiers.contains(
                                        KeyModifiers::CONTROL,
                                    ) =>
                                {
                                    if let Some(l) = &mut app.ask_line {
                                        l.text.clear();
                                        l.cursor = 0;
                                        l.chips.clear();
                                        l.picker_query = None;
                                    }
                                }
                                KeyCode::Char('w')
                                    if key.modifiers.contains(
                                        KeyModifiers::CONTROL,
                                    ) =>
                                {
                                    if let Some(l) = &mut app.ask_line {
                                        while l.cursor > 0 {
                                            let prev = l
                                                .text
                                                .chars()
                                                .nth(l.cursor - 1)
                                                .unwrap_or(' ');
                                            l.backspace();
                                            if prev.is_whitespace() {
                                                break;
                                            }
                                        }
                                    }
                                }
                                KeyCode::Char('a')
                                    if key.modifiers.contains(
                                        KeyModifiers::CONTROL,
                                    ) =>
                                {
                                    if let Some(l) = &mut app.ask_line {
                                        l.cursor = 0;
                                    }
                                }
                                KeyCode::Char('e')
                                    if key.modifiers.contains(
                                        KeyModifiers::CONTROL,
                                    ) =>
                                {
                                    if let Some(l) = &mut app.ask_line {
                                        l.cursor =
                                            l.text.chars().count();
                                    }
                                }
                                KeyCode::Char(c)
                                    if !key.modifiers.intersects(
                                        KeyModifiers::CONTROL
                                            | KeyModifiers::ALT
                                            | KeyModifiers::SUPER
                                            | KeyModifiers::META,
                                    ) =>
                                {
                                    if let Some(l) = &mut app.ask_line {
                                        l.insert(c);
                                    }
                                }
                                _ => {}
                            }
                            if let Some(msg) = close_msg {
                                ask_close_return(&mut app, &snap);
                                last_action = Some(msg);
                            } else if let Some(msg) = keep_msg {
                                last_action = Some(msg);
                            }
                            ask_refresh_picker(&mut app, &snap);
                            watcher.set_data(herdr_data(&snap, &app, &args));
                            continue;
                        }
                        // Inline space rename (refs #459):
                        // while editing, plain typing edits
                        // the sidebar name and never reaches
                        // the pane/mod. Enter commits (labels
                        // written), Esc keeps the old name.
                        // Locked above still wins; help/
                        // picker/menu/modal cannot open
                        // mid-edit because their keys are
                        // captured here first.
                        if app.space_rename.is_some() {
                            let mut commit = false;
                            let mut cancel = false;
                            if let Some(r) = &mut app.space_rename {
                                match key.code {
                                    KeyCode::Enter => commit = true,
                                    KeyCode::Esc => cancel = true,
                                    KeyCode::Backspace => {
                                        if r.selected_all {
                                            r.text.clear();
                                            r.cursor = 0;
                                            r.selected_all = false;
                                        } else if r.cursor > 0 {
                                            let mut chars: Vec<char> =
                                                r.text.chars().collect();
                                            chars.remove(r.cursor - 1);
                                            r.cursor -= 1;
                                            r.text = chars.into_iter().collect();
                                        }
                                    }
                                    KeyCode::Delete => {
                                        if r.selected_all {
                                            r.text.clear();
                                            r.cursor = 0;
                                            r.selected_all = false;
                                        } else {
                                            let mut chars: Vec<char> =
                                                r.text.chars().collect();
                                            if r.cursor < chars.len() {
                                                chars.remove(r.cursor);
                                                r.text =
                                                    chars.into_iter().collect();
                                            }
                                        }
                                    }
                                    KeyCode::Left => {
                                        r.selected_all = false;
                                        r.cursor = r.cursor.saturating_sub(1);
                                    }
                                    KeyCode::Right => {
                                        r.selected_all = false;
                                        r.cursor = (r.cursor + 1)
                                            .min(r.text.chars().count());
                                    }
                                    KeyCode::Home => {
                                        r.selected_all = false;
                                        r.cursor = 0;
                                    }
                                    KeyCode::End => {
                                        r.selected_all = false;
                                        r.cursor = r.text.chars().count();
                                    }
                                    KeyCode::Char(c)
                                        if !key.modifiers.intersects(
                                            KeyModifiers::CONTROL
                                                | KeyModifiers::ALT
                                                | KeyModifiers::SUPER
                                                | KeyModifiers::META,
                                        ) && !c.is_control() =>
                                    {
                                        if r.selected_all {
                                            r.text.clear();
                                            r.cursor = 0;
                                            r.selected_all = false;
                                        }
                                        if r.text.chars().count() < 64 {
                                            let mut chars: Vec<char> =
                                                r.text.chars().collect();
                                            chars.insert(r.cursor, c);
                                            r.cursor += 1;
                                            r.text = chars.into_iter().collect();
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            if cancel {
                                let cancelled = app.space_rename.take();
                                last_action = Some(match cancelled {
                                    Some(r)
                                        if r.target
                                            == RenameTarget::FlagLayout =>
                                    {
                                        "flag layout cancelled \u{2014} nothing flagged"
                                            .into()
                                    }
                                    other => {
                                        let kept = other
                                            .map(|r| match &r.target {
                                                RenameTarget::Space(id) => {
                                                    id.label()
                                                }
                                                RenameTarget::Pane(a) => {
                                                    a.clone()
                                                }
                                                RenameTarget::Tab(i) => {
                                                    format!("tab {}", i + 1)
                                                }
                                                RenameTarget::FlagLayout => {
                                                    String::new()
                                                }
                                            })
                                            .unwrap_or_default();
                                        format!("space name kept: {kept}")
                                    }
                                });
                                app.restore_rename_return(&snap);
                            } else if commit {
                                let was_live = snap.live;
                                last_action =
                                    commit_rename(&mut app, &mut snap, &args.cfg);
                                if was_live {
                                    refresh_all!();
                                }
                                app.restore_rename_return(&snap);
                            }
                            watcher.set_data(herdr_data(&snap, &app, &args));
                            continue;
                        }
                        // Sharing dialog modal (refs #472).
                        if app.sharing.dialog.is_some() {
                            match key.code {
                                KeyCode::Esc => {
                                    app.sharing.dialog = None;
                                    last_action = Some("share dialog closed".into());
                                }
                                KeyCode::Enter => match app.sharing.dialog.clone() {
                                    Some(sharing::Dialog::Create { .. }) => {
                                        last_action = Some(sharing_create(&mut app, &snap));
                                    }
                                    Some(sharing::Dialog::Join { invite, .. }) => {
                                        match sharing::parse_invite(&invite)
                                            .and_then(|inv| sharing::GuestSession::join(&inv))
                                        {
                                            Ok(guest) => {
                                                last_action = Some(format!(
                                                    "joined {} \u{b7} {} \u{b7} Esc leave",
                                                    guest.terminal, guest.mode
                                                ));
                                                app.sharing.guest = Some(guest);
                                                app.sharing.dialog = None;
                                            }
                                            Err(e) => {
                                                if let Some(sharing::Dialog::Join {
                                                    error, ..
                                                }) = &mut app.sharing.dialog
                                                {
                                                    *error = Some(e.clone());
                                                }
                                                last_action =
                                                    Some(format!("join failed: {e}"));
                                            }
                                        }
                                    }
                                    _ => {}
                                },
                                KeyCode::Down | KeyCode::Tab => match &mut app.sharing.dialog {
                                    Some(sharing::Dialog::Create { field, .. }) => {
                                        *field = (*field + 1).min(4)
                                    }
                                    Some(sharing::Dialog::List { sel, .. }) => {
                                        *sel = (*sel + 1)
                                            .min(app.sharing.shares.len().saturating_sub(1))
                                    }
                                    Some(sharing::Dialog::Created { scroll, .. }) => {
                                        *scroll = scroll.saturating_add(1)
                                    }
                                    _ => {}
                                },
                                KeyCode::Up | KeyCode::BackTab => match &mut app.sharing.dialog {
                                    Some(sharing::Dialog::Create { field, .. }) => {
                                        *field = field.saturating_sub(1)
                                    }
                                    Some(sharing::Dialog::List { sel, .. }) => {
                                        *sel = sel.saturating_sub(1)
                                    }
                                    Some(sharing::Dialog::Created { scroll, .. }) => {
                                        *scroll = scroll.saturating_sub(1)
                                    }
                                    _ => {}
                                },
                                KeyCode::Left | KeyCode::Right => {
                                    let dir = if key.code == KeyCode::Right { 1i64 } else { -1 };
                                    if let Some(sharing::Dialog::Create {
                                        mode, ttl_secs, lan, field, ..
                                    }) = &mut app.sharing.dialog
                                    {
                                        match field {
                                            1 => {
                                                *mode = if *mode == "view" {
                                                    "pointer".into()
                                                } else {
                                                    "view".into()
                                                }
                                            }
                                            2 => {
                                                let opts = [900u64, 3600, 28800];
                                                let at = opts.iter()
                                                    .position(|o| o == ttl_secs)
                                                    .unwrap_or(1) as i64;
                                                *ttl_secs =
                                                    opts[(at + dir).clamp(0, 2) as usize];
                                            }
                                            3 => *lan = !*lan,
                                            _ => {}
                                        }
                                    }
                                }
                                KeyCode::Backspace => match &mut app.sharing.dialog {
                                    Some(sharing::Dialog::Create { label, field: 4, .. }) => {
                                        label.pop();
                                    }
                                    Some(sharing::Dialog::Join { invite, .. }) => {
                                        invite.pop();
                                    }
                                    _ => {}
                                },
                                KeyCode::Char(c)
                                    if !key.modifiers.contains(KeyModifiers::CONTROL) =>
                                {
                                    match app.sharing.dialog.clone() {
                                        Some(sharing::Dialog::Created { invite, .. })
                                            if c == 'c' =>
                                        {
                                            let backend = terminal.backend_mut();
                                            let _ = backend
                                                .write_all(osc52_copy(&invite).as_bytes());
                                            let _ = backend.flush();
                                            last_action = Some(
                                                "invite copied (OSC 52) \u{2014} secret, send privately"
                                                    .into(),
                                            );
                                        }
                                        Some(sharing::Dialog::Created { .. })
                                            if c == 'j' || c == 'k' =>
                                        {
                                            if let Some(sharing::Dialog::Created {
                                                scroll, ..
                                            }) = &mut app.sharing.dialog
                                            {
                                                *scroll = if c == 'j' {
                                                    scroll.saturating_add(1)
                                                } else {
                                                    scroll.saturating_sub(1)
                                                };
                                            }
                                        }
                                        Some(sharing::Dialog::List { sel, .. }) => match c {
                                            'j' => {
                                                if let Some(sharing::Dialog::List {
                                                    sel, ..
                                                }) = &mut app.sharing.dialog
                                                {
                                                    *sel = (*sel + 1).min(
                                                        app.sharing.shares.len()
                                                            .saturating_sub(1),
                                                    );
                                                }
                                            }
                                            'k' => {
                                                if let Some(sharing::Dialog::List {
                                                    sel, ..
                                                }) = &mut app.sharing.dialog
                                                {
                                                    *sel = sel.saturating_sub(1);
                                                }
                                            }
                                            'p' => {
                                                app.sharing.host_pointer =
                                                    !app.sharing.host_pointer;
                                                if !app.sharing.host_pointer {
                                                    if let Some(share) =
                                                        app.sharing.shares.first().cloned()
                                                    {
                                                        let _ = sharing_rpc(
                                                            &snap,
                                                            "share.pointer",
                                                            serde_json::json!({"share": share.id, "kind": "clear"}),
                                                        );
                                                    }
                                                }
                                                last_action = Some(format!(
                                                    "host pointer {}",
                                                    if app.sharing.host_pointer {
                                                        "on \u{2014} guests see your pointer"
                                                    } else {
                                                        "off"
                                                    }
                                                ));
                                            }
                                            'x' | 'e' => {
                                                if let Some(share) =
                                                    app.sharing.shares.get(sel).cloned()
                                                {
                                                    let (method, params, done) = if c == 'x' {
                                                        (
                                                            "share.revoke",
                                                            serde_json::json!({"id": share.id}),
                                                            "revoked \u{2014} guests cut",
                                                        )
                                                    } else {
                                                        (
                                                            "share.extend",
                                                            serde_json::json!({"id": share.id, "by_seconds": 3600}),
                                                            "extended 1h",
                                                        )
                                                    };
                                                    last_action = Some(
                                                        match sharing_rpc_checked(&snap, method, params)
                                                        {
                                                            Ok(_) => done.into(),
                                                            Err(e) => e,
                                                        },
                                                    );
                                                }
                                            }
                                            _ => {}
                                        },
                                        Some(sharing::Dialog::Create { field: 4, .. }) => {
                                            if let Some(sharing::Dialog::Create {
                                                label, ..
                                            }) = &mut app.sharing.dialog
                                            {
                                                if label.chars().count() < 24 {
                                                    label.push(c);
                                                }
                                            }
                                        }
                                        Some(sharing::Dialog::Create { .. }) => {
                                            if let Some(sharing::Dialog::Create {
                                                field, ..
                                            }) = &mut app.sharing.dialog
                                            {
                                                match c {
                                                    'j' => *field = (*field + 1).min(4),
                                                    'k' => *field = field.saturating_sub(1),
                                                    'h' | 'l' => {}
                                                    _ => {}
                                                }
                                            }
                                        }
                                        Some(sharing::Dialog::Join { .. }) => {
                                            if let Some(sharing::Dialog::Join {
                                                invite, ..
                                            }) = &mut app.sharing.dialog
                                            {
                                                if invite.len() < 512 {
                                                    invite.push(c);
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                _ => {}
                            }
                            continue;
                        }
                        // Guest view (refs #472): Esc leaves;
                        // typing goes nowhere, said honestly.
                        if app.sharing.guest.is_some()
                            && !key.modifiers.intersects(
                                KeyModifiers::CONTROL | KeyModifiers::ALT,
                            )
                        {
                            match key.code {
                                KeyCode::Esc => {
                                    if let Some(guest) = &mut app.sharing.guest {
                                        guest.pointer("clear", 0, 0, None, None);
                                    }
                                    app.sharing.guest = None;
                                    last_action = Some("left shared pane".into());
                                }
                                KeyCode::Char(_) | KeyCode::Enter | KeyCode::Backspace => {
                                    last_action = Some(
                                        "guest view is read-only \u{2014} typing is not sent to the host"
                                            .into(),
                                    );
                                }
                                _ => {}
                            }
                            continue;
                        }
                        if app.drag_pane.is_some() && key.code == KeyCode::Esc {
                            app.drag_pane = None;
                            app.drag_ghost = None;
                            app.enter_command(&snap);
                                    last_action = Some("drag cancelled".into());
                            continue;
                        }
                        // Pane picker modal (refs #497 slice 4).
                        if app.pane_picker.is_some() {
                            let rows = app.pane_picker_rows(&snap).len();
                            match key.code {
                                KeyCode::Esc | KeyCode::Char('q') => {
                                    app.pane_picker = None;
                                    last_action = Some("picker cancelled".into());
                                }
                                KeyCode::Down | KeyCode::Char('j') => {
                                    if let Some((_, sel)) = &mut app.pane_picker {
                                        *sel = (*sel + 1).min(rows.saturating_sub(1));
                                    }
                                }
                                KeyCode::Up | KeyCode::Char('k') => {
                                    if let Some((_, sel)) = &mut app.pane_picker {
                                        *sel = sel.saturating_sub(1);
                                    }
                                }
                                KeyCode::Enter => {
                                    let sel = app.pane_picker.map(|(_, s)| s).unwrap_or(0);
                                    last_action = Some(app.activate_pane_picker(&snap, sel));
                                    if app.picker_new_pane {
                                        app.picker_new_pane = false;
                                        pending_actions.push_back(config::Action::NewTerminal);
                                    }
                                    refresh_split_output(&mut snap, &app);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                _ => {}
                            }
                            continue;
                        }
                        // Trust prompt modal (refs #582):
                        // y allows + remembers, n/Esc/Enter
                        // denies (safe default). Nothing else
                        // reaches the panes while it is up.
                        if app.trust_prompt.is_some() {
                            match key.code {
                                KeyCode::Char('y') | KeyCode::Char('Y') => {
                                    trust_decide!(true);
                                }
                                KeyCode::Esc
                                | KeyCode::Enter
                                | KeyCode::Char('n')
                                | KeyCode::Char('N')
                                | KeyCode::Char('q') => {
                                    trust_decide!(false);
                                }
                                _ => {}
                            }
                            continue;
                        }
                        // Close warning modal (refs #497):
                        // Cancel default, y confirms.
                        if app.close_warn.is_some() {
                            match key.code {
                                KeyCode::Char('y') => {
                                    let (idx, dies, survives) = app.close_warn.take().unwrap();
                                    for a in &dies {
                                        if snap.live {
                                            let _ = hc::kill_terminal(args.cfg.hc_path.as_deref(), args.cfg.core.as_deref(), args.cfg.socket.as_deref(), args.cfg.session.as_deref(), a);
                                        }
                                    }
                                    app.active_tab = idx.min(app.tabs.len().saturating_sub(1));
                                    let _ = app.close_tab(&snap);
                                    refresh_all!();
                                    app.land_command(&snap);
                                    last_action = Some(format!("tab closed, {} killed, {} survive", dies.len(), survives.len()));
                                }
                                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('n') | KeyCode::Char('q') => {
                                    app.close_warn = None;
                                    app.enter_command(&snap);
                                    last_action = Some("close cancelled".into());
                                }
                                _ => {}
                            }
                            continue;
                        }
                        // Name picker is modal (refs #497):
                        // arrows/j/k move, Enter renames that
                        // label only, Esc cancels; typing is
                        // never stolen beyond the modal.
                        if app.name_picker.is_some() {
                            match key.code {
                                KeyCode::Esc | KeyCode::Char('q') => {
                                    app.name_picker = None;
                                    app.rename_return = None;
                                    app.mode_before_prefix = None;
                                    app.enter_command(&snap);
                                    last_action =
                                        Some("name picker closed".into());
                                }
                                KeyCode::Down | KeyCode::Char('j') => {
                                    if let Some(sel) = &mut app.name_picker {
                                        *sel = (*sel + 1).min(2);
                                    }
                                }
                                KeyCode::Up | KeyCode::Char('k') => {
                                    if let Some(sel) = &mut app.name_picker {
                                        *sel = sel.saturating_sub(1);
                                    }
                                }
                                KeyCode::Enter => {
                                    let sel = app.name_picker.take().unwrap_or(0);
                                    last_action = Some(
                                        app.activate_name_picker(&snap, sel),
                                    );
                                }
                                _ => {}
                            }
                            continue;
                        }
                        // ≡ menu is modal (refs #301): j/k
                        // move, Enter runs the row's action
                        // (queued like a chrome click), Esc/q
                        // closes; nothing reaches the panes.
                        if app.menu.is_some() {
                            let items =
                                menu_items(&args.cfg, &app, &snap, &layout);
                            match key.code {
                                KeyCode::Esc | KeyCode::Char('q') => {
                                    app.menu = None;
                                    last_action =
                                        Some("menu closed".into());
                                }
                                KeyCode::Down | KeyCode::Char('j') => {
                                    if let Some(sel) = &mut app.menu {
                                        *sel = (*sel + 1)
                                            .min(items.len().saturating_sub(1));
                                    }
                                }
                                KeyCode::Up | KeyCode::Char('k') => {
                                    if let Some(sel) = &mut app.menu {
                                        *sel = sel.saturating_sub(1);
                                    }
                                }
                                KeyCode::Enter => {
                                    let sel = app.menu.take().unwrap_or(0);
                                    if let Some((label, hint, kind, enabled)) =
                                        items.get(sel).cloned()
                                    {
                                        if enabled {
                                            chrome_execute!(kind);
                                        } else {
                                            last_action = Some(format!(
                                                "{label}: {hint}"
                                            ));
                                        }
                                    }
                                }
                                _ => {}
                            }
                            continue;
                        }
                        // Mod picker is modal (#175): Esc
                        // cancels, Enter switches, arrows move,
                        // printable chars filter (j/k move only
                        // while the filter is empty, so typing
                        // "clock" still works), Backspace edits
                        // the filter, Shift+S sets the default.
                        // Ctrl+C falls through to copy handling.
                        if app.picker.is_some() {
                            let ctrl_c = key.code == KeyCode::Char('c')
                                && key.modifiers.contains(KeyModifiers::CONTROL);
                            if !ctrl_c {
                                let frame_h = last_frame
                                    .as_ref()
                                    .map_or(30, |b| b.area.height);
                                let mut choose: Option<config::ModInfo> = None;
                                let mut choose_none = false;
                                if let Some(picker) = &mut app.picker {
                                    let visible = picker_visible_rows(
                                        frame_h,
                                        picker.rows().len(),
                                    );
                                    match key.code {
                                        KeyCode::Esc => {
                                            app.picker = None;
                                            last_action = Some(
                                                "mod picker cancelled".into(),
                                            );
                                        }
                                        KeyCode::Enter => {
                                            if picker.selected_is_none() {
                                                choose_none = true;
                                            } else {
                                                choose = picker
                                                    .selected_entry()
                                                    .cloned();
                                            }
                                        }
                                        KeyCode::Down => {
                                            picker.move_sel(1);
                                        }
                                        KeyCode::Up => {
                                            picker.move_sel(-1);
                                        }
                                        KeyCode::PageDown => {
                                            picker.move_sel(10);
                                        }
                                        KeyCode::PageUp => {
                                            picker.move_sel(-10);
                                        }
                                        KeyCode::Backspace => {
                                            picker.pop_filter();
                                        }
                                        KeyCode::Char('S')
                                            if key.modifiers.contains(
                                                KeyModifiers::SHIFT,
                                            ) =>
                                        {
                                            if picker.selected_is_none() {
                                                match args.cfg.persist_no_default_mod() {
                                                    Ok(path) => {
                                                        picker.notice = Some(format!(
                                                            "default mod cleared (saved to {})",
                                                            path.display()
                                                        ));
                                                        picker.error = None;
                                                    }
                                                    Err(e) => {
                                                        picker.error = Some(format!(
                                                            "clear default failed: {e}"
                                                        ));
                                                        picker.notice = None;
                                                    }
                                                }
                                            } else if let Some(entry) =
                                                picker.selected_entry().cloned()
                                            {
                                                match args
                                                    .cfg
                                                    .persist_default_mod(
                                                        &entry.name,
                                                    )
                                                {
                                                    Ok(path) => {
                                                        picker.notice = Some(format!(
                                                            "default mod: {} (saved to {})",
                                                            entry.name,
                                                            path.display()
                                                        ));
                                                        picker.error = None;
                                                    }
                                                    Err(e) => {
                                                        picker.error = Some(format!(
                                                            "set default failed: {e}"
                                                        ));
                                                        picker.notice = None;
                                                    }
                                                }
                                            }
                                        }
                                        KeyCode::Char('j')
                                            if picker.filter.is_empty()
                                                && key.modifiers.is_empty() =>
                                        {
                                            picker.move_sel(1);
                                        }
                                        KeyCode::Char('k')
                                            if picker.filter.is_empty()
                                                && key.modifiers.is_empty() =>
                                        {
                                            picker.move_sel(-1);
                                        }
                                        KeyCode::Char(c)
                                            if !key.modifiers.contains(
                                                KeyModifiers::CONTROL,
                                            ) && !key.modifiers.contains(
                                                KeyModifiers::ALT,
                                            ) =>
                                        {
                                            picker.push_filter(c);
                                        }
                                        _ => {}
                                    }
                                    if let Some(picker) = &mut app.picker {
                                        picker.ensure_visible(visible);
                                    }
                                }
                                if choose_none {
                                    turn_off_all!();
                                } else if let Some(entry) = choose {
                                    picker_choose!(entry);
                                }
                                continue;
                            }
                        }
                        // Help overlay is modal (#152): Esc/q
                        // (or prefix+? again) closes it without
                        // quitting or typing into the pane, j/k
                        // scrolls, every other key is swallowed.
                        // Ctrl+C falls through to selection-copy
                        // handling (#151: it does not quit).
                        if app.help.is_some() {
                            // Exact modifiers: Alt+j must not
                            // scroll like plain j, Ctrl+q must
                            // not close like plain q.
                            let ctrl_c = key.code == KeyCode::Char('c')
                                && key.modifiers == KeyModifiers::CONTROL;
                            if key.modifiers.intersects(
                                KeyModifiers::ALT | KeyModifiers::SUPER | KeyModifiers::META,
                            ) || (key.modifiers.contains(KeyModifiers::CONTROL) && !ctrl_c)
                            {
                                continue;
                            }
                            if !ctrl_c {
                                let line_count =
                                    app.help.as_ref().map_or(0, |l| l.len());
                                let frame_h = last_frame
                                    .as_ref()
                                    .map_or(30, |b| b.area.height);
                                let inner_h = ((line_count + 2) as u16)
                                    .min(frame_h.saturating_sub(2))
                                    .saturating_sub(2)
                                    as usize;
                                let max_scroll = line_count
                                    .saturating_sub(inner_h)
                                    as u16;
                                if app.prefix_pending {
                                    app.prefix_pending = false;
                                    app.prefix_since = None;
                                    if key.code == KeyCode::Char('?') {
                                        app.help = None;
                                        app.enter_command(&snap);
                                        app.mode_before_prefix = None;
                                        last_action =
                                            Some("help closed".into());
                                    }
                                } else if chord_for_key(&key).as_ref()
                                    == Some(&args.cfg.prefix)
                                {
                                    if app.mode_before_prefix.is_none() {
                                        app.mode_before_prefix =
                                            Some(app.mode(&snap));
                                    }
                                    app.enter_command(&snap);
                                    app.prefix_pending = true;
                                    app.prefix_since = Some(std::time::Instant::now());
                                } else {
                                    match key.code {
                                        KeyCode::Esc
                                        | KeyCode::Enter
                                        | KeyCode::Char('q') => {
                                            app.help = None;
                                            app.enter_command(&snap);
                                            app.mode_before_prefix = None;
                                            last_action =
                                                Some("help closed".into());
                                        }
                                        KeyCode::Char('j')
                                        | KeyCode::Down => {
                                            app.help_scroll = app
                                                .help_scroll
                                                .saturating_add(1)
                                                .min(max_scroll);
                                        }
                                        KeyCode::Char('k')
                                        | KeyCode::Up => {
                                            app.help_scroll = app
                                                .help_scroll
                                                .saturating_sub(1);
                                        }
                                        KeyCode::PageDown
                                        | KeyCode::Char(' ') => {
                                            app.help_scroll = app
                                                .help_scroll
                                                .saturating_add(10)
                                                .min(max_scroll);
                                        }
                                        KeyCode::PageUp => {
                                            app.help_scroll = app
                                                .help_scroll
                                                .saturating_sub(10);
                                        }
                                        _ => {}
                                    }
                                }
                                continue;
                            }
                        }
                        // DBG overlay is modal while open
                        // (refs #470): keys are captured so
                        // nothing reaches the pane program;
                        // Esc closes, the prefix entry +
                        // the toggle chord (remap honoured)
                        // closes, every other key is
                        // swallowed. Closed = zero capture,
                        // plain typing never stolen.
                        if app.debug.open
                            && !(key.code == KeyCode::F(13)
                                && !pending_actions.is_empty())
                        {
                            if app.prefix_pending {
                                app.prefix_pending = false;
                                app.prefix_since = None;
                                if let Some(mut chord) = chord_for_key(&key) {
                                    chord.prefix = true;
                                    let (mod_bindings, _) =
                                        if layout.mod_dock == ModDock::Hidden {
                                            (std::collections::BTreeMap::new(), Vec::new())
                                        } else {
                                            args.cfg.resolve_mod_hotkeys(&watcher.hotkeys)
                                        };
                                    let loaded_mod = mod_short_name(&watcher.path);
                                    let action = args
                                        .cfg
                                        .lookup_binding(
                                            &chord,
                                            app.focused(),
                                            Some(loaded_mod.as_str()),
                                            args.cfg.layout_name.as_deref(),
                                        )
                                        .or_else(|| {
                                            config::builtin_prefix_action_pinned(
                                                &chord,
                                                args.cfg.hotkeys_enabled,
                                                &args.cfg.hotkey_remap,
                                                !args.cfg.pinned_mods.is_empty(),
                                                dir_door_claimed(&args.cfg, &app, &snap),
                                            )
                                        })
                                        .or_else(|| mod_bindings.get(&chord).cloned());
                                    if action == Some(config::Action::DebugToggle) {
                                        app.debug.open = false;
                                        app.enter_command(&snap);
                                        app.mode_before_prefix = None;
                                        last_action =
                                            Some("debug overlay off".into());
                                    }
                                }
                            } else if chord_for_key(&key).as_ref()
                                == Some(&args.cfg.prefix)
                            {
                                if app.mode_before_prefix.is_none() {
                                    app.mode_before_prefix =
                                        Some(app.mode(&snap));
                                }
                                app.enter_command(&snap);
                                app.prefix_pending = true;
                                app.prefix_since =
                                    Some(std::time::Instant::now());
                            } else if key.code == KeyCode::Esc
                                && key.modifiers.is_empty()
                            {
                                app.debug.open = false;
                                app.enter_command(&snap);
                                app.mode_before_prefix = None;
                                last_action =
                                    Some("debug overlay off".into());
                            }
                            continue;
                        }
                        // Overlay Input field (#413): a focused
                        // field in the top overlay owns plain
                        // typing, like the dock. Esc blurs
                        // first (next Esc closes the modal);
                        // Tab cycles its fields; the prefix
                        // chord is never trapped.
                        if !app.locked
                            && !app.prefix_pending
                            && app.help.is_none()
                            && app.picker.is_none()
                            && app.menu.is_none()
                            && chord_for_key(&key).as_ref()
                                != Some(&args.cfg.prefix)
                        {
                            if let Some((oid, fid, kind)) =
                                overlays.top_input()
                            {
                                match key.code {
                                    KeyCode::Esc => {
                                        if let Some(w) =
                                            overlays.watcher_mut(&oid)
                                        {
                                            w.input(&fid, "blur", "");
                                        }
                                        last_action =
                                            Some("unfocus".into());
                                    }
                                    KeyCode::Tab
                                    | KeyCode::BackTab => {
                                        let next = overlays
                                            .watcher_mut(&oid)
                                            .and_then(|w| {
                                                mod_input_cycle(
                                                    &w.node,
                                                    &fid,
                                                    key.code
                                                        == KeyCode::Tab,
                                                )
                                            });
                                        if let Some(next) = next {
                                            if let Some(w) = overlays
                                                .watcher_mut(&oid)
                                            {
                                                w.input(
                                                    &next, "focus", "",
                                                );
                                            }
                                        }
                                    }
                                    _ => {
                                        if let Some((op, text)) =
                                            mod_input_op(
                                                &key,
                                                kind == "textarea",
                                            )
                                        {
                                            if let Some(w) = overlays
                                                .watcher_mut(&oid)
                                            {
                                                w.input(&fid, op, &text);
                                            }
                                            let effects: Vec<(
                                                Option<String>,
                                                ratatui_shell::HostEffect,
                                            )> = overlays
                                                .watcher_mut(&oid)
                                                .map(|w| {
                                                    w.take_effects()
                                                })
                                                .unwrap_or_default()
                                                .into_iter()
                                                .map(|e| {
                                                    (Some(oid.clone()), e)
                                                })
                                                .collect();
                                            let (msg, quit_effect) =
                                                handle_effects!(effects);
                                            if quit_effect {
                                                break;
                                            }
                                            if let Some(msg) = msg {
                                                last_action = Some(msg);
                                            }
                                        }
                                    }
                                }
                                continue;
                            }
                        }
                        // Mod dialog/popup is modal (#192):
                        // Esc closes the top one. Windows are
                        // non-modal: Esc falls through to
                        // normal handling, never closes them.
                        if overlays.top_modal().is_some()
                            && key.code == KeyCode::Esc
                            && key.modifiers.is_empty()
                        {
                            if let Some(msg) = overlays.esc_close() {
                                last_action = Some(msg);
                            }
                            continue;
                        }
                        // Config keybindings + mod hotkeys (incl.
                        // legacy prefix sequences) dispatch first
                        // and consume the key (#83): a bound key
                        // must never also run the selection keys,
                        // selection-copy, or the built-in handler
                        // (alt-down moved twice, q->help quit,
                        // prefix+] resized the sidebar). Only an
                        // unbound key falls through below. While
                        // the pane is focused, plain typing is
                        // never stolen: only the prefix key and
                        // ctrl/alt/cmd chords are intercepted.
                        let mut quit = false;
                        let mut consumed = false;
                        let mut action = None;
                        // Synthetic F13 = queued chrome
                        // action (refs #301); a real F13
                        // with an empty queue falls through
                        // to normal binding lookup.
                        if key.code == KeyCode::F(13)
                            && !pending_actions.is_empty()
                        {
                            action = pending_actions.pop_front();
                            consumed = true;
                            selection = None;
                            app.prefix_pending = false;
                            app.prefix_since = None;
                        }
                        // A closed mod's hotkeys do not fire
                        // (#195); place=none mods stay enabled.
                        let (mod_bindings, _) = if layout.mod_dock == ModDock::Hidden {
                            (std::collections::BTreeMap::new(), Vec::new())
                        } else {
                            args.cfg.resolve_mod_hotkeys(&watcher.hotkeys)
                        };
                        if action.is_none() {
                            if let Some(chord) = chord_for_key(&key) {
                                // #163 precedence: user keys.json
                                // > core prefix table > mod.
                                let loaded_mod = mod_short_name(&watcher.path);
                                let lookup = |c: &config::Chord| {
                                    // Essential Ctrl+g lock cannot
                                    // be remapped/disabled away.
                                    config::essential_lock_action(c).or_else(|| {
                                        args.cfg
                                            .lookup_binding(
                                                c,
                                                app.focused(),
                                                Some(loaded_mod.as_str()),
                                                args.cfg.layout_name.as_deref(),
                                            )
                                            .or_else(|| {
                                                config::builtin_prefix_action_pinned(
                                                    c,
                                                    args.cfg.hotkeys_enabled,
                                                    &args.cfg.hotkey_remap,
                                                    !args.cfg.pinned_mods.is_empty(),
                                                    dir_door_claimed(&args.cfg, &app, &snap),
                                                )
                                            })
                                            .or_else(|| mod_bindings.get(c).cloned())
                                    })
                                };
                                // Prefix entry always works
                                // (essential keys are trap-proof),
                                // even with hotkeys: false.
                                let has_prefix_bindings = true;
                                match resolve_key_dispatch(
                                    &chord,
                                    app.prefix_pending,
                                    app.typing(&snap),
                                    &args.cfg.prefix,
                                    has_prefix_bindings,
                                    lookup,
                                ) {
                                    KeyDispatch::Action(a) => {
                                        consumed = true;
                                        selection = None;
                                        app.prefix_pending = false;
                                        app.prefix_since = None;
                                        action = Some(a);
                                    }
                                    KeyDispatch::Prefix => {
                                        consumed = true;
                                        selection = None;
                                        if app.mode_before_prefix.is_none() {
                                            app.mode_before_prefix =
                                                Some(app.mode(&snap));
                                        }
                                        app.enter_command(&snap);
                                        app.prefix_pending = true;
                                        app.prefix_since = Some(std::time::Instant::now());
                                        last_action = Some(format!(
                                            "{} … (prefix)",
                                            args.cfg.prefix.describe()
                                        ));
                                    }
                                    KeyDispatch::PrefixCancel => {
                                        consumed = true;
                                        app.enter_command(&snap);
                                        app.mode_before_prefix = None;
                                        app.prefix_pending = false;
                                        app.prefix_since = None;
                                        last_action = Some("prefix cancelled".into());
                                    }
                                    KeyDispatch::Consumed(pc) => {
                                        consumed = true;
                                        app.enter_command(&snap);
                                        app.mode_before_prefix = None;
                                        app.prefix_pending = false;
                                        app.prefix_since = None;
                                        last_action = Some(format!(
                                            "prefix: no binding for {}",
                                            pc.describe()
                                        ));
                                    }
                                    KeyDispatch::Fallthrough => {}
                                }
                            }
                        }
                        // Attached Pane (#287): draft-editor and
                        // send-prefix actions are the shell's
                        // own keys now — deliver the original
                        // key raw (Ctrl+A/W/U, Alt+B/F, literal
                        // prefix) instead of editing a draft
                        // that no longer exists on this pane.
                        // User bindings for other actions and
                        // the prefix table still win above.
                        let attach_focused =
                            app.typing(&snap) && attach_state.is_some();
                        if attach_focused
                            && matches!(
                                action,
                                Some(config::Action::Draft(_))
                                    | Some(config::Action::SendPrefix)
                            )
                        {
                            if let Some((handle, grid)) = &mut attach_state {
                                grid.reset_scroll();
                                if let Some(bytes) = attach::key_to_bytes(
                                    &key,
                                    grid.application_cursor(),
                                ) {
                                    handle.send(bytes);
                                }
                            }
                            action = None;
                            consumed = true;
                        }
                        // Modifier fallthrough fix (#163 PR2):
                        // an unbound ctrl/alt/cmd chord must
                        // never run its plain key (Alt+] widen,
                        // Ctrl+q hint, Alt+j select, Ctrl+Tab
                        // cycle). Exact matching everywhere.
                        // Pane draft editing chords are the
                        // only ctrl fallthrough allowed.
                        if action.is_none() && !consumed {
                            if let Some(chord) = chord_for_key(&key) {
                                let field_focused = layout.mod_shown()
                                    && app.focus_pane == FocusPane::Mod
                                    && watcher.node.focused_input_id().is_some();
                                let draft_chord = ((app.typing(&snap)
                                    || field_focused)
                                    && chord.ctrl
                                    && !chord.alt
                                    && !chord.cmd
                                    && matches!(
                                        chord.key.as_str(),
                                        "a" | "e" | "u" | "k" | "w"
                                    ))
                                    // Textarea submit chords reach
                                    // the focused field, not the
                                    // unbound-chord hint.
                                    || (field_focused
                                        && !chord.cmd
                                        && ((chord.ctrl
                                            && chord.key == "j")
                                            || ((chord.ctrl || chord.alt)
                                                && chord.key == "enter")));
                                let exact_ctrl_c = chord.ctrl
                                    && !chord.alt
                                    && !chord.cmd
                                    && !chord.shift
                                    && chord.key == "c";
                                // Built-in Alt chords (digits +
                                // direction, refs #452) dispatch
                                // below; they are not unbound.
                                let builtin_alt = alt_direction(&key).is_some()
                                    || alt_digit(&key).is_some()
                                    || alt_shift_digit(&key).is_some()
                                    // Ctrl+j blocked next while
                                    // blocked; else program's.
                                    || (chord.ctrl
                                        && !chord.alt
                                        && !chord.cmd
                                        && !chord.shift
                                        && chord.key == "j")
                                    || (alt_page(&key) && app.typing(&snap));
                                if (chord.ctrl || chord.alt || chord.cmd)
                                    && !draft_chord
                                    && !exact_ctrl_c
                                    && !builtin_alt
                                    && !attach_focused
                                {
                                    consumed = true;
                                    last_action = Some(format!(
                                        "unbound chord {} — no binding ({} ? help)",
                                        chord.describe(),
                                        prefix_label(&args.cfg.prefix)
                                    ));
                                }
                            }
                        }
                        if action.is_none() && !consumed {
                            // Mouse selection keys, unbound keys
                            // only: Ctrl+C / y (unfocused) copy
                            // it, Esc clears it; any other keypress
                            // clears it and is then handled by the
                            // built-in keys below. Without a
                            // selection Ctrl+C does not quit
                            // either (#151: only prefix+q quits
                            // built-in); it hints instead.
                            let ctrl_c = key.code == KeyCode::Char('c')
                                && key.modifiers == KeyModifiers::CONTROL;
                            if ctrl_c {
                                match selection.filter(|s| s.is_drag()) {
                                    Some(sel) => {
                                        last_action = Some(copy_selection(
                                            &mut terminal,
                                            last_frame.as_ref(),
                                            last_wrap.as_ref(),
                                            selection_interiors.as_deref(),
                                            &sel,
                                        ));
                                        continue;
                                    }
                                    None if app.typing(&snap) => {
                                        // No selection to copy:
                                        // Ctrl+C interrupts the
                                        // program — raw ETX when
                                        // attached (#287), else
                                        // terminal.keys recovery.
                                        if let Some((handle, grid)) =
                                            &mut attach_state
                                        {
                                            grid.reset_scroll();
                                            handle.send(vec![3]);
                                        } else {
                                            last_action = Some(dispatch_program_keys(
                                                &snap,
                                                &app,
                                                vec!["ctrl+c".into()],
                                                &send_tx,
                                            ));
                                        }
                                        continue;
                                    }
                                    None => {
                                        last_action = Some(format!(
                                            "Ctrl+C: copy only — {} q quits",
                                            args.cfg.prefix.describe()
                                        ));
                                        continue;
                                    }
                                }
                            }
                            if selection.is_some() && !app.prefix_pending {
                                if key.code == KeyCode::Esc
                                    && key.modifiers.is_empty()
                                {
                                    selection = None;
                                    last_action =
                                        Some("selection cleared".into());
                                    continue;
                                }
                                if !app.typing(&snap)
                                    && key.code == KeyCode::Char('y')
                                    && key.modifiers.is_empty()
                                    && selection.is_some_and(|sel| sel.is_drag())
                                {
                                    let sel = selection.unwrap();
                                    last_action = Some(copy_selection(
                                        &mut terminal,
                                        last_frame.as_ref(),
                                        last_wrap.as_ref(),
                                        selection_interiors.as_deref(),
                                        &sel,
                                    ));
                                    continue;
                                }
                                selection = None;
                            }
                        }
                        if let Some(action) = action {
                            consumed = true;
                            last_action = Some(action.name());
                            let action_for_mode = action.clone();
                            match action {
                                config::Action::Quit => quit = true,
                                config::Action::Refresh => {
                                    refresh_all!();
                                    last_action = Some(format!(
                                        "refreshed \u{00b7} {} terminals \u{00b7} {}",
                                        snap.terminals.len(),
                                        if snap.stale { "stale" } else if snap.live { "live" } else { "demo" }
                                    ));
                                }
                                config::Action::Redraw => {
                                    let _ = terminal.clear();
                                    last_action = Some("redrawn".into());
                                }
                                config::Action::SelectNext => {
                                    app.select_visible(&snap, true);
                                    refresh_output(&mut snap, app.selected);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::SelectPrev => {
                                    app.select_visible(&snap, false);
                                    refresh_output(&mut snap, app.selected);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::SelectIndex(i) => {
                                    if i < snap.terminals.len() {
                                        app.selected = i;
                                        app.sidebar_scroll = None;
                                        refresh_output(&mut snap, app.selected);
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    }
                                }
                                config::Action::SpaceNext
                                | config::Action::SpacePrev
                                | config::Action::MachineNext
                                | config::Action::MachinePrev
                                | config::Action::StackNext
                                | config::Action::StackPrev
                                | config::Action::BlockedNext
                                | config::Action::BlockedPrev => {
                                    // Same landing as the Alt
                                    // defaults (refs #452).
                                    match apply_direction_action(&action, &mut app, &snap) {
                                        Some(msg) => {
                                            refresh_output(&mut snap, app.selected);
                                            refresh_split_output(&mut snap, &app);
                                            last_action = Some(msg);
                                        }
                                        None => {
                                            last_action = Some(match action {
                                                config::Action::SpaceNext
                                                | config::Action::SpacePrev => {
                                                    "space: only one space in machine".into()
                                                }
                                                config::Action::MachineNext
                                                | config::Action::MachinePrev => {
                                                    "machine: only one machine".into()
                                                }
                                                config::Action::StackNext
                                                | config::Action::StackPrev => {
                                                    "stack: nothing to cycle (stack off or 1 pane)".into()
                                                }
                                                _ => "needs you: nobody blocked".into(),
                                            });
                                        }
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::SpaceSelect(i) => {
                                    let switched = app
                                        .spaces(&snap)
                                        .get(i)
                                        .map(|sp| sp.id.clone())
                                        .and_then(|id| app.select_space(&snap, &id));
                                    if let Some(id) = switched {
                                        app.force_leave_pin_tab(&snap);
                                        app.zoom = None;
                                        app.land_command(&snap);
                                        refresh_output(&mut snap, app.selected);
                                        last_action = Some(format!(
                                            "space {}\u{b7}{}",
                                            id.machine, id.name
                                        ));
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::Focus
                                | config::Action::ModeType => {
                                    if app.enter_type(&snap) {
                                        last_action = Some(format!(
                                            "TYPE \u{b7} {}",
                                            snap.terminals
                                                .get(app.selected)
                                                .map(|t| t.label.clone())
                                                .unwrap_or_default()
                                        ));
                                    } else if app.handover(&snap) {
                                        last_action = Some(
                                            "HANDOVER: watch only \u{b7} prefix+o hand back".into(),
                                        );
                                    } else {
                                        last_action = Some("TYPE: no pane to type in".into());
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::Handover => {
                                    last_action = Some(app.toggle_handover(&snap));
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::ModeCommand => {
                                    app.enter_command(&snap);
                                    last_action = Some(if app.handover(&snap) {
                                        "HANDOVER: agent writer \u{b7} prefix+o hand back".into()
                                    } else { "COMMAND".into() });
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::SmartEsc => {
                                    let alt = attach_state.as_ref()
                                        .is_some_and(|(_, g)| g.alternate_screen());
                                    let (label, to_command) = smart_esc_rule(
                                        snap.terminals.get(app.selected), alt);
                                    if app.typing(&snap) && to_command {
                                        app.enter_command(&snap);
                                        last_action = Some("COMMAND \u{b7} Esc shell prompt".into());
                                    } else if app.typing(&snap) {
                                        if let Some((handle, grid)) = &mut attach_state {
                                            grid.reset_scroll();
                                            handle.send(vec![27]);
                                        } else {
                                            last_action = Some(dispatch_program_keys(
                                                &snap, &app, vec!["esc".into()], &send_tx));
                                        }
                                        if last_action.is_none() {
                                            last_action = Some(format!("Esc={label}"));
                                        }
                                    } else {
                                        last_action = Some("COMMAND: smart_esc needs TYPE (i type)".into());
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::Unfocus => {
                                    let was_zoomed = app.zoom.is_some();
                                    app.unfocus_to(args.cfg.sidebar_visible, layout.mod_shown());
                                    last_action = Some(unfocus_feedback(
                                        was_zoomed,
                                        app.zoom.is_none(),
                                    ));
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::FocusNext
                                | config::Action::FocusPrev => {
                                    let was_zoomed = app.zoom.is_some();
                                    app.cycle_focus_sidebar(
                                        action == config::Action::FocusNext,
                                        snap.terminals.len(),
                                        args.cfg.sidebar_visible,
                                        layout.mod_shown(),
                                    );
                                    last_action = Some(format!(
                                        "focus {}{}",
                                        app.focus_pane.label(),
                                        if was_zoomed && app.zoom.is_none() {
                                            " \u{00b7} zoom off"
                                        } else {
                                            ""
                                        }
                                    ));
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::FocusLeft
                                | config::Action::FocusDown
                                | config::Action::FocusUp
                                | config::Action::FocusRight => {
                                    let dir = match action {
                                        config::Action::FocusLeft => FocusDir::Left,
                                        config::Action::FocusDown => FocusDir::Down,
                                        config::Action::FocusUp => FocusDir::Up,
                                        _ => FocusDir::Right,
                                    };
                                    let was_zoomed = app.zoom.is_some();
                                    // Stack view (refs #351):
                                    // j/k cycle the expanded
                                    // pane in tree order (wrap);
                                    // h/l stay region focus, so
                                    // they skip the spatial tree
                                    // neighbor below.
                                    let mut stack_msg = None;
                                    if app.focused() && stack_active(&app, &snap) {
                                        stack_msg = match dir {
                                            FocusDir::Down => {
                                                cycle_stack(&mut app, &snap, true)
                                            }
                                            FocusDir::Up => {
                                                cycle_stack(&mut app, &snap, false)
                                            }
                                            FocusDir::Left | FocusDir::Right => None,
                                        };
                                        if stack_msg.is_some() {
                                            refresh_output(&mut snap, app.selected);
                                        }
                                    }
                                    let in_stack =
                                        app.focused() && stack_active(&app, &snap);
                                    // Tree panes first (#293):
                                    // hjkl/arrows move selection
                                    // spatially across nested
                                    // panes (zoomed: switch the
                                    // zoomed pane in place).
                                    let mut moved = stack_msg.is_some();
                                    if app.focused() && !in_stack {
                                        let frame = last_frame
                                            .as_ref()
                                            .map(|b| b.area)
                                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                        let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_rows_len(&snap, &app, &args.cfg));
                                        if let Some(output) = geo.output {
                                            let bordered = args
                                                .cfg
                                                .border_style
                                                .border_type()
                                                .is_some();
                                            if let Some(i) = pane_neighbor(
                                                &app, &snap, output, bordered, dir,
                                            ) {
                                                app.selected = i;
                                                refresh_output(&mut snap, app.selected);
                                                moved = true;
                                            }
                                        }
                                    }
                                    if !moved {
                                        let dock = last_frame
                                            .as_ref()
                                            .map(|b| {
                                                pane_geometry(b.area, &args.cfg, &layout).dock
                                            })
                                            .unwrap_or(layout.mod_dock);
                                        moved = app.focus_spatial(
                                            dir,
                                            args.cfg.sidebar_visible,
                                            snap.terminals.len(),
                                            dock,
                                        );
                                    }
                                    last_action = Some(if let Some(msg) = stack_msg {
                                        msg
                                    } else if moved {
                                        format!(
                                            "focus {}{}",
                                            app.focus_pane.label(),
                                            if was_zoomed && app.zoom.is_none() {
                                                " \u{00b7} zoom off"
                                            } else {
                                                ""
                                            }
                                        )
                                    } else {
                                        format!("focus {} (no pane that way)", app.focus_pane.label())
                                    });
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::LockedToggle => {
                                    if app.locked {
                                        app.locked = false;
                                        app.enter_type(&snap);
                                        last_action = Some("unlocked \u{b7} TYPE".into());
                                    } else if app.focused()
                                        && app.enter_type(&snap)
                                    {
                                        app.locked = true;
                                        last_action = Some(
                                            "locked \u{2014} Ctrl+g unlocks; keys reserved for program"
                                                .into(),
                                        );
                                    } else {
                                        last_action = Some(
                                            "locked only from a pane".into(),
                                        );
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::SendPrefix => {
                                    // Attached TYPE converts this
                                    // to raw bytes above; here is
                                    // the fallback (demo/no attach).
                                    // Restore pre-prefix TYPE: the
                                    // user asked for a program key.
                                    if app.mode_before_prefix
                                        == Some(InputMode::Type)
                                    {
                                        app.enter_type(&snap);
                                    }
                                    last_action = Some(format!(
                                        "{} reserved for program — not delivered without attach",
                                        args.cfg.prefix.describe()
                                    ));
                                }
                                config::Action::ToggleSidebar => {
                                    args.cfg.sidebar_visible =
                                        !args.cfg.sidebar_visible;
                                    if !args.cfg.sidebar_visible
                                        && app.focus_pane
                                            == FocusPane::Sidebar
                                    {
                                        // Never leave focus on the
                                        // now-invisible sidebar.
                                        if !app.focus(snap.terminals.len()) {
                                            app.focus_pane = if layout.mod_shown() {
                                                FocusPane::Mod
                                            } else {
                                                FocusPane::Pane
                                            };
                                        }
                                        watcher.set_data(herdr_data(
                                            &snap, &app, &args,
                                        ));
                                    }
                                    last_action = Some(if args
                                        .cfg
                                        .sidebar_visible
                                    {
                                        format!(
                                            "sidebar shown ({} b hides)",
                                            prefix_label(&args.cfg.prefix)
                                        )
                                    } else {
                                        format!(
                                            "sidebar hidden ({} b shows)",
                                            prefix_label(&args.cfg.prefix)
                                        )
                                    });
                                }
                                config::Action::Help => {
                                    app.debug.open = false;
                                    // #152: toggle the shortcut
                                    // overlay. Built at open time
                                    // so the configured prefix and
                                    // the user's own bindings are
                                    // the ones named.
                                    if app.help.is_some() {
                                        app.help = None;
                                        last_action =
                                            Some("help closed".into());
                                    } else {
                                        app.help = Some(help_lines(
                                            &args.cfg,
                                            &mod_bindings,
                                        ));
                                        app.help_scroll = 0;
                                        last_action = Some(
                                            "keyboard shortcuts (Esc/q close)"
                                                .into(),
                                        );
                                    }
                                }
                                config::Action::ZoomToggle => {
                                    app.zoom = if app.zoom.is_some() { None } else { Some(app.focus_pane) };
                                    last_action = Some(if app.zoom.is_some() {
                                        format!(
                                            "zoom {} \u{2014} {} z back{}",
                                            app.focus_pane.label(),
                                            prefix_label(&args.cfg.prefix),
                                            if app.space_stack.is_some() {
                                                " to space stack"
                                            } else if app.stack {
                                                " to stack"
                                            } else {
                                                ""
                                            }
                                        )
                                    } else if app.space_stack.is_some() {
                                        "zoom off \u{00b7} space stack".into()
                                    } else if stack_active(&app, &snap) {
                                        "zoom off \u{00b7} stack view".into()
                                    } else { "zoom off".into() });
                                }
                                config::Action::StackToggle => {
                                    // Stack view (refs #351):
                                    // view-only toggle over
                                    // this tab's split tree.
                                    last_action = Some(toggle_stack(
                                        &mut app,
                                        &snap,
                                        &prefix_label(&args.cfg.prefix),
                                    ));
                                    refresh_output(&mut snap, app.selected);
                                    refresh_split_output(&mut snap, &app);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::DebugToggle => {
                                    // DBG overlay (refs #470):
                                    // session-only toggle.
                                    app.debug.open = !app.debug.open;
                                    app.menu = None;
                                    last_action = Some(if app.debug.open {
                                        format!(
                                            "debug overlay on \u{2014} Esc / {} Shift+d closes",
                                            prefix_label(&args.cfg.prefix)
                                        )
                                    } else {
                                        "debug overlay off".into()
                                    });
                                }
                                config::Action::PinToggle => {
                                    // Flag layout / pin pane
                                    // (refs #631/#394): multi-
                                    // pane opens the name prompt,
                                    // single pins, flagged
                                    // unflags. Persist pins +
                                    // layout tabs right away.
                                    let msg = app.toggle_flag(&snap);
                                    let saved = args
                                        .cfg
                                        .persist_pinned_tabs(&app.pinned_tabs())
                                        .and_then(|_| {
                                            let tabs = app.layout_tabs(&snap);
                                            args.cfg.persist_layout_tabs(&tabs)
                                        });
                                    last_action = Some(match saved {
                                        Ok(_) => msg,
                                        Err(e) => format!("{msg} (not saved: {e})"),
                                    });
                                    refresh_output(&mut snap, app.selected);
                                    refresh_split_output(&mut snap, &app);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::Menu => {
                                    app.debug.open = false;
                                    // ≡ menu (refs #301):
                                    // prefix+= toggles it,
                                    // same as clicking ≡ / CM.
                                    app.help = None;
                                    app.picker = None;
                                    app.menu = if app.menu.is_some() { None } else { Some(0) };
                                    last_action = Some(if app.menu.is_some() {
                                        "menu: j/k move, Enter run, Esc close".into()
                                    } else {
                                        "menu closed".into()
                                    });
                                }
                                config::Action::CloseMod => {
                                    if layout.mod_shown() {
                                        close_mod!("closed");
                                    } else if args.cfg.pinned_mods.is_empty() {
                                        last_action = Some(format!(
                                            "no mod shown \u{2014} {} m picker",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                    } else {
                                        last_action = Some(
                                            "no mod shown \u{2014} click a pinned button or use the menu picker".into(),
                                        );
                                    }
                                }
                                config::Action::PanePicker => {
                                    app.pane_picker = Some((false, 0));
                                    last_action = Some("add pane: arrows + Enter, Esc cancels".into());
                                }
                                config::Action::MovePicker => {
                                    app.pane_picker = Some((true, 0));
                                    last_action = Some("move pane to tab: arrows + Enter, Esc cancels".into());
                                }
                                config::Action::CloseTabKill(idx) => {
                                    let hotkey = idx == usize::MAX;
                                    let idx = if hotkey { app.active_tab } else { idx };
                                    // Mouse tab x (refs #497):
                                    // warn multi/busy, else
                                    // close + kill unshared.
                                    app.save_tab(&snap);
                                    match app.close_plan(idx) {
                                        None => last_action = Some("main tab stays".into()),
                                        Some((dies, survives)) => {
                                            let busy = dies.iter().any(|a| {
                                                snap.terminals.iter().any(|t| {
                                                    &t.address == a
                                                        && matches!(t.status.as_deref(), Some("working") | Some("blocked"))
                                                })
                                            });
                                            if !hotkey && (dies.len() > 1 || busy) {
                                                app.close_warn = Some((idx, dies, survives));
                                                last_action = Some("close tab? y kills unshared, Enter/Esc cancel".into());
                                            } else {
                                                for a in &dies {
                                                    if snap.live {
                                                        let _ = hc::kill_terminal(args.cfg.hc_path.as_deref(), args.cfg.core.as_deref(), args.cfg.socket.as_deref(), args.cfg.session.as_deref(), a);
                                                    }
                                                }
                                                app.active_tab = idx;
                                                let _ = app.close_tab(&snap);
                                                refresh_all!();
                                                last_action = Some(format!("tab closed, {} pane(s) killed, {} survive", dies.len(), survives.len()));
                                            }
                                        }
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::KillPane(i) => {
                                    // Pane x kills everywhere
                                    // (refs #497/#629); other
                                    // layouts keep unavailable
                                    // slot. Unavailable close
                                    // (refs #638: row x / menu /
                                    // prefix+x) is explicit:
                                    // a slot leaves every
                                    // layout, a live
                                    // attach-refused terminal
                                    // is killed everywhere and
                                    // its layouts cleared so
                                    // the row cannot return.
                                    // Every path lands via
                                    // reconcile_gone_panes:
                                    // previous pane in the same
                                    // tab, count drops, no ghost.
                                    if let Some(t) = snap.terminals.get(i).cloned() {
                                        let before = snap.clone();
                                        let selected_before = snap
                                            .terminals
                                            .get(app.selected)
                                            .map(|x| x.address.clone());
                                        let was_attach_unavailable = app
                                            .attach_unavailable
                                            .as_deref()
                                            == Some(t.address.as_str());
                                        if t.status.as_deref() == Some("unavailable") {
                                            last_action = Some(
                                                app.close_unavailable_slot(
                                                    &mut snap,
                                                    &t.address,
                                                ),
                                            );
                                        } else if snap.live {
                                            match hc::kill_terminal(args.cfg.hc_path.as_deref(), args.cfg.core.as_deref(), args.cfg.socket.as_deref(), args.cfg.session.as_deref(), &t.address) {
                                                Ok(()) => {
                                                    refresh_all!();
                                                    // Refresh already
                                                    // reconciled a
                                                    // proven-dead pane;
                                                    // an explicit kill
                                                    // the refresh could
                                                    // not prove (machine
                                                    // went offline) still
                                                    // leaves the active
                                                    // tab here.
                                                    let machine = terminal_machine_id(&before, &t);
                                                    let proven = snap.live
                                                        && (machine == "local"
                                                            || machine_nodes(&snap).iter().any(|n| {
                                                                n.id == machine
                                                                    && n.entry.is_some()
                                                                    && matches!(n.state, MachineState::Connected | MachineState::Local)
                                                            }));
                                                    if !proven
                                                        && !snap.terminals.iter().any(|x| x.address == t.address)
                                                    {
                                                        app.reconcile_gone_panes(
                                                            &before,
                                                            &snap,
                                                            std::slice::from_ref(&t.address),
                                                            selected_before.as_deref(),
                                                        );
                                                    }
                                                    if was_attach_unavailable {
                                                        app.remove_pane_from_every_layout(&t.address);
                                                        app.attach_unavailable = None;
                                                        // The killed row
                                                        // must not return
                                                        // as a slot.
                                                        snap.terminals.retain(|x| {
                                                            !(x.address == t.address
                                                                && x.status.as_deref()
                                                                    == Some("unavailable"))
                                                        });
                                                        if let Some(sel) = &selected_before {
                                                            if sel != &t.address {
                                                                if let Some(i) = snap.terminals.iter().position(|x| &x.address == sel) {
                                                                    app.selected = i;
                                                                }
                                                            }
                                                        }
                                                        app.clamp(snap.terminals.len());
                                                    }
                                                    last_action = Some(format!("pane killed everywhere: {}", t.address));
                                                }
                                                Err(e) => last_action = Some(format!("kill failed: {e}")),
                                            }
                                        } else {
                                            snap.terminals.retain(|x| x.address != t.address);
                                            app.reconcile_gone_panes(
                                                &before,
                                                &snap,
                                                std::slice::from_ref(&t.address),
                                                selected_before.as_deref(),
                                            );
                                            last_action = Some("demo pane killed".into());
                                        }
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::CloseTabOnly => {
                                    // Tab × (refs #301):
                                    // close the tab itself,
                                    // never a split pane
                                    // first (that is
                                    // prefix+x / pane ×).
                                    if app.close_tab(&snap) {
                                        refresh_output(
                                            &mut snap,
                                            app.selected,
                                        );
                                        refresh_split_output(
                                            &mut snap, &app,
                                        );
                                        last_action = Some(format!(
                                            "tab closed \u{2014} {}",
                                            app.tab_label()
                                        ));
                                    } else if is_main_tab(&app, app.active_tab) {
                                        last_action = Some(
                                            "main tab stays \u{2014} remove-only cannot remove the anchor".into(),
                                        );
                                    } else {
                                        last_action = Some("last tab \u{2014} cannot close".into());
                                    }
                                    let _ = args.cfg.persist_pinned_tabs(&app.pinned_tabs());
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::PinnedMod => {
                                    if args.cfg.pinned_mods.is_empty() {
                                        last_action = Some(
                                            "no pinned mods configured \u{2014} settings pinned_mods or --pinned-mod"
                                                .into(),
                                        );
                                    } else {
                                        pinned_toggle!(0);
                                    }
                                }
                                config::Action::DirMod => {
                                    // Refs #576/#582: open the
                                    // badge door for the focused
                                    // pane — settings dir match
                                    // wins, else first project
                                    // mod through the trust gate;
                                    // no door names both honestly.
                                    match dir_mod_matches(
                                        &args.cfg, &app, &snap,
                                    )
                                    .first()
                                    {
                                        Some(&idx) => {
                                            dir_open!(idx);
                                        }
                                        None => {
                                            let found = project_mods_here(
                                                &args.cfg, &app, &snap,
                                            );
                                            if !found.mods.is_empty() {
                                                project_open!(0);
                                            } else if found.error.is_some() {
                                                project_open!(usize::MAX);
                                            } else if !args.cfg.project_mods
                                                && args.cfg.dir_mods.is_empty()
                                            {
                                                last_action = Some(
                                                    "no dir mods configured and project_mods off \u{2014} settings dir_mods [{dir,mod}]"
                                                        .into(),
                                                );
                                            } else {
                                                last_action = Some(format!(
                                                    "no dir/project mod for this pane{}",
                                                    if args.cfg.dir_mods.is_empty() {
                                                        String::new()
                                                    } else {
                                                        format!(
                                                            " \u{2014} configured: {}",
                                                            args.cfg
                                                                .dir_mods
                                                                .iter()
                                                                .map(|d| d.dir.as_str())
                                                                .collect::<Vec<_>>()
                                                                .join(", ")
                                                        )
                                                    }
                                                ));
                                            }
                                        }
                                    }
                                }
                                config::Action::ModPicker => {
                                    app.debug.open = false;
                                    if app.picker.is_some() {
                                        app.picker = None;
                                        last_action = Some(
                                            "mod picker closed".into(),
                                        );
                                    } else {
                                        open_picker!();
                                    }
                                }
                                config::Action::LayoutSwitch(named) => {
                                    // #194: cycle layouts like
                                    // upstream layout.switch.
                                    // Build/switch the layout's
                                    // mod first (picker path,
                                    // #175); only on success
                                    // apply the root look and
                                    // make it active, so a
                                    // failure keeps the old
                                    // layout, mod, and palette.
                                    // Session only: settings.json
                                    // is never rewritten.
                                    let available =
                                        config::layouts(&args.cfg.rtui_home);
                                    let target = config::next_layout(
                                        &available,
                                        args.cfg.layout_name.as_deref(),
                                        named.as_deref(),
                                    );
                                    match target {
                                        Err(e) => {
                                            last_action = Some(format!(
                                                "layout switch: {e}"
                                            ));
                                        }
                                        Ok(info) if info.error.is_some() => {
                                            last_action = Some(format!(
                                                "layout switch failed: {} (keeping {})",
                                                info.error.as_deref().unwrap_or(""),
                                                args.cfg
                                                    .layout_name
                                                    .as_deref()
                                                    .unwrap_or("current mod")
                                            ));
                                        }
                                        Ok(info) => {
                                            let info = info.clone();
                                            let switched = match &info.mod_name {
                                                None => Ok(None),
                                                Some(mod_name) => {
                                                    let entry = config::picker_mods(
                                                        config::exe_dir().as_deref(),
                                                        &args.cfg.rtui_home,
                                                    )
                                                    .into_iter()
                                                    .find(|e| {
                                                        config::mod_name_is(
                                                            &e.name, mod_name,
                                                        )
                                                    });
                                                    match entry {
                                                        None => Err(format!(
                                                            "layout {}: mod {mod_name} not found (bundled/installed)",
                                                            info.name
                                                        )),
                                                        Some(entry) => switch_mod(
                                                            &mut watcher,
                                                            &entry,
                                                            herdr_data(&snap, &app, &args),
                                                        )
                                                        .map(|name| {
                                                            Some((name, entry))
                                                        }),
                                                    }
                                                }
                                            };
                                            match switched {
                                                Ok(entry) => {
                                                    if let Some((name, entry)) =
                                                        &entry
                                                    {
                                                        args.mod_path =
                                                            entry.main.clone();
                                                        // #195: enabling
                                                        // the layout's mod
                                                        // docks it by
                                                        // manifest
                                                        // place/size (layout
                                                        // presets are
                                                        // place:main and
                                                        // fill the main
                                                        // area), exactly
                                                        // like the picker.
                                                        // A look-only
                                                        // layout (no mod
                                                        // referenced) leaves
                                                        // the current dock
                                                        // untouched.
                                                        let sidebar_width =
                                                            layout.sidebar_width;
                                                        layout =
                                                            LayoutState::docked(
                                                                &args.cfg, name,
                                                                entry,
                                                            );
                                                        layout.sidebar_width =
                                                            sidebar_width;
                                                        if entry.focusable
                                                            && layout.mod_shown()
                                                        {
                                                            app.focus_pane =
                                                                FocusPane::Mod;
                                                        } else if app.focus_pane
                                                            == FocusPane::Mod
                                                            && !layout.mod_shown()
                                                        {
                                                            if !app.focus(
                                                                snap.terminals
                                                                    .len(),
                                                            ) {
                                                                app.focus_pane =
                                                                    FocusPane::Sidebar;
                                                            }
                                                        }
                                                    }
                                                    if let Some((name, _)) = &entry {
                                                        if !args.cfg.pinned_mods.is_empty() {
                                                            if args
                                                                .cfg
                                                                .pinned_mods
                                                                .iter()
                                                                .any(|p| &p.name == name)
                                                            {
                                                                app.pinned_active =
                                                                    Some(name.clone());
                                                                app.pinned_visible =
                                                                    layout.mod_shown();
                                                            } else {
                                                                app.pinned_active = None;
                                                                app.pinned_visible = false;
                                                            }
                                                            let _ = pinned_persist!();
                                                        }
                                                    }
                                                    let look_errors = args
                                                        .cfg
                                                        .apply_layout_look(&info);
                                                    let mut status = format!(
                                                        "layout: {} ({}; {}; session only; {} L next)",
                                                        info.name,
                                                        info.source.label(),
                                                        match &info.mod_name {
                                                            Some(m) => format!(
                                                                "mod {m} ({})",
                                                                layout.dock_label()
                                                            ),
                                                            None => "no mod referenced, look only".into(),
                                                        },
                                                        prefix_label(&args.cfg.prefix)
                                                    );
                                                    if !look_errors.is_empty() {
                                                        status.push_str(&format!(
                                                            "; look warning: {}",
                                                            look_errors.join("; ")
                                                        ));
                                                    }
                                                    last_action = Some(status);
                                                }
                                                Err(e) => {
                                                    last_action = Some(format!(
                                                        "layout switch failed: {e} (keeping {})",
                                                        args.cfg
                                                            .layout_name
                                                            .as_deref()
                                                            .unwrap_or("current mod")
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                    watcher.set_data(herdr_data(
                                        &snap, &app, &args,
                                    ));
                                }
                                config::Action::ReloadConfig => {
                                    args.cfg =
                                        config::Config::load(&args.overrides);
                                    // CLI pinned mods survive a
                                    // reload (refs #557); session
                                    // active/badges reconcile to
                                    // the new pinned list.
                                    for spec in args.pinned_cli.clone() {
                                        args.cfg.add_pinned_mod(&spec, None, None, None, true);
                                    }
                                    let names: Vec<String> = args
                                        .cfg
                                        .pinned_mods
                                        .iter()
                                        .map(|p| p.name.clone())
                                        .collect();
                                    app.pinned_badges.retain(|n, _| names.contains(n));
                                    app.pinned_errors.retain(|n, _| names.contains(n));
                                    if app
                                        .pinned_active
                                        .as_ref()
                                        .is_some_and(|n| !names.contains(n))
                                    {
                                        app.pinned_active = None;
                                        app.pinned_visible = false;
                                    }
                                    app.apply_space_fold_cfg(&args.cfg, &snap);
                                    // Reload moves only the
                                    // default for new tabs
                                    // (refs #427); live tabs
                                    // keep their session flag.
                                    app.stack_default =
                                        args.cfg.stack_default;
                                    // Project discovery re-runs
                                    // after reload (refs #582):
                                    // a .herdr-mods/ created
                                    // while sitting in the dir
                                    // appears here.
                                    *app.project_cache.borrow_mut() = None;
                                    last_action = Some(format!(
                                        "config reloaded (theme {})",
                                        args.cfg.palette.name
                                    ));
                                    refresh_all!();
                                }
                                config::Action::ReportIssue => {
                                    last_action = execute_effects(
&mut terminal,
report_issue_effects(&args, &snap),
&mut notify_limiter,
)
.0;
                                }
                                config::Action::TabNext
                                | config::Action::TabPrev => {
                                    // Same landing as Alt+Left/Right
                                    // (refs #452): focus in pane.
                                    match apply_direction_action(&action, &mut app, &snap) {
                                        Some(msg) => {
                                            refresh_output(&mut snap, app.selected);
                                            refresh_split_output(&mut snap, &app);
                                            last_action = Some(msg);
                                        }
                                        None => {
                                            last_action = Some(format!(
                                                "{} (menu: new tab)",
                                                app.tab_label()
                                            ));
                                        }
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::TabSelect(i) => {
                                    match tab_index_for_number(&app, i) {
                                        Some(j) if app.switch_tab(j, &snap) => {
                                            refresh_output(&mut snap, app.selected);
                                            refresh_split_output(&mut snap, &app);
                                            last_action =
                                                Some(app.tab_switch_label());
                                        }
                                        Some(_) => {
                                            last_action = Some(format!(
                                                "{} \u{2014} already active",
                                                app.tab_label()
                                            ));
                                        }
                                        None => {
                                            last_action = Some(format!(
                                                "no tab {} (menu: new tab)",
                                                i + 1
                                            ));
                                        }
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::CloseTab => {
                                    // prefix+x: close the
                                    // selected split pane first
                                    // (tree collapses, focus
                                    // lands on the neighbor that
                                    // took its share), else the
                                    // tab. The terminal keeps
                                    // running. Never the mod
                                    // dock — when nothing can
                                    // close, the hint says so.
                                    // Exception (refs #638): a
                                    // selected unavailable pane
                                    // (slot or attach-refused)
                                    // closes/removes that pane
                                    // only — never the tab,
                                    // even outside the tree
                                    // with other tabs open.
                                    if app.selected_unavailable(&snap) {
                                        pending_actions.push_back(
                                            config::Action::KillPane(app.selected),
                                        );
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else {
                                    let selected_addr = app.selected_address(&snap);
                                    // Failed placeholder pane
                                    // (refs #478): closing it
                                    // removes the local entry —
                                    // no real terminal keeps
                                    // running behind it. A
                                    // still-starting pane closes
                                    // as a view only; its shell
                                    // appears when ready.
                                    let failed_placeholder =
                                        selected_addr.as_ref().is_some_and(|a| {
                                            hc::is_pending_address(a)
                                                && snap.terminals.iter().any(|t| {
                                                    &t.address == a
                                                        && t.status.as_deref() == Some("failed")
                                                })
                                        });
                                    if failed_placeholder {
                                        let addr = selected_addr.clone().unwrap();
                                        if let Some(tree) = &mut app.split {
                                            if tree.contains(&addr) {
                                                let neighbor = tree.remove(&addr);
                                                if matches!(app.split, Some(PaneTree::Leaf(_))) {
                                                    app.split = None;
                                                }
                                                if let Some(n) = neighbor {
                                                    if let Some(i) = snap
                                                        .terminals
                                                        .iter()
                                                        .position(|t| t.address == n)
                                                    {
                                                        app.selected = i;
                                                    }
                                                }
                                            }
                                        }
                                        let keep = snap
                                            .terminals
                                            .get(app.selected)
                                            .map(|t| t.address.clone())
                                            .filter(|a| a != &addr);
                                        snap.terminals.retain(|t| t.address != addr);
                                        if let Some(keep) = keep {
                                            if let Some(i) = snap
                                                .terminals
                                                .iter()
                                                .position(|t| t.address == keep)
                                            {
                                                app.selected = i;
                                            }
                                        }
                                        app.clamp(snap.terminals.len());
                                        last_action = Some("failed pane closed".into());
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if {
                                        let in_tree = match (&app.split, &selected_addr) {
                                            (Some(tree), Some(addr)) => tree.contains(addr),
                                            _ => false,
                                        };
                                        if in_tree {
                                            let addr = selected_addr.unwrap();
                                            let mut tree = app.split.take().unwrap();
                                            let neighbor = tree.remove(&addr);
                                            // Root collapsed to a
                                            // leaf = single pane.
                                            app.split = match tree {
                                                PaneTree::Leaf(_) => None,
                                                tree => Some(tree),
                                            };
                                            if let Some(neighbor) = neighbor {
                                                if let Some(i) = snap
                                                    .terminals
                                                    .iter()
                                                    .position(|t| t.address == neighbor)
                                                {
                                                    app.selected = i;
                                                }
                                            }
                                            app.focus_pane = FocusPane::Pane;
                                            // Down to one pane keeps
                                            // the stack flag (refs
                                            // #427): no title row,
                                            // prefix+c adds a pane
                                            // here again.
                                            refresh_output(&mut snap, app.selected);
                                            refresh_split_output(&mut snap, &app);
                                            last_action = Some(format!(
                                            "removed from layout (terminal still running){} \u{2014} {}",
                                            if app.stack {
                                                " \u{00b7} stacked"
                                            } else {
                                                ""
                                            },
                                            app.tab_label()
                                        ));
                                        } else if is_main_tab(&app, app.active_tab)
                                            && app.tabs.len() > 1
                                        {
                                            // Main anchor (refs
                                            // #640): prefix+x
                                            // outside the tree
                                            // must not remove
                                            // main. In-tree x
                                            // above still removes
                                            // a pane from main's
                                            // layout.
                                            last_action = Some(
                                                "main tab stays \u{2014} prefix+x cannot remove the anchor (select a split pane to remove it from the layout)".into(),
                                            );
                                        } else if app.tabs.len() > 1 {
                                            // Hotkey close direct
                                            // (refs #497): kill
                                            // unshared, shared
                                            // survives, no dialog.
                                            app.save_tab(&snap);
                                            let (dies, survives) = app
                                                .close_plan(app.active_tab)
                                                .unwrap_or_default();
                                            for a in &dies {
                                                if snap.live {
                                                    let _ = hc::kill_terminal(args.cfg.hc_path.as_deref(), args.cfg.core.as_deref(), args.cfg.socket.as_deref(), args.cfg.session.as_deref(), a);
                                                }
                                            }
                                            let _ = app.close_tab(&snap);
                                            refresh_all!();
                                            last_action = Some(format!(
                                                "tab closed, {} killed, {} survive \u{2014} {}",
                                                dies.len(), survives.len(), app.tab_label()
                                            ));
                                        } else if app.split.is_some() {
                                            // Last tab, selection
                                            // outside its tree: x
                                            // cannot close the tab,
                                            // name the route to a
                                            // tree pane instead.
                                            last_action = Some(format!(
                                            "last tab \u{2014} select a split pane to close it (click / {} hjkl)",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                        } else {
                                            last_action = Some(close_nothing_hint(
                                                layout.mod_shown(),
                                                &prefix_label(&args.cfg.prefix),
                                            ));
                                        }
                                        let _ = args.cfg.persist_pinned_tabs(&app.pinned_tabs());
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                        true
                                    } {
                                    }
                                    }
                                }
                                config::Action::SpaceRename => {
                                    // prefix+, (refs #459):
                                    // inline-rename the current
                                    // space. Modal/mod-Input
                                    // guards win (locked/help/
                                    // picker/menu already
                                    // consumed the key above).
                                    let mod_input = layout.mod_shown()
                                        && app.focus_pane == FocusPane::Mod
                                        && watcher.node.focused_input_id().is_some();
                                    if mod_input || overlays.top_modal().is_some() {
                                        last_action = Some(
                                            "rename space: mod input/modal owns keys".into(),
                                        );
                                    } else if app.start_current_space_rename(&snap) {
                                        last_action = Some(
                                            "rename space \u{2014} type, Enter keeps, Esc cancels"
                                                .into(),
                                        );
                                    } else {
                                        last_action = Some("rename space: no space".into());
                                    }
                                    if app.space_rename.is_none() {
                                        app.rename_return = None;
                                        app.mode_before_prefix = None;
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::SpaceNew => {
                                    // prefix+n names the
                                    // focused thing (refs
                                    // #497, Shawn pick B):
                                    // space row -> space
                                    // label, pane -> pane
                                    // name. Display only,
                                    // identity never
                                    // changes, nothing is
                                    // created.
                                    let mod_input = layout.mod_shown()
                                        && app.focus_pane == FocusPane::Mod
                                        && watcher.node.focused_input_id().is_some();
                                    last_action = Some(if mod_input
                                        || overlays.top_modal().is_some()
                                    {
                                        "prefix+n: mod input/modal owns keys"
                                            .into()
                                    } else {
                                        app.start_focused_rename(&snap)
                                    });
                                    if app.space_rename.is_none() {
                                        app.rename_return = None;
                                        app.mode_before_prefix = None;
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::BookmarkToggle => {
                                    // prefix+Shift+B (refs
                                    // #497 slice 2): bookmark
                                    // focused/shown dir space.
                                    let target = app
                                        .selected_space_row
                                        .clone()
                                        .or_else(|| app.shown_space(&snap));
                                    last_action = Some(match target {
                                        Some(id) => match app.toggle_bookmark(&id) {
                                            Some(now) => {
                                                let rows = app.bookmark_rows();
                                                match args.cfg.persist_bookmarks(&rows) {
                                                    Ok(_) => format!(
                                                        "bookmark {} {}",
                                                        id.label(),
                                                        if now { "saved" } else { "removed (panes keep running)" }
                                                    ),
                                                    Err(e) => format!("bookmark save failed: {e}"),
                                                }
                                            }
                                            None => "bookmark: legacy space has no dir".into(),
                                        },
                                        None => "bookmark: no space".into(),
                                    });
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::NamePicker => {
                                    // prefix+Shift+N name
                                    // picker (refs #497):
                                    // space / pane / tab.
                                    let mod_input = layout.mod_shown()
                                        && app.focus_pane == FocusPane::Mod
                                        && watcher.node.focused_input_id().is_some();
                                    last_action = Some(if mod_input
                                        || overlays.top_modal().is_some()
                                    {
                                        "name picker: mod input/modal owns keys"
                                            .into()
                                    } else {
                                        app.name_picker = Some(0);
                                        "name picker: arrows move, Enter rename, Esc cancel"
                                            .into()
                                    });
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::NewTerminal
                                | config::Action::NewTab
                                | config::Action::NewTabOrStackPane
                                | config::Action::NewStackPane
                                | config::Action::SplitVertical
                                | config::Action::SplitHorizontal => {
                                    // #78 new panes: spawn a shell
                                    // terminal (live: hc run --bg;
                                    // demo: labelled local pane),
                                    // select + focus it; splits
                                    // keep the previous terminal
                                    // visible beside/below it.
                                    // Split tree (#293): no pane
                                    // limit, nothing evicted. A
                                    // split is refused before
                                    // spawning only when it
                                    // cannot render honestly
                                    // (see split_refusal).
                                    // #427 routing: only the
                                    // prefix+c key is context-
                                    // dependent. Stack on (or
                                    // the menu's new-pane-in-
                                    // stack) splits below the
                                    // expanded pane — tree
                                    // order puts the new pane
                                    // right after it, expanded
                                    // + focused, and toggle-off
                                    // shows it below its origin.
                                    // Menu/mod NewTab is always
                                    // a real tab.
                                    // Space stack (refs #556):
                                    // prefix+c / new-pane-in-
                                    // stack spawns in the
                                    // space's directory and
                                    // joins expanded — no tab,
                                    // no split-tree change
                                    // (view-only).
                                    let space_stack_spawn =
                                        app.space_stack.is_some()
                                            && matches!(
                                                action,
                                                config::Action::NewTabOrStackPane
                                                    | config::Action::NewStackPane
                                            );
                                    let (stack_pane, is_new_tab) =
                                        if space_stack_spawn {
                                            (false, false)
                                        } else {
                                            stack_pane_route(&action, app.stack)
                                        };
                                    if stack_pane {
                                        app.stack = true;
                                    }
                                    let dir = match action {
                                        config::Action::SplitVertical => {
                                            Some(SplitDir::Vertical)
                                        }
                                        config::Action::SplitHorizontal => {
                                            Some(SplitDir::Horizontal)
                                        }
                                        _ if stack_pane => {
                                            Some(SplitDir::Horizontal)
                                        }
                                        _ => None,
                                    };
                                    let prev_address =
                                        app.selected_address(&snap);
                                    let refusal = match (dir, &prev_address) {
                                        (Some(d), Some(prev)) => {
                                            let frame = last_frame
                                                .as_ref()
                                                .map(|b| b.area)
                                                .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                            let geo = pane_geometry(
                                                frame, &args.cfg, &layout,
                                            );
                                            split_refusal(
                                                &app,
                                                prev,
                                                d,
                                                geo.output,
                                                args.cfg
                                                    .border_style
                                                    .border_type()
                                                    .is_some(),
                                                &prefix_label(&args.cfg.prefix),
                                            )
                                        }
                                        _ => None,
                                    };
                                    let finish = |app: &mut App,
                                                      snap: &hc::Snapshot,
                                                      idx: usize,
                                                      what: &str|
                                     -> String {
                                        if is_new_tab {
                                            let label = &snap.terminals[idx].label;
                                            let name = label
                                                .split_whitespace()
                                                .find(|w| w.starts_with("shell"))
                                                .or_else(|| label.split_whitespace().next())
                                                .unwrap_or("shell")
                                                .to_string();
                                            app.new_tab(&name, snap);
                                        }
                                        app.selected = idx;
                                        app.enter_type(snap);
                                        if let (Some(d), Some(prev)) =
                                            (dir, &prev_address)
                                        {
                                            // Split the target pane
                                            // in the tree (click-
                                            // ready API); a single
                                            // pane grows a tree.
                                            // Zoom exits so the
                                            // whole tree shows.
                                            let new_addr = snap.terminals[idx]
                                                .address
                                                .clone();
                                            if new_addr != *prev {
                                                match &mut app.split {
                                                    Some(tree) => {
                                                        tree.split(prev, d, &new_addr);
                                                    }
                                                    None => {
                                                        app.split = Some(
                                                            PaneTree::pair(
                                                                prev, d, &new_addr,
                                                            ),
                                                        );
                                                    }
                                                }
                                                app.zoom = None;
                                            }
                                        } else if is_new_tab {
                                            app.split = None;
                                        }
                                        // New terminal alone keeps
                                        // the tree: selection is
                                        // outside it (shown alone)
                                        // until a tree pane is
                                        // reselected.
                                        format!(
                                            "{what}: {} \u{b7} TYPE{}",
                                            snap.terminals[idx].label,
                                            if space_stack_spawn {
                                                " \u{00b7} space stack"
                                            } else if app.stack && dir.is_some() {
                                                " \u{00b7} stacked"
                                            } else {
                                                ""
                                            }
                                        )
                                    };
                                    if refusal.is_none() {
                                        // Split follows the
                                        // visible pane to its
                                        // tab (refs #630); a
                                        // refused split above
                                        // moved nothing.
                                        if let (Some(_), Some(prev)) =
                                            (dir, &prev_address)
                                        {
                                            app.prepare_split(&snap, prev);
                                        }
                                    }
                                    if let Some(msg) = refusal {
                                        // Refused: nothing spawns,
                                        // every pane stays visible.
                                        last_action = Some(msg);
                                    } else if snap.live {
                                        let before: Vec<String> = snap
                                            .terminals
                                            .iter()
                                            .map(|t| t.address.clone())
                                            .collect();
                                        let name =
                                            unique_terminal_name(&snap);
                                        // #427/#459: a new pane
                                        // in this space inherits
                                        // the origin pane's
                                        // recorded cwd and space
                                        // identity (labels), so
                                        // prefix+c / splits / new
                                        // tab stay in the space
                                        // instance. A legacy
                                        // space is adopted into
                                        // an instance first
                                        // (same membership/name).
                                        let origin = snap
                                            .terminals
                                            .get(app.selected)
                                            .cloned();
                                        let origin_cwd = origin
                                            .as_ref()
                                            .and_then(|t| t.root_cwd.clone().or_else(|| t.cwd.clone()))
                                            .filter(|c| {
                                                hc::is_abs_dir(c)
                                                    && !c.chars().any(|ch| ch.is_control())
                                            });
                                        // Space stack spawn lands
                                        // in the space's own dir
                                        // (refs #556), not the
                                        // expanded pane's subdir.
                                        let origin_cwd = if space_stack_spawn {
                                            app.space_stack
                                                .as_ref()
                                                .and_then(|st| st.space.dir.clone())
                                                .filter(|c| {
                                                    hc::is_abs_dir(c)
                                                        && !c.chars().any(|ch| ch.is_control())
                                                })
                                                .or(origin_cwd)
                                        } else {
                                            origin_cwd
                                        };
                                        // Cross-machine origin:
                                        // spawn on its machine
                                        // (--on), never locally
                                        // with a remote cwd.
                                        let origin_machine =
                                            origin_spawn_machine(&snap, origin.as_ref());
                                        let (space_instance, space_name, adopt) =
                                            match &origin {
                                                Some(t) => inherit_space_identity(&snap, t),
                                                None => (
                                                    None,
                                                    "main".to_string(),
                                                    Vec::new(),
                                                ),
                                            };
                                        // Adoption labelling
                                        // (hc label machine/tN
                                        // for a remote legacy
                                        // space) must not block
                                        // the pane the user
                                        // asked for: spawn
                                        // anyway, name the label
                                        // failure in status.
                                        let adopt_err = match &space_instance {
                                            Some(id) => apply_space_labels(
                                                &args.cfg,
                                                &mut snap,
                                                &adopt,
                                                id,
                                                &space_name,
                                            )
                                            .err(),
                                            None => None,
                                        };
                                        // Async spawn behind a
                                        // placeholder pane (refs
                                        // #478): placement now,
                                        // shell when ready; a
                                        // slow shell never blocks
                                        // or gets killed.
                                        let entry = hc::starting_shell_entry(
                                            &name,
                                            origin_cwd.clone(),
                                            origin_machine.clone(),
                                            space_instance.clone(),
                                            Some(space_name.clone()),
                                        );
                                        let placeholder = entry.address.clone();
                                        snap.terminals.push(entry);
                                        let idx = snap.terminals.len() - 1;
                                        let rx = hc::spawn_terminal_async(
                                            args.cfg.hc_path.clone(),
                                            args.cfg.core.clone(),
                                            args.cfg.socket.clone(),
                                            args.cfg.session.clone(),
                                            name.clone(),
                                            origin_machine.clone(),
                                            origin_cwd.clone(),
                                            space_spawn_labels(
                                                &space_instance,
                                                &space_name,
                                            ),
                                        );
                                        let what = if space_stack_spawn {
                                            "new pane in space stack"
                                        } else if is_new_tab {
                                            "new tab"
                                        } else if stack_pane {
                                            "new pane in stack"
                                        } else {
                                            "new terminal"
                                        };
                                        pending_spawns.push(PendingSpawn {
                                            placeholder,
                                            name: name.clone(),
                                            before,
                                            rx: Some(rx),
                                            what: what.into(),
                                            machine: origin_machine.clone(),
                                            started: std::time::Instant::now(),
                                            last_poll: std::time::Instant::now(),
                                        });
                                        let mut msg = finish(&mut app, &snap, idx, what);
                                        msg = format!("{msg} \u{b7} starting shell\u{2026}");
                                        if let Some(e) = &adopt_err {
                                            msg = format!("{msg} \u{b7} space label failed: {e}");
                                        }
                                        last_action = Some(msg);
                                        refresh_split_output(&mut snap, &app);
                                    } else {
                                        // Demo inherits the
                                        // space identity too
                                        // (#459), labelled demo.
                                        let origin = snap.terminals.get(app.selected).cloned();
                                        let (instance, sname, adopt) = match &origin {
                                            Some(t) => inherit_space_identity(&snap, t),
                                            None => (
                                                None,
                                                "main".to_string(),
                                                Vec::new(),
                                            ),
                                        };
                                        if let Some(id) = &instance {
                                            let _ = apply_space_labels(
                                                &args.cfg,
                                                &mut snap,
                                                &adopt,
                                                id,
                                                &sname,
                                            );
                                        }
                                        let demo_cwd = if space_stack_spawn {
                                            app.space_stack
                                                .as_ref()
                                                .and_then(|st| st.space.dir.clone())
                                                .or_else(|| {
                                                    origin.as_ref().and_then(|t| {
                                                        t.root_cwd.clone().or_else(|| t.cwd.clone())
                                                    })
                                                })
                                        } else {
                                            origin.as_ref().and_then(|t| t.root_cwd.clone().or_else(|| t.cwd.clone()))
                                        };
                                        let demo_machine =
                                            origin_spawn_machine(&snap, origin.as_ref());
                                        let idx = demo_new_terminal_in(
                                            &mut snap,
                                            demo_cwd,
                                            demo_machine,
                                            instance,
                                            Some(sname),
                                        );
                                        last_action = Some(finish(
                                            &mut app,
                                            &snap,
                                            idx,
                                            if space_stack_spawn {
                                                "new demo pane in space stack"
                                            } else if is_new_tab {
                                                "new demo tab"
                                            } else if stack_pane {
                                                "new demo pane in stack"
                                            } else {
                                                "new demo terminal"
                                            },
                                        ));
                                    }
                                    watcher.set_data(herdr_data(
                                        &snap, &app, &args,
                                    ));
                                }
                                config::Action::Disabled => {
                                    last_action =
                                        Some("disabled (your binding)".into());
                                }
                                config::Action::Draft(draft) => {
                                    if !app.typing(&snap) {
                                        last_action = Some(
                                            "COMMAND: draft keys need TYPE (i type)".into(),
                                        );
                                    } else {
                                    // send: draft-editor mapping
                                    // until raw attach. Submit
                                    // reuses the Enter path by
                                    // synthesizing it below via
                                    // draft_submit flag handling:
                                    // here we only edit the draft.
                                    use config::DraftAction as D;
                                    match draft {
                                        D::WordDeleteBefore => app.delete_word_before(),
                                        D::WordLeft => app.move_word(false),
                                        D::WordRight => app.move_word(true),
                                        D::WordDeleteAfter => app.delete_word_after(),
                                        D::Home => app.cursor_home(),
                                        D::End => app.cursor_end(),
                                        D::KillLine => app.kill_line(),
                                        D::KillToEnd => app.kill_to_end(),
                                        D::Backspace => app.backspace(),
                                        D::Delete => app.delete(),
                                        D::Left => app.move_cursor(-1),
                                        D::Right => app.move_cursor(1),
                                        D::Insert(text) => {
                                            for c in text.chars() {
                                                app.type_char(c);
                                            }
                                        }
                                        D::Submit => {
                                            if app
                                                .selected_address(&snap)
                                                .is_some_and(|a| hc::is_pending_address(&a))
                                            {
                                                last_action = Some(
                                                    "starting shell\u{2026} \u{2014} draft kept, not sent".into(),
                                                );
                                            } else if let Some(pin) = app.pin_unavailable(&snap) {
                                                // Keep the draft;
                                                // never send it to
                                                // the fallback pane.
                                                last_action = Some(format!(
                                                    "{}\u{b7}{} unavailable \u{2014} draft kept, not sent",
                                                    pin.machine, pin.name
                                                ));
                                            } else if let Some(line) = app.submit() {
                                                if snap.live {
                                                    if let (Some(socket), Some(address)) = (
                                                        snap.socket.clone(),
                                                        app.selected_address(&snap),
                                                    ) {
                                                        last_action = Some(format!("sending to {address}…"));
                                                        let tx = send_tx.clone();
                                                        std::thread::spawn(move || {
                                                            let msg = match hc::send_line(&socket, &address, &line) {
                                                                Ok(()) => format!("sent to {address}"),
                                                                Err(e) => format!("send failed: {e}"),
                                                            };
                                                            let _ = tx.send(msg);
                                                        });
                                                        }
                                                    } else {
                                                        demo_echo(&mut snap, app.selected, &line);
                                                        watcher.set_data(herdr_data(
                                                            &snap, &app, &args,
                                                        ));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    }
                                config::Action::Mod(name) => {
                                    // Mod-registered named
                                    // action (herdr.action):
                                    // dispatch like a click. A
                                    // closed mod (#195) gets none.
                                    if layout.mod_dock == ModDock::Hidden {
                                        last_action = Some(format!(
                                            "mod closed — {name} not dispatched ({} m opens a mod)",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                    } else if !watcher.click(&name) {
                                        last_action = Some(format!(
                                            "unsupported: {name} (mod registered no handler)"
                                        ));
                                    } else {
                                        let (msg, quit_effect) =
                                            handle_effects!(
                                            watcher
                                                .take_effects()
                                                .into_iter()
                                                .map(|e| (None::<String>, e))
                                                .collect::<Vec<_>>()
                                        );
                                        quit = quit_effect;
                                        if let Some(msg) = msg {
                                            last_action = Some(msg);
                                        }
                                    }
                                }
                                config::Action::RunCommand(cmd, args_json) => {
                                    // herdr.run dispatch (refs #424):
                                    // upstream semantics — failures
                                    // are status/toast, never fake.
                                    let v: serde_json::Value =
                                        serde_json::from_str(&args_json)
                                            .unwrap_or(serde_json::Value::Null);
                                    let obj = v.as_object();
                                    let get_s = |k: &str| -> Option<String> {
                                        obj.and_then(|o| o.get(k))
                                            .and_then(|x| x.as_str())
                                            .map(str::to_string)
                                            .filter(|s| !s.trim().is_empty())
                                    };
                                    let get_i = |k: &str| -> Option<i64> {
                                        obj.and_then(|o| o.get(k)).and_then(|x| x.as_i64())
                                    };
                                    let get_b = |k: &str| -> Option<bool> {
                                        obj.and_then(|o| o.get(k)).and_then(|x| x.as_bool())
                                    };
                                    let has = |k: &str| -> bool {
                                        obj.is_some_and(|o| o.get(k).is_some_and(|x| !x.is_null()))
                                    };
                                    let fail = |cmd: &str, why: String| -> String {
                                        format!("{cmd} failed: {why}")
                                    };
                                    // Resolve terminal by address,
                                    // label, or 1-based index string.
                                    let resolve_term =
                                        |snap: &hc::Snapshot, id: &str| -> Option<usize> {
                                            snap.terminals
                                                .iter()
                                                .position(|t| t.address == id)
                                                .or_else(|| {
                                                    snap.terminals.iter().position(|t| {
                                                        t.label == id
                                                            || t.label
                                                                .split_whitespace()
                                                                .any(|w| w == id)
                                                    })
                                                })
                                                .or_else(|| {
                                                    id.parse::<usize>()
                                                        .ok()
                                                        .filter(|i| {
                                                            *i >= 1 && *i <= snap.terminals.len()
                                                        })
                                                        .map(|i| i - 1)
                                                })
                                        };
                                    let mut msg: Option<String> = None;
                                    match cmd.as_str() {
                                        "app.help" => {
                                            pending_actions.push_back(config::Action::Help);
                                        }
                                        "window.close" | "app.quit" => quit = true,
                                        "app.palette" => {
                                            pending_actions.push_back(config::Action::Menu);
                                        }
                                        "app.feedback" => {
                                            if has("message") || has("from") {
                                                msg = Some(fail(&cmd, "message/from draft args unsupported in herdr-rtui; opening report issue".into()));
                                            }
                                            pending_actions.push_back(config::Action::ReportIssue);
                                        }
                                        "app.theme" => {
                                            match get_s("name") {
                                                None => msg = Some(fail(&cmd, "app.theme needs name".into())),
                                                Some(n) => match args.cfg.apply_theme(&n) {
                                                    Ok(()) => msg = Some(format!("theme: {n}")),
                                                    Err(e) => msg = Some(fail(&cmd, e)),
                                                },
                                            }
                                        }
                                        "layout.switch" => {
                                            pending_actions.push_back(
                                                config::Action::LayoutSwitch(get_s("name")));
                                        }
                                        "layout.toggle" | "layout.show" | "layout.hide" => {
                                            match get_s("id") {
                                                Some(id) if id.starts_with("sidebar") => {
                                                    let want = match cmd.as_str() {
                                                        "layout.show" => Some(true),
                                                        "layout.hide" => Some(false),
                                                        _ => None,
                                                    };
                                                    match want {
                                                        Some(w) if args.cfg.sidebar_visible == w => {
                                                            msg = Some(format!("sidebar already {}", if w { "shown" } else { "hidden" }));
                                                        }
                                                        _ => pending_actions.push_back(config::Action::ToggleSidebar),
                                                    }
                                                }
                                                Some(id) => msg = Some(fail(&cmd, format!("layout node {id:?} unsupported in herdr-rtui (sidebar only)"))),
                                                None => msg = Some(fail(&cmd, format!("{cmd} needs id"))),
                                            }
                                        }
                                        "layout.resize" => {
                                            match get_s("id") {
                                                Some(id) if id.starts_with("sidebar") => {
                                                    if has("weight") {
                                                        msg = Some(fail(&cmd, "weight unsupported; use px".into()));
                                                    } else if let Some(px) = get_i("px") {
                                                        // px -> cells approx 8px/cell.
                                                        let cells = ((px + 4) / 8).clamp(16, 60) as u16;
                                                        args.cfg.sidebar_width = cells;
                                                        args.cfg.sidebar_visible = true;
                                                        msg = Some(format!("sidebar width {cells} cells (approx from {px}px)"));
                                                    } else {
                                                        msg = Some(fail(&cmd, "layout.resize needs px".into()));
                                                    }
                                                }
                                                Some(id) => msg = Some(fail(&cmd, format!("layout node {id:?} unsupported (sidebar only)"))),
                                                None => msg = Some(fail(&cmd, "layout.resize needs id".into())),
                                            }
                                        }
                                        "space.next" => pending_actions.push_back(config::Action::SpaceNext),
                                        "space.prev" => pending_actions.push_back(config::Action::SpacePrev),
                                        "tab.next" => pending_actions.push_back(config::Action::TabNext),
                                        "tab.prev" => pending_actions.push_back(config::Action::TabPrev),
                                        "stack.next" => pending_actions.push_back(config::Action::StackNext),
                                        "debug.toggle" | "debug_overlay" => pending_actions.push_back(config::Action::DebugToggle),
                                        "stack.prev" => pending_actions.push_back(config::Action::StackPrev),
                                        "blocked.next" => pending_actions.push_back(config::Action::BlockedNext),
                                        "machine.next" => pending_actions.push_back(config::Action::MachineNext),
                                        "machine.prev" => pending_actions.push_back(config::Action::MachinePrev),
                                        "blocked.prev" => pending_actions.push_back(config::Action::BlockedPrev),
                                        "agent.next" => pending_actions.push_back(config::Action::SelectNext),
                                        "agent.prev" => pending_actions.push_back(config::Action::SelectPrev),
                                        "agent.select" => match get_i("index") {
                                            Some(i) if i >= 1 => pending_actions
                                                .push_back(config::Action::SelectIndex((i - 1) as usize)),
                                            _ => msg = Some(fail(&cmd, "agent.select needs index >= 1".into())),
                                        },
                                        "space.select" => {
                                            if let Some(i) = get_i("index") {
                                                if i >= 1 {
                                                    pending_actions.push_back(config::Action::SpaceSelect((i - 1) as usize));
                                                } else {
                                                    msg = Some(fail(&cmd, "index must be >= 1".into()));
                                                }
                                            } else if let Some(id) = get_s("id") {
                                                let spaces: Vec<SpaceId> = {
                                                    let mut seen: Vec<SpaceId> = Vec::new();
                                                    for t in &snap.terminals {
                                                        let sid = terminal_space_id(&snap, t);
                                                        if !seen.contains(&sid) { seen.push(sid); }
                                                    }
                                                    seen
                                                };
                                                let found = spaces.iter().find(|s| {
                                                    s.key() == id || s.name == id
                                                }).cloned();
                                                match found {
                                                    Some(sid) => {
                                                        if app.select_space(&snap, &sid).is_some() {
                                                            app.land_command(&snap);
                                                            refresh_output(&mut snap, app.selected);
                                                            msg = Some(format!("space: {}", sid.label()));
                                                        } else {
                                                            msg = Some(fail(&cmd, format!("space {id:?} has no selectable terminal")));
                                                        }
                                                    }
                                                    None => msg = Some(fail(&cmd, format!("unknown space {id:?}"))),
                                                }
                                            } else {
                                                msg = Some(fail(&cmd, "space.select needs index or id".into()));
                                            }
                                        }
                                        "tab.select" => {
                                            if let Some(i) = get_i("index") {
                                                if i >= 1 {
                                                    pending_actions.push_back(config::Action::TabSelect((i - 1) as usize));
                                                } else {
                                                    msg = Some(fail(&cmd, "index must be >= 1".into()));
                                                }
                                            } else if let Some(id) = get_s("id") {
                                                // Synthesized tab id = terminal
                                                // index+1 (loader tabs()).
                                                match resolve_term(&snap, &id) {
                                                    Some(idx) => {
                                                        app.selected = idx;
                                                        app.land_command(&snap);
                                                        refresh_output(&mut snap, app.selected);
                                                        msg = Some(format!("tab: {}", snap.terminals[idx].label));
                                                    }
                                                    None => msg = Some(fail(&cmd, format!("unknown tab {id:?}"))),
                                                }
                                            } else {
                                                msg = Some(fail(&cmd, "tab.select needs index or id".into()));
                                            }
                                        }
                                        "pane.focus" | "agent.focus" | "terminal.peek" => {
                                            let id = get_s("terminal").or_else(|| get_s("pane"));
                                            match id {
                                                None if cmd == "pane.focus" => {
                                                    pending_actions.push_back(config::Action::Focus);
                                                }
                                                None => msg = Some(fail(&cmd, format!("{cmd} needs terminal"))),
                                                Some(id) => match resolve_term(&snap, &id) {
                                                    Some(idx) => {
                                                        app.selected = idx;
                                                        app.force_leave_pin_tab(&snap);
                                                        app.land_command(&snap);
                                                        refresh_output(&mut snap, app.selected);
                                                        msg = Some(format!(
                                                            "{}: {} (approx: focus, no peek overlay)",
                                                            cmd, snap.terminals[idx].label));
                                                    }
                                                    None => msg = Some(fail(&cmd, format!("unknown terminal {id:?}"))),
                                                },
                                            }
                                        }
                                        "pane.go" => match get_s("direction").as_deref() {
                                            Some("left") => pending_actions.push_back(config::Action::FocusLeft),
                                            Some("down") => pending_actions.push_back(config::Action::FocusDown),
                                            Some("up") => pending_actions.push_back(config::Action::FocusUp),
                                            Some("right") => pending_actions.push_back(config::Action::FocusRight),
                                            _ => msg = Some(fail(&cmd, "pane.go needs direction left|down|up|right".into())),
                                        },
                                        "pane.zoom" => {
                                            match get_s("pane") {
                                                None => pending_actions.push_back(config::Action::ZoomToggle),
                                                Some(id) => match resolve_term(&snap, &id) {
                                                    Some(idx) if idx == app.selected => {
                                                        pending_actions.push_back(config::Action::ZoomToggle);
                                                    }
                                                    Some(_) => msg = Some(fail(&cmd, "pane.zoom pane arg must be the selected pane in herdr-rtui".into())),
                                                    None => msg = Some(fail(&cmd, format!("unknown pane {id:?}"))),
                                                },
                                            }
                                        }
                                        "tab.close" | "pane.close" => {
                                            if has("id") || has("pane") {
                                                let id = get_s("id").or_else(|| get_s("pane")).unwrap_or_default();
                                                match resolve_term(&snap, &id) {
                                                    Some(idx) => {
                                                        app.selected = idx;
                                                        pending_actions.push_back(config::Action::CloseTab);
                                                        msg = Some("close: view only, terminal keeps running (approx)".into());
                                                    }
                                                    None => msg = Some(fail(&cmd, format!("unknown id {id:?}"))),
                                                }
                                            } else {
                                                pending_actions.push_back(config::Action::CloseTab);
                                                msg = Some("close: view only, terminal keeps running (approx)".into());
                                            }
                                        }
                                        "tab.rename" => {
                                            match get_s("name") {
                                                None => msg = Some(fail(&cmd, "tab.rename without name prompts upstream; no prompt in herdr-rtui — pass name".into())),
                                                Some(n) => {
                                                    let idx = match get_s("id") {
                                                        Some(id) => id.parse::<usize>().ok()
                                                            .filter(|i| *i >= 1 && *i <= app.tabs.len())
                                                            .map(|i| i - 1),
                                                        None => Some(app.active_tab),
                                                    };
                                                    match idx {
                                                        Some(i) if is_main_anchor(&app.tabs[i]) => {
                                                            msg = Some(fail(&cmd, "main tab keeps its name — it is the anchor".into()));
                                                        }
                                                        Some(i) if n.trim() == "main"
                                                            && app.tabs[i].pin.is_none()
                                                            && !app.tabs[i].flagged =>
                                                        {
                                                            msg = Some(fail(&cmd, "tab name kept: \u{201c}main\u{201d} is the anchor tab — pick another name (flagged/pin tabs may use it)".into()));
                                                        }
                                                        Some(i) => {
                                                            app.tabs[i].name = n.clone();
                                                            msg = Some(format!("tab renamed: {n} (local)"));
                                                        }
                                                        None => msg = Some(fail(&cmd, "unknown tab id".into())),
                                                    }
                                                }
                                            }
                                        }
                                        "tab.move" => {
                                            let cur = app.active_tab;
                                            let target = if let Some(i) = get_i("index") {
                                                if i >= 1 { Some((i - 1) as usize) } else { None }
                                            } else if let Some(by) = get_i("by") {
                                                let n = app.tabs.len() as i64;
                                                if n > 0 {
                                                    Some(((cur as i64 + by).rem_euclid(n)) as usize)
                                                } else { None }
                                            } else { None };
                                            match target {
                                                Some(t) if t < app.tabs.len() => {
                                                    let tab = app.tabs.remove(cur);
                                                    app.tabs.insert(t, tab);
                                                    app.active_tab = t;
                                                    app.reorder_tabs();
                                                    msg = Some(format!("tab moved: {}", app.tab_label()));
                                                }
                                                _ => msg = Some(fail(&cmd, "tab.move needs index>=1 or by, within range".into())),
                                            }
                                        }
                                        "terminal.pin" => {
                                            match (get_s("terminal"), get_b("pinned")) {
                                                (Some(id), Some(pinned)) => match resolve_term(&snap, &id) {
                                                    Some(idx) => {
                                                        app.selected = idx;
                                                        let is_pinned = app.tabs.iter().any(|t| {
                                                            t.pin.as_ref().is_some_and(|p| {
                                                                p.address == snap.terminals[idx].address
                                                            })
                                                        });
                                                        if is_pinned == pinned {
                                                            msg = Some(format!("terminal.pin: already {} (local pin approx)",
                                                                if pinned { "pinned" } else { "unpinned" }));
                                                        } else {
                                                            let m = app.toggle_pin(&snap);
                                                            let _ = args.cfg.persist_pinned_tabs(&app.pinned_tabs());
                                                            msg = Some(format!("{m} (local pin approx)"));
                                                        }
                                                    }
                                                    None => msg = Some(fail(&cmd, format!("unknown terminal {id:?}"))),
                                                },
                                                _ => msg = Some(fail(&cmd, "terminal.pin needs terminal + pinned".into())),
                                            }
                                        }
                                        "terminal.kill" => {
                                            match get_s("terminal") {
                                                None => msg = Some(fail(&cmd, "terminal.kill needs terminal".into())),
                                                Some(id) => {
                                                    let addr = resolve_term(&snap, &id)
                                                        .map(|i| snap.terminals[i].address.clone())
                                                        .unwrap_or(id);
                                                    if hc::is_pending_address(&addr) {
                                                        msg = Some(fail(&cmd, "terminal still starting \u{2014} nothing to kill yet".into()));
                                                    } else if !snap.live {
                                                        msg = Some(fail(&cmd, "demo: no live hc, nothing killed".into()));
                                                    } else {
                                                        match hc::kill_terminal(
                                                            args.cfg.hc_path.as_deref(),
                                                            args.cfg.core.as_deref(),
                                                            args.cfg.socket.as_deref(),
                                                            args.cfg.session.as_deref(),
                                                            &addr,
                                                        ) {
                                                            Ok(()) => {
                                                                refresh_all!();
                                                                msg = Some(format!("terminal killed: {addr}"));
                                                            }
                                                            Err(e) => msg = Some(fail(&cmd, e)),
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        "mod.open" => {
                                            match get_s("name") {
                                                None => msg = Some(fail(&cmd, "mod.open needs name".into())),
                                                Some(n) => {
                                                    // Open-only (Q3): overlay spec
                                                    // like openOverlay{mod}.
                                                    let spec = serde_json::json!({"mod": n}).to_string();
                                                    let oid = format!("run-mod-{n}");
                                                    match overlays.open_from_spec(
                                                        oid, &spec,
                                                        &herdr_data(&snap, &app, &args),
                                                        &args.cfg,
                                                    ) {
                                                        Ok(m) => msg = Some(m),
                                                        Err(e) => msg = Some(fail(&cmd, e)),
                                                    }
                                                }
                                            }
                                        }
                                        "overlay.close" => {
                                            match get_s("id") {
                                                Some(id) => {
                                                    if overlays.close(&id).is_some() {
                                                        msg = Some(format!("overlay closed: {id}"));
                                                    } else {
                                                        msg = Some(fail(&cmd, format!("unknown overlay {id:?}")));
                                                    }
                                                }
                                                None => match overlays.esc_close() {
                                                    Some(m) => msg = Some(m),
                                                    None => msg = Some(fail(&cmd, "no overlay open".into())),
                                                },
                                            }
                                        }
                                        "space.new" | "tab.new" | "terminal.open" | "pane.split" => {
                                            // Spawn family (approx model).
                                            let unsupported_args: Vec<&str> = ["mod", "props", "space"]
                                                .into_iter().filter(|k| has(k)).collect();
                                            if !unsupported_args.is_empty() {
                                                msg = Some(fail(&cmd, format!(
                                                    "unsupported arg(s) {} in herdr-rtui",
                                                    unsupported_args.join(", "))));
                                            } else if has("task") && !has("argv") {
                                                msg = Some(fail(&cmd, "task without argv unsupported".into()));
                                            } else {
                                                let direction = get_s("direction");
                                                let place = get_s("place");
                                                let split_dir = if cmd == "pane.split" {
                                                    match direction.as_deref() {
                                                        Some("right") => Some(SplitDir::Vertical),
                                                        Some("down") => Some(SplitDir::Horizontal),
                                                        _ => None,
                                                    }
                                                } else if cmd == "terminal.open" {
                                                    match place.as_deref() {
                                                        None | Some("tab") => None,
                                                        Some("right") => Some(SplitDir::Vertical),
                                                        Some("down") => Some(SplitDir::Horizontal),
                                                        Some(_) => None,
                                                    }
                                                } else { None };
                                                let bad_place = (cmd == "pane.split" && split_dir.is_none())
                                                    || (cmd == "terminal.open" && place.is_some()
                                                        && !matches!(place.as_deref(), Some("tab" | "right" | "down")));
                                                if bad_place {
                                                    msg = Some(fail(&cmd, "needs direction/place right|down (tab for terminal.open)".into()));
                                                } else if split_dir.is_some()
                                                    && app.space_stack.is_some()
                                                {
                                                    // View-only (refs
                                                    // #556): mod
                                                    // pane.split /
                                                    // split-placed
                                                    // terminal.open
                                                    // must not mutate
                                                    // the tab tree
                                                    // while stacked.
                                                    msg = Some(fail(
                                                        &cmd,
                                                        space_stack_view_only_refusal(),
                                                    ));
                                                } else if has("pane") && get_s("pane")
                                                    .and_then(|id| resolve_term(&snap, &id))
                                                    .is_none() {
                                                    msg = Some(fail(&cmd, "unknown pane".into()));
                                                } else if let Some(refusal) = split_dir.and_then(|d| {
                                                    // Same honest
                                                    // refusal as keys
                                                    // (refs #630):
                                                    // size/no-area
                                                    // before spawn;
                                                    // outside-tree
                                                    // follows the
                                                    // pane to its tab.
                                                    let target = get_s("pane")
                                                        .and_then(|id| resolve_term(&snap, &id))
                                                        .and_then(|i| snap.terminals.get(i))
                                                        .map(|t| t.address.clone())
                                                        .or_else(|| app.selected_address(&snap))?;
                                                    let frame = last_frame
                                                        .as_ref()
                                                        .map(|b| b.area)
                                                        .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                                    let geo = pane_geometry(frame, &args.cfg, &layout);
                                                    split_refusal(
                                                        &app,
                                                        &target,
                                                        d,
                                                        geo.output,
                                                        args.cfg.border_style.border_type().is_some(),
                                                        &prefix_label(&args.cfg.prefix),
                                                    )
                                                }) {
                                                    msg = Some(fail(&cmd, refusal));
                                                } else {
                                                    if let Some(id) = get_s("pane") {
                                                        if let Some(idx) = resolve_term(&snap, &id) {
                                                            app.selected = idx;
                                                        }
                                                    }
                                                    let focus = get_b("focus").unwrap_or(true);
                                                    let prev_address = app.selected_address(&snap);
                                                    let argv: Vec<String> = obj
                                                        .and_then(|o| o.get("argv"))
                                                        .and_then(|a| a.as_array())
                                                        .map(|a| a.iter()
                                                            .filter_map(|x| x.as_str().map(str::to_string))
                                                            .collect())
                                                        .unwrap_or_default();
                                                    let argv_bad = has("argv") && (argv.is_empty()
                                                        || obj.and_then(|o| o.get("argv"))
                                                            .and_then(|a| a.as_array())
                                                            .is_some_and(|a| a.len() != argv.len()));
                                                    if argv_bad {
                                                        msg = Some(fail(&cmd, "argv must be a non-empty string array".into()));
                                                    } else {
                                                        let mut argv = argv;
                                                        if let Some(task) = get_s("task") {
                                                            argv.push(task);
                                                        }
                                                        let name = get_s("name")
                                                            .or_else(|| get_s("tab"))
                                                            .unwrap_or_else(|| unique_terminal_name(&snap));
                                                        // #459: space.new
                                                        // is a new instance
                                                        // at folder/origin
                                                        // path; the rest
                                                        // inherit the
                                                        // origin space.
                                                        // No explicit
                                                        // machine: inherit
                                                        // the origin
                                                        // pane's machine
                                                        // too, so a split
                                                        // from a remote
                                                        // pane lands there
                                                        // (explicit
                                                        // "local" opts out).
                                                        let origin = snap.terminals
                                                            .get(app.selected).cloned();
                                                        let origin_machine =
                                                            origin_spawn_machine(&snap, origin.as_ref());
                                                        let machine = run_spawn_machine(
                                                            get_s("machine").as_deref(),
                                                            origin_machine.as_deref(),
                                                        );
                                                        // Inherit the
                                                        // origin cwd only
                                                        // when spawning
                                                        // on its machine;
                                                        // a remote path
                                                        // passed locally
                                                        // (or to another
                                                        // machine) is a
                                                        // spawn failure.
                                                        let folder = get_s("folder").or_else(|| {
                                                            (machine == origin_machine).then(|| {
                                                                origin.as_ref()
                                                                    .and_then(|t| t.root_cwd.clone().or_else(|| t.cwd.clone()))
                                                                    .filter(|c| {
                                                                        hc::is_abs_dir(c)
                                                                            && !c.chars().any(|ch| {
                                                                                ch.is_control()
                                                                            })
                                                                    })
                                                            }).flatten()
                                                        });
                                                        let (space_instance, space_name, adopt) =
                                                            if cmd == "space.new" {
                                                                // Dir space
                                                                // (refs #497):
                                                                // the folder
                                                                // IS the space.
                                                                (
                                                                    None,
                                                                    space_default_name(folder.as_deref()),
                                                                    Vec::new(),
                                                                )
                                                            } else {
                                                                match &origin {
                                                                    Some(t) => inherit_space_identity(&snap, t),
                                                                    None => (
                                                                        None,
                                                                        "main".to_string(),
                                                                        Vec::new(),
                                                                    ),
                                                                }
                                                            };
                                                        // Adoption label
                                                        // failure never
                                                        // blocks the spawn
                                                        // and never stays
                                                        // silent.
                                                        let adopt_err = match &space_instance {
                                                            Some(id) => apply_space_labels(
                                                                &args.cfg, &mut snap, &adopt,
                                                                id, &space_name,
                                                            )
                                                            .err(),
                                                            None => None,
                                                        };
                                                        // Async spawn
                                                        // behind a
                                                        // placeholder
                                                        // (refs #478):
                                                        // same unbounded
                                                        // spawn command,
                                                        // never freezing
                                                        // the UI.
                                                        let idx = if snap.live {
                                                            let before: Vec<String> = snap.terminals.iter()
                                                                .map(|t| t.address.clone()).collect();
                                                            let line = if argv.is_empty() {
                                                                "starting shell\u{2026}".to_string()
                                                            } else {
                                                                format!("starting {name}\u{2026}")
                                                            };
                                                            let entry = hc::starting_entry(
                                                                &name,
                                                                &line,
                                                                folder.clone(),
                                                                machine.clone(),
                                                                space_instance.clone(),
                                                                Some(space_name.clone()),
                                                            );
                                                            let placeholder = entry.address.clone();
                                                            snap.terminals.push(entry);
                                                            let rx = hc::spawn_terminal_cmd_async(
                                                                args.cfg.hc_path.clone(),
                                                                args.cfg.core.clone(),
                                                                args.cfg.socket.clone(),
                                                                args.cfg.session.clone(),
                                                                name.clone(),
                                                                machine.clone(),
                                                                folder.clone(),
                                                                argv.clone(),
                                                                space_spawn_labels(&space_instance, &space_name),
                                                            );
                                                            pending_spawns.push(PendingSpawn {
                                                                placeholder,
                                                                name: name.clone(),
                                                                before,
                                                                rx: Some(rx),
                                                                what: cmd.clone(),
                                                                machine: machine.clone(),
                                                                started: std::time::Instant::now(),
                                                                last_poll: std::time::Instant::now(),
                                                            });
                                                            Some(snap.terminals.len() - 1)
                                                        } else {
                                                            Some(demo_new_terminal_in(
                                                                &mut snap,
                                                                folder.clone(),
                                                                machine.clone(),
                                                                space_instance.clone(),
                                                                Some(space_name.clone()),
                                                            ))
                                                        };
                                                        if let Some(idx) = idx {
                                                            if run_spawn_opens_new_tab(&cmd, split_dir.is_some()) {
                                                                app.new_tab(&name, &snap);
                                                                app.split = None;
                                                            }
                                                            if let (Some(d), Some(prev)) = (split_dir, &prev_address) {
                                                                // Split follows
                                                                // the pane to
                                                                // its tab
                                                                // (refs #630).
                                                                app.prepare_split(&snap, prev);
                                                                let new_addr = snap.terminals[idx].address.clone();
                                                                if new_addr != *prev {
                                                                    match &mut app.split {
                                                                        Some(tree) => { tree.split(prev, d, &new_addr); }
                                                                        None => app.split = Some(PaneTree::pair(prev, d, &new_addr)),
                                                                    }
                                                                    app.zoom = None;
                                                                }
                                                            }
                                                            if focus {
                                                                app.selected = idx;
                                                                app.enter_type(&snap);
                                                            }
                                                            refresh_output(&mut snap, app.selected);
                                                            refresh_split_output(&mut snap, &app);
                                                            msg = Some(format!(
                                                                "{cmd}: {} (approx{}{})",
                                                                snap.terminals[idx].label,
                                                                if snap.live { ", starting" } else { ", demo" },
                                                                adopt_err
                                                                    .as_deref()
                                                                    .map(|e| format!(
                                                                        "; space label failed: {e}"
                                                                    ))
                                                                    .unwrap_or_default()));
                                                        } else if msg.is_none() {
                                                            msg = Some(format!(
                                                                "{cmd}: spawned {name}{}, not listed yet — press r{}",
                                                                machine
                                                                    .as_deref()
                                                                    .map(|m| format!(" on {m}"))
                                                                    .unwrap_or_default(),
                                                                adopt_err
                                                                    .as_deref()
                                                                    .map(|e| format!(
                                                                        "; space label failed: {e}"
                                                                    ))
                                                                    .unwrap_or_default()));
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        _ => {
                                            msg = Some(fail(&cmd,
                                                "unsupported in herdr-rtui (see docs/mod-compat.md)".into()));
                                        }
                                    }
                                    if let Some(m) = msg {
                                        last_action = Some(m);
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::Unsupported(name) => {
                                    last_action =
                                        Some(format!("unsupported: {name}"));
                                }
                            }
                            // Modal landing (refs #525):
                            // navigation/close/overlay/view
                            // actions stay COMMAND; spawn,
                            // picker, rename, TYPE routes
                            // set their own landing.
                            mode_after_action(
                                &action_for_mode,
                                &mut app,
                                &snap,
                            );
                            if !matches!(
                                action_for_mode,
                                config::Action::SpaceNew
                                    | config::Action::SpaceRename
                                    | config::Action::NamePicker
                            ) || app.space_rename.is_none()
                                && app.name_picker.is_none()
                            {
                                app.mode_before_prefix = None;
                            }
                        }
                        if quit {
                            break;
                        }
                        // Built-in Alt guards (refs #452):
                        // a binding/prefix that consumed the
                        // key wins, a modal overlay wins, and
                        // a focused mod Input owns its keys.
                        // Locked/help/picker/menu/overlay
                        // Input already continued above.
                        let mod_input_focused = layout.mod_shown()
                            && app.focus_pane == FocusPane::Mod
                            && watcher.node.focused_input_id().is_some();
                        let builtin_alt_allowed = !consumed
                            && !app.prefix_pending
                            && overlays.top_modal().is_none()
                            && !mod_input_focused;
                        if builtin_alt_allowed && alt_page(&key) && app.typing(&snap) {
                            // Alt+PgUp/PgDn removed as builtin:
                            // program's chord, no hint.
                            if attach_focused {
                                if let Some((handle, grid)) = &mut attach_state {
                                    grid.reset_scroll();
                                    if let Some(bytes) = attach::key_to_bytes(
                                        &key,
                                        grid.application_cursor(),
                                    ) {
                                        handle.send(bytes);
                                    }
                                }
                            } else if let Some(name) = hc_key_name(&key) {
                                let msg = dispatch_program_keys(
                                    &snap,
                                    &app,
                                    vec![name],
                                    &send_tx,
                                );
                                if msg.contains("not delivered") {
                                    last_action = Some(msg);
                                }
                            }
                        } else if builtin_alt_allowed
                            && key.code == KeyCode::Char('j')
                            && key.modifiers == KeyModifiers::CONTROL
                            && !blocked_indices(&snap).is_empty()
                        {
                            // Ctrl+j blocked next (refs #452
                            // follow-up): intercepted only
                            // while someone is blocked;
                            // otherwise it is the program's
                            // (newline). keys.json ctrl-j
                            // binding/disabled wins above
                            // via consumed.
                            if let Some(msg) = apply_direction_action(
                                &config::Action::BlockedNext,
                                &mut app,
                                &snap,
                            ) {
                                refresh_output(&mut snap, app.selected);
                                refresh_split_output(&mut snap, &app);
                                watcher.set_data(herdr_data(&snap, &app, &args));
                                last_action = Some(msg);
                            }
                        } else if builtin_alt_allowed
                            && key.code == KeyCode::Char('j')
                            && key.modifiers == KeyModifiers::CONTROL
                            && !app.typing(&snap)
                        {
                            last_action = Some(
                                "COMMAND: nobody blocked \u{2014} i type".into(),
                            );
                        } else if builtin_alt_allowed && alt_digit(&key).is_some()
                        {
                            let idx = alt_digit(&key).unwrap();
                            match tab_index_for_number(&app, idx) {
                                Some(i) if app.switch_tab(i, &snap) => {
                                    app.land_command(&snap);
                                    refresh_output(&mut snap, app.selected);
                                    refresh_split_output(&mut snap, &app);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                    last_action = Some(app.tab_switch_label());
                                }
                                // Active tab, selection
                                // already inside: honest
                                // no-op, not "no tab"
                                // (refs #639).
                                Some(_) => {
                                    last_action = Some(format!(
                                        "{} \u{2014} already active",
                                        app.tab_label()
                                    ));
                                }
                                None => {
                                    last_action =
                                        Some(format!("no tab {}", idx + 1));
                                }
                            }
                        } else if builtin_alt_allowed && alt_shift_digit(&key).is_some()
                        {
                            // Alt+Shift+1..9 switch
                            // machine; terminal/WM may eat
                            // it — fallback prefix+m cycles.
                            let idx = alt_shift_digit(&key).unwrap();
                            match app.switch_machine(&snap, idx) {
                                Some(label) => {
                                    app.enter_command(&snap);
                                    refresh_output(&mut snap, app.selected);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                    last_action = Some(format!(
                                        "machine {label} \u{2014} j/k panes \u{b7} Enter TYPE"
                                    ));
                                }
                                None => {
                                    last_action = Some(format!(
                                        "no machine {} (prefix+m cycles machines)",
                                        idx + 1
                                    ));
                                }
                            }
                        } else if builtin_alt_allowed
                            && alt_direction(&key).is_some()
                        {
                            // Alt direction scheme (refs
                            // #452). Nothing to switch ->
                            // the chord passes to the
                            // program untouched from Pane
                            // focus (raw attach bytes, else
                            // terminal.keys by real name);
                            // from Sidebar/Mod it is
                            // consumed with a hint, never
                            // run as its plain key.
                            let dir = alt_direction(&key).unwrap();
                            match alt_direction_outcome(dir, &app, &snap) {
                                AltOutcome::Switch => {
                                    let action = alt_direction_action(dir);
                                    if let Some(msg) = apply_direction_action(
                                        &action, &mut app, &snap,
                                    ) {
                                        refresh_output(&mut snap, app.selected);
                                        refresh_split_output(&mut snap, &app);
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                        last_action = Some(msg);
                                    }
                                }
                                AltOutcome::PassToProgram if attach_focused => {
                                    if let Some((handle, grid)) = &mut attach_state {
                                        grid.reset_scroll();
                                        if let Some(bytes) = attach::key_to_bytes(
                                            &key,
                                            grid.application_cursor(),
                                        ) {
                                            handle.send(bytes);
                                        }
                                    }
                                    last_action =
                                        Some(alt_pass_hint(dir, &key, &app, &snap));
                                }
                                AltOutcome::PassToProgram => {
                                    if let Some(name) = hc_key_name(&key) {
                                        let msg = dispatch_program_keys(
                                            &snap,
                                            &app,
                                            vec![name],
                                            &send_tx,
                                        );
                                        let hint = alt_pass_hint(dir, &key, &app, &snap);
                                        last_action = Some(if msg.contains("not delivered") {
                                            format!("{hint} \u{b7} {msg}")
                                        } else {
                                            hint
                                        });
                                    }
                                }
                                AltOutcome::NothingToSwitch => {
                                    let label = chord_for_key(&key)
                                        .map(|c| chord_label(&c))
                                        .unwrap_or_default();
                                    last_action = Some(format!(
                                        "{label}: {} \u{b7} COMMAND (i type sends it to the program)",
                                        alt_pass_reason(dir, &app, &snap)
                                    ));
                                }
                            }
                        } else if app.prefix_pending || consumed {
                            // Swallow the prefix key itself and
                            // any key a binding consumed.
                        } else if layout.mod_shown()
                            && app.focus_pane == FocusPane::Mod
                            && watcher.node.focused_input_id().is_some()
                        {
                            // Mod Input (#413, design A): a
                            // focused field owns plain typing.
                            // Prefix already dispatched above,
                            // so Ctrl+B is never trapped. Esc
                            // returns keyboard to the pane
                            // (value kept); Tab/Shift+Tab cycle
                            // fields in render order.
                            let id = watcher.node.focused_input_id().unwrap();
                            match key.code {
                                KeyCode::Esc => {
                                    watcher.input(&id, "blur", "");
                                    app.land_command(&snap);
                                    last_action = Some("COMMAND".into());
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Tab | KeyCode::BackTab => {
                                    if let Some(next) = mod_input_cycle(
                                        &watcher.node,
                                        &id,
                                        key.code == KeyCode::Tab,
                                    ) {
                                        watcher.input(&next, "focus", "");
                                    }
                                }
                                _ => {
                                    if let Some((op, text)) = mod_input_op(
                                        &key,
                                        watcher.node.focused_input_kind()
                                            == Some("textarea"),
                                    ) {
                                        watcher.input(&id, op, &text);
                                        let (msg, quit_effect) = handle_effects!(
                                            watcher
                                                .take_effects()
                                                .into_iter()
                                                .map(|e| (None::<String>, e))
                                                .collect::<Vec<_>>()
                                        );
                                        quit = quit_effect;
                                        if let Some(msg) = msg {
                                            last_action = Some(msg);
                                        }
                                    }
                                }
                            }
                        } else if alt_direction(&key).is_some()
                            || alt_digit(&key).is_some()
                            || alt_shift_digit(&key).is_some()
                        {
                            // Modal overlay open (refs #452):
                            // built-in Alt chords do not
                            // switch under it, and never fall
                            // through as plain keys.
                        } else if layout.mod_shown()
                            && app.focus_pane == FocusPane::Mod
                            && watcher.node.focused_input_id().is_none()
                            && overlays.top_modal().is_none()
                            && !key.modifiers.intersects(
                                KeyModifiers::CONTROL
                                    | KeyModifiers::ALT
                                    | KeyModifiers::SUPER
                                    | KeyModifiers::META,
                            )
                            && matches!(
                                key.code,
                                KeyCode::Char('j')
                                    | KeyCode::Char('k')
                                    | KeyCode::Up
                                    | KeyCode::Down
                                    | KeyCode::Enter
                                    | KeyCode::Esc
                            )
                            && watcher.click(match key.code {
                                KeyCode::Char('j') => "key:j",
                                KeyCode::Char('k') => "key:k",
                                KeyCode::Up => "key:up",
                                KeyCode::Down => "key:down",
                                KeyCode::Enter => "key:enter",
                                _ => "key:esc",
                            })
                        {
                            // Focused-mod keys (refs #468): a
                            // mod registering action("key:j")
                            // etc. gets plain j/k/arrows/Enter/
                            // Esc while its pane is focused and
                            // no Input owns typing. No handler
                            // = click() false = existing
                            // navigation below, unchanged.
                            // Gesture context: handler effects
                            // (incl. xWindowCapture) drain here.
                            let (msg, quit_effect) = handle_effects!(
                                watcher
                                    .take_effects()
                                    .into_iter()
                                    .map(|e| (None::<String>, e))
                                    .collect::<Vec<_>>()
                            );
                            quit = quit_effect;
                            if let Some(msg) = msg {
                                last_action = Some(msg);
                            }
                            watcher.set_data(herdr_data(&snap, &app, &args));
                        } else if attach_focused
                            && key.code == KeyCode::Esc
                            && key.modifiers.is_empty()
                            && smart_esc_rule(
                                snap.terminals.get(app.selected),
                                attach_state.as_ref().is_some_and(|(_, g)| g.alternate_screen()),
                            ).1
                        {
                            // Smart Esc (#525): shell prompt
                            // only; program Esc never stolen.
                            app.enter_command(&snap);
                            last_action = Some("COMMAND \u{b7} Esc shell prompt".into());
                            watcher.set_data(herdr_data(&snap, &app, &args));
                        } else if attach_focused {
                            // Raw keys (#287): every unbound key
                            // is the program's — vim hjkl/i/Esc/
                            // :q!, less Space/q, shell history
                            // and completion all behave like a
                            // normal shell. No draft, so no
                            // concatenation ($ qq) class of bug.
                            if let Some((handle, grid)) = &mut attach_state {
                                grid.reset_scroll();
                                if let Some(bytes) = attach::key_to_bytes(
                                    &key,
                                    grid.application_cursor(),
                                ) {
                                    handle.send(bytes);
                                }
                            }
                        } else if app.typing(&snap) {
                            match key.code {
                                // #163: Tab/Shift-Tab/Esc belong
                                // to the program in Pane focus —
                                // never cycle/unfocus/quit, and
                                // not inserted into the draft.
                                // Reserved honestly until raw
                                // attach can deliver them.
                                KeyCode::Esc if smart_esc_rule(
                                    snap.terminals.get(app.selected), false).1 => {
                                    app.enter_command(&snap);
                                    last_action = Some("COMMAND \u{b7} Esc shell prompt".into());
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Tab
                                | KeyCode::BackTab
                                | KeyCode::Esc
                                | KeyCode::Up
                                | KeyCode::Down => {
                                    // Program keys, delivered
                                    // via terminal.keys (focus
                                    // stays prefix+Tab/Esc).
                                    if let Some(name) = hc_key_name(&key) {
                                        last_action = Some(dispatch_program_keys(
                                            &snap,
                                            &app,
                                            vec![name],
                                            &send_tx,
                                        ));
                                    }
                                }
                                KeyCode::Enter => {
                                    if app
                                        .selected_address(&snap)
                                        .is_some_and(|a| hc::is_pending_address(&a))
                                    {
                                        last_action = Some(
                                            "starting shell\u{2026} \u{2014} draft kept, not sent"
                                                .into(),
                                        );
                                    } else if let Some(pin) = app.pin_unavailable(&snap) {
                                        last_action = Some(format!(
                                            "{}\u{b7}{} unavailable \u{2014} draft kept, not sent",
                                            pin.machine, pin.name
                                        ));
                                    } else if let Some(line) = app.submit() {
                                        if line.is_empty() && snap.live {
                                            // Bare Enter = keys
                                            // enter, not empty
                                            // paste+Enter (paste-
                                            // guard TUIs swallow
                                            // the latter; this is
                                            // the submit recovery).
                                            last_action = Some(dispatch_program_keys(
                                                &snap,
                                                &app,
                                                vec!["enter".into()],
                                                &send_tx,
                                            ));
                                        } else if snap.live {
                                            if let (Some(socket), Some(address)) = (
                                                snap.socket.clone(),
                                                app.selected_address(&snap),
                                            ) {
                                                last_action =
                                                    Some(format!("sending to {address}…"));
                                                let tx = send_tx.clone();
                                                std::thread::spawn(move || {
                                                    let msg = match hc::send_line(
                                                        &socket, &address, &line,
                                                    ) {
                                                        Ok(()) => {
                                                            format!("sent to {address}")
                                                        }
                                                        Err(e) => format!("send failed: {e}"),
                                                    };
                                                    let _ = tx.send(msg);
                                                });
                                            }
                                        } else {
                                            demo_echo(&mut snap, app.selected, &line);
                                            watcher.set_data(herdr_data(&snap, &app, &args));
                                        }
                                    }
                                }
                                KeyCode::Backspace => app.backspace(),
                                KeyCode::Delete => app.delete(),
                                KeyCode::Left => app.move_cursor(-1),
                                KeyCode::Right => app.move_cursor(1),
                                KeyCode::Home => app.cursor_home(),
                                KeyCode::End => app.cursor_end(),
                                KeyCode::Char(c)
                                    if key.modifiers.contains(KeyModifiers::CONTROL) =>
                                {
                                    match c.to_ascii_lowercase() {
                                        'a' => app.cursor_home(),
                                        'e' => app.cursor_end(),
                                        'u' => app.kill_line(),
                                        'k' => app.kill_to_end(),
                                        'w' => app.delete_word_before(),
                                        _ => {}
                                    }
                                }
                                // Plain/shift chars type; ctrl/alt
                                // chords never insert letters.
                                KeyCode::Char(c)
                                    if !key.modifiers.intersects(
                                        KeyModifiers::CONTROL
                                            | KeyModifiers::ALT
                                            | KeyModifiers::SUPER,
                                    ) =>
                                {
                                    app.type_char(c)
                                }
                                _ => {}
                            }
                        } else {
                            match key.code {
                                KeyCode::Tab | KeyCode::BackTab => {
                                    let was_zoomed = app.zoom.is_some();
                                    app.cycle_focus_sidebar(
                                        key.code == KeyCode::Tab,
                                        snap.terminals.len(),
                                        args.cfg.sidebar_visible,
                                        layout.mod_shown(),
                                    );
                                    app.enter_command(&snap);
                                    if was_zoomed && app.zoom.is_none() {
                                        last_action = Some(format!(
                                            "focus {} \u{00b7} zoom off",
                                            app.focus_pane.label()
                                        ));
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Esc
                                    if app.focus_pane == FocusPane::Mod =>
                                {
                                    let was_zoomed = app.zoom.is_some();
                                    app.unfocus_to(args.cfg.sidebar_visible, layout.mod_shown());
                                    app.enter_command(&snap);
                                    last_action = Some(unfocus_feedback(
                                        was_zoomed,
                                        app.zoom.is_none(),
                                    ));
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                // #151: Esc is back/cancel only, never
                                // quit: it clears the machine/space
                                // filter, else hints how to quit.
                                KeyCode::Esc => {
                                    let cleared = if app.machine_switch.take().is_some() {
                                        app.selected_machine = None;
                                        true
                                    } else {
                                        app.clear_sidebar_filter()
                                    };
                                    app.enter_command(&snap);
                                    refresh_output(&mut snap, app.selected);
                                    last_action = Some(if cleared {
                                        format!(
                                            "focus cleared — {} q quits",
                                            args.cfg.prefix.describe()
                                        )
                                    } else {
                                        format!(
                                            "Esc does not quit — {} q quits",
                                            args.cfg.prefix.describe()
                                        )
                                    });
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                // #151: plain q does not quit;
                                // only prefix+q (Ctrl+B q) does.
                                KeyCode::Char('q') => {
                                    last_action = Some(format!(
                                        "q does not quit — {} q quits",
                                        args.cfg.prefix.describe()
                                    ));
                                }
                                KeyCode::Char('r') => {
                                    app.enter_command(&snap);
                                    refresh_all!();
                                }
                                // #71/#349 machine selection: m
                                // cycles machines (then none),
                                // j/k move the machine while one
                                // is selected, f focuses it
                                // (folds the others), h/l fold
                                // it, y copies its id, i
                                // explains invite honestly.
                                KeyCode::Char('s') => {
                                    // #110/#452: cycle spaces
                                    // within current machine.
                                    exit_space_stack(&mut app, &snap);
                                    if let Some(id) = app.cycle_space(&snap, true) {
                                        app.enter_command(&snap);
                                        refresh_output(&mut snap, app.selected);
                                        last_action = Some(format!(
                                            "space {} — {} terminal(s) shown",
                                            id.label(),
                                            app.visible_terminals(&snap).len()
                                        ));
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Char('m') => {
                                    // Fallback when Alt+Shift+number
                                    // is eaten: m cycles machines
                                    // into the same switch mode.
                                    let count = machine_nodes(&snap).len();
                                    let next = match app.machine_switch {
                                        Some(i) if count > 0 => (i + 1) % count,
                                        _ => 0,
                                    };
                                    last_action = Some(match app.switch_machine(&snap, next) {
                                        Some(label) => {
                                            app.enter_command(&snap);
                                            format!(
                                                "machine {label} \u{2014} j/k panes \u{b7} Enter type \u{b7} m next machine"
                                            )
                                        }
                                        None => "no machines".into(),
                                    });
                                    refresh_output(&mut snap, app.selected);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Char('f') if app.selected_machine.is_some() => {
                                    last_action = Some(match app.toggle_machine_focus(&snap) {
                                        Some(true) => format!(
                                            "focus {} — other machines folded (f/Esc unfolds)",
                                            app.selected_machine_key(&snap).unwrap_or_default()
                                        ),
                                        _ => "machine focus off — all machines unfolded".into(),
                                    });
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Char('y')
                                    if app.selected_machine.is_some() =>
                                {
                                    if let Some(key) =
                                        app.selected_machine_key(&snap)
                                    {
                                        last_action = execute_effects(
                                            &mut terminal,
                                            vec![ratatui_shell::HostEffect::CopyText(key.clone())],
                                            &mut notify_limiter,
                                        )
                                        .0
                                        .or(Some(format!("copied machine id {key} (OSC 52)")));
                                    }
                                }
                                // Ask/commands line (refs
                                // #526): ?asks an agent,
                                // / opens the agent-action
                                //commands picker, : is free.
                                // User keys.json bindings
                                // dispatch earlier and win.
                                KeyCode::Char('?') => {
                                    ask_open(&mut app, &snap, AskKind::Ask);
                                    last_action = Some(
                                        "?ask \u{b7} @ pick agent/file \u{b7} Enter send \u{b7} Esc cancel".into(),
                                    );
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Char(':') => {
                                    last_action = Some(format!(
                                        ": is free \u{b7} ?ask agent \u{b7} /commands \u{b7} {} ? help",
                                        prefix_label(&args.cfg.prefix)
                                    ));
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Char('/') => {
                                    ask_open(&mut app, &snap, AskKind::Command);
                                    last_action = Some(
                                        "/commands \u{b7} Agent first \u{b7} Up/Down \u{b7} Enter run \u{b7} Esc cancel".into(),
                                    );
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                // Space stack (refs #556):
                                // ~ in COMMAND enters/exits
                                // the current pane's space
                                // stack. TYPE never reaches
                                // this match — ~ stays the
                                // program's key there. User
                                // keys.json bindings win
                                // earlier, like ? and /.
                                KeyCode::Char('~') => {
                                    last_action = Some(toggle_space_stack(
                                        &mut app, &snap,
                                    ));
                                    refresh_output(&mut snap, app.selected);
                                    refresh_split_output(&mut snap, &app);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                // Modal TYPE route (refs #525):
                                // plain i in COMMAND types in
                                // the selected pane. This
                                // replaces the old machine-
                                // invite hint key (unverified
                                // RPC, no function lost).
                                KeyCode::Char('i') => {
                                    if app.enter_type(&snap) {
                                        last_action = Some(format!(
                                            "TYPE \u{b7} {}",
                                            snap.terminals
                                                .get(app.selected)
                                                .map(|t| t.label.clone())
                                                .unwrap_or_default()
                                        ));
                                    } else if app.handover(&snap) {
                                        last_action = Some("HANDOVER: typing held \u{b7} watch only \u{b7} prefix+o hand back".into());
                                    } else {
                                        last_action = Some(
                                            "TYPE: no pane to type in".into(),
                                        );
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                // refs #311/#349: plain h/l fold /
                                // unfold in Sidebar focus — the
                                // selected machine when one is
                                // selected, else the selected
                                // terminal's space (free keys
                                // there; prefix+h/l stays spatial
                                // focus, Pane typing untouched).
                                KeyCode::Char('h') | KeyCode::Left
                                    if app.focus_pane == FocusPane::Sidebar => {
                                    if app.selected_machine.is_some() {
                                        if let Some((label, count, _, changed)) =
                                            app.set_selected_machine_fold(&snap, true)
                                        {
                                            last_action = Some(if changed {
                                                format!(
                                                    "machine {label} folded ({count} terminal{} hidden \u{2014} l unfolds)",
                                                    if count == 1 { "" } else { "s" }
                                                )
                                            } else {
                                                format!(
                                                    "machine {label} already folded (l unfolds)"
                                                )
                                            });
                                        }
                                    } else if app.selected_group(&snap).is_some_and(
                                        |(id, group)| {
                                            !app.is_group_folded(&id, &group.key)
                                                && !app.is_folded(&id)
                                        },
                                    ) {
                                        // h folds the worktree group
                                        // first, then the space
                                        // (refs #553).
                                        if let Some((label, count, _)) =
                                            app.set_selected_group_fold(&snap, true)
                                        {
                                            last_action = Some(format!(
                                                "worktree {label} folded ({count} terminal{} hidden \u{2014} l unfolds)",
                                                if count == 1 { "" } else { "s" }
                                            ));
                                        }
                                    } else if let Some((id, count, _, changed)) =
                                        app.set_selected_space_fold(&snap, true)
                                    {
                                        last_action = Some(if changed {
                                            format!(
                                                "space {} folded ({count} terminal{} hidden \u{2014} l or click \u{25b8} unfolds)",
                                                id.label(),
                                                if count == 1 { "" } else { "s" }
                                            )
                                        } else {
                                            format!(
                                                "space {} already folded (l unfolds)",
                                                id.label()
                                            )
                                        });
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Char('l') | KeyCode::Right
                                    if app.focus_pane == FocusPane::Sidebar => {
                                    if app.selected_machine.is_some() {
                                        if let Some((label, count, _, changed)) =
                                            app.set_selected_machine_fold(&snap, false)
                                        {
                                            last_action = Some(if changed {
                                                format!(
                                                    "machine {label} unfolded ({count} terminal{})",
                                                    if count == 1 { "" } else { "s" }
                                                )
                                            } else {
                                                format!(
                                                    "machine {label} already unfolded (h folds)"
                                                )
                                            });
                                        }
                                    } else if app.selected_group(&snap).is_some_and(
                                        |(id, group)| {
                                            app.is_group_folded(&id, &group.key)
                                                && !app.is_folded(&id)
                                        },
                                    ) {
                                        if let Some((label, count, _)) =
                                            app.set_selected_group_fold(&snap, false)
                                        {
                                            last_action = Some(format!(
                                                "worktree {label} unfolded ({count} terminal{})",
                                                if count == 1 { "" } else { "s" }
                                            ));
                                        }
                                    } else if let Some((id, count, _, changed)) =
                                        app.set_selected_space_fold(&snap, false)
                                    {
                                        last_action = Some(if changed {
                                            format!(
                                                "space {} unfolded ({count} terminal{})",
                                                id.label(),
                                                if count == 1 { "" } else { "s" }
                                            )
                                        } else {
                                            format!(
                                                "space {} already unfolded (h folds)",
                                                id.label()
                                            )
                                        });
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Down | KeyCode::Char('j') => {
                                    if app.machine_switch.is_some()
                                        && app.focus_pane == FocusPane::Sidebar
                                    {
                                        app.cycle_machine_pane(&snap, true);
                                        refresh_output(&mut snap, app.selected);
                                    } else if app.selected_machine.is_some()
                                        && app.focus_pane == FocusPane::Sidebar
                                    {
                                        app.move_machine(&snap, true);
                                        last_action = app.machine_detail(&snap);
                                    } else {
                                        app.select_visible(&snap, true);
                                        refresh_output(&mut snap, app.selected);
                                    }
                                    app.enter_command(&snap);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Up | KeyCode::Char('k') => {
                                    if app.machine_switch.is_some()
                                        && app.focus_pane == FocusPane::Sidebar
                                    {
                                        app.cycle_machine_pane(&snap, false);
                                        refresh_output(&mut snap, app.selected);
                                    } else if app.selected_machine.is_some()
                                        && app.focus_pane == FocusPane::Sidebar
                                    {
                                        app.move_machine(&snap, false);
                                        last_action = app.machine_detail(&snap);
                                    } else {
                                        app.select_visible(&snap, false);
                                        refresh_output(&mut snap, app.selected);
                                    }
                                    app.enter_command(&snap);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Enter
                                    if app.machine_switch.is_some()
                                        && app.focus_pane == FocusPane::Sidebar =>
                                {
                                    app.machine_switch = None;
                                    app.selected_machine = None;
                                    app.enter_type(&snap);
                                    refresh_output(&mut snap, app.selected);
                                    last_action = Some(format!(
                                        "TYPE \u{b7} {}",
                                        snap.terminals.get(app.selected)
                                            .map(|t| t.label.clone()).unwrap_or_default()
                                    ));
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Enter
                                    if app.selected_machine.is_some()
                                        && app.focus_pane == FocusPane::Sidebar =>
                                {
                                    // #71/#349: new terminal on
                                    // the selected machine (live:
                                    // local = plain hc run, remote
                                    // = hc run --on; demo: honest
                                    // no-op message, nothing sent).
                                    match (snap.live, app.selected_machine_node(&snap)) {
                                        (true, Some(node)) => {
                                            let machine = node.label.clone();
                                            let on = if node.local {
                                                None
                                            } else {
                                                Some(node.id.clone())
                                            };
                                            let before: Vec<String> = snap
                                                .terminals
                                                .iter()
                                                .map(|t| t.address.clone())
                                                .collect();
                                            let name = unique_terminal_name(&snap);
                                            // Async spawn behind a
                                            // placeholder (refs
                                            // #478).
                                            let entry = hc::starting_shell_entry(
                                                &name,
                                                None,
                                                on.clone(),
                                                None,
                                                None,
                                            );
                                            let placeholder = entry.address.clone();
                                            snap.terminals.push(entry);
                                            app.selected = snap.terminals.len() - 1;
                                            app.enter_type(&snap);
                                            app.selected_machine = None;
                                            let rx = hc::spawn_terminal_async(
                                                args.cfg.hc_path.clone(),
                                                args.cfg.core.clone(),
                                                args.cfg.socket.clone(),
                                                args.cfg.session.clone(),
                                                name.clone(),
                                                on.clone(),
                                                None,
                                                Vec::new(),
                                            );
                                            pending_spawns.push(PendingSpawn {
                                                placeholder,
                                                name: name.clone(),
                                                before,
                                                rx: Some(rx),
                                                what: "new terminal".into(),
                                                machine: Some(machine.clone()),
                                                started: std::time::Instant::now(),
                                                last_poll: std::time::Instant::now(),
                                            });
                                            last_action = Some(format!(
                                                "new terminal on {machine}: starting shell\u{2026}"
                                            ));
                                        }
                                        _ => {
                                            last_action = Some(
                                                "new terminal on machine: demo (no live hc) — nothing sent".into(),
                                            );
                                        }
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Enter
                                    if app.focus_pane == FocusPane::Sidebar
                                        && app.selected_space_row.as_ref().is_some_and(|id| {
                                            app.spaces(&snap).iter().any(|sp| {
                                                &sp.id == id
                                                    && sp.bookmark
                                                    && sp.terminals == 0
                                            })
                                        }) =>
                                {
                                    let id = app.selected_space_row.clone().unwrap();
                                    let sp = app.spaces(&snap).into_iter()
                                        .find(|sp| sp.id == id).unwrap();
                                    if sp.unavailable {
                                        last_action = Some(format!(
                                            "bookmark {} unavailable (dir/machine gone) \u{2014} prefix+Shift+B removes",
                                            id.label()
                                        ));
                                    } else {
                                        app.bookmark_spawn = Some(id);
                                        spawn_bookmark!();
                                    }
                                }
                                KeyCode::Enter => {
                                    // COMMAND Enter = TYPE
                                    // (refs #525); explicit pick
                                    // leaves an unavailable pin
                                    // for this pane (refs #402).
                                    app.force_leave_pin_tab(&snap);
                                    if app.enter_type(&snap) {
                                        last_action = Some(format!(
                                            "TYPE \u{b7} {}",
                                            snap.terminals
                                                .get(app.selected)
                                                .map(|t| t.label.clone())
                                                .unwrap_or_default()
                                        ));
                                    } else {
                                        last_action = Some(
                                            "TYPE: no pane to type in".into(),
                                        );
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                // Keyboard resize fallback:
                                // [ ] sidebar, { } mod dock.
                                KeyCode::Char('[') | KeyCode::Char(']') => {
                                    let frame_w = last_frame
                                        .as_ref()
                                        .map(|b| b.area.width)
                                        .unwrap_or(100);
                                    let delta: i32 = if key.code == KeyCode::Char(']') { 2 } else { -2 };
                                    app.enter_command(&snap);
                                    layout.sidebar_width =
                                        step_sidebar_width(layout.sidebar_width, delta, frame_w);
                                    persist_layout!(format!("sidebar {}", layout.sidebar_width));
                                }
                                KeyCode::Char('{') | KeyCode::Char('}') => {
                                    app.enter_command(&snap);
                                    if layout.mod_shown()
                                        && layout.mod_dock != ModDock::Main
                                    {
                                        layout.mod_size = step_dock_size(
                                            layout.mod_size,
                                            key.code == KeyCode::Char('}'),
                                            layout.mod_dock,
                                        );
                                        persist_layout!(dock_label(&layout));
                                    } else {
                                        last_action = Some(format!(
                                            "no mod dock to resize — {} m opens a mod",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                    }
                                }
                                _ => {
                                    last_action = Some(
                                        if app.handover(&snap) { "HANDOVER: typing held \u{b7} watch only \u{b7} prefix+o hand back \u{b7} ?ask".into() } else { unknown_command_hint(&key, &args.cfg) },
                                    );
                                }
                            }
                        }
                        if quit {
                            break;
                        }
                    }
                    // Help overlay (#152): click closes it,
                    // wheel scrolls; nothing reaches the panes.
                    Event::Mouse(_) if app.locked => {}
                    // Click while inline-renaming commits
                    // the name first (refs #459); the click
                    // itself is consumed so it cannot also
                    // switch/fold under the editor.
                    Event::Mouse(mouse)
                        if app.space_rename.is_some()
                            && matches!(
                                mouse.kind,
                                crossterm::event::MouseEventKind::Down(
                                    crossterm::event::MouseButton::Left
                                )
                            ) =>
                    {
                        let was_live = snap.live;
                        last_action =
                            commit_rename(&mut app, &mut snap, &args.cfg);
                        if was_live {
                            refresh_all!();
                        }
                        app.restore_rename_return(&snap);
                        watcher.set_data(herdr_data(&snap, &app, &args));
                    }
                    // Sharing dialog mouse (refs #472):
                    // click row selects, outside closes.
                    Event::Mouse(mouse) if app.sharing.dialog.is_some() => {
                        if matches!(
                            mouse.kind,
                            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp
                        ) {
                            if let Some(sharing::Dialog::Created { scroll, .. }) =
                                &mut app.sharing.dialog
                            {
                                *scroll = if mouse.kind == MouseEventKind::ScrollDown {
                                    scroll.saturating_add(3)
                                } else {
                                    scroll.saturating_sub(3)
                                };
                            }
                        } else if matches!(
                            mouse.kind,
                            MouseEventKind::Down(MouseButton::Left)
                        ) {
                            let frame = last_frame
                                .as_ref()
                                .map(|b| b.area)
                                .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                            let rect = app
                                .sharing
                                .dialog
                                .as_ref()
                                .map(|d| sharing_dialog_layout(frame, d, &app.sharing).0)
                                .unwrap_or(frame);
                            let inside = mouse.column >= rect.x
                                && mouse.column < rect.x + rect.width
                                && mouse.row >= rect.y
                                && mouse.row < rect.y + rect.height;
                            if !inside {
                                app.sharing.dialog = None;
                                app.enter_command(&snap);
                                last_action =
                                    Some("share dialog closed".into());
                            } else {
                                let row = mouse
                                    .row
                                    .saturating_sub(rect.y + 1)
                                    as usize;
                                match &mut app.sharing.dialog {
                                    Some(sharing::Dialog::Created { invite, .. }) => {
                                        let invite = invite.clone();
                                        let backend = terminal.backend_mut();
                                        let _ = backend
                                            .write_all(osc52_copy(&invite).as_bytes());
                                        let _ = backend.flush();
                                        last_action = Some(
                                            "invite copied (OSC 52) \u{2014} secret, send privately"
                                                .into(),
                                        );
                                    }
                                    Some(sharing::Dialog::Create {
                                        field, ..
                                    }) if row <= 4 => *field = row,
                                    Some(sharing::Dialog::List {
                                        sel, ..
                                    }) if row >= 1 => {
                                        *sel = (row - 1).min(
                                            app.sharing
                                                .shares
                                                .len()
                                                .saturating_sub(1),
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    // Guest pointer (refs #472): move/ping/
                    // drag-highlight in pointer mode only;
                    // view mode sends nothing.
                    Event::Mouse(mouse) if app.sharing.guest.is_some() => {
                        let frame = last_frame
                            .as_ref()
                            .map(|b| b.area)
                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                        if let Some(guest) = &mut app.sharing.guest {
                            // Guest grid is letterboxed in the
                            // main area; approximate with the
                            // frame minus sidebar/banner — the
                            // core clamps to the pane grid.
                            let grid = sharing::letterbox(
                                ratatui::layout::Rect {
                                    x: frame.x,
                                    y: frame.y + 1,
                                    width: frame.width,
                                    height: frame.height.saturating_sub(1),
                                },
                                guest.cols,
                                guest.rows,
                            );
                            let x = mouse.column.saturating_sub(grid.x);
                            let y = mouse.row.saturating_sub(grid.y);
                            match mouse.kind {
                                MouseEventKind::Moved => {
                                    guest.pointer("move", x, y, None, None)
                                }
                                MouseEventKind::Down(MouseButton::Left) => {
                                    guest.pointer("ping", x, y, None, None)
                                }
                                MouseEventKind::Drag(MouseButton::Left) => {
                                    guest.pointer(
                                        "highlight",
                                        x,
                                        y,
                                        Some(x.saturating_add(8)),
                                        Some(y),
                                    )
                                }
                                _ => {}
                            }
                        }
                    }
                    // Mod picker (#175/#195): click a row opens/closes
                    // to it, click outside cancels, wheel
                    // moves the selection. Nothing reaches
                    // the panes underneath.
                    Event::Mouse(mouse) if app.picker.is_some() => {
                        match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) => {
                                let frame = last_frame
                                    .as_ref()
                                    .map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                let mut choose: Option<config::ModInfo> = None;
                                let mut choose_none = false;
                                let mut cancel = false;
                                if let Some(picker) = &app.picker {
                                    let rows = picker.rows();
                                    let rect = picker_rect(frame, rows.len());
                                    let inside = mouse.column >= rect.x
                                        && mouse.column < rect.x + rect.width
                                        && mouse.row >= rect.y
                                        && mouse.row < rect.y + rect.height;
                                    if !inside {
                                        cancel = true;
                                    } else {
                                        // Inner rows start after
                                        // border + filter line.
                                        let row_idx = mouse.row
                                            .saturating_sub(rect.y + 2)
                                            as usize
                                            + picker.scroll;
                                        match rows.get(row_idx) {
                                            Some(PickerRow::NoneEntry) => {
                                                choose_none = true;
                                            }
                                            Some(PickerRow::Entry(fi)) => {
                                                choose = picker
                                                    .filtered()
                                                    .get(*fi)
                                                    .map(|&ei| picker.entries[ei].clone());
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                                if cancel {
                                    app.picker = None;
                                    app.enter_command(&snap);
                                    last_action =
                                        Some("mod picker cancelled".into());
                                } else if choose_none {
                                    turn_off_all!();
                                } else if let Some(entry) = choose {
                                    picker_choose!(entry);
                                }
                            }
                            MouseEventKind::ScrollDown => {
                                if let Some(picker) = &mut app.picker {
                                    picker.move_sel(1);
                                    let frame_h = last_frame
                                        .as_ref()
                                        .map_or(30, |b| b.area.height);
                                    let visible = picker_visible_rows(
                                        frame_h,
                                        picker.rows().len(),
                                    );
                                    picker.ensure_visible(visible);
                                }
                            }
                            MouseEventKind::ScrollUp => {
                                if let Some(picker) = &mut app.picker {
                                    picker.move_sel(-1);
                                    let frame_h = last_frame
                                        .as_ref()
                                        .map_or(30, |b| b.area.height);
                                    let visible = picker_visible_rows(
                                        frame_h,
                                        picker.rows().len(),
                                    );
                                    picker.ensure_visible(visible);
                                }
                            }
                            _ => {}
                        }
                    }
                    Event::Mouse(mouse) if app.help.is_some() =>
                        match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) => {
                                app.help = None;
                                app.enter_command(&snap);
                                app.mode_before_prefix = None;
                                last_action = Some("help closed".into());
                        }
                        MouseEventKind::ScrollDown => {
                            app.help_scroll = app.help_scroll.saturating_add(3);                    }
                        MouseEventKind::ScrollUp => {
                            app.help_scroll = app.help_scroll.saturating_sub(3);
                        }
                        _ => {}
                    },
                    // Ask/command mouse (refs #526):
                    // click a picker row chips it,
                    // click outside cancels the line,
                    // wheel/hover move selection.
                    Event::Mouse(mouse) if app.ask_line.is_some() => {
                        ask_refresh_picker(&mut app, &snap);
                        let frame = last_frame
                            .as_ref()
                            .map(|b| b.area)
                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                        let (rect, rows) = app
                            .ask_line
                            .as_ref()
                            .map(|l| (ask_line_rect(frame, l), ask_picker_rows(l)))
                            .unwrap();
                        let chips_row = app
                            .ask_line
                            .as_ref()
                            .is_some_and(|l| !l.chips.is_empty())
                            as u16;
                        let row_idx = (mouse.row > rect.y + 1 + chips_row
                            && mouse.row < rect.y + rect.height - 1
                            && mouse.column >= rect.x
                            && mouse.column < rect.x + rect.width)
                            .then(|| {
                                (mouse.row - rect.y - 2 - chips_row) as usize
                            });
                        let chip_at = row_idx.and_then(|i| {
                            rows.get(i).cloned().flatten()
                        });
                        let sel_at = row_idx.and_then(|i| {
                            rows[..=i.min(rows.len().saturating_sub(1))]
                                .iter()
                                .filter(|r| r.is_some())
                                .count()
                                .checked_sub(1)
                        });
                        match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) => {
                                let inside = mouse.column >= rect.x
                                    && mouse.column < rect.x + rect.width
                                    && mouse.row >= rect.y
                                    && mouse.row < rect.y + rect.height;
                                if let Some(chip) = chip_at {
                                    let is_command = app
                                        .ask_line
                                        .as_ref()
                                        .is_some_and(|l| l.kind == AskKind::Command);
                                    if is_command {
                                        // Click a / row runs it.
                                        let verb = chip
                                            .token
                                            .trim_start_matches('/')
                                            .to_string();
                                        let line =
                                            app.ask_line.clone().unwrap();
                                        app.ask_history
                                            .push(format!("/{verb}"));
                                        let (close, keep, action) =
                                            run_command_verb(
                                                &mut app,
                                                &snap,
                                                &args.cfg,
                                                &args.cfg.resolve_mod_hotkeys(&watcher.hotkeys).0,
                                                &line,
                                                &verb,
                                            );
                                        if let Some(a) = action {
                                            pending_actions.push_back(a);
                                        }
                                        if close.is_some() {
                                            ask_close_return(&mut app, &snap);
                                        }
                                        last_action = close.or(keep);
                                    } else {
                                        last_action = Some(format!(
                                            "chip {}",
                                            chip.identity
                                        ));
                                        if let Some(l) = &mut app.ask_line {
                                            l.replace_at_token(chip);
                                        }
                                        ask_refresh_picker(&mut app, &snap);
                                    }
                                } else if !inside {
                                    ask_close_return(&mut app, &snap);
                                    last_action = Some(
                                        "ask/commands cancelled \u{b7} nothing sent".into(),
                                    );
                                }
                            }
                            MouseEventKind::Moved
                            | MouseEventKind::Drag(MouseButton::Left) => {
                                if let (Some(sel), Some(l)) =
                                    (sel_at, &mut app.ask_line)
                                {
                                    if chip_at.is_some() {
                                        l.picker_sel = sel;
                                    }
                                }
                            }
                            MouseEventKind::ScrollDown => {
                                if let Some(l) = &mut app.ask_line {
                                    let n = l.picker_cache.len();
                                    if n > 0 {
                                        l.picker_sel =
                                            (l.picker_sel + 1) % n;
                                    }
                                }
                            }
                            MouseEventKind::ScrollUp => {
                                if let Some(l) = &mut app.ask_line {
                                    let n = l.picker_cache.len();
                                    if n > 0 {
                                        l.picker_sel =
                                            (l.picker_sel + n - 1) % n;
                                    }
                                }
                            }
                            _ => {}
                        }
                        watcher.set_data(herdr_data(&snap, &app, &args));
                    }
                    // Name picker mouse (refs #497): click
                    // a row renames that label, click
                    // outside closes, hover/wheel move.
                    Event::Mouse(mouse) if app.name_picker.is_some() => {
                        let frame = last_frame
                            .as_ref()
                            .map(|b| b.area)
                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                        let rect = menu_rect(frame, 3);
                        let row = (mouse.row >= rect.y + 1
                            && mouse.row < rect.y + rect.height - 1
                            && mouse.column >= rect.x
                            && mouse.column < rect.x + rect.width)
                            .then(|| (mouse.row - rect.y - 1) as usize)
                            .filter(|i| *i < 3);
                        match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) =>
                                match row {
                                    Some(i) => {
                                        app.name_picker = None;
                                        last_action = Some(
                                            app.activate_name_picker(&snap, i),
                                        );
                                }
                                None => {
                                    app.name_picker = None;
                                    app.rename_return = None;
                                    app.mode_before_prefix = None;
                                    app.enter_command(&snap);
                                    last_action = Some("name picker closed".into());                            }
                            },
                            MouseEventKind::Moved
                            | MouseEventKind::Drag(MouseButton::Left) => {
                                if let Some(i) = row {
                                    app.name_picker = Some(i);
                                }
                            }
                            MouseEventKind::ScrollDown => {
                                if let Some(sel) = &mut app.name_picker {
                                    *sel = (*sel + 1).min(2);
                                }
                            }
                            MouseEventKind::ScrollUp => {
                                if let Some(sel) = &mut app.name_picker {
                                    *sel = sel.saturating_sub(1);
                                }
                            }
                            _ => {}
                        }
                    }
                    // ≡ menu mouse (refs #301): click a row
                    // runs it, click outside closes, wheel /
                    // hover moves the selection. Modal like
                    // picker/help; nothing reaches panes.
                    Event::Mouse(mouse) if app.menu.is_some() => {
                        let frame = last_frame
                            .as_ref()
                            .map(|b| b.area)
                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                        let items =
                            menu_items(&args.cfg, &app, &snap, &layout);
                        let rect = menu_rect(frame, items.len());
                        let row = (mouse.row >= rect.y + 1
                            && mouse.row < rect.y + rect.height - 1
                            && mouse.column >= rect.x
                            && mouse.column < rect.x + rect.width)
                            .then(|| (mouse.row - rect.y - 1) as usize)
                            .filter(|i| *i < items.len());
                        match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) =>
                                match row {
                                    Some(i) => {
                                        let (label, hint, kind, enabled) =
                                            items[i].clone();
                                        app.menu = None;
                                        if enabled {
                                            chrome_execute!(kind);
                                        } else {
                                        app.enter_command(&snap);
                                        last_action =
                                            Some(format!("{label}: {hint}"));
                                    }
                                }
                                None => {
                                    app.menu = None;
                                    app.enter_command(&snap);
                                    last_action = Some("menu closed".into());                            }
                            },
                            MouseEventKind::Moved
                            | MouseEventKind::Drag(MouseButton::Left) => {
                                if let Some(i) = row {
                                    app.menu = Some(i);
                                }
                            }
                            MouseEventKind::ScrollDown => {
                                if let Some(sel) = &mut app.menu {
                                    *sel = (*sel + 1)
                                        .min(items.len().saturating_sub(1));
                                }
                            }
                            MouseEventKind::ScrollUp => {
                                if let Some(sel) = &mut app.menu {
                                    *sel = sel.saturating_sub(1);
                                }
                            }
                            _ => {}
                        }
                    }
                    // DBG overlay mouse (refs #470):
                    // click outside closes, click inside
                    // is consumed; nothing reaches panes.
                    Event::Mouse(mouse) if app.debug.open => {
                        if matches!(
                            mouse.kind,
                            MouseEventKind::Down(MouseButton::Left)
                        ) {
                            let frame = last_frame
                                .as_ref()
                                .map(|b| b.area)
                                .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                            let rect = app
                                .debug
                                .rect
                                .get()
                                .unwrap_or_else(|| debug_panel_rect(frame, 9));
                            let inside = mouse.column >= rect.x
                                && mouse.column < rect.x + rect.width
                                && mouse.row >= rect.y
                                && mouse.row < rect.y + rect.height;
                            if !inside {
                                app.debug.open = false;
                                app.enter_command(&snap);
                                app.mode_before_prefix = None;
                                last_action =
                                    Some("debug overlay off".into());
                            }
                        }
                    }
                    // Hover tooltip box mouse (refs #486):
                    // the shown box is hoverable (bridge
                    // icon -> box) and swallows its own
                    // clicks/wheel so nothing clicks
                    // through to the pane/program under
                    // it; typing is never touched. A
                    // press that started on the box owns
                    // its drag/release wherever they land.
                    // Drag/release that started elsewhere
                    // (selection/resize crossing the box)
                    // pass through untouched. Shift stays
                    // the selection escape, as for chrome.
                    Event::Mouse(mouse)
                        if overlays.top_modal().is_none()
                            && !mouse
                                .modifiers
                                .contains(KeyModifiers::SHIFT)
                            && (match mouse.kind {
                                MouseEventKind::Drag(b)
                                | MouseEventKind::Up(b) => {
                                    tooltip_pressed == Some(b)
                                }
                                _ => hover_tooltip_box_at(
                                    last_frame
                                        .as_ref()
                                        .map(|b| b.area)
                                        .unwrap_or(
                                            ratatui::layout::Rect::new(
                                                0, 0, 100, 30)
                                            ),
                                    &args.cfg,
                                    &app,
                                    &snap,
                                    &layout,
                                    mouse.column,
                                    mouse.row,
                                    std::time::Instant::now(),
                                    false,
                                )
                                .is_some(),
                            }) =>
                    {
                        app.pointer =
                            Some((mouse.column, mouse.row));
                        match mouse.kind {
                            MouseEventKind::Moved => {
                                if let Some(kind) =
                                    app.hover_chrome
                                {
                                    app.hover_pointer(
                                        Some(kind),
                                        std::time::Instant::now(),
                                    );
                                }
                            }
                            MouseEventKind::Down(b) => {
                                tooltip_pressed = Some(b);
                                selection = None;
                            }
                            MouseEventKind::Up(b) => {
                                if tooltip_pressed == Some(b) {
                                    tooltip_pressed = None;
                                    // Click on the box
                                    // dismisses the tooltip
                                    // until re-hover, like
                                    // clicking the icon.
                                    app.hover_since = None;
                                    app.hover_left_at = None;
                                }
                            }
                            _ => {}
                        }
                    }
                    // M1 chrome mouse (refs #301): symbols
                    // win over attach forwarding, separator
                    // resize, and selection — a pane-header
                    // split | / - / maximize / × click must
                    // never type into or drag the program.
                    // Shift stays the selection escape.
                    Event::Mouse(mouse)
                        if overlays.top_modal().is_none()
                            && !mouse
                                .modifiers
                                .contains(KeyModifiers::SHIFT)
                            && chrome_at(
                                last_frame
                                    .as_ref()
                                    .map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(
                                        0, 0, 100, 30,
                                    )),
                                &args.cfg,
                                &app,
                                &snap,
                                &layout,
                                mouse.column,
                                mouse.row,
                            )
                            .is_some() =>
                    {
                        let frame = last_frame
                            .as_ref()
                            .map(|b| b.area)
                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                        let target = chrome_at(
                            frame,
                            &args.cfg,
                            &app,
                            &snap,
                            &layout,
                            mouse.column,
                            mouse.row,
                        )
                        .unwrap();
                        match mouse.kind {
                            MouseEventKind::Moved => {
                                app.hover_pointer(
                                    Some(target.kind),
                                    std::time::Instant::now(),
                                );
                                app.pointer = Some((mouse.column, mouse.row));
                            }
                            MouseEventKind::Down(MouseButton::Left) => {
                                app.set_hover_chrome(Some(target.kind));
                                app.pointer = Some((mouse.column, mouse.row));
                                app.pressed_chrome = Some(target.kind);
                                // Click dismisses the x3
                                // tooltip (refs #486) until
                                // the pointer leaves + returns.
                                app.hover_since = None;
                                if target.enabled {
                                    app.chrome_ripple = Some((
                                        target.kind,
                                        target.x + target.w / 2,
                                        target.y,
                                        std::time::Instant::now(),
                                    ));
                                }
                                selection = None;
                                // Pane symbols focus their
                                // pane on press, like any
                                // pane click (#59). The
                                // sidebar unavailable-row
                                // `×` deliberately does not
                                // (refs #638): closing a
                                // non-selected stuck row
                                // must not move focus.
                                if let ChromeKind::SplitBeside(i)
                                | ChromeKind::SplitBelow(i)
                                | ChromeKind::ZoomPane(i)
                                | ChromeKind::StackPane(i)
                                | ChromeKind::CopyPaneId(i)
                                | ChromeKind::ClosePane(i) = target.kind
                                {
                                    app.selected = i;
                                    app.sidebar_scroll = None;
                                    app.land_command(&snap);
                                    refresh_output(&mut snap, app.selected);
                                    watcher.set_data(herdr_data(
                                        &snap, &app, &args,
                                    ));
                                }
                            }
                            MouseEventKind::Drag(MouseButton::Left) => {
                                app.hover_pointer(
                                    Some(target.kind),
                                    std::time::Instant::now(),
                                );
                                app.pointer = Some((mouse.column, mouse.row));
                            }
                            MouseEventKind::Up(MouseButton::Left) => {
                                let pressed = app.pressed_chrome.take();
                                app.hover_pointer(
                                    Some(target.kind),
                                    std::time::Instant::now(),
                                );
                                app.pointer = Some((mouse.column, mouse.row));
                                if pressed == Some(target.kind) {
                                    if target.enabled {
                                        chrome_execute!(target.kind);
                                    } else {
                                        last_action = Some(format!(
                                            "{}: {}",
                                            target.label, target.hint
                                        ));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    // Attached pane mouse (#287): program
                    // mouse reporting / scrollback wheel win
                    // inside the pane; sidebar/mod/tab clicks
                    // and Shift+drag stay local (focus route).
                    Event::Mouse(mouse)
                        if overlays.top_modal().is_none()
                            && attach_mouse_forward(
                                &mut attach_state,
                                last_frame
                                    .as_ref()
                                    .map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30)),
                                &args.cfg,
                                &layout,
                                &app,
                                &snap,
                                &mouse,
                            ) =>
                    {
                        selection = None;
                        // Hover zone tracking (refs #486):
                        // the move still reaches the
                        // program; only the hover state
                        // follows the wider zone / grace.
                        if mouse.kind == MouseEventKind::Moved {
                            let frame = last_frame
                                .as_ref()
                                .map(|b| b.area)
                                .unwrap_or(ratatui::layout::Rect::new(
                                    0, 0, 100, 30,
                                ));
                            let kind = if mouse
                                .modifiers
                                .contains(KeyModifiers::SHIFT)
                            {
                                None
                            } else {
                                chrome_hover_at(
                                    frame,
                                    &args.cfg,
                                    &app,
                                    &snap,
                                    &layout,
                                    mouse.column,
                                    mouse.row,
                                )
                                .map(|t| t.kind)
                            };
                            app.hover_pointer(
                                kind,
                                std::time::Instant::now(),
                            );
                            app.pointer =
                                Some((mouse.column, mouse.row));
                        }
                    }
                    Event::Mouse(mouse) => match mouse.kind {
                        // Press only records the anchor; the
                        // click-vs-drag decision is made on
                        // release, so a drag starting on a
                        // button never triggers it.
                        MouseEventKind::Down(MouseButton::Left)
                            if overlays.mouse_down(mouse.column, mouse.row)
                                != overlay::OverlayMouse::Pass =>
                        {
                            // #192: press inside an overlay (or
                            // dismissing a dialog/popup beside
                            // it) never reaches the panes.
                            // Outside the pane = COMMAND.
                            app.enter_command(&snap);
                            selection = None;
                            persist_kept!();
                        }
                        MouseEventKind::Down(MouseButton::Left) => {
                            app.pointer =
                                Some((mouse.column, mouse.row));
                            // Pressed feedback (refs #571):
                            // a mod button under the press
                            // paints reversed while held.
                            // Input/pty hitboxes are not
                            // buttons; dispatch unchanged.
                            app.pressed_button =
                                ratatui_shell::action_at(
                                    &hitboxes, mouse.column, mouse.row,
                                )
                                .filter(|a| {
                                    *a != ratatui_shell::PTY_PANE_ACTION
                                        && !a.starts_with(
                                            ratatui_shell::INPUT_FOCUS_ACTION_PREFIX,
                                        )
                                })
                                .map(|a| {
                                    ((mouse.column, mouse.row), a.to_string())
                                });
                            app.pressed_flash = None;
                            // Pressing anywhere but a mod
                            // input field blurs it (#413):
                            // explicit focus, typing follows
                            // the click.
                            if let Some(id) = watcher.node.focused_input_id() {
                                let on_field = ratatui_shell::action_at(
                                    &hitboxes, mouse.column, mouse.row,
                                )
                                .is_some_and(|a| {
                                    a.starts_with(
                                        ratatui_shell::INPUT_FOCUS_ACTION_PREFIX,
                                    )
                                });
                                if !on_field {
                                    watcher.input(&id, "blur", "");
                                }
                            }
                            // Separator grab wins over click /
                            // text-select: drag-resize instead.
                            let frame = last_frame
                                .as_ref()
                                .map(|b| b.area)
                                .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                            let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_rows_len(&snap, &app, &args.cfg));
                            layout.normalize(frame.width);
                            // Shift at press means cross-pane
                            // select (#350), never resize grab.
                            let shift_press = mouse
                                .modifiers
                                .contains(KeyModifiers::SHIFT);
                            // A mod hitbox (button/input) wins
                            // over the separator grab: content
                            // flush to the dock border stays
                            // clickable, resize keeps the
                            // border line itself.
                            match if shift_press
                                || ratatui_shell::action_at(
                                    &hitboxes, mouse.column, mouse.row,
                                )
                                .is_some()
                            {
                                None
                            } else {
                                resize_hit(&geo, &args.cfg, mouse.column, mouse.row)
                            } {
                                Some(kind) => {
                                    app.enter_command(&snap);
                                    resize_drag = Some(start_resize_drag(&geo, kind, mouse.column, mouse.row));
                                    selection = None;
                                }
                                None => {
                                    // Focus on press, not only on
                                    // same-cell release (#59): a
                                    // click that drifts or becomes
                                    // a selection still switches
                                    // focus to the clicked pane.
                                    // Clicking a mod's pty_pane
                                    // focuses the host terminal
                                    // pane (#68): it looks like
                                    // the terminal, so typing
                                    // must go to the terminal.
                                    if needs_you_strip_at(&geo, &snap, mouse.column, mouse.row) {
                                        // Click strip (#398):
                                        // jump next blocked,
                                        // mouse parity Ctrl+j.
                                        if let Some(idx) = blocked_jump(&snap, app.selected, 1) {
                                            app.selected = idx;
                                            app.force_leave_pin_tab(&snap);
                                            app.sidebar_scroll = None;
                                            app.land_command(&snap);
                                            refresh_output(&mut snap, app.selected);
                                            last_action = Some(format!(
                                                "needs you: {}",
                                                snap.terminals[idx].label
                                            ));
                                            watcher.set_data(herdr_data(&snap, &app, &args));
                                        }
                                    } else if args.cfg.show_status_bar
                                        && mouse.row == geo.status_bar.y
                                    {
                                        // Status-bar click cycles
                                        // focus (#287): always a
                                        // visible route out of a
                                        // full-screen program,
                                        // even when an outer
                                        // multiplexer eats the
                                        // prefix chord.
                                        app.cycle_focus_sidebar(
                                            true,
                                            snap.terminals.len(),
                                            args.cfg.sidebar_visible,
                                            layout.mod_shown(),
                                        );
                                        app.enter_command(&snap);
                                        last_action = Some(format!(
                                            "COMMAND \u{b7} {} (click status bar cycles)",
                                            app.focus_pane.label()
                                        ));
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if args.cfg.show_tab_bar
                                        && mouse.row == geo.tab_bar.y
                                        && tab_at_snap(
                                            frame.width,
                                            &app,
                                            tab_bar_right_len(&snap, &args.cfg),
                                            mouse.column,
                                            Some(&snap),
                                            merged_cluster_x(
                                                &geo, &args.cfg, &app, &snap,
                                            ),
                                            args.cfg.click_bar
                                                != config::ClickBar::Off,
                                            args.cfg.icons,
                                        )
                                        .is_some_and(|i| {
                                            // Tab click exits the
                                            // space stack first
                                            // (refs #556), restoring
                                            // the return pane so
                                            // this tab saves it.
                                            if i != app.active_tab {
                                                exit_space_stack(&mut app, &snap);
                                            }
                                            app.switch_tab(i, &snap)
                                        })
                                    {
                                        // Click a tab (#97): switch,
                                        // keeping each tab's own
                                        // terminal/input/split;
                                        // clicking the active tab
                                        // restores its layout when
                                        // selection is outside the
                                        // tree (refs #639).
                                        // Navigation = COMMAND.
                                        app.land_command(&snap);
                                        refresh_output(&mut snap, app.selected);
                                        refresh_split_output(&mut snap, &app);
                                        last_action = Some(app.tab_switch_label());
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if ratatui_shell::action_at(&hitboxes, mouse.column, mouse.row)
                                        == Some(ratatui_shell::PTY_PANE_ACTION)
                                        && !snap.terminals.is_empty()
                                    {
                                        if shift_press {
                                            app.focus_pane = FocusPane::Pane;
                                        } else {
                                            app.enter_type(&snap);
                                        }
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if let Some(i) = split_click_index(
                                        &geo, &args.cfg, &app, &snap,
                                        mouse.column, mouse.row,
                                    ) {
                                        // Click a split sub-pane
                                        // (or a stack title row,
                                        // refs #351): select +
                                        // focus that terminal.
                                        let was_stack = stack_active(&app, &snap);
                                        app.selected = i;
                                        app.sidebar_scroll = None;
                                        if shift_press {
                                            app.focus_pane = FocusPane::Pane;
                                        } else {
                                            app.enter_type(&snap);
                                        }
                                        if was_stack {
                                            if let Some(indices) =
                                                stack_indices(&app, &snap)
                                            {
                                                if let Some(pos) = indices
                                                    .iter()
                                                    .position(|x| *x == i)
                                                {
                                                    last_action = Some(format!(
                                                        "stack {}/{} \u{2014} {} \u{b7} TYPE",
                                                        pos + 1,
                                                        indices.len(),
                                                        snap.terminals[i].address
                                                    ));
                                                }
                                            }
                                        }
                                        refresh_output(&mut snap, app.selected);
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if let Some((pane, hit)) = pane_at(
                                        &geo,
                                        &args.cfg,
                                        mouse.column,
                                        mouse.row,
                                        &windowed_sidebar_rows(
                                            &snap,
                                            &app,
                                            sidebar_inner_height(&geo, &app),
                                        ),
                                        sidebar_title_rows(&app),
                                    ) {
                                        // Double-click space
                                        // rename returns to
                                        // pre-click mode.
                                        let rename_maybe = matches!(
                                            hit,
                                            Some(SidebarHit::Space(_))
                                        );
                                        if rename_maybe {
                                            app.capture_rename_return(&snap);
                                        }
                                        match pane {
                                            FocusPane::Pane if !shift_press => {
                                                app.enter_type(&snap);
                                            }
                                            FocusPane::Pane => {
                                                app.focus_pane = pane;
                                            }
                                            _ => {
                                                app.focus_pane = pane;
                                                app.enter_command(&snap);
                                            }
                                        }
                                        if let Some(hit) = hit {
                                            let picked = matches!(
                                                hit,
                                                SidebarHit::Terminal(_) | SidebarHit::Space(_)
                                            );
                                            if let SidebarHit::Terminal(i) = hit {
                                                app.drag_target = app.selected_address(&snap);
                                                app.drag_pane = snap.terminals.get(i).map(|t| t.address.clone());
                                            }
                                            let (msg, refresh) =
                                                sidebar_click(&mut app, &snap, &args.cfg, hit);
                                            if rename_maybe && app.space_rename.is_none() {
                                                app.rename_return = None;
                                            }
                                            spawn_bookmark!();
                                            if picked {
                                                app.force_leave_pin_tab(&snap);
                                            }
                                            if refresh {
                                                refresh_output(&mut snap, app.selected);
                                            }
                                            if msg.is_some() {
                                                last_action = msg;
                                            }
                                        }
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    }
                                    // Bounds from the drawn geometry:
                                    // zoomed, the visible pane fills
                                    // the frame, so unzoomed rects
                                    // would clamp to a pane that is
                                    // not on screen (#304).
                                    let sel_geo = match app.zoom {
                                        Some(z) => zoomed_geometry_strips(
                                            frame, &args.cfg, &layout, z,
                                            strip_rows_len(&snap, &app, &args.cfg),
                                        ),
                                        None => geo,
                                    };
                                    let (bounds, cross_pane) =
                                        selection_bounds(
                                            &sel_geo, &args.cfg, &app, &snap,
                                            mouse.column, mouse.row,
                                            shift_press,
                                        );
                                    selection_interiors = cross_pane.then(|| {
                                        cross_pane_interiors(
                                            &sel_geo, &args.cfg, &app, &snap,
                                        )
                                    });
                                    selection = Some(Selection {
                                        anchor: (mouse.column, mouse.row),
                                        head: (mouse.column, mouse.row),
                                        bounds: Some(bounds),
                                        terminal: sel_geo.output.is_some_and(|o| {
                                            mouse.column >= o.x
                                                && mouse.column < o.x + o.width
                                                && mouse.row >= o.y
                                                && mouse.row < o.y + o.height
                                        }),
                                        cross_pane,
                                    });
                                }
                            }
                        }
                        MouseEventKind::Drag(MouseButton::Left)
                            if overlays.mouse_drag(mouse.column, mouse.row)
                                != overlay::OverlayMouse::Pass =>
                        {
                            // #192: dragging a window title bar.
                            selection = None;
                        }
                        MouseEventKind::Drag(MouseButton::Left) => {
                            // Pointer follows the drag so
                            // region hover outline (refs
                            // #573) leaves with it.
                            app.pointer =
                                Some((mouse.column, mouse.row));
                            // Dragging off a button cancels
                            // its pressed paint (refs #571);
                            // release will not click it.
                            app.pressed_button = None;
                            if let Some(drag) = resize_drag {
                                let frame = last_frame
                                    .as_ref()
                                    .map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_rows_len(&snap, &app, &args.cfg));
                                apply_resize_drag(
                                    &mut layout, drag, &geo, frame,
                                    mouse.column, mouse.row,
                                );
                                last_action = Some(match drag.kind {
                                    ResizeKind::Sidebar => {
                                        format!("sidebar {} — release to save", layout.sidebar_width)
                                    }
                                    ResizeKind::Split => {
                                        format!("{} — release to save", dock_label(&layout))
                                    }
                                });
                            } else if app.drag_pane.is_some() {
                                let frame = last_frame.as_ref().map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_rows_len(&snap, &app, &args.cfg));
                                let zone = drag_zone(&geo, mouse.column, mouse.row);
                                app.drag_ghost = Some(format!(
                                    "drag {} \u{2192} {zone} (release drop, Esc cancel)",
                                    app.drag_pane.as_deref().unwrap_or("")));
                                last_action = app.drag_ghost.clone();
                                if let Some(sel) = &mut selection {
                                    sel.head = (mouse.column, mouse.row);
                                }
                            } else if let Some(sel) = &mut selection {
                                // Drag from an image click
                                // region cancels the click
                                // (refs #573); it must not
                                // paint a text selection
                                // over the pixels.
                                if !ratatui_shell::region_at(
                                    &hitboxes, sel.anchor.0, sel.anchor.1,
                                ) {
                                    sel.head = (mouse.column, mouse.row);
                                }
                            }
                        }
                        MouseEventKind::Up(MouseButton::Left)
                            if !matches!(
                                overlays.mouse_up(mouse.column, mouse.row),
                                overlay::OverlayMouse::Pass
                            ) =>
                        {
                            // #192: overlay release — persist
                            // drags/closes, dispatch button
                            // clicks into that overlay's mod.
                            selection = None;
                            persist_kept!();
                            if let Some((id, action)) =
                                overlays.take_pending_click()
                            {
                                // Field-focus clicks are not
                                // status feedback: the internal
                                // action id must never show,
                                // and it would hide the hint.
                                if action.starts_with(
                                    ratatui_shell::INPUT_FOCUS_ACTION_PREFIX,
                                ) {
                                    last_action = None;
                                } else {
                                    last_action = Some(action.clone());
                                }
                                app.enter_command(&snap);
                                match action.as_str() {
                                    "quit" => break,
                                    // Close button: quit the
                                    // MOD, not the program.
                                    "close" => {
                                        if let Some((name, _, keep)) =
                                            overlays.close(&id)
                                        {
                                            if keep {
                                                persist_kept!();
                                            }
                                            last_action = Some(format!(
                                                "mod off: {name} (closed) \u{2014} {} m picker",
                                                prefix_label(
                                                    &args.cfg.prefix
                                                )
                                            ));
                                        }
                                    }
                                    "refresh" => { refresh_all!(); }
                                    "report_issue" => {
                                        last_action = execute_effects(
&mut terminal,
report_issue_effects(&args, &snap),
&mut notify_limiter,
)
.0;
                                    }
                                    _ => {
                                        if let Some(w) =
                                            overlays.watcher_mut(&id)
                                        {
                                            // Field click focuses
                                            // it (#413), not a
                                            // JS click handler.
                                            match action.strip_prefix(
                                                ratatui_shell::INPUT_FOCUS_ACTION_PREFIX,
                                            ) {
                                                Some(fid) => {
                                                    w.input(fid, "focus", "");
                                                }
                                                None => { w.click(&action); }
                                            }
                                        }
                                        let effects: Vec<(
                                            Option<String>,
                                            ratatui_shell::HostEffect,
                                        )> = overlays
                                            .watcher_mut(&id)
                                            .map(|w| w.take_effects())
                                            .unwrap_or_default()
                                            .into_iter()
                                            .map(|e| (Some(id.clone()), e))
                                            .collect();
                                        let (msg, quit) = handle_effects!(effects);
                                        if quit {
                                            break;
                                        }
                                        if let Some(msg) = msg {
                                            last_action = Some(msg);
                                        }
                                    }
                                }
                            }
                        }
                        MouseEventKind::Up(MouseButton::Left) => {
                            if let Some(addr) = app.drag_pane.take() {
                                app.drag_ghost = None;
                                selection = None;
                                let frame = last_frame.as_ref().map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_rows_len(&snap, &app, &args.cfg));
                                let zone = drag_zone(&geo, mouse.column, mouse.row);
                                if zone == "outside" {
                                    app.enter_command(&snap);
                                    last_action = Some("drag cancelled".into());
                                } else if zone == "tab" {
                                    // Move to tab under cursor.
                                    if let Some(i) = tab_at_snap(frame.width, &app, tab_bar_right_len(&snap, &args.cfg), mouse.column, Some(&snap), merged_cluster_x(&geo, &args.cfg, &app, &snap), args.cfg.click_bar != config::ClickBar::Off, args.cfg.icons) {
                                        if i != app.active_tab {
                                            if let Some(pos) = snap.terminals.iter().position(|t| t.address == addr) {
                                                app.selected = pos;
                                            }
                                            let targets: Vec<usize> = app.tabs.iter().enumerate().filter(|(j, _)| *j != app.active_tab).map(|(j, _)| j).collect();
                                            if let Some(sel) = targets.iter().position(|j| *j == i) {
                                                app.pane_picker = Some((true, sel));
                                                last_action = Some(app.activate_pane_picker(&snap, sel));
                                            }
                                        } else {
                                            app.enter_command(&snap);
                                            last_action = Some("drag cancelled \u{2014} same tab".into());
                                        }
                                    } else {
                                        app.enter_command(&snap);
                                    last_action = Some("drag cancelled".into());
                                    }
                                } else {
                                    let target = split_click_index(&geo, &args.cfg, &app, &snap, mouse.column, mouse.row)
                                        .and_then(|i| snap.terminals.get(i).map(|t| t.address.clone()))
                                        .or_else(|| app.drag_target.clone());
                                    match target {
                                        Some(target) => {
                                            last_action = Some(app.drop_drag(&snap, &addr, &target, zone));
                                            refresh_split_output(&mut snap, &app);
                                        }
                                        None => last_action = Some("drag cancelled".into()),
                                    }
                                }
                                watcher.set_data(herdr_data(&snap, &app, &args));
                            } else if let Some(drag) = resize_drag.take() {
                                // Release ends the resize and
                                // persists it; never a click,
                                // never a text selection.
                                persist_layout!(match drag.kind {
                                    ResizeKind::Sidebar => {
                                        format!("sidebar {}", layout.sidebar_width)
                                    }
                                    ResizeKind::Split => {
                                        dock_label(&layout)
                                    }
                                });
                            } else if let Some(mut sel) = selection {
                                sel.head = (mouse.column, mouse.row);
                                if sel.is_drag()
                                    && ratatui_shell::region_at(
                                        &hitboxes, sel.anchor.0, sel.anchor.1,
                                    )
                                {
                                    // Dragged off an image
                                    // click region: click
                                    // cancelled, no selection
                                    // copy (refs #573).
                                    app.pressed_button = None;
                                    selection = None;
                                    last_action =
                                        Some("click cancelled".into());
                                } else if sel.is_drag() {
                                    app.pressed_button = None;
                                    // Keep the highlight; copy now.
                                    selection = Some(sel);
                                    last_action = Some(copy_selection(
                                        &mut terminal,
                                        last_frame.as_ref(),
                                        last_wrap.as_ref(),
                                        selection_interiors.as_deref(),
                                        &sel,
                                    ));
                                } else {
                                    // Same cell: a click. Focus
                                    // the clicked pane first
                                    // (sidebar click also selects
                                    // that terminal), then dispatch
                                    // buttons exactly as before.
                                    selection = None;
                                    let frame = last_frame
                                        .as_ref()
                                        .map(|b| b.area)
                                        .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                    let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_rows_len(&snap, &app, &args.cfg));
                                    if geo.main.width > 0
                                        && sel.anchor.1 == geo.main.y
                                        && sel.anchor.0 > geo.main.x
                                        && (sel.anchor.0 as usize)
                                            < geo.main.x as usize
                                                + 2
                                                + display_width(&format!(
                                                    "mod: {}",
                                                    mod_short_name(&watcher.path)
                                                ))
                                    {
                                        // Click the mod pane
                                        // title (#175): open the
                                        // mod picker.
                                        open_picker!();
                                    } else if ratatui_shell::action_at(&hitboxes, sel.anchor.0, sel.anchor.1)
                                        == Some(ratatui_shell::PTY_PANE_ACTION)
                                        && !snap.terminals.is_empty()
                                    {
                                        if mouse.modifiers.contains(KeyModifiers::SHIFT) {
                                            app.focus_pane = FocusPane::Pane;
                                        } else {
                                            app.enter_type(&snap);
                                        }
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if let Some(i) = split_click_index(
                                        &geo, &args.cfg, &app, &snap,
                                        sel.anchor.0, sel.anchor.1,
                                    ) {
                                        // Stack (refs #351): the
                                        // Down press already
                                        // expanded this title and
                                        // the title window may
                                        // have shifted; re-hit-
                                        // testing on Up could
                                        // select a different pane.
                                        if !stack_active(&app, &snap) {
                                            app.selected = i;
                                            app.sidebar_scroll = None;
                                            if mouse.modifiers.contains(KeyModifiers::SHIFT) {
                                                app.focus_pane = FocusPane::Pane;
                                            } else {
                                                app.enter_type(&snap);
                                            }
                                            refresh_output(&mut snap, app.selected);
                                            watcher.set_data(herdr_data(&snap, &app, &args));
                                        }
                                    } else if let Some((pane, _hit)) = pane_at(
                                        &geo,
                                        &args.cfg,
                                        sel.anchor.0,
                                        sel.anchor.1,
                                        &windowed_sidebar_rows(&snap, &app, sidebar_inner_height(&geo, &app)),
                                        sidebar_title_rows(&app),
                                    )
                                    .filter(|_| {
                                        // Sidebar hits already ran
                                        // on Down at this cell
                                        // (#59); re-hit-testing on
                                        // Up would toggle a fold
                                        // back (refs #311) or, after
                                        // the window shifted, select
                                        // whatever row moved under
                                        // the cursor.
                                        !(args.cfg.sidebar_visible
                                            && sel.anchor.0 >= geo.sidebar.x
                                            && sel.anchor.0
                                                < geo.sidebar.x + geo.sidebar.width
                                            && sel.anchor.1 >= geo.sidebar.y
                                            && sel.anchor.1
                                                < geo.sidebar.y + geo.sidebar.height)
                                    }) {
                                        match pane {
                                            FocusPane::Pane
                                                if !mouse.modifiers.contains(KeyModifiers::SHIFT) =>
                                            {
                                                app.enter_type(&snap);
                                            }
                                            FocusPane::Pane => {
                                                app.focus_pane = pane;
                                            }
                                            _ => {
                                                app.focus_pane = pane;
                                                app.enter_command(&snap);
                                            }
                                        }
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    }
                                    if let Some(action) =
                                        ratatui_shell::action_at(
                                            &hitboxes,
                                            sel.anchor.0,
                                            sel.anchor.1,
                                        )
                                        .map(str::to_string)
                                    {
                                        // Landed click flashes
                                        // pressed briefly (refs
                                        // #571) so a worked click
                                        // never looks missed.
                                        // Motion off: held
                                        // highlight was enough.
                                        if args.cfg.motion
                                            && app.pressed_button.as_ref()
                                                .is_some_and(|(_, a)| *a == action)
                                        {
                                            app.pressed_flash = Some((
                                                sel.anchor,
                                                std::time::Instant::now()
                                                    + Duration::from_millis(180),
                                            ));
                                        }
                                        app.pressed_button = None;
                                        if action == ratatui_shell::PTY_PANE_ACTION {
                                            // Focus handled above.
                                        } else if let Some(id) = action
                                            .strip_prefix(
                                                ratatui_shell::INPUT_FOCUS_ACTION_PREFIX,
                                            )
                                            .map(str::to_string)
                                        {
                                            // Click a mod field
                                            // (#413): focus it, mod
                                            // owns typing until
                                            // Esc / click elsewhere.
                                            app.focus_pane = FocusPane::Mod;
                                            app.enter_command(&snap);
                                            last_action = None;
                                            watcher.input(&id, "focus", "");
                                            watcher.set_data(herdr_data(&snap, &app, &args));
                                        } else {
                                        app.enter_command(&snap);
                                        last_action = Some(action.clone());
                                        match action.as_str() {
                                            "quit" => break,
                                            // Close button: quit
                                            // the MOD, not the
                                            // program.
                                            "close" => {
                                                close_mod!("closed");
                                            }
                                            "refresh" => { refresh_all!(); }
                                            // Host-owned like
                                            // refresh/quit, so
                                            // the default mod's
                                            // [ Report issue ]
                                            // button works with
                                            // no mod handler.
                                            "report_issue" => {
                                                last_action = execute_effects(
&mut terminal,
report_issue_effects(&args, &snap),
&mut notify_limiter,
)
.0;
                                            }
                                            // Compat .on_click(fn)
                                            // handlers registered by
                                            // the mod itself.
                                            _ => {
                                                watcher.click(&action);
                                                let (msg, quit) = handle_effects!(
                                                    watcher
                                                        .take_effects()
                                                        .into_iter()
                                                        .map(|e| (None::<String>, e))
                                                        .collect::<Vec<_>>()
                                                );
                                                if quit {
                                                    break;
                                                }
                                                if let Some(msg) = msg {
                                                    last_action = Some(msg);
                                                }
                                            }
                                        }
                                        }
                                    }
                                }
                            }
                        }
                        // Pointer move (refs #301/#486):
                        // hover follows the wider hover
                        // zone; leaving icon+box starts
                        // the grace, not an instant clear.
                        // (Moved over a mouse-reporting
                        // program was forwarded above, and
                        // over the tooltip box was bridged
                        // above; Shift is the selection
                        // escape and clears hover.)
                        MouseEventKind::Moved => {
                            let frame = last_frame
                                .as_ref()
                                .map(|b| b.area)
                                .unwrap_or(ratatui::layout::Rect::new(
                                    0, 0, 100, 30,
                                ));
                            let kind = if mouse
                                .modifiers
                                .contains(KeyModifiers::SHIFT)
                                || overlays.top_modal().is_some()
                            {
                                None
                            } else {
                                chrome_hover_at(
                                    frame,
                                    &args.cfg,
                                    &app,
                                    &snap,
                                    &layout,
                                    mouse.column,
                                    mouse.row,
                                )
                                .map(|t| t.kind)
                            };
                            app.hover_pointer(
                                kind,
                                std::time::Instant::now(),
                            );
                            app.pointer = Some((mouse.column, mouse.row));
                            overlays.mouse_move(mouse.column, mouse.row);
                        }
                        // Wheel over the sidebar scrolls its
                        // rows (refs #311/#104): 3 lines per
                        // notch, selection/focus untouched.
                        // Pane wheel never reaches here
                        // (attach forwarding/scrollback guard
                        // above); picker/help wheel have
                        // their own guards; a modal overlay
                        // blocks it like paste.
                        MouseEventKind::ScrollDown
                        | MouseEventKind::ScrollUp
                            if overlays.top_modal().is_none() =>
                        {
                            let frame = last_frame
                                .as_ref()
                                .map(|b| b.area)
                                .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                            // Zoomed Sidebar fills the frame;
                            // zoomed Pane/Mod hides the
                            // sidebar, so no scroll there.
                            let geo = match app.zoom {
                                Some(FocusPane::Sidebar) => zoomed_geometry_strips(
                                    frame,
                                    &args.cfg,
                                    &layout,
                                    FocusPane::Sidebar,
                                    strip_rows_len(&snap, &app, &args.cfg),
                                ),
                                // Zoomed Pane/Mod: sidebar not
                                // on screen, wheel is the
                                // pane's (handled above).
                                Some(_) => {
                                    let mut geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_rows_len(&snap, &app, &args.cfg));
                                    geo.sidebar.width = 0;
                                    geo
                                }
                                None => pane_geometry(frame, &args.cfg, &layout),
                            };
                            let delta = if mouse.kind
                                == MouseEventKind::ScrollDown
                            {
                                3
                            } else {
                                -3
                            };
                            if sidebar_wheel(
                                &mut app,
                                &snap,
                                &geo,
                                &args.cfg,
                                mouse.column,
                                mouse.row,
                                delta,
                            ) {
                                selection = None;
                            }
                        }
                        _ => {}
                    },
                    // Paste never lands under the help overlay.
                    Event::Paste(text) if app.ask_line.is_some() => {
                        // Paste into the line: one line,
                        // never the pane.
                        if let Some(l) = &mut app.ask_line {
                            l.insert_str(&text);
                        }
                        ask_refresh_picker(&mut app, &snap);
                    }
                    Event::Paste(text) if app.sharing.dialog.is_some() => {
                        if let Some(sharing::Dialog::Join { invite, .. }) =
                            &mut app.sharing.dialog
                        {
                            *invite = text.trim().chars().take(512).collect();
                        }
                    }
                    Event::Paste(_) if app.sharing.guest.is_some() => {
                        last_action = Some(
                            "guest view is read-only \u{2014} paste is not sent to the host".into(),
                        );
                    }
                    Event::Paste(_) if app.help.is_some() || app.picker.is_some() || app.menu.is_some() || app.debug.open || app.locked || (overlays.top_modal().is_some() && overlays.top_input().is_none()) => {}
                    Event::Paste(text) if app.space_rename.is_some() => {
                        // Paste into rename field: one line,
                        // never the pane.
                        let clean: String = text
                            .chars()
                            .filter(|c| !c.is_control())
                            .collect();
                        if let Some(r) = &mut app.space_rename {
                            if r.selected_all {
                                r.text.clear();
                                r.cursor = 0;
                                r.selected_all = false;
                            }
                            let room = 64usize.saturating_sub(r.text.chars().count());
                            let insert: String = clean.chars().take(room).collect();
                            let mut chars: Vec<char> = r.text.chars().collect();
                            for (i, c) in insert.chars().enumerate() {
                                chars.insert(r.cursor + i, c);
                            }
                            r.cursor += insert.chars().count();
                            r.text = chars.into_iter().collect();
                        }
                    }
                    Event::Paste(text) => {
                        // Bracketed paste (#84): text, never
                        // keys — no submit/focus/selection
                        // side effects. Refused outside the
                        // pane so it cannot land wrong.
                        selection = None;
                        app.prefix_pending = false;
                                    app.prefix_since = None;
                        if let Some((oid, fid, _kind)) = overlays.top_input() {
                            // Paste into the focused overlay
                            // field (#413), same folding.
                            if let Some(w) = overlays.watcher_mut(&oid) {
                                w.input(&fid, "paste", &text);
                            }
                            let effects: Vec<(
                                Option<String>,
                                ratatui_shell::HostEffect,
                            )> = overlays
                                .watcher_mut(&oid)
                                .map(|w| w.take_effects())
                                .unwrap_or_default()
                                .into_iter()
                                .map(|e| (Some(oid.clone()), e))
                                .collect();
                            let (msg, quit_effect) =
                                handle_effects!(effects);
                            if quit_effect {
                                break;
                            }
                            last_action = msg;
                        } else if layout.mod_shown()
                            && app.focus_pane == FocusPane::Mod
                            && watcher.node.focused_input_id().is_some()
                        {
                            // Bracketed paste into the focused
                            // mod field (#413): newlines fold
                            // to spaces in JS, never submit.
                            let id = watcher.node.focused_input_id().unwrap();
                            watcher.input(&id, "paste", &text);
                            let (msg, quit_effect) = handle_effects!(
                                watcher
                                    .take_effects()
                                    .into_iter()
                                    .map(|e| (None::<String>, e))
                                    .collect::<Vec<_>>()
                            );
                            if quit_effect {
                                break;
                            }
                            // No "pasted N chars" feedback:
                            // the field itself shows it, and
                            // feedback would truncate the
                            // Esc/Enter hint mid-phrase.
                            last_action = msg;
                        } else if app.typing(&snap) && attach_state.is_some() {
                            // Attached: paste is program input,
                            // bracketed when it asked (#287).
                            let n = text.chars().count();
                            if let Some((handle, grid)) = &mut attach_state {
                                grid.reset_scroll();
                                handle.send(attach::paste_to_bytes(
                                    &text,
                                    grid.bracketed_paste(),
                                ));
                            }
                            last_action = Some(format!("pasted {n} chars"));
                        } else if app.typing(&snap) {
                            let (n, truncated) = app.paste(&text);
                            last_action = Some(if truncated {
                                format!("pasted {n} chars (truncated)")
                            } else {
                                format!("pasted {n} chars")
                            });
                        } else {
                            last_action = Some(
                                if app.handover(&snap) { "HANDOVER: paste held \u{b7} watch only \u{b7} prefix+o hand back".into() } else { "COMMAND: paste not sent \u{2014} i type first".into() },
                            );
                        }
                    }
                    Event::Resize(_, _) => {
                        // Coordinates no longer match the frame.
                        selection = None;
                        resize_drag = None;
                    }
                    _ => {}
                }
            }
        }
        // Stop X capture on the way out (refs #468).
        if let Some(bytes) = xwin.stop() {
            let _ = terminal.backend_mut().write_all(&bytes);
            let _ = terminal.backend_mut().flush();
        }
        // Delete our outer clones on the way out (refs
        // #456); placeholder cells die with alt screen.
        if outer_caps.kitty {
            let mut out = std::mem::take(&mut pending_deletes);
            if let Some(g) = &pane_graphics {
                for id in g.placed_outer_ids() {
                    out.extend(graphics::delete_bytes(id));
                }
            }
            out.extend(mod_gfx.delete_all());
            if !out.is_empty() {
                let _ = terminal.backend_mut().write_all(&out);
                let _ = terminal.backend_mut().flush();
            }
        }
        Ok(())
    })();

    if let Some((_, stop)) = &feed {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    // Restore via the guard (#84) — same path as panic /
    // partial setup, idempotent.
    drop(terminal);
    guard.restore_now();
    result
}

#[cfg(test)]
mod tests;

fn main() {
    let args = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => return,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let result = if (args.force || args.dry_run) && args.install_mod.is_none() {
        Err("--force and --dry-run only apply to --install-mod".to_string())
    } else if let Some(src) = &args.install_mod {
        install_mod_cmd(&args, src)
    } else if let Some(path) = &args.run_mod {
        run_mod_cmd(&args, path)
    } else if args.list_mods {
        list_mods_cmd(&args)
    } else if args.snapshot {
        snapshot(&args)
    } else if args.report_issue {
        report_issue(&args)
    } else if args.debug {
        debug_cmd(&args)
    } else if args.check {
        check(&args)
    } else {
        run_tui(args)
    };
    if let Err(e) = result {
        eprintln!("herdr-rtui: {e}");
        std::process::exit(1);
    }

    #[test]
    fn real_tabs_keep_own_terminal_input_split() {
        // #97: default main tab; new tab, switch by index /
        // cycle / click region, per-tab input+split, close.
        let mut snap = hc::demo_snapshot("test");
        let mut app = App::default();
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs[0].name, "main");
        app.selected = 0;
        app.focus_pane = FocusPane::Pane;
        app.input = "echo main".into();
        app.input_cursor = 9;
        // New tab (menu/mod, or prefix+c stack-off):
        // demo terminal in a new tab.
        let idx = demo_new_terminal(&mut snap);
        app.new_tab("shell4", &snap);
        app.selected = idx;
        app.input = "ls".into();
        app.input_cursor = 2;
        app.split = Some(PaneTree::pair(
            &snap.terminals[0].address.clone(),
            SplitDir::Vertical,
            &snap.terminals[idx].address.clone(),
        ));
        assert_eq!(app.tab_label(), "tab 2/2 shell4");
        // prefix+p back: main input restored, no split.
        assert!(app.cycle_tab(false, &snap));
        assert_eq!(app.selected, 0);
        assert_eq!(app.input, "echo main");
        assert!(app.split.is_none());
        // prefix+2 / click region for tab 2.
        assert_eq!(tab_at(100, &app, 7, 14), Some(1));
        assert!(app.switch_tab(1, &snap));
        assert_eq!(app.selected, idx);
        assert_eq!(app.input, "ls");
        assert!(app.split.is_some());
        // prefix+n wraps to main; prefix+x closes tab 2,
        // terminal itself stays in the list.
        assert!(app.cycle_tab(true, &snap));
        assert!(app.switch_tab(1, &snap));
        app.split = None;
        assert!(app.close_tab(&snap));
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(snap.terminals.len(), 4);
        assert!(!app.close_tab(&snap), "last tab stays");
        assert!(!app.cycle_tab(true, &snap));
    }

}
