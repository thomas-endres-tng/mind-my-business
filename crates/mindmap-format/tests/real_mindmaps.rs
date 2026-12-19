//! Validation against the real `.mm` files shipped in the reference repository.
//! These files are only read for verification; nothing is copied into the project.

use std::fs;
use std::path::{Path, PathBuf};

use mindmap_format::{parse_bytes, serialize};
use mindmap_model::{Document, NodeId, RawNode};

fn reference_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("reference")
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

fn assert_same_core(a: &Document, b: &Document, path: &str) {
    assert_eq!(a.node_count(), b.node_count(), "{path}: node count changed");
    assert_eq!(
        a.map_meta.version, b.map_meta.version,
        "{path}: version changed"
    );
    assert_eq!(
        a.map_meta.unknown_attrs, b.map_meta.unknown_attrs,
        "{path}: map unknown attrs changed"
    );
    assert_eq!(
        a.map_meta.before_root, b.map_meta.before_root,
        "{path}: map before_root changed"
    );
    assert_eq!(
        a.map_meta.after_root, b.map_meta.after_root,
        "{path}: map after_root changed"
    );
    let mut pairs: Vec<(NodeId, NodeId)> = vec![(a.root_id(), b.root_id())];
    while let Some((na, nb)) = pairs.pop() {
        let x = a.expect_node(na);
        let y = b.expect_node(nb);
        assert_eq!(x.xml_id, y.xml_id, "{path}: id changed");
        assert_eq!(x.text, y.text, "{path}: text changed for {}", x.xml_id);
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
            norm_attrs(&x.unknown_attrs),
            norm_attrs(&y.unknown_attrs),
            "{path}: unknown attrs changed for {} ({:?} vs {:?})",
            x.text,
            x.unknown_attrs,
            y.unknown_attrs
        );
        assert_eq!(
            norm_attrs(&x.edge_unknown_attrs),
            norm_attrs(&y.edge_unknown_attrs),
            "{path}: edge attrs changed"
        );
        let mut ux: Vec<String> = x.unknown_children.iter().map(raw_to_string).collect();
        let mut uy: Vec<String> = y.unknown_children.iter().map(raw_to_string).collect();
        ux.sort();
        uy.sort();
        assert_eq!(
            ux, uy,
            "{path}: unknown children changed for node `{}`",
            x.text
        );
        assert_eq!(
            x.children.len(),
            y.children.len(),
            "{path}: child count changed"
        );
        for (ca, cb) in x.children.iter().zip(y.children.iter()) {
            pairs.push((*ca, *cb));
        }
    }
}

fn norm_attrs(v: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = v.to_vec();
    out.sort();
    out
}

fn raw_to_string(raw: &RawNode) -> String {
    match raw {
        RawNode::Element(el) => {
            let mut s = format!("<{}", el.name);
            let mut attrs: Vec<_> = el.attrs.clone();
            attrs.sort();
            for (k, v) in attrs {
                s.push_str(&format!(" {k}={v:?}"));
            }
            s.push('>');
            for child in &el.children {
                s.push_str(&raw_to_string(child));
            }
            s.push_str(&format!("</{}>", el.name));
            s
        }
        RawNode::Text(t) => format!("T:{t:?}"),
        RawNode::Comment(c) => format!("C:{c:?}"),
        RawNode::CData(c) => format!("D:{c:?}"),
    }
}

#[test]
fn all_reference_maps_parse_and_roundtrip() {
    let root = reference_root();
    if !root.exists() {
        eprintln!("reference directory not present; skipping validation against real maps");
        return;
    }
    let mut files = Vec::new();
    collect_mm_files(&root, &mut files);
    files.sort();
    assert!(
        files.len() >= 30,
        "expected to find reference .mm files under {}",
        root.display()
    );

    let mut failures = Vec::new();
    for path in &files {
        let bytes = fs::read(path).unwrap();
        let res = match parse_bytes(&bytes) {
            Ok(r) => r,
            Err(e) => {
                failures.push(format!("{}: parse error: {e}", path.display()));
                continue;
            }
        };
        let doc = res.document;
        if let Err(e) = doc.validate() {
            failures.push(format!("{}: validation failed: {e}", path.display()));
            continue;
        }
        let out1 = serialize(&doc);
        let res2 = match parse_bytes(out1.as_bytes()) {
            Ok(r) => r,
            Err(e) => {
                failures.push(format!(
                    "{}: reparse of our output failed: {e}\n--- output head ---\n{}",
                    path.display(),
                    out1.chars().take(800).collect::<String>()
                ));
                continue;
            }
        };
        let out2 = serialize(&res2.document);
        if out1 != out2 {
            failures.push(format!("{}: save output not idempotent", path.display()));
        }
        let rel = path.strip_prefix(&root).unwrap_or(path);
        assert_same_core(&doc, &res2.document, &rel.display().to_string());
    }
    assert!(
        failures.is_empty(),
        "failures on real mind maps:\n{}",
        failures.join("\n")
    );
}

#[test]
fn editing_a_real_map_preserves_unsupported_content() {
    let root = reference_root();
    if !root.exists() {
        return;
    }
    let sample = root.join("doc").join("functions.mm");
    if !sample.exists() {
        return;
    }
    let bytes = fs::read(&sample).unwrap();
    let mut doc = parse_bytes(&bytes).unwrap().document;
    let original_count = doc.node_count();
    assert!(original_count > 5);
    // Count unsupported raw children before editing.
    let raw_before: usize = doc.iter().map(|(_, n)| n.unknown_children.len()).sum();
    assert!(
        raw_before > 0,
        "real reference doc should have unsupported content"
    );

    // Edit the root text and add a child via editor.
    let mut editor = mindmap_editor::Editor::from_document(doc.clone(), false);
    editor.set_text_color(Some(mindmap_model::Color::rgb(0x11, 0x22, 0x33)), 1);
    let child = editor.add_child(2).unwrap();
    editor.set_edit_text("Added by mind-my-business");
    editor.commit_edit(3);
    doc = editor.doc;
    assert_eq!(doc.node_count(), original_count + 1);
    let out = serialize(&doc);
    let reloaded = parse_bytes(out.as_bytes()).unwrap().document;
    let raw_after: usize = reloaded.iter().map(|(_, n)| n.unknown_children.len()).sum();
    assert!(
        raw_after >= raw_before,
        "unsupported content must be preserved after edit (before={raw_before}, after={raw_after})"
    );
    assert!(
        reloaded
            .iter()
            .any(|(id, n)| id == child && n.text == "Added by mind-my-business")
    );
    // Save idempotence after edit.
    let out2 = serialize(&reloaded);
    assert_eq!(out, out2);
}
