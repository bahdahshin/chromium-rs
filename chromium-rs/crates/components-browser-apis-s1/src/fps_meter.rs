// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/vr/util/fps_meter.h` and `fps_meter.cc`.
//!
//! Computes the frames per second from the times at which frames were
//! submitted, over a sliding window of the last frame intervals.

use chromium_base::time::TimeTicks;
use google_apis_gaia_s2::sample_queue::SampleQueue;

/// Window size used by `FPSMeter()` in C++.
const DEFAULT_NUM_FRAME_TIMES: usize = 10;

/// `device::FPSMeter`.
#[derive(Debug)]
pub struct FpsMeter {
    frame_times: SampleQueue,
    last_time_stamp: TimeTicks,
}

impl Default for FpsMeter {
    /// `FPSMeter()`: a window of 10 frame times.
    fn default() -> Self {
        Self::with_window_size(DEFAULT_NUM_FRAME_TIMES)
    }
}

impl FpsMeter {
    /// `FPSMeter(size_t window_size)`.
    pub fn with_window_size(window_size: usize) -> Self {
        Self {
            frame_times: SampleQueue::new(window_size),
            last_time_stamp: TimeTicks::default(),
        }
    }

    /// `FPSMeter::AddFrame`. The first frame only sets the reference time.
    pub fn add_frame(&mut self, time_stamp: TimeTicks) {
        if self.last_time_stamp.is_null() {
            self.last_time_stamp = time_stamp;
            return;
        }
        let delta: i64 = (time_stamp - self.last_time_stamp).in_micros();
        self.last_time_stamp = time_stamp;
        self.frame_times.add_sample(delta);
    }

    /// `FPSMeter::CanComputeFPS`.
    pub fn can_compute_fps(&self) -> bool {
        self.frame_times.get_count() > 0
    }

    /// `FPSMeter::GetFPS`. Takes the average time delta. Gives 0 when there
    /// is no sample yet.
    pub fn get_fps(&self) -> f64 {
        if !self.can_compute_fps() {
            return 0.0;
        }
        (self.frame_times.get_count() as f64 * 1.0e6) / self.frame_times.get_sum() as f64
    }

    /// `FPSMeter::GetNumFrameTimes`: the sliding window size, for tests.
    pub fn get_num_frame_times(&self) -> usize {
        self.frame_times.get_window_size()
    }
}

/// Returns the `TimeTicks` that are `us` microseconds after the origin, as
/// `MicrosecondsToTicks` in the C++ test does.
#[cfg(test)]
fn microseconds_to_ticks(us: i64) -> TimeTicks {
    TimeTicks::from_origin(chromium_base::time::TimeDelta::from_micros(us))
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;

    use super::*;

    const TOLERANCE: f64 = 0.01;

    #[test]
    fn get_fps_with_too_few_frames() {
        let mut meter = FpsMeter::default();
        assert!(!meter.can_compute_fps());
        assert_eq!(0.0, meter.get_fps());

        meter.add_frame(microseconds_to_ticks(16000));
        assert!(!meter.can_compute_fps());
        assert_eq!(0.0, meter.get_fps());

        meter.add_frame(microseconds_to_ticks(32000));
        assert!(meter.can_compute_fps());
        assert!(0.0 < meter.get_fps());
    }

    #[test]
    fn accurate_fps_with_many_frames() {
        let mut meter = FpsMeter::default();
        assert!(!meter.can_compute_fps());
        assert_eq!(0.0, meter.get_fps());

        let mut now = microseconds_to_ticks(1);
        let frame_time = TimeDelta::from_micros(16666);

        meter.add_frame(now);
        assert!(!meter.can_compute_fps());
        assert_eq!(0.0, meter.get_fps());

        for _ in 0..2 * meter.get_num_frame_times() {
            now = now + frame_time;
            meter.add_frame(now);
            assert!(meter.can_compute_fps());
            assert!((60.0 - meter.get_fps()).abs() < TOLERANCE);
        }
    }

    #[test]
    fn accurate_fps_with_higher_framerate() {
        let mut meter = FpsMeter::default();
        assert!(!meter.can_compute_fps());
        assert_eq!(0.0, meter.get_fps());

        let mut now = microseconds_to_ticks(1);
        let frame_time = TimeDelta::from_secs_f64(1.0 / 90.0);

        meter.add_frame(now);
        assert!(!meter.can_compute_fps());
        assert_eq!(0.0, meter.get_fps());

        for _ in 0..5 {
            now = now + frame_time;
            meter.add_frame(now);
            assert!(meter.can_compute_fps());
            let expected = 1.0 / frame_time.in_secs_f64();
            assert!((expected - meter.get_fps()).abs() < TOLERANCE);
        }
    }
}
