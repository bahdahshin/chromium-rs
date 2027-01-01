// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_load_metrics/browser/observers/ad_metrics/
//! time_weighted_univariate_stats.{h,cc}`.
//!
//! The C++ takes a `const base::TickClock*` and defaults to
//! `base::DefaultTickClock`. Here the clock is an `Rc<dyn Clock>`, and `None`
//! gives the system clock.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

/// `base::DefaultTickClock`: monotonic ticks measured from the first use in
/// the process, and wall-clock time from the Unix epoch.
#[derive(Debug, Default)]
struct DefaultTickClock;

fn process_start() -> &'static Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now)
}

/// `base::DefaultTickClock::GetInstance()` as a shared clock.
pub fn default_tick_clock() -> Rc<dyn Clock> {
    Rc::new(DefaultTickClock)
}

impl Clock for DefaultTickClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_micros())
            .unwrap_or(0);
        let micros = i64::try_from(since_epoch).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = process_start().elapsed().as_micros();
        let micros = i64::try_from(elapsed).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// `TimeWeightedUnivariateStats::DistributionMoments`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistributionMoments {
    pub mean: f64,
    pub variance: f64,
    pub skewness: f64,
    /// Defaults to -3 as we are measuring "excess kurtosis".
    pub excess_kurtosis: f64,
}

impl Default for DistributionMoments {
    fn default() -> Self {
        Self {
            mean: 0.0,
            variance: 0.0,
            skewness: 0.0,
            excess_kurtosis: -3.0,
        }
    }
}

/// Tracks a variable to calculate its maximum value and the first four moments
/// of distribution (i.e. mean, variance, skewness, and kurtosis).
/// <http://www.itl.nist.gov/div898/handbook/eda/section3/eda35b.htm>
///
/// This calculates time-weighted statistics: each sample is weighted by the
/// amount of time that elapses between when it is recorded and when the next
/// sample is added (or the stats are calculated). Time accumulation begins
/// immediately upon construction. Any time that elapses before the first
/// `add_sample` call is weighted with an implicit value of 0.
pub struct TimeWeightedUnivariateStats {
    /// The time-weighted sums of x, x^2, x^3, and x^4 used to calculate the
    /// distribution moments.
    sum_x: [f64; 4],
    total_weight: f64,
    last_sample: Option<f64>,
    maximum_value: f64,
    clock: Rc<dyn Clock>,
    last_time: TimeTicks,
    is_paused: bool,
}

impl TimeWeightedUnivariateStats {
    /// `clock` is `None` for the system clock.
    pub fn new(clock: Option<Rc<dyn Clock>>) -> Self {
        let clock: Rc<dyn Clock> = clock.unwrap_or_else(|| Rc::new(DefaultTickClock));
        let last_time = clock.now_ticks();
        Self {
            sum_x: [0.0; 4],
            total_weight: 0.0,
            last_sample: None,
            maximum_value: 0.0,
            clock,
            last_time,
            is_paused: false,
        }
    }

    /// Adds a new sample to the distribution. The sample's ultimate weight will
    /// be the time between this being called and the next call to `add_sample`
    /// or `calculate_stats`.
    pub fn add_sample(&mut self, sample: f64) {
        self.accumulate_outstanding();
        // The same as `std::max(maximum_value_, sample)`: the later argument
        // is returned only when the first one is smaller.
        self.maximum_value = if self.last_sample.is_some() {
            if self.maximum_value < sample {
                sample
            } else {
                self.maximum_value
            }
        } else {
            sample
        };
        self.last_sample = Some(sample);
    }

    /// Pauses the time accumulation. Outstanding time for the current sample is
    /// accumulated before pausing.
    pub fn pause(&mut self) {
        self.accumulate_outstanding();
        self.is_paused = true;
    }

    /// Resumes the time accumulation.
    pub fn resume(&mut self) {
        if !self.is_paused {
            return;
        }
        self.is_paused = false;
        self.last_time = self.clock.now_ticks();
    }

    /// Calculates the population distribution mean, variance, skewness, and
    /// kurtosis of the observed data. This flushes any unaccumulated time for
    /// the current value into the stats. Returns `None` if no samples were
    /// added.
    pub fn calculate_stats(&mut self) -> Option<DistributionMoments> {
        self.last_sample?;
        self.accumulate_outstanding();

        let mut result = DistributionMoments::default();
        if self.total_weight.abs() < 1E-7 {
            return Some(result);
        }

        let mut ex = [0.0_f64; 4];
        for (e, sum) in ex.iter_mut().zip(self.sum_x.iter()) {
            *e = sum / self.total_weight;
        }
        let mut mu = [0.0_f64; 4];
        let mut prev = 1.0_f64;
        for m in mu.iter_mut() {
            *m = prev * ex[0];
            prev = *m;
        }

        let mut sigma = [0.0_f64; 4];
        sigma[1] = ex[1] - mu[1];
        sigma[0] = sigma[1].sqrt();
        sigma[2] = sigma[1] * sigma[0];
        sigma[3] = sigma[2] * sigma[0];

        result.mean = mu[0];
        result.variance = sigma[1];
        if sigma[3].abs() < 1E-7 {
            return Some(result);
        }

        result.skewness = (ex[2] - 3.0 * mu[0] * sigma[1] - mu[2]) / sigma[2];
        result.excess_kurtosis =
            (ex[3] - 4.0 * mu[0] * ex[2] + 6.0 * mu[1] * ex[1] - 3.0 * mu[3]) / sigma[3] - 3.0;
        Some(result)
    }

    /// Returns the maximum sample value observed, or `None` if no samples were
    /// added.
    pub fn maximum_value(&self) -> Option<f64> {
        self.last_sample.map(|_| self.maximum_value)
    }

    /// Returns the last sample value observed, or `None` if no samples were
    /// added.
    pub fn last_sample(&self) -> Option<f64> {
        self.last_sample
    }

    /// Accumulates the currently held `last_sample` over the elapsed time since
    /// `last_time`, then advances `last_time`.
    fn accumulate_outstanding(&mut self) {
        if self.is_paused {
            return;
        }
        let now = self.clock.now_ticks();
        let elapsed = now - self.last_time;
        if elapsed > TimeDelta::ZERO {
            let weight = elapsed.in_micros() as f64;
            let value = self.last_sample.unwrap_or(0.0);
            let mut prev = 1.0_f64;
            for sum in self.sum_x.iter_mut() {
                let x = prev * value;
                *sum += x * weight;
                prev = x;
            }
            self.total_weight += weight;
        }
        self.last_time = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    /// A stats object on a clock that the test moves.
    fn setup() -> (TestClock, TimeWeightedUnivariateStats) {
        let clock = TestClock::default();
        let stats = TimeWeightedUnivariateStats::new(Some(Rc::new(clock.clone())));
        (clock, stats)
    }

    fn fast_forward(clock: &TestClock, micros: i64) {
        clock.advance(TimeDelta::from_micros(micros));
    }

    /// `EXPECT_DOUBLE_EQ`: equal within 4 units in the last place.
    fn assert_close(actual: f64, expected: f64) {
        fn ordered(x: f64) -> i64 {
            let bits = x.to_bits() as i64;
            if bits < 0 {
                i64::MIN.wrapping_sub(bits)
            } else {
                bits
            }
        }
        let distance = ordered(actual)
            .wrapping_sub(ordered(expected))
            .unsigned_abs();
        assert!(
            actual == expected || (!actual.is_nan() && !expected.is_nan() && distance <= 4),
            "{actual} != {expected}"
        );
    }

    #[test]
    fn no_data() {
        let (_clock, mut stats) = setup();
        assert!(stats.calculate_stats().is_none());
        assert!(stats.maximum_value().is_none());
    }

    #[test]
    fn implicit_zero_initial_value() {
        let (clock, mut stats) = setup();
        // Advance time without calling add_sample.
        fast_forward(&clock, 1);
        // Results should still be explicitly None if no value is set.
        assert!(stats.calculate_stats().is_none());
        assert!(stats.maximum_value().is_none());
    }

    #[test]
    fn one_data_point() {
        let (clock, mut stats) = setup();
        stats.add_sample(1.0);
        fast_forward(&clock, 1);
        let moments = stats.calculate_stats().expect("moments");
        assert_close(moments.mean, 1.0);
        assert_close(moments.variance, 0.0);
        assert_close(moments.skewness, 0.0);
        assert_close(moments.excess_kurtosis, -3.0);
    }

    #[test]
    fn two_data_points_equal_weight() {
        let (clock, mut stats) = setup();
        stats.add_sample(1.0);
        fast_forward(&clock, 1);
        stats.add_sample(2.0);
        fast_forward(&clock, 1);
        let moments = stats.calculate_stats().expect("moments");
        assert_close(moments.mean, 1.5);
        assert_close(moments.variance, 0.25);
        assert_close(moments.skewness, 0.0);
        assert_close(moments.excess_kurtosis, -2.0);
    }

    #[test]
    fn two_data_points_unequal_weight() {
        let (clock, mut stats) = setup();
        stats.add_sample(1.0);
        fast_forward(&clock, 3);
        stats.add_sample(2.0);
        fast_forward(&clock, 1);
        let moments = stats.calculate_stats().expect("moments");
        assert_close(moments.mean, 5.0 / 4.0);
        assert_close(moments.variance, 3.0 / 16.0);
        assert_close(moments.skewness, 2.0 / 3.0_f64.sqrt());
        assert_close(moments.excess_kurtosis, -2.0 / 3.0);
    }

    #[test]
    fn maximum_value() {
        let (clock, mut stats) = setup();
        assert!(stats.maximum_value().is_none());
        stats.add_sample(1.0);
        assert_eq!(stats.maximum_value(), Some(1.0));
        fast_forward(&clock, 1);
        stats.add_sample(5.0);
        assert_eq!(stats.maximum_value(), Some(5.0));
        fast_forward(&clock, 1);
        stats.add_sample(3.0);
        assert_eq!(stats.maximum_value(), Some(5.0));
    }

    #[test]
    fn pause_and_resume() {
        let (clock, mut stats) = setup();
        stats.add_sample(1.0);
        fast_forward(&clock, 2);
        stats.pause();
        // This time shouldn't be accumulated since it's paused.
        fast_forward(&clock, 5);
        stats.resume();
        fast_forward(&clock, 2);
        // Total active time is 4 microseconds at value 1.
        let moments = stats.calculate_stats().expect("moments");
        assert_close(moments.mean, 1.0);
    }

    #[test]
    fn add_sample_while_paused() {
        let (clock, mut stats) = setup();
        stats.add_sample(1.0);
        fast_forward(&clock, 2);
        stats.pause();
        // Change the value while paused. The time spent paused should be
        // ignored, but the new value should be recognized once resumed.
        fast_forward(&clock, 5);
        stats.add_sample(3.0);
        fast_forward(&clock, 5);
        stats.resume();
        fast_forward(&clock, 2);
        // Total active time: 2us at value 1, and 2us at value 3.
        // Paused time (10us) is completely ignored.
        let moments = stats.calculate_stats().expect("moments");
        // (1*2 + 3*2) / 4 = 8 / 4 = 2
        assert_close(moments.mean, 2.0);
    }

    #[test]
    fn redundant_pause_and_resume() {
        let (clock, mut stats) = setup();
        stats.add_sample(2.0);
        fast_forward(&clock, 2);
        // Redundant pauses should be a no-op.
        stats.pause();
        stats.pause();
        fast_forward(&clock, 5);
        // Redundant resumes should be a no-op.
        stats.resume();
        stats.resume();
        fast_forward(&clock, 2);
        // Total active time: 4us at value 2.
        let moments = stats.calculate_stats().expect("moments");
        assert_close(moments.mean, 2.0);
    }

    #[test]
    fn calculate_stats_flushes_outstanding_time() {
        let (clock, mut stats) = setup();
        stats.add_sample(5.0);
        fast_forward(&clock, 4);
        // calculate_stats accumulates the 4us without a manual update, pause,
        // or new value.
        let moments = stats.calculate_stats().expect("moments");
        assert_close(moments.mean, 5.0);
    }

    #[test]
    fn last_sample_is_kept() {
        let (clock, mut stats) = setup();
        assert!(stats.last_sample().is_none());
        stats.add_sample(4.0);
        fast_forward(&clock, 1);
        stats.add_sample(-2.0);
        assert_eq!(stats.last_sample(), Some(-2.0));
        assert_eq!(stats.maximum_value(), Some(4.0));
    }

    #[test]
    fn system_clock_is_used_without_a_clock() {
        // The elapsed time is not known here, so only the results that do not
        // depend on it are checked.
        let mut stats = TimeWeightedUnivariateStats::new(None);
        stats.add_sample(7.0);
        assert!(stats.calculate_stats().is_some());
        assert_eq!(stats.maximum_value(), Some(7.0));
        assert_eq!(stats.last_sample(), Some(7.0));
    }
}
