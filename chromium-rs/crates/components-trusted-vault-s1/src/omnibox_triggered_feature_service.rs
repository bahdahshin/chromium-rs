// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/omnibox_triggered_feature_service.h`
//! and `.cc`.

use std::collections::BTreeSet;

use chromium_proto::third_party::metrics_proto::omnibox_event::OmniboxEventProto_Feature;

/// `OmniboxTriggeredFeatureService::Feature`.
pub type Feature = OmniboxEventProto_Feature;

/// `OmniboxTriggeredFeatureService::Features`: a set of features. C++ uses a
/// bit set over `Feature_MIN` to `Feature_MAX`; a sorted set holds the same
/// values.
pub type Features = BTreeSet<Feature>;

/// `OmniboxEventProto::Feature_MIN`: the lowest value of the feature enum.
pub const FEATURE_MIN: Feature = Feature::RICH_AUTOCOMPLETION;

/// `OmniboxEventProto::Feature_MAX`: the highest value of the feature enum.
pub const FEATURE_MAX: Feature = Feature::AIM_PAGE_ACTION_OMNIBOX_ENTRYPOINT;

/// `OmniboxTriggeredFeatureService`: the features that were triggered for the
/// current input, and for the session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OmniboxTriggeredFeatureService {
    features_triggered: Features,
    features_triggered_in_session: Features,
}

impl OmniboxTriggeredFeatureService {
    /// `RecordToLogs`: the features triggered for the input and for the
    /// session, as the two out parameters of the C++ method.
    pub fn record_to_logs(&self) -> (Features, Features) {
        (
            self.features_triggered.clone(),
            self.features_triggered_in_session.clone(),
        )
    }

    /// `FeatureTriggered`.
    pub fn feature_triggered(&mut self, feature: Feature) {
        self.features_triggered.insert(feature);
        self.features_triggered_in_session.insert(feature);
    }

    /// `GetFeatureTriggeredInSession`.
    pub fn get_feature_triggered_in_session(&self, feature: Feature) -> bool {
        self.features_triggered_in_session.contains(&feature)
    }

    /// `ResetInput`: clears the features of the current input.
    pub fn reset_input(&mut self) {
        self.features_triggered.clear();
    }

    /// `ResetSession`: clears the features of the input and of the session.
    pub fn reset_session(&mut self) {
        self.features_triggered.clear();
        self.features_triggered_in_session.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn features(values: &[Feature]) -> Features {
        values.iter().copied().collect()
    }

    fn record_and_expect_features(
        service: &OmniboxTriggeredFeatureService,
        expected: Features,
        expected_in_session: Features,
    ) {
        let (feature_triggered, feature_triggered_in_session) = service.record_to_logs();
        assert_eq!(feature_triggered, expected);
        assert_eq!(feature_triggered_in_session, expected_in_session);
    }

    #[test]
    fn no_features_triggered() {
        let service = OmniboxTriggeredFeatureService::default();
        record_and_expect_features(&service, Features::new(), Features::new());
    }

    #[test]
    fn two_features_triggered() {
        let mut service = OmniboxTriggeredFeatureService::default();
        service.feature_triggered(Feature::REMOTE_SEARCH_FEATURE);
        service.feature_triggered(Feature::SHORT_BOOKMARK_SUGGESTIONS_BY_TOTAL_INPUT_LENGTH);
        let expected = features(&[
            Feature::REMOTE_SEARCH_FEATURE,
            Feature::SHORT_BOOKMARK_SUGGESTIONS_BY_TOTAL_INPUT_LENGTH,
        ]);
        record_and_expect_features(&service, expected.clone(), expected);
        service.reset_session();
        record_and_expect_features(&service, Features::new(), Features::new());
    }

    #[test]
    fn rich_autocompletion_feature_triggered() {
        let mut service = OmniboxTriggeredFeatureService::default();
        service.feature_triggered(Feature::RICH_AUTOCOMPLETION);
        let expected = features(&[Feature::RICH_AUTOCOMPLETION]);
        record_and_expect_features(&service, expected.clone(), expected);
        service.reset_session();
        record_and_expect_features(&service, Features::new(), Features::new());
    }

    #[test]
    fn reset_input() {
        let mut service = OmniboxTriggeredFeatureService::default();
        service.feature_triggered(Feature::REMOTE_SEARCH_FEATURE);
        service.reset_input();
        service.feature_triggered(Feature::SHORT_BOOKMARK_SUGGESTIONS_BY_TOTAL_INPUT_LENGTH);
        record_and_expect_features(
            &service,
            features(&[Feature::SHORT_BOOKMARK_SUGGESTIONS_BY_TOTAL_INPUT_LENGTH]),
            features(&[
                Feature::REMOTE_SEARCH_FEATURE,
                Feature::SHORT_BOOKMARK_SUGGESTIONS_BY_TOTAL_INPUT_LENGTH,
            ]),
        );
    }

    #[test]
    fn get_feature_triggered_in_session() {
        let mut service = OmniboxTriggeredFeatureService::default();
        assert!(!service.get_feature_triggered_in_session(Feature::REMOTE_SEARCH_FEATURE));
        service.feature_triggered(Feature::REMOTE_SEARCH_FEATURE);
        assert!(service.get_feature_triggered_in_session(Feature::REMOTE_SEARCH_FEATURE));
        assert!(!service.get_feature_triggered_in_session(Feature::ML_URL_SCORING));
        service.reset_input();
        assert!(service.get_feature_triggered_in_session(Feature::REMOTE_SEARCH_FEATURE));
        service.reset_session();
        assert!(!service.get_feature_triggered_in_session(Feature::REMOTE_SEARCH_FEATURE));
    }

    #[test]
    fn boundary_features_and_overwrite() {
        let mut service = OmniboxTriggeredFeatureService::default();
        service.feature_triggered(FEATURE_MIN);
        service.feature_triggered(FEATURE_MAX);
        service.feature_triggered(FEATURE_MAX);
        let expected = features(&[FEATURE_MIN, FEATURE_MAX]);
        record_and_expect_features(&service, expected.clone(), expected);
    }
}
