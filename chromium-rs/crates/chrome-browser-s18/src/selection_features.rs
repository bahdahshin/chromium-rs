// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/selection/features.h` and `features.cc`.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `selection::kSmartSelectionServerSuggestions`.
pub static SMART_SELECTION_SERVER_SUGGESTIONS: Feature = Feature {
    name: "SmartSelectionServerSuggestions",
    enabled_by_default: false,
};

/// `selection::kSmartSelectionServerTimeout`: default 20 seconds.
pub static SMART_SELECTION_SERVER_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &SMART_SELECTION_SERVER_SUGGESTIONS,
    name: "SmartSelectionServerTimeout",
    default: TimeDelta::from_secs(20),
};

/// `selection::kSmartSelectionServerCropPadding`: default -1.
pub static SMART_SELECTION_SERVER_CROP_PADDING: FeatureParam<i32> = FeatureParam {
    feature: &SMART_SELECTION_SERVER_SUGGESTIONS,
    name: "SmartSelectionServerCropPadding",
    default: -1,
};

/// `selection::kSmartSelectionServerMaxScreenshotDimension`: default -1.
pub static SMART_SELECTION_SERVER_MAX_SCREENSHOT_DIMENSION: FeatureParam<i32> = FeatureParam {
    feature: &SMART_SELECTION_SERVER_SUGGESTIONS,
    name: "SmartSelectionServerMaxScreenshotDimension",
    default: -1,
};

/// `selection::kSmartSelectionServerJpegQuality`: default -1.
pub static SMART_SELECTION_SERVER_JPEG_QUALITY: FeatureParam<i32> = FeatureParam {
    feature: &SMART_SELECTION_SERVER_SUGGESTIONS,
    name: "SmartSelectionServerJpegQuality",
    default: -1,
};

/// `selection::kSmartSelectionServerAppendApc`: default true.
pub static SMART_SELECTION_SERVER_APPEND_APC: FeatureParam<bool> = FeatureParam {
    feature: &SMART_SELECTION_SERVER_SUGGESTIONS,
    name: "SmartSelectionServerAppendApc",
    default: true,
};

/// `selection::kSmartSelectionServerPrewarmAuthToken`: default true.
pub static SMART_SELECTION_SERVER_PREWARM_AUTH_TOKEN: FeatureParam<bool> = FeatureParam {
    feature: &SMART_SELECTION_SERVER_SUGGESTIONS,
    name: "SmartSelectionServerPrewarmAuthToken",
    default: true,
};

/// `selection::kSmartSelectionServerPrewarmAuthTokenCooldown`: default 30 seconds.
pub static SMART_SELECTION_SERVER_PREWARM_AUTH_TOKEN_COOLDOWN: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &SMART_SELECTION_SERVER_SUGGESTIONS,
        name: "SmartSelectionServerPrewarmAuthTokenCooldown",
        default: TimeDelta::from_secs(30),
    };

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&SMART_SELECTION_SERVER_SUGGESTIONS));
        assert_eq!(
            SMART_SELECTION_SERVER_TIMEOUT.get(&features),
            TimeDelta::from_secs(20)
        );
        assert_eq!(SMART_SELECTION_SERVER_CROP_PADDING.get(&features), -1);
        assert_eq!(
            SMART_SELECTION_SERVER_MAX_SCREENSHOT_DIMENSION.get(&features),
            -1
        );
        assert_eq!(SMART_SELECTION_SERVER_JPEG_QUALITY.get(&features), -1);
        assert!(SMART_SELECTION_SERVER_APPEND_APC.get(&features));
        assert!(SMART_SELECTION_SERVER_PREWARM_AUTH_TOKEN.get(&features));
        assert_eq!(
            SMART_SELECTION_SERVER_PREWARM_AUTH_TOKEN_COOLDOWN.get(&features),
            TimeDelta::from_secs(30)
        );
    }
}
