// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/quick_answers/public/cpp/quick_answers_prefs.h`
//! and `.cc`.

use components_prefs_s1::pref_registry_simple::{PrefRegistrySimple, DEFAULT_FLAGS};

/// The status of the user's consent. The values cannot change, because they
/// are persisted on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ConsentStatus {
    /// The status is unknown.
    Unknown = 0,
    /// The user has accepted the Quick Answers consent impression.
    Accepted = 1,
    /// The user has rejected the Quick Answers consent impression.
    Rejected = 2,
}

/// A preference that indicates the user has seen the Quick Answers notice.
pub const QUICK_ANSWERS_NOTICED: &str = "settings.quick_answers.consented";
/// A preference that indicates the user has enabled the Quick Answers services.
/// This preference can be overridden by the administrator policy.
pub const QUICK_ANSWERS_ENABLED: &str = "settings.quick_answers.enabled";
/// A preference that indicates the user consent status for the Quick Answers
/// feature.
pub const QUICK_ANSWERS_CONSENT_STATUS: &str = "settings.quick_answers.consent_status";
/// A preference that indicates the user has enabled the Quick Answers
/// definition services. This preference can be overridden by the administrator
/// policy.
pub const QUICK_ANSWERS_DEFINITION_ENABLED: &str = "settings.quick_answers.definition.enabled";
/// A preference that indicates the user has enabled the Quick Answers
/// translation services. This preference can be overridden by the administrator
/// policy.
pub const QUICK_ANSWERS_TRANSLATION_ENABLED: &str = "settings.quick_answers.translation.enabled";
/// A preference that indicates the user has enabled the Quick Answers unit
/// conversion services. This preference can be overridden by the administrator
/// policy.
pub const QUICK_ANSWERS_UNIT_CONVERSION_ENABLED: &str =
    "settings.quick_answers.unit_conversion.enabled";
/// A preference to keep track of the number of Quick Answers notice impressions.
pub const QUICK_ANSWERS_NOTICE_IMPRESSION_COUNT: &str = "settings.quick_answers.consent.count";
/// A preference to keep track of how long (in seconds) the Quick Answers notice
/// has shown to the user.
///
/// The C++ header marks this pref as unused; it is kept here.
pub const QUICK_ANSWERS_NOTICE_IMPRESSION_DURATION: &str =
    "settings.quick_answers.consent.duration";

/// `quick_answers::prefs::RegisterProfilePrefs`: registers the Quick Answers
/// profile preferences with their defaults.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_boolean_pref(QUICK_ANSWERS_NOTICED, false, DEFAULT_FLAGS);
    registry.register_boolean_pref(QUICK_ANSWERS_ENABLED, false, DEFAULT_FLAGS);
    registry.register_integer_pref(
        QUICK_ANSWERS_CONSENT_STATUS,
        ConsentStatus::Unknown as i32,
        DEFAULT_FLAGS,
    );
    registry.register_boolean_pref(QUICK_ANSWERS_DEFINITION_ENABLED, true, DEFAULT_FLAGS);
    registry.register_boolean_pref(QUICK_ANSWERS_TRANSLATION_ENABLED, true, DEFAULT_FLAGS);
    registry.register_boolean_pref(QUICK_ANSWERS_UNIT_CONVERSION_ENABLED, true, DEFAULT_FLAGS);
    registry.register_integer_pref(QUICK_ANSWERS_NOTICE_IMPRESSION_COUNT, 0, DEFAULT_FLAGS);
    registry.register_integer_pref(QUICK_ANSWERS_NOTICE_IMPRESSION_DURATION, 0, DEFAULT_FLAGS);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_names_are_stable() {
        assert_eq!(QUICK_ANSWERS_NOTICED, "settings.quick_answers.consented");
        assert_eq!(QUICK_ANSWERS_ENABLED, "settings.quick_answers.enabled");
        assert_eq!(
            QUICK_ANSWERS_CONSENT_STATUS,
            "settings.quick_answers.consent_status"
        );
        assert_eq!(
            QUICK_ANSWERS_DEFINITION_ENABLED,
            "settings.quick_answers.definition.enabled"
        );
        assert_eq!(
            QUICK_ANSWERS_TRANSLATION_ENABLED,
            "settings.quick_answers.translation.enabled"
        );
        assert_eq!(
            QUICK_ANSWERS_UNIT_CONVERSION_ENABLED,
            "settings.quick_answers.unit_conversion.enabled"
        );
        assert_eq!(
            QUICK_ANSWERS_NOTICE_IMPRESSION_COUNT,
            "settings.quick_answers.consent.count"
        );
        assert_eq!(
            QUICK_ANSWERS_NOTICE_IMPRESSION_DURATION,
            "settings.quick_answers.consent.duration"
        );
    }

    #[test]
    fn consent_status_values_are_persisted_numbers() {
        assert_eq!(ConsentStatus::Unknown as i32, 0);
        assert_eq!(ConsentStatus::Accepted as i32, 1);
        assert_eq!(ConsentStatus::Rejected as i32, 2);
    }

    #[test]
    fn register_profile_prefs_sets_the_defaults() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
        let defaults = registry.registry().default_values();
        assert_eq!(defaults.get_boolean(QUICK_ANSWERS_NOTICED), Some(false));
        assert_eq!(defaults.get_boolean(QUICK_ANSWERS_ENABLED), Some(false));
        assert_eq!(
            defaults.get_boolean(QUICK_ANSWERS_DEFINITION_ENABLED),
            Some(true)
        );
        assert_eq!(
            defaults.get_boolean(QUICK_ANSWERS_TRANSLATION_ENABLED),
            Some(true)
        );
        assert_eq!(
            defaults.get_boolean(QUICK_ANSWERS_UNIT_CONVERSION_ENABLED),
            Some(true)
        );
        assert_eq!(
            defaults
                .get_value(QUICK_ANSWERS_CONSENT_STATUS)
                .and_then(chromium_base::value::Value::as_int),
            Some(ConsentStatus::Unknown as i32)
        );
        assert_eq!(
            defaults
                .get_value(QUICK_ANSWERS_NOTICE_IMPRESSION_COUNT)
                .and_then(chromium_base::value::Value::as_int),
            Some(0)
        );
    }
}
