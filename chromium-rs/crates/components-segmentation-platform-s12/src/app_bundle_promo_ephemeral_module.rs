// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/app_bundle_promo_ephemeral_module.{h,cc}`.
//!
//! This module keeps its impression count in the local state, not in the
//! profile prefs. The C++ class reads the global feature list for the forced
//! result. This port takes that list as a `FeatureList`.

use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use chromium_base::value::Value;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s2::embedder::home_modules::card_selection_info::{
    CardSelectionInfo, ShowResult,
};
use components_segmentation_platform_s2::embedder::home_modules::card_selection_signals::{
    CardSelectionSignals, EphemeralHomeModuleRank, SignalKey,
};
use components_segmentation_platform_s2::embedder::home_modules::constants::{
    APP_BUNDLE_APPS_INSTALLED_COUNT, APP_BUNDLE_PROMO_EPHEMERAL_MODULE,
};
use components_segmentation_platform_s2::embedder::home_modules::ephemeral_module_utils::get_forced_ephemeral_module_show_result;
use components_segmentation_platform_s2::internal::metadata::feature_query::{
    create_feature_query_from_custom_input_name, FeatureQuery,
};

/// `kAppBundleAppsInstalledCountSignalKey`: the key of the signal that counts
/// the bundle apps installed on the device.
pub const APP_BUNDLE_APPS_INSTALLED_COUNT_SIGNAL_KEY: &str = "app_bundle_apps_installed_count";

/// `kMaxAppBundlePromoImpressions`: the number of times the card is shown.
pub const MAX_APP_BUNDLE_PROMO_IMPRESSIONS: i32 = 3;

/// `kMaxAppBundleAppsInstalled`: the card is shown while at most this many bundle
/// apps are installed.
pub const MAX_APP_BUNDLE_APPS_INSTALLED: i32 = 4;

/// `kAppBundlePromoEphemeralModuleImpressionCounterPref`.
const IMPRESSION_COUNTER_PREF: &str =
    "ephemeral_pref_counter.app_bundle_promo_ephemeral_module_counter";

/// `AppBundlePromoEphemeralModule`: the ephemeral home module that promotes the
/// app bundle.
pub struct AppBundlePromoEphemeralModule {
    /// The feature list that the forced result is read from.
    features: FeatureList,
}

impl AppBundlePromoEphemeralModule {
    /// `AppBundlePromoEphemeralModule()`. `features` is the feature list that the
    /// forced result is read from.
    pub fn new(features: FeatureList) -> Self {
        Self { features }
    }

    /// `RegisterLocalStatePrefs(registry)`.
    pub fn register_local_state_prefs(registry: &PrefRegistry) {
        registry.register_preference(
            IMPRESSION_COUNTER_PREF,
            Value::Int(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }

    /// `IsModuleLabel(label)`.
    pub fn is_module_label(label: &str) -> bool {
        label == APP_BUNDLE_PROMO_EPHEMERAL_MODULE
    }

    /// `IsEnabled(local_state)`. `features` is the feature list that the forced
    /// result is read from.
    pub fn is_enabled(local_state: &PrefService, features: &FeatureList) -> bool {
        // Handles forcing the module to be shown or hidden in the Magic Stack.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(features) {
            if let Some(label) = forced_result.result_label.as_deref() {
                if Self::is_module_label(label) {
                    return forced_result.position == EphemeralHomeModuleRank::Top;
                }
            }
        }

        // The module is shown until its maximum impression count is reached.
        let impression_count = local_state.get_integer(IMPRESSION_COUNTER_PREF);
        impression_count < MAX_APP_BUNDLE_PROMO_IMPRESSIONS
    }
}

impl CardSelectionInfo for AppBundlePromoEphemeralModule {
    fn card_name(&self) -> &str {
        APP_BUNDLE_PROMO_EPHEMERAL_MODULE
    }

    /// `GetInputs()`: the count of installed bundle apps.
    fn get_inputs(&mut self) -> BTreeMap<SignalKey, FeatureQuery> {
        BTreeMap::from([(
            APP_BUNDLE_APPS_INSTALLED_COUNT_SIGNAL_KEY.to_owned(),
            create_feature_query_from_custom_input_name(APP_BUNDLE_APPS_INSTALLED_COUNT),
        )])
    }

    /// `ComputeCardResult(signals)`. The label is set in every result, also when
    /// the card is not shown.
    fn compute_card_result(&self, signals: &CardSelectionSignals<'_>) -> ShowResult {
        // Check for a forced `ShowResult`.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(&self.features) {
            if let Some(label) = forced_result.result_label.as_deref() {
                if Self::is_module_label(label) {
                    return forced_result;
                }
            }
        }

        let position = match signals.get_signal(APP_BUNDLE_APPS_INSTALLED_COUNT_SIGNAL_KEY) {
            Some(apps_installed_count)
                if apps_installed_count <= MAX_APP_BUNDLE_APPS_INSTALLED as f32 =>
            {
                EphemeralHomeModuleRank::Top
            }
            _ => EphemeralHomeModuleRank::NotShown,
        };
        ShowResult {
            position,
            result_label: Some(APP_BUNDLE_PROMO_EPHEMERAL_MODULE.to_owned()),
        }
    }

    /// `OnShow(profile_prefs, local_state)`: this module counts the impression in
    /// the local state, so `profile_prefs` is not used.
    fn on_show(&mut self, _profile_prefs: Option<&PrefService>, local_state: Option<&PrefService>) {
        let Some(local_state) = local_state else {
            return;
        };
        let freshness_impression_count = local_state.get_integer(IMPRESSION_COUNTER_PREF);
        local_state.set_integer(
            IMPRESSION_COUNTER_PREF,
            freshness_impression_count.saturating_add(1),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{create_all_card_signals_without, make_profile_prefs};
    use components_segmentation_platform_s2::embedder::home_modules::card_selection_signals::AllCardSignals;

    fn register(registry: &PrefRegistry) {
        AppBundlePromoEphemeralModule::register_local_state_prefs(registry);
    }

    /// `TestComputeCardResultImpl`: the rank for one value of the installed count.
    fn test_compute_card_result_impl(apps_installed: f32, expected_rank: EphemeralHomeModuleRank) {
        let mut card = AppBundlePromoEphemeralModule::new(FeatureList::default());
        let all_signals: AllCardSignals =
            create_all_card_signals_without(&mut card, &[apps_installed], &[]);
        let card_signal =
            CardSelectionSignals::new(&all_signals, APP_BUNDLE_PROMO_EPHEMERAL_MODULE);
        let result = card.compute_card_result(&card_signal);
        assert_eq!(expected_rank, result.position);
    }

    #[test]
    fn test_get_inputs_returns_expected_inputs() {
        let mut card = AppBundlePromoEphemeralModule::new(FeatureList::default());
        let inputs = card.get_inputs();
        assert_eq!(inputs.len(), 1);
        // Verify that the inputs map contains the expected key.
        assert!(inputs.contains_key(APP_BUNDLE_APPS_INSTALLED_COUNT_SIGNAL_KEY));
    }

    #[test]
    fn test_compute_card_result() {
        // If there are `MAX_APP_BUNDLE_APPS_INSTALLED` or fewer bundle apps on a
        // user's device, the card should be shown. If there are more, then the
        // card should be hidden.
        test_compute_card_result_impl(
            MAX_APP_BUNDLE_APPS_INSTALLED as f32,
            EphemeralHomeModuleRank::Top,
        );
        test_compute_card_result_impl(
            (MAX_APP_BUNDLE_APPS_INSTALLED + 1) as f32,
            EphemeralHomeModuleRank::NotShown,
        );
    }

    #[test]
    fn is_enabled_returns_false_when_impression_limit_reached() {
        let local_state = make_profile_prefs(register);
        let mut card = AppBundlePromoEphemeralModule::new(FeatureList::default());
        let features = FeatureList::default();
        assert!(AppBundlePromoEphemeralModule::is_enabled(
            &local_state,
            &features
        ));
        // Show the card exactly the max amount of times allowed. This module uses
        // the local state, so it is passed as the second parameter.
        for i in 0..MAX_APP_BUNDLE_PROMO_IMPRESSIONS {
            assert!(
                AppBundlePromoEphemeralModule::is_enabled(&local_state, &features),
                "impression_count={i}"
            );
            card.on_show(None, Some(&local_state));
        }
        // Once the max impressions are hit, the card is no longer enabled.
        assert!(!AppBundlePromoEphemeralModule::is_enabled(
            &local_state,
            &features
        ));
    }
}
