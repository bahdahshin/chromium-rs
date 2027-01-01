// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/animation/animation_runner.h` and `.cc`: the runner that calls a
//! step function periodically to drive an animation.
//!
//! The C++ `DefaultAnimationRunner` uses a `base::OneShotTimer` and
//! `base::TimeTicks::Now()`. Here both are taken from a [`TaskQueue`], which is
//! the timer and the clock of `chromium-base`. The caller passes it in, since
//! there is no current sequence to take it from.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// The step callback of a runner: `base::RepeatingCallback<void(base::TimeTicks)>`.
pub type StepCallback = Rc<dyn Fn(TimeTicks)>;

/// The state that every runner keeps: the step callback, `step_` in C++.
#[derive(Default)]
pub struct AnimationRunnerCore {
    step: RefCell<Option<StepCallback>>,
}

impl AnimationRunnerCore {
    fn set_step(&self, step: StepCallback) {
        // The old callback is dropped after the borrow ends, since dropping it
        // can run code.
        let old = self.step.replace(Some(step));
        drop(old);
    }

    /// # Panics
    ///
    /// Panics if no step callback is set, as the C++ `CHECK(!is_null())` of
    /// `RepeatingCallback::Run` does.
    fn run_step(&self, tick: TimeTicks) {
        // Copy the callback out first, so that it may call `start` or `stop`
        // while it runs.
        let step = self.step.borrow().clone();
        match step {
            Some(step) => step(tick),
            None => panic!("AnimationRunner::Step without a step callback"),
        }
    }

    fn is_null(&self) -> bool {
        self.step.borrow().is_none()
    }
}

/// `gfx::AnimationRunner`. Subclasses implement [`AnimationRunner::core`],
/// [`AnimationRunner::stop`] and [`AnimationRunner::on_start`].
pub trait AnimationRunner {
    /// The state of the runner, which the provided methods use.
    fn core(&self) -> &AnimationRunnerCore;

    /// Called when subclasses don't need to call `step` anymore.
    fn stop(&self);

    /// Called when subclasses should start calling `step` periodically to
    /// drive the animation.
    fn on_start(&self, min_interval: TimeDelta, elapsed: TimeDelta);

    /// Sets the provided `step` callback, then calls `on_start` with the
    /// provided `min_interval` and `elapsed` time to allow the subclass to
    /// actually begin animating.
    fn start(&self, min_interval: TimeDelta, elapsed: TimeDelta, step: StepCallback) {
        self.core().set_step(step);
        self.on_start(min_interval, elapsed);
    }

    /// Advances the animation based on `tick`.
    fn step(&self, tick: TimeTicks) {
        self.core().run_step(tick);
    }

    /// Whether no step callback is set.
    fn step_is_null_for_testing(&self) -> bool {
        self.core().is_null()
    }

    /// Advances the animation manually, for testing.
    fn set_animation_time_for_testing(&self, time: TimeTicks) {
        self.core().run_step(time);
    }
}

/// State shared with the timer task. The task holds a `Weak` to it, so the
/// queue does not keep the runner alive.
struct DefaultInner {
    core: AnimationRunnerCore,
    queue: TaskQueue,
    /// The pending timer task, if the timer is running.
    timer: Cell<Option<TaskId>>,
    min_interval: Cell<TimeDelta>,
}

impl Drop for DefaultInner {
    fn drop(&mut self) {
        // `~OneShotTimer` stops the timer.
        if let Some(id) = self.timer.take() {
            self.queue.cancel(id);
        }
    }
}

/// `DefaultAnimationRunner`: calls `step` from a timer of a task queue.
pub struct DefaultAnimationRunner {
    inner: Rc<DefaultInner>,
}

impl DefaultAnimationRunner {
    fn new(queue: TaskQueue) -> Self {
        Self {
            inner: Rc::new(DefaultInner {
                core: AnimationRunnerCore::default(),
                queue,
                timer: Cell::new(None),
                min_interval: Cell::new(TimeDelta::ZERO),
            }),
        }
    }
}

/// `base::OneShotTimer::Start` with `OnTimerTick` as the callback. A timer that
/// is already running is replaced.
fn start_timer(inner: &Rc<DefaultInner>, delay: TimeDelta) {
    let weak: Weak<DefaultInner> = Rc::downgrade(inner);
    let id = inner.queue.post_delayed(delay, move || {
        if let Some(inner) = weak.upgrade() {
            on_timer_tick(&inner);
        }
    });
    if let Some(old) = inner.timer.replace(Some(id)) {
        inner.queue.cancel(old);
    }
}

fn on_timer_tick(inner: &Rc<DefaultInner>) {
    // The timer has fired, so it is no longer running.
    inner.timer.set(None);
    // This is effectively a repeating timer. Restart it before `step` runs, in
    // case `step` calls `stop`.
    start_timer(inner, inner.min_interval.get());
    inner.core.run_step(inner.queue.now_ticks());
}

impl AnimationRunner for DefaultAnimationRunner {
    fn core(&self) -> &AnimationRunnerCore {
        &self.inner.core
    }

    fn stop(&self) {
        if let Some(id) = self.inner.timer.take() {
            self.inner.queue.cancel(id);
        }
    }

    fn on_start(&self, min_interval: TimeDelta, elapsed: TimeDelta) {
        self.inner.min_interval.set(min_interval);
        start_timer(&self.inner, min_interval - elapsed);
    }
}

/// `AnimationRunner::CreateDefaultAnimationRunner`: a runner whose timer is
/// on `queue`. The runner is shared, so that a step callback can refer to it
/// through a `Weak`.
pub fn create_default_animation_runner(queue: TaskQueue) -> Rc<dyn AnimationRunner> {
    Rc::new(DefaultAnimationRunner::new(queue))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_during_step() {
        let queue = TaskQueue::default();
        let runner = create_default_animation_runner(queue.clone());
        let delay = TimeDelta::from_millis(20);
        let call_count = Rc::new(Cell::new(0));

        let count = Rc::clone(&call_count);
        let weak_runner = Rc::downgrade(&runner);
        runner.start(
            delay,
            TimeDelta::ZERO,
            Rc::new(move |_ticks| {
                count.set(count.get() + 1);
                if let Some(runner) = weak_runner.upgrade() {
                    runner.stop();
                }
            }),
        );
        assert_eq!(0, call_count.get());
        queue.fast_forward_by(delay);
        assert_eq!(1, call_count.get());
        queue.fast_forward_by(delay);
        assert_eq!(1, call_count.get());
    }

    #[test]
    fn step_is_null_until_started() {
        let queue = TaskQueue::default();
        let runner = create_default_animation_runner(queue);
        assert!(runner.step_is_null_for_testing());
        runner.start(TimeDelta::from_millis(10), TimeDelta::ZERO, Rc::new(|_| {}));
        assert!(!runner.step_is_null_for_testing());
        runner.stop();
    }

    #[test]
    fn elapsed_time_shortens_the_first_interval() {
        let queue = TaskQueue::default();
        let runner = create_default_animation_runner(queue.clone());
        let call_count = Rc::new(Cell::new(0));
        let count = Rc::clone(&call_count);
        runner.start(
            TimeDelta::from_millis(20),
            TimeDelta::from_millis(15),
            Rc::new(move |_| count.set(count.get() + 1)),
        );
        queue.fast_forward_by(TimeDelta::from_millis(4));
        assert_eq!(0, call_count.get());
        queue.fast_forward_by(TimeDelta::from_millis(1));
        assert_eq!(1, call_count.get());
        queue.fast_forward_by(TimeDelta::from_millis(20));
        assert_eq!(2, call_count.get());
        runner.stop();
    }

    #[test]
    fn set_animation_time_for_testing_runs_the_step() {
        let queue = TaskQueue::default();
        let runner = create_default_animation_runner(queue);
        let seen = Rc::new(Cell::new(TimeTicks::default()));
        let sink = Rc::clone(&seen);
        runner.start(
            TimeDelta::from_millis(10),
            TimeDelta::ZERO,
            Rc::new(move |ticks| sink.set(ticks)),
        );
        let time = TimeTicks::from_origin(TimeDelta::from_millis(77));
        runner.set_animation_time_for_testing(time);
        assert_eq!(time, seen.get());
        runner.stop();
    }

    #[test]
    #[should_panic(expected = "without a step callback")]
    fn stepping_before_start_panics() {
        let queue = TaskQueue::default();
        let runner = create_default_animation_runner(queue);
        runner.set_animation_time_for_testing(TimeTicks::default());
    }
}
