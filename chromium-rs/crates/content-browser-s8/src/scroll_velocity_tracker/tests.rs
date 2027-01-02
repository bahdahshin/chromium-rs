// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;

use super::*;

struct Fixture {
    tracker: ScrollVelocityTracker,
}

impl Fixture {
    fn new() -> Self {
        Self {
            tracker: ScrollVelocityTracker::new(window_delta()),
        }
    }

    fn record_sample(&mut self, t: TimeDelta, scroll_delta: Vector2dF) {
        self.tracker.add_sample(test_start_time() + t, scroll_delta);
    }

    fn current_velocity(&self) -> Vector2dF {
        self.tracker.current_velocity()
    }

    fn reset_samples(&mut self) {
        self.tracker.reset();
    }
}

fn test_start_time() -> TimeTicks {
    TimeTicks::from_origin(TimeDelta::from_secs(1))
}

fn window_delta() -> TimeDelta {
    TimeDelta::from_millis(10)
}

#[test]
fn velocity_is_zero_when_no_samples() {
    let fixture = Fixture::new();
    assert!(fixture.current_velocity().is_zero());
}

#[test]
fn velocity_for_single_sample() {
    // When there is only one sample, velocity is computed based on the time
    // window.
    let mut fixture = Fixture::new();
    fixture.record_sample(TimeDelta::from_millis(0), Vector2dF::new(10.0, 20.0));
    assert_eq!(fixture.current_velocity(), Vector2dF::new(1.0, 2.0));
}

#[test]
fn old_samples_discarded() {
    let mut fixture = Fixture::new();
    fixture.record_sample(TimeDelta::from_millis(0), Vector2dF::new(0.0, 10.0));
    fixture.record_sample(TimeDelta::from_millis(5), Vector2dF::new(10.0, 30.0));
    assert_eq!(fixture.current_velocity(), Vector2dF::new(2.0, 8.0));

    // Samples within window size (10ms) from the latest sample are not
    // discarded.
    fixture.record_sample(TimeDelta::from_millis(6), Vector2dF::new(8.0, 20.0));
    assert_eq!(fixture.current_velocity(), Vector2dF::new(3.0, 10.0));

    // Samples older than window size (10ms) from the latest sample are
    // discarded.
    fixture.record_sample(TimeDelta::from_millis(11), Vector2dF::new(-6.0, 40.0));
    assert_eq!(fixture.current_velocity(), Vector2dF::new(2.0, 15.0));

    // Samples exactly window size (10ms) old are not discarded.
    fixture.record_sample(TimeDelta::from_millis(16), Vector2dF::new(8.0, -15.0));
    assert_eq!(fixture.current_velocity(), Vector2dF::new(1.0, 4.5));
}

#[test]
fn samples_with_same_timestamp_are_coalesced() {
    let mut fixture = Fixture::new();
    fixture.record_sample(TimeDelta::from_millis(2), Vector2dF::new(10.0, 0.0));
    fixture.record_sample(TimeDelta::from_millis(2), Vector2dF::new(20.0, 0.0));
    assert_eq!(fixture.current_velocity(), Vector2dF::new(3.0, 0.0));
    assert_eq!(fixture.tracker.num_samples(), 1);

    fixture.record_sample(TimeDelta::from_millis(4), Vector2dF::new(20.0, 0.0));
    assert_eq!(fixture.current_velocity(), Vector2dF::new(25.0, 0.0));
}

#[test]
fn reset_discards_samples() {
    let mut fixture = Fixture::new();
    fixture.record_sample(TimeDelta::from_millis(0), Vector2dF::new(10.0, 20.0));
    fixture.reset_samples();
    assert_eq!(fixture.tracker.num_samples(), 0);
    assert!(fixture.current_velocity().is_zero());
}

/// With an infinite window, a single sample gives zero velocity: the delta is
/// divided by an infinite duration, as `InMillisecondsF()` of `Max()` is
/// infinite in C++.
#[test]
fn infinite_window_single_sample_has_zero_velocity() {
    let mut tracker = ScrollVelocityTracker::new(TimeDelta::MAX);
    tracker.add_sample(test_start_time(), Vector2dF::new(10.0, 20.0));
    assert!(tracker.current_velocity().is_zero());
}
