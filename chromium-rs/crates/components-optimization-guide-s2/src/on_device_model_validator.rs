// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_model_validator.h`
//! and `on_device_model_validator.cc`.
//!
//! The C++ `base::FeatureList` is global. Here each feature function takes the
//! [`FeatureList`] to read, and the caller decides which one.
//!
//! The mojo pipes are taken as traits. [`ValidationSession`] is the
//! `on_device_model::mojom::Session` calls that the validator makes, and the
//! caller delivers the `StreamingResponder` events and the pipe disconnects to
//! [`OnDeviceModelValidator`] as they arrive.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;
use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::{
    OnDeviceModelValidationConfig, ValidationPrompt,
};

/// `OnDeviceModelValidationResult`: the result of validating an on-device
/// model. The values are persisted to the `optimization/enums.xml` histogram,
/// so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OnDeviceModelValidationResult {
    /// Unknown.
    Unknown = 0,
    /// The validation is currently running or was interrupted.
    Pending = 1,
    /// The validation test succeeded.
    Success = 2,
    /// The validation test produced non-matching output.
    NonMatchingOutput = 3,
    /// The service crashed while running the validation test.
    ServiceCrash = 4,
    /// The validation test was interrupted by another session.
    Interrupted = 5,
}

impl OnDeviceModelValidationResult {
    /// `kMaxValue`: the last value of the enum.
    pub const MAX_VALUE: Self = Self::Interrupted;

    /// The value that the histogram records for this result.
    pub fn as_sample(self) -> i64 {
        i64::from(self as i32)
    }
}

/// `kOnDeviceModelValidation`: enabled by default.
pub const ON_DEVICE_MODEL_VALIDATION: Feature = Feature {
    name: "OnDeviceModelValidation",
    enabled_by_default: true,
};

/// `IsOnDeviceModelValidationEnabled`: whether the on-device model is
/// validated when it is updated, using prompts with an expected output.
pub fn is_on_device_model_validation_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ON_DEVICE_MODEL_VALIDATION)
}

/// `ShouldOnDeviceModelBlockOnValidationFailure`: whether on-device sessions
/// are blocked when validation fails. Default `false`.
pub fn should_on_device_model_block_on_validation_failure(features: &FeatureList) -> bool {
    FeatureParam {
        feature: &ON_DEVICE_MODEL_VALIDATION,
        name: "on_device_model_block_on_validation_failure",
        default: false,
    }
    .get(features)
}

/// `ShouldOnDeviceModelClearValidationOnVersionChange`: whether the validation
/// result of a model is cleared when Chrome's version changes. Default
/// `false`.
pub fn should_on_device_model_clear_validation_on_version_change(features: &FeatureList) -> bool {
    FeatureParam {
        feature: &ON_DEVICE_MODEL_VALIDATION,
        name: "on_device_model_clear_validation_on_version_change",
        default: false,
    }
    .get(features)
}

/// `GetOnDeviceModelValidationDelay`: the delay from when a new model is
/// received, or from startup if validation has not completed, until the
/// validation runs. Default 30 seconds.
pub fn get_on_device_model_validation_delay(features: &FeatureList) -> TimeDelta {
    FeatureParam {
        feature: &ON_DEVICE_MODEL_VALIDATION,
        name: "on_device_model_validation_delay",
        default: TimeDelta::from_secs(30),
    }
    .get(features)
}

/// `GetOnDeviceModelValidationAttemptCount`: the maximum number of attempts at
/// model validation. Default 3.
pub fn get_on_device_model_validation_attempt_count(features: &FeatureList) -> i32 {
    FeatureParam {
        feature: &ON_DEVICE_MODEL_VALIDATION,
        name: "on_device_model_validation_attempt_count",
        default: 3,
    }
    .get(features)
}

/// The calls that the validator makes on an `on_device_model::mojom::Session`
/// pipe. The caller implements it over the pipe. The responses come back
/// through the `on_*` methods of [`OnDeviceModelValidator`], in the order that
/// the `StreamingResponder` pipe delivers them.
pub trait ValidationSession {
    /// `Session::Clone`: a new session with the same context.
    fn clone_session(&mut self) -> Box<dyn ValidationSession>;

    /// `Session::Append` with one text piece.
    fn append_text(&mut self, text: &str);

    /// `Session::Generate` with `max_output_tokens`. The responses go to the
    /// validator that started the generation.
    fn generate(&mut self, max_output_tokens: u32);
}

/// The callback that gets the result of a validation, as
/// `base::OnceCallback<void(OnDeviceModelValidationResult)>`.
pub type FinishCallback = Box<dyn FnOnce(OnDeviceModelValidationResult)>;

/// `OnDeviceModelValidator`: runs the validation prompts of a new model, one
/// after another, and reports one [`OnDeviceModelValidationResult`].
///
/// The caller must deliver the events of the current responder only, as the
/// pipe does. After the result, the validator ignores all events.
pub struct OnDeviceModelValidator {
    current_response: String,
    index: usize,
    validation_config: OnDeviceModelValidationConfig,
    session: Option<Box<dyn ValidationSession>>,
    active_session: Option<Box<dyn ValidationSession>>,
    finish_callback: Option<FinishCallback>,
}

impl OnDeviceModelValidator {
    /// The constructor. It starts the first prompt, so the callback can run
    /// before this returns, as in C++.
    pub fn new(
        validation_config: &OnDeviceModelValidationConfig,
        callback: FinishCallback,
        session: Box<dyn ValidationSession>,
    ) -> Self {
        let mut validator = Self {
            current_response: String::new(),
            index: 0,
            validation_config: validation_config.clone(),
            session: Some(session),
            active_session: None,
            finish_callback: Some(callback),
        };
        validator.validate_next_prompt();
        validator
    }

    /// `ValidateNextPrompt`: starts the prompt at `index`, or finishes with
    /// `Success` when there are no prompts left.
    fn validate_next_prompt(&mut self) {
        let Some(prompt) = self.current_prompt() else {
            self.finish_validation(OnDeviceModelValidationResult::Success);
            return;
        };
        let prompt_text = prompt.prompt().to_string();

        self.active_session = None;
        self.current_response.clear();
        // `session` is only dropped by `finish_validation`, so it is set here.
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let mut active = session.clone_session();
        active.append_text(&prompt_text);
        // Avoid bad responses spamming output and taking too long.
        active.generate(64);
        self.active_session = Some(active);
    }

    /// `StreamingResponder::OnResponse`: adds the text of a chunk.
    pub fn on_response(&mut self, text: &str) {
        if self.is_finished() {
            return;
        }
        self.current_response.push_str(text);
    }

    /// `StreamingResponder::OnComplete`: checks the response against the
    /// expected output, ignoring ASCII case, then runs the next prompt.
    pub fn on_complete(&mut self) {
        if self.is_finished() {
            return;
        }
        // A response only comes for the prompt at `index`, so it exists.
        let Some(prompt) = self.current_prompt() else {
            return;
        };
        let expected = prompt.expected_output().to_ascii_lowercase();
        let response = self.current_response.to_ascii_lowercase();
        if !response.contains(expected.as_str()) {
            self.finish_validation(OnDeviceModelValidationResult::NonMatchingOutput);
            return;
        }

        self.index += 1;
        self.validate_next_prompt();
    }

    /// `StreamingResponder::OnToolCalls`: validation prompts declare no tools,
    /// so any tool call means the model behaves unexpectedly.
    pub fn on_tool_calls(&mut self) {
        if self.is_finished() {
            return;
        }
        self.finish_validation(OnDeviceModelValidationResult::NonMatchingOutput);
    }

    /// The `StreamingResponder` pipe disconnected: the service crashed.
    pub fn on_responder_disconnect(&mut self, _custom_reason: u32, _description: &str) {
        if self.is_finished() {
            return;
        }
        self.finish_validation(OnDeviceModelValidationResult::ServiceCrash);
    }

    /// A `Session` pipe disconnected. Both the session and the active session
    /// report a crash this way in C++.
    pub fn on_session_disconnect(&mut self) {
        if self.is_finished() {
            return;
        }
        self.finish_validation(OnDeviceModelValidationResult::ServiceCrash);
    }

    /// `FinishValidation`: drops both sessions, then gives the result.
    fn finish_validation(&mut self, result: OnDeviceModelValidationResult) {
        self.active_session = None;
        self.session = None;
        if let Some(callback) = self.finish_callback.take() {
            callback(result);
        }
    }

    /// The prompt at `index`, or `None` when all prompts have run.
    fn current_prompt(&self) -> Option<&ValidationPrompt> {
        self.validation_config.validation_prompts.get(self.index)
    }

    fn is_finished(&self) -> bool {
        self.finish_callback.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_result_values_are_persisted() {
        assert_eq!(0, OnDeviceModelValidationResult::Unknown.as_sample());
        assert_eq!(1, OnDeviceModelValidationResult::Pending.as_sample());
        assert_eq!(2, OnDeviceModelValidationResult::Success.as_sample());
        assert_eq!(
            3,
            OnDeviceModelValidationResult::NonMatchingOutput.as_sample()
        );
        assert_eq!(4, OnDeviceModelValidationResult::ServiceCrash.as_sample());
        assert_eq!(5, OnDeviceModelValidationResult::Interrupted.as_sample());
        assert_eq!(
            OnDeviceModelValidationResult::Interrupted,
            OnDeviceModelValidationResult::MAX_VALUE
        );
    }

    #[test]
    fn defaults_when_feature_is_not_overridden() {
        let features = FeatureList::default();
        assert!(is_on_device_model_validation_enabled(&features));
        assert!(!should_on_device_model_block_on_validation_failure(
            &features
        ));
        assert!(!should_on_device_model_clear_validation_on_version_change(
            &features
        ));
        assert_eq!(
            TimeDelta::from_secs(30),
            get_on_device_model_validation_delay(&features)
        );
        assert_eq!(3, get_on_device_model_validation_attempt_count(&features));
    }

    #[test]
    fn disabled_feature_and_params() {
        let mut features = FeatureList::default();
        features.set_enabled(&ON_DEVICE_MODEL_VALIDATION, false);
        assert!(!is_on_device_model_validation_enabled(&features));
        features.set_enabled(&ON_DEVICE_MODEL_VALIDATION, true);
        features.set_param(
            &ON_DEVICE_MODEL_VALIDATION,
            "on_device_model_validation_attempt_count",
            "5",
        );
        assert_eq!(5, get_on_device_model_validation_attempt_count(&features));
        features.set_param(
            &ON_DEVICE_MODEL_VALIDATION,
            "on_device_model_validation_attempt_count",
            "x",
        );
        assert_eq!(3, get_on_device_model_validation_attempt_count(&features));
    }
}

/// The tests of `on_device_model_validator_unittest.cc`. The C++ tests run
/// against the fake on-device service. Here a scripted fake of the session
/// pipes stands in for it: a session echoes its appended text as the response,
/// unless the test sets the output, as the C++ fake does.
#[cfg(test)]
mod validator_tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    /// An event that the fake pipes deliver to the validator, in order.
    #[derive(Debug, PartialEq)]
    enum Event {
        Response(String),
        Complete,
        ToolCalls,
        ResponderDisconnect(u32, String),
        SessionDisconnect,
    }

    /// The fake service: its settings, and the events not yet delivered.
    #[derive(Default)]
    struct FakeService {
        /// Used as the response of every generation, if not empty. Otherwise
        /// the response echoes the appended text.
        execute_result: Vec<String>,
        /// If set, the responder disconnects with this reason, as the C++ fake
        /// does with `ResetWithReason`.
        execute_error: Option<u32>,
        /// If set, every generation sends a tool call.
        simulate_tool_calls: bool,
        events: VecDeque<Event>,
    }

    type Shared = Rc<RefCell<FakeService>>;

    struct FakeSession {
        service: Shared,
        context: Vec<String>,
    }

    impl ValidationSession for FakeSession {
        fn clone_session(&mut self) -> Box<dyn ValidationSession> {
            Box::new(FakeSession {
                service: Rc::clone(&self.service),
                context: self.context.clone(),
            })
        }

        fn append_text(&mut self, text: &str) {
            self.context.push(text.to_string());
        }

        fn generate(&mut self, _max_output_tokens: u32) {
            let mut service = self.service.borrow_mut();
            if let Some(error) = service.execute_error {
                service
                    .events
                    .push_back(Event::ResponderDisconnect(error, "Test error".to_string()));
                return;
            }
            let chunks: Vec<String> = if service.execute_result.is_empty() {
                self.context
                    .iter()
                    .filter(|text| !text.is_empty())
                    .cloned()
                    .collect()
            } else {
                service.execute_result.clone()
            };
            for text in chunks {
                service.events.push_back(Event::Response(text));
            }
            // The C++ fake sends the tool calls after the chunks and before
            // the summary.
            if service.simulate_tool_calls {
                service.events.push_back(Event::ToolCalls);
            }
            service.events.push_back(Event::Complete);
        }
    }

    struct Harness {
        service: Shared,
        result: Rc<RefCell<Option<OnDeviceModelValidationResult>>>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                service: Rc::new(RefCell::new(FakeService::default())),
                result: Rc::new(RefCell::new(None)),
            }
        }

        fn start_session(&self) -> Box<dyn ValidationSession> {
            Box::new(FakeSession {
                service: Rc::clone(&self.service),
                context: Vec::new(),
            })
        }

        fn start(&self, config: &OnDeviceModelValidationConfig) -> OnDeviceModelValidator {
            let result = Rc::clone(&self.result);
            OnDeviceModelValidator::new(
                config,
                Box::new(move |value| *result.borrow_mut() = Some(value)),
                self.start_session(),
            )
        }

        /// Delivers the queued events to `validator`, until none is left.
        fn pump(&self, validator: &mut OnDeviceModelValidator) {
            loop {
                let event = self.service.borrow_mut().events.pop_front();
                let Some(event) = event else {
                    return;
                };
                match event {
                    Event::Response(text) => validator.on_response(&text),
                    Event::Complete => validator.on_complete(),
                    Event::ToolCalls => validator.on_tool_calls(),
                    Event::ResponderDisconnect(reason, description) => {
                        validator.on_responder_disconnect(reason, &description)
                    }
                    Event::SessionDisconnect => validator.on_session_disconnect(),
                }
            }
        }

        /// `WaitForValidation`: runs the validation and returns its result.
        fn wait_for_validation(
            &self,
            config: &OnDeviceModelValidationConfig,
        ) -> OnDeviceModelValidationResult {
            let mut validator = self.start(config);
            self.pump(&mut validator);
            self.result().expect("validation has no result")
        }

        fn result(&self) -> Option<OnDeviceModelValidationResult> {
            *self.result.borrow()
        }
    }

    fn config_with_prompts(prompts: &[(&str, &str)]) -> OnDeviceModelValidationConfig {
        OnDeviceModelValidationConfig {
            validation_prompts: prompts
                .iter()
                .map(|(prompt, expected)| ValidationPrompt {
                    prompt: Some(prompt.to_string()),
                    expected_output: Some(expected.to_string()),
                    unknown_fields: Vec::new(),
                })
                .collect(),
            unknown_fields: Vec::new(),
        }
    }

    /// `WillPassValidationConfig`: the model echoes the input, which matches
    /// ignoring case.
    fn will_pass_validation_config() -> OnDeviceModelValidationConfig {
        config_with_prompts(&[("hElLo", "HeLlO")])
    }

    /// `WillFailValidationConfig`: the echoed input does not contain the
    /// expected output.
    fn will_fail_validation_config() -> OnDeviceModelValidationConfig {
        config_with_prompts(&[("hello", "goodbye")])
    }

    #[test]
    fn succeeds() {
        let harness = Harness::new();
        assert_eq!(
            OnDeviceModelValidationResult::Success,
            harness.wait_for_validation(&will_pass_validation_config())
        );
    }

    #[test]
    fn succeeds_with_empty_config() {
        let harness = Harness::new();
        assert_eq!(
            OnDeviceModelValidationResult::Success,
            harness.wait_for_validation(&OnDeviceModelValidationConfig::default())
        );
    }

    #[test]
    fn fails_on_service_crash() {
        let harness = Harness::new();
        let mut validator = harness.start(&will_pass_validation_config());
        // The crash comes before the queued response, as the service dies
        // before it answers.
        {
            let mut service = harness.service.borrow_mut();
            service.events.clear();
            service.events.push_back(Event::SessionDisconnect);
        }
        harness.pump(&mut validator);
        assert_eq!(
            Some(OnDeviceModelValidationResult::ServiceCrash),
            harness.result()
        );
    }

    #[test]
    fn fails_on_model_disconnect() {
        let harness = Harness::new();
        // `GenerateError::kUnknown` is 0.
        harness.service.borrow_mut().execute_error = Some(0);
        assert_eq!(
            OnDeviceModelValidationResult::ServiceCrash,
            harness.wait_for_validation(&will_pass_validation_config())
        );
    }

    #[test]
    fn fails() {
        let harness = Harness::new();
        assert_eq!(
            OnDeviceModelValidationResult::NonMatchingOutput,
            harness.wait_for_validation(&will_fail_validation_config())
        );
    }

    #[test]
    fn fails_on_tool_calls() {
        let harness = Harness::new();
        harness.service.borrow_mut().simulate_tool_calls = true;
        assert_eq!(
            OnDeviceModelValidationResult::NonMatchingOutput,
            harness.wait_for_validation(&will_pass_validation_config())
        );
    }

    #[test]
    fn succeeds_with_chunked_response() {
        // The response is sent in multiple chunks, make sure the validator can
        // put these together.
        let harness = Harness::new();
        harness.service.borrow_mut().execute_result = vec![
            "some text".to_string(),
            " more text foo".to_string(),
            "bar! ".to_string(),
            "other".to_string(),
        ];
        // This should pass because the execute result contains foobar.
        let config = config_with_prompts(&[("hello", "foobar")]);
        assert_eq!(
            OnDeviceModelValidationResult::Success,
            harness.wait_for_validation(&config)
        );
    }

    #[test]
    fn succeeds_with_multiple_prompts() {
        let harness = Harness::new();
        // Each prompt passes because the model will echo input.
        let config = config_with_prompts(&[("foo", "foo"), ("bar", "bar")]);
        assert_eq!(
            OnDeviceModelValidationResult::Success,
            harness.wait_for_validation(&config)
        );
    }

    #[test]
    fn fails_with_second_prompt_not_matching() {
        let harness = Harness::new();
        // The first prompt passes because the model will echo input. The second
        // fails because the model will echo "bar", not "foo".
        let config = config_with_prompts(&[("foo", "foo"), ("bar", "foo")]);
        assert_eq!(
            OnDeviceModelValidationResult::NonMatchingOutput,
            harness.wait_for_validation(&config)
        );
    }
}
