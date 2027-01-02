// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/user_education_metadata.h` and
//! `.cc`.

use chromium_base::feature::Feature;
use std::collections::BTreeSet;

/// `user_education::Metadata::Platforms`: the platforms an experience can be
/// shown on. The values are the C++ enum's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Platforms {
    Windows = 0,
    Mac = 1,
    Linux = 2,
    ChromeOs = 3,
}

/// `Metadata::kAllDesktopPlatforms`.
pub const K_ALL_DESKTOP_PLATFORMS: [Platforms; 4] = [
    Platforms::Windows,
    Platforms::Mac,
    Platforms::Linux,
    Platforms::ChromeOs,
];

/// `Metadata::FeatureSet`: a set of features. The C++ flat_set holds pointers
/// to the features; here each feature is kept once, by name.
pub type FeatureSet = Vec<&'static Feature>;

/// `Metadata::PlatformSet`.
pub type PlatformSet = BTreeSet<Platforms>;

/// `user_education::Metadata`: display-only metadata of an experience.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata {
    /// The integer part of the launch milestone. For example, 118.
    pub launch_milestone: i32,
    /// The owner(s) of the experience. A display-only field.
    pub owners: String,
    /// Additional description of the user education experience. A
    /// display-only field.
    pub additional_description: String,
    /// The additional features that must be enabled for this experience to
    /// be displayed. Does not include the feature of the experience itself.
    pub required_features: FeatureSet,
    /// The platforms the experience can be displayed on.
    pub platforms: PlatformSet,
}

impl Metadata {
    /// `Metadata::Metadata(int, std::string, std::string, FeatureSet,
    /// PlatformSet)`. Duplicate features are kept once.
    pub fn new(
        launch_milestone: i32,
        owners: String,
        additional_description: String,
        required_features: FeatureSet,
        platforms: PlatformSet,
    ) -> Self {
        let mut unique_features: FeatureSet = Vec::new();
        for feature in required_features {
            if !unique_features.iter().any(|f| f.name == feature.name) {
                unique_features.push(feature);
            }
        }
        Self {
            launch_milestone,
            owners,
            additional_description,
            required_features: unique_features,
            platforms,
        }
    }

    /// The platform set that covers all desktop platforms.
    pub fn all_desktop_platforms() -> PlatformSet {
        K_ALL_DESKTOP_PLATFORMS.into_iter().collect()
    }
}

impl Default for Metadata {
    /// `Metadata::Metadata()`: milestone 0, empty strings and no features, on
    /// all desktop platforms.
    fn default() -> Self {
        Self {
            launch_milestone: 0,
            owners: String::new(),
            additional_description: String::new(),
            required_features: Vec::new(),
            platforms: Self::all_desktop_platforms(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static FEATURE_A: Feature = Feature {
        name: "A",
        enabled_by_default: false,
    };

    #[test]
    fn default_is_on_all_desktop_platforms() {
        let metadata = Metadata::default();
        assert_eq!(metadata.launch_milestone, 0);
        assert!(metadata.owners.is_empty());
        assert!(metadata.additional_description.is_empty());
        assert!(metadata.required_features.is_empty());
        assert_eq!(metadata.platforms.len(), 4);
    }

    #[test]
    fn constructor_keeps_arguments_and_dedupes_features() {
        let platforms: PlatformSet = [Platforms::Linux].into_iter().collect();
        let metadata = Metadata::new(
            118,
            "owner".to_owned(),
            "description".to_owned(),
            vec![&FEATURE_A, &FEATURE_A],
            platforms.clone(),
        );
        assert_eq!(metadata.launch_milestone, 118);
        assert_eq!(metadata.owners, "owner");
        assert_eq!(metadata.additional_description, "description");
        assert_eq!(metadata.required_features.len(), 1);
        assert_eq!(metadata.platforms, platforms);
    }
}
