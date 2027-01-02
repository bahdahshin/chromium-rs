// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/time_limits/app_time_policy_helpers.h`
//! and `.cc`. The functions are in the C++ `ash::app_time::policy` namespace,
//! and the dictionary keys are the `policy` constants.
//!
//! Where the C++ reaches `NOTREACHED()` on a string from the policy, the Rust
//! returns `None` instead, and the caller returns `None` too. The C++ ends the
//! process in that case.

use std::collections::BTreeMap;

use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_services_s2::app_types::AppType;

use crate::app_types::{AppId, AppLimit, AppRestriction};

/// `policy::kUrlList`.
pub const URL_LIST: &str = "url_list";
/// `policy::kAppList`.
pub const APP_LIST: &str = "app_list";
/// `policy::kAppId`.
pub const APP_ID: &str = "app_id";
/// `policy::kAppType`.
pub const APP_TYPE: &str = "app_type";
/// `policy::kAppLimitsArray`.
pub const APP_LIMITS_ARRAY: &str = "app_limits";
/// `policy::kAppInfoDict`.
pub const APP_INFO_DICT: &str = "app_info";
/// `policy::kRestrictionEnum`.
pub const RESTRICTION_ENUM: &str = "restriction";
/// `policy::kDailyLimitInt`.
pub const DAILY_LIMIT_INT: &str = "daily_limit_mins";
/// `policy::kLastUpdatedString`.
pub const LAST_UPDATED_STRING: &str = "last_updated_millis";
/// `policy::kResetAtDict`.
pub const RESET_AT_DICT: &str = "reset_at";
/// `policy::kHourInt`.
pub const HOUR_INT: &str = "hour";
/// `policy::kMinInt`.
pub const MIN_INT: &str = "minute";
/// `policy::kActivityReportingEnabled`.
pub const ACTIVITY_REPORTING_ENABLED: &str = "activity_reporting_enabled";

/// `FindStr()`: the string at `key`, if the value there is a string.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// `FindInt()`: the int at `key`, if the value there is an int.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    dict.get(key).and_then(Value::as_int)
}

/// `FindBool()`.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(Value::as_bool)
}

/// `FindDict()`.
fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key).and_then(Value::as_dict)
}

/// `FindList()`.
fn find_list<'a>(dict: &'a Dict, key: &str) -> Option<&'a Vec<Value>> {
    dict.get(key).and_then(Value::as_list)
}

/// Converts `value` to `i32`, saturating at the ends of the range as
/// `saturated_cast` does.
fn saturated_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

/// `PolicyStringToAppType()`. Returns `None` for a string that is not known.
pub fn policy_string_to_app_type(app_type: &str) -> Option<AppType> {
    match app_type {
        "ARC" => Some(AppType::Arc),
        "BOREALIS" => Some(AppType::Borealis),
        // After the split of kChromeApp from kExtension, kExtension refers to
        // Chrome browser extensions only. The legacy kChromeApp string stays.
        "BROWSER-EXTENSION" => Some(AppType::Extension),
        "BRUSCHETTA" => Some(AppType::Bruschetta),
        "CROSTINI" => Some(AppType::Crostini),
        "EXTENSION" => Some(AppType::ChromeApp),
        "PLUGIN-VM" => Some(AppType::PluginVm),
        "REMOTE" => Some(AppType::Remote),
        "SYSTEM-WEB" => Some(AppType::SystemWeb),
        "WEB" => Some(AppType::Web),
        // The LACROS and BUILT-IN entries are old, and are still read so that
        // they can be purged.
        "UNKNOWN" | "BUILT-IN" | "LACROS-EXTENSION" | "LACROS-CHROME-APP" | "LACROS-BROWSER" => {
            Some(AppType::Unknown)
        }
        _ => None,
    }
}

/// `AppTypeToPolicyString()`.
pub fn app_type_to_policy_string(app_type: AppType) -> &'static str {
    match app_type {
        AppType::Arc => "ARC",
        AppType::Borealis => "BOREALIS",
        AppType::Extension => "BROWSER-EXTENSION",
        AppType::Bruschetta => "BRUSCHETTA",
        AppType::Crostini => "CROSTINI",
        AppType::ChromeApp => "EXTENSION",
        AppType::PluginVm => "PLUGIN-VM",
        AppType::Remote => "REMOTE",
        AppType::SystemWeb => "SYSTEM-WEB",
        AppType::Web => "WEB",
        AppType::Unknown => "UNKNOWN",
    }
}

/// `PolicyStringToAppRestriction()`. Returns `None` for a string that is not
/// known.
pub fn policy_string_to_app_restriction(restriction: &str) -> Option<AppRestriction> {
    match restriction {
        "BLOCK" => Some(AppRestriction::Blocked),
        "TIME_LIMIT" => Some(AppRestriction::TimeLimit),
        _ => None,
    }
}

/// `AppRestrictionToPolicyString()`. Returns `None` for `Unknown`.
pub fn app_restriction_to_policy_string(restriction: AppRestriction) -> Option<&'static str> {
    match restriction {
        AppRestriction::Blocked => Some("BLOCK"),
        AppRestriction::TimeLimit => Some("TIME_LIMIT"),
        AppRestriction::Unknown => None,
    }
}

/// `AppIdFromDict()`: reads the app id and type from `dict`. Both must be
/// non-empty strings, and the type must be known.
pub fn app_id_from_dict(dict: Option<&Dict>) -> Option<AppId> {
    let dict = dict?;
    let id = find_str(dict, APP_ID).filter(|id| !id.is_empty())?;
    let type_string = find_str(dict, APP_TYPE).filter(|t| !t.is_empty())?;
    let app_type = policy_string_to_app_type(type_string)?;
    Some(AppId::new(app_type, id))
}

/// `AppIdToDict()`.
pub fn app_id_to_dict(app_id: &AppId) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        APP_ID.to_string(),
        Value::String(app_id.app_id().to_string()),
    );
    dict.insert(
        APP_TYPE.to_string(),
        Value::String(app_type_to_policy_string(app_id.app_type()).to_string()),
    );
    dict
}

/// `AppIdFromAppInfoDict()`: reads the app id from the dictionary that is
/// stored under `APP_INFO_DICT`.
pub fn app_id_from_app_info_dict(dict: Option<&Dict>) -> Option<AppId> {
    let dict = dict?;
    let app_info = find_dict(dict, APP_INFO_DICT)?;
    app_id_from_dict(Some(app_info))
}

/// `AppLimitFromDict()`. Returns `None` if the restriction, the daily limit,
/// or the last update time is missing or invalid.
pub fn app_limit_from_dict(dict: &Dict) -> Option<AppLimit> {
    let restriction_string = find_str(dict, RESTRICTION_ENUM).filter(|s| !s.is_empty())?;
    let restriction = policy_string_to_app_restriction(restriction_string)?;

    let daily_limit_mins = find_int(dict, DAILY_LIMIT_INT);
    if (restriction == AppRestriction::TimeLimit && daily_limit_mins.is_none())
        || (restriction == AppRestriction::Blocked && daily_limit_mins.is_some())
    {
        return None;
    }

    let mut daily_limit = None;
    if let Some(mins) = daily_limit_mins {
        let limit = TimeDelta::from_minutes(i64::from(mins));
        if limit < TimeDelta::ZERO || limit > TimeDelta::from_hours(24) {
            return None;
        }
        daily_limit = Some(limit);
    }

    let last_updated_string = find_str(dict, LAST_UPDATED_STRING).filter(|s| !s.is_empty())?;
    let last_updated_millis: i64 = string_to_int(last_updated_string)?;
    let last_updated = Time::UNIX_EPOCH + TimeDelta::from_millis(last_updated_millis);
    Some(AppLimit::new(restriction, daily_limit, last_updated))
}

/// `AppLimitToDict()`. Returns `None` for a limit whose restriction is
/// `Unknown`.
pub fn app_limit_to_dict(limit: &AppLimit) -> Option<Dict> {
    let restriction = app_restriction_to_policy_string(limit.restriction())?;
    let mut dict = Dict::new();
    dict.insert(
        RESTRICTION_ENUM.to_string(),
        Value::String(restriction.to_string()),
    );
    if let Some(daily_limit) = limit.daily_limit() {
        dict.insert(
            DAILY_LIMIT_INT.to_string(),
            Value::Int(saturated_i32(daily_limit.in_minutes())),
        );
    }
    let last_updated_millis = (limit.last_updated() - Time::UNIX_EPOCH).in_millis();
    dict.insert(
        LAST_UPDATED_STRING.to_string(),
        Value::String(last_updated_millis.to_string()),
    );
    Some(dict)
}

/// `ResetTimeFromDict()`: the hour and minute under `RESET_AT_DICT`, as a
/// time of day from midnight.
pub fn reset_time_from_dict(dict: &Dict) -> Option<TimeDelta> {
    let reset_dict = find_dict(dict, RESET_AT_DICT)?;
    let hour = find_int(reset_dict, HOUR_INT)?;
    let minutes = find_int(reset_dict, MIN_INT)?;
    // Computed in 64 bits, so that the sum cannot overflow.
    let total_minutes = i64::from(hour) * 60 + i64::from(minutes);
    Some(TimeDelta::from_minutes(total_minutes))
}

/// `ResetTimeToDict()`: the hour and minute of a daily reset.
pub fn reset_time_to_dict(hour: i32, minutes: i32) -> Dict {
    let mut dict = Dict::new();
    dict.insert(HOUR_INT.to_string(), Value::Int(hour));
    dict.insert(MIN_INT.to_string(), Value::Int(minutes));
    dict
}

/// `ActivityReportingEnabledFromDict()`.
pub fn activity_reporting_enabled_from_dict(dict: &Dict) -> Option<bool> {
    find_bool(dict, ACTIVITY_REPORTING_ENABLED)
}

/// `AppLimitsFromDict()`. Invalid entries are skipped. If an app id appears
/// twice, the first entry is kept, as `std::map::emplace` does.
pub fn app_limits_from_dict(dict: &Dict) -> BTreeMap<AppId, AppLimit> {
    let mut app_limits = BTreeMap::new();
    let Some(limits_array) = find_list(dict, APP_LIMITS_ARRAY) else {
        return app_limits;
    };
    for entry in limits_array {
        let Some(entry_dict) = entry.as_dict() else {
            continue;
        };
        let Some(app_id) = app_id_from_app_info_dict(Some(entry_dict)) else {
            continue;
        };
        let Some(app_limit) = app_limit_from_dict(entry_dict) else {
            continue;
        };
        app_limits.entry(app_id).or_insert(app_limit);
    }
    app_limits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_strings_map_to_app_types() {
        assert_eq!(policy_string_to_app_type("ARC"), Some(AppType::Arc));
        assert_eq!(
            policy_string_to_app_type("BROWSER-EXTENSION"),
            Some(AppType::Extension)
        );
        assert_eq!(
            policy_string_to_app_type("EXTENSION"),
            Some(AppType::ChromeApp)
        );
        assert_eq!(
            policy_string_to_app_type("LACROS-BROWSER"),
            Some(AppType::Unknown)
        );
        assert_eq!(policy_string_to_app_type("bogus"), None);
        assert_eq!(
            app_type_to_policy_string(AppType::Extension),
            "BROWSER-EXTENSION"
        );
        assert_eq!(app_type_to_policy_string(AppType::ChromeApp), "EXTENSION");
    }

    #[test]
    fn restrictions_round_trip() {
        assert_eq!(
            policy_string_to_app_restriction("BLOCK"),
            Some(AppRestriction::Blocked)
        );
        assert_eq!(
            app_restriction_to_policy_string(AppRestriction::TimeLimit),
            Some("TIME_LIMIT")
        );
        assert_eq!(
            app_restriction_to_policy_string(AppRestriction::Unknown),
            None
        );
        assert_eq!(policy_string_to_app_restriction("time_limit"), None);
    }

    #[test]
    fn app_id_round_trips_through_dict() {
        let app_id = AppId::new(AppType::Web, "abc");
        let dict = app_id_to_dict(&app_id);
        assert_eq!(app_id_from_dict(Some(&dict)), Some(app_id.clone()));

        let mut info = Dict::new();
        info.insert(APP_INFO_DICT.to_string(), Value::Dict(dict.clone()));
        assert_eq!(app_id_from_app_info_dict(Some(&info)), Some(app_id));
        assert_eq!(app_id_from_app_info_dict(None), None);
    }

    #[test]
    fn app_id_rejects_empty_or_unknown_fields() {
        let mut dict = Dict::new();
        dict.insert(APP_ID.to_string(), Value::String(String::new()));
        dict.insert(APP_TYPE.to_string(), Value::String("WEB".to_string()));
        assert_eq!(app_id_from_dict(Some(&dict)), None);

        dict.insert(APP_ID.to_string(), Value::String("abc".to_string()));
        dict.insert(APP_TYPE.to_string(), Value::String("NOPE".to_string()));
        assert_eq!(app_id_from_dict(Some(&dict)), None);
        assert_eq!(app_id_from_dict(None), None);
    }

    #[test]
    fn app_limit_round_trips_through_dict() {
        let now = Time::UNIX_EPOCH + TimeDelta::from_millis(1_578_765_600_123);
        let limit = AppLimit::new(
            AppRestriction::TimeLimit,
            Some(TimeDelta::from_minutes(90)),
            now,
        );
        let dict = app_limit_to_dict(&limit);
        assert_eq!(
            dict.as_ref().and_then(|d| d.get(DAILY_LIMIT_INT)),
            Some(&Value::Int(90))
        );
        assert_eq!(dict.as_ref().and_then(app_limit_from_dict), Some(limit));

        let blocked = AppLimit::new(AppRestriction::Blocked, None, now);
        let blocked_dict = app_limit_to_dict(&blocked);
        assert_eq!(
            blocked_dict.as_ref().and_then(app_limit_from_dict),
            Some(blocked)
        );
    }

    #[test]
    fn app_limit_from_dict_rejects_invalid_entries() {
        let mut dict = Dict::new();
        dict.insert(
            RESTRICTION_ENUM.to_string(),
            Value::String("TIME_LIMIT".to_string()),
        );
        dict.insert(
            LAST_UPDATED_STRING.to_string(),
            Value::String("1000".to_string()),
        );
        // A time limit needs a daily limit.
        assert_eq!(app_limit_from_dict(&dict), None);

        dict.insert(DAILY_LIMIT_INT.to_string(), Value::Int(25 * 60));
        assert_eq!(app_limit_from_dict(&dict), None);

        dict.insert(DAILY_LIMIT_INT.to_string(), Value::Int(60));
        dict.insert(
            LAST_UPDATED_STRING.to_string(),
            Value::String("ten".to_string()),
        );
        assert_eq!(app_limit_from_dict(&dict), None);

        dict.insert(
            LAST_UPDATED_STRING.to_string(),
            Value::String("+1000".to_string()),
        );
        assert!(app_limit_from_dict(&dict).is_some());
    }

    #[test]
    fn reset_time_round_trips() {
        let mut dict = Dict::new();
        dict.insert(
            RESET_AT_DICT.to_string(),
            Value::Dict(reset_time_to_dict(6, 30)),
        );
        assert_eq!(
            reset_time_from_dict(&dict),
            Some(TimeDelta::from_minutes(6 * 60 + 30))
        );

        let mut missing_minutes = Dict::new();
        missing_minutes.insert(
            RESET_AT_DICT.to_string(),
            Value::Dict(BTreeMap::from([(HOUR_INT.to_string(), Value::Int(6))])),
        );
        assert_eq!(reset_time_from_dict(&missing_minutes), None);
        assert_eq!(reset_time_from_dict(&Dict::new()), None);
    }

    #[test]
    fn activity_reporting_reads_bool() {
        let mut dict = Dict::new();
        assert_eq!(activity_reporting_enabled_from_dict(&dict), None);
        dict.insert(ACTIVITY_REPORTING_ENABLED.to_string(), Value::Bool(true));
        assert_eq!(activity_reporting_enabled_from_dict(&dict), Some(true));
    }

    #[test]
    fn app_limits_keep_first_valid_entry_per_app() {
        let web_info = app_id_to_dict(&AppId::new(AppType::Web, "same"));
        let first = Dict::from([
            (APP_INFO_DICT.to_string(), Value::Dict(web_info.clone())),
            (
                RESTRICTION_ENUM.to_string(),
                Value::String("BLOCK".to_string()),
            ),
            (
                LAST_UPDATED_STRING.to_string(),
                Value::String("1".to_string()),
            ),
        ]);
        let second = Dict::from([
            (APP_INFO_DICT.to_string(), Value::Dict(web_info)),
            (
                RESTRICTION_ENUM.to_string(),
                Value::String("TIME_LIMIT".to_string()),
            ),
            (DAILY_LIMIT_INT.to_string(), Value::Int(5)),
            (
                LAST_UPDATED_STRING.to_string(),
                Value::String("2".to_string()),
            ),
        ]);
        let invalid = Value::String("not a dict".to_string());
        let root = Dict::from([(
            APP_LIMITS_ARRAY.to_string(),
            Value::List(vec![invalid, Value::Dict(first), Value::Dict(second)]),
        )]);
        let limits = app_limits_from_dict(&root);
        assert_eq!(limits.len(), 1);
        let app_id = AppId::new(AppType::Web, "same");
        assert_eq!(
            limits.get(&app_id).map(AppLimit::restriction),
            Some(AppRestriction::Blocked)
        );
    }
}
