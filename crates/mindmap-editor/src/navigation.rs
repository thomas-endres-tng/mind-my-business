//! Keyboard navigation between nodes, with bounded navigation memory.

use mindmap_layout::LayoutResult;
use mindmap_model::{NodeId, Side};

use crate::{Direction, Editor, NAVIGATION_HISTORY_LIMIT, REVEAL_MARGIN};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NavigationStep {
    from: NodeId,
    to: NodeId,
    direction: Direction,
}

impl Editor {
    /// Directional navigation.
    ///
    /// Left/Right move between parent and children according to the node's side.
    /// Up/Down first move to the closest visible node in the next/previous sibling
    /// branch (searching ancestor sibling branches if needed), without descending
    /// into the current branch's children or selecting its parent while another
    /// branch exists in that direction. Only when no next branch exists do they
    /// fall back to the closest visible descendant/ancestor in that direction.
    pub fn navigate(&mut self, dir: Direction, layout: &LayoutResult) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let before = self.selection;
        if self.try_navigate_back(dir, layout) {
            self.record_side_position(before, layout);
            self.record_side_position(self.selection, layout);
            return true;
        }
        let from = self.selection;
        let moved = match dir {
            Direction::Up | Direction::Down => self.navigate_vertical(dir, layout),
            Direction::Left | Direction::Right => self.navigate_horizontal(dir, layout),
        };
        if moved && self.selection != from {
            self.record_side_position(from, layout);
            self.record_side_position(self.selection, layout);
            self.record_navigation(from, self.selection, dir);
        }
        moved
    }

    pub(crate) fn clear_navigation_history(&mut self) {
        self.nav_history.clear();
        self.left_history.clear();
        self.right_history.clear();
    }

    pub(crate) fn record_side_position(&mut self, node: NodeId, layout: &LayoutResult) {
        let root = self.doc.root_id();
        if node == root || layout.rect(node).is_none() {
            return;
        }
        let side = Self::resolved_side(layout, node);
        let history = match side {
            Side::Left => &mut self.left_history,
            Side::Right | Side::Inherit => &mut self.right_history,
        };
        if history.back() != Some(&node) {
            history.push_back(node);
            while history.len() > NAVIGATION_HISTORY_LIMIT {
                history.pop_front();
            }
        }
    }

    fn last_position_on_side(&self, side: Side, layout: &LayoutResult) -> Option<NodeId> {
        let history = match side {
            Side::Left => &self.left_history,
            Side::Right | Side::Inherit => &self.right_history,
        };
        let root = self.doc.root_id();
        // Entering a side from the root must not skip indentation levels: only
        // direct children of the root are eligible here.
        history.iter().rev().copied().find(|id| {
            *id != root
                && self.doc.contains(*id)
                && self.doc.parent(*id) == Some(root)
                && layout.rect(*id).is_some()
                && Self::resolved_side(layout, *id) == side
        })
    }

    fn preferred_visible_child(&self, parent: NodeId, layout: &LayoutResult) -> Option<NodeId> {
        let side = Self::resolved_side(layout, parent);
        let history = match side {
            Side::Left => &self.left_history,
            Side::Right | Side::Inherit => &self.right_history,
        };
        history.iter().rev().copied().find(|id| {
            self.doc.contains(*id)
                && self.doc.parent(*id) == Some(parent)
                && layout.rect(*id).is_some()
        })
    }

    fn record_navigation(&mut self, from: NodeId, to: NodeId, direction: Direction) {
        self.nav_history.push_back(NavigationStep {
            from,
            to,
            direction,
        });
        while self.nav_history.len() > NAVIGATION_HISTORY_LIMIT {
            self.nav_history.pop_front();
        }
    }

    /// If the user reverses the last navigation direction and the current selection
    /// still matches the remembered position, return along the remembered path.
    fn try_navigate_back(&mut self, dir: Direction, layout: &LayoutResult) -> bool {
        let Some(last) = self.nav_history.back() else {
            return false;
        };
        let opposite = match dir {
            Direction::Up => Direction::Down,
            Direction::Down => Direction::Up,
            Direction::Left => Direction::Right,
            Direction::Right => Direction::Left,
        };
        if last.direction != opposite {
            return false;
        }
        if last.to != self.selection || layout.rect(last.from).is_none() {
            self.clear_navigation_history();
            return false;
        }
        let from = last.from;
        self.nav_history.pop_back();
        self.select_and_reveal(from, layout)
    }

    pub fn navigation_history_len(&self) -> usize {
        self.nav_history.len()
    }

    /// The side a node is drawn on. Side-less root children are drawn on the right.
    pub(crate) fn resolved_side(layout: &LayoutResult, node: NodeId) -> Side {
        layout.resolved_side(node).unwrap_or(Side::Right)
    }

    fn select_and_reveal(&mut self, target: NodeId, layout: &LayoutResult) -> bool {
        self.selection = target;
        if let Some(r) = layout.rect(target) {
            self.viewport.ensure_visible(r, REVEAL_MARGIN);
        }
        true
    }

    fn navigate_horizontal(&mut self, dir: Direction, layout: &LayoutResult) -> bool {
        let current = self.selection;
        if layout.rect(current).is_none() {
            return false;
        }
        let root = self.doc.root_id();
        if current == root {
            let node = self.doc.expect_node(root);
            if node.folded && !node.children().is_empty() {
                return self.set_folded(root, false);
            }
            // On the root, Left/Right return to the most recent remembered
            // position on that side (separate left/right histories), otherwise
            // select the first visible child on that side.
            let wanted = if dir == Direction::Left {
                Side::Left
            } else {
                Side::Right
            };
            if let Some(previous) = self.last_position_on_side(wanted, layout) {
                return self.select_and_reveal(previous, layout);
            }
            let target = self.doc.children(root).iter().copied().find(|child| {
                layout.rect(*child).is_some() && Self::resolved_side(layout, *child) == wanted
            });
            return match target {
                Some(t) => self.select_and_reveal(t, layout),
                None => false,
            };
        }
        let side = Self::resolved_side(layout, current);
        let outward = (side == Side::Left && dir == Direction::Left)
            || (side != Side::Left && dir == Direction::Right);
        if !outward {
            return match self.doc.parent(current) {
                Some(parent) => self.select_and_reveal(parent, layout),
                None => false,
            };
        }
        let node = self.doc.expect_node(current);
        if node.children().is_empty() {
            return false;
        }
        if node.folded {
            return self.set_folded(current, false);
        }
        let target = self.preferred_visible_child(current, layout).or_else(|| {
            node.children()
                .iter()
                .copied()
                .find(|child| layout.rect(*child).is_some())
        });
        match target {
            Some(child) => self.select_and_reveal(child, layout),
            None => false,
        }
    }

    fn navigate_vertical(&mut self, dir: Direction, layout: &LayoutResult) -> bool {
        let current = self.selection;
        let Some(cur_rect) = layout.rect(current) else {
            return false;
        };
        let (cur_cx, cur_cy) = cur_rect.center();
        let root = self.doc.root_id();
        let cur_depth = self.doc.depth(current);
        let cur_side = if current == root {
            None
        } else {
            Some(Self::resolved_side(layout, current))
        };
        let strict_direction = |dy: f32| match dir {
            Direction::Up => dy < -0.5,
            Direction::Down => dy > 0.5,
            _ => false,
        };

        // 1. Stay on the same indentation level (same depth and root side):
        // choose the closest visible node above/below at that level.
        let mut same_level: Option<(f32, f32, f32, f32, String, NodeId)> = None;
        for &cand in &layout.visible {
            if cand == current || self.doc.depth(cand) != cur_depth {
                continue;
            }
            let Some(side) = cur_side else {
                continue;
            };
            if Self::resolved_side(layout, cand) != side {
                continue;
            }
            let Some(rect) = layout.rect(cand) else {
                continue;
            };
            let (cx, cy) = rect.center();
            let dx = cx - cur_cx;
            let dy = cy - cur_cy;
            if !strict_direction(dy) {
                continue;
            }
            let id = self.doc.expect_node(cand).xml_id().to_string();
            let key = (dy.abs(), dx.abs(), cy, cx, id, cand);
            let better = match &same_level {
                None => true,
                Some(b) => {
                    key.0
                        .total_cmp(&b.0)
                        .then_with(|| key.1.total_cmp(&b.1))
                        .then_with(|| key.2.total_cmp(&b.2))
                        .then_with(|| key.3.total_cmp(&b.3))
                        .then_with(|| key.4.cmp(&b.4))
                        == std::cmp::Ordering::Less
                }
            };
            if better {
                same_level = Some(key);
            }
        }
        if let Some((_, _, _, _, _, target)) = same_level {
            return self.select_and_reveal(target, layout);
        }

        // 2. At the top/bottom boundary of this indentation level, changing
        // level is allowed. Prefer a different-level node on the same side
        // (excluding ancestors), then fall back to ancestors/root.
        let mut ancestors = Vec::new();
        let mut p = self.doc.parent(current);
        while let Some(a) = p {
            ancestors.push(a);
            p = self.doc.parent(a);
        }
        let mut other_best: Option<(f32, f32, f32, f32, f32, String, NodeId)> = None;
        let mut ancestor_best: Option<(f32, f32, f32, f32, f32, String, NodeId)> = None;
        for &cand in &layout.visible {
            if cand == current {
                continue;
            }
            let depth = self.doc.depth(cand);
            if depth == cur_depth {
                continue;
            }
            let Some(rect) = layout.rect(cand) else {
                continue;
            };
            let (cx, cy) = rect.center();
            let dx = cx - cur_cx;
            let dy = cy - cur_cy;
            if !strict_direction(dy) {
                continue;
            }
            let is_ancestor = ancestors.contains(&cand) || cand == root;
            if current != root && !is_ancestor {
                match cur_side {
                    Some(side) if Self::resolved_side(layout, cand) == side => {}
                    _ => continue,
                }
            }
            let dist2 = dx * dx + dy * dy;
            let id = self.doc.expect_node(cand).xml_id().to_string();
            let key = (dist2, dx.abs(), dy.abs(), cy, cx, id, cand);
            let slot = if is_ancestor && current != root {
                &mut ancestor_best
            } else {
                &mut other_best
            };
            let better = match slot {
                None => true,
                Some(b) => {
                    key.0
                        .total_cmp(&b.0)
                        .then_with(|| key.1.total_cmp(&b.1))
                        .then_with(|| key.2.total_cmp(&b.2))
                        .then_with(|| key.3.total_cmp(&b.3))
                        .then_with(|| key.4.total_cmp(&b.4))
                        .then_with(|| key.5.cmp(&b.5))
                        == std::cmp::Ordering::Less
                }
            };
            if better {
                *slot = Some(key);
            }
        }
        if let Some((_, _, _, _, _, _, target)) = other_best.or(ancestor_best) {
            return self.select_and_reveal(target, layout);
        }
        false
    }
}
