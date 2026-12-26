// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/sync_change_processor.h`.

use components_sync_s1::base::deletion_origin::Location;
use components_sync_s2::model::model_error::ModelError;

use crate::sync_change::SyncChangeList;

/// `SyncChangeProcessor`: the interface that a syncable service uses to send
/// its changes to the sync engine. The implementation is in the caller.
pub trait SyncChangeProcessor {
    /// `ProcessSyncChanges`. Returns the error, or `None` on success.
    fn process_sync_changes(
        &mut self,
        from_here: Location,
        change_list: &SyncChangeList,
    ) -> Option<ModelError>;
}
