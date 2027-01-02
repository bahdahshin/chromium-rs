// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test support: a profile pref service with an in-memory user store, which
//! stands in for `TestingPrefServiceSimple`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::value::{Dict, Value};
use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;

/// A user store that keeps its values in memory. It is always loaded. Its
/// values are kept by their full key, so that a key with dots is one entry.
#[derive(Default)]
pub struct MemoryPrefStore {
    values: RefCell<Dict>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}

    fn remove_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}

    fn get_value(&self, key: &str) -> Option<Value> {
        self.values.borrow().get(key).cloned()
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
        self.values.borrow_mut().remove(key);
        self.report_value_changed(key, flags);
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match self.values.borrow_mut().get_mut(key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, _key: &str, _flags: u32) {}

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        self.values.borrow_mut().insert(key.to_string(), value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        self.values.borrow_mut().retain(|key, _| key != prefix);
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

    fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

    fn commit_pending_write(
        &self,
        _reply_callback: Option<Box<dyn FnOnce()>>,
        _synchronous_done_callback: Option<Box<dyn FnOnce()>>,
        _task_queue: &chromium_base::task::TaskQueue,
    ) {
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A profile pref service with the preferences that `register` adds, and an
/// in-memory user store.
pub fn make_prefs(register: impl FnOnce(&PrefRegistry)) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    register(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}
