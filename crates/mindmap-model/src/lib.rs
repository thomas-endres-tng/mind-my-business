//! Core data structures for mind-my-business.
//!
//! This crate is deliberately free of I/O and UI concerns. It owns the validated
//! tree model, node properties, and opaque preservation types for unsupported
//! XML content.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Internal, never-persisted node handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u32);

/// Opaque XML node preserved from a loaded `.mm` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawNode {
    Element(RawElement),
    Text(String),
    Comment(String),
    CData(String),
}

/// Opaque XML element preserved from a loaded `.mm` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawElement {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<RawNode>,
}

impl RawElement {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }
}

/// RGBA color with 8 bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn is_opaque(self) -> bool {
        self.a == 255
    }

    pub const fn to_opaque(self) -> Self {
        Self { a: 255, ..self }
    }

    /// Formats as `#rrggbb`, ignoring alpha.
    pub fn hex_rgb(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Parses `#rrggbb` into an opaque color.
    pub fn parse_rgb(s: &str) -> Option<Self> {
        let b = s.strip_prefix('#')?;
        if b.len() != 6 || !b.is_ascii() {
            return None;
        }
        let r = u8::from_str_radix(&b[0..2], 16).ok()?;
        let g = u8::from_str_radix(&b[2..4], 16).ok()?;
        let bl = u8::from_str_radix(&b[4..6], 16).ok()?;
        Some(Self::rgb(r, g, bl))
    }
}

/// Root-child placement side. Non-root nodes inherit the side of their branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Inherit,
    Left,
    Right,
}

/// Where a node's displayed text originated in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextSource {
    Text,
    Localized { key: String },
}

/// One node in the mind map tree.
///
/// Node properties are public. Identity (`xml_id`) and tree links (`parent`,
/// `children`) are private: once a node belongs to a [`Document`], only the
/// document can change them, which keeps the tree invariants intact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    xml_id: String,
    pub text: String,
    pub text_source: TextSource,
    pub created_ms: Option<i64>,
    pub modified_ms: Option<i64>,
    pub folded: bool,
    pub side: Side,
    pub text_color: Option<Color>,
    pub background_color: Option<Color>,
    pub edge_color: Option<Color>,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    pub unknown_attrs: Vec<(String, String)>,
    pub unknown_children: Vec<RawNode>,
    pub edge_unknown_attrs: Vec<(String, String)>,
}

impl Node {
    pub fn new(xml_id: String, text: String, now_ms: i64) -> Self {
        Self {
            xml_id,
            text,
            text_source: TextSource::Text,
            created_ms: Some(now_ms),
            modified_ms: Some(now_ms),
            folded: false,
            side: Side::Inherit,
            text_color: None,
            background_color: None,
            edge_color: None,
            parent: None,
            children: Vec::new(),
            unknown_attrs: Vec::new(),
            unknown_children: Vec::new(),
            edge_unknown_attrs: Vec::new(),
        }
    }

    pub fn xml_id(&self) -> &str {
        &self.xml_id
    }

    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    pub fn children(&self) -> &[NodeId] {
        &self.children
    }

    /// Replaces the persistent ID of a detached node (used while assembling a tree).
    pub fn with_xml_id(mut self, xml_id: String) -> Self {
        self.xml_id = xml_id;
        self
    }

    /// Sets the tree links of a detached node (used while assembling a tree).
    /// The result is checked by [`Document::from_parts`].
    pub fn with_links(mut self, parent: Option<NodeId>, children: Vec<NodeId>) -> Self {
        self.parent = parent;
        self.children = children;
        self
    }

    pub fn has_edge_content(&self) -> bool {
        self.edge_color.is_some() || !self.edge_unknown_attrs.is_empty()
    }
}

/// Metadata attached to the `<map>` element itself and unsupported map-level siblings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MapMeta {
    pub version: Option<String>,
    pub unknown_attrs: Vec<(String, String)>,
    pub before_root: Vec<RawNode>,
    pub after_root: Vec<RawNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    MissingRoot(NodeId),
    DuplicateId(String),
    EmptyId(NodeId),
    MultipleParents(NodeId),
    ParentLinkMismatch(NodeId),
    InvalidChild(NodeId, NodeId),
    Cycle(NodeId),
    Unreachable(NodeId),
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::MissingRoot(id) => write!(f, "document root {id:?} is missing"),
            ModelError::DuplicateId(id) => write!(f, "duplicate node ID `{id}`"),
            ModelError::EmptyId(id) => write!(f, "node {id:?} has an empty ID"),
            ModelError::MultipleParents(id) => write!(f, "node {id:?} has multiple parents"),
            ModelError::ParentLinkMismatch(id) => {
                write!(f, "node {id:?} parent/child links are inconsistent")
            }
            ModelError::InvalidChild(parent, child) => {
                write!(f, "node {parent:?} references missing child {child:?}")
            }
            ModelError::Cycle(id) => write!(f, "cycle detected at node {id:?}"),
            ModelError::Unreachable(id) => write!(f, "node {id:?} is not reachable from root"),
        }
    }
}

impl std::error::Error for ModelError {}

/// Before-images of everything a recorded change touched.
///
/// Produced by [`Document::end_change`]; applying it with [`Document::revert`]
/// restores the recorded state and yields the inverse change. Memory is
/// proportional to the touched nodes, not to the document size.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeSet {
    nodes: BTreeMap<NodeId, Option<Node>>,
    map_meta: Option<MapMeta>,
}

impl ChangeSet {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.map_meta.is_none()
    }

    /// Number of node before-images held by this change.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}

/// The validated mind map document.
///
/// All mutation goes through `Document` methods. While a change is being
/// recorded (see [`Document::begin_change`]), every mutable access stores the
/// before-image of the touched node so the change can be reverted exactly.
#[derive(Debug, Clone)]
pub struct Document {
    root: NodeId,
    nodes: BTreeMap<NodeId, Node>,
    next_internal_id: u32,
    next_xml_id: u64,
    map_meta: MapMeta,
    revision: u64,
    journal: Option<ChangeSet>,
}

/// Documents are equal when their content is equal; the revision counter and
/// any in-progress change recording are bookkeeping and not compared.
impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        self.root == other.root && self.nodes == other.nodes && self.map_meta == other.map_meta
    }
}

impl Eq for Document {}

impl Document {
    /// Creates a new single-root document with the default root text.
    pub fn new(now_ms: i64) -> Self {
        let root = NodeId(0);
        let mut doc = Self {
            root,
            nodes: BTreeMap::new(),
            next_internal_id: 1,
            next_xml_id: 1,
            map_meta: MapMeta {
                version: Some("mind-my-business 0.1.0".to_string()),
                ..MapMeta::default()
            },
            revision: 0,
            journal: None,
        };
        let xml_id = doc.generate_id();
        doc.nodes
            .insert(root, Node::new(xml_id, "New Mindmap".to_string(), now_ms));
        doc
    }

    /// Builds a document from parsed parts, computing ID allocator state and validating.
    pub fn from_parts(
        root: NodeId,
        nodes: BTreeMap<NodeId, Node>,
        map_meta: MapMeta,
    ) -> Result<Self, ModelError> {
        let next_internal_id = nodes
            .keys()
            .map(|id| id.0.saturating_add(1))
            .max()
            .unwrap_or(0);
        let max_suffix = nodes
            .values()
            .filter_map(|n| numeric_id_suffix(&n.xml_id))
            .max()
            .unwrap_or(0);
        let doc = Self {
            root,
            nodes,
            next_internal_id,
            next_xml_id: max_suffix.saturating_add(1),
            map_meta,
            revision: 0,
            journal: None,
        };
        doc.validate()?;
        Ok(doc)
    }

    pub fn root_id(&self) -> NodeId {
        self.root
    }

    /// Monotonic change counter; increases on every mutation (including undo/redo).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn map_meta(&self) -> &MapMeta {
        &self.map_meta
    }

    pub fn map_meta_mut(&mut self) -> &mut MapMeta {
        if let Some(journal) = self.journal.as_mut()
            && journal.map_meta.is_none()
        {
            journal.map_meta = Some(self.map_meta.clone());
        }
        self.touch();
        &mut self.map_meta
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// Mutable access to a node's properties. Counts as a change.
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        if !self.nodes.contains_key(&id) {
            return None;
        }
        self.record(id);
        self.touch();
        self.nodes.get_mut(&id)
    }

    /// Returns the node or panics. Callers must only pass validated node IDs.
    pub fn expect_node(&self, id: NodeId) -> &Node {
        self.nodes
            .get(&id)
            .expect("validated node id must exist in document")
    }

    /// Like [`Document::node_mut`] but panics for unknown IDs.
    pub fn expect_node_mut(&mut self, id: NodeId) -> &mut Node {
        self.node_mut(id)
            .expect("validated node id must exist in document")
    }

    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = (NodeId, &Node)> {
        self.nodes.iter().map(|(id, node)| (*id, node))
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(|n| n.parent)
    }

    pub fn children(&self, id: NodeId) -> &[NodeId] {
        self.node(id).map(|n| n.children.as_slice()).unwrap_or(&[])
    }

    pub fn child_index(&self, id: NodeId) -> Option<usize> {
        let parent = self.parent(id)?;
        self.children(parent).iter().position(|c| *c == id)
    }

    pub fn depth(&self, mut id: NodeId) -> usize {
        let mut d = 0;
        while let Some(p) = self.parent(id) {
            d += 1;
            id = p;
        }
        d
    }

    /// True if the node and all its ancestors are not folded. Iterative.
    pub fn is_visible(&self, id: NodeId) -> bool {
        if !self.contains(id) {
            return false;
        }
        let mut cur = id;
        while let Some(p) = self.parent(cur) {
            if self.expect_node(p).folded {
                return false;
            }
            cur = p;
        }
        true
    }

    /// Nearest visible ancestor (or the node itself if visible). Iterative.
    pub fn nearest_visible_ancestor(&self, id: NodeId) -> NodeId {
        if !self.contains(id) {
            return self.root;
        }
        let mut chain = Vec::new();
        let mut cur = id;
        while let Some(p) = self.parent(cur) {
            chain.push(p);
            cur = p;
        }
        // The folded node closest to the root is visible and hides everything below it.
        for ancestor in chain.iter().rev() {
            if self.expect_node(*ancestor).folded {
                return *ancestor;
            }
        }
        id
    }

    /// Visible nodes in pre-order (root first, children in order). Iterative.
    pub fn visible_nodes_preorder(&self) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![self.root];
        while let Some(id) = stack.pop() {
            out.push(id);
            let node = self.expect_node(id);
            if !node.folded {
                stack.extend(node.children.iter().rev());
            }
        }
        out
    }

    /// All node IDs in the subtree rooted at `id`, pre-order. Iterative.
    pub fn subtree_ids(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let Some(node) = self.nodes.get(&n) else {
                continue;
            };
            out.push(n);
            stack.extend(node.children.iter().rev());
        }
        out
    }

    /// Allocates the next `ID_<n>`. `next_xml_id` is always greater than every
    /// numeric ID suffix in the document, so this never collides and is O(1).
    fn generate_id(&mut self) -> String {
        let candidate = format!("ID_{}", self.next_xml_id);
        self.next_xml_id = self.next_xml_id.saturating_add(1);
        candidate
    }

    /// Inserts a fresh node under `parent` at `index` (or append when None).
    ///
    /// # Panics
    /// If `parent` is not part of the document.
    pub fn insert_new_node(
        &mut self,
        parent: NodeId,
        index: Option<usize>,
        text: String,
        now_ms: i64,
    ) -> NodeId {
        assert!(self.contains(parent), "parent must exist in document");
        let xml_id = self.generate_id();
        let id = NodeId(self.next_internal_id);
        self.next_internal_id = self.next_internal_id.saturating_add(1);
        self.record(id);
        self.record(parent);
        let mut node = Node::new(xml_id, text, now_ms);
        node.parent = Some(parent);
        self.nodes.insert(id, node);
        let siblings = &mut self.nodes.get_mut(&parent).expect("checked above").children;
        match index {
            Some(i) => siblings.insert(i.min(siblings.len()), id),
            None => siblings.push(id),
        }
        self.touch();
        id
    }

    /// Removes the subtree rooted at `id` (root cannot be removed).
    /// Returns the number of removed nodes.
    pub fn remove_subtree(&mut self, id: NodeId) -> Option<usize> {
        if id == self.root || !self.contains(id) {
            return None;
        }
        let parent = self.parent(id)?;
        self.record(parent);
        if let Some(parent_node) = self.nodes.get_mut(&parent) {
            parent_node.children.retain(|c| *c != id);
        }
        let ids = self.subtree_ids(id);
        for n in &ids {
            if let Some(node) = self.nodes.remove(n) {
                self.record_removed(*n, node);
            }
        }
        self.touch();
        Some(ids.len())
    }

    /// Swaps two children of `parent` by index. Returns false for invalid input.
    pub fn swap_children(&mut self, parent: NodeId, a: usize, b: usize) -> bool {
        let len = self.children(parent).len();
        if a >= len || b >= len {
            return false;
        }
        self.record(parent);
        self.nodes
            .get_mut(&parent)
            .expect("parent has children")
            .children
            .swap(a, b);
        self.touch();
        true
    }

    /// Detaches a node (with its subtree) from its parent without deleting it.
    /// The document is temporarily invalid until the node is re-attached.
    pub fn detach_subtree(&mut self, id: NodeId) -> bool {
        if id == self.root {
            return false;
        }
        let Some(parent) = self.parent(id) else {
            return false;
        };
        let Some(pos) = self.children(parent).iter().position(|c| *c == id) else {
            return false;
        };
        self.record(parent);
        self.record(id);
        self.nodes
            .get_mut(&parent)
            .expect("parent exists")
            .children
            .remove(pos);
        self.nodes.get_mut(&id).expect("node exists").parent = None;
        self.touch();
        true
    }

    /// Attaches an existing detached node under `parent` at `index`.
    pub fn attach_subtree(&mut self, id: NodeId, parent: NodeId, index: Option<usize>) -> bool {
        if !self.contains(id) || !self.contains(parent) || id == self.root {
            return false;
        }
        if self.expect_node(id).parent.is_some() {
            return false;
        }
        // Prevent attaching a node under its own descendant.
        let mut cur = Some(parent);
        while let Some(c) = cur {
            if c == id {
                return false;
            }
            cur = self.parent(c);
        }
        self.record(id);
        self.record(parent);
        self.nodes.get_mut(&id).expect("node exists").parent = Some(parent);
        let siblings = &mut self.nodes.get_mut(&parent).expect("parent exists").children;
        match index {
            Some(i) => siblings.insert(i.min(siblings.len()), id),
            None => siblings.push(id),
        }
        self.touch();
        true
    }

    // -----------------------------------------------------------------------
    // Change recording
    // -----------------------------------------------------------------------

    /// Starts recording before-images of all subsequent mutations.
    ///
    /// # Panics
    /// If a change is already being recorded.
    pub fn begin_change(&mut self) {
        assert!(self.journal.is_none(), "a change is already being recorded");
        self.journal = Some(ChangeSet::default());
    }

    pub fn is_recording_change(&self) -> bool {
        self.journal.is_some()
    }

    /// Stops recording and returns the recorded change (empty if none was active).
    pub fn end_change(&mut self) -> ChangeSet {
        self.journal.take().unwrap_or_default()
    }

    /// Restores the before-images in `change` and returns the inverse change,
    /// which re-applies what was just reverted.
    pub fn revert(&mut self, change: ChangeSet) -> ChangeSet {
        let mut inverse = ChangeSet::default();
        for (id, before) in change.nodes {
            if self.journal.is_some() {
                self.record(id);
            }
            let current = match before {
                Some(node) => self.nodes.insert(id, node),
                None => self.nodes.remove(&id),
            };
            inverse.nodes.insert(id, current);
        }
        if let Some(meta) = change.map_meta {
            if let Some(journal) = self.journal.as_mut()
                && journal.map_meta.is_none()
            {
                journal.map_meta = Some(self.map_meta.clone());
            }
            inverse.map_meta = Some(std::mem::replace(&mut self.map_meta, meta));
        }
        self.touch();
        debug_assert!(self.validate().is_ok(), "{:?}", self.validate());
        inverse
    }

    fn record(&mut self, id: NodeId) {
        if let Some(journal) = self.journal.as_mut()
            && !journal.nodes.contains_key(&id)
        {
            journal.nodes.insert(id, self.nodes.get(&id).cloned());
        }
    }

    fn record_removed(&mut self, id: NodeId, node: Node) {
        if let Some(journal) = self.journal.as_mut() {
            journal.nodes.entry(id).or_insert(Some(node));
        }
    }

    fn touch(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }

    /// Validates all structural invariants.
    pub fn validate(&self) -> Result<(), ModelError> {
        if !self.nodes.contains_key(&self.root) {
            return Err(ModelError::MissingRoot(self.root));
        }
        if self.expect_node(self.root).parent.is_some() {
            return Err(ModelError::ParentLinkMismatch(self.root));
        }
        let mut seen_ids = BTreeSet::new();
        for (id, node) in &self.nodes {
            if node.xml_id.is_empty() {
                return Err(ModelError::EmptyId(*id));
            }
            if !seen_ids.insert(node.xml_id.as_str()) {
                return Err(ModelError::DuplicateId(node.xml_id.clone()));
            }
            if let Some(p) = node.parent {
                if !self.nodes.contains_key(&p) {
                    return Err(ModelError::InvalidChild(p, *id));
                }
                if *id != self.root && !self.expect_node(p).children.contains(id) {
                    return Err(ModelError::ParentLinkMismatch(*id));
                }
            } else if *id != self.root {
                return Err(ModelError::MultipleParents(*id));
            }
            for child in &node.children {
                if !self.nodes.contains_key(child) {
                    return Err(ModelError::InvalidChild(*id, *child));
                }
                if self.expect_node(*child).parent != Some(*id) {
                    return Err(ModelError::ParentLinkMismatch(*child));
                }
            }
        }
        // Reachability and cycle detection iteratively.
        let mut visited = BTreeSet::new();
        let mut stack = vec![self.root];
        while let Some(id) = stack.pop() {
            if !visited.insert(id) {
                return Err(ModelError::Cycle(id));
            }
            for child in &self.expect_node(id).children {
                stack.push(*child);
            }
        }
        if visited.len() != self.nodes.len() {
            let missing = self
                .nodes
                .keys()
                .find(|id| !visited.contains(id))
                .copied()
                .unwrap_or(self.root);
            return Err(ModelError::Unreachable(missing));
        }
        Ok(())
    }
}

/// Numeric part of an `ID_<n>` identifier.
pub fn numeric_id_suffix(id: &str) -> Option<u64> {
    let rest = id.strip_prefix("ID_")?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with_children() -> (Document, Vec<NodeId>) {
        let mut doc = Document::new(1_000);
        let root = doc.root_id();
        let a = doc.insert_new_node(root, None, "A".into(), 1_001);
        let b = doc.insert_new_node(root, None, "B".into(), 1_002);
        let c = doc.insert_new_node(a, None, "C".into(), 1_003);
        (doc, vec![root, a, b, c])
    }

    #[test]
    fn new_document_has_single_root_with_default_text() {
        let doc = Document::new(42);
        assert_eq!(doc.node_count(), 1);
        let root = doc.expect_node(doc.root_id());
        assert_eq!(root.text, "New Mindmap");
        assert!(root.xml_id().starts_with("ID_"));
        assert_eq!(root.created_ms, Some(42));
        assert_eq!(root.modified_ms, Some(42));
        assert!(!root.folded);
        assert!(doc.validate().is_ok());
    }

    #[test]
    fn insertion_preserves_order_and_links() {
        let (mut doc, ids) = doc_with_children();
        let (root, a, b, c) = (ids[0], ids[1], ids[2], ids[3]);
        assert_eq!(doc.children(root), &[a, b]);
        assert_eq!(doc.children(a), &[c]);
        assert_eq!(doc.parent(c), Some(a));
        assert_eq!(doc.child_index(b), Some(1));
        assert_eq!(doc.depth(c), 2);
        assert!(doc.validate().is_ok());

        let d = doc.insert_new_node(root, Some(1), "D".into(), 2_000);
        assert_eq!(doc.children(root), &[a, d, b]);
    }

    #[test]
    fn visibility_respects_folding() {
        let (mut doc, ids) = doc_with_children();
        let (root, a, _b, c) = (ids[0], ids[1], ids[2], ids[3]);
        let _ = a;
        assert!(doc.is_visible(c));
        doc.expect_node_mut(a).folded = true;
        assert!(!doc.is_visible(c));
        assert!(doc.is_visible(a));
        assert_eq!(doc.nearest_visible_ancestor(c), a);
        assert_eq!(doc.visible_nodes_preorder().len(), 3);
        doc.expect_node_mut(root).folded = true;
        assert!(!doc.is_visible(a));
        assert_eq!(doc.nearest_visible_ancestor(c), root);
        assert_eq!(doc.visible_nodes_preorder(), vec![root]);
    }

    fn parts(nodes: Vec<(u32, &str, Option<u32>, Vec<u32>)>) -> BTreeMap<NodeId, Node> {
        nodes
            .into_iter()
            .map(|(id, xml_id, parent, children)| {
                let node = Node::new(xml_id.into(), String::new(), 0).with_links(
                    parent.map(NodeId),
                    children.into_iter().map(NodeId).collect(),
                );
                (NodeId(id), node)
            })
            .collect()
    }

    #[test]
    fn id_generation_continues_after_highest_existing_id() {
        let nodes = parts(vec![
            (0, "ID_7", None, vec![1]),
            (1, "custom", Some(0), vec![]),
        ]);
        let mut doc = Document::from_parts(NodeId(0), nodes, MapMeta::default()).unwrap();
        let root = doc.root_id();
        let a = doc.insert_new_node(root, None, "A".into(), 0);
        let b = doc.insert_new_node(root, None, "B".into(), 0);
        assert_eq!(doc.expect_node(a).xml_id(), "ID_8");
        assert_eq!(doc.expect_node(b).xml_id(), "ID_9");
        let mut ids = BTreeSet::new();
        for _ in 0..20 {
            let id = doc.generate_id();
            assert!(ids.insert(id.clone()));
            assert!(id.starts_with("ID_"));
        }
        assert!(doc.validate().is_ok());
    }

    #[test]
    fn subtree_removal_a_and_restore_via_attach() {
        let (mut doc, ids) = doc_with_children();
        let (root, a, b, c) = (ids[0], ids[1], ids[2], ids[3]);
        assert_eq!(doc.remove_subtree(a), Some(2));
        assert!(!doc.contains(a) && !doc.contains(c));
        assert_eq!(doc.children(root), &[b]);
        assert!(doc.validate().is_ok());

        let attach = doc.insert_new_node(root, None, "X".into(), 0);
        assert!(!doc.attach_subtree(root, attach, None));
    }

    #[test]
    fn from_parts_rejects_corrupt_trees() {
        let unreachable = parts(vec![
            (0, "ID_1", None, vec![]),
            (1, "ID_2", Some(0), vec![]),
        ]);
        assert!(matches!(
            Document::from_parts(NodeId(0), unreachable, MapMeta::default()),
            Err(ModelError::ParentLinkMismatch(_)) | Err(ModelError::Unreachable(_))
        ));

        let duplicate = parts(vec![
            (0, "ID_1", None, vec![1]),
            (1, "ID_1", Some(0), vec![]),
        ]);
        assert!(matches!(
            Document::from_parts(NodeId(0), duplicate, MapMeta::default()),
            Err(ModelError::DuplicateId(_))
        ));

        let cycle = parts(vec![
            (0, "ID_1", None, vec![1]),
            (1, "ID_2", Some(0), vec![2]),
            (2, "ID_3", Some(1), vec![1]),
        ]);
        assert!(Document::from_parts(NodeId(0), cycle, MapMeta::default()).is_err());
    }

    #[test]
    fn recorded_change_reverts_exactly_and_inverse_reapplies() {
        let (mut doc, ids) = doc_with_children();
        let (root, a, b, c) = (ids[0], ids[1], ids[2], ids[3]);
        let original = doc.clone();

        doc.begin_change();
        doc.expect_node_mut(b).text = "edited".into();
        let d = doc.insert_new_node(c, None, "D".into(), 5);
        doc.remove_subtree(a);
        doc.map_meta_mut()
            .unknown_attrs
            .push(("k".into(), "v".into()));
        let change = doc.end_change();
        assert!(!doc.is_recording_change());
        // Only touched nodes are recorded: root, a, b, c and the new d.
        assert_eq!(change.node_count(), 5);
        let after = doc.clone();

        let revision_before_undo = doc.revision();
        let inverse = doc.revert(change);
        assert_eq!(doc, original);
        assert!(
            doc.revision() > revision_before_undo,
            "revision is monotonic"
        );
        assert!(!doc.contains(d));
        assert_eq!(doc.children(root), &[a, b]);

        let again = doc.revert(inverse);
        assert_eq!(doc, after);
        doc.revert(again);
        assert_eq!(doc, original);
    }

    #[test]
    fn mutations_without_recording_produce_empty_change() {
        let (mut doc, ids) = doc_with_children();
        doc.expect_node_mut(ids[1]).folded = true;
        assert!(doc.end_change().is_empty());
    }

    #[test]
    fn detach_and_attach_are_recorded() {
        let (mut doc, ids) = doc_with_children();
        let (root, a, b, c) = (ids[0], ids[1], ids[2], ids[3]);
        let original = doc.clone();
        doc.begin_change();
        assert!(doc.detach_subtree(c));
        assert!(doc.attach_subtree(c, b, None));
        assert_eq!(doc.parent(c), Some(b));
        assert!(doc.validate().is_ok());
        let change = doc.end_change();
        doc.revert(change);
        assert_eq!(doc, original);
        assert_eq!(doc.children(a), &[c]);
        assert_eq!(doc.children(root), &[a, b]);
    }

    #[test]
    fn equality_ignores_bookkeeping() {
        let (mut doc, ids) = doc_with_children();
        let copy = doc.clone();
        let _ = doc.expect_node_mut(ids[1]);
        assert_ne!(doc.revision(), copy.revision());
        assert_eq!(doc, copy);
    }

    #[test]
    fn color_helpers() {
        assert_eq!(
            Color::parse_rgb("#112233"),
            Some(Color::rgb(0x11, 0x22, 0x33))
        );
        assert_eq!(Color::parse_rgb("#11223"), None);
        assert_eq!(Color::parse_rgb("#zzzzzz"), None);
        assert_eq!(Color::rgb(1, 2, 3).hex_rgb(), "#010203");
        assert_eq!(Color::rgba(1, 2, 3, 4).to_opaque(), Color::rgb(1, 2, 3));
    }

    #[test]
    fn missing_children_safe() {
        let doc = Document::new(0);
        let fake = NodeId(999);
        assert_eq!(doc.children(fake), &[] as &[NodeId]);
        assert_eq!(doc.nearest_visible_ancestor(fake), doc.root_id());
        assert!(!doc.is_visible(fake));
    }
}
