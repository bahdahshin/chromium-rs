// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A user pref store that keeps its values in memory, for the tests of the
//! model files. It stands in for `TestingPrefServiceSyncable`, which is not in
//! the tree as a Rust type.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;

/// A user pref store that keeps its values in memory. It is always loaded.
#[derive(Default)]
pub struct MemoryStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryStore {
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

impl WriteablePrefStore for MemoryStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }
    fn remove_value(&self, key: &str, flags: u32) {
        remove_by_dotted_path(&mut self.values.borrow_mut(), key);
        self.report_value_changed(key, flags);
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
    fn remove_values_by_prefix_silently(&self, _prefix: &str) {
        unreachable!("the tests of the model files never remove a prefix");
    }
}

impl PersistentPrefStore for MemoryStore {
    fn read_only(&self) -> bool {
        false
    }
    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }
    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }
    fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}
    fn schedule_pending_lossy_writes(&self) {}
    fn on_store_deletion_from_disk(&self) {}
    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A service with the preferences that `setup` registers, and an in-memory
/// user store.
pub fn make_prefs_with(setup: impl FnOnce(&PrefRegistry)) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    setup(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryStore::default())));
    factory.create(registry)
}

/// As [`make_prefs_with`], with a managed store that the test fills in, so that
/// a value set in it is a managed value. Returns the managed store too. This
/// is `PrefServiceFactory::set_managed_prefs` with a store that the test
/// writes, as `TestingPrefServiceSimple::SetManagedPref` does.
pub fn make_prefs_with_managed(
    setup: impl FnOnce(&PrefRegistry),
) -> (Rc<PrefService>, Rc<MemoryStore>) {
    let registry = Rc::new(PrefRegistry::new());
    setup(&registry);
    let managed = Rc::new(MemoryStore::default());
    let managed_store: Rc<dyn PrefStore> = managed.clone();
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryStore::default())));
    factory.set_managed_prefs(Some(managed_store));
    (factory.create(registry), managed)
}
