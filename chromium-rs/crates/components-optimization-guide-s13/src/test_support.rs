// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers of the broker: the feature config of
//! `model_execution/test/feature_config_builder.cc` and fakes of the sessions.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::LazyLock;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker as mojom;
use chromium_mojom::mojo::public::mojom::base::proto_wrapper::ProtoWrapper;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    DecisionQuery, Priority, ResponseConstraint, SessionParams,
};
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::components::optimization_guide::proto::descriptors::Value;
use chromium_proto::components::optimization_guide::proto::descriptors::Value_TypeOneof;
use chromium_proto::components::optimization_guide::proto::descriptors::{
    ProtoDescriptor, ProtoField,
};
use chromium_proto::components::optimization_guide::proto::model_quality_metadata::OnDeviceModelVersions;
use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::{
    OnDeviceModelExecutionFeatureConfig, OnDeviceModelExecutionInputConfig,
    OnDeviceModelExecutionOutputConfig,
};
use chromium_proto::components::optimization_guide::proto::substitution::{
    StringArg, StringArg_ArgOneof, StringSubstitution, SubstitutedString,
};
use chromium_proto::wire;
use chromium_proto::wire::Message;
use components_optimization_guide_s1::on_device_model_names::OnDeviceBaseModel;
use components_optimization_guide_s12::on_device_context::{BitmapToMojom, OnDeviceOptions};
use components_optimization_guide_s12::session_impl::SessionImpl;
use components_optimization_guide_s2::multimodal_message::MultimodalProto;
use components_optimization_guide_s2::on_device_features::to_model_execution_feature_proto;
use components_optimization_guide_s2::on_device_model_execution_proto_status::ProtoStatus;
use components_optimization_guide_s3::on_device_capability::{
    OnDeviceError, OnDeviceSession, OptimizationGuideModelExecutionResultStreamingCallback,
    OptimizationGuideModelScoreCallback, OptimizationGuideModelSizeInTokenCallback,
    OptimizationGuideModelStreamingExecutionResult, SamplingParams, TokenLimits,
};
use components_optimization_guide_s3::response_parser::ResponseParser;
use components_optimization_guide_s3::{MessageLite, MultimodalMessage, MultimodalMessageReadView};
use services_webnn_s1::on_device_model_capabilities::Capabilities;

use crate::model_broker_client::{SessionEnv, SessionFactory};
use crate::model_broker_impl::{Solution, SolutionId};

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

/// `FormatTestMessage()`: a template of the string value and the media field
/// of an `ExampleForTestingMessage`.
fn format_test_message() -> SubstitutedString {
    // `ExampleForTestingMessage`: `string_value = 2`, `media = 4`.
    const STRING_VALUE_FIELD_NUMBER: i32 = 2;
    const MEDIA_FIELD_NUMBER: i32 = 4;
    let string_arg = |arg: StringArg_ArgOneof| StringArg {
        arg: Some(arg),
        ..Default::default()
    };
    SubstitutedString {
        string_template: "%s%s".to_string(),
        substitutions: vec![
            StringSubstitution {
                candidates: vec![string_arg(StringArg_ArgOneof::ProtoField(field(&[
                    STRING_VALUE_FIELD_NUMBER,
                ])))],
                ..Default::default()
            },
            StringSubstitution {
                candidates: vec![string_arg(StringArg_ArgOneof::ProtoField(field(&[
                    MEDIA_FIELD_NUMBER,
                ])))],
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// `SimpleTestFeatureConfig()`: the config of the test feature, with the
/// request type `ExampleForTestingRequest` and the response type
/// `ComposeResponse`, whose output is field 1.
pub fn simple_test_feature_config() -> OnDeviceModelExecutionFeatureConfig {
    OnDeviceModelExecutionFeatureConfig {
        feature: Some(to_model_execution_feature_proto(
            mojom::OnDeviceFeature::kTest,
        )),
        input_config: Some(OnDeviceModelExecutionInputConfig {
            request_base_name: Some(
                "optimization_guide.proto.ExampleForTestingRequest".to_string(),
            ),
            input_context_substitutions: vec![format_test_message()],
            execute_substitutions: vec![format_test_message()],
            ..Default::default()
        }),
        output_config: Some(OnDeviceModelExecutionOutputConfig {
            proto_type: Some("optimization_guide.proto.ComposeResponse".to_string()),
            proto_field: Some(field(&[1])),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `ProtoWrapper(message)`: the wrapper of a feature config, with its type name.
pub fn wrap_feature_config(config: &OnDeviceModelExecutionFeatureConfig) -> ProtoWrapper {
    ProtoWrapper {
        proto_name: "optimization_guide.proto.OnDeviceModelExecutionFeatureConfig".to_string(),
        smuggled: config.encode(),
    }
}

/// `ProtoWrapper(OnDeviceModelVersions{})`.
pub fn wrap_model_versions(versions: &OnDeviceModelVersions) -> ProtoWrapper {
    ProtoWrapper {
        proto_name: "optimization_guide.proto.OnDeviceModelVersions".to_string(),
        smuggled: versions.encode(),
    }
}

/// The environment of the sessions in the tests. It has no response parser,
/// and the bitmaps convert to empty mojom bitmaps.
pub fn session_env(queue: &TaskQueue) -> Rc<SessionEnv> {
    session_env_with(queue, Rc::new(FakeSessionFactory))
}

/// The environment of the sessions in the tests, with the sessions that
/// `factory` makes. The session tests use [`SessionImplFactory`].
pub fn session_env_with(queue: &TaskQueue, factory: Rc<dyn SessionFactory>) -> Rc<SessionEnv> {
    let bitmap_to_mojom: BitmapToMojom = Rc::new(|_bitmap| Default::default());
    let response_parser_factory: Rc<dyn components_optimization_guide_s9::on_device_model_feature_adapter::ResponseParserFactory> =
        Rc::new(|_config: &OnDeviceModelExecutionOutputConfig| -> Option<Box<dyn ResponseParser>> {
            None
        });
    Rc::new(SessionEnv {
        factory,
        task_queue: queue.clone(),
        histograms: Histograms::default(),
        bitmap_to_mojom,
        response_parser_factory,
    })
}

/// The config that a solution sends in the tests.
pub fn test_solution_config() -> mojom::ModelSolutionConfig {
    mojom::ModelSolutionConfig {
        feature_config: wrap_feature_config(&simple_test_feature_config()),
        model_versions: wrap_model_versions(&OnDeviceModelVersions::default()),
        model_capabilities: Default::default(),
        supports_decision_sessions: false,
    }
}

/// The fake of `SessionImpl`. It holds the options, which is what the tests
/// check: the lease of the client lives in them.
pub struct FakeSessionFactory;

impl SessionFactory for FakeSessionFactory {
    fn create_session(
        &self,
        _feature: mojom::OnDeviceFeature,
        options: OnDeviceOptions,
    ) -> Box<dyn OnDeviceSession> {
        Box::new(FakeSession { options })
    }
}

static EMPTY_METADATA: LazyLock<ProtoAny> = LazyLock::new(ProtoAny::default);

/// A session that holds its options. It runs no model: the calls that would
/// run one do nothing.
pub struct FakeSession {
    options: OnDeviceOptions,
}

impl OnDeviceSession for FakeSession {
    fn get_token_limits(&self) -> &TokenLimits {
        &self.options.token_limits
    }

    fn set_input(
        &self,
        _request: Box<dyn MultimodalMessage>,
        callback: Box<dyn FnOnce(Result<usize, OnDeviceError>)>,
    ) {
        callback(Err(OnDeviceError::GenericFailure));
    }

    fn add_context(&self, _request_metadata: &dyn MessageLite) {}

    fn score(&self, _text: &str, callback: OptimizationGuideModelScoreCallback) {
        callback(None);
    }

    fn execute_model(
        &self,
        _request_metadata: &dyn MessageLite,
        _callback: OptimizationGuideModelExecutionResultStreamingCallback,
    ) {
    }

    fn execute_model_with_response_constraint(
        &self,
        _request_metadata: &dyn MessageLite,
        _constraint: Option<chromium_mojom::services::on_device_model::public::mojom::on_device_model::ResponseConstraint>,
        _callback: OptimizationGuideModelExecutionResultStreamingCallback,
    ) {
    }

    fn get_size_in_tokens(&self, _text: &str, callback: OptimizationGuideModelSizeInTokenCallback) {
        callback(None);
    }

    fn get_execution_input_size_in_tokens(
        &self,
        _request_metadata: &dyn MultimodalMessageReadView,
        callback: OptimizationGuideModelSizeInTokenCallback,
    ) {
        callback(None);
    }

    fn get_input_size_in_tokens(
        &self,
        _request_metadata: &dyn MultimodalMessageReadView,
        callback: OptimizationGuideModelSizeInTokenCallback,
    ) {
        callback(None);
    }

    fn get_sampling_params(&self) -> SamplingParams {
        self.options
            .session_params
            .sampling_params
            .unwrap_or_default()
    }

    fn get_capabilities(&self) -> Capabilities {
        self.options.session_params.capabilities.clone()
    }

    fn get_base_model(&self) -> OnDeviceBaseModel {
        self.options.base_model
    }

    fn get_on_device_feature_metadata(&self) -> &ProtoAny {
        match &self.options.adapter {
            Some(adapter) => adapter.get_feature_metadata(),
            None => &EMPTY_METADATA,
        }
    }

    fn clone_session(&self) -> Box<dyn OnDeviceSession> {
        Box::new(FakeSession {
            options: self.options.clone(),
        })
    }

    fn set_priority(&self, _priority: Priority) {}
}

/// The state of a [`FakeBrokerSolution`], which the tests watch through a weak
/// pointer.
pub struct SolutionState {
    /// The id of the solution.
    pub id: SolutionId,
    /// Whether the dependencies are available.
    pub valid: std::cell::Cell<bool>,
}

/// `FakeBrokerSolution`: a solution with a validity flag and no capabilities.
pub struct FakeBrokerSolution(pub Rc<SolutionState>);

impl FakeBrokerSolution {
    /// A valid solution with `id`.
    pub fn new(id: SolutionId) -> Self {
        Self(Rc::new(SolutionState {
            id,
            valid: std::cell::Cell::new(true),
        }))
    }
}

impl chromium_mojom::components::optimization_guide::public::mojom::model_broker::ModelSolution
    for FakeBrokerSolution
{
    fn create_session(
        &self,
        _session: PendingReceiver<
            dyn chromium_mojom::services::on_device_model::public::mojom::on_device_model::Session,
        >,
        _params: SessionParams,
    ) {
    }

    fn create_decision_session(
        &self,
        _query: DecisionQuery,
        _session: PendingReceiver<dyn chromium_mojom::services::on_device_model::public::mojom::on_device_model::DecisionSession>,
    ) {
    }

    fn report_healthy_completion(&self) {}
}

impl Solution for FakeBrokerSolution {
    fn id(&self) -> SolutionId {
        self.0.id
    }

    fn is_valid(&self) -> bool {
        self.0.valid.get()
    }

    fn make_config(&self) -> mojom::ModelSolutionConfig {
        test_solution_config()
    }

    fn get_capabilities(&self) -> Capabilities {
        Capabilities::new()
    }
}

/// The request of the session tests: an `ExampleForTestingRequest` with its
/// `string_value` (field 2), the only field that these tests set. The other
/// fields are kept as unknown bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExampleRequest {
    pub string_value: String,
    /// Fields that this message does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

/// The field number of `ExampleForTestingRequest.string_value`.
const EXAMPLE_STRING_VALUE_TAG: i32 = 2;

impl Message for ExampleRequest {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            2 => wire::get_plain::<wire::Str>(
                &mut self.string_value,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_plain::<wire::Str>(w, 2, &self.string_value);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<ExampleRequest> = LazyLock::new(ExampleRequest::default);
        &DEFAULT
    }
}

impl MultimodalProto for ExampleRequest {
    fn type_name(&self) -> &str {
        "optimization_guide.proto.ExampleForTestingRequest"
    }

    fn new_empty(&self) -> Self {
        Self::default()
    }

    fn check_type_and_merge_from(&mut self, other: &Self) {
        if !other.string_value.is_empty() {
            self.string_value.clone_from(&other.string_value);
        }
    }

    fn proto_value(&self, proto_field: &ProtoField) -> Option<Value> {
        match proto_field.proto_descriptors.as_slice() {
            [descriptor] if descriptor.tag_number == EXAMPLE_STRING_VALUE_TAG => Some(Value {
                r#type: Some(Value_TypeOneof::StringValue(self.string_value.clone())),
                ..Default::default()
            }),
            _ => None,
        }
    }

    fn proto_message(&self, _tag: i32) -> Option<&Self> {
        None
    }

    fn proto_mutable_message(&mut self, _tag: i32) -> Option<&mut Self> {
        None
    }

    fn proto_repeated_size(&self, _tag: i32) -> usize {
        0
    }

    fn proto_repeated_message(&self, _tag: i32, _offset: usize) -> Option<&Self> {
        None
    }

    fn proto_mutable_repeated_message(&mut self, _tag: i32, _offset: usize) -> Option<&mut Self> {
        None
    }

    fn add_proto_message(&mut self, tag: i32) -> usize {
        panic!("ExampleRequest has no message field {tag}")
    }

    fn set_proto_field(&mut self, tag: i32, value: &str) -> ProtoStatus {
        if tag == EXAMPLE_STRING_VALUE_TAG {
            self.string_value = value.to_owned();
            ProtoStatus::Ok
        } else {
            ProtoStatus::Error
        }
    }
}

/// The request of a `&dyn MessageLite` argument, as the session reads it.
fn example_request(request: &dyn MessageLite) -> ExampleRequest {
    ExampleRequest::decode(&request.serialize_to_bytes())
        .expect("the request is an ExampleForTestingRequest")
}

/// Makes the sessions of the tests as `SessionImpl` does: the session of
/// `ExampleRequest` with the options that the client gives it.
pub struct SessionImplFactory;

impl SessionFactory for SessionImplFactory {
    fn create_session(
        &self,
        feature: mojom::OnDeviceFeature,
        options: OnDeviceOptions,
    ) -> Box<dyn OnDeviceSession> {
        Box::new(SessionImplHandle {
            session: SessionImpl::new(feature, options),
        })
    }
}

/// The `OnDeviceSession` that a client hands out for a [`SessionImpl`]. The
/// tests call `execute_model()`, `add_context()`, `score()`, and the
/// accessors that `SessionImpl` has. The other calls panic: a session of the
/// broker tests never gets them, and `SessionImpl` cannot take their
/// multimodal arguments through `dyn`.
pub struct SessionImplHandle {
    session: SessionImpl<ExampleRequest>,
}

impl OnDeviceSession for SessionImplHandle {
    fn get_token_limits(&self) -> &TokenLimits {
        panic!("the session test handle does not serve get_token_limits()")
    }

    fn set_input(
        &self,
        _request: Box<dyn MultimodalMessage>,
        _callback: Box<dyn FnOnce(Result<usize, OnDeviceError>)>,
    ) {
        panic!("the session test handle does not serve set_input()")
    }

    fn add_context(&self, request_metadata: &dyn MessageLite) {
        self.session.add_context(&example_request(request_metadata));
    }

    fn score(&self, text: &str, callback: OptimizationGuideModelScoreCallback) {
        self.session.score(text, callback);
    }

    fn execute_model(
        &self,
        request_metadata: &dyn MessageLite,
        callback: OptimizationGuideModelExecutionResultStreamingCallback,
    ) {
        self.session
            .execute_model(&example_request(request_metadata), callback);
    }

    fn execute_model_with_response_constraint(
        &self,
        request_metadata: &dyn MessageLite,
        constraint: Option<ResponseConstraint>,
        callback: OptimizationGuideModelExecutionResultStreamingCallback,
    ) {
        self.session.execute_model_with_response_constraint(
            &example_request(request_metadata),
            constraint,
            callback,
        );
    }

    fn get_size_in_tokens(&self, text: &str, callback: OptimizationGuideModelSizeInTokenCallback) {
        self.session.get_size_in_tokens(text, callback);
    }

    fn get_execution_input_size_in_tokens(
        &self,
        _request_metadata: &dyn MultimodalMessageReadView,
        _callback: OptimizationGuideModelSizeInTokenCallback,
    ) {
        panic!("the session test handle does not serve get_execution_input_size_in_tokens()")
    }

    fn get_input_size_in_tokens(
        &self,
        _request_metadata: &dyn MultimodalMessageReadView,
        _callback: OptimizationGuideModelSizeInTokenCallback,
    ) {
        panic!("the session test handle does not serve get_input_size_in_tokens()")
    }

    fn get_sampling_params(&self) -> SamplingParams {
        self.session.get_sampling_params()
    }

    fn get_capabilities(&self) -> Capabilities {
        self.session.get_capabilities()
    }

    fn get_base_model(&self) -> OnDeviceBaseModel {
        self.session.get_base_model()
    }

    fn get_on_device_feature_metadata(&self) -> &ProtoAny {
        panic!("the session test handle does not serve get_on_device_feature_metadata()")
    }

    fn clone_session(&self) -> Box<dyn OnDeviceSession> {
        panic!("the session test handle does not serve clone_session()")
    }

    fn set_priority(&self, priority: Priority) {
        self.session.set_priority(priority);
    }
}

/// `ResponseHolder` of the C++ tests: records the final status of a streamed
/// execution. `Some(true)` is a completed response, `Some(false)` an error.
#[derive(Clone, Default)]
pub struct ResponseHolder {
    final_status: Rc<Cell<Option<bool>>>,
}

impl ResponseHolder {
    /// `GetStreamingCallback()`.
    pub fn callback(&self) -> OptimizationGuideModelExecutionResultStreamingCallback {
        let final_status = self.final_status.clone();
        Rc::new(
            move |result: OptimizationGuideModelStreamingExecutionResult| {
                if let Ok(partial) = &result.response {
                    if !partial.is_complete {
                        return;
                    }
                }
                final_status.set(Some(result.response.is_ok()));
            },
        )
    }

    /// The final status, as `GetFinalStatus()` gives it once the call returned.
    pub fn final_status(&self) -> Option<bool> {
        self.final_status.get()
    }
}
