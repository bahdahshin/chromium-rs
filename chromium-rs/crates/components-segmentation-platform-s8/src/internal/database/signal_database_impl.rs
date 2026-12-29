// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/signal_database_impl.h`
//! and `.cc`.
//!
//! The database callbacks of the C++ code are bound to a `WeakPtr` of the
//! database. In Rust the state that the callbacks change is in a shared cell
//! (`Shared`), and the callbacks hold a `Weak` of it. A callback that runs
//! after the database is dropped does nothing, and drops the user's callback
//! without running it, as a `WeakPtr` callback does.

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::segmentation_platform::internal::proto::signal::{
    Sample, SignalData,
};
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_history_s1::proto_database::{
    create_simple_options, InitStatus, InitStatusCallback, InternalLoadKeysAndEntriesCallback,
    KeyFilter, KeyIteratorAction, KeyIteratorController, ProtoDatabase, SimpleOptions,
};
use components_segmentation_platform_s2::internal::database::signal_database::{
    DbEntry, EntriesCallback, SignalDatabase, SuccessCallback,
};
use components_segmentation_platform_s2::internal::database::signal_key::SignalKey;
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_SIGNAL_DB_CACHE;
use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
    signal_kind_to_signal_type, signal_type_to_signal_kind,
};
use components_segmentation_platform_s6::segmentation_platform::internal::stats;
use google_apis_common_s1::time_util::utc_midnight;

/// `SignalDatabaseImpl::SignalProtoDb`: the proto database of the signals.
pub type SignalProtoDb = dyn ProtoDatabase<SignalData, ReadOptions = (), DbOptions = SimpleOptions>;

/// The state that the database callbacks change.
struct Shared {
    /// `database_`.
    database: Box<SignalProtoDb>,
    /// `initialized_`.
    initialized: bool,
    /// The entries that the load of `OnGetAllSamples` gave. They are moved to
    /// `all_signals` by the next call that reads or writes it, which keeps
    /// the order of the C++ `all_signals_`.
    loaded_samples: Vec<DbEntry>,
}

/// `SignalDatabaseImpl`: stores the histogram and user action samples of the
/// signals, bucketed by day, in a proto database.
pub struct SignalDatabaseImpl {
    shared: Rc<RefCell<Shared>>,
    /// `clock_`: the time of the samples.
    clock: Rc<dyn Clock>,
    /// `enable_signal_cache_`: whether the samples are kept in memory.
    enable_signal_cache: bool,
    /// `all_signals_`.
    all_signals: Vec<DbEntry>,
    /// `recently_added_signals_`: the samples written in the last second,
    /// keyed by the binary of the signal key.
    recently_added_signals: BTreeMap<Vec<u8>, (SignalKey, SignalData)>,
    /// `last_compaction_day_end_time_`.
    last_compaction_day_end_time: Time,
    /// `last_compaction_day_start_time_`.
    last_compaction_day_start_time: Time,
}

impl SignalDatabaseImpl {
    /// `SignalDatabaseImpl::SignalDatabaseImpl`. The signal cache is enabled
    /// when `kSegmentationPlatformSignalDbCache` is enabled in `features`.
    pub fn new(database: Box<SignalProtoDb>, clock: Rc<dyn Clock>, features: &FeatureList) -> Self {
        SignalDatabaseImpl {
            shared: Rc::new(RefCell::new(Shared {
                database,
                initialized: false,
                loaded_samples: Vec::new(),
            })),
            clock,
            enable_signal_cache: features.is_enabled(&SEGMENTATION_PLATFORM_SIGNAL_DB_CACHE),
            all_signals: Vec::new(),
            recently_added_signals: BTreeMap::new(),
            last_compaction_day_end_time: Time::default(),
            last_compaction_day_start_time: Time::default(),
        }
    }

    /// Moves the samples that the load gave into `all_signals`.
    fn drain_loaded_samples(&mut self) {
        let mut shared = self.shared.borrow_mut();
        self.all_signals.append(&mut shared.loaded_samples);
    }

    /// `CleanupStaleCachedEntries`: forgets the samples whose range ends before
    /// one second before `current_timestamp`.
    fn cleanup_stale_cached_entries(&mut self, current_timestamp: Time) {
        let prev_second = current_timestamp - TimeDelta::from_secs(1);
        self.recently_added_signals
            .retain(|_, (key, _)| !(key.range_end() < prev_second));
    }
}

/// `FilterKeyBasedOnRange`: whether the key is a key of the signal and the
/// range of the key is inside `[start_time, end_time]`, as the C++ filter.
fn filter_key_based_on_range(
    signal_type: SignalType,
    name_hash: u64,
    end_time: Time,
    start_time: Time,
    signal_key: &[u8],
) -> bool {
    debug_assert!(start_time <= end_time);
    let mut key = SignalKey::default();
    if !SignalKey::from_binary(signal_key, &mut key) {
        return false;
    }
    debug_assert!(key.is_valid());
    if key.kind() != signal_type_to_signal_kind(signal_type) || key.name_hash() != name_hash {
        return false;
    }
    key.range_end() <= end_time && start_time <= key.range_start()
}

/// `GetSamplesIteratorController`: which keys `GetSamples` loads, and whether
/// it goes on.
fn get_samples_iterator_controller(
    start_key: &SignalKey,
    end_time: Time,
    key_bytes: &[u8],
) -> KeyIteratorAction {
    let mut key = SignalKey::default();
    if !SignalKey::from_binary(key_bytes, &mut key) {
        return KeyIteratorAction::SkipAndStop;
    }
    debug_assert!(key.is_valid());
    if start_key.kind() != key.kind() || start_key.name_hash() != key.name_hash() {
        return KeyIteratorAction::SkipAndStop;
    }
    if key.range_start() > end_time {
        return KeyIteratorAction::SkipAndStop;
    }
    if key.range_end() > end_time {
        return KeyIteratorAction::LoadAndStop;
    }
    KeyIteratorAction::LoadAndContinue
}

/// `IterateOverAllSamples`: calls `visit` for each sample of the entries whose
/// time is in `[start_time, end_time]`, in the order of the keys. Nothing is
/// visited when the load failed or gave no entries.
fn iterate_over_all_samples(
    start_time: Time,
    end_time: Time,
    success: bool,
    entries: Option<BTreeMap<Vec<u8>, SignalData>>,
    mut visit: impl FnMut(&SignalKey, Time, &Sample),
) {
    let entries = match entries {
        Some(entries) if success => entries,
        _ => {
            stats::record_signal_database_get_samples_result(false);
            return;
        }
    };
    stats::record_signal_database_get_samples_result(true);
    stats::record_signal_database_get_samples_database_entry_count(entries.len());
    let mut sample_count = 0;
    for (key_bytes, signal_data) in &entries {
        let mut key = SignalKey::default();
        if !SignalKey::from_binary(key_bytes, &mut key) {
            continue;
        }
        debug_assert!(key.is_valid());
        let midnight = utc_midnight(key.range_start());
        for sample in &signal_data.samples {
            let timestamp = midnight + TimeDelta::from_secs(i64::from(sample.time_sec_delta()));
            if timestamp < start_time || timestamp > end_time {
                continue;
            }
            sample_count += 1;
            visit(&key, timestamp, sample);
        }
    }
    stats::record_signal_database_get_samples_sample_count(sample_count);
}

/// `OnDatabaseInitialized`.
fn on_database_initialized(
    shared: &Weak<RefCell<Shared>>,
    enable_signal_cache: bool,
    callback: SuccessCallback,
    status: InitStatus,
) {
    let Some(shared) = shared.upgrade() else {
        return;
    };
    let initialized = status == InitStatus::Ok;
    shared.borrow_mut().initialized = initialized;
    if !initialized {
        callback(false);
        return;
    }
    if !enable_signal_cache {
        callback(true);
        return;
    }
    let weak = Rc::downgrade(&shared);
    let on_loaded: InternalLoadKeysAndEntriesCallback<SignalData> =
        Box::new(move |success, entries| on_get_all_samples(&weak, callback, success, entries));
    shared
        .borrow_mut()
        .database
        .load_keys_and_entries(on_loaded);
}

/// `OnGetAllSamples`: keeps every loaded sample in memory.
fn on_get_all_samples(
    shared: &Weak<RefCell<Shared>>,
    callback: SuccessCallback,
    success: bool,
    entries: Option<BTreeMap<Vec<u8>, SignalData>>,
) {
    let Some(shared) = shared.upgrade() else {
        return;
    };
    let mut loaded = Vec::new();
    iterate_over_all_samples(
        Time::from_origin(TimeDelta::MIN),
        Time::MAX,
        success,
        entries,
        |key, timestamp, sample| {
            loaded.push(DbEntry {
                r#type: signal_kind_to_signal_type(key.kind()),
                name_hash: key.name_hash(),
                time: timestamp,
                value: sample.value(),
            });
        },
    );
    shared.borrow_mut().loaded_samples.append(&mut loaded);
    callback(success);
}

/// `OnGetSamples`: gives the samples of the load to the caller.
fn on_get_samples(
    callback: EntriesCallback,
    start_time: Time,
    end_time: Time,
    success: bool,
    entries: Option<BTreeMap<Vec<u8>, SignalData>>,
) {
    let mut out = Vec::new();
    iterate_over_all_samples(
        start_time,
        end_time,
        success,
        entries,
        |key, timestamp, sample| {
            out.push(DbEntry {
                r#type: signal_kind_to_signal_type(key.kind()),
                name_hash: key.name_hash(),
                time: timestamp,
                value: sample.value(),
            });
        },
    );
    callback(out);
}

/// `OnGetSamplesForDeletion`: deletes the keys that were loaded.
fn on_get_samples_for_deletion(
    shared: &Rc<RefCell<Shared>>,
    callback: SuccessCallback,
    success: bool,
    entries: Option<BTreeMap<Vec<u8>, SignalData>>,
) {
    match entries {
        Some(entries) if success => {
            let keys_to_delete: Vec<Vec<u8>> = entries.into_keys().collect();
            shared
                .borrow_mut()
                .database
                .update_entries(Vec::new(), keys_to_delete, callback);
        }
        _ => callback(success),
    }
}

/// `OnGetSamplesForCompaction`: merges the samples of the loaded keys into the
/// compact key, and deletes the other keys.
fn on_get_samples_for_compaction(
    shared: &Rc<RefCell<Shared>>,
    callback: SuccessCallback,
    compact_key: Vec<u8>,
    success: bool,
    entries: Option<BTreeMap<Vec<u8>, SignalData>>,
) {
    let entries = match entries {
        Some(entries) if success && entries.len() > 1 => entries,
        _ => {
            callback(success);
            return;
        }
    };
    let mut keys_to_delete = Vec::new();
    let mut compact = SignalData::default();
    for (key, signal_data) in entries {
        compact.samples.extend(signal_data.samples);
        if key != compact_key {
            keys_to_delete.push(key);
        }
    }
    shared.borrow_mut().database.update_entries(
        vec![(compact_key, compact)],
        keys_to_delete,
        callback,
    );
}

impl SignalDatabase for SignalDatabaseImpl {
    /// `Initialize`.
    fn initialize(&mut self, callback: SuccessCallback) {
        let weak = Rc::downgrade(&self.shared);
        let enable_signal_cache = self.enable_signal_cache;
        let on_initialized: InitStatusCallback = Box::new(move |status| {
            on_database_initialized(&weak, enable_signal_cache, callback, status)
        });
        self.shared
            .borrow_mut()
            .database
            .init_with_options(&create_simple_options(false), on_initialized);
    }

    /// `WriteSample`.
    fn write_sample(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        value: Option<i32>,
        callback: SuccessCallback,
    ) {
        self.drain_loaded_samples();
        debug_assert!(self.shared.borrow().initialized);
        let timestamp = self.clock.now();
        let key = SignalKey::new(
            signal_type_to_signal_kind(signal_type),
            name_hash,
            timestamp,
            timestamp,
        );
        let key_bytes = key.to_binary();
        let mut signal_data = match self.recently_added_signals.get(&key_bytes) {
            Some((_, signal_data)) => signal_data.clone(),
            None => SignalData::default(),
        };
        let midnight_delta = timestamp - utc_midnight(timestamp);
        let sample = Sample {
            value,
            time_sec_delta: Some(midnight_delta.in_secs() as i32),
            unknown_fields: Vec::new(),
        };
        signal_data.samples.push(sample);
        self.recently_added_signals
            .insert(key_bytes.clone(), (key, signal_data.clone()));
        self.all_signals.push(DbEntry {
            r#type: signal_type,
            name_hash,
            time: timestamp,
            value: value.unwrap_or(0),
        });
        self.shared.borrow_mut().database.update_entries(
            vec![(key_bytes, signal_data)],
            Vec::new(),
            callback,
        );
        self.cleanup_stale_cached_entries(timestamp);
    }

    /// `GetSamples`.
    fn get_samples(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        start_time: Time,
        end_time: Time,
        callback: EntriesCallback,
    ) {
        debug_assert!(self.shared.borrow().initialized);
        debug_assert!(start_time <= end_time);
        let start_key = SignalKey::new(
            signal_type_to_signal_kind(signal_type),
            name_hash,
            start_time,
            Time::default(),
        );
        let prefix = start_key.get_prefix_in_binary();
        let controller: KeyIteratorController =
            Rc::new(move |key: &[u8]| get_samples_iterator_controller(&start_key, end_time, key));
        let weak = Rc::downgrade(&self.shared);
        let on_loaded: InternalLoadKeysAndEntriesCallback<SignalData> =
            Box::new(move |success, entries| {
                if weak.upgrade().is_none() {
                    return;
                }
                on_get_samples(callback, start_time, end_time, success, entries)
            });
        self.shared
            .borrow_mut()
            .database
            .load_keys_and_entries_while(&prefix, &controller, on_loaded);
    }

    /// `GetAllSamples`.
    ///
    /// # Panics
    ///
    /// Panics if the signal cache is not enabled, as the C++ `CHECK` does.
    fn get_all_samples(&mut self) -> Option<&[DbEntry]> {
        debug_assert!(self.shared.borrow().initialized);
        assert!(
            self.enable_signal_cache,
            "get_all_samples needs the signal cache"
        );
        self.drain_loaded_samples();
        Some(self.all_signals.as_slice())
    }

    /// `DeleteSamples`.
    fn delete_samples(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        end_time: Time,
        callback: SuccessCallback,
    ) {
        debug_assert!(self.shared.borrow().initialized);
        let dummy_key = SignalKey::new(
            signal_type_to_signal_kind(signal_type),
            name_hash,
            Time::default(),
            Time::default(),
        );
        let key_prefix = dummy_key.get_prefix_in_binary();
        let filter: KeyFilter = Rc::new(move |key: &[u8]| {
            filter_key_based_on_range(signal_type, name_hash, end_time, Time::default(), key)
        });
        let weak = Rc::downgrade(&self.shared);
        let on_loaded: InternalLoadKeysAndEntriesCallback<SignalData> =
            Box::new(move |success, entries| {
                let Some(shared) = weak.upgrade() else {
                    return;
                };
                on_get_samples_for_deletion(&shared, callback, success, entries)
            });
        self.shared
            .borrow_mut()
            .database
            .load_keys_and_entries_with_filter_and_options(&filter, &(), &key_prefix, on_loaded);
    }

    /// `CompactSamplesForDay`.
    fn compact_samples_for_day(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        day_end_time: Time,
        callback: SuccessCallback,
    ) {
        debug_assert!(self.shared.borrow().initialized);
        if self.last_compaction_day_end_time.is_null()
            || day_end_time != self.last_compaction_day_end_time
        {
            self.last_compaction_day_end_time = day_end_time;
            self.last_compaction_day_start_time = utc_midnight(day_end_time);
        }
        let day_start_time = self.last_compaction_day_start_time;
        let compact_key = SignalKey::new(
            signal_type_to_signal_kind(signal_type),
            name_hash,
            day_end_time,
            day_start_time,
        );
        let key_prefix = compact_key.get_prefix_in_binary();
        let compact_key_bytes = compact_key.to_binary();
        let filter: KeyFilter = Rc::new(move |key: &[u8]| {
            filter_key_based_on_range(signal_type, name_hash, day_end_time, day_start_time, key)
        });
        let weak = Rc::downgrade(&self.shared);
        let on_loaded: InternalLoadKeysAndEntriesCallback<SignalData> =
            Box::new(move |success, entries| {
                let Some(shared) = weak.upgrade() else {
                    return;
                };
                on_get_samples_for_compaction(
                    &shared,
                    callback,
                    compact_key_bytes,
                    success,
                    entries,
                )
            });
        self.shared
            .borrow_mut()
            .database
            .load_keys_and_entries_with_filter_and_options(&filter, &(), &key_prefix, on_loaded);
    }
}
