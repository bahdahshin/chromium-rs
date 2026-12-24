// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/autofill/core/browser` (slice
//! `autofill-core-browser-1`).
//!
//! ## C++ files covered
//!
//! Fully ported:
//! - `autofill_trigger_source.{h,cc}`: [`trigger_source`].
//! - `autofill_server_prediction.{h,cc}`: [`server_prediction`].
//! - `autofill_feedback_data.{h,cc}`: [`feedback_data`].
//! - `country_type.h`: [`country_type`].
//!
//! Partly ported:
//! - `autofill_field.{h,cc}`: the `Section` class, the `AutofillPredictionSource`
//!   and `AutofillFormatStringSource` enums, `FieldModifier`, and
//!   `AutofillPredictionSourceToStringView()`, in [`field`].
//! - `autofill_ai_form_rationalization.{h,cc}`: the helper functions that
//!   enforce required fields and remove adjacent license plate numbers, in
//!   [`ai_form_rationalization`].
//!
//! Not ported:
//! - `autofill_format_string.{h,cc}`: see "Not ported" below.
//!
//! ## Not ported
//!
//! - `AutofillField` (`autofill_field.h`, `autofill_field.cc`, about 1600 lines).
//!   The class derives from `FormFieldData` and holds prediction merging,
//!   modifiers, log events, password requirements, format strings and ML
//!   results. Most of its methods combine types from other directories. A
//!   port of the class alone would not be a faithful port, so it is left out.
//! - `AutofillType` (`autofill_type.{h,cc}`). Its constraint sets, group and
//!   form-type mappings, and entity attribute lists are generated tables
//!   (`field_types.cc`, `form_types.h`, `data_model/autofill_ai/entity_type.h`).
//!   No crate in this repository provides those tables. A port would only be
//!   tested against made-up data, so it is left out.
//! - `autofill_format_string.{h,cc}`. `IsValid()` and `IsTypeCompatible()` are
//!   a switch that forwards each case to `data_util` and `field_type_util`,
//!   which are outside this slice. The file forwards to unported code.
//! - `autofill_ai_form_rationalization.cc`: `RationalizeAndDetermineAttributeTypes()`
//!   and `GetRelevantEntityTypesForFields()`. They call `DetermineAttributeTypes()`,
//!   which is in `form_processing/autofill_ai/`, outside this slice.
//! - The `AutofillField`, `FormStructure` and `AutofillManager` data that
//!   `feedback_data` and `server_prediction` read are traits in this crate.
//!   No implementation of them is in this crate.
//!
//! ## Tests not ported
//!
//! - `autofill_type_unittest.cc`: the type is not ported.
//! - `autofill_format_string_unittest.cc`: the validators are not ported.
//! - `autofill_field_unittest.cc`: needs `AutofillField`. Only the
//!   `AutofillPredictionSourceToStringView` conversion test is ported, in
//!   [`field`].
//! - `autofill_ai_form_rationalization_unittest.cc` has five tests.
//!   `ClearAdjacentVehiclePlateNumbers` is ported in
//!   [`ai_form_rationalization`]. It starts from the fields that
//!   `DetermineAttributeTypes()` would return, which the port takes as input.
//!   `EntitiesAreRationalized` is not ported: it reads the entity table
//!   (`required_fields()`), which is not in this crate. The three
//!   `GetRelevantEntities...` tests need `GetRelevantEntityTypesForFields()`,
//!   which depends on `DetermineAttributeTypes()`.
//! - `autofill_feedback_data_unittest.cc`: the four tests need a real
//!   `AutofillManager`. Their expected JSON is reused in [`feedback_data`]
//!   with a fake manager.
//! - `autofill_server_prediction_unittest.cc`: ported with a fake field. The
//!   check on the proto `source` is not ported, because the proto is not
//!   modelled.
//! - `autofill_trigger_source` has no C++ unit test. Its tests are written from
//!   the C++ switch statement.
//!
//! ## Differences from the C++
//!
//! - The field type enum, the groups and the proto types are supplied by the
//!   caller as traits ([`server_prediction::FieldTypeCatalog`]) or as strings
//!   ([`feedback_data::FieldView`]).
//! - `AutofillTriggerSource` needs `is_android` as an argument, because the
//!   `BUILDFLAG(IS_ANDROID)` check is compile-time in C++.
//! - `FetchAutofillFeedbackData()` takes the clock as an argument. The C++ code
//!   reads `AutofillClock::Now()`.
//! - `base::DictValue::Merge()` is modelled as a recursive merge of dicts.
//! - `AutofillSuggestionTriggerSource` is copied into [`trigger_source`] from
//!   `common/aliases.h`, which is outside this slice.
//! - The origins in the report are serialized by the caller.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod ai_form_rationalization;
pub mod country_type;
pub mod feedback_data;
pub mod field;
pub mod server_prediction;
pub mod trigger_source;
