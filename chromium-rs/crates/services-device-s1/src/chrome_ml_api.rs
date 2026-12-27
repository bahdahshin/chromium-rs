// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/chrome_ml_api.h` and `.cc`.
//!
//! The header is the C interface of the on-device model library. It is
//! declarations only: the library is loaded and implemented elsewhere, so the
//! function table is a struct of `fn` pointers, and the library is not called
//! here.
//!
//! The C interface uses raw pointers and C strings. In this port:
//!
//! - A C string is an owned `String`, or `Option<String>` where the C pointer
//!   may be null.
//! - An array whose size the header does not give is an owned `Vec`.
//! - A pointer to a struct that the library reads is a reference, or an
//!   `Option` of one where the C pointer may be null.
//! - `std::function` is an `Rc<dyn Fn...>`, which can be copied.
//! - A handle (`uintptr_t`, a `TfLiteDelegate*`, a Dawn or WebGPU object) is an
//!   opaque `usize` or `u32`. The headers of Dawn, WebGPU and TensorFlow Lite
//!   are not in the tree, so their types are not defined here.
//!
//! The `extern "C"` linkage and the `typedef`s of C structs are not ported.

use std::rc::Rc;

use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;

use crate::chrome_ml_types::{InputPiece, ModelBackendType, ModelPerformanceHint};

/// `ChromeMLFatalErrorFn`.
pub type ChromeMLFatalErrorFn = fn(msg: &str);
/// `ChromeMLScheduleFn`: runs `task` in the context `context`.
pub type ChromeMLScheduleFn = fn(context: usize, task: Rc<dyn Fn()>);

/// `PlatformFile`: a file descriptor on Linux and ChromeOS.
pub type PlatformFile = i32;
/// `kInvalidPlatformFile`.
pub const K_INVALID_PLATFORM_FILE: PlatformFile = -1;

/// `ChromeMLModel`: an opaque handle to a model.
pub type ChromeMLModel = usize;
/// `ChromeMLSession`: an opaque handle to a session.
pub type ChromeMLSession = usize;
/// `ChromeMLCancel`: an opaque handle to a cancellation.
pub type ChromeMLCancel = usize;
/// `ChromeMLASRStream`: an opaque handle to a speech recognition stream.
pub type ChromeMLASRStream = usize;
/// `ChromeMLConstraint`: an opaque handle to a decoding constraint.
pub type ChromeMLConstraint = usize;
/// `DawnProcTable` (Dawn is not in the tree): an opaque handle.
pub type DawnProcTable = usize;
/// `WGPUAdapter` (WebGPU is not in the tree): an opaque handle.
pub type WGPUAdapter = usize;
/// `WGPUAdapterType` (WebGPU is not in the tree): the value of the enum.
pub type WGPUAdapterType = u32;
/// `WGPUBackendType` (WebGPU is not in the tree): the value of the enum.
pub type WGPUBackendType = u32;
/// `TfLiteDelegate` (TensorFlow Lite is not in the tree): an opaque handle.
pub type TfLiteDelegate = usize;

/// `ChromeMLByteSpan`: a span of bytes. The size is the length of `data`.
#[derive(Debug)]
pub struct ChromeMLByteSpan<'a> {
    pub data: &'a mut [u8],
}

/// `ChromeMLModelData`: the files and paths of a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChromeMLModelData {
    pub weights_file: PlatformFile,
    pub file_id: Option<u32>,
    pub cache_file: PlatformFile,
    pub encoder_cache_file: PlatformFile,
    pub adapter_cache_file: PlatformFile,
    pub program_cache_file: PlatformFile,
    pub mtp_drafter_cache_file: PlatformFile,
    pub mtp_drafter_program_cache_file: PlatformFile,
    pub model_path: Option<String>,
    pub sentencepiece_model_path: Option<String>,
}

impl Default for ChromeMLModelData {
    /// Every file is `kInvalidPlatformFile` and every path is null.
    fn default() -> Self {
        Self {
            weights_file: K_INVALID_PLATFORM_FILE,
            file_id: None,
            cache_file: K_INVALID_PLATFORM_FILE,
            encoder_cache_file: K_INVALID_PLATFORM_FILE,
            adapter_cache_file: K_INVALID_PLATFORM_FILE,
            program_cache_file: K_INVALID_PLATFORM_FILE,
            mtp_drafter_cache_file: K_INVALID_PLATFORM_FILE,
            mtp_drafter_program_cache_file: K_INVALID_PLATFORM_FILE,
            model_path: None,
            sentencepiece_model_path: None,
        }
    }
}

/// `ChromeMLModelDescriptor`.
#[derive(Clone, Copy, Debug)]
pub struct ChromeMLModelDescriptor<'a> {
    pub backend_type: ModelBackendType,
    pub model_data: &'a ChromeMLModelData,
    pub max_tokens: u32,
    pub temperature: f32,
    pub top_k: i32,
    pub adaptation_ranks: &'a [u32],
    pub prefer_texture_weights: bool,
    pub enable_host_mapped_pointer: bool,
    pub use_low_power: bool,
    pub allow_fp16: bool,
    pub enable_speculative_decoding: bool,
    pub use_gpu_ir_model: bool,
    pub performance_hint: ModelPerformanceHint,
    pub vram_mb: u64,
    pub audio_cpu_num_threads: u32,
}

/// `ChromeMLAdaptationDescriptor`.
#[derive(Clone, Copy, Debug)]
pub struct ChromeMLAdaptationDescriptor<'a> {
    pub model_data: &'a ChromeMLModelData,
    pub max_tokens: u32,
    pub top_k: u32,
    pub temperature: f32,
    pub enable_image_input: bool,
    pub enable_audio_input: bool,
    pub allow_speculative_decoding: bool,
    pub enable_thinking: bool,
}

/// `ChromeMLGenerateStatus`. `ChromeMLExecutionStatus` is the same type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeMLGenerateStatus {
    InProgress,
    Complete,
    InvalidConstraint,
    ContextWindowExceeded,
}

/// `ChromeMLExecutionStatus`.
pub type ChromeMLExecutionStatus = ChromeMLGenerateStatus;

/// `ChromeMLToolCall`: a tool call that the model made. The strings are
/// copied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeMLToolCall {
    pub call_id: String,
    pub name: String,
    pub arguments_json: String,
}

/// `ChromeMLGenerateOutput`: one output of a generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChromeMLGenerateOutput {
    pub status: ChromeMLGenerateStatus,
    pub text: Option<String>,
    pub thought: Option<String>,
    pub tool_calls: Vec<ChromeMLToolCall>,
    pub tokens_decoded: i32,
}

/// `ChromeMLExecutionOutput`. The same type as `ChromeMLGenerateOutput`.
pub type ChromeMLExecutionOutput = ChromeMLGenerateOutput;

/// `ChromeMLSafetyResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeMLSafetyResult {
    Ok,
    NoClassifier,
    InsufficientStorage,
    ModelExecutionFailure,
}

/// `ChromeMLCancelFn`.
pub type ChromeMLCancelFn = Rc<dyn Fn()>;
/// `ChromeMLGenerateOutputFn`. The output is null in the C++ when there is
/// none.
pub type ChromeMLGenerateOutputFn = Rc<dyn Fn(Option<&ChromeMLGenerateOutput>)>;
/// `ChromeMLExecutionOutputFn`.
pub type ChromeMLExecutionOutputFn = ChromeMLGenerateOutputFn;
/// `ChromeMLContextSavedFn`.
pub type ChromeMLContextSavedFn = Rc<dyn Fn(i32)>;
/// `ChromeMLSizeInTokensFn`.
pub type ChromeMLSizeInTokensFn = Rc<dyn Fn(i32)>;
/// `ChromeMLScoreFn`.
pub type ChromeMLScoreFn = Rc<dyn Fn(f32)>;
/// `ChromeMLGetProbabilitiesBlockingFn`.
pub type ChromeMLGetProbabilitiesBlockingFn = Rc<dyn Fn(&[f32])>;

/// `InputSource`: where an input comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputSource {
    /// Unknown input source.
    Unknown,
    /// Input directly from the user.
    UserInput,
    /// Input that is the model's own previous output.
    ModelOutputFeedback,
}

/// `ChromeMLAppendOptions`.
#[derive(Clone)]
pub struct ChromeMLAppendOptions<'a> {
    pub input: &'a [InputPiece],
    pub max_tokens: u32,
    pub context_saved_fn: Option<ChromeMLContextSavedFn>,
    pub input_source: InputSource,
}

/// `ChromeMLGenerateOptions`. `enable_thinking` is false and
/// `thinking_token_budget` is 0 by default, as in the C++.
#[derive(Clone, Default)]
pub struct ChromeMLGenerateOptions {
    pub max_output_tokens: u32,
    pub constraint: ChromeMLConstraint,
    pub output_fn: Option<ChromeMLGenerateOutputFn>,
    pub enable_thinking: bool,
    pub thinking_token_budget: u32,
}

/// `ChromeMLExecuteOptions`. `enable_thinking` is false and
/// `thinking_token_budget` is 0 by default, as in the C++.
#[derive(Default)]
pub struct ChromeMLExecuteOptions<'a> {
    pub context_mode: i32,
    pub max_tokens: u32,
    pub max_output_tokens: u32,
    pub context_saved_fn: Option<ChromeMLContextSavedFn>,
    pub execution_output_fn: Option<ChromeMLExecutionOutputFn>,
    /// `adaptation_id`: an out parameter, which the library writes.
    pub adaptation_id: Option<&'a mut u32>,
    pub input: &'a [InputPiece],
    pub constraint: ChromeMLConstraint,
    pub enable_thinking: bool,
    pub thinking_token_budget: u32,
}

/// `ChromeMLPerformanceInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChromeMLPerformanceInfo {
    pub input_speed: f32,
    pub output_speed: f32,
    pub is_integrated_gpu: bool,
    pub device_heap_size: u64,
    pub max_buffer_size: u64,
}

/// `GpuConfig`. The strings are copied, and may be null in the C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuConfig {
    pub vendor_id: u32,
    pub device_id: u32,
    pub architecture: Option<String>,
    pub driver_description: Option<String>,
    pub adapter_type: WGPUAdapterType,
    pub backend_type: WGPUBackendType,
}

/// `ChromeMLCapabilities`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChromeMLCapabilities {
    pub image_input: bool,
    pub audio_input: bool,
}

/// `ChromeMLMetricsFns`: the histogram functions that the library calls.
#[derive(Clone, Copy, Debug)]
pub struct ChromeMLMetricsFns {
    pub record_exact_linear_histogram: fn(name: &str, sample: i32, exclusive_max: i32),
    pub record_custom_counts_histogram:
        fn(name: &str, sample: i32, min: i32, exclusive_max: i32, buckets: usize),
    pub record_medium_times_histogram: fn(name: &str, milliseconds: i64),
}

/// `ChromeMLConstraintMask`. The `sample_mask` is copied. Its size is not in
/// the header.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeMLConstraintMask {
    pub sample_mask: Vec<u32>,
    pub is_stop: bool,
}

/// `ChromeMLConstraintFns`: the functions of a decoding constraint.
#[derive(Clone, Copy, Debug)]
pub struct ChromeMLConstraintFns {
    pub delete: fn(constraint: ChromeMLConstraint),
    pub compute_mask: fn(constraint: ChromeMLConstraint, mask: &mut ChromeMLConstraintMask) -> bool,
    pub commit_token: fn(constraint: ChromeMLConstraint, token: u32) -> bool,
    pub is_stopped: fn(constraint: ChromeMLConstraint) -> bool,
    pub get_error: fn(constraint: ChromeMLConstraint) -> Option<String>,
    pub clone: fn(constraint: ChromeMLConstraint) -> ChromeMLConstraint,
}

/// `ChromeMLTokenizeFn`: writes the tokens of `bytes` to `output_tokens`, and
/// returns how many there are. `user_data` is the opaque pointer that was
/// given with the function.
pub type ChromeMLTokenizeFn =
    fn(user_data: usize, bytes: &[u8], output_tokens: &mut [u32]) -> usize;

/// `ChromeMLTokenizerParams`.
#[derive(Clone, Debug, Default)]
pub struct ChromeMLTokenizerParams {
    pub vocab_size: u32,
    pub eos_token_id: u32,
    pub token_lens: Vec<u32>,
    pub token_bytes: Vec<u8>,
    pub tokenizer_json_file_content: Option<String>,
    pub tokenize_fn: Option<ChromeMLTokenizeFn>,
    pub tokenize_user_data: usize,
}

/// `ChromeMLTokenizerParamsV3`.
#[derive(Clone, Debug, Default)]
pub struct ChromeMLTokenizerParamsV3 {
    pub vocab_size: u32,
    pub eos_token_ids: Vec<u32>,
    pub token_lens: Vec<u32>,
    pub token_bytes: Vec<u8>,
    pub tokenizer_json_file_content: Option<String>,
    pub tokenize_fn: Option<ChromeMLTokenizeFn>,
    pub tokenize_user_data: usize,
}

/// `ChromeMLGetTokenizerParamsFn`.
pub type ChromeMLGetTokenizerParamsFn = Rc<dyn Fn(&ChromeMLTokenizerParams)>;
/// `ChromeMLGetTokenizerParamsV3Fn`.
pub type ChromeMLGetTokenizerParamsV3Fn = Rc<dyn Fn(&ChromeMLTokenizerParamsV3)>;

/// `GpuDelegatePrecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuDelegatePrecision {
    Fp16,
    Fp32,
}

/// `ChromeMLASRStreamOutputTranscript`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeMLASRStreamOutputTranscript {
    pub transcript: String,
    pub is_final: bool,
    pub from_timestamp_micros: i64,
    pub to_timestamp_micros: i64,
}

/// `ChromeMLASRStreamOutput`.
pub type ChromeMLASRStreamOutput = Vec<ChromeMLASRStreamOutputTranscript>;

/// `ChromeMLASRStreamOutputFn`.
pub type ChromeMLASRStreamOutputFn = Rc<dyn Fn(&ChromeMLASRStreamOutput)>;

/// `ChromeMLASRStreamOptions`.
#[derive(Clone)]
pub struct ChromeMLASRStreamOptions {
    pub sample_rate_hz: u32,
    pub output_fn: Option<ChromeMLASRStreamOutputFn>,
    pub decoder_prefill_backoff: i32,
    pub language: Option<String>,
    pub polisher_model: ChromeMLModel,
    pub enable_token_stability: bool,
    pub interim_token_holdback: i32,
    pub interim_release_silence_ms: i32,
    pub interim_stability_steps: i32,
    pub enable_draft_verification: bool,
    pub final_decoder_prefill_backoff: i32,
}

impl Default for ChromeMLASRStreamOptions {
    /// The member initialisers of the C++ struct. The fields without one are
    /// zero, `None` or false.
    fn default() -> Self {
        Self {
            sample_rate_hz: 0,
            output_fn: None,
            decoder_prefill_backoff: 0,
            language: None,
            polisher_model: 0,
            enable_token_stability: false,
            interim_token_holdback: -1,
            interim_release_silence_ms: -1,
            interim_stability_steps: -1,
            enable_draft_verification: false,
            final_decoder_prefill_backoff: -2,
        }
    }
}

/// `ChromeMLASRAPI`: the speech recognition functions.
#[derive(Clone, Copy, Debug)]
pub struct ChromeMLASRAPI {
    pub create_stream: fn(
        session: ChromeMLSession,
        options: Option<&ChromeMLASRStreamOptions>,
    ) -> ChromeMLASRStream,
    pub add_audio_chunk: fn(stream: ChromeMLASRStream, audio_buffer: &mut AudioBuffer),
    pub destroy_stream: fn(stream: ChromeMLASRStream),
    pub end_stream: Option<fn(stream: ChromeMLASRStream)>,
}

/// `ChromeMLAPI`: the functions of the on-device model library.
///
/// A function is an `Option` where `chrome_ml.h` checks that the library has it.
#[derive(Clone, Copy, Debug)]
pub struct ChromeMLAPI {
    pub init_dawn_procs: fn(procs: &DawnProcTable),
    pub try_init_dawn_procs: fn(procs: &DawnProcTable) -> bool,
    pub set_metrics_fns: Option<fn(fns: Option<&ChromeMLMetricsFns>)>,
    pub set_fatal_error_fn: Option<fn(error_fn: ChromeMLFatalErrorFn)>,
    pub destroy_model: fn(model: ChromeMLModel),
    pub get_estimated_performance: fn(performance_info: &mut ChromeMLPerformanceInfo) -> bool,
    pub query_gpu_adapter:
        fn(adapter_callback_fn: fn(adapter: WGPUAdapter, userdata: usize), userdata: usize) -> bool,
    pub get_capabilities:
        Option<fn(file: PlatformFile, capabilities: &mut ChromeMLCapabilities) -> bool>,
    pub set_fatal_error_non_gpu_fn: Option<fn(error_fn: ChromeMLFatalErrorFn)>,
    pub session_create_model: fn(
        descriptor: Option<&ChromeMLModelDescriptor<'_>>,
        context: usize,
        schedule: ChromeMLScheduleFn,
    ) -> ChromeMLModel,
    pub session_append: fn(
        session: ChromeMLSession,
        options: &ChromeMLAppendOptions<'_>,
        cancel: ChromeMLCancel,
    ) -> bool,
    pub session_generate: fn(
        session: ChromeMLSession,
        options: &ChromeMLGenerateOptions,
        cancel: ChromeMLCancel,
    ) -> bool,
    pub session_execute_model: fn(
        session: ChromeMLSession,
        model: ChromeMLModel,
        options: &mut ChromeMLExecuteOptions<'_>,
        cancel: ChromeMLCancel,
    ) -> bool,
    pub session_size_in_tokens:
        fn(session: ChromeMLSession, text: &[u8], fn_: &ChromeMLSizeInTokensFn),
    pub session_size_in_tokens_input_piece: fn(
        session: ChromeMLSession,
        model: ChromeMLModel,
        input: &[InputPiece],
        fn_: &ChromeMLSizeInTokensFn,
    ),
    pub session_score: fn(session: ChromeMLSession, text: &[u8], fn_: &ChromeMLScoreFn),
    pub session_get_probabilities_blocking:
        fn(session: ChromeMLSession, input: &[u8], fn_: &ChromeMLGetProbabilitiesBlockingFn),
    pub create_session: fn(
        model: ChromeMLModel,
        descriptor: Option<&ChromeMLAdaptationDescriptor<'_>>,
    ) -> ChromeMLSession,
    pub clone_session: fn(session: ChromeMLSession) -> ChromeMLSession,
    pub destroy_session: fn(session: ChromeMLSession),
    pub create_cancel: fn() -> ChromeMLCancel,
    pub destroy_cancel: fn(cancel: ChromeMLCancel),
    pub cancel_execute_model: fn(cancel: ChromeMLCancel),
    pub set_constraint_fns: Option<fn(fns: Option<&ChromeMLConstraintFns>)>,
    pub get_tokenizer_params: fn(
        model: ChromeMLModel,
        session: ChromeMLSession,
        fn_: &ChromeMLGetTokenizerParamsFn,
        use_optimization: bool,
    ) -> bool,
    pub get_tokenizer_params_v2: fn(
        model: ChromeMLModel,
        session: ChromeMLSession,
        fn_: &ChromeMLGetTokenizerParamsFn,
    ) -> bool,
    pub get_tokenizer_params_v3: fn(
        model: ChromeMLModel,
        session: ChromeMLSession,
        fn_: &ChromeMLGetTokenizerParamsV3Fn,
    ) -> bool,
    pub create_gpu_delegate: Option<fn() -> Option<TfLiteDelegate>>,
    pub create_gpu_delegate_with_precision:
        Option<fn(precision: GpuDelegatePrecision) -> Option<TfLiteDelegate>>,
    pub destroy_gpu_delegate: Option<fn(delegate: TfLiteDelegate)>,
    pub asr_api: ChromeMLASRAPI,
}

/// `ChromeMLBackendMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeMLBackendMode {
    Legacy = 0,
    LiteRtLmSession = 1,
    LiteRtLmConversation = 2,
}

/// `ChromeMLAPIGetter`: returns the library functions, or null.
pub type ChromeMLAPIGetter = fn(enable_litert_lm: bool) -> Option<&'static ChromeMLAPI>;

/// `ChromeMLAPIGetterV2`: returns the library functions for a mode, or null.
pub type ChromeMLAPIGetterV2 = fn(mode: ChromeMLBackendMode) -> Option<&'static ChromeMLAPI>;
