// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `switches::IsElasticOverscrollEnabledOnRoot` and
//! `switches::IsElasticOverscrollSupported`, for Linux and ChromeOS.
//!
//! The C++ reads the global `base::FeatureList`. Here the caller passes it,
//! and the build flag `build::IsAndroidWebView()` as `is_android_web_view`.

use chromium_base::feature::FeatureList;
use ui_base_s1::ui_base_features::ELASTIC_OVERSCROLL;

/// `switches::IsElasticOverscrollEnabledOnRoot()`.
pub fn is_elastic_overscroll_enabled_on_root(
    features: &FeatureList,
    is_android_web_view: bool,
) -> bool {
    is_elastic_overscroll_supported(features) && !is_android_web_view
}

/// `switches::IsElasticOverscrollSupported()`, for the Linux and ChromeOS
/// branch of the C++.
pub fn is_elastic_overscroll_supported(features: &FeatureList) -> bool {
    features.is_enabled(&ELASTIC_OVERSCROLL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_follows_the_feature_default() {
        let features = FeatureList::default();
        assert_eq!(
            is_elastic_overscroll_supported(&features),
            ELASTIC_OVERSCROLL.enabled_by_default
        );
    }

    #[test]
    fn supported_follows_an_override() {
        let mut features = FeatureList::default();
        features.set_enabled(&ELASTIC_OVERSCROLL, true);
        assert!(is_elastic_overscroll_supported(&features));
        features.set_enabled(&ELASTIC_OVERSCROLL, false);
        assert!(!is_elastic_overscroll_supported(&features));
    }

    #[test]
    fn on_root_needs_support_and_no_android_web_view() {
        let mut features = FeatureList::default();
        features.set_enabled(&ELASTIC_OVERSCROLL, true);
        assert!(is_elastic_overscroll_enabled_on_root(&features, false));
        assert!(!is_elastic_overscroll_enabled_on_root(&features, true));
        features.set_enabled(&ELASTIC_OVERSCROLL, false);
        assert!(!is_elastic_overscroll_enabled_on_root(&features, false));
    }
}
