// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/video_renderer_algorithm_unittest.cc`.
//!
//! The C++ fixture creates frames with a `VideoFramePool`. The Rust tests
//! create them with `VideoFrame::create_frame`. The pool only reuses buffers,
//! so the rendered frames and their timing are the same.

use super::*;
use crate::time_util::{div_count, is_zero, microseconds, milliseconds, seconds};
use crate::wall_clock_time_source::WallClockTimeSource;
use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TestClock, Time};
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s6::media_util::NullMediaLogBackend;
use std::rc::Rc;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `kNoTimestamp`: `TimeDelta::Min()`.
const NO_TIMESTAMP: TimeDelta = TimeDelta::MIN;

/// Slows down `fps` the way NTSC does.
fn ntsc(fps: f64) -> f64 {
    fps / 1.001
}

/// Generates `TimeTicks` in a sequence according to a frequency.
struct TickGenerator {
    tick_count: i64,
    microseconds_per_tick: f64,
    base_time: TimeTicks,
}

impl TickGenerator {
    fn new(base_timestamp: TimeTicks, hertz: f64) -> Self {
        Self {
            tick_count: 0,
            microseconds_per_tick: 1_000_000.0 / hertz,
            base_time: base_timestamp,
        }
    }

    fn interval(&self, tick_count: i64) -> TimeDelta {
        microseconds((tick_count as f64 * self.microseconds_per_tick) as i64)
    }

    fn current(&self) -> TimeTicks {
        self.base_time + self.interval(self.tick_count)
    }

    fn step(&mut self) -> TimeTicks {
        self.step_n(1)
    }

    fn step_n(&mut self, n: i64) -> TimeTicks {
        self.tick_count += n;
        self.current()
    }

    fn reset(&mut self, base_timestamp: TimeTicks) {
        self.base_time = base_timestamp;
        self.tick_count = 0;
    }
}

/// A test clock whose ticks start at zero, as the C++ `SimpleTestTickClock`
/// does. `chromium_base::time::TestClock` starts one day in, which would put
/// every frame far from the deadlines that the tests compute from zero.
#[derive(Clone)]
struct ZeroTickClock(TestClock);

impl ZeroTickClock {
    fn advance(&self, delta: TimeDelta) {
        self.0.advance(delta);
    }
}

impl Clock for ZeroTickClock {
    fn now(&self) -> Time {
        self.0.now()
    }

    fn now_ticks(&self) -> TimeTicks {
        self.0.now_ticks() - TimeDelta::from_days(1)
    }
}

/// The C++ `VideoRendererAlgorithmTest` fixture.
struct Fixture {
    tick_clock: ZeroTickClock,
    time_source: Rc<WallClockTimeSource>,
    algorithm: VideoRendererAlgorithm,
    _media_log: MediaLog,
}

/// Creates an 8x8 I420 frame with the timestamp.
fn create_frame(timestamp: TimeDelta) -> VideoFrame {
    let natural_size = Size::new(8, 8);
    let frame = VideoFrame::create_frame(
        VideoPixelFormat::I420,
        &natural_size,
        &Rect::new(8, 8),
        &natural_size,
        timestamp,
    )
    .expect("an 8x8 I420 frame can be created");
    Rc::try_unwrap(frame).unwrap_or_else(|_| panic!("a new frame has one owner"))
}

impl Fixture {
    fn new() -> Self {
        // Start the clock at a non-zero value, since null values have special
        // meanings.
        let tick_clock = ZeroTickClock(TestClock::default());
        tick_clock.advance(microseconds(10000));
        let time_source = Rc::new(WallClockTimeSource::new(
            Rc::new(tick_clock.clone()),
            &FeatureList::default(),
        ));
        let callback_source = Rc::clone(&time_source);
        let wall_clock_time_cb: WallClockTimeCb =
            Rc::new(move |media_timestamps, wall_clock_times| {
                callback_source.get_wall_clock_times(media_timestamps, wall_clock_times)
            });
        let media_log = MediaLog::with_backend(Box::new(NullMediaLogBackend));
        let algorithm = VideoRendererAlgorithm::new(wall_clock_time_cb, Some(&media_log));
        Self {
            tick_clock,
            time_source,
            algorithm,
            _media_log: media_log,
        }
    }

    fn enqueue(&mut self, timestamp: TimeDelta) {
        self.algorithm.enqueue_frame(create_frame(timestamp));
    }

    fn min_glitch_time() -> TimeDelta {
        seconds(MINIMUM_ACCEPTABLE_TIME_BETWEEN_GLITCHES_SECS as f64)
    }

    fn max_acceptable_drift(&self) -> TimeDelta {
        self.algorithm.max_acceptable_drift
    }

    fn disable_cadence_hysteresis(&mut self) {
        self.algorithm
            .cadence_estimator
            .set_cadence_hysteresis_threshold_for_testing(TimeDelta::ZERO);
    }

    fn last_render_had_glitch(&self) -> bool {
        self.algorithm.last_render_had_glitch
    }

    fn is_using_cadence(&self) -> bool {
        self.algorithm.cadence_estimator.has_cadence()
    }

    fn is_cadence_below_one(&self) -> bool {
        if !self.is_using_cadence() {
            return false;
        }
        self.algorithm.cadence_estimator.avg_cadence_for_testing() < 1.0
    }

    fn cadence_value(&self) -> f64 {
        self.algorithm.cadence_estimator.avg_cadence_for_testing()
    }

    fn frames_queued(&self) -> usize {
        self.algorithm.frame_queue.len()
    }

    /// `GetCadence`: the cadence that is detected for the frame and display
    /// rates, as a string.
    fn get_cadence(&mut self, frame_rate: f64, display_rate: f64) -> String {
        let mut display_tg = TickGenerator::new(self.tick_clock.now_ticks(), display_rate);
        let frame_tg = TickGenerator::new(TimeTicks::default(), frame_rate);

        self.time_source.start_ticking();

        // Enqueue enough frames for cadence detection.
        let mut frames_dropped = 0;
        self.disable_cadence_hysteresis();
        self.enqueue(frame_tg.interval(0));
        self.enqueue(frame_tg.interval(1));
        assert!(self
            .render_and_step(&mut display_tg, &mut frames_dropped)
            .is_some());

        // Store the cadence before resetting the algorithm.
        let cadence = self.algorithm.cadence_estimator.get_cadence_for_testing();
        self.time_source.stop_ticking();
        self.algorithm.reset(ResetFlag::Everything);
        cadence
    }

    fn calculate_absolute_drift_for_frame(
        &self,
        deadline_min: TimeTicks,
        frame_index: usize,
    ) -> TimeDelta {
        self.algorithm
            .calculate_absolute_drift_for_frame(deadline_min, frame_index)
    }

    fn drift_of_last_render_was_within_tolerance(&self, deadline_min: TimeTicks) -> bool {
        self.calculate_absolute_drift_for_frame(deadline_min, 0)
            <= self.algorithm.max_acceptable_drift
    }

    /// `RenderAndStep`: renders the interval of `tg` and moves `tg` on.
    fn render_and_step(
        &mut self,
        tg: &mut TickGenerator,
        frames_dropped: &mut usize,
    ) -> Option<Rc<VideoFrame>> {
        let start = tg.current();
        let end = tg.step();
        self.algorithm.render(start, end, Some(frames_dropped))
    }

    fn account_for_missed_intervals(&mut self, deadline_min: TimeTicks) -> i32 {
        self.algorithm.account_for_missed_intervals(deadline_min);
        if self.frames_queued() > 0 {
            self.current_frame_display_count()
        } else {
            -1
        }
    }

    fn account_for_missed_intervals_and_step(&mut self, tg: &mut TickGenerator) -> i32 {
        let start = tg.current();
        let _end = tg.step();
        self.account_for_missed_intervals(start)
    }

    fn current_frame_drop_count(&self) -> i32 {
        assert!(self.frames_queued() > 0);
        self.algorithm
            .frame_queue
            .front()
            .map_or(0, |frame| frame.drop_count)
    }

    fn current_frame_display_count(&self) -> i32 {
        assert!(self.frames_queued() > 0);
        self.algorithm
            .frame_queue
            .front()
            .map_or(0, |frame| frame.render_count)
    }

    fn current_frame_ideal_display_count(&self) -> i32 {
        assert!(self.frames_queued() > 0);
        self.algorithm
            .frame_queue
            .front()
            .map_or(0, |frame| frame.ideal_render_count)
    }

    /// Enqueues frames from `frame_tg` until the algorithm has enough effective
    /// frames, as the C++ tests do.
    fn top_up_frames(&mut self, frame_tg: &mut TickGenerator) {
        while self.effective_frames_queued() < 3
            || frame_tg.current() - self.time_source.current_media_time() < TimeTicks::default()
        {
            let timestamp = frame_tg.current() - TimeTicks::default();
            self.enqueue(timestamp);
            frame_tg.step();
        }
    }

    /// `GetUsableFrameCount(deadline_max)`.
    fn usable_frame_count(&self, deadline_max: TimeTicks) -> usize {
        if self.is_using_cadence() {
            return self.frames_queued();
        }
        for (index, frame) in self.algorithm.frame_queue.iter().enumerate() {
            if frame.end_time > deadline_max {
                return self.frames_queued() - index;
            }
        }
        0
    }

    /// `EffectiveFramesQueued()`: the stored value must match a fresh update.
    fn effective_frames_queued(&mut self) -> usize {
        let expected_frames_queued = self.algorithm.effective_frames_queued;
        // These values should always be in sync.
        self.algorithm.update_effective_frames_queued();
        assert_eq!(
            expected_frames_queued,
            self.algorithm.effective_frames_queued
        );
        expected_frames_queued
    }
}

#[test]
fn empty() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    let mut frames_dropped = 0;
    assert_eq!(0, fixture.frames_queued());
    assert!(fixture
        .render_and_step(&mut tg, &mut frames_dropped)
        .is_none());
    assert_eq!(0, frames_dropped);
    assert_eq!(0, fixture.frames_queued());
    assert_ne!(TimeDelta::ZERO, fixture.max_acceptable_drift());
}

#[test]
fn reset() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.enqueue(tg.interval(0));
    assert_eq!(1, fixture.frames_queued());
    assert_ne!(TimeDelta::ZERO, fixture.max_acceptable_drift());

    fixture.algorithm.reset(ResetFlag::Everything);
    assert_eq!(0, fixture.frames_queued());
    assert_ne!(TimeDelta::ZERO, fixture.max_acceptable_drift());

    // Enqueue a frame and render enough that the next frame should be considered
    // ineffective.
    fixture.time_source.start_ticking();
    let mut frames_dropped = 0;
    fixture.enqueue(tg.interval(0));
    fixture.enqueue(tg.interval(1));
    let frame = fixture.render_and_step(&mut tg, &mut frames_dropped);
    let frame = frame.expect("a frame is rendered");
    assert_eq!(tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(1, fixture.effective_frames_queued());
    for _ in 0..2 {
        let frame = fixture
            .render_and_step(&mut tg, &mut frames_dropped)
            .expect("a frame is rendered");
        assert_eq!(tg.interval(1), frame.timestamp());
        assert_eq!(0, frames_dropped);
        assert_eq!(0, fixture.effective_frames_queued());
    }
    fixture.time_source.stop_ticking();

    // After a reset that keeps the estimates, the new frame is still ineffective.
    fixture
        .algorithm
        .reset(ResetFlag::PreserveNextFrameEstimates);
    fixture.enqueue(tg.interval(2));
    assert_eq!(0, fixture.effective_frames_queued());
    fixture.enqueue(tg.interval(3));
    assert_eq!(
        1,
        fixture
            .algorithm
            .remove_expired_frames(tg.current() + fixture.algorithm.average_frame_duration)
    );
}

#[test]
fn account_for_missing_intervals() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.time_source.start_ticking();

    // Disable hysteresis, since this only affects cadence based rendering.
    fixture.disable_cadence_hysteresis();

    // `render` called before any frames are present.
    assert_eq!(-1, fixture.account_for_missed_intervals_and_step(&mut tg));

    fixture.enqueue(tg.interval(0));
    fixture.enqueue(tg.interval(1));
    fixture.enqueue(tg.interval(2));
    fixture.enqueue(tg.interval(3));

    // `render` called before any frames have been rendered.
    assert_eq!(0, fixture.account_for_missed_intervals_and_step(&mut tg));

    // Render one frame, several are in the past and are dropped.
    let mut deadline_min = tg.current();
    let deadline_max = tg.step();
    let mut frames_dropped = 0;
    let frame = fixture
        .algorithm
        .render(deadline_min, deadline_max, Some(&mut frames_dropped))
        .expect("a frame is rendered");
    assert_eq!(tg.interval(2), frame.timestamp());
    assert_eq!(2, frames_dropped);
    assert_eq!(1, fixture.current_frame_display_count());

    // An interval that overlaps the previous one does nothing.
    deadline_min = deadline_min + div_count(tg.interval(1), 2);
    assert_eq!(1, fixture.account_for_missed_intervals(deadline_min));

    // Stepping by 1.5 intervals is not enough to increase the count.
    deadline_min = deadline_min + tg.interval(1);
    assert_eq!(1, fixture.account_for_missed_intervals(deadline_min));

    // After a full skipped interval, the count increases by one for each
    // skipped interval.
    tg.step();
    assert_eq!(2, fixture.account_for_missed_intervals_and_step(&mut tg));
    // Four, since [tg.current(), tg.step()] now covers two more intervals.
    assert_eq!(4, fixture.account_for_missed_intervals_and_step(&mut tg));

    // The frame is far over cadence and no good frames remain, so the last
    // frame is returned.
    let frame = fixture
        .render_and_step(&mut tg, &mut frames_dropped)
        .expect("a frame is rendered");
    assert_eq!(tg.interval(3), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(1, fixture.current_frame_display_count());

    // With the time source stopped, accounting does not count the pause.
    fixture.time_source.stop_ticking();
    let frame = fixture
        .render_and_step(&mut tg, &mut frames_dropped)
        .expect("a frame is rendered");
    assert_eq!(tg.interval(3), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(2, fixture.current_frame_display_count());

    tg.step_n(100);
    let frame = fixture
        .render_and_step(&mut tg, &mut frames_dropped)
        .expect("a frame is rendered");
    assert_eq!(tg.interval(3), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(3, fixture.current_frame_display_count());

    fixture.time_source.start_ticking();

    // The same test with `set_time_stopped()`.
    let frame = fixture
        .render_and_step(&mut tg, &mut frames_dropped)
        .expect("a frame is rendered");
    assert_eq!(tg.interval(3), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(4, fixture.current_frame_display_count());

    fixture.algorithm.set_time_stopped();
    tg.step_n(100);
    let frame = fixture
        .render_and_step(&mut tg, &mut frames_dropped)
        .expect("a frame is rendered");
    assert_eq!(tg.interval(3), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(5, fixture.current_frame_display_count());
}

/// The `frame` of a render, which the test expects to be there.
fn rendered(frame: Option<Rc<VideoFrame>>) -> Rc<VideoFrame> {
    frame.expect("a frame is rendered")
}

/// The index as the C++ tests compare it: -1 for none.
fn index_or_minus_one(index: Option<usize>) -> i64 {
    index.map_or(-1, |index| index as i64)
}

fn same_frame(a: &Rc<VideoFrame>, b: &Rc<VideoFrame>) -> bool {
    Rc::ptr_eq(a, b)
}

impl Fixture {
    /// `RunFramePumpTest`: renders with `display_tg` while keeping enough frames
    /// enqueued from `frame_tg`. `render_test_func` is called with each frame and
    /// the number of frames dropped.
    fn run_frame_pump_test(
        &mut self,
        reset: bool,
        frame_tg: &mut TickGenerator,
        display_tg: &mut TickGenerator,
        mut render_test_func: impl FnMut(&mut Fixture, Option<Rc<VideoFrame>>, usize),
    ) {
        let advance = display_tg.current() - self.tick_clock.now_ticks();
        self.tick_clock.advance(advance);
        self.time_source.start_ticking();

        let fresh_algorithm = !self.algorithm.have_rendered_frames;
        let mut last_start_timestamp = NO_TIMESTAMP;
        let mut should_use_cadence = false;
        let mut glitch_count = 0;
        let start_time = self.tick_clock.now_ticks();
        while self.tick_clock.now_ticks() - start_time < Self::min_glitch_time() {
            while self.effective_frames_queued() < 3
                || frame_tg.current() - self.time_source.current_media_time() < TimeTicks::default()
            {
                let timestamp = frame_tg.current() - TimeTicks::default();
                self.enqueue(timestamp);
                frame_tg.step();
            }

            let mut frames_dropped = 0;
            let deadline_min = display_tg.current();
            let deadline_max = display_tg.step();
            let frame =
                self.algorithm
                    .render(deadline_min, deadline_max, Some(&mut frames_dropped));
            assert_eq!(deadline_max - deadline_min, self.algorithm.render_interval);
            render_test_func(self, frame.clone(), frames_dropped);
            let advance = display_tg.current() - self.tick_clock.now_ticks();
            self.tick_clock.advance(advance);

            // `render` always returns a frame within the drift tolerance.
            assert!(self.drift_of_last_render_was_within_tolerance(deadline_min));

            // The timestamps of the frames are increasing.
            if let Some(frame) = &frame {
                if last_start_timestamp != NO_TIMESTAMP {
                    assert!(last_start_timestamp <= frame.timestamp());
                } else {
                    last_start_timestamp = frame.timestamp();
                }
            }

            // Only check some properties for fresh instances.
            if fresh_algorithm {
                let expected = frame_tg.interval(1).in_micros();
                let actual = self.algorithm.average_frame_duration.in_micros();
                assert!((expected - actual).abs() <= 1);
                if self.is_using_cadence() && self.last_render_had_glitch() {
                    glitch_count += 1;
                }
                // Once cadence starts, it never stops for the current tests.
                if self.is_using_cadence() {
                    should_use_cadence = true;
                }
                assert_eq!(self.is_using_cadence(), should_use_cadence);
            }

            // Without a cadence, or with no frames, or with a frame under cadence,
            // the sizes of the queue reports match the usable frames.
            if !self.is_using_cadence()
                || self.frames_queued() == 0
                || self.current_frame_display_count() < self.current_frame_ideal_display_count()
            {
                let usable = self.usable_frame_count(deadline_max) as i64;
                let effective = self.effective_frames_queued() as i64;
                let tolerance = if fresh_algorithm { 0 } else { 1 };
                assert!((usable - effective).abs() <= tolerance);
            } else if self.is_using_cadence() && !self.is_cadence_below_one() {
                // Without a glitch, the queue sizes differ by exactly one frame, the
                // current frame.
                if !self.last_render_had_glitch() && fresh_algorithm {
                    assert_eq!(self.frames_queued() - 1, self.effective_frames_queued());
                }
            } else if self.is_cadence_below_one() {
                // The estimate of the frames queued is off by at most one frame.
                let estimated = (self.frames_queued() as f64 * self.cadence_value()).floor() as i64;
                let effective = self.effective_frames_queued() as i64;
                assert!((effective - estimated).abs() <= 1);
            }
        }

        // With cadence, the glitch count is at most one for less than the minimum
        // glitch time.
        if fresh_algorithm && self.is_using_cadence() {
            assert!(glitch_count <= 1);
        }

        self.time_source.stop_ticking();
        if reset {
            self.algorithm.reset(ResetFlag::Everything);
            self.time_source.set_media_time(TimeDelta::ZERO);
        }
    }
}

#[test]
fn on_last_frame_dropped() {
    let mut fixture = Fixture::new();
    let frame_tg = TickGenerator::new(TimeTicks::default(), 25.0);
    let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.time_source.start_ticking();

    // Disable hysteresis, since this only affects cadence based rendering.
    fixture.disable_cadence_hysteresis();

    fixture.enqueue(frame_tg.interval(0));
    fixture.enqueue(frame_tg.interval(1));
    fixture.enqueue(frame_tg.interval(2));

    // Render one frame, several are in the past and are dropped.
    let mut frames_dropped = 0;
    let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(frame_tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);

    // The display count drops once the frame is reported as dropped.
    assert_eq!(1, fixture.current_frame_display_count());
    assert_eq!(0, fixture.current_frame_drop_count());
    fixture.algorithm.on_last_frame_dropped();
    assert_eq!(1, fixture.current_frame_display_count());
    assert_eq!(1, fixture.current_frame_drop_count());

    // Render the frame again, and then force another drop.
    let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(frame_tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(2, fixture.current_frame_display_count());
    assert_eq!(1, fixture.current_frame_drop_count());
    fixture.algorithm.on_last_frame_dropped();
    assert_eq!(2, fixture.current_frame_display_count());
    assert_eq!(2, fixture.current_frame_drop_count());

    // The next render counts this frame as dropped.
    let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(frame_tg.interval(1), frame.timestamp());
    assert_eq!(1, frames_dropped);
    assert_eq!(1, fixture.current_frame_display_count());
    assert_eq!(0, fixture.current_frame_drop_count());

    // Rendering again shows the same frame.
    let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(frame_tg.interval(1), frame.timestamp());
    assert_eq!(0, frames_dropped);

    // The drop count is less than the display count, so the frame is not counted
    // as dropped.
    assert_eq!(2, fixture.current_frame_display_count());
    assert_eq!(0, fixture.current_frame_drop_count());
    fixture.algorithm.on_last_frame_dropped();
    assert_eq!(2, fixture.current_frame_display_count());
    assert_eq!(1, fixture.current_frame_drop_count());

    // The third frame is rendered, and the previous frame is not counted as
    // dropped.
    let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(frame_tg.interval(2), frame.timestamp());
    assert_eq!(0, frames_dropped);
}

#[test]
fn on_last_frame_dropped_first_frame() {
    let mut fixture = Fixture::new();
    let frame_tg = TickGenerator::new(TimeTicks::default(), 25.0);
    let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.time_source.start_ticking();

    // Disable hysteresis, since this only affects cadence based rendering.
    fixture.disable_cadence_hysteresis();

    // Frames in the future, to simulate a first frame that is rendered many times.
    fixture.enqueue(frame_tg.interval(5));
    fixture.enqueue(frame_tg.interval(6));
    fixture.enqueue(frame_tg.interval(7));

    let mut frames_dropped = 0;
    let frame = rendered(fixture.algorithm.render(
        TimeTicks::default(),
        TimeTicks::default(),
        Some(&mut frames_dropped),
    ));
    assert_eq!(frame_tg.interval(5), frame.timestamp());
    assert_eq!(0, frames_dropped);

    // The drop count is updated once the frame is reported as dropped.
    assert_eq!(1, fixture.current_frame_display_count());
    assert_eq!(0, fixture.current_frame_drop_count());
    fixture.algorithm.on_last_frame_dropped();
    assert_eq!(1, fixture.current_frame_display_count());
    assert_eq!(1, fixture.current_frame_drop_count());

    // Render the frame and check the counts at each step.
    // The cadence is 2, minus one for the render above.
    let last_value = 2 * 5 + 2 - 1;
    for i in 0..last_value {
        let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
        assert_eq!(frame_tg.interval(5), frame.timestamp());
        assert_eq!(0, frames_dropped);
        assert_eq!(i + 2, fixture.current_frame_display_count());
        if i == 0 {
            assert_eq!(i + 1, fixture.current_frame_drop_count());
            fixture.algorithm.on_last_frame_dropped();
            assert_eq!(i + 2, fixture.current_frame_display_count());
            assert_eq!(i + 2, fixture.current_frame_drop_count());
        }
    }

    // The next frame does not pick up the overage.
    let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(frame_tg.interval(6), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(1, fixture.current_frame_display_count());
    assert_eq!(0, fixture.current_frame_drop_count());
    fixture.algorithm.on_last_frame_dropped();
    assert_eq!(1, fixture.current_frame_display_count());
    assert_eq!(1, fixture.current_frame_drop_count());

    // With time stopped, the cadence overage is not carried to the next frame.
    fixture.time_source.stop_ticking();
    for i in 0..5 {
        let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
        assert_eq!(frame_tg.interval(6), frame.timestamp());
        assert_eq!(0, frames_dropped);
        assert_eq!(i + 2, fixture.current_frame_display_count());
        assert_eq!(1, fixture.current_frame_drop_count());
    }

    fixture.time_source.start_ticking();
    let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(frame_tg.interval(7), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(1, fixture.current_frame_display_count());
    assert_eq!(0, fixture.current_frame_drop_count());
    fixture.algorithm.on_last_frame_dropped();
    assert_eq!(1, fixture.current_frame_display_count());
    assert_eq!(1, fixture.current_frame_drop_count());
}

#[test]
fn effective_frames_queued() {
    let mut fixture = Fixture::new();
    let frame_tg = TickGenerator::new(TimeTicks::default(), 50.0);
    let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 25.0);

    // Disable hysteresis, since this is tested with the frame pump tests when there
    // is no cadence.
    fixture.disable_cadence_hysteresis();
    assert_eq!(0, fixture.effective_frames_queued());

    fixture.time_source.start_ticking();
    fixture.enqueue(frame_tg.interval(0));
    assert_eq!(1, fixture.effective_frames_queued());
    fixture.enqueue(frame_tg.interval(1));
    assert_eq!(2, fixture.effective_frames_queued());
    fixture.enqueue(frame_tg.interval(2));
    assert_eq!(3, fixture.effective_frames_queued());
    fixture.enqueue(frame_tg.interval(3));
    assert_eq!(4, fixture.effective_frames_queued());
    assert_eq!(4, fixture.frames_queued());

    // Render one frame, which detects the cadence.
    let mut frames_dropped = 0;
    let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(frame_tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);

    // The fractional cadence is detected and the count decreases.
    assert!(fixture.is_using_cadence());
    assert_eq!(1, fixture.effective_frames_queued());
    assert_eq!(4, fixture.frames_queued());

    // Dropping the last rendered frame changes nothing, since it is already
    // excluded from the count when its display count is 1.
    fixture.algorithm.on_last_frame_dropped();
    assert_eq!(1, fixture.effective_frames_queued());
}

#[test]
fn effective_frames_queued_without_cadence() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 60.0);
    assert_eq!(0, fixture.effective_frames_queued());

    fixture.time_source.start_ticking();
    fixture.enqueue(tg.interval(0));
    assert_eq!(1, fixture.effective_frames_queued());
    fixture.enqueue(tg.interval(1));
    assert_eq!(2, fixture.effective_frames_queued());
    fixture.enqueue(tg.interval(2));
    assert_eq!(3, fixture.effective_frames_queued());
    fixture.enqueue(tg.interval(3));
    assert_eq!(4, fixture.effective_frames_queued());
    assert_eq!(4, fixture.frames_queued());
    assert_eq!(384, fixture.algorithm.get_memory_usage());

    // A render drops the first two frames and consumes the third.
    tg.step_n(2);
    let mut frames_dropped = 0;
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert!(!fixture.is_using_cadence());
    assert_eq!(2, frames_dropped);
    assert_eq!(tg.interval(2), frame.timestamp());
    assert_eq!(1, fixture.effective_frames_queued());
    assert_eq!(2, fixture.frames_queued());
    assert_eq!(192, fixture.algorithm.get_memory_usage());

    // One more render leaves no effective frames.
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert!(!fixture.is_using_cadence());
    assert_eq!(0, frames_dropped);
    assert_eq!(tg.interval(3), frame.timestamp());
    assert_eq!(0, fixture.effective_frames_queued());
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(96, fixture.algorithm.get_memory_usage());
}

#[test]
fn effective_frames_queued_without_frame_dropping() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.algorithm.disable_frame_dropping();
    assert_eq!(0, fixture.effective_frames_queued());

    fixture.time_source.start_ticking();
    for i in 0..3 {
        fixture.enqueue(tg.interval(i));
        assert_eq!(i as usize + 1, fixture.effective_frames_queued());
        assert_eq!(i as usize + 1, fixture.frames_queued());
    }

    // A render keeps the undropped frames effective.
    tg.step_n(2);
    let mut frames_dropped = 0;
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(2, fixture.effective_frames_queued());

    // The next frame is consumed, and the effective count decreases.
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(tg.interval(1), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(1, fixture.effective_frames_queued());
}

/// The maximum acceptable drift is updated once there are two frames.
#[test]
fn acceptable_drift_updated() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    let mut frames_dropped = 0;
    let original_drift = fixture.max_acceptable_drift();

    fixture.enqueue(tg.interval(0));
    assert_eq!(1, fixture.frames_queued());
    assert!(fixture
        .render_and_step(&mut tg, &mut frames_dropped)
        .is_some());
    assert_eq!(original_drift, fixture.max_acceptable_drift());

    // Time must be ticking to get wall clock times for the frames.
    fixture.time_source.start_ticking();
    fixture.enqueue(tg.interval(1));
    assert_eq!(2, fixture.frames_queued());
    assert!(fixture
        .render_and_step(&mut tg, &mut frames_dropped)
        .is_some());
    assert_ne!(original_drift, fixture.max_acceptable_drift());
}

/// Verifies the behaviour when time stops.
#[test]
fn time_is_stopped() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);

    // Before the first frame is rendered, the first available frame is returned.
    let mut frames_dropped = 0;
    fixture.enqueue(tg.interval(0));
    assert_eq!(1, fixture.frames_queued());
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(1, fixture.effective_frames_queued());

    // The same timestamp is returned after time starts.
    let advance = tg.interval(1);
    fixture.tick_clock.advance(advance);
    fixture.time_source.start_ticking();
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(1, fixture.effective_frames_queued());

    // The next suitable frame is returned as time advances.
    fixture.enqueue(tg.interval(1));
    assert_eq!(2, fixture.frames_queued());
    assert_eq!(2, fixture.effective_frames_queued());
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(tg.interval(1), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(0, fixture.effective_frames_queued());

    // Once time stops, no further frames are returned, even if the interval
    // matches them better.
    fixture.enqueue(tg.interval(2));
    fixture.time_source.stop_ticking();
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(tg.interval(1), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert_eq!(2, fixture.frames_queued());
    assert_eq!(1, fixture.effective_frames_queued());
}

/// Frames inserted out of order end up in the right place and are rendered in
/// timestamp order.
#[test]
fn sorted_frame_queue() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);

    // Frames handed in out of order before time ticks are sorted.
    fixture.enqueue(tg.interval(3));
    fixture.enqueue(tg.interval(2));
    assert_eq!(2, fixture.frames_queued());
    assert_eq!(2, fixture.effective_frames_queued());

    fixture.time_source.start_ticking();

    // The first render returns the earliest frame.
    let mut frames_dropped = 0;
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(0, frames_dropped);
    assert_eq!(tg.interval(2), frame.timestamp());
    assert_eq!(2, fixture.frames_queued());
    assert_eq!(2, fixture.effective_frames_queued());

    // A frame enqueued after a render is dropped during enqueue, even though it is
    // a better candidate for the interval. It is not in `frames_queued()`.
    fixture.enqueue(tg.interval(1));
    assert_eq!(2, fixture.frames_queued());
    assert_eq!(2, fixture.effective_frames_queued());

    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(1, frames_dropped);
    assert_eq!(tg.interval(2), frame.timestamp());
    assert_eq!(2, fixture.frames_queued());
    assert_eq!(2, fixture.effective_frames_queued());
}

/// Integer cadence selection for 1, 2, 3 and 4.
#[test]
fn best_frame_by_cadence() {
    let test_rates = [(60.0, 60.0), (30.0, 60.0), (25.0, 75.0), (25.0, 100.0)];
    for (frame_rate, display_rate) in test_rates {
        let mut fixture = Fixture::new();
        fixture.disable_cadence_hysteresis();
        let mut frame_tg = TickGenerator::new(TimeTicks::default(), frame_rate);
        let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), display_rate);
        let mut actual_frame_pattern = 0;
        let desired_frame_pattern = (display_rate / frame_rate) as i32;
        let mut current_frame: Option<Rc<VideoFrame>> = None;
        fixture.run_frame_pump_test(
            true,
            &mut frame_tg,
            &mut display_tg,
            |fixture, frame, frames_dropped| {
                let frame = frame.expect("a frame is rendered");
                assert_eq!(0, frames_dropped);
                // Each frame is shown for exactly its cadence pattern.
                let same = current_frame.as_ref().is_none_or(|c| same_frame(c, &frame));
                if same {
                    actual_frame_pattern += 1;
                } else {
                    assert_eq!(actual_frame_pattern, desired_frame_pattern);
                    actual_frame_pattern = 1;
                }
                current_frame = Some(frame);
                assert!(fixture.is_using_cadence());
            },
        );
    }
}

/// Frames that are over-displayed by the cadence are counted correctly.
#[test]
fn best_frame_by_cadence_overdisplayed() {
    let mut fixture = Fixture::new();
    let frame_tg = TickGenerator::new(TimeTicks::default(), 25.0);
    let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.time_source.start_ticking();
    fixture.disable_cadence_hysteresis();

    fixture.enqueue(frame_tg.interval(0));
    fixture.enqueue(frame_tg.interval(1));

    // Render until the available frames are exhausted and the last frame is
    // forced to be over-displayed.
    for i in 0..5 {
        let mut frames_dropped = 0;
        let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
        let expected = if i < 4 { i / 2 } else { 1 };
        assert_eq!(frame_tg.interval(expected), frame.timestamp());
        assert_eq!(0, frames_dropped);
        assert_eq!(2, fixture.current_frame_ideal_display_count());
    }

    // The last frame is above the cadence (2 in this case).
    assert_eq!(
        fixture.current_frame_ideal_display_count() + 1,
        fixture.current_frame_display_count()
    );

    fixture.enqueue(frame_tg.interval(2));
    fixture.enqueue(frame_tg.interval(3));

    // The next frame is still displayed once, even though the previous one was
    // displayed twice. The drift reset corrects this, see the next test.
    let mut frames_dropped = 0;
    let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(frame_tg.interval(2), frame.timestamp());
    assert_eq!(0, frames_dropped);

    // Enqueuing a new frame keeps the cadence values correct.
    fixture.enqueue(frame_tg.interval(4));
    assert_eq!(1, fixture.current_frame_display_count());
    assert_eq!(0, fixture.current_frame_drop_count());
    assert_eq!(2, fixture.current_frame_ideal_display_count());
}

#[test]
fn best_frame_by_cadence_overdisplayed_for_drift() {
    // 24.94 makes the drift expire quickly, in about 8.36 seconds.
    let mut fixture = Fixture::new();
    let mut frame_tg = TickGenerator::new(TimeTicks::default(), 24.94);
    let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.time_source.start_ticking();
    fixture.disable_cadence_hysteresis();

    let mut last_frame: Option<Rc<VideoFrame>> = None;
    let mut have_overdisplayed_frame = false;
    while !have_overdisplayed_frame {
        while fixture.effective_frames_queued() < 2 {
            let timestamp = frame_tg.current() - TimeTicks::default();
            fixture.enqueue(timestamp);
            frame_tg.step();
        }
        let mut frames_dropped = 0;
        let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
        last_frame = Some(frame);
        assert!(fixture.is_using_cadence());
        assert_eq!(0, frames_dropped);
        assert_eq!(2, fixture.current_frame_ideal_display_count());
        have_overdisplayed_frame = fixture.current_frame_display_count() > 2;
    }
    assert!(fixture.last_render_had_glitch());

    // Once the current frame is over-displayed due to drift, the next frame resumes
    // the cadence without accounting for the over-displayed frame.
    let mut frames_dropped = 0;
    let next_frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(0, frames_dropped);
    let previous = last_frame.take().expect("a frame was rendered");
    assert!(!same_frame(&previous, &next_frame));
    assert!(fixture.is_using_cadence());
    assert_eq!(2, fixture.current_frame_ideal_display_count());
    assert_eq!(1, fixture.current_frame_display_count());

    let last = next_frame;
    let next_frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(0, frames_dropped);
    assert!(same_frame(&last, &next_frame));
    assert!(fixture.is_using_cadence());
    assert_eq!(2, fixture.current_frame_ideal_display_count());
    assert_eq!(2, fixture.current_frame_display_count());
}

#[test]
fn best_frame_by_coverage() {
    let mut fixture = Fixture::new();
    let tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.time_source.start_ticking();
    fixture.enqueue(tg.interval(0));
    fixture.enqueue(tg.interval(1));
    fixture.enqueue(tg.interval(2));

    let mut deadline_min = tg.current();
    let mut deadline_max = deadline_min + tg.interval(1);
    let mut frames_dropped = 0;
    let frame = rendered(fixture.algorithm.render(
        deadline_min,
        deadline_max,
        Some(&mut frames_dropped),
    ));
    assert_eq!(tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);

    // Full overlap with one frame: no second best.
    let (best, second) = fixture
        .algorithm
        .find_best_frame_by_coverage(deadline_min, deadline_max);
    assert_eq!(0, index_or_minus_one(best));
    assert_eq!(-1, index_or_minus_one(second));

    // 49/51 coverage for frame 0 and frame 1 is within tolerance, so the earlier
    // frame is still chosen.
    deadline_min = tg.current() + div_count(tg.interval(1), 2) + microseconds(250);
    deadline_max = deadline_min + tg.interval(1);
    let (best, second) = fixture
        .algorithm
        .find_best_frame_by_coverage(deadline_min, deadline_max);
    assert_eq!(0, index_or_minus_one(best));
    assert_eq!(1, index_or_minus_one(second));

    // 48/52 coverage chooses the second frame.
    deadline_min = tg.current() + div_count(tg.interval(1), 2) + microseconds(500);
    deadline_max = deadline_min + tg.interval(1);
    let (best, second) = fixture
        .algorithm
        .find_best_frame_by_coverage(deadline_min, deadline_max);
    assert_eq!(1, index_or_minus_one(best));
    assert_eq!(0, index_or_minus_one(second));

    // Three frames overlap: the one with the most coverage is best, and the
    // earliest of the rest is second.
    deadline_min = tg.current() + div_count(tg.interval(1), 2);
    deadline_max = deadline_min + tg.interval(2);
    let (best, second) = fixture
        .algorithm
        .find_best_frame_by_coverage(deadline_min, deadline_max);
    assert_eq!(1, index_or_minus_one(best));
    assert_eq!(0, index_or_minus_one(second));

    // Coverage outside all known frames gives -1 for both.
    deadline_min = tg.current() + tg.interval(fixture.frames_queued() as i64);
    deadline_max = deadline_min + tg.interval(1);
    let (best, second) = fixture
        .algorithm
        .find_best_frame_by_coverage(deadline_min, deadline_max);
    assert_eq!(-1, index_or_minus_one(best));
    assert_eq!(-1, index_or_minus_one(second));
}

#[test]
fn best_frame_by_drift_and_drift_calculations() {
    let mut fixture = Fixture::new();
    let tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.time_source.start_ticking();
    fixture.enqueue(tg.interval(0));
    fixture.enqueue(tg.interval(1));

    let mut frames_dropped = 0;
    let frame = rendered(fixture.algorithm.render(
        tg.current(),
        tg.current() + tg.interval(1),
        Some(&mut frames_dropped),
    ));
    assert_eq!(tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);

    let zero_drift = TimeDelta::ZERO;
    let half_drift = div_count(tg.interval(1), 2);

    // Frame 0 overlaps the deadline, frame 1 is a full interval away.
    let mut deadline = tg.current();
    assert_eq!(
        zero_drift,
        fixture.calculate_absolute_drift_for_frame(deadline, 0)
    );
    assert_eq!(
        tg.interval(1),
        fixture.calculate_absolute_drift_for_frame(deadline, 1)
    );
    let (best, detected_drift) = fixture.algorithm.find_best_frame_by_drift(deadline);
    assert_eq!(0, index_or_minus_one(best));
    assert_eq!(zero_drift, detected_drift);

    // Frame 0 overlaps the deadline, frame 1 is half an interval away.
    deadline = deadline + half_drift;
    assert_eq!(
        zero_drift,
        fixture.calculate_absolute_drift_for_frame(deadline, 0)
    );
    assert_eq!(
        half_drift,
        fixture.calculate_absolute_drift_for_frame(deadline, 1)
    );
    let (best, detected_drift) = fixture.algorithm.find_best_frame_by_drift(deadline);
    assert_eq!(0, index_or_minus_one(best));
    assert_eq!(zero_drift, detected_drift);

    // Both frames overlap the deadline.
    deadline = deadline + half_drift;
    assert_eq!(
        zero_drift,
        fixture.calculate_absolute_drift_for_frame(deadline, 0)
    );
    assert_eq!(
        zero_drift,
        fixture.calculate_absolute_drift_for_frame(deadline, 1)
    );
    let (best, detected_drift) = fixture.algorithm.find_best_frame_by_drift(deadline);
    assert_eq!(1, index_or_minus_one(best));
    assert_eq!(zero_drift, detected_drift);

    // Frame 0 is half an interval away, frame 1 overlaps the deadline.
    deadline = deadline + half_drift;
    assert_eq!(
        half_drift,
        fixture.calculate_absolute_drift_for_frame(deadline, 0)
    );
    assert_eq!(
        zero_drift,
        fixture.calculate_absolute_drift_for_frame(deadline, 1)
    );
    let (best, detected_drift) = fixture.algorithm.find_best_frame_by_drift(deadline);
    assert_eq!(1, index_or_minus_one(best));
    assert_eq!(zero_drift, detected_drift);

    // Frame 0 is a full interval away, frame 1 overlaps the deadline.
    deadline = deadline + half_drift;
    assert_eq!(
        tg.interval(1),
        fixture.calculate_absolute_drift_for_frame(deadline, 0)
    );
    assert_eq!(
        zero_drift,
        fixture.calculate_absolute_drift_for_frame(deadline, 1)
    );
    let (best, detected_drift) = fixture.algorithm.find_best_frame_by_drift(deadline);
    assert_eq!(1, index_or_minus_one(best));
    assert_eq!(zero_drift, detected_drift);

    // Both frames are entirely before the deadline.
    deadline = deadline + half_drift;
    assert_eq!(
        tg.interval(1) + half_drift,
        fixture.calculate_absolute_drift_for_frame(deadline, 0)
    );
    assert_eq!(
        half_drift,
        fixture.calculate_absolute_drift_for_frame(deadline, 1)
    );
    let (best, detected_drift) = fixture.algorithm.find_best_frame_by_drift(deadline);
    assert_eq!(1, index_or_minus_one(best));
    assert_eq!(half_drift, detected_drift);
}

/// Fractional cadence selection for 1/2, 1/3 and 1/4.
#[test]
fn best_frame_by_fractional_cadence() {
    let test_rates = [(120.0, 60.0), (72.0, 24.0), (100.0, 25.0)];
    for (frame_rate, display_rate) in test_rates {
        let mut fixture = Fixture::new();
        fixture.disable_cadence_hysteresis();
        let mut frame_tg = TickGenerator::new(TimeTicks::default(), frame_rate);
        let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), display_rate);
        let mut current_frame: Option<Rc<VideoFrame>> = None;
        fixture.run_frame_pump_test(
            true,
            &mut frame_tg,
            &mut display_tg,
            |fixture, frame, frames_dropped| {
                let frame = frame.expect("a frame is rendered");
                // Frames that the cadence says to skip are not counted as dropped.
                assert_eq!(0, frames_dropped);
                assert!(current_frame
                    .as_ref()
                    .is_none_or(|c| !same_frame(c, &frame)));
                assert!(fixture.is_using_cadence());
                current_frame = Some(frame);
            },
        );
    }
}

/// A 3:2 frame pattern for 23.974fps and 24fps in 60Hz.
#[test]
fn film_cadence() {
    let test_rates = [ntsc(24.0), 24.0];
    for frame_rate in test_rates {
        let mut fixture = Fixture::new();
        fixture.disable_cadence_hysteresis();
        let mut current_frame: Option<Rc<VideoFrame>> = None;
        let mut actual_frame_pattern = 0;
        let mut desired_frame_pattern = 3;
        let mut frame_tg = TickGenerator::new(TimeTicks::default(), frame_rate);
        let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 60.0);
        fixture.run_frame_pump_test(
            true,
            &mut frame_tg,
            &mut display_tg,
            |fixture, frame, frames_dropped| {
                let frame = frame.expect("a frame is rendered");
                assert_eq!(0, frames_dropped);
                let same = current_frame.as_ref().is_none_or(|c| same_frame(c, &frame));
                if same {
                    actual_frame_pattern += 1;
                } else {
                    assert_eq!(actual_frame_pattern, desired_frame_pattern);
                    actual_frame_pattern = 1;
                    desired_frame_pattern = if desired_frame_pattern == 3 { 2 } else { 3 };
                }
                current_frame = Some(frame);
                assert!(fixture.is_using_cadence());
            },
        );
    }
}

/// Spot checks of common display and frame rate pairs.
#[test]
fn cadence_calculations() {
    let mut fixture = Fixture::new();
    assert_eq!("[3:2]", fixture.get_cadence(24.0, 60.0));
    assert_eq!("[3:2]", fixture.get_cadence(ntsc(24.0), 60.0));
    assert_eq!("[2:3:2:3:2]", fixture.get_cadence(25.0, 60.0));
    assert_eq!("[2]", fixture.get_cadence(ntsc(30.0), 60.0));
    assert_eq!("[2]", fixture.get_cadence(30.0, 60.0));
    assert_eq!("[1:1:2:1:1]", fixture.get_cadence(50.0, 60.0));
    assert_eq!("[1]", fixture.get_cadence(ntsc(60.0), 60.0));
    assert_eq!("[1:0]", fixture.get_cadence(120.0, 60.0));
    // 50Hz is common in the EU.
    assert_eq!("[]", fixture.get_cadence(ntsc(24.0), 50.0));
    assert_eq!("[]", fixture.get_cadence(24.0, 50.0));
    assert_eq!("[2]", fixture.get_cadence(ntsc(25.0), 50.0));
    assert_eq!("[2]", fixture.get_cadence(25.0, 50.0));
    assert_eq!("[2:1:2]", fixture.get_cadence(ntsc(30.0), 50.0));
    assert_eq!("[2:1:2]", fixture.get_cadence(30.0, 50.0));
    assert_eq!("[]", fixture.get_cadence(ntsc(60.0), 50.0));
    assert_eq!("[]", fixture.get_cadence(60.0, 50.0));
    assert_eq!("[2:3:2:3:2]", fixture.get_cadence(25.0, ntsc(60.0)));
    assert_eq!("[1:0]", fixture.get_cadence(120.0, ntsc(60.0)));
    assert_eq!("[]", fixture.get_cadence(1.0, ntsc(60.0)));
}

#[test]
fn remove_expired_frames_without_rendering() {
    let mut fixture = Fixture::new();
    let tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);

    // Removing expired frames before anything is enqueued does nothing.
    assert_eq!(0, fixture.algorithm.remove_expired_frames(tg.current()));

    // A single frame without a duration is always effective, and it is not
    // removed.
    fixture.enqueue(tg.interval(0));
    assert_eq!(0, fixture.algorithm.remove_expired_frames(tg.current()));
    assert_eq!(1, fixture.effective_frames_queued());
    assert_eq!(
        0,
        fixture
            .algorithm
            .remove_expired_frames(tg.current() + tg.interval(3))
    );
    assert_eq!(1, fixture.effective_frames_queued());

    fixture.algorithm.reset(ResetFlag::Everything);

    // A frame with a duration is not effective, since its end is known. It is not
    // removed, since it is the only frame.
    let mut frame = create_frame(tg.interval(0));
    frame.metadata_mut().frame_duration = Some(tg.interval(1));
    fixture.algorithm.enqueue_frame(frame);
    assert_eq!(
        0,
        fixture
            .algorithm
            .remove_expired_frames(tg.current() + tg.interval(3))
    );
    assert_eq!(0, fixture.effective_frames_queued());
}

#[test]
fn remove_expired_frames() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);

    // Removing expired frames before anything is enqueued does nothing.
    assert_eq!(0, fixture.algorithm.remove_expired_frames(tg.current()));

    fixture.enqueue(tg.interval(0));
    assert_eq!(0, fixture.algorithm.remove_expired_frames(tg.current()));
    assert_eq!(1, fixture.effective_frames_queued());

    fixture.time_source.start_ticking();
    let mut frames_dropped = 0;
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);

    fixture.enqueue(tg.interval(1));
    fixture.enqueue(tg.interval(2));
    fixture.enqueue(tg.interval(3));
    fixture.enqueue(tg.interval(4));
    assert_eq!(5, fixture.effective_frames_queued());

    tg.step_n(2);
    // Two frames are removed: one displayed frame, which is not counted as dropped,
    // and one that was never displayed.
    assert_eq!(2, fixture.algorithm.remove_expired_frames(tg.current()));

    // The last rendered frame was removed, so `on_last_frame_dropped` is ignored.
    fixture.algorithm.on_last_frame_dropped();
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(0, frames_dropped);
    assert_eq!(2, fixture.frames_queued());
    assert_eq!(1, fixture.effective_frames_queued());
    assert_eq!(tg.interval(3), frame.timestamp());

    // Advancing the expiry removes one frame, but one remains and is effective.
    // The expired frame was displayed, so it is not counted as dropped.
    let deadline = tg.current() + crate::time_util::mul_f64(tg.interval(1), 0.9);
    assert_eq!(0, fixture.algorithm.remove_expired_frames(deadline));
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(1, fixture.effective_frames_queued());

    // Advancing the expiry once more makes the frame ineffective.
    tg.step();
    assert_eq!(0, fixture.algorithm.remove_expired_frames(tg.current()));
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(0, fixture.effective_frames_queued());
}

#[test]
fn remove_expired_frames_partial_reset() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.enqueue(tg.interval(0));
    fixture.enqueue(tg.interval(1));
    assert_eq!(0, fixture.algorithm.remove_expired_frames(tg.current()));
    assert_eq!(2, fixture.effective_frames_queued());

    fixture.time_source.start_ticking();

    // Render so that the next enqueued frame counts as expired.
    for i in 0i64..3 {
        let mut frames_dropped = 0;
        let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
        assert_eq!(tg.interval(i.min(1)), frame.timestamp());
        assert_eq!(0, frames_dropped);
    }

    fixture.time_source.stop_ticking();
    fixture
        .algorithm
        .reset(ResetFlag::PreserveNextFrameEstimates);

    // Skip ahead several frames, so that `enqueue_frame` estimates correctly.
    fixture.enqueue(tg.interval(5));
    assert_eq!(1, fixture.effective_frames_queued());
    assert_eq!(0, fixture.algorithm.remove_expired_frames(tg.current()));
    assert_eq!(1, fixture.effective_frames_queued());
}

#[test]
fn remove_expired_frames_cadence() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    fixture.disable_cadence_hysteresis();
    fixture.enqueue(tg.interval(0));
    fixture.enqueue(tg.interval(1));
    fixture.enqueue(tg.interval(2));
    assert_eq!(0, fixture.algorithm.remove_expired_frames(tg.current()));
    assert_eq!(3, fixture.effective_frames_queued());

    fixture.time_source.start_ticking();
    let mut frames_dropped = 0;
    let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert!(fixture.is_using_cadence());
    assert_eq!(2, fixture.effective_frames_queued());

    // Advancing the expiry removes some frames, but one remains and is effective.
    // One undisplayed and one displayed frame are expired.
    let deadline = tg.current()
        + tg.interval(1)
        + crate::time_util::mul_f64(fixture.max_acceptable_drift(), 1.25);
    assert_eq!(1, fixture.algorithm.remove_expired_frames(deadline));
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(1, fixture.effective_frames_queued());

    // Advancing the expiry once more makes the frame ineffective.
    tg.step_n(3);
    assert_eq!(0, fixture.algorithm.remove_expired_frames(tg.current()));
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(0, fixture.effective_frames_queued());
}

#[test]
fn remove_expired_frames_fractional_cadence() {
    let mut fixture = Fixture::new();
    let frame_tg = TickGenerator::new(TimeTicks::default(), 60.0);
    let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 30.0);
    fixture.disable_cadence_hysteresis();

    const FRAME_COUNT: usize = 5;
    for i in 0..FRAME_COUNT {
        fixture.enqueue(frame_tg.interval(i as i64));
    }
    assert_eq!(
        0,
        fixture
            .algorithm
            .remove_expired_frames(display_tg.current())
    );
    assert_eq!(FRAME_COUNT, fixture.effective_frames_queued());

    fixture.time_source.start_ticking();
    let mut frames_dropped = 0;
    let frame = rendered(fixture.render_and_step(&mut display_tg, &mut frames_dropped));
    assert_eq!(frame_tg.interval(0), frame.timestamp());
    assert_eq!(0, frames_dropped);
    assert!(fixture.is_using_cadence());
    assert_eq!((FRAME_COUNT - 1) / 2, fixture.effective_frames_queued());
    assert_eq!(FRAME_COUNT, fixture.frames_queued());

    // One undisplayed and one displayed frame are expired.
    let deadline = display_tg.current()
        + display_tg.interval(1)
        + crate::time_util::mul_f64(fixture.max_acceptable_drift(), 1.25);
    assert_eq!(1, fixture.algorithm.remove_expired_frames(deadline));
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(1, fixture.effective_frames_queued());

    display_tg.step_n(3);
    assert_eq!(
        0,
        fixture
            .algorithm
            .remove_expired_frames(display_tg.current())
    );
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(0, fixture.effective_frames_queued());
}

/// The cadence test of `VideoRendererAlgorithmCadenceTest`, over the display
/// rates and frame rates of the C++ test. Each pair runs the frame pump.
#[test]
fn cadence_test() {
    let display_rates = [
        ntsc(24.0),
        24.0,
        ntsc(25.0),
        25.0,
        ntsc(30.0),
        30.0,
        48.0,
        ntsc(50.0),
        50.0,
        ntsc(60.0),
        60.0,
        75.0,
        120.0,
        144.0,
    ];
    let test_rates = [
        1.0,
        10.0,
        12.5,
        15.0,
        ntsc(24.0),
        24.0,
        ntsc(25.0),
        25.0,
        ntsc(30.0),
        30.0,
        30.12,
        48.0,
        ntsc(50.0),
        50.0,
        58.74,
        ntsc(60.0),
        60.0,
        72.0,
        90.0,
        100.0,
        120.0,
        144.0,
        240.0,
        300.0,
    ];
    for display_rate in display_rates {
        for frame_rate in test_rates {
            let mut fixture = Fixture::new();
            let mut frame_tg = TickGenerator::new(TimeTicks::default(), frame_rate);
            let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), display_rate);
            fixture.run_frame_pump_test(true, &mut frame_tg, &mut display_tg, |_, _, _| {});
        }
    }
}

/// Rotates through playback rates, and checks the algorithm adapts.
#[test]
fn variable_playback_rate_cadence() {
    let mut fixture = Fixture::new();
    let mut frame_tg = TickGenerator::new(TimeTicks::default(), ntsc(30.0));
    let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 60.0);
    let playback_rates = [1.0, 2.0, 0.215, 0.5, 1.0, 3.15];
    let test_rate_has_cadence = [true, true, false, true, true, false];
    for (playback_rate, has_cadence) in playback_rates.into_iter().zip(test_rate_has_cadence) {
        fixture.time_source.set_playback_rate(playback_rate);
        fixture.run_frame_pump_test(false, &mut frame_tg, &mut display_tg, |_, _, _| {});
        assert_eq!(has_cadence, fixture.is_using_cadence());
    }
}

/// Media that only has millisecond timestamps gets the right cadence.
#[test]
fn ugly_timestamps_have_cadence() {
    let mut fixture = Fixture::new();
    let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 60.0);
    fixture.time_source.start_ticking();

    // 59.94fps, with the timestamp deltas of a real clip.
    const BAD_TIMESTAMPS_MS: &[i64] = &[
        17, 16, 17, 17, 16, 17, 17, 16, 17, 17, 17, 16, 17, 17, 16, 17, 17, 16, 17, 17, 16, 17, 17,
        16, 17, 17, 16, 17, 17, 17, 16, 17, 17, 16, 17, 17, 16, 17, 17, 16, 17, 17, 16, 17, 17, 16,
        17, 17, 16, 17, 17, 17,
    ];

    // About 1.6 seconds of frames.
    let mut cadence_detected = false;
    let mut timestamp = TimeDelta::ZERO;
    for i in 0..BAD_TIMESTAMPS_MS.len() * 2 {
        while fixture.effective_frames_queued() < 3 {
            fixture.enqueue(timestamp);
            timestamp += milliseconds(BAD_TIMESTAMPS_MS[i % BAD_TIMESTAMPS_MS.len()]);
        }
        let mut frames_dropped = 0;
        let _ = fixture.render_and_step(&mut display_tg, &mut frames_dropped);
        assert_eq!(0, frames_dropped);

        // The cadence is not detected at once for this clip, but after enough frames
        // it is detected, and then it does not drop out.
        if fixture.is_using_cadence() {
            cadence_detected = true;
        }
        if cadence_detected {
            assert!(fixture.is_using_cadence());
        }
    }
}

/// Media with a variable frame rate must not get a cadence.
#[test]
fn variable_frame_rate_no_cadence() {
    let mut fixture = Fixture::new();
    let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 60.0);
    fixture.time_source.start_ticking();

    const BAD_TIMESTAMPS_MS: &[i64] = &[
        200, 200, 200, 200, 200, 1000, 1000, 1000, 1000, 200, 200, 200, 200, 200, 1000, 1000, 1000,
        1000,
    ];

    // About 10 seconds of frames.
    let mut cadence_detected = false;
    let mut cadence_turned_off = false;
    let mut timestamp = TimeDelta::ZERO;
    let mut i = 0;
    while i < BAD_TIMESTAMPS_MS.len() {
        while fixture.effective_frames_queued() < 3 {
            fixture.enqueue(timestamp);
            timestamp += milliseconds(BAD_TIMESTAMPS_MS[i % BAD_TIMESTAMPS_MS.len()]);
            i += 1;
        }
        let mut frames_dropped = 0;
        let _ = fixture.render_and_step(&mut display_tg, &mut frames_dropped);
        assert_eq!(0, frames_dropped);

        // The cadence is detected during the first second, then turns off for the
        // variable frame rate, and never comes back for this sample.
        if fixture.is_using_cadence() {
            cadence_detected = true;
        }
        if cadence_detected && !fixture.is_using_cadence() {
            cadence_turned_off = true;
        }
        if cadence_turned_off {
            assert!(!fixture.is_using_cadence());
        }
    }

    // The cadence is turned off at some point, and is not always on.
    if cadence_detected {
        assert!(cadence_turned_off);
    }
}

#[test]
fn enqueue_frames() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(TimeTicks::default(), 50.0);
    fixture.time_source.start_ticking();
    assert_eq!(0, fixture.frames_queued());

    let frame_1 = create_frame(tg.interval(0));
    let frame_1_id = frame_1.unique_id();
    fixture.algorithm.enqueue_frame(frame_1);
    assert_eq!(1, fixture.frames_queued());

    // A frame with the same timestamp is dropped. This is a new frame, since a
    // frame is moved into the queue.
    fixture.enqueue(tg.interval(0));
    assert_eq!(1, fixture.frames_queued());

    let mut frames_dropped = 0;
    let rendered_frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(frame_1_id, rendered_frame.unique_id());
    assert_eq!(1, fixture.current_frame_display_count());
    // The replaced frame counts as dropped.
    assert_eq!(1, frames_dropped);

    // Enqueuing another frame with the same timestamp does nothing.
    fixture.enqueue(tg.interval(0));
    assert_eq!(1, fixture.frames_queued());
    let rendered_frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(frame_1_id, rendered_frame.unique_id());
    assert_eq!(1, frames_dropped);
    assert_eq!(2, fixture.current_frame_display_count());

    // A frame less than 1 ms after the last frame is dropped.
    fixture.enqueue(microseconds(999));
    let rendered_frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(frame_1_id, rendered_frame.unique_id());
    assert_eq!(1, frames_dropped);
    assert_eq!(3, fixture.current_frame_display_count());

    let frame_3 = create_frame(tg.interval(1));
    let frame_3_id = frame_3.unique_id();
    fixture.algorithm.enqueue_frame(frame_3);
    assert_eq!(2, fixture.frames_queued());

    // A frame less than 1 ms before the last frame is dropped.
    fixture.enqueue(tg.interval(1) - microseconds(999));
    let rendered_frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(frame_3_id, rendered_frame.unique_id());
    assert_eq!(1, frames_dropped);
    assert_eq!(1, fixture.current_frame_display_count());
}

#[test]
fn cadence_for_future_frames() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(TimeTicks::default(), 50.0);
    fixture.time_source.start_ticking();
    fixture.disable_cadence_hysteresis();

    fixture.enqueue(tg.interval(10));
    fixture.enqueue(tg.interval(11));
    fixture.enqueue(tg.interval(12));
    assert_eq!(3, fixture.frames_queued());

    // Call `render` a few times to increment the render count.
    for _ in 0..10 {
        let mut frames_dropped = 0;
        let rendered_frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
        assert_eq!(3, fixture.frames_queued());
        assert_eq!(tg.interval(10), rendered_frame.timestamp());
        assert!(fixture.is_using_cadence());
    }

    // Add some noise to the tick generator, so the first frame does not line up
    // evenly on a deadline.
    let reset_base = tg.current() + milliseconds(5);
    tg.reset(reset_base);

    // The first frame has a cadence of one, so it is displayed once.
    let mut frames_dropped = 0;
    let rendered_frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(3, fixture.frames_queued());
    assert_eq!(tg.interval(10), rendered_frame.timestamp());
    assert!(fixture.is_using_cadence());

    // Then the next frame is displayed.
    let rendered_frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(2, fixture.frames_queued());
    assert_eq!(tg.interval(11), rendered_frame.timestamp());
    assert!(fixture.is_using_cadence());

    // Finally, the last frame.
    let rendered_frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
    assert_eq!(1, fixture.frames_queued());
    assert_eq!(tg.interval(12), rendered_frame.timestamp());
    assert!(fixture.is_using_cadence());
}

#[test]
fn infinite_duration_metadata() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    let mut frame = create_frame(TimeDelta::MAX);
    frame.metadata_mut().frame_duration = Some(tg.interval(1));
    fixture.algorithm.enqueue_frame(frame);
    // This must not fail.
    let mut frames_dropped = 0;
    let _ = fixture.render_and_step(&mut tg, &mut frames_dropped);
    assert!(is_zero(fixture.algorithm.average_frame_duration()));
}

#[test]
fn uses_frame_duration() {
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 50.0);
    let mut frame = create_frame(tg.interval(0));
    frame.metadata_mut().frame_duration = Some(tg.interval(1));
    fixture.algorithm.enqueue_frame(frame);

    // This must not fail.
    let mut frames_dropped = 0;
    let _ = fixture.render_and_step(&mut tg, &mut frames_dropped);
    assert_eq!(tg.interval(1), fixture.algorithm.average_frame_duration());

    // Add normal frames, and then one with a 3 second duration.
    let long_duration = seconds(3.0);
    for i in 1..4 {
        let mut frame = create_frame(tg.interval(i));
        frame.metadata_mut().frame_duration = Some(if i == 3 {
            long_duration
        } else {
            tg.interval(1)
        });
        fixture.algorithm.enqueue_frame(frame);
    }

    let _ = fixture.render_and_step(&mut tg, &mut frames_dropped);
    assert_eq!(tg.interval(1), fixture.algorithm.average_frame_duration());
    assert_eq!(
        fixture.algorithm.last_frame_end_time(),
        TimeTicks::default() + long_duration + tg.interval(1).mul(3)
    );
}

/// Each frame gets its `wallclock_frame_duration` from the algorithm.
#[test]
fn wall_clock_duration_metadata_set() {
    let playback_rate = 4;
    let frame_count = 10;
    let mut fixture = Fixture::new();
    let mut tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 25.0);
    fixture.time_source.set_playback_rate(playback_rate as f64);
    let intended_duration = div_count(tg.interval(1), playback_rate);

    for i in 0..frame_count {
        let mut frame = create_frame(tg.interval(i));
        frame.metadata_mut().frame_duration = Some(tg.interval(1));
        fixture.algorithm.enqueue_frame(frame);
    }

    for i in 0..frame_count {
        let mut frames_dropped = 0;
        let frame = rendered(fixture.render_and_step(&mut tg, &mut frames_dropped));
        assert_eq!(
            Some(intended_duration),
            frame.metadata().wallclock_frame_duration,
            "Frame #{i}"
        );
        assert_eq!(
            fixture.algorithm.average_frame_duration(),
            intended_duration,
            "Frame #{i}"
        );
    }
}

/// Verifies the algorithm adapts to the actual `render` cadence, when the
/// declared interval differs from it, without dropping or skipping frames.
#[test]
fn mismatched_render_interval() {
    let mut fixture = Fixture::new();
    let declared_interval = microseconds(6943);
    let mut frame_tg = TickGenerator::new(TimeTicks::default(), 60.0);
    // An 8ms actual step.
    let mut display_tg = TickGenerator::new(fixture.tick_clock.now_ticks(), 125.0);
    fixture.time_source.start_ticking();

    let mut expected_rendered_frame_index: i64 = 0;
    let mut last_rendered_frame: Option<Rc<VideoFrame>> = None;
    let start_time = fixture.tick_clock.now_ticks();
    let mut render_calls = 0;
    while fixture.tick_clock.now_ticks() - start_time < Fixture::min_glitch_time() {
        fixture.top_up_frames(&mut frame_tg);

        let mut frames_dropped = 0;
        let deadline_min = display_tg.current();
        let deadline_max = deadline_min + declared_interval;
        display_tg.step();
        let frame = rendered(fixture.algorithm.render(
            deadline_min,
            deadline_max,
            Some(&mut frames_dropped),
        ));
        assert_eq!(0, frames_dropped);
        match &last_rendered_frame {
            None => assert_eq!(frame_tg.interval(0), frame.timestamp()),
            Some(last) if !same_frame(last, &frame) => {
                expected_rendered_frame_index += 1;
                assert_eq!(
                    frame_tg.interval(expected_rendered_frame_index),
                    frame.timestamp()
                );
            }
            Some(_) => {}
        }
        last_rendered_frame = Some(frame);

        render_calls += 1;
        if render_calls >= 5 {
            assert_eq!(display_tg.interval(1), fixture.algorithm.render_interval());
            assert!(!fixture.is_using_cadence());
        }
        let advance = display_tg.current() - fixture.tick_clock.now_ticks();
        fixture.tick_clock.advance(advance);
    }

    // With a 60fps clip in a 120Hz display, and a 6.943ms declared interval, the
    // actual [2] cadence is detected and used without drops.
    fixture.time_source.stop_ticking();
    fixture.algorithm.reset(ResetFlag::Everything);
    fixture.time_source.set_media_time(TimeDelta::ZERO);
    let mut frame_tg_120 = TickGenerator::new(TimeTicks::default(), 60.0);
    let mut display_tg_120 = TickGenerator::new(fixture.tick_clock.now_ticks(), 120.0);
    fixture.time_source.start_ticking();
    let start_time_120 = fixture.tick_clock.now_ticks();
    render_calls = 0;
    while fixture.tick_clock.now_ticks() - start_time_120 < Fixture::min_glitch_time() {
        fixture.top_up_frames(&mut frame_tg_120);

        let mut frames_dropped = 0;
        let deadline_min = display_tg_120.current();
        let deadline_max = deadline_min + declared_interval;
        display_tg_120.step();
        let frame = fixture
            .algorithm
            .render(deadline_min, deadline_max, Some(&mut frames_dropped));
        assert!(frame.is_some());
        assert_eq!(0, frames_dropped);

        render_calls += 1;
        if render_calls >= 20 {
            assert!(fixture.is_using_cadence());
            assert_eq!(2.0, fixture.cadence_value());
        }
        let advance = display_tg_120.current() - fixture.tick_clock.now_ticks();
        fixture.tick_clock.advance(advance);
    }

    // Large intervals, such as 250ms background ticks, are ignored by the interval
    // calculator and do not skew `render_interval()`.
    let expected_interval = fixture.algorithm.render_interval();
    for _ in 0..10 {
        fixture.tick_clock.advance(milliseconds(250));
        display_tg_120.reset(fixture.tick_clock.now_ticks());
        fixture.top_up_frames(&mut frame_tg_120);

        let mut frames_dropped = 0;
        let deadline_min = display_tg_120.current();
        let deadline_max = deadline_min + declared_interval;
        let frame = fixture
            .algorithm
            .render(deadline_min, deadline_max, Some(&mut frames_dropped));
        assert!(frame.is_some());
        assert_eq!(expected_interval, fixture.algorithm.render_interval());
    }

    // When the declared interval changes, for example to a 60Hz display, the
    // override is reset at once instead of staying latched to the old average.
    fixture.tick_clock.advance(microseconds(8333));
    let mut display_tg_60 = TickGenerator::new(fixture.tick_clock.now_ticks(), 60.0);
    for _ in 0..10 {
        let deadline_min = display_tg_60.current();
        let deadline_max = display_tg_60.step();
        let advance = deadline_min - fixture.tick_clock.now_ticks();
        fixture.tick_clock.advance(advance);
        fixture.top_up_frames(&mut frame_tg_120);

        let mut frames_dropped = 0;
        let frame = fixture
            .algorithm
            .render(deadline_min, deadline_max, Some(&mut frames_dropped));
        assert!(frame.is_some());
        assert_eq!(
            deadline_max - deadline_min,
            fixture.algorithm.render_interval()
        );
        assert_eq!(1.0, fixture.cadence_value());
    }

    // With a declared interval of 20ms and an average render interval of 8ms, one
    // missed interval of +16ms must not be sampled.
    let declared_50hz = milliseconds(20);
    let mut display_tg_125 = TickGenerator::new(display_tg_60.current(), 125.0);
    for _ in 0..6 {
        let deadline_min = display_tg_125.current();
        let deadline_max = deadline_min + declared_50hz;
        display_tg_125.step();
        let advance = deadline_min - fixture.tick_clock.now_ticks();
        fixture.tick_clock.advance(advance);
        fixture.top_up_frames(&mut frame_tg_120);

        let mut frames_dropped = 0;
        assert!(fixture
            .algorithm
            .render(deadline_min, deadline_max, Some(&mut frames_dropped))
            .is_some());
    }
    assert_eq!(milliseconds(8), fixture.algorithm.render_interval());

    // Skip one 8ms tick, which advances 16ms since the last deadline_min.
    display_tg_125.step();
    let missed_deadline_min = display_tg_125.current();
    let missed_deadline_max = missed_deadline_min + declared_50hz;
    let advance = missed_deadline_min - fixture.tick_clock.now_ticks();
    fixture.tick_clock.advance(advance);
    fixture.top_up_frames(&mut frame_tg_120);

    let mut frames_dropped = 0;
    assert!(fixture
        .algorithm
        .render(
            missed_deadline_min,
            missed_deadline_max,
            Some(&mut frames_dropped)
        )
        .is_some());
    assert_eq!(milliseconds(8), fixture.algorithm.render_interval());
}
