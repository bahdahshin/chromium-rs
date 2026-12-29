// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers: an in-memory user pref store, and a service built on it. Not a
//! port of a C++ file. The C++ tests use `TestingPrefServiceSimple`, whose
//! helpers in `components-prefs-s2` are only compiled for that crate's tests.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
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
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};

/// An in-memory user pref store that keeps its values in a dictionary.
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

    fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

    fn commit_pending_write(
        &self,
        _reply_callback: Option<Box<dyn FnOnce()>>,
        _synchronous_done_callback: Option<Box<dyn FnOnce()>>,
        _task_queue: &TaskQueue,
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
    (factory.create(registry), store)
}

/// The SHA-1 of the reference implementation, for the `ObsoletePrimitives` that
/// the tests give to the code under test. The MD5 and HMAC-SHA-1 functions are
/// not used by these tests, so they are not implemented here and panic if
/// called.
pub struct ReferenceObsoletePrimitives;

/// A SHA-1 that collects its input, and computes the digest at the end.
struct ReferenceSha1 {
    data: Vec<u8>,
}

impl HashState for ReferenceSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        crypto_s1::reference::digest(crypto_s1::reference::Alg::Sha1, &self.data)
    }

    fn digest_size(&self) -> usize {
        20
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 {
            data: self.data.clone(),
        })
    }
}

impl ObsoletePrimitives for ReferenceObsoletePrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 { data: Vec::new() })
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by these tests")
    }
}
