//! Sidebar domain: row list, windowing, click
//! hit-testing, and the row line builders
//! (machine/group/space/pane) with their colours.
//!
//! Principle: UI (primary), Layout (secondary).
//! Class: identity.
//! Boundary: sidebar is inventory — where things live; stable order, state at a glance, folded rows keep count and worst status.
//! Stock upstream: works — rtui space model over upstream terminals.

use crate::{config, hc, App};
use crate::{Borders, Color, FocusPane, Geometry, GroupInfo, Line, MachineInfo, Modifier, SpaceId, SpaceInfo, SpaceRename, Span, StatusKind, Style, agent_identity_style, color, count_suffix, display_width, ellipsize, enter_space_stack, leave_space_stack, fit_label, outer_borders, palette_is_light, pane_icon_span, pulse_style, reach_glyph, sidebar_title_rows, sidebar_word_allowed, status_kind, status_style, status_word, terminal_git, terminal_space_id};

/// One sidebar row (refs #349): machine -> spaces -> all
/// panes, one icon per line (fold marker on machine/space
/// lines, status icon on pane lines). Draw and click
/// hit-testing share this list so rows never drift apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SidebarRow {
    Machine(usize),
    MachineDetail,
    Space(usize),
    /// Worktree branch group (refs #553): (space index,
    /// group index into that space's groups).
    Group(usize, usize),
    Terminal(usize),
    /// `(no terminals)` at the given indent (2 = empty
    /// machine, 4 = empty space).
    Empty(usize),
}

pub(crate) fn sidebar_rows(snap: &hc::Snapshot, app: &App) -> Vec<SidebarRow> {
    let mut rows = Vec::new();
    let spaces = app.spaces(snap);
    for (mi, node) in app.machines(snap).iter().enumerate() {
        rows.push(SidebarRow::Machine(mi));
        if app.is_machine_folded(&node.id) {
            // Folded: count stays on the machine row;
            // spaces/panes (and detail) hidden.
            continue;
        }
        if app.selected_machine == Some(mi) {
            rows.push(SidebarRow::MachineDetail);
        }
        let machine_spaces: Vec<usize> = spaces
            .iter()
            .enumerate()
            .filter(|(_, sp)| sp.id.machine == node.id)
            .map(|(i, _)| i)
            .collect();
        if machine_spaces.is_empty() {
            rows.push(SidebarRow::Empty(2));
            continue;
        }
        for si in machine_spaces {
            let sp = &spaces[si];
            rows.push(SidebarRow::Space(si));
            if app.is_folded(&sp.id) {
                continue;
            }
            if sp.groups.is_empty() {
                let nested: Vec<usize> = snap
                    .terminals
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| terminal_space_id(snap, t) == sp.id)
                    .map(|(i, _)| i)
                    .collect();
                if nested.is_empty() {
                    rows.push(SidebarRow::Empty(4));
                }
                rows.extend(nested.into_iter().map(SidebarRow::Terminal));
            } else {
                // Repo space (refs #553): `↳ branch` group
                // rows, panes shifted one level under them.
                for (gi, group) in sp.groups.iter().enumerate() {
                    rows.push(SidebarRow::Group(si, gi));
                    if app.is_group_folded(&sp.id, &group.key) {
                        continue;
                    }
                    rows.extend(
                        snap.terminals
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| {
                                terminal_space_id(snap, t) == sp.id
                                    && terminal_git(snap, t).is_some_and(|git| {
                                        git.worktree_root == group.key
                                    })
                            })
                            .map(|(i, _)| SidebarRow::Terminal(i)),
                    );
                }
            }
        }
    }
    rows
}

/// First row of the sidebar window: the manual wheel
/// offset when set (clamped), else windowed so the
/// selected row stays visible when there are more rows
/// than the sidebar is tall (#108, refs #311).
pub(crate) fn sidebar_window_start(rows: &[SidebarRow], app: &App, height: usize) -> usize {
    if height == 0 || rows.len() <= height {
        return 0;
    }
    if let Some(offset) = app.sidebar_scroll {
        return offset.min(rows.len() - height);
    }
    let selected = app
        .selected_machine
        .and_then(|m| {
            rows.iter()
                .position(|r| matches!(r, SidebarRow::Machine(i) if *i == m))
        })
        .or_else(|| {
            rows.iter()
                .position(|r| matches!(r, SidebarRow::Terminal(i) if *i == app.selected))
        })
        .unwrap_or(0);
    selected
        .saturating_sub(height / 2)
        .min(rows.len() - height)
}

pub(crate) fn sidebar_window<'a>(rows: &'a [SidebarRow], app: &App, height: usize) -> &'a [SidebarRow] {
    if height == 0 {
        return &[];
    }
    let start = sidebar_window_start(rows, app, height);
    &rows[start..(start + height).min(rows.len())]
}

/// Mouse wheel over the sidebar (refs #311/#104): scroll
/// the row window by `delta` rows (3 per notch at the
/// call site), clamped, without touching selection or
/// focus. Starts from the current window (auto or
/// manual) so the first notch never jumps. Returns true
/// when the offset actually changed.
pub(crate) fn sidebar_scroll_by(
    app: &mut App,
    snap: &hc::Snapshot,
    height: usize,
    delta: i32,
) -> bool {
    let rows = sidebar_rows(snap, app);
    if height == 0 || rows.len() <= height {
        return false;
    }
    let max_start = rows.len() - height;
    let start = sidebar_window_start(&rows, app, height);
    let next = (start as i64 + delta as i64).clamp(0, max_start as i64) as usize;
    app.sidebar_scroll = Some(next);
    next != start
}

/// Wheel event at (x, y): true when it landed on the
/// visible sidebar and scrolled it. Pane wheel
/// (scrollback / program forwarding) is handled earlier
/// and never reaches here for pane coordinates.
pub(crate) fn sidebar_wheel(
    app: &mut App,
    snap: &hc::Snapshot,
    geo: &Geometry,
    cfg: &config::Config,
    x: u16,
    y: u16,
    delta: i32,
) -> bool {
    if !cfg.sidebar_visible || geo.sidebar.width == 0 {
        return false;
    }
    let inside = x >= geo.sidebar.x
        && x < geo.sidebar.x + geo.sidebar.width
        && y >= geo.sidebar.y
        && y < geo.sidebar.y + geo.sidebar.height;
    inside
        && sidebar_scroll_by(app, snap, sidebar_inner_height(geo, app), delta)
}

pub(crate) fn windowed_sidebar_rows(snap: &hc::Snapshot, app: &App, height: usize) -> Vec<SidebarRow> {
    sidebar_window(&sidebar_rows(snap, app), app, height).to_vec()
}

/// Sidebar rows that fit: no title row (refs #487, the
/// tree starts at the top; zoomed sidebar keeps one),
/// bottom row is interior (#351), vertical padding is
/// zero (#108).
pub(crate) fn sidebar_inner_height(geo: &Geometry, app: &App) -> usize {
    geo.sidebar.height.saturating_sub(sidebar_title_rows(app)) as usize
}

/// What a sidebar click selected (#71).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SidebarHit {
    /// Space-row name: enter that space's stack
    /// (refs #556; supersedes #311 B name-click fold).
    Space(usize),
    /// Space-row fold marker (`▾`/`▸` zone): toggle fold
    /// only, no switch (refs #311 A).
    SpaceMarker(usize),
    /// Worktree group-row name (refs #553): unfold +
    /// select its first pane.
    Group(usize, usize),
    /// Worktree group `↳` zone: toggle group fold only.
    GroupMarker(usize, usize),
    Terminal(usize),
    /// Machine-row name: select, or fold when already
    /// selected and expanded (refs #349).
    Machine(usize),
    /// Machine-row fold marker zone: toggle fold only.
    MachineMarker(usize),
}

/// Which pane a click focuses, and (sidebar only) which
/// row it selects. Output pane -> PTY focus, mod area ->
/// mod focus, sidebar terminal row -> select + PTY focus,
/// machine row -> select machine + sidebar focus (#71).
pub(crate) fn pane_at(
    geo: &Geometry,
    cfg: &config::Config,
    x: u16,
    y: u16,
    rows: &[SidebarRow],
    title_rows: u16,
) -> Option<(FocusPane, Option<SidebarHit>)> {
    let inside = |r: ratatui::layout::Rect| {
        x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
    };
    if let Some(output) = geo.output {
        if inside(output) {
            return Some((FocusPane::Pane, None));
        }
    }
    if geo.main.width > 0 && geo.main.height > 0 && inside(geo.main) {
        // Shared border lines count as the mod side (output
        // handled above, so the terminal keeps its border).
        return Some((FocusPane::Mod, None));
    }
    if cfg.sidebar_visible && geo.sidebar.width > 0 && inside(geo.sidebar) {
        // Zoomed sidebar title click = Sidebar focus, no
        // selection change (#287 focus route out of a
        // full-screen program when the prefix is eaten by an
        // outer multiplexer; terminal rows still select +
        // focus Pane per #68). Without a title row
        // (refs #487) the first tree row is the top row;
        // its machine row keeps the same focus route.
        if title_rows > 0 && y == geo.sidebar.y {
            return Some((FocusPane::Sidebar, None));
        }
        let row = y.saturating_sub(geo.sidebar.y + title_rows) as usize;
        // Clicking a terminal row selects it in COMMAND
        // sidebar focus (refs #525: click outside a pane
        // is COMMAND; i/Enter or click inside types).
        // Clicking a machine row selects the machine (#71).
        // Clicking elsewhere keeps sidebar focus.
        // Fold-marker zones (refs #311 A/#349): machine
        // marker = first two inner cells, space marker =
        // the two cells after its 2-cell indent, where
        // draw puts `▾ `/`▸ ` — inner offset is left
        // border (only
        // when the sidebar is not flush to the screen
        // edge, refs #314) + horizontal padding, exactly
        // as `inner_area` in draw.
        let inner_x = geo.sidebar.x
            + if cfg.border_style.border_type().is_some()
                && outer_borders(geo.sidebar, geo.pane_area)
                    .contains(Borders::LEFT)
            {
                1
            } else {
                0
            }
            + cfg.padding.min(2);
        return Some(match rows.get(row) {
            Some(SidebarRow::Space(i)) if x >= inner_x + 2 && x < inner_x + 4 => {
                (FocusPane::Sidebar, Some(SidebarHit::SpaceMarker(*i)))
            }
            Some(SidebarRow::Space(i)) => (FocusPane::Sidebar, Some(SidebarHit::Space(*i))),
            // Group marker zone: the two cells after the
            // 4-cell group indent, where draw puts `↳ `.
            Some(SidebarRow::Group(si, gi)) if x >= inner_x + 4 && x < inner_x + 6 => {
                (FocusPane::Sidebar, Some(SidebarHit::GroupMarker(*si, *gi)))
            }
            Some(SidebarRow::Group(si, gi)) => {
                (FocusPane::Sidebar, Some(SidebarHit::Group(*si, *gi)))
            }
            Some(SidebarRow::Terminal(i)) => {
                (FocusPane::Sidebar, Some(SidebarHit::Terminal(*i)))
            }
            Some(SidebarRow::Machine(i)) if x >= inner_x && x < inner_x + 2 => {
                (FocusPane::Sidebar, Some(SidebarHit::MachineMarker(*i)))
            }
            Some(SidebarRow::Machine(i)) => (FocusPane::Sidebar, Some(SidebarHit::Machine(*i))),
            _ => (FocusPane::Sidebar, None),
        });
    }
    None
}


/// Apply one sidebar click hit (refs #311): marker
/// toggles fold only, name switches or folds the shown
/// space, terminal/machine select. Returns (status
/// message, refresh selected output). Space hits are
/// applied on mouse Down only — the same-cell Up repeat
/// must not toggle a fold back or re-hit-test shifted
/// rows, so the Up site skips sidebar anchors entirely
/// (press already handled that cell, #59).
pub(crate) fn drag_zone(geo: &Geometry, x: u16, y: u16) -> &'static str {
    if y == geo.tab_bar.y {
        return "tab";
    }
    let Some(out) = geo.output else { return "outside" };
    if x < out.x || x >= out.x + out.width || y < out.y || y >= out.y + out.height {
        return "outside";
    }
    let rx = (x - out.x) as f32 / out.width.max(1) as f32;
    let ry = (y - out.y) as f32 / out.height.max(1) as f32;
    if rx < 0.25 { "left" } else if rx > 0.75 { "right" }
    else if ry < 0.25 { "top" } else if ry > 0.75 { "bottom" }
    else { "centre" }
}
pub(crate) fn sidebar_click(
    app: &mut App,
    snap: &hc::Snapshot,
    cfg: &config::Config,
    hit: SidebarHit,
) -> (Option<String>, bool) {
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let unfold_marker = match cfg.icons {
        config::IconSet::Unicode => "\u{25b8}",
        config::IconSet::Ascii => ">",
    };
    match hit {
        SidebarHit::SpaceMarker(i) => {
            let Some(sp) = app.spaces(snap).get(i).cloned() else {
                return (None, false);
            };
            match app.toggle_space_fold(snap, &sp.id) {
                Some((count, true)) => (
                    Some(format!(
                        "space {} folded ({count} terminal{} hidden \u{2014} click {unfold_marker} or l to unfold)",
                        sp.id.label(),
                        plural(count)
                    )),
                    false,
                ),
                Some((count, false)) => (
                    Some(format!(
                        "space {} unfolded ({count} terminal{})",
                        sp.id.label(),
                        plural(count)
                    )),
                    false,
                ),
                None => (None, false),
            }
        }
        SidebarHit::Space(i) => {
            let Some(sp) = app.spaces(snap).get(i).cloned() else {
                return (None, false);
            };
            // Space row is the focused thing for prefix+n
            // (refs #497), fold click included.
            app.selected_space_row = Some(sp.id.clone());
            // Double-click rename (refs #459): a second
            // click on the same space within 450 ms starts
            // the inline rename. First click enters the
            // space stack (refs #556).
            let now = std::time::Instant::now();
            let double = app.last_space_click.as_ref().is_some_and(|(id, t)| {
                id == &sp.id && now.duration_since(*t) <= std::time::Duration::from_millis(450)
            });
            app.last_space_click = Some((sp.id.clone(), now));
            if double && app.space_rename.is_none() {
                app.last_space_click = None;
                if app.start_space_rename(snap, &sp.id, false) {
                    return (
                        Some(format!(
                            "rename space {} \u{2014} type, Enter keeps, Esc cancels",
                            sp.id.label()
                        )),
                        true,
                    );
                }
            }
            // Empty bookmark click spawns there (refs
            // #497 slice 2); gone target honest, remove
            // via prefix+Shift+B / menu still works.
            if sp.bookmark && sp.terminals == 0 {
                if sp.unavailable {
                    return (
                        Some(format!(
                            "bookmark {} unavailable (dir/machine gone) \u{2014} prefix+Shift+B removes",
                            sp.id.label()
                        )),
                        false,
                    );
                }
                leave_space_stack(app);
                app.bookmark_spawn = Some(sp.id.clone());
                return (
                    Some(format!("bookmark {}: starting shell\u{2026}", sp.id.label())),
                    true,
                );
            }
            // Name click enters the space stack (refs
            // #556); only the ▾/▸ icon folds. Another
            // space's name stacks that space instead.
            match enter_space_stack(app, snap, &sp.id) {
                Some(msg) => (Some(msg), true),
                None => (
                    Some(format!(
                        "space {}: no live panes to stack",
                        sp.id.label()
                    )),
                    false,
                ),
            }
        }
        SidebarHit::GroupMarker(si, gi) => {
            let Some(sp) = app.spaces(snap).get(si).cloned() else {
                return (None, false);
            };
            let Some(group) = sp.groups.get(gi).cloned() else {
                return (None, false);
            };
            match app.toggle_group_fold(snap, &sp.id, &group.key) {
                Some((label, count, true)) => (
                    Some(format!(
                        "worktree {label} folded ({count} terminal{} hidden)",
                        plural(count)
                    )),
                    false,
                ),
                Some((label, count, false)) => (
                    Some(format!(
                        "worktree {label} unfolded ({count} terminal{})",
                        plural(count)
                    )),
                    false,
                ),
                None => (None, false),
            }
        }
        SidebarHit::Group(si, gi) => {
            let Some(sp) = app.spaces(snap).get(si).cloned() else {
                return (None, false);
            };
            let Some(group) = sp.groups.get(gi).cloned() else {
                return (None, false);
            };
            // Unfold and land on the group's first pane.
            app.folded_groups
                .remove(&(sp.id.clone(), group.key.clone()));
            app.active_space = Some(sp.id.clone());
            app.selected_space_row = None;
            app.selected_machine = None;
            app.sidebar_scroll = None;
            if let Some(i) = snap.terminals.iter().position(|t| {
                terminal_space_id(snap, t) == sp.id
                    && terminal_git(snap, t)
                        .is_some_and(|git| git.worktree_root == group.key)
            }) {
                app.selected = i;
                app.enter_command(snap);
            }
            (
                Some(format!(
                    "worktree {} ({count} terminal{})",
                    group.label,
                    plural(group.terminals),
                    count = group.terminals
                )),
                true,
            )
        }
        SidebarHit::Terminal(i) => {
            app.selected = i;
            app.enter_command(snap);
            app.selected_space_row = None;
            // Selection mode follows the clicked row kind:
            // j/k move terminals again, not machines.
            app.selected_machine = None;
            app.sidebar_scroll = None;
            (None, true)
        }
        SidebarHit::MachineMarker(i) => {
            let Some(node) = app.machines(snap).get(i).cloned() else {
                return (None, false);
            };
            match app.toggle_machine_fold(snap, &node.id) {
                Some((count, true)) => (
                    Some(format!(
                        "machine {} folded ({count} terminal{} hidden \u{2014} click {unfold_marker} or l to unfold)",
                        node.label,
                        plural(count)
                    )),
                    false,
                ),
                Some((count, false)) => (
                    Some(format!(
                        "machine {} unfolded ({count} terminal{})",
                        node.label,
                        plural(count)
                    )),
                    false,
                ),
                None => (None, false),
            }
        }
        SidebarHit::Machine(i) => {
            let Some(node) = app.machines(snap).get(i).cloned() else {
                return (None, false);
            };
            match app.click_machine_name(snap, i) {
                Some((count, true)) => (
                    Some(format!(
                        "machine {} folded ({count} terminal{} hidden \u{2014} click {unfold_marker} or l to unfold)",
                        node.label,
                        plural(count)
                    )),
                    false,
                ),
                Some((_, false)) => (app.machine_detail(snap), false),
                None => (None, false),
            }
        }
    }
}

/// Sidebar terminal row text, name-first: the address
/// prefix and detail never eat the name. Detail appears
/// only when it fits whole; a hash-like name token is
/// shortened to 8 chars + …. No `@machine` suffix — the
/// hierarchy line above already names the machine
/// (refs #349, one icon per line).
pub(crate) fn terminal_row_text(t: &hc::Entry, budget: usize) -> String {
    // Custom pane name (refs #497) is display-only and
    // wins over the record name/title.
    if let Some(custom) = &t.name_override {
        return ellipsize(custom, budget);
    }
    let name = t
        .label
        .strip_prefix(&format!("{} ", t.address))
        .unwrap_or(&t.label);
    let name = name
        .split_whitespace()
        .map(|w| {
            if w.len() >= 16 && w.chars().all(|c| c.is_ascii_hexdigit()) {
                format!("{}…", &w[..8])
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let detail_restates = t.status.as_deref().is_some_and(|st| {
        t.detail == st
            || t.detail.starts_with(&format!("{st} "))
            || t.detail.starts_with(&format!("{st}("))
    });
    let mut text = name;
    if !t.detail.is_empty()
        && !detail_restates
        && t.machine.as_deref() != Some(t.detail.as_str())
        && display_width(&text) + 1 + display_width(&t.detail) <= budget
    {
        text = format!("{text} {}", t.detail);
    }
    text
}

/// Sidebar row with a colored status symbol: prefix + symbol
/// + ellipsized rest, total never over `width` cells, so a
/// long label can hide neither the symbol nor the border.
/// Agent panes show `◆` in the symbol cell (refs #551),
/// in their identity colour (refs #592).
pub(crate) fn sidebar_status_line(
    prefix: &str,
    kind: Option<StatusKind>,
    agent_hex: Option<&str>,
    reach: Option<(bool, &str)>,
    rest: &str,
    width: usize,
    style: Style,
    cfg: &config::Config,
) -> Line<'static> {
    // Reach (refs #592): target row shows ◎/◉ in the
    // actor's colour; blocked amber still wins.
    let reach_sym = reach
        .filter(|_| kind != Some(StatusKind::Blocked))
        .map(|(write, hex)| {
            Span::styled(
                reach_glyph(write, cfg.icons),
                Style::default().fg(color(hex)).add_modifier(Modifier::BOLD),
            )
        });
    let Some(mut sym) = reach_sym.or_else(|| pane_icon_span(kind, agent_hex, cfg)) else {
        let text = ellipsize(&format!("{prefix}{rest}"), width);
        // Selected row: highlight fills the full inner width
        // (no > marker; fill + bold is the cue).
        let text = if style.bg.is_some() {
            format!("{text:<width$}", width = width)
        } else {
            text
        };
        return Line::from(Span::styled(text, style));
    };
    let budget = width.saturating_sub(display_width(prefix) + 2);
    if let Some(bg) = style.bg {
        sym.style = sym.style.bg(bg);
    }
    // Icon+color+word where the word fits whole (#314)
    // and the kind earns a sidebar word (working/blocked
    // only); otherwise icon+color only, name ellipsized.
    // Agent `◆` keeps the same word policy (refs #551).
    let word = kind.map(status_word).unwrap_or("");
    let show_word = kind.is_some_and(sidebar_word_allowed)
        && display_width(rest) + 1 + display_width(word) <= budget;
    let mut spans = vec![
        Span::styled(prefix.to_string(), style),
        sym,
        Span::styled(format!(" {}", ellipsize(rest, budget)), style),
    ];
    if show_word {
        // Status word follows the icon: identity hue for
        // agents (amber/red still override), status
        // colour for plain panes (refs #592).
        let kind = kind.unwrap_or(StatusKind::Idle);
        let word_style = match agent_hex {
            Some(hex) => agent_identity_style(kind, hex, cfg),
            None => status_style(kind, cfg),
        };
        let mut w = Span::styled(format!(" {word}"), word_style);
        if let Some(bg) = style.bg {
            w.style = w.style.bg(bg);
        }
        spans.push(w);
    }
    if let Some(bg) = style.bg {
        let used: usize = spans.iter().map(|sp| display_width(&sp.content)).sum();
        if used < width {
            spans.push(Span::styled(
                " ".repeat(width - used),
                Style::default().bg(bg),
            ));
        }
    }
    Line::from(spans)
}

/// Machine reachability for the hierarchy row (refs
/// #349): identity color normally, dim/red when
/// unreachable — state overrides identity honestly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MachineState {
    Connected,
    Unreachable,
    Unknown,
    Local,
}

pub(crate) fn machine_state(m: &hc::Entry) -> MachineState {
    let text = format!(
        "{} {}",
        m.status.as_deref().unwrap_or_default(),
        m.detail
    )
    .to_ascii_lowercase();
    if m.label == "this machine"
        || m.label == "local"
        || text.split_whitespace().any(|w| w == "local")
    {
        MachineState::Local
    } else if text.contains("unreachable")
        || text.contains("offline")
        || text.contains("disconnected")
        || text.contains("unconnected")
        || text.contains("not connected")
    {
        MachineState::Unreachable
    } else if text.contains("connected")
        || text.contains("online")
        || text.contains("reachable")
        || text.contains("live")
    {
        MachineState::Connected
    } else {
        MachineState::Unknown
    }
}

/// Fold marker, the one icon on a machine/space line
/// (refs #349): `▾` expanded, `▸` folded; ascii `v`/`>`.
pub(crate) fn fold_marker(folded: bool, cfg: &config::Config) -> &'static str {
    match (cfg.icons, folded) {
        (config::IconSet::Unicode, false) => "\u{25be} ",
        (config::IconSet::Unicode, true) => "\u{25b8} ",
        (config::IconSet::Ascii, false) => "v ",
        (config::IconSet::Ascii, true) => "> ",
    }
}

/// `▾ label` / folded `▸ label (count)` — one icon (the fold marker), color
/// does the rest (refs #349): marker + name in the
/// machine's deterministic identity color; unreachable
/// goes dim with a red marker honestly; a needs-you pane
/// inside turns the marker amber (status wins over
/// identity, folded rows still signal). Selected row
/// keeps the full-width fill + bold.
pub(crate) fn machine_row_line(
    node: &MachineInfo,
    folded: bool,
    width: usize,
    style: Style,
    cfg: &config::Config,
) -> Line<'static> {
    let identity = machine_color_hex(&node.id, cfg)
        .map(|hex| color(&hex))
        .unwrap_or_else(|| color(&cfg.palette.foreground));
    let needs_you = node.status.as_deref() == Some("blocked");
    let marker_style =
        if style.bg.is_some() && !needs_you && node.state != MachineState::Unreachable {
            style
        } else if node.state == MachineState::Unreachable {
            status_style(StatusKind::Error, cfg)
        } else if needs_you {
            status_style(StatusKind::Blocked, cfg)
        } else {
            Style::default().fg(identity).add_modifier(Modifier::BOLD)
        };
    let mut marker_style = marker_style;
    if let Some(bg) = style.bg {
        marker_style = marker_style.bg(bg);
    }
    // Energy (#450): marker pulses only when a pane
    // inside needs you; working/idle markers stay still.
    let marker_style = pulse_style(marker_style, cfg, needs_you);
    let name_style = if style.bg.is_some() {
        style
    } else if node.state == MachineState::Unreachable {
        Style::default().fg(color(&cfg.palette.dim))
    } else {
        Style::default().fg(identity).add_modifier(Modifier::BOLD)
    };
    let budget = width.saturating_sub(2);
    let mut spans = vec![
        Span::styled(fold_marker(folded, cfg), marker_style),
        Span::styled(
            fit_label(
                &node.label,
                &count_suffix(node.terminals, node.agents, folded, cfg.icons),
                budget,
            ),
            name_style,
        ),
    ];
    if let Some(bg) = style.bg {
        let used: usize = spans.iter().map(|sp| display_width(&sp.content)).sum();
        if used < width {
            spans.push(Span::styled(
                " ".repeat(width - used),
                Style::default().bg(bg),
            ));
        }
    }
    Line::from(spans)
}

/// Worktree group icon (refs #553, picked): `↳`
/// sub-group, ascii `>`; one icon per sidebar line.
pub(crate) fn group_marker(cfg: &config::Config) -> &'static str {
    match cfg.icons {
        config::IconSet::Unicode => "\u{21b3} ",
        config::IconSet::Ascii => "> ",
    }
}

/// `    ↳ branch` / folded `    ↳ branch (count) ◆n` —
/// one icon (the group marker), indented under its repo
/// space (refs #553). Label dimmer than the space name;
/// marker takes the aggregate status color when something
/// inside is blocked/working, else dim.
pub(crate) fn group_row_line(
    group: &GroupInfo,
    folded: bool,
    width: usize,
    cfg: &config::Config,
) -> Line<'static> {
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let marker_style = match status_kind(group.status.as_deref()) {
        Some(kind @ (StatusKind::Blocked | StatusKind::Working)) => {
            status_style(kind, cfg)
        }
        _ => dim,
    };
    let marker_style = pulse_style(
        marker_style,
        cfg,
        group.status.as_deref() == Some("blocked"),
    );
    let budget = width.saturating_sub(6);
    let suffix =
        count_suffix(group.terminals, group.agents, folded, cfg.icons);
    Line::from(vec![
        Span::styled("    ", dim),
        Span::styled(group_marker(cfg), marker_style),
        Span::styled(fit_label(&group.label, &suffix, budget), dim),
    ])
}

/// `  ▾ name` / folded `  ▸ name (count)` — one icon (the fold marker),
/// indented under its machine (refs #349). Name in the
/// space's identity color (machine+space keyed), active
/// bold; marker takes the aggregate status color when
/// something inside is blocked/working, else identity.
/// Space row, with the inline rename editor when this
/// space is being renamed (refs #459): the edited text
/// replaces the name, pre-selected text is reversed, and
/// a block cursor marks the insertion point. Same row,
/// same budget — no extra cells for the editor.
pub(crate) fn space_row_line_rename(
    sp: &SpaceInfo,
    folded: bool,
    active: bool,
    width: usize,
    cfg: &config::Config,
    rename: Option<&SpaceRename>,
) -> Line<'static> {
    let identity = space_color_hex_id(&sp.id, cfg)
        .map(|hex| color(&hex))
        .unwrap_or_else(|| color(&cfg.palette.accent));
    let name_style = if active {
        Style::default().fg(identity).add_modifier(Modifier::BOLD)
    } else if cfg.space_color {
        Style::default().fg(identity)
    } else {
        Style::default().fg(color(&cfg.palette.foreground))
    };
    let marker_style = match status_kind(sp.status.as_deref()) {
        Some(kind @ (StatusKind::Blocked | StatusKind::Working)) => status_style(kind, cfg),
        _ => name_style,
    };
    let marker_style = pulse_style(
        marker_style,
        cfg,
        sp.status.as_deref() == Some("blocked"),
    );
    let budget = width.saturating_sub(4);
    let mut spans = vec![
        Span::styled("  ", name_style),
        Span::styled(fold_marker(folded, cfg), marker_style),
    ];
    match rename {
        Some(r) if r.space_id() == Some(&sp.id) => {
            // Editor: text + block cursor, ellipsized to
            // the same budget as the name it replaces.
            let edit_style = name_style.add_modifier(Modifier::UNDERLINED);
            if r.selected_all {
                spans.push(Span::styled(
                    ellipsize(&r.text, budget),
                    edit_style.add_modifier(Modifier::REVERSED),
                ));
            } else {
                let before: String = r.text.chars().take(r.cursor).collect();
                let after: String = r.text.chars().skip(r.cursor).collect();
                let shown = ellipsize(&format!("{before}\u{2588}{after}"), budget);
                spans.push(Span::styled(shown, edit_style));
            }
        }
        _ => {
            // Bookmark star / gone mark (refs #497
            // slice 2): one suffix glyph, hover has path.
            let suffix = if sp.unavailable {
                if cfg.icons == config::IconSet::Ascii { " ?" } else { " \u{26a0}" }
            } else if sp.bookmark {
                if cfg.icons == config::IconSet::Ascii { " *" } else { " \u{2605}" }
            } else {
                ""
            };
            let suffix = format!(
                "{}{suffix}",
                count_suffix(sp.terminals, sp.agents, folded, cfg.icons)
            );
            let style = if sp.unavailable {
                Style::default().fg(color(&cfg.palette.dim))
            } else {
                name_style
            };
            spans.push(Span::styled(
                fit_label(&sp.name, &suffix, budget),
                style,
            ));
        }
    }
    Line::from(spans)
}

/// Curated per-space identity hues (dark/light variants),
/// contrast-checked against bundled themes in tests. Identity
/// color only: state symbols keep their state color+shape.
pub(crate) const SPACE_HUES_DARK: [&str; 8] = [
    "#2dd4bf", "#60a5fa", "#a78bfa", "#f472b6",
    "#fb923c", "#facc15", "#a3e635", "#22d3ee",
];
pub(crate) const SPACE_HUES_LIGHT: [&str; 8] = [
    "#0f766e", "#2563eb", "#7c3aed", "#db2777",
    "#ea580c", "#a16207", "#4d7c0f", "#0891b2",
];

/// Stable FNV-1a hash: same space name, same hue, every
/// session and machine. No randomness, no animation.
pub(crate) fn space_hue_index(name: &str) -> usize {
    let mut hash: u32 = 0x811c_9dc5;
    for b in name.bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    // Splitmix-style finalizer: plain FNV low bits collide
    // for similar names (herdr-rtui vs scratch both yellow).
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x7feb_352d);
    hash ^= hash >> 15;
    (hash % 8) as usize
}

pub(crate) fn space_color_hex(name: &str, cfg: &config::Config) -> Option<String> {
    if !cfg.space_color {
        return None;
    }
    if let Some(hex) = cfg.space_colors.get(name) {
        return Some(hex.clone());
    }
    let hues = if palette_is_light(cfg) {
        SPACE_HUES_LIGHT
    } else {
        SPACE_HUES_DARK
    };
    Some(hues[space_hue_index(name)].to_string())
}

/// Space identity color keyed machine+space (refs
/// #349): `space_colors` overrides match `machine/name`
/// first, then the bare name (existing settings keep
/// working); the hash seed is the qualified key, so the
/// same space name on two machines differs.
pub(crate) fn space_color_hex_id(id: &SpaceId, cfg: &config::Config) -> Option<String> {
    if !cfg.space_color {
        return None;
    }
    if let Some(hex) = cfg
        .space_colors
        .get(&id.key())
        .or_else(|| cfg.space_colors.get(&id.name))
    {
        return Some(hex.clone());
    }
    let hues = if palette_is_light(cfg) {
        SPACE_HUES_LIGHT
    } else {
        SPACE_HUES_DARK
    };
    Some(hues[space_hue_index(&id.color_key())].to_string())
}

/// Machine identity color (refs #349): same curated
/// palette and `space_color` on/off switch as spaces,
/// seeded `machine:<id>` so a machine and a same-named
/// space do not collide. Same machine, same color,
/// every session; theme-aware dark/light variants.
pub(crate) fn machine_color_hex(id: &str, cfg: &config::Config) -> Option<String> {
    if !cfg.space_color {
        return None;
    }
    let hues = if palette_is_light(cfg) {
        SPACE_HUES_LIGHT
    } else {
        SPACE_HUES_DARK
    };
    Some(hues[space_hue_index(&format!("machine:{id}"))].to_string())
}

/// Identity color of the shown space, or the theme accent
/// when space colors are off / no space is shown. Hue only —
/// geometry never depends on this.
pub(crate) fn current_space_color(app: &App, snap: &hc::Snapshot, cfg: &config::Config) -> Color {
    app.shown_space(snap)
        .and_then(|id| space_color_hex_id(&id, cfg))
        .map(|hex| color(&hex))
        .unwrap_or_else(|| color(&cfg.palette.accent))
}

/// Readable text color on a filled identity surface, by
/// luminance of the fill.
pub(crate) fn fg_on(fill: Color) -> Color {
    match fill {
        Color::Rgb(r, g, b) => {
            let lum = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
            if lum > 140.0 {
                Color::Rgb(0x17, 0x19, 0x1d)
            } else {
                Color::Rgb(0xff, 0xff, 0xff)
            }
        }
        _ => Color::Reset,
    }
}

/// Needs-you inbox + next-action strips (refs #398,
/// space audit 7+9): rows reserved above the status bar
/// only while someone is blocked or the state is
/// abnormal/empty; calm+normal earns no cells.

/// Indices of blocked (needs-you) terminals.
pub(crate) fn blocked_indices(snap: &hc::Snapshot) -> Vec<usize> {
    snap.terminals
        .iter()
        .enumerate()
        .filter(|(_, t)| t.status.as_deref() == Some("blocked"))
        .map(|(i, _)| i)
        .collect()
}
