// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/frame_rate_estimator.{h,cc}`.
//!
//! Estimates the frame rate from the durations of recent frames. An estimate
//! is given only when the durations agree on one whole frame rate.

use std::collections::VecDeque;

use chromium_base::time::TimeDelta;

/// Most samples that are kept.
const MAX_SAMPLES: usize = 15;
/// Fewest samples that give an estimate at first.
const MIN_SAMPLES: usize = 3;
/// Width of a frame-rate bucket, in frames per second.
const BUCKET_SIZE: f64 = 1.0;

/// Minimum and maximum of the last `max_size` samples, as `base::MovingMinMax`
/// of `base/moving_window.h`, which no crate has. `count` is the number of
/// samples kept since the last reset, stopped at `max_size`. The C++ `Count()`
/// keeps growing, but the estimator compares it only with sample counts of at
/// most `max_size`, so both give the same answers.
#[derive(Debug, Clone)]
struct MovingMinMax {
    max_size: usize,
    samples: VecDeque<TimeDelta>,
}

impl MovingMinMax {
    fn new(max_size: usize) -> Self {
        Self {
            max_size,
            samples: VecDeque::with_capacity(max_size),
        }
    }

    fn add_sample(&mut self, sample: TimeDelta) {
        if self.samples.len() == self.max_size {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    fn count(&self) -> usize {
        self.samples.len()
    }

    fn min(&self) -> TimeDelta {
        self.samples
            .iter()
            .copied()
            .min()
            .unwrap_or(TimeDelta::ZERO)
    }

    fn max(&self) -> TimeDelta {
        self.samples
            .iter()
            .copied()
            .max()
            .unwrap_or(TimeDelta::ZERO)
    }

    fn reset(&mut self) {
        self.samples.clear();
    }
}

/// The frame-rate bucket of a frame duration.
fn to_bucket(duration: TimeDelta) -> i32 {
    // The C++ casts a double to int, which truncates toward zero.
    let fps = (1.0 / duration.in_secs_f64() + BUCKET_SIZE / 2.0) / BUCKET_SIZE;
    (fps as i32).wrapping_mul(BUCKET_SIZE as i32)
}

/// Estimates the frame rate. See the module documentation.
#[derive(Debug, Clone)]
pub struct FrameRateEstimator {
    min_max_duration: MovingMinMax,
    required_samples: usize,
    most_recent_bucket: Option<i32>,
}

impl Default for FrameRateEstimator {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameRateEstimator {
    /// Creates an estimator with no samples.
    pub fn new() -> Self {
        Self {
            min_max_duration: MovingMinMax::new(MAX_SAMPLES),
            required_samples: MIN_SAMPLES,
            most_recent_bucket: None,
        }
    }

    /// Adds the duration of one frame.
    pub fn add_sample(&mut self, frame_duration: TimeDelta) {
        self.min_max_duration.add_sample(frame_duration);
        if self.min_max_duration.count() < self.required_samples {
            return;
        }
        let bucketed_fps_min = to_bucket(self.min_max_duration.min());
        let bucketed_fps_max = to_bucket(self.min_max_duration.max());
        if bucketed_fps_min != bucketed_fps_max {
            self.most_recent_bucket = None;
            self.required_samples = MAX_SAMPLES;
            return;
        }
        self.most_recent_bucket = Some(bucketed_fps_min);
    }

    /// Returns the frame rate, in frames per second, if the samples agree on one.
    pub fn compute_fps(&self) -> Option<i32> {
        self.most_recent_bucket
    }

    /// Forgets every sample.
    pub fn reset(&mut self) {
        self.min_max_duration.reset();
        self.most_recent_bucket = None;
        self.required_samples = MIN_SAMPLES;
    }

    /// Returns the number of samples needed for an estimate.
    pub fn get_required_samples_for_testing(&self) -> usize {
        self.required_samples
    }

    /// Returns the fewest samples that give an estimate.
    pub fn get_min_samples_for_testing(&self) -> usize {
        MIN_SAMPLES
    }

    /// Returns the most samples that are kept.
    pub fn get_max_samples_for_testing(&self) -> usize {
        MAX_SAMPLES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The (low, high) frame rates of `INSTANTIATE_TEST_SUITE_P`.
    const FPS_PAIRS: [(i32, i32); 15] = [
        (24, 30),
        (24, 60),
        (24, 90),
        (24, 120),
        (24, 240),
        (30, 60),
        (30, 90),
        (30, 120),
        (30, 240),
        (60, 90),
        (60, 120),
        (60, 240),
        (90, 120),
        (90, 240),
        (120, 240),
    ];

    struct Fixture {
        low_fps: i32,
        high_fps: i32,
        estimator: FrameRateEstimator,
    }

    impl Fixture {
        fn new(low_fps: i32, high_fps: i32) -> Self {
            Self {
                low_fps,
                high_fps,
                estimator: FrameRateEstimator::new(),
            }
        }

        fn provide_samples(&mut self, duration: TimeDelta, count: usize) {
            for _ in 0..count {
                self.estimator.add_sample(duration);
            }
        }

        fn provide_sample(&mut self, duration: TimeDelta) {
            self.estimator.add_sample(duration);
        }

        fn duration(fps: i32) -> TimeDelta {
            TimeDelta::from_secs_f64(1.0 / f64::from(fps))
        }
    }

    /// Runs `test` for every pair of frame rates.
    fn for_each_pair(test: impl Fn(&mut Fixture)) {
        for (low, high) in FPS_PAIRS {
            let mut fixture = Fixture::new(low, high);
            test(&mut fixture);
        }
    }

    #[test]
    fn no_estimate_initially() {
        for_each_pair(|f| {
            assert_eq!(None, f.estimator.compute_fps());
        });
    }

    #[test]
    fn average_converges_then_reset() {
        for_each_pair(|f| {
            assert_eq!(
                f.estimator.get_required_samples_for_testing(),
                f.estimator.get_min_samples_for_testing()
            );
            let low = Fixture::duration(f.low_fps);
            let count = f.estimator.get_required_samples_for_testing() - 1;
            f.provide_samples(low, count);
            assert_eq!(None, f.estimator.compute_fps());
            f.provide_sample(low);
            assert_eq!(Some(f.low_fps), f.estimator.compute_fps());
            f.estimator.reset();
            assert_eq!(None, f.estimator.compute_fps());
            f.provide_samples(low, f.estimator.get_required_samples_for_testing() - 1);
            assert_eq!(None, f.estimator.compute_fps());
        });
    }

    #[test]
    fn duration_jitter_is_fine() {
        for_each_pair(|f| {
            let low = Fixture::duration(f.low_fps);
            let count = f.estimator.get_required_samples_for_testing();
            f.provide_samples(low, count);
            let step = Fixture::duration(f.low_fps) - Fixture::duration(f.low_fps + 1);
            let jitter = TimeDelta::from_micros(((step.in_micros() as f64) / 2.1) as i64);
            for _ in 0..f.estimator.get_required_samples_for_testing() {
                f.provide_sample(Fixture::duration(f.low_fps) + jitter);
                assert_eq!(Some(f.low_fps), f.estimator.compute_fps());
            }
            for _ in 0..f.estimator.get_required_samples_for_testing() {
                f.provide_sample(Fixture::duration(f.low_fps) - jitter);
                assert_eq!(Some(f.low_fps), f.estimator.compute_fps());
            }
        });
    }

    #[test]
    fn average_doesnt_skew() {
        for_each_pair(|f| {
            let low = Fixture::duration(f.low_fps);
            let high = Fixture::duration(f.high_fps);
            let count = f.estimator.get_required_samples_for_testing();
            f.provide_samples(low, count);
            assert_eq!(Some(f.low_fps), f.estimator.compute_fps());
            f.provide_sample(high);
            assert_eq!(None, f.estimator.compute_fps());
            assert_eq!(
                f.estimator.get_required_samples_for_testing(),
                f.estimator.get_max_samples_for_testing()
            );
            let count = f.estimator.get_required_samples_for_testing() - 2;
            f.provide_samples(high, count);
            assert_eq!(None, f.estimator.compute_fps());
            f.provide_sample(high);
            assert_eq!(Some(f.high_fps), f.estimator.compute_fps());
        });
    }

    #[test]
    fn reset_allows_fast_convergence() {
        for_each_pair(|f| {
            let count = f.estimator.get_min_samples_for_testing() - 1;
            f.provide_samples(Fixture::duration(f.low_fps), count);
            f.provide_samples(Fixture::duration(f.high_fps), 1);
            assert_eq!(
                f.estimator.get_required_samples_for_testing(),
                f.estimator.get_max_samples_for_testing()
            );
            f.estimator.reset();
            assert_eq!(
                f.estimator.get_required_samples_for_testing(),
                f.estimator.get_min_samples_for_testing()
            );
        });
    }
}
