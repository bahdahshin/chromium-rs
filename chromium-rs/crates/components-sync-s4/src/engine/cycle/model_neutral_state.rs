// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cycle/model_neutral_state.h` and `.cc`.

use components_sync_base_2::DataTypeSet;
use components_sync_s2::engine::syncer_error::{SyncerError, SyncerErrorType};

/// Grouping of all state that applies to all data types. Some components of
/// the global grouping can implement finer grained scope control, but the top
/// level entity is still a singleton with respect to data types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelNeutralState {
    /// The set of types for which non-deletion updates were returned from the
    /// server.
    pub updated_types: DataTypeSet,
    pub num_successful_commits: i32,
    /// This is needed for monitoring extensions activity.
    pub num_successful_bookmark_commits: i32,
    /// Download event counters.
    pub num_updates_downloaded_total: i32,
    pub num_tombstone_updates_downloaded_total: i32,
    /// Update application and conflicts.
    pub num_server_conflicts: i32,
    /// The most recent results of GetKey, PostCommit and GetUpdates commands.
    pub last_get_key_failed: bool,
    pub last_download_updates_result: SyncerError,
    pub commit_result: SyncerError,
    /// Set to true by PostCommitMessageCommand if any commits were successful.
    pub items_committed: bool,
}

impl Default for ModelNeutralState {
    fn default() -> Self {
        Self {
            updated_types: DataTypeSet::default(),
            num_successful_commits: 0,
            num_successful_bookmark_commits: 0,
            num_updates_downloaded_total: 0,
            num_tombstone_updates_downloaded_total: 0,
            num_server_conflicts: 0,
            last_get_key_failed: false,
            last_download_updates_result: SyncerError::success(),
            commit_result: SyncerError::success(),
            items_committed: false,
        }
    }
}

/// Returns true if an error was recorded: a failed GetKey, or a download or
/// commit result that is not success.
pub fn has_syncer_error(state: &ModelNeutralState) -> bool {
    state.last_get_key_failed
        || state.last_download_updates_result.type_() != SyncerErrorType::Success
        || state.commit_result.type_() != SyncerErrorType::Success
}
