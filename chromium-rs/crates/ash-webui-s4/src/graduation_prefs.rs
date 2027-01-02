// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/edusumer/graduation_prefs.{h,cc}`: the profile preferences of the
//! Graduation app.

use ash_constants_s2::ash_pref_names::{
    GRADUATION_ENABLEMENT_STATUS, GRADUATION_NUDGE_LAST_SHOWN_TIME, GRADUATION_NUDGE_SHOWN_COUNT,
    GRADUATION_NUDGE_SHOWN_DEPRECATED,
};
use chromium_base::time::Time;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `graduation_prefs::RegisterProfilePrefs()`: registers the dictionary of the
/// enablement status, the nudge count and the nudge time, and the deprecated
/// nudge boolean.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_dictionary_pref(GRADUATION_ENABLEMENT_STATUS, NO_REGISTRATION_FLAGS);
    registry.register_integer_pref(GRADUATION_NUDGE_SHOWN_COUNT, 0, NO_REGISTRATION_FLAGS);
    registry.register_time_pref(
        GRADUATION_NUDGE_LAST_SHOWN_TIME,
        Time::default(),
        NO_REGISTRATION_FLAGS,
    );
    // The deprecated boolean is kept for the prefs that were stored before.
    registry.register_boolean_pref(
        GRADUATION_NUDGE_SHOWN_DEPRECATED,
        false,
        NO_REGISTRATION_FLAGS,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_prefs_s1::pref_registry::RegisteredPrefType;

    #[test]
    fn registers_each_profile_pref_with_its_type() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
        let registered = |name: &str| registry.registry().get_registered_pref_type(name);
        assert_eq!(
            registered(GRADUATION_ENABLEMENT_STATUS),
            Some(RegisteredPrefType::Other)
        );
        assert_eq!(
            registered(GRADUATION_NUDGE_SHOWN_COUNT),
            Some(RegisteredPrefType::Other)
        );
        assert_eq!(
            registered(GRADUATION_NUDGE_LAST_SHOWN_TIME),
            Some(RegisteredPrefType::Time)
        );
        assert_eq!(
            registered(GRADUATION_NUDGE_SHOWN_DEPRECATED),
            Some(RegisteredPrefType::Other)
        );
    }
}
