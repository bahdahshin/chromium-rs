// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ai/features.h` and `features.cc`.

use chromium_base::feature::{Feature, FeatureParam};

/// `features::kAILanguageModelOverrideConfiguration`.
pub static AI_LANGUAGE_MODEL_OVERRIDE_CONFIGURATION: Feature = Feature {
    name: "AILanguageModelOverrideConfiguration",
    enabled_by_default: true,
};

/// `features::kAILanguageModelOverrideConfigurationOutputBuffer`: the number of
/// tokens to keep free for output, default 1024.
pub static AI_LANGUAGE_MODEL_OVERRIDE_CONFIGURATION_OUTPUT_BUFFER: FeatureParam<i32> =
    FeatureParam {
        feature: &AI_LANGUAGE_MODEL_OVERRIDE_CONFIGURATION,
        name: "ai_language_model_output_buffer",
        default: 1024,
    };

/// `features::kAILanguageModelRepetitionGuard`.
pub static AI_LANGUAGE_MODEL_REPETITION_GUARD: Feature = Feature {
    name: "AILanguageModelRepetitionGuard",
    enabled_by_default: true,
};

/// `features::kAILanguageModelRepetitionGuardHalt`: whether to cancel a
/// repeating response. Default false.
pub static AI_LANGUAGE_MODEL_REPETITION_GUARD_HALT: FeatureParam<bool> = FeatureParam {
    feature: &AI_LANGUAGE_MODEL_REPETITION_GUARD,
    name: "halt",
    default: false,
};

/// `features::kAILanguageModelRepetitionGuardMinRepeatBytes`: default 20.
pub static AI_LANGUAGE_MODEL_REPETITION_GUARD_MIN_REPEAT_BYTES: FeatureParam<i32> = FeatureParam {
    feature: &AI_LANGUAGE_MODEL_REPETITION_GUARD,
    name: "min_repeat_bytes",
    default: 20,
};

/// `features::kAILanguageModelRepetitionGuardMinConsecutiveRepeats`: default 5.
pub static AI_LANGUAGE_MODEL_REPETITION_GUARD_MIN_CONSECUTIVE_REPEATS: FeatureParam<i32> =
    FeatureParam {
        feature: &AI_LANGUAGE_MODEL_REPETITION_GUARD,
        name: "min_consecutive_repeats",
        default: 5,
    };

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&AI_LANGUAGE_MODEL_OVERRIDE_CONFIGURATION));
        assert_eq!(
            1024,
            AI_LANGUAGE_MODEL_OVERRIDE_CONFIGURATION_OUTPUT_BUFFER.get(&features)
        );
        assert!(features.is_enabled(&AI_LANGUAGE_MODEL_REPETITION_GUARD));
        assert!(!AI_LANGUAGE_MODEL_REPETITION_GUARD_HALT.get(&features));
        assert_eq!(
            20,
            AI_LANGUAGE_MODEL_REPETITION_GUARD_MIN_REPEAT_BYTES.get(&features)
        );
        assert_eq!(
            5,
            AI_LANGUAGE_MODEL_REPETITION_GUARD_MIN_CONSECUTIVE_REPEATS.get(&features)
        );
    }

    #[test]
    fn params_follow_the_feature_state() {
        let mut features = FeatureList::default();
        features.set_param(&AI_LANGUAGE_MODEL_REPETITION_GUARD, "halt", "true");
        assert!(AI_LANGUAGE_MODEL_REPETITION_GUARD_HALT.get(&features));
        // The parameter is read only while the feature is on.
        features.set_enabled(&AI_LANGUAGE_MODEL_REPETITION_GUARD, false);
        assert!(!AI_LANGUAGE_MODEL_REPETITION_GUARD_HALT.get(&features));
        features.set_param(&AI_LANGUAGE_MODEL_REPETITION_GUARD, "min_repeat_bytes", "x");
        assert_eq!(
            20,
            AI_LANGUAGE_MODEL_REPETITION_GUARD_MIN_REPEAT_BYTES.get(&features)
        );
    }
}
