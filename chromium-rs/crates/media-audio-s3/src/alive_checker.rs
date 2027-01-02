// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/alive_checker.h` and `.cc`.
//!
//! The checker runs a periodic check on a task queue. When the client stops
//! calling [`AliveChecker::notify_alive`] for longer than the timeout, the
//! dead callback runs once. Checks pause while the system is suspended.
//!
//! Differences from the C++:
//! - The timer is a chain of delayed tasks on the [`TaskQueue`] given to the
//!   constructor, because this port has no `RepeatingTimer`. The timer is
//!   cancelled when the checker is dropped.
//! - Time is read from the queue's clock. [`AliveChecker::notify_alive`] must
//!   be called on the thread that owns the queue. The atomics are kept for the
//!   same reason as in the C++, which is that the notification is cheap.
//! - The power monitor is passed in as `Rc<dyn PowerMonitorSource>`, because
//!   this port has no global `PowerMonitor`. Passing `None` with pausing enabled
//!   is a contract violation, and it panics.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use media_capabilities_s2::power_observer_helper::PowerObserverHelper;
use services_device_s2::power_monitor_message_broadcaster::PowerMonitorSource;

/// `PowerObserverHelperFactoryCallback`: creates the power observer helper
/// from the suspend and resume callbacks.
pub type PowerObserverHelperFactoryCallback =
    Box<dyn FnOnce(Box<dyn Fn()>, Box<dyn Fn()>) -> PowerObserverHelper>;

/// The shared state that `notify_alive` writes.
struct Shared {
    /// `last_alive_notification_time_`, in microseconds since the origin.
    last_alive_notification_micros: AtomicI64,
    /// `notified_alive_`. Only written when `stop_at_first_alive_notification`.
    notified_alive: AtomicBool,
}

struct Inner {
    queue: TaskQueue,
    shared: Arc<Shared>,
    check_interval: TimeDelta,
    timeout: TimeDelta,
    stop_at_first_alive_notification: bool,
    detected_dead: Cell<bool>,
    dead_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `check_alive_timer_`. `Some` while the timer runs.
    check_alive_timer: Cell<Option<TaskId>>,
    started: Cell<bool>,
    /// `power_observer_`.
    power_observer: RefCell<Option<PowerObserverHelper>>,
}

/// Checks that a client is alive.
pub struct AliveChecker {
    inner: Rc<Inner>,
}

impl AliveChecker {
    /// The constructor with `pause_check_during_suspend`. When it is true, the
    /// checks pause during suspend, using `power_monitor`. `power_monitor` must
    /// be `None` when it is false.
    ///
    /// `check_interval` must be positive and less than `timeout`.
    pub fn new(
        queue: TaskQueue,
        dead_callback: impl FnOnce() + 'static,
        check_interval: TimeDelta,
        timeout: TimeDelta,
        stop_at_first_alive_notification: bool,
        pause_check_during_suspend: bool,
        power_monitor: Option<Rc<dyn PowerMonitorSource>>,
    ) -> Self {
        let factory: Option<PowerObserverHelperFactoryCallback> = if pause_check_during_suspend {
            let monitor = power_monitor.expect("pause_check_during_suspend needs a power monitor");
            Some(Box::new(move |suspend, resume| {
                PowerObserverHelper::new(monitor, suspend, resume)
            }))
        } else {
            assert!(
                power_monitor.is_none(),
                "a power monitor needs pause_check_during_suspend"
            );
            None
        };
        Self::create(
            queue,
            Box::new(dead_callback),
            check_interval,
            timeout,
            stop_at_first_alive_notification,
            factory,
        )
    }

    /// The constructor with a power observer helper factory. The factory is
    /// run here, and pausing is on.
    pub fn with_power_observer_factory(
        queue: TaskQueue,
        dead_callback: impl FnOnce() + 'static,
        check_interval: TimeDelta,
        timeout: TimeDelta,
        stop_at_first_alive_notification: bool,
        power_observer_helper_factory_callback: PowerObserverHelperFactoryCallback,
    ) -> Self {
        Self::create(
            queue,
            Box::new(dead_callback),
            check_interval,
            timeout,
            stop_at_first_alive_notification,
            Some(power_observer_helper_factory_callback),
        )
    }

    fn create(
        queue: TaskQueue,
        dead_callback: Box<dyn FnOnce()>,
        check_interval: TimeDelta,
        timeout: TimeDelta,
        stop_at_first_alive_notification: bool,
        power_observer_helper_factory_callback: Option<PowerObserverHelperFactoryCallback>,
    ) -> Self {
        assert!(check_interval > TimeDelta::ZERO);
        assert!(timeout > check_interval);
        let shared = Arc::new(Shared {
            last_alive_notification_micros: AtomicI64::new(0),
            notified_alive: AtomicBool::new(false),
        });
        let power_observer = power_observer_helper_factory_callback.map(|factory| {
            // The resume callback resets the last alive time, so the client
            // is not declared dead because of the suspend.
            let resume_shared = Arc::clone(&shared);
            let resume_queue = queue.clone();
            factory(
                Box::new(|| {}),
                Box::new(move || {
                    set_last_alive_notification_time_to_now(&resume_shared, &resume_queue)
                }),
            )
        });
        Self {
            inner: Rc::new(Inner {
                queue,
                shared,
                check_interval,
                timeout,
                stop_at_first_alive_notification,
                detected_dead: Cell::new(false),
                dead_callback: RefCell::new(Some(dead_callback)),
                check_alive_timer: Cell::new(None),
                started: Cell::new(false),
                power_observer: RefCell::new(power_observer),
            }),
        }
    }

    /// `Start`. Starts checking. Must only be called once.
    pub fn start(&self) {
        assert!(!self.inner.started.get(), "start must be called once");
        self.inner.started.set(true);
        set_last_alive_notification_time_to_now(&self.inner.shared, &self.inner.queue);
        schedule_check(&self.inner);
    }

    /// `DetectedDead`. True once the dead callback has run.
    pub fn detected_dead(&self) -> bool {
        self.inner.detected_dead.get()
    }

    /// `NotifyAlive`. Called regularly by the client to say it is alive.
    pub fn notify_alive(&self) {
        set_last_alive_notification_time_to_now(&self.inner.shared, &self.inner.queue);
        // `notified_alive` is only needed when stopping at the first
        // notification. Otherwise liveness is tracked by the time alone.
        if self.inner.stop_at_first_alive_notification {
            self.inner
                .shared
                .notified_alive
                .store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for AliveChecker {
    fn drop(&mut self) {
        if let Some(id) = self.inner.check_alive_timer.take() {
            self.inner.queue.cancel(id);
        }
    }
}

/// Posts the next check, one `check_interval` later. Stands in for
/// `base::RepeatingTimer`.
fn schedule_check(inner: &Rc<Inner>) {
    let weak: Weak<Inner> = Rc::downgrade(inner);
    let id = inner.queue.post_delayed(inner.check_interval, move || {
        if let Some(inner) = weak.upgrade() {
            // The timer has fired, so its id is no longer pending.
            inner.check_alive_timer.set(None);
            if check_if_alive(&inner) {
                schedule_check(&inner);
            }
        }
    });
    inner.check_alive_timer.set(Some(id));
}

/// `CheckIfAlive`. Returns true when the timer should keep running.
fn check_if_alive(inner: &Inner) -> bool {
    // Checks are paused while suspending. The flag is checked, not the timer
    // stopped, so that the checks continue after the resume.
    if let Some(helper) = inner.power_observer.borrow().as_ref() {
        if helper.is_suspending() {
            return true;
        }
    }

    // Stop checking when configured to stop at the first alive notification.
    if inner.stop_at_first_alive_notification && inner.shared.notified_alive.load(Ordering::Relaxed)
    {
        return false;
    }

    let now = inner.queue.now_ticks();
    let last = TimeTicks::from_origin(TimeDelta::from_micros(
        inner
            .shared
            .last_alive_notification_micros
            .load(Ordering::Relaxed),
    ));
    if now - last > inner.timeout {
        inner.detected_dead.set(true);
        let callback = inner.dead_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
        return false;
    }
    true
}

/// `SetLastAliveNotificationTimeToNow`.
fn set_last_alive_notification_time_to_now(shared: &Shared, queue: &TaskQueue) {
    shared.last_alive_notification_micros.store(
        queue.now_ticks().since_origin().in_micros(),
        Ordering::Relaxed,
    );
}

#[cfg(test)]
mod tests;
