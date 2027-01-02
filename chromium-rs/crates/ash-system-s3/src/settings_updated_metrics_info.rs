// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/input_device_settings/settings_updated_metrics_info.{h,cc}`.

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use device_bluetooth_s10::values_util::{time_to_value, value_to_time};

const LOCAL_FIRST_CONNECTION_KEY: &str = "initial_connection_time";
const CATEGORY_KEY: &str = "category";

const TIME_PERIOD_TO_KEY: [(TimePeriod, &str); 5] = [
    (TimePeriod::OneHour, "one_hour"),
    (TimePeriod::ThreeHours, "three_hours"),
    (TimePeriod::OneDay, "one_day"),
    (TimePeriod::ThreeDays, "three_days"),
    (TimePeriod::OneWeek, "one_week"),
];

const TIME_PERIOD_TO_TIME_DELTA: [(TimePeriod, TimeDelta); 5] = [
    (TimePeriod::OneHour, TimeDelta::from_hours(1)),
    (TimePeriod::ThreeHours, TimeDelta::from_hours(3)),
    (TimePeriod::OneDay, TimeDelta::from_days(1)),
    (TimePeriod::ThreeDays, TimeDelta::from_days(3)),
    (TimePeriod::OneWeek, TimeDelta::from_days(7)),
];

/// The periods that updates are counted in, from the shortest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimePeriod {
    OneHour = 0,
    ThreeHours = 1,
    OneDay = 2,
    ThreeDays = 3,
    OneWeek = 4,
}

impl TimePeriod {
    pub const MIN_VALUE: Self = Self::OneHour;
    pub const MAX_VALUE: Self = Self::OneWeek;
}

/// The category of the user. The values are persisted in prefs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    FirstEver = 0,
    Default = 1,
    Synced = 2,
}

impl Category {
    pub const MIN_VALUE: Self = Self::FirstEver;
    pub const MAX_VALUE: Self = Self::Synced;

    fn from_int(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::FirstEver),
            1 => Some(Self::Default),
            2 => Some(Self::Synced),
            _ => None,
        }
    }
}

/// Keeps track of settings updates, and converts them to and from a [`Dict`].
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsUpdatedMetricsInfo {
    category: Category,
    initial_connection_time: Time,
    time_period_counts: [i32; 5],
}

impl SettingsUpdatedMetricsInfo {
    pub fn new(category: Category, initial_connection_time: Time) -> Self {
        Self {
            category,
            initial_connection_time,
            time_period_counts: [0; 5],
        }
    }

    /// Reads the object from a [`Dict`]. Returns `None` if the category or the
    /// time is missing or not valid.
    pub fn from_dict(dict: &Dict) -> Option<Self> {
        let category_int = dict.get(CATEGORY_KEY).and_then(Value::as_int)?;
        let category = Category::from_int(category_int)?;
        let initial_connection_time = dict
            .get(LOCAL_FIRST_CONNECTION_KEY)
            .and_then(value_to_time)?;

        let mut metric_info = Self::new(category, initial_connection_time);
        for (time_period, key) in TIME_PERIOD_TO_KEY {
            metric_info.time_period_counts[time_period as usize] =
                dict.get(key).and_then(Value::as_int).unwrap_or(0);
        }
        Some(metric_info)
    }

    /// Converts the object to a [`Dict`] to be stored in prefs.
    pub fn to_dict(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            LOCAL_FIRST_CONNECTION_KEY.to_string(),
            time_to_value(self.initial_connection_time),
        );
        dict.insert(CATEGORY_KEY.to_string(), Value::Int(self.category as i32));
        for (time_period, key) in TIME_PERIOD_TO_KEY {
            let count = self.time_period_counts[time_period as usize];
            if count > 0 {
                dict.insert(key.to_string(), Value::Int(count));
            }
        }
        dict
    }

    /// Records an update at `update_time`. Returns the period that the time
    /// falls in, or `None` if it is later than the longest period.
    ///
    /// # Panics
    ///
    /// Panics if `update_time` is before the initial connection time.
    pub fn record_settings_update(&mut self, update_time: Time) -> Option<TimePeriod> {
        assert!(update_time >= self.initial_connection_time);
        let time_since_initial_connection = update_time - self.initial_connection_time;
        for (time_period, time_delta) in TIME_PERIOD_TO_TIME_DELTA {
            if time_since_initial_connection < time_delta {
                let count = &mut self.time_period_counts[time_period as usize];
                *count = count.wrapping_add(1);
                return Some(time_period);
            }
        }
        None
    }

    /// The current count for `time_period`.
    pub fn get_count(&self, time_period: TimePeriod) -> i32 {
        self.time_period_counts[time_period as usize]
    }

    pub fn category(&self) -> Category {
        self.category
    }

    pub fn initial_connection_time(&self) -> Time {
        self.initial_connection_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL_FIRST_CONNECTION_KEY_TEST: &str = "initial_connection_time";
    const CATEGORY_KEY_TEST: &str = "category";

    fn days_since_windows_epoch(days: i64) -> Time {
        Time::from_origin(TimeDelta::from_days(days))
    }

    #[test]
    fn convert_to_dict() {
        for (category, days) in [
            (Category::FirstEver, 10000),
            (Category::Default, 20000),
            (Category::Synced, 30000),
        ] {
            let expected_time = days_since_windows_epoch(days);
            let metrics_info = SettingsUpdatedMetricsInfo::new(category, expected_time);
            let metrics_info_dict = metrics_info.to_dict();

            assert_eq!(
                metrics_info_dict
                    .get(CATEGORY_KEY_TEST)
                    .and_then(Value::as_int),
                Some(category as i32)
            );
            let time_value = metrics_info_dict.get(LOCAL_FIRST_CONNECTION_KEY_TEST);
            let time_from_dict = time_value.and_then(value_to_time);
            assert_eq!(time_from_dict, Some(expected_time));
        }
    }

    #[test]
    fn invalid_conversion_missing_time() {
        let mut dict = Dict::new();
        dict.insert(CATEGORY_KEY_TEST.to_string(), Value::Int(0));
        assert!(SettingsUpdatedMetricsInfo::from_dict(&dict).is_none());
    }

    #[test]
    fn invalid_conversion_missing_category() {
        let mut dict = Dict::new();
        dict.insert(
            LOCAL_FIRST_CONNECTION_KEY_TEST.to_string(),
            time_to_value(crate::time_now()),
        );
        assert!(SettingsUpdatedMetricsInfo::from_dict(&dict).is_none());
    }

    #[test]
    fn conversion_no_periods() {
        let expected_time = days_since_windows_epoch(10000);
        let mut dict = Dict::new();
        dict.insert(CATEGORY_KEY_TEST.to_string(), Value::Int(0));
        dict.insert(
            LOCAL_FIRST_CONNECTION_KEY_TEST.to_string(),
            time_to_value(expected_time),
        );
        let metrics_info = SettingsUpdatedMetricsInfo::from_dict(&dict);
        let Some(metrics_info) = metrics_info else {
            panic!("the dict is valid");
        };
        assert_eq!(metrics_info.category(), Category::FirstEver);
        assert_eq!(metrics_info.initial_connection_time(), expected_time);
    }

    #[test]
    fn conversion_invalid_category() {
        let expected_time = days_since_windows_epoch(10000);
        let mut dict = Dict::new();
        dict.insert(
            CATEGORY_KEY_TEST.to_string(),
            Value::Int(Category::MAX_VALUE as i32 + 1),
        );
        dict.insert(
            LOCAL_FIRST_CONNECTION_KEY_TEST.to_string(),
            time_to_value(expected_time),
        );
        assert!(SettingsUpdatedMetricsInfo::from_dict(&dict).is_none());
    }

    fn dict_with_all_periods(count_value_offset: i32) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            CATEGORY_KEY_TEST.to_string(),
            Value::Int(Category::MAX_VALUE as i32),
        );
        dict.insert(
            LOCAL_FIRST_CONNECTION_KEY_TEST.to_string(),
            time_to_value(days_since_windows_epoch(10000)),
        );
        for (index, key) in [
            "one_hour",
            "three_hours",
            "one_day",
            "three_days",
            "one_week",
        ]
        .into_iter()
        .enumerate()
        {
            dict.insert(
                key.to_string(),
                Value::Int(index as i32 + 1 + count_value_offset),
            );
        }
        dict
    }

    #[test]
    fn conversion_check_period_counts() {
        let dict = dict_with_all_periods(0);
        let Some(metrics_info) = SettingsUpdatedMetricsInfo::from_dict(&dict) else {
            panic!("the dict is valid");
        };
        assert_eq!(metrics_info.get_count(TimePeriod::OneHour), 1);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeHours), 2);
        assert_eq!(metrics_info.get_count(TimePeriod::OneDay), 3);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeDays), 4);
        assert_eq!(metrics_info.get_count(TimePeriod::OneWeek), 5);
    }

    #[test]
    fn conversion_check_period_counts_round_trip() {
        let dict = dict_with_all_periods(0);
        let Some(metrics_info) = SettingsUpdatedMetricsInfo::from_dict(&dict) else {
            panic!("the dict is valid");
        };
        let duplicate_dict = metrics_info.to_dict();
        assert_eq!(dict, duplicate_dict);
    }

    #[test]
    fn conversion_check_period_counts_all_zero() {
        let mut dict = Dict::new();
        dict.insert(
            CATEGORY_KEY_TEST.to_string(),
            Value::Int(Category::MAX_VALUE as i32),
        );
        dict.insert(
            LOCAL_FIRST_CONNECTION_KEY_TEST.to_string(),
            time_to_value(days_since_windows_epoch(10000)),
        );
        let Some(metrics_info) = SettingsUpdatedMetricsInfo::from_dict(&dict) else {
            panic!("the dict is valid");
        };
        for period in [
            TimePeriod::OneHour,
            TimePeriod::ThreeHours,
            TimePeriod::OneDay,
            TimePeriod::ThreeDays,
            TimePeriod::OneWeek,
        ] {
            assert_eq!(metrics_info.get_count(period), 0);
        }
    }

    #[test]
    fn check_count_updates() {
        let start_time = days_since_windows_epoch(10000);
        let mut metrics_info = SettingsUpdatedMetricsInfo::new(Category::FirstEver, start_time);

        // Update within one hour.
        assert_eq!(
            metrics_info.record_settings_update(start_time + TimeDelta::from_minutes(10)),
            Some(TimePeriod::OneHour)
        );
        assert_eq!(
            metrics_info.record_settings_update(start_time + TimeDelta::from_minutes(30)),
            Some(TimePeriod::OneHour)
        );
        assert_eq!(
            metrics_info.record_settings_update(start_time + TimeDelta::from_minutes(50)),
            Some(TimePeriod::OneHour)
        );
        assert_eq!(
            metrics_info.record_settings_update(start_time + TimeDelta::from_minutes(59)),
            Some(TimePeriod::OneHour)
        );
        assert_eq!(metrics_info.get_count(TimePeriod::OneHour), 4);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeHours), 0);

        // Update within one day.
        assert_eq!(
            metrics_info.record_settings_update(
                start_time + TimeDelta::from_hours(3) + TimeDelta::from_minutes(10)
            ),
            Some(TimePeriod::OneDay)
        );
        assert_eq!(
            metrics_info.record_settings_update(
                start_time + TimeDelta::from_hours(4) + TimeDelta::from_minutes(30)
            ),
            Some(TimePeriod::OneDay)
        );
        assert_eq!(
            metrics_info.record_settings_update(
                start_time + TimeDelta::from_hours(23) + TimeDelta::from_minutes(50)
            ),
            Some(TimePeriod::OneDay)
        );
        assert_eq!(metrics_info.get_count(TimePeriod::OneHour), 4);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeHours), 0);
        assert_eq!(metrics_info.get_count(TimePeriod::OneDay), 3);

        // Update within 3 days.
        assert_eq!(
            metrics_info.record_settings_update(
                start_time + TimeDelta::from_days(2) + TimeDelta::from_minutes(10)
            ),
            Some(TimePeriod::ThreeDays)
        );
        assert_eq!(metrics_info.get_count(TimePeriod::OneHour), 4);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeHours), 0);
        assert_eq!(metrics_info.get_count(TimePeriod::OneDay), 3);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeDays), 1);

        // Update within 1 week.
        assert_eq!(
            metrics_info.record_settings_update(
                start_time + TimeDelta::from_days(5) + TimeDelta::from_minutes(10)
            ),
            Some(TimePeriod::OneWeek)
        );
        assert_eq!(
            metrics_info.record_settings_update(start_time + TimeDelta::from_days(6)),
            Some(TimePeriod::OneWeek)
        );
        assert_eq!(metrics_info.get_count(TimePeriod::OneHour), 4);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeHours), 0);
        assert_eq!(metrics_info.get_count(TimePeriod::OneDay), 3);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeDays), 1);
        assert_eq!(metrics_info.get_count(TimePeriod::OneWeek), 2);

        // Update within 3 hours, done last to ensure the logic skips the
        // various time chunks.
        assert_eq!(
            metrics_info.record_settings_update(start_time + TimeDelta::from_hours(2)),
            Some(TimePeriod::ThreeHours)
        );
        assert_eq!(metrics_info.get_count(TimePeriod::OneHour), 4);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeHours), 1);
        assert_eq!(metrics_info.get_count(TimePeriod::OneDay), 3);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeDays), 1);
        assert_eq!(metrics_info.get_count(TimePeriod::OneWeek), 2);

        // If more than a week, nothing changes and the result is `None`.
        assert_eq!(
            metrics_info.record_settings_update(start_time + TimeDelta::from_days(7)),
            None
        );
        assert_eq!(metrics_info.get_count(TimePeriod::OneHour), 4);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeHours), 1);
        assert_eq!(metrics_info.get_count(TimePeriod::OneDay), 3);
        assert_eq!(metrics_info.get_count(TimePeriod::ThreeDays), 1);
        assert_eq!(metrics_info.get_count(TimePeriod::OneWeek), 2);
    }
}
