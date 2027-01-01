// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/policy/status_collector/activity_storage.{h,cc}`.
//!
//! Activity time periods are stored in a dictionary pref. Each key is a day
//! key, optionally followed by `:` and the base64 encoded activity id. Each
//! value is the duration in milliseconds.
//!
//! Differences from the C++:
//! - The local time zone is the [`LocalTimeZone`] trait, passed to
//!   [`ActivityStorage::new`]. `Time::LocalMidnight` and `Time::LocalExplode`
//!   need a time zone, and none is in the tree.
//! - Activity ids are byte strings (`Vec<u8>`), as the pref keys hold them.
//! - `base::Time` arithmetic saturates where the C++ saturates (`Time::Max`,
//!   `TimeDelta::Max`). Sums on stored numbers saturate as well.
//! - `LOG(WARNING)` and `VLOG` are not ported. Unparsable pref entries are
//!   skipped, as in the C++.

use std::cmp::{max, min};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_ash_s12::time_utils::{from_utc_exploded, Exploded};
use chromium_base::strings::{base64_decode, base64_encode, string_to_int};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_proto::components::policy::proto::device_management_backend::TimePeriod;
use components_prefs_s2::pref_service::{PrefInitializationStatus, PrefService};
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;

/// `ActivityStorage::Activities`.
pub type Activities = Vec<TimePeriod>;

/// The activity periods by activity id. The id of periods without one is empty.
pub type ActivitiesById = BTreeMap<Vec<u8>, Activities>;

/// `kActivityKeySeparator`.
const ACTIVITY_KEY_SEPARATOR: char = ':';

/// The local time zone. `Time::LocalMidnight` and `Time::LocalExplode` of
/// `base::Time`.
pub trait LocalTimeZone {
    /// `Time::LocalMidnight()`: the local midnight of the day of `time`.
    fn local_midnight(&self, time: Time) -> Time;

    /// `Time::LocalExplode()`: the calendar fields of `time` in local time.
    fn local_explode(&self, time: Time) -> Exploded;
}

/// `ActivityStorage`: stores activity periods in a dictionary pref.
pub struct ActivityStorage {
    pref_service: Rc<PrefService>,
    pref_name: String,
    /// Distance from midnight. `get_beginning_of_day` uses this, as some
    /// implementations might have a different beginning of day from others.
    day_start_offset: TimeDelta,
    time_zone: Rc<dyn LocalTimeZone>,
}

impl ActivityStorage {
    /// Creates the storage. The data is kept under `pref_name` in
    /// `pref_service`, and aggregated by day. `day_start_offset` is added to
    /// `get_beginning_of_day`.
    ///
    /// # Panics
    ///
    /// Panics if the initialization of `pref_service` is still waiting, as the
    /// C++ `CHECK_NE` does.
    pub fn new(
        pref_service: Rc<PrefService>,
        pref_name: &str,
        day_start_offset: TimeDelta,
        time_zone: Rc<dyn LocalTimeZone>,
    ) -> Self {
        // An error while reading the preferences is tolerated, as on ChromeOS.
        assert!(
            !matches!(
                pref_service.get_initialization_status(),
                PrefInitializationStatus::Waiting
            ),
            "the preferences are still being read"
        );
        Self {
            pref_service,
            pref_name: pref_name.to_string(),
            day_start_offset,
            time_zone,
        }
    }

    /// Returns when the day of `timestamp` starts, plus the day start offset.
    ///
    /// # Panics
    ///
    /// Panics if `timestamp` is `Time::Max()`.
    pub fn get_beginning_of_day(&self, timestamp: Time) -> Time {
        assert!(timestamp != Time::MAX, "the beginning of day of Time::Max");
        add_time(
            self.time_zone.local_midnight(timestamp),
            self.day_start_offset,
        )
    }

    /// Clears the stored activity periods outside the storage range defined by
    /// `max_past_activity_interval` and `max_future_activity_interval` from
    /// `base_time`. The C++ defaults are `Days(0)` and `TimeDelta::Max()`.
    pub fn prune_activity_periods(
        &self,
        base_time: Time,
        max_past_activity_interval: TimeDelta,
        max_future_activity_interval: TimeDelta,
    ) {
        let min_time = sub_time(base_time, max_past_activity_interval);
        let max_time = if max_past_activity_interval == TimeDelta::MAX {
            Time::MAX
        } else {
            add_time(base_time, max_future_activity_interval)
        };
        self.trim_activity_periods(
            self.local_time_to_utc_day_start(min_time),
            self.local_time_to_utc_day_start(max_time),
        );
    }

    /// Trims the stored activity periods to only retain data within the
    /// `[min_day_key, max_day_key)` range.
    pub fn trim_activity_periods(&self, min_day_key: i64, max_day_key: i64) {
        let mut copy = Dict::new();
        self.for_each_activity_period_from_pref(|start, end, activity_id| {
            let day_key = start;
            // Remove data that is too old, or too far in the future.
            if start >= max_day_key || end <= min_day_key {
                return;
            }
            // Trim data that crosses the beginning and the ending thresholds.
            let start = max(start, min_day_key);
            let end = min(end, max_day_key);
            // Skip intervals where there was no activity.
            let duration = end.saturating_sub(start);
            if duration <= 0 {
                return;
            }
            let key = make_activity_period_pref_key(day_key, activity_id);
            copy.insert(key, Value::Int(saturated_i32(duration)));
        });
        // Flush the activities into the pref service.
        self.pref_service.set_dict(&self.pref_name, copy);
    }

    /// Trims the stored activity periods so that no two intervals of a day
    /// overlap. Each day has 24 hours of capacity, which the periods use in the
    /// order of their keys.
    pub fn remove_overlapping_activity_periods(&self) {
        let mut day_capacities: BTreeMap<i64, TimeDelta> = BTreeMap::new();
        let mut periods_by_activity_id = ActivitiesById::new();
        self.for_each_activity_period_from_pref(|start, end, activity_id| {
            let start_duration = day_capacities
                .entry(start)
                .or_insert(TimeDelta::from_days(1));
            if *start_duration == TimeDelta::ZERO {
                return;
            }
            let duration = min(
                delta_from_millis(end.saturating_sub(start)),
                *start_duration,
            );
            *start_duration -= duration;

            let period = TimePeriod {
                start_timestamp: Some(start),
                end_timestamp: Some(start.saturating_add(delta_in_millis(duration))),
                unknown_fields: Vec::new(),
            };
            periods_by_activity_id
                .entry(activity_id.to_vec())
                .or_default()
                .push(period);
        });

        self.set_activity_periods(&periods_by_activity_id);
    }

    /// Returns the activity periods that ended up to `end_time` and have no id.
    pub fn get_activity_periods_with_no_id(&self, end_time: Time) -> Activities {
        self.get_activity_periods(end_time)
            .remove(&Vec::new())
            .unwrap_or_default()
    }

    /// Returns all activity periods that ended up to `end_time`, by activity id.
    /// `Time::MAX` gives all of them.
    pub fn get_activity_periods(&self, end_time: Time) -> ActivitiesById {
        let day_key = self.local_time_to_utc_day_start(end_time);

        let mut periods_by_activity_id = ActivitiesById::new();
        self.for_each_activity_period_from_pref(|start, end, activity_id| {
            if end > day_key {
                return;
            }
            let period = TimePeriod {
                start_timestamp: Some(start),
                end_timestamp: Some(end),
                unknown_fields: Vec::new(),
            };
            periods_by_activity_id
                .entry(activity_id.to_vec())
                .or_default()
                .push(period);
        });
        periods_by_activity_id
    }

    /// Adds an activity period, split at the local midnights it crosses. An
    /// empty `activity_id` means that no id is stored.
    pub fn add_activity_period(&self, start: Time, end: Time, activity_id: &[u8]) {
        debug_assert!(start <= end);
        debug_assert!(start != Time::MAX);
        debug_assert!(end != Time::MAX);

        let mut update = ScopedDictPrefUpdate::new(&self.pref_service, &self.pref_name);
        update.get(|activity_times| {
            let mut start = start;
            // Assign the period to day buckets in local time.
            let mut midnight = self.get_beginning_of_day(start);
            while midnight < end {
                midnight = add_time(midnight, TimeDelta::from_days(1));
                let mut activity = delta_in_millis(time_minus(min(end, midnight), start));

                let day_key = self.local_time_to_utc_day_start(start);
                let key = make_activity_period_pref_key(day_key, activity_id);
                if let Some(previous_activity) = activity_times.get(&key).and_then(Value::as_int) {
                    activity += i64::from(previous_activity);
                }
                // `static_cast<int>` of the C++ keeps the low 32 bits.
                activity_times.insert(key, Value::Int(activity as i32));
                start = midnight;
            }
        });
    }

    /// Replaces the stored activity periods with `new_activity_periods`.
    fn set_activity_periods(&self, new_activity_periods: &ActivitiesById) {
        let mut copy = Dict::new();
        for (activity_id, activities) in new_activity_periods {
            for activity in activities {
                let start = activity.start_timestamp();
                let key = make_activity_period_pref_key(start, activity_id);
                copy.insert(
                    key,
                    Value::Int(saturated_i32(
                        activity.end_timestamp().saturating_sub(start),
                    )),
                );
            }
        }
        self.pref_service.set_dict(&self.pref_name, copy);
    }

    /// The day key of `timestamp`: the milliseconds since the Unix epoch of the
    /// UTC midnight that has the local date of the day of `timestamp`.
    fn local_time_to_utc_day_start(&self, timestamp: Time) -> i64 {
        if timestamp == Time::MAX {
            // A threshold of the report, not part of any activity interval.
            return in_millis_since_unix_epoch(timestamp);
        }

        let mut day_start = self.get_beginning_of_day(timestamp);
        if timestamp < day_start {
            day_start = sub_time(day_start, TimeDelta::from_days(1));
        }
        let exploded = self.time_zone.local_explode(day_start);
        let out_time = from_utc_exploded(&exploded);
        // A local day that is read back from its own fields always converts.
        assert!(out_time.is_some(), "the local day start does not convert");
        out_time.map_or(0, in_millis_since_unix_epoch)
    }

    /// Calls `f(start, end, activity_id)` for each stored period with a positive
    /// duration, in the order of the pref keys. Entries that do not parse are
    /// skipped.
    fn for_each_activity_period_from_pref(&self, mut f: impl FnMut(i64, i64, &[u8])) {
        let stored_activity_periods = self.pref_service.get_dict(&self.pref_name);
        for (key, value) in &stored_activity_periods {
            let Some((timestamp, activity_id)) = parse_activity_period_pref_key(key) else {
                continue;
            };
            let Some(duration) = value.as_int() else {
                continue;
            };
            if duration > 0 {
                f(
                    timestamp,
                    timestamp.saturating_add(i64::from(duration)),
                    &activity_id,
                );
            }
        }
    }
}

/// `ActivityStorage::MakeActivityPeriodPrefKey`: the pref key of a period that
/// starts at `start`. Without an id the key is the day key alone.
pub fn make_activity_period_pref_key(start: i64, activity_id: &[u8]) -> String {
    let day_key = start.to_string();
    if activity_id.is_empty() {
        return day_key;
    }
    format!(
        "{day_key}{ACTIVITY_KEY_SEPARATOR}{}",
        base64_encode(activity_id)
    )
}

/// `ActivityStorage::ParseActivityPeriodPrefKey`: the start and the activity
/// id of a pref key, or `None` if the key does not parse. A key without a
/// separator has an empty id.
pub fn parse_activity_period_pref_key(key: &str) -> Option<(i64, Vec<u8>)> {
    match key.split_once(ACTIVITY_KEY_SEPARATOR) {
        None => Some((string_to_int(key)?, Vec::new())),
        Some((day_key, encoded_id)) => {
            let start = string_to_int(day_key)?;
            let activity_id = base64_decode(encoded_id)?;
            Some((start, activity_id))
        }
    }
}

/// `base::saturated_cast<int>`.
fn saturated_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

/// `base::Milliseconds(int64)`, saturated.
fn delta_from_millis(millis: i64) -> TimeDelta {
    TimeDelta::from_micros(millis.saturating_mul(1_000))
}

/// `TimeDelta::InMilliseconds()`. Infinite deltas give the infinite number.
fn delta_in_millis(delta: TimeDelta) -> i64 {
    match delta.in_micros() {
        i64::MAX => i64::MAX,
        i64::MIN => i64::MIN,
        micros => micros / 1_000,
    }
}

/// `Time::InMillisecondsSinceUnixEpoch()`.
fn in_millis_since_unix_epoch(time: Time) -> i64 {
    if time == Time::MAX {
        return i64::MAX;
    }
    delta_in_millis(time_minus(time, Time::UNIX_EPOCH))
}

/// `Time - Time`, saturated.
fn time_minus(a: Time, b: Time) -> TimeDelta {
    TimeDelta::from_micros(
        a.since_origin()
            .in_micros()
            .saturating_sub(b.since_origin().in_micros()),
    )
}

/// `Time + TimeDelta`, saturated.
fn add_time(time: Time, delta: TimeDelta) -> Time {
    Time::from_origin(TimeDelta::from_micros(
        time.since_origin()
            .in_micros()
            .saturating_add(delta.in_micros()),
    ))
}

/// `Time - TimeDelta`, saturated.
fn sub_time(time: Time, delta: TimeDelta) -> Time {
    Time::from_origin(TimeDelta::from_micros(
        time.since_origin()
            .in_micros()
            .saturating_sub(delta.in_micros()),
    ))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromeos_ash_s12::time_utils::explode_utc;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    use super::*;

    const PREF_NAME: &str = "pref-name";

    /// The local time zone in the tests: a fixed offset from UTC, as Pacific
    /// daylight time, so that the local times of the tests have no gaps.
    const LOCAL_OFFSET: TimeDelta = TimeDelta::from_hours(-7);

    struct FixedOffsetZone;

    impl LocalTimeZone for FixedOffsetZone {
        fn local_midnight(&self, time: Time) -> Time {
            let mut midnight = self.local_explode(time);
            midnight.hour = 0;
            midnight.minute = 0;
            midnight.second = 0;
            midnight.millisecond = 0;
            sub_time(
                from_utc_exploded(&midnight).expect("a valid local midnight"),
                LOCAL_OFFSET,
            )
        }

        fn local_explode(&self, time: Time) -> Exploded {
            explode_utc(add_time(time, LOCAL_OFFSET))
        }
    }

    /// An in-memory user pref store that reports `read_error` when it is read.
    struct MemoryStore {
        values: RefCell<Dict>,
        read_error: PrefReadError,
    }

    impl PrefStore for MemoryStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
        }

        fn remove_value(&self, key: &str, _flags: u32) {
            self.values.borrow_mut().remove(key);
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            self.read_error
        }

        fn read_prefs(&self) -> PrefReadError {
            self.read_error
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// A local state with the dictionary pref that the tests use.
    fn make_service(read_error: PrefReadError) -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            PREF_NAME,
            Value::Dict(Dict::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let store: Rc<dyn PersistentPrefStore> = Rc::new(MemoryStore {
            values: RefCell::new(Dict::new()),
            read_error,
        });
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(store));
        factory.create(registry)
    }

    fn make_storage() -> ActivityStorage {
        ActivityStorage::new(
            make_service(PrefReadError::None),
            PREF_NAME,
            TimeDelta::from_days(0),
            Rc::new(FixedOffsetZone),
        )
    }

    /// The instant of a calendar time in the local time of the tests. The C++
    /// tests write these as "28-MAR-2020 11:30pm".
    fn local(year: i32, month: i32, day: i32, hour: i32, minute: i32) -> Time {
        sub_time(utc(year, month, day, hour, minute), LOCAL_OFFSET)
    }

    /// The instant of a calendar time in UTC. The C++ tests write these as
    /// "28-MAR-2020 12:00am" with `FromUTCString`.
    fn utc(year: i32, month: i32, day: i32, hour: i32, minute: i32) -> Time {
        from_utc_exploded(&Exploded {
            year,
            month,
            day_of_month: day,
            hour,
            minute,
            ..Exploded::default()
        })
        .expect("a valid UTC time")
    }

    fn activity(start: Time, end: Time) -> TimePeriod {
        TimePeriod {
            start_timestamp: Some(in_millis_since_unix_epoch(start)),
            end_timestamp: Some(in_millis_since_unix_epoch(end)),
            unknown_fields: Vec::new(),
        }
    }

    /// The periods of `id`, sorted, so that the order of the map does not matter.
    fn periods_of(periods: &ActivitiesById, id: &str) -> Activities {
        sorted(periods.get(id.as_bytes()).cloned().unwrap_or_default())
    }

    fn sorted(mut periods: Activities) -> Activities {
        periods.sort_by_key(|period| (period.start_timestamp(), period.end_timestamp()));
        periods
    }

    #[test]
    fn get_beginning_of_day() {
        let storage = make_storage();
        let time = local(2020, 3, 28, 23, 30);

        let day_beginning = storage.get_beginning_of_day(time);

        assert_eq!(day_beginning, local(2020, 3, 28, 0, 0));
    }

    #[test]
    fn prune_activity_periods() {
        let storage = make_storage();
        storage.add_activity_period(
            local(2020, 3, 25, 15, 30),
            local(2020, 3, 25, 18, 30),
            b"id1",
        );
        storage.add_activity_period(local(2020, 3, 26, 15, 0), local(2020, 3, 26, 19, 0), b"id1");
        storage.add_activity_period(
            local(2020, 3, 27, 14, 30),
            local(2020, 3, 27, 19, 30),
            b"id1",
        );
        storage.add_activity_period(local(2020, 3, 28, 14, 0), local(2020, 3, 28, 20, 0), b"id1");
        storage.add_activity_period(
            local(2020, 3, 29, 13, 30),
            local(2020, 3, 29, 20, 30),
            b"id1",
        );

        storage.prune_activity_periods(
            local(2020, 3, 27, 15, 30),
            TimeDelta::from_days(1),
            TimeDelta::from_days(2),
        );

        let activity_periods = storage.get_activity_periods(Time::MAX);
        assert_eq!(
            periods_of(&activity_periods, "id1"),
            sorted(vec![
                activity(utc(2020, 3, 26, 0, 0), utc(2020, 3, 26, 4, 0)),
                activity(utc(2020, 3, 27, 0, 0), utc(2020, 3, 27, 5, 0)),
                activity(utc(2020, 3, 28, 0, 0), utc(2020, 3, 28, 6, 0)),
            ])
        );
    }

    #[test]
    fn trim_activity_periods() {
        let storage = make_storage();
        storage.add_activity_period(
            local(2020, 3, 25, 15, 30),
            local(2020, 3, 25, 18, 30),
            b"id1",
        );
        storage.add_activity_period(local(2020, 3, 26, 15, 0), local(2020, 3, 26, 19, 0), b"id1");
        storage.add_activity_period(
            local(2020, 3, 27, 14, 30),
            local(2020, 3, 27, 19, 30),
            b"id1",
        );
        storage.add_activity_period(local(2020, 3, 28, 14, 0), local(2020, 3, 28, 20, 0), b"id1");
        storage.add_activity_period(
            local(2020, 3, 29, 13, 30),
            local(2020, 3, 29, 20, 30),
            b"id1",
        );

        storage.trim_activity_periods(
            in_millis_since_unix_epoch(utc(2020, 3, 26, 3, 0)),
            in_millis_since_unix_epoch(utc(2020, 3, 28, 2, 0)),
        );

        let activity_periods = storage.get_activity_periods(Time::MAX);
        assert_eq!(
            periods_of(&activity_periods, "id1"),
            sorted(vec![
                activity(utc(2020, 3, 26, 0, 0), utc(2020, 3, 26, 1, 0)),
                activity(utc(2020, 3, 27, 0, 0), utc(2020, 3, 27, 5, 0)),
                activity(utc(2020, 3, 28, 0, 0), utc(2020, 3, 28, 2, 0)),
            ])
        );
    }

    #[test]
    fn remove_overlapping_activity_periods() {
        let storage = make_storage();
        storage.add_activity_period(
            local(2020, 3, 26, 13, 30),
            local(2020, 3, 26, 20, 30),
            b"id1",
        );
        storage.add_activity_period(
            local(2020, 3, 26, 1, 30),
            local(2020, 3, 26, 20, 30),
            b"id2",
        );

        storage.remove_overlapping_activity_periods();

        let activity_periods = storage.get_activity_periods(Time::MAX);
        assert_eq!(
            periods_of(&activity_periods, "id1"),
            sorted(vec![activity(
                utc(2020, 3, 26, 0, 0),
                utc(2020, 3, 26, 7, 0)
            )])
        );
        assert_eq!(
            periods_of(&activity_periods, "id2"),
            sorted(vec![activity(
                utc(2020, 3, 26, 0, 0),
                utc(2020, 3, 26, 17, 0)
            )])
        );
    }

    #[test]
    fn get_activity_periods_with_no_id() {
        let storage = make_storage();
        storage.add_activity_period(local(2020, 3, 28, 16, 30), local(2020, 3, 28, 23, 30), b"");
        storage.add_activity_period(
            local(2020, 3, 29, 15, 30),
            local(2020, 3, 29, 20, 30),
            b"id1",
        );

        let activity_periods = storage.get_activity_periods_with_no_id(Time::MAX);
        assert_eq!(
            sorted(activity_periods),
            sorted(vec![activity(
                utc(2020, 3, 28, 0, 0),
                utc(2020, 3, 28, 7, 0)
            )])
        );
    }

    #[test]
    fn add_activity_period() {
        let storage = make_storage();
        storage.add_activity_period(
            local(2020, 3, 28, 23, 30),
            local(2020, 3, 28, 23, 45),
            b"id2",
        );
        storage.add_activity_period(
            local(2020, 3, 29, 15, 30),
            local(2020, 3, 31, 20, 30),
            b"id1",
        );
        storage.add_activity_period(
            local(2020, 3, 26, 1, 30),
            local(2020, 3, 26, 20, 30),
            b"id2",
        );

        let activity_periods = storage.get_activity_periods(Time::MAX);
        assert_eq!(
            periods_of(&activity_periods, "id1"),
            sorted(vec![
                activity(utc(2020, 3, 29, 0, 0), utc(2020, 3, 29, 8, 30)),
                activity(utc(2020, 3, 30, 0, 0), utc(2020, 3, 31, 0, 0)),
                activity(utc(2020, 3, 31, 0, 0), utc(2020, 3, 31, 20, 30)),
            ])
        );
        assert_eq!(
            periods_of(&activity_periods, "id2"),
            sorted(vec![
                activity(utc(2020, 3, 26, 0, 0), utc(2020, 3, 26, 19, 0)),
                activity(utc(2020, 3, 28, 0, 0), utc(2020, 3, 28, 0, 15)),
            ])
        );
    }

    #[test]
    fn initialization_status_error() {
        let service = make_service(PrefReadError::JsonParse);
        assert!(matches!(
            service.get_initialization_status(),
            PrefInitializationStatus::Error
        ));

        let storage = ActivityStorage::new(
            service,
            PREF_NAME,
            TimeDelta::from_days(0),
            Rc::new(FixedOffsetZone),
        );
        storage.add_activity_period(local(2020, 3, 28, 16, 30), local(2020, 3, 28, 23, 30), b"");

        assert_eq!(
            sorted(storage.get_activity_periods_with_no_id(Time::MAX)),
            sorted(vec![activity(
                utc(2020, 3, 28, 0, 0),
                utc(2020, 3, 28, 7, 0)
            )])
        );
    }
}
