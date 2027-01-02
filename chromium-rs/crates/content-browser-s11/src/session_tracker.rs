// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/xr/metrics/session_tracker.h`.
//!
//! The `ukm::UkmRecorder` of the C++ code is in `services/metrics`, which is
//! not in this crate. The class only passes it on to the entry, so the entry
//! takes it through the trait [`UkmRecorder`] below.

use chromium_base::time::{Clock, Time, TimeDelta};

/// `ukm::UkmRecorder`, as the session tracker passes it on. The methods of
/// the recorder are not used here.
pub trait UkmRecorder {}

/// The C++ `T` of `SessionTracker<T>`: an entry that records itself with a
/// UKM recorder (`T::Record(ukm::UkmRecorder*)`).
pub trait UkmEntry {
    /// `Record(ukm::UkmRecorder* recorder)`.
    fn record(&self, recorder: &dyn UkmRecorder);
}

/// `content::SessionTracker<T>`: the start and end times of an XR session,
/// with the UKM entry that is recorded at its end.
pub struct SessionTracker<T> {
    ukm_entry: Box<T>,
    start_time: Time,
    stop_time: Time,
}

impl<T> SessionTracker<T> {
    /// Starts the session now. `clock` gives the current time, as
    /// `base::Time::Now()` does in C++.
    pub fn new(entry: Box<T>, clock: &dyn Clock) -> Self {
        let now = clock.now();
        Self {
            ukm_entry: entry,
            start_time: now,
            stop_time: now,
        }
    }

    /// `ukm_entry()`.
    pub fn ukm_entry(&self) -> &T {
        &self.ukm_entry
    }

    /// `ukm_entry()` for a mutable entry.
    pub fn ukm_entry_mut(&mut self) -> &mut T {
        &mut self.ukm_entry
    }

    /// `SetSessionEnd()`.
    pub fn set_session_end(&mut self, stop_time: Time) {
        self.stop_time = stop_time;
    }

    /// `GetRoundedDurationInSeconds()`. The duration is rounded down: to the
    /// hour after one hour, to 10 minutes after 10 minutes, and to the minute
    /// after one minute. Returns -1 if the session ends before it starts.
    pub fn get_rounded_duration_in_seconds(&self) -> i64 {
        if self.start_time > self.stop_time {
            // A negative value marks an invalid duration.
            return -1;
        }
        let duration: TimeDelta = self.stop_time - self.start_time;
        if duration.in_hours() > 1 {
            duration.in_hours() * 3600
        } else if duration.in_minutes() > 10 {
            (duration.in_minutes() / 10) * 10 * 60
        } else if duration.in_secs() > 60 {
            duration.in_minutes() * 60
        } else {
            duration.in_secs()
        }
    }
}

impl<T: UkmEntry> SessionTracker<T> {
    /// `RecordEntry()`: records the entry with `recorder`.
    ///
    /// # Panics
    ///
    /// Panics if `recorder` is `None`, which is the `CHECK` on
    /// `ukm::UkmRecorder::Get()` in C++.
    pub fn record_entry(&self, recorder: Option<&dyn UkmRecorder>) {
        let recorder = recorder.expect("UkmRecorder must exist");
        self.ukm_entry.record(recorder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{Clock, TestClock};

    struct FakeUkmEvent;

    impl UkmEntry for FakeUkmEvent {
        fn record(&self, _recorder: &dyn UkmRecorder) {}
    }

    #[test]
    fn session_tracker_get_rounded_duration_in_seconds() {
        let clock = TestClock::default();
        let mut tracker = SessionTracker::new(Box::new(FakeUkmEvent), &clock);
        let now = clock.now();

        tracker.set_session_end(now + TimeDelta::from_secs(8));
        assert_eq!(tracker.get_rounded_duration_in_seconds(), 8);

        // 3 min and 7 seconds, round down to nearest minute.
        tracker.set_session_end(now + TimeDelta::from_secs(187));
        assert_eq!(tracker.get_rounded_duration_in_seconds(), 180);

        // 22 minutes 34 seconds, rounds down to nearest 10 minutes.
        tracker.set_session_end(now + TimeDelta::from_secs(1254));
        assert_eq!(tracker.get_rounded_duration_in_seconds(), 1200);

        // 2 hours, 10 minutes, 22 seconds, rounds down nearest hour.
        tracker.set_session_end(now + TimeDelta::from_secs(7822));
        assert_eq!(tracker.get_rounded_duration_in_seconds(), 7200);
    }

    #[test]
    fn session_end_before_start_is_invalid() {
        let clock = TestClock::default();
        let mut tracker = SessionTracker::new(Box::new(FakeUkmEvent), &clock);
        tracker.set_session_end(clock.now() - TimeDelta::from_secs(1));
        assert_eq!(tracker.get_rounded_duration_in_seconds(), -1);
    }
}
