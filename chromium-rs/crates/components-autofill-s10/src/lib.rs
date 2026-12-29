// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the payments part of Autofill, and of some small files that go
//! with it.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/autofill/core/browser/data_model/payments/credit_card.h` and
//!   `.cc`: [`credit_card`], with its helper modules [`credit_card::comparison`],
//!   [`credit_card::form_group`] and [`credit_card::labels`]. The enums of
//!   `Suggestion::Icon` and the string and image resource IDs that the file
//!   uses are in [`suggestion_icon`] and [`resources`].
//! - `components/autofill/core/browser/payments/constants.h`: [`constants`].
//! - `components/autofill/core/browser/payments/payments_service_url.h` and
//!   `.cc`: [`payments_service_url`].
//! - `components/autofill/core/common/form_field_data_predictions.h` and `.cc`:
//!   [`form_field_data_predictions`].
//! - `components/autofill/core/common/form_data_predictions.h` and `.cc`:
//!   [`form_data_predictions`].
//! - `components/subresource_filter/tools/rule_parser/rule_options.h`:
//!   [`rule_options`].
//!
//! ## Not ported
//!
//! - `CreditCard::CardIdentifierStringForManualFilling` in `credit_card.cc`.
//!   It is only compiled for Android, and the Linux build does not use it.
//! - The `BnplIssuer` class of `bnpl_issuer.h`. Only its `IssuerId` enum is
//!   ported, in [`bnpl_issuer_id`]. The rest of the class is not ported.
//! - `SuggestionTabIndex` of `suggestion.h`. Only that type is ported, in
//!   [`suggestion_tab_index`]. The rest of `suggestion.h` is not ported. The
//!   `Suggestion::Icon` enum is ported, in [`suggestion_icon`].
//! - The `url_pattern_index.h` header. Only the default element types mask is
//!   copied, in [`rule_options`].
//!
//! ## Tests not ported
//!
//! - `credit_card_unittest.cc`, `CreditCardMatchingTypesTest.Cases`: each
//!   expected set includes the year types that the base class method
//!   `FormGroup::GetMatchingTypes` (`form_group.cc`, in no crate) adds. That
//!   method compares the text with `AutofillProfileComparator::Compare` after
//!   `normalization::NormalizeForComparison`, and both are in no crate. The
//!   port takes the base method as the trait method
//!   `CreditCardDeps::form_group_get_matching_types`, and the test fake gives
//!   it no types, so the expected sets cannot be reached here.
//! - `credit_card_unittest.cc`, `CreditCardTestForKeyboardAccessory.
//!   GetObfuscatedStringForCardDigits`: it is only compiled for Android.
//! - Every other TEST and TEST_P of `credit_card_unittest.cc` is ported in
//!   `credit_card::tests`, with the same inputs and expected values. A few
//!   cases run as the Linux build does, for example the label tests run because
//!   `ShouldUseNewFopDisplay()` is true there.
//! - Every TEST of `payments_service_url_unittest.cc` is ported. The
//!   `EXPECT_NOTREACHED_DEATH` check is in `bnpl_terms_url_afterpay_is_not_reached`.
//!
//! ## Differences from the C++
//!
//! - `CreditCard` takes the functions that its C++ base classes, the ICU
//!   library, the data quality checks, the string resources, the histograms and
//!   the random GUID provide, as the methods of [`credit_card::CreditCardDeps`].
//!   The base class `AutofillDataModel` and the `FormGroup` methods that
//!   `CreditCard` overrides are ported in [`credit_card::form_group`].
//! - Strings are `String` values, not `std::u16string`. Each function that
//!   measures a string counts UTF-16 units where the C++ does.
//! - `operator<<` is not ported. `CreditCard` derives `Debug`, which prints
//!   the fields in Rust's format, not the C++ text.
//! - Resource IDs are the [`resources::StringId`] and
//!   [`resources::ImageResourceId`] enums, since the generated `IDS_` and `IDR_`
//!   numbers are not in the source tree. The tests compare the variants, not
//!   the numbers.
//! - The tests use the fake `credit_card::tests` `TestDeps` for ICU, the string
//!   resources and the data quality checks. Its English strings are the texts
//!   that the tests expect. The real `components_strings.grd` is not in the
//!   source tree, so those texts cannot be checked against it.
//! - Dates in the tests are UTC, not local time. The C++ tests use
//!   `LocalExplode`, and the expiration checks in the port use the UTC date.
//! - `NOTREACHED()` in `credit_card.cc` is a panic in every build. The `# Panics`
//!   notes of the functions that reach it say so.
//! - The C++ functions in `payments_service_url.cc` read
//!   `base::CommandLine::ForCurrentProcess()`. Here each of them takes the
//!   command line as its first argument.
//! - The URLs are [`url_s2::gurl::GURL`] values. Each one is parsed by
//!   `url_parse_s1` when it is built, as the C++ `GURL(const char*)` does.
//! - `NOTREACHED()` in `GetBnplTermsUrl` is a panic in every build. The
//!   `# Panics` note of [`payments_service_url::get_bnpl_terms_url`] says so.
//! - The C++ `FormFieldDataPredictions::operator==` is a friend declaration.
//!   Its definition is `= default` in
//!   `components/autofill/core/browser/test_utils/autofill_test_util.cc`, which
//!   compares every member. [`form_field_data_predictions`] derives `PartialEq`
//!   over all fields in declaration order, which gives the same result.
//! - `kCvcFieldTypes` is the function [`constants::cvc_field_types`], since a
//!   `DenseSet` cannot be built in a `const`.

pub mod bnpl_issuer_id;
pub mod constants;
pub mod credit_card;
pub mod form_data_predictions;
pub mod form_field_data_predictions;
pub mod payments_service_url;
pub mod resources;
pub mod rule_options;
pub mod suggestion_icon;
pub mod suggestion_tab_index;
