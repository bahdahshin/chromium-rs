// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/shutdown_reason.h` and `.cc`.

use crate::base::sync_stop_metadata_fate::SyncStopMetadataFate;

/// Why the sync engine stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShutdownReason {
    /// The engine is stopped with the expectation that it starts again for the
    /// same user soon, so the metadata is kept. For example, a content-area
    /// signout while Sync-the-feature is enabled.
    StopSyncAndKeepData,
    /// The engine is stopped with the expectation that it does not start again
    /// soon, or to clear the metadata on purpose. For example, a signout while
    /// only Sync-the-transport is active, the "Turn off" button in settings, or
    /// clearing the data on the Sync dashboard.
    DisableSyncAndClearData,
    /// The browser is shut down. The metadata is kept.
    BrowserShutdownAndKeepData,
}

/// `ShutdownReasonToString`.
pub fn shutdown_reason_to_string(reason: ShutdownReason) -> &'static str {
    match reason {
        ShutdownReason::StopSyncAndKeepData => "STOP_SYNC_AND_KEEP_DATA",
        ShutdownReason::DisableSyncAndClearData => "DISABLE_SYNC_AND_CLEAR_DATA",
        ShutdownReason::BrowserShutdownAndKeepData => "BROWSER_SHUTDOWN_AND_KEEP_DATA",
    }
}

/// `ShutdownReasonToSyncStopMetadataFate`.
pub fn shutdown_reason_to_sync_stop_metadata_fate(reason: ShutdownReason) -> SyncStopMetadataFate {
    match reason {
        ShutdownReason::StopSyncAndKeepData => SyncStopMetadataFate::KeepMetadata,
        ShutdownReason::DisableSyncAndClearData => SyncStopMetadataFate::ClearMetadata,
        // This is not a path that is currently taken.
        ShutdownReason::BrowserShutdownAndKeepData => SyncStopMetadataFate::KeepMetadata,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_fates() {
        assert_eq!(
            "DISABLE_SYNC_AND_CLEAR_DATA",
            shutdown_reason_to_string(ShutdownReason::DisableSyncAndClearData)
        );
        assert_eq!(
            SyncStopMetadataFate::ClearMetadata,
            shutdown_reason_to_sync_stop_metadata_fate(ShutdownReason::DisableSyncAndClearData)
        );
        assert_eq!(
            SyncStopMetadataFate::KeepMetadata,
            shutdown_reason_to_sync_stop_metadata_fate(ShutdownReason::BrowserShutdownAndKeepData)
        );
    }
}
