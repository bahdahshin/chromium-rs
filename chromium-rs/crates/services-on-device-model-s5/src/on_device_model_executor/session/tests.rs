// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the order in which a session releases its objects, and of a client
//! that cancels the generation while a chunk is sent. The library is a fake
//! that records its calls: the C++ tests of `SessionImpl` use the real ChromeML.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_mojom::mojo::public::mojom::base::file::File;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as odmm;
use chromium_mojom::skia::public::mojom::bitmap::BitmapWithArbitraryBpp;
use services_device_s1::chrome_ml_api::{
    ChromeMLASRStream, ChromeMLASRStreamOptions, ChromeMLAdaptationDescriptor,
    ChromeMLAppendOptions, ChromeMLCancel, ChromeMLGenerateOptions, ChromeMLGenerateOutput,
    ChromeMLGenerateOutputFn, ChromeMLGenerateStatus, ChromeMLGetProbabilitiesBlockingFn,
    ChromeMLGetTokenizerParamsV3Fn, ChromeMLModel, ChromeMLScoreFn, ChromeMLSession,
    ChromeMLSizeInTokensFn, PlatformFile,
};
use services_device_s1::chrome_ml_types::InputPiece as MlInputPiece;
use services_on_device_model_s1::backend_session::BackendSession;
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;
use services_on_device_model_s4::constraint_factory::{
    ConstraintFactory, LlgApi, LlgConstraint, LlgTokenizer, LlgTokenizerInit, TokenizerParamsSource,
};
use services_on_device_model_s4::sequenced_task_runner::SequencedTaskRunner;
use services_on_device_model_s4::session_accessor::{
    ChromeMlSessions, MojoBoundary, SessionAccessor, SessionConfig,
};
use third_party_api::skia::Bitmap;

use super::{SessionContext, SessionImpl};

/// The session that `create_session` returns.
const MAIN_SESSION: ChromeMLSession = 1;

/// Added to a session to get the session that `clone_session` returns.
const CLONE_OFFSET: ChromeMLSession = 100;

/// The events that the tests compare, in the order they happen.
type Log = Rc<RefCell<Vec<String>>>;

/// A runner that runs each task at once, on the calling thread.
struct InlineRunner;

impl SequencedTaskRunner for InlineRunner {
    fn runs_tasks_in_current_sequence(&self) -> bool {
        true
    }

    fn post_task(&self, task: Box<dyn FnOnce()>) {
        task();
    }
}

/// A ChromeML session library that records the calls on the sessions and the
/// cancels. It keeps the output function of the last generation, so that a test
/// can send output at a time of its choice.
struct FakeLibrary {
    log: Log,
    next_cancel: Cell<ChromeMLCancel>,
    output_fn: RefCell<Option<ChromeMLGenerateOutputFn>>,
}

impl FakeLibrary {
    fn record(&self, event: String) {
        self.log.borrow_mut().push(event);
    }

    /// The output function of the last `session_generate` call.
    fn take_output_fn(&self) -> Option<ChromeMLGenerateOutputFn> {
        self.output_fn.borrow().clone()
    }
}

impl ChromeMlSessions for FakeLibrary {
    fn create_session(
        &self,
        _model: ChromeMLModel,
        _descriptor: Option<&ChromeMLAdaptationDescriptor<'_>>,
    ) -> ChromeMLSession {
        MAIN_SESSION
    }

    fn clone_session(&self, session: ChromeMLSession) -> ChromeMLSession {
        session + CLONE_OFFSET
    }

    fn destroy_session(&self, session: ChromeMLSession) {
        self.record(format!("destroy_session:{session}"));
    }

    fn session_append(
        &self,
        _session: ChromeMLSession,
        _options: &ChromeMLAppendOptions<'_>,
        _cancel: ChromeMLCancel,
    ) -> bool {
        self.record("append".to_owned());
        true
    }

    fn session_generate(
        &self,
        _session: ChromeMLSession,
        options: &ChromeMLGenerateOptions,
        _cancel: ChromeMLCancel,
    ) -> bool {
        self.record("generate".to_owned());
        *self.output_fn.borrow_mut() = options.output_fn.clone();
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
        _input: &[MlInputPiece],
        _fn_: &ChromeMLSizeInTokensFn,
    ) {
    }

    fn create_cancel(&self) -> ChromeMLCancel {
        let id = self.next_cancel.get() + 1;
        self.next_cancel.set(id);
        id
    }

    fn destroy_cancel(&self, _cancel: ChromeMLCancel) {}

    fn cancel_execute_model(&self, cancel: ChromeMLCancel) {
        self.record(format!("cancel:{cancel}"));
    }

    fn asr_create_stream(
        &self,
        _session: ChromeMLSession,
        _options: Option<&ChromeMLASRStreamOptions>,
    ) -> ChromeMLASRStream {
        0
    }

    fn asr_add_audio_chunk(&self, _stream: ChromeMLASRStream, _audio_buffer: &mut AudioBuffer) {}

    fn asr_destroy_stream(&self, _stream: ChromeMLASRStream) {}

    fn asr_end_stream(&self, _stream: ChromeMLASRStream) {}
}

/// The mojom file conversions. The tests use no file, so none is valid to copy.
struct FakeBoundary;

impl MojoBoundary for FakeBoundary {
    fn bitmap_from_mojom(&self, _bitmap: &BitmapWithArbitraryBpp) -> Option<Bitmap> {
        None
    }

    fn file_is_valid(&self, _file: &File) -> bool {
        true
    }

    fn take_platform_file(&self, _file: File) -> PlatformFile {
        -1
    }

    fn duplicate_file(&self, _file: &File) -> Option<File> {
        None
    }
}

/// The tokenizer parameters. No test asks for a constraint, so none is given.
struct NoTokenizers;

impl TokenizerParamsSource for NoTokenizers {
    fn get_tokenizer_params(
        &self,
        _model: ChromeMLModel,
        _session: ChromeMLSession,
        _fn_: &ChromeMLGetTokenizerParamsV3Fn,
    ) -> bool {
        false
    }
}

/// The constraint library. No test asks for a constraint, so none is made.
struct NoLlg;

impl LlgApi for NoLlg {
    fn new_tokenizer_v2(&self, _init: &LlgTokenizerInit<'_>) -> Result<LlgTokenizer, String> {
        Err("no tokenizer in the tests".to_owned())
    }

    fn free_tokenizer(&self, _tokenizer: LlgTokenizer) {}

    fn tokenize_bytes(&self, _tokenizer: LlgTokenizer, _bytes: &[u8], _out: &mut [u32]) -> usize {
        0
    }

    fn new_constraint_json(&self, _tokenizer: LlgTokenizer, _json_schema: &str) -> LlgConstraint {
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

/// A client of `Generate`. It records the calls, and runs `on_event` for each
/// chunk and for the completion, so that a test can call back into the session.
struct FakeResponder {
    log: Log,
    on_event: Box<dyn Fn()>,
}

impl FakeResponder {
    fn boxed(log: &Log, on_event: Box<dyn Fn()>) -> Box<dyn odmm::StreamingResponder> {
        Box::new(FakeResponder {
            log: Rc::clone(log),
            on_event,
        })
    }
}

impl odmm::StreamingResponder for FakeResponder {
    fn on_response(&self, _chunk: odmm::ResponseChunk) {
        self.log.borrow_mut().push("on_response".to_owned());
        (self.on_event)();
    }

    fn on_complete(&self, _summary: odmm::ResponseSummary) {
        self.log.borrow_mut().push("response_complete".to_owned());
        (self.on_event)();
    }

    fn on_tool_calls(&self, _tool_calls: Vec<odmm::ToolCall>) {}
}

impl Drop for FakeResponder {
    fn drop(&mut self) {
        self.log.borrow_mut().push("response_dropped".to_owned());
    }
}

/// The context client of `Append`, which records nothing.
struct FakeClient;

impl odmm::ContextClient for FakeClient {
    fn on_complete(&self, _tokens_processed: u32, _execution_duration: Option<TimeDelta>) {}
}

/// A completion callback that records `name`.
fn recorder(log: &Log, name: &'static str) -> Box<dyn FnOnce()> {
    let log = Rc::clone(log);
    Box::new(move || log.borrow_mut().push(name.to_owned()))
}

/// A fake library that lives for the test, as the C++ library does.
fn new_library(log: &Log) -> &'static FakeLibrary {
    Box::leak(Box::new(FakeLibrary {
        log: Rc::clone(log),
        next_cancel: Cell::new(0),
        output_fn: RefCell::new(None),
    }))
}

/// A session of model 1 with the fakes, and a context of 100 tokens.
fn session_with(library: &'static FakeLibrary) -> SessionImpl {
    let runner: Rc<dyn SequencedTaskRunner> = Rc::new(InlineRunner);
    let config = SessionConfig {
        model: 1,
        postprocessor_model: 0,
        params: None,
        adaptation_params: None,
        adaptation_id: None,
    };
    let session = SessionAccessor::create(
        library,
        Rc::clone(&runner),
        FeatureList::default(),
        Rc::new(FakeBoundary),
        config,
    );
    let tokenizers: &'static NoTokenizers = Box::leak(Box::new(NoTokenizers));
    let constraint_factory = Rc::new(RefCell::new(ConstraintFactory::create(
        tokenizers,
        Arc::new(NoLlg),
    )));
    let ctx = Rc::new(SessionContext {
        owner: runner,
        histograms: Histograms::default(),
    });
    SessionImpl::new(session, 100, None, constraint_factory, ctx)
}

/// The position of `name` in `events`. Fails the test when it is not there.
fn position_of(events: &[String], name: &str) -> usize {
    events
        .iter()
        .position(|event| event == name)
        .unwrap_or_else(|| panic!("{name} is logged: {events:?}"))
}

#[test]
fn responder_and_context_are_cancelled_before_the_session_is_destroyed() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let library = new_library(&log);
    let mut session = session_with(library);

    session.append(
        odmm::AppendOptions::default(),
        Box::new(FakeClient),
        Box::new(|_message: &str| {}),
        recorder(&log, "append_complete"),
    );
    session.generate(
        odmm::GenerateOptions::default(),
        FakeResponder::boxed(&log, Box::new(|| {})),
        recorder(&log, "generate_complete"),
    );
    drop(session);

    let events = log.borrow().clone();
    let destroy = position_of(&events, &format!("destroy_session:{MAIN_SESSION}"));
    // The generation and the append are cancelled, and their completions run,
    // before the session is destroyed.
    assert!(events[..destroy]
        .iter()
        .any(|event| event.starts_with("cancel:")));
    assert!(position_of(&events, "generate_complete") < destroy);
    assert!(position_of(&events, "append_complete") < destroy);
    assert!(position_of(&events, "response_dropped") < destroy);
}

#[test]
fn a_context_is_completed_before_the_responder_when_the_session_is_destroyed() {
    // The C++ members of `SessionImpl` are destroyed in the order: batch
    // scorers, contexts, ASR responder, responder, session.
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let library = new_library(&log);
    let mut session = session_with(library);

    session.append(
        odmm::AppendOptions::default(),
        Box::new(FakeClient),
        Box::new(|_message: &str| {}),
        recorder(&log, "append_complete"),
    );
    session.generate(
        odmm::GenerateOptions::default(),
        FakeResponder::boxed(&log, Box::new(|| {})),
        recorder(&log, "generate_complete"),
    );
    drop(session);

    let events = log.borrow().clone();
    assert!(
        position_of(&events, "append_complete") < position_of(&events, "generate_complete"),
        "contexts are released before the responder: {events:?}"
    );
}

#[test]
fn generate_is_rejected_while_tool_responses_are_pending_and_completes_first() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let library = new_library(&log);
    let mut session = session_with(library);
    session
        .fields
        .borrow_mut()
        .pending_tool_calls
        .insert("call-1".to_owned(), "lookup".to_owned());

    session.generate(
        odmm::GenerateOptions::default(),
        FakeResponder::boxed(&log, Box::new(|| {})),
        recorder(&log, "generate_complete"),
    );

    // The completion runs before the response is dropped, and the library is
    // never asked to generate.
    assert_eq!(
        *log.borrow(),
        vec![
            "generate_complete".to_owned(),
            "response_dropped".to_owned()
        ]
    );
}

#[test]
fn a_client_that_cancels_inside_a_chunk_stops_the_chunk_without_panicking() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let library = new_library(&log);
    let session = Rc::new(RefCell::new(session_with(library)));
    let weak: Weak<RefCell<SessionImpl>> = Rc::downgrade(&session);
    session.borrow_mut().generate(
        odmm::GenerateOptions::default(),
        FakeResponder::boxed(
            &log,
            Box::new(move || {
                if let Some(session) = weak.upgrade() {
                    session.borrow_mut().responder_disconnected();
                }
            }),
        ),
        recorder(&log, "generate_complete"),
    );

    let output_fn = library
        .take_output_fn()
        .expect("the generation has an output function");
    output_fn(Some(&ChromeMLGenerateOutput {
        status: ChromeMLGenerateStatus::InProgress,
        text: Some("hi".to_owned()),
        thought: None,
        tool_calls: Vec::new(),
        tokens_decoded: 0,
    }));

    // The cancel runs, then the clone of the session is dropped, then the
    // completion runs, as in the C++ `Responder::Cancel`. The response is not
    // dropped until the responder is, so it is not in the log yet.
    assert_eq!(
        *log.borrow(),
        vec![
            "generate".to_owned(),
            "on_response".to_owned(),
            "cancel:1".to_owned(),
            format!("destroy_session:{}", MAIN_SESSION + CLONE_OFFSET),
            "generate_complete".to_owned(),
        ]
    );
}

#[test]
fn a_client_that_cancels_inside_the_completion_runs_the_completion_once() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let library = new_library(&log);
    let session = Rc::new(RefCell::new(session_with(library)));
    let weak: Weak<RefCell<SessionImpl>> = Rc::downgrade(&session);
    session.borrow_mut().generate(
        odmm::GenerateOptions::default(),
        FakeResponder::boxed(
            &log,
            Box::new(move || {
                if let Some(session) = weak.upgrade() {
                    session.borrow_mut().responder_disconnected();
                }
            }),
        ),
        recorder(&log, "generate_complete"),
    );

    let output_fn = library
        .take_output_fn()
        .expect("the generation has an output function");
    output_fn(Some(&ChromeMLGenerateOutput {
        status: ChromeMLGenerateStatus::Complete,
        text: None,
        thought: None,
        tool_calls: Vec::new(),
        tokens_decoded: 3,
    }));

    let events = log.borrow().clone();
    assert!(events.contains(&"response_complete".to_owned()));
    let completions = events
        .iter()
        .filter(|event| *event == "generate_complete")
        .count();
    assert_eq!(completions, 1, "events: {events:?}");
}
