// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/update_handler.h`.

use chromium_proto::components::sync::protocol::data_type_progress_marker::{
    DataTypeContext, DataTypeProgressMarker, GetUpdateTriggers,
};
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use components_sync_s1::base::sync_invalidation::SyncInvalidation;

/// `SyncEntityList`: the entities of one data type in a GetUpdates response.
pub type SyncEntityList<'a> = Vec<&'a SyncEntity>;

/// `UpdateHandler::NudgedUpdateResult`: the result of a GetUpdates request for a
/// data type that was nudged. The values are persisted to logs. Entries should
/// not be renumbered, and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NudgedUpdateResult {
    /// The data type downloaded at least one entity.
    Success = 0,
    /// No entities were downloaded when the data type was invalidated.
    EmptyResponse = 1,
    /// The data type failed to download updates during a sync cycle while a
    /// GetUpdates request succeeded.
    DownloadPartialFailure = 2,
    // 3 is deprecated: it was split into 5 and 6.
    /// The whole GetUpdates request failed due to a network error.
    DownloadRequestNetworkError = 4,
    /// The whole GetUpdates request failed due to a server HTTP error, other
    /// than HTTP 4xx.
    DownloadRequestServerHttpError = 5,
    /// The whole GetUpdates request failed due to a client HTTP error (4xx).
    DownloadRequestClientHttpError = 6,
    /// There was a protocol (violation) error during the GetUpdates request.
    DownloadRequestProtocolError = 7,
}

impl NudgedUpdateResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DownloadRequestProtocolError;
}

/// `UpdateHandler`: an entity that requests, receives and applies updates from
/// the sync server, for one data type.
pub trait UpdateHandler {
    /// The status of the sync cycle that the updates are applied to. The C++
    /// `StatusController` is not in this slice.
    type StatusController;

    /// Whether the initial sync was performed for this type.
    fn is_initial_sync_ended(&self) -> bool;

    /// The stored progress marker for this type.
    fn get_download_progress(&self) -> &DataTypeProgressMarker;

    /// The per-client datatype context.
    fn get_data_type_context(&self) -> &DataTypeContext;

    /// Records an incoming invalidation for this type.
    fn record_remote_invalidation(&mut self, incoming: Box<dyn SyncInvalidation>);

    /// Records a failure during a GetUpdates request.
    fn record_download_failure(&self, failure_result: NudgedUpdateResult);

    /// Fills the invalidation-related fields of a GetUpdates request.
    fn collect_pending_invalidations(&mut self, msg: &mut GetUpdateTriggers);

    /// Whether the pending invalidations are not empty.
    fn has_pending_invalidations(&self) -> bool;

    /// Processes the contents of a GetUpdates response message.
    ///
    /// Called with the progress marker and the entities of one GetUpdates
    /// response. The progress marker's type must match this handler's type. The
    /// entities must include every entity of this type in the response.
    fn process_get_updates_response(
        &mut self,
        progress_marker: &DataTypeProgressMarker,
        mutated_context: &DataTypeContext,
        applicable_updates: &[&SyncEntity],
        status: &mut Self::StatusController,
    );

    /// Applies any unapplied updates. This is usually at the end of a sync
    /// cycle. For the types that apply updates immediately, it also happens
    /// while the download loop is still running.
    fn apply_updates(&mut self, status: &mut Self::StatusController, cycle_done: bool);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nudged_update_result_values_are_stable() {
        assert_eq!(NudgedUpdateResult::Success as i32, 0);
        assert_eq!(NudgedUpdateResult::DownloadRequestNetworkError as i32, 4);
        assert_eq!(NudgedUpdateResult::DownloadRequestProtocolError as i32, 7);
        assert_eq!(
            NudgedUpdateResult::MAX_VALUE,
            NudgedUpdateResult::DownloadRequestProtocolError
        );
    }
}
