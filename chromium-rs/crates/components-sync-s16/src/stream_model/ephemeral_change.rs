// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/stream_model/ephemeral_change.{h,cc}`.

use chromium_proto::components::feed::core::proto::v2::store::DataOperation;
use components_omnibox_s3::feature_tree::{FeatureTree, IdGenerator};
use components_signin_s6::types::{EphemeralChangeId, EphemeralChangeIdClass};

/// `stream_model::EphemeralChange`: a sequence of data operations that may be
/// reverted.
#[derive(Debug)]
pub struct EphemeralChange {
    id: EphemeralChangeId,
    operations: Vec<DataOperation>,
}

impl EphemeralChange {
    pub fn new(id: EphemeralChangeId, operations: Vec<DataOperation>) -> Self {
        Self { id, operations }
    }

    pub fn id(&self) -> EphemeralChangeId {
        self.id
    }

    pub fn get_operations(&self) -> &[DataOperation] {
        &self.operations
    }

    pub fn get_operations_mut(&mut self) -> &mut Vec<DataOperation> {
        &mut self.operations
    }

    /// Gives the operations to the caller, as the C++ copies them out before
    /// committing the change.
    pub fn into_operations(self) -> Vec<DataOperation> {
        self.operations
    }
}

/// `stream_model::EphemeralChangeList`: a list of `EphemeralChange` objects.
#[derive(Default)]
pub struct EphemeralChangeList {
    id_generator: IdGenerator<EphemeralChangeIdClass>,
    change_list: Vec<EphemeralChange>,
}

impl EphemeralChangeList {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_change_list(&self) -> &[EphemeralChange] {
        &self.change_list
    }

    /// `Find`: the change with `id`, if there is one.
    pub fn find(&mut self, id: EphemeralChangeId) -> Option<&mut EphemeralChange> {
        self.change_list.iter_mut().find(|change| change.id() == id)
    }

    /// `AddEphemeralChange`: appends a change with a new id and returns it.
    pub fn add_ephemeral_change(&mut self, operations: Vec<DataOperation>) -> &mut EphemeralChange {
        let id = self.id_generator.generate_next_id();
        self.change_list.push(EphemeralChange::new(id, operations));
        // The entry was pushed just above, so the list is not empty.
        let last = self.change_list.len() - 1;
        &mut self.change_list[last]
    }

    /// `Remove`: takes the change with `id` out of the list. Returns `None` if
    /// there is no such change.
    pub fn remove(&mut self, id: EphemeralChangeId) -> Option<EphemeralChange> {
        let index = self
            .change_list
            .iter()
            .position(|change| change.id() == id)?;
        Some(self.change_list.remove(index))
    }
}

/// `ApplyEphemeralChanges`: returns a new `FeatureTree` made by applying
/// `changes` to `tree`.
pub fn apply_ephemeral_changes(
    tree: &FeatureTree,
    changes: &EphemeralChangeList,
) -> Box<FeatureTree> {
    let mut tree_with_changes = Box::new(FeatureTree::from_base(tree));
    for change in changes.get_change_list() {
        for operation in change.get_operations() {
            if operation.has_structure() {
                tree_with_changes.apply_stream_structure(operation.structure());
            }
            if operation.has_content() {
                tree_with_changes.copy_and_add_content(operation.content());
            }
        }
    }
    tree_with_changes
}
