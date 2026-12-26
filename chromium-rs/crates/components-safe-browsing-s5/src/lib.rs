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
//! - `db/v5_get_hash_protocol_manager.{h,cc}`: the V5 SearchHashes protocol
//!   manager (network requests, backoff, WebUI listeners).
//! - `db/database_manager.{h,cc}`: `SafeBrowsingDatabaseManager`. It depends on
//!   `V4GetHashProtocolManager` and `V5GetHashProtocolManager`, which are not
//!   ported, and on the `Client` callbacks of other components. Its
//!   `OnCheckNotificationAbuseUrlResult` and cancellation logic are not written.
//! - `url_checker/url_checker_delegate.h`: not written. Its methods take
//!   `content::WebContents` (`content-public-s3`),
//!   `security_interstitials::UnsafeResource` (`components-prefs-s2`) and
//!   `net::HttpRequestHeaders` (`net-http-s1`).
//! - `web_ui/web_ui_info_singleton_event_observer.h`: the trait has about 20
//!   methods over proto messages from several slices, and `base::DictValue`
//!   events. Not written.
//! - The `HistoryService` that sends the deletion notifications is not in this
//!   crate. The cache receives them through `HistoryServiceObserver`.
//!
//! ## Tests not ported
//!
//! - `db/database_manager_unittest.cc`, `db/v5_get_hash_protocol_manager_unittest.cc`:
//!   their classes are not ported.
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

pub mod v5_search_hashes_cache;
pub mod v5_search_hashes_util;
