// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/settings/device_settings_cache.{h,cc}`.
//!
//! The C++ `COMPONENT_EXPORT` macros and the `BUILDFLAG(IS_CHROMEOS)` check are
//! not needed here.

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::value::Value;
use chromium_proto::components::policy::proto::device_management_backend::PolicyData;
use chromium_proto::wire::Message;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

/// `device_settings_cache::prefs::kDeviceSettingsCache`.
pub const DEVICE_SETTINGS_CACHE: &str = "signed_settings_cache";

/// `device_settings_cache::RegisterPrefs`: the default is the string "invalid".
pub fn register_prefs(registry: &PrefRegistrySimple) {
    registry.register_string_pref(DEVICE_SETTINGS_CACHE, "invalid", NO_REGISTRATION_FLAGS);
}

/// `RegisterPrefs` on a [`PrefRegistry`] that a [`PrefService`] is built from.
/// It registers the same preference as [`register_prefs`].
pub fn register_prefs_in(registry: &PrefRegistry) {
    registry.register_preference(
        DEVICE_SETTINGS_CACHE,
        Value::String("invalid".to_owned()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
}

/// `device_settings_cache::PolicyDataToString`: the serialized policy as base64.
pub fn policy_data_to_string(policy: &PolicyData) -> String {
    base64_encode(&policy.encode())
}

/// `device_settings_cache::Store`. Returns `false` when there is no local
/// state. The policy is saved as base64 text.
pub fn store(policy: &PolicyData, local_state: Option<&PrefService>) -> bool {
    let Some(local_state) = local_state else {
        return false;
    };
    local_state.set_string(DEVICE_SETTINGS_CACHE, &policy_data_to_string(policy));
    true
}

/// `device_settings_cache::Retrieve`: fills `policy` with the saved policy, as
/// [`retrieve_into`] does, and returns `None` when that returns `false`.
pub fn retrieve(local_state: Option<&PrefService>) -> Option<PolicyData> {
    let mut policy = PolicyData::default();
    retrieve_into(&mut policy, local_state).then_some(policy)
}

/// `device_settings_cache::Retrieve(policy, local_state)`. Returns `false` when
/// there is no local state, when the text is not base64 (which is normal on
/// first boot), or when the bytes do not parse as a full policy.
///
/// As `PolicyData::ParseFromString` does, `policy` is cleared first, and then
/// it keeps the fields that were parsed before a failure.
pub fn retrieve_into(policy: &mut PolicyData, local_state: Option<&PrefService>) -> bool {
    let Some(local_state) = local_state else {
        return false;
    };
    let encoded = local_state.get_string(DEVICE_SETTINGS_CACHE);
    let Some(policy_string) = base64_decode(&encoded) else {
        // This is normal and happens on first boot. The C++ `VLOG(1)` message
        // is not written.
        return false;
    };
    parse_from_string(policy, &policy_string)
}

/// `ParseFromString`: clears `policy`, then merges `data` into it. Returns
/// whether the whole of `data` parsed and the message is initialized.
fn parse_from_string(policy: &mut PolicyData, data: &[u8]) -> bool {
    *policy = PolicyData::default();
    let parsed = policy.merge_partial(data).is_ok();
    parsed && policy.is_initialized()
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use chromium_base::observers::ObserverList;
    use chromium_base::value::Dict;
    use chromium_proto::components::policy::proto::chrome_device_policy::{
        AllowNewUsersProto, ChromeDeviceSettingsProto,
    };
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_registry::PrefRegistry;
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service::PrefService;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::cell::RefCell;

    // An in-memory user pref store that is always loaded, as the one in
    // `components-prefs-s2` test support, which is private to that crate.

    use super::*;

    /// The policy of `TestingPrefServiceSimple` test: the policy type, and a
    /// settings value that does not allow new users.
    fn policy() -> PolicyData {
        let settings = ChromeDeviceSettingsProto {
            allow_new_users: Some(AllowNewUsersProto {
                allow_new_users: Some(false),
                ..Default::default()
            }),
            ..Default::default()
        };
        PolicyData {
            policy_type: Some("google/chromeos/device".to_owned()),
            policy_value: Some(settings.encode()),
            ..Default::default()
        }
    }

    /// A user pref store that keeps its values in memory. It is always loaded.
    #[derive(Default)]
    pub struct MemoryPrefStore {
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
            // Only a value that was there is a change, as in the C++ stores.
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

    /// The local state, with the device settings cache registered and an
    /// in-memory user store.
    fn local_state() -> Rc<PrefService> {
        let registry = PrefRegistry::new();
        register_prefs_in(&registry);
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(Rc::new(registry))
    }

    #[test]
    fn basic() {
        let local_state = local_state();
        assert!(store(&policy(), Some(&local_state)));

        let mut policy_out = PolicyData::default();
        assert!(retrieve_into(&mut policy_out, Some(&local_state)));
        assert!(policy_out.policy_type.is_some());
        let value = policy_out.policy_value.clone().unwrap_or_default();
        assert!(policy_out.policy_value.is_some());

        let settings = ChromeDeviceSettingsProto::decode_partial(&value).ok();
        let allow_new_users = settings.and_then(|settings| settings.allow_new_users);
        assert_eq!(
            allow_new_users.and_then(|allow| allow.allow_new_users),
            Some(false)
        );
    }

    #[test]
    fn corrupt_data() {
        let local_state = local_state();
        assert!(store(&policy(), Some(&local_state)));
        local_state.set_string(DEVICE_SETTINGS_CACHE, "blaaa");

        let mut policy_out = PolicyData::default();
        assert!(!retrieve_into(&mut policy_out, Some(&local_state)));
        assert!(retrieve(Some(&local_state)).is_none());
    }

    #[test]
    fn partial_parse_keeps_fields_read_before_a_failure() {
        let local_state = local_state();
        // A complete policy type followed by bytes that are not a valid field.
        let mut data = PolicyData {
            policy_type: Some("google/chromeos/device".to_owned()),
            ..Default::default()
        }
        .encode();
        data.extend_from_slice(&[0xff, 0xff, 0xff]);
        local_state.set_string(DEVICE_SETTINGS_CACHE, &base64_encode(&data));

        // The caller's policy is cleared, then gets the fields parsed before the
        // failure, and the result is false.
        let mut policy_out = PolicyData {
            policy_value: Some(vec![1, 2, 3]),
            ..Default::default()
        };
        assert!(!retrieve_into(&mut policy_out, Some(&local_state)));
        assert_eq!(
            policy_out.policy_type.as_deref(),
            Some("google/chromeos/device")
        );
        assert_eq!(policy_out.policy_value, None);
    }

    #[test]
    fn no_local_state_stores_and_retrieves_nothing() {
        assert!(!store(&policy(), None));
        let mut policy_out = PolicyData::default();
        assert!(!retrieve_into(&mut policy_out, None));
        assert!(retrieve(None).is_none());
    }
}
