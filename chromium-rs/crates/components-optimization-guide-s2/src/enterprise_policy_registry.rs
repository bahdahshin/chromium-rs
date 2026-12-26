// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/optimization_guide/core/feature_registry/enterprise_policy_registry.h`
//! and `enterprise_policy_registry.cc`.
//!
//! The C++ `NoDestructor` singleton is a thread-local here, reached through
//! [`with_instance`]. Each thread has its own registry.

use std::cell::RefCell;

use components_prefs_s1::pref_registry::LOSSY_PREF;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

/// The possible values for the model execution enterprise policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum EnterprisePolicyValue {
    Allow = 0,
    AllowWithoutLogging = 1,
    Disable = 2,
}

impl EnterprisePolicyValue {
    /// The value for a pref integer, or `None` if the integer is not one of
    /// the values of the enum. The C++ casts the integer without a check.
    pub fn from_int(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Allow),
            1 => Some(Self::AllowWithoutLogging),
            2 => Some(Self::Disable),
            _ => None,
        }
    }
}

/// `EnterprisePolicyPref`: configuration for an enterprise policy controlling
/// a model execution feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnterprisePolicyPref {
    /// The full pref path controlling the enterprise policy. It has static
    /// storage duration.
    name: &'static str,
}

impl EnterprisePolicyPref {
    /// `EnterprisePolicyPref(name)`.
    pub fn new(name: &'static str) -> Self {
        Self { name }
    }

    /// `name()`.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// `GetValue`: the current setting of the enterprise policy.
    ///
    /// Returns `None` if the stored integer is not a value of
    /// [`EnterprisePolicyValue`].
    pub fn get_value(&self, pref_service: &PrefService) -> Option<EnterprisePolicyValue> {
        EnterprisePolicyValue::from_int(pref_service.get_integer(self.name))
    }
}

/// `EnterprisePolicyRegistry`: the enterprise policy prefs of the features.
#[derive(Debug, Default)]
pub struct EnterprisePolicyRegistry {
    enterprise_policies: Vec<EnterprisePolicyPref>,
    /// Set to true once `register_profile_prefs` is called. After that it is
    /// too late to call `register`.
    immutable: bool,
}

thread_local! {
    static INSTANCE: RefCell<EnterprisePolicyRegistry> =
        RefCell::new(EnterprisePolicyRegistry::new());
}

/// `GetInstance`: runs `f` with this thread's registry.
pub fn with_instance<R>(f: impl FnOnce(&mut EnterprisePolicyRegistry) -> R) -> R {
    INSTANCE.with(|registry| f(&mut registry.borrow_mut()))
}

impl EnterprisePolicyRegistry {
    /// `EnterprisePolicyRegistry()`.
    pub fn new() -> Self {
        Self {
            enterprise_policies: Vec::new(),
            immutable: false,
        }
    }

    /// `CreateForTesting`: an instance that a test can use in isolation.
    pub fn create_for_testing() -> Self {
        Self::new()
    }

    /// `Register`: registers an enterprise policy pref. Features register
    /// themselves in `feature_registration.cc`.
    ///
    /// The pref is not in the pref service until `register_profile_prefs` is
    /// called.
    ///
    /// # Panics
    ///
    /// Panics if `register_profile_prefs` was already called, or if a policy
    /// with the same name is already registered. These are the C++ `CHECK`s.
    pub fn register(&mut self, name: &'static str) -> EnterprisePolicyPref {
        // We shouldn't be registering new policies after the prefs have been
        // registered in the pref service.
        assert!(
            !self.immutable,
            "Register called after RegisterProfilePrefs"
        );
        for policy in &self.enterprise_policies {
            // Make sure there isn't already an enterprise policy with that name.
            assert!(policy.name() != name, "duplicate enterprise policy");
        }
        self.enterprise_policies
            .push(EnterprisePolicyPref::new(name));
        EnterprisePolicyPref::new(name)
    }

    /// `RegisterProfilePrefs`: registers all the prefs this registry holds in
    /// `registry`, with the default value `kAllow`. After this call,
    /// `register` panics.
    pub fn register_profile_prefs(&mut self, registry: &PrefRegistrySimple) {
        for policy in &self.enterprise_policies {
            registry.register_integer_pref(
                policy.name(),
                EnterprisePolicyValue::Allow as i32,
                LOSSY_PREF,
            );
        }
        // From that point on, it is too late to modify the registry, as the
        // prefs would not get registered.
        self.immutable = true;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    use super::*;

    /// A user store that keeps its values in memory. It is the same as the
    /// `MemoryPrefStore` of components-prefs-s2, which is private to that crate.
    #[derive(Default)]
    struct MemoryUserStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for MemoryUserStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryUserStore {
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

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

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

    impl PersistentPrefStore for MemoryUserStore {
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

    #[test]
    fn register() {
        let pref_registry = PrefRegistrySimple::new();
        let mut registry = EnterprisePolicyRegistry::create_for_testing();
        registry.register("pref_name");
        registry.register_profile_prefs(&pref_registry);
        // The default value should be Allow.
        assert_eq!(
            Some(0),
            pref_registry
                .registry()
                .default_values()
                .get_integer("pref_name")
        );
        assert_eq!(
            Some(EnterprisePolicyValue::Allow),
            EnterprisePolicyValue::from_int(0)
        );
    }

    #[test]
    #[should_panic(expected = "Register called after RegisterProfilePrefs")]
    fn register_after_profile_prefs_panics() {
        let pref_registry = PrefRegistrySimple::new();
        let mut registry = EnterprisePolicyRegistry::create_for_testing();
        registry.register_profile_prefs(&pref_registry);
        registry.register("pref_name");
    }

    #[test]
    #[should_panic(expected = "duplicate enterprise policy")]
    fn register_duplicate_panics() {
        let mut registry = EnterprisePolicyRegistry::create_for_testing();
        registry.register("pref_name");
        registry.register("pref_name");
    }

    /// `GetValue`. The default is registered on the `PrefRegistry` directly,
    /// because `PrefRegistrySimple` keeps its registry private and cannot give
    /// it to a `PrefService`. The `Register` test covers `RegisterProfilePrefs`.
    #[test]
    fn get_value() {
        let mut registry = EnterprisePolicyRegistry::create_for_testing();
        let enterprise_policy = registry.register("pref_name");
        let pref_registry = Rc::new(PrefRegistry::new());
        // The default is kAllow, which is 0.
        pref_registry.register_preference(
            "pref_name",
            Value::Int(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryUserStore::default())));
        let pref_service = factory.create(pref_registry);

        assert_eq!(
            Some(EnterprisePolicyValue::Allow),
            enterprise_policy.get_value(&pref_service)
        );
        // kAllowWithoutLogging is 1.
        pref_service.set_integer("pref_name", 1);
        assert_eq!(
            Some(EnterprisePolicyValue::AllowWithoutLogging),
            enterprise_policy.get_value(&pref_service)
        );
    }
}
