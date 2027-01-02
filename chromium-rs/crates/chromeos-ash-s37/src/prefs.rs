// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/public/cpp/prefs.h` and `.cc`.
//!
//! The C++ reads the global feature list. Here it is passed in as a
//! [`FeatureList`]. The C++ `PrefService` pointers are references.

use ash_constants_s1::ash_features;
use chromium_base::feature::FeatureList;
use chromium_base::value::Value;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::Feature;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

// Note: Pref name strings follow an inconsistent naming convention because some
// of them were created before the MultiDeviceSetup project.

// "Allowed by user policy" preferences:
pub const INSTANT_TETHERING_ALLOWED_PREF_NAME: &str = "tether.allowed";
pub const MESSAGES_ALLOWED_PREF_NAME: &str = "multidevice.sms_connect_allowed";
pub const SMART_LOCK_ALLOWED_PREF_NAME: &str = "easy_unlock.allowed";
pub const PHONE_HUB_ALLOWED_PREF_NAME: &str = "phone_hub.allowed";
pub const PHONE_HUB_CAMERA_ROLL_ALLOWED_PREF_NAME: &str = "phone_hub_camera_roll.allowed";
pub const PHONE_HUB_NOTIFICATIONS_ALLOWED_PREF_NAME: &str = "phone_hub_notifications.allowed";
pub const PHONE_HUB_TASK_CONTINUATION_ALLOWED_PREF_NAME: &str =
    "phone_hub_task_continuation.allowed";
pub const WIFI_SYNC_ALLOWED_PREF_NAME: &str = "wifi_sync.allowed";
pub const ECHE_ALLOWED_PREF_NAME: &str = "eche.allowed";

// "Enabled by user" preferences:
pub const BETTER_TOGETHER_SUITE_ENABLED_PREF_NAME: &str = "multidevice_setup.suite_enabled";
pub const INSTANT_TETHERING_ENABLED_PREF_NAME: &str = "tether.enabled";
pub const MESSAGES_ENABLED_PREF_NAME: &str = "multidevice.sms_connect_enabled";
pub const SMART_LOCK_ENABLED_PREF_NAME: &str = "smart_lock.enabled";
pub const PHONE_HUB_ENABLED_PREF_NAME: &str = "phone_hub.enabled";
pub const PHONE_HUB_CAMERA_ROLL_ENABLED_PREF_NAME: &str = "phone_hub_camera_roll.enabled";
pub const PHONE_HUB_NOTIFICATIONS_ENABLED_PREF_NAME: &str = "phone_hub_notifications.enabled";
pub const PHONE_HUB_TASK_CONTINUATION_ENABLED_PREF_NAME: &str =
    "phone_hub_task_continuation.enabled";
pub const ECHE_ENABLED_PREF_NAME: &str = "eche.enabled";

/// Persists the Eche feature support last received from Phone Hub. Note that
/// in contrast to server-provided values, this is received over an active
/// secure connection, and is therefore more accurate.
pub const ECHE_OVERRIDDEN_SUPPORT_RECEIVED_FROM_PHONE_HUB_PREF_NAME: &str =
    "eche.overridden_support_received_from_phone_hub";

/// The old pref which controlled if Smart Lock was enabled, prior to the
/// introduction of MultiDeviceSetupService. It will be removed once old Smart
/// Lock code is fully deprecated.
pub const SMART_LOCK_ENABLED_DEPRECATED_PREF_NAME: &str = "easy_unlock.enabled";

/// `EcheSupportReceivedFromPhoneHub`. Stored as an integer pref.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum EcheSupportReceivedFromPhoneHub {
    /// Phone has not specified nor returned a value. Most likely due to the phone
    /// running an old version that does not supply the value.
    NotSpecified = 0,
    NotSupported = 1,
    Supported = 2,
}

/// Registers the preferences on `registry`, as `RegisterFeaturePrefs`.
pub fn register_feature_prefs(registry: &PrefRegistrySimple) {
    register_feature_prefs_on(registry.registry());
}

/// The body of `RegisterFeaturePrefs`, on the underlying registry.
fn register_feature_prefs_on(registry: &PrefRegistry) {
    let register_bool = |path: &str, default: bool| {
        registry.register_preference(
            path,
            Value::Bool(default),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    };

    register_bool(INSTANT_TETHERING_ALLOWED_PREF_NAME, true);
    register_bool(MESSAGES_ALLOWED_PREF_NAME, true);
    register_bool(SMART_LOCK_ALLOWED_PREF_NAME, true);
    register_bool(PHONE_HUB_ALLOWED_PREF_NAME, true);
    register_bool(PHONE_HUB_CAMERA_ROLL_ALLOWED_PREF_NAME, true);
    register_bool(PHONE_HUB_NOTIFICATIONS_ALLOWED_PREF_NAME, true);
    register_bool(PHONE_HUB_TASK_CONTINUATION_ALLOWED_PREF_NAME, true);
    register_bool(WIFI_SYNC_ALLOWED_PREF_NAME, true);
    register_bool(ECHE_ALLOWED_PREF_NAME, true);

    register_bool(BETTER_TOGETHER_SUITE_ENABLED_PREF_NAME, true);
    register_bool(INSTANT_TETHERING_ENABLED_PREF_NAME, true);
    register_bool(MESSAGES_ENABLED_PREF_NAME, true);
    register_bool(SMART_LOCK_ENABLED_DEPRECATED_PREF_NAME, true);
    register_bool(SMART_LOCK_ENABLED_PREF_NAME, true);
    register_bool(ECHE_ENABLED_PREF_NAME, false);

    // This pref should be disabled for existing Better Together users;
    // they must go to settings to explicitly enable PhoneHub.
    register_bool(PHONE_HUB_ENABLED_PREF_NAME, false);

    register_bool(PHONE_HUB_CAMERA_ROLL_ENABLED_PREF_NAME, false);

    // This pref is disabled by default; it should not be enabled until access is
    // granted from the phone.
    register_bool(PHONE_HUB_NOTIFICATIONS_ENABLED_PREF_NAME, false);

    register_bool(PHONE_HUB_TASK_CONTINUATION_ENABLED_PREF_NAME, true);

    registry.register_preference(
        ECHE_OVERRIDDEN_SUPPORT_RECEIVED_FROM_PHONE_HUB_PREF_NAME,
        Value::Int(EcheSupportReceivedFromPhoneHub::NotSpecified as i32),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
}

/// `AreAnyMultiDeviceFeaturesAllowed`.
pub fn are_any_multi_device_features_allowed(
    pref_service: &PrefService,
    features: &FeatureList,
) -> bool {
    // There is no policy for the multi-device suite as a whole; instead, the
    // suite is allowed if any available subfeature is allowed.
    is_feature_allowed(Feature::kBetterTogetherSuite, pref_service, features)
}

/// `IsFeatureAllowed`.
pub fn is_feature_allowed(
    feature: Feature,
    pref_service: &PrefService,
    features: &FeatureList,
) -> bool {
    match feature {
        Feature::kBetterTogetherSuite => {
            // Note: Does not check sub-features of Phone Hub, since if the top-level
            // Phone Hub feature is prohibited, its sub-features are implicitly
            // prohibited.
            const TOP_LEVEL_FEATURES_IN_SUITE: [Feature; 5] = [
                Feature::kInstantTethering,
                Feature::kMessages,
                Feature::kPhoneHub,
                Feature::kSmartLock,
                Feature::kWifiSync,
            ];
            TOP_LEVEL_FEATURES_IN_SUITE
                .iter()
                .any(|&top_level_feature| {
                    is_feature_allowed(top_level_feature, pref_service, features)
                })
        }

        Feature::kInstantTethering => {
            features.is_enabled(&ash_features::INSTANT_TETHERING)
                && pref_service.get_boolean(INSTANT_TETHERING_ALLOWED_PREF_NAME)
        }

        Feature::kMessages => pref_service.get_boolean(MESSAGES_ALLOWED_PREF_NAME),

        Feature::kSmartLock => pref_service.get_boolean(SMART_LOCK_ALLOWED_PREF_NAME),

        Feature::kPhoneHub => {
            ash_features::is_phone_hub_enabled(features)
                && pref_service.get_boolean(PHONE_HUB_ALLOWED_PREF_NAME)
        }

        Feature::kPhoneHubCameraRoll => {
            ash_features::is_phone_hub_enabled(features)
                && pref_service.get_boolean(PHONE_HUB_CAMERA_ROLL_ALLOWED_PREF_NAME)
        }

        Feature::kPhoneHubNotifications => {
            ash_features::is_phone_hub_enabled(features)
                && pref_service.get_boolean(PHONE_HUB_NOTIFICATIONS_ALLOWED_PREF_NAME)
        }

        Feature::kPhoneHubTaskContinuation => {
            ash_features::is_phone_hub_enabled(features)
                && pref_service.get_boolean(PHONE_HUB_TASK_CONTINUATION_ALLOWED_PREF_NAME)
        }

        Feature::kWifiSync => {
            ash_features::is_wifi_sync_android_enabled(features)
                && pref_service.get_boolean(WIFI_SYNC_ALLOWED_PREF_NAME)
        }

        Feature::kEche => pref_service.get_boolean(ECHE_ALLOWED_PREF_NAME),
    }
}

/// `IsDefaultFeatureEnabledValue`: whether the pref that tracks the enabled
/// state of `feature` still has its registered default.
///
/// # Panics
///
/// Panics for `kWifiSync`, which has no enabled pref (the C++ has `NOTREACHED()`
/// there). It also panics if the pref is not registered.
pub fn is_default_feature_enabled_value(feature: Feature, pref_service: &PrefService) -> bool {
    let path = match feature {
        Feature::kBetterTogetherSuite => BETTER_TOGETHER_SUITE_ENABLED_PREF_NAME,
        Feature::kInstantTethering => INSTANT_TETHERING_ENABLED_PREF_NAME,
        Feature::kMessages => MESSAGES_ENABLED_PREF_NAME,
        Feature::kSmartLock => SMART_LOCK_ENABLED_PREF_NAME,
        Feature::kPhoneHub => PHONE_HUB_ENABLED_PREF_NAME,
        Feature::kPhoneHubCameraRoll => PHONE_HUB_CAMERA_ROLL_ENABLED_PREF_NAME,
        Feature::kPhoneHubNotifications => PHONE_HUB_NOTIFICATIONS_ENABLED_PREF_NAME,
        Feature::kPhoneHubTaskContinuation => PHONE_HUB_TASK_CONTINUATION_ENABLED_PREF_NAME,
        Feature::kWifiSync => panic!("kWifiSync has no enabled pref"),
        Feature::kEche => ECHE_ENABLED_PREF_NAME,
    };
    match pref_service.find_preference(path) {
        Some(pref) => pref.is_default_value(),
        None => panic!("pref {path} is not registered"),
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use std::cell::RefCell;

    use chromium_base::feature::{Feature as BaseFeature, FeatureList};
    use chromium_base::observers::ObserverList;
    use chromium_base::value::Dict;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    use super::*;

    /// An in-memory user pref store. It is the same as the store of
    /// `components_prefs_s2::test_support`, which is built only for that crate's tests.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl PrefStore for MemoryPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }

        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }

        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, key: &str, _flags: u32) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(
            &self,
            _error_delegate: Option<
                Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
            >,
        ) {
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// A feature list with the given overrides. Features that are not listed keep
    /// their default state.
    fn features_with(overrides: &[(&BaseFeature, bool)]) -> FeatureList {
        let mut features = FeatureList::default();
        for (feature, enabled) in overrides {
            features.set_enabled(feature, *enabled);
        }
        features
    }

    /// A pref service with the feature prefs registered, as in the browser.
    fn service() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        register_feature_prefs_on(&registry);
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    #[test]
    fn default_values_of_the_allowed_and_enabled_prefs() {
        let pref_service = service();
        assert!(pref_service.get_boolean(INSTANT_TETHERING_ALLOWED_PREF_NAME));
        assert!(pref_service.get_boolean(MESSAGES_ALLOWED_PREF_NAME));
        assert!(!pref_service.get_boolean(ECHE_ENABLED_PREF_NAME));
        assert!(!pref_service.get_boolean(PHONE_HUB_ENABLED_PREF_NAME));
        assert!(!pref_service.get_boolean(PHONE_HUB_NOTIFICATIONS_ENABLED_PREF_NAME));
        assert!(pref_service.get_boolean(PHONE_HUB_TASK_CONTINUATION_ENABLED_PREF_NAME));
        assert_eq!(
            pref_service.get_integer(ECHE_OVERRIDDEN_SUPPORT_RECEIVED_FROM_PHONE_HUB_PREF_NAME),
            EcheSupportReceivedFromPhoneHub::NotSpecified as i32
        );
    }

    #[test]
    fn feature_is_allowed_only_if_the_feature_flag_and_the_pref_allow_it() {
        let pref_service = service();
        let all_on = features_with(&[
            (&ash_features::INSTANT_TETHERING, true),
            (&ash_features::PHONE_HUB, true),
            (&ash_features::WIFI_SYNC_ANDROID, true),
        ]);
        let all_off = features_with(&[
            (&ash_features::INSTANT_TETHERING, false),
            (&ash_features::PHONE_HUB, false),
            (&ash_features::WIFI_SYNC_ANDROID, false),
        ]);
        assert!(is_feature_allowed(
            Feature::kInstantTethering,
            &pref_service,
            &all_on
        ));
        assert!(is_feature_allowed(
            Feature::kPhoneHub,
            &pref_service,
            &all_on
        ));
        assert!(is_feature_allowed(
            Feature::kWifiSync,
            &pref_service,
            &all_on
        ));
        assert!(!is_feature_allowed(
            Feature::kInstantTethering,
            &pref_service,
            &all_off
        ));
        assert!(!is_feature_allowed(
            Feature::kPhoneHub,
            &pref_service,
            &all_off
        ));
        assert!(!is_feature_allowed(
            Feature::kWifiSync,
            &pref_service,
            &all_off
        ));

        // Features without a flag check only their pref.
        assert!(is_feature_allowed(
            Feature::kMessages,
            &pref_service,
            &all_off
        ));
        assert!(is_feature_allowed(Feature::kEche, &pref_service, &all_off));

        pref_service.set_boolean(MESSAGES_ALLOWED_PREF_NAME, false);
        assert!(!is_feature_allowed(
            Feature::kMessages,
            &pref_service,
            &all_on
        ));
    }

    #[test]
    fn better_together_suite_is_allowed_if_any_subfeature_is_allowed() {
        let pref_service = service();
        let no_flags = features_with(&[
            (&ash_features::INSTANT_TETHERING, false),
            (&ash_features::PHONE_HUB, false),
            (&ash_features::WIFI_SYNC_ANDROID, false),
        ]);
        // Messages is not behind a feature flag and is allowed by default.
        assert!(is_feature_allowed(
            Feature::kBetterTogetherSuite,
            &pref_service,
            &no_flags
        ));
        assert!(are_any_multi_device_features_allowed(
            &pref_service,
            &no_flags
        ));

        pref_service.set_boolean(MESSAGES_ALLOWED_PREF_NAME, false);
        pref_service.set_boolean(SMART_LOCK_ALLOWED_PREF_NAME, false);
        assert!(!is_feature_allowed(
            Feature::kBetterTogetherSuite,
            &pref_service,
            &no_flags
        ));
        assert!(!are_any_multi_device_features_allowed(
            &pref_service,
            &no_flags
        ));

        // Only Phone Hub is allowed here: the flag is on, and its pref allows it.
        let phone_hub_on = features_with(&[
            (&ash_features::INSTANT_TETHERING, false),
            (&ash_features::PHONE_HUB, true),
            (&ash_features::WIFI_SYNC_ANDROID, false),
        ]);
        assert!(is_feature_allowed(
            Feature::kBetterTogetherSuite,
            &pref_service,
            &phone_hub_on
        ));
    }

    #[test]
    fn default_feature_enabled_value_follows_the_pref_state() {
        let pref_service = service();
        assert!(is_default_feature_enabled_value(
            Feature::kMessages,
            &pref_service
        ));
        pref_service.set_boolean(MESSAGES_ENABLED_PREF_NAME, false);
        assert!(!is_default_feature_enabled_value(
            Feature::kMessages,
            &pref_service
        ));
        assert!(is_default_feature_enabled_value(
            Feature::kPhoneHub,
            &pref_service
        ));
    }

    #[test]
    #[should_panic(expected = "kWifiSync has no enabled pref")]
    fn default_feature_enabled_value_for_wifi_sync_panics() {
        let pref_service = service();
        let _ = is_default_feature_enabled_value(Feature::kWifiSync, &pref_service);
    }

    #[test]
    fn register_feature_prefs_registers_the_simple_registry_too() {
        let registry = PrefRegistrySimple::new();
        register_feature_prefs(&registry);
        assert!(registry
            .registry()
            .default_store()
            .get_value(ECHE_ENABLED_PREF_NAME)
            .is_some());
    }
}
