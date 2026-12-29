// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of [`SessionImpl`] for repeated responses, input logging, the
//! destruction of a session, the base model histograms, held inputs and the
//! `ExampleForTesting` request, ported from `session_impl_unittest.cc`. They run
//! on [`super::fixture`], and use the helpers of the parent test module.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta, TimeTicks};
use chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker::OnDeviceFeature;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::GenerateError;
use chromium_proto::components::optimization_guide::proto::descriptors::{
    ProtoDescriptor, ProtoField,
};
use chromium_proto::components::optimization_guide::proto::model_quality_metadata::OnDeviceModelServiceRequest;
use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::{
    OnDeviceModelExecutionFeatureConfig, OnDeviceModelExecutionInputConfig,
};
use chromium_proto::components::optimization_guide::proto::substitution::{
    MediaField, RangeExpr, StringArg, StringArg_ArgOneof, StringSubstitution, SubstitutedString,
};
use components_optimization_guide_s1::on_device_model_names::{
    convert_component_key_to_enum, OnDeviceBaseModel,
};
use components_optimization_guide_s1::optimization_guide_logger::{
    Observer, OptimizationGuideLogger,
};
use components_optimization_guide_s2::multimodal_message::MultimodalMessage;
use components_optimization_guide_s2::on_device_features::to_model_execution_feature_proto;
use components_optimization_guide_s3::on_device_capability::{OnDeviceError, SessionConfigParams};
use components_optimization_guide_s5::model_execution::on_device_telemetry_logger::{
    Result as TelemetryResult, TicksClock,
};
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;
use services_webnn_s1::on_device_model_capabilities::{Capabilities, CapabilityFlags};
use third_party_api::skia::{Bitmap, ImageInfo};

use super::fixture::{
    page_url_request, simple_compose_config_for_testing, user_input_request, Fixture,
    ResponseHolder,
};
use super::{expect_unique_sample, final_status, set_input_of};
use crate::on_device_execution::OnDeviceExecution;
use crate::session_impl::SessionImpl;
use crate::substitution::fake_proto::{FakeProto, Kind};

/// The histogram of the results of `ExecuteModel()` for the test feature.
const EXECUTE_RESULT_HISTOGRAM: &str =
    "OptimizationGuide.ModelExecution.OnDeviceExecuteModelResult.Test";

/// The request base name of `ExampleForTestingRequest`.
const EXAMPLE_REQUEST: &str = "optimization_guide.proto.ExampleForTestingRequest";

/// The log messages of the logger, recorded in order.
#[derive(Default)]
struct MessageRecorder(RefCell<Vec<String>>);

impl Observer for MessageRecorder {
    fn on_log_message_added(
        &self,
        _event_time: Time,
        _log_source: LogSource,
        _source_file: &str,
        _source_line: i32,
        message: &[u8],
    ) {
        let text = std::str::from_utf8(message).expect("log messages are UTF-8");
        self.0.borrow_mut().push(text.to_owned());
    }
}

/// `TestClock` as the ticks clock of the telemetry.
struct TestTicks(TestClock);

impl TicksClock for TestTicks {
    fn now(&self) -> TimeTicks {
        self.0.now_ticks()
    }
}

/// The execution info of the final result of `holder`, as the first entry of
/// `ModelExecutionInfo`, if the result has one.
fn first_execution_info(
    holder: &ResponseHolder,
) -> Option<chromium_proto::components::optimization_guide::proto::model_quality_metadata::InternalOnDeviceModelExecutionInfo>{
    let info = holder.execution_info()?;
    info.on_device_model_execution_info?
        .execution_infos
        .into_iter()
        .next()
}

/// `execution_infos(0).response().on_device_model_service_response().has_repeats()`.
fn has_repeats(holder: &ResponseHolder) -> Option<bool> {
    let first = first_execution_info(holder)?;
    Some(
        first
            .response?
            .on_device_model_service_response()
            .has_repeats,
    )
}

/// `execution_infos(0).request().on_device_model_service_request()`.
fn logged_request(holder: &ResponseHolder) -> Option<OnDeviceModelServiceRequest> {
    let first = first_execution_info(holder)?;
    Some(first.request?.on_device_model_service_request().clone())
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

fn string_arg(arg: StringArg_ArgOneof) -> StringArg {
    StringArg {
        arg: Some(arg),
        ..Default::default()
    }
}

/// `ProtoField({tags})` as a candidate.
fn proto_arg(tags: &[i32]) -> StringArg {
    string_arg(StringArg_ArgOneof::ProtoField(field(tags)))
}

/// The media field at `tags` as a candidate.
fn media_arg(tags: &[i32]) -> StringArg {
    string_arg(StringArg_ArgOneof::MediaField(MediaField {
        proto_field: Some(field(tags)),
        ..Default::default()
    }))
}

/// A substitution of one candidate.
fn one(arg: StringArg) -> StringSubstitution {
    StringSubstitution {
        candidates: vec![arg],
        ..Default::default()
    }
}

/// A template with `substitutions`.
fn template(text: &str, substitutions: Vec<StringSubstitution>) -> SubstitutedString {
    SubstitutedString {
        string_template: text.to_owned(),
        substitutions,
        ..Default::default()
    }
}

/// `EmptySubstitution()`: the template `%s` of an empty raw string.
fn empty_substitution() -> SubstitutedString {
    template(
        "%s",
        vec![one(string_arg(
            StringArg_ArgOneof::RawString(String::new()),
        ))],
    )
}

/// `FormatTestMessage()`: the string value and the media field of an
/// `ExampleForTestingMessage`.
fn format_test_message() -> SubstitutedString {
    template("%s%s", vec![one(proto_arg(&[2])), one(media_arg(&[4]))])
}

/// `ForEachRepeated(sub)`: `sub` for each element of the repeated field of
/// `ExampleForTestingRequest`.
fn for_each_repeated(expr: SubstitutedString) -> SubstitutedString {
    template(
        "%s",
        vec![one(string_arg(StringArg_ArgOneof::RangeExpr(Box::new(
            RangeExpr {
                proto_field: Some(field(&[6])),
                expr: Some(Box::new(expr)),
                ..Default::default()
            },
        ))))],
    )
}

/// `TestInputConfig(context, execution)` of the example request, with the
/// sampling params of [`simple_compose_config_for_testing`].
fn example_config(
    context: Vec<SubstitutedString>,
    execution: Vec<SubstitutedString>,
) -> OnDeviceModelExecutionFeatureConfig {
    let mut config = simple_compose_config_for_testing();
    config.input_config = Some(OnDeviceModelExecutionInputConfig {
        request_base_name: Some(EXAMPLE_REQUEST.to_owned()),
        input_context_substitutions: context,
        execute_substitutions: execution,
        ..Default::default()
    });
    config
}

/// `CreateBlackSkBitmap(width, height)`: a bitmap with no pixels set.
fn bitmap(width: i32, height: i32) -> Bitmap {
    Bitmap::new(ImageInfo::n32_premul(width, height)).expect("a bitmap of the test size")
}

/// `CreateDummyAudioBuffer()`.
fn dummy_audio() -> AudioBuffer {
    AudioBuffer {
        sample_rate_hz: 1,
        num_channels: 1,
        num_frames: 1,
        data: vec![1.0],
    }
}

/// A request of `ExampleForTestingRequest` with no fields set.
fn example_request() -> MultimodalMessage<FakeProto, AudioBuffer> {
    MultimodalMessage::from_initial_message(&FakeProto::new(Kind::ExampleRequest))
}

/// `ExampleForTestingRequest()`: the execute request, which has no fields.
fn example_execute() -> FakeProto {
    FakeProto::new(Kind::ExampleRequest)
}

/// `request.edit().MutableRepeatedField(6).Add().Set(string_value, text)`.
fn add_string(request: &mut MultimodalMessage<FakeProto, AudioBuffer>, text: &str) {
    request
        .edit()
        .mutable_repeated_field(6)
        .add()
        .set_string(2, text);
}

/// `MutableRepeatedField(6).Add().Set(media, image)`.
fn add_image(request: &mut MultimodalMessage<FakeProto, AudioBuffer>, image: Bitmap) {
    request
        .edit()
        .mutable_repeated_field(6)
        .add()
        .set_image(4, image);
}

/// `MutableRepeatedField(6).Add().Set(media, audio)`.
fn add_audio(request: &mut MultimodalMessage<FakeProto, AudioBuffer>) {
    request
        .edit()
        .mutable_repeated_field(6)
        .add()
        .set_audio(4, dummy_audio());
}

/// Runs `ExecuteModel(example_execute())` and gives the holder of the response.
fn execute_example(fixture: &Fixture, session: &SessionImpl<FakeProto>) -> ResponseHolder {
    let holder = ResponseHolder::default();
    session.execute_model(&example_execute(), holder.callback());
    fixture.run_until_idle();
    holder
}

#[test]
fn detects_repeats_and_cancels_response() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    fixture.settings.execute_result.replace(vec![
        "some text".to_owned(),
        " some more repeating text".to_owned(),
        " some more repeating text".to_owned(),
        " more stuff".to_owned(),
    ]);
    let session = fixture.create_session(SessionConfigParams::default());
    let holder = ResponseHolder::default();
    session.execute_model(&user_input_request("foo"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(false));

    assert_eq!(holder.value(), None);
    assert_eq!(holder.error(), Some(OnDeviceError::ResponseLowQuality));
    assert_eq!(has_repeats(&holder), Some(true));
    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::ResponseHadRepeats as i64,
    );
}

#[test]
fn excused_features_ignore_repeats() {
    let fixture = Fixture::default();
    let mut config = simple_compose_config_for_testing();
    config.feature = Some(to_model_execution_feature_proto(
        OnDeviceFeature::kProofreaderApi,
    ));
    fixture.initialize(config);
    fixture.feature.set(OnDeviceFeature::kProofreaderApi);

    let expected = vec![
        "some text".to_owned(),
        " some more repeating text".to_owned(),
        " some more repeating text".to_owned(),
        " more stuff".to_owned(),
    ];
    fixture.settings.execute_result.replace(expected.clone());
    let session = fixture.create_session(SessionConfigParams::default());
    let holder = ResponseHolder::default();
    session.execute_model(&user_input_request("foo"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));

    assert_eq!(holder.value(), Some(expected.concat()));
    assert!(holder.error().is_none());
    assert_eq!(holder.partials(), expected);
    assert_eq!(has_repeats(&holder), Some(false));
    expect_unique_sample(
        &fixture.histograms,
        "OptimizationGuide.ModelExecution.OnDeviceExecuteModelResult.ProofreaderApi",
        TelemetryResult::UsedOnDevice as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        "OptimizationGuide.ModelExecution.OnDeviceResponseHasRepeats.ProofreaderApi",
        0,
    );
}

#[test]
fn detects_repeats_across_responses() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    fixture.settings.execute_result.replace(vec![
        "some text".to_owned(),
        " some more repeating".to_owned(),
        " text".to_owned(),
        " some more ".to_owned(),
        "repeating text".to_owned(),
        " more stuff".to_owned(),
    ]);
    let session = fixture.create_session(SessionConfigParams::default());
    let holder = ResponseHolder::default();
    session.execute_model(&user_input_request("foo"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(false));

    assert_eq!(holder.value(), None);
    assert_eq!(holder.error(), Some(OnDeviceError::ResponseLowQuality));
    assert_eq!(has_repeats(&holder), Some(true));
    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::ResponseHadRepeats as i64,
    );
}

#[test]
fn ignores_non_repeating_text() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let expected = vec![
        "some text".to_owned(),
        " some more repeating text".to_owned(),
        " some more non repeating text".to_owned(),
        " more stuff".to_owned(),
    ];
    fixture.settings.execute_result.replace(expected.clone());
    let session = fixture.create_session(SessionConfigParams::default());
    let holder = ResponseHolder::default();
    session.execute_model(&user_input_request("foo"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));

    assert_eq!(holder.value(), Some(expected.concat()));
    assert_eq!(holder.partials(), expected);
    assert_eq!(has_repeats(&holder), Some(false));
    expect_unique_sample(
        &fixture.histograms,
        "OptimizationGuide.ModelExecution.OnDeviceResponseHasRepeats.Test",
        0,
    );
}

#[test]
fn logs_input_context_tokens_processed() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    // Observing the logger enables its debug logs, and the switch makes them.
    let logger = OptimizationGuideLogger::new(&CommandLine::from_argv([
        "chrome",
        "--enable-optimization-guide-debug-logs",
    ]));
    let recorder = Rc::new(MessageRecorder::default());
    let observer: Rc<dyn Observer> = recorder.clone();
    logger.add_observer(&observer);
    *fixture.logger.borrow_mut() = Some(logger);

    let session = fixture.create_session(SessionConfigParams::default());
    // The fake service counts one token per character of "ctx:foo".
    let set_input = set_input_of(
        &fixture,
        &session,
        MultimodalMessage::from_initial_message(&user_input_request("foo")),
    );
    assert_eq!(set_input, Some(Ok(7)));
    assert!(recorder.0.borrow().iter().any(|message| {
        message.contains("Processed input context of 7 tokens") && message.contains("ctx:foo")
    }));

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("bar"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));
    let request = logged_request(&holder).expect("the execution is logged");
    assert_eq!(request.input_context_string, "ctx:foo");
    assert_eq!(request.input_context_num_tokens_processed, 7);
    assert_eq!(request.execution_string, "execute:foobar");
}

#[test]
fn destroy_session_while_waiting_for_response() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let clock = TestClock::default();
    let mut session = fixture.create_session(SessionConfigParams::default());
    session.clock = Rc::new(TestTicks(clock.clone()));

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("foo"), holder.callback());
    let total_time = TimeDelta::from_micros(11_000_000);
    clock.advance(total_time);
    drop(session);
    fixture.run_until_idle();

    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::DestroyedWhileWaitingForResponse as i64,
    );
    // Time histograms record milliseconds.
    assert_eq!(
        fixture.histograms.samples(
            "OptimizationGuide.ModelExecution.OnDeviceDestroyedWhileWaitingForResponseTime.Test"
        ),
        vec![total_time.in_millis()]
    );
}

#[test]
fn set_input_callback_destroys_session_service_disconnect() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    fixture.settings.append_hold.set(true);
    // The callback owns the session, and destroys it before it runs, as
    // `AIManager` does during the prefill of the input.
    let session = Rc::new(RefCell::new(Some(
        fixture.create_session(SessionConfigParams::default()),
    )));
    let result: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::default();
    let owner = session.clone();
    let sink = result.clone();
    session
        .borrow()
        .as_ref()
        .expect("the session is alive")
        .set_input(
            MultimodalMessage::from_initial_message(&user_input_request("foo")),
            Some(Box::new(move |value| {
                drop(owner.borrow_mut().take());
                *sink.borrow_mut() = Some(value);
            })),
        );
    fixture.run_until_idle();
    assert!(result.borrow().is_none());

    fixture.launcher.crash_service();
    fixture.run_until_idle();
    assert_eq!(*result.borrow(), Some(Err(OnDeviceError::GenericFailure)));
}

#[test]
fn base_model_completion_and_execute_result_histograms() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    // The base model is the one that the component key "gemma4_component" of the
    // model metadata names. The fixture has no broker, so the key is converted here.
    fixture
        .base_model
        .set(convert_component_key_to_enum(b"gemma4_component"));
    let session = fixture.create_session(SessionConfigParams::default());
    let holder = execute_example_page(&fixture, &session, "foo");
    assert_eq!(final_status_of(&holder), Some(true));

    expect_unique_sample(
        &fixture.histograms,
        "OptimizationGuide.ModelExecution.OnDeviceModelCompleted",
        OnDeviceBaseModel::Gemma4 as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        "OptimizationGuide.ModelExecution.OnDeviceModelCompleted.Test",
        OnDeviceBaseModel::Gemma4 as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::UsedOnDevice as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        "OptimizationGuide.ModelExecution.OnDeviceExecuteModelResult.Test.Gemma4",
        TelemetryResult::UsedOnDevice as i64,
    );
}

#[test]
fn unknown_base_model_emits_unknown_suffixed_execute_result() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    let holder = execute_example_page(&fixture, &session, "foo");
    assert_eq!(final_status_of(&holder), Some(true));

    expect_unique_sample(
        &fixture.histograms,
        "OptimizationGuide.ModelExecution.OnDeviceModelCompleted",
        OnDeviceBaseModel::Unknown as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        "OptimizationGuide.ModelExecution.OnDeviceModelCompleted.Test",
        OnDeviceBaseModel::Unknown as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::UsedOnDevice as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        "OptimizationGuide.ModelExecution.OnDeviceExecuteModelResult.Test.Unknown",
        TelemetryResult::UsedOnDevice as i64,
    );
}

/// `ExecuteModel(PageUrlRequest(input))` into a fresh holder, run to idle.
fn execute_example_page(
    fixture: &Fixture,
    session: &SessionImpl<FakeProto>,
    input: &str,
) -> ResponseHolder {
    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request(input), holder.callback());
    fixture.run_until_idle();
    holder
}

/// `GetFinalStatus()` of a holder whose run has already finished.
fn final_status_of(holder: &ResponseHolder) -> Option<bool> {
    holder.final_status()
}

#[test]
fn image_execution_success() {
    let fixture = Fixture::default();
    fixture.initialize(example_config(
        vec![template("%s", vec![one(media_arg(&[4, 4]))])],
        vec![template("%s", vec![one(media_arg(&[5, 4]))])],
    ));

    let mut request = example_request();
    request
        .edit()
        .get_mutable_message(4)
        .set_image(4, bitmap(1, 1));
    request
        .edit()
        .get_mutable_message(5)
        .set_image(4, bitmap(1, 1));

    {
        let session = fixture.create_session(SessionConfigParams {
            capabilities: Capabilities::from([CapabilityFlags::ImageInput]),
            ..Default::default()
        });
        session.set_input(request.clone_message(), None);
        let holder = execute_example(&fixture, &session);
        assert_eq!(final_status_of(&holder), Some(true));
        assert_eq!(
            holder.value().as_deref(),
            Some("<image> max:8192<image> max:1024")
        );
    }

    // A session without capabilities does not allow images.
    {
        let session = fixture.create_session(SessionConfigParams::default());
        session.set_input(request, None);
        let holder = execute_example(&fixture, &session);
        assert_eq!(final_status_of(&holder), Some(true));
        assert_eq!(
            holder.value().as_deref(),
            Some("<unsupported> max:8192<unsupported> max:1024")
        );
    }
}

#[test]
fn keep_input_on_extension() {
    let fixture = Fixture::default();
    fixture.initialize(example_config(
        vec![for_each_repeated(format_test_message())],
        vec![empty_substitution()],
    ));
    let session = fixture.create_session(SessionConfigParams {
        capabilities: Capabilities::from([
            CapabilityFlags::ImageInput,
            CapabilityFlags::AudioInput,
        ]),
        ..Default::default()
    });

    let mut request = example_request();
    add_string(&mut request, "v1");
    add_image(&mut request, bitmap(1, 1));
    add_audio(&mut request);
    session.set_input(request.clone_message(), None);
    add_string(&mut request, "v2");
    // Waiting for the outstanding calls lets the max tokens be updated.
    assert_eq!(
        set_input_of(&fixture, &session, request.clone_message()),
        Some(Ok(18))
    );
    add_string(&mut request, "v3");
    session.set_input(request.clone_message(), None);

    // A clone that extends from the original input.
    let extended_clone = session.clone_session();
    add_string(&mut request, "v4");
    extended_clone.set_input(request.clone_message(), None);

    // A clone that also alters the original request.
    let altered_clone = session.clone_session();
    request
        .edit()
        .mutable_repeated_field(6)
        .get(1)
        .set_image(4, bitmap(2, 2));
    altered_clone.set_input(request.clone_message(), None);

    // The altered clone resets and resends all of its input in one chunk.
    let altered = execute_example(&fixture, &altered_clone);
    assert_eq!(final_status_of(&altered), Some(true));
    assert_eq!(
        altered.value().as_deref(),
        Some("v1<image><audio>v2v3v4 max:8192")
    );

    // The clone that only extended sent its input in separate chunks.
    let extended = execute_example(&fixture, &extended_clone);
    assert_eq!(final_status_of(&extended), Some(true));
    assert_eq!(
        extended.value().as_deref(),
        Some("v1<image><audio> max:8192v2 max:8192v3 max:8174v4 max:8174")
    );

    // The original has its input in separate chunks too.
    let original = execute_example(&fixture, &session);
    assert_eq!(final_status_of(&original), Some(true));
    assert_eq!(
        original.value().as_deref(),
        Some("v1<image><audio> max:8192v2 max:8192v3 max:8174")
    );
}

#[test]
fn omit_empty_inputs() {
    // Avoid calling Append with empty inputs.
    let fixture = Fixture::default();
    fixture.initialize(example_config(
        vec![empty_substitution()],
        vec![empty_substitution()],
    ));
    let session = fixture.create_session(SessionConfigParams::default());
    session.set_input(example_request(), None);
    let holder = execute_example(&fixture, &session);
    assert_eq!(final_status_of(&holder), Some(true));
    // No context chunks appear in the output.
    assert_eq!(holder.value().as_deref(), Some(""));
}

/// A session that a test gives to a callback, which takes it out to destroy it.
type OwnedSession = Rc<RefCell<Option<SessionImpl<FakeProto>>>>;

/// Whether the final result of an execution completed, once it has run.
type Completed = Rc<RefCell<Option<bool>>>;

/// The callback of an execution that destroys its session before it returns,
/// as a caller that drops the session in the callback does.
fn execute_with_owner_dropping_callback(
    fixture: &Fixture,
    session: SessionImpl<FakeProto>,
) -> (OwnedSession, Completed) {
    let owner: OwnedSession = Rc::new(RefCell::new(Some(session)));
    let completed: Completed = Rc::default();
    let sink = completed.clone();
    let callback_owner = owner.clone();
    let session = owner.borrow();
    session
        .as_ref()
        .expect("the session is alive")
        .execute_model(
            &page_url_request("foo"),
            Rc::new(move |result| {
                // Partial responses also reach the callback; only the final one
                // destroys the session.
                if let Ok(response) = &result.response {
                    if !response.is_complete {
                        return;
                    }
                }
                drop(callback_owner.borrow_mut().take());
                *sink.borrow_mut() = Some(result.response.is_ok());
            }),
        );
    drop(session);
    fixture.run_until_idle();
    (owner, completed)
}

#[test]
fn owner_dropped_in_completion_callback() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    let (owner, completed) = execute_with_owner_dropping_callback(&fixture, session);
    assert!(owner.borrow().is_none());
    assert_eq!(*completed.borrow(), Some(true));
    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::UsedOnDevice as i64,
    );
}

#[test]
fn owner_dropped_in_cancel_callback() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    fixture
        .settings
        .execute_error
        .set(Some(GenerateError::kUnknown));
    let session = fixture.create_session(SessionConfigParams::default());
    let (owner, completed) = execute_with_owner_dropping_callback(&fixture, session);
    assert!(owner.borrow().is_none());
    assert_eq!(*completed.borrow(), Some(false));
    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::DisconnectAndCancel as i64,
    );
}

/// Delivers `reason` to the pending execution of `session`, as the disconnect
/// handler of its responder does. The mojo binding of `chromium-mojom` carries no
/// disconnect reason, so the test gives the reason to the execution directly.
fn disconnect_pending_execution(session: &SessionImpl<FakeProto>, reason: GenerateError) {
    // The handle is taken out of the cell first: the execution can run its
    // callback and its cleanup, which take the cell.
    let pending = session
        .on_device_execution
        .borrow()
        .as_ref()
        .map(OnDeviceExecution::clone_handle);
    pending
        .expect("an execution is pending")
        .on_responder_disconnect(reason);
}

#[test]
fn execution_disconnect_invalid_constraint() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    let response = ResponseHolder::default();
    session.execute_model(&page_url_request("foo"), response.callback());
    disconnect_pending_execution(&session, GenerateError::kInvalidConstraint);
    fixture.run_until_idle();
    assert_eq!(response.final_status(), Some(false));
    assert_eq!(response.error(), Some(OnDeviceError::InvalidRequest));
}

#[test]
fn execution_disconnect_context_window_exceeded() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    let response = ResponseHolder::default();
    session.execute_model(&page_url_request("foo"), response.callback());
    disconnect_pending_execution(&session, GenerateError::kContextWindowExceeded);
    fixture.run_until_idle();
    assert_eq!(response.final_status(), Some(false));
    assert_eq!(response.error(), Some(OnDeviceError::InvalidRequest));
}

/// A callback that starts a second execution, on the session that owns it, when
/// the first one completes. The second execution replaces the first in the
/// session before the first one runs its cleanup. The second execution must
/// still complete.
#[test]
fn execute_model_in_callback_keeps_the_new_execution() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let owner: Rc<RefCell<Option<SessionImpl<FakeProto>>>> = Rc::new(RefCell::new(Some(
        fixture.create_session(SessionConfigParams::default()),
    )));
    let first = ResponseHolder::default();
    let second = ResponseHolder::default();
    let first_callback = first.callback();
    let second_callback = second.callback();
    let callback_owner = owner.clone();
    let session = owner.borrow();
    session
        .as_ref()
        .expect("the session is alive")
        .execute_model(
            &page_url_request("foo"),
            Rc::new(move |result| {
                let is_final = match &result.response {
                    Ok(response) => response.is_complete,
                    Err(_) => true,
                };
                first_callback(result);
                if is_final {
                    if let Some(session) = callback_owner.borrow().as_ref() {
                        session.execute_model(&page_url_request("bar"), second_callback.clone());
                    }
                }
            }),
        );
    drop(session);
    fixture.run_until_idle();
    assert_eq!(first.final_status(), Some(true));
    assert_eq!(second.final_status(), Some(true));
}
