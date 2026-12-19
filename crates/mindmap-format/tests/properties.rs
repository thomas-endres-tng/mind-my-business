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
    assert_eq!(a.map_meta, b.map_meta);
    let mut stack = vec![(a.root_id(), b.root_id())];
    while let Some((na, nb)) = stack.pop() {
        let x = a.expect_node(na);
        let y = b.expect_node(nb);
        assert_eq!(x.xml_id, y.xml_id);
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
        assert_eq!(x.children.len(), y.children.len());
        for (ca, cb) in x.children.iter().zip(y.children.iter()) {
            stack.push((*ca, *cb));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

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

    #[test]
    fn localized_and_unknown_map_attrs_roundtrip(key in "[a-z_]{1,20}") {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        doc.expect_node_mut(root).text = key.clone();
        doc.expect_node_mut(root).text_source = TextSource::Localized { key: key.clone() };
        doc.map_meta.unknown_attrs.push(("CUSTOM".into(), "Value".into()));
        doc.map_meta.before_root.push(RawNode::Comment("hello".into()));
        let out = serialize(&doc);
        let res = parse_bytes(out.as_bytes()).unwrap();
        assert_eq!(res.document.expect_node(res.document.root_id()).text_source, TextSource::Localized { key });
        assert_eq!(res.document.map_meta.unknown_attrs, vec![("CUSTOM".into(), "Value".into())]);
    }
}
