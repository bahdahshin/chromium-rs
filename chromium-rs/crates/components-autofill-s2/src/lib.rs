// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the data model helpers of `components/autofill/core/browser/data_model`
//! and `components/autofill/core/common/dense_set.h`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/autofill/core/browser/data_model/data_model_util.h` and `.cc`:
//!   [`data_model_util`].
//! - `components/autofill/core/browser/data_model/usage_history_information.h` and
//!   `.cc`: [`usage_history_information`].
//! - `components/autofill/core/common/dense_set.h`: [`dense_set`].
//! - `components/autofill/core/browser/data_model/payments/` : `autofill_wallet_usage_data`,
//!   `bank_account`, `credit_card_benefit`, `credit_card_cloud_token_data`,
//!   `payment_instrument` and `payments_metadata`, in [`payments`].
//!
//! ## Not ported
//!
//! - ICU. The month names of a locale and the case and accent insensitive search
//!   are taken from the caller, through [`data_model_util::DataModelUtilDeps`].
//!   `GetMonthsSpan` is replaced by its `month_names` method.
//! - The Unicode tables of the C++ code. Digits and letters come from `char`
//!   classes of `std`. Combining marks are not known, unless the caller says so
//!   with `is_combining_mark`.
//! - Local time. The year of `GetExpirationYear` is taken from UTC.
//!
//! ## Tests not ported
//!
//! - `data_model_util_unittest.cc`, `ParseMonthFromString_Localized`: the cases
//!   of the locales `ja`, `zh`, `ko`, `vi`, `pl` and `ru`. These need the month
//!   names of ICU for those locales, and ICU's locale data is not in the source
//!   tree. The English cases are ported as
//!   `parse_month_from_string_localized_english_cases`, and the `fr` and `en-GB`
//!   cases as `parse_month_from_string_localized_french_and_en_gb_cases`. The
//!   month names of `fr` and `en-GB` are written in the test data from CLDR.
//!
//! ## Differences from the C++
//!
//! - `std::u16string` and `std::u16string_view` are `String` and `&str`. Positions
//!   are byte offsets. Where the C++ counts UTF-16 units, the port counts them too.
//! - The digit value of a character in `HasValidDigitLeadingBoundary` is known
//!   only for the ASCII and fullwidth digits. Other Unicode digits have no value
//!   here, so after one of them a month name is rejected, where the C++ accepts
//!   a zero digit of the same kind.
//! - `u_isdigit()` and `u_isalnum()` are approximated by `char::is_numeric()` and
//!   `char::is_alphanumeric()`. These also accept numbers that are not decimal
//!   digits, such as superscript two.
//! - `DenseSet` stores its bits in `u64` words for every element type. The C++
//!   word type is only reported by `storage_size_in_bytes`, which gives the C++
//!   `sizeof`.
//! - The iterators of `DenseSet` are [`dense_set::Cursor`] values, without a
//!   borrow of the set. `iter` and `rev_iter` give Rust iterators. The const and
//!   non-const overloads of the C++ are one method.
//! - `DenseSet` takes its bounds as a type parameter, implementing
//!   `DenseSetBounds`, instead of a traits class.
//! - `ParseExpirationDate` and `FindPossiblePhoneCountryCode` are matched by
//!   hand, as the regular expressions `^\s*[0-9]{1,2}\s*[-/|]?\s*[0-9]{2,4}\s*$`
//!   and `^[^0-9+]*(?:\+|00)\s*([1-9]\d{0,3})\D*$`. Digits are ASCII only.
//! - `GetExpirationYear` uses the UTC year of `AutofillClock::now()`, not the
//!   local year.
//! - `std::optional` is `Option`. `std::nullopt` is `None`.
//! - `PaymentsMetadata` has `from_model` as its constructor. `operator<<` is the
//!   `Display` impl, which prints the time with its `Debug` format.
//! - The randomized `DenseSetTest.std_set` test uses a fixed-seed generator, not
//!   `base::RandUint64`.
//! - `DenseSet::lower_bound` and `upper_bound` of a value outside the bounds of
//!   the set return `begin()` below the bounds, and `end()` above them.
//! - `CreditCardCloudTokenData` compares its expiration as digit strings, so
//!   `==` is the same as `compare() == 0`, as in the C++ code.
//! - The merchant domains of `CreditCardMerchantBenefit` are a `BTreeSet<Origin>`.

pub mod data_model_util;
pub mod dense_set;
pub mod payments;
pub mod usage_history_information;
