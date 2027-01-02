// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/toolbar/chrome_labs/chrome_labs_prefs.{h,cc}`.
//!
//! The C++ constants that depend on `BUILDFLAG(IS_CHROMEOS)` are both here.
//! The registration functions take `is_chromeos`, which says which of them the
//! build has.

use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_registry_syncable::PrefRegistrySyncable;

/// `kBrowserLabsEnabledEnterprisePolicy`: the enterprise policy name.
pub const BROWSER_LABS_ENABLED_ENTERPRISE_POLICY: &str = "browser_labs_enabled";
/// `kChromeLabsNewBadgeDictAshChrome`, for ChromeOS.
pub const CHROME_LABS_NEW_BADGE_DICT_ASH_CHROME: &str = "chrome_labs_new_badge_dict_ash_chrome";
/// `kChromeLabsNewBadgeDict`, for the other systems.
pub const CHROME_LABS_NEW_BADGE_DICT: &str = "chrome_labs_new_badge_dict";
/// `kChromeLabsActivationThreshold`.
pub const CHROME_LABS_ACTIVATION_THRESHOLD: &str = "chrome_labs_activation_threshold";
/// `kChromeLabsActivationThresholdDefaultValue`.
pub const CHROME_LABS_ACTIVATION_THRESHOLD_DEFAULT_VALUE: i32 = -1;
/// `kChromeLabsNewExperimentPrefValue`.
pub const CHROME_LABS_NEW_EXPERIMENT_PREF_VALUE: i32 = -1;

/// `RegisterProfilePrefs`. `is_chromeos` is `BUILDFLAG(IS_CHROMEOS)`.
pub fn register_profile_prefs(registry: &PrefRegistrySyncable, is_chromeos: bool) {
    registry.register_boolean_pref(
        BROWSER_LABS_ENABLED_ENTERPRISE_POLICY,
        true,
        NO_REGISTRATION_FLAGS,
    );
    if is_chromeos {
        registry
            .register_dictionary_pref(CHROME_LABS_NEW_BADGE_DICT_ASH_CHROME, NO_REGISTRATION_FLAGS);
    }
}

/// `RegisterLocalStatePrefs`. `is_chromeos` is `BUILDFLAG(IS_CHROMEOS)`.
pub fn register_local_state_prefs(registry: &PrefRegistrySimple, is_chromeos: bool) {
    registry.register_integer_pref(
        CHROME_LABS_ACTIVATION_THRESHOLD,
        CHROME_LABS_ACTIVATION_THRESHOLD_DEFAULT_VALUE,
        NO_REGISTRATION_FLAGS,
    );
    if !is_chromeos {
        registry.register_dictionary_pref(CHROME_LABS_NEW_BADGE_DICT, NO_REGISTRATION_FLAGS);
    }
}
