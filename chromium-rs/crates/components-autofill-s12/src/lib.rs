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
//!
//! ## Not ported
//!
//! - `components/autofill/core/browser/payments/payments_request_details.h` and
//!   `.cc`. The central class of this slice needs the headers
//!   `autofill_profile.h` and `payments_window_manager.h`, and no crate has
//!   them completely. Its `LanguageTag` type is also in no crate.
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

pub mod autocomplete_parsing_util;
pub mod password_form_fill_data;
