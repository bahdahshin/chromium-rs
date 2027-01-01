// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/eche_app_ui/feature_status.h` and `.cc`.

use std::fmt;

/// `ash::eche_app::FeatureStatus`. The values are the C++ ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FeatureStatus {
    /// The user's devices are not eligible for the feature. This means that either
    /// the Chrome OS device or the user's phone (or both) have not enrolled with
    /// the requisite feature enum values, OR parent features are not enabled.
    Ineligible = 0,
    /// The feature is disabled, but the user could enable it via settings.
    Disabled = 1,
    /// The feature is enabled, but currently there is no active connection to
    /// the phone.
    Disconnected = 2,
    /// The feature is enabled, and there is an active attempt to connect to the
    /// phone.
    Connecting = 3,
    /// The feature is enabled, and there is an active connection with the phone.
    Connected = 4,
    /// A dependent feature is in an incompatible state.
    DependentFeature = 5,
    /// A dependent feature is in an incompatible state because there is no active
    /// connection to the phone or trying to connect to the phone.
    DependentFeaturePending = 6,
}

/// `operator<<(std::ostream&, FeatureStatus)`: the text that is written for each
/// status.
impl fmt::Display for FeatureStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Ineligible => "[Ineligible for feature]",
            Self::Disabled => "[Disabled]",
            Self::Disconnected => "[Enabled; disconnected]",
            Self::Connecting => "[Enabled; connecting]",
            Self::Connected => "[Enabled; connected]",
            Self::DependentFeature => "[Dependent feature not in a compatible state]",
            Self::DependentFeaturePending => "[Dependent feature is in a pending state]",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_text_of_each_status() {
        assert_eq!(
            FeatureStatus::Ineligible.to_string(),
            "[Ineligible for feature]"
        );
        assert_eq!(FeatureStatus::Disabled.to_string(), "[Disabled]");
        assert_eq!(
            FeatureStatus::Disconnected.to_string(),
            "[Enabled; disconnected]"
        );
        assert_eq!(
            FeatureStatus::Connecting.to_string(),
            "[Enabled; connecting]"
        );
        assert_eq!(FeatureStatus::Connected.to_string(), "[Enabled; connected]");
        assert_eq!(
            FeatureStatus::DependentFeature.to_string(),
            "[Dependent feature not in a compatible state]"
        );
        assert_eq!(
            FeatureStatus::DependentFeaturePending.to_string(),
            "[Dependent feature is in a pending state]"
        );
    }
}
