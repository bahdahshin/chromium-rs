// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/tab_group_sync_promo.{h,cc}`.
//!
//! The C++ class reads the global feature list for the forced result of the
//! ephemeral card ranker. This port takes that list as a `FeatureList`, as the
//! other home modules of the crate do.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::value::Value;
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
    EDUCATIONAL_TIP_SHOWN_COUNT, SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS, SYNCED_TAB_GROUP_EXISTS,
    TAB_GROUP_SYNC_PROMO, TAB_GROUP_SYNC_PROMO_SHOWN_COUNT,
};
use components_segmentation_platform_s2::embedder::home_modules::ephemeral_module_utils::get_forced_ephemeral_module_show_result;
use components_segmentation_platform_s2::internal::metadata::feature_query::{
    create_feature_query_from_custom_input_name, FeatureQuery,
};

/// `kTabGroupSyncPromoImpressionCounterPref`.
const TAB_GROUP_SYNC_PROMO_IMPRESSION_COUNTER_PREF: &str =
    "ephemeral_pref_counter.tab_group_sync_promo_counter";

/// `kTabGroupSyncPromoInteractedPref`.
const TAB_GROUP_SYNC_PROMO_INTERACTED_PREF: &str =
    "ephemeral_pref_interacted.tab_group_sync_promo_interacted";

/// `kEducationalTipModuleHistogramName`.
const EDUCATIONAL_TIP_MODULE_HISTOGRAM_NAME: &str =
    "MagicStack.Clank.NewTabPage.Module.TopImpressionV2";

/// `kTabGroupSyncPromoId`: the enum id of the card in the histogram.
const TAB_GROUP_SYNC_PROMO_ID: i32 = 8;
const TAB_GROUP_SYNC_PROMO_IDS: &[i32] = &[TAB_GROUP_SYNC_PROMO_ID];
const NO_ENUM_IDS: &[i32] = &[];

/// `TabGroupSyncPromo`: an ephemeral home module for the tab group sync promo
/// card of the educational tip section. It decides from the enable signal and
/// the user's interaction history whether the card is shown.
pub struct TabGroupSyncPromo {
    /// `profile_prefs_`.
    profile_prefs: Rc<PrefService>,
    /// The feature list that the forced result is read from.
    features: FeatureList,
    /// `has_been_shown_this_session_`: an impression is counted once per session,
    /// so that the card does not overcount when it is shown many times.
    has_been_shown_this_session: bool,
}

impl TabGroupSyncPromo {
    /// `TabGroupSyncPromo(profile_prefs)`.
    pub fn new(profile_prefs: Rc<PrefService>, features: FeatureList) -> Self {
        Self {
            profile_prefs,
            features,
            has_been_shown_this_session: false,
        }
    }

    /// `RegisterProfilePrefs(registry)`.
    pub fn register_profile_prefs(registry: &PrefRegistry) {
        registry.register_preference(
            TAB_GROUP_SYNC_PROMO_IMPRESSION_COUNTER_PREF,
            Value::Int(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            TAB_GROUP_SYNC_PROMO_INTERACTED_PREF,
            Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }

    /// `IsEnabled(profile_prefs)`. `features` is the feature list that the
    /// forced result is read from.
    pub fn is_enabled(profile_prefs: &PrefService, features: &FeatureList) -> bool {
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(features) {
            if forced_result.result_label.as_deref() == Some(TAB_GROUP_SYNC_PROMO) {
                return true;
            }
        }

        let impression_count =
            profile_prefs.get_integer(TAB_GROUP_SYNC_PROMO_IMPRESSION_COUNTER_PREF);

        impression_count < SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS
    }
}

impl CardSelectionInfo for TabGroupSyncPromo {
    fn card_name(&self) -> &str {
        TAB_GROUP_SYNC_PROMO
    }

    /// `GetInputs()`: the signals of the card, by name.
    fn get_inputs(&mut self) -> BTreeMap<SignalKey, FeatureQuery> {
        let mut map = BTreeMap::new();
        map.insert(
            SYNCED_TAB_GROUP_EXISTS.to_owned(),
            create_feature_query_from_custom_input_name(SYNCED_TAB_GROUP_EXISTS),
        );

        // The number of times the educational tip card was shown in the limited
        // days.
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

        // The number of times the tab group sync promo card was shown in the
        // limited days.
        let count_of_tab_group_sync_promo_shown_times =
            FeatureQuery::from_uma_feature(UMAFeature::from_enum_histogram(
                EDUCATIONAL_TIP_MODULE_HISTOGRAM_NAME,
                DAYS_TO_SHOW_EACH_EPHEMERAL_CARD_ONCE as u64,
                TAB_GROUP_SYNC_PROMO_IDS,
            ));
        map.insert(
            TAB_GROUP_SYNC_PROMO_SHOWN_COUNT.to_owned(),
            count_of_tab_group_sync_promo_shown_times,
        );

        map
    }

    /// `ComputeCardResult(signals)`.
    fn compute_card_result(&self, signals: &CardSelectionSignals<'_>) -> ShowResult {
        // Check for a forced `ShowResult`.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(&self.features) {
            if forced_result.result_label.as_deref() == Some(TAB_GROUP_SYNC_PROMO) {
                return forced_result;
            }
        }

        let mut result =
            ShowResult::with_label(EphemeralHomeModuleRank::NotShown, TAB_GROUP_SYNC_PROMO);

        let has_been_interacted_with = self
            .profile_prefs
            .get_boolean(TAB_GROUP_SYNC_PROMO_INTERACTED_PREF);
        if has_been_interacted_with {
            result.position = EphemeralHomeModuleRank::NotShown;
            return result;
        }

        let result_for_synced_tab_group_exists = signals.get_signal(SYNCED_TAB_GROUP_EXISTS);
        let result_for_tab_group_sync_promo_shown_count =
            signals.get_signal(TAB_GROUP_SYNC_PROMO_SHOWN_COUNT);
        let result_for_educational_tip_shown_count_for_tab_group_sync_signal =
            signals.get_signal(EDUCATIONAL_TIP_SHOWN_COUNT);

        let (
            Some(synced_tab_group_exists),
            Some(tab_group_sync_promo_shown_count),
            Some(educational_tip_shown_count),
        ) = (
            result_for_synced_tab_group_exists,
            result_for_tab_group_sync_promo_shown_count,
            result_for_educational_tip_shown_count_for_tab_group_sync_signal,
        )
        else {
            result.position = EphemeralHomeModuleRank::NotShown;
            return result;
        };

        // A signal is true when it is not zero, as a C++ bool conversion.
        if synced_tab_group_exists != 0.0
            && tab_group_sync_promo_shown_count < 1.0
            && educational_tip_shown_count < 1.0
        {
            result.position = EphemeralHomeModuleRank::Last;
            return result;
        }

        result.position = EphemeralHomeModuleRank::NotShown;
        result
    }

    /// `OnShow(profile_prefs, local_state)`: counts one impression per session.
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
            profile_prefs.get_integer(TAB_GROUP_SYNC_PROMO_IMPRESSION_COUNTER_PREF);

        profile_prefs.set_integer(
            TAB_GROUP_SYNC_PROMO_IMPRESSION_COUNTER_PREF,
            freshness_impression_count.saturating_add(1),
        );
    }

    /// `OnInteract(profile_prefs, local_state)`: records the interaction.
    fn on_interact(
        &mut self,
        profile_prefs: Option<&PrefService>,
        _local_state: Option<&PrefService>,
    ) {
        if let Some(profile_prefs) = profile_prefs {
            profile_prefs.set_boolean(TAB_GROUP_SYNC_PROMO_INTERACTED_PREF, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{create_all_card_signals, make_profile_prefs};

    /// `TestComputeCardResultImpl`.
    fn test_compute_card_result_impl(
        has_tab_group_sync_promo_interacted: bool,
        synced_tab_group_exists: f32,
        tab_group_sync_promo_shown_count: f32,
        educational_tip_shown_count: f32,
        position: EphemeralHomeModuleRank,
    ) {
        let prefs = make_profile_prefs(TabGroupSyncPromo::register_profile_prefs);
        let mut card = TabGroupSyncPromo::new(prefs.clone(), FeatureList::default());
        if has_tab_group_sync_promo_interacted {
            card.on_interact(Some(&prefs), None);
        }
        // The values are in the order of the sorted inputs.
        let all_signals = create_all_card_signals(
            &mut card,
            &[
                educational_tip_shown_count,
                synced_tab_group_exists,
                tab_group_sync_promo_shown_count,
            ],
        );
        let card_signal = CardSelectionSignals::new(&all_signals, TAB_GROUP_SYNC_PROMO);
        let result = card.compute_card_result(&card_signal);
        assert_eq!(position, result.position);
    }

    #[test]
    fn get_inputs_returns_expected_inputs() {
        let mut card = TabGroupSyncPromo::new(
            make_profile_prefs(TabGroupSyncPromo::register_profile_prefs),
            FeatureList::default(),
        );
        let inputs = card.get_inputs();
        assert_eq!(inputs.len(), 3);
        // Verify that the inputs map contains the expected keys.
        assert!(inputs.contains_key(SYNCED_TAB_GROUP_EXISTS));
        assert!(inputs.contains_key(TAB_GROUP_SYNC_PROMO_SHOWN_COUNT));
        assert!(inputs.contains_key(EDUCATIONAL_TIP_SHOWN_COUNT));
    }

    #[test]
    fn test_compute_card_result_with_card_enabled() {
        test_compute_card_result_impl(false, 1.0, 0.0, 0.0, EphemeralHomeModuleRank::Last);
    }

    #[test]
    fn test_compute_card_result_with_card_disabled_for_synced_tab_group_not_exists() {
        test_compute_card_result_impl(false, 0.0, 0.0, 0.0, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn test_compute_card_result_with_card_disabled_for_has_reached_session_limit() {
        test_compute_card_result_impl(false, 1.0, 1.0, 0.0, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn test_compute_card_result_with_card_disabled_for_user_interaction() {
        test_compute_card_result_impl(true, 1.0, 0.0, 0.0, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn test_compute_card_result_with_card_disabled_for_educational_tip_card_has_reached_session_limit(
    ) {
        test_compute_card_result_impl(false, 1.0, 0.0, 1.0, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn is_enabled_returns_false_when_impression_limit_reached() {
        let prefs = make_profile_prefs(TabGroupSyncPromo::register_profile_prefs);
        let features = FeatureList::default();
        assert!(TabGroupSyncPromo::is_enabled(&prefs, &features));

        // Recreate the card each iteration to simulate separate sessions, as
        // impressions are counted once per card lifetime.
        for _ in 0..SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS {
            let mut session_card = TabGroupSyncPromo::new(prefs.clone(), features.clone());
            assert!(TabGroupSyncPromo::is_enabled(&prefs, &features));
            session_card.on_show(Some(&prefs), None);
        }

        // Once max impressions are hit, it should no longer be enabled.
        assert!(!TabGroupSyncPromo::is_enabled(&prefs, &features));
    }
}
