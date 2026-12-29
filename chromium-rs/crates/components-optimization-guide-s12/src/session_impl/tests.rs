// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`SessionImpl`], ported from `session_impl_unittest.cc`. They run
//! on the fixture of [`fixture`], which replaces the broker and the on-device
//! service of the C++ tests.

mod fixture;
mod ported;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    GenerateError, Priority,
};
use components_optimization_guide_s2::multimodal_message::MultimodalMessage;
use components_optimization_guide_s3::on_device_capability::{
    OnDeviceError, SamplingParams, SessionConfigParams, TokenLimits,
};
use components_optimization_guide_s5::model_execution::on_device_telemetry_logger::Result as TelemetryResult;

use super::*;
use crate::substitution::fake_proto::{FakeProto, Kind};
use chromium_base::time::TimeDelta;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::ResponseConstraint;
use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::OnDeviceModelExecutionFeatureConfig;
use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::ResponseConstraint_FormatOneof;
use components_optimization_guide_s2::on_device_features::to_model_execution_feature_proto;
use fixture::{
    page_url_request, simple_compose_config, simple_compose_config_for_testing, user_input_request,
    Fixture, ResponseHolder, FEATURE,
};
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;

/// The histogram of the results of `ExecuteModel()` for the test feature.
const EXECUTE_RESULT_HISTOGRAM: &str =
    "OptimizationGuide.ModelExecution.OnDeviceExecuteModelResult.Test";

/// The histogram of the results of `AddContext()` for the test feature.
const ADD_CONTEXT_HISTOGRAM: &str =
    "OptimizationGuide.ModelExecution.OnDeviceAddContextResult.Test";

/// `ExpectUniqueSample()`: the histogram has exactly one sample, `sample`,
/// recorded since the fixture was made.
fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64) {
    assert_eq!(histograms.samples(name), vec![sample], "histogram {name}");
}

/// Runs `Score()` and gives the score, or `None` if the callback did not run.
fn score_of(
    fixture: &Fixture,
    session: &SessionImpl<FakeProto>,
    text: &str,
) -> Option<Option<f32>> {
    let slot: Rc<Cell<Option<Option<f32>>>> = Rc::new(Cell::new(None));
    let sink = slot.clone();
    session.score(text, Box::new(move |score| sink.set(Some(score))));
    fixture.run_until_idle();
    slot.get()
}

/// `SetInput()` with `request`, and the result of its callback.
fn set_input_of(
    fixture: &Fixture,
    session: &SessionImpl<FakeProto>,
    request: MultimodalMessage<FakeProto, AudioBuffer>,
) -> Option<Result<usize, OnDeviceError>> {
    let slot: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::new(RefCell::new(None));
    let sink = slot.clone();
    session.set_input(
        request,
        Some(Box::new(move |result| *sink.borrow_mut() = Some(result))),
    );
    fixture.run_until_idle();
    let result = slot.borrow_mut().take();
    result
}

/// The final status of `holder` after the queue runs: `Some(true)` if it
/// completed, `Some(false)` if it failed, `None` if it has not finished.
fn final_status(fixture: &Fixture, holder: &ResponseHolder) -> Option<bool> {
    fixture.run_until_idle();
    holder.final_status()
}

/// A feature config with the token limits of the test.
fn config_with_limits(
    min_context: u32,
    max_context: u32,
    max_execute: u32,
    max_output: u32,
) -> chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::OnDeviceModelExecutionFeatureConfig{
    let mut config = simple_compose_config();
    let input = config.input_config.get_or_insert_with(Default::default);
    input.min_context_tokens = Some(min_context);
    input.max_context_tokens = Some(max_context);
    input.max_execute_tokens = Some(max_execute);
    config
        .output_config
        .get_or_insert_with(Default::default)
        .max_output_tokens = Some(max_output);
    config
}

/// A feature config with the sampling params of the feature.
fn config_with_sampling(
    top_k: u32,
    temperature: f32,
) -> chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::OnDeviceModelExecutionFeatureConfig{
    let mut config = simple_compose_config();
    config.sampling_params = Some(
        chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::SamplingParams {
            top_k: Some(top_k),
            temperature: Some(temperature),
            ..Default::default()
        },
    );
    config
}

#[test]
fn score_before_context() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    let score = score_of(&fixture, &session, "token");
    assert!(matches!(score, Some(Some(_))));
}

#[test]
fn score_present_after_context() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    session.add_context(&user_input_request("foo"));

    assert_eq!(score_of(&fixture, &session, "token"), Some(Some(0.5)));
}

#[test]
fn score_after_execute() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    session.add_context(&user_input_request("foo"));
    session.execute_model(
        &page_url_request("bar"),
        ResponseHolder::default().callback(),
    );

    let score = score_of(&fixture, &session, "token");
    assert!(matches!(score, Some(Some(_))));
}

#[test]
fn token_limits() {
    let fixture = Fixture::default();
    fixture.initialize(config_with_limits(5, 5, 3, 1));
    let session = fixture.create_session(SessionConfigParams::default());

    let limits: TokenLimits = session.get_token_limits();
    assert_eq!(limits.max_tokens, 10240);
    assert_eq!(limits.min_context_tokens, 5);
    assert_eq!(limits.max_context_tokens, 5);
    assert_eq!(limits.max_execute_tokens, 3);
    assert_eq!(limits.max_output_tokens, 1);
}

#[test]
fn token_limits_capped() {
    let fixture = Fixture::default();
    fixture.initialize(config_with_limits(100000, 100000, 100000, 100000));
    let session = fixture.create_session(SessionConfigParams::default());

    let limits = session.get_token_limits();
    assert_eq!(limits.max_tokens, 10240);
    assert_eq!(limits.min_context_tokens, 10240);
    assert_eq!(limits.max_context_tokens, 10240);
    assert_eq!(limits.max_execute_tokens, 10240);
    assert_eq!(limits.max_output_tokens, 10240);
}

#[test]
fn execution_disconnect_unknown() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    fixture
        .settings
        .execute_error
        .set(Some(GenerateError::kUnknown));

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("foo"), holder.callback());

    assert_eq!(final_status(&fixture, &holder), Some(false));
    assert_eq!(holder.error(), Some(OnDeviceError::Cancelled));
}

#[test]
fn cancels_execute_on_execute() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    let resp1 = ResponseHolder::default();
    let resp2 = ResponseHolder::default();
    session.execute_model(&page_url_request("foo"), resp1.callback());
    session.execute_model(&page_url_request("bar"), resp2.callback());

    assert_eq!(final_status(&fixture, &resp1), Some(false));
    assert_eq!(final_status(&fixture, &resp2), Some(true));
    assert_eq!(resp1.error(), Some(OnDeviceError::Cancelled));
    assert_eq!(resp2.value().as_deref(), Some("execute:bar max:1024"));
}

#[test]
fn add_context_and_clone() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    session.add_context(&user_input_request("foo"));
    let clone = session.clone_session();

    // The cloned session can execute.
    let response = fixture.get_response(&clone, "bar");
    assert_eq!(response, "ctx:foo max:8192execute:foobar max:1024");

    // The original session can also execute.
    let response = fixture.get_response(&session, "blah");
    assert_eq!(response, "ctx:foo max:8192execute:fooblah max:1024");
}

#[test]
fn clone_before_add_context() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    // The clone happens before the context is added to the parent session.
    let clone = session.clone_session();
    session.add_context(&user_input_request("foo"));

    // The cloned session executes without the context.
    assert_eq!(fixture.get_response(&clone, "bar"), "execute:bar max:1024");

    // The original session executes with the context.
    assert_eq!(
        fixture.get_response(&session, "blah"),
        "ctx:foo max:8192execute:fooblah max:1024"
    );
}

#[test]
fn cancel_add_context_and_clone() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    session.add_context(&user_input_request("foo"));
    let clone = session.clone_session();
    // Deleting the parent session cancels the context chunk.
    drop(session);

    assert_eq!(
        fixture.get_response(&clone, "bar"),
        "execute:foobar max:1024"
    );
}

#[test]
fn add_context_multiple_sessions() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session1 = fixture.create_session(SessionConfigParams::default());
    session1.add_context(&user_input_request("foo"));
    fixture.run_until_idle();

    // Start another session.
    let session2 = fixture.create_session(SessionConfigParams::default());
    session2.add_context(&user_input_request("bar"));
    fixture.run_until_idle();

    let holder = ResponseHolder::default();
    session2.execute_model(&page_url_request("2"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));
    assert_eq!(
        holder.value().as_deref(),
        Some("ctx:bar max:8192execute:bar2 max:1024")
    );

    let response2 = ResponseHolder::default();
    session1.execute_model(&page_url_request("1"), response2.callback());
    assert_eq!(final_status(&fixture, &response2), Some(true));
    assert_eq!(
        response2.value().as_deref(),
        Some("ctx:foo max:8192execute:foo1 max:1024")
    );
}

#[test]
fn score_after_clone() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    session.add_context(&user_input_request("foo"));

    let clone = session.clone_session();
    assert_eq!(score_of(&fixture, &clone, "token"), Some(Some(0.5)));
}

#[test]
fn clone_add_context_disconnect_execute() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    session.add_context(&user_input_request("foo"));
    let clone = session.clone_session();
    fixture.run_until_idle();

    // Launch the service again, which triggers disconnect.
    fixture.launcher.crash_service();
    fixture.run_until_idle();

    let response = fixture.get_response(&clone, "bar");
    assert_eq!(response, "ctx:foo max:8192execute:foobar max:1024");
}

#[test]
fn add_context_disconnect_execute() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    session.add_context(&user_input_request("foo"));
    fixture.run_until_idle();

    // Launch the service again, which triggers disconnect.
    fixture.launcher.crash_service();
    fixture.run_until_idle();

    // Send some text, ensuring the context is received.
    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("baz"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));
    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::UsedOnDevice as i64,
    );
    assert_eq!(
        holder.value().as_deref(),
        Some("ctx:foo max:8192execute:foobaz max:1024")
    );
}

#[test]
fn add_context_execute_disconnect() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    session.add_context(&user_input_request("foo"));
    fixture.run_until_idle();

    // Send the text. It does not get through, because the service is killed.
    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("bar"), holder.callback());
    fixture.launcher.crash_service();
    fixture.run_until_idle();

    assert_eq!(holder.value(), None);
}

#[test]
fn priority() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    assert_eq!(
        fixture.get_response(&session, "foo"),
        "execute:foo max:1024"
    );

    session.set_priority(Priority::kBackground);
    assert_eq!(
        fixture.get_response(&session, "foo"),
        "Priority: backgroundexecute:foo max:1024"
    );
    assert_eq!(
        fixture.get_response(&session, "foo"),
        "Priority: backgroundexecute:foo max:1024"
    );

    session.set_priority(Priority::kForeground);
    assert_eq!(
        fixture.get_response(&session, "foo"),
        "execute:foo max:1024"
    );
}

#[test]
fn priority_clone() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    assert_eq!(
        fixture.get_response(&session, "foo"),
        "execute:foo max:1024"
    );

    session.set_priority(Priority::kBackground);
    assert_eq!(
        fixture.get_response(&session, "foo"),
        "Priority: backgroundexecute:foo max:1024"
    );

    let clone = session.clone_session();
    assert_eq!(
        fixture.get_response(&clone, "foo"),
        "Priority: backgroundexecute:foo max:1024"
    );
    assert_eq!(
        fixture.get_response(&clone, "foo"),
        "Priority: backgroundexecute:foo max:1024"
    );
}

#[test]
fn set_input_callback() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    let result = set_input_of(
        &fixture,
        &session,
        MultimodalMessage::from_initial_message(&user_input_request("foo")),
    );
    assert_eq!(result, Some(Ok("ctx:foo".len())));

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("bar"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));
    assert_eq!(
        holder.value().as_deref(),
        Some("ctx:foo max:8192execute:foobar max:1024")
    );
}

#[test]
fn set_input_callback_cancelled() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    let first: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::new(RefCell::new(None));
    let second: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::new(RefCell::new(None));
    let request = MultimodalMessage::from_initial_message(&user_input_request("foo"));
    let first_sink = first.clone();
    session.set_input(
        request.clone_message(),
        Some(Box::new(move |result| {
            *first_sink.borrow_mut() = Some(result)
        })),
    );
    let second_sink = second.clone();
    session.set_input(
        request,
        Some(Box::new(move |result| {
            *second_sink.borrow_mut() = Some(result)
        })),
    );
    fixture.run_until_idle();

    // The first request is cancelled, and the second completes.
    assert_eq!(*first.borrow(), Some(Err(OnDeviceError::Cancelled)));
    assert_eq!(*second.borrow(), Some(Ok("ctx:foo".len())));
}

#[test]
fn uses_session_top_k_and_temperature() {
    // The session sampling params take precedence over the feature ones.
    let fixture = Fixture::default();
    fixture.initialize(config_with_sampling(4, 1.5));
    let expected = SamplingParams {
        top_k: 3,
        temperature: 2.0,
    };
    let session = fixture.create_session(SessionConfigParams {
        sampling_params: Some(expected),
        capabilities: Default::default(),
    });

    let sampling = session.get_sampling_params();
    assert_eq!(sampling.top_k, expected.top_k);
    assert_eq!(sampling.temperature, expected.temperature);

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("foo"), holder.callback());
    fixture.run_until_idle();
    assert_eq!(
        holder.value().as_deref(),
        Some("execute:foo max:1024TopK: 3, Temp: 2")
    );
    assert_eq!(
        holder.partials(),
        vec!["execute:foo max:1024", "TopK: 3, Temp: 2"]
    );
}

#[test]
fn clone_uses_session_top_k_and_temperature() {
    let fixture = Fixture::default();
    fixture.initialize(config_with_sampling(4, 1.5));
    let expected = SamplingParams {
        top_k: 3,
        temperature: 2.0,
    };
    let session = fixture.create_session(SessionConfigParams {
        sampling_params: Some(expected),
        capabilities: Default::default(),
    });
    let clone = session.clone_session();

    let sampling = clone.get_sampling_params();
    assert_eq!(sampling.top_k, expected.top_k);
    assert_eq!(sampling.temperature, expected.temperature);

    let holder = ResponseHolder::default();
    clone.execute_model(&page_url_request("foo"), holder.callback());
    fixture.run_until_idle();
    assert_eq!(
        holder.value().as_deref(),
        Some("execute:foo max:1024TopK: 3, Temp: 2")
    );
    assert_eq!(
        holder.partials(),
        vec!["execute:foo max:1024", "TopK: 3, Temp: 2"]
    );
}

#[test]
fn set_input_callback_error() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    let request = MultimodalMessage::from_initial_message(&FakeProto::new(Kind::ExampleRequest));
    let result = set_input_of(&fixture, &session, request);
    assert_eq!(result, Some(Err(OnDeviceError::InvalidRequest)));
}

#[test]
fn set_input_callback_destroys_session_invalid_request() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = Rc::new(fixture.create_session(SessionConfigParams::default()));

    let owned = session.clone();
    let result: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    let histograms = fixture.histograms.clone();
    session.set_input(
        MultimodalMessage::from_initial_message(&FakeProto::new(Kind::ExampleRequest)),
        Some(Box::new(move |value| {
            drop(owned);
            *sink.borrow_mut() = Some(value);
            // The result is recorded before the callback runs.
            assert_eq!(
                histograms.samples(ADD_CONTEXT_HISTOGRAM),
                vec![AddContextResult::FailedConstructingInput as i64]
            );
        })),
    );
    assert_eq!(*result.borrow(), None);
    drop(session);
    fixture.run_until_idle();

    assert_eq!(*result.borrow(), Some(Err(OnDeviceError::InvalidRequest)));
}

#[test]
fn set_input_callback_destroys_session_empty_input_context() {
    let fixture = Fixture::default();
    let mut config = simple_compose_config_for_testing();
    if let Some(input) = config.input_config.as_mut() {
        input.input_context_substitutions.clear();
    }
    fixture.initialize(config);

    // Connected session: the prefix update has no pieces.
    {
        let session = Rc::new(fixture.create_session(SessionConfigParams::default()));
        let owned = session.clone();
        let result: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        session.set_input(
            MultimodalMessage::from_initial_message(&page_url_request("foo")),
            Some(Box::new(move |value| {
                drop(owned);
                *sink.borrow_mut() = Some(value);
            })),
        );
        assert_eq!(*result.borrow(), None);
        drop(session);
        fixture.run_until_idle();
        assert_eq!(*result.borrow(), Some(Ok(0)));
    }

    // Reconnecting session: the session starts again with no pieces.
    {
        let session = Rc::new(fixture.create_session(SessionConfigParams::default()));
        fixture.launcher.crash_service();
        fixture.queue.fast_forward_by(TimeDelta::from_millis(1));
        let owned = session.clone();
        let result: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        session.set_input(
            MultimodalMessage::from_initial_message(&page_url_request("foo")),
            Some(Box::new(move |value| {
                drop(owned);
                *sink.borrow_mut() = Some(value);
            })),
        );
        assert_eq!(*result.borrow(), None);
        drop(session);
        fixture.run_until_idle();
        assert_eq!(*result.borrow(), Some(Ok(0)));
    }
}

#[test]
fn add_context_invalid_config() {
    let fixture = Fixture::default();
    fixture.initialize(OnDeviceModelExecutionFeatureConfig {
        feature: Some(to_model_execution_feature_proto(FEATURE)),
        ..Default::default()
    });
    let session = fixture.create_session(SessionConfigParams::default());

    session.add_context(&user_input_request("foo"));
    expect_unique_sample(
        &fixture.histograms,
        ADD_CONTEXT_HISTOGRAM,
        AddContextResult::FailedConstructingInput as i64,
    );
    fixture.run_until_idle();

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("2"), holder.callback());
    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::OnDeviceNotUsed as i64,
    );
    assert_eq!(final_status(&fixture, &holder), Some(false));
}

#[test]
fn execute_invalid_config() {
    let fixture = Fixture::default();
    fixture.initialize(OnDeviceModelExecutionFeatureConfig {
        feature: Some(to_model_execution_feature_proto(FEATURE)),
        ..Default::default()
    });
    let session = fixture.create_session(SessionConfigParams::default());

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("2"), holder.callback());
    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::FailedConstructingMessage as i64,
    );
    assert_eq!(final_status(&fixture, &holder), Some(false));
}

#[test]
fn fails_on_gpu_blocked_service() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    fixture.settings.gpu_blocked.set(true);
    let session = fixture.create_session(SessionConfigParams::default());

    // Wait for the service to launch, and be shut down.
    fixture.run_until_idle();
    fixture.launcher.clear_did_launch();

    // Adding context does not launch the service again.
    session.add_context(&user_input_request("baz"));
    expect_unique_sample(
        &fixture.histograms,
        ADD_CONTEXT_HISTOGRAM,
        AddContextResult::UsingServer as i64,
    );

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("2"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(false));
    assert!(!fixture.launcher.did_launch());
}

#[test]
fn set_input_callback_destroys_session_using_server() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    fixture.settings.gpu_blocked.set(true);
    let session = Rc::new(fixture.create_session(SessionConfigParams::default()));
    fixture.run_until_idle();
    assert!(!session.should_use_on_device_model());

    let owned = session.clone();
    let result: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    session.set_input(
        MultimodalMessage::from_initial_message(&user_input_request("foo")),
        Some(Box::new(move |value| {
            drop(owned);
            *sink.borrow_mut() = Some(value);
        })),
    );
    assert_eq!(*result.borrow(), None);
    drop(session);
    fixture.run_until_idle();

    expect_unique_sample(
        &fixture.histograms,
        ADD_CONTEXT_HISTOGRAM,
        AddContextResult::UsingServer as i64,
    );
    assert_eq!(*result.borrow(), Some(Err(OnDeviceError::Cancelled)));
}

#[test]
fn set_input_callback_dropped_unrun_gets_cancelled() {
    let seen: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::new(RefCell::new(None));
    let sink = seen.clone();
    let wrapped =
        wrap_set_input_callback(Box::new(move |result| *sink.borrow_mut() = Some(result)));
    drop(wrapped);
    assert_eq!(*seen.borrow(), Some(Err(OnDeviceError::Cancelled)));
}

#[test]
fn set_input_callback_called_gets_its_value() {
    let seen: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::new(RefCell::new(None));
    let sink = seen.clone();
    let wrapped =
        wrap_set_input_callback(Box::new(move |result| *sink.borrow_mut() = Some(result)));
    wrapped(Ok(7));
    assert_eq!(*seen.borrow(), Some(Ok(7)));
}

#[test]
fn returns_error_on_service_disconnect() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    fixture.run_until_idle();

    fixture.launcher.crash_service();
    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("foo"), holder.callback());
    fixture.run_until_idle();

    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::DisconnectAndCancel as i64,
    );
    assert_eq!(holder.error(), Some(OnDeviceError::Cancelled));
}

#[test]
fn fail_on_disconnect_while_waiting_for_execute() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    fixture.run_until_idle();
    fixture.launcher.crash_service();

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("foo"), holder.callback());
    fixture.run_until_idle();

    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::DisconnectAndCancel as i64,
    );
    assert_eq!(final_status(&fixture, &holder), Some(false));
}

#[test]
fn cancels_execute_on_add_context() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());
    fixture.run_until_idle();

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("foo"), holder.callback());
    session.add_context(&user_input_request("bar"));
    expect_unique_sample(
        &fixture.histograms,
        EXECUTE_RESULT_HISTOGRAM,
        TelemetryResult::Cancelled as i64,
    );
    fixture.run_until_idle();

    assert!(holder.error().is_some());
    assert_eq!(holder.error(), Some(OnDeviceError::Cancelled));
}

#[test]
fn withholds_trailing_newlines_across_responses() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    *fixture.settings.execute_result.borrow_mut() = [
        "some text",
        " texts with newlines\n\n",
        "\n",
        "\n\n",
        "\n",
        "\n",
        "\n no trailing newline",
        "\n more trailing newlines\n\n",
        "\n\n",
        "\n",
        "",
    ]
    .map(String::from)
    .to_vec();
    let session = fixture.create_session(SessionConfigParams::default());

    let holder = ResponseHolder::default();
    session.execute_model(&user_input_request("foo"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));
    let partials = [
        "some text",
        " texts with newlines",
        "\n\n\n\n\n\n\n\n no trailing newline",
        "\n more trailing newlines",
    ];
    assert_eq!(holder.value(), Some(partials.concat()));
    assert_eq!(holder.partials(), partials.map(String::from).to_vec());
}

#[test]
fn withholds_trailing_newlines_no_trailing_newlines() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    *fixture.settings.execute_result.borrow_mut() = [
        "some text",
        " texts with newlines\n",
        "\n",
        "\n\n",
        "\n",
        "\n",
        "\n no trailing newline",
    ]
    .map(String::from)
    .to_vec();
    let session = fixture.create_session(SessionConfigParams::default());

    let holder = ResponseHolder::default();
    session.execute_model(&user_input_request("foo"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));
    let partials = [
        "some text",
        " texts with newlines",
        "\n\n\n\n\n\n\n no trailing newline",
    ];
    assert_eq!(holder.value(), Some(partials.concat()));
    assert_eq!(holder.partials(), partials.map(String::from).to_vec());
}

#[test]
fn token_counts() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("foo"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));
    assert_eq!(holder.value().as_deref(), Some("execute:foo max:1024"));
    assert_eq!(holder.input_token_count(), "execute:foo".len());
    // +1 accounts for the terminating end-of-turn token.
    assert_eq!(
        holder.output_token_count(),
        "execute:foo max:1024".len() + 1
    );
}

#[test]
fn input_size_in_tokens_empty_input_skips_service() {
    let fixture = Fixture::default();
    let mut config = simple_compose_config_for_testing_with_no_substitutions();
    config.input_config.get_or_insert_with(Default::default);
    fixture.initialize(config);
    // The fake service reports this size for any call. An empty combined input
    // gives 0 without calling the service.
    fixture.settings.size_in_tokens.set(100);
    let session = fixture.create_session(SessionConfigParams::default());

    let request = user_input_request("foo");
    let size = size_in_tokens_of(&fixture, &session, &request);
    assert_eq!(size, Some(Some(0)));
}

#[test]
fn input_size_in_tokens_with_empty_input_context() {
    let fixture = Fixture::default();
    let mut config = simple_compose_config_for_testing();
    if let Some(input) = config.input_config.as_mut() {
        input.input_context_substitutions.clear();
    }
    fixture.initialize(config);
    let session = fixture.create_session(SessionConfigParams::default());

    let request = page_url_request("foo");
    let size = size_in_tokens_of(&fixture, &session, &request);
    assert_eq!(size, Some(Some("execute:foo".len() as u32)));
}

#[test]
fn input_size_in_tokens_counts_context_and_execution_in_single_call() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    let request = user_input_request("foo");
    let combined = size_in_tokens_of(&fixture, &session, &request);
    assert_eq!(
        combined,
        Some(Some(("ctx:foo".len() + "execute:foo".len()) as u32))
    );

    // With a fixed size per call, one call gives 100 rather than 200.
    fixture.settings.size_in_tokens.set(100);
    let single_call = size_in_tokens_of(&fixture, &session, &request);
    assert_eq!(single_call, Some(Some(100)));
}

#[test]
fn set_input_callback_destroys_session() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = Rc::new(fixture.create_session(SessionConfigParams::default()));

    // The callback owns the session, which is destroyed before the callback runs.
    let owned = session.clone();
    let result: Rc<RefCell<Option<Result<usize, OnDeviceError>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    session.set_input(
        MultimodalMessage::from_initial_message(&user_input_request("foo")),
        Some(Box::new(move |value| {
            drop(owned);
            *sink.borrow_mut() = Some(value);
        })),
    );
    drop(session);
    fixture.run_until_idle();

    assert_eq!(*result.borrow(), Some(Ok("ctx:foo".len())));
}

#[test]
fn response_constraint_on_execute() {
    let fixture = Fixture::default();
    fixture.initialize_default();
    let session = fixture.create_session(SessionConfigParams::default());

    let holder = ResponseHolder::default();
    session.execute_model_with_response_constraint(
        &page_url_request("input"),
        Some(ResponseConstraint::Regex("[A-Z]*".to_string())),
        holder.callback(),
    );
    assert_eq!(final_status(&fixture, &holder), Some(true));
    assert_eq!(
        holder.value().as_deref(),
        Some("Hint: constrained_decoding Constraint: regex [A-Z]*execute:input max:1024")
    );
}

#[test]
fn response_constraint_config_json() {
    let fixture = Fixture::default();
    let mut config = simple_compose_config_for_testing();
    config
        .output_config
        .get_or_insert_with(Default::default)
        .response_constraint = Some(
        chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::ResponseConstraint {
            format: Some(ResponseConstraint_FormatOneof::JsonSchema(
                "{ type: \"object\"}".to_string(),
            )),
            ..Default::default()
        },
    );
    fixture.initialize(config);
    let session = fixture.create_session(SessionConfigParams::default());

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("input"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));
    assert_eq!(
        holder.value().as_deref(),
        Some(
            "Hint: constrained_decoding Constraint: json { type: \"object\"}execute:input max:1024"
        )
    );
}

#[test]
fn response_constraint_config_regex() {
    let fixture = Fixture::default();
    let mut config = simple_compose_config_for_testing();
    config
        .output_config
        .get_or_insert_with(Default::default)
        .response_constraint = Some(
        chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::ResponseConstraint {
            format: Some(ResponseConstraint_FormatOneof::Regex("[A-Z]*".to_string())),
            ..Default::default()
        },
    );
    fixture.initialize(config);
    let session = fixture.create_session(SessionConfigParams::default());

    let holder = ResponseHolder::default();
    session.execute_model(&page_url_request("input"), holder.callback());
    assert_eq!(final_status(&fixture, &holder), Some(true));
    assert_eq!(
        holder.value().as_deref(),
        Some("Hint: constrained_decoding Constraint: regex [A-Z]*execute:input max:1024")
    );
}

/// `GetInputSizeInTokens()` of `request`, and the size it gives.
fn size_in_tokens_of(
    fixture: &Fixture,
    session: &SessionImpl<FakeProto>,
    request: &FakeProto,
) -> Option<Option<u32>> {
    let slot: Rc<Cell<Option<Option<u32>>>> = Rc::new(Cell::new(None));
    let sink = slot.clone();
    let message = MultimodalMessage::from_initial_message(request);
    session.get_input_size_in_tokens(message.read(), Box::new(move |size| sink.set(Some(size))));
    fixture.run_until_idle();
    slot.get()
}

/// The compose config for testing, with no input substitutions.
fn simple_compose_config_for_testing_with_no_substitutions(
) -> chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::OnDeviceModelExecutionFeatureConfig{
    let mut config = simple_compose_config_for_testing();
    if let Some(input) = config.input_config.as_mut() {
        input.input_context_substitutions.clear();
        input.execute_substitutions.clear();
    }
    config
}
