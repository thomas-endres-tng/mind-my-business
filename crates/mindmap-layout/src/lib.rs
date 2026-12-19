//! Deterministic mind-map layout engine.
//!
//! Layout is independent of UI frameworks via the [`TextMeasurer`] abstraction.

use std::collections::HashMap;
use std::fmt;

use mindmap_model::{Document, NodeId, Side};

pub const FONT_SIZE: f32 = 14.0;
pub const NODE_H_PADDING: f32 = 12.0;
pub const NODE_V_PADDING: f32 = 8.0;
pub const NODE_BORDER: f32 = 1.5;
pub const NODE_RADIUS: f32 = 6.0;
pub const MIN_NODE_WIDTH: f32 = 24.0;
pub const MIN_NODE_HEIGHT: f32 = 28.0;
pub const MAX_TEXT_WIDTH: f32 = 320.0;
pub const H_GAP: f32 = 48.0;
pub const V_GAP: f32 = 16.0;
pub const FIT_PADDING: f32 = 32.0;
pub const FOLD_INDICATOR_RADIUS: f32 = 7.0;
pub const FOLD_INDICATOR_OFFSET: f32 = 6.0;

/// Device-independent 2D vector/size.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Axis-aligned rectangle in world coordinates (logical pixels at zoom 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn from_center(cx: f32, cy: f32, width: f32, height: f32) -> Self {
        Self {
            x: cx - width / 2.0,
            y: cy - height / 2.0,
            width,
            height,
        }
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.width / 2.0
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.height / 2.0
    }

    pub fn center(&self) -> (f32, f32) {
        (self.center_x(), self.center_y())
    }

    pub fn left(&self) -> f32 {
        self.x
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn top(&self) -> f32 {
        self.y
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left() && x <= self.right() && y >= self.top() && y <= self.bottom()
    }

    pub fn union(&self, other: &Rect) -> Rect {
        let left = self.left().min(other.left());
        let top = self.top().min(other.top());
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Rect::new(left, top, right - left, bottom - top)
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.left() < other.right()
            && self.right() > other.left()
            && self.top() < other.bottom()
            && self.bottom() > other.top()
    }

    pub fn expand(&self, margin: f32) -> Rect {
        Rect::new(
            self.x - margin,
            self.y - margin,
            self.width + 2.0 * margin,
            self.height + 2.0 * margin,
        )
    }
}

/// Measures wrapped text at a font size and maximum line width.
pub trait TextMeasurer {
    fn measure(&mut self, text: &str, font_size: f32, max_width: f32) -> Vec2;
}

/// Deterministic monospace measurer used by headless tests and fallback UI paths.
#[derive(Debug, Clone, Copy)]
pub struct FixedMeasurer {
    pub char_width: f32,
    pub line_height: f32,
}

impl Default for FixedMeasurer {
    fn default() -> Self {
        Self {
            char_width: 8.0,
            line_height: 16.0,
        }
    }
}

impl FixedMeasurer {
    pub const fn new(char_width: f32, line_height: f32) -> Self {
        Self {
            char_width,
            line_height,
        }
    }
}

impl TextMeasurer for FixedMeasurer {
    fn measure(&mut self, text: &str, _font_size: f32, max_width: f32) -> Vec2 {
        if text.is_empty() {
            return Vec2::new(0.0, 0.0);
        }
        let max_chars = ((max_width / self.char_width).floor() as usize).max(1);
        let lines = wrap_text(text, max_chars);
        let cols = lines
            .iter()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(0);
        Vec2::new(
            cols as f32 * self.char_width,
            lines.len() as f32 * self.line_height,
        )
    }
}

/// Wraps text into lines no longer than `max_chars` chars, respecting explicit newlines
/// and preferring word boundaries. Exposed for tests and deterministic measurement.
pub fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(1);
    let mut out = Vec::new();
    for logical in text.split('\n') {
        let chars: Vec<char> = logical.chars().collect();
        if chars.len() <= max_chars {
            out.push(logical.to_string());
            continue;
        }
        let mut start = 0usize;
        while start < chars.len() {
            let remaining = chars.len() - start;
            if remaining <= max_chars {
                out.push(chars[start..].iter().collect());
                break;
            }
            let limit = start + max_chars;
            // Prefer breaking at a space within the window (including a space
            // immediately after the last allowed character).
            let search_end = limit.min(chars.len() - 1);
            let mut break_at = None;
            for idx in (start..=search_end).rev() {
                if chars[idx] == ' ' {
                    break_at = Some(idx);
                    break;
                }
            }
            let end = break_at.filter(|idx| *idx > start).unwrap_or(limit);
            out.push(chars[start..end].iter().collect());
            start = end;
            // Skip a single separating space at the break.
            if start < chars.len() && chars[start] == ' ' {
                start += 1;
            }
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Result of laying out a document.
#[derive(Debug, Clone)]
pub struct LayoutResult {
    pub rects: HashMap<NodeId, Rect>,
    pub sides: HashMap<NodeId, Side>,
    pub visible: Vec<NodeId>,
    pub bounds: Rect,
}

impl LayoutResult {
    pub fn rect(&self, id: NodeId) -> Option<Rect> {
        self.rects.get(&id).copied()
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Returns the node whose rectangle contains the world point, if any.
    pub fn node_at(&self, x: f32, y: f32) -> Option<NodeId> {
        self.visible
            .iter()
            .rev()
            .copied()
            .find(|id| self.rects.get(id).is_some_and(|r| r.contains(x, y)))
    }

    pub fn resolved_side(&self, id: NodeId) -> Option<Side> {
        self.sides.get(&id).copied()
    }
}

/// Computes the complete layout for all visible nodes.
pub fn compute_layout(doc: &Document, measurer: &mut dyn TextMeasurer) -> LayoutResult {
    let visible = doc.visible_nodes_preorder();
    let mut sizes: HashMap<NodeId, Vec2> = HashMap::with_capacity(visible.len());
    for &id in &visible {
        let node = doc.expect_node(id);
        let text_size = measurer.measure(&node.text, FONT_SIZE, MAX_TEXT_WIDTH);
        let width = (text_size.x + 2.0 * NODE_H_PADDING).max(MIN_NODE_WIDTH);
        let height = (text_size.y + 2.0 * NODE_V_PADDING).max(MIN_NODE_HEIGHT);
        sizes.insert(id, Vec2::new(width, height));
    }

    // Subtree heights, bottom-up. `visible` is pre-order, so reverse is children-first.
    let mut heights: HashMap<NodeId, f32> = HashMap::with_capacity(visible.len());
    for &id in visible.iter().rev() {
        let own_height = sizes.get(&id).map(|s| s.y).unwrap_or(MIN_NODE_HEIGHT);
        let mut stack_height = 0.0f32;
        let mut visible_children = 0usize;
        for child in doc.children(id) {
            if let Some(h) = heights.get(child) {
                stack_height += *h;
                visible_children += 1;
            }
        }
        if visible_children > 1 {
            stack_height += V_GAP * (visible_children as f32 - 1.0);
        }
        heights.insert(id, own_height.max(stack_height));
    }

    let root = doc.root_id();
    let root_side = resolve_root_child_sides(doc, &heights, &sizes);

    let mut rects: HashMap<NodeId, Rect> = HashMap::with_capacity(visible.len());
    let mut sides: HashMap<NodeId, Side> = HashMap::with_capacity(visible.len());
    let root_size = sizes
        .get(&root)
        .copied()
        .unwrap_or(Vec2::new(MIN_NODE_WIDTH, MIN_NODE_HEIGHT));
    let root_rect = Rect::from_center(0.0, 0.0, root_size.x, root_size.y);
    rects.insert(root, root_rect);
    sides.insert(root, Side::Right);

    let mut work: Vec<(NodeId, f32, f32, Side)> = Vec::new();
    if !doc.expect_node(root).folded {
        for side in [Side::Left, Side::Right] {
            let children: Vec<NodeId> = doc
                .children(root)
                .iter()
                .copied()
                .filter(|c| sizes.contains_key(c))
                .filter(|c| root_side.get(c).copied() == Some(side))
                .collect();
            push_children(&children, root_rect, side, &heights, &sizes, &mut work);
        }
    }

    while let Some((id, cx, cy, side)) = work.pop() {
        let size = sizes
            .get(&id)
            .copied()
            .unwrap_or(Vec2::new(MIN_NODE_WIDTH, MIN_NODE_HEIGHT));
        let rect = Rect::from_center(cx, cy, size.x, size.y);
        rects.insert(id, rect);
        sides.insert(id, side);
        if doc.expect_node(id).folded {
            continue;
        }
        let children: Vec<NodeId> = doc
            .children(id)
            .iter()
            .copied()
            .filter(|c| sizes.contains_key(c))
            .collect();
        push_children(&children, rect, side, &heights, &sizes, &mut work);
    }

    let mut bounds_opt: Option<Rect> = None;
    for id in &visible {
        if let Some(rect) = rects.get(id) {
            bounds_opt = Some(match bounds_opt {
                Some(b) => b.union(rect),
                None => *rect,
            });
        }
    }
    let bounds = bounds_opt.unwrap_or(root_rect);

    LayoutResult {
        rects,
        sides,
        visible,
        bounds,
    }
}

fn resolve_root_child_sides(
    doc: &Document,
    heights: &HashMap<NodeId, f32>,
    sizes: &HashMap<NodeId, Vec2>,
) -> HashMap<NodeId, Side> {
    let root = doc.root_id();
    let mut resolved = HashMap::new();
    if doc.expect_node(root).folded {
        return resolved;
    }
    let children: Vec<NodeId> = doc
        .children(root)
        .iter()
        .copied()
        .filter(|c| sizes.contains_key(c))
        .collect();
    let mut left_height = 0.0f32;
    let mut right_height = 0.0f32;
    for &child in &children {
        match doc.expect_node(child).side {
            Side::Left => left_height += heights.get(&child).copied().unwrap_or(0.0),
            Side::Right => right_height += heights.get(&child).copied().unwrap_or(0.0),
            Side::Inherit => {}
        }
    }
    for &child in &children {
        let h = heights.get(&child).copied().unwrap_or(0.0);
        let side = match doc.expect_node(child).side {
            Side::Left => Side::Left,
            Side::Right => Side::Right,
            Side::Inherit => {
                // Ties go to Right.
                if left_height < right_height {
                    left_height += h;
                    Side::Left
                } else {
                    right_height += h;
                    Side::Right
                }
            }
        };
        resolved.insert(child, side);
    }
    resolved
}

fn push_children(
    children: &[NodeId],
    parent_rect: Rect,
    side: Side,
    heights: &HashMap<NodeId, f32>,
    sizes: &HashMap<NodeId, Vec2>,
    work: &mut Vec<(NodeId, f32, f32, Side)>,
) {
    if children.is_empty() {
        return;
    }
    let mut total = 0.0f32;
    for child in children {
        total += heights.get(child).copied().unwrap_or(0.0);
    }
    if children.len() > 1 {
        total += V_GAP * (children.len() as f32 - 1.0);
    }
    let mut top = parent_rect.center_y() - total / 2.0;
    for child in children {
        let h = heights.get(child).copied().unwrap_or(0.0);
        let child_cy = top + h / 2.0;
        let child_w = sizes.get(child).map(|s| s.x).unwrap_or(MIN_NODE_WIDTH);
        let child_cx = match side {
            Side::Left => parent_rect.left() - H_GAP - child_w / 2.0,
            Side::Right | Side::Inherit => parent_rect.right() + H_GAP + child_w / 2.0,
        };
        work.push((*child, child_cx, child_cy, side));
        top += h + V_GAP;
    }
}

impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Rect({:.1}, {:.1}, {:.1}x{:.1})",
            self.x, self.y, self.width, self.height
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mindmap_model::Document;

    fn layout(doc: &Document) -> LayoutResult {
        let mut m = FixedMeasurer::default();
        compute_layout(doc, &mut m)
    }

    #[test]
    fn wrapping_prefers_words_and_breaks_long_words() {
        let lines = wrap_text("hello world again", 11);
        assert_eq!(lines, vec!["hello world", "again"]);
        let lines = wrap_text("abcdefghijkl", 5);
        assert_eq!(lines, vec!["abcde", "fghij", "kl"]);
        let lines = wrap_text("a\nb", 10);
        assert_eq!(lines, vec!["a", "b"]);
        let lines = wrap_text("", 10);
        assert_eq!(lines, vec![""]);
    }

    #[test]
    fn node_measurement_and_minimum_size() {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        let child = doc.insert_new_node(root, None, "Hi".into(), 0);
        let l = layout(&doc);
        let cr = l.rect(child).unwrap();
        assert_eq!(cr.width, 2.0 * 8.0 + 24.0);
        assert_eq!(cr.height, 16.0 + 16.0);

        let empty = doc.insert_new_node(root, None, String::new(), 0);
        let l = layout(&doc);
        let er = l.rect(empty).unwrap();
        assert_eq!((er.width, er.height), (MIN_NODE_WIDTH, MIN_NODE_HEIGHT));
    }

    #[test]
    fn root_is_centered_at_origin() {
        let doc = Document::new(0);
        let l = layout(&doc);
        let r = l.rect(doc.root_id()).unwrap();
        assert!((r.center_x()).abs() < 0.001);
        assert!((r.center_y()).abs() < 0.001);
        assert_eq!(l.bounds, r);
    }

    #[test]
    fn explicit_sides_and_exact_gaps() {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        let a = doc.insert_new_node(root, None, "A".into(), 0);
        let b = doc.insert_new_node(root, None, "B".into(), 0);
        doc.expect_node_mut(a).side = Side::Left;
        doc.expect_node_mut(b).side = Side::Right;
        let l = layout(&doc);
        let rr = l.rect(root).unwrap();
        let ar = l.rect(a).unwrap();
        let br = l.rect(b).unwrap();
        assert!((rr.left() - ar.right() - H_GAP).abs() < 0.001);
        assert!((br.left() - rr.right() - H_GAP).abs() < 0.001);
        assert_eq!(l.resolved_side(a), Some(Side::Left));
        assert_eq!(l.resolved_side(b), Some(Side::Right));
        // Both centered vertically with root because each side has one child.
        assert!((ar.center_y()).abs() < 0.001);
        assert!((br.center_y()).abs() < 0.001);
    }

    #[test]
    fn inherit_root_children_balance_by_height_ties_right() {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        let a = doc.insert_new_node(root, None, "A".into(), 0);
        let b = doc.insert_new_node(root, None, "B".into(), 0);
        let c = doc.insert_new_node(root, None, "C".into(), 0);
        let l = layout(&doc);
        // First tie -> Right, second -> Left, third -> Right (left smaller? after two: right 1, left 1 => tie Right)
        assert_eq!(l.resolved_side(a), Some(Side::Right));
        assert_eq!(l.resolved_side(b), Some(Side::Left));
        assert_eq!(l.resolved_side(c), Some(Side::Right));
        let ra = l.rect(a).unwrap();
        let rc = l.rect(c).unwrap();
        assert!(ra.bottom() <= rc.top());
        assert!((rc.top() - ra.bottom() - V_GAP).abs() < 0.001);
    }

    #[test]
    fn sibling_subtrees_have_vertical_gap_and_centered_stack() {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        let a = doc.insert_new_node(root, Some(0), "A".into(), 0);
        // Give A a child so its subtree height differs.
        let _a1 = doc.insert_new_node(a, None, "A1".into(), 0);
        let _a2 = doc.insert_new_node(a, None, "A2".into(), 0);
        let b = doc.insert_new_node(root, None, "B".into(), 0);
        doc.expect_node_mut(a).side = Side::Right;
        doc.expect_node_mut(b).side = Side::Right;
        let l = layout(&doc);
        let ra = l.rect(a).unwrap();
        let rb = l.rect(b).unwrap();
        // A's subtree spans from min(A, children) to max; all children are to the right so A subtree vertical bounds = children span.
        assert!(ra.center_y() < rb.center_y());
        // B starts after A's subtree bottom + gap.
        let a_subtop = l
            .visible
            .iter()
            .filter(|id| **id == a || doc.parent(**id) == Some(a))
            .filter_map(|id| l.rect(*id))
            .map(|r| r.top())
            .fold(f32::INFINITY, f32::min);
        let a_subbottom = l
            .visible
            .iter()
            .filter(|id| **id == a || doc.parent(**id) == Some(a))
            .filter_map(|id| l.rect(*id))
            .map(|r| r.bottom())
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((rb.top() - a_subbottom - V_GAP).abs() < 0.001);
        let _ = a_subtop;
    }

    #[test]
    fn folded_subtree_is_excluded_and_layout_restores() {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        let a = doc.insert_new_node(root, None, "A".into(), 0);
        let a1 = doc.insert_new_node(a, None, "A1".into(), 0);
        let a2 = doc.insert_new_node(a1, None, "A2".into(), 0);
        let before = layout(&doc);
        doc.expect_node_mut(a).folded = true;
        let folded = layout(&doc);
        assert!(folded.rect(a1).is_none());
        assert!(folded.rect(a2).is_none());
        assert!(!folded.visible.contains(&a1));
        assert!(folded.bounds.width < before.bounds.width);
        doc.expect_node_mut(a).folded = false;
        let after = layout(&doc);
        assert_eq!(before.rects, after.rects);
    }

    #[test]
    fn no_overlap_for_tree_shape() {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        let mut ids = vec![root];
        let branches = ["A", "B", "C", "D"];
        for name in branches {
            let b = doc.insert_new_node(root, None, name.into(), 0);
            ids.push(b);
            for i in 0..4 {
                let c = doc.insert_new_node(b, None, format!("{name}{i} long text value"), 0);
                ids.push(c);
                let d = doc.insert_new_node(c, None, format!("{name}{i} child"), 0);
                ids.push(d);
            }
        }
        let l = layout(&doc);
        let rects: Vec<Rect> = ids.iter().filter_map(|id| l.rect(*id)).collect();
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                assert!(
                    !rects[i].intersects(&rects[j]),
                    "rects overlap: {} and {}",
                    rects[i],
                    rects[j]
                );
            }
        }
    }

    #[test]
    fn layout_is_deterministic() {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        for i in 0..10 {
            let b = doc.insert_new_node(root, None, format!("branch {i}"), 0);
            doc.insert_new_node(b, None, format!("child of {i}"), 0);
        }
        let a = layout(&doc);
        let b = layout(&doc);
        assert_eq!(a.rects, b.rects);
        assert_eq!(a.visible, b.visible);
        assert_eq!(a.bounds, b.bounds);
    }

    #[test]
    fn deep_chain_does_not_overflow() {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        let mut cur = root;
        for i in 0..5000 {
            cur = doc.insert_new_node(cur, None, format!("n{i}"), 0);
        }
        let l = layout(&doc);
        assert!(l.rect(cur).is_some());
    }

    #[test]
    fn node_at_hit_testing() {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        let child = doc.insert_new_node(root, None, "Child".into(), 0);
        let l = layout(&doc);
        let r = l.rect(child).unwrap();
        assert_eq!(l.node_at(r.center_x(), r.center_y()), Some(child));
        assert_eq!(l.node_at(9999.0, 9999.0), None);
    }
}
