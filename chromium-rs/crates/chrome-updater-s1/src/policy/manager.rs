// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/policy/manager.h` and `manager.cc`.

use std::fmt;
use std::rc::Rc;

use chromium_base::time::TimeDelta;

use crate::constants::{
    DEFAULT_LAST_CHECK_PERIOD, INSTALL_POLICY_DEFAULT, MAX_UPDATES_SUPPRESSED_DURATION_MINUTES,
    POLICY_NOT_SET, SOURCE_DEFAULT_VALUES_POLICY_MANAGER, UPDATE_POLICY_DEFAULT,
};

/// `updater::UpdatesSuppressedTimes`: a daily window in which updates are
/// suppressed. The fields are the start hour and minute, and the duration in
/// minutes. `POLICY_NOT_SET` (-1) is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdatesSuppressedTimes {
    pub start_hour: i32,
    pub start_minute: i32,
    pub duration_minute: i32,
}

impl Default for UpdatesSuppressedTimes {
    fn default() -> Self {
        Self {
            start_hour: POLICY_NOT_SET,
            start_minute: POLICY_NOT_SET,
            duration_minute: POLICY_NOT_SET,
        }
    }
}

impl UpdatesSuppressedTimes {
    /// `valid()`: the start is a time of day, and the duration is at most
    /// `kMaxUpdatesSuppressedDurationMinutes`.
    pub fn valid(&self) -> bool {
        self.start_hour >= 0
            && self.start_hour <= 23
            && self.start_minute >= 0
            && self.start_minute <= 59
            && self.duration_minute >= 0
            && self.duration_minute <= MAX_UPDATES_SUPPRESSED_DURATION_MINUTES
    }

    /// `contains(hour, minute)`: whether the window covers that time of day.
    ///
    /// # Panics
    ///
    /// Panics if `hour` is not in 0..=23 or `minute` is not in 0..=59, as the
    /// `CHECK`s in C++ do.
    pub fn contains(&self, hour: i32, minute: i32) -> bool {
        assert!((0..=23).contains(&hour), "hour must be in 0..=23");
        assert!((0..=59).contains(&minute), "minute must be in 0..=59");
        if !self.valid() {
            return false;
        }
        let elapsed_minutes = (hour - self.start_hour) * 60 + (minute - self.start_minute);
        if elapsed_minutes >= 0 && elapsed_minutes < self.duration_minute {
            return true;
        }
        if elapsed_minutes < 0 && elapsed_minutes + 60 * 24 < self.duration_minute {
            return true;
        }
        false
    }
}

/// `ToString()`, as the `Display` of the value: "start_hour, start_minute,
/// duration_minute".
impl fmt::Display for UpdatesSuppressedTimes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}, {}, {}",
            self.start_hour, self.start_minute, self.duration_minute
        )
    }
}

/// `updater::PolicyManagerInterface`. Each method is a policy lookup, and
/// `None` means that the policy is not set.
pub trait PolicyManagerInterface {
    fn source(&self) -> String;
    fn has_active_device_policies(&self) -> bool;
    fn cloud_policy_overrides_platform_policy(&self) -> Option<bool>;
    fn get_last_check_period(&self) -> Option<TimeDelta>;
    fn get_updates_suppressed_times(&self) -> Option<UpdatesSuppressedTimes>;
    fn get_download_preference(&self) -> Option<String>;
    fn get_package_cache_size_limit_m_bytes(&self) -> Option<i32>;
    fn get_package_cache_expiration_time_days(&self) -> Option<i32>;
    fn get_effective_policy_for_app_installs(&self, app_id: &str) -> Option<i32>;
    fn get_effective_policy_for_app_updates(&self, app_id: &str) -> Option<i32>;
    fn get_target_version_prefix(&self, app_id: &str) -> Option<String>;
    fn is_rollback_to_target_version_allowed(&self, app_id: &str) -> Option<bool>;
    fn get_major_version_rollout_policy(&self, app_id: &str) -> Option<i32>;
    fn get_minor_version_rollout_policy(&self, app_id: &str) -> Option<i32>;
    fn get_proxy_mode(&self) -> Option<String>;
    fn get_proxy_pac_url(&self) -> Option<String>;
    fn get_proxy_server(&self) -> Option<String>;
    fn get_target_channel(&self, app_id: &str) -> Option<String>;
    fn get_force_install_apps(&self) -> Option<Vec<String>>;
    fn get_apps_with_policy(&self) -> Option<Vec<String>>;
}

/// `DefaultValuesPolicyManager`: the policy values used when no other source
/// sets them.
struct DefaultValuesPolicyManager;

impl PolicyManagerInterface for DefaultValuesPolicyManager {
    fn source(&self) -> String {
        SOURCE_DEFAULT_VALUES_POLICY_MANAGER.to_string()
    }

    fn has_active_device_policies(&self) -> bool {
        true
    }

    fn cloud_policy_overrides_platform_policy(&self) -> Option<bool> {
        None
    }

    fn get_last_check_period(&self) -> Option<TimeDelta> {
        Some(DEFAULT_LAST_CHECK_PERIOD)
    }

    fn get_updates_suppressed_times(&self) -> Option<UpdatesSuppressedTimes> {
        None
    }

    fn get_download_preference(&self) -> Option<String> {
        None
    }

    fn get_package_cache_size_limit_m_bytes(&self) -> Option<i32> {
        None
    }

    fn get_package_cache_expiration_time_days(&self) -> Option<i32> {
        None
    }

    fn get_effective_policy_for_app_installs(&self, _app_id: &str) -> Option<i32> {
        Some(i32::from(INSTALL_POLICY_DEFAULT))
    }

    fn get_effective_policy_for_app_updates(&self, _app_id: &str) -> Option<i32> {
        Some(i32::from(UPDATE_POLICY_DEFAULT))
    }

    fn get_target_version_prefix(&self, _app_id: &str) -> Option<String> {
        None
    }

    fn is_rollback_to_target_version_allowed(&self, _app_id: &str) -> Option<bool> {
        Some(false)
    }

    fn get_major_version_rollout_policy(&self, _app_id: &str) -> Option<i32> {
        None
    }

    fn get_minor_version_rollout_policy(&self, _app_id: &str) -> Option<i32> {
        None
    }

    fn get_proxy_mode(&self) -> Option<String> {
        None
    }

    fn get_proxy_pac_url(&self) -> Option<String> {
        None
    }

    fn get_proxy_server(&self) -> Option<String> {
        None
    }

    fn get_target_channel(&self, _app_id: &str) -> Option<String> {
        None
    }

    fn get_force_install_apps(&self) -> Option<Vec<String>> {
        None
    }

    fn get_apps_with_policy(&self) -> Option<Vec<String>> {
        None
    }
}

/// `GetDefaultValuesPolicyManager()`.
pub fn get_default_values_policy_manager() -> Rc<dyn PolicyManagerInterface> {
    Rc::new(DefaultValuesPolicyManager)
}

#[cfg(test)]
mod tests {
    use std::array;

    use super::*;

    #[test]
    fn default_values_policy_manager() {
        let policy_manager = get_default_values_policy_manager();
        assert!(policy_manager.has_active_device_policies());
    }

    #[test]
    fn update_suppressed_times() {
        let mut suppression = UpdatesSuppressedTimes {
            start_hour: 13,
            start_minute: 35,
            duration_minute: 22,
        };
        assert!(!suppression.contains(12, 45));
        assert!(suppression.contains(13, 35));
        assert!(suppression.contains(13, 45));
        assert!(suppression.contains(13, 55));
        assert!(!suppression.contains(13, 59));
        assert!(!suppression.contains(14, 45));

        suppression = UpdatesSuppressedTimes {
            start_hour: 21,
            start_minute: 0,
            duration_minute: 360,
        };
        assert!(!suppression.contains(20, 30));
        assert!(suppression.contains(21, 30));
        assert!(suppression.contains(22, 30));
        assert!(suppression.contains(23, 30));
        assert!(suppression.contains(0, 30));
        assert!(suppression.contains(1, 30));
        assert!(suppression.contains(2, 30));
        assert!(!suppression.contains(3, 30));
    }

    #[test]
    fn updates_suppressed_times_valid() {
        let int_max = i32::MAX;
        let int_min = i32::MIN;
        assert!(!UpdatesSuppressedTimes::default().valid());
        assert!(UpdatesSuppressedTimes {
            start_hour: 23,
            start_minute: 59,
            duration_minute: MAX_UPDATES_SUPPRESSED_DURATION_MINUTES,
        }
        .valid());
        let no_duration = UpdatesSuppressedTimes {
            start_hour: 0,
            start_minute: 0,
            duration_minute: 0,
        };
        assert!(no_duration.valid());
        assert!(!no_duration.contains(0, 0));
        assert!(!no_duration.contains(23, 59));

        let invalid_periods: [UpdatesSuppressedTimes; 10] = array::from_fn(|i| {
            let (start_hour, start_minute, duration_minute) = [
                (-1, 0, 60),
                (24, 0, 60),
                (12, -1, 60),
                (12, 60, 60),
                (12, 0, -1),
                (12, 0, MAX_UPDATES_SUPPRESSED_DURATION_MINUTES + 1),
                (int_min, 0, 60),
                (int_max, 0, 60),
                (12, int_min, 60),
                (12, int_max, 60),
            ][i];
            UpdatesSuppressedTimes {
                start_hour,
                start_minute,
                duration_minute,
            }
        });
        for suppression in invalid_periods {
            assert!(!suppression.valid(), "{suppression}");
            assert!(!suppression.contains(12, 0));
            assert!(!suppression.contains(0, 0));
            assert!(!suppression.contains(23, 59));
        }
    }
}
