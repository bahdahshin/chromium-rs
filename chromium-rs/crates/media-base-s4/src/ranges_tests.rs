// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `ranges.rs`, from `media/base/ranges_unittest.cc`.
//!
//! The C++ tests compare the `operator<<` text of each list. Here
//! `to_string_form` writes the same text.

use super::*;
use std::fmt::Display;

/// The text of `r` as the C++ `operator<<` writes it, such as `{ [0,1) }`.
fn to_string_form<T: Copy + PartialOrd + Display>(r: &Ranges<T>) -> String {
    let mut out = String::from("{ ");
    for i in 0..r.size() {
        if let (Some(start), Some(end)) = (r.start(i), r.end(i)) {
            out.push_str(&format!("[{},{}) ", start, end));
        }
    }
    out.push('}');
    out
}

#[test]
fn simple_tests() {
    let mut r: Ranges<i32> = Ranges::default();
    assert_eq!(r.size(), 0);
    assert_eq!(r.add(0, 1), 1);
    assert_eq!(r.size(), 1);
    assert_eq!(to_string_form(&r), "{ [0,1) }");
    assert_eq!(r.add(2, 3), 2);
    assert_eq!(to_string_form(&r), "{ [0,1) [2,3) }");
    assert_eq!(r.add(1, 2), 1);
    assert_eq!(to_string_form(&r), "{ [0,3) }");
    assert_eq!(r.add(1, 4), 1);
    assert_eq!(to_string_form(&r), "{ [0,4) }");
    assert_eq!(r.add(7, 9), 2);
    assert_eq!(r.add(5, 6), 3);
    assert_eq!(to_string_form(&r), "{ [0,4) [5,6) [7,9) }");
    assert_eq!(r.add(6, 7), 2);
    assert_eq!(to_string_form(&r), "{ [0,4) [5,9) }");
}

#[test]
fn extend_range() {
    let mut r: Ranges<f64> = Ranges::default();
    assert_eq!(r.add(0.0, 1.0), 1);
    assert_eq!(r.add(0.5, 1.5), 1);
    assert_eq!(to_string_form(&r), "{ [0,1.5) }");

    r.clear();
    assert_eq!(r.add(0.0, 1.0), 1);
    assert_eq!(r.add(-0.5, 0.5), 1);
    assert_eq!(to_string_form(&r), "{ [-0.5,1) }");

    r.clear();
    assert_eq!(r.add(0.0, 1.0), 1);
    assert_eq!(r.add(2.0, 3.0), 2);
    assert_eq!(r.add(4.0, 5.0), 3);
    assert_eq!(r.add(0.5, 1.5), 3);
    assert_eq!(to_string_form(&r), "{ [0,1.5) [2,3) [4,5) }");

    r.clear();
    assert_eq!(r.add(0.0, 1.0), 1);
    assert_eq!(r.add(2.0, 3.0), 2);
    assert_eq!(r.add(4.0, 5.0), 3);
    assert_eq!(r.add(1.5, 2.5), 3);
    assert_eq!(to_string_form(&r), "{ [0,1) [1.5,3) [4,5) }");
}

#[test]
fn coalesce_ranges() {
    let mut r: Ranges<f64> = Ranges::default();
    assert_eq!(r.add(0.0, 1.0), 1);
    assert_eq!(r.add(2.0, 3.0), 2);
    assert_eq!(r.add(4.0, 5.0), 3);
    assert_eq!(r.add(0.5, 2.5), 2);
    assert_eq!(to_string_form(&r), "{ [0,3) [4,5) }");

    r.clear();
    assert_eq!(r.add(0.0, 1.0), 1);
    assert_eq!(r.add(2.0, 3.0), 2);
    assert_eq!(r.add(4.0, 5.0), 3);
    assert_eq!(r.add(0.5, 4.5), 1);
    assert_eq!(to_string_form(&r), "{ [0,5) }");

    r.clear();
    assert_eq!(r.add(0.0, 1.0), 1);
    assert_eq!(r.add(1.0, 2.0), 1);
    assert_eq!(to_string_form(&r), "{ [0,2) }");
}

#[test]
fn intersection_with() {
    let mut a: Ranges<i32> = Ranges::default();
    let mut b: Ranges<i32> = Ranges::default();

    assert_eq!(a.add(0, 1), 1);
    assert_eq!(a.add(4, 7), 2);
    assert_eq!(a.add(10, 12), 3);

    // Test intersections with an empty range.
    assert_eq!(to_string_form(&a), "{ [0,1) [4,7) [10,12) }");
    assert_eq!(to_string_form(&b), "{ }");
    assert_eq!(to_string_form(&a.intersection_with(&b)), "{ }");
    assert_eq!(to_string_form(&b.intersection_with(&a)), "{ }");

    // Test intersections with a completely overlapping range.
    assert_eq!(b.add(-1, 13), 1);
    assert_eq!(to_string_form(&a), "{ [0,1) [4,7) [10,12) }");
    assert_eq!(to_string_form(&b), "{ [-1,13) }");
    assert_eq!(
        to_string_form(&a.intersection_with(&b)),
        "{ [0,1) [4,7) [10,12) }"
    );
    assert_eq!(
        to_string_form(&b.intersection_with(&a)),
        "{ [0,1) [4,7) [10,12) }"
    );

    // Test intersections with disjoint ranges.
    b.clear();
    assert_eq!(b.add(1, 4), 1);
    assert_eq!(b.add(8, 9), 2);
    assert_eq!(to_string_form(&a), "{ [0,1) [4,7) [10,12) }");
    assert_eq!(to_string_form(&b), "{ [1,4) [8,9) }");
    assert_eq!(to_string_form(&a.intersection_with(&b)), "{ }");
    assert_eq!(to_string_form(&b.intersection_with(&a)), "{ }");

    // Test intersections with partially overlapping ranges.
    b.clear();
    assert_eq!(b.add(0, 3), 1);
    assert_eq!(b.add(5, 11), 2);
    assert_eq!(to_string_form(&a), "{ [0,1) [4,7) [10,12) }");
    assert_eq!(to_string_form(&b), "{ [0,3) [5,11) }");
    assert_eq!(
        to_string_form(&a.intersection_with(&b)),
        "{ [0,1) [5,7) [10,11) }"
    );
    assert_eq!(
        to_string_form(&b.intersection_with(&a)),
        "{ [0,1) [5,7) [10,11) }"
    );

    // Test intersection with a range that starts at the beginning of the
    // first range and ends at the end of the last range.
    b.clear();
    assert_eq!(b.add(0, 12), 1);
    assert_eq!(to_string_form(&a), "{ [0,1) [4,7) [10,12) }");
    assert_eq!(to_string_form(&b), "{ [0,12) }");
    assert_eq!(
        to_string_form(&a.intersection_with(&b)),
        "{ [0,1) [4,7) [10,12) }"
    );
    assert_eq!(
        to_string_form(&b.intersection_with(&a)),
        "{ [0,1) [4,7) [10,12) }"
    );
}

#[test]
fn accessors_out_of_range_do_not_panic() {
    let mut r: Ranges<i64> = Ranges::default();
    assert!(r.is_empty());
    assert_eq!(r.back(), None);
    assert_eq!(r.start(0), None);
    assert_eq!(r.end(0), None);
    assert!(!r.contains(0, 0));

    r.add(2, 5);
    assert_eq!(r.back(), Some(&(2, 5)));
    assert_eq!(r.start(0), Some(2));
    assert_eq!(r.end(0), Some(5));
    assert!(r.contains(0, 2));
    assert!(r.contains(0, 4));
    assert!(!r.contains(0, 5));
    assert!(!r.contains(1, 3));
}
