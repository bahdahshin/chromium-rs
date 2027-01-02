// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/background_service/features.h` and
//! `features.cc`.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// Used to set configuration of download service through Finch. This is not
/// used to turn on/off the feature.
pub const DOWNLOAD_SERVICE_FEATURE: Feature = Feature {
    name: "DownloadService",
    enabled_by_default: false,
};

/// Used as a kill switch for CORS enforcement in Background Fetch jobs.
pub const BACKGROUND_FETCH_CORS_ENFORCEMENT: Feature = Feature {
    name: "BackgroundFetchCorsEnforcement",
    enabled_by_default: true,
};

/// Postpones starting opted-in high-priority downloads (such as prediction
/// models) while a page navigation is in progress.
pub const PAUSE_PREDICTION_MODEL_DOWNLOADS_DURING_NAVIGATION: Feature = Feature {
    name: "PausePredictionModelDownloadsDuringNavigation",
    enabled_by_default: false,
};

/// Settle delay after active navigations finish before starting downloads
/// postponed by `PAUSE_PREDICTION_MODEL_DOWNLOADS_DURING_NAVIGATION`.
pub const NAVIGATION_POSTPONE_RESUME_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PAUSE_PREDICTION_MODEL_DOWNLOADS_DURING_NAVIGATION,
    name: "NavigationPostponeResumeDelay",
    default: TimeDelta::from_millis(500),
};

/// Maximum duration from `Entry::create_time` (including initial service
/// startup delay such as `network_startup_delay`) that an individual download
/// may be postponed by `PAUSE_PREDICTION_MODEL_DOWNLOADS_DURING_NAVIGATION`
/// during continuous browsing.
pub const MAX_NAVIGATION_POSTPONE_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PAUSE_PREDICTION_MODEL_DOWNLOADS_DURING_NAVIGATION,
    name: "MaxNavigationPostponeDelay",
    default: TimeDelta::from_secs(6),
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn feature_defaults_match_cpp() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&DOWNLOAD_SERVICE_FEATURE));
        assert!(features.is_enabled(&BACKGROUND_FETCH_CORS_ENFORCEMENT));
        assert!(!features.is_enabled(&PAUSE_PREDICTION_MODEL_DOWNLOADS_DURING_NAVIGATION));
        assert_eq!(
            NAVIGATION_POSTPONE_RESUME_DELAY.get(&features),
            TimeDelta::from_millis(500)
        );
        assert_eq!(
            MAX_NAVIGATION_POSTPONE_DELAY.get(&features),
            TimeDelta::from_secs(6)
        );
    }

    #[test]
    fn feature_params_are_read_when_feature_is_on() {
        let mut features = FeatureList::default();
        features.set_enabled(&PAUSE_PREDICTION_MODEL_DOWNLOADS_DURING_NAVIGATION, true);
        features.set_param(
            &PAUSE_PREDICTION_MODEL_DOWNLOADS_DURING_NAVIGATION,
            "NavigationPostponeResumeDelay",
            "1500ms",
        );
        assert_eq!(
            NAVIGATION_POSTPONE_RESUME_DELAY.get(&features),
            TimeDelta::from_millis(1500)
        );
        assert_eq!(
            MAX_NAVIGATION_POSTPONE_DELAY.get(&features),
            TimeDelta::from_secs(6)
        );
    }
}
