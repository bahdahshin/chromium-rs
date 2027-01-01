// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/content/animated_content_sampler_unittest.cc`.
//!
//! This is a child module of `animated_content_sampler`, so that the tests can
//! reach its private observations and helpers, as the C++ tests are friends.
//!
//! The parameterized tests run every scenario in one test function, each with
//! its own fixture, so that each scenario starts from the same random seed as
//! in the C++ test instance.

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s2::geometry::rect::Rect;

use super::{compute_sampling_period, AnimatedContentSampler, Observation};
use crate::time_ext::TimeDeltaExt;

fn initial_test_time_ticks() -> TimeTicks {
    TimeTicks::default() + TimeDelta::from_secs(1)
}

/// `base::Seconds(1) / frame_rate`.
fn fps_as_period(frame_rate: i64) -> TimeDelta {
    TimeDelta::from_micros(1_000_000 / frame_rate)
}

/// `a / b` for two durations, as `TimeDelta::operator/(TimeDelta)`.
fn ratio(a: TimeDelta, b: TimeDelta) -> f64 {
    a.in_micros() as f64 / b.in_micros() as f64
}

/// The fixture of `AnimatedContentSamplerTest`.
struct Fixture {
    rand_seed: u32,
    sampler: AnimatedContentSampler,
    count_dropped_frames: i32,
    count_sampled_frames: i32,
}

impl Fixture {
    fn new(min_capture_period: TimeDelta) -> Self {
        // The seed is the initial time in microseconds.
        let seed = (initial_test_time_ticks() - TimeTicks::default()).in_micros();
        Self {
            rand_seed: seed as u32,
            sampler: AnimatedContentSampler::new(min_capture_period),
            count_dropped_frames: 0,
            count_sampled_frames: 0,
        }
    }

    /// A very simple, deterministic LCG, as in the C++ test.
    fn next_random_int(&mut self) -> i32 {
        self.rand_seed = 1_103_515_245u32
            .wrapping_mul(self.rand_seed)
            .wrapping_add(12_345)
            % (1u32 << 31);
        self.rand_seed as i32
    }

    fn get_random_in_range(&mut self, begin: i32, end: i32) -> i32 {
        let len = end - begin;
        let rand_offset = if len == 0 {
            0
        } else {
            self.next_random_int() % (end - begin)
        };
        begin + rand_offset
    }

    fn get_random_damage_rect(&mut self) -> Rect {
        let width = self.get_random_in_range(1, 100);
        let height = self.get_random_in_range(1, 100);
        Rect::from_xywh(0, 0, width, height)
    }

    fn get_content_damage_rect() -> Rect {
        // This must be distinct from anything get_random_damage_rect() returns.
        Rect::from_xywh(0, 0, 1280, 720)
    }

    /// Injects an observation directly. Used only to test the election.
    fn observe_damage_rect(&mut self, damage_rect: Rect) {
        self.sampler.observations.push_back(Observation {
            damage_rect,
            event_time: TimeTicks::default(),
        });
    }

    fn elect_majority_damage_rect(&self) -> Rect {
        self.sampler.elect_majority_damage_rect()
    }

    fn reset_frame_counters(&mut self) {
        self.count_dropped_frames = 0;
        self.count_sampled_frames = 0;
    }
}

/// `AnimatedContentSamplerParameterizedTest`'s `Scenario`.
#[derive(Debug, Clone, Copy)]
struct Scenario {
    vsync_interval: TimeDelta,
    min_capture_period: TimeDelta,
    content_period: TimeDelta,
    target_sampling_period: TimeDelta,
}

impl Scenario {
    fn new(compositor_frequency: i64, max_frame_rate: i64, content_frame_rate: i64) -> Self {
        Self::with_target(compositor_frequency, max_frame_rate, content_frame_rate, 0)
    }

    fn with_target(
        compositor_frequency: i64,
        max_frame_rate: i64,
        content_frame_rate: i64,
        target_sampling_rate: i64,
    ) -> Self {
        let scenario = Self {
            vsync_interval: fps_as_period(compositor_frequency),
            min_capture_period: fps_as_period(max_frame_rate),
            content_period: fps_as_period(content_frame_rate),
            target_sampling_period: if target_sampling_rate == 0 {
                TimeDelta::ZERO
            } else {
                fps_as_period(target_sampling_rate)
            },
        };
        // It is impossible to animate faster than the compositor.
        assert!(
            scenario.content_period >= scenario.vsync_interval,
            "Bad test params: Impossible to animate faster than the compositor."
        );
        scenario
    }
}

/// The scenarios of the `INSTANTIATE_TEST_SUITE_P` of the C++ test.
fn scenarios() -> Vec<Scenario> {
    vec![
        // Typical frame rate content.
        Scenario::new(60, 30, 30),
        Scenario::new(60, 30, 25),
        Scenario::new(60, 30, 24),
        // High frame rate content, with capture at 30 Hz.
        Scenario::new(60, 30, 60),
        Scenario::new(60, 30, 50),
        Scenario::new(60, 30, 48),
        // High frame rate content, with capture at 60 Hz.
        Scenario::new(60, 60, 60),
        Scenario::new(60, 60, 50),
        Scenario::new(60, 60, 48),
        // High frame rate content, with HFR sampling disabled by the client.
        Scenario::with_target(60, 60, 60, 30),
        Scenario::with_target(60, 60, 50, 30),
        Scenario::with_target(60, 60, 48, 30),
        // Compositor at 50 Hz.
        Scenario::new(50, 30, 30),
        Scenario::new(50, 30, 25),
        Scenario::new(50, 30, 24),
        Scenario::new(50, 30, 50),
        Scenario::new(50, 30, 48),
        // Stable, but non-standard content frame rates.
        Scenario::new(60, 30, 16),
        Scenario::new(60, 30, 20),
        Scenario::new(60, 30, 23),
        Scenario::new(60, 30, 26),
        Scenario::new(60, 30, 27),
        Scenario::new(60, 30, 28),
        Scenario::new(60, 30, 29),
        Scenario::new(60, 30, 31),
        Scenario::new(60, 30, 32),
        Scenario::new(60, 30, 33),
    ]
}

/// An event: the damage rectangle and the time of the presentation event.
type Event = (Rect, TimeTicks);

fn compute_expected_sampling_period(scenario: &Scenario) -> TimeDelta {
    compute_sampling_period(
        scenario.content_period,
        scenario.target_sampling_period,
        scenario.min_capture_period,
    )
}

/// Generates the events of the compositor pipeline. The event times are at
/// the vsync boundaries. When `next_begin_time` is given, it receives the time
/// at which the next sequence can begin.
fn generate_event_sequence(
    f: &mut Fixture,
    scenario: &Scenario,
    begin: TimeTicks,
    end: TimeTicks,
    include_content_frame_events: bool,
    include_random_events: bool,
    next_begin_time: Option<&mut TimeTicks>,
) -> Vec<Event> {
    debug_assert!(scenario.content_period >= scenario.vsync_interval);
    let mut next_content_time = begin;
    let mut events = Vec::new();
    let mut compositor_time = begin;
    while compositor_time < end {
        let mut skip_random = false;
        if next_content_time <= compositor_time {
            next_content_time = next_content_time + scenario.content_period;
            if include_content_frame_events {
                events.push((Fixture::get_content_damage_rect(), compositor_time));
                skip_random = true;
            }
        }
        if !skip_random && include_random_events && f.get_random_in_range(0, 1) == 0 {
            let rect = f.get_random_damage_rect();
            events.push((rect, compositor_time));
        }
        compositor_time = compositor_time + scenario.vsync_interval;
    }
    if let Some(next_begin) = next_begin_time {
        while compositor_time < next_content_time {
            compositor_time = compositor_time + scenario.vsync_interval;
        }
        *next_begin = compositor_time;
    }
    assert!(!events.is_empty());
    events
}

fn client_does_what_sampler_proposes(f: &mut Fixture, event: &Event) {
    if f.sampler.should_sample() {
        assert_eq!(Fixture::get_content_damage_rect(), event.0);
        let timestamp = f.sampler.frame_timestamp();
        f.sampler.record_sample(timestamp);
        f.count_sampled_frames += 1;
    } else if event.0 == Fixture::get_content_damage_rect() {
        f.count_dropped_frames += 1;
    }
}

fn client_cannot_sample_frame(f: &mut Fixture, event: &Event) {
    if f.sampler.should_sample() {
        assert_eq!(Fixture::get_content_damage_rect(), event.0);
        f.count_sampled_frames += 1;
    } else if event.0 == Fixture::get_content_damage_rect() {
        f.count_dropped_frames += 1;
    }
}

/// Checks that the sampler does not drop more frames than expected.
fn expect_frame_drop_ratio_is_correct(f: &Fixture, scenario: &Scenario) {
    if f.count_sampled_frames == 0 {
        assert_eq!(0, f.count_dropped_frames);
        return;
    }
    let expected_sampling_ratio = ratio(
        scenario.content_period,
        compute_expected_sampling_period(scenario),
    );
    let total_frames = f64::from(f.count_dropped_frames + f.count_sampled_frames);
    let sampled = f64::from(f.count_sampled_frames);
    let dropped = f64::from(f.count_dropped_frames);
    assert!(
        (total_frames * expected_sampling_ratio - sampled).abs() <= 1.5,
        "sampled {sampled} of {total_frames} at ratio {expected_sampling_ratio}"
    );
    assert!(
        (total_frames * (1.0 - expected_sampling_ratio) - dropped).abs() <= 1.5,
        "dropped {dropped} of {total_frames} at ratio {expected_sampling_ratio}"
    );
}

/// Feeds `events` through the sampler, and checks that the expected lock-in
/// or lock-out happens. It is permitted to flip-flop once.
fn run_event_sequence(
    f: &mut Fixture,
    scenario: &Scenario,
    events: &[Event],
    was_detecting_before: bool,
    is_detecting_after: bool,
    simulate_pipeline_back_pressure: bool,
    description: &str,
) {
    let _ = description;
    let mut first_detected_region = Rect::from_xywh(0, 0, 0, 0);
    assert_eq!(
        was_detecting_before,
        f.sampler.has_proposal(),
        "{description}"
    );
    let mut has_detection_switched = false;
    let mut has_detection_flip_flopped_once = false;
    f.reset_frame_counters();
    for event in events {
        f.sampler.consider_presentation_event(&event.0, event.1);

        // Detect when the sampler locks in or out, and that it stays that way.
        if !has_detection_switched && was_detecting_before != f.sampler.has_proposal() {
            has_detection_switched = true;
        } else if has_detection_switched && is_detecting_after != f.sampler.has_proposal() {
            assert!(!has_detection_flip_flopped_once, "{description}");
            has_detection_flip_flopped_once = true;
            has_detection_switched = false;
        }
        let expected = if has_detection_switched {
            is_detecting_after
        } else {
            was_detecting_before
        };
        assert_eq!(expected, f.sampler.has_proposal(), "{description}");

        if f.sampler.has_proposal() {
            // The sampler must not flip-flop between regions.
            if first_detected_region.is_empty() {
                first_detected_region = *f.sampler.detected_region();
                assert!(!first_detected_region.is_empty(), "{description}");
            } else {
                assert_eq!(
                    first_detected_region,
                    *f.sampler.detected_region(),
                    "{description}"
                );
            }
            if simulate_pipeline_back_pressure && f.get_random_in_range(0, 2) == 0 {
                client_cannot_sample_frame(f, event);
            } else {
                client_does_what_sampler_proposes(f, event);
            }
        } else {
            assert!(!f.sampler.should_sample(), "{description}");
            if !simulate_pipeline_back_pressure || f.get_random_in_range(0, 2) == 1 {
                f.sampler.record_sample(event.1);
            }
        }
    }
    assert_eq!(
        is_detecting_after,
        f.sampler.has_proposal(),
        "{description}"
    );
    expect_frame_drop_ratio_is_correct(f, scenario);
}

// --- Non-parameterized tests ---

#[test]
fn elects_none_from_zero_damage_rects() {
    let f = Fixture::new(fps_as_period(30));
    assert_eq!(Rect::from_xywh(0, 0, 0, 0), f.elect_majority_damage_rect());
}

#[test]
fn elects_majority_with_large_damage_rect() {
    let mut f = Fixture::new(fps_as_period(30));
    let large_rect = Rect::from_xywh(0, 0, 50000, 50000);
    let small_rect = Rect::from_xywh(0, 0, 100, 100);
    let mut timestamp = initial_test_time_ticks();
    for _ in 0..40 {
        f.sampler
            .consider_presentation_event(&large_rect, timestamp);
        f.sampler
            .consider_presentation_event(&small_rect, timestamp);
        timestamp = timestamp + fps_as_period(30);
    }
    assert!(f.sampler.has_proposal());
    assert_eq!(large_rect, *f.sampler.detected_region());
}

#[test]
fn elects_majority_with_repeated_max_damage_rects() {
    let mut f = Fixture::new(fps_as_period(30));
    let max_dim = i32::MAX;
    let huge_rect = Rect::from_xywh(0, 0, max_dim, max_dim);
    let small_rect = Rect::from_xywh(0, 0, 100, 100);
    let mut timestamp = initial_test_time_ticks();
    for _ in 0..40 {
        f.sampler.consider_presentation_event(&huge_rect, timestamp);
        f.sampler
            .consider_presentation_event(&small_rect, timestamp);
        timestamp = timestamp + fps_as_period(30);
    }
    assert!(f.sampler.has_proposal());
    assert_eq!(huge_rect, *f.sampler.detected_region());
}

#[test]
fn elects_majority_from_one_damage_rect() {
    let mut f = Fixture::new(fps_as_period(30));
    let the_one_rect = Rect::from_xywh(0, 0, 1, 1);
    f.observe_damage_rect(the_one_rect);
    assert_eq!(the_one_rect, f.elect_majority_damage_rect());
}

#[test]
fn elects_none_from_two_damage_rects_of_same_area() {
    let mut f = Fixture::new(fps_as_period(30));
    let one_rect = Rect::from_xywh(0, 0, 1, 1);
    let another_rect = Rect::from_xywh(1, 1, 1, 1);
    f.observe_damage_rect(one_rect);
    f.observe_damage_rect(another_rect);
    assert_eq!(Rect::from_xywh(0, 0, 0, 0), f.elect_majority_damage_rect());
}

#[test]
fn elects_larger_of_two_damage_rects_1() {
    let mut f = Fixture::new(fps_as_period(30));
    let one_rect = Rect::from_xywh(0, 0, 1, 1);
    let another_rect = Rect::from_xywh(0, 0, 2, 2);
    f.observe_damage_rect(one_rect);
    f.observe_damage_rect(another_rect);
    assert_eq!(another_rect, f.elect_majority_damage_rect());
}

#[test]
fn elects_larger_of_two_damage_rects_2() {
    let mut f = Fixture::new(fps_as_period(30));
    let one_rect = Rect::from_xywh(0, 0, 2, 2);
    let another_rect = Rect::from_xywh(0, 0, 1, 1);
    f.observe_damage_rect(one_rect);
    f.observe_damage_rect(another_rect);
    assert_eq!(one_rect, f.elect_majority_damage_rect());
}

#[test]
fn elects_same_as_moore_demonstration() {
    // A sequence from Moore's web site: three rectangles with the same area,
    // occurring different numbers of times. C should win the vote.
    let mut f = Fixture::new(fps_as_period(30));
    let rect_a = Rect::from_xywh(0, 0, 1, 4);
    let rect_b = Rect::from_xywh(1, 1, 4, 1);
    let rect_c = Rect::from_xywh(2, 2, 2, 2);
    for _ in 0..3 {
        f.observe_damage_rect(rect_a);
    }
    for _ in 0..2 {
        f.observe_damage_rect(rect_c);
    }
    for _ in 0..2 {
        f.observe_damage_rect(rect_b);
    }
    for _ in 0..3 {
        f.observe_damage_rect(rect_c);
    }
    f.observe_damage_rect(rect_b);
    for _ in 0..2 {
        f.observe_damage_rect(rect_c);
    }
    assert_eq!(rect_c, f.elect_majority_damage_rect());
}

#[test]
fn elects_24_fps_video_instead_of_48_fps_spinner() {
    // A 24 FPS 720x480 video against a 48 FPS 96x96 busy spinner.
    let mut f = Fixture::new(fps_as_period(30));
    let video_rect = Rect::from_xywh(100, 100, 720, 480);
    let spinner_rect = Rect::from_xywh(360, 0, 96, 96);
    for _ in 0..100 {
        // The video rectangle occurs once for every two spinner rectangles.
        // The order of the events varies.
        f.observe_damage_rect(video_rect);
        f.observe_damage_rect(spinner_rect);
        f.observe_damage_rect(spinner_rect);
        f.observe_damage_rect(video_rect);
        f.observe_damage_rect(spinner_rect);
        f.observe_damage_rect(spinner_rect);
        f.observe_damage_rect(spinner_rect);
        f.observe_damage_rect(video_rect);
        f.observe_damage_rect(spinner_rect);
        f.observe_damage_rect(spinner_rect);
        f.observe_damage_rect(video_rect);
        f.observe_damage_rect(spinner_rect);
    }
    assert_eq!(video_rect, f.elect_majority_damage_rect());
}

#[test]
fn targets_sampling_period() {
    fn run_target_sampling_period_test(target_fps: i64) {
        let min_capture_period = fps_as_period(60);
        let target_sampling_period = fps_as_period(target_fps);
        for content_fps in 1..=60i64 {
            let content_period = fps_as_period(content_fps);
            let sampling_period =
                compute_sampling_period(content_period, target_sampling_period, min_capture_period);
            if content_period >= target_sampling_period {
                assert_eq!(content_period, sampling_period);
            } else {
                assert!(min_capture_period <= sampling_period);
                // The sampling rate is at least as close to the target as any
                // integer subsampling of the content frame rate.
                let absolute_diff = (1.0 / sampling_period.in_secs_f64() - target_fps as f64).abs();
                let fudge_for_acceptable_rounding_error = 0.005;
                for divisor in 1..4i64 {
                    let candidate = (content_fps as f64 / divisor as f64 - target_fps as f64).abs();
                    assert!(
                        candidate >= absolute_diff - fudge_for_acceptable_rounding_error,
                        "target_fps={target_fps}, content_fps={content_fps}, divisor={divisor}"
                    );
                }
            }
        }
    }
    for target_fps in 1..=60 {
        run_target_sampling_period_test(target_fps);
    }
}

// --- Parameterized tests: each runs every scenario of the instantiation ---

#[test]
fn detects_animated_content() {
    for scenario in scenarios() {
        let mut f = Fixture::new(scenario.min_capture_period);
        f.sampler
            .set_target_sampling_period(scenario.target_sampling_period);
        detects_animated_content_in(&mut f, &scenario);
    }
}

fn detects_animated_content_in(f: &mut Fixture, s: &Scenario) {
    // `begin` is the start of the event sequence, on the compositor's clock.
    let mut begin = initial_test_time_ticks();

    // Random events alone do not lock in.
    let events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_secs(5),
        false,
        true,
        Some(&mut begin),
    );
    run_event_sequence(
        f,
        s,
        &events,
        false,
        false,
        false,
        "Provide random events and expect no lock-in.",
    );

    // Content frame events with random events mixed in lock in.
    let events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_secs(5),
        true,
        true,
        Some(&mut begin),
    );
    run_event_sequence(
        f,
        s,
        &events,
        false,
        true,
        false,
        "Provide content frame events with some random events mixed-in, and expect the sampler to lock-in.",
    );

    // Content frame events alone keep the lock-in.
    let events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_secs(5),
        true,
        false,
        Some(&mut begin),
    );
    run_event_sequence(
        f,
        s,
        &events,
        true,
        true,
        false,
        "Continue providing content frame events without the random events mixed-in and expect the lock-in to hold.",
    );

    // Content frame events alone, with back pressure in the pipeline.
    let events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_secs(20),
        true,
        false,
        Some(&mut begin),
    );
    run_event_sequence(
        f,
        s,
        &events,
        true,
        true,
        true,
        "Continue providing just content frame events and expect the lock-in to hold.  Also simulate the capture pipeline experiencing back pressure.",
    );

    // A half-second of random events alone breaks the lock-in.
    let events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_millis(500),
        false,
        true,
        Some(&mut begin),
    );
    run_event_sequence(
        f,
        s,
        &events,
        true,
        false,
        false,
        "Provide a half-second of random events only, and expect the lock-in to be broken.",
    );

    // Content frame events again lock in once more.
    let events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_secs(5),
        true,
        false,
        Some(&mut begin),
    );
    run_event_sequence(
        f,
        s,
        &events,
        false,
        true,
        false,
        "Now, go back to providing content frame events, and expect the sampler to lock-in once again.",
    );
}

#[test]
fn does_not_lock_in_to_two_competing_animations() {
    for scenario in scenarios() {
        let mut f = Fixture::new(scenario.min_capture_period);
        f.sampler
            .set_target_sampling_period(scenario.target_sampling_period);
        does_not_lock_in_to_two_competing_animations_in(&mut f, &scenario);
    }
}

fn does_not_lock_in_to_two_competing_animations_in(f: &mut Fixture, s: &Scenario) {
    // Two animations cannot be told apart when the content period is shorter
    // than two vsync intervals, so there is nothing to test.
    if s.content_period < s.vsync_interval.mul(2) {
        return;
    }

    // The first animation locks in.
    let mut begin = initial_test_time_ticks();
    let events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_secs(5),
        true,
        false,
        Some(&mut begin),
    );
    run_event_sequence(
        f,
        s,
        &events,
        false,
        true,
        false,
        "Start the first animation and run for a bit, and expect the sampler to lock-in.",
    );

    // Blending in a second animation of the same size and rate, at another
    // position, breaks the detection.
    let mut first_animation_events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_secs(20),
        true,
        false,
        Some(&mut begin),
    );
    let content_rect = Fixture::get_content_damage_rect();
    let mut second_animation_rect =
        Rect::from_xywh(0, 0, content_rect.width(), content_rect.height());
    second_animation_rect.set_origin(Point::new(0, content_rect.height()));
    let mut both_animations_events = Vec::new();
    let second_animation_offset = s.vsync_interval;
    for event in &first_animation_events {
        both_animations_events.push(*event);
        both_animations_events.push((second_animation_rect, event.1 + second_animation_offset));
    }
    run_event_sequence(
        f,
        s,
        &both_animations_events,
        true,
        false,
        false,
        "Now, blend-in a second animation of the same size and frame rate, but at a different position.",
    );

    // The first animation alone locks in again.
    let events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_secs(5),
        true,
        false,
        Some(&mut begin),
    );
    run_event_sequence(
        f,
        s,
        &events,
        false,
        true,
        false,
        "Now, run just the first animation, and expect the sampler to lock-in once again.",
    );

    // A second animation with half the rate and twice the area breaks the
    // detection again, which checks that the pixels are weighted.
    first_animation_events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_secs(20),
        true,
        false,
        Some(&mut begin),
    );
    second_animation_rect.set_width(second_animation_rect.width() * 2);
    both_animations_events.clear();
    let mut include_second_animation_frame = true;
    for event in &first_animation_events {
        both_animations_events.push(*event);
        if include_second_animation_frame {
            both_animations_events.push((second_animation_rect, event.1 + second_animation_offset));
        }
        include_second_animation_frame = !include_second_animation_frame;
    }
    run_event_sequence(
        f,
        s,
        &both_animations_events,
        true,
        false,
        false,
        "Now, blend in the second animation again, but it has half the frame rate of the first animation and damage Rects with twice the area.",
    );
}

#[test]
fn frame_timestamps_are_smooth() {
    for scenario in scenarios() {
        let mut f = Fixture::new(scenario.min_capture_period);
        f.sampler
            .set_target_sampling_period(scenario.target_sampling_period);
        frame_timestamps_are_smooth_in(&mut f, &scenario);
    }
}

fn frame_timestamps_are_smooth_in(f: &mut Fixture, s: &Scenario) {
    // Generate 20 seconds of animated content, run it through the sampler,
    // and record the frame timestamps once the lock-in is continuous.
    let begin = initial_test_time_ticks();
    let events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_secs(20),
        true,
        false,
        None,
    );

    let mut frame_timestamps: Vec<TimeTicks> = Vec::new();
    for event in &events {
        f.sampler.consider_presentation_event(&event.0, event.1);
        if f.sampler.has_proposal() {
            if f.sampler.should_sample() {
                frame_timestamps.push(f.sampler.frame_timestamp());
                let timestamp = f.sampler.frame_timestamp();
                f.sampler.record_sample(timestamp);
            }
        } else {
            // Reset until the lock-in is continuous.
            frame_timestamps.clear();
        }
    }
    assert!(2 <= frame_timestamps.len());

    // A histogram of how many vsync intervals each frame is displayed for.
    // For example, 10 frames of 30 Hz content on a 60 Hz vsync interval give
    // display_counts[2] == 10. Stop early if a frame repeats too often.
    let max_expected_repeats_per_frame =
        1 + compute_expected_sampling_period(s).int_div(s.vsync_interval);
    let mut display_counts: Vec<usize> =
        vec![0; usize::try_from(max_expected_repeats_per_frame).unwrap_or(0) + 1];
    let mut last_present_time = frame_timestamps[0];
    for timestamp in &frame_timestamps[1..] {
        let delta = ratio(*timestamp - last_present_time, s.vsync_interval).floor();
        let num_vsync_intervals = delta as usize;
        assert!(0 < num_vsync_intervals);
        assert!(display_counts.len() > num_vsync_intervals);
        display_counts[num_vsync_intervals] += 1;
        last_present_time = last_present_time + s.vsync_interval.mul(num_vsync_intervals as i64);
    }

    // With smooth timestamps, one or two buckets have counts, next to each
    // other. Stray counts in other buckets are allowed, as the clock precision
    // is the vsync interval.
    let mut highest_count = 0usize;
    let mut second_highest_count = 0usize;
    for &count in &display_counts[1..] {
        if count >= highest_count {
            second_highest_count = highest_count;
            highest_count = count;
        } else if count > second_highest_count {
            second_highest_count = count;
        }
    }
    let mut stray_count_remaining =
        (frame_timestamps.len() - 1) - (highest_count + second_highest_count);

    // No more than 0.75% of the frames fall outside the two main buckets.
    assert!(frame_timestamps.len() * 75 / 10000 > stray_count_remaining);
    let mut repeats = 1usize;
    while repeats < display_counts.len() - 1 {
        if display_counts[repeats] == highest_count {
            assert_eq!(second_highest_count, display_counts[repeats + 1]);
            repeats += 1;
        } else if second_highest_count > 0 && display_counts[repeats] == second_highest_count {
            assert_eq!(highest_count, display_counts[repeats + 1]);
            repeats += 1;
        } else {
            assert!(stray_count_remaining >= display_counts[repeats]);
            stray_count_remaining -= display_counts[repeats];
        }
        repeats += 1;
    }
}

#[test]
fn frame_timestamps_converge_towards_event_times() {
    for scenario in scenarios() {
        let mut f = Fixture::new(scenario.min_capture_period);
        f.sampler
            .set_target_sampling_period(scenario.target_sampling_period);
        frame_timestamps_converge_towards_event_times_in(&mut f, &scenario);
    }
}

fn frame_timestamps_converge_towards_event_times_in(f: &mut Fixture, s: &Scenario) {
    let max_drift_increment_millis: i64 = 3;

    // A full minute of events.
    let begin = initial_test_time_ticks();
    let mut events = generate_event_sequence(
        f,
        s,
        begin,
        begin + TimeDelta::from_minutes(1),
        true,
        false,
        None,
    );

    // Add 1 to 3 ms of drift every 100 events, as if the video hardware's
    // vsync timebase were refreshed and drifted from the system clock.
    let mut accumulated_drift = TimeDelta::ZERO;
    for (i, event) in events.iter_mut().enumerate().skip(1) {
        if i % 100 == 0 {
            accumulated_drift += TimeDelta::from_millis(i64::from(
                f.get_random_in_range(1, (max_drift_increment_millis + 1) as i32),
            ));
        }
        event.1 = event.1 + accumulated_drift;
    }

    // Run the events through the sampler, and track the last frame timestamp.
    let mut last_frame_timestamp = TimeTicks::default();
    for event in &events {
        f.sampler.consider_presentation_event(&event.0, event.1);
        if f.sampler.should_sample() {
            last_frame_timestamp = f.sampler.frame_timestamp();
        }
    }

    // With drift accounted for, the last frame timestamp is close to the last
    // event time.
    let total_error = events[events.len() - 1].1 - last_frame_timestamp;
    let max_acceptable_error =
        s.min_capture_period + TimeDelta::from_millis(max_drift_increment_millis);
    assert!(
        (0.0 - total_error.in_micros() as f64).abs() <= max_acceptable_error.in_micros() as f64,
        "total error {} us exceeds {} us",
        total_error.in_micros(),
        max_acceptable_error.in_micros()
    );
}
