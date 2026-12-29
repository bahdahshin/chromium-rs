// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/network_time/time_tracker/time_tracker.h` and `.cc`.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta, TimeTicks};

/// `network_time::kMaxClockDivergence`: `base::Seconds(60)`.
const MAX_CLOCK_DIVERGENCE: TimeDelta = TimeDelta::from_millis(60_000);

/// `TimeTracker::TimeTrackerState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeTrackerState {
    pub system_time: Time,
    pub system_ticks: TimeTicks,
    pub known_time: Time,
    pub uncertainty: TimeDelta,
}

/// `base::TimeDelta::magnitude()`.
fn magnitude(delta: TimeDelta) -> TimeDelta {
    if delta < TimeDelta::default() {
        TimeDelta::default() - delta
    } else {
        delta
    }
}

/// `network_time::TimeTracker`.
#[derive(Clone, Debug)]
pub struct TimeTracker {
    state: TimeTrackerState,
}

impl TimeTracker {
    /// `TimeTracker::TimeTracker()`.
    pub fn new(
        system_time: Time,
        system_ticks: TimeTicks,
        time: Time,
        uncertainty: TimeDelta,
    ) -> Self {
        Self {
            state: TimeTrackerState {
                system_time,
                system_ticks,
                known_time: time,
                uncertainty,
            },
        }
    }

    /// `TimeTracker::GetTime()`. Returns the time and its uncertainty, or
    /// `None` when the time is unavailable. The C++ records the uncertainty
    /// with `base::UmaHistogramMediumTimes` in milliseconds, which `histograms`
    /// receives.
    pub fn get_time(
        &self,
        system_time: Time,
        system_ticks: TimeTicks,
        histograms: &Histograms,
    ) -> Option<(Time, TimeDelta)> {
        let tick_delta = system_ticks - self.state.system_ticks;
        let time_delta = system_time - self.state.system_time;
        if time_delta.in_millis() < 0 {
            // DVLOG(1): the wall clock runs backward.
            return None;
        }
        let divergence = tick_delta - time_delta;
        if magnitude(divergence) > MAX_CLOCK_DIVERGENCE {
            // DVLOG(1): the clocks diverge.
            return None;
        }
        let time = self.state.known_time + tick_delta;
        let total_uncertainty = self.state.uncertainty + divergence;
        histograms.record(
            "NetworkTime.EstimatedTimeUncertainty",
            total_uncertainty.in_millis(),
        );
        Some((time, total_uncertainty))
    }

    /// `TimeTracker::GetStateAtCreation()`.
    pub fn get_state_at_creation(&self) -> TimeTrackerState {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNCERTAINTY_HISTOGRAM: &str = "NetworkTime.EstimatedTimeUncertainty";

    /// The start of the wall clock and of the tick clock of the C++ fixture.
    /// The two clocks are moved apart in the tests, as in the C++.
    fn start() -> (Time, TimeTicks) {
        (
            Time::UNIX_EPOCH + TimeDelta::from_days(1),
            TimeTicks::default() + TimeDelta::from_days(1),
        )
    }

    #[test]
    fn system_clock_is_wrong() {
        let (wall, ticks) = start();
        let in_network_time = wall - TimeDelta::from_days(90);
        let tracker = TimeTracker::new(wall, ticks, in_network_time, TimeDelta::default());
        let histograms = Histograms::default();

        let out = tracker.get_time(wall, ticks, &histograms);
        assert_eq!(Some((in_network_time, TimeDelta::default())), out);
        assert_eq!(1, histograms.total(UNCERTAINTY_HISTOGRAM));
    }

    #[test]
    fn small_divergence() {
        let (wall, ticks) = start();
        let in_network_time = wall;
        let tracker = TimeTracker::new(wall, ticks, in_network_time, TimeDelta::default());
        // The tick clock runs 30 seconds ahead, which is under the limit.
        let later_ticks = ticks + TimeDelta::from_secs(30);
        let histograms = Histograms::default();

        let out = tracker.get_time(wall, later_ticks, &histograms);
        assert_eq!(
            Some(in_network_time + TimeDelta::from_secs(30)),
            out.map(|(time, _)| time)
        );
        assert_eq!(1, histograms.total(UNCERTAINTY_HISTOGRAM));
    }

    #[test]
    fn big_divergence() {
        let (wall, ticks) = start();
        let tracker = TimeTracker::new(wall, ticks, wall, TimeDelta::default());
        // The tick clock runs 61 seconds ahead, which is over the limit.
        let later_ticks = ticks + TimeDelta::from_secs(61);
        let histograms = Histograms::default();

        assert_eq!(None, tracker.get_time(wall, later_ticks, &histograms));
        assert_eq!(0, histograms.total(UNCERTAINTY_HISTOGRAM));
    }

    #[test]
    fn time_ran_backwards() {
        let (wall, ticks) = start();
        let tracker = TimeTracker::new(wall, ticks, wall, TimeDelta::default());
        let earlier_wall = wall - TimeDelta::from_secs(1);
        let histograms = Histograms::default();

        assert_eq!(None, tracker.get_time(earlier_wall, ticks, &histograms));
        assert_eq!(0, histograms.total(UNCERTAINTY_HISTOGRAM));
    }

    #[test]
    fn uncertainty_calculation() {
        let (wall, ticks) = start();
        let initial_uncertainty = TimeDelta::from_secs(5);
        let tracker = TimeTracker::new(wall, ticks, wall, initial_uncertainty);
        // The uncertainty is the initial uncertainty plus the divergence.
        let later_ticks = ticks + TimeDelta::from_secs(3);
        let histograms = Histograms::default();

        let out = tracker.get_time(wall, later_ticks, &histograms);
        assert_eq!(
            Some((wall + TimeDelta::from_secs(3), TimeDelta::from_secs(8))),
            out
        );
        assert_eq!(1, histograms.count(UNCERTAINTY_HISTOGRAM, 8000));
        assert_eq!(1, histograms.total(UNCERTAINTY_HISTOGRAM));
    }
}
