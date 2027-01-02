// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/time_limits/app_time_limits_policy_builder.{h,cc}`.

use chrome_browser_s3::app_time_policy_helpers::{
    app_id_to_dict, app_limit_to_dict, reset_time_to_dict, ACTIVITY_REPORTING_ENABLED,
    APP_INFO_DICT, APP_LIMITS_ARRAY, RESET_AT_DICT,
};
use chrome_browser_s3::app_types::{AppId, AppLimit};
use chromium_base::value::{Dict, List, Value};

/// `app_time::AppTimeLimitsPolicyBuilder`: builds the value of the app time
/// limits policy.
pub struct AppTimeLimitsPolicyBuilder {
    /// `value_`: the policy dictionary.
    value: Dict,
}

impl Default for AppTimeLimitsPolicyBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl AppTimeLimitsPolicyBuilder {
    /// Creates a policy with no app limits, an empty reset time and activity
    /// reporting enabled.
    #[must_use]
    pub fn new() -> Self {
        let mut value = Dict::new();
        value.insert(APP_LIMITS_ARRAY.to_string(), Value::List(List::new()));
        value.insert(RESET_AT_DICT.to_string(), Value::Dict(Dict::new()));
        value.insert(ACTIVITY_REPORTING_ENABLED.to_string(), Value::Bool(true));
        Self { value }
    }

    /// `AddAppLimit`: adds an entry with the app and its limit.
    ///
    /// # Panics
    ///
    /// Panics (CHECK) if the app limits list is missing from the policy.
    pub fn add_app_limit(&mut self, app_id: &AppId, app_limit: &AppLimit) {
        let mut new_entry = Dict::new();
        new_entry.insert(
            APP_INFO_DICT.to_string(),
            Value::Dict(app_id_to_dict(app_id)),
        );
        // `AppLimitToDict` of an unknown restriction is NOTREACHED in the C++.
        let Some(app_limit_value) = app_limit_to_dict(app_limit) else {
            panic!("the restriction of the app limit is unknown");
        };
        new_entry.extend(app_limit_value);
        let Some(Value::List(list)) = self.value.get_mut(APP_LIMITS_ARRAY) else {
            panic!("the app limits list is missing");
        };
        list.push(Value::Dict(new_entry));
    }

    /// `SetResetTime`: sets the time at which the limits reset.
    pub fn set_reset_time(&mut self, hour: i32, minutes: i32) {
        self.value.insert(
            RESET_AT_DICT.to_string(),
            Value::Dict(reset_time_to_dict(hour, minutes)),
        );
    }

    /// `SetAppActivityReportingEnabled`.
    pub fn set_app_activity_reporting_enabled(&mut self, enabled: bool) {
        self.value
            .insert(ACTIVITY_REPORTING_ENABLED.to_string(), Value::Bool(enabled));
    }

    /// `value()`: the policy dictionary.
    #[must_use]
    pub fn value(&self) -> &Dict {
        &self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s3::app_types::AppRestriction;
    use chromium_base::time::{Time, TimeDelta};
    use components_services_s2::app_types::AppType;

    #[test]
    fn new_policy_has_defaults() {
        let builder = AppTimeLimitsPolicyBuilder::new();
        let value = builder.value();
        assert_eq!(value.get(APP_LIMITS_ARRAY), Some(&Value::List(List::new())));
        assert_eq!(value.get(RESET_AT_DICT), Some(&Value::Dict(Dict::new())));
        assert_eq!(
            value.get(ACTIVITY_REPORTING_ENABLED),
            Some(&Value::Bool(true))
        );
    }

    #[test]
    fn set_reset_time_and_reporting() {
        let mut builder = AppTimeLimitsPolicyBuilder::new();
        builder.set_reset_time(6, 30);
        builder.set_app_activity_reporting_enabled(false);
        let value = builder.value();
        assert_eq!(
            value.get(RESET_AT_DICT),
            Some(&Value::Dict(reset_time_to_dict(6, 30)))
        );
        assert_eq!(
            value.get(ACTIVITY_REPORTING_ENABLED),
            Some(&Value::Bool(false))
        );
    }

    #[test]
    #[should_panic(expected = "restriction of the app limit is unknown")]
    fn add_app_limit_with_unknown_restriction_is_refused() {
        let mut builder = AppTimeLimitsPolicyBuilder::new();
        let app_id = AppId::new(AppType::Arc, "com.example.app");
        // An unknown restriction needs a daily limit to pass the constructor.
        let limit = AppLimit::new(
            AppRestriction::Unknown,
            Some(TimeDelta::from_hours(1)),
            Time::UNIX_EPOCH + TimeDelta::from_micros(1_000_000),
        );
        builder.add_app_limit(&app_id, &limit);
    }

    #[test]
    fn add_app_limit_appends_an_entry() {
        let mut builder = AppTimeLimitsPolicyBuilder::new();
        let app_id = AppId::new(AppType::Arc, "com.example.app");
        let limit = AppLimit::new(
            AppRestriction::Blocked,
            None,
            Time::UNIX_EPOCH + TimeDelta::from_micros(1_000_000),
        );
        builder.add_app_limit(&app_id, &limit);
        let Some(Value::List(entries)) = builder.value().get(APP_LIMITS_ARRAY) else {
            panic!("the app limits list is missing");
        };
        assert_eq!(entries.len(), 1);
        let Value::Dict(entry) = &entries[0] else {
            panic!("the entry is not a dictionary");
        };
        assert_eq!(
            entry.get(APP_INFO_DICT),
            Some(&Value::Dict(app_id_to_dict(&app_id)))
        );
    }
}
