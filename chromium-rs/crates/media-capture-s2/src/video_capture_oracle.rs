// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/content/video_capture_oracle.{h,cc}`.
//!
//! VLOG and LOG output is not ported, except for the message that the log
//! callback receives in `analyze_and_adjust`. `Log()` is declared in the
//! header but defined nowhere in the source tree, so it is not ported.

use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s15::feedback_signal_accumulator::FeedbackSignalAccumulator;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use crate::animated_content_sampler::AnimatedContentSampler;
use crate::capture_resolution_chooser::CaptureResolutionChooser;
use crate::smooth_event_sampler::SmoothEventSampler;
use crate::time_ext::TimeDeltaExt;
use media_capture_s1::video_capture_feedback::VideoCaptureFeedback;

/// When a non-compositor event arrives after animation has halted, this much
/// time must pass before a capture is allowed (`base::Milliseconds(250)`).
const ANIMATION_HALT_PERIOD_BEFORE_CAPTURE_ALLOWED: TimeDelta = TimeDelta::from_millis(250);

/// The hard upper bound on an estimate of a frame duration.
const UPPER_BOUNDS_DURATION_ESTIMATE: TimeDelta = TimeDelta::from_secs(1);

/// The half-life of the data points of the buffer pool utilization.
const BUFFER_UTILIZATION_EVALUATION_INTERVAL: TimeDelta = TimeDelta::from_millis(200);

/// The half-life of the data points of the consumer's resource utilization.
const CONSUMER_CAPABILITY_EVALUATION_INTERVAL: TimeDelta = TimeDelta::from_secs(1);

/// The longest time without a feedback update that still counts as recent.
const MAX_TIME_SINCE_LAST_FEEDBACK_UPDATE: TimeDelta = TimeDelta::from_secs(1);

/// The time, after animation was last detected, during which increasing the
/// capture size is avoided.
const DEBOUNCING_PERIOD_FOR_ANIMATED_CONTENT: TimeDelta = TimeDelta::from_secs(3);

/// The contiguous under-utilization that is needed before the capture size
/// increases while content animates.
const PROVING_PERIOD_FOR_ANIMATED_CONTENT: TimeDelta = TimeDelta::from_secs(30);

/// The number of recent frame timestamps that are kept (`kMaxFrameTimestamps`).
const MAX_FRAME_TIMESTAMPS: usize = 16;

/// The number of kinds of events: `kNumEvents`.
const NUM_EVENTS: usize = 3;

/// The events that the oracle observes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// `kCompositorUpdate`.
    CompositorUpdate = 0,
    /// `kRefreshRequest`.
    RefreshRequest = 1,
    /// `kRefreshDemand`.
    RefreshDemand = 2,
}

/// The state of the capture size auto-throttling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThrottlingMode {
    Disabled,
    Enabled,
    Active,
}

/// `VideoCaptureOracle::kDefaultMinCapturePeriod`: 5 FPS.
pub const DEFAULT_MIN_CAPTURE_PERIOD: TimeDelta = TimeDelta::from_millis(200);

/// `VideoCaptureOracle::kDefaultMinSizeChangePeriod`.
pub const DEFAULT_MIN_SIZE_CHANGE_PERIOD: TimeDelta = TimeDelta::from_secs(3);

/// Decides which events to capture, and at which size, from the rate of the
/// events, the content animation and the feedback of the consumer.
/// The callback that `set_log_callback` takes.
type EmitLogMessageCb = Box<dyn Fn(&str)>;

pub struct VideoCaptureOracle {
    capture_size_throttling_mode: ThrottlingMode,
    min_size_change_period: TimeDelta,
    next_frame_number: i32,
    last_event_time: [TimeTicks; NUM_EVENTS],
    duration_of_next_frame: TimeDelta,
    last_successfully_delivered_frame_number: i32,
    num_frames_pending: i32,
    smoothing_sampler: SmoothEventSampler,
    content_sampler: AnimatedContentSampler,
    min_capture_period: TimeDelta,
    resolution_chooser: CaptureResolutionChooser,
    source_size_change_time: TimeTicks,
    capture_size: Size,
    frame_timestamps: [TimeTicks; MAX_FRAME_TIMESTAMPS],
    buffer_pool_utilization: FeedbackSignalAccumulator<TimeTicks>,
    estimated_capable_area: FeedbackSignalAccumulator<TimeTicks>,
    start_time_of_underutilization: TimeTicks,
    last_time_animation_was_detected: TimeTicks,
    emit_log_message_cb: Option<EmitLogMessageCb>,
}

impl VideoCaptureOracle {
    /// Creates an oracle. `enable_auto_throttling` turns the capture size
    /// auto-throttling on, as far as consumer feedback allows.
    pub fn new(enable_auto_throttling: bool) -> Self {
        Self {
            capture_size_throttling_mode: if enable_auto_throttling {
                ThrottlingMode::Enabled
            } else {
                ThrottlingMode::Disabled
            },
            min_size_change_period: DEFAULT_MIN_SIZE_CHANGE_PERIOD,
            next_frame_number: 0,
            last_event_time: [TimeTicks::default(); NUM_EVENTS],
            duration_of_next_frame: TimeDelta::ZERO,
            last_successfully_delivered_frame_number: -1,
            num_frames_pending: 0,
            smoothing_sampler: SmoothEventSampler::new(DEFAULT_MIN_CAPTURE_PERIOD),
            content_sampler: AnimatedContentSampler::new(DEFAULT_MIN_CAPTURE_PERIOD),
            min_capture_period: DEFAULT_MIN_CAPTURE_PERIOD,
            resolution_chooser: CaptureResolutionChooser::new(),
            source_size_change_time: TimeTicks::default(),
            capture_size: Size::default(),
            frame_timestamps: [TimeTicks::default(); MAX_FRAME_TIMESTAMPS],
            buffer_pool_utilization: FeedbackSignalAccumulator::new(
                BUFFER_UTILIZATION_EVALUATION_INTERVAL,
            ),
            estimated_capable_area: FeedbackSignalAccumulator::new(
                CONSUMER_CAPABILITY_EVALUATION_INTERVAL,
            ),
            start_time_of_underutilization: TimeTicks::default(),
            last_time_animation_was_detected: TimeTicks::default(),
            emit_log_message_cb: None,
        }
    }

    /// The minimum capture period.
    pub fn min_capture_period(&self) -> TimeDelta {
        self.smoothing_sampler.min_capture_period()
    }

    /// Sets the minimum capture period. `period` must be positive.
    pub fn set_min_capture_period(&mut self, period: TimeDelta) {
        debug_assert!(period > TimeDelta::ZERO);
        self.min_capture_period = period;
        self.smoothing_sampler.set_min_capture_period(period);
        self.content_sampler.set_min_capture_period(period);
    }

    /// Sets the constraints of the capture size.
    pub fn set_capture_size_constraints(
        &mut self,
        min_size: Size,
        max_size: Size,
        use_fixed_aspect_ratio: bool,
    ) {
        self.resolution_chooser
            .set_constraints(min_size, max_size, use_fixed_aspect_ratio);
    }

    /// Enables or disables the capture size auto-throttling.
    pub fn set_auto_throttling_enabled(&mut self, enabled: bool) {
        let was_enabled = self.capture_size_throttling_mode != ThrottlingMode::Disabled;
        if was_enabled == enabled {
            return;
        }
        self.capture_size_throttling_mode = if enabled {
            ThrottlingMode::Enabled
        } else {
            ThrottlingMode::Disabled
        };

        // Without auto-throttling, target the largest size within the
        // constraints.
        if !enabled {
            self.resolution_chooser.set_target_frame_area(i32::MAX);
        }
        if self.next_frame_number > 0 {
            let last_frame_time = self.get_frame_timestamp(self.next_frame_number - 1);
            self.commit_capture_size_and_reset(last_frame_time);
        }
    }

    /// Enables the animation detection, and sets the fraction of the damaged
    /// pixels that the animation must cover.
    pub fn set_animation_fps_lock_in(
        &mut self,
        enabled: bool,
        majority_damaged_pixel_min_ratio: f32,
    ) {
        self.content_sampler.set_enabled(enabled);
        self.content_sampler
            .set_majority_damaged_rect_min_ratio(majority_damaged_pixel_min_ratio);
    }

    /// The source size.
    pub fn source_size(&self) -> Size {
        *self.resolution_chooser.source_size()
    }

    /// Sets the source size.
    pub fn set_source_size(&mut self, source_size: Size) {
        self.resolution_chooser.set_source_size(source_size);

        // A new capture size becomes visible in the next call to
        // `observe_event_and_decide_capture`.
        self.source_size_change_time = if self.next_frame_number == 0 {
            TimeTicks::default()
        } else {
            self.get_frame_timestamp(self.next_frame_number - 1)
        };
    }

    /// Observes an event and decides whether a frame should be captured now.
    /// When it returns true, the frame number is [`Self::next_frame_number`]
    /// and its timestamp is the frame timestamp of the event.
    pub fn observe_event_and_decide_capture(
        &mut self,
        event: Event,
        damage_rect: &Rect,
        event_time: TimeTicks,
    ) -> bool {
        let slot = event as usize;
        if event_time < self.last_event_time[slot] {
            // Events must come in chronological order. Do not capture.
            return false;
        }
        self.last_event_time[slot] = event_time;

        let mut event_time = event_time;
        let mut should_sample = false;
        self.duration_of_next_frame = TimeDelta::ZERO;
        match event {
            // Refresh demands get the same priority as compositor updates.
            Event::RefreshDemand | Event::CompositorUpdate => {
                self.smoothing_sampler
                    .consider_presentation_event(event_time);
                self.content_sampler
                    .consider_presentation_event(damage_rect, event_time);
                if self.content_sampler.has_proposal() {
                    should_sample = self.content_sampler.should_sample();
                    if should_sample {
                        event_time = self.content_sampler.frame_timestamp();
                        self.duration_of_next_frame = self.content_sampler.sampling_period();
                    }
                    self.last_time_animation_was_detected = event_time;
                } else {
                    should_sample = self.smoothing_sampler.should_sample();
                }
            }
            Event::RefreshRequest => {
                // Non-compositor samples are allowed only when the content has
                // not recently animated, and no sample is in progress.
                if self.num_frames_pending == 0
                    && (!self.content_sampler.has_proposal()
                        || event_time - self.last_time_animation_was_detected
                            > ANIMATION_HALT_PERIOD_BEFORE_CAPTURE_ALLOWED)
                {
                    self.smoothing_sampler
                        .consider_presentation_event(event_time);
                    should_sample = self.smoothing_sampler.should_sample();
                }
            }
        }

        if !should_sample {
            return false;
        }

        // If the exact duration of the next frame is unknown, estimate it from
        // the difference to the last frame.
        if self.duration_of_next_frame.is_zero() {
            if self.next_frame_number > 0 {
                self.duration_of_next_frame =
                    event_time - self.get_frame_timestamp(self.next_frame_number - 1);
            }
            self.duration_of_next_frame = self
                .duration_of_next_frame
                .min(UPPER_BOUNDS_DURATION_ESTIMATE)
                .max(self.min_capture_period());
        }

        // Update the capture size, and reset the feedback accumulators, when
        // this is the first frame, or when the chooser has a new size and
        // enough time has passed since the last change.
        if self.next_frame_number == 0 {
            self.commit_capture_size_and_reset(event_time - self.duration_of_next_frame);
        } else if self.capture_size != *self.resolution_chooser.capture_size() {
            let time_since_last_change = event_time - self.buffer_pool_utilization.reset_time();
            if time_since_last_change >= self.min_size_change_period
                || self.capture_size_throttling_mode != ThrottlingMode::Active
            {
                // Unless auto-throttling is active, change the size at once.
                let last_frame_time = self.get_frame_timestamp(self.next_frame_number - 1);
                self.commit_capture_size_and_reset(last_frame_time);
            }
        }

        self.set_frame_timestamp(self.next_frame_number, event_time);
        true
    }

    /// Records that a frame was captured. `pool_utilization` is finite and not
    /// negative.
    pub fn record_capture(&mut self, pool_utilization: f32) {
        debug_assert!(pool_utilization.is_finite() && pool_utilization >= 0.0);
        self.smoothing_sampler.record_sample();
        let timestamp = self.get_frame_timestamp(self.next_frame_number);
        self.content_sampler.record_sample(timestamp);
        if self.capture_size_throttling_mode == ThrottlingMode::Active {
            self.buffer_pool_utilization
                .update(f64::from(pool_utilization), timestamp);
            self.analyze_and_adjust(timestamp);
        }
        self.num_frames_pending += 1;
        self.next_frame_number = self.next_frame_number.wrapping_add(1);
    }

    /// Records that the client rejected the proposed capture. The next frame
    /// number is kept, as it is used by the next proposal.
    pub fn record_will_not_capture(&mut self, pool_utilization: f32) {
        if self.capture_size_throttling_mode == ThrottlingMode::Active {
            debug_assert!(pool_utilization.is_finite() && pool_utilization >= 0.0);
            let timestamp = self.get_frame_timestamp(self.next_frame_number);
            self.buffer_pool_utilization
                .update(f64::from(pool_utilization), timestamp);
            self.analyze_and_adjust(timestamp);
        }
    }

    /// Completes a capture. Returns the timestamp of the frame when the frame
    /// is delivered, and `None` when it is dropped or not captured.
    pub fn complete_capture(
        &mut self,
        frame_number: i32,
        capture_was_successful: bool,
    ) -> Option<TimeTicks> {
        self.num_frames_pending -= 1;
        debug_assert!(self.num_frames_pending >= 0);

        // Drop the frame when a later frame was already delivered.
        if self.last_successfully_delivered_frame_number > frame_number {
            return None;
        }
        if !self.is_frame_in_recent_history(frame_number) {
            return None; // Too old.
        }
        if !capture_was_successful {
            return None;
        }

        debug_assert_ne!(self.last_successfully_delivered_frame_number, frame_number);
        self.last_successfully_delivered_frame_number = frame_number;
        Some(self.get_frame_timestamp(frame_number))
    }

    /// Cancels all captures that are in progress.
    pub fn cancel_all_captures(&mut self) {
        // As in the C++, the count of pending captures is set to zero. No
        // capture is completed.
        self.num_frames_pending = 0;
    }

    /// Records the feedback of the consumer about frame `frame_number`.
    pub fn record_consumer_feedback(&mut self, frame_number: i32, feedback: &VideoCaptureFeedback) {
        // Maximum frame rate constraint.
        let period = if feedback.max_framerate_fps.is_finite() && feedback.max_framerate_fps > 0.0 {
            self.min_capture_period
                .max(hertz(feedback.max_framerate_fps))
        } else {
            self.min_capture_period
        };
        self.smoothing_sampler.set_min_capture_period(period);
        self.content_sampler.set_min_capture_period(period);

        // Maximum pixels constraint. It is respected only without
        // auto-throttling, since consumers could scale the image themselves.
        if self.capture_size_throttling_mode != ThrottlingMode::Active {
            // One more than `max_pixels`, so that the exact size can be found.
            let limit = if feedback.max_pixels < i32::MAX {
                feedback.max_pixels + 1
            } else {
                i32::MAX
            };
            let area = self
                .resolution_chooser
                .find_smaller_frame_size(limit, 1)
                .get_area()
                .unwrap_or(i32::MAX);
            self.resolution_chooser.set_target_frame_area(area);
        }

        // Resource utilization feedback.
        if self.capture_size_throttling_mode == ThrottlingMode::Disabled {
            return;
        }
        if !feedback.resource_utilization.is_finite() {
            // The C++ logs with DFATAL here, and then ignores the value.
            return;
        }
        if feedback.resource_utilization <= 0.0 {
            return; // Non-positive values mean "not available".
        }
        self.capture_size_throttling_mode = ThrottlingMode::Active;
        if !self.is_frame_in_recent_history(frame_number) {
            return; // Feedback for an old frame is ignored.
        }

        let timestamp = self.get_frame_timestamp(frame_number);
        // The utilization is taken as linear in the area, which is the more
        // conservative assumption: the system converges either way.
        let area_at_full_utilization = saturated_cast_i32(
            f64::from(self.capture_size.get_area().unwrap_or(i32::MAX))
                / feedback.resource_utilization,
        );
        self.estimated_capable_area
            .update(f64::from(area_at_full_utilization), timestamp);
    }

    /// Sets the minimum time between two changes of the capture size.
    pub fn set_min_size_change_period(&mut self, period: TimeDelta) {
        self.min_size_change_period = period;
    }

    /// The duration of the next frame, as estimated or as set by the sampler.
    pub fn estimated_frame_duration(&self) -> TimeDelta {
        self.duration_of_next_frame
    }

    /// The next frame number, which is the number of the next captured frame.
    pub fn next_frame_number(&self) -> i32 {
        self.next_frame_number
    }

    /// The capture size that is in use.
    pub fn capture_size(&self) -> Size {
        self.capture_size
    }

    /// The last time that animated content was detected.
    pub fn last_time_animation_was_detected(&self) -> TimeTicks {
        self.last_time_animation_was_detected
    }

    /// The name of an event, for logs.
    pub fn event_as_string(event: Event) -> &'static str {
        match event {
            Event::CompositorUpdate => "compositor",
            Event::RefreshRequest => "refresh",
            Event::RefreshDemand => "demand",
        }
    }

    /// Sets the callback that receives log messages.
    pub fn set_log_callback(&mut self, emit_log_cb: Box<dyn Fn(&str)>) {
        self.emit_log_message_cb = Some(emit_log_cb);
    }

    fn get_frame_timestamp(&self, frame_number: i32) -> TimeTicks {
        debug_assert!(self.is_frame_in_recent_history(frame_number));
        self.frame_timestamps[ring_index(frame_number)]
    }

    fn set_frame_timestamp(&mut self, frame_number: i32, timestamp: TimeTicks) {
        debug_assert!(self.is_frame_in_recent_history(frame_number));
        self.frame_timestamps[ring_index(frame_number)] = timestamp;
    }

    fn is_frame_in_recent_history(&self, frame_number: i32) -> bool {
        frame_number >= 0
            && self.next_frame_number >= 0
            && frame_number <= self.next_frame_number
            && i64::from(self.next_frame_number) - i64::from(frame_number)
                < MAX_FRAME_TIMESTAMPS as i64
    }

    fn commit_capture_size_and_reset(&mut self, last_frame_time: TimeTicks) {
        self.capture_size = *self.resolution_chooser.capture_size();

        // Reset each short-term accumulator to a stable starting value.
        let ignore_before_time = just_after(last_frame_time);
        self.buffer_pool_utilization.reset(1.0, ignore_before_time);
        self.estimated_capable_area.reset(
            f64::from(self.capture_size.get_area().unwrap_or(i32::MAX)),
            ignore_before_time,
        );
    }

    fn analyze_and_adjust(&mut self, analyze_time: TimeTicks) {
        debug_assert!(self.capture_size_throttling_mode == ThrottlingMode::Active);

        let decreased_area = self.analyze_for_decreased_area(analyze_time);
        if decreased_area > 0 {
            self.resolution_chooser
                .set_target_frame_area(decreased_area);
            if let Some(emit) = &self.emit_log_message_cb {
                emit(&format!(
                    "VFC: CaptureOracle - Decreasing resolution. \
                     buffer_utilization_: {:.6} \
                     estimated_cappable_area: {:.6} \
                     capture_size: {} ",
                    self.buffer_pool_utilization.current(),
                    self.estimated_capable_area.current(),
                    self.capture_size
                ));
            }
            return;
        }

        let increased_area = self.analyze_for_increased_area(analyze_time);
        if increased_area > 0 {
            self.resolution_chooser
                .set_target_frame_area(increased_area);
            return;
        }

        // Cancel the effect of an earlier call: conditions may have changed,
        // so no change is committed.
        self.resolution_chooser
            .set_target_frame_area(area_or_max(&self.capture_size));
    }

    /// Returns the area that the capture size should decrease to, or -1.
    fn analyze_for_decreased_area(&mut self, analyze_time: TimeTicks) -> i32 {
        let current_area = area_or_max(&self.capture_size);
        debug_assert!(current_area > 0);

        // Translate the recent buffer pool utilization into a capable area,
        // for comparison with the current area.
        let buffer_capable_area = if self
            .has_sufficient_recent_feedback_for(BufferOrArea::Buffer, analyze_time)
            && self.buffer_pool_utilization.current() > 1.0
        {
            (f64::from(current_area) / self.buffer_pool_utilization.current()) as i32
        } else {
            current_area
        };

        let consumer_capable_area =
            if self.has_sufficient_recent_feedback_for(BufferOrArea::Area, analyze_time) {
                saturated_cast_i32(self.estimated_capable_area.current())
            } else {
                current_area
            };

        // If either capable area is below the current area, decrease the
        // capture area by at least one step.
        let mut decreased_area = -1;
        let capable_area = buffer_capable_area.min(consumer_capable_area);
        if capable_area < current_area {
            let one_step_down = self
                .resolution_chooser
                .find_smaller_frame_size(current_area, 1)
                .get_area()
                .unwrap_or(i32::MAX);
            decreased_area = capable_area.min(one_step_down);
            self.start_time_of_underutilization = TimeTicks::default();
        }
        decreased_area
    }

    /// Returns the area that the capture size should increase to, or -1.
    fn analyze_for_increased_area(&mut self, analyze_time: TimeTicks) -> i32 {
        // One step up from the current capture size.
        let current_area = area_or_max(&self.capture_size);
        let increased_area = self
            .resolution_chooser
            .find_larger_frame_size(current_area, 1)
            .get_area()
            .unwrap_or(i32::MAX);
        if increased_area <= current_area {
            return -1;
        }

        // The buffer pool must be able to handle the increase.
        if !self.has_sufficient_recent_feedback_for(BufferOrArea::Buffer, analyze_time) {
            return -1;
        }
        if self.buffer_pool_utilization.current() > 0.0 {
            let buffer_capable_area = saturated_cast_i32(
                f64::from(current_area) / self.buffer_pool_utilization.current(),
            );
            if buffer_capable_area < increased_area {
                self.start_time_of_underutilization = TimeTicks::default();
                return -1; // The buffer pool is not under-utilized.
            }
        }

        // The consumer must be able to handle the increase.
        if self.has_sufficient_recent_feedback_for(BufferOrArea::Area, analyze_time) {
            if self.estimated_capable_area.current() < f64::from(increased_area) {
                self.start_time_of_underutilization = TimeTicks::default();
                return -1; // The consumer is not under-utilized.
            }
        } else if self.estimated_capable_area.update_time()
            == self.estimated_capable_area.reset_time()
        {
            // The consumer gives no feedback, so its capability is not
            // considered.
        } else {
            // The consumer gives feedback, but not recently. Do not increase,
            // in case it has stalled.
            return -1;
        }

        // The system is under-utilized now. Start the timer if it was not
        // under-utilized at the last analysis.
        if self.start_time_of_underutilization.is_null() {
            self.start_time_of_underutilization = analyze_time;
        }

        // An under-utilization that starts soon after a source size change
        // permits an immediate increase, to reach the ideal size quickly.
        if self.start_time_of_underutilization - self.source_size_change_time
            <= self.get_exploration_period_after_source_size_change()
        {
            return increased_area;
        }

        // While content animates, require a proving period of contiguous
        // under-utilization before the increase.
        if analyze_time - self.last_time_animation_was_detected
            < DEBOUNCING_PERIOD_FOR_ANIMATED_CONTENT
        {
            if analyze_time - self.start_time_of_underutilization
                < PROVING_PERIOD_FOR_ANIMATED_CONTENT
            {
                // The proving period is not over yet.
                return -1;
            }
            // The proving period is over: increase, and restart the period.
            self.start_time_of_underutilization = TimeTicks::default();
            return increased_area;
        }

        // Content does not animate, so increase at once: frame drops are not a
        // concern here.
        increased_area
    }

    fn get_exploration_period_after_source_size_change(&self) -> TimeDelta {
        self.min_size_change_period.mul(3)
    }

    fn has_sufficient_recent_feedback_for(&self, which: BufferOrArea, now: TimeTicks) -> bool {
        let accumulator = match which {
            BufferOrArea::Buffer => &self.buffer_pool_utilization,
            BufferOrArea::Area => &self.estimated_capable_area,
        };
        let amount_of_history = accumulator.update_time() - accumulator.reset_time();
        amount_of_history >= self.min_size_change_period
            && now - accumulator.update_time() <= MAX_TIME_SINCE_LAST_FEEDBACK_UPDATE
    }
}

/// Selects one of the two feedback accumulators of the oracle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BufferOrArea {
    Buffer,
    Area,
}

/// The index of `frame_number` in the ring of frame timestamps.
fn ring_index(frame_number: i32) -> usize {
    usize::try_from(frame_number.rem_euclid(MAX_FRAME_TIMESTAMPS as i32)).unwrap_or(0)
}

/// `FractionFromExpectedFrameRate`: how far `delta` is from the frame period of
/// `frame_rate` frames per second, as a fraction of that period. Its only
/// caller is the `VLOG(3)` line, which is not ported.
pub fn fraction_from_expected_frame_rate(delta: TimeDelta, frame_rate: i32) -> f64 {
    debug_assert!(frame_rate > 0);
    // `base::Seconds(1) / frame_rate` truncates to whole microseconds.
    let expected_delta = TimeDelta::from_secs(1).div_int(i64::from(frame_rate));
    let difference = delta - expected_delta;
    difference.in_micros() as f64 / expected_delta.in_micros() as f64
}

/// The next-higher time: `base::TimeTicks + base::Microseconds(1)`.
fn just_after(t: TimeTicks) -> TimeTicks {
    t + TimeDelta::from_micros(1)
}

/// `base::Hertz(double)` for a positive frequency, in single precision as in
/// the C++ for a float argument.
fn hertz(frequency: f32) -> TimeDelta {
    if frequency == 0.0 {
        return TimeDelta::MAX;
    }
    TimeDelta::from_micros((1_000_000f32 / frequency) as i64)
}

/// `base::saturated_cast<int>`: truncates and limits to the range of `i32`,
/// and maps NaN to zero.
fn saturated_cast_i32(value: f64) -> i32 {
    value as i32
}

/// The area of `size`, or the largest `i32` when the area overflows.
fn area_or_max(size: &Size) -> i32 {
    size.get_area().unwrap_or(i32::MAX)
}

#[cfg(test)]
#[path = "video_capture_oracle_tests.rs"]
mod tests;
