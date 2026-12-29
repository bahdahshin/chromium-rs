// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/segment_info_database.{h,cc}`.
//!
//! The database keeps every entry in a [`SegmentInfoCache`], and writes to the
//! proto database asynchronously. Callbacks that C++ binds with a `WeakPtr` hold
//! a `Weak` reference here, so they do nothing once the database is dropped.
//!
//! Differences from the C++:
//! - The C++ returns pointers into the cache. Here the list and the entries are
//!   copies, since the cache may change while a caller holds them.
//! - The C++ posts callbacks to the current sequence. Here they are posted to the
//!   [`TaskQueue`] that is passed to [`SegmentInfoDatabase::new`].
//! - `Init` uses `CreateSimpleOptions()` with `is_low_end_device` set to false.
//!   The C++ reads the device class from `base::SysInfo`, which this port does
//!   not read.
//! - `VLOG` messages are not written.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::{
    SegmentInfo, TrainingData,
};
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::ModelSource;
use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_history_s1::proto_database::{
    create_simple_options, InitStatus, InternalLoadCallback, KeyEntryVector, ProtoDatabase,
    SimpleOptions,
};
use components_segmentation_platform_s1::public::trigger::TrainingRequestId;

use crate::segmentation_platform::internal::database::segment_info_cache::SegmentInfoCache;
use crate::segmentation_platform::internal::stats;

/// `SegmentInfoDatabase::SuccessCallback`.
pub type SuccessCallback = Box<dyn FnOnce(bool)>;
/// `SegmentInfoDatabase::MultipleSegmentInfoCallback`.
pub type MultipleSegmentInfoCallback = Box<dyn FnOnce(SegmentInfoList)>;
/// `SegmentInfoDatabase::SegmentInfoCallback`.
pub type SegmentInfoCallback = Box<dyn FnOnce(Option<SegmentInfo>)>;
/// `SegmentInfoDatabase::TrainingDataCallback`.
pub type TrainingDataCallback = Box<dyn FnOnce(Option<TrainingData>)>;

/// `SegmentInfoDatabase::SegmentInfoList`: segment ids with copies of their
/// infos. See the module documentation.
pub type SegmentInfoList = Vec<(SegmentId, SegmentInfo)>;

/// The proto database that the segment info database uses. It stores
/// `SegmentInfo` entries, and takes `SimpleOptions` when it is initialized.
pub trait SegmentInfoProtoDb:
    ProtoDatabase<SegmentInfo, SegmentInfo, DbOptions = SimpleOptions>
{
}

impl<D> SegmentInfoProtoDb for D where
    D: ProtoDatabase<SegmentInfo, SegmentInfo, DbOptions = SimpleOptions>
{
}

/// `SegmentInfoDatabase::GetModelSource`: a segment info whose model source is
/// not set is from the server model.
fn get_model_source(model_source: ModelSource) -> ModelSource {
    if model_source == ModelSource::UNKNOWN_MODEL_SOURCE {
        ModelSource::SERVER_MODEL_SOURCE
    } else {
        model_source
    }
}

/// The key of an entry in the proto database: the segment id as decimal text,
/// with a `DEFAULT_` prefix for the default model. The text is the same in C++.
fn to_key(segment_id: SegmentId, model_source: ModelSource) -> Vec<u8> {
    let prefix = if model_source == ModelSource::DEFAULT_MODEL_SOURCE {
        "DEFAULT_"
    } else {
        ""
    };
    format!("{}{}", prefix, segment_id.0).into_bytes()
}

struct Inner<D> {
    database: D,
    cache: SegmentInfoCache,
}

/// Represents a DB layer that stores model metadata and prediction results to
/// the disk. At startup, all stored data is loaded into the cache. Later
/// interactions are with the cache. The disk is updated asynchronously.
pub struct SegmentInfoDatabase<D> {
    inner: Rc<RefCell<Inner<D>>>,
    task_queue: TaskQueue,
}

impl<D: SegmentInfoProtoDb + 'static> SegmentInfoDatabase<D> {
    /// `SegmentInfoDatabase::SegmentInfoDatabase`.
    pub fn new(database: D, cache: SegmentInfoCache, task_queue: TaskQueue) -> Self {
        SegmentInfoDatabase {
            inner: Rc::new(RefCell::new(Inner { database, cache })),
            task_queue,
        }
    }

    /// `SegmentInfoDatabase::Initialize`. Loads every entry into the cache once
    /// the database is open.
    pub fn initialize(&self, callback: SuccessCallback) {
        let weak = Rc::downgrade(&self.inner);
        let options = create_simple_options(false);
        self.inner.borrow_mut().database.init_with_options(
            &options,
            Box::new(move |status| {
                if let Some(inner) = weak.upgrade() {
                    on_database_initialized(&inner, callback, status);
                }
            }),
        );
    }

    /// `SegmentInfoDatabase::GetSegmentInfoForBothModels`. Synchronous.
    pub fn get_segment_info_for_both_models(
        &self,
        segment_ids: &BTreeSet<SegmentId>,
    ) -> SegmentInfoList {
        let inner = self.inner.borrow();
        inner
            .cache
            .get_segment_info_for_both_models(segment_ids)
            .into_iter()
            .map(|(id, info)| (id, info.clone()))
            .collect()
    }

    /// `SegmentInfoDatabase::GetSegmentInfoForSegments`. The server model
    /// segments are found in the cache, and the callback runs as a task.
    pub fn get_segment_info_for_segments(
        &self,
        segment_ids: &BTreeSet<SegmentId>,
        callback: MultipleSegmentInfoCallback,
    ) {
        let segments_found: SegmentInfoList = {
            let inner = self.inner.borrow();
            inner
                .cache
                .get_segment_info_for_segments(segment_ids, ModelSource::SERVER_MODEL_SOURCE)
                .into_iter()
                .map(|(id, info)| (id, info.clone()))
                .collect()
        };
        let _task = self.task_queue.post(move || callback(segments_found));
    }

    /// `SegmentInfoDatabase::GetSegmentInfo`. The callback runs before this
    /// returns, with the cached entry or `None`.
    pub fn get_segment_info(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        callback: SegmentInfoCallback,
    ) {
        callback(self.get_cached_segment_info(segment_id, model_source));
    }

    /// `SegmentInfoDatabase::GetCachedSegmentInfo`: a copy of the cached entry,
    /// or `None` when there is none.
    pub fn get_cached_segment_info(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
    ) -> Option<SegmentInfo> {
        self.inner
            .borrow()
            .cache
            .get_segment_info(segment_id, model_source)
            .cloned()
    }

    /// `SegmentInfoDatabase::GetTrainingData`. If `delete_from_db` is set, the
    /// training data with this request id is removed from the entry, and the
    /// change is saved.
    pub fn get_training_data(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        request_id: TrainingRequestId,
        delete_from_db: bool,
        callback: TrainingDataCallback,
    ) {
        // Ignore results if the metadata no longer exists.
        let Some(mut segment_info) = self.get_cached_segment_info(segment_id, model_source) else {
            callback(None);
            return;
        };
        let request = request_id.get_unsafe_value();

        let mut result = None;
        for training_data in &segment_info.training_data {
            if training_data.request_id() == request {
                result = Some(training_data.clone());
                break;
            }
        }

        if delete_from_db {
            // The index moves past the entry after a removal, as in the C++ loop.
            let mut i = 0;
            while i < segment_info.training_data.len() {
                if segment_info
                    .training_data
                    .get(i)
                    .is_some_and(|td| td.request_id() == request)
                {
                    segment_info.training_data.remove(i);
                }
                i += 1;
            }
            self.update_segment(
                segment_id,
                model_source,
                Some(segment_info),
                Box::new(|_| {}),
            );
        }

        callback(result);
    }

    /// `SegmentInfoDatabase::UpdateSegment`. The cache is updated, the callback
    /// runs with success, and the proto database is written afterwards.
    /// `None` deletes the segment.
    pub fn update_segment(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        segment_info: Option<SegmentInfo>,
        callback: SuccessCallback,
    ) {
        let model_source = get_model_source(model_source);
        self.inner.borrow_mut().cache.update_segment_info(
            segment_id,
            model_source,
            segment_info.clone(),
        );

        // The cache has been updated now. The client is notified synchronously.
        callback(true);

        let mut entries_to_save: KeyEntryVector<SegmentInfo> = Vec::new();
        let mut keys_to_delete: Vec<Vec<u8>> = Vec::new();
        match segment_info {
            Some(mut info) => {
                info.model_source = Some(model_source);
                entries_to_save.push((to_key(segment_id, model_source), info));
            }
            None => keys_to_delete.push(to_key(segment_id, model_source)),
        }

        self.inner.borrow_mut().database.update_entries(
            entries_to_save,
            keys_to_delete,
            Box::new(move |success| {
                stats::record_segment_info_database_update_entries_result(segment_id, success)
            }),
        );
    }

    /// `SegmentInfoDatabase::UpdateMultipleSegments`. The previous data of the
    /// given segments is overwritten, and `segments_to_delete` are deleted from
    /// the proto database.
    pub fn update_multiple_segments(
        &self,
        segments_to_update: &SegmentInfoList,
        segments_to_delete: &[(SegmentId, ModelSource)],
        callback: SuccessCallback,
    ) {
        let mut entries_to_save: KeyEntryVector<SegmentInfo> = Vec::new();
        {
            let mut inner = self.inner.borrow_mut();
            for (segment_id, segment_info) in segments_to_update {
                let model_source = get_model_source(segment_info.model_source());
                // Updating the cache.
                inner.cache.update_segment_info(
                    *segment_id,
                    model_source,
                    Some(segment_info.clone()),
                );
                // Determining entries to save for the database.
                let mut copy = segment_info.clone();
                if copy.model_source.is_none() {
                    copy.model_source = Some(model_source);
                }
                entries_to_save.push((to_key(*segment_id, model_source), copy));
            }
        }

        // The cache has been updated now. The client is notified synchronously.
        callback(true);

        // Handling for default models is not added yet (see the C++ note).
        let keys_to_delete: Vec<Vec<u8>> = segments_to_delete
            .iter()
            .map(|(segment_id, model_source)| to_key(*segment_id, *model_source))
            .collect();
        self.inner.borrow_mut().database.update_entries(
            entries_to_save,
            keys_to_delete,
            Box::new(|_| {}),
        );
    }

    /// `SegmentInfoDatabase::SaveSegmentResult`. Replaces the prediction result
    /// of an existing segment. `None` clears it. The callback gets false if the
    /// segment is not in the cache.
    pub fn save_segment_result(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        result: Option<PredictionResult>,
        callback: SuccessCallback,
    ) {
        // Ignore results if the metadata no longer exists.
        let Some(mut segment_info) = self.get_cached_segment_info(segment_id, model_source) else {
            callback(false);
            return;
        };
        segment_info.prediction_result = result;
        self.update_segment(segment_id, model_source, Some(segment_info), callback);
    }

    /// `SegmentInfoDatabase::SaveTrainingData`. The data is appended to the
    /// existing training data of the segment. The callback gets false if the
    /// segment is not in the cache.
    pub fn save_training_data(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        data: &TrainingData,
        callback: SuccessCallback,
    ) {
        // Ignore results if the metadata no longer exists.
        let Some(mut segment_info) = self.get_cached_segment_info(segment_id, model_source) else {
            callback(false);
            return;
        };
        segment_info.training_data.push(data.clone());
        self.update_segment(segment_id, model_source, Some(segment_info), callback);
    }
}

/// `SegmentInfoDatabase::OnDatabaseInitialized`.
fn on_database_initialized<D: SegmentInfoProtoDb + 'static>(
    inner: &Rc<RefCell<Inner<D>>>,
    callback: SuccessCallback,
    status: InitStatus,
) {
    let success = status == InitStatus::Ok;
    if !success {
        callback(success);
        return;
    }
    // Initialize the cache by reading the database into the in-memory cache.
    let weak: Weak<RefCell<Inner<D>>> = Rc::downgrade(inner);
    let load: InternalLoadCallback<SegmentInfo> = Box::new(move |success, all_infos| {
        if let Some(inner) = weak.upgrade() {
            on_load_all_entries(&inner, callback, success, all_infos);
        }
    });
    inner.borrow_mut().database.load_entries(load);
}

/// `SegmentInfoDatabase::OnLoadAllEntries`.
fn on_load_all_entries<D>(
    inner: &Rc<RefCell<Inner<D>>>,
    callback: SuccessCallback,
    success: bool,
    all_infos: Option<Vec<SegmentInfo>>,
) {
    if success {
        if let Some(infos) = all_infos {
            // Add all the entries to the cache on startup.
            let mut inner = inner.borrow_mut();
            for info in infos {
                let model_source = get_model_source(info.model_source());
                let segment_id = info.segment_id();
                inner
                    .cache
                    .update_segment_info(segment_id, model_source, Some(info));
            }
        }
    }
    callback(success);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use components_history_s1::proto_database::{
        DestroyCallback, InitStatusCallback, InternalGetCallback,
        InternalLoadKeysAndEntriesCallback, KeyFilter, KeyIteratorAction, KeyIteratorController,
        LoadKeysCallback, UpdateCallback,
    };

    const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
    const SEGMENT_ID2: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE;
    const DEFAULT_MODEL_SOURCE: ModelSource = ModelSource::DEFAULT_MODEL_SOURCE;
    const SERVER_MODEL_SOURCE: ModelSource = ModelSource::SERVER_MODEL_SOURCE;
    const UNKNOWN_MODEL_SOURCE: ModelSource = ModelSource::UNKNOWN_MODEL_SOURCE;

    /// The state of [`FakeDb`]. The test drives the callbacks, as the C++
    /// `FakeDB` does, so the state is shared with the test.
    #[derive(Default)]
    struct FakeState {
        entries: BTreeMap<Vec<u8>, SegmentInfo>,
        init: Option<InitStatusCallback>,
        load: Option<Box<dyn FnOnce(bool)>>,
        load_keys: Option<Box<dyn FnOnce(bool)>>,
        get: Option<Box<dyn FnOnce(bool)>>,
        update: Option<Box<dyn FnOnce(bool)>>,
        destroy: Option<Box<dyn FnOnce(bool)>>,
    }

    /// Stands for `leveldb_proto::test::FakeDB<SegmentInfo>`. Writes take effect
    /// at once, and each completion waits for the test to run it.
    struct FakeDb {
        state: Rc<RefCell<FakeState>>,
    }

    /// Returns the entries of the map whose key matches `filter` and starts with
    /// `prefix`, in key order.
    fn matching(
        entries: &BTreeMap<Vec<u8>, SegmentInfo>,
        filter: Option<&KeyFilter>,
        prefix: &[u8],
    ) -> Vec<(Vec<u8>, SegmentInfo)> {
        entries
            .iter()
            .filter(|(key, _)| filter.is_none_or(|f| f(key)) && key.starts_with(prefix))
            .map(|(key, info)| (key.clone(), info.clone()))
            .collect()
    }

    impl ProtoDatabase<SegmentInfo, SegmentInfo> for FakeDb {
        type ReadOptions = ();
        type DbOptions = SimpleOptions;

        fn init(&mut self, callback: InitStatusCallback) {
            self.state.borrow_mut().init = Some(callback);
        }

        fn init_with_options(
            &mut self,
            _unique_db_options: &SimpleOptions,
            callback: InitStatusCallback,
        ) {
            self.init(callback);
        }

        fn update_entries(
            &mut self,
            entries_to_save: KeyEntryVector<SegmentInfo>,
            keys_to_remove: Vec<Vec<u8>>,
            callback: UpdateCallback,
        ) {
            let mut state = self.state.borrow_mut();
            for (key, info) in entries_to_save {
                state.entries.insert(key, info);
            }
            for key in keys_to_remove {
                state.entries.remove(&key);
            }
            state.update = Some(callback);
        }

        fn update_entries_with_remove_filter(
            &mut self,
            entries_to_save: KeyEntryVector<SegmentInfo>,
            delete_key_filter: &KeyFilter,
            callback: UpdateCallback,
        ) {
            let mut state = self.state.borrow_mut();
            state.entries.retain(|key, _| !delete_key_filter(key));
            for (key, info) in entries_to_save {
                state.entries.insert(key, info);
            }
            state.update = Some(callback);
        }

        fn load_entries(&mut self, callback: InternalLoadCallback<SegmentInfo>) {
            let entries: Vec<SegmentInfo> = matching(&self.state.borrow().entries, None, b"")
                .into_iter()
                .map(|(_, info)| info)
                .collect();
            self.state.borrow_mut().load =
                Some(Box::new(move |success| callback(success, Some(entries))));
        }

        fn load_entries_with_filter(
            &mut self,
            filter: &KeyFilter,
            callback: InternalLoadCallback<SegmentInfo>,
        ) {
            let entries: Vec<SegmentInfo> =
                matching(&self.state.borrow().entries, Some(filter), b"")
                    .into_iter()
                    .map(|(_, info)| info)
                    .collect();
            self.state.borrow_mut().load =
                Some(Box::new(move |success| callback(success, Some(entries))));
        }

        fn load_entries_with_filter_and_options(
            &mut self,
            key_filter: &KeyFilter,
            _options: &(),
            target_prefix: &[u8],
            callback: InternalLoadCallback<SegmentInfo>,
        ) {
            let entries: Vec<SegmentInfo> = matching(
                &self.state.borrow().entries,
                Some(key_filter),
                target_prefix,
            )
            .into_iter()
            .map(|(_, info)| info)
            .collect();
            self.state.borrow_mut().load =
                Some(Box::new(move |success| callback(success, Some(entries))));
        }

        fn load_keys_and_entries(
            &mut self,
            callback: InternalLoadKeysAndEntriesCallback<SegmentInfo>,
        ) {
            let map: BTreeMap<Vec<u8>, SegmentInfo> = self.state.borrow().entries.clone();
            self.state.borrow_mut().load =
                Some(Box::new(move |success| callback(success, Some(map))));
        }

        fn load_keys_and_entries_with_filter(
            &mut self,
            filter: &KeyFilter,
            callback: InternalLoadKeysAndEntriesCallback<SegmentInfo>,
        ) {
            let map: BTreeMap<Vec<u8>, SegmentInfo> =
                matching(&self.state.borrow().entries, Some(filter), b"")
                    .into_iter()
                    .collect();
            self.state.borrow_mut().load =
                Some(Box::new(move |success| callback(success, Some(map))));
        }

        fn load_keys_and_entries_with_filter_and_options(
            &mut self,
            filter: &KeyFilter,
            _options: &(),
            target_prefix: &[u8],
            callback: InternalLoadKeysAndEntriesCallback<SegmentInfo>,
        ) {
            let map: BTreeMap<Vec<u8>, SegmentInfo> =
                matching(&self.state.borrow().entries, Some(filter), target_prefix)
                    .into_iter()
                    .collect();
            self.state.borrow_mut().load =
                Some(Box::new(move |success| callback(success, Some(map))));
        }

        fn load_keys_and_entries_in_range(
            &mut self,
            start: &[u8],
            end: &[u8],
            callback: InternalLoadKeysAndEntriesCallback<SegmentInfo>,
        ) {
            let map: BTreeMap<Vec<u8>, SegmentInfo> = self
                .state
                .borrow()
                .entries
                .iter()
                .filter(|(key, _)| key.as_slice() >= start && key.as_slice() <= end)
                .map(|(key, info)| (key.clone(), info.clone()))
                .collect();
            self.state.borrow_mut().load =
                Some(Box::new(move |success| callback(success, Some(map))));
        }

        fn load_keys_and_entries_while(
            &mut self,
            start: &[u8],
            controller: &KeyIteratorController,
            callback: InternalLoadKeysAndEntriesCallback<SegmentInfo>,
        ) {
            let mut map = BTreeMap::new();
            for (key, info) in &self.state.borrow().entries {
                if key.as_slice() < start {
                    continue;
                }
                let action = controller(key);
                if action == KeyIteratorAction::LoadAndContinue
                    || action == KeyIteratorAction::LoadAndStop
                {
                    map.insert(key.clone(), info.clone());
                }
                if action == KeyIteratorAction::SkipAndStop
                    || action == KeyIteratorAction::LoadAndStop
                {
                    break;
                }
            }
            self.state.borrow_mut().load =
                Some(Box::new(move |success| callback(success, Some(map))));
        }

        fn load_keys(&mut self, callback: LoadKeysCallback) {
            let keys: Vec<Vec<u8>> = self.state.borrow().entries.keys().cloned().collect();
            self.state.borrow_mut().load_keys =
                Some(Box::new(move |success| callback(success, Some(keys))));
        }

        fn get_entry(&mut self, key: &[u8], callback: InternalGetCallback<SegmentInfo>) {
            let entry = self.state.borrow().entries.get(key).cloned();
            self.state.borrow_mut().get = Some(Box::new(move |success| callback(success, entry)));
        }

        fn destroy(&mut self, callback: DestroyCallback) {
            let mut state = self.state.borrow_mut();
            state.entries.clear();
            state.destroy = Some(callback);
        }
    }

    fn create_segment(
        segment_id: SegmentId,
        model_source: ModelSource,
        result: Option<f32>,
    ) -> SegmentInfo {
        SegmentInfo {
            segment_id: Some(segment_id),
            model_source: Some(model_source),
            prediction_result: result.map(|r| PredictionResult {
                result: vec![r],
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn ids(list: &[SegmentId]) -> BTreeSet<SegmentId> {
        list.iter().copied().collect()
    }

    /// The fixture of the C++ `SegmentInfoDatabaseTest`.
    struct Harness {
        state: Rc<RefCell<FakeState>>,
        queue: TaskQueue,
        db: Option<SegmentInfoDatabase<FakeDb>>,
        segment_result: Rc<RefCell<Option<SegmentInfo>>>,
        get_all_result: Rc<RefCell<Option<SegmentInfoList>>>,
    }

    impl Harness {
        fn new() -> Self {
            Harness {
                state: Rc::new(RefCell::new(FakeState::default())),
                queue: TaskQueue::default(),
                db: None,
                segment_result: Rc::new(RefCell::new(None)),
                get_all_result: Rc::new(RefCell::new(None)),
            }
        }

        /// Adds an entry to the fake database before `set_up_db`, as the C++
        /// test inserts into `db_entries_`.
        fn insert(&self, segment_id: SegmentId, model_source: ModelSource, info: SegmentInfo) {
            self.state
                .borrow_mut()
                .entries
                .insert(to_key(segment_id, model_source), info);
        }

        fn set_up_db(&mut self) {
            let db = FakeDb {
                state: self.state.clone(),
            };
            self.db = Some(SegmentInfoDatabase::new(
                db,
                SegmentInfoCache::new(),
                self.queue.clone(),
            ));
        }

        fn db(&self) -> &SegmentInfoDatabase<FakeDb> {
            self.db.as_ref().expect("set_up_db was called")
        }

        fn complete_init(&self, status: InitStatus) {
            let callback = self.state.borrow_mut().init.take().expect("pending init");
            callback(status);
        }

        fn complete_load(&self, success: bool) {
            let callback = self.state.borrow_mut().load.take().expect("pending load");
            callback(success);
        }

        fn complete_get(&self, success: bool) {
            let callback = self.state.borrow_mut().get.take().expect("pending get");
            callback(success);
        }

        fn complete_update(&self, success: bool) {
            let callback = self
                .state
                .borrow_mut()
                .update
                .take()
                .expect("pending update");
            callback(success);
        }

        fn verify_db(&self, expected: &[(SegmentId, ModelSource)]) {
            let state = self.state.borrow();
            assert_eq!(expected.len(), state.entries.len());
            for (segment_id, model_source) in expected {
                assert!(state
                    .entries
                    .contains_key(&to_key(*segment_id, *model_source)));
            }
        }

        fn cached(&self, segment_id: SegmentId, model_source: ModelSource) -> bool {
            self.db()
                .get_cached_segment_info(segment_id, model_source)
                .is_some()
        }

        /// `GetSegmentInfo` with its callback, and the `GetCallback` that the
        /// C++ test runs when the cache misses.
        fn get_segment(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
        ) -> Option<SegmentInfo> {
            let slot = self.segment_result.clone();
            *slot.borrow_mut() = None;
            self.db().get_segment_info(
                segment_id,
                model_source,
                Box::new(move |info| *slot.borrow_mut() = info),
            );
            if !self.cached(segment_id, model_source) {
                self.complete_get(true);
            }
            let result = self.segment_result.borrow().clone();
            result
        }

        fn write_result(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
            result: Option<f32>,
        ) {
            let prediction = result.map(|r| PredictionResult {
                result: vec![r],
                ..Default::default()
            });
            self.db()
                .save_segment_result(segment_id, model_source, prediction, Box::new(|_| {}));
            if !self.cached(segment_id, model_source) {
                self.complete_get(true);
            }
            self.complete_update(true);
        }

        fn write_training_data(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
            request_id: i64,
            data: f32,
        ) {
            let training_data = TrainingData {
                inputs: vec![data],
                request_id: Some(request_id),
                ..Default::default()
            };
            self.db().save_training_data(
                segment_id,
                model_source,
                &training_data,
                Box::new(|_| {}),
            );
            if !self.cached(segment_id, model_source) {
                self.complete_get(true);
            }
            self.complete_update(true);
        }

        fn verify_result(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
            result: Option<f32>,
            training_inputs: Option<Vec<Vec<f32>>>,
        ) {
            let info = self
                .get_segment(segment_id, model_source)
                .expect("segment info");
            assert_eq!(segment_id, info.segment_id());
            assert_eq!(result.is_some(), info.has_prediction_result());
            if let Some(expected) = result {
                assert_eq!(
                    vec![expected],
                    info.prediction_result
                        .as_ref()
                        .map(|p| p.result.clone())
                        .unwrap_or_default()
                );
            }
            if let Some(expected) = training_inputs {
                for (i, training_data) in info.training_data.iter().enumerate() {
                    for (j, input) in training_data.inputs.iter().enumerate() {
                        assert_eq!(expected.get(i).and_then(|e| e.get(j)), Some(input));
                    }
                }
            }
        }

        fn execute_and_verify_get_segment_info_for_segments(&self, segment_ids: &[SegmentId]) {
            let set = ids(segment_ids);
            let slot = self.get_all_result.clone();
            *slot.borrow_mut() = None;
            self.db().get_segment_info_for_segments(
                &set,
                Box::new(move |list| *slot.borrow_mut() = Some(list)),
            );
            for segment_id in &set {
                if !self.cached(*segment_id, SERVER_MODEL_SOURCE) {
                    self.complete_load(true);
                    break;
                }
            }
            self.queue.run_until_idle();
            let result = self.get_all_result.borrow().clone().expect("callback ran");
            assert_eq!(set.len(), result.len());
            for (index, segment_id) in set.iter().enumerate() {
                assert_eq!(*segment_id, result[index].0);
            }
        }
    }

    fn setup_with_entries(harness: &mut Harness) {
        harness.set_up_db();
        harness.db().initialize(Box::new(|_| {}));
        harness.complete_init(InitStatus::Ok);
        harness.complete_load(true);
    }

    #[test]
    fn get() {
        let mut h = Harness::new();
        h.insert(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None),
        );
        h.set_up_db();
        h.db().initialize(Box::new(|_| {}));
        h.complete_init(InitStatus::Ok);
        h.complete_load(true);
        h.verify_db(&[(SEGMENT_ID, SERVER_MODEL_SOURCE)]);

        // Get all segments.
        h.execute_and_verify_get_segment_info_for_segments(&[SEGMENT_ID]);

        // Get a single segment.
        let info = h.get_segment(SEGMENT_ID, SERVER_MODEL_SOURCE);
        assert!(info.is_some());
        assert_eq!(Some(SEGMENT_ID), info.map(|i| i.segment_id()));
    }

    #[test]
    fn get_segment_info_for_both_models() {
        let mut h = Harness::new();
        h.insert(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None),
        );
        h.insert(
            SEGMENT_ID,
            DEFAULT_MODEL_SOURCE,
            create_segment(SEGMENT_ID, DEFAULT_MODEL_SOURCE, None),
        );
        h.set_up_db();
        h.db().initialize(Box::new(|_| {}));
        h.complete_init(InitStatus::Ok);
        h.complete_load(true);
        h.verify_db(&[
            (SEGMENT_ID, SERVER_MODEL_SOURCE),
            (SEGMENT_ID, DEFAULT_MODEL_SOURCE),
        ]);

        let segments = h.db().get_segment_info_for_both_models(&ids(&[SEGMENT_ID]));
        assert_eq!(2, segments.len());
        assert_eq!(SEGMENT_ID, segments[0].0);
        assert_eq!(SERVER_MODEL_SOURCE, segments[0].1.model_source());
        assert_eq!(SEGMENT_ID, segments[1].0);
        assert_eq!(DEFAULT_MODEL_SOURCE, segments[1].1.model_source());
    }

    #[test]
    fn update() {
        let mut h = Harness::new();
        h.insert(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None),
        );
        setup_with_entries(&mut h);

        // Delete a segment.
        h.db()
            .update_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None, Box::new(|_| {}));
        h.complete_update(true);
        h.verify_db(&[]);

        // Insert a segment and verify.
        h.db().update_segment(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None)),
            Box::new(|_| {}),
        );
        h.complete_update(true);
        h.verify_db(&[(SEGMENT_ID, SERVER_MODEL_SOURCE)]);

        // Insert another segment and verify.
        h.db().update_segment(
            SEGMENT_ID2,
            SERVER_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID2, SERVER_MODEL_SOURCE, None)),
            Box::new(|_| {}),
        );
        h.complete_update(true);
        h.verify_db(&[
            (SEGMENT_ID, SERVER_MODEL_SOURCE),
            (SEGMENT_ID2, SERVER_MODEL_SOURCE),
        ]);

        // Verify GetSegmentInfoForSegments.
        h.execute_and_verify_get_segment_info_for_segments(&[SEGMENT_ID2]);
        h.execute_and_verify_get_segment_info_for_segments(&[SEGMENT_ID]);
        h.execute_and_verify_get_segment_info_for_segments(&[SEGMENT_ID, SEGMENT_ID2]);
    }

    #[test]
    fn update_with_unknown_model_source() {
        let mut h = Harness::new();
        h.insert(
            SEGMENT_ID,
            UNKNOWN_MODEL_SOURCE,
            create_segment(SEGMENT_ID, UNKNOWN_MODEL_SOURCE, None),
        );
        setup_with_entries(&mut h);

        // Delete a segment.
        h.db()
            .update_segment(SEGMENT_ID, UNKNOWN_MODEL_SOURCE, None, Box::new(|_| {}));
        h.complete_update(true);
        h.verify_db(&[]);

        // Insert a segment and verify.
        h.db().update_segment(
            SEGMENT_ID,
            UNKNOWN_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID, UNKNOWN_MODEL_SOURCE, None)),
            Box::new(|_| {}),
        );
        h.complete_update(true);
        h.verify_db(&[(SEGMENT_ID, UNKNOWN_MODEL_SOURCE)]);

        let stored = h
            .state
            .borrow()
            .entries
            .get(&to_key(SEGMENT_ID, UNKNOWN_MODEL_SOURCE))
            .cloned()
            .expect("entry");
        assert_eq!(SERVER_MODEL_SOURCE, stored.model_source());
    }

    #[test]
    fn update_with_model_source() {
        let mut h = Harness::new();
        h.insert(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None),
        );
        setup_with_entries(&mut h);

        // Insert a segment and verify.
        h.db().update_segment(
            SEGMENT_ID,
            UNKNOWN_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID, UNKNOWN_MODEL_SOURCE, None)),
            Box::new(|_| {}),
        );
        h.complete_update(true);
        h.verify_db(&[(SEGMENT_ID, UNKNOWN_MODEL_SOURCE)]);

        // Insert another segment and verify.
        h.db().update_segment(
            SEGMENT_ID2,
            DEFAULT_MODEL_SOURCE,
            Some(create_segment(SEGMENT_ID2, DEFAULT_MODEL_SOURCE, None)),
            Box::new(|_| {}),
        );
        h.complete_update(true);
        h.verify_db(&[
            (SEGMENT_ID, SERVER_MODEL_SOURCE),
            (SEGMENT_ID2, DEFAULT_MODEL_SOURCE),
        ]);

        // Verify GetSegmentInfoForSegments.
        h.execute_and_verify_get_segment_info_for_segments(&[SEGMENT_ID]);
    }

    #[test]
    fn update_multiple_segments() {
        let mut h = Harness::new();
        h.insert(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None),
        );
        h.insert(
            SEGMENT_ID2,
            UNKNOWN_MODEL_SOURCE,
            create_segment(SEGMENT_ID2, UNKNOWN_MODEL_SOURCE, None),
        );
        setup_with_entries(&mut h);

        // Delete both segments.
        h.db().update_multiple_segments(
            &Vec::new(),
            &[
                (SEGMENT_ID, SERVER_MODEL_SOURCE),
                (SEGMENT_ID2, UNKNOWN_MODEL_SOURCE),
            ],
            Box::new(|_| {}),
        );
        h.complete_update(true);
        h.verify_db(&[]);

        // Insert multiple segments and verify.
        let segments_to_update: SegmentInfoList = vec![
            (
                SEGMENT_ID,
                create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None),
            ),
            (
                SEGMENT_ID2,
                create_segment(SEGMENT_ID2, UNKNOWN_MODEL_SOURCE, None),
            ),
        ];
        h.db()
            .update_multiple_segments(&segments_to_update, &[], Box::new(|_| {}));
        h.complete_update(true);
        h.verify_db(&[
            (SEGMENT_ID, SERVER_MODEL_SOURCE),
            (SEGMENT_ID2, UNKNOWN_MODEL_SOURCE),
        ]);

        // Update one of the existing segment and verify.
        let updated: SegmentInfoList = vec![(
            SEGMENT_ID2,
            create_segment(SEGMENT_ID2, UNKNOWN_MODEL_SOURCE, Some(0.9)),
        )];
        h.db()
            .update_multiple_segments(&updated, &[], Box::new(|_| {}));
        h.complete_update(true);
        h.verify_db(&[
            (SEGMENT_ID, SERVER_MODEL_SOURCE),
            (SEGMENT_ID2, UNKNOWN_MODEL_SOURCE),
        ]);
        h.verify_result(SEGMENT_ID2, SERVER_MODEL_SOURCE, Some(0.9), None);

        let from_db = h
            .state
            .borrow()
            .entries
            .get(&to_key(SEGMENT_ID, UNKNOWN_MODEL_SOURCE))
            .cloned()
            .expect("entry");
        assert_eq!(SERVER_MODEL_SOURCE, from_db.model_source());

        // Verify GetSegmentInfoForSegments.
        h.execute_and_verify_get_segment_info_for_segments(&[SEGMENT_ID2]);
        h.execute_and_verify_get_segment_info_for_segments(&[SEGMENT_ID]);
        h.execute_and_verify_get_segment_info_for_segments(&[SEGMENT_ID, SEGMENT_ID2]);
    }

    #[test]
    fn write_result() {
        let mut h = Harness::new();
        h.insert(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None),
        );
        h.verify_db(&[(SEGMENT_ID, SERVER_MODEL_SOURCE)]);
        h.set_up_db();
        h.db().initialize(Box::new(|_| {}));
        h.complete_init(InitStatus::Ok);
        assert!(!h.cached(SEGMENT_ID, SERVER_MODEL_SOURCE));

        // Verify that all DB entries are loaded into the cache on initialization.
        h.complete_load(true);
        assert!(h.cached(SEGMENT_ID, SERVER_MODEL_SOURCE));

        // Update results and verify that the db is updated.
        h.write_result(SEGMENT_ID, SERVER_MODEL_SOURCE, Some(0.4));
        // Verify that the cache is updated.
        h.verify_result(SEGMENT_ID, SERVER_MODEL_SOURCE, Some(0.4), None);

        // Overwrite results and verify.
        h.write_result(SEGMENT_ID, SERVER_MODEL_SOURCE, Some(0.9));
        h.verify_result(SEGMENT_ID, SERVER_MODEL_SOURCE, Some(0.9), None);

        // Clear results and verify.
        h.write_result(SEGMENT_ID, SERVER_MODEL_SOURCE, None);
        h.verify_result(SEGMENT_ID, SERVER_MODEL_SOURCE, None, None);
    }

    #[test]
    fn write_training_data() {
        let mut h = Harness::new();
        h.insert(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None),
        );
        setup_with_entries(&mut h);
        assert!(h.cached(SEGMENT_ID, SERVER_MODEL_SOURCE));

        let mut expected_training_inputs: Vec<Vec<f32>> = Vec::new();

        // Add training data and verify.
        h.write_training_data(SEGMENT_ID, SERVER_MODEL_SOURCE, 0, 0.4);
        expected_training_inputs.push(vec![0.4]);
        h.verify_result(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            None,
            Some(expected_training_inputs.clone()),
        );

        // Add another training data and verify.
        let request_id: i64 = 1;
        h.write_training_data(SEGMENT_ID, SERVER_MODEL_SOURCE, request_id, 0.9);
        expected_training_inputs.push(vec![0.9]);
        h.verify_result(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            None,
            Some(expected_training_inputs.clone()),
        );

        // Remove the last training data and verify.
        h.db().get_training_data(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            TrainingRequestId::from_unsafe_value(request_id),
            true,
            Box::new(|_| {}),
        );
        expected_training_inputs.pop();
        h.verify_result(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            None,
            Some(expected_training_inputs),
        );
    }

    #[test]
    fn write_result_for_two_segments() {
        let mut h = Harness::new();
        h.insert(
            SEGMENT_ID,
            SERVER_MODEL_SOURCE,
            create_segment(SEGMENT_ID, SERVER_MODEL_SOURCE, None),
        );
        h.insert(
            SEGMENT_ID2,
            SERVER_MODEL_SOURCE,
            create_segment(SEGMENT_ID2, SERVER_MODEL_SOURCE, None),
        );
        setup_with_entries(&mut h);

        // Update results for the first segment, then the second.
        h.write_result(SEGMENT_ID, SERVER_MODEL_SOURCE, Some(0.4));
        h.write_result(SEGMENT_ID2, SERVER_MODEL_SOURCE, Some(0.9));

        // Verify results for both segments.
        h.verify_result(SEGMENT_ID, SERVER_MODEL_SOURCE, Some(0.4), None);
        h.verify_result(SEGMENT_ID2, SERVER_MODEL_SOURCE, Some(0.9), None);
    }
}
