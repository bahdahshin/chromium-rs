// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A stand-in for `DefaultPrefStore` (`components/prefs/default_pref_store.h`).
//!
//! That file is not in this slice, and `PrefRegistry` needs it. This is a
//! small version of the same class, so the registry can work. It is not a
//! port, and it is not counted in PORTED.tsv. Replace it with the real port
//! when that is ported.

use crate::pref_store::{PrefStore, PrefStoreObserver};
use crate::pref_value_map::PrefValueMap;
use crate::{Dict, Value};
use chromium_base::observers::ObserverList;
use std::cell::RefCell;
use std::rc::Rc;

/// The default values of the registered preferences.
#[derive(Default)]
pub struct DefaultPrefStore {
    prefs: RefCell<PrefValueMap>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl DefaultPrefStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the default for `key`. Use `replace_default_value` if there is
    /// already one.
    pub fn set_default_value(&self, key: &str, value: Value) {
        self.prefs.borrow_mut().set_value(key, value);
    }

    /// Replaces the default for `key`, and notifies observers if it changed.
    pub fn replace_default_value(&self, key: &str, value: Value) {
        let changed = self.prefs.borrow_mut().set_value(key, value);
        if changed {
            self.observers.notify(|o| o.on_pref_value_changed(key));
        }
    }

    /// A copy of all defaults, in key order. Stands in for `begin()`/`end()`.
    pub fn values(&self) -> PrefValueMap {
        self.prefs.borrow().clone()
    }
}

impl PrefStore for DefaultPrefStore {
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
        self.prefs.borrow().get_value(key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.prefs.borrow().as_dict()
    }
}
