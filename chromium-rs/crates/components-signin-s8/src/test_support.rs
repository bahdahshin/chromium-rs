// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers: an in-memory user pref store, and a service built on it. This
//! is a copy of `components-prefs-s2`'s test support, which is not visible to
//! other crates, with the profile prefs of `SigninPrefs::RegisterProfilePrefs`
//! added. Not a port of a C++ file.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;

use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;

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

/// A service with the preferences that `setup` registers, and an in-memory user
/// store. Returns the store too, so that a test can look at it.
pub fn make_service(setup: impl FnOnce(&PrefRegistry)) -> (Rc<PrefService>, Rc<MemoryPrefStore>) {
    let registry = Rc::new(PrefRegistry::new());
    setup(&registry);
    let store = Rc::new(MemoryPrefStore::default());
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(store.clone()));
    let service = factory.create(registry);
    (service, store)
}

/// The single-account dictionary pref of `SigninPrefsAccessor`.
pub const SIGNIN_ACCOUNT_PREFS: &str = "signin.accounts_metadata_dict";
/// The multi-account list pref of `SigninPrefsAccessor`.
pub const MULTIPLE_ACCOUNTS_METADATA_LIST: &str = "signin.multiple_accounts_metadata_list";

/// Registers the prefs of `SigninPrefs::RegisterProfilePrefs` on `registry`.
///
/// `PrefRegistrySimple` owns its registry and cannot make a service, so the
/// same prefs are registered here, with the same names, defaults and types. The
/// names are private constants of `components-signin-s7` and of
/// `components-signin-s8`, so they are written out.
pub fn register_signin_profile_prefs(registry: &PrefRegistry) {
    registry.register_preference(
        SIGNIN_ACCOUNT_PREFS,
        Value::Dict(Dict::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        MULTIPLE_ACCOUNTS_METADATA_LIST,
        Value::List(Vec::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        components_signin_s1::signin_pref_names::HISTORY_SYNC_SUCCESSIVE_DECLINE_COUNT,
        Value::Int(0),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        components_signin_s1::signin_pref_names::HISTORY_SYNC_LAST_DECLINED_TIMESTAMP,
        Value::String("0".to_string()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Int64,
    );
    registry.register_preference(
        crate::signin_prefs::ACCOUNT_METRICS_NEXT_UNASSIGNED_ID,
        Value::Int(0),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
}

/// A service with the sign-in profile prefs registered, and an in-memory user
/// store.
pub fn make_signin_service() -> (Rc<PrefService>, Rc<MemoryPrefStore>) {
    make_service(register_signin_profile_prefs)
}

/// A service whose recommended pref store is also returned, for the tests of
/// values outside the user store.
pub fn make_signin_service_with_recommended(
) -> (Rc<PrefService>, Rc<MemoryPrefStore>, Rc<MemoryPrefStore>) {
    let registry = Rc::new(PrefRegistry::new());
    register_signin_profile_prefs(&registry);
    let store = Rc::new(MemoryPrefStore::default());
    let recommended = Rc::new(MemoryPrefStore::default());
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(store.clone()));
    factory.set_recommended_prefs(Some(recommended.clone()));
    let service = factory.create(registry);
    (service, store, recommended)
}
