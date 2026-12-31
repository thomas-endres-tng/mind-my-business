use super::*;
use mindmap_layout::{FixedMeasurer, Rect, compute_layout};

fn layout(editor: &Editor) -> LayoutResult {
    let mut m = FixedMeasurer::default();
    compute_layout(&editor.doc, &mut m)
}

#[test]
fn new_editor_is_clean_with_root_selected() {
    let e = Editor::new(5);
    assert_eq!(e.selection, e.doc.root_id());
    assert_eq!(e.doc.expect_node(e.selection).text, "New Mindmap");
    assert!(!e.dirty());
    assert!(!e.can_undo());
    assert!(!e.can_redo());
    assert_eq!(e.viewport.zoom, 1.0);
}

#[test]
fn create_child_edit_commit_is_single_undo_step_and_marks_dirty() {
    let mut e = Editor::new(1_000);
    let root = e.doc.root_id();
    let child = e.add_child(1_005).unwrap();
    assert_eq!(e.selection, child);
    assert!(e.edit.is_some());
    assert!(!e.dirty(), "open transaction not committed yet");
    assert!(e.set_edit_text("Hello"));
    assert_eq!(e.doc.expect_node(child).text, "Hello");
    assert!(e.commit_edit(1_010));
    assert!(e.edit.is_none());
    assert!(e.dirty());
    assert_eq!(e.undo_len(), 1);
    assert_eq!(e.doc.expect_node(child).modified_ms, Some(1_010));
    assert_eq!(e.doc.expect_node(child).created_ms, Some(1_005));
    assert!(e.undo());
    assert_eq!(e.doc.children(root), &[] as &[NodeId]);
    assert_eq!(e.selection, root);
    assert!(!e.dirty());
    assert!(e.redo());
    assert!(e.doc.contains(child));
    assert_eq!(e.doc.expect_node(child).text, "Hello");
    assert_eq!(e.selection, child);
}

#[test]
fn cancel_new_node_removes_it_without_history() {
    let mut e = Editor::new(1_000);
    let root = e.doc.root_id();
    let child = e.add_child(1_001).unwrap();
    e.set_edit_text("typed");
    assert!(e.cancel_edit());
    assert!(!e.doc.contains(child));
    assert_eq!(e.selection, root);
    assert!(!e.dirty());
    assert!(!e.can_undo());
}

#[test]
fn edit_existing_and_cancel_restore() {
    let mut e = Editor::new(1_000);
    assert!(e.begin_edit());
    e.set_edit_text("Changed");
    assert!(e.cancel_edit());
    assert_eq!(e.doc.expect_node(e.doc.root_id()).text, "New Mindmap");
    assert_eq!(e.doc.expect_node(e.doc.root_id()).modified_ms, Some(1_000));
    assert!(!e.dirty());
    assert!(e.begin_edit());
    e.set_edit_text("Changed");
    assert!(e.commit_edit(2_000));
    assert_eq!(e.doc.expect_node(e.doc.root_id()).text, "Changed");
    assert_eq!(e.doc.expect_node(e.doc.root_id()).modified_ms, Some(2_000));
    assert_eq!(e.undo_len(), 1);
    assert!(e.undo());
    assert_eq!(e.doc.expect_node(e.doc.root_id()).text, "New Mindmap");
    assert_eq!(e.doc.expect_node(e.doc.root_id()).modified_ms, Some(1_000));
}

#[test]
fn unchanged_edit_adds_no_history() {
    let mut e = Editor::new(1_000);
    assert!(e.begin_edit());
    e.set_edit_text("New Mindmap");
    assert!(!e.commit_edit(2_000));
    assert!(!e.dirty());
    assert_eq!(e.undo_len(), 0);
}

#[test]
fn add_child_on_folded_node_unfolds_in_same_undo_step() {
    let mut e = Editor::new(1_000);
    let child = e.add_child(1_001).unwrap();
    e.set_edit_text("A");
    e.commit_edit(1_001);
    e.select_node(child, 1_001);
    let grand = e.add_child(1_002).unwrap();
    e.set_edit_text("B");
    e.commit_edit(1_002);
    e.select_node(child, 1_002);
    assert!(e.toggle_fold_selected());
    assert!(e.doc.expect_node(child).folded);
    let new_child = e.add_child(1_003).unwrap();
    assert!(!e.doc.expect_node(child).folded);
    e.set_edit_text("C");
    e.commit_edit(1_003);
    assert!(e.doc.expect_node(child).children().contains(&new_child));
    assert!(e.doc.contains(grand));
    // Undo once removes the creation (but fold state restored by snapshot).
    assert!(e.undo());
    assert!(e.doc.expect_node(child).folded);
}

#[test]
fn add_sibling_after_and_before_order_and_sides() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let a = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    // Set explicit left side on A.
    e.doc.expect_node_mut(a).side = Side::Left;
    e.select_node(a, 0);
    let b = e.add_sibling_after(0).unwrap();
    e.set_edit_text("B");
    e.commit_edit(0);
    assert_eq!(e.doc.children(root), &[a, b]);
    assert_eq!(e.doc.expect_node(b).side, Side::Left);
    e.select_node(a, 0);
    let c = e.add_sibling_before(0).unwrap();
    e.set_edit_text("C");
    e.commit_edit(0);
    assert_eq!(e.doc.children(root), &[c, a, b]);
    assert_eq!(e.doc.expect_node(c).side, Side::Left);
    assert_eq!(e.doc.expect_node(a).side, Side::Left);
    assert_eq!(e.doc.expect_node(b).side, Side::Left);
    e.select_node(root, 0);
    let d = e.add_sibling_after(0).unwrap();
    e.set_edit_text("D");
    e.commit_edit(0);
    assert_eq!(e.doc.children(root), &[c, a, b, d]);
    assert_eq!(e.doc.expect_node(d).side, Side::Inherit);
    e.select_node(root, 0);
    let d2 = e.add_sibling_before(0).unwrap();
    e.set_edit_text("D2");
    e.commit_edit(0);
    assert_eq!(e.doc.children(root), &[c, a, b, d, d2]);
    assert_eq!(e.doc.expect_node(d2).side, Side::Inherit);
}

#[test]
fn add_sibling_next_to_sideless_branch_keeps_side_inherit() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let name = |e: &mut Editor, id: NodeId, text: &str| {
        e.set_edit_text(text);
        e.commit_edit(0);
        assert_eq!(e.selection, id);
    };
    let a = e.add_root_branch(Side::Inherit, 0).unwrap();
    name(&mut e, a, "A");
    e.select_node(a, 0);
    let b = e.add_sibling_after(0).unwrap();
    name(&mut e, b, "B");
    assert_eq!(e.doc.children(root), &[a, b]);
    e.select_node(a, 0);
    let c = e.add_sibling_before(0).unwrap();
    name(&mut e, c, "C");
    assert_eq!(e.doc.children(root), &[c, a, b]);
    assert_eq!(e.doc.expect_node(c).side, Side::Inherit);
    assert_eq!(e.doc.expect_node(a).side, Side::Inherit);
    assert_eq!(e.doc.expect_node(b).side, Side::Inherit);
}

#[test]
fn move_root_branch_wraps_within_its_side() {
    let texts = |e: &Editor| -> Vec<String> {
        let root = e.doc.root_id();
        e.doc
            .children(root)
            .iter()
            .map(|id| e.doc.expect_node(*id).text.clone())
            .collect()
    };
    let setup = || {
        let mut e = Editor::new(0);
        for text in ["a", "b", "c"] {
            e.add_root_branch(Side::Inherit, 0).unwrap();
            e.set_edit_text(text);
            e.commit_edit(0);
        }
        e
    };
    let cases: [(&str, bool, [&str; 3]); 5] = [
        ("a", false, ["b", "a", "c"]),
        ("c", true, ["a", "c", "b"]),
        ("b", true, ["b", "a", "c"]),
        ("a", true, ["b", "c", "a"]),
        ("c", false, ["c", "a", "b"]),
    ];
    for (selected, up, expected) in cases {
        let mut e = setup();
        let root = e.doc.root_id();
        let target = e
            .doc
            .children(root)
            .iter()
            .copied()
            .find(|id| e.doc.expect_node(*id).text == selected)
            .unwrap();
        e.select_node(target, 0);
        let moved = if up {
            e.move_selected_up()
        } else {
            e.move_selected_down()
        };
        assert!(moved, "{selected} up={up}");
        assert_eq!(texts(&e), expected, "{selected} up={up}");
        assert_eq!(e.selection, target);
        assert_eq!(e.doc.expect_node(target).side, Side::Inherit);
    }
}

#[test]
fn move_root_branch_mixed_sides_stays_within_side_group() {
    let setup = || {
        let mut e = Editor::new(0);
        let add = |e: &mut Editor, side: Side, text: &str| {
            let id = e.add_root_branch(side, 0).unwrap();
            e.set_edit_text(text);
            e.commit_edit(0);
            id
        };
        let r1 = add(&mut e, Side::Right, "r1");
        let l1 = add(&mut e, Side::Left, "l1");
        let r2 = add(&mut e, Side::Right, "r2");
        let l2 = add(&mut e, Side::Left, "l2");
        (e, r1, l1, r2, l2)
    };

    let (mut e, r1, l1, r2, l2) = setup();
    let root = e.doc.root_id();
    assert_eq!(e.doc.children(root), &[r1, l1, r2, l2]);
    e.select_node(l1, 0);
    assert!(e.move_selected_down());
    assert_eq!(e.doc.children(root), &[r1, r2, l2, l1]);
    assert_eq!(e.doc.expect_node(l1).side, Side::Left);
    assert_eq!(e.doc.expect_node(l2).side, Side::Left);
    assert_eq!(e.doc.expect_node(r1).side, Side::Right);
    assert_eq!(e.doc.expect_node(r2).side, Side::Right);
    assert_eq!(e.selection, l1);

    let (mut e, r1, l1, r2, l2) = setup();
    let root = e.doc.root_id();
    e.select_node(r1, 0);
    assert!(e.move_selected_down());
    assert_eq!(e.doc.children(root), &[l1, r2, r1, l2]);
    assert_eq!(e.doc.expect_node(r1).side, Side::Right);
    assert_eq!(e.doc.expect_node(r2).side, Side::Right);
    assert_eq!(e.doc.expect_node(l1).side, Side::Left);
    assert_eq!(e.doc.expect_node(l2).side, Side::Left);
    assert_eq!(e.selection, r1);
}

#[test]
fn move_root_branch_singleton_group_is_noop() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let only = e.add_root_branch(Side::Right, 0).unwrap();
    e.set_edit_text("only");
    e.commit_edit(0);
    e.select_node(only, 0);
    e.mark_saved();
    let undo_len = e.undo_len();
    assert!(!e.can_move_up());
    assert!(!e.can_move_down());
    assert!(!e.move_selected_up());
    assert!(!e.move_selected_down());
    assert_eq!(e.undo_len(), undo_len);
    assert!(!e.dirty());

    e.select_node(root, 0);
    assert!(!e.can_move_up());
    assert!(!e.can_move_down());
    assert!(!e.move_selected_up());
    assert!(!e.move_selected_down());

    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let add = |e: &mut Editor, side: Side, text: &str| {
        let id = e.add_root_branch(side, 0).unwrap();
        e.set_edit_text(text);
        e.commit_edit(0);
        id
    };
    let l = add(&mut e, Side::Left, "l");
    let a = add(&mut e, Side::Inherit, "a");
    let b = add(&mut e, Side::Inherit, "b");
    e.select_node(l, 0);
    e.mark_saved();
    let undo_len = e.undo_len();
    assert!(!e.can_move_up());
    assert!(!e.can_move_down());
    assert!(!e.move_selected_up());
    assert!(!e.move_selected_down());
    assert_eq!(e.undo_len(), undo_len);
    assert!(!e.dirty());
    assert_eq!(e.doc.children(root), &[l, a, b]);

    e.select_node(a, 0);
    assert!(e.can_move_up());
    assert!(e.can_move_down());
    assert!(e.move_selected_up());
    assert_eq!(e.doc.children(root), &[l, b, a]);
    assert_eq!(e.selection, a);
    assert_eq!(e.doc.expect_node(a).side, Side::Inherit);
    assert_eq!(e.doc.expect_node(b).side, Side::Inherit);
    assert!(e.dirty());
}

#[test]
fn move_root_branch_wrap_undo_and_redo_restore_order() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let add = |e: &mut Editor, text: &str| {
        let id = e.add_root_branch(Side::Inherit, 0).unwrap();
        e.set_edit_text(text);
        e.commit_edit(0);
        id
    };
    let a = add(&mut e, "a");
    let b = add(&mut e, "b");
    let c = add(&mut e, "c");
    e.select_node(root, 0);
    assert!(e.navigate(Direction::Right, &layout(&e)));
    assert!(e.navigation_history_len() > 0);
    e.selection = a;
    assert!(e.move_selected_up());
    assert_eq!(e.doc.children(root), &[b, c, a]);
    assert_eq!(e.selection, a);
    assert_eq!(e.navigation_history_len(), 0);
    assert!(e.undo());
    assert_eq!(e.doc.children(root), &[a, b, c]);
    assert_eq!(
        e.navigation_history_len(),
        0,
        "undo drops back/forward targets"
    );
    assert!(e.redo());
    assert_eq!(e.doc.children(root), &[b, c, a]);
    assert_eq!(e.selection, a);
}

#[test]
fn move_root_branch_undo_restores_order_and_clears_navigation_history() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let add = |e: &mut Editor, text: &str| {
        let id = e.add_root_branch(Side::Inherit, 0).unwrap();
        e.set_edit_text(text);
        e.commit_edit(0);
        id
    };
    let a = add(&mut e, "a");
    let b = add(&mut e, "b");
    let c = add(&mut e, "c");
    e.select_node(root, 0);
    assert!(e.navigate(Direction::Right, &layout(&e)));
    assert!(e.navigation_history_len() > 0);
    e.selection = b;
    assert!(e.move_selected_up());
    assert_eq!(e.doc.children(root), &[b, a, c]);
    assert_eq!(
        e.navigation_history_len(),
        0,
        "a move drops back/forward targets"
    );
    assert!(e.undo());
    assert_eq!(e.doc.children(root), &[a, b, c]);
    assert_eq!(e.doc.expect_node(a).side, Side::Inherit);
    assert_eq!(e.doc.expect_node(b).side, Side::Inherit);
    assert_eq!(e.doc.expect_node(c).side, Side::Inherit);
}

#[test]
fn delete_subtree_root_protected_and_parent_selected() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let a = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    let a1 = e.add_child(0).unwrap();
    e.set_edit_text("A1");
    e.commit_edit(0);
    e.select_node(root, 0);
    assert!(!e.can_delete());
    assert!(!e.delete_selected());
    e.select_node(a, 0);
    assert!(e.delete_selected());
    assert!(!e.doc.contains(a) && !e.doc.contains(a1));
    assert_eq!(e.selection, root);
    assert!(e.undo());
    assert!(e.doc.contains(a) && e.doc.contains(a1));
}

#[test]
fn move_reorder_promote_demote() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let a = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    e.select_node(root, 0);
    let b = e.add_child(0).unwrap();
    e.set_edit_text("B");
    e.commit_edit(0);
    let b1 = e.add_child(0).unwrap();
    e.set_edit_text("B1");
    e.commit_edit(0);
    assert_eq!(e.doc.children(root), &[a, b]);
    assert_eq!(e.doc.children(b), &[b1]);

    e.select_node(b, 0);
    assert!(e.can_move_up());
    assert!(e.move_selected_up());
    assert_eq!(e.doc.children(root), &[b, a]);
    assert_eq!(e.selection, b);
    assert!(e.can_move_up());
    assert!(e.move_selected_down());
    assert_eq!(e.doc.children(root), &[a, b]);

    // Demote B under A.
    e.select_node(b, 0);
    assert!(e.can_demote());
    assert!(e.demote_selected());
    assert_eq!(e.doc.parent(b), Some(a));
    assert_eq!(e.doc.children(a), &[b]);
    assert_eq!(e.doc.expect_node(b).side, Side::Inherit);

    // Promote B back after A.
    let l = layout(&e);
    e.select_node(b, 0);
    assert!(e.can_promote());
    assert!(e.promote_selected(&l));
    assert_eq!(e.doc.parent(b), Some(root));
    assert_eq!(e.doc.children(root), &[a, b]);

    // Direct root child cannot be promoted.
    assert!(!e.can_promote());
    // First child cannot be demoted.
    e.select_node(a, 0);
    assert!(!e.can_demote());
}

#[test]
fn promote_assigns_former_branch_side() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let left = e.add_child(0).unwrap();
    e.set_edit_text("L");
    e.commit_edit(0);
    e.doc.expect_node_mut(left).side = Side::Left;
    let child = e.add_child(0).unwrap();
    e.set_edit_text("child");
    e.commit_edit(0);
    let l = layout(&e);
    assert!(e.promote_selected(&l));
    assert_eq!(e.doc.parent(child), Some(root));
    assert_eq!(e.doc.expect_node(child).side, Side::Left);
}

#[test]
fn colors_and_reset() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let red = Color::rgb(255, 0, 0);
    assert!(!e.set_edge_color(Some(red), 0), "root has no incoming edge");
    assert!(e.set_text_color(Some(Color::rgba(1, 2, 3, 4)), 20));
    assert_eq!(
        e.doc.expect_node(root).text_color,
        Some(Color::rgb(1, 2, 3))
    );
    let child = e.add_child(30).unwrap();
    e.set_edit_text("C");
    e.commit_edit(30);
    e.select_node(child, 30);
    assert!(e.set_edge_color(Some(red), 40));
    assert_eq!(e.doc.expect_node(child).edge_color, Some(red));
    assert_eq!(e.doc.expect_node(child).modified_ms, Some(40));
    assert!(!e.set_edge_color(Some(red), 41)); // no-op
    let undo_before = e.undo_len();
    assert!(e.set_background_color(Some(red), 40));
    assert!(e.set_text_color(Some(Color::rgb(0, 0, 255)), 40));
    assert!(e.set_edge_color(None, 50));
    assert!(e.reset_colors(60));
    assert!(e.doc.expect_node(child).text_color.is_none());
    assert!(e.doc.expect_node(child).background_color.is_none());
    assert!(e.doc.expect_node(child).edge_color.is_none());
    assert!(!e.reset_colors(70));
    assert!(e.undo_len() > undo_before);
}

#[test]
fn fold_commands_undo_and_selection() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let child = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    let grand = e.add_child(0).unwrap();
    e.set_edit_text("A1");
    e.commit_edit(0);
    // Root has child, child has grand; selected grand.
    assert!(e.fold_all());
    assert!(e.doc.expect_node(child).folded);
    assert!(!e.doc.expect_node(grand).folded, "leaf is not folded");
    assert_eq!(e.selection, root);
    assert!(!e.fold_all(), "already folded -> no-op");
    assert!(e.unfold_all());
    assert!(!e.doc.expect_node(child).folded);

    // Shift+Space semantics
    e.select_node(child, 0);
    assert!(e.set_folded(child, true));
    let l = layout(&e);
    assert!(e.unfold_and_select_first_child(&l));
    assert!(!e.doc.expect_node(child).folded);
    assert_eq!(e.selection, grand);
}

#[test]
fn save_point_and_history_eviction() {
    let mut e = Editor::new(0);
    e.mark_saved();
    assert!(!e.dirty());
    e.set_text_color(Some(Color::rgb(1, 1, 1)), 1);
    assert!(e.dirty());
    assert!(e.undo());
    assert!(!e.dirty());
    assert!(e.redo());
    assert!(e.dirty());
    e.mark_saved();
    assert!(!e.dirty());
    // Evict savepoint with >100 new changes.
    for i in 0..105 {
        let c = Color::rgb((i % 250) as u8 + 1, 2, 3);
        e.set_text_color(Some(c), 10 + i);
    }
    assert!(e.dirty());
    for _ in 0..HISTORY_LIMIT {
        e.undo();
    }
    assert!(e.dirty(), "save point evicted -> stays dirty");
}

#[test]
fn viewport_transforms_zoom_pan_fit() {
    let mut vp = Viewport::new(800.0, 600.0);
    let (sx, sy) = vp.world_to_screen(10.0, -5.0);
    let (wx, wy) = vp.screen_to_world(sx, sy);
    assert!((wx - 10.0).abs() < 0.001);
    assert!((wy + 5.0).abs() < 0.001);

    // Zoom about pointer keeps world point fixed.
    let before = vp.screen_to_world(600.0, 200.0);
    vp.zoom_about(2.0, 600.0, 200.0);
    let after = vp.screen_to_world(600.0, 200.0);
    assert!((before.0 - after.0).abs() < 0.001);
    assert!((before.1 - after.1).abs() < 0.001);
    assert_eq!(vp.zoom, 2.0);

    // Clamp max/min.
    vp.zoom_about(100.0, 400.0, 300.0);
    assert_eq!(vp.zoom, MAX_ZOOM);
    vp.zoom_about(0.0001, 400.0, 300.0);
    assert_eq!(vp.zoom, MIN_ZOOM);

    // Resize keeps center world point.
    vp.zoom = 1.0;
    vp.camera_x = 25.0;
    vp.camera_y = -10.0;
    vp.set_size(1200.0, 800.0);
    assert_eq!(vp.camera_x, 25.0);
    assert_eq!(vp.camera_y, -10.0);

    // Pan moves content by delta.
    let mut vp2 = Viewport::new(800.0, 600.0);
    vp2.zoom = 2.0;
    let (x0, _) = vp2.world_to_screen(0.0, 0.0);
    vp2.pan(100.0, 0.0);
    let (x1, _) = vp2.world_to_screen(0.0, 0.0);
    assert!((x1 - x0 - 100.0).abs() < 0.001);

    // Fit large bounds below 100%.
    let mut vp3 = Viewport::new(800.0, 600.0);
    let bounds = Rect::new(-2000.0, -1000.0, 4000.0, 2000.0);
    vp3.fit(bounds);
    assert!(vp3.zoom < 1.0 && vp3.zoom >= MIN_ZOOM);
    let (cx, cy) = vp3.world_to_screen(0.0, 0.0);
    assert!((cx - 400.0).abs() < 0.01);
    assert!((cy - 300.0).abs() < 0.01);

    // Fit small bounds never above 100%.
    let mut vp4 = Viewport::new(800.0, 600.0);
    vp4.fit(Rect::new(-10.0, -10.0, 20.0, 20.0));
    assert_eq!(vp4.zoom, 1.0);
}

#[test]
fn ensure_visible_pans_minimally() {
    let mut vp = Viewport::new(800.0, 600.0);
    // Node completely off to the right.
    let target = Rect::new(1000.0, 0.0, 80.0, 30.0);
    vp.ensure_visible(target, 32.0);
    let s = vp.world_rect_to_screen(target);
    assert!((s.right() - (800.0 - 32.0)).abs() < 0.01);
    // Already visible node does not move camera.
    let cam = (vp.camera_x, vp.camera_y);
    vp.ensure_visible(target, 32.0);
    assert_eq!((vp.camera_x, vp.camera_y), cam);
    // Oversized node aligns top-left with margin.
    let huge = Rect::new(0.0, 0.0, 2000.0, 100.0);
    vp.ensure_visible(huge, 32.0);
    let s2 = vp.world_rect_to_screen(huge);
    assert!((s2.left() - 32.0).abs() < 0.01);
    assert!((s2.top() - 32.0).abs() < 0.01);
}

#[test]
fn keyboard_zoom_anchors_center_and_clamps() {
    let mut e = Editor::new(0);
    e.viewport.set_size(800.0, 600.0);
    let l = layout(&e);
    let center_world = e.viewport.screen_to_world(400.0, 300.0);
    e.zoom_in(&l);
    assert_eq!(e.viewport.zoom, 1.25);
    let after = e.viewport.screen_to_world(400.0, 300.0);
    assert!((after.0 - center_world.0).abs() < 0.001);
    assert!((after.1 - center_world.1).abs() < 0.001);
    e.actual_size(&l);
    assert_eq!(e.viewport.zoom_percent(), 100);
    for _ in 0..100 {
        e.viewport.zoom_keyboard(2.0, None);
    }
    assert_eq!(e.viewport.zoom, MAX_ZOOM);
    for _ in 0..100 {
        e.viewport.zoom_keyboard(0.5, None);
    }
    assert_eq!(e.viewport.zoom, MIN_ZOOM);
}

#[test]
fn horizontal_navigation_is_tree_aware_and_vertical_uses_closest_node() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let a = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    e.doc.expect_node_mut(a).side = Side::Right;
    e.select_node(root, 0);
    let l = e.add_child(0).unwrap();
    e.set_edit_text("L");
    e.commit_edit(0);
    e.doc.expect_node_mut(l).side = Side::Left;
    e.select_node(root, 0);
    let c = e.add_child(0).unwrap();
    e.set_edit_text("C");
    e.commit_edit(0);
    e.doc.expect_node_mut(c).side = Side::Right;
    e.select_node(a, 0);
    let a1 = e.add_child(0).unwrap();
    e.set_edit_text("A1");
    e.commit_edit(0);
    e.select_node(a, 0);
    let a2 = e.add_child(0).unwrap();
    e.set_edit_text("A2");
    e.commit_edit(0);
    let lay = layout(&e);

    // Root: Right selects first right-side child, Left selects first left-side child.
    e.select_node(root, 0);
    assert!(e.navigate(Direction::Right, &lay));
    assert_eq!(e.selection, a);
    e.select_node(root, 0);
    assert!(e.navigate(Direction::Left, &lay));
    assert_eq!(e.selection, l);
    // Left-side child: Right moves inward to parent; no children so Left stays.
    assert!(e.navigate(Direction::Right, &lay));
    assert_eq!(e.selection, root);
    e.select_node(l, 0);
    assert!(!e.navigate(Direction::Left, &lay));
    assert_eq!(e.selection, l);
    // Right-side child with children: Right enters first child, Left returns to parent.
    e.select_node(a, 0);
    assert!(e.navigate(Direction::Right, &lay));
    assert_eq!(e.selection, a1);
    assert!(e.navigate(Direction::Left, &lay));
    assert_eq!(e.selection, a);
    // Up/Down move to the closest visible node in that direction; every vertical
    // move must strictly decrease/increase center Y.
    let center_y = |layout: &LayoutResult, id: NodeId| layout.rect(id).unwrap().center_y();
    e.select_node(a2, 0);
    assert!(e.navigate(Direction::Up, &lay));
    assert!(center_y(&lay, e.selection) < center_y(&lay, a2));
    assert_eq!(e.selection, a1);
    // Topmost node has nothing above it.
    assert!(!e.navigate(Direction::Up, &lay));
    assert_eq!(e.selection, a1);
    // From the bottom child of A, Down picks the closest node below (C's column),
    // never an upward jump.
    e.select_node(a2, 0);
    let before_y = center_y(&lay, e.selection);
    if e.navigate(Direction::Down, &lay) {
        assert!(center_y(&lay, e.selection) > before_y);
    }
    // Closest-node test in two vertically stacked branches.
    let mut e2 = Editor::new(0);
    let root2 = e2.doc.root_id();
    let branch_a = e2.add_child(0).unwrap();
    e2.set_edit_text("A");
    e2.commit_edit(0);
    e2.doc.expect_node_mut(branch_a).side = Side::Right;
    e2.select_node(branch_a, 0);
    let a1b = e2.add_child(0).unwrap();
    e2.set_edit_text("A1");
    e2.commit_edit(0);
    e2.select_node(branch_a, 0);
    let a2b = e2.add_child(0).unwrap();
    e2.set_edit_text("A2");
    e2.commit_edit(0);
    e2.select_node(root2, 0);
    let branch_c = e2.add_child(0).unwrap();
    e2.set_edit_text("C");
    e2.commit_edit(0);
    e2.doc.expect_node_mut(branch_c).side = Side::Right;
    e2.select_node(branch_c, 0);
    let c1 = e2.add_child(0).unwrap();
    e2.set_edit_text("C1");
    e2.commit_edit(0);
    e2.select_node(branch_c, 0);
    let _c2 = e2.add_child(0).unwrap();
    e2.set_edit_text("C2");
    e2.commit_edit(0);
    let lay2 = layout(&e2);
    e2.select_node(a2b, 0);
    assert!(e2.navigate(Direction::Down, &lay2));
    assert_eq!(
        e2.selection, c1,
        "Down from A2 must select closest node C1, not branch root C"
    );
    assert!(e2.navigate(Direction::Up, &lay2));
    assert_eq!(
        e2.selection, a2b,
        "Up from C1 must return to closest node A2"
    );
    let _ = (a1b, c, l, root);
}

#[test]
fn outward_arrow_unfolds_first_then_moves() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let a = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    e.doc.expect_node_mut(a).side = Side::Right;
    let a1 = e.add_child(0).unwrap();
    e.set_edit_text("A1");
    e.commit_edit(0);
    e.select_node(a, 0);
    assert!(e.set_folded(a, true));
    let lay = layout(&e);
    assert!(e.navigate(Direction::Right, &lay));
    assert!(!e.doc.expect_node(a).folded);
    assert_eq!(e.selection, a);
    let lay2 = layout(&e);
    assert!(e.navigate(Direction::Right, &lay2));
    assert_eq!(e.selection, a1);
    let _ = root;
}

#[test]
fn reveal_on_navigation_and_selection_after_operations() {
    let mut e = Editor::new(0);
    e.viewport.set_size(200.0, 100.0);
    let root = e.doc.root_id();
    let mut last = root;
    for i in 0..8 {
        e.select_node(last, 0);
        let n = e.add_child(0).unwrap();
        e.set_edit_text(&format!("node {i} with wide text"));
        e.commit_edit(0);
        last = n;
    }
    let lay = layout(&e);
    e.select_node(root, 0);
    e.viewport.camera_x = 0.0;
    e.viewport.camera_y = 0.0;
    e.selection = last;
    // Manually move selection to an off-screen node via navigate? Just call reveal.
    e.reveal_selected(&lay);
    let s = e.viewport.world_rect_to_screen(lay.rect(last).unwrap());
    assert!(s.left() >= 31.0 && s.top() >= 31.0);
}

#[test]
fn initial_view_rules() {
    let mut e = Editor::new(0);
    e.viewport.set_size(800.0, 600.0);
    let l = layout(&e);
    e.viewport.zoom = 3.0;
    e.initial_view_new(&l);
    assert_eq!(e.viewport.zoom, 1.0);
    assert_eq!(
        e.viewport.camera_x,
        l.rect(e.doc.root_id()).unwrap().center_x() as f64
    );

    // Large map opens fitted below 100%.
    let mut e2 = Editor::new(0);
    e2.viewport.set_size(400.0, 300.0);
    let root = e2.doc.root_id();
    for i in 0..12 {
        let _n = e2.add_child(0).unwrap();
        e2.set_edit_text(&format!("branch {i} long"));
        e2.commit_edit(0);
        e2.select_node(root, 0);
    }
    let l2 = layout(&e2);
    e2.initial_view_open(&l2);
    assert!(e2.viewport.zoom < 1.0);

    let e3 = Editor::new(0);
    let mut e3 = e3;
    e3.viewport.set_size(2000.0, 1500.0);
    let l3 = layout(&e3);
    e3.initial_view_open(&l3);
    assert_eq!(e3.viewport.zoom, 1.0);
}

#[test]
fn hit_test_nodes_and_fold_indicator() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let a = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    e.select_node(a, 0);
    let a1 = e.add_child(0).unwrap();
    e.set_edit_text("A1");
    e.commit_edit(0);
    e.viewport.set_size(800.0, 600.0);
    let l = layout(&e);
    let r = l.rect(a).unwrap();
    let s = e.viewport.world_rect_to_screen(r);
    let hit = e.hit_test_screen(s.center_x(), s.center_y(), &l);
    assert_eq!(hit, Some((a, false)));
    let (icx, icy) = e.fold_indicator_center(a, &l).unwrap();
    let (sx, sy) = e.viewport.world_to_screen(icx as f64, icy as f64);
    let hit2 = e.hit_test_screen(sx as f32, sy as f32, &l);
    assert_eq!(hit2, Some((a, true)));
    let _ = a1;
    let _ = root;
}

#[test]
fn fold_hides_nodes_from_navigation_and_hit_testing() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let a = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    let a1 = e.add_child(0).unwrap();
    e.set_edit_text("A1");
    e.commit_edit(0);
    e.select_node(root, 0);
    e.set_folded(a, true);
    let l = layout(&e);
    assert!(l.rect(a1).is_none());
    assert!(!l.visible.contains(&a1));
    assert_eq!(e.hit_test_screen(9999.0, 9999.0, &l), None);
    let _ = root;
}

#[test]
fn undo_redo_selection_targets_affected_nodes() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    // Create A, B, and child A1.
    let a = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    e.select_node(root, 0);
    let b = e.add_child(0).unwrap();
    e.set_edit_text("B");
    e.commit_edit(0);
    e.select_node(root, 0);
    let a2 = e.add_child(0).unwrap();
    e.set_edit_text("A2");
    e.commit_edit(0);
    // Select B, delete it, then select root and undo -> restored B selected.
    e.select_node(b, 0);
    assert!(e.delete_selected());
    assert_eq!(e.selection, root);
    e.select_node(a, 0);
    assert!(e.undo());
    assert_eq!(e.selection, b);
    // Redo delete removes B again and falls back to its parent root.
    assert!(e.redo());
    assert!(!e.doc.contains(b));
    assert_eq!(e.selection, root);

    // Creation undo/redo selection with selection changed before undo.
    e.select_node(a, 0);
    let created = e.add_child(0).unwrap();
    e.set_edit_text("A3");
    e.commit_edit(0);
    e.select_node(root, 0);
    assert!(e.undo());
    assert!(!e.doc.contains(created));
    assert_eq!(e.selection, a);
    assert!(e.redo());
    assert!(e.doc.contains(created));
    assert_eq!(e.selection, created);

    // Edit: select another node before undo; both undo and redo select affected node.
    e.select_node(a2, 0);
    let target = a2;
    // a2 was created as child of root (renamed A2); edit it.
    e.select_node(target, 0);
    assert!(e.begin_edit());
    e.set_edit_text("A2-edited");
    assert!(e.commit_edit(10));
    e.select_node(root, 0);
    assert!(e.undo());
    assert_eq!(e.selection, target);
    assert_eq!(e.doc.expect_node(target).text, "A2");
    assert!(e.redo());
    assert_eq!(e.selection, target);
    assert_eq!(e.doc.expect_node(target).text, "A2-edited");
    let _ = a;
}

#[test]
fn timestamps_only_change_for_text_and_color_edits() {
    let mut e = Editor::new(100);
    let root = e.doc.root_id();
    assert_eq!(e.doc.expect_node(root).created_ms, Some(100));
    assert_eq!(e.doc.expect_node(root).modified_ms, Some(100));
    let a = e.add_child(200).unwrap();
    e.set_edit_text("A");
    e.commit_edit(250);
    assert_eq!(e.doc.expect_node(a).created_ms, Some(200));
    assert_eq!(e.doc.expect_node(a).modified_ms, Some(250));
    let _a_child = e.add_child(260).unwrap();
    e.set_edit_text("A child");
    e.commit_edit(260);
    e.select_node(root, 250);
    let _b = e.add_child(300).unwrap();
    e.set_edit_text("B");
    e.commit_edit(300);
    e.select_node(a, 300);
    // Structural move / promote / demote / fold do not change timestamps.
    assert!(e.move_selected_down());
    assert_eq!(e.doc.expect_node(a).modified_ms, Some(250));
    assert!(e.move_selected_up());
    assert!(e.toggle_fold_selected());
    assert_eq!(e.doc.expect_node(a).modified_ms, Some(250));
    assert!(e.toggle_fold_selected());
    assert_eq!(e.doc.expect_node(root).modified_ms, Some(100));
    // Color edit updates modified timestamp.
    assert!(e.set_text_color(Some(Color::rgb(1, 2, 3)), 900));
    assert_eq!(e.doc.expect_node(a).modified_ms, Some(900));
    assert_eq!(e.doc.expect_node(a).created_ms, Some(200));
}

#[test]
fn fold_indicator_hit_area_has_minimum_screen_size_when_zoomed_out() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let a = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    e.select_node(a, 0);
    let _ = e.add_child(0).unwrap();
    e.set_edit_text("A1");
    e.commit_edit(0);
    e.select_node(root, 0);
    e.viewport.set_size(800.0, 600.0);
    e.viewport.zoom = 0.25;
    let l = layout(&e);
    let (icx, icy) = e.fold_indicator_center(a, &l).unwrap();
    let (sx, sy) = e.viewport.world_to_screen(icx as f64, icy as f64);
    // 7 screen px away is outside the drawn 1.75px circle but inside 8px minimum hit radius.
    let hit = e.hit_test_screen(sx as f32 + 7.0, sy as f32, &l);
    assert_eq!(hit, Some((a, true)));
}

#[test]
fn left_side_folded_node_unfolds_with_left_arrow() {
    let mut e = Editor::new(0);
    let left = e.add_child(0).unwrap();
    e.set_edit_text("L");
    e.commit_edit(0);
    e.doc.expect_node_mut(left).side = Side::Left;
    let child = e.add_child(0).unwrap();
    e.set_edit_text("L1");
    e.commit_edit(0);
    e.select_node(left, 0);
    assert!(e.set_folded(left, true));
    let l = layout(&e);
    assert!(e.navigate(Direction::Left, &l));
    assert!(!e.doc.expect_node(left).folded);
    assert_eq!(e.selection, left);
    let l2 = layout(&e);
    assert!(e.navigate(Direction::Left, &l2));
    assert_eq!(e.selection, child);
}

#[test]
fn edit_on_new_node_committed_empty_keeps_node() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let child = e.add_child(5).unwrap();
    assert!(e.commit_edit(6));
    assert!(e.doc.contains(child));
    assert_eq!(e.doc.children(root), &[child]);
    assert_eq!(e.doc.expect_node(child).text, "");
    assert!(e.dirty());
}

#[test]
fn navigation_history_roundtrip_and_bounds() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let a = e.add_child(0).unwrap();
    e.set_edit_text("A");
    e.commit_edit(0);
    e.doc.expect_node_mut(a).side = Side::Right;
    e.select_node(a, 0);
    let a1 = e.add_child(0).unwrap();
    e.set_edit_text("A1");
    e.commit_edit(0);
    e.select_node(a, 0);
    let a2 = e.add_child(0).unwrap();
    e.set_edit_text("A2");
    e.commit_edit(0);
    let lay = layout(&e);

    // Left-left-right-right returns to the exact starting child (A2), not A1.
    e.selection = a2;
    e.clear_navigation_history();
    assert!(e.navigate(Direction::Left, &lay));
    assert_eq!(e.selection, a);
    assert!(e.navigate(Direction::Left, &lay));
    assert_eq!(e.selection, root);
    assert!(e.navigate(Direction::Right, &lay));
    assert_eq!(e.selection, a);
    assert!(e.navigate(Direction::Right, &lay));
    assert_eq!(e.selection, a2);
    assert_eq!(e.navigation_history_len(), 0);

    // A non-navigation selection change forgets the navigation path.
    assert!(e.navigate(Direction::Left, &lay));
    assert_eq!(e.selection, a);
    e.select_node(root, 0);
    assert_eq!(e.navigation_history_len(), 0);
    assert!(e.navigate(Direction::Right, &lay));
    assert_eq!(e.selection, a);
    assert!(e.navigate(Direction::Right, &lay));
    assert_eq!(e.selection, a1);

    // History is capped at the last 50 movements.
    let mut h = Editor::new(0);
    let hroot = h.doc.root_id();
    let mut parent = hroot;
    let mut chain = Vec::new();
    for i in 1..=50 {
        let id = h.doc.insert_new_node(parent, None, format!("n{i}"), 0);
        if i == 1 {
            h.doc.expect_node_mut(id).side = Side::Right;
        }
        chain.push(id);
        parent = id;
    }
    let n50 = parent;
    let first_child = h.doc.insert_new_node(n50, None, "First".into(), 0);
    let n51 = h.doc.insert_new_node(n50, None, "n51".into(), 0);
    let mut p = n51;
    for i in 52..=60 {
        let id = h.doc.insert_new_node(p, None, format!("n{i}"), 0);
        p = id;
    }
    let n60 = p;
    let hlay = layout(&h);
    h.selection = n60;
    for _ in 0..60 {
        assert!(h.navigate(Direction::Left, &hlay));
    }
    assert_eq!(h.selection, hroot);
    assert_eq!(h.navigation_history_len(), NAVIGATION_HISTORY_LIMIT);
    assert_eq!(h.right_history.len(), NAVIGATION_HISTORY_LIMIT);
    assert_eq!(h.left_history.len(), 0);
    for _ in 0..50 {
        assert!(h.navigate(Direction::Right, &hlay));
    }
    assert_eq!(h.selection, n50);
    assert_eq!(h.navigation_history_len(), 0);
    // The 51st Right is a normal move to n50's first child, proving the oldest
    // movement was forgotten.
    assert!(h.navigate(Direction::Right, &hlay));
    assert_eq!(h.selection, first_child);
    let _ = n51;
}

#[test]
fn separate_left_right_histories_survive_crossing_root() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let add = |e: &mut Editor, parent: NodeId, text: &str| -> NodeId {
        e.selection = parent;
        let id = e.add_child(0).unwrap();
        e.set_edit_text(text);
        e.commit_edit(0);
        id
    };
    let l1 = add(&mut e, root, "L1");
    e.doc.expect_node_mut(l1).side = Side::Left;
    let lb1 = add(&mut e, l1, "LB1");
    let lb2 = add(&mut e, l1, "LB2");
    let l2 = add(&mut e, root, "L2");
    e.doc.expect_node_mut(l2).side = Side::Left;
    let r1 = add(&mut e, root, "R1");
    e.doc.expect_node_mut(r1).side = Side::Right;
    let ra = add(&mut e, r1, "RA");
    let rb = add(&mut e, r1, "RB");
    let r2 = add(&mut e, root, "R2");
    e.doc.expect_node_mut(r2).side = Side::Right;
    let lay = layout(&e);

    // Leave the left side from the second left child L2, detour through the
    // right branch (R1 -> RA -> RB -> R1 -> root), then press Left: must
    // restore L2, not the first left child L1.
    e.selection = l2;
    e.clear_navigation_history();
    assert!(e.navigate(Direction::Right, &lay)); // L2 -> root
    assert_eq!(e.selection, root);
    assert!(e.navigate(Direction::Right, &lay)); // root -> R1
    assert_eq!(e.selection, r1);
    assert!(e.navigate(Direction::Right, &lay)); // R1 -> RA
    assert_eq!(e.selection, ra);
    assert!(e.navigate(Direction::Down, &lay)); // RA -> RB (breaks backtrack)
    assert_eq!(e.selection, rb);
    assert!(e.navigate(Direction::Left, &lay)); // RB -> R1
    assert_eq!(e.selection, r1);
    assert!(e.navigate(Direction::Left, &lay)); // R1 -> root
    assert_eq!(e.selection, root);
    assert!(e.navigate(Direction::Left, &lay)); // root -> last left position L2
    assert_eq!(e.selection, l2);

    // Symmetric: leave the right side from the second right child R2, detour
    // through the left branch, then press Right from root to restore R2.
    e.selection = r2;
    e.clear_navigation_history();
    assert!(e.navigate(Direction::Left, &lay)); // R2 -> root
    assert_eq!(e.selection, root);
    assert!(e.navigate(Direction::Left, &lay)); // root -> L1
    assert_eq!(e.selection, l1);
    assert!(e.navigate(Direction::Left, &lay)); // L1 -> LB1
    assert_eq!(e.selection, lb1);
    assert!(e.navigate(Direction::Down, &lay)); // LB1 -> LB2
    assert_eq!(e.selection, lb2);
    assert!(e.navigate(Direction::Right, &lay)); // LB2 -> L1
    assert_eq!(e.selection, l1);
    assert!(e.navigate(Direction::Right, &lay)); // L1 -> root
    assert_eq!(e.selection, root);
    assert!(e.navigate(Direction::Right, &lay)); // root -> last right position R2
    assert_eq!(e.selection, r2);
}

#[test]
fn vertical_navigation_stays_on_indentation_level_until_boundary() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let add = |e: &mut Editor, parent: NodeId, text: &str| -> NodeId {
        e.selection = parent;
        let id = e.add_child(0).unwrap();
        e.set_edit_text(text);
        e.commit_edit(0);
        id
    };
    let a = add(&mut e, root, "A");
    e.doc.expect_node_mut(a).side = Side::Right;
    let a1 = add(&mut e, a, "A1");
    let a2 = add(&mut e, a, "A2");
    let b = add(&mut e, root, "B");
    e.doc.expect_node_mut(b).side = Side::Right;
    let b1 = add(&mut e, b, "B1");
    let b2 = add(&mut e, b, "B2");
    let lay = layout(&e);
    let depth = |e: &Editor, id: NodeId| e.doc.depth(id);
    assert_eq!(depth(&e, a), 1);
    assert_eq!(depth(&e, a1), 2);
    assert_eq!(depth(&e, b), 1);

    // Same indentation level first: A1 -> A2 -> B1 -> B2, all depth 2.
    e.selection = a1;
    e.clear_navigation_history();
    assert!(e.navigate(Direction::Down, &lay));
    assert_eq!(e.selection, a2);
    assert_eq!(depth(&e, e.selection), 2);
    assert!(e.navigate(Direction::Down, &lay));
    assert_eq!(
        e.selection, b1,
        "move to same-depth node in next branch, not branch root B"
    );
    assert_eq!(depth(&e, e.selection), 2);
    assert!(e.navigate(Direction::Down, &lay));
    assert_eq!(e.selection, b2);
    assert_eq!(depth(&e, e.selection), 2);
    // Bottom boundary: no depth-2 node below; no different-level node below either.
    assert!(!e.navigate(Direction::Down, &lay));
    assert_eq!(e.selection, b2);

    // Depth-1 siblings A -> B without descending into A's children.
    e.selection = a;
    e.clear_navigation_history();
    assert!(e.navigate(Direction::Down, &lay));
    assert_eq!(e.selection, b);
    assert_eq!(depth(&e, e.selection), 1);
    // B is the bottom of depth 1; Down may now change level and descend.
    assert!(e.navigate(Direction::Down, &lay));
    assert_eq!(e.selection, b2);
    assert_eq!(depth(&e, e.selection), 2);
    let _ = (b1, a2);
}

#[test]
fn left_right_never_skip_indentation_levels_and_restore_deep_path() {
    let mut e = Editor::new(0);
    let root = e.doc.root_id();
    let l1 = e.doc.insert_new_node(root, None, "L1".into(), 0);
    e.doc.expect_node_mut(l1).side = Side::Left;
    let l2 = e.doc.insert_new_node(l1, None, "L2".into(), 0);
    let l3 = e.doc.insert_new_node(l2, None, "L3".into(), 0);
    let lay = layout(&e);
    let depth = |e: &Editor, id: NodeId| e.doc.depth(id);

    // Walk from L3 (depth 3) to the root one level at a time.
    e.selection = l3;
    e.clear_navigation_history();
    for expected in [l2, l1, root] {
        let before = depth(&e, e.selection);
        assert!(e.navigate(Direction::Right, &lay));
        assert_eq!(e.selection, expected);
        assert_eq!((depth(&e, e.selection) as i32 - before as i32).abs(), 1);
    }
    // Left from root enters only the direct child L1, then follows remembered
    // children one indentation level per press back to L3.
    for expected in [l1, l2, l3] {
        let before = depth(&e, e.selection);
        assert!(e.navigate(Direction::Left, &lay));
        assert_eq!(e.selection, expected);
        assert_eq!((depth(&e, e.selection) as i32 - before as i32).abs(), 1);
    }
}

#[test]
fn undo_entries_hold_only_touched_nodes() {
    let mut e = Editor::new(0);
    let root = e.doc().root_id();
    for i in 0..500 {
        e.select_node(root, i);
        e.add_child(i).unwrap();
        e.set_edit_text(&format!("node {i}"));
        e.commit_edit(i);
    }
    let target = e.doc().children(root)[250];
    e.select_node(target, 1_000);
    assert!(e.set_text_color(Some(Color::rgb(1, 2, 3)), 1_000));
    let last = e.undo.back().unwrap();
    assert_eq!(
        last.change.node_count(),
        1,
        "a color change records one node"
    );
    let creation = &e.undo[e.undo.len() - 2];
    assert_eq!(
        creation.change.node_count(),
        2,
        "a creation records the parent and the new node"
    );
}

#[test]
fn set_branch_side_is_undoable_and_limited_to_root_children() {
    let mut e = Editor::new(0);
    let root = e.doc().root_id();
    let branch = e.add_child(1).unwrap();
    e.commit_edit(1);
    let leaf = e.add_child(2).unwrap();
    e.commit_edit(2);
    assert!(!e.set_branch_side(leaf, Side::Left), "only root children");
    assert!(!e.set_branch_side(root, Side::Left), "not the root");
    assert!(e.set_branch_side(branch, Side::Left));
    assert!(
        !e.set_branch_side(branch, Side::Left),
        "no-op is not recorded"
    );
    assert_eq!(e.doc().expect_node(branch).side, Side::Left);
    assert_eq!(e.selected_id(), leaf, "selection is unchanged");
    assert!(e.undo());
    assert_eq!(e.doc().expect_node(branch).side, Side::Inherit);
}
