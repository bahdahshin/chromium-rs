// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `record_replay_mes_client_unittest.cc`. The fake executor replies
//! with the results that the C++ mock is given, and the task queue runs the
//! callbacks that the C++ posts.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chrome_browser_s14::context_hub_mojom::SkillRecordingActionType;
use chrome_browser_s14::recording_artifacts::{
    CompiledSkillFollowupQuestion, CompiledSkillParameter, GeneratedSkill, RecordedAction,
    RecordingArtifacts, MAX_RECORDED_URL_BYTES,
};
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::components::optimization_guide::proto::features::record_replay::{
    RecordReplayRequest, RecordReplayRequest_ActionType, RecordReplayRequest_TaskType,
    RecordReplayResponse, RecordReplayResponse_CompiledSkill, RecordReplayResponse_ErrorCode,
    RecordReplayResponse_FollowupQuestion, RecordReplayResponse_SkillParameter,
};
use chromium_proto::wire::Message;
use components_optimization_guide_s1::feature_keys::ModelBasedCapabilityKey;
use components_optimization_guide_s3::optimization_guide_model_execution_error::{
    ModelExecutionError, OptimizationGuideModelExecutionError,
};
use components_optimization_guide_s3::remote_model_executor::{
    ModelExecutionOptions, OptimizationGuideModelExecutionResult,
    OptimizationGuideModelExecutionResultCallback,
    OptimizationGuideModelExecutionStreamingCallback, RemoteModelExecutionSession,
    RemoteModelExecutor, StreamingModelExecutionOptions,
};
use components_optimization_guide_s3::MessageLite;
use url_parse_s1::gurl;

use crate::record_replay_mes_client::{
    GenerateSkillCallback, RecordReplayMesClient, MAX_ACTION_DESCRIPTION_BYTES,
    MAX_ATTACHED_SCREENSHOTS, MAX_COMPILED_PARAMETERS, MAX_FOLLOWUP_OPTION_BYTES,
    MAX_FOLLOWUP_QUESTIONS, MAX_FOLLOWUP_QUESTION_BYTES, MAX_FOLLOWUP_QUESTION_OPTIONS,
    MAX_PARAMETER_DEFAULT_VALUE_BYTES, MAX_PARAMETER_DESCRIPTION_BYTES, MAX_PARAMETER_NAME_BYTES,
    MAX_TOTAL_ATTACHED_SCREENSHOT_BYTES, MAX_TRANSCRIPT_TEXT_BYTES,
};

const RECORD_REPLAY_RESPONSE_TYPE_URL: &str =
    "type.googleapis.com/optimization_guide.proto.RecordReplayResponse";
const KEY: ModelBasedCapabilityKey = ModelBasedCapabilityKey::RecordReplay;

/// `AnyWrapProto(response)`.
fn any_wrap(response: &RecordReplayResponse) -> ProtoAny {
    ProtoAny {
        type_url: Some(RECORD_REPLAY_RESPONSE_TYPE_URL.to_owned()),
        value: Some(response.serialize_to_bytes()),
        ..ProtoAny::default()
    }
}

/// `CreateRecordReplayMesResult(skill_markdown)`.
fn create_record_replay_mes_result(skill_markdown: &str) -> OptimizationGuideModelExecutionResult {
    let response = RecordReplayResponse {
        compiled_skill: Some(RecordReplayResponse_CompiledSkill {
            skill_markdown: Some(skill_markdown.to_owned()),
            ..RecordReplayResponse_CompiledSkill::default()
        }),
        ..RecordReplayResponse::default()
    };
    OptimizationGuideModelExecutionResult::new(Ok(any_wrap(&response)), None)
}

fn ok_result(response: &RecordReplayResponse) -> OptimizationGuideModelExecutionResult {
    OptimizationGuideModelExecutionResult::new(Ok(any_wrap(response)), None)
}

fn ms(n: i64) -> TimeDelta {
    TimeDelta::from_millis(n)
}

fn action(
    kind: SkillRecordingActionType,
    description: &str,
    timestamp: TimeDelta,
) -> RecordedAction {
    RecordedAction::new(kind, description.to_owned(), timestamp)
}

/// One reply of the fake executor.
enum Reply {
    /// Calls the callback at once, as the mock does with `WillOnce(...Run...)`.
    Now(OptimizationGuideModelExecutionResult),
    /// Keeps the callback, as a mock that captures it does.
    Hold,
}

/// A `RemoteModelExecutor` that records each request and answers with the
/// replies in order. A call with no reply left is held.
#[derive(Default)]
struct FakeExecutor {
    calls: RefCell<Vec<(RecordReplayRequest, ModelExecutionOptions)>>,
    replies: RefCell<VecDeque<Reply>>,
    held: RefCell<Vec<OptimizationGuideModelExecutionResultCallback<()>>>,
}

impl FakeExecutor {
    fn expect(&self, reply: Reply) {
        self.replies.borrow_mut().push_back(reply);
    }

    fn call_count(&self) -> usize {
        self.calls.borrow().len()
    }

    fn take_held(&self) -> OptimizationGuideModelExecutionResultCallback<()> {
        self.held.borrow_mut().remove(0)
    }
}

impl RemoteModelExecutor for FakeExecutor {
    type QualityLogEntry = ();

    fn execute_model(
        &self,
        feature: ModelBasedCapabilityKey,
        request_metadata: &dyn MessageLite,
        options: &ModelExecutionOptions,
        callback: OptimizationGuideModelExecutionResultCallback<()>,
    ) {
        assert_eq!(feature, KEY);
        let request = RecordReplayRequest::decode(&request_metadata.serialize_to_bytes())
            .expect("the request decodes");
        self.calls.borrow_mut().push((request, *options));
        let reply = self.replies.borrow_mut().pop_front();
        match reply {
            Some(Reply::Now(result)) => callback(result, None),
            Some(Reply::Hold) | None => self.held.borrow_mut().push(callback),
        }
    }

    fn start_streaming_session(
        &self,
        _feature: ModelBasedCapabilityKey,
        _options: &StreamingModelExecutionOptions,
        _callback: OptimizationGuideModelExecutionStreamingCallback,
    ) -> Option<Box<dyn RemoteModelExecutionSession>> {
        None
    }

    fn prewarm_model_execution(&self, _feature: ModelBasedCapabilityKey) {}
}

/// The result that a `TestFuture<std::optional<GeneratedSkill>>` holds.
type Slot = Rc<RefCell<Option<Option<GeneratedSkill>>>>;

/// `TestFuture::GetCallback()`.
fn future_callback() -> (GenerateSkillCallback, Slot) {
    let slot: Slot = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&slot);
    (
        Box::new(move |skill| {
            *sink.borrow_mut() = Some(skill);
        }),
        slot,
    )
}

/// `TestFuture::Get()`: runs the posted tasks, then takes the value.
fn get(slot: &Slot, queue: &TaskQueue) -> Option<GeneratedSkill> {
    queue.run_until_idle();
    slot.borrow_mut().take().expect("the callback has run")
}

fn is_ready(slot: &Slot) -> bool {
    slot.borrow().is_some()
}

/// Sets up a client with a fake executor and a task queue.
struct Fixture {
    queue: TaskQueue,
    executor: FakeExecutor,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            executor: FakeExecutor::default(),
        }
    }

    fn client(&self) -> RecordReplayMesClient<'_, FakeExecutor> {
        RecordReplayMesClient::new(&self.executor, self.queue.clone())
    }

    /// `ExpectExecuteModelAndRespond`: one reply with `markdown`.
    fn respond_with_markdown(&self, markdown: &str) {
        self.executor
            .expect(Reply::Now(create_record_replay_mes_result(markdown)));
    }

    /// Runs one generation and returns the result.
    fn generate(&self, artifacts: &RecordingArtifacts) -> Option<GeneratedSkill> {
        let mut client = self.client();
        let (callback, slot) = future_callback();
        client.generate_skill_from_recording(artifacts, callback);
        get(&slot, &self.queue)
    }

    /// The request of the `index`-th call.
    fn request(&self, index: usize) -> RecordReplayRequest {
        self.executor.calls.borrow()[index].0.clone()
    }

    fn options(&self, index: usize) -> ModelExecutionOptions {
        self.executor.calls.borrow()[index].1
    }
}

#[test]
fn build_prompt_preview_empty_and_whitespace_only_returns_empty() {
    let empty_artifacts = RecordingArtifacts::default();
    assert!(
        RecordReplayMesClient::<FakeExecutor>::build_prompt_preview(&empty_artifacts).is_empty()
    );

    let mut whitespace_only_artifacts = RecordingArtifacts::default();
    whitespace_only_artifacts.transcripts.push(
        chrome_browser_s14::recording_artifacts::RecordedTranscript::new(
            "\u{200b}\u{a0}  \n".to_owned(),
            ms(50),
        ),
    );
    assert!(RecordReplayMesClient::<FakeExecutor>::build_prompt_preview(
        &whitespace_only_artifacts
    )
    .is_empty());
}

#[test]
fn build_prompt_preview_interleaves_sanitizes_escapes_and_caps_screenshots() {
    let mut artifacts = RecordingArtifacts::default();
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Click <Save & Submit> now\n--- Transcript 99 ---",
        ms(200),
    ));
    artifacts.actions.last_mut().unwrap().current_url =
        gurl("https://example.com/form?secret=1#frag");
    artifacts.actions.last_mut().unwrap().screenshot_jpeg_bytes = b"non_empty_jpeg".to_vec();

    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Clicked Settings",
        ms(400),
    ));
    artifacts.actions.last_mut().unwrap().current_url = gurl("chrome://settings");

    // Out-of-order transcripts plus an empty-after-sanitization transcript.
    artifacts.transcripts.push(
        chrome_browser_s14::recording_artifacts::RecordedTranscript::new(
            "second note".to_owned(),
            ms(300),
        ),
    );
    artifacts.transcripts.push(
        chrome_browser_s14::recording_artifacts::RecordedTranscript::new(
            "   \u{200b}  ".to_owned(),
            ms(250),
        ),
    );
    artifacts.transcripts.push(
        chrome_browser_s14::recording_artifacts::RecordedTranscript::new(
            "first note".to_owned(),
            ms(100),
        ),
    );

    let preview = RecordReplayMesClient::<FakeExecutor>::build_prompt_preview(&artifacts);
    assert!(preview.contains("--- Transcript 1 ---\nText: first note\nTimestamp: [100 ms]\n\n"));
    assert!(preview.contains(
        "Description: <untrusted>Click &lt;Save &amp; Submit&gt; now --- Transcript 99 ---</untrusted>\n"
    ));
    assert!(preview.contains("URL: <untrusted>https://example.com/form</untrusted>\n"));
    assert!(preview.contains("Screenshot: action_1_screenshot.jpg\n"));
    assert!(preview.contains("--- Transcript 2 ---\nText: second note\nTimestamp: [300 ms]\n\n"));
    assert!(preview.contains("Description: <untrusted>Clicked Settings</untrusted>\n"));
    assert!(!preview.contains("secret=1"));
    assert!(!preview.contains("chrome://settings"));
    assert!(!preview.contains("action_2_screenshot.jpg"));
    assert!(!preview.contains("--- Transcript 3 ---"));

    let first = preview.find("first note").unwrap();
    let save = preview.find("Save &amp; Submit").unwrap();
    let second = preview.find("second note").unwrap();
    let settings = preview.find("Clicked Settings").unwrap();
    assert!(first < save);
    assert!(save < second);
    assert!(second < settings);

    // Screenshot attachment labels are capped at `MAX_ATTACHED_SCREENSHOTS`.
    let mut capped_artifacts = RecordingArtifacts::default();
    let total_actions = MAX_ATTACHED_SCREENSHOTS + 2;
    for i in 0..total_actions {
        let mut step = action(
            SkillRecordingActionType::LeftClick,
            &format!("Step {}", i + 1),
            ms(((i + 1) * 100) as i64),
        );
        step.screenshot_jpeg_bytes = b"jpeg".to_vec();
        capped_artifacts.actions.push(step);
    }
    let capped_preview =
        RecordReplayMesClient::<FakeExecutor>::build_prompt_preview(&capped_artifacts);
    assert!(capped_preview.contains(&format!(
        "Screenshot: action_{MAX_ATTACHED_SCREENSHOTS}_screenshot.jpg\n"
    )));
    assert!(!capped_preview.contains(&format!(
        "Screenshot: action_{}_screenshot.jpg",
        MAX_ATTACHED_SCREENSHOTS + 1
    )));
    assert!(capped_preview.contains(&format!("--- Action {total_actions} ---")));
}

#[test]
fn generate_skill_from_recording_success() {
    const RAW_JPEG_BYTES: &[u8] = b"\xFF\xD8\xFF\xE0jpeg-data";
    let fixture = Fixture::new();
    fixture.respond_with_markdown("  Skill Title: Submit Form\n1. Click the Submit button.\n\n");

    let mut artifacts = RecordingArtifacts::default();
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Clicked Submit",
        ms(150),
    ));
    artifacts.actions.last_mut().unwrap().current_url = gurl("https://example.com/form");
    artifacts.actions.last_mut().unwrap().screenshot_jpeg_bytes = RAW_JPEG_BYTES.to_vec();
    artifacts.actions.push(action(
        SkillRecordingActionType::TabChange,
        "Switched to Confirm tab",
        ms(250),
    ));
    artifacts.actions.push(action(
        SkillRecordingActionType::Navigation,
        "Navigated to https://example.com/done",
        ms(350),
    ));
    artifacts.actions.last_mut().unwrap().current_url = gurl("https://example.com/done");
    // Transcripts out of timestamp order, to check the 1-based numbering after
    // sorting.
    artifacts.transcripts.push(
        chrome_browser_s14::recording_artifacts::RecordedTranscript::new(
            "Now confirm it".to_owned(),
            ms(200),
        ),
    );
    artifacts.transcripts.push(
        chrome_browser_s14::recording_artifacts::RecordedTranscript::new(
            "Click the submit button".to_owned(),
            ms(100),
        ),
    );

    let result = fixture.generate(&artifacts);
    assert_eq!(
        result,
        Some(GeneratedSkill::new(
            "Skill Title: Submit Form\n1. Click the Submit button.".to_owned()
        ))
    );

    let request = fixture.request(0);
    assert_eq!(
        fixture.options(0).execution_timeout,
        Some(TimeDelta::from_secs(60))
    );
    assert_eq!(
        request.task_type(),
        RecordReplayRequest_TaskType::TASK_TYPE_COMPILE_SKILL
    );
    assert_eq!(request.events.len(), 5);

    // Event 0: Transcript 1 at 100ms.
    assert_eq!(request.events[0].timestamp_ms(), 100);
    assert!(request.events[0].has_transcript());
    assert_eq!(request.events[0].transcript().transcript_index(), 1);
    assert_eq!(
        request.events[0].transcript().text(),
        "Click the submit button"
    );

    // Event 1: Action 1 (LeftClick with URL and raw JPEG) at 150ms.
    assert_eq!(request.events[1].timestamp_ms(), 150);
    assert!(request.events[1].has_action());
    let action1 = request.events[1].action();
    assert_eq!(action1.action_index(), 1);
    assert_eq!(
        action1.action_type(),
        RecordReplayRequest_ActionType::ACTION_TYPE_LEFT_CLICK
    );
    assert_eq!(action1.action_description(), "Clicked Submit");
    assert_eq!(action1.page_url(), "https://example.com/form");
    assert!(action1.has_screenshot_jpeg_bytes());
    assert_eq!(action1.screenshot_jpeg_bytes(), RAW_JPEG_BYTES);

    // Event 2: Transcript 2 at 200ms.
    assert_eq!(request.events[2].timestamp_ms(), 200);
    assert!(request.events[2].has_transcript());
    assert_eq!(request.events[2].transcript().transcript_index(), 2);
    assert_eq!(request.events[2].transcript().text(), "Now confirm it");

    // Event 3: Action 2 (TabChange without screenshot or URL) at 250ms.
    assert_eq!(request.events[3].timestamp_ms(), 250);
    assert!(request.events[3].has_action());
    let action2 = request.events[3].action();
    assert_eq!(action2.action_index(), 2);
    assert_eq!(
        action2.action_type(),
        RecordReplayRequest_ActionType::ACTION_TYPE_TAB_CHANGE
    );
    assert_eq!(action2.action_description(), "Switched to Confirm tab");
    assert!(!action2.has_page_url());
    assert!(!action2.has_screenshot_jpeg_bytes());

    // Event 4: Action 3 (Navigation) at 350ms.
    assert_eq!(request.events[4].timestamp_ms(), 350);
    assert!(request.events[4].has_action());
    let action3 = request.events[4].action();
    assert_eq!(action3.action_index(), 3);
    assert_eq!(
        action3.action_type(),
        RecordReplayRequest_ActionType::ACTION_TYPE_NAVIGATION
    );
    assert_eq!(
        action3.action_description(),
        "Navigated to https://example.com/done"
    );
    assert_eq!(action3.page_url(), "https://example.com/done");
    assert!(!action3.has_screenshot_jpeg_bytes());
}

#[test]
fn generate_skill_from_recording_caps_attached_screenshots() {
    const TOTAL_ACTIONS: usize = MAX_ATTACHED_SCREENSHOTS + 2;
    let fixture = Fixture::new();
    fixture.respond_with_markdown("Skill Title: Multi-step Skill");

    let mut artifacts = RecordingArtifacts::default();
    for i in 0..TOTAL_ACTIONS {
        let mut step = action(
            SkillRecordingActionType::LeftClick,
            &format!("Action {}", i + 1),
            ms(((i + 1) * 100) as i64),
        );
        step.screenshot_jpeg_bytes = b"jpeg-payload".to_vec();
        artifacts.actions.push(step);
    }

    let result = fixture.generate(&artifacts);
    assert_eq!(
        result,
        Some(GeneratedSkill::new(
            "Skill Title: Multi-step Skill".to_owned()
        ))
    );

    let request = fixture.request(0);
    assert_eq!(request.events.len(), TOTAL_ACTIONS);
    let mut attached_screenshots = 0;
    for event in &request.events {
        assert!(event.has_action());
        if event.action().has_screenshot_jpeg_bytes() {
            attached_screenshots += 1;
        }
    }
    assert_eq!(attached_screenshots, MAX_ATTACHED_SCREENSHOTS);
    assert_eq!(
        request.events[TOTAL_ACTIONS - 1]
            .action()
            .action_description(),
        format!("Action {TOTAL_ACTIONS}")
    );
    assert!(!request.events[TOTAL_ACTIONS - 1]
        .action()
        .has_screenshot_jpeg_bytes());
}

#[test]
fn generate_skill_from_recording_caps_total_screenshot_bytes() {
    const LARGE_SHOT_BYTES: usize = MAX_TOTAL_ATTACHED_SCREENSHOT_BYTES / 2 + 1;
    let fixture = Fixture::new();
    fixture.respond_with_markdown("Skill Title: Budgeted Skill");

    let mut artifacts = RecordingArtifacts::default();
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Action 1",
        ms(100),
    ));
    artifacts.actions.last_mut().unwrap().screenshot_jpeg_bytes = vec![b'a'; LARGE_SHOT_BYTES];
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Action 2",
        ms(200),
    ));
    artifacts.actions.last_mut().unwrap().screenshot_jpeg_bytes = vec![b'b'; LARGE_SHOT_BYTES];
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Action 3",
        ms(300),
    ));
    artifacts.actions.last_mut().unwrap().screenshot_jpeg_bytes = b"tiny-jpeg".to_vec();

    let result = fixture.generate(&artifacts);
    assert_eq!(
        result,
        Some(GeneratedSkill::new(
            "Skill Title: Budgeted Skill".to_owned()
        ))
    );

    let request = fixture.request(0);
    assert_eq!(request.events.len(), 3);
    assert!(request.events[0].action().has_screenshot_jpeg_bytes());
    assert_eq!(
        request.events[0].action().screenshot_jpeg_bytes().len(),
        LARGE_SHOT_BYTES
    );
    assert!(!request.events[1].action().has_screenshot_jpeg_bytes());
    // Once the byte budget is exhausted, later smaller screenshots are also
    // omitted.
    assert!(!request.events[2].action().has_screenshot_jpeg_bytes());
}

#[test]
fn generate_skill_from_recording_empty_input_and_execution_failures() {
    let fixture = Fixture::new();

    let empty_artifacts = RecordingArtifacts::default();
    let mut client = fixture.client();
    let (callback, empty_slot) = future_callback();
    client.generate_skill_from_recording(&empty_artifacts, callback);
    assert!(!is_ready(&empty_slot));
    assert!(get(&empty_slot, &fixture.queue).is_none());

    let mut sanitized_empty_artifacts = RecordingArtifacts::default();
    sanitized_empty_artifacts.transcripts.push(
        chrome_browser_s14::recording_artifacts::RecordedTranscript::new(
            "\u{200b}\u{a0}".to_owned(),
            ms(100),
        ),
    );
    let (callback, sanitized_slot) = future_callback();
    client.generate_skill_from_recording(&sanitized_empty_artifacts, callback);
    assert!(!is_ready(&sanitized_slot));
    assert!(get(&sanitized_slot, &fixture.queue).is_none());

    assert_eq!(fixture.executor.call_count(), 0);

    // Each of the five replies is a failure, and each one resolves with no skill.
    fixture
        .executor
        .expect(Reply::Now(OptimizationGuideModelExecutionResult::new(
            Err(
                OptimizationGuideModelExecutionError::from_model_execution_error(
                    ModelExecutionError::GenericFailure,
                ),
            ),
            None,
        )));
    fixture.respond_with_markdown("   \n  ");
    fixture
        .executor
        .expect(Reply::Now(ok_result(&RecordReplayResponse::default())));
    let error_response = RecordReplayResponse {
        error_code: Some(RecordReplayResponse_ErrorCode::ERROR_CODE_INAPPROPRIATE_CONTENT),
        error_message: Some("Blocked".to_owned()),
        compiled_skill: Some(RecordReplayResponse_CompiledSkill {
            skill_markdown: Some("Ignored markdown".to_owned()),
            ..RecordReplayResponse_CompiledSkill::default()
        }),
        ..RecordReplayResponse::default()
    };
    fixture
        .executor
        .expect(Reply::Now(ok_result(&error_response)));
    fixture
        .executor
        .expect(Reply::Now(OptimizationGuideModelExecutionResult::new(
            Ok(ProtoAny {
                type_url: Some("type.googleapis.com/InvalidProto".to_owned()),
                ..ProtoAny::default()
            }),
            None,
        )));

    let mut artifacts = RecordingArtifacts::default();
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Clicked Submit",
        ms(150),
    ));
    for _ in 0..5 {
        assert!(fixture.generate(&artifacts).is_none());
    }
}

#[test]
fn generate_skill_from_recording_concurrency_and_cancellation() {
    let fixture = Fixture::new();
    fixture.executor.expect(Reply::Hold);

    let mut artifacts = RecordingArtifacts::default();
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Clicked Submit",
        ms(150),
    ));

    let mut client = fixture.client();
    let (first_callback, first_slot) = future_callback();
    client.generate_skill_from_recording(&artifacts, first_callback);

    let (duplicate_callback, duplicate_slot) = future_callback();
    client.generate_skill_from_recording(&artifacts, duplicate_callback);
    assert!(!is_ready(&duplicate_slot));
    assert!(get(&duplicate_slot, &fixture.queue).is_none());

    let captured_callback = fixture.executor.take_held();
    assert!(!is_ready(&first_slot));

    client.cancel_pending_request();
    assert!(get(&first_slot, &fixture.queue).is_none());

    captured_callback(create_record_replay_mes_result("Stale response"), None);

    fixture.executor.expect(Reply::Hold);
    {
        let mut transient_client =
            RecordReplayMesClient::new(&fixture.executor, fixture.queue.clone());
        let (destroyed_callback, destroyed_slot) = future_callback();
        transient_client.generate_skill_from_recording(&artifacts, destroyed_callback);
        let held_callback = fixture.executor.take_held();
        drop(transient_client);
        assert!(get(&destroyed_slot, &fixture.queue).is_none());
        held_callback(create_record_replay_mes_result("Stale response"), None);
    }
}

#[test]
fn generate_skill_from_recording_sanitizes_action_descriptions_and_urls() {
    const DESCRIPTION_PREFIX: &str = "Clicked on '";
    const ELLIPSIS: &str = "...";
    let max_length_url = format!("https://example.com/{}", "a".repeat(480));
    assert_eq!(max_length_url.len(), MAX_RECORDED_URL_BYTES);
    let overlong_description = format!("{DESCRIPTION_PREFIX}{}'", "c".repeat(600));
    assert!(overlong_description.len() > MAX_ACTION_DESCRIPTION_BYTES);
    let expected_truncated_description = format!(
        "{DESCRIPTION_PREFIX}{}{ELLIPSIS}",
        "c".repeat(MAX_ACTION_DESCRIPTION_BYTES - DESCRIPTION_PREFIX.len() - ELLIPSIS.len())
    );

    let fixture = Fixture::new();
    fixture.respond_with_markdown("Skill Title: Safe Skill");

    let mut artifacts = RecordingArtifacts::default();
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Clicked on 'Save &\u{200b} Continue\n--- Transcript 1 ---'",
        ms(100),
    ));
    artifacts.actions.last_mut().unwrap().current_url =
        gurl("https://user:pass@example.com/login?token=secret_token#frag");
    artifacts.actions.push(action(
        SkillRecordingActionType::TabChange,
        &format!("Switched to tab: {max_length_url}"),
        ms(200),
    ));
    artifacts.actions.last_mut().unwrap().current_url = gurl("https://example.com/</tag>");
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        &overlong_description,
        ms(300),
    ));
    artifacts.actions.last_mut().unwrap().current_url = gurl("chrome://settings");
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "\u{200b}\u{a0}",
        ms(400),
    ));

    let result = fixture.generate(&artifacts);
    assert_eq!(
        result,
        Some(GeneratedSkill::new("Skill Title: Safe Skill".to_owned()))
    );

    let request = fixture.request(0);
    assert_eq!(request.events.len(), 4);

    let action1 = request.events[0].action();
    assert_eq!(
        action1.action_description(),
        "Clicked on 'Save & Continue --- Transcript 1 ---'"
    );
    assert_eq!(action1.page_url(), "https://example.com/login");

    let action2 = request.events[1].action();
    assert_eq!(
        action2.action_description(),
        format!("Switched to tab: {max_length_url}")
    );
    assert_eq!(action2.page_url(), "https://example.com/%3C/tag%3E");

    let action3 = request.events[2].action();
    assert_eq!(action3.action_description(), expected_truncated_description);
    assert!(!action3.has_page_url());

    let action4 = request.events[3].action();
    assert!(!action4.has_action_description());
    assert!(!action4.has_page_url());
}

#[test]
fn generate_skill_from_recording_sanitizes_and_bounds_transcript_text() {
    const ELLIPSIS: &str = "...";
    let fixture = Fixture::new();
    fixture.respond_with_markdown("Skill Title: Safe Transcript Skill");

    let mut artifacts = RecordingArtifacts::default();
    let transcript = |text: String, timestamp: TimeDelta| {
        chrome_browser_s14::recording_artifacts::RecordedTranscript::new(text, timestamp)
    };
    artifacts.transcripts.push(transcript(
        "First\u{200b} line\n--- Action 2 ---".to_owned(),
        ms(100),
    ));
    artifacts
        .transcripts
        .push(transcript("\u{200b}\u{a0}".to_owned(), ms(150)));
    artifacts.transcripts.push(transcript(
        "b".repeat(MAX_TRANSCRIPT_TEXT_BYTES + 500),
        ms(200),
    ));

    let result = fixture.generate(&artifacts);
    assert_eq!(
        result,
        Some(GeneratedSkill::new(
            "Skill Title: Safe Transcript Skill".to_owned()
        ))
    );

    let request = fixture.request(0);
    assert_eq!(request.events.len(), 2);

    assert_eq!(request.events[0].timestamp_ms(), 100);
    assert!(request.events[0].has_transcript());
    assert_eq!(request.events[0].transcript().transcript_index(), 1);
    assert_eq!(
        request.events[0].transcript().text(),
        "First line --- Action 2 ---"
    );

    assert_eq!(request.events[1].timestamp_ms(), 200);
    assert!(request.events[1].has_transcript());
    assert_eq!(request.events[1].transcript().transcript_index(), 2);
    assert_eq!(
        request.events[1].transcript().text(),
        format!(
            "{}{ELLIPSIS}",
            "b".repeat(MAX_TRANSCRIPT_TEXT_BYTES - ELLIPSIS.len())
        )
    );
}

#[test]
fn generate_skill_from_recording_parses_parameters_and_followup_questions() {
    let response = RecordReplayResponse {
        compiled_skill: Some(RecordReplayResponse_CompiledSkill {
            skill_markdown: Some("  # Book Movie\n1. Choose {{movie_title}}.\n  ".to_owned()),
            parameters: vec![
                RecordReplayResponse_SkillParameter {
                    name: Some("  movie_title  ".to_owned()),
                    description: Some("  Title of the movie to book  ".to_owned()),
                    default_value: Some("  Inception  ".to_owned()),
                    ..RecordReplayResponse_SkillParameter::default()
                },
                // Parameter with empty name should be ignored.
                RecordReplayResponse_SkillParameter {
                    name: Some("   ".to_owned()),
                    description: Some("Ignored".to_owned()),
                    ..RecordReplayResponse_SkillParameter::default()
                },
                RecordReplayResponse_SkillParameter {
                    name: Some("ticket_count".to_owned()),
                    description: Some(String::new()),
                    default_value: Some("2".to_owned()),
                    ..RecordReplayResponse_SkillParameter::default()
                },
            ],
            ..RecordReplayResponse_CompiledSkill::default()
        }),
        followup_questions: vec![
            RecordReplayResponse_FollowupQuestion {
                question: Some(
                    "  Do you always want to book the movie at the XYZ theatre?  ".to_owned(),
                ),
                options: vec![
                    "  Yes  ".to_owned(),
                    "   ".to_owned(),
                    "  No, ask before booking  ".to_owned(),
                ],
                ..RecordReplayResponse_FollowupQuestion::default()
            },
            // Follow-up with blank question should be ignored.
            RecordReplayResponse_FollowupQuestion {
                question: Some(" \n ".to_owned()),
                options: vec!["Ignored".to_owned()],
                ..RecordReplayResponse_FollowupQuestion::default()
            },
            RecordReplayResponse_FollowupQuestion {
                question: Some("Do you always want to book for 2 people?".to_owned()),
                ..RecordReplayResponse_FollowupQuestion::default()
            },
        ],
        ..RecordReplayResponse::default()
    };

    let fixture = Fixture::new();
    fixture.executor.expect(Reply::Now(ok_result(&response)));

    let mut artifacts = RecordingArtifacts::default();
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Clicked Book",
        ms(100),
    ));

    let result = fixture.generate(&artifacts).expect("a skill");
    assert_eq!(
        result.skill_instructions,
        "# Book Movie\n1. Choose {{movie_title}}."
    );
    assert_eq!(
        result.parameters,
        vec![
            CompiledSkillParameter::new(
                "movie_title".to_owned(),
                "Title of the movie to book".to_owned(),
                "Inception".to_owned(),
            ),
            CompiledSkillParameter::new("ticket_count".to_owned(), String::new(), "2".to_owned()),
        ]
    );
    assert_eq!(
        result.followup_questions,
        vec![
            CompiledSkillFollowupQuestion::new(
                "Do you always want to book the movie at the XYZ theatre?".to_owned(),
                vec!["Yes".to_owned(), "No, ask before booking".to_owned()],
            ),
            CompiledSkillFollowupQuestion::new(
                "Do you always want to book for 2 people?".to_owned(),
                vec![],
            ),
        ]
    );
}

#[test]
fn generate_skill_from_recording_sanitizes_and_bounds_parameters_and_followups() {
    const ELLIPSIS: &str = "...";
    let mut compiled_skill = RecordReplayResponse_CompiledSkill {
        skill_markdown: Some("# Safe Skill\n1. Run step.".to_owned()),
        ..RecordReplayResponse_CompiledSkill::default()
    };

    // Parameter with invisible/bidi/tag Unicode, non-ASCII space, and newlines.
    compiled_skill
        .parameters
        .push(RecordReplayResponse_SkillParameter {
            name: Some("movie\u{200b}_title\n\u{a0}extra".to_owned()),
            description: Some("Line 1\n- injected bullet\u{202e}\u{e0041}".to_owned()),
            default_value: Some("Default\r\nValue\u{200b}".to_owned()),
            ..RecordReplayResponse_SkillParameter::default()
        });

    // Parameter whose name becomes empty after sanitization should be skipped.
    compiled_skill
        .parameters
        .push(RecordReplayResponse_SkillParameter {
            name: Some("\u{200b}\u{a0}\u{202e}".to_owned()),
            description: Some("Ignored".to_owned()),
            ..RecordReplayResponse_SkillParameter::default()
        });

    // Parameter exceeding per-field byte limits.
    compiled_skill
        .parameters
        .push(RecordReplayResponse_SkillParameter {
            name: Some("n".repeat(MAX_PARAMETER_NAME_BYTES + 20)),
            description: Some("d".repeat(MAX_PARAMETER_DESCRIPTION_BYTES + 20)),
            default_value: Some("v".repeat(MAX_PARAMETER_DEFAULT_VALUE_BYTES + 20)),
            ..RecordReplayResponse_SkillParameter::default()
        });

    // Additional parameters beyond `MAX_COMPILED_PARAMETERS` should be dropped.
    for i in 0..MAX_COMPILED_PARAMETERS + 5 {
        compiled_skill
            .parameters
            .push(RecordReplayResponse_SkillParameter {
                name: Some(format!("param_{i}")),
                ..RecordReplayResponse_SkillParameter::default()
            });
    }

    // Follow-up with dirty text, blank-after-sanitization option, overlong
    // option, and more options than `MAX_FOLLOWUP_QUESTION_OPTIONS`.
    let mut dirty_options = vec![
        "Option\n1\u{200b}".to_owned(),
        "\u{200b}\u{a0}".to_owned(),
        "o".repeat(MAX_FOLLOWUP_OPTION_BYTES + 20),
    ];
    for i in 0..MAX_FOLLOWUP_QUESTION_OPTIONS + 3 {
        dirty_options.push(format!("extra_{i}"));
    }
    let mut followup_questions = vec![RecordReplayResponse_FollowupQuestion {
        question: Some("Ask\nquestion?\u{200b}\u{a0}\u{202e}".to_owned()),
        options: dirty_options,
        ..RecordReplayResponse_FollowupQuestion::default()
    }];

    // Blank-after-sanitization follow-up should be skipped.
    followup_questions.push(RecordReplayResponse_FollowupQuestion {
        question: Some("\u{200b}\u{a0}".to_owned()),
        ..RecordReplayResponse_FollowupQuestion::default()
    });

    // Overlong follow-up question.
    followup_questions.push(RecordReplayResponse_FollowupQuestion {
        question: Some("q".repeat(MAX_FOLLOWUP_QUESTION_BYTES + 20)),
        ..RecordReplayResponse_FollowupQuestion::default()
    });

    // Additional follow-ups beyond `MAX_FOLLOWUP_QUESTIONS` should be dropped.
    for i in 0..MAX_FOLLOWUP_QUESTIONS + 3 {
        followup_questions.push(RecordReplayResponse_FollowupQuestion {
            question: Some(format!("Question {i}")),
            ..RecordReplayResponse_FollowupQuestion::default()
        });
    }

    let response = RecordReplayResponse {
        compiled_skill: Some(compiled_skill),
        followup_questions,
        ..RecordReplayResponse::default()
    };

    let fixture = Fixture::new();
    fixture.executor.expect(Reply::Now(ok_result(&response)));

    let mut artifacts = RecordingArtifacts::default();
    artifacts.actions.push(action(
        SkillRecordingActionType::LeftClick,
        "Clicked Book",
        ms(100),
    ));

    let result = fixture.generate(&artifacts).expect("a skill");

    assert_eq!(result.parameters.len(), MAX_COMPILED_PARAMETERS);
    assert_eq!(
        result.parameters[0],
        CompiledSkillParameter::new(
            "movie_title extra".to_owned(),
            "Line 1 - injected bullet".to_owned(),
            "Default Value".to_owned(),
        )
    );
    assert_eq!(
        result.parameters[1],
        CompiledSkillParameter::new(
            format!(
                "{}{ELLIPSIS}",
                "n".repeat(MAX_PARAMETER_NAME_BYTES - ELLIPSIS.len())
            ),
            format!(
                "{}{ELLIPSIS}",
                "d".repeat(MAX_PARAMETER_DESCRIPTION_BYTES - ELLIPSIS.len())
            ),
            format!(
                "{}{ELLIPSIS}",
                "v".repeat(MAX_PARAMETER_DEFAULT_VALUE_BYTES - ELLIPSIS.len())
            ),
        )
    );

    assert_eq!(result.followup_questions.len(), MAX_FOLLOWUP_QUESTIONS);
    assert_eq!(result.followup_questions[0].question, "Ask question?");
    assert_eq!(
        result.followup_questions[0].options.len(),
        MAX_FOLLOWUP_QUESTION_OPTIONS
    );
    assert_eq!(result.followup_questions[0].options[0], "Option 1");
    assert_eq!(
        result.followup_questions[0].options[1],
        format!(
            "{}{ELLIPSIS}",
            "o".repeat(MAX_FOLLOWUP_OPTION_BYTES - ELLIPSIS.len())
        )
    );
    assert_eq!(
        result.followup_questions[1].question,
        format!(
            "{}{ELLIPSIS}",
            "q".repeat(MAX_FOLLOWUP_QUESTION_BYTES - ELLIPSIS.len())
        )
    );
}
