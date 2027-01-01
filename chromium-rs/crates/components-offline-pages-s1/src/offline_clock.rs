// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/offline_clock.h` and `offline_clock.cc`.
//!
//! The C++ keeps the test clock in a global. Here it is per thread, so that
//! tests on different threads do not see each other's clock.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

thread_local! {
    static CUSTOM_CLOCK: RefCell<Option<Rc<dyn Clock>>> = const { RefCell::new(None) };
}

/// `base::DefaultClock`: the system clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

/// The origin of `TimeTicks` in this process.
fn ticks_origin() -> Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    *ORIGIN.get_or_init(Instant::now)
}

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let since_unix_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        Time::UNIX_EPOCH + TimeDelta::from_micros(since_unix_epoch)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = Instant::now().duration_since(ticks_origin());
        TimeTicks::from_origin(TimeDelta::from_micros(
            i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX),
        ))
    }
}

/// `OfflineClock()`: the clock set for testing, or the system clock.
pub fn offline_clock() -> Rc<dyn Clock> {
    CUSTOM_CLOCK.with(|custom| match custom.borrow().as_ref() {
        Some(clock) => Rc::clone(clock),
        None => Rc::new(DefaultClock),
    })
}

/// `SetOfflineClockForTesting`. `None` removes the clock set before.
///
/// Setting a clock while another is set is a bug in the test; this is checked
/// in debug builds only.
pub fn set_offline_clock_for_testing(clock: Option<Rc<dyn Clock>>) {
    CUSTOM_CLOCK.with(|custom| {
        let mut custom = custom.borrow_mut();
        debug_assert!(
            clock.is_none() || custom.is_none(),
            "Offline clock is being overridden a second time, which might \
             indicate a bug."
        );
        *custom = clock;
    });
}

/// `OfflineTimeNow()`.
pub fn offline_time_now() -> Time {
    offline_clock().now()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    #[test]
    fn custom_clock_is_used_until_removed() {
        let clock = TestClock::default();
        clock.set_now(Time::UNIX_EPOCH + TimeDelta::from_secs(5));
        set_offline_clock_for_testing(Some(Rc::new(clock.clone())));
        assert_eq!(
            offline_time_now(),
            Time::UNIX_EPOCH + TimeDelta::from_secs(5)
        );
        clock.advance(TimeDelta::from_secs(1));
        assert_eq!(
            offline_time_now(),
            Time::UNIX_EPOCH + TimeDelta::from_secs(6)
        );
        set_offline_clock_for_testing(None);
        assert!(offline_time_now() > Time::UNIX_EPOCH + TimeDelta::from_days(365));
    }
}
