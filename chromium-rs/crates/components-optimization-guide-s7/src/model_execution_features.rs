// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/model_execution_features.h`
//! and `model_execution_features.cc`.
//!
//! The C++ features are in the namespace `optimization_guide::features::internal`.
//! Their names are the C++ names without the leading `k`. `base::FeatureList` is
//! process-wide in C++, so every function that reads a feature takes the list.

use std::collections::BTreeSet;

use chromium_base::feature::{Feature, FeatureList};
use components_optimization_guide_s1::feature_keys::{
    UserVisibleFeatureKey, ALL_USER_VISIBLE_FEATURE_KEYS,
};

/// `BASE_FEATURE(kComposeSettingsVisibility, base::FEATURE_DISABLED_BY_DEFAULT)`.
pub static COMPOSE_SETTINGS_VISIBILITY: Feature = Feature {
    name: "ComposeSettingsVisibility",
    enabled_by_default: false,
};

/// `kWallpaperSearchSettingsVisibility`.
pub static WALLPAPER_SEARCH_SETTINGS_VISIBILITY: Feature = Feature {
    name: "WallpaperSearchSettingsVisibility",
    enabled_by_default: false,
};

/// `kFindsSettingsVisibility`.
pub static FINDS_SETTINGS_VISIBILITY: Feature = Feature {
    name: "FindsSettingsVisibility",
    enabled_by_default: false,
};

/// `kPasswordChangeSubmission`, named `PasswordChangeSubmissionSettingsVisibility`.
pub static PASSWORD_CHANGE_SUBMISSION: Feature = Feature {
    name: "PasswordChangeSubmissionSettingsVisibility",
    enabled_by_default: false,
};

/// `kContextualCueingSettingsVisibility`.
pub static CONTEXTUAL_CUEING_SETTINGS_VISIBILITY: Feature = Feature {
    name: "ContextualCueingSettingsVisibility",
    enabled_by_default: false,
};

/// `kComposeGraduated`.
pub static COMPOSE_GRADUATED: Feature = Feature {
    name: "ComposeGraduated",
    enabled_by_default: true,
};

/// `kWallpaperSearchGraduated`.
pub static WALLPAPER_SEARCH_GRADUATED: Feature = Feature {
    name: "WallpaperSearchGraduated",
    enabled_by_default: true,
};

/// `kFindsGraduated`.
pub static FINDS_GRADUATED: Feature = Feature {
    name: "FindsGraduated",
    enabled_by_default: true,
};

/// `kModelExecutionCapabilityDisable`.
pub static MODEL_EXECUTION_CAPABILITY_DISABLE: Feature = Feature {
    name: "ModelExecutionCapabilityDisable",
    enabled_by_default: false,
};

/// `kPrivateExecuteRequest`.
pub static PRIVATE_EXECUTE_REQUEST: Feature = Feature {
    name: "PrivateExecuteRequest",
    enabled_by_default: true,
};

/// `kPreconnectSocketsOnExecuteModel`.
pub static PRECONNECT_SOCKETS_ON_EXECUTE_MODEL: Feature = Feature {
    name: "PreconnectSocketsOnExecuteModel",
    enabled_by_default: false,
};

/// `GetFieldTrialParamByFeatureAsBool()`: the parameter as a bool, or the
/// default when the feature is off, the parameter is missing, or its value is
/// neither `true` nor `false`.
pub fn get_field_trial_param_by_feature_as_bool(
    feature_list: &FeatureList,
    feature: &Feature,
    param_name: &str,
    default_value: bool,
) -> bool {
    match feature_list.param(feature, param_name) {
        Some("true") => true,
        Some("false") => false,
        _ => default_value,
    }
}

/// `IsGraduatedFeature()`: whether the feature is past its trial. Contextual
/// cueing is always opt-out, so it is never graduated.
pub fn is_graduated_feature(feature_list: &FeatureList, feature: UserVisibleFeatureKey) -> bool {
    match feature {
        UserVisibleFeatureKey::Compose => feature_list.is_enabled(&COMPOSE_GRADUATED),
        UserVisibleFeatureKey::WallpaperSearch => {
            feature_list.is_enabled(&WALLPAPER_SEARCH_GRADUATED)
        }
        UserVisibleFeatureKey::PasswordChangeSubmission => false,
        UserVisibleFeatureKey::Finds => feature_list.is_enabled(&FINDS_GRADUATED),
        UserVisibleFeatureKey::ContextualCueing => false,
    }
}

/// `GetFeatureToUseToCheckSettingsVisibility()`: the feature whose parameters
/// say whether the settings show the feature.
pub fn get_feature_to_use_to_check_settings_visibility(
    feature: UserVisibleFeatureKey,
) -> &'static Feature {
    match feature {
        UserVisibleFeatureKey::Compose => &COMPOSE_SETTINGS_VISIBILITY,
        UserVisibleFeatureKey::WallpaperSearch => &WALLPAPER_SEARCH_SETTINGS_VISIBILITY,
        UserVisibleFeatureKey::PasswordChangeSubmission => &PASSWORD_CHANGE_SUBMISSION,
        UserVisibleFeatureKey::Finds => &FINDS_SETTINGS_VISIBILITY,
        UserVisibleFeatureKey::ContextualCueing => &CONTEXTUAL_CUEING_SETTINGS_VISIBILITY,
    }
}

/// `GetAllowedFeaturesForUnsignedUser()`: the features whose visibility
/// parameter `allow_unsigned_user` is true.
pub fn get_allowed_features_for_unsigned_user(
    feature_list: &FeatureList,
) -> BTreeSet<UserVisibleFeatureKey> {
    ALL_USER_VISIBLE_FEATURE_KEYS
        .into_iter()
        .filter(|&key| {
            let feature = get_feature_to_use_to_check_settings_visibility(key);
            get_field_trial_param_by_feature_as_bool(
                feature_list,
                feature,
                "allow_unsigned_user",
                false,
            )
        })
        .collect()
}

/// `ShouldEnableFeatureWhenMainToggleOn()`: the parameter
/// `enable_feature_when_main_toggle_on`, which is true by default.
pub fn should_enable_feature_when_main_toggle_on(
    feature_list: &FeatureList,
    feature: UserVisibleFeatureKey,
) -> bool {
    let visibility_feature = get_feature_to_use_to_check_settings_visibility(feature);
    get_field_trial_param_by_feature_as_bool(
        feature_list,
        visibility_feature,
        "enable_feature_when_main_toggle_on",
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_features_for_unsigned_user() {
        let list = FeatureList::default();
        assert!(get_allowed_features_for_unsigned_user(&list).is_empty());

        let mut list = FeatureList::default();
        list.set_enabled(&COMPOSE_SETTINGS_VISIBILITY, true);
        list.set_param(&COMPOSE_SETTINGS_VISIBILITY, "allow_unsigned_user", "true");
        list.set_enabled(&WALLPAPER_SEARCH_SETTINGS_VISIBILITY, true);
        list.set_param(
            &WALLPAPER_SEARCH_SETTINGS_VISIBILITY,
            "allow_unsigned_user",
            "true",
        );
        assert_eq!(
            get_allowed_features_for_unsigned_user(&list),
            BTreeSet::from([
                UserVisibleFeatureKey::Compose,
                UserVisibleFeatureKey::WallpaperSearch,
            ])
        );

        let mut list = FeatureList::default();
        list.set_enabled(&COMPOSE_SETTINGS_VISIBILITY, true);
        list.set_param(&COMPOSE_SETTINGS_VISIBILITY, "allow_unsigned_user", "false");
        list.set_enabled(&WALLPAPER_SEARCH_SETTINGS_VISIBILITY, true);
        list.set_param(
            &WALLPAPER_SEARCH_SETTINGS_VISIBILITY,
            "allow_unsigned_user",
            "true",
        );
        assert_eq!(
            get_allowed_features_for_unsigned_user(&list),
            BTreeSet::from([UserVisibleFeatureKey::WallpaperSearch])
        );
    }

    #[test]
    fn main_toggle_and_graduation() {
        let list = FeatureList::default();
        assert!(should_enable_feature_when_main_toggle_on(
            &list,
            UserVisibleFeatureKey::Finds
        ));
        assert!(is_graduated_feature(&list, UserVisibleFeatureKey::Compose));
        assert!(!is_graduated_feature(
            &list,
            UserVisibleFeatureKey::ContextualCueing
        ));
    }
}
