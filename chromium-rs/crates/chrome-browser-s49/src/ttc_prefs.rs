// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/prefs.{h,cc}`.

use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `ttc::prefs` preference names and the default of `kCurrentFreVersion`.
pub mod prefs {
    pub const K_TTC_FRE_COMPLETED: &str = "ttc.fre_completed";

    pub const K_TTC_FRE_ACCEPTED_VERSION: &str = "ttc.fre_accepted_version";
    pub const K_CURRENT_FRE_VERSION: i32 = 1;

    pub const K_TTC_CAPTIONS_ENABLED: &str = "ttc.captions_enabled";

    pub const K_TTC_MICROPHONE_CHIME_ENABLED: &str = "ttc.microphone_chime_enabled";

    pub const K_TTC_KEYBOARD_SHORTCUT: &str = "ttc.keyboard_shortcut";

    pub const K_TTC_HOLD_TO_SPEAK_SHORTCUT: &str = "ttc.hold_to_speak_shortcut";
}

/// Registers the TTC profile preferences with their defaults.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_boolean_pref(prefs::K_TTC_FRE_COMPLETED, false, NO_REGISTRATION_FLAGS);
    registry.register_integer_pref(prefs::K_TTC_FRE_ACCEPTED_VERSION, 0, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(prefs::K_TTC_CAPTIONS_ENABLED, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(
        prefs::K_TTC_MICROPHONE_CHIME_ENABLED,
        true,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_string_pref(
        prefs::K_TTC_KEYBOARD_SHORTCUT,
        "Alt+Shift+K",
        NO_REGISTRATION_FLAGS,
    );
    registry.register_string_pref(
        prefs::K_TTC_HOLD_TO_SPEAK_SHORTCUT,
        "Alt+Shift+Space",
        NO_REGISTRATION_FLAGS,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_names_and_fre_version() {
        assert_eq!(prefs::K_TTC_FRE_COMPLETED, "ttc.fre_completed");
        assert_eq!(
            prefs::K_TTC_FRE_ACCEPTED_VERSION,
            "ttc.fre_accepted_version"
        );
        assert_eq!(prefs::K_CURRENT_FRE_VERSION, 1);
        assert_eq!(prefs::K_TTC_CAPTIONS_ENABLED, "ttc.captions_enabled");
        assert_eq!(
            prefs::K_TTC_MICROPHONE_CHIME_ENABLED,
            "ttc.microphone_chime_enabled"
        );
        assert_eq!(prefs::K_TTC_KEYBOARD_SHORTCUT, "ttc.keyboard_shortcut");
        assert_eq!(
            prefs::K_TTC_HOLD_TO_SPEAK_SHORTCUT,
            "ttc.hold_to_speak_shortcut"
        );
    }

    #[test]
    fn registers_defaults() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
        assert!(registry
            .registry()
            .get_registered_pref_type(prefs::K_TTC_FRE_COMPLETED)
            .is_some());
        assert!(registry
            .registry()
            .get_registered_pref_type(prefs::K_TTC_HOLD_TO_SPEAK_SHORTCUT)
            .is_some());
    }
}
