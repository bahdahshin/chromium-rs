// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_features.h`
//! and `on_device_features.cc`.

use std::collections::BTreeSet;

use chromium_mojom::components::optimization_guide::public::mojom::model_broker::OnDeviceFeature;
use chromium_proto::components::optimization_guide::proto::model_execution::ModelExecutionFeature;

/// `OnDeviceFeatureSet`: `base::EnumSet<mojom::OnDeviceFeature>` over
/// `kMinValue..=kMaxValue`. An ordered set gives the same membership, and the
/// same iteration order as the enum values, as `EnumSet` does.
pub type OnDeviceFeatureSet = BTreeSet<OnDeviceFeature>;

/// `GetVariantName`: the name to use in histogram variants for this feature.
pub fn get_variant_name(feature: OnDeviceFeature) -> &'static str {
    match feature {
        OnDeviceFeature::kCompose => "Compose",
        OnDeviceFeature::kTest => "Test",
        OnDeviceFeature::kPromptApi => "PromptApi",
        OnDeviceFeature::kHistorySearch => "HistorySearch",
        OnDeviceFeature::kSummarize => "Summarize",
        OnDeviceFeature::kHistoryQueryIntent => "HistoryQueryIntent",
        OnDeviceFeature::kScamDetection => "ScamDetection",
        OnDeviceFeature::kPermissionsAi => "PermissionsAi",
        OnDeviceFeature::kProofreaderApi => "ProofreaderApi",
        OnDeviceFeature::kWritingAssistanceApi => "WritingAssistanceApi",
        OnDeviceFeature::kOnDeviceSpeechRecognition => "OnDeviceSpeechRecognition",
        OnDeviceFeature::kSpeechRecognitionSmallExpertModel => "SpeechRecognitionSmallExpertModel",
    }
}

/// `ToModelExecutionFeatureProto`: the ModelExecutionFeature that is used for
/// this feature key.
pub fn to_model_execution_feature_proto(feature: OnDeviceFeature) -> ModelExecutionFeature {
    match feature {
        OnDeviceFeature::kCompose => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_COMPOSE,
        OnDeviceFeature::kTest => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_TEST,
        OnDeviceFeature::kPromptApi => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_PROMPT_API,
        OnDeviceFeature::kSummarize => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_SUMMARIZE,
        OnDeviceFeature::kHistorySearch => {
            ModelExecutionFeature::MODEL_EXECUTION_FEATURE_HISTORY_SEARCH
        }
        OnDeviceFeature::kHistoryQueryIntent => {
            ModelExecutionFeature::MODEL_EXECUTION_FEATURE_HISTORY_QUERY_INTENT
        }
        OnDeviceFeature::kScamDetection => {
            ModelExecutionFeature::MODEL_EXECUTION_FEATURE_SCAM_DETECTION
        }
        OnDeviceFeature::kPermissionsAi => {
            ModelExecutionFeature::MODEL_EXECUTION_FEATURE_PERMISSIONS_AI
        }
        OnDeviceFeature::kProofreaderApi => {
            ModelExecutionFeature::MODEL_EXECUTION_FEATURE_PROOFREADER_API
        }
        OnDeviceFeature::kWritingAssistanceApi => {
            ModelExecutionFeature::MODEL_EXECUTION_FEATURE_WRITING_ASSISTANCE_API
        }
        OnDeviceFeature::kOnDeviceSpeechRecognition => {
            ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ON_DEVICE_SPEECH_RECOGNITION
        }
        OnDeviceFeature::kSpeechRecognitionSmallExpertModel => {
            ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ON_DEVICE_SPEECH_RECOGNITION_TINY_GEMMA
        }
    }
}

/// `ToOnDeviceFeature`: the feature key for this ModelExecutionFeature, or
/// `None` if there is none.
pub fn to_on_device_feature(feature: ModelExecutionFeature) -> Option<OnDeviceFeature> {
    OnDeviceFeature::ALL
        .iter()
        .copied()
        .find(|candidate| to_model_execution_feature_proto(*candidate) == feature)
}

/// `ToUseCaseName`: the use case name of a feature.
pub fn to_use_case_name(feature: OnDeviceFeature) -> &'static str {
    match feature {
        OnDeviceFeature::kCompose => "compose",
        OnDeviceFeature::kTest => "test",
        OnDeviceFeature::kPromptApi => "prompt_api",
        OnDeviceFeature::kHistorySearch => "history_search",
        OnDeviceFeature::kSummarize => "summarizer_api",
        OnDeviceFeature::kHistoryQueryIntent => "history_query_intent",
        OnDeviceFeature::kScamDetection => "scam_detection",
        OnDeviceFeature::kPermissionsAi => "permissions_ai",
        OnDeviceFeature::kWritingAssistanceApi => "writing_assistance_api",
        OnDeviceFeature::kProofreaderApi => "proofreader_api",
        OnDeviceFeature::kOnDeviceSpeechRecognition => "speech_recognition",
        OnDeviceFeature::kSpeechRecognitionSmallExpertModel => {
            "speech_recognition_small_expert_model"
        }
    }
}

/// `GetFeatureForUseCase`: the feature that maps to `use_case_name`, or `None`.
///
/// Each feature is stored under its use case name, and a later feature with
/// the same name replaces an earlier one, as `map[name] = feature` does.
pub fn get_feature_for_use_case(use_case_name: &str) -> Option<OnDeviceFeature> {
    OnDeviceFeature::ALL
        .iter()
        .copied()
        .rfind(|feature| to_use_case_name(*feature) == use_case_name)
}
