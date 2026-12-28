// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/on_device_model_mojom_impl.h` and
//! `on_device_model_mojom_impl.cc`.
//!
//! [`OnDeviceModelMojomImpl`] implements the `OnDeviceModel` mojom interface.
//! It owns a loaded [`BackendModel`], queues the requests that touch it (one
//! at a time, foreground sessions first), and keeps the sessions and the
//! receivers. It unloads the model after an idle timeout.
//!
//! Ownership: the C++ objects hold raw or weak pointers to each other. Here
//! the receivers and the sessions hold only `Weak` references to the objects
//! that they belong to, so no `Rc` cycle is made. Callbacks that C++ posts
//! with `BindPostTaskToCurrentDefault()` are posted to the [`TaskQueue`].
//!
//! The mojo pipes of `chromium_mojom` are in-process stand-ins. The C++
//! `ReportBadMessage()` and `ResetWithReason()` cannot be expressed on them:
//! closing a receiver drops it, and the reason and message are not delivered.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, ReceiverSet, Remote};
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    kMaxScoreTokensBatchSize, kMaxScoreTokensTotalBytes, AppendOptions, AsrStreamInput,
    AsrStreamOptions, AsrStreamResponder, AudioData, ContextClient, GenerateOptions, HintOptions,
    Input, InputPiece, LanguageDetectionResult, LoadAdaptationParams, LoadModelResult,
    LoadPostProcessorParams, OnDeviceModel, Priority, ResponseChunk, ResponseSummary, SafetyInfo,
    Session, SessionParams, SpeechRecognitionResult, StreamingResponder, ToolCall,
};
use services_on_device_model_s1::backend_model::{BackendModel, ScopedAdaptation};
use services_on_device_model_s1::backend_session::BackendSession;
use services_on_device_model_s4::tool_validation::ToolDeclarationValidator;

/// `kDefaultModelIdleTimeout`.
pub const DEFAULT_MODEL_IDLE_TIMEOUT: TimeDelta = TimeDelta::from_minutes(5);

/// `optimization_guide::features::kOptimizationGuideModelExecution`. The name
/// is the identifier of the C++ `BASE_FEATURE` without its leading `k`.
pub static OPTIMIZATION_GUIDE_MODEL_EXECUTION: Feature = Feature {
    name: "OptimizationGuideModelExecution",
    enabled_by_default: true,
};

/// `kModelIdleTimeout`: the amount of time a session can remain inactive
/// before the model unloads.
pub static MODEL_IDLE_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &OPTIMIZATION_GUIDE_MODEL_EXECUTION,
    name: "on_device_model_active_session_idle_timeout",
    default: DEFAULT_MODEL_IDLE_TIMEOUT,
};

/// `kAsrIdleTimerUpdateInterval`.
const ASR_IDLE_TIMER_UPDATE_INTERVAL: TimeDelta = TimeDelta::from_secs(10);

/// `mojom::kMaxScoreTokensBatchSize`.
const MAX_SCORE_TOKENS_BATCH_SIZE: usize = kMaxScoreTokensBatchSize as usize;

/// `mojom::kMaxScoreTokensTotalBytes`.
const MAX_SCORE_TOKENS_TOTAL_BYTES: usize = kMaxScoreTokensTotalBytes as usize;

/// A request that runs with the finish callback that lets the next one run.
type TaskFn = Box<dyn FnOnce(Box<dyn FnOnce()>)>;

/// Called with a weak reference to the model when its last receiver is gone.
type OnDeleteFn = Box<dyn FnOnce(Weak<dyn OnDeviceModel>)>;

/// Validates all tool declarations within `input` against `validator`.
/// Returns the first error.
fn validate_input_tool_declarations(
    input: &Input,
    validator: &mut ToolDeclarationValidator,
) -> Option<String> {
    for piece in &input.pieces {
        let InputPiece::ToolDeclaration(decl) = piece else {
            continue;
        };
        if let Err(error) = validator.add(&decl.name, &decl.description, &decl.input_schema) {
            return Some(error);
        }
    }
    None
}

/// Runs the owner's `on_complete` when the backend is done, so that it is
/// handed on to the next queued task. Dropping it posts `TaskFinished`.
struct FinishGuard {
    queue: TaskQueue,
    model: Weak<OnDeviceModelMojomImpl>,
}

impl Drop for FinishGuard {
    fn drop(&mut self) {
        let model = self.model.clone();
        // `BindPostTaskToCurrentDefault(TaskFinished)`.
        self.queue.post(move || {
            if let Some(model) = model.upgrade() {
                model.task_finished();
            }
        });
    }
}

/// A request that waits for the model. `task` runs with the finish callback.
struct PendingTask {
    /// The session that made the request. `None` for requests without one.
    session: Option<Weak<SessionWrapper>>,
    task: TaskFn,
    finish: FinishGuard,
    start: TimeTicks,
}

/// Cancels the idle timer when it is replaced or dropped.
struct IdleTimer {
    queue: TaskQueue,
    id: TaskId,
}

impl Drop for IdleTimer {
    fn drop(&mut self) {
        self.queue.cancel(self.id);
    }
}

/// The context of one receiver of the model: the adaptation it loaded and
/// whether it has a post-processor.
#[derive(Default)]
struct ReceiverContext {
    adaptation: Option<ScopedAdaptation>,
    // Whether this receiver has a loaded post-processor model (currently the
    // ASR polisher model), bound via `LoadPostProcessor()`.
    has_post_processor: bool,
}

/// The `OnDeviceModel` that a receiver is bound to. It carries the context of
/// the receiver, as `receivers_.current_context()` does in the C++.
struct ReceiverTarget {
    model: Weak<OnDeviceModelMojomImpl>,
    context: ReceiverContext,
}

impl OnDeviceModel for ReceiverTarget {
    fn start_session(&self, session: PendingReceiver<dyn Session>, params: Option<SessionParams>) {
        if let Some(model) = self.model.upgrade() {
            model.start_session_with(session, params, &self.context);
        }
    }

    fn classify_text_safety(&self, text: String, callback: Box<dyn FnOnce(Option<SafetyInfo>)>) {
        if let Some(model) = self.model.upgrade() {
            model.classify_text_safety(text, callback);
        }
    }

    fn detect_language(
        &self,
        text: String,
        callback: Box<dyn FnOnce(Option<LanguageDetectionResult>)>,
    ) {
        if let Some(model) = self.model.upgrade() {
            model.detect_language(text, callback);
        }
    }

    fn load_adaptation(
        &self,
        params: LoadAdaptationParams,
        model: PendingReceiver<dyn OnDeviceModel>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        if let Some(this) = self.model.upgrade() {
            this.load_adaptation(params, model, callback);
        }
    }

    fn load_post_processor(
        &self,
        params: LoadPostProcessorParams,
        model: PendingReceiver<dyn OnDeviceModel>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        if let Some(this) = self.model.upgrade() {
            this.load_post_processor(params, model, callback);
        }
    }
}

/// The `Session` that a receiver is bound to. It holds only a `Weak` to the
/// session, since the session holds its receiver.
struct SessionTarget(Weak<SessionWrapper>);

/// Forwards a call to the session, if it still exists.
macro_rules! session_call {
    ($self:ident, $session:ident => $body:expr) => {
        if let Some($session) = $self.0.upgrade() {
            $body
        }
    };
}

impl Session for SessionTarget {
    fn append(&self, options: AppendOptions, client: Option<PendingRemote<dyn ContextClient>>) {
        session_call!(self, s => s.append(options, client));
    }

    fn generate(&self, options: GenerateOptions, responder: PendingRemote<dyn StreamingResponder>) {
        session_call!(self, s => s.generate(options, responder));
    }

    fn get_size_in_tokens(&self, input: Input, callback: Box<dyn FnOnce(u32)>) {
        session_call!(self, s => s.get_size_in_tokens(input, callback));
    }

    fn score(&self, text: String, callback: Box<dyn FnOnce(f32)>) {
        session_call!(self, s => s.score(text, callback));
    }

    fn clone(&self, session: PendingReceiver<dyn Session>) {
        session_call!(self, s => s.clone_session(session));
    }

    fn get_probabilities_blocking(&self, text: String, callback: Box<dyn FnOnce(Vec<f32>)>) {
        session_call!(self, s => s.get_probabilities_blocking(text, callback));
    }

    fn set_priority(&self, priority: Priority) {
        session_call!(self, s => s.priority.set(priority));
    }

    fn asr_stream(
        &self,
        options: AsrStreamOptions,
        stream: PendingReceiver<dyn AsrStreamInput>,
        responder: PendingRemote<dyn AsrStreamResponder>,
    ) {
        session_call!(self, s => s.asr_stream(options, stream, responder));
    }

    fn hint(&self, options: HintOptions) {
        session_call!(self, s => s.hint(options));
    }

    fn score_tokens(&self, texts: Vec<String>, callback: Box<dyn FnOnce(Option<Vec<f32>>)>) {
        session_call!(self, s => s.score_tokens(texts, callback));
    }
}

/// Forwards the calls of a session's ASR stream to its wrapper.
struct AsrStreamTarget(Weak<AsrStreamWrapper>);

impl AsrStreamInput for AsrStreamTarget {
    fn add_audio_chunk(&self, data: AudioData) {
        session_call!(self, s => s.add_audio_chunk(data));
    }
}

/// The ASR stream that a session has started.
struct AsrStreamWrapper {
    session: Weak<SessionWrapper>,
    receiver: Receiver<dyn AsrStreamInput>,
    last_timer_restart: Cell<TimeTicks>,
}

impl AsrStreamWrapper {
    /// `AsrStreamWrapper(session, receiver)`.
    fn new(
        session: Weak<SessionWrapper>,
        receiver: PendingReceiver<dyn AsrStreamInput>,
        now: TimeTicks,
    ) -> Rc<Self> {
        let wrapper = Rc::new_cyclic(|weak: &Weak<AsrStreamWrapper>| {
            let target: Rc<dyn AsrStreamInput> = Rc::new(AsrStreamTarget(weak.clone()));
            AsrStreamWrapper {
                session,
                receiver: receiver.bind(target),
                last_timer_restart: Cell::new(now),
            }
        });
        let weak = Rc::downgrade(&wrapper);
        wrapper.receiver.set_disconnect_handler(move || {
            if let Some(wrapper) = weak.upgrade() {
                wrapper.on_disconnect();
            }
        });
        wrapper
    }

    fn on_disconnect(&self) {
        if let Some(session) = self.session.upgrade() {
            session.on_asr_stream_disconnected();
        }
    }

    /// `AddAudioChunk()`. The idle timer is restarted at most every
    /// [`ASR_IDLE_TIMER_UPDATE_INTERVAL`].
    fn add_audio_chunk(&self, data: AudioData) {
        let Some(session) = self.session.upgrade() else {
            return; // Session was already closed.
        };
        let now = session.queue.now_ticks();
        // Throttle timer resets to avoid flooding the sequence manager with
        // dead delayed tasks.
        if now - self.last_timer_restart.get() > ASR_IDLE_TIMER_UPDATE_INTERVAL {
            session.update_idle_timer();
            self.last_timer_restart.set(now);
        }
        session.session.borrow_mut().asr_add_audio_chunk(data);
    }
}

/// A [`ContextClient`] that forwards to the remote of the caller. A `None`
/// remote does nothing.
struct ContextClientAdapter(Option<Remote<dyn ContextClient>>);

impl ContextClient for ContextClientAdapter {
    fn on_complete(&self, tokens_processed: u32, execution_duration: Option<TimeDelta>) {
        if let Some(remote) = &self.0 {
            remote.call(move |client| client.on_complete(tokens_processed, execution_duration));
        }
    }
}

/// A [`StreamingResponder`] that forwards to the remote of the caller.
struct StreamingResponderAdapter(Remote<dyn StreamingResponder>);

impl StreamingResponder for StreamingResponderAdapter {
    fn on_response(&self, chunk: ResponseChunk) {
        self.0.call(move |responder| responder.on_response(chunk));
    }

    fn on_complete(&self, summary: ResponseSummary) {
        self.0.call(move |responder| responder.on_complete(summary));
    }

    fn on_tool_calls(&self, tool_calls: Vec<ToolCall>) {
        self.0
            .call(move |responder| responder.on_tool_calls(tool_calls));
    }
}

/// An [`AsrStreamResponder`] that forwards to the remote of the caller.
struct AsrStreamResponderAdapter(Remote<dyn AsrStreamResponder>);

impl AsrStreamResponder for AsrStreamResponderAdapter {
    fn on_response(&self, result: Vec<SpeechRecognitionResult>) {
        self.0.call(move |responder| responder.on_response(result));
    }

    fn on_complete(&self) {
        self.0.call(|responder| responder.on_complete());
    }
}

/// One session of the model, as a receiver of `mojom::Session`.
///
/// Requests that touch the backend are queued on the model. Each one runs
/// with `on_complete`, which lets the next request run.
struct SessionWrapper {
    id: u64,
    weak_self: Weak<SessionWrapper>,
    model: Weak<OnDeviceModelMojomImpl>,
    queue: TaskQueue,
    receiver: RefCell<Option<Receiver<dyn Session>>>,
    session: RefCell<Box<dyn BackendSession>>,
    priority: Cell<Priority>,
    tool_validator: RefCell<ToolDeclarationValidator>,
    asr_session: RefCell<Option<Rc<AsrStreamWrapper>>>,
}

impl SessionWrapper {
    /// `SessionWrapper(model, receiver, session, priority, tool_validator)`.
    fn new(
        id: u64,
        model: Weak<OnDeviceModelMojomImpl>,
        queue: TaskQueue,
        receiver: PendingReceiver<dyn Session>,
        session: Box<dyn BackendSession>,
        priority: Priority,
        tool_validator: ToolDeclarationValidator,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<SessionWrapper>| {
            let target: Rc<dyn Session> = Rc::new(SessionTarget(weak.clone()));
            SessionWrapper {
                id,
                weak_self: weak.clone(),
                model,
                queue,
                receiver: RefCell::new(Some(receiver.bind(target))),
                session: RefCell::new(session),
                priority: Cell::new(priority),
                tool_validator: RefCell::new(tool_validator),
                asr_session: RefCell::new(None),
            }
        })
    }

    fn is_foreground(&self) -> bool {
        self.priority.get() == Priority::kForeground
    }

    fn update_idle_timer(&self) {
        if let Some(model) = self.model.upgrade() {
            model.update_idle_timer();
        }
    }

    /// `ReportBadMessage()` on the receiver. Closes the receiver. The message
    /// is not delivered by the in-process pipes.
    fn report_bad_message(&self, _message: &str) {
        drop(self.receiver.borrow_mut().take());
    }

    /// `RejectBadMessage()`: closes the receiver and removes the session from
    /// its model, which may drop `self`. The caller holds an `Rc`.
    fn reject_bad_message(&self, message: &str) {
        self.report_bad_message(message);
        if let Some(model) = self.model.upgrade() {
            model.remove_session(self.id);
        }
    }

    /// `base::BindPostTaskToCurrentDefault(receiver_.GetBadMessageCallback())`.
    fn bad_message_callback(&self) -> Box<dyn FnOnce(&str)> {
        let weak = self.weak_self.clone();
        let queue = self.queue.clone();
        Box::new(move |message: &str| {
            let message = message.to_owned();
            queue.post(move || {
                if let Some(session) = weak.upgrade() {
                    session.report_bad_message(&message);
                }
            });
        })
    }

    /// Queues `task` on the model, with this session as its owner. Does
    /// nothing when the model is gone, so that the callbacks in `task` are
    /// dropped.
    fn post_task(&self, task: impl FnOnce(&SessionWrapper, Box<dyn FnOnce()>) + 'static) {
        let Some(model) = self.model.upgrade() else {
            return;
        };
        let weak = self.weak_self.clone();
        model.add_and_run_pending_task(
            Box::new(move |finish: Box<dyn FnOnce()>| {
                if let Some(session) = weak.upgrade() {
                    task(&session, finish);
                }
            }),
            Some(self.weak_self.clone()),
        );
    }

    /// `Append()`.
    fn append(&self, options: AppendOptions, client: Option<PendingRemote<dyn ContextClient>>) {
        let error =
            validate_input_tool_declarations(&options.input, &mut self.tool_validator.borrow_mut());
        if let Some(error) = error {
            self.reject_bad_message(&format!("Append(): {error}"));
            return;
        }
        if self.model.upgrade().is_none() {
            return;
        }
        let bad_message_callback = self.bad_message_callback();
        self.post_task(move |this, on_complete| {
            this.append_internal(options, client, bad_message_callback, on_complete)
        });
    }

    /// `AppendInternal()`.
    fn append_internal(
        &self,
        options: AppendOptions,
        client: Option<PendingRemote<dyn ContextClient>>,
        bad_message_callback: Box<dyn FnOnce(&str)>,
        on_complete: Box<dyn FnOnce()>,
    ) {
        self.session.borrow_mut().append(
            options,
            Box::new(ContextClientAdapter(client.map(PendingRemote::bind))),
            bad_message_callback,
            on_complete,
        );
    }

    /// `Generate()`.
    fn generate(&self, options: GenerateOptions, responder: PendingRemote<dyn StreamingResponder>) {
        if self.model.upgrade().is_none() {
            return;
        }
        self.post_task(move |this, on_complete| {
            this.generate_internal(options, responder, on_complete)
        });
    }

    /// `GenerateInternal()`.
    fn generate_internal(
        &self,
        options: GenerateOptions,
        responder: PendingRemote<dyn StreamingResponder>,
        on_complete: Box<dyn FnOnce()>,
    ) {
        self.session.borrow_mut().generate(
            options,
            Box::new(StreamingResponderAdapter(responder.bind())),
            on_complete,
        );
    }

    /// `GetSizeInTokens()`. The validation uses a new validator for each call,
    /// so that the declarations can be measured before `Append()`.
    fn get_size_in_tokens(&self, input: Input, callback: Box<dyn FnOnce(u32)>) {
        let mut validator = ToolDeclarationValidator::new();
        if let Some(error) = validate_input_tool_declarations(&input, &mut validator) {
            self.reject_bad_message(&format!("GetSizeInTokens(): {error}"));
            return;
        }
        if self.model.upgrade().is_none() {
            return;
        }
        let bad_message_callback = self.bad_message_callback();
        self.post_task(move |this, on_complete| {
            this.get_size_in_tokens_internal(input, bad_message_callback, callback, on_complete)
        });
    }

    /// `GetSizeInTokensInternal()`.
    fn get_size_in_tokens_internal(
        &self,
        input: Input,
        bad_message_callback: Box<dyn FnOnce(&str)>,
        callback: Box<dyn FnOnce(u32)>,
        on_complete: Box<dyn FnOnce()>,
    ) {
        self.session.borrow_mut().size_in_tokens(
            input,
            bad_message_callback,
            Box::new(move |size: u32| {
                callback(size);
                on_complete();
            }),
        );
    }

    /// `Score()`.
    fn score(&self, text: String, callback: Box<dyn FnOnce(f32)>) {
        if self.model.upgrade().is_none() {
            return;
        }
        self.post_task(move |this, on_complete| this.score_internal(text, callback, on_complete));
    }

    /// `ScoreInternal()`.
    fn score_internal(
        &self,
        text: String,
        callback: Box<dyn FnOnce(f32)>,
        on_complete: Box<dyn FnOnce()>,
    ) {
        self.session.borrow_mut().score(
            &text,
            Box::new(move |score: f32| {
                callback(score);
                on_complete();
            }),
        );
    }

    /// `ScoreTokens()`. The batch is checked before it is queued. A request
    /// that breaks the limits is a bad message.
    fn score_tokens(&self, texts: Vec<String>, callback: Box<dyn FnOnce(Option<Vec<f32>>)>) {
        if texts.is_empty() || texts.len() > MAX_SCORE_TOKENS_BATCH_SIZE {
            self.reject_bad_message("ScoreTokens() batch size out of range");
            return;
        }
        let mut total_bytes: usize = 0;
        for text in &texts {
            if text.is_empty() {
                self.reject_bad_message("ScoreTokens() text must not be empty");
                return;
            }
            if text.len() > MAX_SCORE_TOKENS_TOTAL_BYTES - total_bytes {
                self.reject_bad_message("ScoreTokens() total byte size exceeded");
                return;
            }
            total_bytes += text.len();
        }
        if self.model.upgrade().is_none() {
            callback(None);
            return;
        }
        self.post_task(move |this, on_complete| {
            this.score_tokens_internal(texts, callback, on_complete)
        });
    }

    /// `ScoreTokensInternal()`.
    fn score_tokens_internal(
        &self,
        texts: Vec<String>,
        callback: Box<dyn FnOnce(Option<Vec<f32>>)>,
        on_complete: Box<dyn FnOnce()>,
    ) {
        self.session.borrow_mut().score_tokens(
            texts,
            Box::new(move |scores: Option<&[f32]>| {
                callback(scores.map(<[f32]>::to_vec));
                on_complete();
            }),
        );
    }

    /// `GetProbabilitiesBlocking()`.
    fn get_probabilities_blocking(&self, text: String, callback: Box<dyn FnOnce(Vec<f32>)>) {
        if self.model.upgrade().is_none() {
            callback(Vec::new());
            return;
        }
        self.post_task(move |this, on_complete| {
            this.get_probabilities_blocking_internal(text, callback, on_complete)
        });
    }

    /// `GetProbabilitiesBlockingInternal()`.
    fn get_probabilities_blocking_internal(
        &self,
        text: String,
        callback: Box<dyn FnOnce(Vec<f32>)>,
        on_complete: Box<dyn FnOnce()>,
    ) {
        self.session.borrow_mut().get_probabilities_blocking(
            &text,
            Box::new(move |probabilities: &[f32]| {
                callback(probabilities.to_vec());
                on_complete();
            }),
        );
    }

    /// `Clone()`. The clone inherits the tool declarations of the `Append()`
    /// calls queued before it, but not those received after it.
    fn clone_session(&self, session: PendingReceiver<dyn Session>) {
        if self.model.upgrade().is_none() {
            return;
        }
        let tool_validator = self.tool_validator.borrow().clone();
        self.post_task(move |this, _on_complete| this.clone_internal(session, tool_validator));
    }

    /// `CloneInternal()`.
    fn clone_internal(
        &self,
        session: PendingReceiver<dyn Session>,
        tool_validator: ToolDeclarationValidator,
    ) {
        if let Some(model) = self.model.upgrade() {
            let cloned = self.session.borrow_mut().clone_session();
            model.add_session(session, cloned, self.priority.get(), tool_validator);
        }
    }

    /// `Hint()`.
    fn hint(&self, options: HintOptions) {
        if self.model.upgrade().is_none() {
            return;
        }
        self.post_task(move |this, on_complete| this.hint_internal(options, on_complete));
    }

    /// `HintInternal()`.
    fn hint_internal(&self, options: HintOptions, on_complete: Box<dyn FnOnce()>) {
        self.session.borrow_mut().hint(options);
        on_complete();
    }

    /// `AsrStream()`.
    fn asr_stream(
        &self,
        options: AsrStreamOptions,
        stream: PendingReceiver<dyn AsrStreamInput>,
        responder: PendingRemote<dyn AsrStreamResponder>,
    ) {
        if self.model.upgrade().is_none() {
            return;
        }
        self.post_task(move |this, on_complete| {
            this.asr_stream_internal(options, stream, responder, on_complete)
        });
    }

    /// `AsrStreamInternal()`.
    fn asr_stream_internal(
        &self,
        options: AsrStreamOptions,
        stream: PendingReceiver<dyn AsrStreamInput>,
        responder: PendingRemote<dyn AsrStreamResponder>,
        on_complete: Box<dyn FnOnce()>,
    ) {
        let now = self.queue.now_ticks();
        let wrapper = AsrStreamWrapper::new(self.weak_self.clone(), stream, now);
        *self.asr_session.borrow_mut() = Some(wrapper);
        self.session.borrow_mut().asr_stream(
            options,
            Box::new(AsrStreamResponderAdapter(responder.bind())),
        );
        on_complete();
    }

    /// `OnAsrStreamDisconnected()`.
    fn on_asr_stream_disconnected(&self) {
        self.update_idle_timer();
        self.session.borrow_mut().asr_end_stream();
        // Dropped after the borrow of the field has ended.
        let wrapper = self.asr_session.borrow_mut().take();
        drop(wrapper);
    }
}

/// `OnDeviceModelMojomImpl`: the implementation of the `OnDeviceModel` mojom
/// interface. Its owner keeps it alive. Nothing owns it except its owner.
pub struct OnDeviceModelMojomImpl {
    weak_self: Weak<OnDeviceModelMojomImpl>,
    queue: TaskQueue,
    features: FeatureList,
    histograms: Histograms,
    on_delete: RefCell<Option<OnDeleteFn>>,
    // Field order is the reverse of the C++ declaration order, since Rust drops
    // fields in declaration order: the bindings close before the queued tasks
    // are dropped, and the model is dropped last.
    idle_timer: RefCell<Option<IdleTimer>>,
    sessions: RefCell<BTreeMap<u64, Rc<SessionWrapper>>>,
    next_session_id: Cell<u64>,
    receivers: ReceiverSet<dyn OnDeviceModel>,
    pending_tasks: RefCell<VecDeque<PendingTask>>,
    model: Rc<dyn BackendModel>,
    is_running: Cell<bool>,
    force_queueing_for_testing: Cell<bool>,
}

impl OnDeviceModelMojomImpl {
    /// `OnDeviceModelMojomImpl(model, receiver, on_delete)`. `on_delete` gets
    /// a weak reference to this object when the last receiver disconnects.
    pub fn new(
        model: Rc<dyn BackendModel>,
        receiver: PendingReceiver<dyn OnDeviceModel>,
        on_delete: OnDeleteFn,
        queue: TaskQueue,
        features: FeatureList,
        histograms: Histograms,
    ) -> Rc<Self> {
        let this = Rc::new_cyclic(|weak: &Weak<OnDeviceModelMojomImpl>| {
            let receivers = ReceiverSet::default();
            let target: Rc<dyn OnDeviceModel> = Rc::new(ReceiverTarget {
                model: weak.clone(),
                context: ReceiverContext::default(),
            });
            receivers.add(target, receiver);
            let weak_for_disconnect = weak.clone();
            receivers.set_disconnect_handler(move |_id| {
                if let Some(model) = weak_for_disconnect.upgrade() {
                    model.model_disconnected();
                }
            });
            OnDeviceModelMojomImpl {
                weak_self: weak.clone(),
                queue,
                features,
                histograms,
                on_delete: RefCell::new(Some(on_delete)),
                idle_timer: RefCell::new(None),
                sessions: RefCell::new(BTreeMap::new()),
                next_session_id: Cell::new(1),
                receivers,
                pending_tasks: RefCell::new(VecDeque::new()),
                model,
                is_running: Cell::new(false),
                force_queueing_for_testing: Cell::new(false),
            }
        });
        this.restart_idle_timer();
        this
    }

    /// `SetForceQueueingForTesting()`.
    pub fn set_force_queueing_for_testing(&self, force_queueing: bool) {
        self.force_queueing_for_testing.set(force_queueing);
        if !force_queueing {
            self.run_task_if_possible();
        }
    }

    /// `UpdateIdleTimer()`: restarts the timer, if it is active.
    pub fn update_idle_timer(&self) {
        // Only restart if active to avoid accidentally re-enabling the timer
        // while a standard text task is running.
        let active = self.idle_timer.borrow().is_some();
        if active {
            self.restart_idle_timer();
        }
    }

    /// `AddSession()`: binds `receiver` to a new session wrapper.
    pub fn add_session(
        &self,
        receiver: PendingReceiver<dyn Session>,
        session: Box<dyn BackendSession>,
        priority: Priority,
        tool_validator: ToolDeclarationValidator,
    ) {
        let id = self.next_session_id.get();
        self.next_session_id.set(id + 1);
        let wrapper = SessionWrapper::new(
            id,
            self.weak_self.clone(),
            self.queue.clone(),
            receiver,
            session,
            priority,
            tool_validator,
        );
        let weak_model = self.weak_self.clone();
        if let Some(receiver) = wrapper.receiver.borrow().as_ref() {
            receiver.set_disconnect_handler(move || {
                if let Some(model) = weak_model.upgrade() {
                    model.session_disconnected(id);
                }
            });
        }
        self.sessions.borrow_mut().insert(id, wrapper);
    }

    /// `RemoveSession()`. Drops the session, which may be the caller.
    pub fn remove_session(&self, id: u64) {
        self.session_disconnected(id);
    }

    /// `SessionDisconnected()`.
    fn session_disconnected(&self, id: u64) {
        // Dropped after the borrow of the map has ended.
        let removed = self.sessions.borrow_mut().remove(&id);
        drop(removed);
    }

    /// `ModelDisconnected()`: when the last receiver is gone, the owner is told.
    fn model_disconnected(&self) {
        if self.receivers.is_empty() {
            let on_delete = self.on_delete.borrow_mut().take();
            if let Some(on_delete) = on_delete {
                let weak: Weak<dyn OnDeviceModel> = self.weak_self.clone();
                on_delete(weak);
            }
        }
    }

    /// `StartSession()`, with the context of the receiver that made the call.
    fn start_session_with(
        &self,
        session: PendingReceiver<dyn Session>,
        params: Option<SessionParams>,
        context: &ReceiverContext,
    ) {
        // If the idle timer is active (no ongoing request), restart the timer.
        self.update_idle_timer();
        let backend_session = self.model.create_session(
            context.adaptation.as_ref(),
            context.has_post_processor,
            params.unwrap_or_default(),
        );
        self.add_session(
            session,
            backend_session,
            Priority::kForeground,
            ToolDeclarationValidator::new(),
        );
    }

    /// `AddAndRunPendingTask()`: queues `task` and runs what can run now.
    /// `task` gets a finish callback that lets the next task run. The task
    /// must run it, or drop it.
    fn add_and_run_pending_task(&self, task: TaskFn, session: Option<Weak<SessionWrapper>>) {
        let finish = FinishGuard {
            queue: self.queue.clone(),
            model: self.weak_self.clone(),
        };
        self.pending_tasks.borrow_mut().push_back(PendingTask {
            session,
            task,
            finish,
            start: self.queue.now_ticks(),
        });
        self.run_task_if_possible();
    }

    /// `RunTaskIfPossible()`: runs the next task, a foreground one first.
    fn run_task_if_possible(&self) {
        if self.is_running.get() || self.force_queueing_for_testing.get() {
            return;
        }
        if self.pending_tasks.borrow().is_empty() {
            // If the queue is empty, make sure the idle timer is running.
            self.restart_idle_timer();
            return;
        }

        let (pending, is_foreground) = {
            let mut tasks = self.pending_tasks.borrow_mut();
            // First try to take any foreground task. A task whose session is
            // gone counts as foreground, as a null WeakPtr does in C++.
            let position = tasks.iter().position(|task| {
                task.session
                    .as_ref()
                    .is_none_or(|weak| weak.upgrade().is_none_or(|session| session.is_foreground()))
            });
            match position {
                Some(position) => (tasks.remove(position), true),
                // If no foreground task is available, take what's left.
                None => (tasks.pop_front(), false),
            }
        };
        let Some(pending) = pending else {
            return;
        };

        let name = if is_foreground {
            "OnDeviceModel.QueueTime.Foreground"
        } else {
            "OnDeviceModel.QueueTime.Background"
        };
        let elapsed = self.queue.now_ticks() - pending.start;
        self.histograms.record(name, elapsed.in_millis());

        self.is_running.set(true);
        // The idle timer stops while a task runs.
        let stopped = self.idle_timer.borrow_mut().take();
        drop(stopped);

        let PendingTask { task, finish, .. } = pending;
        task(Box::new(move || drop(finish)));
    }

    /// `TaskFinished()`.
    fn task_finished(&self) {
        self.is_running.set(false);
        self.run_task_if_possible();
    }

    /// `RestartIdleTimer()`: starts the idle timer, which replaces the old one.
    fn restart_idle_timer(&self) {
        let timeout = MODEL_IDLE_TIMEOUT.get(&self.features);
        let weak = self.weak_self.clone();
        let id = self.queue.post_delayed(timeout, move || {
            if let Some(model) = weak.upgrade() {
                model.on_idle_timeout();
            }
        });
        let replaced = self.idle_timer.borrow_mut().replace(IdleTimer {
            queue: self.queue.clone(),
            id,
        });
        drop(replaced);
    }

    /// `OnIdleTimeout()`: closes every session and receiver, and tells the
    /// owner that the model is gone.
    fn on_idle_timeout(&self) {
        // The C++ resets each session's receiver with the reason kIdleShutdown
        // and the message "Disconnected due to idle timeout.". The in-process
        // pipes do not carry either: the receiver is closed.
        let sessions = std::mem::take(&mut *self.sessions.borrow_mut());
        for session in sessions.values() {
            drop(session.receiver.borrow_mut().take());
        }
        drop(sessions);
        self.receivers.clear();
        self.model_disconnected();
    }
}

impl OnDeviceModel for OnDeviceModelMojomImpl {
    /// `StartSession()` on the object itself: no receiver, so the default
    /// context.
    fn start_session(&self, session: PendingReceiver<dyn Session>, params: Option<SessionParams>) {
        self.start_session_with(session, params, &ReceiverContext::default());
    }

    /// `ClassifyTextSafety()`.
    ///
    /// # Panics
    ///
    /// Always. The C++ calls `NOTREACHED()`.
    fn classify_text_safety(&self, _text: String, _callback: Box<dyn FnOnce(Option<SafetyInfo>)>) {
        panic!("ClassifyTextSafety() is NOTREACHED() in C++");
    }

    /// `DetectLanguage()`.
    ///
    /// # Panics
    ///
    /// Always. The C++ calls `NOTREACHED()`.
    fn detect_language(
        &self,
        _text: String,
        _callback: Box<dyn FnOnce(Option<LanguageDetectionResult>)>,
    ) {
        panic!("DetectLanguage() is NOTREACHED() in C++");
    }

    /// `LoadAdaptation()`.
    fn load_adaptation(
        &self,
        params: LoadAdaptationParams,
        model: PendingReceiver<dyn OnDeviceModel>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        let weak = self.weak_self.clone();
        self.add_and_run_pending_task(
            Box::new(move |_finish: Box<dyn FnOnce()>| {
                if let Some(this) = weak.upgrade() {
                    this.load_adaptation_internal(params, model, callback);
                }
            }),
            None,
        );
    }

    /// `LoadPostProcessor()`.
    fn load_post_processor(
        &self,
        params: LoadPostProcessorParams,
        model: PendingReceiver<dyn OnDeviceModel>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        let weak = self.weak_self.clone();
        self.add_and_run_pending_task(
            Box::new(move |_finish: Box<dyn FnOnce()>| {
                if let Some(this) = weak.upgrade() {
                    this.load_post_processor_internal(params, model, callback);
                }
            }),
            None,
        );
    }
}

impl OnDeviceModelMojomImpl {
    /// `LoadAdaptationInternal()`.
    fn load_adaptation_internal(
        &self,
        params: LoadAdaptationParams,
        model: PendingReceiver<dyn OnDeviceModel>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        let adaptation = self.model.load_adaptation(params);
        self.add_receiver_with(
            model,
            ReceiverContext {
                adaptation,
                has_post_processor: false,
            },
        );
        callback(LoadModelResult::kSuccess);
    }

    /// `LoadPostProcessorInternal()`.
    fn load_post_processor_internal(
        &self,
        params: LoadPostProcessorParams,
        model: PendingReceiver<dyn OnDeviceModel>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        let result = self.model.load_post_processor(params);
        if matches!(result, LoadModelResult::kSuccess) {
            self.add_receiver_with(
                model,
                ReceiverContext {
                    adaptation: None,
                    has_post_processor: true,
                },
            );
        }
        callback(result);
    }

    /// `receivers_.Add(this, receiver, context)`.
    fn add_receiver_with(
        &self,
        receiver: PendingReceiver<dyn OnDeviceModel>,
        context: ReceiverContext,
    ) {
        let target: Rc<dyn OnDeviceModel> = Rc::new(ReceiverTarget {
            model: self.weak_self.clone(),
            context,
        });
        self.receivers.add(target, receiver);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Dict;
    use chromium_mojom::bindings::pipe;
    use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
        LoadAdaptationParams, LoadPostProcessorParams, ToolDeclaration,
    };
    use services_on_device_model_s1::backend_session::{
        ProbabilitiesCallback, ScoreTokensCallback,
    };

    /// A session that the tests never use.
    struct UnusedSession;

    impl BackendSession for UnusedSession {
        fn append(
            &mut self,
            _options: AppendOptions,
            _client: Box<dyn ContextClient>,
            _bad_message_callback: Box<dyn FnOnce(&str)>,
            _on_complete: Box<dyn FnOnce()>,
        ) {
            panic!("append() is not used by these tests");
        }

        fn generate(
            &mut self,
            _input: GenerateOptions,
            _response: Box<dyn StreamingResponder>,
            _on_complete: Box<dyn FnOnce()>,
        ) {
            panic!("generate() is not used by these tests");
        }

        fn size_in_tokens(
            &mut self,
            _input: Input,
            _bad_message_callback: Box<dyn FnOnce(&str)>,
            _callback: Box<dyn FnOnce(u32)>,
        ) {
            panic!("size_in_tokens() is not used by these tests");
        }

        fn score(&mut self, _text: &str, _callback: Box<dyn FnOnce(f32)>) {
            panic!("score() is not used by these tests");
        }

        fn score_tokens(&mut self, _texts: Vec<String>, _callback: ScoreTokensCallback) {
            panic!("score_tokens() is not used by these tests");
        }

        fn get_probabilities_blocking(&mut self, _input: &str, _callback: ProbabilitiesCallback) {
            panic!("get_probabilities_blocking() is not used by these tests");
        }

        fn clone_session(&mut self) -> Box<dyn BackendSession> {
            panic!("clone_session() is not used by these tests");
        }

        fn asr_stream(
            &mut self,
            _options: AsrStreamOptions,
            _responder: Box<dyn AsrStreamResponder>,
        ) {
            panic!("asr_stream() is not used by these tests");
        }

        fn asr_add_audio_chunk(&mut self, _data: AudioData) {
            panic!("asr_add_audio_chunk() is not used by these tests");
        }

        fn asr_end_stream(&mut self) {
            panic!("asr_end_stream() is not used by these tests");
        }

        fn hint(&mut self, _options: HintOptions) {
            panic!("hint() is not used by these tests");
        }
    }

    /// A model that counts the sessions that it creates.
    struct CountingModel {
        sessions_created: Cell<u32>,
    }

    impl BackendModel for CountingModel {
        fn create_session(
            &self,
            _adaptation: Option<&ScopedAdaptation>,
            _has_post_processor: bool,
            _params: SessionParams,
        ) -> Box<dyn BackendSession> {
            self.sessions_created.set(self.sessions_created.get() + 1);
            Box::new(UnusedSession)
        }

        fn load_adaptation(&self, _params: LoadAdaptationParams) -> Option<ScopedAdaptation> {
            None
        }

        fn unload_adaptation(&self, _adaptation_id: u32) {}

        fn load_post_processor(&self, _params: LoadPostProcessorParams) -> LoadModelResult {
            LoadModelResult::kSuccess
        }
    }

    #[test]
    fn model_is_unloaded_after_the_idle_timeout() {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn OnDeviceModel>(&queue);
        let deleted = Rc::new(Cell::new(false));
        let deleted_flag = deleted.clone();
        let model: Rc<dyn BackendModel> = Rc::new(CountingModel {
            sessions_created: Cell::new(0),
        });
        let impl_ = OnDeviceModelMojomImpl::new(
            model,
            receiver,
            Box::new(move |_weak| deleted_flag.set(true)),
            queue.clone(),
            FeatureList::default(),
            Histograms::default(),
        );

        queue.fast_forward_by(TimeDelta::from_minutes(4));
        assert!(!deleted.get());
        queue.fast_forward_by(TimeDelta::from_minutes(2));
        assert!(deleted.get());

        drop(remote);
        drop(impl_);
    }

    #[test]
    fn a_tool_declaration_with_a_bad_name_is_rejected() {
        let input = Input {
            pieces: vec![InputPiece::ToolDeclaration(ToolDeclaration {
                name: "bad name!".to_owned(),
                description: String::new(),
                input_schema: Dict::default(),
            })],
        };
        let error = validate_input_tool_declarations(&input, &mut ToolDeclarationValidator::new());
        assert!(error.is_some());
    }

    #[test]
    fn a_valid_tool_declaration_is_accepted() {
        let input = Input {
            pieces: vec![
                InputPiece::Text("hello".to_owned()),
                InputPiece::ToolDeclaration(ToolDeclaration {
                    name: "get_weather".to_owned(),
                    description: "Gets the weather.".to_owned(),
                    input_schema: Dict::default(),
                }),
            ],
        };
        let mut validator = ToolDeclarationValidator::new();
        assert_eq!(
            validate_input_tool_declarations(&input, &mut validator),
            None
        );
        // The same name twice is a duplicate in the same validator.
        assert!(validate_input_tool_declarations(&input, &mut validator).is_some());
    }
}
