// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fixture of the session tests: a fake on-device service, a launcher that
//! can crash it, the request and config builders, and a holder of the
//! streamed responses.
//!
//! This stands in for `SessionImplTest` of `session_impl_unittest.cc`, which
//! starts the session through `ModelBrokerState::StartSession` and runs it
//! against `services/on_device_model/public/cpp/test_support/fake_service`.
//! The broker is replaced by [`FakeClient`], which starts the sessions of the
//! fake service directly. The fake service follows `FakeOnDeviceSession` for
//! the behaviour that these tests depend on:
//!
//! - `Append()` stores the input, and reports the tokens it processed to the
//!   client. The count is the size of the rendered input, capped at the
//!   `max_tokens` of the call.
//! - `Generate()` streams the stored inputs as `ctx:...` chunks, then a
//!   `TopK: ..., Temp: ...` chunk when the sampling params are not the minimum,
//!   then a summary. A `Priority: background` chunk comes first when the session
//!   is in the background. A non-empty `Settings::execute_result` replaces the
//!   output.
//! - `Score()` always gives `0.5`.
//!
//! Differences from the C++ fake, which the tests here do not reach:
//! - The mojo stand-in carries no disconnect reason. A responder that is
//!   reset with an error reason only closes its pipe, so the session sees
//!   `GenerateError::kUnknown`.
//! - Tool pieces are not rendered, and the bitmaps and audio are only marked
//!   as `<image>` or `<audio>`, as the C++ does. No test here sends a tool piece.
//! - The service runs on the task queue of the fixture, not on a service
//!   process, so `CrashService()` is dropping the receivers.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::components::optimization_guide::public::mojom::model_broker::OnDeviceFeature;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    AppendOptions, ContextClient, GenerateError, GenerateOptions, HintOptions, Input, InputPiece,
    Priority, ResponseChunk, ResponseConstraint, ResponseSummary, Session, SessionParams,
    StreamingResponder, Token,
};
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::components::optimization_guide::proto::descriptors::{
    ProtoDescriptor, ProtoField,
};
use chromium_proto::components::optimization_guide::proto::model_quality_metadata::ModelExecutionInfo;
use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::{
    OnDeviceModelExecutionFeatureConfig, OnDeviceModelExecutionInputConfig,
    OnDeviceModelExecutionOutputConfig, SamplingParams as SamplingParamsConfig,
};
use chromium_proto::components::optimization_guide::proto::substitution::{
    StringArg, StringArg_ArgOneof, StringSubstitution, SubstitutedString,
};
use components_optimization_guide_s1::on_device_model_names::OnDeviceBaseModel;
use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
use components_optimization_guide_s2::on_device_features::to_model_execution_feature_proto;
use components_optimization_guide_s3::on_device_capability::{
    OnDeviceError, OptimizationGuideModelExecutionResultStreamingCallback,
    OptimizationGuideModelStreamingExecutionResult, SamplingParams, SessionConfigParams,
};
use components_optimization_guide_s3::response_parser::{
    ParseResult, ResponseParser, ResultCallback,
};
use components_optimization_guide_s9::on_device_model_feature_adapter::{
    OnDeviceModelFeatureAdapter, ResponseParserFactory,
};

use crate::on_device_context::{BitmapToMojom, OnDeviceOptions, OnDeviceOptionsClient};
use crate::session_impl::SessionImpl;
use crate::substitution::fake_proto::{FakeProto, Kind};
use chromium_mojom::skia::public::mojom::bitmap::BitmapWithArbitraryBpp;
use chromium_mojom::skia::public::mojom::image_info::ImageInfo as MojomImageInfo;
use third_party_api::skia::Bitmap;

/// The feature of the tests: `OnDeviceFeature::kTest`.
pub const FEATURE: OnDeviceFeature = OnDeviceFeature::kTest;

/// `FakeOnDeviceServiceSettings`: what the tests change in the fake service.
#[derive(Default)]
pub struct Settings {
    /// `set_execute_error()`: the responder is reset when a generate starts.
    pub execute_error: Cell<Option<GenerateError>>,
    /// `set_execute_result()`: the chunks of the output. Empty for the default
    /// output, which streams the contexts.
    pub execute_result: RefCell<Vec<String>>,
    /// `set_size_in_tokens()`: the size that every size call gives. Zero for
    /// the size of the input.
    pub size_in_tokens: Cell<u32>,
    /// `service_disconnect_reason = kGpuBlocked`: a launched service is shut
    /// down at once, and the model is not used after that.
    pub gpu_blocked: Cell<bool>,
    /// `set_append_delay()`: the appends are held, and do not complete, until
    /// the service crashes. The client of a held append is closed then.
    pub append_hold: Cell<bool>,
}

/// The sessions that the service runs. Crashing the service closes them all.
pub struct Launcher {
    settings: Rc<Settings>,
    /// The receivers of the live sessions, which hold the sessions.
    live: RefCell<Vec<Receiver<dyn Session>>>,
    /// Whether a session started since the flag was last cleared.
    did_launch: Cell<bool>,
    /// Whether the model may be used. It is false after a GPU-blocked shutdown.
    usable: Cell<bool>,
    /// The clients of the held appends. See [`Settings::append_hold`].
    held: RefCell<Vec<Remote<dyn ContextClient>>>,
}

impl Launcher {
    fn new(settings: Rc<Settings>) -> Rc<Self> {
        Rc::new(Self {
            settings,
            live: RefCell::default(),
            did_launch: Cell::new(false),
            usable: Cell::new(true),
            held: RefCell::default(),
        })
    }

    /// `CrashService()`: closes the pipes of the live sessions.
    pub fn crash_service(&self) {
        // The receivers are dropped after the borrow ends, since each drop
        // runs the disconnect handlers of the other end.
        let old = std::mem::take(&mut *self.live.borrow_mut());
        let held = std::mem::take(&mut *self.held.borrow_mut());
        drop(old);
        drop(held);
    }

    /// Whether a session was started since [`Self::clear_did_launch`].
    pub fn did_launch(&self) -> bool {
        self.did_launch.get()
    }

    /// `clear_did_launch_service()`.
    pub fn clear_did_launch(&self) {
        self.did_launch.set(false);
    }

    fn track(&self, receiver: Receiver<dyn Session>) {
        self.did_launch.set(true);
        self.live.borrow_mut().push(receiver);
        if self.settings.gpu_blocked.get() {
            self.usable.set(false);
            self.crash_service();
        }
    }
}

/// The session of the fake service: it holds the stored inputs.
pub struct FakeSession {
    launcher: Weak<Launcher>,
    settings: Rc<Settings>,
    params: SessionParams,
    contexts: RefCell<Vec<AppendOptions>>,
    priority: Cell<Priority>,
    /// Whether the last hint asked for constrained decoding.
    constrained_decoding_hint: Cell<bool>,
}

impl FakeSession {
    fn new(launcher: &Rc<Launcher>, params: SessionParams) -> Rc<Self> {
        Rc::new(Self {
            launcher: Rc::downgrade(launcher),
            settings: launcher.settings.clone(),
            params,
            contexts: RefCell::new(Vec::new()),
            priority: Cell::new(Priority::kForeground),
            constrained_decoding_hint: Cell::new(false),
        })
    }

    /// The text of the input, as `OnDeviceInputToString()` of the fake.
    fn input_to_string(&self, input: &Input) -> String {
        let mut result = String::new();
        for piece in &input.pieces {
            match piece {
                InputPiece::Token(token) => result.push_str(placeholder(*token)),
                InputPiece::Text(text) => result.push_str(text),
                InputPiece::Bitmap(_) => {
                    result.push_str(if self.params.capabilities.image_input {
                        "<image>"
                    } else {
                        "<unsupported>"
                    });
                }
                InputPiece::Audio(_) => {
                    result.push_str(if self.params.capabilities.audio_input {
                        "<audio>"
                    } else {
                        "<unsupported>"
                    });
                }
                InputPiece::UnknownType(_) => result.push_str("<unknown>"),
                InputPiece::ToolDeclaration(_)
                | InputPiece::ToolResponse(_)
                | InputPiece::ToolCall(_) => {}
            }
        }
        result
    }

    /// `CtxToString()`: the rendered input, cut to `max_tokens` with the
    /// `max:` suffix when `max_tokens` is set.
    fn ctx_to_string(&self, options: &AppendOptions) -> String {
        let mut context = self.input_to_string(&options.input);
        let mut suffix = String::new();
        if options.max_tokens > 0 {
            let max = options.max_tokens as usize;
            if max < context.len() {
                // The inputs of the tests are ASCII, so a cut is on a character boundary.
                context.truncate(max);
            }
            suffix = format!(" max:{}", options.max_tokens);
        }
        context + &suffix
    }

    /// Whether the sampling params are not the minimum ones.
    fn has_sampling_chunk(&self) -> bool {
        self.params.top_k != MIN_TOP_K || self.params.temperature != MIN_TEMPERATURE
    }
}

/// `ml::kMinTopK`.
const MIN_TOP_K: u32 = 1;
/// `ml::kMinTemperature`.
const MIN_TEMPERATURE: f32 = 0.0;

fn placeholder(token: Token) -> &'static str {
    match token {
        Token::kEnd => "E",
        Token::kModel => "M",
        Token::kSystem => "S",
        Token::kUser => "U",
        Token::kToolCall => "TC",
        Token::kToolResponse => "TR",
        Token::kThought => "T",
    }
}

/// A chunk of the output, with the execution duration that the first chunk of
/// a stream carries, as `std::exchange` gives it in the C++ fake.
fn chunk(text: String, pending_duration: &mut Option<TimeDelta>) -> ResponseChunk {
    ResponseChunk {
        text,
        safety_info: None,
        thought: None,
        execution_duration: pending_duration.take(),
    }
}

impl Session for FakeSession {
    fn append(&self, options: AppendOptions, client: Option<PendingRemote<dyn ContextClient>>) {
        // A client that is gone before the append runs cancels the request.
        let remote = client.map(|client| client.bind());
        if let Some(remote) = &remote {
            if !remote.is_connected() {
                return;
            }
        }
        if self.settings.append_hold.get() {
            // The append never completes. The client is kept until the service
            // crashes, which closes it.
            if let (Some(launcher), Some(remote)) = (self.launcher.upgrade(), remote) {
                launcher.held.borrow_mut().push(remote);
            }
            return;
        }
        let input_tokens = self.input_to_string(&options.input).len() as u32;
        let max_tokens = if options.max_tokens > 0 {
            options.max_tokens
        } else {
            input_tokens
        };
        let tokens_processed = input_tokens.min(max_tokens);
        self.contexts.borrow_mut().push(options);
        if let Some(remote) = remote {
            remote.call(move |client: &(dyn ContextClient + 'static)| {
                client.on_complete(tokens_processed, Some(TimeDelta::ZERO));
            });
        }
    }

    fn generate(&self, options: GenerateOptions, responder: PendingRemote<dyn StreamingResponder>) {
        let remote = responder.bind();
        if self.settings.execute_error.get().is_some() {
            // The C++ fake resets the responder with the error. This stand-in
            // closes the pipe, which the session reads as `kUnknown`.
            drop(remote);
            return;
        }
        let mut pending_duration = Some(TimeDelta::ZERO);
        let mut output_token_count: u32 = 0;
        let execute_result = self.settings.execute_result.borrow().clone();
        if execute_result.is_empty() {
            if self.priority.get() == Priority::kBackground {
                let text = "Priority: background".to_string();
                remote.call(move |r: &(dyn StreamingResponder + 'static)| {
                    r.on_response(ResponseChunk {
                        text,
                        safety_info: None,
                        thought: None,
                        execution_duration: None,
                    });
                });
            }
            if self.constrained_decoding_hint.get() {
                let text = "Hint: constrained_decoding ".to_string();
                remote.call(move |r: &(dyn StreamingResponder + 'static)| {
                    r.on_response(ResponseChunk {
                        text,
                        safety_info: None,
                        thought: None,
                        execution_duration: None,
                    });
                });
            }
            if let Some(constraint) = &options.constraint {
                let text = match constraint {
                    ResponseConstraint::JsonSchema(schema) => {
                        format!("Constraint: json {schema}")
                    }
                    ResponseConstraint::Regex(regex) => format!("Constraint: regex {regex}"),
                    ResponseConstraint::UnknownType(_) => "Constraint: unknown".to_string(),
                };
                remote.call(move |r: &(dyn StreamingResponder + 'static)| {
                    r.on_response(ResponseChunk {
                        text,
                        safety_info: None,
                        thought: None,
                        execution_duration: None,
                    });
                });
            }
            let contexts = self.contexts.borrow().clone();
            for context in &contexts {
                let text = self.ctx_to_string(context);
                if text.is_empty() {
                    continue;
                }
                output_token_count += text.len() as u32;
                let response = chunk(text, &mut pending_duration);
                remote.call(move |r: &(dyn StreamingResponder + 'static)| r.on_response(response));
            }
            if self.has_sampling_chunk() {
                let text = format!(
                    "TopK: {}, Temp: {}",
                    self.params.top_k, self.params.temperature
                );
                let response = chunk(text, &mut pending_duration);
                remote.call(move |r: &(dyn StreamingResponder + 'static)| r.on_response(response));
            }
        } else {
            for text in execute_result {
                output_token_count += text.len() as u32;
                let response = chunk(text, &mut pending_duration);
                remote.call(move |r: &(dyn StreamingResponder + 'static)| r.on_response(response));
            }
        }
        // One more token for the end of the output, capped at the maximum.
        let mut summary_tokens = output_token_count + 1;
        if options.max_output_tokens > 0 && summary_tokens > options.max_output_tokens {
            summary_tokens = options.max_output_tokens;
        }
        let summary = ResponseSummary {
            safety_info: None,
            output_token_count: summary_tokens,
            execution_duration: Some(TimeDelta::ZERO),
        };
        remote.call(move |r: &(dyn StreamingResponder + 'static)| r.on_complete(summary));
    }

    fn get_size_in_tokens(&self, input: Input, callback: Box<dyn FnOnce(u32)>) {
        let size = self.settings.size_in_tokens.get();
        if size != 0 {
            callback(size);
            return;
        }
        callback(self.input_to_string(&input).len() as u32);
    }

    fn score(&self, _text: String, callback: Box<dyn FnOnce(f32)>) {
        callback(0.5);
    }

    fn clone(&self, session: PendingReceiver<dyn Session>) {
        let Some(launcher) = self.launcher.upgrade() else {
            return;
        };
        let clone = FakeSession::new(&launcher, self.params.clone());
        *clone.contexts.borrow_mut() = self.contexts.borrow().clone();
        clone.priority.set(self.priority.get());
        clone
            .constrained_decoding_hint
            .set(self.constrained_decoding_hint.get());
        launcher.track(session.bind(clone));
    }

    fn get_probabilities_blocking(&self, _text: String, callback: Box<dyn FnOnce(Vec<f32>)>) {
        // The session tests do not call this.
        callback(Vec::new());
    }

    fn set_priority(&self, priority: Priority) {
        self.priority.set(priority);
    }

    fn asr_stream(
        &self,
        _options: chromium_mojom::services::on_device_model::public::mojom::on_device_model::AsrStreamOptions,
        _stream: PendingReceiver<dyn chromium_mojom::services::on_device_model::public::mojom::on_device_model::AsrStreamInput>,
        _responder: PendingRemote<dyn chromium_mojom::services::on_device_model::public::mojom::on_device_model::AsrStreamResponder>,
    ) {
        // The session tests do not call this.
    }

    fn hint(&self, options: HintOptions) {
        self.constrained_decoding_hint
            .set(options.constrained_decoding_hint);
    }

    fn score_tokens(&self, texts: Vec<String>, callback: Box<dyn FnOnce(Option<Vec<f32>>)>) {
        callback(Some(vec![0.5; texts.len()]));
    }
}

/// The broker of the tests: it starts the sessions of the fake service.
pub struct FakeClient {
    launcher: Rc<Launcher>,
}

impl OnDeviceOptionsClient for FakeClient {
    fn clone_client(&self) -> Box<dyn OnDeviceOptionsClient> {
        Box::new(FakeClient {
            launcher: self.launcher.clone(),
        })
    }

    fn should_use(&self) -> bool {
        self.launcher.usable.get()
    }

    fn start_session(&self, pending: PendingReceiver<dyn Session>, params: SessionParams) {
        let session = FakeSession::new(&self.launcher, params);
        let target: Rc<dyn Session> = session;
        self.launcher.track(pending.bind(target));
    }

    fn on_response_completed(&self) {}
}

/// The parser of the output. The output is the text itself, which the
/// `ComposeResponse` of the fixture would hold in its `output` field.
struct EchoParser;

impl ResponseParser for EchoParser {
    fn parse_async(&self, redacted_output: &[u8], result_callback: ResultCallback) {
        result_callback(ParseResult::Ok(ProtoAny {
            value: Some(redacted_output.to_vec()),
            ..ProtoAny::default()
        }));
    }

    fn suppress_parsing_incomplete_response(&self) -> bool {
        false
    }
}

/// Gives every feature config the [`EchoParser`].
struct EchoParserFactory;

impl ResponseParserFactory for EchoParserFactory {
    fn create(
        &self,
        _config: &OnDeviceModelExecutionOutputConfig,
    ) -> Option<Box<dyn ResponseParser>> {
        Some(Box::new(EchoParser))
    }
}

/// The bitmap conversion of the tests. It keeps the size, row bytes and pixels
/// of the bitmap, as the `SkBitmap` typemap does, so that two bitmaps of
/// different sizes do not match.
fn bitmap_to_mojom_of_test() -> BitmapToMojom {
    Rc::new(|bitmap: &Bitmap| BitmapWithArbitraryBpp {
        image_info: MojomImageInfo {
            width: u32::try_from(bitmap.width()).unwrap_or(0),
            height: u32::try_from(bitmap.height()).unwrap_or(0),
            ..Default::default()
        },
        UNUSED_row_bytes: u64::try_from(bitmap.row_bytes()).unwrap_or(0),
        pixel_data: bitmap.pixels().to_vec(),
    })
}

/// `ProtoField({tags})`.
fn field(tags: &[i32]) -> ProtoField {
    ProtoField {
        proto_descriptors: tags
            .iter()
            .map(|&tag| ProtoDescriptor {
                tag_number: tag,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// `UserInputField()`: `ComposeRequest.generate_params.user_input`.
fn user_input_field() -> ProtoField {
    field(&[7, 1])
}

/// `PageUrlField()`: `ComposeRequest.page_metadata.page_url`.
fn page_url_field() -> ProtoField {
    field(&[3, 2])
}

/// A substitution with one candidate, which reads `proto_field`.
fn candidate(
    proto_field: ProtoField,
) -> chromium_proto::components::optimization_guide::proto::substitution::StringSubstitution {
    StringSubstitution {
        candidates: vec![StringArg {
            arg: Some(StringArg_ArgOneof::ProtoField(proto_field)),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// `SimpleComposeConfig()`: the input of the compose feature, with the
/// `execute:%s%s` template for the execute input and `ctx:%s` for the context.
pub fn simple_compose_config() -> OnDeviceModelExecutionFeatureConfig {
    OnDeviceModelExecutionFeatureConfig {
        feature: Some(to_model_execution_feature_proto(FEATURE)),
        input_config: Some(OnDeviceModelExecutionInputConfig {
            request_base_name: Some("optimization_guide.proto.ComposeRequest".to_string()),
            execute_substitutions: vec![SubstitutedString {
                string_template: "execute:%s%s".to_string(),
                substitutions: vec![candidate(user_input_field()), candidate(page_url_field())],
                ..Default::default()
            }],
            input_context_substitutions: vec![SubstitutedString {
                string_template: "ctx:%s".to_string(),
                substitutions: vec![candidate(user_input_field())],
                ..Default::default()
            }],
            ..Default::default()
        }),
        output_config: Some(response_holder_output_config()),
        ..Default::default()
    }
}

/// `ResponseHolderOutputConfig()`: the output is field 1 of `ComposeResponse`.
pub fn response_holder_output_config() -> OnDeviceModelExecutionOutputConfig {
    OnDeviceModelExecutionOutputConfig {
        proto_type: Some("optimization_guide.proto.ComposeResponse".to_string()),
        proto_field: Some(field(&[1])),
        ..Default::default()
    }
}

/// `SimpleComposeConfigForTesting()`: [`simple_compose_config`] with top-k 1 and
/// temperature 0.
pub fn simple_compose_config_for_testing() -> OnDeviceModelExecutionFeatureConfig {
    let mut config = simple_compose_config();
    config.sampling_params = Some(SamplingParamsConfig {
        top_k: Some(1),
        temperature: Some(0.0),
        ..Default::default()
    });
    config
}

/// `PageUrlRequest(input)`: a request whose page url is `input`.
pub fn page_url_request(input: &str) -> FakeProto {
    FakeProto::new(Kind::Compose).with_string(&[3, 2], input)
}

/// `UserInputRequest(input)`: a request whose user input is `input`.
pub fn user_input_request(input: &str) -> FakeProto {
    FakeProto::new(Kind::Compose).with_string(&[7, 1], input)
}

/// The state of one streamed execution, as `ResponseHolder` keeps it.
#[derive(Default)]
struct Seen {
    /// The execution info of the final result, if the result has one.
    execution_info: Option<ModelExecutionInfo>,
    partials: Vec<String>,
    /// Set by the final result: whether it completed without error.
    final_status: Option<bool>,
    /// The output of the complete response: the partials and the final text.
    value: Option<String>,
    error: Option<OnDeviceError>,
    input_token_count: usize,
    output_token_count: usize,
}

/// `ResponseHolder`: records what a streaming callback gets.
#[derive(Clone, Default)]
pub struct ResponseHolder(Rc<RefCell<Seen>>);

fn output_text(response: &ProtoAny) -> String {
    let bytes = response.value.clone().unwrap_or_default();
    String::from_utf8(bytes).unwrap_or_default()
}

impl ResponseHolder {
    /// `GetStreamingCallback()`.
    pub fn callback(&self) -> OptimizationGuideModelExecutionResultStreamingCallback {
        let seen = self.0.clone();
        Rc::new(
            move |result: OptimizationGuideModelStreamingExecutionResult| {
                let mut seen = seen.borrow_mut();
                let OptimizationGuideModelStreamingExecutionResult {
                    response,
                    execution_info,
                    ..
                } = result;
                if let Ok(partial) = &response {
                    if !partial.is_complete {
                        seen.partials.push(output_text(&partial.response));
                        return;
                    }
                }
                seen.execution_info = execution_info.map(|info| *info);
                match response {
                    Ok(response) => {
                        let mut full = seen.partials.concat();
                        full.push_str(&output_text(&response.response));
                        seen.value = Some(full);
                        seen.input_token_count = response.input_token_count;
                        seen.output_token_count = response.output_token_count;
                        seen.final_status = Some(true);
                    }
                    Err(error) => {
                        seen.error = Some(error);
                        seen.final_status = Some(false);
                    }
                }
            },
        )
    }

    /// `value()`: the full output, if the execution completed.
    pub fn value(&self) -> Option<String> {
        self.0.borrow().value.clone()
    }

    /// `partials()`: the partial outputs, in order.
    pub fn partials(&self) -> Vec<String> {
        self.0.borrow().partials.clone()
    }

    /// `error()`: the error of the execution, if any.
    pub fn error(&self) -> Option<OnDeviceError> {
        self.0.borrow().error
    }

    /// `input_token_count()`: the tokens of the execute input.
    pub fn input_token_count(&self) -> usize {
        self.0.borrow().input_token_count
    }

    /// `output_token_count()`: the tokens of the output.
    pub fn output_token_count(&self) -> usize {
        self.0.borrow().output_token_count
    }

    /// `model_execution_info()`: the execution info of the final result.
    pub fn execution_info(&self) -> Option<ModelExecutionInfo> {
        self.0.borrow().execution_info.clone()
    }

    /// `GetFinalStatus()`: whether the execution completed without error, or
    /// `None` if it has not finished.
    pub fn final_status(&self) -> Option<bool> {
        self.0.borrow().final_status
    }
}

/// The fixture: the task queue, the fake service and the broker, and the
/// feature config of the test.
pub struct Fixture {
    pub queue: TaskQueue,
    pub settings: Rc<Settings>,
    pub launcher: Rc<Launcher>,
    pub histograms: Histograms,
    /// The feature of the sessions. `kTest` unless a test changes it.
    pub feature: Cell<OnDeviceFeature>,
    /// The base model of the sessions. The broker takes it from the model
    /// metadata, which the fixture does not have, so a test sets it.
    pub base_model: Cell<OnDeviceBaseModel>,
    /// The logger of the sessions, if a test sets one.
    pub logger: RefCell<Option<Rc<OptimizationGuideLogger>>>,
    adapter: RefCell<Option<Rc<OnDeviceModelFeatureAdapter>>>,
}

impl Default for Fixture {
    fn default() -> Self {
        let settings = Rc::new(Settings::default());
        Self {
            queue: TaskQueue::default(),
            launcher: Launcher::new(settings.clone()),
            settings,
            histograms: Histograms::default(),
            feature: Cell::new(FEATURE),
            base_model: Cell::new(OnDeviceBaseModel::Unknown),
            logger: RefCell::new(None),
            adapter: RefCell::new(None),
        }
    }
}

impl Fixture {
    /// `Initialize(config)`: the feature config that the sessions use.
    pub fn initialize(&self, config: OnDeviceModelExecutionFeatureConfig) {
        let adapter = OnDeviceModelFeatureAdapter::new(config, &EchoParserFactory);
        *self.adapter.borrow_mut() = Some(Rc::new(adapter));
    }

    /// `Initialize()` with [`simple_compose_config_for_testing`].
    pub fn initialize_default(&self) {
        self.initialize(simple_compose_config_for_testing());
    }

    /// `CreateSession(params)`. The sampling params of `params` take precedence
    /// over those of the feature config.
    pub fn create_session(&self, params: SessionConfigParams) -> SessionImpl<FakeProto> {
        let adapter = self
            .adapter
            .borrow()
            .clone()
            .expect("Initialize() was called before CreateSession()");
        let sampling_params: SamplingParams = params
            .sampling_params
            .unwrap_or_else(|| adapter.get_default_sampling_params());
        let opts = OnDeviceOptions {
            model_client: Box::new(FakeClient {
                launcher: self.launcher.clone(),
            }),
            model_versions: Default::default(),
            base_model: self.base_model.get(),
            token_limits: *adapter.get_token_limits(),
            adapter: Some(adapter),
            session_params: SessionConfigParams {
                sampling_params: Some(sampling_params),
                capabilities: params.capabilities,
            },
            logger: self.logger.borrow().as_ref().map(Rc::downgrade),
            task_queue: self.queue.clone(),
            histograms: self.histograms.clone(),
            bitmap_to_mojom: bitmap_to_mojom_of_test(),
        };
        SessionImpl::new(self.feature.get(), opts)
    }

    /// `RunUntilIdle()`.
    pub fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }

    /// `ExecuteModel()` with `request`, into a fresh holder, and the output.
    pub fn get_response(&self, session: &SessionImpl<FakeProto>, prompt: &str) -> String {
        let holder = ResponseHolder::default();
        session.execute_model(&page_url_request(prompt), holder.callback());
        self.run_until_idle();
        holder.value().unwrap_or_default()
    }
}
