// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/autofill/core/common` and of the
//! Autofill data model files of `components/autofill/core/browser`.
//!
//! C++ files covered:
//!
//! - `components/autofill/core/common/is_required.h`: no Rust item, see the
//!   differences below.
//! - `components/autofill/content/renderer/timing.h` and `timing.cc` as
//!   [`timing`]
//! - `components/autofill/core/common/autofill_clock.h` and `.cc` as
//!   [`autofill_clock`]
//! - `components/autofill/core/common/autofill_features.h` and `.cc` as
//!   [`autofill_features`]
//! - `components/autofill/core/common/autofill_regex_constants.h` as
//!   [`autofill_regex_constants`]
//! - `components/autofill/core/common/autofill_regexes.h` and `.cc` as
//!   [`autofill_regexes`]
//! - `components/autofill/core/browser/data_model/payments/autofill_offer_data.h`
//!   and `.cc` as [`autofill_offer_data`]
//! - `components/autofill/core/browser/data_model/valuables/valuable_types.h`
//!   and `.cc` as [`valuable_types`]
//!
//! ## Not ported
//!
//! - ICU regular expressions. [`autofill_regexes`] takes the engine as the
//!   [`autofill_regexes::RegexEngine`] and [`autofill_regexes::RegexPattern`]
//!   traits, and the caller supplies it. The crate has no regular expression
//!   engine of its own.
//! - The `CHECK` calls and the crash keys and `DUMP_WILL_BE_NOTREACHED` of
//!   `CompileRegex`. A pattern that does not compile gives `None`.
//! - The sequence checker of `AutofillRegexCache`, see the differences below.
//! - The Android and iOS features of `autofill_features`, and the Android and
//!   iOS branches of the other files.
//! - The `TestAutofillClockDeprecated` friend class. Its access to the test
//!   clock is [`autofill_clock::AutofillClock::set_test_clock_for_test`].
//!
//! ## Tests
//!
//! - `components/autofill/core/common/autofill_regexes_unittest.cc`:
//!   - `CaptureTest.SampleRegexes` is ported as `capture_test_sample_regexes`,
//!     with the same three cases and expected groups. Its test engine,
//!     `CaptureEngine`, supports only the syntax those patterns use: literal
//!     characters, groups, and the quantifiers `+` and `?`.
//!   - `AutofillRegexes.SplitByRegex` is ported without its two cases that
//!     split on `\s*`. Those two cases check how ICU splits on a pattern that
//!     can match the empty string, and the test engine has no `\s`. The
//!     crate's own part of `SplitByRegex` (no parts or failure gives `None`)
//!     is tested with the literal cases.
//!   - `PositiveSampleTest.SampleRegexes` and `NegativeSampleTest.SampleRegexes`
//!     are ported with all their cases. The test engine supports literal text
//!     and the `^` and `$` anchors, and every case of these two tests is of
//!     that kind.
//!
//! The tests of the other files are ported: `timing` has no C++ tests, and
//! `autofill_offer_data_unittest.cc` and `valuable_types_unittest.cc` are
//! ported as the tests of [`autofill_offer_data`] and [`valuable_types`].
//!
//! ## Differences from the C++
//!
//! - `is_required.h` defines `IsRequired`, which makes a C++ struct member
//!   required at compile time. A Rust struct literal must set every field, so
//!   there is no type for it. [`timing::CallTimerState`] has no default.
//! - Features that are country-restricted in C++ are plain features here, with
//!   the state that applies when the country is not in the list. The variations
//!   country is not part of `chromium_base::feature::FeatureList`.
//! - The test clock of `AutofillClock` is kept per thread, not global. The
//!   feature state is a `FeatureList` that the caller passes in, not a global.
//! - Histogram samples go to the per-thread sink returned by
//!   [`timing::histograms`]. The sink keeps every sample and ignores the bucket
//!   limits of `UmaHistogramCustomMicrosecondsTimes`.
//! - `TimeTicks::Now()` and `base::Time::Now()` are read from the system clock
//!   with `std`, as `chromium_base` does not provide them.
//! - The C++ `Compare` returns the C++ comparison value. Here the value is -1,
//!   0 or 1, with the same sign.
//! - `AutofillOfferData::IsEligibleForOrigin` takes a
//!   [`components_regional_capabilities_s1::url_env::UrlEnv`]. The C++ uses the
//!   global URL parser and public suffix list.
//! - The setters that the C++ compiles only with `UNIT_TEST` are always
//!   present.
//! - `AutofillRegexCache` uses a mutex in both modes, and its
//!   `GetRegexPattern` returns an `Arc` instead of a pointer. The cache holds the
//!   engine it compiles with.
//! - The constants of `autofill_regex_constants.h` are `&str`. The regex
//!   functions take the pattern as `&str` and the matched text as `&[u16]`.

pub mod autofill_clock;
pub mod autofill_features;
pub mod autofill_offer_data;
pub mod autofill_regex_constants;
pub mod autofill_regexes;
pub mod timing;
pub mod valuable_types;
