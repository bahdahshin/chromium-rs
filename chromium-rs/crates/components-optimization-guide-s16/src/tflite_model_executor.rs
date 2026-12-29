// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/inference/tflite_model_executor.h`.
//!
//! `TFLiteModelExecutor` is a template in C++, with `Execute` and
//! `GetBuildModelExecutionTaskCallback` as pure virtual methods that a
//! subclass implements. The Rust port takes those two methods as the
//! [`TfliteBackend`] trait. The model execution task is the
//! [`ModelExecutionTask`] trait, whose `cancel` is the C++ `Cancel()`.
//!
//! Threads: the C++ posts the file loading to a background sequence and the
//! reply to the execution sequence. Here each sequence is a
//! [`TaskQueue`]. Tasks run on the thread that runs the queue, so a model
//! that is not `Send` can be used. The file loading is still done in its own
//! task, on the loading queue.
//!
//! The UMA histograms are recorded in the [`Histograms`] given to the
//! executor. The C++ `base::ElapsedThreadTimer` (CPU time of the thread) has
//! no Rust equivalent in `std`, so `ExecutionThreadTime` records the elapsed
//! time of the task on the execution queue's clock.

use std::cell::RefCell;
use std::fs::File;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use components_optimization_guide_s2::model_util::get_string_name_for_optimization_target;
use components_optimization_guide_s4::execution_status::ExecutionStatus;
use components_optimization_guide_s4::model_executor::ModelExecutor;
use components_optimization_guide_s5::inference::model_execution_timeout_watchdog::ModelExecutionTimeoutWatchdog;
use components_optimization_guide_s6::optimization_guide_features::{
    is_model_execution_watchdog_enabled, model_execution_watchdog_default_timeout,
    BUILD_TFLITE_MODEL_EXECUTION_TASK_ON_LOADING_THREAD,
};

/// `ScopedExecutionStatusResultRecorder`: records the status of one model
/// execution when it goes out of scope.
pub struct ScopedExecutionStatusResultRecorder {
    histograms: Histograms,
    optimization_target: OptimizationTarget,
    status: ExecutionStatus,
}

impl ScopedExecutionStatusResultRecorder {
    /// The constructor. The status starts as `ExecutionStatus::Unknown`.
    pub fn new(histograms: Histograms, optimization_target: OptimizationTarget) -> Self {
        Self {
            histograms,
            optimization_target,
            status: ExecutionStatus::Unknown,
        }
    }

    /// `mutable_status()`.
    pub fn mutable_status(&mut self) -> &mut ExecutionStatus {
        &mut self.status
    }

    /// `status()`.
    pub fn status(&self) -> ExecutionStatus {
        self.status
    }

    /// `set_status(status)`.
    pub fn set_status(&mut self, status: ExecutionStatus) {
        self.status = status;
    }
}

impl Drop for ScopedExecutionStatusResultRecorder {
    fn drop(&mut self) {
        let name = format!(
            "OptimizationGuide.ModelExecutor.ExecutionStatus.{}",
            get_string_name_for_optimization_target(self.optimization_target)
        );
        self.histograms.record(&name, self.status as i64);
    }
}

/// `ModelExecutionTaskType`: the model that a [`TfliteBackend`] runs. `cancel`
/// may be called from the watchdog, so it takes `&self`.
pub trait ModelExecutionTask {
    /// `Cancel()`: asks a running execution to stop.
    fn cancel(&self);
}

/// The build callback: builds the model execution task from the model file.
/// It is `GetBuildModelExecutionTaskCallback()` of the C++ class.
pub type BuildModelExecutionTaskCallback<T> =
    Rc<dyn Fn(&mut File) -> Result<Box<T>, ExecutionStatus>>;

/// The two methods that a subclass of the C++ `TFLiteModelExecutor` writes:
/// `Execute` and `GetBuildModelExecutionTaskCallback`.
pub trait TfliteBackend<I, O> {
    /// The model execution task type.
    type Task: ModelExecutionTask;

    /// `Execute`: runs the model `task` on `input`. Sets `out_status` to the
    /// status of the attempt, and returns the output, if any.
    fn execute(&self, task: &Self::Task, out_status: &mut ExecutionStatus, input: &I) -> Option<O>;

    /// `GetBuildModelExecutionTaskCallback()`. The callback may run on the
    /// loading queue, so it must not use the state of the executor.
    fn build_model_execution_task_callback(&self) -> BuildModelExecutionTaskCallback<Self::Task>;

    /// The queue that the timer of the watchdog runs on. The C++ watchdog has
    /// a sequence of its own. A backend may give one, so that a test can run
    /// the timer on the calling thread, as its execution does. `None`, the
    /// default, gives the executor a new queue.
    fn watchdog_task_queue(&self) -> Option<TaskQueue> {
        None
    }
}

/// `TFLiteModelExecutor::LoadedModelInfo`: the result of loading the model
/// file on the loading queue.
struct LoadedModelInfo<T> {
    model_fb: Option<File>,
    /// The build result, if it was built on the loading queue.
    build_result: Option<Result<Box<T>, ExecutionStatus>>,
}

/// The state of the executor. The executor and its tasks share it through an
/// `Rc`, and the tasks hold a `Weak`, as the C++ tasks hold a `WeakPtr`.
struct Inner<I, O, B: TfliteBackend<I, O>> {
    backend: B,
    features: FeatureList,
    histograms: Histograms,
    optimization_target: OptimizationTarget,
    should_unload_model_on_complete: bool,
    should_preload_model: bool,
    watchdog: Option<Rc<ModelExecutionTimeoutWatchdog>>,
    execution_task_runner: Option<TaskQueue>,
    reply_task_runner: Option<TaskQueue>,
    model_loading_task_runner: Option<TaskQueue>,
    /// The model file path. `None` until a model has been downloaded.
    model_file_path: Option<PathBuf>,
    /// The loaded model. Set together with `model_fb`.
    loaded_model: Option<Rc<B::Task>>,
    model_fb: Option<File>,
}

type Shared<I, O, B> = Rc<RefCell<Inner<I, O, B>>>;

/// `TFLiteModelExecutor<OutputType, InputType, ModelExecutionTaskType>`.
///
/// By default, the model is loaded for every execution and unloaded after it.
/// See [`TfliteModelExecutor::set_should_unload_model_on_complete`].
pub struct TfliteModelExecutor<I, O, B: TfliteBackend<I, O>> {
    inner: Shared<I, O, B>,
}

impl<I, O, B> TfliteModelExecutor<I, O, B>
where
    I: Clone + 'static,
    O: Clone + 'static,
    B: TfliteBackend<I, O> + 'static,
{
    /// The constructor. `features` is the `base::FeatureList` that the C++
    /// reads, and `histograms` is where the metrics are recorded.
    pub fn new(backend: B, features: FeatureList, histograms: Histograms) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                backend,
                features,
                histograms,
                optimization_target: OptimizationTarget::OPTIMIZATION_TARGET_UNKNOWN,
                should_unload_model_on_complete: true,
                should_preload_model: false,
                watchdog: None,
                execution_task_runner: None,
                reply_task_runner: None,
                model_loading_task_runner: None,
                model_file_path: None,
                loaded_model: None,
                model_fb: None,
            })),
        }
    }

    /// `UpdateModelFile`: a model file is available, or has been removed when
    /// `file_path` is `None`.
    pub fn update_model_file(&mut self, file_path: Option<&PathBuf>) {
        let shared = Rc::clone(&self.inner);
        unload_model_inner(&shared);
        let (target, histograms) = {
            let state = shared.borrow();
            (state.optimization_target, state.histograms.clone())
        };
        let Some(path) = file_path else {
            shared.borrow_mut().model_file_path = None;
            return;
        };
        shared.borrow_mut().model_file_path = Some(path.clone());

        // Recorded for the histogram that tests read, as the C++ does.
        histograms.record(
            &format!(
                "OptimizationGuide.ModelExecutor.ModelFileUpdated.{}",
                get_string_name_for_optimization_target(target)
            ),
            1,
        );

        if shared.borrow().should_preload_model {
            load_model_file(&shared, Box::new(|_| {}));
        }
    }

    /// `SetShouldUnloadModelOnComplete`: whether the model is unloaded after
    /// each execution.
    pub fn set_should_unload_model_on_complete(&mut self, should_unload: bool) {
        self.inner.borrow_mut().should_unload_model_on_complete = should_unload;
    }

    /// `SetShouldPreloadModel`: whether the model is loaded as soon as its file
    /// path is available.
    pub fn set_should_preload_model(&mut self, should_preload_model: bool) {
        self.inner.borrow_mut().should_preload_model = should_preload_model;
    }

    /// `UnloadModel`: clears the loaded model. Safe to call when it is not
    /// loaded.
    pub fn unload_model(&mut self) {
        unload_model_inner(&self.inner);
    }

    /// `GetModelLoadingTaskPriority()`. The C++ default is `BEST_EFFORT`. A
    /// [`TaskQueue`] has no priority here, so the caller chooses the loading
    /// queue that it passes to `initialize_and_move_to_execution_thread`. The
    /// value is returned so that the caller can make that choice.
    pub fn get_model_loading_task_priority(&self) -> ModelLoadingTaskPriority {
        ModelLoadingTaskPriority::BestEffort
    }
}

/// `base::TaskPriority` as far as `GetModelLoadingTaskPriority` uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelLoadingTaskPriority {
    /// `base::TaskPriority::BEST_EFFORT`, the lowest priority.
    BestEffort,
    /// `base::TaskPriority::USER_VISIBLE`, for a model that a user waits for.
    UserVisible,
}

/// `GetWeakPtrForExecutionThread()`: the weak reference that the tasks of the
/// execution queue hold to the executor's state.
fn get_weak_ptr_for_execution_thread<I, O, B>(
    shared: &Shared<I, O, B>,
) -> Weak<RefCell<Inner<I, O, B>>>
where
    B: TfliteBackend<I, O>,
{
    Rc::downgrade(shared)
}

/// `NullFileDeleteOnTaskRunner()`: the empty file of a [`LoadedModelInfo`]. A
/// [`File`] is closed when it is dropped, so no deleter on a task runner is
/// needed, and the empty value is `None`.
pub fn null_file_delete_on_task_runner() -> Option<File> {
    None
}

/// `MakeCancelClosure()`: the closure that the watchdog runs to cancel the
/// loaded model. It holds the model, so it can run after the model is unloaded
/// from the executor.
fn make_cancel_closure<T: ModelExecutionTask + 'static>(model: &Rc<T>) -> Box<dyn FnOnce()> {
    let model = Rc::clone(model);
    Box::new(move || model.cancel())
}

/// `UnloadModel()`. The model is dropped after the borrow of the state ends.
fn unload_model_inner<I, O, B>(shared: &Shared<I, O, B>)
where
    I: Clone + 'static,
    O: Clone + 'static,
    B: TfliteBackend<I, O> + 'static,
{
    let (model, file) = {
        let mut state = shared.borrow_mut();
        (state.loaded_model.take(), state.model_fb.take())
    };
    drop(model);
    drop(file);
}

/// `LoadModelFile(model_loaded_callback)`: loads the model file on the loading
/// queue, and calls `model_loaded_callback` on the execution queue.
fn load_model_file<I, O, B>(
    shared: &Shared<I, O, B>,
    model_loaded_callback: Box<dyn FnOnce(ExecutionStatus)>,
) where
    I: Clone + 'static,
    O: Clone + 'static,
    B: TfliteBackend<I, O> + 'static,
{
    unload_model_inner(shared);
    let (target, histograms, model_file_path, loading, execution, build) = {
        let state = shared.borrow();
        let build_on_loading_thread = state
            .features
            .is_enabled(&BUILD_TFLITE_MODEL_EXECUTION_TASK_ON_LOADING_THREAD);
        (
            state.optimization_target,
            state.histograms.clone(),
            state.model_file_path.clone(),
            state.model_loading_task_runner.clone(),
            state.execution_task_runner.clone(),
            if build_on_loading_thread {
                Some(state.backend.build_model_execution_task_callback())
            } else {
                None
            },
        )
    };
    histograms.record(
        &format!(
            "OptimizationGuide.ModelExecutor.ModelAvailableToLoad.{}",
            get_string_name_for_optimization_target(target)
        ),
        i64::from(model_file_path.is_some()),
    );

    let (Some(loading), Some(execution)) = (loading, execution) else {
        return;
    };
    // Runs the slower file I/O on the loading queue. The reply goes back to the
    // execution queue, where the executor's state is used.
    let weak = get_weak_ptr_for_execution_thread(shared);
    let loading_queue = loading.clone();
    loading.post(move || {
        let info =
            open_and_build_model_file(model_file_path, target, &histograms, &loading_queue, build);
        execution.post(move || {
            if let Some(shared) = weak.upgrade() {
                on_model_file_loaded_in_memory(&shared, model_loaded_callback, info);
            }
        });
    });
}

/// `OpenAndBuildModelFile`: opens the model file, and builds the task if the
/// callback is given.
fn open_and_build_model_file<T>(
    model_file_path: Option<PathBuf>,
    optimization_target: OptimizationTarget,
    histograms: &Histograms,
    clock: &TaskQueue,
    build: Option<BuildModelExecutionTaskCallback<T>>,
) -> Result<LoadedModelInfo<T>, ExecutionStatus> {
    let loading_start_time = clock.now_ticks();
    let Some(path) = model_file_path else {
        return Err(ExecutionStatus::ErrorModelFileNotAvailable);
    };
    let Ok(mut file) = File::open(&path) else {
        return Err(ExecutionStatus::ErrorModelFileNotValid);
    };

    // Only successful loads are recorded. The time to build the task is left out,
    // so the histogram means the same thing whether or not it is built here.
    let elapsed: TimeDelta = clock.now_ticks() - loading_start_time;
    histograms.record(
        &format!(
            "OptimizationGuide.ModelExecutor.ModelLoadingDuration2.{}",
            get_string_name_for_optimization_target(optimization_target)
        ),
        elapsed.in_millis(),
    );

    let build_result = build.map(|build| build(&mut file));
    Ok(LoadedModelInfo {
        model_fb: Some(file),
        build_result,
    })
}

/// `OnModelFileLoadedInMemory`: builds the task if the loading queue did not,
/// and calls `model_loaded_callback`.
fn on_model_file_loaded_in_memory<I, O, B>(
    shared: &Shared<I, O, B>,
    model_loaded_callback: Box<dyn FnOnce(ExecutionStatus)>,
    model_info: Result<LoadedModelInfo<B::Task>, ExecutionStatus>,
) where
    I: Clone + 'static,
    O: Clone + 'static,
    B: TfliteBackend<I, O> + 'static,
{
    // The file of the previous model is closed before the new one is kept.
    unload_model_inner(shared);

    let info = match model_info {
        Ok(info) => info,
        Err(error) => {
            model_loaded_callback(error);
            return;
        }
    };
    let mut info = info;
    let mut model_fb = info.model_fb.take();
    let build_result = match info.build_result.take() {
        Some(result) => result,
        None => {
            let build = shared
                .borrow()
                .backend
                .build_model_execution_task_callback();
            match model_fb.as_mut() {
                Some(file) => build(file),
                None => Err(ExecutionStatus::ErrorModelFileNotValid),
            }
        }
    };

    let (loaded, histograms, target) = {
        let mut state = shared.borrow_mut();
        state.model_fb = model_fb;
        let loaded = match build_result {
            Ok(model) => {
                state.loaded_model = Some(Rc::from(model));
                Ok(())
            }
            Err(error) => Err(error),
        };
        (loaded, state.histograms.clone(), state.optimization_target)
    };

    // A local histogram used in integration testing.
    histograms.record(
        &format!(
            "OptimizationGuide.ModelExecutor.ModelLoadedSuccessfully.{}",
            get_string_name_for_optimization_target(target)
        ),
        i64::from(loaded.is_ok()),
    );

    model_loaded_callback(match loaded {
        Ok(()) => ExecutionStatus::Success,
        Err(error) => error,
    });
}

/// `BatchExecuteLoadedModel`: runs the loaded model on each input, with the
/// watchdog armed for each run. Returns one output per input.
fn batch_execute_loaded_model<I, O, B>(shared: &Shared<I, O, B>, inputs: &[I]) -> Vec<Option<O>>
where
    I: Clone + 'static,
    O: Clone + 'static,
    B: TfliteBackend<I, O> + 'static,
{
    let mut outputs = Vec::with_capacity(inputs.len());
    let (model, histograms, target, watchdog, execution_queue) = {
        let state = shared.borrow();
        (
            state.loaded_model.clone(),
            state.histograms.clone(),
            state.optimization_target,
            state.watchdog.clone(),
            state.execution_task_runner.clone(),
        )
    };
    let Some(model) = model else {
        return outputs;
    };
    let target_name = get_string_name_for_optimization_target(target);

    for input in inputs {
        let mut recorder = ScopedExecutionStatusResultRecorder::new(histograms.clone(), target);
        // Once the watchdog is armed, it must be disarmed when the execution
        // finishes, so there is no early return in this block.
        if let Some(watchdog) = &watchdog {
            watchdog.arm_with_task(make_cancel_closure(&model));
        }
        let start = execution_queue.as_ref().map(|q| q.now_ticks());
        let output = {
            let backend = &shared.borrow().backend;
            backend.execute(&model, recorder.mutable_status(), input)
        };
        debug_assert_ne!(recorder.status(), ExecutionStatus::Unknown);
        outputs.push(output);

        if let (Some(start), Some(queue)) = (start, execution_queue.as_ref()) {
            let elapsed: TimeDelta = queue.now_ticks() - start;
            histograms.record(
                &format!("OptimizationGuide.ModelExecutor.ExecutionLatency.{target_name}"),
                elapsed.in_millis(),
            );
            histograms.record(
                &format!("OptimizationGuide.ModelExecutor.ExecutionThreadTime.{target_name}"),
                elapsed.in_millis(),
            );
            histograms.record(
                &format!(
                    "OptimizationGuide.ModelExecutor.ExecutionThreadTimeMicroseconds.{target_name}"
                ),
                elapsed.in_micros(),
            );
        }
        if let Some(watchdog) = &watchdog {
            watchdog.disarm_on_execution_complete();
        }
        drop(recorder);
    }
    outputs
}

/// `BatchExecuteLoadedModelAndRunCallback`: runs the model if it is loaded, and
/// posts `callback_on_complete` to the reply queue with the outputs. Unloads
/// the model after the run if needed.
fn batch_execute_loaded_model_and_run_callback<I, O, B>(
    shared: &Shared<I, O, B>,
    callback_on_complete: Box<dyn FnOnce(Vec<Option<O>>)>,
    inputs: &[I],
    execution_status: ExecutionStatus,
) where
    I: Clone + 'static,
    O: Clone + 'static,
    B: TfliteBackend<I, O> + 'static,
{
    let loaded = shared.borrow().loaded_model.is_some();
    let reply = shared.borrow().reply_task_runner.clone();
    if !loaded {
        let (histograms, target) = {
            let state = shared.borrow();
            (state.histograms.clone(), state.optimization_target)
        };
        let outputs: Vec<Option<O>> = inputs
            .iter()
            .map(|_| {
                // Recorded once per input, as the success path records.
                let mut recorder =
                    ScopedExecutionStatusResultRecorder::new(histograms.clone(), target);
                recorder.set_status(execution_status);
                None
            })
            .collect();
        if let Some(reply) = reply {
            reply.post(move || callback_on_complete(outputs));
        }
        return;
    }

    let outputs = batch_execute_loaded_model(shared, inputs);
    if let Some(reply) = reply {
        reply.post(move || callback_on_complete(outputs));
    }
    on_execution_complete(shared);
}

/// `OnExecutionComplete`: unloads the model if it should not stay loaded.
fn on_execution_complete<I, O, B>(shared: &Shared<I, O, B>)
where
    I: Clone + 'static,
    O: Clone + 'static,
    B: TfliteBackend<I, O> + 'static,
{
    let unload = shared.borrow().should_unload_model_on_complete;
    if unload {
        unload_model_inner(shared);
    }
}

/// `LoadModelFileAndBatchExecute`: loads the model if it is not loaded, and
/// then runs it.
fn load_model_file_and_batch_execute<I, O, B>(
    shared: &Shared<I, O, B>,
    callback_on_complete: Box<dyn FnOnce(Vec<Option<O>>)>,
    inputs: Vec<I>,
) where
    I: Clone + 'static,
    O: Clone + 'static,
    B: TfliteBackend<I, O> + 'static,
{
    let loaded = shared.borrow().loaded_model.is_some();
    if loaded {
        batch_execute_loaded_model_and_run_callback(
            shared,
            callback_on_complete,
            &inputs,
            ExecutionStatus::Success,
        );
        return;
    }
    let weak = get_weak_ptr_for_execution_thread(shared);
    load_model_file(
        shared,
        Box::new(move |status| {
            if let Some(shared) = weak.upgrade() {
                batch_execute_loaded_model_and_run_callback(
                    &shared,
                    callback_on_complete,
                    &inputs,
                    status,
                );
            }
        }),
    );
}

impl<I, O, B> ModelExecutor<O, I> for TfliteModelExecutor<I, O, B>
where
    I: Clone + 'static,
    O: Clone + 'static,
    B: TfliteBackend<I, O> + 'static,
{
    /// `InitializeAndMoveToExecutionThread`.
    fn initialize_and_move_to_execution_thread(
        &mut self,
        model_inference_timeout: Option<TimeDelta>,
        optimization_target: OptimizationTarget,
        model_loading_task_runner: TaskQueue,
        execution_task_runner: TaskQueue,
        reply_task_runner: TaskQueue,
    ) {
        debug_assert!(self.inner.borrow().execution_task_runner.is_none());
        debug_assert_ne!(
            optimization_target,
            OptimizationTarget::OPTIMIZATION_TARGET_UNKNOWN
        );
        let mut state = self.inner.borrow_mut();
        state.optimization_target = optimization_target;
        state.execution_task_runner = Some(execution_task_runner);
        state.reply_task_runner = Some(reply_task_runner);
        state.model_loading_task_runner = Some(model_loading_task_runner);

        if is_model_execution_watchdog_enabled(&state.features) {
            // The watchdog has a queue of its own. It is deleted there, so that
            // its pending tasks run safely.
            let watchdog_queue = state.backend.watchdog_task_queue().unwrap_or_default();
            let timeout = model_inference_timeout
                .unwrap_or_else(|| model_execution_watchdog_default_timeout(&state.features));
            state.watchdog = Some(Rc::new(ModelExecutionTimeoutWatchdog::new(
                watchdog_queue,
                state.histograms.clone(),
                optimization_target,
                timeout,
            )));
        }
    }

    fn update_model_file(&mut self, file_path: Option<&PathBuf>) {
        TfliteModelExecutor::update_model_file(self, file_path);
    }

    fn unload_model(&mut self) {
        TfliteModelExecutor::unload_model(self);
    }

    fn set_should_unload_model_on_complete(&mut self, should_auto_unload: bool) {
        TfliteModelExecutor::set_should_unload_model_on_complete(self, should_auto_unload);
    }

    fn set_should_preload_model(&mut self, should_preload_model: bool) {
        TfliteModelExecutor::set_should_preload_model(self, should_preload_model);
    }

    /// `SendForExecution`: a batch of one input, with the output of that input.
    fn send_for_execution(
        &mut self,
        callback_on_complete: Box<dyn FnOnce(Option<O>)>,
        start_time: TimeTicks,
        input: I,
    ) {
        let adapted: Box<dyn FnOnce(Vec<Option<O>>)> = Box::new(move |outputs| {
            assert_eq!(outputs.len(), 1, "CHECK_EQ(output.size(), 1U)");
            if let Some(output) = outputs.into_iter().next() {
                callback_on_complete(output);
            }
        });
        self.send_for_batch_execution(adapted, start_time, std::slice::from_ref(&input));
    }

    /// `SendForBatchExecution`.
    fn send_for_batch_execution(
        &mut self,
        callback_on_complete: Box<dyn FnOnce(Vec<Option<O>>)>,
        start_time: TimeTicks,
        inputs: &[I],
    ) {
        let (histograms, target, queue) = {
            let state = self.inner.borrow();
            debug_assert!(state.reply_task_runner.is_some());
            (
                state.histograms.clone(),
                state.optimization_target,
                state.execution_task_runner.clone(),
            )
        };
        if let Some(queue) = queue {
            let latency: TimeDelta = queue.now_ticks() - start_time;
            histograms.record(
                &format!(
                    "OptimizationGuide.ModelExecutor.TaskSchedulingLatency.{}",
                    get_string_name_for_optimization_target(target)
                ),
                latency.in_millis(),
            );
        }
        // Loads the model in the background if it is not loaded yet, then runs it.
        load_model_file_and_batch_execute(&self.inner, callback_on_complete, inputs.to_vec());
    }

    /// `SendForBatchExecutionSync`: the model must already be loaded. Does not
    /// load or unload it.
    fn send_for_batch_execution_sync(&mut self, inputs: &[I]) -> Vec<Option<O>> {
        let loaded = self.inner.borrow().loaded_model.is_some();
        if !loaded {
            let (histograms, target) = {
                let state = self.inner.borrow();
                (state.histograms.clone(), state.optimization_target)
            };
            // One status per input, as the success path records one per input.
            return inputs
                .iter()
                .map(|_| {
                    let mut recorder =
                        ScopedExecutionStatusResultRecorder::new(histograms.clone(), target);
                    recorder.set_status(ExecutionStatus::ErrorModelFileNotAvailable);
                    None
                })
                .collect();
        }
        let outputs = batch_execute_loaded_model(&self.inner, inputs);
        on_execution_complete(&self.inner);
        outputs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeTicks;
    use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
    use std::cell::Cell;

    /// A model that doubles its input. It does not load a file, so the tests
    /// use it only where no model file is needed.
    struct DoublingTask;

    impl ModelExecutionTask for DoublingTask {
        fn cancel(&self) {}
    }

    thread_local! {
        /// The name of the queue whose tasks the fixture is running on this
        /// thread: the stand-in for `RunsTasksInCurrentSequence()`.
        static RUNNING_QUEUE: Cell<&'static str> = const { Cell::new("") };
    }

    /// The fixture's queues, in the order loading, execution and reply.
    const LOADING: &str = "loading";
    const EXECUTION: &str = "execution";

    /// Counts the builds of the model execution task, and checks on which
    /// queue each build runs. `build_succeeds` makes the build fail.
    struct DoublingBackend {
        executions: Rc<Cell<usize>>,
        builds: Rc<Cell<usize>>,
        build_succeeds: bool,
        expected_build_queue: &'static str,
        wrong_build_queue: Rc<Cell<bool>>,
    }

    impl TfliteBackend<i32, i32> for DoublingBackend {
        type Task = DoublingTask;

        fn execute(
            &self,
            _task: &DoublingTask,
            out_status: &mut ExecutionStatus,
            input: &i32,
        ) -> Option<i32> {
            self.executions.set(self.executions.get() + 1);
            *out_status = ExecutionStatus::Success;
            Some(input * 2)
        }

        fn build_model_execution_task_callback(
            &self,
        ) -> BuildModelExecutionTaskCallback<DoublingTask> {
            let builds = Rc::clone(&self.builds);
            let build_succeeds = self.build_succeeds;
            let expected = self.expected_build_queue;
            let wrong = Rc::clone(&self.wrong_build_queue);
            Rc::new(move |_file: &mut File| {
                builds.set(builds.get() + 1);
                if RUNNING_QUEUE.with(Cell::get) != expected {
                    wrong.set(true);
                }
                if build_succeeds {
                    Ok(Box::new(DoublingTask))
                } else {
                    Err(ExecutionStatus::ErrorModelFileNotValid)
                }
            })
        }
    }

    /// Runs the tasks of the three queues until none is pending.
    fn run_queues(queues: &[TaskQueue; 3]) {
        const NAMES: [&str; 3] = [LOADING, EXECUTION, "reply"];
        for _ in 0..10 {
            for (name, queue) in NAMES.iter().zip(queues) {
                RUNNING_QUEUE.with(|c| c.set(name));
                queue.run_until_idle();
                RUNNING_QUEUE.with(|c| c.set(""));
            }
            if queues.iter().all(|q| q.pending_count() == 0) {
                return;
            }
        }
    }

    struct Fixture {
        queues: [TaskQueue; 3],
        histograms: Histograms,
        executor: TfliteModelExecutor<i32, i32, DoublingBackend>,
        executions: Rc<Cell<usize>>,
        builds: Rc<Cell<usize>>,
        wrong_build_queue: Rc<Cell<bool>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self::with(false, true)
        }

        /// A fixture whose build runs on the loading queue when
        /// `build_on_loading_queue` is set, as the C++ feature does.
        fn with(build_on_loading_queue: bool, build_succeeds: bool) -> Self {
            let executions = Rc::new(Cell::new(0));
            let builds = Rc::new(Cell::new(0));
            let wrong_build_queue = Rc::new(Cell::new(false));
            let histograms = Histograms::default();
            let mut features = FeatureList::default();
            features.set_enabled(
                &BUILD_TFLITE_MODEL_EXECUTION_TASK_ON_LOADING_THREAD,
                build_on_loading_queue,
            );
            let mut executor = TfliteModelExecutor::new(
                DoublingBackend {
                    executions: Rc::clone(&executions),
                    builds: Rc::clone(&builds),
                    build_succeeds,
                    expected_build_queue: if build_on_loading_queue {
                        LOADING
                    } else {
                        EXECUTION
                    },
                    wrong_build_queue: Rc::clone(&wrong_build_queue),
                },
                features,
                histograms.clone(),
            );
            let queues = [
                TaskQueue::default(),
                TaskQueue::default(),
                TaskQueue::default(),
            ];
            executor.initialize_and_move_to_execution_thread(
                None,
                OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD,
                queues[0].clone(),
                queues[1].clone(),
                queues[2].clone(),
            );
            Self {
                queues,
                histograms,
                executor,
                executions,
                builds,
                wrong_build_queue,
            }
        }

        fn run_until_idle(&self) {
            run_queues(&self.queues);
        }
    }

    /// The count of `name` with `sample` for the fixture's target.
    fn status_histogram(histograms: &Histograms, prefix: &str, sample: i64) -> usize {
        histograms.count(
            &format!(
                "{prefix}.{}",
                get_string_name_for_optimization_target(
                    OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD
                )
            ),
            sample,
        )
    }

    /// The number of all samples of `prefix` for the fixture's target.
    fn total_for_target(histograms: &Histograms, prefix: &str) -> usize {
        histograms.total(&format!(
            "{prefix}.{}",
            get_string_name_for_optimization_target(
                OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD
            )
        ))
    }

    /// A model file that exists. The fake build callback does not read it, so
    /// its contents do not matter; `Cargo.toml` is used because it is always
    /// there.
    fn existing_model_file() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")
    }

    #[test]
    fn execute_returns_immediately_if_no_model_loaded() {
        let mut fixture = Fixture::new();
        let result: Rc<RefCell<Option<Option<i32>>>> = Rc::default();
        let sink = Rc::clone(&result);
        fixture.executor.send_for_execution(
            Box::new(move |output| *sink.borrow_mut() = Some(output)),
            TimeTicks::default(),
            3,
        );
        fixture.run_until_idle();
        // The C++ test expects no output, and the status to be recorded once.
        assert_eq!(*result.borrow(), Some(None));
        assert_eq!(fixture.executions.get(), 0);
        assert_eq!(
            status_histogram(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ModelAvailableToLoad",
                0
            ),
            1
        );
        assert_eq!(
            status_histogram(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionStatus",
                ExecutionStatus::ErrorModelFileNotAvailable as i64
            ),
            1
        );
        assert_eq!(
            fixture.histograms.total(&format!(
                "OptimizationGuide.ModelExecutor.ExecutionLatency.{}",
                get_string_name_for_optimization_target(
                    OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD
                )
            )),
            0
        );
        assert_eq!(
            fixture.histograms.total(&format!(
                "OptimizationGuide.ModelExecutor.TaskSchedulingLatency.{}",
                get_string_name_for_optimization_target(
                    OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD
                )
            )),
            1
        );
        assert_eq!(
            total_for_target(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionThreadTime"
            ),
            0
        );
        assert_eq!(
            total_for_target(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionThreadTimeMicroseconds"
            ),
            0
        );
    }

    #[test]
    fn batch_execute_returns_immediately_if_no_model_loaded() {
        let mut fixture = Fixture::new();
        let result: Rc<RefCell<Option<Vec<Option<i32>>>>> = Rc::default();
        let sink = Rc::clone(&result);
        fixture.executor.send_for_batch_execution(
            Box::new(move |outputs| *sink.borrow_mut() = Some(outputs)),
            TimeTicks::default(),
            &[1, 2],
        );
        fixture.run_until_idle();
        assert_eq!(*result.borrow(), Some(vec![None, None]));
        assert_eq!(fixture.executions.get(), 0);
        assert_eq!(
            status_histogram(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionStatus",
                ExecutionStatus::ErrorModelFileNotAvailable as i64
            ),
            2
        );
        assert_eq!(
            status_histogram(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ModelAvailableToLoad",
                0
            ),
            1
        );
        assert_eq!(
            total_for_target(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionLatency"
            ),
            0
        );
        assert_eq!(
            total_for_target(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionThreadTime"
            ),
            0
        );
        assert_eq!(
            total_for_target(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionThreadTimeMicroseconds"
            ),
            0
        );
    }

    #[test]
    fn update_model_file_with_preloading() {
        let mut fixture = Fixture::new();
        fixture.executor.set_should_preload_model(true);
        fixture
            .executor
            .update_model_file(Some(&existing_model_file()));
        fixture.run_until_idle();
        assert_eq!(
            status_histogram(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ModelLoadedSuccessfully",
                1
            ),
            1
        );
    }

    #[test]
    fn load_and_update_and_unload_model() {
        let mut fixture = Fixture::new();
        fixture.executor.set_should_preload_model(true);
        fixture
            .executor
            .update_model_file(Some(&existing_model_file()));
        fixture.run_until_idle();
        // Pushing the model again reloads it on the loading queue.
        fixture
            .executor
            .update_model_file(Some(&existing_model_file()));
        fixture.run_until_idle();
        assert_eq!(
            status_histogram(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ModelLoadedSuccessfully",
                1
            ),
            2
        );
        fixture.executor.unload_model();
        fixture.run_until_idle();
    }

    #[test]
    fn batch_execution_sync_no_model_loaded() {
        let mut fixture = Fixture::new();
        let outputs = fixture.executor.send_for_batch_execution_sync(&[1, 2]);
        assert_eq!(outputs, vec![None, None]);
        assert_eq!(fixture.executions.get(), 0);
        assert_eq!(
            status_histogram(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionStatus",
                ExecutionStatus::ErrorModelFileNotAvailable as i64
            ),
            2
        );
        assert_eq!(
            total_for_target(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionLatency"
            ),
            0
        );
        assert_eq!(
            total_for_target(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionThreadTime"
            ),
            0
        );
        assert_eq!(
            total_for_target(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ExecutionThreadTimeMicroseconds"
            ),
            0
        );
        assert_eq!(
            total_for_target(
                &fixture.histograms,
                "OptimizationGuide.ModelExecutor.ModelAvailableToLoad"
            ),
            0
        );
    }

    #[test]
    fn model_loading_task_priority_is_best_effort() {
        let fixture = Fixture::new();
        assert_eq!(
            fixture.executor.get_model_loading_task_priority(),
            ModelLoadingTaskPriority::BestEffort
        );
        assert!(null_file_delete_on_task_runner().is_none());
    }

    #[test]
    fn null_model_update() {
        let mut fixture = Fixture::new();
        fixture.executor.set_should_unload_model_on_complete(false);
        fixture.executor.set_should_preload_model(true);
        fixture
            .executor
            .update_model_file(Some(&existing_model_file()));
        fixture.run_until_idle();
        // The model is loaded, so a sync run executes it.
        assert_eq!(
            fixture.executor.send_for_batch_execution_sync(&[1]),
            vec![Some(2)]
        );
        assert_eq!(fixture.executions.get(), 1);
        // No model is available after a null model update, so a sync run gives
        // no output and does not execute.
        fixture.executor.update_model_file(None);
        fixture.run_until_idle();
        assert_eq!(
            fixture.executor.send_for_batch_execution_sync(&[1]),
            vec![None]
        );
        assert_eq!(fixture.executions.get(), 1);
    }

    /// The C++ `TFLiteModelExecutorLoadingThreadTest.ModelExecutionOnLoadingThread`.
    /// The build runs on the loading queue when the feature is on, and on the
    /// execution queue when it is off. The output is the fake model's output.
    #[test]
    fn model_execution_on_loading_thread() {
        for feature_on in [false, true] {
            let mut fixture = Fixture::with(feature_on, true);
            fixture
                .executor
                .update_model_file(Some(&existing_model_file()));
            let output: Rc<RefCell<Option<Option<i32>>>> = Rc::default();
            let sink = Rc::clone(&output);
            fixture.executor.send_for_execution(
                Box::new(move |out| *sink.borrow_mut() = Some(out)),
                TimeTicks::default(),
                3,
            );
            fixture.run_until_idle();
            assert_eq!(*output.borrow(), Some(Some(6)));
            assert_eq!(fixture.builds.get(), 1);
            assert!(!fixture.wrong_build_queue.get());
            assert_eq!(
                status_histogram(
                    &fixture.histograms,
                    "OptimizationGuide.ModelExecutor.ModelLoadedSuccessfully",
                    1
                ),
                1
            );
            assert_eq!(
                fixture.histograms.total(&format!(
                    "OptimizationGuide.ModelExecutor.ModelLoadingDuration2.{}",
                    get_string_name_for_optimization_target(
                        OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD
                    )
                )),
                1
            );
        }
    }

    /// The C++ `TFLiteModelExecutorLoadingThreadTest.PreloadOnLoadingThread`.
    #[test]
    fn preload_on_loading_thread() {
        for feature_on in [false, true] {
            let mut fixture = Fixture::with(feature_on, true);
            fixture.executor.set_should_preload_model(true);
            fixture
                .executor
                .update_model_file(Some(&existing_model_file()));
            fixture.run_until_idle();
            assert_eq!(fixture.builds.get(), 1);
            assert!(!fixture.wrong_build_queue.get());
            assert_eq!(
                status_histogram(
                    &fixture.histograms,
                    "OptimizationGuide.ModelExecutor.ModelLoadedSuccessfully",
                    1
                ),
                1
            );
            fixture.executor.unload_model();
            fixture.run_until_idle();
        }
    }

    /// The C++ `TFLiteModelExecutorLoadingThreadTest.BuildFailure`: a failed
    /// build is reported the same way on either queue.
    #[test]
    fn build_failure_on_loading_thread() {
        for feature_on in [false, true] {
            let mut fixture = Fixture::with(feature_on, false);
            fixture
                .executor
                .update_model_file(Some(&existing_model_file()));
            let output: Rc<RefCell<Option<Option<i32>>>> = Rc::default();
            let sink = Rc::clone(&output);
            fixture.executor.send_for_execution(
                Box::new(move |out| *sink.borrow_mut() = Some(out)),
                TimeTicks::default(),
                3,
            );
            fixture.run_until_idle();
            assert_eq!(*output.borrow(), Some(None));
            assert_eq!(fixture.builds.get(), 1);
            assert!(!fixture.wrong_build_queue.get());
            assert_eq!(
                status_histogram(
                    &fixture.histograms,
                    "OptimizationGuide.ModelExecutor.ExecutionStatus",
                    ExecutionStatus::ErrorModelFileNotValid as i64
                ),
                1
            );
            assert_eq!(
                status_histogram(
                    &fixture.histograms,
                    "OptimizationGuide.ModelExecutor.ModelLoadedSuccessfully",
                    0
                ),
                1
            );
            assert_eq!(
                fixture.histograms.total(&format!(
                    "OptimizationGuide.ModelExecutor.ModelLoadingDuration2.{}",
                    get_string_name_for_optimization_target(
                        OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD
                    )
                )),
                1
            );
        }
    }

    /// The C++ `TFLiteModelExecutorLoadingThreadTest.DestroyHandlerWithInFlightLoading`.
    /// The load is still queued when the executor is destroyed. Its reply is
    /// dropped, and the build runs only if it is on the loading queue.
    #[test]
    fn destroy_handler_with_in_flight_loading() {
        for feature_on in [false, true] {
            let Fixture {
                queues,
                mut executor,
                builds,
                wrong_build_queue,
                ..
            } = Fixture::with(feature_on, true);
            executor.set_should_preload_model(true);
            executor.update_model_file(Some(&existing_model_file()));
            drop(executor);
            run_queues(&queues);
            assert_eq!(builds.get(), usize::from(feature_on));
            assert!(!wrong_build_queue.get());
        }
    }
}

#[cfg(test)]
mod cancelled_tests {
    use super::*;
    use components_optimization_guide_s6::optimization_guide_features::PREVENT_LONG_RUNNING_PREDICTION_MODELS;
    use std::cell::Cell;

    /// The most steps of the watchdog's clock in one run. The timeout is 10 ms,
    /// so a run that reaches this many steps was not cancelled.
    const MAX_CLOCK_STEPS: usize = 1000;

    /// The model of `EnsureCancelledTestTFLiteModelExecutor`: each run starts
    /// uncancelled and runs until it is cancelled.
    struct CancellableTask {
        cancelled: Cell<bool>,
    }

    impl ModelExecutionTask for CancellableTask {
        fn cancel(&self) {
            self.cancelled.set(true);
        }
    }

    /// The backend of the cancel tests. Its watchdog runs on a queue that the
    /// backend gives, so the timer runs while the model runs.
    struct CancellableBackend {
        watchdog_queue: TaskQueue,
    }

    impl TfliteBackend<Vec<f32>, Vec<f32>> for CancellableBackend {
        type Task = CancellableTask;

        fn execute(
            &self,
            task: &CancellableTask,
            out_status: &mut ExecutionStatus,
            _input: &Vec<f32>,
        ) -> Option<Vec<f32>> {
            task.cancelled.set(false);
            // The model runs for 1 ms per step, and the watchdog's timer runs
            // on the same clock. It cancels the run at the timeout.
            for _ in 0..MAX_CLOCK_STEPS {
                if task.cancelled.get() {
                    *out_status = ExecutionStatus::ErrorCancelled;
                    return None;
                }
                self.watchdog_queue
                    .fast_forward_by(TimeDelta::from_millis(1));
            }
            panic!("the watchdog did not cancel the run");
        }

        fn build_model_execution_task_callback(
            &self,
        ) -> BuildModelExecutionTaskCallback<CancellableTask> {
            Rc::new(|_file: &mut File| {
                Ok(Box::new(CancellableTask {
                    cancelled: Cell::new(false),
                }))
            })
        }

        fn watchdog_task_queue(&self) -> Option<TaskQueue> {
            Some(self.watchdog_queue.clone())
        }
    }

    /// The fixture of `CancelledTFLiteModelExecutorTest`: the watchdog is
    /// enabled with a timeout of 10 ms, and the model file is loaded.
    struct Fixture {
        queues: [TaskQueue; 3],
        histograms: Histograms,
        executor: TfliteModelExecutor<Vec<f32>, Vec<f32>, CancellableBackend>,
    }

    impl Fixture {
        fn new() -> Self {
            let histograms = Histograms::default();
            let mut features = FeatureList::default();
            features.set_enabled(&PREVENT_LONG_RUNNING_PREDICTION_MODELS, true);
            features.set_param(
                &PREVENT_LONG_RUNNING_PREDICTION_MODELS,
                "model_execution_timeout_ms",
                "10",
            );
            let mut executor = TfliteModelExecutor::new(
                CancellableBackend {
                    watchdog_queue: TaskQueue::default(),
                },
                features,
                histograms.clone(),
            );
            let queues = [
                TaskQueue::default(),
                TaskQueue::default(),
                TaskQueue::default(),
            ];
            executor.initialize_and_move_to_execution_thread(
                None,
                OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD,
                queues[0].clone(),
                queues[1].clone(),
                queues[2].clone(),
            );
            executor.set_should_preload_model(true);
            executor.update_model_file(Some(
                &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
            ));
            let fixture = Self {
                queues,
                histograms,
                executor,
            };
            fixture.run_until_idle();
            fixture
        }

        fn run_until_idle(&self) {
            // The same loop as the other fixture: each queue runs its tasks.
            let mut ran = true;
            while ran {
                ran = false;
                for queue in &self.queues {
                    if queue.pending_count() > 0 {
                        queue.run_until_idle();
                        ran = true;
                    }
                }
            }
        }
    }

    /// The outputs of a batch run.
    type BatchOutputs = Vec<Option<Vec<f32>>>;

    /// `input`: the 32 x 32 x 3 floats of the C++ test.
    fn input() -> Vec<f32> {
        vec![1.0; 32 * 32 * 3]
    }

    #[test]
    fn runs_too_long() {
        let mut fixture = Fixture::new();
        let result: Rc<RefCell<Option<Option<Vec<f32>>>>> = Rc::default();
        let sink = Rc::clone(&result);
        fixture.executor.send_for_execution(
            Box::new(move |output| *sink.borrow_mut() = Some(output)),
            TimeTicks::default(),
            input(),
        );
        fixture.run_until_idle();

        assert_eq!(*result.borrow(), Some(None));
        assert_eq!(
            fixture
                .histograms
                .samples("OptimizationGuide.ModelExecutor.ExecutionStatus.PainfulPageLoad"),
            vec![ExecutionStatus::ErrorCancelled as i64]
        );
        assert_eq!(
            fixture
                .histograms
                .samples("OptimizationGuide.ModelExecutor.DidTimeout.PainfulPageLoad"),
            vec![1]
        );
    }

    #[test]
    fn batch_runs_too_long() {
        let mut fixture = Fixture::new();
        let result: Rc<RefCell<Option<BatchOutputs>>> = Rc::default();
        let sink = Rc::clone(&result);
        fixture.executor.send_for_batch_execution(
            Box::new(move |outputs| *sink.borrow_mut() = Some(outputs)),
            TimeTicks::default(),
            &[input(), input()],
        );
        fixture.run_until_idle();

        assert_eq!(*result.borrow(), Some(vec![None, None]));
        assert_eq!(
            fixture
                .histograms
                .samples("OptimizationGuide.ModelExecutor.ExecutionStatus.PainfulPageLoad"),
            vec![ExecutionStatus::ErrorCancelled as i64; 2]
        );
        assert_eq!(
            fixture
                .histograms
                .samples("OptimizationGuide.ModelExecutor.DidTimeout.PainfulPageLoad"),
            vec![1, 1]
        );
    }
}
