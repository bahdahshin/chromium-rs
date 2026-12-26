// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/feature_registry/feature_registration`.
//!
//! The C++ `static bool features_registered` is per thread here, like the
//! registries that it fills. The Linux and ChromeOS side is ported; the Android
//! branch, which gives the desktop feedback callbacks a no-op, is left out.

use std::cell::Cell;
use std::rc::Rc;

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::UserFeedback;
use chromium_proto::components::optimization_guide::proto::model_quality_service::LogAiDataRequest;
use components_optimization_guide_s1::feature_keys::prefs::register_settings_ui_prefs;
use components_optimization_guide_s1::feature_keys::UserVisibleFeatureKey;
use components_optimization_guide_s2::enterprise_policy_registry::{
    self as enterprise_policy_registry, EnterprisePolicyPref,
};
use components_optimization_guide_s4::mqls_feature_registry::{
    FeatureCase, MqlsFeatureMetadata, MqlsFeatureRegistry, UserFeedbackCallback,
};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

use crate::feature_registry::settings_ui_registry::{SettingsUiMetadata, SettingsUiRegistry};

/// The `prefs` namespace of `feature_registration.h` and `.cc`.
pub mod prefs {
    /// Enterprise policy pref of Compose.
    pub const COMPOSE_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.compose_enterprise_policy_allowed";

    /// Enterprise policy pref of WallpaperSearch.
    pub const WALLPAPER_SEARCH_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.wallpaper_search_enterprise_policy_allowed";

    /// Enterprise policy pref of HistorySearch.
    pub const HISTORY_SEARCH_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.history_search_enterprise_policy_allowed";

    /// Enterprise policy pref of ProductSpecifications.
    pub const PRODUCT_SPECIFICATIONS_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.tab_compare_settings_enterprise_policy";

    /// Enterprise policy pref of AutofillPredictionImprovements.
    pub const AUTOFILL_PREDICTION_IMPROVEMENTS_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.autofill_prediction_improvements_enterprise_policy_allowed";

    /// Enterprise policy pref of AutomatedPasswordChange.
    pub const AUTOMATED_PASSWORD_CHANGE_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.password_change_submission_enterprise_policy_allowed";

    /// Enterprise policy pref of NotificationContentDetection.
    pub const NOTIFICATION_CONTENT_DETECTION_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.notification_content_detection_enterprise_policy_allowed";

    /// Enterprise policy pref of BlingPrototyping.
    pub const BLING_PROTOTYPING_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.bling_prototyping_enterprise_policy_allowed";

    /// Enterprise policy pref of ContextualTasksContext.
    pub const CONTEXTUAL_TASKS_CONTEXT_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.contextual_tasks_context_enterprise_policy_allowed";

    /// Enterprise policy pref of GeminiAntiscamProtection.
    pub const GEMINI_ANTISCAM_PROTECTION_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.gemini_antiscam_protection_enterprise_policy_allowed";

    /// Enterprise policy pref of Finds.
    pub const FINDS_ENTERPRISE_POLICY_ALLOWED: &str =
        "optimization_guide.model_execution.finds_enterprise_policy_allowed";

    /// Pref of the Chrome suggestions settings (contextual cueing).
    pub const CHROME_SUGGESTIONS_SETTINGS: &str = "contextual_cueing.chrome_suggestions_settings";

    /// Pref of the Gemini settings.
    pub const GEMINI_SETTINGS: &str = "browser.gemini_settings";

    /// Values for the `GEMINI_SETTINGS` pref. Integer pref that determines the
    /// Gemini enabling state for this user profile. Controlled by enterprise
    /// policy.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[repr(i32)]
    pub enum GeminiSettingsPolicyState {
        /// `kMinValue` and `kEnabled`.
        Enabled = 0,
        /// `kDisabled`, and `kMaxValue`.
        Disabled = 1,
    }

    impl GeminiSettingsPolicyState {
        /// `kMinValue`.
        pub const MIN_VALUE: Self = Self::Enabled;
        /// `kMaxValue`.
        pub const MAX_VALUE: Self = Self::Disabled;
    }

    /// Values for the `CHROME_SUGGESTIONS_SETTINGS` pref. Integer pref that
    /// determines whether Chrome suggestions are enabled for this user profile.
    /// Controlled by enterprise policy.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[repr(i32)]
    pub enum ChromeSuggestionsSettingsPolicyState {
        /// `kMinValue` and `kEnabled`.
        Enabled = 0,
        /// `kDisabled`, and `kMaxValue`.
        Disabled = 1,
    }

    impl ChromeSuggestionsSettingsPolicyState {
        /// `kMinValue`.
        pub const MIN_VALUE: Self = Self::Enabled;
        /// `kMaxValue`.
        pub const MAX_VALUE: Self = Self::Disabled;
    }
}

/// The `features` namespace of `feature_registration.h` and `.cc`.
pub mod features {
    use chromium_base::feature::Feature;

    /// `kActorLoginMqlsLogging`.
    pub static ACTOR_LOGIN_MQLS_LOGGING: Feature = Feature {
        name: "ActorLoginMqlsLogging",
        enabled_by_default: true,
    };

    /// `kComposeMqlsLogging`.
    pub static COMPOSE_MQLS_LOGGING: Feature = Feature {
        name: "ComposeMqlsLogging",
        enabled_by_default: true,
    };

    /// `kWallpaperSearchMqlsLogging`.
    pub static WALLPAPER_SEARCH_MQLS_LOGGING: Feature = Feature {
        name: "WallpaperSearchMqlsLogging",
        enabled_by_default: true,
    };

    /// `kProductSpecificationsMqlsLogging`.
    pub static PRODUCT_SPECIFICATIONS_MQLS_LOGGING: Feature = Feature {
        name: "ProductSpecificationsMqlsLogging",
        enabled_by_default: false,
    };

    /// `kFormsClassificationsMqlsLogging`.
    pub static FORMS_CLASSIFICATIONS_MQLS_LOGGING: Feature = Feature {
        name: "FormsClassificationsMqlsLogging",
        enabled_by_default: true,
    };

    /// `kPasswordChangeSubmissionMqlsLogging`.
    pub static PASSWORD_CHANGE_SUBMISSION_MQLS_LOGGING: Feature = Feature {
        name: "PasswordChangeSubmissionMqlsLogging",
        enabled_by_default: true,
    };

    /// `kNotificationContentDetectionMqlsLogging`.
    pub static NOTIFICATION_CONTENT_DETECTION_MQLS_LOGGING: Feature = Feature {
        name: "NotificationContentDetectionMqlsLogging",
        enabled_by_default: true,
    };

    /// `kBlingPrototypingMqlsLogging`.
    pub static BLING_PROTOTYPING_MQLS_LOGGING: Feature = Feature {
        name: "BlingPrototypingMqlsLogging",
        enabled_by_default: false,
    };

    /// `kContextualTasksContextMqlsLogging`.
    pub static CONTEXTUAL_TASKS_CONTEXT_MQLS_LOGGING: Feature = Feature {
        name: "ContextualTasksContextMqlsLogging",
        enabled_by_default: false,
    };

    /// `kGeminiAntiscamProtectionMqlsLogging`.
    pub static GEMINI_ANTISCAM_PROTECTION_MQLS_LOGGING: Feature = Feature {
        name: "GeminiAntiscamProtectionMqlsLogging",
        enabled_by_default: false,
    };

    /// `kFindsMqlsLogging`.
    pub static FINDS_MQLS_LOGGING: Feature = Feature {
        name: "FindsMqlsLogging",
        enabled_by_default: false,
    };
}

/// `proto::LogAiDataRequest::FeatureCase` values, the field numbers of the
/// `feature` oneof in `model_quality_service.proto`.
mod feature_case {
    use super::FeatureCase;

    pub const ACTOR_LOGIN: FeatureCase = FeatureCase(31);
    pub const COMPOSE: FeatureCase = FeatureCase(3);
    pub const WALLPAPER_SEARCH: FeatureCase = FeatureCase(5);
    pub const PRODUCT_SPECIFICATIONS: FeatureCase = FeatureCase(9);
    pub const FORMS_CLASSIFICATIONS: FeatureCase = FeatureCase(19);
    pub const PASSWORD_CHANGE_SUBMISSION: FeatureCase = FeatureCase(16);
    pub const NOTIFICATION_CONTENT_DETECTION: FeatureCase = FeatureCase(20);
    pub const BLING_PROTOTYPING: FeatureCase = FeatureCase(14);
    pub const CONTEXTUAL_TASKS_CONTEXT: FeatureCase = FeatureCase(32);
    pub const GEMINI_ANTISCAM_PROTECTION: FeatureCase = FeatureCase(34);
    pub const FINDS: FeatureCase = FeatureCase(36);
}

/// `FeedbackUnspecified()`: a callback that always returns
/// `USER_FEEDBACK_UNSPECIFIED`.
fn feedback_unspecified() -> UserFeedbackCallback {
    Rc::new(|_: &mut LogAiDataRequest| UserFeedback::USER_FEEDBACK_UNSPECIFIED)
}

fn compose_feedback_callback() -> UserFeedbackCallback {
    Rc::new(|request: &mut LogAiDataRequest| request.compose().quality().user_feedback)
}

fn wallpaper_search_feedback_callback() -> UserFeedbackCallback {
    Rc::new(|request: &mut LogAiDataRequest| request.wallpaper_search().quality().user_feedback)
}

fn product_specifications_feedback_callback() -> UserFeedbackCallback {
    Rc::new(|request: &mut LogAiDataRequest| {
        request.product_specifications().quality().user_feedback()
    })
}

fn notification_content_detection_feedback_callback() -> UserFeedbackCallback {
    Rc::new(|request: &mut LogAiDataRequest| {
        request
            .notification_content_detection()
            .quality()
            .user_feedback()
    })
}

fn register_enterprise_policy(name: &'static str) -> EnterprisePolicyPref {
    enterprise_policy_registry::with_instance(|registry| registry.register(name))
}

fn register_mqls(metadata: MqlsFeatureMetadata) {
    MqlsFeatureRegistry::with_instance(|registry| registry.register(Box::new(metadata)));
}

fn register_settings_ui(metadata: SettingsUiMetadata) {
    SettingsUiRegistry::with_instance(|registry| registry.register(metadata));
}

fn register_actor_login() {
    register_mqls(MqlsFeatureMetadata::new(
        "ActorLogin".to_owned(),
        feature_case::ACTOR_LOGIN,
        None,
        &features::ACTOR_LOGIN_MQLS_LOGGING,
        feedback_unspecified(),
    ));
}

fn register_compose() {
    const COMPOSE_NAME: &str = "Compose";
    let enterprise_policy = register_enterprise_policy(prefs::COMPOSE_ENTERPRISE_POLICY_ALLOWED);

    register_mqls(MqlsFeatureMetadata::new(
        COMPOSE_NAME.to_owned(),
        feature_case::COMPOSE,
        Some(enterprise_policy),
        &features::COMPOSE_MQLS_LOGGING,
        compose_feedback_callback(),
    ));

    register_settings_ui(SettingsUiMetadata::new(
        COMPOSE_NAME.to_owned(),
        UserVisibleFeatureKey::Compose,
        enterprise_policy,
    ));
}

fn register_wallpaper_search() {
    const WALLPAPER_SEARCH_NAME: &str = "WallpaperSearch";
    let enterprise_policy =
        register_enterprise_policy(prefs::WALLPAPER_SEARCH_ENTERPRISE_POLICY_ALLOWED);

    register_mqls(MqlsFeatureMetadata::new(
        WALLPAPER_SEARCH_NAME.to_owned(),
        feature_case::WALLPAPER_SEARCH,
        Some(enterprise_policy),
        &features::WALLPAPER_SEARCH_MQLS_LOGGING,
        wallpaper_search_feedback_callback(),
    ));

    register_settings_ui(SettingsUiMetadata::new(
        WALLPAPER_SEARCH_NAME.to_owned(),
        UserVisibleFeatureKey::WallpaperSearch,
        enterprise_policy,
    ));
}

fn register_history_search() {
    register_enterprise_policy(prefs::HISTORY_SEARCH_ENTERPRISE_POLICY_ALLOWED);
}

fn register_password_change_submission() {
    const PASSWORD_CHANGE_SUBMISSION_NAME: &str = "PasswordChangeSubmission";
    let enterprise_policy =
        register_enterprise_policy(prefs::AUTOMATED_PASSWORD_CHANGE_ENTERPRISE_POLICY_ALLOWED);

    register_settings_ui(SettingsUiMetadata::new(
        PASSWORD_CHANGE_SUBMISSION_NAME.to_owned(),
        UserVisibleFeatureKey::PasswordChangeSubmission,
        enterprise_policy,
    ));

    register_mqls(MqlsFeatureMetadata::new(
        PASSWORD_CHANGE_SUBMISSION_NAME.to_owned(),
        feature_case::PASSWORD_CHANGE_SUBMISSION,
        Some(enterprise_policy),
        &features::PASSWORD_CHANGE_SUBMISSION_MQLS_LOGGING,
        feedback_unspecified(),
    ));
}

fn register_product_specifications() {
    let enterprise_policy =
        register_enterprise_policy(prefs::PRODUCT_SPECIFICATIONS_ENTERPRISE_POLICY_ALLOWED);
    register_mqls(MqlsFeatureMetadata::new(
        "ProductSpecifications".to_owned(),
        feature_case::PRODUCT_SPECIFICATIONS,
        Some(enterprise_policy),
        &features::PRODUCT_SPECIFICATIONS_MQLS_LOGGING,
        product_specifications_feedback_callback(),
    ));
}

fn register_autofill_predictions() {
    let enterprise_policy = register_enterprise_policy(
        prefs::AUTOFILL_PREDICTION_IMPROVEMENTS_ENTERPRISE_POLICY_ALLOWED,
    );
    register_mqls(MqlsFeatureMetadata::new(
        "FormsClassifications".to_owned(),
        feature_case::FORMS_CLASSIFICATIONS,
        Some(enterprise_policy),
        &features::FORMS_CLASSIFICATIONS_MQLS_LOGGING,
        feedback_unspecified(),
    ));
}

fn register_notification_content_detection() {
    let enterprise_policy =
        register_enterprise_policy(prefs::NOTIFICATION_CONTENT_DETECTION_ENTERPRISE_POLICY_ALLOWED);
    register_mqls(MqlsFeatureMetadata::new(
        "NotificationContentDetection".to_owned(),
        feature_case::NOTIFICATION_CONTENT_DETECTION,
        Some(enterprise_policy),
        &features::NOTIFICATION_CONTENT_DETECTION_MQLS_LOGGING,
        notification_content_detection_feedback_callback(),
    ));
}

fn register_bling_prototyping() {
    let enterprise_policy =
        register_enterprise_policy(prefs::BLING_PROTOTYPING_ENTERPRISE_POLICY_ALLOWED);
    register_mqls(MqlsFeatureMetadata::new(
        "BlingPrototyping".to_owned(),
        feature_case::BLING_PROTOTYPING,
        Some(enterprise_policy),
        &features::BLING_PROTOTYPING_MQLS_LOGGING,
        feedback_unspecified(),
    ));
}

fn register_contextual_tasks_context() {
    let enterprise_policy =
        register_enterprise_policy(prefs::CONTEXTUAL_TASKS_CONTEXT_ENTERPRISE_POLICY_ALLOWED);
    register_mqls(MqlsFeatureMetadata::new(
        "ContextualTasksContext".to_owned(),
        feature_case::CONTEXTUAL_TASKS_CONTEXT,
        Some(enterprise_policy),
        &features::CONTEXTUAL_TASKS_CONTEXT_MQLS_LOGGING,
        feedback_unspecified(),
    ));
}

fn register_gemini_antiscam_protection() {
    let enterprise_policy =
        register_enterprise_policy(prefs::GEMINI_ANTISCAM_PROTECTION_ENTERPRISE_POLICY_ALLOWED);
    register_mqls(MqlsFeatureMetadata::new(
        "GeminiAntiscamProtection".to_owned(),
        feature_case::GEMINI_ANTISCAM_PROTECTION,
        Some(enterprise_policy),
        &features::GEMINI_ANTISCAM_PROTECTION_MQLS_LOGGING,
        feedback_unspecified(),
    ));
}

fn register_finds() {
    const FINDS_NAME: &str = "Finds";
    let enterprise_policy = register_enterprise_policy(prefs::FINDS_ENTERPRISE_POLICY_ALLOWED);

    register_settings_ui(SettingsUiMetadata::new(
        FINDS_NAME.to_owned(),
        UserVisibleFeatureKey::Finds,
        enterprise_policy,
    ));

    register_mqls(MqlsFeatureMetadata::new(
        FINDS_NAME.to_owned(),
        feature_case::FINDS,
        Some(enterprise_policy),
        &features::FINDS_MQLS_LOGGING,
        feedback_unspecified(),
    ));
}

fn register_contextual_cueing() {
    const CONTEXTUAL_CUEING_NAME: &str = "ContextualCueing";
    let enterprise_policy = register_enterprise_policy(prefs::CHROME_SUGGESTIONS_SETTINGS);

    register_settings_ui(SettingsUiMetadata::new(
        CONTEXTUAL_CUEING_NAME.to_owned(),
        UserVisibleFeatureKey::ContextualCueing,
        enterprise_policy,
    ));
}

thread_local! {
    /// The C++ `static bool features_registered`, per thread.
    static FEATURES_REGISTERED: Cell<bool> = const { Cell::new(false) };
}

/// `RegisterGenAiFeatures`: registers the features with the MQLS and settings
/// UI registries once per thread, and the profile prefs on every call.
///
/// # Panics
///
/// Panics if a feature name or enterprise policy is registered twice in the
/// same thread, as the C++ `CHECK`s do.
pub fn register_gen_ai_features(pref_registry: &PrefRegistrySimple) {
    if !FEATURES_REGISTERED.with(Cell::get) {
        // The registries are static in C++, so they are populated once for the
        // program rather than once per profile.
        register_actor_login();
        register_compose();
        register_wallpaper_search();
        register_history_search();
        register_product_specifications();
        register_autofill_predictions();
        register_password_change_submission();
        register_notification_content_detection();
        register_bling_prototyping();
        register_contextual_tasks_context();
        register_gemini_antiscam_protection();
        register_finds();
        register_contextual_cueing();
        FEATURES_REGISTERED.with(|registered| registered.set(true));
    }
    enterprise_policy_registry::with_instance(|registry| {
        registry.register_profile_prefs(pref_registry)
    });
    register_settings_ui_prefs(pref_registry);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_state_bounds() {
        assert_eq!(prefs::GeminiSettingsPolicyState::MIN_VALUE as i32, 0);
        assert_eq!(prefs::GeminiSettingsPolicyState::MAX_VALUE as i32, 1);
        assert_eq!(
            prefs::ChromeSuggestionsSettingsPolicyState::MIN_VALUE as i32,
            0
        );
        assert_eq!(
            prefs::ChromeSuggestionsSettingsPolicyState::MAX_VALUE as i32,
            1
        );
    }

    #[test]
    fn feature_names_follow_base_feature() {
        assert_eq!(features::COMPOSE_MQLS_LOGGING.name, "ComposeMqlsLogging");
        assert!(features::ACTOR_LOGIN_MQLS_LOGGING.enabled_by_default);
        assert!(!features::FINDS_MQLS_LOGGING.enabled_by_default);
    }
}
