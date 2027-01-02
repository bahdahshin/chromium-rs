// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/browsing_data_remover.h`.
//!
//! The browsing data remover removes the data of a browser context: cookies,
//! cache, downloads and the storage of the sites. The data types and origin
//! types are bit masks, as in C++.
//!
//! Differences from the C++:
//!
//! - The masks are `u64`, and the C++ constants are constants of this module.
//!   The masks that C++ compares with `-1` are `u64::MAX` here.
//! - The observers are `Weak` pointers, which are not owned, as the raw
//!   pointers of the C++ are.
//! - `GetLastUsedBeginTimeForTesting` returns the time by value, not a
//!   reference.
//! - `BrowsingDataFilterBuilder`, `BrowsingDataRemoverDelegate` and
//!   `storage::SpecialStoragePolicy` are associated types. They are classes of
//!   other slices.

use chromium_base::time::Time;
use content_public_s3::storage_partition_config::StoragePartitionConfig;
use std::rc::Weak;
use url_s3::origin::Origin;

/// `BrowsingDataRemover::DataType`: a bit mask of data types.
pub type DataType = u64;

/// `BrowsingDataRemover::OriginType`: a bit mask of origin types.
pub type OriginType = u64;

/// The callback that `SetWouldCompleteCallbackForTesting` takes. It is given
/// the closure that lets the removal task complete.
pub type WouldCompleteCallback = Box<dyn Fn(Box<dyn FnOnce()>)>;

// Storage datatypes.
/// `DATA_TYPE_FILE_SYSTEMS`.
pub const DATA_TYPE_FILE_SYSTEMS: DataType = 1 << 0;
/// `DATA_TYPE_INDEXED_DB`.
pub const DATA_TYPE_INDEXED_DB: DataType = 1 << 1;
/// `DATA_TYPE_LOCAL_STORAGE`.
pub const DATA_TYPE_LOCAL_STORAGE: DataType = 1 << 2;
/// `DATA_TYPE_SERVICE_WORKERS`.
pub const DATA_TYPE_SERVICE_WORKERS: DataType = 1 << 3;
/// `DATA_TYPE_CACHE_STORAGE`.
pub const DATA_TYPE_CACHE_STORAGE: DataType = 1 << 4;
/// `DATA_TYPE_BACKGROUND_FETCH`.
pub const DATA_TYPE_BACKGROUND_FETCH: DataType = 1 << 5;
/// `DATA_TYPE_EMBEDDER_DOM_STORAGE`: the embedder's own storage types.
pub const DATA_TYPE_EMBEDDER_DOM_STORAGE: DataType = 1 << 6;
/// `DATA_TYPE_DOM_STORAGE`: the DOM-accessible storage, as in the clear-site-data
/// specification. The same as the storage types above and the embedder's.
pub const DATA_TYPE_DOM_STORAGE: DataType = DATA_TYPE_FILE_SYSTEMS
    | DATA_TYPE_INDEXED_DB
    | DATA_TYPE_LOCAL_STORAGE
    | DATA_TYPE_SERVICE_WORKERS
    | DATA_TYPE_CACHE_STORAGE
    | DATA_TYPE_EMBEDDER_DOM_STORAGE
    | DATA_TYPE_BACKGROUND_FETCH;

// Other datatypes.
/// `DATA_TYPE_COOKIES`.
pub const DATA_TYPE_COOKIES: DataType = 1 << 7;
/// `DATA_TYPE_CACHE`.
pub const DATA_TYPE_CACHE: DataType = 1 << 8;
/// `DATA_TYPE_DOWNLOADS`.
pub const DATA_TYPE_DOWNLOADS: DataType = 1 << 9;
/// `DATA_TYPE_MEDIA_LICENSES`.
pub const DATA_TYPE_MEDIA_LICENSES: DataType = 1 << 10;
/// `DATA_TYPE_NO_CHECKS`: does not check whether the browser context may
/// delete history or downloads.
pub const DATA_TYPE_NO_CHECKS: DataType = 1 << 11;
/// `DATA_TYPE_AVOID_CLOSING_CONNECTIONS`: a pseudo-datatype. When cookies or
/// the cache are deleted, the active network connections are not closed. The
/// keepalive requests that have no active connection are still cleared.
pub const DATA_TYPE_AVOID_CLOSING_CONNECTIONS: DataType = 1 << 12;
/// `DATA_TYPE_TRUST_TOKENS`: the persistent storage of Trust Tokens.
pub const DATA_TYPE_TRUST_TOKENS: DataType = 1 << 13;
/// `DATA_TYPE_INTEREST_GROUPS`.
pub const DATA_TYPE_INTEREST_GROUPS: DataType = 1 << 16;
/// `DATA_TYPE_INTEREST_GROUPS_INTERNAL`: the internal data of the interest
/// groups, such as the k-anonymity cache and the rate limits.
pub const DATA_TYPE_INTEREST_GROUPS_INTERNAL: DataType = 1 << 20;
/// `DATA_TYPE_DEVICE_BOUND_SESSIONS`.
pub const DATA_TYPE_DEVICE_BOUND_SESSIONS: DataType = 1 << 22;
/// `DATA_TYPE_INTEREST_GROUPS_USER_CLEAR`: the interest group data that is
/// cleared by a user action, but not by clear-site-data.
pub const DATA_TYPE_INTEREST_GROUPS_USER_CLEAR: DataType = 1 << 23;
/// `DATA_TYPE_PREFETCH_CACHE`.
pub const DATA_TYPE_PREFETCH_CACHE: DataType = 1 << 24;
/// `DATA_TYPE_PRERENDER_CACHE`.
pub const DATA_TYPE_PRERENDER_CACHE: DataType = 1 << 25;
/// `DATA_TYPE_LOGICAL_CLEAR`: a modifier for the cache. Where it is safe, the
/// cache is invalidated logically, not deleted from the disk.
pub const DATA_TYPE_LOGICAL_CLEAR: DataType = 1 << 26;
/// `DATA_TYPE_DECLARATIVE_PERFORMANCE_OBSERVER`.
pub const DATA_TYPE_DECLARATIVE_PERFORMANCE_OBSERVER: DataType = 1 << 27;
/// `DATA_TYPE_CONTENT_END`: the embedders add their types after this one.
pub const DATA_TYPE_CONTENT_END: DataType = DATA_TYPE_DECLARATIVE_PERFORMANCE_OBSERVER;
/// `DATA_TYPE_PRIVACY_SANDBOX`: the data of the Privacy Sandbox APIs.
pub const DATA_TYPE_PRIVACY_SANDBOX: DataType = DATA_TYPE_TRUST_TOKENS
    | DATA_TYPE_INTEREST_GROUPS
    | DATA_TYPE_INTEREST_GROUPS_INTERNAL
    | DATA_TYPE_INTEREST_GROUPS_USER_CLEAR;
/// `DATA_TYPE_PRIVACY_SANDBOX_INTERNAL`: the internal data of the Privacy
/// Sandbox APIs.
pub const DATA_TYPE_PRIVACY_SANDBOX_INTERNAL: DataType = DATA_TYPE_INTEREST_GROUPS_INTERNAL;
/// `DATA_TYPE_ON_STORAGE_PARTITION`: the types stored within a storage partition,
/// and not in the profile.
pub const DATA_TYPE_ON_STORAGE_PARTITION: DataType = DATA_TYPE_DOM_STORAGE
    | DATA_TYPE_COOKIES
    | DATA_TYPE_AVOID_CLOSING_CONNECTIONS
    | DATA_TYPE_CACHE
    | DATA_TYPE_PRIVACY_SANDBOX
    | DATA_TYPE_DEVICE_BOUND_SESSIONS
    | DATA_TYPE_PREFETCH_CACHE
    | DATA_TYPE_PRERENDER_CACHE
    | DATA_TYPE_LOGICAL_CLEAR
    | DATA_TYPE_DECLARATIVE_PERFORMANCE_OBSERVER;

// Origin types.
/// `ORIGIN_TYPE_UNPROTECTED_WEB`: web storage origins that the storage
/// partition does not protect.
pub const ORIGIN_TYPE_UNPROTECTED_WEB: OriginType = 1 << 0;
/// `ORIGIN_TYPE_PROTECTED_WEB`: web storage origins that the storage partition
/// protects.
pub const ORIGIN_TYPE_PROTECTED_WEB: OriginType = 1 << 1;
/// `ORIGIN_TYPE_CONTENT_END`: the embedders add their origin types after this
/// one.
pub const ORIGIN_TYPE_CONTENT_END: OriginType = ORIGIN_TYPE_PROTECTED_WEB;

/// `BrowsingDataRemover::Observer`: told when its own removal task is done.
/// Each removal task has one observer, and only that one is called.
pub trait BrowsingDataRemoverObserver {
    /// `OnBrowsingDataRemoverDone`. `failed_data_types` is the set of data
    /// types that were not deleted. It is a subset of the mask that was asked
    /// for.
    fn on_browsing_data_remover_done(&self, failed_data_types: u64);
}

/// `content::BrowsingDataRemover`: removes the browsing data of a browser
/// context.
pub trait BrowsingDataRemover {
    /// `BrowsingDataFilterBuilder`: selects the origins or domains to remove.
    type FilterBuilder: ?Sized;
    /// `BrowsingDataRemoverDelegate`: deletes the data of the embedder.
    type Delegate: ?Sized;
    /// `storage::SpecialStoragePolicy`: the origins that are protected.
    type SpecialStoragePolicy: ?Sized;

    /// `SetEmbedderDelegate`. `None` removes the delegate.
    fn set_embedder_delegate(&self, embedder_delegate: Option<Weak<Self::Delegate>>);

    /// `DoesOriginMatchMaskForTesting`: whether `origin` matches
    /// `origin_type_mask` under `special_storage_policy`. The policy may be
    /// `None`, which the C++ passes as a null pointer.
    fn does_origin_match_mask_for_testing(
        &self,
        origin_type_mask: u64,
        origin: &Origin,
        special_storage_policy: Option<&Self::SpecialStoragePolicy>,
    ) -> bool;

    /// `Remove`: removes the data of the types in `remove_mask` and the origin
    /// types in `origin_type_mask`, within the time range.
    fn remove(&self, delete_begin: Time, delete_end: Time, remove_mask: u64, origin_type_mask: u64);

    /// `RemoveWithFilter`: removes only the entries that match `filter_builder`.
    fn remove_with_filter(
        &self,
        delete_begin: Time,
        delete_end: Time,
        remove_mask: u64,
        origin_type_mask: u64,
        filter_builder: Box<Self::FilterBuilder>,
    );

    /// `RemoveAndReply`: like [`BrowsingDataRemover::remove`], and `observer` is
    /// told when the removal is done.
    fn remove_and_reply(
        &self,
        delete_begin: Time,
        delete_end: Time,
        remove_mask: u64,
        origin_type_mask: u64,
        observer: Weak<dyn BrowsingDataRemoverObserver>,
    );

    /// `RemoveWithFilterAndReply`: like
    /// [`BrowsingDataRemover::remove_with_filter`], and `observer` is told when
    /// the removal is done.
    #[allow(clippy::too_many_arguments)]
    fn remove_with_filter_and_reply(
        &self,
        delete_begin: Time,
        delete_end: Time,
        remove_mask: u64,
        origin_type_mask: u64,
        filter_builder: Box<Self::FilterBuilder>,
        observer: Weak<dyn BrowsingDataRemoverObserver>,
    );

    /// `AddObserver`.
    fn add_observer(&self, observer: Weak<dyn BrowsingDataRemoverObserver>);

    /// `RemoveObserver`. The observer is the one that was added.
    fn remove_observer(&self, observer: &Weak<dyn BrowsingDataRemoverObserver>);

    /// `SetWouldCompleteCallbackForTesting`: `callback` is called just before a
    /// removal task completes. It must call the closure it is given, to let the
    /// task complete.
    fn set_would_complete_callback_for_testing(&self, callback: WouldCompleteCallback);

    /// `GetLastUsedBeginTimeForTesting`: the begin time of the last removal.
    fn get_last_used_begin_time_for_testing(&self) -> Time;

    /// `GetLastUsedRemovalMaskForTesting`. `u64::MAX` before any removal.
    fn get_last_used_removal_mask_for_testing(&self) -> u64;

    /// `GetLastUsedOriginTypeMaskForTesting`. `u64::MAX` before any removal.
    fn get_last_used_origin_type_mask_for_testing(&self) -> u64;

    /// `GetLastUsedStoragePartitionConfigForTesting`.
    fn get_last_used_storage_partition_config_for_testing(&self) -> Option<StoragePartitionConfig>;

    /// `GetPendingTaskCountForTesting`.
    fn get_pending_task_count_for_testing(&self) -> u64;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_type_values_are_frozen() {
        assert_eq!(DATA_TYPE_FILE_SYSTEMS, 1);
        assert_eq!(DATA_TYPE_COOKIES, 1 << 7);
        assert_eq!(DATA_TYPE_DECLARATIVE_PERFORMANCE_OBSERVER, 1 << 27);
        assert_eq!(DATA_TYPE_CONTENT_END, 1 << 27);
        assert_eq!(ORIGIN_TYPE_PROTECTED_WEB, 2);
        assert_eq!(ORIGIN_TYPE_CONTENT_END, 2);
    }

    #[test]
    fn composite_types_are_unions() {
        assert_eq!(
            DATA_TYPE_DOM_STORAGE,
            DATA_TYPE_FILE_SYSTEMS
                | DATA_TYPE_INDEXED_DB
                | DATA_TYPE_LOCAL_STORAGE
                | DATA_TYPE_SERVICE_WORKERS
                | DATA_TYPE_CACHE_STORAGE
                | DATA_TYPE_EMBEDDER_DOM_STORAGE
                | DATA_TYPE_BACKGROUND_FETCH
        );
        assert_eq!(
            DATA_TYPE_PRIVACY_SANDBOX,
            DATA_TYPE_TRUST_TOKENS
                | DATA_TYPE_INTEREST_GROUPS
                | DATA_TYPE_INTEREST_GROUPS_INTERNAL
                | DATA_TYPE_INTEREST_GROUPS_USER_CLEAR
        );
        assert_eq!(
            DATA_TYPE_PRIVACY_SANDBOX_INTERNAL,
            DATA_TYPE_INTEREST_GROUPS_INTERNAL
        );
        // The storage partition types do not include the profile-only types.
        assert_eq!(DATA_TYPE_ON_STORAGE_PARTITION & DATA_TYPE_DOWNLOADS, 0);
        assert_eq!(DATA_TYPE_ON_STORAGE_PARTITION & DATA_TYPE_NO_CHECKS, 0);
        assert_ne!(DATA_TYPE_ON_STORAGE_PARTITION & DATA_TYPE_COOKIES, 0);
        assert_ne!(
            DATA_TYPE_ON_STORAGE_PARTITION & DATA_TYPE_AVOID_CLOSING_CONNECTIONS,
            0
        );
    }
}
