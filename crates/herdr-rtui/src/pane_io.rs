//! Pane I/O: demo terminals, visible-pane geometry,
//! attach mouse forwarding, output read polling,
//! colour parsing and resize drag.
//!
//! Principle: Honesty (primary), Layout (secondary).
//! Class: identity.
//! Boundary: pane output/attach forwarding and demo terminals; demo data is labelled demo and never upgrades a live claim.
//! Stock upstream: degrades honestly — polling read path where attach is unavailable.

use crate::{config, hc, App};
use crate::{Color, FocusPane, Geometry, PaneTree, float_rect, KeyModifiers, LayoutState, ModDock, MouseEventKind, ResizeDrag, ResizeKind, attach, clamp_dock_size, clamp_sidebar_width, merged_top_row, pane_geometry_strips, pane_inner_merged, shell_prompt, stack_layouts, strip_rows_len, zoomed_geometry_strips};
use std::time::Duration;

/// Demo-mode submit: echo the line into the terminal's simulated
/// output so interaction is visible without a live hc.
pub(crate) fn demo_echo(snap: &mut hc::Snapshot, selected: usize, line: &str) {
    if let Some(term) = snap.terminals.get_mut(selected) {
        term.output.push(format!("{}{line}", shell_prompt(&term.output).0));
        term.output
            .push("(demo: line not sent — no live hc)".into());
    }
}

/// Unique shell name for a new terminal (#78): shell2,
/// shell3, … skipping names/addresses already listed.
pub(crate) fn unique_terminal_name(snap: &hc::Snapshot) -> String {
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
pub(crate) fn demo_new_terminal(snap: &mut hc::Snapshot) -> usize {
    demo_new_terminal_in(snap, None, None, None, None)
}

/// Demo pane in a space instance (refs #459): same
/// labelled demo terminal, carrying the space identity
/// the live spawn would label, so demo prefix+n / c /
/// rename behave like live (never sent anywhere).
pub(crate) fn demo_new_terminal_in(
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
pub(crate) fn visible_panes(
    app: &App,
    snap: &hc::Snapshot,
    output: ratatui::layout::Rect,
    bordered: bool,
) -> Option<Vec<(usize, ratatui::layout::Rect)>> {
    if app.zoom == Some(FocusPane::Pane) {
        return None;
    }
    // Stack nodes (refs #351/#723): plain leaves plus
    // each stack's expanded pane are pane rects;
    // collapsed panes are title rows inside their stack
    // slot (drawn by draw(), clicked via
    // split_click_index), never resized to one row in
    // hc. selected_pane_inner claims exactly the
    // selected visible interior.
    let stacks = stack_layouts(app, snap, output, bordered);
    if !stacks.is_empty() {
        if app.space_stack.is_some()
            || matches!(app.split, Some(PaneTree::Stack(..)))
            || (app.stack
                && app.split.as_ref().is_some_and(|t| !t.has_stack()))
        {
            return Some(vec![stacks[0].expanded]);
        }
        let mut panes = pane_rects(app, snap, output, bordered)?;
        for stack in &stacks {
            // Replace the stack-active rect with the
            // title-inset expanded rect (and the selected
            // pane when it expands over a stale active).
            let pos = panes.iter().position(|(_, r)| {
                r.x == stack.node.x
                    && r.y == stack.node.y
                    && r.width == stack.node.width
                    && r.height == stack.node.height
            })?;
            panes[pos] = stack.expanded;
        }
        return Some(panes);
    }
    // Floating pane (refs #667): siblings render from
    // the pruned tree and fill the float's slot; the
    // float itself is appended last so it paints (and
    // click-tests) above the tiled area. Selection
    // outside the tree keeps the selected-alone
    // fallback (float hidden until selection returns).
    if let (Some(float), Some(tree)) = (&app.float, &app.split) {
        let selected = snap.terminals.get(app.selected)?;
        if tree.contains(&selected.address) && tree.contains(&float.address) {
            if let Some(pruned) = tree.without(&float.address) {
                let mut out: Vec<(usize, ratatui::layout::Rect)> = Vec::new();
                let mut ok = true;
                for (address, rect) in pruned.rects(output, bordered) {
                    match snap.terminals.iter().position(|t| t.address == address) {
                        Some(idx) if rect.width >= 3 && rect.height >= 3 => {
                            out.push((idx, rect))
                        }
                        _ => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    if let Some(idx) = snap
                        .terminals
                        .iter()
                        .position(|t| t.address == float.address)
                    {
                        out.push((idx, float_rect(output, float)));
                        return Some(out);
                    }
                }
            }
        }
    }
    pane_rects(app, snap, output, bordered)
}

/// Tree pane rects ignoring zoom (spatial focus switches
/// the zoomed pane in place, so it needs the conceptual
/// layout). None when there is no tree, a leaf no longer
/// resolves, selection is outside the tree, or a pane
/// rect would be smaller than a bordered 3x3.
pub(crate) fn pane_rects(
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
    // Root all-stack has one visible pane; partial /
    // multi / split have 2+. Selected collapsed in a
    // stack still resolves via its stack's active rect
    // slot — visible_panes swaps in the expanded rect.
    (!out.is_empty()).then_some(out)
}



/// Bounded attach-retry backoff (refs #464): a dead attach
/// (hc restart, dropped stream) must not leave the selected
/// pane in polling+draft forever with a stale hc size claim
/// — typing then goes terminal.send (no viewer touch) and
/// layout resizes are never sent, so a sidebar-hidden
/// full-width claim survives showing the sidebar. Retry
/// while selected, capped so a refused attach is no storm.
pub(crate) fn attach_backoff(attempts: u32) -> Duration {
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
pub(crate) fn selected_pane_inner(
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
pub(crate) fn attach_mouse_bytes(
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
pub(crate) fn attach_mouse_forward(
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
pub(crate) fn refresh_split_output(snap: &mut hc::Snapshot, app: &App) {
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
pub(crate) fn has_last_good(output: &[String]) -> bool {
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
pub(crate) fn apply_read_result(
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
pub(crate) fn read_poll_delay(failures: u32) -> Duration {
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
pub(crate) fn collect_pty_pane_terminals(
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
pub(crate) fn read_poll_want(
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
pub(crate) fn refresh_output(snap: &mut hc::Snapshot, selected: usize) -> bool {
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
pub(crate) fn events_label<'a>(snap: &hc::Snapshot, feed_state: Option<&'a str>) -> &'a str {
    if !snap.live {
        "events: demo"
    } else {
        feed_state.unwrap_or("events: connecting…")
    }
}


pub(crate) fn color(hex: &str) -> Color {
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
pub(crate) fn selection_bounds(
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
        let bordered = cfg.border_style.border_type().is_some();
        for stack in stack_layouts(app, snap, output, bordered) {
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
pub(crate) fn cross_pane_interiors(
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
pub(crate) fn apply_resize_drag(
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
