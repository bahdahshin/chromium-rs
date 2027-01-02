// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/contextual_cueing/nudge_cap_tracker.{h,cc}`.
//!
//! C++ reads `base::TimeTicks::Now()`. Here the clock is a parameter, so the
//! tests can move it. A [`chromium_base::task::TaskQueue`] is a clock.

use std::collections::VecDeque;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `contextual_cueing::NudgeCapTracker`. A nudge can be shown `cap_count` times
/// over `duration`.
pub struct NudgeCapTracker<C: Clock> {
    clock: C,
    /// The times at which recent nudges were shown, oldest first.
    recent_nudge_timestamps: VecDeque<TimeTicks>,
    /// The nudge can be shown `cap_count` times over `duration`.
    cap_count: usize,
    duration: TimeDelta,
}

impl<C: Clock> NudgeCapTracker<C> {
    /// Makes a tracker. A `cap_count` of zero means there is no restriction.
    pub fn new(clock: C, cap_count: usize, duration: TimeDelta) -> Self {
        Self {
            clock,
            recent_nudge_timestamps: VecDeque::new(),
            cap_count,
            duration,
        }
    }

    /// Returns whether the nudge is eligible to be shown.
    ///
    /// # Panics
    ///
    /// Panics if the oldest shown time is not in the past, as the C++ CHECK
    /// does.
    pub fn can_show_nudge(&self) -> bool {
        if self.cap_count == 0 {
            // No restriction.
            return true;
        }
        if self.recent_nudge_timestamps.len() < self.cap_count {
            return true;
        }
        let Some(&oldest) = self.recent_nudge_timestamps.front() else {
            return true;
        };
        let time_diff = self.clock.now_ticks() - oldest;
        assert!(
            time_diff > TimeDelta::ZERO,
            "CHECK failed: time_diff is positive"
        );
        time_diff > self.duration
    }

    /// Notifies that the nudge was shown to the user. This tracks the shown
    /// timestamps for the nudge cap calculation.
    ///
    /// # Panics
    ///
    /// Panics if more timestamps are kept than the cap allows, as the C++ CHECK
    /// does.
    pub fn cueing_nudge_shown(&mut self) {
        assert!(
            self.cap_count == 0 || self.recent_nudge_timestamps.len() <= self.cap_count,
            "CHECK failed: more nudges are kept than the cap"
        );
        if self.cap_count > 0 && self.recent_nudge_timestamps.len() == self.cap_count {
            self.recent_nudge_timestamps.pop_front();
        }
        self.recent_nudge_timestamps
            .push_back(self.clock.now_ticks());
    }

    /// Returns the time when the most recent nudge was shown.
    pub fn get_most_recent_nudge_time(&self) -> Option<TimeTicks> {
        self.recent_nudge_timestamps.back().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;

    #[test]
    fn no_restriction() {
        let queue = TaskQueue::default();
        let mut tracker = NudgeCapTracker::new(queue.clone(), 0, TimeDelta::ZERO);
        assert!(tracker.can_show_nudge());
        queue.fast_forward_by(TimeDelta::from_minutes(1));
        tracker.cueing_nudge_shown();
        assert!(tracker.can_show_nudge());
        tracker.cueing_nudge_shown();
        assert!(tracker.can_show_nudge());
    }

    #[test]
    fn basic() {
        let queue = TaskQueue::default();
        let mut tracker = NudgeCapTracker::new(queue.clone(), 3, TimeDelta::from_hours(24));
        for _ in 0..3 {
            assert!(tracker.can_show_nudge());
            queue.fast_forward_by(TimeDelta::from_minutes(1));
            tracker.cueing_nudge_shown();
        }
        assert!(!tracker.can_show_nudge());
        queue.fast_forward_by(TimeDelta::from_hours(25));
        assert!(tracker.can_show_nudge());
    }

    #[test]
    fn get_most_recent_time() {
        let queue = TaskQueue::default();
        let mut tracker = NudgeCapTracker::new(queue.clone(), 3, TimeDelta::from_hours(24));
        assert_eq!(tracker.get_most_recent_nudge_time(), None);
        tracker.cueing_nudge_shown();
        queue.fast_forward_by(TimeDelta::from_minutes(1));
        tracker.cueing_nudge_shown();
        queue.fast_forward_by(TimeDelta::from_minutes(1));
        tracker.cueing_nudge_shown();
        assert_eq!(
            tracker.get_most_recent_nudge_time(),
            Some(queue.now_ticks())
        );
    }
}
