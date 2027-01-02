//! TUI event loop: terminal restore guard, no-hc
//! notice/demo confirm and the whole `run_tui` loop.
//!
//! Principle: none — orchestration only.
//! Class: glue.
//! Boundary: event loop routes to owning modules; new domain behaviour belongs in the owning module, not here.
//! Stock upstream: works — no upstream shape of its own.

use crate::{config, hc, App};
use crate::{ASK_VERBS, AltOutcome, Args, AskChip, AskChipKind, AskKind, BadgeClick, BadgeOwner, ChromeKind, ContextMenu, ContextTarget, EVENT_REFRESH_MIN, FocusDir, FocusPane, HostRequestDispatcher, HostRequestDone, InputMode, KeyDispatch, LayoutState, MOTION_FRAME, MachineState, ModDock, ModPicker, NotifyLimiter, PaneTree, PendingSpawn, PickerRow, RenameTarget, RequestTarget, ResizeDrag, ResizeKind, Selection, SplitResizeDrag, SelectionWrap, StackState, SidebarHit, SpaceId, SplitDir, alt_digit, alt_direction, alt_direction_action, alt_direction_outcome, alt_page, alt_pass_hint, alt_pass_reason, alt_shift_digit, apply_direction_action, apply_reach, apply_read_result, apply_resize_drag, apply_set_badge, apply_space_labels, ask_at_tokens, ask_close_return, ask_delivered_text, ask_line_rect, ask_master, ask_open, ask_picker_rows, ask_refresh_picker, ask_resolve_token, ask_sent_toast, ask_source, attach, attach_backoff, attach_mouse_forward, badge_click, badge_owner_alive, blocked_indices, blocked_jump, chord_for_key, chord_label, chrome_at, chrome_hover_at, context_items, context_rect, context_target_at, context_title, chrome_vivid, close_nothing_hint, cm_acknowledge, color, commit_rename, copy_selection, cross_pane_interiors, cycle_stack, debug_panel_rect, demo_echo, demo_new_terminal_in, dir_door_claimed, dir_mod_matches, dispatch_program_keys, display_width, dock_label, divider_at, drag_zone, draw, enrich_agent_detection, event_refresh_now, events_label, execute_effects, leave_space_stack, enter_space_stack, fail_placeholder, graphics, hc_key_name, help_lines, herdr_data, hover_deadlines, hover_tooltip_box_at, hover_tooltip_icon_name, hover_tooltip_svg, hover_tooltip_target, hover_wake_in, inherit_space_identity, is_main_anchor, is_main_tab, llm_config_path, machine_nodes, menu_items, menu_rect, menu_window_start, merged_cluster_x, tab_bar_layout, tab_suffix_w, mod_graphics, mod_input_cycle, mod_input_op, mod_short_name, mode_after_action, motion_active, needs_you_strip_at, origin_spawn_machine, osc52_copy, overlay, pane_at, pane_copy_id, pane_geometry, pane_geometry_strips, pane_neighbor, pending_candidate, picker_rect, picker_visible_rows, prefix_label, pretty_mod_hotkey, project_mods_here, project_mods_refresh, read_poll_delay, read_poll_want, refresh_output, refresh_split_output, report_issue_effects, resize_hit, resolve_key_dispatch, run_command_verb, ConfigPage, config_cycle_value, config_panel_rect, config_panel_window, config_panel_close, config_apply_change, run_spawn_machine, run_spawn_opens_new_tab, selected_pane_inner, selection_bounds, set_motion_phase, sharing, sharing_create, sharing_dialog_layout, sharing_fetch, sharing_poll, sharing_rpc, sharing_rpc_checked, idle_expand_key, select_sidebar_row, sidebar_click, sidebar_inner_height, sidebar_zones, sidebar_title_rows, sidebar_wheel, smart_esc_rule, snapshot_same, space_default_name, space_spawn_labels, space_stack_view_only_refusal, split_click_index, split_refusal, stack_active, stack_indices, stack_pane_route, start_resize_drag, step_dock_size, step_sidebar_width, strip_rows_len, swap_placeholder, switch_mod, tab_bar_right_len, tab_index_for_number, terminal_machine_id, terminal_space_id, time_deadline_dirty, toggle_float, float_rect, toggle_space_stack, toggle_stack, unfocus_feedback, unique_terminal_name, unknown_command_hint, which_key_deadline, which_key_wake_in, windowed_sidebar_rows, worktree_root, xwindow, zoomed_geometry_strips};
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyModifiers, MouseButton, MouseEventKind,
};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use ratatui::style::{Color};
use ratatui::{Terminal};
use ratatui_shell::{Hitbox};
use std::io::{Stdout, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Terminal restore (#84): raw mode + alternate screen +
/// mouse capture + bracketed paste must come off on every
/// exit path — normal return, early `?` after partial
/// setup, and panic. A static flag makes restore
/// idempotent so the panic hook and the RAII guard can
/// both attempt it; only the first actually runs.
pub(crate) static TERMINAL_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(crate) fn restore_terminal() {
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
pub(crate) struct TerminalGuard {
    pub(crate) restore: fn(),
    pub(crate) armed: bool,
}

impl TerminalGuard {
    fn new() -> Self {
        TerminalGuard { restore: restore_terminal, armed: true }
    }
    pub(crate) fn restore_now(&mut self) {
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
pub(crate) fn install_panic_restore_hook() {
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
pub(crate) fn no_hc_notice(snap: &hc::Snapshot, binary: Option<&Path>) -> String {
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
pub(crate) fn confirm_demo_or_quit(args: &Args, snap: &hc::Snapshot) -> Result<bool, String> {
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

pub(crate) fn run_tui(mut args: Args) -> Result<(), String> {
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
    // Auto-prune provably-dead leaves from main +
    // ordinary tabs before slot sync (refs #754):
    // startup-dead panes stop re-synthesizing as
    // unavailable slots; flagged/pin keep theirs.
    // Status names the prune once, below.
    let pruned = app.prune_dead_slots(&mut snap);
    let prune_notice = (!pruned.is_empty()).then(|| {
        format!("pruned {} unavailable", pruned.len())
    });
    // Restart lands the last active tab (refs #645):
    // sync its dead-pane slot first, then load it so
    // selection/stack/tree are that tab's, never an
    // arbitrary pane under its name.
    app.sync_unavailable_slots(&mut snap);
    app.load_tab(&snap);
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
    // Internal web dashboard (refs #782): first TUI
    // ensures the headless daemon brain (async link
    // thread; startup never waits on it), registers as a
    // frontend so web focus/badges are real. Demo and
    // "web": false never spawn a daemon.
    let web_target = crate::web::DaemonTarget {
        session: args.cfg.session.clone(),
        hc_socket: args.cfg.socket.clone(),
        config_file: args.overrides.config_file.clone(),
        headless_socket: None,
    };
    let web_link = if args.demo {
        app.web_error = Some("demo: web dashboard off".into());
        None
    } else if !args.cfg.web.enabled {
        app.web_error = Some("web disabled by config (\"web\": false)".into());
        None
    } else {
        Some(crate::web::spawn_tui_link(
            web_target.clone(),
            crate::VERSION.to_string(),
            format!("tui:{}", std::process::id()),
        ))
    };
    let mut web_register_sig = String::new();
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
        .or(prune_notice)
        .or_else(|| {
            // Tab-restore repairs (refs #645) surface
            // at startup, like config errors below.
            app.restore_notices.first().map(|n| {
                if app.restore_notices.len() > 1 {
                    format!("{n} (+{} more, see --check)",
                        app.restore_notices.len() - 1)
                } else {
                    n.clone()
                }
            })
        })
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
    // Floatable pane drag (refs #667): (resize?, grab
    // offset inside the float rect). Title row moves,
    // bottom-right corner resizes; release persists.
    let mut float_drag: Option<(bool, u16, u16)> = None;
    // Split divider drag (refs #300 slice 1): anchored
    // at grab-time weights; release keeps the new
    // weights (layout_tabs persist on change).
    let mut split_resize_drag: Option<SplitResizeDrag> = None;
    // Flowchart drag-pan / double-click reset for the
    // dock mod (refs #774); overlays own theirs.
    let mut flow_mouse = ratatui_shell::flowchart::FlowMouse::default();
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
                        #[cfg(any(unix, windows))]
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
                if matches!(kind, ChromeKind::NewSpace | ChromeKind::RenameSpace | ChromeKind::RenameSpaceAt(_)) {
                    app.capture_rename_return(&snap);
                }
                app.context_menu = None;
                // Copy / context-target rows (refs #780)
                // never steal typing from the selected
                // pane just to act on the clicked thing;
                // their handlers land focus/mode as part
                // of the chosen action itself.
                if !matches!(
                    kind,
                    ChromeKind::CopyPaneId(_)
                        | ChromeKind::TypePane(_)
                        | ChromeKind::RemoveTabOnlyAt(_)
                        | ChromeKind::SpaceOpen(_)
                        | ChromeKind::SpaceStackView(_)
                        | ChromeKind::RenameSpaceAt(_)
                        | ChromeKind::BookmarkSpaceAt(_)
                ) {
                    app.enter_command(&snap);
                }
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
                    ChromeKind::FlagTab(i) => {
                        // Tab flag (refs #631/#780): the
                        // flag cell is the active tab;
                        // a context row may name another
                        // tab — switch to it as part of
                        // the chosen action, then flag it.
                        if i != app.active_tab {
                            app.switch_tab(i, &snap);
                            app.land_command(&snap);
                            refresh_output(&mut snap, app.selected);
                            refresh_split_output(&mut snap, &app);
                        }
                        pending_actions
                            .push_back(config::Action::PinToggle);
                    }
                    ChromeKind::CopyPaneId(i) => {
                        // Copy only (refs #627): clicking
                        // the t-id never selects a pane,
                        // switches tab, or steals typing
                        // focus — the identity may name a
                        // pane in another tab.
                        if let Some(t) = snap.terminals.get(i) {
                            let text = pane_copy_id(&snap, t);
                            let backend = terminal.backend_mut();
                            let _ = backend
                                .write_all(osc52_copy(&text).as_bytes());
                            let _ = backend.flush();
                            last_action =
                                Some(format!("copied {text} (OSC 52)"));
                        }
                    }
                    ChromeKind::PinTab(i) => {
                        // switch_tab exits a space stack
                        // uniformly (refs #644), menu tab
                        // rows included (refs #646).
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
                    ChromeKind::TabOverflow => {
                        // +N marker (refs #646): open the
                        // menu on the first tab row — every
                        // tab is a switch row there.
                        app.help = None;
                        app.picker = None;
                        let items =
                            menu_items(&args.cfg, &app, &snap, &layout);
                        app.menu = Some(
                            items
                                .iter()
                                .position(|(_, _, kind, _)| {
                                    matches!(kind, ChromeKind::PinTab(_))
                                })
                                .unwrap_or(0),
                        );
                        last_action = Some(
                            "tabs: j/k move, Enter switch, Esc close".into(),
                        );
                    }
                    ChromeKind::ClosePane(i)
                    | ChromeKind::CloseUnavailable(i) => {
                        pending_actions
                            .push_back(config::Action::KillPane(i));
                    }
                    ChromeKind::RemoveAllUnavailable => {
                        app.menu = None;
                        last_action = Some(
                            app.remove_all_unavailable_slots(&mut snap),
                        );
                        watcher.set_data(herdr_data(&snap, &app, &args));
                    }
                    ChromeKind::SidebarGroup(si, gi) => {
                        // Branch door (refs #768): same
                        // action as the sidebar row click.
                        app.focus_pane = FocusPane::Sidebar;
                        let (msg, refresh) = sidebar_click(
                            &mut app,
                            &snap,
                            &args.cfg,
                            SidebarHit::Group(si, gi),
                        );
                        if refresh {
                            refresh_output(&mut snap, app.selected);
                        }
                        if msg.is_some() {
                            last_action = msg;
                        }
                        watcher.set_data(herdr_data(&snap, &app, &args));
                    }
                    ChromeKind::SidebarCounts(si, gi) => {
                        app.focus_pane = FocusPane::Sidebar;
                        let (msg, _) = sidebar_click(
                            &mut app,
                            &snap,
                            &args.cfg,
                            SidebarHit::Counts(si, gi),
                        );
                        if msg.is_some() {
                            last_action = msg;
                        }
                        watcher.set_data(herdr_data(&snap, &app, &args));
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
                    ChromeKind::ShareTab => {
                        app.menu = None;
                        let tab = &app.tabs[app.active_tab];
                        if is_main_anchor(tab) {
                            last_action = Some(
                                "share tab: main follows the sidebar — flag/copy it to a named tab first".into(),
                            );
                        } else {
                            let tree = tab.split.clone().or_else(|| {
                                tab.selected_address
                                    .clone()
                                    .map(|a| crate::layout::PaneTree::leaf(&a))
                            });
                            match tree {
                                None => {
                                    last_action =
                                        Some("share tab: no pane in this tab".into());
                                }
                                Some(tree) => {
                                    let descriptor = crate::tab_share::descriptor_for_tab(
                                        &format!("tab-{}", app.active_tab),
                                        &tab.name,
                                        tree,
                                        tab.float.as_ref().map(|f| f.address.clone()),
                                        None,
                                        false,
                                    );
                                    match crate::tab_share::host_share_tab(
                                        &descriptor,
                                        args.cfg.session.as_deref(),
                                        "guest",
                                    ) {
                                        Ok((invite, qr)) => {
                                            app.sharing.dialog =
                                                Some(sharing::Dialog::Created {
                                                    invite,
                                                    qr,
                                                    summary: format!(
                                                        "tab {} · viewer · 1h · dock mod not included",
                                                        descriptor.name
                                                    ),
                                                    scroll: 0,
                                                });
                                            last_action = Some(
                                                "share tab: invite shown once — c copies, Esc closes".into(),
                                            );
                                        }
                                        Err(e) => last_action = Some(e),
                                    }
                                }
                            }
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
                    ChromeKind::TypePane(i) => {
                        // Context TYPE (refs #780):
                        // selecting the clicked pane is
                        // part of this chosen action.
                        if snap.terminals.get(i).is_some() {
                            app.selected = i;
                            app.sidebar_scroll = None;
                            app.force_leave_pin_tab(&snap);
                            if app.enter_type(&snap) {
                                last_action = Some(format!(
                                    "TYPE \u{b7} {}",
                                    snap.terminals[i].label
                                ));
                            } else {
                                last_action = Some(
                                    "TYPE: pane unavailable or agent writer".into(),
                                );
                            }
                            refresh_output(&mut snap, app.selected);
                        }
                    }
                    ChromeKind::RemoveTabOnlyAt(i) => {
                        // Context remove-tab-only
                        // (refs #780): clicked tab,
                        // panes keep running.
                        match app.remove_tab_view(&snap, i) {
                            Ok(msg) => {
                                refresh_output(&mut snap, app.selected);
                                refresh_split_output(&mut snap, &app);
                                let _ = args
                                    .cfg
                                    .persist_pinned_tabs(&app.pinned_tabs());
                                last_action = Some(msg);
                            }
                            Err(msg) => last_action = Some(msg),
                        }
                    }
                    ChromeKind::SpaceOpen(si) => {
                        // Context open space (refs
                        // #780): land on that space's
                        // pane in COMMAND without the
                        // stack overlay; an empty
                        // bookmark spawns there, like
                        // its sidebar row click.
                        let sp = app.spaces(&snap).get(si).cloned();
                        match sp {
                            None => {
                                last_action = Some("space gone".into());
                            }
                            Some(sp) if sp.bookmark && sp.terminals == 0 => {
                                if sp.unavailable {
                                    last_action = Some(format!(
                                        "bookmark {} unavailable (dir/machine gone)",
                                        sp.id.label()
                                    ));
                                } else {
                                    leave_space_stack(&mut app);
                                    app.selected_space_row =
                                        Some(sp.id.clone());
                                    app.bookmark_spawn = Some(sp.id.clone());
                                    last_action = Some(format!(
                                        "bookmark {}: starting shell\u{2026}",
                                        sp.id.label()
                                    ));
                                }
                            }
                            Some(sp) => {
                                let members: Vec<usize> = snap
                                    .terminals
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, t)| {
                                        terminal_space_id(&snap, t) == sp.id
                                    })
                                    .map(|(i, _)| i)
                                    .collect();
                                if members.is_empty() {
                                    last_action = Some(format!(
                                        "space {}: no live panes",
                                        sp.id.label()
                                    ));
                                } else {
                                    leave_space_stack(&mut app);
                                    app.active_space = Some(sp.id.clone());
                                    app.selected_space_row =
                                        Some(sp.id.clone());
                                    app.selected_group_row = None;
                                    app.selected_machine = None;
                                    app.folded_spaces.remove(&sp.id);
                                    app.folded_machines
                                        .remove(&sp.id.machine);
                                    app.accordion_apply(&snap, &sp.id);
                                    if !members.contains(&app.selected) {
                                        app.selected = app
                                            .space_last_used
                                            .get(&sp.id)
                                            .and_then(|addr| {
                                                members.iter().copied().find(
                                                    |&i| {
                                                        &snap.terminals[i]
                                                            .address
                                                            == addr
                                                    },
                                                )
                                            })
                                            .unwrap_or(members[0]);
                                    }
                                    app.sidebar_scroll = None;
                                    app.force_leave_pin_tab(&snap);
                                    app.land_command(&snap);
                                    refresh_output(
                                        &mut snap,
                                        app.selected,
                                    );
                                    last_action = Some(format!(
                                        "space {} open \u{b7} {} pane{} \u{b7} i type",
                                        sp.id.label(),
                                        members.len(),
                                        if members.len() == 1 {
                                            ""
                                        } else {
                                            "s"
                                        }
                                    ));
                                }
                            }
                        }
                    }
                    ChromeKind::SpaceStackView(si) => {
                        // Context stack view (refs
                        // #780): same entry as the
                        // space-row name click, minus
                        // double-click rename timing.
                        let sp = app.spaces(&snap).get(si).cloned();
                        match sp {
                            None => {
                                last_action = Some("space gone".into());
                            }
                            Some(sp) => {
                                app.selected_space_row =
                                    Some(sp.id.clone());
                                match enter_space_stack(
                                    &mut app, &snap, &sp.id,
                                ) {
                                    Some(msg) => {
                                        refresh_output(
                                            &mut snap,
                                            app.selected,
                                        );
                                        last_action = Some(msg);
                                    }
                                    None => {
                                        last_action = Some(format!(
                                            "space {}: no live panes to stack",
                                            sp.id.label()
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    ChromeKind::RenameSpaceAt(si) => {
                        let sp = app.spaces(&snap).get(si).cloned();
                        match sp {
                            Some(sp)
                                if app.start_space_rename(
                                    &snap, &sp.id, false,
                                ) =>
                            {
                                last_action = Some(format!(
                                    "rename space {} \u{2014} type, Enter keeps, Esc cancels",
                                    sp.id.label()
                                ));
                            }
                            _ => {
                                app.rename_return = None;
                                last_action =
                                    Some("rename space: no space".into());
                            }
                        }
                    }
                    ChromeKind::BookmarkSpaceAt(si) => {
                        let sp = app.spaces(&snap).get(si).cloned();
                        last_action = Some(match sp {
                            Some(sp) => match app.toggle_bookmark(&sp.id) {
                                Some(now) => {
                                    let rows = app.bookmark_rows();
                                    match args.cfg.persist_bookmarks(&rows) {
                                        Ok(_) => format!(
                                            "bookmark {} {}",
                                            sp.id.label(),
                                            if now {
                                                "saved"
                                            } else {
                                                "removed (panes keep running)"
                                            }
                                        ),
                                        Err(e) => {
                                            format!("bookmark save failed: {e}")
                                        }
                                    }
                                }
                                None => {
                                    "bookmark: legacy space has no dir"
                                        .into()
                                }
                            },
                            None => "bookmark: space gone".into(),
                        });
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
                    ChromeKind::WebOpen => {
                        app.menu = None;
                        if let Some(link) = &web_link {
                            link.paused.store(
                                false,
                                std::sync::atomic::Ordering::SeqCst,
                            );
                        }
                        // Refresh info first: port/token may
                        // have rotated since startup.
                        if let Ok(info) = crate::web::ensure_daemon(
                            &web_target,
                            crate::VERSION,
                        ) {
                            let web = info.get("web").cloned().unwrap_or_default();
                            app.web_url = web.get("url").and_then(|v| v.as_str()).map(str::to_string);
                            app.web_link = web.get("link").and_then(|v| v.as_str()).map(str::to_string);
                            app.web_error = web.get("error").and_then(|v| v.as_str()).map(str::to_string);
                            let desktop = info.get("desktop").cloned().unwrap_or_default();
                            app.desktop_on = desktop.get("on").and_then(|v| v.as_bool());
                            app.desktop_switchable = desktop.get("switchable").and_then(|v| v.as_bool());
                            app.desktop_reason = desktop.get("reason").and_then(|v| v.as_str()).map(str::to_string).filter(|r| !r.is_empty());
                            app.desktop_reason_short = desktop.get("reason_short").and_then(|v| v.as_str()).map(str::to_string).filter(|r| !r.is_empty());
                        }
                        last_action = Some(match &app.web_link {
                            Some(link) => match crate::web::open_dashboard(link) {
                                Ok(()) => format!(
                                    "web dashboard: {}",
                                    app.web_url.clone().unwrap_or_default()
                                ),
                                Err(e) => e,
                            },
                            None => app
                                .web_error
                                .clone()
                                .unwrap_or_else(|| "web dashboard starting\u{2026}".into()),
                        });
                    }
                    ChromeKind::WebCopyLink => {
                        app.menu = None;
                        last_action = Some(match &app.web_link {
                            Some(link) => {
                                let backend = terminal.backend_mut();
                                let _ = backend
                                    .write_all(osc52_copy(link).as_bytes());
                                let _ = backend.flush();
                                "web dashboard link copied (OSC 52)".into()
                            }
                            None => app
                                .web_error
                                .clone()
                                .unwrap_or_else(|| "web dashboard: no link yet".into()),
                        });
                    }
                    ChromeKind::WebRotate => {
                        app.menu = None;
                        if let Some(link) = &web_link {
                            link.paused.store(
                                false,
                                std::sync::atomic::Ordering::SeqCst,
                            );
                        }
                        last_action = Some(
                            match crate::web::daemon_request(
                                &web_target,
                                "tui-menu",
                                serde_json::json!({"id": 1, "type": "web-rotate"}),
                            ) {
                                Ok(reply) => {
                                    let web = reply.get("web").cloned().unwrap_or_default();
                                    app.web_url = web.get("url").and_then(|v| v.as_str()).map(str::to_string);
                                    app.web_link = web.get("link").and_then(|v| v.as_str()).map(str::to_string);
                                    app.web_error = web.get("error").and_then(|v| v.as_str()).map(str::to_string);
                                    "web token rotated: old links/sessions dead, copy the new link".into()
                                }
                                Err(e) => format!("web rotate failed: {e}"),
                            },
                        );
                    }
                    ChromeKind::DesktopSwitch => {
                        app.menu = None;
                        // Same daemon-owned switch as HUD
                        // Stop / web card (refs #849).
                        // Unknown current state toggles;
                        // the daemon names any refusal.
                        let mut req = serde_json::json!({
                            "id": 1, "type": "desktop-switch",
                        });
                        if let Some(on) = app.desktop_on {
                            req["on"] = serde_json::json!(!on);
                        }
                        last_action = Some(
                            match crate::web::daemon_request(
                                &web_target,
                                "tui-menu",
                                req,
                            ) {
                                Ok(reply) => {
                                    let desktop = reply
                                        .get("desktop")
                                        .cloned()
                                        .unwrap_or_default();
                                    app.desktop_on = desktop
                                        .get("on")
                                        .and_then(|v| v.as_bool());
                                    app.desktop_switchable = desktop
                                        .get("switchable")
                                        .and_then(|v| v.as_bool());
                                    app.desktop_reason = desktop
                                        .get("reason")
                                        .and_then(|v| v.as_str())
                                        .map(str::to_string)
                                        .filter(|r| !r.is_empty());
                                    app.desktop_reason_short = desktop
                                        .get("reason_short")
                                        .and_then(|v| v.as_str())
                                        .map(str::to_string)
                                        .filter(|r| !r.is_empty());
                                    match app.desktop_on {
                                        Some(true) => "desktop HUD on".into(),
                                        // Named reason, not a
                                        // generic swallow
                                        // (refs #849 reopen).
                                        Some(false) => app
                                            .desktop_reason
                                            .clone()
                                            .unwrap_or_else(|| {
                                                "desktop HUD off \u{b7} menu or web dashboard turns it back on".into()
                                            }),
                                        None => "desktop HUD switch sent".into(),
                                    }
                                }
                                Err(e) => {
                                    format!("desktop HUD switch failed: {e}")
                                }
                            },
                        );
                    }
                    ChromeKind::WebStopDaemon => {
                        app.menu = None;
                        if let Some(link) = &web_link {
                            link.paused.store(
                                true,
                                std::sync::atomic::Ordering::SeqCst,
                            );
                        }
                        last_action = Some(
                            match crate::web::daemon_request(
                                &web_target,
                                "tui-menu",
                                serde_json::json!({"id": 1, "type": "daemon-stop"}),
                            ) {
                                Ok(_) => {
                                    app.web_url = None;
                                    app.web_link = None;
                                    app.web_error = Some(
                                        "daemon stopped; web dashboard menu restarts it".into(),
                                    );
                                    "web daemon stopped; panes keep running".into()
                                }
                                Err(e) => format!("daemon stop failed: {e}"),
                            },
                        );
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
                        snap.socket.clone(),
                        snap.live,
                        workdir.clone(),
                        worktree_root(&args.cfg),
                        llm_config_path(),
                        hc_binary.clone(),
                        web_link.as_ref().map(|_| {
                            crate::host::WebJobContext {
                                target: web_target.clone(),
                                version: crate::VERSION.to_string(),
                                source: format!(
                                    "mod:{}",
                                    mod_short_name(&watcher.path)
                                ),
                            }
                        }),
                    ) {
                        rejected.push(done);
                    }
                }
                for (overlay_id, generation, req) in overlay_requests {
                    let web_ctx = web_link.as_ref().map(|_| {
                        crate::host::WebJobContext {
                            target: web_target.clone(),
                            version: crate::VERSION.to_string(),
                            source: format!("mod:overlay-{overlay_id}"),
                        }
                    });
                    if let Err(done) = host_requests.submit(
                        RequestTarget::Overlay {
                            id: overlay_id,
                            generation,
                        },
                        req,
                        snap.socket.clone(),
                        snap.live,
                        workdir.clone(),
                        worktree_root(&args.cfg),
                        llm_config_path(),
                        hc_binary.clone(),
                        web_ctx,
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
                        // Panel targets are submitted only by
                        // the headless panel host, never here.
                        RequestTarget::Panel { .. } => {}
                        _ => {}
                    }
                }
                // Child sessions (refs #812): sweep stale
                // owners first (hot reload / switch / overlay
                // close kills the process group, no orphans),
                // then deliver streamed lines/exit. Drain is
                // bounded per frame; the bounded host queue
                // backpressures a flooding child.
                ratatui_shell::child::retain_owners(
                    "dock:",
                    &[format!("dock:{}", watcher.generation())],
                );
                ratatui_shell::child::retain_owners(
                    "overlay:",
                    &overlays.child_owners(),
                );
                for event in ratatui_shell::child::drain_events(
                    "dock:", 256,
                ) {
                    if event.owner
                        == format!("dock:{}", watcher.generation())
                    {
                        frame_dirty |= watcher.deliver_child(
                            event.child_id,
                            &event.kind,
                            &event.payload,
                        );
                    }
                }
                for event in ratatui_shell::child::drain_events(
                    "overlay:", 256,
                ) {
                    // overlay:<id>:<generation>; ids are
                    // host-minted without colons.
                    let rest = event
                        .owner
                        .strip_prefix("overlay:")
                        .unwrap_or_default();
                    if let Some((id, generation)) =
                        rest.rsplit_once(':')
                    {
                        if let Ok(generation) =
                            generation.parse::<u64>()
                        {
                            frame_dirty |= overlays.deliver_child(
                                id,
                                generation,
                                event.child_id,
                                &event.kind,
                                &event.payload,
                            );
                        }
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
            // Web dashboard link (refs #782): daemon info
            // for the menu, focus requests move real TUI
            // focus (COMMAND landing, typing never stolen),
            // registration keeps focus/badges live in web.
            if let Some(link) = &web_link {
                while let Ok(ev) = link.events.try_recv() {
                    match ev {
                        crate::web::TuiEvent::Info(info) => {
                            let web = info.get("web").cloned().unwrap_or_default();
                            let desktop = info.get("desktop").cloned().unwrap_or_default();
                            app.desktop_on = desktop.get("on").and_then(|v| v.as_bool());
                            app.desktop_switchable = desktop.get("switchable").and_then(|v| v.as_bool());
                            app.desktop_reason = desktop.get("reason").and_then(|v| v.as_str()).map(str::to_string).filter(|r| !r.is_empty());
                            app.desktop_reason_short = desktop.get("reason_short").and_then(|v| v.as_str()).map(str::to_string).filter(|r| !r.is_empty());
                            app.web_url = web
                                .get("url")
                                .and_then(|v| v.as_str())
                                .map(str::to_string);
                            app.web_link = web
                                .get("link")
                                .and_then(|v| v.as_str())
                                .map(str::to_string);
                            app.web_error = web
                                .get("error")
                                .and_then(|v| v.as_str())
                                .map(str::to_string);
                            frame_dirty = true;
                        }
                        crate::web::TuiEvent::PlanNeedsYou { count } => {
                            if app.plan_needs_you != count {
                                app.plan_needs_you = count;
                                frame_dirty = true;
                            }
                        }
                        crate::web::TuiEvent::Notice(msg) => {
                            if app.web_url.is_none() {
                                app.web_error = Some(msg.clone());
                            }
                            last_action = Some(msg);
                            frame_dirty = true;
                        }
                        crate::web::TuiEvent::ConfigChanged { key } => {
                            // Web Global tab saved (refs
                            // #787 slice 2): same live
                            // reload as prefix+Shift+r,
                            // toast names the key.
                            app.config_apply_key = Some(key.clone());
                            app.config_toast = Some(format!(
                                "config {key} changed in web · reloaded"
                            ));
                            pending_actions.push_back(
                                config::Action::ReloadConfig,
                            );
                            frame_dirty = true;
                        }
                        crate::web::TuiEvent::Focus { pane } => {
                            if let Some(i) = snap
                                .terminals
                                .iter()
                                .position(|t| t.address == pane)
                            {
                                app.selected = i;
                                app.sidebar_scroll = None;
                                app.land_command(&snap);
                                refresh_output(&mut snap, app.selected);
                                watcher.set_data(herdr_data(&snap, &app, &args));
                                last_action =
                                    Some(format!("web focus: {pane}"));
                            } else {
                                last_action = Some(format!(
                                    "web focus: pane {pane} not in this TUI snapshot"
                                ));
                            }
                            frame_dirty = true;
                        }
                    }
                }
                let mut badges: Vec<serde_json::Value> = Vec::new();
                if let Some(badge) = &app.badge {
                    badges.push(serde_json::json!({
                        "mod": badge.mod_name, "text": badge.text,
                    }));
                }
                for (name, text) in &app.pinned_badges {
                    badges.push(serde_json::json!({
                        "mod": name, "text": text,
                    }));
                }
                let register = serde_json::json!({
                    "id": 2, "type": "register-frontend",
                    "kind": "tui",
                    "name": format!("tui:{}", std::process::id()),
                    "focus": app.selected_address(&snap),
                    "badges": badges,
                    // Show rtui identity (refs #852):
                    // pid + WINDOWID/DISPLAY/Wayland as
                    // the terminal reported them.
                    "window": crate::web::terminal_window_value(),
                });
                let sig = register.to_string();
                if sig != web_register_sig {
                    web_register_sig = sig;
                    let _ = link.updates.send(register);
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
            app.attach_scrollback = attach_state
                .as_ref()
                .map_or(0, |(_, g)| g.scrolled());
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
                    || app.config_panel.is_some()
                    || app.picker.is_some()
                    || app.menu.is_some()
                    || app.context_menu.is_some()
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
            // Auto-prune first (refs #754): a pane that
            // died while another tab was active leaves
            // main/ordinary trees here, and the persist
            // below writes the cleaned layout.
            {
                let pruned = app.prune_dead_slots(&mut snap);
                if !pruned.is_empty() {
                    last_action = Some(format!(
                        "pruned {} unavailable",
                        pruned.len()
                    ));
                    frame_dirty = true;
                }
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
                        // Right-click context menu is
                        // modal (refs #780): j/k/arrows
                        // move, Enter runs the row on
                        // its clicked target, Esc/q
                        // cancels changing nothing
                        // (no selection/mode/focus/
                        // layout move). It can open
                        // over TYPE via header/sidebar,
                        // so it wins before typing
                        // dispatch; synthetic queued
                        // actions still run first.
                        if app.context_menu.is_some()
                            && !(key.code == KeyCode::F(13)
                                && !pending_actions.is_empty())
                        {
                            let frame = last_frame
                                .as_ref()
                                .map(|b| b.area)
                                .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                            let target = app
                                .context_menu
                                .as_ref()
                                .unwrap()
                                .target
                                .clone();
                            let items = context_items(
                                frame, &args.cfg, &app, &snap, &layout, &target,
                            );
                            match key.code {
                                KeyCode::Esc | KeyCode::Char('q') => {
                                    app.context_menu = None;
                                    last_action =
                                        Some("menu closed".into());
                                }
                                KeyCode::Down | KeyCode::Char('j') => {
                                    if let Some(menu) =
                                        &mut app.context_menu
                                    {
                                        menu.sel = (menu.sel + 1)
                                            .min(items.len().saturating_sub(1));
                                    }
                                }
                                KeyCode::Up | KeyCode::Char('k') => {
                                    if let Some(menu) =
                                        &mut app.context_menu
                                    {
                                        menu.sel =
                                            menu.sel.saturating_sub(1);
                                    }
                                }
                                KeyCode::Enter => {
                                    let sel = app
                                        .context_menu
                                        .as_ref()
                                        .map(|m| m.sel)
                                        .unwrap_or(0);
                                    if let Some((label, hint, kind, enabled)) =
                                        items.get(sel).cloned()
                                    {
                                        if enabled {
                                            app.context_menu = None;
                                            chrome_execute!(kind);
                                            spawn_bookmark!();
                                        } else {
                                            // Disabled: name
                                            // the reason, menu
                                            // stays open.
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
                        // `/config` panel (refs #636): modal,
                        // owns every key; typing filters and
                        // never leaks to the pane. Tab
                        // switches Settings|Keys, Left/Right/
                        // Enter cycle a scalar (save + queued
                        // live reload), Esc/q closes restoring
                        // previous focus/mode. j/k move only
                        // with an empty filter (else they type).
                        if app.config_panel.is_some()
                            && !(key.code == KeyCode::F(13)
                                && !pending_actions.is_empty())
                        {
                            let mut apply: Option<(String, String)> = None;
                            let mut close = false;
                            {
                                let panel = app.config_panel.as_mut().unwrap();
                                match key.code {
                                    KeyCode::Esc => close = true,
                                    KeyCode::Tab | KeyCode::BackTab => {
                                        panel.page = match panel.page {
                                            ConfigPage::Settings => ConfigPage::Keys,
                                            ConfigPage::Keys => ConfigPage::Settings,
                                        };
                                        panel.sel = 0;
                                        panel.note = match panel.page {
                                            ConfigPage::Keys => Some(
                                                "read-only · edit keys.json".into(),
                                            ),
                                            ConfigPage::Settings => {
                                                args.cfg.config_read_only_reason()
                                            }
                                        };
                                    }
                                    KeyCode::Down => {
                                        panel.move_sel(&args.cfg, 1);
                                    }
                                    KeyCode::Up => {
                                        panel.move_sel(&args.cfg, -1);
                                    }
                                    KeyCode::PageDown => {
                                        panel.move_sel(&args.cfg, 10);
                                    }
                                    KeyCode::PageUp => {
                                        panel.move_sel(&args.cfg, -10);
                                    }
                                    KeyCode::Left
                                    | KeyCode::Right
                                    | KeyCode::Enter => {
                                        if panel.page == ConfigPage::Keys {
                                            panel.note = Some(
                                                "read-only · edit keys.json".into(),
                                            );
                                        } else {
                                            let dir = if key.code == KeyCode::Left {
                                                -1
                                            } else {
                                                1
                                            };
                                            let rows =
                                                panel.filtered_settings(&args.cfg);
                                            if let Some(row) =
                                                rows.get(panel.sel.min(rows.len().saturating_sub(1)))
                                            {
                                                match config_cycle_value(row, dir) {
                                                    Some(value) => {
                                                        apply = Some((
                                                            row.key.clone(),
                                                            value,
                                                        ));
                                                    }
                                                    None => {
                                                        panel.note = Some(format!(
                                                            "{} · edit settings.json",
                                                            row.key
                                                        ));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    KeyCode::Backspace => {
                                        panel.filter.pop();
                                        panel.sel = 0;
                                    }
                                    KeyCode::Char('q')
                                        if panel.filter.is_empty()
                                            && key.modifiers.is_empty() =>
                                    {
                                        close = true;
                                    }
                                    KeyCode::Char('j')
                                        if panel.filter.is_empty()
                                            && key.modifiers.is_empty() =>
                                    {
                                        panel.move_sel(&args.cfg, 1);
                                    }
                                    KeyCode::Char('k')
                                        if panel.filter.is_empty()
                                            && key.modifiers.is_empty() =>
                                    {
                                        panel.move_sel(&args.cfg, -1);
                                    }
                                    KeyCode::Char(c)
                                        if !key.modifiers.intersects(
                                            KeyModifiers::CONTROL
                                                | KeyModifiers::ALT
                                                | KeyModifiers::SUPER
                                                | KeyModifiers::META,
                                        ) && !c.is_control() =>
                                    {
                                        panel.filter.push(c);
                                        panel.sel = 0;
                                    }
                                    _ => {}
                                }
                                panel.clamp_sel(&args.cfg);
                            }
                            if let Some((k, v)) = apply {
                                match config_apply_change(
                                    &mut app,
                                    &args.cfg,
                                    &k,
                                    &v,
                                ) {
                                    Ok(toast) => {
                                        if let Some(panel) =
                                            &mut app.config_panel
                                        {
                                            panel.note = Some(toast.clone());
                                        }
                                        last_action = Some(toast);
                                        pending_actions.push_back(
                                            config::Action::ReloadConfig,
                                        );
                                    }
                                    Err(e) => {
                                        if let Some(panel) =
                                            &mut app.config_panel
                                        {
                                            panel.note = Some(e.clone());
                                        }
                                        last_action = Some(e);
                                    }
                                }
                            }
                            if close {
                                config_panel_close(&mut app, &snap);
                                last_action =
                                    Some("/config closed".into());
                            }
                            watcher.set_data(herdr_data(&snap, &app, &args));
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
                                    // `/config <key>` Tab
                                    // completion (refs #636):
                                    // unique key prefix completes.
                                    let config_completed = {
                                        let text = app
                                            .ask_line
                                            .as_ref()
                                            .map(|l| l.text.trim().to_string())
                                            .unwrap_or_default();
                                        let mut parts = text.split_whitespace();
                                        if parts.next() == Some("config")
                                            && text.contains(char::is_whitespace)
                                        {
                                            let prefix = parts.next().unwrap_or("");
                                            let hits: Vec<String> = args
                                                .cfg
                                                .config_rows()
                                                .into_iter()
                                                .map(|r| r.key)
                                                .filter(|k| k.starts_with(prefix))
                                                .collect();
                                            if hits.len() == 1 {
                                                if let Some(l) = &mut app.ask_line {
                                                    l.text = format!("config {} ", hits[0]);
                                                    l.cursor = l.text.chars().count();
                                                }
                                                Some(hits[0].clone())
                                            } else {
                                                None
                                            }
                                        } else {
                                            None
                                        }
                                    };
                                    let completed = config_completed.or_else(|| app.ask_line.as_mut().and_then(|l| {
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
                                    }));
                                    keep_msg = Some(match completed {
                                        Some(v) => format!("/{v}"),
                                        None => {
                                            "commands: handover helper split name help config".into()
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
                                        mode, ttl_secs, route, field, ..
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
                                            3 => *route = route.cycle(dir),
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
                                    // Inactive \u{00d7} close keeps
                                    // place (refs #643 F5):
                                    // only an active-tab close
                                    // lands focus anew.
                                    let was_active = idx == app.active_tab;
                                    let _ = app.close_tab_at(idx, &snap);
                                    refresh_all!();
                                    if was_active {
                                        app.land_command(&snap);
                                    }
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
                            && app.context_menu.is_none()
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
                                        // Landed space switch
                                        // leaves a space stack
                                        // (refs #644).
                                        leave_space_stack(&mut app);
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
                                    // Focused stack (refs
                                    // #351/#723): j/k cycle
                                    // only that stack; h/l and
                                    // plain-pane j/k move
                                    // spatially between visible
                                    // panes below.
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
                                    let in_stack = stack_msg.is_some();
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
                                config::Action::FloatToggle => {
                                    // Floatable pane (refs
                                    // #667): view state over
                                    // the untouched split
                                    // tree; remembered rect
                                    // seeds the float.
                                    last_action = Some(toggle_float(
                                        &mut app,
                                        &snap,
                                        &prefix_label(&args.cfg.prefix),
                                        args.cfg.float_pane_rect,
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
                                                let _ = app.close_tab_at(idx, &snap);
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
                                    // `/config` live extras
                                    // (refs #636): debug overlay
                                    // toggles now, sidebar width
                                    // moves the live layout.
                                    match app.config_apply_key.take().as_deref() {
                                        Some("debug_overlay") => {
                                            app.debug.open = args.cfg.debug_overlay;
                                        }
                                        Some("sidebar_width") => {
                                            layout.sidebar_width =
                                                args.cfg.sidebar_width.clamp(16, 60);
                                        }
                                        _ => {}
                                    }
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
                                    last_action = Some(
                                        app.config_toast.take().unwrap_or_else(|| {
                                            format!(
                                                "config reloaded (theme {})",
                                                args.cfg.palette.name
                                            )
                                        }),
                                    );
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
                                                app.sync_stack_flag();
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
                                            app.sync_stack_flag();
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
                                            stack_pane_route(&action)
                                        };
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
                                        (Some(_), None) if stack_pane => Some(
                                            "stacked pane refused \u{2014} no selected pane to stack with; select a pane first, nothing spawned"
                                                .into(),
                                        ),
                                        (Some(_), Some(prev)) if stack_pane
                                            && app.split.as_ref().is_some_and(|t| !t.contains(prev)) => Some(
                                            "stacked pane refused \u{2014} selected pane is not in this tab layout; select a layout pane first, nothing spawned"
                                                .into(),
                                        ),
                                        (Some(_), None)
                                            if matches!(
                                                action,
                                                config::Action::SplitVertical
                                                    | config::Action::SplitHorizontal
                                            ) =>
                                        {
                                            // Never spawn a lone
                                            // pane and call it a
                                            // split (refs #727
                                            // silent split).
                                            Some(
                                                "split refused \u{2014} no selected pane to split; select a pane first, nothing spawned"
                                                    .into(),
                                            )
                                        }
                                        (Some(_), Some(_)) if stack_pane => None,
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
                                        let mut split_note = String::new();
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
                                                // Stack pane joins /
                                                // starts a Stack node
                                                // (refs #723); split
                                                // lands beside the
                                                // focused node/stack.
                                                app.normalize_legacy_stack(prev);
                                                let placed = match &mut app.split {
                                                    Some(tree) if stack_pane => {
                                                        tree.stack_new(prev, &new_addr)
                                                    }
                                                    Some(tree) => {
                                                        tree.split(prev, d, &new_addr)
                                                    }
                                                    None if stack_pane => {
                                                        app.split = PaneTree::stack(
                                                            vec![prev.clone(), new_addr.clone()],
                                                            &new_addr,
                                                        );
                                                        app.split.is_some()
                                                    }
                                                    None => {
                                                        app.split = Some(
                                                            PaneTree::pair(
                                                                prev, d, &new_addr,
                                                            ),
                                                        );
                                                        true
                                                    }
                                                };
                                                if placed {
                                                    app.zoom = None;
                                                    // Whole-tab stack
                                                    // flag follows the
                                                    // tree (refs #723):
                                                    // partial/multi is
                                                    // not all-stack.
                                                    let all = app
                                                        .split
                                                        .as_ref()
                                                        .is_some_and(|t| {
                                                            t.stack_state()
                                                                == StackState::All
                                                        });
                                                    app.stack = all;
                                                    if !all {
                                                        app.stack_restore = None;
                                                    }
                                                } else {
                                                    split_note = " \u{b7} split failed: target pane not in this tab, new pane shown alone".into();
                                                }
                                            } else {
                                                split_note = " \u{b7} split failed: spawn returned the same pane".into();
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
                                            "{what}: {} \u{b7} TYPE{}{split_note}",
                                            snap.terminals[idx].label,
                                            if space_stack_spawn {
                                                " \u{00b7} space stack"
                                            } else if stack_pane && split_note.is_empty() {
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
                                                match App::resolve_mod_space(&spaces, &id) {
                                                    Ok(sid) => {
                                                        if app.mod_space_select(&snap, &sid) {
                                                            refresh_output(&mut snap, app.selected);
                                                            msg = Some(format!("space: {}", sid.label()));
                                                        } else {
                                                            msg = Some(fail(&cmd, format!("space {id:?} has no selectable terminal")));
                                                        }
                                                    }
                                                    Err(e) => msg = Some(fail(&cmd, e)),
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
                                                // Switch to its owning tab
                                                // (refs #641), never strand
                                                // the selection on the
                                                // active tab.
                                                match resolve_term(&snap, &id) {
                                                    Some(idx) => match app.mod_tab_select(&snap, idx) {
                                                        Ok(m) => {
                                                            refresh_output(&mut snap, app.selected);
                                                            refresh_split_output(&mut snap, &app);
                                                            msg = Some(m);
                                                        }
                                                        Err(e) => msg = Some(fail(&cmd, e)),
                                                    },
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
                                            // Addressed close resolves
                                            // the target pane's owning
                                            // tab or refuses (refs
                                            // #641); it never queues
                                            // the generic CloseTab,
                                            // which kills the active
                                            // tab's unshared panes
                                            // when the target sits
                                            // outside its tree.
                                            // View-only: the terminal
                                            // keeps running
                                            // (`terminal.kill` kills).
                                            let result = if has("id") || has("pane") {
                                                let id = get_s("id").or_else(|| get_s("pane")).unwrap_or_default();
                                                match resolve_term(&snap, &id) {
                                                    Some(idx) => {
                                                        let addr = snap.terminals[idx].address.clone();
                                                        if cmd == "tab.close" {
                                                            app.mod_close_tab(&snap, &addr)
                                                        } else {
                                                            app.mod_close_pane(&snap, &addr)
                                                        }
                                                    }
                                                    None => Err(format!("unknown id {id:?}")),
                                                }
                                            } else if cmd == "tab.close" {
                                                app.remove_tab_view(&snap, app.active_tab)
                                            } else {
                                                match app.selected_address(&snap) {
                                                    Some(addr) => app.mod_close_pane(&snap, &addr),
                                                    None => Err("no pane selected".into()),
                                                }
                                            };
                                            match result {
                                                Ok(m) => {
                                                    refresh_output(&mut snap, app.selected);
                                                    refresh_split_output(&mut snap, &app);
                                                    let _ = args.cfg.persist_pinned_tabs(&app.pinned_tabs());
                                                    msg = Some(format!("{m} (approx)"));
                                                }
                                                Err(e) => msg = Some(fail(&cmd, e)),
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
                                                    // A space stack's
                                                    // return tab
                                                    // follows its tab
                                                    // (refs #644).
                                                    if let Some(st) = &mut app.space_stack {
                                                        if st.return_tab == cur {
                                                            st.return_tab = t;
                                                        } else {
                                                            if st.return_tab > cur {
                                                                st.return_tab -= 1;
                                                            }
                                                            if st.return_tab >= t {
                                                                st.return_tab += 1;
                                                            }
                                                        }
                                                    }
                                                    app.reorder_tabs();
                                                    msg = Some(format!("tab moved: {}", app.tab_label()));
                                                }
                                                _ => msg = Some(fail(&cmd, "tab.move needs index>=1 or by, within range".into())),
                                            }
                                        }
                                        "terminal.pin" => {
                                            // Addressed pane only
                                            // (refs #641): never
                                            // toggle the active pin.
                                            match (get_s("terminal"), get_b("pinned")) {
                                                (Some(id), Some(pinned)) => match resolve_term(&snap, &id) {
                                                    Some(idx) => match app.mod_set_pinned(&snap, idx, pinned) {
                                                        Ok(m) => {
                                                            let _ = args.cfg.persist_pinned_tabs(&app.pinned_tabs());
                                                            msg = Some(m);
                                                        }
                                                        Err(e) => msg = Some(fail(&cmd, e)),
                                                    },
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
                                                            let mut split_note = String::new();
                                                            if split_dir.is_some() && prev_address.is_none() {
                                                                split_note = "; split failed: no selected pane, new pane shown alone".into();
                                                            }
                                                            if let (Some(d), Some(prev)) = (split_dir, &prev_address) {
                                                                // Split follows
                                                                // the pane to
                                                                // its tab
                                                                // (refs #630).
                                                                app.prepare_split(&snap, prev);
                                                                let new_addr = snap.terminals[idx].address.clone();
                                                                if new_addr != *prev {
                                                                    let placed = match &mut app.split {
                                                                        Some(tree) => tree.split(prev, d, &new_addr),
                                                                        None => { app.split = Some(PaneTree::pair(prev, d, &new_addr)); true }
                                                                    };
                                                                    if placed {
                                                                        app.zoom = None;
                                                                        if app.split.as_ref().is_some_and(|t| {
                                                                            t.stack_state() != StackState::All
                                                                        }) {
                                                                            app.stack = false;
                                                                            app.stack_restore = None;
                                                                        }
                                                                    } else {
                                                                        split_note = "; split failed: target pane not in this tab, new pane shown alone".into();
                                                                    }
                                                                } else {
                                                                    split_note = "; split failed: spawn returned the same pane".into();
                                                                }
                                                            }
                                                            if focus {
                                                                app.selected = idx;
                                                                app.enter_type(&snap);
                                                            }
                                                            refresh_output(&mut snap, app.selected);
                                                            refresh_split_output(&mut snap, &app);
                                                            msg = Some(format!(
                                                                "{cmd}: {} (approx{}{}){split_note}",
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
                                    // within current machine. A
                                    // landed cycle leaves a
                                    // space stack; a failed one
                                    // keeps it (refs #644).
                                    if let Some(id) = app.cycle_space(&snap, true) {
                                        leave_space_stack(&mut app);
                                        app.force_leave_pin_tab(&snap);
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
                                    } else if let Some(msg) =
                                        idle_expand_key(&mut app, &snap, false)
                                    {
                                        // h re-collapses expanded
                                        // plain panes before
                                        // folding (refs #768).
                                        last_action = Some(msg);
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
                                    } else if let Some(msg) =
                                        idle_expand_key(&mut app, &snap, true)
                                    {
                                        // l expands collapsed
                                        // plain panes in place
                                        // (refs #768); folded
                                        // buckets unfold below.
                                        last_action = Some(msg);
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
                                    } else if app.focus_pane
                                        == FocusPane::Sidebar
                                    {
                                        // Row stops (refs
                                        // #768): branch rows
                                        // are j/k stops, plain
                                        // collapsed panes are
                                        // not.
                                        match select_sidebar_row(
                                            &mut app, &snap, true,
                                        ) {
                                            Some(msg) => {
                                                if msg.is_some() {
                                                    last_action = msg;
                                                }
                                            }
                                            None => {
                                                app.selected_group_row =
                                                    None;
                                                app.select_visible(
                                                    &snap, true,
                                                );
                                            }
                                        }
                                        refresh_output(&mut snap, app.selected);
                                    } else {
                                        app.selected_group_row = None;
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
                                    } else if app.focus_pane
                                        == FocusPane::Sidebar
                                    {
                                        match select_sidebar_row(
                                            &mut app, &snap, false,
                                        ) {
                                            Some(msg) => {
                                                if msg.is_some() {
                                                    last_action = msg;
                                                }
                                            }
                                            None => {
                                                app.selected_group_row =
                                                    None;
                                                app.select_visible(
                                                    &snap, false,
                                                );
                                            }
                                        }
                                        refresh_output(&mut snap, app.selected);
                                    } else {
                                        app.selected_group_row = None;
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
                                        && app.selected_group_row.is_some() =>
                                {
                                    // Branch door keyboard
                                    // parity (refs #768):
                                    // Enter stacks the
                                    // worktree j/k landed on.
                                    let (id, key) = app
                                        .selected_group_row
                                        .clone()
                                        .unwrap();
                                    let pos = app
                                        .spaces(&snap)
                                        .iter()
                                        .position(|sp| sp.id == id)
                                        .and_then(|si| {
                                            app.spaces(&snap)[si]
                                                .groups
                                                .iter()
                                                .position(|g| {
                                                    g.key == key
                                                })
                                                .map(|gi| (si, gi))
                                        });
                                    if let Some((si, gi)) = pos {
                                        let (msg, refresh) =
                                            sidebar_click(
                                                &mut app,
                                                &snap,
                                                &args.cfg,
                                                SidebarHit::Group(si, gi),
                                            );
                                        if refresh {
                                            refresh_output(
                                                &mut snap,
                                                app.selected,
                                            );
                                        }
                                        if msg.is_some() {
                                            last_action = msg;
                                        }
                                    } else {
                                        app.selected_group_row = None;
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
                    // `/config` panel mouse (refs #636):
                    // wheel moves selection, click a row
                    // selects it, click the selected row
                    // cycles its value, click outside closes.
                    Event::Mouse(mouse) if app.config_panel.is_some() => {
                        let frame = last_frame
                            .as_ref()
                            .map(|b| b.area)
                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                        let rect = config_panel_rect(frame);
                        match mouse.kind {
                            MouseEventKind::ScrollDown => {
                                if let Some(panel) = &mut app.config_panel {
                                    panel.move_sel(&args.cfg, 1);
                                }
                            }
                            MouseEventKind::ScrollUp => {
                                if let Some(panel) = &mut app.config_panel {
                                    panel.move_sel(&args.cfg, -1);
                                }
                            }
                            MouseEventKind::Down(MouseButton::Left) => {
                                let inside = mouse.column >= rect.x
                                    && mouse.column < rect.x + rect.width
                                    && mouse.row >= rect.y
                                    && mouse.row < rect.y + rect.height;
                                if !inside {
                                    config_panel_close(&mut app, &snap);
                                    last_action =
                                        Some("/config closed".into());
                                } else {
                                    // Inner row 0 = filter,
                                    // then the row window.
                                    let inner_h =
                                        rect.height.saturating_sub(2) as usize;
                                    let clicked = (mouse.row as usize)
                                        .saturating_sub(rect.y as usize + 2);
                                    let mut apply: Option<(String, String)> =
                                        None;
                                    if let Some(panel) =
                                        &mut app.config_panel
                                    {
                                        let total =
                                            panel.row_count(&args.cfg);
                                        let (start, count) =
                                            config_panel_window(
                                                panel.sel, total, inner_h,
                                            );
                                        if clicked < count {
                                            let idx = start + clicked;
                                            if idx == panel.sel
                                                && panel.page
                                                    == ConfigPage::Settings
                                            {
                                                let rows = panel
                                                    .filtered_settings(
                                                        &args.cfg,
                                                    );
                                                if let Some(row) =
                                                    rows.get(idx)
                                                {
                                                    match config_cycle_value(
                                                        row, 1,
                                                    ) {
                                                        Some(value) => {
                                                            apply = Some((
                                                                row.key
                                                                    .clone(),
                                                                value,
                                                            ));
                                                        }
                                                        None => {
                                                            panel.note =
                                                                Some(format!(
                                                                    "{} · edit settings.json",
                                                                    row.key
                                                                ));
                                                        }
                                                    }
                                                }
                                            } else {
                                                panel.sel = idx;
                                            }
                                        }
                                    }
                                    if let Some((k, v)) = apply {
                                        match config_apply_change(
                                            &mut app,
                                            &args.cfg,
                                            &k,
                                            &v,
                                        ) {
                                            Ok(toast) => {
                                                if let Some(panel) =
                                                    &mut app.config_panel
                                                {
                                                    panel.note =
                                                        Some(toast.clone());
                                                }
                                                last_action = Some(toast);
                                                pending_actions.push_back(
                                                    config::Action::ReloadConfig,
                                                );
                                            }
                                            Err(e) => {
                                                if let Some(panel) =
                                                    &mut app.config_panel
                                                {
                                                    panel.note =
                                                        Some(e.clone());
                                                }
                                                last_action = Some(e);
                                            }
                                        }
                                    }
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
                    // Right-click context menu mouse
                    // (refs #780): hover/wheel move,
                    // left-click a row runs it on the
                    // clicked target, left-click
                    // outside cancels changing
                    // nothing, right-click another
                    // target retargets, right-click
                    // the same target (or inside the
                    // menu) closes. Modal; nothing
                    // reaches panes underneath.
                    Event::Mouse(mouse) if app.context_menu.is_some() => {
                        let frame = last_frame
                            .as_ref()
                            .map(|b| b.area)
                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                        let menu = app.context_menu.clone().unwrap();
                        let items = context_items(
                            frame, &args.cfg, &app, &snap, &layout, &menu.target,
                        );
                        let rect = context_rect(frame, menu.x, menu.y, &items);
                        let visible =
                            rect.height.saturating_sub(2) as usize;
                        let start = menu_window_start(
                            menu.sel,
                            items.len(),
                            visible,
                        );
                        let row = (mouse.row >= rect.y + 1
                            && mouse.row < rect.y + rect.height - 1
                            && mouse.column >= rect.x
                            && mouse.column < rect.x + rect.width)
                            .then(|| {
                                start + (mouse.row - rect.y - 1) as usize
                            })
                            .filter(|i| *i < items.len());
                        let inside = mouse.column >= rect.x
                            && mouse.column < rect.x + rect.width
                            && mouse.row >= rect.y
                            && mouse.row < rect.y + rect.height;
                        match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) =>
                                match row {
                                    Some(i) => {
                                        let (label, hint, kind, enabled) =
                                            items[i].clone();
                                        if enabled {
                                            app.context_menu = None;
                                            chrome_execute!(kind);
                                            spawn_bookmark!();
                                        } else {
                                            if let Some(m) =
                                                &mut app.context_menu
                                            {
                                                m.sel = i;
                                            }
                                            last_action = Some(format!(
                                                "{label}: {hint}"
                                            ));
                                        }
                                    }
                                    None => {
                                        app.context_menu = None;
                                        last_action =
                                            Some("menu closed".into());
                                    }
                                },
                            MouseEventKind::Down(MouseButton::Right) => {
                                if inside {
                                    app.context_menu = None;
                                    last_action =
                                        Some("menu closed".into());
                                } else {
                                    let target = context_target_at(
                                        frame,
                                        &args.cfg,
                                        &app,
                                        &snap,
                                        &layout,
                                        mouse.column,
                                        mouse.row,
                                    );
                                    if target == menu.target {
                                        app.context_menu = None;
                                        last_action =
                                            Some("menu closed".into());
                                    } else {
                                        let items = context_items(
                                            frame,
                                            &args.cfg,
                                            &app,
                                            &snap,
                                            &layout,
                                            &target,
                                        );
                                        let sel = items
                                            .iter()
                                            .position(|(_, _, _, enabled)| {
                                                *enabled
                                            })
                                            .unwrap_or(0);
                                        last_action = Some(format!(
                                            "{} menu: j/k move, Enter run, Esc close",
                                            context_title(
                                                &app, &snap, &layout, &target
                                            )
                                        ));
                                        app.context_menu = Some(ContextMenu {
                                            target,
                                            x: mouse.column,
                                            y: mouse.row,
                                            sel,
                                        });
                                        app.pointer = Some((
                                            mouse.column,
                                            mouse.row,
                                        ));
                                    }
                                }
                            }
                            MouseEventKind::Moved
                            | MouseEventKind::Drag(MouseButton::Left) => {
                                if let Some(i) = row {
                                    if let Some(m) = &mut app.context_menu {
                                        m.sel = i;
                                    }
                                }
                                app.pointer =
                                    Some((mouse.column, mouse.row));
                            }
                            MouseEventKind::ScrollDown => {
                                if let Some(m) = &mut app.context_menu {
                                    m.sel = (m.sel + 1)
                                        .min(items.len().saturating_sub(1));
                                }
                            }
                            MouseEventKind::ScrollUp => {
                                if let Some(m) = &mut app.context_menu {
                                    m.sel = m.sel.saturating_sub(1);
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
                        // Same window draw uses (refs #646).
                        let visible =
                            rect.height.saturating_sub(2) as usize;
                        let start = menu_window_start(
                            app.menu.unwrap_or(0),
                            items.len(),
                            visible,
                        );
                        let row = (mouse.row >= rect.y + 1
                            && mouse.row < rect.y + rect.height - 1
                            && mouse.column >= rect.x
                            && mouse.column < rect.x + rect.width)
                            .then(|| {
                                start + (mouse.row - rect.y - 1) as usize
                            })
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
                    // Right-click opens the context
                    // menu for the thing under the
                    // pointer (refs #780), anchored
                    // at the pointer. Locked /
                    // HANDOVER / guest / any open
                    // modal wins (their arms above,
                    // plus the explicit guards here);
                    // opening changes no selection/
                    // mode/focus/layout. Never steal
                    // the program's right-click:
                    // TYPE + mouse reporting + pane
                    // body forwards exactly as today
                    // through attach_mouse_forward
                    // (Shift+right stays local where
                    // the terminal delivers it).
                    // Pane menu route then is header
                    // / sidebar row, or body in
                    // COMMAND / TYPE without mouse
                    // reporting. Right-drag: nothing
                    // new (only Down opens).
                    Event::Mouse(mouse)
                        if matches!(
                            mouse.kind,
                            MouseEventKind::Down(MouseButton::Right)
                        ) && app.context_menu.is_none()
                            && !app.locked
                            && !app.handover(&snap)
                            && !app.prefix_pending
                            && app.menu.is_none()
                            && app.help.is_none()
                            && app.picker.is_none()
                            && app.config_panel.is_none()
                            && app.ask_line.is_none()
                            && app.name_picker.is_none()
                            && app.pane_picker.is_none()
                            && app.close_warn.is_none()
                            && app.space_rename.is_none()
                            && app.trust_prompt.is_none()
                            && !app.debug.open
                            && app.sharing.dialog.is_none()
                            && app.sharing.guest.is_none()
                            && overlays.top_modal().is_none()
                            && split_resize_drag.is_none()
                            && resize_drag.is_none()
                            && float_drag.is_none() =>
                    {
                        let frame = last_frame
                            .as_ref()
                            .map(|b| b.area)
                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                        let target = context_target_at(
                            frame,
                            &args.cfg,
                            &app,
                            &snap,
                            &layout,
                            mouse.column,
                            mouse.row,
                        );
                        // Program keeps right-click in
                        // TYPE body (refs #780): the
                        // selected pane's interior is
                        // the program's when it asked
                        // for mouse reporting.
                        let selected_address = snap
                            .terminals
                            .get(app.selected)
                            .map(|t| t.address.clone());
                        let in_selected_body = app.typing(&snap)
                            && matches!(
                                &target,
                                ContextTarget::Pane(address)
                                    if Some(address) == selected_address.as_ref()
                            )
                            && selected_pane_inner(
                                frame, &args.cfg, &layout, &app, &snap,
                            )
                            .is_some_and(|inner| {
                                mouse.column >= inner.x
                                    && mouse.column < inner.x + inner.width
                                    && mouse.row >= inner.y
                                    && mouse.row < inner.y + inner.height
                            });
                        let forwarded = in_selected_body
                            && attach_mouse_forward(
                                &mut attach_state,
                                frame,
                                &args.cfg,
                                &layout,
                                &app,
                                &snap,
                                &mouse,
                            );
                        if forwarded {
                            selection = None;
                        } else {
                            let items = context_items(
                                frame,
                                &args.cfg,
                                &app,
                                &snap,
                                &layout,
                                &target,
                            );
                            let sel = items
                                .iter()
                                .position(|(_, _, _, enabled)| *enabled)
                                .unwrap_or(0);
                            last_action = Some(format!(
                                "{} menu: j/k move, Enter run, Esc close",
                                context_title(&app, &snap, &layout, &target)
                            ));
                            app.context_menu = Some(ContextMenu {
                                target,
                                x: mouse.column,
                                y: mouse.row,
                                sel,
                            });
                            app.pointer =
                                Some((mouse.column, mouse.row));
                            selection = None;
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
                            && split_resize_drag.is_none()
                            && resize_drag.is_none()
                            && float_drag.is_none()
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
                                // pane click (#59). Copy-id
                                // is excluded: copying never
                                // selects or steals focus
                                // (refs #627). The sidebar
                                // unavailable-row `×`
                                // deliberately does not
                                // either (refs #638): closing
                                // a non-selected stuck row
                                // must not move focus.
                                if let ChromeKind::SplitBeside(i)
                                | ChromeKind::SplitBelow(i)
                                | ChromeKind::ZoomPane(i)
                                | ChromeKind::StackPane(i)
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
                    // An active local drag (refs #300) wins:
                    // dragging a divider into the selected
                    // pane must not become program mouse.
                    Event::Mouse(mouse)
                        if overlays.top_modal().is_none()
                            && split_resize_drag.is_none()
                            && resize_drag.is_none()
                            && float_drag.is_none()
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
                            // Flowchart press (refs #774):
                            // arm drag-pan / double-click
                            // reset. Shift is the text-
                            // selection escape, never pan.
                            // Focus/pressed/click handling
                            // below is unchanged: a release
                            // within the threshold still
                            // clicks the node, typing is
                            // never stolen by the pan.
                            if mouse
                                .modifiers
                                .contains(KeyModifiers::SHIFT)
                            {
                                flow_mouse.clear();
                            } else {
                                flow_mouse.down(
                                    &mut app.flow_views.borrow_mut(),
                                    &hitboxes,
                                    mouse.column,
                                    mouse.row,
                                    std::time::Instant::now(),
                                );
                            }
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
                            // Floatable pane grab (refs
                            // #667) wins over separator /
                            // click: title row moves (chrome
                            // icons at the right stay
                            // clickable), bottom-right
                            // corner resizes.
                            let float_grab = (!shift_press)
                                .then(|| {
                                    let float = app.float.as_ref()?;
                                    let output = geo.output?;
                                    let rect = float_rect(output, float);
                                    let corner = mouse.column
                                        == rect.x + rect.width - 1
                                        && mouse.row
                                            == rect.y + rect.height - 1;
                                    let title = mouse.row == rect.y
                                        && mouse.column >= rect.x
                                        && mouse.column
                                            < rect.x
                                                + rect.width.saturating_sub(10);
                                    (corner || title).then(|| {
                                        (
                                            corner,
                                            mouse.column - rect.x,
                                            mouse.row - rect.y,
                                            float.address.clone(),
                                        )
                                    })
                                })
                                .flatten();
                            if let Some((resize, dx, dy, addr)) = float_grab {
                                if let Some(idx) = snap
                                    .terminals
                                    .iter()
                                    .position(|t| t.address == addr)
                                {
                                    app.selected = idx;
                                }
                                app.enter_command(&snap);
                                float_drag = Some((resize, dx, dy));
                                selection = None;
                            } else if let Some(drag) = (!shift_press
                                && ratatui_shell::action_at(
                                    &hitboxes, mouse.column, mouse.row,
                                )
                                .is_none())
                            .then(|| {
                                let hit = divider_at(
                                    &app, &snap, &geo, &args.cfg,
                                    mouse.column, mouse.row,
                                )?;
                                let bordered = args
                                    .cfg
                                    .border_style
                                    .border_type()
                                    .is_some();
                                let pointer = if hit.row {
                                    mouse.column
                                } else {
                                    mouse.row
                                };
                                app.split
                                    .as_ref()?
                                    .start_split_resize(hit, bordered, pointer)
                            })
                            .flatten()
                            {
                                // Split divider grab (refs
                                // #300): resize only — focus,
                                // selection, typing mode and
                                // text selection are untouched
                                // (no enter_command, no select).
                                app.hover_divider = Some(drag.hit.clone());
                                split_resize_drag = Some(drag);
                                selection = None;
                                last_action = Some(
                                    "drag divider to resize panes \u{b7} min 8x4"
                                        .into(),
                                );
                            } else { match if shift_press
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
                                        && {
                                            // Flag cell + +N
                                            // marker (refs #646):
                                            // chrome targets own
                                            // them normally; this
                                            // path is chrome off /
                                            // narrow / Shift+click,
                                            // where the drawn ⚑
                                            // used to be dead and
                                            // Shift+click switched
                                            // tabs instead.
                                            let cluster = merged_cluster_x(
                                                &geo, &args.cfg, &app, &snap,
                                            );
                                            let bar = tab_bar_layout(
                                                frame.width,
                                                &app,
                                                tab_bar_right_len(&snap, &args.cfg),
                                                Some(&snap),
                                                cluster,
                                                args.cfg.click_bar
                                                    != config::ClickBar::Off,
                                                args.cfg.icons,
                                                tab_suffix_w(&app, &snap, args.cfg.icons, cluster),
                                            );
                                            bar.overflow.is_some_and(|(a, b, _)| {
                                                mouse.column >= a && mouse.column < b
                                            }) || bar.regions.iter().any(|(x0, _, i)| {
                                                *i == app.active_tab
                                                    && mouse.column == *x0
                                            })
                                        }
                                    {
                                        let cluster = merged_cluster_x(
                                            &geo, &args.cfg, &app, &snap,
                                        );
                                        let bar = tab_bar_layout(
                                            frame.width,
                                            &app,
                                            tab_bar_right_len(&snap, &args.cfg),
                                            Some(&snap),
                                            cluster,
                                            args.cfg.click_bar
                                                != config::ClickBar::Off,
                                            args.cfg.icons,
                                            tab_suffix_w(&app, &snap, args.cfg.icons, cluster),
                                        );
                                        app.enter_command(&snap);
                                        if bar.overflow.is_some_and(|(a, b, _)| {
                                            mouse.column >= a && mouse.column < b
                                        }) {
                                            let items = menu_items(
                                                &args.cfg, &app, &snap, &layout,
                                            );
                                            app.menu = Some(
                                                items
                                                    .iter()
                                                    .position(|(_, _, kind, _)| {
                                                        matches!(kind, ChromeKind::PinTab(_))
                                                    })
                                                    .unwrap_or(0),
                                            );
                                            last_action = Some(
                                                "tabs: j/k move, Enter switch, Esc close".into(),
                                            );
                                        } else {
                                            last_action =
                                                Some(app.flag_action_label());
                                            pending_actions.push_back(
                                                config::Action::PinToggle,
                                            );
                                        }
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if args.cfg.show_tab_bar
                                        && mouse.row == geo.tab_bar.y
                                        && {
                                            // Same layout draw
                                            // uses, suffix cells
                                            // reserved: a click
                                            // on the suffix never
                                            // switches a tab
                                            // under it (refs #646).
                                            let cluster = merged_cluster_x(
                                                &geo, &args.cfg, &app, &snap,
                                            );
                                            let bar = tab_bar_layout(
                                                frame.width,
                                                &app,
                                                tab_bar_right_len(&snap, &args.cfg),
                                                Some(&snap),
                                                cluster,
                                                args.cfg.click_bar
                                                    != config::ClickBar::Off,
                                                args.cfg.icons,
                                                tab_suffix_w(&app, &snap, args.cfg.icons, cluster),
                                            );
                                            bar.regions
                                                .iter()
                                                .find(|(a, b, _)| {
                                                    mouse.column >= *a
                                                        && mouse.column < *b
                                                })
                                                .map(|(_, _, i)| *i)
                                                .is_some_and(|i| {
                                                    // switch_tab exits
                                                    // a space stack
                                                    // uniformly
                                                    // (refs #644).
                                                    app.switch_tab(i, &snap)
                                                })
                                        }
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
                                        if let (Some(tree), Some(t)) = (
                                            &mut app.split,
                                            snap.terminals.get(i),
                                        ) {
                                            tree.set_stack_active(&t.address.clone());
                                        }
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
                                        // Count cluster click
                                        // (refs #768) also
                                        // works when chrome
                                        // targets are off
                                        // (click_bar off /
                                        // narrow frame): the
                                        // zone cells expand
                                        // plain panes instead
                                        // of stacking.
                                        let hit = hit.map(|hit| {
                                            if matches!(
                                                hit,
                                                SidebarHit::Group(..)
                                                    | SidebarHit::Space(_)
                                            ) {
                                                sidebar_zones(
                                                    &app,
                                                    &snap,
                                                    &args.cfg,
                                                    &geo,
                                                )
                                                .into_iter()
                                                .find(|z| {
                                                    matches!(
                                                        z.hit,
                                                        SidebarHit::Counts(..)
                                                    ) && mouse.row == z.y
                                                        && mouse.column
                                                            >= z.x
                                                        && mouse.column
                                                            < z.x + z.w
                                                })
                                                .map(|z| z.hit)
                                                .unwrap_or(hit)
                                            } else {
                                                hit
                                            }
                                        });
                                        if let Some(hit) = hit {
                                            let picked = matches!(
                                                hit,
                                                SidebarHit::Terminal(_) | SidebarHit::Space(_) | SidebarHit::Group(..)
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
                            } }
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
                            if flow_mouse.active()
                                && flow_mouse.drag(
                                    &mut app.flow_views.borrow_mut(),
                                    mouse.column,
                                    mouse.row,
                                )
                            {
                                // Panning (refs #774): no
                                // text selection, no click
                                // on release.
                                selection = None;
                                last_action = Some(
                                    "flowchart pan \u{b7} double-click empty resets"
                                        .into(),
                                );
                            } else if let Some((resize, dx, dy)) = float_drag {
                                let frame = last_frame
                                    .as_ref()
                                    .map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_rows_len(&snap, &app, &args.cfg));
                                if let (Some(output), Some(float)) =
                                    (geo.output, app.float.as_mut())
                                {
                                    let rect = float_rect(output, float);
                                    if resize {
                                        float.rect.2 = (mouse.column + 1)
                                            .saturating_sub(rect.x)
                                            .clamp(20, output.width);
                                        float.rect.3 = (mouse.row + 1)
                                            .saturating_sub(rect.y)
                                            .clamp(6, output.height);
                                        float.rect.0 = rect.x - output.x;
                                        float.rect.1 = rect.y - output.y;
                                    } else {
                                        float.rect.0 = mouse
                                            .column
                                            .saturating_sub(dx)
                                            .saturating_sub(output.x)
                                            .min(output.width - rect.width);
                                        float.rect.1 = mouse
                                            .row
                                            .saturating_sub(dy)
                                            .saturating_sub(output.y)
                                            .min(output.height - rect.height);
                                        float.rect.2 = rect.width;
                                        float.rect.3 = rect.height;
                                    }
                                    last_action = Some(format!(
                                        "floating pane {}x{} \u{2014} release to save",
                                        float.rect.2, float.rect.3
                                    ));
                                }
                            } else if let Some(drag) = &mut split_resize_drag {
                                // Live reflow (refs #300):
                                // weights follow the pointer,
                                // neighbours only, 8x4 clamp
                                // named while it binds.
                                let pointer = if drag.hit.row {
                                    mouse.column
                                } else {
                                    mouse.row
                                };
                                if let Some(tree) = app.split.as_mut() {
                                    if let Some((a, b)) =
                                        tree.apply_split_resize(drag, pointer)
                                    {
                                        let unit =
                                            if drag.hit.row { "cols" } else { "rows" };
                                        last_action = Some(if drag.clamped {
                                            format!(
                                                "pane min 8x4 \u{2014} clamped at {a}/{b} {unit}"
                                            )
                                        } else {
                                            format!(
                                                "resize panes {a}/{b} {unit} \u{2014} release to keep"
                                            )
                                        });
                                    }
                                }
                                app.hover_divider = Some(drag.hit.clone());
                            } else if let Some(drag) = resize_drag {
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
                            if flow_mouse.up(
                                mouse.column,
                                mouse.row,
                                std::time::Instant::now(),
                            ) == ratatui_shell::flowchart::FlowUp::Panned
                            {
                                // Drag-pan release (refs
                                // #774): not a click, not a
                                // text copy.
                                selection = None;
                                app.pressed_button = None;
                            } else if float_drag.take().is_some() {
                                selection = None;
                                if let Some(float) = &app.float {
                                    let rect = float.rect;
                                    last_action = Some(
                                        match args
                                            .cfg
                                            .persist_float_pane_rect(rect)
                                        {
                                            Ok(_) => format!(
                                                "floating pane {}x{} saved",
                                                rect.2, rect.3
                                            ),
                                            Err(e) => format!(
                                                "floating pane moved (not saved: {e})"
                                            ),
                                        },
                                    );
                                }
                            } else if let Some(drag) = split_resize_drag.take() {
                                // Release keeps the weights
                                // (refs #300); layout_tabs
                                // persistence writes on change
                                // for layout/flagged tabs.
                                // Never a click/selection.
                                selection = None;
                                last_action = Some(if drag.clamped {
                                    "pane resize kept \u{b7} min 8x4".into()
                                } else {
                                    "pane resize kept".into()
                                });
                                watcher.set_data(herdr_data(&snap, &app, &args));
                            } else if let Some(addr) = app.drag_pane.take() {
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
                                    if let Some(i) = {
                                        let cluster = merged_cluster_x(&geo, &args.cfg, &app, &snap);
                                        tab_bar_layout(frame.width, &app, tab_bar_right_len(&snap, &args.cfg), Some(&snap), cluster, args.cfg.click_bar != config::ClickBar::Off, args.cfg.icons, tab_suffix_w(&app, &snap, args.cfg.icons, cluster))
                                            .regions
                                            .iter()
                                            .find(|(a, b, _)| mouse.column >= *a && mouse.column < *b)
                                            .map(|(_, _, i)| *i)
                                    } {
                                        if i != app.active_tab
                                            && app.tabs.get(i).is_some_and(|t| t.pin.is_some())
                                        {
                                            // Pin tabs are not move
                                            // targets (refs #643 F6).
                                            app.enter_command(&snap);
                                            last_action = Some("drag cancelled \u{2014} pin tab keeps one pane; drop on a layout or main tab".into());
                                        } else if i != app.active_tab {
                                            if let Some(pos) = snap.terminals.iter().position(|t| t.address == addr) {
                                                app.selected = pos;
                                            }
                                            let targets = app.move_targets();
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
                            // Divider hover (refs #300):
                            // vivid line + status hint in
                            // draw; Shift is selection, a
                            // modal owns the pointer.
                            app.hover_divider = if mouse
                                .modifiers
                                .contains(KeyModifiers::SHIFT)
                                || overlays.top_modal().is_some()
                                || kind.is_some()
                            {
                                None
                            } else {
                                let geo = pane_geometry_strips(
                                    frame,
                                    &args.cfg,
                                    &layout,
                                    strip_rows_len(&snap, &app, &args.cfg),
                                );
                                divider_at(
                                    &app, &snap, &geo, &args.cfg,
                                    mouse.column, mouse.row,
                                )
                            };
                            overlays.mouse_move(mouse.column, mouse.row);
                        }
                        // Wheel routing (refs #774, #311):
                        // overlay first (its flowchart pans,
                        // its wheel areas dispatch, a modal
                        // blocks underneath), then the dock
                        // flowchart (wheel = vertical,
                        // Shift+wheel / ScrollLeft/Right =
                        // horizontal), then a dock wheel
                        // area (e.g. causal-graph's step
                        // list scrolls itself only), then
                        // the sidebar rows (3 lines per
                        // notch, selection/focus untouched).
                        // Pane wheel never reaches here
                        // (attach forwarding/scrollback guard
                        // above); picker/help wheel have
                        // their own guards. Focus/mode are
                        // never changed by a wheel notch.
                        MouseEventKind::ScrollDown
                        | MouseEventKind::ScrollUp
                        | MouseEventKind::ScrollLeft
                        | MouseEventKind::ScrollRight => {
                            let shift = mouse
                                .modifiers
                                .contains(KeyModifiers::SHIFT);
                            let (dx, dy) = match mouse.kind {
                                MouseEventKind::ScrollDown if shift => (6, 0),
                                MouseEventKind::ScrollUp if shift => (-6, 0),
                                MouseEventKind::ScrollDown => (0, 3),
                                MouseEventKind::ScrollUp => (0, -3),
                                MouseEventKind::ScrollRight => (6, 0),
                                _ => (-6, 0),
                            };
                            match overlays.mouse_wheel(
                                mouse.column,
                                mouse.row,
                                dx,
                                dy,
                            ) {
                                overlay::OverlayMouse::Pass => {
                                    if flow_mouse.wheel(
                                        &mut app.flow_views.borrow_mut(),
                                        &hitboxes,
                                        mouse.column,
                                        mouse.row,
                                        dx,
                                        dy,
                                    ) {
                                        selection = None;
                                    } else if dy != 0
                                        && ratatui_shell::wheel_at(
                                            &hitboxes,
                                            mouse.column,
                                            mouse.row,
                                            dy > 0,
                                        )
                                        .is_some()
                                    {
                                        let action =
                                            ratatui_shell::wheel_at(
                                                &hitboxes,
                                                mouse.column,
                                                mouse.row,
                                                dy > 0,
                                            )
                                            .unwrap()
                                            .to_string();
                                        selection = None;
                                        last_action =
                                            Some(action.clone());
                                        watcher.click(&action);
                                        let (msg, quit) =
                                            handle_effects!(
                                                watcher
                                                    .take_effects()
                                                    .into_iter()
                                                    .map(|e| {
                                                        (None::<String>, e)
                                                    })
                                                    .collect::<Vec<_>>()
                                            );
                                        if quit {
                                            break;
                                        }
                                        if let Some(msg) = msg {
                                            last_action = Some(msg);
                                        }
                                    } else if dy != 0 {
                                        let frame = last_frame
                                            .as_ref()
                                            .map(|b| b.area)
                                            .unwrap_or(
                                                ratatui::layout::Rect::new(
                                                    0, 0, 100, 30,
                                                ),
                                            );
                                        // Zoomed Sidebar fills
                                        // the frame; zoomed
                                        // Pane/Mod hides the
                                        // sidebar, so no scroll
                                        // there.
                                        let geo = match app.zoom {
                                            Some(FocusPane::Sidebar) => {
                                                zoomed_geometry_strips(
                                                    frame,
                                                    &args.cfg,
                                                    &layout,
                                                    FocusPane::Sidebar,
                                                    strip_rows_len(
                                                        &snap, &app,
                                                        &args.cfg,
                                                    ),
                                                )
                                            }
                                            Some(_) => {
                                                let mut geo =
                                                    pane_geometry_strips(
                                                        frame,
                                                        &args.cfg,
                                                        &layout,
                                                        strip_rows_len(
                                                            &snap, &app,
                                                            &args.cfg,
                                                        ),
                                                    );
                                                geo.sidebar.width = 0;
                                                geo
                                            }
                                            None => pane_geometry(
                                                frame, &args.cfg, &layout,
                                            ),
                                        };
                                        if sidebar_wheel(
                                            &mut app,
                                            &snap,
                                            &geo,
                                            &args.cfg,
                                            mouse.column,
                                            mouse.row,
                                            dy,
                                        ) {
                                            selection = None;
                                        }
                                    }
                                }
                                overlay::OverlayMouse::Click { .. } => {
                                    // Wheel-area mod action in
                                    // an overlay (refs #774),
                                    // stashed like a click.
                                    selection = None;
                                    if let Some((id, action)) =
                                        overlays.take_pending_click()
                                    {
                                        last_action =
                                            Some(action.clone());
                                        if let Some(w) =
                                            overlays.watcher_mut(&id)
                                        {
                                            w.click(&action);
                                        }
                                        let effects: Vec<(
                                            Option<String>,
                                            ratatui_shell::HostEffect,
                                        )> = overlays
                                            .watcher_mut(&id)
                                            .map(|w| w.take_effects())
                                            .unwrap_or_default()
                                            .into_iter()
                                            .map(|e| {
                                                (Some(id.clone()), e)
                                            })
                                            .collect();
                                        let (msg, quit) =
                                            handle_effects!(effects);
                                        if quit {
                                            break;
                                        }
                                        if let Some(msg) = msg {
                                            last_action = Some(msg);
                                        }
                                    }
                                }
                                _ => {
                                    selection = None;
                                }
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
                    Event::Paste(_) if app.config_panel.is_some() || app.help.is_some() || app.picker.is_some() || app.menu.is_some() || app.context_menu.is_some() || app.debug.open || app.locked || (overlays.top_modal().is_some() && overlays.top_input().is_none()) => {}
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
                        split_resize_drag = None;
                        app.hover_divider = None;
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
