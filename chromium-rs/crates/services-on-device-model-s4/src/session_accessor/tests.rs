// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`super`]. The C++ has no unit test for this file, so the expected
//! values come from reading the C++. The ChromeML library is a fake that
//! records its calls, and the task runner is a `TaskQueue` that runs the tasks
//! in order when the test calls `run_until_idle`.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use chromium_base::task::TaskQueue;
use chromium_base::value::Value;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as odmm;
use services_device_s1::chrome_ml_api::{
    ChromeMLASRStream, ChromeMLASRStreamOptions, ChromeMLASRStreamOutputFn,
    ChromeMLAdaptationDescriptor, ChromeMLAppendOptions, ChromeMLCancel, ChromeMLGenerateOptions,
    ChromeMLGenerateOutput, ChromeMLGenerateOutputFn, ChromeMLGenerateStatus,
    ChromeMLGetProbabilitiesBlockingFn, ChromeMLGetTokenizerParamsV3Fn, ChromeMLModel,
    ChromeMLScoreFn, ChromeMLSession, ChromeMLSizeInTokensFn, ChromeMLTokenizerParamsV3,
    K_INVALID_PLATFORM_FILE,
};
use services_device_s1::chrome_ml_types::InputPiece as MlInputPiece;
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;
use services_webnn_s1::on_device_model_features::{
    get_on_device_model_max_top_k, ON_DEVICE_MODEL_ASR_DECODER_PREFILL,
    ON_DEVICE_MODEL_ASR_INTERIM_DECODER_PREFILL_BACKOFF, ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING,
    ON_DEVICE_MODEL_ASR_TOKEN_STABILITY,
};
use third_party_api::skia::Bitmap;

use super::*;
use crate::constraint_factory::{
    LlgApi, LlgConstraint, LlgTokenizer, LlgTokenizerInit, TokenizerParamsSource,
};

/// The ChromeML session functions, which record each call in `calls`.
#[derive(Default)]
struct FakeChromeMl {
    calls: RefCell<Vec<String>>,
    append_result: bool,
    asr_stream: ChromeMLASRStream,
}

impl FakeChromeMl {
    fn record(&self, call: String) {
        self.calls.borrow_mut().push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl ChromeMlSessions for FakeChromeMl {
    fn create_session(
        &self,
        model: ChromeMLModel,
        descriptor: Option<&ChromeMLAdaptationDescriptor<'_>>,
    ) -> ChromeMLSession {
        let thinking = descriptor.is_some_and(|d| d.enable_thinking);
        self.record(format!("create_session model={model} thinking={thinking}"));
        1
    }
    fn clone_session(&self, session: ChromeMLSession) -> ChromeMLSession {
        self.record(format!("clone_session {session}"));
        2
    }
    fn destroy_session(&self, session: ChromeMLSession) {
        self.record(format!("destroy_session {session}"));
    }
    fn session_append(
        &self,
        _session: ChromeMLSession,
        options: &ChromeMLAppendOptions<'_>,
        _cancel: ChromeMLCancel,
    ) -> bool {
        self.record(format!(
            "append {:?} {}",
            options.input_source,
            options.input.len()
        ));
        self.append_result
    }
    fn session_generate(
        &self,
        _session: ChromeMLSession,
        options: &ChromeMLGenerateOptions,
        _cancel: ChromeMLCancel,
    ) -> bool {
        self.record(format!(
            "generate thinking={} budget={} constraint={}",
            options.enable_thinking, options.thinking_token_budget, options.constraint
        ));
        true
    }
    fn session_score(&self, _session: ChromeMLSession, _text: &[u8], _fn_: &ChromeMLScoreFn) {}
    fn session_get_probabilities_blocking(
        &self,
        _session: ChromeMLSession,
        _input: &[u8],
        _fn_: &ChromeMLGetProbabilitiesBlockingFn,
    ) {
    }
    fn session_size_in_tokens_input_piece(
        &self,
        _session: ChromeMLSession,
        _model: ChromeMLModel,
        input: &[MlInputPiece],
        fn_: &ChromeMLSizeInTokensFn,
    ) {
        self.record(format!("size {}", input.len()));
        fn_(3);
    }
    fn create_cancel(&self) -> ChromeMLCancel {
        5
    }
    fn destroy_cancel(&self, cancel: ChromeMLCancel) {
        self.record(format!("destroy_cancel {cancel}"));
    }
    fn cancel_execute_model(&self, cancel: ChromeMLCancel) {
        self.record(format!("cancel {cancel}"));
    }
    fn asr_create_stream(
        &self,
        _session: ChromeMLSession,
        options: Option<&ChromeMLASRStreamOptions>,
    ) -> ChromeMLASRStream {
        let options = options.cloned().unwrap_or_default();
        self.record(format!(
            "asr_create rate={} prefill={} token_stability={} final_prefill={} language={:?} polisher={}",
            options.sample_rate_hz,
            options.decoder_prefill_backoff,
            options.enable_token_stability,
            options.final_decoder_prefill_backoff,
            options.language,
            options.polisher_model,
        ));
        self.asr_stream
    }
    fn asr_add_audio_chunk(&self, stream: ChromeMLASRStream, audio_buffer: &mut AudioBuffer) {
        self.record(format!("chunk {stream} {}", audio_buffer.num_frames));
    }
    fn asr_destroy_stream(&self, stream: ChromeMLASRStream) {
        self.record(format!("asr_destroy {stream}"));
    }
    fn asr_end_stream(&self, stream: ChromeMLASRStream) {
        self.record(format!("asr_end {stream}"));
    }
}

/// A boundary with no bitmaps and no files.
struct NoBoundary;

impl MojoBoundary for NoBoundary {
    fn duplicate_file(&self, _file: &File) -> Option<File> {
        None
    }

    fn bitmap_from_mojom(&self, _bitmap: &BitmapWithArbitraryBpp) -> Option<Bitmap> {
        None
    }
    fn file_is_valid(&self, _file: &File) -> bool {
        false
    }
    fn take_platform_file(&self, _file: File) -> PlatformFile {
        K_INVALID_PLATFORM_FILE
    }
}

/// An llguidance library that is never used: the tokenizer parameters are
/// missing in these tests.
struct UnusedLlg;

impl LlgApi for UnusedLlg {
    fn new_tokenizer_v2(&self, _init: &LlgTokenizerInit<'_>) -> Result<LlgTokenizer, String> {
        Err("unused".to_owned())
    }
    fn free_tokenizer(&self, _tokenizer: LlgTokenizer) {}
    fn tokenize_bytes(&self, _tokenizer: LlgTokenizer, _bytes: &[u8], _out: &mut [u32]) -> usize {
        0
    }
    fn new_constraint_json(&self, _tokenizer: LlgTokenizer, _json: &str) -> LlgConstraint {
        0
    }
    fn new_constraint_regex(&self, _tokenizer: LlgTokenizer, _regex: &str) -> LlgConstraint {
        0
    }
    fn constraint_error(&self, _constraint: LlgConstraint) -> Option<String> {
        None
    }
    fn free_constraint(&self, _constraint: LlgConstraint) {}
    fn compute_mask(&self, _constraint: LlgConstraint) -> i32 {
        0
    }
    fn commit_token(&self, _constraint: LlgConstraint, _token: u32) -> i32 {
        0
    }
}

/// Tokenizer parameters that are never given.
struct NoParams;

impl TokenizerParamsSource for NoParams {
    fn get_tokenizer_params(
        &self,
        _model: ChromeMLModel,
        _session: ChromeMLSession,
        _fn_: &ChromeMLGetTokenizerParamsV3Fn,
    ) -> bool {
        false
    }
}

/// The shared log of the test callbacks.
type Log = Rc<RefCell<Vec<String>>>;

fn new_log() -> Log {
    Rc::new(RefCell::new(Vec::new()))
}

struct Harness {
    chrome: &'static FakeChromeMl,
    queue: TaskQueue,
}

fn harness(append_result: bool, asr_stream: ChromeMLASRStream) -> Harness {
    let chrome: &'static FakeChromeMl = Box::leak(Box::new(FakeChromeMl {
        append_result,
        asr_stream,
        ..FakeChromeMl::default()
    }));
    Harness {
        chrome,
        queue: TaskQueue::default(),
    }
}

fn runner(queue: &TaskQueue) -> Rc<dyn SequencedTaskRunner> {
    Rc::new(queue.clone())
}

fn create_accessor(h: &Harness, features: FeatureList) -> SessionAccessor {
    SessionAccessor::create(
        h.chrome,
        runner(&h.queue),
        features,
        Rc::new(NoBoundary),
        SessionConfig {
            model: 3,
            postprocessor_model: 0,
            params: Some(odmm::SessionParams::default()),
            adaptation_params: None,
            adaptation_id: None,
        },
    )
}

fn factory() -> Rc<RefCell<ConstraintFactory>> {
    let params: &'static NoParams = Box::leak(Box::new(NoParams));
    let llg: Arc<dyn LlgApi> = Arc::new(UnusedLlg);
    Rc::new(RefCell::new(ConstraintFactory::create(params, llg)))
}

fn text_input(text: &str) -> odmm::Input {
    odmm::Input {
        pieces: vec![odmm::InputPiece::Text(text.to_owned())],
    }
}

fn bad_message_log(log: &Log) -> ReportBadMessageCallback {
    let log = Rc::clone(log);
    Box::new(move |message: &str| log.borrow_mut().push(format!("bad: {message}")))
}

#[test]
fn temperature_and_top_k_are_clamped() {
    assert_eq!(get_temperature(None), MIN_TEMPERATURE);
    assert_eq!(get_temperature(Some(-1.0)), MIN_TEMPERATURE);
    assert_eq!(get_temperature(Some(f32::NAN)), MIN_TEMPERATURE);
    assert_eq!(get_temperature(Some(0.7)), 0.7);

    let max = get_on_device_model_max_top_k() as u32;
    assert_eq!(get_top_k(None), MIN_TOP_K.min(max));
    assert_eq!(get_top_k(Some(0)), MIN_TOP_K.min(max));
    assert_eq!(get_top_k(Some(u32::MAX)), max);
    assert_eq!(get_top_k(Some(MIN_TOP_K)), MIN_TOP_K.min(max));
}

#[test]
fn append_with_a_bad_tool_declaration_reports_and_completes_with_zero() {
    let h = harness(true, 0);
    let accessor = create_accessor(&h, FeatureList::default());
    let log = new_log();
    let context_log = Rc::clone(&log);
    let context_saved: ChromeMLContextSavedFn = Rc::new(move |count: i32| {
        context_log.borrow_mut().push(format!("saved {count}"));
    });
    let mut schema = chromium_base::value::Dict::new();
    schema.insert("x".to_owned(), Value::Double(f64::NAN));
    let input = odmm::Input {
        pieces: vec![odmm::InputPiece::ToolDeclaration(odmm::ToolDeclaration {
            name: "tool".to_owned(),
            description: String::new(),
            input_schema: schema,
        })],
    };
    let _cancel = accessor.append(
        odmm::AppendOptions {
            input,
            max_tokens: 0,
            input_source: odmm::InputSource::kUserInput,
        },
        bad_message_log(&log),
        context_saved,
        Box::new(|| {}),
    );
    h.queue.run_until_idle();

    let log = log.borrow();
    assert_eq!(
        log[0],
        "bad: SessionAccessor::AppendInternal: failed to convert input"
    );
    assert_eq!(log[1], "saved 0");
    assert!(!h
        .chrome
        .calls()
        .iter()
        .any(|call| call.starts_with("append")));
}

#[test]
fn append_passes_the_pieces_and_the_source_to_the_session() {
    let h = harness(true, 0);
    let accessor = create_accessor(&h, FeatureList::default());
    let log = new_log();
    let failed = Rc::new(RefCell::new(false));
    let failed_flag = Rc::clone(&failed);
    let context_saved: ChromeMLContextSavedFn = Rc::new(|_| {});
    let _cancel = accessor.append(
        odmm::AppendOptions {
            input: text_input("hello"),
            max_tokens: 4,
            input_source: odmm::InputSource::kModelOutputFeedback,
        },
        bad_message_log(&log),
        context_saved,
        Box::new(move || *failed_flag.borrow_mut() = true),
    );
    h.queue.run_until_idle();

    assert!(h
        .chrome
        .calls()
        .contains(&"append ModelOutputFeedback 1".to_owned()));
    assert!(log.borrow().is_empty());
    assert!(!*failed.borrow());
}

#[test]
fn a_failed_append_runs_the_append_failed_callback() {
    let h = harness(false, 0);
    let accessor = create_accessor(&h, FeatureList::default());
    let log = new_log();
    let failed = Rc::new(RefCell::new(false));
    let failed_flag = Rc::clone(&failed);
    let _cancel = accessor.append(
        odmm::AppendOptions {
            input: text_input("x"),
            max_tokens: 1,
            input_source: odmm::InputSource::kUserInput,
        },
        bad_message_log(&log),
        Rc::new(|_| {}),
        Box::new(move || *failed_flag.borrow_mut() = true),
    );
    h.queue.run_until_idle();
    assert!(*failed.borrow());
}

#[test]
fn size_in_tokens_with_a_bad_input_reports_zero() {
    let h = harness(true, 0);
    let accessor = create_accessor(&h, FeatureList::default());
    let log = new_log();
    let sizes = Rc::new(RefCell::new(Vec::new()));
    let sizes_sink = Rc::clone(&sizes);
    // A tool response that has both a result and an error is not valid.
    let input = odmm::Input {
        pieces: vec![odmm::InputPiece::ToolResponse(odmm::ToolResponse {
            call_id: "c".to_owned(),
            name: "n".to_owned(),
            result: Some(Value::Int(1)),
            error_message: Some("boom".to_owned()),
        })],
    };
    accessor.size_in_tokens(
        input,
        bad_message_log(&log),
        Rc::new(move |size: i32| sizes_sink.borrow_mut().push(size)),
    );
    h.queue.run_until_idle();
    assert_eq!(*sizes.borrow(), vec![0]);
    assert_eq!(log.borrow().len(), 1);
}

#[test]
fn size_in_tokens_of_a_good_input_reaches_the_session() {
    let h = harness(true, 0);
    let accessor = create_accessor(&h, FeatureList::default());
    let log = new_log();
    let sizes = Rc::new(RefCell::new(Vec::new()));
    let sizes_sink = Rc::clone(&sizes);
    accessor.size_in_tokens(
        text_input("abc"),
        bad_message_log(&log),
        Rc::new(move |size: i32| sizes_sink.borrow_mut().push(size)),
    );
    h.queue.run_until_idle();
    assert_eq!(*sizes.borrow(), vec![3]);
    assert!(h.chrome.calls().contains(&"size 1".to_owned()));
}

#[test]
fn asr_options_follow_the_features_and_the_c_defaults() {
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_ASR_DECODER_PREFILL, false);
    features.set_enabled(&ON_DEVICE_MODEL_ASR_TOKEN_STABILITY, false);
    features.set_enabled(&ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING, false);
    let output: ChromeMLASRStreamOutputFn = Rc::new(|_| {});
    let options = asr_stream_options(
        &features,
        7,
        &odmm::AsrStreamOptions {
            sample_rate_hz: 16_000,
            language: Some("en\0x".to_owned()),
        },
        output,
    );
    // The designated initializers of the C++ give -1 here, not the default of
    // the struct.
    assert_eq!(options.decoder_prefill_backoff, -1);
    assert_eq!(options.final_decoder_prefill_backoff, -2);
    assert_eq!(options.interim_token_holdback, -1);
    assert_eq!(options.interim_release_silence_ms, -1);
    assert_eq!(options.interim_stability_steps, -1);
    assert!(!options.enable_token_stability);
    assert!(!options.enable_draft_verification);
    assert_eq!(options.language.as_deref(), Some("en"));
    assert_eq!(options.polisher_model, 7);
    assert_eq!(options.sample_rate_hz, 16_000);
}

#[test]
fn speculative_asr_without_a_decoder_prefill_uses_the_interim_backoff() {
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_ASR_DECODER_PREFILL, false);
    features.set_enabled(&ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING, true);
    let output: ChromeMLASRStreamOutputFn = Rc::new(|_| {});
    let options = asr_stream_options(&features, 0, &odmm::AsrStreamOptions::default(), output);
    assert_eq!(
        options.decoder_prefill_backoff,
        ON_DEVICE_MODEL_ASR_INTERIM_DECODER_PREFILL_BACKOFF.get(&features)
    );
    assert_eq!(options.language, None);
}

#[test]
fn speculative_asr_with_an_interim_backoff_parameter_uses_it() {
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_ASR_DECODER_PREFILL, true);
    features.set_enabled(&ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING, true);
    features.set_param(
        &ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING,
        ON_DEVICE_MODEL_ASR_INTERIM_DECODER_PREFILL_BACKOFF.name,
        "7",
    );
    let output: ChromeMLASRStreamOutputFn = Rc::new(|_| {});
    let options = asr_stream_options(&features, 0, &odmm::AsrStreamOptions::default(), output);
    assert_eq!(options.decoder_prefill_backoff, 7);
}

#[test]
fn speculative_asr_with_a_decoder_prefill_keeps_its_backoff_without_the_interim_parameter() {
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_ASR_DECODER_PREFILL, true);
    features.set_enabled(&ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING, true);
    features.set_param(
        &ON_DEVICE_MODEL_ASR_DECODER_PREFILL,
        ON_DEVICE_MODEL_ASR_DECODER_PREFILL_BACKOFF.name,
        "5",
    );
    let output: ChromeMLASRStreamOutputFn = Rc::new(|_| {});
    let options = asr_stream_options(&features, 0, &odmm::AsrStreamOptions::default(), output);
    assert_eq!(options.decoder_prefill_backoff, 5);
}

#[test]
fn a_failed_asr_stream_reports_initialization_failed_on_the_caller() {
    let h = harness(true, 0);
    let caller = TaskQueue::default();
    let accessor = create_accessor(&h, FeatureList::default());
    let result = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    let output: ChromeMLASRStreamOutputFn = Rc::new(|_| {});
    accessor.create_asr_stream(
        odmm::AsrStreamOptions {
            sample_rate_hz: 16_000,
            language: None,
        },
        output,
        Box::new(move |error| *sink.borrow_mut() = Some(error)),
        runner(&caller),
    );
    h.queue.run_until_idle();
    assert_eq!(*result.borrow(), None);
    caller.run_until_idle();
    assert_eq!(
        *result.borrow(),
        Some(Some(odmm::AsrError::kInitializationFailed))
    );
}

#[test]
fn audio_chunks_and_the_end_of_the_stream_reach_the_stream_in_order() {
    let h = harness(true, 9);
    let caller = TaskQueue::default();
    let accessor = create_accessor(&h, FeatureList::default());
    let output: ChromeMLASRStreamOutputFn = Rc::new(|_| {});
    let done = Rc::new(RefCell::new(false));
    accessor.create_asr_stream(
        odmm::AsrStreamOptions {
            sample_rate_hz: 16_000,
            language: None,
        },
        output,
        Box::new(|_| {}),
        runner(&caller),
    );
    accessor.asr_add_audio_chunk(odmm::AudioData {
        channel_count: 1,
        sample_rate: 16_000,
        frame_count: 160,
        data: vec![0.0; 160],
    });
    let done_sink = Rc::clone(&done);
    accessor.end_asr_stream(
        Box::new(move || *done_sink.borrow_mut() = true),
        runner(&caller),
    );
    h.queue.run_until_idle();
    caller.run_until_idle();

    let calls = h.chrome.calls();
    let chunk = calls.iter().position(|c| c == "chunk 9 160");
    let end = calls.iter().position(|c| c == "asr_end 9");
    assert!(chunk.is_some() && end.is_some() && chunk < end, "{calls:?}");
    assert!(*done.borrow());
}

#[test]
fn dropping_the_accessor_destroys_the_stream_then_the_session_after_queued_tasks() {
    let h = harness(true, 9);
    let accessor = create_accessor(&h, FeatureList::default());
    let caller = TaskQueue::default();
    let output: ChromeMLASRStreamOutputFn = Rc::new(|_| {});
    accessor.create_asr_stream(
        odmm::AsrStreamOptions::default(),
        output,
        Box::new(|_| {}),
        runner(&caller),
    );
    h.queue.run_until_idle();
    drop(accessor);
    assert!(!h
        .chrome
        .calls()
        .iter()
        .any(|c| c.starts_with("destroy_session")));
    h.queue.run_until_idle();

    let calls = h.chrome.calls();
    let asr = calls.iter().position(|c| c == "asr_destroy 9");
    let session = calls.iter().position(|c| c == "destroy_session 1");
    assert!(
        asr.is_some() && session.is_some() && asr < session,
        "{calls:?}"
    );
}

#[test]
fn clone_copies_the_session_and_destroys_its_own() {
    let h = harness(true, 0);
    let accessor = create_accessor(&h, FeatureList::default());
    let copy = accessor.clone_accessor();
    h.queue.run_until_idle();
    assert!(h.chrome.calls().contains(&"clone_session 1".to_owned()));
    drop(copy);
    h.queue.run_until_idle();
    assert!(h.chrome.calls().contains(&"destroy_session 2".to_owned()));
}

#[test]
fn a_generate_with_an_invalid_constraint_reports_the_status() {
    let h = harness(true, 0);
    let accessor = create_accessor(&h, FeatureList::default());
    let statuses = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&statuses);
    let output: ChromeMLGenerateOutputFn =
        Rc::new(move |output: Option<&ChromeMLGenerateOutput>| {
            sink.borrow_mut().push(output.map(|o| o.status));
        });
    let _cancel = accessor.generate(
        odmm::GenerateOptions {
            constraint: Some(odmm::ResponseConstraint::Regex("a+".to_owned())),
            ..odmm::GenerateOptions::default()
        },
        factory(),
        None,
        output,
    );
    h.queue.run_until_idle();
    assert_eq!(
        *statuses.borrow(),
        vec![Some(ChromeMLGenerateStatus::InvalidConstraint)]
    );
    assert!(!h.chrome.calls().iter().any(|c| c.starts_with("generate")));
}

#[test]
fn thinking_is_only_used_when_the_session_allows_it() {
    let h = harness(true, 0);
    let accessor = create_accessor(&h, FeatureList::default());
    let output: ChromeMLGenerateOutputFn = Rc::new(|_| {});
    let _cancel = accessor.generate(
        odmm::GenerateOptions {
            enable_thinking: true,
            thinking_token_budget: 50,
            ..odmm::GenerateOptions::default()
        },
        factory(),
        None,
        output,
    );
    h.queue.run_until_idle();
    // The session was made without the thinking capability.
    assert!(h
        .chrome
        .calls()
        .contains(&"generate thinking=false budget=0 constraint=0".to_owned()));
    assert!(h
        .chrome
        .calls()
        .contains(&"create_session model=3 thinking=false".to_owned()));
}

#[test]
fn a_session_with_thinking_passes_the_budget() {
    let h = harness(true, 0);
    let accessor = SessionAccessor::create(
        h.chrome,
        runner(&h.queue),
        FeatureList::default(),
        Rc::new(NoBoundary),
        SessionConfig {
            model: 3,
            postprocessor_model: 0,
            params: Some(odmm::SessionParams {
                capabilities: odmm::Capabilities {
                    thinking: true,
                    ..odmm::Capabilities::default()
                },
                ..odmm::SessionParams::default()
            }),
            adaptation_params: None,
            adaptation_id: None,
        },
    );
    let output: ChromeMLGenerateOutputFn = Rc::new(|_| {});
    let _cancel = accessor.generate(
        odmm::GenerateOptions {
            enable_thinking: true,
            thinking_token_budget: 50,
            ..odmm::GenerateOptions::default()
        },
        factory(),
        None,
        output,
    );
    h.queue.run_until_idle();
    assert!(h
        .chrome
        .calls()
        .contains(&"generate thinking=true budget=50 constraint=0".to_owned()));
}

#[test]
fn a_cancel_is_created_once_and_destroyed_after_use() {
    let h = harness(true, 0);
    let accessor = create_accessor(&h, FeatureList::default());
    let log = new_log();
    let cancel = accessor.append(
        odmm::AppendOptions {
            input: text_input("x"),
            max_tokens: 1,
            input_source: odmm::InputSource::kUserInput,
        },
        bad_message_log(&log),
        Rc::new(|_| {}),
        Box::new(|| {}),
    );
    cancel();
    h.queue.run_until_idle();
    assert!(h.chrome.calls().contains(&"cancel 5".to_owned()));
    // The cancel object lives as long as the cancel function, which holds the
    // canceler, as in the C++.
    drop(accessor);
    h.queue.run_until_idle();
    assert!(!h.chrome.calls().contains(&"destroy_cancel 5".to_owned()));
    drop(cancel);
    h.queue.run_until_idle();
    assert!(h.chrome.calls().contains(&"destroy_cancel 5".to_owned()));
}

#[test]
fn the_chrome_ml_handle_and_fn_types_are_the_ones_used() {
    // Compile-time check that the score and probability callbacks have the
    // types the session accessor passes.
    let score: ChromeMLScoreFn = Rc::new(|_: f32| {});
    let probabilities: ChromeMLGetProbabilitiesBlockingFn = Rc::new(|_: &[f32]| {});
    let _ = (score, probabilities, Mutex::new(0));
    let _ = ChromeMLASRStreamOptions::default();
    let _ = ChromeMLTokenizerParamsV3::default();
}
