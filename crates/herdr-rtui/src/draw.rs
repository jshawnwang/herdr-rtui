//! Draw surfaces (split slice 8, refs #653): chrome
//! stamping, hover tooltip, sharing dialog, guest,
//! name picker, trust prompt and menu panels first;
//! status-line/help/which-key/debug and the main
//! `draw()` append in following slices. Moved
//! verbatim from `main.rs`; visibility widened to
//! `pub(crate)` only where the compiler required it.

use crate::{config, hc, App, Frame};
use crate::{FocusPane, HelpSection, InputMode, ModWatcher, Path, PathBuf, VERSION, agent_marker, char_width, chord_label, mod_graphics, pane_title_name, prefix_label, prefix_short_label, selected_pane_inner, space_color_hex, space_color_hex_id, terminal_machine_id};
use crate::{Block, Borders, ChromeKind, ChromeTarget, Clear, Color, Duration, HOVER_GRACE_MS, HoverPhase, LayoutState, Line, Modifier, Paragraph, RenameTarget, Span, StatusKind, Style, badge_display, blend_color, chrome_glyph, chrome_halo, chrome_hover_glyph, chrome_targets, chrome_vivid, color, dir_badge_text, display_width, ellipsize, fg_on, hover_phase, menu_items, menu_rect, pinned_button_text, project_badge_text, project_mods_here, sharing, status_style};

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
        || app.help.is_some()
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
        ChromeKind::PinTab(_) | ChromeKind::FlagTab(_) => {
            if cfg.icons == config::IconSet::Ascii {
                "*".into()
            } else {
                "\u{2691}".into()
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
        ChromeKind::StackPane(_) => "stack",
        ChromeKind::PinPane(_) | ChromeKind::PinTab(_)
        | ChromeKind::FlagTab(_) => "pin",
        ChromeKind::ToggleSidebar => "sidebar",
        ChromeKind::ModPicker | ChromeKind::DirMod(_) | ChromeKind::ProjectMod(_) => "mod-picker",
        ChromeKind::Menu => "menu",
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
        lan,
        label,
        ..
    }) = app.sharing.dialog.clone()
    else {
        return "share: no dialog".into();
    };
    if hc::is_pending_address(&terminal) {
        return "share: shell still starting \u{2014} share it once it is ready".into();
    }
    let params = serde_json::json!({
        "terminal": terminal, "mode": mode, "ttl_seconds": ttl_secs,
        "label": label, "lan": lan,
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
    if rect.width < 16 || rect.height < 3 {
        return;
    }
    let accent = color(&cfg.palette.accent);
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let sel_style = Style::default()
        .fg(accent)
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let inner_w = rect.width.saturating_sub(2) as usize;
    let lines: Vec<Line> = items
        .iter()
        .enumerate()
        .map(|(i, (label, hint, kind, enabled))| {
            // Badge row glyph is the badge itself (#355).
            let glyph = if let ChromeKind::PinnedMod(idx) = kind {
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
        .title(format!(
            " {} menu ",
            chrome_glyph(ChromeKind::Menu, cfg, cfg.sidebar_visible)
        ))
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
        "?ask agent (@ pick; {} = agent pane, colour = which agent, word = status) \u{b7} /commands Agent handover/helper, rtui split/name/help",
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
                        e("/", "/", "commands picker (Agent first: handover; rtui split/name/help)", ""),
                    ],
                ),
                g(
                    "@ in ask line",
                    "@ files/agents/spaces/panes/machines \u{b7} Up/Down wrap \u{b7} Tab/Enter chip \u{b7} click \u{b7} Esc cancel",
                    &[],
                ),
                g(
                    "~ / click space name",
                    "space stack: that space's panes as titles, one expanded (~ again exits; TYPE ~ is program's; icon folds only)",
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
                    "select terminal COMMAND (navigation stays COMMAND)",
                    &[
                        e("j", "j", "select next terminal COMMAND", "select_next"),
                        e("k", "k", "select previous terminal COMMAND", "select_prev"),
                        e("down", "Down", "select next terminal COMMAND", "select_next"),
                        e("up", "Up", "select previous terminal COMMAND", "select_prev"),
                    ],
                ),
                g(
                    "h/l or Left/Right",
                    "fold / unfold space or selected machine (sidebar)",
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
                    "switch tab by number (pins/tabs; main unnumbered right; active tab restores its layout, refs #639)",
                    &[e("alt+1", "Alt+1..9", "switch tab by number / restore active layout", "")],
                ),
                g(
                    "Alt+Down/Up",
                    "stacked pane next/prev COMMAND (TYPE, stack off: program's)",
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
                    "new pane/tab lands TYPE / close lands COMMAND",
                    &[
                        e(
                            "prefix+c",
                            "c",
                            "new pane in stack / new tab (stack off)",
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
                    "split beside/below lands TYPE \u{b7} tree, no limit, follows pane to its tab",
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
                    "stack on/off (default on; j/k cycle, click title)",
                    &[e(
                        "prefix+shift+s",
                        "Shift+s",
                        "stack toggle",
                        "stack_toggle",
                    )],
                ),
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
                    "click row",
                    "pane select COMMAND; space name stacks its panes; double-click space renames; marker folds only",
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
    cfg.which_key && app.prefix_pending && app.picker.is_none() && app.help.is_none()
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
        || app.picker.is_some() || app.help.is_some()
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
