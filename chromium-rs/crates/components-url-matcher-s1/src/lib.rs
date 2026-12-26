// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's URL matcher and file system usage cache.
//!
//! C++ files covered:
//!
//! - `components/url_matcher/regex_set_matcher.h` and
//!   `components/url_matcher/regex_set_matcher.cc` as [`regex_set_matcher`]
//! - `components/url_matcher/url_matcher.h` and
//!   `components/url_matcher/url_matcher.cc` as [`url_matcher`]
//! - `storage/browser/blob/blob_url_utils.h` and
//!   `storage/browser/blob/blob_url_utils.cc` as [`blob_url_utils`]
//! - `storage/browser/file_system/file_system_usage_cache.h` and
//!   `storage/browser/file_system/file_system_usage_cache.cc` as
//!   [`file_system_usage_cache`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The RE2 regex engine (`re2::FilteredRE2`). RE2 is not in the tree. The
//!   calls that [`regex_set_matcher::RegexSetMatcher`] makes on it are the trait
//!   [`regex_set_matcher::FilteredRe2`], which the caller supplies. Regexes
//!   therefore match only as far as the caller's engine says.
//! - Logging. The `LOG(ERROR)` calls in `RegexSetMatcher` are not ported. A
//!   pattern that does not parse is left out without a message.
//! - The `if (!filtered_re2_)` branch of `RegexSetMatcher::Match`. A matcher
//!   with patterns always has a filter, so the branch cannot be reached.
//! - `TRACE_EVENT0` calls, and the sequence checks (`SEQUENCE_CHECKER`,
//!   `DCHECK_CALLED_ON_VALID_SEQUENCE`). The `FileSystemUsageCache` is not `Send`,
//!   so it stays on one thread.
//! - `base::FilePath`. Paths are `std::path::Path`.
//! - `url_matcher_factory.cc` and `url_util.cc`, which are in other slices.
//!
//! ## Tests not ported
//!
//! The C++ tests below use RE2 to decide which regular expressions match. Their
//! expected values are RE2's results, and RE2 is not in the tree, so they are
//! not ported:
//!
//! - `components/url_matcher/regex_set_matcher_unittest.cc`:
//!   `RegexSetMatcherTest.MatchRegexes`. It needs `.*`, `*` and alternation,
//!   which only RE2 evaluates here. RE2 is not in the source tree.
//!   `RegexSetMatcherTest.CaseSensitivity` is ported in
//!   `regex_set_matcher::tests::case_sensitivity`, with a filter that accepts
//!   plain strings only.
//! - `components/url_matcher/url_matcher_unittest.cc`:
//!   `URLMatcherTest.FullTest` is ported in
//!   `url_matcher::tests::full_test_without_regex`, without its third insert.
//!   That insert has the condition `URL_MATCHES` for `x.*[0-9]`, which needs
//!   RE2, and the checks that follow it are left out with it.
//!   `URLMatcherTest.TestOriginAndPathRegExPositive` is not ported: its regex
//!   `w..hp` needs RE2. `URLMatcherTest.TestOriginAndPathRegExNegative` is
//!   ported in `url_matcher::tests::origin_and_path_regex_negative`, with a test
//!   engine that matches plain literals only.
//! - `URLMatcherConditionSetTest.Matching` in the same file is ported without
//!   its regex part. The regex part, which uses `condition_set5`, `condition_set6`
//!   and `condition_set7`, is not ported. The rest is
//!   `url_matcher::tests::condition_set_matching_without_regex`.
//!
//! The other tests are ported. `storage/browser/file_system/file_system_usage_cache_unittest.cc`
//! has twelve `TEST_P` tests, each run for both values of `is_incognito`, in one
//! Rust test each. The `DecrementDirtyWithoutCacheFileTest` test calls
//! `IncrementDirty`, as the C++ test does.
//!
//! ## Differences from the C++
//!
//! - Patterns, URLs and queries are bytes (`Vec<u8>`, `&[u8]`), as the C++
//!   `std::string` is. Nothing is converted to UTF-8.
//! - The C++ raw pointers to patterns are `Rc<MatcherStringPattern>`. A
//!   condition keeps its pattern after the factory forgets it, so no condition
//!   refers to freed memory.
//! - Functions that read a `GURL` take `deps: &D` with `D: UrlFunctions`,
//!   because the URL library in this tree needs that value. Nothing else is
//!   done with it.
//! - `URLMatcher` and `RegexSetMatcher` are generic over the regex engine,
//!   `F: FilteredRe2`. Callers that have no regex can use any engine.
//! - `FilteredRe2::add` returns `None` for a pattern that does not parse.
//! - `DCHECK` is a `debug_assert!`. `CHECK` is a `panic!`, and the functions
//!   that can reach it say so under `# Panics`.
//! - A trigger that names no condition set is skipped. A condition set that has
//!   no conditions is never triggered, which is as in C++.
//! - A condition without a pattern does not match. The C++ `DCHECK` asserts that
//!   there is a pattern.
//! - A query position past the end of the query does not match. The C++ `compare`
//!   throws in that case.
//! - An incognito usage keeps its size. A write of a different size returns
//!   false.
//! - `FileSystemUsageCache::GetFile` is `with_file`. It runs a closure on the
//!   open file, because the file stays borrowed only for the call. The incognito
//!   branch returns `None`, where the C++ `NOTREACHED` is.
//! - The `base::OneShotTimer` that closes idle files is a timer on the
//!   [`chromium_base::task::TaskQueue`] given to the cache. It closes the files
//!   after 5 seconds of the queue's time. It is cancelled by
//!   `close_cache_files` and when the cache is dropped.
//! - `base::File` is a `std::fs::File`. Flushing is `sync_all`. `base::DeleteFile`
//!   is `std::fs::remove_file`, so only files are removed.
//! - A bool in a usage file takes four bytes, and its first byte decides the
//!   value, as the C++ `ReadBool` reads it.
//! - The sum `usage + delta` wraps around on overflow.

pub mod blob_url_utils;
pub mod file_system_usage_cache;
pub mod regex_set_matcher;
pub mod url_matcher;
