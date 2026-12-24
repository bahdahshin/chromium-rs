// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Substring set matcher: finds which of a set of byte patterns occur in a text,
//! using an Aho-Corasick automaton.
//!
//! Ported from:
//! - `base/substring_set_matcher/matcher_string_pattern.{h,cc}`
//! - `base/substring_set_matcher/substring_set_matcher.{h,cc}`
//!
//! The C++ unit tests `string_pattern_unittest.cc` and
//! `substring_set_matcher_unittest.cc` are ported as `#[cfg(test)]` modules in
//! the matching source files. A deterministic randomized test is in
//! `tests/robustness.rs`.
//!
//! # Differences from the C++
//!
//! - Patterns and texts are bytes (`Vec<u8>` and `&[u8]`) rather than
//!   `std::string` and `std::string_view`.
//! - `MatcherStringPattern::new` does not check its ID. An invalid ID is
//!   rejected by `SubstringSetMatcher::build` instead of by a DCHECK.
//! - `SubstringSetMatcher::build` is an associated function that returns a
//!   `Result` with a new matcher. The C++ `Build()` method is called once on an
//!   existing object and returns `bool`.
//! - The overload of `Build()` that takes pointers is not ported.
//! - Duplicate pattern strings: in DCHECK-enabled C++ builds this is a CHECK
//!   failure. In release C++ builds one pattern is kept, chosen by an unstable
//!   sort. Here the first pattern in the input with that string is always kept,
//!   and nothing panics. Duplicate IDs are accepted, as in release C++ builds.
//! - Errors: C++ returns `false` for an ID or node count that is too large.
//!   Overflow in the node count CHECK-fails in C++. Here both cases return
//!   `BuildError`, which carries only the offending ID for the ID case.
//! - `Match(text, &set)` fills a caller-owned `std::set` and returns whether it
//!   grew. This is replaced by `find_matches`, which returns a new `BTreeSet`.
//!   The form that adds to an existing set is not ported. `AnyMatch` is ported
//!   as `any_match`.
//! - Pattern IDs are `usize`, as `size_t` is in C++. Matchers store them as
//!   `u32`, which is lossless because `build` rejects IDs of `(1 << 23) - 1` or
//!   more.
//! - Storage: each trie node keeps a sorted `Vec<(u8, node)>` of edges and
//!   separate fields for the failure link, the output link and the match ID.
//!   The C++ uses packed 9-bit labels, inline edges and SSE2 search. The
//!   automaton is the same, so the matches are the same.
//! - A default-constructed matcher is empty and matches nothing. In C++, calling
//!   `Match()` before `Build()` is undefined behavior.
//! - `EstimateMemoryUsage()` is not ported. The fuzzer and performance test are
//!   not ported.
//! - `ComparePatterns` and `GetVectorOfPointers` are private helpers and are
//!   not ported as functions.
//! - Matching cost is the same as in C++: linear in the text, plus one step for
//!   each pattern occurrence, plus a set insertion for each step. The cost does
//!   not depend on how many distinct IDs match.
//! - Added without a C++ counterpart: `Clone`, `Debug` and `Default` on the
//!   matcher, `Eq`, `Ord` and `Debug` on the pattern, and `Display` and
//!   `Error` for `BuildError`.

pub mod matcher_string_pattern;
pub mod substring_set_matcher;

pub use matcher_string_pattern::MatcherStringPattern;
pub use substring_set_matcher::{BuildError, SubstringSetMatcher};
