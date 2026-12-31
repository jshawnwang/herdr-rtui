//! Cell flowchart painting for the `flowchart` node
//! (refs #690, rtui extension): declarative nodes/edges
//! laid out in layers (longest-path depth, top-down — the
//! same geometry the causal-graph SVG path uses, quantized
//! to cells) and painted as status-coloured boxes with
//! orthogonal edges. No graphics protocol: works over SSH,
//! on Android and in plain terminals, CJK labels in the
//! terminal's own font, text copyable. Hover/pressed
//! recolour cells only; a click on a box dispatches the
//! node's `action` like a button.
//!
//! Space is expensive: boxes are 3 rows (4 with a summary),
//! 2 edge rows between layers, arrowhead on the target's
//! top border. A graph taller/wider than its area scrolls
//! / pans so the selected node stays visible (wide layers
//! pan, never overlap); dim arrows at the bottom-right
//! name the directions with more graph. Long edges route
//! down the source column and across just above the
//! target; a box in the way paints over the line.
//!
//! Principle: Terminal-first (primary), Honesty (secondary).
//! Class: generic-adoptable.
//! Boundary: rtui extension node; node/edge data is declarative so another frontend can paint it later (#686).
//! Stock upstream: no flowchart builder upstream; mods using it are rtui-only and labelled so.

use crate::render::{char_width, BorderStyle, Hitbox, PaneStyle};
use crate::{FlowEdge, FlowNode, UiNode};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::Frame;
use std::collections::{HashMap, HashSet};

const GAP_X: i32 = 4;
const GAP_Y: i32 = 2;
const MIN_BOX_W: i32 = 14;
const MAX_BOX_W: i32 = 30;

#[derive(Debug, Clone, Copy)]
struct BoxPos {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl BoxPos {
    fn cx(&self) -> i32 {
        self.x + self.w / 2
    }
}

struct Layout {
    /// Box per node index (same order as `nodes`).
    boxes: Vec<BoxPos>,
    nodes: Vec<FlowNode>,
    edges: Vec<FlowEdge>,
    width: i32,
    height: i32,
}

fn text_cells(s: &str) -> i32 {
    s.chars().map(|c| char_width(c) as i32).sum()
}

/// Truncate to `max` cells with a trailing ellipsis
/// (ASCII `...` in ascii mode is 3 cells, so `~`).
fn fit(s: &str, max: i32, ascii: bool) -> String {
    if max <= 0 {
        return String::new();
    }
    if text_cells(s) <= max {
        return s.to_string();
    }
    let mark = if ascii { "~" } else { "\u{2026}" };
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let w = char_width(c) as i32;
        if used + w + 1 > max {
            break;
        }
        used += w;
        out.push(c);
    }
    out.push_str(mark);
    out
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn layout(node: &UiNode, area_w: i32) -> Layout {
    // First node per id wins; id-less nodes keep their
    // label as id so they still paint and click.
    let mut seen: HashSet<String> = HashSet::new();
    let mut nodes: Vec<FlowNode> = Vec::new();
    for n in &node.flow_nodes {
        let mut n = n.clone();
        if n.id.is_empty() {
            n.id = if n.label.is_empty() {
                format!("node{}", nodes.len())
            } else {
                n.label.clone()
            };
        }
        if seen.insert(n.id.clone()) {
            nodes.push(n);
        }
    }
    let ids: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let edges: Vec<FlowEdge> = node
        .flow_edges
        .iter()
        .filter(|e| e.from != e.to && ids.contains(e.from.as_str()) && ids.contains(e.to.as_str()))
        .cloned()
        .collect();
    if nodes.is_empty() {
        return Layout {
            boxes: Vec::new(),
            nodes,
            edges,
            width: 0,
            height: 0,
        };
    }
    // Layered layout: longest-path depth, cycles capped
    // (same rule as mods/causal-graph/flowchart.js).
    let index: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let mut depth = vec![0usize; nodes.len()];
    for _ in 0..nodes.len() {
        let mut moved = false;
        for e in &edges {
            let (a, b) = (index[e.from.as_str()], index[e.to.as_str()]);
            let d = depth[a] + 1;
            if d > depth[b] && d <= nodes.len() {
                depth[b] = d;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let layer_count = depth.iter().max().copied().unwrap_or(0) + 1;
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); layer_count];
    for (i, d) in depth.iter().enumerate() {
        layers[*d].push(i);
    }
    // Box width from the longest label/summary, shrunk to
    // fit the widest layer when it can stay readable;
    // otherwise the layer pans (never overlaps).
    let content = nodes
        .iter()
        .map(|n| {
            let label = text_cells(&clean(&n.label)) + 2; // icon + space
            label.max(text_cells(&clean(&n.summary)))
        })
        .max()
        .unwrap_or(0);
    let mut box_w = (content + 4).clamp(16, MAX_BOX_W);
    let widest = layers.iter().map(|l| l.len() as i32).max().unwrap_or(1);
    if widest > 1 && area_w > 0 {
        let fit_w = (area_w - GAP_X * (widest - 1)) / widest;
        if fit_w >= MIN_BOX_W {
            box_w = box_w.min(fit_w);
        }
    }
    if area_w > 0 {
        box_w = box_w.min(area_w.max(8));
    }
    let box_h = if nodes.iter().any(|n| !clean(&n.summary).is_empty()) {
        4
    } else {
        3
    };
    let layer_w =
        |row: &[usize]| -> i32 { row.len() as i32 * box_w + GAP_X * (row.len() as i32 - 1).max(0) };
    let width = layers.iter().map(|r| layer_w(r)).max().unwrap_or(0);
    let height = layer_count as i32 * box_h + (layer_count as i32 - 1).max(0) * GAP_Y;
    let mut boxes = vec![
        BoxPos {
            x: 0,
            y: 0,
            w: box_w,
            h: box_h
        };
        nodes.len()
    ];
    for (d, row) in layers.iter().enumerate() {
        let mut x = (width - layer_w(row)) / 2;
        let y = d as i32 * (box_h + GAP_Y);
        for &i in row {
            boxes[i] = BoxPos {
                x,
                y,
                w: box_w,
                h: box_h,
            };
            x += box_w + GAP_X;
        }
    }
    Layout {
        boxes,
        nodes,
        edges,
        width,
        height,
    }
}

/// Rows a `flowchart` asks for at `width`: its full layout
/// height, capped so flex shrink keeps the stepper and
/// buttons alive in a short pane (the viewport scrolls).
pub(crate) fn desired_height(node: &UiNode, width: u16) -> u16 {
    let lay = layout(node, i32::from(width));
    let rows = lay.height.clamp(1, 24) as u16;
    rows.saturating_add(if node.title.is_some() { 2 } else { 0 })
}

fn status_color(status: &str) -> Color {
    match status {
        "ok" => Color::Green,
        "bad" => Color::Red,
        "info" => Color::Cyan,
        _ => Color::DarkGray,
    }
}

fn status_icon(status: &str, ascii: bool) -> &'static str {
    match (status, ascii) {
        ("ok", false) => "\u{2713}",
        ("ok", true) => "+",
        ("bad", false) => "\u{2717}",
        ("bad", true) => "x",
        ("info", _) => "i",
        _ => "?",
    }
}

// Edge connection bits, for junction glyphs.
const N: u8 = 1;
const E: u8 = 2;
const S: u8 = 4;
const W: u8 = 8;

fn line_glyph(bits: u8, ascii: bool) -> char {
    // Literal bit sums (N=1 E=2 S=4 W=8): `N | S` in a
    // match arm would be an or-pattern, not a bitwise or.
    if ascii {
        return match bits {
            5 => '|',
            10 => '-',
            _ => '+',
        };
    }
    match bits {
        5 => '\u{2502}',  // N|S
        10 => '\u{2500}', // E|W
        6 => '\u{250c}',  // S|E
        12 => '\u{2510}', // S|W
        3 => '\u{2514}',  // N|E
        9 => '\u{2518}',  // N|W
        7 => '\u{251c}',  // N|S|E
        13 => '\u{2524}', // N|S|W
        14 => '\u{252c}', // E|W|S
        11 => '\u{2534}', // E|W|N
        _ => '\u{253c}',
    }
}

pub(crate) fn render_flowchart(
    frame: &mut Frame,
    area: Rect,
    node: &UiNode,
    hitboxes: &mut Vec<Hitbox>,
    pane: &PaneStyle,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let ascii = pane.ascii || node.flow_ascii;
    let lay = layout(node, i32::from(area.width));
    let dim = Style::default().fg(Color::DarkGray);
    if lay.nodes.is_empty() {
        let buf = frame.buffer_mut();
        buf.set_stringn(
            area.x,
            area.y,
            "(no flowchart nodes)",
            area.width as usize,
            dim,
        );
        return;
    }
    // Viewport: centre the selected box, clamped to the
    // graph; no selection = top-left. Scroll/pan is the
    // named behaviour for graphs bigger than the area.
    let (area_w, area_h) = (i32::from(area.width), i32::from(area.height));
    let (mut off_x, mut off_y) = (0i32, 0i32);
    if let Some(sel) = lay.nodes.iter().position(|n| n.selected) {
        let b = lay.boxes[sel];
        off_x = (b.cx() - area_w / 2).clamp(0, (lay.width - area_w).max(0));
        off_y = (b.y + b.h / 2 - area_h / 2).clamp(0, (lay.height - area_h).max(0));
    }
    let index: HashMap<&str, usize> = lay
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();

    // Virtual-cell painter with clipping to `area`.
    let mut put = |frame: &mut Frame, vx: i32, vy: i32, ch: char, style: Style| {
        let (sx, sy) = (vx - off_x, vy - off_y);
        if sx >= 0 && sx < area_w && sy >= 0 && sy < area_h {
            let cell = &mut frame.buffer_mut()[(area.x + sx as u16, area.y + sy as u16)];
            let mut buf = [0u8; 4];
            cell.set_symbol(ch.encode_utf8(&mut buf));
            cell.set_style(style);
        }
    };
    let put_text = |frame: &mut Frame,
                    put: &mut dyn FnMut(&mut Frame, i32, i32, char, Style),
                    mut vx: i32,
                    vy: i32,
                    text: &str,
                    style: Style| {
        for c in text.chars() {
            let w = char_width(c) as i32;
            if w == 0 {
                continue;
            }
            // A wide char straddling the right edge is
            // dropped, never half-painted.
            if vx - off_x + w <= area_w {
                put(frame, vx, vy, c, style);
            }
            vx += w;
        }
    };

    // Edges first (boxes paint over line ends): vertical
    // down the source column, bus across just above the
    // target, arrowhead on the target's top border.
    let edge_style = Style::default().fg(Color::DarkGray);
    let mut lines: HashMap<(i32, i32), u8> = HashMap::new();
    let mut arrows: Vec<(i32, i32, Style)> = Vec::new();
    let mut labels: Vec<(i32, i32, String, Style)> = Vec::new();
    let mut from_count: HashMap<&str, i32> = HashMap::new();
    for e in &lay.edges {
        let a = lay.boxes[index[e.from.as_str()]];
        let b = lay.boxes[index[e.to.as_str()]];
        let (x1, y1) = (a.cx(), a.y + a.h - 1);
        let (x2, y2) = (b.cx(), b.y);
        if y2 <= y1 {
            continue; // back/cycle edge: not drawn top-down
        }
        let bus_y = y2 - 1;
        let seg = |lines: &mut HashMap<(i32, i32), u8>, x: i32, y: i32, bits: u8| {
            *lines.entry((x, y)).or_insert(0) |= bits;
        };
        for y in (y1 + 1)..=bus_y {
            seg(&mut lines, x1, y, N | if y < bus_y { S } else { 0 });
        }
        if x1 != x2 {
            let (lo, hi) = (x1.min(x2), x1.max(x2));
            for x in lo..=hi {
                let mut bits = 0;
                if x > lo {
                    bits |= W;
                }
                if x < hi {
                    bits |= E;
                }
                if x == x1 {
                    bits |= N;
                }
                if x == x2 {
                    bits |= S;
                }
                seg(&mut lines, x, bus_y, bits);
            }
        }
        let target = &lay.nodes[index[e.to.as_str()]];
        arrows.push((x2, y2, Style::default().fg(status_color(&target.status))));
        let label = clean(&e.label);
        if !label.is_empty() {
            // Same-source labels stagger one row so they do
            // not paint over each other.
            let k = from_count.entry(e.from.as_str()).or_insert(0);
            let row = y1 + 1 + (*k).min(1);
            *k += 1;
            let style = Style::default().fg(status_color(if e.status.is_empty() {
                &target.status
            } else {
                &e.status
            }));
            labels.push((x1 + 2, row, label, style));
        }
    }
    for ((x, y), bits) in &lines {
        put(frame, *x, *y, line_glyph(*bits, ascii), edge_style);
    }
    // Edge labels on the vertical run, over blank cells
    // only: stop before a line/box column, ellipsis when
    // cut. Boxes paint after, so a label under a box is
    // hidden rather than garbling it.
    let box_cols: HashSet<(i32, i32)> = lay
        .boxes
        .iter()
        .flat_map(|b| (b.x..b.x + b.w).map(move |x| (x, b.y)))
        .collect();
    for (lx, ly, label, style) in &labels {
        let mut room = 0i32;
        while room < 24
            && !lines.contains_key(&(lx + room, *ly))
            && !box_cols.contains(&(lx + room, *ly))
        {
            room += 1;
        }
        if room >= 2 {
            let text = fit(label, room, ascii);
            put_text(frame, &mut put, *lx, *ly, &text, *style);
        }
    }

    // Boxes.
    for (n, b) in lay.nodes.iter().zip(lay.boxes.iter()) {
        let color = status_color(&n.status);
        // Current/doing (refs #778): bold status-colour
        // border + ▶ marker; bad red wins over the white
        // selection border (selection stays the bold
        // label + > marker in the stepper). Selected
        // alone keeps the white bold border.
        let border_style = if n.selected && n.status != "bad" {
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else if n.current || n.selected {
            Style::default().fg(color).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(color)
        };
        let (tl, tr, bl, br, hz, vt) = if ascii {
            if n.decision {
                ('+', '+', '+', '+', '=', '#')
            } else {
                ('+', '+', '+', '+', '-', '|')
            }
        } else if n.decision {
            (
                '\u{2554}', '\u{2557}', '\u{255a}', '\u{255d}', '\u{2550}', '\u{2551}',
            )
        } else {
            match pane.border {
                BorderStyle::Plain => (
                    '\u{250c}', '\u{2510}', '\u{2514}', '\u{2518}', '\u{2500}', '\u{2502}',
                ),
                BorderStyle::Heavy => (
                    '\u{250f}', '\u{2513}', '\u{2517}', '\u{251b}', '\u{2501}', '\u{2503}',
                ),
                BorderStyle::Double => (
                    '\u{2554}', '\u{2557}', '\u{255a}', '\u{255d}', '\u{2550}', '\u{2551}',
                ),
                _ => (
                    '\u{256d}', '\u{256e}', '\u{2570}', '\u{256f}', '\u{2500}', '\u{2502}',
                ),
            }
        };
        for x in b.x..b.x + b.w {
            put(frame, x, b.y, hz, border_style);
            put(frame, x, b.y + b.h - 1, hz, border_style);
        }
        for y in b.y..b.y + b.h {
            put(frame, b.x, y, vt, border_style);
            put(frame, b.x + b.w - 1, y, vt, border_style);
        }
        // Clear the interior so edge lines behind the box
        // never show through (border rows keep their line).
        for y in b.y + 1..b.y + b.h - 1 {
            for x in b.x + 1..b.x + b.w - 1 {
                put(frame, x, y, ' ', Style::default());
            }
        }
        put(frame, b.x, b.y, tl, border_style);
        put(frame, b.x + b.w - 1, b.y, tr, border_style);
        put(frame, b.x, b.y + b.h - 1, bl, border_style);
        put(frame, b.x + b.w - 1, b.y + b.h - 1, br, border_style);
        if n.current && b.w > 6 {
            // Doing marker on the top border, left side
            // (monitor badge owns the right). Ascii: '>'.
            let mark = if ascii { '>' } else { '\u{25b6}' };
            put(
                frame,
                b.x + 2,
                b.y,
                mark,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            );
        }
        if n.monitor && b.w > 6 {
            let badge = if ascii { '*' } else { '\u{25cf}' };
            put(
                frame,
                b.x + b.w - 3,
                b.y,
                badge,
                Style::default().fg(Color::Cyan),
            );
        }
        let inner = b.w - 4;
        if inner > 0 && b.h >= 3 {
            let icon = if n.decision && !ascii {
                "\u{25c6}"
            } else if n.decision {
                "*"
            } else {
                status_icon(&n.status, ascii)
            };
            let label = clean(&n.label);
            let text = fit(&format!("{icon} {label}"), inner, ascii);
            let style = if n.selected || n.current {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let lx = b.x + 2 + (inner - text_cells(&text)).max(0) / 2;
            put_text(frame, &mut put, lx, b.y + 1, &text, style);
            let summary = clean(&n.summary);
            if b.h >= 4 && !summary.is_empty() {
                let text = fit(&summary, inner, ascii);
                let sx = b.x + 2 + (inner - text_cells(&text)).max(0) / 2;
                put_text(frame, &mut put, sx, b.y + 2, &text, dim);
            }
        }
        // Click rect: the visible part of the box.
        if let Some(action) = n.action.as_deref().filter(|a| !a.is_empty()) {
            let x0 = (b.x - off_x).max(0);
            let y0 = (b.y - off_y).max(0);
            let x1 = (b.x + b.w - off_x).min(area_w);
            let y1 = (b.y + b.h - off_y).min(area_h);
            if x1 > x0 && y1 > y0 {
                hitboxes.push(Hitbox::new(
                    Rect {
                        x: area.x + x0 as u16,
                        y: area.y + y0 as u16,
                        width: (x1 - x0) as u16,
                        height: (y1 - y0) as u16,
                    },
                    action.to_string(),
                ));
            }
        }
    }
    // Arrowheads + source junctions on box borders.
    for (x, y, style) in &arrows {
        put(frame, *x, *y, if ascii { 'v' } else { '\u{25bc}' }, *style);
    }
    for e in &lay.edges {
        let a = lay.boxes[index[e.from.as_str()]];
        let b = lay.boxes[index[e.to.as_str()]];
        if b.y <= a.y + a.h - 1 {
            continue;
        }
        let src = &lay.nodes[index[e.from.as_str()]];
        let style = if src.selected {
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(status_color(&src.status))
        };
        let glyph = if ascii {
            '+'
        } else if src.decision {
            '\u{2566}' // double horizontal + down
        } else {
            '\u{252c}'
        };
        put(frame, a.cx(), a.y + a.h - 1, glyph, style);
    }

    // Hover/pressed: recolour the box under the pointer
    // only (no layout change, no image upload).
    let inside = |c: Option<(u16, u16)>, b: &BoxPos| {
        c.is_some_and(|(px, py)| {
            let (vx, vy) = (
                i32::from(px) - i32::from(area.x) + off_x,
                i32::from(py) - i32::from(area.y) + off_y,
            );
            vx >= b.x && vx < b.x + b.w && vy >= b.y && vy < b.y + b.h
        })
    };
    for b in &lay.boxes {
        let style = if inside(pane.pressed, b) {
            Some(Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD))
        } else if inside(pane.pointer, b) {
            Some(
                Style::default()
                    .bg(pane.hover_bg)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            None
        };
        if let Some(style) = style {
            for vy in b.y..b.y + b.h {
                for vx in b.x..b.x + b.w {
                    let (sx, sy) = (vx - off_x, vy - off_y);
                    if sx >= 0 && sx < area_w && sy >= 0 && sy < area_h {
                        let cell =
                            &mut frame.buffer_mut()[(area.x + sx as u16, area.y + sy as u16)];
                        cell.set_style(cell.style().patch(style));
                        if let Some(bg) = style.bg {
                            cell.set_bg(bg);
                        }
                    }
                }
            }
        }
    }

    // More-graph indicator: dim arrows bottom-right.
    let mut marks = String::new();
    if off_y > 0 {
        marks.push(if ascii { '^' } else { '\u{2191}' });
    }
    if off_y + area_h < lay.height {
        marks.push(if ascii { 'v' } else { '\u{2193}' });
    }
    if off_x > 0 {
        marks.push(if ascii { '<' } else { '\u{2190}' });
    }
    if off_x + area_w < lay.width {
        marks.push(if ascii { '>' } else { '\u{2192}' });
    }
    if !marks.is_empty() && area_w >= marks.chars().count() as i32 {
        let x = area.x + area.width - marks.chars().count() as u16;
        let y = area.y + area.height - 1;
        frame
            .buffer_mut()
            .set_stringn(x, y, &marks, marks.len(), dim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{flowchart, render::render_styled, FlowEdge, FlowNode};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn sample() -> UiNode {
        let mut worker = FlowNode::new("worker", "Worker")
            .status("bad")
            .summary("output wrong")
            .action("pick:worker");
        worker.selected = true;
        flowchart(
            vec![
                FlowNode::new("writer", "Config writer")
                    .status("unknown")
                    .summary("not traced")
                    .action("pick:writer"),
                FlowNode::new("input", "Input feed")
                    .status("ok")
                    .summary("arriving ok")
                    .action("pick:input"),
                FlowNode::new("config", "Config value")
                    .status("bad")
                    .summary("stale value")
                    .action("pick:config"),
                FlowNode::new("sync", "Sync step")
                    .status("bad")
                    .summary("no validation")
                    .action("pick:sync"),
                worker,
            ],
            vec![
                FlowEdge::new("writer", "config").label("write"),
                FlowEdge::new("config", "sync").label("value"),
                FlowEdge::new("input", "worker").label("feed"),
                FlowEdge::new("sync", "worker").label("value"),
            ],
        )
    }

    fn draw(
        tree: &UiNode,
        w: u16,
        h: u16,
        pane: &PaneStyle,
    ) -> (String, Vec<Hitbox>, Terminal<TestBackend>) {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        let mut hb = Vec::new();
        term.draw(|f| render_styled(f, f.area(), tree, &mut hb, pane))
            .unwrap();
        let buf = term.backend().buffer().clone();
        let mut text = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                text.push_str(buf[(x, y)].symbol());
            }
            text.push('\n');
        }
        (text, hb, term)
    }

    #[test]
    fn cells_boxes_edges_labels_and_clicks() {
        let (text, hb, _term) = draw(&sample(), 80, 24, &PaneStyle::default());
        assert!(text.contains("Config writer"), "{text}");
        assert!(text.contains("Input feed"), "{text}");
        assert!(text.contains("write"), "edge label:\n{text}");
        assert!(text.contains('\u{2502}'), "vertical edges:\n{text}");
        assert!(text.contains('\u{25bc}'), "arrowhead:\n{text}");
        assert!(text.contains('\u{256d}'), "rounded box:\n{text}");
        assert!(
            text.contains("\u{2500}\u{2500}\u{2500}"),
            "horizontal border:\n{text}"
        );
        // Every node is a click rect dispatching its action.
        assert_eq!(hb.len(), 5, "{hb:?}");
        assert!(hb.iter().any(|h| h.action == "pick:worker"));
    }

    #[test]
    fn narrow_widths_no_overflow_and_selection_visible() {
        for w in [60u16, 80, 100] {
            let (text, _hb, _t) = draw(&sample(), w, 12, &PaneStyle::default());
            for line in text.lines() {
                assert!(line.chars().count() <= w as usize, "{w}: {line:?}");
            }
            // Selected worker is scrolled into a 12-row area.
            assert!(text.contains("Worker"), "{w} cols:\n{text}");
        }
    }

    #[test]
    fn decision_monitor_ascii_and_hover_recolour() {
        let mut check = FlowNode::new("check", "Config valid?")
            .status("unknown")
            .action("pick:check");
        check.decision = true;
        let mut mon = FlowNode::new("mon", "Monitored").status("info");
        mon.monitor = true;
        mon.current = true;
        let tree = flowchart(
            vec![check, mon],
            vec![FlowEdge::new("check", "mon").label("yes")],
        );
        let (text, _hb, _t) = draw(&tree, 60, 12, &PaneStyle::default());
        assert!(text.contains('\u{2554}'), "double border:\n{text}");
        assert!(text.contains('\u{25c6}'), "decision mark:\n{text}");
        assert!(text.contains('\u{25cf}'), "monitor badge:\n{text}");
        assert!(text.contains('\u{25b6}'), "current marker:\n{text}");
        assert!(text.contains("yes"), "edge label:\n{text}");

        let pane = PaneStyle {
            ascii: true,
            ..Default::default()
        };
        let (text, _hb, _t) = draw(&tree, 60, 12, &pane);
        assert!(text.contains("+==="), "ascii decision:\n{text}");
        assert!(!text.contains('\u{25b6}'), "ascii current is >:\n{text}");
        assert!(!text.contains('\u{2554}'), "no unicode in ascii:\n{text}");

        // Hover recolours the box under the pointer only.
        let pane = PaneStyle {
            pointer: Some((2, 1)),
            ..Default::default()
        };
        let (_text, _hb, term) = draw(&sample(), 80, 24, &pane);
        assert_eq!(term.backend().buffer()[(2, 1)].bg, pane.hover_bg);
    }

    #[test]
    fn wide_layer_pans_to_selection_never_overlaps() {
        let nodes: Vec<FlowNode> = (0..5)
            .map(|i| {
                let mut n = FlowNode::new(format!("n{i}"), format!("Node {i}"))
                    .status("ok")
                    .action(format!("pick:n{i}"));
                n.selected = i == 4;
                n
            })
            .collect();
        let tree = flowchart(nodes, vec![]);
        let (text, hb, _t) = draw(&tree, 80, 8, &PaneStyle::default());
        assert!(text.contains("Node 4"), "panned to selection:\n{text}");
        assert!(text.contains('\u{2190}'), "pan indicator:\n{text}");
        // Click rects stay inside the area.
        for h in &hb {
            assert!(h.rect.x + h.rect.width <= 80, "{h:?}");
        }
    }

    #[test]
    fn large_graph_layout_and_caps() {
        let nodes: Vec<FlowNode> = (0..40)
            .map(|i| FlowNode::new(format!("n{i}"), format!("Step {i}")).status("ok"))
            .collect();
        let edges: Vec<FlowEdge> = (1..40)
            .map(|i| FlowEdge::new(format!("n{}", i - 1), format!("n{i}")))
            .collect();
        let tree = flowchart(nodes, edges);
        assert!(tree.validate().is_ok());
        let (text, _hb, _t) = draw(&tree, 80, 20, &PaneStyle::default());
        assert!(text.contains("Step 0"), "{text}");
        assert!(text.contains('\u{2193}'), "scroll indicator:\n{text}");
        let too_many = flowchart(
            (0..=crate::MAX_FLOW_NODES)
                .map(|i| FlowNode::new(format!("n{i}"), "x"))
                .collect(),
            vec![],
        );
        assert!(too_many.validate().is_err());
    }
}
