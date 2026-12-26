// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of `chromeos/ash/components/string_matching`:
//!
//! - `acronym_matcher.h` and `acronym_matcher.cc`
//! - `diacritic_utils.h` and `diacritic_utils.cc`
//! - `fuzzy_tokenized_string_match.h` and `fuzzy_tokenized_string_match.cc`
//! - `prefix_matcher.h` and `prefix_matcher.cc`
//! - `sequence_matcher.h` and `sequence_matcher.cc`
//! - `term_break_iterator.h` and `term_break_iterator.cc`
//! - `tokenized_string.h` and `tokenized_string.cc`
//! - `tokenized_string_match.h` and `tokenized_string_match.cc`
//!
//! ## Not ported
//!
//! - `tokenized_string_fuzzer.cc`, which is a libFuzzer target.
//! - The ICU calls: `base::i18n::BreakIterator` in word mode,
//!   `base::i18n::ToLower`, `base::i18n::StringSearchIgnoringCaseAndAccents`
//!   and `UTF16CharIterator`. ICU is a third-party library. The callers supply
//!   them through the `TextServices` trait in [`icu`]. The code around them is
//!   ported. `UTF16CharIterator` is ported as code point stepping in
//!   `term_break_iterator`, since it needs no ICU.
//! - The Unicode character properties of `TermBreakIterator` come from the
//!   standard library (`char::is_uppercase`, `char::is_lowercase`), not from ICU.
//!
//! ## Tests not ported
//!
//! None of the unit tests are left out. The word breaks and case mapping that
//! they need come from the `TextServices` test double in `tests/common`. It is
//! not an ICU port. Its word breaks match UAX 29 for the inputs of the tests,
//! except that a `.` between two letters splits a word. The reason is in
//! "Differences from the C++". The real ICU word breaks are not checked here.
//!
//! The `VLOG(1)` output of the C++ tests is not ported. It checks nothing.
//!
//! ## Differences from the C++
//!
//! - `TextServices` supplies the ICU calls. Its word breaks are the segments
//!   that `BreakIterator` would return. A `None` means the iterator did not
//!   initialise. The C++ hits `NOTREACHED` there, and this port gives no tokens.
//! - Functions that take a `TokenizedString` and call ICU take `services` as an
//!   extra argument. Those are `TokenizedString::new`, `AcronymMatcher::new`,
//!   `TokenizedStringMatch::calculate` and its string overload, and
//!   `FuzzyTokenizedStringMatch::relevance` and `acronym_match_score`.
//! - C++ default arguments are not defaults here. `TokenizedString` takes its
//!   `Mode`, `SequenceMatcher` its penalty, and `FuzzyTokenizedStringMatch::relevance`
//!   its `strip_diacritics` and `use_acronym_matcher` flags. The callers pass
//!   them all.
//! - Word breaks are an assumption. The `WeightedRatio` test of `Clash.of.clan`
//!   against `ClashOfTitan` expects 0.8 +/- 0.1, which needs the query to split
//!   at the dots. Under UAX 29 rule WB6 a `.` between two letters does not split
//!   a word, and then the score is 0.6909. The port takes its word breaks from
//!   the caller's `TextServices`. The test double in `tests/common` splits at
//!   such a dot, so the test passes. Whether real ICU splits there has not been
//!   checked. `tests/clash_segmentation_unittest.rs` pins both scores.
//! - `std::u16string` is `Vec<u16>`, and `std::u16string_view` is `&[u16]`.
//! - `gfx::Range` is `ui_gfx_s1::range::Range`. Where the C++ builds a range
//!   that does not fit in 32 bits, it CHECKs. Here such a range is the invalid
//!   range. That cannot happen for real text.
//! - The C++ `PrefixMatcher` also records the last text position. Nothing reads
//!   it, so this port does not keep it.
//! - `SequenceMatcher` keys its positions by the low byte of each `char16_t`,
//!   as the C++ `char` keys do. Two characters with the same low byte share a
//!   key, as in the C++.
//! - The C++ exact-match path of `Relevance` appends to `hits_` without clearing
//!   it first. This port does the same.
//! - `TermBreakIterator::GetCurrentTerm` returns an empty term when there is no
//!   current term. The C++ DCHECKs.
//!

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(
    test,
    allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

pub mod acronym_matcher;
pub mod diacritic_utils;
pub mod fuzzy_tokenized_string_match;
pub mod icu;
pub mod prefix_matcher;
pub mod sequence_matcher;
pub mod term_break_iterator;
pub mod tokenized_string;
pub mod tokenized_string_match;
mod util;
