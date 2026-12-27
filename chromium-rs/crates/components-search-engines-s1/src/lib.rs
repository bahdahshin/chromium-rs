// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/search_engines`, and of the
//! Autofill files that it needs.
//!
//! C++ files covered:
//!
//! - `components/search_engines/search_terms_data.h` and `.cc` as
//!   [`search_terms_data`]
//! - `components/search_engines/template_url_data.h` and `.cc` as
//!   [`template_url_data`]
//! - `components/search_engines/template_url_starter_pack_data.h` and `.cc` as
//!   [`template_url_starter_pack_data`]
//! - `components/autofill/core/browser/integrators/one_time_tokens/otp_types.h`
//!   and `.cc` as [`otp_types`]
//! - `components/autofill/core/browser/integrators/one_time_tokens/otp_phish_guard_delegate.h`
//!   as [`otp_phish_guard_delegate`]
//! - `components/autofill/core/browser/logging/log_buffer_submitter.h` and `.cc`
//!   as [`log_buffer_submitter`], which re-exports the port in
//!   `components-autofill-s9`
//! - `components/autofill/core/browser/logging/stub_log_manager.h` and `.cc` as
//!   [`stub_log_manager`]
//! - `components/autofill/core/browser/metrics/payments/payments_rpc_metrics.h`
//!   and `.cc` as [`payments_rpc_metrics`]
//! - `components/autofill/core/browser/payments/account_info_getter.h` as
//!   [`account_info_getter`]
//! - `components/autofill/core/browser/webdata/autofill_change.h` and `.cc` as
//!   [`autofill_change`]
//! - `components/autofill/core/browser/webdata/autofill_webdata_service_observer.h`
//!   as [`autofill_webdata_service_observer`]
//! - `components/autofill/core/browser/webdata/autofill_webdata_backend.h` as
//!   [`autofill_webdata_backend`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The `#else` branch of `SearchTermsData::GoogleBaseSearchByImageURLValue`,
//!   which is compiled only for iOS and Android. The Linux branch is ported.
//! - `TemplateURLData::GetBuiltinImageResourceId`. The header declares it, but
//!   no file in the source tree defines it. The function of the same name in
//!   `TemplateURL` is in `template_url.cc`, which is outside this slice.
//! - `TemplateURLDataFromStarterPackEngine`, `TemplateURLDataToDictionary` and
//!   `TemplateURLDataFromDictionary` are in `template_url_data_util.cc`, which no
//!   crate ports yet. The starter pack function takes the conversion as a
//!   parameter. The dictionary conversions are not ported.
//! - The message IDs `IDS_SEARCH_ENGINES_STARTER_PACK_*` are generated and not in
//!   the source tree of this crate. The engines keep the IDs by name.
//! - The profile and entity instance parts of the Autofill change and observer
//!   interfaces (`AutofillProfileChange`, `EntityInstanceChange`,
//!   `EntityInstanceMetadataChange`). Their types are not ported in this crate:
//!   `autofill_profile.h` and the entity instance classes. The methods that take
//!   them are marked as missing in `PORTED.tsv`.
//! - `log_buffer_submitter.h` and `.cc`. The class is ported in
//!   `components-autofill-s9`, and it is re-exported here. Its functions are
//!   marked missing in `PORTED.tsv` for this crate.
//! - `lens::kHomepageURLForLens`, `one_time_tokens::kCacheDurationForOldTokens`
//!   and the `TemplateURLPrepopulateData::RegulatoryExtension` struct are in
//!   headers that are not ported. The values are copied from the headers (see
//!   [`search_terms_data::HOMEPAGE_URL_FOR_LENS`] and
//!   [`otp_types::CACHE_DURATION_FOR_OLD_TOKENS`]), and the struct is defined in
//!   [`template_url_data::RegulatoryExtension`].
//!
//! ## Tests not ported
//!
//! - `components/search_engines/template_url_data_unittest.cc`:
//!   `DictionaryConversion` is not ported. It calls
//!   `TemplateURLDataToDictionary` and `TemplateURLDataFromDictionary`, which
//!   are in `template_url_data_util.cc` (see above).
//! - `components/autofill/core/browser/logging/log_buffer_submitter_unittest.cc`:
//!   the three tests are ported in [`log_buffer_submitter`], against the
//!   `LogManager` of `components-autofill-s9`.
//!
//! ## Differences from the C++
//!
//! - `SearchTermsData` is a trait with default methods. The C++ base class
//!   defaults are the defaults of [`search_terms_data::DefaultSearchTermsData`],
//!   a type that implements the trait without overriding anything.
//!   `MakeSnapshot` is the function [`search_terms_data::make_snapshot`].
//! - `std::string` is `Vec<u8>` for the URL and GUID fields of
//!   `TemplateURLData`, and `std::u16string` is `Vec<u16>`, so that the bytes
//!   are kept as they are. The description of an engine is text, so the
//!   `GetApplicationLocale` and related methods of `SearchTermsData` return
//!   `String`. Their values are URL specifications, which are ASCII.
//! - The C++ default constructor of `TemplateURLData` reads the clock and draws
//!   a random GUID. The Rust constructor takes a `Clock` and a `Random`. The
//!   prepopulated constructor takes the arguments in a [`template_url_data::PrepopulatedArgs`]
//!   struct, and a `TextServices` to lower-case the keyword, and a `Random` for
//!   the GUID of an engine that is not built in.
//! - `base::RemoveChars(keyword, kWhitespaceUTF16)` uses the same table of
//!   whitespace characters as `base/strings/whitespace_constants.h`.
//! - `base::Uuid::GenerateRandomV4()` draws 16 bytes from two calls of
//!   `Random::next_u64`.
//! - The `regulatory_extensions` map keeps copies of the extensions, where the
//!   C++ keeps pointers to the caller's array.
//! - `AutofillWebDataBackend` and the observers take `Rc` handles, and remove
//!   them with `Rc::ptr_eq`, where the C++ keeps raw pointers. The two
//!   `AddObserver` overloads are `add_observer_on_db_sequence` and
//!   `add_observer_on_ui_sequence`, and likewise for `RemoveObserver`.
//! - The `StarterPackIdSet` `base::EnumSet` is a `BTreeSet` with the same
//!   contents.
//! - The `EstimateMemoryUsage` functions do not detect short string
//!   optimization. The C++ counts 0 for a string stored inline, and the Rust
//!   counts `capacity + 1` for every string, so the estimates can be larger.
//! - The `kMaxValue` enumerators are associated constants `MAX_VALUE`.

#![allow(clippy::too_many_arguments)]

pub mod account_info_getter;
pub mod autofill_change;
pub mod autofill_webdata_backend;
pub mod autofill_webdata_service_observer;
pub mod log_buffer_submitter;
pub mod otp_phish_guard_delegate;
pub mod otp_types;
pub mod payments_rpc_metrics;
pub mod search_terms_data;
pub mod stub_log_manager;
pub mod template_url_data;
pub mod template_url_starter_pack_data;

#[cfg(test)]
mod test_support;
