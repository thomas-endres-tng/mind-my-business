//! Headless editor controller: commands, selection, undo/redo, navigation, viewport.

use std::collections::VecDeque;
use std::path::PathBuf;

use mindmap_layout::{FIT_PADDING, FOLD_INDICATOR_OFFSET, FOLD_INDICATOR_RADIUS};
use mindmap_layout::{LayoutResult, Rect};
use mindmap_model::{Color, Document, NodeId, Side, TextSource};

pub const HISTORY_LIMIT: usize = 100;
pub const NAVIGATION_HISTORY_LIMIT: usize = 50;
pub const MIN_ZOOM: f32 = 0.10;
pub const MAX_ZOOM: f32 = 8.0;
pub const ZOOM_STEP: f32 = 1.25;
pub const REVEAL_MARGIN: f32 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NavigationStep {
    from: NodeId,
    to: NodeId,
    direction: Direction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub doc: Document,
    pub selection: NodeId,
    pub state_id: u64,
}

#[derive(Debug, Clone)]
struct HistoryEntry {
    snapshot: Snapshot,
    affected: NodeId,
    fallback: NodeId,
}

#[derive(Debug, Clone)]
pub struct EditSession {
    pub node: NodeId,
    pub original_text: String,
    pub original_source: TextSource,
    pub original_modified: Option<i64>,
    pub before: Snapshot,
    pub is_new: bool,
}

/// Viewport transform: `screen = (world - camera) * zoom + size / 2`.
#[derive(Debug, Clone, PartialEq)]
pub struct Viewport {
    pub camera_x: f64,
    pub camera_y: f64,
    pub zoom: f32,
    pub width: f32,
    pub height: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            camera_x: 0.0,
            camera_y: 0.0,
            zoom: 1.0,
            width: 800.0,
            height: 600.0,
        }
    }
}

impl Viewport {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width: width.max(1.0),
            height: height.max(1.0),
            ..Self::default()
        }
    }

    pub fn set_size(&mut self, width: f32, height: f32) {
        self.width = width.max(1.0);
        self.height = height.max(1.0);
    }

    pub fn zoom_percent(&self) -> i32 {
        (self.zoom * 100.0).round() as i32
    }

    pub fn world_to_screen(&self, wx: f64, wy: f64) -> (f64, f64) {
        let z = self.zoom as f64;
        (
            (wx - self.camera_x) * z + self.width as f64 / 2.0,
            (wy - self.camera_y) * z + self.height as f64 / 2.0,
        )
    }

    pub fn screen_to_world(&self, sx: f64, sy: f64) -> (f64, f64) {
        let z = self.zoom as f64;
        (
            (sx - self.width as f64 / 2.0) / z + self.camera_x,
            (sy - self.height as f64 / 2.0) / z + self.camera_y,
        )
    }

    /// Converts a world rectangle to logical screen coordinates (x/y = top-left).
    pub fn world_rect_to_screen(&self, rect: Rect) -> Rect {
        let (x0, y0) = self.world_to_screen(rect.left() as f64, rect.top() as f64);
        let (x1, y1) = self.world_to_screen(rect.right() as f64, rect.bottom() as f64);
        Rect::new(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32)
    }

    pub fn screen_to_world_rect(&self, rect: Rect) -> Rect {
        let (wx0, wy0) = self.screen_to_world(rect.left() as f64, rect.top() as f64);
        let (wx1, wy1) = self.screen_to_world(rect.right() as f64, rect.bottom() as f64);
        Rect::new(
            wx0 as f32,
            wy0 as f32,
            (wx1 - wx0) as f32,
            (wy1 - wy0) as f32,
        )
    }

    pub fn visible_world_rect(&self) -> Rect {
        self.screen_to_world_rect(Rect::new(0.0, 0.0, self.width, self.height))
    }

    /// Zooms by `factor` about a logical screen point, keeping the world point fixed.
    pub fn zoom_about(&mut self, factor: f32, sx: f32, sy: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let new_zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (new_zoom - self.zoom).abs() < f32::EPSILON {
            return;
        }
        let (wx, wy) = self.screen_to_world(sx as f64, sy as f64);
        self.zoom = new_zoom;
        let z = self.zoom as f64;
        self.camera_x = wx - (sx as f64 - self.width as f64 / 2.0) / z;
        self.camera_y = wy - (sy as f64 - self.height as f64 / 2.0) / z;
    }

    /// Keyboard zoom: anchored at viewport center, then reveals selection if completely outside.
    pub fn zoom_keyboard(&mut self, factor: f32, selected_rect: Option<Rect>) {
        self.zoom_about(factor, self.width / 2.0, self.height / 2.0);
        if let Some(rect) = selected_rect
            && !self.rect_intersects_viewport(rect)
        {
            self.ensure_visible(rect, REVEAL_MARGIN);
        }
    }

    pub fn actual_size(&mut self, selected_rect: Option<Rect>) {
        let (wx, wy) = self.screen_to_world(self.width as f64 / 2.0, self.height as f64 / 2.0);
        self.zoom = 1.0;
        self.camera_x = wx;
        self.camera_y = wy;
        if let Some(rect) = selected_rect
            && !self.rect_intersects_viewport(rect)
        {
            self.ensure_visible(rect, REVEAL_MARGIN);
        }
    }

    fn rect_intersects_viewport(&self, world_rect: Rect) -> bool {
        let s = self.world_rect_to_screen(world_rect);
        s.intersects(&Rect::new(0.0, 0.0, self.width, self.height))
    }

    /// Fit bounds into the viewport: zoom = min(1.0, fit scale) clamped to zoom range.
    pub fn fit(&mut self, bounds: Rect) {
        let padded = bounds.expand(FIT_PADDING);
        let scale_x = if padded.width > 0.0 {
            self.width / padded.width
        } else {
            1.0
        };
        let scale_y = if padded.height > 0.0 {
            self.height / padded.height
        } else {
            1.0
        };
        let scale = scale_x.min(scale_y).min(1.0).clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom = scale;
        self.camera_x = bounds.center_x() as f64;
        self.camera_y = bounds.center_y() as f64;
    }

    /// Pans content by a screen-space delta.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let z = self.zoom as f64;
        self.camera_x -= dx as f64 / z;
        self.camera_y -= dy as f64 / z;
    }

    /// Minimally pans so `world_rect` is visible with `margin` logical px.
    pub fn ensure_visible(&mut self, world_rect: Rect, margin: f32) {
        let screen = self.world_rect_to_screen(world_rect);
        let oversized =
            screen.width > self.width - 2.0 * margin || screen.height > self.height - 2.0 * margin;
        let (mut shift_x, mut shift_y) = if oversized {
            (margin - screen.left(), margin - screen.top())
        } else {
            (0.0, 0.0)
        };
        if !oversized {
            if screen.left() < margin {
                shift_x = margin - screen.left();
            } else if screen.right() > self.width - margin {
                shift_x = (self.width - margin) - screen.right();
            }
            if screen.top() < margin {
                shift_y = margin - screen.top();
            } else if screen.bottom() > self.height - margin {
                shift_y = (self.height - margin) - screen.bottom();
            }
        }
        if shift_x != 0.0 || shift_y != 0.0 {
            self.pan(shift_x, shift_y);
        }
    }
}

pub struct Editor {
    pub doc: Document,
    pub selection: NodeId,
    pub edit: Option<EditSession>,
    pub viewport: Viewport,
    pub path: Option<PathBuf>,
    pub read_only: bool,
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    state_id: u64,
    next_state_id: u64,
    saved_state_id: Option<u64>,
    nav_history: VecDeque<NavigationStep>,
    left_history: VecDeque<NodeId>,
    right_history: VecDeque<NodeId>,
}

impl Editor {
    /// Creates a new clean untitled editor with a default root.
    pub fn new(now_ms: i64) -> Self {
        let doc = Document::new(now_ms);
        let selection = doc.root_id();
        Self {
            doc,
            selection,
            edit: None,
            viewport: Viewport::default(),
            path: None,
            read_only: false,
            undo: Vec::new(),
            redo: Vec::new(),
            state_id: 1,
            next_state_id: 2,
            saved_state_id: Some(1),
            nav_history: VecDeque::new(),
            left_history: VecDeque::new(),
            right_history: VecDeque::new(),
        }
    }

    /// Creates an editor from a loaded document. If `dirty` is true (recovery),
    /// the document has no save point until saved.
    pub fn from_document(doc: Document, dirty: bool) -> Self {
        let selection = doc.root_id();
        let state_id = 1;
        Self {
            doc,
            selection,
            edit: None,
            viewport: Viewport::default(),
            path: None,
            read_only: false,
            undo: Vec::new(),
            redo: Vec::new(),
            state_id,
            next_state_id: 2,
            saved_state_id: if dirty { None } else { Some(state_id) },
            nav_history: VecDeque::new(),
            left_history: VecDeque::new(),
            right_history: VecDeque::new(),
        }
    }

    pub fn state_id(&self) -> u64 {
        self.state_id
    }

    pub fn saved_state_id(&self) -> Option<u64> {
        self.saved_state_id
    }

    pub fn dirty(&self) -> bool {
        self.saved_state_id != Some(self.state_id)
    }

    pub fn mark_saved(&mut self) {
        self.saved_state_id = Some(self.state_id);
    }

    pub fn can_undo(&self) -> bool {
        self.edit.is_none() && !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        self.edit.is_none() && !self.redo.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    pub fn selected_id(&self) -> NodeId {
        self.selection
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            doc: self.doc.clone(),
            selection: self.selection,
            state_id: self.state_id,
        }
    }

    fn allocate_state(&mut self) -> u64 {
        let id = self.next_state_id;
        self.next_state_id = self.next_state_id.saturating_add(1);
        self.state_id = id;
        id
    }

    fn finish_change(&mut self, before: Snapshot) {
        let affected = self.selection;
        let fallback = self
            .doc
            .parent(affected)
            .unwrap_or_else(|| self.doc.root_id());
        self.finish_change_with(before, affected, fallback);
    }

    fn finish_change_with(&mut self, before: Snapshot, affected: NodeId, fallback: NodeId) {
        self.undo.push(HistoryEntry {
            snapshot: before,
            affected,
            fallback,
        });
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.allocate_state();
    }

    fn history_entry_now(&self, affected: NodeId, fallback: NodeId) -> HistoryEntry {
        HistoryEntry {
            snapshot: self.snapshot(),
            affected,
            fallback,
        }
    }

    fn ensure_selection_visible(&mut self) {
        if !self.doc.contains(self.selection) {
            self.selection = self.doc.root_id();
            return;
        }
        if !self.doc.is_visible(self.selection) {
            self.selection = self.doc.nearest_visible_ancestor(self.selection);
        }
    }

    // -----------------------------------------------------------------------
    // Undo / redo
    // -----------------------------------------------------------------------

    pub fn undo(&mut self) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        self.clear_navigation_history();
        let current = self.history_entry_now(prev.affected, prev.fallback);
        self.redo.push(current);
        self.restore_entry(&prev);
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.clear_navigation_history();
        let current = self.history_entry_now(next.affected, next.fallback);
        self.undo.push(current);
        self.restore_entry(&next);
        true
    }

    fn restore_entry(&mut self, entry: &HistoryEntry) {
        self.doc = entry.snapshot.doc.clone();
        self.state_id = entry.snapshot.state_id;
        let mut target = entry.affected;
        if !self.doc.contains(target) {
            target = entry.fallback;
        }
        if !self.doc.contains(target) {
            target = entry.snapshot.selection;
        }
        if !self.doc.contains(target) {
            target = self.doc.root_id();
        }
        self.selection = self.doc.nearest_visible_ancestor(target);
        self.edit = None;
    }

    // -----------------------------------------------------------------------
    // Selection
    // -----------------------------------------------------------------------

    /// Selects a node, committing any active edit first. Hidden nodes resolve to
    /// their nearest visible ancestor. Returns true if selection changed.
    pub fn select_node(&mut self, node: NodeId, now_ms: i64) -> bool {
        if self.edit.is_some() {
            self.commit_edit(now_ms);
        }
        if !self.doc.contains(node) {
            return false;
        }
        let target = self.doc.nearest_visible_ancestor(node);
        let changed = self.selection != target;
        self.selection = target;
        self.clear_navigation_history();
        changed
    }

    pub fn select_root(&mut self, layout: &LayoutResult) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let root = self.doc.root_id();
        let changed = self.selection != root;
        self.clear_navigation_history();
        self.selection = root;
        if let Some(rect) = layout.rect(root) {
            self.viewport.ensure_visible(rect, REVEAL_MARGIN);
        }
        changed
    }

    // -----------------------------------------------------------------------
    // In-place text editing
    // -----------------------------------------------------------------------

    pub fn begin_edit(&mut self) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let node = self.selection;
        let Some(n) = self.doc.node(node) else {
            return false;
        };
        let before = self.snapshot();
        let session = EditSession {
            node,
            original_text: n.text.clone(),
            original_source: n.text_source.clone(),
            original_modified: n.modified_ms,
            before,
            is_new: false,
        };
        self.edit = Some(session);
        true
    }

    pub fn edit_text(&self) -> Option<&str> {
        let session = self.edit.as_ref()?;
        self.doc.node(session.node).map(|n| n.text.as_str())
    }

    /// Updates the live text of the node currently being edited.
    pub fn set_edit_text(&mut self, text: &str) -> bool {
        let Some(session) = self.edit.as_ref() else {
            return false;
        };
        let node_id = session.node;
        let Some(node) = self.doc.node_mut(node_id) else {
            return false;
        };
        if node.text == text {
            return false;
        }
        node.text = text.to_string();
        self.doc.revision = self.doc.revision.saturating_add(1);
        true
    }

    pub fn commit_edit(&mut self, now_ms: i64) -> bool {
        let Some(session) = self.edit.take() else {
            return false;
        };
        let Some(node) = self.doc.node(session.node) else {
            return false;
        };
        let live = node.text.clone();
        let changed = live != session.original_text;
        if session.is_new {
            let node = self.doc.expect_node_mut(session.node);
            node.text_source = TextSource::Text;
            if changed {
                node.modified_ms = Some(now_ms);
            }
            let fallback = self
                .doc
                .parent(session.node)
                .unwrap_or_else(|| self.doc.root_id());
            self.finish_change_with(session.before, session.node, fallback);
            return true;
        }
        if !changed {
            let node = self.doc.expect_node_mut(session.node);
            node.text = session.original_text;
            node.text_source = session.original_source;
            node.modified_ms = session.original_modified;
            return false;
        }
        let node = self.doc.expect_node_mut(session.node);
        node.text_source = TextSource::Text;
        node.modified_ms = Some(now_ms);
        let fallback = self
            .doc
            .parent(session.node)
            .unwrap_or_else(|| self.doc.root_id());
        self.finish_change_with(session.before, session.node, fallback);
        true
    }

    pub fn cancel_edit(&mut self) -> bool {
        let Some(session) = self.edit.take() else {
            return false;
        };
        self.doc = session.before.doc;
        self.selection = session.before.selection;
        self.state_id = session.before.state_id;
        self.clear_navigation_history();
        true
    }

    // -----------------------------------------------------------------------
    // Creation
    // -----------------------------------------------------------------------

    fn begin_creation(
        &mut self,
        parent: NodeId,
        index: Option<usize>,
        side: Side,
        now_ms: i64,
    ) -> Option<NodeId> {
        if self.edit.is_some() || !self.doc.contains(parent) {
            return None;
        }
        let before = self.snapshot();
        // Unfold the parent so the new node is visible; include in this transaction.
        if self.doc.expect_node(parent).folded {
            self.doc.expect_node_mut(parent).folded = false;
            self.doc.bump_revision();
        }
        let new_id = self
            .doc
            .insert_new_node(parent, index, String::new(), now_ms);
        self.doc.expect_node_mut(new_id).side = side;
        self.selection = new_id;
        self.clear_navigation_history();
        self.edit = Some(EditSession {
            node: new_id,
            original_text: String::new(),
            original_source: TextSource::Text,
            original_modified: Some(now_ms),
            before,
            is_new: true,
        });
        Some(new_id)
    }

    pub fn add_child(&mut self, now_ms: i64) -> Option<NodeId> {
        self.begin_creation(self.selection, None, Side::Inherit, now_ms)
    }

    pub fn add_sibling_after(&mut self, now_ms: i64) -> Option<NodeId> {
        if self.selection == self.doc.root_id() {
            return self.add_child(now_ms);
        }
        let parent = self.doc.parent(self.selection)?;
        let idx = self.doc.child_index(self.selection)?;
        let side = if parent == self.doc.root_id() {
            self.doc.expect_node(self.selection).side
        } else {
            Side::Inherit
        };
        self.begin_creation(parent, Some(idx + 1), side, now_ms)
    }

    pub fn add_sibling_before(&mut self, now_ms: i64) -> Option<NodeId> {
        if self.selection == self.doc.root_id() {
            return self.add_child(now_ms);
        }
        let parent = self.doc.parent(self.selection)?;
        let idx = self.doc.child_index(self.selection)?;
        let side = if parent == self.doc.root_id() {
            self.doc.expect_node(self.selection).side
        } else {
            Side::Inherit
        };
        self.begin_creation(parent, Some(idx), side, now_ms)
    }

    // -----------------------------------------------------------------------
    // Mutation commands
    // -----------------------------------------------------------------------

    pub fn can_delete(&self) -> bool {
        self.edit.is_none() && self.selection != self.doc.root_id()
    }

    pub fn delete_selected(&mut self) -> bool {
        if !self.can_delete() {
            return false;
        }
        let before = self.snapshot();
        let Some(parent) = self.doc.parent(self.selection) else {
            return false;
        };
        let deleted = self.selection;
        if self.doc.remove_subtree(deleted).is_none() {
            return false;
        }
        self.selection = parent;
        self.clear_navigation_history();
        self.finish_change_with(before, deleted, parent);
        true
    }

    pub fn can_move_up(&self) -> bool {
        if self.edit.is_some() || self.selection == self.doc.root_id() {
            return false;
        }
        self.doc.child_index(self.selection).is_some_and(|i| i > 0)
    }

    pub fn can_move_down(&self) -> bool {
        if self.edit.is_some() || self.selection == self.doc.root_id() {
            return false;
        }
        let Some(parent) = self.doc.parent(self.selection) else {
            return false;
        };
        self.doc
            .child_index(self.selection)
            .is_some_and(|i| i + 1 < self.doc.children(parent).len())
    }

    pub fn move_selected_up(&mut self) -> bool {
        self.swap_with_sibling(-1)
    }

    pub fn move_selected_down(&mut self) -> bool {
        self.swap_with_sibling(1)
    }

    fn swap_with_sibling(&mut self, delta: isize) -> bool {
        if self.edit.is_some() || self.selection == self.doc.root_id() {
            return false;
        }
        let Some(parent) = self.doc.parent(self.selection) else {
            return false;
        };
        let Some(idx) = self.doc.child_index(self.selection) else {
            return false;
        };
        let other = idx as isize + delta;
        if other < 0 {
            return false;
        }
        let other = other as usize;
        if other >= self.doc.children(parent).len() {
            return false;
        }
        let before = self.snapshot();
        let children = &mut self.doc.expect_node_mut(parent).children;
        children.swap(idx, other);
        self.doc.bump_revision();
        self.finish_change(before);
        true
    }

    pub fn can_promote(&self) -> bool {
        if self.edit.is_some() || self.selection == self.doc.root_id() {
            return false;
        }
        let Some(parent) = self.doc.parent(self.selection) else {
            return false;
        };
        parent != self.doc.root_id()
    }

    /// Promotes the selected node to become the next sibling of its parent.
    /// Needs the current layout to determine the side of a promoted root branch.
    pub fn promote_selected(&mut self, layout: &LayoutResult) -> bool {
        if !self.can_promote() {
            return false;
        }
        let Some(parent) = self.doc.parent(self.selection) else {
            return false;
        };
        let Some(grandparent) = self.doc.parent(parent) else {
            return false;
        };
        let before = self.snapshot();
        let new_side = if grandparent == self.doc.root_id() {
            layout
                .resolved_side(parent)
                .unwrap_or(match self.doc.expect_node(parent).side {
                    Side::Left => Side::Left,
                    _ => Side::Right,
                })
        } else {
            Side::Inherit
        };
        if !self.doc.detach_subtree(self.selection) {
            return false;
        }
        let insert_idx = self
            .doc
            .child_index(parent)
            .map(|i| i + 1)
            .unwrap_or_else(|| self.doc.children(grandparent).len());
        if !self
            .doc
            .attach_subtree(self.selection, grandparent, Some(insert_idx))
        {
            // Should not happen for valid input; restore.
            self.doc = before.doc;
            return false;
        }
        self.doc.expect_node_mut(self.selection).side = new_side;
        self.doc.bump_revision();
        self.finish_change(before);
        true
    }

    pub fn can_demote(&self) -> bool {
        if self.edit.is_some() || self.selection == self.doc.root_id() {
            return false;
        }
        self.doc.child_index(self.selection).is_some_and(|i| i > 0)
    }

    pub fn demote_selected(&mut self) -> bool {
        if !self.can_demote() {
            return false;
        }
        let Some(parent) = self.doc.parent(self.selection) else {
            return false;
        };
        let Some(idx) = self.doc.child_index(self.selection) else {
            return false;
        };
        let prev = self.doc.children(parent)[idx - 1];
        let before = self.snapshot();
        if self.doc.expect_node(prev).folded {
            self.doc.expect_node_mut(prev).folded = false;
        }
        if !self.doc.detach_subtree(self.selection) {
            self.doc = before.doc;
            return false;
        }
        if !self.doc.attach_subtree(self.selection, prev, None) {
            self.doc = before.doc;
            return false;
        }
        self.doc.expect_node_mut(self.selection).side = Side::Inherit;
        self.doc.bump_revision();
        self.finish_change(before);
        true
    }

    pub fn set_text_color(&mut self, color: Option<Color>, now_ms: i64) -> bool {
        self.set_color(color, now_ms, ColorKind::Text)
    }

    pub fn set_background_color(&mut self, color: Option<Color>, now_ms: i64) -> bool {
        self.set_color(color, now_ms, ColorKind::Background)
    }

    pub fn set_edge_color(&mut self, color: Option<Color>, now_ms: i64) -> bool {
        if self.selection == self.doc.root_id() {
            return false;
        }
        self.set_color(color, now_ms, ColorKind::Edge)
    }

    fn set_color(&mut self, color: Option<Color>, now_ms: i64, kind: ColorKind) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let node_id = self.selection;
        let target = color.map(|c| c.to_opaque());
        let current = self.doc.node(node_id).map(|n| match kind {
            ColorKind::Text => n.text_color,
            ColorKind::Background => n.background_color,
            ColorKind::Edge => n.edge_color,
        });
        let Some(current) = current else {
            return false;
        };
        if current == target {
            return false;
        }
        let before = self.snapshot();
        let node = self.doc.expect_node_mut(node_id);
        match kind {
            ColorKind::Text => node.text_color = target,
            ColorKind::Background => node.background_color = target,
            ColorKind::Edge => node.edge_color = target,
        }
        node.modified_ms = Some(now_ms);
        self.doc.bump_revision();
        self.finish_change(before);
        true
    }

    pub fn reset_colors(&mut self, now_ms: i64) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let node_id = self.selection;
        let Some(node) = self.doc.node(node_id) else {
            return false;
        };
        let is_root = node_id == self.doc.root_id();
        if node.text_color.is_none()
            && node.background_color.is_none()
            && (is_root || node.edge_color.is_none())
        {
            return false;
        }
        let before = self.snapshot();
        let node = self.doc.expect_node_mut(node_id);
        node.text_color = None;
        node.background_color = None;
        if !is_root {
            node.edge_color = None;
        }
        node.modified_ms = Some(now_ms);
        self.doc.bump_revision();
        self.finish_change(before);
        true
    }

    pub fn can_toggle_fold(&self) -> bool {
        self.edit.is_none()
            && self
                .doc
                .node(self.selection)
                .is_some_and(|n| !n.children.is_empty())
    }

    pub fn set_folded(&mut self, node: NodeId, folded: bool) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let Some(n) = self.doc.node(node) else {
            return false;
        };
        if n.folded == folded || (folded && n.children.is_empty()) {
            return false;
        }
        let before = self.snapshot();
        self.doc.expect_node_mut(node).folded = folded;
        self.doc.bump_revision();
        let old_selection = self.selection;
        self.ensure_selection_visible();
        if self.selection != old_selection {
            self.clear_navigation_history();
        }
        self.finish_change(before);
        true
    }

    pub fn toggle_fold_selected(&mut self) -> bool {
        if !self.can_toggle_fold() {
            return false;
        }
        let folded = self.doc.expect_node(self.selection).folded;
        self.set_folded(self.selection, !folded)
    }

    pub fn unfold_and_select_first_child(&mut self, layout: &LayoutResult) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let Some(node) = self.doc.node(self.selection) else {
            return false;
        };
        let Some(first_child) = node.children.first().copied() else {
            return false;
        };
        let was_folded = node.folded;
        if was_folded && !self.set_folded(self.selection, false) {
            return false;
        }
        self.selection = first_child;
        self.clear_navigation_history();
        if let Some(rect) = layout.rect(first_child) {
            self.viewport.ensure_visible(rect, REVEAL_MARGIN);
        }
        true
    }

    pub fn fold_all(&mut self) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let nodes: Vec<NodeId> = self
            .doc
            .iter()
            .filter(|(_, n)| !n.children.is_empty() && !n.folded)
            .map(|(id, _)| id)
            .collect();
        if nodes.is_empty() {
            return false;
        }
        let before = self.snapshot();
        for id in nodes {
            self.doc.expect_node_mut(id).folded = true;
        }
        self.doc.bump_revision();
        let old_selection = self.selection;
        self.ensure_selection_visible();
        if self.selection != old_selection {
            self.clear_navigation_history();
        }
        self.finish_change(before);
        true
    }

    pub fn unfold_all(&mut self) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let nodes: Vec<NodeId> = self
            .doc
            .iter()
            .filter(|(_, n)| n.folded)
            .map(|(id, _)| id)
            .collect();
        if nodes.is_empty() {
            return false;
        }
        let before = self.snapshot();
        for id in nodes {
            self.doc.expect_node_mut(id).folded = false;
        }
        self.doc.bump_revision();
        self.finish_change(before);
        true
    }

    // -----------------------------------------------------------------------
    // Navigation
    // -----------------------------------------------------------------------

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

    fn clear_navigation_history(&mut self) {
        self.nav_history.clear();
        self.left_history.clear();
        self.right_history.clear();
    }

    fn record_side_position(&mut self, node: NodeId, layout: &LayoutResult) {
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

    fn resolved_side(layout: &LayoutResult, node: NodeId) -> Side {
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
            if node.folded && !node.children.is_empty() {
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
        if node.children.is_empty() {
            return false;
        }
        if node.folded {
            return self.set_folded(current, false);
        }
        let target = self.preferred_visible_child(current, layout).or_else(|| {
            node.children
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
            let id = self.doc.expect_node(cand).xml_id.clone();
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
            let id = self.doc.expect_node(cand).xml_id.clone();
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

    pub fn reveal_selected(&mut self, layout: &LayoutResult) {
        if let Some(r) = layout.rect(self.selection) {
            self.viewport.ensure_visible(r, REVEAL_MARGIN);
        }
    }

    // -----------------------------------------------------------------------
    // Viewport convenience
    // -----------------------------------------------------------------------

    pub fn initial_view_new(&mut self, layout: &LayoutResult) {
        self.viewport.zoom = 1.0;
        if let Some(r) = layout.rect(self.doc.root_id()) {
            self.viewport.camera_x = r.center_x() as f64;
            self.viewport.camera_y = r.center_y() as f64;
        } else {
            self.viewport.camera_x = 0.0;
            self.viewport.camera_y = 0.0;
        }
    }

    pub fn initial_view_open(&mut self, layout: &LayoutResult) {
        self.viewport.fit(layout.bounds());
    }

    pub fn zoom_in(&mut self, layout: &LayoutResult) {
        let r = layout.rect(self.selection);
        self.viewport.zoom_keyboard(ZOOM_STEP, r);
    }

    pub fn zoom_out(&mut self, layout: &LayoutResult) {
        let r = layout.rect(self.selection);
        self.viewport.zoom_keyboard(1.0 / ZOOM_STEP, r);
    }

    pub fn actual_size(&mut self, layout: &LayoutResult) {
        let r = layout.rect(self.selection);
        self.viewport.actual_size(r);
    }

    pub fn fit_to_window(&mut self, layout: &LayoutResult) {
        self.viewport.fit(layout.bounds());
    }

    /// Returns the fold indicator's world-space circle center for a node, if it has children.
    pub fn fold_indicator_center(&self, node: NodeId, layout: &LayoutResult) -> Option<(f32, f32)> {
        let n = self.doc.node(node)?;
        if n.children.is_empty() {
            return None;
        }
        let rect = layout.rect(node)?;
        let side = layout.resolved_side(node).unwrap_or(Side::Right);
        let offset = FOLD_INDICATOR_RADIUS + FOLD_INDICATOR_OFFSET;
        let center = match side {
            Side::Left => (rect.left() - offset, rect.center_y()),
            Side::Right | Side::Inherit => (rect.right() + offset, rect.center_y()),
        };
        Some(center)
    }

    /// Hit-test a click in logical screen coordinates: returns `(node, is_fold_indicator)`.
    pub fn hit_test_screen(
        &self,
        sx: f32,
        sy: f32,
        layout: &LayoutResult,
    ) -> Option<(NodeId, bool)> {
        // Fold indicator hit area is at least 16x16 logical screen pixels.
        let hit_radius = (FOLD_INDICATOR_RADIUS * self.viewport.zoom).max(8.0);
        for &node in layout.visible.iter().rev() {
            if let Some((cx, cy)) = self.fold_indicator_center(node, layout) {
                let (icx, icy) = self.viewport.world_to_screen(cx as f64, cy as f64);
                let dx = sx as f64 - icx;
                let dy = sy as f64 - icy;
                if dx * dx + dy * dy <= (hit_radius as f64) * (hit_radius as f64) {
                    return Some((node, true));
                }
            }
        }
        let world = self.viewport.screen_to_world(sx as f64, sy as f64);
        layout
            .node_at(world.0 as f32, world.1 as f32)
            .map(|n| (n, false))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColorKind {
    Text,
    Background,
    Edge,
}

#[cfg(test)]
mod tests {
    use super::*;
    use mindmap_layout::{FixedMeasurer, compute_layout};

    fn layout(editor: &Editor) -> LayoutResult {
        let mut m = FixedMeasurer::default();
        compute_layout(&editor.doc, &mut m)
    }

    #[test]
    fn new_editor_is_clean_with_root_selected() {
        let e = Editor::new(5);
        assert_eq!(e.selection, e.doc.root_id());
        assert_eq!(e.doc.expect_node(e.selection).text, "New Mindmap");
        assert!(!e.dirty());
        assert!(!e.can_undo());
        assert!(!e.can_redo());
        assert_eq!(e.viewport.zoom, 1.0);
    }

    #[test]
    fn create_child_edit_commit_is_single_undo_step_and_marks_dirty() {
        let mut e = Editor::new(1_000);
        let root = e.doc.root_id();
        let child = e.add_child(1_005).unwrap();
        assert_eq!(e.selection, child);
        assert!(e.edit.is_some());
        assert!(!e.dirty(), "open transaction not committed yet");
        assert!(e.set_edit_text("Hello"));
        assert_eq!(e.doc.expect_node(child).text, "Hello");
        assert!(e.commit_edit(1_010));
        assert!(e.edit.is_none());
        assert!(e.dirty());
        assert_eq!(e.undo_len(), 1);
        assert_eq!(e.doc.expect_node(child).modified_ms, Some(1_010));
        assert_eq!(e.doc.expect_node(child).created_ms, Some(1_005));
        assert!(e.undo());
        assert_eq!(e.doc.children(root), &[] as &[NodeId]);
        assert_eq!(e.selection, root);
        assert!(!e.dirty());
        assert!(e.redo());
        assert!(e.doc.contains(child));
        assert_eq!(e.doc.expect_node(child).text, "Hello");
        assert_eq!(e.selection, child);
    }

    #[test]
    fn cancel_new_node_removes_it_without_history() {
        let mut e = Editor::new(1_000);
        let root = e.doc.root_id();
        let child = e.add_child(1_001).unwrap();
        e.set_edit_text("typed");
        assert!(e.cancel_edit());
        assert!(!e.doc.contains(child));
        assert_eq!(e.selection, root);
        assert!(!e.dirty());
        assert!(!e.can_undo());
    }

    #[test]
    fn edit_existing_and_cancel_restore() {
        let mut e = Editor::new(1_000);
        assert!(e.begin_edit());
        e.set_edit_text("Changed");
        assert!(e.cancel_edit());
        assert_eq!(e.doc.expect_node(e.doc.root_id()).text, "New Mindmap");
        assert_eq!(e.doc.expect_node(e.doc.root_id()).modified_ms, Some(1_000));
        assert!(!e.dirty());
        assert!(e.begin_edit());
        e.set_edit_text("Changed");
        assert!(e.commit_edit(2_000));
        assert_eq!(e.doc.expect_node(e.doc.root_id()).text, "Changed");
        assert_eq!(e.doc.expect_node(e.doc.root_id()).modified_ms, Some(2_000));
        assert_eq!(e.undo_len(), 1);
        assert!(e.undo());
        assert_eq!(e.doc.expect_node(e.doc.root_id()).text, "New Mindmap");
        assert_eq!(e.doc.expect_node(e.doc.root_id()).modified_ms, Some(1_000));
    }

    #[test]
    fn unchanged_edit_adds_no_history() {
        let mut e = Editor::new(1_000);
        assert!(e.begin_edit());
        e.set_edit_text("New Mindmap");
        assert!(!e.commit_edit(2_000));
        assert!(!e.dirty());
        assert_eq!(e.undo_len(), 0);
    }

    #[test]
    fn add_child_on_folded_node_unfolds_in_same_undo_step() {
        let mut e = Editor::new(1_000);
        let child = e.add_child(1_001).unwrap();
        e.set_edit_text("A");
        e.commit_edit(1_001);
        e.select_node(child, 1_001);
        let grand = e.add_child(1_002).unwrap();
        e.set_edit_text("B");
        e.commit_edit(1_002);
        e.select_node(child, 1_002);
        assert!(e.toggle_fold_selected());
        assert!(e.doc.expect_node(child).folded);
        let new_child = e.add_child(1_003).unwrap();
        assert!(!e.doc.expect_node(child).folded);
        e.set_edit_text("C");
        e.commit_edit(1_003);
        assert!(e.doc.expect_node(child).children.contains(&new_child));
        assert!(e.doc.contains(grand));
        // Undo once removes the creation (but fold state restored by snapshot).
        assert!(e.undo());
        assert!(e.doc.expect_node(child).folded);
    }

    #[test]
    fn add_sibling_after_and_before_order_and_sides() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let a = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        // Set explicit left side on A.
        e.doc.expect_node_mut(a).side = Side::Left;
        e.select_node(a, 0);
        let b = e.add_sibling_after(0).unwrap();
        e.set_edit_text("B");
        e.commit_edit(0);
        assert_eq!(e.doc.children(root), &[a, b]);
        assert_eq!(e.doc.expect_node(b).side, Side::Left);
        e.select_node(a, 0);
        let c = e.add_sibling_before(0).unwrap();
        e.set_edit_text("C");
        e.commit_edit(0);
        assert_eq!(e.doc.children(root), &[c, a, b]);
        e.select_node(root, 0);
        let d = e.add_sibling_after(0).unwrap();
        e.set_edit_text("D");
        e.commit_edit(0);
        assert_eq!(e.doc.children(root), &[c, a, b, d]);
    }

    #[test]
    fn delete_subtree_root_protected_and_parent_selected() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let a = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        let a1 = e.add_child(0).unwrap();
        e.set_edit_text("A1");
        e.commit_edit(0);
        e.select_node(root, 0);
        assert!(!e.can_delete());
        assert!(!e.delete_selected());
        e.select_node(a, 0);
        assert!(e.delete_selected());
        assert!(!e.doc.contains(a) && !e.doc.contains(a1));
        assert_eq!(e.selection, root);
        assert!(e.undo());
        assert!(e.doc.contains(a) && e.doc.contains(a1));
    }

    #[test]
    fn move_reorder_promote_demote() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let a = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        e.select_node(root, 0);
        let b = e.add_child(0).unwrap();
        e.set_edit_text("B");
        e.commit_edit(0);
        let b1 = e.add_child(0).unwrap();
        e.set_edit_text("B1");
        e.commit_edit(0);
        assert_eq!(e.doc.children(root), &[a, b]);
        assert_eq!(e.doc.children(b), &[b1]);

        e.select_node(b, 0);
        assert!(e.can_move_up());
        assert!(e.move_selected_up());
        assert_eq!(e.doc.children(root), &[b, a]);
        assert_eq!(e.selection, b);
        assert!(!e.can_move_up());
        assert!(e.move_selected_down());
        assert_eq!(e.doc.children(root), &[a, b]);

        // Demote B under A.
        e.select_node(b, 0);
        assert!(e.can_demote());
        assert!(e.demote_selected());
        assert_eq!(e.doc.parent(b), Some(a));
        assert_eq!(e.doc.children(a), &[b]);
        assert_eq!(e.doc.expect_node(b).side, Side::Inherit);

        // Promote B back after A.
        let l = layout(&e);
        e.select_node(b, 0);
        assert!(e.can_promote());
        assert!(e.promote_selected(&l));
        assert_eq!(e.doc.parent(b), Some(root));
        assert_eq!(e.doc.children(root), &[a, b]);

        // Direct root child cannot be promoted.
        assert!(!e.can_promote());
        // First child cannot be demoted.
        e.select_node(a, 0);
        assert!(!e.can_demote());
    }

    #[test]
    fn promote_assigns_former_branch_side() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let left = e.add_child(0).unwrap();
        e.set_edit_text("L");
        e.commit_edit(0);
        e.doc.expect_node_mut(left).side = Side::Left;
        let child = e.add_child(0).unwrap();
        e.set_edit_text("child");
        e.commit_edit(0);
        let l = layout(&e);
        assert!(e.promote_selected(&l));
        assert_eq!(e.doc.parent(child), Some(root));
        assert_eq!(e.doc.expect_node(child).side, Side::Left);
    }

    #[test]
    fn colors_and_reset() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let red = Color::rgb(255, 0, 0);
        assert!(!e.set_edge_color(Some(red), 0), "root has no incoming edge");
        assert!(e.set_text_color(Some(Color::rgba(1, 2, 3, 4)), 20));
        assert_eq!(
            e.doc.expect_node(root).text_color,
            Some(Color::rgb(1, 2, 3))
        );
        let child = e.add_child(30).unwrap();
        e.set_edit_text("C");
        e.commit_edit(30);
        e.select_node(child, 30);
        assert!(e.set_edge_color(Some(red), 40));
        assert_eq!(e.doc.expect_node(child).edge_color, Some(red));
        assert_eq!(e.doc.expect_node(child).modified_ms, Some(40));
        assert!(!e.set_edge_color(Some(red), 41)); // no-op
        let undo_before = e.undo_len();
        assert!(e.set_background_color(Some(red), 40));
        assert!(e.set_text_color(Some(Color::rgb(0, 0, 255)), 40));
        assert!(e.set_edge_color(None, 50));
        assert!(e.reset_colors(60));
        assert!(e.doc.expect_node(child).text_color.is_none());
        assert!(e.doc.expect_node(child).background_color.is_none());
        assert!(e.doc.expect_node(child).edge_color.is_none());
        assert!(!e.reset_colors(70));
        assert!(e.undo_len() > undo_before);
    }

    #[test]
    fn fold_commands_undo_and_selection() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let child = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        let grand = e.add_child(0).unwrap();
        e.set_edit_text("A1");
        e.commit_edit(0);
        // Root has child, child has grand; selected grand.
        assert!(e.fold_all());
        assert!(e.doc.expect_node(child).folded);
        assert!(!e.doc.expect_node(grand).folded, "leaf is not folded");
        assert_eq!(e.selection, root);
        assert!(!e.fold_all(), "already folded -> no-op");
        assert!(e.unfold_all());
        assert!(!e.doc.expect_node(child).folded);

        // Shift+Space semantics
        e.select_node(child, 0);
        assert!(e.set_folded(child, true));
        let l = layout(&e);
        assert!(e.unfold_and_select_first_child(&l));
        assert!(!e.doc.expect_node(child).folded);
        assert_eq!(e.selection, grand);
    }

    #[test]
    fn save_point_and_history_eviction() {
        let mut e = Editor::new(0);
        e.mark_saved();
        assert!(!e.dirty());
        e.set_text_color(Some(Color::rgb(1, 1, 1)), 1);
        assert!(e.dirty());
        assert!(e.undo());
        assert!(!e.dirty());
        assert!(e.redo());
        assert!(e.dirty());
        e.mark_saved();
        assert!(!e.dirty());
        // Evict savepoint with >100 new changes.
        for i in 0..105 {
            let c = Color::rgb((i % 250) as u8 + 1, 2, 3);
            e.set_text_color(Some(c), 10 + i);
        }
        assert!(e.dirty());
        for _ in 0..HISTORY_LIMIT {
            e.undo();
        }
        assert!(e.dirty(), "save point evicted -> stays dirty");
    }

    #[test]
    fn viewport_transforms_zoom_pan_fit() {
        let mut vp = Viewport::new(800.0, 600.0);
        let (sx, sy) = vp.world_to_screen(10.0, -5.0);
        let (wx, wy) = vp.screen_to_world(sx, sy);
        assert!((wx - 10.0).abs() < 0.001);
        assert!((wy + 5.0).abs() < 0.001);

        // Zoom about pointer keeps world point fixed.
        let before = vp.screen_to_world(600.0, 200.0);
        vp.zoom_about(2.0, 600.0, 200.0);
        let after = vp.screen_to_world(600.0, 200.0);
        assert!((before.0 - after.0).abs() < 0.001);
        assert!((before.1 - after.1).abs() < 0.001);
        assert_eq!(vp.zoom, 2.0);

        // Clamp max/min.
        vp.zoom_about(100.0, 400.0, 300.0);
        assert_eq!(vp.zoom, MAX_ZOOM);
        vp.zoom_about(0.0001, 400.0, 300.0);
        assert_eq!(vp.zoom, MIN_ZOOM);

        // Resize keeps center world point.
        vp.zoom = 1.0;
        vp.camera_x = 25.0;
        vp.camera_y = -10.0;
        vp.set_size(1200.0, 800.0);
        assert_eq!(vp.camera_x, 25.0);
        assert_eq!(vp.camera_y, -10.0);

        // Pan moves content by delta.
        let mut vp2 = Viewport::new(800.0, 600.0);
        vp2.zoom = 2.0;
        let (x0, _) = vp2.world_to_screen(0.0, 0.0);
        vp2.pan(100.0, 0.0);
        let (x1, _) = vp2.world_to_screen(0.0, 0.0);
        assert!((x1 - x0 - 100.0).abs() < 0.001);

        // Fit large bounds below 100%.
        let mut vp3 = Viewport::new(800.0, 600.0);
        let bounds = Rect::new(-2000.0, -1000.0, 4000.0, 2000.0);
        vp3.fit(bounds);
        assert!(vp3.zoom < 1.0 && vp3.zoom >= MIN_ZOOM);
        let (cx, cy) = vp3.world_to_screen(0.0, 0.0);
        assert!((cx - 400.0).abs() < 0.01);
        assert!((cy - 300.0).abs() < 0.01);

        // Fit small bounds never above 100%.
        let mut vp4 = Viewport::new(800.0, 600.0);
        vp4.fit(Rect::new(-10.0, -10.0, 20.0, 20.0));
        assert_eq!(vp4.zoom, 1.0);
    }

    #[test]
    fn ensure_visible_pans_minimally() {
        let mut vp = Viewport::new(800.0, 600.0);
        // Node completely off to the right.
        let target = Rect::new(1000.0, 0.0, 80.0, 30.0);
        vp.ensure_visible(target, 32.0);
        let s = vp.world_rect_to_screen(target);
        assert!((s.right() - (800.0 - 32.0)).abs() < 0.01);
        // Already visible node does not move camera.
        let cam = (vp.camera_x, vp.camera_y);
        vp.ensure_visible(target, 32.0);
        assert_eq!((vp.camera_x, vp.camera_y), cam);
        // Oversized node aligns top-left with margin.
        let huge = Rect::new(0.0, 0.0, 2000.0, 100.0);
        vp.ensure_visible(huge, 32.0);
        let s2 = vp.world_rect_to_screen(huge);
        assert!((s2.left() - 32.0).abs() < 0.01);
        assert!((s2.top() - 32.0).abs() < 0.01);
    }

    #[test]
    fn keyboard_zoom_anchors_center_and_clamps() {
        let mut e = Editor::new(0);
        e.viewport.set_size(800.0, 600.0);
        let l = layout(&e);
        let center_world = e.viewport.screen_to_world(400.0, 300.0);
        e.zoom_in(&l);
        assert_eq!(e.viewport.zoom, 1.25);
        let after = e.viewport.screen_to_world(400.0, 300.0);
        assert!((after.0 - center_world.0).abs() < 0.001);
        assert!((after.1 - center_world.1).abs() < 0.001);
        e.actual_size(&l);
        assert_eq!(e.viewport.zoom_percent(), 100);
        for _ in 0..100 {
            e.viewport.zoom_keyboard(2.0, None);
        }
        assert_eq!(e.viewport.zoom, MAX_ZOOM);
        for _ in 0..100 {
            e.viewport.zoom_keyboard(0.5, None);
        }
        assert_eq!(e.viewport.zoom, MIN_ZOOM);
    }

    #[test]
    fn horizontal_navigation_is_tree_aware_and_vertical_uses_closest_node() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let a = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        e.doc.expect_node_mut(a).side = Side::Right;
        e.select_node(root, 0);
        let l = e.add_child(0).unwrap();
        e.set_edit_text("L");
        e.commit_edit(0);
        e.doc.expect_node_mut(l).side = Side::Left;
        e.select_node(root, 0);
        let c = e.add_child(0).unwrap();
        e.set_edit_text("C");
        e.commit_edit(0);
        e.doc.expect_node_mut(c).side = Side::Right;
        e.select_node(a, 0);
        let a1 = e.add_child(0).unwrap();
        e.set_edit_text("A1");
        e.commit_edit(0);
        e.select_node(a, 0);
        let a2 = e.add_child(0).unwrap();
        e.set_edit_text("A2");
        e.commit_edit(0);
        let lay = layout(&e);

        // Root: Right selects first right-side child, Left selects first left-side child.
        e.select_node(root, 0);
        assert!(e.navigate(Direction::Right, &lay));
        assert_eq!(e.selection, a);
        e.select_node(root, 0);
        assert!(e.navigate(Direction::Left, &lay));
        assert_eq!(e.selection, l);
        // Left-side child: Right moves inward to parent; no children so Left stays.
        assert!(e.navigate(Direction::Right, &lay));
        assert_eq!(e.selection, root);
        e.select_node(l, 0);
        assert!(!e.navigate(Direction::Left, &lay));
        assert_eq!(e.selection, l);
        // Right-side child with children: Right enters first child, Left returns to parent.
        e.select_node(a, 0);
        assert!(e.navigate(Direction::Right, &lay));
        assert_eq!(e.selection, a1);
        assert!(e.navigate(Direction::Left, &lay));
        assert_eq!(e.selection, a);
        // Up/Down move to the closest visible node in that direction; every vertical
        // move must strictly decrease/increase center Y.
        let center_y = |layout: &LayoutResult, id: NodeId| layout.rect(id).unwrap().center_y();
        e.select_node(a2, 0);
        assert!(e.navigate(Direction::Up, &lay));
        assert!(center_y(&lay, e.selection) < center_y(&lay, a2));
        assert_eq!(e.selection, a1);
        // Topmost node has nothing above it.
        assert!(!e.navigate(Direction::Up, &lay));
        assert_eq!(e.selection, a1);
        // From the bottom child of A, Down picks the closest node below (C's column),
        // never an upward jump.
        e.select_node(a2, 0);
        let before_y = center_y(&lay, e.selection);
        if e.navigate(Direction::Down, &lay) {
            assert!(center_y(&lay, e.selection) > before_y);
        }
        // Closest-node test in two vertically stacked branches.
        let mut e2 = Editor::new(0);
        let root2 = e2.doc.root_id();
        let branch_a = e2.add_child(0).unwrap();
        e2.set_edit_text("A");
        e2.commit_edit(0);
        e2.doc.expect_node_mut(branch_a).side = Side::Right;
        e2.select_node(branch_a, 0);
        let a1b = e2.add_child(0).unwrap();
        e2.set_edit_text("A1");
        e2.commit_edit(0);
        e2.select_node(branch_a, 0);
        let a2b = e2.add_child(0).unwrap();
        e2.set_edit_text("A2");
        e2.commit_edit(0);
        e2.select_node(root2, 0);
        let branch_c = e2.add_child(0).unwrap();
        e2.set_edit_text("C");
        e2.commit_edit(0);
        e2.doc.expect_node_mut(branch_c).side = Side::Right;
        e2.select_node(branch_c, 0);
        let c1 = e2.add_child(0).unwrap();
        e2.set_edit_text("C1");
        e2.commit_edit(0);
        e2.select_node(branch_c, 0);
        let _c2 = e2.add_child(0).unwrap();
        e2.set_edit_text("C2");
        e2.commit_edit(0);
        let lay2 = layout(&e2);
        e2.select_node(a2b, 0);
        assert!(e2.navigate(Direction::Down, &lay2));
        assert_eq!(
            e2.selection, c1,
            "Down from A2 must select closest node C1, not branch root C"
        );
        assert!(e2.navigate(Direction::Up, &lay2));
        assert_eq!(
            e2.selection, a2b,
            "Up from C1 must return to closest node A2"
        );
        let _ = (a1b, c, l, root);
    }

    #[test]
    fn outward_arrow_unfolds_first_then_moves() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let a = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        e.doc.expect_node_mut(a).side = Side::Right;
        let a1 = e.add_child(0).unwrap();
        e.set_edit_text("A1");
        e.commit_edit(0);
        e.select_node(a, 0);
        assert!(e.set_folded(a, true));
        let lay = layout(&e);
        assert!(e.navigate(Direction::Right, &lay));
        assert!(!e.doc.expect_node(a).folded);
        assert_eq!(e.selection, a);
        let lay2 = layout(&e);
        assert!(e.navigate(Direction::Right, &lay2));
        assert_eq!(e.selection, a1);
        let _ = root;
    }

    #[test]
    fn reveal_on_navigation_and_selection_after_operations() {
        let mut e = Editor::new(0);
        e.viewport.set_size(200.0, 100.0);
        let root = e.doc.root_id();
        let mut last = root;
        for i in 0..8 {
            e.select_node(last, 0);
            let n = e.add_child(0).unwrap();
            e.set_edit_text(&format!("node {i} with wide text"));
            e.commit_edit(0);
            last = n;
        }
        let lay = layout(&e);
        e.select_node(root, 0);
        e.viewport.camera_x = 0.0;
        e.viewport.camera_y = 0.0;
        e.selection = last;
        // Manually move selection to an off-screen node via navigate? Just call reveal.
        e.reveal_selected(&lay);
        let s = e.viewport.world_rect_to_screen(lay.rect(last).unwrap());
        assert!(s.left() >= 31.0 && s.top() >= 31.0);
    }

    #[test]
    fn initial_view_rules() {
        let mut e = Editor::new(0);
        e.viewport.set_size(800.0, 600.0);
        let l = layout(&e);
        e.viewport.zoom = 3.0;
        e.initial_view_new(&l);
        assert_eq!(e.viewport.zoom, 1.0);
        assert_eq!(
            e.viewport.camera_x,
            l.rect(e.doc.root_id()).unwrap().center_x() as f64
        );

        // Large map opens fitted below 100%.
        let mut e2 = Editor::new(0);
        e2.viewport.set_size(400.0, 300.0);
        let root = e2.doc.root_id();
        for i in 0..12 {
            let _n = e2.add_child(0).unwrap();
            e2.set_edit_text(&format!("branch {i} long"));
            e2.commit_edit(0);
            e2.select_node(root, 0);
        }
        let l2 = layout(&e2);
        e2.initial_view_open(&l2);
        assert!(e2.viewport.zoom < 1.0);

        let e3 = Editor::new(0);
        let mut e3 = e3;
        e3.viewport.set_size(2000.0, 1500.0);
        let l3 = layout(&e3);
        e3.initial_view_open(&l3);
        assert_eq!(e3.viewport.zoom, 1.0);
    }

    #[test]
    fn hit_test_nodes_and_fold_indicator() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let a = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        e.select_node(a, 0);
        let a1 = e.add_child(0).unwrap();
        e.set_edit_text("A1");
        e.commit_edit(0);
        e.viewport.set_size(800.0, 600.0);
        let l = layout(&e);
        let r = l.rect(a).unwrap();
        let s = e.viewport.world_rect_to_screen(r);
        let hit = e.hit_test_screen(s.center_x(), s.center_y(), &l);
        assert_eq!(hit, Some((a, false)));
        let (icx, icy) = e.fold_indicator_center(a, &l).unwrap();
        let (sx, sy) = e.viewport.world_to_screen(icx as f64, icy as f64);
        let hit2 = e.hit_test_screen(sx as f32, sy as f32, &l);
        assert_eq!(hit2, Some((a, true)));
        let _ = a1;
        let _ = root;
    }

    #[test]
    fn fold_hides_nodes_from_navigation_and_hit_testing() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let a = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        let a1 = e.add_child(0).unwrap();
        e.set_edit_text("A1");
        e.commit_edit(0);
        e.select_node(root, 0);
        e.set_folded(a, true);
        let l = layout(&e);
        assert!(l.rect(a1).is_none());
        assert!(!l.visible.contains(&a1));
        assert_eq!(e.hit_test_screen(9999.0, 9999.0, &l), None);
        let _ = root;
    }

    #[test]
    fn undo_redo_selection_targets_affected_nodes() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        // Create A, B, and child A1.
        let a = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        e.select_node(root, 0);
        let b = e.add_child(0).unwrap();
        e.set_edit_text("B");
        e.commit_edit(0);
        e.select_node(root, 0);
        let a2 = e.add_child(0).unwrap();
        e.set_edit_text("A2");
        e.commit_edit(0);
        // Select B, delete it, then select root and undo -> restored B selected.
        e.select_node(b, 0);
        assert!(e.delete_selected());
        assert_eq!(e.selection, root);
        e.select_node(a, 0);
        assert!(e.undo());
        assert_eq!(e.selection, b);
        // Redo delete removes B again and falls back to its parent root.
        assert!(e.redo());
        assert!(!e.doc.contains(b));
        assert_eq!(e.selection, root);

        // Creation undo/redo selection with selection changed before undo.
        e.select_node(a, 0);
        let created = e.add_child(0).unwrap();
        e.set_edit_text("A3");
        e.commit_edit(0);
        e.select_node(root, 0);
        assert!(e.undo());
        assert!(!e.doc.contains(created));
        assert_eq!(e.selection, a);
        assert!(e.redo());
        assert!(e.doc.contains(created));
        assert_eq!(e.selection, created);

        // Edit: select another node before undo; both undo and redo select affected node.
        e.select_node(a2, 0);
        let target = a2;
        // a2 was created as child of root (renamed A2); edit it.
        e.select_node(target, 0);
        assert!(e.begin_edit());
        e.set_edit_text("A2-edited");
        assert!(e.commit_edit(10));
        e.select_node(root, 0);
        assert!(e.undo());
        assert_eq!(e.selection, target);
        assert_eq!(e.doc.expect_node(target).text, "A2");
        assert!(e.redo());
        assert_eq!(e.selection, target);
        assert_eq!(e.doc.expect_node(target).text, "A2-edited");
        let _ = a;
    }

    #[test]
    fn timestamps_only_change_for_text_and_color_edits() {
        let mut e = Editor::new(100);
        let root = e.doc.root_id();
        assert_eq!(e.doc.expect_node(root).created_ms, Some(100));
        assert_eq!(e.doc.expect_node(root).modified_ms, Some(100));
        let a = e.add_child(200).unwrap();
        e.set_edit_text("A");
        e.commit_edit(250);
        assert_eq!(e.doc.expect_node(a).created_ms, Some(200));
        assert_eq!(e.doc.expect_node(a).modified_ms, Some(250));
        let _a_child = e.add_child(260).unwrap();
        e.set_edit_text("A child");
        e.commit_edit(260);
        e.select_node(root, 250);
        let _b = e.add_child(300).unwrap();
        e.set_edit_text("B");
        e.commit_edit(300);
        e.select_node(a, 300);
        // Structural move / promote / demote / fold do not change timestamps.
        assert!(e.move_selected_down());
        assert_eq!(e.doc.expect_node(a).modified_ms, Some(250));
        assert!(e.move_selected_up());
        assert!(e.toggle_fold_selected());
        assert_eq!(e.doc.expect_node(a).modified_ms, Some(250));
        assert!(e.toggle_fold_selected());
        assert_eq!(e.doc.expect_node(root).modified_ms, Some(100));
        // Color edit updates modified timestamp.
        assert!(e.set_text_color(Some(Color::rgb(1, 2, 3)), 900));
        assert_eq!(e.doc.expect_node(a).modified_ms, Some(900));
        assert_eq!(e.doc.expect_node(a).created_ms, Some(200));
    }

    #[test]
    fn fold_indicator_hit_area_has_minimum_screen_size_when_zoomed_out() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let a = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        e.select_node(a, 0);
        let _ = e.add_child(0).unwrap();
        e.set_edit_text("A1");
        e.commit_edit(0);
        e.select_node(root, 0);
        e.viewport.set_size(800.0, 600.0);
        e.viewport.zoom = 0.25;
        let l = layout(&e);
        let (icx, icy) = e.fold_indicator_center(a, &l).unwrap();
        let (sx, sy) = e.viewport.world_to_screen(icx as f64, icy as f64);
        // 7 screen px away is outside the drawn 1.75px circle but inside 8px minimum hit radius.
        let hit = e.hit_test_screen(sx as f32 + 7.0, sy as f32, &l);
        assert_eq!(hit, Some((a, true)));
    }

    #[test]
    fn left_side_folded_node_unfolds_with_left_arrow() {
        let mut e = Editor::new(0);
        let left = e.add_child(0).unwrap();
        e.set_edit_text("L");
        e.commit_edit(0);
        e.doc.expect_node_mut(left).side = Side::Left;
        let child = e.add_child(0).unwrap();
        e.set_edit_text("L1");
        e.commit_edit(0);
        e.select_node(left, 0);
        assert!(e.set_folded(left, true));
        let l = layout(&e);
        assert!(e.navigate(Direction::Left, &l));
        assert!(!e.doc.expect_node(left).folded);
        assert_eq!(e.selection, left);
        let l2 = layout(&e);
        assert!(e.navigate(Direction::Left, &l2));
        assert_eq!(e.selection, child);
    }

    #[test]
    fn edit_on_new_node_committed_empty_keeps_node() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let child = e.add_child(5).unwrap();
        assert!(e.commit_edit(6));
        assert!(e.doc.contains(child));
        assert_eq!(e.doc.children(root), &[child]);
        assert_eq!(e.doc.expect_node(child).text, "");
        assert!(e.dirty());
    }

    #[test]
    fn navigation_history_roundtrip_and_bounds() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let a = e.add_child(0).unwrap();
        e.set_edit_text("A");
        e.commit_edit(0);
        e.doc.expect_node_mut(a).side = Side::Right;
        e.select_node(a, 0);
        let a1 = e.add_child(0).unwrap();
        e.set_edit_text("A1");
        e.commit_edit(0);
        e.select_node(a, 0);
        let a2 = e.add_child(0).unwrap();
        e.set_edit_text("A2");
        e.commit_edit(0);
        let lay = layout(&e);

        // Left-left-right-right returns to the exact starting child (A2), not A1.
        e.selection = a2;
        e.clear_navigation_history();
        assert!(e.navigate(Direction::Left, &lay));
        assert_eq!(e.selection, a);
        assert!(e.navigate(Direction::Left, &lay));
        assert_eq!(e.selection, root);
        assert!(e.navigate(Direction::Right, &lay));
        assert_eq!(e.selection, a);
        assert!(e.navigate(Direction::Right, &lay));
        assert_eq!(e.selection, a2);
        assert_eq!(e.navigation_history_len(), 0);

        // A non-navigation selection change forgets the navigation path.
        assert!(e.navigate(Direction::Left, &lay));
        assert_eq!(e.selection, a);
        e.select_node(root, 0);
        assert_eq!(e.navigation_history_len(), 0);
        assert!(e.navigate(Direction::Right, &lay));
        assert_eq!(e.selection, a);
        assert!(e.navigate(Direction::Right, &lay));
        assert_eq!(e.selection, a1);

        // History is capped at the last 50 movements.
        let mut h = Editor::new(0);
        let hroot = h.doc.root_id();
        let mut parent = hroot;
        let mut chain = Vec::new();
        for i in 1..=50 {
            let id = h.doc.insert_new_node(parent, None, format!("n{i}"), 0);
            if i == 1 {
                h.doc.expect_node_mut(id).side = Side::Right;
            }
            chain.push(id);
            parent = id;
        }
        let n50 = parent;
        let first_child = h.doc.insert_new_node(n50, None, "First".into(), 0);
        let n51 = h.doc.insert_new_node(n50, None, "n51".into(), 0);
        let mut p = n51;
        for i in 52..=60 {
            let id = h.doc.insert_new_node(p, None, format!("n{i}"), 0);
            p = id;
        }
        let n60 = p;
        let hlay = layout(&h);
        h.selection = n60;
        for _ in 0..60 {
            assert!(h.navigate(Direction::Left, &hlay));
        }
        assert_eq!(h.selection, hroot);
        assert_eq!(h.navigation_history_len(), NAVIGATION_HISTORY_LIMIT);
        assert_eq!(h.right_history.len(), NAVIGATION_HISTORY_LIMIT);
        assert_eq!(h.left_history.len(), 0);
        for _ in 0..50 {
            assert!(h.navigate(Direction::Right, &hlay));
        }
        assert_eq!(h.selection, n50);
        assert_eq!(h.navigation_history_len(), 0);
        // The 51st Right is a normal move to n50's first child, proving the oldest
        // movement was forgotten.
        assert!(h.navigate(Direction::Right, &hlay));
        assert_eq!(h.selection, first_child);
        let _ = n51;
    }

    #[test]
    fn separate_left_right_histories_survive_crossing_root() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let add = |e: &mut Editor, parent: NodeId, text: &str| -> NodeId {
            e.selection = parent;
            let id = e.add_child(0).unwrap();
            e.set_edit_text(text);
            e.commit_edit(0);
            id
        };
        let l1 = add(&mut e, root, "L1");
        e.doc.expect_node_mut(l1).side = Side::Left;
        let lb1 = add(&mut e, l1, "LB1");
        let lb2 = add(&mut e, l1, "LB2");
        let l2 = add(&mut e, root, "L2");
        e.doc.expect_node_mut(l2).side = Side::Left;
        let r1 = add(&mut e, root, "R1");
        e.doc.expect_node_mut(r1).side = Side::Right;
        let ra = add(&mut e, r1, "RA");
        let rb = add(&mut e, r1, "RB");
        let r2 = add(&mut e, root, "R2");
        e.doc.expect_node_mut(r2).side = Side::Right;
        let lay = layout(&e);

        // Leave the left side from the second left child L2, detour through the
        // right branch (R1 -> RA -> RB -> R1 -> root), then press Left: must
        // restore L2, not the first left child L1.
        e.selection = l2;
        e.clear_navigation_history();
        assert!(e.navigate(Direction::Right, &lay)); // L2 -> root
        assert_eq!(e.selection, root);
        assert!(e.navigate(Direction::Right, &lay)); // root -> R1
        assert_eq!(e.selection, r1);
        assert!(e.navigate(Direction::Right, &lay)); // R1 -> RA
        assert_eq!(e.selection, ra);
        assert!(e.navigate(Direction::Down, &lay)); // RA -> RB (breaks backtrack)
        assert_eq!(e.selection, rb);
        assert!(e.navigate(Direction::Left, &lay)); // RB -> R1
        assert_eq!(e.selection, r1);
        assert!(e.navigate(Direction::Left, &lay)); // R1 -> root
        assert_eq!(e.selection, root);
        assert!(e.navigate(Direction::Left, &lay)); // root -> last left position L2
        assert_eq!(e.selection, l2);

        // Symmetric: leave the right side from the second right child R2, detour
        // through the left branch, then press Right from root to restore R2.
        e.selection = r2;
        e.clear_navigation_history();
        assert!(e.navigate(Direction::Left, &lay)); // R2 -> root
        assert_eq!(e.selection, root);
        assert!(e.navigate(Direction::Left, &lay)); // root -> L1
        assert_eq!(e.selection, l1);
        assert!(e.navigate(Direction::Left, &lay)); // L1 -> LB1
        assert_eq!(e.selection, lb1);
        assert!(e.navigate(Direction::Down, &lay)); // LB1 -> LB2
        assert_eq!(e.selection, lb2);
        assert!(e.navigate(Direction::Right, &lay)); // LB2 -> L1
        assert_eq!(e.selection, l1);
        assert!(e.navigate(Direction::Right, &lay)); // L1 -> root
        assert_eq!(e.selection, root);
        assert!(e.navigate(Direction::Right, &lay)); // root -> last right position R2
        assert_eq!(e.selection, r2);
    }

    #[test]
    fn vertical_navigation_stays_on_indentation_level_until_boundary() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let add = |e: &mut Editor, parent: NodeId, text: &str| -> NodeId {
            e.selection = parent;
            let id = e.add_child(0).unwrap();
            e.set_edit_text(text);
            e.commit_edit(0);
            id
        };
        let a = add(&mut e, root, "A");
        e.doc.expect_node_mut(a).side = Side::Right;
        let a1 = add(&mut e, a, "A1");
        let a2 = add(&mut e, a, "A2");
        let b = add(&mut e, root, "B");
        e.doc.expect_node_mut(b).side = Side::Right;
        let b1 = add(&mut e, b, "B1");
        let b2 = add(&mut e, b, "B2");
        let lay = layout(&e);
        let depth = |e: &Editor, id: NodeId| e.doc.depth(id);
        assert_eq!(depth(&e, a), 1);
        assert_eq!(depth(&e, a1), 2);
        assert_eq!(depth(&e, b), 1);

        // Same indentation level first: A1 -> A2 -> B1 -> B2, all depth 2.
        e.selection = a1;
        e.clear_navigation_history();
        assert!(e.navigate(Direction::Down, &lay));
        assert_eq!(e.selection, a2);
        assert_eq!(depth(&e, e.selection), 2);
        assert!(e.navigate(Direction::Down, &lay));
        assert_eq!(
            e.selection, b1,
            "move to same-depth node in next branch, not branch root B"
        );
        assert_eq!(depth(&e, e.selection), 2);
        assert!(e.navigate(Direction::Down, &lay));
        assert_eq!(e.selection, b2);
        assert_eq!(depth(&e, e.selection), 2);
        // Bottom boundary: no depth-2 node below; no different-level node below either.
        assert!(!e.navigate(Direction::Down, &lay));
        assert_eq!(e.selection, b2);

        // Depth-1 siblings A -> B without descending into A's children.
        e.selection = a;
        e.clear_navigation_history();
        assert!(e.navigate(Direction::Down, &lay));
        assert_eq!(e.selection, b);
        assert_eq!(depth(&e, e.selection), 1);
        // B is the bottom of depth 1; Down may now change level and descend.
        assert!(e.navigate(Direction::Down, &lay));
        assert_eq!(e.selection, b2);
        assert_eq!(depth(&e, e.selection), 2);
        let _ = (b1, a2);
    }

    #[test]
    fn left_right_never_skip_indentation_levels_and_restore_deep_path() {
        let mut e = Editor::new(0);
        let root = e.doc.root_id();
        let l1 = e.doc.insert_new_node(root, None, "L1".into(), 0);
        e.doc.expect_node_mut(l1).side = Side::Left;
        let l2 = e.doc.insert_new_node(l1, None, "L2".into(), 0);
        let l3 = e.doc.insert_new_node(l2, None, "L3".into(), 0);
        let lay = layout(&e);
        let depth = |e: &Editor, id: NodeId| e.doc.depth(id);

        // Walk from L3 (depth 3) to the root one level at a time.
        e.selection = l3;
        e.clear_navigation_history();
        for expected in [l2, l1, root] {
            let before = depth(&e, e.selection);
            assert!(e.navigate(Direction::Right, &lay));
            assert_eq!(e.selection, expected);
            assert_eq!((depth(&e, e.selection) as i32 - before as i32).abs(), 1);
        }
        // Left from root enters only the direct child L1, then follows remembered
        // children one indentation level per press back to L3.
        for expected in [l1, l2, l3] {
            let before = depth(&e, e.selection);
            assert!(e.navigate(Direction::Left, &lay));
            assert_eq!(e.selection, expected);
            assert_eq!((depth(&e, e.selection) as i32 - before as i32).abs(), 1);
        }
    }
}
