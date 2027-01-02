// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/evdev/libgestures_glue/gesture_timer_provider.h` and `.cc`:
//! the timers that libgestures uses.
//!
//! libgestures is a third-party C library that is not in the source tree, so
//! its `stime_t` is `f64` here (a C `double`). The C `GesturesTimerProvider`
//! table of function pointers is the set of methods of [`GestureTimer`]:
//! `GesturesTimerCreate` is `GestureTimer::new`, `GesturesTimerFree` is drop,
//! `GesturesTimerSet` is [`GestureTimer::set`] and `GesturesTimerCancel` is
//! [`GestureTimer::cancel`].
//!
//! The C++ timer is a `base::OneShotTimer`, which the host owns here. The
//! [`TimerBackend`] trait is what the timer starts and stops, and the host
//! calls [`GestureTimer::on_timer_expired`] when the delay has passed.

use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::TimeDelta;

/// libgestures `stime_t`, a `double` of seconds.
pub type StimeT = f64;

/// `GesturesTimerCallback`: called with the current time; returns the delay of
/// the next run, or a negative value if there is no next run.
pub type GesturesTimerCallback = Box<dyn FnMut(StimeT) -> StimeT>;

/// The scheduling of the one-shot timer that a [`GestureTimer`] uses. The host
/// implements it with its task queue.
pub trait TimerBackend {
    /// `OneShotTimer::Start`: restarts the timer to expire after `delay`.
    fn start(&mut self, delay: TimeDelta);

    /// `OneShotTimer::Stop`: cancels the timer if it runs.
    fn stop(&mut self);
}

/// `struct GesturesTimer`: a timer that libgestures can set and cancel.
pub struct GestureTimer<B: TimerBackend> {
    backend: B,
    callback: Option<GesturesTimerCallback>,
}

impl<B: TimerBackend> GestureTimer<B> {
    /// `GesturesTimerCreate`.
    pub fn new(backend: B) -> Self {
        GestureTimer {
            backend,
            callback: None,
        }
    }

    /// `GestureTimer::Set`: runs `callback` after `delay` seconds. The delay
    /// is converted to microseconds, and truncated as the C++ conversion does.
    pub fn set(&mut self, delay: StimeT, callback: GesturesTimerCallback) {
        self.callback = Some(callback);
        self.backend.start(seconds_to_delta(delay));
    }

    /// `GestureTimer::Cancel`: stops the timer.
    pub fn cancel(&mut self) {
        self.backend.stop();
    }

    /// `GestureTimer::OnTimerExpired`: the host calls this when the timer
    /// expires. It runs the callback with the current time, and starts the
    /// timer again if the callback returns a delay that is not negative.
    pub fn on_timer_expired(&mut self) {
        let Some(callback) = self.callback.as_mut() else {
            return;
        };
        let next_delay = callback(stime_now());
        if next_delay >= 0.0 {
            self.backend.start(seconds_to_delta(next_delay));
        }
    }

    /// The backend of the timer.
    pub fn backend(&self) -> &B {
        &self.backend
    }
}

impl<B: TimerBackend> Drop for GestureTimer<B> {
    /// `GesturesTimerFree` and `~GesturesTimer`: the timer stops when it is
    /// destroyed, as `base::OneShotTimer` stops in its destructor.
    fn drop(&mut self) {
        self.backend.stop();
    }
}

/// `base::Microseconds(delay * base::Time::kMicrosecondsPerSecond)`.
fn seconds_to_delta(seconds: StimeT) -> TimeDelta {
    // The `as` cast truncates toward zero, as the C++ conversion to int64_t
    // does, and saturates where the C++ conversion is undefined.
    TimeDelta::from_micros((seconds * 1_000_000.0) as i64)
}

/// `StimeNow()`: the current time in seconds.
///
/// The C++ reads `CLOCK_MONOTONIC`, and PLOG(FATAL)s if that fails. The std
/// library has no such clock, so the time is measured from the first call in
/// the process. libgestures uses only the differences between times.
pub fn stime_now() -> StimeT {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct FakeBackend {
        started: Vec<TimeDelta>,
        stops: usize,
    }

    impl TimerBackend for FakeBackend {
        fn start(&mut self, delay: TimeDelta) {
            self.started.push(delay);
        }

        fn stop(&mut self) {
            self.stops += 1;
        }
    }

    #[test]
    fn set_converts_seconds_to_microseconds_and_starts() {
        let mut timer = GestureTimer::new(FakeBackend::default());
        timer.set(0.5, Box::new(|_| -1.0));
        assert_eq!(
            timer.backend().started,
            vec![TimeDelta::from_micros(500_000)]
        );
    }

    #[test]
    fn expiry_runs_callback_and_reschedules_only_for_a_non_negative_delay() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&calls);
        let mut timer = GestureTimer::new(FakeBackend::default());
        timer.set(
            0.25,
            Box::new(move |now| {
                seen.borrow_mut().push(now);
                0.125
            }),
        );
        timer.on_timer_expired();
        assert_eq!(calls.borrow().len(), 1);
        assert_eq!(
            timer.backend().started,
            vec![
                TimeDelta::from_micros(250_000),
                TimeDelta::from_micros(125_000)
            ]
        );

        let mut once = GestureTimer::new(FakeBackend::default());
        once.set(0.25, Box::new(|_| -1.0));
        once.on_timer_expired();
        assert_eq!(once.backend().started.len(), 1);
    }

    #[test]
    fn cancel_stops_the_backend() {
        let mut timer = GestureTimer::new(FakeBackend::default());
        timer.cancel();
        assert_eq!(timer.backend().stops, 1);
    }

    #[test]
    fn stime_now_does_not_go_back() {
        let first = stime_now();
        let second = stime_now();
        assert!(second >= first);
    }
}
