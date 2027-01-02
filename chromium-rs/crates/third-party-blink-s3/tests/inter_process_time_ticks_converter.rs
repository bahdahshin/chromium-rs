// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/loader/inter_process_time_ticks_converter_unittest.cc`.

use chromium_base::time::{TimeDelta, TimeTicks};
use third_party_blink_s3::inter_process_time_ticks_converter::{
    InterProcessTimeTicksConverter, LocalTimeDelta, LocalTimeTicks, RemoteTimeDelta,
    RemoteTimeTicks,
};

/// `base::TimeTicks::kMicrosecondsPerHour`.
const MICROSECONDS_PER_HOUR: i64 = 3600 * 1_000_000;
/// `base::TimeTicks::kMicrosecondsPerWeek`.
const MICROSECONDS_PER_WEEK: i64 = 7 * 24 * MICROSECONDS_PER_HOUR;

struct TestParams {
    local_lower_bound: LocalTimeTicks,
    remote_lower_bound: RemoteTimeTicks,
    remote_upper_bound: RemoteTimeTicks,
    local_upper_bound: LocalTimeTicks,
    test_time: RemoteTimeTicks,
    test_delta: RemoteTimeDelta,
}

struct TestResults {
    result_time: LocalTimeTicks,
    result_delta: LocalTimeDelta,
    skew: i64,
}

fn local(value: i64) -> LocalTimeTicks {
    LocalTimeTicks::from_time_ticks(ticks_from_microseconds(value))
}

fn remote(value: i64) -> RemoteTimeTicks {
    RemoteTimeTicks::from_time_ticks(ticks_from_microseconds(value))
}

fn ticks_from_microseconds(micros: i64) -> TimeTicks {
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

/// The `since_origin().InMicroseconds()` of a local time.
fn local_micros(time: LocalTimeTicks) -> i64 {
    time.to_time_ticks().since_origin().in_micros()
}

fn run_test(params: &TestParams) -> TestResults {
    let converter = InterProcessTimeTicksConverter::new(
        params.local_lower_bound,
        params.local_upper_bound,
        params.remote_lower_bound,
        params.remote_upper_bound,
    );
    TestResults {
        result_time: converter.to_local_time_ticks(params.test_time),
        result_delta: converter.to_local_time_delta(params.test_delta),
        skew: converter.get_skew_for_metrics().in_micros(),
    }
}

fn params(
    local_lower: i64,
    remote_lower: i64,
    remote_upper: i64,
    local_upper: i64,
    test_time: i64,
    test_delta: RemoteTimeDelta,
) -> TestParams {
    TestParams {
        local_lower_bound: local(local_lower),
        remote_lower_bound: remote(remote_lower),
        remote_upper_bound: remote(remote_upper),
        local_upper_bound: local(local_upper),
        test_time: remote(test_time),
        test_delta,
    }
}

fn micros(value: i64) -> RemoteTimeDelta {
    RemoteTimeDelta::from_microseconds(value)
}

fn local_micros_delta(value: i64) -> LocalTimeDelta {
    LocalTimeDelta::from_microseconds(value)
}

#[test]
fn null_time() {
    // Null / zero times should remain null.
    let p = params(1, 2, 5, 6, 0, RemoteTimeDelta::default());
    let results = run_test(&p);
    assert_eq!(results.result_time, local(0));
    assert_eq!(results.result_delta, LocalTimeDelta::default());
}

#[test]
fn no_skew() {
    // All times are monotonic and centered, so no adjustment should occur.
    let p = params(1, 2, 5, 6, 3, micros(1));
    let results = run_test(&p);
    assert_eq!(results.result_time, local(3));
    assert_eq!(results.result_delta, local_micros_delta(1));
    assert_eq!(results.skew, 0);
}

#[test]
fn offset_midpoints() {
    // All times are monotonic, but not centered. Adjust the |remote_*| times so
    // they are centered within the |local_*| times.
    let p = params(1, 3, 6, 6, 4, micros(1));
    let results = run_test(&p);
    assert_eq!(results.result_time, local(3));
    assert_eq!(results.result_delta, local_micros_delta(1));
    assert_eq!(results.skew, 1);
}

#[test]
fn double_ended_skew() {
    // Both bounds are adjusted and the delta is scaled down by 1:2.
    let p = params(3, 1, 9, 7, 5, micros(2));
    let results = run_test(&p);
    assert_eq!(results.result_time, local(5));
    assert_eq!(results.result_delta, local_micros_delta(1));
}

#[test]
fn front_end_skew() {
    // The scale factor is 2:3, truncated to integers.
    let p = params(3, 1, 7, 7, 3, micros(2));
    let results = run_test(&p);
    assert_eq!(results.result_time, local(4));
    assert_eq!(results.result_delta, local_micros_delta(1));
}

#[test]
fn back_end_skew() {
    let p = params(1, 1, 7, 5, 3, micros(2));
    let results = run_test(&p);
    assert_eq!(results.result_time, local(2));
    assert_eq!(results.result_delta, local_micros_delta(1));
}

#[test]
fn instantaneous() {
    // No adjustments and no divide-by-zero for equal remote bounds.
    let p = params(1, 2, 2, 3, 2, RemoteTimeDelta::default());
    let results = run_test(&p);
    assert_eq!(results.result_time, local(2));
    assert_eq!(results.result_delta, LocalTimeDelta::default());
}

#[test]
fn offset_instantaneous() {
    // The remote midpoint is offset from the local midpoint, so an offset is
    // applied to make the midpoints line up.
    let p = params(1, 3, 3, 3, 3, RemoteTimeDelta::default());
    let results = run_test(&p);
    assert_eq!(results.result_time, local(2));
    assert_eq!(results.result_delta, LocalTimeDelta::default());
}

#[test]
fn disjoint_instantaneous() {
    // The local bounds are equal, so every value is adjusted to that value.
    let p = params(1, 2, 2, 1, 2, RemoteTimeDelta::default());
    let results = run_test(&p);
    assert_eq!(results.result_time, local(1));
    assert_eq!(results.result_delta, LocalTimeDelta::default());
}

#[test]
fn rounding_near_edges() {
    // Rounding never causes a value to appear outside the given |local_*| range.
    const MAX_RANGE: i64 = 101;
    for i in 1..MAX_RANGE {
        for j in 1..MAX_RANGE {
            let mut p = params(1, 1, j, i, 1, RemoteTimeDelta::default());
            let results = run_test(&p);
            assert!(local(1) <= results.result_time);
            assert_eq!(results.result_delta, LocalTimeDelta::default());

            p.test_time = remote(j);
            p.test_delta = micros(j - 1);
            let results = run_test(&p);
            assert!(results.result_time <= local(i));
            assert!(results.result_delta <= local_micros_delta(i - 1));
        }
    }
}

#[test]
fn disjoint_ranges() {
    let p = params(10, 30, 41, 20, 41, RemoteTimeDelta::default());
    let results = run_test(&p);
    assert_eq!(results.result_time, local(20));
    assert_eq!(results.result_delta, LocalTimeDelta::default());
}

#[test]
fn large_value_local_is_larger_than_remote() {
    let p = params(
        4 * MICROSECONDS_PER_WEEK,
        4 * MICROSECONDS_PER_WEEK + 2 * MICROSECONDS_PER_HOUR,
        4 * MICROSECONDS_PER_WEEK + 4 * MICROSECONDS_PER_HOUR,
        4 * MICROSECONDS_PER_WEEK + 8 * MICROSECONDS_PER_HOUR,
        4 * MICROSECONDS_PER_WEEK + 3 * MICROSECONDS_PER_HOUR,
        RemoteTimeDelta::default(),
    );
    let results = run_test(&p);
    assert_eq!(
        results.result_time,
        local(4 * MICROSECONDS_PER_WEEK + 4 * MICROSECONDS_PER_HOUR)
    );
    assert_eq!(results.result_delta, LocalTimeDelta::default());
}

#[test]
fn large_value_remote_is_larger_than_local() {
    let p = params(
        4 * MICROSECONDS_PER_WEEK,
        5 * MICROSECONDS_PER_WEEK,
        5 * MICROSECONDS_PER_WEEK + 2 * MICROSECONDS_PER_HOUR,
        4 * MICROSECONDS_PER_WEEK + MICROSECONDS_PER_HOUR,
        5 * MICROSECONDS_PER_WEEK + MICROSECONDS_PER_HOUR,
        RemoteTimeDelta::default(),
    );
    let results = run_test(&p);
    assert_eq!(
        results.result_time,
        local(4 * MICROSECONDS_PER_WEEK + MICROSECONDS_PER_HOUR / 2)
    );
    assert_eq!(results.result_delta, LocalTimeDelta::default());
}

#[test]
fn values_outside_of_range() {
    let converter =
        InterProcessTimeTicksConverter::new(local(15), local(20), remote(10), remote(25));
    assert_eq!(local_micros(converter.to_local_time_ticks(remote(10))), 15);
    assert_eq!(local_micros(converter.to_local_time_ticks(remote(25))), 20);
    assert_eq!(local_micros(converter.to_local_time_ticks(remote(9))), 14);
}
