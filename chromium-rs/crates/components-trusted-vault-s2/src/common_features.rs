// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/common_features.h` and
//! `.cc`.
//!
//! `kDelayUnsafeAds`, `kInsecureDelayParam` and `kNonIsolatedDelayParam` are
//! only declared here. Their definitions are in a file that is not in the
//! source tree, so they are not ported (see `PORTED.tsv`).

use chromium_base::feature::Feature;

/// `kAdTagging`.
pub static AD_TAGGING: Feature = Feature {
    name: "AdTagging",
    enabled_by_default: true,
};

/// `kSubresourceFilterPrewarm`.
pub static SUBRESOURCE_FILTER_PREWARM: Feature = Feature {
    name: "SubresourceFilterPrewarm",
    enabled_by_default: false,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn default_states_match_the_cpp_macros() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&AD_TAGGING));
        assert!(!features.is_enabled(&SUBRESOURCE_FILTER_PREWARM));
    }
}
