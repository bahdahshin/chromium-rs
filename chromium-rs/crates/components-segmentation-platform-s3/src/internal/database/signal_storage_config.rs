// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/signal_storage_config.{h,cc}`.
//!
//! The database callbacks hold weak references to the state, as the C++ weak
//! pointers do: a callback that arrives after the config is dropped does
//! nothing.
//!
//! `base::HashMetricName` is passed in as a [`MetricNameHasher`] argument where
//! the C++ validates UMA features.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::segmentation_platform::internal::proto::signal_storage_config::{
    SignalStorageConfig as SignalStorageConfigProto, SignalStorageConfigs,
};
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    SegmentationModelMetadata, SignalFilterConfig, UMAFeature,
};
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_history_s1::proto_database::{
    create_simple_options, InitStatus, ProtoDatabase, SimpleOptions,
};
use components_segmentation_platform_s1::internal::database::ukm_types::CleanupItem;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;

use crate::internal::metadata::metadata_utils::{
    get_time_unit, validate_metadata_sql_feature, validate_metadata_uma_feature,
    visit_all_uma_features, ValidationResult,
};

/// The key of the one and only entry in the database.
const DATABASE_KEY: &[u8] = b"config";

/// The database of the signal storage config, as used by this file.
/// `SignalStorageConfigProtoDb` is `leveldb_proto::ProtoDatabase<SignalStorageConfigs>`.
pub trait SignalStorageConfigProtoDb:
    ProtoDatabase<SignalStorageConfigs, DbOptions = SimpleOptions> + 'static
{
}

impl<T> SignalStorageConfigProtoDb for T where
    T: ProtoDatabase<SignalStorageConfigs, DbOptions = SimpleOptions> + 'static
{
}

/// Callback with the result of an operation: `base::OnceCallback<void(bool)>`.
pub type SuccessCallback = Box<dyn FnOnce(bool)>;

/// The state that the database callbacks update.
struct State<D> {
    /// Cached copy of the DB. Loaded at startup and used subsequently for faster
    /// read and write. Written back to DB whenever it is updated.
    config: SignalStorageConfigs,
    database: D,
    clock: Box<dyn Clock>,
}

/// `SignalStorageConfig` is used to determine whether the signals for a model
/// have been captured long enough to be used for model evaluation. It is also
/// used for cleaning up the old entries for a signal in the signal database.
pub struct SignalStorageConfig<D> {
    state: Rc<RefCell<State<D>>>,
}

impl<D: SignalStorageConfigProtoDb> SignalStorageConfig<D> {
    /// `SignalStorageConfig::SignalStorageConfig`.
    pub fn new(database: D, clock: Box<dyn Clock>) -> Self {
        SignalStorageConfig {
            state: Rc::new(RefCell::new(State {
                config: SignalStorageConfigs::default(),
                database,
                clock,
            })),
        }
    }

    /// `InitAndLoad`. Initializes the DB and loads it to memory. Only called at
    /// startup, and after that all client operations are synchronous.
    pub fn init_and_load(&mut self, callback: SuccessCallback) {
        let weak = Rc::downgrade(&self.state);
        let mut state = self.state.borrow_mut();
        state.database.init_with_options(
            &create_simple_options(false),
            Box::new(move |status| {
                if let Some(state) = weak.upgrade() {
                    on_database_initialized(&state, callback, status);
                }
            }),
        );
    }

    /// `MeetsSignalCollectionRequirement`. Called to determine whether or not
    /// all the required signals in the given model have been collected long
    /// enough to be eligible for using in model evaluation.
    pub fn meets_signal_collection_requirement(
        &self,
        model_metadata: &SegmentationModelMetadata,
        include_output: bool,
        hasher: &dyn MetricNameHasher,
    ) -> bool {
        let state = self.state.borrow();
        let min_signal_collection_length =
            get_time_unit(model_metadata).mul(model_metadata.min_signal_collection_length());

        // Loop through all the signals specified in the model, and check if they
        // have been collected long enough.
        let mut meets_requirement = true;
        visit_all_uma_features(model_metadata, include_output, &mut |feature| {
            // Skip the signals that has bucket_count set to 0. These ones are
            // only for collection purposes and hence don't get used in model
            // evaluation.
            if feature.bucket_count() == 0 {
                return;
            }

            if validate_metadata_uma_feature(feature, hasher) != ValidationResult::ValidationSuccess
            {
                return;
            }

            if !state.meets_signal_collection_requirement_for_signal(
                min_signal_collection_length,
                feature.name_hash(),
                CleanupItem::NON_UKM_EVENT_HASH,
                feature.r#type(),
            ) {
                meets_requirement = false;
            }
        });
        if !meets_requirement {
            return false;
        }

        // Loop through sql features.
        for feature in &model_metadata.input_features {
            if !feature.has_sql_feature() {
                continue;
            }

            if validate_metadata_sql_feature(feature.sql_feature())
                != ValidationResult::ValidationSuccess
            {
                continue;
            }

            let sql_config: &SignalFilterConfig = feature.sql_feature().signal_filter();

            for event in &sql_config.ukm_events {
                for metric_hash in &event.metric_hash_filter {
                    if !state.meets_signal_collection_requirement_for_signal(
                        min_signal_collection_length,
                        *metric_hash,
                        event.event_hash(),
                        SignalType::UKM_EVENT,
                    ) {
                        return false;
                    }
                }
            }
        }

        true
    }

    /// `OnSignalCollectionStarted`. Called whenever we find a model. Noop for
    /// existing models. Loops through all the signals and updates their storage
    /// requirements. Also sets their collection start time if not set already.
    pub fn on_signal_collection_started(
        &mut self,
        model_metadata: &SegmentationModelMetadata,
        hasher: &dyn MetricNameHasher,
    ) {
        let mut state = self.state.borrow_mut();
        // `int signal_storage_length`: the C++ int64 product is narrowed to int.
        #[allow(clippy::cast_possible_truncation)]
        // The product wraps on overflow, where the C++ overflow is undefined.
        let signal_storage_length = model_metadata
            .signal_storage_length()
            .wrapping_mul(get_time_unit(model_metadata).in_secs())
            as i32;

        // Run through the model and calculate for each signal.
        let mut is_dirty = false;
        visit_all_uma_features(model_metadata, true, &mut |feature| {
            state.update_config_for_uma_signal(
                signal_storage_length,
                &mut is_dirty,
                feature,
                hasher,
            );
        });

        // Add signals for sql features.
        for feature in &model_metadata.input_features {
            if !feature.has_sql_feature() {
                continue;
            }

            if validate_metadata_sql_feature(feature.sql_feature())
                != ValidationResult::ValidationSuccess
            {
                continue;
            }

            let sql_config = feature.sql_feature().signal_filter();

            for event in &sql_config.ukm_events {
                for metric_hash in &event.metric_hash_filter {
                    if state.update_config_for_signal(
                        signal_storage_length,
                        *metric_hash,
                        event.event_hash(),
                        SignalType::UKM_EVENT,
                    ) {
                        is_dirty = true;
                    }
                }
            }
        }

        if is_dirty {
            state.write_to_db();
        }
    }

    /// `GetSignalsForCleanup`. Gets a list of signals that can be cleaned up
    /// along with the respective timestamp before which the signal can be
    /// cleaned up. `known_signals` is empty when the UMA signals that are not
    /// used by any model must not be included.
    pub fn get_signals_for_cleanup(
        &self,
        known_signals: &BTreeSet<(u64, SignalType)>,
        result: &mut Vec<CleanupItem>,
    ) {
        let state = self.state.borrow();
        // Ukm signals are included only when its over required length.
        for signal_config in &state.config.signals {
            let collection_start_time = Time::from_origin(TimeDelta::from_secs(
                signal_config.collection_start_time_s(),
            ));
            let required_storage_length = TimeDelta::from_secs(signal_config.storage_length_s());
            let earliest_needed_timestamp = state.clock.now() - required_storage_length;

            if earliest_needed_timestamp < collection_start_time {
                continue;
            }

            result.push(CleanupItem::new(
                signal_config.name_hash(),
                signal_config.event_hash(),
                signal_config.signal_type(),
                earliest_needed_timestamp,
            ));
        }

        // Now collect the signals that aren't used by any of the models.
        if known_signals.is_empty() {
            return;
        }

        for signal_config in &state.config.signals {
            // UKM database cleans up signals after `kUkmEntriesTTL` time. Hence don't
            // include signals when not needed. For UMA signals, skip adding signals
            // that are used by any models.
            // The C++ comment says that UKM signals are to be handled here later.
            // That is kept as it is.
            if known_signals.contains(&(signal_config.name_hash(), signal_config.signal_type()))
                || signal_config.signal_type() == SignalType::UKM_EVENT
            {
                continue;
            }

            result.push(CleanupItem::new(
                signal_config.name_hash(),
                signal_config.event_hash(),
                signal_config.signal_type(),
                state.clock.now(),
            ));
        }
    }

    /// `UpdateSignalsForCleanup`. Called to notify that the SignalDatabase entries
    /// have been cleaned up. Now it should update the collection start timestamp
    /// in the SignalStorageConfig.
    pub fn update_signals_for_cleanup(&mut self, signals: &[CleanupItem]) {
        let mut state = self.state.borrow_mut();
        let mut is_dirty = false;
        for signal_for_cleanup in signals {
            let Some(signal_config) = find_signal(
                &mut state.config,
                signal_for_cleanup.name_hash,
                signal_for_cleanup.event_hash,
                signal_for_cleanup.signal_type,
            ) else {
                continue;
            };

            signal_config.collection_start_time_s =
                Some(signal_for_cleanup.timestamp.since_origin().in_secs());
            is_dirty = true;
        }

        if is_dirty {
            state.write_to_db();
        }
    }

    /// `GetEarliestCollectionStartTime`. Returns the earliest collection start
    /// time across all non-UKM signals tracked in the config, or `None` if no
    /// signal has a recorded start time.
    pub fn get_earliest_collection_start_time(&self) -> Option<Time> {
        let state = self.state.borrow();
        let mut earliest_time: Option<Time> = None;
        for signal_config in &state.config.signals {
            if signal_config.signal_type() == SignalType::UKM_EVENT
                || signal_config.collection_start_time_s() <= 0
            {
                continue;
            }
            let collection_start_time = Time::from_origin(TimeDelta::from_secs(
                signal_config.collection_start_time_s(),
            ));
            if earliest_time.is_none_or(|earliest| collection_start_time < earliest) {
                earliest_time = Some(collection_start_time);
            }
        }
        earliest_time
    }
}

/// `OnDatabaseInitialized`.
fn on_database_initialized<D: SignalStorageConfigProtoDb>(
    state: &Rc<RefCell<State<D>>>,
    callback: SuccessCallback,
    status: InitStatus,
) {
    if status != InitStatus::Ok {
        callback(false);
        return;
    }

    let weak: Weak<RefCell<State<D>>> = Rc::downgrade(state);
    state
        .borrow_mut()
        .database
        .load_entries(Box::new(move |success, entries| {
            if let Some(state) = weak.upgrade() {
                on_data_loaded(&state, callback, success, entries);
            }
        }));
}

/// `OnDataLoaded`.
fn on_data_loaded<D: SignalStorageConfigProtoDb>(
    state: &Rc<RefCell<State<D>>>,
    callback: SuccessCallback,
    success: bool,
    entries: Option<Vec<SignalStorageConfigs>>,
) {
    let Some(entries) = entries.filter(|_| success) else {
        callback(false);
        return;
    };

    // We should only have one entry in the DB, or zero if it is the first time.
    if entries.is_empty() {
        callback(true);
        return;
    }

    debug_assert_eq!(entries.len(), 1);
    if let Some(first) = entries.into_iter().next() {
        state.borrow_mut().config = first;
    }
    callback(true);
}

/// `FindSignal`. Finds the entry of a signal in the config.
fn find_signal(
    config: &mut SignalStorageConfigs,
    signal_hash: u64,
    event_hash: u64,
    signal_type: SignalType,
) -> Option<&mut SignalStorageConfigProto> {
    // The C++ suggests an internal map of signals (shaktisahu).
    config.signals.iter_mut().find(|signal_config| {
        signal_config.name_hash() == signal_hash
            && signal_config.event_hash() == event_hash
            && signal_config.signal_type() == signal_type
    })
}

impl<D: SignalStorageConfigProtoDb> State<D> {
    /// `UpdateConfigForUMASignal`.
    fn update_config_for_uma_signal(
        &mut self,
        signal_storage_length: i32,
        is_dirty: &mut bool,
        feature: &UMAFeature,
        hasher: &dyn MetricNameHasher,
    ) {
        if validate_metadata_uma_feature(feature, hasher) != ValidationResult::ValidationSuccess {
            return;
        }
        if self.update_config_for_signal(
            signal_storage_length,
            feature.name_hash(),
            CleanupItem::NON_UKM_EVENT_HASH,
            feature.r#type(),
        ) {
            *is_dirty = true;
        }
    }

    /// `UpdateConfigForSignal`.
    fn update_config_for_signal(
        &mut self,
        signal_storage_length: i32,
        signal_hash: u64,
        event_hash: u64,
        signal_type: SignalType,
    ) -> bool {
        let storage_length = i64::from(signal_storage_length);
        if let Some(config) = find_signal(&mut self.config, signal_hash, event_hash, signal_type) {
            if config.storage_length_s() < storage_length {
                // We found a model that has a longer storage length requirement. Update
                // it to DB.
                config.storage_length_s = Some(storage_length);
                return true;
            }
            false
        } else {
            // This is the first time we have encountered this signal. Just create an
            // entry in the DB, and set collection start time.
            let signal_config = SignalStorageConfigProto {
                name_hash: Some(signal_hash),
                // The event hash is kept only for UKM events.
                event_hash: (signal_type == SignalType::UKM_EVENT).then_some(event_hash),
                signal_type: Some(signal_type),
                storage_length_s: Some(storage_length),
                collection_start_time_s: Some(self.clock.now().since_origin().in_secs()),
                ..Default::default()
            };
            self.config.signals.push(signal_config);
            true
        }
    }

    /// `MeetsSignalCollectionRequirementForSignal`.
    fn meets_signal_collection_requirement_for_signal(
        &self,
        min_signal_collection_length: TimeDelta,
        signal_hash: u64,
        event_hash: u64,
        signal_type: SignalType,
    ) -> bool {
        if min_signal_collection_length.in_micros() == 0 {
            return true;
        }
        let Some(config) = self.config.signals.iter().find(|signal_config| {
            signal_config.name_hash() == signal_hash
                && signal_config.event_hash() == event_hash
                && signal_config.signal_type() == signal_type
        }) else {
            return false;
        };
        if config.collection_start_time_s() == 0 {
            return false;
        }
        let collection_start_time =
            Time::from_origin(TimeDelta::from_secs(config.collection_start_time_s()));
        self.clock.now() - collection_start_time >= min_signal_collection_length
    }

    /// `WriteToDB`. Flushes the cached data to the DB.
    fn write_to_db(&mut self) {
        let entries_to_save = vec![(DATABASE_KEY.to_vec(), self.config.clone())];
        self.database
            .update_entries(entries_to_save, Vec::new(), Box::new(|_success| {}));
    }
}

#[cfg(test)]
mod tests;
