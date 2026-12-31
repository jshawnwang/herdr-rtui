//! Status domain: status kinds/symbols/styles,
//! motion phase, agent colours, label fitting, and
//! the needs-you strip lines.
//!
//! Principle: UI (primary), Agent communication (secondary).
//! Class: identity.
//! Boundary: state at a glance from real status/events; unknown, dead and busy are honest states, never guessed from the screen.
//! Stock upstream: works — unknown status stays unknown.

use crate::{config, hc, App};
use crate::{Duration, Geometry, MachineState, Modifier, Span, Style, ask_agent_label, ask_is_agent, blocked_indices, chord_label, color, display_width, ellipsize, space_hue_index, terminal_git};

/// One chrome status state. Normal state (live/working) is a
/// single vivid symbol; abnormal state (demo/blocked/error)
/// stays explicit. Shape always differs per state — color is
/// energy/contrast, never the only signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatusKind {
    Live,
    Working,
    Blocked,
    Idle,
    Done,
    Demo,
    Error,
    Unknown,
}

pub(crate) fn status_kind(status: Option<&str>) -> Option<StatusKind> {
    match status {
        None => None,
        // Only states core actually reports (#314): blocked
        // is needs-you (amber), never folded into error.
        Some("working" | "running") => Some(StatusKind::Working),
        Some("blocked") => Some(StatusKind::Blocked),
        Some("idle") => Some(StatusKind::Idle),
        Some("done") => Some(StatusKind::Done),
        Some("live") => Some(StatusKind::Live),
        Some("error" | "failed") => Some(StatusKind::Error),
        Some(_) => Some(StatusKind::Unknown),
    }
}

/// Agent pane marker (refs #551, design C): `◆`
/// replaces the status symbol in the sidebar / stack
/// title icon cell (ascii `@`); colour is the agent's
/// identity hue (refs #592), status is word + vivid/dim,
/// blocked/error override in amber/red. Pane header /
/// status bar keep their symbols.
pub(crate) fn agent_marker(icons: config::IconSet) -> &'static str {
    match icons {
        config::IconSet::Unicode => "\u{25c6}",
        config::IconSet::Ascii => "@",
    }
}

pub(crate) fn status_symbol(kind: StatusKind, icons: config::IconSet) -> &'static str {
    use config::IconSet::{Ascii, Unicode};
    match (kind, icons) {
        (StatusKind::Live | StatusKind::Working, Unicode) => "\u{25cf}",
        (StatusKind::Live | StatusKind::Working, Ascii) => "*",
        (StatusKind::Idle | StatusKind::Demo, Unicode) => "\u{25cb}",
        (StatusKind::Idle | StatusKind::Demo, Ascii) => "o",
        (StatusKind::Done, Unicode) => "\u{2713}",
        (StatusKind::Done, Ascii) => "+",
        (StatusKind::Blocked, _) => "!",
        (StatusKind::Error, Unicode) => "\u{00d7}",
        (StatusKind::Error, Ascii) => "x",
        (StatusKind::Unknown, _) => "?",
    }
}

/// One-icon motion (energy, refs #450): motion lives in
/// the existing status cell — zero extra space, one icon
/// per sidebar line still. Working spins, blocked
/// (needs-you) pulses, machine/space fold markers pulse
/// only when something inside is blocked, idle/done/
/// error/unknown stay still. Phase 0 is the resting
/// frame: `--snapshot` and tests always draw it, so
/// snapshots stay deterministic. The live loop advances
/// the phase at `MOTION_FRAME` (8 fps, modest) only
/// while a working/blocked pane exists and motion is on;
/// otherwise no motion wake is scheduled (pause).
pub(crate) static MOTION_PHASE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(crate) const MOTION_FRAME: Duration = Duration::from_millis(125);

pub(crate) fn set_motion_phase(phase: u64) {
    MOTION_PHASE.store(phase, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn motion_phase() -> u64 {
    MOTION_PHASE.load(std::sync::atomic::Ordering::Relaxed)
}

/// True while motion should run: enabled and some pane
/// is working or blocked. Idle-only = paused.
pub(crate) fn motion_active(snap: &hc::Snapshot, cfg: &config::Config) -> bool {
    cfg.motion
        && snap.terminals.iter().any(|t| {
            matches!(
                status_kind(t.status.as_deref()),
                Some(StatusKind::Working | StatusKind::Blocked)
            )
        })
}

/// Event-loop wake for the next motion frame, only
/// while motion is active (pause when nothing active).
#[cfg(test)]
pub(crate) fn motion_wake(snap: &hc::Snapshot, cfg: &config::Config) -> Option<Duration> {
    motion_active(snap, cfg).then_some(MOTION_FRAME)
}

/// Spinner glyph for a phase (phase 0 = resting `●`/`*`
/// via `status_symbol`; phases 1.. cycle in the same
/// cell). Braille unicode, `-\|/` ascii.
pub(crate) fn spinner_symbol(icons: config::IconSet, phase: u64) -> &'static str {
    const UNICODE: [&str; 10] = [
        "\u{280b}", "\u{2819}", "\u{2839}", "\u{2838}", "\u{283c}",
        "\u{2834}", "\u{2826}", "\u{2827}", "\u{2807}", "\u{280f}",
    ];
    const ASCII: [&str; 4] = ["-", "\\", "|", "/"];
    let i = phase.saturating_sub(1) as usize;
    match icons {
        config::IconSet::Unicode => UNICODE[i % UNICODE.len()],
        config::IconSet::Ascii => ASCII[i % ASCII.len()],
    }
}

/// Symbol for a kind at a motion phase: only Working
/// spins; every other kind keeps its resting shape
/// (blocked pulses by style, never shape — `!` stays
/// unmistakable). Motion off or phase 0 = resting.
pub(crate) fn motion_symbol(
    kind: StatusKind,
    cfg: &config::Config,
    phase: u64,
) -> &'static str {
    if cfg.motion && phase > 0 && kind == StatusKind::Working {
        spinner_symbol(cfg.icons, phase)
    } else {
        status_symbol(kind, cfg.icons)
    }
}

/// Pulse dim half-cycle: even phases past resting.
/// Blocked icon/marker/strip alternate bold <-> dim at
/// 4 Hz (two 125 ms frames per half-cycle pair).
pub(crate) fn pulse_dim(cfg: &config::Config, phase: u64) -> bool {
    cfg.motion && phase > 0 && phase % 2 == 0
}

/// Apply the needs-you pulse to a style when `active`
/// (blocked pane/marker/strip) and this is a dim
/// half-cycle; otherwise the style is untouched.
pub(crate) fn pulse_style(style: Style, cfg: &config::Config, active: bool) -> Style {
    if active && pulse_dim(cfg, motion_phase()) {
        let mut style = style;
        style.add_modifier.remove(Modifier::BOLD);
        style.add_modifier.insert(Modifier::DIM);
        style
    } else {
        style
    }
}

/// Vivid semantic symbol colors (dark/light variants): the
/// bundled accents are muted blue-grey, so live/working use a
/// success green to read alive against dim idle/demo. None =
/// palette dim. Contrast vs every bundled theme is asserted
/// in tests; whole theme palettes are untouched.
pub(crate) fn status_color_hex(kind: StatusKind, light: bool) -> Option<&'static str> {
    match (kind, light) {
        (StatusKind::Live | StatusKind::Working, false) => Some("#3ddc84"),
        (StatusKind::Live | StatusKind::Working, true) => Some("#0a7d33"),
        (StatusKind::Blocked, false) => Some("#ffb020"),
        (StatusKind::Blocked, true) => Some("#9a6200"),
        (StatusKind::Error, false) => Some("#ff5c5c"),
        (StatusKind::Error, true) => Some("#c81e1e"),
        (StatusKind::Done, false) => Some("#2ea36b"),
        (StatusKind::Done, true) => Some("#0a7d33"),
        (StatusKind::Idle | StatusKind::Demo | StatusKind::Unknown, _) => None,
    }
}

pub(crate) fn palette_is_light(cfg: &config::Config) -> bool {
    // Relative luminance of the theme background.
    let bg = &cfg.palette.background;
    if !config::valid_hex_color(bg) {
        return false;
    }
    let v = u32::from_str_radix(&bg[1..], 16).unwrap_or(0);
    let lin = |c: u32| {
        let c = c as f32 / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(v >> 16 & 255) + 0.7152 * lin(v >> 8 & 255) + 0.0722 * lin(v & 255) > 0.5
}

pub(crate) fn status_style(kind: StatusKind, cfg: &config::Config) -> Style {
    match status_color_hex(kind, palette_is_light(cfg)) {
        Some(hex) => Style::default().fg(color(hex)).add_modifier(Modifier::BOLD),
        None => Style::default().fg(color(&cfg.palette.dim)),
    }
}

pub(crate) fn status_span(kind: StatusKind, cfg: &config::Config) -> Span<'static> {
    let phase = motion_phase();
    let style = pulse_style(
        status_style(kind, cfg),
        cfg,
        kind == StatusKind::Blocked,
    );
    Span::styled(motion_symbol(kind, cfg, phase), style)
}

/// Curated per-agent identity hues (refs #592 slice 1):
/// (name, dark, light). Eight hues, no red/amber —
/// reserved for error/blocked, which override identity.
/// Names are the `agent_colors` config vocabulary
/// (`config::AGENT_COLOR_NAMES`, same order).
pub(crate) const AGENT_HUES: [(&str, &str, &str); 8] = [
    ("teal", "#2dd4bf", "#0f766e"),
    ("blue", "#60a5fa", "#2563eb"),
    ("violet", "#a78bfa", "#7c3aed"),
    ("pink", "#f472b6", "#db2777"),
    ("green", "#4ade80", "#15803d"),
    ("cyan", "#22d3ee", "#0891b2"),
    ("indigo", "#818cf8", "#4f46e5"),
    ("lime", "#a3e635", "#4d7c0f"),
];

pub(crate) fn agent_hue_hex(index: usize, cfg: &config::Config) -> &'static str {
    let (_, dark, light) = AGENT_HUES[index % AGENT_HUES.len()];
    if palette_is_light(cfg) { light } else { dark }
}

/// Config override for one agent (refs #592):
/// `agent_colors` matches the detected agent program
/// first, then the display label, case-insensitive.
/// Returns (hex, palette index when a named hue, so the
/// assignment can count it as used). A `#rrggbb`
/// override wins as-is, even red/amber — user's call.
pub(crate) fn agent_override(
    t: &hc::Entry,
    cfg: &config::Config,
) -> Option<(String, Option<usize>)> {
    let keys = [
        t.agent_name.as_deref().map(str::to_lowercase),
        Some(ask_agent_label(t).to_lowercase()),
    ];
    let value = keys.into_iter().flatten()
        .find_map(|k| cfg.agent_colors.get(&k))?;
    if let Some(index) = AGENT_HUES.iter().position(|(n, _, _)| n == value) {
        Some((agent_hue_hex(index, cfg).to_string(), Some(index)))
    } else {
        Some((value.clone(), None))
    }
}

/// Dimmer family variant of a master hue (refs #592,
/// helper decision): same hue, clear lightness +
/// saturation step — darker/desaturated on dark themes,
/// lighter/desaturated on light themes, so a helper
/// reads as the master's team at lower rank in both.
/// Idle adds the DIM modifier on top (agent_identity_style),
/// staying distinct from an idle master (full hue + DIM)
/// and from blocked amber.
pub(crate) fn agent_family_hex(master_hex: &str, cfg: &config::Config) -> String {
    let v = u32::from_str_radix(master_hex.trim_start_matches('#'), 16)
        .unwrap_or(0);
    let (r, g, b) = (
        (v >> 16 & 255) as f32,
        (v >> 8 & 255) as f32,
        (v & 255) as f32,
    );
    let grey = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    // Desaturate 30% toward grey, then step lightness:
    // x0.58 on dark, +45% toward white on light.
    let mix = |c: f32| {
        let c = c + (grey - c) * 0.30;
        if palette_is_light(cfg) {
            c + (255.0 - c) * 0.45
        } else {
            c * 0.58
        }
    };
    format!(
        "#{:02x}{:02x}{:02x}",
        mix(r).round() as u32,
        mix(g).round() as u32,
        mix(b).round() as u32
    )
}

/// Git facts the colour assignment needs per pane:
/// (repo common dir, main worktree?, agent-made?).
pub(crate) type AgentGitFacts = (String, bool, bool);

/// Per-agent identity colours for a snapshot (refs
/// #592): address -> hex, agent panes only. Deterministic:
/// agents are assigned in address order, each preferring
/// the hash hue of `agent@address` (same pane, same
/// colour every session while the terminal lives), but
/// least-used hue wins so two live agents do not collide
/// while a free hue exists. Config overrides are placed
/// first and count as used; two agents overridden to the
/// same hue share it (the override wins).
///
/// Helpers (maintainer decision): an agent in an
/// agent-made worktree (provenance marker, refs #553)
/// whose repo space has a master agent in the main
/// worktree group gets a dimmer variant of the master's
/// hue and consumes no palette hue; multiple helpers of
/// one master share that dim family colour (label tells
/// them apart). Unknown provenance, human-made worktree,
/// non-git space, or no master present: own colour as
/// normal — a family is never guessed, and a helper
/// never becomes master. A config override for the
/// helper still wins over the family colour.
pub(crate) fn agent_colors_with(
    snap: &hc::Snapshot,
    cfg: &config::Config,
    git_of: impl Fn(&hc::Entry) -> Option<AgentGitFacts>,
) -> std::collections::BTreeMap<String, String> {
    let mut agents: Vec<&hc::Entry> = snap.terminals.iter()
        .filter(|t| ask_is_agent(t)).collect();
    agents.sort_by(|a, b| a.address.cmp(&b.address));
    // Known helper -> its master (first main-group agent
    // in address order in the same repo; selection never
    // recolours anyone).
    let mut helper_of: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    for t in &agents {
        let Some((common, _, agent_made)) = git_of(t) else { continue };
        if !agent_made {
            continue;
        }
        if let Some(master) = agents.iter().find(|m| {
            m.address != t.address
                && git_of(m).is_some_and(|(c, main, _)| main && c == common)
        }) {
            helper_of.insert(t.address.clone(), master.address.clone());
        }
    }
    let mut counts = [0usize; 8];
    let mut out = std::collections::BTreeMap::new();
    for t in &agents {
        if let Some((hex, index)) = agent_override(t, cfg) {
            if let Some(index) = index {
                counts[index] += 1;
            }
            out.insert(t.address.clone(), hex);
        }
    }
    for t in &agents {
        if out.contains_key(&t.address) || helper_of.contains_key(&t.address) {
            continue;
        }
        let who = t.agent_name.clone()
            .unwrap_or_else(|| ask_agent_label(t)).to_lowercase();
        let preferred = space_hue_index(&format!("agent:{who}@{}", t.address));
        let index = (0..AGENT_HUES.len())
            .min_by_key(|&i| {
                (counts[i], (i + AGENT_HUES.len() - preferred) % AGENT_HUES.len())
            })
            .unwrap_or(preferred);
        counts[index] += 1;
        out.insert(t.address.clone(), agent_hue_hex(index, cfg).to_string());
    }
    for t in &agents {
        if out.contains_key(&t.address) {
            continue;
        }
        if let Some(master_hex) =
            helper_of.get(&t.address).and_then(|m| out.get(m)).cloned()
        {
            out.insert(t.address.clone(), agent_family_hex(&master_hex, cfg));
        }
    }
    out
}

pub(crate) fn agent_colors(
    snap: &hc::Snapshot,
    cfg: &config::Config,
) -> std::collections::BTreeMap<String, String> {
    agent_colors_with(snap, cfg, |t| {
        terminal_git(snap, t)
            .map(|git| (git.common_dir, git.main_worktree, git.agent_made))
    })
}

/// Identity hex for one terminal, None for plain panes.
/// Recomputes the snapshot assignment (few agents, cheap)
/// so every surface agrees on the same colour.
pub(crate) fn agent_color_hex(
    snap: &hc::Snapshot,
    t: &hc::Entry,
    cfg: &config::Config,
) -> Option<String> {
    agent_colors(snap, cfg).remove(&t.address)
}

/// Agent icon/word style (refs #592): identity hue,
/// vivid (bold) while live/working/done, dim identity
/// while idle/unknown/demo/no status. Blocked overrides
/// in amber and error in red — needs-you and failure
/// win over identity. Colour is never alone: `◆`/`@`
/// shape, label and status word carry the meaning.
pub(crate) fn agent_identity_style(
    kind: StatusKind,
    hex: &str,
    cfg: &config::Config,
) -> Style {
    match kind {
        StatusKind::Blocked | StatusKind::Error => status_style(kind, cfg),
        StatusKind::Live | StatusKind::Working | StatusKind::Done => {
            Style::default().fg(color(hex)).add_modifier(Modifier::BOLD)
        }
        StatusKind::Idle | StatusKind::Demo | StatusKind::Unknown => {
            Style::default().fg(color(hex)).add_modifier(Modifier::DIM)
        }
    }
}

/// Sidebar / stack-title icon cell (refs #551, #592): an
/// agent pane (`agent_hex` = its identity colour) shows
/// `◆` (ascii `@`) replacing the status symbol, and a
/// working agent keeps `◆`, the spinner never replaces
/// it. Plain shells keep their symbols + spinner. None
/// = no icon cell (plain pane, no reported status).
pub(crate) fn pane_icon_span(
    kind: Option<StatusKind>,
    agent_hex: Option<&str>,
    cfg: &config::Config,
) -> Option<Span<'static>> {
    if let Some(hex) = agent_hex {
        let kind = kind.unwrap_or(StatusKind::Idle);
        let style = pulse_style(
            agent_identity_style(kind, hex, cfg),
            cfg,
            kind == StatusKind::Blocked,
        );
        return Some(Span::styled(agent_marker(cfg.icons), style));
    }
    kind.map(|kind| status_span(kind, cfg))
}

/// Plain status word paired with the icon+color wherever
/// there is room (#314); tight slots keep icon+color only.
/// Same word in sidebar, pane title, and status bar.
pub(crate) fn status_word(kind: StatusKind) -> &'static str {
    match kind {
        StatusKind::Live => "live",
        StatusKind::Working => "working",
        StatusKind::Blocked => "blocked",
        StatusKind::Idle => "idle",
        StatusKind::Done => "done",
        StatusKind::Demo => "demo",
        StatusKind::Error => "error",
        StatusKind::Unknown => "unknown",
    }
}

/// Sidebar word policy (space audit 5): only working /
/// blocked (needs-you) keep their word in the sidebar;
/// live/idle/done/error/unknown/demo are icon+color only
/// there. Pane title and status bar keep the word.
pub(crate) fn sidebar_word_allowed(kind: StatusKind) -> bool {
    matches!(kind, StatusKind::Working | StatusKind::Blocked)
}

/// One summary count (refs #768): the icon alone means
/// one — a number is shown only from 2 up (`◆`, `○2`,
/// `!`). Zero shows nothing.
pub(crate) fn summary_count(icon: &str, n: usize) -> String {
    match n {
        0 => String::new(),
        1 => icon.to_string(),
        _ => format!("{icon}{n}"),
    }
}

/// Pane summary for one space/branch bucket (refs
/// #768), partitioned so the parts sum to the bucket:
/// `attention` (`!`: blocked/error/read-error/
/// unavailable/unknown) wins over identity, then
/// `agents` (`◆`, ascii `@`), then plain `idle` shells
/// (`○`, ascii `o`). `collapsed` is how many plain
/// panes have no row right now — the count-click
/// expand target exists only while it is > 0 (or the
/// bucket is expanded in place).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PaneCounts {
    pub(crate) agents: usize,
    pub(crate) idle: usize,
    pub(crate) attention: usize,
    pub(crate) collapsed: usize,
    /// Bucket expanded in place via its count: suffix
    /// stays so the re-collapse click has a target.
    pub(crate) expanded: bool,
}

impl PaneCounts {
    pub(crate) fn total(&self) -> usize {
        self.agents + self.idle + self.attention
    }
}

/// ` ◆ ○2 !` summary suffix for an expanded space/
/// branch row (refs #768). Empty when nothing is
/// collapsed and the bucket is not expanded in place:
/// counts exist to represent hidden panes, not to
/// duplicate the news rows below. Singular counts
/// drop the number.
pub(crate) fn summary_suffix(
    counts: &PaneCounts,
    icons: config::IconSet,
) -> String {
    if counts.collapsed == 0 && !counts.expanded {
        return String::new();
    }
    let idle_icon = match icons {
        config::IconSet::Unicode => "\u{25cb}",
        config::IconSet::Ascii => "o",
    };
    let parts: Vec<String> = [
        summary_count(agent_marker(icons), counts.agents),
        summary_count(idle_icon, counts.idle),
        summary_count("!", counts.attention),
    ]
    .into_iter()
    .filter(|p| !p.is_empty())
    .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!(" {}", parts.join(" "))
    }
}

/// Machine/space count label (space audit 6): `(n)` only
/// when folded — expanded rows already list their panes,
/// so the count is redundant; folded rows keep it because
/// the panes are hidden. Folded rows also carry the
/// agent count suffix when > 0 (refs #551):
/// `~/proj (12) ◆2` (ascii `@2`), singular `◆` with no
/// number (refs #768); expanded rows and zero agents
/// show no suffix.
pub(crate) fn count_suffix(
    count: usize,
    agents: usize,
    folded: bool,
    icons: config::IconSet,
) -> String {
    if !folded {
        return String::new();
    }
    if agents > 0 {
        format!(
            " ({count}) {}",
            summary_count(agent_marker(icons), agents)
        )
    } else {
        format!(" ({count})")
    }
}

#[cfg(test)]
pub(crate) fn count_label(
    name: &str,
    count: usize,
    agents: usize,
    folded: bool,
    icons: config::IconSet,
) -> String {
    format!("{name}{}", count_suffix(count, agents, folded, icons))
}

/// Fit `name + suffix` into `budget` cells: the suffix
/// (folded count / `◆n` / bookmark) stays whole, the
/// name ellipsizes — a long space name must not hide
/// the agent count on a folded row (refs #551).
pub(crate) fn fit_label(name: &str, suffix: &str, budget: usize) -> String {
    if display_width(name) + display_width(suffix) <= budget {
        return format!("{name}{suffix}");
    }
    let name_budget = budget.saturating_sub(display_width(suffix));
    format!("{}{suffix}", ellipsize(name, name_budget))
}

/// Needs-you strip text: only built when someone is blocked.
#[cfg(test)]
pub(crate) fn needs_you_strip(snap: &hc::Snapshot, cfg: &config::Config) -> Option<String> {
    needs_you_strip_mod(snap, cfg, &Default::default())
}

pub(crate) fn needs_you_strip_mod(
    snap: &hc::Snapshot,
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
) -> Option<String> {
    let blocked = blocked_indices(snap);
    if blocked.is_empty() {
        return None;
    }
    let names: Vec<String> = blocked
        .iter()
        .map(|&i| {
            let t = &snap.terminals[i];
            let name = t
                .label
                .strip_prefix(&format!("{} ", t.address))
                .unwrap_or(&t.label);
            match &t.machine {
                Some(m) => format!("{m}\u{b7}{name}"),
                None => name.to_string(),
            }
        })
        .collect();
    // `!` matches the sidebar blocked icon in both icon
    // sets (one icon, no new glyph to learn). Blocked
    // jump is Ctrl+j next + click (refs #452 follow-up;
    // no Alt chord). A user/mod chord bound to
    // blocked.next is named too; Ctrl+j shadowed or
    // disabled in keys.json is never claimed.
    let ctrl_j_shadowed = match cfg.lookup_binding_any(
        &config::parse_chord("ctrl-j").unwrap(),
    ) {
        Some(b) => b.action != config::Action::BlockedNext,
        None => mod_bindings
            .get(&config::parse_chord("ctrl-j").unwrap())
            .is_some_and(|a| *a != config::Action::BlockedNext),
    };
    let user_next = cfg
        .key_bindings
        .iter()
        .find(|b| b.action == config::Action::BlockedNext)
        .map(|b| chord_label(&b.chord))
        .or_else(|| {
            mod_bindings
                .iter()
                .find(|(_, a)| **a == config::Action::BlockedNext)
                .map(|(c, _)| chord_label(c))
        })
        .filter(|l| l != "Ctrl+j");
    let hint = match (ctrl_j_shadowed, user_next) {
        (false, None) => "Ctrl+j next \u{b7} click".to_string(),
        (false, Some(u)) => format!("Ctrl+j/{u} next \u{b7} click"),
        (true, Some(u)) => format!("{u} next \u{b7} click"),
        (true, None) => "click next".to_string(),
    };
    Some(format!(
        "! {} need{} you: {} \u{2014} {hint}",
        blocked.len(),
        if blocked.len() == 1 { "s" } else { "" },
        names.join(", ")
    ))
}

/// One next-action line for abnormal/empty state,
/// None when everything is normal (earns no cells).
pub(crate) fn next_action_line(snap: &hc::Snapshot, app: &App, cfg: &config::Config) -> Option<String> {
    let ascii = cfg.icons == config::IconSet::Ascii;
    if snap.hc_missing {
        return Some(format!(
            "{} no hc \u{2014} install hc or set hc_path, r refresh, --check diagnoses",
            if ascii { "x" } else { "\u{d7}" }
        ));
    }
    if let Some(node) = app
        .machines(snap)
        .into_iter()
        .find(|n| n.state == MachineState::Unreachable)
    {
        return Some(format!(
            "{} {} unreachable \u{2014} check hc/network there, r refresh",
            if ascii { "x" } else { "\u{d7}" },
            node.label
        ));
    }
    if snap.live && snap.terminals.is_empty() {
        return Some(format!(
            "{} no panes \u{2014} Enter in sidebar spawns a shell",
            if ascii { "o" } else { "\u{25cb}" }
        ));
    }
    if let Some(sp) = app.spaces(snap).into_iter().find(|sp| sp.terminals == 0) {
        return Some(format!(
            "{} {}\u{b7}{} empty \u{2014} Enter on the space spawns a shell there",
            if ascii { "o" } else { "\u{25cb}" },
            sp.id.machine,
            sp.id.name
        ));
    }
    None
}

/// Strip rows for this frame: (text, is_needs_you).
/// Needs-you first, next-action second; empty when calm.
pub(crate) fn strip_lines(
    snap: &hc::Snapshot,
    app: &App,
    cfg: &config::Config,
) -> Vec<(String, bool)> {
    strip_lines_mod(snap, app, cfg, &Default::default())
}

/// Strip row count for geometry, cached 100 ms
/// (refs #566 reopen): geometry callers asked only
/// for the count, ~20x per click, each re-scanning
/// every terminal for blocked/next-action. The draw
/// itself still computes full strip text; 100 ms
/// bounds any geometry/text mismatch.
pub(crate) fn strip_rows_len(
    snap: &hc::Snapshot,
    app: &App,
    cfg: &config::Config,
) -> u16 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    snap.live.hash(&mut h);
    snap.hc_missing.hash(&mut h);
    for t in snap.terminals.iter().chain(snap.machines.iter()) {
        t.address.hash(&mut h);
        t.label.hash(&mut h);
        t.status.hash(&mut h);
        t.machine.hash(&mut h);
    }
    app.bookmarks.hash(&mut h);
    let key = h.finish();
    thread_local! {
        static CACHE: std::cell::RefCell<
            Option<(u64, std::time::Instant, u16)>,
        > = const { std::cell::RefCell::new(None) };
    }
    let hit = CACHE.with(|c| {
        c.borrow().as_ref().and_then(|(k, at, n)| {
            (*k == key && at.elapsed() < Duration::from_millis(100))
                .then_some(*n)
        })
    });
    if let Some(n) = hit {
        return n;
    }
    let n = strip_lines(snap, app, cfg).len() as u16;
    CACHE.with(|c| {
        *c.borrow_mut() = Some((key, std::time::Instant::now(), n));
    });
    n
}

pub(crate) fn strip_lines_mod(
    snap: &hc::Snapshot,
    app: &App,
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    if let Some(text) = needs_you_strip_mod(snap, cfg, mod_bindings) {
        out.push((text, true));
    }
    // Plan needs-you subset (refs #794): count only in
    // the TUI, board detail on the web Plan page.
    if app.plan_needs_you > 0 {
        out.push((
            format!(
                "! plan: {} need{} you \u{2014} web dashboard \u{2192} plan",
                app.plan_needs_you,
                if app.plan_needs_you == 1 { "s" } else { "" }
            ),
            true,
        ));
    }
    if let Some(text) = next_action_line(snap, app, cfg) {
        out.push((text, false));
    }
    out
}

/// True when (x, y) is on the needs-you strip row: click
/// jumps to the next blocked pane (mouse parity for
/// Ctrl+j). Independent of click_bar: the strip is
/// content, not chrome symbols.
pub(crate) fn needs_you_strip_at(geo: &Geometry, snap: &hc::Snapshot, x: u16, y: u16) -> bool {
    geo.strips.height > 0
        && y == geo.strips.y
        && x >= geo.strips.x
        && x < geo.strips.x + geo.strips.width
        && !blocked_indices(snap).is_empty()
}
