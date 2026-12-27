// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `components/autofill/core/common/autocomplete_parsing_util`
//! and `components/autofill/core/common/password_form_fill_data`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/autofill/core/common/autocomplete_parsing_util.h` and `.cc`:
//!   in `autocomplete_parsing_util`.
//! - `components/autofill/core/common/password_form_fill_data.h` and `.cc`:
//!   in `password_form_fill_data`.
//! - `components/autofill/core/browser/payments/payments_request_details.h` and
//!   `.cc`: in `payments_request_details`. All structs and enums of both files
//!   are ported. The `Default` values are the C++ defaults.
//!
//! ## Not ported
//!
//! Nothing of `payments_request_details.h` and `.cc` is left out. Three types
//! come from headers that no crate has completely, and only what the file uses
//! is taken from them:
//!
//! - `autofill_profile.h`: `AutofillProfile` is the type parameter `Profile`
//!   of `UploadCardRequestDetails`.
//! - `payments_window_manager.h`: only `RedirectCompletionResult`, a newtype
//!   of `String`, is in `payments_request_details`.
//! - `base/i18n/language_tag.h`: only the tag string, `tag_string` and
//!   `IsUndefined` of `LanguageTag`, and `GetKnownLanguageTag` are in
//!   `payments_request_details`. The subtag, extension and conversion members
//!   of `LanguageTag` are not ported.
//!
//! ## Tests not ported
//!
//! - `components/autofill/core/common/autocomplete_parsing_util_unittest.cc`:
//!   the parameterized `AutocompleteAttributeProcessingUtilTest` cases are
//!   ported as one test. The `FormFieldData` round trip is replaced by a direct
//!   call with the attribute bytes. The four `IsAutocompleteTypeWrongButWellIntended_*`
//!   tests are ported one by one.
//!
//! ## Differences from the C++
//!
//! - `parse_autocomplete_attribute` takes bytes. The `section` of the result is
//!   converted with `String::from_utf8_lossy`, so bytes that are not UTF-8 are
//!   replaced by U+FFFD.
//! - `field_type_from_autocomplete_attribute_value` takes a `Vec<u8>`, because
//!   the value comes from the page.
//! - `PasswordAndMetadata::realm` is a `String`. It is the spec of a URL, which
//!   is ASCII.
//! - `password_form_fill_data` has no unit tests in C++. Its tests in this crate
//!   are written from reading `MaybeClearPasswordValues()`.
//! - `payments_request_details`: `std::u16string` is `Vec<u16>`, `std::set` and
//!   `base::flat_set` are `BTreeSet`, and `base::DictValue` is
//!   `chromium_base::value::Dict`.
//! - The structs that hold a `CreditCard` have no `Default`, because the C++
//!   default constructor of `CreditCard` draws a random GUID. They are built
//!   with `new(deps)`, which takes the GUID from `CreditCardDeps`.
//! - Nested C++ enums are top-level types. `OptChangeRequestDetails::Reason` is
//!   `OptChangeReason`, and `RecordLegalReminderAcknowledgmentRequestDetails::
//!   FlowType` is `LegalReminderFlowType`. The enumerators are Rust style.
//! - `GetDetailsForUpdateBnplPaymentInstrumentRequestDetails::type` and the
//!   other `type` fields are `r#type`.
//! - `LanguageTag` accepts any tag string in `get_known_language_tag`. C++
//!   checks it at compile time. The two files only call it with `"und"`, which
//!   is well formed and known.

pub mod autocomplete_parsing_util;
pub mod password_form_fill_data;
pub mod payments_request_details;
