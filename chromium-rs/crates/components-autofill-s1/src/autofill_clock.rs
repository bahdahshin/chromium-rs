// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_clock.{h,cc}`.
//!
//! The C++ keeps the test clock in a global pointer. Here it is per thread,
//! because tests run on several threads. A clock is set with
//! [`AutofillClock::set_test_clock_for_test`].

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

thread_local! {
    static TEST_CLOCK: RefCell<Option<Rc<dyn Clock>>> = const { RefCell::new(None) };
}

/// `base::DefaultClock`: the system clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        system_time_now()
    }

    fn now_ticks(&self) -> TimeTicks {
        ticks_now()
    }
}

/// `base::TimeTicks::Now()`. The origin is a fixed point in the process, one
/// second before the first call, so that no tick is the null value. Only
/// differences of these values are used.
pub(crate) fn ticks_now() -> TimeTicks {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);
    let elapsed = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_secs(1) + TimeDelta::from_micros(elapsed))
}

/// `base::Time::Now()`: the system clock, to the microsecond, as the C++
/// `gettimeofday` based implementation.
pub(crate) fn system_time_now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_micros());
    Time::UNIX_EPOCH + TimeDelta::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
}

/// `autofill::AutofillClock`. The C++ class cannot be constructed, so it is an
/// uninhabited type with only associated functions.
pub enum AutofillClock {}

impl AutofillClock {
    /// Returns the current time based on the last set clock. Without a test
    /// clock, this is the system clock.
    pub fn now() -> Time {
        // Clone the handle, so that no borrow is held while the clock runs.
        let clock = TEST_CLOCK.with(|clock| clock.borrow().clone());
        match clock {
            Some(clock) => clock.now(),
            None => DefaultClock.now(),
        }
    }

    /// Sets the clock that [`AutofillClock::now`] uses on this thread, or
    /// removes it with `None`. Returns the clock that was set before.
    pub fn set_test_clock_for_test(clock: Option<Rc<dyn Clock>>) -> Option<Rc<dyn Clock>> {
        TEST_CLOCK.with(|test_clock| test_clock.replace(clock))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    #[test]
    fn uses_test_clock_on_this_thread() {
        let clock = TestClock::default();
        let expected = clock.now();
        let before = AutofillClock::set_test_clock_for_test(Some(Rc::new(clock)));
        assert!(before.is_none());
        assert_eq!(expected, AutofillClock::now());
        AutofillClock::set_test_clock_for_test(None);
        assert_ne!(expected, AutofillClock::now());
    }
}
