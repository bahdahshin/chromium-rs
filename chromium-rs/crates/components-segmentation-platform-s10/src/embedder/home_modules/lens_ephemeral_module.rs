// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/segmentation_platform/embedder/home_modules/lens_ephemeral_module.cc`.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use components_prefs_s1::pref_registry::{PrefRegistry, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s1::embedder::home_modules::tips_manager::constants::{
    TipIdentifier, TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT,
};
use components_segmentation_platform_s2::embedder::home_modules::card_selection_info::{
    CardSelectionInfo, ShowResult,
};
use components_segmentation_platform_s2::embedder::home_modules::card_selection_signals::{
    CardSelectionSignals, EphemeralHomeModuleRank, SignalKey,
};
use components_segmentation_platform_s2::embedder::home_modules::constants::output_label_for_tip_identifier;
use components_segmentation_platform_s2::embedder::home_modules::constants::{
    IS_NEW_USER, LENS_ALLOWED_BY_ENTERPRISE_POLICY, LENS_EPHEMERAL_MODULE,
    LENS_EPHEMERAL_MODULE_VARIATION_LABELS, LENS_NOT_USED_RECENTLY,
};
use components_segmentation_platform_s2::embedder::home_modules::ephemeral_module_utils::get_forced_ephemeral_module_show_result;
use components_segmentation_platform_s2::internal::metadata::feature_query::{
    create_feature_query_from_custom_input_name, FeatureQuery,
};
use components_segmentation_platform_s8::embedder::home_modules::tips_manager::signal_constants::{
    OPENED_SHOPPING_WEBSITE, OPENED_WEBSITE_IN_ANOTHER_LANGUAGE, USED_GOOGLE_TRANSLATION,
};

// Impression counter for the Lens ephemeral module.
const LENS_EPHEMERAL_MODULE_IMPRESSION_COUNTER_PREF: &str =
    "ephemeral_pref_counter.lens_ephemeral_module_counter";

// Interaction counters for the Lens ephemeral module variations.
const LENS_EPHEMERAL_MODULE_INTERACTED_PREF: &str =
    "ephemeral_pref_interacted.lens_ephemeral_module_interacted";
const LENS_EPHEMERAL_MODULE_SEARCH_VARIATION_INTERACTED_PREF: &str =
    "ephemeral_pref_interacted.lens_ephemeral_module_search_variation_interacted";
const LENS_EPHEMERAL_MODULE_SHOP_VARIATION_INTERACTED_PREF: &str =
    "ephemeral_pref_interacted.lens_ephemeral_module_shop_variation_interacted";
const LENS_EPHEMERAL_MODULE_TRANSLATE_VARIATION_INTERACTED_PREF: &str =
    "ephemeral_pref_interacted.lens_ephemeral_module_translate_variation_interacted";

// Defines the signals that, for a given `TipIdentifier`, must all evaluate to
// true for the corresponding `LensEphemeralModule` to be shown.
const REQUIRED_SIGNALS: [(TipIdentifier, &str); 6] = [
    (TipIdentifier::LensSearch, LENS_ALLOWED_BY_ENTERPRISE_POLICY),
    (TipIdentifier::LensSearch, LENS_NOT_USED_RECENTLY),
    (TipIdentifier::LensShop, LENS_ALLOWED_BY_ENTERPRISE_POLICY),
    (TipIdentifier::LensShop, LENS_NOT_USED_RECENTLY),
    (
        TipIdentifier::LensTranslate,
        LENS_ALLOWED_BY_ENTERPRISE_POLICY,
    ),
    (TipIdentifier::LensTranslate, LENS_NOT_USED_RECENTLY),
];

// Defines the signals where, for a given `TipIdentifier`, if any evaluate to
// true, AND all required signals for that `TipIdentifier` are also true, then
// the corresponding `LensEphemeralModule` will be shown. Optional signals do
// not take precedence over required signals.
const SUPPLEMENTAL_SIGNALS: [(TipIdentifier, &str); 3] = [
    (TipIdentifier::LensShop, OPENED_SHOPPING_WEBSITE),
    (
        TipIdentifier::LensTranslate,
        OPENED_WEBSITE_IN_ANOTHER_LANGUAGE,
    ),
    (TipIdentifier::LensTranslate, USED_GOOGLE_TRANSLATION),
];

// Defines the signals where, for a given `TipIdentifier`, if any are present
// and evaluate to true, will prevent the corresponding `LensEphemeralModule`
// from being shown.
const DISQUALIFYING_SIGNALS: [(TipIdentifier, &str); 3] = [
    (TipIdentifier::LensSearch, IS_NEW_USER),
    (TipIdentifier::LensShop, IS_NEW_USER),
    (TipIdentifier::LensTranslate, IS_NEW_USER),
];

// Define the priority order for Lens tip variations.
const LENS_TIP_PRIORITY_ORDER: [TipIdentifier; 3] = [
    TipIdentifier::LensShop,
    TipIdentifier::LensTranslate,
    TipIdentifier::LensSearch,
];

// Checks if the given `identifier` has any supplemental signals, and if so,
// whether any of them are satisfied.
fn satisfies_supplemental_signals(
    identifier: TipIdentifier,
    signals: &CardSelectionSignals<'_>,
) -> bool {
    let mut has_supplemental_signal = false;
    let mut supplemental_signal_met = false;

    for (tip, signal) in SUPPLEMENTAL_SIGNALS {
        if tip == identifier {
            has_supplemental_signal = true;

            if signals
                .get_signal(signal)
                .is_some_and(|result| result > 0.0)
            {
                supplemental_signal_met = true;
                // Early exit if a supplemental signal is met.
                break;
            }
        }
    }

    // If there are supplemental signals, return true only if one is met.
    // Otherwise, if there are no supplemental signals, return true.
    !has_supplemental_signal || supplemental_signal_met
}

/// `LensEphemeralModule`: an ephemeral Magic Stack module for the Lens tip.
///
/// It can return three variations of the Lens tip, in priority order: shop,
/// translate and search.
pub struct LensEphemeralModule {
    profile_prefs: Rc<PrefService>,
    // The feature list that the module reads its forced results from. The C++
    // reads the global feature list.
    features: FeatureList,
}

impl LensEphemeralModule {
    /// Makes the module for `profile_prefs`. `features` is the feature list
    /// that the forced results of the ephemeral card ranker are read from.
    pub fn new(profile_prefs: Rc<PrefService>, features: FeatureList) -> Self {
        Self {
            profile_prefs,
            features,
        }
    }

    /// `RegisterProfilePrefs`: registers the preferences of the module.
    pub fn register_profile_prefs(registry: &PrefRegistry) {
        register_integer_pref(registry, LENS_EPHEMERAL_MODULE_IMPRESSION_COUNTER_PREF, 0);
        register_boolean_pref(registry, LENS_EPHEMERAL_MODULE_INTERACTED_PREF, false);
        register_boolean_pref(
            registry,
            LENS_EPHEMERAL_MODULE_SEARCH_VARIATION_INTERACTED_PREF,
            false,
        );
        register_boolean_pref(
            registry,
            LENS_EPHEMERAL_MODULE_SHOP_VARIATION_INTERACTED_PREF,
            false,
        );
        register_boolean_pref(
            registry,
            LENS_EPHEMERAL_MODULE_TRANSLATE_VARIATION_INTERACTED_PREF,
            false,
        );
    }

    /// `ClearProfilePrefs`: clears the profile prefs of the module.
    pub fn clear_profile_prefs(profile_prefs: &PrefService) {
        profile_prefs.clear_pref(LENS_EPHEMERAL_MODULE_IMPRESSION_COUNTER_PREF);
        profile_prefs.clear_pref(LENS_EPHEMERAL_MODULE_INTERACTED_PREF);
        profile_prefs.clear_pref(LENS_EPHEMERAL_MODULE_SEARCH_VARIATION_INTERACTED_PREF);
        profile_prefs.clear_pref(LENS_EPHEMERAL_MODULE_SHOP_VARIATION_INTERACTED_PREF);
        profile_prefs.clear_pref(LENS_EPHEMERAL_MODULE_TRANSLATE_VARIATION_INTERACTED_PREF);
    }

    /// `IsModuleLabel`: `true` if `label` is a label of a `LensEphemeralModule`
    /// variation, or the label of the module.
    pub fn is_module_label(label: &str) -> bool {
        LENS_EPHEMERAL_MODULE_VARIATION_LABELS.contains(&label) || label == LENS_EPHEMERAL_MODULE
    }

    /// `IsEnabled`: `true` if the module may be shown. `features` is the
    /// feature list that the forced results are read from.
    pub fn is_enabled(profile_prefs: &PrefService, features: &FeatureList) -> bool {
        // If forced to show/hide and the module label matches the current
        // module, return true/false accordingly.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(features) {
            if let Some(label) = forced_result.result_label.as_deref() {
                if Self::is_module_label(label) {
                    return forced_result.position == EphemeralHomeModuleRank::Top;
                }
            }
        }

        let impression_count =
            profile_prefs.get_integer(LENS_EPHEMERAL_MODULE_IMPRESSION_COUNTER_PREF);

        impression_count < TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT
    }
}

impl CardSelectionInfo for LensEphemeralModule {
    fn card_name(&self) -> &str {
        LENS_EPHEMERAL_MODULE
    }

    fn output_labels(&mut self) -> Vec<String> {
        LENS_EPHEMERAL_MODULE_VARIATION_LABELS
            .iter()
            .map(|label| (*label).to_owned())
            .collect()
    }

    // Defines the input signals required by this module.
    fn get_inputs(&mut self) -> BTreeMap<SignalKey, FeatureQuery> {
        [
            IS_NEW_USER,
            LENS_NOT_USED_RECENTLY,
            OPENED_SHOPPING_WEBSITE,
            OPENED_WEBSITE_IN_ANOTHER_LANGUAGE,
            USED_GOOGLE_TRANSLATION,
            LENS_ALLOWED_BY_ENTERPRISE_POLICY,
        ]
        .into_iter()
        .map(|name| {
            (
                name.to_owned(),
                create_feature_query_from_custom_input_name(name),
            )
        })
        .collect()
    }

    fn compute_card_result(&self, signals: &CardSelectionSignals<'_>) -> ShowResult {
        // Check for a forced `ShowResult`.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(&self.features) {
            if let Some(label) = forced_result.result_label.as_deref() {
                if Self::is_module_label(label) {
                    return forced_result;
                }
            }
        }

        let has_been_interacted_with = self
            .profile_prefs
            .get_boolean(LENS_EPHEMERAL_MODULE_INTERACTED_PREF);

        if has_been_interacted_with {
            return ShowResult::with_position(EphemeralHomeModuleRank::NotShown);
        }

        // Find all Lens tips that satisfy their required signals.
        let mut satisfied_tips = Vec::new();

        for tip in LENS_TIP_PRIORITY_ORDER {
            // Check if all required signals for the current `tip` are satisfied.
            // A required signal is met when it is present and not `<= 0`, so a
            // NaN value counts as met, as in the C++ `!(value <= 0)`.
            let required_signals_met = REQUIRED_SIGNALS
                .iter()
                .filter(|(required_tip, _)| *required_tip == tip)
                .all(|(_, signal)| {
                    signals
                        .get_signal(signal)
                        .is_some_and(|result| result > 0.0 || result.is_nan())
                });

            // Check if any disqualifying signals for the current `tip` are
            // present.
            let disqualifying_signal_present = DISQUALIFYING_SIGNALS
                .iter()
                .filter(|(disqualifying_tip, _)| *disqualifying_tip == tip)
                .any(|(_, signal)| {
                    signals
                        .get_signal(signal)
                        .is_some_and(|result| result > 0.0)
                });

            if required_signals_met && !disqualifying_signal_present {
                satisfied_tips.push(tip);
            }
        }

        // If no tip satisfies the required signals, early exit.
        if satisfied_tips.is_empty() {
            return ShowResult::with_position(EphemeralHomeModuleRank::NotShown);
        }

        // Find the first tip that also satisfies its supplemental signals.
        for tip in satisfied_tips {
            if satisfies_supplemental_signals(tip, signals) {
                if let Some(output_label) = output_label_for_tip_identifier(tip) {
                    return ShowResult::with_label(EphemeralHomeModuleRank::Top, output_label);
                }
            }
        }

        ShowResult::with_position(EphemeralHomeModuleRank::NotShown)
    }

    fn on_show(&mut self, profile_prefs: Option<&PrefService>, _local_state: Option<&PrefService>) {
        let Some(profile_prefs) = profile_prefs else {
            return;
        };
        let freshness_impression_count =
            profile_prefs.get_integer(LENS_EPHEMERAL_MODULE_IMPRESSION_COUNTER_PREF);

        profile_prefs.set_integer(
            LENS_EPHEMERAL_MODULE_IMPRESSION_COUNTER_PREF,
            freshness_impression_count.saturating_add(1),
        );
    }

    fn on_interact(
        &mut self,
        profile_prefs: Option<&PrefService>,
        _local_state: Option<&PrefService>,
    ) {
        let Some(profile_prefs) = profile_prefs else {
            return;
        };
        // Mark all Lens module variations as interacted, as the user can only
        // ever interact with the Lens ephemeral module once.
        profile_prefs.set_boolean(LENS_EPHEMERAL_MODULE_INTERACTED_PREF, true);
        profile_prefs.set_boolean(LENS_EPHEMERAL_MODULE_SEARCH_VARIATION_INTERACTED_PREF, true);
        profile_prefs.set_boolean(LENS_EPHEMERAL_MODULE_SHOP_VARIATION_INTERACTED_PREF, true);
        profile_prefs.set_boolean(
            LENS_EPHEMERAL_MODULE_TRANSLATE_VARIATION_INTERACTED_PREF,
            true,
        );
    }
}

fn register_boolean_pref(registry: &PrefRegistry, path: &str, value: bool) {
    registry.register_preference(
        path,
        chromium_base::value::Value::Bool(value),
        NO_REGISTRATION_FLAGS,
        components_prefs_s1::pref_registry::RegisteredPrefType::Other,
    );
}

fn register_integer_pref(registry: &PrefRegistry, path: &str, value: i32) {
    registry.register_preference(
        path,
        chromium_base::value::Value::Int(value),
        NO_REGISTRATION_FLAGS,
        components_prefs_s1::pref_registry::RegisteredPrefType::Other,
    );
}

#[cfg(test)]
mod tests {
    use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER;

    use super::*;
    use crate::test_support::{create_all_card_signals, make_profile_prefs};

    // The feature flag for ephemeral modules is enabled, as in the C++ fixture.
    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features
    }

    fn make_module(prefs: &Rc<PrefService>) -> LensEphemeralModule {
        LensEphemeralModule::new(prefs.clone(), enabled_features())
    }

    // The values are passed in the order of the C++ tests. The input at
    // position `i` of the sorted inputs takes `values[i]`, as in the C++.
    fn selection_result(module: &mut LensEphemeralModule, values: [f32; 6]) -> ShowResult {
        let signals = create_all_card_signals(module, &values);
        let selection_signals = CardSelectionSignals::new(&signals, LENS_EPHEMERAL_MODULE);
        module.compute_card_result(&selection_signals)
    }

    #[test]
    fn valid_module_labels_are_identified_correctly() {
        assert!(LensEphemeralModule::is_module_label(
            "lens_ephemeral_module_search_variation"
        ));
        assert!(LensEphemeralModule::is_module_label(
            "lens_ephemeral_module_shop_variation"
        ));
        assert!(LensEphemeralModule::is_module_label(
            "lens_ephemeral_module_translate_variation"
        ));
    }

    #[test]
    fn invalid_module_labels_are_identified_correctly() {
        assert!(!LensEphemeralModule::is_module_label("some_other_label"));
    }

    #[test]
    fn output_labels_returns_expected_labels() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let labels = module.output_labels();
        assert_eq!(labels.len(), LENS_EPHEMERAL_MODULE_VARIATION_LABELS.len());
        for label in &labels {
            assert!(LENS_EPHEMERAL_MODULE_VARIATION_LABELS.contains(&label.as_str()));
        }
    }

    #[test]
    fn get_inputs_returns_expected_inputs() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let inputs = module.get_inputs();
        assert_eq!(inputs.len(), 6);
        for key in [
            LENS_NOT_USED_RECENTLY,
            OPENED_SHOPPING_WEBSITE,
            OPENED_WEBSITE_IN_ANOTHER_LANGUAGE,
            USED_GOOGLE_TRANSLATION,
            LENS_ALLOWED_BY_ENTERPRISE_POLICY,
            IS_NEW_USER,
        ] {
            assert!(inputs.contains_key(key), "missing input {key}");
        }
    }

    #[test]
    fn compute_card_result_does_not_show_module_when_no_signals_are_present() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let result = selection_result(&mut module, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(result.position, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn compute_card_result_shows_lens_shop_module_when_corresponding_signals_are_present() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let result = selection_result(&mut module, [1.0, 0.0, 0.0, 0.0, 1.0, 1.0]);
        assert_eq!(result.position, EphemeralHomeModuleRank::Top);
        assert_eq!(
            result.result_label.as_deref(),
            Some("lens_ephemeral_module_shop_variation")
        );
    }

    #[test]
    fn compute_card_result_shows_lens_translate_module_when_corresponding_signals_are_present() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let result = selection_result(&mut module, [0.0, 1.0, 1.0, 0.0, 1.0, 1.0]);
        assert_eq!(result.position, EphemeralHomeModuleRank::Top);
        assert_eq!(
            result.result_label.as_deref(),
            Some("lens_ephemeral_module_translate_variation")
        );
    }

    #[test]
    fn compute_card_result_shows_lens_search_module_when_corresponding_signals_are_present() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let result = selection_result(&mut module, [0.0, 0.0, 0.0, 0.0, 1.0, 1.0]);
        assert_eq!(result.position, EphemeralHomeModuleRank::Top);
        assert_eq!(
            result.result_label.as_deref(),
            Some("lens_ephemeral_module_search_variation")
        );
    }

    #[test]
    fn compute_card_result_shows_correct_tip_when_multiple_signals_are_present() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let result = selection_result(&mut module, [1.0, 1.0, 1.0, 0.0, 1.0, 1.0]);
        // Since Lens Shop has the highest priority, it should be shown.
        assert_eq!(result.position, EphemeralHomeModuleRank::Top);
        assert_eq!(
            result.result_label.as_deref(),
            Some("lens_ephemeral_module_shop_variation")
        );
    }

    #[test]
    fn compute_card_result_does_not_show_lens_tip_when_enterprise_policy_disallows() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let result = selection_result(&mut module, [1.0, 1.0, 1.0, 0.0, 1.0, 0.0]);
        assert_eq!(result.position, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn compute_card_result_does_not_show_lens_search_when_disqualifying_signal_is_present() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let result = selection_result(&mut module, [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        assert_eq!(result.position, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn compute_card_result_does_not_show_lens_shop_when_disqualifying_signal_is_present() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let result = selection_result(&mut module, [1.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        assert_eq!(result.position, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn compute_card_result_does_not_show_lens_translate_when_disqualifying_signal_is_present() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let result = selection_result(&mut module, [0.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
        assert_eq!(result.position, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn is_enabled_returns_false_when_impression_limit_reached() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let features = enabled_features();
        let mut card = make_module(&prefs);
        assert!(LensEphemeralModule::is_enabled(&prefs, &features));
        // 1 impression.
        card.on_show(Some(&prefs), None);
        assert!(LensEphemeralModule::is_enabled(&prefs, &features));
        // 2 impressions.
        card.on_show(Some(&prefs), None);
        assert!(LensEphemeralModule::is_enabled(&prefs, &features));
        // 3 impressions (limit reached).
        card.on_show(Some(&prefs), None);
        assert!(!LensEphemeralModule::is_enabled(&prefs, &features));
    }

    #[test]
    fn compute_card_result_counts_a_nan_required_signal_as_met() {
        // The C++ check is `!(value <= 0)`, which a NaN value passes.
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut module = make_module(&prefs);
        let result = selection_result(&mut module, [1.0, 0.0, 0.0, 0.0, f32::NAN, 1.0]);
        assert_eq!(result.position, EphemeralHomeModuleRank::Top);
        assert_eq!(
            result.result_label.as_deref(),
            Some("lens_ephemeral_module_shop_variation")
        );
    }

    #[test]
    fn compute_card_result_does_not_show_module_after_interaction() {
        let prefs = make_profile_prefs(LensEphemeralModule::register_profile_prefs);
        let mut card = make_module(&prefs);
        let values = [1.0, 0.0, 0.0, 0.0, 1.0, 1.0];
        let signals = create_all_card_signals(&mut card, &values);
        let selection_signals = CardSelectionSignals::new(&signals, LENS_EPHEMERAL_MODULE);

        // Initially, the card should be shown (Shop variation).
        let result = card.compute_card_result(&selection_signals);
        assert_eq!(result.position, EphemeralHomeModuleRank::Top);
        assert_eq!(
            result.result_label.as_deref(),
            Some("lens_ephemeral_module_shop_variation")
        );

        // Simulate a user interaction.
        card.on_interact(Some(&prefs), None);

        // The card should no longer be shown.
        let result = card.compute_card_result(&selection_signals);
        assert_eq!(result.position, EphemeralHomeModuleRank::NotShown);
    }
}
