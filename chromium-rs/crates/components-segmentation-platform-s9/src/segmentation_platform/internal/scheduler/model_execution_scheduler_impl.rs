// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/scheduler/model_execution_scheduler_impl.{h,cc}`.
//!
//! The C++ `VLOG` calls are not ported. The statistics of `stats.cc` are
//! recorded through `components-segmentation-platform-s6`.
//!
//! The database and the signal config are taken as the traits
//! [`SegmentInfoDatabase`] and [`SignalCollectionRequirement`], with only the
//! methods the scheduler calls.
//!
//! Model execution callbacks: C++ binds the callback to the scheduler with a
//! weak pointer, so the executor calls `OnModelExecutionCompleted` directly. In
//! Rust the callback only queues the result. The owner calls
//! [`ModelExecutionSchedulerImpl::run_completed_executions`] to run it. A
//! cancelled request is never queued, as with `CancelableOnceCallback`.
//!
//! Differences from the C++: the constructor takes its collaborators in a
//! [`SchedulerDependencies`]. The `DCHECK`s are `debug_assert!`s. The callback
//! of `request_model_execution_for_eligible_segments` borrows the scheduler,
//! and is not bound with a weak pointer as in C++.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use chromium_base::time::Clock;
use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    ModelSource, SegmentationModelMetadata,
};
use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s2::internal::execution::model_execution_status::ModelExecutionStatus;
use components_segmentation_platform_s2::internal::platform_options::PlatformOptions;
use components_segmentation_platform_s3::internal::database::signal_storage_config::{
    SignalStorageConfig, SignalStorageConfigProtoDb,
};
use components_segmentation_platform_s6::segmentation_platform::internal::stats;
use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
    create_prediction_result, has_expired_or_unavailable_result, has_fresh_results,
    validate_segment_info_metadata_and_features, ValidationResult,
};

use components_segmentation_platform_s4::segmentation_platform::internal::execution::execution_request::{
    ExecutionRequest, ModelExecutionCallback, ModelExecutionResult,
};
use components_segmentation_platform_s4::segmentation_platform::internal::execution::model_executor::ModelExecutor;
use components_segmentation_platform_s4::segmentation_platform::internal::execution::model_manager::ModelManager;
use components_segmentation_platform_s4::segmentation_platform::internal::scheduler::model_execution_scheduler::{
    ModelExecutionScheduler, ModelExecutionSchedulerObserver,
};

/// `SegmentInfoDatabase::SegmentInfoList`: the segments, each with its id. The
/// C++ version holds pointers into the database. Here each entry is a copy.
pub type SegmentInfoList = Vec<(SegmentId, SegmentInfo)>;

/// The part of `SegmentInfoDatabase` that the scheduler calls.
pub trait SegmentInfoDatabase {
    /// Gives the segments in `segment_ids` that have a model source other than
    /// the default one, through `callback`.
    fn get_segment_info_for_segments<'c>(
        &self,
        segment_ids: &BTreeSet<SegmentId>,
        callback: Box<dyn FnOnce(SegmentInfoList) + 'c>,
    );

    /// Saves `result` for the segment, or deletes it when `result` is `None`.
    /// Gives whether the save succeeded through `callback`.
    fn save_segment_result<'c>(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        result: Option<PredictionResult>,
        callback: Box<dyn FnOnce(bool) + 'c>,
    );
}

/// The part of `SignalStorageConfig` that the scheduler calls.
pub trait SignalCollectionRequirement {
    /// Whether all the signals of the model were collected for long enough.
    fn meets_signal_collection_requirement(
        &self,
        model_metadata: &SegmentationModelMetadata,
        include_output: bool,
        hasher: &dyn MetricNameHasher,
    ) -> bool;
}

impl<D: SignalStorageConfigProtoDb> SignalCollectionRequirement for SignalStorageConfig<D> {
    fn meets_signal_collection_requirement(
        &self,
        model_metadata: &SegmentationModelMetadata,
        include_output: bool,
        hasher: &dyn MetricNameHasher,
    ) -> bool {
        SignalStorageConfig::<D>::meets_signal_collection_requirement(
            self,
            model_metadata,
            include_output,
            hasher,
        )
    }
}

/// A model execution whose callback ran, waiting for
/// `on_model_execution_completed`.
struct CompletedExecution {
    segment_info: SegmentInfo,
    result: Option<Box<ModelExecutionResult>>,
}

/// The collaborators of [`ModelExecutionSchedulerImpl`] that the C++
/// constructor takes as arguments.
pub struct SchedulerDependencies<'a> {
    pub observers: Vec<&'a dyn ModelExecutionSchedulerObserver>,
    pub segment_database: &'a dyn SegmentInfoDatabase,
    pub signal_storage_config: &'a dyn SignalCollectionRequirement,
    pub model_manager: &'a dyn ModelManager,
    pub model_executor: &'a mut dyn ModelExecutor,
}

/// `ModelExecutionSchedulerImpl`.
pub struct ModelExecutionSchedulerImpl<'a> {
    observers: Vec<&'a dyn ModelExecutionSchedulerObserver>,
    segment_database: &'a dyn SegmentInfoDatabase,
    signal_storage_config: &'a dyn SignalCollectionRequirement,
    model_manager: &'a dyn ModelManager,
    model_executor: &'a mut dyn ModelExecutor,
    /// The set of all known segments.
    legacy_output_segment_ids: BTreeSet<SegmentId>,
    clock: &'a dyn Clock,
    hasher: &'a dyn MetricNameHasher,
    platform_options: PlatformOptions,
    /// In-flight requests. The value is set when the request is cancelled.
    outstanding_requests: BTreeMap<SegmentId, Rc<Cell<bool>>>,
    /// Results that came back from the executor, not yet handled.
    completed: Rc<RefCell<VecDeque<CompletedExecution>>>,
}

impl<'a> ModelExecutionSchedulerImpl<'a> {
    /// `ModelExecutionSchedulerImpl::ModelExecutionSchedulerImpl`. The C++
    /// constructor takes the collaborators as arguments. They are grouped in
    /// [`SchedulerDependencies`] here, to keep the argument count small.
    pub fn new(
        dependencies: SchedulerDependencies<'a>,
        segment_ids: BTreeSet<SegmentId>,
        clock: &'a dyn Clock,
        hasher: &'a dyn MetricNameHasher,
        platform_options: PlatformOptions,
    ) -> Self {
        let SchedulerDependencies {
            observers,
            segment_database,
            signal_storage_config,
            model_manager,
            model_executor,
        } = dependencies;
        ModelExecutionSchedulerImpl {
            observers,
            segment_database,
            signal_storage_config,
            model_manager,
            model_executor,
            legacy_output_segment_ids: segment_ids,
            clock,
            hasher,
            platform_options,
            outstanding_requests: BTreeMap::new(),
            completed: Rc::new(RefCell::new(VecDeque::new())),
        }
    }

    /// Runs `on_model_execution_completed` for each execution whose callback
    /// ran since the last call, in the order they ran. Each result is taken
    /// out of the queue before it is handled, so a handler may queue more.
    pub fn run_completed_executions(&mut self) {
        loop {
            let next = self.completed.borrow_mut().pop_front();
            let Some(done) = next else {
                break;
            };
            self.on_model_execution_completed(&done.segment_info, done.result);
        }
    }

    /// `ShouldExecuteSegment`.
    fn should_execute_segment(&self, expired_only: bool, segment_info: &SegmentInfo) -> bool {
        if self.platform_options.force_refresh_results {
            return true;
        }

        let now = self.clock.now();

        // Filter out the segments computed recently.
        if has_fresh_results(segment_info, now) {
            stats::record_model_execution_status(
                segment_info.segment_id(),
                /*default_provider=*/ false,
                ModelExecutionStatus::SkippedHasFreshResults,
            );
            return false;
        }

        // Filter out the segments that aren't expired yet.
        if expired_only && !has_expired_or_unavailable_result(segment_info, now) {
            stats::record_model_execution_status(
                segment_info.segment_id(),
                /*default_provider=*/ false,
                ModelExecutionStatus::SkippedResultNotExpired,
            );
            return false;
        }

        // Filter out segments that don't match signal collection min length.
        if !self
            .signal_storage_config
            .meets_signal_collection_requirement(segment_info.model_metadata(), false, self.hasher)
        {
            stats::record_model_execution_status(
                segment_info.segment_id(),
                /*default_provider=*/ false,
                ModelExecutionStatus::SkippedNotEnoughSignals,
            );
            return false;
        }

        true
    }

    /// `FilterEligibleSegments`: runs the segments that should execute.
    fn filter_eligible_segments(&mut self, expired_only: bool, all_segments: SegmentInfoList) {
        let models_to_run: Vec<SegmentInfo> = all_segments
            .into_iter()
            .filter(|(_, segment_info)| self.should_execute_segment(expired_only, segment_info))
            .map(|(_, segment_info)| segment_info)
            .collect();

        for segment_info in &models_to_run {
            self.request_model_execution(segment_info);
        }
    }

    /// `CancelOutstandingExecutionRequests`.
    fn cancel_outstanding_execution_requests(&mut self, segment_id: SegmentId) {
        if let Some(cancelled) = self.outstanding_requests.remove(&segment_id) {
            cancelled.set(true);
        }
    }
}

/// `OnResultSaved`: notifies the observers when the save succeeded.
fn on_result_saved(
    observers: &[&dyn ModelExecutionSchedulerObserver],
    segment_id: SegmentId,
    success: bool,
) {
    stats::record_model_execution_save_result(segment_id, success);
    if !success {
        stats::record_model_execution_status(
            segment_id,
            /*default_provider=*/ false,
            ModelExecutionStatus::FailedToSaveResultAfterSuccess,
        );
        return;
    }
    for observer in observers {
        observer.on_model_execution_completed(segment_id);
    }
}

impl<'a> ModelExecutionScheduler for ModelExecutionSchedulerImpl<'a> {
    fn on_new_model_info_ready(&mut self, segment_info: &SegmentInfo) {
        debug_assert!(
            validate_segment_info_metadata_and_features(segment_info, self.hasher)
                == ValidationResult::ValidationSuccess
        );

        if !self.should_execute_segment(true, segment_info) {
            // A new model that is not yet valid for execution replaces the
            // current execution, which must run again later.
            self.cancel_outstanding_execution_requests(segment_info.segment_id());
            return;
        }

        self.request_model_execution(segment_info);
    }

    fn request_model_execution_for_eligible_segments(&mut self, expired_only: bool) {
        let database = self.segment_database;
        let segment_ids = self.legacy_output_segment_ids.clone();
        database.get_segment_info_for_segments(
            &segment_ids,
            Box::new(move |all_segments| self.filter_eligible_segments(expired_only, all_segments)),
        );
    }

    fn request_model_execution(&mut self, segment_info: &SegmentInfo) {
        let segment_id = segment_info.segment_id();
        self.cancel_outstanding_execution_requests(segment_id);

        let cancelled = Rc::new(Cell::new(false));
        self.outstanding_requests
            .insert(segment_id, Rc::clone(&cancelled));

        let queue = Rc::clone(&self.completed);
        let queued_info = segment_info.clone();
        let callback: ModelExecutionCallback = Box::new(move |result| {
            if cancelled.get() {
                return;
            }
            queue.borrow_mut().push_back(CompletedExecution {
                segment_info: queued_info,
                result,
            });
        });

        let model_manager = self.model_manager;
        let model_provider =
            model_manager.get_model_provider(segment_id, ModelSource::SERVER_MODEL_SOURCE);
        debug_assert!(model_provider.is_some());

        let request = Box::new(ExecutionRequest {
            segment_id,
            model_source: ModelSource::SERVER_MODEL_SOURCE,
            model_provider,
            callback: Some(callback),
            ..Default::default()
        });
        self.model_executor.execute_model(request);
    }

    fn on_model_execution_completed(
        &mut self,
        segment_info: &SegmentInfo,
        result: Option<Box<ModelExecutionResult>>,
    ) {
        let segment_id = segment_info.segment_id();

        // A missing result counts as a failed execution, so the stored result
        // is deleted.
        let segment_result: Option<PredictionResult> = match result.as_deref() {
            Some(result) if result.status == ModelExecutionStatus::Success => {
                Some(create_prediction_result(
                    &result.scores,
                    segment_info.model_metadata().output_config(),
                    self.clock.now(),
                    segment_info.model_version(),
                ))
            }
            _ => None,
        };

        let observers = self.observers.clone();
        self.segment_database.save_segment_result(
            segment_id,
            ModelSource::SERVER_MODEL_SOURCE,
            segment_result,
            Box::new(move |success| on_result_saved(&observers, segment_id, success)),
        );
    }
}
