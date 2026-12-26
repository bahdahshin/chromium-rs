// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `components/leveldb_proto/internal/proto_database_selector.h`
//! that the shared database uses: the states that it records.
//!
//! The selector itself is not in this slice. Only the enum is ported here, and
//! [`record_init_state`] is `ProtoDatabaseSelector::RecordInitState`.

use chromium_base::metrics::Histograms;

/// `ProtoDatabaseSelector::ProtoDatabaseInitState`. The discriminants are the
/// values of the C++ enum, which the histograms record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtoDatabaseInitState {
    SharedDbInitAttempted = 0,
    FailureUniqueDbCorrupted = 1,
    /// Deprecated.
    FailureNoDatabaseProvider = 2,
    BothUniqueAndSharedFailedOpen = 3,
    SharedDbClientMissingInitFailed = 4,
    SharedDbClientMissingUniqueReturned = 5,
    SharedDbOpenFailed = 6,
    UniqueDbMissingSharedReturned = 7,
    UniqueDbOpenFailed = 8,
    MigrateToSharedAttempted = 9,
    MigrateToUniqueAttempted = 10,
    MigratedSharedDbOpened = 11,
    DeletionOfOldDataFailed = 12,
    MigrateToSharedFailed = 13,
    MigrateToUniqueFailed = 14,
    MigrateToSharedCompleteDeletionFailed = 15,
    MigrateToUniqueCompleteDeletionFailed = 16,
    MigrateToSharedSuccess = 17,
    MigrateToUniqueSuccess = 18,
    LegacyInitCalled = 19,
    SharedDbMetadataLoadFailed = 20,
    SharedDbMetadataWriteFailed = 21,
    SharedDbClientCorrupt = 22,
    SharedDbClientSuccess = 23,
    SharedLevelDbInitFailure = 24,
    SharedDbClientMissing = 25,
    FailureNoSharedDbProviderUniqueFailed = 26,
    SuccessNoSharedDbProviderUniqueSucceeded = 27,
    FailureUniqueDbMissingClearSharedFailed = 28,
    DeletedSharedDbOnRepeatedFailures = 29,
    DeletionOfSharedDbFailed = 30,
}

/// The histogram of `ProtoDatabaseSelector::RecordInitState`:
/// `UMA_HISTOGRAM_ENUMERATION("ProtoDB.SharedDbInitStatus", state)`.
pub const SHARED_DB_INIT_STATUS_HISTOGRAM: &str = "ProtoDB.SharedDbInitStatus";

/// `ProtoDatabaseSelector::RecordInitState`: records `state` in
/// [`SHARED_DB_INIT_STATUS_HISTOGRAM`]. The C++ records into the global UMA
/// histograms, and here the recorder is passed in.
pub fn record_init_state(histograms: &Histograms, state: ProtoDatabaseInitState) {
    histograms.record(SHARED_DB_INIT_STATUS_HISTOGRAM, state as i64);
}
