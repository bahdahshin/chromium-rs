// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/autofill/next_idle_barrier.{h,cc}`.
//!
//! The C++ uses the UI thread's idle callbacks and a one-shot timer. Those are
//! the `UiThreadRuntime` trait here, which the caller supplies.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::time::{TimeDelta, TimeTicks};

/// The UI thread services that the barrier uses: the check that it runs on the
/// UI thread, the one-shot timer, and the callback for the next idle time of the
/// UI thread.
pub trait UiThreadRuntime {
    /// `CHECK_CURRENTLY_ON(content::BrowserThread::UI)`.
    ///
    /// # Panics
    ///
    /// Panics if called on another thread.
    fn check_currently_on_ui_thread(&self);

    /// Runs `task` once after `delay`, on the UI thread (a `base::OneShotTimer`
    /// start).
    fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);

    /// `RegisterOnNextIdleCallback`: runs `callback` the next time the UI thread
    /// becomes idle. It runs while the returned subscription lives.
    fn register_on_next_idle(&self, callback: Box<dyn FnOnce()>) -> Subscription;

    /// `base::TimeTicks::Now()`.
    fn now_ticks(&self) -> TimeTicks;
}

/// `NextIdleBarrier::Data`: the value and the callback subscription. It is kept
/// on the heap, so that it keeps its address.
struct Data {
    runtime: Rc<dyn UiThreadRuntime>,
    /// Whether the UI thread has been idle.
    value: Cell<bool>,
    /// The callback subscription for when the UI thread becomes idle the next
    /// time.
    on_idle_callback_subscription: RefCell<Option<Subscription>>,
}

impl Data {
    /// `Data::OnUiThreadIdle`: sets `value` to true.
    ///
    /// # Panics
    ///
    /// Panics if the value is already set (a C++ `CHECK`).
    fn on_ui_thread_idle(&self, _start_time: TimeTicks) {
        assert!(!self.value.get(), "the UI thread became idle twice");
        self.value.set(true);
    }

    /// `Data::AttemptMeasurement`: registers the callback for the next idle time
    /// of the UI thread. The previous subscription is released first.
    fn attempt_measurement(self: &Rc<Self>) {
        let weak: Weak<Data> = Rc::downgrade(self);
        let start_time = self.runtime.now_ticks();
        let subscription = self.runtime.register_on_next_idle(Box::new(move || {
            if let Some(data) = weak.upgrade() {
                data.on_ui_thread_idle(start_time);
            }
        }));
        // The previous subscription is dropped outside the borrow.
        let previous = self
            .on_idle_callback_subscription
            .borrow_mut()
            .replace(subscription);
        drop(previous);
    }

    /// `Data::StartTimerForMeasurementAttempt`.
    fn start_timer_for_measurement_attempt(self: &Rc<Self>, delay: TimeDelta) {
        let weak: Weak<Data> = Rc::downgrade(self);
        self.runtime.post_delayed(
            delay,
            Box::new(move || {
                if let Some(data) = weak.upgrade() {
                    data.attempt_measurement();
                }
            }),
        );
    }
}

/// `autofill::NextIdleBarrier`: a value that becomes true once a delay has
/// passed and the UI thread has become idle afterwards.
#[derive(Default)]
pub struct NextIdleBarrier {
    data: Option<Rc<Data>>,
}

impl NextIdleBarrier {
    /// `NextIdleBarrier()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `NextIdleBarrier::CreateNextIdleBarrierWithDelay`: returns a barrier that
    /// is evaluated after `delay`. That is, its value becomes true once the
    /// `delay` has passed and the UI thread has become idle afterwards.
    ///
    /// # Panics
    ///
    /// Panics if called off the UI thread.
    pub fn create_next_idle_barrier_with_delay(
        runtime: Rc<dyn UiThreadRuntime>,
        delay: TimeDelta,
    ) -> Self {
        runtime.check_currently_on_ui_thread();
        let data = Rc::new(Data {
            runtime,
            value: Cell::new(false),
            on_idle_callback_subscription: RefCell::new(None),
        });
        data.start_timer_for_measurement_attempt(delay);
        Self { data: Some(data) }
    }

    /// `NextIdleBarrier::value()`: whether the barrier has been passed, i.e.
    /// whether the UI thread has been idle at least once.
    pub fn value(&self) -> bool {
        self.data.as_ref().is_some_and(|data| data.value.get())
    }
}
