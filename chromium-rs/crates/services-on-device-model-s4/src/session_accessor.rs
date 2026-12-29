// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/session_accessor.h` and `.cc`.
//!
//! The C++ runs the ChromeML session on a task runner, because the session
//! calls may block. Here a task runner is a [`SequencedTaskRunner`], and the
//! session state is an `Rc<RefCell<_>>` that the posted tasks share. Each
//! `Internal` function is one task, and the C++ `Unretained` pointers are the
//! shared state.
//!
//! Differences from the C++:
//!
//! - Tracing is not ported, so the `perfetto::Track` arguments are gone.
//! - The C++ `FeatureList` is process-wide. Here the caller passes one, and the
//!   accessor keeps a copy.
//! - `CreateAsrStream` and `EndAsrStream` reply on the calling sequence, which
//!   is passed as `caller`. The C++ uses `SequencedTaskRunner::GetCurrentDefault()`.
//! - `ChromeMLAdaptationDescriptor::model_data` is not a pointer, so the
//!   default `ChromeMLModelData` stands for the null pointer of the C++ when no
//!   adaptation is loaded.
//! - The mojo and skia conversions that the C++ does in the mojom traits are the
//!   trait [`MojoBoundary`]: the bitmap conversion, and the validity and the
//!   platform file of a `base::File`.
//! - `mojo::ReportBadMessageCallback` is [`ReportBadMessageCallback`].
//! - `LOG(WARNING)` lines are written to standard error.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::value::{Dict, Value};
use chromium_mojom::mojo::public::mojom::base::file::File;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as odmm;
use chromium_mojom::skia::public::mojom::bitmap::BitmapWithArbitraryBpp;
use services_device_s1::chrome_ml_api::{
    ChromeMLASRStream, ChromeMLASRStreamOptions, ChromeMLASRStreamOutputFn,
    ChromeMLAdaptationDescriptor, ChromeMLAppendOptions, ChromeMLCancel, ChromeMLCancelFn,
    ChromeMLConstraint, ChromeMLContextSavedFn, ChromeMLGenerateOptions, ChromeMLGenerateOutput,
    ChromeMLGenerateOutputFn, ChromeMLGenerateStatus, ChromeMLGetProbabilitiesBlockingFn,
    ChromeMLModel, ChromeMLModelData, ChromeMLScoreFn, ChromeMLSession, ChromeMLSizeInTokensFn,
    InputSource, PlatformFile,
};
use services_device_s1::chrome_ml_types::{
    InputPiece as MlInputPiece, Token as MlToken, MIN_TEMPERATURE, MIN_TOP_K,
};
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;
use services_on_device_model_s3::chrome_ml::ChromeML;
use services_webnn_s1::on_device_model_features::{
    get_on_device_model_max_top_k, ON_DEVICE_MODEL_ASR_DECODER_PREFILL,
    ON_DEVICE_MODEL_ASR_DECODER_PREFILL_BACKOFF, ON_DEVICE_MODEL_ASR_ENABLE_DRAFT_VERIFICATION,
    ON_DEVICE_MODEL_ASR_FINAL_DECODER_PREFILL_BACKOFF,
    ON_DEVICE_MODEL_ASR_INTERIM_DECODER_PREFILL_BACKOFF,
    ON_DEVICE_MODEL_ASR_INTERIM_RELEASE_SILENCE_MS, ON_DEVICE_MODEL_ASR_INTERIM_STABILITY_STEPS,
    ON_DEVICE_MODEL_ASR_INTERIM_TOKEN_HOLDBACK, ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING,
    ON_DEVICE_MODEL_ASR_TOKEN_STABILITY, ON_DEVICE_MODEL_SPECULATIVE_DECODING,
};
use third_party_api::skia::Bitmap;

use crate::constraint_factory::ConstraintFactory;
use crate::sequenced_task_runner::SequencedTaskRunner;

/// `mojo::ReportBadMessageCallback`: reports a message that is not valid.
pub type ReportBadMessageCallback = Box<dyn FnOnce(&str)>;

/// `ml::ChromeML`'s session functions, as the session accessor calls them. The
/// methods have the signatures of the methods of [`ChromeML`].
pub trait ChromeMlSessions {
    fn create_session(
        &self,
        model: ChromeMLModel,
        descriptor: Option<&ChromeMLAdaptationDescriptor<'_>>,
    ) -> ChromeMLSession;
    fn clone_session(&self, session: ChromeMLSession) -> ChromeMLSession;
    fn destroy_session(&self, session: ChromeMLSession);
    fn session_append(
        &self,
        session: ChromeMLSession,
        options: &ChromeMLAppendOptions<'_>,
        cancel: ChromeMLCancel,
    ) -> bool;
    fn session_generate(
        &self,
        session: ChromeMLSession,
        options: &ChromeMLGenerateOptions,
        cancel: ChromeMLCancel,
    ) -> bool;
    fn session_score(&self, session: ChromeMLSession, text: &[u8], fn_: &ChromeMLScoreFn);
    fn session_get_probabilities_blocking(
        &self,
        session: ChromeMLSession,
        input: &[u8],
        fn_: &ChromeMLGetProbabilitiesBlockingFn,
    );
    fn session_size_in_tokens_input_piece(
        &self,
        session: ChromeMLSession,
        model: ChromeMLModel,
        input: &[MlInputPiece],
        fn_: &ChromeMLSizeInTokensFn,
    );
    fn create_cancel(&self) -> ChromeMLCancel;
    fn destroy_cancel(&self, cancel: ChromeMLCancel);
    fn cancel_execute_model(&self, cancel: ChromeMLCancel);
    fn asr_create_stream(
        &self,
        session: ChromeMLSession,
        options: Option<&ChromeMLASRStreamOptions>,
    ) -> ChromeMLASRStream;
    fn asr_add_audio_chunk(&self, stream: ChromeMLASRStream, audio_buffer: &mut AudioBuffer);
    fn asr_destroy_stream(&self, stream: ChromeMLASRStream);
    fn asr_end_stream(&self, stream: ChromeMLASRStream);
}

impl ChromeMlSessions for ChromeML {
    fn create_session(
        &self,
        model: ChromeMLModel,
        descriptor: Option<&ChromeMLAdaptationDescriptor<'_>>,
    ) -> ChromeMLSession {
        ChromeML::create_session(self, model, descriptor)
    }
    fn clone_session(&self, session: ChromeMLSession) -> ChromeMLSession {
        ChromeML::clone_session(self, session)
    }
    fn destroy_session(&self, session: ChromeMLSession) {
        ChromeML::destroy_session(self, session)
    }
    fn session_append(
        &self,
        session: ChromeMLSession,
        options: &ChromeMLAppendOptions<'_>,
        cancel: ChromeMLCancel,
    ) -> bool {
        ChromeML::session_append(self, session, options, cancel)
    }
    fn session_generate(
        &self,
        session: ChromeMLSession,
        options: &ChromeMLGenerateOptions,
        cancel: ChromeMLCancel,
    ) -> bool {
        ChromeML::session_generate(self, session, options, cancel)
    }
    fn session_score(&self, session: ChromeMLSession, text: &[u8], fn_: &ChromeMLScoreFn) {
        ChromeML::session_score(self, session, text, fn_)
    }
    fn session_get_probabilities_blocking(
        &self,
        session: ChromeMLSession,
        input: &[u8],
        fn_: &ChromeMLGetProbabilitiesBlockingFn,
    ) {
        ChromeML::session_get_probabilities_blocking(self, session, input, fn_)
    }
    fn session_size_in_tokens_input_piece(
        &self,
        session: ChromeMLSession,
        model: ChromeMLModel,
        input: &[MlInputPiece],
        fn_: &ChromeMLSizeInTokensFn,
    ) {
        ChromeML::session_size_in_tokens_input_piece(self, session, model, input, fn_)
    }
    fn create_cancel(&self) -> ChromeMLCancel {
        ChromeML::create_cancel(self)
    }
    fn destroy_cancel(&self, cancel: ChromeMLCancel) {
        ChromeML::destroy_cancel(self, cancel)
    }
    fn cancel_execute_model(&self, cancel: ChromeMLCancel) {
        ChromeML::cancel_execute_model(self, cancel)
    }
    fn asr_create_stream(
        &self,
        session: ChromeMLSession,
        options: Option<&ChromeMLASRStreamOptions>,
    ) -> ChromeMLASRStream {
        ChromeML::asr_create_stream(self, session, options)
    }
    fn asr_add_audio_chunk(&self, stream: ChromeMLASRStream, audio_buffer: &mut AudioBuffer) {
        ChromeML::asr_add_audio_chunk(self, stream, audio_buffer)
    }
    fn asr_destroy_stream(&self, stream: ChromeMLASRStream) {
        ChromeML::asr_destroy_stream(self, stream)
    }
    fn asr_end_stream(&self, stream: ChromeMLASRStream) {
        ChromeML::asr_end_stream(self, stream)
    }
}

/// The conversions that the C++ does in the mojom traits, and the `base::File`
/// calls, which are in other slices.
pub trait MojoBoundary {
    /// The `SkBitmap` of a mojom bitmap. `None` when it is not valid, which
    /// rejects the message.
    fn bitmap_from_mojom(&self, bitmap: &BitmapWithArbitraryBpp) -> Option<Bitmap>;
    /// `base::File::IsValid()`.
    fn file_is_valid(&self, file: &File) -> bool;
    /// `base::File::TakePlatformFile()`.
    fn take_platform_file(&self, file: File) -> PlatformFile;
    /// `base::File::Duplicate()`. `None` when the file cannot be duplicated.
    fn duplicate_file(&self, file: &File) -> Option<File>;
}

/// `LOG(WARNING)`.
fn log_warning(message: &str) {
    eprintln!("{message}");
}

const CONSTRAINED_DECODING_HINT: Feature = Feature {
    name: "OnDeviceModelConstrainedDecodingHint",
    enabled_by_default: true,
};

/// `GetTemperature`: at least `kMinTemperature`. The C++ `std::max` keeps the
/// first argument unless the second is larger, which matters for NaN.
fn get_temperature(temperature: Option<f32>) -> f32 {
    let value = temperature.unwrap_or(MIN_TEMPERATURE);
    if MIN_TEMPERATURE < value {
        value
    } else {
        MIN_TEMPERATURE
    }
}

/// `GetTopK`: at least `kMinTopK`, and at most the feature's maximum.
fn get_top_k(top_k: Option<u32>) -> u32 {
    let max_top_k = get_on_device_model_max_top_k() as u32;
    let value = top_k.unwrap_or(MIN_TOP_K);
    let value = if MIN_TOP_K < value { value } else { MIN_TOP_K };
    max_top_k.min(value)
}

fn map_input_source(source: odmm::InputSource) -> InputSource {
    match source {
        odmm::InputSource::kUnknown => InputSource::Unknown,
        odmm::InputSource::kUserInput => InputSource::UserInput,
        odmm::InputSource::kModelOutputFeedback => InputSource::ModelOutputFeedback,
    }
}

fn map_token(token: odmm::Token) -> MlToken {
    match token {
        odmm::Token::kSystem => MlToken::System,
        odmm::Token::kModel => MlToken::Model,
        odmm::Token::kUser => MlToken::User,
        odmm::Token::kEnd => MlToken::End,
        odmm::Token::kToolCall => MlToken::ToolCall,
        odmm::Token::kToolResponse => MlToken::ToolResponse,
        odmm::Token::kThought => MlToken::Thought,
    }
}

/// `base::JSONWriter::Write`: `None` when a double is not finite, which the C++
/// writer refuses.
fn json_write(value: &Value) -> Option<String> {
    fn is_finite_tree(value: &Value) -> bool {
        match value {
            Value::Double(number) => number.is_finite(),
            Value::List(list) => list.iter().all(is_finite_tree),
            Value::Dict(dict) => dict.values().all(is_finite_tree),
            _ => true,
        }
    }
    is_finite_tree(value).then(|| value.to_json())
}

fn json_write_dict(dict: &Dict) -> Option<String> {
    json_write(&Value::Dict(dict.clone()))
}

fn convert_tool_declaration(input: odmm::ToolDeclaration) -> Option<MlInputPiece> {
    let Some(input_schema_json) = json_write_dict(&input.input_schema) else {
        log_warning("Failed to serialize tool declaration input_schema.");
        return None;
    };
    Some(MlInputPiece::ToolDeclaration(
        services_device_s1::chrome_ml_tool_types::ToolDeclaration {
            name: input.name,
            description: input.description,
            input_schema_json,
        },
    ))
}

fn convert_tool_call(input: odmm::ToolCall) -> Option<MlInputPiece> {
    let Some(arguments_json) = json_write_dict(&input.arguments) else {
        log_warning("Failed to serialize tool call arguments.");
        return None;
    };
    Some(MlInputPiece::ToolCall(
        services_device_s1::chrome_ml_tool_types::ToolCall {
            call_id: input.call_id,
            name: input.name,
            arguments_json,
        },
    ))
}

fn convert_tool_response(input: odmm::ToolResponse) -> Option<MlInputPiece> {
    let has_error = input
        .error_message
        .as_ref()
        .is_some_and(|message| !message.is_empty());
    let has_result = input
        .result
        .as_ref()
        .is_some_and(|result| !matches!(result, Value::Null));
    if has_error == has_result {
        log_warning("Tool response must have exactly one of result or error_message.");
        return None;
    }

    let mut output = services_device_s1::chrome_ml_tool_types::ToolResponse {
        call_id: input.call_id,
        name: input.name,
        result_json: String::new(),
        error_message: String::new(),
    };
    if has_error {
        output.error_message = input.error_message.unwrap_or_default();
    } else {
        let result = input.result.as_ref()?;
        let Some(result_json) = json_write(result) else {
            log_warning("Failed to serialize tool response result.");
            return None;
        };
        output.result_json = result_json;
    }
    Some(MlInputPiece::ToolResponse(output))
}

/// `ConvertMojomInputPieceToMlInputPiece`. `None` when the piece is not valid.
fn convert_input_piece(
    piece: odmm::InputPiece,
    boundary: &dyn MojoBoundary,
) -> Option<MlInputPiece> {
    match piece {
        odmm::InputPiece::Token(token) => Some(MlInputPiece::Token(map_token(token))),
        odmm::InputPiece::Text(text) => Some(MlInputPiece::Text(text)),
        odmm::InputPiece::Bitmap(bitmap) => boundary
            .bitmap_from_mojom(&bitmap)
            .map(MlInputPiece::Bitmap),
        odmm::InputPiece::Audio(audio) => Some(MlInputPiece::Audio(AudioBuffer {
            sample_rate_hz: audio.sample_rate,
            num_channels: audio.channel_count,
            num_frames: audio.frame_count,
            data: audio.data,
        })),
        odmm::InputPiece::ToolDeclaration(input) => convert_tool_declaration(input),
        odmm::InputPiece::ToolCall(input) => convert_tool_call(input),
        odmm::InputPiece::ToolResponse(input) => convert_tool_response(input),
        odmm::InputPiece::UnknownType(value) => Some(MlInputPiece::Bool(value)),
    }
}

/// `ConvertMojomInputToMlInputPieces`. `None` when any piece is not valid.
fn convert_input(input: odmm::Input, boundary: &dyn MojoBoundary) -> Option<Vec<MlInputPiece>> {
    input
        .pieces
        .into_iter()
        .map(|piece| convert_input_piece(piece, boundary))
        .collect()
}

/// `SessionAccessor::Canceler`: one ChromeML cancel object, which is made on
/// first use, and destroyed on the task runner.
struct Canceler {
    chrome_ml: &'static dyn ChromeMlSessions,
    task_runner: Rc<dyn SequencedTaskRunner>,
    cancel: Cell<ChromeMLCancel>,
}

impl Canceler {
    fn new(
        chrome_ml: &'static dyn ChromeMlSessions,
        task_runner: Rc<dyn SequencedTaskRunner>,
    ) -> Rc<Self> {
        Rc::new(Self {
            chrome_ml,
            task_runner,
            cancel: Cell::new(0),
        })
    }

    /// `Cancel()`: cancels on the task runner.
    fn cancel(self: &Rc<Self>) {
        let this = Rc::clone(self);
        self.task_runner
            .post_task(Box::new(move || this.cancel_internal()));
    }

    /// `get()`: the cancel object, which is created when it is first used.
    fn get(&self) -> ChromeMLCancel {
        if self.cancel.get() == 0 {
            self.cancel.set(self.chrome_ml.create_cancel());
        }
        self.cancel.get()
    }

    fn cancel_internal(&self) {
        self.chrome_ml.cancel_execute_model(self.get());
    }
}

impl Drop for Canceler {
    fn drop(&mut self) {
        // The cancel object is destroyed on the task runner, as in the C++.
        let cancel = self.cancel.get();
        if cancel != 0 {
            let chrome_ml = self.chrome_ml;
            self.task_runner
                .post_task(Box::new(move || chrome_ml.destroy_cancel(cancel)));
        }
    }
}

/// The state of one session, which only the task runner uses.
struct SessionState {
    chrome_ml: &'static dyn ChromeMlSessions,
    features: FeatureList,
    boundary: Rc<dyn MojoBoundary>,
    model: ChromeMLModel,
    /// Optional post-processor model, which the ASR streams use.
    postprocessor_model: ChromeMLModel,
    session: ChromeMLSession,
    enable_thinking: bool,
    asr_stream: ChromeMLASRStream,
}

impl SessionState {
    fn new(
        chrome_ml: &'static dyn ChromeMlSessions,
        features: FeatureList,
        boundary: Rc<dyn MojoBoundary>,
        model: ChromeMLModel,
        postprocessor_model: ChromeMLModel,
    ) -> Self {
        Self {
            chrome_ml,
            features,
            boundary,
            model,
            postprocessor_model,
            session: 0,
            enable_thinking: false,
            asr_stream: 0,
        }
    }
}

impl Drop for SessionState {
    /// The C++ destructor: the ASR stream is destroyed first, then the session.
    fn drop(&mut self) {
        if self.asr_stream != 0 {
            self.chrome_ml.asr_destroy_stream(self.asr_stream);
        }
        self.chrome_ml.destroy_session(self.session);
    }
}

/// The arguments of [`SessionAccessor::create`] that are not the environment.
pub struct SessionConfig {
    /// The model of the session.
    pub model: ChromeMLModel,
    /// The post-processor model of the ASR streams.
    pub postprocessor_model: ChromeMLModel,
    /// The session parameters, which default when `None`.
    pub params: Option<odmm::SessionParams>,
    /// The adaptation to load, if there is one.
    pub adaptation_params: Option<odmm::LoadAdaptationParams>,
    /// The ID of the adaptation file, when it is loaded from a path.
    pub adaptation_id: Option<u32>,
}

/// `ml::SessionAccessor`: a ChromeML session that is used on a task runner.
pub struct SessionAccessor {
    chrome_ml: &'static dyn ChromeMlSessions,
    task_runner: Rc<dyn SequencedTaskRunner>,
    state: Rc<RefCell<SessionState>>,
}

impl SessionAccessor {
    /// `SessionAccessor::Create`. The session is made on the task runner, after
    /// the tasks that are queued before it.
    pub fn create(
        chrome_ml: &'static dyn ChromeMlSessions,
        task_runner: Rc<dyn SequencedTaskRunner>,
        features: FeatureList,
        boundary: Rc<dyn MojoBoundary>,
        config: SessionConfig,
    ) -> SessionAccessor {
        let SessionConfig {
            model,
            postprocessor_model,
            params,
            adaptation_params,
            adaptation_id,
        } = config;
        let state = Rc::new(RefCell::new(SessionState::new(
            chrome_ml,
            features,
            boundary,
            model,
            postprocessor_model,
        )));
        let task_state = Rc::clone(&state);
        task_runner.post_task(Box::new(move || {
            create_internal(&task_state, params, adaptation_params, adaptation_id);
        }));
        SessionAccessor {
            chrome_ml,
            task_runner,
            state,
        }
    }

    /// `Clone`: a new session that copies the thinking setting and the session
    /// of this one.
    pub fn clone_accessor(&self) -> SessionAccessor {
        let (features, boundary, model, postprocessor_model) = {
            let state = self.state.borrow();
            (
                state.features.clone(),
                Rc::clone(&state.boundary),
                state.model,
                state.postprocessor_model,
            )
        };
        let state = Rc::new(RefCell::new(SessionState::new(
            self.chrome_ml,
            features,
            boundary,
            model,
            postprocessor_model,
        )));
        let target = Rc::clone(&state);
        let source = Rc::clone(&self.state);
        self.task_runner.post_task(Box::new(move || {
            clone_from(&target, &source);
        }));
        SessionAccessor {
            chrome_ml: self.chrome_ml,
            task_runner: Rc::clone(&self.task_runner),
            state,
        }
    }

    /// `Append`. `append_failed_callback` runs on the task runner when
    /// `SessionAppend` returns false. The returned function cancels the append.
    pub fn append(
        &self,
        options: odmm::AppendOptions,
        bad_message_callback: ReportBadMessageCallback,
        context_saved_fn: ChromeMLContextSavedFn,
        append_failed_callback: Box<dyn FnOnce()>,
    ) -> ChromeMLCancelFn {
        let canceler = Canceler::new(self.chrome_ml, Rc::clone(&self.task_runner));
        let task_state = Rc::clone(&self.state);
        let task_canceler = Rc::clone(&canceler);
        self.task_runner.post_task(Box::new(move || {
            append_internal(
                &task_state,
                options,
                bad_message_callback,
                context_saved_fn,
                append_failed_callback,
                &task_canceler,
            );
        }));
        Rc::new(move || canceler.cancel())
    }

    /// `Generate`. The constraint comes from `constraint_factory`, which the
    /// caller keeps.
    pub fn generate(
        &self,
        options: odmm::GenerateOptions,
        constraint_factory: Rc<RefCell<ConstraintFactory>>,
        model_response_prefix: Option<String>,
        output_fn: ChromeMLGenerateOutputFn,
    ) -> ChromeMLCancelFn {
        let canceler = Canceler::new(self.chrome_ml, Rc::clone(&self.task_runner));
        let task_state = Rc::clone(&self.state);
        let task_canceler = Rc::clone(&canceler);
        self.task_runner.post_task(Box::new(move || {
            generate_internal(
                &task_state,
                options,
                &constraint_factory,
                model_response_prefix,
                output_fn,
                &task_canceler,
            );
        }));
        Rc::new(move || canceler.cancel())
    }

    /// `Score`.
    pub fn score(&self, text: String, score_fn: ChromeMLScoreFn) {
        let task_state = Rc::clone(&self.state);
        self.task_runner.post_task(Box::new(move || {
            score_internal(&task_state, &text, &score_fn);
        }));
    }

    /// `GetProbabilitiesBlocking`.
    pub fn get_probabilities_blocking(
        &self,
        input: String,
        get_prob_fn: ChromeMLGetProbabilitiesBlockingFn,
    ) {
        let task_state = Rc::clone(&self.state);
        self.task_runner.post_task(Box::new(move || {
            get_probabilities_blocking_internal(&task_state, &input, &get_prob_fn);
        }));
    }

    /// `Hint`: starts the tokenizer early when the hint asks for it, and the
    /// feature is on.
    pub fn hint(
        &self,
        options: odmm::HintOptions,
        constraint_factory: Rc<RefCell<ConstraintFactory>>,
    ) {
        let task_state = Rc::clone(&self.state);
        self.task_runner.post_task(Box::new(move || {
            hint_internal(&task_state, &options, &constraint_factory);
        }));
    }

    /// `SizeInTokens`. Reports 0 when the input is not valid.
    pub fn size_in_tokens(
        &self,
        input: odmm::Input,
        bad_message_callback: ReportBadMessageCallback,
        size_in_tokens_fn: ChromeMLSizeInTokensFn,
    ) {
        let task_state = Rc::clone(&self.state);
        self.task_runner.post_task(Box::new(move || {
            size_in_tokens_internal(&task_state, input, bad_message_callback, &size_in_tokens_fn);
        }));
    }

    /// `CreateAsrStream`. `done_callback` runs on `caller` with the error, if
    /// there is one.
    pub fn create_asr_stream(
        &self,
        options: odmm::AsrStreamOptions,
        output_fn: ChromeMLASRStreamOutputFn,
        done_callback: Box<dyn FnOnce(Option<odmm::AsrError>)>,
        caller: Rc<dyn SequencedTaskRunner>,
    ) {
        let task_state = Rc::clone(&self.state);
        self.task_runner.post_task(Box::new(move || {
            let result = create_asr_stream_internal(&task_state, &options, output_fn);
            caller.post_task(Box::new(move || done_callback(result)));
        }));
    }

    /// `EndAsrStream`: flushes the remaining audio, then runs `done_callback`
    /// on `caller`.
    pub fn end_asr_stream(
        &self,
        done_callback: Box<dyn FnOnce()>,
        caller: Rc<dyn SequencedTaskRunner>,
    ) {
        let task_state = Rc::clone(&self.state);
        self.task_runner.post_task(Box::new(move || {
            end_asr_stream_internal(&task_state);
            caller.post_task(done_callback);
        }));
    }

    /// `AsrAddAudioChunk`.
    pub fn asr_add_audio_chunk(&self, data: odmm::AudioData) {
        let task_state = Rc::clone(&self.state);
        self.task_runner.post_task(Box::new(move || {
            asr_add_audio_chunk_internal(&task_state, data);
        }));
    }
}

impl Drop for SessionAccessor {
    /// The state is released on the task runner, after the tasks that are
    /// queued on it.
    fn drop(&mut self) {
        let state = Rc::clone(&self.state);
        self.task_runner.post_task(Box::new(move || drop(state)));
    }
}

/// `SessionAccessor::ScoreInternal`.
fn score_internal(state: &RefCell<SessionState>, text: &str, score_fn: &ChromeMLScoreFn) {
    let (chrome_ml, session) = session_handle(state);
    chrome_ml.session_score(session, text.as_bytes(), score_fn);
}

/// `SessionAccessor::GetProbabilitiesBlockingInternal`.
fn get_probabilities_blocking_internal(
    state: &RefCell<SessionState>,
    input: &str,
    get_prob_fn: &ChromeMLGetProbabilitiesBlockingFn,
) {
    let (chrome_ml, session) = session_handle(state);
    chrome_ml.session_get_probabilities_blocking(session, input.as_bytes(), get_prob_fn);
}

/// `SessionAccessor::HintInternal`.
fn hint_internal(
    state: &RefCell<SessionState>,
    options: &odmm::HintOptions,
    constraint_factory: &RefCell<ConstraintFactory>,
) {
    let (enabled, model, session) = {
        let state = state.borrow();
        (
            options.constrained_decoding_hint
                && state.features.is_enabled(&CONSTRAINED_DECODING_HINT),
            state.model,
            state.session,
        )
    };
    if enabled {
        constraint_factory
            .borrow_mut()
            .initialize_tokenizer(model, session);
    }
}

/// `SessionAccessor::SizeInTokensInternal`.
fn size_in_tokens_internal(
    state: &RefCell<SessionState>,
    input: odmm::Input,
    bad_message_callback: ReportBadMessageCallback,
    size_in_tokens_fn: &ChromeMLSizeInTokensFn,
) {
    let (chrome_ml, session, model, boundary) = {
        let state = state.borrow();
        (
            state.chrome_ml,
            state.session,
            state.model,
            Rc::clone(&state.boundary),
        )
    };
    let Some(converted) = convert_input(input, boundary.as_ref()) else {
        bad_message_callback("SessionAccessor::SizeInTokensInternal: failed to convert input");
        log_warning("SizeInTokensInternal: failed to convert input pieces; reporting size 0.");
        size_in_tokens_fn(0);
        return;
    };
    chrome_ml.session_size_in_tokens_input_piece(session, model, &converted, size_in_tokens_fn);
}

/// The ChromeML object and the session of a state.
fn session_handle(
    state: &RefCell<SessionState>,
) -> (&'static dyn ChromeMlSessions, ChromeMLSession) {
    let state = state.borrow();
    (state.chrome_ml, state.session)
}

/// `SessionAccessor::CreateInternal`.
fn create_internal(
    state: &RefCell<SessionState>,
    params: Option<odmm::SessionParams>,
    adaptation_params: Option<odmm::LoadAdaptationParams>,
    adaptation_id: Option<u32>,
) {
    let (chrome_ml, model, features, boundary) = {
        let state = state.borrow();
        (
            state.chrome_ml,
            state.model,
            state.features.clone(),
            Rc::clone(&state.boundary),
        )
    };

    // Without parameters the defaults are used, and the sampling values are
    // clamped as with given parameters.
    let params = match params {
        None => odmm::SessionParams {
            top_k: get_top_k(None),
            temperature: get_temperature(None),
            ..odmm::SessionParams::default()
        },
        Some(mut params) => {
            params.top_k = get_top_k(Some(params.top_k));
            params.temperature = get_temperature(Some(params.temperature));
            params
        }
    };
    let enable_thinking = params.capabilities.thinking;
    state.borrow_mut().enable_thinking = enable_thinking;

    let mut data = ChromeMLModelData::default();
    if let Some(adaptation) = adaptation_params {
        let assets = adaptation.assets;
        let weights_path = assets
            .weights_path
            .map(|path| path.path)
            .unwrap_or_default();
        let weights_valid = assets
            .weights
            .as_ref()
            .is_some_and(|weights| boundary.file_is_valid(weights));
        if weights_valid || !weights_path.is_empty() {
            if let (true, Some(weights)) = (weights_valid, assets.weights) {
                data.weights_file = boundary.take_platform_file(weights);
            } else {
                data.model_path = Some(weights_path);
            }
            data.file_id = adaptation_id;
        }
    }

    let descriptor = ChromeMLAdaptationDescriptor {
        model_data: &data,
        max_tokens: params.max_tokens,
        top_k: params.top_k,
        temperature: params.temperature,
        enable_image_input: params.capabilities.image_input,
        enable_audio_input: params.capabilities.audio_input,
        allow_speculative_decoding: features.is_enabled(&ON_DEVICE_MODEL_SPECULATIVE_DECODING),
        enable_thinking,
    };
    let session = chrome_ml.create_session(model, Some(&descriptor));
    state.borrow_mut().session = session;
}

/// `SessionAccessor::CloneFrom`.
fn clone_from(target: &RefCell<SessionState>, source: &RefCell<SessionState>) {
    let (chrome_ml, enable_thinking, source_session) = {
        let source = source.borrow();
        (source.chrome_ml, source.enable_thinking, source.session)
    };
    let session = chrome_ml.clone_session(source_session);
    let mut target = target.borrow_mut();
    target.enable_thinking = enable_thinking;
    target.session = session;
}

/// `SessionAccessor::AppendInternal`.
fn append_internal(
    state: &RefCell<SessionState>,
    options: odmm::AppendOptions,
    bad_message_callback: ReportBadMessageCallback,
    context_saved_fn: ChromeMLContextSavedFn,
    append_failed_callback: Box<dyn FnOnce()>,
    canceler: &Rc<Canceler>,
) {
    let (chrome_ml, session, boundary) = {
        let state = state.borrow();
        (state.chrome_ml, state.session, Rc::clone(&state.boundary))
    };

    let source = map_input_source(options.input_source);
    if options.input_source == odmm::InputSource::kUnknown {
        log_warning("AppendOptions called with kUnknown InputSource");
    }

    let Some(input) = convert_input(options.input, boundary.as_ref()) else {
        bad_message_callback("SessionAccessor::AppendInternal: failed to convert input");
        // The request is completed with 0 tokens, so the queue of requests is
        // not blocked after the bad message.
        log_warning(
            "AppendInternal: failed to convert input pieces; completing with 0 tokens appended.",
        );
        context_saved_fn(0);
        return;
    };
    let append_options = ChromeMLAppendOptions {
        input: &input,
        max_tokens: options.max_tokens,
        context_saved_fn: Some(context_saved_fn),
        input_source: source,
    };
    if !chrome_ml.session_append(session, &append_options, canceler.get()) {
        // The session does not call `context_saved_fn` now, so the request
        // ends here.
        append_failed_callback();
    }
}

/// `SessionAccessor::GenerateInternal`.
fn generate_internal(
    state: &RefCell<SessionState>,
    options: odmm::GenerateOptions,
    constraint_factory: &RefCell<ConstraintFactory>,
    model_response_prefix: Option<String>,
    output_fn: ChromeMLGenerateOutputFn,
    canceler: &Rc<Canceler>,
) {
    let (chrome_ml, session, model, enable_thinking_allowed) = {
        let state = state.borrow();
        (
            state.chrome_ml,
            state.session,
            state.model,
            state.enable_thinking,
        )
    };

    let mut constraint: ChromeMLConstraint = 0;
    if let Some(response_constraint) = options.constraint.as_ref() {
        constraint = constraint_factory.borrow_mut().create_constraint(
            session,
            model,
            response_constraint,
            model_response_prefix.as_deref(),
        );
        if constraint == 0 {
            output_fn(Some(&ChromeMLGenerateOutput {
                status: ChromeMLGenerateStatus::InvalidConstraint,
                text: None,
                thought: None,
                tool_calls: Vec::new(),
                tokens_decoded: 0,
            }));
            return;
        }
    }

    let enable_thinking = enable_thinking_allowed && options.enable_thinking;
    let generate_options = ChromeMLGenerateOptions {
        max_output_tokens: options.max_output_tokens,
        constraint,
        output_fn: Some(output_fn),
        enable_thinking,
        thinking_token_budget: if enable_thinking {
            options.thinking_token_budget
        } else {
            0
        },
    };
    chrome_ml.session_generate(session, &generate_options, canceler.get());
}

/// The ChromeML options of an ASR stream, from the features. The defaults of
/// the C++ designated initializers are set here, including the decoder prefill
/// backoff of -1, which the struct's own default does not have.
fn asr_stream_options(
    features: &FeatureList,
    polisher_model: ChromeMLModel,
    options: &odmm::AsrStreamOptions,
    output_fn: ChromeMLASRStreamOutputFn,
) -> ChromeMLASRStreamOptions {
    let mut result = ChromeMLASRStreamOptions {
        sample_rate_hz: options.sample_rate_hz,
        output_fn: Some(output_fn),
        decoder_prefill_backoff: -1,
        language: options
            .language
            .as_deref()
            .map(|language| c_str(language).to_owned()),
        polisher_model,
        enable_token_stability: false,
        interim_token_holdback: -1,
        interim_release_silence_ms: -1,
        interim_stability_steps: -1,
        enable_draft_verification: false,
        final_decoder_prefill_backoff: -2,
    };

    let decoder_prefill_enabled = features.is_enabled(&ON_DEVICE_MODEL_ASR_DECODER_PREFILL);
    if decoder_prefill_enabled {
        result.decoder_prefill_backoff = ON_DEVICE_MODEL_ASR_DECODER_PREFILL_BACKOFF.get(features);
    }
    if features.is_enabled(&ON_DEVICE_MODEL_ASR_TOKEN_STABILITY) {
        result.enable_token_stability = true;
        result.interim_token_holdback = ON_DEVICE_MODEL_ASR_INTERIM_TOKEN_HOLDBACK.get(features);
        result.interim_release_silence_ms =
            ON_DEVICE_MODEL_ASR_INTERIM_RELEASE_SILENCE_MS.get(features);
        result.interim_stability_steps = ON_DEVICE_MODEL_ASR_INTERIM_STABILITY_STEPS.get(features);
    }
    if features.is_enabled(&ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING) {
        result.enable_draft_verification =
            ON_DEVICE_MODEL_ASR_ENABLE_DRAFT_VERIFICATION.get(features);
        result.final_decoder_prefill_backoff =
            ON_DEVICE_MODEL_ASR_FINAL_DECODER_PREFILL_BACKOFF.get(features);
        // `GetFieldTrialParamValueByFeature` is empty when the feature is off or
        // the parameter is not set.
        let backoff_param_set = features
            .param(
                &ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING,
                ON_DEVICE_MODEL_ASR_INTERIM_DECODER_PREFILL_BACKOFF.name,
            )
            .is_some_and(|value| !value.is_empty());
        if !decoder_prefill_enabled || backoff_param_set {
            result.decoder_prefill_backoff =
                ON_DEVICE_MODEL_ASR_INTERIM_DECODER_PREFILL_BACKOFF.get(features);
        }
    }
    result
}

/// `c_str()` of a `std::string`: the text up to the first NUL.
fn c_str(text: &str) -> &str {
    text.split('\0').next().unwrap_or_default()
}

/// `SessionAccessor::CreateAsrStreamInternal`. `None` on success.
fn create_asr_stream_internal(
    state: &RefCell<SessionState>,
    options: &odmm::AsrStreamOptions,
    output_fn: ChromeMLASRStreamOutputFn,
) -> Option<odmm::AsrError> {
    let (chrome_ml, session, polisher_model, features) = {
        let state = state.borrow();
        assert_eq!(
            state.asr_stream, 0,
            "Multiple streams on a session is not supported."
        );
        (
            state.chrome_ml,
            state.session,
            state.postprocessor_model,
            state.features.clone(),
        )
    };
    let asr_options = asr_stream_options(&features, polisher_model, options, output_fn);
    let stream = chrome_ml.asr_create_stream(session, Some(&asr_options));
    if stream == 0 {
        return Some(odmm::AsrError::kInitializationFailed);
    }
    state.borrow_mut().asr_stream = stream;
    None
}

/// `SessionAccessor::EndAsrStreamInternal`.
fn end_asr_stream_internal(state: &RefCell<SessionState>) {
    let (chrome_ml, stream) = {
        let state = state.borrow();
        (state.chrome_ml, state.asr_stream)
    };
    if stream == 0 {
        return;
    }
    // Blocks until the remaining audio has been processed.
    chrome_ml.asr_end_stream(stream);
}

/// `SessionAccessor::AsrAddAudioChunkInternal`.
fn asr_add_audio_chunk_internal(state: &RefCell<SessionState>, data: odmm::AudioData) {
    let (chrome_ml, stream) = {
        let state = state.borrow();
        (state.chrome_ml, state.asr_stream)
    };
    if stream == 0 {
        return;
    }
    let mut audio = AudioBuffer {
        sample_rate_hz: data.sample_rate,
        num_channels: data.channel_count,
        num_frames: data.frame_count,
        data: data.data,
    };
    chrome_ml.asr_add_audio_chunk(stream, &mut audio);
}

#[cfg(test)]
mod tests;
