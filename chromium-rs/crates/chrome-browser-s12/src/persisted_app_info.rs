// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/time_limits/persisted_app_info.{h,cc}`.
//!
//! The dictionaries are the user pref values: `base::DictValue` is
//! [`Dict`] and `base::ListValue` is [`List`] of `chromium_base::value`.
//! The times are stored as microseconds since the Windows epoch, as text.
//!
//! `AppState` is an enum here. A stored int that is not one of its values is
//! not an app state, so the entry is rejected. The C++ `static_cast` keeps
//! any int. `base::Time::Now()` does not appear in this file.

use chrome_browser_s3::app_time_policy_helpers::{app_id_from_app_info_dict, app_id_to_dict};
use chrome_browser_s3::app_types::{ActiveTime, AppId, AppState};
use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};

// The following keys are stored in the user pref. A change of them makes
// old data fail to parse.
const APP_INFO_KEY: &str = "app_info";
const APP_STATE_KEY: &str = "app_state";
const RUNNING_ACTIVE_TIME_KEY: &str = "running_active_time";
const ACTIVE_TIMES_KEY: &str = "active_times";
const ACTIVE_FROM_KEY: &str = "active_from";
const ACTIVE_TO_KEY: &str = "active_to";

/// `AppState` from its stored int, for the values that `AppState` has.
fn app_state_from_int(value: i32) -> Option<AppState> {
    match value {
        0 => Some(AppState::Available),
        1 => Some(AppState::AlwaysAvailable),
        2 => Some(AppState::Blocked),
        3 => Some(AppState::LimitReached),
        4 => Some(AppState::Uninstalled),
        _ => None,
    }
}

/// `AppActivityFromDict(dict)`: an active time from its stored form. Returns
/// `None` if a time is missing or not an int, or if the period does not end
/// after it starts.
fn app_activity_from_dict(dict: &Dict) -> Option<ActiveTime> {
    let active_from = dict.get(ACTIVE_FROM_KEY).and_then(Value::as_str)?;
    let active_to = dict.get(ACTIVE_TO_KEY).and_then(Value::as_str)?;
    let active_from_microseconds: i64 = string_to_int(active_from)?;
    let active_to_microseconds: i64 = string_to_int(active_to)?;
    let active_from_time = Time::from_origin(TimeDelta::from_micros(active_from_microseconds));
    let active_to_time = Time::from_origin(TimeDelta::from_micros(active_to_microseconds));
    if active_to_time <= active_from_time {
        return None;
    }
    Some(ActiveTime::new(active_from_time, active_to_time))
}

/// `AppActivityToDict(active_time)`.
fn app_activity_to_dict(active_time: &ActiveTime) -> Dict {
    let serialize_time = |time: Time| time.since_origin().in_micros().to_string();
    let mut dict = Dict::new();
    dict.insert(
        ACTIVE_FROM_KEY.to_owned(),
        Value::String(serialize_time(active_time.active_from())),
    );
    dict.insert(
        ACTIVE_TO_KEY.to_owned(),
        Value::String(serialize_time(active_time.active_to())),
    );
    dict
}

/// `AppActiveTimesFromList(list)`: the valid active times of `list`, in order.
/// Entries that are not dictionaries or not valid are skipped.
fn app_active_times_from_list(list: Option<&List>) -> Vec<ActiveTime> {
    let Some(list) = list else {
        return Vec::new();
    };
    list.iter()
        .filter_map(Value::as_dict)
        .filter_map(app_activity_from_dict)
        .collect()
}

/// `PersistedAppInfo`: the state of an app that is stored for a child.
#[derive(Clone, Debug, PartialEq)]
pub struct PersistedAppInfo {
    app_id: AppId,
    app_state: AppState,
    active_running_time: TimeDelta,
    active_times: Vec<ActiveTime>,
}

impl PersistedAppInfo {
    /// `PersistedAppInfoFromDict(dict, include_app_activity_array)`. Returns
    /// `None` if `dict` is missing or is not valid. The active times are read
    /// only when `include_app_activity_array` is true.
    pub fn persisted_app_info_from_dict(
        dict: Option<&Dict>,
        include_app_activity_array: bool,
    ) -> Option<PersistedAppInfo> {
        let dict = dict?;
        let app_id = app_id_from_app_info_dict(Some(dict))?;
        let state = get_app_state_from_dict(Some(dict))?;
        let running_active_time = dict.get(RUNNING_ACTIVE_TIME_KEY).and_then(Value::as_str)?;
        let running_active_time_int: i64 = string_to_int(running_active_time)?;
        let active_times = if include_app_activity_array {
            app_active_times_from_list(dict.get(ACTIVE_TIMES_KEY).and_then(Value::as_list))
        } else {
            Vec::new()
        };
        Some(PersistedAppInfo::new(
            app_id,
            state,
            TimeDelta::from_micros(running_active_time_int),
            active_times,
        ))
    }

    /// `PersistedAppInfosFromList(list, include_app_activity_array)`: the
    /// valid entries of `list`, in order.
    pub fn persisted_app_infos_from_list(
        list: &List,
        include_app_activity_array: bool,
    ) -> Vec<PersistedAppInfo> {
        list.iter()
            .filter_map(|per_app_info| {
                PersistedAppInfo::persisted_app_info_from_dict(
                    per_app_info.as_dict(),
                    include_app_activity_array,
                )
            })
            .collect()
    }

    /// `PersistedAppInfo(app_id, state, active_running_time, active_times)`.
    pub fn new(
        app_id: AppId,
        state: AppState,
        active_running_time: TimeDelta,
        active_times: Vec<ActiveTime>,
    ) -> Self {
        PersistedAppInfo {
            app_id,
            app_state: state,
            active_running_time,
            active_times,
        }
    }

    /// `UpdateAppActivityPreference(dict, replace_activity)`: writes this app
    /// into `dict`. If `replace_activity` is true, the stored active times are
    /// replaced. Otherwise the active times of this app are appended, and the
    /// first one is merged into the last stored one when they can be merged.
    pub fn update_app_activity_preference(&self, dict: &mut Dict, replace_activity: bool) {
        dict.insert(
            APP_INFO_KEY.to_owned(),
            Value::Dict(app_id_to_dict(&self.app_id)),
        );
        dict.insert(APP_STATE_KEY.to_owned(), Value::Int(self.app_state as i32));
        dict.insert(
            RUNNING_ACTIVE_TIME_KEY.to_owned(),
            Value::String(self.active_running_time.in_micros().to_string()),
        );

        if replace_activity {
            let list: List = self
                .active_times
                .iter()
                .map(|entry| Value::Dict(app_activity_to_dict(entry)))
                .collect();
            dict.insert(ACTIVE_TIMES_KEY.to_owned(), Value::List(list));
            return;
        }

        // A value that is not a list is replaced by an empty list.
        let mut list: List = match dict.remove(ACTIVE_TIMES_KEY) {
            Some(Value::List(list)) => list,
            _ => Vec::new(),
        };
        self.append_active_times(&mut list);
        dict.insert(ACTIVE_TIMES_KEY.to_owned(), Value::List(list));
    }

    /// The part of `UpdateAppActivityPreference` that appends to `list`.
    fn append_active_times(&self, list: &mut List) {
        let Some(first) = self.active_times.first() else {
            return;
        };
        // If the last entry in `list` can be merged with the first entry of
        // `active_times`, merge them.
        let mut start_index = 0;
        if let Some(Value::Dict(mergeable_entry)) = list.last() {
            let merged = app_activity_from_dict(mergeable_entry)
                .and_then(|active_time| ActiveTime::merge(&active_time, first));
            if let Some(merged) = merged {
                if let Some(last) = list.last_mut() {
                    *last = Value::Dict(app_activity_to_dict(&merged));
                }
                start_index = 1;
            }
        }
        for active_time in self.active_times.iter().skip(start_index) {
            list.push(Value::Dict(app_activity_to_dict(active_time)));
        }
    }

    /// `RemoveActiveTimeEarlierThan(timestamp)`: keeps the active times that end
    /// after `timestamp`, and starts the one that contains it at `timestamp`.
    pub fn remove_active_time_earlier_than(&mut self, timestamp: Time) {
        let active_times = std::mem::take(&mut self.active_times);
        // `active_times` is empty now. Fill it with the active times after
        // `timestamp`.
        for mut entry in active_times {
            if entry.is_later_than(timestamp) {
                self.active_times.push(entry);
            } else if entry.contains(timestamp) {
                entry.set_active_from(timestamp);
                self.active_times.push(entry);
            }
        }
    }

    /// `ShouldRestoreApp()`: the app is installed, or has running time.
    pub fn should_restore_app(&self) -> bool {
        let is_installed = self.app_state() != AppState::Uninstalled;
        let has_active_running_time = self.active_running_time() > TimeDelta::from_secs(0);
        is_installed || has_active_running_time
    }

    /// `ShouldRemoveApp()`: the app should not be restored, and has no active
    /// times.
    pub fn should_remove_app(&self) -> bool {
        !self.should_restore_app() && self.active_times().is_empty()
    }

    /// `app_id()`.
    pub fn app_id(&self) -> &AppId {
        &self.app_id
    }

    /// `app_state()`.
    pub fn app_state(&self) -> AppState {
        self.app_state
    }

    /// `active_running_time()`.
    pub fn active_running_time(&self) -> TimeDelta {
        self.active_running_time
    }

    /// `active_times()`.
    pub fn active_times(&self) -> &[ActiveTime] {
        &self.active_times
    }
}

/// `PersistedAppInfo::GetAppStateFromDict(value)`. Returns `None` if `value`
/// is missing, has no int under the state key, or the int is not a state.
pub fn get_app_state_from_dict(value: Option<&Dict>) -> Option<AppState> {
    let state = value?.get(APP_STATE_KEY).and_then(Value::as_int)?;
    app_state_from_int(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_services_s2::app_types::AppType;

    /// The fixed time that the C++ test takes from `base::Time::Now()`.
    fn start_time() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_secs(1_700_000_000)
    }

    fn hours(n: i64) -> TimeDelta {
        TimeDelta::from_secs(3600 * n)
    }

    fn arc_app() -> AppId {
        AppId::new(AppType::Arc, "1")
    }

    #[test]
    fn remove_active_times() {
        let app = arc_app();
        let app_state = AppState::Available;
        let running_active_time = hours(5);
        let start = start_time();
        let activity = hours(1);
        let to_remove = ActiveTime::new(start, start + activity);
        let to_trim = ActiveTime::new(start + activity.mul(2), start + activity.mul(3));
        let to_keep = ActiveTime::new(start + activity.mul(4), start + activity.mul(5));
        let mut app_info = PersistedAppInfo::new(
            app,
            app_state,
            running_active_time,
            vec![to_remove, to_trim, to_keep],
        );
        assert!(app_info.active_times().contains(&to_remove));
        assert!(app_info.active_times().contains(&to_trim));
        assert!(app_info.active_times().contains(&to_keep));

        // 2.5 hours after the start.
        let report_time = start + TimeDelta::from_secs(9000);
        app_info.remove_active_time_earlier_than(report_time);
        assert_eq!(2, app_info.active_times().len());
        assert!(!app_info.active_times().contains(&to_remove));
        assert!(app_info.active_times().contains(&to_keep));
        let trimmed = ActiveTime::new(report_time, to_trim.active_to());
        assert!(app_info.active_times().contains(&trimmed));
    }

    #[test]
    fn update_app_activity_preference() {
        let app = arc_app();
        let app_state = AppState::Available;
        let running_active_time = hours(5);
        let start = start_time();
        let activity = hours(1);
        let entry1 = ActiveTime::new(start, start + activity);
        let entry2 = ActiveTime::new(start + activity.mul(2), start + activity.mul(3));
        let entry3 = ActiveTime::new(start + activity.mul(4), start + activity.mul(5));
        let app_info = PersistedAppInfo::new(
            app.clone(),
            app_state,
            running_active_time,
            vec![entry1, entry2, entry3],
        );
        let mut entry = Dict::new();
        app_info.update_app_activity_preference(&mut entry, false);

        let to_append = ActiveTime::new(start + activity.mul(6), start + activity.mul(7));
        let app_info2 = PersistedAppInfo::new(app, app_state, running_active_time, vec![to_append]);
        app_info2.update_app_activity_preference(&mut entry, false);

        let updated_entry = PersistedAppInfo::persisted_app_info_from_dict(Some(&entry), true);
        let updated_entry = updated_entry.expect("valid entry");
        let active_times = updated_entry.active_times();
        assert_eq!(active_times.len(), 4);
        assert_eq!(active_times[0], entry1);
        assert_eq!(active_times[1], entry2);
        assert_eq!(active_times[2], entry3);
        assert_eq!(active_times[3], to_append);

        app_info2.update_app_activity_preference(&mut entry, true);
        let final_entry = PersistedAppInfo::persisted_app_info_from_dict(Some(&entry), true);
        let final_entry = final_entry.expect("valid entry");
        assert_eq!(final_entry.active_times().len(), 1);
        assert_eq!(final_entry.active_times()[0], to_append);
    }

    #[test]
    fn invalid_active_time_in_pref() {
        let app = arc_app();
        let start = start_time();
        let active_time = ActiveTime::new(start, start + hours(1));
        let mut entry = Dict::new();
        PersistedAppInfo::new(
            app.clone(),
            AppState::Available,
            hours(1),
            vec![active_time],
        )
        .update_app_activity_preference(&mut entry, true);

        // Make the stored active time end before it starts.
        let Some(Value::List(list)) = entry.get_mut(ACTIVE_TIMES_KEY) else {
            panic!("active times are stored as a list");
        };
        let Some(Value::Dict(stored_active_time)) = list.last_mut() else {
            panic!("the active time is a dictionary");
        };
        let active_from = stored_active_time
            .get(ACTIVE_FROM_KEY)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let active_to = stored_active_time
            .get(ACTIVE_TO_KEY)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        stored_active_time.insert(ACTIVE_FROM_KEY.to_owned(), Value::String(active_to));
        stored_active_time.insert(ACTIVE_TO_KEY.to_owned(), Value::String(active_from));

        // The invalid active time is skipped.
        let info = PersistedAppInfo::persisted_app_info_from_dict(Some(&entry), true);
        let info = info.expect("valid entry");
        assert!(info.active_times().is_empty());

        // A new active time is appended after it.
        let next_active_time = ActiveTime::new(start + hours(2), start + hours(3));
        PersistedAppInfo::new(app, AppState::Available, hours(2), vec![next_active_time])
            .update_app_activity_preference(&mut entry, false);
        let info = PersistedAppInfo::persisted_app_info_from_dict(Some(&entry), true);
        let info = info.expect("valid entry");
        assert_eq!(info.active_times().len(), 1);
        assert_eq!(info.active_times()[0], next_active_time);
    }
}
