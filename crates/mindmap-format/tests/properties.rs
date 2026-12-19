//! Property-based tests for the `.mm` parser/writer.

use mindmap_format::{parse_bytes, serialize};
use mindmap_model::{Color, Document, NodeId, RawElement, RawNode, Side, TextSource};
use proptest::prelude::*;

#[derive(Debug, Clone)]
struct NodeSpec {
    text: String,
    side: Side,
    folded: bool,
    text_color: Option<Color>,
    bg_color: Option<Color>,
    edge_color: Option<Color>,
    children: Vec<NodeSpec>,
}

fn color_strategy() -> impl Strategy<Value = Option<Color>> {
    prop_oneof![
        Just(None),
        (any::<u8>(), any::<u8>(), any::<u8>(), any::<u8>())
            .prop_map(|(r, g, b, a)| Some(Color::rgba(r, g, b, a)))
    ]
}

fn node_strategy(depth: u32) -> impl Strategy<Value = NodeSpec> {
    let text = prop_oneof![
        Just(String::new()),
        "[A-Za-z0-9 ]{0,20}",
        Just("line1\nline2\tindented".to_string()),
        Just("A & B < C > D \"quoted\" 'single'".to_string()),
        Just("Grüße 日本語 😀".to_string()),
    ];
    let side = prop_oneof![Just(Side::Inherit), Just(Side::Left), Just(Side::Right)];
    let children = if depth == 0 {
        prop::collection::vec(Just(()), 0)
            .prop_map(|_| Vec::<NodeSpec>::new())
            .boxed()
    } else {
        prop::collection::vec(node_strategy(depth - 1), 0..3).boxed()
    };
    (
        text,
        side,
        any::<bool>(),
        color_strategy(),
        color_strategy(),
        color_strategy(),
        children,
    )
        .prop_map(|(text, side, folded, tc, bg, ec, children)| NodeSpec {
            text,
            side,
            folded,
            text_color: tc,
            bg_color: bg,
            edge_color: ec,
            children,
        })
}

fn build_node(doc: &mut Document, parent: NodeId, spec: &NodeSpec) -> NodeId {
    let id = doc.insert_new_node(parent, None, spec.text.clone(), 1_700_000_000_000);
    let n = doc.expect_node_mut(id);
    n.side = spec.side;
    n.folded = spec.folded;
    n.text_color = spec.text_color;
    n.background_color = spec.bg_color;
    n.edge_color = spec.edge_color;
    // Add some preserved content.
    if spec.text.len().is_multiple_of(3) {
        n.unknown_attrs
            .push(("shape".to_string(), "pill".to_string()));
    }
    if spec.text.len().is_multiple_of(2) {
        let mut raw = RawElement::new("note");
        raw.attrs.push(("kind".to_string(), "note".to_string()));
        raw.children
            .push(RawNode::Text("note & text <ok>".to_string()));
        n.unknown_children.push(RawNode::Element(raw));
    }
    for child in &spec.children {
        build_node(doc, id, child);
    }
    id
}

fn assert_docs_equivalent(a: &Document, b: &Document) {
    assert_eq!(a.node_count(), b.node_count());
    assert_eq!(a.map_meta(), b.map_meta());
    let mut stack = vec![(a.root_id(), b.root_id())];
    while let Some((na, nb)) = stack.pop() {
        let x = a.expect_node(na);
        let y = b.expect_node(nb);
        assert_eq!(x.xml_id(), y.xml_id());
        assert_eq!(x.text, y.text);
        assert_eq!(x.text_source, y.text_source);
        assert_eq!(x.created_ms, y.created_ms);
        assert_eq!(x.modified_ms, y.modified_ms);
        assert_eq!(x.folded, y.folded);
        assert_eq!(x.side, y.side);
        assert_eq!(x.text_color, y.text_color);
        assert_eq!(x.background_color, y.background_color);
        assert_eq!(x.edge_color, y.edge_color);
        assert_eq!(x.unknown_attrs, y.unknown_attrs);
        assert_eq!(x.unknown_children, y.unknown_children);
        assert_eq!(x.edge_unknown_attrs, y.edge_unknown_attrs);
        assert_eq!(x.children().len(), y.children().len());
        for (ca, cb) in x.children().iter().zip(y.children().iter()) {
            stack.push((*ca, *cb));
        }
    }
}

const SEED_MAP: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<map version="mind-my-business 0.1.0" custom="1">
  <!-- seed -->
  <node TEXT="Root &amp; &#x263A;" ID="ID_1" FOLDED="false" COLOR="#112233" ALPHA="200">
    <theme name="default"><settings auto-fit="false"/></theme>
    <note format="html"><html><body><p>note</p></body></html></note>
    <node TEXT="Left" ID="ID_2" POSITION="left" FOLDED="true">
      <edge COLOR="#ff0000" WIDTH="2"/>
      <node TEXT="Deep" ID="ID_3"><![CDATA[raw]]></node>
    </node>
    <node LOCALIZED_TEXT="new_mindmap" ID="ID_4" POSITION="bottom_or_right"/>
  </node>
</map>
"##;

const SYNTAX_FRAGMENTS: &[&str] = &[
    "<",
    ">",
    "/>",
    "</node>",
    "<node>",
    "<node ID=\"ID_1\">",
    "&",
    "&amp;",
    "&#0;",
    "&#xD800;",
    "\"",
    "'",
    "<!--",
    "-->",
    "<![CDATA[",
    "]]>",
    "<!DOCTYPE x>",
    "<?pi?>",
    "=",
    " ID=\"\"",
    "\u{0}",
    "\u{FFFF}",
    "\u{1F600}",
    "\r\n",
    " FOLDED=\"maybe\"",
    " COLOR=\"#zz\"",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(case_count(64)))]

    #[test]
    fn arbitrary_documents_roundtrip(spec in node_strategy(3)) {
        let mut doc = Document::new(1_700_000_000_000);
        let root = doc.root_id();
        build_node(&mut doc, root, &spec);
        let out1 = serialize(&doc);
        let res = parse_bytes(out1.as_bytes()).expect("serialized document must parse");
        assert_docs_equivalent(&doc, &res.document);
        let out2 = serialize(&res.document);
        prop_assert_eq!(out1, out2);
    }

    #[test]
    fn arbitrary_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..400)) {
        let _ = parse_bytes(&bytes);
    }

    /// Mutates a valid map (byte flips, insertions, truncation, splices of XML
    /// syntax) so the parser is exercised past the first byte. Any input must
    /// either fail cleanly or produce a valid document that re-serializes.
    #[test]
    fn mutated_maps_never_panic_and_stay_valid(
        edits in prop::collection::vec(
            (any::<prop::sample::Index>(), 0u8..4, prop::sample::select(SYNTAX_FRAGMENTS)),
            1..8,
        ),
        flip in any::<u8>(),
    ) {
        let mut bytes = SEED_MAP.as_bytes().to_vec();
        for (index, kind, fragment) in edits {
            let at = index.index(bytes.len() + 1);
            match kind {
                0 => bytes.splice(at..at, fragment.bytes()).for_each(drop),
                1 if at < bytes.len() => bytes[at] ^= flip | 1,
                2 if at < bytes.len() => { bytes.remove(at); }
                _ => bytes.truncate(at.max(1)),
            }
        }
        if let Ok(result) = parse_bytes(&bytes) {
            prop_assert!(result.document.validate().is_ok());
            let out = serialize(&result.document);
            let again = parse_bytes(out.as_bytes()).expect("re-serialized document must parse");
            prop_assert_eq!(serialize(&again.document), out);
        }
    }

    #[test]
    fn localized_and_unknown_map_attrs_roundtrip(key in "[a-z_]{1,20}") {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        doc.expect_node_mut(root).text = key.clone();
        doc.expect_node_mut(root).text_source = TextSource::Localized { key: key.clone() };
        doc.map_meta_mut().unknown_attrs.push(("CUSTOM".into(), "Value".into()));
        doc.map_meta_mut().before_root.push(RawNode::Comment("hello".into()));
        let out = serialize(&doc);
        let res = parse_bytes(out.as_bytes()).unwrap();
        assert_eq!(res.document.expect_node(res.document.root_id()).text_source, TextSource::Localized { key });
        assert_eq!(res.document.map_meta().unknown_attrs, vec![("CUSTOM".into(), "Value".into())]);
    }
}

/// Number of cases per property; `PROPTEST_CASES` overrides the default for deeper runs.
fn case_count(default: u32) -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}
