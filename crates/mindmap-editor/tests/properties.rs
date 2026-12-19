//! Property tests: arbitrary command sequences keep the document valid, and
//! undo/redo restore exact earlier states.

use mindmap_editor::{Direction, Editor, HISTORY_LIMIT};
use mindmap_layout::{FixedMeasurer, LayoutResult, compute_layout};
use mindmap_model::{Color, Document, Side};
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Op {
    AddChild(String),
    AddSiblingAfter(String),
    AddSiblingBefore(String),
    Edit(String),
    EditThenCancel(String),
    CreateThenCancel,
    Delete,
    MoveUp,
    MoveDown,
    Promote,
    Demote,
    ToggleFold,
    FoldAll,
    UnfoldAll,
    TextColor(Option<(u8, u8, u8)>),
    BackgroundColor(Option<(u8, u8, u8)>),
    EdgeColor(Option<(u8, u8, u8)>),
    ResetColors,
    BranchSide(bool),
    Navigate(u8),
    Select(prop::sample::Index),
    Undo,
    Redo,
}

fn op_strategy() -> impl Strategy<Value = Op> {
    let text = "[a-zA-Z0-9 äö😀\n]{0,12}";
    let color = prop::option::of((any::<u8>(), any::<u8>(), any::<u8>()));
    prop_oneof![
        4 => text.prop_map(Op::AddChild),
        2 => text.prop_map(Op::AddSiblingAfter),
        1 => text.prop_map(Op::AddSiblingBefore),
        2 => text.prop_map(Op::Edit),
        1 => text.prop_map(Op::EditThenCancel),
        1 => Just(Op::CreateThenCancel),
        2 => Just(Op::Delete),
        1 => Just(Op::MoveUp),
        1 => Just(Op::MoveDown),
        1 => Just(Op::Promote),
        1 => Just(Op::Demote),
        2 => Just(Op::ToggleFold),
        1 => Just(Op::FoldAll),
        1 => Just(Op::UnfoldAll),
        1 => color.clone().prop_map(Op::TextColor),
        1 => color.clone().prop_map(Op::BackgroundColor),
        1 => color.prop_map(Op::EdgeColor),
        1 => Just(Op::ResetColors),
        1 => any::<bool>().prop_map(Op::BranchSide),
        3 => (0u8..4).prop_map(Op::Navigate),
        3 => any::<prop::sample::Index>().prop_map(Op::Select),
        3 => Just(Op::Undo),
        2 => Just(Op::Redo),
    ]
}

fn layout(editor: &Editor) -> LayoutResult {
    compute_layout(editor.doc(), &mut FixedMeasurer::default())
}

fn rgb(c: Option<(u8, u8, u8)>) -> Option<Color> {
    c.map(|(r, g, b)| Color::rgb(r, g, b))
}

fn apply(editor: &mut Editor, op: &Op, now: i64) {
    let layout = layout(editor);
    let create = |editor: &mut Editor, created: Option<_>, text: &str| {
        if created.is_some() {
            editor.set_edit_text(text);
            editor.commit_edit(now);
        }
    };
    match op {
        Op::AddChild(t) => {
            let created = editor.add_child(now);
            create(editor, created, t);
        }
        Op::AddSiblingAfter(t) => {
            let created = editor.add_sibling_after(now);
            create(editor, created, t);
        }
        Op::AddSiblingBefore(t) => {
            let created = editor.add_sibling_before(now);
            create(editor, created, t);
        }
        Op::Edit(t) => {
            if editor.begin_edit() {
                editor.set_edit_text(t);
                editor.commit_edit(now);
            }
        }
        Op::EditThenCancel(t) => {
            if editor.begin_edit() {
                editor.set_edit_text(t);
                editor.cancel_edit();
            }
        }
        Op::CreateThenCancel => {
            if editor.add_child(now).is_some() {
                editor.set_edit_text("discarded");
                editor.cancel_edit();
            }
        }
        Op::Delete => {
            editor.delete_selected();
        }
        Op::MoveUp => {
            editor.move_selected_up();
        }
        Op::MoveDown => {
            editor.move_selected_down();
        }
        Op::Promote => {
            editor.promote_selected(&layout);
        }
        Op::Demote => {
            editor.demote_selected();
        }
        Op::ToggleFold => {
            editor.toggle_fold_selected();
        }
        Op::FoldAll => {
            editor.fold_all();
        }
        Op::UnfoldAll => {
            editor.unfold_all();
        }
        Op::TextColor(c) => {
            editor.set_text_color(rgb(*c), now);
        }
        Op::BackgroundColor(c) => {
            editor.set_background_color(rgb(*c), now);
        }
        Op::EdgeColor(c) => {
            editor.set_edge_color(rgb(*c), now);
        }
        Op::ResetColors => {
            editor.reset_colors(now);
        }
        Op::BranchSide(left) => {
            let side = if *left { Side::Left } else { Side::Right };
            editor.set_branch_side(editor.selected_id(), side);
        }
        Op::Navigate(d) => {
            let dir = [
                Direction::Up,
                Direction::Down,
                Direction::Left,
                Direction::Right,
            ][*d as usize];
            editor.navigate(dir, &layout);
        }
        Op::Select(index) => {
            let ids: Vec<_> = editor.doc().iter().map(|(id, _)| id).collect();
            editor.select_node(ids[index.index(ids.len())], now);
        }
        Op::Undo => {
            editor.undo();
        }
        Op::Redo => {
            editor.redo();
        }
    }
}

fn assert_invariants(editor: &Editor, op: &Op) -> Result<(), TestCaseError> {
    let doc = editor.doc();
    prop_assert!(doc.validate().is_ok(), "after {op:?}: {:?}", doc.validate());
    prop_assert!(!editor.is_editing(), "after {op:?}: edit left open");
    prop_assert!(!doc.is_recording_change(), "after {op:?}: change left open");
    prop_assert!(
        doc.is_visible(editor.selected_id()),
        "after {op:?}: selection hidden or missing"
    );
    prop_assert!(editor.undo_len() <= HISTORY_LIMIT);
    Ok(())
}

/// Number of cases per property; `PROPTEST_CASES` overrides the default for deeper runs.
fn case_count(default: u32) -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(case_count(96)))]

    #[test]
    fn commands_keep_document_valid_and_history_is_exact(
        ops in prop::collection::vec(op_strategy(), 1..60),
    ) {
        let mut editor = Editor::new(1_000);
        let initial: Document = editor.doc().clone();
        for (step, op) in ops.iter().enumerate() {
            apply(&mut editor, op, 2_000 + step as i64);
            assert_invariants(&editor, op)?;
        }

        // Undo everything: back to the initial document and the save point.
        let final_doc = editor.doc().clone();
        let final_dirty = editor.dirty();
        let steps = editor.undo_len();
        while editor.undo() {
            prop_assert!(editor.doc().validate().is_ok());
        }
        prop_assert_eq!(editor.doc(), &initial);
        prop_assert!(!editor.dirty(), "undoing every change returns to the save point");

        // Redoing the undone steps returns to the final document; redo entries
        // left over from undos within the sequence stay available afterwards.
        for _ in 0..steps {
            prop_assert!(editor.redo());
            prop_assert!(editor.doc().validate().is_ok());
        }
        prop_assert_eq!(editor.doc(), &final_doc);
        prop_assert_eq!(editor.dirty(), final_dirty);
    }

    #[test]
    fn revision_increases_on_every_change(
        ops in prop::collection::vec(op_strategy(), 1..40),
    ) {
        let mut editor = Editor::new(1_000);
        for (step, op) in ops.iter().enumerate() {
            let (before_doc, before_revision) = (editor.doc().clone(), editor.doc().revision());
            apply(&mut editor, op, 2_000 + step as i64);
            prop_assert!(editor.doc().revision() >= before_revision);
            if editor.doc() != &before_doc {
                prop_assert!(
                    editor.doc().revision() > before_revision,
                    "content changed by {op:?} without a revision bump"
                );
            }
        }
    }
}

#[test]
fn history_is_bounded_and_oldest_steps_are_dropped() {
    let mut editor = Editor::new(0);
    for i in 0..(HISTORY_LIMIT + 25) {
        let created = editor.add_child(i as i64);
        assert!(created.is_some());
        editor.set_edit_text(&format!("n{i}"));
        assert!(editor.commit_edit(i as i64));
        editor.select_node(editor.doc().root_id(), i as i64);
    }
    assert_eq!(editor.undo_len(), HISTORY_LIMIT);
    while editor.undo() {}
    // The first 25 creations are beyond the history limit and remain.
    assert_eq!(editor.doc().children(editor.doc().root_id()).len(), 25);
    assert!(editor.dirty());
}
