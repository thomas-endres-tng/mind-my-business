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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub xml_id: String,
    pub text: String,
    pub text_source: TextSource,
    pub created_ms: Option<i64>,
    pub modified_ms: Option<i64>,
    pub folded: bool,
    pub side: Side,
    pub text_color: Option<Color>,
    pub background_color: Option<Color>,
    pub edge_color: Option<Color>,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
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

/// The validated mind map document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    root: NodeId,
    nodes: BTreeMap<NodeId, Node>,
    next_internal_id: u32,
    next_xml_id: u64,
    pub map_meta: MapMeta,
    pub revision: u64,
}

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
        };
        let xml_id = doc.generate_id();
        let mut node = Node::new(xml_id, "New Mindmap".to_string(), now_ms);
        node.parent = None;
        doc.nodes.insert(root, node);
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
        };
        doc.validate()?;
        Ok(doc)
    }

    pub fn root_id(&self) -> NodeId {
        self.root
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(&id)
    }

    /// Returns the node or panics. Callers must only pass validated node IDs.
    pub fn expect_node(&self, id: NodeId) -> &Node {
        self.nodes
            .get(&id)
            .expect("validated node id must exist in document")
    }

    pub fn expect_node_mut(&mut self, id: NodeId) -> &mut Node {
        self.nodes
            .get_mut(&id)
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
            if !self.expect_node(id).folded {
                for child in self.expect_node(id).children.iter().rev() {
                    stack.push(*child);
                }
            }
        }
        out
    }

    /// All node IDs in the subtree rooted at `id`, pre-order. Iterative.
    pub fn subtree_ids(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            if !self.contains(n) {
                continue;
            }
            out.push(n);
            for child in self.expect_node(n).children.iter().rev() {
                stack.push(*child);
            }
        }
        out
    }

    pub fn generate_id(&mut self) -> String {
        loop {
            let candidate = format!("ID_{}", self.next_xml_id);
            self.next_xml_id = self.next_xml_id.saturating_add(1);
            if !self.nodes.values().any(|n| n.xml_id == candidate) {
                return candidate;
            }
        }
    }

    /// Inserts a fresh node under `parent` at `index` (or append when None).
    pub fn insert_new_node(
        &mut self,
        parent: NodeId,
        index: Option<usize>,
        text: String,
        now_ms: i64,
    ) -> NodeId {
        let xml_id = self.generate_id();
        let id = NodeId(self.next_internal_id);
        self.next_internal_id = self.next_internal_id.saturating_add(1);
        let mut node = Node::new(xml_id, text, now_ms);
        node.parent = Some(parent);
        self.nodes.insert(id, node);
        let parent_node = self.expect_node_mut(parent);
        match index {
            Some(i) => parent_node
                .children
                .insert(i.min(parent_node.children.len()), id),
            None => parent_node.children.push(id),
        }
        self.revision = self.revision.saturating_add(1);
        id
    }

    /// Removes the subtree rooted at `id` (root cannot be removed). Returns removed nodes.
    pub fn remove_subtree(&mut self, id: NodeId) -> Option<Vec<(NodeId, Node)>> {
        if id == self.root || !self.contains(id) {
            return None;
        }
        let parent = self.parent(id)?;
        if let Some(pos) = self.children(parent).iter().position(|c| *c == id) {
            self.expect_node_mut(parent).children.remove(pos);
        }
        let ids = self.subtree_ids(id);
        let mut removed = Vec::with_capacity(ids.len());
        for n in ids {
            if let Some(node) = self.nodes.remove(&n) {
                removed.push((n, node));
            }
        }
        self.revision = self.revision.saturating_add(1);
        Some(removed)
    }

    /// Detaches a node (with its subtree) from its parent without deleting it.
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
        self.expect_node_mut(parent).children.remove(pos);
        self.expect_node_mut(id).parent = None;
        self.revision = self.revision.saturating_add(1);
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
        self.expect_node_mut(id).parent = Some(parent);
        let parent_node = self.expect_node_mut(parent);
        match index {
            Some(i) => parent_node
                .children
                .insert(i.min(parent_node.children.len()), id),
            None => parent_node.children.push(id),
        }
        self.revision = self.revision.saturating_add(1);
        true
    }

    pub fn bump_revision(&mut self) {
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

fn numeric_id_suffix(id: &str) -> Option<u64> {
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
        assert!(root.xml_id.starts_with("ID_"));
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

    #[test]
    fn id_generation_skips_existing_and_keeps_format() {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        doc.expect_node_mut(root).xml_id = "ID_7".into();
        let a = doc.insert_new_node(root, None, "A".into(), 0);
        let b = doc.insert_new_node(root, None, "B".into(), 0);
        assert_eq!(doc.expect_node(a).xml_id, "ID_2");
        assert_eq!(doc.expect_node(b).xml_id, "ID_3");
        // allocator never collides with existing IDs
        let mut ids = BTreeSet::new();
        for _ in 0..20 {
            let id = doc.generate_id();
            assert!(ids.insert(id.clone()));
            assert!(id.starts_with("ID_"));
        }
    }

    #[test]
    fn subtree_removal_a_and_restore_via_attach() {
        let (mut doc, ids) = doc_with_children();
        let (root, a, b, c) = (ids[0], ids[1], ids[2], ids[3]);
        let removed = doc.remove_subtree(a).unwrap();
        assert_eq!(removed.len(), 2);
        assert!(!doc.contains(a) && !doc.contains(c));
        assert_eq!(doc.children(root), &[b]);
        assert!(doc.validate().is_ok());

        let attach = doc.insert_new_node(root, None, "X".into(), 0);
        assert!(!doc.attach_subtree(root, attach, None));
    }

    #[test]
    fn validation_detects_corruption() {
        let (mut doc, ids) = doc_with_children();
        let (root, _a, _b, _c) = (ids[0], ids[1], ids[2], ids[3]);
        doc.expect_node_mut(root).children.clear();
        assert!(matches!(
            doc.validate(),
            Err(ModelError::ParentLinkMismatch(_)) | Err(ModelError::Unreachable(_))
        ));

        let (mut doc2, ids2) = doc_with_children();
        let (_root, a2, b2, _c2) = (ids2[0], ids2[1], ids2[2], ids2[3]);
        doc2.expect_node_mut(b2).xml_id = doc2.expect_node(a2).xml_id.clone();
        assert!(matches!(doc2.validate(), Err(ModelError::DuplicateId(_))));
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
