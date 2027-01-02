// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/content_capture/common/content_capture_features.{h,cc}`.

use chromium_base::feature::{Feature, FeatureList};

/// Enables sending content capture metadata (for example sensitivity score,
/// language string and language confidence) to the data share service.
pub const CONTENT_CAPTURE_SEND_METADATA_FOR_DATA_SHARE: Feature = Feature {
    name: "ContentCaptureSendMetadataForDataShare",
    enabled_by_default: false,
};

const TASK_INITIAL_DELAY_MS: i32 = 500;

/// `IsContentCaptureEnabled`: enabled on Android only, as in the C++ build.
pub fn is_content_capture_enabled() -> bool {
    cfg!(target_os = "android")
}

/// `ShouldSendMetadataForDataShare`, with the feature list passed in.
pub fn should_send_metadata_for_data_share(features: &FeatureList) -> bool {
    features.is_enabled(&CONTENT_CAPTURE_SEND_METADATA_FOR_DATA_SHARE)
}

/// `TaskInitialDelayInMilliseconds`.
pub const fn task_initial_delay_in_milliseconds() -> i32 {
    TASK_INITIAL_DELAY_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_feature_is_off_by_default() {
        let features = FeatureList::default();
        assert!(!should_send_metadata_for_data_share(&features));
    }

    #[test]
    fn metadata_feature_follows_the_list() {
        let mut features = FeatureList::default();
        features.set_enabled(&CONTENT_CAPTURE_SEND_METADATA_FOR_DATA_SHARE, true);
        assert!(should_send_metadata_for_data_share(&features));
    }

    #[test]
    fn initial_delay_is_500_ms() {
        assert_eq!(task_initial_delay_in_milliseconds(), 500);
    }
}
