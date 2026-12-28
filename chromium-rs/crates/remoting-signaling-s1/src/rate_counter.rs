// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/rate_counter.h` and `.cc`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

/// The clock that `RateCounter::new` uses. It is the wall clock for `now()`,
/// and a monotonic clock for `now_ticks()`, counted from the first call in the
/// process.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultTickClock;

fn process_start() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

impl Clock for DefaultTickClock {
    fn now(&self) -> Time {
        let micros = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(since_epoch) => i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX),
            Err(_) => 0,
        };
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let micros = i64::try_from(process_start().elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// Measures average rate per second of a sequence of point rate samples over a
/// specified time window. This can be used to measure bandwidth, frame rates,
/// etc.
///
/// Like the C++ class, it is bound to one thread: it holds an `Rc`.
pub struct RateCounter {
    /// Time window over which to calculate the rate.
    time_window: TimeDelta,
    /// Data points in the order in which they were recorded.
    data_points: RefCell<VecDeque<(TimeTicks, i64)>>,
    /// Sum of values in `data_points`.
    sum: RefCell<i64>,
    tick_clock: Rc<dyn Clock>,
}

impl RateCounter {
    /// Constructs a rate counter over the specified `time_window`.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `time_window` is not positive (`DCHECK_GT`).
    pub fn new(time_window: TimeDelta) -> Self {
        Self::with_tick_clock(time_window, Rc::new(DefaultTickClock))
    }

    /// Constructs a RateCounter for tests with an alternate tick clock.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `time_window` is not positive (`DCHECK_GT`).
    pub fn with_tick_clock(time_window: TimeDelta, tick_clock: Rc<dyn Clock>) -> Self {
        debug_assert!(time_window > TimeDelta::default());
        Self {
            time_window,
            data_points: RefCell::new(VecDeque::new()),
            sum: RefCell::new(0),
            tick_clock,
        }
    }

    /// Records a point event count to include in the rate.
    pub fn record(&self, value: i64) {
        let now = self.tick_clock.now_ticks();
        self.evict_old_data_points(now);
        {
            let mut sum = self.sum.borrow_mut();
            *sum = sum.wrapping_add(value);
        }
        self.data_points.borrow_mut().push_back((now, value));
    }

    /// Returns the rate-per-second of values recorded over the time window.
    /// Rates reported before `time_window` has elapsed are not accurate.
    pub fn rate(&self) -> f64 {
        // This is just to ensure the rate is up to date.
        self.evict_old_data_points(self.tick_clock.now_ticks());
        *self.sum.borrow() as f64 / self.time_window.in_secs_f64()
    }

    /// Removes data points more than `time_window` older than `now`.
    fn evict_old_data_points(&self, now: TimeTicks) {
        // Remove data points outside of the window.
        let window_start = now - self.time_window;
        let mut points = self.data_points.borrow_mut();
        let mut sum = self.sum.borrow_mut();
        while let Some(&(time, value)) = points.front() {
            if time > window_start {
                break;
            }
            *sum = sum.wrapping_sub(value);
            points.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    const TEST_VALUES: [i64; 7] = [10, 20, 30, 10, 25, 16, 15];

    fn counter(window: TimeDelta) -> (TestClock, RateCounter) {
        let clock = TestClock::default();
        let counter = RateCounter::with_tick_clock(window, Rc::new(clock.clone()));
        (clock, counter)
    }

    // One second window and one sample per second, so rate equals each sample.
    #[test]
    fn one_second_window() {
        let (clock, rate_counter) = counter(TimeDelta::from_secs(1));
        assert_eq!(rate_counter.rate(), 0.0);
        for value in TEST_VALUES {
            clock.advance(TimeDelta::from_secs(1));
            rate_counter.record(value);
            assert_eq!(rate_counter.rate(), value as f64);
        }
    }

    // Record all samples instantaneously, so the rate is the total of the samples.
    #[test]
    fn one_second_window_all_samples() {
        let (_clock, rate_counter) = counter(TimeDelta::from_secs(1));
        assert_eq!(rate_counter.rate(), 0.0);
        let mut expected = 0.0;
        for value in TEST_VALUES {
            rate_counter.record(value);
            expected += value as f64;
        }
        assert_eq!(rate_counter.rate(), expected);
    }

    // Two second window, one sample per second. For all but the first sample,
    // the rate should be the average of it and the preceding one. For the first
    // it will be the average of the sample with zero.
    #[test]
    fn two_second_window() {
        let (clock, rate_counter) = counter(TimeDelta::from_secs(2));
        assert_eq!(rate_counter.rate(), 0.0);
        for (i, value) in TEST_VALUES.iter().enumerate() {
            clock.advance(TimeDelta::from_secs(1));
            rate_counter.record(*value);
            let mut expected = *value as f64;
            if i > 0 {
                expected += TEST_VALUES[i - 1] as f64;
            }
            expected /= 2.0;
            assert_eq!(rate_counter.rate(), expected);
        }
    }

    // Sample over a window one second shorter than the number of samples. Rate
    // should be the average of all but the first sample.
    #[test]
    fn long_window() {
        let window_seconds = TEST_VALUES.len() as i64 - 1;
        let (clock, rate_counter) = counter(TimeDelta::from_secs(window_seconds));
        assert_eq!(rate_counter.rate(), 0.0);
        let mut expected = 0.0;
        for (i, value) in TEST_VALUES.iter().enumerate() {
            clock.advance(TimeDelta::from_secs(1));
            rate_counter.record(*value);
            if i != 0 {
                expected += *value as f64;
            }
        }
        expected /= window_seconds as f64;
        assert_eq!(rate_counter.rate(), expected);
    }

    #[test]
    fn default_clock_constructs_and_reads_zero() {
        let rate_counter = RateCounter::new(TimeDelta::from_secs(1));
        assert_eq!(rate_counter.rate(), 0.0);
    }
}
