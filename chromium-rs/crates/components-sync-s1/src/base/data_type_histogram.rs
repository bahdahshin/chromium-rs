// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/data_type_histogram.h` and `.cc`.
//!
//! Each function records into the [`Histograms`] that the caller passes in,
//! where the C++ calls `base::UmaHistogram*`.

use std::collections::BTreeMap;

use chromium_base::metrics::Histograms;
use components_sync_base_2::{data_type_histogram_value, data_type_to_histogram_suffix, DataType};

/// Why an update from the server was dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateDropReason {
    InconsistentClientTag,
    CannotGenerateStorageKey,
    TombstoneInFullUpdate,
    TombstoneForNonexistentInIncrementalUpdate,
    DecryptionPending,
    DecryptionPendingForTooLong,
    FailedToDecrypt,
    /// This should effectively replace `CannotGenerateStorageKey` in the long
    /// run.
    DroppedByBridge,
}

/// When the number of unsynced entities was recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnsyncedDataRecordingEvent {
    /// Upon `DataTypeLocalChangeProcessor::ModelReadyToSync()` call.
    OnModelReady,
    /// When the user initiates a signout flow, and is in pending state.
    OnSignoutConfirmationFromPendingState,
    /// When the user initiates a signout flow, and is not in pending state.
    OnSignoutConfirmation,
    /// Right after the user reauthenticates and fixes their signin pending
    /// state. Only recorded in transport mode.
    OnReauthFromPendingState,
}

/// The steps of the reading list migration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadingListMigrationStep {
    MigrationRequested = 0,
    MigrationStarted = 1,
    MigrationFailed = 2,
    MigrationFinishedAndPrefCleared = 3,
}

impl ReadingListMigrationStep {
    pub const MAX_VALUE: Self = Self::MigrationFinishedAndPrefCleared;
}

/// The steps of the extensions migration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncToSigninMigrationExtensionsStep {
    MigrationRequested = 0,
    MigrationStarted = 1,
    MigrationFinishedAndPrefCleared = 2,
}

impl SyncToSigninMigrationExtensionsStep {
    pub const MAX_VALUE: Self = Self::MigrationFinishedAndPrefCleared;
}

/// The steps of the theme migration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncToSigninMigrationThemeStep {
    MigrationRequested = 0,
    MigrationStarted = 1,
    MigrationFinishedAndPrefCleared = 2,
}

impl SyncToSigninMigrationThemeStep {
    pub const MAX_VALUE: Self = Self::MigrationFinishedAndPrefCleared;
}

/// The outcome of the theme migration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncToSigninMigrationThemeOutcome {
    NoLocalTheme = 0,
    NoAccountTheme = 1,
    LocalThemeDifferentFromAccountTheme = 2,
    RemovedLocalTheme = 3,
}

impl SyncToSigninMigrationThemeOutcome {
    pub const MAX_VALUE: Self = Self::RemovedLocalTheme;
}

/// The steps of the cleanup of the stats table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncToSigninMigrationStatsTableCleanupStep {
    CleanupRequested = 0,
    CleanupStarted = 1,
    CleanupFinishedAndPrefCleared = 2,
}

impl SyncToSigninMigrationStatsTableCleanupStep {
    pub const MAX_VALUE: Self = Self::CleanupFinishedAndPrefCleared;
}

const DATA_TYPE_MEMORY_HISTOGRAM_PREFIX: &str = "Sync.DataTypeMemoryKB.";
const DATA_TYPE_COUNT_HISTOGRAM_PREFIX: &str = "Sync.DataTypeCount.";
const DATA_TYPE_UPDATE_DROP_HISTOGRAM_PREFIX: &str = "Sync.DataTypeUpdateDrop.";
const DATA_TYPE_NUM_UNSYNCED_ENTITIES: &str = "Sync.DataTypeNumUnsyncedEntities";
const DATA_TYPE_NUM_UNSYNCED_ENTITIES_ON_MODEL_READY: &str = "OnModelReady";
const DATA_TYPE_NUM_UNSYNCED_ENTITIES_ON_SIGNOUT_CONFIRMATION_FROM_PENDING_STATE: &str =
    "OnSignoutConfirmationFromPendingState";
const DATA_TYPE_NUM_UNSYNCED_ENTITIES_ON_SIGNOUT_CONFIRMATION: &str = "OnSignoutConfirmation";
const DATA_TYPE_NUM_UNSYNCED_ENTITIES_ON_REAUTH_FROM_PENDING_STATE: &str =
    "OnReauthFromPendingState";
const ENTITY_SIZE_WITH_METADATA_HISTOGRAM_PREFIX: &str =
    "Sync.EntitySizeOnCommit.Entity.WithMetadata.";
const ENTITY_SIZE_SPECIFICS_ONLY_HISTOGRAM_PREFIX: &str =
    "Sync.EntitySizeOnCommit.Entity.SpecificsOnly.";
const ENTITY_SIZE_TOMBSTONE_HISTOGRAM_PREFIX: &str = "Sync.EntitySizeOnCommit.Tombstone.";

fn histogram_suffix_for_update_drop_reason(reason: UpdateDropReason) -> &'static str {
    match reason {
        UpdateDropReason::InconsistentClientTag => "InconsistentClientTag",
        UpdateDropReason::CannotGenerateStorageKey => "CannotGenerateStorageKey",
        UpdateDropReason::TombstoneInFullUpdate => "TombstoneInFullUpdate",
        UpdateDropReason::TombstoneForNonexistentInIncrementalUpdate => {
            "TombstoneForNonexistentInIncrementalUpdate"
        }
        UpdateDropReason::DecryptionPending => "DecryptionPending",
        UpdateDropReason::DecryptionPendingForTooLong => "DecryptionPendingForTooLong",
        UpdateDropReason::FailedToDecrypt => "FailedToDecrypt",
        UpdateDropReason::DroppedByBridge => "DroppedByBridge",
    }
}

fn unsynced_entities_histogram_suffix(event: UnsyncedDataRecordingEvent) -> &'static str {
    match event {
        UnsyncedDataRecordingEvent::OnModelReady => DATA_TYPE_NUM_UNSYNCED_ENTITIES_ON_MODEL_READY,
        UnsyncedDataRecordingEvent::OnSignoutConfirmationFromPendingState => {
            DATA_TYPE_NUM_UNSYNCED_ENTITIES_ON_SIGNOUT_CONFIRMATION_FROM_PENDING_STATE
        }
        UnsyncedDataRecordingEvent::OnSignoutConfirmation => {
            DATA_TYPE_NUM_UNSYNCED_ENTITIES_ON_SIGNOUT_CONFIRMATION
        }
        UnsyncedDataRecordingEvent::OnReauthFromPendingState => {
            DATA_TYPE_NUM_UNSYNCED_ENTITIES_ON_REAUTH_FROM_PENDING_STATE
        }
    }
}

/// `SyncRecordDataTypeUpdateDropReason`. Records the type as the enum value that
/// the histograms use.
pub fn sync_record_data_type_update_drop_reason(
    histograms: &Histograms,
    reason: UpdateDropReason,
    data_type: DataType,
) {
    let full_histogram_name = format!(
        "{DATA_TYPE_UPDATE_DROP_HISTOGRAM_PREFIX}{}",
        histogram_suffix_for_update_drop_reason(reason)
    );
    histograms.record(
        &full_histogram_name,
        data_type_histogram_value(data_type) as i64,
    );
}

/// `UmaHistogramCounts1M` takes an `int`, so a larger value is truncated, as the
/// implicit conversion in C++ does.
fn as_int_sample(value: usize) -> i64 {
    i64::from(value as i32)
}

/// `SyncRecordDataTypeMemoryHistogram`: the memory in kilobytes.
pub fn sync_record_data_type_memory_histogram(
    histograms: &Histograms,
    data_type: DataType,
    bytes: usize,
) {
    histograms.record(
        &format!(
            "{DATA_TYPE_MEMORY_HISTOGRAM_PREFIX}{}",
            data_type_to_histogram_suffix(data_type)
        ),
        as_int_sample(bytes / 1024),
    );
}

/// `SyncRecordDataTypeCountHistogram`.
pub fn sync_record_data_type_count_histogram(
    histograms: &Histograms,
    data_type: DataType,
    count: usize,
) {
    histograms.record(
        &format!(
            "{DATA_TYPE_COUNT_HISTOGRAM_PREFIX}{}",
            data_type_to_histogram_suffix(data_type)
        ),
        as_int_sample(count),
    );
}

/// `SyncRecordDataTypeEntitySizeHistogram`. A tombstone has no specifics, so
/// only its total size is recorded.
pub fn sync_record_data_type_entity_size_histogram(
    histograms: &Histograms,
    data_type: DataType,
    is_tombstone: bool,
    specifics_bytes: usize,
    total_bytes: usize,
) {
    let type_string = data_type_to_histogram_suffix(data_type);
    if is_tombstone {
        histograms.record(
            &format!("{ENTITY_SIZE_TOMBSTONE_HISTOGRAM_PREFIX}{type_string}"),
            as_int_sample(total_bytes),
        );
    } else {
        histograms.record(
            &format!("{ENTITY_SIZE_SPECIFICS_ONLY_HISTOGRAM_PREFIX}{type_string}"),
            as_int_sample(specifics_bytes),
        );
        histograms.record(
            &format!("{ENTITY_SIZE_WITH_METADATA_HISTOGRAM_PREFIX}{type_string}"),
            as_int_sample(total_bytes),
        );
    }
}

/// `SyncRecordDataTypeNumUnsyncedEntitiesFromDataCounts`: one sample per type.
pub fn sync_record_data_type_num_unsynced_entities_from_data_counts(
    histograms: &Histograms,
    event: UnsyncedDataRecordingEvent,
    unsynced_data: &BTreeMap<DataType, usize>,
) {
    for (data_type, count) in unsynced_data {
        histograms.record(
            &format!(
                "{DATA_TYPE_NUM_UNSYNCED_ENTITIES}{}.{}",
                unsynced_entities_histogram_suffix(event),
                data_type_to_histogram_suffix(*data_type)
            ),
            as_int_sample(*count),
        );
    }
}

/// `RecordSyncToSigninMigrationReadingListStep`.
pub fn record_sync_to_signin_migration_reading_list_step(
    histograms: &Histograms,
    step: ReadingListMigrationStep,
) {
    histograms.record(
        "Sync.SyncToSigninMigration.ReadingListMigrationStep",
        step as i64,
    );
}

/// `RecordSyncToSigninMigrationExtensionsStep`.
pub fn record_sync_to_signin_migration_extensions_step(
    histograms: &Histograms,
    step: SyncToSigninMigrationExtensionsStep,
) {
    histograms.record(
        "Sync.SyncToSigninMigration.ExtensionsMigrationStep",
        step as i64,
    );
}

/// `RecordSyncToSigninMigrationExtensionsDeduplicatedCount`.
pub fn record_sync_to_signin_migration_extensions_deduplicated_count(
    histograms: &Histograms,
    count: i32,
) {
    histograms.record(
        "Sync.SyncToSigninMigrationOutcome.ExtensionsDeduplicatedCount",
        i64::from(count),
    );
}

/// `RecordSyncToSigninMigrationThemeStep`.
pub fn record_sync_to_signin_migration_theme_step(
    histograms: &Histograms,
    step: SyncToSigninMigrationThemeStep,
) {
    histograms.record("Sync.SyncToSigninMigration.ThemeMigrationStep", step as i64);
}

/// `RecordSyncToSigninMigrationThemeOutcome`.
pub fn record_sync_to_signin_migration_theme_outcome(
    histograms: &Histograms,
    outcome: SyncToSigninMigrationThemeOutcome,
) {
    histograms.record(
        "Sync.SyncToSigninMigrationOutcome.ThemeDeduplication",
        outcome as i64,
    );
}

/// `RecordSyncToSigninMigrationStatsTableCleanupStep`.
pub fn record_sync_to_signin_migration_stats_table_cleanup_step(
    histograms: &Histograms,
    step: SyncToSigninMigrationStatsTableCleanupStep,
) {
    histograms.record(
        "Sync.SyncToSigninMigration.StatsTableCleanupStep",
        step as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_drop_reason_is_recorded_under_its_suffix() {
        let histograms = Histograms::default();
        sync_record_data_type_update_drop_reason(
            &histograms,
            UpdateDropReason::FailedToDecrypt,
            DataType::Bookmarks,
        );
        assert_eq!(
            vec![data_type_histogram_value(DataType::Bookmarks) as i64],
            histograms.samples("Sync.DataTypeUpdateDrop.FailedToDecrypt")
        );
    }

    #[test]
    fn memory_is_recorded_in_kilobytes() {
        let histograms = Histograms::default();
        sync_record_data_type_memory_histogram(&histograms, DataType::Preferences, 5 * 1024 + 7);
        assert_eq!(
            vec![5],
            histograms.samples(&format!(
                "Sync.DataTypeMemoryKB.{}",
                data_type_to_histogram_suffix(DataType::Preferences)
            ))
        );
    }

    #[test]
    fn tombstone_records_only_total_size() {
        let histograms = Histograms::default();
        let suffix = data_type_to_histogram_suffix(DataType::Passwords);
        sync_record_data_type_entity_size_histogram(&histograms, DataType::Passwords, true, 1, 9);
        assert_eq!(
            vec![9],
            histograms.samples(&format!("Sync.EntitySizeOnCommit.Tombstone.{suffix}"))
        );
        assert_eq!(
            0,
            histograms.total(&format!(
                "Sync.EntitySizeOnCommit.Entity.SpecificsOnly.{suffix}"
            ))
        );
    }

    #[test]
    fn entity_records_specifics_and_total_size() {
        let histograms = Histograms::default();
        let suffix = data_type_to_histogram_suffix(DataType::Passwords);
        sync_record_data_type_entity_size_histogram(&histograms, DataType::Passwords, false, 3, 9);
        assert_eq!(
            vec![3],
            histograms.samples(&format!(
                "Sync.EntitySizeOnCommit.Entity.SpecificsOnly.{suffix}"
            ))
        );
        assert_eq!(
            vec![9],
            histograms.samples(&format!(
                "Sync.EntitySizeOnCommit.Entity.WithMetadata.{suffix}"
            ))
        );
    }

    #[test]
    fn unsynced_counts_are_recorded_per_type() {
        let histograms = Histograms::default();
        let mut counts = BTreeMap::new();
        counts.insert(DataType::Bookmarks, 4);
        sync_record_data_type_num_unsynced_entities_from_data_counts(
            &histograms,
            UnsyncedDataRecordingEvent::OnSignoutConfirmation,
            &counts,
        );
        assert_eq!(
            vec![4],
            histograms.samples(&format!(
                "Sync.DataTypeNumUnsyncedEntitiesOnSignoutConfirmation.{}",
                data_type_to_histogram_suffix(DataType::Bookmarks)
            ))
        );
    }

    #[test]
    fn migration_steps_use_their_enum_values() {
        let histograms = Histograms::default();
        record_sync_to_signin_migration_reading_list_step(
            &histograms,
            ReadingListMigrationStep::MigrationFailed,
        );
        record_sync_to_signin_migration_theme_outcome(
            &histograms,
            SyncToSigninMigrationThemeOutcome::RemovedLocalTheme,
        );
        record_sync_to_signin_migration_extensions_deduplicated_count(&histograms, 12);
        assert_eq!(
            vec![2],
            histograms.samples("Sync.SyncToSigninMigration.ReadingListMigrationStep")
        );
        assert_eq!(
            vec![3],
            histograms.samples("Sync.SyncToSigninMigrationOutcome.ThemeDeduplication")
        );
        assert_eq!(
            vec![12],
            histograms.samples("Sync.SyncToSigninMigrationOutcome.ExtensionsDeduplicatedCount")
        );
    }
}
