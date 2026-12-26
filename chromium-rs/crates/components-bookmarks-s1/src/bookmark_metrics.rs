// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/common/bookmark_metrics.{h,cc}`.
//!
//! The C++ code writes to the global UMA histograms and to the user action log.
//! Here both are thread-local: [`histograms`] returns the samples recorded on the
//! current thread, and [`user_actions`] the user actions, in order. Each sample
//! is the number that C++ records: the enum value, 0 or 1 for a boolean,
//! milliseconds for a time, and the value of an `int`. Bucket limits are not
//! applied.
//!
//! The C++ `int` parameters are `i32`. A `size_t` that is passed as an `int` is
//! truncated, as the C++ implicit conversion does; a `size_t` that is passed to
//! `saturated_cast<int>` is saturated.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};

use crate::storage_file_encryption_type::StorageFileEncryptionType;
use crate::url_load_stats::UrlLoadStats;
use crate::user_folder_load_stats::UserFolderLoadStats;

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
    static USER_ACTIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The histogram samples that this thread has recorded. The clone shares the same
/// samples, so a test can read what the code under test records.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// The user actions that this thread has recorded, in order.
pub fn user_actions() -> Vec<String> {
    USER_ACTIONS.with(|actions| actions.borrow().clone())
}

/// Forgets the samples and user actions of this thread, so that a test starts
/// from nothing.
#[cfg(test)]
fn reset_for_test() {
    HISTOGRAMS.with(|histograms| *histograms.borrow_mut() = Histograms::default());
    USER_ACTIONS.with(|actions| actions.borrow_mut().clear());
}

// Records `sample` under `name`. This stands in for the `base::UmaHistogram*`
// functions.
fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}

// Stands in for `base::RecordAction(base::UserMetricsAction(name))` and for
// `base::RecordComputedAction(name)`.
fn record_action(name: &str) {
    USER_ACTIONS.with(|actions| actions.borrow_mut().push(name.to_owned()));
}

/// `saturated_cast<int>` of a `size_t`.
fn saturated_int_from_usize(value: usize) -> i64 {
    i64::try_from(value)
        .unwrap_or(i64::MAX)
        .min(i64::from(i32::MAX))
}

/// `saturated_cast<int>` of an `int64_t`.
fn saturated_int(value: i64) -> i64 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))
}

/// The implicit conversion of a `size_t` to an `int`, which keeps the low 32
/// bits.
fn truncated_int(value: u64) -> i64 {
    i64::from(value as i32)
}

/// `bookmarks::metrics::BookmarksExistInStorageType`. These values are persisted to
/// logs. Entries should not be renumbered and numeric values should never be
/// reused. Used to know in which storages the permanent nodes have bookmarks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BookmarksExistInStorageType {
    LocalOnly = 0,
    AccountOnly = 1,
    LocalAndAccount = 2,
}

impl BookmarksExistInStorageType {
    pub const MAX_VALUE: Self = Self::LocalAndAccount;
}

/// `bookmarks::metrics::BookmarkFolderTypeForUMA`: the categories of folders,
/// reported through UMA. New values should be added at the end, and things should
/// not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BookmarkFolderTypeForUma {
    BookmarksBar = 0,
    OtherBookmarks = 1,
    MobileBookmarks = 2,
    UserGeneratedFolder = 3,
}

impl BookmarkFolderTypeForUma {
    pub const MAX_VALUE: Self = Self::UserGeneratedFolder;
}

/// `bookmarks::metrics::BookmarkEditSource`: the possible sources of edits,
/// reported through UMA. New values should be added at the end, and things should
/// not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BookmarkEditSource {
    User = 0,
    Extension = 1,
    // No need to add a type for every possible scenario: the important thing is
    // whether the user did the edit.
    Other = 2,
}

impl BookmarkEditSource {
    pub const MAX_VALUE: Self = Self::Other;
}

/// `bookmarks::metrics::StorageStateForUma`: the storage state, as a suffix of the
/// metrics names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageStateForUma {
    /// Account storage.
    Account,
    /// Local storage that is not being synced when the metric is recorded.
    LocalOnly,
    /// Local storage that is being synced when the metric is recorded.
    SyncEnabled,
}

/// `bookmarks::metrics::StorageFileForUma`: the two JSON files that store the
/// bookmarks, used as a suffix of the metrics names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageFileForUma {
    /// Represents `LOCAL_OR_SYNCABLE_BOOKMARKS_FILE_NAME`.
    LocalOrSyncable,
    /// Represents `ACCOUNT_BOOKMARKS_FILE_NAME`.
    Account,
}

/// `bookmarks::metrics::BookmarksFileLoadResult`: the result of loading the
/// bookmarks file. These values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BookmarksFileLoadResult {
    Success = 0,
    FileMissing = 1,
    ContentLoadingFailed = 2,
    DecryptionFailed = 3,
    JsonParsingFailed = 4,
    BookmarkCodecDecodingFailed = 5,
}

impl BookmarksFileLoadResult {
    pub const MAX_VALUE: Self = Self::BookmarkCodecDecodingFailed;
}

/// `bookmarks::metrics::ImportantFileWriterType`: the writer that saves the
/// bookmarks to disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportantFileWriterType {
    BookmarkStorage,
    BookmarkStorageEncrypted,
    BookmarkStorageImmediate,
    BookmarkStorageEncryptedImmediate,
}

/// `bookmarks::metrics::BookmarksSerializationResult`: the outcome of saving the
/// bookmarks to disk. These values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BookmarksSerializationResult {
    Success = 0,
    JsonParsingFailed = 1,
    EncryptionFailed = 2,
}

impl BookmarksSerializationResult {
    pub const MAX_VALUE: Self = Self::EncryptionFailed;
}

const BYTES_PER_KB: i64 = 1024;
// `kUmaUserFolderDepthLimit` (11) is the exclusive maximum of the exact linear
// buckets of the depth histograms. Bucket limits are not applied here.

fn record_bookmark_parent_folder_type(parent: BookmarkFolderTypeForUma) {
    record("Bookmarks.ParentFolderType", parent as i64);
}

fn storage_state_suffix_for_metrics(storage_state: StorageStateForUma) -> &'static str {
    match storage_state {
        StorageStateForUma::Account => ".AccountStorage",
        StorageStateForUma::LocalOnly => ".LocalStorage",
        StorageStateForUma::SyncEnabled => ".LocalStorageSyncing",
    }
}

// LINT.IfChange(BookmarksFileType)
fn storage_file_suffix_for_metrics(storage_file: StorageFileForUma) -> &'static str {
    match storage_file {
        StorageFileForUma::LocalOrSyncable => ".LocalOrSyncable",
        StorageFileForUma::Account => ".Account",
    }
}
// LINT.ThenChange(/tools/metrics/histograms/metadata/bookmarks/histograms.xml:BookmarksFileType)

// LINT.IfChange(EncryptionType)
fn storage_file_encryption_type_suffix_for_metrics(
    encryption_type: StorageFileEncryptionType,
) -> &'static str {
    match encryption_type {
        StorageFileEncryptionType::ClearText => ".ClearText",
        StorageFileEncryptionType::Encrypted => ".Encrypted",
    }
}
// LINT.ThenChange(/tools/metrics/histograms/metadata/bookmarks/histograms.xml:EncryptionType)

// LINT.IfChange(ImportantFileWriter)
fn important_file_writer_type_suffix_for_metrics(
    important_file_writer_type: ImportantFileWriterType,
) -> &'static str {
    match important_file_writer_type {
        ImportantFileWriterType::BookmarkStorage => ".BookmarkStorage",
        ImportantFileWriterType::BookmarkStorageEncrypted => ".BookmarkStorageEncrypted",
        ImportantFileWriterType::BookmarkStorageImmediate => ".BookmarkStorageImmediate",
        ImportantFileWriterType::BookmarkStorageEncryptedImmediate => {
            ".BookmarkStorageEncryptedImmediate"
        }
    }
}
// LINT.ThenChange(/tools/metrics/histograms/metadata/bookmarks/histograms.xml:ImportantFileWriter)

/// Records when a bookmark is added by the user. `ancestor_user_folder_depth` is
/// the number of user-generated folders that are ancestors of the bookmark.
pub fn record_url_bookmark_added(
    parent: BookmarkFolderTypeForUma,
    storage_state: StorageStateForUma,
    ancestor_user_folder_depth: i32,
) {
    record_action("Bookmarks.Added");
    record_action(&format!(
        "Bookmarks.Added{}",
        storage_state_suffix_for_metrics(storage_state)
    ));
    record_bookmark_parent_folder_type(parent);
    record(
        "Bookmarks.UserFolderDepth.UrlAdded",
        i64::from(ancestor_user_folder_depth),
    );
}

/// Records when a bookmark folder is added by the user.
pub fn record_bookmark_folder_added(
    parent: BookmarkFolderTypeForUma,
    storage_state: StorageStateForUma,
) {
    record_action("Bookmarks.FolderAdded");
    record_action(&format!(
        "Bookmarks.FolderAdded{}",
        storage_state_suffix_for_metrics(storage_state)
    ));
    record_bookmark_parent_folder_type(parent);
}

/// Records when a bookmark is removed.
pub fn record_bookmark_removed(source: BookmarkEditSource) {
    record("Bookmarks.RemovedSource", source as i64);
}

/// Records when a bookmark is opened by the user. `ancestor_user_folder_depth` is
/// the number of user-generated folders that are ancestors of the bookmark.
pub fn record_bookmark_opened(
    now: Time,
    date_last_used: Time,
    date_added: Time,
    storage_state: StorageStateForUma,
    is_url_bookmark: bool,
    ancestor_user_folder_depth: i32,
) {
    if !date_last_used.is_null() {
        record(
            "Bookmarks.Opened.TimeSinceLastUsed",
            saturated_int((now - date_last_used).in_days()),
        );
    }
    record(
        "Bookmarks.Opened.TimeSinceAdded",
        saturated_int((now - date_added).in_days()),
    );
    if is_url_bookmark {
        record(
            "Bookmarks.UserFolderDepth.UrlOpened",
            i64::from(ancestor_user_folder_depth),
        );
    }

    record_action("Bookmarks.Opened");
    record_action(&format!(
        "Bookmarks.Opened{}",
        storage_state_suffix_for_metrics(storage_state)
    ));
}

/// Records when a bookmark or bookmark folder is moved to a different parent
/// folder.
pub fn record_bookmark_moved_to(new_parent: BookmarkFolderTypeForUma) {
    record_bookmark_parent_folder_type(new_parent);
}

/// Records the time since the last save, with a 1 hour maximum. The first save
/// records the time since startup.
pub fn record_time_since_last_scheduled_save(delta: TimeDelta) {
    record(
        "Bookmarks.Storage.TimeSinceLastScheduledSave",
        delta.in_millis(),
    );
}

/// Records the time it takes to load the bookmark model on startup, with a 10
/// second maximum. The time starts when `BookmarkModel::Load` is called.
pub fn record_time_to_load_at_startup(delta: TimeDelta) {
    record("Bookmarks.Storage.TimeToLoadAtStartup2", delta.in_millis());
}

/// Records the size of the bookmark file at startup.
pub fn record_file_size_at_startup(encryption_type: StorageFileEncryptionType, total_bytes: i64) {
    let total_size_kb = saturated_int(total_bytes / BYTES_PER_KB);
    let name = match encryption_type {
        StorageFileEncryptionType::ClearText => "Bookmarks.Storage.FileSizeAtStartup2",
        StorageFileEncryptionType::Encrypted => "Bookmarks.Storage.EncryptedFileSizeAtStartup",
    };
    record(name, total_size_kb);
}

/// Records a bookmark URL edit.
pub fn record_url_edit(source: BookmarkEditSource) {
    record("Bookmarks.EditURLSource", source as i64);
}

/// Records a bookmark title edit.
pub fn record_title_edit(source: BookmarkEditSource) {
    record("Bookmarks.EditTitleSource", source as i64);
}

/// Records the metrics that are derived from `stats`. Recording happens on profile
/// load.
pub fn record_url_load_stats_on_profile_load(stats: &UrlLoadStats) {
    record(
        "Bookmarks.Count.OnProfileLoad3",
        saturated_int_from_usize(stats.total_url_bookmark_count),
    );

    record(
        "Bookmarks.Times.OnProfileLoad.TimeSinceAdded3",
        saturated_int_from_usize(stats.avg_num_days_since_added),
    );

    // The utilization is a percentage from 0 to 100, computed without a float by
    // multiplying everything by 100 first. The total is zero only when the stats
    // are inconsistent (some bookmarks used, none counted). Then this records 0,
    // since there is no division.
    let utilization: usize = if stats.used_url_bookmark_count == 0 {
        0
    } else {
        100usize
            .wrapping_mul(stats.used_url_bookmark_count)
            .wrapping_add(stats.total_url_bookmark_count / 2)
            .checked_div(stats.total_url_bookmark_count)
            .unwrap_or(0)
    };

    for &num_days_since_used in &stats.per_bookmark_num_days_since_used {
        record(
            "Bookmarks.UtilizationPerBookmark.OnProfileLoad.DaysSinceUsed",
            saturated_int_from_usize(num_days_since_used),
        );
    }

    record(
        "Bookmarks.Utilization.OnProfileLoad.PercentageUsed",
        truncated_int(utilization as u64),
    );
    record(
        "Bookmarks.Utilization.OnProfileLoad.TotalUsed",
        truncated_int(stats.used_url_bookmark_count as u64),
    );
    record(
        "Bookmarks.Utilization.OnProfileLoad.TotalUnused",
        truncated_int(
            stats
                .total_url_bookmark_count
                .wrapping_sub(stats.used_url_bookmark_count) as u64,
        ),
    );

    if stats.most_recently_used_bookmark_days != usize::MAX {
        record(
            "Bookmarks.Times.OnProfileLoad.MostRecentlyUsedBookmarkInDays",
            saturated_int_from_usize(stats.most_recently_used_bookmark_days),
        );
    }

    if stats.most_recently_saved_bookmark_days != usize::MAX {
        record(
            "Bookmarks.Times.OnProfileLoad.MostRecentlySavedBookmarkInDays",
            saturated_int_from_usize(stats.most_recently_saved_bookmark_days),
        );
    }

    if stats.most_recently_saved_folder_days != usize::MAX {
        record(
            "Bookmarks.Times.OnProfileLoad.MostRecentlyAddedFolderInDays",
            saturated_int_from_usize(stats.most_recently_saved_folder_days),
        );
    }
}

/// Records the user-generated folder metrics that are derived from `stats`.
/// Recording happens on profile load.
pub fn record_user_folder_load_stats_on_profile_load(stats: &UserFolderLoadStats) {
    record(
        "Bookmarks.UserFolder.OnProfileLoad.TopLevelCount",
        i64::from(stats.total_top_level_folders),
    );

    record(
        "Bookmarks.UserFolder.OnProfileLoad.Count",
        i64::from(stats.total_folders),
    );

    record(
        "Bookmarks.UserFolder.OnProfileLoad.BookmarkBarTopLevelItems",
        i64::from(stats.bookmark_bar_top_level_items),
    );
}

/// Records when a bookmark node is cloned. `num_cloned` is the number of bookmarks
/// that were selected.
pub fn record_clone_bookmark_node(num_cloned: i32) {
    record("Bookmarks.Clone.NumCloned", i64::from(num_cloned));
}

/// Records the approximate average node size at startup, if
/// `sum_file_size_in_bytes` and `total_url_bookmark_count` are not zero.
///
/// The count is converted to a `size_t`, as in C++: a negative count becomes a
/// large value, and the average is then small.
pub fn record_average_node_size_at_startup_if_non_zero(
    encryption_type: StorageFileEncryptionType,
    total_url_bookmark_count: i32,
    sum_file_size_in_bytes: usize,
) {
    if sum_file_size_in_bytes == 0 || total_url_bookmark_count == 0 {
        return;
    }

    let divisor = i64::from(total_url_bookmark_count) as u64;
    let average = (sum_file_size_in_bytes as u64) / divisor;
    record(
        &format!(
            "Bookmarks.AverageNodeSize{}",
            storage_file_encryption_type_suffix_for_metrics(encryption_type)
        ),
        truncated_int(average),
    );
}

/// Records whether the node IDs were reassigned as a result of loading the JSON
/// file that represents the local-or-syncable bookmarks.
pub fn record_ids_reassigned_on_profile_load(
    storage_file: StorageFileForUma,
    ids_reassigned: bool,
) {
    record(
        &format!(
            "Bookmarks.IdsReassigned2.OnProfileLoad{}",
            storage_file_suffix_for_metrics(storage_file)
        ),
        i64::from(ids_reassigned),
    );
}

/// Records the storage type of the permanent nodes. If `bookmark_bar_only` is set,
/// only the bookmark bar is considered. Otherwise all permanent nodes are
/// considered, without the managed nodes.
pub fn record_bookmarks_exist_in_storage_type(
    bookmark_bar_only: bool,
    storage_type: BookmarksExistInStorageType,
) {
    let name = if bookmark_bar_only {
        "Bookmarks.BookmarksExistInStorageType.UnderBookmarksBar"
    } else {
        "Bookmarks.BookmarksExistInStorageType.ConsideringAllBookmarks"
    };
    record(name, storage_type as i64);
}

/// Records the result of loading the bookmarks file.
pub fn record_bookmarks_file_load_result(
    storage_file: StorageFileForUma,
    encryption_type: StorageFileEncryptionType,
    result: BookmarksFileLoadResult,
) {
    record(
        &format!(
            "Bookmarks.BookmarksFileLoadResult{}{}",
            storage_file_suffix_for_metrics(storage_file),
            storage_file_encryption_type_suffix_for_metrics(encryption_type)
        ),
        result as i64,
    );
}

/// Records whether the encrypted bookmarks file matches the result.
pub fn record_encrypted_bookmarks_file_matches_result(
    storage_file: StorageFileForUma,
    file_matches: bool,
) {
    record(
        &format!(
            "Bookmarks.EncryptedBookmarksFileMatchesResult{}",
            storage_file_suffix_for_metrics(storage_file)
        ),
        i64::from(file_matches),
    );
}

/// Records the time it takes to read the file.
pub fn record_time_to_read_file(
    storage_file: StorageFileForUma,
    encryption_type: StorageFileEncryptionType,
    delta: TimeDelta,
) {
    record(
        &format!(
            "Bookmarks.TimeToReadFile{}{}",
            storage_file_suffix_for_metrics(storage_file),
            storage_file_encryption_type_suffix_for_metrics(encryption_type)
        ),
        delta.in_millis(),
    );
}

/// Records the result of falling back to the clear text file on load.
pub fn record_fallback_to_clear_text_file_on_load_result(
    storage_file: StorageFileForUma,
    result: BookmarksFileLoadResult,
) {
    record(
        &format!(
            "Bookmarks.FallbackToClearTextFileOnLoadResult{}",
            storage_file_suffix_for_metrics(storage_file)
        ),
        result as i64,
    );
}

/// Records whether the deletion of the clear text file succeeded.
pub fn record_clear_text_file_deletion_result(
    storage_file: StorageFileForUma,
    deletion_result: bool,
) {
    record(
        &format!(
            "Bookmarks.DeleteClearTextFile{}",
            storage_file_suffix_for_metrics(storage_file)
        ),
        i64::from(deletion_result),
    );
}

/// Records the outcome of saving the bookmarks to disk.
pub fn record_bookmarks_serialization_result(
    important_file_writer_type: ImportantFileWriterType,
    result: BookmarksSerializationResult,
) {
    record(
        &format!(
            "Bookmarks.BookmarksSerializationResult{}",
            important_file_writer_type_suffix_for_metrics(important_file_writer_type)
        ),
        result as i64,
    );
}

/// Records the time it takes to serialize the bookmark model to a string that will
/// be saved to disk. This time includes encoding the JSON object to a string, and
/// the encryption, if any.
pub fn record_time_to_serialize(
    important_file_writer_type: ImportantFileWriterType,
    delta: TimeDelta,
) {
    record(
        &format!(
            "Bookmarks.Storage.TimeToSerialize{}",
            important_file_writer_type_suffix_for_metrics(important_file_writer_type)
        ),
        delta.in_millis(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(n: i64) -> TimeDelta {
        TimeDelta::from_days(n)
    }

    #[test]
    fn url_load_stats_utilization_and_unused_count() {
        reset_for_test();
        let stats = UrlLoadStats {
            total_url_bookmark_count: 4,
            used_url_bookmark_count: 1,
            avg_num_days_since_added: 7,
            ..UrlLoadStats::default()
        };
        record_url_load_stats_on_profile_load(&stats);
        // (100 * 1 + 4 / 2) / 4 = 25.
        let h = histograms();
        assert_eq!(
            h.samples("Bookmarks.Utilization.OnProfileLoad.PercentageUsed"),
            vec![25]
        );
        assert_eq!(
            h.samples("Bookmarks.Utilization.OnProfileLoad.TotalUsed"),
            vec![1]
        );
        assert_eq!(
            h.samples("Bookmarks.Utilization.OnProfileLoad.TotalUnused"),
            vec![3]
        );
        assert_eq!(h.samples("Bookmarks.Count.OnProfileLoad3"), vec![4]);
        assert_eq!(
            h.samples("Bookmarks.Times.OnProfileLoad.TimeSinceAdded3"),
            vec![7]
        );
        // The most recently used and saved values are unset (SIZE_MAX), so they are
        // not recorded.
        assert_eq!(
            h.total("Bookmarks.Times.OnProfileLoad.MostRecentlyUsedBookmarkInDays"),
            0
        );
    }

    #[test]
    fn url_load_stats_zero_total_records_zero_utilization() {
        reset_for_test();
        let stats = UrlLoadStats {
            used_url_bookmark_count: 2,
            ..UrlLoadStats::default()
        };
        record_url_load_stats_on_profile_load(&stats);
        assert_eq!(
            histograms().samples("Bookmarks.Utilization.OnProfileLoad.PercentageUsed"),
            vec![0]
        );
    }

    #[test]
    fn file_size_at_startup_uses_kilobytes_and_encryption_name() {
        reset_for_test();
        record_file_size_at_startup(StorageFileEncryptionType::ClearText, 5000);
        record_file_size_at_startup(StorageFileEncryptionType::Encrypted, 2048);
        let h = histograms();
        assert_eq!(h.samples("Bookmarks.Storage.FileSizeAtStartup2"), vec![4]);
        assert_eq!(
            h.samples("Bookmarks.Storage.EncryptedFileSizeAtStartup"),
            vec![2]
        );
    }

    #[test]
    fn average_node_size_is_recorded_only_when_non_zero() {
        reset_for_test();
        record_average_node_size_at_startup_if_non_zero(
            StorageFileEncryptionType::ClearText,
            4,
            1000,
        );
        record_average_node_size_at_startup_if_non_zero(
            StorageFileEncryptionType::ClearText,
            0,
            1000,
        );
        record_average_node_size_at_startup_if_non_zero(StorageFileEncryptionType::Encrypted, 4, 0);
        let h = histograms();
        assert_eq!(h.samples("Bookmarks.AverageNodeSize.ClearText"), vec![250]);
        assert_eq!(h.total("Bookmarks.AverageNodeSize.Encrypted"), 0);
    }

    #[test]
    fn url_added_records_actions_and_depth() {
        reset_for_test();
        record_url_bookmark_added(
            BookmarkFolderTypeForUma::BookmarksBar,
            StorageStateForUma::Account,
            2,
        );
        assert_eq!(
            user_actions(),
            vec![
                "Bookmarks.Added".to_owned(),
                "Bookmarks.Added.AccountStorage".to_owned()
            ]
        );
        let h = histograms();
        assert_eq!(h.samples("Bookmarks.ParentFolderType"), vec![0]);
        assert_eq!(h.samples("Bookmarks.UserFolderDepth.UrlAdded"), vec![2]);
    }

    #[test]
    fn bookmark_opened_records_days_since_use_and_add() {
        reset_for_test();
        let now = Time::UNIX_EPOCH + days(100);
        let last_used = Time::UNIX_EPOCH + days(90);
        let added = Time::UNIX_EPOCH + days(10);
        record_bookmark_opened(
            now,
            last_used,
            added,
            StorageStateForUma::LocalOnly,
            true,
            1,
        );
        // A null last-used time is not recorded.
        record_bookmark_opened(
            now,
            Time::default(),
            added,
            StorageStateForUma::LocalOnly,
            false,
            0,
        );
        let h = histograms();
        assert_eq!(h.samples("Bookmarks.Opened.TimeSinceLastUsed"), vec![10]);
        assert_eq!(h.samples("Bookmarks.Opened.TimeSinceAdded"), vec![90, 90]);
        assert_eq!(h.samples("Bookmarks.UserFolderDepth.UrlOpened"), vec![1]);
        assert_eq!(
            user_actions(),
            vec![
                "Bookmarks.Opened".to_owned(),
                "Bookmarks.Opened.LocalStorage".to_owned(),
                "Bookmarks.Opened".to_owned(),
                "Bookmarks.Opened.LocalStorage".to_owned(),
            ]
        );
    }

    #[test]
    fn serialization_names_use_the_writer_suffix() {
        reset_for_test();
        record_bookmarks_serialization_result(
            ImportantFileWriterType::BookmarkStorageEncryptedImmediate,
            BookmarksSerializationResult::EncryptionFailed,
        );
        record_time_to_serialize(
            ImportantFileWriterType::BookmarkStorage,
            TimeDelta::from_millis(12),
        );
        let h = histograms();
        assert_eq!(
            h.samples("Bookmarks.BookmarksSerializationResult.BookmarkStorageEncryptedImmediate"),
            vec![2]
        );
        assert_eq!(
            h.samples("Bookmarks.Storage.TimeToSerialize.BookmarkStorage"),
            vec![12]
        );
    }
}
