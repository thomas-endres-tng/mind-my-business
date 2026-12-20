//! Validation against realistic mind maps.
//!
//! The committed fixtures in `fixtures/maps/` are hand-written for this project
//! and cover the constructs found in real-world `.mm` maps, from older to
//! current format versions.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use mindmap_format::{LoadResult, parse_bytes, serialize};
use mindmap_model::{Color, Document, NodeId, RawNode, Side, TextSource};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn fixture_dir() -> PathBuf {
    workspace_root().join("fixtures").join("maps")
}

fn load_fixture(name: &str) -> LoadResult {
    let bytes = fs::read(fixture_dir().join(name)).unwrap();
    parse_bytes(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn collect_mm_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some(".git") {
                continue;
            }
            collect_mm_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("mm") {
            out.push(path);
        }
    }
}

fn find(doc: &Document, text: &str) -> NodeId {
    doc.iter()
        .find(|(_, n)| n.text == text)
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("node `{text}` not found"))
}

/// Counts preserved raw elements by name (recursively), across nodes and the map.
fn raw_element_counts(doc: &Document) -> BTreeMap<String, usize> {
    fn walk(raw: &RawNode, counts: &mut BTreeMap<String, usize>) {
        if let RawNode::Element(el) = raw {
            *counts.entry(el.name.clone()).or_default() += 1;
            for child in &el.children {
                walk(child, counts);
            }
        }
    }
    let mut counts = BTreeMap::new();
    let meta = doc.map_meta();
    for raw in meta.before_root.iter().chain(&meta.after_root) {
        walk(raw, &mut counts);
    }
    for (_, node) in doc.iter() {
        for raw in &node.unknown_children {
            walk(raw, &mut counts);
        }
    }
    counts
}

fn assert_same_core(a: &Document, b: &Document, path: &str) {
    assert_eq!(a.node_count(), b.node_count(), "{path}: node count changed");
    assert_eq!(
        a.map_meta().version,
        b.map_meta().version,
        "{path}: version changed"
    );
    assert_eq!(
        a.map_meta().unknown_attrs,
        b.map_meta().unknown_attrs,
        "{path}: map unknown attrs changed"
    );
    assert_eq!(
        a.map_meta().before_root,
        b.map_meta().before_root,
        "{path}: map before_root changed"
    );
    assert_eq!(
        a.map_meta().after_root,
        b.map_meta().after_root,
        "{path}: map after_root changed"
    );
    let mut pairs: Vec<(NodeId, NodeId)> = vec![(a.root_id(), b.root_id())];
    while let Some((na, nb)) = pairs.pop() {
        let x = a.expect_node(na);
        let y = b.expect_node(nb);
        assert_eq!(x.xml_id(), y.xml_id(), "{path}: id changed");
        assert_eq!(x.text, y.text, "{path}: text changed for {}", x.xml_id());
        assert_eq!(x.text_source, y.text_source, "{path}: text source changed");
        assert_eq!(x.created_ms, y.created_ms, "{path}: created changed");
        assert_eq!(x.modified_ms, y.modified_ms, "{path}: modified changed");
        assert_eq!(x.folded, y.folded, "{path}: folded changed for {}", x.text);
        assert_eq!(x.side, y.side, "{path}: side changed for {}", x.text);
        assert_eq!(x.text_color, y.text_color, "{path}: text color changed");
        assert_eq!(
            x.background_color, y.background_color,
            "{path}: background changed"
        );
        assert_eq!(x.edge_color, y.edge_color, "{path}: edge color changed");
        assert_eq!(
            sorted(&x.unknown_attrs),
            sorted(&y.unknown_attrs),
            "{path}: unknown attrs changed for {}",
            x.text
        );
        assert_eq!(
            sorted(&x.edge_unknown_attrs),
            sorted(&y.edge_unknown_attrs),
            "{path}: edge attrs changed"
        );
        assert_eq!(
            x.unknown_children, y.unknown_children,
            "{path}: unknown children changed for node `{}`",
            x.text
        );
        assert_eq!(
            x.children().len(),
            y.children().len(),
            "{path}: child count changed"
        );
        pairs.extend(
            x.children()
                .iter()
                .copied()
                .zip(y.children().iter().copied()),
        );
    }
}

fn sorted(v: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = v.to_vec();
    out.sort();
    out
}

/// Parses, validates, saves, reparses and checks idempotence and preservation.
fn check_roundtrip(bytes: &[u8], label: &str) -> Result<(), String> {
    let doc = parse_bytes(bytes)
        .map_err(|e| format!("{label}: parse error: {e}"))?
        .document;
    doc.validate()
        .map_err(|e| format!("{label}: validation failed: {e}"))?;
    let out1 = serialize(&doc);
    let doc2 = parse_bytes(out1.as_bytes())
        .map_err(|e| format!("{label}: reparse of our output failed: {e}"))?
        .document;
    let out2 = serialize(&doc2);
    if out1 != out2 {
        return Err(format!("{label}: save output not idempotent"));
    }
    if raw_element_counts(&doc) != raw_element_counts(&doc2) {
        return Err(format!("{label}: preserved elements changed"));
    }
    assert_same_core(&doc, &doc2, label);
    Ok(())
}

fn to_utf16(text: &str, little_endian: bool) -> Vec<u8> {
    let mut out = if little_endian {
        vec![0xFF, 0xFE]
    } else {
        vec![0xFE, 0xFF]
    };
    for unit in text.encode_utf16() {
        out.extend(if little_endian {
            unit.to_le_bytes()
        } else {
            unit.to_be_bytes()
        });
    }
    out
}

#[test]
fn all_fixture_maps_roundtrip_in_every_supported_encoding() {
    let mut files = Vec::new();
    collect_mm_files(&fixture_dir(), &mut files);
    files.sort();
    assert_eq!(files.len(), 3, "fixture maps missing: {files:?}");
    let mut failures = Vec::new();
    for path in &files {
        let label = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = fs::read(path).unwrap();
        failures.extend(check_roundtrip(&bytes, &label).err());

        let text = String::from_utf8(
            bytes
                .strip_prefix(b"\xEF\xBB\xBF")
                .unwrap_or(&bytes)
                .to_vec(),
        )
        .unwrap()
        .replace(r#"encoding="UTF-8""#, r#"encoding="UTF-16""#);
        for little in [true, false] {
            let utf16 = to_utf16(&text, little);
            failures
                .extend(check_roundtrip(&utf16, &format!("{label} (UTF-16, LE={little})")).err());
            let original = parse_bytes(&bytes).unwrap().document;
            let converted = parse_bytes(&utf16).unwrap().document;
            assert_eq!(
                serialize(&original),
                serialize(&converted),
                "{label}: UTF-16 content differs"
            );
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn modern_fixture_core_properties_are_read() {
    let res = load_fixture("features.mm");
    assert!(res.warnings.is_empty(), "{:?}", res.warnings);
    let doc = &res.document;
    assert_eq!(
        doc.map_meta().version.as_deref(),
        Some("mind-my-business 0.1.0")
    );

    let root = doc.expect_node(doc.root_id());
    assert_eq!(root.text, "New Mindmap");
    assert_eq!(
        root.text_source,
        TextSource::Localized {
            key: "new_mindmap".into()
        }
    );

    let budget = doc.expect_node(find(doc, "Budget"));
    assert_eq!(budget.side, Side::Right);
    assert_eq!(budget.text_color, Some(Color::rgb(0x00, 0x33, 0xff)));
    assert_eq!(
        budget.background_color,
        Some(Color::rgba(0xe0, 0xf0, 0xff, 128))
    );
    assert_eq!(budget.edge_color, Some(Color::rgb(0xff, 0, 0)));
    assert_eq!(
        sorted(&budget.edge_unknown_attrs),
        vec![
            ("DASH".to_string(), "dotted".to_string()),
            ("STYLE".to_string(), "bezier".to_string()),
            ("WIDTH".to_string(), "3".to_string()),
        ]
    );

    assert!(
        doc.iter()
            .any(|(_, n)| n.text == "Hardware\nsecond line\ttabbed")
    );
    assert!(doc.expect_node(find(doc, "Licenses")).folded);
    // FOLDED is read case-insensitively.
    assert!(
        !doc.expect_node(find(doc, "Grüße, 日本語, emoji 😀 and & < >"))
            .folded
    );

    let milestones = doc.expect_node(find(doc, "Milestones"));
    assert_eq!(milestones.side, Side::Left);
    assert_eq!(milestones.edge_color, Some(Color::rgba(0, 0, 0xff, 200)));
    assert_eq!(
        doc.expect_node(find(doc, "Beta")).text_color,
        Some(Color::rgba(0, 0xaa, 0, 128))
    );

    let counts = raw_element_counts(doc);
    for (name, expected) in [
        ("pins", 1),
        ("theme", 1),
        ("note", 2),
        ("description", 2),
        ("rich-text", 1),
        ("sticker", 3),
        ("backdrop", 2),
        ("connector", 2),
        ("field", 3),
        ("rule", 1),
        ("style", 8),
    ] {
        assert_eq!(
            counts.get(name),
            Some(&expected),
            "count of <{name}>: {counts:?}"
        );
    }
    let retro = doc.expect_node(find(doc, "Retro"));
    assert!(
        retro
            .unknown_children
            .contains(&RawNode::CData("raw character data kept verbatim".into()))
    );
}

#[test]
fn legacy_fixture_positions_and_id_repair() {
    let res = load_fixture("legacy.mm");
    let doc = &res.document;
    assert_eq!(doc.expect_node(find(doc, "Vegetables")).side, Side::Right);
    assert_eq!(doc.expect_node(find(doc, "Flowers")).side, Side::Left);
    assert_eq!(
        doc.expect_node(find(doc, "Flowers")).text_color,
        Some(Color::rgb(0x99, 0, 0))
    );
    assert_eq!(res.warnings.len(), 2, "{:?}", res.warnings);
    assert!(
        res.warnings
            .iter()
            .any(|w| w.contains("duplicate node ID `ID_19`"))
    );
    assert!(res.warnings.iter().any(|w| w.contains("without ID")));
    assert_eq!(doc.expect_node(find(doc, "Rake")).xml_id(), "ID_19");
    for text in [
        "Duplicate ID repaired on load",
        "Missing ID repaired on load",
    ] {
        let id = doc.expect_node(find(doc, text)).xml_id().to_string();
        assert!(id.starts_with("ID_") && id != "ID_19", "{text}: {id}");
    }
    let out = serialize(doc);
    assert!(out.contains(r#"TEXT="Vegetables" ID="ID_11" CREATED="1200000001000" MODIFIED="1200000001000" FOLDED="true" POSITION="bottom_or_right""#), "{out}");
    assert!(out.contains(r#"<connector target="ID_11""#));
}

#[test]
fn crlf_bom_fixture_keeps_invalid_values_verbatim() {
    let res = load_fixture("legacy-crlf-bom.mm");
    let doc = &res.document;
    let node = doc.expect_node(find(doc, "Invalid values are kept"));
    assert_eq!(node.side, Side::Inherit);
    assert_eq!(node.created_ms, None);
    assert_eq!(node.text_color, None);
    assert!(!node.folded);
    assert_eq!(res.warnings.len(), 4, "{:?}", res.warnings);
    let out = serialize(doc);
    for kept in [
        r#"POSITION="sideways""#,
        r#"CREATED="yesterday""#,
        r#"COLOR="red""#,
        r#"FOLDED="sometimes""#,
    ] {
        assert!(out.contains(kept), "{kept} missing from output");
    }
    assert!(!out.contains('\r'), "output uses LF line endings");
    assert!(!out.starts_with('\u{FEFF}'), "output has no BOM");
    assert!(doc.expect_node(find(doc, "Non-fiction")).folded);
}

#[test]
fn editing_a_fixture_map_preserves_unsupported_content() {
    let res = load_fixture("features.mm");
    let original_count = res.document.node_count();
    let counts_before = raw_element_counts(&res.document);

    let mut editor = mindmap_editor::Editor::from_document(res.document, false);
    let budget = find(editor.doc(), "Budget");
    editor.select_node(budget, 1);
    editor.set_text_color(Some(Color::rgb(0x11, 0x22, 0x33)), 1);
    editor.add_child(2).unwrap();
    editor.set_edit_text("Added by mind-my-business");
    editor.commit_edit(3);
    let doc = editor.into_document(4);
    assert_eq!(doc.node_count(), original_count + 1);

    let out = serialize(&doc);
    let reloaded = parse_bytes(out.as_bytes()).unwrap().document;
    assert_eq!(raw_element_counts(&reloaded), counts_before);
    let budget = reloaded.expect_node(find(&reloaded, "Budget"));
    assert_eq!(budget.text_color, Some(Color::rgb(0x11, 0x22, 0x33)));
    assert_eq!(
        budget.background_color,
        Some(Color::rgba(0xe0, 0xf0, 0xff, 128))
    );
    let added = reloaded.expect_node(find(&reloaded, "Added by mind-my-business"));
    assert_eq!(
        reloaded.parent(find(&reloaded, "Added by mind-my-business")),
        Some(find(&reloaded, "Budget"))
    );
    assert!(added.xml_id().starts_with("ID_"));
    assert_eq!(serialize(&reloaded), out);
}
