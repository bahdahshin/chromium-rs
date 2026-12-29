// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/feature_registry/feature_keys.h`
//! and `feature_keys.cc`.
//!
//! The C++ `kName` enumerators are `Name` here. An enumerator keeps the number
//! of its `proto::ModelExecutionFeature`, so `as i32` gives the C++ value.

use chromium_proto::components::optimization_guide::proto::model_execution::ModelExecutionFeature;
use std::fmt;

/// `ModelBasedCapabilityKey`: a feature that runs on a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ModelBasedCapabilityKey {
    Compose = 1,
    WallpaperSearch = 3,
    Test = 4,
    FormsClassifications = 20,
    BlingPrototyping = 13,
    PasswordChangeSubmission = 14,
    EnhancedCalendar = 23,
    ZeroStateSuggestions = 24,
    WalletablePassExtraction = 28,
    AmountExtraction = 27,
    IosSmartTabGrouping = 30,
    ScamDetection = 15,
    Skills = 31,
    GeminiAntiscamProtection = 32,
    ContentAnnotation = 34,
    Finds = 35,
    AnnotationReducerOnePResolver = 36,
    AnnotationReducerQueryClassifier = 37,
    ContextualCueing = 38,
    UpdaterChat = 40,
    CardRecommendations = 42,
    ContextHub = 45,
    ReadAloudGenerateText = 44,
    ReadAloudSynthesize = 43,
    SmartSelectionSuggestions = 47,
    Ttc = 46,
    QuickAnswers = 48,
    RecordReplay = 49,
}

impl ModelBasedCapabilityKey {
    /// The name of the key, as `operator<<` writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Compose => "Compose",
            Self::WallpaperSearch => "WallpaperSearch",
            Self::Test => "Test",
            Self::FormsClassifications => "FormsClassifications",
            Self::BlingPrototyping => "BlingPrototyping",
            Self::PasswordChangeSubmission => "PasswordChangeSubmission",
            Self::EnhancedCalendar => "EnhancedCalendar",
            Self::ZeroStateSuggestions => "ZeroStateSuggestions",
            Self::WalletablePassExtraction => "WalletablePassExtraction",
            Self::AmountExtraction => "AmountExtraction",
            Self::IosSmartTabGrouping => "IosSmartTabGrouping",
            Self::ScamDetection => "ScamDetection",
            Self::Skills => "Skills",
            Self::GeminiAntiscamProtection => "GeminiAntiscamProtection",
            Self::ContentAnnotation => "ContentAnnotation",
            Self::Finds => "Finds",
            Self::AnnotationReducerOnePResolver => "AnnotationReducerOnePResolver",
            Self::AnnotationReducerQueryClassifier => "AnnotationReducerQueryClassifier",
            Self::ContextualCueing => "ContextualCueing",
            Self::UpdaterChat => "UpdaterChat",
            Self::CardRecommendations => "CardRecommendations",
            Self::ContextHub => "ContextHub",
            Self::ReadAloudGenerateText => "ReadAloudGenerateText",
            Self::ReadAloudSynthesize => "ReadAloudSynthesize",
            Self::SmartSelectionSuggestions => "SmartSelectionSuggestions",
            Self::Ttc => "Ttc",
            Self::QuickAnswers => "QuickAnswers",
            Self::RecordReplay => "RecordReplay",
        }
    }

    /// `ToModelExecutionFeatureProto(ModelBasedCapabilityKey)`.
    pub fn to_model_execution_feature_proto(self) -> ModelExecutionFeature {
        match self {
            Self::Compose => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_COMPOSE,
            Self::WallpaperSearch => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_WALLPAPER_SEARCH
            }
            Self::Test => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_TEST,
            Self::FormsClassifications => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_FORMS_CLASSIFICATIONS
            }
            Self::BlingPrototyping => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_BLING_PROTOTYPING
            }
            Self::PasswordChangeSubmission => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_PASSWORD_CHANGE_SUBMISSION
            }
            Self::EnhancedCalendar => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ENHANCED_CALENDAR
            }
            Self::ZeroStateSuggestions => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ZERO_STATE_SUGGESTIONS
            }
            Self::WalletablePassExtraction => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_WALLETABLE_PASS_EXTRACTION
            }
            Self::AmountExtraction => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_AMOUNT_EXTRACTION
            }
            Self::IosSmartTabGrouping => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_IOS_SMART_TAB_GROUPING
            }
            Self::ScamDetection => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_SCAM_DETECTION,
            Self::Skills => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_SKILLS,
            Self::GeminiAntiscamProtection => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_GEMINI_ANTISCAM_PROTECTION
            }
            Self::ContentAnnotation => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_CONTENT_ANNOTATION
            }
            Self::Finds => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_FINDS,
            Self::AnnotationReducerOnePResolver => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ANNOTATION_REDUCER_ONE_P_RESOLVER
            }
            Self::AnnotationReducerQueryClassifier => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ANNOTATION_REDUCER_QUERY_CLASSIFIER
            }
            Self::ContextualCueing => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_CONTEXTUAL_CUEING
            }
            Self::UpdaterChat => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_UPDATER_CHAT,
            Self::CardRecommendations => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_CARD_RECOMMENDATIONS
            }
            Self::ContextHub => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_CONTEXT_HUB,
            Self::ReadAloudGenerateText => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_READ_ALOUD_GENERATE_TEXT
            }
            Self::ReadAloudSynthesize => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_READ_ALOUD_SYNTHESIZE
            }
            Self::SmartSelectionSuggestions => {
                ModelExecutionFeature::MODEL_EXECUTION_FEATURE_SMART_SELECTION_SUGGESTIONS
            }
            Self::Ttc => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_TTC,
            Self::QuickAnswers => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_QUICK_ANSWERS,
            Self::RecordReplay => ModelExecutionFeature::MODEL_EXECUTION_FEATURE_RECORD_REPLAY,
        }
    }
}

impl fmt::Display for ModelBasedCapabilityKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `UserVisibleFeatureKey`: the features that the user can see and change in
/// the settings. Each one is also a `ModelBasedCapabilityKey`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UserVisibleFeatureKey {
    Compose = 1,
    WallpaperSearch = 3,
    PasswordChangeSubmission = 14,
    Finds = 35,
    ContextualCueing = 38,
}

/// `kAllUserVisibleFeatureKeys`.
pub const ALL_USER_VISIBLE_FEATURE_KEYS: [UserVisibleFeatureKey; 5] = [
    UserVisibleFeatureKey::Compose,
    UserVisibleFeatureKey::WallpaperSearch,
    UserVisibleFeatureKey::PasswordChangeSubmission,
    UserVisibleFeatureKey::Finds,
    UserVisibleFeatureKey::ContextualCueing,
];

/// `ToModelBasedCapabilityKey(UserVisibleFeatureKey)`.
pub fn to_model_based_capability_key(key: UserVisibleFeatureKey) -> ModelBasedCapabilityKey {
    match key {
        UserVisibleFeatureKey::Compose => ModelBasedCapabilityKey::Compose,
        UserVisibleFeatureKey::WallpaperSearch => ModelBasedCapabilityKey::WallpaperSearch,
        UserVisibleFeatureKey::PasswordChangeSubmission => {
            ModelBasedCapabilityKey::PasswordChangeSubmission
        }
        UserVisibleFeatureKey::Finds => ModelBasedCapabilityKey::Finds,
        UserVisibleFeatureKey::ContextualCueing => ModelBasedCapabilityKey::ContextualCueing,
    }
}

/// `ToModelExecutionFeatureProto(UserVisibleFeatureKey)`.
pub fn user_visible_to_model_execution_feature_proto(
    key: UserVisibleFeatureKey,
) -> ModelExecutionFeature {
    to_model_based_capability_key(key).to_model_execution_feature_proto()
}

pub mod prefs {
    //! `optimization_guide::prefs` in the feature keys header.

    use super::{UserVisibleFeatureKey, ALL_USER_VISIBLE_FEATURE_KEYS};
    use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
    use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

    /// `FeatureOptInState`: the value of the setting pref of a feature.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum FeatureOptInState {
        /// User has never changed the opt-in state.
        NotInitialized = 0,
        /// User has explicitly opted-in to the feature.
        Enabled = 1,
        /// User has explicitly opted-out of the feature.
        Disabled = 2,
    }

    /// `GetSettingEnabledPrefName`.
    pub fn get_setting_enabled_pref_name(feature: UserVisibleFeatureKey) -> &'static str {
        match feature {
            UserVisibleFeatureKey::Compose => "optimization_guide.compose_setting_state",
            UserVisibleFeatureKey::WallpaperSearch => {
                "optimization_guide.wallpaper_search_setting_state"
            }
            UserVisibleFeatureKey::PasswordChangeSubmission => {
                "optimization_guide.password_change_submission_setting_state"
            }
            UserVisibleFeatureKey::Finds => "optimization_guide.finds_setting_state",
            UserVisibleFeatureKey::ContextualCueing => {
                "optimization_guide.contextual_cueing_setting_state"
            }
        }
    }

    /// `RegisterSettingsUiPrefs`: registers an integer pref for each user
    /// visible feature, with the value `NotInitialized`.
    pub fn register_settings_ui_prefs(registry: &PrefRegistrySimple) {
        for key in ALL_USER_VISIBLE_FEATURE_KEYS {
            registry.register_integer_pref(
                get_setting_enabled_pref_name(key),
                FeatureOptInState::NotInitialized as i32,
                NO_REGISTRATION_FLAGS,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_enumerators() {
        assert_eq!(ModelBasedCapabilityKey::Compose.name(), "Compose");
        assert_eq!(
            ModelBasedCapabilityKey::RecordReplay.to_string(),
            "RecordReplay"
        );
    }

    #[test]
    fn user_visible_keys_map_to_capability_keys() {
        for key in ALL_USER_VISIBLE_FEATURE_KEYS {
            let capability = to_model_based_capability_key(key);
            assert_eq!(capability as i32, key as i32);
        }
    }
}
