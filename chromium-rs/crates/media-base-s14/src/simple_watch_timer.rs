// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/simple_watch_timer.{h,cc}`.
//!
//! Counts the playing time and calls a tick callback each half second of it.
//! The C++ class uses a `base::RepeatingTimer`. Here the timer is a trait that
//! the caller supplies, and the owner calls `tick` each time the timer fires.

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};

/// The interval between two queries of the current time.
pub const QUERY_INTERVAL: TimeDelta = TimeDelta::from_millis(750);

/// A timer that fires every `interval`, until it is stopped.
pub trait RepeatingTimer {
    /// Returns true while the timer is running.
    fn is_running(&self) -> bool;

    /// Starts firing every `interval`. The owner calls `SimpleWatchTimer::tick`
    /// each time it fires.
    fn start(&mut self, interval: TimeDelta);

    /// Stops the timer.
    fn stop(&mut self);
}

/// Reports the playing time in steps. See the module documentation.
pub struct SimpleWatchTimer<T: RepeatingTimer> {
    tick_cb: Box<dyn FnMut()>,
    get_current_time_cb: Box<dyn FnMut() -> TimeDelta>,
    timer: T,
    unreported_ms: i64,
    last_current_time: TimeDelta,
}

impl<T: RepeatingTimer> SimpleWatchTimer<T> {
    /// Creates a watch timer that calls `tick_cb` and asks `get_current_time_cb`
    /// for the time, and fires through `timer`.
    pub fn new(
        tick_cb: Box<dyn FnMut()>,
        get_current_time_cb: Box<dyn FnMut() -> TimeDelta>,
        timer: T,
    ) -> Self {
        Self {
            tick_cb,
            get_current_time_cb,
            timer,
            unreported_ms: 0,
            last_current_time: TimeDelta::ZERO,
        }
    }

    /// Starts the timer, unless it runs already.
    pub fn start(&mut self) {
        if self.timer.is_running() {
            return;
        }
        self.last_current_time = (self.get_current_time_cb)();
        self.timer.start(QUERY_INTERVAL);
    }

    /// Stops the timer, unless it is stopped already, and reports the time.
    pub fn stop(&mut self) {
        if !self.timer.is_running() {
            return;
        }
        self.timer.stop();
        self.tick();
    }

    /// Adds the time since the last tick, and calls `tick_cb` each time half a
    /// second has been counted. The owner calls this when the timer fires.
    pub fn tick(&mut self) {
        let current_time = (self.get_current_time_cb)();
        let mut duration = TimeDelta::ZERO;
        if self.last_current_time != NO_TIMESTAMP && self.last_current_time != INFINITE_DURATION {
            duration = current_time - self.last_current_time;
        }
        self.last_current_time = current_time;
        if duration > TimeDelta::ZERO && duration < QUERY_INTERVAL.mul(2) {
            self.unreported_ms = self.unreported_ms.saturating_add(duration.in_millis());
        }
        if self.unreported_ms >= 500 {
            self.unreported_ms -= 1000;
            (self.tick_cb)();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// A timer that only records its state.
    #[derive(Default)]
    struct FakeTimer {
        running: Rc<Cell<bool>>,
        intervals: Rc<RefCell<Vec<TimeDelta>>>,
    }

    impl RepeatingTimer for FakeTimer {
        fn is_running(&self) -> bool {
            self.running.get()
        }

        fn start(&mut self, interval: TimeDelta) {
            self.running.set(true);
            self.intervals.borrow_mut().push(interval);
        }

        fn stop(&mut self) {
            self.running.set(false);
        }
    }

    #[test]
    fn ticks_every_half_second_of_play_time() {
        let now = Rc::new(Cell::new(TimeDelta::ZERO));
        let ticks = Rc::new(Cell::new(0));
        let timer = FakeTimer::default();
        let running = Rc::clone(&timer.running);
        let intervals = Rc::clone(&timer.intervals);
        let clock = Rc::clone(&now);
        let tick_count = Rc::clone(&ticks);
        let mut watch = SimpleWatchTimer::new(
            Box::new(move || tick_count.set(tick_count.get() + 1)),
            Box::new(move || clock.get()),
            timer,
        );

        watch.start();
        assert!(running.get());
        assert_eq!(vec![QUERY_INTERVAL], *intervals.borrow());
        // The timer fires every interval. Each tick advances the clock by it.
        for _ in 0..2 {
            now.set(now.get() + QUERY_INTERVAL);
            watch.tick();
        }
        assert_eq!(2, ticks.get());

        // Stopping reports the time that has passed since the last tick.
        now.set(now.get() + TimeDelta::from_millis(100));
        watch.stop();
        assert!(!running.get());
        watch.stop();
        assert_eq!(2, ticks.get());
    }
}
