// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/user_education_features.{h,cc}`.
//!
//! `base::CommandLine::ForCurrentProcess()` does not exist here. The functions
//! that read the switch take the command line as a parameter, and the caller
//! passes the process command line.

use std::cell::RefCell;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::Feature;
use chromium_base::time::TimeDelta;

/// `kDisableRateLimitingCommandLine`: disables rate limiting in User Education.
pub const DISABLE_RATE_LIMITING_COMMAND_LINE: &str = "disable-user-education-rate-limiting";

/// `kNewBadgeTestFeature`.
pub const NEW_BADGE_TEST_FEATURE: Feature = Feature {
    name: "NewBadgeTestFeature",
    enabled_by_default: false,
};

/// `kLazilySetCustomActionCaption`.
pub const LAZILY_SET_CUSTOM_ACTION_CAPTION: Feature = Feature {
    name: "LazilySetCustomActionCaption",
    enabled_by_default: true,
};

/// `kRaiseMacHelpBubbleAboveMenus`.
pub const RAISE_MAC_HELP_BUBBLE_ABOVE_MENUS: Feature = Feature {
    name: "RaiseMacHelpBubbleAboveMenus",
    enabled_by_default: true,
};

const DEFAULT_MINIMUM_VALID_SESSION_LENGTH: TimeDelta = TimeDelta::from_minutes(2);
const DEFAULT_IDLE_TIME_BETWEEN_SESSIONS: TimeDelta = TimeDelta::from_hours(4);
const DEFAULT_SESSION_START_GRACE_PERIOD: TimeDelta = TimeDelta::from_minutes(10);
const DEFAULT_NEW_PROFILE_GRACE_PERIOD: TimeDelta = TimeDelta::from_days(7);
const DEFAULT_LOW_PRIORITY_COOLDOWN: TimeDelta = TimeDelta::from_days(8);
const DEFAULT_SNOOZE_DURATION: TimeDelta = TimeDelta::from_days(7);
const DEFAULT_ABORT_COOLDOWN: TimeDelta = TimeDelta::from_hours(4);
const DEFAULT_MAX_SNOOZE_COUNT: i32 = 3;
const DEFAULT_MAX_PROMO_SHOW_COUNT: i32 = 3;
const DEFAULT_NEW_BADGE_SHOW_COUNT: i32 = 10;
const DEFAULT_NEW_BADGE_FEATURE_USED_COUNT: i32 = 2;
const DEFAULT_NEW_BADGE_DISPLAY_WINDOW: TimeDelta = TimeDelta::from_days(60);
const DEFAULT_HIGH_PRIORITY_TIMEOUT: TimeDelta = TimeDelta::from_secs(15);
const DEFAULT_MEDIUM_PRIORITY_TIMEOUT: TimeDelta = TimeDelta::from_secs(20);
const DEFAULT_LOW_PRIORITY_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);
const DEFAULT_IDLE_TIME_BEFORE_HEAVYWEIGHT: TimeDelta = TimeDelta::from_secs(2);
const DEFAULT_POLLING_INTERVAL: TimeDelta = TimeDelta::from_millis(500);

thread_local! {
    /// `g_timeout_overrides`. Per thread, so that tests do not depend on each
    /// other.
    static TIMEOUT_OVERRIDES: RefCell<Option<testing::TimeoutOverrides>> =
        const { RefCell::new(None) };
}

fn timeout_overrides() -> Option<testing::TimeoutOverrides> {
    TIMEOUT_OVERRIDES.with(|overrides| *overrides.borrow())
}

/// `IsRateLimitingDisabled()`: whether `command_line` has the switch that
/// disables rate limiting.
pub fn is_rate_limiting_disabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(DISABLE_RATE_LIMITING_COMMAND_LINE)
}

/// `GetMinimumValidSessionLength()`. If this is less than
/// [`get_idle_time_between_sessions`], it has no effect.
pub fn get_minimum_valid_session_length() -> TimeDelta {
    DEFAULT_MINIMUM_VALID_SESSION_LENGTH
}

/// `GetIdleTimeBetweenSessions()`.
pub fn get_idle_time_between_sessions() -> TimeDelta {
    DEFAULT_IDLE_TIME_BETWEEN_SESSIONS
}

/// `GetSessionStartGracePeriod()`: zero when rate limiting is disabled.
pub fn get_session_start_grace_period(command_line: &CommandLine) -> TimeDelta {
    if is_rate_limiting_disabled(command_line) {
        return TimeDelta::ZERO;
    }
    DEFAULT_SESSION_START_GRACE_PERIOD
}

/// `GetLowPriorityCooldown()`: zero when rate limiting is disabled.
pub fn get_low_priority_cooldown(command_line: &CommandLine) -> TimeDelta {
    if is_rate_limiting_disabled(command_line) {
        return TimeDelta::ZERO;
    }
    DEFAULT_LOW_PRIORITY_COOLDOWN
}

/// `GetNewProfileGracePeriod()`: zero when rate limiting is disabled.
pub fn get_new_profile_grace_period(command_line: &CommandLine) -> TimeDelta {
    if is_rate_limiting_disabled(command_line) {
        return TimeDelta::ZERO;
    }
    DEFAULT_NEW_PROFILE_GRACE_PERIOD
}

/// `GetSnoozeDuration()`.
pub fn get_snooze_duration() -> TimeDelta {
    DEFAULT_SNOOZE_DURATION
}

/// `GetAbortCooldown()`.
pub fn get_abort_cooldown() -> TimeDelta {
    DEFAULT_ABORT_COOLDOWN
}

/// `GetMaxSnoozeCount()`.
pub fn get_max_snooze_count() -> i32 {
    DEFAULT_MAX_SNOOZE_COUNT
}

/// `GetMaxPromoShowCount()`.
pub fn get_max_promo_show_count() -> i32 {
    DEFAULT_MAX_PROMO_SHOW_COUNT
}

/// `GetNewBadgeShowCount()`.
pub fn get_new_badge_show_count() -> i32 {
    DEFAULT_NEW_BADGE_SHOW_COUNT
}

/// `GetNewBadgeFeatureUsedCount()`.
pub fn get_new_badge_feature_used_count() -> i32 {
    DEFAULT_NEW_BADGE_FEATURE_USED_COUNT
}

/// `GetNewBadgeDisplayWindow()`.
pub fn get_new_badge_display_window() -> TimeDelta {
    DEFAULT_NEW_BADGE_DISPLAY_WINDOW
}

/// `GetHighPriorityTimeout()`: the override in a test, else the default.
pub fn get_high_priority_timeout() -> TimeDelta {
    timeout_overrides().map_or(DEFAULT_HIGH_PRIORITY_TIMEOUT, |o| o.high_priority_timeout)
}

/// `GetMediumPriorityTimeout()`: the override in a test, else the default.
pub fn get_medium_priority_timeout() -> TimeDelta {
    timeout_overrides().map_or(DEFAULT_MEDIUM_PRIORITY_TIMEOUT, |o| {
        o.medium_priority_timeout
    })
}

/// `GetLowPriorityTimeout()`: the override in a test, else the default.
pub fn get_low_priority_timeout() -> TimeDelta {
    timeout_overrides().map_or(DEFAULT_LOW_PRIORITY_TIMEOUT, |o| o.low_priority_timeout)
}

/// `GetIdleTimeBeforeHeavyweightPromo()`: the override in a test, else the
/// default.
pub fn get_idle_time_before_heavyweight_promo() -> TimeDelta {
    timeout_overrides().map_or(DEFAULT_IDLE_TIME_BEFORE_HEAVYWEIGHT, |o| {
        o.idle_before_heavyweight
    })
}

/// `GetPromoControllerPollingInterval()`.
pub fn get_promo_controller_polling_interval() -> TimeDelta {
    DEFAULT_POLLING_INTERVAL
}

/// `user_education::features::testing`.
pub mod testing {
    use super::TIMEOUT_OVERRIDES;
    use chromium_base::time::TimeDelta;

    /// `TimeoutOverrides`: how timings are modified for tests.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct TimeoutOverrides {
        pub low_priority_timeout: TimeDelta,
        pub medium_priority_timeout: TimeDelta,
        pub high_priority_timeout: TimeDelta,
        /// The idle timeout must be larger than the low priority timeout for
        /// timeout tests to work.
        pub idle_before_heavyweight: TimeDelta,
    }

    /// `TimeoutOverrideHandle`. Dropping it restores the previous overrides,
    /// as `base::AutoReset` does.
    #[must_use]
    #[derive(Debug)]
    pub struct TimeoutOverrideHandle {
        previous: Option<TimeoutOverrides>,
    }

    impl Drop for TimeoutOverrideHandle {
        fn drop(&mut self) {
            let previous = self.previous;
            TIMEOUT_OVERRIDES.with(|overrides| *overrides.borrow_mut() = previous);
        }
    }

    /// `SetTimeoutOverridesForTest(TimeoutOverrides)`. The overrides stay in
    /// place until the returned handle is dropped.
    pub fn set_timeout_overrides_for_test(overrides: TimeoutOverrides) -> TimeoutOverrideHandle {
        let previous = TIMEOUT_OVERRIDES.with(|current| current.replace(Some(overrides)));
        TimeoutOverrideHandle { previous }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{set_timeout_overrides_for_test, TimeoutOverrides};
    use super::*;

    fn overrides() -> TimeoutOverrides {
        TimeoutOverrides {
            low_priority_timeout: TimeDelta::from_secs(1),
            medium_priority_timeout: TimeDelta::from_secs(2),
            high_priority_timeout: TimeDelta::from_secs(3),
            idle_before_heavyweight: TimeDelta::from_secs(4),
        }
    }

    #[test]
    fn default_durations() {
        assert_eq!(
            get_minimum_valid_session_length(),
            TimeDelta::from_minutes(2)
        );
        assert_eq!(get_idle_time_between_sessions(), TimeDelta::from_hours(4));
        assert_eq!(get_snooze_duration(), TimeDelta::from_days(7));
        assert_eq!(get_abort_cooldown(), TimeDelta::from_hours(4));
        assert_eq!(get_new_badge_display_window(), TimeDelta::from_days(60));
        assert_eq!(get_high_priority_timeout(), TimeDelta::from_secs(15));
        assert_eq!(get_medium_priority_timeout(), TimeDelta::from_secs(20));
        assert_eq!(get_low_priority_timeout(), TimeDelta::from_secs(30));
        assert_eq!(
            get_idle_time_before_heavyweight_promo(),
            TimeDelta::from_secs(2)
        );
        assert_eq!(
            get_promo_controller_polling_interval(),
            TimeDelta::from_millis(500)
        );
    }

    #[test]
    fn default_counts() {
        assert_eq!(get_max_snooze_count(), 3);
        assert_eq!(get_max_promo_show_count(), 3);
        assert_eq!(get_new_badge_show_count(), 10);
        assert_eq!(get_new_badge_feature_used_count(), 2);
    }

    #[test]
    fn rate_limiting_grace_periods_follow_the_switch() {
        let plain = CommandLine::from_argv(["chrome"]);
        assert_eq!(
            get_session_start_grace_period(&plain),
            TimeDelta::from_minutes(10)
        );
        assert_eq!(get_low_priority_cooldown(&plain), TimeDelta::from_days(8));
        assert_eq!(
            get_new_profile_grace_period(&plain),
            TimeDelta::from_days(7)
        );

        let disabled = CommandLine::from_argv(["chrome", "--disable-user-education-rate-limiting"]);
        assert!(is_rate_limiting_disabled(&disabled));
        assert_eq!(get_session_start_grace_period(&disabled), TimeDelta::ZERO);
        assert_eq!(get_low_priority_cooldown(&disabled), TimeDelta::ZERO);
        assert_eq!(get_new_profile_grace_period(&disabled), TimeDelta::ZERO);
        assert!(!is_rate_limiting_disabled(&plain));
    }

    #[test]
    fn timeout_overrides_apply_and_restore() {
        {
            let _handle = set_timeout_overrides_for_test(overrides());
            assert_eq!(get_low_priority_timeout(), TimeDelta::from_secs(1));
            assert_eq!(get_medium_priority_timeout(), TimeDelta::from_secs(2));
            assert_eq!(get_high_priority_timeout(), TimeDelta::from_secs(3));
            assert_eq!(
                get_idle_time_before_heavyweight_promo(),
                TimeDelta::from_secs(4)
            );
        }
        assert_eq!(get_low_priority_timeout(), TimeDelta::from_secs(30));
        assert_eq!(get_high_priority_timeout(), TimeDelta::from_secs(15));
    }

    #[test]
    fn nested_timeout_overrides_restore_the_outer_value() {
        let outer = set_timeout_overrides_for_test(overrides());
        {
            let mut inner_overrides = overrides();
            inner_overrides.high_priority_timeout = TimeDelta::from_secs(99);
            let _inner = set_timeout_overrides_for_test(inner_overrides);
            assert_eq!(get_high_priority_timeout(), TimeDelta::from_secs(99));
        }
        assert_eq!(get_high_priority_timeout(), TimeDelta::from_secs(3));
        drop(outer);
        assert_eq!(get_high_priority_timeout(), TimeDelta::from_secs(15));
    }

    #[test]
    fn feature_definitions() {
        assert_eq!(NEW_BADGE_TEST_FEATURE.name, "NewBadgeTestFeature");
        const { assert!(!NEW_BADGE_TEST_FEATURE.enabled_by_default) };
        assert_eq!(
            LAZILY_SET_CUSTOM_ACTION_CAPTION.name,
            "LazilySetCustomActionCaption"
        );
        const { assert!(LAZILY_SET_CUSTOM_ACTION_CAPTION.enabled_by_default) };
        assert_eq!(
            RAISE_MAC_HELP_BUBBLE_ABOVE_MENUS.name,
            "RaiseMacHelpBubbleAboveMenus"
        );
        const { assert!(RAISE_MAC_HELP_BUBBLE_ABOVE_MENUS.enabled_by_default) };
    }
}
