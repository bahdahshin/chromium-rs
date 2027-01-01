// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_load_metrics/browser/features.{h,cc}`: the
//! feature flags of `page_load_metrics::features`.

use chromium_base::feature::{Feature, FeatureParam};

/// Whether to send continuous events - kTouchMove, kGestureScrollUpdate,
/// kGesturePinchUpdate, to page load tracker observers.
pub static SEND_CONTINUOUS_INPUT_EVENTS_TO_OBSERVERS: Feature = Feature {
    name: "SendContinuousInputEventsToObservers",
    enabled_by_default: false,
};

/// The feature flag to enable beacon leakage-related logging logic.
pub static BEACON_LEAKAGE_LOGGING: Feature = Feature {
    name: "BeaconLeakageLogging",
    enabled_by_default: true,
};

/// The param name of the URL category for beacon-leakage-related logging logic.
pub static BEACON_LEAKAGE_LOGGING_CATEGORY_PARAM_NAME: FeatureParam<&'static str> = FeatureParam {
    feature: &BEACON_LEAKAGE_LOGGING,
    name: "category_param_name",
    default: "category",
};

/// The prefix of the URL category for beacon-leakage-related logging logic.
pub static BEACON_LEAKAGE_LOGGING_CATEGORY_PREFIX: FeatureParam<&'static str> = FeatureParam {
    feature: &BEACON_LEAKAGE_LOGGING,
    name: "category_prefix",
    default: "",
};

/// Enables to emit zero values for some key metrics when back-forward cache is
/// used.
///
/// With this flag disabled, no samples are emitted for regular VOLT metrics
/// after the page is restored from the back-forward cache. This means that we
/// will miss a lot of metrics for history navigations after we launch back-
/// forward cache. As metrics for history navigations tend to be better figures
/// than other navigations (e.g., due to network cache), the average of such
/// metrics values will become worse and might seem regression if we don't take
/// any actions.
///
/// To mitigate this issue, we plan to emit 0 samples for such key metrics for
/// back-forward navigations. This is implemented behind this flag so far, and we
/// will enable this by default when we reach the conclusion how to adjust them.
///
/// For cumulative layout shift scores, we use actual score values for back-
/// forward cache navigations instead of 0s.
pub static BACK_FORWARD_CACHE_EMIT_ZERO_SAMPLES_FOR_KEY_METRICS: Feature = Feature {
    name: "BackForwardCacheEmitZeroSamplesForKeyMetrics",
    enabled_by_default: false,
};

pub static CLICK_INPUT_TRACKER: Feature = Feature {
    name: "ClickInputTracker",
    enabled_by_default: true,
};

pub static PAID_CONTENT_METRICS_OBSERVER: Feature = Feature {
    name: "PaidContentMetricsObserver",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn default_states() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&SEND_CONTINUOUS_INPUT_EVENTS_TO_OBSERVERS));
        assert!(features.is_enabled(&BEACON_LEAKAGE_LOGGING));
        assert!(!features.is_enabled(&BACK_FORWARD_CACHE_EMIT_ZERO_SAMPLES_FOR_KEY_METRICS));
        assert!(features.is_enabled(&CLICK_INPUT_TRACKER));
        assert!(features.is_enabled(&PAID_CONTENT_METRICS_OBSERVER));
    }

    #[test]
    fn feature_names_have_no_k_prefix() {
        assert_eq!(BEACON_LEAKAGE_LOGGING.name, "BeaconLeakageLogging");
        assert_eq!(
            BACK_FORWARD_CACHE_EMIT_ZERO_SAMPLES_FOR_KEY_METRICS.name,
            "BackForwardCacheEmitZeroSamplesForKeyMetrics"
        );
    }

    #[test]
    fn category_params_have_defaults() {
        let features = FeatureList::default();
        assert_eq!(
            BEACON_LEAKAGE_LOGGING_CATEGORY_PARAM_NAME.get_string(&features),
            "category"
        );
        assert_eq!(
            BEACON_LEAKAGE_LOGGING_CATEGORY_PREFIX.get_string(&features),
            ""
        );
    }

    #[test]
    fn category_params_read_overrides() {
        let mut features = FeatureList::default();
        features.set_param(&BEACON_LEAKAGE_LOGGING, "category_param_name", "cat");
        features.set_param(&BEACON_LEAKAGE_LOGGING, "category_prefix", "pre");
        assert_eq!(
            BEACON_LEAKAGE_LOGGING_CATEGORY_PARAM_NAME.get_string(&features),
            "cat"
        );
        assert_eq!(
            BEACON_LEAKAGE_LOGGING_CATEGORY_PREFIX.get_string(&features),
            "pre"
        );
    }

    #[test]
    fn category_param_is_default_when_feature_is_off() {
        let mut features = FeatureList::default();
        features.set_enabled(&BEACON_LEAKAGE_LOGGING, false);
        features.set_param(&BEACON_LEAKAGE_LOGGING, "category_param_name", "cat");
        assert_eq!(
            BEACON_LEAKAGE_LOGGING_CATEGORY_PARAM_NAME.get_string(&features),
            "category"
        );
    }

    #[test]
    fn empty_category_prefix_value_is_kept() {
        let mut features = FeatureList::default();
        features.set_param(&BEACON_LEAKAGE_LOGGING, "category_prefix", "");
        assert_eq!(
            BEACON_LEAKAGE_LOGGING_CATEGORY_PREFIX.get_string(&features),
            ""
        );
    }
}
