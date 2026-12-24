// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Query parsing and snippet computation for history-style search.
//!
//! This crate ports two Chromium components:
//!
//! - `components/query_parser/query_parser.{h,cc}`: parses a user query into
//!   SQLite full-text query text, word lists and match nodes, and matches those
//!   nodes against text.
//! - `components/query_parser/snippet.{h,cc}`: extracts match positions from a
//!   SQLite offsets string and builds a display snippet around matches.
//!
//! The C++ unit tests `query_parser_unittest.cc` and `snippet_unittest.cc` are
//! ported under `tests/`, with the same inputs and expected values. The C++
//! fuzzer (`query_parser_fuzzer.cc`) is not ported. `tests/robustness.rs` is a
//! separate deterministic test that feeds random and truncated inputs and
//! compares `AddMatch` with a literal translation of the C++ code.
//! `tests/word_break.rs` and `tests/snippet_extra.rs` hold extra checks for the
//! word splitter and for the `AddMatch` result.
//!
//! ## Differences from the C++
//!
//! Word breaking (ICU `BREAK_WORD` in `word_break.rs`):
//! - ICU is not used. A subset of the UAX #29 word rules is implemented:
//!   letters, numbers and katakana join as WB5, WB9, WB10 and WB13 allow. The
//!   ExtendNumLet characters (`_`, U+203F, U+2040, U+2054, U+FE33, U+FE34,
//!   U+FE4D to U+FE4F, U+FF3F) join letters, numbers and katakana as WB13a and
//!   WB13b allow. MidLetter, MidNum and MidNumLet characters join letters or
//!   numbers under WB6, WB7, WB11 and WB12. The code points used are listed in
//!   `classify` in `word_break.rs`.
//! - The character sets are hand-picked subsets of the Unicode properties. The
//!   katakana ranges are an approximation, and the middle dot U+30FB is not
//!   included. Some characters that ICU treats as word parts are missing.
//! - `char::is_numeric` is true for Nd, Nl and No. ICU's Numeric class is Nd only,
//!   so superscript digits and other No characters are numbers here and not in
//!   ICU. Nl characters are letters, as in ICU. `char::is_alphabetic` replaces
//!   the ICU ALetter tables, so Unicode versions may differ.
//! - Format and extend characters other than Mn and Mc (for example soft hyphen
//!   U+00AD and ZWJ U+200D) are not attached to the preceding character. They
//!   split words, where ICU keeps them in the word (WB4).
//! - Combining marks in general categories Mn and Mc split words, except those
//!   that `char::is_alphabetic` reports (Other_Alphabetic). ICU attaches all of
//!   them to the preceding letter.
//! - CJK ideographs and hiragana are one word per character. This matches the
//!   comment in `query_parser.h`, but ICU's dictionary segmentation for these
//!   scripts is not reproduced.
//! - Thai, Lao, Khmer and Burmese dictionary-based segmentation is not done.
//!   Runs of these letters are treated as ordinary letters.
//! - Whitespace and punctuation are one segment per character. ICU groups runs of
//!   whitespace, but that does not change the query parser's output.
//! - Locale is ignored, as in the C++ code (the C++ has a TODO for it).
//!
//! Case folding (`base::i18n::ToLower`):
//! - Rust's `str::to_lowercase` replaces ICU's lowercase mapping. Unpaired
//!   surrogates are kept unchanged. The two may differ in Unicode version and in
//!   some context-sensitive cases, such as the final sigma.
//!
//! Snippet grapheme clusters (ICU character break iterator in `grapheme.rs`):
//! - The boundaries are approximated. A boundary is placed before every scalar
//!   value, except before a hand-picked set of combining marks, Thai and Lao
//!   vowel and tone marks, ZWJ, variation selectors and emoji modifiers, and
//!   between CR and LF.
//! - Hangul jamo sequences, Hangul syllable joins, Indic conjuncts, emoji ZWJ
//!   sequences, regional indicator pairs and Prepend characters are not joined
//!   the way ICU joins them. This changes the window size in graphemes for such
//!   text, and so it can change where a snippet is cut.
//!
//! Strings and offsets:
//! - Queries and text are `&[u16]`, the same code-unit model as C++ `u16string`.
//!   Snippet documents are `&[u8]`, because the C++ document is a byte string
//!   that may hold invalid UTF-8.
//! - Invalid UTF-8 in a snippet document is converted with
//!   `String::from_utf8_lossy`. `base::UTF8ToUTF16` may place U+FFFD differently
//!   for some invalid sequences.
//! - Offsets from `Snippet::extract_match_positions` must be a `&str`, so
//!   non-UTF-8 offsets cannot be passed in. Tokens are trimmed of ASCII
//!   whitespace (space, tab, LF, VT, FF and CR).
//!
//! Out-parameters and state:
//! - `ParseQuery` appends to a caller's string in C++. `parse_query` returns a
//!   new `Vec`. `ParseQueryWords`, `ParseQueryNodes`, `ExtractQueryWords` and
//!   `SortAndCoalesceMatchPositions` are also value-returning or in-place.
//! - `DoesQueryMatch` returns `Option`. `None` means no match, and the C++ leaves
//!   the output untouched in that case. `Some(vec![])` is returned when the text
//!   changed length on lowercasing, which C++ signals with a cleared output.
//! - `Snippet::ExtractMatchPositions` returns a new `Vec` and does not append.
//!   `Snippet::ComputeSnippet` builds a fresh `Snippet` and does not append
//!   to matches from an earlier call.
//! - `Snippet::Swap` and the copy and move special members are not ported. Rust
//!   ownership makes them unnecessary.
//!
//! Class hierarchy:
//! - The `QueryNode` virtual class hierarchy is replaced by the `QueryNode`
//!   enum (`Word` or `Phrase`). A phrase only ever holds words, so the
//!   `QueryNodeList` base class is not needed.
//! - `QueryNodeList::Matches` and `QueryNodeList::HasMatchIn` are NOTREACHED in
//!   C++. The port returns `false` for phrases in `QueryNode::matches`. The
//!   parser never calls it on phrases.
//! - `MatchingAlgorithm::kMaxValue` is not ported.
//!
//! Failures and undefined behavior in C++:
//! - C++ CHECK failures in `ComputeSnippet` (empty or reversed matches, matches
//!   past the end, a match that starts before the end of the previous one within
//!   the snippet window) crash. The port returns `SnippetError::InvalidMatches`
//!   at the same point in the loop, so a bad match after the 200-unit limit is
//!   still ignored.
//! - C++ CHECK in `ExtractMatchPositions` (`end >= start`) crashes. The port
//!   skips that group.
//! - `ExtractMatchPositions` with fewer than four integers makes `size() - 3`
//!   underflow in C++, which is undefined behavior. The port produces no
//!   matches for those inputs.
//! - C `atoi` is undefined for values outside the `int` range. The port
//!   saturates to the `i32` range.
//! - C++ `ParseQueryImpl` returns false when the ICU break iterator fails to
//!   initialize, and then the parse result is empty. The port has no such
//!   failure and always parses.
//! - Empty document and empty words are handled without panics. In C++ they are
//!   covered by DCHECKs, which are off in release builds.
//!
//! Merging match positions:
//! - `Snippet::extract_match_positions` reproduces C++ `AddMatch` exactly,
//!   including one quirk. When a new range starts before the next stored pair and
//!   ends inside it, C++ sets that pair to `(start, end)`, which drops the part
//!   from `end` to the old end. The port keeps this result, which is pinned in
//!   `tests/snippet_extra.rs`. A plain sort and merge would not match C++ here.
//! - `SortAndCoalesceMatchPositions` is a separate C++ function. It sorts and
//!   merges, with no quirk, and the port does the same.
//!
//! Limits and performance:
//! - The number of match ranges is bounded by the input length. `AddMatch` is
//!   O(log n) per range, using a `BTreeMap`. The C++ version inserts into a
//!   vector and is O(n) per range.
//! - The work per snippet is bounded by the snippet length limit (200 units),
//!   plus the context scans, which are linear in the document.
//!
//! No `unsafe` code is used. Non-test code avoids `unwrap`, `expect`, panics and
//! unchecked indexing.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

mod grapheme;
mod query_parser;
mod snippet;
mod word_break;

pub use query_parser::{
    does_query_match_text, does_query_match_words, extract_query_words,
    is_word_long_enough_for_prefix_search, parse_query, parse_query_nodes, parse_query_words,
    sort_and_coalesce_match_positions, MatchingAlgorithm, PhraseNode, QueryNode, QueryWord,
    WordNode,
};
pub use snippet::{MatchPosition, Snippet, SnippetError};
