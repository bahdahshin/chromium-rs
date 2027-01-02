// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/events/ozone/features.h` and `features.cc`.
//!
//! C++ `base::Feature` objects are global. Here each one is a `static`, and
//! its state is read from an explicit `FeatureList`, as in `chromium-base`.

use chromium_base::feature::{Feature, FeatureParam};

/// `ui::kEnableHeuristicPalmDetectionFilter`.
pub static ENABLE_HEURISTIC_PALM_DETECTION_FILTER: Feature = Feature {
    name: "EnableHeuristicPalmDetectionFilter",
    enabled_by_default: false,
};

/// `ui::kEnableKeyboardUsedPalmSuppression`.
pub static ENABLE_KEYBOARD_USED_PALM_SUPPRESSION: Feature = Feature {
    name: "EnableKeyboardUsedPalmSuppression",
    enabled_by_default: false,
};

/// `ui::kEnableNeuralPalmDetectionFilter`.
pub static ENABLE_NEURAL_PALM_DETECTION_FILTER: Feature = Feature {
    name: "EnableNeuralPalmDetectionFilter",
    enabled_by_default: false,
};

/// `ui::kNeuralPalmRadiusPolynomial`: a string parameter, empty by default.
pub static NEURAL_PALM_RADIUS_POLYNOMIAL: FeatureParam<&'static str> = FeatureParam {
    feature: &ENABLE_NEURAL_PALM_DETECTION_FILTER,
    name: "neural_palm_radius_polynomial",
    default: "",
};

/// `ui::kNeuralPalmModelVersion`: a string parameter, empty by default.
pub static NEURAL_PALM_MODEL_VERSION: FeatureParam<&'static str> = FeatureParam {
    feature: &ENABLE_NEURAL_PALM_DETECTION_FILTER,
    name: "neural_palm_model_version",
    default: "",
};

/// `ui::kHeuristicCancelThresholdSeconds`.
pub static HEURISTIC_CANCEL_THRESHOLD_SECONDS: FeatureParam<f64> = FeatureParam {
    feature: &ENABLE_HEURISTIC_PALM_DETECTION_FILTER,
    name: "heuristic_palm_cancel_threshold_seconds",
    default: 0.4,
};

/// `ui::kHeuristicHoldThresholdSeconds`.
pub static HEURISTIC_HOLD_THRESHOLD_SECONDS: FeatureParam<f64> = FeatureParam {
    feature: &ENABLE_HEURISTIC_PALM_DETECTION_FILTER,
    name: "heuristic_palm_hold_threshold_seconds",
    default: 1.0,
};

/// `ui::kHeuristicStrokeCount`.
pub static HEURISTIC_STROKE_COUNT: FeatureParam<i32> = FeatureParam {
    feature: &ENABLE_HEURISTIC_PALM_DETECTION_FILTER,
    name: "heuristic_palm_stroke_count",
    default: 0,
};

/// `ui::kLibinputHandleTouchpad`: controls whether libinput is used to handle
/// touchpad.
pub static LIBINPUT_HANDLE_TOUCHPAD: Feature = Feature {
    name: "LibinputHandleTouchpad",
    enabled_by_default: false,
};

/// `ui::kEnableFakeMouseHeuristic`.
pub static ENABLE_FAKE_MOUSE_HEURISTIC: Feature = Feature {
    name: "EnableFakeMouseHeuristic",
    enabled_by_default: true,
};

/// `ui::kExcludeEvdevDispatchFromSafetyChecks`: when enabled, excludes input
/// event dispatch in `EventFactoryEvdev` from PartitionAlloc safety checks.
pub static EXCLUDE_EVDEV_DISPATCH_FROM_SAFETY_CHECKS: Feature = Feature {
    name: "ExcludeEvdevDispatchFromSafetyChecks",
    enabled_by_default: false,
};

/// `ui::kEnableInputEventLogging`.
pub static ENABLE_INPUT_EVENT_LOGGING: Feature = Feature {
    name: "EnableInputEventLogging",
    enabled_by_default: false,
};

/// `ui::kOzoneNNPalmSwitchName`.
pub const OZONE_NN_PALM_SWITCH_NAME: &str = "ozone-nnpalm-properties";
/// `ui::kOzoneNNPalmTouchCompatibleProperty`.
pub const OZONE_NN_PALM_TOUCH_COMPATIBLE_PROPERTY: &str = "touch-compatible";
/// `ui::kOzoneNNPalmModelVersionProperty`.
pub const OZONE_NN_PALM_MODEL_VERSION_PROPERTY: &str = "model";
/// `ui::kOzoneNNPalmRadiusPolynomialProperty`.
pub const OZONE_NN_PALM_RADIUS_POLYNOMIAL_PROPERTY: &str = "radius-polynomial";

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn default_states_match_cc() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&ENABLE_HEURISTIC_PALM_DETECTION_FILTER));
        assert!(!features.is_enabled(&ENABLE_KEYBOARD_USED_PALM_SUPPRESSION));
        assert!(!features.is_enabled(&ENABLE_NEURAL_PALM_DETECTION_FILTER));
        assert!(!features.is_enabled(&LIBINPUT_HANDLE_TOUCHPAD));
        assert!(features.is_enabled(&ENABLE_FAKE_MOUSE_HEURISTIC));
        assert!(!features.is_enabled(&EXCLUDE_EVDEV_DISPATCH_FROM_SAFETY_CHECKS));
        assert!(!features.is_enabled(&ENABLE_INPUT_EVENT_LOGGING));
    }

    #[test]
    fn feature_names_have_no_k_prefix() {
        assert_eq!(
            ENABLE_HEURISTIC_PALM_DETECTION_FILTER.name,
            "EnableHeuristicPalmDetectionFilter"
        );
        assert_eq!(LIBINPUT_HANDLE_TOUCHPAD.name, "LibinputHandleTouchpad");
        assert_eq!(ENABLE_FAKE_MOUSE_HEURISTIC.name, "EnableFakeMouseHeuristic");
    }

    #[test]
    fn heuristic_params_have_defaults() {
        let features = FeatureList::default();
        assert_eq!(HEURISTIC_CANCEL_THRESHOLD_SECONDS.get(&features), 0.4);
        assert_eq!(HEURISTIC_HOLD_THRESHOLD_SECONDS.get(&features), 1.0);
        assert_eq!(HEURISTIC_STROKE_COUNT.get(&features), 0);
        assert_eq!(NEURAL_PALM_MODEL_VERSION.get_string(&features), "");
        assert_eq!(NEURAL_PALM_RADIUS_POLYNOMIAL.get_string(&features), "");
    }

    #[test]
    fn heuristic_params_read_from_feature_list() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_HEURISTIC_PALM_DETECTION_FILTER, true);
        features.set_param(
            &ENABLE_HEURISTIC_PALM_DETECTION_FILTER,
            "heuristic_palm_stroke_count",
            "3",
        );
        features.set_param(
            &ENABLE_HEURISTIC_PALM_DETECTION_FILTER,
            "heuristic_palm_cancel_threshold_seconds",
            "0.25",
        );
        assert_eq!(HEURISTIC_STROKE_COUNT.get(&features), 3);
        assert_eq!(HEURISTIC_CANCEL_THRESHOLD_SECONDS.get(&features), 0.25);
        assert_eq!(HEURISTIC_HOLD_THRESHOLD_SECONDS.get(&features), 1.0);
    }

    #[test]
    fn neural_params_read_from_feature_list() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_NEURAL_PALM_DETECTION_FILTER, true);
        features.set_param(
            &ENABLE_NEURAL_PALM_DETECTION_FILTER,
            "neural_palm_model_version",
            "v2",
        );
        assert_eq!(NEURAL_PALM_MODEL_VERSION.get_string(&features), "v2");
        assert_eq!(NEURAL_PALM_RADIUS_POLYNOMIAL.get_string(&features), "");
    }

    #[test]
    fn property_names() {
        assert_eq!(OZONE_NN_PALM_SWITCH_NAME, "ozone-nnpalm-properties");
        assert_eq!(OZONE_NN_PALM_TOUCH_COMPATIBLE_PROPERTY, "touch-compatible");
        assert_eq!(OZONE_NN_PALM_MODEL_VERSION_PROPERTY, "model");
        assert_eq!(
            OZONE_NN_PALM_RADIUS_POLYNOMIAL_PROPERTY,
            "radius-polynomial"
        );
    }
}
