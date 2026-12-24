// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the search backends of Chrome OS local search service.
//!
//! ## C++ files covered
//!
//! - `chromeos/ash/components/local_search_service/shared_structs.h/.cc` ->
//!   [`shared_structs`]
//! - `search_utils.h/.cc` -> [`search_utils`], without `BlockMatchScore`
//! - `content_extraction_utils.h/.cc` -> [`content_extraction_utils`]
//! - `inverted_index.h/.cc` -> [`inverted_index`]
//! - `inverted_index_search.h/.cc` -> [`inverted_index_search`]
//! - `linear_map_search.h/.cc` -> [`linear_map_search`]
//! - `index.h/.cc` -> [`index`], without the mojo parts
//! - `pref_names.h/.cc` -> [`pref_names`]
//! - `analyzer` is new. It is the text processing that the C++ takes from
//!   other components (see below).
//!
//! ## Not ported
//!
//! - `local_search_service.h/.cc`: `BindIndex` binds mojo receivers. There is
//!   no mojo in this crate.
//! - `oop_local_search_service_provider.h/.cc`: runs the service in another
//!   process, over mojo.
//! - `search_metrics_reporter.h/.cc`: needs `metrics::DailyEvent`, `PrefService`
//!   and mojo receivers. chromium-base has none of them.
//! - `search_utils.cc` `BlockMatchScore`: needs `SequenceMatcher` from
//!   `string_matching`, which is not in this slice. The caller supplies it as
//!   [`analyzer::Analyzer::block_match`].
//! - `content_extraction_utils.cc` `ExtractContent`, `Normalizer` and
//!   `IsNonLatinLocale` are ported, but their word splitting and non-ASCII
//!   normalization come from [`analyzer::Analyzer`]. The tokenizer and ICU
//!   are not in this slice.
//! - `linear_map_search.cc` and `inverted_index_search.cc` are ported, but
//!   their fuzzy matching and tokenization also come from [`analyzer::Analyzer`].
//!
//! ## Tests not ported
//!
//! Of the 37 test cases in the seven `*_unittest.cc` files of this slice, 10
//! are ported in full, and 3 are ported in part. The other 24 are not
//! ported. For these, the expected values depend on the string matching,
//! tokenization or mojo code that is not in this slice.
//!
//! - Partly ported, `content_extraction_utils_unittest.cc`:
//!   `ConsolidateTokenTest` (only the part that uses `Token` directly),
//!   `NonLatinLocaleTest` (not the legacy `iw` tag, which needs canonical
//!   language tags), and `NormalizerTest` (only the ASCII inputs).
//! - Not ported: `ExtractContentTest` (needs real tokenization).
//! - Not ported: all 7 tests of `inverted_index_search_unittest.cc`. They need
//!   real tokenization of the documents.
//! - Not ported: all 6 tests of `linear_map_search_unittest.cc`. They need the
//!   fuzzy relevance scores.
//! - Not ported: `BlockMatch` and `RelevanceCoefficient` in
//!   `search_utils_unittest.cc`. They need the real block match ratio.
//! - Not ported: all 4 tests of `local_search_service_unittest.cc` (mojo).
//! - Not ported: all 4 tests of `search_metrics_reporter_unittest.cc`
//!   (`DailyEvent` and prefs).
//!
//! The ported tests use the same inputs and expected values as the C++.
//! `inverted_index` tests use a test [`analyzer::Analyzer`] whose block match is
//! 1.0 for identical text and 0.0 otherwise. With the thresholds of 1.0 that
//! these tests use, that gives the same results as the real sequence matcher on
//! single-letter terms.
//!
//! ## Differences from the C++
//!
//! - The text processing comes from the caller, through [`analyzer::Analyzer`].
//! - A locale is a BCP 47 string. Only the language subtag is compared, and
//!   there is no canonicalization. `base::i18n::GetDefaultIcuLocale()` is a
//!   constructor argument of [`inverted_index_search::InvertedIndexSearch`].
//! - The background thread pool is one [`chromium_base::task::TaskQueue`]. The
//!   index work and its replies run on that queue, in order. The C++ code
//!   runs the work on other threads.
//! - Index objects share their state through `Rc`, so the replies can reach
//!   it. A pending reply still runs after the index is dropped. The C++ code
//!   cancels it through weak pointers.
//! - Mojo callbacks are `Box<dyn FnOnce>`. `set_search_params` has no callback.
//!   `set_reporter` replaces an earlier reporter, where C++ requires none.
//! - Hash map and hash set order is not defined, in C++ or here. Results with
//!   equal scores can come in any order. Sorting is stable here.
//! - `DCHECK` checks are not ported: the weight range, the non-empty ids, and
//!   the sequence checks.
//! - A term whose document is missing from `doc_length` gives a TF-IDF from a
//!   length of 0. C++ `at()` throws in that case. The index is consistent, so
//!   this does not happen.
//! - Sums of document lengths wrap at 32 bits, as the C++ `uint32_t` does.
//! - `Index::AddDocuments` with an empty list does nothing, and its callback
//!   never runs. The C++ code does the same.
//! - The C++ `is_index_built_` flag is never set after construction. This port
//!   keeps that behaviour. See the notes on the flag in [`inverted_index`].
//! - Histograms go to [`chromium_base::metrics::Histograms`], and times are in
//!   milliseconds.

#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

pub mod analyzer;
pub mod content_extraction_utils;
pub mod index;
pub mod inverted_index;
pub mod inverted_index_search;
pub mod linear_map_search;
pub mod pref_names;
pub mod search_utils;
pub mod shared_structs;
