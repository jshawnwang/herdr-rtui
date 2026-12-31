//! Sidebar domain: row list, windowing, click
//! hit-testing, and the row line builders
//! (machine/group/space/pane) with their colours.
//!
//! Principle: UI (primary), Layout (secondary).
//! Class: identity.
//! Boundary: sidebar is inventory — where things live; stable order, state at a glance, folded rows keep count and worst status.
//! Stock upstream: works — rtui space model over upstream terminals.

use crate::{config, hc, App};
use crate::{Borders, Color, FocusPane, Geometry, GroupInfo, Line, MachineInfo, Modifier, PaneCounts, SpaceId, SpaceInfo, SpaceRename, Span, StatusKind, Style, agent_identity_style, ask_is_agent, color, count_suffix, display_width, ellipsize, enter_group_stack, enter_space_stack, fit_label, leave_space_stack, outer_borders, palette_is_light, pane_icon_span, pulse_style, reach_glyph, sidebar_title_rows, sidebar_word_allowed, status_kind, status_style, status_word, summary_suffix, terminal_git, terminal_space_id};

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

/// A pane row earns its sidebar cells only with news
/// (refs #768): working/blocked/error/unknown status,
/// read error, unavailable, renamed by the user, or
/// selected. Plain idle/live/done shells and idle
/// agents collapse into the space/branch summary
/// counts — `shellNN` is an identity, not information;
/// the where is already on the rows above it.
pub(crate) fn pane_is_news(app: &App, snap: &hc::Snapshot, i: usize) -> bool {
    let Some(t) = snap.terminals.get(i) else {
        return false;
    };
    i == app.selected
        || t.name_override
            .as_deref()
            .is_some_and(|n| !n.trim().is_empty())
        || t.read_error.is_some()
        || app.entry_unavailable(t)
        || matches!(
            status_kind(t.status.as_deref()),
            Some(
                StatusKind::Working
                    | StatusKind::Blocked
                    | StatusKind::Error
                    | StatusKind::Unknown
            )
        )
}

/// Attention bucket for the `!` count (refs #768):
/// blocked/error/unknown, read error, unavailable —
/// status wins over agent identity.
fn pane_is_attention(app: &App, t: &hc::Entry) -> bool {
    t.read_error.is_some()
        || app.entry_unavailable(t)
        || matches!(
            status_kind(t.status.as_deref()),
            Some(
                StatusKind::Blocked
                    | StatusKind::Error
                    | StatusKind::Unknown
            )
        )
}

/// Terminal indices of one bucket: a space's own panes
/// (`group_key` None, non-repo space) or one worktree
/// branch's panes, in snapshot order (stable; activity
/// never reorders rows, refs #768).
pub(crate) fn bucket_indices(
    snap: &hc::Snapshot,
    id: &SpaceId,
    group_key: Option<&str>,
) -> Vec<usize> {
    snap.terminals
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            terminal_space_id(snap, t) == *id
                && match group_key {
                    None => true,
                    Some(key) => terminal_git(snap, t)
                        .is_some_and(|git| git.worktree_root == key),
                }
        })
        .map(|(i, _)| i)
        .collect()
}

/// Summary counts for one bucket (refs #768).
/// `collapsed` counts plain panes with no row under
/// the current mode: collapse on and the bucket not
/// expanded in place.
pub(crate) fn bucket_counts(
    app: &App,
    snap: &hc::Snapshot,
    id: &SpaceId,
    group_key: Option<&str>,
) -> PaneCounts {
    let expanded = app
        .expanded_idle
        .contains(&(id.clone(), group_key.map(str::to_string)));
    let mut counts = PaneCounts { expanded, ..Default::default() };
    for i in bucket_indices(snap, id, group_key) {
        let t = &snap.terminals[i];
        if pane_is_attention(app, t) {
            counts.attention += 1;
        } else if ask_is_agent(t) {
            counts.agents += 1;
        } else {
            counts.idle += 1;
        }
        if app.sidebar_idle_panes == config::SidebarIdlePanes::Collapse
            && !expanded
            && !pane_is_news(app, snap, i)
        {
            counts.collapsed += 1;
        }
    }
    counts
}

/// Whether pane `i` of bucket (`id`, `group_key`) gets
/// a sidebar row right now (refs #768).
fn pane_row_shown(
    app: &App,
    snap: &hc::Snapshot,
    id: &SpaceId,
    group_key: Option<&str>,
    i: usize,
) -> bool {
    app.sidebar_idle_panes == config::SidebarIdlePanes::Show
        || app
            .expanded_idle
            .contains(&(id.clone(), group_key.map(str::to_string)))
        || pane_is_news(app, snap, i)
}

/// Keyboard parity for the count click (refs #768):
/// `l` on an unfolded branch/space with collapsed
/// plain panes expands them in place; `h` on an
/// expanded bucket re-collapses before folding.
/// Returns the status message when it acted; `None`
/// lets h/l fall through to fold/unfold.
pub(crate) fn idle_expand_key(
    app: &mut App,
    snap: &hc::Snapshot,
    expand: bool,
) -> Option<String> {
    if app.sidebar_idle_panes != config::SidebarIdlePanes::Collapse {
        return None;
    }
    let (id, group) = match app.selected_group(snap) {
        Some((id, group)) => (id, Some(group)),
        None => {
            let t = snap.terminals.get(app.selected)?;
            (terminal_space_id(snap, t), None)
        }
    };
    if app.is_folded(&id)
        || group
            .as_ref()
            .is_some_and(|g| app.is_group_folded(&id, &g.key))
    {
        return None;
    }
    let key = (id.clone(), group.as_ref().map(|g| g.key.clone()));
    let what = match &group {
        Some(g) => format!("worktree {}", g.label),
        None => format!("space {}", id.label()),
    };
    if expand {
        if app.expanded_idle.contains(&key) {
            return None;
        }
        let counts = bucket_counts(app, snap, &key.0, key.1.as_deref());
        if counts.collapsed == 0 {
            return None;
        }
        app.expanded_idle.insert(key);
        Some(format!(
            "{what}: {} plain pane{} shown \u{2014} h re-collapses",
            counts.collapsed,
            if counts.collapsed == 1 { "" } else { "s" }
        ))
    } else if app.expanded_idle.remove(&key) {
        Some(format!("{what}: plain panes collapsed to counts"))
    } else {
        None
    }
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
                rows.extend(
                    nested
                        .into_iter()
                        .filter(|&i| {
                            pane_row_shown(app, snap, &sp.id, None, i)
                        })
                        .map(SidebarRow::Terminal),
                );
            } else {
                // Repo space (refs #553): `↳ branch` group
                // rows, panes shifted one level under them.
                for (gi, group) in sp.groups.iter().enumerate() {
                    rows.push(SidebarRow::Group(si, gi));
                    if app.is_group_folded(&sp.id, &group.key) {
                        continue;
                    }
                    rows.extend(
                        bucket_indices(snap, &sp.id, Some(&group.key))
                            .into_iter()
                            .filter(|&i| {
                                pane_row_shown(
                                    app,
                                    snap,
                                    &sp.id,
                                    Some(&group.key),
                                    i,
                                )
                            })
                            .map(SidebarRow::Terminal),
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
    /// Worktree group-row name (refs #553/#768): the
    /// branch is a door — stack that worktree's panes
    /// view-only, like the space-name click (#556).
    /// Never a git checkout.
    Group(usize, usize),
    /// Summary-count cluster on a space row (group
    /// None) or branch row (refs #768): expand the
    /// bucket's collapsed plain panes in place, or
    /// re-collapse them.
    Counts(usize, Option<usize>),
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
            app.selected_group_row = None;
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
            // The branch is a door (refs #768): stack
            // that worktree's panes view-only. The `↳`
            // marker above folds only; this never runs
            // a git checkout.
            match enter_group_stack(
                app,
                snap,
                &sp.id,
                &group.key,
                &group.label,
            ) {
                Some(msg) => {
                    app.force_leave_pin_tab(snap);
                    (Some(msg), true)
                }
                None => (
                    Some(format!(
                        "worktree {}: no live panes to stack",
                        group.label
                    )),
                    false,
                ),
            }
        }
        SidebarHit::Counts(si, gi) => {
            let Some(sp) = app.spaces(snap).get(si).cloned() else {
                return (None, false);
            };
            let (key, what) = match gi {
                Some(gi) => {
                    let Some(group) = sp.groups.get(gi).cloned()
                    else {
                        return (None, false);
                    };
                    (
                        (sp.id.clone(), Some(group.key.clone())),
                        format!("worktree {}", group.label),
                    )
                }
                None => (
                    (sp.id.clone(), None),
                    format!("space {}", sp.id.label()),
                ),
            };
            // Expand in place / re-collapse (refs #768):
            // rows appear under the same row, stable
            // order, nothing else moves.
            if app.expanded_idle.remove(&key) {
                (
                    Some(format!(
                        "{what}: plain panes collapsed to counts"
                    )),
                    false,
                )
            } else {
                let counts =
                    bucket_counts(app, snap, &key.0, key.1.as_deref());
                app.expanded_idle.insert(key);
                (
                    Some(format!(
                        "{what}: {} plain pane{} shown \u{2014} click the count to collapse",
                        counts.collapsed,
                        plural(counts.collapsed)
                    )),
                    false,
                )
            }
        }
        SidebarHit::Terminal(i) => {
            app.selected = i;
            app.enter_command(snap);
            app.selected_space_row = None;
            app.selected_group_row = None;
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

/// Split `name + suffix` for a row budget (refs
/// #768): the suffix (summary counts / folded count)
/// stays whole, the name ellipsizes first — a long
/// branch name must not hide its counts at 60/80/100
/// cols. Returns (name part, suffix part); the count
/// click zone is the suffix part's cells.
pub(crate) fn fit_label_parts(
    name: &str,
    suffix: &str,
    budget: usize,
) -> (String, String) {
    if display_width(name) + display_width(suffix) <= budget {
        return (name.to_string(), suffix.to_string());
    }
    let name_budget = budget.saturating_sub(display_width(suffix));
    (ellipsize(name, name_budget), suffix.to_string())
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
    counts: Option<&PaneCounts>,
    hovered: bool,
    cursor: bool,
) -> Line<'static> {
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let accent = Style::default()
        .fg(color(&cfg.palette.accent))
        .add_modifier(Modifier::BOLD);
    // The branch is a door (refs #768): hover turns it
    // vivid so the click is discoverable; the keyboard
    // cursor fills the row like a selected pane.
    let sel = Style::default()
        .fg(color(&cfg.palette.accent))
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let marker_style = if cursor {
        sel
    } else if hovered {
        accent
    } else {
        match status_kind(group.status.as_deref()) {
            Some(kind @ (StatusKind::Blocked | StatusKind::Working)) => {
                status_style(kind, cfg)
            }
            _ => dim,
        }
    };
    let marker_style = pulse_style(
        marker_style,
        cfg,
        group.status.as_deref() == Some("blocked") && !cursor,
    );
    let budget = width.saturating_sub(6);
    let suffix = if folded {
        count_suffix(group.terminals, group.agents, true, cfg.icons)
    } else {
        counts
            .map(|c| summary_suffix(c, cfg.icons))
            .unwrap_or_default()
    };
    let (name, suffix) = fit_label_parts(&group.label, &suffix, budget);
    let name_style = if cursor {
        sel
    } else if hovered {
        accent
    } else {
        dim
    };
    let suffix_style = if cursor {
        sel
    } else if counts.is_some_and(|c| c.attention > 0) && !folded {
        status_style(StatusKind::Blocked, cfg)
    } else if hovered {
        accent
    } else {
        dim
    };
    let indent_style = if cursor { sel } else { dim };
    let mut spans = vec![
        Span::styled("    ", indent_style),
        Span::styled(group_marker(cfg), marker_style),
        Span::styled(name, name_style),
        Span::styled(suffix, suffix_style),
    ];
    if cursor {
        let used: usize =
            spans.iter().map(|sp| display_width(&sp.content)).sum();
        if used < width {
            spans.push(Span::styled(
                " ".repeat(width - used),
                Style::default().bg(color(&cfg.palette.selection)),
            ));
        }
    }
    Line::from(spans)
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
    counts: Option<&PaneCounts>,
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
            // Expanded non-repo space carries the
            // summary counts (refs #768); folded keeps
            // `(count) ◆`; a repo space's branch rows
            // carry theirs, so it shows none (no
            // duplicate information).
            let counts_suffix = if folded {
                count_suffix(sp.terminals, sp.agents, true, cfg.icons)
            } else {
                counts
                    .map(|c| summary_suffix(c, cfg.icons))
                    .unwrap_or_default()
            };
            let suffix = format!("{counts_suffix}{suffix}");
            let style = if sp.unavailable {
                Style::default().fg(color(&cfg.palette.dim))
            } else {
                name_style
            };
            let (name, suffix) =
                fit_label_parts(&sp.name, &suffix, budget);
            spans.push(Span::styled(name, style));
            let suffix_style =
                if counts.is_some_and(|c| c.attention > 0) && !folded {
                    status_style(StatusKind::Blocked, cfg)
                } else {
                    style
                };
            spans.push(Span::styled(suffix, suffix_style));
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
    // Per-space `.herdr/config.json` color (refs #787)
    // wins over settings `space_colors`; the global
    // `space_color: false` switch above still hides all
    // identity colours. TTL-cached read, never per frame.
    if id.machine == "local" {
        if let Some(dir) = &id.dir {
            if let Some(hex) = crate::space_config::color_for_dir(dir) {
                return Some(hex);
            }
        }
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

/// j/k over sidebar rows (refs #768): branch rows are
/// stops, pane rows are the news/expanded panes shown.
/// Landing on a branch sets the keyboard cursor (Enter
/// stacks it, h/l folds it) without moving the
/// selected terminal; landing on a pane selects it and
/// clears the cursor. Returns the status hint for a
/// branch landing. None: no row move happened (at the
/// end, or the current selection has no row — folded
/// space/machine), so the caller falls back to the
/// terminal-list move, which also crosses folded
/// spaces in accordion mode.
pub(crate) fn select_sidebar_row(
    app: &mut App,
    snap: &hc::Snapshot,
    forward: bool,
) -> Option<Option<String>> {
    let rows = sidebar_rows(snap, app);
    let navigable: Vec<SidebarRow> = rows
        .into_iter()
        .filter(|r| {
            matches!(r, SidebarRow::Group(..) | SidebarRow::Terminal(_))
        })
        .collect();
    if navigable.is_empty() {
        return None;
    }
    let spaces = app.spaces(snap);
    let current = match &app.selected_group_row {
        Some((id, key)) => navigable.iter().position(|r| match r {
            SidebarRow::Group(si, gi) => spaces
                .get(*si)
                .is_some_and(|sp| &sp.id == id && sp.groups.get(*gi).is_some_and(|g| &g.key == key)),
            _ => false,
        }),
        None => navigable
            .iter()
            .position(|r| *r == SidebarRow::Terminal(app.selected)),
    }?;
    let next = if forward {
        current + 1
    } else {
        match current.checked_sub(1) {
            Some(n) => n,
            // At the first row: clamp, except accordion
            // crossing into a folded space above keeps
            // the terminal-list move.
            None if app.space_fold == config::SpaceFold::Accordion => {
                return None;
            }
            None => return Some(None),
        }
    };
    let Some(row) = navigable.get(next).copied() else {
        // At the last row: clamp (collapsed panes are
        // not j/k stops), except accordion crossing
        // into a folded space below.
        if app.space_fold == config::SpaceFold::Accordion {
            return None;
        }
        return Some(None);
    };
    // Accordion crossing into another space keeps the
    // old terminal-list behaviour (unfold + fold rest).
    if app.space_fold == config::SpaceFold::Accordion {
        let row_space = match row {
            SidebarRow::Group(si, _) => {
                spaces.get(si).map(|sp| sp.id.clone())
            }
            SidebarRow::Terminal(i) => snap
                .terminals
                .get(i)
                .map(|t| terminal_space_id(snap, t)),
            _ => None,
        };
        let cur_space = snap
            .terminals
            .get(app.selected)
            .map(|t| terminal_space_id(snap, t));
        if row_space.is_some() && row_space != cur_space {
            return None;
        }
    }
    app.sidebar_scroll = None;
    app.selected_machine = None;
    match row {
        SidebarRow::Group(si, gi) => {
            let sp = spaces.get(si)?;
            let group = sp.groups.get(gi)?;
            app.selected_group_row =
                Some((sp.id.clone(), group.key.clone()));
            app.selected_space_row = None;
            Some(Some(format!(
                "worktree {} — Enter stacks its panes, h/l folds",
                group.label
            )))
        }
        SidebarRow::Terminal(i) => {
            app.selected = i;
            app.selected_group_row = None;
            app.selected_space_row = None;
            Some(None)
        }
        _ => None,
    }
}

/// One clickable zone on a space/branch row (refs
/// #768): the branch name (door: stack the worktree)
/// and the summary-count cluster (expand/re-collapse
/// plain panes). Shared by chrome targets (hover
/// vivid + tooltip + status hint) and the plain
/// sidebar click path, so the cells never disagree
/// with the drawn row.
#[derive(Debug, Clone)]
pub(crate) struct SidebarZone {
    pub(crate) hit: SidebarHit,
    pub(crate) x: u16,
    pub(crate) y: u16,
    pub(crate) w: u16,
    pub(crate) label: String,
    pub(crate) hint: String,
}

pub(crate) fn sidebar_zones(
    app: &App,
    snap: &hc::Snapshot,
    cfg: &config::Config,
    geo: &Geometry,
) -> Vec<SidebarZone> {
    let mut out = Vec::new();
    if !cfg.sidebar_visible || geo.sidebar.width == 0 {
        return out;
    }
    let bordered = cfg.border_style.border_type().is_some();
    let borders = outer_borders(geo.sidebar, geo.pane_area);
    let border_cells = if bordered {
        borders.contains(Borders::LEFT) as usize
            + borders.contains(Borders::RIGHT) as usize
    } else {
        0
    };
    let inner_x = geo.sidebar.x
        + if bordered && borders.contains(Borders::LEFT) {
            1
        } else {
            0
        }
        + cfg.padding.min(2);
    let height = sidebar_inner_height(geo, app);
    let all_rows = sidebar_rows(snap, app);
    let start = sidebar_window_start(&all_rows, app, height);
    // Same text width draw uses, scroll-hint shrink
    // included, so zones land on the drawn cells.
    let mut text_width = (geo.sidebar.width as usize)
        .saturating_sub(border_cells + 2 * cfg.padding.min(2) as usize);
    if sidebar_title_rows(app) == 0 && all_rows.len() > height && height > 0 {
        let hint_w = if start > 0 && start + height < all_rows.len() {
            2
        } else {
            1
        };
        text_width = text_width.saturating_sub(hint_w + 1);
    }
    let spaces = app.spaces(snap);
    let collapse =
        cfg.sidebar_idle_panes == config::SidebarIdlePanes::Collapse;
    for (pos, row) in all_rows[start..(start + height).min(all_rows.len())]
        .iter()
        .enumerate()
    {
        let y = geo.sidebar.y + sidebar_title_rows(app) + pos as u16;
        // (space idx, group idx, indent cells, name,
        // suffix, counts, expanded-in-place)
        let (si, gi, indent, name, suffix, counts, expanded) = match row {
            SidebarRow::Group(si, gi) => {
                let Some(sp) = spaces.get(*si) else { continue };
                let Some(group) = sp.groups.get(*gi) else {
                    continue;
                };
                let folded = app.is_group_folded(&sp.id, &group.key);
                let counts = bucket_counts(
                    app,
                    snap,
                    &sp.id,
                    Some(&group.key),
                );
                let suffix = if folded {
                    count_suffix(
                        group.terminals,
                        group.agents,
                        true,
                        cfg.icons,
                    )
                } else if collapse {
                    summary_suffix(&counts, cfg.icons)
                } else {
                    String::new()
                };
                let expanded = app.expanded_idle.contains(&(
                    sp.id.clone(),
                    Some(group.key.clone()),
                ));
                (
                    *si,
                    Some(*gi),
                    6usize,
                    group.label.clone(),
                    suffix,
                    (!folded && collapse).then_some(counts),
                    expanded,
                )
            }
            SidebarRow::Space(si) => {
                let Some(sp) = spaces.get(*si) else { continue };
                if !sp.groups.is_empty()
                    || sp.terminals == 0
                    || app.is_folded(&sp.id)
                    || !collapse
                {
                    continue;
                }
                let counts = bucket_counts(app, snap, &sp.id, None);
                // Bookmark/gone star rides after the
                // counts in draw; keep the same suffix
                // here so the zone cells match.
                let star = if sp.unavailable {
                    if cfg.icons == config::IconSet::Ascii {
                        " ?"
                    } else {
                        " \u{26a0}"
                    }
                } else if sp.bookmark {
                    if cfg.icons == config::IconSet::Ascii {
                        " *"
                    } else {
                        " \u{2605}"
                    }
                } else {
                    ""
                };
                let suffix =
                    format!("{}{star}", summary_suffix(&counts, cfg.icons));
                let expanded =
                    app.expanded_idle.contains(&(sp.id.clone(), None));
                (
                    *si,
                    None,
                    4usize,
                    sp.name.clone(),
                    suffix,
                    Some(counts),
                    expanded,
                )
            }
            _ => continue,
        };
        let budget = text_width.saturating_sub(indent);
        let (name_part, suffix_part) =
            fit_label_parts(&name, &suffix, budget);
        let name_w = display_width(&name_part);
        if let Some(gi) = gi {
            if name_w > 0 {
                let marker = match cfg.icons {
                    config::IconSet::Unicode => "\u{21b3}",
                    config::IconSet::Ascii => ">",
                };
                out.push(SidebarZone {
                    hit: SidebarHit::Group(si, gi),
                    x: inner_x + indent as u16,
                    y,
                    w: name_w as u16,
                    label: format!("stack worktree {name}"),
                    hint: format!("click stacks \u{b7} {marker} folds"),
                });
            }
        }
        if let Some(counts) = counts {
            if (counts.collapsed > 0 || expanded)
                && !suffix_part.is_empty()
            {
                let sx = indent + name_w;
                let w = display_width(&suffix_part)
                    .min(text_width.saturating_sub(sx));
                if w > 0 {
                    let (label, hint) = if expanded {
                        (
                            "hide plain panes".to_string(),
                            "click re-collapses".to_string(),
                        )
                    } else {
                        (
                            "show plain panes".to_string(),
                            format!(
                                "{} collapsed \u{b7} click",
                                counts.collapsed
                            ),
                        )
                    };
                    out.push(SidebarZone {
                        hit: SidebarHit::Counts(si, gi),
                        x: inner_x + sx as u16,
                        y,
                        w: w as u16,
                        label,
                        hint,
                    });
                }
            }
        }
    }
    out
}
