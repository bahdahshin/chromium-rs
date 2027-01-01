// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/compose/core/browser/compose_features.{h,cc}`.
//!
//! Each feature has the name of its C++ constant without the `k`, unless the
//! C++ gives another name.

use chromium_base::feature::Feature;

/// `features::kComposeInputParams`.
pub const COMPOSE_INPUT_PARAMS: Feature = Feature {
    name: "ComposeInputParams",
    enabled_by_default: false,
};

/// `features::kComposeInnerText`.
pub const COMPOSE_INNER_TEXT: Feature = Feature {
    name: "ComposeInnerText",
    enabled_by_default: true,
};

/// `features::kComposeAXSnapshot`.
pub const COMPOSE_AX_SNAPSHOT: Feature = Feature {
    name: "ComposeAXSnapshot",
    enabled_by_default: false,
};

/// `features::kComposeAutoSubmit`.
pub const COMPOSE_AUTO_SUBMIT: Feature = Feature {
    name: "ComposeAutoSubmit",
    enabled_by_default: false,
};

/// `features::kComposeEligible`.
pub const COMPOSE_ELIGIBLE: Feature = Feature {
    name: "ComposeEligible",
    enabled_by_default: true,
};

/// `features::kEnableComposeSavedStateNudge`.
pub const ENABLE_COMPOSE_SAVED_STATE_NUDGE: Feature = Feature {
    name: "ComposeNudge",
    enabled_by_default: true,
};

/// `features::kEnableComposeProactiveNudge`.
pub const ENABLE_COMPOSE_PROACTIVE_NUDGE: Feature = Feature {
    name: "ComposeProactiveNudge",
    enabled_by_default: true,
};

/// `features::kEnableComposeWebUIAnimations`.
pub const ENABLE_COMPOSE_WEB_UI_ANIMATIONS: Feature = Feature {
    name: "ComposeWebUIAnimations",
    enabled_by_default: false,
};

/// `features::kEnableComposeOnDeviceDogfoodFooter`.
pub const ENABLE_COMPOSE_ON_DEVICE_DOGFOOD_FOOTER: Feature = Feature {
    name: "EnableComposeOnDeviceDogfoodFooter",
    enabled_by_default: false,
};

/// `features::kComposeUiParams`.
pub const COMPOSE_UI_PARAMS: Feature = Feature {
    name: "ComposeUiParams",
    enabled_by_default: false,
};

/// `features::kComposeRequestLatencyTimeout`.
pub const COMPOSE_REQUEST_LATENCY_TIMEOUT: Feature = Feature {
    name: "ComposeRequestLatencyTimeout",
    enabled_by_default: true,
};

/// `features::kEnableNudgeForUnspecifiedHint`.
pub const ENABLE_NUDGE_FOR_UNSPECIFIED_HINT: Feature = Feature {
    name: "ComposeEnableNudgeForUnspecifiedHint",
    enabled_by_default: false,
};

/// `features::kHappinessTrackingSurveysForComposeAcceptance`.
pub const HAPPINESS_TRACKING_SURVEYS_FOR_COMPOSE_ACCEPTANCE: Feature = Feature {
    name: "HappinessTrackingSurveysForComposeAcceptance",
    enabled_by_default: false,
};

/// `features::kHappinessTrackingSurveysForComposeClose`.
pub const HAPPINESS_TRACKING_SURVEYS_FOR_COMPOSE_CLOSE: Feature = Feature {
    name: "HappinessTrackingSurveysForComposeClose",
    enabled_by_default: false,
};

/// `features::kHappinessTrackingSurveysForComposeNudgeClose`.
pub const HAPPINESS_TRACKING_SURVEYS_FOR_COMPOSE_NUDGE_CLOSE: Feature = Feature {
    name: "HappinessTrackingSurveysForComposeNudgeClose",
    enabled_by_default: false,
};

/// `features::kComposeHideComposeNudgesAsynchronously`.
pub const COMPOSE_HIDE_COMPOSE_NUDGES_ASYNCHRONOUSLY: Feature = Feature {
    name: "ComposeHideComposeNudgesAsynchronously",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use super::*;

    /// The default state of a feature, read at run time.
    fn default_state(feature: &Feature) -> bool {
        feature.enabled_by_default
    }

    #[test]
    fn names_and_defaults_match_the_cpp_declarations() {
        assert_eq!(COMPOSE_INPUT_PARAMS.name, "ComposeInputParams");
        assert!(!default_state(&COMPOSE_INPUT_PARAMS));
        assert_eq!(COMPOSE_INNER_TEXT.name, "ComposeInnerText");
        assert!(default_state(&COMPOSE_INNER_TEXT));
        assert_eq!(ENABLE_COMPOSE_SAVED_STATE_NUDGE.name, "ComposeNudge");
        assert!(default_state(&ENABLE_COMPOSE_SAVED_STATE_NUDGE));
        assert_eq!(
            ENABLE_NUDGE_FOR_UNSPECIFIED_HINT.name,
            "ComposeEnableNudgeForUnspecifiedHint"
        );
        assert!(!default_state(&ENABLE_NUDGE_FOR_UNSPECIFIED_HINT));
        assert_eq!(
            COMPOSE_HIDE_COMPOSE_NUDGES_ASYNCHRONOUSLY.name,
            "ComposeHideComposeNudgesAsynchronously"
        );
        assert!(default_state(&COMPOSE_HIDE_COMPOSE_NUDGES_ASYNCHRONOUSLY));
    }
}
