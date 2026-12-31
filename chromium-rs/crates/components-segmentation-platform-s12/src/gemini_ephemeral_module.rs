// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/gemini_ephemeral_module.{h,cc}`.
//!
//! The C++ class reads the global feature list for the forced result and the
//! Gemini feature flag. This port takes that list as a `FeatureList`.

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
    AI_MODE_NOT_USED_RECENTLY, GEMINI_ACCOUNT_AND_POLICY_ELIGIBLE, GEMINI_EPHEMERAL_MODULE,
    GEMINI_LOCATION_ELIGIBLE, GEMINI_NOT_USED_RECENTLY, IS_NEW_USER,
};
use components_segmentation_platform_s2::embedder::home_modules::ephemeral_module_utils::get_forced_ephemeral_module_show_result;
use components_segmentation_platform_s2::internal::metadata::feature_query::{
    create_feature_query_from_custom_input_name, FeatureQuery,
};
use components_segmentation_platform_s2::public::features::MAGIC_STACK_GEMINI_TIP_IOS;

/// `kGeminiEphemeralModuleImpressionCounterPref`.
const IMPRESSION_COUNTER_PREF: &str = "ephemeral_pref_counter.gemini_ephemeral_module_counter";

/// `kGeminiEphemeralModuleInteractedPref`.
const INTERACTED_PREF: &str = "ephemeral_pref_interacted.gemini_ephemeral_module_interacted";

/// `kRequiredSignals`: all of them must be present and `> 0` for the card to be
/// shown.
const REQUIRED_SIGNALS: [&str; 4] = [
    GEMINI_LOCATION_ELIGIBLE,
    GEMINI_ACCOUNT_AND_POLICY_ELIGIBLE,
    GEMINI_NOT_USED_RECENTLY,
    AI_MODE_NOT_USED_RECENTLY,
];

/// `kDisqualifyingSignals`: if one of them is missing or `> 0`, the card is not
/// shown.
const DISQUALIFYING_SIGNALS: [&str; 1] = [IS_NEW_USER];

/// `GeminiEphemeralModule`: the ephemeral home module that shows the Gemini tip.
pub struct GeminiEphemeralModule {
    /// The profile prefs that the impression count and the interaction state
    /// are read from.
    profile_prefs: Rc<PrefService>,
    /// The feature list that the forced result and the feature flag are read
    /// from.
    features: FeatureList,
}

impl GeminiEphemeralModule {
    /// `GeminiEphemeralModule(profile_prefs)`.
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

    /// `IsModuleLabel(label)`: whether `label` is this module's label.
    pub fn is_module_label(label: &str) -> bool {
        label == GEMINI_EPHEMERAL_MODULE
    }

    /// `IsEnabled(profile_prefs)`. `features` is the feature list that the
    /// forced result and the feature flag are read from.
    pub fn is_enabled(profile_prefs: &PrefService, features: &FeatureList) -> bool {
        // If forced to show or hide, and the label matches this module, the
        // forced result decides.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(features) {
            if let Some(label) = forced_result.result_label.as_deref() {
                if Self::is_module_label(label) {
                    return forced_result.position != EphemeralHomeModuleRank::NotShown;
                }
            }
        }

        let has_been_interacted_with = profile_prefs.get_boolean(INTERACTED_PREF);
        let impression_count = profile_prefs.get_integer(IMPRESSION_COUNTER_PREF);

        // The interaction state and the impression cap are checked before the
        // feature flag, so that ineligible profiles do not take part in the
        // Finch trial.
        !has_been_interacted_with
            && impression_count < TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT
            && features.is_enabled(&MAGIC_STACK_GEMINI_TIP_IOS)
    }
}

impl CardSelectionInfo for GeminiEphemeralModule {
    fn card_name(&self) -> &str {
        GEMINI_EPHEMERAL_MODULE
    }

    /// `GetInputs()`: the signals of this card.
    fn get_inputs(&mut self) -> BTreeMap<SignalKey, FeatureQuery> {
        let mut map = BTreeMap::new();
        for key in [
            IS_NEW_USER,
            GEMINI_LOCATION_ELIGIBLE,
            GEMINI_ACCOUNT_AND_POLICY_ELIGIBLE,
            GEMINI_NOT_USED_RECENTLY,
            AI_MODE_NOT_USED_RECENTLY,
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
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(&self.features) {
            if let Some(label) = forced_result.result_label.as_deref() {
                if Self::is_module_label(label) {
                    return forced_result;
                }
            }
        }

        let has_been_interacted_with = self.profile_prefs.get_boolean(INTERACTED_PREF);
        let impression_count = self.profile_prefs.get_integer(IMPRESSION_COUNTER_PREF);
        if has_been_interacted_with
            || impression_count >= TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT
        {
            return ShowResult::with_position(EphemeralHomeModuleRank::NotShown);
        }

        for signal in REQUIRED_SIGNALS {
            match signals.get_signal(signal) {
                // The C++ check is `!has_value() || value <= 0`, which does not
                // reject NaN.
                Some(value) if value.is_nan() || value > 0.0 => {}
                _ => return ShowResult::with_position(EphemeralHomeModuleRank::NotShown),
            }
        }

        // A disqualifying signal that is missing also hides the card, so that
        // new users do not see the tip if the signal computation fails.
        for signal in DISQUALIFYING_SIGNALS {
            match signals.get_signal(signal) {
                // The C++ check is `!has_value() || value > 0`, so NaN passes.
                Some(value) if value.is_nan() || value <= 0.0 => {}
                _ => return ShowResult::with_position(EphemeralHomeModuleRank::NotShown),
            }
        }

        ShowResult::with_label(EphemeralHomeModuleRank::Top, GEMINI_EPHEMERAL_MODULE)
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
    use components_segmentation_platform_s2::public::features::EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM;
    use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER;

    /// The feature list of `SetUp()`: the ranker and the Gemini tip are enabled.
    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features.set_enabled(&MAGIC_STACK_GEMINI_TIP_IOS, true);
        features
    }

    fn make_module(prefs: &Rc<PrefService>) -> GeminiEphemeralModule {
        GeminiEphemeralModule::new(prefs.clone(), enabled_features())
    }

    fn register(registry: &PrefRegistry) {
        GeminiEphemeralModule::register_profile_prefs(registry);
    }

    /// `EligibleSignalMap()`: the signal values of an eligible user, by key.
    fn eligible_signal_map() -> BTreeMap<&'static str, f32> {
        BTreeMap::from([
            (GEMINI_LOCATION_ELIGIBLE, 1.0),
            (GEMINI_ACCOUNT_AND_POLICY_ELIGIBLE, 1.0),
            (GEMINI_NOT_USED_RECENTLY, 1.0),
            (AI_MODE_NOT_USED_RECENTLY, 1.0),
            (IS_NEW_USER, 0.0),
        ])
    }

    /// `OrderedSignalValues`: the values in the order of the card's inputs.
    fn ordered_values(card: &mut GeminiEphemeralModule, values: &BTreeMap<&str, f32>) -> Vec<f32> {
        card.get_inputs()
            .keys()
            .map(|key| values.get(key.as_str()).copied().unwrap_or(0.0))
            .collect()
    }

    /// `CreateAllCardSignals(card, OrderedSignalValues(card, values))`.
    fn signals_for(
        card: &mut GeminiEphemeralModule,
        values: &BTreeMap<&str, f32>,
    ) -> AllCardSignals {
        let ordered = ordered_values(card, values);
        create_all_card_signals_without(card, &ordered, &[])
    }

    fn rank_of(card: &GeminiEphemeralModule, signals: &AllCardSignals) -> EphemeralHomeModuleRank {
        card.compute_card_result(&CardSelectionSignals::new(signals, GEMINI_EPHEMERAL_MODULE))
            .position
    }

    #[test]
    fn valid_module_labels_are_identified_correctly() {
        assert!(GeminiEphemeralModule::is_module_label(
            GEMINI_EPHEMERAL_MODULE
        ));
    }

    #[test]
    fn invalid_module_labels_are_identified_correctly() {
        assert!(!GeminiEphemeralModule::is_module_label("some_other_label"));
    }

    #[test]
    fn output_labels_returns_expected_labels() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        let labels = module.output_labels();
        assert_eq!(labels.len(), 1);
        assert_eq!(
            labels.first().map(String::as_str),
            Some(GEMINI_EPHEMERAL_MODULE)
        );
    }

    #[test]
    fn get_inputs_returns_expected_inputs() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        let inputs = module.get_inputs();
        assert_eq!(inputs.len(), 5);
        assert!(inputs.contains_key(IS_NEW_USER));
        assert!(inputs.contains_key(GEMINI_LOCATION_ELIGIBLE));
        assert!(inputs.contains_key(GEMINI_ACCOUNT_AND_POLICY_ELIGIBLE));
        assert!(inputs.contains_key(GEMINI_NOT_USED_RECENTLY));
        assert!(inputs.contains_key(AI_MODE_NOT_USED_RECENTLY));
    }

    #[test]
    fn is_enabled_returns_false_when_feature_disabled() {
        let prefs = make_profile_prefs(register);
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features.set_enabled(&MAGIC_STACK_GEMINI_TIP_IOS, false);
        assert!(!GeminiEphemeralModule::is_enabled(&prefs, &features));
    }

    #[test]
    fn compute_card_result_shows_module_when_all_required_signals_are_present() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        let signals = signals_for(&mut module, &eligible_signal_map());
        let card_signals = CardSelectionSignals::new(&signals, GEMINI_EPHEMERAL_MODULE);
        let result = module.compute_card_result(&card_signals);
        assert_eq!(EphemeralHomeModuleRank::Top, result.position);
        assert_eq!(
            result.result_label.as_deref(),
            Some(GEMINI_EPHEMERAL_MODULE)
        );
    }

    #[test]
    fn compute_card_result_does_not_show_module_when_required_signal_is_zero() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        for key in REQUIRED_SIGNALS {
            let mut map = eligible_signal_map();
            map.insert(key, 0.0);
            let signals = signals_for(&mut module, &map);
            assert_eq!(
                EphemeralHomeModuleRank::NotShown,
                rank_of(&module, &signals),
                "zero_signal={key}"
            );
        }
    }

    #[test]
    fn compute_card_result_does_not_show_module_when_required_signal_is_missing() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        for key in REQUIRED_SIGNALS {
            let ordered = ordered_values(&mut module, &eligible_signal_map());
            let signals = create_all_card_signals_without(&mut module, &ordered, &[key]);
            assert_eq!(
                EphemeralHomeModuleRank::NotShown,
                rank_of(&module, &signals),
                "missing_signal={key}"
            );
        }
    }

    #[test]
    fn compute_card_result_does_not_reject_nan_signals() {
        // C++ rejects a required signal with `value <= 0`, and a disqualifying
        // signal with `value > 0`. Both comparisons are false for NaN.
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        let mut map = eligible_signal_map();
        map.insert(GEMINI_NOT_USED_RECENTLY, f32::NAN);
        map.insert(IS_NEW_USER, f32::NAN);
        let signals = signals_for(&mut module, &map);
        assert_eq!(EphemeralHomeModuleRank::Top, rank_of(&module, &signals));
    }

    #[test]
    fn compute_card_result_does_not_show_module_when_user_is_new() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        let mut map = eligible_signal_map();
        map.insert(IS_NEW_USER, 1.0);
        let signals = signals_for(&mut module, &map);
        assert_eq!(
            EphemeralHomeModuleRank::NotShown,
            rank_of(&module, &signals)
        );
    }

    #[test]
    fn compute_card_result_does_not_show_module_when_disqualifying_signal_is_missing() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        let ordered = ordered_values(&mut module, &eligible_signal_map());
        let signals = create_all_card_signals_without(&mut module, &ordered, &[IS_NEW_USER]);
        assert_eq!(
            EphemeralHomeModuleRank::NotShown,
            rank_of(&module, &signals)
        );
    }

    #[test]
    fn is_enabled_returns_false_after_interaction() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        assert!(GeminiEphemeralModule::is_enabled(
            &prefs,
            &enabled_features()
        ));
        module.on_interact(Some(&prefs), None);
        assert!(!GeminiEphemeralModule::is_enabled(
            &prefs,
            &enabled_features()
        ));
    }

    #[test]
    fn compute_card_result_does_not_show_module_when_impression_limit_reached() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        let signals = signals_for(&mut module, &eligible_signal_map());
        for i in 0..TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT {
            assert_eq!(
                EphemeralHomeModuleRank::Top,
                rank_of(&module, &signals),
                "impression_count={i}"
            );
            module.on_show(Some(&prefs), None);
        }
        assert_eq!(
            EphemeralHomeModuleRank::NotShown,
            rank_of(&module, &signals)
        );
    }

    #[test]
    fn is_enabled_returns_false_when_impression_limit_reached() {
        let prefs = make_profile_prefs(register);
        let features = enabled_features();
        let mut module = make_module(&prefs);
        for i in 0..TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT {
            assert!(
                GeminiEphemeralModule::is_enabled(&prefs, &features),
                "impression_count={i}"
            );
            module.on_show(Some(&prefs), None);
        }
        assert!(!GeminiEphemeralModule::is_enabled(&prefs, &features));
    }

    #[test]
    fn compute_card_result_does_not_show_module_after_interaction() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        let signals = signals_for(&mut module, &eligible_signal_map());
        assert_eq!(EphemeralHomeModuleRank::Top, rank_of(&module, &signals));
        module.on_interact(Some(&prefs), None);
        assert_eq!(
            EphemeralHomeModuleRank::NotShown,
            rank_of(&module, &signals)
        );
    }

    #[test]
    fn clear_profile_prefs_resets_state() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        for _ in 0..TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT {
            module.on_show(Some(&prefs), None);
        }
        module.on_interact(Some(&prefs), None);
        let signals = signals_for(&mut module, &eligible_signal_map());
        let features = enabled_features();
        assert!(!GeminiEphemeralModule::is_enabled(&prefs, &features));
        assert_eq!(
            EphemeralHomeModuleRank::NotShown,
            rank_of(&module, &signals)
        );

        GeminiEphemeralModule::clear_profile_prefs(&prefs);

        assert!(GeminiEphemeralModule::is_enabled(&prefs, &features));
        let card_signals = CardSelectionSignals::new(&signals, GEMINI_EPHEMERAL_MODULE);
        let result = module.compute_card_result(&card_signals);
        assert_eq!(EphemeralHomeModuleRank::Top, result.position);
        assert_eq!(
            result.result_label.as_deref(),
            Some(GEMINI_EPHEMERAL_MODULE)
        );
    }

    #[test]
    fn force_show_overrides_feature_flag_cap_and_missing_signals() {
        let prefs = make_profile_prefs(register);
        let mut module = make_module(&prefs);
        for _ in 0..TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT {
            module.on_show(Some(&prefs), None);
        }
        module.on_interact(Some(&prefs), None);

        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features.set_enabled(&MAGIC_STACK_GEMINI_TIP_IOS, false);
        features.set_param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM,
            GEMINI_EPHEMERAL_MODULE,
        );
        module = GeminiEphemeralModule::new(prefs.clone(), features.clone());
        assert!(GeminiEphemeralModule::is_enabled(&prefs, &features));

        let empty = create_all_card_signals_without(&mut module, &[], &GEMINI_KEYS_ALL);
        let card_signals = CardSelectionSignals::new(&empty, GEMINI_EPHEMERAL_MODULE);
        let result = module.compute_card_result(&card_signals);
        assert_eq!(EphemeralHomeModuleRank::Top, result.position);
        assert_eq!(
            result.result_label.as_deref(),
            Some(GEMINI_EPHEMERAL_MODULE)
        );
    }

    /// Every input key of this card, used to drop all of them from a signal map.
    const GEMINI_KEYS_ALL: [&str; 5] = [
        IS_NEW_USER,
        GEMINI_LOCATION_ELIGIBLE,
        GEMINI_ACCOUNT_AND_POLICY_ELIGIBLE,
        GEMINI_NOT_USED_RECENTLY,
        AI_MODE_NOT_USED_RECENTLY,
    ];
}
