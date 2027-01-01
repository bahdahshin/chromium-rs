// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/service/glic_state_tracker.{h,cc}`.
//!
//! C++ reads `base::TimeTicks::Now()` inside each call. Here the caller passes
//! the clock, so that tests can move it.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histogram samples that this thread has recorded. The clone shares the
/// same samples. Durations are recorded in milliseconds.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// `glic::GlicStateTracker`.
#[derive(Debug)]
pub struct GlicStateTracker {
    state: bool,
    last_change_time: TimeTicks,
    total_duration: TimeDelta,
    /// The histogram for uninterrupted durations, or `None` for no histogram.
    histogram_name: Option<&'static str>,
}

impl GlicStateTracker {
    /// `GlicStateTracker(bool initial_state, const char* histogram_name)`.
    pub fn new(
        initial_state: bool,
        histogram_name: Option<&'static str>,
        clock: &dyn Clock,
    ) -> Self {
        Self {
            state: initial_state,
            last_change_time: clock.now_ticks(),
            total_duration: TimeDelta::ZERO,
            histogram_name,
        }
    }

    /// `OnStateChanged`: if the state goes from true to false, records the
    /// duration.
    pub fn on_state_changed(&mut self, new_state: bool, clock: &dyn Clock) {
        let now = clock.now_ticks();
        if new_state == self.state {
            return;
        }
        if self.state {
            let duration = now - self.last_change_time;
            self.total_duration += duration;
            self.record_duration(duration);
        }
        self.state = new_state;
        self.last_change_time = now;
    }

    /// `Finalize`: forces a change to false at the current time, to record the
    /// last duration.
    pub fn finalize(&mut self, clock: &dyn Clock) {
        if self.state {
            let now = clock.now_ticks();
            let duration = now - self.last_change_time;
            self.total_duration += duration;
            self.record_duration(duration);
            self.state = false;
            self.last_change_time = now;
        }
    }

    pub fn state(&self) -> bool {
        self.state
    }

    pub fn total_duration(&self) -> TimeDelta {
        self.total_duration
    }

    fn record_duration(&self, duration: TimeDelta) {
        if let Some(name) = self.histogram_name {
            // UmaHistogramCustomTimes: the sample is in milliseconds.
            HISTOGRAMS.with(|histograms| {
                histograms.borrow().record(name, duration.in_millis());
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    const NAME: &str = "Glic.Test.Duration";

    #[test]
    fn records_a_duration_when_the_state_goes_false() {
        let clock = TestClock::default();
        let mut tracker = GlicStateTracker::new(true, Some(NAME), &clock);
        clock.advance(TimeDelta::from_millis(1500));
        tracker.on_state_changed(false, &clock);
        assert!(!tracker.state());
        assert_eq!(tracker.total_duration(), TimeDelta::from_millis(1500));
        assert_eq!(histograms().samples(NAME), vec![1500]);
    }

    #[test]
    fn same_state_does_nothing() {
        let clock = TestClock::default();
        let mut tracker = GlicStateTracker::new(false, None, &clock);
        clock.advance(TimeDelta::from_secs(1));
        tracker.on_state_changed(false, &clock);
        assert_eq!(tracker.total_duration(), TimeDelta::ZERO);
    }

    #[test]
    fn finalize_records_the_open_duration_once() {
        let clock = TestClock::default();
        let mut tracker = GlicStateTracker::new(true, Some("Glic.Test.Finalize"), &clock);
        clock.advance(TimeDelta::from_secs(2));
        tracker.finalize(&clock);
        tracker.finalize(&clock);
        assert!(!tracker.state());
        assert_eq!(tracker.total_duration(), TimeDelta::from_secs(2));
        assert_eq!(histograms().samples("Glic.Test.Finalize"), vec![2000]);
    }
}
