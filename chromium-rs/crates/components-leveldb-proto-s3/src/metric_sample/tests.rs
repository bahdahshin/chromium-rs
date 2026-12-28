// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `metric_sample.rs`. The source tree has no
//! `metric_sample_unittest.cc`, so the expected values are read from
//! `metric_sample.cc`.

use super::*;

#[test]
fn to_serialized_for_each_type() {
    assert_eq!(
        MetricSample::crash_sample(b"Crash", 1).to_serialized(),
        b"crash\0Crash\0".to_vec()
    );
    assert_eq!(
        MetricSample::crash_sample(b"Crash", 3).to_serialized(),
        b"crash\0Crash 3\0".to_vec()
    );
    assert_eq!(
        MetricSample::user_action_sample(b"Click", 1).to_serialized(),
        b"useraction\0Click\0".to_vec()
    );
    assert_eq!(
        MetricSample::user_action_sample(b"Click", 2).to_serialized(),
        b"useraction\0Click 2\0".to_vec()
    );
    assert_eq!(
        MetricSample::histogram_sample(b"H", 5, 1, 10, 7, 1).to_serialized(),
        b"histogram\0H 5 1 10 7\0".to_vec()
    );
    assert_eq!(
        MetricSample::histogram_sample(b"H", 5, 1, 10, 7, 4).to_serialized(),
        b"histogram\0H 5 1 10 7 4\0".to_vec()
    );
    assert_eq!(
        MetricSample::sparse_histogram_sample(b"S", 9, 1).to_serialized(),
        b"sparsehistogram\0S 9\0".to_vec()
    );
    assert_eq!(
        MetricSample::sparse_histogram_sample(b"S", 9, 2).to_serialized(),
        b"sparsehistogram\0S 9 2\0".to_vec()
    );
    assert_eq!(
        MetricSample::linear_histogram_sample(b"L", 3, 50, 1).to_serialized(),
        b"linearhistogram\0L 3 50\0".to_vec()
    );
    assert_eq!(
        MetricSample::linear_histogram_sample(b"L", 3, 50, 2).to_serialized(),
        b"linearhistogram\0L 3 50 2\0".to_vec()
    );
}

#[test]
fn to_serialized_stops_name_at_nul() {
    // The C++ `%s` format stops at the first NUL byte of the name.
    let sample = MetricSample::crash_sample(b"ab\0cd", 1);
    assert_eq!(sample.to_serialized(), b"crash\0ab\0".to_vec());
}

#[test]
fn parse_round_trips() {
    let crash = MetricSample::parse_crash(b"Crash 3").expect("crash");
    assert!(crash.is_equal(&MetricSample::crash_sample(b"Crash", 3)));
    assert_eq!(crash.name(), b"Crash");

    let histogram = MetricSample::parse_histogram(b"H 5 1 10 7").expect("histogram");
    assert_eq!(histogram.sample(), 5);
    assert_eq!(histogram.min(), 1);
    assert_eq!(histogram.max(), 10);
    assert_eq!(histogram.bucket_count(), 7);
    assert_eq!(histogram.num_samples(), 1);

    let sparse = MetricSample::parse_sparse_histogram(b"S 9 2").expect("sparse");
    assert_eq!(sparse.sample(), 9);
    assert_eq!(sparse.num_samples(), 2);

    let linear = MetricSample::parse_linear_histogram(b"L 3 50").expect("linear");
    assert_eq!(linear.sample(), 3);
    assert_eq!(linear.max(), 50);
    assert_eq!(linear.num_samples(), 1);

    let action = MetricSample::parse_user_action(b"Click").expect("action");
    assert_eq!(action.name(), b"Click");
    assert_eq!(action.num_samples(), 1);
}

#[test]
fn parse_accepts_leading_plus_and_rejects_double_spaces() {
    // Empty parts between two spaces are kept, so a double space gives a third
    // part and no sample.
    assert!(MetricSample::parse_user_action(b"Click  +3").is_none());
    let plus = MetricSample::parse_user_action(b"Click +3").expect("plus");
    assert_eq!(plus.num_samples(), 3);
}

#[test]
fn parse_rejects_bad_input() {
    assert!(MetricSample::parse_crash(b"").is_none());
    assert!(MetricSample::parse_crash(b" ").is_none());
    assert!(MetricSample::parse_crash(b"a 0").is_none());
    assert!(MetricSample::parse_crash(b"a -1").is_none());
    assert!(MetricSample::parse_crash(b"a b").is_none());
    assert!(MetricSample::parse_crash(b"a 1 2").is_none());
    assert!(MetricSample::parse_histogram(b"H 5 1 10").is_none());
    assert!(MetricSample::parse_histogram(b"H 5 1 10 7 0").is_none());
    assert!(MetricSample::parse_histogram(b"H 5 1 x 7").is_none());
    assert!(MetricSample::parse_histogram(b" 5 1 10 7").is_none());
    assert!(MetricSample::parse_sparse_histogram(b"S").is_none());
    assert!(MetricSample::parse_sparse_histogram(b"S 9 -2").is_none());
    assert!(MetricSample::parse_linear_histogram(b"L 3").is_none());
    assert!(MetricSample::parse_linear_histogram(b"L 3 50 1 1").is_none());
    // An integer that does not fit in the C++ int is not a number.
    assert!(MetricSample::parse_sparse_histogram(b"S 2147483648").is_none());
    // A part that is not valid UTF-8 is not a number.
    assert!(MetricSample::parse_sparse_histogram(b"S \xff").is_none());
    // A name that is not valid UTF-8 is still a name.
    let raw = MetricSample::parse_user_action(b"\xffname").expect("raw name");
    assert_eq!(raw.name(), b"\xffname");
}

#[test]
fn is_valid_checks_the_name() {
    assert!(MetricSample::crash_sample(b"Crash", 1).is_valid());
    assert!(!MetricSample::crash_sample(b"", 1).is_valid());
    assert!(!MetricSample::crash_sample(b"a b", 1).is_valid());
    assert!(!MetricSample::crash_sample(b"a\0b", 1).is_valid());
}

#[test]
fn is_equal_compares_every_field() {
    let a = MetricSample::histogram_sample(b"H", 1, 2, 3, 4, 5);
    assert!(a.is_equal(&MetricSample::histogram_sample(b"H", 1, 2, 3, 4, 5)));
    assert!(!a.is_equal(&MetricSample::histogram_sample(b"H", 1, 2, 3, 4, 6)));
    assert!(!a.is_equal(&MetricSample::histogram_sample(b"I", 1, 2, 3, 4, 5)));
    assert!(!a.is_equal(&MetricSample::sparse_histogram_sample(b"H", 1, 5)));
}

#[test]
#[should_panic]
fn min_panics_for_crash() {
    let _ = MetricSample::crash_sample(b"Crash", 1).min();
}

#[test]
#[should_panic]
fn max_panics_for_sparse_histogram() {
    let _ = MetricSample::sparse_histogram_sample(b"S", 1, 1).max();
}

#[test]
#[should_panic]
fn sample_panics_for_user_action() {
    let _ = MetricSample::user_action_sample(b"Click", 1).sample();
}

#[test]
#[should_panic]
fn bucket_count_panics_for_linear_histogram() {
    let _ = MetricSample::linear_histogram_sample(b"L", 1, 2, 1).bucket_count();
}
