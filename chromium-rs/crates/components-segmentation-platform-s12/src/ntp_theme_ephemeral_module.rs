// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/ntp_theme_ephemeral_module.{h,cc}`.
//!
//! The C++ class reads the global feature list for the forced result and the
//! NTP theme feature flag. This port takes that list as a
//! `FeatureList`.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::value::Value;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s1::embedder::home_modules::tips_manager::constants::TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT;
use components_segmentation_platform_s2::embedder::home_modules::card_selection_info::{
    CardSelectionInfo, ShowResult,
};
use components_segmentation_platform_s2::embedder::home_modules::card_selection_signals::{
    CardSelectionSignals, EphemeralHomeModuleRank, SignalKey,
};
use components_segmentation_platform_s2::embedder::home_modules::constants::{
    IS_NEW_USER, LACKS_NTP_BACKGROUND, NTP_BACKGROUND_NOT_SELECTED_RECENTLY,
    NTP_THEME_EPHEMERAL_MODULE,
};
use components_segmentation_platform_s2::embedder::home_modules::ephemeral_module_utils::get_forced_ephemeral_module_show_result;
use components_segmentation_platform_s2::internal::metadata::feature_query::{
    create_feature_query_from_custom_input_name, FeatureQuery,
};
use components_segmentation_platform_s2::public::features::MAGIC_STACK_NTP_THEME_TIP_IOS;

/// `kNTPThemeEphemeralModuleImpressionCounterPref`.
const IMPRESSION_COUNTER_PREF: &str = "ephemeral_pref_counter.ntp_theme_ephemeral_module_counter";

/// `kNTPThemeEphemeralModuleInteractedPref`.
const INTERACTED_PREF: &str = "ephemeral_pref_interacted.ntp_theme_ephemeral_module_interacted";

/// `kRequiredSignals`: all of them must be present and `> 0`.
const REQUIRED_SIGNALS: [&str; 2] = [LACKS_NTP_BACKGROUND, NTP_BACKGROUND_NOT_SELECTED_RECENTLY];

/// `kDisqualifyingSignals`: if one of them is `> 0`, the card is not shown.
const DISQUALIFYING_SIGNALS: [&str; 1] = [IS_NEW_USER];

/// `NTPThemeEphemeralModule`: the ephemeral home module that suggests a new tab
/// page theme.
pub struct NtpThemeEphemeralModule {
    /// The profile prefs that the impression count and the interaction state
    /// are read from.
    profile_prefs: Rc<PrefService>,
    /// The feature list that the forced result and the feature flag are read
    /// from.
    features: FeatureList,
}

impl NtpThemeEphemeralModule {
    /// `NTPThemeEphemeralModule(profile_prefs)`.
    pub fn new(profile_prefs: Rc<PrefService>, features: FeatureList) -> Self {
        Self {
            profile_prefs,
            features,
        }
    }

    /// `RegisterProfilePrefs(registry)`.
    pub fn register_profile_prefs(registry: &PrefRegistry) {
        registry.register_preference(
            IMPRESSION_COUNTER_PREF,
            Value::Int(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            INTERACTED_PREF,
            Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }

    /// `ClearProfilePrefs(profile_prefs)`.
    pub fn clear_profile_prefs(profile_prefs: &PrefService) {
        profile_prefs.clear_pref(IMPRESSION_COUNTER_PREF);
        profile_prefs.clear_pref(INTERACTED_PREF);
    }

    /// `IsModuleLabel(label)`.
    pub fn is_module_label(label: &str) -> bool {
        label == NTP_THEME_EPHEMERAL_MODULE
    }

    /// `IsEnabled(profile_prefs)`. `features` is the feature list that the
    /// forced result and the feature flag are read from.
    pub fn is_enabled(profile_prefs: &PrefService, features: &FeatureList) -> bool {
        // If forced to show or hide, and the label matches this module, the
        // forced result decides.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(features) {
            if let Some(label) = forced_result.result_label.as_deref() {
                if Self::is_module_label(label) {
                    return forced_result.position == EphemeralHomeModuleRank::Top;
                }
            }
        }

        let impression_count = profile_prefs.get_integer(IMPRESSION_COUNTER_PREF);
        features.is_enabled(&MAGIC_STACK_NTP_THEME_TIP_IOS)
            && impression_count < TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT
    }
}

impl CardSelectionInfo for NtpThemeEphemeralModule {
    fn card_name(&self) -> &str {
        NTP_THEME_EPHEMERAL_MODULE
    }

    /// `GetInputs()`: the two signals of this card.
    fn get_inputs(&mut self) -> BTreeMap<SignalKey, FeatureQuery> {
        let mut map = BTreeMap::new();
        for key in [
            IS_NEW_USER,
            LACKS_NTP_BACKGROUND,
            NTP_BACKGROUND_NOT_SELECTED_RECENTLY,
        ] {
            map.insert(
                key.to_owned(),
                create_feature_query_from_custom_input_name(key),
            );
        }
        map
    }

    /// `ComputeCardResult(signals)`.
    fn compute_card_result(&self, signals: &CardSelectionSignals<'_>) -> ShowResult {
        // Check for a forced `ShowResult`.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(&self.features) {
            if let Some(label) = forced_result.result_label.as_deref() {
                if Self::is_module_label(label) {
                    return forced_result;
                }
            }
        }

        if self.profile_prefs.get_boolean(INTERACTED_PREF) {
            return ShowResult::with_position(EphemeralHomeModuleRank::NotShown);
        }

        // All the required signals must be present and positive.
        for signal in REQUIRED_SIGNALS {
            match signals.get_signal(signal) {
                // The C++ check is `!has_value() || value <= 0`, which does not
                // reject NaN.
                Some(value) if value.is_nan() || value > 0.0 => {}
                _ => return ShowResult::with_position(EphemeralHomeModuleRank::NotShown),
            }
        }

        // No disqualifying signal may be present and positive.
        for signal in DISQUALIFYING_SIGNALS {
            if let Some(value) = signals.get_signal(signal) {
                if value > 0.0 {
                    return ShowResult::with_position(EphemeralHomeModuleRank::NotShown);
                }
            }
        }

        ShowResult::with_label(EphemeralHomeModuleRank::Top, NTP_THEME_EPHEMERAL_MODULE)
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

    /// `OnInteract(profile_prefs, local_state)`: records the interaction.
    fn on_interact(
        &mut self,
        profile_prefs: Option<&PrefService>,
        _local_state: Option<&PrefService>,
    ) {
        let Some(profile_prefs) = profile_prefs else {
            return;
        };
        profile_prefs.set_boolean(INTERACTED_PREF, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{create_all_card_signals_without, make_profile_prefs};
    use components_segmentation_platform_s2::embedder::home_modules::card_selection_signals::AllCardSignals;
    use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER;

    /// The feature list of `SetUp()`: the ranker and the NTP theme tip
    /// are enabled.
    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features.set_enabled(&MAGIC_STACK_NTP_THEME_TIP_IOS, true);
        features
    }

    fn register(registry: &PrefRegistry) {
        NtpThemeEphemeralModule::register_profile_prefs(registry);
    }

    /// `CreateAllCardSignals(card, values)`: `values` are in the sorted order of
    /// the card inputs, `is_new_user`, `lacks_ntp_background` and then `ntp_background_not_selected_recently`.
    fn signals_with(card: &mut NtpThemeEphemeralModule, values: &[f32]) -> AllCardSignals {
        create_all_card_signals_without(card, values, &[])
    }

    fn rank_of(
        card: &NtpThemeEphemeralModule,
        signals: &AllCardSignals,
    ) -> EphemeralHomeModuleRank {
        card.compute_card_result(&CardSelectionSignals::new(
            signals,
            NTP_THEME_EPHEMERAL_MODULE,
        ))
        .position
    }

    #[test]
    fn valid_module_labels_are_identified_correctly() {
        assert!(NtpThemeEphemeralModule::is_module_label(
            NTP_THEME_EPHEMERAL_MODULE
        ));
    }

    #[test]
    fn invalid_module_labels_are_identified_correctly() {
        assert!(!NtpThemeEphemeralModule::is_module_label(
            "some_other_label"
        ));
    }

    #[test]
    fn output_labels_returns_expected_labels() {
        let prefs = make_profile_prefs(register);
        let mut module = NtpThemeEphemeralModule::new(prefs, enabled_features());
        let labels = module.output_labels();
        assert_eq!(labels.len(), 1);
        assert_eq!(
            labels.first().map(String::as_str),
            Some(NTP_THEME_EPHEMERAL_MODULE)
        );
    }

    #[test]
    fn get_inputs_returns_expected_inputs() {
        let prefs = make_profile_prefs(register);
        let mut module = NtpThemeEphemeralModule::new(prefs, enabled_features());
        let inputs = module.get_inputs();
        assert_eq!(inputs.len(), 3);
        assert!(inputs.contains_key(IS_NEW_USER));
        assert!(inputs.contains_key(LACKS_NTP_BACKGROUND));
        assert!(inputs.contains_key(NTP_BACKGROUND_NOT_SELECTED_RECENTLY));
    }

    #[test]
    fn compute_card_result_does_not_show_module_when_no_signals_are_present() {
        let prefs = make_profile_prefs(register);
        let mut module = NtpThemeEphemeralModule::new(prefs, enabled_features());
        let signals = signals_with(&mut module, &[0.0, 0.0, 0.0]);
        assert_eq!(
            EphemeralHomeModuleRank::NotShown,
            rank_of(&module, &signals)
        );
    }

    #[test]
    fn compute_card_result_does_not_show_module_when_some_signals_are_missing() {
        let prefs = make_profile_prefs(register);
        let mut module = NtpThemeEphemeralModule::new(prefs, enabled_features());
        let signals = signals_with(&mut module, &[0.0, 1.0, 0.0]);
        assert_eq!(
            EphemeralHomeModuleRank::NotShown,
            rank_of(&module, &signals)
        );
    }

    #[test]
    fn compute_card_result_shows_module_when_corresponding_signals_are_present() {
        let prefs = make_profile_prefs(register);
        let mut module = NtpThemeEphemeralModule::new(prefs, enabled_features());
        let signals = signals_with(&mut module, &[0.0, 1.0, 1.0]);
        let card_signals = CardSelectionSignals::new(&signals, NTP_THEME_EPHEMERAL_MODULE);
        let result = module.compute_card_result(&card_signals);
        assert_eq!(EphemeralHomeModuleRank::Top, result.position);
        assert_eq!(
            result.result_label.as_deref(),
            Some(NTP_THEME_EPHEMERAL_MODULE)
        );
    }

    #[test]
    fn compute_card_result_does_not_reject_nan_required_signal() {
        // C++ rejects a required signal with `value <= 0`, which is false for NaN.
        let prefs = make_profile_prefs(register);
        let mut module = NtpThemeEphemeralModule::new(prefs, enabled_features());
        let signals = signals_with(&mut module, &[0.0, f32::NAN, 1.0]);
        assert_eq!(EphemeralHomeModuleRank::Top, rank_of(&module, &signals));
    }

    #[test]
    fn compute_card_result_does_not_show_module_when_disqualifying_signal_is_present() {
        let prefs = make_profile_prefs(register);
        let mut module = NtpThemeEphemeralModule::new(prefs, enabled_features());
        // The disqualifying signal `is_new_user` is 1.
        let signals = signals_with(&mut module, &[1.0, 1.0, 1.0]);
        assert_eq!(
            EphemeralHomeModuleRank::NotShown,
            rank_of(&module, &signals)
        );
    }

    #[test]
    fn is_enabled_returns_false_when_impression_limit_reached() {
        let prefs = make_profile_prefs(register);
        let features = enabled_features();
        let mut card = NtpThemeEphemeralModule::new(prefs.clone(), features.clone());
        assert!(NtpThemeEphemeralModule::is_enabled(&prefs, &features));
        // 1 impression.
        card.on_show(Some(&prefs), None);
        assert!(NtpThemeEphemeralModule::is_enabled(&prefs, &features));
        // 2 impressions.
        card.on_show(Some(&prefs), None);
        assert!(NtpThemeEphemeralModule::is_enabled(&prefs, &features));
        // 3 impressions (limit reached).
        card.on_show(Some(&prefs), None);
        assert!(!NtpThemeEphemeralModule::is_enabled(&prefs, &features));
    }

    #[test]
    fn compute_card_result_does_not_show_module_after_interaction() {
        let prefs = make_profile_prefs(register);
        let mut card = NtpThemeEphemeralModule::new(prefs.clone(), enabled_features());
        let signals = signals_with(&mut card, &[0.0, 1.0, 1.0]);
        let card_signals = CardSelectionSignals::new(&signals, NTP_THEME_EPHEMERAL_MODULE);
        // Initially, the card is shown.
        let result = card.compute_card_result(&card_signals);
        assert_eq!(EphemeralHomeModuleRank::Top, result.position);
        // Simulate a user interaction.
        card.on_interact(Some(&prefs), None);
        // The card is no longer shown.
        let result = card.compute_card_result(&card_signals);
        assert_eq!(EphemeralHomeModuleRank::NotShown, result.position);
    }
}
