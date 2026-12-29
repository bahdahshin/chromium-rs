// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `components/autofill/content/renderer/html_based_username_detector_vocabulary.h`
//! - `components/autofill/core/browser/data_model/addresses/autofill_i18n_hierarchies.h`
//! - `components/autofill/core/common/save_password_progress_logger.h` and `.cc`
//! - `components/segmentation_platform/public/service_proxy.h` and `.cc`
//! - `components/content_settings/core/common/content_settings_uma_constants.h`
//!
//! Each file is a module of the same name.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing. Every function, constant and type of these files is here.
//!
//! ## Tests not ported
//!
//! Nothing. The only C++ test file, `save_password_progress_logger_unittest.cc`,
//! has eight tests (`LogHTMLForm`, `LogURL`, `LogBooleanTrue`, `LogBooleanFalse`,
//! `LogSignedNumber`, `LogUnsignedNumber`, `LogMessage` and `NoFullStops`). They
//! are ported, in `save_password_progress_logger::tests`, with the same inputs
//! and expected values. The other headers have no C++ unit test. The Rust
//! crate has its own tests of the `content_settings_uma_constants` table: the
//! keys and the values are unique, the table has 118 entries, and `COOKIES` is
//! bucket 100.
//!
//! ## Differences from the C++
//!
//! - `SavePasswordProgressLogger::StringID` is [`StringId`](save_password_progress_logger::StringId),
//!   with CamelCase variants. `STRING_MAX` is `STRING_INVALID`, so there is no
//!   separate constant; `StringId::ALL` lists the IDs before `STRING_INVALID`.
//! - `LogNumber(StringID, int)` and `LogNumber(StringID, size_t)` are
//!   `log_number` and `log_number_unsigned`, because Rust has no overloads.
//! - `SendLog` is the required method of the trait. `LogValue` is a method of the
//!   trait too, and it is public, although it is protected in C++.
//! - The C++ signature functions hash with the process's crypto library. Here
//!   the trait method `obsolete_primitives` gives the hash backend, and the
//!   functions that need it take it as a parameter.
//! - The static methods of the C++ class are free functions, with the same
//!   behaviour: `scrub_url`, `scrub_element_id`, `scrub_element_id_utf16`,
//!   `get_form_field_data_log_string` and `get_string_from_id`.
//! - `ScrubElementID` works per byte, as the C++ does. A multi-byte character
//!   therefore becomes one `_` for each of its bytes.
//! - The pretty printed JSON of `LogValue` has the layout of
//!   `base::JSONWriter` with `OPTIONS_PRETTY_PRINT`: three spaces per level, and
//!   a newline at the end.
//! - The word lists of the username detector are `&str` instead of
//!   `std::u16string_view`. Every word is valid Unicode, so the text is the same.
//! - The `FixedFlatMap` and `FixedFlatSet` lookups are linear searches over the
//!   same entries, in the same order.
//! - `ServiceProxy` observers are `Rc` handles that the caller keeps, as
//!   `base::ObserverList` takes them. The C++ takes raw pointers.
//! - `kContentSettingsTypeToHistogramValueMax` is a `const` computed from the
//!   table, as the C++ computes it with `max_element`.

pub mod autofill_i18n_hierarchies;
pub mod content_settings_uma_constants;
pub mod html_based_username_detector_vocabulary;
pub mod save_password_progress_logger;
pub mod service_proxy;
