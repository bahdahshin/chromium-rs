// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `components/autofill/core/browser` and
//! `components/autofill/core/common`: the field types, the payment challenge
//! options, the legal messages, the autocomplete entries, the suggestion
//! hiding reasons, and the small enums, flags and switches of Autofill.
//!
//! ## C++ files covered
//!
//! - `components/autofill/core/browser/field_types.h` and `.cc`:
//!   [`field_types`]
//! - `components/autofill/core/browser/payments/card_unmask_challenge_option.h`
//!   and `.cc`: [`card_unmask_challenge_option`]
//! - `components/autofill/core/browser/payments/legal_message_line.h` and
//!   `.cc`: [`legal_message_line`]
//! - `components/autofill/core/browser/payments/virtual_card_enrollment_flow.h`:
//!   [`virtual_card_enrollment_flow`]
//! - `components/autofill/core/browser/suggestions/suggestion_hiding_reason.h`:
//!   [`suggestion_hiding_reason`]
//! - `components/autofill/core/browser/webdata/autocomplete/autocomplete_entry.h`
//!   and `.cc`: [`autocomplete_entry`]
//! - `components/autofill/core/browser/webdata/payments/server_cvc.h`:
//!   [`server_cvc`]
//! - `components/autofill/core/common/aliases.h`: [`aliases`]
//! - `components/autofill/core/common/autofill_debug_features.h` and `.cc`:
//!   [`autofill_debug_features`]
//! - `components/autofill/core/common/autofill_switches.h` and `.cc`:
//!   [`autofill_switches`]
//! - `components/autofill/core/common/credit_card_network_identifiers.h`:
//!   [`credit_card_network_identifiers`]
//! - `components/autofill/core/common/language_code.h`: [`language_code`]
//! - `components/autofill/core/common/metrics_enums.h`: [`metrics_enums`]
//!
//! ## Not ported
//!
//! - ICU. The MessageFormatter of `legal_message_line.cc` is taken through the
//!   [`legal_message_line::MessageFormat`] trait. No crate has ICU's
//!   MessageFormat yet.
//! - `DetermineExpirationYearLength` of `field_type_util.cc` is not in this
//!   slice. Its body is in [`field_types::determine_expiration_year_length`],
//!   so that the two tests of `field_types_unittest.cc` call the real logic.
//!   It returns `None` where the C++ reaches `NOTREACHED()`. Its other caller,
//!   in `field_filling_payments_util.cc`, is not ported yet.
//! - `ONE_TIME_CODE` in `IsFillableFieldTypeImpl` is fillable on Android only.
//!   The C++ returns `false` on every other platform, and the port does the same.
//! - The `DCHECK` checks, the `CHECK` on duplicate names in
//!   `FieldTypeToStringView`, and the logging. Their data is checked by a test
//!   instead.
//!
//! ## Tests not ported
//!
//! No tests of the C++ files are left out. Every `TEST` of the two unit test
//! files is in the test modules of this crate.
//!
//! ## Differences from the C++
//!
//! - `FieldType`, `FieldTypeGroup`, `CardUnmaskChallengeOptionType`, `CvcPosition`
//!   and the other enums keep the C++ names of their enumerators, with
//!   `#[allow(non_camel_case_types)]` for `FieldType`. `FieldType` values are
//!   `i32`, as the C++ `int`. `kMaxValue` is `MAX_VALUE`, or
//!   `MAX_VALID_FIELD_TYPE` for `FieldType`.
//! - `FieldTypeSet` and the other sets are `DenseSet`s with a bounds type.
//!   `operator<<` is [`field_types::write_field_type_set`].
//! - `ToSafeFieldType` takes an `i32`. It returns `None` for the deprecated and
//!   reserved values, and for `MAX_VALID_FIELD_TYPE`.
//! - `FieldTypeToStringView` returns an empty string for
//!   `MAX_VALID_FIELD_TYPE`, where the C++ reaches `NOTREACHED()`. The same goes
//!   for `GroupTypeOfFieldType`, which returns `NoGroup`. The port does not
//!   panic on a value that a caller can pass.
//! - `FieldTypesOfGroup` and `IsFillableFieldType` compute their result on each
//!   call. The C++ builds a table once. The results are the same.
//! - `std::u16string` is `String`, so the text cannot hold unpaired surrogates.
//!   Positions in a legal message are byte offsets, not UTF-16 units. The
//!   derived order of [`autocomplete_entry::AutocompleteKey`] compares UTF-8
//!   bytes, not UTF-16 code units, so it differs from the C++ `<=>` for some
//!   characters. See that type.
//! - `base::StrongAlias` types are newtypes: `LanguageCode`,
//!   `ChallengeOptionId`, `AutoselectFirstSuggestion` and the others.
//! - `base::DictValue` is [`chromium_base::value::Dict`]. `CardUnmaskChallengeOption`
//!   has `r#type` for the C++ `type`. The C++ constructor's default
//!   `cvc_position = kUnknown` is not a default in Rust, so
//!   [`card_unmask_challenge_option::CardUnmaskChallengeOption::new`] takes
//!   `cvc_position` as its last argument.
//! - `DenseSetTraits<HtmlFieldType>` uses `kUnspecified` as `kMinValue`, as the
//!   generated enum does.

pub mod aliases;
pub mod autocomplete_entry;
pub mod autofill_debug_features;
pub mod autofill_switches;
pub mod card_unmask_challenge_option;
pub mod credit_card_network_identifiers;
pub mod field_types;
pub mod language_code;
pub mod legal_message_line;
pub mod metrics_enums;
pub mod server_cvc;
pub mod suggestion_hiding_reason;
pub mod virtual_card_enrollment_flow;
