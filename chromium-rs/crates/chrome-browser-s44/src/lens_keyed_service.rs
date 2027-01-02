// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/lens/lens_keyed_service.h` and `.cc`.

use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};
use components_feature_engagement_s1::keyed_service::KeyedService;

/// `base::Time::Min()`: the smallest time.
fn time_min() -> Time {
    Time::from_origin(TimeDelta::MIN)
}

/// `base::Time::Now()`: the wall-clock time, from the system clock.
fn time_now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `LensKeyedService`: the per-profile counters of the Lens action chip.
pub struct LensKeyedService {
    action_chip_shown_count: i32,
    /// `base::Time::Min()` until the last shown time is reset.
    action_chip_last_shown_time: Time,
}

impl LensKeyedService {
    /// `LensKeyedService()`.
    pub fn new() -> Self {
        Self {
            action_chip_shown_count: 0,
            action_chip_last_shown_time: time_min(),
        }
    }

    /// `IncrementActionChipShownCount()`: adds one.
    pub fn increment_action_chip_shown_count(&mut self) {
        self.action_chip_shown_count = self.action_chip_shown_count.wrapping_add(1);
    }

    /// `GetActionChipShownCount()`.
    pub fn get_action_chip_shown_count(&self) -> i32 {
        self.action_chip_shown_count
    }

    /// `SetActionChipShownCount(value)`.
    pub fn set_action_chip_shown_count(&mut self, value: i32) {
        self.action_chip_shown_count = value;
    }

    /// `GetActionChipLastShownTime()`: the last shown time, which is
    /// `Time::MIN` if the last shown time has not been reset.
    pub fn get_action_chip_last_shown_time(&self) -> Time {
        self.action_chip_last_shown_time
    }

    /// `ResetActionChipLastShownTime()`: sets the last shown time to now.
    pub fn reset_action_chip_last_shown_time(&mut self) {
        self.action_chip_last_shown_time = time_now();
    }
}

impl Default for LensKeyedService {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyedService for LensKeyedService {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_count_starts_at_zero_and_increments() {
        let mut service = LensKeyedService::new();
        assert_eq!(0, service.get_action_chip_shown_count());
        service.increment_action_chip_shown_count();
        service.increment_action_chip_shown_count();
        assert_eq!(2, service.get_action_chip_shown_count());
    }

    #[test]
    fn shown_count_can_be_set() {
        let mut service = LensKeyedService::new();
        service.set_action_chip_shown_count(7);
        assert_eq!(7, service.get_action_chip_shown_count());
        service.set_action_chip_shown_count(-3);
        assert_eq!(-3, service.get_action_chip_shown_count());
    }

    #[test]
    fn last_shown_time_is_min_until_reset() {
        let mut service = LensKeyedService::new();
        assert_eq!(time_min(), service.get_action_chip_last_shown_time());
        service.reset_action_chip_last_shown_time();
        assert_ne!(time_min(), service.get_action_chip_last_shown_time());
        assert!(service.get_action_chip_last_shown_time() > time_min());
    }
}
