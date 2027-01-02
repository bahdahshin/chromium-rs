// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/borealis/borealis_prefs.{h,cc}`.

use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_viz_s3::guest_os_prefs::register_engagement_profile_prefs;

/// `borealis::prefs::kBorealisInstalledOnDevice`.
pub const BOREALIS_INSTALLED_ON_DEVICE: &str = "borealis.installed_on_device";
/// `borealis::prefs::kBorealisAllowedForUser`.
pub const BOREALIS_ALLOWED_FOR_USER: &str = "borealis.allowed_for_user";
/// `borealis::prefs::kEngagementPrefsPrefix`.
pub const ENGAGEMENT_PREFS_PREFIX: &str = "borealis.metrics";
/// `borealis::prefs::kBorealisMicAllowed`.
pub const BOREALIS_MIC_ALLOWED: &str = "borealis.microphone_allowed";
/// `borealis::prefs::kExtraLaunchOptions`.
pub const EXTRA_LAUNCH_OPTIONS: &str = "borealis.extra_launch_options";

/// `borealis::prefs::RegisterProfilePrefs`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_boolean_pref(BOREALIS_INSTALLED_ON_DEVICE, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(BOREALIS_ALLOWED_FOR_USER, true, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(BOREALIS_MIC_ALLOWED, false, NO_REGISTRATION_FLAGS);
    registry.register_string_pref(EXTRA_LAUNCH_OPTIONS, "", NO_REGISTRATION_FLAGS);
    register_engagement_profile_prefs(registry, ENGAGEMENT_PREFS_PREFIX);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_names_match_cpp() {
        assert_eq!(BOREALIS_INSTALLED_ON_DEVICE, "borealis.installed_on_device");
        assert_eq!(BOREALIS_ALLOWED_FOR_USER, "borealis.allowed_for_user");
        assert_eq!(ENGAGEMENT_PREFS_PREFIX, "borealis.metrics");
        assert_eq!(BOREALIS_MIC_ALLOWED, "borealis.microphone_allowed");
        assert_eq!(EXTRA_LAUNCH_OPTIONS, "borealis.extra_launch_options");
    }

    #[test]
    fn registers_defaults() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
    }
}
