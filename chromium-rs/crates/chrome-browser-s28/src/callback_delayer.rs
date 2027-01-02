// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/web_apps/isolated_web_apps/callback_delayer.h`
//! and `.cc`.
//!
//! The `base::RepeatingTimer` that ticks at 60 Hz is a task that re-arms itself
//! on the [`TaskQueue`], and `base::ElapsedTimer` is read from the queue's
//! ticks.
//!
//! The C++ template `StartDelayingCallback<Args...>` is a generic method here:
//! the arguments are one tuple type `A`, which is `()` for no arguments.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `kRefreshRateHz`.
const REFRESH_RATE_HZ: i64 = 60;

/// `web_app::Stopwatch`: measures time that can be paused.
#[derive(Debug, Default)]
struct Stopwatch {
    previously_elapsed: TimeDelta,
    /// The time the running timer started, if it is running.
    started_at: Option<TimeTicks>,
}

impl Stopwatch {
    /// `Start()`: does nothing if already running.
    fn start(&mut self, now: TimeTicks) {
        if self.started_at.is_none() {
            self.started_at = Some(now);
        }
    }

    /// `Pause()`: does nothing if not running.
    fn pause(&mut self, now: TimeTicks) {
        if let Some(started_at) = self.started_at.take() {
            let total = self.previously_elapsed.in_micros() + (now - started_at).in_micros();
            self.previously_elapsed = TimeDelta::from_micros(total);
        }
    }

    /// `Elapsed()`.
    fn elapsed(&self, now: TimeTicks) -> TimeDelta {
        match self.started_at {
            Some(started_at) => self.previously_elapsed + (now - started_at),
            None => self.previously_elapsed,
        }
    }
}

/// `web_app::CallbackDelayer`.
pub struct CallbackDelayer {
    this: Weak<Self>,
    queue: TaskQueue,
    duration: TimeDelta,
    progress_pause_percentage: f64,
    progress_callback: Rc<dyn Fn(f64)>,
    started: Cell<bool>,
    stopwatch: RefCell<Stopwatch>,
    complete_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    /// The pending tick of the repeating timer, if running.
    repeating_timer: RefCell<Option<TaskId>>,
}

impl CallbackDelayer {
    /// `CallbackDelayer(duration, progress_pause_percentage, progress_callback)`.
    pub fn new(
        queue: TaskQueue,
        duration: TimeDelta,
        progress_pause_percentage: f64,
        progress_callback: Rc<dyn Fn(f64)>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            queue,
            duration,
            progress_pause_percentage,
            progress_callback,
            started: Cell::new(false),
            stopwatch: RefCell::new(Stopwatch::default()),
            complete_callback: RefCell::new(None),
            repeating_timer: RefCell::new(None),
        })
    }

    /// `StartDelayingCallback()`: starts the timer, and returns a callback that
    /// runs `callback` with its arguments once the delay has been reached.
    /// Running it also unpauses the timer, if needed.
    ///
    /// # Panics
    ///
    /// Panics if called twice, as the C++ `CHECK` does.
    pub fn start_delaying_callback<A: 'static>(
        &self,
        callback: Box<dyn FnOnce(A)>,
    ) -> Box<dyn FnOnce(A)> {
        assert!(!self.started.get(), "CallbackDelayer: started twice");
        self.started.set(true);
        self.start_timer();
        let weak = self.this.clone();
        Box::new(move |args: A| {
            if let Some(delayer) = weak.upgrade() {
                delayer.bind_arguments(callback, args);
            }
        })
    }

    /// `BindArguments()`: stores the callback with its arguments, and restarts
    /// the timer.
    fn bind_arguments<A: 'static>(&self, callback: Box<dyn FnOnce(A)>, args: A) {
        *self.complete_callback.borrow_mut() = Some(Box::new(move || callback(args)));
        self.start_timer();
    }

    /// `StartTimer()`.
    fn start_timer(&self) {
        let now = self.queue.now_ticks();
        self.stopwatch.borrow_mut().start(now);
        self.arm_tick();
    }

    /// Arms the next tick of the repeating timer, replacing a pending one.
    fn arm_tick(&self) {
        let weak = self.this.clone();
        let period = TimeDelta::from_micros(1_000_000 / REFRESH_RATE_HZ);
        let id = self.queue.post_delayed(period, move || {
            if let Some(delayer) = weak.upgrade() {
                delayer.on_timer_tick();
            }
        });
        let previous = self.repeating_timer.borrow_mut().replace(id);
        if let Some(previous) = previous {
            self.queue.cancel(previous);
        }
    }

    /// `repeating_timer_.Stop()`.
    fn stop_tick(&self) {
        let previous = self.repeating_timer.borrow_mut().take();
        if let Some(previous) = previous {
            self.queue.cancel(previous);
        }
    }

    /// `OnTimerTick()`.
    fn on_timer_tick(&self) {
        // The tick has run, so there is no pending one.
        self.repeating_timer.borrow_mut().take();
        let now = self.queue.now_ticks();
        let elapsed = self.stopwatch.borrow().elapsed(now);
        // InMillisecondsRoundedUp().
        let elapsed_ms = elapsed.in_micros().saturating_add(999) / 1000;
        let progress = elapsed_ms as f64 / (self.duration.in_micros() as f64 / 1000.0);
        let callback = Rc::clone(&self.progress_callback);
        callback(progress);
        if progress >= 1.0 {
            let complete = self.complete_callback.borrow_mut().take();
            let Some(complete) = complete else {
                panic!("CallbackDelayer: completed without a callback");
            };
            self.stop_tick();
            complete();
            return;
        }
        let paused_before_complete =
            progress >= self.progress_pause_percentage && self.complete_callback.borrow().is_none();
        if paused_before_complete {
            self.stopwatch.borrow_mut().pause(now);
            self.stop_tick();
        } else {
            self.arm_tick();
        }
    }
}

impl Drop for CallbackDelayer {
    fn drop(&mut self) {
        // The repeating timer stops with the object, as `base::RepeatingTimer`
        // does when it is destroyed.
        if let Some(id) = self.repeating_timer.get_mut().take() {
            self.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct Fixture {
        queue: TaskQueue,
        progress_update_count: Rc<Cell<i32>>,
        last_progress: Rc<Cell<f64>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                progress_update_count: Rc::new(Cell::new(0)),
                last_progress: Rc::new(Cell::new(0.0)),
            }
        }

        fn progress_callback(&self) -> Rc<dyn Fn(f64)> {
            let count = Rc::clone(&self.progress_update_count);
            let last = Rc::clone(&self.last_progress);
            Rc::new(move |progress: f64| {
                count.set(count.get() + 1);
                last.set(progress);
            })
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }
    }

    #[test]
    fn progress_callback_called() {
        let fixture = Fixture::new();
        let completed = Rc::new(Cell::new(false));
        let done = Rc::clone(&completed);
        let delayer = CallbackDelayer::new(
            fixture.queue.clone(),
            TimeDelta::from_secs(2),
            0.8,
            fixture.progress_callback(),
        );
        delayer.start_delaying_callback::<()>(Box::new(move |()| done.set(true)))(());
        fixture.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(fixture.progress_update_count.get(), 60);
        assert_eq!(fixture.last_progress.get(), 0.5);
    }

    #[test]
    fn callback_delayed() {
        let fixture = Fixture::new();
        let completed = Rc::new(Cell::new(false));
        let done = Rc::clone(&completed);
        let delayer = CallbackDelayer::new(
            fixture.queue.clone(),
            TimeDelta::from_secs(2),
            0.8,
            fixture.progress_callback(),
        );
        let callback = delayer.start_delaying_callback::<()>(Box::new(move |()| done.set(true)));
        callback(());
        assert!(!completed.get());
        fixture.fast_forward_by(TimeDelta::from_secs(1));
        assert!(!completed.get());
        fixture.fast_forward_by(TimeDelta::from_secs(2));
        assert!(completed.get());
    }

    #[test]
    fn progress_pauses_if_callback_not_called() {
        let fixture = Fixture::new();
        let completed = Rc::new(Cell::new(false));
        let done = Rc::clone(&completed);
        let delayer = CallbackDelayer::new(
            fixture.queue.clone(),
            TimeDelta::from_secs(2),
            0.8,
            fixture.progress_callback(),
        );
        let callback = delayer.start_delaying_callback::<()>(Box::new(move |()| done.set(true)));
        fixture.fast_forward_by(TimeDelta::from_secs(3));
        assert!(!completed.get());
        assert_eq!(fixture.last_progress.get(), 0.8);
        let pre_pause_progress_update_count = fixture.progress_update_count.get();
        callback(());
        fixture.fast_forward_by(TimeDelta::from_secs(1));
        assert!(completed.get());
        // 20% of 2s at 60hz.
        assert_eq!(
            fixture.progress_update_count.get() - pre_pause_progress_update_count,
            24
        );
        assert_eq!(fixture.last_progress.get(), 1.0);
    }
}
