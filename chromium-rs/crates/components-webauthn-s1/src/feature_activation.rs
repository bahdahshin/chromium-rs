// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feature_engagement/public/feature_activation.{h,cc}`.

/// `feature_engagement::FeatureActivation`: which features are enabled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureActivation {
    state: FeatureActivationState,
    /// The name of the unique feature, if the state is
    /// `SingleFeatureEnabled`.
    unique_feature_name: Option<String>,
}

/// `FeatureActivation::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureActivationState {
    /// All features are enabled.
    AllEnabled,
    /// All features are disabled.
    AllDisabled,
    /// A single feature is enabled.
    SingleFeatureEnabled,
}

impl FeatureActivation {
    /// The constructor to use when a single feature is activated.
    pub fn new(unique_feature_name: String) -> Self {
        Self {
            state: FeatureActivationState::SingleFeatureEnabled,
            unique_feature_name: Some(unique_feature_name),
        }
    }

    /// Factory for the all enabled state.
    pub fn all_enabled() -> Self {
        Self::from_all_enabled(true)
    }

    /// Factory for the all disabled state.
    pub fn all_disabled() -> Self {
        Self::from_all_enabled(false)
    }

    fn from_all_enabled(all_enabled: bool) -> Self {
        Self {
            state: if all_enabled {
                FeatureActivationState::AllEnabled
            } else {
                FeatureActivationState::AllDisabled
            },
            unique_feature_name: None,
        }
    }

    /// Returns the state.
    pub fn get_state(&self) -> FeatureActivationState {
        self.state
    }

    /// Returns the name of the unique feature.
    ///
    /// # Panics
    ///
    /// Panics if the state is not `SingleFeatureEnabled`, as the two CHECKs of
    /// the C++ do.
    pub fn get_unique_feature_name(&self) -> &str {
        assert!(
            self.state == FeatureActivationState::SingleFeatureEnabled,
            "CHECK failed: the state is not SingleFeatureEnabled"
        );
        let Some(name) = &self.unique_feature_name else {
            panic!("CHECK failed: there is no unique feature name");
        };
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_enabled_and_all_disabled() {
        assert_eq!(
            FeatureActivation::all_enabled().get_state(),
            FeatureActivationState::AllEnabled
        );
        assert_eq!(
            FeatureActivation::all_disabled().get_state(),
            FeatureActivationState::AllDisabled
        );
    }

    #[test]
    fn single_feature_has_a_name() {
        let activation = FeatureActivation::new("Feature".to_string());
        assert_eq!(
            activation.get_state(),
            FeatureActivationState::SingleFeatureEnabled
        );
        assert_eq!(activation.get_unique_feature_name(), "Feature");
    }

    #[test]
    #[should_panic(expected = "not SingleFeatureEnabled")]
    fn name_of_all_enabled_panics() {
        let _ = FeatureActivation::all_enabled().get_unique_feature_name();
    }
}
