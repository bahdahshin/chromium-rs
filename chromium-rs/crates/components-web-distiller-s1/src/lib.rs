// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of `components/web_distiller/core`, `browsing_data`,
//! `wallet`, `login_detection`, `themes`, `payments`, and `language` in this
//! slice.
//!
//! Ported:
//!
//! - `components/web_distiller/core/experiments.h` and `.cc`: [`experiments`].
//! - `components/web_distiller/core/page_features.h` and `.cc`:
//!   [`page_features`].
//! - `components/web_distiller/core/distilled_content_store.h` and `.cc`:
//!   [`distilled_content_store`], with its unit tests.
//! - `components/browsing_data/core/history_notice_utils.h` and `.cc`:
//!   [`history_notice_utils`], with its unit tests.
//! - `components/wallet/core/browser/network/wallet_request.h` and `.cc`:
//!   [`wallet_request`]. It has no unit test.
//! - `components/wallet/core/browser/network/get_details_for_upsert_pass_request.h`
//!   and `.cc`: [`get_details_for_upsert_pass_request`], with its unit tests.
//! - `components/login_detection/oauth_login_detector.h` and `.cc`:
//!   [`oauth_login_detector`], with its unit tests.
//! - `components/themes/cross_device/cross_device_theme_tracker.h`:
//!   [`cross_device_theme_tracker`], with its unit tests. The Android test of
//!   `ThemeTranslationTest` is compiled for Android only.
//! - `components/payments/core/merchant_page_classifier.h` and `.cc`:
//!   [`merchant_page_classifier`], with its unit tests.
//! - `components/language/content/browser/ulp_language_code_locator/s2langquadtree.h`
//!   and `.cc`: [`s2langquadtree`], with its unit tests.
//! - `components/language/core/browser/url_language_histogram.h` and `.cc`:
//!   [`url_language_histogram`], with its unit tests.
//!
//! Also ported, with no slice of its own:
//!
//! - `components/themes/cross_device/theme_translation.h` and `.cc`:
//!   [`theme_translation`], the non-Android side. `TranslateAndroid` and
//!   `TranslateIos` are ported; `TranslateDesktop` and the Android
//!   `TranslateIos` are for Android only and are not ported.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/themes/cross_device/theme_translation.cc`, `TranslateDesktop`
//!   and the Android `TranslateIos`: `BUILDFLAG(IS_ANDROID)` only.
//!
//! The C++ `merchant_page_classifier.cc` records no UMA and no UKM histogram:
//! the code only has a note about them. Nothing of the classification is recorded
//! here either.
//!
//! The rows of these files in `PORTED.tsv` say `other-system` where a function
//! is for Android only.
//!
//! ## Tests not ported
//!
//! - `page_features_unittest.cc`, `TestCalculateDerivedFeatures`: it reads
//!   `components/test/data/web_distiller/derived_features.json` and
//!   `core_features.json`, which are not in the source tree.
//! - `cross_device_theme_tracker_unittest.cc`, the Android test
//!   `TranslateDesktopAndIosNormalizeNtpBackgroundUrl`: it is compiled for
//!   Android only.
//!
//! ## Differences from the C++
//!
//! - Protobuf messages that the C++ takes from `.pb.h` files that are not
//!   generated in `chromium-proto` are stand-ins in this crate.
//!   `distilled_content_store` uses the trait [`distilled_content_store::DistilledArticle`]
//!   for `DistilledArticleProto`. [`wallet_api`] holds the messages of
//!   `client_info.proto` and `api_v1.proto`, written by hand with the
//!   field numbers of the .proto files.
//! - Interfaces that are in other crates or not ported are traits here:
//!   `SyncService` and `WebHistoryService` ([`history_notice_utils`]),
//!   `ThemeSyncBridge` ([`cross_device_theme_tracker`]), `Regex` and
//!   `RegexCompiler` ([`merchant_page_classifier`]), and
//!   `SerializedLanguageTree` with `S2Cell` ([`s2langquadtree`], since `S2CellId`
//!   is in no crate).
//! - `s2langquadtree`: `S2CellId` is the trait `S2Cell` with `level` and
//!   `child_position`, and `std::bitset` is a `Vec<bool>`.
//! - `url_language_histogram`: `base::Time::Now()` is not in `chromium-base`,
//!   so the fixture uses a fixed time instead of two hours ago.
//! - `merchant_page_classifier`: RE2 is not in the source tree, so the test
//!   regexes use a small backtracking matcher in the test code.
//! - `wallet_request`: `net::HttpRequestHeaders` is a list of pairs, the
//!   request content is `Vec<u8>`, and `base::TimeDelta` is a
//!   `std::time::Duration`. `version_info::GetVersionNumber()` is not in a
//!   crate, so the version is a parameter of
//!   [`wallet_request::build_client_info`] and of the request constructor.
//!   `BUILDFLAG(IS_CHROMEOS)` is the `chromeos` feature of this crate, and
//!   `GetPlatform()` checks it before Linux, as the C++ does.
//! - The wallet messages of `client_info.proto` and `api_v1.proto` are in
//!   [`wallet_api`], since chromium-proto has no module for them.
//! - `get_details_for_upsert_pass_request`: the HTTP response body is a `String`
//!   here, so the test's non-UTF-8 token bytes are replaced by valid UTF-8.
//! - `oauth_login_detector`: the registry-controlled domain and IDNA checks take
//!   `SuffixSet` and `Idna` trait objects, from `net-base-s1` and
//!   `third-party-api`.
//! - `base::FieldTrialList::FindFullName` is not in `chromium-base`.
//!   [`experiments::get_distiller_heuristics_type`] takes a
//!   [`experiments::FieldTrialList`] instead, and the process command line as
//!   an argument.
//! - `NOTREACHED()` for an unknown `--reader-mode-heuristics` value is a panic.
//! - The regular expressions `\w+`, `\d+`, `\/.` and `[^\w/]` of
//!   `CountMatches` are written out by hand. `\w` and `\d` are ASCII only, as in
//!   RE2. The URL path is converted with `String::from_utf8_lossy` before it is
//!   counted, so a byte that is not UTF-8 counts as one U+FFFD character.
//!   Lengths are still byte lengths, as in C++.
//! - `CalculateDerivedFeaturesFromJSON` parses with the Chromium extensions
//!   (`JSON_PARSE_CHROMIUM_EXTENSIONS`), as the C++ does.
//! - The two `CalculateDerivedFeatures` overloads have different names:
//!   [`page_features::calculate_derived_features`] and
//!   [`page_features::calculate_derived_features_with_moz_scores`].

pub mod cross_device_theme_tracker;
pub mod distilled_content_store;
pub mod experiments;
pub mod get_details_for_upsert_pass_request;
pub mod history_notice_utils;
pub mod merchant_page_classifier;
pub mod oauth_login_detector;
pub mod page_features;
pub mod s2langquadtree;
pub mod theme_translation;
pub mod url_language_histogram;
pub mod wallet_api;
pub mod wallet_request;
