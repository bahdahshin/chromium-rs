// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/nudge_handler.h`.

use components_sync_base_2::data_type::DataType;

/// `NudgeHandler`: schedules sync work for a data type.
pub trait NudgeHandler {
    /// `NudgeForInitialDownload`: schedules the initial sync of `data_type`, and
    /// returns.
    fn nudge_for_initial_download(&mut self, data_type: DataType);

    /// `NudgeForCommit`: schedules a commit of `data_type`, and returns.
    fn nudge_for_commit(&mut self, data_type: DataType);

    /// `SetHasPendingInvalidations`: called whenever the pending invalidations
    /// of `data_type` change.
    fn set_has_pending_invalidations(
        &mut self,
        data_type: DataType,
        has_pending_invalidations: bool,
    );
}
