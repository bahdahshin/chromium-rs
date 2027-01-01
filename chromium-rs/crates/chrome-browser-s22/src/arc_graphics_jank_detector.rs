// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/tracing/arc_graphics_jank_detector.{h,cc}`.
//!
//! The detector learns the refresh period of an ARC app from its frame samples,
//! then reports a jank when a sample comes too late.

use chromium_base::time::{Time, TimeDelta};
use std::time::{SystemTime, UNIX_EPOCH};

/// Number of samples to skip during the warm up.
pub const WARM_UP_SAMPLES: i32 = 10;

/// Number of samples to collect for the rate detection.
pub const SAMPLES_FOR_RATE_DETECTION: usize = 15;

/// A pause of this length or more resets the detector to the warm up, so that
/// an app that produces no samples while idle does not cause a jank.
pub const PAUSE_DETECTION_THRESHOLD: TimeDelta = TimeDelta::from_micros(250_000);

/// The jank threshold, in percent of the period. The C++
/// `kJankDetectionThresholdPercent`.
const JANK_DETECTION_THRESHOLD_PERCENT: i64 = 190;

/// `base::Time::Now()`: the current wall clock time.
fn now() -> Time {
    let since_unix_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(since_unix_epoch.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// The stages of the detector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Ignore any update.
    WarmUp,
    /// Detect the update rate.
    RateDetection,
    /// Looking for janks.
    Active,
}

/// Detects janks in a series of frame timestamps.
pub struct ArcGraphicsJankDetector {
    /// Called with the timestamp of each jank.
    callback: Box<dyn Fn(Time)>,
    stage: Stage,
    last_sample_time: Time,
    warm_up_sample_cnt: i32,
    intervals: Vec<TimeDelta>,
    /// The normal period.
    period: TimeDelta,
    /// Whether the period was set with `set_period_fixed`.
    period_fixed: bool,
}

impl ArcGraphicsJankDetector {
    /// `ArcGraphicsJankDetector(callback)`.
    pub fn new(callback: impl Fn(Time) + 'static) -> Self {
        let mut detector = Self {
            callback: Box::new(callback),
            stage: Stage::WarmUp,
            last_sample_time: Time::default(),
            warm_up_sample_cnt: WARM_UP_SAMPLES,
            intervals: Vec::new(),
            period: TimeDelta::default(),
            period_fixed: false,
        };
        detector.reset();
        detector
    }

    /// `IsEnoughSamplesToDetect(num_samples)`: whether there are enough samples
    /// to run the detector.
    pub fn is_enough_samples_to_detect(num_samples: usize) -> bool {
        num_samples >= WARM_UP_SAMPLES as usize + SAMPLES_FOR_RATE_DETECTION
    }

    /// `Reset()`: the stage becomes `WarmUp` with the initial number of warm up
    /// samples. A fixed period is discarded.
    pub fn reset(&mut self) {
        self.stage = Stage::WarmUp;
        self.last_sample_time = now();
        self.warm_up_sample_cnt = WARM_UP_SAMPLES;
        self.period_fixed = false;
    }

    /// `SetPeriodFixed(period)`: sets the expected refresh rate. The detector
    /// stays in the `Active` stage.
    pub fn set_period_fixed(&mut self, period: TimeDelta) {
        self.period = period;
        self.period_fixed = true;
        self.stage = Stage::Active;
    }

    /// `OnSample(timestamp)`: the next sample.
    ///
    /// # Panics
    ///
    /// Panics if the warm up counter is zero, or if the stage is not one of the
    /// three stages, as the C++ `CHECK`s do.
    pub fn on_sample(&mut self, timestamp: Time) {
        let delta = timestamp - self.last_sample_time;
        self.last_sample_time = timestamp;

        // Try to detect a pause and switch to the warm up stage.
        if delta >= PAUSE_DETECTION_THRESHOLD {
            if self.period_fixed {
                return;
            }
            self.warm_up_sample_cnt = WARM_UP_SAMPLES;
            self.stage = Stage::WarmUp;
            return;
        }

        if self.stage == Stage::WarmUp {
            assert!(self.warm_up_sample_cnt != 0, "CHECK(warm_up_sample_cnt_)");
            self.warm_up_sample_cnt -= 1;
            if self.warm_up_sample_cnt != 0 {
                return;
            }
            // Switch to rate detection.
            self.intervals.clear();
            self.stage = Stage::RateDetection;
            return;
        }

        if self.stage == Stage::RateDetection {
            self.intervals.push(delta);
            if self.intervals.len() < SAMPLES_FOR_RATE_DETECTION {
                return;
            }
            self.intervals.sort();
            self.period = self.intervals[self.intervals.len() / 3];
            self.stage = Stage::Active;
            return;
        }

        assert_eq!(
            Stage::Active,
            self.stage,
            "CHECK_EQ(Stage::kActive, stage_)"
        );
        // `period_ * kJankDetectionThresholdPercent / 100`, in microseconds.
        let threshold = TimeDelta::from_micros(
            self.period
                .in_micros()
                .saturating_mul(JANK_DETECTION_THRESHOLD_PERCENT)
                / 100,
        );
        if delta >= threshold {
            (self.callback)(timestamp - delta + self.period);
        }
    }

    /// `stage()`.
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// `period()`.
    pub fn period(&self) -> TimeDelta {
        self.period
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn counting_detector() -> (ArcGraphicsJankDetector, Rc<Cell<i32>>) {
        let jank_count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&jank_count);
        let detector = ArcGraphicsJankDetector::new(move |_timestamp| {
            counter.set(counter.get() + 1);
        });
        (detector, jank_count)
    }

    #[test]
    fn generic() {
        let (mut detector, jank_count) = counting_detector();
        let mut now = now();
        let interval_fast = PAUSE_DETECTION_THRESHOLD.in_micros() / 6;
        let interval_normal = PAUSE_DETECTION_THRESHOLD.in_micros() / 4;
        let interval_slow = PAUSE_DETECTION_THRESHOLD.in_micros() / 2;
        let add = |t: Time, micros: i64| t + TimeDelta::from_micros(micros);

        assert_eq!(0, jank_count.get());
        for _ in 0..WARM_UP_SAMPLES {
            assert_eq!(Stage::WarmUp, detector.stage());
            now = add(now, interval_normal);
            detector.on_sample(now);
        }
        assert_eq!(0, jank_count.get());

        for i in 0..SAMPLES_FOR_RATE_DETECTION {
            assert_eq!(Stage::RateDetection, detector.stage());
            if i < SAMPLES_FOR_RATE_DETECTION / 4 {
                now = add(now, interval_slow);
            } else if i < SAMPLES_FOR_RATE_DETECTION / 2 {
                now = add(now, interval_fast);
            } else {
                now = add(now, interval_normal);
            }
            detector.on_sample(now);
        }
        assert_eq!(Stage::Active, detector.stage());
        // The prevailing period is returned.
        assert_eq!(TimeDelta::from_micros(interval_normal), detector.period());
        assert_eq!(0, jank_count.get());

        now = add(now, interval_normal);
        detector.on_sample(now);
        assert_eq!(Stage::Active, detector.stage());
        assert_eq!(0, jank_count.get());

        now = add(now, interval_fast);
        detector.on_sample(now);
        assert_eq!(Stage::Active, detector.stage());
        assert_eq!(0, jank_count.get());

        // Simulate jank.
        now = add(now, interval_slow);
        detector.on_sample(now);
        assert_eq!(Stage::Active, detector.stage());
        assert_eq!(1, jank_count.get());

        now = add(now, interval_normal);
        detector.on_sample(now);
        assert_eq!(Stage::Active, detector.stage());
        assert_eq!(1, jank_count.get());

        // Simulate a pause. The detector switches to the warm up stage, and no
        // jank is reported.
        now = now + PAUSE_DETECTION_THRESHOLD;
        detector.on_sample(now);
        assert_eq!(Stage::WarmUp, detector.stage());
        assert_eq!(1, jank_count.get());
    }

    #[test]
    fn fixed_rate() {
        let (mut detector, jank_count) = counting_detector();
        let mut now = now();
        let period = TimeDelta::from_micros(PAUSE_DETECTION_THRESHOLD.in_micros() / 4);
        assert_eq!(Stage::WarmUp, detector.stage());

        // A detector with a fixed period is always in the active state.
        detector.set_period_fixed(period);
        assert_eq!(Stage::Active, detector.stage());
        assert_eq!(0, jank_count.get());

        detector.on_sample(now);
        now = now + period;
        detector.on_sample(now);
        assert_eq!(Stage::Active, detector.stage());
        assert_eq!(0, jank_count.get());

        // Simulate jank.
        now = now + TimeDelta::from_micros(period.in_micros() * 2);
        detector.on_sample(now);
        assert_eq!(Stage::Active, detector.stage());
        assert_eq!(1, jank_count.get());

        // Long intervals do not cause a jank, and the detector stays active.
        now = now + PAUSE_DETECTION_THRESHOLD;
        detector.on_sample(now);
        assert_eq!(Stage::Active, detector.stage());
        assert_eq!(1, jank_count.get());
    }

    #[test]
    fn reset_discards_fixed_period() {
        let (mut detector, _jank_count) = counting_detector();
        detector.set_period_fixed(TimeDelta::from_micros(1000));
        detector.reset();
        assert_eq!(Stage::WarmUp, detector.stage());
        assert!(!detector.period_fixed);
    }

    #[test]
    fn check_enough_samples() {
        let mut detector = ArcGraphicsJankDetector::new(|_timestamp| {});
        let mut now = now();
        let interval_normal = TimeDelta::from_micros(PAUSE_DETECTION_THRESHOLD.in_micros() / 4);
        let mut samples = Vec::new();
        for _ in 0..WARM_UP_SAMPLES {
            samples.push(now);
            now = now + interval_normal;
        }
        assert!(!ArcGraphicsJankDetector::is_enough_samples_to_detect(
            samples.len()
        ));
        for _ in 0..SAMPLES_FOR_RATE_DETECTION {
            samples.push(now);
            now = now + interval_normal;
        }
        assert!(ArcGraphicsJankDetector::is_enough_samples_to_detect(
            samples.len()
        ));
        for sample in samples {
            detector.on_sample(sample);
        }
        assert_eq!(Stage::Active, detector.stage());
    }
}
