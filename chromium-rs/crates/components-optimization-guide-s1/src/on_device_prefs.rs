// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_prefs.h`
//! and `on_device_prefs.cc`.

use chromium_base::time::{Time, TimeDelta};
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

/// `GenAILocalFoundationalModelEnterprisePolicySettings`. A newtype, so that a
/// stored number that is not listed is kept, as in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GenAILocalFoundationalModelEnterprisePolicySettings(pub i32);

impl GenAILocalFoundationalModelEnterprisePolicySettings {
    pub const ALLOWED: Self = Self(0);
    pub const DISALLOWED: Self = Self(1);
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DISALLOWED;
}

/// The local state prefs.
pub mod localstate {
    pub const ON_DEVICE_MODEL_CHROME_VERSION: &str = "optimization_guide.on_device.last_version";
    pub const ON_DEVICE_MODEL_CRASH_COUNT: &str = "optimization_guide.on_device.model_crash_count";
    pub const ON_DEVICE_MODEL_VALIDATION_RESULT: &str =
        "optimization_guide.on_device.model_validation_result";
    pub const ON_DEVICE_PERFORMANCE_CLASS: &str = "optimization_guide.on_device.performance_class";
    pub const ON_DEVICE_PERFORMANCE_CLASS_VERSION: &str =
        "optimization_guide.on_device.performance_class_version";
    pub const ON_DEVICE_VRAM_MB: &str = "optimization_guide.on_device.vram_mb";
    pub const ON_DEVICE_PERFORMANCE_CLASS_GPU_ID: &str =
        "optimization_guide.on_device.performance_class_gpu_id";
    pub const LAST_USAGE_BY_FEATURE: &str =
        "optimization_guide.model_execution.last_usage_by_feature";
    pub const LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD: &str =
        "optimization_guide.on_device.last_time_eligible_for_download";
    pub const GEN_AI_LOCAL_FOUNDATIONAL_MODEL_ENTERPRISE_POLICY_SETTINGS: &str =
        "optimization_guide.gen_ai_local_foundational_model_settings";
    pub const ON_DEVICE_AI_USER_SETTINGS_ENABLED: &str =
        "optimization_guide.on_device_foundational_model_user_settings";
    pub const ON_DEVICE_AI_AUTO_REMOVE_UNUSED_MODELS_ENABLED: &str =
        "optimization_guide.on_device_ai_auto_remove_unused_models_enabled";
    pub const EMBEDDING_API_MODEL_DOWNLOAD_ELIGIBLE: &str =
        "optimization_guide.on_device.embedding_api_model_download_eligible";
    pub const MANIFEST_ASSET_LEDGER: &str =
        "optimization_guide.model_execution.manifest_asset_ledger";
    pub const ON_DEVICE_AI_PAGE_ACTION_STATE: &str =
        "optimization_guide.on_device_ai_page_action_state";
}

/// `RegisterLocalStatePrefs`.
pub fn register_local_state_prefs(registry: &PrefRegistrySimple) {
    use localstate::*;
    registry.register_string_pref(ON_DEVICE_MODEL_CHROME_VERSION, "", NO_REGISTRATION_FLAGS);
    registry.register_integer_pref(ON_DEVICE_MODEL_CRASH_COUNT, 0, NO_REGISTRATION_FLAGS);
    registry.register_integer_pref(ON_DEVICE_PERFORMANCE_CLASS, 0, NO_REGISTRATION_FLAGS);
    registry.register_string_pref(
        ON_DEVICE_PERFORMANCE_CLASS_VERSION,
        "",
        NO_REGISTRATION_FLAGS,
    );
    registry.register_uint64_pref(ON_DEVICE_VRAM_MB, 0, NO_REGISTRATION_FLAGS);
    registry.register_string_pref(
        ON_DEVICE_PERFORMANCE_CLASS_GPU_ID,
        "",
        NO_REGISTRATION_FLAGS,
    );
    registry.register_time_pref(
        LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD,
        Time::from_origin(TimeDelta::MIN),
        NO_REGISTRATION_FLAGS,
    );
    registry.register_dictionary_pref(ON_DEVICE_MODEL_VALIDATION_RESULT, NO_REGISTRATION_FLAGS);
    registry.register_dictionary_pref(LAST_USAGE_BY_FEATURE, NO_REGISTRATION_FLAGS);
    registry.register_integer_pref(
        GEN_AI_LOCAL_FOUNDATIONAL_MODEL_ENTERPRISE_POLICY_SETTINGS,
        0,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(
        ON_DEVICE_AI_USER_SETTINGS_ENABLED,
        true,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(
        ON_DEVICE_AI_AUTO_REMOVE_UNUSED_MODELS_ENABLED,
        true,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(
        EMBEDDING_API_MODEL_DOWNLOAD_ELIGIBLE,
        false,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_dictionary_pref(MANIFEST_ASSET_LEDGER, NO_REGISTRATION_FLAGS);
    registry.register_dictionary_pref(ON_DEVICE_AI_PAGE_ACTION_STATE, NO_REGISTRATION_FLAGS);
}

/// `GetGenAILocalFoundationalModelEnterprisePolicySettings`.
pub fn get_gen_ai_local_foundational_model_enterprise_policy_settings(
    local_state: &PrefService,
) -> GenAILocalFoundationalModelEnterprisePolicySettings {
    GenAILocalFoundationalModelEnterprisePolicySettings(
        local_state
            .get_integer(localstate::GEN_AI_LOCAL_FOUNDATIONAL_MODEL_ENTERPRISE_POLICY_SETTINGS),
    )
}
