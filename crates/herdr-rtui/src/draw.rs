//! Draw surfaces (split slice 8, refs #653): chrome
//! stamping, hover tooltip, sharing dialog, guest,
//! name picker, trust prompt and menu panels first;
//! status-line/help/which-key/debug and the main
//! `draw()` append in following slices. Moved
//! verbatim from `main.rs`; visibility widened to
//! `pub(crate)` only where the compiler required it.

use crate::{config, hc, App, Frame};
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
