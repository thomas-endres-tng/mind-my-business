//! `.mm` XML reader and canonical writer.
//!
//! Loading is tolerant of unknown content (which is preserved verbatim) but strict
//! about structural validity, XML security, and configured resource limits.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;

use mindmap_model::{
    Color, Document, MapMeta, ModelError, Node, NodeId, RawElement, RawNode, Side, TextSource,
    numeric_id_suffix,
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
    // Characters XML 1.0 forbids are replaced exactly as the writer does, so the
    // loaded document already equals what will be saved (e.g. IDs that differ only
    // in such characters are detected as duplicates now, not after the next save).
    let text = match text {
        Cow::Borrowed(t) => sanitize_input(t),
        Cow::Owned(t) => Cow::Owned(sanitize_input(&t).into_owned()),
    };
    let repaired = match repair_surrogate_refs(&text) {
        Cow::Owned(t) => Some(t),
        Cow::Borrowed(_) => None,
    };
    let text = repaired.map_or(text, Cow::Owned);
    let (declared_encoding, body_start) = read_xml_declaration(&text);
    if let Some(enc) = declared_encoding
        && !source_encoding.accepts_declaration(&enc)
    {
        return Err(LoadError::UnsupportedEncodingDeclaration(enc));
    }
    // DOCTYPE (and with it any entity definition) is rejected by `parse_dom`
    // when the reader reports it, so no external or internal entities are ever expanded.
    let root = parse_dom(&text[body_start..])?;
    build_document(root)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

impl SourceEncoding {
    fn accepts_declaration(self, declared: &str) -> bool {
        let lower = declared.to_ascii_lowercase();
        match self {
            SourceEncoding::Utf8 => {
                matches!(lower.as_str(), "utf-8" | "utf8" | "us-ascii" | "ascii")
            }
            SourceEncoding::Utf16Le => {
                matches!(lower.as_str(), "utf-16" | "utf-16le" | "utf16" | "utf16le")
            }
            SourceEncoding::Utf16Be => {
                matches!(lower.as_str(), "utf-16" | "utf-16be" | "utf16" | "utf16be")
            }
        }
    }
}

/// Decodes the file bytes. UTF-8 input is borrowed, not copied.
fn decode_bytes(bytes: &[u8]) -> Result<(Cow<'_, str>, SourceEncoding), LoadError> {
    let utf8 = |data| {
        std::str::from_utf8(data)
            .map(|s| (Cow::Borrowed(s), SourceEncoding::Utf8))
            .map_err(|e| LoadError::UnsupportedEncoding(format!("invalid UTF-8: {e}")))
    };
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return utf8(rest);
    }
    let (little, payload) = match bytes {
        [0xFF, 0xFE, rest @ ..] => (true, rest),
        [0xFE, 0xFF, rest @ ..] => (false, rest),
        _ => return utf8(bytes),
    };
    if !payload.len().is_multiple_of(2) {
        return Err(LoadError::UnsupportedEncoding(
            "UTF-16 data has an odd number of bytes".to_string(),
        ));
    }
    let units: Vec<u16> = payload
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| {
            if little {
                u16::from_le_bytes(pair)
            } else {
                u16::from_be_bytes(pair)
            }
        })
        .collect();
    let text = String::from_utf16(&units)
        .map_err(|e| LoadError::UnsupportedEncoding(format!("invalid UTF-16: {e}")))?;
    let encoding = if little {
        SourceEncoding::Utf16Le
    } else {
        SourceEncoding::Utf16Be
    };
    Ok((Cow::Owned(text), encoding))
}

/// Java-based editors (FreeMind, Freeplane) write characters outside the BMP (e.g.
/// emoji) as UTF-16 surrogate pairs of character references (`&#55357;&#56842;`),
/// which XML forbids. Pairs are combined into one reference to the real character;
/// lone surrogates become U+FFFD, matching how other illegal characters are handled.
/// Comments, CDATA sections and processing instructions are left untouched.
fn repair_surrogate_refs(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut copied = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'<' => {
                let rest = &text[i..];
                let skip = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")]
                    .into_iter()
                    .find(|(open, _)| rest.starts_with(open));
                i = match skip {
                    Some((open, close)) => rest[open.len()..]
                        .find(close)
                        .map_or(bytes.len(), |p| i + open.len() + p + close.len()),
                    None => i + 1,
                };
            }
            b'&' => {
                let Some((unit, len)) = surrogate_ref(&text[i..]) else {
                    i += 1;
                    continue;
                };
                out.push_str(&text[copied..i]);
                i += len;
                let mut ch = '\u{FFFD}';
                if (0xD800..0xDC00).contains(&unit)
                    && let Some((low, low_len)) = surrogate_ref(&text[i..])
                    && (0xDC00..0xE000).contains(&low)
                {
                    i += low_len;
                    ch = char::from_u32(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00))
                        .expect("surrogate pair decodes to a valid scalar value");
                }
                out.push_str(&format!("&#x{:X};", u32::from(ch)));
                copied = i;
            }
            _ => i += 1,
        }
    }
    if copied == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[copied..]);
    Cow::Owned(out)
}

/// Parses a character reference at the start of `s` and returns its value and
/// byte length if it denotes a UTF-16 surrogate code unit.
fn surrogate_ref(s: &str) -> Option<(u32, usize)> {
    let body = s.strip_prefix("&#")?;
    let end = body.bytes().take(12).position(|b| b == b';')?;
    let digits = &body[..end];
    let (digits, radix) = match digits.strip_prefix('x') {
        Some(hex) => (hex, 16),
        None => (digits, 10),
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    let value = u32::from_str_radix(digits, radix).ok()?;
    (0xD800..0xE000)
        .contains(&value)
        .then_some((value, 2 + end + 1))
}

/// Returns the declared encoding (if any) and the byte offset after the XML declaration.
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
        let Some(after) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let after = after.trim_start();
        if let Some(q @ ('"' | '\'')) = after.chars().next() {
            let after_q = &after[1..];
            if let Some(endq) = after_q.find(q) {
                encoding = Some(after_q[..endq].to_string());
                break;
            }
        }
    }
    (encoding, skip + end_rel + 2)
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

    /// Appends character data, merging with a preceding text node.
    fn push_text(&mut self, text: String) {
        match self.children.last_mut() {
            Some(DomNode::Text(existing)) => existing.push_str(&text),
            _ => self.children.push(DomNode::Text(text)),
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

    // Content outside the root element (whitespace, comments, processing
    // instructions, the XML declaration) carries no map data and is dropped.
    loop {
        let event = reader
            .read_event()
            .map_err(|e| xml_error(&reader, &e.to_string()))?;
        match event {
            Event::Start(_) | Event::Empty(_) if stack.len() >= MAX_XML_DEPTH => {
                return Err(LoadError::LimitExceeded(format!(
                    "XML nesting depth exceeds {MAX_XML_DEPTH}"
                )));
            }
            Event::Start(e) => stack.push(element_start(&e, &reader)?),
            Event::Empty(e) => {
                let el = element_start(&e, &reader)?;
                close_element(&mut stack, &mut root, el)?;
            }
            Event::End(_) => {
                let Some(el) = stack.pop() else {
                    return Err(xml_error(&reader, "unexpected closing tag"));
                };
                close_element(&mut stack, &mut root, el)?;
            }
            Event::Text(e) => {
                if let Some(top) = stack.last_mut() {
                    top.push_text(e.xml_content(XmlVersion::Implicit1_0).into_owned());
                }
            }
            Event::GeneralRef(e) => {
                let resolved = resolve_reference(&e).map_err(|msg| xml_error(&reader, &msg))?;
                if let Some(top) = stack.last_mut() {
                    top.push_text(resolved);
                }
            }
            Event::CData(e) => {
                if let Some(top) = stack.last_mut() {
                    let text = e.xml_content(XmlVersion::Implicit1_0).into_owned();
                    top.children.push(DomNode::CData(text));
                }
            }
            Event::Comment(e) => {
                if let Some(top) = stack.last_mut() {
                    let text = e.xml_content(XmlVersion::Implicit1_0).into_owned();
                    top.children.push(DomNode::Comment(text));
                }
            }
            Event::Decl(_) | Event::PI(_) => {}
            Event::DocType(_) => return Err(LoadError::DoctypeNotAllowed),
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(xml_error(
            &reader,
            "unexpected end of file inside an element",
        ));
    }
    root.ok_or_else(|| LoadError::Xml {
        message: "document contains no root element".to_string(),
        position: 0,
        line: 1,
        column: 1,
    })
}

/// Attaches a completed element to its parent, or makes it the document root.
fn close_element(
    stack: &mut [DomElement],
    root: &mut Option<DomElement>,
    el: DomElement,
) -> Result<(), LoadError> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(DomNode::Element(el));
    } else if root.is_none() {
        *root = Some(el);
    } else {
        return Err(LoadError::NotMap("multiple top-level elements".to_string()));
    }
    Ok(())
}

fn element_start(
    e: &quick_xml::events::BytesStart<'_>,
    reader: &Reader<&[u8]>,
) -> Result<DomElement, LoadError> {
    let name = e.name().as_ref().to_string();
    // The reader does not validate names, and names cannot be escaped on output.
    if !is_xml_name(&name) {
        return Err(xml_error(reader, &format!("invalid element name `{name}`")));
    }
    let mut attrs = Vec::new();
    for attr in e.attributes() {
        let attr = attr.map_err(|err| xml_error(reader, &err.to_string()))?;
        let key = attr.key.as_ref().to_string();
        if !is_xml_name(&key) {
            return Err(xml_error(
                reader,
                &format!("invalid attribute name `{key}`"),
            ));
        }
        let value = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|err| xml_error(reader, &err.to_string()))?;
        // Character references (e.g. `&#1;`) can decode to characters XML forbids.
        let value = sanitize_input(&value).into_owned();
        attrs.push((key, value));
    }
    Ok(DomElement {
        name,
        attrs,
        children: Vec::new(),
    })
}

/// XML 1.0 (fifth edition) `Name` production.
fn is_xml_name(name: &str) -> bool {
    fn is_start(ch: char) -> bool {
        matches!(ch,
            ':' | 'A'..='Z' | '_' | 'a'..='z'
            | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
            | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}'
            | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}'
            | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}')
    }
    let mut chars = name.chars();
    chars.next().is_some_and(is_start)
        && chars.all(|ch| {
            is_start(ch)
                || matches!(ch,
                    '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
        })
}

fn resolve_reference(e: &quick_xml::events::BytesRef<'_>) -> Result<String, String> {
    if let Some(ch) = e
        .resolve_char_ref()
        .map_err(|err| format!("invalid character reference: {err}"))?
    {
        return Ok(sanitize_xml_chars(&ch.to_string()));
    }
    let name = e.xml10_content().into_owned();
    if let Some(value) = resolve_xml_entity(&name) {
        return Ok(value.to_string());
    }
    Err(format!(
        "unknown entity reference `&{name};` (DTD entities are not supported)"
    ))
}

fn xml_error(reader: &Reader<&[u8]>, message: &str) -> LoadError {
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
    for (name, value) in map.attrs {
        if name == "version" {
            meta.version = Some(value);
        } else {
            meta.unknown_attrs.push((name, value));
        }
    }

    let mut root_elements: Vec<DomElement> = Vec::new();
    for child in map.children {
        let raw = match child {
            DomNode::Element(el) if el.name == "node" => {
                root_elements.push(el);
                continue;
            }
            other => match layout_child(other) {
                Some(raw) => raw,
                None => continue,
            },
        };
        if root_elements.is_empty() {
            meta.before_root.push(raw);
        } else {
            meta.after_root.push(raw);
        }
    }
    let root_el = match root_elements.len() {
        0 => return Err(LoadError::NoRootNode),
        1 => root_elements.pop().expect("length checked"),
        n => return Err(LoadError::MultipleRootNodes(n)),
    };

    // Nodes are numbered in document (pre-)order; `links[i]` holds node i's tree links.
    let mut nodes: Vec<Node> = Vec::new();
    let mut links: Vec<(Option<NodeId>, Vec<NodeId>)> = Vec::new();
    let mut work: Vec<(DomElement, Option<NodeId>, usize)> = vec![(root_el, None, 1)];
    while let Some((el, parent, depth)) = work.pop() {
        if depth > MAX_TREE_DEPTH {
            return Err(LoadError::LimitExceeded(format!(
                "node tree depth exceeds {MAX_TREE_DEPTH}"
            )));
        }
        if nodes.len() >= MAX_NODE_COUNT {
            return Err(LoadError::LimitExceeded(format!(
                "node count exceeds {MAX_NODE_COUNT}"
            )));
        }
        let id = NodeId(u32::try_from(nodes.len()).expect("bounded by MAX_NODE_COUNT"));
        let (node, children) = parse_node(el, &mut warnings);
        if let Some(parent) = parent {
            links[parent.0 as usize].1.push(id);
        }
        nodes.push(node);
        links.push((parent, Vec::new()));
        work.extend(
            children
                .into_iter()
                .rev()
                .map(|child| (child, Some(id), depth + 1)),
        );
    }

    let xml_ids = repair_ids(nodes.iter().map(Node::xml_id), &mut warnings);
    let nodes = nodes
        .into_iter()
        .zip(links)
        .zip(xml_ids)
        .enumerate()
        .map(|(index, ((node, (parent, children)), xml_id))| {
            let id = NodeId(index as u32);
            (id, node.with_xml_id(xml_id).with_links(parent, children))
        })
        .collect();
    let doc = Document::from_parts(NodeId(0), nodes, meta).map_err(LoadError::InvalidDocument)?;
    Ok(LoadResult {
        document: doc,
        warnings,
    })
}

/// Parses one `<node>` element into a detached node plus its child `<node>` elements.
fn parse_node(el: DomElement, warnings: &mut Vec<String>) -> (Node, Vec<DomElement>) {
    let mut text: Option<String> = None;
    let mut localized: Option<String> = None;
    let mut raw_id = String::new();
    let mut created: Option<i64> = None;
    let mut modified: Option<i64> = None;
    let mut folded = false;
    let mut side = Side::Inherit;
    let mut text_color: Option<Color> = None;
    let mut background_color: Option<Color> = None;
    let mut edge_color: Option<Color> = None;
    let mut text_alpha: Option<(String, String)> = None;
    let mut background_alpha: Option<(String, String)> = None;
    let mut unknown_attrs: Vec<(String, String)> = Vec::new();
    let mut edge_unknown_attrs: Vec<(String, String)> = Vec::new();

    for (name, value) in el.attrs {
        match name.as_str() {
            "TEXT" => text = Some(value),
            "LOCALIZED_TEXT" => localized = Some(value),
            "ID" => raw_id = value,
            "CREATED" => parse_known(
                name,
                value,
                parse_timestamp,
                &mut created,
                &mut unknown_attrs,
                warnings,
            ),
            "MODIFIED" => parse_known(
                name,
                value,
                parse_timestamp,
                &mut modified,
                &mut unknown_attrs,
                warnings,
            ),
            "FOLDED" => parse_known(
                name,
                value,
                parse_folded,
                &mut folded,
                &mut unknown_attrs,
                warnings,
            ),
            "POSITION" => parse_known(
                name,
                value,
                parse_side,
                &mut side,
                &mut unknown_attrs,
                warnings,
            ),
            "COLOR" => parse_color_attr(name, value, &mut text_color, &mut unknown_attrs, warnings),
            "BACKGROUND_COLOR" => parse_color_attr(
                name,
                value,
                &mut background_color,
                &mut unknown_attrs,
                warnings,
            ),
            "ALPHA" => text_alpha = Some((name, value)),
            "BACKGROUND_ALPHA" => background_alpha = Some((name, value)),
            _ => unknown_attrs.push((name, value)),
        }
    }
    // Alpha may precede its color attribute, so it is applied after all attributes are read.
    apply_alpha(&mut text_color, text_alpha, &mut unknown_attrs);
    apply_alpha(&mut background_color, background_alpha, &mut unknown_attrs);

    let (text, text_source) = match (text, localized) {
        (Some(t), localized) => {
            // TEXT wins; a redundant LOCALIZED_TEXT is preserved verbatim.
            if let Some(key) = localized {
                unknown_attrs.push(("LOCALIZED_TEXT".to_string(), key));
            }
            (t, TextSource::Text)
        }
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
    let mut children: Vec<DomElement> = Vec::new();
    let mut edge_seen = false;
    for child in el.children {
        match child {
            DomNode::Element(child_el) if child_el.name == "node" => children.push(child_el),
            DomNode::Element(edge) if edge.name == "edge" && !edge_seen => {
                edge_seen = true;
                let mut edge_alpha: Option<(String, String)> = None;
                for (name, value) in edge.attrs {
                    match name.as_str() {
                        "COLOR" => parse_color_attr(
                            name,
                            value,
                            &mut edge_color,
                            &mut edge_unknown_attrs,
                            warnings,
                        ),
                        "ALPHA" => edge_alpha = Some((name, value)),
                        _ => edge_unknown_attrs.push((name, value)),
                    }
                }
                apply_alpha(&mut edge_color, edge_alpha, &mut edge_unknown_attrs);
                unknown_children.extend(edge.children.into_iter().filter_map(layout_child));
            }
            other => unknown_children.extend(layout_child(other)),
        }
    }

    let mut node = Node::new(raw_id, text, created.unwrap_or(0));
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
    (node, children)
}

/// Converts a child of `<map>`, `<node>` or `<edge>` for preservation. The writer
/// re-indents these children, so surrounding whitespace is insignificant: it is
/// trimmed (and whitespace-only text dropped) to keep repeated saves identical.
fn layout_child(child: DomNode) -> Option<RawNode> {
    match child {
        DomNode::Text(t) => {
            let trimmed = t.trim();
            (!trimmed.is_empty()).then(|| RawNode::Text(trimmed.to_string()))
        }
        other => Some(other.into_raw()),
    }
}

/// Parses a known attribute; invalid values are kept verbatim as unknown attributes.
fn parse_known<T>(
    name: String,
    value: String,
    parse: fn(&str) -> Option<T>,
    slot: &mut T,
    unknown: &mut Vec<(String, String)>,
    warnings: &mut Vec<String>,
) {
    match parse(&value) {
        Some(parsed) => *slot = parsed,
        None => {
            warnings.push(format!("invalid {name} value `{value}` preserved as-is"));
            unknown.push((name, value));
        }
    }
}

fn parse_color_attr(
    name: String,
    value: String,
    slot: &mut Option<Color>,
    unknown: &mut Vec<(String, String)>,
    warnings: &mut Vec<String>,
) {
    match parse_color_value(&value) {
        ColorParse::Unset => *slot = None,
        ColorParse::Color(c) => *slot = Some(c),
        ColorParse::Invalid => {
            warnings.push(format!("invalid {name} value `{value}` preserved as-is"));
            unknown.push((name, value));
        }
    }
}

/// Applies a separate alpha attribute to its color; otherwise preserves it verbatim.
fn apply_alpha(
    color: &mut Option<Color>,
    alpha: Option<(String, String)>,
    unknown: &mut Vec<(String, String)>,
) {
    let Some((name, value)) = alpha else {
        return;
    };
    match (color.as_mut(), parse_alpha(&value)) {
        (Some(color), Some(a)) => color.a = a,
        _ => unknown.push((name, value)),
    }
}

fn parse_timestamp(value: &str) -> Option<Option<i64>> {
    let v = value.parse::<i64>().ok()?;
    (v >= 0).then_some(Some(v))
}

fn parse_folded(value: &str) -> Option<bool> {
    let normalized = value.trim();
    if normalized.eq_ignore_ascii_case("true") {
        Some(true)
    } else if normalized.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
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
    if !hex.is_ascii() || !matches!(hex.len(), 6 | 8) {
        return ColorParse::Invalid;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let (Some(r), Some(g), Some(b)) = (channel(0), channel(2), channel(4)) else {
        return ColorParse::Invalid;
    };
    if hex.len() == 6 {
        return ColorParse::Color(Color::rgb(r, g, b));
    }
    match channel(6) {
        Some(a) => ColorParse::Color(Color::rgba(r, g, b, a)),
        None => ColorParse::Invalid,
    }
}

/// Returns the final ID for each node: existing unique IDs are kept, missing and
/// duplicate IDs are replaced with fresh `ID_<n>` values above the highest existing one.
fn repair_ids<'a>(ids: impl Iterator<Item = &'a str>, warnings: &mut Vec<String>) -> Vec<String> {
    let ids: Vec<&str> = ids.collect();
    let mut next = ids
        .iter()
        .filter_map(|id| numeric_id_suffix(id))
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let taken: HashSet<&str> = ids.iter().copied().filter(|id| !id.is_empty()).collect();
    let mut fresh_id = || loop {
        let candidate = format!("ID_{next}");
        next = next.saturating_add(1);
        if !taken.contains(candidate.as_str()) {
            return candidate;
        }
    };
    let mut seen: HashSet<&str> = HashSet::new();
    let mut result = Vec::with_capacity(ids.len());
    for id in &ids {
        if id.is_empty() {
            let new_id = fresh_id();
            warnings.push(format!("node without ID received new ID `{new_id}`"));
            result.push(new_id);
        } else if !seen.insert(id) {
            let new_id = fresh_id();
            warnings.push(format!(
                "duplicate node ID `{id}` replaced with new ID `{new_id}`"
            ));
            result.push(new_id);
        } else {
            result.push((*id).to_string());
        }
    }
    result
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
    if let Some(version) = &doc.map_meta().version {
        write_attr(out, "version", version);
    }
    let mut unknown = doc.map_meta().unknown_attrs.clone();
    unknown.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    for (name, value) in &unknown {
        if name == "version" {
            continue;
        }
        write_attr(out, name, value);
    }
    out.push_str(">\n");

    for raw in &doc.map_meta().before_root {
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
                let has_children = !node.children().is_empty();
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
                for child in node.children().iter().rev() {
                    stack.push(WriteItem::Node {
                        id: *child,
                        depth: depth + 1,
                        is_root: false,
                    });
                }
            }
        }
    }

    for raw in &doc.map_meta().after_root {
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
    write_attr(out, "ID", node.xml_id());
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
            out.push_str(&escape_comment(text));
            out.push_str("-->");
        }
        RawNode::CData(text) => {
            out.push_str("<![CDATA[");
            out.push_str(&sanitize_xml_chars(text).replace("]]>", "]]]]><![CDATA[>"));
            out.push_str("]]>");
        }
    }
}

/// Makes text safe inside `<!-- -->`: XML forbids `--` anywhere in a comment and a
/// trailing `-` (which would form `--->`), so a space is inserted in both cases.
fn escape_comment(text: &str) -> String {
    let sanitized = sanitize_xml_chars(text);
    let mut out = String::with_capacity(sanitized.len());
    for ch in sanitized.chars() {
        if ch == '-' && out.ends_with('-') {
            out.push(' ');
        }
        out.push(ch);
    }
    if out.ends_with('-') {
        out.push(' ');
    }
    out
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

fn is_legal_xml_char(ch: char) -> bool {
    matches!(ch as u32, 0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}

/// Like [`sanitize_xml_chars`] but borrows when the input is already legal (the common case).
fn sanitize_input(text: &str) -> Cow<'_, str> {
    if text.chars().all(is_legal_xml_char) {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(sanitize_xml_chars(text))
    }
}

/// Replaces characters not legal in XML 1.0 (and lone surrogates cannot occur in Rust `str`).
pub fn sanitize_xml_chars(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if is_legal_xml_char(ch) {
                ch
            } else {
                '\u{FFFD}'
            }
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
        assert_eq!(root.xml_id(), "ID_1");
        assert_eq!(root.created_ms, Some(100));
        assert_eq!(root.modified_ms, Some(200));
        assert!(!root.folded);
        assert_eq!(root.children().len(), 2);
        assert_eq!(root.unknown_children.len(), 2); // theme + note
        assert_eq!(root.unknown_attrs.len(), 1); // shape
        let left = doc.expect_node(root.children()[0]);
        assert_eq!(left.text, "Left");
        assert_eq!(left.side, Side::Left);
        assert!(left.folded);
        assert_eq!(left.text_color, Some(Color::rgba(0x11, 0x22, 0x33, 128)));
        assert_eq!(left.edge_color, Some(Color::rgb(0xff, 0, 0)));
        assert_eq!(
            left.edge_unknown_attrs,
            vec![("WIDTH".to_string(), "3".to_string())]
        );
        let deep = doc.expect_node(left.children()[0]);
        assert_eq!(deep.background_color, Some(Color::rgb(0xff, 0xee, 0)));
        let right = doc.expect_node(root.children()[1]);
        assert_eq!(right.side, Side::Right);
        assert_eq!(right.unknown_children.len(), 1);
        assert_eq!(
            doc.map_meta().version.as_deref(),
            Some("mind-my-business 0.1.0")
        );
        assert_eq!(doc.map_meta().before_root.len(), 2); // comment + pins
        assert_eq!(doc.map_meta().after_root.len(), 1); // labels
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
        assert_eq!(root1.children().len(), root3.children().len());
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
        let xml =
            r##"<map version="mind-my-business 0.1.0"><node TEXT="Grüße 😀" ID="ID_1"/></map>"##;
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
        assert!(root.xml_id().starts_with("ID_"));
        let b = doc.expect_node(root.children()[0]);
        let c = doc.expect_node(root.children()[1]);
        assert_eq!(b.xml_id(), "ID_5");
        assert_ne!(c.xml_id(), "ID_5");
        assert_ne!(c.xml_id(), b.xml_id());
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
    fn doctype_text_inside_comments_and_cdata_is_not_rejected() {
        let xml = r##"<map><!-- see <!DOCTYPE html> --><node TEXT="A" ID="ID_1"><note format="html"><![CDATA[<!doctype html>]]></note></node></map>"##;
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let out = serialize(&res.document);
        assert!(out.contains("<!DOCTYPE html>"), "{out}");
        // The saved file can be reopened and is stable.
        let again = parse_bytes(out.as_bytes()).unwrap();
        assert_eq!(serialize(&again.document), out);
    }

    #[test]
    fn doctype_is_rejected_in_any_position_or_case() {
        for xml in [
            r#"<?xml version="1.0"?><!DOCTYPE map SYSTEM "http://example.invalid/x.dtd"><map><node ID="ID_1"/></map>"#,
            r#"<!DOCTYPE map [<!ENTITY a "aaaa">]><map><node TEXT="&a;" ID="ID_1"/></map>"#,
            r#"<!doctype map><map><node ID="ID_1"/></map>"#,
        ] {
            let err = parse_bytes(xml.as_bytes()).unwrap_err();
            assert!(
                matches!(err, LoadError::DoctypeNotAllowed | LoadError::Xml { .. }),
                "{xml}: {err:?}"
            );
        }
    }

    #[test]
    fn comments_are_always_written_as_valid_xml() {
        for text in ["a--b", "a---b", "trailing-", "--", "-", "- -", "ok"] {
            let mut doc = Document::new(1);
            doc.map_meta_mut()
                .before_root
                .push(RawNode::Comment(text.to_string()));
            let out = serialize(&doc);
            let body = out
                .split("<!--")
                .nth(1)
                .and_then(|rest| rest.split("-->").next())
                .unwrap();
            assert!(
                !body.contains("--") && !body.ends_with('-'),
                "{text:?} -> {body:?}"
            );
            parse_bytes(out.as_bytes()).unwrap_or_else(|e| panic!("{text:?}: {e}"));
        }
        assert_eq!(escape_comment("a---b"), "a- - -b");
        assert_eq!(escape_comment("ok"), "ok");
    }

    #[test]
    fn localized_text_next_to_text_is_preserved() {
        let xml = r#"<map><node LOCALIZED_TEXT="key" TEXT="Shown" ID="ID_1"/></map>"#;
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let root = res.document.expect_node(res.document.root_id());
        assert_eq!(root.text, "Shown");
        assert_eq!(root.text_source, TextSource::Text);
        let out = serialize(&res.document);
        assert!(out.contains(r#"LOCALIZED_TEXT="key""#), "{out}");
        assert!(out.contains(r#"TEXT="Shown""#), "{out}");
    }

    /// Found by fuzzing: IDs differing only in characters XML forbids became
    /// duplicates after saving, so every save changed the file.
    #[test]
    fn illegal_characters_are_normalized_on_load() {
        let xml = "<map><node TEXT=\"a\0b\" ID=\"ID_1\"><node ID=\"X\u{1}\"/><node ID=\"X\u{7}\"/></node></map>";
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let doc = &res.document;
        let root = doc.expect_node(doc.root_id());
        assert_eq!(root.text, "a\u{FFFD}b");
        let ids: Vec<&str> = root
            .children()
            .iter()
            .map(|c| doc.expect_node(*c).xml_id())
            .collect();
        assert_eq!(ids[0], "X\u{FFFD}");
        assert_ne!(ids[0], ids[1], "collision is repaired on load");
        assert!(res.warnings.iter().any(|w| w.contains("duplicate")));
        let out = serialize(doc);
        assert_eq!(
            serialize(&parse_bytes(out.as_bytes()).unwrap().document),
            out
        );
        let char_ref = parse_bytes(b"<map><node TEXT=\"&#1;\" ID=\"ID_1\"/></map>").unwrap();
        let root = char_ref.document.expect_node(char_ref.document.root_id());
        assert_eq!(root.text, "\u{FFFD}");
    }

    /// FreeMind/Freeplane write emoji as surrogate-pair character references.
    #[test]
    fn surrogate_pair_char_refs_are_combined() {
        let xml = "<map><node TEXT=\"a&#55357;&#56842;b\" ID=\"ID_1\">\
            <richcontent>x&#xD83D;&#xDE0A;y&#55357;z&#56842;<!--&#55357;--></richcontent>\
            </node></map>";
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let doc = &res.document;
        let root = doc.expect_node(doc.root_id());
        assert_eq!(root.text, "a\u{1F60A}b");
        let out = serialize(doc);
        assert!(out.contains("x\u{1F60A}y\u{FFFD}z\u{FFFD}"), "{out}");
        assert!(out.contains("<!--&#55357;-->"), "{out}");
        assert_eq!(
            serialize(&parse_bytes(out.as_bytes()).unwrap().document),
            out
        );
        assert!(matches!(
            repair_surrogate_refs("<map>&#128522;&amp;&#xyz;</map>"),
            Cow::Borrowed(_)
        ));
    }

    /// Found by fuzzing: the reader accepted `D"` as an attribute name and the
    /// writer then produced a file it could not read back.
    #[test]
    fn invalid_names_are_rejected() {
        for xml in [
            r#"<map><node D"="" ID="ID_1"/></map>"#,
            r#"<map><node ID="ID_1"><a<b/></node></map>"#,
            r#"<map><node 1x="y" ID="ID_1"/></map>"#,
        ] {
            assert!(
                matches!(parse_bytes(xml.as_bytes()), Err(LoadError::Xml { .. })),
                "{xml}"
            );
        }
        assert!(is_xml_name("xml:lang") && is_xml_name("_a-b.c") && is_xml_name("Grüße"));
        assert!(!is_xml_name("") && !is_xml_name("-a") && !is_xml_name("a b"));
    }

    #[test]
    fn utf8_input_is_borrowed_not_copied() {
        let (text, encoding) = decode_bytes(b"<map/>").unwrap();
        assert!(matches!(text, Cow::Borrowed(_)));
        assert_eq!(encoding, SourceEncoding::Utf8);
        let (text, _) = decode_bytes(b"\xEF\xBB\xBF<map/>").unwrap();
        assert!(matches!(text, Cow::Borrowed("<map/>")));
    }

    #[test]
    fn alpha_before_color_and_orphan_alpha() {
        let xml = r##"<map><node ALPHA="16" COLOR="#102030" BACKGROUND_ALPHA="7" ID="ID_1"><edge ALPHA="x" COLOR="#000000"/></node></map>"##;
        let res = parse_bytes(xml.as_bytes()).unwrap();
        let root = res.document.expect_node(res.document.root_id());
        assert_eq!(root.text_color, Some(Color::rgba(0x10, 0x20, 0x30, 16)));
        assert_eq!(root.background_color, None);
        assert!(
            root.unknown_attrs
                .contains(&("BACKGROUND_ALPHA".into(), "7".into()))
        );
        assert_eq!(root.edge_color, Some(Color::rgb(0, 0, 0)));
        assert_eq!(root.edge_unknown_attrs, vec![("ALPHA".into(), "x".into())]);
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
                .children()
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
            .doc()
            .iter()
            .find(|(_, n)| n.text == "Drop")
            .map(|(id, _)| id)
            .unwrap();
        editor.select_node(drop_id, 10);
        assert!(editor.delete_selected());
        let out = serialize(editor.doc());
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
