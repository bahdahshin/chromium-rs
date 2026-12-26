// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_associated_data.{h,cc}`: the
//! Google variation IDs that are associated with a field trial group, each
//! valid in a time window.
//!
//! The C++ map is a process-wide singleton behind a lock. Here it is per thread,
//! in a `thread_local`, so tests on different threads do not share it.
//! The name-based functions take the SHA-1 primitives, which C++ calls inside
//! `HashName` and `MakeActiveGroupId`.

use chromium_base::time::{Time, TimeDelta};
use components_segmentation_platform_s5::variations::active_field_trials::{
    make_active_group_id, ActiveGroupId,
};
use components_variations_s1::hashing::hash_name;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// `VariationID`. A Google variation ID. `EMPTY_ID` means none.
pub type VariationID = i32;

/// `EMPTY_ID`.
pub const EMPTY_ID: VariationID = 0;

/// `TimeWindow`: the time in which an association is valid. Contains `start`
/// and `end`, both included, when `start < end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeWindow {
    start: Time,
    end: Time,
}

impl TimeWindow {
    /// `TimeWindow(base::Time start, base::Time end)`.
    pub fn new(start: Time, end: Time) -> Self {
        TimeWindow { start, end }
    }

    /// `start()`.
    pub fn start(&self) -> Time {
        self.start
    }

    /// `end()`.
    pub fn end(&self) -> Time {
        self.end
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.start < self.end
    }

    /// `Contains(time)`.
    pub fn contains(&self, time: Time) -> bool {
        self.start <= time && time <= self.end && self.start < self.end
    }
}

impl Default for TimeWindow {
    /// The default window is from the minimum to the maximum time.
    fn default() -> Self {
        TimeWindow {
            start: Time::from_origin(TimeDelta::MIN),
            end: Time::MAX,
        }
    }
}

/// `IDCollectionKey`. The collections of variation IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(usize)]
pub enum IdCollectionKey {
    GoogleWebPropertiesAnyContext = 0,
    GoogleWebPropertiesFirstParty = 1,
    GoogleWebPropertiesSignedIn = 2,
    GoogleWebPropertiesTriggerAnyContext = 3,
    GoogleWebPropertiesTriggerFirstParty = 4,
    GoogleApp = 5,
}

/// `ID_COLLECTION_FIRST`.
pub const ID_COLLECTION_FIRST: IdCollectionKey = IdCollectionKey::GoogleWebPropertiesAnyContext;
/// `ID_COLLECTION_LAST`.
pub const ID_COLLECTION_LAST: IdCollectionKey = IdCollectionKey::GoogleApp;
/// `ID_COLLECTION_COUNT`.
pub const ID_COLLECTION_COUNT: usize = 6;

const ALL_KEYS: [IdCollectionKey; ID_COLLECTION_COUNT] = [
    IdCollectionKey::GoogleWebPropertiesAnyContext,
    IdCollectionKey::GoogleWebPropertiesFirstParty,
    IdCollectionKey::GoogleWebPropertiesSignedIn,
    IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
    IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
    IdCollectionKey::GoogleApp,
];

/// `IDCollectionKeySet`: a set of collection keys, as a bit set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IdCollectionKeySet(u8);

impl IdCollectionKeySet {
    /// An empty set.
    pub fn new() -> Self {
        IdCollectionKeySet(0)
    }

    /// `Put(key)`.
    pub fn put(&mut self, key: IdCollectionKey) {
        self.0 |= 1 << (key as usize);
    }

    /// `Has(key)`.
    pub fn has(&self, key: IdCollectionKey) -> bool {
        self.0 & (1 << (key as usize)) != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VariationEntry {
    id: VariationID,
    time_window: TimeWindow,
}

/// The group key of the maps, ordered as `ActiveGroupIdCompare`: the group
/// hash first, then the name hash.
type GroupKey = (u32, u32);

fn group_key(group_id: ActiveGroupId) -> GroupKey {
    (group_id.group, group_id.name)
}

/// `GroupMapAccessor`. One map per collection key, from group to entry.
#[derive(Default)]
struct GroupMapAccessor {
    group_to_id_maps: [BTreeMap<GroupKey, VariationEntry>; ID_COLLECTION_COUNT],
}

thread_local! {
    static GROUP_MAP: RefCell<GroupMapAccessor> = RefCell::new(GroupMapAccessor::default());
}

impl GroupMapAccessor {
    /// `AssociateID`. Returns false when the association is not valid, and then
    /// nothing is stored. C++ also reports this with a crash dump, which is not
    /// ported.
    fn associate_id(
        &mut self,
        key: IdCollectionKey,
        group_identifier: ActiveGroupId,
        id: VariationID,
        time_window: TimeWindow,
    ) -> bool {
        if !self.validate_id(key, group_identifier, id) {
            return false;
        }
        self.group_to_id_maps[key as usize].insert(
            group_key(group_identifier),
            VariationEntry { id, time_window },
        );
        true
    }

    fn get_id(
        &self,
        key: IdCollectionKey,
        group_identifier: ActiveGroupId,
        current_time: Option<Time>,
    ) -> VariationID {
        self.get_id_locked(key, group_identifier, current_time)
    }

    fn has_id_for_trial(&self, key: IdCollectionKey, trial_name_hash: u32) -> bool {
        self.group_to_id_maps[key as usize]
            .keys()
            .any(|&(_, name)| name == trial_name_hash)
    }

    fn has_any_id(&self, group_identifier: ActiveGroupId) -> bool {
        ALL_KEYS
            .iter()
            .any(|&key| self.get_id_locked(key, group_identifier, None) != EMPTY_ID)
    }

    fn clear_all_maps_for_testing(&mut self) {
        for map in &mut self.group_to_id_maps {
            map.clear();
        }
    }

    /// `GetNextTimeWindowEvent`. The first start or end of a window after
    /// `time`, or the maximum time.
    fn get_next_time_window_event(&self, time: Time) -> Time {
        let mut next_event = Time::MAX;
        // This double loop is O(N) where N is the number of field trials having
        // an associated variations ID, which should be in the order of 10s at
        // most.
        for id_map in &self.group_to_id_maps {
            for entry in id_map.values() {
                // Update the next time window event if the start or end time is
                // after `time` but also before `next_event`.
                if entry.time_window.start() > time && entry.time_window.start() < next_event {
                    next_event = entry.time_window.start();
                }
                if entry.time_window.end() > time && entry.time_window.end() < next_event {
                    next_event = entry.time_window.end();
                }
            }
        }
        next_event
    }

    /// `ValidateIDLocked`. A group may only have one key, except that a
    /// `GoogleApp` key may coexist with another, if the IDs are the same.
    fn validate_id(
        &self,
        key: IdCollectionKey,
        group_identifier: ActiveGroupId,
        id: VariationID,
    ) -> bool {
        for other_key in ALL_KEYS {
            if key == other_key {
                continue;
            }
            let other_id = self.get_id_locked(other_key, group_identifier, None);
            if other_id == EMPTY_ID {
                continue;
            }
            // In the case of a GoogleApp key, another entry is allowed provided
            // that the IDs match.
            if key == IdCollectionKey::GoogleApp || other_key == IdCollectionKey::GoogleApp {
                if other_id != id {
                    return false;
                }
                continue;
            }
            // `group_identifier` may not be registered under multiple
            // non-GoogleApp keys.
            return false;
        }
        true
    }

    /// `GetIDLocked`.
    fn get_id_locked(
        &self,
        key: IdCollectionKey,
        group_identifier: ActiveGroupId,
        current_time: Option<Time>,
    ) -> VariationID {
        match self.group_to_id_maps[key as usize].get(&group_key(group_identifier)) {
            None => EMPTY_ID,
            Some(entry) => match current_time {
                Some(time) if !entry.time_window.contains(time) => EMPTY_ID,
                _ => entry.id,
            },
        }
    }
}

/// `AssociateGoogleVariationID`. The C++ overloads take a pass key for the seed
/// processor or the synthetic trial registry. The pass key is a compile-time
/// check only, so it is not here. Returns false for an invalid association.
pub fn associate_google_variation_id(
    key: IdCollectionKey,
    active_group_id: ActiveGroupId,
    variation_id: VariationID,
    time_window: TimeWindow,
) -> bool {
    GROUP_MAP.with(|map| {
        map.borrow_mut()
            .associate_id(key, active_group_id, variation_id, time_window)
    })
}

/// `AssociateGoogleVariationIDForTesting`. The trial and group names are hashed
/// with `primitives`.
pub fn associate_google_variation_id_for_testing(
    primitives: &dyn ObsoletePrimitives,
    key: IdCollectionKey,
    trial_name: &str,
    group_name: &str,
    variation_id: VariationID,
    time_window: TimeWindow,
) -> bool {
    associate_google_variation_id(
        key,
        make_active_group_id(primitives, trial_name, group_name, false),
        variation_id,
        time_window,
    )
}

/// `GetGoogleVariationID` for a trial and group name. The names are hashed with
/// `primitives`.
pub fn get_google_variation_id_for_names(
    primitives: &dyn ObsoletePrimitives,
    key: IdCollectionKey,
    trial_name: &str,
    group_name: &str,
    current_time: Option<Time>,
) -> VariationID {
    get_google_variation_id(
        key,
        make_active_group_id(primitives, trial_name, group_name, false),
        current_time,
    )
}

/// `GetGoogleVariationID` for an active group ID.
pub fn get_google_variation_id(
    key: IdCollectionKey,
    active_group_id: ActiveGroupId,
    current_time: Option<Time>,
) -> VariationID {
    GROUP_MAP.with(|map| map.borrow().get_id(key, active_group_id, current_time))
}

/// `HasGoogleVariationID`. Whether any group of the trial, with the name hash of
/// `trial_name`, has an ID under `key`.
pub fn has_google_variation_id(
    primitives: &dyn ObsoletePrimitives,
    key: IdCollectionKey,
    trial_name: &str,
) -> bool {
    let trial_name_hash = hash_name(primitives, trial_name);
    GROUP_MAP.with(|map| map.borrow().has_id_for_trial(key, trial_name_hash))
}

/// `HasAnyGoogleVariationID`. Whether any key has an ID for the group.
pub fn has_any_google_variation_id(
    primitives: &dyn ObsoletePrimitives,
    trial_name: &str,
    group_name: &str,
) -> bool {
    let group_id = make_active_group_id(primitives, trial_name, group_name, false);
    GROUP_MAP.with(|map| map.borrow().has_any_id(group_id))
}

/// `GetNextTimeWindowEvent`.
pub fn get_next_time_window_event(time: Time) -> Time {
    GROUP_MAP.with(|map| map.borrow().get_next_time_window_event(time))
}

/// The functions of C++ `variations::test`.
pub mod test {
    use super::*;

    /// `ClearAllVariationIDs`.
    pub fn clear_all_variation_ids() {
        GROUP_MAP.with(|map| map.borrow_mut().clear_all_maps_for_testing());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::ReferenceObsoletePrimitives;
    use crate::variations_associated_data::test::clear_all_variation_ids;
    use chromium_base::time::TimeDelta;

    const PRIMITIVES: ReferenceObsoletePrimitives = ReferenceObsoletePrimitives;
    const TEST_VALUE_A: VariationID = 3_300_200;
    const TEST_VALUE_B: VariationID = 3_300_201;
    const APP: IdCollectionKey = IdCollectionKey::GoogleApp;
    const TRIAL: &str = "trial";
    const GROUP: &str = "group";

    /// The fixed time that the C++ tests take from `base::Time::Now()`.
    fn timestamp() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_days(20_000)
    }

    /// A field trial with its groups, chosen with a fixed entropy value. Groups
    /// are appended in order, and each takes its probability from the total.
    /// The default group takes the rest, as in `base::FieldTrial`.
    struct FakeTrial {
        name: String,
        total_probability: i32,
        default_group: String,
        groups: Vec<(String, i32)>,
    }

    impl FakeTrial {
        /// `FieldTrialList::FactoryGetFieldTrial` with `MockEntropyProvider(0.9)`.
        fn new(name: &str, total_probability: i32, default_group: &str) -> Self {
            FakeTrial {
                name: name.to_string(),
                total_probability,
                default_group: default_group.to_string(),
                groups: Vec::new(),
            }
        }

        fn append_group(&mut self, name: &str, probability: i32) {
            self.groups.push((name.to_string(), probability));
        }

        fn trial_name(&self) -> &str {
            &self.name
        }

        /// `group_name()`. The entropy value is 0.9, so the chosen value is
        /// 0.9 times the total.
        fn group_name(&self) -> &str {
            let value = (0.9 * self.total_probability as f64) as i32;
            let mut accumulated = 0;
            for (name, probability) in &self.groups {
                accumulated += probability;
                if value < accumulated {
                    return name;
                }
            }
            &self.default_group
        }
    }

    fn get_id_for_trial(key: IdCollectionKey, trial: &FakeTrial) -> VariationID {
        get_google_variation_id_for_names(
            &PRIMITIVES,
            key,
            trial.trial_name(),
            trial.group_name(),
            None,
        )
    }

    fn all_keys() -> [IdCollectionKey; ID_COLLECTION_COUNT] {
        [
            IdCollectionKey::GoogleWebPropertiesAnyContext,
            IdCollectionKey::GoogleWebPropertiesFirstParty,
            IdCollectionKey::GoogleWebPropertiesSignedIn,
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
            IdCollectionKey::GoogleApp,
        ]
    }

    /// Associates for the trial and group names, with the default window.
    fn associate(key: IdCollectionKey, trial: &str, group: &str, id: VariationID) -> bool {
        associate_google_variation_id_for_testing(
            &PRIMITIVES,
            key,
            trial,
            group,
            id,
            TimeWindow::default(),
        )
    }

    fn associate_window(
        key: IdCollectionKey,
        trial: &str,
        group: &str,
        id: VariationID,
        window: TimeWindow,
    ) -> bool {
        associate_google_variation_id_for_testing(&PRIMITIVES, key, trial, group, id, window)
    }

    fn get(key: IdCollectionKey, group: &str, current_time: Option<Time>) -> VariationID {
        get_google_variation_id_for_names(&PRIMITIVES, key, TRIAL, group, current_time)
    }

    #[test]
    fn disable_immediately() {
        clear_all_variation_ids();
        let trial = FakeTrial::new("trial", 100, "default");
        for key in all_keys() {
            assert_eq!(EMPTY_ID, get_id_for_trial(key, &trial));
        }
    }

    #[test]
    fn associate_google_variation_id_test() {
        clear_all_variation_ids();
        let default_name1 = "default";
        let mut trial_true = FakeTrial::new("d1", 10, default_name1);
        let winner = "TheWinner";
        trial_true.append_group(winner, 10);
        // Set GoogleVariationIDs so that the chosen one can be verified.
        associate(APP, trial_true.trial_name(), default_name1, TEST_VALUE_A);
        associate(APP, trial_true.trial_name(), winner, TEST_VALUE_B);
        assert_eq!(winner, trial_true.group_name());
        assert_eq!(TEST_VALUE_B, get_id_for_trial(APP, &trial_true));

        let default_name2 = "default2";
        let mut trial_false = FakeTrial::new("d2", 10, default_name2);
        let loser = "ALoser";
        trial_false.append_group(loser, 0);
        associate(APP, trial_false.trial_name(), default_name2, TEST_VALUE_A);
        associate(APP, trial_false.trial_name(), loser, TEST_VALUE_B);
        assert_ne!(loser, trial_false.group_name());
        assert_eq!(TEST_VALUE_A, get_id_for_trial(APP, &trial_false));
        clear_all_variation_ids();
    }

    #[test]
    fn no_association() {
        clear_all_variation_ids();
        let default_name = "default";
        let mut no_id_trial = FakeTrial::new("d3", 10, default_name);
        let winner = "TheWinner";
        no_id_trial.append_group(winner, 10);
        // The winner has no valid VariationID associated with it.
        assert_eq!(winner, no_id_trial.group_name());
        for key in all_keys() {
            assert_eq!(EMPTY_ID, get_id_for_trial(key, &no_id_trial));
        }
    }

    #[test]
    fn force_association() {
        clear_all_variation_ids();
        assert_eq!(EMPTY_ID, get(APP, GROUP, None));
        assert!(associate(APP, TRIAL, GROUP, TEST_VALUE_A));
        assert_eq!(TEST_VALUE_A, get(APP, GROUP, None));
        assert!(associate(APP, TRIAL, GROUP, TEST_VALUE_B));
        assert_eq!(TEST_VALUE_B, get(APP, GROUP, None));
        clear_all_variation_ids();
    }

    #[test]
    fn time_window() {
        let start = timestamp();
        let end = start + TimeDelta::from_hours(1);
        let window = TimeWindow::new(start, end);
        assert!(window.is_valid());
        assert_eq!(start, window.start());
        assert_eq!(end, window.end());
        assert!(!window.contains(start - TimeDelta::from_secs(1)));
        assert!(window.contains(start));
        assert!(window.contains(start + TimeDelta::from_secs(1)));
        assert!(window.contains(end - TimeDelta::from_secs(1)));
        assert!(window.contains(end));
        assert!(!window.contains(end + TimeDelta::from_secs(1)));
    }

    #[test]
    fn invalid_time_window_start_equals_end() {
        let start = timestamp();
        let end = start;
        let window = TimeWindow::new(start, end);
        assert!(!window.is_valid());
        assert_eq!(start, window.start());
        assert_eq!(end, window.end());
        assert!(!window.contains(start - TimeDelta::from_secs(1)));
        assert!(!window.contains(start));
        assert!(!window.contains(start + TimeDelta::from_secs(1)));
        assert!(!window.contains(end - TimeDelta::from_secs(1)));
        assert!(!window.contains(end));
        assert!(!window.contains(end + TimeDelta::from_secs(1)));
    }

    #[test]
    fn invalid_time_window_start_greater_than_end() {
        let start = timestamp();
        let end = start - TimeDelta::from_minutes(1);
        let window = TimeWindow::new(start, end);
        assert!(!window.is_valid());
        assert_eq!(start, window.start());
        assert_eq!(end, window.end());
        assert!(!window.contains(start - TimeDelta::from_secs(1)));
        assert!(!window.contains(start));
        assert!(!window.contains(start + TimeDelta::from_secs(1)));
        assert!(!window.contains(end - TimeDelta::from_secs(1)));
        assert!(!window.contains(end));
        assert!(!window.contains(end + TimeDelta::from_secs(1)));
    }

    #[test]
    fn timeboxing() {
        clear_all_variation_ids();
        // Associate a variation id that becomes visible in 7 days, for 7 days.
        let start = timestamp() + TimeDelta::from_days(7);
        let end = timestamp() + TimeDelta::from_days(14);
        assert!(associate_window(
            APP,
            TRIAL,
            GROUP,
            TEST_VALUE_A,
            TimeWindow::new(start, end)
        ));

        // Not visible before the time window starts.
        assert_eq!(
            EMPTY_ID,
            get(APP, GROUP, Some(start - TimeDelta::from_days(3)))
        );
        assert_eq!(
            EMPTY_ID,
            get(APP, GROUP, Some(start - TimeDelta::from_secs(1)))
        );

        // Visible between 7 days and 14 days.
        assert_eq!(TEST_VALUE_A, get(APP, GROUP, Some(start)));
        assert_eq!(
            TEST_VALUE_A,
            get(APP, GROUP, Some(start + TimeDelta::from_secs(1)))
        );
        assert_eq!(
            TEST_VALUE_A,
            get(APP, GROUP, Some(start + TimeDelta::from_days(2)))
        );
        assert_eq!(
            TEST_VALUE_A,
            get(APP, GROUP, Some(end - TimeDelta::from_secs(1)))
        );
        assert_eq!(TEST_VALUE_A, get(APP, GROUP, Some(end)));

        // Not visible after 14 days.
        assert_eq!(
            EMPTY_ID,
            get(APP, GROUP, Some(end + TimeDelta::from_secs(1)))
        );
        assert_eq!(
            EMPTY_ID,
            get(APP, GROUP, Some(end + TimeDelta::from_days(15)))
        );
        clear_all_variation_ids();
    }

    #[test]
    fn get_next_time_window_event_basic() {
        clear_all_variation_ids();
        let start = timestamp() + TimeDelta::from_days(7);
        let end = timestamp() + TimeDelta::from_days(14);
        assert_eq!(Time::MAX, get_next_time_window_event(start));
        assert_eq!(Time::MAX, get_next_time_window_event(end));

        // Associate a variation id that becomes visible in 7 days, for 7 days.
        assert!(associate_window(
            APP,
            TRIAL,
            GROUP,
            TEST_VALUE_A,
            TimeWindow::new(start, end)
        ));

        // The next time window event moves forward with the current time.
        assert_eq!(
            start,
            get_next_time_window_event(start - TimeDelta::from_days(1))
        );
        assert_eq!(
            start,
            get_next_time_window_event(start - TimeDelta::from_secs(1))
        );
        assert_eq!(end, get_next_time_window_event(start));
        assert_eq!(
            end,
            get_next_time_window_event(end - TimeDelta::from_days(1))
        );
        assert_eq!(
            end,
            get_next_time_window_event(end - TimeDelta::from_secs(1))
        );
        assert_eq!(Time::MAX, get_next_time_window_event(end));
        assert_eq!(
            Time::MAX,
            get_next_time_window_event(end + TimeDelta::from_secs(1))
        );
        clear_all_variation_ids();
    }

    #[test]
    fn get_next_time_window_event_disjoint_and_overlapping() {
        clear_all_variation_ids();
        let windows = [
            // Disjoint.
            TimeWindow::new(
                timestamp() + TimeDelta::from_days(3),
                timestamp() + TimeDelta::from_days(6),
            ),
            // Overlapped.
            TimeWindow::new(
                timestamp() + TimeDelta::from_days(7),
                timestamp() + TimeDelta::from_days(14),
            ),
            // Contained.
            TimeWindow::new(
                timestamp() + TimeDelta::from_days(9),
                timestamp() + TimeDelta::from_days(11),
            ),
            // Partial.
            TimeWindow::new(
                timestamp() + TimeDelta::from_days(10),
                timestamp() + TimeDelta::from_days(16),
            ),
        ];

        // Associate a variation id for each time window.
        for (i, window) in windows.iter().enumerate() {
            let trial = format!("{TRIAL}_{i}");
            assert!(associate_window(
                APP,
                &trial,
                GROUP,
                TEST_VALUE_A + i as i32,
                *window
            ));
        }

        // The events in sorted order are the order that the next event returns.
        let mut times: Vec<Time> = Vec::new();
        for window in &windows {
            times.push(window.start());
            times.push(window.end());
        }
        times.sort();

        let mut prev = Time::from_origin(TimeDelta::MIN);
        for time in &times {
            assert_eq!(*time, get_next_time_window_event(prev));
            prev = *time;
        }
        assert_eq!(Time::MAX, get_next_time_window_event(prev));
        clear_all_variation_ids();
    }

    #[test]
    fn has_any_google_variation_id_test() {
        clear_all_variation_ids();
        assert!(!has_any_google_variation_id(&PRIMITIVES, TRIAL, GROUP));
        assert!(associate(
            IdCollectionKey::GoogleWebPropertiesFirstParty,
            TRIAL,
            GROUP,
            TEST_VALUE_A
        ));
        assert!(has_any_google_variation_id(&PRIMITIVES, TRIAL, GROUP));
        assert!(!has_any_google_variation_id(
            &PRIMITIVES,
            TRIAL,
            "other_group"
        ));
        assert!(!has_any_google_variation_id(
            &PRIMITIVES,
            "other_trial",
            GROUP
        ));
        clear_all_variation_ids();
    }
}
