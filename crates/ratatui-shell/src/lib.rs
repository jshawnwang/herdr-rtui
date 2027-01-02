//! ratatui-shell: a declarative UI tree for JS mods, rendered to
//! Ratatui character cells instead of GPU pixels.
//!
//! The node vocabulary deliberately mirrors the gpui-shell / gpui-kit
//! builder names herdr-app mods already use (`v_flex`, `h_flex`, `div`,
//! `text`, `button`, `list`, `table`), plus `pty_pane` for a
//! terminal-output pane and `canvas` (an rtui extension, not a
//! GPUI API: a serializable shape list the host rasterizes as
//! kitty pixels when the outer terminal supports them, braille
//! otherwise, refs #513; GPUI `PathBuilder`/`paint_path`
//! auto-route onto this same node) and `flowchart` (an rtui
//! extension, refs #690: declarative nodes/edges the host
//! paints as terminal cells — boxes, orthogonal edges,
//! click rects — with no graphics protocol, so the same
//! node data can be painted by another frontend later).
//! The gpui-shell
//! compatibility layer in
//! `loader` runs herdr-app-style fluent mods (`View` subclass,
//! `.child()` chains, pixel styles) in cells: pixel-ish values
//! (`padding`, `gap`) map to terminal cells here.
//!
//! Mod format (see `loader`): a `mod.js` ES module default-exporting
//! a tree — or a render function for async/stateful mods, with
//! host-driven `setTimeout`/`setInterval` timers — evaluated by
//! QuickJS (rquickjs, default feature). Mods
//! can `import { terminals } from "herdr"` and
//! `import { v_flex, text } from "ratatui-shell"` (aliases
//! `"gpui-kit"` / `"gpui-base"`), import relative `./helper.js`
//! files, or use the older builder globals + `herdr` global; a
//! plain JSON tree also works and is the fallback for
//! `--no-default-features` builds. Buttons record click hitboxes
//! during render (see `render::Hitbox`).//!
//! Principle: Mods fit the layout (primary), Honesty (secondary).
//! Class: generic-adoptable.
//! Boundary: upstream gpui-shell vocabulary and mod API shapes are mirrored; rtui extensions such as canvas are marked as extensions.
//! Stock upstream: degrades honestly — pixel values map to cells and unsupported APIs reject instead of faking success.

pub mod adapter;
pub mod changelog;
pub mod desktop;
pub mod workspace;
pub mod child;
pub mod exec;
pub mod flowchart;
pub mod llm;
pub mod worktree;
pub mod bundle;
pub mod codemode;
pub mod durable;
#[cfg(feature = "quickjs")]
mod durable_modules;
pub mod http_get;
pub mod loader;
pub mod render;

pub use changelog::{ChangelogEntry, ChangelogSection};

use serde::{Deserialize, Serialize};

/// One node in a mod's UI tree.
///
/// Serialised form (what mods write):
/// ```json
/// { "type": "v_flex", "gap": 1, "children": [
///     { "type": "text", "text": "hello" },
///     { "type": "button", "text": "Refresh", "on_click": "refresh" }
/// ] }
/// ```
/// Declared action descriptor (refs #832 roam UiNode
/// protocol, rtui extension): what a clickable node does,
/// declared beside the node so a host/daemon can check
/// role and effect BEFORE any QuickJS handler runs, and a
/// guest face can render or refuse it by name without
/// running JS. `role`: minimum guest role that may invoke
/// it (`viewer` | `participant`; anything else is refused
/// by the daemon, never approximated). `effect`: what the
/// handler may touch (`mod` = mod-local state only, the
/// only effect a guest may invoke in this slice;
/// `pane-input`, `desktop`, `owner`, `exec` are named and
/// refused guest-side). `confirm`: face must ask first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiAction {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default = "default_action_role")]
    pub role: String,
    #[serde(default = "default_action_effect")]
    pub effect: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub confirm: bool,
}

fn default_action_role() -> String {
    "participant".to_string()
}
fn default_action_effect() -> String {
    "mod".to_string()
}

impl UiAction {
    pub fn new(id: impl Into<String>) -> Self {
        UiAction {
            id: id.into(),
            label: String::new(),
            role: default_action_role(),
            effect: default_action_effect(),
            confirm: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiNode {
    /// v_flex | h_flex | div | text | paragraph | button | list |
    /// table | pty_pane | canvas | flowchart (rtui extensions)
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<UiNode>,
    /// Rows for `list` (one string per row).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    /// Rows for `table` (one Vec of cells per row; first row is header).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Vec<String>>,
    /// Cells of spacing between flex children.
    #[serde(default)]
    pub gap: u16,
    /// Cells of padding inside a `div`.
    #[serde(default)]
    pub padding: u16,
    /// Relative flex weight (default 1).
    #[serde(default = "one")]
    pub weight: u16,
    /// Click handler name, dispatched by the host on mouse click
    /// (see `render::Hitbox` / `render::action_at`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_click: Option<String>,
    /// Terminal address/name a `pty_pane` shows (e.g. "t1").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
    /// Output lines a `pty_pane` shows, oldest first. The host
    /// supplies these via `HerdrData` (see `HerdrEntry::output`);
    /// the JS `pty_pane` builder copies them into the node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// Lines a `pty_pane` is scrolled up from the bottom (0 = tail).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub scroll: u16,
    /// A `pty_pane` the host has keyboard focus on (title marker).
    #[serde(default, skip_serializing_if = "is_false")]
    pub focused: bool,
    /// Foreground color, `#rrggbb` (gpui `text_color` compat).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<String>,
    /// Background color, `#rrggbb` (gpui `bg` compat).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub dim: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
    /// Shapes for a `canvas` node (rtui extension; see
    /// [`CanvasShape`]). Empty for every other kind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shapes: Vec<CanvasShape>,
    /// Explicit height in rows for a `canvas` node; 0 = default
    /// ([`DEFAULT_CANVAS_HEIGHT`]). Flex layout may still shrink
    /// it when the pane is shorter.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub height: u16,
    /// `input` node (#413): id of the JS `InputState` this field
    /// edits. The host routes keys/clicks to that state by id;
    /// `text` is its current value, `focused` its focus flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_id: Option<String>,
    /// `input` node: dim placeholder shown while value is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// `input` node: cursor position in chars (not bytes/cells).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<usize>,
    /// `textarea` node: fixed visible rows (auto-grow already
    /// resolved in JS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_rows: Option<u16>,
    /// `textarea` node: soft-wrap long lines (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soft_wrap: Option<bool>,
    /// gpui `.rounded*` approximation: which border corners
    /// draw rounded glyphs (bitmask TL=1 TR=2 BL=4 BR=8).
    /// `None` = host border style decides; `Some(0)` = square
    /// (`.rounded_none()`). Borderless nodes ignore it (A1:
    /// no border row/col is invented for a bg card).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounded_corners: Option<u8>,
    /// gpui `.opacity(x)` approximation, 0.0..=1.0: fg blends
    /// toward bg (or the dark backdrop), bg blends toward the
    /// backdrop, dim fallback when colors are unknown.
    /// Multiplies down the subtree at render.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    /// gpui `.hover(|s| ...)` approximation: style-only
    /// closure captured at load, applied while the pointer
    /// is over this node's rendered area (innermost wins).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover: Option<HoverStyle>,
    /// gpui `.cursor_pointer()` approximation (C2): no OS
    /// cursor shape in cells, so pointer-over paints the
    /// host hover highlight (colour marks clickable, #301).
    #[serde(default, skip_serializing_if = "is_false")]
    pub cursor_pointer: bool,
    /// `svg` / `image` node (refs #465): asset path as authored,
    /// resolved against the mod root by the host (`..` and
    /// absolute paths refused, upstream rule). `text` keeps the
    /// fallback glyph (◆ / ▦) for snapshot / no-kitty rendering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    /// Inline SVG text for an `image` node (refs #567,
    /// rtui extension: upstream image() is asset-path only).
    /// Dynamic pictures (a flowchart built from mod data)
    /// cannot be a file under the mod root; the host
    /// rasterizes this string with the same refuse-resolver
    /// resvg path as file assets. `text` is the alt/fallback
    /// label. Capped by tree validation (64 KiB string).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub svg_text: Option<String>,
    /// `svg` / `image` node: requested width in px from `.w()` /
    /// `.size()` (only meaningful on those kinds; other nodes
    /// keep the flex-weight behaviour of `.w()`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub px_w: Option<u32>,
    /// `svg` / `image` node: requested height in px from `.h()` /
    /// `.size()`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub px_h: Option<u32>,
    /// Host-set: the `src` asset does not resolve to a readable
    /// file under the mod root. Render shows glyph + filename in
    /// the reserved rect instead of a silent blank (upstream
    /// reports missing assets too). Never authored by mods.
    #[serde(default, skip_serializing_if = "is_false")]
    pub asset_missing: bool,
    /// `button` toggle/panel state (refs #571): the mod
    /// marks its current panel / on-state with
    /// `button(label, action, {active: true})` (or fluent
    /// `.selected(true)` / `.active(true)`); the host paints
    /// it highlighted at rest so a click that worked never
    /// looks like a click that missed. Host never guesses
    /// this from the last click.
    #[serde(default, skip_serializing_if = "is_false")]
    pub active: bool,
    /// `button` disabled (refs #571): dim at rest, and the
    /// host gives it no hover/pressed feedback. Click
    /// dispatch is unchanged (the mod still owns refusing).
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
    /// `button` plain / bracket-free (refs #742): opt-in
    /// clickable word — label only, no `[ ]` host chrome,
    /// accent at rest (mod fg wins), hover/pressed/active
    /// paint and click dispatch unchanged. Upstream gpui
    /// `div().on_click(fn)` paints just text; this is the
    /// cell form. Default false = `[ label ]` as before.
    #[serde(default, skip_serializing_if = "is_false")]
    pub plain: bool,
    /// gpui `.active(|s| ...)` pressed style (refs #571):
    /// style-only closure captured at load like `hover`,
    /// painted while the button is pressed / flashing.
    /// Absent = host default pressed paint (reversed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressed_style: Option<HoverStyle>,
    /// Click regions on an `svg` / `image` node (refs #573,
    /// rtui extension): normalized rects over the picture
    /// content, each dispatching its `action` like a button
    /// click. Empty for every other kind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub click_regions: Vec<ClickRegion>,
    /// Nodes for a `flowchart` node (rtui extension, refs
    /// #690; see [`FlowNode`]). Empty for every other kind.
    /// Declarative on purpose: the same nodes/edges ride
    /// the panel wire (#686) for another frontend to paint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flow_nodes: Vec<FlowNode>,
    /// Edges for a `flowchart` node (see [`FlowEdge`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flow_edges: Vec<FlowEdge>,
    /// `flowchart`: ASCII glyphs (`+---+`, `v`) instead of
    /// box-drawing, for mods with their own ascii toggle.
    /// The host `icons: ascii` setting applies either way.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flow_ascii: bool,
    /// Wheel actions (refs #774, rtui extension): mod
    /// action names dispatched on wheel up / down over
    /// this node's area, e.g. a step list scrolling
    /// itself while wheel over a sibling flowchart pans
    /// the graph. Authored as builder opts
    /// (`div(rows, {wheel_up: "…", wheel_down: "…"})`) or
    /// JSON fields. Upstream has no scroll-wheel events
    /// for mods (`on_scroll_wheel` unsupported), so mods
    /// using these are rtui-only and labelled so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel_up: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel_down: Option<String>,
    /// Stable node id (refs #832 UiNode protocol): authored
    /// by the mod or assigned by the daemon as a tree path
    /// when a panel is relayed to a guest, so revision/diff
    /// and action targeting name the same node across faces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Semantic tone (refs #832): `ok` | `warn` | `bad` |
    /// `info` | `dim`; faces map tone to their own paint,
    /// unknown tones degrade to plain, never guessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    /// Declared action descriptor (refs #832); see
    /// [`UiAction`]. `on_click` stays the dispatch name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<UiAction>,
}

/// One node in a `flowchart` (refs #690, rtui extension —
/// upstream has no flowchart builder, so mods using this
/// do not run unmodified upstream). The host lays nodes
/// out in layers (longest-path depth, top-down) and paints
/// each as a status-coloured box in terminal cells:
/// `status` is `ok` | `bad` | `unknown` | `info` (anything
/// else paints as unknown), `decision` draws a double
/// border + `◆` prefix, `monitor` a `●` badge on the top
/// border, `selected` a bold bright border (mod-marked,
/// host never guesses) and keeps the viewport scrolled /
/// panned so it stays visible, `current` the doing node
/// (refs #778: `▶` on the top border + bold status-colour
/// border, bad red wins; distinct from `selected`, which
/// is only where the user is looking). `action`, when set, is
/// dispatched on click like a button's `on_click`;
/// hover/pressed recolour cells only — no image upload.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowNode {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub decision: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub monitor: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub selected: bool,
    /// Doing/current node (refs #778), mod-marked from an
    /// explicit producer marker; host never guesses it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub current: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

impl FlowNode {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        FlowNode {
            id: id.into(),
            label: label.into(),
            ..Default::default()
        }
    }
    pub fn status(mut self, status: impl Into<String>) -> Self {
        self.status = status.into();
        self
    }
    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = summary.into();
        self
    }
    pub fn action(mut self, action: impl Into<String>) -> Self {
        self.action = Some(action.into());
        self
    }
}

/// One directed edge in a `flowchart` (refs #690): painted
/// as an orthogonal (Manhattan) line from the source box's
/// bottom to the target box's top, arrowhead at the
/// target, `label` on the vertical run. Edges naming a
/// missing node are skipped at render (degrade, not
/// crash), like unknown canvas shapes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowEdge {
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status: String,
}

impl FlowEdge {
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        FlowEdge {
            from: from.into(),
            to: to.into(),
            ..Default::default()
        }
    }
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
}

/// One clickable rect over an `svg` / `image` picture
/// (refs #573, rtui extension — upstream `image()` has no
/// region hit-test, so mods using this do not run
/// unmodified upstream). `x`/`y`/`w`/`h` are normalized
/// 0..=1 over the picture *content*: for inline SVG that
/// is the letterboxed drawing inside the allocated panel
/// rect (never the letterbox margins), for a file image
/// the reserved rect it stretches to. The host maps the
/// rect to cells at render (resize-safe), records a
/// hitbox, and gives it the #571 hover/pressed feedback;
/// inline-SVG regions also get a pixel outline while
/// hovered/pressed. Overlapping regions: the last one
/// wins, matching paint order. `active` marks the
/// current/selected region (mod-marked, host never
/// guesses) for the fallback/active paint.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClickRegion {
    /// Stable region id (hover/pressed identity); falls
    /// back to `action` when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Click handler name, dispatched like a button's
    /// `on_click` (string action or compat handler id).
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub w: f32,
    #[serde(default)]
    pub h: f32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub active: bool,
}

impl ClickRegion {
    pub fn new(action: impl Into<String>, x: f32, y: f32, w: f32, h: f32) -> Self {
        ClickRegion {
            id: String::new(),
            action: action.into(),
            x,
            y,
            w,
            h,
            active: false,
        }
    }
    /// Identity for hover/pressed matching.
    pub fn key(&self) -> &str {
        if self.id.is_empty() { &self.action } else { &self.id }
    }
    /// Usable at render: finite, positive size, an action.
    /// Out-of-range coords clamp into the picture.
    pub fn usable(&self) -> bool {
        !self.action.is_empty()
            && [self.x, self.y, self.w, self.h].iter().all(|v| v.is_finite())
            && self.w > 0.0
            && self.h > 0.0
    }
}

/// Reserved-cell caps for `svg` / `image` nodes (refs #465):
/// space is expensive, a static chart may not eat the dock.
pub const MAX_IMAGE_COLS: u16 = 32;
pub const MAX_IMAGE_ROWS: u16 = 6;
/// Inline-SVG panel caps (refs #567): a flowchart panel
/// needs more than the 32x6 static-chart cap, bounded by
/// the allocated pane rect at render/upload time.
pub const MAX_PANEL_IMAGE_COLS: u16 = 96;
pub const MAX_PANEL_IMAGE_ROWS: u16 = 32;
/// Fallback cell size in px when the outer terminal did not
/// answer the cell-size probe (same fallback as pane graphics).
pub const FALLBACK_CELL_PX: (u16, u16) = (10, 20);

impl UiNode {
    /// Is this an `svg` / `image` asset node?
    pub fn is_image(&self) -> bool {
        matches!(self.kind.as_str(), "svg" | "image")
    }

    /// Cells this image node reserves at `cell_px` (refs #465):
    /// requested px -> cells, capped 32x6, at least 1x1. One
    /// dimension given: the other keeps the same px (square-ish
    /// icon default); neither given: 18x18 icon default until
    /// the host fills intrinsic size. The reservation is the
    /// same in live and glyph-fallback rendering, so layout
    /// never jumps when kitty is absent or the file is missing.
    pub fn image_cells(&self, cell_px: (u16, u16)) -> (u16, u16) {
        let (cw, ch) = (cell_px.0.max(1) as u32, cell_px.1.max(1) as u32);
        let px_w = self.px_w.or(self.px_h).unwrap_or(18).max(1);
        let px_h = self.px_h.or(self.px_w).unwrap_or(18).max(1);
        let (max_cols, max_rows) = if self.svg_text.is_some() {
            (MAX_PANEL_IMAGE_COLS, MAX_PANEL_IMAGE_ROWS)
        } else {
            (MAX_IMAGE_COLS, MAX_IMAGE_ROWS)
        };
        let cols = px_w.div_ceil(cw).clamp(1, max_cols as u32) as u16;
        let rows = px_h.div_ceil(ch).clamp(1, max_rows as u32) as u16;
        (cols, rows)
    }

    /// Raster identity at `cell_px`, or None when not an image
    /// node / no src / asset missing (glyph fallback then).
    pub fn image_key(&self, cell_px: (u16, u16)) -> Option<ImageKey> {
        self.image_key_capped(cell_px, None)
    }

    /// Cells with a row cap: an image inside a button is one
    /// row tall (refs #465 R blocker: 18px icon at cell_h 16
    /// reserved 2 rows, label dropped to row 2). Cols keep
    /// aspect from the capped height.
    pub fn image_cells_capped(&self, cell_px: (u16, u16), max_rows: Option<u16>) -> (u16, u16) {
        let (cols, rows) = self.image_cells(cell_px);
        match max_rows {
            Some(cap) if rows > cap.max(1) => {
                let cap = cap.max(1);
                // Aspect from px: capped height in px, width
                // scaled by the same factor, back to cols.
                let px_w = self.px_w.or(self.px_h).unwrap_or(18).max(1);
                let px_h = self.px_h.or(self.px_w).unwrap_or(18).max(1);
                let cw = cell_px.0.max(1) as u32;
                let ch = cell_px.1.max(1) as u32;
                let cols = (px_w * u32::from(cap) * ch)
                    .div_ceil(px_h * cw)
                    .clamp(1, if self.svg_text.is_some() {
                        MAX_PANEL_IMAGE_COLS
                    } else {
                        MAX_IMAGE_COLS
                    } as u32) as u16;
                (cols.max(1), cap)
            }
            _ => (cols, rows),
        }
    }

    pub fn image_key_capped(
        &self,
        cell_px: (u16, u16),
        max_rows: Option<u16>,
    ) -> Option<ImageKey> {
        if !self.is_image() || self.asset_missing {
            return None;
        }
        if let Some(svg) = self.svg_text.as_deref().filter(|s| !s.is_empty()) {
            // Content-addressed identity: same SVG text +
            // same cells = same upload, no re-raster per
            // frame (idle CPU, refs #564/#567).
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut h = DefaultHasher::new();
            svg.hash(&mut h);
            let (cols, rows) = self.image_cells_capped(cell_px, max_rows);
            return Some(ImageKey {
                kind: self.kind.clone(),
                src: format!("inline:{:016x}", h.finish()),
                cols,
                rows,
                fg: None,
            });
        }
        let src = self.src.clone().filter(|s| !s.is_empty())?;
        let (cols, rows) = self.image_cells_capped(cell_px, max_rows);
        Some(ImageKey {
            kind: self.kind.clone(),
            src,
            cols,
            rows,
            fg: if self.kind == "svg" { self.fg.clone() } else { None },
        })
    }

    /// Raster identity for a `canvas` node allocated
    /// `cols`x`rows` cells at `cell_px`, or None when not a
    /// canvas / empty / over the kitty caps (braille then).
    pub fn canvas_key(&self, cols: u16, rows: u16, cell_px: (u16, u16)) -> Option<CanvasKey> {
        if self.kind != "canvas"
            || self.shapes.is_empty()
            || cols == 0
            || rows == 0
            || cols > MAX_CANVAS_KITTY_COLS
            || rows > MAX_CANVAS_KITTY_ROWS
        {
            return None;
        }
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut h = DefaultHasher::new();
        // Shapes + node colors are the picture; title/height
        // are layout, already in cols/rows.
        serde_json::to_string(&self.shapes)
            .unwrap_or_default()
            .hash(&mut h);
        self.fg.hash(&mut h);
        self.bg.hash(&mut h);
        Some(CanvasKey {
            hash: h.finish(),
            cols,
            rows,
            cell_w: cell_px.0.max(1),
            cell_h: cell_px.1.max(1),
        })
    }

    /// Fallback glyph for an image node (◆ svg / ▦ image,
    /// ASCII escape hatch under `icons: ascii`).
    pub fn image_glyph(&self, ascii: bool) -> &'static str {
        match (self.kind.as_str(), ascii) {
            ("image", false) => "\u{25a6}",
            ("image", true) => "#",
            (_, true) => "*",
            _ => "\u{25c6}",
        }
    }

    /// Plain-text label of a button: its own text plus child
    /// text / image-glyph parts in order (refs #429/#465).
    /// Render and overlay sizing share this so they cannot drift.
    pub fn button_label(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(t) = self
            .text
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            parts.push(t.to_string());
        }
        for c in &self.children {
            match c.kind.as_str() {
                "text" | "paragraph" => {
                    if let Some(t) = c.text.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                        parts.push(t.to_string());
                    }
                }
                "svg" | "image" => parts.push(c.image_glyph(false).to_string()),
                _ => {}
            }
        }
        parts.join(" ")
    }
}

/// Kitty row/column diacritics; index = value encoded.
/// Table from the kitty graphics protocol
/// (rowcolumn-diacritics.txt), 297 entries.
pub const DIACRITICS: &[char] = &[
    '\u{0305}', '\u{030D}', '\u{030E}', '\u{0310}', '\u{0312}', '\u{033D}', '\u{033E}', '\u{033F}',
    '\u{0346}', '\u{034A}', '\u{034B}', '\u{034C}', '\u{0350}', '\u{0351}', '\u{0352}', '\u{0357}',
    '\u{035B}', '\u{0363}', '\u{0364}', '\u{0365}', '\u{0366}', '\u{0367}', '\u{0368}', '\u{0369}',
    '\u{036A}', '\u{036B}', '\u{036C}', '\u{036D}', '\u{036E}', '\u{036F}', '\u{0483}', '\u{0484}',
    '\u{0485}', '\u{0486}', '\u{0487}', '\u{0592}', '\u{0593}', '\u{0594}', '\u{0595}', '\u{0597}',
    '\u{0598}', '\u{0599}', '\u{059C}', '\u{059D}', '\u{059E}', '\u{059F}', '\u{05A0}', '\u{05A1}',
    '\u{05A8}', '\u{05A9}', '\u{05AB}', '\u{05AC}', '\u{05AF}', '\u{05C4}', '\u{0610}', '\u{0611}',
    '\u{0612}', '\u{0613}', '\u{0614}', '\u{0615}', '\u{0616}', '\u{0617}', '\u{0657}', '\u{0658}',
    '\u{0659}', '\u{065A}', '\u{065B}', '\u{065D}', '\u{065E}', '\u{06D6}', '\u{06D7}', '\u{06D8}',
    '\u{06D9}', '\u{06DA}', '\u{06DB}', '\u{06DC}', '\u{06DF}', '\u{06E0}', '\u{06E1}', '\u{06E2}',
    '\u{06E4}', '\u{06E7}', '\u{06E8}', '\u{06EB}', '\u{06EC}', '\u{0730}', '\u{0732}', '\u{0733}',
    '\u{0735}', '\u{0736}', '\u{073A}', '\u{073D}', '\u{073F}', '\u{0740}', '\u{0741}', '\u{0743}',
    '\u{0745}', '\u{0747}', '\u{0749}', '\u{074A}', '\u{07EB}', '\u{07EC}', '\u{07ED}', '\u{07EE}',
    '\u{07EF}', '\u{07F0}', '\u{07F1}', '\u{07F3}', '\u{0816}', '\u{0817}', '\u{0818}', '\u{0819}',
    '\u{081B}', '\u{081C}', '\u{081D}', '\u{081E}', '\u{081F}', '\u{0820}', '\u{0821}', '\u{0822}',
    '\u{0823}', '\u{0825}', '\u{0826}', '\u{0827}', '\u{0829}', '\u{082A}', '\u{082B}', '\u{082C}',
    '\u{082D}', '\u{0951}', '\u{0953}', '\u{0954}', '\u{0F82}', '\u{0F83}', '\u{0F86}', '\u{0F87}',
    '\u{135D}', '\u{135E}', '\u{135F}', '\u{17DD}', '\u{193A}', '\u{1A17}', '\u{1A75}', '\u{1A76}',
    '\u{1A77}', '\u{1A78}', '\u{1A79}', '\u{1A7A}', '\u{1A7B}', '\u{1A7C}', '\u{1B6B}', '\u{1B6D}',
    '\u{1B6E}', '\u{1B6F}', '\u{1B70}', '\u{1B71}', '\u{1B72}', '\u{1B73}', '\u{1CD0}', '\u{1CD1}',
    '\u{1CD2}', '\u{1CDA}', '\u{1CDB}', '\u{1CE0}', '\u{1DC0}', '\u{1DC1}', '\u{1DC3}', '\u{1DC4}',
    '\u{1DC5}', '\u{1DC6}', '\u{1DC7}', '\u{1DC8}', '\u{1DC9}', '\u{1DCB}', '\u{1DCC}', '\u{1DD1}',
    '\u{1DD2}', '\u{1DD3}', '\u{1DD4}', '\u{1DD5}', '\u{1DD6}', '\u{1DD7}', '\u{1DD8}', '\u{1DD9}',
    '\u{1DDA}', '\u{1DDB}', '\u{1DDC}', '\u{1DDD}', '\u{1DDE}', '\u{1DDF}', '\u{1DE0}', '\u{1DE1}',
    '\u{1DE2}', '\u{1DE3}', '\u{1DE4}', '\u{1DE5}', '\u{1DE6}', '\u{1DFE}', '\u{20D0}', '\u{20D1}',
    '\u{20D4}', '\u{20D5}', '\u{20D6}', '\u{20D7}', '\u{20DB}', '\u{20DC}', '\u{20E1}', '\u{20E7}',
    '\u{20E9}', '\u{20F0}', '\u{2CEF}', '\u{2CF0}', '\u{2CF1}', '\u{2DE0}', '\u{2DE1}', '\u{2DE2}',
    '\u{2DE3}', '\u{2DE4}', '\u{2DE5}', '\u{2DE6}', '\u{2DE7}', '\u{2DE8}', '\u{2DE9}', '\u{2DEA}',
    '\u{2DEB}', '\u{2DEC}', '\u{2DED}', '\u{2DEE}', '\u{2DEF}', '\u{2DF0}', '\u{2DF1}', '\u{2DF2}',
    '\u{2DF3}', '\u{2DF4}', '\u{2DF5}', '\u{2DF6}', '\u{2DF7}', '\u{2DF8}', '\u{2DF9}', '\u{2DFA}',
    '\u{2DFB}', '\u{2DFC}', '\u{2DFD}', '\u{2DFE}', '\u{2DFF}', '\u{A66F}', '\u{A67C}', '\u{A67D}',
    '\u{A6F0}', '\u{A6F1}', '\u{A8E0}', '\u{A8E1}', '\u{A8E2}', '\u{A8E3}', '\u{A8E4}', '\u{A8E5}',
    '\u{A8E6}', '\u{A8E7}', '\u{A8E8}', '\u{A8E9}', '\u{A8EA}', '\u{A8EB}', '\u{A8EC}', '\u{A8ED}',
    '\u{A8EE}', '\u{A8EF}', '\u{A8F0}', '\u{A8F1}', '\u{AAB0}', '\u{AAB2}', '\u{AAB3}', '\u{AAB7}',
    '\u{AAB8}', '\u{AABE}', '\u{AABF}', '\u{AAC1}', '\u{FE20}', '\u{FE21}', '\u{FE22}', '\u{FE23}',
    '\u{FE24}', '\u{FE25}', '\u{FE26}', '\u{10A0F}', '\u{10A38}', '\u{1D185}', '\u{1D186}', '\u{1D187}',
    '\u{1D188}', '\u{1D189}', '\u{1D1AA}', '\u{1D1AB}', '\u{1D1AC}', '\u{1D1AD}', '\u{1D242}', '\u{1D243}',
    '\u{1D244}',
];

/// Identity of one rasterized mod image (refs #465): the host
/// rasterizes/uploads once per key and render paints kitty
/// placeholder cells with the outer id the host assigned.
/// `fg` is the inherited tint for `svg` (None = host default);
/// `image` ignores tint but keeps the field for a uniform key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImageKey {
    pub kind: String,
    pub src: String,
    pub cols: u16,
    pub rows: u16,
    pub fg: Option<String>,
}

/// Identity of one rasterized `canvas` node (refs #513):
/// shape-list hash + reserved cells + probed cell px. The
/// host uploads kitty pixels under this key; a tick that
/// changes the shapes is a new key, a static canvas reuses
/// its upload. Braille is the fallback whenever no upload
/// matches the allocated rect exactly.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CanvasKey {
    pub hash: u64,
    pub cols: u16,
    pub rows: u16,
    pub cell_w: u16,
    pub cell_h: u16,
}

/// Canvas kitty caps (refs #513): space is expensive and a
/// per-tick PNG upload must stay bounded. Over cap = braille.
pub const MAX_CANVAS_KITTY_COLS: u16 = 80;
pub const MAX_CANVAS_KITTY_ROWS: u16 = 40;

/// Resolve an authored asset path against the mod root
/// (refs #465, upstream rule): relative names only, `..` and
/// absolute paths refused. Returns the path to read, or `None`
/// when refused. Symlinks are followed by the read itself —
/// mods are trusted code (exec), same stance as mod loading;
/// the refusal that matters is a path escaping by spelling.
pub fn resolve_asset(root: &std::path::Path, src: &str) -> Option<std::path::PathBuf> {
    let mut resolved = std::path::PathBuf::new();
    for component in std::path::Path::new(src).components() {
        match component {
            std::path::Component::Normal(part) => resolved.push(part),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    (!resolved.as_os_str().is_empty()).then(|| root.join(resolved))
}

/// Walk a tree and set `asset_missing` on every svg/image node
/// whose `src` does not resolve to a file under `root`
/// (refs #465). Cheap: one stat per image node; hosts call it
/// before draw so a file appearing/disappearing updates live.
pub fn mark_missing_assets(node: &mut UiNode, root: &std::path::Path) {
    if node.is_image() {
        node.asset_missing = if node.svg_text.as_deref().is_some_and(|s| !s.is_empty()) {
            false
        } else {
            match node.src.as_deref() {
                Some(src) => resolve_asset(root, src).is_none_or(|p| !p.is_file()),
                None => true,
            }
        };
    }
    for child in &mut node.children {
        mark_missing_assets(child, root);
    }
}

/// Style captured from a `.hover(|s| ...)` closure (B1 full
/// style: fg/bg/bold/dim/italic/underline/opacity;
/// `border_color` maps to fg like the resting style).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HoverStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub dim: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
}

/// One shape in a `canvas` node (rtui extension, not a GPUI API;
/// the `path` kind is the captured GPUI form, #172).
///
/// `line`/`circle`/`rect`/`points` use normalized `0.0..=1.0`
/// coordinates over the canvas area: `x` right, `y` **down**.
/// Out-of-range values clamp at render; non-finite values are
/// rejected by [`UiNode::validate`]. `r` is a fraction of the
/// smaller canvas dimension in braille dots, so circles stay
/// round in cells (cell ~1:2, its 2x4 dots are ~square).
///
/// `path` is the captured GPUI `PathBuilder` form (#172):
/// `points` is one flattened subpath in *source* units (GPUI px,
/// or percent values 0..=100), `view_w`/`view_h` the source
/// viewport those points were authored in (percent: 100x100;
/// px: the path bounding box, origin already subtracted).
/// Render maps the viewport into the cell box with one uniform
/// scale, contain + center (letterbox) in braille dot space —
/// never independent x/y stretch, which would distort geometry
/// in a wide pane. `fill` selects scanline fill vs stroke;
/// `width` is stroke width in source units (scaled uniformly).
/// `closed` joins the last point back to the first (stroke).
///
/// Serialised forms:
/// ```json
/// { "type": "line",   "x1": 0.5, "y1": 0.5, "x2": 0.5, "y2": 0.1, "fg": "#ff5555" }
/// { "type": "circle", "cx": 0.5, "cy": 0.5, "r": 0.45, "fg": "#39ff14" }
/// { "type": "rect",   "x": 0.1, "y": 0.1, "w": 0.8, "h": 0.8 }
/// { "type": "points", "points": [[0.2, 0.8], [0.8, 0.8]] }
/// { "type": "path",   "points": [[0, 0], [100, 0]], "view_w": 100, "view_h": 100 }
/// ```
/// `fg` is `#rrggbb`; absent = the canvas node's `fg`, else the
/// terminal default. A braille cell carries one foreground
/// color, so where shapes share a cell the last shape painted
/// wins that cell's color. Unknown shape types are ignored at
/// render (degrade, not crash), like unknown node kinds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CanvasShape {
    /// line | circle | rect | points | path
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x1: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y1: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x2: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y2: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cx: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cy: Option<f64>,
    /// Circle radius, fraction of the smaller dot dimension.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r: Option<f64>,
    /// Rect top-left + size, normalized.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    /// `[x, y]` pairs for `points` (normalized) / `path`
    /// (source units, see above).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
    /// Foreground color, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<String>,
    /// `path`: fill the subpath instead of stroking it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fill: bool,
    /// `path`: stroke joins last point back to first.
    #[serde(default, skip_serializing_if = "is_false")]
    pub closed: bool,
    /// `path`: stroke width in source units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// `path`: source viewport size the points live in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_h: Option<f64>,
}

impl CanvasShape {
    pub fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        CanvasShape {
            kind: "line".into(),
            x1: Some(x1), y1: Some(y1), x2: Some(x2), y2: Some(y2),
            ..Default::default()
        }
    }
    pub fn circle(cx: f64, cy: f64, r: f64) -> Self {
        CanvasShape {
            kind: "circle".into(),
            cx: Some(cx), cy: Some(cy), r: Some(r),
            ..Default::default()
        }
    }
    pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Self {
        CanvasShape {
            kind: "rect".into(),
            x: Some(x), y: Some(y), w: Some(w), h: Some(h),
            ..Default::default()
        }
    }
    pub fn points(points: Vec<[f64; 2]>) -> Self {
        CanvasShape { kind: "points".into(), points, ..Default::default() }
    }
    /// One captured PathBuilder subpath in source units (#172).
    pub fn path(points: Vec<[f64; 2]>, view_w: f64, view_h: f64) -> Self {
        CanvasShape {
            kind: "path".into(),
            points,
            view_w: Some(view_w),
            view_h: Some(view_h),
            ..Default::default()
        }
    }
    pub fn fg(mut self, fg: impl Into<String>) -> Self {
        self.fg = Some(fg.into());
        self
    }
    /// Every coordinate the shape carries (for validation).
    fn coords(&self) -> impl Iterator<Item = f64> + '_ {
        [
            self.x1, self.y1, self.x2, self.y2, self.cx, self.cy,
            self.r, self.x, self.y, self.w, self.h,
            self.width, self.view_w, self.view_h,
        ]
        .into_iter()
        .flatten()
        .chain(self.points.iter().flat_map(|p| [p[0], p[1]]))
    }
}

/// Resource caps for mod-supplied UI trees (#82). Generous vs
/// shipped mods (tens of nodes) and terminal size, far below
/// host OOM / stack-overflow territory.
pub const MAX_TREE_NODES: usize = 10_000;
pub const MAX_TREE_DEPTH: usize = 64;
pub const MAX_TREE_STRING: usize = 64 * 1024;
pub const MAX_TREE_STRING_TOTAL: usize = 2 * 1024 * 1024;
pub const MAX_TREE_ROWS: usize = 2_000;
pub const MAX_TREE_COLS: usize = 64;
/// Canvas caps (same #82 spirit): shapes per canvas node, total
/// shapes across the tree (node cap alone would not bound them),
/// points per `points` shape, and explicit canvas height in rows.
pub const MAX_CANVAS_SHAPES: usize = 512;
pub const MAX_CANVAS_SHAPES_TOTAL: usize = 8_192;
pub const MAX_CANVAS_POINTS: usize = 4_096;
pub const MAX_CANVAS_HEIGHT: u16 = 200;
/// Click-region caps (refs #573, same #82 spirit): regions
/// per image node and across the tree.
pub const MAX_CLICK_REGIONS: usize = 256;
pub const MAX_CLICK_REGIONS_TOTAL: usize = 1_024;
/// Flowchart caps (refs #690, same #82 spirit): nodes and
/// edges per `flowchart` node and across the tree. The
/// causal-graph mod caps itself at 40 nodes; the host cap
/// only bounds a hostile/buggy mod's paint work.
pub const MAX_FLOW_NODES: usize = 256;
pub const MAX_FLOW_EDGES: usize = 1_024;
pub const MAX_FLOW_NODES_TOTAL: usize = 1_024;
pub const MAX_FLOW_EDGES_TOTAL: usize = 4_096;
/// Rows a `canvas` asks for when the mod sets no `height`.
pub const DEFAULT_CANVAS_HEIGHT: u16 = 10;

/// Iterative drop (#82): the derived recursive drop of a deeply
/// nested tree (however constructed) would overflow the host
/// stack. Drain descendants into a worklist, leaving each node
/// childless before it drops.
impl Drop for UiNode {
    fn drop(&mut self) {
        let mut stack: Vec<UiNode> = std::mem::take(&mut self.children);
        while let Some(mut node) = stack.pop() {
            stack.append(&mut node.children);
            // `node` now has no children: its own drop is shallow.
        }
    }
}

fn is_zero(n: &u16) -> bool { *n == 0 }
fn is_false(b: &bool) -> bool { !*b }

/// One terminal/machine row handed to mods via the `herdr` global.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HerdrEntry {
    pub label: String,
    pub detail: String,
    /// Address used with hc RPCs ("t7", a name, or "machine/t7").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub address: String,
    /// Recent terminal output lines (oldest first), for `pty_pane`.
    /// Empty until the host has read this terminal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output: Vec<String>,
    /// Terminal working directory, when the hc record carries
    /// one (`cwd`); None when unverified/absent — the host then
    /// labels file/git bindings as process cwd instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Agent/program status (`working`/`blocked`/`idle`/…),
    /// when the hc record carries one (#74).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Owning machine name for a terminal, when known (#71).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// Space/workspace grouping for the left sidebar (#110):
    /// record space, else cwd folder, else `main` (host-filled).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
}

impl HerdrEntry {
    pub fn new(label: impl Into<String>, detail: impl Into<String>) -> Self {
        HerdrEntry {
            label: label.into(),
            detail: detail.into(),
            address: String::new(),
            output: Vec::new(),
            cwd: None,
            status: None,
            machine: None,
            space: None,
        }
    }
}

/// One grouped section of the host's keyboard-shortcut help
/// (#152): a title plus `[key, action]` rows. The host builds
/// these from the configured prefix + the user's bindings, so
/// mods render them (`herdr.helpSections()`) instead of
/// hard-coding a key list that drifts from the built-ins.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HelpSection {
    pub title: String,
    #[serde(default)]
    pub rows: Vec<[String; 2]>,
}

/// Snapshot of herdr-core state handed to mods on load/reload/refresh.
///
/// In JS this is exposed as:
/// `herdr.terminals()` / `herdr.machines()` ->
/// `[{label, detail, address, output}, ...]`,
/// `herdr.source()` -> string, `herdr.live()` -> bool,
/// `herdr.selected()` -> selected terminal address or null,
/// `herdr.focused()` -> bool (pane keyboard focus).
/// `live` is false for clearly-labelled demo data.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HerdrData {
    pub source: String,
    pub live: bool,
    #[serde(default)]
    pub terminals: Vec<HerdrEntry>,
    #[serde(default)]
    pub machines: Vec<HerdrEntry>,
    /// Address of the sidebar-selected terminal, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<String>,
    /// Address/name of the sidebar-selected machine, if any
    /// (#71; `herdr.selectedMachine()`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_machine: Option<String>,
    /// Active space name in the left sidebar (#110); None =
    /// all spaces' terminals shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_space: Option<String>,
    /// Whether the selected terminal's pane has keyboard focus.
    #[serde(default, skip_serializing_if = "is_false")]
    pub focused: bool,
    /// Working directory for file/git bindings: the selected
    /// terminal's cwd when its record carries one, else the
    /// process cwd. None in demo (bindings use a fixture).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workdir: Option<String>,
    /// Honest label for `workdir`'s origin, shown in UI/check.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub workdir_source: String,
    /// Host-computed bug-report markdown (`herdr.reportIssue()`),
    /// empty when the host did not supply one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub report_markdown: String,
    /// Prefilled new-issue URL for `report_markdown`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub report_url: String,
    /// Extra read-only roots for file bindings (config homes).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub config_roots: Vec<String>,
    /// Host-resolved herdr-cm config path (`herdr.herdrCmConfig()`):
    /// the exact file host llmComplete reads, so the mod's
    /// panel config and the host LLM config never split-brain.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub herdr_cm_config: String,
    /// The user's home directory (`herdr.home()`, upstream
    /// shape). Host-supplied real value in every mode —
    /// live, demo, --check and --snapshot alike: it is pure
    /// information with no side effect, so it is never faked
    /// or blanked (a mod that displays it in a snapshot will
    /// show the real path). Empty only when a test/host did
    /// not supply one; the binary always does ("/" fallback).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub home: String,
    /// Bare OS account name (`herdr.username()`, rtui
    /// extension refs #766; no upstream equivalent).
    /// Host-supplied from the OS account database — never
    /// $USER/%USERNAME% env — real in live, demo, --check,
    /// snapshot and headless --run-mod alike (pure info
    /// like `home`). Empty when the account is unknown or
    /// a test/host did not supply one; never guessed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
    /// Directory of the running herdr-rtui binary
    /// (`herdr.exeDir()`, rtui extension refs #796; no
    /// upstream equivalent). Pure info like `home`: real in
    /// live, demo, --check, snapshot and headless alike.
    /// Lets a mod find bundled siblings (`mods/<name>/…`)
    /// and companion binaries placed beside rtui. Empty
    /// when a test/host did not supply one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub exe_dir: String,
    /// True only while `--check` loads the mod (upstream
    /// `herdr.checking()`): the mod runs for real there,
    /// `hc(args)` included, and may skip side effects.
    #[serde(default, skip_serializing_if = "is_false")]
    pub checking: bool,
    /// True for `--demo` fixture data: real-execution
    /// bindings reject even under `--check --demo`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub demo: bool,
    /// Configured legacy prefix chord, describe form (`ctrl+b`;
    /// `herdr.settings().prefix`). Empty when the host did not
    /// supply one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prefix: String,
    /// Display label for `prefix` (`Ctrl+B`; `herdr.prefix()`).
    /// Mods naming the prefix must use this, never a hard-coded
    /// Ctrl+B — the prefix is configurable in settings.json.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prefix_label: String,
    /// Host-built shortcut help sections (#152), the same data
    /// the built-in `prefix+?` overlay renders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub help_sections: Vec<HelpSection>,
    /// Per-instance props (`herdr.props()`, #192): for an
    /// overlay mod this is the `openOverlay` spec's `props`
    /// plus `overlay` = the overlay id, so the mod can close
    /// itself with `closeOverlay(props().overlay)` exactly
    /// like upstream. Empty object for the strip/dock mod.
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub props: serde_json::Value,
}

fn one() -> u16 {
    1
}

impl UiNode {
    fn leaf(kind: &str, text: impl Into<String>) -> Self {
        UiNode {
            kind: kind.into(),
            text: Some(text.into()),
            title: None,
            children: Vec::new(),
            items: Vec::new(),
            rows: Vec::new(),
            gap: 0,
            padding: 0,
            weight: 1,
            on_click: None,
            terminal: None,
            lines: Vec::new(),
            scroll: 0,
            focused: false,
            fg: None,
            bg: None,
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            shapes: Vec::new(),
            height: 0,
            input_id: None,
            placeholder: None,
            cursor: None,
            input_rows: None,
            soft_wrap: None,
            rounded_corners: None,
            opacity: None,
            hover: None,
            cursor_pointer: false,
            src: None,
            svg_text: None,
            px_w: None,
            px_h: None,
            asset_missing: false,
            active: false,
            disabled: false,
            plain: false,
            pressed_style: None,
            click_regions: Vec::new(),
            flow_nodes: Vec::new(),
            flow_edges: Vec::new(),
            flow_ascii: false,
            wheel_up: None,
            wheel_down: None,
            id: None,
            tone: None,
            action: None,
        }
    }
    fn container(kind: &str, children: Vec<UiNode>) -> Self {
        UiNode {
            kind: kind.into(),
            text: None,
            title: None,
            children,
            items: Vec::new(),
            rows: Vec::new(),
            gap: 0,
            padding: 0,
            weight: 1,
            on_click: None,
            terminal: None,
            lines: Vec::new(),
            scroll: 0,
            focused: false,
            fg: None,
            bg: None,
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            shapes: Vec::new(),
            height: 0,
            input_id: None,
            placeholder: None,
            cursor: None,
            input_rows: None,
            soft_wrap: None,
            rounded_corners: None,
            opacity: None,
            hover: None,
            cursor_pointer: false,
            src: None,
            svg_text: None,
            px_w: None,
            px_h: None,
            asset_missing: false,
            active: false,
            disabled: false,
            plain: false,
            pressed_style: None,
            click_regions: Vec::new(),
            flow_nodes: Vec::new(),
            flow_edges: Vec::new(),
            flow_ascii: false,
            wheel_up: None,
            wheel_down: None,
            id: None,
            tone: None,
            action: None,
        }
    }
    pub fn title(mut self, t: impl Into<String>) -> Self {
        self.title = Some(t.into());
        self
    }
    pub fn gap(mut self, g: u16) -> Self {
        self.gap = g;
        self
    }
    pub fn padding(mut self, p: u16) -> Self {
        self.padding = p;
        self
    }
    pub fn weight(mut self, w: u16) -> Self {
        self.weight = w.max(1);
        self
    }
    pub fn on_click(mut self, name: impl Into<String>) -> Self {
        self.on_click = Some(name.into());
        self
    }
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn tone(mut self, tone: impl Into<String>) -> Self {
        self.tone = Some(tone.into());
        self
    }
    pub fn action(mut self, action: UiAction) -> Self {
        self.on_click = Some(action.id.clone());
        self.action = Some(action);
        self
    }
    /// Bracket-free clickable word (refs #742).
    pub fn plain(mut self, plain: bool) -> Self {
        self.plain = plain;
        self
    }
    /// Explicit canvas height in rows (0 = default).
    pub fn height(mut self, h: u16) -> Self {
        self.height = h;
        self
    }
    /// Total node count, for --check output and tests.
    /// Iterative: a hostile/deep tree must not overflow the
    /// host stack just by being counted (#82).
    pub fn count(&self) -> usize {
        let mut n = 0usize;
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            n += 1;
            stack.extend(node.children.iter());
        }
        n
    }

    /// `input` field ids in render (tree) order (#413):
    /// Tab / Shift+Tab cycle in exactly this order.
    pub fn input_ids(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            if node.kind == "input" || node.kind == "textarea" {
                if let Some(id) = &node.input_id {
                    if !out.contains(id) {
                        out.push(id.clone());
                    }
                }
            }
            stack.extend(node.children.iter().rev());
        }
        out
    }

    /// Id of the focused `input` field in this tree, if any.
    pub fn focused_input_id(&self) -> Option<String> {
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            if (node.kind == "input" || node.kind == "textarea") && node.focused {
                if let Some(id) = &node.input_id {
                    return Some(id.clone());
                }
            }
            stack.extend(node.children.iter().rev());
        }
        None
    }

    /// Kind (`input`/`textarea`) of the focused field, if any.
    pub fn focused_input_kind(&self) -> Option<&str> {
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            if (node.kind == "input" || node.kind == "textarea")
                && node.focused
                && node.input_id.is_some()
            {
                return Some(&node.kind);
            }
            stack.extend(node.children.iter().rev());
        }
        None
    }

    /// Validate a mod-supplied tree against resource caps
    /// (#82), iteratively. Called at tree entry (JS extract and
    /// JSON-tree parse) before the tree is cloned/rendered, so
    /// count/depth/string bombs are rejected with an error
    /// instead of OOMing or stack-overflowing the host.
    pub fn validate(&self) -> Result<(), String> {
        let mut nodes = 0usize;
        let mut strings = 0usize;
        let mut shapes_total = 0usize;
        let mut regions_total = 0usize;
        let mut flow_nodes_total = 0usize;
        let mut flow_edges_total = 0usize;
        let mut stack: Vec<(&UiNode, usize)> = vec![(self, 1)];
        while let Some((node, depth)) = stack.pop() {
            if depth > MAX_TREE_DEPTH {
                return Err(format!(
                    "mod: UI tree deeper than {MAX_TREE_DEPTH} levels (rejected, #82)"
                ));
            }
            nodes += 1;
            if nodes > MAX_TREE_NODES {
                return Err(format!(
                    "mod: UI tree over {MAX_TREE_NODES} nodes (rejected, #82)"
                ));
            }
            let mut check = |s: &str| -> Result<(), String> {
                if s.len() > MAX_TREE_STRING {
                    return Err(format!(
                        "mod: UI string over {MAX_TREE_STRING} bytes (rejected, #82)"
                    ));
                }
                strings += s.len();
                if strings > MAX_TREE_STRING_TOTAL {
                    return Err(format!(
                        "mod: UI strings over {MAX_TREE_STRING_TOTAL} bytes total (rejected, #82)"
                    ));
                }
                Ok(())
            };
            check(&node.kind)?;
            for s in [
                &node.text,
                &node.title,
                &node.on_click,
                &node.terminal,
                &node.fg,
                &node.bg,
                &node.input_id,
                &node.placeholder,
                &node.src,
                &node.svg_text,
            ]
                .into_iter()
                .chain(node.hover.iter().flat_map(|h| [&h.fg, &h.bg]))
                .into_iter()
                .flatten()
            {
                check(s)?;
            }
            for s in node.items.iter().chain(node.lines.iter()) {
                check(s)?;
            }
            if node.items.len() > MAX_TREE_ROWS || node.lines.len() > MAX_TREE_ROWS {
                return Err(format!(
                    "mod: UI list/lines over {MAX_TREE_ROWS} rows (rejected, #82)"
                ));
            }
            if node.rows.len() > MAX_TREE_ROWS {
                return Err(format!(
                    "mod: UI table over {MAX_TREE_ROWS} rows (rejected, #82)"
                ));
            }
            for row in &node.rows {
                if row.len() > MAX_TREE_COLS {
                    return Err(format!(
                        "mod: UI table over {MAX_TREE_COLS} columns (rejected, #82)"
                    ));
                }
                for s in row {
                    check(s)?;
                }
            }
            if node.height > MAX_CANVAS_HEIGHT {
                return Err(format!(
                    "mod: canvas height over {MAX_CANVAS_HEIGHT} rows (rejected, #82)"
                ));
            }
            if node.shapes.len() > MAX_CANVAS_SHAPES {
                return Err(format!(
                    "mod: canvas over {MAX_CANVAS_SHAPES} shapes (rejected, #82)"
                ));
            }
            shapes_total += node.shapes.len();
            if shapes_total > MAX_CANVAS_SHAPES_TOTAL {
                return Err(format!(
                    "mod: UI tree over {MAX_CANVAS_SHAPES_TOTAL} canvas shapes total (rejected, #82)"
                ));
            }
            for shape in &node.shapes {
                check(&shape.kind)?;
                if let Some(fg) = &shape.fg {
                    check(fg)?;
                }
                if shape.points.len() > MAX_CANVAS_POINTS {
                    return Err(format!(
                        "mod: canvas shape over {MAX_CANVAS_POINTS} points (rejected, #82)"
                    ));
                }
                // Finite only: NaN/inf would poison the dot
                // mapping. (From JS, JSON turns them into null
                // and the coordinate is simply absent.)
                if shape.coords().any(|v| !v.is_finite()) {
                    return Err(
                        "mod: canvas shape coordinate is not finite (rejected, #82)".into(),
                    );
                }
                if shape.width.is_some_and(|v| v < 0.0)
                    || shape.view_w.is_some_and(|v| v < 0.0)
                    || shape.view_h.is_some_and(|v| v < 0.0)
                {
                    return Err(
                        "mod: canvas path width/viewport is negative (rejected, #82)".into(),
                    );
                }
            }
            if node.click_regions.len() > MAX_CLICK_REGIONS {
                return Err(format!(
                    "mod: image over {MAX_CLICK_REGIONS} click regions (rejected, #82)"
                ));
            }
            regions_total += node.click_regions.len();
            if regions_total > MAX_CLICK_REGIONS_TOTAL {
                return Err(format!(
                    "mod: UI tree over {MAX_CLICK_REGIONS_TOTAL} click regions total (rejected, #82)"
                ));
            }
            for region in &node.click_regions {
                check(&region.id)?;
                check(&region.action)?;
                if [region.x, region.y, region.w, region.h]
                    .iter()
                    .any(|v| !v.is_finite())
                    || region.w < 0.0
                    || region.h < 0.0
                {
                    return Err(
                        "mod: click region coordinate is not finite/positive (rejected, #82)"
                            .into(),
                    );
                }
            }
            if node.flow_nodes.len() > MAX_FLOW_NODES {
                return Err(format!(
                    "mod: flowchart over {MAX_FLOW_NODES} nodes (rejected, #82)"
                ));
            }
            if node.flow_edges.len() > MAX_FLOW_EDGES {
                return Err(format!(
                    "mod: flowchart over {MAX_FLOW_EDGES} edges (rejected, #82)"
                ));
            }
            flow_nodes_total += node.flow_nodes.len();
            flow_edges_total += node.flow_edges.len();
            if flow_nodes_total > MAX_FLOW_NODES_TOTAL
                || flow_edges_total > MAX_FLOW_EDGES_TOTAL
            {
                return Err(
                    "mod: UI tree over flowchart node/edge caps (rejected, #82)".into(),
                );
            }
            for n in &node.flow_nodes {
                check(&n.id)?;
                check(&n.label)?;
                check(&n.summary)?;
                check(&n.status)?;
                if let Some(a) = &n.action {
                    check(a)?;
                }
            }
            for e in &node.flow_edges {
                check(&e.from)?;
                check(&e.to)?;
                check(&e.label)?;
                check(&e.status)?;
            }
            for child in &node.children {
                stack.push((child, depth + 1));
            }
        }
        Ok(())
    }
}

// Builder functions, named after the gpui-shell vocabulary.
pub fn v_flex(children: Vec<UiNode>) -> UiNode {
    UiNode::container("v_flex", children)
}
pub fn h_flex(children: Vec<UiNode>) -> UiNode {
    UiNode::container("h_flex", children)
}
pub fn div(children: Vec<UiNode>) -> UiNode {
    UiNode::container("div", children)
}
pub fn text(s: impl Into<String>) -> UiNode {
    UiNode::leaf("text", s)
}
pub fn paragraph(s: impl Into<String>) -> UiNode {
    UiNode::leaf("paragraph", s)
}
pub fn button(label: impl Into<String>) -> UiNode {
    UiNode::leaf("button", label)
}
/// An `svg(path)` asset node (refs #465): theme-tinted icon
/// mask upstream; glyph text is the fallback representation.
pub fn svg(src: impl Into<String>) -> UiNode {
    let mut n = UiNode::leaf("svg", "\u{25c6}");
    n.src = Some(src.into());
    n
}
/// An `image(path)` asset node (refs #465): full-color
/// upstream (SVG/PNG/JPEG); glyph text is the fallback.
pub fn image(src: impl Into<String>) -> UiNode {
    let mut n = UiNode::leaf("image", "\u{25a6}");
    n.src = Some(src.into());
    n
}
/// An inline-SVG `image` node (refs #567, rtui extension):
/// dynamic SVG text rasterized by the host, `alt` shown
/// where graphics are unavailable.
pub fn image_svg(svg_text: impl Into<String>, alt: impl Into<String>) -> UiNode {
    let mut n = UiNode::leaf("image", alt);
    n.svg_text = Some(svg_text.into());
    n
}
/// A single-line mod text field (#413), normally built by the
/// JS `Input.new(state)` compat layer, not by hand: `id` is
/// the `InputState` id keys route to, `value` its text.
pub fn input(id: impl Into<String>, value: impl Into<String>) -> UiNode {
    let mut n = UiNode::leaf("input", value);
    n.input_id = Some(id.into());
    n
}
pub fn list(items: Vec<String>) -> UiNode {
    let mut n = UiNode::container("list", Vec::new());
    n.items = items;
    n
}
/// A bordered pane showing one terminal's output lines.
/// `scroll` is lines up from the bottom (0 = follow the tail).
pub fn pty_pane(terminal: impl Into<String>, lines: Vec<String>) -> UiNode {
    let mut n = UiNode::leaf("pty_pane", "");
    n.text = None;
    n.terminal = Some(terminal.into());
    n.lines = lines;
    n
}
/// Choose the `height` lines of terminal output a pane shows,
/// cropped to the content (#74).
///
/// A terminal can be far larger than the pane (hc bg terminals
/// default to 200x120; an agent TUI centers its UI around
/// line 50, column 65), so the plain tail window is blank
/// screen plus a footer and the pane looks empty even though
/// every read succeeded. Rules:
///
/// - Follow the tail when the tail window holds at least half
///   as many non-blank lines as the densest window (shells and
///   streaming output: recent lines win).
/// - Otherwise show the densest window (topmost on ties), so a
///   centered agent UI is what the pane displays.
/// - When the chosen window is indented as a block and would
///   overflow `width`, strip the common leading spaces so the
///   text is not clipped off the right edge. Flush-left output
///   (min indent 0) is never altered.
pub fn pane_window(lines: &[String], height: usize, width: usize) -> Vec<String> {
    if height == 0 || lines.is_empty() {
        return Vec::new();
    }
    let nonblank = |l: &String| !l.trim().is_empty();
    let start = if lines.len() <= height {
        0
    } else {
        let tail = lines.len() - height;
        let score = |s: usize| lines[s..s + height].iter().filter(|l| nonblank(l)).count();
        let (mut best, mut best_score) = (tail, score(tail));
        for s in 0..tail {
            let sc = score(s);
            if sc > best_score {
                (best, best_score) = (s, sc);
            }
        }
        if score(tail) * 2 >= best_score {
            tail
        } else {
            best
        }
    };
    let window = &lines[start..(start + height).min(lines.len())];
    let indent = window
        .iter()
        .filter(|l| nonblank(l))
        .map(|l| l.chars().take_while(|c| *c == ' ').count())
        .min()
        .unwrap_or(0);
    let overflows = window.iter().any(|l| l.chars().count() > width);
    if indent == 0 || !overflows {
        return window.to_vec();
    }
    window
        .iter()
        .map(|l| l.chars().skip(indent).collect())
        .collect()
}

pub fn table(rows: Vec<Vec<String>>) -> UiNode {
    let mut n = UiNode::container("table", Vec::new());
    n.rows = rows;
    n
}
/// A braille canvas of normalized-coordinate shapes (rtui
/// extension, not a GPUI API; see [`CanvasShape`]). Set rows
/// with `.height(n)`; 0 asks for [`DEFAULT_CANVAS_HEIGHT`].
pub fn canvas(shapes: Vec<CanvasShape>) -> UiNode {
    let mut n = UiNode::container("canvas", Vec::new());
    n.shapes = shapes;
    n
}
/// A cell flowchart of declarative nodes/edges (rtui
/// extension, refs #690; see [`FlowNode`]). Painted by
/// the host in terminal cells — no graphics protocol —
/// with click hitboxes per node `action`.
pub fn flowchart(nodes: Vec<FlowNode>, edges: Vec<FlowEdge>) -> UiNode {
    let mut n = UiNode::container("flowchart", Vec::new());
    n.flow_nodes = nodes;
    n.flow_edges = edges;
    n
}

pub use adapter::{semantic_adapter_enabled, SemanticMod, SEMANTIC_ADAPTER_ENV};
pub use loader::{
    load_mod, load_mod_with, parse_mod_source, parse_mod_source_with, ModKind,
    ModWatcher,
};
/// Hitbox action for a mod `pty_pane` click (#68).
pub const PTY_PANE_ACTION: &str = "__pty_pane_focus";

/// Hitbox action prefix for a mod `input` field (#413):
/// `__rtui_input_focus:<id>`. Host-owned like
/// [`PTY_PANE_ACTION`]: a click focuses that `InputState`
/// instead of dispatching a mod click handler.
pub const INPUT_FOCUS_ACTION_PREFIX: &str = "__rtui_input_focus:";
pub use render::{
    action_at, flow_at, merge_border_junctions, region_at, render, render_styled,
    render_styled_in_frame, render_styled_in_frame_edges, render_styled_in_frame_with_images,
    render_styled_in_frame_with_images_flow, click_region_rect, render_styled_with_images,
    render_styled_with_images_flow, render_with_hitboxes, wheel_at, BorderStyle, Hitbox,
    ImageLookup, PaneStyle, RegionRef,
};

/// A side effect a mod asked the host to perform
/// (`herdr.copyText()` / `herdr.openUrl()`). Mods only queue
/// effects; the host validates and executes them after a click /
/// hotkey dispatch, so `--snapshot` never copies or opens
/// anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEffect {
    CopyText(String),
    OpenUrl(String),
    /// `herdr.openOverlay(spec)` (#192): gesture-bound like
    /// copy/open. `id` is minted in JS so the call can return
    /// it synchronously (upstream returns the id); `spec` is
    /// the JSON spec object, validated by the host.
    OpenOverlay { id: String, spec: String },
    /// `herdr.closeOverlay(id)` (#192).
    CloseOverlay(String),
    /// `herdr.notify({title, body})`: NOT gesture-bound
    /// (completion notifications fire from async
    /// continuations); the host rate-limits/coalesces and
    /// shows status + bell/OSC. Queueing is capped in JS
    /// and validated (lengths) on drain.
    Notify { title: String, body: String },
    /// `herdr.handoverState("running"|"waiting"|"idle"|"error")`:
    /// herdr-cm handover hint for the host status slot
    /// (green CM● running / yellow CM⇅ waiting human /
    /// idle / red CM× error).
    /// Allowlisted in JS + on drain; display only.
    HandoverState(String),
    /// `cx.quit()` from a click/hotkey handler: exit the TUI,
    /// same as the host `quit` button action / `prefix+q`.
    /// Gesture-bound in JS like copy/open, so a timer, load,
    /// or render call can never quit the app under the user.
    Quit,
    /// `cx.close()` from a click/hotkey handler: close THIS
    /// mod only (dock pane or overlay), program keeps
    /// running. Gesture-bound like `cx.quit()`. The host
    /// knows which session queued it, so a mod can never
    /// close another mod.
    CloseSelf,
    /// `herdr.setBadge(text)` (upstream: badge on the app
    /// icon; here the status bar is the app-icon equivalent,
    /// refs #355). `None` clears. NOT gesture-bound — a mod
    /// sets it at load and when its state changes, like
    /// `notify`. Last call wins across mods; the host tracks
    /// the owning session so closing/erroring the owner
    /// clears it. The host sanitizes + caps the text
    /// (control chars stripped, <= 4 cells) before display.
    SetBadge(Option<String>),
    /// `herdr.run(name, args)` (refs #424): upstream command
    /// dispatch. JS validates known-command args synchronously
    /// (upstream semantics); the host executes async and
    /// surfaces failures as status/toast, never fake success.
    /// `args` is a JSON object string. Any-context, queue-capped
    /// in JS (max 16 pending run effects).
    RunCommand { name: String, args: String },
    /// `herdr.xWindowCapture({windowId})` (refs #468,
    /// rtui-only): show one X11 window over the selected
    /// pane via the Rio capture protocol. Gesture-bound in
    /// JS like `openOverlay` — a timer/render/load call
    /// throws, so capture can only start from a real user
    /// click/hotkey/key in a mod. The host (herdr-rtui) is
    /// the sole emitter of the capture sequence; pane
    /// programs have no path to it. `window_id` is the
    /// decimal XID string, validated on drain.
    XWindowCapture { window_id: String },
    /// `herdr.xWindowStop()` (refs #468): stop the capture
    /// above. Gesture-bound like the start.
    XWindowStop,
}

/// An async host request a mod queued (`herdr.hc(...)` /
/// `herdr.worktree(...)` / `herdr.llmComplete(...)` /
/// `herdr.exec(...)`):
/// JS mints `id`, stores the promise in its pending
/// registry, and the host drains these with
/// `ModWatcher::take_requests`, executes off-thread, and
/// settles the promise with `ModWatcher::deliver`.
/// `params` is a JSON string; the host validates op +
/// params (allowlist, caps) before acting — this type is
/// transport only, it grants nothing by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRequest {
    pub id: u64,
    pub op: String,
    pub params: String,
}

/// Validate a mod-requested URL before the host hands it to an
/// OS opener (#87). Allowlist, not blocklist: https only, a real
/// host, ASCII only, and only characters that are safe unencoded
/// in a URL *and* inert in every shell. Shell metacharacters and
/// quoting/escape characters (`&` outside the query, `| ^ < > " '
/// \` $ ; ( ) { } [ ]` outside an IPv6 host, `\`, `!`, `*`,
/// whitespace, control, non-ASCII) are rejected — a mod that
/// needs them percent-encodes them, as the prefilled report-issue
/// URL does (`?title=%5Bbug%5D...&body=...%0A...`: `&`/`=` are
/// allowed as query separators, `%` only as a valid `%XX`).
/// This is defence in depth: the opener itself never uses a
/// shell (see `open_url_command`), so even a validator miss
/// cannot become command injection.
pub fn validate_open_url(url: &str) -> Result<(), String> {
    let rest = url.strip_prefix("https://")
        .ok_or_else(|| "openUrl: only https:// URLs are allowed".to_string())?;
    if url.len() > 8192 || !url.is_ascii() {
        return Err("openUrl: URL too long or not ASCII (percent-encode it)".into());
    }
    // Authority is up to the first path/query/fragment delimiter.
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(auth_end);
    // No userinfo: `https://github.com@evil.example/` must not
    // look like github.com to a reader (or a log).
    if authority.contains('@') {
        return Err("openUrl: userinfo (@) in URL authority is not allowed".into());
    }
    validate_open_host(authority)?;
    // Tail: path [?query] [#fragment]. `&`/`=` only separate
    // query pairs; in a path/fragment they are exactly the
    // `.../&calc` / `...#&calc` injection shape (#87).
    let (before_fragment, fragment) = match tail.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (tail, None),
    };
    let (path, query) = match before_fragment.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (before_fragment, None),
    };
    validate_url_part(path, false)?;
    if let Some(q) = query {
        validate_url_part(q, true)?;
    }
    if let Some(f) = fragment {
        if f.contains('#') {
            return Err("openUrl: URL has more than one #".into());
        }
        validate_url_part(f, false)?;
    }
    Ok(())
}

/// Host\[:port\] or \[IPv6\]\[:port\]: dotted labels of
/// alphanumerics/hyphens (or `localhost`), numeric port.
fn validate_open_host(authority: &str) -> Result<(), String> {
    let err = || "openUrl: URL has no valid host".to_string();
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let (ip, after) = rest.split_once(']').ok_or_else(err)?;
        // IPv6 literal: hex, colons, and dots (v4 tail) only,
        // and it must contain a colon.
        if !ip.contains(':')
            || !ip.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.')
        {
            return Err(err());
        }
        let port = if after.is_empty() {
            None
        } else if let Some(p) = after.strip_prefix(':') {
            Some(p)
        } else {
            return Err(err());
        };
        (ip, port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        }
    };
    if let Some(port) = port {
        if port.is_empty()
            || !port.bytes().all(|b| b.is_ascii_digit())
            || port.parse::<u32>().map(|p| p == 0 || p > 65535).unwrap_or(true)
        {
            return Err(err());
        }
    }
    if authority.starts_with('[') {
        return Ok(()); // IPv6 literal checked above
    }
    if host == "localhost" {
        return Ok(());
    }
    let labels: Vec<&str> = host.split('.').collect();
    let valid_label = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    if labels.len() < 2
        || !labels.iter().all(|l| valid_label(l))
        || labels.last().map(|t| t.len() < 2 || !t.bytes().all(|b| b.is_ascii_alphabetic()))
            .unwrap_or(true)
    {
        return Err(err());
    }
    Ok(())
}

/// One URL part (path, query, or fragment): unreserved +
/// `/ : @ , +` (plus `& =` in the query only), `%` solely as a
/// valid hex triplet, never `%00`. Everything else — shell
/// metacharacters, quotes, backslash, brackets, whitespace,
/// control — is rejected; percent-encode it instead.
fn validate_url_part(part: &str, is_query: bool) -> Result<(), String> {
    let bytes = part.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9'
            | b'-' | b'.' | b'_' | b'~' | b'/' | b':' | b'@' | b',' | b'+' => i += 1,
            b'&' | b'=' if is_query => i += 1,
            b'%' => {
                let hex = bytes.get(i + 1..i + 3).ok_or_else(|| {
                    "openUrl: % must be followed by two hex digits".to_string()
                })?;
                if !hex.iter().all(|h| h.is_ascii_hexdigit()) || hex == b"00" {
                    return Err("openUrl: % must be a valid %XX (not %00)".into());
                }
                i += 3;
            }
            _ => {
                return Err(format!(
                    "openUrl: character {:?} is not allowed unencoded (percent-encode it)",
                    b as char
                ));
            }
        }
    }
    Ok(())
}

/// The OS opener command for a validated URL, as a pure
/// (program, argv) pair so every platform's shape is unit
/// testable on any OS (#87). Never a shell: on Windows this is
/// `rundll32.exe url.dll,FileProtocolHandler <url>`, NOT
/// `cmd /C start <url>` — cmd re-parses its command line, so a
/// URL containing `&`/`^`/`%VAR%` was an injection shape even
/// though Rust passed it as one argv element. rundll32 receives
/// the URL as a single argument; the validator additionally
/// guarantees it contains no space, quote, or backslash, so
/// Windows argv quoting cannot split it. `override_cmd`
/// (`$HERDR_RTUI_OPEN_CMD`, tests/headless) wins when non-empty.
/// UNVERIFIED on real Windows: rundll32/FileProtocolHandler is
/// the long-standing shell-free opener, but no Windows run has
/// confirmed it here yet.
pub fn open_url_command(
    os: &str,
    url: &str,
    override_cmd: Option<&str>,
) -> (String, Vec<String>) {
    if let Some(cmd) = override_cmd.filter(|c| !c.is_empty()) {
        return (cmd.to_string(), vec![url.to_string()]);
    }
    match os {
        "windows" => (
            "rundll32.exe".to_string(),
            vec!["url.dll,FileProtocolHandler".to_string(), url.to_string()],
        ),
        "macos" => ("open".to_string(), vec![url.to_string()]),
        _ => ("xdg-open".to_string(), vec![url.to_string()]),
    }
}

#[cfg(test)]
mod open_url_tests {
    use super::{open_url_command, pane_window, validate_open_url};

    #[test]
    fn accepts_normal_and_prefilled_issue_urls() {
        for url in [
            "https://example.com/",
            "https://example.com/path/to-page_1.2~x",
            "https://sub.example.co.uk:8443/a/b?x=1&y=two+words#frag",
            "https://localhost:3000/x",
            "https://[::1]:8443/x",
            // The exact shape report_issue_url() builds: & as a
            // query separator, everything else percent-encoded.
            "https://github.com/jshawnwang/herdr-rtui/issues/new?title=%5Bbug%5D%20herdr-rtui%200.2.9%3A%20&body=%23%23%20What%20happened%0A%0A%3C%21--%20x%20--%3E%0A-%20terminals%3A%203%20%C2%B7%20machines%3A%201%0A",
        ] {
            assert!(validate_open_url(url).is_ok(),
                    "{url}: {:?}", validate_open_url(url));
        }
    }

    #[test]
    fn rejects_shell_injection_shapes() {
        for url in [
            // cmd /C start separators & escapes (#87)
            "https://example.com/&calc.exe",
            "https://example.com/?x=1^&calc.exe",
            "https://example.com/%PATH%",
            "https://example.com/?x=%0A&y=1|calc",
            "https://example.com/#&calc",
            "https://example.com/x;calc",
            "https://example.com/$(calc)",
            "https://example.com/`calc`",
            // quotes / whitespace / control / backslash
            "https://example.com/\"&calc&\"",
            "https://example.com/'calc'",
            "https://exa mple.com/",
            "https://example.com/x\ty",
            "https://example.com/x\ny",
            "https://example.com\\@evil.example/",
            "https://example.com/<script>",
            "https://example.com/{x}",
            "https://example.com/(x)",
            "https://example.com/x!",
            "https://example.com/x*",
            // bad percent-encoding
            "https://example.com/%zz",
            "https://example.com/%2",
            "https://example.com/%",
            "https://example.com/%00",
            // scheme / host tricks
            "http://example.com/",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "https://github.com@evil.example/",
            "https://example/",
            "https://exa_mple.com/",
            "https://-example.com/",
            "https://example.com:99999/",
            "https://example.com:abc/",
            "https:///path",
            // non-ASCII must be percent-encoded / punycode
            "https://example.com/café",
            "https://exämple.com/",
        ] {
            assert!(validate_open_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn pane_window_crops_centered_agent_ui_74() {
        // OpenCode in a 200x120 hc terminal, as read live:
        // blank head, UI centered ~line 53 / column 65, blank
        // middle, footer on the last screen line. The plain
        // tail window is blank; the crop must show the UI.
        let mut lines: Vec<String> = vec![String::new(); 52];
        lines.push(format!("{}OPENCODE", " ".repeat(82)));
        lines.push(String::new());
        lines.push(format!("{}┃  Ask anything…", " ".repeat(64)));
        lines.push(format!("{}┃  Build · DeepSeek V4.1 Flash Free", " ".repeat(64)));
        lines.extend(vec![String::new(); 49]);
        lines.push("   /home/u/project:master".into());
        let win = pane_window(&lines, 22, 77);
        assert!(win.iter().any(|l| l.contains("Ask anything")), "{win:?}");
        assert!(win.iter().any(|l| l.contains("OPENCODE")), "{win:?}");
        // Dedented: no line still carries the 64-space block
        // indent that clipped text off a 77-cell pane.
        assert!(win.iter().all(|l| !l.starts_with(&" ".repeat(40))), "{win:?}");
    }

    #[test]
    fn pane_window_follows_shell_tail() {
        // Streaming/shell output: recent lines win even when an
        // older window is denser.
        let mut lines: Vec<String> = (0..30).map(|i| format!("old {i}")).collect();
        lines.extend((0..10).map(|i| format!("new {i}")));
        lines.extend(vec![String::new(); 5]);
        lines.push("$".into());
        let win = pane_window(&lines, 22, 77);
        assert_eq!(win.last().map(String::as_str), Some("$"));
        assert!(win.iter().any(|l| l == "new 9"), "{win:?}");
        // Fits entirely: unchanged, flush-left never dedented.
        let small = vec!["$ ls".to_string(), "  indented".to_string()];
        assert_eq!(pane_window(&small, 22, 77), small);
        assert!(pane_window(&small, 0, 77).is_empty());
    }

    #[test]
    fn opener_never_uses_a_shell() {
        let url = "https://github.com/a/b/issues/new?title=x&body=y%0A";
        let (prog, args) = open_url_command("windows", url, None);
        assert_eq!(prog, "rundll32.exe");
        assert_eq!(args, ["url.dll,FileProtocolHandler", url]);
        assert_ne!(prog, "cmd");
        assert_eq!(
            open_url_command("macos", url, None),
            ("open".into(), vec![url.into()])
        );
        assert_eq!(
            open_url_command("linux", url, None),
            ("xdg-open".into(), vec![url.into()])
        );
        // Test/headless override wins on every OS; empty = unset.
        assert_eq!(
            open_url_command("windows", url, Some("/tmp/fake-opener")),
            ("/tmp/fake-opener".into(), vec![url.into()])
        );
        assert_eq!(open_url_command("windows", url, Some("")).0, "rundll32.exe");
    }

    #[test]
    fn image_node_json_compat_and_asset_rules() {
        use super::*;
        // Old JSON trees (no src/px fields) still parse.
        let old: UiNode =
            serde_json::from_str(r#"{"type":"v_flex","children":[{"type":"text","text":"hi"}]}"#)
                .unwrap();
        assert_eq!(old.children[0].src, None);
        // New fields round-trip; defaults stay out of the JSON.
        let mut img = image("chart.svg");
        img.px_w = Some(288);
        img.px_h = Some(108);
        let json = serde_json::to_string(&img).unwrap();
        assert!(json.contains(r#""src":"chart.svg""#), "{json}");
        assert!(!json.contains("asset_missing"), "{json}");
        let back: UiNode = serde_json::from_str(&json).unwrap();
        assert_eq!(back, img);
        // Asset resolution: relative only, .. / absolute refused.
        let root = std::path::Path::new("/mods/foo");
        assert_eq!(
            resolve_asset(root, "icons/a.svg"),
            Some(root.join("icons/a.svg"))
        );
        assert_eq!(resolve_asset(root, "../secret.svg"), None);
        assert_eq!(resolve_asset(root, "/etc/passwd"), None);
        assert_eq!(resolve_asset(root, ""), None);
        // Missing marking follows the same rule.
        let mut tree = v_flex(vec![image("nope.svg"), svg("../x.svg")]);
        mark_missing_assets(&mut tree, root);
        assert!(tree.children[0].asset_missing);
        assert!(tree.children[1].asset_missing);
    }

    #[test]
    fn inline_svg_panel_caps_and_content_key() {
        use super::*;
        // #567: inline SVG is panel-sized (96x32), file
        // images keep the 32x6 icon/chart cap.
        let mut flow = image_svg("<svg/>", "flowchart");
        flow.px_w = Some(4000);
        flow.px_h = Some(4000);
        assert_eq!(flow.image_cells((10, 20)),
            (MAX_PANEL_IMAGE_COLS, MAX_PANEL_IMAGE_ROWS));
        let json = serde_json::to_string(&flow).unwrap();
        assert!(json.contains("svg_text"), "{json}");
        let back: UiNode = serde_json::from_str(&json).unwrap();
        assert_eq!(back, flow);
        // Content-hash key: stable for same text, changes
        // with text (static panel reuses one upload, #564).
        let k1 = flow.image_key((10, 20)).unwrap();
        assert!(k1.src.starts_with("inline:"), "{}", k1.src);
        assert_eq!(k1, flow.image_key((10, 20)).unwrap());
        let other = image_svg("<svg><rect/></svg>", "x");
        assert_ne!(k1.src, other.image_key((10, 20)).unwrap().src);
        // Inline never counts as a missing file asset.
        let mut tree = v_flex(vec![flow]);
        mark_missing_assets(&mut tree, std::path::Path::new("/mods/foo"));
        assert!(!tree.children[0].asset_missing);
    }
}
