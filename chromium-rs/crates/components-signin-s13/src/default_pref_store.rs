// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `DefaultPrefStore`, from `components/prefs/default_pref_store.h` and
//! `default_pref_store.cc`.
//!
//! `components-prefs-s1` has a stand-in for this class, which `PrefRegistry`
//! uses. This is the port, with the same behaviour.

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::pref_value_map::PrefValueMap;
use std::cell::RefCell;
use std::rc::Rc;

/// The default values of the registered preferences.
///
/// `GetValue` returns a copy of the value, as the `PrefStore` trait does.
/// The C++ `begin()` and `end()` iterate over the map; [`Self::values`]
/// returns a copy of the whole map instead.
#[derive(Default)]
pub struct DefaultPrefStore {
    prefs: RefCell<PrefValueMap>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl DefaultPrefStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets a `value` for `key`. Should only be called if a value has not been
    /// set yet; otherwise call [`Self::replace_default_value`].
    pub fn set_default_value(&self, key: &str, value: Value) {
        debug_assert!(self.get_value(key).is_none());
        self.prefs.borrow_mut().set_value(key, value);
    }

    /// Replaces the value for `key` with a new value. Should only be called if
    /// a value has already been set; otherwise call
    /// [`Self::set_default_value`]. Observers are notified only if the value
    /// changed.
    pub fn replace_default_value(&self, key: &str, value: Value) {
        debug_assert!(self.get_value(key).is_some());
        // The borrow ends here, before any observer runs.
        let changed = self.prefs.borrow_mut().set_value(key, value);
        if changed {
            self.observers.notify(|o| o.on_pref_value_changed(key));
        }
    }

    /// A copy of all default values, in key order. Stands in for `begin()`
    /// and `end()`.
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct CountingObserver {
        change_count: Cell<i32>,
    }

    impl PrefStoreObserver for CountingObserver {
        fn on_pref_value_changed(&self, _key: &str) {
            self.change_count.set(self.change_count.get() + 1);
        }
    }

    #[test]
    fn notify_pref_value_changed() {
        let pref_store = DefaultPrefStore::new();
        let observer = Rc::new(CountingObserver {
            change_count: Cell::new(0),
        });
        let observer_dyn: Rc<dyn PrefStoreObserver> = observer.clone();
        pref_store.add_observer(&observer_dyn);
        let pref_key = "pref_key";

        // Setting a default value shouldn't send a change notification.
        pref_store.set_default_value(pref_key, Value::String("foo".to_string()));
        assert_eq!(0, observer.change_count.get());

        // Replacing the default value should send a change notification...
        pref_store.replace_default_value(pref_key, Value::String("bar".to_string()));
        assert_eq!(1, observer.change_count.get());

        // But only if the value actually changed.
        pref_store.replace_default_value(pref_key, Value::String("bar".to_string()));
        assert_eq!(1, observer.change_count.get());
    }

    #[test]
    fn values_and_observers() {
        let pref_store = DefaultPrefStore::new();
        assert!(!pref_store.has_observers());
        let observer: Rc<dyn PrefStoreObserver> = Rc::new(CountingObserver {
            change_count: Cell::new(0),
        });
        pref_store.add_observer(&observer);
        assert!(pref_store.has_observers());
        pref_store.remove_observer(&observer);
        assert!(!pref_store.has_observers());

        pref_store.set_default_value("a.b", Value::Int(1));
        assert_eq!(pref_store.get_value("a.b"), Some(Value::Int(1)));
        assert_eq!(pref_store.get_value("missing"), None);
        let dict = pref_store.get_values();
        assert_eq!(dict.len(), 1);
        assert!(pref_store.values().get_value("a.b").is_some());
    }
}
