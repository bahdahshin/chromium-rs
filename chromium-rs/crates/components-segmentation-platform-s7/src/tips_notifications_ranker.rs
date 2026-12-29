// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/tips_notifications_ranker.h`
//! and `tips_notifications_ranker.cc`.
//!
//! C++ reads the feature flags as globals in `Get()`. Here the ranker holds a
//! [`FeatureList`], which [`TipsNotificationsRanker::get_config`] takes, so
//! the flags are read from that list.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::features;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    FeaturePair, LabelPair, MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    BOTTOM_OMNIBOX, BOTTOM_OMNIBOX_STATUS, BOTTOM_OMNIBOX_TIP_SHOWN, BOTTOM_OMNIBOX_USAGE,
    CREATE_TAB_GROUPS, CREATE_TAB_GROUPS_TIP_SHOWN, CUSTOMIZE_MVT, CUSTOMIZE_MVT_TIP_SHOWN,
    ENHANCED_SAFE_BROWSING, ENHANCED_SAFE_BROWSING_STATUS, ENHANCED_SAFE_BROWSING_TIP_SHOWN,
    GOOGLE_LENS, GOOGLE_LENS_TIP_SHOWN, PASSWORD_AUTOFILL, PASSWORD_AUTOFILL_TIP_SHOWN,
    QUICK_DELETE, QUICK_DELETE_TIP_SHOWN, QUICK_DELETE_USAGE, RECENT_TABS, RECENT_TABS_TIP_SHOWN,
    SIGNIN, SIGNIN_TIP_SHOWN, TIPS_IS_USER_SIGNED_IN, TIPS_NOTIFICATIONS_RANKER_KEY,
    TIPS_NOTIFICATIONS_RANKER_UMA_NAME,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};
use components_segmentation_platform_s2::public::features::{
    ANDROID_TIPS_NOTIFICATIONS, ECOSYSTEM_LOCK_IN, ENABLE_CREATE_TAB_GROUPS_TIP,
    ENABLE_CUSTOMIZE_MVT_TIP, ENABLE_PASSWORD_AUTOFILL_TIP, ENABLE_RECENT_TABS_TIP,
    ENABLE_SIGNIN_TIP, UTILITY_AND_ORGANIZATION,
};

/// Default parameters for the TipsNotificationsRanker model.
const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_TIPS_NOTIFICATIONS_RANKER;
/// Update the model to include the recent tabs feature.
const MODEL_VERSION: i64 = 9;
/// Store 28 buckets of input data (28 days).
const SIGNAL_STORAGE_LENGTH: i32 = 28;
/// Wait until there is 0 days of data.
const MIN_SIGNAL_COLLECTION_LENGTH: i32 = 0;

/// `TipsNotificationsRanker::Label`, the tips. The value is the index in the
/// output of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Label {
    /// `kEnhancedSafeBrowsingTipIdx`.
    EnhancedSafeBrowsingTip,
    /// `kQuickDeleteTipIdx`.
    QuickDeleteTip,
    /// `kGoogleLensTipIdx`.
    GoogleLensTip,
    /// `kBottomOmniboxTipIdx`.
    BottomOmniboxTip,
    /// `kPasswordAutofillTipIdx`.
    PasswordAutofillTip,
    /// `kSigninTipIdx`.
    SigninTip,
    /// `kCreateTabGroupsTipIdx`.
    CreateTabGroupsTip,
    /// `kCustomizeMVTTipIdx`.
    CustomizeMvtTip,
    /// `kRecentTabsTipIdx`.
    RecentTabsTip,
}

/// `TipsNotificationsRanker::kLabelCount`: the number of tips.
pub const LABEL_COUNT: usize = 9;

/// `TipsNotificationsRanker::Feature`: the index of each input of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Feature {
    /// `kEnhancedSafeBrowsingUseCountIdx`.
    EnhancedSafeBrowsingUseCount,
    /// `kQuickDeleteMagicStackShownCountIdx`.
    QuickDeleteMagicStackShownCount,
    /// `kGoogleLensNewTabPageUseCountIdx`.
    GoogleLensNewTabPageUseCount,
    /// `kGoogleLensMobileOmniboxUseCountIdx`.
    GoogleLensMobileOmniboxUseCount,
    /// `kGoogleLensTasksSurfaceUseCountIdx`.
    GoogleLensTasksSurfaceUseCount,
    /// `kGoogleLensTipsNotificationsUseCountIdx`.
    GoogleLensTipsNotificationsUseCount,
    /// `kEnhancedSafeBrowsingIsEnabledIdx`.
    EnhancedSafeBrowsingIsEnabled,
    /// `kQuickDeleteWasEverUsedIdx`.
    QuickDeleteWasEverUsed,
    /// `kBottomOmniboxIsEnabledIdx`.
    BottomOmniboxIsEnabled,
    /// `kBottomOmniboxWasEverUsedIdx`.
    BottomOmniboxWasEverUsed,
    /// `kAllFeatureTipsShownCountIdx`.
    AllFeatureTipsShownCount,
    /// `kEnhancedSafeBrowsingTipShownIdx`.
    EnhancedSafeBrowsingTipShown,
    /// `kQuickDeleteTipShownIdx`.
    QuickDeleteTipShown,
    /// `kGoogleLensTipShownIdx`.
    GoogleLensTipShown,
    /// `kBottomOmniboxTipShownIdx`.
    BottomOmniboxTipShown,
    /// `kPasswordAutofillAccountPasswordsCountIdx`.
    PasswordAutofillAccountPasswordsCount,
    /// `kPasswordAutofillLocalPasswordsCountIdx`.
    PasswordAutofillLocalPasswordsCount,
    /// `kIsUserSignedInIdx`.
    IsUserSignedIn,
    /// `kSigninMagicStackShownCountIdx`.
    SigninMagicStackShownCount,
    /// `kTabGroupsCreatedCountIdx`.
    TabGroupsCreatedCount,
    /// `kNTPShownCountIdx`.
    NtpShownCount,
    /// `kMVTPinnedCountIdx`.
    MvtPinnedCount,
    /// `kRecentTabsUsedCountIdx`.
    RecentTabsUsedCount,
    /// `kPasswordAutofillTipShownIdx`.
    PasswordAutofillTipShown,
    /// `kSigninTipShownIdx`.
    SigninTipShown,
    /// `kCreateTabGroupsTipShownIdx`.
    CreateTabGroupsTipShown,
    /// `kCustomizeMVTTipShownIdx`.
    CustomizeMvtTipShown,
    /// `kRecentTabsTipShownIdx`.
    RecentTabsTipShown,
}

/// `TipsNotificationsRanker::kFeatureCount`: the number of inputs of the model.
pub const FEATURE_COUNT: usize = 28;

/// Labels for the classification output.
const TIPS_NOTIFICATIONS_LABELS: &[LabelPair<Label>] = &[
    (Label::EnhancedSafeBrowsingTip, ENHANCED_SAFE_BROWSING),
    (Label::QuickDeleteTip, QUICK_DELETE),
    (Label::GoogleLensTip, GOOGLE_LENS),
    (Label::BottomOmniboxTip, BOTTOM_OMNIBOX),
    (Label::PasswordAutofillTip, PASSWORD_AUTOFILL),
    (Label::SigninTip, SIGNIN),
    (Label::CreateTabGroupsTip, CREATE_TAB_GROUPS),
    (Label::CustomizeMvtTip, CUSTOMIZE_MVT),
    (Label::RecentTabsTip, RECENT_TABS),
];

/// Enum values for histograms.
const ENUM_VALUE_FOR_QUICK_DELETE_MAGIC_STACK_IMPRESSION: [i32; 1] = [9];
const ENUM_VALUE_FOR_ALL_TIPS_NOTIFICATIONS_SHOWN_COUNT: [i32; 1] = [3];
const ENUM_VALUE_FOR_SIGNIN_MAGIC_STACK_IMPRESSION: [i32; 1] = [15];
const ENUM_VALUE_FOR_TAB_GROUPS_CREATED_COUNT: [i32; 1] = [1];

/// The features, in the order of [`Feature`].
const TIPS_NOTIFICATIONS_RANKER_FEATURES: &[FeaturePair<Feature>] = &[
    // V1 Tips: ESB, Quick Delete, Google Lens, Bottom Omnibox
    (
        Feature::EnhancedSafeBrowsingUseCount,
        features::user_action("SafeBrowsing.Settings.EnhancedProtectionClicked", 28),
    ),
    (
        Feature::QuickDeleteMagicStackShownCount,
        features::uma_enum(
            "MagicStack.Clank.NewTabPage.Module.TopImpressionV2",
            28,
            &ENUM_VALUE_FOR_QUICK_DELETE_MAGIC_STACK_IMPRESSION,
        ),
    ),
    (
        Feature::GoogleLensNewTabPageUseCount,
        features::user_action("NewTabPage.SearchBox.Lens", 28),
    ),
    (
        Feature::GoogleLensMobileOmniboxUseCount,
        features::user_action("MobileOmniboxLens", 28),
    ),
    (
        Feature::GoogleLensTasksSurfaceUseCount,
        features::user_action("TasksSurface.FakeBox.Lens", 28),
    ),
    (
        Feature::GoogleLensTipsNotificationsUseCount,
        features::user_action("Notifications.Tips.Lens", 28),
    ),
    (
        Feature::EnhancedSafeBrowsingIsEnabled,
        features::input_context(ENHANCED_SAFE_BROWSING_STATUS),
    ),
    (
        Feature::QuickDeleteWasEverUsed,
        features::input_context(QUICK_DELETE_USAGE),
    ),
    (
        Feature::BottomOmniboxIsEnabled,
        features::input_context(BOTTOM_OMNIBOX_STATUS),
    ),
    (
        Feature::BottomOmniboxWasEverUsed,
        features::input_context(BOTTOM_OMNIBOX_USAGE),
    ),
    (
        Feature::AllFeatureTipsShownCount,
        features::uma_enum(
            "Notifications.Scheduler.NotificationLifeCycleEvent.Tips",
            7,
            &ENUM_VALUE_FOR_ALL_TIPS_NOTIFICATIONS_SHOWN_COUNT,
        ),
    ),
    (
        Feature::EnhancedSafeBrowsingTipShown,
        features::input_context(ENHANCED_SAFE_BROWSING_TIP_SHOWN),
    ),
    (
        Feature::QuickDeleteTipShown,
        features::input_context(QUICK_DELETE_TIP_SHOWN),
    ),
    (
        Feature::GoogleLensTipShown,
        features::input_context(GOOGLE_LENS_TIP_SHOWN),
    ),
    (
        Feature::BottomOmniboxTipShown,
        features::input_context(BOTTOM_OMNIBOX_TIP_SHOWN),
    ),
    // V2 Tips: PW Autofill, Signin, Tab Groups, Customize MVT, Recent Tabs
    // Check that both the synced account and local passwords count have an
    // aggregate sum of 0 during the specified window across all instances.
    (
        Feature::PasswordAutofillAccountPasswordsCount,
        features::uma_sum(
            "PasswordManager.AccountStore.TotalAccountsHiRes3.ByType.Overall",
            28,
        ),
    ),
    (
        Feature::PasswordAutofillLocalPasswordsCount,
        features::uma_sum(
            "PasswordManager.ProfileStore.TotalAccountsHiRes3.ByType.Overall",
            28,
        ),
    ),
    (
        Feature::IsUserSignedIn,
        features::input_context(TIPS_IS_USER_SIGNED_IN),
    ),
    (
        Feature::SigninMagicStackShownCount,
        features::uma_enum(
            "MagicStack.Clank.NewTabPage.Module.TopImpressionV2",
            28,
            &ENUM_VALUE_FOR_SIGNIN_MAGIC_STACK_IMPRESSION,
        ),
    ),
    (
        Feature::TabGroupsCreatedCount,
        features::uma_enum(
            "TabGroups.Sync.TabGroup.Created.GroupCreateOrigin",
            28,
            &ENUM_VALUE_FOR_TAB_GROUPS_CREATED_COUNT,
        ),
    ),
    (
        Feature::NtpShownCount,
        features::user_action("MobileNTPShown", 7),
    ),
    (
        Feature::MvtPinnedCount,
        features::user_action("Suggestions.ContextMenu.PinItem", 28),
    ),
    (
        Feature::RecentTabsUsedCount,
        features::user_action("MobileMenuRecentTabs", 28),
    ),
    (
        Feature::PasswordAutofillTipShown,
        features::input_context(PASSWORD_AUTOFILL_TIP_SHOWN),
    ),
    (
        Feature::SigninTipShown,
        features::input_context(SIGNIN_TIP_SHOWN),
    ),
    (
        Feature::CreateTabGroupsTipShown,
        features::input_context(CREATE_TAB_GROUPS_TIP_SHOWN),
    ),
    (
        Feature::CustomizeMvtTipShown,
        features::input_context(CUSTOMIZE_MVT_TIP_SHOWN),
    ),
    (
        Feature::RecentTabsTipShown,
        features::input_context(RECENT_TABS_TIP_SHOWN),
    ),
];

/// `GetTipsPriorityRankingList`: the tips in the order of the priority, the
/// highest first. Reads the feature parameters from `features`.
fn get_tips_priority_ranking_list(features: &FeatureList) -> Vec<Label> {
    let mut tips_list = Vec::new();
    // Define the priority ranking based on the feature param.
    // First in the list represents highest priority and last is lowest.
    if ECOSYSTEM_LOCK_IN.get(features) {
        if ENABLE_SIGNIN_TIP.get(features) {
            tips_list.push(Label::SigninTip);
        }
        if ENABLE_PASSWORD_AUTOFILL_TIP.get(features) {
            tips_list.push(Label::PasswordAutofillTip);
        }
        if ENABLE_RECENT_TABS_TIP.get(features) {
            tips_list.push(Label::RecentTabsTip);
        }
        if ENABLE_CUSTOMIZE_MVT_TIP.get(features) {
            tips_list.push(Label::CustomizeMvtTip);
        }
        if ENABLE_CREATE_TAB_GROUPS_TIP.get(features) {
            tips_list.push(Label::CreateTabGroupsTip);
        }
    } else if UTILITY_AND_ORGANIZATION.get(features) {
        if ENABLE_RECENT_TABS_TIP.get(features) {
            tips_list.push(Label::RecentTabsTip);
        }
        if ENABLE_CUSTOMIZE_MVT_TIP.get(features) {
            tips_list.push(Label::CustomizeMvtTip);
        }
        if ENABLE_CREATE_TAB_GROUPS_TIP.get(features) {
            tips_list.push(Label::CreateTabGroupsTip);
        }
        if ENABLE_SIGNIN_TIP.get(features) {
            tips_list.push(Label::SigninTip);
        }
        if ENABLE_PASSWORD_AUTOFILL_TIP.get(features) {
            tips_list.push(Label::PasswordAutofillTip);
        }
    }

    // V1 tips are always ranked by the launched "essential" prioritization and
    // appended after any V2 tips.
    tips_list.push(Label::QuickDeleteTip);
    tips_list.push(Label::BottomOmniboxTip);
    tips_list.push(Label::EnhancedSafeBrowsingTip);
    tips_list.push(Label::GoogleLensTip);
    tips_list
}

/// `IsEnhancedSafeBrowsingTipEligible`.
fn is_enhanced_safe_browsing_tip_eligible(is_enabled: f32, use_count: f32, tip_shown: f32) -> bool {
    is_enabled == 0.0 && use_count == 0.0 && tip_shown == 0.0
}

/// `IsQuickDeleteTipEligible`.
fn is_quick_delete_tip_eligible(
    was_ever_used: f32,
    magic_stack_shown_count: f32,
    tip_shown: f32,
) -> bool {
    was_ever_used == 0.0 && magic_stack_shown_count == 0.0 && tip_shown == 0.0
}

/// `IsGoogleLensTipEligible`.
fn is_google_lens_tip_eligible(
    ntp_use_count: f32,
    omnibox_use_count: f32,
    tasks_surface_use_count: f32,
    tips_notifications_use_count: f32,
    tip_shown: f32,
) -> bool {
    ntp_use_count == 0.0
        && omnibox_use_count == 0.0
        && tasks_surface_use_count == 0.0
        && tips_notifications_use_count == 0.0
        && tip_shown == 0.0
}

/// `IsBottomOmniboxTipEligible`.
fn is_bottom_omnibox_tip_eligible(is_enabled: f32, was_ever_used: f32, tip_shown: f32) -> bool {
    is_enabled == 0.0 && was_ever_used == 0.0 && tip_shown == 0.0
}

/// `IsPasswordAutofillTipEligible`.
fn is_password_autofill_tip_eligible(
    account_passwords_count: f32,
    local_passwords_count: f32,
    tip_shown: f32,
) -> bool {
    account_passwords_count == 0.0 && local_passwords_count == 0.0 && tip_shown == 0.0
}

/// `IsSigninTipEligible`.
fn is_signin_tip_eligible(
    is_user_signed_in: f32,
    magic_stack_shown_count: f32,
    tip_shown: f32,
) -> bool {
    is_user_signed_in == 0.0 && magic_stack_shown_count == 0.0 && tip_shown == 0.0
}

/// `IsCreateTabGroupsTipEligible`.
fn is_create_tab_groups_tip_eligible(tab_groups_created_count: f32, tip_shown: f32) -> bool {
    tab_groups_created_count == 0.0 && tip_shown == 0.0
}

/// `IsCustomizeMVTTipEligible`.
fn is_customize_mvt_tip_eligible(
    ntp_shown_count: f32,
    mvt_pinned_count: f32,
    tip_shown: f32,
) -> bool {
    ntp_shown_count > 5.0 && mvt_pinned_count == 0.0 && tip_shown == 0.0
}

/// `IsRecentTabsTipEligible`.
fn is_recent_tabs_tip_eligible(recent_tabs_used_count: f32, tip_shown: f32) -> bool {
    recent_tabs_used_count == 0.0 && tip_shown == 0.0
}

/// `TipsNotificationsRanker`: predicts which tip to show.
#[derive(Debug, Default)]
pub struct TipsNotificationsRanker {
    /// The feature flags and parameters that the ranker reads in C++ through
    /// the globals `features::k...Get()`.
    features: FeatureList,
}

impl TipsNotificationsRanker {
    /// `TipsNotificationsRanker::TipsNotificationsRanker`, with the default
    /// feature parameters.
    pub fn new() -> Self {
        Self::with_features(FeatureList::default())
    }

    /// A ranker that reads its feature parameters from `features`.
    pub fn with_features(features: FeatureList) -> Self {
        TipsNotificationsRanker { features }
    }

    /// `TipsNotificationsRanker::GetConfig`: the config, or `None` when the
    /// feature flag is off. The flags are read from `features`.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&ANDROID_TIPS_NOTIFICATIONS) {
            return None;
        }
        let mut config = Config {
            segmentation_key: TIPS_NOTIFICATIONS_RANKER_KEY.to_string(),
            segmentation_uma_name: TIPS_NOTIFICATIONS_RANKER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            SEGMENT_ID,
            Some(Box::new(TipsNotificationsRanker::with_features(
                features.clone(),
            ))),
        );
        config.auto_execute_and_cache = false;
        Some(Box::new(config))
    }
}

/// `TipsNotificationsRanker::ExecuteModelWithInput`: whether the tip `tip` is
/// eligible, from the inputs.
fn tip_is_eligible(tip: Label, input: &impl Fn(Feature) -> f32) -> bool {
    match tip {
        Label::EnhancedSafeBrowsingTip => is_enhanced_safe_browsing_tip_eligible(
            input(Feature::EnhancedSafeBrowsingIsEnabled),
            input(Feature::EnhancedSafeBrowsingUseCount),
            input(Feature::EnhancedSafeBrowsingTipShown),
        ),
        Label::QuickDeleteTip => is_quick_delete_tip_eligible(
            input(Feature::QuickDeleteWasEverUsed),
            input(Feature::QuickDeleteMagicStackShownCount),
            input(Feature::QuickDeleteTipShown),
        ),
        Label::GoogleLensTip => is_google_lens_tip_eligible(
            input(Feature::GoogleLensNewTabPageUseCount),
            input(Feature::GoogleLensMobileOmniboxUseCount),
            input(Feature::GoogleLensTasksSurfaceUseCount),
            input(Feature::GoogleLensTipsNotificationsUseCount),
            input(Feature::GoogleLensTipShown),
        ),
        Label::BottomOmniboxTip => is_bottom_omnibox_tip_eligible(
            input(Feature::BottomOmniboxIsEnabled),
            input(Feature::BottomOmniboxWasEverUsed),
            input(Feature::BottomOmniboxTipShown),
        ),
        Label::PasswordAutofillTip => is_password_autofill_tip_eligible(
            input(Feature::PasswordAutofillAccountPasswordsCount),
            input(Feature::PasswordAutofillLocalPasswordsCount),
            input(Feature::PasswordAutofillTipShown),
        ),
        Label::SigninTip => is_signin_tip_eligible(
            input(Feature::IsUserSignedIn),
            input(Feature::SigninMagicStackShownCount),
            input(Feature::SigninTipShown),
        ),
        Label::CreateTabGroupsTip => is_create_tab_groups_tip_eligible(
            input(Feature::TabGroupsCreatedCount),
            input(Feature::CreateTabGroupsTipShown),
        ),
        Label::CustomizeMvtTip => is_customize_mvt_tip_eligible(
            input(Feature::NtpShownCount),
            input(Feature::MvtPinnedCount),
            input(Feature::CustomizeMvtTipShown),
        ),
        Label::RecentTabsTip => is_recent_tabs_tip_eligible(
            input(Feature::RecentTabsUsedCount),
            input(Feature::RecentTabsTipShown),
        ),
    }
}

impl ModelProvider for TipsNotificationsRanker {
    fn segment_id(&self) -> SegmentId {
        SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        // Invalid inputs.
        if inputs.len() != FEATURE_COUNT {
            task_runner.post(move || callback(&None));
            return;
        }
        // The length is checked above, so every feature index is in range.
        let input = |feature: Feature| inputs[feature as usize];

        let mut response = vec![0.0_f32; LABEL_COUNT];
        // Counts refer to the L28 days and bools are represented through 0 or 1.

        // Only choose an eligible tip if none have been shown for the last 7 days.
        if input(Feature::AllFeatureTipsShownCount) == 0.0 {
            // Cycle through the priority list and mark the highest ranked eligible tip
            // to show if it exists and then early exit.
            for tip in get_tips_priority_ranking_list(&self.features) {
                if tip_is_eligible(tip, &input) {
                    response[tip as usize] = 1.0;
                    break;
                }
            }
        }

        task_runner.post(move || callback(&Some(response)));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for TipsNotificationsRanker {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata {
            upload_tensors: Some(false),
            ..SegmentationModelMetadata::default()
        };
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                MIN_SIGNAL_COLLECTION_LENGTH,
                SIGNAL_STORAGE_LENGTH,
            );

            // Set output config.
            writer.add_output_config_for_multi_class_classifier_from_label_set(
                TIPS_NOTIFICATIONS_LABELS,
                Some(0.5),
            );

            // Set UMA features and custom inputs.
            writer.add_feature_set::<Feature>(TIPS_NOTIFICATIONS_RANKER_FEATURES);
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{execute, expect_valid_metadata, fetch, winning_labels};
    use components_segmentation_platform_s2::public::features::ANDROID_TIPS_NOTIFICATIONS_V2;

    /// The labels of the tips that the model gives for `inputs`, from the
    /// output config of the model. `ExpectClassifierResults` does the same.
    fn labels_for(ranker: &TipsNotificationsRanker, inputs: &[f32]) -> Vec<String> {
        let (_, metadata, _) = fetch(ranker);
        let metadata = metadata.unwrap_or_default();
        match execute(ranker, inputs) {
            Some(response) => winning_labels(&metadata, &response),
            None => panic!("the model gave no result for a valid input"),
        }
    }

    /// The feature list of the V2 flag, with one parameter set to "true".
    fn v2_features(param: &str) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&ANDROID_TIPS_NOTIFICATIONS_V2, true);
        features.set_param(&ANDROID_TIPS_NOTIFICATIONS_V2, param, "true");
        features
    }

    #[test]
    fn init_and_fetch_model() {
        let ranker = TipsNotificationsRanker::new();
        let (segment, metadata, version) = fetch(&ranker);
        assert_eq!(segment, SEGMENT_ID);
        assert_eq!(version, 9);
        let metadata = metadata.unwrap_or_default();
        expect_valid_metadata(&metadata);
        assert_eq!(metadata.upload_tensors, Some(false));
        assert_eq!(metadata.signal_storage_length, Some(28));
        assert_eq!(metadata.min_signal_collection_length, Some(0));
        assert_eq!(metadata.input_features.len(), FEATURE_COUNT);
        assert_eq!(TIPS_NOTIFICATIONS_RANKER_FEATURES.len(), FEATURE_COUNT);
    }

    #[test]
    fn execute_model_with_input_no_result() {
        let ranker = TipsNotificationsRanker::new();
        assert_eq!(execute(&ranker, &[]), None);
        let input = vec![1.0_f32; FEATURE_COUNT];
        assert_eq!(labels_for(&ranker, &input), Vec::<&str>::new());
    }

    #[test]
    fn execute_model_with_input() {
        let ranker = TipsNotificationsRanker::new();
        assert_eq!(execute(&ranker, &[]), None);

        // Test QuickDelete with all features not being used.
        let input1 = vec![0.0_f32; FEATURE_COUNT];
        assert_eq!(labels_for(&ranker, &input1), vec![QUICK_DELETE]);

        // Test BottomOmnibox with QuickDelete being used.
        let mut input2 = vec![0.0_f32; FEATURE_COUNT];
        input2[Feature::QuickDeleteMagicStackShownCount as usize] = 1.0;
        input2[Feature::QuickDeleteWasEverUsed as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input2), vec![BOTTOM_OMNIBOX]);

        // Test ESB with QuickDelete and BottomOmnibox being used.
        let mut input3 = vec![0.0_f32; FEATURE_COUNT];
        input3[Feature::QuickDeleteMagicStackShownCount as usize] = 1.0;
        input3[Feature::QuickDeleteWasEverUsed as usize] = 1.0;
        input3[Feature::BottomOmniboxIsEnabled as usize] = 1.0;
        input3[Feature::BottomOmniboxWasEverUsed as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input3), vec![ENHANCED_SAFE_BROWSING]);

        // Test GoogleLens with QuickDelete, BottomOmnibox and ESB being used.
        let mut input4 = vec![1.0_f32; FEATURE_COUNT];
        input4[Feature::AllFeatureTipsShownCount as usize] = 0.0;
        input4[Feature::GoogleLensNewTabPageUseCount as usize] = 0.0;
        input4[Feature::GoogleLensMobileOmniboxUseCount as usize] = 0.0;
        input4[Feature::GoogleLensTasksSurfaceUseCount as usize] = 0.0;
        input4[Feature::GoogleLensTipsNotificationsUseCount as usize] = 0.0;
        input4[Feature::GoogleLensTipShown as usize] = 0.0;
        assert_eq!(labels_for(&ranker, &input4), vec![GOOGLE_LENS]);

        // Test AllFeatureTipsShownCount blocks scheduling notifications.
        let mut input5 = vec![0.0_f32; FEATURE_COUNT];
        input5[Feature::AllFeatureTipsShownCount as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input5), Vec::<&str>::new());

        // Test TipShown blocks scheduling Quick Delete as first eligible.
        let mut input6 = vec![0.0_f32; FEATURE_COUNT];
        input6[Feature::QuickDeleteTipShown as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input6), vec![BOTTOM_OMNIBOX]);
    }

    #[test]
    fn execute_model_with_input_for_v2_ecosystem_lock_in() {
        let ranker = TipsNotificationsRanker::with_features(v2_features("ecosystem_lock_in"));
        assert_eq!(execute(&ranker, &[]), None);

        // Test Signin with all features not being used.
        let input1 = vec![0.0_f32; FEATURE_COUNT];
        assert_eq!(labels_for(&ranker, &input1), vec![SIGNIN]);

        let signed_in = |input: &mut Vec<f32>| {
            input[Feature::IsUserSignedIn as usize] = 1.0;
            input[Feature::SigninMagicStackShownCount as usize] = 1.0;
        };
        let used_recent_tabs = |input: &mut Vec<f32>| {
            input[Feature::RecentTabsUsedCount as usize] = 1.0;
            input[Feature::NtpShownCount as usize] = 6.0;
        };
        let passwords = |input: &mut Vec<f32>| {
            input[Feature::PasswordAutofillAccountPasswordsCount as usize] = 1.0;
            input[Feature::PasswordAutofillLocalPasswordsCount as usize] = 1.0;
        };

        // Test PasswordAutofill with Signin being used.
        let mut input2 = vec![0.0_f32; FEATURE_COUNT];
        signed_in(&mut input2);
        assert_eq!(labels_for(&ranker, &input2), vec![PASSWORD_AUTOFILL]);

        // Test Recent Tabs with Signin and PasswordAutofill being used.
        let mut input3 = vec![0.0_f32; FEATURE_COUNT];
        signed_in(&mut input3);
        passwords(&mut input3);
        assert_eq!(labels_for(&ranker, &input3), vec![RECENT_TABS]);

        // Test Customize MVT with Signin, PasswordAutofill and Recent Tabs
        // being used.
        let mut input4 = vec![0.0_f32; FEATURE_COUNT];
        signed_in(&mut input4);
        passwords(&mut input4);
        used_recent_tabs(&mut input4);
        assert_eq!(labels_for(&ranker, &input4), vec![CUSTOMIZE_MVT]);

        // Test Create Tab Groups with Signin, PasswordAutofill, Recent Tabs
        // and Customize MVT being used.
        let mut input5 = vec![0.0_f32; FEATURE_COUNT];
        signed_in(&mut input5);
        passwords(&mut input5);
        used_recent_tabs(&mut input5);
        input5[Feature::MvtPinnedCount as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input5), vec![CREATE_TAB_GROUPS]);

        // Test QuickDelete from V1 with V2 features being used.
        let mut input6 = vec![0.0_f32; FEATURE_COUNT];
        signed_in(&mut input6);
        passwords(&mut input6);
        used_recent_tabs(&mut input6);
        input6[Feature::MvtPinnedCount as usize] = 1.0;
        input6[Feature::TabGroupsCreatedCount as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input6), vec![QUICK_DELETE]);

        // Test AllFeatureTipsShownCount blocks scheduling notifications.
        let mut input7 = vec![0.0_f32; FEATURE_COUNT];
        input7[Feature::AllFeatureTipsShownCount as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input7), Vec::<&str>::new());

        // Test TipShown blocks scheduling Signin as first eligible.
        let mut input8 = vec![0.0_f32; FEATURE_COUNT];
        input8[Feature::SigninTipShown as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input8), vec![PASSWORD_AUTOFILL]);
    }

    #[test]
    fn execute_model_with_input_for_v2_utility_and_organization() {
        let ranker =
            TipsNotificationsRanker::with_features(v2_features("utility_and_organization"));
        assert_eq!(execute(&ranker, &[]), None);

        // Test Recent Tabs with all features not being used.
        let input1 = vec![0.0_f32; FEATURE_COUNT];
        assert_eq!(labels_for(&ranker, &input1), vec![RECENT_TABS]);

        // Test Customize MVT with Recent Tabs being used.
        let mut input2 = vec![0.0_f32; FEATURE_COUNT];
        input2[Feature::RecentTabsUsedCount as usize] = 1.0;
        input2[Feature::NtpShownCount as usize] = 6.0;
        assert_eq!(labels_for(&ranker, &input2), vec![CUSTOMIZE_MVT]);

        // Test Create Tab Groups with Recent Tabs and Customize MVT being used.
        let mut input3 = vec![0.0_f32; FEATURE_COUNT];
        input3[Feature::RecentTabsUsedCount as usize] = 1.0;
        input3[Feature::NtpShownCount as usize] = 6.0;
        input3[Feature::MvtPinnedCount as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input3), vec![CREATE_TAB_GROUPS]);

        // Test Signin with Recent Tabs, Customize MVT and Create Tab Groups
        // being used.
        let mut input4 = vec![0.0_f32; FEATURE_COUNT];
        input4[Feature::RecentTabsUsedCount as usize] = 1.0;
        input4[Feature::NtpShownCount as usize] = 6.0;
        input4[Feature::MvtPinnedCount as usize] = 1.0;
        input4[Feature::TabGroupsCreatedCount as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input4), vec![SIGNIN]);

        // Test PasswordAutofill with Recent Tabs, Customize MVT, Create Tab
        // Groups and Signin being used.
        let mut input5 = vec![0.0_f32; FEATURE_COUNT];
        input5[Feature::RecentTabsUsedCount as usize] = 1.0;
        input5[Feature::NtpShownCount as usize] = 6.0;
        input5[Feature::MvtPinnedCount as usize] = 1.0;
        input5[Feature::TabGroupsCreatedCount as usize] = 1.0;
        input5[Feature::IsUserSignedIn as usize] = 1.0;
        input5[Feature::SigninMagicStackShownCount as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input5), vec![PASSWORD_AUTOFILL]);

        // Test QuickDelete from V1 with V2 features being used.
        let mut input6 = vec![0.0_f32; FEATURE_COUNT];
        input6[Feature::RecentTabsUsedCount as usize] = 1.0;
        input6[Feature::NtpShownCount as usize] = 6.0;
        input6[Feature::MvtPinnedCount as usize] = 1.0;
        input6[Feature::TabGroupsCreatedCount as usize] = 1.0;
        input6[Feature::IsUserSignedIn as usize] = 1.0;
        input6[Feature::SigninMagicStackShownCount as usize] = 1.0;
        input6[Feature::PasswordAutofillAccountPasswordsCount as usize] = 1.0;
        input6[Feature::PasswordAutofillLocalPasswordsCount as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input6), vec![QUICK_DELETE]);

        // Test AllFeatureTipsShownCount blocks scheduling notifications.
        let mut input7 = vec![0.0_f32; FEATURE_COUNT];
        input7[Feature::AllFeatureTipsShownCount as usize] = 1.0;
        assert_eq!(labels_for(&ranker, &input7), Vec::<&str>::new());

        // Test TipShown blocks scheduling Recent Tabs as first eligible.
        let mut input8 = vec![0.0_f32; FEATURE_COUNT];
        input8[Feature::RecentTabsTipShown as usize] = 1.0;
        input8[Feature::NtpShownCount as usize] = 6.0;
        assert_eq!(labels_for(&ranker, &input8), vec![CUSTOMIZE_MVT]);
    }

    #[test]
    fn get_config_follows_the_feature_flag() {
        // The flag is enabled by default in C++.
        let mut features = FeatureList::default();
        let config = TipsNotificationsRanker::get_config(&features);
        let config = config.unwrap_or_default();
        assert!(!config.auto_execute_and_cache);
        assert_eq!(config.segmentation_key, TIPS_NOTIFICATIONS_RANKER_KEY);
        assert_eq!(
            config.segmentation_uma_name,
            TIPS_NOTIFICATIONS_RANKER_UMA_NAME
        );

        features.set_enabled(&ANDROID_TIPS_NOTIFICATIONS, false);
        assert!(TipsNotificationsRanker::get_config(&features).is_none());
    }
}
