// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history_clusters/core/features.{h,cc}`.
//!
//! The C++ keeps the features in `history_clusters::internal` and some outside
//! it. The Rust names are flat, since the C++ `internal` namespace only marks
//! the features that `Config` used to hold.

use chromium_base::feature::{Feature, FeatureParam};

/// `kJourneysImages`: enables images for Journeys in the UI.
pub static JOURNEYS_IMAGES: Feature = Feature {
    name: "JourneysImages",
    enabled_by_default: true,
};

/// `kJourneysImagesCover`: enables images to cover the full container for
/// Journeys in the UI.
pub static JOURNEYS_IMAGES_COVER: FeatureParam<bool> = FeatureParam {
    feature: &JOURNEYS_IMAGES,
    name: "JourneysImagesCover",
    default: true,
};

/// `kOmniboxHistoryClusterProvider`: enables the `HistoryClusterProvider` to
/// surface Journeys as a suggestion row. Journeys must also be enabled for this
/// to take effect.
pub static OMNIBOX_HISTORY_CLUSTER_PROVIDER: Feature = Feature {
    name: "JourneysOmniboxHistoryClusterProvider",
    enabled_by_default: false,
};

/// `kNonUserVisibleDebug`: enables debug info in non-user-visible surfaces, like
/// Chrome Inspector. Does nothing if Journeys is disabled.
pub static NON_USER_VISIBLE_DEBUG: Feature = Feature {
    name: "JourneysNonUserVisibleDebug",
    enabled_by_default: false,
};

/// `kUserVisibleDebug`: enables debug info in user-visible surfaces, like the
/// WebUI page. Does nothing if Journeys is disabled.
pub static USER_VISIBLE_DEBUG: Feature = Feature {
    name: "JourneysUserVisibleDebug",
    enabled_by_default: false,
};

/// `kSearchesFindUngroupedVisits`: enables Side Panel Grouped History and WebUI
/// Grouped History to find ungrouped visits as well when the user has typed a
/// search query.
pub static SEARCHES_FIND_UNGROUPED_VISITS: Feature = Feature {
    name: "GroupedHistorySearchesFindUngroupedVisits",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;

    use super::*;

    #[test]
    fn feature_names_and_defaults() {
        assert_eq!("JourneysImages", JOURNEYS_IMAGES.name);
        assert!(JOURNEYS_IMAGES.enabled_by_default);
        assert_eq!(
            "JourneysOmniboxHistoryClusterProvider",
            OMNIBOX_HISTORY_CLUSTER_PROVIDER.name
        );
        assert!(!OMNIBOX_HISTORY_CLUSTER_PROVIDER.enabled_by_default);
        assert_eq!("JourneysNonUserVisibleDebug", NON_USER_VISIBLE_DEBUG.name);
        assert!(!NON_USER_VISIBLE_DEBUG.enabled_by_default);
        assert_eq!("JourneysUserVisibleDebug", USER_VISIBLE_DEBUG.name);
        assert!(!USER_VISIBLE_DEBUG.enabled_by_default);
        assert_eq!(
            "GroupedHistorySearchesFindUngroupedVisits",
            SEARCHES_FIND_UNGROUPED_VISITS.name
        );
        assert!(SEARCHES_FIND_UNGROUPED_VISITS.enabled_by_default);
    }

    #[test]
    fn cover_param_defaults_to_true_and_follows_its_feature() {
        let mut features = FeatureList::default();
        assert!(JOURNEYS_IMAGES_COVER.get(&features));
        features.set_param(&JOURNEYS_IMAGES, "JourneysImagesCover", "false");
        assert!(!JOURNEYS_IMAGES_COVER.get(&features));
        features.set_enabled(&JOURNEYS_IMAGES, false);
        // The feature is off, so its parameter is not read.
        assert!(JOURNEYS_IMAGES_COVER.get(&features));
    }
}
