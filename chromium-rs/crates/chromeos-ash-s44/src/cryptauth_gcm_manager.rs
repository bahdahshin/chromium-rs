// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_gcm_manager.{h,cc}`.
//!
//! The interface is the trait [`CryptAuthGcmManager`]. `RegisterPrefs` takes the
//! registry as its argument, and the logging of `IsRegistrationIdDeprecated` is
//! not ported.

use std::rc::Rc;

use chromeos_ash_s40::cryptauth_feature_type::CryptAuthFeatureType;
use chromeos_ash_s40::pref_names::CRYPTAUTH_GCM_REGISTRATION_ID;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `CryptAuthGCMManager::Observer`. Every method has an empty default body, as
/// in the C++ class.
pub trait CryptAuthGcmManagerObserver {
    /// Called when a GCM registration attempt finishes with the `success` of the
    /// attempt.
    fn on_gcm_registration_result(&self, _success: bool) {}

    /// Called when a GCM message is received to re-enroll the device with
    /// CryptAuth.
    ///
    /// `session_id` is only included in messages sent by CryptAuth v2 DeviceSync
    /// and is `None` otherwise. `feature_type` is only included in messages
    /// resulting from BatchNotifyGroupDevices requests and is `None` otherwise.
    fn on_reenroll_message(
        &self,
        _session_id: Option<&str>,
        _feature_type: Option<CryptAuthFeatureType>,
    ) {
    }

    /// Called when a GCM message is received to sync down new devices from
    /// CryptAuth. The arguments are as in [`Self::on_reenroll_message`].
    fn on_resync_message(
        &self,
        _session_id: Option<&str>,
        _feature_type: Option<CryptAuthFeatureType>,
    ) {
    }
}

/// `CryptAuthGCMManager`: the manager that controls GCM registrations and handles
/// GCM push messages for CryptAuth.
///
/// CryptAuth sends GCM messages to request the local device to re-enroll to get
/// the freshest device state, and to notify the local device to resync the remote
/// device list when this list changes.
pub trait CryptAuthGcmManager {
    /// Starts listening to incoming GCM messages. If GCM registration is completed
    /// after this function is called, then messages will also be handled properly.
    fn start_listening(&mut self);

    /// Returns true after `start_listening` is called.
    fn is_listening(&self) -> bool;

    /// Begins registration with GCM. `on_gcm_registration_result` of the observers
    /// is called when registration completes.
    fn register_with_gcm(&mut self);

    /// Returns the GCM registration id received from the last successful
    /// registration. If registration has not been performed, then an empty string
    /// is returned.
    fn get_registration_id(&self) -> String;

    /// Adds an observer.
    fn add_observer(&mut self, observer: Rc<dyn CryptAuthGcmManagerObserver>);

    /// Removes an observer.
    fn remove_observer(&mut self, observer: &Rc<dyn CryptAuthGcmManagerObserver>);
}

/// `CryptAuthGCMManager::RegisterPrefs`: registers the GCM registration id pref,
/// which is an empty string by default.
pub fn register_prefs(registry: &PrefRegistrySimple) {
    registry.register_string_pref(CRYPTAUTH_GCM_REGISTRATION_ID, "", NO_REGISTRATION_FLAGS);
}

/// `CryptAuthGCMManager::IsRegistrationIdDeprecated`. V4 GCM tokens always contain
/// a colon, while deprecated V3 tokens do not.
pub fn is_registration_id_deprecated(registration_id: &str) -> bool {
    !registration_id.contains(':')
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_prefs_s1::pref_registry::RegisteredPrefType;

    #[test]
    fn registration_id_without_colon_is_deprecated() {
        assert!(is_registration_id_deprecated("abc"));
        assert!(is_registration_id_deprecated(""));
    }

    #[test]
    fn registration_id_with_colon_is_current() {
        assert!(!is_registration_id_deprecated("APA91b:abc"));
        assert!(!is_registration_id_deprecated(":"));
    }

    #[test]
    fn register_prefs_registers_an_empty_string() {
        let registry = PrefRegistrySimple::new();
        register_prefs(&registry);
        assert_eq!(
            registry
                .registry()
                .get_registered_pref_type(CRYPTAUTH_GCM_REGISTRATION_ID),
            Some(RegisteredPrefType::Other)
        );
        assert_eq!(
            registry
                .registry()
                .get_registration_flags(CRYPTAUTH_GCM_REGISTRATION_ID),
            NO_REGISTRATION_FLAGS
        );
    }
}
