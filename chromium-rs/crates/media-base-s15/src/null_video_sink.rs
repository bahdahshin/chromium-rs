// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/null_video_sink.h` and `.cc`: a video sink that calls
//! its render callback on a timer, and discards the frames.
//!
//! The task runner is a `TaskQueue`, which runs on mock time. The tick clock
//! is a `Clock`, and by default it is the task queue's own clock.
//!
//! The C++ `CancelableRepeatingClosure` is a `TaskId` here: stopping the sink
//! cancels the task that is pending.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use media_base_s7::video_frame::VideoFrame;

use crate::video_renderer_sink::{RenderCallback, RenderingMode, VideoRendererSink};

/// `NewFrameCB`: called with each new frame, when it differs from the last one.
pub type NewFrameCb = Rc<dyn Fn(Rc<VideoFrame>)>;

/// The state of a sink. The scheduled render tasks hold it through a `Weak`.
struct State {
    clockless: bool,
    interval: TimeDelta,
    new_frame_cb: Option<NewFrameCb>,
    task_runner: TaskQueue,
    started: bool,
    // The callback given to `start`, which is set while the sink is started.
    callback: Option<Rc<dyn RenderCallback>>,
    // The render task that is pending, if any.
    pending_task: Option<TaskId>,
    // Used to decide whether a frame is new.
    last_frame: Option<Rc<VideoFrame>>,
    // Used for the interval of `render` and to keep the periods steady.
    current_render_time: TimeTicks,
    // The tick clock at the last delay computation.
    last_now: TimeTicks,
    tick_clock: Rc<dyn Clock>,
    // Called when `stop` is called.
    stop_cb: Option<Box<dyn FnOnce()>>,
    // Called before every call to `render`.
    render_cb: Option<Rc<dyn Fn()>>,
    // The mode that `render` is called with.
    background_render: bool,
}

/// A video sink that discards the frames. It calls `render` every interval,
/// on its task runner.
pub struct NullVideoSink {
    state: Rc<RefCell<State>>,
}

impl NullVideoSink {
    /// Creates a sink that calls `render` every `interval` on `task_runner`,
    /// once it is started. When `clockless` is true, the calls follow each
    /// other as fast as the task runner allows. `new_frame_cb`, if given, is
    /// called for each new frame.
    pub fn new(
        clockless: bool,
        interval: TimeDelta,
        new_frame_cb: Option<NewFrameCb>,
        task_runner: TaskQueue,
    ) -> Self {
        let tick_clock: Rc<dyn Clock> = Rc::new(task_runner.clone());
        Self {
            state: Rc::new(RefCell::new(State {
                clockless,
                interval,
                new_frame_cb,
                task_runner,
                started: false,
                callback: None,
                pending_task: None,
                last_frame: None,
                current_render_time: TimeTicks::default(),
                last_now: TimeTicks::default(),
                tick_clock,
                stop_cb: None,
                render_cb: None,
                background_render: false,
            })),
        }
    }

    /// Sets the clock that the delays are computed with. Used by tests.
    pub fn set_tick_clock_for_testing(&mut self, tick_clock: Rc<dyn Clock>) {
        self.state.borrow_mut().tick_clock = tick_clock;
    }

    /// Sets the callback that runs when `stop` is called.
    pub fn set_stop_cb(&mut self, stop_cb: Box<dyn FnOnce()>) {
        self.state.borrow_mut().stop_cb = Some(stop_cb);
    }

    /// Whether the sink is started.
    pub fn is_started(&self) -> bool {
        self.state.borrow().started
    }

    /// Sets whether `render` is called in the background mode.
    pub fn set_background_render(&mut self, is_background_rendering: bool) {
        self.state.borrow_mut().background_render = is_background_rendering;
    }

    /// Sets a callback that runs before every call to `render`.
    pub fn set_render_cb(&mut self, render_cb: Rc<dyn Fn()>) {
        self.state.borrow_mut().render_cb = Some(render_cb);
    }
}

impl Drop for NullVideoSink {
    fn drop(&mut self) {
        debug_assert!(!self.state.borrow().started);
    }
}

impl VideoRendererSink for NullVideoSink {
    /// Starts the periodic calls to `callback`. The first call is scheduled at
    /// once.
    ///
    /// # Panics
    ///
    /// In debug builds, panics when the sink is already started.
    fn start(&mut self, callback: Rc<dyn RenderCallback>) {
        {
            let mut s = self.state.borrow_mut();
            debug_assert!(!s.started);
            s.callback = Some(callback);
            s.started = true;
            let now = s.tick_clock.now_ticks();
            s.last_now = now;
            s.current_render_time = now;
        }
        post_call_render(&self.state, None);
    }

    /// Stops the periodic calls. The pending call is cancelled, and the stop
    /// callback runs.
    fn stop(&mut self) {
        let (pending, task_runner, stop_cb) = {
            let mut s = self.state.borrow_mut();
            s.started = false;
            (
                s.pending_task.take(),
                s.task_runner.clone(),
                s.stop_cb.take(),
            )
        };
        if let Some(id) = pending {
            task_runner.cancel(id);
        }
        if let Some(stop_cb) = stop_cb {
            stop_cb();
        }
    }

    /// Passes `frame` to the new frame callback, unless it is the same as the
    /// last frame and `repaint_duplicate_frame` is false.
    fn paint_single_frame(&mut self, frame: Rc<VideoFrame>, repaint_duplicate_frame: bool) {
        let new_frame_cb = {
            let mut s = self.state.borrow_mut();
            if !repaint_duplicate_frame && is_same_frame(s.last_frame.as_ref(), Some(&frame)) {
                return;
            }
            s.last_frame = Some(Rc::clone(&frame));
            s.new_frame_cb.clone()
        };
        if let Some(new_frame_cb) = new_frame_cb {
            new_frame_cb(frame);
        }
    }
}

/// Whether two optional frames are the same frame: the same allocation, or
/// both absent.
fn is_same_frame(a: Option<&Rc<VideoFrame>>, b: Option<&Rc<VideoFrame>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// Posts the next `call_render`, after `delay`, or at once when `delay` is
/// `None`. The pending task is kept, so that `stop` can cancel it.
fn post_call_render(state: &Rc<RefCell<State>>, delay: Option<TimeDelta>) {
    let weak: Weak<RefCell<State>> = Rc::downgrade(state);
    let task_runner = state.borrow().task_runner.clone();
    let task = move || call_render(&weak);
    let id = match delay {
        Some(delay) => task_runner.post_delayed(delay, task),
        None => task_runner.post(task),
    };
    state.borrow_mut().pending_task = Some(id);
}

/// Calls `render` once, passes a new frame on, and schedules the next call.
fn call_render(weak: &Weak<RefCell<State>>) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let render_cb = state.borrow().render_cb.clone();
    if let Some(render_cb) = render_cb {
        render_cb();
    }
    let (callback, render_time, interval, mode) = {
        let s = state.borrow();
        let mode = if s.background_render {
            RenderingMode::Background
        } else {
            RenderingMode::Normal
        };
        (s.callback.clone(), s.current_render_time, s.interval, mode)
    };
    let Some(callback) = callback else {
        panic!("the render callback is set while the sink is started");
    };
    let end_of_interval = render_time + interval;
    let new_frame = callback.render(render_time, end_of_interval, mode);
    let (is_new_frame, new_frame_cb) = {
        let mut s = state.borrow_mut();
        let is_new_frame = !is_same_frame(s.last_frame.as_ref(), new_frame.as_ref());
        s.last_frame = new_frame.clone();
        (is_new_frame, s.new_frame_cb.clone())
    };
    // A frame that `render` did not return is not passed on. The C++ callback
    // would receive a null frame, which the Rust callback cannot take.
    if let (true, Some(new_frame_cb), Some(new_frame)) = (is_new_frame, new_frame_cb, new_frame) {
        new_frame_cb(new_frame);
    }
    let clockless = {
        let mut s = state.borrow_mut();
        s.current_render_time = s.current_render_time + s.interval;
        s.clockless
    };
    if clockless {
        post_call_render(&state, None);
        return;
    }
    let delay = {
        let mut s = state.borrow_mut();
        let now = s.tick_clock.now_ticks();
        if s.last_now == now {
            // The tick clock is frozen, so the deadline does not advance.
            s.current_render_time = now;
            s.interval
        } else {
            // If the sink is behind, find the next nearest interval.
            let mut delay = s.current_render_time - now;
            if delay < TimeDelta::ZERO {
                let remainder = TimeDelta::from_micros(delay.in_micros() % s.interval.in_micros());
                delay = s.interval + remainder;
            }
            s.current_render_time = now + delay;
            s.last_now = now;
            delay
        }
    };
    post_call_render(&state, Some(delay));
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::task::RunLoop;
    use chromium_base::time::TestClock;
    use media_base_s4::video_types::VideoPixelFormat;
    use ui_gfx_s1::geometry::size::Size;
    use ui_gfx_s2::geometry::rect::Rect;

    use super::*;

    /// A render callback that returns scripted frames, and records its calls.
    struct FakeRenderCallback {
        frames: RefCell<std::collections::VecDeque<Option<Rc<VideoFrame>>>>,
        calls: RefCell<Vec<(TimeTicks, TimeTicks, RenderingMode)>>,
    }

    impl RenderCallback for FakeRenderCallback {
        fn render(
            &self,
            deadline_min: TimeTicks,
            deadline_max: TimeTicks,
            rendering_mode: RenderingMode,
        ) -> Option<Rc<VideoFrame>> {
            self.calls
                .borrow_mut()
                .push((deadline_min, deadline_max, rendering_mode));
            self.frames.borrow_mut().pop_front().flatten()
        }

        fn on_frame_dropped(&self) {}

        fn get_preferred_render_interval(&self) -> TimeDelta {
            TimeDelta::from_micros(16_667)
        }
    }

    /// The quit closure of the run loop, which is set once the loop runs.
    type QuitSlot = Rc<RefCell<Option<Box<dyn Fn()>>>>;

    /// The frames that the sink passes on, and a quit for the run loop when the
    /// number of frames reaches `quit_at`.
    struct Received {
        frames: Rc<RefCell<Vec<Rc<VideoFrame>>>>,
        quit_at: Rc<Cell<usize>>,
        quit: QuitSlot,
    }

    impl Received {
        fn new() -> Self {
            Self {
                frames: Rc::new(RefCell::new(Vec::new())),
                quit_at: Rc::new(Cell::new(usize::MAX)),
                quit: Rc::new(RefCell::new(None)),
            }
        }

        fn callback(&self) -> NewFrameCb {
            let frames = Rc::clone(&self.frames);
            let quit_at = Rc::clone(&self.quit_at);
            let quit = Rc::clone(&self.quit);
            Rc::new(move |frame: Rc<VideoFrame>| {
                frames.borrow_mut().push(frame);
                if frames.borrow().len() == quit_at.get() {
                    if let Some(quit) = quit.borrow().as_ref() {
                        quit();
                    }
                }
            })
        }

        /// Runs `run_loop` until `count` frames have been received.
        fn run_until(&self, run_loop: &RunLoop, queue: &TaskQueue, count: usize) {
            self.quit_at.set(count);
            *self.quit.borrow_mut() = Some(Box::new(run_loop.quit_closure()));
            run_loop.run(queue);
        }
    }

    fn create_frame(timestamp: TimeDelta) -> Rc<VideoFrame> {
        let natural_size = Size::new(8, 8);
        let Some(frame) = VideoFrame::create_frame(
            VideoPixelFormat::I420,
            &natural_size,
            &Rect::new(8, 8),
            &natural_size,
            timestamp,
        ) else {
            panic!("the frame is created");
        };
        frame
    }

    /// The fixture: a task queue on mock time, and a test clock that is not
    /// moved by the queue, as in the C++ test.
    struct Fixture {
        queue: TaskQueue,
        tick_clock: TestClock,
    }

    impl Fixture {
        fn new() -> Self {
            // Never use a null TimeTicks, since they have a special meaning.
            let tick_clock = TestClock::default();
            tick_clock.advance(TimeDelta::from_micros(12345));
            Self {
                queue: TaskQueue::default(),
                tick_clock,
            }
        }

        fn construct_sink(
            &self,
            clockless: bool,
            interval: TimeDelta,
            received: &Received,
        ) -> NullVideoSink {
            let mut sink = NullVideoSink::new(
                clockless,
                interval,
                Some(received.callback()),
                self.queue.clone(),
            );
            sink.set_tick_clock_for_testing(Rc::new(self.tick_clock.clone()));
            sink
        }
    }

    #[test]
    fn basic_functionality() {
        let f = Fixture::new();
        let interval = TimeDelta::from_millis(25);
        let received = Received::new();
        let mut sink = f.construct_sink(false, interval, &received);
        let test_frame = create_frame(TimeDelta::ZERO);
        let test_frame_2 = create_frame(interval);
        let callback = Rc::new(FakeRenderCallback {
            frames: RefCell::new(std::collections::VecDeque::from([
                Some(Rc::clone(&test_frame)),
                Some(Rc::clone(&test_frame)),
                Some(Rc::clone(&test_frame_2)),
            ])),
            calls: RefCell::new(Vec::new()),
        });

        {
            // Wait for the sink to start.
            let run_loop = RunLoop::default();
            let current_time = f.tick_clock.now_ticks();
            let current_interval_end = current_time + interval;
            sink.start(callback.clone());
            received.run_until(&run_loop, &f.queue, 1);
            assert_eq!(
                callback.calls.borrow().as_slice(),
                &[(current_time, current_interval_end, RenderingMode::Normal)]
            );
            assert_eq!(received.frames.borrow().len(), 1);
            assert!(Rc::ptr_eq(&received.frames.borrow()[0], &test_frame));
        }

        // Background rendering is passed to each render call.
        sink.set_background_render(true);
        {
            // A second call that returns the same frame does not pass it on
            // again.
            let run_loop = RunLoop::default();
            received.run_until(&run_loop, &f.queue, 2);
            let frames = received.frames.borrow();
            assert_eq!(frames.len(), 2);
            assert!(Rc::ptr_eq(&frames[1], &test_frame_2));
            let calls = callback.calls.borrow();
            assert!(calls[1..].iter().all(|c| c.2 == RenderingMode::Background));
        }

        {
            // Stop, and check that the stop callback runs.
            let run_loop = RunLoop::default();
            let quit = run_loop.quit_closure();
            sink.set_stop_cb(Box::new(quit));
            sink.stop();
            assert!(!sink.is_started());
            assert!(run_loop.run(&f.queue));
        }

        // The sink does not have to be started to paint a frame.
        sink.paint_single_frame(Rc::clone(&test_frame), false);
        let frames = received.frames.borrow();
        assert!(Rc::ptr_eq(&frames[frames.len() - 1], &test_frame));
    }

    #[test]
    fn clockless_functionality() {
        let f = Fixture::new();
        // With a huge interval, the sink still completes at once, because it
        // is clockless.
        let interval = TimeDelta::from_secs(10);
        let received = Received::new();
        let mut sink = f.construct_sink(true, interval, &received);
        let test_frame = create_frame(TimeDelta::ZERO);
        let test_frame_2 = create_frame(interval);
        let callback = Rc::new(FakeRenderCallback {
            frames: RefCell::new(std::collections::VecDeque::from([
                Some(Rc::clone(&test_frame)),
                Some(Rc::clone(&test_frame)),
                Some(Rc::clone(&test_frame)),
                Some(Rc::clone(&test_frame)),
                Some(Rc::clone(&test_frame)),
                Some(Rc::clone(&test_frame_2)),
            ])),
            calls: RefCell::new(Vec::new()),
        });
        sink.start(callback.clone());
        const TEST_RUNS: usize = 6;
        let current_time = f.tick_clock.now_ticks();
        let run_loop = RunLoop::default();
        received.run_until(&run_loop, &f.queue, 2);
        sink.stop();
        let calls = callback.calls.borrow();
        assert_eq!(calls.len(), TEST_RUNS);
        for (i, call) in calls.iter().enumerate() {
            let i = i as i64;
            assert_eq!(call.0, current_time + interval.mul(i));
            assert_eq!(call.1, current_time + interval.mul(i + 1));
            assert_eq!(call.2, RenderingMode::Normal);
        }
        // The first frame and the last frame each arrive once.
        let frames = received.frames.borrow();
        assert_eq!(frames.len(), 2);
        assert!(Rc::ptr_eq(&frames[0], &test_frame));
        assert!(Rc::ptr_eq(&frames[1], &test_frame_2));
    }
}
