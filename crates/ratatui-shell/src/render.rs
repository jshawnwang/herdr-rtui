//! Render a [`UiNode`] tree into a Ratatui frame area.
//! Unknown node types render as a visible placeholder, never a panic:
//! a mod written for herdr-app should degrade, not crash the client.

use crate::{
    CanvasShape, ClickRegion, UiNode, DEFAULT_CANVAS_HEIGHT, DIACRITICS, FALLBACK_CELL_PX,
};
use ratatui::layout::{Constraint, Direction, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::widgets::canvas::{Canvas, Circle, Line, Points, Rectangle};
use ratatui::text::{Line as TextLine, Span};
use ratatui::widgets::{Block, BorderType, Borders, List, Paragraph, Row, Table, Wrap};
use ratatui::Frame;

/// Pane border line style, Zellij-inspired: rounded corners by
/// default, the pane title embedded in the top border, the
/// focused pane's border accent-colored + bold and unfocused
/// panes dim (see [`PaneStyle`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderStyle {
    #[default]
    Rounded,
    Plain,
    Heavy,
    Double,
    None,
}

impl BorderStyle {
    /// Parse `rounded|plain|heavy|double|none` (aliases:
    /// `thick` = heavy, `square` = plain, `off` = none).
    pub fn parse(s: &str) -> Result<BorderStyle, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "rounded" => Ok(BorderStyle::Rounded),
            "plain" | "square" => Ok(BorderStyle::Plain),
            "heavy" | "thick" => Ok(BorderStyle::Heavy),
            "double" => Ok(BorderStyle::Double),
            "none" | "off" => Ok(BorderStyle::None),
            other => Err(format!(
                "invalid border_style {other:?} (rounded|plain|heavy|double|none)"
            )),
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            BorderStyle::Rounded => "rounded",
            BorderStyle::Plain => "plain",
            BorderStyle::Heavy => "heavy",
            BorderStyle::Double => "double",
            BorderStyle::None => "none",
        }
    }
    /// Ratatui border type, or `None` for borderless panes.
    pub fn border_type(&self) -> Option<BorderType> {
        match self {
            BorderStyle::Rounded => Some(BorderType::Rounded),
            BorderStyle::Plain => Some(BorderType::Plain),
            BorderStyle::Heavy => Some(BorderType::Thick),
            BorderStyle::Double => Some(BorderType::Double),
            BorderStyle::None => None,
        }
    }
}

/// How pane borders are drawn: line style + focused/unfocused
/// colors. The host passes its theme accent/border colors;
/// the default is rounded with a cyan accent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneStyle {
    pub border: BorderStyle,
    pub accent: Color,
    pub unfocused: Color,
    /// Horizontal cells between a pane border and its content.
    /// Default 0 (tight, Zellij-like); vertical padding is
    /// always 0. Host-configurable 0..=2.
    pub padding: u16,
    /// ASCII-only glyphs (`icons: ascii`): the mod `input`
    /// edge is `|` instead of `▎` (#413).
    pub ascii: bool,
    /// Pointer cell for mod `.hover()` / `.cursor_pointer()`
    /// painting; None = no pointer known (snapshot/demo).
    pub pointer: Option<(u16, u16)>,
    /// Host hover highlight bg (C2 cursor_pointer affordance).
    pub hover_bg: Color,
    /// Pressed mod-button cell (refs #571): pointer-down on a
    /// button, plus the brief flash after a landed click.
    /// Host owns timing (motion off = held only, no flash);
    /// render only paints. None = nothing pressed.
    pub pressed: Option<(u16, u16)>,
    /// Active toggle/panel button paint (refs #571): accent
    /// bg + contrasting fg, distinct from hover selection.
    pub active_bg: Color,
    pub active_fg: Color,
    /// Outer cell size in px for svg/image reservation
    /// (refs #465); fallback 10x20 until the host probe
    /// answers. Reservation only — rasterize is the host's.
    pub cell_px: (u16, u16),
}

impl Default for PaneStyle {
    fn default() -> Self {
        PaneStyle {
            border: BorderStyle::Rounded,
            accent: Color::Cyan,
            unfocused: Color::DarkGray,
            padding: 0,
            ascii: false,
            pointer: None,
            hover_bg: Color::Rgb(0x26, 0x32, 0x4d),
            pressed: None,
            active_bg: Color::Rgb(0x2e, 0x6f, 0xd8),
            active_fg: Color::Rgb(0xff, 0xff, 0xff),
            cell_px: FALLBACK_CELL_PX,
        }
    }
}

impl PaneStyle {
    /// Border style for one pane: focused = accent + bold,
    /// unfocused = dim.
    pub fn border_style(&self, focused: bool) -> Style {
        if focused {
            Style::default().fg(self.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(self.unfocused).add_modifier(Modifier::DIM)
        }
    }
    /// Content area inside `block` for `area`: border inset,
    /// then `padding` cells horizontally, 0 vertically.
    pub fn inner_area(&self, block: &Block<'_>, area: Rect) -> Rect {
        block.inner(area).inner(Margin {
            horizontal: self.padding.min(2),
            vertical: 0,
        })
    }
    /// A pane block with the title embedded in the top border
    /// (`╭─ title ───╮`), Zellij-style. Borderless panes keep
    /// the title as a heading row (Block renders it, inner
    /// starts below it).
    pub fn block(&self, title: &str, focused: bool) -> Block<'_> {
        self.block_edges(title, focused, Borders::ALL)
    }
    /// Like [`Self::block`], drawing only `borders` sides
    /// (#314: panes flush to the far-left/far-right screen
    /// edge omit that vertical side — space is expensive,
    /// borders belong to internal dividers; the top/bottom
    /// lines and title stay).
    pub fn block_edges(&self, title: &str, focused: bool, borders: Borders) -> Block<'_> {
        let title = title.trim();
        if title.is_empty() {
            self.block_line_edges(TextLine::default(), focused, borders)
        } else {
            self.block_line_edges(TextLine::from(title.to_string()), focused, borders)
        }
    }
    /// Like [`Self::block`], with a styled title line (e.g. a
    /// colored status symbol after the label). The caller owns
    /// ellipsizing to the pane width; one space of padding is
    /// added on each side, same as the plain title.
    pub fn block_line<'a>(&self, title: TextLine<'a>, focused: bool) -> Block<'a> {
        self.block_line_edges(title, focused, Borders::ALL)
    }
    /// [`Self::block_line`] with explicit sides; see
    /// [`Self::block_edges`].
    pub fn block_line_edges<'a>(
        &self,
        title: TextLine<'a>,
        focused: bool,
        borders: Borders,
    ) -> Block<'a> {
        let block = Block::default()
            .border_style(self.border_style(focused))
            .title_style(self.border_style(focused));
        let block = match self.border.border_type() {
            Some(t) => block.borders(borders).border_type(t),
            None => block.borders(Borders::NONE),
        };
        if title.spans.is_empty() {
            block
        } else {
            let mut spans = vec![Span::raw(" ")];
            spans.extend(title.spans);
            spans.push(Span::raw(" "));
            block.title(TextLine::from(spans))
        }
    }
}

/// Which sides of a node's area sit flush against an enclosing
/// pane border, so a bordered node can grow one cell into that
/// border and share the line instead of drawing a second one
/// beside it (Zellij-style connected frames).
#[derive(Debug, Clone, Copy, Default)]
struct Flush {
    top: bool,
    bottom: bool,
    left: bool,
    right: bool,
}

/// Grow `area` one cell into each flush side, clamped to `limit`
/// (the enclosing frame), so the node's border coincides with
/// the frame border on those sides.
fn expand_flush(area: Rect, flush: Flush, limit: Rect) -> Rect {
    let mut r = area;
    if flush.left && r.x > limit.x {
        r.x -= 1;
        r.width += 1;
    }
    if flush.top && r.y > limit.y {
        r.y -= 1;
        r.height += 1;
    }
    if flush.right && r.x + r.width < limit.x + limit.width {
        r.width += 1;
    }
    if flush.bottom && r.y + r.height < limit.y + limit.height {
        r.height += 1;
    }
    r
}

/// Does this node draw a pane border of its own (given the host
/// border style)? Borderless (`none`) panes never share lines.
fn is_bordered(node: &UiNode, pane: &PaneStyle) -> bool {
    if pane.border.border_type().is_none() {
        return false;
    }
    match node.kind.as_str() {
        "pty_pane" => true,
        "div" => node.title.is_some() || node.padding > 0,
        "list" | "table" | "canvas" | "flowchart" => node.title.is_some(),
        _ => false,
    }
}

// Border-glyph connectivity, for junction merging. Bits:
const CONN_N: u8 = 1;
const CONN_E: u8 = 2;
const CONN_S: u8 = 4;
const CONN_W: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GlyphFamily {
    Light,
    Heavy,
    Double,
}

/// (family, connections, rounded corner) for a border glyph.
fn glyph_info(c: char) -> Option<(GlyphFamily, u8, bool)> {
    use GlyphFamily::*;
    let (fam, conn, rounded) = match c {
        '─' => (Light, CONN_E | CONN_W, false),
        '│' => (Light, CONN_N | CONN_S, false),
        '┌' => (Light, CONN_E | CONN_S, false),
        '┐' => (Light, CONN_W | CONN_S, false),
        '└' => (Light, CONN_E | CONN_N, false),
        '┘' => (Light, CONN_W | CONN_N, false),
        '╭' => (Light, CONN_E | CONN_S, true),
        '╮' => (Light, CONN_W | CONN_S, true),
        '╰' => (Light, CONN_E | CONN_N, true),
        '╯' => (Light, CONN_W | CONN_N, true),
        '├' => (Light, CONN_N | CONN_E | CONN_S, false),
        '┤' => (Light, CONN_N | CONN_W | CONN_S, false),
        '┬' => (Light, CONN_E | CONN_W | CONN_S, false),
        '┴' => (Light, CONN_E | CONN_W | CONN_N, false),
        '┼' => (Light, CONN_N | CONN_E | CONN_S | CONN_W, false),
        '━' => (Heavy, CONN_E | CONN_W, false),
        '┃' => (Heavy, CONN_N | CONN_S, false),
        '┏' => (Heavy, CONN_E | CONN_S, false),
        '┓' => (Heavy, CONN_W | CONN_S, false),
        '┗' => (Heavy, CONN_E | CONN_N, false),
        '┛' => (Heavy, CONN_W | CONN_N, false),
        '┣' => (Heavy, CONN_N | CONN_E | CONN_S, false),
        '┫' => (Heavy, CONN_N | CONN_W | CONN_S, false),
        '┳' => (Heavy, CONN_E | CONN_W | CONN_S, false),
        '┻' => (Heavy, CONN_E | CONN_W | CONN_N, false),
        '╋' => (Heavy, CONN_N | CONN_E | CONN_S | CONN_W, false),
        '═' => (Double, CONN_E | CONN_W, false),
        '║' => (Double, CONN_N | CONN_S, false),
        '╔' => (Double, CONN_E | CONN_S, false),
        '╗' => (Double, CONN_W | CONN_S, false),
        '╚' => (Double, CONN_E | CONN_N, false),
        '╝' => (Double, CONN_W | CONN_N, false),
        '╠' => (Double, CONN_N | CONN_E | CONN_S, false),
        '╣' => (Double, CONN_N | CONN_W | CONN_S, false),
        '╦' => (Double, CONN_E | CONN_W | CONN_S, false),
        '╩' => (Double, CONN_E | CONN_W | CONN_N, false),
        '╬' => (Double, CONN_N | CONN_E | CONN_S | CONN_W, false),
        _ => return None,
    };
    Some((fam, conn, rounded))
}

fn glyph_for(fam: GlyphFamily, conn: u8, rounded: bool) -> Option<char> {
    use GlyphFamily::*;
    Some(match (fam, conn) {
        (Light, c) if c == CONN_E | CONN_W => '─',
        (Light, c) if c == CONN_N | CONN_S => '│',
        (Light, c) if c == CONN_E | CONN_S => if rounded { '╭' } else { '┌' },
        (Light, c) if c == CONN_W | CONN_S => if rounded { '╮' } else { '┐' },
        (Light, c) if c == CONN_E | CONN_N => if rounded { '╰' } else { '└' },
        (Light, c) if c == CONN_W | CONN_N => if rounded { '╯' } else { '┘' },
        (Light, c) if c == CONN_N | CONN_E | CONN_S => '├',
        (Light, c) if c == CONN_N | CONN_W | CONN_S => '┤',
        (Light, c) if c == CONN_E | CONN_W | CONN_S => '┬',
        (Light, c) if c == CONN_E | CONN_W | CONN_N => '┴',
        (Light, c) if c == CONN_N | CONN_E | CONN_S | CONN_W => '┼',
        (Heavy, c) if c == CONN_E | CONN_W => '━',
        (Heavy, c) if c == CONN_N | CONN_S => '┃',
        (Heavy, c) if c == CONN_E | CONN_S => '┏',
        (Heavy, c) if c == CONN_W | CONN_S => '┓',
        (Heavy, c) if c == CONN_E | CONN_N => '┗',
        (Heavy, c) if c == CONN_W | CONN_N => '┛',
        (Heavy, c) if c == CONN_N | CONN_E | CONN_S => '┣',
        (Heavy, c) if c == CONN_N | CONN_W | CONN_S => '┫',
        (Heavy, c) if c == CONN_E | CONN_W | CONN_S => '┳',
        (Heavy, c) if c == CONN_E | CONN_W | CONN_N => '┻',
        (Heavy, c) if c == CONN_N | CONN_E | CONN_S | CONN_W => '╋',
        (Double, c) if c == CONN_E | CONN_W => '═',
        (Double, c) if c == CONN_N | CONN_S => '║',
        (Double, c) if c == CONN_E | CONN_S => '╔',
        (Double, c) if c == CONN_W | CONN_S => '╗',
        (Double, c) if c == CONN_E | CONN_N => '╚',
        (Double, c) if c == CONN_W | CONN_N => '╝',
        (Double, c) if c == CONN_N | CONN_E | CONN_S => '╠',
        (Double, c) if c == CONN_N | CONN_W | CONN_S => '╣',
        (Double, c) if c == CONN_E | CONN_W | CONN_S => '╦',
        (Double, c) if c == CONN_E | CONN_W | CONN_N => '╩',
        (Double, c) if c == CONN_N | CONN_E | CONN_S | CONN_W => '╬',
        _ => return None,
    })
}

/// Merge adjacent pane borders into connected frames: where a
/// border glyph's neighbours connect into it, redraw it as the
/// proper tee/cross junction (`├┤┬┴┼`, heavy/double variants).
/// Rounded corners stay rounded; parallel double lines (a
/// neighbour that does not connect toward the cell) are left
/// alone. Styles/colors of the cell are preserved. This is what
/// turns separately-drawn pane boxes that share a border line
/// into one Zellij-style frame.
pub fn merge_border_junctions(buffer: &mut ratatui::buffer::Buffer, area: Rect) {
    let area = area.intersection(buffer.area);
    if area.width == 0 || area.height == 0 {
        return;
    }
    // Snapshot symbols first so merges don't cascade by scan order.
    let symbols: Vec<Vec<char>> = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| {
                    buffer[(area.x + x, area.y + y)]
                        .symbol()
                        .chars()
                        .next()
                        .unwrap_or(' ')
                })
                .collect()
        })
        .collect();
    let conn_at = |x: i32, y: i32| -> u8 {
        if x < 0 || y < 0 || x >= area.width as i32 || y >= area.height as i32 {
            return 0;
        }
        glyph_info(symbols[y as usize][x as usize])
            .map(|(_, c, _)| c)
            .unwrap_or(0)
    };
    for y in 0..area.height {
        for x in 0..area.width {
            let Some((fam, own, rounded)) = glyph_info(symbols[y as usize][x as usize])
            else {
                continue;
            };
            let (xi, yi) = (x as i32, y as i32);
            let mut want = own;
            if conn_at(xi, yi - 1) & CONN_S != 0 {
                want |= CONN_N;
            }
            if conn_at(xi, yi + 1) & CONN_N != 0 {
                want |= CONN_S;
            }
            if conn_at(xi - 1, yi) & CONN_E != 0 {
                want |= CONN_W;
            }
            if conn_at(xi + 1, yi) & CONN_W != 0 {
                want |= CONN_E;
            }
            if want != own {
                if let Some(g) = glyph_for(fam, want, rounded) {
                    buffer[(area.x + x, area.y + y)].set_symbol(&g.to_string());
                }
            }
        }
    }
}

/// Which image click region a hitbox came from (refs
/// #573): the host matches it back to the inline-SVG node
/// (by content-hash `image` identity, the `ImageKey.src`
/// form) to paint the hover/pressed pixel outline.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionRef {
    pub image: String,
    pub region: ClickRegion,
}

/// A clickable region recorded while rendering a button
/// or an image click region (refs #573). `rect` is the
/// click zone in cells, `action` the handler name, e.g.
/// `"refresh"` or `"quit"`.
#[derive(Debug, Clone, PartialEq)]
pub struct Hitbox {
    pub rect: Rect,
    pub action: String,
    /// Set only for image click regions.
    pub region: Option<RegionRef>,
    /// Set only for a flowchart viewport (refs #774):
    /// `action` is empty, the host pans/wheels from this.
    pub flow: Option<crate::flowchart::FlowHit>,
    /// Set only for a wheel area (refs #774): mod actions
    /// dispatched on wheel up / down over `rect` (either
    /// may be absent). `action` is empty.
    pub wheel: Option<(Option<String>, Option<String>)>,
}

impl Hitbox {
    pub fn new(rect: Rect, action: String) -> Self {
        Hitbox { rect, action, region: None, flow: None, wheel: None }
    }
    pub fn flow(rect: Rect, flow: crate::flowchart::FlowHit) -> Self {
        Hitbox {
            rect,
            action: String::new(),
            region: None,
            flow: Some(flow),
            wheel: None,
        }
    }
    pub fn wheel(rect: Rect, up: Option<String>, down: Option<String>) -> Self {
        Hitbox {
            rect,
            action: String::new(),
            region: None,
            flow: None,
            wheel: Some((up, down)),
        }
    }
    pub fn contains(&self, x: u16, y: u16) -> bool {
        x >= self.rect.x
            && x < self.rect.x.saturating_add(self.rect.width)
            && y >= self.rect.y
            && y < self.rect.y.saturating_add(self.rect.height)
    }
}

/// Map a mouse click at (`x`, `y`) to a button action, if any.
/// Later hitboxes win, matching paint order. Flowchart
/// viewport / wheel hitboxes carry no action and never
/// shadow a button painted under them (refs #774).
pub fn action_at<'a>(hitboxes: &'a [Hitbox], x: u16, y: u16) -> Option<&'a str> {
    hitboxes
        .iter()
        .rev()
        .find(|h| h.contains(x, y) && !h.action.is_empty())
        .map(|h| h.action.as_str())
}

/// True when the topmost hitbox at (`x`, `y`) is an image
/// click region (refs #573): dragging off it cancels the
/// click, it never starts a text selection over the pixels.
pub fn region_at(hitboxes: &[Hitbox], x: u16, y: u16) -> bool {
    hitboxes.iter().rev().find(|h| h.contains(x, y) && !h.action.is_empty())
        .is_some_and(|h| h.region.is_some())
}

/// Flowchart viewport hitbox at (`x`, `y`), if any
/// (refs #774). Node click rects paint on top of it;
/// this finds the viewport under them either way.
pub fn flow_at<'a>(hitboxes: &'a [Hitbox], x: u16, y: u16) -> Option<&'a Hitbox> {
    hitboxes
        .iter()
        .rev()
        .find(|h| h.contains(x, y) && h.flow.is_some())
}

/// Wheel action at (`x`, `y`) for one notch: `down`
/// picks the down action, else up. Innermost wheel area
/// wins (later hitboxes paint on top). A flowchart
/// viewport is checked by the host before this, so
/// wheel over a graph pans even inside a wheel area.
pub fn wheel_at<'a>(hitboxes: &'a [Hitbox], x: u16, y: u16, down: bool) -> Option<&'a str> {
    hitboxes
        .iter()
        .rev()
        .filter(|h| h.contains(x, y))
        .find_map(|h| {
            let (up, down_action) = h.wheel.as_ref()?;
            if down {
                down_action.as_deref()
            } else {
                up.as_deref()
            }
        })
}

/// Parse a `#rgb` / `#rrggbb` / `#rrggbbaa` color (alpha ignored).
fn hex_color(s: &str) -> Option<Color> {
    hex_rgb(s).map(|(r, g, b)| Color::Rgb(r, g, b))
}

fn hex_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.strip_prefix('#')?;
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        3 => Some((
            ((v >> 8) & 0xf) as u8 * 17,
            ((v >> 4) & 0xf) as u8 * 17,
            (v & 0xf) as u8 * 17,
        )),
        6 | 8 => Some(((v >> 16) as u8, (v >> 8) as u8, v as u8)),
        _ => None,
    }
}

/// `fg` at opacity `o` over `bg`: bg + (fg - bg) * o.
fn blend(bg: (u8, u8, u8), fg: (u8, u8, u8), o: f32) -> Color {
    let m = |b: u8, f: u8| (f32::from(b) + (f32::from(f) - f32::from(b)) * o).round() as u8;
    Color::Rgb(m(bg.0, fg.0), m(bg.1, fg.1), m(bg.2, fg.2))
}

/// Cell style from a node's compat style fields (`#rrggbb` fg/bg,
/// bold/dim/italic/underline). Unparseable colors are ignored.
/// Cell style with effective (subtree-multiplied) opacity.
/// D2 blend: fg toward the node's bg, else toward the dark
/// backdrop; bg toward the backdrop. D1 fallback: no hex fg
/// to blend -> DIM. Approximated: light-theme backdrop and
/// named colors cannot blend exactly in cells.
fn node_style_opacity(node: &UiNode, effective: f32) -> Style {
    let o = effective.clamp(0.0, 1.0);
    let mut style = Style::default();
    let fg = node.fg.as_deref().and_then(hex_rgb);
    let bg = node.bg.as_deref().and_then(hex_rgb);
    if o < 1.0 {
        match fg {
            Some(f) => style = style.fg(blend(bg.unwrap_or((0, 0, 0)), f, o)),
            None => style = style.add_modifier(Modifier::DIM),
        }
        if let Some(b) = bg {
            style = style.bg(blend((0, 0, 0), b, o));
        }
    } else {
        if let Some((r, g, b)) = fg {
            style = style.fg(Color::Rgb(r, g, b));
        }
        if let Some((r, g, b)) = bg {
            style = style.bg(Color::Rgb(r, g, b));
        }
    }
    if node.bold {
        style = style.add_modifier(Modifier::BOLD);
    }
    if node.dim {
        style = style.add_modifier(Modifier::DIM);
    }
    if node.italic {
        style = style.add_modifier(Modifier::ITALIC);
    }
    if node.underline {
        style = style.add_modifier(Modifier::UNDERLINED);
    }
    style
}

/// Rasterize one captured `path` shape (#172) to braille dot
/// centers in Canvas coordinates (x right, y up, bounds
/// `[0, dot_w] x [0, dot_h]`).
///
/// The source viewport (`view_w`/`view_h`, percent 100x100 or
/// the px bounding box) maps into the dot box with ONE uniform
/// scale, contain + center (letterbox), overflow clipped.
/// Independent x/y stretch is never used: in a wide pane it made
/// normalized clock hands overshoot their aspect-corrected
/// circle (route A finding). Fill is scanline even-odd at dot
/// resolution; stroke samples each segment and stamps a disc
/// whose radius is the source width scaled by the same factor.
fn path_dots(shape: &CanvasShape, dot_w: f64, dot_h: f64) -> Vec<(f64, f64)> {
    use std::collections::BTreeSet;
    let pts: Vec<(f64, f64)> = shape
        .points
        .iter()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .map(|p| (p[0], p[1]))
        .collect();
    if pts.is_empty() || dot_w < 1.0 || dot_h < 1.0 {
        return Vec::new();
    }
    // Viewport: declared, else the points' bounding box.
    let (min_x, min_y) = pts.iter().fold((f64::MAX, f64::MAX), |(a, b), p| {
        (a.min(p.0), b.min(p.1))
    });
    let (max_x, max_y) = pts.iter().fold((f64::MIN, f64::MIN), |(a, b), p| {
        (a.max(p.0), b.max(p.1))
    });
    let view_w = shape.view_w.filter(|v| *v > 0.0).unwrap_or(max_x - min_x);
    let view_h = shape.view_h.filter(|v| *v > 0.0).unwrap_or(max_y - min_y);
    // Percent paths keep their 0..100 origin (margins matter);
    // px paths arrive bbox-normalized from the capture layer,
    // but a hand-written JSON path may not be, so only trust
    // the origin when a viewport was declared for percent-like
    // coords... simpler: declared viewport + points already
    // inside it means origin 0; otherwise shift by the bbox min.
    let (ox_src, oy_src) = if shape.view_w.is_some()
        && min_x >= 0.0 && min_y >= 0.0
        && max_x <= view_w.max(1.0) && max_y <= view_h.max(1.0)
    {
        (0.0, 0.0)
    } else {
        (min_x, min_y)
    };
    let scale = match (view_w > 0.0, view_h > 0.0) {
        (true, true) => (dot_w / view_w).min(dot_h / view_h),
        (true, false) => dot_w / view_w,
        (false, true) => dot_h / view_h,
        (false, false) => 1.0,
    };
    let off_x = (dot_w - view_w * scale) / 2.0;
    let off_y = (dot_h - view_h * scale) / 2.0;
    // Dot-space points, y down (screen convention).
    let dots: Vec<(f64, f64)> = pts
        .iter()
        .map(|p| (off_x + (p.0 - ox_src) * scale, off_y + (p.1 - oy_src) * scale))
        .collect();
    let grid_w = dot_w as i32;
    let grid_h = dot_h as i32;
    let mut set: BTreeSet<(i32, i32)> = BTreeSet::new();
    let put = |set: &mut BTreeSet<(i32, i32)>, x: i32, y: i32| {
        if (0..grid_w).contains(&x) && (0..grid_h).contains(&y) {
            set.insert((x, y));
        }
    };
    if shape.fill && dots.len() >= 3 {
        // Scanline even-odd fill at dot centers.
        for row in 0..grid_h {
            let yc = f64::from(row) + 0.5;
            let mut xs: Vec<f64> = Vec::new();
            for i in 0..dots.len() {
                let (x1, y1) = dots[i];
                let (x2, y2) = dots[(i + 1) % dots.len()];
                if (y1 <= yc && yc < y2) || (y2 <= yc && yc < y1) {
                    xs.push(x1 + (yc - y1) * (x2 - x1) / (y2 - y1));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.chunks_exact(2) {
                let from = (pair[0] - 0.5).ceil() as i32;
                let to = (pair[1] - 0.5).floor() as i32;
                for x in from.max(0)..=to.min(grid_w - 1) {
                    put(&mut set, x, row);
                }
            }
        }
    } else {
        // Stroke: sample segments, stamp a disc per sample.
        let width = shape.width.filter(|v| *v > 0.0).unwrap_or(1.0);
        let radius = (width * scale / 2.0).clamp(0.5, 24.0);
        let r = radius.ceil() as i32;
        let seg_count = if shape.closed && dots.len() > 2 {
            dots.len()
        } else {
            dots.len().saturating_sub(1)
        };
        if seg_count == 0 {
            put(&mut set, dots[0].0.floor() as i32, dots[0].1.floor() as i32);
        }
        for i in 0..seg_count {
            let (x1, y1) = dots[i];
            let (x2, y2) = dots[(i + 1) % dots.len()];
            let dist = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
            let steps = ((dist * 2.0).ceil() as usize).clamp(1, 8192);
            for step in 0..=steps {
                let t = step as f64 / steps as f64;
                let cx = x1 + (x2 - x1) * t;
                let cy = y1 + (y2 - y1) * t;
                for dy in -r..=r {
                    for dx in -r..=r {
                        if (f64::from(dx).powi(2) + f64::from(dy).powi(2)).sqrt() <= radius {
                            put(
                                &mut set,
                                cx.floor() as i32 + dx,
                                cy.floor() as i32 + dy,
                            );
                        }
                    }
                }
            }
        }
    }
    set.into_iter()
        .map(|(x, y)| (f64::from(x) + 0.5, dot_h - (f64::from(y) + 0.5)))
        .collect()
}

/// Paint a `canvas` node's shapes into `area` with Ratatui's
/// Canvas widget (Braille marker: 2x4 dots per cell).
///
/// Normalized mod coords (x right, y down, 0..=1) map onto dot
/// space: bounds are `[0, 2*width]` x `[0, 4*height]`, so one
/// bound unit is one braille dot. Braille dots are ~square (cell
/// ~1:2, dot = cell_w/2 by cell_h/4), so a circle whose radius
/// is a fraction of the smaller dot dimension renders round.
/// Captured `path` shapes (#172) rasterize via [`path_dots`]
/// with one uniform scale, contain + center (letterbox).
/// Out-of-range coords clamp to the edge (a line endpoint past
/// the edge would otherwise make Ratatui drop the whole line);
/// shapes missing coordinates or with an unknown type are
/// skipped. One fg per braille cell: last shape painted wins
/// a shared cell's color.

/// Terminal cell width of one char: CJK/fullwidth glyphs take
/// two cells, combining/zero-width marks and controls none.
/// Same ranges as the host pane input line (#108), so a mod
/// field scrolls/cursors exactly like the pane draft.
pub(crate) fn char_width(c: char) -> usize {
    let cp = c as u32;
    if cp < 0x20 || (0x7f..0xa0).contains(&cp) {
        return 0;
    }
    if matches!(
        cp,
        0x0300..=0x036f | 0x0483..=0x0489 | 0x0591..=0x05bd
            | 0x0610..=0x061a | 0x064b..=0x065f | 0x0670
            | 0x06d6..=0x06dc | 0x0e31 | 0x0e34..=0x0e3a
            | 0x0e47..=0x0e4e | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff
            | 0x200b..=0x200f | 0x20d0..=0x20f0 | 0xfe00..=0xfe0f
            | 0xfe20..=0xfe2f | 0xfeff
    ) {
        return 0;
    }
    if matches!(
        cp,
        0x1100..=0x115f | 0x2e80..=0x303e | 0x3041..=0x33ff
            | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xa000..=0xa4cf
            | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe10..=0xfe19
            | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0xffe0..=0xffe6
            | 0x1f300..=0x1f64f | 0x1f900..=0x1f9ff
            | 0x20000..=0x2fffd | 0x30000..=0x3fffd
    ) {
        return 2;
    }
    1
}

/// One mod `input` field (#413), one row: a 1-cell edge
/// (accent + bold focused, dim unfocused — colour carries
/// focus, no brackets, no extra row), then value or dim
/// placeholder. Focused shows a reversed cursor cell and
/// sets the real terminal cursor there (blinking); the
/// text window scrolls to keep the cursor visible, wide
/// chars included. Unfocused is dim with no cursor.
fn render_input(
    frame: &mut Frame,
    area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
) {
    let row = Rect { height: 1, ..area };
    if let Some(id) = node.input_id.as_deref().filter(|i| !i.is_empty()) {
        hitboxes.push(Hitbox::new(
            row,
            format!("{}{id}", crate::INPUT_FOCUS_ACTION_PREFIX),
        ));
    }
    let edge = if pane.ascii { "|" } else { "\u{258e}" };
    let edge_style = if node.focused {
        Style::default().fg(pane.accent).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(pane.unfocused).add_modifier(Modifier::DIM)
    };
    let mut spans = vec![Span::styled(edge, edge_style)];
    let avail = (area.width as usize).saturating_sub(1);
    if avail == 0 {
        frame.render_widget(Paragraph::new(TextLine::from(spans)), row);
        return;
    }
    let value = node.text.clone().unwrap_or_default();
    let dim = Style::default().add_modifier(Modifier::DIM);
    if value.is_empty() {
        let placeholder = node.placeholder.clone().unwrap_or_default();
        let mut used = 0usize;
        if node.focused {
            spans.push(Span::styled(" ", Style::default().add_modifier(Modifier::REVERSED)));
            used = 1;
            frame.set_cursor_position((area.x + 1, area.y));
        }
        let mut shown = String::new();
        for c in placeholder.chars() {
            let w = char_width(c);
            if used + w > avail {
                break;
            }
            used += w;
            shown.push(c);
        }
        if !shown.is_empty() {
            spans.push(Span::styled(shown, dim));
        }
        frame.render_widget(Paragraph::new(TextLine::from(spans)), row);
        return;
    }
    let chars: Vec<char> = value.chars().collect();
    let cursor = node.cursor.unwrap_or(chars.len()).min(chars.len());
    if !node.focused {
        let total: usize = chars.iter().map(|c| char_width(*c)).sum();
        let mut shown = String::new();
        let mut used = 0usize;
        for c in &chars {
            let w = char_width(*c);
            let reserve = usize::from(total > avail);
            if used + w + reserve > avail {
                break;
            }
            used += w;
            shown.push(*c);
        }
        if total > avail && avail > 0 {
            shown.push('\u{2026}');
        }
        spans.push(Span::styled(shown, dim));
        frame.render_widget(Paragraph::new(TextLine::from(spans)), row);
        return;
    }
    let mut start = cursor;
    let mut before_width = 0usize;
    while start > 0 {
        let w = char_width(chars[start - 1]);
        if before_width + w >= avail {
            break;
        }
        before_width += w;
        start -= 1;
    }
    let before: String = chars[start..cursor].iter().collect();
    if !before.is_empty() {
        spans.push(Span::raw(before));
    }
    let cursor_char = chars.get(cursor).copied().unwrap_or(' ');
    spans.push(Span::styled(
        cursor_char.to_string(),
        Style::default().add_modifier(Modifier::REVERSED),
    ));
    frame.set_cursor_position((area.x + 1 + before_width as u16, area.y));
    let mut used = before_width + char_width(cursor_char).max(1);
    let mut after = String::new();
    for c in &chars[(cursor + 1).min(chars.len())..] {
        let w = char_width(*c);
        if used + w > avail {
            break;
        }
        used += w;
        after.push(*c);
    }
    if !after.is_empty() {
        spans.push(Span::raw(after));
    }
    frame.render_widget(Paragraph::new(TextLine::from(spans)), row);
}

/// Multiline field (slice 2): fixed rows, soft wrap, scroll
/// follows cursor, edge column like `input`. Up/Down move by
/// logical line (JS); visual wrap rows are render-only.
fn render_textarea(
    frame: &mut Frame,
    area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    if let Some(id) = node.input_id.as_deref().filter(|i| !i.is_empty()) {
        hitboxes.push(Hitbox::new(
            area,
            format!("{}{id}", crate::INPUT_FOCUS_ACTION_PREFIX),
        ));
    }
    let edge = if pane.ascii { "|" } else { "\u{258e}" };
    let edge_style = if node.focused {
        Style::default().fg(pane.accent).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(pane.unfocused).add_modifier(Modifier::DIM)
    };
    let dim = Style::default().add_modifier(Modifier::DIM);
    let avail = (area.width as usize).saturating_sub(1).max(1);
    let value = node.text.clone().unwrap_or_default();
    let chars: Vec<char> = value.chars().collect();
    let cursor = node.cursor.unwrap_or(chars.len()).min(chars.len());
    let soft = node.soft_wrap.unwrap_or(true);
    // Visual rows: (text, cursor column in cells if on row).
    let mut rows: Vec<(String, Option<usize>)> = Vec::new();
    if value.is_empty() {
        rows.push((String::new(), Some(0)));
    } else {
        let mut idx = 0usize; // global char index
        for line in value.split('\n') {
            let line_chars: Vec<char> = line.chars().collect();
            let mut start = 0usize;
            loop {
                let mut used = 0usize;
                let mut end = start;
                while end < line_chars.len() {
                    let w = char_width(line_chars[end]);
                    if used + w > avail {
                        break;
                    }
                    used += w;
                    end += 1;
                }
                let seg: String = line_chars[start..end].iter().collect();
                let seg_start = idx + start;
                let seg_end = idx + end;
                let at_line_end = end == line_chars.len();
                let cur = if cursor >= seg_start
                    && (cursor < seg_end
                        || (cursor == seg_end && at_line_end))
                {
                    Some(
                        line_chars[start..cursor - idx]
                            .iter()
                            .map(|c| char_width(*c))
                            .sum(),
                    )
                } else {
                    None
                };
                rows.push((seg, cur));
                if at_line_end || !soft {
                    break;
                }
                start = end.max(start + 1);
            }
            idx += line_chars.len() + 1;
        }
    }
    let height = area.height as usize;
    let cursor_row = rows
        .iter()
        .position(|(_, c)| c.is_some())
        .unwrap_or(0);
    let offset = if node.focused && cursor_row >= height {
        cursor_row + 1 - height
    } else {
        0
    };
    for r in 0..height {
        let y = area.y + r as u16;
        let mut spans = vec![Span::styled(edge, edge_style)];
        if let Some((text, cur)) = rows.get(offset + r) {
            if value.is_empty() {
                let placeholder =
                    node.placeholder.clone().unwrap_or_default();
                if node.focused {
                    spans.push(Span::styled(
                        " ",
                        Style::default().add_modifier(Modifier::REVERSED),
                    ));
                    frame.set_cursor_position((area.x + 1, y));
                    let shown: String = placeholder
                        .chars()
                        .take(avail.saturating_sub(1))
                        .collect();
                    if !shown.is_empty() {
                        spans.push(Span::styled(shown, dim));
                    }
                } else {
                    let shown: String =
                        placeholder.chars().take(avail).collect();
                    if !shown.is_empty() {
                        spans.push(Span::styled(shown, dim));
                    }
                }
            } else if node.focused {
                if let Some(col) = cur {
                    let (before, rest) = split_cells(text, *col);
                    if !before.is_empty() {
                        spans.push(Span::raw(before));
                    }
                    let mut rest_chars = rest.chars();
                    let cursor_char = rest_chars.next().unwrap_or(' ');
                    spans.push(Span::styled(
                        cursor_char.to_string(),
                        Style::default().add_modifier(Modifier::REVERSED),
                    ));
                    frame.set_cursor_position((
                        area.x + 1 + (*col).min(avail - 1) as u16,
                        y,
                    ));
                    let after: String = rest_chars.collect();
                    if !after.is_empty() {
                        spans.push(Span::raw(after));
                    }
                } else {
                    spans.push(Span::raw(text.clone()));
                }
            } else {
                spans.push(Span::styled(text.clone(), dim));
            }
        }
        frame.render_widget(
            Paragraph::new(TextLine::from(spans)),
            Rect { height: 1, y, ..area },
        );
    }
}

/// Split `text` at cell column `col` (wide chars count 2).
fn split_cells(text: &str, col: usize) -> (String, String) {
    let mut used = 0usize;
    for (i, c) in text.char_indices() {
        if used >= col {
            return (text[..i].to_string(), text[i..].to_string());
        }
        used += char_width(c);
    }
    (text.to_string(), String::new())
}

fn render_canvas(frame: &mut Frame, area: Rect, node: &UiNode) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let dot_w = f64::from(area.width) * 2.0;
    let dot_h = f64::from(area.height) * 4.0;
    let clamp01 = |v: f64| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let mx = |x: f64| clamp01(x) * dot_w;
    // Canvas y grows up; mod y grows down.
    let my = |y: f64| (1.0 - clamp01(y)) * dot_h;
    let node_fg = node.fg.as_deref().and_then(hex_color);
    let color = |shape: &CanvasShape| {
        shape
            .fg
            .as_deref()
            .and_then(hex_color)
            .or(node_fg)
            .unwrap_or(Color::Reset)
    };
    // Points coords must outlive the paint closure: normalized
    // `points` shapes and rasterized `path` shapes alike.
    let points: Vec<Vec<(f64, f64)>> = node
        .shapes
        .iter()
        .map(|s| match s.kind.as_str() {
            "path" => path_dots(s, dot_w, dot_h),
            _ => s.points.iter().map(|p| (mx(p[0]), my(p[1]))).collect(),
        })
        .collect();
    let mut widget = Canvas::default()
        .marker(Marker::Braille)
        .x_bounds([0.0, dot_w])
        .y_bounds([0.0, dot_h])
        .paint(|ctx| {
            for (shape, pts) in node.shapes.iter().zip(points.iter()) {
                let c = color(shape);
                match shape.kind.as_str() {
                    "line" => {
                        if let (Some(x1), Some(y1), Some(x2), Some(y2)) =
                            (shape.x1, shape.y1, shape.x2, shape.y2)
                        {
                            ctx.draw(&Line {
                                x1: mx(x1), y1: my(y1),
                                x2: mx(x2), y2: my(y2),
                                color: c,
                            });
                        }
                    }
                    "circle" => {
                        if let (Some(cx), Some(cy), Some(r)) = (shape.cx, shape.cy, shape.r) {
                            ctx.draw(&Circle {
                                x: mx(cx),
                                y: my(cy),
                                radius: clamp01(r) * dot_w.min(dot_h),
                                color: c,
                            });
                        }
                    }
                    "rect" => {
                        if let (Some(x), Some(y), Some(w), Some(h)) =
                            (shape.x, shape.y, shape.w, shape.h)
                        {
                            let x = clamp01(x);
                            let y = clamp01(y);
                            // Clamp size to the remaining area so
                            // every edge endpoint stays in bounds.
                            let w = clamp01(w).min(1.0 - x);
                            let h = clamp01(h).min(1.0 - y);
                            ctx.draw(&Rectangle {
                                x: mx(x),
                                // Rectangle anchors at bottom-left.
                                y: my(y + h),
                                width: w * dot_w,
                                height: h * dot_h,
                                color: c,
                            });
                        }
                    }
                    "points" | "path" => {
                        if !pts.is_empty() {
                            ctx.draw(&Points { coords: pts, color: c });
                        }
                    }
                    _ => {} // unknown shape: degrade, not crash
                }
            }
        });
    if let Some(bg) = node.bg.as_deref().and_then(hex_color) {
        widget = widget.background_color(bg);
    }
    frame.render_widget(widget, area);
}

/// One state region collected during render; painted after
/// the tree. Priority ascending (active < hover < pressed,
/// refs #571), then depth ascending (innermost wins).
struct HoverPaint { rect: Rect, style: Style, depth: usize, priority: u8 }

fn captured_style(h: &crate::HoverStyle, opacity: f32) -> Style {
    let mut style = Style::default();
    {
        let o = (opacity * h.opacity.unwrap_or(1.0)).clamp(0.0, 1.0);
        let fg = h.fg.as_deref().and_then(hex_rgb);
        let bg = h.bg.as_deref().and_then(hex_rgb);
        if o < 1.0 {
            match fg {
                Some(f) => style = style.fg(blend(bg.unwrap_or((0,0,0)), f, o)),
                None => style = style.add_modifier(Modifier::DIM),
            }
            if let Some(b) = bg { style = style.bg(blend((0,0,0), b, o)); }
        } else {
            if let Some((r,g,b)) = fg { style = style.fg(Color::Rgb(r,g,b)); }
            if let Some((r,g,b)) = bg { style = style.bg(Color::Rgb(r,g,b)); }
        }
        if h.bold { style = style.add_modifier(Modifier::BOLD); }
        if h.dim { style = style.add_modifier(Modifier::DIM); }
        if h.italic { style = style.add_modifier(Modifier::ITALIC); }
        if h.underline { style = style.add_modifier(Modifier::UNDERLINED); }
    }
    style
}

fn hover_style(node: &UiNode, pane: &PaneStyle, opacity: f32) -> Option<Style> {
    if node.hover.is_none() && !node.cursor_pointer { return None; }
    let mut style = match &node.hover {
        Some(h) => captured_style(h, opacity),
        None => Style::default(),
    };
    if style.bg.is_none() && node.cursor_pointer {
        style = style.bg(pane.hover_bg);
    }
    Some(style)
}

/// Painted width of a button's `[ label ]` extent (refs
/// #571): state paint covers the label, not the whole
/// allocated row, so a Fill-weight button never becomes a
/// giant block. Click zone stays the whole row (#429).
fn button_paint_width(node: &UiNode, pane: &PaneStyle) -> u16 {
    // Plain word (#742) has no bracket cells.
    let mut w: u32 = if node.plain { 0 } else { 4 }; // "[ " + " ]"
    let mut first = true;
    let mut part = |pw: u32| {
        if !first { w += 1; }
        first = false;
        w += pw;
    };
    if node.children.is_empty()
        || node.text.as_deref().is_some_and(|t| !t.trim().is_empty())
    {
        part(node.text.as_deref().unwrap_or_default().trim().chars().count() as u32);
    }
    for c in &node.children {
        if c.is_image() {
            part(c.image_cells(pane.cell_px).0 as u32);
        } else {
            part(c.text.as_deref().unwrap_or_default().trim().chars().count() as u32);
        }
    }
    w.min(u16::MAX as u32) as u16
}

fn paint_hovers(frame: &mut Frame, mut paints: Vec<HoverPaint>) {
    paints.sort_by_key(|h| (h.priority, h.depth));
    let buf = frame.buffer_mut();
    let bounds = buf.area;
    for h in paints {
        let rect = h.rect.intersection(bounds);
        for y in rect.y..rect.y + rect.height {
            for x in rect.x..rect.x + rect.width {
                let cell = &mut buf[(x, y)];
                if cell.symbol().starts_with('\u{10eeee}') {
                    // Kitty placeholder: fg encodes the image id
                    // (refs #465); hover may tint bg only, never fg.
                    if let Some(bg) = h.style.bg {
                        cell.set_bg(bg);
                    }
                } else {
                    cell.set_style(h.style);
                }
            }
        }
    }
}

/// Host lookup: outer kitty image id for an svg/image node
/// (refs #465) or a `canvas` node allocated `cells` (refs
/// #513), or None for glyph/braille fallback. The host
/// rasterizes and uploads before draw; render only paints
/// placeholder cells (fg = id) inside the reserved rect.
/// `cap` is the button 1-row cap (image only); `cells` is
/// the allocated canvas rect (0,0 for image nodes); `path`
/// is the node's structural child-index path in its tree
/// (canvas rect identity across frames, refs #513 — a
/// skipped/zero-area sibling must not shift another
/// canvas's recorded rect).
pub type ImageLookup<'a> =
    &'a dyn Fn(&UiNode, Option<u16>, (u16, u16), &[usize]) -> Option<u32>;

pub fn render(frame: &mut Frame, area: Rect, node: &UiNode) {
    render_with_hitboxes(frame, area, node, &mut Vec::new());
}

/// Like [`render`], but records button hitboxes for click dispatch.
/// The caller should clear `hitboxes` before each frame.
pub fn render_with_hitboxes(frame: &mut Frame, area: Rect, node: &UiNode, hitboxes: &mut Vec<Hitbox>) {
    render_styled(frame, area, node, hitboxes, &PaneStyle::default());
}

/// Like [`render_with_hitboxes`], with host pane styling
/// (border line style + focused accent / unfocused dim).
/// Adjacent bordered panes with `gap: 0` share one border line
/// with tee junctions, Zellij-style; `gap > 0` keeps the
/// authored spacing and separate boxes.
pub fn render_styled(
    frame: &mut Frame,
    area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
) {
    render_styled_with_images(frame, area, node, hitboxes, pane, &|_, _, _, _| None);
}

/// [`render_styled`] with live mod images (refs #465).
#[allow(clippy::too_many_arguments)]
pub fn render_styled_with_images(
    frame: &mut Frame,
    area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
    images: ImageLookup,
) {
    // No host pan state (snapshot/demo/tests): flowcharts
    // follow their selection, as before refs #774.
    let mut flows = crate::flowchart::FlowViews::default();
    render_styled_with_images_flow(frame, area, node, hitboxes, pane, images, &mut flows);
}

/// [`render_styled_with_images`] with host-owned flowchart
/// pan state (refs #774): drag/wheel pins survive across
/// frames in `flows`, keyed by tree path.
#[allow(clippy::too_many_arguments)]
pub fn render_styled_with_images_flow(
    frame: &mut Frame,
    area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
    images: ImageLookup,
    flows: &mut crate::flowchart::FlowViews,
) {
    let mut paints = Vec::new();
    render_node(frame, area, node, hitboxes, pane, Flush::default(), area, Borders::NONE, 0, 1.0, &mut paints, images, &[], flows);
    merge_border_junctions(frame.buffer_mut(), area);
    paint_hovers(frame, paints);
}

/// Like [`render_styled`], but `inner` is the content area of an
/// already-drawn bordered frame at `frame_area`: bordered panes
/// flush to the frame edges share the frame's border lines
/// (junctions merged over the whole frame), so the mod panel
/// reads as one connected Zellij-style frame instead of boxes
/// nested inside a box. Caller: draw the frame block first,
/// pass its inner area (un-padded; host `padding > 0` wants the
/// plain [`render_styled`] instead, padding is deliberate air).
pub fn render_styled_in_frame(
    frame: &mut Frame,
    inner: Rect,
    frame_area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
) {
    render_styled_in_frame_edges(frame, inner, frame_area, node, hitboxes, pane, Borders::ALL);
}

/// [`render_styled_in_frame`] with live mod images (refs #465).
#[allow(clippy::too_many_arguments)]
pub fn render_styled_in_frame_with_images(
    frame: &mut Frame,
    inner: Rect,
    frame_area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
    frame_borders: Borders,
    images: ImageLookup,
) {
    let mut flows = crate::flowchart::FlowViews::default();
    render_styled_in_frame_with_images_flow(
        frame, inner, frame_area, node, hitboxes, pane, frame_borders, images, &mut flows,
    );
}

/// [`render_styled_in_frame_with_images`] with host-owned
/// flowchart pan state (refs #774).
#[allow(clippy::too_many_arguments)]
pub fn render_styled_in_frame_with_images_flow(
    frame: &mut Frame,
    inner: Rect,
    frame_area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
    frame_borders: Borders,
    images: ImageLookup,
    flows: &mut crate::flowchart::FlowViews,
) {
    let flush = Flush {
        top: frame_borders.contains(Borders::TOP),
        bottom: frame_borders.contains(Borders::BOTTOM),
        left: frame_borders.contains(Borders::LEFT),
        right: frame_borders.contains(Borders::RIGHT),
    };
    let outer_missing = (Borders::LEFT | Borders::RIGHT) - frame_borders;
    let mut paints = Vec::new();
    render_node(frame, inner, node, hitboxes, pane, flush, frame_area, outer_missing, 0, 1.0, &mut paints, images, &[], flows);
    merge_border_junctions(frame.buffer_mut(), frame_area);
    paint_hovers(frame, paints);
}

/// [`render_styled_in_frame`] for a frame that omits some
/// sides (#314 borderless outer edges): bordered mod panes
/// share only the frame sides that exist, and a mod pane
/// flush to a missing far-left/far-right frame side omits
/// that side too instead of redrawing the outer line.
#[allow(clippy::too_many_arguments)]
pub fn render_styled_in_frame_edges(
    frame: &mut Frame,
    inner: Rect,
    frame_area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
    frame_borders: Borders,
) {
    render_styled_in_frame_with_images(frame, inner, frame_area, node, hitboxes, pane, frame_borders, &|_, _, _, _| None);
}

/// Border sides for a bordered node at `rect`: all sides,
/// except a far-left/far-right side that is both missing
/// from the enclosing frame (`outer_missing`, #314) and
/// flush with the frame edge (`limit`).
fn node_borders(rect: Rect, limit: Rect, outer_missing: Borders) -> Borders {
    let mut borders = Borders::ALL;
    if outer_missing.contains(Borders::LEFT) && rect.x <= limit.x {
        borders -= Borders::LEFT;
    }
    if outer_missing.contains(Borders::RIGHT)
        && rect.x + rect.width >= limit.x + limit.width
    {
        borders -= Borders::RIGHT;
    }
    borders
}

/// `.rounded*` corner glyphs on an already-drawn bordered
/// rect: corners in the mask get ╭╮╰╯, corners out of it get
/// square ┌┐└┘ (so `.rounded_t()` / `.rounded_none()` visibly
/// square the rest even under a rounded host style). Only
/// light border families swap; heavy/double/none host styles
/// and borderless nodes keep their glyphs (A1).
fn apply_rounded(frame: &mut Frame, rect: Rect, borders: Borders, node: &UiNode, pane: &PaneStyle) {
    let Some(mask) = node.rounded_corners else { return };
    if pane.ascii || !matches!(pane.border, BorderStyle::Plain | BorderStyle::Rounded) {
        return;
    }
    if rect.width < 2 || rect.height < 2 {
        return;
    }
    let corners = [
        (1u8, Borders::TOP | Borders::LEFT, rect.x, rect.y, '╭', '┌'),
        (2, Borders::TOP | Borders::RIGHT, rect.x + rect.width - 1, rect.y, '╮', '┐'),
        (4, Borders::BOTTOM | Borders::LEFT, rect.x, rect.y + rect.height - 1, '╰', '└'),
        (8, Borders::BOTTOM | Borders::RIGHT, rect.x + rect.width - 1, rect.y + rect.height - 1, '╯', '┘'),
    ];
    let buf = frame.buffer_mut();
    for (bit, sides, x, y, round, square) in corners {
        if borders.contains(sides) {
            buf[(x, y)].set_symbol(if mask & bit != 0 { round } else { square }.encode_utf8(&mut [0u8; 4]));
        }
    }
}

/// Glyph fallback for an svg/image node inside its reserved
/// rect (refs #465): glyph at the top-left, reserved rows kept
/// blank so layout matches the live-pixel rendering. A missing
/// asset says so (`◆ chart.svg`) on the first row, extending
/// past the reserved cols when the filename needs the room —
/// never a silent blank. Returns the reserved rect.
/// Paint an svg/image node in its reserved rect: kitty
/// placeholder cells (fg = outer id, row/col diacritics) when
/// the host uploaded it, glyph fallback otherwise (refs #465).
/// Placeholder cells ride the ratatui diff, so scroll/overlay/
/// dock-close clip like text; the host deletes the upload when
/// the node leaves the tree. Returns the reserved rect.
/// Cell rect of one click region over an image's reserved
/// rect (refs #573). Inline SVG letterboxes its drawing
/// inside the allocated panel (host rasterize-fit), so the
/// normalized region maps over the letterboxed content —
/// computed from the authored px size + cell px, the same
/// math as the rasterizer — never over the margins. File
/// images stretch to the reserved rect, so content is the
/// reserved rect. Floor/ceil to whole cells, clamped to
/// the reserved rect; None when the region misses it.
pub fn click_region_rect(
    node: &UiNode,
    reserved: Rect,
    cell_px: (u16, u16),
    region: &ClickRegion,
) -> Option<Rect> {
    if !region.usable() || reserved.width == 0 || reserved.height == 0 {
        return None;
    }
    let (cw, ch) = (f32::from(cell_px.0.max(1)), f32::from(cell_px.1.max(1)));
    let alloc_w = f32::from(reserved.width) * cw;
    let alloc_h = f32::from(reserved.height) * ch;
    let (off_x, off_y, content_w, content_h) = if node.svg_text.is_some() {
        let iw = node.px_w.filter(|v| *v > 0).unwrap_or(alloc_w as u32) as f32;
        let ih = node.px_h.filter(|v| *v > 0).unwrap_or(alloc_h as u32) as f32;
        let scale = (alloc_w / iw).min(alloc_h / ih);
        let (w, h) = (iw * scale, ih * scale);
        ((alloc_w - w) / 2.0, (alloc_h - h) / 2.0, w, h)
    } else {
        (0.0, 0.0, alloc_w, alloc_h)
    };
    let x0 = f32::from(reserved.x) + (off_x + region.x.clamp(0.0, 1.0) * content_w) / cw;
    let y0 = f32::from(reserved.y) + (off_y + region.y.clamp(0.0, 1.0) * content_h) / ch;
    let x1 = f32::from(reserved.x)
        + (off_x + (region.x + region.w).clamp(0.0, 1.0) * content_w) / cw;
    let y1 = f32::from(reserved.y)
        + (off_y + (region.y + region.h).clamp(0.0, 1.0) * content_h) / ch;
    let left = (x0.floor() as i32).clamp(
        i32::from(reserved.x),
        i32::from(reserved.x + reserved.width),
    );
    let top = (y0.floor() as i32).clamp(
        i32::from(reserved.y),
        i32::from(reserved.y + reserved.height),
    );
    let right = (x1.ceil() as i32).clamp(left, i32::from(reserved.x + reserved.width));
    let bottom =
        (y1.ceil() as i32).clamp(top, i32::from(reserved.y + reserved.height));
    if right <= left || bottom <= top {
        return None;
    }
    Some(Rect {
        x: left as u16,
        y: top as u16,
        width: (right - left) as u16,
        height: (bottom - top) as u16,
    })
}

/// Record an image node's click hitboxes + state paint
/// (refs #573): whole-picture `on_click` first, then
/// regions in author order (later/topmost wins in
/// `action_at`). Hover/pressed/active paint follows #571;
/// over kitty pixels the cell paint only tints the
/// placeholder bg, so the host also outlines the region
/// in the inline-SVG raster itself.
#[allow(clippy::too_many_arguments)]
fn record_image_clicks(
    node: &UiNode,
    reserved: Rect,
    pane: &PaneStyle,
    depth: usize,
    hitboxes: &mut Vec<Hitbox>,
    paints: &mut Vec<HoverPaint>,
) {
    if reserved.width == 0 || reserved.height == 0 {
        return;
    }
    if let Some(action) = node.on_click.as_deref().filter(|a| !a.is_empty()) {
        hitboxes.push(Hitbox::new(reserved, action.to_string()));
    }
    if node.click_regions.is_empty() {
        return;
    }
    // Identity the host matches for the pixel outline:
    // inline content hash, else the asset path.
    let image = node
        .image_key(pane.cell_px)
        .map(|k| k.src)
        .unwrap_or_default();
    let inside = |c: Option<(u16, u16)>, r: Rect| {
        c.is_some_and(|(x, y)| {
            x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
        })
    };
    for region in &node.click_regions {
        let Some(rect) = click_region_rect(node, reserved, pane.cell_px, region)
        else {
            continue;
        };
        hitboxes.push(Hitbox {
            rect,
            action: region.action.clone(),
            region: Some(RegionRef {
                image: image.clone(),
                region: region.clone(),
            }),
            flow: None,
            wheel: None,
        });
        if region.active {
            paints.push(HoverPaint {
                rect,
                style: Style::default()
                    .bg(pane.active_bg)
                    .fg(pane.active_fg)
                    .add_modifier(Modifier::BOLD),
                depth,
                priority: 0,
            });
        }
        if inside(pane.pointer, rect) {
            paints.push(HoverPaint {
                rect,
                style: Style::default()
                    .bg(pane.hover_bg)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                depth,
                priority: 1,
            });
        }
        if inside(pane.pressed, rect) {
            paints.push(HoverPaint {
                rect,
                style: Style::default()
                    .add_modifier(Modifier::REVERSED | Modifier::BOLD),
                depth,
                priority: 2,
            });
        }
    }
}

fn paint_image(
    frame: &mut Frame,
    area: Rect,
    node: &UiNode,
    pane: &PaneStyle,
    style: Style,
    images: ImageLookup,
    max_rows: Option<u16>,
    path: &[usize],
) -> Rect {
    // Inline SVG (refs #567): allocated rect is the panel;
    // host records it and uploads at exactly these cells
    // next frame (canvas rule), never stretched/clipped.
    let alloc = if node.svg_text.is_some() {
        (area.width, area.height)
    } else {
        (0, 0)
    };
    if let Some(id) = images(node, max_rows, alloc, path) {
        let (cols, rows) = if node.svg_text.is_some() {
            (
                area.width.min(crate::MAX_PANEL_IMAGE_COLS),
                area.height.min(crate::MAX_PANEL_IMAGE_ROWS),
            )
        } else {
            node.image_cells_capped(pane.cell_px, max_rows)
        };
        let reserved = Rect {
            x: area.x,
            y: area.y,
            width: cols.min(area.width),
            height: rows.min(area.height),
        };
        if reserved.width == 0 || reserved.height == 0 {
            return reserved;
        }
        paint_placeholders(frame, reserved, id, style);
        return reserved;
    }
    paint_image_fallback(frame, area, node, pane, style, max_rows)
}

/// Paint kitty placeholder cells (fg = outer id, row/col
/// diacritics) over `reserved` (refs #465/#513).
fn paint_placeholders(frame: &mut Frame, reserved: Rect, id: u32, style: Style) {
    let fg = Color::Rgb((id >> 16) as u8, (id >> 8) as u8, id as u8);
    let buf = frame.buffer_mut();
    for row in 0..reserved.height {
        for col in 0..reserved.width {
            let cell = &mut buf[(reserved.x + col, reserved.y + row)];
            let mut sym = String::from("\u{10eeee}");
            sym.push(DIACRITICS[row as usize]);
            sym.push(DIACRITICS[col as usize]);
            cell.set_symbol(&sym);
            cell.set_fg(fg);
            if let Some(bg) = style.bg {
                cell.set_bg(bg);
            }
        }
    }
}

fn paint_image_fallback(
    frame: &mut Frame,
    area: Rect,
    node: &UiNode,
    pane: &PaneStyle,
    style: Style,
    max_rows: Option<u16>,
) -> Rect {
    let (cols, rows) = if node.svg_text.is_some() {
        (
            area.width.min(crate::MAX_PANEL_IMAGE_COLS),
            area.height.min(crate::MAX_PANEL_IMAGE_ROWS),
        )
    } else {
        node.image_cells_capped(pane.cell_px, max_rows)
    };
    let reserved = Rect {
        x: area.x,
        y: area.y,
        width: cols.min(area.width),
        height: rows.min(area.height),
    };
    if reserved.width == 0 || reserved.height == 0 {
        return reserved;
    }
    // Allocated rect already recorded by paint_image's
    // lookup before falling back here (refs #567).
    let buf = frame.buffer_mut();
    for y in reserved.y..reserved.y + reserved.height {
        for x in reserved.x..reserved.x + reserved.width {
            buf[(x, y)].set_symbol(" ").set_style(style);
        }
    }
    let glyph = node.image_glyph(pane.ascii);
    if node.svg_text.is_some() {
        // Honest fallback (refs #567): alt text, never blank.
        let alt = node.text.as_deref().filter(|t| !t.is_empty())
            .unwrap_or("inline svg (no graphics)");
        let label = format!("{glyph} {alt}");
        buf.set_stringn(area.x, area.y, &label, area.width as usize, style);
    } else if node.asset_missing {
        let name = node
            .src
            .as_deref()
            .and_then(|s| s.rsplit('/').next())
            .filter(|s| !s.is_empty())
            .unwrap_or("(no src)");
        let label = format!("{glyph} {name}");
        buf.set_stringn(area.x, area.y, &label, area.width as usize, style);
    } else {
        buf.set_stringn(
            reserved.x,
            reserved.y,
            glyph,
            reserved.width as usize,
            style,
        );
    }
    reserved
}

#[allow(clippy::too_many_arguments)]
fn render_node(
    frame: &mut Frame,
    area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
    flush: Flush,
    limit: Rect,
    outer_missing: Borders,
    depth: usize,
    opacity: f32,
    paints: &mut Vec<HoverPaint>,
    images: ImageLookup,
    path: &[usize],
    flows: &mut crate::flowchart::FlowViews,
) {
    let opacity = (opacity * node.opacity.unwrap_or(1.0)).clamp(0.0, 1.0);
    // Wheel area (refs #774): a node naming wheel_up /
    // wheel_down actions takes wheel notches over its
    // whole area (e.g. causal-graph's step list). Pushed
    // before children so an inner wheel area / flowchart
    // viewport wins; click dispatch skips it (no action).
    if area.width > 0
        && area.height > 0
        && (node.wheel_up.as_deref().is_some_and(|a| !a.is_empty())
            || node.wheel_down.as_deref().is_some_and(|a| !a.is_empty()))
    {
        hitboxes.push(Hitbox::wheel(
            area,
            node.wheel_up.clone().filter(|a| !a.is_empty()),
            node.wheel_down.clone().filter(|a| !a.is_empty()),
        ));
    }
    // Button state paint (refs #571): every clickable mod
    // button gets host hover/pressed by default, active is
    // mod-marked. Colour + modifier only, same cells, so
    // layout never shifts; disabled gets none of it.
    let is_button = node.kind == "button"
        && node.on_click.as_deref().is_some_and(|a| !a.is_empty());
    if is_button && !node.disabled && area.width > 0 && area.height > 0 {
        let rows = desired_height(node, area.width, depth, pane.cell_px)
            .min(area.height)
            .max(1);
        let hit = Rect { height: rows, ..area };
        let rect = Rect {
            width: button_paint_width(node, pane).min(area.width),
            ..hit
        };
        // Plain word (#742): hover/pressed only over the
        // label extent, never the whole allocated row.
        let hit = if node.plain { rect } else { hit };
        let inside = |c: Option<(u16, u16)>| {
            c.is_some_and(|(x, y)| {
                x >= hit.x && x < hit.x + hit.width
                    && y >= hit.y && y < hit.y + hit.height
            })
        };
        if node.active {
            let mut style = Style::default()
                .bg(pane.active_bg)
                .fg(pane.active_fg)
                .add_modifier(Modifier::BOLD);
            if opacity < 1.0 {
                style = style.add_modifier(Modifier::DIM);
            }
            paints.push(HoverPaint { rect, style, depth, priority: 0 });
        }
        if inside(pane.pointer) {
            // Authored .hover() wins; active keeps its bg and
            // gains underline; otherwise host hover default.
            let style = if let Some(h) = &node.hover {
                let mut st = captured_style(h, opacity);
                if st.bg.is_none() {
                    st = st.bg(pane.hover_bg);
                }
                st.add_modifier(Modifier::BOLD)
            } else if node.active {
                Style::default()
                    .bg(pane.active_bg)
                    .fg(pane.active_fg)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            } else {
                Style::default()
                    .bg(pane.hover_bg)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            };
            paints.push(HoverPaint { rect, style, depth, priority: 1 });
        }
        if inside(pane.pressed) {
            // Authored .active(|s|) pressed style wins; host
            // default is reversed video: unmistakable on any
            // theme, light or dark, ascii or unicode.
            let style = match &node.pressed_style {
                Some(h) => captured_style(h, opacity)
                    .add_modifier(Modifier::BOLD),
                None => Style::default()
                    .add_modifier(Modifier::REVERSED | Modifier::BOLD),
            };
            paints.push(HoverPaint { rect, style, depth, priority: 2 });
        }
    } else if let Some((px, py)) = pane.pointer {
        if px >= area.x && px < area.x + area.width
            && py >= area.y && py < area.y + area.height
        {
            if let Some(style) = hover_style(node, pane, opacity) {
                paints.push(HoverPaint { rect: area, style, depth, priority: 1 });
            }
        }
    }
    // Defence in depth (#82): trees are validated at entry,
    // but a programmatically built deep tree must not
    // stack-overflow render either.
    if depth > crate::MAX_TREE_DEPTH {
        frame.render_widget(
            Paragraph::new("<mod tree too deep>"),
            area,
        );
        return;
    }
    if area.width == 0 || area.height == 0 {
        return;
    }
    match node.kind.as_str() {
        "v_flex" => flex(frame, area, node, Direction::Vertical, hitboxes, pane, flush, limit, outer_missing, depth, opacity, paints, images, path, flows),
        "h_flex" => flex(frame, area, node, Direction::Horizontal, hitboxes, pane, flush, limit, outer_missing, depth, opacity, paints, images, path, flows),
        "div" => {
            let (inner, child_flush) = if node.title.is_some() || node.padding > 0 {
                let bordered = is_bordered(node, pane);
                let rect = if bordered { expand_flush(area, flush, limit) } else { area };
                let block = pane
                    .block_edges(node.title.as_deref().unwrap_or_default(), node.focused, node_borders(rect, limit, outer_missing))
                    .style(node_style_opacity(node, opacity));
                let inner = block.inner(rect);
                frame.render_widget(block, rect);
                if bordered {
                    apply_rounded(frame, rect, node_borders(rect, limit, outer_missing), node, pane);
                }
                // Tight: horizontal padding only, 0 vertical.
                // A mod's explicit padding and the host padding
                // combine as a minimum, not a sum.
                let pad = node.padding.max(pane.padding.min(2));
                let inner = inner.inner(Margin { horizontal: pad, vertical: 0 });
                // Children share this div's border lines where
                // they sit flush against them — except under a
                // title (the child's top border would overwrite
                // the title row) and across padding (deliberate
                // air breaks the connection).
                let child_flush = if bordered {
                    Flush {
                        top: node.title.is_none(),
                        bottom: true,
                        left: pad == 0,
                        right: pad == 0,
                    }
                } else {
                    Flush::default()
                };
                (inner, child_flush)
            } else {
                if node.bg.is_some() {
                    frame.render_widget(
                        Block::default().style(node_style_opacity(node, opacity)),
                        area,
                    );
                }
                (area, flush)
            };
            flex(frame, inner, node, Direction::Vertical, hitboxes, pane, child_flush, limit, outer_missing, depth, opacity, paints, images, path, flows);
        }
        "text" | "paragraph" => {
            frame.render_widget(
                Paragraph::new(node.text.clone().unwrap_or_default())
                    .style(node_style_opacity(node, opacity))
                    .wrap(Wrap { trim: false }),
                area,
            );
        }
        "svg" | "image" => {
            // Reserved rect + glyph fallback (refs #465); the
            // host paints real pixels over this rect when the
            // outer terminal supports kitty graphics.
            let reserved = paint_image(frame, area, node, pane, node_style_opacity(node, opacity), images, None, path);
            record_image_clicks(node, reserved, pane, depth, hitboxes, paints);
        }
        "button" => {
            // Plain (#742): accent at rest unless the mod set
            // its own fg; disabled stays dim (node_style).
            let mut style = node_style_opacity(node, opacity).add_modifier(Modifier::BOLD);
            if node.plain && node.fg.is_none() && !node.disabled {
                style = style.fg(pane.accent);
            }
            let rows = desired_height(node, area.width, depth, pane.cell_px)
                .min(area.height)
                .max(1);
            if let Some(action) = node.on_click.as_deref().filter(|a| !a.is_empty()) {
                // Whole button row(s) are the click zone, not
                // just the label cells (#429). Plain word
                // (#742): the word is the zone, so a click on
                // empty row space beside it does not fire.
                if area.width > 0 && area.height > 0 {
                    let width = if node.plain {
                        button_paint_width(node, pane).min(area.width)
                    } else {
                        area.width
                    };
                    hitboxes.push(Hitbox::new(
                        Rect {
                            x: area.x,
                            y: area.y,
                            width,
                            height: rows,
                        },
                        action.to_string(),
                    ));
                }
            }
            // Compose in child order: "[ <image cells> Label ]".
            // Text-only buttons render exactly as before.
            let mut x = area.x;
            let right = area.x + area.width;
            let put = |frame: &mut Frame, x: &mut u16, text: &str| {
                if *x < right {
                    let w = (right - *x) as usize;
                    let (next, _) = frame.buffer_mut().set_stringn(*x, area.y, text, w, style);
                    *x = next.min(right);
                }
            };
            if !node.plain {
                put(frame, &mut x, "[ ");
            }
            let mut first = true;
            let own = crate::text(node.text.clone().unwrap_or_default());
            let mut parts: Vec<&UiNode> = Vec::new();
            if node.children.is_empty()
                || node.text.as_deref().is_some_and(|t| !t.trim().is_empty())
            {
                parts.push(&own);
            }
            parts.extend(node.children.iter());
            for part in parts {
                if !first {
                    put(frame, &mut x, " ");
                }
                first = false;
                if part.is_image() {
                    let sub = Rect {
                        x,
                        y: area.y,
                        width: right.saturating_sub(x),
                        height: rows,
                    };
                    let reserved = paint_image(frame, sub, part, pane, style, images, Some(1), path);
                    record_image_clicks(part, reserved, pane, depth, hitboxes, paints);
                    x = x.saturating_add(reserved.width.max(1)).min(right);
                } else {
                    let t = part.text.clone().unwrap_or_default();
                    put(frame, &mut x, t.trim());
                }
            }
            if !node.plain {
                put(frame, &mut x, " ]");
            }
        }
        "list" => {
            let items: Vec<String> = if node.items.is_empty() {
                node.children
                    .iter()
                    .map(|c| c.text.clone().unwrap_or_default())
                    .collect()
            } else {
                node.items.clone()
            };
            let list = List::new(items).style(node_style_opacity(node, opacity));
            match &node.title {
                Some(t) => {
                    let rect = if is_bordered(node, pane) { expand_flush(area, flush, limit) } else { area };
                    let block = pane.block_edges(t, node.focused, node_borders(rect, limit, outer_missing));
                    let inner = pane.inner_area(&block, rect);
                    frame.render_widget(block, rect);
                    if is_bordered(node, pane) {
                        apply_rounded(frame, rect, node_borders(rect, limit, outer_missing), node, pane);
                    }
                    frame.render_widget(list, inner);
                }
                None => frame.render_widget(list, area),
            }
        }
        "table" => {
            if node.rows.is_empty() {
                return;
            }
            let widths: Vec<Constraint> = (0..node.rows[0].len())
                .map(|_| Constraint::Fill(1))
                .collect();
            let header = Row::new(node.rows[0].clone())
                .style(Style::default().add_modifier(Modifier::BOLD));
            let body: Vec<Row> = node.rows[1..].iter().map(|r| Row::new(r.clone())).collect();
            let table = Table::new(body, widths).header(header).style(node_style_opacity(node, opacity));
            match &node.title {
                Some(t) => {
                    let rect = if is_bordered(node, pane) { expand_flush(area, flush, limit) } else { area };
                    let block = pane.block_edges(t, node.focused, node_borders(rect, limit, outer_missing));
                    let inner = pane.inner_area(&block, rect);
                    frame.render_widget(block, rect);
                    if is_bordered(node, pane) {
                        apply_rounded(frame, rect, node_borders(rect, limit, outer_missing), node, pane);
                    }
                    frame.render_widget(table, inner);
                }
                None => frame.render_widget(table, area),
            }
        }
        "pty_pane" => {
            let term = node.terminal.clone().unwrap_or_else(|| "?".into());
            let title = node.title.clone().unwrap_or_else(|| {
                format!(" pty: {term}{} ", if node.focused { " [focused: type, Enter send, Esc unfocus]" } else { "" })
            });
            let rect = if is_bordered(node, pane) {
                expand_flush(area, flush, limit)
            } else {
                area
            };
            let block = pane.block_edges(&title, node.focused, node_borders(rect, limit, outer_missing));
            let inner = pane.inner_area(&block, rect);
            frame.render_widget(block, rect);
            if is_bordered(node, pane) {
                apply_rounded(frame, rect, node_borders(rect, limit, outer_missing), node, pane);
            }
            // Click target (#68): host focuses its terminal
            // pane when a mod pty_pane is clicked.
            hitboxes.push(Hitbox::new(rect, crate::PTY_PANE_ACTION.to_string()));
            if inner.width == 0 || inner.height == 0 {
                return;
            }
            if node.lines.is_empty() {
                frame.render_widget(
                    Paragraph::new("(no output yet)"),
                    inner,
                );
                return;
            }
            // Content-cropped view (#74): follow the tail,
            // unless the tail is blank screen around a centered
            // agent UI — then show the densest window. An
            // explicit scroll pins the window (crop/dedent only).
            let height = inner.height as usize;
            let end = node.lines.len().saturating_sub(node.scroll as usize);
            let upto = if node.scroll > 0 {
                &node.lines[end.saturating_sub(height)..end]
            } else {
                &node.lines[..end]
            };
            let visible: Vec<String> =
                crate::pane_window(upto, height, inner.width as usize)
                    .iter()
                    .map(|l| l.chars().take(inner.width as usize).collect())
                    .collect();
            frame.render_widget(Paragraph::new(visible.join("\n")).style(node_style_opacity(node, opacity)), inner);
        }
        "input" => render_input(frame, area, node, hitboxes, pane),
        "textarea" => render_textarea(frame, area, node, hitboxes, pane),
        "flowchart" => {
            // Declarative nodes/edges painted as cells
            // (refs #690): no graphics protocol, click
            // rects per node, viewport follows selection.
            // Optional title = bordered pane, like canvas.
            let inner = match &node.title {
                Some(t) => {
                    let rect = if is_bordered(node, pane) { expand_flush(area, flush, limit) } else { area };
                    let block = pane.block_edges(t, node.focused, node_borders(rect, limit, outer_missing));
                    let inner = pane.inner_area(&block, rect);
                    frame.render_widget(block, rect);
                    if is_bordered(node, pane) {
                        apply_rounded(frame, rect, node_borders(rect, limit, outer_missing), node, pane);
                    }
                    inner
                }
                None => area,
            };
            crate::flowchart::render_flowchart(frame, inner, node, hitboxes, pane, path, flows);
        }
        "canvas" => {
            // Shape list (see CanvasShape): captured
            // PathBuilder paths (#172) and the canvas() builder
            // (#173). Kitty pixels when the host uploaded this
            // exact rect (refs #513), braille otherwise — same
            // allocated cells either way, no layout jump.
            // Optional title = bordered pane.
            let inner = match &node.title {
                Some(t) => {
                    let rect = if is_bordered(node, pane) { expand_flush(area, flush, limit) } else { area };
                    let block = pane.block_edges(t, node.focused, node_borders(rect, limit, outer_missing));
                    let inner = pane.inner_area(&block, rect);
                    frame.render_widget(block, rect);
                    if is_bordered(node, pane) {
                        apply_rounded(frame, rect, node_borders(rect, limit, outer_missing), node, pane);
                    }
                    inner
                }
                None => area,
            };
            match images(node, None, (inner.width, inner.height), path) {
                Some(id) if inner.width > 0 && inner.height > 0 => {
                    paint_placeholders(
                        frame,
                        inner,
                        id,
                        node_style_opacity(node, opacity),
                    );
                }
                _ => render_canvas(frame, inner, node),
            }
        }
        other => {
            frame.render_widget(
                Paragraph::new(format!("<unsupported mod node: {other}>")),
                area,
            );
        }
    }
}

/// Wrapped line count for `text` at `width` cells (chars, not
/// bytes; wide glyphs approximate to 1 — sizing only).
fn wrapped_lines(text: &str, width: u16) -> u16 {
    let w = (width.max(1)) as usize;
    text.split('\n')
        .map(|line| {
            let n = line.chars().count();
            ((n + w - 1) / w).max(1)
        })
        .sum::<usize>()
        .min(u16::MAX as usize) as u16
}

/// Intrinsic height a node wants at `width`: leaves ask for
/// their content (a 1-line text asks 1 row, not an equal share
/// of the pane), containers sum/max their children. Flex
/// allocation starts here so example mods look like their
/// description instead of equal blank bands with the actual
/// table/clock/theme rows squeezed out.
fn desired_height(node: &UiNode, width: u16, depth: usize, cell_px: (u16, u16)) -> u16 {
    if depth > crate::MAX_TREE_DEPTH {
        return 1;
    }
    let border = if node.title.is_some() || node.padding > 0 { 2 } else { 0 };
    match node.kind.as_str() {
        "text" | "paragraph" => wrapped_lines(node.text.as_deref().unwrap_or_default(), width),
        "input" => 1,
        // svg/image reserve their capped rows in live and
        // fallback rendering alike (refs #465).
        "svg" | "image" => node.image_cells(cell_px).1,
        // Button is one row; image child capped to 1 row.
        "button" => 1,
        "textarea" => node.input_rows.unwrap_or(4).clamp(1, 20),
        "list" => {
            let n = if node.items.is_empty() { node.children.len() } else { node.items.len() };
            (n as u16).saturating_add(if node.title.is_some() { 2 } else { 0 }).max(1)
        }
        "table" => (node.rows.len() as u16)
            .saturating_add(if node.title.is_some() { 2 } else { 0 })
            .max(1),
        "pty_pane" => 6,
        "flowchart" => crate::flowchart::desired_height(node, width),
        "canvas" => {
            let rows = if node.height > 0 { node.height } else { DEFAULT_CANVAS_HEIGHT };
            rows.saturating_add(if node.title.is_some() { 2 } else { 0 })
        }
        "h_flex" => {
            // Each child gets roughly its weight share of width.
            let total_w: u32 = node.children.iter().map(|c| c.weight.max(1) as u32).sum::<u32>().max(1);
            node.children
                .iter()
                .map(|c| {
                    let cw = ((width as u32 * c.weight.max(1) as u32) / total_w).max(4) as u16;
                    desired_height(c, cw, depth + 1, cell_px)
                })
                .max()
                .unwrap_or(1)
        }
        // div / v_flex / unknown containers stack children.
        _ => {
            if node.children.is_empty() {
                return node
                    .text
                    .as_deref()
                    .map(|t| wrapped_lines(t, width))
                    .unwrap_or(1)
                    .saturating_add(border);
            }
            let inner_w = width.saturating_sub(border + node.padding.saturating_mul(2)).max(1);
            let sum: u32 = node
                .children
                .iter()
                .map(|c| desired_height(c, inner_w, depth + 1, cell_px) as u32)
                .sum();
            let gaps = node.gap as u32 * node.children.len().saturating_sub(1) as u32;
            (sum + gaps).min(u16::MAX as u32) as u16 + border
        }
    }
    .max(1)
}

/// Vertical flex sizes: start from intrinsic heights, give
/// leftover rows to children the author weighted (`weight > 1`
/// = "this grows"), shrink proportionally on overflow. With
/// no weighted child the leftover stays blank at the bottom
/// instead of inflating every 1-line row into a blank band.
fn vertical_sizes(node: &UiNode, area: Rect, gap: u16, cell_px: (u16, u16)) -> Vec<u16> {
    let n = node.children.len();
    let gaps = gap.saturating_mul(n.saturating_sub(1) as u16);
    let avail = area.height.saturating_sub(gaps);
    let mut sizes: Vec<u16> = node
        .children
        .iter()
        .map(|c| desired_height(c, area.width, 0, cell_px).min(avail.max(1)))
        .collect();
    let total: u32 = sizes.iter().map(|s| *s as u32).sum();
    if total < avail as u32 {
        let extra = avail as u32 - total;
        // Grow: author-weighted children, plus bordered panes
        // (a titled box should fill its slot, not end early).
        let grow: Vec<usize> = (0..n)
            .filter(|&i| {
                let c = &node.children[i];
                c.weight > 1
                    || ((c.title.is_some() || c.padding > 0)
                        && matches!(c.kind.as_str(), "div" | "list" | "table" | "pty_pane"))
            })
            .collect();
        let grow_w: u32 = grow.iter().map(|&i| node.children[i].weight.max(1) as u32).sum();
        if grow_w > 0 {
            let mut given = 0u32;
            for (k, &i) in grow.iter().enumerate() {
                let share = if k + 1 == grow.len() {
                    extra - given
                } else {
                    extra * node.children[i].weight as u32 / grow_w
                };
                given += share;
                sizes[i] = sizes[i].saturating_add(share as u16);
            }
        }
    } else if total > avail as u32 && avail > 0 {
        // Overflow: shrink proportionally to intrinsic size,
        // every child keeps at least 1 row while rows allow.
        let mut shrunk: Vec<u16> = sizes
            .iter()
            .map(|s| ((*s as u32 * avail as u32) / total).max(1) as u16)
            .collect();
        let mut sum: u32 = shrunk.iter().map(|s| *s as u32).sum();
        // Trim/give back rounding drift on the largest child.
        while sum > avail as u32 {
            let Some(i) = (0..n).filter(|&i| shrunk[i] > 0).max_by_key(|&i| shrunk[i]) else { break };
            shrunk[i] -= 1;
            sum -= 1;
        }
        while sum < avail as u32 {
            let i = (0..n).max_by_key(|&i| sizes[i]).unwrap_or(0);
            shrunk[i] += 1;
            sum += 1;
        }
        sizes = shrunk;
    }
    sizes
}

#[allow(clippy::too_many_arguments)]
fn flex(
    frame: &mut Frame,
    area: Rect,
    node: &UiNode,
    dir: Direction,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
    flush: Flush,
    limit: Rect,
    outer_missing: Borders,
    depth: usize,
    opacity: f32,
    paints: &mut Vec<HoverPaint>,
    images: ImageLookup,
    path: &[usize],
    flows: &mut crate::flowchart::FlowViews,
) {
    if node.children.is_empty() {
        if let Some(t) = &node.text {
            frame.render_widget(
                Paragraph::new(t.clone())
                    .style(node_style_opacity(node, opacity))
                    .wrap(Wrap { trim: false }),
                area,
            );
        }
        return;
    }
    // Authored gap shrinks when it would eat the pane
    // (16 theme rows + gap 1 in 17 rows must fit, not panic).
    let mut gap_eff = if node.children.len() > 1 {
        let span = match dir {
            Direction::Vertical => area.height,
            Direction::Horizontal => area.width,
        };
        node.gap.min(span / (2 * (node.children.len() - 1) as u16).max(1))
    } else {
        node.gap
    };
    // Dense mods: authored gap is air, content wins — drop
    // the gap entirely when content + gaps overflow the pane.
    if dir == Direction::Vertical && gap_eff > 0 {
        let want: u32 = node
            .children
            .iter()
            .map(|c| desired_height(c, area.width, 0, pane.cell_px) as u32)
            .sum::<u32>()
            + gap_eff as u32 * (node.children.len() - 1) as u32;
        if want > area.height as u32 {
            gap_eff = 0;
        }
    }
    let chunks: Vec<Rect> = if dir == Direction::Vertical {
        let sizes = vertical_sizes(node, area, gap_eff, pane.cell_px);
        let mut y = area.y;
        sizes
            .iter()
            .map(|h| {
                let r = Rect { x: area.x, y, width: area.width, height: *h };
                y = y.saturating_add(*h).saturating_add(gap_eff);
                r
            })
            .collect()
    } else {
        // Weight 0 = intrinsic width (refs #567): a button
        // row at a large pane must not stretch each button
        // across the pane; leftover goes to Fill siblings
        // (spacer). Default weight >= 1 keeps Fill shares.
        // Plain word (#742) is intrinsic at default weight
        // too — a word never stretches — and a weight-0
        // text separator (" · ") is intrinsic, so
        // `dm · pair · details` stays one compact line.
        // weight > 1 still grows a plain word if asked.
        let constraints: Vec<Constraint> = node
            .children
            .iter()
            .map(|c| {
                if c.kind == "button" && (c.weight == 0 || (c.plain && c.weight <= 1)) {
                    Constraint::Length(
                        (c.button_label().chars().count() as u16)
                            .saturating_add(if c.plain { 0 } else { 4 }),
                    )
                } else if c.weight == 0 && (c.kind == "text" || c.kind == "paragraph") {
                    Constraint::Length(
                        c.text.as_deref().unwrap_or_default().chars().count() as u16,
                    )
                } else {
                    Constraint::Fill(c.weight.max(1))
                }
            })
            .collect();
        Layout::default()
            .direction(dir)
            .constraints(constraints)
            .spacing(gap_eff)
            .split(area)
            .to_vec()
    };
    let last = node.children.len() - 1;
    for (i, (child, chunk)) in node.children.iter().zip(chunks.iter()).enumerate() {
        let mut chunk = *chunk;
        // Connected frames: with no gap, a bordered pane grows
        // one cell over its bordered neighbour's border, so the
        // two panes share that line (junctions merged after the
        // frame) instead of stacking two border rows/columns.
        // `gap > 0` is authored spacing: separate boxes, as before.
        if gap_eff == 0
            && i > 0
            && is_bordered(child, pane)
            && is_bordered(&node.children[i - 1], pane)
        {
            match dir {
                Direction::Vertical if chunk.y > limit.y => {
                    chunk.y -= 1;
                    chunk.height += 1;
                }
                Direction::Horizontal if chunk.x > limit.x => {
                    chunk.x -= 1;
                    chunk.width += 1;
                }
                _ => {}
            }
        }
        // Flush sides pass through along the cross axis; along
        // the flex axis only the first/last child touches the
        // enclosing border.
        let child_flush = match dir {
            Direction::Vertical => Flush {
                top: flush.top && i == 0,
                bottom: flush.bottom && i == last,
                left: flush.left,
                right: flush.right,
            },
            Direction::Horizontal => Flush {
                top: flush.top,
                bottom: flush.bottom,
                left: flush.left && i == 0,
                right: flush.right && i == last,
            },
        };
        // Defensive clamp: a chunk must never escape its flex
        // area (overflow used to panic the host buffer).
        if chunk.x >= area.x + area.width || chunk.y >= area.y + area.height {
            continue;
        }
        chunk.width = chunk.width.min(area.x + area.width - chunk.x);
        chunk.height = chunk.height.min(area.y + area.height - chunk.y);
        let mut child_path = path.to_vec();
        child_path.push(i);
        render_node(frame, chunk, child, hitboxes, pane, child_flush, limit, outer_missing, depth + 1, opacity, paints, images, &child_path, flows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{button, canvas, div, h_flex, image, image_svg, input, list, pty_pane, svg, table, text, v_flex, CanvasShape};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn renders_tree_to_cells() {
        let tree = v_flex(vec![
            text("hello rtui"),
            button("Refresh"),
            list(vec!["t1 working".into()]),
            table(vec![
                vec!["id".into(), "status".into()],
                vec!["t1".into(), "working".into()],
            ]),
        ]);
        let mut term = Terminal::new(TestBackend::new(40, 16)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let buf = format!("{:?}", term.backend().buffer());
        assert!(buf.contains("hello rtui"), "{buf}");
        assert!(buf.contains("Refresh"), "{buf}");
    }

    #[test]
    fn records_button_hitboxes_and_maps_clicks() {
        let tree = v_flex(vec![
            text("hi"),
            button("Refresh (r)").on_click("refresh"),
            button("Quit (Ctrl+B q)").on_click("quit"),
            button("No action"),
        ]);
        let mut term = Terminal::new(TestBackend::new(40, 12)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| render_with_hitboxes(f, f.area(), &tree, &mut hitboxes))
            .unwrap();
        // Only buttons with an on_click action get a hitbox.
        assert_eq!(hitboxes.len(), 2, "{hitboxes:?}");
        assert_eq!(hitboxes[0].action, "refresh");
        assert_eq!(hitboxes[1].action, "quit");
        for h in &hitboxes {
            assert_eq!(h.rect.height, 1);
            // Clicking the label maps to its action...
            assert_eq!(action_at(&hitboxes, h.rect.x, h.rect.y), Some(h.action.as_str()));
            assert_eq!(
                action_at(&hitboxes, h.rect.x + h.rect.width - 1, h.rect.y),
                Some(h.action.as_str())
            );
            // ...but clicking right of the label does not.
            // (Rows are intrinsic-height now: the row below a
            // button is the next button, not blank band.)
            assert_eq!(action_at(&hitboxes, h.rect.x + h.rect.width, h.rect.y), None);
        }
        assert_eq!(hitboxes[1].rect.y, hitboxes[0].rect.y + 1, "compact rows");
        assert_eq!(action_at(&hitboxes, 0, 0), None);
        assert_eq!(action_at(&[], 0, 0), None);
    }

    #[test]
    fn rounded_corners_and_opacity_approximations() {
        // Plain host style: .rounded_t() rounds top corners
        // only, bottom stays square; rounded_none squares all
        // even under rounded host.
        let mut card = div(vec![text("card")]).title("t");
        card.rounded_corners = Some(3);
        let pane = PaneStyle { border: BorderStyle::Plain, ..Default::default() };
        let mut term = Terminal::new(TestBackend::new(20, 5)).unwrap();
        let mut hb = Vec::new();
        term.draw(|f| render_styled(f, f.area(), &card, &mut hb, &pane)).unwrap();
        let buf = buffer_text(&term);
        assert!(buf.starts_with('╭'), "{buf}");
        assert!(buf.lines().next().unwrap().ends_with('╮'), "{buf}");
        assert!(buf.contains('└') && buf.contains('┘'), "{buf}");

        let mut square = div(vec![text("card")]).title("t");
        square.rounded_corners = Some(0);
        let mut term = Terminal::new(TestBackend::new(20, 5)).unwrap();
        term.draw(|f| render(f, f.area(), &square)).unwrap();
        let buf = buffer_text(&term);
        assert!(buf.starts_with('┌') && buf.contains('┘'), "{buf}");
        assert!(!buf.contains('╭'), "{buf}");

        // Opacity: white fg at 0.5 over black bg blends;
        // subtree multiplies (0.5 * 0.5 = 0.25 -> gray 64);
        // unknown fg falls back to DIM.
        let mut faded = text("faded");
        faded.fg = Some("#ffffff".into());
        faded.bg = Some("#000000".into());
        faded.opacity = Some(0.5);
        let mut parent = div(vec![faded]);
        parent.opacity = Some(0.5);
        let mut term = Terminal::new(TestBackend::new(20, 3)).unwrap();
        term.draw(|f| render(f, f.area(), &parent)).unwrap();
        let cell = &term.backend().buffer()[(0, 0)];
        assert_eq!(cell.fg, Color::Rgb(64, 64, 64), "0.25 blend");
        let mut plain = text("plain");
        plain.opacity = Some(0.5);
        let mut term = Terminal::new(TestBackend::new(20, 3)).unwrap();
        term.draw(|f| render(f, f.area(), &plain)).unwrap();
        assert!(term.backend().buffer()[(0, 0)]
            .modifier.contains(Modifier::DIM), "dim fallback");
    }

    #[test]
    fn hover_and_cursor_pointer_paint_pointer_over() {
        // Outer hover bg red, inner button hover bg green +
        // bold fg; cursor_pointer-only row gets host hover_bg.
        let mut btn = button("Go");
        btn.hover = Some(crate::HoverStyle {
            bg: Some("#00ff00".into()),
            fg: Some("#0000ff".into()),
            bold: true,
            ..Default::default()
        });
        let mut cur = text("cur");
        cur.cursor_pointer = true;
        let mut tree = v_flex(vec![btn, cur, text("plain")]);
        tree.hover = Some(crate::HoverStyle {
            bg: Some("#ff0000".into()),
            ..Default::default()
        });
        let draw = |pointer| {
            let pane = PaneStyle { pointer, ..Default::default() };
            let mut term = Terminal::new(TestBackend::new(20, 4)).unwrap();
            let mut hb = Vec::new();
            term.draw(|f| render_styled(f, f.area(), &tree, &mut hb, &pane)).unwrap();
            term
        };
        // No pointer: resting, no hover paint.
        let term = draw(None);
        assert_ne!(term.backend().buffer()[(0, 0)].bg, Color::Rgb(0, 255, 0));
        // Pointer over button: innermost (green/blue/bold) wins
        // over outer red; other rows unpainted... outer covers
        // whole area, so plain row is red, cursor row green?
        // cursor row is inside outer too: depth wins there.
        let term = draw(Some((1, 0)));
        let cell = &term.backend().buffer()[(1, 0)];
        assert_eq!(cell.bg, Color::Rgb(0, 255, 0), "inner hover bg");
        assert_eq!(cell.fg, Color::Rgb(0, 0, 255), "inner hover fg");
        assert!(cell.modifier.contains(Modifier::BOLD));
        // Pointer over cursor_pointer row: host hover_bg.
        let term = draw(Some((0, 1)));
        assert_eq!(term.backend().buffer()[(0, 1)].bg,
            Color::Rgb(0x26, 0x32, 0x4d), "cursor affordance");
        // Pointer over plain row: outer hover only.
        let term = draw(Some((0, 2)));
        assert_eq!(term.backend().buffer()[(0, 2)].bg, Color::Rgb(255, 0, 0));
    }

    #[test]
    fn button_hover_pressed_active_host_default() {
        // Refs #571: clickable buttons need no opt-in.
        let go = button("Go").on_click("go");
        let mut on = button("On").on_click("on");
        on.active = true;
        let mut off = button("Off").on_click("off");
        off.disabled = true;
        off.active = true;
        let tree = v_flex(vec![go, on, off]);
        let draw = |pointer, pressed| {
            let pane = PaneStyle { pointer, pressed, ..Default::default() };
            let mut term = Terminal::new(TestBackend::new(20, 4)).unwrap();
            let mut hb = Vec::new();
            term.draw(|f| render_styled(f, f.area(), &tree, &mut hb, &pane)).unwrap();
            term
        };
        // Rest: active painted, plain + disabled not; label
        // extent only (cell past "[ On ]" stays unpainted).
        let term = draw(None, None);
        let buf = term.backend().buffer();
        assert_eq!(buf[(1, 1)].bg, Color::Rgb(0x2e, 0x6f, 0xd8), "active bg");
        assert_eq!(buf[(1, 1)].fg, Color::Rgb(255, 255, 255), "active fg");
        assert_ne!(buf[(10, 1)].bg, Color::Rgb(0x2e, 0x6f, 0xd8),
            "paint is label extent, not whole row");
        assert_ne!(buf[(1, 0)].bg, Color::Rgb(0x26, 0x32, 0x4d), "rest plain");
        assert_ne!(buf[(1, 2)].bg, Color::Rgb(0x2e, 0x6f, 0xd8),
            "disabled active not painted");
        // Hover plain button: host hover_bg + underline.
        let term = draw(Some((15, 0)), None);
        let cell = &term.backend().buffer()[(1, 0)];
        assert_eq!(cell.bg, Color::Rgb(0x26, 0x32, 0x4d), "hover bg");
        assert!(cell.modifier.contains(Modifier::UNDERLINED), "hover underline");
        // Hover active: keeps active bg, gains underline.
        let term = draw(Some((1, 1)), None);
        let cell = &term.backend().buffer()[(1, 1)];
        assert_eq!(cell.bg, Color::Rgb(0x2e, 0x6f, 0xd8), "hover active bg");
        assert!(cell.modifier.contains(Modifier::UNDERLINED));
        // Hover disabled: nothing.
        let term = draw(Some((1, 2)), None);
        let cell = &term.backend().buffer()[(1, 2)];
        assert_ne!(cell.bg, Color::Rgb(0x26, 0x32, 0x4d), "disabled hover");
        assert!(!cell.modifier.contains(Modifier::UNDERLINED));
        // Pressed wins over hover/active: reversed.
        let term = draw(Some((1, 1)), Some((1, 1)));
        let cell = &term.backend().buffer()[(1, 1)];
        assert!(cell.modifier.contains(Modifier::REVERSED), "pressed reversed");
        // Pressed disabled: nothing.
        let term = draw(None, Some((1, 2)));
        assert!(!term.backend().buffer()[(1, 2)]
            .modifier.contains(Modifier::REVERSED), "disabled pressed");
        // No layout shift: same text in every state.
        assert_eq!(buffer_text(&draw(None, None)),
            buffer_text(&draw(Some((1, 0)), Some((1, 0)))));
    }

    #[test]
    fn plain_button_bracket_free_word_line() {
        // Refs #742: plain = clickable word, no [ ] chrome,
        // accent at rest, intrinsic width in h_flex so
        // `dm · pair · details` is one compact line at
        // 60/80/100; normal button keeps [ label ].
        let word = |label: &str| button(label).on_click(label).plain(true);
        let sep = || {
            let mut s = text(" \u{b7} ");
            s.weight = 0;
            s
        };
        let tree = v_flex(vec![
            h_flex(vec![
                word("dm"), sep(), word("pair"), sep(), word("details"),
            ]),
            button("Go").on_click("go"),
        ]);
        for w in [60u16, 80, 100] {
            let mut term = Terminal::new(TestBackend::new(w, 4)).unwrap();
            let mut hb = Vec::new();
            term.draw(|f| render_with_hitboxes(f, f.area(), &tree, &mut hb))
                .unwrap();
            let buf = buffer_text(&term);
            let first = buf.lines().next().unwrap_or_default();
            assert!(first.starts_with("dm \u{b7} pair \u{b7} details"), "w={w}: {first:?}");
            assert!(!first.contains('['), "w={w} no brackets: {first:?}");
            assert!(buf.contains("[ Go ]"), "normal button unchanged: {buf}");
            // Accent at rest on the word, bold.
            let cell = &term.backend().buffer()[(0, 0)];
            assert_eq!(cell.fg, Color::Cyan, "plain accent");
            assert!(cell.modifier.contains(Modifier::BOLD));
            // Click each word dispatches its action; the
            // separator and empty space beside a word miss.
            assert_eq!(action_at(&hb, 0, 0), Some("dm"));
            assert_eq!(action_at(&hb, 5, 0), Some("pair"));
            assert_eq!(action_at(&hb, 12, 0), Some("details"));
            assert_eq!(action_at(&hb, 3, 0), None, "separator misses");
            assert_eq!(action_at(&hb, 40, 0), None, "empty row misses");
        }
        // Hover paints label extent only; pointer beside the
        // word does not hover it.
        let draw = |pointer| {
            let pane = PaneStyle { pointer, ..Default::default() };
            let mut term = Terminal::new(TestBackend::new(60, 4)).unwrap();
            let mut hb = Vec::new();
            term.draw(|f| render_styled(f, f.area(), &tree, &mut hb, &pane))
                .unwrap();
            term
        };
        let term = draw(Some((0, 0)));
        let cell = &term.backend().buffer()[(0, 0)];
        assert_eq!(cell.bg, Color::Rgb(0x26, 0x32, 0x4d), "plain hover bg");
        assert!(cell.modifier.contains(Modifier::UNDERLINED));
        assert_ne!(term.backend().buffer()[(2, 0)].bg,
            Color::Rgb(0x26, 0x32, 0x4d), "hover is label extent");
        let term = draw(Some((40, 0)));
        assert_ne!(term.backend().buffer()[(0, 0)].bg,
            Color::Rgb(0x26, 0x32, 0x4d), "beside word: no hover");
        // Mod fg wins over host accent; disabled plain is dim.
        let mut own = button("own").on_click("own").plain(true);
        own.fg = Some("#ff0000".into());
        let mut off = button("off").on_click("off").plain(true);
        off.disabled = true;
        off.dim = true;
        let tree = v_flex(vec![own, off]);
        let mut term = Terminal::new(TestBackend::new(20, 3)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        assert_eq!(term.backend().buffer()[(0, 0)].fg,
            Color::Rgb(255, 0, 0), "mod fg wins");
        assert_ne!(term.backend().buffer()[(0, 1)].fg, Color::Cyan,
            "disabled plain not accent");
    }

    #[test]
    fn image_click_regions_letterbox_hit_and_paint() {
        // Refs #573: inline SVG 100x100 in a 40x10-cell
        // panel (cell 10x20 => 400x200px) letterboxes to
        // 200x200px centered: content cols 10..30. A region
        // over the left half hits cols 10..20, never the
        // letterbox margin; overlap = last region wins.
        let mut img = image_svg("<svg/>", "flow");
        img.px_w = Some(100);
        img.px_h = Some(100);
        img.weight = 9; // panel grows to the allocated rect
        img.click_regions = vec![
            crate::ClickRegion {
                id: "a".into(),
                action: "pick:a".into(),
                x: 0.0, y: 0.0, w: 0.5, h: 1.0, active: true,
            },
            crate::ClickRegion::new("pick:b", 0.25, 0.0, 0.5, 1.0),
        ];
        let tree = v_flex(vec![img]);
        let draw = |w: u16, h: u16, pointer, pressed| {
            let pane = PaneStyle { pointer, pressed, ..Default::default() };
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            let mut hb = Vec::new();
            term.draw(|f| render_styled(f, f.area(), &tree, &mut hb, &pane))
                .unwrap();
            (term, hb)
        };
        let (_, hb) = draw(40, 10, None, None);
        assert_eq!(action_at(&hb, 5, 5), None, "letterbox margin misses");
        assert_eq!(action_at(&hb, 12, 5), Some("pick:a"));
        assert_eq!(action_at(&hb, 17, 5), Some("pick:b"), "last wins overlap");
        assert_eq!(action_at(&hb, 22, 5), Some("pick:b"));
        assert_eq!(action_at(&hb, 35, 5), None, "right margin misses");
        assert!(hb.iter().all(|h| h.region.is_some()), "region identity kept");
        // Active region paints at rest; hover + pressed too.
        let (term, _) = draw(40, 10, None, None);
        assert_eq!(term.backend().buffer()[(12, 5)].bg,
            Color::Rgb(0x2e, 0x6f, 0xd8), "active region bg");
        let (term, _) = draw(40, 10, Some((22, 5)), None);
        assert_eq!(term.backend().buffer()[(22, 5)].bg,
            Color::Rgb(0x26, 0x32, 0x4d), "hover region bg");
        let (term, _) = draw(40, 10, None, Some((22, 5)));
        assert!(term.backend().buffer()[(22, 5)]
            .modifier.contains(Modifier::REVERSED), "pressed region");
        // Resize: same normalized regions remap to the new
        // letterbox (80x10 cells => content cols 30..50).
        let (_, hb) = draw(80, 10, None, None);
        assert_eq!(action_at(&hb, 12, 5), None, "resized margin");
        assert_eq!(action_at(&hb, 32, 5), Some("pick:a"), "resized hit");
    }

    fn buffer_text(term: &Terminal<TestBackend>) -> String {
        let buf = term.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn intrinsic_heights_keep_content_visible() {
        // Regression: equal Fill shares gave every 1-line row a
        // blank band and squeezed tables/clocks out of example
        // mods. Leaves now ask for their content height.
        let tree = v_flex(vec![
            text("clock"),
            div(vec![text("21:52:25")]).title(" local time "),
            text("uptime 0m"),
            table(vec![
                vec!["agent".into(), "status".into()],
                vec!["t1".into(), "working".into()],
                vec!["t2".into(), "blocked".into()],
            ]),
            button("Refresh"),
        ])
        .gap(1);
        let mut term = Terminal::new(TestBackend::new(40, 14)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let buf = buffer_text(&term);
        for want in ["clock", "21:52:25", "uptime", "t1", "working", "t2", "blocked", "Refresh"] {
            assert!(buf.contains(want), "missing {want}:\n{buf}");
        }
    }

    #[test]
    fn border_style_parsing() {
        assert_eq!(BorderStyle::default(), BorderStyle::Rounded);
        for (input, want) in [
            ("rounded", BorderStyle::Rounded),
            (" Plain ", BorderStyle::Plain),
            ("square", BorderStyle::Plain),
            ("heavy", BorderStyle::Heavy),
            ("thick", BorderStyle::Heavy),
            ("double", BorderStyle::Double),
            ("none", BorderStyle::None),
            ("off", BorderStyle::None),
        ] {
            assert_eq!(BorderStyle::parse(input).unwrap(), want, "{input}");
            assert_eq!(BorderStyle::parse(want.name()).unwrap(), want);
        }
        assert!(BorderStyle::parse("wavy").is_err());
        assert!(BorderStyle::parse("").is_err());
    }


    #[test]
    fn input_field_edge_cursor_placeholder_hitbox() {
        // #413: focused = accent edge + reversed cursor;
        // unfocused = dim placeholder, no cursor cell.
        // Click hitbox carries the focus id.
        let pane = PaneStyle::default();
        let mut node = input("input-1", "hi");
        node.placeholder = Some("filter".into());
        node.cursor = Some(1);
        node.focused = true;
        let mut hitboxes = Vec::new();
        let mut term = Terminal::new(TestBackend::new(20, 3)).unwrap();
        term.draw(|f| render_styled(f, f.area(), &node, &mut hitboxes, &pane))
            .unwrap();
        let buf = buffer_text(&term);
        assert!(buf.contains("\u{258e}hi"), "{buf}");
        assert_eq!(hitboxes.len(), 1);
        assert_eq!(hitboxes[0].action, "__rtui_input_focus:input-1");
        let edge = &term.backend().buffer()[(0, 0)];
        assert_eq!(edge.fg, Color::Cyan);
        assert!(edge.modifier.contains(Modifier::BOLD));
        let cur = &term.backend().buffer()[(2, 0)];
        assert!(cur.modifier.contains(Modifier::REVERSED), "{cur:?}");
        let mut node = input("input-2", "");
        node.placeholder = Some("filter".into());
        let mut term = Terminal::new(TestBackend::new(20, 3)).unwrap();
        term.draw(|f| render_styled(f, f.area(), &node, &mut Vec::new(), &pane))
            .unwrap();
        let buf = buffer_text(&term);
        assert!(buf.contains("\u{258e}filter"), "{buf}");
        assert!(!term.backend().buffer()[(1, 0)]
            .modifier.contains(Modifier::REVERSED));
        let mut node = input("input-3", "\u{4e2d}".repeat(30));
        node.cursor = Some(30);
        node.focused = true;
        let mut term = Terminal::new(TestBackend::new(20, 3)).unwrap();
        term.draw(|f| render_styled(f, f.area(), &node, &mut Vec::new(), &pane))
            .unwrap();
        let buf = buffer_text(&term);
        assert!(buf.lines().next().unwrap().chars().count() <= 20, "{buf}");
    }

    #[test]
    fn textarea_rows_wrap_scroll_cursor() {
        // Slice 2: fixed rows, soft wrap, scroll follows
        // cursor to last line, edge per row, hitbox whole.
        let pane = PaneStyle::default();
        let mut node = input("input-9", "one\ntwo three four\nlast");
        node.kind = "textarea".into();
        node.input_rows = Some(2);
        node.cursor = Some(19);
        node.focused = true;
        let mut hitboxes = Vec::new();
        let mut term = Terminal::new(TestBackend::new(12, 2)).unwrap();
        term.draw(|f| render_styled(f, f.area(), &node, &mut hitboxes, &pane))
            .unwrap();
        let buf = buffer_text(&term);
        assert!(buf.contains("last"), "scroll to cursor: {buf}");
        assert!(!buf.contains("one"), "head scrolled off: {buf}");
        assert_eq!(hitboxes.len(), 1);
        assert_eq!(hitboxes[0].rect.height, 2);
        // Unfocused: head shown, dim, no cursor.
        node.focused = false;
        let mut term = Terminal::new(TestBackend::new(12, 2)).unwrap();
        term.draw(|f| render_styled(f, f.area(), &node, &mut Vec::new(), &pane))
            .unwrap();
        let buf = buffer_text(&term);
        assert!(buf.contains("one"), "{buf}");
    }

    #[test]
    fn border_symbols_title_and_focus() {
        // Zellij-style: title embedded in the top border,
        // focused border accent+bold, unfocused dim.
        for (style, corners) in [
            (BorderStyle::Rounded, "╭╮╰╯"),
            (BorderStyle::Plain, "┌┐└┘"),
            (BorderStyle::Heavy, "┏┓┗┛"),
            (BorderStyle::Double, "╔╗╚╝"),
        ] {
            let pane = PaneStyle { border: style, ..Default::default() };
            let mut node = pty_pane("t1", vec!["hello".into()]);
            node.focused = true;
            let mut term = Terminal::new(TestBackend::new(40, 5)).unwrap();
            term.draw(|f| render_styled(f, f.area(), &node, &mut Vec::new(), &pane))
                .unwrap();
            let buf = buffer_text(&term);
            for c in corners.chars() {
                assert!(buf.contains(c), "{style:?} missing {c}: {buf}");
            }
            assert!(buf.lines().next().unwrap().contains("pty: t1"), "{buf}");
            let cell = &term.backend().buffer()[(0, 0)];
            assert_eq!(cell.fg, Color::Cyan, "{style:?} focused accent");
            assert!(cell.modifier.contains(Modifier::BOLD), "{style:?}");
            // Unfocused: dim, not accent/bold.
            node.focused = false;
            let mut term = Terminal::new(TestBackend::new(40, 5)).unwrap();
            term.draw(|f| render_styled(f, f.area(), &node, &mut Vec::new(), &pane))
                .unwrap();
            let cell = &term.backend().buffer()[(0, 0)];
            assert_eq!(cell.fg, Color::DarkGray, "{style:?} unfocused");
            assert!(cell.modifier.contains(Modifier::DIM), "{style:?}");
            assert!(!cell.modifier.contains(Modifier::BOLD), "{style:?}");
        }
        // Borderless: no box glyphs, title + content still show.
        let pane = PaneStyle { border: BorderStyle::None, ..Default::default() };
        let node = pty_pane("t1", vec!["hello".into()]);
        let mut term = Terminal::new(TestBackend::new(40, 5)).unwrap();
        term.draw(|f| render_styled(f, f.area(), &node, &mut Vec::new(), &pane))
            .unwrap();
        let buf = buffer_text(&term);
        assert!(!buf.contains('╭') && !buf.contains('│'), "{buf}");
        assert!(buf.contains("pty: t1") && buf.contains("hello"), "{buf}");
    }

    #[test]
    fn padding_is_horizontal_only_and_tight_by_default() {
        assert_eq!(PaneStyle::default().padding, 0);
        let node = pty_pane("t1", vec!["hello".into()]);
        // Default: content flush against the border, first
        // inner row (0 vertical padding, 0 outer margin).
        let mut term = Terminal::new(TestBackend::new(20, 4)).unwrap();
        term.draw(|f| render(f, f.area(), &node)).unwrap();
        let buf = buffer_text(&term);
        assert!(buf.lines().nth(1).unwrap().starts_with("│hello"), "{buf}");
        // padding=2: 2 cells in horizontally, still row 1.
        let pane = PaneStyle { padding: 2, ..Default::default() };
        let mut term = Terminal::new(TestBackend::new(20, 4)).unwrap();
        term.draw(|f| render_styled(f, f.area(), &node, &mut Vec::new(), &pane))
            .unwrap();
        let buf = buffer_text(&term);
        assert!(buf.lines().nth(1).unwrap().starts_with("│  hello"), "{buf}");
        // inner_area: width shrinks by border+2*padding only.
        let block = pane.block("t", false);
        let inner = pane.inner_area(&block, Rect::new(0, 0, 20, 4));
        assert_eq!((inner.x, inner.y, inner.width, inner.height), (3, 1, 14, 2));
    }

    #[test]
    fn pty_pane_shows_tail_and_clips() {
        let lines: Vec<String> = (1..=10)
            .map(|i| format!("line{i} {}", "x".repeat(50)))
            .collect();
        let mut node = pty_pane("t1", lines);
        let mut term = Terminal::new(TestBackend::new(30, 6)).unwrap();
        term.draw(|f| render(f, f.area(), &node)).unwrap();
        let buf = buffer_text(&term);
        assert!(buf.contains("pty: t1"), "{buf}");
        // Inner height 4: tail lines 7..=10, earlier lines clipped.
        assert!(buf.contains("line10"), "{buf}");
        assert!(buf.contains("line7"), "{buf}");
        assert!(!buf.contains("line6"), "{buf}");
        // Long lines are clipped to the pane, not wrapped.
        assert!(!buf.contains(&"x".repeat(29)), "{buf}");

        // Scrolling up shows older lines instead of the tail.
        node.scroll = 4;
        let mut term = Terminal::new(TestBackend::new(30, 6)).unwrap();
        term.draw(|f| render(f, f.area(), &node)).unwrap();
        let buf = buffer_text(&term);
        assert!(buf.contains("line6"), "{buf}");
        assert!(!buf.contains("line10"), "{buf}");

        // Empty output is a placeholder, focused title is marked.
        let mut node = pty_pane("t2", Vec::new());
        node.focused = true;
        let mut term = Terminal::new(TestBackend::new(60, 4)).unwrap();
        term.draw(|f| render(f, f.area(), &node)).unwrap();
        let buf = buffer_text(&term);
        assert!(buf.contains("no output yet"), "{buf}");
        assert!(buf.contains("focused"), "{buf}");
    }

    fn titled(title: &str, body: &str) -> UiNode {
        div(vec![text(body)]).title(title)
    }

    #[test]
    fn stacked_panes_share_border_with_tee_junctions() {
        // Zellij-style connected frame: two panes stacked with
        // gap 0 share ONE border row, tees at both ends, rounded
        // outer corners — no ╰╯/╭╮ double row.
        let tree = v_flex(vec![titled("top", "aaa"), titled("bottom", "bbb")]);
        let mut term = Terminal::new(TestBackend::new(20, 8)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let buf = buffer_text(&term);
        let lines: Vec<&str> = buf.lines().collect();
        assert!(lines[0].starts_with("╭ top "), "{buf}");
        assert!(lines[0].ends_with('╮'), "{buf}");
        let shared: Vec<&&str> = lines.iter().filter(|l| l.contains("bottom")).collect();
        assert_eq!(shared.len(), 1, "{buf}");
        assert!(shared[0].starts_with("├ bottom "), "{buf}");
        assert!(shared[0].ends_with('┤'), "{buf}");
        assert!(!buf.contains('╰') || lines[7].starts_with('╰'), "{buf}");
        assert_eq!(lines.iter().filter(|l| l.starts_with('╰')).count(), 1, "{buf}");
        assert!(lines[7].ends_with('╯'), "{buf}");
        assert!(buf.contains("aaa") && buf.contains("bbb"), "{buf}");
    }

    #[test]
    fn side_by_side_panes_share_border_with_tee_junctions() {
        let tree = h_flex(vec![titled("left", "aaa"), titled("right", "bbb")]);
        let mut term = Terminal::new(TestBackend::new(30, 5)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let buf = buffer_text(&term);
        let lines: Vec<&str> = buf.lines().collect();
        assert!(lines[0].contains('┬'), "top tee: {buf}");
        assert!(lines[4].contains('┴'), "bottom tee: {buf}");
        // One shared vertical line, not ││.
        assert!(!buf.contains("││"), "{buf}");
        assert!(buf.contains("aaa") && buf.contains("bbb"), "{buf}");
    }

    #[test]
    fn gap_keeps_separate_boxes_and_none_has_no_junctions() {
        // gap > 0 is authored spacing: boxes stay separate.
        let tree = v_flex(vec![titled("top", "aaa"), titled("bottom", "bbb")]).gap(1);
        let mut term = Terminal::new(TestBackend::new(20, 9)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let buf = buffer_text(&term);
        assert!(buf.contains('╰') && buf.contains('╭'), "{buf}");
        assert!(!buf.contains('├') && !buf.contains('┤'), "{buf}");
        // border_style none: no box glyphs at all, titles remain.
        let pane = PaneStyle { border: BorderStyle::None, ..Default::default() };
        let tree = v_flex(vec![titled("top", "aaa"), titled("bottom", "bbb")]);
        let mut term = Terminal::new(TestBackend::new(20, 8)).unwrap();
        term.draw(|f| render_styled(f, f.area(), &tree, &mut Vec::new(), &pane)).unwrap();
        let buf = buffer_text(&term);
        assert!(!buf.chars().any(|c| "╭╮╰╯│─├┤┬┴┼".contains(c)), "{buf}");
        assert!(buf.contains("top") && buf.contains("bottom"), "{buf}");
    }

    #[test]
    fn junction_families_follow_border_style() {
        for (style, tee_l, tee_r, corner) in [
            (BorderStyle::Plain, '├', '┤', '┌'),
            (BorderStyle::Heavy, '┣', '┫', '┏'),
            (BorderStyle::Double, '╠', '╣', '╔'),
        ] {
            let pane = PaneStyle { border: style, ..Default::default() };
            let tree = v_flex(vec![titled("top", "aaa"), titled("bottom", "bbb")]);
            let mut term = Terminal::new(TestBackend::new(20, 8)).unwrap();
            term.draw(|f| render_styled(f, f.area(), &tree, &mut Vec::new(), &pane)).unwrap();
            let buf = buffer_text(&term);
            assert!(buf.contains(tee_l) && buf.contains(tee_r), "{style:?}: {buf}");
            assert!(buf.lines().next().unwrap().starts_with(corner), "{style:?}: {buf}");
        }
    }

    #[test]
    fn panes_flush_to_frame_share_frame_borders() {
        // Host frame + inner panes: inner pane borders coincide
        // with the frame's left/right/bottom lines (├ ┤ ┴),
        // instead of nesting a second box inside the first.
        let pane = PaneStyle::default();
        let tree = v_flex(vec![
            text("header"),
            titled("inner", "body"),
        ]);
        let mut term = Terminal::new(TestBackend::new(24, 8)).unwrap();
        term.draw(|f| {
            let area = f.area();
            let block = pane.block("frame", true);
            let inner = block.inner(area);
            f.render_widget(block, area);
            render_styled_in_frame(f, inner, area, &tree, &mut Vec::new(), &pane);
        })
        .unwrap();
        let buf = buffer_text(&term);
        let lines: Vec<&str> = buf.lines().collect();
        assert!(lines[0].starts_with("╭ frame "), "{buf}");
        assert!(lines.iter().any(|l| l.starts_with("├ inner ") && l.ends_with('┤')), "{buf}");
        assert!(lines[7].starts_with('╰') && lines[7].ends_with('╯'), "{buf}");
        assert!(!buf.contains("││"), "no double verticals: {buf}");
        assert!(buf.contains("header") && buf.contains("body"), "{buf}");
    }

    #[test]
    fn borderless_outer_frame_edges_not_redrawn_by_inner_panes() {
        // #314: frame omits far-left/far-right sides; inner
        // bordered panes flush to those edges omit them too,
        // while top/bottom lines and titles stay.
        let pane = PaneStyle::default();
        let borders = Borders::ALL - Borders::LEFT - Borders::RIGHT;
        let tree = v_flex(vec![text("header"), titled("inner", "body")]);
        let mut term = Terminal::new(TestBackend::new(24, 8)).unwrap();
        term.draw(|f| {
            let area = f.area();
            let block = pane.block_edges("frame", true, borders);
            let inner = block.inner(area);
            f.render_widget(block, area);
            render_styled_in_frame_edges(
                f, inner, area, &tree, &mut Vec::new(), &pane, borders,
            );
        })
        .unwrap();
        let buf = buffer_text(&term);
        for line in buf.lines() {
            let first = line.chars().next().unwrap();
            let last = line.chars().last().unwrap();
            assert!(!"│╭╰├".contains(first), "left edge: {line}\n{buf}");
            assert!(!"│╮╯┤".contains(last), "right edge: {line}\n{buf}");
        }
        assert!(buf.contains("frame") && buf.contains("inner"), "{buf}");
        assert!(buf.contains("header") && buf.contains("body"), "{buf}");
        assert!(buf.lines().next().unwrap().contains('─'), "{buf}");
    }

    #[test]
    fn merge_junctions_leaves_parallel_lines_alone() {
        let mut buffer = ratatui::buffer::Buffer::with_lines([
            "││  ──",
            "││     ",
            "       ",
            "╭─╮    ",
            "│ │    ",
        ]);
        let area = buffer.area;
        merge_border_junctions(&mut buffer, area);
        let text: Vec<String> = (0..5)
            .map(|y| (0..7).map(|x| buffer[(x, y)].symbol()).collect())
            .collect();
        assert_eq!(text[0].trim_end(), "││  ──", "parallel lines untouched");
        assert_eq!(text[3], "╭─╮    ", "rounded corners kept");
    }

    fn braille_cells(term: &Terminal<TestBackend>) -> Vec<(u16, u16)> {
        let buf = term.backend().buffer();
        let mut out = Vec::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                let sym = buf[(x, y)].symbol();
                if sym.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)) {
                    out.push((x, y));
                }
            }
        }
        out
    }

    #[test]
    fn canvas_renders_braille_shapes_with_color() {
        let tree = canvas(vec![
            CanvasShape::circle(0.5, 0.5, 0.45).fg("#39ff14"),
            CanvasShape::line(0.5, 0.5, 0.5, 0.1).fg("#ff0000"),
            CanvasShape::rect(0.05, 0.05, 0.9, 0.9).fg("#00d4ff"),
            CanvasShape::points(vec![[0.5, 0.5]]).fg("#ffc440"),
        ]);
        let mut term = Terminal::new(TestBackend::new(30, 15)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        assert!(!braille_cells(&term).is_empty(), "braille drawn:\n{}", buffer_text(&term));
        let buf = term.backend().buffer();
        let fgs: Vec<Color> = (0..buf.area.height)
            .flat_map(|y| (0..buf.area.width).map(move |x| buf[(x, y)].fg))
            .collect();
        assert!(fgs.contains(&Color::Rgb(255, 0, 0)), "red hand color present");
        assert!(fgs.contains(&Color::Rgb(0x39, 0xff, 0x14)), "green circle color present");
    }


    #[test]
    fn canvas_kitty_placeholder_when_host_uploaded_else_braille() {
        // #513: host lookup hit for the allocated rect paints
        // kitty placeholders over exactly those cells; a miss
        // (no kitty / rect changed) keeps the braille canvas.
        let tree = v_flex(vec![
            canvas(vec![CanvasShape::circle(0.5, 0.5, 0.45).fg("#39ff14")]).height(5),
            text("after"),
        ]);
        let mut term = Terminal::new(TestBackend::new(20, 8)).unwrap();
        let lookup = |node: &UiNode, _: Option<u16>, cells: (u16, u16), path: &[usize]| {
            assert_eq!(path, &[0], "structural canvas path");
            assert_eq!(node.kind, "canvas");
            assert_eq!(cells, (20, 5), "allocated canvas rect");
            Some(0x112233u32)
        };
        term.draw(|f| {
            let area = f.area();
            render_styled_with_images(f, area, &tree, &mut Vec::new(), &PaneStyle::default(), &lookup);
        }).unwrap();
        let buf = term.backend().buffer();
        assert!(buf[(0, 0)].symbol().starts_with('\u{10eeee}'));
        assert_eq!(buf[(0, 0)].fg, Color::Rgb(0x11, 0x22, 0x33));
        assert!(buf[(19, 4)].symbol().starts_with('\u{10eeee}'), "full rect");
        assert!(braille_cells(&term).is_empty(), "no braille under pixels");
        assert!(buffer_text(&term).lines().nth(5).is_some_and(|l| l.starts_with("after")));
        // Miss: braille fallback, same layout.
        let mut term = Terminal::new(TestBackend::new(20, 8)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        assert!(!braille_cells(&term).is_empty(), "braille fallback");
        assert!(buffer_text(&term).lines().nth(5).is_some_and(|l| l.starts_with("after")));
    }

    #[test]
    fn canvas_path_fill_and_stroke_render_braille() {
        // Percent viewport: filled square + stroked diagonal.
        let mut fill = CanvasShape::path(
            vec![[10.0, 10.0], [90.0, 10.0], [90.0, 90.0], [10.0, 90.0]],
            100.0, 100.0,
        ).fg("#39ff14");
        fill.fill = true;
        fill.closed = true;
        let mut stroke = CanvasShape::path(
            vec![[10.0, 90.0], [90.0, 10.0]], 100.0, 100.0,
        ).fg("#ff0000");
        stroke.width = Some(4.0);
        let tree = canvas(vec![fill, stroke]);
        let mut term = Terminal::new(TestBackend::new(30, 15)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let cells = braille_cells(&term);
        assert!(cells.len() > 50, "filled area drawn:\n{}", buffer_text(&term));
        let buf = term.backend().buffer();
        let fgs: Vec<Color> = (0..buf.area.height)
            .flat_map(|y| (0..buf.area.width).map(move |x| buf[(x, y)].fg))
            .collect();
        assert!(fgs.contains(&Color::Rgb(0x39, 0xff, 0x14)), "fill color");
        assert!(fgs.contains(&Color::Rgb(255, 0, 0)), "stroke color");
    }


    #[test]
    fn canvas_circle_is_round_in_dot_space() {
        // 40x10 cells = 80x40 dots; r=0.45 of the smaller dot
        // dimension (40) => 36-dot diameter both ways:
        // ~18 cells wide, ~9 rows tall. In dots those match.
        let tree = canvas(vec![CanvasShape::circle(0.5, 0.5, 0.45)]);
        let mut term = Terminal::new(TestBackend::new(40, 10)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let cells = braille_cells(&term);
        let (min_x, max_x) = (cells.iter().map(|c| c.0).min().unwrap(), cells.iter().map(|c| c.0).max().unwrap());
        let (min_y, max_y) = (cells.iter().map(|c| c.1).min().unwrap(), cells.iter().map(|c| c.1).max().unwrap());
        let w_dots = i32::from(max_x - min_x + 1) * 2;
        let h_dots = i32::from(max_y - min_y + 1) * 4;
        assert!((w_dots - h_dots).abs() <= 4, "round: {w_dots} vs {h_dots} dots\n{}", buffer_text(&term));
        assert!(w_dots >= 32, "diameter ~36 dots, got {w_dots}");
    }

    #[test]
    fn canvas_y_grows_down_and_coords_clamp() {
        // Point at y=0 is the top row, y=1 the bottom row.
        let tree = canvas(vec![CanvasShape::points(vec![[0.5, 0.0], [0.5, 1.0]])]);
        let mut term = Terminal::new(TestBackend::new(10, 5)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let cells = braille_cells(&term);
        assert!(cells.iter().any(|c| c.1 == 0), "top point:\n{}", buffer_text(&term));
        assert!(cells.iter().any(|c| c.1 == 4), "bottom point:\n{}", buffer_text(&term));
        // Out-of-range endpoints clamp instead of dropping the line.
        let tree = canvas(vec![CanvasShape::line(-1.0, -1.0, 2.0, 2.0)]);
        let mut term = Terminal::new(TestBackend::new(20, 10)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        assert!(braille_cells(&term).len() > 5, "clamped diagonal:\n{}", buffer_text(&term));
    }

    #[test]
    fn canvas_unknown_shape_degrades_and_height_is_honored() {
        let mut bogus = CanvasShape::default();
        bogus.kind = "star".into();
        let tree = v_flex(vec![
            canvas(vec![bogus, CanvasShape::circle(0.5, 0.5, 0.4)]).height(5),
            text("after"),
        ]);
        let mut term = Terminal::new(TestBackend::new(20, 12)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let buf = buffer_text(&term);
        assert!(!braille_cells(&term).is_empty(), "circle still drawn:\n{buf}");
        let after_row = buf.lines().position(|l| l.contains("after")).unwrap();
        assert_eq!(after_row, 5, "canvas took its 5 rows:\n{buf}");

    }

    #[test]
    fn canvas_path_letterboxes_uniformly_in_wide_pane() {
        // Square percent clock face in a wide pane: uniform
        // scale + centering, so the drawn box is square in dots
        // and hands cannot overshoot (route A finding).
        let mut face = CanvasShape::path(
            vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
            100.0, 100.0,
        );
        face.closed = true;
        face.width = Some(2.0);
        let tree = canvas(vec![face]);
        let mut term = Terminal::new(TestBackend::new(60, 10)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let cells = braille_cells(&term);
        let min_x = cells.iter().map(|c| c.0).min().unwrap();
        let max_x = cells.iter().map(|c| c.0).max().unwrap();
        let min_y = cells.iter().map(|c| c.1).min().unwrap();
        let max_y = cells.iter().map(|c| c.1).max().unwrap();
        let w_dots = i32::from(max_x - min_x + 1) * 2;
        let h_dots = i32::from(max_y - min_y + 1) * 4;
        assert!(
            (w_dots - h_dots).abs() <= 4,
            "square in dots: {w_dots} vs {h_dots}\n{}",
            buffer_text(&term)
        );
        assert!(
            min_x > 10,
            "letterboxed/centered, not stretched: min_x={min_x}"
        );
    }

    #[test]
    fn canvas_caps_and_finite_coords_validated() {
        use crate::{MAX_CANVAS_HEIGHT, MAX_CANVAS_POINTS, MAX_CANVAS_SHAPES};
        let many = canvas(vec![
            CanvasShape::points(vec![[0.5, 0.5]]);
            MAX_CANVAS_SHAPES + 1
        ]);
        assert!(many.validate().unwrap_err().contains("shapes"), "shape cap");
        let pts = canvas(vec![CanvasShape::points(vec![
            [0.5, 0.5];
            MAX_CANVAS_POINTS + 1
        ])]);
        assert!(pts.validate().unwrap_err().contains("points"), "points cap");
        let nan = canvas(vec![CanvasShape::circle(f64::NAN, 0.5, 0.4)]);
        let pts_path = canvas(vec![CanvasShape::path(
            vec![[0.0, 0.0]; MAX_CANVAS_POINTS + 1],
            100.0,
            100.0,
        )]);
        assert!(
            pts_path.validate().unwrap_err().contains("points"),
            "points cap"
        );
        let nan_path = canvas(vec![CanvasShape::path(vec![[f64::NAN, 0.0]], 100.0, 100.0)]);
        assert!(
            nan_path.validate().unwrap_err().contains("not finite"),
            "path NaN rejected"
        );
        assert!(
            nan.validate().unwrap_err().contains("not finite"),
            "NaN rejected"
        );
        let inf = canvas(vec![CanvasShape::line(0.0, 0.0, f64::INFINITY, 1.0)]);
        assert!(
            inf.validate().unwrap_err().contains("not finite"),
            "inf rejected"
        );
        let tall = canvas(vec![]).height(MAX_CANVAS_HEIGHT + 1);
        assert!(
            tall.validate().unwrap_err().contains("height"),
            "height cap"
        );
        // Out-of-range but finite is fine (clamped at render).
        assert!(canvas(vec![CanvasShape::line(-1.0, 0.0, 2.0, 1.0)])
            .validate()
            .is_ok());
        let mut neg = CanvasShape::path(vec![[0.0, 0.0]], 100.0, 100.0);
        neg.width = Some(-1.0);
        assert!(
            canvas(vec![neg]).validate().is_err(),
            "negative width rejected"
        );
    }

    #[test]
    fn image_reserves_capped_rows_with_glyph_fallback() {
        // #465 slice 2: 288x108 chart reserves 29x6 cells
        // (10x20 fallback cell, caps 32x6); glyph top-left,
        // following content below the reservation, no jump
        // between live and fallback layout.
        let mut chart = image("chart.svg");
        chart.px_w = Some(288);
        chart.px_h = Some(108);
        assert_eq!(chart.image_cells((10, 20)), (29, 6));
        let mut huge = image("big.png");
        huge.px_w = Some(4000);
        huge.px_h = Some(4000);
        assert_eq!(huge.image_cells((10, 20)), (32, 6), "caps");
        let icon = svg("bug.svg");
        assert_eq!(icon.image_cells((10, 20)), (2, 1), "18px icon default");
        let tree = v_flex(vec![chart, text("below")]);
        let mut term = Terminal::new(TestBackend::new(60, 10)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let out = buffer_text(&term);
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines[0].starts_with("\u{25a6}"), "glyph first row: {out}");
        assert!(
            lines[6].starts_with("below"),
            "below after 6 reserved rows: {out}"
        );
    }

    #[test]
    fn inline_svg_fallback_shows_alt_never_blank() {
        // #567: no graphics -> alt text in the panel rect.
        let tree = v_flex(vec![
            image_svg("<svg/>", "flowchart example (no graphics)"),
            text("below"),
        ]);
        let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let out = buffer_text(&term);
        assert!(out.contains("flowchart example"), "{out}");
        assert!(out.contains("below"), "{out}");
    }

    #[test]
    fn weight_zero_buttons_intrinsic_not_stretched() {
        // #567 photo bug: weight-0 buttons keep label width
        // in a large pane; spacer takes the leftover.
        let mut graph = button("graph");
        graph.weight = 0;
        let mut unknowns = button("unknowns");
        unknowns.weight = 0;
        let tree = v_flex(vec![h_flex(vec![
            graph, unknowns, text(""),
        ])]);
        let mut term = Terminal::new(TestBackend::new(160, 4)).unwrap();
        term.draw(|f| render(f, f.area(), &tree)).unwrap();
        let out = buffer_text(&term);
        let line = out.lines().next().unwrap_or("");
        assert!(line.contains("[ graph ]"), "{out}");
        let pos = line.find("[ unknowns ]").expect(&out);
        assert!(pos < 24, "buttons clustered left, pos {pos}: {out}");
    }

    #[test]
    fn live_image_paints_placeholder_cells_fg_is_id() {
        // #465 slice 3: host lookup hit paints U+10EEEE +
        // row/col diacritics over the reserved rect, fg = id.
        let mut chart = image("chart.svg");
        chart.px_w = Some(288);
        chart.px_h = Some(108);
        let tree = v_flex(vec![chart, text("below")]);
        let mut term = Terminal::new(TestBackend::new(60, 10)).unwrap();
        let lookup = |_: &UiNode, _: Option<u16>, _: (u16, u16), _: &[usize]| Some(0x112233u32);
        term.draw(|f| {
            let area = f.area();
            render_styled_with_images(
                f,
                area,
                &tree,
                &mut Vec::new(),
                &PaneStyle::default(),
                &lookup,
            );
        })
        .unwrap();
        let buf = term.backend().buffer();
        let c00 = &buf[(0, 0)];
        assert!(c00.symbol().starts_with('\u{10eeee}'), "{:?}", c00.symbol());
        assert_eq!(c00.fg, Color::Rgb(0x11, 0x22, 0x33));
        assert_ne!(buf[(1, 0)].symbol(), buf[(0, 0)].symbol(), "col diacritic");
        assert_ne!(buf[(0, 1)].symbol(), buf[(0, 0)].symbol(), "row diacritic");
        assert!(buf[(28, 5)].symbol().starts_with('\u{10eeee}'), "29x6 rect");
        assert!(!buf[(29, 0)].symbol().starts_with('\u{10eeee}'), "clipped at cols");
        let out = buffer_text(&term);
        assert!(out.lines().nth(6).is_some_and(|l| l.starts_with("below")), "{out}");
    }

    #[test]
    fn button_image_one_row_at_small_cell_px() {
        // #465 R blocker: Rio cell_h 16 < fallback 20 made an
        // 18px icon reserve 2 rows, label on row 2. Button
        // image caps to 1 row; bracket+label same row.
        let mut btn = button("");
        let mut icon = svg("bug.svg");
        icon.px_w = Some(18);
        icon.px_h = Some(18);
        assert_eq!(icon.image_cells((8, 16)), (3, 2), "uncapped");
        assert_eq!(icon.image_cells_capped((8, 16), Some(1)), (2, 1));
        btn.children = vec![icon, text("Report issue")];
        let btn = btn.on_click("report");
        assert_eq!(desired_height(&btn, 60, 0, (8, 16)), 1);
        let tree = v_flex(vec![btn, text("below")]);
        let pane = PaneStyle { cell_px: (8, 16), ..PaneStyle::default() };
        let mut term = Terminal::new(TestBackend::new(60, 4)).unwrap();
        let lookup = |_: &UiNode, cap: Option<u16>, _: (u16, u16), _: &[usize]| {
            assert_eq!(cap, Some(1));
            Some(0x112233u32)
        };
        term.draw(|f| {
            let area = f.area();
            render_styled_with_images(f, area, &tree, &mut Vec::new(), &pane, &lookup);
        })
        .unwrap();
        let out = buffer_text(&term);
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines[0].contains("Report issue"), "label row 0: {out}");
        assert!(lines[1].starts_with("below"), "below row 1: {out}");
    }

    #[test]
    fn missing_image_names_file_in_reserved_rows() {
        let mut chart = image("assets/chart.svg");
        chart.px_w = Some(288);
        chart.px_h = Some(108);
        chart.asset_missing = true;
        let tree = v_flex(vec![chart, text("below")]);
        for width in [60u16, 80, 100] {
            let mut term = Terminal::new(TestBackend::new(width, 10)).unwrap();
            term.draw(|f| render(f, f.area(), &tree)).unwrap();
            let out = buffer_text(&term);
            assert!(out.contains("\u{25a6} chart.svg"), "w{width}: {out}");
            assert!(
                out.lines().nth(6).is_some_and(|l| l.starts_with("below")),
                "w{width} reservation: {out}"
            );
        }
    }

    #[test]
    fn button_image_child_label_and_click_unchanged() {
        // #429 fallback shape preserved: [ ◆ Report issue ],
        // whole row clickable, svg path never in the label.
        let mut btn = button("");
        btn.children = vec![svg("mods/report-issue/bug.svg"), text("Report issue")];
        let btn = btn.on_click("report");
        let tree = v_flex(vec![btn]);
        let mut term = Terminal::new(TestBackend::new(60, 4)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| {
            let area = f.area();
            render_with_hitboxes(f, area, &tree, &mut hitboxes);
        })
        .unwrap();
        let out = buffer_text(&term);
        assert!(out.contains("[ \u{25c6}  Report issue ]"), "{out}");
        assert!(!out.contains("bug.svg"), "path never shown: {out}");
        assert_eq!(action_at(&hitboxes, 40, 0), Some("report"), "whole row");
    }
}
