//! Chrome: clickable chrome kinds/targets, codemode
//! indicator, mod badges, pinned/dir/project doors,
//! menu items and hover timing.
//!
//! Principle: UI (primary), Agent communication (secondary), Mods fit the layout (secondary).
//! Class: identity.
//! Boundary: clickable chrome targets, badges and doors; colour marks clickable, hover names the action.
//! Stock upstream: works — rtui chrome only.

use crate::{config, hc, App};
use crate::{Borders, Color, FocusPane, HOVER_TOOLTIP_DELAY_MS, LayoutState, MERGED_CLUSTER_W, Modifier, SidebarRow, SpaceId, SplitDir, StackState, StatusKind, Style, blend_color, brand_width, char_width, color, display_width, fg_on, is_main_tab, machine_nodes, merged_cluster_x, main_identity_parts, outer_borders, pane_at, pane_geometry, pane_geometry_strips, prefix_label, prefix_short_label, sidebar_inner_height, sidebar_title_rows, sidebar_zones, SidebarHit, split_click_index, split_refusal, stack_active, stack_icon_glyph, stack_toggle_label, tab_stack_state, status_style, status_symbol, strip_rows_len, tab_bar_right_len, tab_bar_layout, tab_suffix_w, tab_full_name, tab_labels_snap, tab_number, terminal_dir, terminal_machine_id, trust_prompt_rect, visible_panes, windowed_sidebar_rows, zoomed_geometry_strips};
use std::time::Duration;

/// M1 mouse-clickable chrome target (refs #301). One kind
/// per visible symbol; pane kinds carry the terminal index
/// of the pane they sit on, so split/zoom/close act on the
/// clicked pane, never only the focused one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChromeKind {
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
    /// Tab label (refs #402/#646): hover names the
    /// full tab (never folded/ellipsized, dead tabs
    /// say unavailable), click switches to it — or
    /// restores its layout when already active.
    PinTab(usize),
    /// Tab-bar `+N` overflow marker (refs #646):
    /// click opens the ≡ menu, which lists every tab
    /// as a switch row (tabs past 9 live there).
    TabOverflow,
    /// Short pane-id (refs #446): pane header in
    /// split/zoom, the t-id inside the main identity
    /// in the merged row (refs #627). Click copies
    /// full `host\u{b7}pane-id`, never selects.
    CopyPaneId(usize),
    ClosePane(usize),
    /// Sidebar unavailable-row `×` (refs #638): one
    /// cell at the row's right edge, shown when the
    /// row is selected or hovered. Click closes /
    /// removes that pane only, never the tab.
    CloseUnavailable(usize),
    /// Menu-only: remove every unavailable slot from
    /// every non-pin layout in one action (refs
    /// #754); row label carries the `?N` count.
    RemoveAllUnavailable,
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
    /// Share this tab/layout (refs #735).
    ShareTab,
    /// Join a shared pane by invite (menu row).
    JoinShare,
    /// Live shares list/revoke/extend (menu row).
    SharesList,
    /// Menu-only web dashboard rows (refs #782): open in
    /// browser / copy token link / rotate token / stop
    /// daemon. Actual URL rides the row hint.
    WebOpen,
    WebCopyLink,
    WebRotate,
    WebStopDaemon,
    /// Menu-only desktop HUD runtime switch (refs
    /// #849): same daemon-owned state as HUD Stop and
    /// the web card; disabled + named on thin/Android
    /// builds and under --no-desktop.
    DesktopSwitch,
    /// Menu-only modal TYPE (refs #525).
    ModeType,
    /// Menu-only modal COMMAND (refs #525).
    ModeCommand,
    /// Menu-only HANDOVER toggle (refs #525).
    Handover,
    /// Context menu only (refs #780): TYPE in this
    /// pane, selecting it as part of the chosen action.
    TypePane(usize),
    /// Context menu only (refs #780): remove this tab
    /// only (panes keep running), clicked tab, not
    /// necessarily the active one.
    RemoveTabOnlyAt(usize),
    /// Context menu only (refs #780): open this space
    /// (index into `app.spaces(snap)`).
    SpaceOpen(usize),
    /// Context menu only (refs #780): stack view of
    /// this space.
    SpaceStackView(usize),
    /// Context menu only (refs #780): rename this space.
    RenameSpaceAt(usize),
    /// Context menu only (refs #780): bookmark /
    /// remove bookmark for this space.
    BookmarkSpaceAt(usize),
    /// Sidebar branch row name (refs #768): hover
    /// vivid + tooltip names the door; click stacks
    /// that worktree's panes. (space idx, group idx)
    SidebarGroup(usize, usize),
    /// Sidebar summary-count cluster (refs #768):
    /// click expands/re-collapses plain panes in
    /// place. (space idx, group idx or None)
    SidebarCounts(usize, Option<usize>),
}

/// Which mod session owns the status-bar badge (#355).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BadgeOwner {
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
pub(crate) struct ModBadge {
    pub(crate) text: String,
    pub(crate) owner: BadgeOwner,
    pub(crate) mod_name: String,
    pub(crate) hotkey: Option<String>,
}

/// DBG overlay state (refs #470): session-only, zero
/// cells while closed. Counters are measured, never
/// faked: reconnects count feed drops, last event is
/// the last `Changed` type + when, frame ms is an EMA
/// of real `terminal.draw` time, draws/s counts real
/// draws in the last second (event-driven loop, so an
/// idle TUI honestly reads low, never a fake 60).
#[derive(Debug, Default)]
pub(crate) struct DebugState {
    pub(crate) open: bool,
    pub(crate) reconnects: u64,
    pub(crate) last_event: Option<(String, std::time::Instant)>,
    pub(crate) frame_ms: Option<f32>,
    draws: std::collections::VecDeque<std::time::Instant>,
    /// Last drawn panel rect, for click-outside.
    pub(crate) rect: std::cell::Cell<Option<ratatui::layout::Rect>>,
}

impl DebugState {
    pub(crate) fn note_draw(&mut self, started: std::time::Instant, dur: Duration) {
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
    pub(crate) fn draws_per_sec(&self, now: std::time::Instant) -> usize {
        self.draws
            .iter()
            .filter(|t| now.duration_since(**t) <= Duration::from_secs(1))
            .count()
    }
}

/// herdr-cm (CodeMode) bottom-status indicator: a fixed
/// 3-cell slot (`CM` + one status symbol) at the right edge
/// of the status bar, always reserved so on/off never shifts
/// the rest of the bar. TUI space is expensive — no words,
/// color + shape carry the state. Job counts are not
/// host-visible, so none are shown (never faked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CmState {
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
pub(crate) static CM_HANDOVER: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(0);

pub(crate) fn cm_state(active: bool, mod_error: bool, hc_live: bool) -> CmState {
    cm_state_handover(
        active,
        mod_error,
        hc_live,
        CM_HANDOVER.load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub(crate) fn cm_state_handover(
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
pub(crate) fn cm_acknowledge() {
    let _ = CM_HANDOVER.compare_exchange(
        2,
        0,
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
    );
}

pub(crate) fn cm_active(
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
pub(crate) fn cm_indicator(state: CmState, icons: config::IconSet) -> String {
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

pub(crate) fn cm_style(state: CmState, cfg: &config::Config) -> Style {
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
pub(crate) const BADGE_MAX_CELLS: usize = 4;

/// Sanitize badge text: control chars (incl. newlines)
/// stripped, ends trimmed, capped at `BADGE_MAX_CELLS`
/// display cells (width-aware: CJK/emoji count 2, a char
/// that would overflow the cap is dropped). Empty after
/// cleaning = clear (`None`). Never panics on bad input.
pub(crate) fn sanitize_badge(text: &str) -> Option<String> {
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
pub(crate) fn badge_display(text: &str, icons: config::IconSet) -> String {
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
pub(crate) fn badge_kind(text: &str) -> Option<StatusKind> {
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
pub(crate) fn badge_style(text: &str, cfg: &config::Config) -> Style {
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
pub(crate) fn badge_layout(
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
pub(crate) fn badge_owner_alive(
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
pub(crate) enum BadgeClick {
    /// Focus the docked mod pane.
    FocusDock,
    /// Raise this overlay to the top.
    RaiseOverlay(String),
    /// Owner has no pane to focus (place=none) or is gone;
    /// the string is the honest status feedback.
    Feedback(String),
}

pub(crate) fn badge_click(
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
pub(crate) fn badge_hint(badge: &ModBadge, cfg: &config::Config) -> String {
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
pub(crate) fn apply_set_badge(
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
pub(crate) fn pinned_button_text(cfg: &config::Config, app: &App, pinned: &config::PinnedMod) -> String {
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
pub(crate) fn pinned_warning(app: &App, pinned: &config::PinnedMod) -> bool {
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
pub(crate) struct PinnedButton {
    pub(crate) idx: Option<usize>,
    pub(crate) x: usize,
    pub(crate) cells: usize,
    pub(crate) text: String,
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
pub(crate) fn pinned_layout(cfg: &config::Config, app: &App, width: u16) -> Vec<PinnedButton> {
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
pub(crate) fn pinned_overflow_names(cfg: &config::Config, app: &App, width: u16) -> Vec<String> {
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
pub(crate) fn pinned_hint(cfg: &config::Config, app: &App, idx: usize) -> String {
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
pub(crate) fn dir_mod_matches(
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
pub(crate) fn dir_badge_winner(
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
pub(crate) fn dir_badge_text(cfg: &config::Config, entry: &config::DirMod) -> String {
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
pub(crate) fn project_mods_here(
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
pub(crate) fn project_mods_refresh(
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
/// mods\[0\] badges — discovery orders primaries first
/// (refs #598), then by name — unless it is already the
/// shown dock. A refused/denied primary is still
/// mods\[0\]: honest badge, no fall-through. A
/// discovery-level refusal badges as a warning door so
/// it is never silent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BadgeDoor {
    Dir(usize),
    Project(usize),
    ProjectError,
}

impl BadgeDoor {
    pub(crate) fn kind(self) -> ChromeKind {
        match self {
            BadgeDoor::Dir(idx) => ChromeKind::DirMod(idx),
            BadgeDoor::Project(idx) => ChromeKind::ProjectMod(idx),
            BadgeDoor::ProjectError => ChromeKind::ProjectMod(usize::MAX),
        }
    }
}

pub(crate) fn badge_door(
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
pub(crate) fn project_badge_text(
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

pub(crate) fn door_text(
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
pub(crate) fn door_layout(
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
pub(crate) fn dir_badge_layout(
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
pub(crate) fn dir_hint(cfg: &config::Config, idx: usize) -> String {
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
pub(crate) fn dir_door_claimed(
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
pub(crate) fn project_hint(cfg: &config::Config, entry: &config::ProjectMod) -> String {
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

/// One visible M1 chrome symbol (refs #301): a single
/// cell (report-issue text is wider), its label + shortcut
/// hint for hover, and whether it can act right now.
/// Computed once from the same geometry draw uses, shared
/// by draw and mouse hit-testing so they never disagree.
#[derive(Debug, Clone)]
pub(crate) struct ChromeTarget {
    pub(crate) kind: ChromeKind,
    pub(crate) x: u16,
    pub(crate) y: u16,
    pub(crate) w: u16,
    /// Display glyph(s): one cell for chrome symbols, up
    /// to 4 cells for the mod badge (dynamic text, #355).
    pub(crate) glyph: String,
    pub(crate) label: String,
    pub(crate) hint: String,
    pub(crate) enabled: bool,
}

/// Compact chrome: configured, or forced by a narrow frame
/// (refresh/zoom drop into the ≡ menu, refs #301).
pub(crate) fn chrome_compact(cfg: &config::Config, width: u16) -> bool {
    cfg.click_bar == config::ClickBar::Compact || width < 80
}

pub(crate) fn chrome_glyph(kind: ChromeKind, cfg: &config::Config, sidebar_visible: bool) -> &'static str {
    let ascii = cfg.icons == config::IconSet::Ascii;
    match kind {
        ChromeKind::NewTab => "+",
        ChromeKind::NewStackPane(_) | ChromeKind::NewSpace => "+",
        ChromeKind::RenameSpace | ChromeKind::RenameSpaceAt(_) => if ascii { "e" } else { "\u{270e}" },
        ChromeKind::BookmarkSpace | ChromeKind::BookmarkSpaceAt(_) => if ascii { "*" } else { "\u{2605}" },
        ChromeKind::RemoveTabOnly | ChromeKind::RemoveTabOnlyAt(_) => if ascii { "x" } else { "\u{00d7}" },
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
        ChromeKind::StackPane(_) | ChromeKind::SpaceStackView(_) => {
            if ascii { "S" } else { "\u{25a4}" }
        }
        // Flag only on current/focused pane
        // header, click pin/unpin; pin tab hover glyph-free.
        ChromeKind::PinPane(_) | ChromeKind::FlagTab(_) => {
            if ascii { "*" } else { "\u{2691}" }
        }
        ChromeKind::PinTab(_) | ChromeKind::TabOverflow | ChromeKind::CopyPaneId(_)
        | ChromeKind::SidebarGroup(..) | ChromeKind::SidebarCounts(..) => "",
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
        | ChromeKind::RemoveAllUnavailable
        | ChromeKind::TypePane(_)
        | ChromeKind::SpaceOpen(_)
        | ChromeKind::WebOpen
        | ChromeKind::WebCopyLink
        | ChromeKind::WebRotate
        | ChromeKind::WebStopDaemon
        | ChromeKind::DesktopSwitch
        | ChromeKind::Quit => "",
        ChromeKind::SharePane(_) | ChromeKind::ShareTab | ChromeKind::JoinShare | ChromeKind::SharesList => {
            if ascii { "S" } else { "\u{2197}" }
        }
    }
}

/// Short pane-id: hc address is already tiny (`t7`,
/// remote `box/t3` -> `t3`); verified on real hc 0.1.23
/// that a prefix (`t`) does NOT resolve, so never
/// truncate further.
pub(crate) fn pane_short_id(address: &str) -> &str {
    address.rsplit('/').next().unwrap_or(address)
}

/// Full copy identity `host\u{b7}pane-id` (display form;
/// hc itself resolves `t7` / `box/t3`, not this label).
pub(crate) fn pane_copy_id(snap: &hc::Snapshot, t: &hc::Entry) -> String {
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
pub(crate) fn pane_title_name(t: &hc::Entry) -> &str {
    t.label
        .strip_prefix(&format!("{} ", t.address))
        .unwrap_or(&t.label)
}

pub(crate) fn chrome_targets(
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
    // main identity left of the fixed merged icon
    // cluster at the right edge (refs #487/#627),
    // tab close × inside pin/other tabs.
    let cluster_x = merged_cluster_x(&geo, cfg, app, snap);
    // Merged identity carries the copy target in its
    // t-id (refs #627); the pane loop then adds no
    // standalone center pane-id.
    let mut merged_identity_shown = false;
    if cfg.show_tab_bar && app.zoom.is_none() {
        let right_len = tab_bar_right_len(snap, cfg);
        // One layout for draw/targets/hit-test, suffix
        // cells reserved (refs #646).
        let suffix_w = tab_suffix_w(app, snap, cfg.icons, cluster_x);
        let bar = tab_bar_layout(
            frame.width,
            app,
            right_len,
            Some(snap),
            cluster_x,
            true,
            cfg.icons,
            suffix_w,
        );
        let regions = &bar.regions;
        let labels = tab_labels_snap(app, Some(snap), cfg.icons);
        for (x0, x1, i) in regions {
            // Hover parity (refs #646): every visible
            // tab hovers its full name — ellipsized,
            // folded, active flagged, inactive plain
            // and dead tabs alike. Hint names a route
            // that exists: Alt+1..9 only, tabs past 9
            // and main point at the ≡ menu rows.
            let hint = if *i == app.active_tab {
                if is_main_tab(app, *i) {
                    "main tab".to_string()
                } else {
                    "already active \u{b7} click restores layout".to_string()
                }
            } else {
                match tab_number(app, *i) {
                    Some(n) if n <= 9 => format!("Alt+{n}"),
                    Some(_) => "\u{2261} menu lists every tab".to_string(),
                    None => "main tab \u{b7} \u{2261} menu".to_string(),
                }
            };
            out.push(ChromeTarget {
                kind: ChromeKind::PinTab(*i),
                x: *x0,
                y: geo.tab_bar.y,
                w: x1.saturating_sub(*x0),
                glyph: String::new(),
                label: tab_full_name(app, *i, Some(snap)),
                hint,
                enabled: true,
            });
            // Close × only in a cell the label reserved
            // for it (refs #646): the space before `╮`
            // on a caps label, a trailing space on a
            // plain label — and only when the region
            // did not cap the label. Folded flagged/pin
            // (`10b·4p`, `1lc·4p`), main identity and
            // capped labels get no ×: it would stamp
            // over name cells (`…clau×╮`, `10b·×p`).
            // Those tabs close via ≡ menu / prefix+x
            // after switching, like folded pins always
            // have.
            let label = &labels[*i];
            let region_w = x1.saturating_sub(*x0) as usize;
            let reserved = region_w == display_width(label)
                && (label.ends_with(" \u{256e}") || label.ends_with("  "));
            if region_w >= 6 && reserved && !is_main_tab(app, *i) {
                push!(
                    ChromeKind::CloseTab(*i),
                    x1 - 2,
                    geo.tab_bar.y,
                    "close tab",
                    if app.tabs.len() > 1 {
                        format!("{prefix} x closes pane/tab")
                    } else {
                        "last tab \u{2014} cannot close".into()
                    },
                    app.tabs.len() > 1,
                );
            }
        }
        // `+N` overflow marker (refs #646): hover says
        // how many tabs are windowed out, click opens
        // the ≡ menu tab rows. Pushed after tab hovers
        // so its cells win; glyph empty, draw owns +N.
        if let Some((mx0, mx1, hidden)) = bar.overflow {
            out.push(ChromeTarget {
                kind: ChromeKind::TabOverflow,
                x: mx0,
                y: geo.tab_bar.y,
                w: mx1.saturating_sub(mx0),
                glyph: String::new(),
                label: format!(
                    "+{hidden} more tab{}",
                    if hidden == 1 { "" } else { "s" }
                ),
                hint: "click: \u{2261} menu lists every tab".into(),
                enabled: true,
            });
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
        // pins come and go. It must not slide under
        // the main identity or the fixed cluster.
        if !app.tabs.is_empty() {
            let plus_x = brand_width(true) as u16;
            let main_x0 = regions
                .iter()
                .find(|(_, _, i)| is_main_tab(app, *i))
                .map(|(mx0, _, _)| *mx0);
            let limit = [cluster_x.map(|cx| cx as u16), main_x0]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or(frame.width.saturating_sub(right_len as u16));
            if plus_x + 1 < limit {
                // #723: `+` is always a real tab;
                // prefix+c never makes a tab.
                let hint = "menu: new tab".to_string();
                push!(ChromeKind::NewTab, plus_x, geo.tab_bar.y, "new tab", hint, true);
            }
        }
        // Main identity t-id copy target (refs #627):
        // clicking `t81` in `t81·local·shell` copies
        // `local·t81`; hover says so. Pushed after the
        // main-tab hover target so the t-id cells win
        // the hit-test; glyph empty so the stamp never
        // restyles the identity fill. Only in the
        // merged row — split/zoom keep the per-pane
        // header pane-id. Copy never selects/steals
        // focus (see the execute handler).
        if cluster_x.is_some() {
            if let Some((mx0, mx1, mi)) = regions
                .iter()
                .find(|(_, _, i)| is_main_tab(app, *i))
                .copied()
            {
                if let Some((term_idx, t_id, host, _)) =
                    main_identity_parts(app, mi, Some(snap))
                {
                    let flag_w = if mi == app.active_tab { 2 } else { 0 };
                    let x = mx0 + flag_w;
                    let w = display_width(&t_id) as u16;
                    if x + w <= mx1 {
                        merged_identity_shown = true;
                        out.push(ChromeTarget {
                            kind: ChromeKind::CopyPaneId(term_idx),
                            x,
                            y: geo.tab_bar.y,
                            w,
                            glyph: String::new(),
                            label: format!("copy {host}\u{b7}{t_id}"),
                            hint: "click copies".into(),
                            enabled: true,
                        });
                    }
                }
            }
        }
    }
    // Terminal pane icons: merged into the tab row for
    // single/stack (refs #487, fixed slots at the right
    // edge, main identity left of them refs #627), else
    // on each split pane's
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
                stack_toggle_label(app),
                if app.space_stack.is_some() {
                    "~ exits".into()
                } else if outside_tree {
                    "select a split pane first".into()
                } else {
                    format!("{prefix} Shift+s")
                },
                app.space_stack.is_some() || !outside_tree,
            );
            // Filled/half/outline by tab stack state
            // (refs #723); space stack keeps filled.
            if let Some(target) = out.last_mut() {
                let state = if app.space_stack.is_some() {
                    StackState::All
                } else {
                    tab_stack_state(app)
                };
                target.glyph = stack_icon_glyph(
                    state,
                    cfg.icons == config::IconSet::Ascii,
                )
                .to_string();
            }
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
            // \u{25be} marker). Merged single/stack: the
            // id lives in the main identity left of the
            // cluster (refs #627) — no standalone center
            // id. Only with no main identity does the
            // merged row keep the dim id left of the
            // cluster as a fallback. Click copies full
            // host\u{b7}pane-id; title name drops the
            // address prefix so the id shows once.
            if merged && merged_identity_shown {
                // Identity copy target already pushed.
            } else if let Some(t) = snap.terminals.get(idx) {
                let short = pane_short_id(&t.address);
                if !short.is_empty() {
                    let short_w = display_width(short);
                    let x = if merged {
                        cluster_x
                            .unwrap()
                            .saturating_sub(short_w + 1) as u16
                    } else {
                        let stack_off = if app.zoom.is_none()
                            && (app.space_stack.is_some()
                                || app.split.as_ref().is_some_and(|tree| {
                                    tree.stack_for(&t.address).is_some()
                                })) { 2 } else { 0 };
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
    // Sidebar branch door + summary counts (refs
    // #768): hover/tooltip/status-hint targets over
    // the exact drawn cells (sidebar_zones). Pushed
    // before the unavailable-row `×` below so its
    // cell wins where they overlap. Glyph-free: the
    // row text itself is the target, hover vivid is
    // painted by draw.
    if cfg.sidebar_visible && geo.sidebar.width >= 10 {
        for zone in sidebar_zones(app, snap, cfg, &geo) {
            let kind = match zone.hit {
                SidebarHit::Group(si, gi) => {
                    ChromeKind::SidebarGroup(si, gi)
                }
                SidebarHit::Counts(si, gi) => {
                    ChromeKind::SidebarCounts(si, gi)
                }
                _ => continue,
            };
            out.push(ChromeTarget {
                kind,
                x: zone.x,
                y: zone.y,
                w: zone.w,
                glyph: String::new(),
                label: zone.label,
                hint: zone.hint,
                enabled: true,
            });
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

pub(crate) fn chrome_at(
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
pub(crate) fn chrome_hover_at(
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
pub(crate) fn status_icon_span(cfg: &config::Config, width: u16) -> usize {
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
pub(crate) fn status_chrome_reserve(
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
pub(crate) fn menu_items(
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
            "menu".into(),
            ChromeKind::NewTab,
            true,
        ),
        (
            if app.space_stack.is_some() {
                "new pane in space stack".into()
            } else {
                "new stacked pane".into()
            },
            format!("{prefix} c"),
            ChromeKind::NewStackPane(sel),
            true,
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
            stack_toggle_label(app).into(),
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
        (
            "share this tab".into(),
            if snap.live { "menu".into() } else { "needs live hc".into() },
            ChromeKind::ShareTab,
            snap.live,
        ),
        ("join shared pane".into(), "menu".into(), ChromeKind::JoinShare, true),
        (
            format!("shares ({})", app.sharing.shares.len()),
            "menu".into(),
            ChromeKind::SharesList,
            snap.live,
        ),
        (
            match &app.web_url {
                Some(url) => format!("web dashboard {url}"),
                None => "web dashboard".into(),
            },
            match (&app.web_url, &app.web_error) {
                (Some(_), _) => "open in browser".into(),
                (None, Some(e)) => e.clone(),
                (None, None) => "starting daemon\u{2026}".into(),
            },
            ChromeKind::WebOpen,
            app.web_link.is_some(),
        ),
        (
            "copy web dashboard link".into(),
            if app.web_link.is_some() { "token link".into() } else { "no link yet".into() },
            ChromeKind::WebCopyLink,
            app.web_link.is_some(),
        ),
        (
            "rotate web token".into(),
            "old links/sessions die".into(),
            ChromeKind::WebRotate,
            app.web_link.is_some(),
        ),
        (
            match app.desktop_on {
                Some(true) => "desktop HUD on \u{b7} turn off".into(),
                Some(false) => "desktop HUD off \u{b7} turn on".into(),
                None => "desktop HUD switch".into(),
            },
            // Short named reason, untruncated in the
            // row (refs #849 reopen: full reason in a
            // 36-wide menu ellipsized to `daem\u{2026}`).
            // Full text rides the toast / web card.
            match (&app.desktop_on, &app.desktop_reason_short) {
                (Some(false), Some(short)) => short.clone(),
                (Some(false), None) => "daemon switch".into(),
                (Some(true), _) => "daemon switch".into(),
                (None, Some(short)) => short.clone(),
                (None, None) => "daemon switch".into(),
            },
            ChromeKind::DesktopSwitch,
            app.desktop_switchable != Some(false),
        ),
        (
            "stop web daemon".into(),
            "panes keep running".into(),
            ChromeKind::WebStopDaemon,
            app.web_url.is_some() || app.web_error.is_none(),
        ),
        ("report issue".into(), "".into(), ChromeKind::ReportIssue, true),
        ("quit".into(), format!("{prefix} q"), ChromeKind::Quit, true),
    ];
    // Remove-all unavailable (refs #754): only when
    // slots exist, right after close pane so the
    // cleanup sits beside the per-slot route. Kills
    // nothing; a lone unavailable pin stays.
    {
        let slots = app.unavailable_slot_addresses(snap).len();
        if slots > 0 {
            let at = items
                .iter()
                .position(|(_, _, kind, _)| {
                    matches!(kind, ChromeKind::ClosePane(_))
                })
                .map(|i| i + 1)
                .unwrap_or(items.len());
            items.insert(
                at,
                (
                    format!("?{slots} unavailable \u{b7} remove all"),
                    "kills nothing \u{b7} lone pin stays".into(),
                    ChromeKind::RemoveAllUnavailable,
                    true,
                ),
            );
        }
    }
    // Every tab is a switch row (refs #646): the
    // tab bar windows with a +N marker, tabs past 9
    // have no digit route — the ≡ menu is where every
    // tab stays reachable, full name, dead tabs named
    // unavailable. Right after new tab so the rows
    // are near the top; the menu windows to the
    // selection on short terminals.
    {
        let mut at = items
            .iter()
            .position(|(_, _, kind, _)| *kind == ChromeKind::NewTab)
            .map(|i| i + 1)
            .unwrap_or(items.len());
        for i in 0..app.tabs.len() {
            let active = i == app.active_tab;
            let hint = if active {
                if is_main_tab(app, i) {
                    "active \u{b7} main tab".to_string()
                } else {
                    "active \u{b7} Enter restores layout".to_string()
                }
            } else {
                match tab_number(app, i) {
                    Some(n) if n <= 9 => format!("Alt+{n}"),
                    Some(_) => "past 9 \u{b7} menu".to_string(),
                    None => "main tab".to_string(),
                }
            };
            items.insert(
                at,
                (
                    format!(
                        "tab: {}{}",
                        tab_full_name(app, i, Some(snap)),
                        if active { " (active)" } else { "" }
                    ),
                    hint,
                    ChromeKind::PinTab(i),
                    true,
                ),
            );
            at += 1;
        }
    }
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
        // After the tab rows (refs #646), not a fixed
        // index the tab rows would swallow.
        let at = items
            .iter()
            .position(|(_, _, kind, _)| {
                matches!(kind, ChromeKind::NewStackPane(_))
            })
            .unwrap_or(items.len());
        items.insert(
            at,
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

pub(crate) fn menu_rect(frame: ratatui::layout::Rect, row_count: usize) -> ratatui::layout::Rect {
    // Responsive width (refs #849 reopen): the fixed
    // 36 ellipsized row hints/reasons at every frame
    // width. Modal overlay, so it may use the frame:
    // 52 at 60 cols, capped 64 at 80/100.
    let width = frame
        .width
        .saturating_sub(8)
        .clamp(16, 64)
        .min(frame.width.saturating_sub(2).max(16));
    let height = ((row_count + 2) as u16).min(frame.height.saturating_sub(1)).max(3);
    ratatui::layout::Rect {
        x: frame.x + frame.width.saturating_sub(width + 1),
        y: frame.y + 1,
        width,
        height,
    }
}

/// First visible ≡ menu row for a selection (refs
/// #646): with every tab a menu row the menu is
/// taller than short terminals, so draw and mouse
/// share this window — the selected row is always
/// on screen, never clipped past the bottom.
pub(crate) fn menu_window_start(sel: usize, total: usize, visible: usize) -> usize {
    if visible == 0 || total <= visible {
        return 0;
    }
    sel.saturating_sub(visible - 1).min(total - visible)
}

/// Right-click context menu target (refs #780): the
/// thing under the pointer. Identity is carried in the
/// menu, so opening/cancelling changes nothing and a
/// chosen action acts on the clicked thing, never only
/// on whatever happened to be selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ContextTarget {
    /// Terminal address (identity, not a snapshot
    /// index that can shift under an open menu).
    Pane(String),
    Tab(usize),
    Space(SpaceId),
    Mod,
    General,
}

/// An open right-click context menu (refs #780):
/// target, anchor cell (the pointer), selected row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContextMenu {
    pub(crate) target: ContextTarget,
    pub(crate) x: u16,
    pub(crate) y: u16,
    pub(crate) sel: usize,
}

/// Which context target is at (x, y) (refs #780), from
/// the same geometry draw / left-click hit-testing use.
/// Tab label/flag/close cells are that tab; merged-row
/// pane icons and the identity t-id are that pane;
/// sidebar terminal rows are that pane, space/group/
/// count rows are that space; the mod dock is the mod;
/// pane body/header/title rows are that pane; empty
/// area, status bar and everything else is the general
/// menu (minus quit).
pub(crate) fn context_target_at(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    x: u16,
    y: u16,
) -> ContextTarget {
    let strip_rows = strip_rows_len(snap, app, cfg);
    let geo = match app.zoom {
        Some(z) => zoomed_geometry_strips(frame, cfg, layout, z, strip_rows),
        None => pane_geometry_strips(frame, cfg, layout, strip_rows),
    };
    let inside = |r: ratatui::layout::Rect| {
        x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
    };
    // Tab bar first: its cells win over the pane below.
    if cfg.show_tab_bar && app.zoom.is_none() && y == geo.tab_bar.y {
        if let Some(target) = chrome_at(frame, cfg, app, snap, layout, x, y) {
            return match target.kind {
                ChromeKind::PinTab(i)
                | ChromeKind::CloseTab(i)
                | ChromeKind::FlagTab(i) => ContextTarget::Tab(i),
                ChromeKind::CopyPaneId(i)
                | ChromeKind::SplitBeside(i)
                | ChromeKind::SplitBelow(i)
                | ChromeKind::ZoomPane(i)
                | ChromeKind::StackPane(i)
                | ChromeKind::PinPane(i)
                | ChromeKind::ClosePane(i) => match snap.terminals.get(i) {
                    Some(t) => ContextTarget::Pane(t.address.clone()),
                    None => ContextTarget::General,
                },
                _ => ContextTarget::General,
            };
        }
        // Chrome off / narrow: the drawn tab regions
        // still name their tab (same layout as draw).
        let cluster = merged_cluster_x(&geo, cfg, app, snap);
        let bar = tab_bar_layout(
            frame.width,
            app,
            tab_bar_right_len(snap, cfg),
            Some(snap),
            cluster,
            cfg.click_bar != config::ClickBar::Off,
            cfg.icons,
            tab_suffix_w(app, snap, cfg.icons, cluster),
        );
        if let Some((_, _, i)) = bar
            .regions
            .iter()
            .find(|(a, b, _)| x >= *a && x < *b)
        {
            return ContextTarget::Tab(*i);
        }
        return ContextTarget::General;
    }
    // Sidebar rows.
    if cfg.sidebar_visible && geo.sidebar.width > 0 && inside(geo.sidebar) {
        let rows = windowed_sidebar_rows(snap, app, sidebar_inner_height(&geo, app));
        if let Some((_, hit)) = pane_at(&geo, cfg, x, y, &rows, sidebar_title_rows(app)) {
            return match hit {
                Some(SidebarHit::Terminal(i)) => match snap.terminals.get(i) {
                    Some(t) => ContextTarget::Pane(t.address.clone()),
                    None => ContextTarget::General,
                },
                Some(SidebarHit::Space(si))
                | Some(SidebarHit::SpaceMarker(si))
                | Some(SidebarHit::Group(si, _))
                | Some(SidebarHit::GroupMarker(si, _))
                | Some(SidebarHit::Counts(si, _)) => {
                    match app.spaces(snap).get(si) {
                        Some(sp) => ContextTarget::Space(sp.id.clone()),
                        None => ContextTarget::General,
                    }
                }
                _ => ContextTarget::General,
            };
        }
        return ContextTarget::General;
    }
    // Pane body / header / stack title row.
    if let Some(output) = geo.output {
        if inside(output) {
            if let Some(i) = split_click_index(&geo, cfg, app, snap, x, y) {
                if let Some(t) = snap.terminals.get(i) {
                    return ContextTarget::Pane(t.address.clone());
                }
            }
            if let Some(t) = snap.terminals.get(app.selected) {
                return ContextTarget::Pane(t.address.clone());
            }
            return ContextTarget::General;
        }
    }
    // Mod dock (incl. main-place mod filling main).
    if layout.mod_shown() && geo.main.width > 0 && geo.main.height > 0 && inside(geo.main) {
        return ContextTarget::Mod;
    }
    ContextTarget::General
}

/// Context menu title (refs #780): the clicked thing,
/// named once in the border.
pub(crate) fn context_title(
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    target: &ContextTarget,
) -> String {
    match target {
        ContextTarget::Pane(address) => snap
            .terminals
            .iter()
            .find(|t| &t.address == address)
            .map(|t| format!("{} \u{b7} {}", pane_short_id(&t.address), pane_title_name(t)))
            .unwrap_or_else(|| "pane".into()),
        ContextTarget::Tab(i) => format!("tab: {}", tab_full_name(app, *i, Some(snap))),
        ContextTarget::Space(id) => format!("space: {}", id.label()),
        ContextTarget::Mod => layout
            .mod_name
            .clone()
            .map(|n| format!("mod: {n}"))
            .unwrap_or_else(|| "mod".into()),
        ContextTarget::General => "menu".into(),
    }
}

/// Context menu rows for a target (refs #780): the
/// existing \u{2261} menu actions/rendering, scoped to the
/// clicked thing. No second action system: rows are
/// `ChromeKind`s executed by the same chrome route.
/// Disabled rows stay visible, dim, with the honest
/// reason in the hint. Quit is never here — it stays
/// \u{2261}-menu-only, general menu included.
pub(crate) fn context_items(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    target: &ContextTarget,
) -> Vec<(String, String, ChromeKind, bool)> {
    let prefix = prefix_label(&cfg.prefix);
    match target {
        ContextTarget::General => menu_items(cfg, app, snap, layout)
            .into_iter()
            .filter(|(_, _, kind, _)| *kind != ChromeKind::Quit)
            .collect(),
        ContextTarget::Mod => vec![
            (
                "close mod".into(),
                if layout.mod_shown() {
                    format!("{prefix} m \u{2192} None")
                } else {
                    "no mod shown".into()
                },
                ChromeKind::CloseMod,
                layout.mod_shown(),
            ),
            ("mod picker".into(), format!("{prefix} m"), ChromeKind::ModPicker, true),
        ],
        ContextTarget::Pane(address) => {
            let i = snap
                .terminals
                .iter()
                .position(|t| &t.address == address)
                .unwrap_or(usize::MAX);
            let term = snap.terminals.get(i);
            let address = address.clone();
            let unavailable = term.is_some_and(|t| app.entry_unavailable(t));
            let slot = term.is_some_and(|t| t.status.as_deref() == Some("unavailable"));
            let bordered = cfg.border_style.border_type().is_some();
            let strip_rows = strip_rows_len(snap, app, cfg);
            let geo = match app.zoom {
                Some(z) => zoomed_geometry_strips(frame, cfg, layout, z, strip_rows),
                None => pane_geometry_strips(frame, cfg, layout, strip_rows),
            };
            let split_row = |dir: SplitDir, key: &str, kind: ChromeKind, label: &str| {
                if term.is_none() {
                    (label.into(), "pane gone".into(), kind, false)
                } else if unavailable {
                    (label.into(), "pane unavailable".into(), kind, false)
                } else {
                    match split_refusal(app, &address, dir, geo.output, bordered, &prefix) {
                        Some(reason) => (label.into(), reason, kind, false),
                        None => (label.into(), format!("{prefix} {key}"), kind, true),
                    }
                }
            };
            let outside_tree = app.split.as_ref().is_some_and(|t| {
                t.pane_count() >= 2 && !t.contains(&address)
            });
            let close_ok = unavailable
                || app.split.as_ref().is_some_and(|t| t.contains(&address))
                || app.tabs.len() > 1;
            let zoom_other = app.zoom.is_some() && i != app.selected;
            vec![
                (
                    "TYPE in pane".into(),
                    if term.is_none() {
                        "pane gone".into()
                    } else if unavailable {
                        "pane unavailable".into()
                    } else {
                        "i / Enter / click pane".into()
                    },
                    ChromeKind::TypePane(i),
                    term.is_some() && !unavailable,
                ),
                split_row(SplitDir::Vertical, "v", ChromeKind::SplitBeside(i), "split beside"),
                split_row(SplitDir::Horizontal, "-", ChromeKind::SplitBelow(i), "split below"),
                (
                    if app.space_stack.is_some() {
                        "new pane in space stack".into()
                    } else {
                        "new stacked pane".into()
                    },
                    if term.is_none() {
                        "pane gone".into()
                    } else if unavailable {
                        "pane unavailable".into()
                    } else {
                        format!("{prefix} c")
                    },
                    ChromeKind::NewStackPane(i),
                    term.is_some() && !unavailable,
                ),
                (
                    if app.zoom.is_some() && !zoom_other {
                        "unmaximize pane".into()
                    } else {
                        "maximize pane".into()
                    },
                    if term.is_none() {
                        "pane gone".into()
                    } else if zoom_other {
                        "unmaximize the zoomed pane first".into()
                    } else {
                        format!("{prefix} z")
                    },
                    ChromeKind::ZoomPane(i),
                    term.is_some() && !zoom_other,
                ),
                (
                    stack_toggle_label(app).into(),
                    if term.is_none() {
                        "pane gone".into()
                    } else if app.space_stack.is_some() {
                        "~ exits".into()
                    } else if outside_tree {
                        "select a split pane first".into()
                    } else {
                        format!("{prefix} Shift+s")
                    },
                    ChromeKind::StackPane(i),
                    term.is_some()
                        && (app.space_stack.is_some() || !outside_tree),
                ),
                (
                    "copy pane id".into(),
                    if term.is_none() {
                        "pane gone".into()
                    } else {
                        "click copies".into()
                    },
                    ChromeKind::CopyPaneId(i),
                    term.is_some(),
                ),
                (
                    "share pane".into(),
                    if term.is_none() {
                        "pane gone".into()
                    } else if unavailable {
                        "pane unavailable".into()
                    } else if snap.live {
                        "menu".into()
                    } else {
                        "needs live hc".into()
                    },
                    ChromeKind::SharePane(i),
                    term.is_some() && !unavailable && snap.live,
                ),
                (
                    "close pane".into(),
                    if term.is_none() {
                        "pane gone".into()
                    } else if slot {
                        "removes unavailable slot".into()
                    } else if close_ok {
                        "kills everywhere".into()
                    } else {
                        "last pane of last tab".into()
                    },
                    ChromeKind::ClosePane(i),
                    term.is_some() && close_ok,
                ),
            ]
        }
        ContextTarget::Tab(i) => {
            let i = *i;
            let tab = app.tabs.get(i);
            let main = tab.is_some() && is_main_tab(app, i);
            let only = app.tabs.len() <= 1;
            let remove_ok = tab.is_some() && !main && !only;
            let remove_hint: String = if tab.is_none() {
                "tab gone".into()
            } else if main {
                "main tab stays".into()
            } else if only {
                "last tab".into()
            } else {
                "panes keep running".into()
            };
            let flag_label = match tab {
                None => "flag/unflag".into(),
                Some(t) if t.flagged => "unflag layout".into(),
                Some(t) if t.pin.is_some() => "unpin pane".into(),
                Some(t) if t.split.as_ref().is_some_and(|tree| tree.pane_count() > 1) => {
                    "flag layout".into()
                }
                Some(_) if i == app.active_tab && app.split.as_ref().is_some_and(|tree| tree.pane_count() > 1) => {
                    "flag layout".into()
                }
                Some(_) => "pin pane as tab".into(),
            };
            vec![
                (
                    if i == app.active_tab {
                        "switch to tab (active)".into()
                    } else {
                        "switch to tab".into()
                    },
                    if tab.is_none() {
                        "tab gone".into()
                    } else if i == app.active_tab {
                        "Enter restores layout".into()
                    } else {
                        match tab_number(app, i) {
                            Some(n) if n <= 9 => format!("Alt+{n}"),
                            _ => "menu".into(),
                        }
                    },
                    ChromeKind::PinTab(i),
                    tab.is_some(),
                ),
                (
                    flag_label,
                    if tab.is_none() {
                        "tab gone".into()
                    } else {
                        format!("{prefix} Shift+p")
                    },
                    ChromeKind::FlagTab(i),
                    tab.is_some(),
                ),
                (
                    "remove tab only".into(),
                    remove_hint.clone(),
                    ChromeKind::RemoveTabOnlyAt(i),
                    remove_ok,
                ),
                (
                    "close tab".into(),
                    if remove_ok {
                        "tab \u{00d7} \u{b7} kills its panes".into()
                    } else {
                        remove_hint
                    },
                    ChromeKind::CloseTab(i),
                    remove_ok,
                ),
                ("new tab".into(), "menu".into(), ChromeKind::NewTab, true),
            ]
        }
        ContextTarget::Space(id) => {
            let spaces = app.spaces(snap);
            let si = spaces
                .iter()
                .position(|sp| &sp.id == id)
                .unwrap_or(usize::MAX);
            let sp = spaces.get(si);
            let bookmarked = sp.is_some_and(|sp| {
                sp.id.dir.as_ref().is_some_and(|d| {
                    app.bookmarks.contains(&(sp.id.machine.clone(), d.clone()))
                })
            });
            let has_dir = sp.is_some_and(|sp| sp.id.dir.is_some());
            let empty_bookmark = sp.is_some_and(|sp| sp.bookmark && sp.terminals == 0);
            vec![
                (
                    "open space".into(),
                    match sp {
                        None => "space gone".into(),
                        Some(sp) if sp.unavailable => {
                            "bookmark unavailable (dir/machine gone)".into()
                        }
                        Some(_) if empty_bookmark => "starts a shell there".into(),
                        Some(sp) if sp.terminals == 0 => "no live panes".into(),
                        Some(_) => "click space row".into(),
                    },
                    ChromeKind::SpaceOpen(si),
                    sp.is_some_and(|sp| !sp.unavailable && (sp.terminals > 0 || empty_bookmark)),
                ),
                (
                    "stack view".into(),
                    match sp {
                        None => "space gone".into(),
                        Some(sp) if sp.terminals == 0 => "no live panes to stack".into(),
                        Some(_) => "~ exits".into(),
                    },
                    ChromeKind::SpaceStackView(si),
                    sp.is_some_and(|sp| sp.terminals > 0),
                ),
                (
                    "rename space".into(),
                    if sp.is_none() {
                        "space gone".into()
                    } else {
                        format!("{prefix} ,")
                    },
                    ChromeKind::RenameSpaceAt(si),
                    sp.is_some(),
                ),
                (
                    if bookmarked {
                        "remove bookmark".into()
                    } else {
                        "bookmark space".into()
                    },
                    if sp.is_none() {
                        "space gone".into()
                    } else if !has_dir {
                        "legacy space has no dir".into()
                    } else if bookmarked {
                        "panes keep running".into()
                    } else {
                        format!("{prefix} Shift+b")
                    },
                    ChromeKind::BookmarkSpaceAt(si),
                    sp.is_some() && has_dir,
                ),
            ]
        }
    }
}

/// Context menu rect (refs #780): anchored at the
/// pointer, edge flip/clamp so it never overflows the
/// frame at 60/80/100 cols, height windowed like the
/// \u{2261} menu on short terminals (selected row stays on
/// screen via `menu_window_start`).
pub(crate) fn context_rect(
    frame: ratatui::layout::Rect,
    anchor_x: u16,
    anchor_y: u16,
    items: &[(String, String, ChromeKind, bool)],
) -> ratatui::layout::Rect {
    let desired = items
        .iter()
        .map(|(label, hint, _, _)| display_width(label) + display_width(hint) + 7)
        .max()
        .unwrap_or(28)
        .clamp(28, 40);
    let width = (desired as u16)
        .min(frame.width.saturating_sub(2))
        .max(16.min(frame.width));
    let height = ((items.len() + 2) as u16)
        .min(frame.height.saturating_sub(1).max(3))
        .max(3.min(frame.height));
    // Flip left when the menu would run past the right
    // edge, then clamp inside the frame either way.
    let x = if anchor_x + width <= frame.x + frame.width {
        anchor_x
    } else {
        anchor_x.saturating_sub(width.saturating_sub(1))
    }
    .clamp(frame.x, frame.x + frame.width.saturating_sub(width));
    // Below the pointer when it fits, above near the
    // bottom edge, then clamp.
    let below = anchor_y.saturating_add(1);
    let y = if below + height <= frame.y + frame.height {
        below
    } else {
        anchor_y.saturating_sub(height)
    }
    .clamp(frame.y, frame.y + frame.height.saturating_sub(height));
    ratatui::layout::Rect { x, y, width, height }
}

/// Heavier hover glyph (refs #486): a terminal glyph is
/// one cell and cannot scale inline, so hover swaps in a
/// bolder variant where a font-safe one exists. Ascii mode
/// keeps the rest glyph (colour + halo only, no rare
/// glyphs); kinds without a heavier variant keep theirs
/// and read bigger via colour + halo + bold.
pub(crate) fn chrome_hover_glyph(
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

pub(crate) fn chrome_is_close(kind: ChromeKind) -> bool {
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
pub(crate) fn chrome_vivid(kind: ChromeKind, cfg: &config::Config) -> Color {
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
pub(crate) fn chrome_halo(kind: ChromeKind, cfg: &config::Config) -> Color {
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
pub(crate) const HOVER_LIFT_MS: u64 = 120;
pub(crate) const RIPPLE_MS: u64 = 350;
/// Grace after leaving icon+tooltip box before the
/// hover/tooltip clear (refs #486).
pub(crate) const HOVER_GRACE_MS: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoverPhase {
    Touch,
    Lift,
}

pub(crate) fn hover_phase(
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
pub(crate) fn ripple_step(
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
pub(crate) fn hover_deadlines(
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

pub(crate) fn hover_wake_in(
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
pub(crate) fn time_deadline_dirty(
    deadlines: &[std::time::Instant],
    last_draw: Option<std::time::Instant>,
    now: std::time::Instant,
) -> bool {
    deadlines.iter().any(|due| {
        *due <= now && last_draw.is_none_or(|drawn| *due > drawn)
    })
}
