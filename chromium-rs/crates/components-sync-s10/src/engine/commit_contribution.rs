// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/commit_contribution.h`.

use chromium_proto::components::sync::protocol::sync::{
    ClientToServerMessage, ClientToServerResponse,
};
use components_sync_s2::engine::syncer_error::SyncerError;
use components_sync_s4::engine::cycle::status_controller::StatusController;
use components_sync_s7::engine::commit_and_get_updates_types::SyncCommitError;

/// `CommitContribution`: the entries that one data type adds to a commit
/// request, and what happens to them when the response arrives.
pub trait CommitContribution {
    /// Serializes this contribution's entries to the commit request `msg`.
    ///
    /// Not const: it may update state that is used when the response is
    /// processed. Should not be called more than once.
    fn add_to_commit_message(&mut self, msg: &mut ClientToServerMessage);

    /// Updates this contribution in accordance with `response`.
    ///
    /// Not valid unless `add_to_commit_message` was called earlier. Should not
    /// be called more than once.
    fn process_commit_response(
        &mut self,
        response: &ClientToServerResponse,
        status: &mut StatusController,
    ) -> SyncerError;

    /// Called when there is an error during commit and there is no proper
    /// response to process. May be called only if `process_commit_response`
    /// was never called.
    fn process_commit_failure(&mut self, commit_error: SyncCommitError);

    /// The number of entries included in this contribution.
    fn get_num_entries(&self) -> usize;

    /// The post-encryption size in bytes of the `EntitySpecifics` included in
    /// this contribution, the sum of their serialized sizes.
    fn get_post_encryption_specifics_byte_size(&self) -> usize;

    /// Whether the contributor has additional local changes that were not
    /// included because of the batch limits.
    fn has_more_local_changes(&self) -> bool;
}
