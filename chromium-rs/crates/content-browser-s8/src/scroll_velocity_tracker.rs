// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/input/scroll_velocity_tracker.{h,cc}`.

use std::collections::VecDeque;

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;

/// `TimeDelta::InMillisecondsF()`: an infinite delta is an infinite number of
/// milliseconds, so `TimeDelta::MAX` gives `f64::INFINITY`.
fn in_millis_f(delta: TimeDelta) -> f64 {
    if delta == TimeDelta::MAX {
        f64::INFINITY
    } else if delta == TimeDelta::MIN {
        f64::NEG_INFINITY
    } else {
        delta.in_micros() as f64 / 1000.0
    }
}

/// Tracks scroll deltas over a time window, to estimate the scroll velocity.
pub struct ScrollVelocityTracker {
    samples: VecDeque<Sample>,
    window_delta: TimeDelta,
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    timestamp: TimeTicks,
    scroll_delta: Vector2dF,
}

impl ScrollVelocityTracker {
    /// Initializes a tracker that only retains samples recorded at most
    /// `window_delta` before the latest sample.
    pub fn new(window_delta: TimeDelta) -> Self {
        Self {
            samples: VecDeque::new(),
            window_delta,
        }
    }

    /// Returns the current velocity in scroll units per millisecond. The
    /// velocity is the sum of all scroll deltas divided by the duration between
    /// the oldest and latest sample in milliseconds.
    ///
    /// If there are no samples, the velocity is zero. If there is only one
    /// sample, the velocity is computed by dividing the scroll delta by the
    /// window delta.
    pub fn current_velocity(&self) -> Vector2dF {
        let Some(latest_sample) = self.samples.back() else {
            return Vector2dF::default();
        };

        // Find the smallest duration encompassing all samples. If there is
        // only one sample, use the window delta as an approximation.
        let mut duration_ms = in_millis_f(self.window_delta);
        if self.samples.len() > 1 {
            if let Some(oldest_sample) = self.samples.front() {
                duration_ms = in_millis_f(latest_sample.timestamp - oldest_sample.timestamp);
            }
        }
        let duration_ms = duration_ms as f32;
        assert!(duration_ms > 0.0);

        let mut total_delta = Vector2dF::default();
        for sample in &self.samples {
            total_delta += sample.scroll_delta;
        }
        total_delta.inv_scale(duration_ms);
        total_delta
    }

    /// Adds a scroll delta to the set of samples. All previously added samples
    /// older than the window duration from `timestamp` are discarded.
    pub fn add_sample(&mut self, timestamp: TimeTicks, scroll_delta: Vector2dF) {
        if self.window_delta != TimeDelta::MAX {
            // Remove samples older than the window.
            let window_delta = self.window_delta;
            self.samples
                .retain(|sample| (timestamp - sample.timestamp) <= window_delta);
        }

        if let Some(back) = self.samples.back_mut() {
            // Timestamps are assumed to be monotonically increasing. If there
            // are two samples for the same timestamp, they are coalesced here
            // to prevent edge cases while calculating velocity.
            assert!(back.timestamp <= timestamp);
            if back.timestamp == timestamp {
                back.scroll_delta += scroll_delta;
                return;
            }
        }
        self.samples.push_back(Sample {
            timestamp,
            scroll_delta,
        });
    }

    /// Discards all recorded samples and resets state.
    pub fn reset(&mut self) {
        self.samples.clear();
    }

    pub fn num_samples(&self) -> usize {
        self.samples.len()
    }
}

#[cfg(test)]
mod tests;
