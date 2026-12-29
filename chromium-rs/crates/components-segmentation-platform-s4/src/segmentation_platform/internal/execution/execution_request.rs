// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/execution_request.{h,cc}`.

use std::rc::Rc;

use chromium_proto::components::segmentation_platform::public::proto::model_metadata::ModelSource;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_history_s1::input_context::InputContext;
use components_segmentation_platform_s1::public::model_provider::{
    ModelProvider, Request, Response,
};
use components_segmentation_platform_s2::internal::execution::model_execution_status::ModelExecutionStatus;

/// `ModelExecutionResult`: the result of one model execution.
#[derive(Debug)]
pub struct ModelExecutionResult {
    /// The float values are only valid when `status` is `Success`.
    pub scores: Response,
    pub status: ModelExecutionStatus,
    pub inputs: Request,
}

impl ModelExecutionResult {
    /// The successful result: `status` is `Success`.
    pub fn new(inputs: &Request, scores: &Response) -> Self {
        ModelExecutionResult {
            scores: scores.clone(),
            status: ModelExecutionStatus::Success,
            inputs: inputs.clone(),
        }
    }

    /// A result with no scores or inputs, for a failed or skipped execution.
    pub fn with_status(status: ModelExecutionStatus) -> Self {
        ModelExecutionResult {
            scores: Vec::new(),
            status,
            inputs: Vec::new(),
        }
    }
}

/// `ExecutionRequest::ModelExecutionCallback`. The C++ `unique_ptr` argument
/// can be null, so the argument is an `Option`.
pub type ModelExecutionCallback = Box<dyn FnOnce(Option<Box<ModelExecutionResult>>)>;

/// `ExecutionRequest`: a request for model execution.
///
/// The C++ `raw_ptr<ModelProvider>` is a borrowed provider, so it is a
/// reference with the lifetime `'a`.
pub struct ExecutionRequest<'a> {
    /// Required: the segment id to use for model execution.
    pub segment_id: SegmentId,
    /// Required: the model source to use for model execution.
    pub model_source: ModelSource,
    /// The model provider used to execute the model. Null in C++ when unset.
    pub model_provider: Option<&'a dyn ModelProvider>,
    /// Current context of the browser that the feature processor needs for
    /// some of the models.
    pub input_context: Option<Rc<InputContext>>,
    /// Save the result of execution to the database.
    pub save_result_to_db: bool,
    /// Returns the result by callback, for use when `save_result_to_db` is
    /// false. Null in C++ when unset.
    pub callback: Option<ModelExecutionCallback>,
}

impl Default for ExecutionRequest<'_> {
    /// `ExecutionRequest::ExecutionRequest()`: the C++ default values.
    fn default() -> Self {
        ExecutionRequest {
            segment_id: SegmentId::OPTIMIZATION_TARGET_UNKNOWN,
            model_source: ModelSource::UNKNOWN_MODEL_SOURCE,
            model_provider: None,
            input_context: None,
            save_result_to_db: false,
            callback: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_result_success_keeps_inputs_and_scores() {
        let inputs: Request = vec![1.0, 2.0];
        let scores: Response = vec![0.25];
        let result = ModelExecutionResult::new(&inputs, &scores);
        assert_eq!(result.status, ModelExecutionStatus::Success);
        assert_eq!(result.inputs, inputs);
        assert_eq!(result.scores, scores);
    }

    #[test]
    fn execution_result_with_status_is_empty() {
        let result = ModelExecutionResult::with_status(ModelExecutionStatus::SkippedModelNotReady);
        assert_eq!(result.status, ModelExecutionStatus::SkippedModelNotReady);
        assert!(result.inputs.is_empty());
        assert!(result.scores.is_empty());
    }

    #[test]
    fn execution_request_defaults() {
        let request = ExecutionRequest::default();
        assert_eq!(request.segment_id, SegmentId::OPTIMIZATION_TARGET_UNKNOWN);
        assert_eq!(request.model_source, ModelSource::UNKNOWN_MODEL_SOURCE);
        assert!(request.model_provider.is_none());
        assert!(request.input_context.is_none());
        assert!(!request.save_result_to_db);
        assert!(request.callback.is_none());
    }
}
