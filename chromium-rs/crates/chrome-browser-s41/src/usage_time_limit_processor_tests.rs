// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/usage_time_limit_processor_unittest.cc`.

use chrome_browser_s12::time_limit_override::{Action, TimeLimitOverride};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};

use crate::time_limit_test_utils as utils;
use crate::usage_time_limit_processor::internal::{TimeUsageLimit, TimeWindowLimit, Weekday};
use crate::usage_time_limit_processor::{
    get_expected_reset_time, get_remaining_time_usage, get_state, get_time_usage_limit_reset_time,
    updated_policy_types, PolicyType, State,
};

/// Builds a dictionary from key and value pairs, in order.
fn dict_of(pairs: Vec<(&str, Value)>) -> Dict {
    let mut dict = Dict::new();
    for (key, value) in pairs {
        dict.insert(key.to_string(), value);
    }
    dict
}

/// Returns a string value created from the corresponding override `action`.
fn value_from_action(action: Action) -> Value {
    Value::from(chrome_browser_s12::time_limit_override::action_to_string(
        action,
    ))
}

/// Compares two states with the same checks as `AssertEqState`.
fn assert_eq_state(expected: State, actual: State) {
    assert_eq!(expected.is_locked, actual.is_locked);
    assert_eq!(expected.active_policy, actual.active_policy);
    assert_eq!(
        expected.is_time_usage_limit_enabled,
        actual.is_time_usage_limit_enabled
    );
    if actual.is_time_usage_limit_enabled {
        assert_eq!(expected.remaining_usage, actual.remaining_usage);
        if actual.remaining_usage <= TimeDelta::from_minutes(0) {
            assert_eq!(
                expected.time_usage_limit_started,
                actual.time_usage_limit_started
            );
        }
    }
    assert_eq!(
        expected.next_state_change_time,
        actual.next_state_change_time
    );
    assert_eq!(
        expected.next_state_active_policy,
        actual.next_state_active_policy
    );
    if actual.is_locked {
        assert_eq!(expected.next_unlock_time, actual.next_unlock_time);
    }
}

mod internal_tests {
    use super::*;

    #[test]
    fn time_limit_window_valid() {
        let last_updated = utils::time_from_string("1 Jan 1970 00:00:00");
        let monday_time_limit = utils::create_time_window(
            utils::MONDAY,
            TimeDelta::from_minutes(22 * 60 + 30),
            TimeDelta::from_minutes(7 * 60 + 30),
            last_updated,
        );
        let friday_time_limit = utils::create_time_window(
            utils::FRIDAY,
            TimeDelta::from_hours(23),
            TimeDelta::from_minutes(8 * 60 + 20),
            last_updated,
        );
        let window_limit_entries = vec![
            Value::Dict(monday_time_limit),
            Value::Dict(friday_time_limit),
        ];
        let time_window_limit = dict_of(vec![("entries", Value::List(window_limit_entries))]);
        // Call tested function.
        let window_limit_struct = TimeWindowLimit::new(&Value::Dict(time_window_limit));
        let monday = window_limit_struct.entry(Weekday::Monday);
        assert!(monday.is_some());
        let monday = monday.unwrap_or_default();
        assert_eq!(monday.starts_at.in_minutes(), 22 * 60 + 30);
        assert_eq!(monday.ends_at.in_minutes(), 7 * 60 + 30);
        assert_eq!(monday.last_updated, Time::UNIX_EPOCH);
        let friday = window_limit_struct.entry(Weekday::Friday);
        assert!(friday.is_some());
        let friday = friday.unwrap_or_default();
        assert_eq!(friday.starts_at.in_minutes(), 23 * 60);
        assert_eq!(friday.ends_at.in_minutes(), 8 * 60 + 20);
        assert_eq!(friday.last_updated, Time::UNIX_EPOCH);
        // Assert that weekdays without time_window_limits are not set.
        assert!(window_limit_struct.entry(Weekday::Tuesday).is_none());
        assert!(window_limit_struct.entry(Weekday::Wednesday).is_none());
        assert!(window_limit_struct.entry(Weekday::Thursday).is_none());
        assert!(window_limit_struct.entry(Weekday::Saturday).is_none());
        assert!(window_limit_struct.entry(Weekday::Sunday).is_none());
    }

    // Validates that a well formed dictionary containing the time_usage_limit
    // information from the UsageTimeLimit policy is converted to its
    // intermediate representation correctly.
    #[test]
    fn time_usage_window_valid() {
        // Create dictionary containing the policy information.
        let last_updated_one = utils::time_from_string("1 Jan 2018 10:00:00");
        let last_updated_two = utils::time_from_string("1 Jan 2018 11:00:00");
        let tuesday_time_usage =
            utils::create_time_usage(TimeDelta::from_minutes(120), last_updated_one);
        let thursday_time_usage =
            utils::create_time_usage(TimeDelta::from_minutes(80), last_updated_two);
        let time_usage_limit = dict_of(vec![
            ("tuesday", Value::Dict(tuesday_time_usage)),
            ("thursday", Value::Dict(thursday_time_usage)),
            (
                "reset_at",
                Value::Dict(utils::create_policy_time(utils::create_time(8, 0))),
            ),
        ]);
        // Call tested functions.
        let usage_limit_struct = TimeUsageLimit::new(&time_usage_limit);
        assert_eq!(usage_limit_struct.resets_at.in_minutes(), 8 * 60);
        let tuesday = usage_limit_struct
            .entry(Weekday::Tuesday)
            .unwrap_or_default();
        assert_eq!(tuesday.usage_quota.in_minutes(), 120);
        assert_eq!(
            tuesday.last_updated,
            Time::UNIX_EPOCH + TimeDelta::from_secs(1_514_800_800)
        );
        let thursday = usage_limit_struct
            .entry(Weekday::Thursday)
            .unwrap_or_default();
        assert_eq!(thursday.usage_quota.in_minutes(), 80);
        assert_eq!(
            thursday.last_updated,
            Time::UNIX_EPOCH + TimeDelta::from_secs(1_514_804_400)
        );
        // Assert that weekdays without time_usage_limits are not set.
        assert!(usage_limit_struct.entry(Weekday::Monday).is_none());
        assert!(usage_limit_struct.entry(Weekday::Wednesday).is_none());
        assert!(usage_limit_struct.entry(Weekday::Friday).is_none());
        assert!(usage_limit_struct.entry(Weekday::Saturday).is_none());
        assert!(usage_limit_struct.entry(Weekday::Sunday).is_none());
    }

    // Validates that a well formed dictionary containing the override
    // information from the UsageTimeLimit policy is converted to its
    // intermediate representation correctly.
    #[test]
    fn override_valid() {
        // Create policy information.
        let created_at_millis = utils::create_policy_timestamp("1 Jan 2018 10:00:00");
        let override_one = dict_of(vec![
            ("action", value_from_action(Action::Unlock)),
            ("created_at_millis", Value::from(created_at_millis)),
        ]);
        let override_two = dict_of(vec![
            ("action", value_from_action(Action::Lock)),
            (
                "created_at_millis",
                Value::from(utils::create_policy_timestamp("1 Jan 2018 9:00:00")),
            ),
        ]);
        let overrides: List = vec![Value::Dict(override_one), Value::Dict(override_two)];
        // Call tested functions.
        let override_struct = TimeLimitOverride::most_recent_from_list(Some(&overrides));
        // Assert right fields are set.
        assert!(override_struct.is_some());
        let override_struct = override_struct.unwrap_or_else(|| unreachable!());
        assert_eq!(override_struct.action(), Action::Unlock);
        assert_eq!(
            override_struct.created_at(),
            utils::time_from_string("1 Jan 2018 10:00:00")
        );
        assert!(override_struct.duration().is_none());
    }

    // Validates that a well formed dictionary containing the override with
    // duration information from the UsageTimeLimit policy is converted to its
    // intermediate representation correctly.
    #[test]
    fn override_with_duration_valid() {
        // Create policy information.
        let created_at_millis = utils::create_policy_timestamp("1 Jan 2018 10:00:00");
        let action_specific_data = dict_of(vec![("duration_mins", Value::Int(30))]);
        let override_one = dict_of(vec![
            ("action", value_from_action(Action::Unlock)),
            ("created_at_millis", Value::from(created_at_millis)),
            ("action_specific_data", Value::Dict(action_specific_data)),
        ]);
        let override_two = dict_of(vec![
            ("action", value_from_action(Action::Lock)),
            (
                "created_at_millis",
                Value::from(utils::create_policy_timestamp("1 Jan 2018 9:00:00")),
            ),
        ]);
        let override_three = dict_of(vec![
            ("action", value_from_action(Action::Lock)),
            (
                "created_at_millis",
                Value::from(utils::create_policy_timestamp("1 Jan 2018 8:00:00")),
            ),
        ]);
        let overrides: List = vec![
            Value::Dict(override_one),
            Value::Dict(override_two),
            Value::Dict(override_three),
        ];
        // Call tested functions.
        let override_struct = TimeLimitOverride::most_recent_from_list(Some(&overrides));
        // Assert right fields are set.
        assert!(override_struct.is_some());
        let override_struct = override_struct.unwrap_or_else(|| unreachable!());
        assert_eq!(override_struct.action(), Action::Unlock);
        assert_eq!(
            override_struct.created_at(),
            utils::time_from_string("1 Jan 2018 10:00:00")
        );
        assert!(override_struct.duration().is_some());
        assert_eq!(
            override_struct.duration(),
            Some(TimeDelta::from_minutes(30))
        );
    }

    // Checks that the most recent override is chosen when more than one is sent
    // on the policy. This test covers the corner case when the timestamp strings
    // have different sizes.
    #[test]
    fn multiple_overrides() {
        // Create policy information. The dictionaries are built as in the C++
        // test: the third and the fourth stay empty.
        let override_one = dict_of(vec![
            ("action", value_from_action(Action::Unlock)),
            ("created_at_millis", Value::from("1000000")),
        ]);
        let override_two = dict_of(vec![
            ("action", value_from_action(Action::Unlock)),
            ("created_at_millis", Value::from("1200000")),
        ]);
        let override_three = Dict::new();
        let override_four = Dict::new();
        let overrides: List = vec![
            Value::Dict(override_one),
            Value::Dict(override_two),
            Value::Dict(override_three),
            Value::Dict(override_four),
        ];
        // Call tested functions.
        let override_struct = TimeLimitOverride::most_recent_from_list(Some(&overrides));
        // Assert right fields are set.
        assert!(override_struct.is_some());
        let override_struct = override_struct.unwrap_or_else(|| unreachable!());
        assert_eq!(override_struct.action(), Action::Unlock);
        assert_eq!(
            override_struct.created_at(),
            Time::UNIX_EPOCH + TimeDelta::from_millis(1_200_000)
        );
        assert!(override_struct.duration().is_none());
    }
}

/// The tests of `UsageTimeLimitProcessorTest`.
mod processor_tests {
    use super::*;

    // Tests the GetState for a policy that only has the time window limit set.
    // It is checked that the state is correct before, during and after the
    // policy is enforced.
    #[test]
    fn get_state_only_time_window_limit_set() {
        let timezone = utils::create_time_zone("GMT+0300");
        // Set up policy.
        let last_updated = utils::time_from_string("1 Jan 2018 10:00 GMT+0300");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::SUNDAY,
            utils::create_time(22, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(21, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut policy,
            utils::TUESDAY,
            utils::create_time(7, 30),
            utils::create_time(9, 0),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut policy,
            utils::FRIDAY,
            utils::create_time(21, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        let monday_time_window_limit_start =
            utils::time_from_string("Mon, 1 Jan 2018 21:00 GMT+0300");
        let tuesday_time_window_limit_end =
            utils::time_from_string("Tue, 2 Jan 2018 9:00 GMT+0300");
        let friday_time_window_limit_start =
            utils::time_from_string("Fri, 5 Jan 2018 21:00 GMT+0300");
        // Check state before Monday time window limit.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 20:00 GMT+0300");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(0),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: false,
            next_state_change_time: monday_time_window_limit_start,
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check state during the Monday time window limit.
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 22:00 GMT+0300");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(0),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::FixedLimit,
            is_time_usage_limit_enabled: false,
            next_state_change_time: tuesday_time_window_limit_end,
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: tuesday_time_window_limit_end,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check state after the Monday time window limit.
        let time_three = utils::time_from_string("Tue, 2 Jan 2018 9:00 GMT+0300");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(0),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: false,
            next_state_change_time: friday_time_window_limit_start,
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_three, state_three);
    }

    // Tests the GetState for a policy that only has the time usage limit set.
    // It is checked that the state is correct before and during the policy is
    // enforced.
    #[test]
    fn get_state_only_time_usage_limit_set() {
        let timezone = utils::create_time_zone("GMT");
        // Set up policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00");
        let mut policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::TUESDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        utils::add_time_usage_limit(
            &mut policy,
            utils::THURSDAY,
            TimeDelta::from_minutes(80),
            last_updated,
        );
        // Check state before time usage limit is enforced.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 20:00");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(120),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        // Next state is the minimum time when the time usage limit could be
        // enforced.
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 10:00"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check state before time usage limit is enforced.
        let time_two = utils::time_from_string("Tue, 2 Jan 2018 12:00");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(60),
            next_state_change_time: time_two + TimeDelta::from_minutes(60),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check state when the time usage limit should be enforced.
        let time_three = utils::time_from_string("Tue, 2 Jan 2018 21:00");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(120),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let wednesday_reset_time = utils::time_from_string("Wed, 3 Jan 2018 8:00");
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_three,
            next_state_change_time: wednesday_reset_time,
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: wednesday_reset_time,
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_with_time_usage_and_window_limit_active() {
        let timezone = utils::create_time_zone("GMT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00");
        let mut policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(21, 0),
            utils::create_time(8, 30),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut policy,
            utils::FRIDAY,
            utils::create_time(21, 0),
            utils::create_time(8, 30),
            last_updated,
        );
        utils::add_time_usage_limit(
            &mut policy,
            utils::MONDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check state before any policy is enforced.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 14:00");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(80),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(40),
            next_state_change_time: time_one + TimeDelta::from_minutes(40),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check state during time usage limit.
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 16:00");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(121),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let monday_time_window_limit_start = utils::time_from_string("Mon, 1 Jan 2018 21:00");
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_two,
            next_state_change_time: monday_time_window_limit_start,
            next_state_active_policy: PolicyType::FixedLimit,
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 8:30"),
        };
        assert_eq_state(expected_state_two, state_two);
        // Check state during time window limit and time usage limit enforced.
        let time_three = utils::time_from_string("Mon, 1 Jan 2018 21:00");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(120),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::FixedLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 8:30"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 8:30"),
        };
        assert_eq_state(expected_state_three, state_three);
        // Check state after time usage limit reset and window limit end.
        let time_four = utils::time_from_string("Fri, 5 Jan 2018 8:30");
        let state_four = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(120),
            time_four,
            time_four,
            timezone.as_ref(),
            Some(&state_three),
        );
        let expected_state_four = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Fri, 5 Jan 2018 21:00"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_four, state_four);
    }

    #[test]
    fn get_state_first_execution_lock_by_usage_limit() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("5 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::FRIDAY,
            TimeDelta::from_hours(1),
            last_updated,
        );
        let time_one = utils::time_from_string("Fri, 5 Jan 2018 15:00 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_hours(1),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            next_state_change_time: utils::time_from_string("Sat, 6 Jan 2018 6:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
            time_usage_limit_started: time_one,
            next_unlock_time: utils::time_from_string("Sat, 6 Jan 2018 6:00 PST"),
        };
        assert_eq_state(expected_state_one, state_one);
    }

    #[test]
    fn get_state_with_override_lock() {
        let timezone = utils::create_time_zone("GMT");
        let mut policy = Dict::new();
        utils::add_override(
            &mut policy,
            Action::Lock,
            utils::time_from_string("Mon, 1 Jan 2018 15:00"),
        );
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 15:05");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(0),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        // Check that the device is locked until next morning.
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 0:00"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 0:00"),
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
    }

    #[test]
    fn get_state_with_override_lock_followed_by_window_limit() {
        let timezone = utils::create_time_zone("GMT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(22, 0),
            utils::create_time(9, 0),
            utils::time_from_string("Mon, 1 Jan 2018 00:00"),
        );
        utils::add_override(
            &mut policy,
            Action::Lock,
            utils::time_from_string("Mon, 1 Jan 2018 15:00"),
        );
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 15:05");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(0),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        // Check that the device is locked until end of window limit.
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Mon, 1 Jan 2018 22:00"),
            next_state_active_policy: PolicyType::FixedLimit,
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 9:00"),
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 22:05");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(0),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        // Check that the window limit takes over the override.
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::FixedLimit,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 9:00"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 9:00"),
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
    }

    #[test]
    fn get_state_update_unlocked_time_window_limit() {
        let timezone = utils::create_time_zone("GMT+0800");
        // Setup policy.
        let last_updated = utils::time_from_string("Mon, 1 Jan 2018 8:00 GMT+0800");
        let mut policy = Dict::new();
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(18, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        utils::add_override(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Mon, 1 Jan 2018 18:30 GMT+0800"),
        );
        // Check that the override is invalidating the time window limit.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 18:35 GMT+0800");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(120),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Mon, 8 Jan 2018 18:00 GMT+0800"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Change time window limit.
        let last_updated_two = utils::time_from_string("Mon, 1 Jan 2018 19:00 GMT+0800");
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(18, 0),
            utils::create_time(8, 0),
            last_updated_two,
        );
        // Check that the new time window limit is enforced.
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 19:10 GMT+0800");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(120),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::FixedLimit,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 8:00 GMT+0800"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 8:00 GMT+0800"),
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
    }

    #[test]
    fn get_state_override_time_window_limit_only() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(21, 0),
            utils::create_time(10, 0),
            last_updated,
        );
        utils::add_time_usage_limit(
            &mut policy,
            utils::MONDAY,
            TimeDelta::from_hours(1),
            last_updated,
        );
        utils::add_override(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Mon, 1 Jan 2018 22:00 PST"),
        );
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 22:10 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(40),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(20),
            next_state_change_time: utils::time_from_string("Mon, 1 Jan 2018 22:30 PST"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the override did not unlock the device when the time usage
        // limit started, and that it will be locked until the time usage limit
        // reset time, and not when the time window limit ends.
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 22:30 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(1),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 8:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 8:00 PST"),
        };
        assert_eq_state(expected_state_two, state_two);
    }

    #[test]
    fn get_state_override_time_usage_limit() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::SUNDAY,
            TimeDelta::from_minutes(60),
            last_updated,
        );
        let time_one = utils::time_from_string("Sun, 7 Jan 2018 15:00 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(40),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(20),
            next_state_change_time: utils::time_from_string("Sun, 7 Jan 2018 15:20 PST"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        let time_two = utils::time_from_string("Sun, 7 Jan 2018 15:30 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Mon, 8 Jan 2018 6:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Mon, 8 Jan 2018 6:00 PST"),
        };
        assert_eq_state(expected_state_two, state_two);
        utils::add_override(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Sun, 7 Jan 2018 16:00 PST"),
        );
        let time_three = utils::time_from_string("Sun, 7 Jan 2018 16:01 PST");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        // The next change time and the next unlock time are unset, as in the
        // C++ test.
        let expected_state_three = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_two,
            next_state_change_time: Time::default(),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: Time::default(),
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_old_lock_override() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_override(
            &mut policy,
            Action::Lock,
            utils::time_from_string("Mon, 1 Jan 2018 21:00 PST"),
        );
        // Check that the device is locked because of the override.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 21:00 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(40),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is still locked after midnight.
        let time_two = utils::time_from_string("Tue, 2 Jan 2018 1:00 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(0),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is unlocked.
        let time_three = utils::time_from_string("Tue, 2 Jan 2018 6:00 PST");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(0),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: false,
            next_state_change_time: Time::default(),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: Time::default(),
            ..State::default()
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_default_bedtime() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        for day in [
            utils::MONDAY,
            utils::TUESDAY,
            utils::WEDNESDAY,
            utils::THURSDAY,
            utils::FRIDAY,
            utils::SATURDAY,
            utils::SUNDAY,
        ] {
            utils::add_time_window_limit(
                &mut policy,
                day,
                utils::create_time(21, 0),
                utils::create_time(7, 0),
                last_updated,
            );
        }
        let monday_ten_pm = utils::time_from_string("Mon, 1 Jan 2018 22:00 PST");
        let tuesday_five_am = utils::time_from_string("Tue, 2 Jan 2018 5:00 PST");
        let tuesday_seven_am = utils::time_from_string("Tue, 2 Jan 2018 7:00 PST");
        // Test time window limit for every day of the week.
        for i in 0..7 {
            // 10 PM on the current day of the week.
            let night_time = monday_ten_pm + TimeDelta::from_days(i);
            // 5 AM on the current day of the week.
            let morning_time = tuesday_five_am + TimeDelta::from_days(i);
            // 7 AM on the current day of the week.
            let window_limit_end_time = tuesday_seven_am + TimeDelta::from_days(i);
            let night_state = get_state(
                &policy,
                None,
                TimeDelta::from_minutes(40),
                night_time,
                night_time,
                timezone.as_ref(),
                None,
            );
            let expected_night_state = State {
                is_locked: true,
                active_policy: PolicyType::FixedLimit,
                is_time_usage_limit_enabled: false,
                remaining_usage: TimeDelta::from_minutes(0),
                next_state_change_time: window_limit_end_time,
                next_state_active_policy: PolicyType::NoPolicy,
                next_unlock_time: window_limit_end_time,
                ..State::default()
            };
            assert_eq_state(expected_night_state, night_state);
            let morning_state = get_state(
                &policy,
                None,
                TimeDelta::from_minutes(40),
                morning_time,
                night_time,
                timezone.as_ref(),
                None,
            );
            let expected_morning_state = State {
                is_locked: true,
                active_policy: PolicyType::FixedLimit,
                is_time_usage_limit_enabled: false,
                remaining_usage: TimeDelta::from_minutes(0),
                next_state_change_time: window_limit_end_time,
                next_state_active_policy: PolicyType::NoPolicy,
                next_unlock_time: window_limit_end_time,
                ..State::default()
            };
            assert_eq_state(expected_morning_state, morning_state);
        }
    }

    #[test]
    fn get_state_default_daily_limit() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        for day in [
            utils::MONDAY,
            utils::TUESDAY,
            utils::WEDNESDAY,
            utils::THURSDAY,
            utils::FRIDAY,
            utils::SATURDAY,
            utils::SUNDAY,
        ] {
            utils::add_time_usage_limit(&mut policy, day, TimeDelta::from_hours(3), last_updated);
        }
        let monday_ten_pm = utils::time_from_string("Mon, 1 Jan 2018 22:00 PST");
        let tuesday_five_am = utils::time_from_string("Tue, 2 Jan 2018 5:00 PST");
        let tuesday_six_am = utils::time_from_string("Tue, 2 Jan 2018 6:00 PST");
        // Test time usage limit for every day of the week.
        for i in 0..7 {
            // 10 PM on the current day of the week.
            let night_time = monday_ten_pm + TimeDelta::from_days(i);
            // 5 AM on the current day of the week.
            let morning_time = tuesday_five_am + TimeDelta::from_days(i);
            // 6 AM on the current day of the week.
            let usage_limit_reset_time = tuesday_six_am + TimeDelta::from_days(i);
            let night_state = get_state(
                &policy,
                None,
                TimeDelta::from_hours(3),
                night_time,
                night_time,
                timezone.as_ref(),
                None,
            );
            let expected_night_state = State {
                is_locked: true,
                active_policy: PolicyType::UsageLimit,
                is_time_usage_limit_enabled: true,
                remaining_usage: TimeDelta::from_minutes(0),
                next_state_change_time: usage_limit_reset_time,
                next_state_active_policy: PolicyType::NoPolicy,
                next_unlock_time: usage_limit_reset_time,
                time_usage_limit_started: night_time,
            };
            assert_eq_state(expected_night_state, night_state);
            let morning_state = get_state(
                &policy,
                None,
                TimeDelta::from_hours(3),
                morning_time,
                night_time,
                timezone.as_ref(),
                Some(&night_state),
            );
            let expected_morning_state = State {
                is_locked: true,
                active_policy: PolicyType::UsageLimit,
                is_time_usage_limit_enabled: true,
                remaining_usage: TimeDelta::from_minutes(0),
                next_state_change_time: usage_limit_reset_time,
                next_state_active_policy: PolicyType::NoPolicy,
                next_unlock_time: usage_limit_reset_time,
                time_usage_limit_started: night_time,
            };
            assert_eq_state(expected_morning_state, morning_state);
        }
    }

    #[test]
    fn get_state_with_previous_day_time_window_limit() {
        let timezone = utils::create_time_zone("GMT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 GMT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::SATURDAY,
            utils::create_time(21, 0),
            utils::create_time(8, 30),
            last_updated,
        );
        // Check that device is locked.
        let time_one = utils::time_from_string("Sun, 7 Jan 2018 8:00 GMT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(80),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::FixedLimit,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Sun, 7 Jan 2018 8:30 GMT"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Sun, 7 Jan 2018 8:30 GMT"),
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
    }

    #[test]
    fn get_state_with_previous_day_time_usage_limit() {
        let timezone = utils::create_time_zone("GMT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 GMT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::SATURDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that device is locked.
        let time_one = utils::time_from_string("Sun, 7 Jan 2018 4:00 GMT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Sun, 7 Jan 2018 6:00 GMT"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Sun, 7 Jan 2018 6:00 GMT"),
        };
        assert_eq_state(expected_state_one, state_one);
    }

    #[test]
    fn get_state_with_weekend_time_usage_limit() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::SATURDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that device is locked.
        let time_one = utils::time_from_string("Sat, 6 Jan 2018 20:00 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Sun, 7 Jan 2018 6:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Sun, 7 Jan 2018 6:00 PST"),
        };
        assert_eq_state(expected_state_one, state_one);
    }

    #[test]
    fn get_state_lock_override_followed_by_bedtime() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(18, 0),
            utils::create_time(20, 0),
            last_updated,
        );
        utils::add_override(
            &mut policy,
            Action::Lock,
            utils::time_from_string("Mon, 1 Jan 2018 15:00 PST"),
        );
        // Check that the device is locked because of the override.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 15:00 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Mon, 1 Jan 2018 18:00 PST"),
            next_state_active_policy: PolicyType::FixedLimit,
            next_unlock_time: utils::time_from_string("Mon, 1 Jan 2018 20:00 PST"),
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is locked because of the bedtime.
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 18:00 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::FixedLimit,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Mon, 1 Jan 2018 20:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Mon, 1 Jan 2018 20:00 PST"),
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is unlocked after the bedtime ends.
        let time_three = utils::time_from_string("Mon, 1 Jan 2018 20:00 PST");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Mon, 8 Jan 2018 18:00 PST"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_unlock_lock_during_bedtime() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(10, 0),
            utils::create_time(20, 0),
            last_updated,
        );
        utils::add_override(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Mon, 1 Jan 2018 12:00 PST"),
        );
        // Check that the device is unlocked because of the override.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 12:00 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Mon, 8 Jan 2018 10:00 PST"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Create lock.
        utils::add_override(
            &mut policy,
            Action::Lock,
            utils::time_from_string("Mon, 1 Jan 2018 14:00 PST"),
        );
        // Check that the device is locked because of the bedtime.
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 14:00 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::FixedLimit,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Mon, 1 Jan 2018 20:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Mon, 1 Jan 2018 20:00 PST"),
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is unlocked after the bedtime ends.
        let time_three = utils::time_from_string("Mon, 1 Jan 2018 20:00 PST");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Mon, 8 Jan 2018 10:00 PST"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_override_time_window_limit_with_duration() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(22, 0),
            utils::create_time(10, 0),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Mon, 1 Jan 2018 21:45 PST"),
            TimeDelta::from_minutes(30),
        );
        // Check that the device is unlocked because of the unlock override.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 22:00 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Mon, 1 Jan 2018 22:15 PST"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is locked after the duration.
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 22:15 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_two,
            time_two,
            timezone.as_ref(),
            None,
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 10:00 PST"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
    }

    #[test]
    fn get_state_override_time_window_limit_with_duration_early_end() {
        let timezone = utils::create_time_zone("GMT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 GMT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(22, 0),
            utils::create_time(5, 0),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Mon, 1 Jan 2018 22:05 GMT"),
            TimeDelta::from_minutes(30),
        );
        let time = utils::time_from_string("Mon, 1 Jan 2018 22:35 GMT");
        let state = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time,
            time,
            timezone.as_ref(),
            None,
        );
        // Check that the device is locked until 6AM.
        let expected_state = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 GMT"),
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 GMT"),
            next_state_active_policy: PolicyType::NoPolicy,
            ..State::default()
        };
        assert_eq_state(expected_state, state);
    }

    #[test]
    fn get_state_override_overlapped_time_window_limit_with_duration() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(22, 0),
            utils::create_time(10, 0),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut policy,
            utils::TUESDAY,
            utils::create_time(10, 0),
            utils::create_time(9, 0),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut policy,
            utils::WEDNESDAY,
            utils::create_time(9, 0),
            utils::create_time(7, 0),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Mon, 1 Jan 2018 21:45 PST"),
            TimeDelta::from_minutes(30),
        );
        // Check that the device is unlocked because of the unlock override.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 22:00 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Mon, 1 Jan 2018 22:15 PST"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is locked after the duration.
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 22:15 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_two,
            time_two,
            timezone.as_ref(),
            None,
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            next_unlock_time: utils::time_from_string("Thu, 4 Jan 2018 7:00 PST"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is locked due to a time window limit.
        let time_three = utils::time_from_string("Tue, 2 Jan 2018 6:00 PST");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_three,
            time_three,
            timezone.as_ref(),
            None,
        );
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::FixedLimit,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 4 Jan 2018 7:00 PST"),
            next_unlock_time: utils::time_from_string("Thu, 4 Jan 2018 7:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
            ..State::default()
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_override_time_usage_limit_with_duration() {
        let timezone = utils::create_time_zone("GMT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 GMT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::THURSDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the device is unlocked because of the usage time.
        let time_one = utils::time_from_string("Thu, 4 Jan 2018 9:45 GMT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(105),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(15),
            next_state_change_time: utils::time_from_string("Thu, 4 Jan 2018 10:00 GMT"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is unlocked because of the unlock override.
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Thu, 4 Jan 2018 9:45 GMT"),
            TimeDelta::from_minutes(30),
        );
        let time_two = utils::time_from_string("Thu, 4 Jan 2018 10:00 GMT");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Thu, 4 Jan 2018 10:15 GMT"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is locked after the duration.
        let time_three = utils::time_from_string("Thu, 4 Jan 2018 10:15 GMT");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(135),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Fri, 5 Jan 2018 6:00 GMT"),
            next_unlock_time: utils::time_from_string("Fri, 5 Jan 2018 6:00 GMT"),
            next_state_active_policy: PolicyType::NoPolicy,
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_override_with_duration_time_usage_limit_with_remaining_usage_time() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::MONDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the device is unlocked.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 9:45 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(105),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(15),
            next_state_change_time: utils::time_from_string("Mon, 1 Jan 2018 10:00 PST"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is unlocked because of the unlock override.
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Mon, 1 Jan 2018 9:45 PST"),
            TimeDelta::from_minutes(30),
        );
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 10:00 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(105),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(15),
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Mon, 1 Jan 2018 10:15 PST"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is locked after the duration.
        let time_three = utils::time_from_string("Mon, 1 Jan 2018 10:15 PST");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(105),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(15),
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_override_window_limit_and_usage_time_with_duration() {
        let timezone = utils::create_time_zone("GMT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 GMT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::SATURDAY,
            utils::create_time(10, 0),
            utils::create_time(4, 0),
            last_updated,
        );
        utils::add_time_usage_limit(
            &mut policy,
            utils::SATURDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the device is unlocked.
        let time_one = utils::time_from_string("Sat, 6 Jan 2018 9:45 GMT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(105),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(15),
            next_state_change_time: utils::time_from_string("Sat, 6 Jan 2018 10:00 GMT"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is unlocked because of the unlock override.
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Sat, 6 Jan 2018 9:45 GMT"),
            TimeDelta::from_minutes(30),
        );
        let time_two = utils::time_from_string("Sat, 6 Jan 2018 10:00 GMT");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Sat, 6 Jan 2018 10:15 GMT"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is locked after the duration.
        let time_three = utils::time_from_string("Sat, 6 Jan 2018 10:15 GMT");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(135),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Sun, 7 Jan 2018 6:00 GMT"),
            next_unlock_time: utils::time_from_string("Sun, 7 Jan 2018 6:00 GMT"),
            next_state_active_policy: PolicyType::NoPolicy,
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_override_time_usage_limit_and_window_limit_with_duration() {
        let timezone = utils::create_time_zone("BRT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 BRT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::WEDNESDAY,
            utils::create_time(22, 0),
            utils::create_time(10, 0),
            last_updated,
        );
        utils::add_time_usage_limit(
            &mut policy,
            utils::WEDNESDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the device is unlocked.
        let time_one = utils::time_from_string("Wed, 3 Jan 2018 9:45 BRT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(105),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(15),
            next_state_change_time: utils::time_from_string("Wed, 3 Jan 2018 10:00 BRT"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is unlocked because of the unlock override.
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2018 9:45 BRT"),
            TimeDelta::from_minutes(30),
        );
        let time_two = utils::time_from_string("Wed, 3 Jan 2018 10:00 BRT");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Wed, 3 Jan 2018 10:15 BRT"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is locked after the duration.
        let time_three = utils::time_from_string("Wed, 3 Jan 2018 10:15 BRT");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(135),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT"),
            next_unlock_time: utils::time_from_string("Thu, 4 Jan 2018 10:00 BRT"),
            next_state_active_policy: PolicyType::FixedLimit,
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_override_time_window_limit_with_duration_after_locked() {
        let timezone = utils::create_time_zone("BRT");
        // Setup policy.
        let last_updated = utils::time_from_string("2 Jan 2018 8:00 BRT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::TUESDAY,
            utils::create_time(22, 0),
            utils::create_time(10, 0),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Tue, 2 Jan 2018 22:30 BRT"),
            TimeDelta::from_minutes(30),
        );
        // Check that the device is unlocked because of the unlock override.
        let time_one = utils::time_from_string("Tue, 2 Jan 2018 22:45 BRT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 23:00 BRT"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is locked after the duration.
        let time_two = utils::time_from_string("Tue, 2 Jan 2018 23:00 BRT");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_two,
            time_two,
            timezone.as_ref(),
            None,
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Wed, 3 Jan 2018 6:00 BRT"),
            next_unlock_time: utils::time_from_string("Wed, 3 Jan 2018 10:00 BRT"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
    }

    #[test]
    fn get_state_override_time_usage_limit_with_duration_after_locked() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::MONDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the device is locked because of the usage time.
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 10:00 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is unlocked because of the unlock override.
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Mon, 1 Jan 2018 10:30 PST"),
            TimeDelta::from_hours(2),
        );
        let time_two = utils::time_from_string("Mon, 1 Jan 2018 11:30 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(3),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            time_usage_limit_started: time_one,
            remaining_usage: TimeDelta::ZERO,
            next_state_change_time: utils::time_from_string("Mon, 1 Jan 2018 12:30 PST"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is locked after the duration.
        let time_three = utils::time_from_string("Mon, 1 Jan 2018 12:30 PST");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_hours(4),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 6:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_update_unlock_override_with_duration() {
        let timezone = utils::create_time_zone("BRT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 BRT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::SATURDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the device is unlocked because of the usage time.
        let time_one = utils::time_from_string("Sat, 6 Jan 2018 9:45 BRT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(105),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(15),
            next_state_change_time: utils::time_from_string("Sat, 6 Jan 2018 10:00 BRT"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is unlocked because of the unlock override.
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Sat, 6 Jan 2018 9:45 BRT"),
            TimeDelta::from_minutes(30),
        );
        let time_two = utils::time_from_string("Sat, 6 Jan 2018 10:00 BRT");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Sat, 6 Jan 2018 10:15 BRT"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is unlocked because of the new unlock override.
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Sat, 6 Jan 2018 10:15 BRT"),
            TimeDelta::from_minutes(30),
        );
        let time_three = utils::time_from_string("Sat, 6 Jan 2018 10:30 BRT");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(150),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Sat, 6 Jan 2018 10:45 BRT"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_update_time_window_limit_cancel_override_with_duration() {
        let timezone = utils::create_time_zone("GMT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 GMT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::WEDNESDAY,
            utils::create_time(22, 0),
            utils::create_time(10, 0),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2018 21:45 GMT"),
            TimeDelta::from_minutes(30),
        );
        // Check that the device is unlocked because of the override.
        let time_one = utils::time_from_string("Wed, 3 Jan 2018 22:00 GMT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Wed, 3 Jan 2018 22:15 GMT"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the override is cancelled when the time window limit is updated.
        let time_two = utils::time_from_string("Wed, 3 Jan 2018 22:15 GMT");
        utils::add_time_window_limit(
            &mut policy,
            utils::WEDNESDAY,
            utils::create_time(23, 0),
            utils::create_time(10, 0),
            time_two,
        );
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_two,
            time_two,
            timezone.as_ref(),
            None,
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Wed, 3 Jan 2018 23:00 GMT"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
    }

    #[test]
    fn get_state_update_usage_limit_cancel_override_with_duration() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::SUNDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the device is unlocked because of the usage time.
        let time_one = utils::time_from_string("Sun, 7 Jan 2018 9:45 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(105),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(15),
            next_state_change_time: utils::time_from_string("Sun, 7 Jan 2018 10:00 PST"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is unlocked because of the unlock override.
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Sun, 7 Jan 2018 9:45 PST"),
            TimeDelta::from_minutes(30),
        );
        let time_two = utils::time_from_string("Sun, 7 Jan 2018 10:00 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Sun, 7 Jan 2018 10:15 PST"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the override is cancelled when the usage limit is updated.
        let time_three = utils::time_from_string("Sun, 7 Jan 2018 10:15 PST");
        utils::add_time_usage_limit(
            &mut policy,
            utils::SUNDAY,
            TimeDelta::from_hours(3),
            time_three,
        );
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_hours(1),
            next_state_change_time: utils::time_from_string("Sun, 7 Jan 2018 11:15 PST"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_update_yesterdays_time_window_limit_cancel_override_with_duration() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(22, 0),
            utils::create_time(10, 0),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Tue, 2 Jan 2018 0:00 PST"),
            TimeDelta::from_minutes(30),
        );
        // Check that the device is unlocked because of the override.
        let time_one = utils::time_from_string("Tue, 2 Jan 2018 0:15 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 00:30 PST"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the override is cancelled when the time window limit is updated.
        let time_two = utils::time_from_string("Tue, 2 Jan 2018 0:15 PST");
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(23, 0),
            utils::create_time(10, 0),
            time_two,
        );
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_two,
            time_two,
            timezone.as_ref(),
            None,
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::FixedLimit,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Tue, 2 Jan 2018 10:00 PST"),
            next_unlock_time: utils::time_from_string("Tue, 2 Jan 2018 10:00 PST"),
            next_state_active_policy: PolicyType::NoPolicy,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
    }

    #[test]
    fn get_state_update_yesterdays_usage_limit_cancel_override_with_duration() {
        let timezone = utils::create_time_zone("PST");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 PST");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::FRIDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the device is unlocked because of the usage time.
        let time_one = utils::time_from_string("Fri, 5 Jan 2018 9:45 PST");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(105),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(15),
            next_state_change_time: utils::time_from_string("Fri, 5 Jan 2018 10:00 PST"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is unlocked because of the unlock override.
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Sat, 6 Jan 2018 0:00 PST"),
            TimeDelta::from_minutes(30),
        );
        let time_two = utils::time_from_string("Sat, 6 Jan 2018 0:15 PST");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_two,
            next_state_change_time: utils::time_from_string("Sat, 6 Jan 2018 0:30 PST"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the override is cancelled when the usage limit is updated.
        let time_three = utils::time_from_string("Sat, 6 Jan 2018 0:30 PST");
        utils::add_time_usage_limit(
            &mut policy,
            utils::FRIDAY,
            TimeDelta::from_hours(3),
            time_three,
        );
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_hours(1),
            next_state_change_time: utils::time_from_string("Sat, 6 Jan 2018 1:30 PST"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_update_time_window_limit_cancel_override_with_duration_after_lock() {
        let timezone = utils::create_time_zone("GMT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 GMT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_window_limit(
            &mut policy,
            utils::WEDNESDAY,
            utils::create_time(22, 0),
            utils::create_time(10, 0),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2018 22:00 GMT"),
            TimeDelta::from_minutes(30),
        );
        // Check that the device is unlocked because of the override.
        let time_one = utils::time_from_string("Wed, 3 Jan 2018 22:15 GMT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Wed, 3 Jan 2018 22:30 GMT"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is locked when the duration is finished.
        let time_two = utils::time_from_string("Wed, 3 Jan 2018 22:30 GMT");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_minutes(60),
            time_two,
            time_two,
            timezone.as_ref(),
            None,
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 GMT"),
            next_unlock_time: utils::time_from_string("Thu, 4 Jan 2018 10:00 GMT"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the override is cancelled when the window limit is updated.
        let time_three = utils::time_from_string("Wed, 3 Jan 2018 23:00 GMT");
        utils::add_time_window_limit(
            &mut policy,
            utils::WEDNESDAY,
            utils::create_time(23, 30),
            utils::create_time(7, 0),
            time_three,
        );
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_three,
            time_three,
            timezone.as_ref(),
            None,
        );
        let expected_state_three = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Wed, 3 Jan 2018 23:30 GMT"),
            next_state_active_policy: PolicyType::FixedLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_update_usage_time_cancel_override_with_duration_after_lock() {
        let timezone = utils::create_time_zone("BRT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 BRT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::THURSDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the device is locked because of the usage time.
        let time_one = utils::time_from_string("Thu, 4 Jan 2018 10:00 BRT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Fri, 5 Jan 2018 6:00 BRT"),
            next_unlock_time: utils::time_from_string("Fri, 5 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::NoPolicy,
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is unlocked because of the unlock override.
        utils::add_override_with_duration(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Thu, 4 Jan 2018 11:00 BRT"),
            TimeDelta::from_hours(1),
        );
        let time_two = utils::time_from_string("Thu, 4 Jan 2018 11:30 BRT");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Thu, 4 Jan 2018 12:00 BRT"),
            next_state_active_policy: PolicyType::Override,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the override is cancelled when the usage limit is updated.
        let time_three = utils::time_from_string("Thu, 4 Jan 2018 12:00 BRT");
        utils::add_time_usage_limit(
            &mut policy,
            utils::THURSDAY,
            TimeDelta::from_hours(1),
            time_three,
        );
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Fri, 5 Jan 2018 6:00 BRT"),
            next_unlock_time: utils::time_from_string("Fri, 5 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::NoPolicy,
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn get_state_increase_usage_limit_after_locked() {
        let timezone = utils::create_time_zone("BRT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 BRT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::WEDNESDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the device is locked because of the usage limit.
        let time_one = utils::time_from_string("Wed, 3 Jan 2018 14:00 BRT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT"),
        };
        assert_eq_state(expected_state_one, state_one);
        // Create unlock.
        utils::add_override(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2018 15:00 BRT"),
        );
        // Check that the device is unlocked.
        let time_two = utils::time_from_string("Wed, 3 Jan 2018 15:00 BRT");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_one,
            next_state_change_time: Time::default(),
            next_state_active_policy: PolicyType::NoPolicy,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Create lock.
        utils::add_override(
            &mut policy,
            Action::Lock,
            utils::time_from_string("Wed, 3 Jan 2018 16:00 BRT"),
        );
        // Check that the device is locked because of the usage limit.
        let time_three = utils::time_from_string("Wed, 3 Jan 2018 16:00 BRT");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT"),
        };
        assert_eq_state(expected_state_three, state_three);
        // Update the usage time limit.
        utils::add_time_usage_limit(
            &mut policy,
            utils::WEDNESDAY,
            TimeDelta::from_hours(3),
            utils::time_from_string("3 Jan 2018 17:00 BRT"),
        );
        // Check that the device is unlocked with the remaining usage.
        let time_four = utils::time_from_string("Wed, 3 Jan 2018 17:00 BRT");
        let state_four = get_state(
            &policy,
            None,
            TimeDelta::from_hours(2),
            time_four,
            time_four,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_four = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(60),
            time_usage_limit_started: Time::default(),
            next_state_change_time: utils::time_from_string("Wed, 3 Jan 2018 18:00 BRT"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_four, state_four);
    }

    #[test]
    fn get_state_consecutive_locked_all_day_after_unlock() {
        let timezone = utils::create_time_zone("BRT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 BRT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::WEDNESDAY,
            TimeDelta::from_hours(0),
            last_updated,
        );
        utils::add_time_usage_limit(
            &mut policy,
            utils::THURSDAY,
            TimeDelta::from_hours(0),
            last_updated,
        );
        utils::add_time_usage_limit(
            &mut policy,
            utils::FRIDAY,
            TimeDelta::from_hours(0),
            last_updated,
        );
        // Check that the device is locked.
        let time_one = utils::time_from_string("Wed, 3 Jan 2018 7:00 BRT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_hours(0),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::UsageLimit,
            next_unlock_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT"),
        };
        assert_eq_state(expected_state_one, state_one);
        utils::add_override(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2018 7:30 BRT"),
        );
        // Check that the device is unlocked because of the override.
        let time_two = utils::time_from_string("Wed, 3 Jan 2018 8:00 BRT");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(0),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_two, state_two);
        // Check that the device is locked.
        let time_three = utils::time_from_string("Thu, 4 Jan 2018 8:00 BRT");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_hours(0),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Fri, 5 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::UsageLimit,
            next_unlock_time: utils::time_from_string("Fri, 5 Jan 2018 6:00 BRT"),
        };
        assert_eq_state(expected_state_three, state_three);
        // Check that the device is locked.
        let time_four = utils::time_from_string("Fri, 5 Jan 2018 8:00 BRT");
        let state_four = get_state(
            &policy,
            None,
            TimeDelta::from_hours(0),
            time_four,
            time_four,
            timezone.as_ref(),
            Some(&state_three),
        );
        let expected_state_four = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Sat, 6 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Sat, 6 Jan 2018 6:00 BRT"),
        };
        assert_eq_state(expected_state_four, state_four);
        // Check that the device is unlocked.
        let time_five = utils::time_from_string("Sat, 6 Jan 2018 6:00 BRT");
        let state_five = get_state(
            &policy,
            None,
            TimeDelta::from_hours(0),
            time_five,
            time_five,
            timezone.as_ref(),
            Some(&state_four),
        );
        let expected_state_five = State {
            is_locked: false,
            active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: false,
            next_state_change_time: utils::time_from_string("Wed, 10 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_five, state_five);
    }

    #[test]
    fn get_state_unlock_consecutive_locked_all_day() {
        let timezone = utils::create_time_zone("BRT");
        // Setup policy.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 BRT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::WEDNESDAY,
            TimeDelta::from_hours(0),
            last_updated,
        );
        utils::add_time_usage_limit(
            &mut policy,
            utils::THURSDAY,
            TimeDelta::from_hours(0),
            last_updated,
        );
        // Check that the device is locked.
        let time_one = utils::time_from_string("Wed, 3 Jan 2018 7:00 BRT");
        let state_one = get_state(
            &policy,
            None,
            TimeDelta::from_hours(0),
            time_one,
            time_one,
            timezone.as_ref(),
            None,
        );
        let expected_state_one = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::UsageLimit,
            next_unlock_time: utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT"),
        };
        assert_eq_state(expected_state_one, state_one);
        // Check that the device is locked.
        let time_two = utils::time_from_string("Thu, 4 Jan 2018 6:00 BRT");
        let state_two = get_state(
            &policy,
            None,
            TimeDelta::from_hours(0),
            time_two,
            time_two,
            timezone.as_ref(),
            Some(&state_one),
        );
        let expected_state_two = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Fri, 5 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::NoPolicy,
            next_unlock_time: utils::time_from_string("Fri, 5 Jan 2018 6:00 BRT"),
        };
        assert_eq_state(expected_state_two, state_two);
        utils::add_override(
            &mut policy,
            Action::Unlock,
            utils::time_from_string("Thu, 4 Jan 2018 7:30 BRT"),
        );
        // Check that the device is unlocked.
        let time_three = utils::time_from_string("Thu, 4 Jan 2018 8:00 BRT");
        let state_three = get_state(
            &policy,
            None,
            TimeDelta::from_hours(0),
            time_three,
            time_three,
            timezone.as_ref(),
            Some(&state_two),
        );
        let expected_state_three = State {
            is_locked: false,
            active_policy: PolicyType::Override,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::from_minutes(0),
            time_usage_limit_started: time_one,
            next_state_change_time: utils::time_from_string("Wed, 10 Jan 2018 6:00 BRT"),
            next_state_active_policy: PolicyType::UsageLimit,
            ..State::default()
        };
        assert_eq_state(expected_state_three, state_three);
    }

    #[test]
    fn local_override_and_window_time_limit() {
        let timezone = utils::create_time_zone("GMT");
        // Window time limit active between 18:00 and 7:00.
        let window_start = 18;
        let window_end = 7;
        // Current time is during Monday's window time limit.
        let current_time = utils::strict_time_from_string("Mon, 1 Jan 2018 19:00 GMT");
        let last_updated = current_time - TimeDelta::from_hours(4);
        let mut policy = Dict::new();
        utils::add_time_window_limit(
            &mut policy,
            utils::MONDAY,
            utils::create_time(window_start, 0),
            utils::create_time(window_end, 0),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut policy,
            utils::TUESDAY,
            utils::create_time(window_start, 0),
            utils::create_time(window_end, 0),
            last_updated,
        );
        // Local override started before latest policy update - should be ignored.
        let inactive_local_override = TimeLimitOverride::new(
            Action::Unlock,
            last_updated - TimeDelta::from_minutes(5),
            None,
        )
        .to_dictionary();
        let state = get_state(
            &policy,
            Some(&inactive_local_override),
            TimeDelta::ZERO,
            current_time,
            current_time,
            timezone.as_ref(),
            None,
        );
        let monday_bedtime_end = utils::strict_time_from_string("Tue, 2 Jan 2018 7:00 GMT");
        assert!(state.is_locked);
        assert_eq!(PolicyType::FixedLimit, state.active_policy);
        assert_eq!(PolicyType::NoPolicy, state.next_state_active_policy);
        assert_eq!(monday_bedtime_end, state.next_state_change_time);
        assert_eq!(monday_bedtime_end, state.next_unlock_time);
        // Local override started after last policy update - should take effect.
        let active_local_override = TimeLimitOverride::new(
            Action::Unlock,
            current_time - TimeDelta::from_minutes(5),
            None,
        )
        .to_dictionary();
        let state = get_state(
            &policy,
            Some(&active_local_override),
            TimeDelta::ZERO,
            current_time,
            current_time,
            timezone.as_ref(),
            None,
        );
        let tuesday_bedtime_start = utils::strict_time_from_string("Tue, 2 Jan 2018 18:00 GMT");
        // Unlocked by local override.
        assert!(!state.is_locked);
        assert_eq!(PolicyType::Override, state.active_policy);
        assert_eq!(PolicyType::FixedLimit, state.next_state_active_policy);
        assert_eq!(tuesday_bedtime_start, state.next_state_change_time);
        // Unlocked - no next unlock.
        assert_eq!(Time::default(), state.next_unlock_time);
    }

    #[test]
    fn local_override_and_time_usage_limit() {
        let timezone = utils::create_time_zone("GMT");
        let daily_limit = TimeDelta::from_hours(2);
        let timestamp = utils::strict_time_from_string("Mon, 1 Jan 2018 15:00 GMT");
        let last_updated = timestamp - TimeDelta::from_hours(4);
        let mut policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(&mut policy, utils::MONDAY, daily_limit, last_updated);
        utils::add_time_usage_limit(&mut policy, utils::TUESDAY, daily_limit, last_updated);
        let next_day_reset = utils::strict_time_from_string("Mon, 2 Jan 2018 6:00 GMT");
        // Previous state - locked by time usage limit.
        let usage_limit_lock_state = State {
            is_locked: true,
            active_policy: PolicyType::UsageLimit,
            next_state_active_policy: PolicyType::NoPolicy,
            is_time_usage_limit_enabled: true,
            remaining_usage: TimeDelta::ZERO,
            time_usage_limit_started: timestamp,
            next_unlock_time: next_day_reset,
            next_state_change_time: next_day_reset,
        };
        // Local override started before usage time limit - should be ignored.
        let inactive_local_override =
            TimeLimitOverride::new(Action::Unlock, timestamp - TimeDelta::from_minutes(5), None)
                .to_dictionary();
        let current_time = timestamp + TimeDelta::from_minutes(10);
        let state = get_state(
            &policy,
            Some(&inactive_local_override),
            daily_limit,
            current_time,
            current_time,
            timezone.as_ref(),
            Some(&usage_limit_lock_state),
        );
        // State did not change from previous state - time usage lock still active.
        assert_eq_state(usage_limit_lock_state, state);
        // Local override that started after usage time limit - should take effect.
        let active_local_override =
            TimeLimitOverride::new(Action::Unlock, current_time, None).to_dictionary();
        let state = get_state(
            &policy,
            Some(&active_local_override),
            daily_limit,
            current_time,
            current_time,
            timezone.as_ref(),
            Some(&usage_limit_lock_state),
        );
        // Unlocked by local override.
        assert!(!state.is_locked);
        assert_eq!(PolicyType::Override, state.active_policy);
        assert_eq!(PolicyType::UsageLimit, state.next_state_active_policy);
        assert_eq!(next_day_reset + daily_limit, state.next_state_change_time);
        // Unlocked - no next unlock.
        assert_eq!(Time::default(), state.next_unlock_time);
    }

    #[test]
    fn local_override_and_remote_override() {
        let timezone = utils::create_time_zone("GMT");
        let current_time = utils::strict_time_from_string("Mon, 1 Jan 2018 15:00 GMT");
        let mut policy = Dict::new();
        utils::add_override(
            &mut policy,
            Action::Lock,
            current_time - TimeDelta::from_hours(1),
        );
        // Local override started before latest policy update - should be ignored.
        let inactive_local_override = TimeLimitOverride::new(
            Action::Unlock,
            current_time - TimeDelta::from_hours(2),
            None,
        )
        .to_dictionary();
        let state = get_state(
            &policy,
            Some(&inactive_local_override),
            TimeDelta::ZERO,
            current_time,
            current_time,
            timezone.as_ref(),
            None,
        );
        let next_day = utils::strict_time_from_string("Mon, 2 Jan 2018 00:00 GMT");
        assert!(state.is_locked);
        assert_eq!(PolicyType::Override, state.active_policy);
        assert_eq!(PolicyType::NoPolicy, state.next_state_active_policy);
        assert_eq!(next_day, state.next_state_change_time);
        assert_eq!(next_day, state.next_unlock_time);
        // Local override started after last policy update - should take effect.
        let active_local_override = TimeLimitOverride::new(
            Action::Unlock,
            current_time - TimeDelta::from_minutes(5),
            None,
        )
        .to_dictionary();
        let state = get_state(
            &policy,
            Some(&active_local_override),
            TimeDelta::ZERO,
            current_time,
            current_time,
            timezone.as_ref(),
            None,
        );
        // Unlocked by local override.
        assert!(!state.is_locked);
        assert_eq!(PolicyType::Override, state.active_policy);
        assert_eq!(PolicyType::NoPolicy, state.next_state_active_policy);
        // No next state.
        assert_eq!(Time::default(), state.next_state_change_time);
        // Unlocked - no next unlock.
        assert_eq!(Time::default(), state.next_unlock_time);
    }

    #[test]
    fn get_expected_reset_time_with_empty_policy() {
        let timezone = utils::create_time_zone("GMT");
        // Setup policy.
        let policy = Dict::new();
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 22:00");
        let reset_time = get_expected_reset_time(&policy, None, time_one, timezone.as_ref());
        assert_eq!(reset_time, utils::time_from_string("Tue, 2 Jan 2018 0:00"));
    }

    #[test]
    fn get_expected_reset_time_with_custom_policy() {
        let timezone = utils::create_time_zone("EST");
        // Setup policy.
        let policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        // Check that it resets in the same day.
        let time_one = utils::time_from_string("Tue, 2 Jan 2018 6:00 EST");
        let reset_time_one = get_expected_reset_time(&policy, None, time_one, timezone.as_ref());
        assert_eq!(
            reset_time_one,
            utils::time_from_string("Tue, 2 Jan 2018 8:00 EST")
        );
        // Checks that it resets on the following day.
        let time_two = utils::time_from_string("Tue, 2 Jan 2018 10:00 EST");
        let reset_time_two = get_expected_reset_time(&policy, None, time_two, timezone.as_ref());
        assert_eq!(
            reset_time_two,
            utils::time_from_string("Wed, 3 Jan 2018 8:00 EST")
        );
    }

    #[test]
    fn get_time_usage_limit_reset_time_test() {
        // If there is no valid time usage limit in the policy, default value
        // (midnight) should be returned.
        let empty_time_limit_dictionary = Dict::new();
        assert_eq!(
            TimeDelta::from_hours(0),
            get_time_usage_limit_reset_time(&empty_time_limit_dictionary)
        );
        // If reset time is specified in the time usage limit policy, its value should
        // be returned.
        let hour = 8;
        let minutes = 30;
        let time_usage_limit = dict_of(vec![(
            "reset_at",
            Value::Dict(utils::create_policy_time(utils::create_time(hour, minutes))),
        )]);
        let time_limit_dictionary =
            dict_of(vec![("time_usage_limit", Value::Dict(time_usage_limit))]);
        assert_eq!(
            TimeDelta::from_hours(hour) + TimeDelta::from_minutes(minutes),
            get_time_usage_limit_reset_time(&time_limit_dictionary)
        );
    }

    #[test]
    fn get_remaining_time_usage_with_empty_policy() {
        let timezone = utils::create_time_zone("BRT");
        // Setup policy.
        let policy = Dict::new();
        let time_one = utils::time_from_string("Mon, 1 Jan 2018 22:00");
        let remaining_usage =
            get_remaining_time_usage(&policy, None, time_one, TimeDelta::ZERO, timezone.as_ref());
        assert_eq!(remaining_usage, None);
    }

    #[test]
    fn get_remaining_time_usage_with_policy() {
        let timezone = utils::create_time_zone("BRT");
        // Setup policy with a time usage of 2 hours.
        let last_updated = utils::time_from_string("1 Jan 2018 8:00 BRT");
        let mut policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_time_usage_limit(
            &mut policy,
            utils::TUESDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        utils::add_time_usage_limit(
            &mut policy,
            utils::WEDNESDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        // Check that the remaining time is 2 hours.
        let time_one = utils::time_from_string("Wed, 3 Jan 2018 10:00 BRT");
        let remaining_usage_one = get_remaining_time_usage(
            &policy,
            None,
            time_one,
            TimeDelta::from_hours(0),
            timezone.as_ref(),
        );
        assert!(remaining_usage_one.is_some());
        assert_eq!(remaining_usage_one, Some(TimeDelta::from_hours(2)));
        // Check that remaining time changes to 1 hour if device was used for 1 hour.
        let time_two = utils::time_from_string("Wed, 3 Jan 2018 11:00 BRT");
        let remaining_usage_two = get_remaining_time_usage(
            &policy,
            None,
            time_two,
            TimeDelta::from_hours(1),
            timezone.as_ref(),
        );
        assert!(remaining_usage_two.is_some());
        assert_eq!(remaining_usage_two, Some(TimeDelta::from_hours(1)));
    }

    #[test]
    fn updated_policy_types_empty_policies() {
        let old_policy = Dict::new();
        let new_policy = Dict::new();
        assert!(updated_policy_types(&old_policy, &new_policy).is_empty());
    }

    #[test]
    fn updated_policy_types_different_simple_overrides() {
        let mut old_policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_override(
            &mut old_policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2019 12:30 GMT"),
        );
        let mut new_policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        // New override was created on 4 Jan instead of 3 Jan.
        utils::add_override(
            &mut new_policy,
            Action::Unlock,
            utils::time_from_string("Wed, 4 Jan 2019 12:30 GMT"),
        );
        assert!(updated_policy_types(&old_policy, &new_policy).is_empty());
    }

    #[test]
    fn updated_policy_types_equivalent_policies() {
        let last_updated = utils::time_from_string("1 Jan 2019 8:00 BRT");
        let mut old_policy = utils::create_time_limit_policy(utils::create_time(6, 0));
        utils::add_time_usage_limit(
            &mut old_policy,
            utils::WEDNESDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut old_policy,
            utils::SUNDAY,
            utils::create_time(22, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut old_policy,
            Action::Unlock,
            utils::time_from_string("Mon, 1 Jan 2019 10:30 PST"),
            TimeDelta::from_hours(2),
        );
        let new_policy = old_policy.clone();
        assert!(updated_policy_types(&old_policy, &new_policy).is_empty());
    }

    #[test]
    fn updated_policy_types_different_usage_limit() {
        let last_updated = utils::time_from_string("1 Jan 2019 8:00 PST");
        let mut old_policy = utils::create_time_limit_policy(utils::create_time(7, 0));
        utils::add_time_usage_limit(
            &mut old_policy,
            utils::SATURDAY,
            TimeDelta::from_hours(2),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut old_policy,
            utils::THURSDAY,
            utils::create_time(21, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut old_policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2019 10:30 PST"),
            TimeDelta::from_hours(3),
        );
        let mut new_policy = utils::create_time_limit_policy(utils::create_time(7, 0));
        // New usage limit has a 3-hour duration instead of 2.
        utils::add_time_usage_limit(
            &mut new_policy,
            utils::SATURDAY,
            TimeDelta::from_hours(3),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut new_policy,
            utils::THURSDAY,
            utils::create_time(21, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut new_policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2019 10:30 PST"),
            TimeDelta::from_hours(3),
        );
        let updated_policies = updated_policy_types(&old_policy, &new_policy);
        assert_eq!(updated_policies.len(), 1);
        assert!(updated_policies.contains(&PolicyType::UsageLimit));
    }

    #[test]
    fn updated_policy_types_different_window_limit() {
        let last_updated = utils::time_from_string("1 Jan 2019 8:00 GMT");
        let mut old_policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_time_usage_limit(
            &mut old_policy,
            utils::TUESDAY,
            TimeDelta::from_hours(3),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut old_policy,
            utils::SUNDAY,
            utils::create_time(22, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut old_policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2019 12:30 GMT"),
            TimeDelta::from_hours(3),
        );
        let mut new_policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_time_usage_limit(
            &mut new_policy,
            utils::TUESDAY,
            TimeDelta::from_hours(3),
            last_updated,
        );
        // New window limit ends at 8 AM instead of 7:30 AM.
        utils::add_time_window_limit(
            &mut new_policy,
            utils::SUNDAY,
            utils::create_time(22, 0),
            utils::create_time(8, 0),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut new_policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2019 12:30 GMT"),
            TimeDelta::from_hours(3),
        );
        let updated_policies = updated_policy_types(&old_policy, &new_policy);
        assert_eq!(updated_policies.len(), 1);
        assert!(updated_policies.contains(&PolicyType::FixedLimit));
    }

    #[test]
    fn updated_policy_types_different_overrides_with_duration() {
        let last_updated = utils::time_from_string("1 Jan 2019 8:00 GMT");
        let mut old_policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_time_usage_limit(
            &mut old_policy,
            utils::TUESDAY,
            TimeDelta::from_hours(3),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut old_policy,
            utils::SUNDAY,
            utils::create_time(22, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut old_policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2019 12:30 GMT"),
            TimeDelta::from_hours(3),
        );
        let mut new_policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_time_usage_limit(
            &mut new_policy,
            utils::TUESDAY,
            TimeDelta::from_hours(3),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut new_policy,
            utils::SUNDAY,
            utils::create_time(22, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        // New override was created on 4 Jan instead of 3 Jan.
        utils::add_override_with_duration(
            &mut new_policy,
            Action::Unlock,
            utils::time_from_string("Wed, 4 Jan 2019 12:30 GMT"),
            TimeDelta::from_hours(3),
        );
        let updated_policies = updated_policy_types(&old_policy, &new_policy);
        assert_eq!(updated_policies.len(), 1);
        assert!(updated_policies.contains(&PolicyType::Override));
    }

    #[test]
    fn updated_policy_types_different_window_and_usage_limits() {
        let last_updated = utils::time_from_string("1 Jan 2019 8:00 KST");
        let mut old_policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        utils::add_time_usage_limit(
            &mut old_policy,
            utils::MONDAY,
            TimeDelta::from_hours(3),
            last_updated,
        );
        utils::add_time_window_limit(
            &mut old_policy,
            utils::SUNDAY,
            utils::create_time(22, 0),
            utils::create_time(7, 30),
            last_updated,
        );
        utils::add_override_with_duration(
            &mut old_policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2019 12:30 GMT"),
            TimeDelta::from_hours(3),
        );
        let mut new_policy = utils::create_time_limit_policy(utils::create_time(8, 0));
        // New usage limit is applied to Tuesdays not Mondays.
        utils::add_time_usage_limit(
            &mut new_policy,
            utils::TUESDAY,
            TimeDelta::from_hours(3),
            last_updated,
        );
        // New window limit ends 8 AM not 7:30 AM.
        utils::add_time_window_limit(
            &mut new_policy,
            utils::SUNDAY,
            utils::create_time(22, 0),
            utils::create_time(8, 0),
            utils::time_from_string("1 Jan 2019 9:00 KST"),
        );
        // New override has a 4-hour duration, not 3 hours.
        utils::add_override_with_duration(
            &mut new_policy,
            Action::Unlock,
            utils::time_from_string("Wed, 3 Jan 2019 12:30 GMT"),
            TimeDelta::from_hours(4),
        );
        let updated_policies = updated_policy_types(&old_policy, &new_policy);
        assert_eq!(updated_policies.len(), 3);
        assert!(updated_policies.contains(&PolicyType::UsageLimit));
        assert!(updated_policies.contains(&PolicyType::FixedLimit));
        assert!(updated_policies.contains(&PolicyType::Override));
    }

    #[test]
    fn policy_to_string_formats_the_policy_as_json() {
        // The helper of the C++ test utilities is not used by the unit tests
        // above; this checks its output so that it is compiled and run.
        let policy = dict_of(vec![("a", Value::Bool(true))]);
        assert_eq!(utils::policy_to_string(&policy), "{\"a\":true}");
    }
}
