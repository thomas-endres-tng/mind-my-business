//! Property-based tests for layout invariants.

use mindmap_layout::{FixedMeasurer, H_GAP, LayoutResult, Rect, V_GAP, compute_layout};
use mindmap_model::{Document, NodeId, Side};
use proptest::prelude::*;

#[derive(Debug, Clone)]
struct Spec {
    text: String,
    side: Side,
    folded: bool,
    children: Vec<Spec>,
}

fn spec(depth: u32) -> impl Strategy<Value = Spec> {
    let text = prop_oneof![
        Just(String::new()),
        "[A-Za-z0-9 ]{1,18}",
        Just("a very long piece of text that should wrap onto several lines when laid out".into()),
    ];
    let side = prop_oneof![Just(Side::Inherit), Just(Side::Left), Just(Side::Right)];
    let children = if depth == 0 {
        prop::collection::vec(Just(()), 0)
            .prop_map(|_| Vec::new())
            .boxed()
    } else {
        prop::collection::vec(spec(depth - 1), 0..3).boxed()
    };
    (text, side, any::<bool>(), children).prop_map(|(text, side, folded, children)| Spec {
        text,
        side,
        folded,
        children,
    })
}

fn build(doc: &mut Document, parent: NodeId, s: &Spec) {
    for child in &s.children {
        let id = doc.insert_new_node(parent, None, child.text.clone(), 0);
        let n = doc.expect_node_mut(id);
        n.side = child.side;
        n.folded = child.folded;
        build(doc, id, child);
    }
}

fn layout(doc: &Document) -> LayoutResult {
    let mut m = FixedMeasurer::default();
    compute_layout(doc, &mut m)
}

fn subtree_union(doc: &Document, layout: &LayoutResult, id: NodeId) -> Option<Rect> {
    let mut union: Option<Rect> = None;
    for n in doc.subtree_ids(id) {
        if layout.visible.contains(&n)
            && let Some(r) = layout.rect(n)
        {
            union = Some(match union {
                Some(u) => u.union(&r),
                None => r,
            });
        }
    }
    union
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(case_count(48)))]

    #[test]
    fn layout_has_no_overlaps_and_exact_gaps(s in spec(3)) {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        build(&mut doc, root, &s);
        let lay = layout(&doc);

        // No two visible node rectangles overlap.
        let rects: Vec<Rect> = lay.visible.iter().filter_map(|id| lay.rect(*id)).collect();
        prop_assert_eq!(rects.len(), lay.visible.len());
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                prop_assert!(!rects[i].intersects(&rects[j]), "overlap: {} vs {}", rects[i], rects[j]);
            }
        }

        // Every visible child has the exact horizontal gap and lies on its resolved side.
        for &id in &lay.visible {
            let Some(parent) = doc.parent(id) else { continue; };
            let pr = lay.rect(parent).unwrap();
            let cr = lay.rect(id).unwrap();
            match lay.resolved_side(id).unwrap() {
                Side::Left => {
                    prop_assert!((pr.left() - cr.right() - H_GAP).abs() < 0.01);
                }
                Side::Right => {
                    prop_assert!((cr.left() - pr.right() - H_GAP).abs() < 0.01);
                }
                Side::Inherit => prop_assert!(false, "resolved side must not be Inherit"),
            }
        }

        // Hidden subtrees are excluded.
        for &id in &lay.visible {
            if doc.expect_node(id).folded {
                for child in doc.children(id) {
                    prop_assert!(!lay.visible.contains(child));
                    prop_assert!(lay.rect(*child).is_none());
                }
            }
        }

        // Deterministic.
        let lay2 = layout(&doc);
        prop_assert_eq!(&lay.rects, &lay2.rects);
        prop_assert_eq!(lay.bounds, lay2.bounds);

        // Bounds contain every visible node.
        for r in &rects {
            prop_assert!(r.left() >= lay.bounds.left() - 0.01);
            prop_assert!(r.top() >= lay.bounds.top() - 0.01);
            prop_assert!(r.right() <= lay.bounds.right() + 0.01);
            prop_assert!(r.bottom() <= lay.bounds.bottom() + 0.01);
        }

        // Sibling subtree blocks on the same side are separated by at least V_GAP.
        for &parent in &lay.visible {
            let mut sides: [Vec<NodeId>; 2] = [Vec::new(), Vec::new()];
            for child in doc.children(parent) {
                if !lay.visible.contains(child) { continue; }
                match lay.resolved_side(*child).unwrap() {
                    Side::Left => sides[0].push(*child),
                    _ => sides[1].push(*child),
                }
            }
            for group in sides {
                let unions: Vec<Rect> = group
                    .iter()
                    .filter_map(|id| subtree_union(&doc, &lay, *id))
                    .collect();
                for pair in unions.windows(2) {
                    prop_assert!(pair[1].top() >= pair[0].bottom() + V_GAP - 0.01,
                        "sibling gap violated: {} then {}", pair[0], pair[1]);
                }
            }
        }
    }

    #[test]
    fn layout_handles_folding_unfolding_roundtrip(s in spec(3)) {
        let mut doc = Document::new(0);
        let root = doc.root_id();
        build(&mut doc, root, &s);
        let before = layout(&doc);
        let ids: Vec<NodeId> = doc.iter().filter(|(id, n)| *id != root && !n.children().is_empty()).map(|(id, _)| id).collect();
        let original: Vec<(NodeId, bool)> = ids
            .iter()
            .map(|id| (*id, doc.expect_node(*id).folded))
            .collect();
        for id in &ids {
            doc.expect_node_mut(*id).folded = true;
        }
        let folded = layout(&doc);
        // Folded layout can only shrink or keep bounds.
        prop_assert!(folded.visible.len() <= before.visible.len());
        for (id, was_folded) in &original {
            doc.expect_node_mut(*id).folded = *was_folded;
        }
        let after = layout(&doc);
        prop_assert_eq!(before.rects, after.rects);
    }
}

/// Number of cases per property; `PROPTEST_CASES` overrides the default for deeper runs.
fn case_count(default: u32) -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}
