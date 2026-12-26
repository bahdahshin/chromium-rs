// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/autofill/core/common` and of
//! `components/autofill/core/browser`: the logging, the metrics, the feature
//! flags and the small data types of Autofill payments.
//!
//! C++ files covered:
//!
//! - `components/autofill/core/common/autofill_constants.h` and `.cc` as
//!   [`autofill_constants`]
//! - `components/autofill/core/common/autofill_payments_features.h` and `.cc`
//!   as [`autofill_payments_features`]
//! - `components/autofill/core/common/html_field_types.h` and `.cc` as
//!   [`html_field_types`]
//! - `components/autofill/core/common/unique_ids.h` and `.cc` as
//!   [`unique_ids`]
//! - `components/autofill/core/common/logging/log_macros.h` as
//!   [`logging::log_macros`]
//! - `components/autofill/core/common/logging/log_buffer.h` and `.cc` as
//!   [`logging::log_buffer`]
//! - `components/autofill/core/browser/data_model/transliterator.h` and `.cc` as
//!   [`transliterator`]
//! - `components/autofill/core/browser/data_model/valuables/loyalty_card.h` and
//!   `.cc` as [`loyalty_card`]
//! - `components/autofill/core/browser/filling/field_filling_skip_reason.h` and
//!   `.cc` as [`field_filling_skip_reason`]
//! - `components/autofill/core/browser/integrators/one_time_tokens/otp_manager.h`
//!   as [`otp_manager`]
//! - `components/autofill/core/browser/integrators/password_form_classification.h`
//!   as [`password_form_classification`]
//! - `components/autofill/core/browser/metrics/autofill_in_devtools_metrics.h`
//!   and `.cc` as [`metrics::autofill_in_devtools_metrics`]
//! - `components/autofill/core/browser/metrics/form_events/form_events.h` as
//!   [`metrics::form_events`]
//! - `components/autofill/core/browser/metrics/loyalty_cards_metrics.h` and
//!   `.cc` as [`metrics::loyalty_cards_metrics`]
//! - `components/autofill/core/browser/metrics/payments/card_info_retrieval_enrolled_metrics.h`
//!   and `.cc` as [`metrics::payments::card_info_retrieval_enrolled_metrics`]
//! - `components/autofill/core/browser/metrics/payments/cvc_storage_metrics.h`
//!   and `.cc` as [`metrics::payments::cvc_storage_metrics`]
//! - `components/autofill/core/browser/metrics/payments/wallet_usage_data_metrics.h`
//!   and `.cc` as [`metrics::payments::wallet_usage_data_metrics`]
//! - `components/autofill/core/browser/ml_model/autofill_ai/autofill_ai_model_executor.h`
//!   as [`ml_model::autofill_ai::autofill_ai_model_executor`]
//! - `components/autofill/core/browser/payments/autofill_error_dialog_context.h`
//!   and `.cc` as [`payments::autofill_error_dialog_context`]
//! - `components/autofill/core/browser/payments/client_behavior_constants.h` as
//!   [`payments::client_behavior_constants`]
//! - `components/autofill/core/browser/payments/payments_customer_data.h` as
//!   [`payments::payments_customer_data`]
//! - `components/autofill/core/browser/payments/unmask_auth_flow_type.h` as
//!   [`payments::unmask_auth_flow_type`]
//!
//! ## State
//!
//! This crate has not been accepted, because eight C++ tests that need the
//! autofill manager are not ported, and the tests of the transliterator check
//! other values than the C++ tests.
//!
//! ## Not ported
//!
//! - Features that the C++ defines only for iOS or Android. They are declared
//!   in `autofill_payments_features.h` but not defined on Linux, so this crate
//!   does not have them: `kAutofillEnableBottomSheetScanCardAndFill`,
//!   `kAutofillIgnoreEmptyCvcsInSyncBridge` and
//!   `kAutofillSaveCardBottomSheetStrikeLimitIos` (iOS),
//!   `kMaxStrikesForSaveCardBottomSheetIos` (iOS, a parameter),
//!   `kAutofillSyncEwalletAccounts`, `kAutofillEnableRemoveBillingAddressEditFromPaymentsSettings`
//!   and `kAutofillTouchToFillPaymentsBindTargetFieldIds` (Android).
//! - `kAutofillParseVcnCardOnFileStandaloneCvcFields` is declared in
//!   `autofill_payments_features.h`, but no `.cc` of the source tree defines it,
//!   so this crate has no feature of that name.
//! - The `LOG_AF` macro, `Voidify` and the `Null` stream of `LoggerTraits`.
//!   [`logging::log_macros::log_af`] replaces them, see the differences below.
//! - The `static_assert` in the default `LoggerTraits`. It only tells the
//!   programmer to include another header.
//! - The `TransliteratorFactory` implementation for ICU. The crate takes ICU
//!   through [`transliterator::TransliteratorFactory`].
//! - `FormStructure`, `FormFieldData`, `FormData` and the annotated page content
//!   proto. They are not in any crate yet, so the traits take them as associated
//!   types.
//! - The `DCHECK`s that the C++ compiles only in debug builds. The Rust keeps
//!   the ones of `log_buffer.cc` as `debug_assert!`s.
//!
//! ## Tests not ported
//!
//! - `components/autofill/core/browser/metrics/payments/card_info_retrieval_enrolled_metrics_unittest.cc`:
//!   `CardInfoRetrievalEnrolledMetricsTest.LogShownMetrics`,
//!   `CardInfoRetrievalEnrolledMetricsTest.LogSelectedMetrics`,
//!   `CardInfoRetrievalEnrolledMetricsTest.LogFilledMetrics` and
//!   `CardInfoRetrievalEnrolledMetricsTest.LogSubmitMetrics`. They drive
//!   `AutofillManager` through its test fixture (`OnAskForValuesToFillTest`,
//!   `DidShowAutofillSuggestions`, `FillOrPreviewCreditCard`, `SubmitForm`).
//!   The samples they count are written by the form event logger of the C++
//!   `browser/metrics` code (`CreditCardFormEventLogger`, which decides which
//!   event follows each manager call), and the manager calls go through
//!   `BrowserAutofillManager`. Neither is ported in any crate, so the tests
//!   cannot be run here, and a fake logger would only repeat the expected
//!   values. The functions the tests check are ported, see
//!   [`metrics::payments::card_info_retrieval_enrolled_metrics`]. This is not
//!   one of the reasons that the porting rules allow, so these two test files
//!   stay open until the slice that ports the logger and the manager exists.
//! - `components/autofill/core/browser/metrics/payments/cvc_storage_metrics_unittest.cc`:
//!   `CvcStorageMetricsTest.LogShownMetrics`, `CvcStorageMetricsTest.LogSelectedMetrics`,
//!   `CvcStorageMetricsTest.LogFilledMetrics` and `CvcStorageMetricsTest.LogSubmitMetrics`
//!   (parameterized). They drive `AutofillManager` in the same way, for the same
//!   reason.
//!
//! The other tests are ported: `transliterator_unittest.cc`,
//! `loyalty_card_unittest.cc`, `wallet_usage_data_metrics_unittest.cc`,
//! `log_buffer_unittest.cc` and `unique_ids_unittest.cc`. See the differences
//! below for two of them.
//!
//! ## Differences from the C++
//!
//! - The default states of the features are those of a Linux desktop build:
//!   `IS_LINUX` is set, and `IS_CHROMEOS` is not set. Where the C++ conditions
//!   list ChromeOS only, the Linux default is the one of the `#else` branch.
//! - Feature states are read from a `FeatureList` that the caller passes in,
//!   not from a global one.
//! - [`transliterator`]: ICU is a trait. The cache of transliterators is a
//!   [`transliterator::TransliteratorCache`] that the caller owns, not a global
//!   map with a lock. Its tests use a stand-in for ICU whose transliterator
//!   only lowercases the text, so the expected values that depend on ICU's
//!   rules are not checked. The tests check the logic of this file: the country
//!   and feature choice, the empty value, the cache, the fallback to lower case
//!   and the direction of the alternative-name transliterations, by the ICU
//!   rules that are chosen for them.
//!   The C++ expectations that are not checked for this reason are: "ā" to "a"
//!   in `RemoveDiacriticsAndConvertToLowerCase`, `ABC.Ó` to "abc.o" in the
//!   default transliteration test, "ä_ö_ü_ß" to "a_o_u_ss" for an empty country, and
//!   "ä_ö_ü_ß" and "Ä_Ö_Ü_ß" to "ae_oe_ue_ss" for `DE`. The Rust tests check the
//!   rules that are chosen for them instead.
//! - [`logging::log_buffer`]: the `operator<<` overloads are methods that return
//!   `&mut Self`, for example `buffer.tag("div").text("x").ctag()`. `Tag`,
//!   `CTag`, `Attrib`, `Br`, `Tr` and `SetParentTagContainsPII` are not types;
//!   they are method calls. The `LogTableRowBuffer` writes a cell with
//!   [`logging::log_buffer::LogTableRowBuffer::cell`], which takes a closure.
//!   A `LogBuffer` built with `with_active(false)` ignores everything, and
//!   `retrieve_result` gives `None` for it. Numbers are written with
//!   `to_string()`, so floats use Rust's shortest form.
//! - [`logging::log_macros::log_af`] takes a closure. The closure does not run
//!   when the logger is not active, so the values it writes are not computed.
//! - [`unique_ids`]: an empty `UnguessableToken` is `None`. `FillId::create`
//!   uses the system random source. The renderer ids are 64 bits; the iOS
//!   32-bit ids are not ported.
//! - [`html_field_types`] returns `&'static str`, and [`field_filling_skip_reason`]
//!   returns `Option<&'static str>`. For the `Unknown` reason, which the C++
//!   reaches only through `NOTREACHED()`, it returns `None`.
//! - [`loyalty_card::LoyaltyCard::get_affiliation_category`] takes a
//!   `UrlEnv`, which has the IDNA and public suffix list. It uses no extra
//!   public suffixes. `record_loyalty_card_used` saturates the use count at
//!   `i64::MAX`. `set_metadata` panics if the ids differ, as the C++ `CHECK_EQ`
//!   does.
//! - [`metrics`]: the functions take the [`chromium_base::metrics::Histograms`]
//!   that they record into. `on_devtools_test_addresses_accepted` records the
//!   event, and records the country only if it is one of the six countries. The
//!   C++ `NOTREACHED()` is not a sample.
//! - The wallet usage count takes the size of the container as a `usize`, because
//!   the container type is not in this crate. The wallet test records the count
//!   that its two usage data entries give, `2`, and does not build the entries.
//! - [`ml_model::autofill_ai::autofill_ai_model_executor::AutofillAiModelExecutor`]
//!   is a trait with `KeyedService` as its supertrait. Its `GetWeakPtr` is a
//!   `where Self: Sized` method, so the trait is not used as a trait object for
//!   it.
//! - [`otp_manager::OtpManager`] takes the form and the field as associated
//!   types. Its callback is a `Box<dyn FnOnce>`.
//! - [`payments::payments_customer_data::PaymentsCustomerData::new`] takes a
//!   `&str`. [`payments::autofill_error_dialog_context::AutofillErrorDialogContext`]
//!   has a `Default` that is the C++ default (`kTypeUnknown`).

pub mod autofill_constants;
pub mod autofill_payments_features;
pub mod field_filling_skip_reason;
pub mod html_field_types;
pub mod logging;
pub mod loyalty_card;
pub mod metrics;
pub mod ml_model;
pub mod otp_manager;
pub mod password_form_classification;
pub mod payments;
pub mod transliterator;
pub mod unique_ids;
