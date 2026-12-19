//! `.mm` XML reader and canonical writer.
//!
//! Loading is tolerant of unknown content (which is preserved verbatim) but strict
//! about structural validity, XML security, and configured resource limits.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use mindmap_model::{
    Color, Document, MapMeta, ModelError, Node, NodeId, RawElement, RawNode, Side, TextSource,
};
use quick_xml::events::Event;
use quick_xml::reader::Reader;
use quick_xml::{XmlVersion, escape::resolve_xml_entity};

pub const MAX_FILE_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_NODE_COUNT: usize = 1_000_000;
pub const MAX_TREE_DEPTH: usize = 10_000;
pub const MAX_XML_DEPTH: usize = 10_000;
pub const DEFAULT_MAP_VERSION: &str = "mind-my-business 0.1.0";

/// Result of a successful load, including non-fatal warnings.
#[derive(Debug, Clone)]
pub struct LoadResult {
    pub document: Document,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    TooLarge(usize),
    UnsupportedEncoding(String),
    DoctypeNotAllowed,
    Xml {
        message: String,
        position: usize,
        line: usize,
        column: usize,
    },
    NotMap(String),
    NoRootNode,
    MultipleRootNodes(usize),
    LimitExceeded(String),
    UnsupportedEncodingDeclaration(String),
    InvalidDocument(ModelError),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::TooLarge(size) => write!(
                f,
                "file is too large ({size} bytes; maximum is {MAX_FILE_BYTES} bytes)"
            ),
            LoadError::UnsupportedEncoding(msg) => write!(f, "unsupported file encoding: {msg}"),
            LoadError::DoctypeNotAllowed => write!(
                f,
                "DOCTYPE declarations and entity definitions are not allowed in mind map files"
            ),
            LoadError::Xml {
                message,
                line,
                column,
                ..
            } => write!(
                f,
                "malformed XML at line {line}, column {column}: {message}"
            ),
            LoadError::NotMap(name) => {
                write!(
                    f,
                    "not a mind map file: root element is <{name}>, expected <map>"
                )
            }
            LoadError::NoRootNode => write!(f, "the map contains no root <node> element"),
            LoadError::MultipleRootNodes(n) => {
                write!(f, "the map must contain exactly one root <node>, found {n}")
            }
            LoadError::LimitExceeded(msg) => write!(f, "input limit exceeded: {msg}"),
            LoadError::UnsupportedEncodingDeclaration(enc) => {
                write!(
                    f,
                    "unsupported XML encoding declaration `{enc}` (only UTF-8 is supported)"
                )
            }
            LoadError::InvalidDocument(err) => write!(f, "invalid document structure: {err}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Parses a `.mm` document from raw file bytes.
pub fn parse_bytes(bytes: &[u8]) -> Result<LoadResult, LoadError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(LoadError::TooLarge(bytes.len()));
    }
    let (text, source_encoding) = decode_bytes(bytes)?;
    let (declared_encoding, body_start) = read_xml_declaration(&text);
    if let Some(enc) = declared_encoding {
        let lower = enc.to_ascii_lowercase();
        let allowed = match source_encoding {
            SourceEncoding::Utf8 => {
                matches!(lower.as_str(), "utf-8" | "utf8" | "us-ascii" | "ascii")
            }
            SourceEncoding::Utf16Le => {
                matches!(lower.as_str(), "utf-16" | "utf-16le" | "utf16" | "utf16le")
            }
            SourceEncoding::Utf16Be => {
                matches!(lower.as_str(), "utf-16" | "utf-16be" | "utf16" | "utf16be")
            }
        };
        if !allowed {
            return Err(LoadError::UnsupportedEncodingDeclaration(enc));
        }
    }
    if contains_doctype(&text) {
        return Err(LoadError::DoctypeNotAllowed);
    }
    let root = parse_dom(&text[body_start..])?;
    build_document(root)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

fn decode_bytes(bytes: &[u8]) -> Result<(String, SourceEncoding), LoadError> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(bytes[3..].to_vec())
            .map_err(|e| LoadError::UnsupportedEncoding(format!("invalid UTF-8: {e}")))
            .map(|s| (s, SourceEncoding::Utf8));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        let little = bytes.starts_with(&[0xFF, 0xFE]);
        let payload = &bytes[2..];
        if !payload.len().is_multiple_of(2) {
            return Err(LoadError::UnsupportedEncoding(
                "UTF-16 data has an odd number of bytes".to_string(),
            ));
        }
        let units: Vec<u16> = payload
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| {
                if little {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        return String::from_utf16(&units)
            .map_err(|e| LoadError::UnsupportedEncoding(format!("invalid UTF-16: {e}")))
            .map(|s| {
                (
                    s,
                    if little {
                        SourceEncoding::Utf16Le
                    } else {
                        SourceEncoding::Utf16Be
                    },
                )
            });
    }
    String::from_utf8(bytes.to_vec())
        .map_err(|e| LoadError::UnsupportedEncoding(format!("invalid UTF-8: {e}")))
        .map(|s| (s, SourceEncoding::Utf8))
}

fn read_xml_declaration(text: &str) -> (Option<String>, usize) {
    let trimmed = text.trim_start();
    let skip = text.len() - trimmed.len();
    if !trimmed.starts_with("<?xml") {
        return (None, 0);
    }
    let Some(end_rel) = trimmed.find("?>") else {
        return (None, 0);
    };
    let header = &trimmed[..end_rel];
    let mut encoding = None;
    let mut rest = header;
    while let Some(pos) = rest.find("encoding") {
        rest = &rest[pos + "encoding".len()..];
        let after = rest.trim_start();
        let Some(after) = after.strip_prefix('=') else {
            continue;
        };
        let after = after.trim_start();
        let quote = after.chars().next();
        if let Some(q @ ('"' | '\'')) = quote {
            let after_q = &after[1..];
            if let Some(endq) = after_q.find(q) {
                encoding = Some(after_q[..endq].to_string());
                break;
            }
        }
    }
    (encoding, skip + end_rel + 2)
}

fn contains_doctype(text: &str) -> bool {
    // Raw `<!DOCTYPE` outside comments could be detected case-insensitively.
    // A simple scan is sufficient; entity/DTD constructs are rejected conservatively.
    let lower = text.to_ascii_lowercase();
    lower.contains("<!doctype")
}

// ---------------------------------------------------------------------------
// Generic XML DOM parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct DomElement {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<DomNode>,
}

#[derive(Debug, Clone)]
enum DomNode {
    Element(DomElement),
    Text(String),
    Comment(String),
    CData(String),
}

impl DomElement {
    fn into_raw(self) -> RawElement {
        RawElement {
            name: self.name,
            attrs: self.attrs,
            children: self.children.into_iter().map(DomNode::into_raw).collect(),
        }
    }
}

impl DomNode {
    fn into_raw(self) -> RawNode {
        match self {
            DomNode::Element(e) => RawNode::Element(e.into_raw()),
            DomNode::Text(t) => RawNode::Text(t),
            DomNode::Comment(c) => RawNode::Comment(c),
            DomNode::CData(c) => RawNode::CData(c),
        }
    }
}

fn parse_dom(xml: &str) -> Result<DomElement, LoadError> {
    let mut reader = Reader::from_str(xml);
    {
        let cfg = reader.config_mut();
        cfg.trim_text(false);
        cfg.check_end_names = true;
        cfg.check_comments = true;
        cfg.allow_dangling_amp = false;
    }
    let mut stack: Vec<DomElement> = Vec::new();
    let mut root: Option<DomElement> = None;

    let append_text = |stack: &mut Vec<DomElement>, root_text: &mut String, text: String| {
        if let Some(top) = stack.last_mut() {
            match top.children.last_mut() {
                Some(DomNode::Text(existing)) => existing.push_str(&text),
                _ => top.children.push(DomNode::Text(text)),
            }
        } else {
            root_text.push_str(&text);
        }
    };

    loop {
        let event = reader.read_event().map_err(|e| xml_error(&reader, e))?;
        match event {
            Event::Start(e) => {
                if stack.len() + 1 > MAX_XML_DEPTH {
                    return Err(LoadError::LimitExceeded(format!(
                        "XML nesting depth exceeds {MAX_XML_DEPTH}"
                    )));
                }
                let el = element_start(&e, &reader)?;
                stack.push(el);
            }
            Event::Empty(e) => {
                if stack.len() + 1 > MAX_XML_DEPTH {
                    return Err(LoadError::LimitExceeded(format!(
                        "XML nesting depth exceeds {MAX_XML_DEPTH}"
                    )));
                }
                let el = element_start(&e, &reader)?;
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(DomNode::Element(el));
                } else if root.is_none() {
                    root = Some(el);
                } else {
                    return Err(LoadError::NotMap("multiple top-level elements".to_string()));
                }
            }
            Event::End(_) => {
                let Some(el) = stack.pop() else {
                    return Err(xml_error_at(&reader, "unexpected closing tag", 0));
                };
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(DomNode::Element(el));
                } else if root.is_none() {
                    root = Some(el);
                } else {
                    return Err(LoadError::NotMap("multiple top-level elements".to_string()));
                }
            }
            Event::Text(e) => {
                let content = e.xml_content(XmlVersion::Implicit1_0).into_owned();
                append_text(&mut stack, &mut String::new(), content);
            }
            Event::GeneralRef(e) => {
                let resolved =
                    resolve_reference(&e).map_err(|msg| xml_error_at(&reader, &msg, 0))?;
                append_text(&mut stack, &mut String::new(), resolved);
            }
            Event::CData(e) => {
                let text = e.xml_content(XmlVersion::Implicit1_0).into_owned();
                if let Some(top) = stack.last_mut() {
                    top.children.push(DomNode::CData(text));
                }
            }
            Event::Comment(e) => {
                let text = e.xml_content(XmlVersion::Implicit1_0).into_owned();
                if let Some(top) = stack.last_mut() {
                    top.children.push(DomNode::Comment(text));
                } else if root.is_none() {
                    // Comments outside the map are ignored but harmless.
                }
            }
            Event::Decl(e) => {
                let _ = e;
            }
            Event::PI(_) => {}
            Event::DocType(_) => return Err(LoadError::DoctypeNotAllowed),
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(xml_error_at(
            &reader,
            "unexpected end of file inside an element",
            0,
        ));
    }
    root.ok_or_else(|| LoadError::Xml {
        message: "document contains no root element".to_string(),
        position: 0,
        line: 1,
        column: 1,
    })
}

fn element_start(
    e: &quick_xml::events::BytesStart<'_>,
    reader: &Reader<&[u8]>,
) -> Result<DomElement, LoadError> {
    let name = e.name().as_ref().to_string();
    let mut attrs = Vec::new();
    for attr in e.attributes() {
        let attr = attr.map_err(|err| xml_error_at(reader, &err.to_string(), 0))?;
        let key = attr.key.as_ref().to_string();
        let value = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|err| xml_error_at(reader, &err.to_string(), 0))?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(DomElement {
        name,
        attrs,
        children: Vec::new(),
    })
}

fn resolve_reference(e: &quick_xml::events::BytesRef<'_>) -> Result<String, String> {
    if let Some(ch) = e
        .resolve_char_ref()
        .map_err(|err| format!("invalid character reference: {err}"))?
    {
        return Ok(ch.to_string());
    }
    let name = e.xml10_content().into_owned();
    if let Some(value) = resolve_xml_entity(&name) {
        return Ok(value.to_string());
    }
    Err(format!(
        "unknown entity reference `&{name};` (DTD entities are not supported)"
    ))
}

fn xml_error(reader: &Reader<&[u8]>, err: impl fmt::Display) -> LoadError {
    xml_error_at(reader, &err.to_string(), 0)
}

fn xml_error_at(reader: &Reader<&[u8]>, message: &str, _offset: usize) -> LoadError {
    let pos = reader.error_position() as usize;
    let input = std::str::from_utf8(reader.get_ref()).unwrap_or("");
    let (line, column) = line_col(input, pos);
    LoadError::Xml {
        message: message.to_string(),
        position: pos,
        line,
        column,
    }
}

fn line_col(input: &str, pos: usize) -> (usize, usize) {
    let clamped = pos.min(input.len());
    let mut line = 1;
    let mut col = 1;
    for (idx, ch) in input.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

// ---------------------------------------------------------------------------
// Mapping DOM to Document
// ---------------------------------------------------------------------------

fn build_document(map: DomElement) -> Result<LoadResult, LoadError> {
    if map.name != "map" {
        return Err(LoadError::NotMap(map.name));
    }
    let mut warnings = Vec::new();
    let mut meta = MapMeta::default();
    for (name, value) in &map.attrs {
        if name == "version" {
            meta.version = Some(value.clone());
        } else {
            meta.unknown_attrs.push((name.clone(), value.clone()));
        }
    }

    let mut root_elements: Vec<DomElement> = Vec::new();
    let mut root_seen = false;
    for child in map.children {
        match child {
            DomNode::Element(el) if el.name == "node" => {
                if root_seen {
                    root_elements.push(el);
                } else {
                    root_elements.push(el);
                    root_seen = true;
                }
            }
            DomNode::Element(el) => {
                if root_seen {
                    meta.after_root.push(DomNode::Element(el).into_raw());
                } else {
                    meta.before_root.push(DomNode::Element(el).into_raw());
                }
            }
            DomNode::Comment(c) => {
                if root_seen {
                    meta.after_root.push(RawNode::Comment(c));
                } else {
                    meta.before_root.push(RawNode::Comment(c));
                }
            }
            DomNode::CData(c) => {
                if root_seen {
                    meta.after_root.push(RawNode::CData(c));
                } else {
                    meta.before_root.push(RawNode::CData(c));
                }
            }
            DomNode::Text(t) => {
                if !t.trim().is_empty() {
                    if root_seen {
                        meta.after_root.push(RawNode::Text(t));
                    } else {
                        meta.before_root.push(RawNode::Text(t));
                    }
                }
            }
        }
    }
    if root_elements.is_empty() {
        return Err(LoadError::NoRootNode);
    }
    if root_elements.len() > 1 {
        return Err(LoadError::MultipleRootNodes(root_elements.len()));
    }
    let root_el = root_elements.pop().unwrap();

    let mut nodes: BTreeMap<NodeId, Node> = BTreeMap::new();
    let mut next_internal: u32 = 0;
    let mut count = 0usize;

    // Work items are `(element, parent, depth)`.
    let mut work: Vec<(DomElement, Option<NodeId>, usize)> = vec![(root_el, None, 1)];
    let mut root_id = None;
    while let Some((el, parent, depth)) = work.pop() {
        if depth > MAX_TREE_DEPTH {
            return Err(LoadError::LimitExceeded(format!(
                "node tree depth exceeds {MAX_TREE_DEPTH}"
            )));
        }
        count += 1;
        if count > MAX_NODE_COUNT {
            return Err(LoadError::LimitExceeded(format!(
                "node count exceeds {MAX_NODE_COUNT}"
            )));
        }
        let id = NodeId(next_internal);
        next_internal += 1;
        let (mut node, children) = parse_node(el, &mut warnings)?;
        node.parent = parent;
        if let Some(parent_id) = parent {
            if let Some(p) = nodes.get_mut(&parent_id) {
                p.children.push(id);
            }
        } else {
            root_id = Some(id);
        }
        nodes.insert(id, node);
        for (child_el, child_depth) in children.into_iter().rev() {
            work.push((child_el, Some(id), child_depth.max(depth + 1)));
        }
    }

    repair_ids(&mut nodes, &mut warnings);
    let root = root_id.expect("root element always produces a root node");
    let doc = Document::from_parts(root, nodes, meta).map_err(LoadError::InvalidDocument)?;
    Ok(LoadResult {
        document: doc,
        warnings,
    })
}

fn parse_node(
    el: DomElement,
    warnings: &mut Vec<String>,
) -> Result<(Node, Vec<(DomElement, usize)>), LoadError> {
    let mut text: Option<String> = None;
    let mut localized: Option<String> = None;
    let mut raw_id: Option<String> = None;
    let mut created: Option<i64> = None;
    let mut modified: Option<i64> = None;
    let mut folded = false;
    let mut side = Side::Inherit;
    let mut text_color: Option<Color> = None;
    let mut background_color: Option<Color> = None;
    let mut edge_color: Option<Color> = None;
    let mut pending_text_alpha: Option<u8> = None;
    let mut raw_text_alpha: Option<(String, String)> = None;
    let mut pending_bg_alpha: Option<u8> = None;
    let mut raw_bg_alpha: Option<(String, String)> = None;
    let mut unknown_attrs: Vec<(String, String)> = Vec::new();
    let mut edge_unknown_attrs: Vec<(String, String)> = Vec::new();

    for (name, value) in el.attrs {
        match name.as_str() {
            "TEXT" => text = Some(value),
            "LOCALIZED_TEXT" => {
                if text.is_some() {
                    unknown_attrs.push((name, value));
                } else {
                    localized = Some(value);
                }
            }
            "ID" => raw_id = Some(value),
            "CREATED" => match parse_timestamp(&value) {
                Some(v) => created = Some(v),
                None => {
                    warnings.push(format!("invalid CREATED value `{value}` preserved as-is"));
                    unknown_attrs.push((name, value));
                }
            },
            "MODIFIED" => match parse_timestamp(&value) {
                Some(v) => modified = Some(v),
                None => {
                    warnings.push(format!("invalid MODIFIED value `{value}` preserved as-is"));
                    unknown_attrs.push((name, value));
                }
            },
            "FOLDED" => {
                let normalized = value.trim();
                if normalized.eq_ignore_ascii_case("true") {
                    folded = true;
                } else if normalized.eq_ignore_ascii_case("false") {
                    folded = false;
                } else {
                    warnings.push(format!("invalid FOLDED value `{value}` preserved as-is"));
                    unknown_attrs.push((name, value));
                }
            }
            "POSITION" => match parse_side(&value) {
                Some(s) => side = s,
                None => {
                    warnings.push(format!("unknown POSITION value `{value}` preserved as-is"));
                    unknown_attrs.push((name, value));
                }
            },
            "COLOR" => match parse_color_value(&value) {
                ColorParse::Unset => text_color = None,
                ColorParse::Color(c) => text_color = Some(c),
                ColorParse::Invalid => {
                    warnings.push(format!("invalid COLOR value `{value}` preserved as-is"));
                    unknown_attrs.push((name, value));
                }
            },
            "ALPHA" => {
                raw_text_alpha = Some((name, value.clone()));
                pending_text_alpha = parse_alpha(&value);
            }
            "BACKGROUND_COLOR" => match parse_color_value(&value) {
                ColorParse::Unset => background_color = None,
                ColorParse::Color(c) => background_color = Some(c),
                ColorParse::Invalid => {
                    warnings.push(format!(
                        "invalid BACKGROUND_COLOR value `{value}` preserved as-is"
                    ));
                    unknown_attrs.push((name, value));
                }
            },
            "BACKGROUND_ALPHA" => {
                raw_bg_alpha = Some((name, value.clone()));
                pending_bg_alpha = parse_alpha(&value);
            }
            _ => unknown_attrs.push((name, value)),
        }
    }

    if let Some(alpha) = pending_text_alpha
        && let Some(color) = text_color.as_mut()
    {
        color.a = alpha;
    } else if let Some(raw) = raw_text_alpha {
        unknown_attrs.push(raw);
    }
    if let Some(alpha) = pending_bg_alpha
        && let Some(color) = background_color.as_mut()
    {
        color.a = alpha;
    } else if let Some(raw) = raw_bg_alpha {
        unknown_attrs.push(raw);
    }

    let (text, text_source) = match (text, localized) {
        (Some(t), _) => (t, TextSource::Text),
        (None, Some(key)) => {
            let resolved = if key == "new_mindmap" {
                "New Mindmap".to_string()
            } else {
                key.clone()
            };
            (resolved, TextSource::Localized { key })
        }
        (None, None) => (String::new(), TextSource::Text),
    };

    let mut unknown_children: Vec<RawNode> = Vec::new();
    let mut children: Vec<(DomElement, usize)> = Vec::new();
    let mut edge_seen = false;
    for child in el.children {
        match child {
            DomNode::Element(child_el) if child_el.name == "node" => {
                children.push((child_el, 0));
            }
            DomNode::Element(child_el) if child_el.name == "edge" && !edge_seen => {
                edge_seen = true;
                let mut pending_edge_alpha: Option<u8> = None;
                let mut raw_edge_alpha: Option<(String, String)> = None;
                for (name, value) in child_el.attrs {
                    match name.as_str() {
                        "COLOR" => match parse_color_value(&value) {
                            ColorParse::Unset => edge_color = None,
                            ColorParse::Color(c) => edge_color = Some(c),
                            ColorParse::Invalid => {
                                warnings.push(format!(
                                    "invalid edge COLOR value `{value}` preserved as-is"
                                ));
                                edge_unknown_attrs.push((name, value));
                            }
                        },
                        "ALPHA" => {
                            raw_edge_alpha = Some((name, value.clone()));
                            pending_edge_alpha = parse_alpha(&value);
                        }
                        _ => edge_unknown_attrs.push((name, value)),
                    }
                }
                if let Some(alpha) = pending_edge_alpha
                    && let Some(color) = edge_color.as_mut()
                {
                    color.a = alpha;
                } else if let Some(raw) = raw_edge_alpha {
                    edge_unknown_attrs.push(raw);
                }
                for edge_child in child_el.children {
                    match edge_child {
                        DomNode::Text(t) if t.trim().is_empty() => {}
                        other => unknown_children.push(other.into_raw()),
                    }
                }
            }
            DomNode::Text(t) if t.trim().is_empty() => {}
            other => unknown_children.push(other.into_raw()),
        }
    }

    let mut node = Node::new(raw_id.unwrap_or_default(), text, created.unwrap_or(0));
    node.text_source = text_source;
    node.created_ms = created;
    node.modified_ms = modified;
    node.folded = folded;
    node.side = side;
    node.text_color = text_color;
    node.background_color = background_color;
    node.edge_color = edge_color;
    node.unknown_attrs = unknown_attrs;
    node.unknown_children = unknown_children;
    node.edge_unknown_attrs = edge_unknown_attrs;
    Ok((node, children))
}

fn parse_timestamp(value: &str) -> Option<i64> {
    let v = value.parse::<i64>().ok()?;
    (v >= 0).then_some(v)
}

fn parse_side(value: &str) -> Option<Side> {
    match value.to_ascii_lowercase().as_str() {
        "left" | "top_or_left" => Some(Side::Left),
        "right" | "bottom_or_right" => Some(Side::Right),
        _ => None,
    }
}

fn parse_alpha(value: &str) -> Option<u8> {
    value.parse::<u8>().ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorParse {
    Unset,
    Color(Color),
    Invalid,
}

pub fn parse_color_value(value: &str) -> ColorParse {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return ColorParse::Unset;
    }
    let Some(hex) = v.strip_prefix('#') else {
        return ColorParse::Invalid;
    };
    if !hex.is_ascii() {
        return ColorParse::Invalid;
    }
    match hex.len() {
        6 => match (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        ) {
            (Ok(r), Ok(g), Ok(b)) => ColorParse::Color(Color::rgb(r, g, b)),
            _ => ColorParse::Invalid,
        },
        8 => match (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
            u8::from_str_radix(&hex[6..8], 16),
        ) {
            (Ok(r), Ok(g), Ok(b), Ok(a)) => ColorParse::Color(Color::rgba(r, g, b, a)),
            _ => ColorParse::Invalid,
        },
        _ => ColorParse::Invalid,
    }
}

fn repair_ids(nodes: &mut BTreeMap<NodeId, Node>, warnings: &mut Vec<String>) {
    let max_suffix = nodes
        .values()
        .filter_map(|n| numeric_suffix(&n.xml_id))
        .max()
        .unwrap_or(0);
    let mut next = max_suffix.saturating_add(1);
    let mut taken: HashSet<String> = nodes
        .values()
        .map(|n| n.xml_id.clone())
        .filter(|id| !id.is_empty())
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut repairs = 0usize;
    for node in nodes.values_mut() {
        if node.xml_id.is_empty() {
            let new_id = next_free_id(&mut next, &mut taken);
            warnings.push(format!("node without ID received new ID `{new_id}`"));
            node.xml_id = new_id;
            repairs += 1;
            continue;
        }
        if !seen.insert(node.xml_id.clone()) {
            let old = node.xml_id.clone();
            let new_id = next_free_id(&mut next, &mut taken);
            warnings.push(format!(
                "duplicate node ID `{old}` replaced with new ID `{new_id}`"
            ));
            node.xml_id = new_id;
            repairs += 1;
        }
    }
    let _ = repairs;
}

fn next_free_id(next: &mut u64, taken: &mut HashSet<String>) -> String {
    loop {
        let candidate = format!("ID_{}", *next);
        *next = next.saturating_add(1);
        if taken.insert(candidate.clone()) {
            return candidate;
        }
    }
}

fn numeric_suffix(id: &str) -> Option<u64> {
    let rest = id.strip_prefix("ID_")?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse::<u64>().ok()
}

// ---------------------------------------------------------------------------
// Canonical writer
// ---------------------------------------------------------------------------

/// Serializes a document to canonical `.mm` XML.
pub fn serialize(doc: &Document) -> String {
    let mut out = String::new();
    write_map(&mut out, doc);
    out
}

fn write_map(out: &mut String, doc: &Document) {
    out.push_str("<map");
    if let Some(version) = &doc.map_meta.version {
        write_attr(out, "version", version);
    }
    let mut unknown = doc.map_meta.unknown_attrs.clone();
    unknown.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    for (name, value) in &unknown {
        if name == "version" {
            continue;
        }
        write_attr(out, name, value);
    }
    out.push_str(">\n");

    for raw in &doc.map_meta.before_root {
        write_indent(out, 1);
        write_raw(out, raw);
        out.push('\n');
    }

    let mut stack: Vec<WriteItem> = vec![WriteItem::Node {
        id: doc.root_id(),
        depth: 1,
        is_root: true,
    }];
    while let Some(item) = stack.pop() {
        match item {
            WriteItem::Close { depth } => {
                write_indent(out, depth);
                out.push_str("</node>\n");
            }
            WriteItem::Node { id, depth, is_root } => {
                let node = doc.expect_node(id);
                write_indent(out, depth);
                out.push_str("<node");
                write_node_attrs(out, node, is_root);
                let has_edges = node.has_edge_content();
                let has_unknown = !node.unknown_children.is_empty();
                let has_children = !node.children.is_empty();
                if !has_edges && !has_unknown && !has_children {
                    out.push_str("/>\n");
                    continue;
                }
                out.push_str(">\n");
                if has_edges {
                    write_indent(out, depth + 1);
                    out.push_str("<edge");
                    write_edge_attrs(out, node);
                    out.push_str("/>\n");
                }
                for raw in &node.unknown_children {
                    write_indent(out, depth + 1);
                    write_raw(out, raw);
                    out.push('\n');
                }
                stack.push(WriteItem::Close { depth });
                for child in node.children.iter().rev() {
                    stack.push(WriteItem::Node {
                        id: *child,
                        depth: depth + 1,
                        is_root: false,
                    });
                }
            }
        }
    }

    for raw in &doc.map_meta.after_root {
        write_indent(out, 1);
        write_raw(out, raw);
        out.push('\n');
    }

    out.push_str("</map>\n");
}

enum WriteItem {
    Node {
        id: NodeId,
        depth: usize,
        is_root: bool,
    },
    Close {
        depth: usize,
    },
}

fn write_node_attrs(out: &mut String, node: &Node, is_root: bool) {
    match &node.text_source {
        TextSource::Text => {
            write_attr(out, "TEXT", &node.text);
        }
        TextSource::Localized { key } => {
            write_attr(out, "LOCALIZED_TEXT", key);
        }
    }
    write_attr(out, "ID", &node.xml_id);
    if let Some(created) = node.created_ms {
        write_attr(out, "CREATED", &created.to_string());
    }
    if let Some(modified) = node.modified_ms {
        write_attr(out, "MODIFIED", &modified.to_string());
    }
    if node.folded || is_root {
        write_attr(out, "FOLDED", if node.folded { "true" } else { "false" });
    }
    match node.side {
        Side::Inherit => {}
        Side::Left => write_attr(out, "POSITION", "top_or_left"),
        Side::Right => write_attr(out, "POSITION", "bottom_or_right"),
    }
    if let Some(color) = node.text_color {
        write_color(out, "COLOR", "ALPHA", color);
    }
    if let Some(color) = node.background_color {
        write_color(out, "BACKGROUND_COLOR", "BACKGROUND_ALPHA", color);
    }
    let emitted = |name: &str| -> bool {
        match name {
            "TEXT" => matches!(node.text_source, TextSource::Text),
            "LOCALIZED_TEXT" => matches!(node.text_source, TextSource::Localized { .. }),
            "ID" => true,
            "CREATED" => node.created_ms.is_some(),
            "MODIFIED" => node.modified_ms.is_some(),
            "FOLDED" => node.folded || is_root,
            "POSITION" => !matches!(node.side, Side::Inherit),
            "COLOR" => node.text_color.is_some(),
            "ALPHA" => node.text_color.is_some_and(|c| !c.is_opaque()),
            "BACKGROUND_COLOR" => node.background_color.is_some(),
            "BACKGROUND_ALPHA" => node.background_color.is_some_and(|c| !c.is_opaque()),
            _ => false,
        }
    };
    let mut unknown = node.unknown_attrs.clone();
    unknown.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    for (name, value) in &unknown {
        if emitted(name) {
            continue;
        }
        write_attr(out, name, value);
    }
}

fn write_edge_attrs(out: &mut String, node: &Node) {
    if let Some(color) = node.edge_color {
        write_color(out, "COLOR", "ALPHA", color);
    }
    let mut unknown = node.edge_unknown_attrs.clone();
    unknown.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    for (name, value) in &unknown {
        let emitted = match name.as_str() {
            "COLOR" => node.edge_color.is_some(),
            "ALPHA" => node.edge_color.is_some_and(|c| !c.is_opaque()),
            _ => false,
        };
        if emitted {
            continue;
        }
        write_attr(out, name, value);
    }
}

fn write_color(out: &mut String, color_attr: &str, alpha_attr: &str, color: Color) {
    write_attr(out, color_attr, &color.hex_rgb());
    if !color.is_opaque() {
        write_attr(out, alpha_attr, &color.a.to_string());
    }
}

fn write_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn write_attr(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    out.push_str(&escape_attr(value));
    out.push('"');
}

fn write_raw(out: &mut String, raw: &RawNode) {
    match raw {
        RawNode::Element(el) => {
            out.push('<');
            out.push_str(&el.name);
            for (name, value) in &el.attrs {
                write_attr(out, name, value);
            }
            if el.children.is_empty() {
                out.push_str("/>");
            } else {
                out.push('>');
                for child in &el.children {
                    write_raw(out, child);
                }
                out.push_str("</");
                out.push_str(&el.name);
                out.push('>');
            }
        }
        RawNode::Text(text) => out.push_str(&escape_text(text)),
        RawNode::Comment(text) => {
            out.push_str("<!--");
            out.push_str(&sanitize_xml_chars(text).replace("--", "- -"));
            out.push_str("-->");
        }
        RawNode::CData(text) => {
            out.push_str("<![CDATA[");
            out.push_str(&sanitize_xml_chars(text).replace("]]>", "]]]]><![CDATA[>"));
            out.push_str("]]>");
        }
    }
}

/// Escapes an XML attribute value, preserving whitespace control characters via character refs.
pub fn escape_attr(value: &str) -> String {
    let sanitized = sanitize_xml_chars(value);
    let mut out = String::with_capacity(sanitized.len());
    for ch in sanitized.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#xa;"),
            '\r' => out.push_str("&#xd;"),
            '\t' => out.push_str("&#x9;"),
            c => out.push(c),
        }
    }
    out
}

/// Escapes XML text content.
pub fn escape_text(value: &str) -> String {
    let sanitized = sanitize_xml_chars(value);
    let mut out = String::with_capacity(sanitized.len());
    for ch in sanitized.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// Replaces characters not legal in XML 1.0 (and lone surrogates cannot occur in Rust `str`).
pub fn sanitize_xml_chars(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            let code = ch as u32;
            let legal = code == 0x9
                || code == 0xA
                || code == 0xD
                || (0x20..=0xD7FF).contains(&code)
                || (0xE000..=0xFFFD).contains(&code)
                || (0x10000..=0x10FFFF).contains(&code);
            if legal { ch } else { '\u{FFFD}' }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mindmap_model::Side;

    fn sample() -> &'static str {
        r##"<map version="mind-my-business 0.1.0">
  <!-- comment -->
  <pins/>
  <node TEXT="Root" ID="ID_1" CREATED="100" MODIFIED="200" FOLDED="false" shape="ellipse">
    <theme name="default">
      <settings palette="#808080ff"/>
      <style-sheet><style name="default"/></style-sheet>
    </theme>
    <note format="html"><html><body><p>Hello &amp; world</p></body></html></note>
    <node TEXT="Left" ID="ID_2" POSITION="left" COLOR="#112233" ALPHA="128" FOLDED="true">
      <edge COLOR="#ff0000" WIDTH="3"/>
      <node TEXT="Deep" ID="ID_3" BACKGROUND_COLOR="#ffee00"/>
    </node>
    <node TEXT="Right" ID="ID_4" POSITION="bottom_or_right">
      <sticker name="check"/>
    </node>
  </node>
  <labels/>
</map>
"##
    }

    #[test]
    fn parses_core_attributes_and_preserves_unknown() {
        let res = parse_bytes(sample().as_bytes()).unwrap();
        let doc = &res.document;
        let root = doc.expect_node(doc.root_id());
        assert_eq!(root.text, "Root");
        assert_eq!(root.xml_id, "ID_1");
        assert_eq!(root.created_ms, Some(100));
        assert_eq!(root.modified_ms, Some(200));
        assert!(!root.folded);
        assert_eq!(root.children.len(), 2);
        assert_eq!(root.unknown_children.len(), 2); // theme + note
        assert_eq!(root.unknown_attrs.len(), 1); // shape
        let left = doc.expect_node(root.children[0]);
        assert_eq!(left.text, "Left");
        assert_eq!(left.side, Side::Left);
        assert!(left.folded);
        assert_eq!(left.text_color, Some(Color::rgba(0x11, 0x22, 0x33, 128)));
        assert_eq!(left.edge_color, Some(Color::rgb(0xff, 0, 0)));
        assert_eq!(
            left.edge_unknown_attrs,
            vec![("WIDTH".to_string(), "3".to_string())]
        );
        let deep = doc.expect_node(left.children[0]);
        assert_eq!(deep.background_color, Some(Color::rgb(0xff, 0xee, 0)));
        let right = doc.expect_node(root.children[1]);
        assert_eq!(right.side, Side::Right);
        assert_eq!(right.unknown_children.len(), 1);
        assert_eq!(doc.map_meta.version.as_deref(), Some("mind-my-business 0.1.0"));
        assert_eq!(doc.map_meta.before_root.len(), 2); // comment + pins
        assert_eq!(doc.map_meta.after_root.len(), 1); // tags
    }

    #[test]
    fn serialize_is_idempotent_and_roundtrips() {
        let res = parse_bytes(sample().as_bytes()).unwrap();
        let out1 = serialize(&res.document);
        let res2 = parse_bytes(out1.as_bytes()).unwrap();
        let out2 = serialize(&res2.document);
        assert_eq!(out1, out2, "first save:\n{out1}\nsecond save:\n{out2}");
        let out3 = serialize(&res2.document);
        let res3 = parse_bytes(out3.as_bytes()).unwrap();
        let root1 = res.document.expect_node(res.document.root_id());
        let root3 = res3.document.expect_node(res3.document.root_id());
        assert_eq!(root1.text, root3.text);
        assert_eq!(root1.children.len(), root3.children.len());
        // preserved raw content semantic equality
        assert_eq!(root1.unknown_children, root3.unknown_children);
    }

    #[test]
    fn escaping_and_whitespace_roundtrip() {
        let mut doc = Document::new(1);
        let root = doc.root_id();
        doc.expect_node_mut(root).text =
            "A & B < C > D \"quoted\" 'single'\nsecond\tline  trailing ".to_string();
        let xml = serialize(&doc);
        assert!(xml.contains("&#xa;"));
        assert!(xml.contains("&#x9;"));
        let res = parse_bytes(xml.as_bytes()).unwrap();
        assert_eq!(
            res.document.expect_node(res.document.root_id()).text,
            "A & B < C > D \"quoted\" 'single'\nsecond\tline  trailing "
        );
    }

    #[test]
    fn illegal_chars_sanitized() {
        let mut doc = Document::new(1);
        doc.expect_node_mut(doc.root_id()).text = "a\0b\u{1}c".to_string();
        let xml = serialize(&doc);
        let res = parse_bytes(xml.as_bytes()).unwrap();
        assert_eq!(
            res.document.expect_node(res.document.root_id()).text,
            "a\u{FFFD}b\u{FFFD}c"
        );
    }

    #[test]
    fn colors_parse_all_forms() {
        assert_eq!(
            parse_color_value("#336699"),
            ColorParse::Color(Color::rgb(0x33, 0x66, 0x99))
        );
        assert_eq!(
            parse_color_value("#11223380"),
            ColorParse::Color(Color::rgba(0x11, 0x22, 0x33, 0x80))
        );
        assert_eq!(parse_color_value("none"), ColorParse::Unset);
        assert_eq!(parse_color_value("#xyz"), ColorParse::Invalid);
        assert_eq!(parse_color_value("#12345"), ColorParse::Invalid);
    }

    #[test]
    fn encoding_handling() {
        let xml = r##"<map version="mind-my-business 0.1.0"><node TEXT="Grüße 😀" ID="ID_1"/></map>"##;
        // UTF-8 BOM
        let mut with_bom = vec![0xEF, 0xBB, 0xBF];
        with_bom.extend_from_slice(xml.as_bytes());
        let r = parse_bytes(&with_bom).unwrap();
        assert_eq!(
            r.document.expect_node(r.document.root_id()).text,
            "Grüße 😀"
        );
        // UTF-16 LE BOM
        let mut utf16 = vec![0xFF, 0xFE];
        for unit in xml.encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        let r2 = parse_bytes(&utf16).unwrap();
        assert_eq!(
            r2.document.expect_node(r2.document.root_id()).text,
            "Grüße 😀"
        );
        // invalid UTF-8
        assert!(matches!(
            parse_bytes(&[0xFF, 0x41, 0x42]),
            Err(LoadError::UnsupportedEncoding(_))
        ));
    }

    #[test]
    fn rejects_doctype_and_entities() {
        let xxe = r#"<!DOCTYPE map [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><map><node TEXT="&xxe;" ID="ID_1"/></map>"#;
        assert_eq!(
            parse_bytes(xxe.as_bytes()).unwrap_err(),
            LoadError::DoctypeNotAllowed
        );
        let unknown = r#"<map><node TEXT="&bogus;" ID="ID_1"/></map>"#;
        assert!(matches!(
            parse_bytes(unknown.as_bytes()),
            Err(LoadError::Xml { .. })
        ));
    }

    #[test]
    fn rejects_bad_structure() {
        assert!(matches!(
            parse_bytes(b"not xml").unwrap_err(),
            LoadError::Xml { .. }
        ));
        assert!(matches!(
            parse_bytes(b"<svg/>").unwrap_err(),
            LoadError::NotMap(_)
        ));
        assert_eq!(
            parse_bytes(b"<map></map>").unwrap_err(),
            LoadError::NoRootNode
        );
        assert_eq!(
            parse_bytes(b"<map><node ID=\"ID_1\"/><node ID=\"ID_2\"/></map>").unwrap_err(),
            LoadError::MultipleRootNodes(2)
        );
        let malformed = b"<map><node TEXT=\"x\" ID=\"ID_1\"></map>";
        let err = parse_bytes(malformed).unwrap_err();
        assert!(matches!(err, LoadError::Xml { .. }), "{err:?}");
    }

    #[test]
    fn repairs_ids() {
        let xml = r#"<map><node TEXT="A"><node TEXT="B" ID="ID_5"/><node TEXT="C" ID="ID_5"/></node></map>"#;
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let doc = &res.document;
        let root = doc.expect_node(doc.root_id());
        assert!(root.xml_id.starts_with("ID_"));
        let b = doc.expect_node(root.children[0]);
        let c = doc.expect_node(root.children[1]);
        assert_eq!(b.xml_id, "ID_5");
        assert_ne!(c.xml_id, "ID_5");
        assert_ne!(c.xml_id, b.xml_id);
        assert!(res.warnings.iter().any(|w| w.contains("duplicate")));
        assert!(doc.validate().is_ok());
    }

    #[test]
    fn localized_text_resolution() {
        let xml = r##"<map version="mind-my-business 0.0.1"><node LOCALIZED_TEXT="new_mindmap" shape="ellipse"/></map>"##;
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let root = res.document.expect_node(res.document.root_id());
        assert_eq!(root.text, "New Mindmap");
        assert_eq!(
            root.text_source,
            TextSource::Localized {
                key: "new_mindmap".into()
            }
        );
        let out = serialize(&res.document);
        assert!(out.contains("LOCALIZED_TEXT=\"new_mindmap\""));
        assert!(!out.contains(" TEXT="));
        // version preserved
        assert!(out.contains("version=\"mind-my-business 0.0.1\""));
    }

    #[test]
    fn invalid_known_attr_preserved_as_unknown() {
        let xml = r##"<map><node TEXT="A" ID="ID_1" MODIFIED="nope" COLOR="#xyz" FOLDED="maybe"/></map>"##;
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let root = res.document.expect_node(res.document.root_id());
        assert_eq!(root.modified_ms, None);
        assert_eq!(root.text_color, None);
        assert!(!root.folded);
        assert!(
            root.unknown_attrs
                .iter()
                .any(|(k, v)| k == "MODIFIED" && v == "nope")
        );
        assert!(
            root.unknown_attrs
                .iter()
                .any(|(k, v)| k == "COLOR" && v == "#xyz")
        );
        assert!(
            root.unknown_attrs
                .iter()
                .any(|(k, v)| k == "FOLDED" && v == "maybe")
        );
        let out = serialize(&res.document);
        assert!(out.contains("MODIFIED=\"nope\""));
        assert!(out.contains("COLOR=\"#xyz\""));
    }

    #[test]
    fn utf16_with_declaration_loads() {
        let xml = r#"<?xml version="1.0" encoding="UTF-16"?><map version="mind-my-business 0.1.0"><node TEXT="Hi" ID="ID_1"/></map>"#;
        let mut utf16 = vec![0xFF, 0xFE];
        for unit in xml.encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        let res = parse_bytes(&utf16).unwrap();
        assert_eq!(res.document.expect_node(res.document.root_id()).text, "Hi");
        let mut utf16be = vec![0xFE, 0xFF];
        let xml_be = xml.replace("UTF-16", "UTF-16BE");
        for unit in xml_be.encode_utf16() {
            utf16be.extend_from_slice(&unit.to_be_bytes());
        }
        assert!(parse_bytes(&utf16be).is_ok());
        // UTF-8 bytes declaring UTF-16 must be rejected.
        let mismatched =
            b"<?xml version=\"1.0\" encoding=\"UTF-16\"?><map><node TEXT=\"x\" ID=\"ID_1\"/></map>";
        assert!(matches!(
            parse_bytes(mismatched),
            Err(LoadError::UnsupportedEncodingDeclaration(_))
        ));
    }

    #[test]
    fn depth_limits_return_errors_without_stack_overflow() {
        let mut xml = String::from("<map>");
        for _ in 0..11_000 {
            xml.push_str("<x>");
        }
        xml.push_str("<node TEXT=\"Deep\" ID=\"ID_1\"/>");
        for _ in 0..11_000 {
            xml.push_str("</x>");
        }
        xml.push_str("</map>");
        let err = parse_bytes(xml.as_bytes()).unwrap_err();
        assert!(matches!(err, LoadError::LimitExceeded(_)), "{err:?}");
    }

    #[test]
    fn arbitrary_bytes_never_panic() {
        let mut state: u64 = 0x1234_5678_9abc_def0;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as u8
        };
        for len in 0..300usize {
            for _ in 0..5 {
                let bytes: Vec<u8> = (0..len).map(|_| next()).collect();
                let _ = parse_bytes(&bytes);
            }
        }
    }

    #[test]
    fn new_map_child_serialization_compatibility() {
        let mut doc = Document::new(1_000);
        let root = doc.root_id();
        let child = doc.insert_new_node(root, None, "Child".into(), 2_000);
        let out = serialize(&doc);
        assert!(out.starts_with("<map version=\"mind-my-business 0.1.0\">"));
        assert!(out.contains("FOLDED=\"false\""), "{out}");
        assert!(
            out.contains("<node TEXT=\"Child\" ID=\"ID_2\" CREATED=\"2000\" MODIFIED=\"2000\"/>"),
            "{out}"
        );
        let res = parse_bytes(out.as_bytes()).unwrap();
        assert_eq!(res.document.node_count(), 2);
        assert_eq!(
            res.document
                .expect_node(res.document.root_id())
                .children
                .len(),
            1
        );
        let _ = child;
    }

    #[test]
    fn localized_text_becomes_plain_after_edit_and_deleted_subtree_omitted() {
        let xml = r##"<map version="mind-my-business 0.1.0"><node LOCALIZED_TEXT="new_mindmap" FOLDED="false"><node TEXT="Keep" ID="ID_2"/><node TEXT="Drop" ID="ID_3"><node TEXT="Nested" ID="ID_4"/></node></node></map>"##;
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let mut editor = mindmap_editor::Editor::from_document(res.document, false);
        // Edit localized root text.
        editor.begin_edit();
        editor.set_edit_text("My Root");
        editor.commit_edit(10);
        // Delete subtree at Drop.
        let drop_id = editor
            .doc
            .iter()
            .find(|(_, n)| n.text == "Drop")
            .map(|(id, _)| id)
            .unwrap();
        editor.selection = drop_id;
        assert!(editor.delete_selected());
        let out = serialize(&editor.doc);
        assert!(!out.contains("LOCALIZED_TEXT"));
        assert!(out.contains("TEXT=\"My Root\""));
        assert!(!out.contains("Nested"));
        assert!(out.contains("Keep"));
    }

    #[test]
    fn multiple_edges_preserve_extra_as_unknown() {
        let xml = r##"<map><node TEXT="A" ID="ID_1"><edge COLOR="#ff0000"/><edge COLOR="#00ff00"/></node></map>"##;
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let root = res.document.expect_node(res.document.root_id());
        assert_eq!(root.edge_color, Some(Color::rgb(255, 0, 0)));
        assert_eq!(root.unknown_children.len(), 1);
        let out = serialize(&res.document);
        assert!(out.contains("COLOR=\"#ff0000\""));
        assert!(out.contains("COLOR=\"#00ff00\""));
    }

    #[test]
    fn alpha_attributes_are_order_independent() {
        let xml = r##"<map><node TEXT="A" ID="ID_1" ALPHA="51" COLOR="#336699" BACKGROUND_ALPHA="102" BACKGROUND_COLOR="#112233"><edge ALPHA="40" COLOR="#ff0000"/></node></map>"##;
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let root = res.document.expect_node(res.document.root_id());
        assert_eq!(root.text_color, Some(Color::rgba(0x33, 0x66, 0x99, 51)));
        assert_eq!(
            root.background_color,
            Some(Color::rgba(0x11, 0x22, 0x33, 102))
        );
        assert_eq!(root.edge_color, Some(Color::rgba(0xff, 0, 0, 40)));
        assert!(root.unknown_attrs.is_empty());
        // Alpha without color remains preserved as unknown content.
        let xml2 = r##"<map><node TEXT="A" ID="ID_1" ALPHA="51"/></map>"##;
        let res2 = parse_bytes(xml2.as_bytes()).unwrap();
        let root2 = res2.document.expect_node(res2.document.root_id());
        assert_eq!(root2.text_color, None);
        assert!(
            root2
                .unknown_attrs
                .iter()
                .any(|(k, v)| k == "ALPHA" && v == "51")
        );
    }
}
