// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/pac_retry_throttler.h` and
//! `pac_retry_throttler.cc`.
//!
//! The C++ `base::OneShotTimer` runs `OnRetryScheduleTimerFired` when the
//! delay passes. Here the timer is a trait that the caller supplies. When the
//! delay has passed, the caller calls [`PacRetryThrottler::on_retry_schedule_timer_fired`].
//! `TimeTicks::Now()` is passed in as `now`.

use chromium_base::time::{TimeDelta, TimeTicks};

/// A one-shot timer that the throttler starts. The owner of the timer calls
/// [`PacRetryThrottler::on_retry_schedule_timer_fired`] when it fires.
pub trait OneShotTimer {
    /// `IsRunning`.
    fn is_running(&self) -> bool;

    /// `Start`: the timer runs once after `delay`. A running timer is replaced.
    fn start(&mut self, delay: TimeDelta);

    /// `Stop`: cancels the timer. A stopped timer does nothing.
    fn stop(&mut self);
}

/// The backoff steps: 8s, 32s, 2m, then 4h, which then stays. These match the
/// fetch failure policy in `net/docs/proxy.md`.
const RETRY_INTERVALS: [TimeDelta; 4] = [
    TimeDelta::from_secs(8),
    TimeDelta::from_secs(32),
    TimeDelta::from_minutes(2),
    TimeDelta::from_hours(4),
];

/// `net::PacRetryThrottler`: limits how often a PAC script is reloaded after a
/// runtime failure.
pub struct PacRetryThrottler<T: OneShotTimer> {
    /// Backoff steps applied.
    retry_attempt_count: usize,
    /// Set after a failure in the current load. It stops double scheduling.
    has_failed_during_current_load: bool,
    /// Schedules the reload.
    retry_schedule_timer: T,
    /// The time before which a retry is not made. Null when unset.
    next_retry_time: TimeTicks,
    /// The callback to run when the timer fires.
    on_retry_ready: Option<Box<dyn FnOnce()>>,
}

impl<T: OneShotTimer> PacRetryThrottler<T> {
    /// `PacRetryThrottler()`, with the timer the caller supplies.
    pub fn new(retry_schedule_timer: T) -> Self {
        PacRetryThrottler {
            retry_attempt_count: 0,
            has_failed_during_current_load: false,
            retry_schedule_timer,
            next_retry_time: TimeTicks::default(),
            on_retry_ready: None,
        }
    }

    /// `IsScheduled`: a retry is scheduled.
    pub fn is_scheduled(&self) -> bool {
        self.retry_schedule_timer.is_running()
    }

    /// `IsInBackoffWindow`: `now` is before the next retry time.
    pub fn is_in_backoff_window(&self, now: TimeTicks) -> bool {
        !self.next_retry_time.is_null() && now < self.next_retry_time
    }

    /// `has_failed_during_current_load`.
    pub fn has_failed_during_current_load(&self) -> bool {
        self.has_failed_during_current_load
    }

    /// `ResetRetryState`: clears the throttling and cancels any retry.
    pub fn reset_retry_state(&mut self) {
        self.retry_attempt_count = 0;
        self.has_failed_during_current_load = false;
        self.retry_schedule_timer.stop();
        self.on_retry_ready = None;
        self.next_retry_time = TimeTicks::default();
    }

    /// `OnRuntimeFailure`: records a failure and schedules `on_retry_ready` after
    /// the current backoff delay. Only one backoff is scheduled per resolver
    /// load, until a success. `now` is `TimeTicks::Now()`.
    pub fn on_runtime_failure(&mut self, now: TimeTicks, on_retry_ready: Box<dyn FnOnce()>) {
        // Only schedule one backoff per resolver load until a success.
        if self.has_failed_during_current_load {
            return;
        }
        self.has_failed_during_current_load = true;
        self.schedule_reload_with_delay(now, on_retry_ready);
    }

    /// `OnRetryScheduleTimerFired`: called by the owner of the timer when it
    /// fires. Clears the failure flag, and then runs the callback.
    pub fn on_retry_schedule_timer_fired(&mut self) {
        // Clear the failure flag when the timer fires, to allow new
        // requests and backoffs.
        self.has_failed_during_current_load = false;
        self.next_retry_time = TimeTicks::default();
        if let Some(on_retry_ready) = self.on_retry_ready.take() {
            on_retry_ready();
        }
    }

    /// `CalculateRetryDelay`: the step for the attempt count, which stays at the
    /// last step.
    fn calculate_retry_delay(&self) -> TimeDelta {
        let idx = self.retry_attempt_count.min(RETRY_INTERVALS.len() - 1);
        RETRY_INTERVALS[idx]
    }

    /// `IncrementRetryCount`.
    fn increment_retry_count(&mut self) {
        self.retry_attempt_count += 1;
    }

    /// `ScheduleReloadWithDelay`.
    fn schedule_reload_with_delay(&mut self, now: TimeTicks, on_retry_ready: Box<dyn FnOnce()>) {
        let delay = self.calculate_retry_delay();
        self.increment_retry_count();
        self.next_retry_time = now + delay;
        self.on_retry_ready = Some(on_retry_ready);
        self.retry_schedule_timer.start(delay);
    }
}
