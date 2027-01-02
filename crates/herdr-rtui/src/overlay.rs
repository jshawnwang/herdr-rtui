//! Mod overlays (#192): upstream herdr-app `openOverlay`
//! semantics in cells. A mod shows above everything as a
//! dialog (centered, dims, Esc closes), a popup (at pointer /
//! top, Esc or click-beside closes), or a window (non-modal
//! floating, draggable by its title bar, stays until closed,
//! never steals the keyboard). The overlay mod is an extra
//! [`ModWatcher`] session beside the strip mod, so its timers
//! tick (braille-clock's second hand) and it hot-reloads like
//! any mod. It receives `props()` = spec props + `overlay`
//! id, and closes itself with `closeOverlay(props().overlay)`.
//!
//! Deferred, reported honestly rather than faked: layout-block
//! overlays (`spec.layout`), drag-by-any-press (title bar
//! only), Esc delivery into a window mod (no keystroke path
//! into JS yet — Esc falls through to normal handling and
//! never closes a window).
//!
//! Principle: Mods fit the layout (primary), UI (secondary).
//! Class: generic-adoptable.
//! Boundary: upstream openOverlay semantics in cells; mods dock or overlay instead of replacing the layout, windows never steal the keyboard.
//! Stock upstream: degrades honestly — cell approximation of pixel overlay geometry.

use crate::config::{Config, KeptWindow, ModInfo, OverlayAt, OverlayKind, OverlaySpec};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Clear};
use ratatui::Frame;
use ratatui_shell::{HerdrData, Hitbox, ModWatcher, PaneStyle, UiNode};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// px per cell for upstream width/height/at mapping (~8px
/// per cell is the existing gpui-compat convention).
const PX_PER_CELL: f64 = 8.0;
/// Vertical px per row: cells are about twice as tall.
const PX_PER_ROW: f64 = 16.0;
/// Hard cap on simultaneous overlays: a gesture loop in a
/// mod must not stack windows without bound.
pub const MAX_OVERLAYS: usize = 8;

fn hex_color(s: &str) -> Color {
    let h = s.strip_prefix('#').unwrap_or(s);
    if h.len() == 6 {
        if let Ok(v) = u32::from_str_radix(h, 16) {
            return Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        }
    }
    Color::Reset
}

/// One open overlay: its own mod session + placement state.
/// `pos` is the desired top-left in cells (window/popup);
/// dialog ignores it and centers. `size` is the desired
/// outer size in cells; both clamp to the frame at draw.
pub struct Overlay {
    pub id: String,
    pub name: String,
    pub title: String,
    pub spec: OverlaySpec,
    pub watcher: ModWatcher,
    pub pos: Option<(u16, u16)>,
    /// Rect from the last draw (mouse hit-testing).
    pub rect: Rect,
    pub hitboxes: Vec<Hitbox>,
    /// Host flowchart pan pins for this overlay's mod
    /// (refs #774); fresh per overlay, never persisted.
    pub flow_views: ratatui_shell::flowchart::FlowViews,
}

impl Overlay {
    pub fn kind(&self) -> OverlayKind {
        self.spec.kind_or_default()
    }
    fn frame_cells(&self) -> u16 {
        if self.spec.frame_none { 0 } else { 2 }
    }
}

struct Drag {
    id: String,
    /// Grab offset inside the overlay rect.
    dx: u16,
    dy: u16,
    moved: bool,
}

/// What a mouse press/release did to the overlay stack, for
/// the TUI loop to act on (click dispatch, persistence).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayMouse {
    /// Not ours: the panes underneath handle it.
    Pass,
    /// Consumed (focus/drag/close/dismiss); nothing else runs.
    Consumed,
    /// A button inside an overlay was clicked.
    Click { id: String, action: String },
    /// A window drag ended / a kept window closed: persist
    /// kept-window state.
    Persist,
}

#[derive(Default)]
pub struct OverlayStack {
    pub overlays: Vec<Overlay>,
    /// Remembered window positions by `key` (session).
    remembered: BTreeMap<String, (u16, u16)>,
    drag: Option<Drag>,
    /// Press anchor inside an overlay, for click-vs-drag.
    press: Option<(String, u16, u16)>,
    /// Last pointer cell seen (popup `at:"pointer"` default).
    pub last_pointer: (u16, u16),
    seq: u64,
    last_data: Option<HerdrData>,
    /// Persisted kept windows (seeded from settings); open
    /// keep windows merge over these in `kept_windows`.
    kept: Vec<KeptWindow>,
    /// Click stashed by `mouse_up` for the TUI loop to
    /// dispatch (the mouse guard cannot carry the action).
    pending_click: Option<(String, String)>,
    /// Pressed overlay button (refs #571): cell while held,
    /// then a brief flash after a landed click (motion on
    /// only; `motion` mirrors cfg at draw). Same host
    /// feedback as dock/pane mod buttons.
    pressed: Option<(u16, u16)>,
    pressed_flash: Option<((u16, u16), std::time::Instant)>,
    motion: bool,
    /// In-flight flowchart drag (refs #774) + the overlay
    /// it started in, so closing it mid-drag clears it.
    flow_mouse: ratatui_shell::flowchart::FlowMouse,
    flow_owner: Option<String>,
    /// TUI only: overlay mods may queue async host requests
    /// (`herdr.hc`); snapshot/check stacks leave this false
    /// so the binding rejects clearly there.
    pub host_requests: bool,
}

impl OverlayStack {
    /// Topmost modal (dialog/popup) kind, for the status
    /// pill's Focus=Overlay label. Windows never claim it.
    /// Names of mods currently open as overlays (picker ●).
    pub fn names(&self) -> Vec<String> {
        self.overlays.iter().map(|o| o.name.clone()).collect()
    }

    pub fn top_modal(&self) -> Option<OverlayKind> {
        self.overlays
            .iter()
            .rev()
            .map(|o| o.kind())
            .find(|k| k.is_modal())
    }

    fn next_id(&mut self) -> String {
        self.seq += 1;
        format!("overlay-host-{}", self.seq)
    }

    /// Open an overlay from an `openOverlay(spec)` host
    /// effect. `id` was minted in JS (returned synchronously
    /// to the mod); `spec_json` is the raw spec object.
    pub fn open_from_spec(
        &mut self,
        id: String,
        spec_json: &str,
        data: &HerdrData,
        cfg: &Config,
    ) -> Result<String, String> {
        let v: serde_json::Value = serde_json::from_str(spec_json)
            .map_err(|e| format!("openOverlay: bad spec: {e}"))?;
        if v.get("layout").is_some() {
            return Err(
                "openOverlay: layout overlays are not supported in herdr-rtui yet (#192)"
                    .into(),
            );
        }
        let name = v
            .get("mod")
            .and_then(|m| m.as_str())
            .ok_or_else(|| "openOverlay: spec.mod (a mod name) is required".to_string())?
            .to_string();
        let spec = OverlaySpec::parse(&v)?;
        let props = v.get("props").cloned().unwrap_or(serde_json::json!({}));
        self.open_named(id, &name, spec, props, data, cfg)
    }

    /// Open a discovered mod as an overlay (picker choice,
    /// explicit `--mod`, kept-window reopen, openOverlay).
    /// Manifest `overlay:{...}` defaults merge under `spec`.
    pub fn open_entry(
        &mut self,
        entry: &ModInfo,
        spec: OverlaySpec,
        props: serde_json::Value,
        data: &HerdrData,
        cfg: &Config,
    ) -> Result<String, String> {
        let id = self.next_id();
        self.open_entry_with_id(id, entry, spec, props, data, cfg)
    }

    fn open_named(
        &mut self,
        id: String,
        name: &str,
        spec: OverlaySpec,
        props: serde_json::Value,
        data: &HerdrData,
        cfg: &Config,
    ) -> Result<String, String> {
        // Same discovery as the picker: bundled + installed,
        // never cwd, never the herdr-app home (#120/#132).
        let entries = crate::config::picker_mods(
            crate::config::exe_dir().as_deref(),
            &cfg.rtui_home,
        );
        let entry = entries
            .iter()
            .find(|m| crate::config::mod_name_is(&m.name, name))
            .ok_or_else(|| format!("openOverlay: no mod named {name:?}"))?
            .clone();
        self.open_entry_with_id(id, &entry, spec, props, data, cfg)
    }

    fn open_entry_with_id(
        &mut self,
        id: String,
        entry: &ModInfo,
        spec: OverlaySpec,
        props: serde_json::Value,
        data: &HerdrData,
        _cfg: &Config,
    ) -> Result<String, String> {
        if self.overlays.len() >= MAX_OVERLAYS {
            return Err(format!(
                "openOverlay: too many overlays open (max {MAX_OVERLAYS})"
            ));
        }
        let path: PathBuf = entry
            .main
            .clone()
            .ok_or_else(|| format!("{} has no main.js/mod.js entry", entry.name))?;
        let defaults = entry.overlay.clone().unwrap_or_default();
        let spec = spec.merged_over(&defaults);
        // Reopening the same key replaces the open window in
        // its place (upstream); remember where it was.
        if let Some(key) = &spec.key {
            if let Some(old) = self
                .overlays
                .iter()
                .position(|o| o.spec.key.as_deref() == Some(key.as_str()))
            {
                let old = self.overlays.remove(old);
                self.remembered.insert(key.clone(), (old.rect.x, old.rect.y));
            }
        }
        let mut data = data.clone();
        let mut props_obj = match props {
            serde_json::Value::Object(map) => map,
            other => {
                let mut map = serde_json::Map::new();
                map.insert("value".into(), other);
                map
            }
        };
        props_obj.insert("overlay".into(), serde_json::Value::String(id.clone()));
        data.props = serde_json::Value::Object(props_obj);
        let watcher = if self.host_requests {
            ModWatcher::new_with_host_requests(path, data)
        } else {
            ModWatcher::new_with(path, data)
        }
            .map_err(|e| format!("{} failed to load: {e}", entry.name))?;
        let pos = spec
            .key
            .as_ref()
            .and_then(|k| self.remembered.get(k).copied())
            // Pointer popup anchors where it opened (#413):
            // following last_pointer would move it under the
            // click that tries to focus a field inside it.
            .or_else(|| {
                (spec.kind_or_default() == OverlayKind::Popup
                    && matches!(spec.at, None | Some(OverlayAt::Pointer)))
                .then_some(self.last_pointer)
            });
        let title = entry
            .title
            .clone()
            .unwrap_or_else(|| entry.name.clone());
        let kind = spec.kind_or_default();
        self.overlays.push(Overlay {
            id: id.clone(),
            name: entry.name.clone(),
            title,
            spec,
            watcher,
            pos,
            rect: Rect::default(),
            hitboxes: Vec::new(),
            flow_views: Default::default(),
        });
        Ok(format!(
            "overlay: {} ({}) — {}",
            entry.name,
            kind.label(),
            match kind {
                OverlayKind::Window => "drag title to move, × closes",
                OverlayKind::Dialog => "Esc closes",
                OverlayKind::Popup => "Esc or click beside closes",
            }
        ))
    }

    /// Close by id (`closeOverlay(id)`, host ×, Esc, dismiss).
    /// Returns the closed overlay's (name, key, keep) so the
    /// caller can persist kept-window removal.
    pub fn close(&mut self, id: &str) -> Option<(String, Option<String>, bool)> {
        if self.flow_owner.as_deref() == Some(id) {
            self.flow_mouse.clear();
            self.flow_owner = None;
        }
        let i = self.overlays.iter().position(|o| o.id == id)?;
        let o = self.overlays.remove(i);
        if let Some(key) = &o.spec.key {
            self.remembered.insert(key.clone(), (o.rect.x, o.rect.y));
            // A kept window closed stays closed (upstream).
            if o.spec.keep {
                self.kept.retain(|k| &k.key != key);
            }
        }
        Some((o.name, o.spec.key, o.spec.keep))
    }

    /// Close every overlay of one mod (picker re-select =
    /// turn off). Returns closed names.
    pub fn close_by_name(&mut self, name: &str) -> Vec<String> {
        let ids: Vec<String> = self
            .overlays
            .iter()
            .filter(|o| o.name == name)
            .map(|o| o.id.clone())
            .collect();
        ids.iter()
            .filter_map(|id| self.close(id).map(|(n, _, _)| n))
            .collect()
    }

    /// Close all overlays (picker none = turn off mods).
    pub fn close_all(&mut self) -> Vec<String> {
        let ids: Vec<String> = self.overlays.iter().map(|o| o.id.clone()).collect();
        ids.iter()
            .filter_map(|id| self.close(id).map(|(n, _, _)| n))
            .collect()
    }

    /// Esc: close the top dialog/popup. Windows are not
    /// closed by Esc (upstream: Esc goes to the mod; hr has
    /// no keystroke path into JS yet, so it falls through).
    pub fn esc_close(&mut self) -> Option<String> {
        let o = self
            .overlays
            .iter()
            .rev()
            .find(|o| o.kind().is_modal())?;
        let (name, _, _) = self.close(&o.id.clone())?;
        Some(format!("overlay closed: {name}"))
    }

    /// Tick overlay sessions that need it and refresh their
    /// snapshot data when it changed (refs #564: idle frames
    /// skip this entirely; hot-reload mtime stats run only
    /// when `check_mtime`, timers only when due or a host
    /// request is outstanding). Returns host effects the
    /// overlay mods queued, tagged with the overlay id so
    /// `cx.close()` closes that overlay only, plus whether
    /// any overlay tree changed (host redraws then).
    pub fn poll(
        &mut self,
        data: Option<&HerdrData>,
        check_mtime: bool,
    ) -> (Vec<(String, ratatui_shell::HostEffect)>, bool) {
        // None: host knows snapshot data did not change
        // this frame (timer/mtime poll only, refs #564),
        // so no herdr_data was built to compare against.
        let data_changed =
            data.is_some_and(|d| self.last_data.as_ref() != Some(d));
        if data_changed {
            self.last_data = data.cloned();
        }
        let mut effects = Vec::new();
        let mut changed = data_changed;
        for o in &mut self.overlays {
            if check_mtime {
                changed |= o.watcher.poll_mtime();
            }
            if o.watcher.needs_tick() {
                changed |= o.watcher.tick();
            }
            if data_changed {
                let mut d = data.expect("changed data").clone();
                // Preserve this instance's props across refresh.
                d.props = o.watcher.data().props.clone();
                o.watcher.set_data(d);
            }
            effects.extend(
                o.watcher
                    .take_effects()
                    .into_iter()
                    .map(|e| (o.id.clone(), e)),
            );
        }
        (effects, changed)
    }

    /// Any overlay timer due (or host request outstanding),
    /// so the host polls overlays this frame (refs #564).
    pub fn timer_due(&self) -> bool {
        self.overlays.iter().any(|o| o.watcher.needs_tick())
    }

    /// Raise an overlay to the top of the stack (badge
    /// click-to-open, refs #355). False when not open.
    pub fn raise(&mut self, id: &str) -> bool {
        let Some(pos) = self.overlays.iter().position(|o| o.id == id)
        else {
            return false;
        };
        let overlay = self.overlays.remove(pos);
        self.overlays.push(overlay);
        true
    }

    /// Drain queued host effects without ticking timers
    /// (snapshot: evaluate once, never wait for timers).
    pub fn take_effects(
        &mut self,
    ) -> Vec<(String, ratatui_shell::HostEffect)> {
        let mut effects = Vec::new();
        for o in &mut self.overlays {
            effects.extend(
                o.watcher
                    .take_effects()
                    .into_iter()
                    .map(|e| (o.id.clone(), e)),
            );
        }
        effects
    }

    /// Drain async host requests from every overlay session,
    /// tagged (overlay id, session generation) so the host
    /// dispatcher can drop stale deliveries (closed overlay /
    /// hot reload) instead of settling the wrong session.
    pub fn take_requests(
        &mut self,
    ) -> Vec<(String, u64, ratatui_shell::HostRequest)> {
        let mut out = Vec::new();
        for o in &mut self.overlays {
            let generation = o.watcher.generation();
            for req in o.watcher.take_requests() {
                out.push((o.id.clone(), generation, req));
            }
        }
        out
    }

    /// Deliver a host-request result to an overlay session.
    /// False (dropped) when the overlay is gone or its
    /// session generation moved on.
    pub fn deliver(
        &mut self,
        overlay_id: &str,
        generation: u64,
        request_id: u64,
        result: Result<String, String>,
    ) -> bool {
        let Some(o) = self.overlays.iter_mut().find(|o| o.id == overlay_id)
        else {
            return false;
        };
        if o.watcher.generation() != generation {
            return false;
        }
        o.watcher.deliver(request_id, result)
    }

    /// Deliver one child-session event (refs #812) to an
    /// overlay session. False when gone / generation moved.
    pub fn deliver_child(
        &mut self,
        overlay_id: &str,
        generation: u64,
        child_id: u64,
        kind: &str,
        payload: &str,
    ) -> bool {
        let Some(o) = self.overlays.iter_mut().find(|o| o.id == overlay_id)
        else {
            return false;
        };
        if o.watcher.generation() != generation {
            return false;
        }
        o.watcher.deliver_child(child_id, kind, payload)
    }

    /// Live child-session owner strings for open overlays
    /// (refs #812 stale-owner sweep).
    pub fn child_owners(&self) -> Vec<String> {
        self.overlays
            .iter()
            .map(|o| {
                format!("overlay:{}:{}", o.id, o.watcher.generation())
            })
            .collect()
    }

    /// Kept windows to persist: open `keep:true` windows with
    /// a key, at their current position.
    pub fn kept_windows(&self) -> Vec<KeptWindow> {
        let mut out = self.kept.clone();
        for o in self.overlays.iter().filter(|o| o.spec.keep) {
            if let Some(key) = &o.spec.key {
                let (x, y) = o.pos.unwrap_or((o.rect.x, o.rect.y));
                out.retain(|k| &k.key != key);
                out.push(KeptWindow {
                    mod_name: o.name.clone(),
                    key: key.clone(),
                    x,
                    y,
                });
            }
        }
        out
    }

    /// Soonest overlay timer, so the TUI poll timeout wakes
    /// for a window clock's second hand.
    pub fn next_timer_in(&self) -> Option<std::time::Duration> {
        self.overlays
            .iter()
            .filter_map(|o| o.watcher.next_timer_in())
            .min()
    }

    /// Seed remembered positions from persisted kept windows.
    pub fn seed_remembered(&mut self, kept: &[KeptWindow]) {
        self.kept = kept.to_vec();
        for k in kept {
            self.remembered.insert(k.key.clone(), (k.x, k.y));
        }
    }

    fn rect_for(&self, o: &Overlay, area: Rect) -> Rect {
        let (content_w, content_h) = measure(&o.watcher.node);
        let frame = o.frame_cells();
        let want_w = o
            .spec
            .width
            .map(|w| px_to_cells(w, area.width, PX_PER_CELL))
            .unwrap_or(content_w + frame);
        let want_h = o
            .spec
            .height
            .map(|h| px_to_cells(h, area.height, PX_PER_ROW))
            .unwrap_or(content_h + frame);
        // Clamp to the frame (small terminals shrink/clip,
        // never panic, never cover the whole screen edge to
        // edge unless the frame itself is tiny).
        let width = want_w.clamp(8.min(area.width.max(1)), area.width.max(1));
        let height = want_h.clamp(4.min(area.height.max(1)), area.height.max(1));
        let (x, y) = match o.kind() {
            OverlayKind::Dialog => (
                area.x + area.width.saturating_sub(width) / 2,
                area.y + area.height.saturating_sub(height) / 2,
            ),
            OverlayKind::Popup => match o.pos {
                Some(p) => p,
                None => match o.spec.at {
                Some(OverlayAt::Top) => {
                    let offset = o
                        .spec
                        .offset
                        .map(|px| (px / PX_PER_ROW).round() as u16)
                        .unwrap_or(1);
                    (
                        area.x + area.width.saturating_sub(width) / 2,
                        area.y + offset.min(area.height.saturating_sub(height)),
                    )
                }
                Some(OverlayAt::Point { x, y }) => (
                    area.x + (x / PX_PER_CELL).round() as u16,
                    area.y + (y / PX_PER_ROW).round() as u16,
                ),
                    _ => self.last_pointer,
                },
            },
            OverlayKind::Window => match (o.pos, o.spec.at) {
                (Some(p), _) => p,
                (None, Some(OverlayAt::Point { x, y })) => (
                    area.x + (x / PX_PER_CELL).round() as u16,
                    area.y + (y / PX_PER_ROW).round() as u16,
                ),
                (None, Some(OverlayAt::Top)) => (
                    area.x + area.width.saturating_sub(width) / 2,
                    area.y + 1,
                ),
                // Centered like upstream; drag it where wanted.
                (None, _) => (
                    area.x + area.width.saturating_sub(width) / 2,
                    area.y + area.height.saturating_sub(height) / 2,
                ),
            },
        };
        Rect {
            x: x.min(area.x + area.width.saturating_sub(width)),
            y: y.min(area.y + area.height.saturating_sub(height)),
            width,
            height,
        }
    }

    /// Draw all overlays in stack order (last = top), over
    /// the panes but under the built-in help/picker. Dialog
    /// dims everything beneath it first.
    /// (tree id, tree, asset root) per overlay, for mod
    /// graphics preparation (refs #465/#513). The id is
    /// the overlay id: canvas rect tracking keys on it.
    pub fn image_trees(
        &self,
    ) -> Vec<(String, &ratatui_shell::UiNode, std::path::PathBuf)> {
        self.overlays
            .iter()
            .map(|o| (o.id.clone(), &o.watcher.node, o.watcher.asset_root()))
            .collect()
    }

    pub fn draw(
        &mut self,
        f: &mut Frame,
        cfg: &Config,
        images: &crate::mod_graphics::FrameImages,
        cell_px: (u16, u16),
    ) {
        let area = f.area();
        if area.width < 8 || area.height < 4 {
            return;
        }
        let pane = PaneStyle {
            border: cfg.border_style,
            accent: hex_color(&cfg.palette.focus),
            unfocused: hex_color(&cfg.palette.border),
            padding: 0,
            ascii: cfg.icons == crate::config::IconSet::Ascii,
            pointer: Some(self.last_pointer),
            hover_bg: hex_color(&cfg.palette.selection),
            pressed: self.pressed.or_else(|| {
                self.pressed_flash
                    .filter(|(_, until)| *until > std::time::Instant::now())
                    .map(|(cell, _)| cell)
            }),
            active_bg: hex_color(&cfg.palette.accent),
            active_fg: hex_color(&cfg.palette.background),
            cell_px,
        };
        self.motion = cfg.motion;
        // Rects first (immutable pass), then draw mutably.
        let rects: Vec<Rect> = self.overlays.iter().map(|o| self.rect_for(o, area)).collect();
        for (o, rect) in self.overlays.iter_mut().zip(rects) {
            o.rect = rect;
            if o.kind() == OverlayKind::Window {
                o.pos = Some((rect.x, rect.y));
            }
            if o.kind() == OverlayKind::Dialog {
                dim_buffer(f, area);
            }
            f.render_widget(Clear, rect);
            let inner = if o.spec.frame_none {
                rect
            } else {
                let block = Block::default()
                    .borders(Borders::ALL)
                    .border_type(cfg.border_style.border_type().unwrap_or(
                        ratatui::widgets::BorderType::Rounded,
                    ))
                    .title(format!(
                        " {} ",
                        o.title
                            .chars()
                            .take(rect.width.saturating_sub(6) as usize)
                            .collect::<String>()
                    ))
                    .title_top(
                        ratatui::text::Line::from(" × ")
                            .right_aligned(),
                    )
                    .border_style(
                        Style::default()
                            .fg(hex_color(&cfg.palette.focus))
                            .add_modifier(Modifier::BOLD),
                    )
                    .style(
                        Style::default()
                            .fg(hex_color(&cfg.palette.foreground))
                            .bg(hex_color(&cfg.palette.background)),
                    );
                let inner = block.inner(rect);
                f.render_widget(block, rect);
                inner
            };
            o.hitboxes.clear();
            o.watcher.refresh_asset_states();
            let tree_id = o.id.clone();
            let lookup = |node: &ratatui_shell::UiNode,
                          cap: Option<u16>,
                          cells: (u16, u16),
                          path: &[usize]| {
                images.lookup(&tree_id, node, cap, cells, cell_px, path)
            };
            ratatui_shell::render_styled_with_images_flow(
                f,
                inner,
                &o.watcher.node,
                &mut o.hitboxes,
                &pane,
                &lookup,
                &mut o.flow_views,
            );
        }
    }

    fn top_at(&self, x: u16, y: u16) -> Option<usize> {
        self.overlays.iter().rposition(|o| {
            x >= o.rect.x
                && x < o.rect.x + o.rect.width
                && y >= o.rect.y
                && y < o.rect.y + o.rect.height
        })
    }

    /// Mouse press. Modal dismiss rules first (click beside
    /// a non-modal dialog/popup closes it and is consumed);
    /// a press inside any overlay is consumed (bring to
    /// front, title-bar drag for windows, × closes).
    pub fn mouse_down(&mut self, x: u16, y: u16) -> OverlayMouse {
        self.last_pointer = (x, y);
        // Click beside the top dialog/popup dismisses it,
        // unless modal:true (dialog) — upstream.
        if let Some(top) = self
            .overlays
            .iter()
            .rev()
            .find(|o| o.kind().is_modal())
            .map(|o| (o.id.clone(), o.rect, o.spec.modal))
        {
            let (id, rect, modal) = top;
            let inside = x >= rect.x
                && x < rect.x + rect.width
                && y >= rect.y
                && y < rect.y + rect.height;
            if !inside {
                if modal {
                    return OverlayMouse::Consumed;
                }
                self.close(&id);
                return OverlayMouse::Persist;
            }
        }
        let Some(i) = self.top_at(x, y) else {
            return OverlayMouse::Pass;
        };
        // Pressed last is on top (upstream windows).
        let o = self.overlays.remove(i);
        self.overlays.push(o);
        let o = self.overlays.last().unwrap();
        let (id, rect, frame_none) = (o.id.clone(), o.rect, o.spec.frame_none);
        // × close affordance: top-right of the frame.
        if !frame_none && y == rect.y && x >= rect.x + rect.width.saturating_sub(3) {
            self.close(&id);
            return OverlayMouse::Persist;
        }
        if o.kind() == OverlayKind::Window && !frame_none && y == rect.y {
            self.drag = Some(Drag {
                id: id.clone(),
                dx: x - rect.x,
                dy: y - rect.y,
                moved: false,
            });
        }
        self.press = Some((id.clone(), x, y));
        // Flowchart press (refs #774): arm drag-pan /
        // double-click reset unless this press grabbed the
        // window title bar. Node click still dispatches on
        // release within the threshold (mouse_up).
        if self.drag.is_none() {
            let hitboxes = self
                .overlays
                .iter()
                .find(|o| o.id == id)
                .map(|o| o.hitboxes.clone())
                .unwrap_or_default();
            let started = self
                .overlays
                .iter_mut()
                .find(|o| o.id == id)
                .is_some_and(|o| {
                    self.flow_mouse.down(
                        &mut o.flow_views,
                        &hitboxes,
                        x,
                        y,
                        std::time::Instant::now(),
                    )
                });
            self.flow_owner = started.then(|| id.clone());
        }
        // Pressed feedback (refs #571) for overlay buttons.
        self.pressed = self
            .overlays
            .iter()
            .find(|o| o.id == id)
            .and_then(|o| ratatui_shell::action_at(&o.hitboxes, x, y))
            .filter(|a| {
                *a != ratatui_shell::PTY_PANE_ACTION
                    && !a.starts_with(ratatui_shell::INPUT_FOCUS_ACTION_PREFIX)
            })
            .map(|_| (x, y));
        self.pressed_flash = None;
        OverlayMouse::Consumed
    }

    pub fn mouse_move(&mut self, x: u16, y: u16) {
        self.last_pointer = (x, y);
    }

    pub fn mouse_drag(&mut self, x: u16, y: u16) -> OverlayMouse {
        self.last_pointer = (x, y);
        self.pressed = None;
        // Flowchart drag-pan (refs #774) wins over the
        // press-anchor swallow below; title-bar drags
        // never arm it, so the two cannot fight.
        if self.flow_mouse.active() {
            if let Some(owner) = self.flow_owner.clone() {
                if let Some(o) = self.overlays.iter_mut().find(|o| o.id == owner) {
                    self.flow_mouse.drag(&mut o.flow_views, x, y);
                }
            }
            return OverlayMouse::Consumed;
        }
        let Some(drag) = &mut self.drag else {
            return if self.press.is_some() {
                OverlayMouse::Consumed
            } else {
                OverlayMouse::Pass
            };
        };
        drag.moved = true;
        let (id, dx, dy) = (drag.id.clone(), drag.dx, drag.dy);
        if let Some(o) = self.overlays.iter_mut().find(|o| o.id == id) {
            o.pos = Some((x.saturating_sub(dx), y.saturating_sub(dy)));
        }
        OverlayMouse::Consumed
    }

    /// Release: a same-cell press inside an overlay is a
    /// click (button dispatch); a finished window drag asks
    /// the caller to persist kept-window position.
    pub fn mouse_up(&mut self, x: u16, y: u16) -> OverlayMouse {
        self.last_pointer = (x, y);
        // Flowchart release (refs #774): panned = no click;
        // within threshold = the node click at the press
        // cell (1-cell drift still clicks, like the dock).
        if self.flow_mouse.active() {
            let owner = self.flow_owner.take();
            self.press = None;
            self.drag = None;
            return match self.flow_mouse.up(x, y, std::time::Instant::now()) {
                ratatui_shell::flowchart::FlowUp::Click {
                    anchor,
                    action: Some(action),
                } => {
                    if self.motion && self.pressed == Some(anchor) {
                        self.pressed_flash = Some((
                            anchor,
                            std::time::Instant::now()
                                + std::time::Duration::from_millis(180),
                        ));
                    }
                    self.pressed = None;
                    let id = owner.unwrap_or_default();
                    self.pending_click = Some((id.clone(), action.clone()));
                    OverlayMouse::Click { id, action }
                }
                _ => {
                    self.pressed = None;
                    OverlayMouse::Consumed
                }
            };
        }
        if let Some(drag) = self.drag.take() {
            self.press = None;
            if drag.moved {
                if let Some(o) = self.overlays.iter().find(|o| o.id == drag.id) {
                    if let (Some(key), Some(pos)) = (&o.spec.key, o.pos) {
                        self.remembered.insert(key.clone(), pos);
                    }
                }
                return OverlayMouse::Persist;
            }
            return OverlayMouse::Consumed;
        }
        let Some((id, px, py)) = self.press.take() else {
            return OverlayMouse::Pass;
        };
        if (px, py) != (x, y) {
            return OverlayMouse::Consumed;
        }
        if let Some(o) = self.overlays.iter().find(|o| o.id == id) {
            if let Some(action) = ratatui_shell::action_at(&o.hitboxes, x, y) {
                let action = action.to_string();
                if self.motion && self.pressed == Some((x, y)) {
                    self.pressed_flash = Some((
                        (x, y),
                        std::time::Instant::now()
                            + std::time::Duration::from_millis(180),
                    ));
                }
                self.pressed = None;
                self.pending_click = Some((id.clone(), action.clone()));
                return OverlayMouse::Click { id, action };
            }
        }
        self.pressed = None;
        OverlayMouse::Consumed
    }

    /// Wheel at (`x`, `y`) by (`dx`, `dy`) offset cells
    /// (refs #774): flowchart viewport pans, else a wheel
    /// area dispatches its mod action (stashed like a
    /// click for the TUI loop), else a modal overlay
    /// blocks the wheel from what is underneath. `Pass`
    /// only when no overlay covers the point and no modal
    /// is up, so dock/sidebar wheel keeps working.
    pub fn mouse_wheel(
        &mut self,
        x: u16,
        y: u16,
        dx: i32,
        dy: i32,
    ) -> OverlayMouse {
        self.last_pointer = (x, y);
        let Some(i) = self.top_at(x, y) else {
            return if self.top_modal().is_some() {
                OverlayMouse::Consumed
            } else {
                OverlayMouse::Pass
            };
        };
        let o = &mut self.overlays[i];
        let hitboxes = o.hitboxes.clone();
        if self
            .flow_mouse
            .wheel(&mut o.flow_views, &hitboxes, x, y, dx, dy)
        {
            return OverlayMouse::Consumed;
        }
        if dy != 0 {
            if let Some(action) =
                ratatui_shell::wheel_at(&hitboxes, x, y, dy > 0)
            {
                let action = action.to_string();
                let id = o.id.clone();
                self.pending_click = Some((id.clone(), action.clone()));
                return OverlayMouse::Click { id, action };
            }
        }
        OverlayMouse::Consumed
    }

    /// Hovered/pressed image click region in the topmost
    /// overlay (refs #573), for the pixel outline.
    pub fn region_state(&self) -> Option<crate::mod_graphics::RegionState> {
        let pressed = self.pressed.or_else(|| {
            self.pressed_flash
                .filter(|(_, until)| *until > std::time::Instant::now())
                .map(|(cell, _)| cell)
        });
        self.overlays.iter().rev().find_map(|o| {
            crate::mod_graphics::RegionState::at(
                &o.hitboxes,
                Some(self.last_pointer),
                pressed,
            )
        })
    }

    /// Pressed-flash expiry (refs #571) for the loop's
    /// deadline wake: one redraw to settle, then idle.
    pub fn pressed_deadline(&self) -> Option<std::time::Instant> {
        self.pressed_flash.map(|(_, until)| until)
    }

    pub fn take_pending_click(&mut self) -> Option<(String, String)> {
        self.pending_click.take()
    }

    /// Topmost overlay whose mod has a focused Input field
    /// (#413): (overlay id, field id). Overlay/dialog fields
    /// type like dock fields; Esc blurs first, then closes.
    pub fn top_input(&self) -> Option<(String, String, String)> {
        self.overlays.iter().rev().find_map(|o| {
            let fid = o.watcher.node.focused_input_id()?;
            let kind = o
                .watcher
                .node
                .focused_input_kind()
                .unwrap_or("input")
                .to_string();
            Some((o.id.clone(), fid, kind))
        })
    }

    pub fn watcher_mut(&mut self, id: &str) -> Option<&mut ModWatcher> {
        self.overlays
            .iter_mut()
            .find(|o| o.id == id)
            .map(|o| &mut o.watcher)
    }
}

fn dim_buffer(f: &mut Frame, area: Rect) {
    let buf = f.buffer_mut();
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            buf[(x, y)].modifier.insert(Modifier::DIM);
        }
    }
}

/// Upstream size: px, or <= 1 = share of the frame.
fn px_to_cells(v: f64, frame: u16, px_per: f64) -> u16 {
    if v <= 1.0 {
        ((v * frame as f64).round() as u16).max(1)
    } else {
        ((v / px_per).round() as u16).max(1)
    }
}

/// Content size in cells, for content-sized overlays
/// (upstream window/popup default). Approximate by design:
/// text lines, flex sums/maxes, div border, table/list rows.
pub fn measure(node: &UiNode) -> (u16, u16) {
    let text_w = |s: &str| {
        s.lines()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0) as u16
    };
    match node.kind.as_str() {
        "text" | "paragraph" => {
            let t = node.text.as_deref().unwrap_or("");
            (text_w(t), t.lines().count().max(1) as u16)
        }
        // Button one row; image child capped (refs #465).
        // Plain word (#742) has no bracket cells.
        "button" => (text_w(&node.button_label()) + if node.plain { 0 } else { 4 }, 1),
        "svg" | "image" => node.image_cells(ratatui_shell::FALLBACK_CELL_PX),
        "list" => (
            node.items.iter().map(|i| text_w(i)).max().unwrap_or(0),
            node.items.len().max(1) as u16,
        ),
        "table" => (
            node.rows
                .iter()
                .map(|r| r.iter().map(|c| text_w(c) + 2).sum::<u16>())
                .max()
                .unwrap_or(0),
            node.rows.len().max(1) as u16,
        ),
        "canvas" => (24, if node.height > 0 { node.height } else { 12 }),
        "pty_pane" => (40, 10),
        "h_flex" => {
            let mut w = 0u16;
            let mut h = 1u16;
            for (i, c) in node.children.iter().enumerate() {
                let (cw, ch) = measure(c);
                w += cw + if i > 0 { node.gap } else { 0 };
                h = h.max(ch);
            }
            (w, h)
        }
        // v_flex / div / containers: stack children; div
        // adds its border (title row is the top border).
        _ => {
            let mut w = node
                .title
                .as_deref()
                .map(|t| text_w(t) + 2)
                .unwrap_or(0);
            let mut h = 0u16;
            for (i, c) in node.children.iter().enumerate() {
                let (cw, ch) = measure(c);
                w = w.max(cw);
                h += ch + if i > 0 { node.gap } else { 0 };
            }
            if node.kind == "div" {
                (w + 2 + node.padding * 2, h + 2)
            } else {
                (w, h.max(1))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::OverlaySpec;

    fn spec(json: serde_json::Value) -> OverlaySpec {
        OverlaySpec::parse(&json).unwrap()
    }

    #[test]
    fn spec_parse_kinds_and_errors_192() {
        assert_eq!(
            spec(serde_json::json!({"kind": "window", "key": "k", "keep": true})).kind,
            Some(OverlayKind::Window)
        );
        assert!(OverlaySpec::parse(&serde_json::json!({"kind": "float"})).is_err());
        assert!(OverlaySpec::parse(&serde_json::json!({"bogus": 1})).is_err());
        assert!(OverlaySpec::parse(&serde_json::json!({"width": -5})).is_err());
        // Manifest defaults merge under the call spec.
        let merged = spec(serde_json::json!({"width": 200}))
            .merged_over(&spec(serde_json::json!({"kind": "dialog", "width": 620, "modal": true})));
        assert_eq!(merged.kind, Some(OverlayKind::Dialog));
        assert_eq!(merged.width, Some(200.0));
        assert!(merged.modal);
    }

    #[test]
    fn px_and_share_sizes_192() {
        assert_eq!(px_to_cells(620.0, 100, PX_PER_CELL), 78);
        assert_eq!(px_to_cells(0.8, 30, PX_PER_ROW), 24);
        assert_eq!(px_to_cells(176.0, 100, PX_PER_CELL), 22);
    }

    #[test]
    fn measure_clock_tree_192() {
        // Face div (20 wide + border) over digital text.
        let node: UiNode = serde_json::from_value(serde_json::json!({
            "type": "v_flex", "gap": 0, "children": [
                {"type": "div", "title": " local time ", "children": [
                    {"type": "text", "text": "12345678901234567890"},
                    {"type": "text", "text": "      12:00:00"}
                ]}
            ]
        }))
        .unwrap();
        assert_eq!(measure(&node), (22, 4));
    }

    fn temp_entry(tag: &str, overlay: Option<OverlaySpec>) -> ModInfo {
        let dir = std::env::temp_dir()
            .join(format!("rtui-overlay-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("mod.js");
        std::fs::write(
            &main,
            "import { text, button } from \"ratatui-shell\";\n\
             export default () => text('overlay body');\n",
        )
        .unwrap();
        ModInfo {
            name: tag.into(),
            main: Some(main),
            dir,
            title: Some("Clock".into()),
            overlay,
            ..Default::default()
        }
    }

    #[test]
    #[cfg(feature = "quickjs")]
    fn close_by_name_and_close_all_turn_off() {
        // Picker re-select / none semantics: an open overlay
        // mod can always be turned off by name, and none
        // closes every overlay.
        let cfg = Config::default();
        let mut stack = OverlayStack::default();
        for tag in ["clock-a", "clock-b"] {
            stack
                .open_entry(
                    &temp_entry(tag, Some(OverlaySpec::default())),
                    OverlaySpec::default(),
                    serde_json::json!({}),
                    &HerdrData::default(),
                    &cfg,
                )
                .unwrap();
        }
        assert_eq!(stack.names().len(), 2);
        assert_eq!(stack.close_by_name("clock-a"), vec!["clock-a".to_string()]);
        assert_eq!(stack.names(), vec!["clock-b".to_string()]);
        assert!(stack.close_by_name("clock-a").is_empty(), "already off");
        assert_eq!(stack.close_all(), vec!["clock-b".to_string()]);
        assert!(stack.names().is_empty());
        assert!(stack.close_all().is_empty());
    }

    #[test]
    #[cfg(feature = "quickjs")]
    fn cx_close_effect_tagged_with_overlay_id() {
        // Clock Close: cx.close() in an overlay queues
        // CloseSelf tagged with that overlay's id, so the
        // host closes that mod only — program and other
        // overlays keep running.
        let cfg = Config::default();
        let mut stack = OverlayStack::default();
        let mut entry = temp_entry("clock-close", Some(OverlaySpec::default()));
        std::fs::write(
            entry.main.as_ref().unwrap(),
            "import { View } from \"gpui-kit\";\n\
             import { v_flex, Button } from \"gpui-base\";\n\
             export default class M extends View {\n\
               render(cx) {\n\
                 return v_flex().child(Button.new(\"close\")\n\
                   .on_click((_e, cx) => { if (cx.close) cx.close(); })\n\
                   .child(\"Close\"));\n\
               }\n\
             }",
        )
        .unwrap();
        entry.name = "clock-close".into();
        stack
            .open_entry(
                &entry,
                OverlaySpec::default(),
                serde_json::json!({}),
                &HerdrData::default(),
                &cfg,
            )
            .unwrap();
        stack
            .open_entry(
                &temp_entry("clock-stays", Some(OverlaySpec::default())),
                OverlaySpec::default(),
                serde_json::json!({}),
                &HerdrData::default(),
                &cfg,
            )
            .unwrap();
        let id = stack.overlays[0].id.clone();
        let action = stack.overlays[0].watcher.node.children[0]
            .on_click
            .clone()
            .expect("Close button action");
        assert!(stack.watcher_mut(&id).unwrap().click(&action));
        let (effects, _) = stack.poll(Some(&HerdrData::default()), true);
        assert_eq!(
            effects,
            vec![(id.clone(), ratatui_shell::HostEffect::CloseSelf)]
        );
        // Host path: close by tagged id, other overlay stays.
        let (name, _, _) = stack.close(&id).unwrap();
        assert_eq!(name, "clock-close");
        assert_eq!(stack.names(), vec!["clock-stays".to_string()]);
    }

    fn draw_stack(stack: &mut OverlayStack) -> String {
        let cfg = Config::default();
        let mut term =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30))
                .unwrap();
        term.draw(|f| stack.draw(f, &cfg, &crate::mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX)).unwrap();
        let buf = term.backend().buffer();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn window_overlay_draw_drag_esc_kept_192() {
        let entry = temp_entry(
            "clockish",
            Some(spec(serde_json::json!(
                {"kind": "window", "key": "clockish", "keep": true}
            ))),
        );
        let cfg = Config::default();
        let mut stack = OverlayStack::default();
        stack
            .open_entry(
                &entry,
                OverlaySpec::default(),
                serde_json::json!({}),
                &HerdrData::default(),
                &cfg,
            )
            .unwrap();
        let text = draw_stack(&mut stack);
        assert!(text.contains("Clock"), "{text}");
        assert!(text.contains("×"), "{text}");
        assert!(text.contains("overlay body"), "{text}");
        assert!(stack.top_modal().is_none(), "window is non-modal");
        // Esc never closes a window.
        assert!(stack.esc_close().is_none());
        assert_eq!(stack.overlays.len(), 1);
        // Drag by title bar moves it and remembers by key.
        let r = stack.overlays[0].rect;
        assert_eq!(
            stack.mouse_down(r.x + 2, r.y),
            OverlayMouse::Consumed
        );
        assert_eq!(
            stack.mouse_drag(r.x + 12, r.y + 3),
            OverlayMouse::Consumed
        );
        assert_eq!(stack.mouse_up(r.x + 12, r.y + 3), OverlayMouse::Persist);
        let kept = stack.kept_windows();
        assert_eq!(kept.len(), 1);
        assert_eq!((kept[0].x, kept[0].y), (r.x + 10, r.y + 3));
        // Click beside a window passes through to the panes.
        assert_eq!(stack.mouse_down(0, 0), OverlayMouse::Pass);
        // × closes; kept entry removed (stays closed).
        let text = draw_stack(&mut stack);
        let _ = text;
        let r = stack.overlays[0].rect;
        assert_eq!(
            stack.mouse_down(r.x + r.width - 2, r.y),
            OverlayMouse::Persist
        );
        assert!(stack.overlays.is_empty());
        assert!(stack.kept_windows().is_empty());
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn dialog_popup_dismiss_rules_192() {
        let cfg = Config::default();
        let mut stack = OverlayStack::default();
        // Modal dialog: click beside consumed, stays; Esc closes.
        let entry = temp_entry(
            "dialogish",
            Some(spec(serde_json::json!(
                {"kind": "dialog", "width": 400, "modal": true}
            ))),
        );
        stack
            .open_entry(&entry, OverlaySpec::default(), serde_json::json!({}),
                &HerdrData::default(), &cfg)
            .unwrap();
        draw_stack(&mut stack);
        assert_eq!(stack.top_modal(), Some(OverlayKind::Dialog));
        assert_eq!(stack.mouse_down(0, 0), OverlayMouse::Consumed);
        assert_eq!(stack.overlays.len(), 1, "modal dialog stays");
        assert!(stack.esc_close().is_some());
        assert!(stack.overlays.is_empty());
        // Popup: click beside closes.
        let entry = temp_entry(
            "popupish",
            Some(spec(serde_json::json!({"kind": "popup", "at": "top", "offset": 40}))),
        );
        stack
            .open_entry(&entry, OverlaySpec::default(), serde_json::json!({}),
                &HerdrData::default(), &cfg)
            .unwrap();
        draw_stack(&mut stack);
        assert_eq!(stack.top_modal(), Some(OverlayKind::Popup));
        assert_eq!(stack.mouse_down(0, 29), OverlayMouse::Persist);
        assert!(stack.overlays.is_empty(), "popup dismissed beside");
    }
    #[cfg(feature = "quickjs")]
    #[test]
    fn overlay_flowchart_mouse_pan_wheel_click_774() {
        // Host flowchart pan works in overlays too: wheel
        // pins a pan, drag pans without clicking, a
        // within-threshold press on a node still clicks it.
        let mut entry = temp_entry(
            "flowish",
            Some(spec(serde_json::json!(
                {"kind": "window", "width": 640, "height": 320}
            ))),
        );
        std::fs::write(
            entry.main.as_ref().unwrap(),
            concat!(
                "import { action } from \"herdr\";\n",
                "import { v_flex, text, flowchart } from \"ratatui-shell\";\n",
                "let picked = 'none';\n",
                "const nodes = Array.from({length: 30}, (_, i) => ({\n",
                "  id: 'n' + i, label: 'Step ' + i, status: 'ok',\n",
                "  selected: i === 0, action: 'pick:n' + i }));\n",
                "const edges = Array.from({length: 25}, (_, i) =>\n",
                "  ({ from: 'n' + i, to: 'n' + (i + 5) }));\n",
                "for (let i = 0; i < 30; i++)\n",
                "  action('pick:n' + i, () => { picked = 'n' + i; });\n",
                "export default () => v_flex([text('picked ' + picked),\n",
                "  flowchart(nodes, edges, { weight: 9 })]);\n",
            ),
        )
        .unwrap();
        entry.name = "flowish".into();
        let cfg = Config::default();
        let mut stack = OverlayStack::default();
        stack
            .open_entry(&entry, OverlaySpec::default(), serde_json::json!({}),
                &HerdrData::default(), &cfg)
            .unwrap();
        let text = draw_stack(&mut stack);
        assert!(text.contains("Step 0"), "{text}");
        let flow = stack.overlays[0]
            .hitboxes
            .iter()
            .find(|h| h.flow.is_some())
            .expect("flowchart viewport")
            .clone();
        let (gx, gy) = (flow.rect.x + 5, flow.rect.y + 5);
        // Wheel over the graph pans; beside the window passes.
        assert_eq!(stack.mouse_wheel(gx, gy, 0, 3), OverlayMouse::Consumed);
        assert_eq!(stack.overlays[0].flow_views.pan(&[1]), Some((0, 3)));
        draw_stack(&mut stack);
        // Drag from a node past the threshold: pan, no click.
        let node = stack.overlays[0]
            .hitboxes
            .iter()
            .find(|h| h.action.starts_with("pick:"))
            .expect("node hitbox")
            .rect;
        let (cx, cy) = (node.x + 2, node.y + 1);
        assert_eq!(stack.mouse_down(cx, cy), OverlayMouse::Consumed);
        assert_eq!(stack.mouse_drag(cx - 4, cy - 4), OverlayMouse::Consumed);
        assert_eq!(stack.mouse_up(cx - 4, cy - 4), OverlayMouse::Consumed);
        assert!(stack.take_pending_click().is_none(), "pan is not a click");
        draw_stack(&mut stack);
        // Press a node, drift 1 cell, release: click lands.
        let node = stack.overlays[0]
            .hitboxes
            .iter()
            .find(|h| h.action.starts_with("pick:") && h.rect.height >= 3)
            .expect("node hitbox after pan")
            .clone();
        let (cx, cy) = (node.rect.x + 2, node.rect.y + 1);
        assert_eq!(stack.mouse_down(cx, cy), OverlayMouse::Consumed);
        match stack.mouse_up(cx + 1, cy) {
            OverlayMouse::Click { action, .. } => {
                assert_eq!(action, node.action)
            }
            other => panic!("expected node click, got {other:?}"),
        }
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn overlay_host_requests_forward_and_drop_stale() {
        // Overlay mods queue herdr.hc like the dock mod;
        // deliveries for a stale generation or a closed
        // overlay are dropped, never settled.
        let dir = std::env::temp_dir()
            .join(format!("rtui-overlay-hc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("mod.js");
        std::fs::write(&main, concat!(
            "import { action, hc } from \"herdr\";\n",
            "import { text } from \"ratatui-shell\";\n",
            "let log = 'idle';\n",
            "action(\"go\", async () => {\n",
            "  const r = await hc(\"terminal.list\", {});\n",
            "  log = 'listed=' + r.terminals.length;\n",
            "});\n",
            "export default () => text(log);\n",
        )).unwrap();
        let entry = ModInfo {
            name: "hcish".into(),
            main: Some(main),
            dir: dir.clone(),
            title: Some("HC".into()),
            ..Default::default()
        };
        let cfg = Config::default();
        let data = HerdrData {
            live: true,
            source: "hc connected (test)".into(),
            ..Default::default()
        };
        let mut stack = OverlayStack::default();
        stack.host_requests = true;
        stack
            .open_entry(
                &entry,
                OverlaySpec::default(),
                serde_json::json!({}),
                &data,
                &cfg,
            )
            .unwrap();
        assert!(stack.overlays[0].watcher.click("go"));
        let reqs = stack.take_requests();
        assert_eq!(reqs.len(), 1, "{reqs:?}");
        let (id, generation, req) = reqs.into_iter().next().unwrap();
        // Stale generation: dropped, promise untouched.
        assert!(!stack.deliver(
            &id,
            generation + 1,
            req.id,
            Ok("{\"terminals\":[]}".into()),
        ));
        assert_eq!(stack.overlays[0].watcher.pending_requests(), 1);
        // Current generation: settles and re-renders.
        assert!(stack.deliver(
            &id,
            generation,
            req.id,
            Ok("{\"terminals\":[{\"address\":\"t1\"}]}".into()),
        ));
        assert_eq!(
            stack.overlays[0].watcher.node.text.as_deref(),
            Some("listed=1")
        );
        // Closed overlay: dropped.
        stack.close(&id);
        assert!(!stack.deliver(&id, generation, req.id, Ok("{}".into())));
        std::fs::remove_dir_all(&dir).ok();
    }

}
