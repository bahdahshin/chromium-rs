// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `components/safe_browsing/core/browser/db`, the
//! files of slice 5: the V5 search hashes response, its cache, and the
//! database manager.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `db/v5_get_hash_protocol_manager.h`: `V5GetHashProtocolManager::GetWeakPtr`.
//!   The manager is not shared through a `WeakPtr`. See the differences below.
//! - `db/database_manager.{h,cc}`: `SafeBrowsingDatabaseManager`. It depends on
//!   `V4GetHashProtocolManager`, which no crate has, and on the `Client` type
//!   with its pass key and weak pointers. `V5GetHashProtocolManager` is ported
//!   in this crate. The notification-abuse check and its cancellation are not
//!   written.
//! - The `HistoryService` that sends the deletion notifications is not in this
//!   crate. The cache receives them through `HistoryServiceObserver`.
//!
//! ## Tests not ported
//!
//! - `db/database_manager_unittest.cc`: its class, `SafeBrowsingDatabaseManager`,
//!   is not ported, because it needs `V4GetHashProtocolManager`, which no crate
//!   has. The 11 cases are `CheckNotificationAbuseUrlWrongScheme`,
//!   `CancelNotificationAbuseCheck`,
//!   `GetNotificationAbuseCheckResponse_Abusive`,
//!   `GetNotificationAbuseCheckResponse_NotAbusive`,
//!   `GetNotificationAbuseCheckResponse_NonApiAbuseThreatTypeIgnored`,
//!   `GetNotificationAbuseCheckResponse_V5_NullManagerReturnsTrue`,
//!   `CheckNotificationAbuseUrl_V5_DotOnlyHostReturnsTrue`,
//!   `GetNotificationAbuseCheckResponse_V5_ManagerDestroyedReturnsSafe`,
//!   `CheckNotificationAbuseUrl_CheckContext_PopulatedWhenListenerActive`,
//!   `CheckNotificationAbuseUrl_CheckContext_NulloptWhenNoListener` and
//!   `StopOnUIThreadCancelsPendingNotificationAbuseCheck`. The first four and
//!   the last one are `TEST_P` cases, which run for both the V4 and the V5
//!   manager.
//! - `db/v5_get_hash_protocol_manager_unittest.cc`: all 28 `TEST_F` cases are
//!   ported in `v5_get_hash_protocol_manager/unittest.rs`, with the same inputs
//!   and expected values. The C++ `TestURLLoaderFactory` is a fake loader here,
//!   and the test gives each outcome to the manager. The API key is empty, so
//!   the expected URLs have no `key` parameter.
//! - `db/v5_search_hashes_util_unittest.cc`: all 10 C++ `TEST_F` cases are
//!   ported in the `tests` module of `v5_search_hashes_util.rs`, with the same
//!   inputs and expected values. `GetResourceUrl` is two Rust tests: one with an
//!   empty API key and one with a key that needs escaping. The C++ test reads
//!   the API key from `google_apis`, which the Rust port takes as an argument.
//! - `db/v5_search_hashes_cache_unittest.cc`: all 23 test bodies are ported in
//!   `v5_search_hashes_cache/unittest.rs`. Each `TEST_P` is two Rust tests, with
//!   the suffix `_sbv5` (`kLocalListsUseSBv5` enabled) or `_hprt` (disabled).
//!   `CacheArtificialVerdictWithWarnOnly` has an iOS-only `GTEST_SKIP`, which is
//!   not compiled on Linux, so the test runs in full here.
//!   - `TestHistoryServiceObservation` drives a real `HistoryService` in C++. The
//!     Rust test gives the same `DeletionInfo` notifications to the cache
//!     directly, so the HistoryService's own delivery is not tested here.
//!
//! ## Differences from the C++
//!
//! - `v5_search_hashes_util::get_threat_severity` returns `K_LEAST_SEVERITY`,
//!   and `map_full_hash_detail_to_sb_threat_type` returns `SbThreatType::Safe`,
//!   for the threat types that the C++ handles with `NOTREACHED()`. This port
//!   does not panic there.
//! - `hash_prefix_of` does not check the length of the full hash. The C++
//!   `GetHashPrefix` has a `CHECK_EQ` on the length of 32 bytes.
//! - The `api_key` of `get_resource_url` and the sb-v5 URL prefix are
//!   arguments. The C++ reads them from globals.
//! - `V5SearchHashesCache` gets its clock, feature list, histograms, URL
//!   hashing and the hash-detail relevance check as parameters.
//! - The 30-minute clean-up timer (`cleanup_timer_`, `ScheduleNextCleanUp`) is a
//!   task on a `TaskQueue`. Time moves only with `TaskQueue::fast_forward_by`.
//!   `V5SearchHashesCache::new_with_task_queue` uses the queue as the clock of
//!   the cache, so the timer and the expiry use the same time. `new` takes the
//!   clock as a parameter and creates its own queue for the timer, which
//!   [`V5SearchHashesCache::task_queue`] returns. Dropping the cache, or calling
//!   `shutdown`, cancels the timer.
//! - The clean-up timer keeps a `Weak` pointer to the cache state, so the queue
//!   does not keep the cache alive.
//! - The static `has_artificial_cached_url_` is per thread.
//! - `CacheArtificialV5SearchHashesLookupVerdict` has two overloads in C++. The
//!   Rust names are `cache_artificial_v5_search_hashes_lookup_verdict_for_url`
//!   (URL and threat type) and `cache_artificial_v5_search_hashes_lookup_verdict`
//!   (URL spec and unsafe flag).
//! - `ParseResponse` takes the body as `&[u8]`, since C++ strings may hold any
//!   bytes. Hash prefixes are `Vec<u8>`.
//! - `CacheSearchHashesResponse` skips a full hash whose prefix is not in the
//!   cache. The C++ has `NOTREACHED()` there.
//! - `web_ui/web_ui_info_singleton_event_observer.h`: [`web_ui_info_singleton_event_observer`].
//!   The header is two traits: `WebUiInfoSingletonEventObserver` with 20
//!   methods, and `WebUiInfoSingletonEventObserverDelegate` (the nested
//!   `Delegate` class) with 4. The five `web_ui::` structs that it
//!   takes are defined in `safe_browsing_ui_util.h`, which no crate has, so they
//!   are associated types. The C++ overloads of `Notify...` and
//!   `SendEventToHandler` have distinct Rust names, and `base::DictValue` is
//!   `chromium_base::value::Dict`. The C++ `Notify...` methods that take a
//!   message by non-const pointer (`ClientDownloadRequest*`,
//!   `ClientDownloadResponse*`, `ClientSafeBrowsingReportRequest*`) take a
//!   shared reference here, so an implementation cannot change the message and
//!   a null pointer cannot be passed.
//! - `V5GetHashProtocolManager` sends its requests through the trait
//!   [`v5_get_hash_protocol_manager::V5GetHashLoader`], since `SimpleURLLoader`
//!   is not usable from this crate yet. The owner starts a request with `start`,
//!   and reports its outcome with `on_url_loader_complete(loader_id, outcome)`.
//!   C++ binds the callback to a `WeakPtr`. Here an outcome for a loader id that
//!   is not in flight is ignored, which happens after `shutdown`. `shutdown` and
//!   `Drop` cancel the loaders, and their callbacks do not run.
//! - The C++ globals of the manager are parameters: the clock, the histograms,
//!   `GetSbV5UrlPrefix()` and `google_apis::GetAPIKey()` are in
//!   `V5GetHashEnvironment`. The UMA histograms are `Histograms`.
//! - `IsHashDetailRelevantForLocalChecks` does not have the iOS rule, which
//!   rejects every canary detail. This port is for Linux and ChromeOS.
//! - The `SbThreatType` of `SbThreatTypeSet` (`components_safe_browsing_s4`) is
//!   a different Rust type from the `SbThreatType` of `components_prefs_s2`, with
//!   the same values. The port converts between them.
//! - `CHECK` is an `assert!` with a `# Panics` note. The `WebUIDelegate` methods
//!   take `&self`, and the delegate keeps its own state.
//! - `url_checker/url_checker_delegate.h` is [`url_checker_delegate`]: the
//!   trait `UrlCheckerDelegate`, with all 13 methods. The C++ WebContents
//!   getter is a `&dyn Fn() -> Option<W>`, and a null pointer is `None`. The
//!   `RefCountedThreadSafe` base is left to the caller (`Rc` or `Arc`), and
//!   the IO-thread rule of the C++ comment is not enforced.

pub mod url_checker_delegate;
pub mod v5_get_hash_protocol_manager;
pub mod v5_search_hashes_cache;
pub mod v5_search_hashes_util;
pub mod web_ui_info_singleton_event_observer;
