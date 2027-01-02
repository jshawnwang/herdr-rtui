//! herdr-rtui — GUI is nice. But we're CLI people.
//! Terminal-first, mod-powered: a character-cell frontend
//! of herdr-core for headless / no-GPU / SSH machines.
//!
//! Match upstream at the boundary — config, mod API,
//! herdr-core — and diverge in the model: what space and
//! tab mean. This crate root is the rustdoc book front
//! page (refs #672): internal architecture, not a public
//! API, no semver promise. Each module header names its
//! Principle, Class, Boundary and stock-upstream
//! behaviour; `scripts/check-module-principles.py` gates
//! that vocabulary so code and doc cannot drift silently.
//!
//! # Principles and their modules
//!
//! - **Layout** — pane is the real thing, space is
//!   derived, tab is a view: [`crate::space`],
//!   [`crate::layout`], [`crate::git_space`].
//! - **Input** — mode is a kind of focus, plain typing
//!   is never stolen: [`crate::input`], [`crate::app`],
//!   [`crate::command`], [`crate::agent`].
//! - **Agent communication** — same pane, same work,
//!   presence visible, point and claim:
//!   [`crate::sharing`], [`crate::command`],
//!   [`crate::chrome`], [`crate::status`].
//! - **UI** — space is expensive, every cell earns its
//!   place, state at a glance: [mod@crate::draw],
//!   [`crate::chrome`], [`crate::header`],
//!   [`crate::sidebar`], [`crate::status`],
//!   [`crate::picker`].
//! - **Fish shell style / Don't limit the user** —
//!   friendly default, ghost preview, forgiving, any
//!   split, configurable: [`crate::config`],
//!   [`crate::layout`], [`crate::picker`],
//!   [`crate::command`].
//! - **Mods fit the layout** — dock or overlay,
//!   list-first, text-first evidence:
//!   [`crate::overlay`], [`crate::picker`],
//!   [`crate::host`], [`crate::graphics`],
//!   [`crate::mod_graphics`], [`crate::xwindow`].
//! - **Honesty** — shipped/picked/UNVERIFIED labelled,
//!   real over demo, degrade honestly:
//!   [`crate::hc`], [`crate::config`],
//!   [`crate::attach`], [`crate::cli`],
//!   [`crate::pane_io`], [`crate::headless`].
//! - **Glue** — orchestration only, no domain logic:
//!   [mod@crate::run_tui].
//!
//! Principle: none — composition root and book front page.
//! Class: glue.
//! Boundary: module declarations, re-exports and `main()`
//! dispatch only; behaviour lives in the owning module.
//! Stock upstream: works — no upstream shape of its own.
//!
//! # Behaviour notes
//!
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
mod agent;
mod app;
mod command;
mod cli;
mod chrome;
mod config;
mod desktop;
mod draw;
// Repo-space recognition (refs #553): git common-dir
// identity + worktree group labels, cached per cwd.
mod git_space;
// Pane kitty graphics (refs #456): placeholder renderer.
mod graphics;
// Mod svg()/image() rasterize + upload (refs #465).
mod mod_graphics;
mod hc;
// Headless protocol v1: snapshot/events + commands
// (refs #617, #626).
mod headless;
// Internal web dashboard: daemon brain + browser face
// (refs #782).
mod web;
mod header;
mod host;
mod layout;
mod input;
pub(crate) use layout::{
    FocusDir, SplitDir, PaneTree, StackState, TabState, migrate_stack_tree, pin_label, pin_folded_label, is_main_anchor, is_main_tab, flag_glyph, tab_number, tab_index_for_number, pin_of, stack_indices, stack_active, stack_layout, stack_layouts, tab_stack_state, stack_icon_glyph, UnstackKind, stack_toggle_label, toggle_stack, FloatPane, float_rect, toggle_float, stack_pane_route, run_spawn_opens_new_tab, cycle_stack, pane_neighbor, split_click_index, ModDock, MIN_TERMINAL_WIDTH, MIN_TERMINAL_HEIGHT, NARROW_FALLBACK_HEIGHT, dock_size_cells, clamp_dock_size, step_dock_size, LayoutState, clamp_sidebar_width, step_sidebar_width, dock_label, ResizeKind, ResizeDrag, start_resize_drag, Geometry, pane_geometry, pane_geometry_strips, zoomed_geometry, zoomed_geometry_strips, resize_hit, DividerHit, SplitResizeDrag, split_divider_hit, divider_at, MIN_PANE_WIDTH, MIN_PANE_HEIGHT,
};
pub(crate) use header::{
    tab_identity, main_identity_parts, main_identity_label, main_unavailable, tab_focused_full, tab_labels, tab_labels_snap, tab_full_name, merged_suffix_text, tab_suffix_w, brand_text, brand_width, tab_regions, tab_regions_snap, TabBarLayout, tab_bar_layout, tab_at, tab_at_snap, merged_top_row, MERGED_CLUSTER_W, merged_cluster_x, sidebar_title_rows, tab_bar_right, tab_bar_right_len, blend_color, draw_tab_bar,
};
pub(crate) use command::{
    AskKind, AskChipKind, AskChip, AskLine, ask_fuzzy, ask_is_agent, ask_agent_label, ask_agent_identity, ask_master, ask_source, ask_overlay_title, ask_delivered_text, ask_sent_toast, handover_writer_label, ask_expand_path, ask_picker_entries, ask_at_tokens, ask_resolve_token, ASK_VERBS, command_picker_entries, ask_refresh_picker, ask_picker_rows, ask_line_rect, draw_ask_line, ask_close_return, ask_open, run_command_verb, ConfigPage, ConfigPanel, config_cycle_value, config_panel_rect, config_panel_window, draw_config_panel, config_panel_close, config_apply_change,
};
pub(crate) use space::{
    SpaceStackState, space_member_indices, stack_member_indices, enter_space_stack, enter_group_stack, exit_space_stack, leave_space_stack, toggle_space_stack, reconcile_space_stack, terminal_space, SpaceId, RenameTarget, SpaceRename, MachineInfo, origin_spawn_machine, run_spawn_machine, spawn_failed, PendingSpawn, pending_candidate, swap_placeholder, fail_placeholder, terminal_machine_id, terminal_dir, local_home, fish_label, terminal_git, dir_space_id, terminal_space_id, status_rank, space_default_name, inherit_space_identity, space_spawn_labels, apply_space_labels, commit_rename, machine_nodes, GroupInfo, SpaceInfo, spaces_of,
};
pub(crate) use sidebar::{
    SidebarRow, sidebar_rows, sidebar_window_start, sidebar_window, sidebar_scroll_by, sidebar_wheel, windowed_sidebar_rows, sidebar_inner_height, SidebarHit, pane_at, drag_zone, sidebar_click, bucket_counts, idle_expand_key, select_sidebar_row, sidebar_zones, terminal_row_text, sidebar_status_line, MachineState, machine_state, machine_row_line, group_row_line, space_row_line_rename, SPACE_HUES_DARK, SPACE_HUES_LIGHT, space_hue_index, space_color_hex, space_color_hex_id, machine_color_hex, current_space_color, fg_on, blocked_indices,
};
pub(crate) use status::{
    StatusKind, status_kind, agent_marker, status_symbol, MOTION_FRAME, set_motion_phase, motion_active, motion_symbol, pulse_dim, pulse_style, status_color_hex, palette_is_light, status_style, status_span, AGENT_HUES, agent_family_hex, AgentGitFacts, agent_colors_with, agent_colors, agent_color_hex, agent_identity_style, pane_icon_span, status_word, sidebar_word_allowed, count_suffix, PaneCounts, summary_suffix, fit_label, next_action_line, strip_lines, strip_rows_len, strip_lines_mod, needs_you_strip_at,
};
#[cfg(test)]
pub(crate) use status::{count_label, motion_wake, needs_you_strip, summary_count};
#[cfg(test)]
pub(crate) use sidebar::{pane_is_news, bucket_indices};
pub(crate) use draw::{
    stamp_chrome, HOVER_TOOLTIP_DELAY_MS, hover_tooltip_target, hover_tooltip_rect, hover_tooltip_text, hover_tooltip_box_at, hover_tooltip_icon_name, hover_tooltip_svg, sharing_poll, sharing_fetch, sharing_rpc, sharing_rpc_checked, sharing_create, sharing_dialog_layout, trust_prompt_rect, pane_thing_label, mode_pill, smart_esc_rule, smart_esc_thing, reload_label, status_detail, unfocus_feedback, status_line_segments, fit_status_segments, help_sections, help_lines, which_key_visible, which_key_deadline, which_key_wake_in, which_key_entries, which_key_rows, outer_borders, pane_inner, pane_inner_merged, mask_home, debug_panel_width, debug_panel_rect, DebugFields, debug_rows, draw,
};
pub(crate) use cli::{
    BASE_VERSION, VERSION, SKILL, EMBEDDED_EXAMPLE_MOD, usage, Args, parse_args, run_mod_cmd, codemode_proof_cmd, durable_proof_cmd, setup_pi_cmd, install_mod_cmd, list_mods_cmd, debug_cmd, check, url_encode, report_markdown, report_issue_url, report_issue, snapshot,
};
pub(crate) use agent::{
    agent_program_base, agent_name_matches, agent_from_cmdline, ProcInfo, enrich_agent_detection,
};
#[cfg(test)]
pub(crate) use agent::agent_in_subtree;
pub(crate) use picker::{
    PickerRow, ModPicker, picker_rect, picker_visible_rows, draw_picker, switch_mod,
};
pub(crate) use chrome::{
    ChromeKind, BadgeOwner, ModBadge, DebugState, CmState, CM_HANDOVER, cm_state, cm_state_handover, cm_acknowledge, cm_active, cm_indicator, cm_style, sanitize_badge, badge_display, badge_kind, badge_style, badge_layout, badge_owner_alive, BadgeClick, badge_click, apply_set_badge, pinned_button_text, pinned_warning, pinned_layout, pinned_overflow_names, pinned_hint, dir_mod_matches, dir_badge_winner, dir_badge_text, project_mods_here, project_mods_refresh, BadgeDoor, badge_door, project_badge_text, door_layout, dir_hint, dir_door_claimed, ChromeTarget, chrome_compact, chrome_glyph, pane_short_id, pane_copy_id, pane_title_name, chrome_targets, chrome_at, chrome_hover_at, status_icon_span, status_chrome_reserve, menu_items, menu_rect, menu_window_start, ContextTarget, ContextMenu, context_target_at, context_title, context_items, context_rect, chrome_hover_glyph, chrome_vivid, chrome_halo, HOVER_GRACE_MS, HoverPhase, hover_phase, ripple_step, hover_deadlines, hover_wake_in, time_deadline_dirty,
};
#[cfg(test)]
pub(crate) use chrome::dir_badge_layout;
pub(crate) use app::{
    herdr_data, FocusPane, InputMode, RenameReturn, App, apply_reach, reach_glyph, reach_pill,
};
pub(crate) use host::{
    Selection, SelectionWrap, selection_text, highlight_selection, osc52_copy, copy_selection, open_url, report_issue_effects, NotifyLimiter, NOTIFY_WINDOW, osc9_notify, execute_effects, RequestTarget, child_owner, HostRequestJob, worktree_root, llm_config_path, HostRequestDone, HostRequestDispatcher, HC_RESULT_CAP, validate_hc_request, cap_hc_result, execute_host_request,
};
pub(crate) use pane_io::{
    demo_echo, unique_terminal_name, demo_new_terminal_in, visible_panes, pane_rects, attach_backoff, selected_pane_inner, attach_mouse_forward, refresh_split_output, apply_read_result, read_poll_delay, read_poll_want, refresh_output, events_label, color, selection_bounds, cross_pane_interiors, apply_resize_drag,
};
#[cfg(test)]
pub(crate) use pane_io::demo_new_terminal;
pub(crate) use input::{
    pretty_mod_hotkey, hc_key_name, dispatch_program_keys, chord_label, alt_page, alt_digit, alt_shift_digit, blocked_jump, AltDir, alt_direction, alt_direction_action, AltOutcome, alt_pass_reason, alt_pass_hint, alt_direction_outcome, mode_after_action, unknown_command_hint, apply_direction_action, input_row_y, parse_shell_prompt, shell_prompt, prompt_budget, draw_input_row, mod_short_name, char_width, display_width, truncate_left, ellipsize, prefix_spec, prefix_label, prefix_short_label, mod_input_op, mod_input_cycle, close_nothing_hint, space_stack_view_only_refusal, split_refusal, EVENT_REFRESH_MIN, event_refresh_now, snapshot_same, chord_for_key, KeyDispatch, resolve_key_dispatch,
};
pub(crate) use run_tui::{
    TERMINAL_ACTIVE, restore_terminal, TerminalGuard, run_tui,
};
mod overlay;
mod pane_io;
mod picker;
mod run_tui;
mod sharing;
// Layout tab sharing daemon share state (refs #735).
mod tab_share;
mod sidebar;
mod space;
// Per-space config .herdr/config.json, safe keys only
// (refs #787).
mod space_config;
mod status;
// UniView v1 support matrix: single source data +
// uniview command / web page / docs table (refs #853).
mod uniview;
// Static universal verdict engine + generated registry
// tables (refs #772).
mod verdict;
mod verdict_tables;
mod xwindow;

use crossterm::event::{
    KeyCode, KeyModifiers, MouseEventKind,
};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::layout::Margin;
use ratatui::widgets::{Block, Borders, Clear, List, Paragraph};
use ratatui::{Frame, Terminal};
use ratatui_shell::{HelpSection, HerdrData, HerdrEntry, Hitbox, ModWatcher, PaneStyle};
use std::io::Stdout;
use std::path::{Path, PathBuf};
use std::time::Duration;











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
    let result = if args.desktop != crate::desktop::DesktopMode::Auto
        && !args.headless
    {
        Err("--desktop/--no-desktop only apply with --headless".to_string())
    } else if args.headless_socket.is_some() && !args.headless {
        Err("--headless-socket only applies with --headless".to_string())
    } else if args.headless
        && (args.demo
            || args.check
            || args.snapshot
            || args.debug
            || args.report_issue
            || args.install_mod.is_some()
            || args.list_mods
            || args.codemode_proof
            || args.durable_proof.is_some()
            || args.run_mod.is_some()
            || args.join_invite.is_some()
            || args.x_window.is_some()
            || args.mod_path.is_some()
            || !args.pinned_cli.is_empty())
    {
        Err("--headless cannot combine with --demo/--check/--snapshot/--debug/--report-issue/--install-mod/--list-mods/--codemode-proof/--durable-proof/--run-mod/--join/--x-window/--mod/--pinned-mod".to_string())
    } else if args.tab_share_daemon && args.join_tab.is_some() {
        Err("--tab-share-daemon cannot combine with --join-tab".to_string())
    } else if args.tab_share_daemon {
        tab_share::run_daemon(&args.cfg.session, args.cfg.socket.clone(), args.tab_share_listen)
    } else if let Some(token) = &args.join_tab {
        if args.join_tab_watch {
            tab_share::join_tab_watch(&args.cfg.session, token)
        } else {
            tab_share::join_tab_print(&args.cfg.session, token)
        }
    } else if args.headless {
        headless::run(headless::HeadlessOpts {
            socket: args.headless_socket.clone(),
            hc_socket: args.cfg.socket.clone(),
            session: args.cfg.session.clone(),
            known_agents: args.cfg.known_agents.clone(),
            hc_path: args.cfg.hc_path.clone(),
            core: args.cfg.core.clone(),
            mods: headless::mod_catalog(&args.cfg),
            project_cfg: Some(args.cfg.clone()),
            config_overrides: args.overrides.clone(),
            // Static panel-mod data (refs #686 slice 0):
            // same config truth the TUI's herdr_data
            // carries; live fields fill per hc snapshot.
            panel_data: HerdrData {
                config_roots: [
                    args.cfg.rtui_home.clone(),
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
                home: config::user_home()
                    .to_string_lossy()
                    .into_owned(),
                username: config::username(),
                exe_dir: config::exe_dir()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                prefix: prefix_spec(&args.cfg.prefix),
                prefix_label: prefix_label(&args.cfg.prefix),
                help_sections: help_sections(
                    &args.cfg,
                    &std::collections::BTreeMap::new(),
                ),
                ..HerdrData::default()
            },
            worktree_root: worktree_root(&args.cfg),
            llm_config_path: llm_config_path(),
            web: args.cfg.web.clone(),
            version: VERSION.to_string(),
            desktop: args.desktop,
        })
    } else if (args.force || args.dry_run) && args.install_mod.is_none() {
        Err("--force and --dry-run only apply to --install-mod".to_string())
    } else if let Some(src) = &args.install_mod {
        install_mod_cmd(&args, src)
    } else if let Some(path) = &args.run_mod {
        run_mod_cmd(&args, path)
    } else if args.codemode_proof {
        codemode_proof_cmd()
    } else if let Some(mode) = &args.setup_pi {
        setup_pi_cmd(mode)
    } else if let Some((dir, role, prompt)) = &args.durable_ask {
        durable_proof_cmd(dir, &format!("ask:{role}:{prompt}"), args.brain_package.as_deref())
    } else if let Some((dir, phase)) = &args.durable_proof {
        durable_proof_cmd(dir, phase, args.brain_package.as_deref())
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
