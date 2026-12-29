// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/video_renderer_algorithm.h` and
//! `video_renderer_algorithm.cc`.
//!
//! [`VideoRendererAlgorithm`] keeps a queue of decoded frames, and chooses the
//! frame to show for each render interval. It uses the cadence of the frames
//! when there is one (from `VideoCadenceEstimator`), then the frame that covers
//! most of the interval, and then the frame with the least drift.
//!
//! Differences from the C++: the `VideoFrame` metadata is set while the frame
//! is enqueued, so [`VideoRendererAlgorithm::enqueue_frame`] takes the frame by
//! value, and [`VideoRendererAlgorithm::render`] returns an `Rc` to it. Debug
//! logs (`DVLOG`) are not written. The C++ optional `Render` output parameter
//! and `Reset` argument are `Option<&mut usize>` and [`ResetFlag`].

use crate::moving_window::MovingAverageDeviation;
use crate::time_util::{
    int_div, is_positive, is_zero, magnitude, microseconds, milliseconds, mul_f64, seconds,
    ticks_difference,
};
use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s10::video_renderer::WallClockTimeCb;
use media_base_s6::media_log::MediaLog;
use media_base_s7::video_frame::VideoFrame;
use sql_s2::video_cadence_estimator::VideoCadenceEstimator;
use std::collections::VecDeque;
use std::rc::Rc;

/// `kMovingAverageSamples`: the number of frames stored for moving average
/// calculations. Chosen after experimenting with playback of local media and
/// YouTube clips.
pub const MOVING_AVERAGE_SAMPLES: usize = 32;

/// `kMaxOutOfOrderFrameLogs`.
const MAX_OUT_OF_ORDER_FRAME_LOGS: i32 = 10;

/// `VideoRendererAlgorithm::kMinimumAcceptableTimeBetweenGlitchesSecs`: 8
/// seconds. It allows 29.9fps and 59.94fps in 60Hz, and the reverse.
const MINIMUM_ACCEPTABLE_TIME_BETWEEN_GLITCHES_SECS: i64 = 8;

/// `ResetFlag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetFlag {
    /// Everything is reset.
    Everything,
    /// The predictors for the start time of the next frame are kept.
    PreserveNextFrameEstimates,
}

/// `VideoRendererAlgorithm::ReadyFrame`: a frame in the queue with its timing
/// and render counts.
#[derive(Clone)]
struct ReadyFrame {
    frame: Rc<VideoFrame>,
    /// Only available after `update_frame_statistics` has run.
    start_time: TimeTicks,
    /// Only available after there is more than one frame.
    end_time: TimeTicks,
    /// True if this frame's end time is based on the average frame duration
    /// and not on the time of the next frame.
    has_estimated_end_time: bool,
    ideal_render_count: i32,
    render_count: i32,
    drop_count: i32,
}

impl ReadyFrame {
    /// `ReadyFrame(frame)`.
    fn new(frame: Rc<VideoFrame>) -> Self {
        Self {
            frame,
            start_time: TimeTicks::default(),
            end_time: TimeTicks::default(),
            has_estimated_end_time: true,
            ideal_render_count: 0,
            render_count: 0,
            drop_count: 0,
        }
    }
}

/// `media::VideoRendererAlgorithm`.
pub struct VideoRendererAlgorithm {
    media_log: Option<MediaLog>,
    out_of_order_frame_logs: i32,

    /// Queue of incoming frames waiting for rendering.
    frame_queue: VecDeque<ReadyFrame>,

    /// Handles cadence detection and frame cadence assignments.
    cadence_estimator: VideoCadenceEstimator,

    /// Indicates if any calls to `render` have successfully yielded a frame.
    have_rendered_frames: bool,

    /// Converts media timestamps into wall clock timestamps.
    wall_clock_time_cb: WallClockTimeCb,

    /// The last `deadline_min` and `deadline_max` given to `render`.
    last_deadline_min: TimeTicks,
    last_deadline_max: TimeTicks,

    /// The average of the actual interval between `deadline_min` values, the
    /// last declared interval, and whether the average overrides the declared
    /// interval.
    render_interval_calculator: MovingAverageDeviation,
    last_declared_interval: TimeDelta,
    using_avg_render_interval: bool,

    /// The average of the wall clock duration of the frames in the queue.
    frame_duration_calculator: MovingAverageDeviation,
    average_frame_duration: TimeDelta,

    /// The length of the last deadline interval given to `render`.
    render_interval: TimeDelta,

    /// The maximum acceptable drift before a frame can no longer be considered
    /// for rendering within a given interval.
    max_acceptable_drift: TimeDelta,

    /// True if the last call to `render` had a rendering glitch.
    last_render_had_glitch: bool,

    /// For testing: when true, the algorithm never drops frames for display.
    frame_dropping_disabled: bool,

    /// Frames dropped during enqueue when identical timestamps are added.
    /// Callers are told about these during `render`.
    frames_dropped_during_enqueue: usize,

    /// True until the first frame has reached its presentation time.
    first_frame: bool,

    /// The frame number of the last rendered frame, incremented for every frame
    /// rendered, dropped or expired since the last rendered frame.
    cadence_frame_counter: u64,

    /// True if time was moving at the last `update_frame_statistics`, or was
    /// set with `set_time_stopped`.
    was_time_moving: bool,

    /// The number of effective frames in the queue.
    effective_frames_queued: usize,
}

impl VideoRendererAlgorithm {
    /// `VideoRendererAlgorithm(wall_clock_time_cb, media_log)`.
    pub fn new(wall_clock_time_cb: WallClockTimeCb, media_log: Option<&MediaLog>) -> Self {
        let mut algorithm = Self {
            media_log: MediaLog::clone_safely(media_log),
            out_of_order_frame_logs: 0,
            frame_queue: VecDeque::new(),
            cadence_estimator: VideoCadenceEstimator::new(seconds(
                MINIMUM_ACCEPTABLE_TIME_BETWEEN_GLITCHES_SECS as f64,
            )),
            have_rendered_frames: false,
            wall_clock_time_cb,
            last_deadline_min: TimeTicks::default(),
            last_deadline_max: TimeTicks::default(),
            render_interval_calculator: MovingAverageDeviation::new(MOVING_AVERAGE_SAMPLES),
            last_declared_interval: TimeDelta::ZERO,
            using_avg_render_interval: false,
            frame_duration_calculator: MovingAverageDeviation::new(MOVING_AVERAGE_SAMPLES),
            average_frame_duration: TimeDelta::ZERO,
            render_interval: TimeDelta::ZERO,
            max_acceptable_drift: TimeDelta::ZERO,
            last_render_had_glitch: false,
            frame_dropping_disabled: false,
            frames_dropped_during_enqueue: 0,
            first_frame: false,
            cadence_frame_counter: 0,
            was_time_moving: false,
            effective_frames_queued: 0,
        };
        algorithm.reset(ResetFlag::Everything);
        algorithm
    }

    /// `Render(deadline_min, deadline_max, frames_dropped)`: chooses the best
    /// frame for the interval `[deadline_min, deadline_max]`. If
    /// `frames_dropped` is given, it is set to the number of frames that were
    /// removed without ever being returned, since they are too late to render.
    /// Returns `None` if the queue is empty.
    pub fn render(
        &mut self,
        deadline_min: TimeTicks,
        deadline_max: TimeTicks,
        mut frames_dropped: Option<&mut usize>,
    ) -> Option<Rc<VideoFrame>> {
        debug_assert!(deadline_min <= deadline_max);
        if self.frame_queue.is_empty() {
            return None;
        }

        if let Some(dropped) = frames_dropped.as_mut() {
            **dropped = self.frames_dropped_during_enqueue;
        }
        self.frames_dropped_during_enqueue = 0;
        self.have_rendered_frames = true;

        // Step 1: Update the current render interval for the subroutines.
        self.render_interval = deadline_max - deadline_min;

        // Step 2: If intervals were skipped since the last call to `render`,
        // assume the last frame was rendered during them.
        self.account_for_missed_intervals(deadline_min);
        let deadline_max = deadline_min + self.render_interval;

        // Step 3: Update the wall clock timestamps and the frame duration
        // estimates for all frames in the queue.
        self.update_frame_statistics();

        let have_known_duration = is_positive(self.average_frame_duration);
        if !self.was_time_moving || !have_known_duration || is_zero(self.render_interval) {
            if let Some(front) = self.frame_queue.front_mut() {
                front.render_count += 1;
            }
            // If time stops, reset the `first_frame` marker.
            if !self.was_time_moving {
                self.first_frame = true;
                self.last_deadline_min = TimeTicks::default();
                self.last_declared_interval = TimeDelta::ZERO;
                self.render_interval_calculator.reset();
                self.using_avg_render_interval = false;
            }
            self.update_effective_frames_queued();
            return self.frame_queue.front().map(|f| Rc::clone(&f.frame));
        }

        self.last_deadline_min = deadline_min;
        self.last_deadline_max = deadline_max;

        // Step 4: Attempt to find the best frame by cadence.
        let cadence_frame = self.find_best_frame_by_cadence();
        let mut frame_to_render = cadence_frame;
        let mut selected_frame_drift = TimeDelta::ZERO;
        if let Some(index) = cadence_frame {
            selected_frame_drift = self.calculate_absolute_drift_for_frame(deadline_min, index);
        }

        // Step 5: If no frame was found by cadence, or the selected frame has
        // too much drift, find the best frame by coverage of the deadline.
        if frame_to_render.is_none() || selected_frame_drift > self.max_acceptable_drift {
            let (best_by_coverage, second_best_by_coverage) =
                self.find_best_frame_by_coverage(deadline_min, deadline_max);

            // If the frame was selected by cadence and only the drift is too
            // large, use the second best by coverage if it has less drift.
            let use_second_best = frame_to_render == best_by_coverage
                && second_best_by_coverage.is_some_and(|second| {
                    self.calculate_absolute_drift_for_frame(deadline_min, second)
                        <= selected_frame_drift
                });
            frame_to_render = if use_second_best {
                second_best_by_coverage
            } else {
                best_by_coverage
            };

            if let Some(index) = frame_to_render {
                selected_frame_drift = self.calculate_absolute_drift_for_frame(deadline_min, index);
            }
        }

        // Step 6: If still no frame was found, or its drift is too large, choose
        // the frame with the least drift from the deadline.
        if frame_to_render.is_none() || selected_frame_drift > self.max_acceptable_drift {
            let (best_by_drift, drift) = self.find_best_frame_by_drift(deadline_min);
            frame_to_render = best_by_drift;
            selected_frame_drift = drift;
        }

        let mut frame_to_render = frame_to_render?;

        let ignored_cadence_frame = cadence_frame.is_some_and(|cadence| cadence != frame_to_render);

        self.last_render_had_glitch = selected_frame_drift > self.max_acceptable_drift;

        // Note a frame that had poor cadence.
        if self.cadence_estimator.has_cadence() {
            let glitch = match self.frame_queue.front() {
                Some(last_frame_info) => {
                    if frame_to_render != 0
                        && last_frame_info.render_count < last_frame_info.ideal_render_count
                    {
                        true
                    } else {
                        frame_to_render == 0
                            && last_frame_info.render_count >= last_frame_info.ideal_render_count
                    }
                }
                None => false,
            };
            if glitch {
                self.last_render_had_glitch = true;
            }
        }

        // Step 7: Drop the frames before the frame to render. A frame that was
        // never rendered is reported as dropped, unless the cadence expected
        // it to be skipped.
        if frame_to_render > 0 {
            if let Some(dropped) = frames_dropped.as_mut() {
                for index in 0..frame_to_render {
                    let (render_count, drop_count, ideal_render_count) =
                        match self.frame_queue.get(index) {
                            Some(frame) => (
                                frame.render_count,
                                frame.drop_count,
                                frame.ideal_render_count,
                            ),
                            None => break,
                        };
                    // If a frame was ever rendered, it is not dropped.
                    if render_count != drop_count {
                        continue;
                    }
                    // If the frame was never expected to be rendered, it is not
                    // dropped.
                    if self.cadence_estimator.has_cadence() && ideal_render_count == 0 {
                        continue;
                    }
                    // With frame dropping disabled, the algorithm returns the
                    // earliest unrendered frame.
                    if self.frame_dropping_disabled {
                        frame_to_render = index;
                        break;
                    }
                    **dropped += 1;
                    if !self.cadence_estimator.has_cadence() || ideal_render_count != 0 {
                        self.last_render_had_glitch = true;
                    }
                }
            }

            // The frame counter moves past all the frames removed after the
            // last rendered frame.
            self.cadence_frame_counter = self
                .cadence_frame_counter
                .wrapping_add(frame_to_render as u64);
            let removed = frame_to_render.min(self.frame_queue.len());
            self.frame_queue.drain(..removed);
        }

        // Step 8: The frame selection passed. Count the frame as rendered.
        if self.first_frame && frame_to_render > 0 {
            self.first_frame = false;
        }
        if let Some(front) = self.frame_queue.front_mut() {
            front.render_count += 1;
        }

        // Once a glitch breaks the cadence sequence, restart the sequence from
        // the selected frame.
        if ignored_cadence_frame {
            self.cadence_frame_counter = 0;
            self.update_cadence_for_frames();
        }

        self.update_effective_frames_queued();
        self.frame_queue.front().map(|f| Rc::clone(&f.frame))
    }

    /// `RemoveExpiredFrames(deadline)`: removes the frames that are too far
    /// before `deadline` to be rendered. At least one frame always remains.
    /// Returns the number of frames removed that were never rendered.
    pub fn remove_expired_frames(&mut self, deadline: TimeTicks) -> usize {
        // Update `last_deadline_max` if it is no longer accurate. Otherwise the
        // effective frames may never expire the last frame.
        if deadline > self.last_deadline_max {
            self.last_deadline_min = TimeTicks::default();
            self.last_deadline_max = deadline;
        }

        if self.frame_queue.is_empty() {
            return 0;
        }

        // Correct any estimates that were set during `enqueue_frame`.
        self.update_frame_statistics();
        self.update_effective_frames_queued();

        // The last frame is always kept, so with one frame nothing expires.
        if self.frame_queue.len() == 1 {
            return 0;
        }

        // Expire everything before the first good frame, or everything but the
        // last frame if there is no good frame.
        let frames_to_expire = match self.find_first_good_frame() {
            None => self.frame_queue.len() - 1,
            Some(index) => index,
        };
        if frames_to_expire == 0 {
            return 0;
        }

        let mut frames_dropped_without_rendering = 0;
        for frame in self.frame_queue.iter().take(frames_to_expire) {
            // Frames intentionally dropped by the cadence are not counted.
            if frame.render_count == frame.drop_count
                && (!self.cadence_estimator.has_cadence() || frame.ideal_render_count != 0)
            {
                frames_dropped_without_rendering += 1;
            }
        }

        self.cadence_frame_counter = self
            .cadence_frame_counter
            .wrapping_add(frames_to_expire as u64);
        self.frame_queue.drain(..frames_to_expire);
        frames_dropped_without_rendering
    }

    /// `OnLastFrameDropped()`: the last frame given by `render` was never
    /// rendered. Call this before the next `render`.
    pub fn on_last_frame_dropped(&mut self) {
        // The algorithm may have been reset between ticks of the compositor, so
        // invalid notifications are discarded.
        if !self.have_rendered_frames {
            return;
        }
        let Some(frame) = self.frame_queue.front_mut() else {
            return;
        };
        // Expired frames may have a render count of zero.
        if frame.render_count == 0 {
            return;
        }
        frame.drop_count += 1;
        debug_assert!(frame.drop_count <= frame.render_count);
        self.update_effective_frames_queued();
    }

    /// `Reset(reset_flag)`: removes all frames and clears the predictors. With
    /// [`ResetFlag::PreserveNextFrameEstimates`], the predictors for the next
    /// frame are kept.
    pub fn reset(&mut self, reset_flag: ResetFlag) {
        self.out_of_order_frame_logs = 0;
        self.frames_dropped_during_enqueue = 0;
        self.have_rendered_frames = false;
        self.last_render_had_glitch = false;
        self.render_interval = TimeDelta::ZERO;
        self.frame_queue.clear();
        self.cadence_estimator.reset();

        if reset_flag != ResetFlag::PreserveNextFrameEstimates {
            self.average_frame_duration = TimeDelta::ZERO;
            self.last_deadline_min = TimeTicks::default();
            self.last_deadline_max = TimeTicks::default();
            self.last_declared_interval = TimeDelta::ZERO;
            self.render_interval_calculator.reset();
            self.using_avg_render_interval = false;
            self.frame_duration_calculator.reset();
        }

        self.first_frame = true;
        self.effective_frames_queued = 0;
        self.cadence_frame_counter = 0;
        self.was_time_moving = false;

        // ATSC IS/191 recommends 15ms of maximum acceptable drift before there
        // are enough frames to base the maximum on the frame duration.
        self.max_acceptable_drift = milliseconds(15);
    }

    /// `effective_frames_queued()`: the number of frames that could still be
    /// rendered, as of the last update.
    pub fn effective_frames_queued(&self) -> usize {
        self.effective_frames_queued
    }

    /// `set_time_stopped()`: tells the algorithm that `render` calls were
    /// suspended for a known reason, which is not counted against future frames.
    pub fn set_time_stopped(&mut self) {
        self.was_time_moving = false;
    }

    /// `disable_frame_dropping()`, for tests: the algorithm never drops frames,
    /// and returns every frame for display at least once.
    pub fn disable_frame_dropping(&mut self) {
        self.frame_dropping_disabled = true;
    }

    /// `frames_queued()`: the frames in the queue.
    pub fn frames_queued(&self) -> usize {
        self.frame_queue.len()
    }

    /// `average_frame_duration()`: the average wall clock duration of the frames.
    pub fn average_frame_duration(&self) -> TimeDelta {
        self.average_frame_duration
    }

    /// `last_frame_end_time()`: the end time of the last frame, or the default
    /// time if the queue is empty.
    pub fn last_frame_end_time(&self) -> TimeTicks {
        self.frame_queue
            .back()
            .map_or_else(TimeTicks::default, |f| f.end_time)
    }

    /// `last_frame()`: the last frame in the queue, if there is one.
    pub fn last_frame(&self) -> Option<&VideoFrame> {
        self.frame_queue.back().map(|f| f.frame.as_ref())
    }

    /// `render_interval()`: the length of the last render interval.
    pub fn render_interval(&self) -> TimeDelta {
        self.render_interval
    }

    /// `GetMemoryUsage()`: an estimate of the memory used by the frames.
    pub fn get_memory_usage(&self) -> i64 {
        let mut allocation_size: i64 = 0;
        for ready_frame in &self.frame_queue {
            let size = VideoFrame::allocation_size(
                ready_frame.frame.format(),
                ready_frame.frame.coded_size(),
            );
            allocation_size =
                allocation_size.saturating_add(i64::try_from(size).unwrap_or(i64::MAX));
        }
        allocation_size
    }

    /// `EnqueueFrame(frame)`: adds a frame for consideration by `render`.
    /// Frames with out of order timestamps are sorted. Frames before the last
    /// rendered frame, and frames less than a millisecond from another frame,
    /// are dropped and counted as dropped during enqueue.
    ///
    /// The frame must not be an end of stream frame.
    pub fn enqueue_frame(&mut self, mut frame: VideoFrame) {
        debug_assert!(!frame.metadata().end_of_stream);

        // Not every frame has a duration. For example, WebRTC frames have none.
        let metadata_frame_duration = frame.metadata().frame_duration.unwrap_or(TimeDelta::ZERO);

        let timestamp = frame.timestamp();

        // The position of the new frame: the first frame that is not before it.
        let new_frame_index = self
            .frame_queue
            .partition_point(|queued| queued.frame.timestamp() < timestamp);

        // Drop any frame inserted before or at the last rendered frame, once a
        // frame has been rendered.
        if new_frame_index == 0 && self.have_rendered_frames {
            if let Some(log) = self.media_log.as_ref() {
                let last_rendered = self.frame_queue.front().map(|f| f.frame.timestamp());
                media_base_s6::limited_media_log!(
                    Info,
                    log,
                    self.out_of_order_frame_logs,
                    MAX_OUT_OF_ORDER_FRAME_LOGS,
                    "Dropping frame with timestamp {}us, which is earlier than the last rendered frame ({}us).",
                    timestamp.in_micros(),
                    last_rendered.map_or(0, |t| t.in_micros())
                );
            }
            self.frames_dropped_during_enqueue += 1;
            return;
        }

        // Drop any frame less than a millisecond from its neighbours in media
        // time, even one with the same timestamp as a queued frame. That is a
        // limit of 1000 frames per second.
        let next_gap = match self.frame_queue.get(new_frame_index) {
            Some(next) => next.frame.timestamp() - timestamp,
            None => TimeDelta::MAX,
        };
        let previous_gap = match new_frame_index
            .checked_sub(1)
            .and_then(|index| self.frame_queue.get(index))
        {
            Some(previous) => timestamp - previous.frame.timestamp(),
            None => TimeDelta::MAX,
        };
        let delta = next_gap.min(previous_gap);
        if delta < milliseconds(1) {
            self.frames_dropped_during_enqueue += 1;
            return;
        }

        // Compute an accurate start time, and an estimated end time when
        // possible, so that `effective_frames_queued` is close right away.
        let mut media_timestamps = vec![timestamp];
        // Without enough frames to estimate the duration from the end times,
        // convert the metadata duration to wall clock time.
        if self.frame_duration_calculator.count() == 0 && is_positive(metadata_frame_duration) {
            media_timestamps.push(timestamp + metadata_frame_duration);
        }

        let mut wall_clock_times = Vec::new();
        let mut wallclock_duration = TimeDelta::ZERO;
        (self.wall_clock_time_cb)(&media_timestamps, &mut wall_clock_times);

        let ready_frame_start = wall_clock_times.first().copied().unwrap_or_default();
        let mut ready_frame_end = TimeTicks::default();
        if self.frame_duration_calculator.count() > 0 {
            ready_frame_end = ready_frame_start + self.average_frame_duration;
            wallclock_duration = self.average_frame_duration;
        } else if let Some(&end) = wall_clock_times.get(1) {
            ready_frame_end = end;
            wallclock_duration = ticks_difference(end, ready_frame_start);
        }
        frame.metadata_mut().wallclock_frame_duration = Some(wallclock_duration);

        // Out of order timestamps are rare, see http://crbug.com/386551.
        if new_frame_index < self.frame_queue.len() {
            if let Some(log) = self.media_log.as_ref() {
                media_base_s6::limited_media_log!(
                    Info,
                    log,
                    self.out_of_order_frame_logs,
                    MAX_OUT_OF_ORDER_FRAME_LOGS,
                    "Decoded frame with timestamp {}us is out of order.",
                    timestamp.in_micros()
                );
            }
        }

        let mut ready_frame = ReadyFrame::new(Rc::new(frame));
        ready_frame.start_time = ready_frame_start;
        ready_frame.end_time = ready_frame_end;
        self.frame_queue.insert(new_frame_index, ready_frame);

        // Project the cadence to include the new frame. These estimates are
        // only exact after the next `render`, and they keep
        // `effective_frames_queued` close.
        if self.cadence_estimator.has_cadence() {
            self.update_cadence_for_frames();
        }
        self.update_effective_frames_queued();
    }

    /// `AccountForMissedIntervals(deadline_min, deadline_max)`. The C++ does
    /// not use `deadline_max`, so it is not passed here.
    fn account_for_missed_intervals(&mut self, deadline_min: TimeTicks) {
        if self.last_deadline_max.is_null()
            || !self.have_rendered_frames
            || !self.was_time_moving
            || is_zero(self.render_interval)
        {
            if !is_zero(self.render_interval) {
                self.last_declared_interval = self.render_interval;
            }
            return;
        }

        debug_assert!(self.render_interval > TimeDelta::ZERO);
        let min_render_interval_difference = microseconds(100);

        // If the declared interval itself changed, for example with the display
        // refresh rate, the samples of the old rate are stale.
        let declared_interval_changed =
            magnitude(self.render_interval - self.last_declared_interval)
                > min_render_interval_difference;
        if declared_interval_changed {
            self.last_declared_interval = self.render_interval;
            self.render_interval_calculator.reset();
            self.using_avg_render_interval = false;
        }

        let current_interval = if self.using_avg_render_interval {
            self.render_interval_calculator.mean()
        } else {
            self.render_interval
        };

        let render_cycle_count = if deadline_min > self.last_deadline_max {
            int_div(deadline_min - self.last_deadline_max, current_interval)
        } else {
            0
        };

        // If no intervals were missed and the declared interval did not change,
        // record the actual interval between `render` calls. Otherwise skip the
        // sample, so the moving average is not skewed.
        if !declared_interval_changed
            && render_cycle_count == 0
            && !self.last_deadline_min.is_null()
            && deadline_min > self.last_deadline_min
        {
            self.render_interval_calculator
                .add_sample(deadline_min - self.last_deadline_min);
        }

        // If the actual cadence of `render` calls systematically differs from
        // the declared interval, prefer the observed average.
        const MIN_RENDER_INTERVAL_SAMPLES: usize = 4;
        if self.render_interval_calculator.count() >= MIN_RENDER_INTERVAL_SAMPLES {
            let avg_render_interval = self.render_interval_calculator.mean();
            let deviation = self.render_interval_calculator.deviation();
            let diff = magnitude(avg_render_interval - self.render_interval);

            // Normal VSync jitter keeps single intervals near the declared one.
            // Over four or more samples, a difference above 0.6 times the
            // deviation (and at least 100us) means the cadence is really
            // different, so the observed average is used. It switches back only
            // below half of the threshold, so it does not flip-flop.
            let threshold = std::cmp::max(mul_f64(deviation, 0.6), min_render_interval_difference);
            if diff > threshold {
                self.using_avg_render_interval = true;
            } else if diff < mul_f64(threshold, 0.5) {
                self.using_avg_render_interval = false;
            }

            if self.using_avg_render_interval {
                self.render_interval = avg_render_interval;
            }
        }

        // In the ideal case this is zero.
        if render_cycle_count == 0 {
            return;
        }

        // The render count is only updated if the frame was rendered at all. It
        // may not have been, if nothing was rendered yet or if the frames were
        // removed by `remove_expired_frames`.
        let Some(ready_frame) = self.frame_queue.front_mut() else {
            return;
        };
        if ready_frame.render_count == 0 {
            return;
        }

        let cycles = i32::try_from(render_cycle_count).unwrap_or(i32::MAX);
        // A frame that was never rendered, only dropped, is counted as dropped
        // for each missed interval too.
        if ready_frame.render_count == ready_frame.drop_count {
            ready_frame.drop_count = ready_frame.drop_count.saturating_add(cycles);
        }
        ready_frame.render_count = ready_frame.render_count.saturating_add(cycles);
    }

    /// `UpdateFrameStatistics()`: updates the start and end times of the
    /// frames, the average frame duration and the cadence.
    fn update_frame_statistics(&mut self) {
        debug_assert!(!self.frame_queue.is_empty());
        let Some(last) = self.frame_queue.back() else {
            return;
        };

        // Figure out all the wall clock times at once.
        let mut media_timestamps: Vec<TimeDelta> = self
            .frame_queue
            .iter()
            .map(|ready_frame| ready_frame.frame.timestamp())
            .collect();

        // If available, the last frame's metadata duration estimates its end
        // time. This matters when playback ends on a long frame.
        let mut have_metadata_duration = false;
        let last_frame_duration = last
            .frame
            .metadata()
            .frame_duration
            .unwrap_or(TimeDelta::ZERO);
        if is_positive(last_frame_duration) {
            have_metadata_duration = true;
            media_timestamps.push(last.frame.timestamp() + last_frame_duration);
        }

        let mut wall_clock_times = Vec::new();
        self.was_time_moving = (self.wall_clock_time_cb)(&media_timestamps, &mut wall_clock_times);

        let frame_count = self.frame_queue.len();

        // Transfer the wall clock times into the queue. The last frame is never
        // handled in this loop, its timing is handled below.
        for index in 0..frame_count.saturating_sub(1) {
            let start = wall_clock_times.get(index).copied().unwrap_or_default();
            let end = wall_clock_times.get(index + 1).copied().unwrap_or_default();
            let Some(frame) = self.frame_queue.get_mut(index) else {
                break;
            };
            // A frame keeps an estimated end time until a later frame arrives.
            // That is when a new duration sample is taken.
            let new_sample = frame.has_estimated_end_time;
            frame.start_time = start;
            frame.end_time = end;
            frame.has_estimated_end_time = false;
            if new_sample {
                self.frame_duration_calculator.add_sample(end - start);
            }
        }

        let mut deviation = TimeDelta::ZERO;
        if self.frame_duration_calculator.count() > 0 {
            // The moving average of the last few frames.
            self.average_frame_duration = self.frame_duration_calculator.mean();
            deviation = self.frame_duration_calculator.deviation();
        }

        let wall_count = wall_clock_times.len();
        if have_metadata_duration {
            let start = wall_clock_times
                .get(wall_count.saturating_sub(2))
                .copied()
                .unwrap_or_default();
            let end = wall_clock_times
                .get(wall_count.saturating_sub(1))
                .copied()
                .unwrap_or_default();
            let Some(back) = self.frame_queue.back_mut() else {
                return;
            };
            back.start_time = start;
            back.end_time = end;
            // The metadata path is used after the first frame. The average is
            // only replaced when there are no samples, since the samples are
            // more accurate for the time on screen.
            if self.frame_duration_calculator.count() == 0 {
                let back_end = back.end_time;
                let back_start = back.start_time;
                self.average_frame_duration = ticks_difference(back_end, back_start);
                if is_zero(self.average_frame_duration) {
                    return;
                }
            }
        } else {
            let start = wall_clock_times.last().copied().unwrap_or_default();
            let Some(back) = self.frame_queue.back_mut() else {
                return;
            };
            back.start_time = start;
            // Without a later frame and without a metadata duration, the cadence
            // cannot be estimated.
            if self.frame_duration_calculator.count() == 0 {
                return;
            }
            // Update the end time of the last frame from the average.
            back.end_time = back.start_time + self.average_frame_duration;
        }

        // ITU-R BR.265 allows a drift of half a frame duration. This keeps at
        // least 16.66ms of drift, and at most 125ms, for low frame rates.
        self.max_acceptable_drift = std::cmp::Ord::clamp(
            crate::time_util::div_count(self.average_frame_duration, 2),
            seconds(1.0 / 60.0),
            seconds(1.0 / 8.0),
        );

        // Without a render interval, such as with `remove_expired_frames` before
        // any `render`, the cadence cannot be estimated.
        if is_zero(self.render_interval) {
            return;
        }

        let cadence_changed = self.cadence_estimator.update_cadence_estimate(
            self.render_interval,
            self.average_frame_duration,
            deviation,
            self.max_acceptable_drift,
        );
        if !cadence_changed {
            return;
        }
        self.cadence_frame_counter = 0;
        self.update_cadence_for_frames();
    }

    /// `UpdateCadenceForFrames()`: sets the ideal render count of each frame
    /// from the cadence, based on `cadence_frame_counter`.
    fn update_cadence_for_frames(&mut self) {
        let has_cadence = self.cadence_estimator.has_cadence();
        let counter = self.cadence_frame_counter;
        for (index, frame) in self.frame_queue.iter_mut().enumerate() {
            // It is always fine to change the ideal render count, since the
            // cadence selection still counts the current render count.
            frame.ideal_render_count = if has_cadence {
                self.cadence_estimator
                    .get_cadence_for_frame(counter.wrapping_add(index as u64))
            } else {
                0
            };
        }
    }

    /// `FindBestFrameByCadence()`: the frame to render by cadence, or `None` if
    /// there is no cadence or not enough frames for it.
    fn find_best_frame_by_cadence(&self) -> Option<usize> {
        if !self.cadence_estimator.has_cadence() {
            return None;
        }
        let current_frame = self.frame_queue.front()?;

        // A current frame below its cadence is preferred.
        if current_frame.render_count < current_frame.ideal_render_count {
            return Some(0);
        }

        // Otherwise, the next frame with a positive ideal render count.
        self.frame_queue
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, frame)| frame.ideal_render_count > 0)
            .map(|(index, _)| index)
    }

    /// `FindBestFrameByCoverage(deadline_min, deadline_max, second_best)`: the
    /// frame that covers the most of the interval, and the frame with the next
    /// most coverage. Returns `(None, None)` if no frame covers the interval.
    ///
    /// Frames with coverage within half a millisecond prefer the earlier frame.
    fn find_best_frame_by_coverage(
        &self,
        deadline_min: TimeTicks,
        deadline_max: TimeTicks,
    ) -> (Option<usize>, Option<usize>) {
        let mut best_frame_by_coverage: Option<usize> = None;
        let mut best_coverage = TimeDelta::ZERO;
        let mut coverage = vec![TimeDelta::ZERO; self.frame_queue.len()];

        for (index, frame) in self.frame_queue.iter().enumerate() {
            // Frames starting after the deadline interval have no coverage.
            if frame.start_time > deadline_max {
                break;
            }
            // The end time is clamped to the deadline.
            let end_time = std::cmp::min(deadline_max, frame.end_time);
            // Frames entirely before the interval have no coverage.
            if end_time < deadline_min {
                continue;
            }
            let duration = end_time - std::cmp::max(deadline_min, frame.start_time);
            coverage[index] = duration;
            if coverage[index] > best_coverage {
                best_frame_by_coverage = Some(index);
                best_coverage = coverage[index];
            }
        }

        // The second best is found by zeroing the best and taking the maximum.
        // A maximum keeps the first of equal values, like `std::max_element`.
        let mut second_best: Option<usize> = None;
        if let Some(best) = best_frame_by_coverage {
            coverage[best] = TimeDelta::ZERO;
            let mut max_index = 0;
            for (index, value) in coverage.iter().enumerate() {
                if coverage[max_index] < *value {
                    max_index = index;
                }
            }
            if coverage
                .get(max_index)
                .is_some_and(|value| is_positive(*value))
            {
                second_best = Some(max_index);
            }
        }

        // Coverage within half a millisecond counts as equal, so the earlier
        // frame wins. This covers 24fps in 60Hz with +/- 100us of jitter.
        let allowable_jitter = microseconds(500);
        let mut best = best_frame_by_coverage;
        let mut second = second_best;
        if let (Some(best_index), Some(second_index)) = (best, second) {
            let second_coverage = coverage.get(second_index).copied().unwrap_or_default();
            if best_index > second_index
                && magnitude(best_coverage - second_coverage) <= allowable_jitter
            {
                std::mem::swap(&mut best, &mut second);
            }
        }
        (best, second)
    }

    /// `FindBestFrameByDrift(deadline_min, selected_frame_drift)`: the frame
    /// with the least drift from `deadline_min`, and that drift. The latest
    /// frame wins a tie. Returns `None` only for an empty queue.
    fn find_best_frame_by_drift(&self, deadline_min: TimeTicks) -> (Option<usize>, TimeDelta) {
        let mut best_frame_by_drift: Option<usize> = None;
        let mut selected_frame_drift = TimeDelta::MAX;
        for index in 0..self.frame_queue.len() {
            let drift = self.calculate_absolute_drift_for_frame(deadline_min, index);
            // `<=` prefers the latest frame with the least drift.
            if drift <= selected_frame_drift {
                selected_frame_drift = drift;
                best_frame_by_drift = Some(index);
            }
        }
        (best_frame_by_drift, selected_frame_drift)
    }

    /// `CalculateAbsoluteDriftForFrame(deadline_min, frame_index)`: the drift
    /// of a frame from `deadline_min`. A frame that overlaps it has no drift.
    /// An index outside the queue has no drift either.
    fn calculate_absolute_drift_for_frame(
        &self,
        deadline_min: TimeTicks,
        frame_index: usize,
    ) -> TimeDelta {
        let Some(frame) = self.frame_queue.get(frame_index) else {
            return TimeDelta::ZERO;
        };
        // A frame before the deadline drifts by the gap to its end.
        if frame.end_time < deadline_min {
            return deadline_min - frame.end_time;
        }
        // A frame after the deadline drifts by the gap to its start.
        if frame.start_time > deadline_min {
            return frame.start_time - deadline_min;
        }
        TimeDelta::ZERO
    }

    /// `UpdateEffectiveFramesQueued()`.
    fn update_effective_frames_queued(&mut self) {
        if self.frame_queue.is_empty()
            || is_zero(self.average_frame_duration)
            || self.last_deadline_max.is_null()
        {
            self.effective_frames_queued = self.frame_queue.len();
            return;
        }

        // The lower bound is normally zero. With frame dropping disabled, it is
        // the number of frames that were not rendered yet.
        let mut min_frames_queued = 0;
        if self.frame_dropping_disabled {
            min_frames_queued = self
                .frame_queue
                .iter()
                .filter(|frame| frame.render_count == 0)
                .count();
        }

        self.effective_frames_queued = min_frames_queued.max(self.count_effective_frames_queued());
    }

    /// `FindFirstGoodFrame()`: the index of the first frame that is still
    /// usable, or `None`.
    fn find_first_good_frame(&self) -> Option<usize> {
        let minimum_start_time = if self.cadence_estimator.has_cadence() {
            self.last_deadline_max - self.max_acceptable_drift
        } else {
            self.last_deadline_max
        };
        self.frame_queue.iter().position(|frame| {
            (!self.cadence_estimator.has_cadence() || frame.render_count < frame.ideal_render_count)
                && (frame.end_time.is_null() || frame.end_time > minimum_start_time)
        })
    }

    /// `CountEffectiveFramesQueued()`: the frames that could still be rendered.
    /// Without a cadence, that is every usable frame. With a cadence, it is the
    /// usable frames with a non-zero ideal render count.
    fn count_effective_frames_queued(&self) -> usize {
        let Some(start_index) = self.find_first_good_frame() else {
            return 0;
        };
        if !self.cadence_estimator.has_cadence() {
            return self.frame_queue.len() - start_index;
        }
        self.frame_queue
            .iter()
            .skip(start_index)
            .filter(|frame| frame.ideal_render_count != 0)
            .count()
    }
}

#[cfg(test)]
#[path = "video_renderer_algorithm_tests.rs"]
mod tests;
