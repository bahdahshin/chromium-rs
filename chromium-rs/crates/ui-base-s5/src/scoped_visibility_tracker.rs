// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::ScopedVisibilityTracker`: adds up the time that something is shown.

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// Tracks how long the foreground state lasted, using `clock`, which must
/// outlive this value.
pub struct ScopedVisibilityTracker<'a> {
    clock: &'a dyn Clock,
    last_time_shown: TimeTicks,
    foreground_duration: TimeDelta,
    currently_in_foreground: bool,
}

impl<'a> ScopedVisibilityTracker<'a> {
    pub fn new(clock: &'a dyn Clock, is_shown: bool) -> Self {
        let mut tracker = Self {
            clock,
            last_time_shown: TimeTicks::default(),
            foreground_duration: TimeDelta::default(),
            currently_in_foreground: false,
        };
        if is_shown {
            tracker.on_shown();
        }
        tracker
    }

    pub fn on_shown(&mut self) {
        self.update(true);
    }

    pub fn on_hidden(&mut self) {
        self.update(false);
    }

    /// The total time in the foreground, including the current period.
    pub fn foreground_duration(&self) -> TimeDelta {
        if self.currently_in_foreground {
            return self.foreground_duration + (self.clock.now_ticks() - self.last_time_shown);
        }
        self.foreground_duration
    }

    pub fn currently_in_foreground(&self) -> bool {
        self.currently_in_foreground
    }

    fn update(&mut self, in_foreground: bool) {
        let now = self.clock.now_ticks();
        if self.currently_in_foreground {
            self.foreground_duration += now - self.last_time_shown;
        }
        if in_foreground {
            self.last_time_shown = now;
        }
        self.currently_in_foreground = in_foreground;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    fn minutes(n: i64) -> TimeDelta {
        TimeDelta::from_minutes(n)
    }

    #[test]
    fn never_visible() {
        let clock = TestClock::default();
        let tracker = ScopedVisibilityTracker::new(&clock, false);
        clock.advance(minutes(10));
        assert_eq!(minutes(0), tracker.foreground_duration());
    }

    #[test]
    fn simple_visibility() {
        let clock = TestClock::default();
        let tracker = ScopedVisibilityTracker::new(&clock, true);
        clock.advance(minutes(10));
        assert_eq!(minutes(10), tracker.foreground_duration());
    }

    #[test]
    fn hidden_then_shown() {
        let clock = TestClock::default();
        let mut tracker = ScopedVisibilityTracker::new(&clock, true);
        clock.advance(minutes(1));
        assert_eq!(minutes(1), tracker.foreground_duration());

        tracker.on_hidden();
        clock.advance(minutes(2));
        assert_eq!(minutes(1), tracker.foreground_duration());

        tracker.on_shown();
        clock.advance(minutes(3));
        assert_eq!(minutes(4), tracker.foreground_duration());
    }

    #[test]
    fn initially_hidden() {
        let clock = TestClock::default();
        let mut tracker = ScopedVisibilityTracker::new(&clock, false);
        clock.advance(minutes(1));
        assert_eq!(minutes(0), tracker.foreground_duration());

        tracker.on_shown();
        clock.advance(minutes(2));
        assert_eq!(minutes(2), tracker.foreground_duration());
    }

    #[test]
    fn double_notifications() {
        let clock = TestClock::default();
        let mut tracker = ScopedVisibilityTracker::new(&clock, false);
        clock.advance(minutes(1));
        assert_eq!(minutes(0), tracker.foreground_duration());

        tracker.on_hidden();
        clock.advance(minutes(1));
        assert_eq!(minutes(0), tracker.foreground_duration());

        tracker.on_shown();
        clock.advance(minutes(2));
        assert_eq!(minutes(2), tracker.foreground_duration());

        tracker.on_shown();
        clock.advance(minutes(2));
        assert_eq!(minutes(4), tracker.foreground_duration());
    }
}
