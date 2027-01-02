// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/compose/type_conversions.h` and
//! `type_conversions.cc`, with its unit tests.
//!
//! The Mojo enums `compose::mojom::StyleModifier`, `InputMode` and
//! `UserFeedback` come from `chrome/common/compose/compose.mojom`, which no
//! crate generates. They are short enums, so they are ported here as they are
//! written in that file. `compose::mojom::ComposeStatus` is in
//! `components-compose-s1`.

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::UserFeedback as ProtoUserFeedback;
use chromium_proto::components::optimization_guide::proto::features::compose::{
    ComposeLength, ComposeTone, ComposeUpfrontInputMode,
};
use components_compose_s1::compose_enums::ComposeStatus;
use components_optimization_guide_s3::optimization_guide_model_execution_error::ModelExecutionError;
use components_optimization_guide_s3::remote_model_executor::OptimizationGuideModelExecutionResult;

/// `compose::mojom::InputMode` from `compose.mojom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    #[default]
    Unset,
    Polish,
    Elaborate,
    Formalize,
}

/// `compose::mojom::StyleModifier` from `compose.mojom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StyleModifier {
    #[default]
    Unset,
    Formal,
    Casual,
    Longer,
    Shorter,
    Retry,
}

/// `compose::mojom::UserFeedback` from `compose.mojom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UserFeedback {
    #[default]
    Unspecified,
    Negative,
    Positive,
}

/// `ComposeLength`: the length modifier of a style modifier. Anything that is
/// not a length maps to `COMPOSE_UNSPECIFIED_LENGTH`.
pub fn compose_length(modifier: StyleModifier) -> ComposeLength {
    match modifier {
        StyleModifier::Shorter => ComposeLength::COMPOSE_SHORTER,
        StyleModifier::Longer => ComposeLength::COMPOSE_LONGER,
        _ => ComposeLength::COMPOSE_UNSPECIFIED_LENGTH,
    }
}

/// `ComposeTone`: the tone modifier of a style modifier. Anything that is not
/// a tone maps to `COMPOSE_UNSPECIFIED_TONE`.
pub fn compose_tone(modifier: StyleModifier) -> ComposeTone {
    match modifier {
        StyleModifier::Casual => ComposeTone::COMPOSE_INFORMAL,
        StyleModifier::Formal => ComposeTone::COMPOSE_FORMAL,
        _ => ComposeTone::COMPOSE_UNSPECIFIED_TONE,
    }
}

/// `ComposeStatusFromOptimizationGuideResult`.
pub fn compose_status_from_optimization_guide_result(
    result: &OptimizationGuideModelExecutionResult,
) -> ComposeStatus {
    let error = match &result.response {
        Ok(_) => return ComposeStatus::Ok,
        Err(error) => error,
    };
    match error.error() {
        ModelExecutionError::Unknown | ModelExecutionError::GenericFailure => {
            ComposeStatus::ServerError
        }
        ModelExecutionError::RequestThrottled => ComposeStatus::RequestThrottled,
        ModelExecutionError::RetryableError => ComposeStatus::RetryableError,
        ModelExecutionError::InvalidRequest => ComposeStatus::InvalidRequest,
        ModelExecutionError::PermissionDenied => ComposeStatus::PermissionDenied,
        ModelExecutionError::NonRetryableError => ComposeStatus::NonRetryableError,
        ModelExecutionError::UnsupportedLanguage => ComposeStatus::UnsupportedLanguage,
        ModelExecutionError::Filtered | ModelExecutionError::ResponseLowQuality => {
            ComposeStatus::Filtered
        }
        ModelExecutionError::Disabled => ComposeStatus::Disabled,
        ModelExecutionError::Cancelled => ComposeStatus::Cancelled,
    }
}

/// `OptimizationFeedbackFromComposeFeedback`.
pub fn optimization_feedback_from_compose_feedback(feedback: UserFeedback) -> ProtoUserFeedback {
    match feedback {
        UserFeedback::Positive => ProtoUserFeedback::USER_FEEDBACK_THUMBS_UP,
        UserFeedback::Negative => ProtoUserFeedback::USER_FEEDBACK_THUMBS_DOWN,
        UserFeedback::Unspecified => ProtoUserFeedback::USER_FEEDBACK_UNSPECIFIED,
    }
}

/// `ComposeUpfrontInputMode`: the mode of the upfront input.
pub fn compose_upfront_input_mode(mode: InputMode) -> ComposeUpfrontInputMode {
    match mode {
        InputMode::Polish => ComposeUpfrontInputMode::COMPOSE_POLISH_MODE,
        InputMode::Elaborate => ComposeUpfrontInputMode::COMPOSE_ELABORATE_MODE,
        InputMode::Formalize => ComposeUpfrontInputMode::COMPOSE_FORMALIZE_MODE,
        InputMode::Unset => ComposeUpfrontInputMode::COMPOSE_UNSPECIFIED_MODE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
    use components_optimization_guide_s3::optimization_guide_model_execution_error::OptimizationGuideModelExecutionError;

    fn test_error_conversion(model_error: ModelExecutionError, expected: ComposeStatus) {
        let result = OptimizationGuideModelExecutionResult::new(
            Err(OptimizationGuideModelExecutionError::from_model_execution_error(model_error)),
            None,
        );
        assert_eq!(
            compose_status_from_optimization_guide_result(&result),
            expected
        );
    }

    #[test]
    fn optimization_guide_has_result() {
        let result = OptimizationGuideModelExecutionResult::new(Ok(ProtoAny::default()), None);
        assert_eq!(
            compose_status_from_optimization_guide_result(&result),
            ComposeStatus::Ok
        );
    }

    #[test]
    fn optimization_guide_errors() {
        test_error_conversion(ModelExecutionError::Unknown, ComposeStatus::ServerError);
        test_error_conversion(
            ModelExecutionError::GenericFailure,
            ComposeStatus::ServerError,
        );
        test_error_conversion(
            ModelExecutionError::RequestThrottled,
            ComposeStatus::RequestThrottled,
        );
        test_error_conversion(
            ModelExecutionError::RetryableError,
            ComposeStatus::RetryableError,
        );
        test_error_conversion(
            ModelExecutionError::InvalidRequest,
            ComposeStatus::InvalidRequest,
        );
        test_error_conversion(
            ModelExecutionError::PermissionDenied,
            ComposeStatus::PermissionDenied,
        );
        test_error_conversion(
            ModelExecutionError::NonRetryableError,
            ComposeStatus::NonRetryableError,
        );
        test_error_conversion(
            ModelExecutionError::UnsupportedLanguage,
            ComposeStatus::UnsupportedLanguage,
        );
        test_error_conversion(ModelExecutionError::Filtered, ComposeStatus::Filtered);
        test_error_conversion(ModelExecutionError::Disabled, ComposeStatus::Disabled);
        test_error_conversion(ModelExecutionError::Cancelled, ComposeStatus::Cancelled);
    }
}
