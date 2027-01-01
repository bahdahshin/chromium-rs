// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/web_apps/progress_delay.{h,cc}`.
//!
//! `base::RepeatingTimer` is a task of the [`TaskQueue`] that re-posts itself,
//! and `WeakPtr` is a `Weak` to the object. The C++ reads the command line of
//! the process for `switches::kTestType`. Here the caller gives that value as
//! `is_test_type`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// The callback of the progress: `Some(progress)` for a step, and `None` when
/// the delay is complete.
pub type ProgressCallback = Rc<dyn Fn(Option<f64>)>;

struct State {
    /// The callback of `Start`.
    progress_callback: Option<ProgressCallback>,
    /// The number of the next step.
    next_step: i32,
    /// The task of the timer, while it runs.
    timer: Option<TaskId>,
}

/// `web_app::ProgressDelay`: reports the progress of a delay in steps.
pub struct ProgressDelay {
    /// Zero for tests, to prevent flakiness and speed up test execution.
    delay_time: TimeDelta,
    total_steps: i32,
    queue: TaskQueue,
    state: RefCell<State>,
}

impl ProgressDelay {
    /// Creates a delay that runs on `queue`. `is_test_type` says whether the
    /// process runs with the `test-type` switch, in which case the delay is
    /// zero.
    pub fn new(
        delay_time: TimeDelta,
        total_steps: i32,
        queue: TaskQueue,
        is_test_type: bool,
    ) -> Rc<Self> {
        Rc::new(Self {
            delay_time: if is_test_type {
                TimeDelta::ZERO
            } else {
                delay_time
            },
            total_steps,
            queue,
            state: RefCell::new(State {
                progress_callback: None,
                next_step: 1,
                timer: None,
            }),
        })
    }

    /// Starts the delay. The callback gets the progress of each step, and then
    /// `None` when the delay is complete.
    ///
    /// # Panics
    ///
    /// Panics if the delay has a time and `total_steps` is not positive.
    pub fn start(self: &Rc<Self>, progress_callback: impl Fn(Option<f64>) + 'static) {
        let progress_callback: ProgressCallback = Rc::new(progress_callback);
        self.state.borrow_mut().progress_callback = Some(Rc::clone(&progress_callback));

        if self.delay_time == TimeDelta::ZERO {
            progress_callback(Some(1.0));
            progress_callback(None);
            return;
        }

        assert!(self.total_steps > 0, "the delay needs at least one step");
        let period =
            TimeDelta::from_micros(self.delay_time.in_micros() / i64::from(self.total_steps));
        let id = self.post_tick(period);
        self.state.borrow_mut().timer = Some(id);
    }

    /// Reports that the delay is complete, by calling the callback with no
    /// progress.
    pub fn delay_complete(&self) {
        let callback = self.state.borrow().progress_callback.clone();
        if let Some(callback) = callback {
            callback(None);
        }
    }

    /// Posts the next tick of the timer, which is repeated every `period`.
    fn post_tick(self: &Rc<Self>, period: TimeDelta) -> TaskId {
        let this: Weak<Self> = Rc::downgrade(self);
        self.queue.post_delayed(period, move || {
            if let Some(this) = this.upgrade() {
                this.on_timer_tick(period);
            }
        })
    }

    /// `OnTimerTick`. The timer is posted again before the callback runs, so
    /// that a stop from the callback cancels it.
    fn on_timer_tick(self: &Rc<Self>, period: TimeDelta) {
        let next = self.post_tick(period);
        let (callback, step) = {
            let mut state = self.state.borrow_mut();
            let previous = state.timer.replace(next);
            let step = state.next_step;
            let callback = state.progress_callback.clone();
            // The task that runs now has finished, so its id is not kept.
            let _ = previous;
            (callback, step)
        };
        let progress = f64::from(step) * 1.0 / f64::from(self.total_steps);
        if let Some(callback) = callback {
            callback(Some(progress));
        }
        if step >= self.total_steps {
            self.stop_timer();
            self.delay_complete();
        }
        self.state.borrow_mut().next_step += 1;
    }

    /// Stops the timer, if it runs.
    fn stop_timer(&self) {
        let id = self.state.borrow_mut().timer.take();
        if let Some(id) = id {
            self.queue.cancel(id);
        }
    }
}

impl Drop for ProgressDelay {
    /// Destroying the delay stops the timer, as destroying the C++ timer does.
    fn drop(&mut self) {
        let id = self.state.get_mut().timer.take();
        if let Some(id) = id {
            self.queue.cancel(id);
        }
    }
}
