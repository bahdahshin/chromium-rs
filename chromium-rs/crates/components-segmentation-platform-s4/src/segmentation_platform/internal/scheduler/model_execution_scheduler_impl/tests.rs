// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `model_execution_scheduler_unittest.cc`. The C++ test fixture's
//! database, signal config, model manager, executor and observers are fakes
//! here, which record their calls. The gmock expectations of each C++ step are
//! checked with the same counts.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    ModelSource, SegmentationModelMetadata,
};
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s1::public::model_provider::{
    ExecutionCallback, ModelProvider, ModelUpdatedCallback, Request, Response,
};
use components_segmentation_platform_s2::internal::platform_options::PlatformOptions;

use super::*;
use crate::segmentation_platform::internal::execution::execution_request::{
    ExecutionRequest, ModelExecutionCallback, ModelExecutionResult,
};
use crate::segmentation_platform::internal::execution::model_executor::ModelExecutor;
use crate::segmentation_platform::internal::execution::model_manager::{
    ModelManager, SegmentationModelUpdatedCallback,
};
use crate::segmentation_platform::internal::scheduler::model_execution_scheduler::ModelExecutionSchedulerObserver;
use crate::system_clock;

const TEST_SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
const TEST_OPTIMIZATION_TARGET_2: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_DUMMY;

/// The 64-bit FNV-1a hash of a name. The C++ test uses `base::HashMetricName`
/// (MD5), which is not in any crate. The hash is only used on both sides of
/// each check, so the test results do not depend on which hash is used.
struct TestHasher;

impl MetricNameHasher for TestHasher {
    fn hash_metric_name(&self, name: &str) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in name.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
}

/// `MockModelExecutionObserver`: records the segment of each notification.
#[derive(Default)]
struct FakeObserver {
    completed: RefCell<Vec<SegmentId>>,
}

impl ModelExecutionSchedulerObserver for FakeObserver {
    fn on_model_execution_completed(&self, segment_id: SegmentId) {
        self.completed.borrow_mut().push(segment_id);
    }
}

/// `MockModelProvider`: a provider that does nothing. The scheduler only uses
/// it as a pointer.
struct FakeModelProvider {
    segment_id: SegmentId,
}

impl ModelProvider for FakeModelProvider {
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
    }

    fn model_available(&self) -> bool {
        false
    }
}

/// `MockModelManager`: records each `GetModelProvider` call.
struct FakeModelManager {
    provider: FakeModelProvider,
    provider_calls: RefCell<Vec<(SegmentId, ModelSource)>>,
}

impl ModelManager for FakeModelManager {
    fn initialize(&mut self) {}

    fn get_model_provider(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
    ) -> Option<&dyn ModelProvider> {
        self.provider_calls
            .borrow_mut()
            .push((segment_id, model_source));
        Some(&self.provider)
    }

    fn set_segmentation_model_updated_callback_for_testing(
        &mut self,
        _model_updated_callback: SegmentationModelUpdatedCallback,
    ) {
    }
}

/// `MockModelExecutor`: records the segment of each `ExecuteModel` call, and
/// keeps each request's callback, so a test can run it.
struct FakeModelExecutor {
    executed: Rc<RefCell<Vec<SegmentId>>>,
    callbacks: Rc<RefCell<Vec<ModelExecutionCallback>>>,
}

impl ModelExecutor for FakeModelExecutor {
    fn execute_model(&mut self, mut request: Box<ExecutionRequest<'_>>) {
        self.executed.borrow_mut().push(request.segment_id);
        if let Some(callback) = request.callback.take() {
            self.callbacks.borrow_mut().push(callback);
        }
    }
}

/// `MockSignalStorageConfig::MeetsSignalCollectionRequirement`. Each call
/// takes the next answer. Once the answers run out it gives `true`, which is
/// the `WillRepeatedly(Return(true))` of the C++ test.
#[derive(Default)]
struct FakeSignalConfig {
    answers: RefCell<VecDeque<bool>>,
    calls: Cell<usize>,
}

impl SignalCollectionRequirement for FakeSignalConfig {
    fn meets_signal_collection_requirement(
        &self,
        _model_metadata: &SegmentationModelMetadata,
        _include_output: bool,
        _hasher: &dyn MetricNameHasher,
    ) -> bool {
        self.calls.set(self.calls.get() + 1);
        self.answers.borrow_mut().pop_front().unwrap_or(true)
    }
}

/// `TestSegmentInfoDatabase`: the segments, keyed by id and model source.
#[derive(Default)]
struct FakeSegmentDb {
    segments: RefCell<Vec<(SegmentId, SegmentInfo)>>,
}

impl FakeSegmentDb {
    /// `FindOrCreateSegment`: gives the segment for `segment_id` and
    /// `model_source`, creating it if needed, and runs `f` on it.
    fn with_segment<R>(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        f: impl FnOnce(&mut SegmentInfo) -> R,
    ) -> R {
        let mut segments = self.segments.borrow_mut();
        let index = match segments
            .iter()
            .position(|(id, info)| *id == segment_id && info.model_source() == model_source)
        {
            Some(index) => index,
            None => {
                let info = SegmentInfo {
                    segment_id: Some(segment_id),
                    model_source: Some(model_source),
                    ..Default::default()
                };
                segments.push((segment_id, info));
                segments.len() - 1
            }
        };
        f(&mut segments[index].1)
    }

    /// The segment for `segment_id` as a server model, created if needed.
    fn server_segment<R>(&self, segment_id: SegmentId, f: impl FnOnce(&mut SegmentInfo) -> R) -> R {
        self.with_segment(segment_id, ModelSource::SERVER_MODEL_SOURCE, f)
    }

    /// A copy of the server segment for `segment_id`.
    fn server_segment_copy(&self, segment_id: SegmentId) -> SegmentInfo {
        self.server_segment(segment_id, |info| info.clone())
    }
}

impl SegmentInfoDatabase for FakeSegmentDb {
    fn get_segment_info_for_segments<'c>(
        &self,
        segment_ids: &BTreeSet<SegmentId>,
        callback: Box<dyn FnOnce(SegmentInfoList) + 'c>,
    ) {
        let result: SegmentInfoList = self
            .segments
            .borrow()
            .iter()
            .filter(|(id, info)| {
                info.model_source() != ModelSource::DEFAULT_MODEL_SOURCE && segment_ids.contains(id)
            })
            .map(|(id, info)| (*id, info.clone()))
            .collect();
        callback(result);
    }

    fn save_segment_result<'c>(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
        result: Option<PredictionResult>,
        callback: Box<dyn FnOnce(bool) + 'c>,
    ) {
        self.with_segment(segment_id, model_source, |info| {
            info.prediction_result = result;
        });
        callback(true);
    }
}

/// The fixtures of the C++ `ModelExecutionSchedulerTest`, without the
/// `TaskEnvironment`, which the synchronous fakes do not need.
struct Fixture {
    clock: TestClock,
    observer1: FakeObserver,
    observer2: FakeObserver,
    signal_config: FakeSignalConfig,
    model_manager: FakeModelManager,
    executed: Rc<RefCell<Vec<SegmentId>>>,
    callbacks: Rc<RefCell<Vec<ModelExecutionCallback>>>,
    segment_database: FakeSegmentDb,
    hasher: TestHasher,
}

impl Fixture {
    fn new() -> Self {
        let clock = TestClock::default();
        clock.set_now(system_clock::now());
        Fixture {
            clock,
            observer1: FakeObserver::default(),
            observer2: FakeObserver::default(),
            signal_config: FakeSignalConfig::default(),
            model_manager: FakeModelManager {
                provider: FakeModelProvider {
                    segment_id: TEST_SEGMENT_ID,
                },
                provider_calls: RefCell::new(Vec::new()),
            },
            executed: Rc::new(RefCell::new(Vec::new())),
            callbacks: Rc::new(RefCell::new(Vec::new())),
            segment_database: FakeSegmentDb::default(),
            hasher: TestHasher,
        }
    }

    /// `ModelExecutionSchedulerTest::SetUp`: the scheduler for the test
    /// segment, with the two observers and `PlatformOptions::CreateDefault()`
    /// (no switches set).
    fn scheduler<'a>(
        &'a self,
        executor: &'a mut FakeModelExecutor,
    ) -> ModelExecutionSchedulerImpl<'a> {
        let observers: Vec<&'a dyn ModelExecutionSchedulerObserver> =
            vec![&self.observer1, &self.observer2];
        let mut segment_ids = BTreeSet::new();
        segment_ids.insert(TEST_SEGMENT_ID);
        ModelExecutionSchedulerImpl::new(
            observers,
            &self.segment_database,
            &self.signal_config,
            &self.model_manager,
            executor,
            segment_ids,
            &self.clock,
            &self.hasher,
            PlatformOptions::new(false, false),
        )
    }

    fn executor(&self) -> FakeModelExecutor {
        FakeModelExecutor {
            executed: Rc::clone(&self.executed),
            callbacks: Rc::clone(&self.callbacks),
        }
    }

    fn executions(&self) -> usize {
        self.executed.borrow().len()
    }

    fn provider_calls(&self) -> usize {
        self.model_manager.provider_calls.borrow().len()
    }
}

/// `IsForTarget`: the executed segments are all `segment_id`.
fn executed_only_for(executed: &[SegmentId], segment_id: SegmentId) -> bool {
    executed.iter().all(|id| *id == segment_id)
}

/// The timestamp of `time`, in microseconds, as the C++ test sets it.
fn timestamp_us(time: Time) -> i64 {
    time.since_origin().in_micros()
}

#[test]
fn on_new_model_info_ready() {
    let fixture = Fixture::new();
    let mut executor = fixture.executor();
    let mut scheduler = fixture.scheduler(&mut executor);

    // The C++ test creates the segment in the database, then reads it back.
    // The scheduler does not read the database here, so a local copy has the
    // same inputs.
    let mut segment_info = SegmentInfo {
        segment_id: Some(TEST_SEGMENT_ID),
        model_source: Some(ModelSource::SERVER_MODEL_SOURCE),
        ..Default::default()
    };
    let metadata = segment_info
        .model_metadata
        .get_or_insert_with(Default::default);
    metadata.result_time_to_live = Some(1);
    metadata.time_unit = Some(TimeUnit::DAY);

    // If the metadata DOES NOT meet the signal requirement, we SHOULD NOT try to
    // execute the model.
    fixture.signal_config.answers.borrow_mut().push_back(false);
    scheduler.on_new_model_info_ready(&segment_info);
    assert_eq!(fixture.executions(), 0);
    assert_eq!(fixture.signal_config.calls.get(), 1);

    // If the metadata DOES meet the signal requirement, and we have no old
    // PredictionResult we SHOULD try to execute the model.
    fixture.signal_config.answers.borrow_mut().push_back(true);
    scheduler.on_new_model_info_ready(&segment_info);
    assert_eq!(fixture.provider_calls(), 1);
    assert_eq!(
        fixture.model_manager.provider_calls.borrow()[0],
        (TEST_SEGMENT_ID, ModelSource::SERVER_MODEL_SOURCE)
    );
    assert_eq!(fixture.executions(), 1);
    assert!(executed_only_for(
        &fixture.executed.borrow(),
        TEST_SEGMENT_ID
    ));

    // If we just got a new result, we SHOULD NOT try to execute the model.
    let now = fixture.clock.now();
    let prediction_result = segment_info
        .prediction_result
        .get_or_insert_with(Default::default);
    prediction_result.result.push(0.9);
    prediction_result.timestamp_us = Some(timestamp_us(now));
    // The C++ test sets this to `WillRepeatedly(true)`: the default answer.
    scheduler.on_new_model_info_ready(&segment_info);
    assert_eq!(fixture.executions(), 1);

    // If we have a non-fresh, but not expired result, we SHOULD NOT try to
    // execute the model.
    let not_expired_timestamp = now - TimeDelta::from_days(1) + TimeDelta::from_hours(1);
    let prediction_result = segment_info
        .prediction_result
        .get_or_insert_with(Default::default);
    prediction_result.result.push(0.9);
    prediction_result.timestamp_us = Some(timestamp_us(not_expired_timestamp));
    scheduler.on_new_model_info_ready(&segment_info);
    assert_eq!(fixture.executions(), 1);

    // If we have an expired result, we SHOULD try to execute the model.
    let just_expired_timestamp = now - TimeDelta::from_days(1) - TimeDelta::from_hours(1);
    let prediction_result = segment_info
        .prediction_result
        .get_or_insert_with(Default::default);
    prediction_result.result.push(0.9);
    prediction_result.timestamp_us = Some(timestamp_us(just_expired_timestamp));
    scheduler.on_new_model_info_ready(&segment_info);
    assert_eq!(fixture.provider_calls(), 2);
    assert_eq!(fixture.executions(), 2);
    assert!(executed_only_for(
        &fixture.executed.borrow(),
        TEST_SEGMENT_ID
    ));
}

#[test]
fn request_model_execution_for_eligible_segments() {
    let fixture = Fixture::new();
    let mut executor = fixture.executor();
    let mut scheduler = fixture.scheduler(&mut executor);

    fixture
        .segment_database
        .server_segment(TEST_SEGMENT_ID, |_| ());
    fixture
        .segment_database
        .server_segment(TEST_OPTIMIZATION_TARGET_2, |_| ());

    // The C++ test has no case where the signal collection returns false, so
    // the signal config answers true for every call.
    scheduler.request_model_execution_for_eligible_segments(true);
    assert_eq!(fixture.provider_calls(), 1);
    assert_eq!(fixture.executions(), 1);
    assert!(executed_only_for(
        &fixture.executed.borrow(),
        TEST_SEGMENT_ID
    ));

    fixture
        .segment_database
        .server_segment(TEST_SEGMENT_ID, |info| {
            let metadata = info.model_metadata.get_or_insert_with(Default::default);
            metadata.result_time_to_live = Some(1);
            metadata.time_unit = Some(TimeUnit::DAY);
        });

    // If we just got a new result, we SHOULD NOT try to execute the model.
    let now = fixture.clock.now();
    fixture
        .segment_database
        .server_segment(TEST_SEGMENT_ID, |info| {
            let prediction_result = info.prediction_result.get_or_insert_with(Default::default);
            prediction_result.result.push(0.9);
            prediction_result.timestamp_us = Some(timestamp_us(now));
        });
    scheduler.request_model_execution_for_eligible_segments(true);
    assert_eq!(fixture.executions(), 1);

    // If we have an expired result, we SHOULD try to execute the model.
    let just_expired_timestamp = now - TimeDelta::from_days(1) - TimeDelta::from_hours(1);
    fixture
        .segment_database
        .server_segment(TEST_SEGMENT_ID, |info| {
            let prediction_result = info.prediction_result.get_or_insert_with(Default::default);
            prediction_result.timestamp_us = Some(timestamp_us(just_expired_timestamp));
        });
    scheduler.request_model_execution_for_eligible_segments(true);
    assert_eq!(fixture.provider_calls(), 2);
    assert_eq!(fixture.executions(), 2);
    assert!(executed_only_for(
        &fixture.executed.borrow(),
        TEST_SEGMENT_ID
    ));
}

#[test]
fn on_model_execution_completed() {
    let fixture = Fixture::new();
    let mut executor = fixture.executor();
    let mut scheduler = fixture.scheduler(&mut executor);

    let segment_info = fixture
        .segment_database
        .server_segment_copy(TEST_SEGMENT_ID);

    // The C++ test has no case of a model failure.
    // `ModelProvider::Response(1, score)`: one score.
    let score: f32 = 0.4;
    let inputs: Request = Vec::new();
    let scores: Response = vec![score];
    scheduler.on_model_execution_completed(
        &segment_info,
        Some(Box::new(ModelExecutionResult::new(&inputs, &scores))),
    );

    // The observers are each notified once.
    assert_eq!(*fixture.observer1.completed.borrow(), vec![TEST_SEGMENT_ID]);
    assert_eq!(*fixture.observer2.completed.borrow(), vec![TEST_SEGMENT_ID]);

    // Verify that the results are written to the DB.
    let saved = fixture
        .segment_database
        .server_segment(TEST_SEGMENT_ID, |info| info.prediction_result.clone());
    let saved = saved.expect("the result is saved");
    assert_eq!(saved.result, vec![score]);
}

#[test]
fn queued_execution_runs_its_completion_once_its_callback_ran() {
    // Not in the C++ test: the executor here keeps the callback, and the
    // scheduler handles the result when `run_completed_executions` runs.
    let fixture = Fixture::new();
    let mut executor = fixture.executor();
    let mut scheduler = fixture.scheduler(&mut executor);

    fixture
        .segment_database
        .server_segment(TEST_SEGMENT_ID, |_| ());
    scheduler.request_model_execution_for_eligible_segments(false);
    assert_eq!(fixture.executions(), 1);

    let callback = fixture.callbacks.borrow_mut().pop().expect("one callback");
    let inputs: Request = Vec::new();
    let scores: Response = vec![0.25];
    callback(Some(Box::new(ModelExecutionResult::new(&inputs, &scores))));
    assert!(fixture.observer1.completed.borrow().is_empty());

    scheduler.run_completed_executions();
    assert_eq!(*fixture.observer1.completed.borrow(), vec![TEST_SEGMENT_ID]);
    assert_eq!(*fixture.observer2.completed.borrow(), vec![TEST_SEGMENT_ID]);
    let saved = fixture
        .segment_database
        .server_segment(TEST_SEGMENT_ID, |info| info.prediction_result.clone());
    assert_eq!(saved.map(|result| result.result), Some(vec![0.25]));
}

#[test]
fn cancelled_execution_does_not_queue_its_completion() {
    // Not in the C++ test: a new request for the same segment cancels the
    // earlier one, as `CancelableOnceCallback` does.
    let fixture = Fixture::new();
    let mut executor = fixture.executor();
    let mut scheduler = fixture.scheduler(&mut executor);

    fixture
        .segment_database
        .server_segment(TEST_SEGMENT_ID, |_| ());
    let segment_info = fixture
        .segment_database
        .server_segment_copy(TEST_SEGMENT_ID);
    scheduler.request_model_execution(&segment_info);
    scheduler.request_model_execution(&segment_info);
    assert_eq!(fixture.executions(), 2);

    let callbacks: Vec<ModelExecutionCallback> = fixture.callbacks.borrow_mut().drain(..).collect();
    let mut callbacks = callbacks.into_iter();
    let first = callbacks.next().expect("first callback");
    let second = callbacks.next().expect("second callback");

    first(Some(Box::new(ModelExecutionResult::with_status(
        ModelExecutionStatus::Success,
    ))));
    second(Some(Box::new(ModelExecutionResult::with_status(
        ModelExecutionStatus::Success,
    ))));
    scheduler.run_completed_executions();

    // Only the second request reached the observers.
    assert_eq!(*fixture.observer1.completed.borrow(), vec![TEST_SEGMENT_ID]);
}
