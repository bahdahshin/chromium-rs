// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync_device_info/device_info_prefs.h` and `.cc`: the recently
//! used local cache GUIDs, which are kept in a list preference.
//!
//! The C++ reads `kSyncCrossDevice14DayExpiry` from the global feature list.
//! Here the garbage collection takes the [`FeatureList`] as an argument.

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::Value;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedListPrefUpdate;
use components_sync_s1::base::features::SYNC_CROSS_DEVICE_14_DAY_EXPIRY;

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

/// `kDeviceInfoRecentGUIDsWithTimestamps`: the preference for the recently
/// used cache GUIDs and their timestamps, in days since the Windows epoch.
/// Most recent first.
pub const DEVICE_INFO_RECENT_GUIDS_WITH_TIMESTAMPS: &str = "sync.local_device_guids_with_timestamp";

/// `kCacheGuidKey`.
const CACHE_GUID_KEY: &str = "cache_guid";
/// `kTimestampKey`.
const TIMESTAMP_KEY: &str = "timestamp";

/// `kMaxLocalCacheGuidsStored`: the most local device cache GUIDs that are
/// stored in the preferences.
const MAX_LOCAL_CACHE_GUIDS_STORED: usize = 30;

/// `GetMaxTimeDeltaLocalCacheGuidsStored()`: the time for which the cache GUIDs
/// are stored.
fn get_max_time_delta_local_cache_guids_stored(features: &FeatureList) -> TimeDelta {
    if features.is_enabled(&SYNC_CROSS_DEVICE_14_DAY_EXPIRY) {
        TimeDelta::from_days(14)
    } else {
        TimeDelta::from_days(10)
    }
}

/// `MatchesGuidInDictionary()`: true iff `dict` is a dictionary with a cache
/// GUID that is equal to `cache_guid`.
fn matches_guid_in_dictionary(dict: &Value, cache_guid: &str) -> bool {
    match dict.as_dict() {
        Some(dict) => dict
            .get(CACHE_GUID_KEY)
            .and_then(Value::as_str)
            .is_some_and(|v_cache_guid| v_cache_guid == cache_guid),
        None => false,
    }
}

/// `DeviceInfoPrefs::RegisterProfilePrefs()`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_list_pref(DEVICE_INFO_RECENT_GUIDS_WITH_TIMESTAMPS, 0);
}

/// `syncer::DeviceInfoPrefs`. The preference service and the clock must
/// outlive this object.
pub struct DeviceInfoPrefs<'a> {
    pref_service: &'a PrefService,
    clock: &'a dyn Clock,
}

impl<'a> DeviceInfoPrefs<'a> {
    /// `DeviceInfoPrefs(pref_service, clock)`.
    pub fn new(pref_service: &'a PrefService, clock: &'a dyn Clock) -> Self {
        Self {
            pref_service,
            clock,
        }
    }

    /// `IsRecentLocalCacheGuid(cache_guid)`: whether `cache_guid` is in the
    /// saved preference. This is most reliable for recent devices only, since
    /// expired local GUIDs are garbage-collected.
    pub fn is_recent_local_cache_guid(&self, cache_guid: &str) -> bool {
        let recent_local_cache_guids = self
            .pref_service
            .get_list(DEVICE_INFO_RECENT_GUIDS_WITH_TIMESTAMPS);
        recent_local_cache_guids
            .iter()
            .any(|entry| matches_guid_in_dictionary(entry, cache_guid))
    }

    /// `AddLocalCacheGuid(cache_guid)`: adds `cache_guid` to the list in the
    /// preferences, as the most recent. If it is already there, its expiry date
    /// is reset.
    pub fn add_local_cache_guid(&self, cache_guid: &str) {
        let now = self.clock.now();
        let mut update_cache_guids =
            ScopedListPrefUpdate::new(self.pref_service, DEVICE_INFO_RECENT_GUIDS_WITH_TIMESTAMPS);
        update_cache_guids.get(|update_list| {
            // Remove any existing entries for this `cache_guid`, to be
            // reinserted below, in the first position.
            update_list.retain(|entry| !matches_guid_in_dictionary(entry, cache_guid));

            let mut new_entry = chromium_base::value::Dict::new();
            new_entry.insert(
                CACHE_GUID_KEY.to_owned(),
                Value::String(cache_guid.to_owned()),
            );
            // The C++ `InDays()` returns an `int`.
            new_entry.insert(
                TIMESTAMP_KEY.to_owned(),
                Value::Int(now.since_origin().in_days() as i32),
            );

            update_list.insert(0, Value::Dict(new_entry));

            if update_list.len() > MAX_LOCAL_CACHE_GUIDS_STORED {
                update_list.truncate(MAX_LOCAL_CACHE_GUIDS_STORED);
            }
        });
    }

    /// `GarbageCollectExpiredCacheGuids()`: removes the local cache GUIDs that
    /// are older than the time that `features` gives, and the entries that are
    /// not valid.
    pub fn garbage_collect_expired_cache_guids(&self, features: &FeatureList) {
        let min_creation_time =
            self.clock.now() - get_max_time_delta_local_cache_guids_stored(features);
        let mut update_cache_guids =
            ScopedListPrefUpdate::new(self.pref_service, DEVICE_INFO_RECENT_GUIDS_WITH_TIMESTAMPS);
        update_cache_guids.get(|update_list| {
            update_list.retain(|entry| {
                // Corrupt entries are removed, so that a preference that holds
                // them does not crash. An entry that is not a dictionary, or
                // has no timestamp, is corrupt.
                let Some(dict) = entry.as_dict() else {
                    return false;
                };
                let Some(days_since_epoch) = dict.get(TIMESTAMP_KEY).and_then(Value::as_int) else {
                    return false;
                };
                let creation_time =
                    Time::from_origin(TimeDelta::from_days(i64::from(days_since_epoch)));
                creation_time >= min_creation_time
            });
        });
    }
}
