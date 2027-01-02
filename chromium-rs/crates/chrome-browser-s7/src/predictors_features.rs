// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/predictors/predictors_features.{h,cc}`.
//!
//! The C++ reads the global `FeatureList`; here the list is passed in. The
//! default of `kLoadingPredictorPrefetch` is the one for systems other than
//! Android, which is disabled.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureList, FeatureParam, ParamValue};

pub const ASYNC_PREDICTOR_DB_UPDATE: Feature = Feature {
    name: "AsyncPredictorDbUpdate",
    enabled_by_default: true,
};
pub const LOADING_PREDICTOR_USE_LOCAL_PREDICTIONS: Feature = Feature {
    name: "LoadingPredictorUseLocalPredictions",
    enabled_by_default: true,
};
pub const LOADING_ONLY_LEARN_HIGH_PRIORITY_RESOURCES: Feature = Feature {
    name: "LoadingOnlyLearnHighPriorityResources",
    enabled_by_default: true,
};
pub const LOADING_PREDICTOR_USE_OPTIMIZATION_GUIDE: Feature = Feature {
    name: "LoadingPredictorUseOptimizationGuide",
    enabled_by_default: true,
};
pub const LOADING_PREDICTOR_PRECONNECT_CREDENTIALS_MODE: Feature = Feature {
    name: "LoadingPredictorPreconnectCredentialsMode",
    enabled_by_default: false,
};

/// `kLoadingPredictorPreconnectBothCredentialModes`, default true.
pub const LOADING_PREDICTOR_PRECONNECT_BOTH_CREDENTIAL_MODES: FeatureParam<bool> = FeatureParam {
    feature: &LOADING_PREDICTOR_PRECONNECT_CREDENTIALS_MODE,
    name: "preconnect_both_credential_modes",
    default: true,
};

/// `kLoadingPredictorPrefetch`. Enabled by default only on Android.
pub const LOADING_PREDICTOR_PREFETCH: Feature = Feature {
    name: "LoadingPredictorPrefetch",
    enabled_by_default: false,
};

pub const LOADING_PREDICTOR_PREFETCH_USE_READ_AND_DISCARD_BODY: Feature = Feature {
    name: "LoadingPredictorPrefetchUseReadAndDiscardBody",
    enabled_by_default: false,
};

/// `features::PrefetchSubresourceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefetchSubresourceType {
    All,
    Css,
    JsAndCss,
}

const PREFETCH_SUBRESOURCE_TYPE_PARAM_OPTIONS: &[(&str, PrefetchSubresourceType)] = &[
    ("all", PrefetchSubresourceType::All),
    ("css", PrefetchSubresourceType::Css),
    ("js_css", PrefetchSubresourceType::JsAndCss),
];

/// `kLoadingPredictorPrefetchSubresourceType`, default `kAll`.
pub const LOADING_PREDICTOR_PREFETCH_SUBRESOURCE_TYPE: EnumFeatureParam<PrefetchSubresourceType> =
    EnumFeatureParam {
        feature: &LOADING_PREDICTOR_PREFETCH,
        name: "subresource_type",
        default: PrefetchSubresourceType::All,
        options: PREFETCH_SUBRESOURCE_TYPE_PARAM_OPTIONS,
    };

pub const PREFETCH_MANAGER_USE_NETWORK_CONTEXT_PREFETCH: Feature = Feature {
    name: "PrefetchManagerUseNetworkContextPrefetch",
    enabled_by_default: false,
};

/// `ShouldUseLocalPredictions()`.
pub fn should_use_local_predictions(features: &FeatureList) -> bool {
    features.is_enabled(&LOADING_PREDICTOR_USE_LOCAL_PREDICTIONS)
}

/// `ShouldUseOptimizationGuidePredictions()`: false when the feature is off,
/// else the `use_predictions` parameter, default true.
pub fn should_use_optimization_guide_predictions(features: &FeatureList) -> bool {
    if !features.is_enabled(&LOADING_PREDICTOR_USE_OPTIMIZATION_GUIDE) {
        return false;
    }
    bool_param(
        features,
        &LOADING_PREDICTOR_USE_OPTIMIZATION_GUIDE,
        "use_predictions",
        true,
    )
}

/// `ShouldAlwaysRetrieveOptimizationGuidePredictions()`: the
/// `always_retrieve_predictions` parameter, default false.
pub fn should_always_retrieve_optimization_guide_predictions(features: &FeatureList) -> bool {
    bool_param(
        features,
        &LOADING_PREDICTOR_USE_OPTIMIZATION_GUIDE,
        "always_retrieve_predictions",
        false,
    )
}

/// `base::GetFieldTrialParamByFeatureAsBool`: the parameter is read only
/// while the feature is on, and the default is used for an unset or invalid
/// value.
fn bool_param(features: &FeatureList, feature: &Feature, name: &str, default: bool) -> bool {
    features
        .param(feature, name)
        .and_then(bool::parse_param)
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert!(should_use_local_predictions(&features));
        assert!(should_use_optimization_guide_predictions(&features));
        assert!(!should_always_retrieve_optimization_guide_predictions(
            &features
        ));
        assert!(!features.is_enabled(&LOADING_PREDICTOR_PREFETCH));
        assert_eq!(
            LOADING_PREDICTOR_PREFETCH_SUBRESOURCE_TYPE.get(&features),
            PrefetchSubresourceType::All
        );
        assert!(LOADING_PREDICTOR_PRECONNECT_BOTH_CREDENTIAL_MODES.get(&features));
    }

    #[test]
    fn optimization_guide_parameters() {
        let mut features = FeatureList::default();
        features.set_param(
            &LOADING_PREDICTOR_USE_OPTIMIZATION_GUIDE,
            "use_predictions",
            "false",
        );
        features.set_param(
            &LOADING_PREDICTOR_USE_OPTIMIZATION_GUIDE,
            "always_retrieve_predictions",
            "true",
        );
        assert!(!should_use_optimization_guide_predictions(&features));
        assert!(should_always_retrieve_optimization_guide_predictions(
            &features
        ));
        features.set_enabled(&LOADING_PREDICTOR_USE_OPTIMIZATION_GUIDE, false);
        assert!(!should_use_optimization_guide_predictions(&features));
        assert!(!should_always_retrieve_optimization_guide_predictions(
            &features
        ));
    }

    #[test]
    fn prefetch_subresource_type_options() {
        let mut features = FeatureList::default();
        features.set_enabled(&LOADING_PREDICTOR_PREFETCH, true);
        features.set_param(&LOADING_PREDICTOR_PREFETCH, "subresource_type", "js_css");
        assert_eq!(
            LOADING_PREDICTOR_PREFETCH_SUBRESOURCE_TYPE.get(&features),
            PrefetchSubresourceType::JsAndCss
        );
    }
}
