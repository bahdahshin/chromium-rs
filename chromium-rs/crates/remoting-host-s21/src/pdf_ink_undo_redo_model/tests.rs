// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `pdf/pdf_ink_undo_redo_model_unittest.cc`.

use ui_webui_s1::pdf_ink_ids::{
    IdType, InkLoadedSignatureId, InkLoadedTextId, InkModeledShapeId, InkSignatureId, InkStrokeId,
    InkTextId, SignatureId, TextId,
};

use super::{Commands, IdSet, Monostate, PdfInkUndoRedoModel};

fn stroke(value: usize) -> IdType {
    IdType::InkStroke(InkStrokeId::new(value))
}

fn modeled(value: usize) -> IdType {
    IdType::InkModeledShape(InkModeledShapeId::new(value))
}

fn text(value: usize) -> IdType {
    IdType::InkText(InkTextId::new(value))
}

fn loaded_text(value: usize) -> IdType {
    IdType::InkLoadedText(InkLoadedTextId::new(value))
}

fn signature(value: usize) -> IdType {
    IdType::InkSignature(InkSignatureId::new(value))
}

fn loaded_signature(value: usize) -> IdType {
    IdType::InkLoadedSignature(InkLoadedSignatureId::new(value))
}

/// The IDs of a set, in the order of the set.
fn id_vec(set: &IdSet) -> Vec<IdType> {
    set.iter().map(|id| id.0).collect()
}

/// Shorthand for test setup that is expected to succeed. The IDs are added in
/// the order given, which is ascending in every test.
fn do_add_commands_cycle(model: &mut PdfInkUndoRedoModel, ids: &[IdType]) {
    assert_eq!(model.start(), Ok(None));
    for &id in ids {
        assert!(model.add(id));
    }
    assert!(model.finish());
}

#[test]
fn bad_action_double_start() {
    let mut model = PdfInkUndoRedoModel::new();
    assert_eq!(model.start(), Ok(None));
    assert_eq!(model.start(), Err(Monostate));
}

#[test]
fn bad_action_spurious_add() {
    let mut model = PdfInkUndoRedoModel::new();
    assert!(!model.add(stroke(1)));
}

#[test]
fn bad_action_spurious_finish() {
    let mut model = PdfInkUndoRedoModel::new();
    assert!(!model.finish());
}

#[test]
fn bad_action_add_modeled_shape() {
    let mut model = PdfInkUndoRedoModel::new();
    assert_eq!(model.start(), Ok(None));
    assert!(!model.add(modeled(1)));
}

#[test]
fn bad_action_add_loaded_text_id() {
    let mut model = PdfInkUndoRedoModel::new();
    assert_eq!(model.start(), Ok(None));
    assert!(!model.add(loaded_text(1)));
}

#[test]
fn bad_action_add_loaded_signature_id() {
    let mut model = PdfInkUndoRedoModel::new();
    assert_eq!(model.start(), Ok(None));
    assert!(!model.add(loaded_signature(1)));
}

#[test]
fn bad_action_spurious_remove() {
    let mut model = PdfInkUndoRedoModel::new();
    assert!(!model.remove(stroke(1)));
    assert!(!model.remove(modeled(2)));
}

#[test]
fn bad_action_spurious_add_after_undo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(4)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert_eq!(id_vec(&commands.removes), vec![stroke(4)]);
    assert!(!model.add(stroke(1)));
}

#[test]
fn bad_action_spurious_finish_after_undo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(4)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert_eq!(id_vec(&commands.removes), vec![stroke(4)]);
    assert!(!model.finish());
}

#[test]
fn bad_action_spurious_remove_after_undo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(4)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert_eq!(id_vec(&commands.removes), vec![stroke(4)]);
    assert!(!model.remove(stroke(4)));
    assert!(!model.remove(modeled(9)));
}

#[test]
fn bad_action_remove_unknown_stroke_id() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1)]);
    assert_eq!(model.start(), Ok(None));
    assert!(!model.remove(stroke(3)));
}

#[test]
fn bad_action_remove_unknown_text_id() {
    let mut model = PdfInkUndoRedoModel::new();
    assert_eq!(model.start(), Ok(None));
    assert!(!model.remove(text(3)));
}

#[test]
fn bad_action_remove_unknown_signature_id() {
    let mut model = PdfInkUndoRedoModel::new();
    assert_eq!(model.start(), Ok(None));
    assert!(!model.remove(signature(3)));
}

#[test]
fn bad_action_remove_twice() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(0)]);
    assert_eq!(model.start(), Ok(None));
    assert!(model.remove(stroke(0)));
    assert!(!model.remove(stroke(0)));
    assert!(model.remove(modeled(0)));
    assert!(!model.remove(modeled(0)));
}

#[test]
fn bad_action_start_add_remove() {
    let mut model = PdfInkUndoRedoModel::new();
    assert!(model.start().is_ok());
    assert!(model.add(stroke(0)));
    assert!(!model.remove(stroke(0)));
}

#[test]
fn empty() {
    let mut model = PdfInkUndoRedoModel::new();
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert!(commands.removes.is_empty());
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert!(commands.removes.is_empty());
    let commands = model.redo();
    assert!(commands.adds.is_empty());
    assert!(commands.removes.is_empty());
    let commands = model.redo();
    assert!(commands.adds.is_empty());
    assert!(commands.removes.is_empty());
}

#[test]
fn empty_add() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert!(commands.removes.is_empty());
    let commands = model.redo();
    assert!(commands.adds.is_empty());
    assert!(commands.removes.is_empty());
}

#[test]
fn empty_remove() {
    let mut model = PdfInkUndoRedoModel::new();
    assert_eq!(model.start(), Ok(None));
    assert!(model.finish());
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert!(commands.removes.is_empty());
    let commands = model.redo();
    assert!(commands.adds.is_empty());
    assert!(commands.removes.is_empty());
}

#[test]
fn add_enforces_increasing_order() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1), stroke(2), stroke(3)]);
    assert_eq!(model.start(), Ok(None));
    // Cannot add ID that is already on the stack.
    assert!(!model.add(stroke(1)));
    assert!(!model.add(stroke(3)));
    // Can add larger IDs.
    assert!(model.add(stroke(97)));
    assert!(model.add(stroke(99)));
    // Cannot add IDs that are not strictly increasing.
    assert!(!model.add(stroke(99)));
    assert!(!model.add(stroke(98)));
    assert!(!model.add(stroke(1)));
}

#[test]
fn add_can_repeat_id_after_undo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1), stroke(2), stroke(3)]);
    do_add_commands_cycle(&mut model, &[stroke(97), stroke(98), stroke(99)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert_eq!(
        id_vec(&commands.removes),
        vec![stroke(97), stroke(98), stroke(99)]
    );
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert_eq!(
        id_vec(&commands.removes),
        vec![stroke(1), stroke(2), stroke(3)]
    );
    assert_eq!(model.start(), Ok(Some(stroke(1))));
    assert!(model.add(stroke(2)));
    assert!(model.add(stroke(98)));
}

#[test]
fn add_undo_redo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1), stroke(2), stroke(3)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert_eq!(
        id_vec(&commands.removes),
        vec![stroke(1), stroke(2), stroke(3)]
    );
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert!(commands.removes.is_empty());
    let commands = model.redo();
    assert!(commands.removes.is_empty());
    assert_eq!(
        id_vec(&commands.adds),
        vec![stroke(1), stroke(2), stroke(3)]
    );
    let commands = model.redo();
    assert!(commands.adds.is_empty());
    assert!(commands.removes.is_empty());
}

#[test]
fn add_add_remove_undo_redo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1), stroke(2), stroke(3)]);
    do_add_commands_cycle(&mut model, &[stroke(4)]);
    assert_eq!(model.start(), Ok(None));
    assert!(model.remove(stroke(1)));
    assert!(model.remove(stroke(4)));
    assert!(model.finish());
    let commands = model.undo();
    assert!(commands.removes.is_empty());
    assert_eq!(id_vec(&commands.adds), vec![stroke(1), stroke(4)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert_eq!(id_vec(&commands.removes), vec![stroke(4)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert_eq!(
        id_vec(&commands.removes),
        vec![stroke(1), stroke(2), stroke(3)]
    );
    let commands = model.redo();
    assert!(commands.removes.is_empty());
    assert_eq!(
        id_vec(&commands.adds),
        vec![stroke(1), stroke(2), stroke(3)]
    );
    let commands = model.redo();
    assert!(commands.removes.is_empty());
    assert_eq!(id_vec(&commands.adds), vec![stroke(4)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert_eq!(id_vec(&commands.removes), vec![stroke(4)]);
    let commands = model.redo();
    assert!(commands.removes.is_empty());
    assert_eq!(id_vec(&commands.adds), vec![stroke(4)]);
    let commands = model.redo();
    assert!(commands.adds.is_empty());
    assert_eq!(id_vec(&commands.removes), vec![stroke(1), stroke(4)]);
}

#[test]
fn add_add_undo_remove_undo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(5)]);
    do_add_commands_cycle(&mut model, &[stroke(6), stroke(8)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert_eq!(id_vec(&commands.removes), vec![stroke(6), stroke(8)]);
    assert_eq!(model.start(), Ok(Some(stroke(6))));
    assert!(model.remove(stroke(5)));
    assert!(model.finish());
    let commands = model.undo();
    assert!(commands.removes.is_empty());
    assert_eq!(id_vec(&commands.adds), vec![stroke(5)]);
}

#[test]
fn remove_shapes_undo_redo() {
    let mut model = PdfInkUndoRedoModel::new();
    assert_eq!(model.start(), Ok(None));
    assert!(model.remove(modeled(0)));
    assert!(model.remove(modeled(1)));
    assert!(model.finish());
    let commands = model.undo();
    assert!(commands.removes.is_empty());
    assert_eq!(id_vec(&commands.adds), vec![modeled(0), modeled(1)]);
    let commands = model.redo();
    assert!(commands.adds.is_empty());
    assert_eq!(id_vec(&commands.removes), vec![modeled(0), modeled(1)]);
}

#[test]
fn add_add_remove_strokes_and_shapes_undo_redo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(5)]);
    do_add_commands_cycle(&mut model, &[stroke(6), stroke(8)]);
    assert_eq!(model.start(), Ok(None));
    assert!(model.remove(modeled(0)));
    assert!(model.remove(stroke(6)));
    assert!(model.remove(modeled(1)));
    assert!(model.finish());
    let commands = model.undo();
    assert!(commands.removes.is_empty());
    assert_eq!(
        id_vec(&commands.adds),
        vec![modeled(0), modeled(1), stroke(6)]
    );
    let commands = model.redo();
    assert!(commands.adds.is_empty());
    assert_eq!(
        id_vec(&commands.removes),
        vec![modeled(0), modeled(1), stroke(6)]
    );
}

#[test]
fn add_remove_add_undo_undo_start() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1)]);
    assert!(model.start().is_ok());
    assert!(model.remove(stroke(1)));
    assert!(model.finish());
    do_add_commands_cycle(&mut model, &[stroke(2)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert!(!commands.removes.is_empty());
    let commands = model.undo();
    assert!(commands.removes.is_empty());
    assert!(!commands.adds.is_empty());
    // Discarded commands should be Remove(1), Add(2). The lowest discarded stroke
    // ID is 2.
    assert_eq!(model.start(), Ok(Some(stroke(2))));
}

#[test]
fn add_undo_stroke_text_and_signature() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(0)]);
    do_add_commands_cycle(&mut model, &[text(1)]);
    do_add_commands_cycle(&mut model, &[signature(2)]);
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert!(!commands.removes.is_empty());
    assert_eq!(model.start(), Ok(Some(signature(2))));
    assert!(model.finish());
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert!(!commands.removes.is_empty());
    assert_eq!(model.start(), Ok(Some(text(1))));
    assert!(model.finish());
    let commands = model.undo();
    assert!(commands.adds.is_empty());
    assert!(!commands.removes.is_empty());
    assert_eq!(model.start(), Ok(Some(stroke(0))));
}

#[test]
fn add_remove_all_types_undo_redo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(5)]);
    do_add_commands_cycle(&mut model, &[text(6)]);
    do_add_commands_cycle(&mut model, &[signature(7)]);
    assert_eq!(model.start(), Ok(None));
    assert!(model.remove(modeled(5)));
    assert!(model.remove(stroke(5)));
    assert!(model.remove(loaded_text(6)));
    assert!(model.remove(text(6)));
    assert!(model.remove(loaded_signature(7)));
    assert!(model.remove(signature(7)));
    assert!(model.finish());
    let commands = model.undo();
    assert!(commands.removes.is_empty());
    assert_eq!(
        id_vec(&commands.adds),
        vec![
            stroke(5),
            modeled(5),
            text(6),
            loaded_text(6),
            signature(7),
            loaded_signature(7),
        ]
    );
    let commands = model.redo();
    assert!(commands.adds.is_empty());
    assert_eq!(
        id_vec(&commands.removes),
        vec![
            stroke(5),
            modeled(5),
            text(6),
            loaded_text(6),
            signature(7),
            loaded_signature(7),
        ]
    );
}

#[test]
fn edit_text_undo_redo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[text(0)]);
    // "Edit" the text by removing the initial text ID and adding a new text ID.
    assert!(model.start().is_ok());
    assert!(model.remove(text(0)));
    assert!(model.add(text(1)));
    assert!(model.finish());
    let commands = model.undo();
    assert_eq!(id_vec(&commands.adds), vec![text(0)]);
    assert_eq!(id_vec(&commands.removes), vec![text(1)]);
    let commands = model.redo();
    assert_eq!(id_vec(&commands.adds), vec![text(1)]);
    assert_eq!(id_vec(&commands.removes), vec![text(0)]);
}

#[test]
fn edit_signature_undo_redo() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[signature(0)]);
    // "Edit" the signature by removing the initial signature ID and adding a new
    // signature ID.
    assert!(model.start().is_ok());
    assert!(model.remove(signature(0)));
    assert!(model.add(signature(1)));
    assert!(model.finish());
    let commands = model.undo();
    assert_eq!(id_vec(&commands.adds), vec![signature(0)]);
    assert_eq!(id_vec(&commands.removes), vec![signature(1)]);
    let commands = model.redo();
    assert_eq!(id_vec(&commands.adds), vec![signature(1)]);
    assert_eq!(id_vec(&commands.removes), vec![signature(0)]);
}

#[test]
fn get_undo_text_id_and_redo_ink_text_id() {
    let mut model = PdfInkUndoRedoModel::new();
    // Add T1.
    do_add_commands_cycle(&mut model, &[text(1)]);
    assert_eq!(model.get_undo_text_id(), None);
    assert_eq!(model.get_redo_ink_text_id(), None);
    model.undo();
    assert_eq!(model.get_undo_text_id(), None);
    assert_eq!(model.get_redo_ink_text_id(), Some(InkTextId::new(1)));
    model.redo();
    assert_eq!(model.get_undo_text_id(), None);
    assert_eq!(model.get_redo_ink_text_id(), None);
    // "Edit" T1 to T2.
    assert!(model.start().is_ok());
    assert!(model.remove(text(1)));
    assert!(model.add(text(2)));
    assert!(model.finish());
    assert_eq!(
        model.get_undo_text_id(),
        Some(TextId::InkText(InkTextId::new(1)))
    );
    assert_eq!(model.get_redo_ink_text_id(), None);
    model.undo();
    assert_eq!(model.get_undo_text_id(), None);
    assert_eq!(model.get_redo_ink_text_id(), Some(InkTextId::new(2)));
}

#[test]
fn get_undo_redo_text_id_with_loaded_text() {
    let mut model = PdfInkUndoRedoModel::new();
    // Remove loaded text ID 1.
    assert_eq!(model.start(), Ok(None));
    assert!(model.remove(loaded_text(1)));
    assert!(model.finish());
    assert_eq!(
        model.get_undo_text_id(),
        Some(TextId::InkLoadedText(InkLoadedTextId::new(1)))
    );
    model.undo();
    assert_eq!(model.get_undo_text_id(), None);
    model.redo();
    assert_eq!(
        model.get_undo_text_id(),
        Some(TextId::InkLoadedText(InkLoadedTextId::new(1)))
    );
}

#[test]
fn bad_get_undo_text_id_empty_stack() {
    let model = PdfInkUndoRedoModel::new();
    assert_eq!(model.get_undo_text_id(), None);
}

#[test]
fn bad_get_undo_text_id_at_bottom_of_stack() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[text(1)]);
    model.undo();
    assert_eq!(model.get_undo_text_id(), None);
}

#[test]
fn bad_get_undo_text_id_nothing_removed() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[text(1)]);
    model.undo();
    model.redo();
    assert_eq!(model.get_undo_text_id(), None);
}

#[test]
fn bad_get_undo_text_id_too_many_items_removed() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[text(1)]);
    do_add_commands_cycle(&mut model, &[text(2)]);
    assert!(model.start().is_ok());
    assert!(model.remove(text(1)));
    assert!(model.remove(text(2)));
    assert!(model.finish());
    assert_eq!(model.get_undo_text_id(), None);
}

#[test]
fn bad_get_undo_text_id_too_many_items_added() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[text(10)]);
    assert!(model.start().is_ok());
    assert!(model.remove(text(10)));
    assert!(model.add(text(11)));
    assert!(model.add(text(12)));
    assert!(model.finish());
    assert_eq!(model.get_undo_text_id(), None);
}

#[test]
fn bad_get_undo_text_id_non_text() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1)]);
    assert!(model.start().is_ok());
    assert!(model.remove(stroke(1)));
    assert!(model.finish());
    assert_eq!(model.get_undo_text_id(), None);
}

#[test]
fn bad_get_redo_ink_text_id_empty_stack() {
    let model = PdfInkUndoRedoModel::new();
    assert_eq!(model.get_redo_ink_text_id(), None);
}

#[test]
fn bad_get_redo_ink_text_id_at_top_of_stack() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[text(1)]);
    assert_eq!(model.get_redo_ink_text_id(), None);
}

#[test]
fn bad_get_redo_ink_text_id_nothing_added() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1)]);
    assert!(model.start().is_ok());
    assert!(model.remove(stroke(1)));
    assert!(model.finish());
    model.undo();
    assert_eq!(model.get_redo_ink_text_id(), None);
}

#[test]
fn bad_get_redo_ink_text_id_too_many_items_added() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[text(1), text(2)]);
    model.undo();
    assert_eq!(model.get_redo_ink_text_id(), None);
}

#[test]
fn bad_get_redo_ink_text_id_too_many_items_removed() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[text(1), text(2)]);
    assert!(model.start().is_ok());
    assert!(model.remove(text(1)));
    assert!(model.remove(text(2)));
    assert!(model.add(text(3)));
    assert!(model.finish());
    model.undo();
    assert_eq!(model.get_redo_ink_text_id(), None);
}

#[test]
fn bad_get_redo_ink_text_id_non_text() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1)]);
    model.undo();
    assert_eq!(model.get_redo_ink_text_id(), None);
}

#[test]
fn get_undo_signature_id_and_redo_ink_signature_id() {
    let mut model = PdfInkUndoRedoModel::new();
    // Add S1.
    do_add_commands_cycle(&mut model, &[signature(1)]);
    assert_eq!(model.get_undo_signature_id(), None);
    assert_eq!(model.get_redo_ink_signature_id(), None);
    model.undo();
    assert_eq!(model.get_undo_signature_id(), None);
    assert_eq!(
        model.get_redo_ink_signature_id(),
        Some(InkSignatureId::new(1))
    );
    model.redo();
    assert_eq!(model.get_undo_signature_id(), None);
    assert_eq!(model.get_redo_ink_signature_id(), None);
    // "Edit" S1 to S2.
    assert!(model.start().is_ok());
    assert!(model.remove(signature(1)));
    assert!(model.add(signature(2)));
    assert!(model.finish());
    assert_eq!(
        model.get_undo_signature_id(),
        Some(SignatureId::InkSignature(InkSignatureId::new(1)))
    );
    assert_eq!(model.get_redo_ink_signature_id(), None);
    model.undo();
    assert_eq!(model.get_undo_signature_id(), None);
    assert_eq!(
        model.get_redo_ink_signature_id(),
        Some(InkSignatureId::new(2))
    );
}

#[test]
fn get_undo_redo_signature_id_with_loaded_signature() {
    let mut model = PdfInkUndoRedoModel::new();
    // Remove loaded signature ID 1.
    assert_eq!(model.start(), Ok(None));
    assert!(model.remove(loaded_signature(1)));
    assert!(model.finish());
    assert_eq!(
        model.get_undo_signature_id(),
        Some(SignatureId::InkLoadedSignature(InkLoadedSignatureId::new(
            1
        )))
    );
    model.undo();
    assert_eq!(model.get_undo_signature_id(), None);
    model.redo();
    assert_eq!(
        model.get_undo_signature_id(),
        Some(SignatureId::InkLoadedSignature(InkLoadedSignatureId::new(
            1
        )))
    );
}

#[test]
fn bad_get_undo_signature_id_empty_stack() {
    let model = PdfInkUndoRedoModel::new();
    assert_eq!(model.get_undo_signature_id(), None);
}

#[test]
fn bad_get_undo_signature_id_at_bottom_of_stack() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[signature(1)]);
    model.undo();
    assert_eq!(model.get_undo_signature_id(), None);
}

#[test]
fn bad_get_undo_signature_id_nothing_removed() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[signature(1)]);
    model.undo();
    model.redo();
    assert_eq!(model.get_undo_signature_id(), None);
}

#[test]
fn bad_get_undo_signature_id_too_many_items_removed() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[signature(1)]);
    do_add_commands_cycle(&mut model, &[signature(2)]);
    assert!(model.start().is_ok());
    assert!(model.remove(signature(1)));
    assert!(model.remove(signature(2)));
    assert!(model.finish());
    assert_eq!(model.get_undo_signature_id(), None);
}

#[test]
fn bad_get_undo_signature_id_too_many_items_added() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[signature(10)]);
    assert!(model.start().is_ok());
    assert!(model.remove(signature(10)));
    assert!(model.add(signature(11)));
    assert!(model.add(signature(12)));
    assert!(model.finish());
    assert_eq!(model.get_undo_signature_id(), None);
}

#[test]
fn bad_get_undo_signature_id_non_signature() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1)]);
    assert!(model.start().is_ok());
    assert!(model.remove(stroke(1)));
    assert!(model.finish());
    assert_eq!(model.get_undo_signature_id(), None);
}

#[test]
fn bad_get_redo_ink_signature_id_empty_stack() {
    let model = PdfInkUndoRedoModel::new();
    assert_eq!(model.get_redo_ink_signature_id(), None);
}

#[test]
fn bad_get_redo_ink_signature_id_at_top_of_stack() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[signature(1)]);
    assert_eq!(model.get_redo_ink_signature_id(), None);
}

#[test]
fn bad_get_redo_ink_signature_id_nothing_added() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1)]);
    assert!(model.start().is_ok());
    assert!(model.remove(stroke(1)));
    assert!(model.finish());
    model.undo();
    assert_eq!(model.get_redo_ink_signature_id(), None);
}

#[test]
fn bad_get_redo_ink_signature_id_too_many_items_added() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[signature(1), signature(2)]);
    model.undo();
    assert_eq!(model.get_redo_ink_signature_id(), None);
}

#[test]
fn bad_get_redo_ink_signature_id_too_many_items_removed() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[signature(1), signature(2)]);
    assert!(model.start().is_ok());
    assert!(model.remove(signature(1)));
    assert!(model.remove(signature(2)));
    assert!(model.add(signature(3)));
    assert!(model.finish());
    model.undo();
    assert_eq!(model.get_redo_ink_signature_id(), None);
}

#[test]
fn bad_get_redo_ink_signature_id_non_signature() {
    let mut model = PdfInkUndoRedoModel::new();
    do_add_commands_cycle(&mut model, &[stroke(1)]);
    model.undo();
    assert_eq!(model.get_redo_ink_signature_id(), None);
}

#[test]
fn stress() {
    // The C++ test uses 10000 cycles in optimized builds and 1000 in debug
    // builds. Each add and remove checks every commands element of the stack,
    // so the run time is quadratic in the number of cycles.
    const CYCLES: usize = if cfg!(debug_assertions) { 1000 } else { 10000 };

    let mut model = PdfInkUndoRedoModel::new();
    let mut id = 0usize;
    for _ in 0..CYCLES {
        do_add_commands_cycle(&mut model, &[stroke(id), stroke(id + 1)]);
        id += 2;
    }
    assert_eq!(id, 2 * CYCLES);
    for _ in 0..CYCLES {
        assert_eq!(model.start(), Ok(None));
        id -= 1;
        assert!(model.remove(stroke(id)));
        id -= 1;
        assert!(model.remove(stroke(id)));
        assert!(model.finish());
    }
    assert_eq!(id, 0);
    for _ in 0..CYCLES {
        let commands: Commands = model.undo();
        assert!(commands.removes.is_empty());
        assert_eq!(id_vec(&commands.adds), vec![stroke(id), stroke(id + 1)]);
        id += 2;
    }
    assert_eq!(id, 2 * CYCLES);
    for _ in 0..CYCLES {
        id -= 2;
        let commands = model.undo();
        assert!(commands.adds.is_empty());
        assert_eq!(id_vec(&commands.removes), vec![stroke(id), stroke(id + 1)]);
    }
    assert_eq!(model.start(), Ok(Some(stroke(0))));
    assert!(model.add(stroke(0)));
    assert!(model.finish());
}
