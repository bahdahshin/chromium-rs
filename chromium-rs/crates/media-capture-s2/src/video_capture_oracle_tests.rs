// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/content/video_capture_oracle_unittest.cc`.

use chromium_base::time::{TimeDelta, TimeTicks};
use media_capture_s1::video_capture_feedback::VideoCaptureFeedback;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use super::{Event, VideoCaptureOracle};

fn initial_test_time_ticks() -> TimeTicks {
    TimeTicks::default() + TimeDelta::from_secs(1)
}

/// `base::Seconds(1) / 30`.
fn k30_hz_period() -> TimeDelta {
    TimeDelta::from_micros(1_000_000 / 30)
}

fn k1080p_size() -> Size {
    Size::new(1920, 1080)
}

fn k720p_size() -> Size {
    Size::new(1280, 720)
}

fn k360p_size() -> Size {
    Size::new(640, 360)
}

fn k_smallest_non_empty_size() -> Size {
    Size::new(2, 2)
}

fn empty_rect() -> Rect {
    Rect::from_xywh(0, 0, 0, 0)
}

/// `media::VideoCaptureFeedback(resource_utilization)`: the other fields take
/// their defaults.
fn feedback(resource_utilization: f64) -> VideoCaptureFeedback {
    VideoCaptureFeedback::new(resource_utilization, f32::INFINITY, i32::MAX)
}

/// `base::Hertz(n)` for an integer `n`, which divides in whole microseconds.
fn hertz(n: i64) -> TimeDelta {
    TimeDelta::from_micros(1_000_000 / n)
}

/// Captures one frame of `oracle` as the tests do: proposes it, records it,
/// and completes it successfully. Returns the frame number.
fn capture_frame(oracle: &mut VideoCaptureOracle, utilization: f32) -> i32 {
    let frame_number = oracle.next_frame_number();
    oracle.record_capture(utilization);
    assert!(oracle.complete_capture(frame_number, true).is_some());
    frame_number
}

// Tests that VideoCaptureOracle filters out events whose timestamps are
// decreasing.
#[test]
fn enforces_event_time_monotonicity() {
    let damage_rect = Rect::from_size(k720p_size());
    let event_increment = k30_hz_period().mul(2);
    let mut oracle = VideoCaptureOracle::new(false);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k720p_size(), k720p_size(), false);

    let mut t = initial_test_time_ticks();
    for _ in 0..10 {
        t = t + event_increment;
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &damage_rect, t));
    }

    let furthest_event_time = t;
    for _ in 0..10 {
        t = t - event_increment;
        assert!(!oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &damage_rect, t));
    }

    t = furthest_event_time;
    for _ in 0..10 {
        t = t + event_increment;
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &damage_rect, t));
    }
}

// Tests that VideoCaptureOracle enforces that successfully captured frames are
// delivered in order.
#[test]
fn enforces_frames_delivered_in_order() {
    let damage_rect = Rect::from_size(k720p_size());
    let event_increment = k30_hz_period().mul(2);
    let mut oracle = VideoCaptureOracle::new(false);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k720p_size(), k720p_size(), false);

    // Frames are delivered one at a time, with no captures in between.
    let mut t = initial_test_time_ticks();
    let mut last_frame_number = 0;
    for _ in 0..10 {
        t = t + event_increment;
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &damage_rect, t));
        last_frame_number = oracle.next_frame_number();
        oracle.record_capture(0.0);
        assert!(oracle.complete_capture(last_frame_number, true).is_some());
    }

    // Several frames are in flight at each delivery point.
    for i in 0..50 {
        let num_in_flight = 1 + i % 3;
        for _ in 0..num_in_flight {
            t = t + event_increment;
            assert!(oracle.observe_event_and_decide_capture(
                Event::CompositorUpdate,
                &damage_rect,
                t
            ));
            last_frame_number = oracle.next_frame_number();
            oracle.record_capture(0.0);
        }
        for j in (0..num_in_flight).rev() {
            assert!(oracle
                .complete_capture(last_frame_number - j, true)
                .is_some());
        }
    }

    // Out-of-order successful deliveries are rejected.
    for i in 0..50 {
        let num_in_flight = 1 + i % 3;
        for _ in 0..num_in_flight {
            t = t + event_increment;
            assert!(oracle.observe_event_and_decide_capture(
                Event::CompositorUpdate,
                &damage_rect,
                t
            ));
            last_frame_number = oracle.next_frame_number();
            oracle.record_capture(0.0);
        }
        assert!(oracle.complete_capture(last_frame_number, true).is_some());
        for j in 1..num_in_flight {
            assert!(oracle
                .complete_capture(last_frame_number - j, true)
                .is_none());
        }
    }

    // Successful deliveries are accepted after an unsuccessful out-of-order
    // delivery attempt.
    for i in 0..50 {
        let num_in_flight = 1 + i % 3;
        for _ in 0..num_in_flight {
            t = t + event_increment;
            assert!(oracle.observe_event_and_decide_capture(
                Event::CompositorUpdate,
                &damage_rect,
                t
            ));
            last_frame_number = oracle.next_frame_number();
            oracle.record_capture(0.0);
        }
        // The last frame is reported as an unsuccessful capture.
        assert!(oracle.complete_capture(last_frame_number, false).is_none());
        for j in 1..(num_in_flight - 1) {
            assert!(oracle
                .complete_capture(last_frame_number - j, true)
                .is_some());
        }
    }
}

// Tests that VideoCaptureOracle transitions between its two samplers without
// severe jank or pauses.
#[test]
fn transitions_smoothly_between_samplers() {
    let animation_damage_rect = Rect::from_size(k720p_size());
    let event_increment = k30_hz_period().mul(2);
    let mut oracle = VideoCaptureOracle::new(false);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k720p_size(), k720p_size(), false);

    let mut t = initial_test_time_ticks();
    let mut last_frame_timestamp = TimeTicks::default();
    for i in 0..1000 {
        t = t + event_increment;
        // For every 100 events, 50 lock in the AnimatedContentSampler, and
        // the next 50 lock it out again.
        let provide_animated_content_event = (i % 100) >= 25 && (i % 100) < 75;
        // Only the few events around the lock-out may be dropped.
        let require_oracle_says_sample = (i % 100) < 75 || (i % 100) >= 78;
        let damage_rect = if provide_animated_content_event {
            animation_damage_rect
        } else {
            empty_rect()
        };
        let oracle_says_sample =
            oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &damage_rect, t);
        if require_oracle_says_sample {
            assert!(oracle_says_sample);
        }
        if !oracle_says_sample {
            assert_eq!(TimeDelta::ZERO, oracle.estimated_frame_duration());
            continue;
        }
        assert!(TimeDelta::ZERO < oracle.estimated_frame_duration());

        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.0);
        let frame_timestamp = oracle
            .complete_capture(frame_number, true)
            .expect("the capture completes successfully");
        assert!(!frame_timestamp.is_null());

        if !last_frame_timestamp.is_null() {
            let delta = frame_timestamp - last_frame_timestamp;
            assert!(event_increment.in_micros() <= delta.in_micros());
            // Just after the lock-out, a few frames are dropped, so a gap is
            // allowed there. Otherwise the gap is at most twice the increment.
            let max_acceptable_delta = if (i % 100) == 78 {
                event_increment.mul(5)
            } else {
                event_increment.mul(2)
            };
            assert!(max_acceptable_delta.in_micros() >= delta.in_micros());
        }
        last_frame_timestamp = frame_timestamp;
    }
}

// Tests that VideoCaptureOracle prevents refresh requests from starting
// simultaneous captures.
#[test]
fn samples_at_correct_times_around_refresh_requests() {
    let vsync_interval = TimeDelta::from_micros(1_000_000 / 60);
    let refresh_interval = TimeDelta::from_millis(125); // 8 FPS
    let mut oracle = VideoCaptureOracle::new(false);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k720p_size(), k720p_size(), false);

    // Compositor events, each capture completing successfully.
    let mut t = initial_test_time_ticks();
    let mut did_complete_a_capture = false;
    for _ in 0..10 {
        t = t + vsync_interval;
        if oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t) {
            capture_frame(&mut oracle, 0.0);
            did_complete_a_capture = true;
        }
    }
    assert!(did_complete_a_capture);

    // One more compositor capture, not completed yet.
    for i in 0..=10 {
        assert!(10 > i, "BUG: Seems like it'll never happen!");
        t = t + vsync_interval;
        if oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t) {
            break;
        }
    }
    let mut frame_number = oracle.next_frame_number();
    oracle.record_capture(0.0);

    // Refresh requests alone do not propose overdue samplings while the
    // compositor capture is outstanding.
    for _ in 0..10 {
        t = t + refresh_interval;
        assert!(!oracle.observe_event_and_decide_capture(Event::RefreshRequest, &empty_rect(), t));
    }

    // Completing the outstanding capture lets the refresh requests sample
    // again.
    assert!(oracle.complete_capture(frame_number, true).is_some());
    did_complete_a_capture = false;
    for _ in 0..10 {
        t = t + refresh_interval;
        if oracle.observe_event_and_decide_capture(Event::RefreshRequest, &empty_rect(), t) {
            capture_frame(&mut oracle, 0.0);
            did_complete_a_capture = true;
        }
    }
    assert!(did_complete_a_capture);

    // One more refresh capture, not completed yet.
    for i in 0..=10 {
        assert!(10 > i, "BUG: Seems like it'll never happen!");
        t = t + refresh_interval;
        if oracle.observe_event_and_decide_capture(Event::RefreshRequest, &empty_rect(), t) {
            break;
        }
    }
    frame_number = oracle.next_frame_number();
    oracle.record_capture(0.0);

    // No sampling is proposed until the outstanding refresh capture completes.
    for _ in 0..10 {
        t = t + refresh_interval;
        assert!(!oracle.observe_event_and_decide_capture(Event::RefreshRequest, &empty_rect(), t));
    }
    assert!(oracle.complete_capture(frame_number, true).is_some());
    for i in 0..=10 {
        assert!(10 > i, "BUG: Seems like it'll never happen!");
        t = t + refresh_interval;
        if oracle.observe_event_and_decide_capture(Event::RefreshRequest, &empty_rect(), t) {
            break;
        }
    }
}

// Tests that VideoCaptureOracle does not rapidly change the capture size when
// auto-throttling is enabled.
#[test]
fn does_not_rapidly_change_capture_size() {
    let mut oracle = VideoCaptureOracle::new(true);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k_smallest_non_empty_size(), k720p_size(), false);
    oracle.set_source_size(k1080p_size());

    // 30 seconds of captures without source size changes.
    let mut t = initial_test_time_ticks();
    let event_increment = k30_hz_period().mul(2);
    let mut end_t = t + TimeDelta::from_secs(30);
    while t < end_t {
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_eq!(k720p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.0);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        // A non-zero utilization is needed to enable auto-throttling.
        oracle.record_consumer_feedback(frame_number, &feedback(0.1));
        t = t + event_increment;
    }

    // 30 seconds of captures with a random source size at every frame. The
    // capture size changes at most once per second.
    let mut source_size = oracle.capture_size();
    let mut time_of_last_size_change = initial_test_time_ticks();
    let mut last_capture_size = oracle.capture_size();
    end_t = t + TimeDelta::from_secs(30);
    while t < end_t {
        let last_source_size = source_size;
        source_size = Size::new(
            ((last_source_size.width() * 11 + 12345) % 1280) + 1,
            ((last_source_size.height() * 11 + 12345) % 720) + 1,
        );
        assert_ne!(last_source_size, source_size);
        oracle.set_source_size(source_size);
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        if oracle.capture_size() != last_capture_size {
            assert!(t - time_of_last_size_change >= TimeDelta::from_secs(1));
            time_of_last_size_change = t;
            last_capture_size = oracle.capture_size();
        }
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.0);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &feedback(0.0));
        t = t + event_increment;
    }
}

// Tests that VideoCaptureOracle allows every frame to have a different size
// when resize throttling is disabled.
#[test]
fn resize_throttling_disabled() {
    let mut oracle = VideoCaptureOracle::new(true);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_min_size_change_period(TimeDelta::ZERO);
    oracle.set_capture_size_constraints(k_smallest_non_empty_size(), k720p_size(), false);
    oracle.set_source_size(k1080p_size());

    // 30 seconds of captures with a random source size at every frame. The
    // capture size is different every time.
    let mut t = initial_test_time_ticks();
    let event_increment = k30_hz_period().mul(2);
    let end_t = t + TimeDelta::from_secs(30);
    let mut source_size = oracle.capture_size();
    let mut last_capture_size = oracle.capture_size();
    while t < end_t {
        let last_source_size = source_size;
        source_size = Size::new(
            ((last_source_size.width() * 11 + 12345) % 1280) + 1,
            ((last_source_size.height() * 11 + 12345) % 720) + 1,
        );
        assert_ne!(last_source_size, source_size);
        oracle.set_source_size(source_size);
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_ne!(last_capture_size, oracle.capture_size());
        last_capture_size = oracle.capture_size();
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.0);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &feedback(0.0));
        t = t + event_increment;
    }
}

/// Auto-throttling steps the capture size up or down. When `is_content_animating`
/// is false, stepping up is more aggressive. When `with_consumer_feedback` is
/// false, only the buffer pool utilization varies. When it is true, the buffer
/// utilization stays at 25% and the consumer utilization varies.
fn run_auto_throttle_test(is_content_animating: bool, with_consumer_feedback: bool) {
    let mut oracle = VideoCaptureOracle::new(true);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k_smallest_non_empty_size(), k720p_size(), false);
    oracle.set_source_size(k1080p_size());
    let animated_rect = || {
        if is_content_animating {
            Rect::from_size(k720p_size())
        } else {
            empty_rect()
        }
    };

    // 10 seconds at 90% utilization: no capture size change.
    let mut t = initial_test_time_ticks();
    let mut time_of_last_size_change = t;
    let event_increment = k30_hz_period().mul(2);
    let mut end_t = t + TimeDelta::from_secs(10);
    while t < end_t {
        assert!(oracle.observe_event_and_decide_capture(
            Event::CompositorUpdate,
            &animated_rect(),
            t
        ));
        assert_eq!(k720p_size(), oracle.capture_size());
        let utilization = 0.9;
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(if with_consumer_feedback {
            0.25
        } else {
            utilization as f32
        });
        assert!(oracle.complete_capture(frame_number, true).is_some());
        if with_consumer_feedback {
            oracle.record_consumer_feedback(frame_number, &feedback(utilization));
        } else if t == initial_test_time_ticks() {
            // The first capture provides the feedback that activates the
            // auto-throttling. After this, only the buffer utilization counts.
            oracle.record_consumer_feedback(frame_number, &feedback(0.0));
        }
        t = t + event_increment;
    }

    // Two downward steps in resolution. Overload is indicated until the size
    // steps down, then 90% utilization keeps it constant.
    for i in 0..2 {
        let starting_size = oracle.capture_size();
        let mut stepped_down_size = Size::default();
        end_t = t + TimeDelta::from_secs(10);
        while t < end_t {
            assert!(oracle.observe_event_and_decide_capture(
                Event::CompositorUpdate,
                &animated_rect(),
                t
            ));
            if stepped_down_size.is_empty() {
                if oracle.capture_size() != starting_size {
                    time_of_last_size_change = t;
                    stepped_down_size = oracle.capture_size();
                    assert!(
                        starting_size.width() > stepped_down_size.width(),
                        "stepping down from {starting_size}, i={i}"
                    );
                    assert!(starting_size.height() > stepped_down_size.height());
                }
            } else {
                assert_eq!(stepped_down_size, oracle.capture_size());
            }
            let utilization = if stepped_down_size.is_empty() {
                1.5
            } else {
                0.9
            };
            let frame_number = oracle.next_frame_number();
            oracle.record_capture(if with_consumer_feedback {
                0.25
            } else {
                utilization as f32
            });
            assert!(oracle.complete_capture(frame_number, true).is_some());
            if with_consumer_feedback {
                oracle.record_consumer_feedback(frame_number, &feedback(utilization));
            }
            t = t + event_increment;
        }
    }

    // Two upward steps in resolution. Under-utilization is indicated until the
    // size steps up, then 90% utilization keeps it constant. With animated
    // content, a much longer time must pass before each step.
    for i in 0..2 {
        let starting_size = oracle.capture_size();
        let mut stepped_up_size = Size::default();
        end_t = t + TimeDelta::from_secs(if is_content_animating { 90 } else { 10 });
        while t < end_t {
            assert!(oracle.observe_event_and_decide_capture(
                Event::CompositorUpdate,
                &animated_rect(),
                t
            ));
            if stepped_up_size.is_empty() {
                if oracle.capture_size() != starting_size {
                    // With animated content, a longer time must pass before the
                    // size steps up.
                    assert!(
                        TimeDelta::from_secs(if is_content_animating { 15 } else { 1 })
                            < t - time_of_last_size_change,
                        "stepping up from {starting_size}, i={i}"
                    );
                    time_of_last_size_change = t;
                    stepped_up_size = oracle.capture_size();
                    assert!(starting_size.width() < stepped_up_size.width());
                    assert!(starting_size.height() < stepped_up_size.height());
                }
            } else {
                assert_eq!(stepped_up_size, oracle.capture_size());
            }
            let utilization = if stepped_up_size.is_empty() { 0.0 } else { 0.9 };
            let frame_number = oracle.next_frame_number();
            oracle.record_capture(if with_consumer_feedback {
                0.25
            } else {
                utilization as f32
            });
            assert!(oracle.complete_capture(frame_number, true).is_some());
            if with_consumer_feedback {
                oracle.record_consumer_feedback(frame_number, &feedback(utilization));
            }
            t = t + event_increment;
        }
    }
}

// Tests that VideoCaptureOracle auto-throttles the capture size using the
// utilization signals of the buffer pool or of the consumer.
#[test]
fn auto_throttles_capture_size_based_on_utilization_feedback() {
    run_auto_throttle_test(false, false);
    run_auto_throttle_test(false, true);
    run_auto_throttle_test(true, false);
    run_auto_throttle_test(true, true);
}

// Without consumer feedback, the capture size is never auto-throttled. The
// oracle stays in the enabled mode and never becomes active.
#[test]
fn does_not_auto_throttle_capture_size_without_consumer_feedback() {
    let mut oracle = VideoCaptureOracle::new(true);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k_smallest_non_empty_size(), k720p_size(), false);
    oracle.set_source_size(k1080p_size());

    // 10 seconds at 90% utilization: no capture size change. No consumer
    // feedback is ever provided.
    let mut t = initial_test_time_ticks();
    let event_increment = k30_hz_period().mul(2);
    let mut end_t = t + TimeDelta::from_secs(10);
    while t < end_t {
        assert!(oracle.observe_event_and_decide_capture(
            Event::CompositorUpdate,
            &Rect::from_size(k720p_size()),
            t
        ));
        assert_eq!(k720p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.9);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        t = t + event_increment;
    }

    // 1000% utilization, but still no change, since no feedback was given.
    let starting_size = oracle.capture_size();
    end_t = t + TimeDelta::from_secs(10);
    while t < end_t {
        assert!(oracle.observe_event_and_decide_capture(
            Event::CompositorUpdate,
            &Rect::from_size(k720p_size()),
            t
        ));
        assert_eq!(starting_size, oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(10.0);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        t = t + event_increment;
    }
}

// While content animates, capture size increases are frequent only just after
// the source size changes. Otherwise they wait for a long proving period of
// under-utilization.
#[test]
fn increases_frequently_only_after_source_size_change() {
    let mut oracle = VideoCaptureOracle::new(true);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k_smallest_non_empty_size(), k720p_size(), false);
    // Start at 360p, so there is room to grow to the 720p maximum.
    oracle.set_source_size(k360p_size());

    // 10 seconds of under-utilization, since the source size is small.
    let mut t = initial_test_time_ticks();
    let event_increment = k30_hz_period().mul(2);
    let mut end_t = t + TimeDelta::from_secs(10);
    while t < end_t {
        if !oracle.observe_event_and_decide_capture(
            Event::CompositorUpdate,
            &Rect::from_size(k360p_size()),
            t,
        ) {
            t = t + event_increment;
            continue;
        }
        assert_eq!(k360p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.25);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &feedback(0.25));
        t = t + event_increment;
    }

    // The source grows to 720p. Under-utilization continues, and the capture
    // size reaches 720p within 15 seconds.
    oracle.set_source_size(k720p_size());
    let mut last_capture_size = oracle.capture_size();
    end_t = t + TimeDelta::from_secs(15);
    while t < end_t {
        if !oracle.observe_event_and_decide_capture(
            Event::CompositorUpdate,
            &Rect::from_size(k720p_size()),
            t,
        ) {
            t = t + event_increment;
            continue;
        }
        assert!(last_capture_size.width() <= oracle.capture_size().width());
        assert!(last_capture_size.height() <= oracle.capture_size().height());
        last_capture_size = oracle.capture_size();
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.25);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &feedback(0.25));
        t = t + event_increment;
    }
    assert_eq!(k720p_size(), oracle.capture_size());

    // The source grows to 1080p, with over-utilization, so the capture size
    // decreases. Once it has decreased one step, 90% utilization keeps it.
    oracle.set_source_size(k1080p_size());
    let mut stepped_down_size = Size::default();
    end_t = t + TimeDelta::from_secs(10);
    while t < end_t {
        if !oracle.observe_event_and_decide_capture(
            Event::CompositorUpdate,
            &Rect::from_size(k1080p_size()),
            t,
        ) {
            t = t + event_increment;
            continue;
        }
        if stepped_down_size.is_empty() {
            if oracle.capture_size() != k720p_size() {
                stepped_down_size = oracle.capture_size();
                assert!(k720p_size().width() > stepped_down_size.width());
                assert!(k720p_size().height() > stepped_down_size.height());
            }
        } else {
            assert_eq!(stepped_down_size, oracle.capture_size());
        }
        let utilization = if stepped_down_size.is_empty() {
            1.5
        } else {
            0.9
        };
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(utilization as f32);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &feedback(utilization));
        t = t + event_increment;
    }
    assert!(!stepped_down_size.is_empty());

    // Under-utilization again, without a source size change: a long proving
    // period must pass before the capture size increases.
    let proving_period_end_time = t + TimeDelta::from_secs(15);
    let mut stepped_up_size = Size::default();
    end_t = t + TimeDelta::from_secs(60);
    while t < end_t {
        if !oracle.observe_event_and_decide_capture(
            Event::CompositorUpdate,
            &Rect::from_size(k1080p_size()),
            t,
        ) {
            t = t + event_increment;
            continue;
        }
        if stepped_up_size.is_empty() {
            if oracle.capture_size() != stepped_down_size {
                assert!(proving_period_end_time < t);
                stepped_up_size = oracle.capture_size();
                assert!(stepped_down_size.width() < stepped_up_size.width());
                assert!(stepped_down_size.height() < stepped_up_size.height());
            }
        } else {
            assert_eq!(stepped_up_size, oracle.capture_size());
        }
        let utilization = if stepped_up_size.is_empty() {
            0.25
        } else {
            0.9
        };
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(utilization as f32);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &feedback(utilization));
        t = t + event_increment;
    }
    assert!(!stepped_up_size.is_empty());
}

// With a fixed resolution policy, auto-throttling never changes the capture
// size.
#[test]
fn does_not_auto_throttle_when_resolution_is_fixed() {
    let mut oracle = VideoCaptureOracle::new(true);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k720p_size(), k720p_size(), false);
    oracle.set_source_size(k1080p_size());

    // 10 seconds at 90% utilization: no change.
    let mut t = initial_test_time_ticks();
    let event_increment = k30_hz_period().mul(2);
    let mut end_t = t + TimeDelta::from_secs(10);
    while t < end_t {
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_eq!(k720p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.9);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &feedback(0.9));
        t = t + event_increment;
    }

    // 10 seconds with overload indicated: still no change.
    end_t = t + TimeDelta::from_secs(10);
    while t < end_t {
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_eq!(k720p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(2.0);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &feedback(2.0));
        t = t + event_increment;
    }
}

// The max_pixels feedback reduces the resolution.
#[test]
fn respects_max_pixels_feedback() {
    let mut oracle = VideoCaptureOracle::new(true);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k_smallest_non_empty_size(), k720p_size(), false);
    oracle.set_source_size(k720p_size());

    // 1 second with no feedback: no change.
    let mut t = initial_test_time_ticks();
    let event_increment = k30_hz_period().mul(2);
    let end_t = t + TimeDelta::from_secs(1);
    while t < end_t {
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_eq!(k720p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.25); // Low buffer utilization.
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &VideoCaptureFeedback::default());
        t = t + event_increment;
    }

    // One frame with a 360p pixel limit.
    {
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_eq!(k720p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.25);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(
            frame_number,
            &VideoCaptureFeedback::new(-1.0, f32::INFINITY, k360p_size().get_area().unwrap_or(0)),
        );
        t = t + event_increment;
    }

    // The next frame is 360p. Its feedback has no limit.
    {
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_eq!(k360p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.25);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &VideoCaptureFeedback::default());
        t = t + event_increment;
    }

    // The size is reverted, since the last feedback had no limit.
    {
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_eq!(k720p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.25);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &VideoCaptureFeedback::default());
    }
}

// With auto-throttling on, the resource utilization feedback takes precedence
// over the max_pixels feedback.
#[test]
fn ignores_max_pixels_feedback_if_auto_throttling_is_on() {
    let mut oracle = VideoCaptureOracle::new(true);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k_smallest_non_empty_size(), k720p_size(), false);
    oracle.set_source_size(k720p_size());

    // 1 second with no change.
    let mut t = initial_test_time_ticks();
    let event_increment = k30_hz_period().mul(2);
    let end_t = t + TimeDelta::from_secs(1);
    while t < end_t {
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_eq!(k720p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.25);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &feedback(0.25));
        t = t + event_increment;
    }

    // A 360p pixel limit in the feedback.
    {
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_eq!(k720p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.25);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(
            frame_number,
            &VideoCaptureFeedback::new(0.25, f32::INFINITY, k360p_size().get_area().unwrap_or(0)),
        );
        t = t + event_increment;
    }

    // The size stays 720p, since auto-throttling was activated before.
    {
        assert!(oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t));
        assert_eq!(k720p_size(), oracle.capture_size());
        let frame_number = oracle.next_frame_number();
        oracle.record_capture(0.25);
        assert!(oracle.complete_capture(frame_number, true).is_some());
        oracle.record_consumer_feedback(frame_number, &VideoCaptureFeedback::default());
    }
}

// The max_framerate feedback limits the frame rate of the captures.
#[test]
fn respects_max_frame_rate_feedback() {
    let vsync_interval = hertz(60);
    let k5_hz_period = hertz(5);
    let allowed_error = TimeDelta::from_millis(1);
    let k5_fps: f32 = 5.0;
    let no_resource_utilization = -1.0;
    let no_fps_limit = f32::INFINITY;

    let mut oracle = VideoCaptureOracle::new(false);
    oracle.set_min_capture_period(k30_hz_period());
    oracle.set_capture_size_constraints(k720p_size(), k720p_size(), false);

    let mut t = initial_test_time_ticks();
    let mut frame_number = 0;
    // The previous frames are captured at 30 FPS.
    let mut last_capture_time: Option<TimeTicks> = None;
    for _ in 0..100 {
        t = t + vsync_interval;
        if oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t) {
            frame_number = capture_frame(&mut oracle, 0.0);
            if let Some(last) = last_capture_time {
                assert!(t - last >= k30_hz_period() - allowed_error);
                assert!(t - last <= k30_hz_period() + allowed_error);
            }
            last_capture_time = Some(t);
        }
    }
    // 100 vsync periods are enough to capture something.
    assert!(last_capture_time.is_some());

    // Feedback on the last frame: a 5 FPS limit.
    oracle.record_consumer_feedback(
        frame_number,
        &VideoCaptureFeedback::new(no_resource_utilization, k5_fps, i32::MAX),
    );

    // Frame rates are not measured across different target rates.
    last_capture_time = None;
    for _ in 0..100 {
        t = t + vsync_interval;
        if oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t) {
            frame_number = capture_frame(&mut oracle, 0.0);
            if let Some(last) = last_capture_time {
                assert!(t - last >= k5_hz_period - allowed_error);
                assert!(t - last <= k5_hz_period + allowed_error);
            }
            last_capture_time = Some(t);
        }
    }
    assert!(last_capture_time.is_some());

    // Feedback with no limit: the original minimum capture period holds.
    oracle.record_consumer_feedback(
        frame_number,
        &VideoCaptureFeedback::new(no_resource_utilization, no_fps_limit, i32::MAX),
    );

    last_capture_time = None;
    for _ in 0..100 {
        t = t + vsync_interval;
        if oracle.observe_event_and_decide_capture(Event::CompositorUpdate, &empty_rect(), t) {
            capture_frame(&mut oracle, 0.0);
            if let Some(last) = last_capture_time {
                assert!(t - last >= k30_hz_period() - allowed_error);
                assert!(t - last <= k30_hz_period() + allowed_error);
            }
            last_capture_time = Some(t);
        }
    }
    assert!(last_capture_time.is_some());
}
