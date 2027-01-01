// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Preferences of the enterprise sign-in flow.
//!
//! Port of `chrome/browser/enterprise/signin/enterprise_signin_prefs.{h,cc}`.

use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `enterprise_signin::ProfileReauthPrompt`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ProfileReauthPrompt {
    /// `kDoNotPrompt`.
    DoNotPrompt = 0,
    /// `kPromptInTab`.
    PromptInTab = 1,
}

/// `enterprise_signin::prefs`: the names of the preferences.
pub mod prefs {
    /// `kProfileReauthPrompt`.
    pub const PROFILE_REAUTH_PROMPT: &str = "enterprise_signin.profile_reauth_prompt";
    /// `kProfileUserDisplayName`.
    pub const PROFILE_USER_DISPLAY_NAME: &str = "enterprise_signin.profile_user_display_name";
    /// `kProfileUserEmail`.
    pub const PROFILE_USER_EMAIL: &str = "enterprise_signin.profile_user_email";
    /// `kPolicyRecoveryToken`.
    pub const POLICY_RECOVERY_TOKEN: &str = "enterprise_signin.policy_recovery_token";
    /// `kPolicyRecoveryClientId`.
    pub const POLICY_RECOVERY_CLIENT_ID: &str = "enterprise_signin.policy_recovery_client_id";
    /// `kPolicyRecoveryRequired`.
    pub const POLICY_RECOVERY_REQUIRED: &str = "enterprise_signin.policy_recovery_required";
}

/// `enterprise_signin::RegisterProfilePrefs`: registers the defaults of the
/// preferences above.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_integer_pref(
        prefs::PROFILE_REAUTH_PROMPT,
        ProfileReauthPrompt::DoNotPrompt as i32,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_string_pref(prefs::PROFILE_USER_DISPLAY_NAME, "", NO_REGISTRATION_FLAGS);
    registry.register_string_pref(prefs::PROFILE_USER_EMAIL, "", NO_REGISTRATION_FLAGS);
    registry.register_string_pref(prefs::POLICY_RECOVERY_TOKEN, "", NO_REGISTRATION_FLAGS);
    registry.register_string_pref(prefs::POLICY_RECOVERY_CLIENT_ID, "", NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(
        prefs::POLICY_RECOVERY_REQUIRED,
        false,
        NO_REGISTRATION_FLAGS,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;

    #[test]
    fn registers_every_preference_with_its_default() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
        let defaults = registry.registry().default_values();
        assert_eq!(
            defaults.get_value(prefs::PROFILE_REAUTH_PROMPT).cloned(),
            Some(Value::Int(0))
        );
        for name in [
            prefs::PROFILE_USER_DISPLAY_NAME,
            prefs::PROFILE_USER_EMAIL,
            prefs::POLICY_RECOVERY_TOKEN,
            prefs::POLICY_RECOVERY_CLIENT_ID,
        ] {
            assert_eq!(
                defaults.get_value(name).cloned(),
                Some(Value::String(String::new())),
                "{name}"
            );
        }
        assert_eq!(
            defaults.get_value(prefs::POLICY_RECOVERY_REQUIRED).cloned(),
            Some(Value::Bool(false))
        );
    }

    #[test]
    fn prompt_values_match_the_recorded_numbers() {
        assert_eq!(ProfileReauthPrompt::DoNotPrompt as i32, 0);
        assert_eq!(ProfileReauthPrompt::PromptInTab as i32, 1);
    }
}
