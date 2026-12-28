//! Layout domain: pane tree, tab state, stack geometry,
//! dock/sidebar layout state and pane geometry.
//!
//! Principle: Layout (primary), Don't limit the user (secondary).
//! Class: identity.
//! Boundary: pane tree, tab as pin-or-layout, stack and float geometry; any split, refused honestly below minimum size.
//! Stock upstream: works — rtui layout model over upstream terminals.

use crate::{
    config, exit_space_stack, hc, space_member_indices, terminal_row_text,
    terminal_space_id, visible_panes, pane_rects, App, FocusPane,
};
use ratatui::layout::{Constraint, Direction, Layout};

/// Spatial focus direction (#163 prefix+h/j/k/l).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusDir { Left, Down, Up, Right }

/// Split direction (#78 prefix+v / -).
/// Vertical = side by side (a row), Horizontal = stacked
/// (a column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SplitDir {
    Vertical,
    Horizontal,
}

/// Layout tree for one tab (#293/#723): a leaf is a
/// terminal address; Row/Column children carry weight
/// shares of their parent; a Stack node holds 2+ panes
/// with one active/expanded pane, anywhere a leaf can
/// sit except inside another Stack (multi-stack: a tab
/// may hold several Stack nodes beside split panes).
/// `split(target, dir, new)` reuses a same-axis parent
/// (insert after target, new pane takes half the
/// target's share), wraps the target in a new container
/// otherwise, and splits beside the whole Stack when
/// the target lives in one; `remove` returns the share
/// to the previous neighbor (else next) and collapses
/// single-child containers and one-pane stacks. No
/// pane-count limit. Adapted to cells: weights become
/// rects in `rects` (a Stack contributes its active
/// pane's rect; collapsed title rows are render state).
/// `App.split` is `None` for a single pane, `Some(tree)`
/// for 2+ panes. Tab == pin == layout: one tree.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PaneTree {
    Leaf(String),
    Row(Vec<(f32, PaneTree)>),
    Column(Vec<(f32, PaneTree)>),
    /// Stacked panes in display order + the active
    /// (expanded) pane address. Invariant: 2+ unique
    /// panes, active is one of them.
    Stack(Vec<String>, String),
}

/// How much of a tab tree is stacked (refs #723):
/// drives the stack icon (filled/half/outline).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StackState {
    /// No Stack node: split only (or one plain pane).
    None,
    /// Some Stack node, but not the whole tab.
    Partial,
    /// The whole tab is one root Stack.
    All,
}

impl PaneTree {
    pub(crate) fn leaf(address: &str) -> Self {
        PaneTree::Leaf(address.to_string())
    }
    /// Two-pane tree: target first, new pane beside/below.
    pub(crate) fn pair(target: &str, dir: SplitDir, new: &str) -> Self {
        let children = vec![
            (0.5, PaneTree::leaf(target)),
            (0.5, PaneTree::leaf(new)),
        ];
        match dir {
            SplitDir::Vertical => PaneTree::Row(children),
            SplitDir::Horizontal => PaneTree::Column(children),
        }
    }
    /// Stack node from panes + active (refs #723).
    /// Dedupes preserving order; a single surviving pane
    /// collapses to a leaf, none to None — the Stack
    /// invariant (2+ unique, active inside) always holds.
    pub(crate) fn stack(panes: Vec<String>, active: &str) -> Option<Self> {
        let mut uniq: Vec<String> = Vec::new();
        for p in panes {
            if !p.trim().is_empty() && !uniq.contains(&p) {
                uniq.push(p);
            }
        }
        match uniq.len() {
            0 => None,
            1 => Some(PaneTree::Leaf(uniq.remove(0))),
            _ => {
                let active = if uniq.iter().any(|p| p == active) {
                    active.to_string()
                } else {
                    uniq[0].clone()
                };
                Some(PaneTree::Stack(uniq, active))
            }
        }
    }
    pub(crate) fn terminals(&self) -> Vec<String> {
        match self {
            PaneTree::Leaf(a) => vec![a.clone()],
            PaneTree::Row(children) | PaneTree::Column(children) => {
                children.iter().flat_map(|(_, c)| c.terminals()).collect()
            }
            PaneTree::Stack(panes, _) => panes.clone(),
        }
    }
    /// Panes with a visible rect: plain leaves plus each
    /// Stack's active pane, in tree order (refs #723).
    /// Collapsed stack panes keep title rows only and are
    /// never resized to one row in hc.
    pub(crate) fn visible_terminals(&self) -> Vec<String> {
        match self {
            PaneTree::Leaf(a) => vec![a.clone()],
            PaneTree::Row(children) | PaneTree::Column(children) => children
                .iter()
                .flat_map(|(_, c)| c.visible_terminals())
                .collect(),
            PaneTree::Stack(_, active) => vec![active.clone()],
        }
    }
    pub(crate) fn pane_count(&self) -> usize {
        match self {
            PaneTree::Leaf(_) => 1,
            PaneTree::Row(children) | PaneTree::Column(children) => {
                children.iter().map(|(_, c)| c.pane_count()).sum()
            }
            PaneTree::Stack(panes, _) => panes.len(),
        }
    }
    pub(crate) fn contains(&self, address: &str) -> bool {
        match self {
            PaneTree::Leaf(a) => a == address,
            PaneTree::Row(children) | PaneTree::Column(children) => {
                children.iter().any(|(_, c)| c.contains(address))
            }
            PaneTree::Stack(panes, _) => panes.iter().any(|p| p == address),
        }
    }
    /// Any Stack node in this tree (refs #723).
    pub(crate) fn has_stack(&self) -> bool {
        match self {
            PaneTree::Stack(..) => true,
            PaneTree::Leaf(_) => false,
            PaneTree::Row(children) | PaneTree::Column(children) => {
                children.iter().any(|(_, c)| c.has_stack())
            }
        }
    }
    pub(crate) fn stack_state(&self) -> StackState {
        match self {
            PaneTree::Stack(..) => StackState::All,
            _ if self.has_stack() => StackState::Partial,
            _ => StackState::None,
        }
    }
    /// The Stack node holding `address`: its panes +
    /// active pane. None for a plain leaf / absent pane.
    pub(crate) fn stack_for(&self, address: &str) -> Option<(&[String], &str)> {
        match self {
            PaneTree::Stack(panes, active) => panes
                .iter()
                .any(|p| p == address)
                .then_some((panes.as_slice(), active.as_str())),
            PaneTree::Leaf(_) => None,
            PaneTree::Row(children) | PaneTree::Column(children) => {
                children.iter().find_map(|(_, c)| c.stack_for(address))
            }
        }
    }
    /// Expand `address` in its Stack (refs #723): the
    /// focused pane of a stack is its active pane.
    /// False when address is not in any Stack.
    pub(crate) fn set_stack_active(&mut self, address: &str) -> bool {
        match self {
            PaneTree::Stack(panes, active) => {
                if panes.iter().any(|p| p == address) {
                    *active = address.to_string();
                    true
                } else {
                    false
                }
            }
            PaneTree::Leaf(_) => false,
            PaneTree::Row(children) | PaneTree::Column(children) => {
                children.iter_mut().any(|(_, c)| c.set_stack_active(address))
            }
        }
    }
    pub(crate) fn to_json(&self) -> serde_json::Value {
        match self {
            PaneTree::Leaf(a) => serde_json::json!({"leaf": a}),
            PaneTree::Row(c) => serde_json::json!({"row": c.iter().map(|(r, t)| serde_json::json!([r, t.to_json()])).collect::<Vec<_>>()}),
            PaneTree::Column(c) => serde_json::json!({"col": c.iter().map(|(r, t)| serde_json::json!([r, t.to_json()])).collect::<Vec<_>>()}),
            PaneTree::Stack(panes, active) => {
                serde_json::json!({"stack": {"panes": panes, "active": active}})
            }
        }
    }
    pub(crate) fn from_json(v: &serde_json::Value) -> Option<PaneTree> {
        if let Some(a) = v.get("leaf").and_then(|x| x.as_str()) {
            return Some(PaneTree::leaf(a));
        }
        if let Some(stack) = v.get("stack") {
            let panes: Vec<String> = stack
                .get("panes")?
                .as_array()?
                .iter()
                .map(|p| p.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()?;
            let active = stack.get("active").and_then(|x| x.as_str())?;
            // Strict on disk: a malformed stack (under 2
            // panes, duplicates, active outside) rejects
            // the tree instead of silently repairing it.
            let tree = PaneTree::stack(panes.clone(), active)?;
            return match &tree {
                PaneTree::Stack(p, a) if *p == panes && a == active => Some(tree),
                _ => None,
            };
        }
        for (key, row) in [("row", true), ("col", false)] {
            if let Some(children) = v.get(key).and_then(|x| x.as_array()) {
                let mut out = Vec::new();
                for c in children {
                    let ratio = c.get(0).and_then(|x| x.as_f64()).unwrap_or(0.5) as f32;
                    out.push((ratio, PaneTree::from_json(c.get(1)?)?));
                }
                if out.len() >= 2 {
                    return Some(if row { PaneTree::Row(out) } else { PaneTree::Column(out) });
                }
                return None;
            }
        }
        None
    }
    /// Rename a leaf in place (refs #478: placeholder pane
    /// becomes the real terminal without moving in the tree).
    pub(crate) fn replace(&mut self, old: &str, new: &str) {
        match self {
            PaneTree::Leaf(a) => {
                if a == old {
                    *a = new.to_string();
                }
            }
            PaneTree::Row(children) | PaneTree::Column(children) => {
                for (_, c) in children {
                    c.replace(old, new);
                }
            }
            PaneTree::Stack(panes, active) => {
                for p in panes {
                    if p == old {
                        *p = new.to_string();
                    }
                }
                if active == old {
                    *active = new.to_string();
                }
            }
        }
    }
    /// Split `target` beside/below with `new` (upstream
    /// semantics, see type docs). False when target is not
    /// in this tree or `new` already is — never evicts.
    pub(crate) fn split(&mut self, target: &str, dir: SplitDir, new: &str) -> bool {
        if target == new || self.contains(new) || !self.contains(target) {
            return false;
        }
        let same_axis = matches!(
            (&*self, dir),
            (PaneTree::Row(_), SplitDir::Vertical)
                | (PaneTree::Column(_), SplitDir::Horizontal)
        );
        match self {
            PaneTree::Leaf(_) => {
                *self = PaneTree::pair(target, dir, new);
                true
            }
            PaneTree::Stack(..) => {
                // Split beside the whole stack (refs
                // #723): the stack stays intact, the new
                // pane lands beside/below it.
                let old = self.clone();
                let children = vec![(0.5, old), (0.5, PaneTree::leaf(new))];
                *self = match dir {
                    SplitDir::Vertical => PaneTree::Row(children),
                    SplitDir::Horizontal => PaneTree::Column(children),
                };
                true
            }
            PaneTree::Row(children) | PaneTree::Column(children) => {
                // Direct child is the target leaf, or the
                // Stack holding it (split beside the
                // whole stack, refs #723).
                if let Some(pos) = children.iter().position(|(_, c)| {
                    matches!(c, PaneTree::Leaf(a) if a == target)
                        || matches!(c, PaneTree::Stack(..) if c.contains(target))
                }) {
                    if same_axis {
                        // Reuse this parent: new pane takes
                        // half of the target's share.
                        let half = children[pos].0 / 2.0;
                        children[pos].0 = half;
                        children.insert(pos + 1, (half, PaneTree::leaf(new)));
                    } else {
                        // Wrap the target in a container
                        // along the new axis, share kept.
                        let (_, old) = children[pos].clone();
                        children[pos].1 = match dir {
                            SplitDir::Vertical => PaneTree::Row(vec![
                                (0.5, old),
                                (0.5, PaneTree::leaf(new)),
                            ]),
                            SplitDir::Horizontal => PaneTree::Column(vec![
                                (0.5, old),
                                (0.5, PaneTree::leaf(new)),
                            ]),
                        };
                    }
                    return true;
                }
                children
                    .iter_mut()
                    .any(|(_, c)| c.contains(target) && c.split(target, dir, new))
            }
        }
    }
    /// New stacked pane, focused-based (refs #723):
    /// `focused` inside a Stack joins that stack right
    /// after it; a plain focused leaf's slot becomes a
    /// new Stack [focused, new]. Either way `new` is
    /// expanded. The split around it always stays —
    /// creating a pane never destroys the layout.
    /// False when focused is absent or new already is.
    pub(crate) fn stack_new(&mut self, focused: &str, new: &str) -> bool {
        if focused == new || self.contains(new) || !self.contains(focused) {
            return false;
        }
        match self {
            PaneTree::Leaf(a) if a == focused => {
                *self = PaneTree::Stack(
                    vec![focused.to_string(), new.to_string()],
                    new.to_string(),
                );
                true
            }
            PaneTree::Stack(panes, active) => {
                let pos = panes.iter().position(|p| p == focused).unwrap();
                panes.insert(pos + 1, new.to_string());
                *active = new.to_string();
                true
            }
            PaneTree::Leaf(_) => false,
            PaneTree::Row(children) | PaneTree::Column(children) => {
                for (_, child) in children.iter_mut() {
                    if child.contains(focused) {
                        return child.stack_new(focused, new);
                    }
                }
                false
            }
        }
    }
    /// All panes into one root Stack (refs #723 stack
    /// toggle): order is tree order, `active` expands.
    /// Returns the previous tree for unstack-restore.
    /// None when already one root Stack or under 2 panes.
    pub(crate) fn stack_all(&mut self, active: &str) -> Option<PaneTree> {
        if matches!(self, PaneTree::Stack(..)) || self.pane_count() < 2 {
            return None;
        }
        let previous = self.clone();
        *self = PaneTree::stack(self.terminals(), active)?;
        Some(previous)
    }
    /// Unstack a root Stack (refs #723): restore the
    /// previous tree reconciled with panes added/closed
    /// while all-stacked — closed panes prune out,
    /// added panes land as column rows below the
    /// restored tree, existing weights/tree keep.
    /// Born-stacked (no restore tree) unstacks to a
    /// split column. Returns how it landed.
    pub(crate) fn unstack(&mut self, restore: Option<&PaneTree>) -> Option<UnstackKind> {
        let PaneTree::Stack(panes, _) = self.clone() else {
            return None;
        };
        if let Some(prev) = restore {
            let prev_panes = prev.terminals();
            let mut tree = prev.clone();
            for gone in prev_panes.iter().filter(|p| !panes.contains(p)) {
                tree = tree.without(gone).unwrap_or_else(|| PaneTree::leaf(&panes[0]));
            }
            let added: Vec<String> = panes.iter()
                .filter(|p| !prev_panes.contains(p)).cloned().collect();
            let exact = added.is_empty()
                && prev_panes.iter().all(|p| panes.contains(p));
            if added.is_empty() {
                *self = tree;
            } else if tree.pane_count() == 1 && prev_panes.iter().all(|p| !panes.contains(p)) {
                let n = panes.len() as f32;
                *self = PaneTree::Column(panes.iter()
                    .map(|p| (1.0 / n, PaneTree::leaf(p))).collect());
                return Some(UnstackKind::Column);
            } else {
                let kept = tree.pane_count() as f32;
                let total = panes.len() as f32;
                let mut rows = vec![(kept / total, tree)];
                rows.extend(added.iter()
                    .map(|p| (1.0 / total, PaneTree::leaf(p))));
                *self = PaneTree::Column(rows);
            }
            return Some(if exact { UnstackKind::Exact } else { UnstackKind::Reconciled });
        }
        let n = panes.len() as f32;
        *self = PaneTree::Column(
            panes.into_iter().map(|p| (1.0 / n, PaneTree::leaf(&p))).collect(),
        );
        Some(UnstackKind::Column)
    }
    /// Remove `target`; returns the neighbor address focus
    /// should land on (the sibling that received the share:
    /// previous, else next; closest leaf of that sibling).
    /// A container left with one child collapses to it.
    /// None when target is absent or is the only pane.
    pub(crate) fn remove(&mut self, target: &str) -> Option<String> {
        // Inside a Stack (refs #723): closing the
        // expanded pane expands its neighbour (next,
        // else previous) and focus stays in the stack;
        // closing a collapsed pane keeps the expanded
        // pane focused; one pane left collapses the
        // Stack node to a plain leaf in its slot.
        if let PaneTree::Stack(panes, active) = self.clone() {
            let pos = panes.iter().position(|p| p == target)?;
            let mut kept = panes.clone();
            kept.remove(pos);
            let focus = if active == target {
                kept.get(pos).or_else(|| kept.last()).cloned()?
            } else {
                active.clone()
            };
            *self = PaneTree::stack(kept, &focus)?;
            return Some(focus);
        }
        let mut collapse = false;
        let focus = {
            let children = match self {
                PaneTree::Leaf(_) | PaneTree::Stack(..) => return None,
                PaneTree::Row(children) | PaneTree::Column(children) => children,
            };
            if let Some(pos) = children
                .iter()
                .position(|(_, c)| matches!(c, PaneTree::Leaf(a) if a == target))
            {
                if children.len() < 2 {
                    return None;
                }
                let (share, _) = children.remove(pos);
                let neighbor = if pos > 0 { pos - 1 } else { 0 };
                children[neighbor].0 += share;
                // Focus lands on a visible pane, never a
                // collapsed stack title (refs #723).
                let terms = children[neighbor].1.visible_terminals();
                collapse = children.len() == 1;
                if pos > 0 {
                    terms.last().cloned()
                } else {
                    terms.first().cloned()
                }
            } else {
                let mut found = None;
                for (_, child) in children.iter_mut() {
                    if child.contains(target) {
                        found = child.remove(target);
                        break;
                    }
                }
                found
            }
        };
        if collapse {
            if let PaneTree::Row(children) | PaneTree::Column(children) = self {
                if children.len() == 1 {
                    let (_, only) = children.remove(0);
                    *self = only;
                }
            }
        }
        focus
    }
    /// This tree with `target` pruned (refs #667): the
    /// tiled remainder while that pane floats. Weights
    /// are kept as-is (`rects` normalizes by their sum),
    /// a single-child container collapses, and the
    /// original tree is untouched — unfloat restores the
    /// exact slot and ratio by construction. None when
    /// target is absent or is the only pane.
    pub(crate) fn without(&self, target: &str) -> Option<PaneTree> {
        match self {
            PaneTree::Leaf(a) => {
                (a != target).then(|| PaneTree::leaf(a))
            }
            PaneTree::Row(children) | PaneTree::Column(children) => {
                let kept: Vec<(f32, PaneTree)> = children
                    .iter()
                    .filter_map(|(w, c)| c.without(target).map(|t| (*w, t)))
                    .collect();
                match kept.len() {
                    0 => None,
                    1 => Some(kept.into_iter().next().unwrap().1),
                    _ => Some(match self {
                        PaneTree::Row(_) => PaneTree::Row(kept),
                        _ => PaneTree::Column(kept),
                    }),
                }
            }
            PaneTree::Stack(panes, active) => {
                if !panes.iter().any(|p| p == target) {
                    return Some(self.clone());
                }
                let kept: Vec<String> =
                    panes.iter().filter(|p| *p != target).cloned().collect();
                let next_active = if active == target {
                    kept.first().cloned().unwrap_or_default()
                } else {
                    active.clone()
                };
                PaneTree::stack(kept, &next_active)
            }
        }
    }
    /// Cell rects per visible pane (plain leaves + each
    /// Stack's active pane), in tree order. Sibling
    /// panes share the border line when bordered.
    pub(crate) fn rects(
        &self,
        area: ratatui::layout::Rect,
        bordered: bool,
    ) -> Vec<(String, ratatui::layout::Rect)> {
        match self {
            PaneTree::Leaf(a) => vec![(a.clone(), area)],
            PaneTree::Stack(_, active) => vec![(active.clone(), area)],
            PaneTree::Row(children) => {
                let widths = allocate(
                    area.width,
                    &children.iter().map(|(w, _)| *w).collect::<Vec<_>>(),
                    bordered,
                );
                let overlap = if bordered { 1 } else { 0 };
                let mut x = area.x;
                let mut out = Vec::new();
                for ((_, child), w) in children.iter().zip(widths) {
                    let rect = ratatui::layout::Rect { x, width: w, ..area };
                    out.extend(child.rects(rect, bordered));
                    x = x.saturating_add(w.saturating_sub(overlap));
                }
                out
            }
            PaneTree::Column(children) => {
                let heights = allocate(
                    area.height,
                    &children.iter().map(|(w, _)| *w).collect::<Vec<_>>(),
                    bordered,
                );
                let overlap = if bordered { 1 } else { 0 };
                let mut y = area.y;
                let mut out = Vec::new();
                for ((_, child), h) in children.iter().zip(heights) {
                    let rect = ratatui::layout::Rect { y, height: h, ..area };
                    out.extend(child.rects(rect, bordered));
                    y = y.saturating_add(h.saturating_sub(overlap));
                }
                out
            }
        }
    }
}

/// Smallest honest pane (refs #293/#300): the split
/// path refuses below this, mouse resize clamps at it.
pub(crate) const MIN_PANE_WIDTH: u16 = 8;
pub(crate) const MIN_PANE_HEIGHT: u16 = 4;

/// One internal divider between two neighbouring
/// children of a Row/Column (refs #300 slice 1).
/// `path` addresses the parent container (child indices
/// from the root), `index` is the left/top neighbour;
/// `line` is the shared-border cell along the axis
/// (borderless: the first cell of the right/bottom
/// neighbour), `span` is the perpendicular extent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DividerHit {
    pub(crate) path: Vec<usize>,
    pub(crate) index: usize,
    pub(crate) row: bool,
    pub(crate) line: u16,
    pub(crate) span: (u16, u16),
    pub(crate) container: ratatui::layout::Rect,
}

/// In-progress divider drag (refs #300): anchored at
/// grab-time weights/sizes so live reflow follows the
/// pointer's total movement, never accumulates drift.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SplitResizeDrag {
    pub(crate) hit: DividerHit,
    /// Pointer offset from the divider line at grab
    /// (the +-1 tolerance), preserved like sidebar drag.
    pub(crate) offset: i32,
    pub(crate) start_weights: (f32, f32),
    pub(crate) start_sizes: (u16, u16),
    pub(crate) bordered: bool,
    /// Last apply hit the 8x4 clamp (feedback naming).
    pub(crate) clamped: bool,
}

impl PaneTree {
    /// Minimum rect span of this subtree along one axis:
    /// leaf = 8 wide / 4 high; a same-axis container sums
    /// its children (shared borders counted once), an
    /// other-axis container takes the largest child.
    pub(crate) fn min_span(&self, row_axis: bool, bordered: bool) -> u16 {
        match self {
            PaneTree::Leaf(_) | PaneTree::Stack(..) => {
                if row_axis { MIN_PANE_WIDTH } else { MIN_PANE_HEIGHT }
            }
            PaneTree::Row(children) | PaneTree::Column(children) => {
                let same = matches!(self, PaneTree::Row(_)) == row_axis;
                if same {
                    let sum: u16 = children
                        .iter()
                        .map(|(_, c)| c.min_span(row_axis, bordered))
                        .sum();
                    sum.saturating_sub(if bordered {
                        (children.len() - 1) as u16
                    } else {
                        0
                    })
                } else {
                    children
                        .iter()
                        .map(|(_, c)| c.min_span(row_axis, bordered))
                        .max()
                        .unwrap_or(0)
                }
            }
        }
    }
    fn child_rects(
        &self,
        area: ratatui::layout::Rect,
        bordered: bool,
    ) -> Vec<ratatui::layout::Rect> {
        let (children, row) = match self {
            PaneTree::Row(c) => (c, true),
            PaneTree::Column(c) => (c, false),
            PaneTree::Leaf(_) | PaneTree::Stack(..) => return Vec::new(),
        };
        let span = if row { area.width } else { area.height };
        let sizes = allocate(
            span,
            &children.iter().map(|(w, _)| *w).collect::<Vec<_>>(),
            bordered,
        );
        let overlap = if bordered { 1 } else { 0 };
        let mut pos = if row { area.x } else { area.y };
        sizes
            .into_iter()
            .map(|size| {
                let rect = if row {
                    ratatui::layout::Rect { x: pos, width: size, ..area }
                } else {
                    ratatui::layout::Rect { y: pos, height: size, ..area }
                };
                pos = pos.saturating_add(size.saturating_sub(overlap));
                rect
            })
            .collect()
    }
    /// Every internal divider of this tree at `area`.
    pub(crate) fn dividers(
        &self,
        area: ratatui::layout::Rect,
        bordered: bool,
    ) -> Vec<DividerHit> {
        fn walk(
            tree: &PaneTree,
            area: ratatui::layout::Rect,
            bordered: bool,
            path: &mut Vec<usize>,
            out: &mut Vec<DividerHit>,
        ) {
            let (children, row) = match tree {
                PaneTree::Row(c) => (c, true),
                PaneTree::Column(c) => (c, false),
                PaneTree::Leaf(_) | PaneTree::Stack(..) => return,
            };
            let rects = tree.child_rects(area, bordered);
            for i in 0..children.len().saturating_sub(1) {
                let a = rects[i];
                let line = if row {
                    a.x + a.width - u16::from(bordered)
                } else {
                    a.y + a.height - u16::from(bordered)
                };
                out.push(DividerHit {
                    path: path.clone(),
                    index: i,
                    row,
                    line,
                    span: if row {
                        (area.y, area.y + area.height)
                    } else {
                        (area.x, area.x + area.width)
                    },
                    container: area,
                });
            }
            for (i, (_, child)) in children.iter().enumerate() {
                path.push(i);
                walk(child, rects[i], bordered, path, out);
                path.pop();
            }
        }
        let mut out = Vec::new();
        walk(self, area, bordered, &mut Vec::new(), &mut out);
        out
    }
    fn container_mut(&mut self, path: &[usize]) -> Option<&mut PaneTree> {
        let mut node = self;
        for &i in path {
            node = match node {
                PaneTree::Row(children) | PaneTree::Column(children) => {
                    &mut children.get_mut(i)?.1
                }
                PaneTree::Leaf(_) | PaneTree::Stack(..) => return None,
            };
        }
        Some(node)
    }
    /// Start a divider drag: capture neighbour weights
    /// and cell sizes at grab time. None when the hit no
    /// longer addresses this tree.
    pub(crate) fn start_split_resize(
        &self,
        hit: DividerHit,
        bordered: bool,
        pointer: u16,
    ) -> Option<SplitResizeDrag> {
        let mut node = self;
        for &i in &hit.path {
            node = match node {
                PaneTree::Row(children) | PaneTree::Column(children) => {
                    &children.get(i)?.1
                }
                PaneTree::Leaf(_) | PaneTree::Stack(..) => return None,
            };
        }
        let children = match node {
            PaneTree::Row(c) | PaneTree::Column(c) => c,
            PaneTree::Leaf(_) | PaneTree::Stack(..) => return None,
        };
        let rects = node.child_rects(hit.container, bordered);
        let size = |r: ratatui::layout::Rect| if hit.row { r.width } else { r.height };
        Some(SplitResizeDrag {
            offset: pointer as i32 - hit.line as i32,
            start_weights: (children[hit.index].0, children[hit.index + 1].0),
            start_sizes: (size(rects[hit.index]), size(rects[hit.index + 1])),
            hit,
            bordered,
            clamped: false,
        })
    }
    /// Apply a divider drag at pointer cell `pointer`
    /// (axis coordinate). Only the two neighbours'
    /// weights change and their total is preserved, so
    /// other siblings and nested other-axis splits are
    /// untouched. Clamps at each neighbour's minimum
    /// span (8x4 per leaf); never collapses a pane.
    /// Returns the neighbours' new cell sizes.
    pub(crate) fn apply_split_resize(
        &mut self,
        drag: &mut SplitResizeDrag,
        pointer: u16,
    ) -> Option<(u16, u16)> {
        let hit = drag.hit.clone();
        let node = self.container_mut(&hit.path)?;
        let (children, row) = match node {
            PaneTree::Row(c) => (c, true),
            PaneTree::Column(c) => (c, false),
            PaneTree::Leaf(_) | PaneTree::Stack(..) => return None,
        };
        if row != hit.row || hit.index + 1 >= children.len() {
            return None;
        }
        let want = (pointer as i32 - drag.offset) - hit.line as i32;
        let (sa, sb) = (drag.start_sizes.0 as i32, drag.start_sizes.1 as i32);
        let min_a = children[hit.index].1.min_span(row, drag.bordered) as i32;
        let min_b = children[hit.index + 1].1.min_span(row, drag.bordered) as i32;
        // Already below minimum (tiny frame): hold still
        // rather than collapse further or jump.
        let lo = min_a - sa;
        let hi = sb - min_b;
        let delta = if lo <= hi { want.clamp(lo, hi) } else { 0 };
        drag.clamped = delta != want;
        let (na, nb) = ((sa + delta).max(1), (sb - delta).max(1));
        let pair = drag.start_weights.0 + drag.start_weights.1;
        let total = (na + nb) as f32;
        // Epsilon bias: allocate() floors, so an exact
        // ratio like 41/61 can land a cell short (and
        // below the 8x4 clamp) on float representation.
        children[hit.index].0 = pair * (na as f32 + 0.01) / (total + 0.02);
        children[hit.index + 1].0 = pair * (nb as f32 + 0.01) / (total + 0.02);
        Some((na as u16, nb as u16))
    }
}

/// Divider under (x, y) with 1-cell grab tolerance
/// (refs #300): the shared border line plus one cell
/// either side, inside the container's perpendicular
/// span. At a junction the smallest-span (deepest)
/// divider wins, then the nearest line.
pub(crate) fn split_divider_hit(
    tree: &PaneTree,
    output: ratatui::layout::Rect,
    bordered: bool,
    x: u16,
    y: u16,
) -> Option<DividerHit> {
    tree.dividers(output, bordered)
        .into_iter()
        .filter_map(|d| {
            let (along, perp) = if d.row { (x, y) } else { (y, x) };
            let dist = (along as i32 - d.line as i32).abs();
            (dist <= 1 && perp >= d.span.0 && perp < d.span.1)
                .then(|| ((d.span.1 - d.span.0), dist, d))
        })
        .min_by_key(|(span, dist, _)| (*span, *dist))
        .map(|(_, _, d)| d)
}

/// Divider grabbable at (x, y) in the current view
/// (refs #300/#723): a divider between a Stack node
/// and its split neighbour drags like any split
/// divider (root all-stack has none naturally); a
/// floating pane / zoom / space stack owns the
/// surface, and selection outside the tree shows one
/// pane alone. None also when the tree cannot render.
pub(crate) fn divider_at(
    app: &App,
    snap: &hc::Snapshot,
    geo: &Geometry,
    cfg: &config::Config,
    x: u16,
    y: u16,
) -> Option<DividerHit> {
    if app.zoom.is_some() || app.float.is_some() || app.space_stack.is_some() {
        return None;
    }
    let output = geo.output?;
    let tree = app.split.as_ref()?;
    if stack_layout(app, snap, output).is_some() {
        return None;
    }
    let bordered = cfg.border_style.border_type().is_some();
    visible_panes(app, snap, output, bordered)?;
    split_divider_hit(tree, output, bordered, x, y)
}

/// Split `span` cells among weighted siblings sharing a
/// border line (bordered): pane sizes sum to
/// `span + (n-1)`, proportional to weights, each at least
/// 3 when the span can afford it, exact total always.
pub(crate) fn allocate(span: u16, weights: &[f32], bordered: bool) -> Vec<u16> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    let total = span as i32 + if bordered { n as i32 - 1 } else { 0 };
    let min = if total >= 3 * n as i32 { 3 } else { 1 };
    let wsum: f32 = weights.iter().sum::<f32>().max(f32::EPSILON);
    let mut sizes: Vec<i32> = weights
        .iter()
        .map(|w| ((total as f32 * w / wsum).floor() as i32).max(min))
        .collect();
    // Fix rounding drift on the largest panes first.
    loop {
        let diff = total - sizes.iter().sum::<i32>();
        if diff == 0 {
            break;
        }
        let step = diff.signum();
        // Largest pane absorbs drift; ties go to the
        // earliest pane (first pane gets the odd cell).
        let idx = (0..n)
            .filter(|&i| step > 0 || sizes[i] > min)
            .fold(None, |best: Option<usize>, i| match best {
                Some(b) if sizes[b] >= sizes[i] => Some(b),
                _ => Some(i),
            });
        match idx {
            Some(i) => sizes[i] += step,
            None => break,
        }
    }
    sizes.iter().map(|&v| v.max(0) as u16).collect()
}

/// The tab's floating terminal pane (refs #667), one
/// per tab: a split-tree leaf rendered as a bordered
/// window over the tiled area while its siblings fill
/// its slot. View state over the untouched tree (like
/// stack/zoom), so unfloat restores the exact slot.
/// `rect` is (x, y, w, h) offsets from the output
/// area; w/h 0 = default centered 60% rect, resolved
/// by `float_rect` against the live output size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FloatPane {
    pub(crate) address: String,
    pub(crate) rect: (u16, u16, u16, u16),
}

/// Floating window rect inside `output` (refs #667):
/// default 60% x 60% centered, remembered rect clamped
/// fully inside, never smaller than 20x6 unless the
/// output itself is smaller (then it fills it).
pub(crate) fn float_rect(
    output: ratatui::layout::Rect,
    float: &FloatPane,
) -> ratatui::layout::Rect {
    let (x, y, w, h) = float.rect;
    let w = if w == 0 {
        (output.width * 3 / 5).max(20)
    } else {
        w.max(20)
    }
    .min(output.width.max(1));
    let h = if h == 0 {
        (output.height * 3 / 5).max(6)
    } else {
        h.max(6)
    }
    .min(output.height.max(1));
    let x = if float.rect.2 == 0 {
        (output.width - w) / 2
    } else {
        x.min(output.width - w)
    };
    let y = if float.rect.3 == 0 {
        (output.height - h) / 2
    } else {
        y.min(output.height - h)
    };
    ratatui::layout::Rect {
        x: output.x + x,
        y: output.y + y,
        width: w,
        height: h,
    }
}

/// Toggle the focused pane tiled <-> floating (refs
/// #667), returning status feedback. Honest refusals:
/// a single pane has nothing to float over (split
/// first), stack/zoom own the view until left, and a
/// second float in one tab is slice-2 scope — the
/// existing float must land first. Focus/selection
/// never move: the same pane stays the typing target.
pub(crate) fn toggle_float(
    app: &mut App,
    snap: &hc::Snapshot,
    prefix: &str,
    remembered: Option<(u16, u16, u16, u16)>,
) -> String {
    let Some(selected) = snap.terminals.get(app.selected) else {
        return "float: no pane selected".into();
    };
    let address = selected.address.clone();
    // Stale float (its pane was closed/removed while
    // floating): clear it, never trap the toggle.
    if app.float.as_ref().is_some_and(|f| {
        !snap.terminals.iter().any(|t| t.address == f.address)
            || !app
                .split
                .as_ref()
                .is_some_and(|tree| tree.contains(&f.address))
    }) {
        app.float = None;
    }
    if let Some(float) = &app.float {
        if float.address == address {
            app.float = None;
            return format!(
                "pane tiled \u{2014} back in its split slot \u{b7} {prefix} f floats"
            );
        }
        return format!(
            "float: {} is already floating in this tab (one per tab) \u{2014} select it and {prefix} f to land it first",
            float.address
        );
    }
    if app.zoom.is_some() {
        return format!("float: unzoom first ({prefix} z), then {prefix} f");
    }
    if app.stack
        || app.space_stack.is_some()
        || app.split.as_ref().is_some_and(|t| t.has_stack())
    {
        return format!(
            "float: unstack first ({prefix} Shift+s), then {prefix} f"
        );
    }
    match &app.split {
        Some(tree) if tree.pane_count() >= 2 && tree.contains(&address) => {}
        Some(_) => {
            return "float: select a split pane first (selection is outside this tab's tree)"
                .into()
        }
        None => {
            return format!(
                "float: split first ({prefix} v / {prefix} -) \u{2014} a single pane has nothing to float over"
            )
        }
    }
    app.float = Some(FloatPane {
        address,
        rect: remembered.unwrap_or((0, 0, 0, 0)),
    });
    format!(
        "pane floating \u{2014} drag title to move, corner to resize, {prefix} f lands it in its slot"
    )
}

/// One switchable tab (#97): its own selected terminal,
/// input line, split and focus. The terminal itself lives
/// in hc (or demo list); closing a tab never kills it.
impl TabState {
    /// Whole-tab stack flag follows the tree after any
    /// remove/close (refs #723): root Stack = true,
    /// partial/split = false + no restore tree; single
    /// pane (no tree) keeps the born-stacked flag.
    pub(crate) fn sync_stack_flag(&mut self) {
        if let Some(tree) = &self.split {
            self.stack = tree.stack_state() == StackState::All;
            if !self.stack { self.stack_restore = None; }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TabState {
    pub(crate) name: String,
    pub(crate) selected_address: Option<String>,
    /// Per-terminal input drafts for this tab (#104): terminal address
    /// -> (draft, cursor). Stashed when selection moves to another
    /// terminal so a draft can never be submitted to the wrong one.
    pub(crate) input_drafts: std::collections::BTreeMap<String, (String, usize)>,
    /// Terminal address that owns the live `input` buffer (#104).
    pub(crate) input_owner: Option<String>,
    pub(crate) input: String,
    pub(crate) input_cursor: usize,
    pub(crate) split: Option<PaneTree>,
    /// Last selected pane inside this tab's split tree
    /// (refs #630): focus is remembered per layout, so
    /// leaving the tree (selecting an outside pane,
    /// splitting it in its own tab) and clicking back
    /// restores the exact focused pane, not the first.
    /// Session-only.
    pub(crate) tree_focus: Option<String>,
    /// Whole-tab stack on for this tab (refs
    /// #351/#645/#723): true when the tree is one root
    /// Stack, or a single born-stacked pane deciding
    /// what `prefix+c` does next. Partial/multi-stack
    /// lives in the tree itself (`stack` false there).
    /// Persisted per tab in `layout_tabs` (main takes
    /// `stack_default` at startup).
    pub(crate) stack: bool,
    /// Pre-stack tree for unstack-restore (refs #723):
    /// the exact partial/multi/split tree + weights to
    /// return to from a root Stack. Persisted beside
    /// the tree; None = born-stacked (unstack shows a
    /// split column).
    pub(crate) stack_restore: Option<PaneTree>,
    /// Floating pane for this tab (refs #667): one per
    /// tab, session-only; the split tree
    /// underneath is untouched while it floats.
    pub(crate) float: Option<FloatPane>,
    pub(crate) focus_pane: FocusPane,
    /// Pinned-tab identity (slice 2, tab = pin):
    /// Some = this tab IS the pin for that pane. Closing
    /// the tab unpins; the terminal keeps running.
    pub(crate) pin: Option<config::PinnedTab>,
    /// Flagged layout (refs #631): a named copy of a
    /// multi-pane tree in its own numbered tab, left
    /// with the pins, persisted in `layout_tabs`.
    /// Unflag removes the tab; panes keep running.
    pub(crate) flagged: bool,
}

impl TabState {
    pub(crate) fn new(name: &str) -> Self {
        TabState {
            name: name.to_string(),
            selected_address: None,
            input_drafts: Default::default(),
            input_owner: None,
            input: String::new(),
            input_cursor: 0,
            split: None,
            tree_focus: None,
            stack: false,
            stack_restore: None,
            float: None,
            focus_pane: FocusPane::Sidebar,
            pin: None,
            flagged: false,
        }
    }
    /// A pinned tab for `pin` (slice 2): full label
    /// `machine·name` while focused, short initials
    /// while not (refs #402); selected = the pane.
    pub(crate) fn pinned(pin: config::PinnedTab) -> Self {
        let mut tab = TabState::new(&pin_label(&pin));
        tab.selected_address = Some(pin.address.clone());
        tab.pin = Some(pin);
        tab
    }
}

/// Migrate a persisted tab to the Stack-node model
/// (refs #723): returns (tree, stack_restore, stack).
/// A tree already holding Stack nodes is current form
/// (stack = root Stack only). A legacy stacked tab
/// (flag + split tree) becomes a root Stack in tree
/// order, active = selected when in-tree, with the old
/// tree kept exact for unstack-restore. Legacy split
/// stays split; a single/no pane keeps the flag alone
/// (born-stacked decides `prefix+c`). No pane or
/// weight loss either way.
pub(crate) fn migrate_stack_tree(
    split: Option<PaneTree>,
    stack: bool,
    selected: Option<&str>,
    restore: Option<PaneTree>,
) -> (Option<PaneTree>, Option<PaneTree>, bool) {
    match split {
        Some(tree) if tree.has_stack() => {
            let all = matches!(tree, PaneTree::Stack(..));
            (Some(tree), if all { restore } else { None }, all)
        }
        Some(tree) if stack && tree.pane_count() >= 2 => {
            let active = selected
                .filter(|a| tree.contains(a))
                .map(str::to_string)
                .unwrap_or_else(|| tree.terminals()[0].clone());
            let root = PaneTree::stack(tree.terminals(), &active);
            (root, Some(tree), true)
        }
        other => (other, None, stack),
    }
}

/// Pinned tabs are always on (slice 2, tab = pin):
/// restore, pin key/menu, identity tab labels. No config
/// gate — an empty `pinned_tabs` is the off state, and
/// unpinning every pin returns to the plain tab bar.

/// `machine·name` — the focused pinned tab label. No
/// flag glyph (refs #402): the tab's own location +
/// identity fill already say pin; space is expensive.
pub(crate) fn pin_label(pin: &config::PinnedTab) -> String {
    format!("{}\u{b7}{}", pin.machine, pin.name)
}

/// Folded tab initials: host 1 + pane 1 (`lc`),
/// no spaces, no close x (refs #409 variant 2).
/// The tab number is prepended by `tab_labels_snap`
/// (`1lc`); main has no number (`lc`).
pub(crate) fn pin_folded_label(pin: &config::PinnedTab) -> String {
    let m = pin.machine.chars().next().unwrap_or('?');
    let n = pin.name.chars().next().unwrap_or('?');
    format!("{m}{n}")
}

/// Main tab: anchored most right beside the live/demo
/// marker, host\u{b7}pane label, no `main`, no number.
pub(crate) fn is_main_anchor(tab: &TabState) -> bool {
    // A flagged/pinned tab may be named "main" by the
    // user; it is still a flagged layout / pin, never
    // the anchor (refs #640).
    tab.pin.is_none() && !tab.flagged && tab.name == "main"
}

pub(crate) fn is_main_tab(app: &App, i: usize) -> bool {
    app.tabs.get(i).is_some_and(is_main_anchor)
}

/// Flag glyph beside the active tab label (refs #631):
/// unicode ⚑, ascii `*` (same swap as the pane flag).
pub(crate) fn flag_glyph(icons: config::IconSet) -> &'static str {
    if icons == config::IconSet::Ascii { "*" } else { "\u{2691}" }
}

/// Displayed tab number (1-based): pins/other tabs in
/// visual order; main is unnumbered (None).
pub(crate) fn tab_number(app: &App, i: usize) -> Option<usize> {
    if is_main_tab(app, i) {
        return None;
    }
    Some(
        (0..=i)
            .filter(|&j| !is_main_tab(app, j))
            .count(),
    )
}

/// Tab index for a displayed number (0-based digit):
/// Alt+1 = first pin/tab; main has no digit.
pub(crate) fn tab_index_for_number(app: &App, digit: usize) -> Option<usize> {
    (0..app.tabs.len()).find(|&i| tab_number(app, i) == Some(digit + 1))
}

/// Identity + display name for pinning terminal `t`.
pub(crate) fn pin_of(snap: &hc::Snapshot, t: &hc::Entry) -> config::PinnedTab {
    let id = terminal_space_id(snap, t);
    config::PinnedTab {
        machine: id.machine.clone(),
        // Exact dir identity (refs #497), not the fish
        // label: labels depend on home, dirs do not.
        // Legacy pins stored the space name; matching
        // never used this field, so old files restore.
        space: id.identity().to_string(),
        address: t.address.clone(),
        name: terminal_row_text(t, 24)
            .split_whitespace()
            .next()
            .unwrap_or("pane")
            .to_string(),
    }
}

/// Focused-stack member indices in display order
/// (refs #723): the Stack node containing the selected
/// pane — cycling never touches another stack or a
/// plain neighbour. Space stack (refs #556) members
/// are the space's live panes (1 pane included: zero
/// title rows). None: selected is a plain pane, no
/// tree, a member no longer resolves, or selection is
/// outside the tree (shown alone; typing first).
pub(crate) fn stack_indices(app: &App, snap: &hc::Snapshot) -> Option<Vec<usize>> {
    if let Some(st) = &app.space_stack {
        let members = space_member_indices(app, snap, &st.space);
        return members.contains(&app.selected).then_some(members);
    }
    let tree = app.split.as_ref()?;
    let selected = snap.terminals.get(app.selected)?;
    if app.stack && !tree.has_stack() {
        // Legacy whole-tab shape (flag + split tree):
        // every tree pane is a stack member.
        if !tree.contains(&selected.address) {
            return None;
        }
        let mut out = Vec::new();
        for address in tree.terminals() {
            let idx = snap.terminals.iter().position(|t| t.address == address)?;
            if out.contains(&idx) {
                return None;
            }
            out.push(idx);
        }
        return (out.len() >= 2).then_some(out);
    }
    let (panes, _) = tree.stack_for(&selected.address)?;
    let mut out = Vec::new();
    for address in panes {
        let idx = snap.terminals.iter().position(|t| t.address == *address)?;
        if out.contains(&idx) {
            return None;
        }
        out.push(idx);
    }
    (out.len() >= 2).then_some(out)
}

/// Whole-tab stack state for the icon (refs #723):
/// filled = all panes in one Stack (or born-stacked
/// single pane), half = a Stack node exists but not
/// the whole tab, outline = split only.
pub(crate) fn tab_stack_state(app: &App) -> StackState {
    match &app.split {
        Some(tree) if app.stack && !tree.has_stack() => StackState::All,
        Some(tree) => tree.stack_state(),
        None if app.stack => StackState::All,
        None => StackState::None,
    }
}

/// Stack icon glyph by state (refs #723): filled /
/// half / outline, ASCII S / s / o.
pub(crate) fn stack_icon_glyph(state: StackState, ascii: bool) -> &'static str {
    match (state, ascii) {
        (StackState::All, false) => "\u{25a6}",
        (StackState::Partial, false) => "\u{25a4}",
        (StackState::None, false) => "\u{25a1}",
        (StackState::All, true) => "S",
        (StackState::Partial, true) => "s",
        (StackState::None, true) => "o",
    }
}

/// Next-action label for the stack toggle (refs #723):
/// tooltip/menu name what the click does.
pub(crate) fn stack_toggle_label(app: &App) -> &'static str {
    if app.space_stack.is_some() {
        "exit space stack"
    } else if tab_stack_state(app) == StackState::All {
        "Unstack"
    } else {
        "Stack all"
    }
}

/// Focused stack on screen (refs #351/#723): the
/// selected pane sits inside a Stack node (or the
/// space-stack overlay), not zoomed. A plain pane
/// beside a stack is not stack-active: j/k move
/// spatially there and the pill must not claim Stack.
pub(crate) fn stack_active(app: &App, snap: &hc::Snapshot) -> bool {
    app.zoom.is_none() && stack_indices(app, snap).is_some()
}

/// Stack geometry (refs #351/#723): per Stack node,
/// one-line title rows for its collapsed panes on top
/// of the node's slot in stack order, its active pane
/// expanded below — the expanded pane's top border is
/// its title row, named once. Each title block is
/// capped at half its node height; past that it
/// windows around the expanded pane and the last block
/// row is an honest "+N more" row, so the expanded
/// pane always keeps at least half the node. Collapsed
/// panes are title rows only, never resized to one row
/// in hc. Space stack is one whole-output block over
/// the untouched tab tree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum UnstackKind { Exact, Reconciled, Column }

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StackLayout {
    /// The Stack node's slot rect in the output area.
    pub(crate) node: ratatui::layout::Rect,
    /// Visible title rows: (terminal index, row rect).
    pub(crate) titles: Vec<(usize, ratatui::layout::Rect)>,
    /// "+N more" row: (row rect, hidden title count).
    pub(crate) more: Option<(ratatui::layout::Rect, usize)>,
    /// Expanded pane: (terminal index, rect).
    pub(crate) expanded: (usize, ratatui::layout::Rect),
}

fn stack_block(
    node: ratatui::layout::Rect,
    indices: &[usize],
    expanded_idx: usize,
) -> Option<StackLayout> {
    if node.width < 8 || node.height < 5 || indices.len() < 2 {
        // Too small for title rows: honest +N marker row
        // when it fits, expanded below it; collapsed
        // panes stay reachable by j/k and the sidebar —
        // never a 1-row hc resize (refs #723).
        if indices.len() >= 2 && node.height >= 3 && node.width >= 4 {
            return Some(StackLayout {
                node,
                titles: Vec::new(),
                more: Some((ratatui::layout::Rect {
                    x: node.x, y: node.y, width: node.width, height: 1,
                }, indices.len() - 1)),
                expanded: (expanded_idx, ratatui::layout::Rect {
                    x: node.x, y: node.y + 1, width: node.width,
                    height: node.height - 1,
                }),
            });
        }
        return Some(StackLayout {
            node,
            titles: Vec::new(),
            more: None,
            expanded: (expanded_idx, node),
        });
    }
    let collapsed: Vec<usize> = indices
        .iter()
        .copied()
        .filter(|i| *i != expanded_idx)
        .collect();
    let n = collapsed.len();
    let sel_pos = indices
        .iter()
        .position(|i| *i == expanded_idx)?
        .min(n.saturating_sub(1));
    let cap = ((node.height / 2) as usize).max(1).min(n);
    let (visible, more_count) = if n <= cap {
        (n, 0)
    } else {
        (cap - 1, n - (cap - 1))
    };
    let start = sel_pos.saturating_sub(visible / 2).min(n - visible);
    let row = |dy: u16| ratatui::layout::Rect {
        x: node.x,
        y: node.y + dy,
        width: node.width,
        height: 1,
    };
    let titles = collapsed[start..start + visible]
        .iter()
        .enumerate()
        .map(|(i, idx)| (*idx, row(i as u16)))
        .collect();
    let block = visible + usize::from(more_count > 0);
    let more = (more_count > 0).then(|| (row(visible as u16), more_count));
    let expanded = (
        expanded_idx,
        ratatui::layout::Rect {
            x: node.x,
            y: node.y + block as u16,
            width: node.width,
            height: node.height - block as u16,
        },
    );
    Some(StackLayout {
        node,
        titles,
        more,
        expanded,
    })
}

/// Every Stack node's render block in the tab tree
/// (refs #723), or the single space-stack block.
/// Empty when zoomed, selection is outside the tree,
/// or a member no longer resolves — the caller then
/// shows the selected pane alone (typing first).
pub(crate) fn stack_layouts(
    app: &App,
    snap: &hc::Snapshot,
    output: ratatui::layout::Rect,
    bordered: bool,
) -> Vec<StackLayout> {
    if app.zoom.is_some() {
        return Vec::new();
    }
    if let Some(st) = &app.space_stack {
        let members = space_member_indices(app, snap, &st.space);
        if !members.contains(&app.selected) {
            return Vec::new();
        }
        if members.len() < 2 {
            return vec![StackLayout {
                node: output,
                titles: Vec::new(),
                more: None,
                expanded: (app.selected, output),
            }];
        }
        return stack_block(output, &members, app.selected)
            .into_iter()
            .collect();
    }
    let Some(tree) = &app.split else {
        return Vec::new();
    };
    if !tree.has_stack() {
        // Legacy whole-tab shape: one root block.
        if app.stack {
            if let Some(indices) = stack_indices(app, snap) {
                return stack_block(output, &indices, app.selected)
                    .into_iter()
                    .collect();
            }
        }
        return Vec::new();
    }
    let Some(selected) = snap.terminals.get(app.selected) else {
        return Vec::new();
    };
    if !tree.contains(&selected.address) {
        return Vec::new();
    }
    fn walk(
        tree: &PaneTree,
        rect: ratatui::layout::Rect,
        bordered: bool,
        app: &App,
        snap: &hc::Snapshot,
        out: &mut Vec<StackLayout>,
    ) -> bool {
        match tree {
            PaneTree::Leaf(_) => true,
            PaneTree::Stack(panes, active) => {
                // Stale member (gone from snapshot) is
                // skipped, never hides the whole layout.
                let mut indices = Vec::new();
                for address in panes {
                    if let Some(idx) = snap.terminals.iter()
                        .position(|t| &t.address == address) {
                        if !indices.contains(&idx) { indices.push(idx); }
                    }
                }
                if indices.is_empty() { return true; }
                // Selected inside this stack expands even
                // if a stale active disagrees: typing must
                // never aim at a title row. Other stacks
                // keep their own active pane expanded.
                let expanded = if indices.contains(&app.selected) {
                    app.selected
                } else {
                    match snap.terminals.iter().position(|t| &t.address == active) {
                        Some(idx) if indices.contains(&idx) => idx,
                        _ => indices[0],
                    }
                };
                match stack_block(rect, &indices, expanded) {
                    Some(block) => {
                        out.push(block);
                        true
                    }
                    None => false,
                }
            }
            PaneTree::Row(children) | PaneTree::Column(children) => {
                let rects = tree.child_rects(rect, bordered);
                children
                    .iter()
                    .map(|(_, child)| child)
                    .zip(rects)
                    .all(|(child, r)| walk(child, r, bordered, app, snap, out))
            }
        }
    }
    let mut out = Vec::new();
    if walk(tree, output, bordered, app, snap, &mut out) {
        out
    } else {
        Vec::new()
    }
}

/// Whole-output stack block only (space stack or root
/// all-stack): the pre-#723 single-stack geometry.
pub(crate) fn stack_layout(
    app: &App,
    snap: &hc::Snapshot,
    output: ratatui::layout::Rect,
) -> Option<StackLayout> {
    if app.space_stack.is_none()
        && !matches!(app.split, Some(PaneTree::Stack(..)))
        && !(app.stack
            && app.split.as_ref().is_some_and(|t| !t.has_stack()))
    {
        return None;
    }
    stack_layouts(app, snap, output, true).into_iter().next()
}

/// Toggle stack mode for this tab (refs #351/#427),
/// returning status feedback. Defined edges: while
/// zoomed, the toggle lands in stack (zoom off, stack
/// on); a single pane flips the flag only (no title row
/// either way — it decides what `prefix+c` does next);
/// selection outside a 2+ tree names the route back
/// instead of stacking a tree the typing target is not in.
pub(crate) fn toggle_stack(app: &mut App, snap: &hc::Snapshot, prefix: &str) -> String {
    // A floating pane owns the tab view (refs #667):
    // stack title rows over a float would hide it.
    if app.float.is_some() {
        return format!(
            "stack: land the floating pane first ({prefix} f on it), then {prefix} Shift+s"
        );
    }
    // Space stack (refs #556) sits over the tab stack:
    // the toggle exits it first, tab flag untouched.
    if app.space_stack.is_some() {
        return exit_space_stack(app, snap).unwrap_or_default();
    }
    let count = app.split.as_ref().map_or(1, |t| t.pane_count());
    let selected_in_tree = snap
        .terminals
        .get(app.selected)
        .is_some_and(|t| {
            app.split
                .as_ref()
                .is_some_and(|tree| tree.contains(&t.address))
        });
    if count >= 2 && !selected_in_tree {
        return format!(
            "stack: select a split pane first (click / {prefix} hjkl) \u{2014} selection is outside this tab's {count}-pane tree"
        );
    }
    let selected = snap
        .terminals
        .get(app.selected)
        .map(|t| t.address.clone())
        .unwrap_or_default();
    // Zoomed: unzoom first, then toggle the tree
    // underneath exactly (refs #723).
    app.zoom = None;
    // Toggle only, never spawns (refs #723): partial /
    // multi / split -> all one stack (previous tree
    // kept exact); all stacked -> unstack restoring
    // that tree, born-stacked -> split column; a
    // single pane flips the born-stacked flag only.
    let mut unstack_kind = None;
    if let Some(tree) = &mut app.split {
        if matches!(tree, PaneTree::Stack(..)) {
            unstack_kind = tree.unstack(app.stack_restore.as_ref());
            app.stack_restore = None;
            app.stack = false;
        } else if let Some(prev) = tree.stack_all(&selected) {
            app.stack_restore = Some(prev);
            app.stack = true;
        }
    } else {
        app.stack = !app.stack;
    }
    app.land_command(snap);
    match (app.stack, count >= 2) {
        (true, true) => format!(
            "all stacked \u{2014} {prefix} Shift+s Unstack restores the split"
        ),
        (true, false) => format!(
            "stack on \u{2014} {prefix} c adds a stacked pane here"
        ),
        (false, true) if unstack_kind == Some(UnstackKind::Column) => {
            "unstacked \u{2014} panes in a split column".into()
        }
        (false, true) if unstack_kind == Some(UnstackKind::Reconciled) => {
            "unstacked \u{2014} split restored, added/closed panes reconciled".into()
        }
        (false, true) => "unstacked \u{2014} exact split restored".into(),
        (false, false) => format!(
            "stack off \u{2014} new tabs start split; {prefix} c still stacks here"
        ),
    }
}

/// Spawn routing for the new-tab/new-pane actions
/// (refs #427/#723): `prefix+c` and the menu/mod
/// new-stacked-pane always add a stacked pane focused-
/// based in the same tab — never a new tab. Menu/mod
/// `NewTab` is always a real tab. `stack_default`
/// only decides a new tab's starting shape.
pub(crate) fn stack_pane_route(action: &config::Action) -> (bool, bool) {
    let stack_pane = matches!(
        action,
        config::Action::NewStackPane | config::Action::NewTabOrStackPane
    );
    let is_new_tab = *action == config::Action::NewTab;
    (stack_pane, is_new_tab)
}

/// herdr.run spawn family (refs #424 + #427): does this
/// command open a real new tab? `tab.new`/`space.new` and
/// `terminal.open` without a split place always do — even
/// while the current tab is stacked; only the `prefix+c`
/// key is context-dependent. `pane.split` and split-placed
/// `terminal.open` stay in the current tab's split tree
/// (rendered as stack rows while stacked).
pub(crate) fn run_spawn_opens_new_tab(cmd: &str, split: bool) -> bool {
    matches!(cmd, "tab.new" | "space.new") || (cmd == "terminal.open" && !split)
}

/// Cycle the expanded pane within the stack (refs #351),
/// wrapping in tree order. Feedback names the new typing
/// target; None when stack is not active.
pub(crate) fn cycle_stack(app: &mut App, snap: &hc::Snapshot, forward: bool) -> Option<String> {
    if !stack_active(app, snap) {
        return None;
    }
    let indices = stack_indices(app, snap)?;
    if indices.len() < 2 {
        return None;
    }
    let pos = indices.iter().position(|i| *i == app.selected)?;
    // Unavailable slots are stack members on paper
    // but never a typing target: cycling skips them
    // (refs #754). From a slot itself, step to the
    // next live member in the pressed direction.
    let live = |i: &usize| {
        snap.terminals.get(*i).is_some_and(|t| {
            t.status.as_deref() != Some("unavailable")
        })
    };
    let live_indices: Vec<usize> =
        indices.iter().copied().filter(live).collect();
    if live_indices.is_empty()
        || (live_indices.len() == 1 && live_indices[0] == app.selected)
    {
        return None;
    }
    let n = indices.len();
    let mut next = pos;
    for _ in 0..n {
        next = if forward {
            (next + 1) % n
        } else {
            (next + n - 1) % n
        };
        if live(&indices[next]) {
            break;
        }
    }
    app.selected = indices[next];
    let (shown, total) = (
        live_indices.iter().position(|i| *i == app.selected)
            .map(|p| p + 1).unwrap_or(1),
        live_indices.len(),
    );
    if let (Some(tree), Some(t)) = (&mut app.split, snap.terminals.get(app.selected)) {
        tree.set_stack_active(&t.address.clone());
    }
    app.sidebar_scroll = None;
    app.land_command(snap);
    let address = snap
        .terminals
        .get(app.selected)
        .map(|t| t.address.clone())
        .unwrap_or_default();
    Some(format!(
        "stack {}/{} \u{2014} {address} \u{b7} COMMAND (i type)",
        shown,
        total
    ))
}

/// Spatial neighbor pane in the tree (#293): the pane
/// whose rect lies in `dir` from the selected pane,
/// nearest first, preferring perpendicular overlap.
/// None at the tree edge — caller falls through to
/// Sidebar/Mod spatial focus.
pub(crate) fn pane_neighbor(
    app: &App,
    snap: &hc::Snapshot,
    output: ratatui::layout::Rect,
    bordered: bool,
    dir: FocusDir,
) -> Option<usize> {
    let panes = if app.zoom.is_some() {
        pane_rects(app, snap, output, bordered)?
    } else {
        visible_panes(app, snap, output, bordered)?
    };
    let cur = panes.iter().find(|(i, _)| *i == app.selected)?.1;
    let center = |r: ratatui::layout::Rect| {
        (
            r.x as i32 * 2 + r.width as i32,
            r.y as i32 * 2 + r.height as i32,
        )
    };
    let (cx, cy) = center(cur);
    let mut best: Option<(i32, i32, usize)> = None;
    for (idx, r) in panes {
        if idx == app.selected {
            continue;
        }
        let (rx, ry) = center(r);
        // Directional gap past the shared border, and
        // perpendicular center distance (doubled cells).
        let (gap, perp, overlap) = match dir {
            FocusDir::Right if r.x > cur.x && r.x >= cur.x + cur.width - 1 => (
                (r.x - (cur.x + cur.width - 1)) as i32,
                (ry - cy).abs(),
                r.y < cur.y + cur.height && cur.y < r.y + r.height,
            ),
            FocusDir::Left if r.x < cur.x && r.x + r.width - 1 <= cur.x => (
                (cur.x - (r.x + r.width - 1)) as i32,
                (ry - cy).abs(),
                r.y < cur.y + cur.height && cur.y < r.y + r.height,
            ),
            FocusDir::Down if r.y > cur.y && r.y >= cur.y + cur.height - 1 => (
                (r.y - (cur.y + cur.height - 1)) as i32,
                (rx - cx).abs(),
                r.x < cur.x + cur.width && cur.x < r.x + r.width,
            ),
            FocusDir::Up if r.y < cur.y && r.y + r.height - 1 <= cur.y => (
                (cur.y - (r.y + r.height - 1)) as i32,
                (rx - cx).abs(),
                r.x < cur.x + cur.width && cur.x < r.x + r.width,
            ),
            _ => continue,
        };
        let score = (if overlap { gap } else { gap + 1000 }, perp, idx);
        if best.is_none_or(|b| score < b) {
            best = Some(score);
        }
    }
    best.map(|(_, _, idx)| idx)
}

/// Which split sub-pane terminal (index) is at (x, y), if
/// any. Later panes win shared border lines.
pub(crate) fn split_click_index(
    geo: &Geometry,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    x: u16,
    y: u16,
) -> Option<usize> {
    let output = geo.output?;
    // Stack title rows (refs #351): clicking a title
    // expands + focuses that pane (the Down handler
    // selects it; the expanded pane below is the usual
    // visible_panes hit).
    let bordered = cfg.border_style.border_type().is_some();
    for stack in stack_layouts(app, snap, output, bordered) {
        if let Some((idx, _)) = stack
            .titles
            .iter()
            .find(|(_, r)| x >= r.x && x < r.x + r.width && y == r.y)
        {
            return Some(*idx);
        }
    }
    let panes = if app.zoom.is_some() {
        pane_rects(app, snap, output, bordered)?
    } else {
        visible_panes(app, snap, output, bordered)?
    };
    panes
        .iter()
        .rev()
        .find(|(_, r)| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
        .map(|(i, _)| *i)
}

/// Where the enabled mod lives (#195), from its manifest
/// `place` (upstream herdr-app vocabulary). `Hidden` = no
/// mod enabled (the default frame: sidebar + terminal only).
/// `None` = mod enabled with place=none (hotkeys/overlay
/// style; no pane). `Main` = layout preset replacing the
/// main area. Left/Top dock on that side of the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModDock {
    Hidden,
    Right,
    Bottom,
    Left,
    Top,
    Main,
    None,
}

impl ModDock {
    /// Manifest place -> dock. Missing/unknown place docks
    /// right (terminal stays visible; the picker shows the
    /// declared place so an unknown value is not silent).
    pub(crate) fn from_place(place: Option<&str>) -> ModDock {
        match place {
            Some("bottom") => ModDock::Bottom,
            Some("left") => ModDock::Left,
            Some("top") => ModDock::Top,
            Some("main") => ModDock::Main,
            Some("none") => ModDock::None,
            _ => ModDock::Right,
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            ModDock::Hidden => "hidden (no mod enabled)",
            ModDock::Right => "right",
            ModDock::Bottom => "bottom",
            ModDock::Left => "left",
            ModDock::Top => "top",
            ModDock::Main => "main",
            ModDock::None => "none (enabled, no pane)",
        }
    }
    /// A visible mod pane exists (Focus=Mod is reachable).
    pub(crate) fn shown(self) -> bool {
        matches!(
            self,
            ModDock::Right | ModDock::Bottom | ModDock::Left | ModDock::Top | ModDock::Main
        )
    }
    pub(crate) fn vertical(self) -> bool {
        matches!(self, ModDock::Right | ModDock::Left)
    }
}

/// Terminal minimum width: a right/left dock that would
/// leave the terminal narrower than this falls back to a
/// bottom split instead (#195 narrow fallback).
pub(crate) const MIN_TERMINAL_WIDTH: u16 = 40;
/// Smallest side dock worth showing; below this a side dock
/// falls back to the bottom instead of shrinking further.
pub(crate) const MIN_DOCK_WIDTH: u16 = 24;
/// Terminal minimum height above a bottom/top dock.
pub(crate) const MIN_TERMINAL_HEIGHT: u16 = 8;
/// Fallback bottom-dock height when a side dock does not fit.
pub(crate) const NARROW_FALLBACK_HEIGHT: u16 = 12;

/// Manifest `size` in cells. Bundled hr mods declare cells
/// (clock 32, monitor 14); upstream herdr-app declares
/// pixels (320). Values over 100 are read as pixels at
/// ~10px per cell so an upstream mod docks at a sane width
/// instead of swallowing the frame.
pub(crate) fn dock_size_cells(size: Option<f64>, dock: ModDock) -> u16 {
    let default = if dock.vertical() { 36 } else { 12 };
    let raw = size.filter(|v| v.is_finite() && *v > 0.0);
    let cells = match raw {
        Some(v) if v > 100.0 => (v / 10.0).round() as u16,
        Some(v) => v.round() as u16,
        None => default,
    };
    clamp_dock_size(cells, dock)
}

pub(crate) fn clamp_dock_size(size: u16, dock: ModDock) -> u16 {
    if dock.vertical() {
        size.clamp(16, 80)
    } else {
        size.clamp(5, 30)
    }
}

/// `{` / `}` step (#195): shrink/grow the dock by 2 columns
/// (side dock) or 1 row (bottom/top), clamped. Hidden,
/// none and main docks have no separator to resize.
pub(crate) fn step_dock_size(current: u16, grow: bool, dock: ModDock) -> u16 {
    let step: i32 = if dock.vertical() { 2 } else { 1 };
    let next = current as i32 + if grow { step } else { -step };
    clamp_dock_size(next.max(0) as u16, dock)
}

/// Live pane layout the user can resize with the mouse or
/// `[` `]` / `{` `}`. Seeded from config + manifest;
/// changes persist back to settings.json
/// (see Config::persist_layout).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LayoutState {
    pub(crate) sidebar_width: u16,
    /// Enabled mod's dock (#195); Hidden = default frame.
    pub(crate) mod_dock: ModDock,
    /// Dock size in cells: columns for Right/Left, rows for
    /// Bottom/Top. Unused for Hidden/None/Main.
    pub(crate) mod_size: u16,
    /// Enabled mod's short name, for per-mod size persistence.
    pub(crate) mod_name: Option<String>,
}

impl LayoutState {
    /// Default frame (#195): sidebar + terminal, no mod pane.
    pub(crate) fn from_cfg(cfg: &config::Config) -> Self {
        LayoutState {
            sidebar_width: cfg.sidebar_width.clamp(16, 60),
            mod_dock: ModDock::Hidden,
            mod_size: 0,
            mod_name: None,
        }
    }

    /// Dock an enabled mod by manifest place/size; a saved
    /// per-mod size (`mod_sizes`) wins over the manifest.
    pub(crate) fn docked(cfg: &config::Config, name: &str, manifest: &config::ModInfo) -> Self {
        let dock = ModDock::from_place(manifest.place.as_deref());
        let size = cfg
            .mod_sizes
            .get(name)
            .map(|saved| clamp_dock_size(*saved, dock))
            .unwrap_or_else(|| dock_size_cells(manifest.size, dock));
        LayoutState {
            sidebar_width: cfg.sidebar_width.clamp(16, 60),
            mod_dock: dock,
            mod_size: size,
            mod_name: Some(name.to_string()),
        }
    }

    /// Close the mod pane (picker None / re-select toggle):
    /// back to the full-width terminal. The watcher stays
    /// loaded so re-opening the same mod is instant, but it
    /// is no longer enabled (no pane, no mod hotkeys).
    pub(crate) fn close_mod(&mut self) {
        self.mod_dock = ModDock::Hidden;
        self.mod_size = 0;
        self.mod_name = None;
    }

    pub(crate) fn mod_shown(&self) -> bool {
        self.mod_dock.shown()
    }

    pub(crate) fn dock_label(&self) -> String {
        match self.mod_dock {
            ModDock::Hidden | ModDock::None | ModDock::Main => {
                format!("{} {}", self.mod_name.as_deref().unwrap_or("-"), self.mod_dock.label())
            }
            dock => format!(
                "{} {} {} {}",
                self.mod_name.as_deref().unwrap_or("-"),
                dock.label(),
                self.mod_size,
                if dock.vertical() { "cols" } else { "rows" }
            ),
        }
    }

    /// Bring the stored size in line with what is actually
    /// drawn on this frame (geometry clamps for display).
    pub(crate) fn normalize(&mut self, frame_width: u16) {
        self.sidebar_width = clamp_sidebar_width(self.sidebar_width, frame_width);
    }
}

/// Sidebar drag clamp: at least 16 cells, at most 60% of the
/// frame width (tiny frames keep the 16-cell floor).
pub(crate) fn clamp_sidebar_width(width: u16, frame_width: u16) -> u16 {
    // At most half the frame, and leave the main pane at
    // least 24 cells when the frame can afford it, so the
    // sidebar never swallows a narrow terminal.
    let half = frame_width / 2;
    let leave_main = frame_width.saturating_sub(20);
    let max = half.min(leave_main).max(16).min(frame_width.max(16));
    width.clamp(16, max.max(16))
}

/// Keyboard sidebar step from the *effective* (drawn) width,
/// so `[` and `]` both move visibly even when the stored
/// width was clamped by a narrower frame.
pub(crate) fn step_sidebar_width(current: u16, delta: i32, frame_width: u16) -> u16 {
    let effective = clamp_sidebar_width(current, frame_width) as i32;
    clamp_sidebar_width((effective + delta).max(0) as u16, frame_width)
}

/// Status-bar label for the dock size.
pub(crate) fn dock_label(layout: &LayoutState) -> String {
    format!("mod {}", layout.dock_label())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResizeKind {
    Sidebar,
    Split,
}

/// An in-progress separator drag. `offset` is how far from
/// the separator line the pointer grabbed it (the hit area
/// has +-1 tolerance); preserving it stops the pane jumping
/// a cell on grab and makes small drags move both ways.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResizeDrag {
    pub(crate) kind: ResizeKind,
    pub(crate) offset: i32,
}

pub(crate) fn start_resize_drag(geo: &Geometry, kind: ResizeKind, x: u16, y: u16) -> ResizeDrag {
    let (sep, pointer) = match kind {
        ResizeKind::Sidebar => (
            geo.sidebar.x + geo.sidebar.width.saturating_sub(1),
            x,
        ),
        ResizeKind::Split => match geo.dock {
            ModDock::Right => (geo.main.x, x),
            ModDock::Left => (geo.main.x + geo.main.width.saturating_sub(1), x),
            ModDock::Bottom => (geo.main.y, y),
            ModDock::Top => (geo.main.y + geo.main.height.saturating_sub(1), y),
            _ => (geo.main.y, y),
        },
    };
    ResizeDrag { kind, offset: pointer as i32 - sep as i32 }
}

/// Pane rectangles for one frame, shared by draw() and the
/// mouse hit-test so they can never disagree.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Geometry {
    pub(crate) tab_bar: ratatui::layout::Rect,
    pub(crate) status_bar: ratatui::layout::Rect,
    /// Reserved needs-you / next-action strip rows (#398):
    /// height 0 when calm+normal, else 1-2 rows directly
    /// above the status bar; pane_area shrinks to fit.
    pub(crate) strips: ratatui::layout::Rect,
    pub(crate) pane_area: ratatui::layout::Rect,
    pub(crate) sidebar: ratatui::layout::Rect,
    /// Mod pane rect; zero-size when no mod pane is shown.
    pub(crate) main: ratatui::layout::Rect,
    /// Terminal-output pane; None only for a main-place mod
    /// (layout preset fills the main area, pty_pane inside).
    pub(crate) output: Option<ratatui::layout::Rect>,
    /// Effective dock after the narrow fallback, so focus,
    /// resize and hit-testing agree with what is drawn.
    pub(crate) dock: ModDock,
}

pub(crate) fn pane_geometry(
    area: ratatui::layout::Rect,
    cfg: &config::Config,
    layout: &LayoutState,
) -> Geometry {
    pane_geometry_strips(area, cfg, layout, 0)
}

/// Geometry with `strip_rows` reserved above the status
/// bar (#398). Strips never overlay the pane: pane_area
/// (and every rect derived from it) shrinks by that many
/// rows, and only while a strip is actually showing.
pub(crate) fn pane_geometry_strips(
    area: ratatui::layout::Rect,
    cfg: &config::Config,
    layout: &LayoutState,
    strip_rows: u16,
) -> Geometry {
    // Keep at least a few pane rows on tiny frames.
    let strip_rows = strip_rows.min(area.height.saturating_sub(6));
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(if cfg.show_tab_bar { 1 } else { 0 }),
            Constraint::Min(1),
            Constraint::Length(strip_rows),
            Constraint::Length(if cfg.show_status_bar { 1 } else { 0 }),
        ])
        .split(area);
    let pane_area = rows[1];
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(if cfg.sidebar_visible {
            [
                Constraint::Length(clamp_sidebar_width(layout.sidebar_width, area.width)),
                Constraint::Min(1),
            ]
        } else {
            [Constraint::Length(0), Constraint::Min(1)]
        })
        .split(pane_area);
    // Connected frame: the main area overlaps the sidebar's
    // right border by one column, sharing that line.
    let bordered = cfg.border_style.border_type().is_some();
    let main_full = if bordered && cfg.sidebar_visible && cols[1].x > pane_area.x {
        ratatui::layout::Rect { x: cols[1].x - 1, width: cols[1].width + 1, ..cols[1] }
    } else {
        cols[1]
    };
    let overlap = if bordered { 1 } else { 0 };
    let zero = ratatui::layout::Rect { width: 0, height: 0, ..main_full };
    // Narrow handling (#195): a side dock first shrinks so
    // the terminal keeps MIN_TERMINAL_WIDTH; only when even
    // MIN_DOCK_WIDTH would squeeze the terminal does it fall
    // back to a bottom split. The saved size is untouched,
    // so widening the frame restores the declared split.
    let mut dock = layout.mod_dock;
    let mut size = layout.mod_size;
    if dock.vertical() {
        let fits = main_full
            .width
            .saturating_sub(MIN_TERMINAL_WIDTH)
            .saturating_add(overlap);
        if clamp_dock_size(size, dock) > fits {
            if fits >= MIN_DOCK_WIDTH {
                size = fits;
            } else if main_full.height >= MIN_TERMINAL_HEIGHT + 4 {
                dock = ModDock::Bottom;
                size = NARROW_FALLBACK_HEIGHT;
            }
        }
    }
    let (main, output) = match dock {
        ModDock::Hidden | ModDock::None => (zero, Some(main_full)),
        ModDock::Main => (main_full, None),
        ModDock::Right => {
            let w = clamp_dock_size(size, dock)
                .min(main_full.width.saturating_sub(10).max(3));
            let main = ratatui::layout::Rect {
                x: main_full.x + main_full.width - w,
                width: w,
                ..main_full
            };
            let output = ratatui::layout::Rect {
                width: main_full.width - w + overlap,
                ..main_full
            };
            (main, Some(output))
        }
        ModDock::Left => {
            let w = clamp_dock_size(size, dock)
                .min(main_full.width.saturating_sub(10).max(3));
            let main = ratatui::layout::Rect { width: w, ..main_full };
            let output = ratatui::layout::Rect {
                x: main_full.x + w - overlap,
                width: main_full.width - w + overlap,
                ..main_full
            };
            (main, Some(output))
        }
        ModDock::Bottom => {
            let h = clamp_dock_size(size, dock)
                .min(main_full.height.saturating_sub(MIN_TERMINAL_HEIGHT).max(3));
            let main = ratatui::layout::Rect {
                y: main_full.y + main_full.height - h,
                height: h,
                ..main_full
            };
            let output = ratatui::layout::Rect {
                height: main_full.height - h + overlap,
                ..main_full
            };
            (main, Some(output))
        }
        ModDock::Top => {
            let h = clamp_dock_size(size, dock)
                .min(main_full.height.saturating_sub(MIN_TERMINAL_HEIGHT).max(3));
            let main = ratatui::layout::Rect { height: h, ..main_full };
            let output = ratatui::layout::Rect {
                y: main_full.y + h - overlap,
                height: main_full.height - h + overlap,
                ..main_full
            };
            (main, Some(output))
        }
    };
    Geometry {
        tab_bar: rows[0],
        status_bar: rows[3],
        strips: rows[2],
        pane_area,
        sidebar: cols[0],
        main,
        output,
        dock,
    }
}

/// Which separator (if any) is under (x, y)? The shared
/// border line plus one cell of tolerance on the outside
/// (terminal side) only — never into the dock/sidebar
/// interior, where mod content sits flush to the border.
/// Zoom geometry: focused surface fills frame, tab bar hidden,
/// one status line kept. Pure view state — layout untouched,
/// restore is exact by construction.
pub(crate) fn zoomed_geometry(area: ratatui::layout::Rect, cfg: &config::Config,
                   layout: &LayoutState, zoom: FocusPane) -> Geometry {
    zoomed_geometry_strips(area, cfg, layout, zoom, 0)
}

pub(crate) fn zoomed_geometry_strips(area: ratatui::layout::Rect, cfg: &config::Config,
                   layout: &LayoutState, zoom: FocusPane,
                   strip_rows: u16) -> Geometry {
    let mut zcfg = cfg.clone();
    zcfg.show_tab_bar = false;
    zcfg.show_status_bar = true;
    zcfg.sidebar_visible = zoom == FocusPane::Sidebar;
    let mut zlayout = layout.clone();
    zlayout.mod_dock = if zoom == FocusPane::Mod { ModDock::Main } else { ModDock::Hidden };
    let mut geo = pane_geometry_strips(area, &zcfg, &zlayout, strip_rows);
    if zoom == FocusPane::Sidebar {
        geo.sidebar = geo.pane_area;
        geo.main = ratatui::layout::Rect { width: 0, height: 0, ..geo.pane_area };
        geo.output = None;
    }
    geo
}

pub(crate) fn resize_hit(geo: &Geometry, cfg: &config::Config, x: u16, y: u16) -> Option<ResizeKind> {
    // Tolerance extends only OUTSIDE the dock/sidebar
    // interior: the first inner column/row holds mod
    // content (a docked Button label starts there), and a
    // symmetric +-1 grab ate those clicks as resize drags.
    let in_pane_y = y >= geo.pane_area.y && y < geo.pane_area.y + geo.pane_area.height;
    let in_main_x = x >= geo.main.x && x < geo.main.x + geo.main.width;
    match geo.dock {
        ModDock::Right
            if (x == geo.main.x || x + 1 == geo.main.x) && in_pane_y =>
        {
            return Some(ResizeKind::Split);
        }
        ModDock::Left
            if (x == geo.main.x + geo.main.width.saturating_sub(1)
                || x == geo.main.x + geo.main.width)
                && in_pane_y =>
        {
            return Some(ResizeKind::Split);
        }
        ModDock::Bottom
            if (y == geo.main.y || y + 1 == geo.main.y) && in_main_x =>
        {
            return Some(ResizeKind::Split);
        }
        ModDock::Top
            if (y == geo.main.y + geo.main.height.saturating_sub(1)
                || y == geo.main.y + geo.main.height)
                && in_main_x =>
        {
            return Some(ResizeKind::Split);
        }
        _ => {}
    }
    if cfg.sidebar_visible && geo.sidebar.width > 0 {
        let sep = geo.sidebar.x + geo.sidebar.width - 1;
        if (x == sep || x == sep + 1) && in_pane_y {
            return Some(ResizeKind::Sidebar);
        }
    }
    None
}
