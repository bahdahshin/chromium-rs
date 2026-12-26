// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/device_id_helper.{h,cc}`.
//!
//! The C++ file has two versions, one for ChromeOS and one for the other
//! systems. Both are here, since both build on Linux. The ChromeOS version
//! takes the `FeatureList` that the C++ reads from the global one.

use std::cell::OnceCell;

use chromium_base::feature::FeatureList;
use chromium_base::token::SystemRandom;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::signin_pref_names::GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID;
use components_signin_s3::signin_switches::STABLE_DEVICE_ID;

use crate::base_uuid::generate_random_v4_lowercase;

/// The prefix of an ephemeral user's device id, on ChromeOS.
const EPHEMERAL_USER_DEVICE_ID_PREFIX: &str = "t_";

thread_local! {
    /// The device id that the ChromeOS version caches for the session.
    static CACHED_DEVICE_ID: OnceCell<String> = const { OnceCell::new() };
}

/// `signin::GetSigninScopedDeviceId` (not ChromeOS): the device id saved in
/// `prefs`. It is created and saved if the pref is empty. The id is replaced
/// when the user signs out and back in.
pub fn get_signin_scoped_device_id(prefs: &PrefService) -> String {
    let signin_scoped_device_id = prefs.get_string(GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID);
    if signin_scoped_device_id.is_empty() {
        // If device_id doesn't exist then generate new and save in prefs.
        return recreate_signin_scoped_device_id(prefs);
    }
    signin_scoped_device_id
}

/// `signin::RecreateSigninScopedDeviceId` (not ChromeOS): makes a new device id
/// and saves it in `prefs`.
pub fn recreate_signin_scoped_device_id(prefs: &PrefService) -> String {
    let signin_scoped_device_id = generate_signin_scoped_device_id();
    debug_assert!(!signin_scoped_device_id.is_empty());
    prefs.set_string(
        GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID,
        &signin_scoped_device_id,
    );
    signin_scoped_device_id
}

/// `signin::GenerateSigninScopedDeviceId` (not ChromeOS): a new random id.
/// Helper of [`get_signin_scoped_device_id`]; use that instead.
pub fn generate_signin_scoped_device_id() -> String {
    generate_random_v4_lowercase(&SystemRandom)
}

/// `signin::GenerateSigninScopedDeviceId(bool for_ephemeral)`, the ChromeOS
/// version.
///
/// An ephemeral user gets a new id on every call, with the prefix `t_`. For
/// other users the id is new on every call, unless the `StableDeviceId`
/// feature is on in `features`. Then the id is made once per thread and kept.
pub fn generate_signin_scoped_device_id_for_chromeos(
    for_ephemeral: bool,
    features: &FeatureList,
) -> String {
    if for_ephemeral {
        // Always generate a new identifier for ephemeral users.
        return format!(
            "{EPHEMERAL_USER_DEVICE_ID_PREFIX}{}",
            generate_random_v4_lowercase(&SystemRandom)
        );
    }
    if !features.is_enabled(&STABLE_DEVICE_ID) {
        // Do not cache identifiers if the feature is not enabled yet.
        return generate_random_v4_lowercase(&SystemRandom);
    }
    // Cached for the rest of the thread, so every caller observes the same value.
    CACHED_DEVICE_ID.with(|cached| {
        cached
            .get_or_init(|| generate_random_v4_lowercase(&SystemRandom))
            .clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::memory_pref_service;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::RegisteredPrefType;
    use std::rc::Rc;

    /// The prefs of the C++ test: the signin-scoped device id, empty at first.
    fn prefs_with_device_id() -> Rc<PrefService> {
        let (prefs, _store) = memory_pref_service(|registry| {
            registry.register_preference(
                GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID,
                Value::String(String::new()),
                0,
                RegisteredPrefType::Other,
            );
        });
        prefs
    }

    #[test]
    fn linux_generate_signin_scoped_device_id() {
        assert!(!generate_signin_scoped_device_id().is_empty());
        assert_ne!(
            generate_signin_scoped_device_id(),
            generate_signin_scoped_device_id()
        );
    }

    #[test]
    fn linux_recreate_signin_scoped_device_id() {
        let prefs = prefs_with_device_id();
        assert!(prefs
            .get_string(GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID)
            .is_empty());

        let device_id_1 = recreate_signin_scoped_device_id(&prefs);
        assert!(!device_id_1.is_empty());
        assert_eq!(
            device_id_1,
            prefs.get_string(GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID)
        );

        let device_id_2 = recreate_signin_scoped_device_id(&prefs);
        assert!(!device_id_2.is_empty());
        assert_ne!(device_id_1, device_id_2);
        assert_eq!(
            device_id_2,
            prefs.get_string(GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID)
        );
    }

    #[test]
    fn linux_get_signin_scoped_device_id() {
        let prefs = prefs_with_device_id();
        assert!(prefs
            .get_string(GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID)
            .is_empty());

        let device_id_1 = get_signin_scoped_device_id(&prefs);
        assert!(!device_id_1.is_empty());
        assert_eq!(
            device_id_1,
            prefs.get_string(GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID)
        );

        let device_id_2 = get_signin_scoped_device_id(&prefs);
        assert_eq!(device_id_1, device_id_2);
        assert_eq!(
            device_id_2,
            prefs.get_string(GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID)
        );
    }

    fn features_with_stable_device_id(enabled: bool) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&STABLE_DEVICE_ID, enabled);
        features
    }

    #[test]
    fn chromeos_non_ephemeral_device_ids_are_not_empty() {
        let features = FeatureList::default();
        assert!(!generate_signin_scoped_device_id_for_chromeos(false, &features).is_empty());
    }

    #[test]
    fn chromeos_non_ephemeral_device_ids_do_not_have_the_ephemeral_prefix() {
        let features = FeatureList::default();
        assert!(
            !generate_signin_scoped_device_id_for_chromeos(false, &features)
                .starts_with(EPHEMERAL_USER_DEVICE_ID_PREFIX)
        );
    }

    #[test]
    fn chromeos_non_ephemeral_device_ids_are_unique_if_stable_device_id_is_disabled() {
        let features = features_with_stable_device_id(false);
        let device_id1 = generate_signin_scoped_device_id_for_chromeos(false, &features);
        let device_id2 = generate_signin_scoped_device_id_for_chromeos(false, &features);
        // Newly generated id is not the same as the previous one.
        assert_ne!(device_id2, device_id1);
    }

    #[test]
    fn chromeos_non_ephemeral_device_ids_are_not_unique_if_stable_device_id_is_enabled() {
        let features = features_with_stable_device_id(true);
        let device_id1 = generate_signin_scoped_device_id_for_chromeos(false, &features);
        let device_id2 = generate_signin_scoped_device_id_for_chromeos(false, &features);
        // Newly generated id is the same as the previous one.
        assert_eq!(device_id2, device_id1);
    }

    #[test]
    fn chromeos_ephemeral_device_ids_are_not_empty() {
        let features = FeatureList::default();
        assert!(!generate_signin_scoped_device_id_for_chromeos(true, &features).is_empty());
    }

    #[test]
    fn chromeos_ephemeral_device_ids_have_the_ephemeral_prefix() {
        let features = FeatureList::default();
        assert!(
            generate_signin_scoped_device_id_for_chromeos(true, &features)
                .starts_with(EPHEMERAL_USER_DEVICE_ID_PREFIX)
        );
    }

    #[test]
    fn chromeos_ephemeral_device_ids_are_unique_if_stable_device_id_is_disabled() {
        let features = features_with_stable_device_id(false);
        let device_id1 = generate_signin_scoped_device_id_for_chromeos(true, &features);
        let device_id2 = generate_signin_scoped_device_id_for_chromeos(true, &features);
        // Newly generated id is not the same as the previous one.
        assert_ne!(device_id2, device_id1);
    }

    #[test]
    fn chromeos_ephemeral_device_ids_are_unique_if_stable_device_id_is_enabled() {
        let features = features_with_stable_device_id(true);
        let device_id1 = generate_signin_scoped_device_id_for_chromeos(true, &features);
        let device_id2 = generate_signin_scoped_device_id_for_chromeos(true, &features);
        // Newly generated id is not the same as the previous one.
        assert_ne!(device_id2, device_id1);
    }
}
