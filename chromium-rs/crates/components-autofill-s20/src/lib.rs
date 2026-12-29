// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of files of Chromium's Autofill, policy and variations components:
//! the card metadata metrics, the OTP delivery state, the desktop BNPL strategy,
//! the form fuzzing producer, the user info fetcher, the Google groups manager
//! and the native country names generator.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `generate_country_native_names.cc` `main`: the ICU locale list is read by the
//!   [`generate_country_native_names::LocaleSource`] trait, not by ICU. The body
//!   of `main` is `generate_country_native_names::run`.
//!
//! ## Tests not ported
//!
//! - `card_metadata_metrics_unittest.cc`: every test in the file is not ported.
//!   Each one drives `AutofillManager` (`components/autofill/core/browser/foundations/autofill_manager.cc`
//!   and `.h`, about 2,000 lines together) through `AutofillMetricsBaseTest`
//!   (`metrics/autofill_metrics_test_base.h`: OnAskForValuesToFillTest,
//!   DidShowAutofillSuggestions, FillOrPreviewCreditCard). The `.cc` file of
//!   `AutofillManager` is in no slice, so the flows that log these histograms
//!   cannot run in this crate. The histograms of this file are ported, and the
//!   tests check them through the functions of [`card_metadata_metrics`].
//!   - `CardMetadataFormEventMetricsTest.LogShownMetrics`
//!   - `CardMetadataFormEventMetricsTest.LogSelectedMetrics`
//!   - `CardMetadataFormEventMetricsTest.LogFilledMetrics`
//!   - `CardMetadataFormEventMetricsTest.LogSubmitMetrics`
//!   - `CardMetadataLatencyMetricsTest.LogMetrics`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithBenefitAvailable_LogSuggestionWithBenefitShown`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithoutBenefitAvailable_DoesNotLogSuggestionWithBenefitShown`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithBenefitAndOneLocalCard_DoesNotLogSuggestionWithBenefitShownWithMultipleServerCards`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithOneBenefitAvailable_LogSuggestionWithBenefitShownWithMultipleServerCards`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithSameBenefitSourceOrIssuerId_LogSuggestionWithBenefitShownWithMultipleServerCards`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithoutBenefitsAvailable_DoesNotLogAnyShownMetrics`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithBenefitAvailable_LogSuggestionWithBenefitSelected`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithoutBenefitAvailable_DoesNotLogSuggestionWithBenefitSelected`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithBenefitAndOneLocalCard_DoesNotLogAnySelectedWithMultipleServerCardMetrics`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithOneBenefitAvailable_LogSuggestionWithBenefitSelectedWithMultipleServerCards`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithOneBenefitAvailable_LogSuggestionWithoutBenefitSelectedWithMultipleServerCards`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithoutBenefitsAvailable_DoesNotLogAnySelectedWithMultipleServerCardMetrics`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithBenefitAvailable_LogSuggestionWithBenefitFilled`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithoutBenefitAvailable_DoesNotLogSuggestionWithBenefitFilled`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithBenefitAndOneLocalCard_DoesNotLogAnyFilledWithMultipleServerCardMetrics`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithOneBenefitAvailable_LogSuggestionWithBenefitFilledWithMultipleServerCards`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithOneBenefitAvailable_LogSuggestionWithoutBenefitFilledWithMultipleServerCards`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithoutBenefitsAvailable_DoesNotLogAnyFilledWithMultipleServerCardMetrics`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithBenefitAvailable_LogSuggestionWithBenefitSubmitted`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithBenefitAvailable_LogSuggestionWithBenefitSubmitted_CvcFieldSelected`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithoutBenefitAvailable_DoesNotLogSuggestionWithBenefitSubmitted`
//!   - `CardBenefitFormEventMetricsTest.Metrics_OneServerCardWithBenefitAndOneLocalCard_DoesNotLogAnySubmittedWithMultipleServerCardMetrics`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithOneBenefitAvailable_LogSuggestionWithBenefitSubmittedWithMultipleServerCards`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithOneBenefitAvailable_LogSuggestionWithoutBenefitSubmittedWithMultipleServerCards`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithoutBenefitsAvailable_DoesNotLogAnySubmittedWithMultipleServerCardMetrics`
//!   - `CardBenefitFormEventMetricsTest.Metrics_MultipleServerCardsWithOneBenefitAvailable_DoesNotLogAnySubmittedWithMultipleServerCardMetrics`
//!   - `CardBenefitFormEventMetricsInvalidBenefitSourceTest.Metrics_OneServerCardsWithInvalidBenefitSource_DoesNotLogAnyServerCardMetrics`
//!   - `CardBenefitFormEventMetricsInvalidBenefitSourceTest.Metrics_MultipleServerCardsWithOneInvalidBenefitSource_DoesNotLogAnyMultipleServerCardMetrics`
//!
//! The other tests are ported with the same inputs and expected values. The
//! `OtpDeliveryTransitionTest.Transition` test has 14 cases, and they are one
//! test function in [`otp_delivery`], which also has `CandidateValidationRules`.
//! The tests of [`desktop_bnpl_strategy`], [`user_info_fetcher`] and
//! [`google_groups_manager`] have the names of the C++ tests in snake case.
//!
//! ## Differences from the C++
//!
//! - The UMA histograms are recorded to a per-thread recorder. Each module
//!   that records has `uma_histograms()` and `clear_uma_histograms()`.
//! - `DesktopBnplStrategy` and `GoogleGroupsManager` get the feature state as a
//!   [`chromium_base::feature::FeatureList`] instead of reading it globally.
//! - The libFuzzer `FuzzedDataProvider` is a trait in
//!   [`form_data_fuzzed_producer`], because the header is not in the tree.
//!   [`form_data_fuzzed_producer::find_nth_unused_renderer_id`] returns `None`
//!   for an index out of range, and leaves the ids unchanged. The C++ indexes
//!   the vector without a check.
//! - [`user_info_fetcher`] holds its delegate in an `Rc`, where the C++ keeps a
//!   raw pointer. The `Authorization` header keeps the whole token, while the
//!   C++ `c_str()` stops at a NUL byte.
//! - [`user_info_fetcher`] takes the network download as the trait
//!   `UserInfoLoader`, because `SimpleURLLoader` is not in the tree. `start`
//!   takes the UserInfo URL as an argument, instead of reading `GaiaUrls`.
//! - [`otp_delivery`] reads a monotonic clock. The C++ `MOCK_TIME` clock is
//!   replaced by a test-only offset, so the expiry tests move the clock forward.
//! - `GoogleGroupsManager::on_sync_shutdown` drops its handles to the service and
//!   the observer, and does not call `remove_observer`. The service is inside its
//!   own notification and cannot be borrowed mutably there. The observer holds
//!   only a `Weak` reference, so it does nothing after the manager is gone.
//! - The `google_groups_manager` tests build their source prefs on a plain
//!   `PrefRegistry`, and register the dogfood pref with the flags of
//!   `register_profile_prefs`. A `PrefRegistrySyncable` cannot give up its
//!   `PrefRegistry`, which the pref service needs.
//! - [`card_metadata_metrics`] has direct tests of its suffix helpers. They are
//!   not C++ tests.
//! - [`autofill_wallet_data_type_controller`] and
//!   [`contact_info_data_type_controller`] are not subclasses. Each holds the
//!   base `DataTypeController` as a field and has the overrides as methods. The
//!   base controller is reached with `base()`. The C++ `Stop`, `LoadModels` and
//!   `GetPreconditionState` overrides are those methods.
//! - The sync service is the trait [`sync_service_handle::SyncServiceHandle`],
//!   because the observer callbacks get `&SyncService` and
//!   `DataTypePreconditionChanged` needs `&mut`. The caller implements it.
//!   The controllers hold it as `Rc<dyn SyncServiceHandle>`.
//! - `ContactInfoDataTypeController::OnStateChanged` does not `CHECK_EQ` the
//!   service it gets with the observed one. The observer is registered with one
//!   service, so the check is true by construction.
//! - `ContactInfoDataTypeController::OnSyncShutdown` forgets the observation
//!   without calling `RemoveObserver`. The C++ `ScopedObservation::Reset()` does
//!   remove it. The observer stays in the service's list, and from then on its
//!   callbacks do nothing. The controller's destructor removes the observer only
//!   while it is still observing.
//! - The feature state of the contact info preconditions is passed to the
//!   constructor as `Rc<FeatureList>`, where the C++ reads the global feature
//!   list. The build is Linux, so the ChromeOS flag of
//!   `IsContactInfoDataTypeForCustomPassphraseUsersEnabled` is `false`.

pub mod autofill_wallet_data_type_controller;
pub mod card_metadata_metrics;
pub mod contact_info_data_type_controller;
pub mod desktop_bnpl_strategy;
pub mod form_data_fuzzed_producer;
pub mod generate_country_native_names;
pub mod google_groups_manager;
pub mod otp_delivery;
pub mod sync_service_handle;
pub mod user_info_fetcher;
