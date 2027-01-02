// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/power/ml/smart_dim/download_worker.{h,cc}`.
//!
//! The worker loads the smart dim component: the metadata (JSON), the
//! preprocessor config (a protocol buffer) and the model (a FlatBuffer). It then
//! asks the machine learning service for the model and a graph executor.
//!
//! The protocol buffer is read by [`PreprocessorConfigParser`], since
//! `ExamplePreprocessorConfig` has no wire decoder here. The ML service is
//! [`MachineLearningService`], and the UI task runner is [`UiTaskPoster`].
//! The C++ `base::Unretained(this)` callbacks hold a `Weak` to the worker, so a
//! reply after the worker is gone does nothing.
//!
//! The Mojo remotes of the model and of the executor are the boxed traits
//! [`Model`] and [`GraphExecutor`]. The C++ `SmartDimWorkerBase` holds these
//! remotes; this file holds them directly.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chrome_browser_s13::smart_dim_metrics::{log_load_component_event, LoadComponentEvent};
use chrome_browser_s23::smart_dim_ml_agent_util::parse_meta_info_from_json_object;
use chromium_base::metrics::Histograms;
use chromium_base::value::Value;

use crate::example_preprocessing::ExamplePreprocessorConfig;

/// `ComponentFileContents`: the metadata JSON, the preprocessor proto and the
/// model FlatBuffer. All are bytes.
pub type ComponentFileContents = (Vec<u8>, Vec<u8>, Vec<u8>);

/// `chromeos::machine_learning::mojom::LoadModelResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadModelResult {
    Ok,
    ModelSpecError,
    LoadModelError,
    FeatureNotSupportedError,
    LanguageNotSupportedError,
}

/// `chromeos::machine_learning::mojom::CreateGraphExecutorResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateGraphExecutorResult {
    Ok,
    ModelInterpretationError,
    MemoryAllocationError,
    NnapiUnavailable,
    NnapiUseError,
    GpuUnavailable,
    GpuUseError,
    DelegateConfigError,
    NotFullyDelegable,
}

/// The `ExamplePreprocessorConfig` parser: the `ParseFromString` of the proto.
pub trait PreprocessorConfigParser {
    /// Returns `None` if the bytes are not a valid config.
    fn parse_from_string(&self, bytes: &[u8]) -> Option<ExamplePreprocessorConfig>;
}

/// The Mojo remote of `Model`, as this file uses it.
pub trait Model {
    /// `CreateGraphExecutor`. Returns the remote of the executor.
    fn create_graph_executor(
        &self,
        on_result: Box<dyn FnOnce(CreateGraphExecutorResult)>,
    ) -> Box<dyn GraphExecutor>;
}

/// The Mojo remote of `GraphExecutor`, as this file uses it.
pub trait GraphExecutor {
    /// `set_disconnect_handler`.
    fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce()>);
}

/// `ServiceConnection::GetMachineLearningService()`, as this file uses it.
pub trait MachineLearningService {
    /// `LoadFlatBufferModel`. Returns the remote of the model.
    fn load_flat_buffer_model(
        &self,
        model_flatbuffer: Vec<u8>,
        inputs: &BTreeMap<String, i32>,
        outputs: &BTreeMap<String, i32>,
        metrics_model_name: &str,
        on_result: Box<dyn FnOnce(LoadModelResult)>,
    ) -> Box<dyn Model>;
}

/// Posts a task to the UI thread.
pub trait UiTaskPoster {
    fn post(&self, task: Box<dyn FnOnce()>);
}

/// The Mojo remotes of the model and of the executor, which the worker holds.
type Connections = (Option<Box<dyn Model>>, Option<Box<dyn GraphExecutor>>);

/// Loads the smart dim model and makes a graph executor for it.
pub struct DownloadWorker {
    histograms: Histograms,
    preprocessor_config: Option<ExamplePreprocessorConfig>,
    model: Option<Box<dyn Model>>,
    executor: Option<Box<dyn GraphExecutor>>,
    /// The model score above which the screen dim is recommended.
    dim_threshold: f64,
    /// The expected feature size.
    expected_feature_size: usize,
    inputs: BTreeMap<String, i32>,
    outputs: BTreeMap<String, i32>,
    metrics_model_name: String,
    /// Called once when the model and the executor are ready.
    on_ready_for_test: Option<Box<dyn FnOnce()>>,
    weak_self: Weak<RefCell<Self>>,
}

impl DownloadWorker {
    /// The constructor. The model name is empty until the component is loaded.
    pub fn new(histograms: Histograms) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                histograms,
                preprocessor_config: None,
                model: None,
                executor: None,
                dim_threshold: 0.0,
                expected_feature_size: 0,
                inputs: BTreeMap::new(),
                outputs: BTreeMap::new(),
                metrics_model_name: String::new(),
                on_ready_for_test: None,
                weak_self: weak.clone(),
            })
        })
    }

    /// `GetPreprocessorConfig()`.
    pub fn get_preprocessor_config(&self) -> Option<&ExamplePreprocessorConfig> {
        self.preprocessor_config.as_ref()
    }

    /// `GetExecutor()`: `None` if the executor is not bound.
    pub fn get_executor(&self) -> Option<&dyn GraphExecutor> {
        self.executor.as_deref()
    }

    /// `LoadModelCallback`.
    pub fn load_model_callback(&self, result: LoadModelResult) {
        if result != LoadModelResult::Ok {
            log_load_component_event(&self.histograms, LoadComponentEvent::LoadModelError);
        }
    }

    /// `CreateGraphExecutorCallback`.
    pub fn create_graph_executor_callback(&self, result: CreateGraphExecutorResult) {
        if result != CreateGraphExecutorResult::Ok {
            log_load_component_event(
                &self.histograms,
                LoadComponentEvent::CreateGraphExecutorError,
            );
        } else {
            log_load_component_event(&self.histograms, LoadComponentEvent::Success);
        }
    }

    /// `IsReady()`: the config, the model and the executor are there, the
    /// expected feature size is positive and the model name is not empty.
    pub fn is_ready(&self) -> bool {
        self.preprocessor_config.is_some()
            && self.model.is_some()
            && self.executor.is_some()
            && self.expected_feature_size > 0
            && !self.metrics_model_name.is_empty()
    }

    /// `InitializeFromComponent`. Reads the config and the metadata, then posts
    /// the loading of the model to the UI thread. Returns without loading if
    /// the config or the metadata is not valid.
    pub fn initialize_from_component(
        this: &Rc<RefCell<Self>>,
        contents: ComponentFileContents,
        parser: &dyn PreprocessorConfigParser,
        ml_service: Rc<dyn MachineLearningService>,
        poster: &dyn UiTaskPoster,
    ) {
        let (metadata_json, preprocessor_proto, model_flatbuffer) = contents;
        let histograms = this.borrow().histograms.clone();
        match parser.parse_from_string(&preprocessor_proto) {
            Some(config) => this.borrow_mut().preprocessor_config = Some(config),
            None => {
                log_load_component_event(&histograms, LoadComponentEvent::LoadPreprocessorError);
                this.borrow_mut().preprocessor_config = None;
                return;
            }
        }

        // The metadata contains what is needed to make the model spec, and some
        // optional values.
        // The JSON must be UTF-8. Bytes that are not UTF-8 are a parse error.
        let root = std::str::from_utf8(&metadata_json)
            .ok()
            .and_then(Value::from_json);
        let meta_info = root
            .as_ref()
            .filter(|root| root.as_dict().is_some())
            .and_then(parse_meta_info_from_json_object);
        match meta_info {
            Some(meta_info) => {
                let mut worker = this.borrow_mut();
                worker.metrics_model_name = meta_info.metrics_model_name;
                worker.dim_threshold = meta_info.dim_threshold;
                worker.expected_feature_size = meta_info.expected_feature_size;
                worker.inputs = meta_info.inputs;
                worker.outputs = meta_info.outputs;
            }
            None => {
                log_load_component_event(&histograms, LoadComponentEvent::LoadMetadataError);
                return;
            }
        }

        let weak = Rc::downgrade(this);
        poster.post(Box::new(move || {
            if let Some(worker) = weak.upgrade() {
                Self::load_model_and_create_graph_executor(
                    &worker,
                    model_flatbuffer,
                    ml_service.as_ref(),
                );
            }
        }));
    }

    /// `SetOnReadyForTest`.
    pub fn set_on_ready_for_test(&mut self, on_ready: Box<dyn FnOnce()>) {
        self.on_ready_for_test = Some(on_ready);
    }

    /// `LoadModelAndCreateGraphExecutor`.
    ///
    /// # Panics
    ///
    /// Panics if the model or the executor is already bound, as the C++ CHECK
    /// does.
    fn load_model_and_create_graph_executor(
        this: &Rc<RefCell<Self>>,
        model_flatbuffer: Vec<u8>,
        ml_service: &dyn MachineLearningService,
    ) {
        {
            let worker = this.borrow();
            assert!(
                worker.model.is_none() && worker.executor.is_none(),
                "the model is already loaded"
            );
        }
        let weak = Rc::downgrade(this);
        let (inputs, outputs, name) = {
            let worker = this.borrow();
            (
                worker.inputs.clone(),
                worker.outputs.clone(),
                worker.metrics_model_name.clone(),
            )
        };
        let load_weak = weak.clone();
        let model = ml_service.load_flat_buffer_model(
            model_flatbuffer,
            &inputs,
            &outputs,
            &name,
            Box::new(move |result| {
                if let Some(worker) = load_weak.upgrade() {
                    worker.borrow().load_model_callback(result);
                }
            }),
        );
        let create_weak = weak.clone();
        let mut executor = model.create_graph_executor(Box::new(move |result| {
            if let Some(worker) = create_weak.upgrade() {
                worker.borrow().create_graph_executor_callback(result);
            }
        }));
        let disconnect_weak = weak;
        executor.set_disconnect_handler(Box::new(move || {
            if let Some(worker) = disconnect_weak.upgrade() {
                // The remotes are dropped after the borrow ends: their drop may
                // call back into the worker.
                let (model, executor) = worker.borrow_mut().take_connections();
                drop(executor);
                drop(model);
            }
        }));
        let on_ready = {
            let mut worker = this.borrow_mut();
            worker.model = Some(model);
            worker.executor = Some(executor);
            worker.on_ready_for_test.take()
        };
        // The callback runs without a borrow, as it may use the worker.
        if let Some(on_ready) = on_ready {
            on_ready();
        }
    }

    /// The first half of `OnConnectionError`: takes the connections to the ML
    /// service out of the worker. The caller drops them, executor first, as the
    /// C++ does, after it has ended its borrow.
    fn take_connections(&mut self) -> Connections {
        let executor = self.executor.take();
        let model = self.model.take();
        (model, executor)
    }

    /// The weak handle of the worker, for callbacks.
    pub fn get_weak_self(&self) -> Weak<RefCell<Self>> {
        self.weak_self.clone()
    }
}
