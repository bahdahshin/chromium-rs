// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests that go beyond the C++ unit tests. They pin results that the C++
//! `snippet.cc` produces, including one quirk of its `AddMatch`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use query_parser::Snippet;

// The third group (3, 8) starts inside the existing pair (5, 20). The C++
// `AddMatch` then sets that pair to (3, 8) instead of (3, 20), so the range
// from 8 to 20 is dropped. A sort-and-merge would give (3, 20). The port keeps
// the C++ result.
#[test]
fn extract_match_positions_keeps_cpp_add_match_result() {
    let got = Snippet::extract_match_positions("0 0 0 1 0 0 5 15 0 0 3 5", "0");
    assert_eq!(vec![(0, 1), (3, 8)], got);
}

// Groups for other columns are ignored, and a group with a negative length
// (end before start) is skipped.
#[test]
fn extract_match_positions_skips_other_columns_and_reversed_groups() {
    let got = Snippet::extract_match_positions("1 0 0 4 0 0 2 -1 0 0 6 2", "0");
    assert_eq!(vec![(6, 8)], got);
}
