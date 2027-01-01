// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/site_token_provider/site_token_provider_prefs.{h,cc}`.
//!
//! The preference that the sync service writes to turn the provider on.

use components_prefs_s2::pref_registry_syncable::{PrefRegistrySyncable, SYNCABLE_PRIORITY_PREF};

/// `site_token_provider::prefs::kSiteTokenProviderPref`.
pub const SITE_TOKEN_PROVIDER_PREF: &str = "sync.site_token_provider";

/// `site_token_provider::prefs::RegisterProfilePrefs`: registers the boolean
/// preference, which is false by default and has the sync priority.
pub fn register_profile_prefs(registry: &PrefRegistrySyncable) {
    registry.register_boolean_pref(SITE_TOKEN_PROVIDER_PREF, false, SYNCABLE_PRIORITY_PREF);
}

#[cfg(test)]
mod tests {
    use chromium_base::value::Value;
    use components_prefs_s1::pref_store::PrefStore;

    use super::*;

    #[test]
    fn register_profile_prefs_test() {
        let registry = PrefRegistrySyncable::default();
        register_profile_prefs(&registry);

        let default_value = registry
            .registry()
            .defaults()
            .get_value(SITE_TOKEN_PROVIDER_PREF);
        assert_eq!(default_value, Some(Value::Bool(false)));

        assert_eq!(
            registry
                .registry()
                .get_registration_flags(SITE_TOKEN_PROVIDER_PREF),
            SYNCABLE_PRIORITY_PREF
        );
    }
}
