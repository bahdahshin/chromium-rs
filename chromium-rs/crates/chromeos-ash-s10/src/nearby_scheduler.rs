// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/nearby/common/scheduling/nearby_scheduler.h` and
//! `.cc`: a scheduler that tells its owner when a request is ready.
//!
//! The C++ base class keeps `is_running_` and the callback. Here that state is
//! [`NearbySchedulerBase`], returned by [`NearbyScheduler::base`]. The subclasses
//! implement the rest of the trait.

use std::cell::Cell;

use chromium_base::time::{Time, TimeDelta};

/// The state of every scheduler: the C++ members of the base class.
pub struct NearbySchedulerBase {
    is_running: Cell<bool>,
    callback: Box<dyn Fn()>,
}

impl NearbySchedulerBase {
    /// `NearbyScheduler(callback)`. The scheduler starts stopped.
    pub fn new(callback: Box<dyn Fn()>) -> Self {
        Self {
            is_running: Cell::new(false),
            callback,
        }
    }
}

/// `nearby::NearbyScheduler`. Scheduling begins at `start`, and stops at `stop`.
///
/// An immediate request, which bypasses the schedule, is made by
/// [`Self::make_immediate_request`]. The owner calls [`Self::handle_result`] when an
/// attempt finishes, so that the next attempts are scheduled.
pub trait NearbyScheduler {
    /// The state of the base class.
    fn base(&self) -> &NearbySchedulerBase;

    /// `OnStart`: the subclass starts its schedule.
    fn on_start(&self);

    /// `OnStop`: the subclass stops its schedule.
    fn on_stop(&self);

    /// Makes a request that runs as soon as possible.
    fn make_immediate_request(&self);

    /// Processes the result of the previous request, and schedules the next one.
    fn handle_result(&self, success: bool);

    /// Recomputes the time until the next request from
    /// [`Self::get_time_until_next_request`]. Idempotent, and rarely needed.
    fn reschedule(&self);

    /// The time of the last known successful request, or `None` if none succeeded.
    fn get_last_success_time(&self) -> Option<Time>;

    /// The time until the next scheduled request, or `None` if none is scheduled.
    fn get_time_until_next_request(&self) -> Option<TimeDelta>;

    /// Whether the owner was alerted of a request and `handle_result` has not been
    /// called yet.
    fn is_waiting_for_result(&self) -> bool;

    /// The number of times the current request type has failed in a row. A success
    /// or a fresh request resets it.
    fn get_num_consecutive_failures(&self) -> usize;

    /// `is_running()`.
    fn is_running(&self) -> bool {
        self.base().is_running.get()
    }

    /// `Start()`.
    fn start(&self) {
        debug_assert!(!self.base().is_running.get());
        self.base().is_running.set(true);
        self.on_start();
    }

    /// `Stop()`.
    fn stop(&self) {
        debug_assert!(self.base().is_running.get());
        self.base().is_running.set(false);
        self.on_stop();
    }

    /// `NotifyOfRequest()`: alerts the owner that a request is ready.
    fn notify_of_request(&self) {
        (self.base().callback)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    /// A scheduler that records the hooks it gets.
    struct FakeScheduler {
        base: NearbySchedulerBase,
        starts: Cell<u32>,
        stops: Cell<u32>,
    }

    impl NearbyScheduler for FakeScheduler {
        fn base(&self) -> &NearbySchedulerBase {
            &self.base
        }
        fn on_start(&self) {
            self.starts.set(self.starts.get() + 1);
        }
        fn on_stop(&self) {
            self.stops.set(self.stops.get() + 1);
        }
        fn make_immediate_request(&self) {}
        fn handle_result(&self, _success: bool) {}
        fn reschedule(&self) {}
        fn get_last_success_time(&self) -> Option<Time> {
            None
        }
        fn get_time_until_next_request(&self) -> Option<TimeDelta> {
            None
        }
        fn is_waiting_for_result(&self) -> bool {
            false
        }
        fn get_num_consecutive_failures(&self) -> usize {
            0
        }
    }

    #[test]
    fn start_stop_and_notify() {
        let notified = Rc::new(Cell::new(0));
        let counter = Rc::clone(&notified);
        let scheduler = FakeScheduler {
            base: NearbySchedulerBase::new(Box::new(move || counter.set(counter.get() + 1))),
            starts: Cell::new(0),
            stops: Cell::new(0),
        };
        assert!(!scheduler.is_running());
        scheduler.start();
        assert!(scheduler.is_running());
        assert_eq!(1, scheduler.starts.get());
        scheduler.notify_of_request();
        assert_eq!(1, notified.get());
        scheduler.stop();
        assert!(!scheduler.is_running());
        assert_eq!(1, scheduler.stops.get());
    }
}
