// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/features.{h,cc}`: the feature
//! flags and parameters of the Multistep Filter.
//!
//! The C++ `base::FeatureList` is global. Here the feature list is passed to
//! each getter of [`FeatureParam`].
//!
//! The parameter name of a four-argument `BASE_FEATURE_PARAM` is the name of
//! the C++ variable without its leading `k`, as the C++ macro makes it.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `multistep_filter::kMultistepFilter`.
pub static MULTISTEP_FILTER: Feature = Feature {
    name: "MultistepFilter",
    enabled_by_default: false,
};

/// `multistep_filter::kMultistepFilterSuggestionMaxCandidates`: the maximum
/// number of `FilterAnnotation` candidates to process when generating
/// suggestions.
pub static MULTISTEP_FILTER_SUGGESTION_MAX_CANDIDATES: FeatureParam<usize> = FeatureParam {
    feature: &MULTISTEP_FILTER,
    name: "suggestion_max_candidates",
    default: 10,
};

/// `multistep_filter::kMultistepFilterMaxFacetsShownUkmClampingLimit`.
pub static MULTISTEP_FILTER_MAX_FACETS_SHOWN_UKM_CLAMPING_LIMIT: FeatureParam<usize> =
    FeatureParam {
        feature: &MULTISTEP_FILTER,
        name: "max_facets_shown_ukm_clamping_limit",
        default: 10,
    };

/// `multistep_filter::kMultistepFilterSessionDuration`: how long filter
/// annotations are considered valid.
pub static MULTISTEP_FILTER_SESSION_DURATION: FeatureParam<TimeDelta> = FeatureParam {
    feature: &MULTISTEP_FILTER,
    name: "filter_session_duration",
    default: TimeDelta::from_minutes(30),
};

/// `multistep_filter::kSameDomainSuggestionSuppressionDuration`: how long
/// suggestions on the same domain are suppressed after extraction. The
/// parameter name is `SameDomainSuggestionSuppressionDuration`.
pub static SAME_DOMAIN_SUGGESTION_SUPPRESSION_DURATION: FeatureParam<TimeDelta> = FeatureParam {
    feature: &MULTISTEP_FILTER,
    name: "SameDomainSuggestionSuppressionDuration",
    default: TimeDelta::from_minutes(2),
};

/// `multistep_filter::kMultistepFilterPostApplicationSessionDuration`: how
/// long the user actions after an applied suggestion are tracked. The
/// parameter name is `MultistepFilterPostApplicationSessionDuration`.
pub static MULTISTEP_FILTER_POST_APPLICATION_SESSION_DURATION: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &MULTISTEP_FILTER,
        name: "MultistepFilterPostApplicationSessionDuration",
        default: TimeDelta::from_minutes(2),
    };

/// `multistep_filter::kMultistepFilterSendFeedback`: the Send Feedback button
/// in the contextual cue three-dot menu.
pub static MULTISTEP_FILTER_SEND_FEEDBACK: Feature = Feature {
    name: "MultistepFilterSendFeedback",
    enabled_by_default: false,
};

/// `multistep_filter::kMultistepFilterSendFeedbackUrl`: the URL to navigate to
/// when the Send Feedback button is clicked. The parameter name is
/// `MultistepFilterSendFeedbackUrl`.
pub static MULTISTEP_FILTER_SEND_FEEDBACK_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &MULTISTEP_FILTER_SEND_FEEDBACK,
    name: "MultistepFilterSendFeedbackUrl",
    default: "",
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn features_are_disabled_by_default() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&MULTISTEP_FILTER));
        assert!(!features.is_enabled(&MULTISTEP_FILTER_SEND_FEEDBACK));
        assert_eq!("MultistepFilter", MULTISTEP_FILTER.name);
        assert_eq!(
            "MultistepFilterSendFeedback",
            MULTISTEP_FILTER_SEND_FEEDBACK.name
        );
    }

    #[test]
    fn parameters_have_their_defaults() {
        let features = FeatureList::default();
        assert_eq!(
            10,
            MULTISTEP_FILTER_SUGGESTION_MAX_CANDIDATES.get(&features)
        );
        assert_eq!(
            10,
            MULTISTEP_FILTER_MAX_FACETS_SHOWN_UKM_CLAMPING_LIMIT.get(&features)
        );
        assert_eq!(
            TimeDelta::from_minutes(30),
            MULTISTEP_FILTER_SESSION_DURATION.get(&features)
        );
        assert_eq!(
            TimeDelta::from_minutes(2),
            SAME_DOMAIN_SUGGESTION_SUPPRESSION_DURATION.get(&features)
        );
        assert_eq!(
            TimeDelta::from_minutes(2),
            MULTISTEP_FILTER_POST_APPLICATION_SESSION_DURATION.get(&features)
        );
        assert_eq!("", MULTISTEP_FILTER_SEND_FEEDBACK_URL.get_string(&features));
    }

    #[test]
    fn parameters_are_read_from_the_feature_list() {
        let mut features = FeatureList::default();
        features.set_enabled(&MULTISTEP_FILTER, true);
        features.set_param(&MULTISTEP_FILTER, "suggestion_max_candidates", "4");
        features.set_param(&MULTISTEP_FILTER, "filter_session_duration", "1m30s");
        assert_eq!(4, MULTISTEP_FILTER_SUGGESTION_MAX_CANDIDATES.get(&features));
        assert!(features.is_enabled(&MULTISTEP_FILTER));
        assert_eq!(
            TimeDelta::from_secs(90),
            MULTISTEP_FILTER_SESSION_DURATION.get(&features)
        );
    }

    #[test]
    fn send_feedback_url_is_read_as_text() {
        let mut features = FeatureList::default();
        features.set_enabled(&MULTISTEP_FILTER_SEND_FEEDBACK, true);
        features.set_param(
            &MULTISTEP_FILTER_SEND_FEEDBACK,
            "MultistepFilterSendFeedbackUrl",
            "https://feedback.example/form",
        );
        assert_eq!(
            "https://feedback.example/form",
            MULTISTEP_FILTER_SEND_FEEDBACK_URL.get_string(&features)
        );
    }
}
