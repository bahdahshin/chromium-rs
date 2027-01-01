// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/back_gesture_event.h` and `.cc`: the progress of a back gesture.

use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};

/// The monotonic clock that `TimeTicks::Now()` stands for here: the time since
/// the first call in this process.
fn now_ticks() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

/// The edge that a back gesture starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackGestureEventSwipeEdge {
    Left,
    Right,
}

/// `ui::BackGestureEvent`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackGestureEvent {
    progress: f32,
    time: TimeTicks,
}

impl BackGestureEvent {
    /// `BackGestureEvent(progress)`: the time is the current time, from
    /// [`now_ticks`].
    pub fn new(progress: f32) -> Self {
        Self {
            progress,
            time: now_ticks(),
        }
    }

    /// `BackGestureEvent(progress, time)`.
    pub fn with_time(progress: f32, time: TimeTicks) -> Self {
        Self { progress, time }
    }

    /// `progress()`.
    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// `time()`.
    pub fn time(&self) -> TimeTicks {
        self.time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_progress_and_the_given_time() {
        let event = BackGestureEvent::with_time(
            0.25,
            TimeTicks::from_origin(chromium_base::time::TimeDelta::from_micros(9)),
        );
        assert_eq!(event.progress(), 0.25);
        assert_eq!(event.time().since_origin().in_micros(), 9);
    }

    #[test]
    fn the_default_time_is_taken_from_the_clock_and_never_goes_back() {
        let first = BackGestureEvent::new(0.5).time();
        let second = BackGestureEvent::new(0.5).time();
        assert!(second >= first);
    }
}
