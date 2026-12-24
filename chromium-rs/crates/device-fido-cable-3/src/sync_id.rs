// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Sync pairing IDs, from the `sync` namespace of `v2_handshake.cc`.

use chromium_base::time::Clock;

/// `sync::IDNow`: the current day number, the time in seconds divided by
/// 86400. The ID changes once a day.
pub fn id_now(clock: &impl Clock) -> u32 {
    let days = clock.now().to_time_t() / 86400;
    // Same as `static_cast<uint32_t>`: keep the low 32 bits.
    days as u32
}

/// `sync::IDIsMoreThanNPeriodsOld`. True if `candidate` is in the future, or
/// more than `periods` days old.
pub fn id_is_more_than_n_periods_old(clock: &impl Clock, candidate: u32, periods: u32) -> bool {
    let now = id_now(clock);
    candidate > now || (now - candidate) > periods
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, Time};

    #[test]
    fn ids_follow_the_day_and_age() {
        let clock = TestClock::default();
        // Start at Unix epoch plus one day, so the ID is 1.
        assert_eq!(id_now(&clock), 1);
        clock.set_now(Time::from_time_t(10 * 86400 + 5));
        assert_eq!(id_now(&clock), 10);
        assert!(!id_is_more_than_n_periods_old(&clock, 10, 0));
        assert!(!id_is_more_than_n_periods_old(&clock, 7, 3));
        assert!(id_is_more_than_n_periods_old(&clock, 6, 3));
        // A future ID is always too new.
        assert!(id_is_more_than_n_periods_old(&clock, 11, 3));
    }
}
