// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/date_changed_helper.{h,cc}`.
//!
//! The C++ reads the current time with `base::Time::Now()`. Here the caller
//! passes it as `now`, and the local midnight comes from a `LocalTimeZone`.

use chromium_base::time::Time;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_segmentation_platform_s5::history::core::browser::segment_scorer::LocalTimeZone;

/// The part of Local State that the helper uses.
pub trait DateChangedPrefs {
    /// `PrefService::GetTime`. A never-set pref gives the null time.
    fn get_time(&self, path: &str) -> Time;
    /// `PrefService::SetTime`.
    fn set_time(&self, path: &str, value: Time);
}

impl DateChangedPrefs for components_prefs_s2::pref_service::PrefService {
    fn get_time(&self, path: &str) -> Time {
        components_prefs_s2::pref_service::PrefService::get_time(self, path)
    }
    fn set_time(&self, path: &str, value: Time) {
        components_prefs_s2::pref_service::PrefService::set_time(self, path, value);
    }
}

/// The day that `now` falls in, at local midnight.
fn current_date(zone: &dyn LocalTimeZone, now: Time) -> Time {
    // Use local midnight to ensure reporting is for calendar days, not UTC, and
    // avoid storing extra information about when this was called.
    zone.local_midnight(now)
}

fn update_stored_date(
    prefs: &impl DateChangedPrefs,
    pref_name: &str,
    zone: &dyn LocalTimeZone,
    now: Time,
) {
    prefs.set_time(pref_name, current_date(zone, now));
}

fn is_stored_date_today(
    prefs: &impl DateChangedPrefs,
    pref_name: &str,
    zone: &dyn LocalTimeZone,
    now: Time,
) -> bool {
    let stored_date = prefs.get_time(pref_name);
    if stored_date.is_null() {
        // Consider date unchanged if pref has never been set.
        update_stored_date(prefs, pref_name, zone, current_date(zone, now));
        return true;
    }
    // Ignore small changes in midnight such as time zone changes.
    (stored_date - current_date(zone, now)).in_hours().abs() < 12
}

/// `HasDateChangedSinceLastCall`. Returns true if the day stored in `pref_name`
/// differs from the day of `now` by a day or more.
pub fn has_date_changed_since_last_call(
    prefs: &impl DateChangedPrefs,
    pref_name: &str,
    now: Time,
    zone: &dyn LocalTimeZone,
) -> bool {
    if is_stored_date_today(prefs, pref_name, zone, now) {
        return false;
    }
    update_stored_date(prefs, pref_name, zone, now);
    true
}

/// `RegisterPref`: registers `pref_name` as a time preference with a null
/// default.
pub fn register_pref(registry: &PrefRegistrySimple, pref_name: &str) {
    registry.register_time_pref(pref_name, Time::default(), 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use std::cell::Cell;

    const TEST_PREF_NAME: &str = "TestPref";

    /// Local State with one time pref that starts out null.
    #[derive(Default)]
    struct FakePrefs {
        value: Cell<Option<Time>>,
    }

    impl DateChangedPrefs for FakePrefs {
        fn get_time(&self, path: &str) -> Time {
            assert_eq!(path, TEST_PREF_NAME);
            self.value.get().unwrap_or_default()
        }
        fn set_time(&self, path: &str, value: Time) {
            assert_eq!(path, TEST_PREF_NAME);
            self.value.set(Some(value));
        }
    }

    /// A local time zone with a fixed offset from UTC, in seconds. The C++
    /// tests use the zone of the machine, and the expectations are relative to
    /// its local midnight, so each test runs for several offsets.
    struct FixedOffsetZone {
        offset_secs: i64,
    }

    impl LocalTimeZone for FixedOffsetZone {
        fn local_midnight(&self, time: Time) -> Time {
            let local = time.to_time_t() + self.offset_secs;
            Time::from_time_t(local.div_euclid(86_400) * 86_400 - self.offset_secs)
        }
    }

    /// UTC, a zone east of UTC with a half-hour offset, and a zone west of UTC.
    fn zones() -> Vec<FixedOffsetZone> {
        [0, 5 * 3600 + 1800, -8 * 3600]
            .into_iter()
            .map(|offset_secs| FixedOffsetZone { offset_secs })
            .collect()
    }

    /// The local midnight of 2026-01-01 in `zone`, as the C++ tests take it from
    /// `TimeNowIgnoringOverride().LocalMidnight()`.
    fn midnight(zone: &FixedOffsetZone) -> Time {
        zone.local_midnight(Time::from_time_t(1_767_225_600 + 12 * 3600))
    }

    fn call(prefs: &FakePrefs, now: Time, zone: &FixedOffsetZone) -> bool {
        has_date_changed_since_last_call(prefs, TEST_PREF_NAME, now, zone)
    }

    // Should not consider date changed if the preference is not available.
    #[test]
    fn new_does_not_fire() {
        for zone in zones() {
            let prefs = FakePrefs::default();
            assert!(!call(&prefs, midnight(&zone), &zone));
        }
    }

    // Should consider date changed if the preference is more than a day old.
    #[test]
    fn old_fires() {
        for zone in zones() {
            let prefs = FakePrefs::default();
            let now = midnight(&zone) + TimeDelta::from_hours(10);
            call(&prefs, now, &zone);
            assert!(call(&prefs, now + TimeDelta::from_hours(25), &zone));
        }
    }

    // Should consider date changed if the preference is more than a day in the
    // future.
    #[test]
    fn future_fires() {
        for zone in zones() {
            let prefs = FakePrefs::default();
            let now = midnight(&zone) + TimeDelta::from_hours(10);
            call(&prefs, now, &zone);
            assert!(call(&prefs, now - TimeDelta::from_hours(25), &zone));
        }
    }

    // Should not consider date changed if the preference is earlier the same day.
    #[test]
    fn earlier_same_day_not_fired() {
        for zone in zones() {
            let prefs = FakePrefs::default();
            call(&prefs, midnight(&zone) + TimeDelta::from_hours(2), &zone);
            assert!(!call(
                &prefs,
                midnight(&zone) + TimeDelta::from_hours(22),
                &zone
            ));
        }
    }

    // Should not consider date changed if the preference is later the same day.
    #[test]
    fn later_same_day_not_fired() {
        for zone in zones() {
            let prefs = FakePrefs::default();
            call(&prefs, midnight(&zone) + TimeDelta::from_hours(22), &zone);
            assert!(!call(
                &prefs,
                midnight(&zone) + TimeDelta::from_hours(2),
                &zone
            ));
        }
    }

    // Should consider date changed if the preference is in the previous day.
    #[test]
    fn just_next_day_fired() {
        for zone in zones() {
            let prefs = FakePrefs::default();
            call(&prefs, midnight(&zone) - TimeDelta::from_minutes(5), &zone);
            assert!(call(
                &prefs,
                midnight(&zone) + TimeDelta::from_minutes(5),
                &zone
            ));
        }
    }

    // Should consider date changed if the preference is in the next day.
    #[test]
    fn just_previous_day_fired() {
        for zone in zones() {
            let prefs = FakePrefs::default();
            call(&prefs, midnight(&zone) + TimeDelta::from_minutes(5), &zone);
            assert!(call(
                &prefs,
                midnight(&zone) - TimeDelta::from_minutes(5),
                &zone
            ));
        }
    }
}
