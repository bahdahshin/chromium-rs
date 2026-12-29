// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/wall_clock_time_source.h` and `wall_clock_time_source.cc`.
//!
//! [`WallClockTimeSource`] interpolates the media time from the wall clock,
//! while playback is ticking. The video renderer algorithm asks it to convert
//! media timestamps into wall clock times.
//!
//! The C++ class is an implementation of `media::TimeSource`, and its
//! `GetWallClockTimes` is the `TimeSource::WallClockTimeCB`. `TimeSource` is not
//! ported in any crate, so the methods are inherent here. The class has a lock
//! in C++, and the callbacks may run from another thread. Here it uses a
//! `RefCell` and stays on one thread, since the methods take `&self`.

use crate::time_util::{div_f64, floor_to_multiple, microseconds};
use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use media_base_s2::media_switches::COARSE_WALL_CLOCK_TIME_SOURCE;
use std::cell::RefCell;
use std::rc::Rc;

/// `WallClockTimeSource::kCoarseResolution`: 100 microseconds.
pub const COARSE_RESOLUTION: TimeDelta = TimeDelta::from_micros(100);

/// The state that the C++ guards with `lock_`.
#[derive(Clone, Debug)]
struct State {
    ticking: bool,
    /// The playback rate, which is 1.0 at first.
    playback_rate: f64,
    base_timestamp: TimeDelta,
    seek_time: TimeDelta,
    reference_time: TimeTicks,
}

/// `media::WallClockTimeSource`.
pub struct WallClockTimeSource {
    tick_clock: Rc<dyn Clock>,
    /// Whether `kCoarseWallClockTimeSource` was enabled when the source was
    /// made. The C++ reads the feature each time, and this reads it once.
    coarse: bool,
    state: RefCell<State>,
}

impl WallClockTimeSource {
    /// `WallClockTimeSource()`, which uses the default tick clock. The C++
    /// constructor for a test passes a tick clock, which is `tick_clock` here.
    pub fn new(tick_clock: Rc<dyn Clock>, features: &FeatureList) -> Self {
        Self {
            tick_clock,
            coarse: features.is_enabled(&COARSE_WALL_CLOCK_TIME_SOURCE),
            state: RefCell::new(State {
                ticking: false,
                playback_rate: 1.0,
                base_timestamp: TimeDelta::ZERO,
                seek_time: TimeDelta::ZERO,
                reference_time: TimeTicks::default(),
            }),
        }
    }

    /// `StartTicking()`. Must not be ticking already.
    pub fn start_ticking(&self) {
        let now = self.tick_clock.now_ticks();
        let mut state = self.state.borrow_mut();
        debug_assert!(!state.ticking);
        state.ticking = true;
        state.reference_time = now;
    }

    /// `StopTicking()`. Must be ticking.
    pub fn stop_ticking(&self) {
        let now = self.tick_clock.now_ticks();
        let current = self.current_media_time_locked();
        let mut state = self.state.borrow_mut();
        debug_assert!(state.ticking);
        state.base_timestamp = current;
        state.ticking = false;
        state.reference_time = now;
    }

    /// `SetPlaybackRate(playback_rate)`.
    pub fn set_playback_rate(&self, playback_rate: f64) {
        let now = self.tick_clock.now_ticks();
        let ticking = self.state.borrow().ticking;
        // Estimate the current media time with the old rate, to use as the new
        // base time for the new rate.
        let base = if ticking {
            Some(self.current_media_time_locked())
        } else {
            None
        };
        let mut state = self.state.borrow_mut();
        if let Some(base) = base {
            state.base_timestamp = base;
            state.reference_time = now;
        }
        state.playback_rate = playback_rate;
    }

    /// `SetMediaTime(time)`.
    ///
    /// # Panics
    ///
    /// Panics if the source is ticking. The C++ `CHECK` ends the process.
    pub fn set_media_time(&self, time: TimeDelta) {
        let mut state = self.state.borrow_mut();
        assert!(!state.ticking, "SetMediaTime() while ticking");
        state.base_timestamp = time;
        state.seek_time = time;
        state.reference_time = TimeTicks::default();
    }

    /// `CurrentMediaTime()`. With the coarse feature, the time is rounded down
    /// to [`COARSE_RESOLUTION`], but never before the seek time.
    pub fn current_media_time(&self) -> TimeDelta {
        let current_time = self.current_media_time_locked();
        if self.coarse {
            let seek_time = self.state.borrow().seek_time;
            return seek_time.max(floor_to_multiple(current_time, COARSE_RESOLUTION));
        }
        current_time
    }

    /// `GetWallClockTimes(media_timestamps, wall_clock_times)`. The C++
    /// `DCHECK` that `wall_clock_times` is empty is a `debug_assert`. Returns
    /// true if the time is moving.
    pub fn get_wall_clock_times(
        &self,
        media_timestamps: &[TimeDelta],
        wall_clock_times: &mut Vec<TimeTicks>,
    ) -> bool {
        let state = self.state.borrow();
        debug_assert!(wall_clock_times.is_empty());
        if media_timestamps.is_empty() {
            wall_clock_times.push(state.reference_time);
        } else {
            // When playback is paused (rate is zero), assume a rate of 1.0.
            let playback_rate = if state.playback_rate != 0.0 {
                state.playback_rate
            } else {
                1.0
            };
            wall_clock_times.reserve(media_timestamps.len());
            for media_timestamp in media_timestamps {
                let offset = div_f64(*media_timestamp - state.base_timestamp, playback_rate);
                wall_clock_times.push(state.reference_time + offset);
            }
        }
        state.playback_rate != 0.0 && state.ticking
    }

    /// `CurrentMediaTime_Locked()`.
    fn current_media_time_locked(&self) -> TimeDelta {
        let (ticking, playback_rate, base, reference) = {
            let state = self.state.borrow();
            (
                state.ticking,
                state.playback_rate,
                state.base_timestamp,
                state.reference_time,
            )
        };
        if !ticking || playback_rate == 0.0 {
            return base;
        }
        let now = self.tick_clock.now_ticks();
        let elapsed = now - reference;
        base + microseconds((elapsed.in_micros() as f64 * playback_rate) as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time_util::milliseconds;
    use chromium_base::time::TestClock;

    fn source_with_clock() -> (TestClock, WallClockTimeSource) {
        let clock = TestClock::default();
        let source = WallClockTimeSource::new(Rc::new(clock.clone()), &FeatureList::default());
        (clock, source)
    }

    #[test]
    fn times_are_not_moving_before_ticking() {
        let (_clock, source) = source_with_clock();
        let mut times = Vec::new();
        assert!(!source.get_wall_clock_times(&[milliseconds(1)], &mut times));
        assert_eq!(source.current_media_time(), TimeDelta::ZERO);
    }

    #[test]
    fn media_time_follows_the_clock_while_ticking() {
        let (clock, source) = source_with_clock();
        source.set_media_time(milliseconds(100));
        source.start_ticking();
        clock.advance(milliseconds(30));
        assert_eq!(source.current_media_time(), milliseconds(130));
        source.stop_ticking();
        clock.advance(milliseconds(30));
        assert_eq!(source.current_media_time(), milliseconds(130));
    }
}
