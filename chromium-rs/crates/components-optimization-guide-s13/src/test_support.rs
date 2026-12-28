// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers of the broker: the feature config of
//! `model_execution/test/feature_config_builder.cc` and fakes of the sessions.

use std::rc::Rc;
use std::sync::LazyLock;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker as mojom;
use chromium_mojom::mojo::public::mojom::base::proto_wrapper::ProtoWrapper;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    DecisionQuery, Priority, SessionParams,
};
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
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
use chromium_proto::wire::Message;
use components_optimization_guide_s1::on_device_model_names::OnDeviceBaseModel;
use components_optimization_guide_s12::on_device_context::{BitmapToMojom, OnDeviceOptions};
use components_optimization_guide_s2::on_device_features::to_model_execution_feature_proto;
use components_optimization_guide_s3::on_device_capability::{
    OnDeviceError, OnDeviceSession, OptimizationGuideModelExecutionResultStreamingCallback,
    OptimizationGuideModelScoreCallback, OptimizationGuideModelSizeInTokenCallback, SamplingParams,
    TokenLimits,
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
    let bitmap_to_mojom: BitmapToMojom = Rc::new(|_bitmap| Default::default());
    let response_parser_factory: Rc<dyn components_optimization_guide_s9::on_device_model_feature_adapter::ResponseParserFactory> =
        Rc::new(|_config: &OnDeviceModelExecutionOutputConfig| -> Option<Box<dyn ResponseParser>> {
            None
        });
    Rc::new(SessionEnv {
        factory: Rc::new(FakeSessionFactory),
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
