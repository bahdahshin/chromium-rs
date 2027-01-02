// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/edusumer/graduation_utils.{h,cc}`.
//!
//! The C++ code reads the current time and the local time zone through
//! `base::Time`. Here the current time is taken from the system clock, and the
//! calendar calls go through [`LocalTimeConverter`]. The `_at` functions take
//! the time and the converter, so that tests can give a fixed date.

use ash_constants_s2::ash_pref_names::GRADUATION_ENABLEMENT_STATUS;
use ash_system_s3::local_time_converter::{get_default_instance, LocalTimeConverter};
use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use components_prefs_s2::pref_service::PrefService;
use google_apis_common_s1::time_util::Exploded;
use std::time::{SystemTime, UNIX_EPOCH};

/// Dictionary keys used for accessing `kGraduationEnablementStatus` pref values.
const IS_ENABLED_KEY: &str = "is_enabled";
const START_DATE_KEY: &str = "start_date";
const END_DATE_KEY: &str = "end_date";
const DAY_KEY: &str = "day";
const MONTH_KEY: &str = "month";
const YEAR_KEY: &str = "year";

/// `base::Time::Now()` in seconds. The fraction of a second is not needed,
/// because the callers use the local midnight of the time.
fn now() -> Time {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| i64::try_from(duration.as_secs()).ok())
        .unwrap_or(0);
    Time::from_time_t(secs)
}

/// `base::Time::LocalMidnight()`, which is `Midnight(true)`: the local
/// midnight of the day of `time`. If midnight does not exist, as where the
/// clocks move at midnight, it is 01:00.
fn local_midnight(converter: &dyn LocalTimeConverter, time: Time) -> Time {
    let mut exploded = Exploded::default();
    converter.local_explode(time, &mut exploded);
    exploded.hour = 0;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    let mut out_time = Time::default();
    if converter.time_from_local_exploded(&exploded, &mut out_time) {
        return out_time;
    }
    exploded.hour = 1;
    let mut out_time = Time::default();
    converter.time_from_local_exploded(&exploded, &mut out_time);
    out_time
}

/// `base::DictValue::FindInt()`: only an integer value is found.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    dict.get(key).and_then(Value::as_int)
}

/// `base::DictValue::FindBool()`: only a boolean value is found.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(Value::as_bool)
}

/// `base::DictValue::FindDict()`: only a dictionary value is found.
fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key).and_then(Value::as_dict)
}

/// Returns a Time object representing a date at local midnight if the date is
/// valid. Returns `None` if the date is invalid.
fn get_local_midnight_time_for_date(
    converter: &dyn LocalTimeConverter,
    date: &Dict,
) -> Option<Time> {
    let day = find_int(date, DAY_KEY);
    let month = find_int(date, MONTH_KEY);
    let year = find_int(date, YEAR_KEY);
    let (Some(day), Some(month), Some(year)) = (day, month, year) else {
        return None;
    };

    let exploded = Exploded {
        day_of_month: day,
        month,
        year,
        hour: 0,
        minute: 0,
        second: 0,
        millisecond: 0,
        ..Exploded::default()
    };

    let mut time = Time::default();
    if !converter.time_from_local_exploded(&exploded, &mut time) {
        return None;
    }
    Some(local_midnight(converter, time))
}

/// Returns true if the `is_enabled` key in the policy is set to true.
fn is_policy_enabled(graduation_policy_pref: &Dict) -> bool {
    if graduation_policy_pref.is_empty() {
        return false;
    }
    find_bool(graduation_policy_pref, IS_ENABLED_KEY).unwrap_or(false)
}

/// `HasUpcomingGraduationEnablementChange()` with the time and the calendar
/// given. The pref is read from `pref_service`.
pub fn has_upcoming_graduation_enablement_change_at(
    pref_service: &PrefService,
    now: Time,
    converter: &dyn LocalTimeConverter,
) -> bool {
    let graduation_policy_pref = pref_service.get_dict(GRADUATION_ENABLEMENT_STATUS);
    if !is_policy_enabled(&graduation_policy_pref) {
        return false;
    }

    let current_time = local_midnight(converter, now);

    let mut is_future_start_time = false;
    if let Some(start_date_dict) = find_dict(&graduation_policy_pref, START_DATE_KEY) {
        let Some(start_time) = get_local_midnight_time_for_date(converter, start_date_dict) else {
            return false;
        };
        is_future_start_time = current_time < start_time;
    }

    let mut is_future_end_time = false;
    if let Some(end_date_dict) = find_dict(&graduation_policy_pref, END_DATE_KEY) {
        let Some(end_time) = get_local_midnight_time_for_date(converter, end_date_dict) else {
            return false;
        };
        // Since the app availability period is inclusive of the end date, the app
        // should be enabled until the day after the end date.
        is_future_end_time = current_time <= end_time;
    }

    is_future_start_time || is_future_end_time
}

/// `IsEligibleForGraduation()` with the time and the calendar given. The pref
/// is read from `pref_service`.
pub fn is_eligible_for_graduation_at(
    pref_service: &PrefService,
    now: Time,
    converter: &dyn LocalTimeConverter,
) -> bool {
    let graduation_policy_pref = pref_service.get_dict(GRADUATION_ENABLEMENT_STATUS);
    if !is_policy_enabled(&graduation_policy_pref) {
        return false;
    }

    // Compare the current date at local midnight time to the start and end dates
    // at local midnight time.
    let current_time = local_midnight(converter, now);

    if let Some(start_date_dict) = find_dict(&graduation_policy_pref, START_DATE_KEY) {
        let Some(start_time) = get_local_midnight_time_for_date(converter, start_date_dict) else {
            return false;
        };
        if current_time < start_time {
            return false;
        }
    }

    if let Some(end_date_dict) = find_dict(&graduation_policy_pref, END_DATE_KEY) {
        let Some(end_time) = get_local_midnight_time_for_date(converter, end_date_dict) else {
            return false;
        };
        if current_time > end_time {
            return false;
        }
    }

    true
}

/// Returns true if the Graduation policy has an upcoming enablement change, i.e.
/// the policy has a future start date, a future end date, or future start and
/// end dates. If the enablement period has passed, or if the policy is already
/// enabled with no end date, false is returned.
pub fn has_upcoming_graduation_enablement_change(pref_service: &PrefService) -> bool {
    has_upcoming_graduation_enablement_change_at(pref_service, now(), get_default_instance())
}

/// Checks Graduation eligibility by reading the `kGraduationEnablementStatus`
/// pref and determining if the Graduation app should be available.
pub fn is_eligible_for_graduation(pref_service: &PrefService) -> bool {
    is_eligible_for_graduation_at(pref_service, now(), get_default_instance())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_pref_store::{make_prefs_with_managed, MemoryStore};
    use components_prefs_s1::pref_registry::RegisteredPrefType;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use std::rc::Rc;

    const FAKE_DAY_OF_MONTH: i32 = 21;
    const FAKE_MONTH: i32 = 8;
    const FAKE_YEAR: i32 = 2024;

    /// `FakeTimeNow()`: August 21, 2024 at local midnight.
    fn fake_time_now() -> Time {
        let exploded = Exploded {
            day_of_month: FAKE_DAY_OF_MONTH,
            month: FAKE_MONTH,
            year: FAKE_YEAR,
            hour: 0,
            minute: 0,
            second: 0,
            millisecond: 0,
            ..Exploded::default()
        };
        let mut time = Time::default();
        assert!(get_default_instance().time_from_local_exploded(&exploded, &mut time));
        time
    }

    /// `GraduationUtilsTest`: a pref service with the graduation prefs, and a
    /// managed store that each test fills in.
    struct Fixture {
        prefs: Rc<PrefService>,
        managed: Rc<MemoryStore>,
    }

    impl Fixture {
        fn new() -> Self {
            let (prefs, managed) = make_prefs_with_managed(|registry| {
                // The entry of `RegisterProfilePrefs()` that these tests read.
                registry.register_preference(
                    GRADUATION_ENABLEMENT_STATUS,
                    Value::Dict(Dict::new()),
                    0,
                    RegisteredPrefType::Other,
                );
            });
            Self { prefs, managed }
        }

        /// `SetManagedPref(prefs::kGraduationEnablementStatus, dict)`.
        fn set_managed_pref(&self, dict: Dict) {
            self.managed
                .set_value(GRADUATION_ENABLEMENT_STATUS, Value::Dict(dict), 0);
        }

        fn has_upcoming_change(&self) -> bool {
            has_upcoming_graduation_enablement_change_at(
                &self.prefs,
                fake_time_now(),
                get_default_instance(),
            )
        }

        fn is_eligible(&self) -> bool {
            is_eligible_for_graduation_at(&self.prefs, fake_time_now(), get_default_instance())
        }
    }

    /// A dictionary of `is_enabled` set to `enabled`.
    fn enabled_dict(enabled: bool) -> Dict {
        let mut dict = Dict::new();
        dict.insert(IS_ENABLED_KEY.to_string(), Value::Bool(enabled));
        dict
    }

    /// A date dictionary with the given fields, in the order of the C++ code.
    fn date(day: Option<i32>, month: Option<i32>, year: Option<i32>) -> Value {
        let mut dict = Dict::new();
        if let Some(day) = day {
            dict.insert(DAY_KEY.to_string(), Value::Int(day));
        }
        if let Some(month) = month {
            dict.insert(MONTH_KEY.to_string(), Value::Int(month));
        }
        if let Some(year) = year {
            dict.insert(YEAR_KEY.to_string(), Value::Int(year));
        }
        Value::Dict(dict)
    }

    /// A full date of the fake month and year.
    fn fake_date(day: i32) -> Value {
        date(Some(day), Some(FAKE_MONTH), Some(FAKE_YEAR))
    }

    #[test]
    fn enabled_without_start_and_end_dates() {
        let fixture = Fixture::new();
        fixture.set_managed_pref(enabled_dict(true));

        assert!(!fixture.has_upcoming_change());
        assert!(fixture.is_eligible());
    }

    #[test]
    fn enabled_with_past_start_date() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(START_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH - 1));
        fixture.set_managed_pref(dict);

        assert!(!fixture.has_upcoming_change());
        assert!(fixture.is_eligible());
    }

    #[test]
    fn disabled_with_future_start_date() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(START_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH + 1));
        fixture.set_managed_pref(dict);

        assert!(fixture.has_upcoming_change());
        assert!(!fixture.is_eligible());
    }

    #[test]
    fn disabled_with_past_end_date() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(END_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH - 1));
        fixture.set_managed_pref(dict);

        assert!(!fixture.has_upcoming_change());
        assert!(!fixture.is_eligible());
    }

    #[test]
    fn enabled_with_future_end_date() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(END_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH + 1));
        fixture.set_managed_pref(dict);

        assert!(fixture.has_upcoming_change());
        assert!(fixture.is_eligible());
    }

    #[test]
    fn enabled_on_the_end_date() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(END_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH));
        fixture.set_managed_pref(dict);

        assert!(fixture.has_upcoming_change());
        assert!(fixture.is_eligible());
    }

    #[test]
    fn disabled_with_past_start_and_end_dates() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(START_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH - 3));
        dict.insert(END_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH - 1));
        fixture.set_managed_pref(dict);

        assert!(!fixture.has_upcoming_change());
        assert!(!fixture.is_eligible());
    }

    #[test]
    fn disabled_with_future_start_and_end_dates() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(START_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH + 1));
        dict.insert(END_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH + 3));
        fixture.set_managed_pref(dict);

        assert!(fixture.has_upcoming_change());
        assert!(!fixture.is_eligible());
    }

    #[test]
    fn disabled_with_missing_date_fields() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        // The start date has no month.
        dict.insert(
            START_DATE_KEY.to_string(),
            date(Some(FAKE_DAY_OF_MONTH + 1), None, Some(FAKE_YEAR)),
        );
        // The end date has no year.
        dict.insert(
            END_DATE_KEY.to_string(),
            date(Some(FAKE_DAY_OF_MONTH + 3), Some(FAKE_MONTH), None),
        );
        fixture.set_managed_pref(dict);

        assert!(!fixture.has_upcoming_change());
        assert!(!fixture.is_eligible());
    }

    #[test]
    fn enabled_with_start_and_end_dates() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(START_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH - 1));
        dict.insert(END_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH + 1));
        fixture.set_managed_pref(dict);

        assert!(fixture.has_upcoming_change());
        assert!(fixture.is_eligible());
    }

    #[test]
    fn disabled_with_invalid_start_date() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(START_DATE_KEY.to_string(), fake_date(0));
        fixture.set_managed_pref(dict);

        assert!(!fixture.has_upcoming_change());
        assert!(!fixture.is_eligible());
    }

    #[test]
    fn enabled_with_invalid_end_date() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(
            END_DATE_KEY.to_string(),
            date(Some(FAKE_DAY_OF_MONTH + 1), Some(0), Some(FAKE_YEAR)),
        );
        fixture.set_managed_pref(dict);

        assert!(!fixture.has_upcoming_change());
        assert!(!fixture.is_eligible());
    }

    #[test]
    fn disabled_with_invalid_date_range() {
        let fixture = Fixture::new();
        let mut dict = enabled_dict(true);
        dict.insert(START_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH - 1));
        dict.insert(END_DATE_KEY.to_string(), fake_date(FAKE_DAY_OF_MONTH - 3));
        fixture.set_managed_pref(dict);

        assert!(!fixture.has_upcoming_change());
        assert!(!fixture.is_eligible());
    }

    #[test]
    fn disabled() {
        let fixture = Fixture::new();
        fixture.set_managed_pref(enabled_dict(false));

        assert!(!fixture.has_upcoming_change());
        assert!(!fixture.is_eligible());
    }

    #[test]
    fn empty_pref() {
        let fixture = Fixture::new();

        assert!(!fixture.has_upcoming_change());
        assert!(!fixture.is_eligible());
    }
}
