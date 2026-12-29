// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/fusebox_promo.{h,cc}`.
//!
//! The C++ class reads the global feature list for the forced result and the
//! guided tour flag. This port takes that list as a `FeatureList`.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::value::Value;
use components_omnibox_s1::omnibox_features::OMNIBOX_FUSEBOX_USER_ED_GUIDED_TOUR;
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
    EDUCATIONAL_TIP_SHOWN_COUNT, FUSEBOX_ATTACHMENT_SUBMISSION_COUNT,
    FUSEBOX_NON_CONVENTIONAL_QUERY_COUNT, FUSEBOX_PROMO, FUSEBOX_PROMO_SHOWN_COUNT,
    IS_FUSEBOX_ELIGIBLE, SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS,
};
use components_segmentation_platform_s2::embedder::home_modules::ephemeral_module_utils::get_forced_ephemeral_module_show_result;
use components_segmentation_platform_s2::internal::metadata::feature_query::{
    create_feature_query_from_custom_input_name, FeatureQuery,
};

/// `kFuseboxPromoImpressionCounterPref`.
const FUSEBOX_PROMO_IMPRESSION_COUNTER_PREF: &str = "ephemeral_pref_counter.fusebox_promo_counter";

/// `kFuseboxPromoInteractedPref`.
const FUSEBOX_PROMO_INTERACTED_PREF: &str = "ephemeral_pref_interacted.fusebox_promo_interacted";

/// `kEducationalTipModuleHistogramName`.
const EDUCATIONAL_TIP_MODULE_HISTOGRAM_NAME: &str =
    "MagicStack.Clank.NewTabPage.Module.TopImpressionV2";

/// `kFuseboxPromoId`: the enum id of the card in the histogram.
const FUSEBOX_PROMO_ID: i32 = 21;
const FUSEBOX_PROMO_IDS: &[i32] = &[FUSEBOX_PROMO_ID];
const NO_ENUM_IDS: &[i32] = &[];

/// `kFuseboxToolAtNavigationHistogramName`.
const FUSEBOX_TOOL_AT_NAVIGATION_HISTOGRAM_NAME: &str = "Omnibox.MobileFusebox.ToolAtNavigation";

/// `kFuseboxAttachmentTypeAtSubmissionHistogramName`.
const FUSEBOX_ATTACHMENT_TYPE_AT_SUBMISSION_HISTOGRAM_NAME: &str =
    "Omnibox.MobileFusebox.AttachmentTypeAtSubmission";

/// `kFuseboxUsageLookbackDays`.
const FUSEBOX_USAGE_LOOKBACK_DAYS: u64 = 28;

/// `FuseboxPromo`: an ephemeral home module that promotes the Fusebox of the
/// AI Omnibox.
pub struct FuseboxPromo {
    /// `profile_prefs_`.
    profile_prefs: Rc<PrefService>,
    /// The feature list that the forced result and the guided tour flag are
    /// read from.
    features: FeatureList,
    /// `has_been_shown_this_session_`: an impression is counted once per session.
    has_been_shown_this_session: bool,
}

impl FuseboxPromo {
    /// `FuseboxPromo(profile_prefs)`.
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
            FUSEBOX_PROMO_IMPRESSION_COUNTER_PREF,
            Value::Int(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            FUSEBOX_PROMO_INTERACTED_PREF,
            Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }

    /// `IsEnabled(profile_prefs)`. `features` is the feature list that the forced
    /// result is read from.
    pub fn is_enabled(profile_prefs: &PrefService, features: &FeatureList) -> bool {
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(features) {
            if forced_result.result_label.as_deref() == Some(FUSEBOX_PROMO) {
                return forced_result.position != EphemeralHomeModuleRank::NotShown;
            }
        }

        // The guided tour flag is not checked here, so that the signals of the card
        // are collected before the rollout. `compute_card_result` gates the display
        // on the flag instead.
        if profile_prefs.get_boolean(FUSEBOX_PROMO_INTERACTED_PREF) {
            return false;
        }

        let impression_count = profile_prefs.get_integer(FUSEBOX_PROMO_IMPRESSION_COUNTER_PREF);
        i64::from(impression_count) < i64::from(SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS)
    }
}

impl CardSelectionInfo for FuseboxPromo {
    fn card_name(&self) -> &str {
        FUSEBOX_PROMO
    }

    /// `GetInputs()`: the signals of the card, by name.
    fn get_inputs(&mut self) -> BTreeMap<SignalKey, FeatureQuery> {
        let mut map = BTreeMap::new();

        // The number of times any Magic Stack module has shown to the user in
        // limited days, shared across the educational tip cards.
        map.insert(
            EDUCATIONAL_TIP_SHOWN_COUNT.to_owned(),
            FeatureQuery::from_uma_feature(UMAFeature::from_enum_histogram(
                EDUCATIONAL_TIP_MODULE_HISTOGRAM_NAME,
                DAYS_TO_SHOW_EPHEMERAL_CARD_ONCE as u64,
                NO_ENUM_IDS,
            )),
        );

        // The number of times the Fusebox promo card has shown to the user in
        // limited days.
        map.insert(
            FUSEBOX_PROMO_SHOWN_COUNT.to_owned(),
            FeatureQuery::from_uma_feature(UMAFeature::from_enum_histogram(
                EDUCATIONAL_TIP_MODULE_HISTOGRAM_NAME,
                DAYS_TO_SHOW_EACH_EPHEMERAL_CARD_ONCE as u64,
                FUSEBOX_PROMO_IDS,
            )),
        );

        // The number of AI Mode and tool queries submitted from the AI Omnibox in
        // the past 28 days. ToolAtNavigation is only recorded for AI Mode requests,
        // so counting all enum buckets covers plain AI Mode and all tools.
        map.insert(
            FUSEBOX_NON_CONVENTIONAL_QUERY_COUNT.to_owned(),
            FeatureQuery::from_uma_feature(UMAFeature::from_enum_histogram(
                FUSEBOX_TOOL_AT_NAVIGATION_HISTOGRAM_NAME,
                FUSEBOX_USAGE_LOOKBACK_DAYS,
                NO_ENUM_IDS,
            )),
        );

        // The number of attachments submitted from the AI Omnibox in the past 28
        // days.
        map.insert(
            FUSEBOX_ATTACHMENT_SUBMISSION_COUNT.to_owned(),
            FeatureQuery::from_uma_feature(UMAFeature::from_enum_histogram(
                FUSEBOX_ATTACHMENT_TYPE_AT_SUBMISSION_HISTOGRAM_NAME,
                FUSEBOX_USAGE_LOOKBACK_DAYS,
                NO_ENUM_IDS,
            )),
        );

        // Whether the Fusebox is currently eligible for the user.
        map.insert(
            IS_FUSEBOX_ELIGIBLE.to_owned(),
            create_feature_query_from_custom_input_name(IS_FUSEBOX_ELIGIBLE),
        );

        map
    }

    /// `ComputeCardResult(signals)`.
    fn compute_card_result(&self, signals: &CardSelectionSignals<'_>) -> ShowResult {
        // Check for a forced `ShowResult`.
        if let Some(forced_result) = get_forced_ephemeral_module_show_result(&self.features) {
            if forced_result.result_label.as_deref() == Some(FUSEBOX_PROMO) {
                return forced_result;
            }
        }

        let mut result = ShowResult::with_label(EphemeralHomeModuleRank::NotShown, FUSEBOX_PROMO);

        if !self
            .features
            .is_enabled(&OMNIBOX_FUSEBOX_USER_ED_GUIDED_TOUR)
        {
            result.position = EphemeralHomeModuleRank::NotShown;
            return result;
        }

        if self
            .profile_prefs
            .get_boolean(FUSEBOX_PROMO_INTERACTED_PREF)
        {
            result.position = EphemeralHomeModuleRank::NotShown;
            return result;
        }

        let non_conventional_query_count = signals.get_signal(FUSEBOX_NON_CONVENTIONAL_QUERY_COUNT);
        let attachment_submission_count = signals.get_signal(FUSEBOX_ATTACHMENT_SUBMISSION_COUNT);
        let fusebox_promo_shown_count = signals.get_signal(FUSEBOX_PROMO_SHOWN_COUNT);
        let educational_tip_shown_count = signals.get_signal(EDUCATIONAL_TIP_SHOWN_COUNT);
        let is_fusebox_eligible = signals.get_signal(IS_FUSEBOX_ELIGIBLE);

        let (
            Some(non_conventional_query_count),
            Some(attachment_submission_count),
            Some(fusebox_promo_shown_count),
            Some(educational_tip_shown_count),
            Some(is_fusebox_eligible),
        ) = (
            non_conventional_query_count,
            attachment_submission_count,
            fusebox_promo_shown_count,
            educational_tip_shown_count,
            is_fusebox_eligible,
        )
        else {
            result.position = EphemeralHomeModuleRank::NotShown;
            return result;
        };

        // Show the promo card if Fusebox is eligible, the user has not submitted a
        // query with a tool or attachment from the AI Omnibox in the past 28 days,
        // and the card has not been shown within the frequency limits.
        if is_fusebox_eligible > 0.0
            && non_conventional_query_count < 1.0
            && attachment_submission_count < 1.0
            && fusebox_promo_shown_count < 1.0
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
            profile_prefs.get_integer(FUSEBOX_PROMO_IMPRESSION_COUNTER_PREF);
        profile_prefs.set_integer(
            FUSEBOX_PROMO_IMPRESSION_COUNTER_PREF,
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
            profile_prefs.set_boolean(FUSEBOX_PROMO_INTERACTED_PREF, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{create_all_card_signals, make_profile_prefs};
    use components_segmentation_platform_s2::embedder::home_modules::card_selection_signals::{
        AllCardSignals, CardSignalMap,
    };
    use components_segmentation_platform_s2::public::features::{
        EPHEMERAL_CARD_RANKER_FORCE_HIDE_CARD_PARAM, EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM,
        SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
    };

    /// The feature list of the C++ fixture: the guided tour flag is enabled.
    fn enabled_tour_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&OMNIBOX_FUSEBOX_USER_ED_GUIDED_TOUR, true);
        features
    }

    /// The keys of the card, in the order of the sorted inputs.
    fn sorted_keys() -> [&'static str; 5] {
        [
            EDUCATIONAL_TIP_SHOWN_COUNT,
            FUSEBOX_ATTACHMENT_SUBMISSION_COUNT,
            FUSEBOX_NON_CONVENTIONAL_QUERY_COUNT,
            FUSEBOX_PROMO_SHOWN_COUNT,
            IS_FUSEBOX_ELIGIBLE,
        ]
    }

    /// `TestComputeCardResultImpl`. `values` are in the order of `sorted_keys`:
    /// educational tip shown count, attachment submission count, non-conventional
    /// query count, promo shown count, and eligibility.
    fn test_compute_card_result_impl(
        features: &FeatureList,
        has_interacted: bool,
        values: [f32; 5],
        position: EphemeralHomeModuleRank,
    ) {
        let prefs = make_profile_prefs(FuseboxPromo::register_profile_prefs);
        let mut card = FuseboxPromo::new(prefs.clone(), features.clone());
        if has_interacted {
            card.on_interact(Some(&prefs), None);
        }
        let all_signals = create_all_card_signals(&mut card, &values);
        let card_signal = CardSelectionSignals::new(&all_signals, FUSEBOX_PROMO);
        let result = card.compute_card_result(&card_signal);
        assert_eq!(position, result.position);
    }

    #[test]
    fn get_inputs_returns_expected_inputs() {
        let mut card = FuseboxPromo::new(
            make_profile_prefs(FuseboxPromo::register_profile_prefs),
            FeatureList::default(),
        );
        let inputs = card.get_inputs();
        assert_eq!(inputs.len(), 5);
        for key in sorted_keys() {
            assert!(inputs.contains_key(key));
        }
    }

    #[test]
    fn compute_card_result() {
        let features = enabled_tour_features();
        let not_shown = EphemeralHomeModuleRank::NotShown;
        let last = EphemeralHomeModuleRank::Last;
        // All conditions met: card shown at last position.
        test_compute_card_result_impl(&features, false, [0.0, 0.0, 0.0, 0.0, 1.0], last);
        // Fusebox is not eligible.
        test_compute_card_result_impl(&features, false, [0.0, 0.0, 0.0, 0.0, 0.0], not_shown);
        // Non-conventional query submitted in the past 28 days.
        test_compute_card_result_impl(&features, false, [0.0, 0.0, 1.0, 0.0, 1.0], not_shown);
        // Attachment submitted in the past 28 days.
        test_compute_card_result_impl(&features, false, [0.0, 1.0, 0.0, 0.0, 1.0], not_shown);
        // Promo shown within the per-card cooldown.
        test_compute_card_result_impl(&features, false, [0.0, 0.0, 0.0, 1.0, 1.0], not_shown);
        // User already interacted.
        test_compute_card_result_impl(&features, true, [0.0, 0.0, 0.0, 0.0, 1.0], not_shown);
        // Educational tip shown within the general cooldown.
        test_compute_card_result_impl(&features, false, [1.0, 0.0, 0.0, 0.0, 1.0], not_shown);
    }

    #[test]
    fn is_enabled_true_but_compute_card_result_not_shown_when_feature_disabled() {
        let prefs = make_profile_prefs(FuseboxPromo::register_profile_prefs);
        // The guided tour flag is disabled, so the default feature list is used.
        let features = FeatureList::default();
        assert!(FuseboxPromo::is_enabled(&prefs, &features));
        test_compute_card_result_impl(
            &features,
            false,
            [0.0, 0.0, 0.0, 0.0, 1.0],
            EphemeralHomeModuleRank::NotShown,
        );
    }

    #[test]
    fn is_enabled_returns_false_when_impression_limit_reached() {
        let prefs = make_profile_prefs(FuseboxPromo::register_profile_prefs);
        let features = enabled_tour_features();
        assert!(FuseboxPromo::is_enabled(&prefs, &features));

        // Recreate the card each iteration to simulate separate sessions, as
        // impressions are counted once per card lifetime.
        for _ in 0..SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS {
            let mut session_card = FuseboxPromo::new(prefs.clone(), features.clone());
            assert!(FuseboxPromo::is_enabled(&prefs, &features));
            session_card.on_show(Some(&prefs), None);
        }

        // Once max impressions are hit, it should no longer be enabled.
        assert!(!FuseboxPromo::is_enabled(&prefs, &features));
    }

    #[test]
    fn is_enabled_returns_false_after_interaction() {
        let prefs = make_profile_prefs(FuseboxPromo::register_profile_prefs);
        let features = enabled_tour_features();
        assert!(FuseboxPromo::is_enabled(&prefs, &features));
        let mut card = FuseboxPromo::new(prefs.clone(), features.clone());
        card.on_interact(Some(&prefs), None);
        assert!(!FuseboxPromo::is_enabled(&prefs, &features));
    }

    #[test]
    fn multiple_on_show_calls_in_one_session_count_once() {
        let prefs = make_profile_prefs(FuseboxPromo::register_profile_prefs);
        let features = enabled_tour_features();
        let mut first_session_card = FuseboxPromo::new(prefs.clone(), features.clone());
        for _ in 0..SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS + 1 {
            first_session_card.on_show(Some(&prefs), None);
        }
        assert!(FuseboxPromo::is_enabled(&prefs, &features));

        // Showing the card in the remaining sessions should hit the max limit on
        // the exact final session, proving the first session recorded only 1
        // impression.
        for _ in 1..SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS {
            assert!(FuseboxPromo::is_enabled(&prefs, &features));
            let mut session_card = FuseboxPromo::new(prefs.clone(), features.clone());
            session_card.on_show(Some(&prefs), None);
        }
        assert!(!FuseboxPromo::is_enabled(&prefs, &features));
    }

    #[test]
    fn compute_card_result_returns_not_shown_when_signal_missing() {
        let prefs = make_profile_prefs(FuseboxPromo::register_profile_prefs);
        let card = FuseboxPromo::new(prefs, enabled_tour_features());
        let values = [0.0, 0.0, 0.0, 0.0, 1.0];
        for missing_signal in sorted_keys() {
            // The card's signal map without the entry of `missing_signal`.
            let mut card_signals = BTreeMap::new();
            for (index, key) in sorted_keys().into_iter().enumerate() {
                if key != missing_signal {
                    card_signals.insert(key.to_owned(), index);
                }
            }
            let mut signal_map: CardSignalMap = BTreeMap::new();
            signal_map.insert(FUSEBOX_PROMO.to_owned(), card_signals);
            let all_signals = AllCardSignals::new(signal_map, values.to_vec());
            let card_signal = CardSelectionSignals::new(&all_signals, FUSEBOX_PROMO);
            let result = card.compute_card_result(&card_signal);
            assert_eq!(EphemeralHomeModuleRank::NotShown, result.position);
        }
    }

    #[test]
    fn force_show_overrides_checks() {
        // Force-show the card while the guided tour flag is disabled.
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features.set_param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM,
            FUSEBOX_PROMO,
        );

        // Set the interaction suppression pref that would normally hide the card.
        let prefs = make_profile_prefs(FuseboxPromo::register_profile_prefs);
        let mut card = FuseboxPromo::new(prefs.clone(), features.clone());
        card.on_interact(Some(&prefs), None);
        assert!(FuseboxPromo::is_enabled(&prefs, &features));

        // Pass ineligible signals: cooldowns active, a non-conventional query and
        // an attachment submitted, and Fusebox ineligible.
        let all_signals = create_all_card_signals(&mut card, &[1.0, 1.0, 1.0, 1.0, 0.0]);
        let card_signal = CardSelectionSignals::new(&all_signals, FUSEBOX_PROMO);
        let result = card.compute_card_result(&card_signal);
        // The C++ test expects `kLast` because it runs on Android, where a forced
        // card is placed last. This port places a forced card on top, as the
        // non-Android branch of `get_forced_ephemeral_module_show_result` does.
        assert_eq!(EphemeralHomeModuleRank::Top, result.position);
        assert_eq!(Some(FUSEBOX_PROMO), result.result_label.as_deref());
    }

    #[test]
    fn force_hide_overrides_checks() {
        // Force-hide the card while keeping the guided tour flag enabled.
        let mut features = enabled_tour_features();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features.set_param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_HIDE_CARD_PARAM,
            FUSEBOX_PROMO,
        );

        let prefs = make_profile_prefs(FuseboxPromo::register_profile_prefs);
        assert!(!FuseboxPromo::is_enabled(&prefs, &features));

        // Pass otherwise-eligible signals and verify the card is still hidden.
        let mut card = FuseboxPromo::new(prefs, features);
        let all_signals = create_all_card_signals(&mut card, &[0.0, 0.0, 0.0, 0.0, 1.0]);
        let card_signal = CardSelectionSignals::new(&all_signals, FUSEBOX_PROMO);
        let result = card.compute_card_result(&card_signal);
        assert_eq!(EphemeralHomeModuleRank::NotShown, result.position);
        assert_eq!(Some(FUSEBOX_PROMO), result.result_label.as_deref());
    }
}
