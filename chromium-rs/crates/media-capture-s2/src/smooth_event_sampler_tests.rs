// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/content/smooth_event_sampler_unittest.cc`.

use chromium_base::time::{TimeDelta, TimeTicks};

use crate::smooth_event_sampler::SmoothEventSampler;

/// `base::Seconds(1) / n`.
fn one_second_over(n: i64) -> TimeDelta {
    TimeDelta::from_micros(1_000_000 / n)
}

fn add_event_and_consider_sampling(
    sampler: &mut SmoothEventSampler,
    event_time: TimeTicks,
) -> bool {
    sampler.consider_presentation_event(event_time);
    sampler.should_sample()
}

fn steady_state_sample_and_advance(
    vsync: TimeDelta,
    sampler: &mut SmoothEventSampler,
    t: &mut TimeTicks,
) {
    assert!(add_event_and_consider_sampling(sampler, *t));
    assert!(sampler.has_unrecorded_event());
    sampler.record_sample();
    assert!(!sampler.has_unrecorded_event());
    *t = *t + vsync;
}

fn steady_state_no_sample_and_advance(
    vsync: TimeDelta,
    sampler: &mut SmoothEventSampler,
    t: &mut TimeTicks,
) {
    assert!(!add_event_and_consider_sampling(sampler, *t));
    assert!(sampler.has_unrecorded_event());
    *t = *t + vsync;
}

fn initial_test_time_ticks() -> TimeTicks {
    TimeTicks::default() + TimeDelta::from_secs(1)
}

/// 60Hz sampled at 30Hz should produce 30Hz. This test also covers the
/// before, after and edge-case scenarios in more detail than the others.
#[test]
fn sample_60_hertz_at_30_hertz() {
    let capture_period = one_second_over(30);
    let vsync = one_second_over(60);
    let mut sampler = SmoothEventSampler::new(capture_period);
    let mut t = initial_test_time_ticks();

    // Steady state: every other vsync is captured, indefinitely.
    for _ in 0..100 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
    }

    // Backpressure in the pipeline: events are added but not sampled.
    for _ in 0..20 {
        assert!(add_event_and_consider_sampling(&mut sampler, t));
        assert!(sampler.has_unrecorded_event());
        t = t + vsync;
    }

    // Sampling can resume. The steady state is back, at a different phase.
    for _ in 0..100 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
    }
}

/// 50Hz sampled at 30Hz should produce a sequence where some frames are
/// skipped.
#[test]
fn sample_50_hertz_at_30_hertz() {
    let capture_period = one_second_over(30);
    let vsync = one_second_over(50);
    let mut sampler = SmoothEventSampler::new(capture_period);
    let mut t = initial_test_time_ticks();

    // Steady state: the 1st, 2nd and 4th frames of every five are captured.
    for _ in 0..100 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
    }

    // Backpressure in the pipeline: events are added but not sampled.
    for _ in 0..20 {
        assert!(add_event_and_consider_sampling(&mut sampler, t));
        t = t + vsync;
    }

    // Sampling can resume. The steady state is back.
    for _ in 0..100 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
    }
}

/// 75Hz sampled at 30Hz should produce a sequence where some frames are
/// skipped.
#[test]
fn sample_75_hertz_at_30_hertz() {
    let capture_period = one_second_over(30);
    let vsync = one_second_over(75);
    let mut sampler = SmoothEventSampler::new(capture_period);
    let mut t = initial_test_time_ticks();

    // Steady state: the 1st and 3rd frames of every five are captured.
    steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
    steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
    for _ in 0..100 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
    }

    // Backpressure in the pipeline: events are added but not sampled.
    for _ in 0..20 {
        assert!(add_event_and_consider_sampling(&mut sampler, t));
        t = t + vsync;
    }

    // The next frame is captured, and not the one after it. Then the steady
    // state is back.
    steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
    steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
    for _ in 0..100 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
    }
}

/// 30Hz sampled at 30Hz should produce 30Hz.
#[test]
fn sample_30_hertz_at_30_hertz() {
    let capture_period = one_second_over(30);
    let vsync = one_second_over(30);
    let mut sampler = SmoothEventSampler::new(capture_period);
    let mut t = initial_test_time_ticks();

    // Steady state: every vsync is captured, indefinitely.
    for _ in 0..200 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
    }

    // Backpressure in the pipeline: events are added but not sampled.
    for _ in 0..10 {
        assert!(add_event_and_consider_sampling(&mut sampler, t));
        t = t + vsync;
    }

    // Sampling can resume. The steady state is back.
    for _ in 0..100 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
    }
}

/// 24Hz sampled at 30Hz should produce 24Hz.
#[test]
fn sample_24_hertz_at_30_hertz() {
    let capture_period = one_second_over(30);
    let vsync = one_second_over(24);
    let mut sampler = SmoothEventSampler::new(capture_period);
    let mut t = initial_test_time_ticks();

    // Steady state: every vsync is captured, indefinitely.
    for _ in 0..200 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
    }

    // Backpressure in the pipeline: events are added but not sampled.
    for _ in 0..10 {
        assert!(add_event_and_consider_sampling(&mut sampler, t));
        t = t + vsync;
    }

    // Sampling can resume. The steady state is back.
    for _ in 0..100 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
    }
}

/// Changing the minimum capture period while in use gives the desired
/// cadence.
#[test]
fn sample_60_hertz_with_varied_capture_periods() {
    let vsync = one_second_over(60);
    let one_to_one_period = vsync;
    let two_to_one_period = vsync.mul(2);
    let two_and_three_to_one_period = one_second_over(24);
    let mut sampler = SmoothEventSampler::new(one_to_one_period);
    let mut t = initial_test_time_ticks();

    // At 60 Hz, every vsync is captured.
    for _ in 0..100 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
    }

    // At 30 Hz, every other vsync is captured.
    sampler.set_min_capture_period(two_to_one_period);
    for _ in 0..100 {
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
    }

    // Back to 60 Hz, every vsync is captured again.
    sampler.set_min_capture_period(one_to_one_period);
    for _ in 0..100 {
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
    }

    // At 24 Hz, the cadence is 2-3-2-3.
    sampler.set_min_capture_period(two_and_three_to_one_period);
    for _ in 0..100 {
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_no_sample_and_advance(vsync, &mut sampler, &mut t);
        steady_state_sample_and_advance(vsync, &mut sampler, &mut t);
    }
}

/// One captured data point: whether the sampler should capture the event,
/// and the time since the previous event in milliseconds.
#[derive(Debug, Clone, Copy)]
struct DataPoint {
    should_capture: bool,
    increment_ms: f64,
}

/// Replays the data points, and checks each sampler decision.
fn replay_checking_sampler_decisions(data_points: &[DataPoint], sampler: &mut SmoothEventSampler) {
    let mut t = initial_test_time_ticks();
    for (i, point) in data_points.iter().enumerate() {
        // The C++ converts the increment with `static_cast<int64_t>`.
        t = t + TimeDelta::from_micros((point.increment_ms * 1000.0) as i64);
        assert_eq!(
            point.should_capture,
            add_event_and_consider_sampling(sampler, t),
            "at data_points[{i}]"
        );
        if point.should_capture {
            sampler.record_sample();
        }
    }
}

#[test]
fn drawing_at_24_fps_with_60_hz_vsync_sampled_at_30_hertz() {
    // Timing data captured while a 24 FPS video started from a still screen,
    // then settled into a steady state.
    let mut sampler = SmoothEventSampler::new(one_second_over(30));
    replay_checking_sampler_decisions(DATA_24_FPS, &mut sampler);
}

#[test]
fn drawing_at_30_fps_with_60_hz_vsync_sampled_at_30_hertz() {
    // Timing data captured while a 30 FPS video started from a still screen,
    // then settled. The drawing rate was volatile but averaged 30 FPS.
    let mut sampler = SmoothEventSampler::new(one_second_over(30));
    replay_checking_sampler_decisions(DATA_30_FPS, &mut sampler);
}

#[test]
fn drawing_at_60_fps_with_60_hz_vsync_sampled_at_30_hertz() {
    // Timing data of the WebGL Aquarium demo, which ran between 55 and 60 FPS
    // in the steady state.
    let mut sampler = SmoothEventSampler::new(one_second_over(30));
    replay_checking_sampler_decisions(DATA_60_FPS, &mut sampler);
}

const DATA_24_FPS: &[DataPoint] = &[
    DataPoint {
        should_capture: true,
        increment_ms: 1437.93,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 150.484,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 217.362,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 66.88,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 117.041,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 66.881,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.337,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.183,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.722,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 83.601,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
];

const DATA_30_FPS: &[DataPoint] = &[
    DataPoint {
        should_capture: true,
        increment_ms: 2407.69,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.733,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 217.362,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 66.881,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.538,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.526,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.447,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.445,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 66.881,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 66.88,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.001,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 66.88,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 66.881,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 66.88,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
];

const DATA_60_FPS: &[DataPoint] = &[
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 4163.29,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.193,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 117.041,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 83.601,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.001,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.721,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.161,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.44,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 0.0,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 33.441,
    },
    DataPoint {
        should_capture: false,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 16.72,
    },
    DataPoint {
        should_capture: true,
        increment_ms: 50.16,
    },
];
