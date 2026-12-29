// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/deletion_reason.h`.

use chromium_base::metrics::Histograms;

/// The histogram that `log_session_deletion_reason` records to.
pub const SESSION_DELETION_REASON_HISTOGRAM: &str = "Net.DeviceBoundSessions.DeletionReason";

/// `net::device_bound_sessions::DeletionReason`: why a session was terminated.
/// The values are persisted to logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DeletionReason {
    /// Session was not used for too long.
    #[default]
    Expired = 0,
    /// Could not restore key from disk.
    FailedToRestoreKey = 1,
    /// Could not unwrap a key loaded from disk.
    FailedToUnwrapKey = 2,
    /// Site data is being cleared due to removal in the StoragePartitionImpl.
    StoragePartitionCleared = 3,
    /// Site data is being cleared by the user, for example through
    /// chrome://settings/clearBrowsingData.
    ClearBrowsingData = 4,
    /// Server explicitly requested termination.
    ServerRequested = 5,
    /// Refresh provided invalid params.
    InvalidSessionParams = 6,
    /// Fatal error during refresh.
    RefreshFatalError = 7,
    /// Deleted via DevTools.
    DevTools = 8,
    /// Session was replaced by a new session.
    Replaced = 9,
}

impl DeletionReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: DeletionReason = DeletionReason::Replaced;
}

/// `LogSessionDeletionReason`: records `reason` in
/// [`SESSION_DELETION_REASON_HISTOGRAM`]. The C++ records to the global
/// histogram system, so the caller passes the recorder here.
pub fn log_session_deletion_reason(histograms: &Histograms, reason: DeletionReason) {
    histograms.record(SESSION_DELETION_REASON_HISTOGRAM, i64::from(reason as i32));
}
