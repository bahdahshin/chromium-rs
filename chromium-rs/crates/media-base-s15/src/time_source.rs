// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/time_source.h`: the interface of a clock that tells
//! the media time. Only the interface is ported here, as no other crate has
//! the class.

use chromium_base::time::{TimeDelta, TimeTicks};

/// `TimeSource`: a clock for the media time, which may be driven by audio
/// or by the system clock.
pub trait TimeSource {
    /// Starts the clock.
    fn start_ticking(&mut self);

    /// Stops the clock.
    fn stop_ticking(&mut self);

    /// Sets the rate at which the media time advances.
    fn set_playback_rate(&mut self, playback_rate: f64);

    /// Sets the current media time.
    fn set_media_time(&mut self, time: TimeDelta);

    /// Returns the current media time.
    fn current_media_time(&mut self) -> TimeDelta;

    /// Converts the media timestamps to the wall clock times at which they are
    /// due. Writes one time per timestamp into `wall_clock_times`, and returns
    /// `false` when the conversion is not possible.
    fn get_wall_clock_times(
        &mut self,
        media_timestamps: &[TimeDelta],
        wall_clock_times: &mut Vec<TimeTicks>,
    ) -> bool;
}
