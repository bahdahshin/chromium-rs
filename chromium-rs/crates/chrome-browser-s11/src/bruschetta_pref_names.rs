// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/bruschetta/bruschetta_pref_names.h` and `.cc`.
//!
//! The C++ constants are `const char[]` and are given here as `&str`.

use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `bruschetta::prefs::kBruschettaInstalled`: set to true if Bruschetta is
/// installed.
pub const BRUSCHETTA_INSTALLED: &str = "bruschetta.installed";

/// `bruschetta::prefs::kBruschettaInstallerConfiguration`: the mapped pref for
/// the enterprise policy BruschettaInstallerConfiguration.
pub const BRUSCHETTA_INSTALLER_CONFIGURATION: &str = "bruschetta.installer_configuration";
/// `bruschetta::prefs::kPolicyDisplayNameKey`.
pub const POLICY_DISPLAY_NAME_KEY: &str = "display_name";
/// `bruschetta::prefs::kPolicyLearnMoreUrlKey`.
pub const POLICY_LEARN_MORE_URL_KEY: &str = "learn_more_url";

/// `bruschetta::prefs::kBruschettaVMConfiguration`: the mapped pref for the
/// enterprise policy BruschettaVMConfiguration.
pub const BRUSCHETTA_VM_CONFIGURATION: &str = "bruschetta.vm_configuration";
/// `bruschetta::prefs::kPolicyNameKey`.
pub const POLICY_NAME_KEY: &str = "name";
/// `bruschetta::prefs::kPolicyEnabledKey`.
pub const POLICY_ENABLED_KEY: &str = "enabled_state";
/// `bruschetta::prefs::kPolicyImageKey`.
pub const POLICY_IMAGE_KEY: &str = "installer_image";
/// `bruschetta::prefs::kPolicyPflashKey`.
pub const POLICY_PFLASH_KEY: &str = "uefi_pflash";
/// `bruschetta::prefs::kPolicyURLKey`.
pub const POLICY_URL_KEY: &str = "url";
/// `bruschetta::prefs::kPolicyHashKey`.
pub const POLICY_HASH_KEY: &str = "hash";
/// `bruschetta::prefs::kPolicyVTPMKey`.
pub const POLICY_VTPM_KEY: &str = "vtpm";
/// `bruschetta::prefs::kPolicyVTPMEnabledKey`.
pub const POLICY_VTPM_ENABLED_KEY: &str = "enabled";
/// `bruschetta::prefs::kPolicyVTPMUpdateActionKey`.
pub const POLICY_VTPM_UPDATE_ACTION_KEY: &str = "policy_update_action";
/// `bruschetta::prefs::kPolicyOEMStringsKey`.
pub const POLICY_OEM_STRINGS_KEY: &str = "oem_strings";
/// `bruschetta::prefs::kPolicyDisplayOrderKey`.
pub const POLICY_DISPLAY_ORDER_KEY: &str = "display_order";

/// `bruschetta::prefs::kBruschettaMicAllowed`: whether Bruschetta may use the
/// microphone.
pub const BRUSCHETTA_MIC_ALLOWED: &str = "bruschetta.mic_allowed";

/// `bruschetta::prefs::PolicyEnabledState`. Values are stored by the policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicyEnabledState {
    Blocked = 0,
    RunAllowed = 1,
    InstallAllowed = 2,
}

/// `bruschetta::prefs::PolicyUpdateAction`. Values are stored by the policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicyUpdateAction {
    None = 0,
    ForceShutdownIfMoreRestricted = 1,
    ForceShutdownAlways = 2,
}

/// `bruschetta::prefs::RegisterProfilePrefs`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_boolean_pref(BRUSCHETTA_INSTALLED, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(BRUSCHETTA_MIC_ALLOWED, false, NO_REGISTRATION_FLAGS);
    registry.register_dictionary_pref(BRUSCHETTA_INSTALLER_CONFIGURATION, NO_REGISTRATION_FLAGS);
    registry.register_dictionary_pref(BRUSCHETTA_VM_CONFIGURATION, NO_REGISTRATION_FLAGS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_store::PrefStore;

    #[test]
    fn registers_defaults() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
        let defaults = registry.registry().default_store();
        assert_eq!(
            Some(Value::Bool(false)),
            defaults.get_value(BRUSCHETTA_INSTALLED)
        );
        assert_eq!(
            Some(Value::Bool(false)),
            defaults.get_value(BRUSCHETTA_MIC_ALLOWED)
        );
        assert_eq!(
            Some(Value::Dict(Default::default())),
            defaults.get_value(BRUSCHETTA_VM_CONFIGURATION)
        );
    }

    #[test]
    fn policy_values() {
        assert_eq!(2, PolicyEnabledState::InstallAllowed as i32);
        assert_eq!(0, PolicyEnabledState::Blocked as i32);
        assert_eq!(2, PolicyUpdateAction::ForceShutdownAlways as i32);
        assert_eq!(1, PolicyUpdateAction::ForceShutdownIfMoreRestricted as i32);
    }
}
