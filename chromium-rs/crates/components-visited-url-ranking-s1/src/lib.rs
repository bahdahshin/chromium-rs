// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `components/visited_url_ranking/public`,
//! `components/push_messaging`, `components/upload_list`,
//! `components/translate/core` and `components/payments` listed below.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/visited_url_ranking/public/decoration.h` and `decoration.cc`
//! - `components/visited_url_ranking/public/tab_metadata.h` and `tab_metadata.cc`
//! - `components/visited_url_ranking/public/url_visit.h` and `url_visit.cc`
//! - `components/visited_url_ranking/public/fetch_options.h` and `fetch_options.cc`
//! - `components/push_messaging/app_identifier.h` and `app_identifier.cc`
//! - `components/upload_list/text_log_upload_list.h` and `text_log_upload_list.cc`
//! - `components/translate/core/browser/translate_browser_metrics.h` and `.cc`
//! - `components/translate/core/browser/translate_trigger_decision.h` and `.cc`
//! - `components/translate/core/common/translate_features.h` and `.cc`
//! - `components/payments/content/initialization_task.h` and `.cc`
//! - `components/payments/content/payment_details_converter.h` and `.cc`
//! - `components/payments/core/browser_bound_key_metadata.h` and `.cc`
//! - `components/payments/core/error_strings.cc`
//! - `components/payments/core/secure_payment_confirmation_credential.h` and `.cc`
//!
//! ## Not ported
//!
//! - `ReportTranslateSourceLanguage` and `ReportTranslateTargetLanguage` in
//!   `components/translate/core/browser/translate_browser_metrics.h`: they are
//!   declared in the header, but no definition of them is in the source tree.
//! - The Android-only parts of `url_visit.h` and `fetch_options.cc`: the
//!   `CCTVisit` result type and the Android result type list. The Linux and
//!   ChromeOS parts are ported.
//! - `LegacyGenerateForTesting` in `components/push_messaging/app_identifier_test_support.cc`:
//!   a test-support helper that no ported test uses.
//!
//! ## Tests not ported
//!
//! - `DISABLED_FromPrefValueWithZeroExpiration` in
//!   `components/push_messaging/app_identifier_unittest.cc`: it is disabled
//!   on Linux in the C++, so it is not ported.
//!
//! All other tests of the three C++ unit test files are ported with the same
//! inputs and expected values:
//!
//! - `app_identifier_unittest.cc`: the `TEST_F` tests.
//! - `text_log_upload_list_unittest.cc`: all 30 `TEST_F` tests, including the
//!   `_JSON` variants.
//! - `translate_browser_metrics_unittest.cc`: all 3 `TEST`s.
//!
//! ## Differences from the C++
//!
//! - `Decoration` and `TabMetadata` are plain values. Copying them is `Clone`.
//! - Time, clocks, feature lists and histograms are passed in explicitly:
//!   `&dyn Clock` replaces `Time::Now()`, `&FeatureList` replaces the global
//!   feature list, and `&Histograms` replaces the global UMA recording.
//! - `text_log_upload_list`: a `State` integer outside 0..=3 does not map to a
//!   state, so the upload keeps the default state. Log lines that are not
//!   valid UTF-8 are skipped: a JSON line fails to parse, and a CSV entry whose
//!   upload or local ID is not UTF-8 is skipped, because `UploadInfo` stores
//!   `String`s.
//! - `URLVisitAggregate::get_associated_urls` returns the URLs in fetcher order.
//!   The C++ orders the entries by their address in memory.
//! - `URLVisitAggregate::get_last_visit_time` returns a null `Time` when there
//!   no fetcher has data.
//! - An enum value out of range cannot be put in a Rust enum or set, so those
//!   C++ `EnumSet` inputs are not representable.
//! - `create_fetch_options_for_tab_resumption` takes `is_chromeos: bool`
//!   instead of choosing the platform at compile time.
//! - `translate_trigger_decision` uses a local `LanguageTag` stand-in, because
//!   `base::i18n::LanguageTag` is in no crate yet.
//!   `is_translate_trigger_enabled` cannot tell a command-line override from
//!   another override, so it treats any override that enables the feature as
//!   the command-line one.
//! - `AppIdentifier` uses `SystemRandom` and a local UUID v4 generator, because
//!   `base::Uuid` is in no crate yet. An invalid identifier sets
//!   `user_visible_only` to false. Its accessor checks validity first, so that
//!   value is never read.
//! - `InitializationTask` holds its observers weakly, as the C++ `ObserverList`
//!   does not own them. Observers are `Rc<dyn InitializationTaskObserver>`.
//! - `payment_details_converter` mirrors the blink payment mojom types it reads
//!   (`PaymentDetails`, `PaymentRequestDetailsUpdate` and their members), since
//!   no crate has them. It reuses the existing `AddressErrors` and
//!   `PaymentCurrencyAmount` from `chromium-mojom`.
//! - `error_strings` keeps each message as a `&str` constant, and `ALL` lists
//!   them in the order of the C++ file.
//! - The C++ `base::DCHECK`s become `debug_assert!`s.

pub mod app_identifier;
pub mod browser_bound_key_metadata;
pub mod decoration;
pub mod error_strings;
pub mod fetch_options;
pub mod initialization_task;
pub mod payment_details_converter;
pub mod secure_payment_confirmation_credential;
pub mod tab_metadata;
pub mod text_log_upload_list;
pub mod translate_browser_metrics;
pub mod translate_features;
pub mod translate_trigger_decision;
pub mod url_visit;
