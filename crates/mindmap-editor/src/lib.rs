//! Headless editor controller: commands, selection, undo/redo, navigation, viewport.

use std::collections::VecDeque;

use mindmap_layout::{FOLD_INDICATOR_OFFSET, FOLD_INDICATOR_RADIUS, LayoutResult};
use mindmap_model::{ChangeSet, Color, Document, NodeId, Side, TextSource};

mod navigation;
mod viewport;

pub use viewport::Viewport;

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

/// Editor state captured when a document change starts.
#[derive(Debug, Clone, Copy)]
struct Transaction {
    selection: NodeId,
    state_id: u64,
}

/// One undo/redo step: the document change to revert plus the editor state to restore.
#[derive(Debug, Clone)]
struct HistoryEntry {
    change: ChangeSet,
    selection: NodeId,
    state_id: u64,
    affected: NodeId,
    fallback: NodeId,
}

/// An in-progress text edit. The document records all changes made while it is open.
#[derive(Debug, Clone)]
pub struct EditSession {
    node: NodeId,
    original_text: String,
    before: Transaction,
    is_new: bool,
}

impl EditSession {
    /// The node being edited.
    pub fn node(&self) -> NodeId {
        self.node
    }

    /// The node text when the edit started.
    pub fn original_text(&self) -> &str {
        &self.original_text
    }

    /// True when the edit belongs to a node created by this session.
    pub fn is_new(&self) -> bool {
        self.is_new
    }
}

/// Headless editing controller for one document.
///
/// The document, selection and edit session are private so every change goes
/// through an editor command and lands in the undo history. The viewport is
/// public view state without document invariants.
pub struct Editor {
    doc: Document,
    selection: NodeId,
    edit: Option<EditSession>,
    pub viewport: Viewport,
    undo: VecDeque<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    state_id: u64,
    next_state_id: u64,
    saved_state_id: Option<u64>,
    nav_history: VecDeque<navigation::NavigationStep>,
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
            undo: VecDeque::new(),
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
            undo: VecDeque::new(),
            redo: Vec::new(),
            state_id,
            next_state_id: 2,
            saved_state_id: if dirty { None } else { Some(state_id) },
            nav_history: VecDeque::new(),
            left_history: VecDeque::new(),
            right_history: VecDeque::new(),
        }
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    /// Consumes the editor and returns its document (an open edit is committed).
    pub fn into_document(mut self, now_ms: i64) -> Document {
        self.commit_edit(now_ms);
        self.doc
    }

    pub fn edit_session(&self) -> Option<&EditSession> {
        self.edit.as_ref()
    }

    pub fn is_editing(&self) -> bool {
        self.edit.is_some()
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

    fn begin_transaction(&mut self) -> Transaction {
        self.doc.begin_change();
        Transaction {
            selection: self.selection,
            state_id: self.state_id,
        }
    }

    /// Reverts everything recorded since `begin_transaction` without touching history.
    fn abort_transaction(&mut self, tx: Transaction) {
        let change = self.doc.end_change();
        self.doc.revert(change);
        self.selection = tx.selection;
    }

    fn allocate_state(&mut self) -> u64 {
        let id = self.next_state_id;
        self.next_state_id = self.next_state_id.saturating_add(1);
        self.state_id = id;
        id
    }

    fn finish_change(&mut self, tx: Transaction) {
        let affected = self.selection;
        let fallback = self
            .doc
            .parent(affected)
            .unwrap_or_else(|| self.doc.root_id());
        self.finish_change_with(tx, affected, fallback);
    }

    fn finish_change_with(&mut self, tx: Transaction, affected: NodeId, fallback: NodeId) {
        let change = self.doc.end_change();
        self.undo.push_back(HistoryEntry {
            change,
            selection: tx.selection,
            state_id: tx.state_id,
            affected,
            fallback,
        });
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.pop_front();
        }
        self.redo.clear();
        self.allocate_state();
    }

    /// Reverts `entry` and returns the entry that re-applies it.
    fn apply_history_entry(&mut self, entry: HistoryEntry) -> HistoryEntry {
        let inverse = HistoryEntry {
            change: self.doc.revert(entry.change),
            selection: self.selection,
            state_id: self.state_id,
            affected: entry.affected,
            fallback: entry.fallback,
        };
        self.state_id = entry.state_id;
        let target = [entry.affected, entry.fallback, entry.selection]
            .into_iter()
            .find(|id| self.doc.contains(*id))
            .unwrap_or_else(|| self.doc.root_id());
        self.selection = self.doc.nearest_visible_ancestor(target);
        self.edit = None;
        inverse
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
        let Some(prev) = self.undo.pop_back() else {
            return false;
        };
        self.clear_navigation_history();
        let inverse = self.apply_history_entry(prev);
        self.redo.push(inverse);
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
        let inverse = self.apply_history_entry(next);
        self.undo.push_back(inverse);
        true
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
        let Some(original_text) = self.doc.node(node).map(|n| n.text.clone()) else {
            return false;
        };
        let before = self.begin_transaction();
        let session = EditSession {
            node,
            original_text,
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
        if self.doc.node(node_id).is_none_or(|node| node.text == text) {
            return false;
        }
        self.doc.expect_node_mut(node_id).text = text.to_string();
        true
    }

    pub fn commit_edit(&mut self, now_ms: i64) -> bool {
        let Some(session) = self.edit.take() else {
            return false;
        };
        let Some(node) = self.doc.node(session.node) else {
            self.abort_transaction(session.before);
            return false;
        };
        let changed = node.text != session.original_text;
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
            let change = self.doc.end_change();
            self.doc.revert(change);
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
        self.abort_transaction(session.before);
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
        let before = self.begin_transaction();
        // Unfold the parent so the new node is visible; include in this transaction.
        if self.doc.expect_node(parent).folded {
            self.doc.expect_node_mut(parent).folded = false;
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
            before,
            is_new: true,
        });
        Some(new_id)
    }

    pub fn add_child(&mut self, now_ms: i64) -> Option<NodeId> {
        self.begin_creation(self.selection, None, Side::Inherit, now_ms)
    }

    fn add_sibling(&mut self, offset: usize, now_ms: i64) -> Option<NodeId> {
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
        self.begin_creation(parent, Some(idx + offset), side, now_ms)
    }

    pub fn add_sibling_after(&mut self, now_ms: i64) -> Option<NodeId> {
        self.add_sibling(1, now_ms)
    }

    pub fn add_sibling_before(&mut self, now_ms: i64) -> Option<NodeId> {
        self.add_sibling(0, now_ms)
    }

    /// Appends a new branch on the given side of the root.
    pub fn add_root_branch(&mut self, side: Side, now_ms: i64) -> Option<NodeId> {
        self.begin_creation(self.doc.root_id(), None, side, now_ms)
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
        let Some(parent) = self.doc.parent(self.selection) else {
            return false;
        };
        let deleted = self.selection;
        let before = self.begin_transaction();
        if self.doc.remove_subtree(deleted).is_none() {
            self.abort_transaction(before);
            return false;
        }
        self.selection = parent;
        self.clear_navigation_history();
        self.finish_change_with(before, deleted, parent);
        true
    }

    pub fn can_move_up(&self) -> bool {
        if self.is_root_branch() {
            return self.root_branch_group().len() >= 2;
        }
        if self.edit.is_some() || self.selection == self.doc.root_id() {
            return false;
        }
        self.doc.child_index(self.selection).is_some_and(|i| i > 0)
    }

    pub fn can_move_down(&self) -> bool {
        if self.is_root_branch() {
            return self.root_branch_group().len() >= 2;
        }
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
        if self.is_root_branch() {
            return self.move_root_branch(-1);
        }
        self.swap_with_sibling(-1)
    }

    pub fn move_selected_down(&mut self) -> bool {
        if self.is_root_branch() {
            return self.move_root_branch(1);
        }
        self.swap_with_sibling(1)
    }

    fn is_root_branch(&self) -> bool {
        self.edit.is_none() && self.doc.parent(self.selection) == Some(self.doc.root_id())
    }

    fn root_branch_group(&self) -> Vec<NodeId> {
        let root = self.doc.root_id();
        let is_left = |c: NodeId| self.doc.expect_node(c).side == Side::Left;
        let selected_is_left = is_left(self.selection);
        self.doc
            .children(root)
            .iter()
            .copied()
            .filter(|c| is_left(*c) == selected_is_left)
            .collect()
    }

    /// Moves a root branch one slot up (-1) or down (+1) among the root branches drawn on
    /// the same side, wrapping first<->last; its side never changes. A branch alone on its
    /// side is a no-op: Freeplane would record a move across the left/right boundary as an
    /// invisible reorder, we don't, so no-ops never create undo entries.
    fn move_root_branch(&mut self, delta: isize) -> bool {
        let root = self.doc.root_id();
        let node = self.selection;
        let group = self.root_branch_group();
        if group.len() < 2 {
            return false;
        }
        let len = group.len();
        let Some(p) = group.iter().position(|c| *c == node) else {
            return false;
        };
        let dest = group[(p as isize + len as isize + delta) as usize % len];
        let Some(i) = self.doc.child_index(dest) else {
            return false;
        };
        let before = self.begin_transaction();
        if !self.doc.detach_subtree(node) || !self.doc.attach_subtree(node, root, Some(i)) {
            self.abort_transaction(before);
            return false;
        }
        self.clear_navigation_history();
        self.finish_change(before);
        true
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
        let before = self.begin_transaction();
        self.doc.swap_children(parent, idx, other);
        self.clear_navigation_history();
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
        let new_side = if grandparent == self.doc.root_id() {
            Self::resolved_side(layout, parent)
        } else {
            Side::Inherit
        };
        let before = self.begin_transaction();
        if !self.doc.detach_subtree(self.selection) {
            self.abort_transaction(before);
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
            self.abort_transaction(before);
            return false;
        }
        self.doc.expect_node_mut(self.selection).side = new_side;
        self.clear_navigation_history();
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
        let before = self.begin_transaction();
        if self.doc.expect_node(prev).folded {
            self.doc.expect_node_mut(prev).folded = false;
        }
        if !self.doc.detach_subtree(self.selection)
            || !self.doc.attach_subtree(self.selection, prev, None)
        {
            self.abort_transaction(before);
            return false;
        }
        self.doc.expect_node_mut(self.selection).side = Side::Inherit;
        self.clear_navigation_history();
        self.finish_change(before);
        true
    }

    /// Places a root branch on the given side (`POSITION`). Only valid for
    /// direct children of the root. Undoable; the selection is unchanged.
    pub fn set_branch_side(&mut self, node: NodeId, side: Side) -> bool {
        let root = self.doc.root_id();
        if self.edit.is_some() || self.doc.parent(node) != Some(root) {
            return false;
        }
        if self.doc.expect_node(node).side == side {
            return false;
        }
        let before = self.begin_transaction();
        self.doc.expect_node_mut(node).side = side;
        self.clear_navigation_history();
        self.finish_change_with(before, node, root);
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
        let before = self.begin_transaction();
        let node = self.doc.expect_node_mut(node_id);
        match kind {
            ColorKind::Text => node.text_color = target,
            ColorKind::Background => node.background_color = target,
            ColorKind::Edge => node.edge_color = target,
        }
        node.modified_ms = Some(now_ms);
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
        let before = self.begin_transaction();
        let node = self.doc.expect_node_mut(node_id);
        node.text_color = None;
        node.background_color = None;
        if !is_root {
            node.edge_color = None;
        }
        node.modified_ms = Some(now_ms);
        self.finish_change(before);
        true
    }

    pub fn can_toggle_fold(&self) -> bool {
        self.edit.is_none()
            && self
                .doc
                .node(self.selection)
                .is_some_and(|n| !n.children().is_empty())
    }

    pub fn set_folded(&mut self, node: NodeId, folded: bool) -> bool {
        if self.edit.is_some() {
            return false;
        }
        let Some(n) = self.doc.node(node) else {
            return false;
        };
        if n.folded == folded || (folded && n.children().is_empty()) {
            return false;
        }
        let before = self.begin_transaction();
        self.doc.expect_node_mut(node).folded = folded;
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
        let Some(first_child) = node.children().first().copied() else {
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
            .filter(|(_, n)| !n.children().is_empty() && !n.folded)
            .map(|(id, _)| id)
            .collect();
        if nodes.is_empty() {
            return false;
        }
        let before = self.begin_transaction();
        for id in nodes {
            self.doc.expect_node_mut(id).folded = true;
        }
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
        let before = self.begin_transaction();
        for id in nodes {
            self.doc.expect_node_mut(id).folded = false;
        }
        self.finish_change(before);
        true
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
        if n.children().is_empty() {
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
mod tests;
