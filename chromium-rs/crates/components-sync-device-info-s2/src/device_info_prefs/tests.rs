// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `device_info_prefs`, the port of `device_info_prefs_unittest.cc`.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{TestClock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedListPrefUpdate;
use components_sync_s1::base::features::SYNC_CROSS_DEVICE_14_DAY_EXPIRY;

use super::test_support::make_service;
use super::{register_profile_prefs, DeviceInfoPrefs, DEVICE_INFO_RECENT_GUIDS_WITH_TIMESTAMPS};

/// `DeviceInfoPrefsTest`: the preferences, and a clock that starts at the null
/// time, as `base::SimpleTestClock` does.
struct Fixture {
    pref_service: Rc<PrefService>,
    clock: TestClock,
}

impl Fixture {
    fn new() -> Self {
        let (pref_service, _store) = make_service(|registry: &PrefRegistry| {
            // `RegisterProfilePrefs(pref_service_.registry())`.
            registry.register_preference(
                DEVICE_INFO_RECENT_GUIDS_WITH_TIMESTAMPS,
                Value::List(Vec::new()),
                0,
                RegisteredPrefType::Other,
            );
        });
        let clock = TestClock::default();
        clock.set_now(Time::from_origin(TimeDelta::default()));
        Self {
            pref_service,
            clock,
        }
    }

    fn prefs(&self) -> DeviceInfoPrefs<'_> {
        DeviceInfoPrefs::new(&self.pref_service, &self.clock)
    }

    fn recent_list_len(&self) -> usize {
        self.pref_service
            .get_list(DEVICE_INFO_RECENT_GUIDS_WITH_TIMESTAMPS)
            .len()
    }
}

/// A feature list where `kSyncCrossDevice14DayExpiry` is set to `enabled`.
fn features_with_14_day_expiry(enabled: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&SYNC_CROSS_DEVICE_14_DAY_EXPIRY, enabled);
    features
}

#[test]
fn register_profile_prefs_registers_the_list_pref() {
    let registry = PrefRegistrySimple::new();
    register_profile_prefs(&registry);
    assert_eq!(
        registry
            .registry()
            .get_registered_pref_type(DEVICE_INFO_RECENT_GUIDS_WITH_TIMESTAMPS),
        Some(RegisteredPrefType::Other)
    );
}

// Verifies that local cache GUIDs expire after 10 days when
// `kSyncCrossDevice14DayExpiry` is disabled.
#[test]
fn should_garbage_collect_expired_cache_guids() {
    let fixture = Fixture::new();
    let features = features_with_14_day_expiry(false);
    let max_days_local_cache_guids_stored = TimeDelta::from_days(10);

    let prefs = fixture.prefs();
    prefs.add_local_cache_guid("guid1");
    fixture
        .clock
        .advance(max_days_local_cache_guids_stored - TimeDelta::from_minutes(1));
    prefs.add_local_cache_guid("guid2");

    // First garbage collection immediately before taking effect, hence a no-op.
    prefs.garbage_collect_expired_cache_guids(&features);
    assert!(prefs.is_recent_local_cache_guid("guid1"));
    assert!(prefs.is_recent_local_cache_guid("guid2"));

    // Advancing one day causes the first GUID to be garbage-collected.
    fixture.clock.advance(TimeDelta::from_days(1));
    prefs.garbage_collect_expired_cache_guids(&features);
    assert!(!prefs.is_recent_local_cache_guid("guid1"));
    assert!(prefs.is_recent_local_cache_guid("guid2"));
}

// Verifies that local cache GUIDs are retained through the exact 14-day
// boundary and evicted once past 14 days when `kSyncCrossDevice14DayExpiry` is
// enabled.
#[test]
fn should_garbage_collect_expired_cache_guids_with_unified_expiry() {
    let fixture = Fixture::new();
    let features = features_with_14_day_expiry(true);

    let prefs = fixture.prefs();
    prefs.add_local_cache_guid("guid1");
    fixture.clock.advance(TimeDelta::from_days(11));
    prefs.add_local_cache_guid("guid2");

    // At 11 days, "guid1" exceeds the 10-day default but is still retained under
    // the 14-day threshold.
    prefs.garbage_collect_expired_cache_guids(&features);
    assert!(prefs.is_recent_local_cache_guid("guid1"));
    assert!(prefs.is_recent_local_cache_guid("guid2"));

    // At the exact 14-day boundary, "guid1" is still retained (`<` comparison).
    fixture.clock.advance(TimeDelta::from_days(3));
    prefs.garbage_collect_expired_cache_guids(&features);
    assert!(prefs.is_recent_local_cache_guid("guid1"));
    assert!(prefs.is_recent_local_cache_guid("guid2"));

    // Advancing 1 second past 14 days causes "guid1" to expire while "guid2"
    // (3 days + 1 second old) remains.
    fixture.clock.advance(TimeDelta::from_secs(1));
    prefs.garbage_collect_expired_cache_guids(&features);
    assert!(!prefs.is_recent_local_cache_guid("guid1"));
    assert!(prefs.is_recent_local_cache_guid("guid2"));
}

// Regression test for crbug.com/1029673.
#[test]
fn should_clean_up_corrupt_entries_upon_garbage_collection() {
    let fixture = Fixture::new();
    let features = FeatureList::default();
    let prefs = fixture.prefs();

    // Add one valid entry for sanity-checking (should not be deleted).
    prefs.add_local_cache_guid("guid1");

    // Manipulate the preference directly to add a corrupt entry to the list,
    // which is a string instead of a dictionary.
    let mut cache_guids_update = ScopedListPrefUpdate::new(
        &fixture.pref_service,
        DEVICE_INFO_RECENT_GUIDS_WITH_TIMESTAMPS,
    );
    cache_guids_update.get(|update_list| {
        update_list.push(Value::String("corrupt_string_entry".to_owned()));

        // Add another corrupt entry: in this case the entry is a dictionary,
        // but it contains no timestamp.
        update_list.push(Value::Dict(Dict::new()));
    });
    drop(cache_guids_update);

    // The end result is the list contains three entries among which one is
    // valid.
    assert_eq!(3, fixture.recent_list_len());
    assert!(prefs.is_recent_local_cache_guid("guid1"));

    // Garbage collection should clean up the corrupt entries.
    prefs.garbage_collect_expired_cache_guids(&features);
    assert!(prefs.is_recent_local_cache_guid("guid1"));

    // |guid1| should be the only entry in the list.
    assert_eq!(1, fixture.recent_list_len());
}

#[test]
fn should_truncate_after_maximum_number_of_guids() {
    let fixture = Fixture::new();
    let max_local_cache_guids_stored = 30;
    let prefs = fixture.prefs();

    prefs.add_local_cache_guid("orig_guid");

    // Fill up exactly the maximum number, without triggering a truncation.
    for i in 0..max_local_cache_guids_stored - 1 {
        prefs.add_local_cache_guid(&format!("guid{i}"));
    }

    assert!(prefs.is_recent_local_cache_guid("orig_guid"));

    // Adding one more should truncate exactly one.
    prefs.add_local_cache_guid("newest_guid");
    assert!(!prefs.is_recent_local_cache_guid("orig_guid"));
    assert!(prefs.is_recent_local_cache_guid("newest_guid"));
    assert!(prefs.is_recent_local_cache_guid("guid1"));
}
