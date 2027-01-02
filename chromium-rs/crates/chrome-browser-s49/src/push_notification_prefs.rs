// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/push_notification/prefs/push_notification_prefs.{h,cc}`.

use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// Preference names of the push notification service.
pub mod prefs {
    pub const K_PUSH_NOTIFICATION_REGISTRATION_ATTEMPT_BACKOFF_SCHEDULER_PREF_NAME: &str =
        "push_notification.scheduler.registration_attempt_backoff";
    pub const K_PUSH_NOTIFICATION_REPRESENTATIVE_TARGET_ID_PREF_NAME: &str =
        "push_notification.representative_target_id";
}

/// Registers the push notification preferences with their defaults: an empty
/// dictionary for the registration backoff, and an empty string for the
/// representative target id.
pub fn register_push_notification_prefs(registry: &PrefRegistrySimple) {
    registry.register_dictionary_pref(
        prefs::K_PUSH_NOTIFICATION_REGISTRATION_ATTEMPT_BACKOFF_SCHEDULER_PREF_NAME,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_string_pref(
        prefs::K_PUSH_NOTIFICATION_REPRESENTATIVE_TARGET_ID_PREF_NAME,
        "",
        NO_REGISTRATION_FLAGS,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_names() {
        assert_eq!(
            prefs::K_PUSH_NOTIFICATION_REGISTRATION_ATTEMPT_BACKOFF_SCHEDULER_PREF_NAME,
            "push_notification.scheduler.registration_attempt_backoff"
        );
        assert_eq!(
            prefs::K_PUSH_NOTIFICATION_REPRESENTATIVE_TARGET_ID_PREF_NAME,
            "push_notification.representative_target_id"
        );
    }

    #[test]
    fn registers_both_prefs() {
        let registry = PrefRegistrySimple::new();
        register_push_notification_prefs(&registry);
        assert!(registry
            .registry()
            .get_registered_pref_type(prefs::K_PUSH_NOTIFICATION_REPRESENTATIVE_TARGET_ID_PREF_NAME)
            .is_some());
        assert!(registry
            .registry()
            .get_registered_pref_type(
                prefs::K_PUSH_NOTIFICATION_REGISTRATION_ATTEMPT_BACKOFF_SCHEDULER_PREF_NAME
            )
            .is_some());
    }
}
