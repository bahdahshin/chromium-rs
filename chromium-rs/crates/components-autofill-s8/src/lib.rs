// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/autofill/core/common`,
//! `components/autofill/core/browser` and `components/web_package`.
//!
//! The modules are flat. Each C++ header and source pair is one module, named
//! after the file.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/autofill/core/browser/data_model/addresses/autofill_i18n_formatting_expressions.h`
//! - `components/autofill/core/browser/foundations/form_forest_util_inl.h`
//! - `components/autofill/core/browser/metrics/address_data_cleaner_metrics.h` and `.cc`
//! - `components/autofill/core/common/form_data.h` and `.cc`
//! - `components/autofill/core/common/form_field_data.h` and `.cc`
//! - `components/autofill/core/common/signatures.h` and `.cc`
//! - `components/web_package/signed_web_bundles/integrity_block_attributes.h` and `.cc`
//!
//! ## Not ported
//!
//! - The iOS branch of `GetDOMFormName` in `signatures.cc`, which drops the
//!   synthetic `gChrome~form~` names. The port returns the name unchanged, as
//!   the Linux and ChromeOS branch does.
//! - `components/autofill/core/common/autofill_util.h`. No crate has it, and
//!   none of the functions of this slice calls it.
//! - `LogDeserializationError` in `form_data.cc`. Its only effect is a
//!   `DVLOG(1)` line, and no logging is ported in this workspace. The row is
//!   `missing` in `PORTED.tsv`, so `form_data.cc` does not count as ported.
//! - The `DVLOG` and `LOG(ERROR)` messages of the (de)serialization code.
//! - The `DCHECK`s that a pointer is not null. A Rust reference cannot be null.
//!
//! ## Tests not ported
//!
//! None. The three C++ unit test files are ported: `signatures_unittest.cc`
//! (8 tests), `form_data_unittest.cc` (11) and `form_field_data_unittest.cc`
//! (13). They are in the `tests` modules of `signatures`, `form_data` and
//! `form_field_data`. The C++ test helpers `WithoutUnserializedData` and
//! `FormDataEq` are written in those modules, as test-only functions.
//!
//! ## Differences from the C++
//!
//! - Strings that are `std::u16string` are `Vec<u16>`, and strings that are
//!   `std::string` are `Vec<u8>`. C++ strings may hold any bytes.
//! - Hashing takes the primitives as `deps: &dyn ObsoletePrimitives`, because
//!   SHA-1 is not written in this crate. Every function that hashes takes them.
//! - `FormData` compares with `==` as the C++ `operator==` of the unit-test
//!   build does: the DOM elements, not every member.
//! - `AutocompleteParsingResult` and its `ToString()` are ported from the
//!   header and `.cc` of `autocomplete_parsing_util`. The parsing functions
//!   of that header are not ported.
//! - An enum that is read from a pickle is checked. The C++ `static_cast` stores
//!   a number that is not a value of the enum. The port rejects such a pickle,
//!   so the whole field or form is not read.
//! - Functions that build a `url::Origin` or parse a URL from bytes take the
//!   `UrlFunctions` implementation as `deps`. The port has no global one.
//! - `UmaHistogramCounts100` takes a `Histograms` argument, and the counts are
//!   truncated to `int` as the C++ does.
//! - `mutable_fields` is not restricted to its C++ friends.
//! - Debugging output (`operator<<` to a stream) is not byte for byte the same
//!   as the C++.

pub mod address_data_cleaner_metrics;
pub mod autocomplete_parsing_result;
pub mod autofill_i18n_formatting_expressions;
pub mod form_data;
pub mod form_field_data;
pub mod form_forest_util_inl;
pub mod integrity_block_attributes;
pub mod signatures;
