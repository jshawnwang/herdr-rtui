//! Draw surfaces: chrome stamping, hover tooltip,
//! sharing dialog, guest, name picker, trust prompt,
//! menu panels, status-line/help/which-key/debug and
//! the main `draw()`.
//!
//! Principle: UI (primary), Agent communication (secondary).
//! Class: identity.
//! Boundary: rendering surfaces only — space is expensive, one place one job; domain state is owned by its module, not by draw.
//! Stock upstream: works — character-cell rendering, honest cell approximations.

use crate::{config, hc, App, Frame};
use crate::draw_config_panel;
use crate::{AskKind, BadgeDoor, Hitbox, List, Margin, ModDock, PaneStyle, Selection, SelectionWrap, SidebarHit, SidebarRow, agent_color_hex, agent_colors, agent_identity_style, ask_is_agent, attach, badge_kind, badge_layout, bucket_counts, badge_style, chrome_compact, cm_active, cm_indicator, cm_state, cm_style, current_space_color, door_layout, draw_ask_line, draw_input_row, draw_picker, draw_tab_bar, group_row_line, handover_writer_label, highlight_selection, input_row_y, machine_row_line, merged_suffix_text, merged_top_row, mod_short_name, overlay, pane_at, pane_geometry_strips, pane_icon_span, pane_short_id, pin_label, pinned_layout, pinned_warning, pulse_style, reach_pill, ripple_step, shell_prompt, sidebar_inner_height, sidebar_rows, sidebar_status_line, sidebar_title_rows, sidebar_window_start, space_row_line_rename, stack_active, stack_layouts, tab_stack_state, StackState, status_chrome_reserve, status_kind, status_span, status_symbol, status_word, strip_lines_mod, terminal_git, terminal_row_text, visible_panes, windowed_sidebar_rows, zoomed_geometry_strips};
use crate::{FocusPane, HelpSection, InputMode, ModWatcher, Path, PathBuf, VERSION, agent_marker, char_width, chord_label, mod_graphics, pane_title_name, prefix_label, prefix_short_label, selected_pane_inner, space_color_hex, space_color_hex_id, terminal_machine_id};
use crate::{Block, Borders, ChromeKind, ChromeTarget, Clear, Color, Duration, HOVER_GRACE_MS, HoverPhase, LayoutState, Line, Modifier, Paragraph, RenameTarget, Span, StatusKind, Style, badge_display, blend_color, chrome_glyph, chrome_halo, chrome_hover_glyph, chrome_targets, chrome_vivid, color, dir_badge_text, display_width, ellipsize, fg_on, hover_phase, menu_items, menu_rect, menu_window_start, context_items, context_rect, context_title, tab_number, pinned_button_text, project_badge_text, project_mods_here, sharing, status_style};

/// Paint a halo/ring background on blank or border-line
/// cells only (refs #486): glyphs/title/neighbour icons
/// are never repainted, nothing shifts.
pub(crate) fn paint_halo_cell(
    f: &mut Frame,
    x: u16,
    y: u16,
    halo: Color,
) {
    let area = f.area();
    if x < area.x || x >= area.x + area.width
        || y < area.y || y >= area.y + area.height
    {
        return;
    }
    let cell = &mut f.buffer_mut()[(x, y)];
    if matches!(
        cell.symbol(),
        " " | "\u{2500}" | "\u{2502}"
            | "\u{256d}" | "\u{256e}"
            | "\u{2570}" | "\u{256f}"
            | "\u{252c}" | "\u{2534}"
            | "\u{251c}" | "\u{2524}"
            | "\u{253c}"
    ) {
        cell.set_bg(halo);
    }
}

/// Stamp chrome symbols into the frame buffer (refs
/// #301, X-style hover #486): dim at rest so hover reads,
/// hover = vivid colour (close x red on hover only) +
/// halo into padding cells + heavier glyph, press
/// brighter than hover, disabled dim. Called after
/// border-junction merging for pane headers so the merge
/// cannot rewrite the glyphs.
pub(crate) fn stamp_chrome(
    f: &mut Frame,
    targets: &[ChromeTarget],
    app: &App,
    cfg: &config::Config,
    bg: Color,
) {
    let accent = color(&cfg.palette.accent);
    let area = f.area();
    for t in targets {
        if t.glyph.is_empty() {
            continue;
        }
        let hover = app.hover_chrome == Some(t.kind);
        let pressed = app.pressed_chrome == Some(t.kind);
        let vivid = chrome_vivid(t.kind, cfg);
        let (style, glyph) = if !t.enabled {
            (
                Style::default()
                    .fg(color(&cfg.palette.dim))
                    .bg(if hover {
                        color(&cfg.palette.selection)
                    } else {
                        bg
                    }),
                t.glyph.clone(),
            )
        } else if pressed {
            (
                Style::default()
                    .fg(fg_on(vivid))
                    .bg(vivid)
                    .add_modifier(Modifier::BOLD),
                chrome_hover_glyph(t.kind, cfg, &t.glyph),
            )
        } else if hover {
            // A+C stages: touch = vivid+halo with the
            // rest glyph, lift = heavier glyph + ring.
            let lifted = hover_phase(
                app,
                t.kind,
                cfg,
                std::time::Instant::now(),
            ) == HoverPhase::Lift;
            (
                Style::default()
                    .fg(vivid)
                    .bg(chrome_halo(t.kind, cfg))
                    .add_modifier(Modifier::BOLD),
                if lifted {
                    chrome_hover_glyph(t.kind, cfg, &t.glyph)
                } else {
                    t.glyph.clone()
                },
            )
        } else {
            // Rest dim (refs #486): accent pulled toward
            // dim, no bold, so the hover change reads.
            (
                Style::default()
                    .fg(blend_color(
                        accent,
                        color(&cfg.palette.dim),
                        0.45,
                    ))
                    .bg(bg),
                t.glyph.clone(),
            )
        };
        if t.x >= area.x + area.width || t.y >= area.y + area.height {
            continue;
        }
        // Halo into existing padding cells beside a
        // hovered/pressed icon (refs #486): only blank
        // or border-line cells take it. Lift/press adds
        // the ring rows above/below (A+C), lighter tint.
        if t.enabled && (hover || pressed) {
            let halo = if pressed {
                vivid
            } else {
                chrome_halo(t.kind, cfg)
            };
            for hx in [t.x.checked_sub(1), Some(t.x + t.w)] {
                if let Some(hx) = hx {
                    paint_halo_cell(f, hx, t.y, halo);
                }
            }
            let lifted = pressed
                || hover_phase(
                    app,
                    t.kind,
                    cfg,
                    std::time::Instant::now(),
                ) == HoverPhase::Lift;
            if lifted {
                let ring = blend_color(
                    color(&cfg.palette.selection),
                    vivid,
                    0.85,
                );
                for ry in [t.y.checked_sub(1), Some(t.y + 1)] {
                    if let Some(ry) = ry {
                        let x0 = t.x.saturating_sub(1);
                        for rx in x0..=t.x + t.w {
                            paint_halo_cell(f, rx, ry, ring);
                        }
                    }
                }
            }
        }
        // Width-aware: the mod badge glyph can be up to 4
        // cells incl. double-width CJK/emoji (#355).
        f.buffer_mut()
            .set_stringn(t.x, t.y, &glyph, t.w as usize, style);
    }
}

/// Hover dwell before the x3 tooltip (refs #486): long
/// enough that sweeping across icons never flickers it,
/// short enough to feel like X. The status-bar hint is
/// the one hint source until the tooltip appears, then
/// the tooltip replaces it (never both at once).
pub(crate) const HOVER_TOOLTIP_DELAY_MS: u64 = 350;

/// The chrome target whose x3 tooltip is due now, if any
/// (refs #486): same icon hovered past the delay, not
/// pressed, no menu/help/picker/debug/modal over it.
/// click_bar=off / compact honesty comes from
/// chrome_targets itself (no target, no tooltip).
pub(crate) fn hover_tooltip_target(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    now: std::time::Instant,
    modal_open: bool,
) -> Option<ChromeTarget> {
    if modal_open
        || app.menu.is_some()
        || app.context_menu.is_some()
        || app.help.is_some()
        || app.config_panel.is_some()
        || app.picker.is_some()
        || app.debug.open
        || app.pressed_chrome.is_some()
    {
        return None;
    }
    // Grace ran out: no tooltip even before the loop
    // turn that clears the hover state.
    if app.hover_left_at.is_some_and(|left| {
        now.duration_since(left)
            >= Duration::from_millis(HOVER_GRACE_MS)
    }) {
        return None;
    }
    let kind = app.hover_chrome?;
    let (since_kind, since) = app.hover_since?;
    if since_kind != kind
        || now.duration_since(since)
            < Duration::from_millis(HOVER_TOOLTIP_DELAY_MS)
    {
        return None;
    }
    chrome_targets(frame, cfg, app, snap, layout)
        .into_iter()
        .find(|t| t.kind == kind)
}

/// Tooltip box geometry (refs #486): 3 icon rows + label
/// row inside a border, below the icon when it fits,
/// above near the bottom edge (status bar), centred on
/// the icon and clamped inside the frame (right-edge
/// close x included). Overlay only; layout never shifts.
pub(crate) fn hover_tooltip_rect(
    frame: ratatui::layout::Rect,
    target: &ChromeTarget,
    text: &str,
) -> Option<ratatui::layout::Rect> {
    if frame.width < 16 || frame.height < 8 {
        return None;
    }
    let width = ((display_width(text) + 4) as u16)
        .clamp(14, frame.width);
    let height = 6u16;
    let cx = target.x + target.w / 2;
    let x = cx
        .saturating_sub(width / 2)
        .clamp(frame.x, frame.x + frame.width - width);
    let below = target.y + 1;
    let y = if below + height <= frame.y + frame.height {
        below
    } else {
        target.y.saturating_sub(height)
    }
    .clamp(frame.y, frame.y + frame.height - height);
    Some(ratatui::layout::Rect {
        x,
        y,
        width,
        height,
    })
}

pub(crate) fn hover_tooltip_text(target: &ChromeTarget) -> String {
    // Tooltip text only (refs #486): a trailing
    // parenthetical in the hint (`^B x (terminal keeps
    // running)`) duplicates what the status hint / menu
    // already say where it fits, and it made the box
    // ~2x wider than the label needs. The hint itself
    // is unchanged, so the status bar still shows the
    // long form until the tooltip takes over. Honest
    // disabled reasons carry no parenthetical and stay.
    let hint = match target.hint.rsplit_once(" (") {
        Some((head, tail)) if tail.ends_with(')') => head,
        _ => &target.hint,
    };
    if hint.is_empty() {
        target.label.clone()
    } else {
        format!("{} \u{b7} {}", target.label, hint)
    }
}

/// The icon whose shown tooltip box covers (x, y), if
/// any (refs #486): the box is hoverable, bridging
/// icon -> box so drifting down onto it keeps the
/// tooltip. Only while the tooltip is actually due
/// (dwell passed, grace not run out, no modal/menu/
/// help/picker/debug/press suppressing it) — before
/// that there is no box to hover or click through.
pub(crate) fn hover_tooltip_box_at(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    x: u16,
    y: u16,
    now: std::time::Instant,
    modal_open: bool,
) -> Option<ChromeKind> {
    let target = hover_tooltip_target(
        frame, cfg, app, snap, layout, now, modal_open,
    )?;
    let text = hover_tooltip_text(&target);
    let rect = hover_tooltip_rect(frame, &target, &text)?;
    (x >= rect.x
        && x < rect.x + rect.width
        && y >= rect.y
        && y < rect.y + rect.height)
        .then_some(target.kind)
}

/// Icon shown in the tooltip when the target glyph is
/// empty (pin tab / CM) or dynamic (badge / pane-id).
pub(crate) fn hover_tooltip_glyph(
    target: &ChromeTarget,
    cfg: &config::Config,
) -> String {
    if !target.glyph.trim().is_empty() {
        return chrome_hover_glyph(
            target.kind,
            cfg,
            target.glyph.trim(),
        );
    }
    match target.kind {
        ChromeKind::FlagTab(_) => {
            if cfg.icons == config::IconSet::Ascii {
                "*".into()
            } else {
                "\u{2691}".into()
            }
        }
        ChromeKind::PinTab(_) => {
            if cfg.icons == config::IconSet::Ascii {
                "#".into()
            } else {
                "\u{25a4}".into()
            }
        }
        ChromeKind::TabOverflow => "+".into(),
        ChromeKind::SidebarGroup(..) => {
            if cfg.icons == config::IconSet::Ascii {
                "S".into()
            } else {
                "\u{25a4}".into()
            }
        }
        ChromeKind::SidebarCounts(..) => {
            if cfg.icons == config::IconSet::Ascii {
                "o".into()
            } else {
                "\u{25cb}".into()
            }
        }
        ChromeKind::Cm => "CM".into(),
        _ => "\u{25c6}".into(),
    }
}

/// Stable icon name for the graphics tooltip (refs #486).
pub(crate) fn hover_tooltip_icon_name(kind: ChromeKind) -> &'static str {
    match kind {
        ChromeKind::CloseTab(_)
        | ChromeKind::ClosePane(_)
        | ChromeKind::CloseUnavailable(_)
        | ChromeKind::CloseMod => "close",
        ChromeKind::NewTab
        | ChromeKind::NewStackPane(_)
        | ChromeKind::NewSpace => "plus",
        ChromeKind::SplitBeside(_) => "split-beside",
        ChromeKind::SplitBelow(_) => "split-below",
        ChromeKind::ZoomPane(_) => "zoom",
        ChromeKind::StackPane(_) | ChromeKind::SidebarGroup(..) => "stack",
        ChromeKind::PinPane(_) | ChromeKind::PinTab(_)
        | ChromeKind::FlagTab(_) => "pin",
        ChromeKind::ToggleSidebar => "sidebar",
        ChromeKind::ModPicker | ChromeKind::DirMod(_) | ChromeKind::ProjectMod(_) => "mod-picker",
        ChromeKind::Menu | ChromeKind::TabOverflow => "menu",
        ChromeKind::Help => "help",
        ChromeKind::Refresh => "refresh",
        ChromeKind::CopyPaneId(_) => "copy-id",
        ChromeKind::RenameSpace => "rename",
        ChromeKind::BookmarkSpace => "bookmark",
        _ => "dot",
    }
}

/// Simple stroke SVG per chrome icon (refs #486), drawn
/// by the existing resvg path (#465) and uploaded as a
/// kitty virtual placement (#456) at 3x3 cells where the
/// terminal supports it. Alpha is the mask; the vivid
/// colour tints it. No text (resvg has no font scan).
pub(crate) fn hover_tooltip_svg(name: &str) -> String {
    let body = match name {
        "close" => "<path d='M12 12 L36 36 M36 12 L12 36'/>",
        "plus" => "<path d='M24 10 V38 M10 24 H38'/>",
        "split-beside" => {
            "<rect x='8' y='10' width='32' height='28'/><path d='M24 10 V38'/>"
        }
        "split-below" => {
            "<rect x='8' y='10' width='32' height='28'/><path d='M8 24 H40'/>"
        }
        "zoom" => {
            "<path d='M28 8 H40 V20 M40 8 L26 22 M20 40 H8 V28 M8 40 L22 26'/>"
        }
        "stack" => {
            "<rect x='8' y='8' width='32' height='10'/><rect x='8' y='22' width='32' height='18'/>"
        }
        "pin" => {
            "<path d='M14 6 V42'/><path d='M14 8 H36 L28 16 L36 24 H14 Z' fill='#000'/>"
        }
        "sidebar" => {
            "<rect x='8' y='10' width='32' height='28'/><path d='M20 10 V38'/>"
        }
        "mod-picker" => "<path d='M24 8 L40 24 L24 40 L8 24 Z'/>",
        "menu" => "<path d='M10 15 H38 M10 24 H38 M10 33 H38'/>",
        "help" => {
            "<circle cx='24' cy='24' r='17'/><path d='M18 18 a6 6 0 1 1 8 6 c-1 1-2 2-2 4'/><circle cx='24' cy='35' r='1' fill='#000'/>"
        }
        "refresh" => {
            "<path d='M38 24 a14 14 0 1 1-4-10'/><path d='M38 6 V16 H28'/>"
        }
        "copy-id" => {
            "<rect x='14' y='14' width='26' height='26'/><path d='M34 14 V8 H8 V34 H14'/>"
        }
        "rename" => "<path d='M10 38 L12 30 L32 10 L38 16 L18 36 Z'/>",
        _ => "<circle cx='24' cy='24' r='9' fill='#000'/>",
    };
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 48 48' \
         fill='none' stroke='#000' stroke-width='6' \
         stroke-linecap='round'>{body}</svg>"
    )
}

/// Draw the x3 hover tooltip (refs #486): floating box
/// adjacent to the icon, big icon (~3 rows) over
/// `label \u{b7} shortcut`. Real x3 pixels only when
/// `image_id` is Some (kitty placeholder cells uploaded
/// by mod_graphics, #465/#456 paths); otherwise the
/// honest fallback: heavier glyph + halo in the same
/// box, never claimed as x3. Overlay only, never
/// steals typing; the box itself is hoverable and
/// swallows clicks (refs #486, hover_tooltip_box_at)
/// so nothing clicks through it to the pane/program.
pub(crate) fn draw_hover_tooltip(
    f: &mut Frame,
    cfg: &config::Config,
    target: &ChromeTarget,
    image_id: Option<u32>,
) {
    let text = hover_tooltip_text(target);
    let Some(rect) = hover_tooltip_rect(f.area(), target, &text)
    else {
        return;
    };
    let chrome = color(&cfg.palette.chrome);
    let vivid = if target.enabled {
        chrome_vivid(target.kind, cfg)
    } else {
        color(&cfg.palette.dim)
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(vivid))
        .style(Style::default().bg(chrome));
    f.render_widget(ratatui::widgets::Clear, rect);
    f.render_widget(block, rect);
    // Icon area: 3x3 cells centred in the box.
    let ix = rect.x + rect.width.saturating_sub(3) / 2;
    let iy = rect.y + 1;
    if let Some(id) = image_id.filter(|_| target.enabled) {
        let fg = Color::Rgb(
            (id >> 16) as u8,
            (id >> 8) as u8,
            id as u8,
        );
        let buf = f.buffer_mut();
        for row in 0..3u16 {
            for col in 0..3u16 {
                let cell = &mut buf[(ix + col, iy + row)];
                let mut sym = String::from("\u{10eeee}");
                sym.push(ratatui_shell::DIACRITICS[row as usize]);
                sym.push(ratatui_shell::DIACRITICS[col as usize]);
                cell.set_symbol(&sym);
                cell.set_fg(fg);
                cell.set_bg(chrome);
            }
        }
    } else {
        // Fallback: halo block + heavier glyph centred.
        let halo = if target.enabled {
            chrome_halo(target.kind, cfg)
        } else {
            color(&cfg.palette.selection)
        };
        for row in 0..3u16 {
            for col in 0..3u16 {
                let cell =
                    &mut f.buffer_mut()[(ix + col, iy + row)];
                cell.set_symbol(" ");
                cell.set_bg(halo);
            }
        }
        let glyph = ellipsize(&hover_tooltip_glyph(target, cfg), 3);
        let gw = display_width(&glyph) as u16;
        let gx = rect.x + rect.width.saturating_sub(gw) / 2;
        f.buffer_mut().set_stringn(
            gx,
            iy + 1,
            &glyph,
            3,
            Style::default()
                .fg(vivid)
                .bg(halo)
                .add_modifier(Modifier::BOLD),
        );
    }
    // Label row under the icon, ellipsized to the box.
    let inner_w = rect.width.saturating_sub(4) as usize;
    let label = ellipsize(&text, inner_w);
    let lw = display_width(&label) as u16;
    let lx = rect.x + rect.width.saturating_sub(lw) / 2;
    f.buffer_mut().set_stringn(
        lx,
        rect.y + 4,
        &label,
        inner_w,
        Style::default()
            .fg(color(&cfg.palette.foreground))
            .bg(chrome),
    );
}

/// Sharing (refs #472): poll host shares + presence, guest
/// pane text. Called each loop tick; internally cadenced.
/// Returns true when
/// what the UI shows changed, so the host redraws
/// (refs #564: an unchanged poll must not dirty a frame).
pub(crate) fn sharing_poll(app: &mut App, snap: &hc::Snapshot) -> bool {
    let mut changed = false;
    if let Some(guest) = &mut app.sharing.guest {
        guest.poll(false);
        changed = true;
    }
    // Host pointer publish (opt-in, refs #472): latest
    // mouse position, coalesced; core clamps to the grid.
    if snap.live
        && app.sharing.host_pointer
        && !app.sharing.no_sharing
        && app.sharing.guest.is_none()
        && app.sharing.host_pointer_due()
    {
        if let (Some((x, y)), Some(share)) =
            (app.pointer, app.sharing.shares.first().cloned())
        {
            let _ = sharing_rpc(
                snap,
                "share.pointer",
                serde_json::json!({"share": share.id, "kind": "move", "x": x, "y": y}),
            );
        }
    }
    changed
}

/// Sharing poll fetch (refs #566 reopen): share.list +
/// events.subscribe at 800 ms deadlines each ran on the
/// UI thread every 2 s — a busy core froze switching
/// ~1 s. Fetch off-thread, apply on the UI thread.
pub(crate) fn sharing_fetch(
    socket: &std::path::PathBuf,
) -> (
    Option<bool>,
    Option<Vec<sharing::ShareInfo>>,
    Option<Vec<sharing::Presence>>,
) {
    let mut no_sharing = None;
    let mut shares = None;
    match hc::rpc_call(socket, "share.list", serde_json::json!({}), 800) {
        Ok(result) => {
            no_sharing = Some(false);
            if let Some(list) =
                result.get("shares").and_then(serde_json::Value::as_array)
            {
                shares = Some(
                    list.iter()
                        .filter_map(sharing::ShareInfo::from_json)
                        .collect(),
                );
            }
        }
        Err(e) => {
            if sharing::map_share_error("share.list", e)
                == sharing::NO_SHARING_MSG
            {
                no_sharing = Some(true);
                shares = Some(Vec::new());
            }
        }
    }
    let mut presence = None;
    if let Ok(sub) =
        hc::rpc_call(socket, "events.subscribe", serde_json::json!({}), 800)
    {
        if let Some(list) =
            sub.get("presence").and_then(serde_json::Value::as_array)
        {
            presence = Some(
                list.iter()
                    .filter_map(sharing::Presence::from_json)
                    .collect(),
            );
        }
    }
    (no_sharing, shares, presence)
}

pub(crate) fn sharing_rpc(
    snap: &hc::Snapshot,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let socket = snap
        .socket
        .clone()
        .ok_or("sharing needs live hc — demo has no share endpoint")?;
    hc::rpc_call(&socket, method, params, 3000)
        .map_err(|e| sharing::map_share_error(method, e))
}

/// Preflight (refs #483): `hello` features must advertise
/// `share` before create/revoke/extend; an old/official hc
/// gets the honest migrate message, never unknown method.
pub(crate) fn sharing_rpc_checked(
    snap: &hc::Snapshot,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let socket = snap
        .socket
        .clone()
        .ok_or("sharing needs live hc \u{2014} demo has no share endpoint")?;
    match hc::rpc_call(&socket, "hello", serde_json::json!({}), 3000) {
        Ok(hello) => {
            if let Some(e) = sharing::preflight_error(&hello) {
                return Err(e);
            }
        }
        Err(e) => {
            // Old hc may not know hello either; that is the
            // same migrate case. Other errors fall through
            // to the real call for its honest error.
            let mapped = sharing::map_share_error("share.create", e);
            if mapped == sharing::NO_SHARING_MSG {
                return Err(mapped);
            }
        }
    }
    sharing_rpc(snap, method, params)
}

/// Create the share from the dialog; on success the dialog
/// becomes the one-time invite + QR view.
pub(crate) fn sharing_create(app: &mut App, snap: &hc::Snapshot) -> String {
    let Some(sharing::Dialog::Create {
        terminal,
        mode,
        ttl_secs,
        route,
        label,
        ..
    }) = app.sharing.dialog.clone()
    else {
        return "share: no dialog".into();
    };
    if hc::is_pending_address(&terminal) {
        return "share: shell still starting \u{2014} share it once it is ready".into();
    }
    // Tailnet route needs the system provider up before
    // creating anything (refs #600 slice 3): honest
    // refusal, never a LAN invite dressed as tailnet.
    let tailnet_ip = if route == sharing::Route::Tailnet {
        match sharing::tailnet_addr() {
            Some(ip) => Some(ip),
            None => {
                let e = "tailnet route: no 100.x address — system Tailscale app/tailscaled not up or not joined on this machine; start it, or pick LAN/local".to_string();
                if let Some(sharing::Dialog::Create { error, .. }) = &mut app.sharing.dialog {
                    *error = Some(e.clone());
                }
                return format!("share failed: {e}");
            }
        }
    } else {
        None
    };
    let params = serde_json::json!({
        "terminal": terminal, "mode": mode, "ttl_seconds": ttl_secs,
        "label": label, "lan": route.network(),
    });
    match sharing_rpc_checked(snap, "share.create", params) {
        Ok(result) => {
            let share = result.get("share").and_then(sharing::ShareInfo::from_json);
            let token = result
                .get("token")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string();
            let invite = result
                .get("invite")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    share.as_ref().map(|s| {
                        sharing::local_invite(&s.id, &s.endpoint, &token)
                    })
                })
                .unwrap_or_default();
            let invite = match tailnet_ip {
                Some(ip) => sharing::rewrite_invite_host(&invite, ip).unwrap_or(invite),
                None => invite,
            };
            let summary = share
                .as_ref()
                .map(|s| {
                    format!(
                        "sharing {} · {} · {}",
                        s.terminal,
                        s.mode,
                        sharing::fmt_remaining(s.remaining_ms)
                    )
                })
                .unwrap_or_else(|| "sharing".into());
            app.sharing.dialog = Some(sharing::Dialog::Created {
                qr: sharing::qr_lines(&invite),
                invite,
                summary: summary.clone(),
                scroll: 0,
            });
            app.sharing.mark_poll();
            summary
        }
        Err(e) => {
            if let Some(sharing::Dialog::Create { error, .. }) = &mut app.sharing.dialog {
                *error = Some(e.clone());
            }
            format!("share failed: {e}")
        }
    }
}

pub(crate) fn sharing_dialog_rect(
    frame: ratatui::layout::Rect,
    rows: usize,
    widest: usize,
) -> ratatui::layout::Rect {
    let width = ((widest + 4) as u16)
        .min(frame.width.saturating_sub(2))
        .max(20.min(frame.width));
    let height = ((rows + 2) as u16)
        .min(frame.height.saturating_sub(2))
        .max(3);
    ratatui::layout::Rect {
        x: frame.x + frame.width.saturating_sub(width) / 2,
        y: frame.y + frame.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

/// Share dialog overlay (refs #472): centred, compact,
/// ellipsized whole at 60 cols, no outer-screen borders
/// beyond the dialog's own frame.
/// Dialog rect + rows for a frame (refs #480): the
/// created dialog takes the width it needs (QR + wrapped
/// invite link side by side), capped by the frame; other
/// dialogs stay compact around their widest row.
pub(crate) fn sharing_dialog_layout(
    frame: ratatui::layout::Rect,
    dialog: &sharing::Dialog,
    state: &sharing::State,
) -> (ratatui::layout::Rect, Vec<String>) {
    let width = match dialog {
        sharing::Dialog::Created { .. } => frame.width.saturating_sub(2).min(100),
        _ => {
            let rows = dialog.rows(state);
            let widest = rows.iter().map(|r| display_width(r)).max().unwrap_or(20);
            ((widest + 4) as u16)
                .min(frame.width.saturating_sub(2))
                .max(20.min(frame.width))
        }
    };
    let rows = dialog.rows_w(state, width.saturating_sub(2) as usize);
    let rect = sharing_dialog_rect(frame, rows.len(), width.saturating_sub(4) as usize);
    (rect, rows)
}

pub(crate) fn draw_sharing_dialog(f: &mut Frame, cfg: &config::Config, app: &App) {
    let Some(dialog) = &app.sharing.dialog else { return };
    let (rect, rows) = sharing_dialog_layout(f.area(), dialog, &app.sharing);
    if rect.width < 12 || rect.height < 3 {
        return;
    }
    let accent = color(&cfg.palette.accent);
    let field = match dialog {
        sharing::Dialog::Create { field, .. } => Some(*field),
        sharing::Dialog::List { sel, .. } => Some(sel + 1),
        _ => None,
    };
    let scroll = match dialog {
        sharing::Dialog::Created { scroll, .. } => (*scroll)
            .min(rows.len().saturating_sub(rect.height.saturating_sub(2) as usize)),
        _ => 0,
    };
    let lines: Vec<Line> = rows
        .iter()
        .skip(scroll)
        .take(rect.height.saturating_sub(2) as usize)
        .enumerate()
        .map(|(i, row)| {
            let style = if field == Some(i + scroll) {
                Style::default()
                    .fg(accent)
                    .bg(color(&cfg.palette.selection))
                    .add_modifier(Modifier::BOLD)
            } else if row.starts_with('!') {
                status_style(StatusKind::Error, cfg)
            } else {
                Style::default().fg(color(&cfg.palette.foreground))
            };
            Line::from(Span::styled(
                ellipsize(row, rect.width.saturating_sub(2) as usize),
                style,
            ))
        })
        .collect();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .style(Style::default().bg(color(&cfg.palette.background)))
        .title(" share ");
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// Guest view (refs #472): banner + letterboxed host grid +
/// presence, over the output area. Typing goes nowhere —
/// the banner says so; Esc leaves.
pub(crate) fn draw_guest(f: &mut Frame, cfg: &config::Config, app: &App, area: ratatui::layout::Rect) {
    let Some(guest) = &app.sharing.guest else { return };
    if area.width < 10 || area.height < 3 {
        return;
    }
    let ascii = cfg.icons == config::IconSet::Ascii;
    let bg = Style::default().bg(color(&cfg.palette.background));
    f.render_widget(Clear, area);
    let banner = match &guest.error {
        Some(e) => format!("share ended: {e} · Esc leave"),
        None => guest.banner(ascii),
    };
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            ellipsize(&banner, area.width as usize),
            Style::default()
                .fg(color(&cfg.palette.accent))
                .bg(color(&cfg.palette.selection))
                .add_modifier(Modifier::BOLD),
        )))
        .style(bg),
        ratatui::layout::Rect { height: 1, ..area },
    );
    let body = ratatui::layout::Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    let grid = sharing::letterbox(body, guest.cols, guest.rows);
    let lines: Vec<Line> = guest
        .lines
        .iter()
        .take(grid.height as usize)
        .map(|l| Line::from(ellipsize(l, grid.width as usize)))
        .collect();
    f.render_widget(Paragraph::new(lines).style(bg), grid);
    stamp_presence(f, &guest.presence, grid);
}

/// Coloured cursor + label / ping / highlight cells.
pub(crate) fn stamp_presence(
    f: &mut Frame,
    presence: &[sharing::Presence],
    grid: ratatui::layout::Rect,
) {
    for p in presence.iter().filter(|p| p.fresh()) {
        let style = Style::default()
            .fg(ratatui::style::Color::Black)
            .bg(sharing::presence_color(&p.color))
            .add_modifier(Modifier::BOLD);
        if p.kind == "highlight" {
            if let (Some(x2), Some(y2)) = (p.x2, p.y2) {
                for y in p.y.min(y2)..=p.y.max(y2) {
                    for x in p.x.min(x2)..=p.x.max(x2) {
                        stamp_cell(f, grid, x, y, " ", style);
                    }
                }
            }
        }
        let glyph = if p.kind == "ping" { "◎" } else { "▸" };
        stamp_cell(f, grid, p.x, p.y, glyph, style);
        // Label right of cursor, clipped to the grid.
        let label: String = p.label.chars().take(8).collect();
        for (i, ch) in label.chars().enumerate() {
            stamp_cell(f, grid, p.x + 1 + i as u16, p.y, &ch.to_string(), style);
        }
    }
}

pub(crate) fn stamp_cell(
    f: &mut Frame,
    grid: ratatui::layout::Rect,
    x: u16,
    y: u16,
    glyph: &str,
    style: Style,
) {
    if x < grid.width && y < grid.height {
        f.buffer_mut().set_stringn(grid.x + x, grid.y + y, glyph, 1, style);
    }
}



/// Name picker overlay (refs #497): space / pane / tab
/// rows with current names; Enter starts inline rename
/// of that label only. Also hosts the tab rename editor
/// line (tab has no sidebar row to edit in place) and
/// the flag-layout name prompt (refs #631).
pub(crate) fn draw_name_picker(
    f: &mut Frame,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
) {
    let tab_edit = app.space_rename.as_ref().filter(|r| {
        matches!(
            r.target,
            RenameTarget::Tab(_) | RenameTarget::FlagLayout
        )
    });
    if app.name_picker.is_none() && tab_edit.is_none() {
        return;
    }
    let accent = color(&cfg.palette.accent);
    let sel_style = Style::default()
        .fg(accent)
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let normal = Style::default().fg(color(&cfg.palette.foreground));
    let lines: Vec<Line> = if let Some(r) = tab_edit {
        let before: String = r.text.chars().take(r.cursor).collect();
        let after: String = r.text.chars().skip(r.cursor).collect();
        if r.target == RenameTarget::FlagLayout {
            // Suggestion pre-selected: typing replaces it.
            let shown = if r.selected_all {
                format!("[{}]", r.text)
            } else {
                format!("{before}\u{2588}{after}")
            };
            vec![
                Line::from(Span::styled(
                    format!(" name: {shown}"),
                    normal.add_modifier(Modifier::UNDERLINED),
                )),
                Line::from(Span::styled(
                    " Enter flags \u{b7} Esc cancels \u{b7} empty flags nothing",
                    Style::default().fg(color(&cfg.palette.dim)),
                )),
            ]
        } else {
            vec![Line::from(Span::styled(
                format!(" tab name: {before}\u{2588}{after}"),
                normal.add_modifier(Modifier::UNDERLINED),
            ))]
        }
    } else {
        let sel = app.name_picker.unwrap_or(0);
        app.name_picker_rows(snap)
            .iter()
            .enumerate()
            .map(|(i, row)| {
                Line::from(Span::styled(
                    format!(" {row}"),
                    if i == sel { sel_style } else { normal },
                ))
            })
            .collect()
    };
    let rect = menu_rect(f.area(), lines.len());
    if rect.width < 16 || rect.height < 3 {
        return;
    }
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(match tab_edit {
            Some(r) if r.target == RenameTarget::FlagLayout => {
                format!(" {} ", app.flag_action_label())
            }
            Some(_) => " rename tab ".to_string(),
            None => " name picker ".to_string(),
        })
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.chrome)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// Trust prompt geometry (refs #582): centered, wide
/// enough for the project path at 60 cols, buttons on
/// the last inner row (chrome targets share this).
pub(crate) fn trust_prompt_rect(frame: ratatui::layout::Rect) -> ratatui::layout::Rect {
    let width = 66.min(frame.width.saturating_sub(4)).max(30.min(frame.width));
    let height = 7.min(frame.height);
    ratatui::layout::Rect {
        x: frame.x + frame.width.saturating_sub(width) / 2,
        y: frame.y + frame.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

/// Trust prompt overlay (refs #582): first open of a
/// project mod asks, naming mod + project dir + the
/// not-sandboxed fact. Deny is the safe default
/// (Enter/Esc/n); allow remembers dir + content hash.
pub(crate) fn draw_trust_prompt(f: &mut Frame, cfg: &config::Config, app: &App) {
    let Some(entry) = &app.trust_prompt else { return };
    let rect = trust_prompt_rect(f.area());
    if rect.width < 30 || rect.height < 7 {
        return;
    }
    let accent = color(&cfg.palette.accent);
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let normal = Style::default().fg(color(&cfg.palette.foreground));
    let inner_w = rect.width.saturating_sub(2) as usize;
    let project = entry.project_dir.display().to_string();
    let run = ellipsize(
        &format!(
            " Run project mod `{}` from {}?",
            entry.display_label(),
            project
        ),
        inner_w,
    );
    let detail = if entry.changed {
        " Its files changed since your last decision.".to_string()
    } else {
        format!(
            " Remembered for this dir + content hash ({}).",
            entry
                .hash
                .as_deref()
                .map(|h| &h[..8.min(h.len())])
                .unwrap_or("-")
        )
    };
    let lines = vec![
        Line::from(Span::styled(run, normal.add_modifier(Modifier::BOLD))),
        Line::from(Span::styled(
            " Mods are not sandboxed: it can run commands.",
            normal,
        )),
        Line::from(Span::styled(ellipsize(&detail, inner_w), dim)),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                " [y] Allow and remember",
                Style::default().fg(accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled("   [n/Esc] Deny", normal),
        ]),
    ];
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(" project mod trust ")
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.chrome)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// ≡ menu overlay (refs #301), anchored top-right under
/// the tab bar. Rows: glyph, label, shortcut hint right;
/// disabled rows dim. Drawn above panes, below help/picker.
pub(crate) fn draw_menu(
    f: &mut Frame,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
) {
    let Some(sel) = app.menu else { return };
    let items = menu_items(cfg, app, snap, layout);
    let rect = menu_rect(f.area(), items.len());
    let title = format!(
        " {} menu ",
        chrome_glyph(ChromeKind::Menu, cfg, cfg.sidebar_visible)
    );
    draw_menu_rows(f, cfg, app, snap, layout, &items, rect, sel, &title);
}

/// Right-click context menu overlay (refs #780): same
/// rows/rendering as the \u{2261} menu, anchored at the
/// pointer with edge flip/clamp, title naming the
/// clicked target. Drawn above panes, below help/picker.
pub(crate) fn draw_context_menu(
    f: &mut Frame,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
) {
    let Some(menu) = app.context_menu.clone() else { return };
    let items = context_items(f.area(), cfg, app, snap, layout, &menu.target);
    let rect = context_rect(f.area(), menu.x, menu.y, &items);
    let title = format!(" {} ", ellipsize(&context_title(app, snap, layout, &menu.target), rect.width.saturating_sub(4) as usize));
    draw_menu_rows(f, cfg, app, snap, layout, &items, rect, menu.sel, &title);
}

#[allow(clippy::too_many_arguments)]
fn draw_menu_rows(
    f: &mut Frame,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    items: &[(String, String, ChromeKind, bool)],
    rect: ratatui::layout::Rect,
    sel: usize,
    title: &str,
) {
    if rect.width < 16 || rect.height < 3 {
        return;
    }
    let _ = layout;
    let accent = color(&cfg.palette.accent);
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let sel_style = Style::default()
        .fg(accent)
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let inner_w = rect.width.saturating_sub(2) as usize;
    // Menu windows to the selection (refs #646):
    // every tab is a row, short terminals clip —
    // the selected row stays on screen.
    let visible = rect.height.saturating_sub(2) as usize;
    let start = menu_window_start(sel, items.len(), visible);
    let lines: Vec<Line> = items
        .iter()
        .enumerate()
        .skip(start)
        .take(visible.max(1))
        .map(|(i, (label, hint, kind, enabled))| {
            // Badge row glyph is the badge itself (#355).
            let glyph = if let ChromeKind::PinTab(i) = kind {
                // Tab switch row (refs #646): displayed
                // number, ● for main / past-9 tabs.
                match tab_number(app, *i) {
                    Some(n) if n <= 9 => n.to_string(),
                    _ if cfg.icons == config::IconSet::Ascii => "*".into(),
                    _ => "\u{25cf}".into(),
                }
            } else if let ChromeKind::PinnedMod(idx) = kind {
                cfg.pinned_mods
                    .get(*idx)
                    .map(|p| pinned_button_text(cfg, app, p))
                    .unwrap_or_default()
            } else if *kind == ChromeKind::PinnedOverflow {
                format!("+{}", cfg.pinned_overflow.len())
            } else if let ChromeKind::DirMod(idx) = kind {
                cfg.dir_mods
                    .get(*idx)
                    .map(|d| dir_badge_text(cfg, d))
                    .unwrap_or_default()
            } else if let ChromeKind::ProjectMod(idx) = kind {
                if *idx == usize::MAX {
                    if cfg.icons == config::IconSet::Ascii {
                        "M!".into()
                    } else {
                        "\u{25c6}!".into()
                    }
                } else {
                    project_mods_here(cfg, app, snap)
                        .mods
                        .get(*idx)
                        .map(|m| project_badge_text(cfg, m))
                        .unwrap_or_default()
                }
            } else if *kind == ChromeKind::ModBadge {
                app.badge
                    .as_ref()
                    .map(|b| badge_display(&b.text, cfg.icons))
                    .unwrap_or_default()
            } else {
                chrome_glyph(*kind, cfg, cfg.sidebar_visible).to_string()
            };
            let left = format!(" {glyph} {label}");
            let hint = ellipsize(hint, inner_w.saturating_sub(display_width(&left) + 2));
            let pad = inner_w
                .saturating_sub(display_width(&left) + display_width(&hint) + 1);
            let style = if !enabled {
                dim
            } else if i == sel {
                sel_style
            } else {
                Style::default().fg(color(&cfg.palette.foreground))
            };
            Line::from(vec![
                Span::styled(left, style),
                Span::styled(" ".repeat(pad), style),
                Span::styled(format!("{hint} "), if i == sel && *enabled { sel_style } else { dim }),
            ])
        })
        .collect();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(title.to_string())
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.chrome)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// Status-bar segments in draw order: (text, style kind)
/// with kind 0 = mode pill, 1 = normal, 2 = dim detail.
/// Idle order is mode · hints · count · detail. When there
/// is action feedback (`feedback_first`), detail — which
/// leads with the last action — moves right after the mode
/// pill, so a narrow bar truncates the static hints/count
/// instead of the feedback the user just asked for (at
/// 100 cols the old order cut `last tab …` to `last tab — pre…`).
/// Status pill (refs #525 slice 1): always
/// `TYPE · <thing>` or `COMMAND · <thing>`, where the
/// thing is the focused pane name / sidebar / mod /
/// picker / help / menu / rename / overlay. Space is
/// expensive: the pane name is capped by bar width so
/// the whole pill fits at 60/80/100 cols; hints, count,
/// and detail yield before the pill ever truncates.
pub(crate) fn pane_thing_label(
    snap: &hc::Snapshot,
    selected: usize,
    pin_down: bool,
    width: u16,
) -> String {
    if pin_down {
        return "unavailable".to_string();
    }
    match snap.terminals.get(selected) {
        Some(t) => {
            let name = t
                .name_override
                .as_deref()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| pane_title_name(t));
            let name = name.trim();
            let name = if name.is_empty() { "pane" } else { name };
            let cap = if width < 70 {
                10
            } else if width < 100 {
                16
            } else {
                24
            };
            ellipsize(name, cap)
        }
        None => "pane".to_string(),
    }
}

pub(crate) fn mode_pill(mode: InputMode, thing: &str) -> String {
    format!("{} \u{b7} {thing}", mode.label())
}

/// Smart Esc rule (refs #525): (label, esc_to_command).
/// Only a known shell in the foreground, not alternate
/// screen, with a prompt-looking last line earns
/// Esc=COMMAND. Full-screen/known program/unknown/ssh/
/// nested/agent: Esc to program, never steal. Limits:
/// tcsh vi-mode Esc, ssh remote shell, and agent TUIs
/// can fool foreground/prompt signals; pill shows rule.
pub(crate) fn smart_esc_rule(t: Option<&hc::Entry>, alt_screen: bool) -> (String, bool) {
    let fg = t.and_then(|t| t.foreground_name.as_deref())
        .map(|n| n.rsplit('/').next().unwrap_or(n).trim_start_matches('-').to_lowercase())
        .filter(|n| !n.is_empty());
    let shell = fg.as_deref().is_some_and(|n| hc::SHELLS.contains(&n));
    if shell && !alt_screen {
        let prompt = t.map(|t| t.output.iter().rev()
            .find(|l| !l.trim().is_empty())
            .map(|l| {
                let l = l.trim_end();
                l.ends_with(['$', '#', '%', '>', '\u{276f}'])
                    || l.ends_with("$ ") || l.contains("@") && l.ends_with(['$', '#', '%'])
            }).unwrap_or(false)).unwrap_or(false);
        // Root shell foreground is itself strong prompt
        // evidence even before output poll catches up.
        if prompt || t.is_some_and(|t| t.foreground_is_root) {
            return ("shell".into(), true);
        }
    }
    let label = match fg.as_deref() {
        Some("vim"|"nvim"|"vi"|"less"|"more"|"man"|"top"|"htop"|"tmux"|"ssh"|"emacs"|"nano") =>
            fg.clone().unwrap(),
        Some(name) if alt_screen => name.to_string(),
        _ => "program".into(),
    };
    (label, false)
}

pub(crate) fn smart_esc_thing(t: Option<&hc::Entry>, alt_screen: bool) -> String {
    let (label, to_command) = smart_esc_rule(t, alt_screen);
    if to_command {
        format!("{label} \u{b7} Esc=COMMAND")
    } else {
        format!("{label} \u{b7} Esc={label}")
    }
}

/// The focused thing named in the pill for the base
/// regions (overlays name themselves in the status
/// computation).
pub(crate) fn focused_thing_label(app: &App, snap: &hc::Snapshot, width: u16) -> String {
    match app.focus_pane {
        FocusPane::Sidebar => "sidebar".to_string(),
        FocusPane::Mod => "mod".to_string(),
        FocusPane::Pane => pane_thing_label(
            snap,
            app.selected,
            app.pin_unavailable(snap).is_some(),
            width,
        ),
    }
}

/// Reload count in the status detail: `↻0`, ascii
/// `reload:0` (no ascii glyph reads as reload).
pub(crate) fn reload_label(reloads: u64, icons: config::IconSet) -> String {
    match icons {
        config::IconSet::Unicode => format!("\u{21bb}{reloads}"),
        config::IconSet::Ascii => format!("reload:{reloads}"),
    }
}

/// Status detail segment. Normal earns no cells (space is
/// expensive): live hc connected + socket path, `events:
/// live`, and `↻0` are the expected state, so none of them
/// show. Only what needs attention stays — last-action
/// feedback, demo reason + remedy, mod error/warning,
/// events connecting/reconnecting, reloads once > 0, timers.
/// `--check` still prints the full source incl. socket.
#[allow(clippy::too_many_arguments)]
pub(crate) fn status_detail(
    live: bool,
    hc_missing: bool,
    source: &str,
    events_label: &str,
    reloads: u64,
    icons: config::IconSet,
    last_action: Option<&str>,
    mod_note: Option<String>,
    timers: usize,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    // Last action leads: feedback for the key just pressed,
    // ahead of standing explanations, so truncation eats
    // the explanation before the feedback.
    if let Some(action) = last_action {
        parts.push(action.to_string());
    }
    if hc_missing {
        parts.push("demo, no shell: install hc / set hc_path".into());
    }
    if let Some(note) = mod_note {
        parts.push(note);
    }
    // Demo source below already says demo + reason;
    // `events: demo` would restate it.
    if events_label != "events: live" && events_label != "events: demo" {
        parts.push(events_label.to_string());
    }
    if reloads > 0 {
        parts.push(reload_label(reloads, icons));
    }
    if !live {
        // Full demo source, incl. reason — never a bare
        // unexplained "demo data".
        parts.push(source.to_string());
    }
    if timers > 0 {
        parts.push(format!("timers {timers}"));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("\u{2502}{}", parts.join("\u{00b7}"))
    }
}

/// Esc/unfocus feedback: name the zoom exit too, like Tab.
pub(crate) fn unfocus_feedback(was_zoomed: bool, zoom_off: bool) -> String {
    if was_zoomed && zoom_off {
        "unfocus \u{00b7} zoom off".into()
    } else {
        "unfocus".into()
    }
}

/// Segment style kinds: 0 mode pill, 1 normal, 2 dim,
/// 3..=6 status kinds (working/blocked/idle-ish/error) so
/// the status segment shares the sidebar icon/color mapping.
pub(crate) fn status_segment_kind(kind: StatusKind) -> u8 {
    match kind {
        StatusKind::Live | StatusKind::Working | StatusKind::Done => 3,
        StatusKind::Blocked => 4,
        StatusKind::Idle | StatusKind::Demo | StatusKind::Unknown => 5,
        StatusKind::Error => 6,
    }
}

pub(crate) fn status_line_segments(
    mode: String,
    hints: String,
    count: String,
    detail: String,
    status: Option<(String, u8)>,
    feedback_first: bool,
) -> Vec<(String, u8)> {
    // Status (#314) sits after count, before detail: wide
    // bars show icon+color+word, detail ellipsizes first.
    let mut segs = if feedback_first {
        vec![(mode, 0), (detail, 2), (count, 1), (hints, 1)]
    } else {
        vec![(mode, 0), (hints, 1), (count, 1), (detail, 2)]
    };
    if let Some(status) = status {
        let at = if feedback_first { 4 } else { 3 };
        segs.insert(at.min(segs.len()), status);
    }
    segs
}

/// Fit status segments into `width` cells in priority order:
/// whole segments while they fit, the next ellipsized with …
/// if at least 8 cells remain, the rest dropped. The bar
/// never truncates mid-chord against the edge.
pub(crate) fn fit_status_segments(
    segments: Vec<(String, u8)>,
    width: usize,
) -> Vec<(String, u8)> {
    let mut out = Vec::new();
    let mut used = 0usize;
    for (text, kind) in segments {
        let w = display_width(&text);
        if used + w <= width {
            used += w;
            out.push((text, kind));
        } else if width.saturating_sub(used) >= 8 {
            out.push((ellipsize(&text, width - used), kind));
            break;
        } else {
            break;
        }
    }
    out
}

/// One built-in shortcut in the help table: chord spec (for
/// config lookup), display key, default description, and the
/// default action name ("" when no single action owns it).
pub(crate) struct HelpEntry {
    spec: &'static str,
    key: &'static str,
    what: &'static str,
    action: &'static str,
}

/// Effective description for a built-in shortcut under the
/// user's config: a keys.json/mod binding for the chord wins,
/// then settings remap/disable, then `hotkeys: false` for
/// prefix keys, else the default. The table must never claim
/// a key does what the user configured away.
pub(crate) fn effective_what(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
    e: &HelpEntry,
) -> String {
    if let Ok(chord) = config::parse_chord(e.spec) {
        // Essential prefix keys always work (#163 PR2):
        // config cannot disable/remap/override them.
        if config::essential_prefix_action(&chord).is_some() {
            return e.what.into();
        }
        if let Some(b) = cfg.lookup_binding_any(&chord) {
            if b.action == config::Action::Disabled {
                return "disabled (your binding)".into();
            }
            if b.action.name() == e.action {
                return e.what.into();
            }
            return format!("{} (your {} binding)", b.action.name(), b.scope.label());
        }
        if let Some(a) = mod_bindings.get(&chord) {
            if a.name() == e.action {
                return e.what.into();
            }
            return format!("{} (mod binding)", a.name());
        }
    }
    if e.spec.starts_with("prefix+") {
        let remapped = config::parse_chord(e.spec)
            .ok()
            .and_then(|c| config::remap_value(&cfg.hotkey_remap, &c).cloned());
        if let Some(v) = remapped.as_deref() {
            if v.is_empty() {
                return "disabled in settings".into();
            }
            if v == e.action {
                return e.what.into();
            }
            return format!("{v} (remapped in settings)");
        }
        if !cfg.hotkeys_enabled {
            return "disabled (hotkeys: false; essential keys still work)".into();
        }
    }
    e.what.into()
}

/// Rows for one group of related keys: one combined row while
/// every key still does its default, per-key rows once the
/// user configures any of them.
pub(crate) fn help_group(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
    combined_key: &str,
    combined_what: &str,
    entries: &[HelpEntry],
) -> Vec<[String; 2]> {
    let effective: Vec<String> = entries
        .iter()
        .map(|e| effective_what(cfg, mod_bindings, e))
        .collect();
    if entries.iter().zip(&effective).all(|(e, w)| w == e.what) {
        return vec![[combined_key.into(), combined_what.into()]];
    }
    entries
        .iter()
        .zip(effective)
        .map(|(e, w)| [e.key.into(), w])
        .collect()
}

/// Keyboard-shortcut help sections (#152): the single source
/// for the built-in `prefix+?` overlay and for mods
/// (`herdr.helpSections()`), built from the configured prefix,
/// remap/disable, and the user's own bindings — a hard-coded
/// list in a mod would lie after a remap and drift from the
/// built-ins. `bindings` is the effective keys.json (+ mod,
/// where known) map; it also fills the last section.
pub(crate) fn help_sections(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
) -> Vec<HelpSection> {
    let pretty = prefix_label(&cfg.prefix);
    let e = |spec, key, what, action| HelpEntry { spec, key, what, action };
    let section = |title: String, groups: Vec<Vec<[String; 2]>>| HelpSection {
        title,
        rows: groups.into_iter().flatten().collect(),
    };
    let g = |key: &str, what: &str, entries: &[HelpEntry]| {
        help_group(cfg, mod_bindings, key, what, entries)
    };
    // Teach the agent marker in the active icon set
    // (refs #551): `◆` unicode, `@` ascii.
    let ask_what = format!(
        "?ask agent (@ pick; {} = agent pane, colour = which agent, word = status) \u{b7} /commands Agent handover/helper, rtui split/name/help/config",
        agent_marker(cfg.icons)
    );
    vec![
        section(
            "Mode / move (COMMAND)".into(),
            vec![
                g(
                    "i / Enter",
                    "TYPE: type in selected pane (COMMAND only)",
                    &[
                        e("i", "i", "TYPE: type in selected pane", "mode_type"),
                        e("enter", "Enter", "TYPE: type in selected pane", "mode_type"),
                    ],
                ),
                g(
                    "?ask \u{b7} /commands",
                    &ask_what,
                    &[
                        e("?", "?", "ask agent line (@ picker)", ""),
                        e("/", "/", "commands picker (Agent first: handover; rtui split/name/help/config)", ""),
                    ],
                ),
                g(
                    "@ in ask line",
                    "@ files/agents/spaces/panes/machines \u{b7} Up/Down wrap \u{b7} Tab/Enter chip \u{b7} click \u{b7} Esc cancel",
                    &[],
                ),
                g(
                    "~ / click name",
                    "space/branch stack: click a space or branch name to stack its panes as titles, one expanded (~ again / any tab press exits restoring tab+pane; TYPE ~ is program's; fold marker folds only; branch click never checks out)",
                    &[e("~", "~", "space stack enter/exit (COMMAND)", "")],
                ),
                g(
                    "click pane / outside",
                    "click inside TYPE · click outside COMMAND",
                    &[],
                ),
                g(
                    "Tab / Shift-Tab",
                    "cycle focus COMMAND (TYPE Tab is program's)",
                    &[
                        e("tab", "Tab", "cycle focus (Sidebar/Mod only)", ""),
                        e("shift+tab", "Shift-Tab", "cycle focus back (Sidebar/Mod only)", ""),
                    ],
                ),
                g(
                    "j/k or Down/Up",
                    "move sidebar rows COMMAND: news pane rows + branch rows (Enter on branch stacks it; plain idle panes collapse to counts, click count expands)",
                    &[
                        e("j", "j", "select next terminal COMMAND", "select_next"),
                        e("k", "k", "select previous terminal COMMAND", "select_prev"),
                        e("down", "Down", "select next terminal COMMAND", "select_next"),
                        e("up", "Up", "select previous terminal COMMAND", "select_prev"),
                    ],
                ),
                g(
                    "h/l or Left/Right",
                    "fold / unfold branch, space or machine; l expands collapsed plain panes, h re-collapses first (sidebar)",
                    &[
                        e("h", "h", "fold space/machine (sidebar)", ""),
                        e("l", "l", "unfold space/machine (sidebar)", ""),
                        e("left", "Left", "fold space/machine (sidebar)", ""),
                        e("right", "Right", "unfold space/machine (sidebar)", ""),
                    ],
                ),
                g(
                    "s / m",
                    "switch space / select machine (f focuses it)",
                    &[
                        e("s", "s", "switch space", "space_next"),
                        e("m", "m", "select machine", ""),
                        e("f", "f", "focus selected machine (fold others)", ""),
                    ],
                ),
                g(
                    "Alt+Shift+1..9",
                    "switch machine COMMAND, j/k panes, Enter TYPE (terminal may eat it, fallback m)",
                    &[e(
                        "alt+shift+1",
                        "Alt+Shift+1..9",
                        "switch machine (fallback m)",
                        "",
                    )],
                ),
                g(
                    "Alt+1..9",
                    "switch tab by number (pins/tabs; main unnumbered right; active tab restores its layout; many tabs show +N, ≡ menu lists every tab past 9, refs #639/#646)",
                    &[e("alt+1", "Alt+1..9", "switch tab by number / restore active layout", "")],
                ),
                g(
                    "Alt+Down/Up",
                    "focused-stack pane next/prev COMMAND (TYPE, no focused stack: program's)",
                    &[
                        e("alt-down", "Alt+Down", "stacked pane next (else program's)", "stack_next"),
                        e("alt-up", "Alt+Up", "stacked pane prev (else program's)", "stack_prev"),
                    ],
                ),
                g(
                    "Alt+Right/Left",
                    "tab next/prev COMMAND (TYPE, 1 tab: program's)",
                    &[
                        e("alt-right", "Alt+Right", "tab next (1 tab: program's)", "tab_next"),
                        e("alt-left", "Alt+Left", "tab prev (1 tab: program's)", "tab_prev"),
                    ],
                ),
                g(
                    "Alt+Shift+Down/Up",
                    "space next/prev COMMAND (TYPE, 1 space: program's)",
                    &[
                        e("alt-shift-down", "Alt+Shift+Down", "space next in machine (1 space: program's)", "space_next"),
                        e("alt-shift-up", "Alt+Shift+Up", "space prev in machine (1 space: program's)", "space_prev"),
                    ],
                ),
                g(
                    "Alt+Shift+Right/Left",
                    "machine next/prev COMMAND (TYPE, 1 machine: program's)",
                    &[
                        e("alt-shift-right", "Alt+Shift+Right", "machine next (1 machine: program's)", "machine_next"),
                        e("alt-shift-left", "Alt+Shift+Left", "machine prev (1 machine: program's)", "machine_prev"),
                    ],
                ),
                g(
                    "Ctrl+j",
                    "blocked next COMMAND; TYPE unblocked: program newline",
                    &[e("ctrl-j", "Ctrl+j", "blocked next (only while blocked)", "blocked_next")],
                ),
                g(
                    "unknown key",
                    "COMMAND hint, never sent to pane",
                    &[],
                ),
                g(
                    "Esc",
                    "Sidebar: clear focus · Mod: back",
                    &[e(
                        "esc",
                        "Esc",
                        "Sidebar: clear focus · Mod: back",
                        "unfocus",
                    )],
                ),
                g("r", "refresh", &[e("r", "r", "refresh", "refresh")]),
            ],
        ),
        section(
            if cfg.hotkeys_enabled {
                format!("Prefix: {pretty} COMMAND, then")
            } else {
                format!("Prefix: {pretty} COMMAND, then (optional keys off; essential always work)")
            },
            vec![
                g("?", "this help (toggle)", &[
                    e("prefix+?", "?", "this help (toggle)", "help"),
                ]),
                g("q", "quit", &[e("prefix+q", "q", "quit", "quit")]),
                g("Ctrl+g", "locked toggle (keys reserved for program)", &[
                    e("ctrl+g", "Ctrl+g", "locked toggle (keys reserved for program)", "locked_toggle"),
                ]),
                g(
                    "Tab / Shift-Tab",
                    "cycle focus Sidebar / Mod / Pane",
                    &[
                        e("prefix+tab", "Tab", "cycle focus", "focus_next"),
                        e("prefix+shift+tab", "Shift-Tab", "cycle focus back", "focus_prev"),
                    ],
                ),
                g(
                    "h/j/k/l",
                    "spatial focus left/down/up/right",
                    &[
                        e("prefix+h", "h", "focus left", "focus_left"),
                        e("prefix+j", "j", "focus down", "focus_down"),
                        e("prefix+k", "k", "focus up", "focus_up"),
                        e("prefix+l", "l", "focus right", "focus_right"),
                    ],
                ),
                g(
                    "Esc / Enter",
                    "unfocus COMMAND / TYPE in pane",
                    &[
                        e("prefix+esc", "Esc", "unfocus COMMAND", "unfocus"),
                        e("prefix+enter", "Enter", "TYPE in pane", "focus"),
                    ],
                ),
                g("Shift+r", "reload config", &[
                    e("prefix+shift+r", "Shift+r", "reload config", "reload_config"),
                ]),
                g("=", "menu (same actions as clickable chrome)", &[
                    e("prefix+=", "=", "menu", "menu"),
                ]),
                g("b", "hide/show the sidebar", &[
                    e("prefix+b", "b", "hide/show the sidebar", "toggle_sidebar"),
                ]),
                g(
                    "c / x",
                    "new stacked pane lands TYPE / close lands COMMAND",
                    &[
                        e(
                            "prefix+c",
                            "c",
                            "new stacked pane here (never a new tab)",
                            "new_tab_or_stack_pane",
                        ),
                        e("prefix+x", "x", "remove pane from layout, else close tab (main anchor stays); unavailable pane closes only itself", "close_tab"),
                    ],
                ),
                g(
                    "n / , / 1..9",
                    "space = machine + dir / select tab",
                    &[
                        e("prefix+n", "n", "name focused thing (space/pane)", "space_new"),
                        e("prefix+N", "N", "name picker (space/pane/tab)", "name_picker"),
                        e("prefix+B", "B", "bookmark space dir", "bookmark_toggle"),
                        e("prefix+,", ",", "rename current space", "space_rename"),
                        e("prefix+1", "1..9", "select tab by index", ""),
                    ],
                ),
                g(
                    "v / -",
                    "split beside/below the focused node/stack lands TYPE \u{b7} tree, no limit",
                    &[
                        e("prefix+v", "v", "split vertical (beside, tree)", "split_vertical"),
                        e("prefix+-", "-", "split horizontal (below, tree)", "split_horizontal"),
                    ],
                ),
                g("o", "HANDOVER agent writer / hand back TYPE (watch only)", &[
                    e("prefix+o", "o", "HANDOVER toggle agent writer", "handover"),
                ]),
                g("m",
                    if cfg.pinned_mods.is_empty() { "mod picker (re-select or none turns mod off)"
                    } else {
                        "pinned mod dock show/hide (picker in menu)"
                    }, &[
                    e("prefix+m", "m",
                        if cfg.pinned_mods.is_empty() { "mod picker (re-select or none turns mod off)"
                        } else {
                            "pinned mod dock show/hide (picker in menu)"
                        },
                        if cfg.pinned_mods.is_empty() { "mod_picker"
                        } else {
                            "pinned_mod"
                        },
                    )],),
                // Dir/project mods (refs #576/#582):
                // prefix+d is claimed only while a badge
                // matches (or dir_mods are configured), so
                // the help/which-key row exists only when
                // either feature can badge.
                if cfg.dir_mods.is_empty() && !cfg.project_mods {
                    Vec::new()
                } else {
                    g("d", "open dir/project mod for focused pane dir (badge click too)", &[
                        e("prefix+d", "d", "open dir/project mod for focused pane dir", "dir_mod"),
                    ])
                },
                g("z", "zoom focused surface (toggle)", &[
                    e("prefix+z", "z", "zoom focused surface (toggle)", "zoom_toggle"),
                ]),
                g(
                    "Shift+s",
                    "Stack all / Unstack toggle, never spawns (j/k cycles focused stack, click title)",
                    &[e(
                        "prefix+shift+s",
                        "Shift+s",
                        "Stack all / Unstack",
                        "stack_toggle",
                    )],
                ),
                g("f", "float/unfloat focused pane (one per tab; drag title, corner resize)", &[
                    e("prefix+f", "f", "float toggle (pane window over split)", "float_toggle"),
                ]),
                g(
                    "Shift+p",
                    "flag layout (multi-pane) / pin pane as tab",
                    &[e(
                        "prefix+shift+p",
                        "Shift+p",
                        "pin toggle",
                        "pin_toggle",
                    )],
                ),
                g("r / Ctrl+r", "refresh now / force redraw", &[
                    e("prefix+r", "r", "refresh now", "refresh"),
                    e("prefix+ctrl+r", "Ctrl+r", "force redraw", "redraw"),
                ]),
                g("Shift+l", "switch layout (next; session only)", &[
                    e("prefix+shift+l", "Shift+l", "switch layout (next; session only)", "layout_switch"),
                ]),
                g(
                    "Shift+d",
                    "debug overlay DBG (Esc/click-outside closes)",
                    &[e(
                        "prefix+shift+d",
                        "Shift+d",
                        "debug overlay toggle",
                        "debug_overlay",
                    )],
                ),
            ],
        ),
        section(
            "TYPE (program keys)".into(),
            vec![
                g("typing", "plain keys unchanged to program (live attach); draft in demo/fallback", &[]),
                g("Ctrl+A/E/U/K/W", "line editing (also arrows, Home/End)", &[]),
                g("Tab / Shift-Tab", "to the program (raw attach; keys fallback)", &[]),
                g("Esc", "shell prompt COMMAND; vim/less/unknown Esc=program (pill shows rule)", &[e("esc", "Esc", "shell prompt COMMAND; vim/less/unknown Esc=program (pill shows rule)", "smart_esc")]),
                g("prefix/click out", "back to COMMAND", &[]),
                g("HANDOVER", "agent writer: typing held, click watch only, prefix+o hand back", &[]),
                g("Locked", "Ctrl+g: only Ctrl+g intercepted, all else reserved", &[]),
                g("kitty images", "attached pane only; outer terminal needs kitty + unicode placeholders", &[]),
            ],
        ),
        section(
            "Resize / mouse".into(),
            vec![
                g("[ ] / { }", "sidebar width / mod dock size", &[]),
                g("drag separator", "resize pane (saved)", &[]),
                g(
                    "drag text",
                    "select + copy (OSC 52), this pane; Shift+drag cross-pane; Esc clears",
                    &[],
                ),
                g(
                    "click in / out",
                    "inside TYPE (first click not sent to program); outside COMMAND",
                    &[],
                ),
                g(
                    "click status bar",
                    "cycle focus COMMAND (route out of full-screen programs)",
                    &[],
                ),
                g(
                    "wheel in pane",
                    "TYPE: program mouse; COMMAND: local scrollback only",
                    &[],
                ),
                g("wheel in sidebar", "scroll machine/space/pane list", &[]),
                g(
                    "right-click",
                    "context menu for pane/tab/space/mod (general menu on empty/status, no quit); program keeps right-click in TYPE body when it asked for mouse reporting — pane menu via header/sidebar row, or body in COMMAND; Esc/outside click cancels, nothing changes",
                    &[],
                ),
                g(
                    "click row",
                    "pane select COMMAND; space/branch name stacks its panes; count cluster expands plain panes; double-click space renames; marker folds only",
                    &[],
                ),
            ],
        ),
        HelpSection {
            title: "Your bindings (keys.json / mod)".into(),
            rows: {
                let rows = binding_rows(cfg, mod_bindings);
                if rows.is_empty() {
                    vec![["(none)".into(), "built-ins above only".into()]]
                } else {
                    rows
                }
            },
        },
    ]
}

/// Sorted `[chord, action]` rows for the help sections, from
/// keys.json bindings chained with mod bindings where known.
pub(crate) fn binding_rows(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
) -> Vec<[String; 2]> {
    let mut rows: Vec<[String; 2]> = cfg
        .key_bindings
        .iter()
        .map(|b| {
            [
                format!("{} {}", b.scope.label(), b.chord.describe()),
                b.action.name(),
            ]
        })
        .chain(
            mod_bindings
                .iter()
                .map(|(c, a)| [format!("mod {}", c.describe()), a.name()]),
        )
        .collect();
    rows.sort();
    rows.dedup();
    rows
}

/// Overlay text lines, derived from `help_sections` so the
/// overlay and mods can never disagree.
pub(crate) fn help_lines(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
) -> Vec<String> {
    let mut lines = Vec::new();
    for (i, s) in help_sections(cfg, mod_bindings).iter().enumerate() {
        if i > 0 {
            lines.push(String::new());
        }
        lines.push(s.title.clone());
        lines.extend(
            s.rows
                .iter()
                .map(|[key, what]| format!("  {key:<22}{what}")),
        );
    }
    lines
}

/// Centered keyboard-shortcut help overlay (#152), drawn last
/// so it sits over every pane. Esc/q or a click closes it;
/// j/k scrolls when the list is taller than the frame.
/// Which-key: visible only after the configured pause, so
/// fast typists never see it. Derived from help_sections
/// (effective bindings) — remapped/disabled keys are honest.
pub(crate) fn which_key_visible(app: &App, cfg: &config::Config, now: std::time::Instant) -> bool {
    cfg.which_key && app.prefix_pending && app.picker.is_none() && app.help.is_none() && app.config_panel.is_none()
        && !app.debug.open
        && app.prefix_since.is_some_and(|t| {
            now.duration_since(t) >= Duration::from_millis(cfg.which_key_delay_ms)
        })
}

/// Time until the which-key hint is due, for the event-loop
/// poll timeout (refs #382). `None` when no wake is needed:
/// hint disabled, no prefix pending, picker/help open, or the
/// hint is already visible (chaining 0 there would busy-loop
/// the redraw). The caller mins this with the other timers and
/// clamps to 5..=250 ms, so a long remaining time still wakes
/// periodically, and the final wake lands on the deadline
/// instead of up to ~250 ms after it.
pub(crate) fn which_key_deadline(
    app: &App,
    cfg: &config::Config,
) -> Option<std::time::Instant> {
    if !cfg.which_key || !app.prefix_pending
        || app.picker.is_some() || app.help.is_some() || app.config_panel.is_some()
    {
        return None;
    }
    let since = app.prefix_since?;
    Some(since + Duration::from_millis(cfg.which_key_delay_ms))
}

pub(crate) fn which_key_wake_in(app: &App, cfg: &config::Config, now: std::time::Instant)
    -> Option<Duration>
{
    which_key_deadline(app, cfg)?
        .checked_duration_since(now)
        .filter(|d| !d.is_zero())
}

pub(crate) fn which_key_entries(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
) -> Vec<[String; 2]> {
    let mut entries: Vec<[String; 2]> = help_sections(cfg, mod_bindings)
        .into_iter()
        .find(|sec| sec.title.starts_with("Prefix:"))
        .map(|sec| sec.rows.into_iter()
            .filter(|r| r[0] != "Ctrl+g") // lock is not a next-key
            .collect())
        .unwrap_or_default();
    // Direction actions remapped onto a prefix chord are
    // next-keys too (refs #452): they show here with
    // their real key; Alt defaults are not prefix
    // next-keys and are never claimed here.
    let direction = |a: &config::Action| {
        matches!(
            a,
            config::Action::ModeType
                | config::Action::ModeCommand
                | config::Action::SmartEsc
                | config::Action::Handover
                | config::Action::StackNext
                | config::Action::StackPrev
                | config::Action::TabNext
                | config::Action::TabPrev
                | config::Action::SpaceNext
                | config::Action::SpacePrev
                | config::Action::BlockedNext
                | config::Action::BlockedPrev
                | config::Action::MachineNext
                | config::Action::MachinePrev
        )
    };
    let mut extra: Vec<[String; 2]> = cfg
        .key_bindings
        .iter()
        .filter(|b| b.chord.prefix && direction(&b.action))
        .map(|b| {
            let mut chord = b.chord.clone();
            chord.prefix = false;
            [chord_label(&chord), b.action.name()]
        })
        .chain(
            mod_bindings
                .iter()
                .filter(|(c, a)| c.prefix && direction(a))
                .map(|(c, a)| {
                    let mut chord = (*c).clone();
                    chord.prefix = false;
                    [chord_label(&chord), a.name()]
                }),
        )
        .collect();
    extra.sort();
    extra.dedup();
    for row in extra {
        if !entries.contains(&row) {
            entries.push(row);
        }
    }
    entries
}

/// Multi-column rows fitting `width` exactly (ellipsize inside
/// each column budget; never overflow).
pub(crate) fn which_key_rows(entries: &[[String; 2]], width: usize, cfg: &config::Config) -> Vec<Line<'static>> {
    if width < 12 || entries.is_empty() { return Vec::new(); }
    let cell = entries.iter()
        .map(|r| display_width(&r[0]) + 1 + display_width(&r[1]))
        .max().unwrap_or(20).clamp(18, 34);
    let cols = (width / cell).max(1);
    let col_w = width / cols;
    let accent = space_color_hex("", cfg).map(|h| color(&h))
        .unwrap_or_else(|| color(&cfg.palette.accent));
    let key_style = Style::default().fg(accent).add_modifier(Modifier::BOLD);
    let what_style = Style::default().fg(color(&cfg.palette.foreground));
    entries.chunks(cols).map(|chunk| {
        let mut spans = Vec::new();
        for r in chunk {
            let key = ellipsize(&r[0], 8);
            let kw = display_width(&key);
            let what_budget = col_w.saturating_sub(kw + 2);
            let what = ellipsize(&r[1], what_budget);
            let used = kw + 1 + display_width(&what);
            spans.push(Span::styled(key, key_style));
            spans.push(Span::styled(format!(" {what}"), what_style));
            if used < col_w {
                spans.push(Span::raw(" ".repeat(col_w - used)));
            }
        }
        Line::from(spans)
    }).collect()
}

pub(crate) fn draw_which_key(f: &mut Frame, cfg: &config::Config, app: &App, snap: &hc::Snapshot,
                  watcher: &ModWatcher) {
    let area = f.area();
    if area.height < 6 || area.width < 20 { return; }
    let mod_bindings = cfg.resolve_mod_hotkeys(&watcher.hotkeys).0;
    let entries = which_key_entries(cfg, &mod_bindings);
    // #314: full-width strip, no far-left/far-right border.
    let inner_w = area.width as usize;
    let rows = which_key_rows(&entries, inner_w, cfg);
    if rows.is_empty() { return; }
    let h = (rows.len() as u16 + 2).min(area.height.saturating_sub(2));
    let rect = ratatui::layout::Rect {
        x: area.x, y: area.y + area.height.saturating_sub(h + 1),
        width: area.width, height: h,
    };
    let identity = app
        .shown_space(snap)
        .and_then(|id| space_color_hex_id(&id, cfg))
        .map(|hex| color(&hex))
        .unwrap_or_else(|| color(&cfg.palette.accent));
    let block = Block::default().borders(Borders::TOP | Borders::BOTTOM)
        .border_style(Style::default().fg(identity))
        .title(format!(" COMMAND \u{b7} {} \u{2026} \u{00b7} Esc cancel ", prefix_label(&cfg.prefix)))
        .style(Style::default().bg(color(&cfg.palette.chrome)));
    f.render_widget(ratatui::widgets::Clear, rect);
    f.render_widget(Paragraph::new(rows).block(block), rect);
}

pub(crate) fn draw_help(f: &mut Frame, cfg: &config::Config, lines: &[String], scroll: u16) {
    let area = f.area();
    if area.width < 10 || area.height < 5 {
        return;
    }
    let width = 80.min(area.width.saturating_sub(4)).max(10);
    let height = ((lines.len() + 2) as u16)
        .min(area.height.saturating_sub(2))
        .max(5);
    let rect = ratatui::layout::Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let inner_h = height.saturating_sub(2) as usize;
    let max_scroll = lines.len().saturating_sub(inner_h) as u16;
    let text: Vec<Line> = lines
        .iter()
        .map(|l| {
            if l.is_empty() || l.starts_with("  ") {
                Line::from(l.clone())
            } else {
                Line::from(Span::styled(
                    l.clone(),
                    Style::default()
                        .fg(color(&cfg.palette.accent))
                        .add_modifier(Modifier::BOLD),
                ))
            }
        })
        .collect();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" keyboard shortcuts — Esc/q close, j/k scroll ")
        .border_style(Style::default().fg(color(&cfg.palette.accent)))
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.background)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(text).block(block).scroll((scroll.min(max_scroll), 0)),
        rect,
    );
}

/// Border sides for a pane rect inside `pane_area`
/// (#314/#351): a side flush with the far-left/far-right
/// screen edge gets no vertical border line, and a bottom
/// flush with the pane area's bottom gets no horizontal
/// line either — space is expensive, so the row above the
/// status bar (or the screen's bottom row) is usable
/// interior, not a separator; status separation is by
/// background/color/pill. Internal dividers keep theirs
/// (and stay the resize handle); the top title line stays.
pub(crate) fn outer_borders(
    rect: ratatui::layout::Rect,
    pane_area: ratatui::layout::Rect,
) -> Borders {
    let mut borders = Borders::ALL;
    if rect.x <= pane_area.x {
        borders -= Borders::LEFT;
    }
    if rect.x + rect.width >= pane_area.x + pane_area.width {
        borders -= Borders::RIGHT;
    }
    if rect.y + rect.height >= pane_area.y + pane_area.height {
        borders -= Borders::BOTTOM;
    }
    borders
}

/// Interior of a pane rect exactly as draw() renders it:
/// insets only where a border line is actually drawn
/// (outer_borders). Attach size, selection bounds, and
/// the drawn grid must agree cell-for-cell, including the
/// reclaimed bottom row (#351).
pub(crate) fn pane_inner(
    area: ratatui::layout::Rect,
    pane_area: ratatui::layout::Rect,
    bordered: bool,
) -> ratatui::layout::Rect {
    pane_inner_merged(area, pane_area, bordered, false)
}

/// `merged` (refs #487): the pane header row merged into
/// the tab row, so the top row is interior, not a title
/// border. Borderless panes keep no heading row either.
pub(crate) fn pane_inner_merged(
    area: ratatui::layout::Rect,
    pane_area: ratatui::layout::Rect,
    bordered: bool,
    merged: bool,
) -> ratatui::layout::Rect {
    if !bordered || area.width == 0 || area.height == 0 {
        return area;
    }
    let mut borders = outer_borders(area, pane_area);
    if merged {
        borders -= Borders::TOP;
    }
    let left = borders.contains(Borders::LEFT) as u16;
    let right = borders.contains(Borders::RIGHT) as u16;
    let top = borders.contains(Borders::TOP) as u16;
    let bottom = borders.contains(Borders::BOTTOM) as u16;
    ratatui::layout::Rect {
        x: area.x + left,
        y: area.y + top,
        width: area.width.saturating_sub(left + right),
        height: area.height.saturating_sub(top + bottom),
    }
}

/// Mask the home directory as `~` (refs #470):
/// screenshot-safe socket paths. Only a whole path
/// component match masks; `/home/other` under home
/// `/home/o` never becomes `~ther`.
pub(crate) fn mask_home(path: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home.filter(|h| !h.as_os_str().is_empty()) {
        if let Ok(rest) = path.strip_prefix(home) {
            if rest.as_os_str().is_empty() {
                return "~".into();
            }
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}

/// Middle-ellipsize a socket path to `width` cells,
/// keeping head + tail (the file name matters most).
/// The only field allowed to ellipsize (refs #470);
/// every other field drops whole or wraps.
pub(crate) fn ellipsize_middle(text: &str, width: usize, ascii: bool) -> String {
    if display_width(text) <= width {
        return text.to_string();
    }
    let mark = if ascii { "..." } else { "\u{2026}" };
    if width <= display_width(mark) + 2 {
        return ellipsize(text, width);
    }
    let budget = width - display_width(mark);
    let head_w = budget / 3;
    let tail_w = budget - head_w;
    let mut head = String::new();
    let mut used = 0;
    for c in text.chars() {
        if used + char_width(c) > head_w {
            break;
        }
        used += char_width(c);
        head.push(c);
    }
    let mut tail: Vec<char> = Vec::new();
    let mut used = 0;
    for c in text.chars().rev() {
        if used + char_width(c) > tail_w {
            break;
        }
        used += char_width(c);
        tail.push(c);
    }
    tail.reverse();
    format!("{head}{mark}{}", tail.into_iter().collect::<String>())
}

/// Panel width by terminal width (refs #470): narrows
/// at 80/60 cols; low-priority fps/ver rows drop first
/// (see `debug_rows`), never overflow/truncation.
pub(crate) fn debug_panel_width(term_width: u16) -> u16 {
    let want = if term_width >= 100 {
        38
    } else if term_width >= 80 {
        34
    } else {
        30
    };
    want.min(term_width.saturating_sub(2)).max(20)
}

pub(crate) fn debug_panel_rect(frame: ratatui::layout::Rect, rows: usize) -> ratatui::layout::Rect {
    let width = debug_panel_width(frame.width);
    let height = ((rows + 2) as u16).min(frame.height.saturating_sub(1)).max(3);
    ratatui::layout::Rect {
        x: frame.x + frame.width.saturating_sub(width + 1),
        y: frame.y + 1,
        width,
        height,
    }
}

/// Fields for the DBG panel, pre-formatted by the
/// caller from live state (refs #470).
pub(crate) struct DebugFields {
    pub(crate) hc: String,
    pub(crate) sock: String,
    pub(crate) ev: String,
    pub(crate) last: String,
    pub(crate) reloads: u64,
    pub(crate) timers: usize,
    pub(crate) act: String,
    pub(crate) fps: String,
    pub(crate) ver: String,
    pub(crate) size: String,
    pub(crate) size_compact: String,
    pub(crate) gfx: String,
}

/// Build DBG rows fitting `inner_w` cells exactly:
/// fps/ver drop first when narrow, socket
/// middle-ellipsizes, long act wraps to a
/// continuation row — no mid-phrase truncation.
pub(crate) fn debug_rows(f: &DebugFields, inner_w: usize, icons: config::IconSet) -> Vec<String> {
    let ascii = icons == config::IconSet::Ascii;
    let sep = if ascii { " | " } else { " \u{b7} " };
    let label = |name: &str, value: &str| format!(" {name:<5}{value}");
    // Value budget after " label" (6 cells).
    let budget = inner_w.saturating_sub(6);
    let mut rows = vec![
        label("hc", &f.hc),
        label("sock", &ellipsize_middle(&f.sock, budget, ascii)),
        label("ev", &f.ev),
        label("last", &f.last),
        if ascii {
            format!(" reload:{} | timers {}", f.reloads, f.timers)
        } else {
            format!(" \u{21bb} {} reloads{sep}\u{23f1} {} timers", f.reloads, f.timers)
        },
    ];
    // act: wrap whole words, continuation indented.
    let mut line = label("act", "");
    for word in f.act.split_whitespace() {
        let cand = if line.trim_end().ends_with("act") || line == "      " {
            format!("{line}{word}")
        } else {
            format!("{line} {word}")
        };
        if display_width(&cand) <= inner_w {
            line = cand;
        } else {
            rows.push(line);
            line = format!("      {word}");
            if display_width(&line) > inner_w {
                // One over-long word (a path): middle-
                // ellipsize like the socket, never jam.
                line = format!(
                    "      {}",
                    ellipsize_middle(word, budget, ascii)
                );
            }
        }
    }
    rows.push(line);
    rows.push(label("gfx", &ellipsize_middle(&f.gfx, budget, ascii)));
    if inner_w >= 32 {
        rows.push(label("fps", &f.fps));
        rows.push(label("ver", &f.ver));
        rows.push(label("size", &f.size));
    } else {
        rows.push(label("size", &f.size_compact));
    }
    let _ = sep;
    rows
}

pub(crate) fn debug_age(at: std::time::Instant, now: std::time::Instant) -> String {
    let secs = now.duration_since(at).as_secs();
    if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else {
        format!("{}h ago", secs / 3600)
    }
}

/// DBG overlay panel (refs #470), top-right over the
/// pane. Drawn only while open: normal mode is zero
/// extra cells, no chip, no status-bar change.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_debug(
    f: &mut Frame,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    watcher: &ModWatcher,
    events_label: &str,
    last_action: Option<&str>,
    layout: &LayoutState,
) {
    if !app.debug.open {
        app.debug.rect.set(None);
        return;
    }
    let area = f.area();
    if area.width < 24 || area.height < 6 {
        return;
    }
    let ascii = cfg.icons == config::IconSet::Ascii;
    let sep = if ascii { " | " } else { " \u{b7} " };
    let now = std::time::Instant::now();
    let machine = snap
        .terminals
        .get(app.selected)
        .map(|t| terminal_machine_id(snap, t))
        .unwrap_or_else(|| "local".into());
    let hc = if snap.live && snap.stale {
        format!("live{sep}stale feed")
    } else if snap.live {
        format!("live{sep}{machine}")
    } else if snap.hc_missing {
        format!("no hc{sep}demo")
    } else {
        "demo".into()
    };
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let sock = match &snap.socket {
        Some(p) => mask_home(p, home.as_deref()),
        None if snap.hc_missing => "none: start hc".into(),
        None => "none (--demo)".into(),
    };
    let ev_state = events_label
        .strip_prefix("events: ")
        .unwrap_or(events_label)
        .split(" (")
        .next()
        .unwrap_or("?")
        .trim_end_matches('\u{2026}');
    let ev = if display_width(ev_state) > 12 {
        format!("{ev_state}{sep}recon {}", app.debug.reconnects)
    } else {
        format!("{ev_state}{sep}reconnects {}", app.debug.reconnects)
    };
    let last = match &app.debug.last_event {
        Some((kind, at)) => format!("{kind}{sep}{}", debug_age(*at, now)),
        None => "none yet".into(),
    };
    let act = last_action
        .map(|a| {
            a.split(" \u{2014} ")
                .next()
                .unwrap_or(a)
                .trim()
                .to_string()
        })
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| "none yet".into());
    let fps = match app.debug.frame_ms {
        Some(ms) => format!(
            "{} draws/s{sep}frame {ms:.1}ms",
            app.debug.draws_per_sec(now)
        ),
        None => "no frame yet".into(),
    };
    let pane = selected_pane_inner(area, cfg, layout, app, snap);
    let (pw, ph) = pane.map(|r| (r.width, r.height)).unwrap_or((0, 0));
    let times = if ascii { "x" } else { "\u{d7}" };
    let fields = DebugFields {
        hc,
        sock,
        ev,
        last,
        reloads: watcher.reloads,
        timers: watcher.timer_count(),
        act,
        fps,
        ver: VERSION.into(),
        size: format!(
            "term {}{times}{}{sep}pane {pw}{times}{ph}",
            area.width, area.height
        ),
        size_compact: format!(
            "{}{times}{}{sep}pane {pw}{times}{ph}",
            area.width, area.height
        ),
        gfx: {
            let d = mod_graphics::gfx_diag();
            format!("cell {}x{} live {} {:.1}MiB var {}/{:.1}MiB up {} del {} id {} {}x{} png {}",
                d.cell_px.0, d.cell_px.1, d.live,
                d.live_bytes as f64 / 1048576.0, d.retained,
                d.retained_bytes as f64 / 1048576.0,
                d.uploads, d.deletes, d.last_id,
                d.last_cols, d.last_rows, d.last_png)
        },
    };
    let width = debug_panel_width(area.width);
    let inner_w = width.saturating_sub(2) as usize;
    let rows = debug_rows(&fields, inner_w, cfg.icons);
    let rect = debug_panel_rect(area, rows.len());
    let accent = color(&cfg.palette.accent);
    let lines: Vec<Line> = rows
        .iter()
        .map(|r| {
            // Label dim, value foreground.
            let (head, tail) = if r.len() > 6 {
                r.split_at(6)
            } else {
                (r.as_str(), "")
            };
            Line::from(vec![
                Span::styled(
                    head.to_string(),
                    Style::default().fg(color(&cfg.palette.dim)),
                ),
                Span::styled(
                    tail.to_string(),
                    Style::default().fg(color(&cfg.palette.foreground)),
                ),
            ])
        })
        .collect();
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(" DBG ")
        .title(Line::from(" Esc ").right_aligned())
        .title_bottom(format!(
            " {} Shift+d toggle{}Esc ",
            prefix_short_label(&cfg.prefix),
            sep
        ))
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.chrome)),
        );
    if ascii {
        block = block.border_type(ratatui::widgets::BorderType::Plain);
    } else if let Some(bt) = cfg.border_style.border_type() {
        block = block.border_type(bt);
    }
    app.debug.rect.set(Some(rect));
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

pub(crate) fn draw(
    f: &mut Frame,
    snap: &hc::Snapshot,
    watcher: &ModWatcher,
    hitboxes: &mut Vec<Hitbox>,
    last_action: Option<&str>,
    app: &App,
    events_label: &str,
    cfg: &config::Config,
    selection: Option<&Selection>,
    layout: &LayoutState,
    overlays: &mut overlay::OverlayStack,
    attach_grid: Option<&attach::VtGrid>,
    images: &mod_graphics::FrameImages,
    cell_px: (u16, u16),
) -> Option<SelectionWrap> {
    // Set when the attached grid paints its pane: the wrap
    // map selection copy needs to tell soft-wrapped rows
    // from hard line breaks in this exact frame.
    let mut selection_wrap: Option<SelectionWrap> = None;
    hitboxes.clear();
    // Zellij-style chrome: tab bar (top), connected pane frame
    // (middle), mode/help status bar (bottom). Each bar is
    // user-configurable (show_tab_bar / show_status_bar).
    // Rectangles come from pane_geometry, shared with the
    // mouse-resize hit-test.
    // Strip hint names effective blocked chords: a mod
    // binding shadowing the default must not be claimed
    // (refs #452). A hidden mod's hotkeys do not fire.
    let strip_mod_bindings = if layout.mod_dock == ModDock::Hidden {
        Default::default()
    } else {
        cfg.resolve_mod_hotkeys(&watcher.hotkeys).0
    };
    let strips = strip_lines_mod(snap, app, cfg, &strip_mod_bindings);
    let geo = match app.zoom {
        Some(z) => zoomed_geometry_strips(f.area(), cfg, layout, z, strips.len() as u16),
        None => pane_geometry_strips(f.area(), cfg, layout, strips.len() as u16),
    };
    // x3 hover tooltip (refs #486), computed once: the
    // status-bar hint yields to it so there is one hint
    // source at a time, and it draws over panes/bars
    // below help/picker at the end of the frame.
    let hover_tooltip = hover_tooltip_target(
        f.area(),
        cfg,
        app,
        snap,
        layout,
        std::time::Instant::now(),
        overlays.top_modal().is_some(),
    );
    if cfg.show_tab_bar && app.zoom.is_none() {
        // Abnormal states the pane header used to carry
        // (refs #487): share, read-failed, scrollback.
        // Normal live/idle earns no cells — tab, sidebar
        // and pill already name it.
        // One suffix source (refs #646): draw, chrome
        // targets and hit-testing reserve the same
        // cells. Scrollback rides app.attach_scrollback,
        // mirrored from the VT grid each frame.
        let merged_suffix = if merged_top_row(&geo, cfg, app, snap) {
            merged_suffix_text(app, snap, cfg.icons).map(|text| {
                (
                    text,
                    Style::default()
                        .fg(color(&cfg.palette.accent))
                        .add_modifier(Modifier::BOLD),
                )
            })
        } else {
            None
        };
        draw_tab_bar(
            f,
            geo.tab_bar,
            snap,
            cfg,
            app,
            layout,
            &geo,
            merged_suffix,
        );
    }
    let pane_area = geo.pane_area;
    // Mod Input (#413): a focused field in the shown dock
    // mod owns the cursor + status hint while region focus
    // is Mod (Esc/click-away/prefix+Tab hand it back).
    let mod_input_focused = layout.mod_shown()
        && app.focus_pane == FocusPane::Mod
        && watcher.node.focused_input_id().is_some();
    let cols = [geo.sidebar, geo.main];
    let bordered = cfg.border_style.border_type().is_some();
    let mod_area = geo.main;

    // #314: sidebar left edge is the screen edge (no border
    // column there); only an internal right divider eats a
    // cell (zoomed sidebar: neither side does).
    let sidebar_borders = outer_borders(cols[0], pane_area);
    let sidebar_border_cells = if bordered {
        sidebar_borders.contains(Borders::LEFT) as usize
            + sidebar_borders.contains(Borders::RIGHT) as usize
    } else {
        0
    };
    let sidebar_text_width = (cols[0].width as usize)
        .saturating_sub(sidebar_border_cells + 2 * cfg.padding.min(2) as usize);
    // Sidebar rows (refs #349): machine -> spaces ->
    // panes, one icon per line; color carries identity
    // and aggregate status, pane icon shape+color carry
    // pane status.
    let sel_style = Style::default()
        .fg(color(&cfg.palette.accent))
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let dim_style = Style::default().fg(color(&cfg.palette.dim));
    // Rows + window computed once: draw, the scroll
    // indicator, and (via windowed_sidebar_rows, same
    // start logic) click hit-testing all agree. No title
    // row (refs #487): the tree starts at the top,
    // aligned with pane content; zoomed sidebar keeps
    // its title. Bottom row is interior (#351).
    let sidebar_height =
        cols[0].height.saturating_sub(sidebar_title_rows(app)) as usize;
    let all_sidebar_rows = sidebar_rows(snap, app);
    let sidebar_start =
        sidebar_window_start(&all_sidebar_rows, app, sidebar_height);
    // Scroll indicator (refs #311): only the direction(s)
    // the wheel can still move; ascii `^`/`v`. With no
    // title row it stamps at the tree's top-right and
    // the row text yields its cells.
    let scroll_hint = if all_sidebar_rows.len() > sidebar_height && sidebar_height > 0 {
        let up = sidebar_start > 0;
        let down = sidebar_start + sidebar_height < all_sidebar_rows.len();
        match (cfg.icons, up, down) {
            (config::IconSet::Unicode, true, true) => "\u{2191}\u{2193}",
            (config::IconSet::Unicode, true, false) => "\u{2191}",
            (config::IconSet::Unicode, false, true) => "\u{2193}",
            (config::IconSet::Ascii, true, true) => "^v",
            (config::IconSet::Ascii, true, false) => "^",
            (config::IconSet::Ascii, false, true) => "v",
            _ => "",
        }
    } else {
        ""
    };
    let sidebar_text_width = if sidebar_title_rows(app) == 0 && !scroll_hint.is_empty() {
        sidebar_text_width.saturating_sub(display_width(scroll_hint) + 1)
    } else {
        sidebar_text_width
    };
    // Per-agent identity colours (refs #592), assigned
    // once per frame so every row agrees.
    let agent_hexes = agent_colors(snap, cfg);
    let items: Vec<Line> = all_sidebar_rows
        [sidebar_start..(sidebar_start + sidebar_height).min(all_sidebar_rows.len())]
        .iter()
        .copied()
        .enumerate()
        .map(|(pos, row)| match row {
            SidebarRow::Machine(i) => {
                let nodes = app.machines(snap);
                let node = &nodes[i];
                let style = if app.selected_machine == Some(i) {
                    sel_style
                } else {
                    Style::default().fg(color(&cfg.palette.foreground))
                };
                machine_row_line(
                    node,
                    app.is_machine_folded(&node.id),
                    sidebar_text_width,
                    style,
                    cfg,
                )
            }
            SidebarRow::MachineDetail => Line::from(Span::styled(
                ellipsize(
                    &format!("  {}", app.machine_detail(snap).unwrap_or_default()),
                    sidebar_text_width,
                ),
                dim_style,
            )),
            SidebarRow::Space(i) => {
                let spaces = app.spaces(snap);
                let sp = &spaces[i];
                let active = app.shown_space(snap).as_ref() == Some(&sp.id);
                // Summary counts on expanded non-repo
                // spaces (refs #768); repo spaces show
                // them on their branch rows instead.
                let counts = (cfg.sidebar_idle_panes
                    == config::SidebarIdlePanes::Collapse
                    && sp.groups.is_empty()
                    && sp.terminals > 0)
                    .then(|| bucket_counts(app, snap, &sp.id, None));
                space_row_line_rename(sp, app.is_folded(&sp.id), active, sidebar_text_width, cfg, app.space_rename.as_ref(), counts.as_ref())
            }
            SidebarRow::Empty(indent) => Line::from(Span::styled(
                ellipsize(
                    &format!("{}(no terminals)", " ".repeat(indent)),
                    sidebar_text_width,
                ),
                dim_style,
            )),
            SidebarRow::Group(si, gi) => {
                let spaces = app.spaces(snap);
                let sp = &spaces[si];
                let group = &sp.groups[gi];
                let counts = (cfg.sidebar_idle_panes
                    == config::SidebarIdlePanes::Collapse)
                    .then(|| {
                        bucket_counts(
                            app,
                            snap,
                            &sp.id,
                            Some(&group.key),
                        )
                    });
                // Branch door hover (refs #768): pointer
                // on this row turns it vivid; the
                // keyboard cursor fills it.
                let row_y = cols[0].y
                    + sidebar_title_rows(app)
                    + pos as u16;
                let hovered = app.pointer.is_some_and(|(px, py)| {
                    py == row_y
                        && px >= cols[0].x
                        && px < cols[0].x + cols[0].width
                });
                let cursor = app
                    .selected_group_row
                    .as_ref()
                    .is_some_and(|(id, key)| {
                        id == &sp.id && key == &group.key
                    });
                group_row_line(
                    group,
                    app.is_group_folded(&sp.id, &group.key),
                    sidebar_text_width,
                    cfg,
                    counts.as_ref(),
                    hovered,
                    cursor,
                )
            }
            SidebarRow::Terminal(i) => {
                let t = &snap.terminals[i];
                // Branch keyboard cursor (refs #768)
                // takes the fill; the selected pane row
                // yields it while the cursor sits on a
                // branch, so one row reads as focused.
                let style = if i == app.selected
                    && app.selected_group_row.is_none()
                {
                    sel_style
                } else {
                    Style::default().fg(color(&cfg.palette.foreground))
                };
                // Name-first, indent 4 under its space (6
                // under a worktree group, refs #553):
                // status icon is the line's one icon,
                // detail never eats the name.
                let indent = if terminal_git(snap, t).is_some() {
                    "      "
                } else {
                    "    "
                };
                let budget =
                    sidebar_text_width.saturating_sub(indent.len() + 2);
                let editing = app.space_rename.as_ref().filter(|r| {
                    matches!(&r.target, RenameTarget::Pane(a) if a == &t.address)
                });
                let text = match editing {
                    Some(r) => {
                        let before: String =
                            r.text.chars().take(r.cursor).collect();
                        let after: String =
                            r.text.chars().skip(r.cursor).collect();
                        ellipsize(&format!("{before}\u{2588}{after}"), budget)
                    }
                    None => terminal_row_text(t, budget),
                };
                sidebar_status_line(
                    indent,
                    status_kind(t.status.as_deref()),
                    agent_hexes.get(&t.address).map(String::as_str),
                    app.reaches
                        .iter()
                        .rev()
                        .find(|r| r.target == t.address)
                        .map(|r| {
                            (
                                r.write,
                                r.actor
                                    .as_deref()
                                    .and_then(|a| agent_hexes.get(a))
                                    .map(String::as_str)
                                    .unwrap_or("#8a8f98"),
                            )
                        }),
                    &text,
                    sidebar_text_width,
                    if editing.is_some() {
                        style.add_modifier(Modifier::UNDERLINED)
                    } else {
                        style
                    },
                    cfg,
                )
            }
        })
        .collect();
    // Zellij-style panes: title embedded in the top border,
    // focused pane accent+bold, unfocused dim. The sidebar is
    // the active pane until Enter focuses the mod/PTY pane.
    let pane = PaneStyle {
        border: cfg.border_style,
        accent: if cfg.space_color {
            current_space_color(app, snap, cfg)
        } else {
            color(&cfg.palette.focus)
        },
        unfocused: color(&cfg.palette.border),
        padding: cfg.padding,
        ascii: cfg.icons == config::IconSet::Ascii,
        pointer: app.pointer,
        hover_bg: color(&cfg.palette.selection),
        pressed: app.pressed_button.as_ref().map(|(c, _)| *c).or_else(|| {
            app.pressed_flash
                .filter(|(_, until)| *until > std::time::Instant::now())
                .map(|(c, _)| c)
        }),
        active_bg: color(&cfg.palette.accent),
        active_fg: color(&cfg.palette.background),
        cell_px,
    };
    // No `machines` header word (refs #487): machine
    // roots already show in the tree, demo already shows
    // in the tab row + status bar. Zoomed sidebar keeps
    // its title row.
    let sidebar_title = if sidebar_title_rows(app) == 0 {
        String::new()
    } else if snap.live {
        format!("machines {scroll_hint}")
    } else if cols[0].width >= 20 {
        format!("machines \u{00b7} demo {scroll_hint}")
    } else {
        format!("machines\u{00b7}demo{scroll_hint}")
    };
    let sidebar_borders = if sidebar_title_rows(app) == 0 {
        sidebar_borders - Borders::TOP
    } else {
        sidebar_borders
    };
    let sidebar_block = pane
        .block_edges(
            &sidebar_title,
            app.focus_pane == FocusPane::Sidebar,
            sidebar_borders,
        )
        .style(Style::default().fg(color(&cfg.palette.foreground)).bg(color(&cfg.palette.chrome)));
    if cfg.sidebar_visible && cols[0].width > 0 {
        let sidebar_inner = pane.inner_area(&sidebar_block, cols[0]);
        f.render_widget(sidebar_block, cols[0]);
        let sidebar = List::new(items).style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.chrome)),
        );
        f.render_widget(sidebar, sidebar_inner);
        // Scroll arrows at the tree's top-right
        // (refs #487): row text already yielded the cells.
        if sidebar_title_rows(app) == 0 && !scroll_hint.is_empty() {
            let divider = if bordered
                && sidebar_borders.contains(Borders::RIGHT)
            {
                1
            } else {
                0
            };
            let w = display_width(scroll_hint) as u16;
            if cols[0].width > w + divider {
                f.buffer_mut().set_stringn(
                    cols[0].x + cols[0].width - divider - w,
                    cols[0].y,
                    scroll_hint,
                    w as usize,
                    dim_style.bg(color(&cfg.palette.chrome)),
                );
            }
        }
    }

    // The mod pane is a full frame sharing the sidebar border;
    // bordered mod panes flush to its edges share its lines too
    // (render_styled_in_frame), so the whole surface is one
    // connected frame with tee junctions, no double borders and
    // no wasted margin. Host padding > 0 is deliberate air and
    // breaks the flush connection on the padded sides.
    // #195: no mod pane in the default frame — the mod
    // block renders only when a mod is docked (zero-size
    // rect otherwise, terminal takes the full main area).
    let mut main_inner = ratatui::layout::Rect { width: 0, height: 0, ..mod_area };
    if mod_area.width > 0 && mod_area.height > 0 {
        let mod_borders = outer_borders(mod_area, pane_area);
        let main_block = pane
            .block_edges(
                &ellipsize(
                    &format!("mod: {}", mod_short_name(&watcher.path)),
                    (mod_area.width as usize).saturating_sub(4),
                ),
                app.focus_pane == FocusPane::Mod
                    || (app.focused() && geo.output.is_none()),
                mod_borders,
            )
            .style(Style::default().fg(color(&cfg.palette.foreground)).bg(color(&cfg.palette.background)));
        let inner = main_block.inner(mod_area);
        main_inner = inner;
        f.render_widget(main_block, mod_area);
        // Flowchart pan pins belong to this mod (refs
        // #774); switching mods starts from follow again.
        app.flow_views
            .borrow_mut()
            .set_owner(&watcher.path.to_string_lossy());
        if bordered && cfg.padding == 0 {
            let lookup = |node: &ratatui_shell::UiNode,
                          cap: Option<u16>,
                          cells: (u16, u16),
                          path: &[usize]| {
                images.lookup("dock", node, cap, cells, cell_px, path)
            };
            ratatui_shell::render_styled_in_frame_with_images_flow(f, inner, mod_area, &watcher.node, hitboxes, &pane, mod_borders, &lookup, &mut app.flow_views.borrow_mut());
        } else {
            let inner = inner.inner(Margin {
                horizontal: cfg.padding.min(2),
                vertical: 0,
            });
            let lookup = |node: &ratatui_shell::UiNode,
                          cap: Option<u16>,
                          cells: (u16, u16),
                          path: &[usize]| {
                images.lookup("dock", node, cap, cells, cell_px, path)
            };
            ratatui_shell::render_styled_with_images_flow(f, inner, &watcher.node, hitboxes, &pane, &lookup, &mut app.flow_views.borrow_mut());
        }
    }
    // Terminal-output pane: the full main area by default,
    // or the area left of/above the mod dock (#195),
    // sharing the dock's border line. Drag that line (or
    // `{` / `}`) to resize the dock.
    if let Some(output_area) = geo.output {
        // Stack title rows (refs #351): one line per pane
        // in tree order on top, expanded pane below (the
        // panes loop draws it via visible_panes). No extra
        // border lines; internal divider columns are kept
        // by insetting the text, outer edges stay flush.
        for stack in stack_layouts(app, snap, output_area, bordered) {
            let left_inset = if bordered && stack.node.x > pane_area.x {
                1
            } else {
                0
            };
            let right_inset =
                if bordered && stack.node.x + stack.node.width < pane_area.x + pane_area.width {
                    1
                } else {
                    0
                };
            let text_rect = |r: ratatui::layout::Rect| ratatui::layout::Rect {
                x: r.x + left_inset,
                width: r.width.saturating_sub(left_inset + right_inset),
                ..r
            };
            for (idx, rect) in &stack.titles {
                let rect = text_rect(*rect);
                if rect.width < 4 {
                    continue;
                }
                let term = snap.terminals.get(*idx);
                let expanded = *idx == stack.expanded.0;
                let marker = match (cfg.icons, expanded) {
                    (config::IconSet::Unicode, true) => "\u{25be}",
                    (config::IconSet::Unicode, false) => "\u{25b8}",
                    (config::IconSet::Ascii, true) => "v",
                    (config::IconSet::Ascii, false) => ">",
                };
                let kind = term
                    .and_then(|t| status_kind(t.status.as_deref()))
                    .unwrap_or(StatusKind::Unknown);
                let base = if expanded {
                    Style::default()
                        .fg(color(&cfg.palette.accent))
                        .bg(color(&cfg.palette.selection))
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .fg(color(&cfg.palette.foreground))
                        .bg(color(&cfg.palette.background))
                };
                // Icon+name first at any width: the name
                // budget is what remains after marker+icon;
                // status word and address join only whole.
                let width = rect.width as usize;
                let name_budget = width.saturating_sub(4);
                let name = term.map_or_else(
                    || "terminal".to_string(),
                    |t| terminal_row_text(t, name_budget),
                );
                let mut spans = vec![
                    Span::styled(format!("{marker} "), base),
                    {
                        // Agent title rows show `◆` in the
                        // agent's identity colour (refs
                        // #551, #592); shells unchanged.
                        let hex = term.and_then(|t| agent_color_hex(snap, t, cfg));
                        let mut sym = pane_icon_span(Some(kind), hex.as_deref(), cfg)
                            .unwrap_or_else(|| status_span(kind, cfg));
                        sym.style = sym.style.bg(base.bg.unwrap());
                        sym
                    },
                    Span::styled(format!(" {}", ellipsize(&name, name_budget)), base),
                ];
                let used: usize = spans.iter().map(|sp| display_width(&sp.content)).sum();
                let word = status_word(kind);
                if used + 1 + display_width(word) <= width {
                    let word_style = match term.and_then(|t| agent_color_hex(snap, t, cfg)) {
                        Some(hex) => agent_identity_style(kind, &hex, cfg),
                        None => status_style(kind, cfg),
                    };
                    let mut w = Span::styled(format!(" {word}"), word_style);
                    w.style = w.style.bg(base.bg.unwrap());
                    spans.push(w);
                }
                let used: usize = spans.iter().map(|sp| display_width(&sp.content)).sum();
                if let Some(t) = term {
                    let addr = format!(" \u{b7} {}", t.address);
                    if !name.contains(&t.address) && used + display_width(&addr) <= width {
                        spans.push(Span::styled(addr, base));
                    }
                }
                let used: usize = spans.iter().map(|sp| display_width(&sp.content)).sum();
                if used < width {
                    spans.push(Span::styled(
                        " ".repeat(width - used),
                        Style::default().bg(base.bg.unwrap()),
                    ));
                }
                f.render_widget(Paragraph::new(Line::from(spans)), rect);
            }
            if let Some((rect, hidden)) = stack.more {
                let rect = text_rect(rect);
                let text = format!(
                    "  +{hidden} more \u{00b7} {} j/k cycles",
                    prefix_label(&cfg.prefix)
                );
                f.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        ellipsize(&text, rect.width as usize),
                        Style::default()
                            .fg(color(&cfg.palette.dim))
                            .bg(color(&cfg.palette.background)),
                    ))),
                    rect,
                );
            }
        }
        // One terminal pane, or the tab's split tree
        // (#293): every leaf pane, input in the selected
        // one only. Typing target always visible (see
        // visible_panes): selection outside the tree, or
        // Pane zoom, shows the selected terminal alone.
        let panes: Vec<(ratatui::layout::Rect, Option<usize>)> =
            match visible_panes(app, snap, output_area, bordered) {
                Some(tree_panes) => tree_panes
                    .into_iter()
                    .map(|(idx, rect)| (rect, Some(idx)))
                    .collect(),
                // Unavailable pin: no fallback terminal
                // in the pane — title names the pin.
                None if app.pin_unavailable(snap).is_some() => {
                    vec![(output_area, None)]
                }
                None => vec![(
                    output_area,
                    snap.terminals.get(app.selected).map(|_| app.selected),
                )],
            };
        for (area, term_idx) in panes {
            let term = term_idx.and_then(|i| snap.terminals.get(i));
            let is_selected = term_idx == Some(app.selected);
            // Title: label + colored status symbol (+ demo
            // word when demo, #90; + compact read-failed
            // marker, #74). No prefix/hint phrases — focus is
            // the border accent + cursor + status pill. The
            // label ellipsizes to the pane budget so the title
            // never jams mid-phrase into the border.
            let kind = term.and_then(|t| status_kind(t.status.as_deref()));
            let read_failed = term.is_some_and(|t| t.read_error.is_some());
            let demo_suffix = if snap.live { "" } else { " \u{00b7} demo" };
            let read_suffix = if read_failed {
                format!(" {} read", status_symbol(StatusKind::Error, cfg.icons))
            } else {
                String::new()
            };
            // Scrollback view indicator (#287): title names
            // how far back the wheel scrolled; any key snaps
            // back to the live bottom.
            let scroll_suffix = if is_selected {
                attach_grid
                    .map(|g| g.scrolled())
                    .filter(|n| *n > 0)
                    .map(|n| format!(" \u{2191}{n}"))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            // Sharing state in header (refs #472).
            let share_suffix = term
                .and_then(|t| app.sharing.share_for(&t.address))
                .map(|share| format!(" {}", share.header(cfg.icons == config::IconSet::Ascii)))
                .unwrap_or_default();
            let pin_down_label;
            let label = match (term, app.pin_unavailable(snap)) {
                (None, Some(pin)) => {
                    pin_down_label =
                        format!("{} \u{2014} unavailable", pin_label(&pin));
                    pin_down_label.as_str()
                }
                // Address prefix dropped: tiny short
                // pane-id leads the header (#446).
                _ => term.map_or("terminal", |t| pane_title_name(t)),
            };
            let short_id = term.map(|t| pane_short_id(&t.address))
                .filter(|id| !id.is_empty());
            let id_w = short_id.map_or(0, |id| display_width(id) + 1);
            // Icon+color+word where label + word fit whole
            // (#314); tight split panes keep icon+color only.
            let word_w = kind.map_or(0, |k| 1 + display_width(status_word(k)));
            let suffix_w = kind.map_or(0, |_| 2)
                + display_width(demo_suffix)
                + display_width(&read_suffix)
                + display_width(&scroll_suffix)
                + display_width(&share_suffix);
            // Reserve the top-right chrome icons (refs
            // #301/#351: stack | - maximize ×, compact drops
            // maximize) so title/status never run under them.
            let chrome_w = if cfg.click_bar == config::ClickBar::Off || area.width < 12 {
                0
            } else if chrome_compact(cfg, f.area().width) || area.width < 18 {
                8
            } else {
                10
            };
            // Stack title list icon cell (refs #551): an
            // agent shows `◆` there even with no reported
            // status; reserve its cells in the budget.
            let in_stack = app.zoom.is_none()
                && term.is_some_and(|t| {
                    app.space_stack.is_some()
                        || app
                            .split
                            .as_ref()
                            .is_some_and(|tree| tree.stack_for(&t.address).is_some())
                });
            let suffix_w = if kind.is_none()
                && in_stack
                && term.is_some_and(ask_is_agent)
            {
                suffix_w + 2
            } else {
                suffix_w
            };
            let show_word = kind.is_some()
                && id_w + display_width(label) + suffix_w + word_w + 4 + chrome_w
                    <= area.width as usize;
            let suffix_w = suffix_w + if show_word { word_w } else { 0 };
            let budget = (area.width as usize)
                .saturating_sub(4 + id_w)
                .saturating_sub(chrome_w)
                .saturating_sub(suffix_w);
            // Stack view (#351): the expanded pane's top
            // border IS its title row — marker + status
            // icon/color/word + name/address, named once,
            // header icons on the same row. Don't show
            // useless duplicated information.
            let mut title_spans = if in_stack {
                let marker = match cfg.icons {
                    config::IconSet::Unicode => "\u{25be} ",
                    config::IconSet::Ascii => "v ",
                };
                let name = term.map_or_else(
                    || "terminal".to_string(),
                    |t| terminal_row_text(t, budget),
                );
                let mut spans = vec![
                    Span::styled(
                        marker,
                        Style::default()
                            .fg(color(&cfg.palette.accent))
                            .add_modifier(Modifier::BOLD),
                    ),
                ];
                if let Some(id) = short_id {
                    spans.push(Span::styled(
                        id.to_string(),
                        Style::default().fg(color(&cfg.palette.dim)),
                    ));
                    spans.push(Span::raw(" "));
                }
                let agent_hex = term.and_then(|t| agent_color_hex(snap, t, cfg));
                if let Some(sym) =
                    pane_icon_span(kind, agent_hex.as_deref(), cfg)
                {
                    spans.push(sym);
                    spans.push(Span::raw(" "));
                }
                spans.push(Span::styled(
                    ellipsize(&name, budget),
                    Style::default()
                        .fg(color(&cfg.palette.accent))
                        .add_modifier(Modifier::BOLD),
                ));
                if let Some(k) = kind {
                    let word_style = match &agent_hex {
                        Some(hex) => agent_identity_style(k, hex, cfg),
                        None => status_style(k, cfg),
                    };
                    spans.push(Span::styled(
                        format!(" {}", status_word(k)),
                        word_style,
                    ));
                }
                spans
            } else if let Some(id) = short_id {
                vec![
                    Span::styled(
                        id.to_string(),
                        Style::default().fg(color(&cfg.palette.dim)),
                    ),
                    Span::raw(" "),
                    Span::raw(ellipsize(label, budget)),
                ]
            } else {
                vec![Span::raw(ellipsize(label, budget))]
            };
            if let Some(kind) = kind.filter(|_| !in_stack) {
                title_spans.push(Span::raw(" "));
                title_spans.push(status_span(kind, cfg));
                if show_word {
                    title_spans.push(Span::styled(
                        format!(" {}", status_word(kind)),
                        status_style(kind, cfg),
                    ));
                }
            }
            if !demo_suffix.is_empty() {
                title_spans.push(Span::styled(
                    demo_suffix,
                    Style::default().fg(color(&cfg.palette.dim)),
                ));
            }
            if !read_suffix.is_empty() {
                title_spans.push(Span::styled(
                    read_suffix,
                    status_style(StatusKind::Error, cfg),
                ));
            }
            if !share_suffix.is_empty() {
                title_spans.push(Span::styled(
                    share_suffix,
                    Style::default().fg(color(&cfg.palette.accent)).add_modifier(Modifier::BOLD),
                ));
            }
            if !scroll_suffix.is_empty() {
                title_spans.push(Span::styled(
                    scroll_suffix,
                    Style::default().fg(color(&cfg.palette.accent)),
                ));
            }
            // Merged top row (refs #487): no header row —
            // content starts at the pane's top, internal
            // divider column stays. Split panes keep
            // their headers (merged is single/stack only).
            let merged_pane =
                is_selected && merged_top_row(&geo, cfg, app, snap);
            let block = pane.block_line_edges(
                if merged_pane {
                    Line::default()
                } else {
                    Line::from(title_spans)
                },
                is_selected && app.focused(),
                if merged_pane {
                    outer_borders(area, pane_area) - Borders::TOP
                } else {
                    outer_borders(area, pane_area)
                },
            )
                .style(Style::default().fg(color(&cfg.palette.foreground)).bg(color(&cfg.palette.background)));
            let inner = block.inner(area);
            f.render_widget(block, area);
            // Attached live terminal (#287, mode A): the VT
            // grid fills the pane interior and the cursor is
            // the program's own — no synthetic input row, no
            // draft. Polling + draft below is the fallback
            // (demo, attach unavailable, non-selected split).
            if is_selected && snap.live {
                if let Some(grid) = attach_grid {
                    // Grid-sized area: draw inner can be a
                    // column wider than the grid at a
                    // borderless screen edge; the extra
                    // column is blank, not wrapped content.
                    selection_wrap = Some(SelectionWrap {
                        area: ratatui::layout::Rect {
                            width: inner.width.min(grid.cols),
                            height: inner.height.min(grid.rows),
                            ..inner
                        },
                        wrapped: (0..inner.height.min(grid.rows))
                            .map(|row| grid.row_wrapped(row))
                            .collect(),
                    });
                    grid.render(
                        f.buffer_mut(),
                        inner,
                        color(&cfg.palette.foreground),
                        color(&cfg.palette.background),
                    );
                    // Guest presence over the shared pane (refs #472).
                    if let Some(t) = term {
                        let here: Vec<sharing::Presence> = app.sharing.presence.iter()
                            .filter(|p| p.terminal == t.address).cloned().collect();
                        if !here.is_empty() {
                            stamp_presence(f, &here, inner);
                        }
                    }
                    if app.typing(snap) && !mod_input_focused {
                        if let Some((cx, cy)) = grid.cursor(inner) {
                            f.set_cursor_position((cx, cy));
                        }
                    }
                    continue;
                }
            }
            // Input sits directly under the last output line
            // (#58 follow-up), selected pane only. A trailing
            // shell prompt in the output becomes the input
            // row's PS1 (#96), not a duplicated line above it.
            let (prompt, output_len) = match term {
                // #90: demo prompt is labelled, never a bare
                // PS1 that implies a real shell is listening.
                Some(t) if is_selected && !snap.live => {
                    ("demo$ ".to_string(), shell_prompt(&t.output).1)
                }
                Some(t) if is_selected => shell_prompt(&t.output),
                Some(t) => (String::new(), t.output.len()),
                None => (shell_prompt(&[]).0, 0),
            };
            let (output_rows, input_row) = if is_selected {
                match input_row_y(inner, output_len) {
                    Some(y) if inner.height >= 2 => (
                        ratatui::layout::Rect { height: y - inner.y, ..inner },
                        Some(ratatui::layout::Rect { y, height: 1, ..inner }),
                    ),
                    _ => (inner, None),
                }
            } else {
                (inner, None)
            };
            // Content-cropped window (#74): a 200x120 agent
            // screen centers its UI far from the tail, so the
            // plain tail window renders blank. pane_window
            // follows the tail for shells/streaming and crops
            // to the densest window for centered agent TUIs.
            let lines: Vec<Line> = term
                .map(|t| {
                    ratatui_shell::pane_window(
                        &t.output[..output_len],
                        output_rows.height as usize,
                        output_rows.width as usize,
                    )
                    .into_iter()
                    .map(Line::from)
                    .collect()
                })
                .unwrap_or_default();
            f.render_widget(Paragraph::new(lines), output_rows);
            if let Some(row) = input_row {
                if let Some((cx, cy)) = draw_input_row(f, row, app, cfg, &prompt, app.typing(snap)) {
                    if !mod_input_focused {
                        f.set_cursor_position((cx, cy));
                    }
                }
            }
        }
        // Pinned tab, pane gone (slice 2): honest
        // unavailable state over the output area — never
        // another terminal's output, never dropped. It
        // reconnects by address when the pane returns;
        // unpin = close tab / prefix+Shift+p.
        if let Some(pin) = app.pin_unavailable(&snap) {
            let area = output_area;
            if area.width >= 20 && area.height >= 5 {
                let inner = ratatui::layout::Rect {
                    x: area.x + 2,
                    y: area.y + 2,
                    width: area.width.saturating_sub(4),
                    height: area.height.saturating_sub(3),
                };
                let lines = vec![
                    Line::from(Span::styled(
                        format!("{}\u{b7}{} \u{2014} unavailable", pin.machine, pin.name),
                        status_style(StatusKind::Error, cfg),
                    )),
                    Line::from(Span::styled(
                        ellipsize(
                            &format!("pane {} on {} not in snapshot (machine offline or pane gone)", pin.address, pin.machine),
                            inner.width as usize,
                        ),
                        dim_style,
                    )),
                    Line::from(Span::styled(
                        "pin kept \u{2014} reconnects when it returns; unpin: close tab / prefix+Shift+p",
                        dim_style,
                    )),
                ];
                f.render_widget(
                    ratatui::widgets::Clear,
                    ratatui::layout::Rect {
                        x: area.x + 1,
                        y: area.y + 1,
                        width: area.width.saturating_sub(1),
                        height: area.height.saturating_sub(1),
                    },
                );
                f.render_widget(
                    Paragraph::new(lines).style(
                        Style::default().bg(color(&cfg.palette.background)),
                    ),
                    inner,
                );
            }
        }
    } else if app.focused() {
        // No split output pane: input still lives inside the
        // main pane's last interior row, not the status bar.
        let inner = main_inner;
        if inner.height >= 1 && inner.width >= 3 {
            let row = ratatui::layout::Rect {
                y: inner.y + inner.height - 1,
                height: 1,
                ..inner
            };
            let prompt = if snap.live {
                snap.terminals.get(app.selected)
                    .map(|t| shell_prompt(&t.output).0)
                    .unwrap_or_else(|| shell_prompt(&[]).0)
            } else {
                "demo$ ".to_string()
            };
            if let Some((cx, cy)) = draw_input_row(f, row, app, cfg, &prompt, app.typing(snap)) {
                if !mod_input_focused {
                    f.set_cursor_position((cx, cy));
                }
            }
        }
    }
    // Sidebar/mod shared column (and any other touching
    // borders) become proper ┬/┴/├/┤ junctions.
    ratatui_shell::merge_border_junctions(f.buffer_mut(), pane_area);
    // Focused divider glow (refs #398, audit 10): heavy
    // glyph + bold identity, zero geometry. Colour alone
    // was indistinguishable (divider already tinted).
    if bordered {
        let glow = current_space_color(app, snap, cfg);
        let mut cells: Vec<(u16, u16)> = Vec::new();
        if cfg.sidebar_visible && cols[0].width > 0 {
            let x = cols[0].x + cols[0].width - 1;
            if x > pane_area.x && x < pane_area.x + pane_area.width - 1 {
                for y in pane_area.y..pane_area.y + pane_area.height {
                    cells.push((x, y));
                }
            }
        }
        if let Some(output) = geo.output {
            if let Some(panes) = visible_panes(app, snap, output, bordered) {
                if panes.len() > 1 {
                    if let Some((_, area)) = panes.iter().find(|(i, _)| *i == app.selected) {
                        for x in area.x..area.x + area.width {
                            cells.push((x, area.y));
                            cells.push((x, area.y + area.height - 1));
                        }
                        for y in area.y..area.y + area.height {
                            cells.push((area.x, y));
                            cells.push((area.x + area.width - 1, y));
                        }
                    }
                }
            }
        }
        for (x, y) in cells {
            if x < f.area().width && y < f.area().height {
                let cell = &mut f.buffer_mut()[(x, y)];
                match cell.symbol() {
                    "\u{2502}" => { cell.set_symbol("\u{2503}"); }
                    "\u{2500}" => { cell.set_symbol("\u{2501}"); }
                    "\u{252c}" | "\u{2534}" | "\u{251c}" | "\u{2524}" | "\u{253c}" => {}
                    _ => continue,
                }
                cell.set_style(Style::default().fg(glow).add_modifier(Modifier::BOLD));
            }
        }
    }
    // Split divider hover/drag (refs #300): the whole
    // divider line goes vivid + heavy, recomputed from
    // the live tree so it follows the drag. Borderless
    // frames get the line only while hovered/dragged.
    if let (Some(hover), Some(output), Some(tree)) =
        (&app.hover_divider, geo.output, &app.split)
    {
        if let Some(d) = tree
            .dividers(output, bordered)
            .into_iter()
            .find(|d| d.path == hover.path && d.index == hover.index && d.row == hover.row)
        {
            let vivid = color(&cfg.palette.accent);
            let ascii = cfg.icons == config::IconSet::Ascii;
            for p in d.span.0..d.span.1 {
                let (x, y) = if d.row { (d.line, p) } else { (p, d.line) };
                if x >= f.area().width || y >= f.area().height {
                    continue;
                }
                let cell = &mut f.buffer_mut()[(x, y)];
                match cell.symbol() {
                    "\u{2502}" if !ascii => { cell.set_symbol("\u{2503}"); }
                    "\u{2500}" if !ascii => { cell.set_symbol("\u{2501}"); }
                    "\u{252c}" | "\u{2534}" | "\u{251c}" | "\u{2524}"
                    | "\u{253c}" => {}
                    _ if bordered => continue,
                    _ => { cell.set_symbol(if d.row {
                        if ascii { "|" } else { "\u{2503}" }
                    } else if ascii {
                        "-"
                    } else {
                        "\u{2501}"
                    }); }
                }
                cell.set_style(
                    Style::default().fg(vivid).add_modifier(Modifier::BOLD),
                );
            }
        }
    }
    // Dock separator corners (#195): the shared border cell
    // is overwritten by the later-drawn pane corner and its
    // neighbour is a title space, so junction merging cannot
    // see the tee. Stamp it explicitly.
    if bordered && geo.main.width > 0 && geo.main.height > 0 {
        let top = pane_area.y;
        let bottom = pane_area.y + pane_area.height.saturating_sub(1);
        let stamps: &[(u16, u16, &str)] = match geo.dock {
            ModDock::Right => &[(geo.main.x, top, "┬"), (geo.main.x, bottom, "┴")],
            ModDock::Left => &[
                (geo.main.x + geo.main.width - 1, top, "┬"),
                (geo.main.x + geo.main.width - 1, bottom, "┴"),
            ],
            ModDock::Bottom => &[
                (geo.main.x, geo.main.y, "├"),
                (geo.main.x + geo.main.width - 1, geo.main.y, "┤"),
            ],
            ModDock::Top => &[
                (geo.main.x, geo.main.y + geo.main.height - 1, "├"),
                (
                    geo.main.x + geo.main.width - 1,
                    geo.main.y + geo.main.height - 1,
                    "┤",
                ),
            ],
            _ => &[],
        };
        for (x, y, glyph) in stamps {
            // #314: no tee glyph on a far-left/far-right
            // outer column (bottom/top dock divider ends
            // flush there); internal stamps unchanged.
            if *x > pane_area.x
                && *x < pane_area.x + pane_area.width.saturating_sub(1)
                && *y >= pane_area.y
                && *y < pane_area.y + pane_area.height
            {
                f.buffer_mut()[(*x, *y)].set_symbol(glyph);
            }
        }
    }

    // M1 pane/mod header icons (refs #301), stamped after
    // junction merging + dock tees so neither rewrites
    // them: split beside |, split below -, maximize,
    // close × at each pane's top-right, flush to the edge.
    {
        let targets: Vec<ChromeTarget> = chrome_targets(f.area(), cfg, app, snap, layout)
            .into_iter()
            .filter(|t| {
                // Merged icons sit in the tab row and were
                // already stamped on chrome bg (refs #487).
                // Only when actually merged: in zoom there
                // is no tab bar (tab_bar.y == 0) and the
                // pane header is row 0, so a bare y check
                // hid the max-view icons while their
                // hover/tooltip still worked (refs #486).
                !(merged_top_row(&geo, cfg, app, snap)
                    && t.y == geo.tab_bar.y)
                    && matches!(
                        t.kind,
                        ChromeKind::SplitBeside(_)
                            | ChromeKind::SplitBelow(_)
                            | ChromeKind::ZoomPane(_)
                            | ChromeKind::StackPane(_)
                            | ChromeKind::PinPane(_)
                            | ChromeKind::CopyPaneId(_)
                            | ChromeKind::ClosePane(_)
                            | ChromeKind::CloseMod
                            | ChromeKind::ModPicker
                    )
            })
            .collect();
        stamp_chrome(f, &targets, app, cfg, color(&cfg.palette.background));
        // Sidebar unavailable-row `×` (refs #638) on
        // the sidebar's chrome background.
        let row_close: Vec<ChromeTarget> =
            chrome_targets(f.area(), cfg, app, snap, layout)
                .into_iter()
                .filter(|t| {
                    matches!(t.kind, ChromeKind::CloseUnavailable(_))
                })
                .collect();
        stamp_chrome(f, &row_close, app, cfg, color(&cfg.palette.chrome));
    }

    if cfg.show_status_bar {
        // Bottom status/help bar: the pill always reads
        // TYPE/COMMAND + focused thing (refs #525 slice
        // 1); hints name the way back (i/click-in for
        // TYPE, prefix/click-out for COMMAND) and the
        // configured prefix, never a hard-coded Ctrl+B.
        let chrome = color(&cfg.palette.chrome);
        let pretty = prefix_short_label(&cfg.prefix);
        // Short hint variants below 100 cols so pill +
        // hints + count fit whole at 60/80.
        let narrow = geo.status_bar.width
            < if cfg.click_bar == config::ClickBar::Full { 110 } else { 100 };
        let pin_down = app.pin_unavailable(snap);
        let thing = focused_thing_label(app, snap, geo.status_bar.width);
        let base_mode = if pin_down.is_some() {
            InputMode::Command
        } else {
            app.mode(snap)
        };
        let type_route = if narrow {
            format!(" i type\u{b7}{pretty}?")
        } else {
            format!(" i or click pane to type\u{b7}{pretty}? help")
        };
        let (pill_mode, pill_thing, hints): (InputMode, String, String) =
            if app.space_rename.is_some() {
                (
                    InputMode::Type,
                    "rename".into(),
                    if narrow {
                        " Enter keep\u{b7}Esc cancel".into()
                    } else {
                        " type name\u{b7}Enter keep\u{b7}Esc cancel\u{b7}empty clears".into()
                    },
                )
            } else if app.ask_line.is_some() {
                let kind = app.ask_line.as_ref().unwrap().kind;
                (
                    InputMode::Command,
                    kind.thing().into(),
                    if narrow {
                        " @ pick\u{b7}Enter\u{b7}Esc".into()
                    } else if kind == AskKind::Ask {
                        " ?ask\u{b7}@ pick\u{b7}Enter send\u{b7}Esc cancel".into()
                    } else {
                        " /commands\u{b7}Up/Down\u{b7}Enter run\u{b7}Esc cancel".into()
                    },
                )
            } else if app.sharing.guest.is_some() {
                (
                    InputMode::Command,
                    "guest".into(),
                    " read-only\u{b7}Esc leave".into(),
                )
            } else if app.sharing.dialog.is_some() {
                (
                    InputMode::Command,
                    "share".into(),
                    " Enter confirm\u{b7}Esc cancel".into(),
                )
            } else if overlays.top_input().is_some()
                && !app.locked
                && !app.prefix_pending
                && app.picker.is_none()
                && app.help.is_none()
                && app.menu.is_none()
                && app.context_menu.is_none()
            {
                (
                    InputMode::Type,
                    "overlay".into(),
                    if overlays
                        .top_input()
                        .is_some_and(|(_, _, k)| k == "textarea")
                    {
                        " Esc blur\u{b7}^Enter submit".into()
                    } else {
                        " Esc blur\u{b7}Enter submit".into()
                    },
                )
            } else if mod_input_focused
                && !app.locked
                && !app.prefix_pending
                && app.picker.is_none()
                && app.help.is_none()
                && overlays.top_modal().is_none()
            {
                (
                    InputMode::Type,
                    "mod".into(),
                    if watcher.node.focused_input_kind() == Some("textarea") {
                        " Esc COMMAND\u{b7}^Enter submit".into()
                    } else {
                        " Esc COMMAND\u{b7}Enter submit".into()
                    },
                )
            } else if app.picker.is_some() {
                (
                    InputMode::Command,
                    "picker".into(),
                    if narrow {
                        " j/k\u{b7}Enter\u{b7}Esc".into()
                    } else {
                        " mods\u{b7}j/k move\u{b7}Enter switch\u{b7}Esc cancel".into()
                    },
                )
            } else if app.config_panel.is_some() {
                (
                    InputMode::Command,
                    "config".into(),
                    if narrow {
                        " Tab page\u{b7}Esc close".into()
                    } else {
                        " /config\u{b7}Tab Settings|Keys\u{b7}type filter\u{b7}Esc close".into()
                    },
                )
            } else if app.help.is_some() {
                (
                    InputMode::Command,
                    "help".into(),
                    if narrow {
                        " Esc close\u{b7}j/k".into()
                    } else {
                        " Esc/q close\u{b7}j/k scroll".into()
                    },
                )
            } else if app.menu.is_some() || app.context_menu.is_some() {
                (
                    InputMode::Command,
                    "menu".into(),
                    " j/k\u{b7}Enter\u{b7}Esc".into(),
                )
            } else if app.name_picker.is_some() {
                (
                    InputMode::Command,
                    "name picker".into(),
                    " j/k\u{b7}Enter rename\u{b7}Esc".into(),
                )
            } else if app.pane_picker.is_some() {
                (
                    InputMode::Command,
                    "pane picker".into(),
                    " j/k\u{b7}Enter\u{b7}Esc".into(),
                )
            } else if app.close_warn.is_some() {
                (
                    InputMode::Command,
                    "close".into(),
                    " y close\u{b7}Enter/Esc cancel".into(),
                )
            } else if app.debug.open && !app.prefix_pending {
                (
                    InputMode::Command,
                    "debug".into(),
                    " Esc close".into(),
                )
            } else if overlays.top_modal().is_some() && !app.prefix_pending {
                (
                    InputMode::Command,
                    "overlay".into(),
                    " Esc close".into(),
                )
            } else if app.locked {
                (
                    InputMode::Type,
                    thing.clone(),
                    if narrow {
                        " locked\u{b7}^G unlock".into()
                    } else {
                        " locked: keys reserved for program\u{b7}^G unlock".into()
                    },
                )
            } else if app.handover(snap) && pin_down.is_none() {
                (
                    InputMode::Handover,
                    handover_writer_label(app, snap),
                    if narrow {
                        format!(" watch\u{b7}{pretty} o hand back")
                    } else {
                        format!(" agent writer\u{b7}watch only\u{b7}{pretty} o hand back\u{b7}?ask")
                    },
                )
            } else if app.prefix_pending {
                (
                    InputMode::Command,
                    thing.clone(),
                    if narrow {
                        format!(" {pretty} one key\u{b7}Esc\u{b7}?\u{b7}q quit")
                    } else {
                        format!(" {pretty} then one key\u{b7}Esc back\u{b7}? help\u{b7}q quit")
                    },
                )
            } else if app.first_run_hint && base_mode == InputMode::Command {
                // Exact first-run hint as the pill until
                // the first key/click (refs #525).
                (
                    InputMode::Command,
                    "i or click pane to type".into(),
                    if narrow {
                        format!(" j/k\u{b7}{pretty}?")
                    } else {
                        format!(" j/k select\u{b7}{pretty}? help")
                    },
                )
            } else if app.zoom.is_some() {
                (
                    base_mode,
                    thing.clone(),
                    if base_mode == InputMode::Command {
                        format!(" zoom\u{b7}{pretty} z back{type_route}")
                    } else {
                        format!(" zoom\u{b7}{pretty} z back\u{b7}{pretty} COMMAND")
                    },
                )
            } else if stack_active(app, snap) && app.focused() {
                let space_stack = app.space_stack.is_some();
                (
                    base_mode,
                    thing.clone(),
                    if narrow {
                        if base_mode == InputMode::Command {
                            if space_stack {
                                format!(" space stack\u{b7}i type\u{b7}{pretty} j/k\u{b7}~ exit")
                            } else {
                                format!(" stack\u{b7}i type\u{b7}{pretty} j/k\u{b7}Shift+s {}", if tab_stack_state(app) == StackState::All { "Unstack" } else { "Stack all" })
                            }
                        } else if space_stack {
                            format!(" space stack\u{b7}{pretty} j/k\u{b7}click out COMMAND, ~ exit")
                        } else {
                            format!(" stack\u{b7}{pretty} j/k\u{b7}Shift+s {}", if tab_stack_state(app) == StackState::All { "Unstack" } else { "Stack all" })
                        }
                    } else if base_mode == InputMode::Command {
                        if space_stack {
                            format!(
                                " space stack\u{b7}i or click title to type\u{b7}{pretty} j/k cycle\u{b7}~ exit"
                            )
                        } else {
                            format!(
                                " stack\u{b7}i or click title to type\u{b7}{pretty} j/k cycle\u{b7}{pretty} Shift+s {}",
                                if tab_stack_state(app) == StackState::All { "Unstack" } else { "Stack all" }
                            )
                        }
                    } else if space_stack {
                        format!(
                            " space stack\u{b7}{pretty} j/k cycle\u{b7}click title\u{b7}click out COMMAND, ~ exit"
                        )
                    } else {
                        format!(
                            " stack\u{b7}{pretty} j/k cycle\u{b7}click title\u{b7}{pretty} Shift+s {}",
                            if tab_stack_state(app) == StackState::All { "Unstack" } else { "Stack all" }
                        )
                    },
                )
            } else if app.typing(snap) {
                (
                    InputMode::Type,
                    smart_esc_thing(
                        snap.terminals.get(app.selected),
                        attach_grid.is_some_and(|g| g.alternate_screen()),
                    ),
                    if geo.status_bar.width < 70 {
                        format!(" raw\u{b7}{pretty} COMMAND")
                    } else if narrow {
                        if snap.live {
                            format!(" raw keys\u{b7}{pretty} COMMAND\u{b7}{pretty}?")
                        } else {
                            format!(" Enter echo (demo)\u{b7}{pretty} COMMAND")
                        }
                    } else if snap.live {
                        format!(
                            " raw keys\u{b7}Tab/Esc program\u{b7}{pretty} COMMAND\u{b7}click outside COMMAND\u{b7}{pretty}? help"
                        )
                    } else {
                        format!(
                            " Enter echo (demo only)\u{b7}{pretty} COMMAND\u{b7}click outside COMMAND\u{b7}{pretty}? help"
                        )
                    },
                )
            } else if app.focus_pane == FocusPane::Mod {
                (
                    InputMode::Command,
                    "mod".into(),
                    if narrow {
                        format!(" i type\u{b7}Tab pane\u{b7}{pretty}?")
                    } else {
                        format!(
                            " i or click pane to type\u{b7}Tab pane\u{b7}{pretty} hjkl focus\u{b7}{pretty}? help"
                        )
                    },
                )
            } else if app.focused() {
                (
                    InputMode::Command,
                    thing.clone(),
                    if pin_down.is_some() {
                        format!(" pane unavailable\u{b7}j/k\u{b7}{pretty}?")
                    } else if geo.status_bar.width < 70 {
                        format!(" i type\u{b7}j/k\u{b7}{pretty}?")
                    } else if narrow {
                        format!(" i or click pane to type\u{b7}j/k\u{b7}{pretty}?")
                    } else {
                        format!(
                            " i or click pane to type\u{b7}j/k select\u{b7}Tab focus\u{b7}{pretty}? help"
                        )
                    },
                )
            } else {
                (
                    InputMode::Command,
                    "sidebar".into(),
                    if app.selected_machine.is_some() {
                        if narrow {
                            " j/k\u{b7}Enter new\u{b7}y\u{b7}f\u{b7}m".into()
                    } else {
                        " j/k machine\u{b7}Enter new\u{b7}y copy\u{b7}f focus\u{b7}h/l fold\u{b7}m next".into()
                    }
                } else if geo.status_bar.width < 70 {                        format!(" i type\u{b7}j/k\u{b7}{pretty}?")
                } else if narrow {
                    format!(" i/Enter type\u{b7}j/k\u{b7}Tab focus\u{b7}{pretty}?")
                } else {                        format!(
                            " i type\u{b7}?ask\u{b7}/commands\u{b7}j/k\u{b7}{pretty}? help"
                        )
                    },
                )
            };
        let mode = mode_pill(pill_mode, &pill_thing);
        // Hover hint (refs #301): the chrome symbol under
        // the pointer names itself + its shortcut here,
        // until the x3 tooltip takes over (refs #486:
        // one hint source, never both).
        let hints = match if hover_tooltip.is_some() {
            None
        } else {
            app.hover_chrome
        }
        .and_then(|kind| {
            chrome_targets(f.area(), cfg, app, snap, layout)
                .into_iter()
                .find(|t| t.kind == kind)
        }) {
            Some(t) => format!(" {}\u{00b7}{}", t.label, t.hint),
            // Divider hover (refs #300): name the drag
            // where the pointer already is.
            None if app.hover_divider.is_some() => {
                " drag divider to resize panes\u{00b7}min 8x4".into()
            }
            // Space hover (refs #497): the row is the fish
            // label, the hint is the full path (machine
            // named when remote, never hidden).
            None => match app.pointer.and_then(|(x, y)| {
                let rows = windowed_sidebar_rows(
                    snap,
                    app,
                    sidebar_inner_height(&geo, app),
                );
                match pane_at(&geo, cfg, x, y, &rows, sidebar_title_rows(app)) {
                    Some((_, Some(SidebarHit::Space(i))))
                    | Some((_, Some(SidebarHit::SpaceMarker(i)))) => {
                        app.spaces(snap).get(i).and_then(|sp| {
                            sp.id.dir.as_ref().map(|dir| {
                                if sp.id.machine == "local" {
                                    format!(" {dir}")
                                } else {
                                    format!(" {}\u{00b7}{dir}", sp.id.machine)
                                }
                            })
                        })
                    }
                    _ => None,
                }
            }) {
                Some(full) => full,
                None => hints,
            },
        };
        // Compact detail: │ and · carry no padding spaces;
        // normal connected state earns no cells at all
        // (see status_detail).
        let detail = reach_pill(&app.reaches, snap, cfg).unwrap_or_else(|| status_detail(
            snap.live,
            snap.hc_missing,
            &snap.source,
            events_label,
            watcher.reloads,
            cfg.icons,
            last_action,
            watcher
                .last_error
                .as_ref()
                .map(|e| format!("mod error: {e}"))
                .or_else(|| watcher.adapter_warnings.first().cloned()),
            if layout.mod_shown() {
                watcher.timer_count()
            } else {
                0
            },
        ));
        let count = format!(
            "│{} term{}",
            snap.terminals.len(),
            if snap.terminals.len() == 1 { "" } else { "s" }
        );
        // herdr-cm indicator: fixed 3-cell slot at the right
        // edge, always reserved (segments fit into the rest),
        // so CM on/off never shifts the bar. Error only when
        // the docked watcher itself is herdr-cm — another
        // mod's error is never attributed to CM.
        let watcher_name = mod_short_name(&watcher.path);
        let cm = cm_state(
            cm_active(
                layout.mod_dock == ModDock::Hidden,
                layout.mod_name.as_deref(),
                &watcher_name,
                &overlays.names(),
            ),
            layout.mod_dock != ModDock::Hidden
                && cm_active(false, layout.mod_name.as_deref(), &watcher_name, &[])
                && watcher.last_error.is_some(),
            snap.live,
        );
        let cm_text = cm_indicator(cm, cfg.icons);
        // Selected-terminal status, icon+color+word, wide
        // bars only (#314: word where there is room; tight
        // bars keep sidebar/title icon+color + CM slot).
        // Demo/stale is labelled, never dressed as live.
        let status_seg = if geo.status_bar.width >= 110 {
            let (kind, word) = if !snap.live {
                (StatusKind::Demo, if snap.hc_missing { "no hc" } else { "demo" })
            } else if snap.stale {
                (StatusKind::Demo, "stale")
            } else {
                match snap
                    .terminals
                    .get(app.selected)
                    .and_then(|t| status_kind(t.status.as_deref()))
                {
                    Some(kind) => (kind, status_word(kind)),
                    None => (StatusKind::Unknown, status_word(StatusKind::Unknown)),
                }
            };
            Some((
                format!("│{} {}", status_symbol(kind, cfg.icons), word),
                status_segment_kind(kind),
            ))
        } else {
            None
        };
        // Pill fill: TYPE is vivid accent (keys go to
        // the program), COMMAND keeps the shown-space
        // identity colour (keys drive rtui).
        let pill_fill = if pill_mode == InputMode::Type || pill_mode == InputMode::Handover {
            color(&cfg.palette.accent)
        } else {
            current_space_color(app, snap, cfg)
        };
        let line = Line::from(
            fit_status_segments(
                status_line_segments(mode, hints, count, detail, status_seg, last_action.is_some()),
                (geo.status_bar.width as usize)
                    .saturating_sub(status_chrome_reserve(cfg, app, snap, layout, geo.status_bar.width)),
            )
                .into_iter()
                .map(|(text, kind)| {
                    let style = match kind {
                        0 => {
                            let fill = pill_fill;
                            Style::default()
                                .fg(fg_on(fill))
                                .bg(fill)
                                .add_modifier(Modifier::BOLD)
                        }
                        2 => Style::default().fg(color(&cfg.palette.dim)).bg(chrome),
                        3 => status_style(StatusKind::Working, cfg).bg(chrome),
                        4 => status_style(StatusKind::Blocked, cfg).bg(chrome),
                        5 => status_style(StatusKind::Idle, cfg).bg(chrome),
                        6 => status_style(StatusKind::Error, cfg).bg(chrome),
                        _ => Style::default()
                            .fg(color(&cfg.palette.foreground))
                            .bg(chrome),
                    };
                    Span::styled(text, style)
                })
                .collect::<Vec<_>>(),
        );
        f.render_widget(
            Paragraph::new(line).style(Style::default().bg(chrome)),
            geo.status_bar,
        );
        if geo.status_bar.width >= 4 {
            let slot = ratatui::layout::Rect {
                x: geo.status_bar.x + geo.status_bar.width - 3,
                width: 3,
                ..geo.status_bar
            };
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    cm_text,
                    cm_style(cm, cfg).bg(chrome),
                )))
                .style(Style::default().bg(chrome)),
                slot,
            );
            // CM hover/press (refs #301): the slot itself
            // is a target (click opens the menu).
            if app.hover_chrome == Some(ChromeKind::Cm)
                || app.pressed_chrome == Some(ChromeKind::Cm)
            {
                let bg = if app.pressed_chrome == Some(ChromeKind::Cm) {
                    color(&cfg.palette.accent)
                } else {
                    chrome_halo(ChromeKind::Cm, cfg)
                };
                for dx in 0..3 {
                    f.buffer_mut()[(slot.x + dx, slot.y)].set_bg(bg);
                }
            }
        }
        // Mod badge (refs #355): left of the icon cluster,
        // semantic color / accent pill; hover + press
        // backgrounds like CM. Rendered in every click_bar
        // mode — off only removes the click target.
        if let (Some(badge), Some((x, cells, display))) = (
            &app.badge,
            badge_layout(cfg, app, snap, layout, geo.status_bar.width),
        ) {
            let slot = ratatui::layout::Rect {
                x: geo.status_bar.x + x as u16,
                width: cells as u16,
                ..geo.status_bar
            };
            // Semantic glyphs sit on the chrome bg; the
            // accent pill keeps its own bg.
            let mut style = badge_style(&badge.text, cfg);
            if badge_kind(&badge.text).is_some() {
                style = style.bg(chrome);
            }
            if app.pressed_chrome == Some(ChromeKind::ModBadge) {
                let accent = color(&cfg.palette.accent);
                style = Style::default()
                    .fg(fg_on(accent))
                    .bg(accent)
                    .add_modifier(Modifier::BOLD);
            } else if app.hover_chrome == Some(ChromeKind::ModBadge) {
                style = style.bg(chrome_halo(ChromeKind::ModBadge, cfg));
                if badge_kind(&badge.text).is_none() {
                    style = style.fg(color(&cfg.palette.accent));
                }
            }
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(display, style)))
                    .style(Style::default().bg(chrome)),
                slot,
            );
        }
        // Pinned mod buttons (refs #557): left of the
        // menu cluster, icon+badge, no brackets. Colour:
        // warning amber/red wins, active+shown accent
        // pill, active+hidden accent text, inactive dim;
        // hover halo / press accent like other chrome.
        // Rendered in every click_bar mode.
        for button in pinned_layout(cfg, app, geo.status_bar.width) {
            let kind = match button.idx {
                Some(idx) => ChromeKind::PinnedMod(idx),
                None => ChromeKind::PinnedOverflow,
            };
            let accent = color(&cfg.palette.accent);
            let mut style = match button.idx {
                Some(idx) => {
                    let pinned = &cfg.pinned_mods[idx];
                    if pinned_warning(app, pinned) {
                        status_style(StatusKind::Blocked, cfg)
                            .bg(chrome)
                            .add_modifier(Modifier::BOLD)
                    } else if app.pinned_active.as_deref() == Some(pinned.name.as_str())
                        && app.pinned_visible
                    {
                        Style::default()
                            .fg(fg_on(accent))
                            .bg(accent)
                            .add_modifier(Modifier::BOLD)
                    } else if app.pinned_active.as_deref() == Some(pinned.name.as_str()) {
                        Style::default().fg(accent).bg(chrome)
                    } else {
                        Style::default()
                            .fg(blend_color(accent, color(&cfg.palette.dim), 0.45))
                            .bg(chrome)
                    }
                }
                None => Style::default().fg(color(&cfg.palette.dim)).bg(chrome),
            };
            if app.pressed_chrome == Some(kind) {
                style = Style::default()
                    .fg(fg_on(accent))
                    .bg(accent)
                    .add_modifier(Modifier::BOLD);
            } else if app.hover_chrome == Some(kind) {
                style = style.bg(chrome_halo(kind, cfg));
            }
            let slot = ratatui::layout::Rect {
                x: geo.status_bar.x + button.x as u16,
                width: button.cells as u16,
                ..geo.status_bar
            };
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(button.text, style)))
                    .style(Style::default().bg(chrome)),
                slot,
            );
        }
        // Dir/project badge door (refs #576/#582): accent
        // text on chrome (a door, not yet open — the shown
        // dock earns the pill), warning amber when the mod
        // is missing/refused, dim when a project mod was
        // denied (badge stays but quiet); hover halo /
        // press accent like pinned buttons. Rendered in
        // every click_bar mode.
        if let Some((x, cells, text, door)) =
            door_layout(cfg, app, snap, layout, geo.status_bar.width)
        {
            let kind = door.kind();
            let accent = color(&cfg.palette.accent);
            let (warning, quiet) = match door {
                BadgeDoor::Dir(idx) => (cfg.dir_mods[idx].missing(), false),
                BadgeDoor::Project(idx) => {
                    let found = project_mods_here(cfg, app, snap);
                    match found.mods.get(idx) {
                        Some(m) => (
                            m.error.is_some(),
                            m.trust == config::ProjectTrust::Denied,
                        ),
                        None => (true, false),
                    }
                }
                BadgeDoor::ProjectError => (true, false),
            };
            let mut style = if warning {
                status_style(StatusKind::Blocked, cfg)
                    .bg(chrome)
                    .add_modifier(Modifier::BOLD)
            } else if quiet {
                Style::default().fg(color(&cfg.palette.dim)).bg(chrome)
            } else {
                Style::default().fg(accent).bg(chrome)
                    .add_modifier(Modifier::BOLD)
            };
            if app.pressed_chrome == Some(kind) {
                style = Style::default()
                    .fg(fg_on(accent))
                    .bg(accent)
                    .add_modifier(Modifier::BOLD);
            } else if app.hover_chrome == Some(kind) {
                style = style.bg(chrome_halo(kind, cfg));
            }
            let slot = ratatui::layout::Rect {
                x: geo.status_bar.x + x as u16,
                width: cells as u16,
                ..geo.status_bar
            };
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(text, style)))
                    .style(Style::default().bg(chrome)),
                slot,
            );
        }
        // Status-bar chrome icons (refs #446): ≡ + ◀ touch
        // left of the CM slot, colour = clickable.
        let targets: Vec<ChromeTarget> = chrome_targets(f.area(), cfg, app, snap, layout)
            .into_iter()
            .filter(|t| {
                t.y == geo.status_bar.y
                    && matches!(
                        t.kind,
                        ChromeKind::Menu
                            | ChromeKind::Help
                            | ChromeKind::Refresh
                            | ChromeKind::ModPicker
                            | ChromeKind::ToggleSidebar
                    )
            })
            .collect();
        stamp_chrome(f, &targets, app, cfg, chrome);
    }
    // Needs-you / next-action strips (#398): reserved
    // rows above the status bar (geometry already shrank
    // the pane); drawn only while showing.
    {
        let chrome = color(&cfg.palette.chrome);
        for (i, (text, needs_you)) in strips.iter().enumerate() {
            let y = geo.strips.y + i as u16;
            if y >= geo.strips.y + geo.strips.height {
                break;
            }
            let style = if *needs_you {
                pulse_style(
                    status_style(StatusKind::Blocked, cfg)
                        .bg(chrome)
                        .add_modifier(Modifier::BOLD),
                    cfg,
                    true,
                )
            } else {
                Style::default().fg(color(&cfg.palette.foreground)).bg(chrome)
            };
            let area = ratatui::layout::Rect {
                x: geo.strips.x,
                y,
                width: geo.strips.width,
                height: 1,
            };
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    ellipsize(text, area.width as usize),
                    style,
                )))
                .style(Style::default().bg(chrome)),
                area,
            );
        }
    }
    // ≡ menu (refs #301) above panes/bars, below
    // help/picker (mutually exclusive in practice).
    draw_guest(f, cfg, app, pane_area);
    draw_menu(f, cfg, app, snap, layout);
    draw_context_menu(f, cfg, app, snap, layout);
    if let Some((move_mode, sel)) = app.pane_picker {
        let rows = app.pane_picker_rows(snap);
        let mut lines = vec![Line::from(if move_mode { " move pane to tab" } else { " add pane" })];
        for (i, row) in rows.iter().enumerate() {
            lines.push(Line::from(format!(" {} {row}", if i == sel { ">" } else { " " })));
        }
        let rect = menu_rect(f.area(), lines.len());
        let block = Block::default().borders(Borders::ALL)
            .title(if move_mode { " move " } else { " add pane " })
            .style(Style::default().fg(color(&cfg.palette.foreground)).bg(color(&cfg.palette.chrome)));
        f.render_widget(Clear, rect);
        f.render_widget(Paragraph::new(lines).block(block), rect);
    }
    if let Some(ghost) = &app.drag_ghost {
        let rect = menu_rect(f.area(), 1);
        f.render_widget(Clear, rect);
        f.render_widget(Paragraph::new(vec![Line::from(format!(" {ghost}"))])
            .block(Block::default().borders(Borders::ALL).title(" drag ")
                .style(Style::default().fg(color(&cfg.palette.foreground)).bg(color(&cfg.palette.chrome)))), rect);
    }
    draw_name_picker(f, cfg, app, snap);
    if let Some((idx, dies, survives)) = &app.close_warn {
        let name = app.tabs.get(*idx).map(|t| t.name.clone()).unwrap_or_default();
        let lines = vec![
            Line::from(format!(" close tab {name}?")),
            Line::from(format!(" dies: {}", if dies.is_empty() { "-".into() } else { dies.join(", ") })),
            Line::from(format!(" survives (shared): {}", if survives.is_empty() { "-".into() } else { survives.join(", ") })),
            Line::from(" [Cancel]  y = close + kill unshared"),
        ];
        let rect = menu_rect(f.area(), lines.len());
        let block = Block::default().borders(Borders::ALL)
            .title(" close tab ")
            .style(Style::default().fg(color(&cfg.palette.foreground)).bg(color(&cfg.palette.chrome)));
        f.render_widget(Clear, rect);
        f.render_widget(Paragraph::new(lines).block(block), rect);
    }
    draw_sharing_dialog(f, cfg, app);
    draw_debug(f, cfg, app, snap, watcher, events_label, last_action, layout);
    if let Some(sel) = selection.filter(|s| s.is_drag()) {
        highlight_selection(f.buffer_mut(), sel);
    }
    // Mod overlays (#192) over the panes; built-in help /
    // picker still draw above them.
    overlays.draw(f, cfg, images, cell_px);
    if which_key_visible(app, cfg, std::time::Instant::now()) {
        draw_which_key(f, cfg, app, snap, watcher);
    }
    // Click ripple (refs #486 A+C): one expanding ring
    // from the clicked cell, fading by step, bg only on
    // blank/border cells. Gone after ~350 ms.
    if let Some((kind, cx, cy, step)) =
        ripple_step(app, cfg, std::time::Instant::now())
    {
        let vivid = chrome_vivid(kind, cfg);
        let tint = blend_color(
            color(&cfg.palette.selection),
            vivid,
            [0.45, 0.65, 0.85][step as usize],
        );
        let r = i32::from(step) + 1;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let x = i32::from(cx) + dx;
                let y = i32::from(cy) + dy;
                if x >= 0 && y >= 0 {
                    paint_halo_cell(f, x as u16, y as u16, tint);
                }
            }
        }
    }
    // x3 hover tooltip (refs #486): over panes/bars/
    // selection/mod overlays, below help/picker. Real
    // x3 pixels only with an uploaded kitty image.
    if let Some(target) = &hover_tooltip {
        draw_hover_tooltip(f, cfg, target, images.tooltip);
    }
    draw_ask_line(f, cfg, app, snap);
    // Help overlay last: over panes, bars and selection (#152).
    if let Some(lines) = &app.help {
        draw_help(f, cfg, lines, app.help_scroll);
    }
    draw_config_panel(f, cfg, app);
    // Mod picker overlay (#175): modal over everything.
    if let Some(picker) = &app.picker {
        draw_picker(
            f,
            cfg,
            picker,
            &mod_short_name(&watcher.path),
            &overlays.names(),
        );
    }
    // Trust prompt (refs #582): modal over everything;
    // no project code has run while it is up.
    draw_trust_prompt(f, cfg, app);
    selection_wrap
}

