//! Synthetic performance benchmark for large maps.
//!
//! Run with: `cargo run --release -p mindmap-app --example benchmark`

use std::time::Instant;

use mindmap_format::{parse_bytes, serialize};
use mindmap_layout::{FixedMeasurer, compute_layout};
use mindmap_model::Document;

fn generate_map(target_nodes: usize) -> Document {
    let mut doc = Document::new(0);
    let root = doc.root_id();
    let branches = 100usize;
    let per_branch = (target_nodes.saturating_sub(1)) / branches;
    for b in 0..branches {
        let branch = doc.insert_new_node(root, None, format!("Branch {b}"), 0);
        for c in 0..per_branch {
            let child = doc.insert_new_node(branch, None, format!("Node {b}.{c} some text"), 0);
            for d in 0..3 {
                let leaf = doc.insert_new_node(child, None, format!("Leaf {b}.{c}.{d}"), 0);
                if d == 2 && c % 5 == 0 {
                    doc.expect_node_mut(leaf).folded = true;
                }
            }
        }
    }
    doc
}

fn main() {
    let target = 10_000;
    let doc = generate_map(target);
    println!("nodes: {}", doc.node_count());

    let t0 = Instant::now();
    let xml = serialize(&doc);
    let serialize_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("serialize: {:.1} ms, {} bytes", serialize_ms, xml.len());

    let t1 = Instant::now();
    let parsed = parse_bytes(xml.as_bytes()).expect("generated map must parse");
    let parse_ms = t1.elapsed().as_secs_f64() * 1000.0;
    println!(
        "parse + validate: {:.1} ms (nodes {})",
        parse_ms,
        parsed.document.node_count()
    );

    let mut measurer = FixedMeasurer::default();
    let t2 = Instant::now();
    let layout = compute_layout(&parsed.document, &mut measurer);
    let layout_ms = t2.elapsed().as_secs_f64() * 1000.0;
    println!(
        "layout: {:.1} ms (visible {}, bounds {:.0}x{:.0})",
        layout_ms,
        layout.visible.len(),
        layout.bounds.width,
        layout.bounds.height
    );

    // Run layout repeatedly to get a stable average.
    let runs = 20;
    let t3 = Instant::now();
    for _ in 0..runs {
        let _ = compute_layout(&parsed.document, &mut measurer);
    }
    let avg_layout_ms = t3.elapsed().as_secs_f64() * 1000.0 / runs as f64;
    println!("layout average of {runs}: {:.1} ms", avg_layout_ms);

    println!("targets (release): parse+layout <= 1000 ms, layout <= 50 ms");
}
