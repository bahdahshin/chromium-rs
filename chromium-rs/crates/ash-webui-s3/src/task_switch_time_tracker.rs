// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/metrics/task_switch_time_tracker.{h,cc}`.
//!
//! The histogram is recorded through [`Histograms`], which stands in for
//! `base::Histogram::FactoryGet`: each sample is the whole number of seconds
//! between two task switches.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

/// Number of buckets of the histogram (`kBucketCount`).
pub const BUCKET_COUNT: usize = 50;
/// Lower bound of the histogram in seconds (`kMinBucketSizeInSeconds`).
pub const MIN_BUCKET_SIZE_IN_SECONDS: i64 = 0;
/// Upper bound of the histogram in seconds (`kMaxBucketSizeInSeconds`).
pub const MAX_BUCKET_SIZE_IN_SECONDS: i64 = 60 * 60;

/// The clock that `base::DefaultTickClock` and `base::Clock` use.
#[derive(Debug, Default)]
struct DefaultTickClock;

fn process_start() -> &'static Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now)
}

impl Clock for DefaultTickClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = process_start().elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        // Start at one second, so that no tick is null.
        TimeTicks::from_origin(TimeDelta::from_secs(1) + TimeDelta::from_micros(micros))
    }
}

/// `ash::TaskSwitchTimeTracker`: records the time between two task switches.
pub struct TaskSwitchTimeTracker {
    /// The histogram name to record data to.
    histogram_name: String,
    /// Where the samples go.
    histograms: Histograms,
    /// Tracks the last time `on_task_switch()` was called. A null value is
    /// interpreted as not set.
    last_action_time: TimeTicks,
    /// The clock used to determine `last_action_time`.
    tick_clock: Rc<dyn Clock>,
}

impl TaskSwitchTimeTracker {
    /// Creates a tracker that records to the histogram `histogram_name`.
    pub fn new(histogram_name: &str, histograms: Histograms) -> Self {
        Self::with_tick_clock(histogram_name, histograms, Rc::new(DefaultTickClock))
    }

    /// Creates a tracker with a custom clock (`TaskSwitchTimeTrackerTestAPI`).
    pub(crate) fn with_tick_clock(
        histogram_name: &str,
        histograms: Histograms,
        tick_clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            histogram_name: histogram_name.to_owned(),
            histograms,
            last_action_time: TimeTicks::default(),
            tick_clock,
        }
    }

    /// Notifies `self` that a task switch has occurred. A histogram data point
    /// is recorded for all calls but the first.
    pub fn on_task_switch(&mut self) {
        if !self.has_last_action_time() {
            self.set_last_action_time();
        } else {
            self.record_time_delta();
        }
    }

    /// Returns true if `last_action_time` has a valid value.
    fn has_last_action_time(&self) -> bool {
        !self.last_action_time.is_null()
    }

    /// Sets `last_action_time` to the clock's current value and returns the
    /// previous value.
    fn set_last_action_time(&mut self) -> TimeTicks {
        let previous_last_action_time = self.last_action_time;
        self.last_action_time = self.tick_clock.now_ticks();
        previous_last_action_time
    }

    /// Records a data point in the histogram.
    ///
    /// # Panics
    ///
    /// Panics if the clock went backwards, as the C++ `CHECK_GE` does.
    fn record_time_delta(&mut self) {
        let previous_last_action_time = self.set_last_action_time();
        let time_delta = self.last_action_time - previous_last_action_time;
        assert!(
            time_delta >= TimeDelta::default(),
            "the tick clock went backwards"
        );
        // `InSeconds()` truncates; the value is not negative here.
        let seconds = time_delta.in_secs_f64() as i64;
        self.histograms.record(&self.histogram_name, seconds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    const HISTOGRAM_NAME: &str = "Dummy.Histogram";

    /// Wraps the tracker with a test clock, as `TaskSwitchTimeTrackerTestAPI`
    /// does, and moves the clock 1 ms forward, as the C++ `SetUp` does.
    struct Fixture {
        clock: TestClock,
        histograms: Histograms,
        tracker: TaskSwitchTimeTracker,
    }

    impl Fixture {
        fn new() -> Self {
            let clock = TestClock::default();
            let histograms = Histograms::default();
            let tracker = TaskSwitchTimeTracker::with_tick_clock(
                HISTOGRAM_NAME,
                histograms.clone(),
                Rc::new(clock.clone()),
            );
            clock.advance(TimeDelta::from_millis(1));
            Self {
                clock,
                histograms,
                tracker,
            }
        }

        fn has_last_action_time(&self) -> bool {
            self.tracker.has_last_action_time()
        }
    }

    #[test]
    fn has_last_action_time_should_be_false_after_construction() {
        let fixture = Fixture::new();
        assert!(!fixture.has_last_action_time());
    }

    #[test]
    fn has_last_action_time_should_be_true_after_on_task_switch() {
        let mut fixture = Fixture::new();
        fixture.tracker.on_task_switch();
        assert!(fixture.has_last_action_time());
        // The first switch only sets the time; nothing is recorded yet.
        assert_eq!(fixture.histograms.total(HISTOGRAM_NAME), 0);
    }

    #[test]
    fn record_after_two_task_switches() {
        let mut fixture = Fixture::new();
        fixture.tracker.on_task_switch();
        fixture.clock.advance(TimeDelta::from_millis(2));
        fixture.tracker.on_task_switch();
        assert_eq!(fixture.histograms.total(HISTOGRAM_NAME), 1);
        assert_eq!(fixture.histograms.count(HISTOGRAM_NAME, 0), 1);

        fixture.clock.advance(TimeDelta::from_secs(1));
        fixture.tracker.on_task_switch();
        assert_eq!(fixture.histograms.total(HISTOGRAM_NAME), 2);
        assert_eq!(fixture.histograms.count(HISTOGRAM_NAME, 1), 1);
    }

    #[test]
    fn default_clock_is_never_null_and_never_goes_back() {
        let clock = DefaultTickClock;
        let first = clock.now_ticks();
        let second = clock.now_ticks();
        assert!(!first.is_null());
        assert!(second >= first);
    }
}
