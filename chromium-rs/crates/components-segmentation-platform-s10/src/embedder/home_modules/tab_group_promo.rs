// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/segmentation_platform/embedder/home_modules/tab_group_promo.cc`.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::UMAFeature;
use components_segmentation_platform_s2::embedder::home_modules::card_selection_info::{
    CardSelectionInfo, ShowResult,
};
use components_segmentation_platform_s2::embedder::home_modules::card_selection_signals::{
    CardSelectionSignals, EphemeralHomeModuleRank, SignalKey,
};
use components_segmentation_platform_s2::embedder::home_modules::constants::{
    DAYS_TO_SHOW_EACH_EPHEMERAL_CARD_ONCE, DAYS_TO_SHOW_EPHEMERAL_CARD_ONCE,
    EDUCATIONAL_TIP_SHOWN_COUNT, IS_USER_SIGNED_IN, NUMBER_OF_TABS,
    SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS, TAB_GROUP_EXISTS, TAB_GROUP_PROMO,
    TAB_GROUP_PROMO_SHOWN_COUNT,
};
use components_segmentation_platform_s2::embedder::home_modules::ephemeral_module_utils::get_forced_ephemeral_module_show_result;
use components_segmentation_platform_s2::internal::metadata::feature_query::{
    create_feature_query_from_custom_input_name, FeatureQuery,
};

/// The number of tabs required to make the tab group promo card visible to
/// users.
const TAB_COUNT_LIMIT: f32 = 10.0;

// Impression counter for the Tab Group promo ephemeral module.
const TAB_GROUP_PROMO_IMPRESSION_COUNTER_PREF: &str =
    "ephemeral_pref_counter.tab_group_promo_counter";

// Interaction counter for the Tab Group promo ephemeral module.
const TAB_GROUP_PROMO_INTERACTED_PREF: &str =
    "ephemeral_pref_interacted.tab_group_promo_interacted";

const EDUCATIONAL_TIP_MODULE_HISTOGRAM_NAME: &str =
    "MagicStack.Clank.NewTabPage.Module.TopImpressionV2";

// The enum id of the tab group promo card in the histogram.
const TAB_GROUP_PROMO_ID: i32 = 7;
const TAB_GROUP_PROMO_IDS: &[i32] = &[TAB_GROUP_PROMO_ID];
const NO_ENUM_IDS: &[i32] = &[];

/// `TabGroupPromo`: an ephemeral Magic Stack module that suggests a tab group.
pub struct TabGroupPromo {
    profile_prefs: Rc<PrefService>,
    // The feature list that the forced results are read from. The C++ reads the
    // global feature list.
    features: FeatureList,
    // Tracks whether the card has already recorded an impression during this
    // session so it doesn't overcount if displayed multiple times.
    has_been_shown_this_session: bool,
}

impl TabGroupPromo {
    /// Makes the card for `profile_prefs`. `features` is the feature list that
    /// the forced results of the ephemeral card ranker are read from.
    pub fn new(profile_prefs: Rc<PrefService>, features: FeatureList) -> Self {
        Self {
            profile_prefs,
            features,
            has_been_shown_this_session: false,
        }
    }

    /// `RegisterProfilePrefs`: registers the preferences of the card.
    pub fn register_profile_prefs(registry: &PrefRegistry) {
        registry.register_preference(
            TAB_GROUP_PROMO_IMPRESSION_COUNTER_PREF,
            chromium_base::value::Value::Int(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            TAB_GROUP_PROMO_INTERACTED_PREF,
            chromium_base::value::Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }

    /// `IsEnabled`: `true` if the card may be shown. `features` is the feature
    /// list that the forced results are read from.
    pub fn is_enabled(profile_prefs: &PrefService, features: &FeatureList) -> bool {
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(features) {
            if forced_result.result_label.as_deref() == Some(TAB_GROUP_PROMO) {
                return true;
            }
        }

        let impression_count = profile_prefs.get_integer(TAB_GROUP_PROMO_IMPRESSION_COUNTER_PREF);

        impression_count < SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS
    }
}

impl CardSelectionInfo for TabGroupPromo {
    fn card_name(&self) -> &str {
        TAB_GROUP_PROMO
    }

    fn get_inputs(&mut self) -> BTreeMap<SignalKey, FeatureQuery> {
        let mut map = BTreeMap::new();
        for name in [IS_USER_SIGNED_IN, NUMBER_OF_TABS, TAB_GROUP_EXISTS] {
            map.insert(
                name.to_owned(),
                create_feature_query_from_custom_input_name(name),
            );
        }

        // Define signal for number of times all educational tip card has shown
        // to the user in limited days.
        let count_of_educational_tip_card_shown_times =
            FeatureQuery::from_uma_feature(UMAFeature::from_enum_histogram(
                EDUCATIONAL_TIP_MODULE_HISTOGRAM_NAME,
                DAYS_TO_SHOW_EPHEMERAL_CARD_ONCE as u64,
                NO_ENUM_IDS,
            ));
        map.insert(
            EDUCATIONAL_TIP_SHOWN_COUNT.to_owned(),
            count_of_educational_tip_card_shown_times,
        );

        // Define signal for number of times tab group promo card has shown to
        // the user in limited days.
        let count_of_tab_group_promo_shown_times =
            FeatureQuery::from_uma_feature(UMAFeature::from_enum_histogram(
                EDUCATIONAL_TIP_MODULE_HISTOGRAM_NAME,
                DAYS_TO_SHOW_EACH_EPHEMERAL_CARD_ONCE as u64,
                TAB_GROUP_PROMO_IDS,
            ));
        map.insert(
            TAB_GROUP_PROMO_SHOWN_COUNT.to_owned(),
            count_of_tab_group_promo_shown_times,
        );

        map
    }

    fn compute_card_result(&self, signals: &CardSelectionSignals<'_>) -> ShowResult {
        // Check for a forced `ShowResult`.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(&self.features) {
            if forced_result.result_label.as_deref() == Some(TAB_GROUP_PROMO) {
                return forced_result;
            }
        }

        let mut result = ShowResult::with_label(EphemeralHomeModuleRank::NotShown, TAB_GROUP_PROMO);

        let has_been_interacted_with = self
            .profile_prefs
            .get_boolean(TAB_GROUP_PROMO_INTERACTED_PREF);
        if has_been_interacted_with {
            result.position = EphemeralHomeModuleRank::NotShown;
            return result;
        }

        let result_for_is_user_signed_in = signals.get_signal(IS_USER_SIGNED_IN);
        let result_for_tab_group_exists = signals.get_signal(TAB_GROUP_EXISTS);
        let result_for_number_of_tabs = signals.get_signal(NUMBER_OF_TABS);
        let result_for_tab_group_promo_shown_count =
            signals.get_signal(TAB_GROUP_PROMO_SHOWN_COUNT);
        let result_for_educational_tip_shown_count_for_tab_group_signal =
            signals.get_signal(EDUCATIONAL_TIP_SHOWN_COUNT);

        let (
            Some(is_user_signed_in),
            Some(tab_group_exists),
            Some(number_of_tabs),
            Some(tab_group_promo_shown_count),
            Some(educational_tip_shown_count),
        ) = (
            result_for_is_user_signed_in,
            result_for_tab_group_exists,
            result_for_number_of_tabs,
            result_for_tab_group_promo_shown_count,
            result_for_educational_tip_shown_count_for_tab_group_signal,
        )
        else {
            result.position = EphemeralHomeModuleRank::NotShown;
            return result;
        };

        // A signal is true when it is not zero, as a C++ bool conversion.
        if is_user_signed_in != 0.0
            && tab_group_exists == 0.0
            && number_of_tabs > TAB_COUNT_LIMIT
            && tab_group_promo_shown_count < 1.0
            && educational_tip_shown_count < 1.0
        {
            result.position = EphemeralHomeModuleRank::Last;
            return result;
        }

        result.position = EphemeralHomeModuleRank::NotShown;
        result
    }

    fn on_show(&mut self, profile_prefs: Option<&PrefService>, _local_state: Option<&PrefService>) {
        // Only record an impression once per session.
        if self.has_been_shown_this_session {
            return;
        }

        self.has_been_shown_this_session = true;

        let Some(profile_prefs) = profile_prefs else {
            return;
        };
        let freshness_impression_count =
            profile_prefs.get_integer(TAB_GROUP_PROMO_IMPRESSION_COUNTER_PREF);

        profile_prefs.set_integer(
            TAB_GROUP_PROMO_IMPRESSION_COUNTER_PREF,
            freshness_impression_count.saturating_add(1),
        );
    }

    fn on_interact(
        &mut self,
        profile_prefs: Option<&PrefService>,
        _local_state: Option<&PrefService>,
    ) {
        if let Some(profile_prefs) = profile_prefs {
            profile_prefs.set_boolean(TAB_GROUP_PROMO_INTERACTED_PREF, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{create_all_card_signals, make_profile_prefs};

    fn make_card(prefs: &Rc<PrefService>) -> TabGroupPromo {
        TabGroupPromo::new(prefs.clone(), FeatureList::default())
    }

    fn check_compute_card_result(
        has_tab_group_promo_interacted: bool,
        number_of_tabs: f32,
        tab_group_exists: f32,
        tab_group_promo_shown_count: f32,
        is_user_signed_in: f32,
        educational_tip_shown_count: f32,
        position: EphemeralHomeModuleRank,
    ) {
        let prefs = make_profile_prefs(TabGroupPromo::register_profile_prefs);
        let mut card = make_card(&prefs);
        if has_tab_group_promo_interacted {
            card.on_interact(Some(&prefs), None);
        }
        // The values are in the order of the sorted inputs, which is the order
        // of the C++ test.
        let all_signals = create_all_card_signals(
            &mut card,
            &[
                educational_tip_shown_count,
                is_user_signed_in,
                number_of_tabs,
                tab_group_exists,
                tab_group_promo_shown_count,
            ],
        );
        let card_signal = CardSelectionSignals::new(&all_signals, TAB_GROUP_PROMO);
        let result = card.compute_card_result(&card_signal);
        assert_eq!(position, result.position);
    }

    #[test]
    fn get_inputs_returns_expected_inputs() {
        let prefs = make_profile_prefs(TabGroupPromo::register_profile_prefs);
        let mut card = make_card(&prefs);
        let inputs = card.get_inputs();
        assert_eq!(inputs.len(), 5);
        for key in [
            TAB_GROUP_EXISTS,
            NUMBER_OF_TABS,
            TAB_GROUP_PROMO_SHOWN_COUNT,
            IS_USER_SIGNED_IN,
            EDUCATIONAL_TIP_SHOWN_COUNT,
        ] {
            assert!(inputs.contains_key(key), "missing input {key}");
        }
    }

    #[test]
    fn test_compute_card_result_with_card_enabled() {
        check_compute_card_result(
            false,
            11.0,
            0.0,
            0.0,
            1.0,
            0.0,
            EphemeralHomeModuleRank::Last,
        );
    }

    #[test]
    fn test_compute_card_result_with_card_disabled_for_tab_group_exists() {
        check_compute_card_result(
            false,
            11.0,
            1.0,
            0.0,
            1.0,
            0.0,
            EphemeralHomeModuleRank::NotShown,
        );
    }

    #[test]
    fn test_compute_card_result_with_card_disabled_for_not_enough_tabs() {
        check_compute_card_result(
            false,
            10.0,
            0.0,
            0.0,
            1.0,
            0.0,
            EphemeralHomeModuleRank::NotShown,
        );
    }

    #[test]
    fn test_compute_card_result_with_card_disabled_for_has_reached_session_limit() {
        check_compute_card_result(
            false,
            11.0,
            0.0,
            1.0,
            1.0,
            0.0,
            EphemeralHomeModuleRank::NotShown,
        );
    }

    #[test]
    fn test_compute_card_result_with_card_disabled_for_user_interaction() {
        check_compute_card_result(
            true,
            11.0,
            0.0,
            0.0,
            1.0,
            0.0,
            EphemeralHomeModuleRank::NotShown,
        );
    }

    #[test]
    fn test_compute_card_result_with_card_disabled_for_user_not_signed_in() {
        check_compute_card_result(
            false,
            11.0,
            0.0,
            0.0,
            0.0,
            0.0,
            EphemeralHomeModuleRank::NotShown,
        );
    }

    #[test]
    fn test_compute_card_result_with_card_disabled_for_educational_tip_card_has_reached_session_limit(
    ) {
        check_compute_card_result(
            false,
            11.0,
            0.0,
            0.0,
            1.0,
            1.0,
            EphemeralHomeModuleRank::NotShown,
        );
    }

    #[test]
    fn is_enabled_returns_false_when_impression_limit_reached() {
        let prefs = make_profile_prefs(TabGroupPromo::register_profile_prefs);
        let features = FeatureList::default();
        assert!(TabGroupPromo::is_enabled(&prefs, &features));
        // Recreate the card each iteration to simulate separate sessions, as
        // impressions are counted once per card lifetime.
        for _ in 0..SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS {
            let mut session_card = make_card(&prefs);
            assert!(TabGroupPromo::is_enabled(&prefs, &features));
            session_card.on_show(Some(&prefs), None);
        }
        // Once max impressions are hit, it should no longer be enabled.
        assert!(!TabGroupPromo::is_enabled(&prefs, &features));
    }
}
