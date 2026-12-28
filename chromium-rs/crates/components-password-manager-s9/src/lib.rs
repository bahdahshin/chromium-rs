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
//!
//! ## Not ported
//!
//! - `actor_login/internal/actor_login_metrics_helper.{h,cc}`: not written yet.
//!   Its dependencies are in the tree: the UKM entry builder
//!   (`services-network-s8`) and the actor_login metrics enums
//!   (`components-optimization-guide-s11`).
//! - `generation/password_requirements_spec_fetcher_impl.{h,cc}`: not written
//!   yet. Its dependencies are in the tree: `network::SimpleURLLoader`
//!   (`services-network-s7`), `SharedURLLoaderFactory` (`services-network-s1`)
//!   and the fetcher interface (`components-password-manager-s2`).
//! - `password_session_durations_metrics_recorder.{h,cc}`: not written yet. The
//!   recorder observes
//!   a `SyncService`, and reads its state with a `SyncService` trait. The two
//!   traits in the tree differ (`components-sync-s6` has the observer calls,
//!   `components-password-manager-s8` the state query), and no type has both.
//!   `base::UmaHistogramLongTimes` is not in `chromium-base`.
//!
//! ## Tests not ported
//!
//! - The unit tests of the three files above. The C++ test files of this crate
//!   are ported: `sensitive_token_store_unittest.cc` (5 tests),
//!   `field_info_manager_unittest.cc` (8 tests),
//!   `leak_detection_request_utils_unittest.cc` (6 tests),
//!   `commerce_heuristics_data_unittest.cc` (23 tests) and
//!   `csv_password_parser_mojom_traits_unittest.cc` (4 tests).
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

pub mod commerce_heuristics_data;
pub mod csv_password_parser_mojom_traits;
pub mod field_info_manager;
pub mod flag_descriptions;
pub mod leak_detection_request_utils;
pub mod sensitive_token_store;
