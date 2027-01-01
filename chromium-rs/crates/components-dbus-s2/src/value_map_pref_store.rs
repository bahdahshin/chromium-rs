// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/prefs/value_map_pref_store.h` and `.cc`.
//!
//! A [`ValueMapPrefStore`] holds its preferences in memory. The C++ class is
//! the base of [`crate::command_line_pref_store::CommandLinePrefStore`], which
//! holds one here by composition.
//!
//! The C++ `base::ObserverList<PrefStore::Observer, true>` is
//! [`chromium_base::observers::ObserverList`]: observers are held weakly, and a
//! notification may add or remove observers. The value of the store is in a
//! `RefCell`, so a `get_mutable_value` visitor must not call the store.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::pref_value_map::PrefValueMap;
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;

/// A preference store whose values are in memory.
#[derive(Default)]
pub struct ValueMapPrefStore {
    prefs: RefCell<PrefValueMap>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl ValueMapPrefStore {
    /// Creates an empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Tells the observers that initialization has completed, as
    /// `NotifyInitializationCompleted` does.
    pub fn notify_initialization_completed(&self) {
        self.observers
            .notify(|observer| observer.on_initialization_completed(true));
    }

    /// Notifies the observers that the value for `key` changed.
    fn notify_value_changed(&self, key: &str) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }
}

impl PrefStore for ValueMapPrefStore {
    fn get_value(&self, key: &str) -> Option<Value> {
        self.prefs.borrow().get_value(key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.prefs.borrow().as_dict()
    }

    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }
}

impl WriteablePrefStore for ValueMapPrefStore {
    /// Sets the value, and notifies the observers if it changed.
    fn set_value(&self, key: &str, value: Value, _flags: u32) {
        let changed = self.prefs.borrow_mut().set_value(key, value);
        if changed {
            self.notify_value_changed(key);
        }
    }

    /// Removes the value, and notifies the observers if there was one.
    fn remove_value(&self, key: &str, _flags: u32) {
        let removed = self.prefs.borrow_mut().remove_value(key);
        if removed {
            self.notify_value_changed(key);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        let mut prefs = self.prefs.borrow_mut();
        match prefs.get_value_mut(key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.notify_value_changed(key);
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        self.prefs.borrow_mut().set_value(key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        self.prefs.borrow_mut().clear_with_prefix(prefix);
    }
}
