// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_quality/model_execution_logging_wrappers.h`.
//!
//! The C++ template takes a `ModelExecutionProto` with fields `request`,
//! `response` and `model_execution_info`. The Rust version takes that
//! structure through [`ModelExecutionLogData`]. The C++ serializes the request
//! into the `MessageLite` that the executor gets; here the request is encoded
//! into a [`SerializedRequest`], which implements that trait.

use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::components::optimization_guide::proto::features::compose::{
    ComposeLoggingData, ComposeRequest, ComposeResponse,
};
use chromium_proto::components::optimization_guide::proto::model_quality_metadata::ModelExecutionInfo;
use chromium_proto::wire::Message;
use components_omnibox_s1::model_quality_log_entry::ModelQualityLogEntry;
use components_optimization_guide_s1::feature_keys::ModelBasedCapabilityKey;
use components_optimization_guide_s3::remote_model_executor::{
    ModelExecutionOptions, ModelExecutionServiceType, OptimizationGuideModelExecutionResult,
    RemoteModelExecutor,
};
use components_optimization_guide_s3::MessageLite;

use chromium_base::time::TimeDelta;

/// `ModelExecutionCallbackWithLogging<ModelExecutionProto>`: receives the
/// result and the proto that was filled in.
pub type ModelExecutionCallbackWithLogging<P> =
    Box<dyn FnOnce(OptimizationGuideModelExecutionResult, Box<P>)>;

/// The fields that the wrapper fills in: `request`, `response` and
/// `model_execution_info` of the C++ `ModelExecutionProto`.
pub trait ModelExecutionLogData: Default {
    /// The request proto of the feature.
    type Request: Message;
    /// The response proto of the feature.
    type Response;

    /// `mutable_request() = request`.
    fn set_request(&mut self, request: Self::Request);

    /// `mutable_response() = response`.
    fn set_response(&mut self, response: Self::Response);

    /// `ParsedAnyMetadata<ResponseProto>(any)`: the response if the type of
    /// `any` is the response type and its value parses.
    fn parse_response(any: &ProtoAny) -> Option<Self::Response>;

    /// `mutable_model_execution_info()`.
    fn model_execution_info_mut(&mut self) -> &mut ModelExecutionInfo;

    /// `*mutable_model_execution_info() = info`.
    fn set_model_execution_info(&mut self, info: ModelExecutionInfo) {
        *self.model_execution_info_mut() = info;
    }
}

/// The encoded request. It is what the executor gets as its `MessageLite`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SerializedRequest(pub Vec<u8>);

impl MessageLite for SerializedRequest {
    fn serialize_to_bytes(&self) -> Vec<u8> {
        self.0.clone()
    }
}

/// `ParsedAnyMetadata<T>`, for a message whose full name is `type_name`. The
/// type is compared by the last part of the names, as in the C++.
fn parsed_any_metadata<T: Message>(any: &ProtoAny, type_name: &str) -> Option<T> {
    let last_part = |name: &str| -> Option<String> {
        name.split(['.', '/'])
            .rfind(|part| !part.is_empty())
            .map(str::to_owned)
    };
    let any_type = last_part(any.type_url.as_deref().unwrap_or(""))?;
    let expected = last_part(type_name)?;
    if any_type != expected {
        return None;
    }
    T::decode(any.value.as_deref().unwrap_or(&[])).ok()
}

impl ModelExecutionLogData for ComposeLoggingData {
    type Request = ComposeRequest;
    type Response = ComposeResponse;

    fn set_request(&mut self, request: ComposeRequest) {
        self.request = Some(request);
    }

    fn set_response(&mut self, response: ComposeResponse) {
        self.response = Some(response);
    }

    fn parse_response(any: &ProtoAny) -> Option<ComposeResponse> {
        parsed_any_metadata(any, "optimization_guide.proto.ComposeResponse")
    }

    fn model_execution_info_mut(&mut self) -> &mut ModelExecutionInfo {
        self.model_execution_info
            .get_or_insert_with(ModelExecutionInfo::default)
    }
}

/// `ExecuteModelWithLogging`: calls `executor.ExecuteModel` and logs the
/// request, the response and the `ModelExecutionInfo` into
/// `ModelExecutionProto`. The wrapper creates the proto and passes it to
/// `callback` when the model execution completes. The caller stores the proto
/// in its `ModelQualityLogEntry`.
///
/// The C++ default for `service_type` is `ModelExecutionServiceType::kDefault`,
/// which is `ModelExecutionServiceType::default()` here.
pub fn execute_model_with_logging<E, P>(
    executor: &E,
    feature: ModelBasedCapabilityKey,
    request: &P::Request,
    execution_timeout: Option<TimeDelta>,
    callback: ModelExecutionCallbackWithLogging<P>,
    service_type: ModelExecutionServiceType,
) where
    E: RemoteModelExecutor<QualityLogEntry = ModelQualityLogEntry>,
    P: ModelExecutionLogData + 'static,
    P::Request: Clone,
{
    let mut model_execution_proto = Box::new(P::default());
    model_execution_proto.set_request(request.clone());

    let internal_callback: Box<
        dyn FnOnce(OptimizationGuideModelExecutionResult, Option<Box<ModelQualityLogEntry>>),
    > = Box::new(move |result, log_entry| {
        // Fill in the model_execution_proto. The info is copied, so the
        // callback still gets it in `result`, as in the C++.
        if let Some(info) = &result.execution_info {
            model_execution_proto.set_model_execution_info((**info).clone());
        }
        match &result.response {
            Ok(any) => {
                if let Some(response) = P::parse_response(any) {
                    model_execution_proto.set_response(response);
                }
            }
            Err(error) => {
                model_execution_proto
                    .model_execution_info_mut()
                    .model_execution_error_enum = error.error() as u32;
            }
        }
        // Drop the ModelQualityLogEntry from the result.
        ModelQualityLogEntry::drop_entry(log_entry);
        callback(result, model_execution_proto);
    });

    // The executor gets the encoded request, as the C++ gets the MessageLite.
    let serialized = SerializedRequest(request.encode());
    executor.execute_model(
        feature,
        &serialized,
        &ModelExecutionOptions {
            execution_timeout,
            service_type,
        },
        internal_callback,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::features::compose::{
        ComposeLoggingData, ComposeRequest_GenerateParams, ComposeRequest_RequestParamsOneof,
    };
    use chromium_proto::components::optimization_guide::proto::model_quality_metadata::ModelExecutionInfo;
    use components_optimization_guide_s3::optimization_guide_model_execution_error::{
        ModelExecutionError, OptimizationGuideModelExecutionError,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The proto and the info of the result, as the callback of the test sees them.
    type CallbackSeen = (ComposeLoggingData, Option<Box<ModelExecutionInfo>>);

    /// Stand-in for the mock executor: it records the feature and the options,
    /// and runs the callback at once with the result it is given.
    struct FakeExecutor {
        result: RefCell<Option<OptimizationGuideModelExecutionResult>>,
        seen_feature: RefCell<Option<ModelBasedCapabilityKey>>,
        seen_service: RefCell<Option<ModelExecutionServiceType>>,
        seen_request: RefCell<Option<Vec<u8>>>,
    }

    impl FakeExecutor {
        fn new(result: OptimizationGuideModelExecutionResult) -> Self {
            Self {
                result: RefCell::new(Some(result)),
                seen_feature: RefCell::new(None),
                seen_service: RefCell::new(None),
                seen_request: RefCell::new(None),
            }
        }
    }

    impl RemoteModelExecutor for FakeExecutor {
        type QualityLogEntry = ModelQualityLogEntry;

        fn execute_model(
            &self,
            feature: ModelBasedCapabilityKey,
            request_metadata: &dyn MessageLite,
            options: &ModelExecutionOptions,
            callback: Box<
                dyn FnOnce(
                    OptimizationGuideModelExecutionResult,
                    Option<Box<ModelQualityLogEntry>>,
                ),
            >,
        ) {
            *self.seen_feature.borrow_mut() = Some(feature);
            *self.seen_service.borrow_mut() = Some(options.service_type);
            *self.seen_request.borrow_mut() = Some(request_metadata.serialize_to_bytes());
            let result = self.result.borrow_mut().take().unwrap_or_default();
            callback(result, None);
        }

        fn start_streaming_session(
            &self,
            _feature: ModelBasedCapabilityKey,
            _options: &components_optimization_guide_s3::remote_model_executor::StreamingModelExecutionOptions,
            _callback: components_optimization_guide_s3::remote_model_executor::OptimizationGuideModelExecutionStreamingCallback,
        ) -> Option<Box<dyn components_optimization_guide_s3::remote_model_executor::RemoteModelExecutionSession>>{
            None
        }

        fn prewarm_model_execution(&self, _feature: ModelBasedCapabilityKey) {}
    }

    fn compose_request() -> ComposeRequest {
        ComposeRequest {
            request_params: Some(ComposeRequest_RequestParamsOneof::GenerateParams(
                ComposeRequest_GenerateParams {
                    user_input: "tab".to_owned(),
                    ..ComposeRequest_GenerateParams::default()
                },
            )),
            ..ComposeRequest::default()
        }
    }

    fn compose_response(output: &str) -> ComposeResponse {
        ComposeResponse {
            output: output.to_owned(),
            ..ComposeResponse::default()
        }
    }

    fn any_wrap(response: &ComposeResponse) -> ProtoAny {
        ProtoAny {
            type_url: Some(
                "type.googleapis.com/optimization_guide.proto.ComposeResponse".to_owned(),
            ),
            value: Some(response.encode()),
            unknown_fields: Vec::new(),
        }
    }

    #[test]
    fn wraps_request_and_fills_proto() {
        let response = compose_response("foo");
        let info = ModelExecutionInfo {
            execution_id: "id".to_owned(),
            ..ModelExecutionInfo::default()
        };
        let executor = FakeExecutor::new(OptimizationGuideModelExecutionResult::new(
            Ok(any_wrap(&response)),
            Some(Box::new(info.clone())),
        ));
        let request = compose_request();
        let seen: Rc<RefCell<Option<CallbackSeen>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&seen);
        execute_model_with_logging::<_, ComposeLoggingData>(
            &executor,
            ModelBasedCapabilityKey::Compose,
            &request,
            None,
            Box::new(move |result, proto| {
                *sink.borrow_mut() = Some((*proto, result.execution_info));
            }),
            ModelExecutionServiceType::Default,
        );
        let (proto, result_info) = seen.borrow_mut().take().expect("callback ran");
        assert_eq!(proto.request.as_ref(), Some(&request));
        assert_eq!(proto.response.as_ref(), Some(&response));
        assert_eq!(proto.model_execution_info.as_ref(), Some(&info));
        // The callback's result keeps the info, as the C++ result does.
        assert_eq!(result_info.as_deref(), Some(&info));
        assert_eq!(*executor.seen_request.borrow(), Some(request.encode()));
        assert_eq!(
            *executor.seen_feature.borrow(),
            Some(ModelBasedCapabilityKey::Compose)
        );
    }

    #[test]
    fn wraps_error_into_error_enum() {
        let executor = FakeExecutor::new(OptimizationGuideModelExecutionResult::new(
            Err(
                OptimizationGuideModelExecutionError::from_model_execution_error(
                    ModelExecutionError::Disabled,
                ),
            ),
            None,
        ));
        let request = compose_request();
        let seen: Rc<RefCell<Option<ComposeLoggingData>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&seen);
        execute_model_with_logging::<_, ComposeLoggingData>(
            &executor,
            ModelBasedCapabilityKey::Compose,
            &request,
            None,
            Box::new(move |_result, proto| {
                *sink.borrow_mut() = Some(*proto);
            }),
            ModelExecutionServiceType::Default,
        );
        let proto = seen.borrow_mut().take().expect("callback ran");
        assert_eq!(proto.request.as_ref(), Some(&request));
        let info = proto
            .model_execution_info
            .expect("info is created for the error");
        assert_eq!(
            info.model_execution_error_enum,
            ModelExecutionError::Disabled as u32
        );
    }

    #[test]
    fn passes_custom_service_type() {
        let executor = FakeExecutor::new(OptimizationGuideModelExecutionResult::default());
        execute_model_with_logging::<_, ComposeLoggingData>(
            &executor,
            ModelBasedCapabilityKey::Compose,
            &compose_request(),
            None,
            Box::new(|_result, _proto| {}),
            ModelExecutionServiceType::PrivateAi,
        );
        assert_eq!(
            *executor.seen_service.borrow(),
            Some(ModelExecutionServiceType::PrivateAi)
        );
    }
}
