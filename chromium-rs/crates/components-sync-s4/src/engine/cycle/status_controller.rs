// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cycle/status_controller.h` and `.cc`.

use chromium_base::time::{Clock, Time};
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s2::engine::syncer_error::SyncerError;

use super::model_neutral_state::ModelNeutralState;
use crate::clock::SystemClock;

/// `StatusController` handles all counter and status related number crunching
/// and state tracking on behalf of a sync cycle.
///
/// This object contains only global state. None of its members are per model
/// type counters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusController {
    model_neutral: ModelNeutralState,
    /// The time the last sync cycle began.
    sync_start_time: Time,
    /// If a poll was performed, the time it finished. Not set if no poll was
    /// performed.
    poll_finish_time: Time,
}

impl StatusController {
    /// Creates a status with no state recorded.
    pub fn new() -> Self {
        Self::default()
    }

    /// The types which had non-deletion updates in the GetUpdates during the
    /// last sync cycle.
    pub fn get_updated_types(&self) -> DataTypeSet {
        self.model_neutral.updated_types
    }

    pub fn add_updated_type(&mut self, data_type: DataType) {
        self.model_neutral.updated_types.put(data_type);
    }

    pub fn clear_updated_types(&mut self) {
        self.model_neutral.updated_types = DataTypeSet::new();
    }

    /// Various conflict counters.
    pub fn num_server_conflicts(&self) -> i32 {
        self.model_neutral.num_server_conflicts
    }

    /// The time at which we started the most recent sync cycle.
    pub fn sync_start_time(&self) -> Time {
        self.sync_start_time
    }

    /// If a poll was performed in this cycle, the time at which it finished.
    /// Not set if no poll was performed.
    pub fn poll_finish_time(&self) -> Time {
        self.poll_finish_time
    }

    pub fn model_neutral_state(&self) -> &ModelNeutralState {
        &self.model_neutral
    }

    pub fn last_get_key_failed(&self) -> bool {
        self.model_neutral.last_get_key_failed
    }

    /// Download counters. The counts saturate instead of overflowing.
    pub fn increment_num_updates_downloaded_by(&mut self, value: i32) {
        let total = &mut self.model_neutral.num_updates_downloaded_total;
        *total = total.saturating_add(value);
    }

    pub fn increment_num_tombstone_updates_downloaded_by(&mut self, value: i32) {
        let total = &mut self.model_neutral.num_tombstone_updates_downloaded_total;
        *total = total.saturating_add(value);
    }

    /// Update application and conflict resolution counters.
    pub fn increment_num_server_conflicts(&mut self) {
        self.model_neutral.num_server_conflicts =
            self.model_neutral.num_server_conflicts.saturating_add(1);
    }

    /// Commit counters.
    pub fn increment_num_successful_commits(&mut self) {
        self.model_neutral.num_successful_commits =
            self.model_neutral.num_successful_commits.saturating_add(1);
    }

    pub fn increment_num_successful_bookmark_commits(&mut self) {
        self.model_neutral.num_successful_bookmark_commits = self
            .model_neutral
            .num_successful_bookmark_commits
            .saturating_add(1);
    }

    /// Server communication status tracking.
    pub fn set_last_get_key_failed(&mut self, failed: bool) {
        self.model_neutral.last_get_key_failed = failed;
    }

    pub fn set_last_download_updates_result(&mut self, result: SyncerError) {
        self.model_neutral.last_download_updates_result = result;
    }

    pub fn set_commit_result(&mut self, result: SyncerError) {
        self.model_neutral.commit_result = result;
    }

    pub fn update_start_time(&mut self) {
        self.sync_start_time = SystemClock.now();
    }

    pub fn update_poll_time(&mut self) {
        self.poll_finish_time = SystemClock.now();
    }
}

#[cfg(test)]
mod tests {
    use components_sync_s2::engine::sync_protocol_error::SyncProtocolErrorType;
    use components_sync_s2::engine::syncer_error::SyncerErrorType;

    use super::*;

    /// Checks that each setter stores its own field. This is useful because the
    /// C++ code had bugs where a setter wrote a different member.
    #[test]
    fn read_your_writes() {
        let mut status = StatusController::new();
        status.set_last_download_updates_result(SyncerError::success());
        assert_eq!(
            status
                .model_neutral_state()
                .last_download_updates_result
                .type_(),
            SyncerErrorType::Success
        );
        status.set_commit_result(SyncerError::http_error(
            net_http_s1::http_status_code::HttpStatusCode::HTTP_UNAUTHORIZED,
        ));
        assert_eq!(
            status.model_neutral_state().commit_result.type_(),
            SyncerErrorType::HttpError
        );
        for _ in 0..14 {
            status.increment_num_successful_commits();
        }
        assert_eq!(14, status.model_neutral_state().num_successful_commits);
    }

    #[test]
    fn num_server_conflicts() {
        let mut status = StatusController::new();
        assert_eq!(0, status.num_server_conflicts());
        status.increment_num_server_conflicts();
        assert_eq!(1, status.num_server_conflicts());
    }

    #[test]
    fn protocol_error_result_is_kept() {
        let mut status = StatusController::new();
        status.set_commit_result(SyncerError::protocol_error(SyncProtocolErrorType::Conflict));
        assert_eq!(
            status
                .model_neutral_state()
                .commit_result
                .get_protocol_error_or_die(),
            SyncProtocolErrorType::Conflict
        );
    }
}
