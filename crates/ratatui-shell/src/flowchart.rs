//! Cell flowchart painting for the `flowchart` node
//! (refs #690, rtui extension): declarative nodes/edges
//! laid out in layers (longest-path depth, top-down — the
//! same geometry the causal-graph SVG path uses, quantized
//! to cells) and painted as status-coloured boxes with
//! orthogonal edges. Loop/back edges (refs #848) never
//! count for layer depth — a retry loop cannot strand the
//! first node above empty layers — and draw as a labelled
//! side return (`retry ↩`) in a left gutter reserved
//! only when a back edge exists; the forward layout below
//! is exactly the acyclic layout. No graphics protocol: works over SSH,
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
//! Mouse (refs #774): drag pans both axes (a press on a
//! node still clicks it when released within the 1-cell
//! threshold; past it the drag pans and no click fires),
//! wheel scrolls vertically, Shift+wheel horizontally,
//! double-click on empty graph resets to the selection.
//! Manual pan is host state ([`FlowViews`], keyed by tree
//! path), never mod state: every mod using the widget
//! gets it, and a selection change to a node outside the
//! manual view resyncs to selection-follow (j/k after
//! panning away), while selecting a visible node keeps
//! the view still. Pan clamps at the graph bounds.
//!
//! Principle: Terminal-first (primary), Honesty (secondary).
//! Class: generic-adoptable.
//! Boundary: rtui extension node; node/edge data is declarative so another frontend can paint it later (#686).
//! Stock upstream: no flowchart builder upstream; mods using it are rtui-only and labelled so.

use crate::render::{action_at, char_width, BorderStyle, Hitbox, PaneStyle};
use crate::{FlowEdge, FlowNode, UiNode};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::Frame;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const GAP_X: i32 = 4;
const GAP_Y: i32 = 2;
const MIN_BOX_W: i32 = 14;
const MAX_BOX_W: i32 = 30;

/// What the host mouse handler needs about one rendered
/// flowchart viewport (refs #774): recorded on a hitbox
/// covering the graph area (empty `action`, so click
/// dispatch skips it; node hitboxes paint on top).
#[derive(Debug, Clone, PartialEq)]
pub struct FlowHit {
    /// Tree path of the flowchart node: the [`FlowViews`]
    /// key, stable across the mod's re-renders.
    pub key: Vec<usize>,
    /// Full graph size in cells (may exceed the area).
    pub graph: (i32, i32),
    /// Offset this frame rendered with.
    pub offset: (i32, i32),
}

/// One flowchart's manual pan (refs #774). `pan: None`
/// follows the selection (the #690 behaviour); a drag or
/// wheel pins it until double-click reset or a selection
/// change to a node outside the pinned view.
#[derive(Debug, Clone, Default)]
struct FlowView {
    pan: Option<(i32, i32)>,
    /// Selected node id at the last render (`None` outer =
    /// never rendered, so the first frame never resyncs).
    last_selected: Option<Option<String>>,
}

/// Host-owned pan state for every flowchart in one mod
/// surface (dock or one overlay), keyed by tree path.
/// Session-only, never persisted; a different mod in the
/// same surface starts from selection-follow again
/// ([`Self::set_owner`]).
#[derive(Debug, Clone, Default)]
pub struct FlowViews {
    views: HashMap<Vec<usize>, FlowView>,
    owner: Option<String>,
}

fn clamp_pan(pan: (i32, i32), graph: (i32, i32), area: (i32, i32)) -> (i32, i32) {
    (
        pan.0.clamp(0, (graph.0 - area.0).max(0)),
        pan.1.clamp(0, (graph.1 - area.1).max(0)),
    )
}

impl FlowViews {
    /// Name the mod this surface shows; a change drops
    /// every pinned pan (same tree path, different mod).
    pub fn set_owner(&mut self, owner: &str) {
        if self.owner.as_deref() != Some(owner) {
            self.views.clear();
            self.owner = Some(owner.to_string());
        }
    }

    fn view_mut(&mut self, key: &[usize]) -> &mut FlowView {
        // Paths are few (one per flowchart node); cap so a
        // mod reshaping its tree forever cannot grow this.
        if self.views.len() >= 32 && !self.views.contains_key(key) {
            self.views.clear();
        }
        self.views.entry(key.to_vec()).or_default()
    }

    /// Pin `key` to `pan`, clamped to the graph bounds:
    /// no lost-in-empty-space.
    pub fn set_pan(&mut self, key: &[usize], pan: (i32, i32), graph: (i32, i32), area: (i32, i32)) {
        self.view_mut(key).pan = Some(clamp_pan(pan, graph, area));
    }

    /// Back to selection-follow (double-click reset).
    pub fn reset(&mut self, key: &[usize]) {
        if let Some(v) = self.views.get_mut(key) {
            v.pan = None;
        }
    }

    /// Wheel over the graph: move the offset by
    /// (`dx`, `dy`) cells, clamped. A wheel that cannot
    /// move a following view (already at the bound) does
    /// not pin it, so selection-follow survives.
    pub fn wheel(&mut self, hit: &FlowHit, area: (i32, i32), dx: i32, dy: i32) {
        let want = clamp_pan((hit.offset.0 + dx, hit.offset.1 + dy), hit.graph, area);
        let view = self.view_mut(&hit.key);
        if want != hit.offset || view.pan.is_some() {
            view.pan = Some(want);
        }
    }

    /// Pinned pan for `key`, if any (tests / status).
    pub fn pan(&self, key: &[usize]) -> Option<(i32, i32)> {
        self.views.get(key).and_then(|v| v.pan)
    }
}

struct FlowDrag {
    key: Vec<usize>,
    rect: Rect,
    graph: (i32, i32),
    start: (u16, u16),
    start_offset: (i32, i32),
    moved: bool,
    action: Option<String>,
}

/// What a flowchart press released as (refs #774).
#[derive(Debug, Clone, PartialEq)]
pub enum FlowUp {
    /// No flowchart press was in flight.
    None,
    /// Released within the click threshold: dispatch
    /// `action` (a node click) or nothing (empty graph).
    Click {
        anchor: (u16, u16),
        action: Option<String>,
    },
    /// Dragged past the threshold and panned: the release
    /// is not a click and not a text selection.
    Panned,
}

/// Host mouse state for flowchart drags on one surface:
/// press / drag / release + double-click-on-empty reset.
/// The dock and overlay hosts each own one; dispatch of a
/// landed node click stays with the host (its existing
/// button path), this only decides click vs pan.
#[derive(Default)]
pub struct FlowMouse {
    drag: Option<FlowDrag>,
    last_empty: Option<(Vec<usize>, (u16, u16), Instant)>,
    /// Second press of a double-click just reset the view:
    /// its release must not click whatever node the reset
    /// moved under the pointer.
    reset_press: bool,
}

impl FlowMouse {
    pub fn active(&self) -> bool {
        self.drag.is_some() || self.reset_press
    }

    pub fn clear(&mut self) {
        self.drag = None;
        self.reset_press = false;
    }

    /// Press at (`x`, `y`): true when it landed on a
    /// flowchart viewport (drag armed, or a double-click
    /// on empty graph just reset the view). The host's
    /// normal press handling (focus, pressed paint) still
    /// runs either way.
    pub fn down(
        &mut self,
        views: &mut FlowViews,
        hitboxes: &[Hitbox],
        x: u16,
        y: u16,
        now: Instant,
    ) -> bool {
        let Some(hitbox) = crate::render::flow_at(hitboxes, x, y) else {
            self.drag = None;
            return false;
        };
        let hit = hitbox.flow.clone().expect("flow_at filters");
        let rect = hitbox.rect;
        let action = action_at(hitboxes, x, y)
            .filter(|a| !a.is_empty())
            .map(str::to_string);
        // Double-click empty graph = reset to selection.
        // The second press arms no drag: the view jumps to
        // follow, and panning needs a fresh press.
        if action.is_none() {
            if let Some((key, (lx, ly), at)) = &self.last_empty {
                if *key == hit.key
                    && lx.abs_diff(x) <= 2
                    && ly.abs_diff(y) <= 2
                    && now.duration_since(*at) <= Duration::from_millis(400)
                {
                    views.reset(&hit.key);
                    self.last_empty = None;
                    self.drag = None;
                    self.reset_press = true;
                    return true;
                }
            }
        }
        self.drag = Some(FlowDrag {
            key: hit.key,
            rect,
            graph: hit.graph,
            start: (x, y),
            start_offset: hit.offset,
            moved: false,
            action,
        });
        true
    }

    /// Drag to (`x`, `y`): true once past the 1-cell
    /// click threshold, panning so the graph follows the
    /// pointer (drag right = view moves left), clamped.
    pub fn drag(&mut self, views: &mut FlowViews, x: u16, y: u16) -> bool {
        if self.reset_press {
            // Held after a double-click reset: swallow the
            // drag, panning needs a fresh press.
            return true;
        }
        let Some(d) = &mut self.drag else {
            return false;
        };
        let dx = i32::from(x) - i32::from(d.start.0);
        let dy = i32::from(y) - i32::from(d.start.1);
        if !d.moved && dx.abs() <= 1 && dy.abs() <= 1 {
            return false;
        }
        d.moved = true;
        let pan = (d.start_offset.0 - dx, d.start_offset.1 - dy);
        let (key, graph) = (d.key.clone(), d.graph);
        let area = (i32::from(d.rect.width), i32::from(d.rect.height));
        views.set_pan(&key, pan, graph, area);
        true
    }

    /// Release at (`x`, `y`): click (within threshold) or
    /// panned. An empty-graph click arms double-click
    /// reset for the next press.
    pub fn up(&mut self, _x: u16, _y: u16, now: Instant) -> FlowUp {
        if self.reset_press {
            self.reset_press = false;
            return FlowUp::Panned;
        }
        let Some(d) = self.drag.take() else {
            return FlowUp::None;
        };
        if d.moved {
            return FlowUp::Panned;
        }
        if d.action.is_none() {
            self.last_empty = Some((d.key.clone(), d.start, now));
        }
        FlowUp::Click {
            anchor: d.start,
            action: d.action,
        }
    }

    /// Wheel at (`x`, `y`) by (`dx`, `dy`) offset cells:
    /// true when a flowchart viewport took it (the host
    /// must not also scroll whatever is underneath).
    pub fn wheel(
        &mut self,
        views: &mut FlowViews,
        hitboxes: &[Hitbox],
        x: u16,
        y: u16,
        dx: i32,
        dy: i32,
    ) -> bool {
        let Some(hitbox) = crate::render::flow_at(hitboxes, x, y) else {
            return false;
        };
        let hit = hitbox.flow.clone().expect("flow_at filters");
        let area = (
            i32::from(hitbox.rect.width),
            i32::from(hitbox.rect.height),
        );
        views.wheel(&hit, area, dx, dy);
        true
    }
}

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
    /// Per edge: loop/back edge (refs #848) — excluded
    /// from layer depth, drawn as a side return.
    back: Vec<bool>,
    /// Side-return lane per back edge (edge order).
    lane: Vec<usize>,
    /// Label zone width inside the side-return gutter,
    /// left of lanes (gutter width is folded into
    /// `width` and box x offsets).
    label_w: i32,
}

/// Side-return label (refs #848): the edge label plus a
/// return mark, or the mark alone when unlabelled.
fn back_label(label: &str, ascii: bool) -> String {
    let label = clean(label);
    match (label.is_empty(), ascii) {
        (true, true) => "<-".to_string(),
        (true, false) => "\u{21a9}".to_string(),
        (false, true) => format!("{label} <-"),
        (false, false) => format!("{label} \u{21a9}"),
    }
}

/// Cells reserved for a side-return label: the wider
/// ascii form, capped, so toggling ascii never relayouts.
fn back_label_cells(label: &str) -> i32 {
    text_cells(&back_label(label, true)).min(14)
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
            back: Vec::new(),
            lane: Vec::new(),
            label_w: 0,
        };
    }
    // Layered layout: longest-path depth over forward
    // edges only (same rule as
    // mods/causal-graph/flowchart.js, refs #848). A DFS
    // from indegree-zero roots first (then remaining
    // nodes in order) marks edges into a node still on
    // the DFS stack as loop/back edges; those never push
    // their target deeper, so a retry loop cannot strand
    // the first node above empty layers. Acyclic graphs
    // get exactly the old layout.
    let index: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let ends: Vec<(usize, usize)> = edges
        .iter()
        .map(|e| (index[e.from.as_str()], index[e.to.as_str()]))
        .collect();
    let mut back = vec![false; edges.len()];
    {
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
        let mut indegree = vec![0usize; nodes.len()];
        for (ei, &(a, b)) in ends.iter().enumerate() {
            adj[a].push(ei);
            if a != b {
                indegree[b] += 1;
            }
        }
        // 0 = unseen, 1 = on DFS stack, 2 = done.
        let mut state = vec![0u8; nodes.len()];
        let roots: Vec<usize> = (0..nodes.len())
            .filter(|&i| indegree[i] == 0)
            .chain((0..nodes.len()).filter(|&i| indegree[i] > 0))
            .collect();
        for root in roots {
            if state[root] != 0 {
                continue;
            }
            state[root] = 1;
            let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
            while let Some(&(u, next)) = stack.last() {
                if next >= adj[u].len() {
                    state[u] = 2;
                    stack.pop();
                    continue;
                }
                stack.last_mut().expect("stack top").1 += 1;
                let ei = adj[u][next];
                let v = ends[ei].1;
                if v == u || state[v] == 1 {
                    back[ei] = true;
                } else if state[v] == 0 {
                    state[v] = 1;
                    stack.push((v, 0));
                }
            }
        }
    }
    let mut depth = vec![0usize; nodes.len()];
    for _ in 0..nodes.len() {
        let mut moved = false;
        for (ei, &(a, b)) in ends.iter().enumerate() {
            if back[ei] {
                continue;
            }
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
    // Any edge still not pointing down a layer (cross
    // edge into an earlier layer) also draws as a side
    // return instead of vanishing or pointing up.
    for (ei, &(a, b)) in ends.iter().enumerate() {
        if depth[b] <= depth[a] {
            back[ei] = true;
        }
    }
    let mut lane = vec![usize::MAX; edges.len()];
    let mut lanes = 0usize;
    let mut label_w = 0i32;
    for (ei, e) in edges.iter().enumerate() {
        if back[ei] {
            lane[ei] = lanes;
            lanes += 1;
            label_w = label_w.max(back_label_cells(&e.label));
        }
    }
    let gutter = if lanes > 0 {
        label_w + 2 + 2 * lanes as i32
    } else {
        0
    };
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
        let fit_w = (area_w - gutter - GAP_X * (widest - 1)) / widest;
        if fit_w >= MIN_BOX_W {
            box_w = box_w.min(fit_w);
        }
    }
    if area_w > 0 {
        box_w = box_w.min((area_w - gutter).max(8));
    }
    let box_h = if nodes.iter().any(|n| !clean(&n.summary).is_empty()) {
        4
    } else {
        3
    };
    let layer_w =
        |row: &[usize]| -> i32 { row.len() as i32 * box_w + GAP_X * (row.len() as i32 - 1).max(0) };
    let width = layers.iter().map(|r| layer_w(r)).max().unwrap_or(0) + gutter;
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
        let mut x = gutter + (width - gutter - layer_w(row)) / 2;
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
        back,
        lane,
        label_w,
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
    path: &[usize],
    views: &mut FlowViews,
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
    // graph; no selection = top-left. A manual pan (drag /
    // wheel, refs #774) pins the offset instead, until a
    // selection change lands outside the pinned view —
    // then follow resyncs (j/k after panning away) — or
    // double-click resets. Selecting a node already
    // visible in the pinned view never jumps it.
    let (area_w, area_h) = (i32::from(area.width), i32::from(area.height));
    let sel = lay.nodes.iter().position(|n| n.selected);
    let follow = match sel {
        Some(i) => {
            let b = lay.boxes[i];
            clamp_pan(
                (b.cx() - area_w / 2, b.y + b.h / 2 - area_h / 2),
                (lay.width, lay.height),
                (area_w, area_h),
            )
        }
        None => (0, 0),
    };
    let sel_id = sel.map(|i| lay.nodes[i].id.clone());
    let view = views.view_mut(path);
    if let Some(last) = &view.last_selected {
        if *last != sel_id {
            if let (Some(pan), Some(i)) = (view.pan, sel) {
                let b = lay.boxes[i];
                let visible = b.x >= pan.0
                    && b.y >= pan.1
                    && b.x + b.w <= pan.0 + area_w
                    && b.y + b.h <= pan.1 + area_h;
                if !visible {
                    view.pan = None;
                }
            }
        }
    }
    view.last_selected = Some(sel_id);
    if let Some(pan) = view.pan {
        view.pan = Some(clamp_pan(pan, (lay.width, lay.height), (area_w, area_h)));
    }
    let (off_x, off_y) = view.pan.unwrap_or(follow);
    // Viewport hitbox first (node click rects paint on
    // top): the host mouse handler pans/wheels/resets
    // from this, whatever mod authored the graph.
    hitboxes.push(Hitbox::flow(
        area,
        FlowHit {
            key: path.to_vec(),
            graph: (lay.width, lay.height),
            offset: (off_x, off_y),
        },
    ));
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
    // Side-return arrowheads/junctions on box borders
    // (refs #848), painted after the boxes like `arrows`.
    let mut side_marks: Vec<(i32, i32, Style, char)> = Vec::new();
    for (ei, e) in lay.edges.iter().enumerate() {
        let a = lay.boxes[index[e.from.as_str()]];
        let b = lay.boxes[index[e.to.as_str()]];
        if lay.back[ei] {
            // Loop/back edge: out the source's left side,
            // up its gutter lane, into the target's left
            // side, label in the gutter (refs #848).
            let lane_x = lay.label_w + 1 + 2 * lay.lane[ei] as i32;
            let (sy, ty) = (a.y + a.h / 2, b.y + b.h / 2);
            let seg = |lines: &mut HashMap<(i32, i32), u8>, x: i32, y: i32, bits: u8| {
                *lines.entry((x, y)).or_insert(0) |= bits;
            };
            for y in ty..=sy {
                let mut bits = 0;
                if y > ty {
                    bits |= N;
                }
                if y < sy {
                    bits |= S;
                }
                seg(&mut lines, lane_x, y, bits);
            }
            for (row, edge_x) in [(sy, a.x), (ty, b.x)] {
                for x in lane_x..edge_x {
                    let mut bits = E;
                    if x > lane_x {
                        bits |= W;
                    }
                    seg(&mut lines, x, row, bits);
                }
            }
            let target = &lay.nodes[index[e.to.as_str()]];
            let style = Style::default().fg(status_color(if e.status.is_empty() {
                &target.status
            } else {
                &e.status
            }));
            side_marks.push((
                b.x,
                ty,
                Style::default().fg(status_color(&target.status)),
                if ascii { '>' } else { '\u{25b6}' },
            ));
            let src = &lay.nodes[index[e.from.as_str()]];
            side_marks.push((
                a.x,
                sy,
                Style::default().fg(status_color(&src.status)),
                if ascii { '+' } else { '\u{2524}' },
            ));
            let text = fit(&back_label(&e.label, ascii), lay.label_w, ascii);
            let lx = (lay.label_w - text_cells(&text)).max(0);
            labels.push((lx, (sy + ty) / 2, text, style));
            continue;
        }
        let (x1, y1) = (a.cx(), a.y + a.h - 1);
        let (x2, y2) = (b.cx(), b.y);
        if y2 <= y1 {
            continue; // cannot happen: non-back points down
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
    for (x, y, style, glyph) in &side_marks {
        put(frame, *x, *y, *glyph, *style);
    }
    for (ei, e) in lay.edges.iter().enumerate() {
        if lay.back[ei] {
            continue;
        }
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
    // Grab hint (refs #774), footer-left, only when the
    // graph overflows the area and panning can do
    // something; a graph that fits needs no hint and
    // space is expensive. Truncated before the marks.
    if !marks.is_empty() && area_h >= 6 && area_w >= 24 {
        let hint = if ascii {
            "drag/wheel pan"
        } else {
            "drag pan \u{b7} wheel \u{b7} 2\u{d7}click reset"
        };
        let room = (area_w - marks.chars().count() as i32 - 1).max(0) as usize;
        frame.buffer_mut().set_stringn(
            area.x,
            area.y + area.height - 1,
            hint,
            room,
            dim,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::render_styled_with_images_flow;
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
        // Every node is a click rect dispatching its action,
        // plus the viewport hitbox for mouse pan (#774).
        assert_eq!(hb.iter().filter(|h| !h.action.is_empty()).count(), 5, "{hb:?}");
        assert_eq!(hb.iter().filter(|h| h.flow.is_some()).count(), 1, "{hb:?}");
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

    /// 30-node synthetic graph, 5 wide x 6 layers: wider
    /// and taller than an 80x20 area (refs #774 fixture).
    fn big(selected: usize) -> UiNode {
        let nodes: Vec<FlowNode> = (0..30)
            .map(|i| {
                let mut n = FlowNode::new(format!("n{i}"), format!("Step {i}"))
                    .status("ok")
                    .action(format!("pick:n{i}"));
                n.selected = i == selected;
                n
            })
            .collect();
        let edges: Vec<FlowEdge> = (0..25)
            .map(|i| FlowEdge::new(format!("n{i}"), format!("n{}", i + 5)))
            .collect();
        flowchart(nodes, edges)
    }

    fn draw_views(
        tree: &UiNode,
        w: u16,
        h: u16,
        views: &mut FlowViews,
    ) -> (String, Vec<Hitbox>) {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        let mut hb = Vec::new();
        term.draw(|f| {
            render_styled_with_images_flow(
                f,
                f.area(),
                tree,
                &mut hb,
                &PaneStyle::default(),
                &|_, _, _, _| None,
                views,
            )
        })
        .unwrap();
        let buf = term.backend().buffer().clone();
        let mut text = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                text.push_str(buf[(x, y)].symbol());
            }
            text.push('\n');
        }
        (text, hb)
    }

    fn offset_of(hb: &[Hitbox]) -> (i32, i32) {
        hb.iter()
            .find_map(|h| h.flow.as_ref().map(|f| f.offset))
            .expect("flowchart viewport hitbox")
    }

    /// Synthetic loop fixture (refs #848): start ->
    /// check -> decision -retry-> check, staggered
    /// branch rows below. The retry back edge must not
    /// inflate layers: start sits directly above check,
    /// height is forward layers only, and the loop draws
    /// as a labelled side return.
    fn loop_fixture() -> UiNode {
        let mut decision = FlowNode::new("decision", "Fix or stop?")
            .status("unknown")
            .action("pick:decision");
        decision.decision = true;
        flowchart(
            vec![
                FlowNode::new("start", "Collect inputs")
                    .status("ok")
                    .action("pick:start"),
                FlowNode::new("check", "Preflight check")
                    .status("ok")
                    .action("pick:check"),
                decision,
                FlowNode::new("left", "Branch left")
                    .status("ok")
                    .action("pick:left"),
                FlowNode::new("right", "Branch right")
                    .status("ok")
                    .action("pick:right"),
                FlowNode::new("leaf-l", "Leaf left")
                    .status("ok")
                    .action("pick:leaf-l"),
                FlowNode::new("leaf-r", "Leaf right")
                    .status("ok")
                    .action("pick:leaf-r"),
            ],
            vec![
                FlowEdge::new("start", "check"),
                FlowEdge::new("check", "decision"),
                FlowEdge::new("decision", "check").label("retry"),
                FlowEdge::new("decision", "left").label("yes"),
                FlowEdge::new("decision", "right").label("no"),
                FlowEdge::new("left", "leaf-l"),
                FlowEdge::new("right", "leaf-r"),
            ],
        )
    }

    #[test]
    fn loop_back_edge_no_layer_inflation_848() {
        let tree = loop_fixture();
        let lay = layout(&tree, 100);
        // Forward layers only: 5 layers x 3-row boxes +
        // 4 gaps of 2 = 23, no empty loop layers.
        assert_eq!(lay.height, 23, "forward height only");
        assert_eq!(lay.boxes[0].y, 0, "start at top");
        assert_eq!(lay.boxes[1].y, 5, "check directly below start");
        assert_eq!(lay.boxes[2].y, 10, "decision below check");
        assert_eq!(lay.back.iter().filter(|b| **b).count(), 1);
        assert!(lay.boxes.iter().map(|b| b.x).min().unwrap() >= 10,
                "side-return gutter reserved");
        // Acyclic sample keeps the old layout: no gutter.
        let plain = layout(&sample(), 100);
        assert_eq!(plain.label_w, 0, "acyclic: no gutter");
        assert!(plain.back.iter().all(|b| !b));
        for w in [60u16, 80, 100] {
            let (text, hb, _t) = draw(&tree, w, 30, &PaneStyle::default());
            for line in text.lines() {
                assert!(line.chars().count() <= w as usize, "{w}: {line:?}");
            }
            assert!(text.contains("Collect inputs"), "{w}:\n{text}");
            assert!(text.contains("Preflight check"), "{w}:\n{text}");
            assert!(text.contains("retry"), "loop label {w}:\n{text}");
            assert!(text.contains('\u{21a9}'), "return mark {w}:\n{text}");
            assert!(text.contains('\u{25b6}'), "side arrowhead {w}:\n{text}");
            assert_eq!(
                hb.iter().filter(|h| !h.action.is_empty()).count(),
                7,
                "clicks unchanged {w}"
            );
        }
        // Ascii icons: return mark degrades, no unicode.
        let pane = PaneStyle {
            ascii: true,
            ..Default::default()
        };
        let (text, _hb, _t) = draw(&tree, 100, 30, &pane);
        assert!(text.contains("retry <-"), "ascii return:\n{text}");
        assert!(!text.contains('\u{21a9}'), "ascii clean:\n{text}");
    }

    #[test]
    fn mouse_wheel_drag_double_click_and_clamp_774() {
        let mut views = FlowViews::default();
        let mut mouse = FlowMouse::default();
        let now = Instant::now();
        let (text, hb) = draw_views(&big(0), 80, 20, &mut views);
        assert!(text.contains("drag pan"), "grab hint:\n{text}");
        assert_eq!(offset_of(&hb), (0, 0));
        // Wheel down pins a manual pan; indicators follow.
        assert!(mouse.wheel(&mut views, &hb, 40, 10, 0, 3));
        let (text, hb) = draw_views(&big(0), 80, 20, &mut views);
        assert_eq!(offset_of(&hb), (0, 3));
        assert!(text.contains('\u{2191}'), "more above:\n{text}");
        assert!(text.contains('\u{2193}'), "more below:\n{text}");
        // Shift+wheel pans sideways, clamped at the bound.
        assert!(mouse.wheel(&mut views, &hb, 40, 10, 600, 0));
        let (_text, hb) = draw_views(&big(0), 80, 20, &mut views);
        let graph = hb.iter().find_map(|h| h.flow.as_ref().map(|f| f.graph)).unwrap();
        assert_eq!(offset_of(&hb).0, graph.0 - 80, "clamped right");
        // Drag from empty graph pans both axes back.
        assert!(mouse.down(&mut views, &hb, 70, 15, now));
        assert!(mouse.drag(&mut views, 75, 17));
        assert_eq!(mouse.up(75, 17, now), FlowUp::Panned);
        let (_text, hb) = draw_views(&big(0), 80, 20, &mut views);
        assert_eq!(offset_of(&hb), (graph.0 - 80 - 5, 1));
        // Double-click empty resets to selection-follow.
        assert!(mouse.down(&mut views, &hb, 2, 17, now));
        assert!(matches!(
            mouse.up(2, 17, now),
            FlowUp::Click { action: None, .. }
        ));
        let (_text, hb) = draw_views(&big(0), 80, 20, &mut views);
        assert!(mouse.down(
            &mut views,
            &hb,
            2,
            17,
            now + Duration::from_millis(200)
        ));
        // The reset press's release is consumed, never a
        // click on whatever the reset moved under it.
        assert_eq!(mouse.up(2, 17, now), FlowUp::Panned);
        let (text, hb) = draw_views(&big(0), 80, 20, &mut views);
        assert_eq!(offset_of(&hb), (0, 0), "reset to selection");
        assert!(text.contains("Step 0"), "{text}");
        assert_eq!(views.pan(&[]), None);
    }

    #[test]
    fn mouse_click_threshold_and_selection_resync_774() {
        let mut views = FlowViews::default();
        let mut mouse = FlowMouse::default();
        let now = Instant::now();
        let (_text, hb) = draw_views(&big(0), 80, 20, &mut views);
        // Press on Step 6's box, drift 1 cell: still a click.
        let node = hb.iter().find(|h| h.action == "pick:n6").unwrap().rect;
        let (cx, cy) = (node.x + 2, node.y + 1);
        assert!(mouse.down(&mut views, &hb, cx, cy, now));
        assert!(!mouse.drag(&mut views, cx + 1, cy));
        assert_eq!(
            mouse.up(cx + 1, cy, now),
            FlowUp::Click {
                anchor: (cx, cy),
                action: Some("pick:n6".to_string())
            }
        );
        // Drag starting on the node past the threshold pans
        // and the release is not a click.
        assert!(mouse.down(&mut views, &hb, cx, cy, now));
        assert!(mouse.drag(&mut views, cx - 4, cy - 4));
        assert_eq!(mouse.up(cx - 4, cy - 4, now), FlowUp::Panned);
        let (_text, hb) = draw_views(&big(0), 80, 20, &mut views);
        assert_eq!(offset_of(&hb), (4, 4));
        // Selecting a node visible in the pinned view keeps
        // the pan (no jump on click-select).
        let (text, hb) = draw_views(&big(6), 80, 20, &mut views);
        assert_eq!(offset_of(&hb), (4, 4), "visible select keeps pan");
        assert!(text.contains("Step 6"), "{text}");
        // j/k to a node outside the pinned view resyncs to
        // selection-follow.
        let (text, hb) = draw_views(&big(29), 80, 20, &mut views);
        assert!(text.contains("Step 29"), "resynced:\n{text}");
        assert_eq!(views.pan(&[]), None);
        let _ = hb;
    }

    #[test]
    fn mouse_pan_widths_60_80_100_774() {
        for w in [60u16, 80, 100] {
            let mut views = FlowViews::default();
            let mut mouse = FlowMouse::default();
            let (text, hb) = draw_views(&big(0), w, 20, &mut views);
            for line in text.lines() {
                assert!(line.chars().count() <= w as usize, "{w}: {line:?}");
            }
            assert!(mouse.wheel(&mut views, &hb, 5, 5, 6, 3));
            let (text, hb) = draw_views(&big(0), w, 20, &mut views);
            let graph =
                hb.iter().find_map(|h| h.flow.as_ref().map(|f| f.graph)).unwrap();
            assert_eq!(
                offset_of(&hb),
                ((graph.0 - i32::from(w)).clamp(0, 6), 3),
                "{w} cols pan"
            );
            for line in text.lines() {
                assert!(line.chars().count() <= w as usize, "{w}: {line:?}");
            }
        }
        // A graph that fits shows no grab hint.
        let mut views = FlowViews::default();
        let (text, _hb) = draw_views(&sample(), 100, 24, &mut views);
        assert!(!text.contains("drag pan"), "fits, no hint:\n{text}");
    }

    #[test]
    fn wheel_area_hitbox_and_action_skip_774() {
        // A wheel area (step list) beside the graph: wheel
        // resolves to its action there, click dispatch
        // skips both wheel and viewport hitboxes.
        let mut steps = crate::div(vec![crate::text("step rows")]);
        steps.wheel_up = Some("steps_up".to_string());
        steps.wheel_down = Some("steps_down".to_string());
        let tree = crate::v_flex(vec![steps, big(0)]);
        let mut views = FlowViews::default();
        let (_text, hb) = draw_views(&tree, 80, 24, &mut views);
        assert_eq!(
            crate::render::wheel_at(&hb, 2, 0, true),
            Some("steps_down")
        );
        assert_eq!(
            crate::render::wheel_at(&hb, 2, 0, false),
            Some("steps_up")
        );
        assert_eq!(crate::action_at(&hb, 2, 0), None);
        // Empty graph area: no click action, but a viewport.
        assert!(crate::render::flow_at(&hb, 2, 10).is_some());
    }
}
