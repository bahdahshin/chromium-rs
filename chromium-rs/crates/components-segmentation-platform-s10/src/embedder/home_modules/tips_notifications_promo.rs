// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/segmentation_platform/embedder/home_modules/tips_notifications_promo.cc`.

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
    EDUCATIONAL_TIP_SHOWN_COUNT, IS_ELIGIBLE_TO_TIPS_OPT_IN, SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS,
    TIPS_NOTIFICATIONS_PROMO, TIPS_NOTIFICATIONS_PROMO_SHOWN_COUNT,
};
use components_segmentation_platform_s2::embedder::home_modules::ephemeral_module_utils::get_forced_ephemeral_module_show_result;
use components_segmentation_platform_s2::internal::metadata::feature_query::{
    create_feature_query_from_custom_input_name, FeatureQuery,
};
use components_segmentation_platform_s2::public::features::ANDROID_TIPS_NOTIFICATIONS;

// Impression counter for the Tips Notifications promo ephemeral module.
const TIPS_NOTIFICATIONS_PROMO_IMPRESSION_COUNTER_PREF: &str =
    "ephemeral_pref_counter.tips_notifications_opt_in_promo_counter";

// Interaction counter for the Tips Notifications promo ephemeral module.
const TIPS_NOTIFICATIONS_PROMO_INTERACTED_PREF: &str =
    "ephemeral_pref_interacted.tips_notifications_opt_in_promo_interacted";

const EDUCATIONAL_TIP_MODULE_HISTOGRAM_NAME: &str =
    "MagicStack.Clank.NewTabPage.Module.TopImpressionV2";

// Enum id of ModuleType.TIPS_NOTIFICATIONS_PROMO.
const TIPS_NOTIFICATIONS_PROMO_ID: i32 = 20;
const TIPS_NOTIFICATIONS_PROMO_IDS: &[i32] = &[TIPS_NOTIFICATIONS_PROMO_ID];
const NO_ENUM_IDS: &[i32] = &[];

/// `TipsNotificationsPromo`: an ephemeral Magic Stack module that promotes the
/// tips notifications opt-in.
pub struct TipsNotificationsPromo {
    profile_prefs: Rc<PrefService>,
    // The feature list that the forced results and the feature flag are read
    // from. The C++ reads the global feature list.
    features: FeatureList,
    // Tracks whether the card has already recorded an impression during this
    // session so it doesn't overcount if displayed multiple times.
    has_been_shown_this_session: bool,
}

impl TipsNotificationsPromo {
    /// Makes the card for `profile_prefs`. `features` is the feature list that
    /// the forced results and the feature flag are read from.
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
            TIPS_NOTIFICATIONS_PROMO_IMPRESSION_COUNTER_PREF,
            chromium_base::value::Value::Int(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            TIPS_NOTIFICATIONS_PROMO_INTERACTED_PREF,
            chromium_base::value::Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }

    /// `IsEnabled`: `true` if the card may be shown. `features` is the feature
    /// list that the forced results and the feature flag are read from.
    pub fn is_enabled(profile_prefs: &PrefService, features: &FeatureList) -> bool {
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(features) {
            if forced_result.result_label.as_deref() == Some(TIPS_NOTIFICATIONS_PROMO) {
                return true;
            }
        }

        if !features.is_enabled(&ANDROID_TIPS_NOTIFICATIONS) {
            return false;
        }

        let impression_count =
            profile_prefs.get_integer(TIPS_NOTIFICATIONS_PROMO_IMPRESSION_COUNTER_PREF);

        impression_count < SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS
    }
}

impl CardSelectionInfo for TipsNotificationsPromo {
    fn card_name(&self) -> &str {
        TIPS_NOTIFICATIONS_PROMO
    }

    fn get_inputs(&mut self) -> BTreeMap<SignalKey, FeatureQuery> {
        let mut map = BTreeMap::new();
        map.insert(
            IS_ELIGIBLE_TO_TIPS_OPT_IN.to_owned(),
            create_feature_query_from_custom_input_name(IS_ELIGIBLE_TO_TIPS_OPT_IN),
        );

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

        // Define signal for number of times tips notifications promo card has
        // shown to the user in limited days.
        let count_of_tips_notifications_promo_shown_times =
            FeatureQuery::from_uma_feature(UMAFeature::from_enum_histogram(
                EDUCATIONAL_TIP_MODULE_HISTOGRAM_NAME,
                DAYS_TO_SHOW_EACH_EPHEMERAL_CARD_ONCE as u64,
                TIPS_NOTIFICATIONS_PROMO_IDS,
            ));
        map.insert(
            TIPS_NOTIFICATIONS_PROMO_SHOWN_COUNT.to_owned(),
            count_of_tips_notifications_promo_shown_times,
        );
        map
    }

    // When not forced to be shown by flags and has less than 10 impressions,
    // the tips notifications promo will be shown to users if:
    // 1. The user has not already interacted with the card.
    // 2. The user is eligible for the tips opt-in (OS app notifications
    //    enabled, Tips notifications not enabled, and sheet opt-in not
    //    accepted; users who declined the sheet stay eligible so the card
    //    remains a passive way back).
    fn compute_card_result(&self, signals: &CardSelectionSignals<'_>) -> ShowResult {
        // Check for a forced `ShowResult`.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(&self.features) {
            if forced_result.result_label.as_deref() == Some(TIPS_NOTIFICATIONS_PROMO) {
                return forced_result;
            }
        }

        let mut result =
            ShowResult::with_label(EphemeralHomeModuleRank::NotShown, TIPS_NOTIFICATIONS_PROMO);

        let has_been_interacted_with = self
            .profile_prefs
            .get_boolean(TIPS_NOTIFICATIONS_PROMO_INTERACTED_PREF);
        if has_been_interacted_with {
            result.position = EphemeralHomeModuleRank::NotShown;
            return result;
        }

        let result_for_tips_notifications_promo_shown_count =
            signals.get_signal(TIPS_NOTIFICATIONS_PROMO_SHOWN_COUNT);
        let result_for_is_eligible_to_tips_opt_in = signals.get_signal(IS_ELIGIBLE_TO_TIPS_OPT_IN);
        let result_for_educational_tip_shown_count =
            signals.get_signal(EDUCATIONAL_TIP_SHOWN_COUNT);

        let (Some(is_eligible), Some(promo_shown_count), Some(educational_tip_shown_count)) = (
            result_for_is_eligible_to_tips_opt_in,
            result_for_tips_notifications_promo_shown_count,
            result_for_educational_tip_shown_count,
        ) else {
            result.position = EphemeralHomeModuleRank::NotShown;
            return result;
        };

        if is_eligible > 0.0 && promo_shown_count < 1.0 && educational_tip_shown_count < 1.0 {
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
            profile_prefs.get_integer(TIPS_NOTIFICATIONS_PROMO_IMPRESSION_COUNTER_PREF);

        profile_prefs.set_integer(
            TIPS_NOTIFICATIONS_PROMO_IMPRESSION_COUNTER_PREF,
            freshness_impression_count.saturating_add(1),
        );
    }

    fn on_interact(
        &mut self,
        profile_prefs: Option<&PrefService>,
        _local_state: Option<&PrefService>,
    ) {
        if let Some(profile_prefs) = profile_prefs {
            profile_prefs.set_boolean(TIPS_NOTIFICATIONS_PROMO_INTERACTED_PREF, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use components_segmentation_platform_s2::public::features::{
        EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM, SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
    };

    use super::*;
    use crate::test_support::{create_all_card_signals, make_profile_prefs};

    // The feature list of the C++ fixture: the tips notifications feature is
    // enabled.
    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&ANDROID_TIPS_NOTIFICATIONS, true);
        features
    }

    fn make_card(prefs: &Rc<PrefService>) -> TipsNotificationsPromo {
        TipsNotificationsPromo::new(prefs.clone(), enabled_features())
    }

    fn check_compute_card_result(
        tips_notifications_promo_interacted: bool,
        tips_notifications_promo_shown_count: f32,
        is_eligible_to_tips_opt_in: f32,
        educational_tip_shown_count: f32,
        position: EphemeralHomeModuleRank,
    ) {
        let prefs = make_profile_prefs(TipsNotificationsPromo::register_profile_prefs);
        let mut card = make_card(&prefs);
        if tips_notifications_promo_interacted {
            card.on_interact(Some(&prefs), None);
        }
        // The values are in the order of the sorted inputs, which is the order
        // of the C++ test.
        let all_signals = create_all_card_signals(
            &mut card,
            &[
                educational_tip_shown_count,
                is_eligible_to_tips_opt_in,
                tips_notifications_promo_shown_count,
            ],
        );
        let card_signal = CardSelectionSignals::new(&all_signals, TIPS_NOTIFICATIONS_PROMO);
        let result = card.compute_card_result(&card_signal);
        assert_eq!(position, result.position);
    }

    #[test]
    fn get_inputs_returns_expected_inputs() {
        let prefs = make_profile_prefs(TipsNotificationsPromo::register_profile_prefs);
        let mut card = make_card(&prefs);
        let inputs = card.get_inputs();
        assert_eq!(inputs.len(), 3);
        for key in [
            TIPS_NOTIFICATIONS_PROMO_SHOWN_COUNT,
            IS_ELIGIBLE_TO_TIPS_OPT_IN,
            EDUCATIONAL_TIP_SHOWN_COUNT,
        ] {
            assert!(inputs.contains_key(key), "missing input {key}");
        }
    }

    #[test]
    fn hidden_when_not_eligible_to_tips_notifications() {
        check_compute_card_result(false, 0.0, 0.0, 0.0, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn shown_when_eligible_to_tips_notifications() {
        check_compute_card_result(false, 0.0, 1.0, 0.0, EphemeralHomeModuleRank::Last);
    }

    #[test]
    fn hidden_when_user_has_interacted_with_card() {
        check_compute_card_result(true, 0.0, 1.0, 0.0, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn hidden_when_user_has_reached_limit() {
        check_compute_card_result(false, 1.0, 1.0, 0.0, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn hidden_for_educational_tip_card_has_reached_session_limit() {
        check_compute_card_result(false, 0.0, 1.0, 1.0, EphemeralHomeModuleRank::NotShown);
    }

    #[test]
    fn is_enabled_returns_false_when_impression_limit_reached() {
        let prefs = make_profile_prefs(TipsNotificationsPromo::register_profile_prefs);
        let features = enabled_features();
        assert!(TipsNotificationsPromo::is_enabled(&prefs, &features));
        // Recreate the card each iteration to simulate separate sessions.
        for _ in 0..SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS {
            let mut session_card = make_card(&prefs);
            assert!(TipsNotificationsPromo::is_enabled(&prefs, &features));
            session_card.on_show(Some(&prefs), None);
        }
        // Once max impressions are hit, it should no longer be enabled.
        assert!(!TipsNotificationsPromo::is_enabled(&prefs, &features));
    }

    #[test]
    fn is_enabled_returns_false_when_feature_disabled() {
        let prefs = make_profile_prefs(TipsNotificationsPromo::register_profile_prefs);
        let mut features = FeatureList::default();
        features.set_enabled(&ANDROID_TIPS_NOTIFICATIONS, false);
        assert!(!TipsNotificationsPromo::is_enabled(&prefs, &features));
    }

    #[test]
    fn is_enabled_returns_true_when_forced_to_show() {
        let prefs = make_profile_prefs(TipsNotificationsPromo::register_profile_prefs);
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features.set_param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM,
            TIPS_NOTIFICATIONS_PROMO,
        );
        features.set_enabled(&ANDROID_TIPS_NOTIFICATIONS, false);
        assert!(TipsNotificationsPromo::is_enabled(&prefs, &features));
    }
}
