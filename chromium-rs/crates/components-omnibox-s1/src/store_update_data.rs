// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/store_update_data.h` and
//! `.cc`.
//!
//! The entries of an update are written by the optimization guide store. That
//! class is not in this crate. The key prefixes and the store entry types it
//! uses are in [`crate::optimization_guide_store`].
//!
//! Differences from the C++:
//! - The constructor took two optional times and checked with `DCHECK` that
//!   exactly one was set. Here the kind of update is an enum, so only one can be
//!   given.
//! - `base::Time::Now()` is the [`Clock`] that the caller passes to
//!   [`StoreUpdateData::move_hint_into_update_data`].
//! - The sequence checker is not ported. The update data is used on one thread.
//! - `TakeUpdateEntries()` returns `None` the second time, as the C++ returns a
//!   null `unique_ptr`.

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::optimization_guide::proto::hint_cache::{
    StoreEntry, StoreEntryType as ProtoStoreEntryType,
};
use chromium_proto::components::optimization_guide::proto::hints::Hint;
use components_history_s1::proto_database::KeyEntryVector;
use components_update_client_s1::version::Version;

use crate::optimization_guide_store::{
    get_component_hint_entry_key_prefix, get_fetched_hint_entry_key_prefix,
    get_metadata_type_entry_key, MetadataType, StoreEntryType,
};

/// `leveldb_proto::ProtoDatabase<proto::StoreEntry>::KeyEntryVector` for the
/// store entries.
pub type EntryVector = KeyEntryVector<StoreEntry>;

/// `StoreUpdateData::kMaxStoreDuration`: the amount of time a fetched hint will
/// be considered fresh enough to be used and remain in the store.
pub const MAX_STORE_DURATION: TimeDelta = TimeDelta::from_days(1);

/// Which kind of update the data is for.
enum UpdateKind {
    /// A component hint update, for this component version.
    Component(Version),
    /// A fetched hint update, with this fetch time.
    Fetched(Time),
}

/// `InSeconds()` of a `TimeDelta`. An infinite delta gives the limit of the
/// integer type, as in C++.
fn in_seconds(delta: TimeDelta) -> i64 {
    if delta.is_infinite() {
        delta.in_micros()
    } else {
        delta.in_micros() / 1_000_000
    }
}

/// `StoreUpdateData`: holds hint data for updating the optimization guide store.
#[derive(Debug)]
pub struct StoreUpdateData {
    /// The component version of the update data for a component update.
    component_version: Option<Version>,
    /// The time when the entries in this update need to be updated.
    update_time: Option<Time>,
    /// The time when entries in this update expire.
    expiry_time: Option<Time>,
    /// The prefix to add to the key of every store entry. It is set during
    /// construction for the appropriate type of update.
    entry_key_prefix: String,
    /// The entries to save. `None` after they were taken.
    entries_to_save: Option<EntryVector>,
}

impl StoreUpdateData {
    /// `CreateComponentStoreUpdateData(const base::Version&)`: the update data
    /// for a component hint update.
    pub fn create_component_store_update_data(component_version: &Version) -> Box<Self> {
        Box::new(Self::new(UpdateKind::Component(component_version.clone())))
    }

    /// `CreateFetchedStoreUpdateData(base::Time)`: the update data for a fetched
    /// hint update.
    pub fn create_fetched_store_update_data(fetch_update_time: Time) -> Box<Self> {
        Box::new(Self::new(UpdateKind::Fetched(fetch_update_time)))
    }

    /// The constructor. It adds the metadata entry of the update.
    fn new(kind: UpdateKind) -> Self {
        let mut entries_to_save = EntryVector::new();
        match kind {
            UpdateKind::Component(component_version) => {
                let entry_key_prefix = get_component_hint_entry_key_prefix(&component_version);
                // Add a component metadata entry for the component's version.
                let metadata_component_entry = StoreEntry {
                    entry_type: Some(ProtoStoreEntryType(StoreEntryType::Metadata as i32)),
                    version: Some(component_version.get_string()),
                    ..StoreEntry::default()
                };
                entries_to_save.push((
                    get_metadata_type_entry_key(MetadataType::Component).into_bytes(),
                    metadata_component_entry,
                ));
                Self {
                    component_version: Some(component_version),
                    update_time: None,
                    expiry_time: None,
                    entry_key_prefix,
                    entries_to_save: Some(entries_to_save),
                }
            }
            UpdateKind::Fetched(update_time) => {
                let entry_key_prefix = get_fetched_hint_entry_key_prefix();
                let metadata_fetched_entry = StoreEntry {
                    entry_type: Some(ProtoStoreEntryType(StoreEntryType::Metadata as i32)),
                    update_time_secs: Some(in_seconds(update_time.since_origin())),
                    ..StoreEntry::default()
                };
                entries_to_save.push((
                    get_metadata_type_entry_key(MetadataType::Fetched).into_bytes(),
                    metadata_fetched_entry,
                ));
                Self {
                    component_version: None,
                    update_time: Some(update_time),
                    expiry_time: None,
                    entry_key_prefix,
                    entries_to_save: Some(entries_to_save),
                }
            }
        }
    }

    /// `component_version()`: the component version of a component hint update.
    pub fn component_version(&self) -> Option<&Version> {
        self.component_version.as_ref()
    }

    /// `update_time()`: the next update time for the entries in the store update.
    pub fn update_time(&self) -> Option<Time> {
        self.update_time
    }

    /// `expiry_time()`: the expiry time for the hints in a fetched hint update.
    pub fn expiry_time(&self) -> Option<Time> {
        self.expiry_time
    }

    /// `MoveHintIntoUpdateData(proto::Hint&&)`. The hint is stored under its key,
    /// with the time it expires: the hint's own cache duration, or
    /// [`MAX_STORE_DURATION`] when the hint has none. `clock` gives the current
    /// time.
    pub fn move_hint_into_update_data(&mut self, hint: Hint, clock: &dyn Clock) {
        debug_assert!(!self.entry_key_prefix.is_empty());
        // The hint is moved into the store entry, so that it is not copied.
        let hint_entry_key = format!("{}{}", self.entry_key_prefix, hint.key());
        let mut entry_proto = StoreEntry::default();
        if self.component_version().is_some() {
            entry_proto.entry_type =
                Some(ProtoStoreEntryType(StoreEntryType::ComponentHint as i32));
        } else if self.update_time().is_some() {
            let expiry_duration = if hint.has_max_cache_duration() {
                TimeDelta::from_secs(hint.max_cache_duration().seconds())
            } else {
                MAX_STORE_DURATION
            };
            entry_proto.expiry_time_secs =
                Some(in_seconds((clock.now() + expiry_duration).since_origin()));
            entry_proto.entry_type = Some(ProtoStoreEntryType(StoreEntryType::FetchedHint as i32));
        }
        entry_proto.hint = Some(hint);
        if let Some(entries) = self.entries_to_save.as_mut() {
            entries.push((hint_entry_key.into_bytes(), entry_proto));
        }
    }

    /// `TakeUpdateEntries()`: gives up the store entry updates. The second call
    /// gives `None`.
    pub fn take_update_entries(&mut self) -> Option<EntryVector> {
        debug_assert!(self.entries_to_save.is_some());
        self.entries_to_save.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use chromium_proto::components::optimization_guide::proto::hints::{
        KeyRepresentation, PageHint,
    };

    fn host_hint(key: &str, page_pattern: &str) -> Hint {
        Hint {
            key: Some(key.to_owned()),
            key_representation: Some(KeyRepresentation::HOST),
            page_hints: vec![PageHint {
                page_pattern: Some(page_pattern.to_owned()),
                ..PageHint::default()
            }],
            ..Hint::default()
        }
    }

    #[test]
    fn build_component_store_update_data() {
        // Verify creating a Component Hint update package.
        let clock = TestClock::default();
        let v1 = Version::parse("1.2.3.4");
        let hint1 = host_hint("foo.org", "slowpage");
        let hint2 = host_hint("bar.com", "slowpagealso");

        let mut component_update = StoreUpdateData::create_component_store_update_data(&v1);
        component_update.move_hint_into_update_data(hint1, &clock);
        component_update.move_hint_into_update_data(hint2, &clock);

        assert!(component_update.component_version().is_some());
        assert!(component_update.update_time().is_none());
        assert_eq!(Some(&v1), component_update.component_version());

        // Verify there are 3 store entries: 1 for the metadata entry plus the 2
        // added hint entries.
        assert_eq!(
            Some(3),
            component_update
                .take_update_entries()
                .map(|entries| entries.len())
        );
    }

    #[test]
    fn build_fetch_update_data_uses_default_cache_duration() {
        // Verify creating a Fetched Hint update package.
        let clock = TestClock::default();
        let update_time = clock.now();
        let hint1 = host_hint("foo.org", "slowpage");

        let mut fetch_update = StoreUpdateData::create_fetched_store_update_data(update_time);
        fetch_update.move_hint_into_update_data(hint1, &clock);

        assert!(fetch_update.component_version().is_none());
        assert_eq!(Some(update_time), fetch_update.update_time());

        // Verify there are 2 store entries: 1 for the metadata entry plus the 1
        // added hint entry.
        let update_entries = fetch_update.take_update_entries().unwrap_or_default();
        assert_eq!(2, update_entries.len());

        // Verify expiry time taken from the default expiry time of the store
        // update data, as the hint has no cache duration.
        let mut found = false;
        for (_, store_entry) in &update_entries {
            if store_entry.entry_type() == ProtoStoreEntryType(StoreEntryType::FetchedHint as i32) {
                let expected_expiry_time = clock.now() + MAX_STORE_DURATION;
                assert_eq!(
                    in_seconds(expected_expiry_time.since_origin()),
                    store_entry.expiry_time_secs()
                );
                found = true;
                break;
            }
        }
        assert!(found, "the fetched hint entry was not found");
    }

    #[test]
    fn build_fetch_update_data_uses_cache_duration_from_hint_if_available() {
        // Verify creating a Fetched Hint update package.
        let clock = TestClock::default();
        let max_cache_duration_secs = 60;
        let update_time = clock.now();
        let mut hint1 = host_hint("foo.org", "slowpage");
        hint1.max_cache_duration = Some(
            chromium_proto::components::optimization_guide::proto::common_types::Duration {
                seconds: Some(max_cache_duration_secs),
                ..Default::default()
            },
        );

        let mut fetch_update = StoreUpdateData::create_fetched_store_update_data(update_time);
        fetch_update.move_hint_into_update_data(hint1, &clock);

        assert!(fetch_update.component_version().is_none());
        assert_eq!(Some(update_time), fetch_update.update_time());

        // Verify there are 2 store entries: 1 for the metadata entry plus the 1
        // added hint entry.
        let update_entries = fetch_update.take_update_entries().unwrap_or_default();
        assert_eq!(2, update_entries.len());

        // Verify expiry time taken from the hint rather than the default expiry
        // time of the store update data.
        let mut found = false;
        for (_, store_entry) in &update_entries {
            if store_entry.entry_type() == ProtoStoreEntryType(StoreEntryType::FetchedHint as i32) {
                let expected_expiry_time =
                    clock.now() + TimeDelta::from_secs(max_cache_duration_secs);
                assert_eq!(
                    in_seconds(expected_expiry_time.since_origin()),
                    store_entry.expiry_time_secs()
                );
                found = true;
                break;
            }
        }
        assert!(found, "the fetched hint entry was not found");
    }

    #[test]
    fn take_update_entries_gives_only_the_metadata_entry_without_hints() {
        let clock = TestClock::default();
        let mut update = StoreUpdateData::create_fetched_store_update_data(clock.now());
        let entries = update.take_update_entries().unwrap_or_default();
        assert_eq!(1, entries.len());
        let (key, entry) = &entries[0];
        assert_eq!(b"1_3".as_slice(), key.as_slice());
        assert_eq!(
            ProtoStoreEntryType(StoreEntryType::Metadata as i32),
            entry.entry_type()
        );
    }
}
