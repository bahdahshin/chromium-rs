// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/preloading/scoped_prewarm_feature_list.{h,cc}`.
//!
//! `base::test::ScopedFeatureList` sets the global feature state. Here the
//! state is a `FeatureList` that the test owns and passes on, so nothing is
//! global.

use chrome_browser_s7::preloading_features::{
    PREWARM, PREWARM_PAGE_LOAD_AND_TAB_SWITCH_AFTER_PAINT_TRIGGER, PREWARM_ZERO_SUGGEST_TRIGGER,
};
use chromium_base::feature::FeatureList;

/// `test::ScopedPrewarmFeatureList::PrewarmState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrewarmState {
    Disabled,
    EnabledWithNoTrigger,
    EnabledWithDefaultTrigger,
    EnabledWithInterationTrigger,
    EnabledWithPageLoadAndTabSwitchAfterPaintTrigger,
}

/// `test::ScopedPrewarmFeatureList`: the prewarm features in one of the states.
#[derive(Clone, Debug)]
pub struct ScopedPrewarmFeatureList {
    feature_list: FeatureList,
}

/// The parameters of `features::kPrewarm` in the enabled states.
const PREWARM_PARAMS: [(&str, &str); 4] = [
    ("url", "https://search.example.com/prewarm.html"),
    ("throttle_prefetch", "true"),
    ("revalidate", "true"),
    ("throttle_user_navigation", "true"),
];

impl ScopedPrewarmFeatureList {
    /// `ScopedPrewarmFeatureList(PrewarmState state)`.
    pub fn new(state: PrewarmState) -> ScopedPrewarmFeatureList {
        let mut feature_list = FeatureList::default();
        match state {
            PrewarmState::Disabled => {
                init_with_features(
                    &mut feature_list,
                    &[],
                    &[
                        (&PREWARM, &[]),
                        (&PREWARM_ZERO_SUGGEST_TRIGGER, &[]),
                        (&PREWARM_PAGE_LOAD_AND_TAB_SWITCH_AFTER_PAINT_TRIGGER, &[]),
                    ],
                );
            }
            PrewarmState::EnabledWithNoTrigger | PrewarmState::EnabledWithInterationTrigger => {
                init_with_features(
                    &mut feature_list,
                    &[(&PREWARM, &PREWARM_PARAMS)],
                    &[
                        (&PREWARM_ZERO_SUGGEST_TRIGGER, &[]),
                        (&PREWARM_PAGE_LOAD_AND_TAB_SWITCH_AFTER_PAINT_TRIGGER, &[]),
                    ],
                );
            }
            PrewarmState::EnabledWithDefaultTrigger => {
                init_with_features(
                    &mut feature_list,
                    &[
                        (&PREWARM, &PREWARM_PARAMS),
                        (&PREWARM_ZERO_SUGGEST_TRIGGER, &[]),
                    ],
                    &[(&PREWARM_PAGE_LOAD_AND_TAB_SWITCH_AFTER_PAINT_TRIGGER, &[])],
                );
            }
            PrewarmState::EnabledWithPageLoadAndTabSwitchAfterPaintTrigger => {
                init_with_features(
                    &mut feature_list,
                    &[
                        (&PREWARM, &PREWARM_PARAMS),
                        (&PREWARM_PAGE_LOAD_AND_TAB_SWITCH_AFTER_PAINT_TRIGGER, &[]),
                    ],
                    &[(&PREWARM_ZERO_SUGGEST_TRIGGER, &[])],
                );
            }
        }
        ScopedPrewarmFeatureList { feature_list }
    }

    /// The feature state that the scope sets.
    pub fn feature_list(&self) -> &FeatureList {
        &self.feature_list
    }
}

/// `ScopedFeatureList::InitWithFeaturesAndParameters`: enables each feature with
/// its parameters, and disables each of the other features.
fn init_with_features(
    feature_list: &mut FeatureList,
    enabled: &[(&chromium_base::feature::Feature, &[(&str, &str)])],
    disabled: &[(&chromium_base::feature::Feature, &[(&str, &str)])],
) {
    for (feature, params) in enabled {
        feature_list.set_enabled(feature, true);
        for (name, value) in params.iter() {
            feature_list.set_param(feature, name, value);
        }
    }
    for (feature, _) in disabled {
        feature_list.set_enabled(feature, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_turns_all_prewarm_features_off() {
        let scope = ScopedPrewarmFeatureList::new(PrewarmState::Disabled);
        assert!(!scope.feature_list().is_enabled(&PREWARM));
        assert!(!scope
            .feature_list()
            .is_enabled(&PREWARM_ZERO_SUGGEST_TRIGGER));
    }

    #[test]
    fn default_trigger_enables_zero_suggest_only() {
        let scope = ScopedPrewarmFeatureList::new(PrewarmState::EnabledWithDefaultTrigger);
        assert!(scope.feature_list().is_enabled(&PREWARM));
        assert!(scope
            .feature_list()
            .is_enabled(&PREWARM_ZERO_SUGGEST_TRIGGER));
        assert!(!scope
            .feature_list()
            .is_enabled(&PREWARM_PAGE_LOAD_AND_TAB_SWITCH_AFTER_PAINT_TRIGGER));
        assert_eq!(
            scope.feature_list().param(&PREWARM, "url"),
            Some("https://search.example.com/prewarm.html")
        );
    }

    #[test]
    fn page_load_trigger_enables_after_paint_only() {
        let scope = ScopedPrewarmFeatureList::new(
            PrewarmState::EnabledWithPageLoadAndTabSwitchAfterPaintTrigger,
        );
        assert!(scope.feature_list().is_enabled(&PREWARM));
        assert!(!scope
            .feature_list()
            .is_enabled(&PREWARM_ZERO_SUGGEST_TRIGGER));
        assert!(scope
            .feature_list()
            .is_enabled(&PREWARM_PAGE_LOAD_AND_TAB_SWITCH_AFTER_PAINT_TRIGGER));
    }
}
