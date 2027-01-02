// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/contextual_cueing/features.{h,cc}`.
//!
//! The feature names are the C++ identifiers without the leading `k`, as in
//! `BASE_FEATURE`. Each parameter has the name and the default of its C++
//! `FeatureParam`. The C++ `base::FeatureList` is passed explicitly: call
//! `FeatureParam::get(&feature_list)` with the list of the caller.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kContextualCueingV2`.
pub const CONTEXTUAL_CUEING_V2: Feature = Feature {
    name: "ContextualCueingV2",
    enabled_by_default: false,
};

/// `kContextualCueingV2EnforceAgeRestriction`.
pub const CONTEXTUAL_CUEING_V2_ENFORCE_AGE_RESTRICTION: Feature = Feature {
    name: "ContextualCueingV2EnforceAgeRestriction",
    enabled_by_default: false,
};

/// `kContextualCueingV2AllowOverridingUcbScoring`. When enabled, a target that
/// returns true for `OverridesUcbScoring()` bypasses the standard UCB scoring and
/// wins the cue evaluation.
pub const CONTEXTUAL_CUEING_V2_ALLOW_OVERRIDING_UCB_SCORING: Feature = Feature {
    name: "ContextualCueingV2AllowOverridingUcbScoring",
    enabled_by_default: true,
};

/// `kContextualCueingV2UcbControlArm`. When enabled, UCB winner selection enforces
/// a baseline score threshold, with probabilistic re-exploration.
pub const CONTEXTUAL_CUEING_V2_UCB_CONTROL_ARM: Feature = Feature {
    name: "ContextualCueingV2UcbControlArm",
    enabled_by_default: false,
};

/// `kHappinessTrackingSurveysForContextualCueingDismissed`. The Happiness Tracking
/// Survey for contextual cueing dismissals.
pub const HAPPINESS_TRACKING_SURVEYS_FOR_CONTEXTUAL_CUEING_DISMISSED: Feature = Feature {
    name: "HappinessTrackingSurveysForContextualCueingDismissed",
    enabled_by_default: false,
};

/// `kEduClassifierThreshold`.
pub const EDU_CLASSIFIER_THRESHOLD: FeatureParam<f64> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2EduClassifierThreshold",
    default: 0.5,
};

/// `kShoppingClassifierThreshold`.
pub const SHOPPING_CLASSIFIER_THRESHOLD: FeatureParam<f64> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2ShoppingClassifierThreshold",
    default: 0.9,
};

/// `kTravelClassifierThreshold`.
pub const TRAVEL_CLASSIFIER_THRESHOLD: FeatureParam<f64> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2TravelClassifierThreshold",
    default: 0.9,
};

/// `kDiscardShoppingPdfs`. If true, shopping PDFs are not eligible for cues.
pub const DISCARD_SHOPPING_PDFS: FeatureParam<bool> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2DiscardShoppingPdfs",
    default: true,
};

/// `kMaxNumBackgroundTabs`.
pub const MAX_NUM_BACKGROUND_TABS: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MaxNumBackgroundTabs",
    default: 10,
};

/// `kMaxNumHistoricalTabs`.
pub const MAX_NUM_HISTORICAL_TABS: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MaxNumHistoricalTabs",
    default: 0,
};

/// `kHistoricalTabsTimeWindow`.
pub const HISTORICAL_TABS_TIME_WINDOW: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2HistoricalTabsTimeWindow",
    default: TimeDelta::from_hours(24),
};

/// `kDisableCueBackoff`. If true, the cue backoff logic is disabled.
pub const DISABLE_CUE_BACKOFF: FeatureParam<bool> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2DisableCueBackoff",
    default: false,
};

/// `kMinPageCountBetweenNudges`. The minimum number of page loads between nudges.
pub const MIN_PAGE_COUNT_BETWEEN_NUDGES: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MinPageCountBetweenNudges",
    default: 10,
};

/// `kMinTimeBetweenNudges`. The minimum amount of time between nudges.
pub const MIN_TIME_BETWEEN_NUDGES: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MinTimeBetweenNudges",
    default: TimeDelta::from_hours(8),
};

/// `kCueCapTime`. The window of the cue cap, together with [`CUE_CAP_COUNT`].
pub const CUE_CAP_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2CueCapTime",
    default: TimeDelta::from_hours(8),
};

/// `kCueCapCount`. The number of cues shown in each [`CUE_CAP_TIME`].
pub const CUE_CAP_COUNT: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2CueCapCount",
    default: 10,
};

/// `kCueCapTimePerOrigin`.
pub const CUE_CAP_TIME_PER_ORIGIN: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2CueCapTimePerOrigin",
    default: TimeDelta::from_hours(4),
};

/// `kCueCapCountPerOrigin`.
pub const CUE_CAP_COUNT_PER_ORIGIN: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2CueCapCountPerOrigin",
    default: 3,
};

/// `kVisitedOriginsLimit`. The number of recently visited origins that are kept.
pub const VISITED_ORIGINS_LIMIT: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2VisitedOriginsLimit",
    default: 20,
};

/// `kDismissBackoffTime`. The backoff after a dismissed nudge, which grows with
/// [`DISMISS_BACKOFF_MULTIPLIER_BASE`] up to [`MAX_DISMISS_BACKOFF_TIME`].
pub const DISMISS_BACKOFF_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2DismissBackoffTime",
    default: TimeDelta::from_hours(24),
};

/// `kDismissBackoffMultiplierBase`.
pub const DISMISS_BACKOFF_MULTIPLIER_BASE: FeatureParam<f64> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2DismissBackoffMultiplierBase",
    default: 2.0,
};

/// `kMaxDismissBackoffTime`.
pub const MAX_DISMISS_BACKOFF_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MaxDismissBackoffTime",
    default: TimeDelta::from_days(32),
};

/// `kClickBackoffTime`. The backoff after a nudge is clicked.
pub const CLICK_BACKOFF_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2ClickBackoffTime",
    default: TimeDelta::from_hours(4),
};

/// `kUsePrivateAi`. If true, cues are generated with private AI.
pub const USE_PRIVATE_AI: FeatureParam<bool> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2UsePrivateAi",
    default: true,
};

/// `kAnnotationTimeout`. The timeout for waiting for PageContentAnnotations.
pub const ANNOTATION_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MultiSourceAnnotationTimeout",
    default: TimeDelta::from_secs(300),
};

/// `kUcbExplorationWeight`. A UCB scorer hyperparameter of the V2 multi-source path.
pub const UCB_EXPLORATION_WEIGHT: FeatureParam<f64> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MultiSourceUcbExplorationWeight",
    default: 1.414,
};

/// `kUcbAlpha`. A UCB scorer hyperparameter of the V2 multi-source path.
pub const UCB_ALPHA: FeatureParam<f64> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MultiSourceUcbAlpha",
    default: 1.0,
};

/// `kUcbBeta`. A UCB scorer hyperparameter of the V2 multi-source path.
pub const UCB_BETA: FeatureParam<f64> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MultiSourceUcbBeta",
    default: 0.5,
};

/// `kUcbGamma`. A UCB scorer hyperparameter of the V2 multi-source path.
pub const UCB_GAMMA: FeatureParam<f64> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MultiSourceUcbGamma",
    default: 1.0,
};

/// `kUcbMaxExploreImpressions`. A UCB scorer hyperparameter of the V2 multi-source
/// path.
pub const UCB_MAX_EXPLORE_IMPRESSIONS: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MultiSourceUcbMaxExploreImpressions",
    default: 50,
};

/// `kUcbControlArmBaselineThreshold`. The minimum UCB score for the highest-scoring
/// eligible candidate to win without re-exploration.
pub const UCB_CONTROL_ARM_BASELINE_THRESHOLD: FeatureParam<f64> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2_UCB_CONTROL_ARM,
    name: "ContextualCueingV2UcbControlArmBaselineThreshold",
    default: 0.0,
};

/// `kUcbControlArmReexploreProbability`. The probability in [0.0, 1.0] of showing
/// the highest-scoring suppressed candidate.
pub const UCB_CONTROL_ARM_REEXPLORE_PROBABILITY: FeatureParam<f64> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2_UCB_CONTROL_ARM,
    name: "ContextualCueingV2UcbControlArmReexploreProbability",
    default: 0.05,
};

/// `kHelpCenterArticleLink`. The help center article link.
pub const HELP_CENTER_ARTICLE_LINK: FeatureParam<&'static str> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2HelpCenterArticleLink",
    default: "https://support.google.com/chrome?p=",
};

/// `contextual_cueing::TabListVisibility`: the visibility mode of the tab list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TabListVisibility {
    Never = 0,
    Always = 1,
    OnlyIfMultiple = 2,
}

/// `kTabListVisibilityOptions`: the names of the values in the parameter.
pub const TAB_LIST_VISIBILITY_OPTIONS: &[(&str, TabListVisibility)] = &[
    ("never", TabListVisibility::Never),
    ("always", TabListVisibility::Always),
    ("only-if-multiple", TabListVisibility::OnlyIfMultiple),
];

/// `kTabListVisibility`.
pub const TAB_LIST_VISIBILITY: EnumFeatureParam<TabListVisibility> = EnumFeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2TabListVisibility",
    default: TabListVisibility::OnlyIfMultiple,
    options: TAB_LIST_VISIBILITY_OPTIONS,
};

/// `kShouldShowCueInSplitView`. If true, the cue is shown even if the tab is in
/// split view.
pub const SHOULD_SHOW_CUE_IN_SPLIT_VIEW: FeatureParam<bool> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2ShouldShowCueInSplitView",
    default: false,
};

/// `kEnablePrivateInsightsLogging`. If true, telemetry events are logged to the
/// Private Insights Service.
pub const ENABLE_PRIVATE_INSIGHTS_LOGGING: FeatureParam<bool> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2EnablePrivateInsightsLogging",
    default: true,
};

/// `kAnchoredMessageTimeout`. The timeout before an anchored message cue downgrades
/// to a suggestion chip.
pub const ANCHORED_MESSAGE_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2AnchoredMessageTimeout",
    default: TimeDelta::from_secs(15),
};

/// `kMaxNumScriptTools`. The cap on active-tab WebMCP script tools.
pub const MAX_NUM_SCRIPT_TOOLS: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MaxNumScriptTools",
    default: 20,
};

/// `kMaxScriptToolNameLength`. The cap on the length of a script tool name.
pub const MAX_SCRIPT_TOOL_NAME_LENGTH: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MaxScriptToolNameLength",
    default: 64,
};

/// `kMaxScriptToolDescriptionLength`. The cap on the length of a script tool
/// description.
pub const MAX_SCRIPT_TOOL_DESCRIPTION_LENGTH: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXTUAL_CUEING_V2,
    name: "ContextualCueingV2MaxScriptToolDescriptionLength",
    default: 512,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn feature_states_by_default() {
        let list = FeatureList::default();
        assert!(!list.is_enabled(&CONTEXTUAL_CUEING_V2));
        assert!(list.is_enabled(&CONTEXTUAL_CUEING_V2_ALLOW_OVERRIDING_UCB_SCORING));
        assert!(!list.is_enabled(&CONTEXTUAL_CUEING_V2_UCB_CONTROL_ARM));
        assert!(!list.is_enabled(&HAPPINESS_TRACKING_SURVEYS_FOR_CONTEXTUAL_CUEING_DISMISSED));
    }

    #[test]
    fn defaults_of_parameters_when_the_feature_is_off() {
        let list = FeatureList::default();
        assert_eq!(0.5, EDU_CLASSIFIER_THRESHOLD.get(&list));
        assert_eq!(10, MAX_NUM_BACKGROUND_TABS.get(&list));
        assert_eq!(0, MAX_NUM_HISTORICAL_TABS.get(&list));
        assert_eq!(
            TimeDelta::from_hours(24),
            HISTORICAL_TABS_TIME_WINDOW.get(&list)
        );
        assert_eq!(
            TimeDelta::from_days(32),
            MAX_DISMISS_BACKOFF_TIME.get(&list)
        );
        assert_eq!(TimeDelta::from_secs(300), ANNOTATION_TIMEOUT.get(&list));
        assert_eq!(
            TabListVisibility::OnlyIfMultiple,
            TAB_LIST_VISIBILITY.get(&list)
        );
        assert_eq!(
            "https://support.google.com/chrome?p=",
            HELP_CENTER_ARTICLE_LINK.get_string(&list)
        );
    }

    #[test]
    fn parameters_are_read_when_the_feature_is_on() {
        let mut list = FeatureList::default();
        list.set_enabled(&CONTEXTUAL_CUEING_V2, true);
        list.set_param(&CONTEXTUAL_CUEING_V2, "ContextualCueingV2CueCapCount", "4");
        list.set_param(&CONTEXTUAL_CUEING_V2, "ContextualCueingV2CueCapTime", "90s");
        list.set_param(
            &CONTEXTUAL_CUEING_V2,
            "ContextualCueingV2TabListVisibility",
            "always",
        );
        list.set_param(
            &CONTEXTUAL_CUEING_V2,
            "ContextualCueingV2DiscardShoppingPdfs",
            "maybe",
        );
        assert_eq!(4, CUE_CAP_COUNT.get(&list));
        assert_eq!(TabListVisibility::Always, TAB_LIST_VISIBILITY.get(&list));
        assert!(DISCARD_SHOPPING_PDFS.get(&list));
    }

    #[test]
    fn parameter_of_the_control_arm_needs_its_own_feature() {
        let mut list = FeatureList::default();
        list.set_param(
            &CONTEXTUAL_CUEING_V2_UCB_CONTROL_ARM,
            "ContextualCueingV2UcbControlArmBaselineThreshold",
            "0.3",
        );
        assert_eq!(0.0, UCB_CONTROL_ARM_BASELINE_THRESHOLD.get(&list));
        list.set_enabled(&CONTEXTUAL_CUEING_V2_UCB_CONTROL_ARM, true);
        assert_eq!(0.3, UCB_CONTROL_ARM_BASELINE_THRESHOLD.get(&list));
    }

    #[test]
    fn tab_list_visibility_options() {
        assert_eq!(3, TAB_LIST_VISIBILITY_OPTIONS.len());
        assert_eq!(2, TabListVisibility::OnlyIfMultiple as i32);
    }
}
