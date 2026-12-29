// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/segmentation_platform/internal/database/database_maintenance_impl.cc`.
//!
//! The C++ `StorageService` is the trait `MaintenanceStorage` here: it has the
//! calls that the maintenance makes, and the caller implements it. The
//! callbacks of the storage run later, as in the C++, and the tasks are run by
//! the task queue that is passed in.

use std::collections::{BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s1::internal::database::database_maintenance::DatabaseMaintenance;
use components_segmentation_platform_s1::internal::database::ukm_types::CleanupItem;
use components_segmentation_platform_s2::internal::constants::SEGMENTATION_LAST_DB_COMPACTION_TIME_PREF;
use components_segmentation_platform_s3::internal::metadata::metadata_utils::get_all_uma_features;
use components_segmentation_platform_s6::segmentation_platform::internal::stats;

const FIRST_COMPACTION_DAY: i64 = 2;
const MAX_SIGNAL_STORAGE_DAYS: i64 = 60;

/// `DatabaseMaintenanceImpl::SignalIdentifier`: the name hash and the type of
/// a signal.
pub type SignalIdentifier = (u64, SignalType);

/// The callback of a storage operation. It receives whether the operation
/// succeeded.
pub type SuccessCallback = Box<dyn FnOnce(bool)>;

/// The storage that the maintenance works on: the C++ `StorageService` and the
/// calls that the maintenance makes on its parts.
///
/// The callbacks of `delete_samples` and `compact_samples_for_day` are run by
/// the storage later, not inside the call.
pub trait MaintenanceStorage {
    /// The ID of the profile that the storage belongs to.
    fn profile_id(&self) -> &str;

    /// `SegmentInfoDatabase::GetSegmentInfoForBothModels`. The maintenance reads
    /// only the model metadata of each segment that is found.
    fn segment_model_metadata_for_both_models(
        &self,
        segment_ids: &BTreeSet<SegmentId>,
    ) -> Vec<SegmentationModelMetadata>;

    /// `SignalStorageConfig::GetSignalsForCleanup`: adds to `result` the signals
    /// that can be cleaned up, for the signals in `known_signals`.
    fn get_signals_for_cleanup(
        &self,
        known_signals: &BTreeSet<SignalIdentifier>,
        result: &mut Vec<CleanupItem>,
    );

    /// `SignalStorageConfig::UpdateSignalsForCleanup`.
    fn update_signals_for_cleanup(&self, signals: &[CleanupItem]);

    /// `SignalStorageConfig::GetEarliestCollectionStartTime`.
    fn get_earliest_collection_start_time(&self) -> Option<Time>;

    /// `UkmDataManager::HasUkmDatabase`.
    fn has_ukm_database(&self) -> bool;

    /// `UkmDatabase::CleanupItems` of the profile with `profile_id`.
    fn cleanup_ukm_items(&self, profile_id: &str, items: Vec<CleanupItem>);

    /// `SignalDatabase::DeleteSamples`. The callback receives whether the
    /// samples were deleted.
    fn delete_samples(
        &self,
        signal_type: SignalType,
        name_hash: u64,
        end_time: Time,
        callback: SuccessCallback,
    );

    /// `SignalDatabase::CompactSamplesForDay`. The callback receives whether the
    /// compaction succeeded.
    fn compact_samples_for_day(
        &self,
        signal_type: SignalType,
        name_hash: u64,
        day_end_time: Time,
        callback: SuccessCallback,
    );
}

/// The work of one maintenance task: it gets the action that runs after it.
type Task = Box<dyn FnOnce(Box<dyn FnOnce()>)>;

/// The state of the signal storage cleanup that runs through the signals one by
/// one.
#[derive(Default)]
struct CleanupState {
    signals_to_cleanup: VecDeque<CleanupItem>,
    cleaned_up_signals: Vec<CleanupItem>,
}

/// `GetEndOfDayTime`: the end of the UTC day of `current_time`.
fn get_end_of_day_time(current_time: Time) -> Time {
    let day_start_time = utc_midnight(current_time);
    day_start_time + TimeDelta::from_days(1) - TimeDelta::from_secs(1)
}

/// `Time::UTCMidnight`. Days in Chromium's time are exact multiples of 24
/// hours from the origin of `Time`, which is midnight UTC.
fn utc_midnight(time: Time) -> Time {
    const DAY_MICROS: i64 = 86_400 * 1_000_000;
    let micros = time.since_origin().in_micros();
    Time::from_origin(TimeDelta::from_micros(
        micros.div_euclid(DAY_MICROS) * DAY_MICROS,
    ))
}

/// `CollectAllSignalIdentifiers`.
fn collect_all_signal_identifiers(
    segment_metadata: &[SegmentationModelMetadata],
) -> BTreeSet<SignalIdentifier> {
    let mut signal_ids = BTreeSet::new();
    for metadata in segment_metadata {
        for feature in get_all_uma_features(metadata, /*include_outputs=*/ true) {
            if feature.name_hash() != 0 && feature.r#type() != SignalType::UNKNOWN_SIGNAL_TYPE {
                signal_ids.insert((feature.name_hash(), feature.r#type()));
            }
        }
    }
    signal_ids
}

/// `LinkTasks`: links the tasks one after another. The last task gets an
/// action that does nothing, and the first task of the chain is returned.
fn link_tasks(tasks: Vec<Task>) -> Box<dyn FnOnce()> {
    // Iterate in reverse order over the list of tasks and put them into a type
    // of linked list, where the last task refers to a callback that does
    // nothing.
    let mut first_task: Box<dyn FnOnce()> = Box::new(|| {});
    for curr_task in tasks.into_iter().rev() {
        let next = first_task;
        first_task = Box::new(move || curr_task(next));
    }
    first_task
}

/// `DatabaseMaintenanceImpl`: runs the maintenance tasks of the signal
/// storage: the cleanup of signals that no model uses, and the compaction of
/// the samples that are left.
pub struct DatabaseMaintenanceImpl {
    // The tasks hold weak pointers to the maintenance, as the C++ tasks hold
    // `WeakPtr`s: a task does not run once the maintenance is gone.
    weak_self: Weak<Self>,
    segment_ids: BTreeSet<SegmentId>,
    clock: Rc<dyn Clock>,
    storage_service: Rc<dyn MaintenanceStorage>,
    // The profile prefs. `None` only in tests.
    profile_prefs: Option<Rc<PrefService>>,
    task_queue: Rc<TaskQueue>,
    // `CHECK_IS_TEST()` of the C++ compaction without profile prefs.
    is_test: bool,
}

impl DatabaseMaintenanceImpl {
    /// Makes the maintenance for `segment_ids`. `is_test` must be `true` when
    /// `profile_prefs` is `None`, as the C++ `CHECK_IS_TEST()` requires.
    pub fn new(
        segment_ids: BTreeSet<SegmentId>,
        clock: Rc<dyn Clock>,
        storage_service: Rc<dyn MaintenanceStorage>,
        profile_prefs: Option<Rc<PrefService>>,
        task_queue: Rc<TaskQueue>,
        is_test: bool,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            segment_ids,
            clock,
            storage_service,
            profile_prefs,
            task_queue,
            is_test,
        })
    }

    fn on_segment_info_callback(&self, segment_metadata: Vec<SegmentationModelMetadata>) {
        let signal_ids = collect_all_signal_identifiers(&segment_metadata);
        stats::record_maintenance_signal_identifier_count(signal_ids.len());

        let all_tasks = self.get_all_tasks(signal_ids);
        let first_task = link_tasks(all_tasks);
        first_task();
    }

    fn get_all_tasks(&self, signal_ids: BTreeSet<SignalIdentifier>) -> Vec<Task> {
        // Create an ordered vector of tasks. These are not yet closures, since
        // they are missing their reference to the next task. This will be added
        // later using `link_tasks`.
        let mut tasks: Vec<Task> = Vec::new();

        // 1) Clean up unnecessary signals.
        let weak = self.weak_self.clone();
        let ids = signal_ids.clone();
        tasks.push(Box::new(move |next_action| {
            if let Some(this) = weak.upgrade() {
                this.cleanup_signal_storage(ids, next_action);
            }
        }));
        // 2) Compact anything still left in the database.
        let weak = self.weak_self.clone();
        tasks.push(Box::new(move |next_action| {
            if let Some(this) = weak.upgrade() {
                this.compact_samples(signal_ids, next_action);
            }
        }));

        tasks
    }

    fn cleanup_signal_storage(
        &self,
        signal_ids: BTreeSet<SignalIdentifier>,
        next_action: Box<dyn FnOnce()>,
    ) {
        let mut signals_to_cleanup_copy = Vec::new();
        self.storage_service
            .get_signals_for_cleanup(&signal_ids, &mut signals_to_cleanup_copy);

        if self.storage_service.has_ukm_database() {
            self.storage_service.cleanup_ukm_items(
                self.storage_service.profile_id(),
                signals_to_cleanup_copy.clone(),
            );
        }

        let mut cleanup_state = CleanupState::default();
        // Keep the signals that are not UKM signals. UKM signals are skipped
        // because they are not in the signal database.
        for signal in signals_to_cleanup_copy {
            if signal.event_hash != CleanupItem::NON_UKM_EVENT_HASH {
                continue;
            }
            cleanup_state.signals_to_cleanup.push_back(signal);
        }

        let weak = self.weak_self.clone();
        self.cleanup_signal_storage_process_next(
            cleanup_state,
            Box::new(move |cleaned_up_signals| {
                if let Some(this) = weak.upgrade() {
                    this.cleanup_signal_storage_done(next_action, cleaned_up_signals);
                }
            }),
            None,
            false,
        );
    }

    /// `CleanupSignalStorageProcessNext`. `previous_item` is the item that the
    /// last deletion was for, and it is recorded if that deletion succeeded.
    fn cleanup_signal_storage_process_next(
        &self,
        mut cleanup_state: CleanupState,
        on_done_callback: Box<dyn FnOnce(Vec<CleanupItem>)>,
        previous_item: Option<CleanupItem>,
        previous_item_deleted: bool,
    ) {
        if previous_item_deleted {
            if let Some(previous_item) = previous_item {
                cleanup_state.cleaned_up_signals.push(previous_item);
            }
        }

        let Some(cleanup_item) = cleanup_state.signals_to_cleanup.pop_front() else {
            on_done_callback(cleanup_state.cleaned_up_signals);
            return;
        };

        let signal_type = cleanup_item.signal_type;
        let name_hash = cleanup_item.name_hash;
        let end_time = cleanup_item.timestamp;

        let weak = self.weak_self.clone();
        self.storage_service.delete_samples(
            signal_type,
            name_hash,
            end_time,
            Box::new(move |deleted| {
                if let Some(this) = weak.upgrade() {
                    this.cleanup_signal_storage_process_next(
                        cleanup_state,
                        on_done_callback,
                        Some(cleanup_item),
                        deleted,
                    );
                }
            }),
        );
    }

    fn cleanup_signal_storage_done(
        &self,
        next_action: Box<dyn FnOnce()>,
        cleaned_up_signals: Vec<CleanupItem>,
    ) {
        stats::record_maintenance_cleanup_signal_success_count(cleaned_up_signals.len());
        self.storage_service
            .update_signals_for_cleanup(&cleaned_up_signals);
        next_action();
    }

    fn compact_samples(
        &self,
        signal_ids: BTreeSet<SignalIdentifier>,
        next_action: Box<dyn FnOnce()>,
    ) {
        let mut last_compaction_time = Time::from_origin(TimeDelta::MIN);
        match &self.profile_prefs {
            Some(profile_prefs) => {
                last_compaction_time =
                    profile_prefs.get_time(SEGMENTATION_LAST_DB_COMPACTION_TIME_PREF);
            }
            None => assert!(self.is_test, "CHECK_IS_TEST() failed"),
        }
        let end_of_day = get_end_of_day_time(self.clock.now());
        let most_recent_day_to_compact = end_of_day - TimeDelta::from_days(FIRST_COMPACTION_DAY);
        let mut earliest_day_to_compact =
            end_of_day - TimeDelta::from_days(MAX_SIGNAL_STORAGE_DAYS);
        if let Some(earliest_collection_time) =
            self.storage_service.get_earliest_collection_start_time()
        {
            earliest_day_to_compact =
                earliest_day_to_compact.max(get_end_of_day_time(earliest_collection_time));
        }

        let mut compaction_day = most_recent_day_to_compact;
        while compaction_day >= earliest_day_to_compact && compaction_day > last_compaction_time {
            for &(name_hash, signal_type) in &signal_ids {
                let weak = self.weak_self.clone();
                self.storage_service.compact_samples_for_day(
                    signal_type,
                    name_hash,
                    compaction_day,
                    Box::new(move |success| {
                        if let Some(this) = weak.upgrade() {
                            this.record_compaction_result(signal_type, name_hash, success);
                        }
                    }),
                );
            }
            compaction_day = compaction_day - TimeDelta::from_days(1);
        }

        let weak = self.weak_self.clone();
        self.task_queue.post(move || {
            if let Some(this) = weak.upgrade() {
                this.compact_samples_done(next_action, most_recent_day_to_compact);
            }
        });
    }

    fn record_compaction_result(&self, signal_type: SignalType, _name_hash: u64, success: bool) {
        stats::record_maintenance_compaction_result(signal_type, success);
    }

    fn compact_samples_done(&self, next_action: Box<dyn FnOnce()>, last_compaction_time: Time) {
        if let Some(profile_prefs) = &self.profile_prefs {
            profile_prefs.set_time(
                SEGMENTATION_LAST_DB_COMPACTION_TIME_PREF,
                last_compaction_time,
            );
        }
        next_action();
    }
}

impl DatabaseMaintenance for DatabaseMaintenanceImpl {
    /// `ExecuteMaintenanceTasks`: reads the segments, then runs the tasks.
    fn execute_maintenance_tasks(&self) {
        let available_segments = self
            .storage_service
            .segment_model_metadata_for_both_models(&self.segment_ids);
        self.on_segment_info_callback(available_segments);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    use chromium_base::metrics_hashes::hash_metric_name;
    use chromium_base::time::{Clock, TestClock, TimeDelta};
    use chromium_base::value::Value;
    use chromium_proto::components::segmentation_platform::public::proto::model_metadata::UMAFeature;
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };

    use super::*;
    use crate::test_support::make_profile_prefs;

    const DAYS_AGO_LATEST_COMPACTION: i64 = 2;
    const DAYS_AGO_EARLIEST_COMPACTION: i64 = 60;

    /// The fake storage. Its deletions and compactions finish when the test
    /// runs the pending callbacks, as the storage of the C++ does.
    #[derive(Default)]
    struct FakeStorage {
        segments: RefCell<BTreeMap<SegmentId, SegmentationModelMetadata>>,
        cleanup_items: RefCell<Vec<CleanupItem>>,
        earliest_collection_start_time: Cell<Option<Time>>,
        // The signals whose deletions and compactions fail.
        failing_signals: RefCell<BTreeSet<SignalIdentifier>>,
        updates: RefCell<Vec<Vec<CleanupItem>>>,
        has_ukm: Cell<bool>,
        ukm_items: RefCell<Vec<(String, CleanupItem)>>,
        delete_calls: RefCell<Vec<(SignalType, u64, Time)>>,
        compact_calls: RefCell<Vec<(SignalType, u64, Time)>>,
        pending: RefCell<Vec<(SuccessCallback, bool)>>,
    }

    impl FakeStorage {
        fn add_feature(&self, target: SegmentId, name: &str, signal_type: SignalType) {
            let mut segments = self.segments.borrow_mut();
            let metadata = segments.entry(target).or_default();
            metadata.features.push(UMAFeature {
                r#type: Some(signal_type),
                name: Some(name.to_owned()),
                name_hash: Some(hash_metric_name(name)),
                ..Default::default()
            });
        }

        fn result_for(&self, signal_type: SignalType, name_hash: u64) -> bool {
            !self
                .failing_signals
                .borrow()
                .contains(&(name_hash, signal_type))
        }
    }

    impl MaintenanceStorage for FakeStorage {
        fn profile_id(&self) -> &str {
            "profile"
        }

        fn segment_model_metadata_for_both_models(
            &self,
            segment_ids: &BTreeSet<SegmentId>,
        ) -> Vec<SegmentationModelMetadata> {
            self.segments
                .borrow()
                .iter()
                .filter(|(id, _)| segment_ids.contains(id))
                .map(|(_, metadata)| metadata.clone())
                .collect()
        }

        fn get_signals_for_cleanup(
            &self,
            _known_signals: &BTreeSet<SignalIdentifier>,
            result: &mut Vec<CleanupItem>,
        ) {
            result.extend(self.cleanup_items.borrow().iter().copied());
        }

        fn update_signals_for_cleanup(&self, signals: &[CleanupItem]) {
            self.updates.borrow_mut().push(signals.to_vec());
        }

        fn get_earliest_collection_start_time(&self) -> Option<Time> {
            self.earliest_collection_start_time.get()
        }

        fn has_ukm_database(&self) -> bool {
            self.has_ukm.get()
        }

        fn cleanup_ukm_items(&self, profile_id: &str, items: Vec<CleanupItem>) {
            self.ukm_items
                .borrow_mut()
                .extend(items.into_iter().map(|item| (profile_id.to_owned(), item)));
        }

        fn delete_samples(
            &self,
            signal_type: SignalType,
            name_hash: u64,
            end_time: Time,
            callback: SuccessCallback,
        ) {
            self.delete_calls
                .borrow_mut()
                .push((signal_type, name_hash, end_time));
            let result = self.result_for(signal_type, name_hash);
            self.pending.borrow_mut().push((callback, result));
        }

        fn compact_samples_for_day(
            &self,
            signal_type: SignalType,
            name_hash: u64,
            day_end_time: Time,
            callback: SuccessCallback,
        ) {
            self.compact_calls
                .borrow_mut()
                .push((signal_type, name_hash, day_end_time));
            let result = self.result_for(signal_type, name_hash);
            self.pending.borrow_mut().push((callback, result));
        }
    }

    fn register_compaction_time_pref(registry: &PrefRegistry) {
        registry.register_preference(
            SEGMENTATION_LAST_DB_COMPACTION_TIME_PREF,
            Value::String(Time::default().since_origin().in_micros().to_string()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Time,
        );
    }

    struct Fixture {
        queue: Rc<TaskQueue>,
        clock: TestClock,
        storage: Rc<FakeStorage>,
        prefs: Rc<PrefService>,
        maintenance: Rc<DatabaseMaintenanceImpl>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = Rc::new(TaskQueue::default());
            let clock = TestClock::default();
            clock.set_now(now());
            let storage = Rc::new(FakeStorage::default());
            let prefs = make_profile_prefs(register_compaction_time_pref);
            let segment_ids = BTreeSet::from([
                SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
                SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE,
            ]);
            let maintenance = DatabaseMaintenanceImpl::new(
                segment_ids,
                Rc::new(clock.clone()),
                storage.clone(),
                Some(prefs.clone()),
                queue.clone(),
                /*is_test=*/ true,
            );
            Self {
                queue,
                clock,
                storage,
                prefs,
                maintenance,
            }
        }

        /// Runs the callbacks of the storage and the posted tasks until none
        /// is left.
        fn run_pending(&self) {
            loop {
                let callbacks = std::mem::take(&mut *self.storage.pending.borrow_mut());
                if callbacks.is_empty() && self.queue.pending_count() == 0 {
                    break;
                }
                for (callback, result) in callbacks {
                    callback(result);
                }
                self.queue.run_until_idle();
            }
        }

        fn compaction_time(&self) -> Time {
            self.prefs
                .get_time(SEGMENTATION_LAST_DB_COMPACTION_TIME_PREF)
        }

        fn add_features(&self, signal_datas: &[SignalData]) {
            for sd in signal_datas {
                self.storage.add_feature(sd.target, sd.name, sd.signal_type);
            }
        }

        /// `TestMaintenanceTasksScheduling` of the C++ test: the expected
        /// deletions, updates and compactions for `earliest_days_ago`.
        fn expect_maintenance_tasks(&self, earliest_days_ago: i64) {
            let signal_datas = standard_signal_datas(self.clock.now());
            self.add_features(&signal_datas);
            let cleanup_items = cleanup_items(&signal_datas);
            *self.storage.cleanup_items.borrow_mut() = cleanup_items.clone();
            for sd in &signal_datas {
                if !sd.success {
                    self.storage
                        .failing_signals
                        .borrow_mut()
                        .insert((sd.name_hash, sd.signal_type));
                }
            }
            self.run_and_check(&signal_datas, earliest_days_ago);
        }

        fn run_and_check(&self, signal_datas: &[SignalData], earliest_days_ago: i64) {
            self.maintenance.execute_maintenance_tasks();
            self.run_pending();

            let end_of_day = get_end_of_day_time(self.clock.now());
            // Each signal is deleted once, with its earliest needed timestamp.
            let deletes = self.storage.delete_calls.borrow().clone();
            assert_eq!(deletes.len(), signal_datas.len());
            for sd in signal_datas {
                assert!(deletes.contains(&(sd.signal_type, sd.name_hash, sd.earliest_needed)));
            }

            // The signals that failed to clean up are not updated.
            let expected_updates: Vec<CleanupItem> = cleanup_items(signal_datas)
                .into_iter()
                .filter(|item| item.name_hash != hash_metric_name("Failed"))
                .collect();
            let updates = self.storage.updates.borrow().clone();
            assert_eq!(updates, vec![expected_updates]);

            // Each signal is compacted for each day in the range.
            let compacts = self.storage.compact_calls.borrow().clone();
            assert_eq!(
                compacts.len(),
                signal_datas.len() * (earliest_days_ago - DAYS_AGO_LATEST_COMPACTION + 1) as usize
            );
            for sd in signal_datas {
                for days_ago in DAYS_AGO_LATEST_COMPACTION..=earliest_days_ago {
                    let day = end_of_day - TimeDelta::from_days(days_ago);
                    assert!(compacts.contains(&(sd.signal_type, sd.name_hash, day)));
                }
            }
        }
    }

    /// The default time of the fixtures: noon-ish on a day, not midnight.
    fn now() -> Time {
        Time::from_origin(TimeDelta::from_days(160_000) + TimeDelta::from_hours(5))
    }

    /// The UTC midnight of `time`, as `Time::UTCMidnight()` gives it.
    fn midnight(time: Time) -> Time {
        utc_midnight(time)
    }

    struct SignalData {
        target: SegmentId,
        signal_type: SignalType,
        name: &'static str,
        name_hash: u64,
        earliest_needed: Time,
        success: bool,
    }

    fn standard_signal_datas(now: Time) -> Vec<SignalData> {
        vec![
            SignalData {
                target: SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
                signal_type: SignalType::HISTOGRAM_VALUE,
                name: "Foo",
                name_hash: hash_metric_name("Foo"),
                earliest_needed: now - TimeDelta::from_days(10),
                success: true,
            },
            SignalData {
                target: SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE,
                signal_type: SignalType::HISTOGRAM_ENUM,
                name: "Bar",
                name_hash: hash_metric_name("Bar"),
                earliest_needed: now - TimeDelta::from_days(5),
                success: true,
            },
            SignalData {
                target: SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE,
                signal_type: SignalType::USER_ACTION,
                name: "Failed",
                name_hash: hash_metric_name("Failed"),
                earliest_needed: now - TimeDelta::from_days(1),
                success: false,
            },
        ]
    }

    fn cleanup_items(signal_datas: &[SignalData]) -> Vec<CleanupItem> {
        signal_datas
            .iter()
            .map(|sd| CleanupItem {
                name_hash: sd.name_hash,
                event_hash: CleanupItem::NON_UKM_EVENT_HASH,
                signal_type: sd.signal_type,
                timestamp: sd.earliest_needed,
            })
            .collect()
    }

    #[test]
    fn execute_maintenance_tasks() {
        let fixture = Fixture::new();
        fixture.expect_maintenance_tasks(DAYS_AGO_EARLIEST_COMPACTION);
        // The fixture's `expect_maintenance_tasks` ran the maintenance. The
        // preference is updated from the null time.
        let end_of_day = get_end_of_day_time(fixture.clock.now());
        assert_eq!(
            fixture.compaction_time(),
            end_of_day - TimeDelta::from_days(DAYS_AGO_LATEST_COMPACTION)
        );
    }

    #[test]
    fn no_compaction_for_data_already_compacted() {
        let fixture = Fixture::new();
        // Simulate that a maintenance task has compacted all samples 4 days ago.
        let previous_compaction_time =
            midnight(fixture.clock.now()) - TimeDelta::from_days(3) - TimeDelta::from_secs(1);
        fixture.prefs.set_time(
            SEGMENTATION_LAST_DB_COMPACTION_TIME_PREF,
            previous_compaction_time,
        );
        fixture.expect_maintenance_tasks(3);
        let end_of_day = get_end_of_day_time(fixture.clock.now());
        assert_eq!(
            fixture.compaction_time(),
            end_of_day - TimeDelta::from_days(DAYS_AGO_LATEST_COMPACTION)
        );
    }

    #[test]
    fn no_compaction_on_fresh_profile() {
        let fixture = Fixture::new();
        fixture
            .clock
            .set_now(midnight(now()) + TimeDelta::from_hours(12));
        let signal_datas = vec![
            SignalData {
                target: SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
                signal_type: SignalType::HISTOGRAM_VALUE,
                name: "Foo",
                name_hash: hash_metric_name("Foo"),
                earliest_needed: fixture.clock.now(),
                success: true,
            },
            SignalData {
                target: SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE,
                signal_type: SignalType::HISTOGRAM_ENUM,
                name: "Bar",
                name_hash: hash_metric_name("Bar"),
                earliest_needed: fixture.clock.now(),
                success: true,
            },
        ];
        fixture.add_features(&signal_datas);
        fixture
            .storage
            .earliest_collection_start_time
            .set(Some(fixture.clock.now()));

        fixture.maintenance.execute_maintenance_tasks();
        fixture.run_pending();

        assert_eq!(fixture.storage.updates.borrow().len(), 1);
        assert!(fixture.storage.compact_calls.borrow().is_empty());
        let end_of_day = get_end_of_day_time(fixture.clock.now());
        assert_eq!(
            fixture.compaction_time(),
            end_of_day - TimeDelta::from_days(DAYS_AGO_LATEST_COMPACTION)
        );
    }

    #[test]
    fn compaction_bounded_by_earliest_collection_start_time() {
        let fixture = Fixture::new();
        fixture
            .clock
            .set_now(midnight(now()) + TimeDelta::from_hours(12));
        fixture
            .storage
            .earliest_collection_start_time
            .set(Some(fixture.clock.now() - TimeDelta::from_days(4)));
        // Even without a prior compaction pref, only days 2..4 should be
        // compacted.
        fixture.expect_maintenance_tasks(4);
        let end_of_day = get_end_of_day_time(fixture.clock.now());
        assert_eq!(
            fixture.compaction_time(),
            end_of_day - TimeDelta::from_days(DAYS_AGO_LATEST_COMPACTION)
        );
    }

    #[test]
    fn ukm_items_are_cleaned_up_for_the_profile() {
        let fixture = Fixture::new();
        fixture.storage.has_ukm.set(true);
        let ukm_item = CleanupItem {
            name_hash: hash_metric_name("Ukm"),
            event_hash: 42,
            signal_type: SignalType::USER_ACTION,
            timestamp: fixture.clock.now(),
        };
        let signal_item = CleanupItem {
            name_hash: hash_metric_name("Foo"),
            event_hash: CleanupItem::NON_UKM_EVENT_HASH,
            signal_type: SignalType::HISTOGRAM_VALUE,
            timestamp: fixture.clock.now(),
        };
        *fixture.storage.cleanup_items.borrow_mut() = vec![ukm_item, signal_item];

        fixture.maintenance.execute_maintenance_tasks();
        fixture.run_pending();

        // All the items go to the UKM database of the profile.
        assert_eq!(
            *fixture.storage.ukm_items.borrow(),
            vec![
                ("profile".to_owned(), ukm_item),
                ("profile".to_owned(), signal_item),
            ]
        );
        // Only the item that is not a UKM event is deleted from the signals.
        assert_eq!(fixture.storage.delete_calls.borrow().len(), 1);
    }
}
