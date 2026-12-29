// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/public/cpp/features.h` and `features.cc`.
//!
//! C++ reads feature state from the global `base::FeatureList`. Here the state
//! is passed in as a [`FeatureList`].

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureList, FeatureParam};

/// `on_device_model::features::ConversationModel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConversationModel {
    All,
    Legacy,
    Gemma4,
}

pub static AI_API_FOUNDATIONAL_MODEL: Feature = Feature {
    name: "AIApiFoundationalModel",
    enabled_by_default: false,
};

/// Whether the Gemma 4 model is enabled: the feature is on and its
/// `model_version` parameter is `v4`.
pub fn is_gemma4_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&AI_API_FOUNDATIONAL_MODEL)
        && features.param(&AI_API_FOUNDATIONAL_MODEL, "model_version") == Some("v4")
}

pub static USE_FAKE_CHROME_ML: Feature = Feature {
    name: "UseFakeChromeML",
    enabled_by_default: false,
};

pub static ON_DEVICE_MODEL_FORCE_CPU_BACKEND: Feature = Feature {
    name: "OnDeviceModelForceCpuBackend",
    enabled_by_default: false,
};

pub static ON_DEVICE_MODEL_CPU_BACKEND: Feature = Feature {
    name: "OnDeviceModelCpuBackend",
    enabled_by_default: true,
};

pub static ON_DEVICE_MODEL_CONVERSATION_BACKEND: Feature = Feature {
    name: "OnDeviceModelConversationBackend",
    enabled_by_default: true,
};

const CONVERSATION_MODEL_OPTIONS: &[(&str, ConversationModel)] = &[
    ("all", ConversationModel::All),
    ("legacy", ConversationModel::Legacy),
    ("gemma4", ConversationModel::Gemma4),
];

pub static ON_DEVICE_MODEL_CONVERSATION_MODEL: EnumFeatureParam<ConversationModel> =
    EnumFeatureParam {
        feature: &ON_DEVICE_MODEL_CONVERSATION_BACKEND,
        name: "model",
        default: ConversationModel::All,
        options: CONVERSATION_MODEL_OPTIONS,
    };

/// Whether the conversation backend is used, given the feature state and the
/// `model` parameter.
pub fn is_conversation_backend_enabled(features: &FeatureList) -> bool {
    if !features.is_enabled(&ON_DEVICE_MODEL_CONVERSATION_BACKEND) {
        return false;
    }
    match ON_DEVICE_MODEL_CONVERSATION_MODEL.get(features) {
        ConversationModel::All => true,
        ConversationModel::Legacy => !is_gemma4_enabled(features),
        ConversationModel::Gemma4 => is_gemma4_enabled(features),
    }
}

pub static ON_DEVICE_MODEL_GPU_PROGRAM_CACHE: Feature = Feature {
    name: "OnDeviceModelGpuProgramCache",
    enabled_by_default: true,
};

pub static ON_DEVICE_MODEL_GPU_WEIGHT_CACHE: Feature = Feature {
    name: "OnDeviceModelGpuWeightCache",
    enabled_by_default: true,
};

pub static ON_DEVICE_MODEL_SPECULATIVE_DECODING: Feature = Feature {
    name: "OnDeviceModelSpeculativeDecoding",
    enabled_by_default: false,
};

pub static ON_DEVICE_MODEL_AUDIO_CPU_THREADS: Feature = Feature {
    name: "OnDeviceModelAudioCpuThreads",
    enabled_by_default: false,
};

pub static ON_DEVICE_MODEL_AUDIO_CPU_NUM_THREADS: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_AUDIO_CPU_THREADS,
    name: "num_threads",
    default: 0,
};

pub static ON_DEVICE_MODEL_ASR_DECODER_PREFILL: Feature = Feature {
    name: "OnDeviceModelAsrDecoderPrefill",
    enabled_by_default: false,
};

pub static ON_DEVICE_MODEL_ASR_DECODER_PREFILL_BACKOFF: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_ASR_DECODER_PREFILL,
    name: "decoder_prefill_backoff",
    default: -1,
};

pub static ON_DEVICE_MODEL_ASR_TOKEN_STABILITY: Feature = Feature {
    name: "OnDeviceModelAsrTokenStability",
    enabled_by_default: false,
};

pub static ON_DEVICE_MODEL_ASR_INTERIM_TOKEN_HOLDBACK: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_ASR_TOKEN_STABILITY,
    name: "interim_token_holdback",
    default: 0,
};

pub static ON_DEVICE_MODEL_ASR_INTERIM_RELEASE_SILENCE_MS: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_ASR_TOKEN_STABILITY,
    name: "interim_release_silence_ms",
    default: 0,
};

pub static ON_DEVICE_MODEL_ASR_INTERIM_STABILITY_STEPS: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_ASR_TOKEN_STABILITY,
    name: "interim_stability_steps",
    default: 0,
};

pub static ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING: Feature = Feature {
    name: "OnDeviceModelAsrSpeculativeDecoding",
    enabled_by_default: false,
};

pub static ON_DEVICE_MODEL_ASR_ENABLE_DRAFT_VERIFICATION: FeatureParam<bool> = FeatureParam {
    feature: &ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING,
    name: "enable_draft_verification",
    default: true,
};

pub static ON_DEVICE_MODEL_ASR_INTERIM_DECODER_PREFILL_BACKOFF: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING,
    name: "decoder_prefill_backoff",
    default: -1,
};

pub static ON_DEVICE_MODEL_ASR_FINAL_DECODER_PREFILL_BACKOFF: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_ASR_SPECULATIVE_DECODING,
    name: "final_decoder_prefill_backoff",
    default: -2,
};

pub static TEXT_SAFETY_SCAN_LANGUAGE_DETECTION: Feature = Feature {
    name: "TextSafetyScanLanguageDetection",
    enabled_by_default: false,
};

pub static ON_DEVICE_MODEL_PERFORMANCE_PARAMS: Feature = Feature {
    name: "OnDeviceModelPerformanceParams",
    enabled_by_default: true,
};

pub static PERFORMANCE_CLASS_LIST_FOR_ON_DEVICE_MODEL: FeatureParam<&'static str> = FeatureParam {
    feature: &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
    name: "compatible_on_device_performance_classes",
    default: "3,4,5,6",
};

pub static LOW_TIER_PERFORMANCE_CLASS_LIST_FOR_ON_DEVICE_MODEL: FeatureParam<&'static str> =
    FeatureParam {
        feature: &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
        name: "compatible_low_tier_on_device_performance_classes",
        default: "3,4",
    };

pub static PERFORMANCE_CLASS_LIST_FOR_IMAGE_INPUT: FeatureParam<&'static str> = FeatureParam {
    feature: &ON_DEVICE_MODEL_PERFORMANCE_PARAMS,
    name: "compatible_on_device_performance_classes_image_input",
    default: "3,4,5,6",
};

/// `GetOnDeviceModelDefaultTopK()`.
pub const fn get_on_device_model_default_top_k() -> i32 {
    64
}

/// `GetOnDeviceModelMaxTopK()`.
pub const fn get_on_device_model_max_top_k() -> i32 {
    128
}

/// `GetOnDeviceModelDefaultTemperature()`.
pub const fn get_on_device_model_default_temperature() -> f64 {
    1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_without_overrides() {
        let features = FeatureList::default();
        assert!(!is_gemma4_enabled(&features));
        assert!(is_conversation_backend_enabled(&features));
        assert_eq!(
            ON_DEVICE_MODEL_CONVERSATION_MODEL.get(&features),
            ConversationModel::All
        );
        assert_eq!(ON_DEVICE_MODEL_AUDIO_CPU_NUM_THREADS.get(&features), 0);
        assert_eq!(
            ON_DEVICE_MODEL_ASR_FINAL_DECODER_PREFILL_BACKOFF.get(&features),
            -2
        );
        assert_eq!(
            PERFORMANCE_CLASS_LIST_FOR_ON_DEVICE_MODEL.get_string(&features),
            "3,4,5,6"
        );
        assert_eq!(
            LOW_TIER_PERFORMANCE_CLASS_LIST_FOR_ON_DEVICE_MODEL.get_string(&features),
            "3,4"
        );
    }

    #[test]
    fn gemma4_needs_version_parameter() {
        let mut features = FeatureList::default();
        features.set_enabled(&AI_API_FOUNDATIONAL_MODEL, true);
        assert!(!is_gemma4_enabled(&features));
        features.set_param(&AI_API_FOUNDATIONAL_MODEL, "model_version", "v4");
        assert!(is_gemma4_enabled(&features));
    }

    #[test]
    fn conversation_model_selects_backend() {
        let mut features = FeatureList::default();
        features.set_param(&ON_DEVICE_MODEL_CONVERSATION_BACKEND, "model", "legacy");
        assert!(is_conversation_backend_enabled(&features));
        features.set_enabled(&AI_API_FOUNDATIONAL_MODEL, true);
        features.set_param(&AI_API_FOUNDATIONAL_MODEL, "model_version", "v4");
        assert!(!is_conversation_backend_enabled(&features));
        features.set_param(&ON_DEVICE_MODEL_CONVERSATION_BACKEND, "model", "gemma4");
        assert!(is_conversation_backend_enabled(&features));
        features.set_enabled(&ON_DEVICE_MODEL_CONVERSATION_BACKEND, false);
        assert!(!is_conversation_backend_enabled(&features));
    }

    #[test]
    fn sampling_defaults() {
        assert_eq!(get_on_device_model_default_top_k(), 64);
        assert_eq!(get_on_device_model_max_top_k(), 128);
        assert_eq!(get_on_device_model_default_temperature(), 1.0);
    }

    fn conversation_model(features: &FeatureList) -> ConversationModel {
        ON_DEVICE_MODEL_CONVERSATION_MODEL.get(features)
    }

    #[test]
    fn conversation_backend_enabled_by_default() {
        let features = FeatureList::default();
        assert!(is_conversation_backend_enabled(&features));
        assert_eq!(conversation_model(&features), ConversationModel::All);
    }

    #[test]
    fn conversation_backend_disabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&ON_DEVICE_MODEL_CONVERSATION_BACKEND, false);
        assert!(!is_conversation_backend_enabled(&features));
    }

    #[test]
    fn conversation_backend_all_with_gemma4() {
        let mut features = FeatureList::default();
        features.set_param(&ON_DEVICE_MODEL_CONVERSATION_BACKEND, "model", "all");
        features.set_enabled(&AI_API_FOUNDATIONAL_MODEL, true);
        features.set_param(&AI_API_FOUNDATIONAL_MODEL, "model_version", "v4");
        assert_eq!(conversation_model(&features), ConversationModel::All);
        assert!(is_conversation_backend_enabled(&features));
    }

    #[test]
    fn conversation_backend_legacy() {
        let mut features = FeatureList::default();
        features.set_param(&ON_DEVICE_MODEL_CONVERSATION_BACKEND, "model", "legacy");
        assert_eq!(conversation_model(&features), ConversationModel::Legacy);
        assert!(is_conversation_backend_enabled(&features));

        // Enabling the foundational model without model_version=v4 is not Gemma 4.
        let mut features = FeatureList::default();
        features.set_param(&ON_DEVICE_MODEL_CONVERSATION_BACKEND, "model", "legacy");
        features.set_enabled(&AI_API_FOUNDATIONAL_MODEL, true);
        assert!(is_conversation_backend_enabled(&features));

        features.set_param(&AI_API_FOUNDATIONAL_MODEL, "model_version", "v4");
        assert!(!is_conversation_backend_enabled(&features));
    }

    #[test]
    fn conversation_backend_gemma4() {
        let mut features = FeatureList::default();
        features.set_param(&ON_DEVICE_MODEL_CONVERSATION_BACKEND, "model", "gemma4");
        assert_eq!(conversation_model(&features), ConversationModel::Gemma4);
        assert!(!is_conversation_backend_enabled(&features));

        // Enabling the foundational model without model_version=v4 is not Gemma 4.
        features.set_enabled(&AI_API_FOUNDATIONAL_MODEL, true);
        assert!(!is_conversation_backend_enabled(&features));

        features.set_param(&AI_API_FOUNDATIONAL_MODEL, "model_version", "v4");
        assert!(is_conversation_backend_enabled(&features));
    }

    #[test]
    fn conversation_backend_default_all() {
        let mut features = FeatureList::default();
        features.set_enabled(&ON_DEVICE_MODEL_CONVERSATION_BACKEND, true);
        assert_eq!(conversation_model(&features), ConversationModel::All);
        assert!(is_conversation_backend_enabled(&features));
    }
}
