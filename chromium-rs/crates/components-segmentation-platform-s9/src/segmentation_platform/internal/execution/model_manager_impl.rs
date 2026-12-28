// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/model_manager_impl.{h,cc}`.
//!
//! Differences from the C++:
//! - The C++ `ModelProvider` keeps the update callback that it gets from
//!   `InitAndFetchModel`. The trait in `components-segmentation-platform-s1`
//!   lends the callback for the call only, so the manager keeps the callback
//!   it passes to each server provider in `server_update_callbacks`. Later
//!   model updates of a server provider cannot reach the manager through the
//!   trait until the trait takes an owned callback.
//! - The C++ manager refers to the segment ids and the clock that the caller
//!   owns. Here the manager owns the segment ids and shares the clock and the
//!   database through `Rc`, so that the database callbacks can hold a weak
//!   pointer to the manager, as the C++ `WeakPtr`s do.
//! - The tracing events are not ported.
//! - The name hashes of the features come from `chromium_base::metrics_hashes`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::metrics_hashes::hash_metric_name;
use chromium_base::time::Clock;
use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    ModelSource, SegmentationModelMetadata,
};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s1::public::model_provider::{
    ModelProvider, ModelProviderFactory,
};
use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
    set_feature_name_hashes_from_name, validate_segment_info_metadata_and_features,
    ValidationResult,
};
use components_segmentation_platform_s6::segmentation_platform::internal::database::segment_info_database::{
    SegmentInfoDatabase, SegmentInfoProtoDb, SuccessCallback,
};
use components_segmentation_platform_s6::segmentation_platform::internal::stats;

use components_segmentation_platform_s4::segmentation_platform::internal::execution::model_manager::{
    ModelManager, SegmentationModelUpdatedCallback,
};

/// The callback of the providers: `(segment_id, metadata, model_version)`.
pub type ModelUpdatedFn = dyn Fn(SegmentId, Option<SegmentationModelMetadata>, i64);

/// `MetricNameHasher` with `base::HashMetricName`.
#[derive(Debug, Default)]
pub struct BaseMetricNameHasher;

impl MetricNameHasher for BaseMetricNameHasher {
    fn hash_metric_name(&self, name: &str) -> u64 {
        hash_metric_name(name)
    }
}

/// The part of the segment info database that the manager uses.
pub trait SegmentInfoStore {
    /// `GetCachedSegmentInfo`: a copy of the cached entry, if there is one.
    fn get_cached_segment_info(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
    ) -> Option<SegmentInfo>;

    /// `UpdateSegment`: stores `segment_info`, or deletes the entry when it is
    /// `None`. `callback` gets whether the change was saved.
    fn update_segment(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        segment_info: Option<SegmentInfo>,
        callback: SuccessCallback,
    );
}

impl<D: SegmentInfoProtoDb + 'static> SegmentInfoStore for SegmentInfoDatabase<D> {
    fn get_cached_segment_info(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
    ) -> Option<SegmentInfo> {
        SegmentInfoDatabase::get_cached_segment_info(self, segment_id, model_source)
    }

    fn update_segment(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        segment_info: Option<SegmentInfo>,
        callback: SuccessCallback,
    ) {
        SegmentInfoDatabase::update_segment(self, segment_id, model_source, segment_info, callback)
    }
}

/// The callback that the manager calls with each updated server model.
pub type SegmentModelUpdatedFn = dyn Fn(SegmentInfo, Option<i64>);

/// The state that the database callbacks and the providers refer to through a
/// weak pointer.
struct Shared<DB> {
    /// Used to access the current time.
    clock: Rc<dyn Clock>,
    /// Database for segment information and metadata.
    segment_database: Rc<DB>,
    /// Invoked whenever there is an update to any of the relevant ML models.
    model_updated_callback: RefCell<Rc<SegmentModelUpdatedFn>>,
}

impl<DB: SegmentInfoStore + 'static> Shared<DB> {
    /// `OnSegmentationModelUpdated`: called whenever a model of a segment is
    /// updated. `None` metadata means that the model was deleted.
    fn on_segmentation_model_updated(
        self: &Rc<Self>,
        model_source: ModelSource,
        segment_id: SegmentId,
        metadata: Option<SegmentationModelMetadata>,
        model_version: i64,
    ) {
        stats::record_model_delivery_received(segment_id, model_source);
        if segment_id == SegmentId::OPTIMIZATION_TARGET_UNKNOWN {
            return;
        }

        let Some(mut metadata) = metadata else {
            let Some(deleted_segment) = self
                .segment_database
                .get_cached_segment_info(segment_id, model_source)
            else {
                return;
            };
            let deleted_version = deleted_segment.model_version();
            let weak = Rc::downgrade(self);
            self.segment_database.update_segment(
                segment_id,
                model_source,
                None,
                Box::new(move |success| {
                    if let Some(shared) = weak.upgrade() {
                        shared.on_segment_info_deleted(
                            segment_id,
                            model_source,
                            deleted_version,
                            success,
                        );
                    }
                }),
            );
            return;
        };

        // Set or overwrite name hashes for metadata features based on the name
        // field.
        set_feature_name_hashes_from_name(&mut metadata, &BaseMetricNameHasher);

        let old_segment_info = self
            .segment_database
            .get_cached_segment_info(segment_id, model_source);
        self.on_segment_info_fetched_for_model_update(
            segment_id,
            model_source,
            metadata,
            model_version,
            old_segment_info.as_ref(),
        );
    }

    /// `OnSegmentInfoFetchedForModelUpdate`: merges the new metadata with the
    /// stored entry and stores the result, if the metadata is valid.
    fn on_segment_info_fetched_for_model_update(
        self: &Rc<Self>,
        segment_id: SegmentId,
        model_source: ModelSource,
        metadata: SegmentationModelMetadata,
        model_version: i64,
        old_segment_info: Option<&SegmentInfo>,
    ) {
        let mut new_segment_info = SegmentInfo {
            segment_id: Some(segment_id),
            model_source: Some(model_source),
            model_metadata: Some(metadata),
            model_version: Some(model_version),
            ..Default::default()
        };

        // The time of the model, from the wall clock (since the Windows epoch).
        let mut new_model_update_time_s = self.clock.now().since_origin().in_secs();

        // If the database has an entry, copy the PredictionResult and the
        // training data over when the model version is the same.
        let mut old_model_version: Option<i64> = None;
        if let Some(old_segment_info) = old_segment_info {
            // The entry should have the id that was looked up. If it does not,
            // the entry is overwritten, so that it can be cleaned up.
            stats::record_model_delivery_segment_id_matches(
                new_segment_info.segment_id(),
                model_source,
                new_segment_info.segment_id() == old_segment_info.segment_id(),
            );

            if old_segment_info.has_model_version() {
                old_model_version = Some(old_segment_info.model_version());
            }
            let is_same_model = old_model_version == Some(model_version);

            if is_same_model {
                if old_segment_info.has_prediction_result() {
                    new_segment_info.prediction_result =
                        Some(old_segment_info.prediction_result().clone());
                }
                if old_segment_info.has_model_update_time_s() {
                    new_model_update_time_s = old_segment_info.model_update_time_s();
                }
                new_segment_info
                    .training_data
                    .extend(old_segment_info.training_data.iter().cloned());
            }
        }
        new_segment_info.model_update_time_s = Some(new_model_update_time_s);

        // The metadata is validated before the callback can run.
        let validation =
            validate_segment_info_metadata_and_features(&new_segment_info, &BaseMetricNameHasher);
        stats::record_model_delivery_metadata_validation(
            segment_id,
            model_source,
            /* processed = */ true,
            validation,
        );
        if validation != ValidationResult::ValidationSuccess {
            return;
        }

        stats::record_model_delivery_metadata_feature_count(
            segment_id,
            model_source,
            new_segment_info.model_metadata().input_features.len(),
        );

        // Store the new version in the database.
        let stored_copy = new_segment_info.clone();
        let weak = Rc::downgrade(self);
        self.segment_database.update_segment(
            segment_id,
            model_source,
            Some(new_segment_info),
            Box::new(move |success| {
                if let Some(shared) = weak.upgrade() {
                    shared.on_updated_segment_info_stored(stored_copy, old_model_version, success);
                }
            }),
        );
    }

    /// `OnSegmentInfoDeleted`: after a deletion, tells the callback about the
    /// deleted model. The callback is not told about default models.
    fn on_segment_info_deleted(
        self: &Rc<Self>,
        segment_id: SegmentId,
        model_source: ModelSource,
        deleted_version: i64,
        success: bool,
    ) {
        stats::record_model_delivery_delete_result(segment_id, model_source, success);

        // `model_updated_callback_` only supports server models.
        if model_source == ModelSource::DEFAULT_MODEL_SOURCE {
            return;
        }

        let deleted_segment_info = SegmentInfo {
            segment_id: Some(segment_id),
            model_source: Some(model_source),
            ..Default::default()
        };
        let callback = self.model_updated_callback.borrow().clone();
        callback(deleted_segment_info, Some(deleted_version));
    }

    /// `OnUpdatedSegmentInfoStored`: after the save, invokes the callback for
    /// server models.
    fn on_updated_segment_info_stored(
        self: &Rc<Self>,
        segment_info: SegmentInfo,
        old_model_version: Option<i64>,
        success: bool,
    ) {
        stats::record_model_delivery_save_result(
            segment_info.segment_id(),
            segment_info.model_source(),
            success,
        );
        if !success {
            return;
        }

        // The callback is not told about default models.
        if segment_info.model_source() == ModelSource::DEFAULT_MODEL_SOURCE {
            return;
        }
        let callback = self.model_updated_callback.borrow().clone();
        callback(segment_info, old_model_version);
    }
}

/// `ModelManagerImpl`: owns the model providers of the segments and stores the
/// models in the segment info database.
pub struct ModelManagerImpl<DB: SegmentInfoStore + 'static> {
    segment_ids: BTreeSet<SegmentId>,
    /// Creates the model providers.
    model_provider_factory: Box<dyn ModelProviderFactory>,
    /// The providers of each segment and model source.
    model_providers: BTreeMap<(SegmentId, ModelSource), Box<dyn ModelProvider>>,
    /// The update callback that each server provider got from
    /// `InitAndFetchModel`. See the module documentation.
    server_update_callbacks: BTreeMap<SegmentId, Rc<ModelUpdatedFn>>,
    shared: Rc<Shared<DB>>,
}

impl<DB: SegmentInfoStore + 'static> ModelManagerImpl<DB> {
    /// `ModelManagerImpl::ModelManagerImpl`. The providers are created by
    /// [`ModelManager::initialize`].
    pub fn new(
        segment_ids: BTreeSet<SegmentId>,
        model_provider_factory: Box<dyn ModelProviderFactory>,
        clock: Rc<dyn Clock>,
        segment_database: Rc<DB>,
        model_updated_callback: SegmentationModelUpdatedCallback,
    ) -> Self {
        ModelManagerImpl {
            segment_ids,
            model_provider_factory,
            model_providers: BTreeMap::new(),
            server_update_callbacks: BTreeMap::new(),
            shared: Rc::new(Shared {
                clock,
                segment_database,
                model_updated_callback: RefCell::new(Rc::from(model_updated_callback)),
            }),
        }
    }

    /// The update callback that the server provider of `segment_id` got from
    /// `InitAndFetchModel`, if there is one.
    pub fn server_update_callback(&self, segment_id: SegmentId) -> Option<Rc<ModelUpdatedFn>> {
        self.server_update_callbacks.get(&segment_id).cloned()
    }
}

impl<DB: SegmentInfoStore + 'static> ModelManager for ModelManagerImpl<DB> {
    /// `ModelManagerImpl::Initialize`: creates the server and default providers
    /// of each segment.
    fn initialize(&mut self) {
        let hasher = BaseMetricNameHasher;
        let segment_ids: Vec<SegmentId> = self.segment_ids.iter().copied().collect();
        for segment_id in segment_ids {
            // Server models.
            let provider = self.model_provider_factory.create_provider(segment_id);
            let weak: Weak<Shared<DB>> = Rc::downgrade(&self.shared);
            let update_callback: Rc<ModelUpdatedFn> =
                Rc::new(move |segment_id, metadata, model_version| {
                    if let Some(shared) = weak.upgrade() {
                        shared.on_segmentation_model_updated(
                            ModelSource::SERVER_MODEL_SOURCE,
                            segment_id,
                            metadata,
                            model_version,
                        );
                    }
                });
            provider.init_and_fetch_model(&hasher, &*update_callback);
            self.server_update_callbacks
                .insert(segment_id, update_callback);
            self.model_providers
                .insert((segment_id, ModelSource::SERVER_MODEL_SOURCE), provider);

            // Default models.
            let Some(default_provider) = self
                .model_provider_factory
                .create_default_provider(segment_id)
            else {
                self.shared.segment_database.update_segment(
                    segment_id,
                    ModelSource::DEFAULT_MODEL_SOURCE,
                    None,
                    Box::new(|_| {}),
                );
                continue;
            };
            let config = default_provider.get_model_config(&hasher);
            let model_version = config.model_version;
            let metadata = config.metadata;
            self.model_providers.insert(
                (segment_id, ModelSource::DEFAULT_MODEL_SOURCE),
                default_provider,
            );
            self.shared.on_segmentation_model_updated(
                ModelSource::DEFAULT_MODEL_SOURCE,
                segment_id,
                Some(metadata),
                model_version,
            );
        }
    }

    /// `ModelManagerImpl::GetModelProvider`.
    fn get_model_provider(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
    ) -> Option<&dyn ModelProvider> {
        self.model_providers
            .get(&(segment_id, model_source))
            .map(|provider| provider.as_ref())
    }

    /// `ModelManagerImpl::SetSegmentationModelUpdatedCallbackForTesting`.
    fn set_segmentation_model_updated_callback_for_testing(
        &mut self,
        model_updated_callback: SegmentationModelUpdatedCallback,
    ) {
        *self.shared.model_updated_callback.borrow_mut() = Rc::from(model_updated_callback);
    }
}

#[cfg(test)]
mod tests {
    //! The tests of `model_manager_impl_unittest.cc`, with fakes for the
    //! database (`test_segment_info_database.cc`) and the providers
    //! (`mock_model_provider.cc`).
    //!
    //! The C++ test providers keep the callbacks they get, and the tests call
    //! them later. The provider trait does not keep them, so the tests call the
    //! callback that the manager keeps for each server provider
    //! ([`ModelManagerImpl::server_update_callback`]). That is the callback the
    //! provider would call.

    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::{TestClock, Time, TimeDelta};
    use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::TrainingData;
    use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
    use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
        InputFeature, InputFeature_FeatureOneof, SegmentationModelMetadata, UMAFeature,
    };
    use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
    use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
    use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
    use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
    use components_segmentation_platform_s1::public::model_provider::ExecutionCallback;
    use components_segmentation_platform_s1::public::model_provider::{
        default_init_and_fetch_model, default_model_available, DefaultModelProvider, ModelConfig,
        ModelUpdatedCallback, Request,
    };

    use super::*;

    const OLD_MODEL_VERSION: i64 = 100;
    const MODEL_VERSION: i64 = 123;
    const SEARCH_USER: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SEARCH_USER;
    const PASSWORD_MANAGER_USER: SegmentId = SegmentId::PASSWORD_MANAGER_USER;
    const NEW_TAB: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
    const SERVER: ModelSource = ModelSource::SERVER_MODEL_SOURCE;
    const DEFAULT: ModelSource = ModelSource::DEFAULT_MODEL_SOURCE;

    /// `test::TestSegmentInfoDatabase`: the segment infos in memory, with the
    /// helpers that the tests use to fill them in.
    #[derive(Default)]
    struct TestSegmentInfoDatabase {
        segment_infos: RefCell<Vec<(SegmentId, SegmentInfo)>>,
        update_count: Cell<usize>,
    }

    impl TestSegmentInfoDatabase {
        /// `FindOrCreateSegment`, then `f` on the entry.
        fn with_segment<R>(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
            f: impl FnOnce(&mut SegmentInfo) -> R,
        ) -> R {
            let mut infos = self.segment_infos.borrow_mut();
            let index = match infos
                .iter()
                .position(|(id, info)| *id == segment_id && info.model_source == Some(model_source))
            {
                Some(index) => index,
                None => {
                    infos.push((
                        segment_id,
                        SegmentInfo {
                            segment_id: Some(segment_id),
                            model_source: Some(model_source),
                            ..Default::default()
                        },
                    ));
                    infos.len() - 1
                }
            };
            f(&mut infos[index].1)
        }

        fn metadata_mut(info: &mut SegmentInfo) -> &mut SegmentationModelMetadata {
            info.model_metadata.get_or_insert_with(Default::default)
        }

        fn set_bucket_duration(
            &self,
            segment_id: SegmentId,
            bucket_duration: u64,
            time_unit: TimeUnit,
            model_source: ModelSource,
        ) {
            self.with_segment(segment_id, model_source, |info| {
                let metadata = Self::metadata_mut(info);
                metadata.bucket_duration = Some(bucket_duration);
                metadata.time_unit = Some(time_unit);
            });
        }

        fn add_user_action_feature(
            &self,
            segment_id: SegmentId,
            name: &str,
            bucket_count: u64,
            tensor_length: u64,
            aggregation: Aggregation,
            model_source: ModelSource,
        ) {
            self.with_segment(segment_id, model_source, |info| {
                Self::metadata_mut(info).input_features.push(InputFeature {
                    Feature: Some(InputFeature_FeatureOneof::UmaFeature(UMAFeature {
                        r#type: Some(SignalType::USER_ACTION),
                        name: Some(name.to_owned()),
                        name_hash: Some(hash_metric_name(name)),
                        bucket_count: Some(bucket_count),
                        tensor_length: Some(tensor_length),
                        aggregation: Some(aggregation),
                        ..Default::default()
                    })),
                    ..Default::default()
                });
            });
        }

        fn add_prediction_result(
            &self,
            segment_id: SegmentId,
            score: f32,
            timestamp: Time,
            model_source: ModelSource,
        ) {
            self.with_segment(segment_id, model_source, |info| {
                info.prediction_result = Some(PredictionResult {
                    result: vec![score],
                    timestamp_us: Some(timestamp.since_origin().in_micros()),
                    ..Default::default()
                });
            });
        }

        fn save_training_data(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
            training_data: TrainingData,
        ) {
            self.with_segment(segment_id, model_source, |info| {
                info.training_data.push(training_data);
            });
        }

        fn set_model_version(&self, segment_id: SegmentId, version: i64) {
            self.with_segment(segment_id, SERVER, |info| {
                info.model_version = Some(version)
            });
        }

        /// `GetSegmentInfo`: the entry, if there is one.
        fn get_segment_info(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
        ) -> Option<SegmentInfo> {
            self.get_cached_segment_info(segment_id, model_source)
        }
    }

    impl SegmentInfoStore for TestSegmentInfoDatabase {
        fn get_cached_segment_info(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
        ) -> Option<SegmentInfo> {
            self.segment_infos
                .borrow()
                .iter()
                .find(|(id, info)| *id == segment_id && info.model_source == Some(model_source))
                .map(|(_, info)| info.clone())
        }

        fn update_segment(
            &self,
            segment_id: SegmentId,
            model_source: ModelSource,
            segment_info: Option<SegmentInfo>,
            callback: SuccessCallback,
        ) {
            self.update_count.set(self.update_count.get() + 1);
            match segment_info {
                Some(segment_info) => {
                    self.with_segment(segment_id, model_source, |info| *info = segment_info);
                }
                None => {
                    self.segment_infos.borrow_mut().retain(|(id, info)| {
                        !(*id == segment_id && info.model_source == Some(model_source))
                    });
                }
            }
            callback(true);
        }
    }

    /// The provider of a server model. It does not deliver a model by itself.
    struct TestModelProvider {
        segment_id: SegmentId,
    }

    impl ModelProvider for TestModelProvider {
        fn segment_id(&self) -> SegmentId {
            self.segment_id
        }

        fn init_and_fetch_model(
            &self,
            _hasher: &dyn MetricNameHasher,
            _model_updated_callback: &ModelUpdatedCallback,
        ) {
        }

        fn execute_model_with_input(
            &self,
            _inputs: &Request,
            _callback: ExecutionCallback,
            _task_runner: &TaskQueue,
        ) {
            panic!("the model manager tests do not execute models");
        }

        fn model_available(&self) -> bool {
            false
        }
    }

    /// The provider of a model that is written in C++.
    struct TestDefaultModelProvider {
        segment_id: SegmentId,
        metadata: SegmentationModelMetadata,
    }

    impl ModelProvider for TestDefaultModelProvider {
        fn segment_id(&self) -> SegmentId {
            self.segment_id
        }

        fn init_and_fetch_model(
            &self,
            hasher: &dyn MetricNameHasher,
            model_updated_callback: &ModelUpdatedCallback,
        ) {
            default_init_and_fetch_model(self, hasher, model_updated_callback);
        }

        fn execute_model_with_input(
            &self,
            _inputs: &Request,
            _callback: ExecutionCallback,
            _task_runner: &TaskQueue,
        ) {
            panic!("the model manager tests do not execute models");
        }

        fn model_available(&self) -> bool {
            default_model_available()
        }
    }

    impl DefaultModelProvider for TestDefaultModelProvider {
        fn get_model_config(&self, _hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
            Box::new(ModelConfig::new(self.metadata.clone(), 1))
        }
    }

    /// `TestModelProviderFactory`.
    struct TestModelProviderFactory {
        segments_supporting_default_model: BTreeSet<SegmentId>,
    }

    impl ModelProviderFactory for TestModelProviderFactory {
        fn create_provider(&self, segment_id: SegmentId) -> Box<dyn ModelProvider> {
            Box::new(TestModelProvider { segment_id })
        }

        fn create_default_provider(
            &self,
            segment_id: SegmentId,
        ) -> Option<Box<dyn DefaultModelProvider>> {
            if !self.segments_supporting_default_model.contains(&segment_id) {
                return None;
            }
            // The default metadata of the tests: only the time unit.
            let metadata = SegmentationModelMetadata {
                time_unit: Some(TimeUnit::DAY),
                ..Default::default()
            };
            Some(Box::new(TestDefaultModelProvider {
                segment_id,
                metadata,
            }))
        }
    }

    type Updates = Rc<RefCell<Vec<(SegmentInfo, Option<i64>)>>>;

    struct Fixture {
        db: Rc<TestSegmentInfoDatabase>,
        clock: TestClock,
        updates: Updates,
        manager: Option<ModelManagerImpl<TestSegmentInfoDatabase>>,
    }

    impl Fixture {
        fn new() -> Self {
            let clock = TestClock::default();
            clock.set_now(Time::UNIX_EPOCH + TimeDelta::from_days(19_000));
            Fixture {
                db: Rc::new(TestSegmentInfoDatabase::default()),
                clock,
                updates: Rc::new(RefCell::new(Vec::new())),
                manager: None,
            }
        }

        /// `CreateModelManager`: the segments that support a default model are
        /// `SEARCH_USER` and `PASSWORD_MANAGER_USER`.
        fn create_model_manager(&mut self, segment_ids: &[SegmentId]) {
            self.create_model_manager_with_callback(segment_ids, {
                let updates = self.updates.clone();
                Box::new(move |info, version| updates.borrow_mut().push((info, version)))
            });
        }

        fn create_model_manager_with_callback(
            &mut self,
            segment_ids: &[SegmentId],
            callback: SegmentationModelUpdatedCallback,
        ) {
            let factory = TestModelProviderFactory {
                segments_supporting_default_model: BTreeSet::from([
                    SEARCH_USER,
                    PASSWORD_MANAGER_USER,
                ]),
            };
            let mut manager = ModelManagerImpl::new(
                segment_ids.iter().copied().collect(),
                Box::new(factory),
                Rc::new(self.clock.clone()),
                self.db.clone(),
                callback,
            );
            manager.initialize();
            self.manager = Some(manager);
        }

        /// The update callback of the server provider of `segment_id`, which
        /// the C++ test calls as `model_providers_callbacks[segment_id]`.
        fn deliver(
            &self,
            segment_id: SegmentId,
            metadata: Option<SegmentationModelMetadata>,
            model_version: i64,
        ) {
            let manager = self.manager.as_ref().expect("the manager exists");
            let callback = manager
                .server_update_callback(segment_id)
                .expect("the server provider got a callback");
            callback(segment_id, metadata, model_version);
        }

        fn now_seconds(&self) -> i64 {
            self.clock.now().since_origin().in_secs()
        }
    }

    fn metadata_with_bucket_and_unit(
        bucket: u64,
        time_unit: TimeUnit,
    ) -> SegmentationModelMetadata {
        SegmentationModelMetadata {
            bucket_duration: Some(bucket),
            time_unit: Some(time_unit),
            ..Default::default()
        }
    }

    #[test]
    fn on_segmentation_model_updated_invalid_metadata() {
        let mut fixture = Fixture::new();
        fixture.create_model_manager(&[NEW_TAB]);
        let updates_after_init = fixture.db.update_count.get();

        // Invalid metadata is ignored: nothing is stored and no callback runs.
        let metadata = SegmentationModelMetadata {
            time_unit: Some(TimeUnit::UNKNOWN_TIME_UNIT),
            ..Default::default()
        };
        fixture.deliver(NEW_TAB, Some(metadata), MODEL_VERSION);
        assert_eq!(fixture.db.update_count.get(), updates_after_init);
        assert!(fixture.updates.borrow().is_empty());
        assert!(fixture.db.get_segment_info(NEW_TAB, SERVER).is_none());
    }

    #[test]
    fn on_segmentation_model_updated_no_old_metadata() {
        let mut fixture = Fixture::new();
        fixture.create_model_manager(&[NEW_TAB]);

        fixture.deliver(
            NEW_TAB,
            Some(metadata_with_bucket_and_unit(42, TimeUnit::DAY)),
            MODEL_VERSION,
        );

        // The callback gets the segment info, and no old version.
        let updates = fixture.updates.borrow();
        assert_eq!(updates.len(), 1);
        let (segment_info, old_version) = &updates[0];
        assert_eq!(*old_version, None);
        assert_eq!(segment_info.segment_id(), NEW_TAB);
        assert_eq!(segment_info.model_metadata().bucket_duration(), 42);
        assert_eq!(segment_info.model_source(), SERVER);
        drop(updates);

        // The database has the metadata and the model update time.
        let stored = fixture
            .db
            .get_segment_info(NEW_TAB, SERVER)
            .expect("the segment is stored");
        assert_eq!(stored.segment_id(), NEW_TAB);
        assert_eq!(stored.model_metadata().bucket_duration(), 42);
        assert_eq!(stored.model_update_time_s(), fixture.now_seconds());
    }

    #[test]
    fn on_segmentation_model_updated_with_previous_metadata_and_prediction_result_and_training_data(
    ) {
        let mut fixture = Fixture::new();
        fixture.create_model_manager(&[NEW_TAB]);

        // Old data in the database.
        fixture
            .db
            .set_bucket_duration(NEW_TAB, 456, TimeUnit::MONTH, SERVER);
        fixture.db.add_user_action_feature(
            NEW_TAB,
            "hello",
            2,
            2,
            Aggregation::BUCKETED_COUNT,
            SERVER,
        );
        fixture
            .db
            .add_prediction_result(NEW_TAB, 2.0, fixture.clock.now(), SERVER);
        fixture.db.save_training_data(
            NEW_TAB,
            SERVER,
            TrainingData {
                inputs: vec![1.0],
                request_id: Some(1),
                ..Default::default()
            },
        );
        fixture.db.set_model_version(NEW_TAB, OLD_MODEL_VERSION);

        let old = fixture
            .db
            .get_segment_info(NEW_TAB, SERVER)
            .expect("stored");
        assert_eq!(old.model_metadata().bucket_duration(), 456);
        assert_eq!(old.prediction_result().result, vec![2.0]);
        assert_eq!(old.model_source(), SERVER);
        assert_eq!(old.training_data.len(), 1);
        let old_feature = &old.model_metadata().input_features[0];
        assert_eq!(old_feature.uma_feature().r#type(), SignalType::USER_ACTION);
        assert_eq!(old_feature.uma_feature().name(), "hello");
        assert_eq!(
            old_feature.uma_feature().aggregation(),
            Aggregation::BUCKETED_COUNT
        );

        // A metadata with a feature that does not match the stored one.
        let mut metadata = metadata_with_bucket_and_unit(42, TimeUnit::HOUR);
        metadata.features.push(UMAFeature {
            r#type: Some(SignalType::HISTOGRAM_VALUE),
            name: Some("other".to_owned()),
            // The name hash is not set, and is set from the name.
            aggregation: Some(Aggregation::BUCKETED_SUM),
            bucket_count: Some(3),
            tensor_length: Some(3),
            ..Default::default()
        });
        fixture.deliver(NEW_TAB, Some(metadata), MODEL_VERSION);

        let updates = fixture.updates.borrow();
        assert_eq!(updates.len(), 1);
        let (segment_info, old_version) = &updates[0];
        assert_eq!(*old_version, Some(OLD_MODEL_VERSION));
        assert_eq!(segment_info.segment_id(), NEW_TAB);
        assert_eq!(segment_info.model_metadata().bucket_duration(), 42);
        let feature = &segment_info.model_metadata().features[0];
        assert_eq!(feature.r#type(), SignalType::HISTOGRAM_VALUE);
        assert_eq!(feature.name(), "other");
        assert_eq!(feature.name_hash(), hash_metric_name("other"));
        assert_eq!(feature.aggregation(), Aggregation::BUCKETED_SUM);
        // The prediction result of the old model is not kept.
        assert!(segment_info.prediction_result().result.is_empty());
        drop(updates);

        let stored = fixture
            .db
            .get_segment_info(NEW_TAB, SERVER)
            .expect("stored");
        assert_eq!(stored.model_update_time_s(), fixture.now_seconds());
        assert_eq!(stored.model_metadata().bucket_duration(), 42);
        let feature = &stored.model_metadata().features[0];
        assert_eq!(feature.r#type(), SignalType::HISTOGRAM_VALUE);
        assert_eq!(feature.name(), "other");
        assert_eq!(feature.name_hash(), hash_metric_name("other"));
        assert_eq!(feature.aggregation(), Aggregation::BUCKETED_SUM);
        assert!(stored.prediction_result().result.is_empty());
    }

    #[test]
    fn database_update_for_deleted_server_model() {
        let mut fixture = Fixture::new();
        fixture
            .db
            .set_bucket_duration(SEARCH_USER, 456, TimeUnit::MONTH, SERVER);
        fixture.db.add_user_action_feature(
            SEARCH_USER,
            "hello",
            2,
            2,
            Aggregation::BUCKETED_COUNT,
            SERVER,
        );
        fixture
            .db
            .add_prediction_result(SEARCH_USER, 2.0, fixture.clock.now(), SERVER);
        fixture.db.set_model_version(SEARCH_USER, OLD_MODEL_VERSION);
        fixture.create_model_manager(&[SEARCH_USER]);

        // If the server stops serving a model, the update has no metadata.
        fixture.deliver(SEARCH_USER, None, MODEL_VERSION);

        assert!(fixture.db.get_segment_info(SEARCH_USER, SERVER).is_none());
        let updates = fixture.updates.borrow();
        assert_eq!(updates.len(), 1);
        let (segment_info, old_version) = &updates[0];
        assert_eq!(*old_version, Some(OLD_MODEL_VERSION));
        assert_eq!(segment_info.segment_id(), SEARCH_USER);
        assert_eq!(segment_info.model_source(), SERVER);
        assert!(!segment_info.has_model_metadata());
    }

    #[test]
    fn database_update_for_default_model() {
        let mut fixture = Fixture::new();
        // Old data for the default model in the database.
        fixture
            .db
            .set_bucket_duration(SEARCH_USER, 456, TimeUnit::MONTH, DEFAULT);
        fixture.db.add_user_action_feature(
            SEARCH_USER,
            "hello",
            2,
            2,
            Aggregation::BUCKETED_COUNT,
            DEFAULT,
        );
        fixture
            .db
            .add_prediction_result(SEARCH_USER, 2.0, fixture.clock.now(), DEFAULT);

        let old = fixture
            .db
            .get_segment_info(SEARCH_USER, DEFAULT)
            .expect("stored");
        assert_eq!(old.segment_id(), SEARCH_USER);
        assert_eq!(old.model_metadata().bucket_duration(), 456);
        assert_eq!(old.prediction_result().result, vec![2.0]);
        assert_eq!(old.model_source(), DEFAULT);
        let old_feature = &old.model_metadata().input_features[0];
        assert_eq!(old_feature.uma_feature().name(), "hello");
        assert_eq!(
            old_feature.uma_feature().aggregation(),
            Aggregation::BUCKETED_COUNT
        );

        fixture.create_model_manager(&[SEARCH_USER]);

        // The default model replaces the stored one.
        let stored = fixture
            .db
            .get_segment_info(SEARCH_USER, DEFAULT)
            .expect("stored");
        assert_eq!(stored.segment_id(), SEARCH_USER);
        assert_eq!(stored.model_update_time_s(), fixture.now_seconds());
        assert_eq!(stored.model_metadata().time_unit(), TimeUnit::DAY);
        // The default model does not call the callback.
        assert!(fixture.updates.borrow().is_empty());
    }

    #[test]
    fn get_model_provider() {
        let mut fixture = Fixture::new();
        fixture.create_model_manager(&[SEARCH_USER, PASSWORD_MANAGER_USER]);
        let manager = fixture.manager.as_ref().expect("the manager exists");
        assert!(manager.get_model_provider(SEARCH_USER, DEFAULT).is_some());
        assert!(manager
            .get_model_provider(PASSWORD_MANAGER_USER, DEFAULT)
            .is_some());
        assert!(manager.get_model_provider(SEARCH_USER, SERVER).is_some());
        assert!(manager
            .get_model_provider(PASSWORD_MANAGER_USER, SERVER)
            .is_some());
        assert!(manager.get_model_provider(NEW_TAB, SERVER).is_none());
    }
}
