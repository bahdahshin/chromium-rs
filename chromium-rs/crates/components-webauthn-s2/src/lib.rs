// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of the slice `components-webauthn-s2`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/performance_manager/persistence/site_data/exponential_moving_average.{h,cc}`:
//!   [`exponential_moving_average::ExponentialMovingAverage`].
//! - `components/webauthn/core/browser/passkey_change_quota_tracker.{h,cc}`:
//!   [`passkey_change_quota_tracker::PasskeyChangeQuotaTracker`].
//! - `components/sharing_message/sharing_app.{h,cc}`: [`sharing_app::SharingApp`].
//! - `components/sharing_message/sharing_device_source.{h,cc}`:
//!   [`sharing_device_source::SharingDeviceSource`].
//! - `components/webauthn/core/browser/cryptauth_cmtg_device_key_provider.{h,cc}`:
//!   [`cryptauth_cmtg_device_key_provider::CryptauthCmtgDeviceKeyProvider`], with the
//!   interface of `cmtg_device_key_provider.h` in [`cmtg_device_key_provider`].
//! - `components/segmentation_platform/embedder/default_model/compose_promotion.{h,cc}`:
//!   [`compose_promotion::ComposePromotion`].
//! - `components/segmentation_platform/embedder/default_model/url_visit_resumption_ranker.{h,cc}`:
//!   [`url_visit_resumption_ranker::URLVisitResumptionRanker`].
//! - `components/sharing_message/sharing_utils.{h,cc}`: [`sharing_utils`].
//! - `components/language/core/browser/grammatical_gender_service.{h,cc}`:
//!   [`grammatical_gender_service::GrammaticalGenderService`].
//! - `components/language/core/browser/language_usage_metrics.{h,cc}`:
//!   [`language_usage_metrics::LanguageUsageMetrics`].
//! - `components/enterprise/browser/reporting/saas_usage/saas_usage_aggregation_utils.{h,cc}`:
//!   [`saas_usage_aggregation_utils`].
//! - `components/enterprise/browser/reporting/saas_usage/saas_usage_report_factory.{h,cc}`:
//!   [`saas_usage_report_factory::SaasUsageReportFactory`].
//! - `components/enterprise/browser/reporting/startup_command_line_collector.{h,cc}`:
//!   [`startup_command_line_collector::StartupCommandLineCollector`].
//! - `components/sharing_message/sharing_message_data_type_controller.{h,cc}`:
//!   [`sharing_message_data_type_controller::SharingMessageDataTypeController`].
//! - `components/performance_manager/persistence/site_data/site_data_store.h`:
//!   the interface [`site_data_store::SiteDataStore`].
//!
//! ## Not ported
//!
//! These files of the slice are not ported, and their rows in PORTED.tsv say
//! `missing` with the reason:
//!
//! - `components/performance_manager/priority/max_vote_aggregator.cc`: the
//!   aggregator is ported in `components-url-pattern-index-s1`, and it is not
//!   copied here.
//!
//! ## Tests not ported
//!
//! The C++ tests of the ported files are ported, except these:
//!
//! - `components/performance_manager/priority/max_vote_aggregator_unittest.cc`
//!   (388 lines): it belongs with the aggregator in `components-url-pattern-index-s1`.
//! - The tests of the files that are not ported.
//!
//! The tests of the other ported files are ported and use the same inputs and
//! expected values as the C++ tests, with fakes for the services that are not
//! ported in a crate that can be used here.
//!
//! ## Differences from the C++
//!
//! - [`passkey_change_quota_tracker::PasskeyChangeQuotaTracker`] has no
//!   `GetInstance()`. Its eTLD+1 lookup needs the IDNA support and the public
//!   suffix list, which are passed to `new`, and the owner keeps the one tracker.
//! - [`sharing_device_source::SharingDeviceSource`] keeps its ready callbacks in
//!   [`sharing_device_source::SharingDeviceSourceBase`], which the implementor
//!   holds. The callbacks are taken out before they run.
//! - `SharingApp::name` is a `Vec<u16>` and `SharingApp::identifier` is a
//!   `Vec<u8>`, which keeps the C++ `std::u16string` and `std::string` as they are.
//! - [`sharing_utils`] takes the sync state through the trait
//!   `sharing_utils::SharingSyncStatus` and uses a local
//!   `sharing_utils::FcmChannelConfiguration`, because the generated proto has
//!   other fields.
//! - `cryptauth_cmtg_device_key_provider` decodes the key material with a local
//!   base64 decoder that accepts nonzero spare bits, as `base::Base64Decode`
//!   does. The chromium-base `base64_decode` rejects them.
//! - `saas_usage_aggregation_utils::record_navigation` takes the time as a
//!   parameter instead of reading the clock.
//! - `startup_command_line_collector::StartupCommandLineCollector::collect_command_line`
//!   takes the command line as a parameter instead of reading the process one.
//! - The identity manager, the access token source, the HTTP client and the
//!   SyncService are traits here, because the C++ classes are not ported in a
//!   crate that can be used here.
//! - [`sharing_message_data_type_controller::SharingMessageDataTypeController`]
//!   holds the `DataTypeController` of `components-sync-s9` and dereferences to
//!   it. Its `stop` is the override. The base `stop` is reached only through the
//!   dereference.
//! - [`url_visit_resumption_ranker::URLVisitResumptionRanker`] returns no
//!   response for a request with fewer inputs than the schema has, as for an
//!   empty request.
//! - [`saas_usage_aggregation_utils::record_navigation`] keeps a stored protocol
//!   value of a domain that is not a list, and does not add the protocol to it.

pub mod cmtg_device_key_provider;
pub mod compose_promotion;
pub mod cryptauth_cmtg_device_key_provider;
pub mod exponential_moving_average;
pub mod grammatical_gender_service;
pub mod language_usage_metrics;
pub mod passkey_change_quota_tracker;
pub mod saas_usage_aggregation_utils;
pub mod saas_usage_report_factory;
pub mod sharing_app;
pub mod sharing_device_source;
pub mod sharing_message_data_type_controller;
pub mod sharing_utils;
pub mod site_data_store;
pub mod startup_command_line_collector;
pub mod url_visit_resumption_ranker;

#[cfg(test)]
mod segmentation_test_support;
#[cfg(test)]
mod test_prefs;
