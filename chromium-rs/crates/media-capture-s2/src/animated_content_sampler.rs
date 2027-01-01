// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/content/animated_content_sampler.{h,cc}`.

use std::collections::VecDeque;

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s2::geometry::Rect;

use crate::time_ext::TimeDeltaExt;

/// The minimum amount of recent event history to examine to detect animated
/// content (`base::Seconds(1)`).
const MIN_OBSERVATION_WINDOW: TimeDelta = TimeDelta::from_secs(1);
/// The maximum amount of recent event history to examine (`base::Seconds(2)`).
const MAX_OBSERVATION_WINDOW: TimeDelta = TimeDelta::from_secs(2);
/// The maximum time between two events before they count as "not animating"
/// (`base::Seconds(1) / 4`). The same value as in `cc::FrameRateCounter`.
const NON_ANIMATING_THRESHOLD: TimeDelta = TimeDelta::from_micros(250_000);
/// The slowest content that the sampler locks in on
/// (`base::Seconds(1) / 12`).
const MAX_LOCK_IN_PERIOD: TimeDelta = TimeDelta::from_micros(1_000_000 / 12);
/// The time over which the drift of the rewritten frame timestamps is fully
/// corrected (`base::Seconds(2)`).
const DRIFT_CORRECTION: TimeDelta = TimeDelta::from_secs(2);

/// Detects animated content in a sequence of presentation events and proposes
/// which events to sample.
#[derive(Debug)]
pub struct AnimatedContentSampler {
    min_capture_period: TimeDelta,
    observations: VecDeque<Observation>,
    detected_region: Rect,
    detected_period: TimeDelta,
    target_sampling_period: TimeDelta,
    sampling_period: TimeDelta,
    sampling_state: SamplingState,
    token_bucket: TimeDelta,
    frame_timestamp: TimeTicks,
    enabled: bool,
    majority_damaged_pixel_min_ratio: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SamplingState {
    NotSampling,
    StartSampling,
    ShouldNotSample,
    ShouldSample,
}

#[derive(Debug, Clone, Copy)]
struct Observation {
    damage_rect: Rect,
    event_time: TimeTicks,
}

impl AnimatedContentSampler {
    /// Creates a sampler. `min_capture_period` must be positive.
    pub fn new(min_capture_period: TimeDelta) -> Self {
        debug_assert!(min_capture_period > TimeDelta::ZERO);
        Self {
            min_capture_period,
            observations: VecDeque::new(),
            detected_region: Rect::from_xywh(0, 0, 0, 0),
            detected_period: TimeDelta::ZERO,
            target_sampling_period: TimeDelta::ZERO,
            sampling_period: TimeDelta::ZERO,
            sampling_state: SamplingState::NotSampling,
            token_bucket: TimeDelta::ZERO,
            frame_timestamp: TimeTicks::default(),
            enabled: true,
            majority_damaged_pixel_min_ratio: 2.0 / 3.0,
        }
    }

    /// Enables or disables the sampler.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Sets the minimum fraction of pixels that the damage of an animation
    /// must cover.
    pub fn set_majority_damaged_rect_min_ratio(&mut self, ratio: f32) {
        self.majority_damaged_pixel_min_ratio = ratio;
    }

    /// Sets the minimum capture period. `period` must be positive.
    pub fn set_min_capture_period(&mut self, period: TimeDelta) {
        debug_assert!(period > TimeDelta::ZERO);
        self.min_capture_period = period;
    }

    /// The target sampling period.
    pub fn target_sampling_period(&self) -> TimeDelta {
        self.target_sampling_period
    }

    /// Sets the target sampling period.
    pub fn set_target_sampling_period(&mut self, period: TimeDelta) {
        self.target_sampling_period = period;
    }

    /// Considers a presentation event with its damage rectangle.
    pub fn consider_presentation_event(&mut self, damage_rect: &Rect, event_time: TimeTicks) {
        if !self.enabled {
            return;
        }

        // Analyze the current event and the recent history to decide whether
        // animating content is detected.
        self.add_observation(damage_rect, event_time);
        match self.analyze_observations(event_time) {
            Some((rect, period)) if period > TimeDelta::ZERO && period <= MAX_LOCK_IN_PERIOD => {
                self.detected_region = rect;
                self.detected_period = period;
            }
            _ => {
                // Animated content not detected.
                self.detected_region = Rect::from_xywh(0, 0, 0, 0);
                self.detected_period = TimeDelta::ZERO;
                self.sampling_state = SamplingState::NotSampling;
                return;
            }
        }

        // Update the sampling period here, since the client may read it even
        // when the heuristics below decide not to sample this event.
        self.sampling_period = compute_sampling_period(
            self.detected_period,
            self.target_sampling_period,
            self.min_capture_period,
        );

        // The first event that detects animating content starts sampling.
        if self.sampling_state == SamplingState::NotSampling {
            self.sampling_state = SamplingState::StartSampling;
        }

        // An event that is not part of the animation is not sampled.
        if *damage_rect != self.detected_region {
            if self.sampling_state == SamplingState::ShouldSample {
                self.sampling_state = SamplingState::ShouldNotSample;
            }
            return;
        }

        if self.sampling_state == SamplingState::StartSampling {
            // Find where sampling and frame timestamp rewriting start.
            if event_time - self.frame_timestamp > self.sampling_period {
                // The frame timestamp sequence starts with this event.
                self.frame_timestamp = event_time - self.sampling_period;
                self.token_bucket = self.sampling_period;
            } else {
                // The frame timestamp sequence continues from the last
                // recorded frame timestamp.
                self.token_bucket = event_time - self.frame_timestamp;
            }
            // Extra tokens, so that a small error in the detected period does
            // not prevent a reasonably timed event from being sampled.
            self.token_bucket += self.detected_period.div_int(2);
        } else {
            self.token_bucket += self.detected_period;
        }

        // Take tokens when the bucket is full enough and propose sampling.
        debug_assert!(self.detected_period <= self.sampling_period);
        if self.token_bucket >= self.sampling_period {
            self.token_bucket -= self.sampling_period;
            self.frame_timestamp = self.compute_next_frame_timestamp(event_time);
            self.sampling_state = SamplingState::ShouldSample;
        } else {
            self.sampling_state = SamplingState::ShouldNotSample;
        }
    }

    /// Returns true if the sampler proposes to sample the current event.
    pub fn has_proposal(&self) -> bool {
        if !self.enabled {
            return false;
        }
        self.sampling_state != SamplingState::NotSampling
    }

    /// Returns true if the current event should be sampled.
    pub fn should_sample(&self) -> bool {
        self.sampling_state == SamplingState::ShouldSample
    }

    /// The rewritten timestamp of the next frame.
    pub fn frame_timestamp(&self) -> TimeTicks {
        self.frame_timestamp
    }

    /// The sampling period.
    pub fn sampling_period(&self) -> TimeDelta {
        self.sampling_period
    }

    /// The region of the detected animation.
    pub fn detected_region(&self) -> &Rect {
        &self.detected_region
    }

    /// The period of the detected animation.
    pub fn detected_period(&self) -> TimeDelta {
        self.detected_period
    }

    /// Records that a sample with `frame_timestamp` was taken.
    pub fn record_sample(&mut self, frame_timestamp: TimeTicks) {
        match self.sampling_state {
            SamplingState::NotSampling => self.frame_timestamp = frame_timestamp,
            SamplingState::ShouldSample => self.sampling_state = SamplingState::ShouldNotSample,
            SamplingState::StartSampling | SamplingState::ShouldNotSample => {}
        }
    }

    fn add_observation(&mut self, damage_rect: &Rect, event_time: TimeTicks) {
        if damage_rect.is_empty() {
            return; // Useless observation.
        }

        // The implementation assumes chronological order.
        if let Some(back) = self.observations.back() {
            if back.event_time > event_time {
                return;
            }
        }
        self.observations.push_back(Observation {
            damage_rect: *damage_rect,
            event_time,
        });

        // Prune the observations that are too old.
        while let Some(front) = self.observations.front() {
            if event_time - front.event_time > MAX_OBSERVATION_WINDOW {
                self.observations.pop_front();
            } else {
                break;
            }
        }
    }

    /// Boyer-Moore majority vote where each pixel of a candidate gets one vote.
    /// Returns the empty rectangle when there is no majority.
    fn elect_majority_damage_rect(&self) -> Rect {
        let mut candidate: Option<Rect> = None;
        let mut votes: i64 = 0;
        for observation in &self.observations {
            let area = area_as_i64(&observation.damage_rect);
            debug_assert!(area > 0);
            if votes == 0 {
                candidate = Some(observation.damage_rect);
                votes = area;
            } else if Some(observation.damage_rect) == candidate {
                votes = votes.saturating_add(area);
            } else {
                votes = votes.saturating_sub(area);
                if votes < 0 {
                    candidate = Some(observation.damage_rect);
                    votes = votes.saturating_neg();
                }
            }
        }
        match candidate {
            Some(rect) if votes > 0 => rect,
            _ => Rect::from_xywh(0, 0, 0, 0),
        }
    }

    /// Returns the region and period of the animation when animating content
    /// is detected at `event_time`.
    fn analyze_observations(&self, event_time: TimeTicks) -> Option<(Rect, TimeDelta)> {
        let elected_rect = self.elect_majority_damage_rect();
        if elected_rect.is_empty() {
            return None; // There is no regular animation present.
        }

        // Scan the observations from the newest one, counting the damaged
        // pixels and the frame durations of the ones with the elected rectangle.
        // Stop early when the event times show a non-animating period.
        let mut num_pixels_damaged_in_all: i64 = 0;
        let mut num_pixels_damaged_in_chosen: i64 = 0;
        let mut sum_frame_durations = TimeDelta::ZERO;
        let mut count_frame_durations: i64 = 0;
        let mut first_event_time = TimeTicks::default();
        let mut last_event_time = TimeTicks::default();
        for observation in self.observations.iter().rev() {
            let area = area_as_i64(&observation.damage_rect);
            num_pixels_damaged_in_all = num_pixels_damaged_in_all.saturating_add(area);
            if observation.damage_rect != elected_rect {
                continue;
            }
            num_pixels_damaged_in_chosen = num_pixels_damaged_in_chosen.saturating_add(area);
            if last_event_time.is_null() {
                last_event_time = observation.event_time;
                if event_time - last_event_time >= NON_ANIMATING_THRESHOLD {
                    return None; // Content animation has recently ended.
                }
            } else {
                let frame_duration = first_event_time - observation.event_time;
                if frame_duration >= NON_ANIMATING_THRESHOLD {
                    break; // Content is not animating before this point.
                }
                sum_frame_durations += frame_duration;
                count_frame_durations += 1;
            }
            first_event_time = observation.event_time;
        }

        if last_event_time - first_event_time < MIN_OBSERVATION_WINDOW {
            return None; // Not animated for long enough to be accurate.
        }
        // Pixel counts are compared as floats, as the C++ does.
        let min_chosen = (num_pixels_damaged_in_all as f32) * self.majority_damaged_pixel_min_ratio;
        if (num_pixels_damaged_in_chosen as f32) <= min_chosen {
            return None; // The animation does not damage a supermajority of pixels.
        }
        if count_frame_durations <= 0 {
            return None; // Unreachable: the window check above needs one frame.
        }
        Some((
            elected_rect,
            sum_frame_durations.div_int(count_frame_durations),
        ))
    }

    fn compute_next_frame_timestamp(&self, event_time: TimeTicks) -> TimeTicks {
        // The ideal timestamp, one sampling period after the last one.
        let ideal_timestamp = self.frame_timestamp + self.sampling_period;

        // Corrects two sources of drift: the clock drift of the system clock
        // relative to the video hardware, and the error that this rewriting
        // adds by averaging over recent events.
        let drift = ideal_timestamp - event_time;
        let correct_over_num_frames = DRIFT_CORRECTION.int_div(self.sampling_period);
        if correct_over_num_frames <= 0 {
            return ideal_timestamp; // Unreachable: the sampling period is positive.
        }
        ideal_timestamp - drift.div_int(correct_over_num_frames)
    }
}

/// The area of `rect` as the C++ `Size::Area64()` in `int64_t`.
fn area_as_i64(rect: &Rect) -> i64 {
    i64::try_from(rect.size().area64()).unwrap_or(i64::MAX)
}

/// Computes the sampling period for an animation with `animation_period`.
fn compute_sampling_period(
    animation_period: TimeDelta,
    target_sampling_period: TimeDelta,
    min_capture_period: TimeDelta,
) -> TimeDelta {
    // If the animation rate is unknown, use the ideal sampling period.
    if animation_period.is_zero() {
        return target_sampling_period.max(min_capture_period);
    }

    // Subsample when needed: choose the integer division of the animation
    // rate that is closest to the target rate. For example, with a target of
    // 30 FPS and an animation of 42 FPS, the candidates are 42, 21, 14 and so
    // on, and 21 FPS is closest to 30.
    let sampling_period = if animation_period < target_sampling_period {
        let ratio = target_sampling_period.int_div(animation_period);
        let target_fps = 1.0 / target_sampling_period.in_secs_f64();
        let animation_fps = 1.0 / animation_period.in_secs_f64();
        if (animation_fps / ratio as f64 - target_fps).abs()
            < (animation_fps / (ratio + 1) as f64 - target_fps).abs()
        {
            animation_period.mul(ratio)
        } else {
            animation_period.mul(ratio + 1)
        }
    } else {
        animation_period
    };
    sampling_period.max(min_capture_period)
}

#[cfg(test)]
#[path = "animated_content_sampler_tests.rs"]
mod tests;
