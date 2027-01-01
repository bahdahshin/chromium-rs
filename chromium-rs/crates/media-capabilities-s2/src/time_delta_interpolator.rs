// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/time_delta_interpolator.{h,cc}`.

use std::rc::Rc;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use media_base_s1::timestamp_constants::NO_TIMESTAMP;

/// `media::TimeDeltaInterpolator`: interpolates a media time between two bounds
/// at a playback rate, using a clock for the wall time that has passed.
pub struct TimeDeltaInterpolator {
    /// `tick_clock_`: samples the wall time.
    tick_clock: Rc<dyn Clock>,
    /// `interpolating_`.
    interpolating: bool,
    /// The range of time to interpolate between.
    lower_bound: TimeDelta,
    upper_bound: TimeDelta,
    /// The monotonic system clock time used for interpolating between
    /// `lower_bound` and `upper_bound`.
    reference: TimeTicks,
    /// `playback_rate_`.
    playback_rate: f64,
}

impl TimeDeltaInterpolator {
    /// `TimeDeltaInterpolator::TimeDeltaInterpolator`: starts at zero with a
    /// rate of 0, and no upper bound. The C++ default rate is 0 as well, and
    /// callers set 1.0 before they use it.
    pub fn new(tick_clock: Rc<dyn Clock>) -> Self {
        Self {
            tick_clock,
            interpolating: false,
            lower_bound: TimeDelta::ZERO,
            upper_bound: NO_TIMESTAMP,
            reference: TimeTicks::default(),
            playback_rate: 0.0,
        }
    }

    /// `interpolating()`: whether the interpolator is returning interpolated
    /// values.
    pub fn interpolating(&self) -> bool {
        self.interpolating
    }

    /// `TimeDeltaInterpolator::StartInterpolating`. Returns the lower bound.
    /// Queries the clock for a new reference time.
    pub fn start_interpolating(&mut self) -> TimeDelta {
        debug_assert!(!self.interpolating);
        self.reference = self.tick_clock.now_ticks();
        self.interpolating = true;
        self.lower_bound
    }

    /// `TimeDeltaInterpolator::StopInterpolating`. Returns the time it stopped
    /// at, which becomes the new lower bound.
    pub fn stop_interpolating(&mut self) -> TimeDelta {
        debug_assert!(self.interpolating);
        self.lower_bound = self.get_interpolated_time();
        self.interpolating = false;
        self.lower_bound
    }

    /// `TimeDeltaInterpolator::SetPlaybackRate`. Queries the clock for a new
    /// reference time.
    pub fn set_playback_rate(&mut self, playback_rate: f64) {
        self.lower_bound = self.get_interpolated_time();
        self.reference = self.tick_clock.now_ticks();
        self.playback_rate = playback_rate;
    }

    /// `TimeDeltaInterpolator::SetBounds`. `upper_bound` must not be less than
    /// `lower_bound`, and `lower_bound` must not be [`NO_TIMESTAMP`]. Both
    /// bounds are clamped to zero or more.
    pub fn set_bounds(
        &mut self,
        lower_bound: TimeDelta,
        upper_bound: TimeDelta,
        capture_time: TimeTicks,
    ) {
        debug_assert!(lower_bound <= upper_bound);
        debug_assert!(lower_bound != NO_TIMESTAMP);
        self.lower_bound = lower_bound.max(TimeDelta::ZERO);
        self.upper_bound = upper_bound.max(TimeDelta::ZERO);
        self.reference = capture_time;
    }

    /// `TimeDeltaInterpolator::SetUpperBound`. `upper_bound` must not be
    /// [`NO_TIMESTAMP`]. Queries the clock for a new reference time.
    pub fn set_upper_bound(&mut self, upper_bound: TimeDelta) {
        debug_assert!(upper_bound != NO_TIMESTAMP);
        self.lower_bound = self.get_interpolated_time();
        self.reference = self.tick_clock.now_ticks();
        self.upper_bound = upper_bound;
    }

    /// `TimeDeltaInterpolator::GetInterpolatedTime`: the lower bound plus the
    /// wall time since the reference, scaled by the playback rate, and at most
    /// the upper bound when there is one. The scaled count saturates at the
    /// limits of `i64`, as the C++ conversion is not defined there.
    pub fn get_interpolated_time(&self) -> TimeDelta {
        if !self.interpolating {
            return self.lower_bound;
        }
        let elapsed_us = (self.tick_clock.now_ticks() - self.reference).in_micros();
        // Truncates toward zero, as the C++ static_cast<int64_t> does.
        let now_us = (elapsed_us as f64 * self.playback_rate) as i64;

        let interpolated_time = self.lower_bound + TimeDelta::from_micros(now_us);

        if self.upper_bound == NO_TIMESTAMP {
            return interpolated_time;
        }
        interpolated_time.min(self.upper_bound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    struct Fixture {
        clock: TestClock,
        interpolator: TimeDeltaInterpolator,
    }

    impl Fixture {
        fn new() -> Self {
            let clock = TestClock::default();
            let mut interpolator = TimeDeltaInterpolator::new(Rc::new(clock.clone()));
            interpolator.set_playback_rate(1.0);
            Self {
                clock,
                interpolator,
            }
        }

        fn advance_system_time(&self, delta: TimeDelta) {
            self.clock.advance(delta);
        }
    }

    #[test]
    fn created() {
        let fixture = Fixture::new();
        let expected = TimeDelta::from_secs(0);
        assert_eq!(expected, fixture.interpolator.get_interpolated_time());
    }

    #[test]
    fn start_interpolating_normal_speed() {
        let mut fixture = Fixture::new();
        let zero = TimeDelta::ZERO;
        let time_to_advance = TimeDelta::from_secs(2);
        assert_eq!(zero, fixture.interpolator.start_interpolating());
        fixture.advance_system_time(time_to_advance);
        assert_eq!(
            time_to_advance,
            fixture.interpolator.get_interpolated_time()
        );
    }

    #[test]
    fn start_interpolating_double_speed() {
        let mut fixture = Fixture::new();
        let zero = TimeDelta::ZERO;
        let time_to_advance = TimeDelta::from_secs(5);
        fixture.interpolator.set_playback_rate(2.0);
        assert_eq!(zero, fixture.interpolator.start_interpolating());
        fixture.advance_system_time(time_to_advance);
        assert_eq!(
            time_to_advance.mul(2),
            fixture.interpolator.get_interpolated_time()
        );
    }

    #[test]
    fn start_interpolating_half_speed() {
        let mut fixture = Fixture::new();
        let zero = TimeDelta::ZERO;
        let time_to_advance = TimeDelta::from_secs(4);
        fixture.interpolator.set_playback_rate(0.5);
        assert_eq!(zero, fixture.interpolator.start_interpolating());
        fixture.advance_system_time(time_to_advance);
        assert_eq!(
            time_to_advance.in_micros() / 2,
            fixture.interpolator.get_interpolated_time().in_micros()
        );
    }

    #[test]
    fn start_interpolating_zero_speed() {
        // We'll play for 2 seconds at normal speed, 4 seconds at zero speed, and
        // 8 seconds at normal speed.
        let mut fixture = Fixture::new();
        let zero = TimeDelta::ZERO;
        let play_duration1 = TimeDelta::from_secs(2);
        let play_duration2 = TimeDelta::from_secs(4);
        let play_duration3 = TimeDelta::from_secs(8);
        let expected = play_duration1 + play_duration3;
        assert_eq!(zero, fixture.interpolator.start_interpolating());
        fixture.advance_system_time(play_duration1);
        fixture.interpolator.set_playback_rate(0.0);
        fixture.advance_system_time(play_duration2);
        fixture.interpolator.set_playback_rate(1.0);
        fixture.advance_system_time(play_duration3);
        assert_eq!(expected, fixture.interpolator.get_interpolated_time());
    }

    #[test]
    fn start_interpolating_multi_speed() {
        // We'll play for 2 seconds at half speed, 4 seconds at normal speed, and
        // 8 seconds at double speed.
        let mut fixture = Fixture::new();
        let zero = TimeDelta::ZERO;
        let play_duration1 = TimeDelta::from_secs(2);
        let play_duration2 = TimeDelta::from_secs(4);
        let play_duration3 = TimeDelta::from_secs(8);
        let expected = TimeDelta::from_micros(play_duration1.in_micros() / 2)
            + play_duration2
            + play_duration3.mul(2);
        fixture.interpolator.set_playback_rate(0.5);
        assert_eq!(zero, fixture.interpolator.start_interpolating());
        fixture.advance_system_time(play_duration1);
        fixture.interpolator.set_playback_rate(1.0);
        fixture.advance_system_time(play_duration2);
        fixture.interpolator.set_playback_rate(2.0);
        fixture.advance_system_time(play_duration3);
        assert_eq!(expected, fixture.interpolator.get_interpolated_time());
    }

    #[test]
    fn stop_interpolating() {
        let mut fixture = Fixture::new();
        let zero = TimeDelta::ZERO;
        let play_duration = TimeDelta::from_secs(4);
        let pause_duration = TimeDelta::from_secs(20);
        let expected_first_pause = play_duration;
        let expected_second_pause = play_duration.mul(2);

        // Play for 4 seconds.
        assert_eq!(zero, fixture.interpolator.start_interpolating());
        fixture.advance_system_time(play_duration);

        // Pause for 20 seconds.
        assert_eq!(
            expected_first_pause,
            fixture.interpolator.stop_interpolating()
        );
        assert_eq!(
            expected_first_pause,
            fixture.interpolator.get_interpolated_time()
        );
        fixture.advance_system_time(pause_duration);
        assert_eq!(
            expected_first_pause,
            fixture.interpolator.get_interpolated_time()
        );

        // Play again for 4 more seconds.
        assert_eq!(
            expected_first_pause,
            fixture.interpolator.start_interpolating()
        );
        fixture.advance_system_time(play_duration);
        assert_eq!(
            expected_second_pause,
            fixture.interpolator.stop_interpolating()
        );
        assert_eq!(
            expected_second_pause,
            fixture.interpolator.get_interpolated_time()
        );
    }

    #[test]
    fn set_bounds_stopped() {
        let mut fixture = Fixture::new();
        let first_time = TimeDelta::from_secs(4);
        let second_time = TimeDelta::from_secs(16);
        let arbitrary_max_time = TimeDelta::from_secs(100);

        let now = fixture.clock.now_ticks();
        fixture
            .interpolator
            .set_bounds(first_time, arbitrary_max_time, now);
        assert_eq!(first_time, fixture.interpolator.get_interpolated_time());

        let now = fixture.clock.now_ticks();
        fixture
            .interpolator
            .set_bounds(second_time, arbitrary_max_time, now);
        assert_eq!(second_time, fixture.interpolator.get_interpolated_time());
    }

    #[test]
    fn set_bounds_started() {
        // We'll play for 4 seconds, then set the time to 12, then play for 4 more
        // seconds.
        let mut fixture = Fixture::new();
        let zero = TimeDelta::ZERO;
        let play_duration = TimeDelta::from_secs(4);
        let updated_time = TimeDelta::from_secs(12);
        let arbitrary_max_time = TimeDelta::from_secs(100);
        let expected = updated_time + play_duration;

        assert_eq!(zero, fixture.interpolator.start_interpolating());
        fixture.advance_system_time(play_duration);
        let now = fixture.clock.now_ticks();
        fixture
            .interpolator
            .set_bounds(updated_time, arbitrary_max_time, now);
        fixture.advance_system_time(play_duration);
        assert_eq!(expected, fixture.interpolator.get_interpolated_time());
    }

    #[test]
    fn set_upper_bound() {
        let mut fixture = Fixture::new();
        let zero = TimeDelta::ZERO;
        let time_interval = TimeDelta::from_secs(4);
        let max_time = TimeDelta::from_secs(6);
        assert_eq!(zero, fixture.interpolator.start_interpolating());
        fixture.interpolator.set_upper_bound(max_time);
        fixture.advance_system_time(time_interval);
        assert_eq!(time_interval, fixture.interpolator.get_interpolated_time());
        fixture.advance_system_time(time_interval);
        assert_eq!(max_time, fixture.interpolator.get_interpolated_time());
        fixture.advance_system_time(time_interval);
        assert_eq!(max_time, fixture.interpolator.get_interpolated_time());
    }

    #[test]
    fn set_upper_bound_multiple_times() {
        let mut fixture = Fixture::new();
        let zero = TimeDelta::ZERO;
        let time_interval = TimeDelta::from_secs(4);
        let max_time0 = TimeDelta::from_secs(120);
        let max_time1 = TimeDelta::from_secs(6);
        let max_time2 = TimeDelta::from_secs(12);
        assert_eq!(zero, fixture.interpolator.start_interpolating());
        fixture.interpolator.set_upper_bound(max_time0);
        fixture.advance_system_time(time_interval);
        assert_eq!(time_interval, fixture.interpolator.get_interpolated_time());
        fixture.interpolator.set_upper_bound(max_time1);
        fixture.advance_system_time(time_interval);
        assert_eq!(max_time1, fixture.interpolator.get_interpolated_time());
        fixture.advance_system_time(time_interval);
        assert_eq!(max_time1, fixture.interpolator.get_interpolated_time());
        fixture.interpolator.set_upper_bound(max_time2);
        assert_eq!(max_time1, fixture.interpolator.get_interpolated_time());
        fixture.advance_system_time(time_interval);
        assert_eq!(
            max_time1 + time_interval,
            fixture.interpolator.get_interpolated_time()
        );
        fixture.advance_system_time(time_interval);
        assert_eq!(max_time2, fixture.interpolator.get_interpolated_time());
    }
}
