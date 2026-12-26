// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of `components/autofill/core/browser/integrators`,
//! `components/autofill/core/browser/actor`, `geo`, `data_model/autofill_ai`,
//! `metrics/payments`, `ml_model/logging`, `payments`,
//! `components/omnibox`, and `components/web_package`, as far as this slice has
//! them.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/autofill/core/browser/integrators/actor/actor_form_filling_types.h`
//!   and `.cc`: [`actor_form_filling_types`].
//! - `components/autofill/core/browser/actor/actor_form_filling_service.h`:
//!   [`actor_form_filling_service`].
//! - `components/autofill/core/browser/data_model/autofill_ai/date_info.h` and
//!   `.cc`: [`date_info`].
//! - `components/autofill/core/browser/geo/alternative_state_name_map.h` and `.cc`:
//!   [`alternative_state_name_map`].
//! - `components/autofill/core/browser/geo/country_data.h` and `.cc`:
//!   [`country_data`].
//! - `components/autofill/core/browser/geo/state_names.h` and `.cc`:
//!   [`state_names`].
//! - `components/autofill/core/browser/integrators/custom_form_controls/custom_form_control_script_index.h`
//!   and `.cc`: [`custom_form_control_script_index`].
//! - `components/autofill/core/browser/metrics/payments/omnibox_autofill_metrics.h`
//!   and `.cc`: [`omnibox_autofill_metrics`].
//! - `components/autofill/core/browser/metrics/payments/virtual_card_standalone_cvc_suggestion_metrics.h`
//!   and `.cc`: [`virtual_card_standalone_cvc_suggestion_metrics`].
//! - `components/autofill/core/browser/ml_model/logging/ml_log_router.h` and `.cc`:
//!   [`ml_log_router`].
//! - `components/autofill/core/browser/payments/otp_unmask_delegate.h`:
//!   [`otp_unmask_delegate`].
//! - `components/autofill/core/browser/payments/otp_unmask_result.h`:
//!   [`otp_unmask_result`].
//! - `components/autofill/core/browser/payments/payments_requests/payments_request_constants.h`:
//!   [`payments_request_constants`].
//! - `components/autofill/core/browser/payments/risk_data_loader.h`:
//!   [`risk_data_loader`].
//! - `components/omnibox/browser/aim_eligibility_service_features.h` and `.cc`:
//!   [`aim_eligibility_service_features`].
//! - `components/omnibox/browser/lens_suggest_inputs_utils.h`:
//!   [`lens_suggest_inputs_utils`].
//! - `components/omnibox/browser/omnibox_metrics_constants.h`:
//!   [`omnibox_metrics_constants`].
//! - `components/omnibox/browser/on_device_tail_model_executor_constants.h`:
//!   [`on_device_tail_model_executor_constants`].
//! - `components/omnibox/common/omnibox_focus_state.h`: [`omnibox_focus_state`].
//! - `components/web_package/signed_web_bundles/ecdsa_p256_public_key.h` and `.cc`:
//!   [`ecdsa_p256_public_key`].
//! - `components/web_package/signed_web_bundles/ed25519_public_key.h` and `.cc`:
//!   [`ed25519_public_key`].
//! - `components/web_package/web_bundle_utils.h` and `.cc`: [`web_bundle_utils`].
//!
//! ## Not ported
//!
//! - `ActorFormFillingServiceImpl`, the implementation of the service interface.
//!   It is not in this slice. Only the interface is here, as the trait
//!   [`actor_form_filling_service::ActorFormFillingService`].
//! - The autofill client (`AutofillClient`). No crate has it. The service takes
//!   it as the associated type `Client`.
//! - ICU's date formatting. [`date_info::IcuDateFormatter`] is the trait the
//!   caller implements.
//! - RE2. [`custom_form_control_script_index::Re2Library`] is the trait the caller
//!   implements. The regex semantics of RE2 are not ported.
//! - The point check of BoringSSL's `crypto::keypair::PublicKey::FromEcP256Point`.
//!   It is the trait [`ecdsa_p256_public_key::EcP256PointLibrary`].
//! - The public suffix list and the IDNA tables of Chromium. The caller gives
//!   them through [`custom_form_control_script_index::IndexDeps`].
//! - The mojo `DefaultConstruct` tag as a type. It is the constructor
//!   `from_default_construct_tag`, which is only used by the mojo traits.
//! - The background sequence of `CustomFormControlScriptIndex::InitializeFromDirectory`
//!   (`base::ThreadPool`) and the sequence checks. The read is synchronous.
//! - The `base::Uuid` class. Only the check that `base/uuid.cc` makes is here.
//!
//! ## Tests not ported
//!
//! - `actor_form_filling_service_unittest.cc`: all 38 tests. They test
//!   `ActorFormFillingServiceImpl` (`actor_form_filling_service_impl.cc`). No
//!   crate in `crates/INDEX.tsv` has that file, so the implementation is not
//!   ported anywhere yet, and this crate has only the interface. The tests also
//!   need the autofill client, the browser autofill manager and the credit card
//!   access manager. The tests are `UnfindableForm`, `UnfindableCreditCardForm`,
//!   `EmptyFillRequest`, `InvalidRequestData`, `SimpleAddressForm`,
//!   `SpecificOriginAddressForm`, `SpecificSectionLabelAddressForm`,
//!   `ContactInformationForm`, `ContactInformationRequestOnMixedForm`,
//!   `MixedForm_SectionSplitting_Disabled`, `MixedForm_SectionSplitting_Enabled`,
//!   `MixedForm_SectionSplitting_ContactInfoRequested`,
//!   `MixedForm_SectionSplitting_Retargeting`,
//!   `MixedForm_SectionSplitting_SectionLabelPropagated`, `SplitAddressForm`,
//!   `SimpleCreditCardForm`, `CreditCardFormWithNumberField`,
//!   `CreditCardFormWithNumberFieldAndIframe`,
//!   `RetrieveSuggestionForCreditCardOpaqueTokenWithIframe`,
//!   `CreditCardFormWithNetworkIcon`, `CreditCardFormWithCardArtIcon`,
//!   `FillAfterFetchingServerCard`, `TimeoutWithFetching`,
//!   `FillWithInvalidSuggestionId`, `TriggerOnSelect`, `FillOrPreview`,
//!   `NoAutofillManager`, `ClearFormPreview`, `ScrollToForm`,
//!   `FillSuggestions_FilledData`, `FillWithInvalidSuggestionId_LogsToJournal`,
//!   `LogsMultipleSkipReasonsToJournal`, `RetrieveSuggestionForCreditCardOpaqueToken`,
//!   `RetrieveSuggestionForCreditCardOpaqueToken_NoSuggestions`,
//!   `RetrieveSuggestionForCreditCardOpaqueToken_EmptyFields`,
//!   `RetrieveSuggestionForCreditCardOpaqueToken_WithAddressRequest`,
//!   `RetrieveSuggestionForCreditCardOpaqueToken_AddressFormDoesNotFill` and
//!   `FillSuggestionsWithoutFillingObserver`.
//! - `date_info_unittest.cc`: `GetIcuDate_LocalizedOutput` and
//!   `GetIcuDate_LocalizedPattern_AllPlatformLocales`. They compare ICU's text
//!   for many locales, and ICU's locale data is not in the source tree.
//!
//! Two C++ tests are ported only in part, and are listed here for that reason:
//!
//! - `date_info_unittest.cc`: `GetIcuDate_IncrementalSet` is ported as
//!   `get_icu_date_incremental_set`, with a stand-in formatter that prints English
//!   month names. The "Dec 16" text is the stand-in's, so the test checks only
//!   the empty result for the partial date against the crate's own logic.
//! - `ecdsa_p256_public_key_unittest.cc`: `Create` is ported as `create`, with a
//!   stand-in point check that accepts a leading 0x02 or 0x03. The length and the
//!   two error messages are checked against the crate's logic. Whether the valid
//!   key is on the curve is BoringSSL's answer, and it is not checked here.
//!
//! The four tests of `virtual_card_standalone_cvc_suggestion_metrics_unittest.cc`
//! are ported as `log_shown_metrics`, `log_selected_metrics`,
//! `log_filled_metrics` and `log_submit_metrics`. Each calls the log function
//! directly with the events that the C++ test's flow logs, in the same order,
//! with the "once" events included. The autofill manager and the class that
//! makes those calls, `CreditCardFormEventLogger` (`credit_card_form_event_logger.cc`),
//! are not in this crate, and that file is in no slice. So the logger's
//! conditions for the "once" events are not checked here. The
//! `Autofill.FormEvents.StandaloneCvc` and `Autofill.FormEvents.CreditCard`
//! histograms, which the logger also writes, are not checked here either.
//!
//! The other C++ tests of this slice are ported under the same names, in
//! snake case: the tests of `alternative_state_name_map_unittest.cc`,
//! `custom_form_control_script_index_unittest.cc` (seven tests), and
//! `ed25519_public_key_unittest.cc` (three tests), and
//! `web_bundle_utils_unittest.cc` (`IsValidUuidInPackageURL`, as
//! `uuid_in_package_url_cases`).
//!
//! ## Differences from the C++
//!
//! - `std::u16string` and `std::u16string_view` are `String` and `&str`. The
//!   country codes, state names and OTP are UTF-8 text.
//! - `ActorSuggestionId` is a small type with a `u32` and 0 as the invalid value.
//!   `base::IdTypeU32` is not in any crate. `operator<<` is `Display`, and
//!   `ActorSuggestion` has a `Debug` impl that leaves out the icon, because
//!   `gfx::Image` has no `Debug` here.
//! - The callbacks are `Box<dyn FnOnce(...)>`. `base::expected` is `Result`.
//! - `ActorFormFillingRequestedData` and the other unscoped enums are enums with
//!   Rust names: the variant `Visible` is `OMNIBOX_FOCUS_VISIBLE`.
//! - `FixedCountryCode` is `&str`. The table of `country_data.h` is generated from
//!   the header line by line, and its two letter keys are checked to be sorted.
//!   The `UK` alias is in `country_data.cc`.
//! - `AlternativeStateNameMap` is one map per thread (`thread_local!`), not one
//!   process-wide singleton behind a lock. The reverse lookup map is keyed by
//!   the lowercased name. `base::i18n::ToLower` is `str::to_lowercase`, which
//!   agrees on the names of the tables.
//! - `CustomFormControlScriptIndex` reads on the calling thread and has finished
//!   when `initialize_from_directory` returns. The C++ replies later.
//! - `ReadFileToStringWithMaxSize` is ported as: the file must be readable and no
//!   larger than the maximum.
//! - A script file that is not UTF-8 is skipped. The C++ keeps its bytes. The
//!   JSON index must be UTF-8 too.
//! - `EcdsaP256PublicKey` and `Ed25519PublicKey` keep an `Option` of their bytes,
//!   which is `None` only after the mojo default constructor. `bytes()` returns
//!   `None` for such a key.
//! - `CreateHeaderString` returns the bytes of the raw header block. The mime type
//!   and charset of a response are read as UTF-8 with lossy conversion, because
//!   mojo strings are UTF-8. An unlisted status code gets the reason phrase
//!   "Unknown Status Code", as the C++ default of `net::GetHttpReasonPhrase`.
//! - `HasNoSniffHeader` returns false for a response without headers.
//! - `ml_log_router`: the receivers are `Rc<dyn MlLogReceiver>`, and the
//!   `ObserverList` holds them weakly, as the C++ list holds raw pointers. The
//!   C++ list is built with its check that it is empty when the router is
//!   destroyed. That check is not ported.
//! - `Histograms` of `chromium_base::metrics` stand in for the UMA calls.
//! - The feature parameters are `FeatureParam` and `EnumFeatureParam` statics.
//!   The feature names are the C++ names.
//! - The `Histograms` samples are the enum values, as `UmaHistogramEnumeration` records them.
//! - The C++ `DCHECK_CALLED_ON_VALID_SEQUENCE` checks are not ported.

pub mod actor_form_filling_service;
pub mod actor_form_filling_types;
pub mod aim_eligibility_service_features;
pub mod alternative_state_name_map;
pub mod country_data;
pub mod custom_form_control_script_index;
pub mod date_info;
pub mod ecdsa_p256_public_key;
pub mod ed25519_public_key;
pub mod lens_suggest_inputs_utils;
pub mod ml_log_router;
pub mod omnibox_autofill_metrics;
pub mod omnibox_focus_state;
pub mod omnibox_metrics_constants;
pub mod on_device_tail_model_executor_constants;
pub mod otp_unmask_delegate;
pub mod otp_unmask_result;
pub mod payments_request_constants;
pub mod risk_data_loader;
pub mod state_names;
pub mod virtual_card_standalone_cvc_suggestion_metrics;
pub mod web_bundle_utils;
