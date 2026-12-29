// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/default_browser_promo_ephemeral_module.{h,cc}`.
//!
//! The C++ class reads the global feature list for the forced result and the
//! feature flag. This port takes that list as a `FeatureList`.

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
    DEFAULT_BROWSER_PROMO_EPHEMERAL_MODULE, IS_DEFAULT_BROWSER_CHROME_IOS, IS_NEW_USER,
};
use components_segmentation_platform_s2::embedder::home_modules::ephemeral_module_utils::get_forced_ephemeral_module_show_result;
use components_segmentation_platform_s2::internal::metadata::feature_query::{
    create_feature_query_from_custom_input_name, FeatureQuery,
};
use components_segmentation_platform_s2::public::features::{
    DEFAULT_BROWSER_MAGIC_STACK_IOS, MAX_DEFAULT_BROWSER_MAGIC_STACK_IOS_IMPRESSIONS,
};

/// `kIsDefaultBrowserSignalKey`: the key of the signal that says whether Chrome is
/// the default browser.
pub const IS_DEFAULT_BROWSER_SIGNAL_KEY: &str = "is_default_browser_chrome_ios";

/// `kDefaultBrowserPromoEphemeralModuleImpressionCounterPref`.
const IMPRESSION_COUNTER_PREF: &str =
    "ephemeral_pref_counter.default_browser_promo_ephemeral_module_counter";

/// `kDisqualifyingSignals`, in the sorted order of the C++ fixed flat set. A card
/// is not shown when one of them is set.
const DISQUALIFYING_SIGNALS: [&str; 2] = [IS_DEFAULT_BROWSER_SIGNAL_KEY, IS_NEW_USER];

/// `DefaultBrowserPromoEphemeralModule`: the ephemeral home module that promotes
/// setting Chrome as the default browser.
pub struct DefaultBrowserPromoEphemeralModule {
    /// The feature list that the forced result and the feature flag are read from.
    features: FeatureList,
}

impl DefaultBrowserPromoEphemeralModule {
    /// `DefaultBrowserPromoEphemeralModule()`.
    pub fn new(features: FeatureList) -> Self {
        Self { features }
    }

    /// `RegisterProfilePrefs(registry)`.
    pub fn register_profile_prefs(registry: &PrefRegistry) {
        registry.register_preference(
            IMPRESSION_COUNTER_PREF,
            Value::Int(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }

    /// `IsModuleLabel(label)`: whether `label` is a variation of this module.
    pub fn is_module_label(label: &str) -> bool {
        label == DEFAULT_BROWSER_PROMO_EPHEMERAL_MODULE
    }

    /// `IsEnabled(profile_prefs)`. `features` is the feature list that the flag and
    /// the forced result are read from.
    pub fn is_enabled(profile_prefs: &PrefService, features: &FeatureList) -> bool {
        if !features.is_enabled(&DEFAULT_BROWSER_MAGIC_STACK_IOS) {
            return false;
        }

        if let Some(forced_result) = get_forced_ephemeral_module_show_result(features) {
            if let Some(label) = forced_result.result_label.as_deref() {
                if Self::is_module_label(label) {
                    return forced_result.position == EphemeralHomeModuleRank::Top;
                }
            }
        }

        let impression_count = profile_prefs.get_integer(IMPRESSION_COUNTER_PREF);
        i64::from(impression_count)
            < i64::from(MAX_DEFAULT_BROWSER_MAGIC_STACK_IOS_IMPRESSIONS.get(features))
    }
}

impl CardSelectionInfo for DefaultBrowserPromoEphemeralModule {
    fn card_name(&self) -> &str {
        DEFAULT_BROWSER_PROMO_EPHEMERAL_MODULE
    }

    /// `GetInputs()`: the two signals that disqualify the card.
    fn get_inputs(&mut self) -> BTreeMap<SignalKey, FeatureQuery> {
        let mut map = BTreeMap::new();
        map.insert(
            IS_NEW_USER.to_owned(),
            create_feature_query_from_custom_input_name(IS_NEW_USER),
        );
        map.insert(
            IS_DEFAULT_BROWSER_SIGNAL_KEY.to_owned(),
            create_feature_query_from_custom_input_name(IS_DEFAULT_BROWSER_CHROME_IOS),
        );
        map
    }

    /// `ComputeCardResult(signals)`.
    fn compute_card_result(&self, signals: &CardSelectionSignals<'_>) -> ShowResult {
        // Check for a forced `ShowResult`. If it is forced to show or hide and the
        // module label matches this module, return it.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(&self.features) {
            if let Some(label) = forced_result.result_label.as_deref() {
                if Self::is_module_label(label) {
                    return forced_result;
                }
            }
        }

        // Prevent the card from showing if the user is a new user or they have Chrome
        // set as their default browser. All signals must have a value and must
        // evaluate to false, otherwise the card is not shown.
        // The C++ test is `value > 0`, so a NaN value does not disqualify the card.
        for signal in DISQUALIFYING_SIGNALS {
            match signals.get_signal(signal) {
                None => return ShowResult::with_position(EphemeralHomeModuleRank::NotShown),
                Some(value) if value > 0.0 => {
                    return ShowResult::with_position(EphemeralHomeModuleRank::NotShown);
                }
                Some(_) => {}
            }
        }

        // Show the card if the user is not a new user and they do not have Chrome
        // set as their default browser.
        ShowResult::with_label(
            EphemeralHomeModuleRank::Top,
            DEFAULT_BROWSER_PROMO_EPHEMERAL_MODULE,
        )
    }

    /// `OnShow(profile_prefs, local_state)`: counts one impression.
    fn on_show(&mut self, profile_prefs: Option<&PrefService>, _local_state: Option<&PrefService>) {
        let Some(profile_prefs) = profile_prefs else {
            return;
        };
        let freshness_impression_count = profile_prefs.get_integer(IMPRESSION_COUNTER_PREF);
        profile_prefs.set_integer(
            IMPRESSION_COUNTER_PREF,
            freshness_impression_count.saturating_add(1),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{create_all_card_signals, make_profile_prefs};

    /// Verifies that `ComputeCardResult` returns the expected rank for the given
    /// signals.
    fn test_compute_card_result_impl(
        is_new_user: f32,
        is_default_browser: f32,
        expected_rank: EphemeralHomeModuleRank,
    ) {
        let features = enabled_features();
        let mut card = DefaultBrowserPromoEphemeralModule::new(features);
        // The values are in the order of the sorted inputs.
        let all_signals = create_all_card_signals(&mut card, &[is_default_browser, is_new_user]);
        let card_signal =
            CardSelectionSignals::new(&all_signals, DEFAULT_BROWSER_PROMO_EPHEMERAL_MODULE);
        let result = card.compute_card_result(&card_signal);
        assert_eq!(expected_rank, result.position);
    }

    /// The feature list of `SetUp()`, with `kDefaultBrowserMagicStackIos` enabled.
    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&DEFAULT_BROWSER_MAGIC_STACK_IOS, true);
        features
    }

    #[test]
    fn test_get_inputs_returns_expected_inputs() {
        let mut card = DefaultBrowserPromoEphemeralModule::new(enabled_features());
        let inputs = card.get_inputs();
        assert_eq!(inputs.len(), 2);
        // Verify that the inputs map contains the expected keys.
        assert!(inputs.contains_key(IS_NEW_USER));
        assert!(inputs.contains_key(IS_DEFAULT_BROWSER_SIGNAL_KEY));
    }

    #[test]
    fn test_compute_card_result() {
        test_compute_card_result_impl(0.0, 0.0, EphemeralHomeModuleRank::Top);
        test_compute_card_result_impl(1.0, 0.0, EphemeralHomeModuleRank::NotShown);
        test_compute_card_result_impl(0.0, 1.0, EphemeralHomeModuleRank::NotShown);
        test_compute_card_result_impl(1.0, 1.0, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn nan_signal_does_not_disqualify_card() {
        // The C++ check is `value > 0`, which is false for NaN, so only a
        // positive value disqualifies the card.
        let features = enabled_features();
        let mut card = DefaultBrowserPromoEphemeralModule::new(features);
        let all_signals = create_all_card_signals(&mut card, &[0.0, f32::NAN]);
        let card_signal =
            CardSelectionSignals::new(&all_signals, DEFAULT_BROWSER_PROMO_EPHEMERAL_MODULE);
        let result = card.compute_card_result(&card_signal);
        assert_eq!(EphemeralHomeModuleRank::Top, result.position);
    }

    #[test]
    fn is_enabled_returns_false_when_impression_limit_reached() {
        let prefs = make_profile_prefs(DefaultBrowserPromoEphemeralModule::register_profile_prefs);
        let features = enabled_features();
        let mut card = DefaultBrowserPromoEphemeralModule::new(features.clone());
        assert!(DefaultBrowserPromoEphemeralModule::is_enabled(
            &prefs, &features
        ));

        let max_impressions = MAX_DEFAULT_BROWSER_MAGIC_STACK_IOS_IMPRESSIONS.get(&features);
        for _ in 0..max_impressions {
            assert!(DefaultBrowserPromoEphemeralModule::is_enabled(
                &prefs, &features
            ));
            card.on_show(Some(&prefs), None);
        }

        // Once max impressions are hit, it should no longer be enabled.
        assert!(!DefaultBrowserPromoEphemeralModule::is_enabled(
            &prefs, &features
        ));
    }
}
