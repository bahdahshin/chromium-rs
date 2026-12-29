// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/session_impl.{h,cc}`:
//! the session that uses either the on-device model or, when it is not
//! usable, the server.
//!
//! The C++ class is a `OnDeviceSession`. In this port the class has the same
//! methods as inherent methods, generic over the request type `M`. The trait
//! of `components-optimization-guide-s3` cannot be implemented here: its
//! `MultimodalMessage` and `MultimodalMessageReadView` are marker traits that
//! carry no data, so a request could not be read through `dyn`.
//!
//! The callbacks that C++ wraps with `WrapCallbackWithDefaultInvokeIfNotRun`
//! run when they are dropped without being called, with the default value.
//! The callback of `SetInput()` runs as a task of the session's queue. The other
//! callbacks run on the stack that calls them, not posted to the current task.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::components::optimization_guide::public::mojom::model_broker::OnDeviceFeature;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    Input, InputPiece, Priority, ResponseConstraint, Session,
};
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use components_optimization_guide_s1::on_device_model_names::OnDeviceBaseModel;
use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
use components_optimization_guide_s2::multimodal_message::{
    MultimodalMessage, MultimodalMessageReadView, MultimodalProto,
};
use components_optimization_guide_s2::on_device_features::get_variant_name;
use components_optimization_guide_s3::on_device_capability::{
    OnDeviceError, OptimizationGuideModelExecutionResultStreamingCallback,
    OptimizationGuideModelScoreCallback, OptimizationGuideModelSizeInTokenCallback,
    OptimizationGuideModelStreamingExecutionResult, SamplingParams, TokenLimits,
};
use components_optimization_guide_s5::model_execution::on_device_telemetry_logger::{
    OnDeviceRequestTelemetryLogger, Telemetry, TicksClock,
};
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;
use services_webnn_s1::on_device_model_capabilities::Capabilities;

use crate::on_device_context::{construct_substitution_result, OnDeviceContext, SetInputCallback};
use crate::on_device_execution::OnDeviceExecution;

/// Possible outcomes of `AddContext()`. Maps to the histogram enum
/// `OptimizationGuideOnDeviceAddContextResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum AddContextResult {
    UsingServer = 0,
    UsingOnDevice = 1,
    FailedConstructingInput = 2,
}

impl AddContextResult {
    /// `kMaxValue`: insert new values before this line.
    pub const MAX_VALUE: Self = Self::FailedConstructingInput;
}

/// A callback that runs its value when it is called, and the default value when
/// it is dropped without being called. This is
/// `WrapCallbackWithDefaultInvokeIfNotRun`.
pub struct DefaultInvoke<T: 'static> {
    callback: Option<Box<dyn FnOnce(T)>>,
    fallback: Option<T>,
}

impl<T: 'static> DefaultInvoke<T> {
    /// Wraps `callback`, which gets `fallback` if it is dropped unrun.
    pub fn new(callback: Box<dyn FnOnce(T)>, fallback: T) -> Self {
        Self {
            callback: Some(callback),
            fallback: Some(fallback),
        }
    }

    /// Runs the callback with `value`.
    pub fn run(mut self, value: T) {
        if let Some(callback) = self.callback.take() {
            callback(value);
        }
    }
}

impl<T: 'static> Drop for DefaultInvoke<T> {
    fn drop(&mut self) {
        if let (Some(callback), Some(fallback)) = (self.callback.take(), self.fallback.take()) {
            callback(fallback);
        }
    }
}

/// `WrapCallbackWithDefaultInvokeIfNotRun` of a `SetInputCallback`, with
/// `OnDeviceError::kCancelled`.
fn wrap_set_input_callback(callback: SetInputCallback) -> SetInputCallback {
    // The `DefaultInvoke` is owned by the returned closure, so that dropping the
    // closure without a call runs the callback with `Cancelled`.
    let wrapped = DefaultInvoke::new(callback, Err(OnDeviceError::Cancelled));
    Box::new(move |result| wrapped.run(result))
}

/// The callback of `SetInput()` that runs as a task of a queue. Its drop
/// without a result posts the `Cancelled` result, as the default invoke of the
/// C++ callback does.
struct PostedSetInputCallback {
    queue: TaskQueue,
    callback: Option<SetInputCallback>,
}

impl PostedSetInputCallback {
    /// Posts `result` to the queue, to run the callback there.
    fn post(&mut self, result: Result<usize, OnDeviceError>) {
        if let Some(callback) = self.callback.take() {
            let wrapped = wrap_set_input_callback(callback);
            let _ = self.queue.post(move || wrapped(result));
        }
    }
}

impl Drop for PostedSetInputCallback {
    fn drop(&mut self) {
        self.post(Err(OnDeviceError::Cancelled));
    }
}

/// The system clock, read as `base::TimeTicks::Now()`. The ticks count from the
/// first read, plus one microsecond, so that no read is the null time.
struct SystemTicksClock;

impl TicksClock for SystemTicksClock {
    fn now(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let start = START.get_or_init(Instant::now);
        let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX - 1);
        TimeTicks::from_origin(TimeDelta::from_micros(micros.saturating_add(1)))
    }
}

/// `LogSessionCreation()`.
fn log_session_creation(logger: Option<&Rc<OptimizationGuideLogger>>, feature: OnDeviceFeature) {
    let Some(logger) = logger.filter(|logger| logger.should_enable_debug_logs()) else {
        return;
    };
    components_optimization_guide_s1::optimization_guide_logger!(
        chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource::MODEL_EXECUTION,
        Some(logger)
    )
    .push("Starting on-device session for ")
    .push(format!("{feature:?}"));
}

/// `LogSessionTermination()`.
fn log_session_termination(
    logger: Option<&Rc<OptimizationGuideLogger>>,
    feature: OnDeviceFeature,
    reason: &str,
) {
    let Some(logger) = logger.filter(|logger| logger.should_enable_debug_logs()) else {
        return;
    };
    components_optimization_guide_s1::optimization_guide_logger!(
        chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource::MODEL_EXECUTION,
        Some(logger)
    )
    .push("Terminated on-device session for ")
    .push(format!("{feature:?}"))
    .push(" (Reason: ")
    .push(reason)
    .push(")");
}

/// `OnDeviceExecutionTerminated()`: the execution `execution_id` has terminated,
/// so it is released. In C++ a replaced execution is destroyed, and its weak
/// pointer is then invalid, so its cleanup does nothing. Here the execution is
/// released only while it is still the pending one.
fn on_device_execution_terminated<M: MultimodalProto + 'static>(
    cell: &RefCell<Option<OnDeviceExecution<M>>>,
    execution_id: usize,
) {
    let finished = {
        let mut pending = cell.borrow_mut();
        if pending
            .as_ref()
            .is_some_and(|execution| execution.id() == execution_id)
        {
            pending.take()
        } else {
            None
        }
    };
    drop(finished);
}

/// The session of one feature. It holds the request context, the on-device
/// context when the on-device model may be used, and the one execution that is
/// pending.
pub struct SessionImpl<M: MultimodalProto + 'static> {
    feature: OnDeviceFeature,
    /// The request context of the session.
    context: RefCell<MultimodalMessage<M, AudioBuffer>>,
    /// When the context was set, or `None` after the first execution.
    context_start_time: Cell<Option<TimeTicks>>,
    /// Manages the on-device session holding the processed context. If this is
    /// `None`, on-device executions cannot be started.
    on_device_context: RefCell<Option<Rc<OnDeviceContext>>>,
    /// Manages the state of the ongoing on-device execution. The execution
    /// removes itself from here when it terminates.
    on_device_execution: Rc<RefCell<Option<OnDeviceExecution<M>>>>,
    /// Params used to control output sampling for the on device model.
    sampling_params: SamplingParams,
    /// Capabilities for this session of the on device model.
    capabilities: Capabilities,
    base_model: OnDeviceBaseModel,
    histograms: Histograms,
    clock: Rc<dyn TicksClock>,
    /// The queue that the callbacks of `set_input()` run on, as
    /// `BindPostTaskToCurrentDefault()` posts them. `None` for a session without
    /// options, whose callbacks run where they are called.
    task_queue: Option<TaskQueue>,
}

impl<M: MultimodalProto + 'static> SessionImpl<M> {
    /// Constructs a session that uses the on-device model options of
    /// `on_device_opts`, and prewarms its session when the model may be used.
    ///
    /// # Panics
    ///
    /// Panics if `on_device_opts` has no sampling params.
    pub fn new(
        feature: OnDeviceFeature,
        on_device_opts: crate::on_device_context::OnDeviceOptions,
    ) -> Self {
        let sampling_params = on_device_opts
            .session_params
            .sampling_params
            .expect("the session params have sampling params");
        let task_queue = on_device_opts.task_queue.clone();
        let session = Self {
            feature,
            context: RefCell::new(MultimodalMessage::default()),
            context_start_time: Cell::new(None),
            on_device_context: RefCell::new(None),
            on_device_execution: Rc::new(RefCell::new(None)),
            sampling_params,
            capabilities: on_device_opts.session_params.capabilities.clone(),
            base_model: on_device_opts.base_model,
            histograms: on_device_opts.histograms.clone(),
            clock: Rc::new(SystemTicksClock),
            task_queue: Some(task_queue),
        };
        if on_device_opts.should_use() {
            log_session_creation(
                on_device_opts
                    .logger
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                    .as_ref(),
                feature,
            );
            let context = Rc::new(OnDeviceContext::new(on_device_opts, feature));
            // Prewarm the initial session to make sure the service is started.
            context.get_or_create_session();
            *session.on_device_context.borrow_mut() = Some(context);
        }
        session
    }

    /// Constructs a session without on-device options: it cannot use the model
    /// until it is cloned from a session that can. Its histograms are not
    /// shared with other sessions.
    pub fn without_options(
        feature: OnDeviceFeature,
        sampling_params: SamplingParams,
        base_model: OnDeviceBaseModel,
    ) -> Self {
        Self {
            feature,
            context: RefCell::new(MultimodalMessage::default()),
            context_start_time: Cell::new(None),
            on_device_context: RefCell::new(None),
            on_device_execution: Rc::new(RefCell::new(None)),
            sampling_params,
            capabilities: Capabilities::default(),
            base_model,
            histograms: Histograms::default(),
            clock: Rc::new(SystemTicksClock),
            task_queue: None,
        }
    }

    /// `GetTokenLimits()`: the limits of the on-device context, or the zero
    /// limits without one.
    pub fn get_token_limits(&self) -> TokenLimits {
        match self.on_device_context() {
            Some(context) => context.opts().token_limits,
            None => TokenLimits::default(),
        }
    }

    /// `GetOnDeviceFeatureMetadata()`: the feature metadata of the adapter.
    /// `None` without an on-device context or adapter.
    pub fn get_on_device_feature_metadata(&self) -> Option<ProtoAny> {
        let context = self.on_device_context()?;
        let adapter = context.opts().adapter.as_ref()?;
        Some(adapter.get_feature_metadata().clone())
    }

    /// `SetInput()`: sets the request context. The callback gets the number of
    /// tokens of the context, or an error. The histogram of the result is
    /// recorded.
    pub fn set_input(
        &self,
        request: MultimodalMessage<M, AudioBuffer>,
        callback: Option<SetInputCallback>,
    ) {
        let result = self.add_context_impl(request, callback);
        self.histograms.record(
            &format!(
                "OptimizationGuide.ModelExecution.OnDeviceAddContextResult.{}",
                get_variant_name(self.feature)
            ),
            result as i64,
        );
    }

    /// `AddContext()`: sets the request context from `request_metadata`, with no
    /// callback.
    pub fn add_context(&self, request_metadata: &M) {
        self.set_input(
            MultimodalMessage::from_initial_message(request_metadata),
            None,
        );
    }

    /// `BindPostTaskToCurrentDefault()` of the callback of `SetInput()`: the
    /// callback runs as a task of the queue of the session, never on the stack
    /// that calls `SetInput()`. Dropping the callback unrun posts `Cancelled`.
    fn post_set_input_callback(&self, callback: SetInputCallback) -> SetInputCallback {
        match self.task_queue.clone() {
            Some(queue) => {
                let mut posted = PostedSetInputCallback {
                    queue,
                    callback: Some(callback),
                };
                Box::new(move |result| posted.post(result))
            }
            None => wrap_set_input_callback(callback),
        }
    }

    /// `AddContextImpl()`.
    fn add_context_impl(
        &self,
        request: MultimodalMessage<M, AudioBuffer>,
        callback: Option<SetInputCallback>,
    ) -> AddContextResult {
        let callback = callback.map(|callback| self.post_set_input_callback(callback));
        *self.context.borrow_mut() = request;
        self.context_start_time.set(Some(self.clock.now()));

        // Cancel any pending response. The execution is taken out first, so
        // that no borrow is held while its callback runs.
        let pending = self.on_device_execution.borrow_mut().take();
        if let Some(pending) = pending {
            pending.cancel();
        }

        if !self.should_use_on_device_model() {
            self.destroy_on_device_state("On-device model disabled or blocked");
            return AddContextResult::UsingServer;
        }
        let Some(context) = self.on_device_context() else {
            return AddContextResult::UsingServer;
        };
        // The message is copied, so that no borrow of the context is held while
        // the callbacks of `set_input()` can run.
        let message = self.context.borrow().clone_message();
        let callback: SetInputCallback = callback.unwrap_or_else(|| Box::new(|_| {}));
        if !context.set_input(message.read(), callback) {
            // Use the server if the input cannot be constructed.
            self.destroy_on_device_state("Failed to construct input context prompt");
            return AddContextResult::FailedConstructingInput;
        }
        AddContextResult::UsingOnDevice
    }

    /// `Score()`: the probability score of the first token of `text`. The
    /// callback gets `None` if the on-device model cannot be used.
    pub fn score(&self, text: &str, callback: OptimizationGuideModelScoreCallback) {
        // Fail if not using on device, or if no session was started yet.
        let Some(context) = self.on_device_context().filter(|context| context.can_use()) else {
            callback(None);
            return;
        };
        context.get_or_create_session();
        let callback = DefaultInvoke::new(callback, None);
        let text = text.to_owned();
        context.post_to_session(move |session: &(dyn Session + 'static)| {
            session.score(text, Box::new(move |score: f32| callback.run(Some(score))));
        });
    }

    /// `ExecuteModel()`: executes the model on `request_metadata`, and streams
    /// the result to `callback`.
    pub fn execute_model(
        &self,
        request_metadata: &M,
        callback: OptimizationGuideModelExecutionResultStreamingCallback,
    ) {
        self.execute_model_with_response_constraint(request_metadata, None, callback);
    }

    /// `ExecuteModelWithResponseConstraint()`.
    pub fn execute_model_with_response_constraint(
        &self,
        request_metadata: &M,
        constraint: Option<ResponseConstraint>,
        callback: OptimizationGuideModelExecutionResultStreamingCallback,
    ) {
        // The logger is made first, as in C++: its result is recorded when it is
        // dropped, which is also when the request is not run on device.
        let telemetry = Telemetry {
            histograms: self.histograms.clone(),
            clock: self.clock.clone(),
        };
        let logger = OnDeviceRequestTelemetryLogger::with_base_model(
            telemetry,
            self.feature,
            self.base_model,
        );

        // Log the time that the context had for processing, if this is the first
        // request after the context was added.
        if let Some(start) = self.context_start_time.get() {
            let elapsed = self.clock.now() - start;
            self.histograms.record(
                &format!(
                    "OptimizationGuide.ModelExecution.ContextStartToExecutionTime.{}",
                    get_variant_name(self.feature)
                ),
                elapsed.in_millis(),
            );
            // Only the first request after adding context is logged.
            self.context_start_time.set(None);
        }

        let merged_request = self.context.borrow().merge(request_metadata);
        let Some(context) = self.on_device_context().filter(|context| context.can_use()) else {
            self.destroy_on_device_state("On-device model disabled or blocked");
            callback(OptimizationGuideModelStreamingExecutionResult::new(
                Err(OnDeviceError::GenericFailure),
                true,
                None,
                TimeDelta::ZERO,
            ));
            drop(logger);
            return;
        };

        let pending = self.on_device_execution.borrow_mut().take();
        if let Some(pending) = pending {
            pending.cancel();
        }

        // When the execution terminates, it removes itself from this session.
        let cell = Rc::downgrade(&self.on_device_execution);
        let cleanup = Box::new(move |execution_id: usize| {
            if let Some(cell) = cell.upgrade() {
                on_device_execution_terminated(&cell, execution_id);
            }
        });
        let execution = OnDeviceExecution::new(
            self.feature,
            context.opts().clone(),
            merged_request,
            constraint,
            logger,
            callback,
            cleanup,
        );
        // The execution is stored before it begins, as `emplace()` does in C++.
        let handle = execution.clone_handle();
        *self.on_device_execution.borrow_mut() = Some(execution);
        handle.begin_execution(&context);
    }

    /// `GetSizeInTokens()`: the size of `text` in tokens. The callback gets
    /// `None` if the on-device model cannot be used.
    pub fn get_size_in_tokens(
        &self,
        text: &str,
        callback: OptimizationGuideModelSizeInTokenCallback,
    ) {
        if !self.should_use_on_device_model() {
            callback(None);
            return;
        }
        let input = Input {
            pieces: vec![InputPiece::Text(text.to_owned())],
        };
        self.get_size_in_tokens_for_input(input, callback);
    }

    /// `GetExecutionInputSizeInTokens()`: the size of the execution input of
    /// `request_metadata` in tokens.
    pub fn get_execution_input_size_in_tokens(
        &self,
        request_metadata: MultimodalMessageReadView<'_, M, AudioBuffer>,
        callback: OptimizationGuideModelSizeInTokenCallback,
    ) {
        if !self.should_use_on_device_model() {
            callback(None);
            return;
        }
        let Some(context) = self.on_device_context() else {
            callback(None);
            return;
        };
        let Some(input) = construct_substitution_result(context.opts(), request_metadata, false)
        else {
            callback(None);
            return;
        };
        self.get_size_in_tokens_for_input(input.input, callback);
    }

    /// `GetInputSizeInTokens()`: the size of the context and the execution input
    /// of `request_metadata` together, in tokens.
    pub fn get_input_size_in_tokens(
        &self,
        request_metadata: MultimodalMessageReadView<'_, M, AudioBuffer>,
        callback: OptimizationGuideModelSizeInTokenCallback,
    ) {
        if !self.should_use_on_device_model() {
            callback(None);
            return;
        }
        let Some(context) = self.on_device_context() else {
            callback(None);
            return;
        };
        let Some(execute_input) =
            construct_substitution_result(context.opts(), request_metadata, false)
        else {
            callback(None);
            return;
        };
        let Some(context_input) =
            construct_substitution_result(context.opts(), request_metadata, true)
        else {
            callback(None);
            return;
        };
        let mut pieces = context_input.input.pieces;
        pieces.extend(execute_input.input.pieces);
        let input = Input { pieces };
        self.get_size_in_tokens_for_input(input, callback);
    }

    /// `GetSamplingParams()`.
    pub fn get_sampling_params(&self) -> SamplingParams {
        self.sampling_params
    }

    /// `GetCapabilities()`.
    pub fn get_capabilities(&self) -> Capabilities {
        self.capabilities.clone()
    }

    /// `GetBaseModel()`.
    pub fn get_base_model(&self) -> OnDeviceBaseModel {
        self.base_model
    }

    /// `Clone()`: a session with the same context, and with a clone of the
    /// on-device context when the model may be used. Its capabilities are the
    /// empty set, as the C++ constructor leaves them.
    pub fn clone_session(&self) -> Self {
        let mut session =
            Self::without_options(self.feature, self.sampling_params, self.base_model);
        session.histograms = self.histograms.clone();
        session.clock = self.clock.clone();
        session.task_queue = self.task_queue.clone();
        *session.context.borrow_mut() = self.context.borrow().clone_message();
        session
            .context_start_time
            .set(self.context_start_time.get());
        if let Some(context) = self.on_device_context().filter(|context| context.can_use()) {
            *session.on_device_context.borrow_mut() = Some(Rc::new(*context.clone_context()));
        }
        session
    }

    /// `SetPriority()`: sets the priority of the session and its clones.
    pub fn set_priority(&self, priority: Priority) {
        if let Some(context) = self.on_device_context() {
            context.set_priority(priority);
        }
    }

    /// `ShouldUseOnDeviceModel()`: whether the on-device model may be used.
    pub fn should_use_on_device_model(&self) -> bool {
        self.on_device_context()
            .is_some_and(|context| context.can_use())
    }

    /// `DestroyOnDeviceState()`: drops the on-device context, and logs the
    /// `reason`.
    fn destroy_on_device_state(&self, reason: &str) {
        let context = self.on_device_context.borrow_mut().take();
        if let Some(context) = context {
            log_session_termination(
                context
                    .opts()
                    .logger
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                    .as_ref(),
                self.feature,
                reason,
            );
        }
    }

    /// `GetSizeInTokensForInput()`: counts the tokens of `input`, with no round
    /// trip for an empty input. The callback gets `None` if the session fails.
    fn get_size_in_tokens_for_input(
        &self,
        input: Input,
        callback: OptimizationGuideModelSizeInTokenCallback,
    ) {
        if input.pieces.is_empty() {
            // Nothing to tokenize, so skip the round trip to the model.
            callback(Some(0));
            return;
        }
        let Some(context) = self.on_device_context() else {
            callback(None);
            return;
        };
        context.get_or_create_session();
        let callback = DefaultInvoke::new(callback, None);
        context.post_to_session(move |session: &(dyn Session + 'static)| {
            session.get_size_in_tokens(input, Box::new(move |size: u32| callback.run(Some(size))));
        });
    }

    /// The on-device context, shared so that no borrow of the cell is held while
    /// a callback runs.
    fn on_device_context(&self) -> Option<Rc<OnDeviceContext>> {
        self.on_device_context.borrow().clone()
    }
}

impl<M: MultimodalProto + 'static> Drop for SessionImpl<M> {
    /// `~SessionImpl()`.
    fn drop(&mut self) {
        self.destroy_on_device_state("Session destroyed");
    }
}

#[cfg(test)]
mod tests;
