// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The clocks of the resource coordinator (`resource_coordinator::NowTicks`,
//! `Now`, `GetTickClock` and `ScopedSetClocksForTesting`).
//!
//! A test can replace the clocks for one thread. The C++ takes raw pointers;
//! here the clocks are shared with `Rc`, so they live as long as the scope.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

thread_local! {
    static TICK_CLOCK_FOR_TESTING: RefCell<Option<Rc<dyn Clock>>> = const { RefCell::new(None) };
    static CLOCK_FOR_TESTING: RefCell<Option<Rc<dyn Clock>>> = const { RefCell::new(None) };
}

/// The start of the process clock, for `TimeTicks::Now()`.
fn process_start() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

/// Converts a duration to `TimeDelta`. A value too large for it saturates.
fn delta_from_duration(duration: std::time::Duration) -> TimeDelta {
    TimeDelta::from_micros(i64::try_from(duration.as_micros()).unwrap_or(i64::MAX))
}

/// Returns the current time. Obtained from the testing tick clock if set, and
/// from the monotonic clock otherwise.
pub fn now_ticks() -> TimeTicks {
    let testing = TICK_CLOCK_FOR_TESTING.with(|clock| clock.borrow().clone());
    match testing {
        Some(clock) => clock.now_ticks(),
        None => TimeTicks::from_origin(delta_from_duration(process_start().elapsed())),
    }
}

/// Returns the current time. Obtained from the testing clock if set, and from
/// the system clock otherwise.
pub fn now() -> Time {
    let testing = CLOCK_FOR_TESTING.with(|clock| clock.borrow().clone());
    match testing {
        Some(clock) => clock.now(),
        None => {
            let since_epoch = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            Time::UNIX_EPOCH + delta_from_duration(since_epoch)
        }
    }
}

/// Returns the testing tick clock, or `None` when none is set.
pub fn get_tick_clock() -> Option<Rc<dyn Clock>> {
    TICK_CLOCK_FOR_TESTING.with(|clock| clock.borrow().clone())
}

/// Sets the testing clock and tick clock for the scope. Dropping the value
/// clears both again. Only one scope may be active on a thread.
///
/// # Panics
///
/// Panics if a scope is already active on this thread (`CHECK`).
#[must_use]
pub struct ScopedSetClocksForTesting {
    _private: (),
}

impl ScopedSetClocksForTesting {
    pub fn new(clock: Option<Rc<dyn Clock>>, tick_clock: Option<Rc<dyn Clock>>) -> Self {
        // Both checks come first, as in the C++, so that a failed check sets nothing.
        assert!(
            TICK_CLOCK_FOR_TESTING.with(|slot| slot.borrow().is_none()),
            "a tick clock is already set"
        );
        assert!(
            CLOCK_FOR_TESTING.with(|slot| slot.borrow().is_none()),
            "a clock is already set"
        );
        TICK_CLOCK_FOR_TESTING.with(|slot| *slot.borrow_mut() = tick_clock);
        CLOCK_FOR_TESTING.with(|slot| *slot.borrow_mut() = clock);
        Self { _private: () }
    }
}

impl Drop for ScopedSetClocksForTesting {
    fn drop(&mut self) {
        // The clocks are taken out first, so that dropping them cannot see
        // a borrow of the slot.
        let tick_clock = TICK_CLOCK_FOR_TESTING.with(|slot| slot.borrow_mut().take());
        let clock = CLOCK_FOR_TESTING.with(|slot| slot.borrow_mut().take());
        drop(tick_clock);
        drop(clock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    #[test]
    fn real_clocks_move_forward() {
        let first = now_ticks();
        let second = now_ticks();
        assert!(second >= first);
        assert!(now() > Time::UNIX_EPOCH);
    }

    #[test]
    fn scope_replaces_the_clocks_and_restores_them() {
        assert!(get_tick_clock().is_none());
        let clock = TestClock::default();
        let ticks_before = clock.now_ticks();
        {
            let _scope = ScopedSetClocksForTesting::new(
                Some(Rc::new(clock.clone())),
                Some(Rc::new(clock.clone())),
            );
            assert_eq!(now_ticks(), ticks_before);
            assert_eq!(now(), clock.now());
            assert!(get_tick_clock().is_some());
            clock.advance(TimeDelta::from_secs(5));
            assert_eq!(now_ticks(), ticks_before + TimeDelta::from_secs(5));
        }
        assert!(get_tick_clock().is_none());
    }

    #[test]
    fn a_second_scope_on_the_same_thread_panics() {
        let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
        let _first = ScopedSetClocksForTesting::new(Some(clock.clone()), Some(clock.clone()));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _second = ScopedSetClocksForTesting::new(Some(clock.clone()), Some(clock.clone()));
        }));
        assert!(result.is_err());
    }
}
