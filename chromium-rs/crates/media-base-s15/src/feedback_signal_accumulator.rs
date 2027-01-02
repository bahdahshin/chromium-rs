// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/feedback_signal_accumulator.h`: an exponentially
//! weighted average of feedback values, over time.
//!
//! The C++ class is a template over the time type. Here it is generic over
//! `T`, which must be a time point with `T - T` giving a `TimeDelta`, such as
//! `TimeTicks`.

use std::ops::Sub;

use chromium_base::time::TimeDelta;

/// Accumulates feedback values into a running average.
///
/// `half_life` is the time that must pass between two data points to move the
/// accumulated average halfway towards the newer value. For example, with a
/// half life of one second, `reset(0.0, 0s)` followed by `update(1.0, 1s)`
/// gives an average of 0.5.
#[derive(Clone, Copy, Debug)]
pub struct FeedbackSignalAccumulator<T> {
    half_life: TimeDelta,
    // The timestamp passed in the last call to `reset`.
    reset_time: T,
    // The current accumulated average. It is NaN until `reset` is called.
    average: f64,
    // The latest value accepted by `update`.
    update_value: f64,
    // The latest timestamp accepted by `update`.
    update_time: T,
    // The accumulated average before the last call to `update`.
    prior_average: f64,
    // The timestamp of the call to `update` before the last one.
    prior_update_time: T,
}

impl<T> FeedbackSignalAccumulator<T>
where
    T: Copy + Default + PartialOrd + Sub<Output = TimeDelta>,
{
    /// Creates an accumulator with `half_life`, which must be positive. Call
    /// [`Self::reset`] before the first update.
    pub fn new(half_life: TimeDelta) -> Self {
        debug_assert!(half_life > TimeDelta::ZERO);
        // `average` is NaN until `reset` is called, as in the C++ constructor.
        // The time points are not set until then either, so they hold the
        // default value here.
        Self {
            half_life,
            reset_time: T::default(),
            average: f64::NAN,
            update_value: 0.0,
            update_time: T::default(),
            prior_average: 0.0,
            prior_update_time: T::default(),
        }
    }

    /// Erases all memory of the earlier values, and starts again with
    /// `starting_value` at `timestamp`.
    pub fn reset(&mut self, starting_value: f64, timestamp: T) {
        self.average = starting_value;
        self.update_value = starting_value;
        self.prior_average = starting_value;
        self.reset_time = timestamp;
        self.update_time = timestamp;
        self.prior_update_time = timestamp;
    }

    /// The timestamp passed to the last call to [`Self::reset`].
    pub fn reset_time(&self) -> T {
        self.reset_time
    }

    /// Applies `value`, observed at `timestamp`, to the accumulated average.
    /// Returns `true` when the update is accepted. An update that is before the
    /// last accepted timestamp is refused, and has no effect. When several
    /// updates have the same timestamp, only the largest value counts.
    ///
    /// # Panics
    ///
    /// In debug builds, panics when [`Self::reset`] has not been called.
    pub fn update(&mut self, value: f64, timestamp: T) -> bool {
        debug_assert!(!self.average.is_nan(), "reset() must be called once.");
        if timestamp < self.update_time {
            // Not in chronological order.
            return false;
        } else if timestamp == self.update_time {
            if timestamp == self.reset_time {
                // Edge case: several updates at the reset timestamp.
                let max_value = cpp_max(value, self.update_value);
                self.average = max_value;
                self.update_value = max_value;
                self.prior_average = max_value;
                return true;
            }
            if value <= self.update_value {
                return true;
            }
            self.update_value = value;
        } else {
            self.prior_average = self.average;
            self.prior_update_time = self.update_time;
            self.update_value = value;
            self.update_time = timestamp;
        }
        let elapsed_us = (self.update_time - self.prior_update_time).in_micros() as f64;
        let weight = elapsed_us / (elapsed_us + self.half_life.in_micros() as f64);
        self.average = weight * self.update_value + (1.0 - weight) * self.prior_average;
        debug_assert!(self.average.is_finite());
        true
    }

    /// The timestamp of the latest accepted update.
    pub fn update_time(&self) -> T {
        self.update_time
    }

    /// The current accumulated average.
    pub fn current(&self) -> f64 {
        self.average
    }
}

/// `std::max(a, b)`: returns `b` when `a < b`, and `a` otherwise. With NaN
/// this differs from `f64::max`, which ignores NaN.
fn cpp_max(a: f64, b: f64) -> f64 {
    if a < b {
        b
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeTicks;

    use super::*;

    /// The test fixture, which starts at 120 s after the time origin.
    struct Fixture {
        half_life: TimeDelta,
        acc: FeedbackSignalAccumulator<TimeTicks>,
        t: TimeTicks,
    }

    impl Fixture {
        fn new() -> Self {
            let half_life = TimeDelta::from_secs(1);
            let t = TimeTicks::from_origin(TimeDelta::from_secs(120));
            let mut acc = FeedbackSignalAccumulator::new(half_life);
            acc.reset(0.0, t);
            Self { half_life, acc, t }
        }

        /// Moves `t` forward by `n` half lives.
        fn advance(&mut self, n: i64) {
            self.t = self.t + self.half_life.mul(n);
        }
    }

    #[test]
    fn has_correct_starting_value_after_reset() {
        let mut f = Fixture::new();
        assert_eq!(0.0, f.acc.current());
        assert_eq!(f.t, f.acc.reset_time());
        assert_eq!(f.t, f.acc.update_time());
        f.acc.reset(1.0, f.t);
        assert_eq!(1.0, f.acc.current());
        assert_eq!(f.t, f.acc.reset_time());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(1);
        f.acc.reset(2.0, f.t);
        assert_eq!(2.0, f.acc.current());
        assert_eq!(f.t, f.acc.reset_time());
        assert_eq!(f.t, f.acc.update_time());
    }

    #[test]
    fn does_not_update_if_before_reset_time() {
        let mut f = Fixture::new();
        f.acc.reset(0.0, f.t);
        assert_eq!(0.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        let one_usec_before = f.t - TimeDelta::from_micros(1);
        assert!(!f.acc.update(1.0, one_usec_before));
        assert_eq!(0.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        let one_usec_after = f.t + TimeDelta::from_micros(1);
        assert!(f.acc.update(1.0, one_usec_after));
        assert!(0.0 < f.acc.current());
        assert_eq!(one_usec_after, f.acc.update_time());
    }

    #[test]
    fn takes_max_of_updates_at_reset_time() {
        let mut f = Fixture::new();
        f.acc.reset(0.0, f.t);
        assert_eq!(0.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(1.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        assert!(f.acc.update(2.0, f.t));
        assert_eq!(2.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(2.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
    }

    #[test]
    fn applies_max_of_updates_with_same_timestamp() {
        let mut f = Fixture::new();
        f.acc.reset(0.0, f.t);
        assert_eq!(0.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(1);
        // Update with an identical value at the same timestamp.
        for _ in 0..3 {
            assert!(f.acc.update(1.0, f.t));
            assert_eq!(0.5, f.acc.current());
            assert_eq!(f.t, f.acc.update_time());
        }
        // Now continue updating with different values at the same timestamp.
        assert!(f.acc.update(2.0, f.t));
        assert_eq!(1.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        assert!(f.acc.update(3.0, f.t));
        assert_eq!(1.5, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(1.5, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
    }

    #[test]
    fn provides_expected_hold_response() {
        let mut f = Fixture::new();
        // Step one half-life interval per update.
        f.acc.reset(0.0, f.t);
        assert_eq!(0.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(1);
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(0.5, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(1);
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(0.75, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(1);
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(0.875, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(1);
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(0.9375, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());

        // Step two half-life intervals per update.
        f.acc.reset(0.0, f.t);
        assert_eq!(0.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(2);
        assert!(f.acc.update(1.0, f.t));
        assert!((f.acc.current() - 0.666666667).abs() < 0.000000001);
        assert_eq!(f.t, f.acc.update_time());
        f.advance(2);
        assert!(f.acc.update(1.0, f.t));
        assert!((f.acc.current() - 0.888888889).abs() < 0.000000001);
        assert_eq!(f.t, f.acc.update_time());
        f.advance(2);
        assert!(f.acc.update(1.0, f.t));
        assert!((f.acc.current() - 0.962962963).abs() < 0.000000001);
        assert_eq!(f.t, f.acc.update_time());
        f.advance(2);
        assert!(f.acc.update(1.0, f.t));
        assert!((f.acc.current() - 0.987654321).abs() < 0.000000001);
        assert_eq!(f.t, f.acc.update_time());

        // Step three half-life intervals per update.
        f.acc.reset(0.0, f.t);
        assert_eq!(0.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(3);
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(0.75, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(3);
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(0.9375, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(3);
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(0.984375, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(3);
        assert!(f.acc.update(1.0, f.t));
        assert_eq!(0.99609375, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
    }

    #[test]
    fn ignores_updates_that_are_out_of_order() {
        let mut f = Fixture::new();
        // First, go forward several steps, in order.
        f.acc.reset(0.0, f.t);
        assert_eq!(0.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(1);
        assert!(f.acc.update(2.0, f.t));
        assert_eq!(1.0, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(1);
        assert!(f.acc.update(2.0, f.t));
        assert_eq!(1.5, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(1);
        assert!(f.acc.update(2.0, f.t));
        assert_eq!(1.75, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        f.advance(1);
        assert!(f.acc.update(2.0, f.t));
        assert_eq!(1.875, f.acc.current());
        assert_eq!(f.t, f.acc.update_time());
        // Go back one step, then half a step at a time, and expect each
        // update to fail.
        let mut earlier = f.t - f.half_life;
        for _ in 0..5 {
            assert!(!f.acc.update(999.0, earlier));
            assert_eq!(1.875, f.acc.current());
            assert_eq!(f.t, f.acc.update_time());
            earlier = earlier - TimeDelta::from_micros(f.half_life.in_micros() / 2);
        }
    }
}
