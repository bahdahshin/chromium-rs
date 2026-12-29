// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's
//! `components/password_manager/core/browser/actor_login/internal` and related
//! directories.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/password_manager/core/browser/actor_login/sensitive_token_store.{h,cc}`
//!   as [`sensitive_token_store`].
//! - `components/password_manager/core/browser/field_info_manager.{h,cc}` as
//!   [`field_info_manager`]. The timers are tasks on a `TaskQueue`.
//! - `components/password_manager/core/browser/leak_detection/leak_detection_request_utils.{h,cc}`
//!   as [`leak_detection_request_utils`].
//! - `components/password_manager/services/csv_password/public/mojom/csv_password_parser_mojom_traits.{h,cc}`
//!   as [`csv_password_parser_mojom_traits`].
//! - `components/commerce/core/commerce_heuristics_data.{h,cc}` as
//!   [`commerce_heuristics_data`].
//! - `components/commerce/core/flag_descriptions.{h,cc}` as [`flag_descriptions`].
//! - `actor_login/internal/actor_login_metrics_helper.{h,cc}` as
//!   [`actor_login_metrics_helper`].
//! - `generation/password_requirements_spec_fetcher_impl.{h,cc}` as
//!   [`password_requirements_spec_fetcher_impl`].
//! - `password_session_durations_metrics_recorder.{h,cc}` as
//!   [`password_session_durations_metrics_recorder`].
//!
//! ## Not ported
//!
//! - Nothing in the files of this crate is missing.
//!
//! ## Tests not ported
//!
//! - The C++ test files of this crate are ported: `sensitive_token_store_unittest.cc`
//!   (5 tests), `field_info_manager_unittest.cc` (8 tests),
//!   `leak_detection_request_utils_unittest.cc` (6 tests),
//!   `commerce_heuristics_data_unittest.cc` (23 tests),
//!   `csv_password_parser_mojom_traits_unittest.cc` (4 tests) and
//!   `generation/password_requirements_spec_fetcher_unittest.cc` (6 tests:
//!   `FetchData`, `FetchDataInterleaved`, `FetchDataWithoutURLLoaderFactory`,
//!   and the three `StopDispatchingBatchedCallbacksWhenDestroyedOn...` tests).
//! - No C++ unit test exists for `password_session_durations_metrics_recorder`
//!   or for `actor_login_metrics_helper`. The Rust test modules of the helper
//!   check its histogram samples. The Rust tests of the recorder use a fake
//!   sync service, and check the samples of the states and the durations. The
//!   durations come from the process clock, so those tests check ranges.
//! - No `flag_descriptions` test exists in C++. The Rust test there checks the
//!   constants against the `.cc` file.
//!
//! ## Differences from the C++
//!
//! - `SensitiveTokenStore` is not `SequenceChecked`. Rust's `&mut self` and
//!   `&self` receivers already keep one owner at a time, so the
//!   `DCHECK_CALLED_ON_VALID_SEQUENCE` calls are not ported.
//! - `Token` is a `String` newtype. Its `Default` value is the empty token, as
//!   in C++.
//! - Token text is `<prefix><UnguessableToken as hex>`, produced from
//!   `chromium_base::token::SystemRandom`.
//! - `Payload` is an enum with one variant, in place of `std::variant`.
//! - `FieldInfo::value` is `Vec<u16>` (`std::u16string`). The lowercasing is
//!   done per code point, with `char::to_lowercase`. The ICU context rules are
//!   not applied, such as the final sigma. Unpaired surrogates are kept.
//! - `FieldInfoManager` takes the `TaskQueue` that its timers run on. The
//!   `PSL` matching takes the `UrlFunctions` value and the suffix list as
//!   arguments, because C++ reads a process-wide list. The tests use the
//!   suffixes `com` and `org` in place of the full list.
//! - The timer callback removes the oldest entry, as the C++ callback does,
//!   and not the entry whose timer fired.
//! - Mojo serialization is not in Rust. The csv tests convert the value to the
//!   Mojo struct and read it back. `read` refuses a message that has an empty
//!   URL and no `invalid_url`, where the C++ `DCHECK` is only checked in debug
//!   builds.
//! - `re2::RE2` is represented by `commerce_heuristics_data::Re2`, which keeps
//!   the pattern text and the case option. Matching is done by the callers, with
//!   the RE2 library, which is not in the tree. `GetInstance()` is a
//!   thread-local value, used with `CommerceHeuristicsData::get_instance`.
//! - `GetHintHeuristicsJSONForDomain` returns nothing for a domain whose value
//!   is not a dictionary. `to_json` does not check the depth limit that
//!   `WriteJson` checks.
//! - The leak detection functions do their work at once on the calling thread.
//!   Their replies are posted to a `TaskQueue`, which is how the thread pool
//!   reply is delivered in C++. `CancelableTaskTracker` drops the replies that
//!   have not run. The overload with a tracker is named
//!   `prepare_single_leak_request_data_with_key`.
//! - The elliptic-curve cipher is the trait `CommutativeCipher` of
//!   `components-password-manager-s3`. The tests use a fake of it, which XORs
//!   the body with a keystream of the key behind a marker byte, so that random
//!   bytes do not decrypt. The C++ tests use the real cipher.
//! - `RequestAccessToken` takes the trait `IdentityManagerForLeakDetection`
//!   with an associated `Fetcher` type.
//! - `AnalyzeResponse` does not write the crash dump of the C++ code when more
//!   than one prefix matches. The result is `Leaked`, as in C++.
//! - `LeakDetectionInitiator` is the enum of `components-password-manager-s7`.
//! - `CommerceHeuristicsData::get_instance` is not reachable from other threads.
//! - The fetcher takes what C++ reads from globals or from the constructor
//!   arguments of the network stack: the URL loader (`Option<Rc<dyn
//!   SpecDownloader>>`, `None` for no loader), the MD5 primitives
//!   ([`ObsoletePrimitives`](crypto_obsolete_s1::primitives::ObsoletePrimitives)),
//!   the public suffix list (`Rc<dyn SuffixSet>`) and the `TaskQueue` that runs
//!   the timeout. The download is a `SpecDownloader` trait, so that the tests
//!   use a fake of the network. The fetcher does not use `SimpleURLLoader` of
//!   `services-network-s7`. The request is sent without credentials, and the body is
//!   read without a size limit, as in C++. An HTTP error gives no body, as
//!   `SimpleURLLoader` does. `ResultCode` is kept, but it is not seen by the
//!   callbacks, as in C++, where `TriggerCallback` does not record it. The
//!   `VLOG` messages and `start_of_request` are not ported: C++ never reads
//!   that time.
//! - The fetcher's `DCHECK(origin.is_valid())` is not ported, so an invalid
//!   origin gives `ErrorInvalidOrigin` in release and debug builds alike.
//! - The tests of the fetcher compute MD5 with a reference function of the
//!   test module, since the reference MD5 of `crypto-obsolete-s1` is only in
//!   that crate's tests. The expected prefixes in the tests
//!   are the ones of the C++ comments (`echo ... | md5sum`). The punycode
//!   host of the `Test punycoding` case goes through a test-only IDNA, since
//!   `url-parse-s1` has no ICU; it is RFC 3492.
//! - The recorder observes a sync service through the trait
//!   [`SyncServiceObservation`](password_session_durations_metrics_recorder::SyncServiceObservation),
//!   which holds the `AddObserver` and `RemoveObserver` calls. It reads the
//!   state through `components-password-manager-s8`. The histograms are a
//!   [`Histograms`](chromium_base::metrics::Histograms) sink, given in ms as
//!   `UmaHistogramLongTimes` gives them: the 1 ms to 1 h buckets are applied by
//!   the histogram backend. The enum of the metrics suffix is the one of
//!   `components-password-manager-s5`; the state is converted to it.
//!   `OnSyncShutdown` panics, as its `NOTREACHED()` does.
//! - The helper takes a [`Clock`](chromium_base::time::Clock) for
//!   `TimeTicks::Now()`, and a `Histograms` sink. The UKM entry is built with
//!   the event name `Actor.Login`, and the metric names are the setter names
//!   of `ukm_builders.h` without `Set`, since the generated header is not in
//!   the tree. Boolean metrics are recorded as 1. The `Histograms` sink takes
//!   the raw sample, so the buckets of `UmaHistogramExactLinear` for
//!   `NumAccountsShown` (exclusive maximum 4) are not modelled. The time of
//!   `OnAccountChosen` is not stored, as C++ never reads it. The `CHECK` in
//!   `OnGetCredentialsCompleted` is a panic.

pub mod actor_login_metrics_helper;
pub mod commerce_heuristics_data;
pub mod csv_password_parser_mojom_traits;
pub mod field_info_manager;
pub mod flag_descriptions;
pub mod leak_detection_request_utils;
pub mod password_requirements_spec_fetcher_impl;
pub mod password_session_durations_metrics_recorder;
pub mod sensitive_token_store;
