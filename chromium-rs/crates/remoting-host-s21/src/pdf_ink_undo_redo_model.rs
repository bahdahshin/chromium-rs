// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_ink_undo_redo_model.h` and
//! `pdf/pdf_ink_undo_redo_model.cc`.
//!
//! The C++ `static_assert` that `ENABLE_PDF_INK2` is set is a build-time
//! condition of the C++ build. This port has no build flag.
//!
//! `IdSet` is a `std::set<IdType, IdTypeComparator>`. Its elements are ordered
//! by value first and then by alternative. The ordering is in [`OrderedId`].

use std::cmp::Ordering;
use std::collections::BTreeSet;

use ui_webui_s1::pdf_ink_ids::{
    get_id_type_value, IdType, IdTypeComparator, InkSignatureId, InkTextId, SignatureId, TextId,
};

/// An ID that sorts like `IdTypeComparator`: by value, then by alternative.
///
/// Two IDs are equal exactly when they are the same alternative with the same
/// value, so `Eq` is the same as `PartialEq` of [`IdType`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrderedId(pub IdType);

impl Ord for OrderedId {
    fn cmp(&self, other: &Self) -> Ordering {
        IdTypeComparator.compare(&self.0, &other.0)
    }
}

impl PartialOrd for OrderedId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `PdfInkUndoRedoModel::IdSet`.
pub type IdSet = BTreeSet<OrderedId>;

/// A set of add and remove commands. The IDs of the two sets are unique within
/// each set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commands {
    /// The IDs to add.
    pub adds: IdSet,
    /// The IDs to remove.
    pub removes: IdSet,
}

/// The error of [`PdfInkUndoRedoModel::start`]. It is `std::monostate` in the
/// C++, and it is returned when the requirements of the call are not met.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Monostate;

/// Records and replays ink annotation commands for undo and redo.
#[derive(Debug, Default)]
pub struct PdfInkUndoRedoModel {
    // Invariants:
    // (1) IDs used in `Commands::adds` are unique among all `Commands::adds`
    //     elements.
    // (2) IDs in `Commands::adds` must not exist in any `Commands::removes`.
    // (3) IDs used in `Commands::removes` are unique among all
    //     `Commands::removes` elements.
    // (4) IDs added to a `Commands::removes` must exist in the `Commands::adds`
    //     set of a different `Commands` in the stack.
    //     Exception: `InkModeledShapeId`, `InkLoadedTextId`, and
    //     `InkLoadedSignatureId` because they represent pre-existing annotations
    //     loaded from the PDF.
    // (5) `Commands::adds` only contains `InkStrokeId`, `InkTextId`, and
    //     `InkSignatureId` elements here. The reason `Commands::adds` can hold
    //     `InkModeledShapeId`, `InkLoadedTextId`, and `InkLoadedSignatureId` is
    //     to undo their removal, where the caller needs to know they need to draw
    //     the shape or restore the text/signature annotation.
    commands_stack: Vec<Commands>,
    // Invariants:
    // (6) Always less than or equal to the size of `commands_stack`.
    //     When `has_started` is true, it is strictly less than the size.
    stack_position: usize,
    // Whether a recording session is currently in progress.
    has_started: bool,
}

/// `IsAllowedInCommandsStack`.
fn is_allowed_in_commands_stack(id: IdType) -> bool {
    matches!(
        id,
        IdType::InkStroke(_) | IdType::InkText(_) | IdType::InkSignature(_)
    )
}

impl PdfInkUndoRedoModel {
    /// Creates an empty model.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts recording commands. If the current commands stack position is not
    /// at the top of the stack, then this discards all entries from the current
    /// position to the top of the stack. Returns the lowest annotation ID among
    /// added elements to discard, or `None` if there is none. Since IDs are
    /// added in increasing order, all elements with the same ID or larger IDs
    /// can be discarded. This never returns an `InkModeledShapeId`, which is
    /// preexisting and cannot be discarded.
    ///
    /// Must be called before `add()` or `remove()`. Must not be called while an
    /// operation has already started.
    ///
    /// Returns `Err(Monostate)` if a recording session is already in progress.
    pub fn start(&mut self) -> Result<Option<IdType>, Monostate> {
        if self.has_started {
            return Err(Monostate);
        }
        let mut lowest_discard = None;
        if self.stack_position < self.commands_stack.len() {
            // Find the lowest add command to discard.
            lowest_discard = self
                .commands_stack
                .iter()
                .skip(self.stack_position)
                .find_map(|commands| commands.adds.first().map(|id| id.0));
            // Discard rest of stack.
            self.commands_stack.truncate(self.stack_position);
        }
        self.commands_stack.push(Commands::default());
        self.has_started = true;
        Ok(lowest_discard)
    }

    /// Records adding an annotation identified by `id`.
    ///
    /// Must be called between `start()` and `finish()`. Callers must ensure that
    /// the IDs added are in increasing order. `id` must not be on the commands
    /// stack, and it must not be an `InkModeledShapeId`.
    ///
    /// Returns false if any requirement is not met.
    ///
    /// # Panics
    ///
    /// Panics if an ID that is being added is in a `removes` set of the stack
    /// (invariant 2), which the C++ `CHECK` forbids.
    #[must_use]
    pub fn add(&mut self, id: IdType) -> bool {
        if !self.has_started {
            return false;
        }
        assert!(!self.commands_stack.is_empty());
        if !is_allowed_in_commands_stack(id) {
            return false; // Failed invariant 5.
        }
        // Check the last add in the commands stack to ensure IDs are added in
        // strictly increasing order.
        for commands in self.commands_stack.iter().rev() {
            if let Some(last) = commands.adds.last() {
                // Checking the last ID in the set is sufficient because IDs are
                // added in strictly increasing order. The values are compared,
                // not the alternatives.
                if get_id_type_value(&id) <= get_id_type_value(&last.0) {
                    return false;
                }
                break;
            }
        }
        // Invariant 2 holds if invariant 4 holds.
        assert!(!self.has_id_in_remove_commands(id));
        if let Some(back) = self.commands_stack.last_mut() {
            back.adds.insert(OrderedId(id));
        }
        true
    }

    /// Records erasing an annotation identified by `id`.
    ///
    /// Must be called between `start()` and `finish()`. `id` must not be in any
    /// `removes` set on the commands stack, and it must not be in the `adds` set
    /// of the active commands. If `id` is for a newly created annotation, it must
    /// be in an `adds` set on the commands stack.
    ///
    /// If the caller passes in invalid values, the model gives them back during
    /// undo and redo.
    ///
    /// Returns false if any requirement is not met.
    #[must_use]
    pub fn remove(&mut self, id: IdType) -> bool {
        if !self.has_started {
            return false;
        }
        assert!(!self.commands_stack.is_empty());
        if self.has_id_in_remove_commands(id) {
            return false; // Failed invariant 3.
        }
        if is_allowed_in_commands_stack(id) && !self.has_id_in_previous_add_commands(id) {
            return false; // Failed invariant 4.
        }
        if let Some(back) = self.commands_stack.last_mut() {
            back.removes.insert(OrderedId(id));
        }
        true
    }

    /// Finishes recording commands and pushes a new element onto the stack. Must
    /// be called after `start()`.
    ///
    /// Returns false if no recording session is in progress.
    #[must_use]
    pub fn finish(&mut self) -> bool {
        if !self.has_started {
            return false;
        }
        assert!(!self.commands_stack.is_empty());
        self.has_started = false;
        let recorded_something = self
            .commands_stack
            .last()
            .is_some_and(|commands| !commands.adds.is_empty() || !commands.removes.is_empty());
        if recorded_something {
            self.stack_position += 1;
        } else {
            self.commands_stack.pop();
        }
        true
    }

    /// Returns the text ID to use when creating or restoring a text annotation to
    /// satisfy an undo request.
    pub fn get_undo_text_id(&self) -> Option<TextId> {
        match self.get_undo_id()? {
            IdType::InkText(id) => Some(TextId::InkText(id)),
            IdType::InkLoadedText(id) => Some(TextId::InkLoadedText(id)),
            _ => None,
        }
    }

    /// Returns the text ID to use when creating or restoring a text annotation to
    /// satisfy a redo request.
    ///
    /// Only `InkTextId` is returned, because `InkLoadedTextId` is never added to
    /// `adds` on the commands stack.
    pub fn get_redo_ink_text_id(&self) -> Option<InkTextId> {
        match self.get_redo_id()? {
            IdType::InkText(id) => Some(id),
            _ => None,
        }
    }

    /// Returns the signature ID to use when creating or restoring a signature
    /// annotation to satisfy an undo request.
    pub fn get_undo_signature_id(&self) -> Option<SignatureId> {
        match self.get_undo_id()? {
            IdType::InkSignature(id) => Some(SignatureId::InkSignature(id)),
            IdType::InkLoadedSignature(id) => Some(SignatureId::InkLoadedSignature(id)),
            _ => None,
        }
    }

    /// Returns the signature ID to use when creating or restoring a signature
    /// annotation to satisfy a redo request.
    ///
    /// Only `InkSignatureId` is returned, because `InkLoadedSignatureId` is never
    /// added to `adds` on the commands stack.
    pub fn get_redo_ink_signature_id(&self) -> Option<InkSignatureId> {
        match self.get_redo_id()? {
            IdType::InkSignature(id) => Some(id),
            _ => None,
        }
    }

    /// Returns the commands that need to be applied to satisfy an undo request,
    /// and moves the position in the commands stack without modifying the
    /// commands themselves.
    ///
    /// Returns empty commands while adding or removing, or at the bottom of the
    /// stack.
    pub fn undo(&mut self) -> Commands {
        if self.has_started || self.stack_position == 0 {
            // Cannot undo while adding/removing or at the bottom of the stack.
            return Commands::default();
        }
        assert!(!self.commands_stack.is_empty());
        // Result is the reverse of the recorded commands.
        self.stack_position -= 1;
        let Some(recorded) = self.commands_stack.get(self.stack_position) else {
            // Invariant 6 keeps the position inside the stack.
            return Commands::default();
        };
        Commands {
            adds: recorded.removes.clone(),
            removes: recorded.adds.clone(),
        }
    }

    /// Returns the commands that need to be applied to satisfy a redo request,
    /// and moves the position in the commands stack without modifying the
    /// commands themselves.
    ///
    /// Returns empty commands while adding or removing, or at the top of the
    /// stack.
    pub fn redo(&mut self) -> Commands {
        if self.has_started || self.stack_position == self.commands_stack.len() {
            // Cannot redo while adding/removing or at the top of the stack.
            return Commands::default();
        }
        assert!(!self.commands_stack.is_empty());
        // Result is the recorded commands as-is.
        let Some(recorded) = self.commands_stack.get(self.stack_position) else {
            // Invariant 6 keeps the position inside the stack.
            return Commands::default();
        };
        let result = recorded.clone();
        self.stack_position += 1;
        result
    }

    /// The single ID that the last undo command removes, if the command has
    /// exactly one ID in `removes` and at most one in `adds`.
    ///
    /// This is `GetUndoId<T, LoadedT>` of the C++, which checks the sizes the
    /// same way for every pair of alternatives. The callers check the
    /// alternative.
    fn get_undo_id(&self) -> Option<IdType> {
        if self.stack_position == 0 {
            return None;
        }
        let recorded = self.commands_stack.get(self.stack_position - 1)?;
        if recorded.removes.len() != 1 || recorded.adds.len() > 1 {
            return None;
        }
        recorded.removes.first().map(|id| id.0)
    }

    /// The single ID that the next redo command adds, if the command has exactly
    /// one ID in `adds` and at most one in `removes`.
    ///
    /// This is `GetRedoId<T>` of the C++. The callers check the alternative.
    fn get_redo_id(&self) -> Option<IdType> {
        let recorded = self.commands_stack.get(self.stack_position)?;
        if recorded.adds.len() != 1 || recorded.removes.len() > 1 {
            return None;
        }
        recorded.adds.first().map(|id| id.0)
    }

    /// Whether `id` is in the `adds` of a commands element before the active one.
    fn has_id_in_previous_add_commands(&self, id: IdType) -> bool {
        let Some((active, previous)) = self.commands_stack.split_last() else {
            return false;
        };
        if active.adds.contains(&OrderedId(id)) {
            // Fails invariant 4. The ID must exist in a different `Commands` in the
            // stack, so it cannot be in the currently active one.
            return false;
        }
        previous
            .iter()
            .any(|commands| commands.adds.contains(&OrderedId(id)))
    }

    /// Whether `id` is in the `removes` of any commands element on the stack.
    fn has_id_in_remove_commands(&self, id: IdType) -> bool {
        self.commands_stack
            .iter()
            .any(|commands| commands.removes.contains(&OrderedId(id)))
    }
}

#[cfg(test)]
mod tests;
