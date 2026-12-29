// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `model_handler_unittest.cc`.
//!
//! The C++ tests use `TestModelHandler`, `TestModelExecutor` and
//! `ModelObserverTracker`. Here the same behaviour is written as small fakes
//! in this module: the executor returns its inputs, and the provider records the
//! calls that the handler makes to it. The task environment is a [`TaskQueue`]
//! that the fixture runs until it is idle.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::LazyLock;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_proto::components::optimization_guide::proto::common_types::Any;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use chromium_proto::wire::{self, Message};
use components_optimization_guide_s2::model_info::ModelInfo;
use components_optimization_guide_s4::model_executor::ModelExecutor;
use components_optimization_guide_s5::delivery::optimization_guide_model_provider::{
    ModelObserverHandle, OptimizationGuideModelProvider,
};
use components_optimization_guide_s6::optimization_guide_util::MessageTypeName;

use super::ModelHandler;
use crate::cancelable_task_tracker::CancelableTaskTracker;

const PAINFUL_PAGE_LOAD: OptimizationTarget =
    OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD;
const LANGUAGE_DETECTION: OptimizationTarget =
    OptimizationTarget::OPTIMIZATION_TARGET_LANGUAGE_DETECTION;

const EXECUTION_LATENCY: &str =
    "OptimizationGuide.ModelExecutor.TaskExecutionLatency.PainfulPageLoad";
const HANDLER_CREATED: &str = "OptimizationGuide.ModelHandler.HandlerCreated.PainfulPageLoad";
const HANDLER_CREATED_TO_MODEL_AVAILABLE: &str =
    "OptimizationGuide.ModelHandler.HandlerCreatedToModelAvailable.PainfulPageLoad";

/// The file of the test model. The executor does not read it.
const MODEL_FILE: &str = "simple_test.tflite";

/// A message with the one field of `optimization_guide.proto.Duration` that the
/// tests use. The C++ tests use the generated `proto::Duration`. A message of
/// another crate cannot get the `MessageTypeName` impl here, so the test has its
/// own message with the same field number and type.
#[derive(Clone, Debug, Default, PartialEq)]
struct TestDuration {
    seconds: Option<i64>,
    unknown_fields: Vec<u8>,
}

impl Message for TestDuration {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Int64>(
                &mut self.seconds,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Int64>(w, 1, &self.seconds);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<TestDuration> = LazyLock::new(TestDuration::default);
        &DEFAULT
    }
}

impl MessageTypeName for TestDuration {
    fn type_name() -> &'static str {
        "com.foo.Duration"
    }
}

/// `ModelObserverTracker`: records the registrations for the Painful Page Load
/// target.
#[derive(Default)]
struct ModelObserverTracker {
    add_observer_called: Cell<bool>,
    remove_observer_called: Cell<bool>,
}

impl OptimizationGuideModelProvider for ModelObserverTracker {
    type SchedulingParams = ();

    fn add_observer_for_optimization_target_model(
        &self,
        optimization_target: OptimizationTarget,
        model_metadata: Option<&Any>,
        _model_task_runner: TaskQueue,
        _observer: ModelObserverHandle,
    ) {
        // Make sure we send what is expected based on the TestModelHandler ctor.
        if optimization_target != PAINFUL_PAGE_LOAD {
            return;
        }
        if model_metadata.is_some() {
            return;
        }
        self.add_observer_called.set(true);
    }

    fn remove_observer_for_optimization_target_model(
        &self,
        optimization_target: OptimizationTarget,
        _observer: &ModelObserverHandle,
    ) {
        if optimization_target != PAINFUL_PAGE_LOAD {
            return;
        }
        self.remove_observer_called.set(true);
    }
}

/// `TestModelExecutor`: an executor whose output is its input.
struct TestModelExecutor;

impl ModelExecutor<Vec<f32>, Vec<f32>> for TestModelExecutor {
    fn initialize_and_move_to_execution_thread(
        &mut self,
        _model_inference_timeout: Option<TimeDelta>,
        _optimization_target: OptimizationTarget,
        _model_loading_task_runner: TaskQueue,
        _execution_task_runner: TaskQueue,
        _reply_task_runner: TaskQueue,
    ) {
    }

    fn update_model_file(&mut self, _file_path: Option<&PathBuf>) {}

    fn unload_model(&mut self) {}

    fn set_should_unload_model_on_complete(&mut self, _should_auto_unload: bool) {}

    fn set_should_preload_model(&mut self, _should_preload_model: bool) {}

    fn send_for_execution(
        &mut self,
        callback_on_complete: Box<dyn FnOnce(Option<Vec<f32>>)>,
        _start_time: TimeTicks,
        input: Vec<f32>,
    ) {
        callback_on_complete(Some(input));
    }

    fn send_for_batch_execution(
        &mut self,
        callback_on_complete: Box<dyn FnOnce(Vec<Option<Vec<f32>>>)>,
        _start_time: TimeTicks,
        inputs: &[Vec<f32>],
    ) {
        callback_on_complete(inputs.iter().cloned().map(Some).collect());
    }

    fn send_for_batch_execution_sync(&mut self, inputs: &[Vec<f32>]) -> Vec<Option<Vec<f32>>> {
        inputs.iter().cloned().map(Some).collect()
    }
}

type TestHandler = ModelHandler<ModelObserverTracker, Vec<f32>, Vec<f32>>;

/// The fixture of `ModelHandlerTest`.
struct Fixture {
    /// The model task queue, which is also the reply queue.
    queue: TaskQueue,
    tracker: Rc<ModelObserverTracker>,
    histograms: Histograms,
    model_handler: Option<TestHandler>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            tracker: Rc::new(ModelObserverTracker::default()),
            histograms: Histograms::default(),
            model_handler: None,
        }
    }

    /// `CreateModelHandler`: replaces the handler with a new one.
    fn create_model_handler(&mut self) {
        self.model_handler = None;
        self.model_handler = Some(TestHandler::new(
            Rc::clone(&self.tracker),
            self.queue.clone(),
            Box::new(TestModelExecutor),
            None,
            PAINFUL_PAGE_LOAD,
            None,
            None,
            self.queue.clone(),
            None,
            self.histograms.clone(),
        ));
    }

    /// `ResetModelHandler`: destroys the handler, then runs the queue.
    fn reset_model_handler(&mut self) {
        self.model_handler = None;
        self.run_until_idle();
    }

    fn model_handler(&self) -> &TestHandler {
        self.model_handler
            .as_ref()
            .expect("the handler was created")
    }

    fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }

    /// `PushModelFileToModelExecutor`: the handler gets a model with `metadata`.
    fn push_model_file(&self, optimization_target: OptimizationTarget, metadata: Option<Any>) {
        let model_info = ModelInfo {
            model_file_path: PathBuf::from(MODEL_FILE),
            additional_files: Vec::new(),
            version: 0,
            model_metadata: metadata,
        };
        self.model_handler()
            .on_model_updated(optimization_target, Some(&model_info));
        self.run_until_idle();
    }
}

/// The `Any` of a `Duration` with `seconds`, with the type URL of the C++ test.
fn duration_metadata(seconds: i64) -> Any {
    Any {
        type_url: Some("type.googleapis.com/com.foo.Duration".to_owned()),
        value: Some(
            TestDuration {
                seconds: Some(seconds),
                unknown_fields: Vec::new(),
            }
            .encode(),
        ),
        unknown_fields: Vec::new(),
    }
}

/// `ExpectUniqueSample`: the histogram has exactly one sample, with this value.
fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64) {
    assert_eq!(histograms.samples(name), vec![sample]);
}

/// `ExpectTotalCount`.
fn expect_total_count(histograms: &Histograms, name: &str, count: usize) {
    assert_eq!(histograms.total(name), count);
}

#[test]
fn observer_is_attached_correctly() {
    let mut fixture = Fixture::new();

    fixture.create_model_handler();
    assert!(fixture.tracker.add_observer_called.get());

    fixture.reset_model_handler();
    assert!(fixture.tracker.remove_observer_called.get());

    expect_unique_sample(&fixture.histograms, HANDLER_CREATED, 1);
}

#[test]
fn model_file_updated_wrong_target() {
    let mut fixture = Fixture::new();

    fixture.create_model_handler();

    fixture.push_model_file(LANGUAGE_DETECTION, None);

    assert!(!fixture.model_handler().model_available());

    expect_unique_sample(&fixture.histograms, HANDLER_CREATED, 1);
    expect_total_count(&fixture.histograms, HANDLER_CREATED_TO_MODEL_AVAILABLE, 0);
}

#[test]
fn parsed_supported_features_for_loaded_model_no_metadata() {
    let mut fixture = Fixture::new();

    fixture.create_model_handler();

    fixture.push_model_file(PAINFUL_PAGE_LOAD, None);
    assert!(fixture.model_handler().model_available());
    assert!(fixture.model_handler().get_model_info().is_some());

    assert!(fixture
        .model_handler()
        .parsed_supported_features_for_loaded_model::<TestDuration>()
        .is_none());

    expect_unique_sample(&fixture.histograms, HANDLER_CREATED, 1);
    expect_total_count(&fixture.histograms, HANDLER_CREATED_TO_MODEL_AVAILABLE, 1);
}

#[test]
fn multiple_model_updates_only_records_metric_once() {
    let mut fixture = Fixture::new();

    fixture.create_model_handler();

    fixture.push_model_file(PAINFUL_PAGE_LOAD, None);
    fixture.push_model_file(PAINFUL_PAGE_LOAD, None);

    expect_unique_sample(&fixture.histograms, HANDLER_CREATED, 1);
    expect_total_count(&fixture.histograms, HANDLER_CREATED_TO_MODEL_AVAILABLE, 1);
}

#[test]
fn parsed_supported_features_for_loaded_model_with_metadata() {
    let mut fixture = Fixture::new();

    fixture.create_model_handler();

    fixture.push_model_file(PAINFUL_PAGE_LOAD, Some(duration_metadata(123)));
    assert!(fixture.model_handler().model_available());

    let supported_features_for_loaded_model = fixture
        .model_handler()
        .parsed_supported_features_for_loaded_model::<TestDuration>();
    let supported_features_for_loaded_model =
        supported_features_for_loaded_model.expect("the metadata parses");
    assert_eq!(supported_features_for_loaded_model.seconds, Some(123));
    assert!(fixture.model_handler().get_model_info().is_some());
}

#[test]
fn execute() {
    let mut fixture = Fixture::new();
    fixture.create_model_handler();

    let output = Rc::new(RefCell::new(None));
    let output_out = Rc::clone(&output);
    fixture.model_handler().execute_model_with_input(
        Box::new(move |output: Option<Vec<f32>>| *output_out.borrow_mut() = Some(output)),
        vec![1.0],
    );
    fixture.run_until_idle();

    let output = output.borrow().clone().expect("the callback ran");
    assert_eq!(output, Some(vec![1.0]));

    expect_total_count(&fixture.histograms, EXECUTION_LATENCY, 1);
}

#[test]
fn execute_with_cancelable_task_tracker() {
    let mut fixture = Fixture::new();
    fixture.create_model_handler();

    let tracker = CancelableTaskTracker::default();
    let output = Rc::new(RefCell::new(None));
    let output_out = Rc::clone(&output);
    fixture.model_handler().execute_model_with_input_tracked(
        &tracker,
        Box::new(move |output: Option<Vec<f32>>| *output_out.borrow_mut() = Some(output)),
        vec![1.0],
    );
    fixture.run_until_idle();

    let output = output.borrow().clone().expect("the callback ran");
    assert_eq!(output, Some(vec![1.0]));

    expect_total_count(&fixture.histograms, EXECUTION_LATENCY, 1);
}

#[test]
fn execute_with_cancelable_task_tracker_canceled() {
    let mut fixture = Fixture::new();
    fixture.create_model_handler();

    let tracker = CancelableTaskTracker::default();
    let task_completed = Rc::new(Cell::new(false));
    let task_completed_out = Rc::clone(&task_completed);
    fixture.model_handler().execute_model_with_input_tracked(
        &tracker,
        Box::new(move |_output: Option<Vec<f32>>| task_completed_out.set(true)),
        vec![1.0],
    );
    tracker.try_cancel_all();
    fixture.run_until_idle();

    assert!(!task_completed.get());
    expect_total_count(&fixture.histograms, EXECUTION_LATENCY, 0);
}

#[test]
fn batch_execute_model_with_input_sync() {
    let mut fixture = Fixture::new();
    fixture.create_model_handler();

    let input = vec![1.0];
    let batch_outputs = fixture
        .model_handler()
        .batch_execute_model_with_input_sync(&[input.clone(), input]);
    assert_eq!(batch_outputs, vec![Some(vec![1.0]), Some(vec![1.0])]);

    expect_total_count(&fixture.histograms, EXECUTION_LATENCY, 1);
}

#[test]
fn add_on_model_updated_callback_runs_immediately() {
    let mut fixture = Fixture::new();
    fixture.create_model_handler();

    fixture.push_model_file(PAINFUL_PAGE_LOAD, Some(duration_metadata(123)));
    assert!(fixture.model_handler().model_available());

    let callback_run = Rc::new(Cell::new(false));
    let callback_run_out = Rc::clone(&callback_run);
    fixture
        .model_handler()
        .add_on_model_updated_callback(Box::new(move || callback_run_out.set(true)));

    assert!(callback_run.get());
}

#[test]
fn add_on_model_updated_callback_runs_on_update() {
    let mut fixture = Fixture::new();
    fixture.create_model_handler();

    let callback_run = Rc::new(Cell::new(false));
    let callback_run_out = Rc::clone(&callback_run);
    fixture
        .model_handler()
        .add_on_model_updated_callback(Box::new(move || callback_run_out.set(true)));
    assert!(!callback_run.get());

    fixture.push_model_file(PAINFUL_PAGE_LOAD, Some(duration_metadata(123)));
    assert!(fixture.model_handler().model_available());

    assert!(callback_run.get());
}

#[test]
fn add_on_model_updated_callback_never_run() {
    let mut fixture = Fixture::new();
    fixture.create_model_handler();

    let callback_run = Rc::new(Cell::new(false));
    let callback_run_out = Rc::clone(&callback_run);
    fixture
        .model_handler()
        .add_on_model_updated_callback(Box::new(move || callback_run_out.set(true)));
    assert!(!callback_run.get());

    // Resets model_handler.
    fixture.create_model_handler();

    assert!(!callback_run.get());
}
