// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/search/search_features.h` and `.cc`.
//!
//! The C++ checks the global feature list. Here each check takes the
//! `FeatureList` to read.

use ash_constants_s1::ash_features::FEATURE_MANAGEMENT_LOCAL_IMAGE_SEARCH;
use chromium_base::feature::{Feature, FeatureList};

/// `search_features::kLauncherImageSearch`.
pub static LAUNCHER_IMAGE_SEARCH: Feature = Feature {
    name: "LauncherImageSearch",
    enabled_by_default: true,
};

/// `search_features::kLauncherLocalImageSearchConfidence`.
pub static LAUNCHER_LOCAL_IMAGE_SEARCH_CONFIDENCE: Feature = Feature {
    name: "LauncherLocalImageSearchConfidence",
    enabled_by_default: false,
};

/// `search_features::kLauncherLocalImageSearchRelevance`.
pub static LAUNCHER_LOCAL_IMAGE_SEARCH_RELEVANCE: Feature = Feature {
    name: "LauncherLocalImageSearchRelevance",
    enabled_by_default: false,
};

/// `search_features::kLauncherImageSearchIca`.
pub static LAUNCHER_IMAGE_SEARCH_ICA: Feature = Feature {
    name: "LauncherImageSearchIca",
    enabled_by_default: true,
};

/// `search_features::kICASupportedByHardware`.
pub static ICA_SUPPORTED_BY_HARDWARE: Feature = Feature {
    name: "ICASupportedByHardware",
    enabled_by_default: false,
};

/// `search_features::kLauncherImageSearchOcr`.
pub static LAUNCHER_IMAGE_SEARCH_OCR: Feature = Feature {
    name: "LauncherImageSearchOcr",
    enabled_by_default: false,
};

/// `search_features::kLauncherImageSearchIndexingLimit`.
pub static LAUNCHER_IMAGE_SEARCH_INDEXING_LIMIT: Feature = Feature {
    name: "LauncherImageSearchIndexingLimit",
    enabled_by_default: true,
};

/// `search_features::kLauncherImageSearchDebug`. Its name is given in full.
pub static LAUNCHER_IMAGE_SEARCH_DEBUG: Feature = Feature {
    name: "kLauncherImageSearchDebug",
    enabled_by_default: false,
};

/// `search_features::kLauncherSearchFileScan`. Its name is given in full.
pub static LAUNCHER_SEARCH_FILE_SCAN: Feature = Feature {
    name: "kLauncherSearchFileScan",
    enabled_by_default: false,
};

/// `search_features::IsLauncherImageSearchEnabled`.
pub fn is_launcher_image_search_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT_LOCAL_IMAGE_SEARCH)
        && features.is_enabled(&LAUNCHER_IMAGE_SEARCH)
}

/// `search_features::IsLauncherImageSearchIcaEnabled`. Only for devices that
/// support ICA.
pub fn is_launcher_image_search_ica_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LAUNCHER_IMAGE_SEARCH_ICA)
        && features.is_enabled(&ICA_SUPPORTED_BY_HARDWARE)
}

/// `search_features::IsLauncherImageSearchOcrEnabled`.
pub fn is_launcher_image_search_ocr_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LAUNCHER_IMAGE_SEARCH_OCR)
}

/// `search_features::IsLauncherImageSearchIndexingLimitEnabled`.
pub fn is_launcher_image_search_indexing_limit_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LAUNCHER_IMAGE_SEARCH_INDEXING_LIMIT)
}

/// `search_features::IsLauncherImageSearchDebugEnabled`.
pub fn is_launcher_image_search_debug_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LAUNCHER_IMAGE_SEARCH_DEBUG)
}

/// `search_features::IsLauncherSearchFileScanEnabled`.
pub fn is_launcher_search_file_scan_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LAUNCHER_SEARCH_FILE_SCAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert!(!is_launcher_image_search_enabled(&features));
        assert!(!is_launcher_image_search_ica_enabled(&features));
        assert!(!is_launcher_image_search_ocr_enabled(&features));
        assert!(is_launcher_image_search_indexing_limit_enabled(&features));
        assert!(!is_launcher_image_search_debug_enabled(&features));
        assert!(!is_launcher_search_file_scan_enabled(&features));
    }

    #[test]
    fn image_search_needs_the_management_feature() {
        let mut features = FeatureList::default();
        features.set_enabled(&LAUNCHER_IMAGE_SEARCH, true);
        assert!(!is_launcher_image_search_enabled(&features));
        features.set_enabled(&FEATURE_MANAGEMENT_LOCAL_IMAGE_SEARCH, true);
        assert!(is_launcher_image_search_enabled(&features));
    }

    #[test]
    fn ica_needs_hardware_support() {
        let mut features = FeatureList::default();
        features.set_enabled(&LAUNCHER_IMAGE_SEARCH_ICA, true);
        assert!(!is_launcher_image_search_ica_enabled(&features));
        features.set_enabled(&ICA_SUPPORTED_BY_HARDWARE, true);
        assert!(is_launcher_image_search_ica_enabled(&features));
    }
}
