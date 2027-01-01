// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/navigation_predictor/navigation_predictor_features.{h,cc}`.
//!
//! The defaults are those of Linux and ChromeOS. The C++ switches some of
//! them for Windows, macOS and Android, and the Rust keeps the Linux and
//! ChromeOS default for each feature.

use chromium_base::feature::Feature;

/// `features::kAnchorElementPreconnectTargetNak`.
pub static ANCHOR_ELEMENT_PRECONNECT_TARGET_NAK: Feature = Feature {
    name: "AnchorElementPreconnectTargetNak",
    enabled_by_default: false,
};

/// `features::kDeviceBoundSessionsDsePrewarmer`. Enabled by default on Windows
/// and macOS only, so disabled here.
pub static DEVICE_BOUND_SESSIONS_DSE_PREWARMER: Feature = Feature {
    name: "DeviceBoundSessionsDsePrewarmer",
    enabled_by_default: false,
};

/// `features::kDeviceBoundSessionsDsePrewarmerSticky`.
pub static DEVICE_BOUND_SESSIONS_DSE_PREWARMER_STICKY: Feature = Feature {
    name: "DeviceBoundSessionsDsePrewarmerSticky",
    enabled_by_default: false,
};

/// `features::kNavigationPredictorPreconnectHoldback`. Enabled by default except
/// on Android, so enabled here.
pub static NAVIGATION_PREDICTOR_PRECONNECT_HOLDBACK: Feature = Feature {
    name: "NavigationPredictorPreconnectHoldback",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults_on_linux_and_chromeos() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&ANCHOR_ELEMENT_PRECONNECT_TARGET_NAK));
        assert!(!features.is_enabled(&DEVICE_BOUND_SESSIONS_DSE_PREWARMER));
        assert!(!features.is_enabled(&DEVICE_BOUND_SESSIONS_DSE_PREWARMER_STICKY));
        assert!(features.is_enabled(&NAVIGATION_PREDICTOR_PRECONNECT_HOLDBACK));
    }

    #[test]
    fn names_match_the_cpp_feature_names() {
        assert_eq!(
            ANCHOR_ELEMENT_PRECONNECT_TARGET_NAK.name,
            "AnchorElementPreconnectTargetNak"
        );
        assert_eq!(
            DEVICE_BOUND_SESSIONS_DSE_PREWARMER.name,
            "DeviceBoundSessionsDsePrewarmer"
        );
        assert_eq!(
            DEVICE_BOUND_SESSIONS_DSE_PREWARMER_STICKY.name,
            "DeviceBoundSessionsDsePrewarmerSticky"
        );
        assert_eq!(
            NAVIGATION_PREDICTOR_PRECONNECT_HOLDBACK.name,
            "NavigationPredictorPreconnectHoldback"
        );
    }
}
