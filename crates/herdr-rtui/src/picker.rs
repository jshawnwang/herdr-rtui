//! Mod picker: picker rows, filtering, drawing and
//! switching the active mod.
//!
//! Principle: UI (primary), Mods fit the layout (secondary), Fish shell style (secondary).
//! Class: identity.
//! Boundary: list-first mod picker with short labels and preview before commit; Esc cancels.
//! Stock upstream: works — rtui picker over installed mods.

use crate::config;
use crate::{Block, Borders, Clear, Frame, HerdrData, Line, ModWatcher, Modifier, Paragraph, Span, Style, color};

/// One row in the mod picker overlay (#175): a group header
/// or an entry (index into `ModPicker::filtered`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickerRow {
    /// "(none — turn off mods)" row (#195), always first.
    NoneEntry,
    Header(config::ModSourceKind),
    Entry(usize),
    Empty,
}

/// TUI mod picker state (#175): modal overlay listing
/// bundled + installed mods, type-to-filter, Enter switches
/// without restart. Pure state transitions (no TTY) so
/// filter/navigation are unit-testable; the TUI loop owns
/// the actual watcher swap.
#[derive(Debug, Clone)]
pub(crate) struct ModPicker {
    pub(crate) entries: Vec<config::ModInfo>,
    /// Static universal verdict per entry (refs #772),
    /// computed once at open by scanning source — no
    /// mod code runs to verdict a mod the user has not
    /// picked yet. Parallel to `entries`; row order is
    /// the discovery order and never reorders.
    pub(crate) verdicts: Vec<crate::verdict::StaticVerdict>,
    pub(crate) filter: String,
    /// Choice index: 0 is the None/close row when it is
    /// visible (filter empty or matching "none"), then the
    /// `filtered()` entries in order.
    selected: usize,
    /// Whether a mod is currently enabled (docked or
    /// place=none); drives the current marker and the
    /// preselected row.
    mod_enabled: bool,
    /// First visible row index into `rows()` (scroll window).
    pub(crate) scroll: usize,
    /// Last switch/set-default error, shown in the overlay;
    /// the old mod keeps running on a failed switch.
    pub(crate) error: Option<String>,
    /// Transient confirmation (e.g. default saved).
    pub(crate) notice: Option<String>,
}

impl ModPicker {
    pub(crate) fn new(entries: Vec<config::ModInfo>, current_name: &str, mod_enabled: bool) -> Self {
        let verdicts = entries
            .iter()
            .map(|entry| crate::verdict::static_verdict_for_dir(&entry.dir))
            .collect();
        let mut picker = ModPicker {
            entries,
            verdicts,
            filter: String::new(),
            selected: 0,
            mod_enabled,
            scroll: 0,
            error: None,
            notice: None,
        };
        // Start on the enabled mod so Enter toggles it off
        // (#195) and the current marker is in view; with no
        // mod enabled, start on the None row.
        if mod_enabled {
            if let Some(i) = picker
                .filtered()
                .iter()
                .position(|&ei| picker.entries[ei].name == current_name)
            {
                picker.selected = i + 1;
            }
        }
        picker
    }

    /// The None/close row shows while the filter is empty or
    /// matches "none"/"close", so filtering to a mod name
    /// does not leave a stray close row in the way.
    fn none_visible(&self) -> bool {
        let f = self.filter.to_lowercase();
        f.is_empty() || "none".contains(&f) || "close".contains(&f)
    }

    fn choice_count(&self) -> usize {
        self.filtered().len() + usize::from(self.none_visible())
    }

    pub(crate) fn selected_is_none(&self) -> bool {
        self.none_visible() && self.selected == 0
    }

    /// Entry indices matching the filter (case-insensitive
    /// substring on the mod name), group order preserved.
    pub(crate) fn filtered(&self) -> Vec<usize> {
        let needle = self.filter.to_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                needle.is_empty()
                    || config::mod_name_matches_filter(&m.name, &needle)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Display rows: None/close first (#195), then Bundled
    /// header + entries, then Installed header + entries
    /// (empty groups omitted; one Empty row when nothing
    /// matches and the None row is filtered out).
    pub(crate) fn rows(&self) -> Vec<PickerRow> {
        let filtered = self.filtered();
        if filtered.is_empty() && !self.none_visible() {
            return vec![PickerRow::Empty];
        }
        let mut rows = Vec::new();
        if self.none_visible() {
            rows.push(PickerRow::NoneEntry);
        }
        for source in [config::ModSourceKind::Bundled, config::ModSourceKind::Installed] {
            let group: Vec<usize> = filtered
                .iter()
                .enumerate()
                .filter(|(_, &ei)| self.entries[ei].source == source)
                .map(|(fi, _)| fi)
                .collect();
            if !group.is_empty() {
                rows.push(PickerRow::Header(source));
                rows.extend(group.into_iter().map(PickerRow::Entry));
            }
        }
        rows
    }

    pub(crate) fn selected_entry(&self) -> Option<&config::ModInfo> {
        if self.selected_is_none() {
            return None;
        }
        let idx = self.selected - usize::from(self.none_visible());
        self.filtered().get(idx).map(|&ei| &self.entries[ei])
    }

    pub(crate) fn move_sel(&mut self, delta: i32) {
        let count = self.choice_count();
        if count == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as i32 + delta).clamp(0, count as i32 - 1) as usize;
    }

    pub(crate) fn push_filter(&mut self, c: char) {
        self.filter.push(c);
        self.selected = 0;
        self.scroll = 0;
        self.error = None;
    }

    pub(crate) fn pop_filter(&mut self) {
        self.filter.pop();
        self.selected = 0;
        self.scroll = 0;
        self.error = None;
    }

    /// Keep the selected row inside a `visible`-row window.
    pub(crate) fn ensure_visible(&mut self, visible: usize) {
        if visible == 0 {
            return;
        }
        let rows = self.rows();
        let want = if self.selected_is_none() {
            PickerRow::NoneEntry
        } else {
            PickerRow::Entry(self.selected - usize::from(self.none_visible()))
        };
        let sel_row = rows.iter().position(|r| *r == want).unwrap_or(0);
        if sel_row < visible {
            self.scroll = 0;
        } else if sel_row < self.scroll {
            self.scroll = sel_row;
        } else if sel_row >= self.scroll + visible {
            self.scroll = sel_row + 1 - visible;
        }
        self.scroll = self.scroll.min(rows.len().saturating_sub(visible));
    }
}

/// Overlay rect for the picker: centered, wide enough for
/// mod names + place, tall enough for the list up to the
/// frame. Shared by draw and mouse hit-testing.
pub(crate) fn picker_rect(area: ratatui::layout::Rect, row_count: usize) -> ratatui::layout::Rect {
    let width = 68.min(area.width.saturating_sub(4)).max(10);
    // border(2) + filter(1) + rows + footer(2)
    let height = ((row_count + 5) as u16)
        .min(area.height.saturating_sub(2))
        .max(7)
        .min(area.height.max(1));
    ratatui::layout::Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

/// List rows visible inside a picker of `row_count` rows on
/// a frame `frame_height` tall.
pub(crate) fn picker_visible_rows(frame_height: u16, row_count: usize) -> usize {
    let rect = picker_rect(
        ratatui::layout::Rect::new(0, 0, 100, frame_height),
        row_count,
    );
    rect.height.saturating_sub(5) as usize
}

/// Centered mod picker overlay (#175), drawn last like the
/// help overlay. Click a row to switch to it; Esc cancels.
pub(crate) fn draw_picker(
    f: &mut Frame,
    cfg: &config::Config,
    picker: &ModPicker,
    current_name: &str,
    overlay_names: &[String],
) {
    let mod_enabled = picker.mod_enabled;
    let area = f.area();
    if area.width < 10 || area.height < 5 {
        return;
    }
    let rows = picker.rows();
    let rect = picker_rect(area, rows.len());
    let visible = rect.height.saturating_sub(5) as usize;
    let scroll = picker.scroll.min(rows.len().saturating_sub(visible));
    let accent = Style::default().fg(color(&cfg.palette.accent));
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let sel_style = Style::default()
        .fg(color(&cfg.palette.accent))
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled("filter: ", dim),
        Span::styled(
            if picker.filter.is_empty() {
                "(type to filter)".to_string()
            } else {
                picker.filter.clone()
            },
            accent,
        ),
    ]));
    for row in rows.iter().skip(scroll).take(visible) {
        match row {
            PickerRow::Header(source) => lines.push(Line::from(Span::styled(
                match source {
                    config::ModSourceKind::Bundled => "Bundled",
                    config::ModSourceKind::Installed => "Installed",
                    config::ModSourceKind::Project => "Project",
                },
                accent.add_modifier(Modifier::BOLD),
            ))),
            PickerRow::Empty => lines.push(Line::from(Span::styled(
                "  (no mods match — Esc cancels)",
                dim,
            ))),
            PickerRow::NoneEntry => {
                let marker = if picker.selected_is_none() { "▸ " } else { "  " };
                let current = if mod_enabled { "" } else { " ●" };
                let text = format!("{marker}(none — turn off mods){current}");
                lines.push(Line::from(Span::styled(
                    text,
                    if picker.selected_is_none() {
                        sel_style
                    } else {
                        Style::default().fg(color(&cfg.palette.foreground))
                    },
                )));
            }
            PickerRow::Entry(fi) => {
                let entry_index = picker.filtered()[*fi];
                let entry = &picker.entries[entry_index];
                let verdict = &picker.verdicts[entry_index];
                let chosen = !picker.selected_is_none()
                    && *fi == picker.selected - usize::from(picker.none_visible());
                let marker = if chosen { "▸ " } else { "  " };
                // ● = enabled dock mod (#195) or a mod open
                // as overlay (#192).
                let current = if (mod_enabled && entry.name == current_name)
                    || overlay_names.iter().any(|n| n == &entry.name)
                {
                    " ●"
                } else {
                    ""
                };
                let place = match &entry.overlay {
                    // #192: overlay mods float; label the kind.
                    Some(o) => format!("  [overlay:{}]", o.kind_or_default().label()),
                    None => entry
                        .place
                        .as_deref()
                        .map(|p| format!("  [{p}]"))
                        .unwrap_or_default(),
                };
                let broken = if entry.main.is_none() {
                    "  (no entry file)"
                } else if entry.manifest_error.is_some() {
                    "  (mod.json error)"
                } else {
                    ""
                };
                // Static universal verdict (refs #772):
                // compact, colour does the work, right
                // after the name so a narrow frame
                // truncates place/broken before it.
                let verdict_color = match verdict.universal {
                    Some(crate::verdict::Level::Compatible) => "#1a7f37",
                    Some(crate::verdict::Level::Partial) => "#9a6200",
                    None => cfg.palette.dim.as_str(),
                };
                let base_style = if chosen {
                    sel_style
                } else {
                    Style::default().fg(color(&cfg.palette.foreground))
                };
                let verdict_style = if chosen {
                    sel_style.fg(color(verdict_color))
                } else {
                    Style::default().fg(color(verdict_color))
                };
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("{marker}{}{current}", entry.name),
                        base_style,
                    ),
                    Span::styled(
                        format!("  {}", verdict.compact()),
                        verdict_style,
                    ),
                    Span::styled(format!("{place}{broken}"), base_style),
                ]));
            }
        }
    }
    // Pad to the footer so it sits at the overlay bottom.
    while lines.len() < visible + 1 {
        lines.push(Line::from(""));
    }
    if let Some(error) = &picker.error {
        lines.push(Line::from(Span::styled(
            format!("error: {error}"),
            Style::default().fg(color("#ff5555")),
        )));
    } else if let Some(notice) = &picker.notice {
        lines.push(Line::from(Span::styled(notice.clone(), accent)));
    } else {
        lines.push(Line::from(Span::styled(
            "● = current · Enter opens, re-select closes",
            dim,
        )));
    }
    lines.push(Line::from(Span::styled(
        "j/k move · Enter open/close · Shift+S default · Esc cancel",
        dim,
    )));
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" mods — Enter open/close, none turns all off ")
        .border_style(accent)
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.background)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// Switch the running mod to a picker entry (#175): build
/// the new watcher first; only replace the old one on
/// success, so a broken mod never blanks the pane. Returns
/// the switched-to mod name.
pub(crate) fn switch_mod(
    watcher: &mut ModWatcher,
    entry: &config::ModInfo,
    data: HerdrData,
) -> Result<String, String> {
    let path = entry
        .main
        .clone()
        .ok_or_else(|| format!("{} has no main.js/mod.js entry", entry.name))?;
    let new_watcher = ModWatcher::new_with_host_requests(path, data)
        .map_err(|e| format!("{} failed to load: {e}", entry.name))?;
    *watcher = new_watcher;
    Ok(entry.name.clone())
}
