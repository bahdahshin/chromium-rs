// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_model_feature_adapter.h`
//! and `.cc`.
//!
//! The adapter takes two things that no crate has, as traits that the caller
//! supplies:
//!
//! - [`CreateSubstitutions`] is `CreateSubstitutions` and `SubstitutionResult`
//!   of `substitution.h`.
//! - [`ResponseParserFactory`] is the `ResponseParserFactory` callback of the
//!   C++ constructor. The C++ default, `CreateResponseParser`, is in
//!   `response_parser_factory.h`, which no crate has, so the caller always
//!   supplies the factory.
//!
//! The request is taken through [`MultimodalRequest`], which has the one
//! method of `MultimodalMessageReadView` that this file uses.
//!
//! C++ `VLOG` messages are not written.

use std::sync::LazyLock;

use chromium_mojom::services::on_device_model::public::mojom::on_device_model::ResponseConstraint as MojomResponseConstraint;
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::{
    OnDeviceModelExecutionFeatureConfig, OnDeviceModelExecutionOutputConfig,
    ResponseConstraint_FormatOneof,
};
use chromium_proto::components::optimization_guide::proto::substitution::SubstitutedString;
use components_optimization_guide_s3::on_device_capability::{
    ResponseCompleteness, SamplingParams, SamplingParamsConfig, TokenLimits,
};
use components_optimization_guide_s3::response_parser::{
    ResponseParser, ResponseParsingError, ResultCallback,
};
use services_webnn_s1::on_device_model_features::{
    get_on_device_model_default_temperature, get_on_device_model_default_top_k,
};

/// `kOnDeviceModelMaxTokens`: the maximum number of tokens that the model will
/// support.
// Choose max_tokens based on device and model (crbug.com/302402959).
pub const ON_DEVICE_MODEL_MAX_TOKENS: u32 = 10240;

/// The `feature_metadata` that a config without one returns, as the default
/// instance of `proto::Any` does.
static EMPTY_FEATURE_METADATA: LazyLock<ProtoAny> = LazyLock::new(ProtoAny::default);

/// The request that the substitutions read. It is the part of
/// `MultimodalMessageReadView` that the adapter uses.
pub trait MultimodalRequest {
    /// `GetTypeName()`: the full name of the proto message type of the request.
    fn get_type_name(&self) -> &str;
}

/// `SubstitutionResult` of `substitution.h`.
pub trait SubstitutionResult {
    /// `ToString()`: the substituted text.
    fn to_text(&self) -> String;
}

/// `CreateSubstitutions` of `substitution.h`, supplied by the caller.
pub trait CreateSubstitutions {
    /// The type of the result.
    type Result: SubstitutionResult;

    /// Creates the substituted text of `substitutions` for `request`.
    fn create_substitutions(
        &self,
        request: &dyn MultimodalRequest,
        substitutions: &[SubstitutedString],
    ) -> Self::Result;
}

/// `OnDeviceModelFeatureAdapter::ResponseParserFactory`: makes the response
/// parser for an output config. Returns `None` if no parser can be made.
pub trait ResponseParserFactory {
    /// Runs the factory.
    fn create(
        &self,
        config: &OnDeviceModelExecutionOutputConfig,
    ) -> Option<Box<dyn ResponseParser>>;
}

impl<F> ResponseParserFactory for F
where
    F: Fn(&OnDeviceModelExecutionOutputConfig) -> Option<Box<dyn ResponseParser>>,
{
    fn create(
        &self,
        config: &OnDeviceModelExecutionOutputConfig,
    ) -> Option<Box<dyn ResponseParser>> {
        self(config)
    }
}

/// `OnDeviceModelFeatureAdapter`: adapts the on-device model to be used for a
/// particular feature, based on a configuration proto.
///
/// The C++ class is reference counted. In Rust the caller wraps the value in
/// an `Rc`, since the methods take `&self`.
pub struct OnDeviceModelFeatureAdapter {
    config: OnDeviceModelExecutionFeatureConfig,
    token_limits: TokenLimits,
    /// `nullptr` in C++ when the factory returns no parser.
    parser: Option<Box<dyn ResponseParser>>,
}

impl OnDeviceModelFeatureAdapter {
    /// Constructs an adapter from a configuration proto. The parser comes from
    /// `response_parser_factory`, for the output config.
    pub fn new(
        config: OnDeviceModelExecutionFeatureConfig,
        response_parser_factory: &dyn ResponseParserFactory,
    ) -> Self {
        let parser = match config.output_config.as_ref() {
            Some(output_config) => response_parser_factory.create(output_config),
            None => response_parser_factory.create(&OnDeviceModelExecutionOutputConfig::default()),
        };
        let input_config = config.input_config.as_ref();
        let output_config = config.output_config.as_ref();
        let max_tokens = ON_DEVICE_MODEL_MAX_TOKENS;
        // A limit that is set is capped at the model maximum, and an unset one
        // gets the default.
        let limit = |value: Option<u32>, default: u32| value.map_or(default, |v| v.min(max_tokens));
        let token_limits = TokenLimits {
            max_tokens,
            min_context_tokens: limit(input_config.and_then(|c| c.min_context_tokens), 1024),
            max_context_tokens: limit(input_config.and_then(|c| c.max_context_tokens), 8192),
            max_execute_tokens: limit(input_config.and_then(|c| c.max_execute_tokens), 1024),
            max_output_tokens: limit(output_config.and_then(|c| c.max_output_tokens), 1024),
        };
        Self {
            config,
            token_limits,
            parser,
        }
    }

    /// Constructs the model input from `request`. Returns `None` if the config
    /// has no input config, or if its request name is not the type of
    /// `request`. `want_input_context` selects the input context substitutions
    /// or the execute substitutions.
    pub fn construct_input_string<S: CreateSubstitutions>(
        &self,
        request: &dyn MultimodalRequest,
        want_input_context: bool,
        substitutions: &S,
    ) -> Option<S::Result> {
        let input_config = self.config.input_config.as_ref()?;
        if input_config.request_base_name.as_deref().unwrap_or("") != request.get_type_name() {
            return None;
        }
        let list = if want_input_context {
            &input_config.input_context_substitutions
        } else {
            &input_config.execute_substitutions
        };
        Some(substitutions.create_substitutions(request, list))
    }

    /// Whether a response with `completeness` should be parsed. A streaming
    /// response is not parsed when the parser suppresses the parsing of
    /// incomplete responses. Without a parser nothing is suppressed, and
    /// `parse_response` then fails.
    pub fn should_parse_response(&self, completeness: ResponseCompleteness) -> bool {
        completeness == ResponseCompleteness::Complete
            || !self
                .parser
                .as_ref()
                .is_some_and(|parser| parser.suppress_parsing_incomplete_response())
    }

    /// Converts the model response into the response type of this feature.
    /// The callback gets an error when there is no parser, or when
    /// `previous_response_pos` is past the end of `model_response`.
    /// `previous_response_pos` is the part of the response that the responder
    /// already has. The parser gets the rest of the response.
    pub fn parse_response(
        &self,
        _request: &dyn MultimodalRequest,
        model_response: &[u8],
        previous_response_pos: usize,
        callback: ResultCallback,
    ) {
        let Some(parser) = self.parser.as_ref() else {
            callback(Err(ResponseParsingError::Failed));
            return;
        };
        match model_response.get(previous_response_pos..) {
            Some(rest) => parser.parse_async(rest, callback),
            None => callback(Err(ResponseParsingError::Failed)),
        }
    }

    /// The sampling params that the config sets. Without sampling params the
    /// on-device model defaults are used. A missing top_k or temperature is 0.
    pub fn get_sampling_params_config(&self) -> SamplingParamsConfig {
        match self.config.sampling_params.as_ref() {
            None => SamplingParamsConfig {
                default_top_k: get_on_device_model_default_top_k() as u32,
                default_temperature: get_on_device_model_default_temperature() as f32,
            },
            Some(sampling_params) => SamplingParamsConfig {
                default_top_k: sampling_params.top_k.unwrap_or(0),
                default_temperature: sampling_params.temperature.unwrap_or(0.0),
            },
        }
    }

    /// The default sampling params, from [`Self::get_sampling_params_config`].
    pub fn get_default_sampling_params(&self) -> SamplingParams {
        let feature_params = self.get_sampling_params_config();
        SamplingParams {
            top_k: feature_params.default_top_k,
            temperature: feature_params.default_temperature,
        }
    }

    /// The feature metadata of the config. Empty if the config has none.
    pub fn get_feature_metadata(&self) -> &ProtoAny {
        self.config
            .feature_metadata
            .as_ref()
            .unwrap_or(&EMPTY_FEATURE_METADATA)
    }

    /// The token limits, with the model maximum applied.
    pub fn get_token_limits(&self) -> &TokenLimits {
        &self.token_limits
    }

    /// The config that the adapter was made from.
    pub fn config(&self) -> &OnDeviceModelExecutionFeatureConfig {
        &self.config
    }

    /// The response constraint of the output config. `None` if none is
    /// configured, or if the configured format is not supported.
    pub fn get_response_constraint(&self) -> Option<MojomResponseConstraint> {
        let constraint = self
            .config
            .output_config
            .as_ref()
            .and_then(|output_config| output_config.response_constraint.as_ref())?;
        match constraint.format.as_ref()? {
            ResponseConstraint_FormatOneof::JsonSchema(schema) => {
                Some(MojomResponseConstraint::JsonSchema(schema.clone()))
            }
            ResponseConstraint_FormatOneof::Regex(regex) => {
                Some(MojomResponseConstraint::Regex(regex.clone()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::{
        OnDeviceModelExecutionInputConfig, ResponseConstraint,
        SamplingParams as ProtoSamplingParams,
    };
    use chromium_proto::components::optimization_guide::proto::substitution::{
        StringArg, StringArg_ArgOneof, StringSubstitution,
    };
    use components_optimization_guide_s3::response_parser::ParseResult;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// `base::test::TestMessage`, whose full type name is `base.test.TestMessage`.
    struct TestMessage;

    impl MultimodalRequest for TestMessage {
        fn get_type_name(&self) -> &str {
            "base.test.TestMessage"
        }
    }

    /// A substitution result that holds the text.
    struct Rendered(String);

    impl SubstitutionResult for Rendered {
        fn to_text(&self) -> String {
            self.0.clone()
        }
    }

    /// A stand-in for `CreateSubstitutions` that handles raw strings only. Each
    /// `%s` of the template takes the raw string of the first candidate of the
    /// matching substitution. The tests use it to check which list the adapter
    /// selects.
    struct RawStringSubstitutions;

    impl CreateSubstitutions for RawStringSubstitutions {
        type Result = Rendered;

        fn create_substitutions(
            &self,
            _request: &dyn MultimodalRequest,
            substitutions: &[SubstitutedString],
        ) -> Rendered {
            let Some(substituted) = substitutions.first() else {
                return Rendered(String::new());
            };
            let mut parts = substituted.string_template.split("%s");
            let mut text = parts.next().unwrap_or("").to_owned();
            for (substitution, part) in substituted.substitutions.iter().zip(parts) {
                let raw = match substitution
                    .candidates
                    .first()
                    .and_then(|arg| arg.arg.as_ref())
                {
                    Some(StringArg_ArgOneof::RawString(raw)) => raw.as_str(),
                    _ => "",
                };
                text.push_str(raw);
                text.push_str(part);
            }
            Rendered(text)
        }
    }

    /// A parser that records the responses it is asked to parse. It answers
    /// with the response and " response" appended.
    struct FakeParser {
        suppress: bool,
        seen: Rc<RefCell<Vec<Vec<u8>>>>,
    }

    impl ResponseParser for FakeParser {
        fn parse_async(&self, redacted_output: &[u8], result_callback: ResultCallback) {
            self.seen.borrow_mut().push(redacted_output.to_vec());
            let mut value = redacted_output.to_vec();
            value.extend_from_slice(b" response");
            result_callback(Ok(ProtoAny {
                value: Some(value),
                ..ProtoAny::default()
            }));
        }

        fn suppress_parsing_incomplete_response(&self) -> bool {
            self.suppress
        }
    }

    /// A factory whose parser suppresses or not the parsing of partial responses.
    fn parser_factory(
        suppress: bool,
        seen: Rc<RefCell<Vec<Vec<u8>>>>,
    ) -> impl ResponseParserFactory {
        move |_config: &OnDeviceModelExecutionOutputConfig| -> Option<Box<dyn ResponseParser>> {
            Some(Box::new(FakeParser {
                suppress,
                seen: seen.clone(),
            }))
        }
    }

    /// A factory that makes no parser.
    fn null_parser_factory() -> impl ResponseParserFactory {
        |_config: &OnDeviceModelExecutionOutputConfig| -> Option<Box<dyn ResponseParser>> { None }
    }

    /// Runs `parse_response` and returns what the callback got.
    fn run_parse_response(
        adapter: &OnDeviceModelFeatureAdapter,
        model_response: &[u8],
        previous_response_pos: usize,
    ) -> ParseResult {
        let slot = Rc::new(RefCell::new(None));
        let sink = slot.clone();
        adapter.parse_response(
            &TestMessage,
            model_response,
            previous_response_pos,
            Box::new(move |result| *sink.borrow_mut() = Some(result)),
        );
        let result = slot.borrow_mut().take();
        result.expect("the callback runs before parse_response returns")
    }

    fn raw_substitution(template: &str, raw: &str) -> SubstitutedString {
        SubstitutedString {
            string_template: template.to_owned(),
            substitutions: vec![StringSubstitution {
                candidates: vec![StringArg {
                    arg: Some(StringArg_ArgOneof::RawString(raw.to_owned())),
                    ..StringArg::default()
                }],
                ..StringSubstitution::default()
            }],
            ..SubstitutedString::default()
        }
    }

    fn adapter_with(config: OnDeviceModelExecutionFeatureConfig) -> OnDeviceModelFeatureAdapter {
        OnDeviceModelFeatureAdapter::new(config, &null_parser_factory())
    }

    #[test]
    fn construct_input_string_no_input_config() {
        let config = OnDeviceModelExecutionFeatureConfig::default();
        let adapter = adapter_with(config);

        let result = adapter.construct_input_string(&TestMessage, false, &RawStringSubstitutions);

        assert!(result.is_none());
    }

    #[test]
    fn construct_input_string_mismatch_request() {
        let config = OnDeviceModelExecutionFeatureConfig {
            input_config: Some(OnDeviceModelExecutionInputConfig {
                request_base_name: Some("wrong name".to_owned()),
                ..OnDeviceModelExecutionInputConfig::default()
            }),
            ..OnDeviceModelExecutionFeatureConfig::default()
        };
        let adapter = adapter_with(config);

        let result = adapter.construct_input_string(&TestMessage, false, &RawStringSubstitutions);

        assert!(result.is_none());
    }

    #[test]
    fn construct_input_string_for_input_context() {
        let config = OnDeviceModelExecutionFeatureConfig {
            input_config: Some(OnDeviceModelExecutionInputConfig {
                request_base_name: Some("base.test.TestMessage".to_owned()),
                input_context_substitutions: vec![raw_substitution(
                    "hello this is %s",
                    "input context",
                )],
                execute_substitutions: vec![raw_substitution("this should be ignored", "")],
                ..OnDeviceModelExecutionInputConfig::default()
            }),
            ..OnDeviceModelExecutionFeatureConfig::default()
        };
        let adapter = adapter_with(config);

        let result = adapter.construct_input_string(&TestMessage, true, &RawStringSubstitutions);

        let result = result.expect("the request name matches");
        assert_eq!(result.to_text(), "hello this is input context");
    }

    #[test]
    fn construct_input_string_for_execution() {
        let config = OnDeviceModelExecutionFeatureConfig {
            input_config: Some(OnDeviceModelExecutionInputConfig {
                request_base_name: Some("base.test.TestMessage".to_owned()),
                input_context_substitutions: vec![raw_substitution("this should be ignored", "")],
                execute_substitutions: vec![raw_substitution("hello this is %s", "execution")],
                ..OnDeviceModelExecutionInputConfig::default()
            }),
            ..OnDeviceModelExecutionFeatureConfig::default()
        };
        let adapter = adapter_with(config);

        let result = adapter.construct_input_string(&TestMessage, false, &RawStringSubstitutions);

        let result = result.expect("the request name matches");
        assert_eq!(result.to_text(), "hello this is execution");
    }

    #[test]
    fn parse_response() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let adapter = OnDeviceModelFeatureAdapter::new(
            OnDeviceModelExecutionFeatureConfig::default(),
            &parser_factory(false, seen.clone()),
        );

        let maybe_any = run_parse_response(&adapter, b"output", 0);

        let any = maybe_any.expect("the parser succeeds");
        assert_eq!(any.value.as_deref(), Some(&b"output response"[..]));
        assert_eq!(*seen.borrow(), vec![b"output".to_vec()]);
    }

    #[test]
    fn parse_response_null_parser() {
        let adapter = adapter_with(OnDeviceModelExecutionFeatureConfig::default());

        let maybe_any = run_parse_response(&adapter, b"output", 0);

        assert_eq!(maybe_any, Err(ResponseParsingError::Failed));
    }

    #[test]
    fn parse_response_skips_previous_part() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let adapter = OnDeviceModelFeatureAdapter::new(
            OnDeviceModelExecutionFeatureConfig::default(),
            &parser_factory(false, seen.clone()),
        );

        let maybe_any = run_parse_response(&adapter, b"output", 3);

        let any = maybe_any.expect("the parser succeeds");
        assert_eq!(any.value.as_deref(), Some(&b"put response"[..]));
        assert_eq!(*seen.borrow(), vec![b"put".to_vec()]);
    }

    #[test]
    fn parse_response_position_past_the_end_fails() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let adapter = OnDeviceModelFeatureAdapter::new(
            OnDeviceModelExecutionFeatureConfig::default(),
            &parser_factory(false, seen.clone()),
        );

        let maybe_any = run_parse_response(&adapter, b"output", 7);

        assert_eq!(maybe_any, Err(ResponseParsingError::Failed));
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn should_parse_response_complete_only() {
        let adapter = OnDeviceModelFeatureAdapter::new(
            OnDeviceModelExecutionFeatureConfig::default(),
            &parser_factory(true, Rc::new(RefCell::new(Vec::new()))),
        );

        assert!(!adapter.should_parse_response(ResponseCompleteness::Partial));
        assert!(adapter.should_parse_response(ResponseCompleteness::Complete));
    }

    #[test]
    fn should_parse_response_always() {
        let adapter = OnDeviceModelFeatureAdapter::new(
            OnDeviceModelExecutionFeatureConfig::default(),
            &parser_factory(false, Rc::new(RefCell::new(Vec::new()))),
        );

        assert!(adapter.should_parse_response(ResponseCompleteness::Partial));
        assert!(adapter.should_parse_response(ResponseCompleteness::Complete));
    }

    #[test]
    fn get_sampling_params_config_all_missing() {
        let adapter = adapter_with(OnDeviceModelExecutionFeatureConfig::default());

        let params = adapter.get_sampling_params_config();

        assert_eq!(params.default_top_k, 64);
        assert_eq!(params.default_temperature, 1.0);
    }

    #[test]
    fn get_sampling_params_config_missing_top_k() {
        let config = OnDeviceModelExecutionFeatureConfig {
            sampling_params: Some(ProtoSamplingParams {
                temperature: Some(0.7),
                ..ProtoSamplingParams::default()
            }),
            ..OnDeviceModelExecutionFeatureConfig::default()
        };
        let adapter = adapter_with(config);

        let params = adapter.get_sampling_params_config();

        assert_eq!(params.default_top_k, 0);
        assert_eq!(params.default_temperature, 0.7);
    }

    #[test]
    fn get_sampling_params_config_missing_temp() {
        let config = OnDeviceModelExecutionFeatureConfig {
            sampling_params: Some(ProtoSamplingParams {
                top_k: Some(8),
                ..ProtoSamplingParams::default()
            }),
            ..OnDeviceModelExecutionFeatureConfig::default()
        };
        let adapter = adapter_with(config);

        let params = adapter.get_sampling_params_config();

        assert_eq!(params.default_top_k, 8);
        assert_eq!(params.default_temperature, 0.0);
    }

    #[test]
    fn get_sampling_params_config_all_specified() {
        let config = OnDeviceModelExecutionFeatureConfig {
            sampling_params: Some(ProtoSamplingParams {
                top_k: Some(8),
                temperature: Some(0.7),
                ..ProtoSamplingParams::default()
            }),
            ..OnDeviceModelExecutionFeatureConfig::default()
        };
        let adapter = adapter_with(config);

        let params = adapter.get_sampling_params_config();

        assert_eq!(params.default_top_k, 8);
        assert_eq!(params.default_temperature, 0.7);
    }

    #[test]
    fn token_limits_use_defaults_and_the_model_maximum() {
        let config = OnDeviceModelExecutionFeatureConfig {
            input_config: Some(OnDeviceModelExecutionInputConfig {
                max_context_tokens: Some(u32::MAX),
                min_context_tokens: Some(5),
                ..OnDeviceModelExecutionInputConfig::default()
            }),
            ..OnDeviceModelExecutionFeatureConfig::default()
        };
        let adapter = adapter_with(config);

        let limits = adapter.get_token_limits();

        assert_eq!(limits.max_tokens, ON_DEVICE_MODEL_MAX_TOKENS);
        assert_eq!(limits.min_context_tokens, 5);
        assert_eq!(limits.max_context_tokens, ON_DEVICE_MODEL_MAX_TOKENS);
        assert_eq!(limits.max_execute_tokens, 1024);
        assert_eq!(limits.max_output_tokens, 1024);
    }

    #[test]
    fn response_constraint_is_taken_from_the_output_config() {
        let config = OnDeviceModelExecutionFeatureConfig {
            output_config: Some(OnDeviceModelExecutionOutputConfig {
                response_constraint: Some(ResponseConstraint {
                    format: Some(ResponseConstraint_FormatOneof::Regex("[a-z]+".to_owned())),
                    ..ResponseConstraint::default()
                }),
                ..OnDeviceModelExecutionOutputConfig::default()
            }),
            ..OnDeviceModelExecutionFeatureConfig::default()
        };
        let adapter = adapter_with(config);

        assert_eq!(
            adapter.get_response_constraint(),
            Some(MojomResponseConstraint::Regex("[a-z]+".to_owned()))
        );
        assert_eq!(
            adapter_with(OnDeviceModelExecutionFeatureConfig::default()).get_response_constraint(),
            None
        );
    }
}
