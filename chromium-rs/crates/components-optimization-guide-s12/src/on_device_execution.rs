// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_execution.{h,cc}`:
//! the state of one `ExecuteModel()` call on the on-device model.
//!
//! The C++ class is owned by its session, and it refers to itself through
//! weak pointers. Here the state is an `Rc`. The pipes keep a `Weak` to it.
//! `Cleanup()` clears the state and marks it invalid, which takes the place of
//! `InvalidateWeakPtrs()`.
//!
//! The `StreamingResponder` disconnect handler of `chromium-mojom` has no custom
//! reason. The disconnect handler therefore reports `GenerateError::kUnknown`,
//! which is what C++ gets when the remote closes without a reason. The reason
//! argument of [`OnDeviceExecution::on_responder_disconnect`] is for when the
//! binding passes one.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_base::token::{Random, SystemRandom};
use chromium_mojom::bindings::{self, Receiver, Remote};
use chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker::OnDeviceFeature;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    AppendOptions, ContextClient, GenerateError, GenerateOptions, HintOptions, ResponseChunk,
    ResponseConstraint, ResponseSummary, Session, StreamingResponder, ToolCall,
};
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::components::optimization_guide::proto::model_quality_metadata::{
    InternalOnDeviceModelExecutionInfo, InternalOnDeviceRequest,
    InternalOnDeviceRequest_RequestOneof, InternalOnDeviceResponse,
    InternalOnDeviceResponse_ResponseOneof, ModelExecutionInfo, OnDeviceModelServiceRequest,
    OnDeviceModelServiceResponse, OnDeviceModelServiceResponseStatus,
};
use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
use components_optimization_guide_s2::multimodal_message::{MultimodalMessage, MultimodalProto};
use components_optimization_guide_s2::on_device_features::get_variant_name;
use components_optimization_guide_s3::on_device_capability::{
    OnDeviceError, OptimizationGuideModelExecutionResultStreamingCallback,
    OptimizationGuideModelStreamingExecutionResult, ResponseCompleteness, StreamingResponse,
};
use components_optimization_guide_s3::response_parser::ResponseParsingError;
use components_optimization_guide_s4::repetition_checker::{
    get_on_device_model_retract_repeats, has_repeating_suffix, NewlineBuffer,
};
use components_optimization_guide_s5::model_execution::on_device_telemetry_logger::{
    OnDeviceRequestTelemetryLogger, Result as TelemetryResult,
};
use components_optimization_guide_s9::on_device_model_feature_adapter::MultimodalRequest;
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;

use crate::on_device_context::{construct_substitution_result, OnDeviceContext, OnDeviceOptions};

/// The name of a request, which is all the adapter reads of a request.
struct TypeNameRequest(String);

impl MultimodalRequest for TypeNameRequest {
    fn get_type_name(&self) -> &str {
        &self.0
    }
}

/// The debug logger, if the logger is alive and debug logs are on.
fn debug_logger(opts: &OnDeviceOptions) -> Option<Rc<OptimizationGuideLogger>> {
    opts.logger
        .as_ref()
        .and_then(Weak::upgrade)
        .filter(|logger| logger.should_enable_debug_logs())
}

/// `OnDeviceExecution` `LogRequest()`.
fn log_request(opts: &OnDeviceOptions, logged_request: &OnDeviceModelServiceRequest) {
    let Some(logger) = debug_logger(opts) else {
        return;
    };
    let context = if logged_request.input_context_string.is_empty() {
        String::new()
    } else {
        format!(
            "with input context of {} tokens:\n{}\n",
            logged_request.input_context_num_tokens_processed, logged_request.input_context_string
        )
    };
    components_optimization_guide_s1::optimization_guide_logger!(
        LogSource::MODEL_EXECUTION,
        Some(&logger)
    )
    .push("Executing model ")
    .push(&context)
    .push("with string:\n")
    .push(&logged_request.execution_string);
}

/// `LogRawResponse()`.
fn log_raw_response(opts: &OnDeviceOptions, feature: OnDeviceFeature, raw_response: &str) {
    let Some(logger) = debug_logger(opts) else {
        return;
    };
    components_optimization_guide_s1::optimization_guide_logger!(
        LogSource::MODEL_EXECUTION,
        Some(&logger)
    )
    .push("Model generates raw response with ")
    .push(format!("{feature:?}"))
    .push(":\n")
    .push(raw_response);
}

/// `LogRepeatedResponse()`.
fn log_repeated_response(opts: &OnDeviceOptions, feature: OnDeviceFeature, repeated: &str) {
    let Some(logger) = debug_logger(opts) else {
        return;
    };
    components_optimization_guide_s1::optimization_guide_logger!(
        LogSource::MODEL_EXECUTION,
        Some(&logger)
    )
    .push("Model generates repeated response with ")
    .push(format!("{feature:?}"))
    .push(":\n")
    .push(repeated);
}

/// `LogResponseHasRepeats()`: the histogram of whether the response repeats.
fn log_response_has_repeats(opts: &OnDeviceOptions, feature: OnDeviceFeature, has_repeats: bool) {
    let name = format!(
        "OptimizationGuide.ModelExecution.OnDeviceResponseHasRepeats.{}",
        get_variant_name(feature)
    );
    opts.histograms.record(&name, i64::from(has_repeats));
}

/// `GenerateExecutionId()`: `on-device:` and a random version 4 UUID in
/// lowercase.
fn generate_execution_id(random: &dyn Random) -> String {
    let high = (random.next_u64() & !0x0000_0000_0000_f000) | 0x0000_0000_0000_4000;
    let low = (random.next_u64() & 0x3fff_ffff_ffff_ffff) | 0x8000_0000_0000_0000;
    let bytes = high.to_be_bytes().into_iter().chain(low.to_be_bytes());
    let mut uuid = String::from("on-device:");
    for (index, byte) in bytes.enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            uuid.push('-');
        }
        uuid.push_str(&format!("{byte:02x}"));
    }
    uuid
}

/// `IsRepetitionTrackedFeature()`.
fn is_repetition_tracked_feature(feature: OnDeviceFeature) -> bool {
    !matches!(feature, OnDeviceFeature::kProofreaderApi)
}

/// The first execution info of `log`, which `ModelExecutionInfo` always has.
///
/// # Panics
///
/// Panics if there is no execution info, as the C++ `CHECK_GT` does.
fn first_execution_info(log: &mut ModelExecutionInfo) -> &mut InternalOnDeviceModelExecutionInfo {
    let info = log
        .on_device_model_execution_info
        .get_or_insert_with(Default::default);
    let Some(first) = info.execution_infos.first_mut() else {
        panic!("the execution log has an execution info");
    };
    first
}

/// `MutableLoggedRequest()`.
fn mutable_logged_request(log: &mut ModelExecutionInfo) -> &mut OnDeviceModelServiceRequest {
    let request = first_execution_info(log)
        .request
        .get_or_insert_with(InternalOnDeviceRequest::default);
    if !matches!(
        request.request,
        Some(InternalOnDeviceRequest_RequestOneof::OnDeviceModelServiceRequest(_))
    ) {
        request.request = Some(
            InternalOnDeviceRequest_RequestOneof::OnDeviceModelServiceRequest(Default::default()),
        );
    }
    match &mut request.request {
        Some(InternalOnDeviceRequest_RequestOneof::OnDeviceModelServiceRequest(logged)) => logged,
        _ => panic!("the request was set above"),
    }
}

/// `MutableLoggedResponse()`.
fn mutable_logged_response(log: &mut ModelExecutionInfo) -> &mut OnDeviceModelServiceResponse {
    let response = first_execution_info(log)
        .response
        .get_or_insert_with(InternalOnDeviceResponse::default);
    if !matches!(
        response.response,
        Some(InternalOnDeviceResponse_ResponseOneof::OnDeviceModelServiceResponse(_))
    ) {
        response.response = Some(
            InternalOnDeviceResponse_ResponseOneof::OnDeviceModelServiceResponse(Default::default()),
        );
    }
    match &mut response.response {
        Some(InternalOnDeviceResponse_ResponseOneof::OnDeviceModelServiceResponse(logged)) => {
            logged
        }
        _ => panic!("the response was set above"),
    }
}

/// The state of an `ExecuteModel()` call. The mojo pipes refer to it with a
/// `Weak`, and `me` is that weak reference to itself.
struct State<M: MultimodalProto + 'static> {
    me: Weak<State<M>>,
    /// False after `Cleanup()`. It plays the role of the invalidated weak pointers.
    valid: Cell<bool>,
    feature: OnDeviceFeature,
    opts: OnDeviceOptions,
    /// The request message.
    last_message: MultimodalMessage<M, AudioBuffer>,
    /// A constraint defining structured output requirements for the response.
    constraint: RefCell<Option<ResponseConstraint>>,
    /// Handles logging for the execution. `None` after `Cleanup()`.
    telemetry_logger: RefCell<Option<OnDeviceRequestTelemetryLogger>>,
    /// Used to log execution information for the request.
    exec_log: RefCell<ModelExecutionInfo>,
    /// Response received so far.
    current_response: RefCell<Vec<u8>>,
    /// How many tokens (response chunks) have been added.
    num_response_tokens: Cell<usize>,
    /// The last position in the response that has been streamed to the responder.
    latest_response_pos: Cell<usize>,
    /// The number of tokens in the returned output.
    output_token_count: Cell<usize>,
    /// The number of tokens in execute portion of the input.
    execute_input_token_count: Cell<usize>,
    /// Incremental wall-clock duration not yet forwarded to `callback`.
    unreported_execution_duration: Cell<TimeDelta>,
    /// A buffer to hold trailing newlines.
    newline_buffer: RefCell<NewlineBuffer>,
    /// Callback to provide the execution result. `None` once a result is sent.
    callback: RefCell<Option<OptimizationGuideModelExecutionResultStreamingCallback>>,
    /// Notifies the owning session that the execution has terminated. It gets
    /// the [`OnDeviceExecution::id`] of the execution that terminated.
    cleanup_callback: RefCell<Option<CleanupCallback>>,
    session: RefCell<Option<Remote<dyn Session>>>,
    receiver: RefCell<Option<Receiver<dyn StreamingResponder>>>,
    context_receiver: RefCell<Option<Receiver<dyn ContextClient>>>,
}

/// The `StreamingResponder` of an execution.
struct ResponderTarget<M: MultimodalProto + 'static>(Weak<State<M>>);

impl<M: MultimodalProto + 'static> StreamingResponder for ResponderTarget<M> {
    fn on_response(&self, chunk: ResponseChunk) {
        if let Some(state) = live(&self.0) {
            state.on_response(chunk);
        }
    }

    fn on_complete(&self, summary: ResponseSummary) {
        if let Some(state) = live(&self.0) {
            state.on_streaming_complete(summary);
        }
    }

    fn on_tool_calls(&self, tool_calls: Vec<ToolCall>) {
        if let Some(state) = live(&self.0) {
            state.on_tool_calls(tool_calls);
        }
    }
}

/// The `ContextClient` of the `Append()` call of an execution.
struct ContextTarget<M: MultimodalProto + 'static>(Weak<State<M>>);

impl<M: MultimodalProto + 'static> ContextClient for ContextTarget<M> {
    fn on_complete(&self, tokens_processed: u32, execution_duration: Option<TimeDelta>) {
        if let Some(state) = live(&self.0) {
            state.on_context_complete(tokens_processed, execution_duration);
        }
    }
}

/// The state behind `weak`, if it still exists and is valid.
fn live<M: MultimodalProto + 'static>(weak: &Weak<State<M>>) -> Option<Rc<State<M>>> {
    weak.upgrade().filter(|state| state.valid.get())
}

/// The cleanup callback of an execution: it gets the execution's id.
type CleanupCallback = Box<dyn FnOnce(usize)>;

/// The state of one `ExecuteModel()` call on the on-device model.
pub struct OnDeviceExecution<M: MultimodalProto + 'static> {
    state: Rc<State<M>>,
}

impl<M: MultimodalProto + 'static> OnDeviceExecution<M> {
    /// Constructs the execution. The execution id is random.
    ///
    /// The C++ `CHECK(telemetry_logger_)` holds by the type of `logger`.
    pub fn new(
        feature: OnDeviceFeature,
        opts: OnDeviceOptions,
        message: MultimodalMessage<M, AudioBuffer>,
        constraint: Option<ResponseConstraint>,
        mut logger: OnDeviceRequestTelemetryLogger,
        callback: OptimizationGuideModelExecutionResultStreamingCallback,
        cleanup_callback: CleanupCallback,
    ) -> Self {
        logger.start_telemetry_timer();
        let mut exec_log = ModelExecutionInfo {
            execution_id: generate_execution_id(&SystemRandom),
            ..Default::default()
        };
        {
            let info = exec_log
                .on_device_model_execution_info
                .get_or_insert_with(Default::default);
            info.execution_infos
                .push(InternalOnDeviceModelExecutionInfo::default());
            info.model_versions = Some(opts.model_versions.clone());
        }
        // If on-device fails for some reason, the result will be changed.
        logger.set_result(TelemetryResult::UsedOnDevice);
        let state = Rc::new_cyclic(|me| State {
            me: me.clone(),
            valid: Cell::new(true),
            feature,
            opts,
            last_message: message,
            constraint: RefCell::new(constraint),
            telemetry_logger: RefCell::new(Some(logger)),
            exec_log: RefCell::new(exec_log),
            current_response: RefCell::new(Vec::new()),
            num_response_tokens: Cell::new(0),
            latest_response_pos: Cell::new(0),
            output_token_count: Cell::new(0),
            execute_input_token_count: Cell::new(0),
            unreported_execution_duration: Cell::new(TimeDelta::ZERO),
            newline_buffer: RefCell::new(NewlineBuffer::default()),
            callback: RefCell::new(Some(callback)),
            cleanup_callback: RefCell::new(Some(cleanup_callback)),
            session: RefCell::new(None),
            receiver: RefCell::new(None),
            context_receiver: RefCell::new(None),
        });
        Self { state }
    }

    /// The id of this execution, which is unique while the execution lives. The
    /// owner passes it on to the cleanup callback.
    pub fn id(&self) -> usize {
        Rc::as_ptr(&self.state) as usize
    }

    /// Another handle to the same execution.
    pub fn clone_handle(&self) -> Self {
        Self {
            state: self.state.clone(),
        }
    }

    /// `BeginExecution()`: processes the request on `context`.
    pub fn begin_execution(&self, context: &OnDeviceContext) {
        self.state.begin_execution(context);
    }

    /// `Cancel()`: cancels the execution.
    pub fn cancel(&self) {
        self.state
            .cancel_pending_response(TelemetryResult::Cancelled, OnDeviceError::Cancelled);
    }

    /// `OnToolCalls()` of the responder: the tool calls are unexpected here.
    pub fn on_tool_calls(&self, tool_calls: Vec<ToolCall>) {
        self.state.on_tool_calls(tool_calls);
    }

    /// `OnResponderDisconnect()`: the responder disconnected with `reason`.
    pub fn on_responder_disconnect(&self, reason: GenerateError) {
        self.state.on_responder_disconnect(reason);
    }
}

impl<M: MultimodalProto + 'static> State<M> {
    /// `MutableLoggedRequest()` and `MutableLoggedResponse()` take the
    /// log for the time of `f`, which must not call back into this state.
    fn with_log<R>(&self, f: impl FnOnce(&mut ModelExecutionInfo) -> R) -> R {
        f(&mut self.exec_log.borrow_mut())
    }

    /// `OnDeviceExecution::BeginExecution()`.
    fn begin_execution(&self, context: &OnDeviceContext) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        let Some(adapter) = self.opts.adapter.as_ref().cloned() else {
            self.cancel_pending_response(
                TelemetryResult::FailedConstructingMessage,
                OnDeviceError::Cancelled,
            );
            return;
        };
        let Some(input) =
            construct_substitution_result(&self.opts, self.last_message.read(), false)
        else {
            self.cancel_pending_response(
                TelemetryResult::FailedConstructingMessage,
                OnDeviceError::Cancelled,
            );
            return;
        };

        // Terminate optional context processing and log the context info.
        // The logged request is taken out while the context fills it, so that
        // no borrow of the log is held during the call.
        let mut logged_request = self.with_log(|log| std::mem::take(mutable_logged_request(log)));
        let (pending_remote, pending_receiver) =
            bindings::pipe::<dyn Session>(&self.opts.task_queue);
        context.clone_session(
            pending_receiver,
            Some(&mut logged_request),
            input.should_ignore_input_context,
        );
        let session = pending_remote.bind();

        logged_request.execution_string = input.to_string_for_display();
        log_request(&self.opts, &logged_request);
        self.with_log(|log| *mutable_logged_request(log) = logged_request);

        let constraint = self
            .constraint
            .borrow_mut()
            .take()
            .or_else(|| adapter.get_response_constraint());
        let options = GenerateOptions {
            max_output_tokens: self.opts.token_limits.max_output_tokens,
            constraint: constraint.clone(),
            ..Default::default()
        };
        if constraint.is_some() {
            session.call(|s: &(dyn Session + 'static)| {
                s.hint(HintOptions {
                    constrained_decoding_hint: true,
                });
            });
        }

        if !input.input.pieces.is_empty() {
            let (pending_context, pending_context_receiver) =
                bindings::pipe::<dyn ContextClient>(&self.opts.task_queue);
            let target = Rc::new(ContextTarget(self.me.clone()));
            *self.context_receiver.borrow_mut() = Some(pending_context_receiver.bind(target));
            let append_options = AppendOptions {
                input: input.input,
                max_tokens: self.opts.token_limits.max_execute_tokens,
                ..Default::default()
            };
            session.call(move |s: &(dyn Session + 'static)| {
                s.append(append_options, Some(pending_context));
            });
        }

        let (pending_responder, pending_responder_receiver) =
            bindings::pipe::<dyn StreamingResponder>(&self.opts.task_queue);
        let responder = pending_responder_receiver.bind(Rc::new(ResponderTarget(self.me.clone())));
        let me = self.me.clone();
        responder.set_disconnect_handler(move || {
            if let Some(state) = live(&me) {
                state.on_responder_disconnect(GenerateError::kUnknown);
            }
        });
        *self.receiver.borrow_mut() = Some(responder);
        session.call(move |s: &(dyn Session + 'static)| s.generate(options, pending_responder));
        *self.session.borrow_mut() = Some(session);
    }

    /// `OnResponse()` of the `StreamingResponder`.
    fn on_response(&self, chunk: ResponseChunk) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        let first = self.current_response.borrow().is_empty();
        if first {
            let mut telemetry = self.telemetry_logger.borrow_mut();
            if let Some(telemetry) = telemetry.as_mut() {
                telemetry.record_first_response();
                let millis = telemetry.get_time_to_first_response().in_millis();
                self.with_log(|log| {
                    mutable_logged_response(log).time_to_first_response_millis = millis
                });
            }
        }

        if !self.add_execution_duration(chunk.execution_duration) {
            return;
        }

        let trimmed = self
            .newline_buffer
            .borrow_mut()
            .append(chunk.text.as_bytes());
        if trimmed.text.is_empty() {
            return;
        }
        self.current_response
            .borrow_mut()
            .extend_from_slice(&trimmed.text);
        self.num_response_tokens.set(
            self.num_response_tokens
                .get()
                .saturating_add(trimmed.num_tokens),
        );

        let repeats = {
            let response = self.current_response.borrow();
            is_repetition_tracked_feature(self.feature) && has_repeating_suffix(response.as_slice())
        };
        if repeats {
            // If a repeat is detected, halt the response, and cancel or finish early.
            *self.receiver.borrow_mut() = None;
            self.with_log(|log| mutable_logged_response(log).has_repeats = true);
            if get_on_device_model_retract_repeats() {
                let repeated =
                    String::from_utf8_lossy(&self.current_response.borrow()).into_owned();
                log_repeated_response(&self.opts, self.feature, &repeated);
                self.with_log(|log| {
                    mutable_logged_response(log).status =
                        OnDeviceModelServiceResponseStatus::ON_DEVICE_MODEL_SERVICE_RESPONSE_STATUS_RETRACTED;
                });
                self.cancel_pending_response(
                    TelemetryResult::ResponseHadRepeats,
                    OnDeviceError::ResponseLowQuality,
                );
                return;
            }
            // Artificially send the OnComplete event to finish processing.
            self.on_streaming_complete(ResponseSummary::default());
            return;
        }

        self.maybe_parse_response(ResponseCompleteness::Partial);
    }

    /// `OnComplete()` of the `StreamingResponder`.
    fn on_streaming_complete(&self, summary: ResponseSummary) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        if !self.add_execution_duration(summary.execution_duration) {
            return;
        }
        // Suppress the expected disconnect.
        *self.receiver.borrow_mut() = None;

        let has_repeats = self.with_log(|log| mutable_logged_response(log).has_repeats);
        log_response_has_repeats(&self.opts, self.feature, has_repeats);
        let num_tokens = u32::try_from(self.num_response_tokens.get()).unwrap_or(u32::MAX);
        let mut telemetry = self.telemetry_logger.borrow_mut();
        if let Some(telemetry) = telemetry.as_mut() {
            telemetry.record_completion(num_tokens);
            let millis = telemetry.get_time_to_completion().in_millis();
            self.with_log(|log| mutable_logged_response(log).time_to_completion_millis = millis);
        }
        drop(telemetry);

        self.output_token_count
            .set(summary.output_token_count as usize);
        self.opts.model_client.on_response_completed();
        self.maybe_parse_response(ResponseCompleteness::Complete);
    }

    /// `OnToolCalls()` of the `StreamingResponder`. Tool calls are unexpected in
    /// the optimization guide path, since it never declares tools. The
    /// responder pipe is closed, which is what `ReportBadMessage()` does in C++.
    fn on_tool_calls(&self, _tool_calls: Vec<ToolCall>) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        *self.receiver.borrow_mut() = None;
        self.cancel_pending_response(
            TelemetryResult::DisconnectAndCancel,
            OnDeviceError::GenericFailure,
        );
    }

    /// `OnComplete()` of the `ContextClient`.
    fn on_context_complete(&self, tokens_processed: u32, execution_duration: Option<TimeDelta>) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        if !self.add_execution_duration(execution_duration) {
            return;
        }
        self.execute_input_token_count
            .set(tokens_processed as usize);
        self.with_log(|log| {
            mutable_logged_request(log).execution_num_tokens_processed = tokens_processed
        });
    }

    /// `OnResponderDisconnect()`: the responder went away. The receiver is
    /// reset first, since `OnComplete()` resets it too. So the response is
    /// incomplete, and the service crashed, failed or evicted the model.
    fn on_responder_disconnect(&self, reason: GenerateError) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        *self.receiver.borrow_mut() = None;
        match reason {
            GenerateError::kUnknown => {
                self.cancel_pending_response(
                    TelemetryResult::DisconnectAndCancel,
                    OnDeviceError::Cancelled,
                );
            }
            GenerateError::kInvalidConstraint | GenerateError::kContextWindowExceeded => {
                self.cancel_pending_response(
                    TelemetryResult::FailedConstructingMessage,
                    OnDeviceError::InvalidRequest,
                );
            }
        }
    }

    /// `MaybeParseResponse()`: parses the latest raw output, if the adapter
    /// parses this kind of response. Leads to `on_parsed_response()`.
    fn maybe_parse_response(&self, completeness: ResponseCompleteness) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        let Some(adapter) = self.opts.adapter.as_ref().cloned() else {
            return;
        };
        if !adapter.should_parse_response(completeness) {
            return;
        }
        let response = self.current_response.borrow().clone();
        let text = String::from_utf8_lossy(&response).into_owned();
        log_raw_response(&self.opts, self.feature, &text);
        self.with_log(|log| mutable_logged_response(log).output_string = text);
        let previous_response_pos = self.latest_response_pos.get();
        self.latest_response_pos.set(response.len());
        let me = self.me.clone();
        let request = TypeNameRequest(self.last_message.get_type_name().to_owned());
        adapter.parse_response(
            &request,
            &response,
            previous_response_pos,
            Box::new(move |output| {
                if let Some(state) = live(&me) {
                    state.on_parsed_response(completeness, output);
                }
            }),
        );
    }

    /// `OnParsedResponse()`.
    fn on_parsed_response(
        &self,
        completeness: ResponseCompleteness,
        output: Result<ProtoAny, ResponseParsingError>,
    ) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        let output = match output {
            Ok(output) => output,
            Err(ResponseParsingError::RejectedPii) => {
                self.with_log(|log| {
                    mutable_logged_response(log).status =
                        OnDeviceModelServiceResponseStatus::ON_DEVICE_MODEL_SERVICE_RESPONSE_STATUS_RETRACTED;
                });
                self.cancel_pending_response(
                    TelemetryResult::ContainedPii,
                    OnDeviceError::Filtered,
                );
                return;
            }
            Err(ResponseParsingError::InvalidConfiguration | ResponseParsingError::Failed) => {
                self.cancel_pending_response(
                    TelemetryResult::FailedConstructingResponseMessage,
                    OnDeviceError::ResponseParsingFailed,
                );
                return;
            }
        };
        if completeness == ResponseCompleteness::Partial {
            self.send_partial_response_callback(&output);
            return;
        }
        self.send_success_completion_callback(&output);
    }

    /// `CancelPendingResponse()`: sends an error result, and terminates the
    /// on-device processing as healthy.
    fn cancel_pending_response(&self, result: TelemetryResult, error: OnDeviceError) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        // The callback is moved out, as `std::move(callback_).Run()` does, so a
        // call back into this state finds no callback.
        let Some(callback) = self.callback.borrow_mut().take() else {
            return;
        };
        if let Some(telemetry) = self.telemetry_logger.borrow_mut().as_mut() {
            telemetry.set_result(result);
        }
        self.with_log(|log| log.model_execution_error_enum = error as u32);
        let info = std::mem::take(&mut *self.exec_log.borrow_mut());
        let duration = self.take_unreported_duration();
        callback(OptimizationGuideModelStreamingExecutionResult::new(
            Err(error),
            true,
            Some(Box::new(info)),
            duration,
        ));
        self.cleanup();
    }

    /// `SendPartialResponseCallback()`: streams the output, and does not
    /// terminate the processing.
    fn send_partial_response_callback(&self, success_response_metadata: &ProtoAny) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        let Some(callback) = self.callback.borrow().clone() else {
            return;
        };
        let duration = self.take_unreported_duration();
        callback(OptimizationGuideModelStreamingExecutionResult::new(
            Ok(StreamingResponse {
                response: success_response_metadata.clone(),
                is_complete: false,
                input_token_count: 0,
                output_token_count: 0,
            }),
            true,
            None,
            duration,
        ));
    }

    /// `SendSuccessCompletionCallback()`: sends the final output, and terminates
    /// the processing as healthy.
    fn send_success_completion_callback(&self, success_response_metadata: &ProtoAny) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        self.with_log(|log| {
            mutable_logged_response(log).status =
                OnDeviceModelServiceResponseStatus::ON_DEVICE_MODEL_SERVICE_RESPONSE_STATUS_SUCCESS;
        });
        let Some(callback) = self.callback.borrow_mut().take() else {
            return;
        };
        let info = std::mem::take(&mut *self.exec_log.borrow_mut());
        let duration = self.take_unreported_duration();
        callback(OptimizationGuideModelStreamingExecutionResult::new(
            Ok(StreamingResponse {
                response: success_response_metadata.clone(),
                is_complete: true,
                input_token_count: self.execute_input_token_count.get(),
                output_token_count: self.output_token_count.get(),
            }),
            true,
            Some(Box::new(info)),
            duration,
        ));
        self.cleanup();
    }

    /// `Cleanup()`: releases all held resources, and tells the owner that this
    /// object is safe to destroy.
    fn cleanup(&self) {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        self.valid.set(false);
        let session = self.session.borrow_mut().take();
        drop(session);
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);
        let context_receiver = self.context_receiver.borrow_mut().take();
        drop(context_receiver);
        let callback = self.callback.borrow_mut().take();
        drop(callback);
        *self.exec_log.borrow_mut() = ModelExecutionInfo::default();
        self.current_response.borrow_mut().clear();
        let logger = self.telemetry_logger.borrow_mut().take();
        drop(logger);
        let cleanup = self.cleanup_callback.borrow_mut().take();
        if let Some(cleanup) = cleanup {
            cleanup(std::ptr::from_ref(self) as usize);
        }
    }

    /// Returns the unreported duration, and resets it to zero.
    fn take_unreported_duration(&self) -> TimeDelta {
        self.unreported_execution_duration.replace(TimeDelta::ZERO)
    }

    /// `AddExecutionDuration()`: validates and adds `duration`. Returns false,
    /// and cancels, if `duration` is negative or infinite.
    fn add_execution_duration(&self, duration: Option<TimeDelta>) -> bool {
        // Keeps the state alive while callbacks run, as the C++ `self` does.
        let _keep = self.me.upgrade();
        let Some(duration) = duration else {
            return true;
        };
        if duration < TimeDelta::ZERO || duration.is_infinite() {
            // C++ calls mojo::ReportBadMessage() here, which closes the pipe.
            *self.receiver.borrow_mut() = None;
            self.cancel_pending_response(
                TelemetryResult::DisconnectAndCancel,
                OnDeviceError::GenericFailure,
            );
            return false;
        }
        if duration > TimeDelta::ZERO {
            let total = self.unreported_execution_duration.get() + duration;
            self.unreported_execution_duration.set(total);
        }
        true
    }
}

impl<M: MultimodalProto + 'static> Drop for State<M> {
    /// `~OnDeviceExecution()`: a request that is destroyed while it waits.
    fn drop(&mut self) {
        if self.callback.get_mut().is_some() {
            if let Some(telemetry) = self.telemetry_logger.get_mut().as_mut() {
                telemetry.record_destroyed_while_waiting();
            }
        }
    }
}
