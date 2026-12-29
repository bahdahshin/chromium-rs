// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/inference/model_handler.h`.
//!
//! `ModelHandler` owns and runs one model executor. The C++ template takes the
//! output and input types as parameters, and so does this one. The executor is
//! a `Box<dyn ModelExecutor<O, I>>`, which the handler keeps in an `Rc`. The
//! model task queue gets the other reference, and the executor is dropped there
//! when the handler is dropped, as `DeleteSoon` does in C++.
//!
//! The model provider is an `Rc<P>`. The handler is not an observer itself:
//! the provider holds an observer that refers to the handler's shared state
//! through a `Weak`, so the provider does not keep the handler alive.
//!
//! The C++ `ModelExecutor` runs its callbacks on the reply task runner. Here
//! the reply of each execution is posted to the reply task queue in the same
//! way, so a callback never runs while the executor is borrowed.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_proto::components::optimization_guide::proto::common_types::Any;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use chromium_proto::wire::Message;
use components_optimization_guide_s2::model_info::ModelInfo;
use components_optimization_guide_s2::model_util::get_string_name_for_optimization_target;
use components_optimization_guide_s2::optimization_target_model_observer::OptimizationTargetModelObserver;
use components_optimization_guide_s4::model_executor::ModelExecutor;
use components_optimization_guide_s5::delivery::optimization_guide_model_provider::{
    ModelObserverHandle, OptimizationGuideModelProvider,
};
use components_optimization_guide_s6::optimization_guide_util::{
    parsed_any_metadata, MessageTypeName,
};

use crate::cancelable_task_tracker::CancelableTaskTracker;
use crate::prediction_model_fetch_timer::DefaultClock;

/// `base::TimeTicks::Now()`: the monotonic time of the system clock.
fn now_ticks() -> TimeTicks {
    DefaultClock.now_ticks()
}

/// `ModelHandler::ExecutionCallback`: receives the output, or `None` when the
/// model does not produce one.
pub type ExecutionCallback<OutputType> = Box<dyn FnOnce(Option<OutputType>)>;

/// `ModelHandler::BatchExecutionCallback`: receives one output for each input,
/// in the order of the inputs.
pub type BatchExecutionCallback<OutputType> = Box<dyn FnOnce(Vec<Option<OutputType>>)>;

/// The executor, which the handler owns. The model task queue uses it through
/// a `Weak`.
type ExecutorHandle<O, I> = Rc<RefCell<Box<dyn ModelExecutor<O, I>>>>;

/// `RecordTaskExecutionLatency`: the time that a model execution took.
fn record_task_execution_latency(
    histograms: &Histograms,
    optimization_target: OptimizationTarget,
    execution_time: TimeDelta,
) {
    histograms.record(
        &format!(
            "OptimizationGuide.ModelExecutor.TaskExecutionLatency.{}",
            get_string_name_for_optimization_target(optimization_target)
        ),
        execution_time.in_millis(),
    );
}

/// The state that the handler and its observer share. The observer refers to it
/// through a `Weak`. Its fields are borrowed only for a moment, so a callback
/// that the handler runs may use the handler.
struct Shared<O, I> {
    optimization_target: OptimizationTarget,
    model_task_runner: TaskQueue,
    reply_task_runner: TaskQueue,
    model_executor: Weak<RefCell<Box<dyn ModelExecutor<O, I>>>>,
    histograms: Histograms,
    /// `handler_created_time_`: set when the handler is created. It is taken
    /// by the first model update.
    handler_created_time: Cell<Option<TimeTicks>>,
    /// `model_info_`.
    model_info: RefCell<Option<ModelInfo>>,
    /// `model_available_`.
    model_available: Cell<bool>,
    /// `on_model_updated_callbacks_`.
    on_model_updated_callbacks: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl<O: 'static, I: 'static> Shared<O, I> {
    /// `OnModelUpdated`, for the models of the target of this handler.
    fn on_model_updated(
        &self,
        optimization_target: OptimizationTarget,
        model_info: Option<&ModelInfo>,
    ) {
        if self.optimization_target != optimization_target {
            return;
        }

        if let Some(handler_created_time) = self.handler_created_time.take() {
            self.histograms.record(
                &format!(
                    "OptimizationGuide.ModelHandler.HandlerCreatedToModelAvailable.{}",
                    get_string_name_for_optimization_target(self.optimization_target)
                ),
                (now_ticks() - handler_created_time).in_millis(),
            );
        }

        self.model_available.set(model_info.is_some());
        let model_file_path = match model_info {
            Some(info) => {
                *self.model_info.borrow_mut() = Some(info.clone());
                Some(info.model_file_path.clone())
            }
            None => {
                *self.model_info.borrow_mut() = None;
                None
            }
        };

        // The file is posted to the executor before the callbacks run, so that
        // any execution that a callback posts comes after the model update.
        let model_executor = self.model_executor.clone();
        self.model_task_runner.post(move || {
            if let Some(executor) = model_executor.upgrade() {
                executor
                    .borrow_mut()
                    .update_model_file(model_file_path.as_ref());
            }
        });

        // Run the callbacks outside of the borrow, so that they may call the
        // handler. Each runs once.
        let callbacks = std::mem::take(&mut *self.on_model_updated_callbacks.borrow_mut());
        for callback in callbacks {
            callback();
        }
    }
}

/// The observer that the provider holds. It is not the handler, so it refers to
/// the shared state only through a `Weak`.
struct ModelObserver<O, I> {
    shared: Weak<Shared<O, I>>,
}

impl<O: 'static, I: 'static> OptimizationTargetModelObserver for ModelObserver<O, I> {
    fn on_model_updated(
        &mut self,
        optimization_target: OptimizationTarget,
        model_info: Option<&ModelInfo>,
    ) {
        if let Some(shared) = self.shared.upgrade() {
            shared.on_model_updated(optimization_target, model_info);
        }
    }
}

/// `ModelHandler<OutputType, InputType>`: owns the model executor of one
/// optimization target and runs the models on the model task queue.
pub struct ModelHandler<P, O, I>
where
    P: OptimizationGuideModelProvider + 'static,
    O: 'static,
    I: 'static,
{
    /// `model_provider_`: the provider outlives the handler.
    model_provider: Rc<P>,
    shared: Rc<Shared<O, I>>,
    /// The observer that the provider was given. It is removed when the handler
    /// is dropped.
    observer: ModelObserverHandle,
    /// The executor that the model task queue uses through a `Weak`.
    model_executor: ExecutorHandle<O, I>,
}

impl<P, O, I> ModelHandler<P, O, I>
where
    P: OptimizationGuideModelProvider + 'static,
    O: 'static,
    I: 'static,
{
    /// The constructor of `ModelHandler`.
    ///
    /// `model_loading_task_runner` is `None` to load the models on
    /// `model_task_runner`. `reply_task_runner` gets the callbacks of the
    /// executions. `scheduling_params` is `None` to keep the default download
    /// parameters. `model_inference_timeout` is `None` for the default timeout.
    ///
    /// # Panics
    ///
    /// If `optimization_target` is `OPTIMIZATION_TARGET_UNKNOWN`. The C++ `CHECK_NE`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        model_provider: Rc<P>,
        model_task_runner: TaskQueue,
        model_executor: Box<dyn ModelExecutor<O, I>>,
        model_inference_timeout: Option<TimeDelta>,
        optimization_target: OptimizationTarget,
        model_metadata: Option<&Any>,
        model_loading_task_runner: Option<TaskQueue>,
        reply_task_runner: TaskQueue,
        scheduling_params: Option<P::SchedulingParams>,
        histograms: Histograms,
    ) -> Self {
        assert_ne!(
            optimization_target,
            OptimizationTarget::OPTIMIZATION_TARGET_UNKNOWN
        );

        histograms.record(
            &format!(
                "OptimizationGuide.ModelHandler.HandlerCreated.{}",
                get_string_name_for_optimization_target(optimization_target)
            ),
            1,
        );

        let model_executor: ExecutorHandle<O, I> = Rc::new(RefCell::new(model_executor));
        let shared = Rc::new(Shared {
            optimization_target,
            model_task_runner: model_task_runner.clone(),
            reply_task_runner: reply_task_runner.clone(),
            model_executor: Rc::downgrade(&model_executor),
            histograms,
            handler_created_time: Cell::new(Some(now_ticks())),
            model_info: RefCell::new(None),
            model_available: Cell::new(false),
            on_model_updated_callbacks: RefCell::new(Vec::new()),
        });

        let model_loading_task_runner =
            model_loading_task_runner.unwrap_or_else(|| model_task_runner.clone());
        model_executor
            .borrow_mut()
            .initialize_and_move_to_execution_thread(
                model_inference_timeout,
                optimization_target,
                model_loading_task_runner.clone(),
                model_task_runner,
                reply_task_runner,
            );

        if let Some(scheduling_params) = scheduling_params {
            model_provider
                .set_model_download_scheduling_params(optimization_target, &scheduling_params);
        }

        // Run this after the executor is initialized in case the model is
        // already available.
        let observer: ModelObserverHandle = Rc::new(RefCell::new(ModelObserver {
            shared: Rc::downgrade(&shared),
        }));
        model_provider.add_observer_for_optimization_target_model(
            optimization_target,
            model_metadata,
            model_loading_task_runner,
            Rc::clone(&observer),
        );

        Self {
            model_provider,
            shared,
            observer,
            model_executor,
        }
    }

    /// A task that runs `task` with the executor, on the model task queue. If
    /// the executor is gone by then, the task does nothing, as a C++ `WeakPtr`
    /// that is invalidated.
    fn executor_task(
        &self,
        task: impl FnOnce(&mut dyn ModelExecutor<O, I>) + 'static,
    ) -> impl FnOnce() + 'static {
        let model_executor = Rc::downgrade(&self.model_executor);
        move || {
            if let Some(executor) = model_executor.upgrade() {
                let mut executor = executor.borrow_mut();
                task(&mut **executor);
            }
        }
    }

    /// Posts a call to the executor, on the model task queue.
    fn post_to_executor(&self, task: impl FnOnce(&mut dyn ModelExecutor<O, I>) + 'static) {
        self.shared.model_task_runner.post(self.executor_task(task));
    }

    /// `GetExecutionTask(callback, input)`: the task that runs one execution.
    /// The callback runs on the reply task queue, after the latency is recorded.
    fn execution_task(&self, callback: ExecutionCallback<O>, input: I) -> impl FnOnce() + 'static {
        let start = now_ticks();
        let shared = Rc::clone(&self.shared);
        self.executor_task(move |executor| {
            let on_complete: ExecutionCallback<O> = Box::new(move |output: Option<O>| {
                let reply_task_runner = shared.reply_task_runner.clone();
                reply_task_runner.post(move || {
                    Self::on_execution_completed(
                        &shared.histograms,
                        shared.optimization_target,
                        start,
                        callback,
                        output,
                    );
                });
            });
            executor.send_for_execution(on_complete, start, input);
        })
    }

    /// `OnExecutionCompleted`: records the latency of the execution, then runs
    /// the callback with its output.
    fn on_execution_completed(
        histograms: &Histograms,
        optimization_target: OptimizationTarget,
        model_execute_start_time: TimeTicks,
        callback: ExecutionCallback<O>,
        output: Option<O>,
    ) {
        record_task_execution_latency(
            histograms,
            optimization_target,
            now_ticks() - model_execute_start_time,
        );
        callback(output);
    }

    /// `OnBatchExecutionCompleted`: records the latency of the batch, then runs
    /// the callback with the outputs.
    fn on_batch_execution_completed(
        histograms: &Histograms,
        optimization_target: OptimizationTarget,
        model_execute_start_time: TimeTicks,
        callback: BatchExecutionCallback<O>,
        outputs: Vec<Option<O>>,
    ) {
        record_task_execution_latency(
            histograms,
            optimization_target,
            now_ticks() - model_execute_start_time,
        );
        callback(outputs);
    }

    /// `GetBatchExecutionTask(callback, inputs)`: the task that runs a batch of
    /// executions. The callback runs on the reply task queue, after the latency
    /// is recorded.
    fn batch_execution_task(
        &self,
        callback: BatchExecutionCallback<O>,
        inputs: Vec<I>,
    ) -> impl FnOnce() + 'static {
        let start = now_ticks();
        let shared = Rc::clone(&self.shared);
        self.executor_task(move |executor| {
            let on_complete: BatchExecutionCallback<O> =
                Box::new(move |outputs: Vec<Option<O>>| {
                    let reply_task_runner = shared.reply_task_runner.clone();
                    reply_task_runner.post(move || {
                        Self::on_batch_execution_completed(
                            &shared.histograms,
                            shared.optimization_target,
                            start,
                            callback,
                            outputs,
                        );
                    });
                });
            executor.send_for_batch_execution(on_complete, start, &inputs);
        })
    }

    /// `ExecuteModelWithInput(callback, input)`: runs the model on the model
    /// task queue. The callback runs on the reply task queue.
    pub fn execute_model_with_input(&self, callback: ExecutionCallback<O>, input: I) {
        self.shared
            .model_task_runner
            .post(self.execution_task(callback, input));
    }

    /// `ExecuteModelWithInput(tracker, callback, input)`: the same as
    /// [`Self::execute_model_with_input`], with a tracker that can cancel it.
    pub fn execute_model_with_input_tracked(
        &self,
        tracker: &CancelableTaskTracker,
        callback: ExecutionCallback<O>,
        input: I,
    ) {
        tracker.post_task(
            &self.shared.model_task_runner,
            self.execution_task(callback, input),
        );
    }

    /// `BatchExecuteModelWithInput(callback, batch_input)`: runs the model on
    /// each input in one task of the model task queue. The outputs are in the
    /// order of the inputs.
    pub fn batch_execute_model_with_input(
        &self,
        callback: BatchExecutionCallback<O>,
        batch_input: Vec<I>,
    ) {
        self.shared
            .model_task_runner
            .post(self.batch_execution_task(callback, batch_input));
    }

    /// `BatchExecuteModelWithInput(tracker, callback, batch_input)`: the same as
    /// [`Self::batch_execute_model_with_input`], with a tracker that can cancel it.
    pub fn batch_execute_model_with_input_tracked(
        &self,
        tracker: &CancelableTaskTracker,
        callback: BatchExecutionCallback<O>,
        batch_input: Vec<I>,
    ) {
        tracker.post_task(
            &self.shared.model_task_runner,
            self.batch_execution_task(callback, batch_input),
        );
    }

    /// `BatchExecuteModelWithInputSync(inputs)`: runs the model on each input
    /// now, on the calling thread, and returns the outputs.
    pub fn batch_execute_model_with_input_sync(&self, inputs: &[I]) -> Vec<Option<O>> {
        let start = now_ticks();
        let batch_model_outputs = self
            .model_executor
            .borrow_mut()
            .send_for_batch_execution_sync(inputs);
        record_task_execution_latency(
            &self.shared.histograms,
            self.shared.optimization_target,
            now_ticks() - start,
        );
        batch_model_outputs
    }

    /// `SetShouldUnloadModelOnComplete`: posted to the model task queue.
    pub fn set_should_unload_model_on_complete(&self, should_auto_unload: bool) {
        self.post_to_executor(move |executor| {
            executor.set_should_unload_model_on_complete(should_auto_unload)
        });
    }

    /// `SetShouldPreloadModel`: posted to the model task queue.
    pub fn set_should_preload_model(&self, should_preload_model: bool) {
        self.post_to_executor(move |executor| {
            executor.set_should_preload_model(should_preload_model)
        });
    }

    /// `UnloadModel()`: posted to the model task queue.
    pub fn unload_model(&self) {
        self.post_to_executor(|executor| executor.unload_model());
    }

    /// `OnModelUpdated(optimization_target, model_info)`. The observer of the
    /// provider calls the same code.
    pub fn on_model_updated(
        &self,
        optimization_target: OptimizationTarget,
        model_info: Option<&ModelInfo>,
    ) {
        self.shared
            .on_model_updated(optimization_target, model_info);
    }

    /// `ModelAvailable()`: whether a model can be executed.
    pub fn model_available(&self) -> bool {
        self.shared.model_available.get()
    }

    /// `AddOnModelUpdatedCallback(callback)`: runs `callback` now if a model is
    /// available, else the next time the model is updated.
    pub fn add_on_model_updated_callback(&self, callback: Box<dyn FnOnce()>) {
        if self.model_available() {
            callback();
            return;
        }
        self.shared
            .on_model_updated_callbacks
            .borrow_mut()
            .push(callback);
    }

    /// `GetModelInfo()`: the model info of the loaded model, if there is one.
    pub fn get_model_info(&self) -> Option<ModelInfo> {
        self.shared.model_info.borrow().clone()
    }

    /// `ParsedSupportedFeaturesForLoadedModel<T>()`: the metadata of the loaded
    /// model, if it has metadata of type `T` that parses.
    pub fn parsed_supported_features_for_loaded_model<T>(&self) -> Option<T>
    where
        T: Message + MessageTypeName,
    {
        let model_info = self.shared.model_info.borrow();
        let metadata = model_info.as_ref()?.model_metadata.as_ref()?;
        parsed_any_metadata::<T>(metadata)
    }
}

impl<P, O, I> Drop for ModelHandler<P, O, I>
where
    P: OptimizationGuideModelProvider + 'static,
    O: 'static,
    I: 'static,
{
    /// `~ModelHandler()`: removes the observer, then drops the executor on the
    /// model task queue, which is where the executor is used.
    fn drop(&mut self) {
        self.model_provider
            .remove_observer_for_optimization_target_model(
                self.shared.optimization_target,
                &self.observer,
            );
        let model_executor = Rc::clone(&self.model_executor);
        self.shared
            .model_task_runner
            .post(move || drop(model_executor));
    }
}

#[cfg(test)]
mod tests;
