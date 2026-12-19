//! Synthetic performance benchmark with enforced budgets.
//!
//! Run with: `cargo run --release -p mindmap-app --example benchmark`
//!
//! Exits with status 1 when a measurement exceeds its budget. Budgets are the
//! product targets for a 10,000-node map; `MMB_BENCH_BUDGET_FACTOR` scales them
//! (e.g. `2` on a slow machine). Debug builds report but never fail.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use mindmap_editor::Editor;
use mindmap_format::{parse_bytes, serialize};
use mindmap_layout::{FixedMeasurer, compute_layout};
use mindmap_model::{Color, Document};

const TARGET_NODES: usize = 10_000;
const BRANCHES: usize = 100;
const LAYOUT_RUNS: u32 = 20;
const EDIT_RUNS: usize = 200;

/// Generates a map with roughly `target_nodes` nodes: branches of children with three leaves each.
fn generate_map(target_nodes: usize) -> Document {
    let mut doc = Document::new(0);
    let root = doc.root_id();
    let per_branch = target_nodes.saturating_sub(1 + BRANCHES) / (BRANCHES * 4);
    for b in 0..BRANCHES {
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

struct Budget {
    name: &'static str,
    measured: Duration,
    limit: Duration,
}

fn time<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let value = f();
    (value, start.elapsed())
}

fn main() -> ExitCode {
    let factor: f64 = std::env::var("MMB_BENCH_BUDGET_FACTOR")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|f: &f64| f.is_finite() && *f > 0.0)
        .unwrap_or(1.0);
    let ms = |limit: u64| Duration::from_secs_f64(limit as f64 / 1000.0 * factor);

    let doc = generate_map(TARGET_NODES);
    println!("nodes: {}", doc.node_count());

    let (xml, serialize_time) = time(|| serialize(&doc));
    println!("serialize: {serialize_time:.1?}, {} bytes", xml.len());

    let (parsed, parse_time) =
        time(|| parse_bytes(xml.as_bytes()).expect("generated map must parse"));
    let document = parsed.document;

    let mut measurer = FixedMeasurer::default();
    let (layout, first_layout_time) = time(|| compute_layout(&document, &mut measurer));
    println!(
        "layout: {first_layout_time:.1?} (visible {}, bounds {:.0}x{:.0})",
        layout.visible.len(),
        layout.bounds.width,
        layout.bounds.height
    );
    let (_, layout_runs_time) = time(|| {
        for _ in 0..LAYOUT_RUNS {
            std::hint::black_box(compute_layout(&document, &mut measurer));
        }
    });
    let layout_time = layout_runs_time / LAYOUT_RUNS;

    // Editing cost must not scale with document size: change, undo and redo touch one node.
    let mut editor = Editor::from_document(document, false);
    let targets: Vec<_> = editor
        .doc()
        .iter()
        .map(|(id, _)| id)
        .step_by(37)
        .take(EDIT_RUNS)
        .collect();
    let (_, edit_time) = time(|| {
        for (i, id) in targets.iter().enumerate() {
            editor.select_node(*id, 0);
            editor.set_text_color(Some(Color::rgb(i as u8, 0, 0)), i as i64);
        }
        while editor.undo() {}
        while editor.redo() {}
    });
    let per_edit = edit_time / (targets.len() as u32 * 3);

    let budgets = [
        Budget {
            name: "open (parse + validate + layout)",
            measured: parse_time + first_layout_time,
            limit: ms(1000),
        },
        Budget {
            name: "layout (average)",
            measured: layout_time,
            limit: ms(50),
        },
        Budget {
            name: "edit/undo/redo step (average)",
            measured: per_edit,
            limit: ms(1),
        },
    ];

    let mut failed = false;
    println!("\nbudget check (factor {factor}):");
    for budget in &budgets {
        let ok = budget.measured <= budget.limit;
        failed |= !ok;
        println!(
            "  {:<34} {:>10.2?}  limit {:>8.0?}  {}",
            budget.name,
            budget.measured,
            budget.limit,
            if ok { "ok" } else { "OVER BUDGET" }
        );
    }
    if cfg!(debug_assertions) {
        println!("debug build: budgets are informational; use --release to enforce them");
        return ExitCode::SUCCESS;
    }
    if failed {
        eprintln!("benchmark exceeded its budget");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
