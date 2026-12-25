// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `PrefStore` and its observer, from `components/prefs/pref_store.h`.

use crate::Dict;
use crate::Value;
use std::rc::Rc;

/// `PrefStore::Observer`. Both methods do nothing unless overridden.
pub trait PrefStoreObserver {
    /// Called when the value for `key` in the store changes.
    fn on_pref_value_changed(&self, _key: &str) {}
    /// Called when the store is fully initialized.
    fn on_initialization_completed(&self, _succeeded: bool) {}
}

/// `PrefStore`: a source of preference values.
///
/// `get_value` returns a copy, since a store may keep its values behind a
/// `RefCell`. Stores are shared as `Rc<dyn PrefStore>`, as the C++ uses
/// `scoped_refptr<PrefStore>`.
pub trait PrefStore {
    /// Adds an observer. Stores that never change do nothing.
    fn add_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}

    /// Removes an observer. Stores that never change do nothing.
    fn remove_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}

    /// Whether any observer is added. Stores that never change have none.
    fn has_observers(&self) -> bool {
        false
    }

    /// Whether all asynchronous initialization is complete.
    fn is_initialization_complete(&self) -> bool {
        true
    }

    /// The value for `key`, or `None` if the store has no value for it.
    fn get_value(&self, key: &str) -> Option<Value>;

    /// All values in the store.
    fn get_values(&self) -> Dict;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Empty;

    impl PrefStore for Empty {
        fn get_value(&self, _key: &str) -> Option<Value> {
            None
        }
        fn get_values(&self) -> Dict {
            Dict::new()
        }
    }

    struct Counting(Cell<u32>);

    impl PrefStoreObserver for Counting {
        fn on_pref_value_changed(&self, _key: &str) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn defaults_describe_a_store_that_never_changes() {
        let store = Empty;
        let observer: Rc<dyn PrefStoreObserver> = Rc::new(Counting(Cell::new(0)));
        store.add_observer(&observer);
        store.remove_observer(&observer);
        assert!(!store.has_observers());
        assert!(store.is_initialization_complete());
    }

    #[test]
    fn default_observer_methods_do_nothing() {
        let counting = Counting(Cell::new(0));
        counting.on_initialization_completed(true);
        counting.on_pref_value_changed("a");
        assert_eq!(1, counting.0.get());
    }
}
