// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/on_device_translation/public/pref_names.h` and `pref_names.cc`.

use components_on_device_translation_s1::on_device_translation_language_pack::{
    get_component_path_pref_name, get_language_pack_component_config,
    get_registered_flag_pref_name, LanguagePackKey,
};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use std::path::Path;

/// `prefs::kTranslateKitBinaryPath`.
pub const K_TRANSLATE_KIT_BINARY_PATH: &str = "on_device_translation.translate_kit_binary_path";

/// `prefs::kTranslateKitPreviouslyRegistered`.
pub const K_TRANSLATE_KIT_PREVIOUSLY_REGISTERED: &str =
    "on_device_translation.translate_kit_registered";

/// `prefs::kTranslatorAPIAllowed`.
pub const K_TRANSLATOR_API_ALLOWED: &str = "on_device_translation.translator_api_allowed";

/// `on_device_translation::RegisterLocalStatePrefs`: the binary path, the
/// registered flag, and for each language pack its path and registered flag.
/// The registration flags are 0 (`NO_REGISTRATION_FLAGS`), as in the C++
/// calls that take none.
pub fn register_local_state_prefs(registry: &PrefRegistrySimple) {
    registry.register_file_path_pref(K_TRANSLATE_KIT_BINARY_PATH, Path::new(""), 0);
    registry.register_boolean_pref(K_TRANSLATE_KIT_PREVIOUSLY_REGISTERED, false, 0);
    for key in LanguagePackKey::ALL {
        let config = get_language_pack_component_config(key);
        registry.register_file_path_pref(&get_component_path_pref_name(config), Path::new(""), 0);
        registry.register_boolean_pref(&get_registered_flag_pref_name(config), false, 0);
    }
}

/// `on_device_translation::RegisterProfilePrefs`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_boolean_pref(K_TRANSLATOR_API_ALLOWED, true, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_names_match_the_cpp_strings() {
        assert_eq!(
            K_TRANSLATE_KIT_BINARY_PATH,
            "on_device_translation.translate_kit_binary_path"
        );
        assert_eq!(
            K_TRANSLATE_KIT_PREVIOUSLY_REGISTERED,
            "on_device_translation.translate_kit_registered"
        );
        assert_eq!(
            K_TRANSLATOR_API_ALLOWED,
            "on_device_translation.translator_api_allowed"
        );
    }
}
