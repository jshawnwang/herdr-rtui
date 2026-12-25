//! Tab bar / top-row identity: tab labels, regions,
//! merged top row, right-end marker and the tab-bar draw.
//!
//! Principle: UI (primary), Layout (secondary).
//! Class: identity.
//! Boundary: tab identity and merged top row; every cell earns its place, no duplicated titles.
//! Stock upstream: works — rtui tab model, upstream shapes unchanged.

use crate::{
    config, hc, App, FocusPane, Geometry, StatusKind,
};
use crate::{ChromeTarget, Frame, LayoutState, Line, Modifier, Paragraph, Span, Style, chrome_targets, color, current_space_color, display_width, ellipsize, fg_on, flag_glyph, is_main_tab, machine_color_hex, pane_short_id, pin_folded_label, pin_label, pin_of, stamp_chrome, status_kind, status_span, status_style, status_symbol, tab_number, visible_panes};
use ratatui::style::Color;

/// Tab labels (#97): `╭ 1 main ╮` active, `  2 shell4  `
/// inactive — same width either way so click regions are
/// stable. Names ellipsized; numbering matches prefix+1..9.
/// A tab showing a split tree carries a `·Np` suffix
/// (N panes, e.g. `main·4p`) that follows the panes:
/// present while split, gone after `prefix+x` closes the
/// last split pane. The active tab's tree lives in
/// `app.split`; inactive tabs keep theirs in `TabState`.
/// Full pin label/fill only when pin
/// tab active AND its pane selected AND focus Pane.
/// Sidebar/mod focus = folded, no fill (#406).
pub(crate) fn pin_focused_full(app: &App, i: usize, snap: Option<&hc::Snapshot>) -> bool {
    i == app.active_tab
        && app.focus_pane == FocusPane::Pane
        && snap.is_some_and(|snap| {
            app.tabs[i].pin.as_ref().is_some_and(|pin| {
                snap.terminals.get(app.selected)
                    .is_some_and(|t| app.pin_matches(snap, pin, t))
            })
        })
}

/// Tab identity label source: a pin, main (anchored
/// right, no "main" label), or another tab — all read
/// host\u{b7}pane (refs #409 variant 2). A non-pin tab's
/// pane is its selected terminal (live selection while
/// active, saved address while inactive).
pub(crate) fn tab_identity(app: &App, i: usize, snap: Option<&hc::Snapshot>) -> Option<config::PinnedTab> {
    let t = &app.tabs[i];
    if t.flagged {
        // Typed name wins (refs #631): a flagged layout
        // reads `bronco\u{b7}4p`, never host\u{b7}pane.
        return None;
    }
    if let Some(pin) = &t.pin {
        return Some(pin.clone());
    }
    let snap = snap?;
    let term = if i == app.active_tab {
        snap.terminals.get(app.selected)
    } else {
        t.selected_address.as_ref().and_then(|a| {
            snap.terminals.iter().find(|x| &x.address == a)
        })
    }?;
    Some(pin_of(snap, term))
}

/// Main identity parts (refs #627): (terminal index,
/// t-id, host, pane name) for the main tab's pane —
/// live selection while main is active, its saved
/// address while a pin/other tab is active. None when
/// main has no known pane (no snapshot / pane gone);
/// the label then falls back to the plain tab name.
pub(crate) fn main_identity_parts(
    app: &App,
    i: usize,
    snap: Option<&hc::Snapshot>,
) -> Option<(usize, String, String, String)> {
    if !is_main_tab(app, i) {
        return None;
    }
    let snap = snap?;
    let identity = tab_identity(app, i, Some(snap))?;
    let idx = if i == app.active_tab {
        app.selected
    } else {
        let addr = app.tabs[i].selected_address.as_ref()?;
        snap.terminals.iter().position(|x| &x.address == addr)?
    };
    let term = snap.terminals.get(idx)?;
    Some((
        idx,
        pane_short_id(&term.address).to_string(),
        identity.machine,
        identity.name,
    ))
}

/// Main identity text `t81·local·shell` (refs #627):
/// always full, focused or not — focus changes
/// vividness only, never the text or width. Capped so
/// a long name grows left only so far; the pane name
/// ellipsizes first, host only when t-id + host alone
/// bust the cap. `suffix` is the split `·Np` count.
pub(crate) fn main_identity_label(
    t_id: &str,
    host: &str,
    pane: &str,
    suffix: &str,
) -> String {
    const CAP: usize = 28;
    let budget = CAP.saturating_sub(display_width(suffix));
    let prefix = format!("{t_id}\u{b7}{host}\u{b7}");
    let body = if display_width(&prefix) + display_width(pane) <= budget {
        format!("{prefix}{pane}")
    } else if display_width(&prefix) + 2 <= budget {
        // Pane ellipsizes first, t-id + host stay whole.
        let pane_budget = budget - display_width(&prefix);
        format!("{prefix}{}", ellipsize(pane, pane_budget))
    } else {
        // Host alone busts the cap: pane drops to `…`,
        // host ellipsizes, t-id stays whole (copy target).
        let host_budget = budget
            .saturating_sub(display_width(t_id) + 4)
            .max(2);
        format!(
            "{t_id}\u{b7}{}\u{b7}\u{2026}",
            ellipsize(host, host_budget)
        )
    };
    format!("{body}{suffix}")
}

/// Full identity label/fill only while focused:
/// pin as above; main active + Pane focus.
pub(crate) fn tab_focused_full(app: &App, i: usize, snap: Option<&hc::Snapshot>) -> bool {
    if app.tabs[i].pin.is_some() {
        pin_focused_full(app, i, snap)
    } else {
        i == app.active_tab
            && app.focus_pane == FocusPane::Pane
            && tab_identity(app, i, snap).is_some()
    }
}

/// Dead main (refs #645): main's saved pane is gone
/// (and no unavailable slot has been synced for it
/// yet), or main is active with no pane at all. An
/// inactive main that simply has no saved pane yet
/// is not dead — it follows selection when entered.
pub(crate) fn main_unavailable(
    app: &App,
    i: usize,
    snap: Option<&hc::Snapshot>,
) -> bool {
    if !is_main_tab(app, i) {
        return false;
    }
    let Some(snap) = snap else { return false };
    if tab_identity(app, i, Some(snap)).is_some() {
        // A synced unavailable slot names itself
        // (`t9·local·unavailable`); that is
        // already the honest label.
        return false;
    }
    match &app.tabs[i].selected_address {
        Some(addr) => !snap.terminals.iter().any(|t| &t.address == addr),
        None => {
            i == app.active_tab
                && snap.terminals.get(app.selected).is_none()
        }
    }
}

pub(crate) fn tab_labels(app: &App) -> Vec<String> {
    tab_labels_snap(app, None, config::IconSet::Unicode)
}

/// Tab labels with the flag affordance (refs #631):
/// the active tab always carries `⚑ ` beside its label
/// (focus or not — click flags/pins/unflags); inactive
/// tabs carry none, space is expensive. A flagged tab
/// reads its typed name + `·Np` while active
/// (`⚑ ╭ 1 bronco·4p ╮`) and folds short while
/// inactive (`1b·4p`, full name on hover).
pub(crate) fn tab_labels_snap(
    app: &App,
    snap: Option<&hc::Snapshot>,
    icons: config::IconSet,
) -> Vec<String> {
    app.tabs
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let count = if i == app.active_tab {
                app.split.as_ref().map_or(1, |tree| tree.pane_count())
            } else {
                t.split.as_ref().map_or(1, |tree| tree.pane_count())
            };
            let suffix = if count > 1 {
                format!("\u{b7}{count}p")
            } else {
                String::new()
            };
            let number = tab_number(app, i);
            let flag = if i == app.active_tab {
                format!("{} ", flag_glyph(icons))
            } else {
                String::new()
            };
            if t.flagged {
                if i == app.active_tab {
                    let name = format!("{}{}", ellipsize(&t.name, 14), suffix);
                    return match number {
                        Some(n) => format!("{flag}\u{256d} {n} {name} \u{256e}"),
                        None => format!("{flag}\u{256d} {name} \u{256e}"),
                    };
                }
                let first = t.name.chars().next().unwrap_or('?');
                return match number {
                    Some(n) => format!("{n}{first}{suffix}"),
                    None => format!("{first}{suffix}"),
                };
            }
            // Main identity (refs #627): always full
            // `t81·local·shell`, focused or unfocused —
            // no folded `ls`, no caps, no number. Focus
            // changes fill vividness in draw only. The
            // flag still sits beside it while main is
            // the active tab (refs #631).
            if let Some((_, t_id, host, pane)) =
                main_identity_parts(app, i, snap)
            {
                return format!(
                    "{flag}{}",
                    main_identity_label(&t_id, &host, &pane, &suffix)
                );
            }
            let identity = tab_identity(app, i, snap);
            let focused = tab_focused_full(app, i, snap);
            let folded = identity.is_some() && !focused;
            if folded {
                // `1lc`: number+host1+pane1, no spaces,
                // no x. Pins only — main never folds
                // (refs #627). Active folded pin still
                // shows the flag: `⚑ 1lc·4p` (refs #631).
                let id = identity.as_ref().unwrap();
                return match number {
                    Some(n) => format!("{flag}{n}{}{suffix}", pin_folded_label(id)),
                    None => format!("{flag}{}{suffix}", pin_folded_label(id)),
                };
            }
            let dead_main = main_unavailable(app, i, snap);
            let base = match &identity {
                Some(id) => pin_label(id),
                None if dead_main => "main\u{b7}unavailable".to_string(),
                None => t.name.clone(),
            };
            // Dead main keeps its full honest label
            // (refs #645), never ellipsized to `main…`
            // and never a wrong live pane's name.
            let name = if dead_main {
                format!("{base}{suffix}")
            } else {
                format!("{}{}", ellipsize(&base, 14), suffix)
            };
            // Focused full pin: `⚑ ╭ 1 local·claude ╮`
            // (x is chrome-stamped over the trailing
            // space). Main with a known pane returned
            // its identity above; dead main reads
            // `main\u{b7}unavailable` (refs #645); main
            // with no saved pane yet keeps `main`.
            if i == app.active_tab {
                match number {
                    Some(n) => format!("{flag}\u{256d} {n} {name} \u{256e}"),
                    None => format!("{flag}\u{256d} {name} \u{256e}"),
                }
            } else {
                match number {
                    Some(n) => format!("  {n} {name}  "),
                    None => format!("  {name}  "),
                }
            }
        })
        .collect()
}

/// Full tab name for hover + ≡ menu rows (refs #646):
/// never ellipsized, never folded — a capped/folded
/// label's hover names the whole tab, a dead pin/plain
/// tab says unavailable, and the split count rides
/// along. Every drawn tab cell hovers this.
pub(crate) fn tab_full_name(
    app: &App,
    i: usize,
    snap: Option<&hc::Snapshot>,
) -> String {
    let Some(t) = app.tabs.get(i) else {
        return String::new();
    };
    let count = if i == app.active_tab {
        app.split.as_ref().map_or(1, |tree| tree.pane_count())
    } else {
        t.split.as_ref().map_or(1, |tree| tree.pane_count())
    };
    let suffix = if count > 1 {
        format!("\u{b7}{count}p")
    } else {
        String::new()
    };
    let dead = snap.is_some_and(|snap| {
        if let Some(pin) = &t.pin {
            !snap.terminals.iter().any(|x| app.pin_matches(snap, pin, x))
        } else if t.flagged || is_main_tab(app, i) {
            false
        } else {
            // Plain tab whose saved pane is gone (or
            // present only as an unavailable slot).
            t.selected_address.as_ref().is_some_and(|a| {
                match snap.terminals.iter().find(|x| &x.address == a) {
                    None => true,
                    Some(x) => app.entry_unavailable(x),
                }
            })
        }
    });
    let base = if t.flagged {
        t.name.clone()
    } else if let Some((_, t_id, host, pane)) =
        main_identity_parts(app, i, snap)
    {
        // Uncapped identity: hover/menu name what the
        // capped bar label ellipsized away.
        format!("{t_id}\u{b7}{host}\u{b7}{pane}")
    } else if let Some(id) = tab_identity(app, i, snap) {
        pin_label(&id)
    } else if main_unavailable(app, i, snap) {
        // Dead main (refs #645): hover/menu say the
        // same honest name as the bar label.
        "main\u{b7}unavailable".to_string()
    } else if is_main_tab(app, i) {
        "main".to_string()
    } else {
        t.name.clone()
    };
    // A plain named tab whose label folds to its
    // pane's identity still names the tab itself —
    // twelve plain tabs on one pane must not hover /
    // menu-row as twelve identical `local·claude`.
    let base = if !t.flagged
        && t.pin.is_none()
        && !is_main_tab(app, i)
        && base != t.name
        && !t.name.is_empty()
    {
        format!("{} \u{b7} {base}", t.name)
    } else {
        base
    };
    if dead {
        format!("{base}{suffix} \u{b7} unavailable")
    } else {
        format!("{base}{suffix}")
    }
}

/// Merged-row abnormal suffix text (refs #487/#646):
/// share / read-failed / scrollback for the selected
/// pane, None while normal. One source for draw,
/// chrome targets and tab hit-testing, so the cells
/// it reserves are the cells it draws in — a click
/// there never switches a tab hidden underneath.
pub(crate) fn merged_suffix_text(
    app: &App,
    snap: &hc::Snapshot,
    icons: config::IconSet,
) -> Option<String> {
    let term = snap.terminals.get(app.selected);
    let share = term
        .and_then(|t| app.sharing.share_for(&t.address))
        .map(|s| s.header(icons == config::IconSet::Ascii));
    let read = term
        .is_some_and(|t| t.read_error.is_some())
        .then(|| format!("{} read", status_symbol(StatusKind::Error, icons)));
    let scroll = (app.attach_scrollback > 0)
        .then(|| format!("\u{2191}{}", app.attach_scrollback));
    let parts: Vec<String> =
        [share, read, scroll].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Reserved merged-suffix width for a layout call:
/// the suffix only shows in the merged row (cluster
/// present), so only then does it reserve cells.
pub(crate) fn tab_suffix_w(
    app: &App,
    snap: &hc::Snapshot,
    icons: config::IconSet,
    cluster_x: Option<usize>,
) -> usize {
    if cluster_x.is_none() {
        return 0;
    }
    merged_suffix_text(app, snap, icons)
        .map_or(0, |t| display_width(&t))
}

/// Brand in the tab bar: glyph-only `>_ ` (3 cells) while
/// tabs exist — space is expensive, the wordmark earns its
/// cells only in the no-tab state, where nothing else
/// claims the row. Draw and tab click regions share this.
pub(crate) fn brand_text(has_tabs: bool) -> &'static str {
    if has_tabs { ">_ " } else { ">_ herdr-rtui " }
}

pub(crate) fn brand_width(has_tabs: bool) -> usize {
    display_width(brand_text(has_tabs))
}

/// Click regions (x_start, x_end_exclusive, tab index) for
/// the tab bar, shared by draw and mouse hit-test. Tabs
/// that would run into the right live/demo marker are
/// windowed around active.
pub(crate) fn tab_regions(width: u16, app: &App, right_len: usize) -> Vec<(u16, u16, usize)> {
    tab_regions_snap(
        width,
        app,
        right_len,
        None,
        None,
        true,
        config::IconSet::Unicode,
    )
}

/// `cluster_x`: left edge of the merged-row pane-icon
/// cluster (refs #487) when it is showing; left tabs
/// window before it so a tab never slides under the
/// icons. `plus_shown`: the `+` sits right after the
/// brand (`>_ + 1lc …`), so left tabs start two cells
/// later; with click chrome off there is no `+` and no
/// wasted cells.
pub(crate) fn tab_regions_snap(
    width: u16,
    app: &App,
    right_len: usize,
    snap: Option<&hc::Snapshot>,
    cluster_x: Option<usize>,
    plus_shown: bool,
    icons: config::IconSet,
) -> Vec<(u16, u16, usize)> {
    tab_bar_layout(width, app, right_len, snap, cluster_x, plus_shown, icons, 0)
        .regions
}

/// Whole tab-bar layout (refs #646): visible tab
/// regions, the `+N` overflow marker for windowed-out
/// tabs (never silently dropped — the ≡ menu lists
/// every tab), the hidden tab indices, and the
/// reserved merged-suffix cells. Draw, chrome targets
/// and mouse hit-testing all read this one layout, so
/// every drawn cell does what its hover says: the
/// suffix never stamps over a label, the marker never
/// sits on a tab, and the active tab always shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TabBarLayout {
    pub(crate) regions: Vec<(u16, u16, usize)>,
    /// `(x_start, x_end_exclusive, hidden_count)`.
    pub(crate) overflow: Option<(u16, u16, usize)>,
    pub(crate) hidden: Vec<usize>,
    /// Reserved merged-suffix cells `(x_start, x_end)`.
    pub(crate) suffix: Option<(u16, u16)>,
}

pub(crate) fn tab_bar_layout(
    width: u16,
    app: &App,
    right_len: usize,
    snap: Option<&hc::Snapshot>,
    cluster_x: Option<usize>,
    plus_shown: bool,
    icons: config::IconSet,
    suffix_w: usize,
) -> TabBarLayout {
    let labels = tab_labels_snap(app, snap, icons);
    let brand = brand_width(!app.tabs.is_empty());
    let left_start = brand
        + if plus_shown && !app.tabs.is_empty() { 2 } else { 0 };
    // Main identity sits immediately left of the
    // merged icon cluster (one clear cell), growing
    // leftward as the name lengthens; the icons are
    // fixed at the right edge and never move for it
    // (refs #627). Without the cluster (split view,
    // chrome off, narrow) main anchors most right,
    // just left beside the live/demo marker. At tiny
    // widths main ellipsizes before the active left
    // tab vanishes (refs #646).
    let main_idx = (0..app.tabs.len()).rev().find(|&i| is_main_tab(app, i));
    let main_region = main_idx.map(|i| {
        let w = display_width(&labels[i]);
        let x1 = match cluster_x {
            Some(cx) => cx.saturating_sub(1),
            None => (width as usize).saturating_sub(right_len + 1),
        };
        let mut x0 = x1.saturating_sub(w).max(brand.min(x1));
        if app.active_tab != i {
            // Keep at least a capped active tab + gap
            // left of main; main identity ellipsizes.
            let keep = (left_start + 8).min(x1.saturating_sub(4));
            x0 = x0.max(keep);
        }
        if x0 >= x1 && x1 > 0 {
            x0 = x1 - 1;
        }
        (x0 as u16, x1 as u16, i)
    });
    let mut left_end = main_region
        .map(|(x0, _, _)| (x0 as usize).saturating_sub(2))
        .unwrap_or_else(|| (width as usize).saturating_sub(right_len + 1));
    if main_region.is_none() {
        if let Some(cx) = cluster_x {
            left_end = left_end.min(cx.saturating_sub(2));
        }
    }
    // Reserve the merged suffix left of main/cluster
    // (refs #646): left tabs window before it, its
    // cells belong to no tab. The active tab outranks
    // the suffix — a long suffix ellipsizes into what
    // is left instead of pushing the active tab out.
    let mut suffix = None;
    if suffix_w > 0 && cluster_x.is_some() {
        let anchor = main_region
            .map(|(x0, _, _)| x0 as usize)
            .unwrap_or_else(|| cluster_x.unwrap());
        let end = anchor.saturating_sub(2);
        let active_left = Some(app.active_tab) != main_idx
            && app.active_tab < app.tabs.len();
        let min_start = left_start + if active_left { 7 } else { 0 };
        let start = end.saturating_sub(suffix_w).max(min_start);
        if end > start {
            suffix = Some((start as u16, end as u16));
            left_end = left_end.min(start.saturating_sub(1));
        }
    }
    let left: Vec<usize> = (0..app.tabs.len())
        .filter(|&i| Some(i) != main_idx)
        .collect();
    let width_of = |i: usize| display_width(&labels[i]);
    let fits_all = left.is_empty()
        || left_start
            + left.iter().map(|&i| width_of(i) + 1).sum::<usize>()
            - 1
            <= left_end;
    let mut visible: Vec<usize> = Vec::new();
    if fits_all {
        visible = left.clone();
    } else if left_end > left_start {
        // Window around the active tab, reserving the
        // `+N` marker cells up front so the marker
        // never stamps over a label.
        let marker_w = 1 + left.len().to_string().len();
        let avail_end = left_end.saturating_sub(marker_w + 1);
        let total_from = |from: usize| -> usize {
            left_start
                + left[from..]
                    .iter()
                    .map(|&i| width_of(i) + 1)
                    .sum::<usize>()
        };
        let mut start = 0usize;
        while start < left.len()
            && left[start] != app.active_tab
            && total_from(start) > avail_end
        {
            start += 1;
        }
        let mut x = left_start;
        for &i in &left[start..] {
            let w = width_of(i);
            if x + w <= avail_end {
                visible.push(i);
                x += w + 1;
            } else if i == app.active_tab && x < avail_end {
                // Active label caps into what is left.
                visible.push(i);
                x = avail_end + 1;
            } else if i == app.active_tab {
                // No room left: drop trailing non-active
                // tabs until the active one fits capped.
                while x >= avail_end {
                    let Some(pos) = visible
                        .iter()
                        .rposition(|&j| j != app.active_tab)
                    else {
                        break;
                    };
                    let dropped = visible.remove(pos);
                    x = x.saturating_sub(width_of(dropped) + 1);
                }
                if x < avail_end {
                    visible.push(i);
                    x = avail_end + 1;
                }
            }
            // Non-active tabs that do not fit are
            // hidden behind +N, later ones still tried
            // only while the active tab is unseen.
            if visible.contains(&app.active_tab) && x > avail_end {
                break;
            }
        }
        if !visible.contains(&app.active_tab)
            && left.contains(&app.active_tab)
        {
            // Last resort (tiny width): active alone,
            // capped — it never vanishes.
            visible = vec![app.active_tab];
        }
        visible.sort_unstable();
    }
    let hidden: Vec<usize> = left
        .iter()
        .copied()
        .filter(|i| !visible.contains(i))
        .collect();
    // Lay visible tabs out; the last visible cell
    // boundary leaves room for the marker when tabs
    // are hidden.
    let marker_w = if hidden.is_empty() {
        0
    } else {
        1 + hidden.len().to_string().len()
    };
    let tabs_end = if hidden.is_empty() {
        left_end
    } else {
        left_end.saturating_sub(marker_w + 1)
    };
    let mut regions = Vec::new();
    let mut x = left_start;
    for &i in &visible {
        if x >= tabs_end.max(left_start) && !(regions.is_empty() && x < left_end) {
            break;
        }
        let cap = if hidden.is_empty() { left_end } else { tabs_end };
        let x1 = (x + width_of(i)).min(cap.max(x + 1).min(left_end));
        if x1 > x {
            regions.push((x as u16, x1 as u16, i));
        }
        x = x1 + 1;
    }
    // A visible tab the cap squeezed out entirely is
    // hidden too — recount so +N never lies.
    let shown: Vec<usize> = regions.iter().map(|(_, _, i)| *i).collect();
    let hidden: Vec<usize> = left
        .iter()
        .copied()
        .filter(|i| !shown.contains(i))
        .collect();
    let overflow = if hidden.is_empty() {
        None
    } else {
        let mw = 1 + hidden.len().to_string().len();
        let mx = regions
            .last()
            .map(|(_, x1, _)| *x1 as usize + 1)
            .unwrap_or(left_start);
        // Marker must fit inside left_end; shrink the
        // last region (never below 3 cells) if needed.
        if mx + mw > left_end {
            if let Some(last) = regions.last_mut() {
                let want_end = left_end.saturating_sub(mw + 1);
                if want_end >= last.0 as usize + 3 {
                    last.1 = want_end as u16;
                }
            }
        }
        let mx = regions
            .last()
            .map(|(_, x1, _)| *x1 as usize + 1)
            .unwrap_or(left_start);
        (mx + mw <= left_end.max(mx + mw))
            .then_some((mx as u16, (mx + mw) as u16, hidden.len()))
    };
    if let Some(region) = main_region {
        if region.1 > region.0 {
            regions.push(region);
        }
    }
    TabBarLayout {
        regions,
        overflow,
        hidden,
        suffix,
    }
}

pub(crate) fn tab_at(width: u16, app: &App, right_len: usize, x: u16) -> Option<usize> {
    tab_at_snap(
        width,
        app,
        right_len,
        x,
        None,
        None,
        true,
        config::IconSet::Unicode,
    )
}

pub(crate) fn tab_at_snap(
    width: u16,
    app: &App,
    right_len: usize,
    x: u16,
    snap: Option<&hc::Snapshot>,
    cluster_x: Option<usize>,
    plus_shown: bool,
    icons: config::IconSet,
) -> Option<usize> {
    tab_regions_snap(width, app, right_len, snap, cluster_x, plus_shown, icons)
        .into_iter()
        .find(|(a, b, _)| x >= *a && x < *b)
        .map(|(_, _, i)| i)
}

/// Merged top row (refs #487): single pane and stack
/// expanded pane give their header row back to the pane;
/// the focused pane's icons live in the tab row instead.
/// Split view keeps per-pane headers, zoom keeps its
/// header (no tab row to merge into), a hidden tab bar
/// keeps the header (icons would have nowhere to go),
/// and an unavailable pin keeps its named title row.
pub(crate) fn merged_top_row(geo: &Geometry, cfg: &config::Config, app: &App, snap: &hc::Snapshot) -> bool {
    if !cfg.show_tab_bar || app.zoom.is_some() || geo.tab_bar.height == 0 {
        return false;
    }
    let Some(output) = geo.output else { return false };
    if snap.terminals.get(app.selected).is_none()
        || app.pin_unavailable(snap).is_some()
    {
        return false;
    }
    let bordered = cfg.border_style.border_type().is_some();
    match visible_panes(app, snap, output, bordered) {
        // No tree / selection outside the tree / frame
        // too small for the split: selected pane alone.
        None => true,
        // Stack: only the expanded pane is a pane rect.
        Some(panes) => panes.len() == 1,
    }
}

/// Five merged-row icons (`▤ | - ↗ ×`), one cell each
/// with one clear cell between: 9 cells, fixed slots.
/// The flag lives beside the active tab label instead
/// (refs #631), so no empty flag slot is reserved.
pub(crate) const MERGED_CLUSTER_W: usize = 9;

/// Left edge of the merged icon cluster, or None when
/// the cluster is not showing (not merged, click chrome
/// off, or frame too narrow for chrome). The cluster
/// is fixed at the right edge — one clear cell before
/// the live/demo marker — so a longer main identity
/// grows leftward and never moves the icons (refs
/// #627: moving icons are hard to reach).
pub(crate) fn merged_cluster_x(
    geo: &Geometry,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
) -> Option<usize> {
    if cfg.click_bar == config::ClickBar::Off
        || geo.tab_bar.width < 40
        || !merged_top_row(geo, cfg, app, snap)
    {
        return None;
    }
    let width = geo.tab_bar.width as usize;
    let right_len = tab_bar_right_len(snap, cfg);
    Some(width.saturating_sub(right_len + 1 + MERGED_CLUSTER_W))
}

/// Sidebar title rows (refs #487): the `machines`
/// header word is gone — the tree starts at the top,
/// aligned with pane content. Only the zoomed sidebar
/// keeps its title row (full-screen surface, no tab
/// row above it).
pub(crate) fn sidebar_title_rows(app: &App) -> u16 {
    if app.zoom == Some(FocusPane::Sidebar) { 1 } else { 0 }
}


/// Right-end state marker: live is the expected default, so a
/// single vivid symbol; demo / no-hc are abnormal and keep
/// their word so demo never looks real.
pub(crate) fn tab_bar_right(snap: &hc::Snapshot, cfg: &config::Config) -> String {
    if snap.live && snap.stale {
        format!("{} stale ", status_symbol(StatusKind::Demo, cfg.icons))
    } else if snap.live {
        format!("{} ", status_symbol(StatusKind::Live, cfg.icons))
    } else if snap.hc_missing {
        format!("{} no hc ", status_symbol(StatusKind::Demo, cfg.icons))
    } else {
        format!("{} demo ", status_symbol(StatusKind::Demo, cfg.icons))
    }
}

/// Cells reserved at the tab bar's right end: the
/// live/demo marker only. The Report issue tab button was
/// removed (refs #398, space audit 4: 13 cells @100);
/// report stays in the ≡ menu, `--report-issue`, and
/// the report-issue mod.
pub(crate) fn tab_bar_right_len(snap: &hc::Snapshot, cfg: &config::Config) -> usize {
    display_width(&tab_bar_right(snap, cfg))
}

/// Zellij-style top tab bar (#97 real tabs): brand, rounded
/// accent active tab, dim inactive tabs — click a tab or
/// prefix+n/p/1..9 to switch, `+` new tab, prefix+x
/// close. Live/demo marker at the right.
/// Blend a colour toward another (host fill muted for
/// folded tabs so focused full fill still wins).
pub(crate) fn blend_color(a: Color, b: Color, keep_a: f32) -> Color {
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let mix = |x: u8, y: u8| {
                (x as f32 * keep_a + y as f32 * (1.0 - keep_a)).round() as u8
            };
            Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
        }
        _ => a,
    }
}

pub(crate) fn draw_tab_bar(
    f: &mut Frame,
    area: ratatui::layout::Rect,
    snap: &hc::Snapshot,
    cfg: &config::Config,
    app: &App,
    layout: &LayoutState,
    geo: &Geometry,
    // Abnormal-state suffix for the merged row (share /
    // read-failed / scrollback, refs #487): the pane
    // header that carried it is gone, so it sits left of
    // the icon cluster, only while it is true.
    merged_suffix: Option<(String, Style)>,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let chrome = color(&cfg.palette.chrome);
    let space = current_space_color(app, snap, cfg);
    let dim = Style::default().fg(color(&cfg.palette.dim)).bg(chrome);
    let right = tab_bar_right(snap, cfg);
    let right_len = tab_bar_right_len(snap, cfg);
    let labels = tab_labels_snap(app, Some(snap), cfg.icons);
    let cluster_x = merged_cluster_x(geo, cfg, app, snap);
    let suffix_w = merged_suffix
        .as_ref()
        .map_or(0, |(text, _)| display_width(text));
    let bar = tab_bar_layout(
        area.width,
        app,
        right_len,
        Some(snap),
        cluster_x,
        cfg.click_bar != config::ClickBar::Off,
        cfg.icons,
        suffix_w,
    );
    let regions = &bar.regions;
    let brand = brand_text(!app.tabs.is_empty());
    let mut spans = vec![Span::styled(
        brand,
        Style::default().fg(space).bg(chrome).add_modifier(Modifier::BOLD),
    )];
    let mut used = brand_width(!app.tabs.is_empty());
    let mut marker_drawn = false;
    for (x0, x1, i) in regions {
        // `+N` overflow marker (refs #646) in its
        // reserved cells, before main / the suffix.
        if !marker_drawn {
            if let Some((mx0, mx1, hidden)) = bar.overflow {
                if mx0 < *x0 {
                    let gap = (mx0 as usize).saturating_sub(used);
                    if gap > 0 {
                        spans.push(Span::styled(
                            " ".repeat(gap),
                            Style::default().bg(chrome),
                        ));
                        used += gap;
                    }
                    let marker = format!("+{hidden}");
                    let mw = display_width(&marker);
                    spans.push(Span::styled(
                        marker,
                        Style::default()
                            .fg(color(&cfg.palette.accent))
                            .bg(chrome)
                            .add_modifier(Modifier::BOLD),
                    ));
                    used += mw;
                    let _ = mx1;
                    marker_drawn = true;
                }
            }
        }
        let gap = (*x0 as usize).saturating_sub(used);
        if gap > 0 {
            spans.push(Span::styled(" ".repeat(gap), Style::default().bg(chrome)));
            used += gap;
        }
        // Region may cap a long label before the merged
        // cluster (refs #487): ellipsize, never overflow.
        let region_w = x1.saturating_sub(*x0) as usize;
        let label_owned = ellipsize(&labels[*i], region_w);
        let label_w = display_width(&label_owned);
        // Flag beside the active label (refs #631) sits
        // on chrome, left of the fill/caps; the chrome
        // stamp restyles the glyph cell on hover/press.
        let flag_prefix = format!("{} ", flag_glyph(cfg.icons));
        let label_rest;
        let label = if *i == app.active_tab {
            match label_owned.strip_prefix(&flag_prefix) {
                Some(rest) => {
                    spans.push(Span::styled(
                        flag_prefix.clone(),
                        Style::default()
                            .fg(color(&cfg.palette.dim))
                            .bg(chrome),
                    ));
                    label_rest = rest.to_string();
                    &label_rest
                }
                None => &label_owned,
            }
        } else {
            &label_owned
        };
        // Host group colour fill per host (refs #409
        // variant 2): every identity tab fills in its
        // host colour — focused full + bold + caps,
        // folded `1lc` muted fill, active-folded full
        // fill bold. Status colour fg when the pane
        // needs you / is gone.
        let pin = tab_identity(app, *i, Some(snap));
        let host_tint = pin.as_ref().and_then(|p| {
            machine_color_hex(&p.machine, cfg).map(|hex| color(&hex))
        });
        let focused = tab_focused_full(app, *i, Some(snap));
        if app.tabs[*i].flagged && *i != app.active_tab {
            // Folded flagged layout (`1b\u{b7}4p`): muted
            // space fill like a folded pin, full typed
            // name on hover (refs #631).
            let fill = blend_color(space, chrome, 0.45);
            spans.push(Span::styled(
                label.clone(),
                Style::default().fg(fg_on(fill)).bg(fill),
            ));
        } else if pin.is_some() && !focused {
            let host = host_tint.unwrap_or(space);
            let active = *i == app.active_tab;
            let fill = if active {
                host
            } else {
                blend_color(host, chrome, 0.45)
            };
            let status_fg = pin.as_ref().and_then(|p| {
                match snap.terminals.iter().find(|t| app.pin_matches(snap, p, t)) {
                    None => status_style(StatusKind::Error, cfg).fg,
                    Some(t) => match status_kind(t.status.as_deref()) {
                        Some(k @ (StatusKind::Blocked | StatusKind::Error)) => {
                            status_style(k, cfg).fg
                        }
                        _ => None,
                    },
                }
            });
            let mut style = Style::default()
                .fg(status_fg.unwrap_or_else(|| fg_on(fill)))
                .bg(fill);
            if active || status_fg.is_some() {
                style = style.add_modifier(Modifier::BOLD);
            }
            spans.push(Span::styled(label.clone(), style));
        } else if is_main_tab(app, *i) && pin.is_some() {
            // Main identity focused (refs #627): same
            // full text as unfocused, vividness only —
            // full host fill + bold, no caps.
            let fill = host_tint.unwrap_or(space);
            spans.push(Span::styled(
                label.clone(),
                Style::default()
                    .fg(fg_on(fill))
                    .bg(fill)
                    .add_modifier(Modifier::BOLD),
            ));
        } else if *i == app.active_tab
            && label.starts_with('\u{256d}')
            && label.ends_with('\u{256e}')
            && label.chars().count() >= 2
        {
            // Rounded caps + fill in the host colour
            // (space colour for non-identity tabs).
            // A label capped by a tiny region lost its
            // caps to ellipsizing — draw it plain below
            // instead of underflowing (refs #646).
            let inner: String = label
                .chars()
                .skip(1)
                .take(label.chars().count() - 2)
                .collect();
            let fill = host_tint.unwrap_or(space);
            spans.push(Span::styled("\u{256d}", Style::default().fg(fill).bg(chrome)));
            spans.push(Span::styled(
                inner,
                Style::default()
                    .fg(fg_on(fill))
                    .bg(fill)
                    .add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled("\u{256e}", Style::default().fg(fill).bg(chrome)));
        } else if *i == app.active_tab {
            let fill = host_tint.unwrap_or(space);
            spans.push(Span::styled(
                label.clone(),
                Style::default()
                    .fg(fg_on(fill))
                    .bg(fill)
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(label.clone(), dim));
        }
        used += label_w;
    }
    if !marker_drawn {
        if let Some((mx0, _, hidden)) = bar.overflow {
            let gap = (mx0 as usize).saturating_sub(used);
            if gap > 0 {
                spans.push(Span::styled(
                    " ".repeat(gap),
                    Style::default().bg(chrome),
                ));
                used += gap;
            }
            let marker = format!("+{hidden}");
            used += display_width(&marker);
            spans.push(Span::styled(
                marker,
                Style::default()
                    .fg(color(&cfg.palette.accent))
                    .bg(chrome)
                    .add_modifier(Modifier::BOLD),
            ));
        }
    }
    let pad = (area.width as usize).saturating_sub(used + right_len);
    spans.push(Span::styled(" ".repeat(pad), Style::default().bg(chrome)));
    let kind = if snap.live && !snap.stale { StatusKind::Live } else { StatusKind::Demo };
    let mut sym = status_span(kind, cfg);
    sym.style = sym.style.bg(chrome);
    spans.push(sym);
    spans.push(Span::styled(
        right.chars().skip(1).collect::<String>(),
        dim,
    ));
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(chrome)),
        area,
    );
    // Merged-row abnormal suffix (refs #487/#646) in
    // the cells the layout reserved for it, ending two
    // clear cells before main/cluster — never stamped
    // over a tab label, so its cells click nothing.
    if let (Some((text, style)), Some((sx0, sx1))) =
        (merged_suffix, bar.suffix)
    {
        let room = sx1.saturating_sub(sx0) as usize;
        let text = ellipsize(&text, room);
        let w = display_width(&text);
        if w > 0 && sx1 as usize >= w {
            f.buffer_mut().set_stringn(
                area.x + sx1 - w as u16,
                area.y,
                &text,
                w,
                style.bg(chrome),
            );
        }
    }
    // M1 chrome (refs #301): tab close ×, new tab +, and
    // the merged pane icons (refs #487), hover/press
    // styling stamped over the bar. Colour marks them
    // clickable; no brackets.
    let targets: Vec<ChromeTarget> = chrome_targets(f.area(), cfg, app, snap, layout)
        .into_iter()
        .filter(|t| t.y == area.y)
        .collect();
    stamp_chrome(f, &targets, app, cfg, chrome);
}
