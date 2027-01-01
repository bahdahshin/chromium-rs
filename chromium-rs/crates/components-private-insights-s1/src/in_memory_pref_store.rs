// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `InMemoryPrefStore`, from `components/prefs/in_memory_pref_store.h` and
//! `.cc`.
//!
//! A light-weight store that keeps its preferences in memory. It is a
//! `PersistentPrefStore` only because `PrefService` needs that type. It has no
//! disk, so reads and writes finish at once.

use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::pref_value_map::PrefValueMap;
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s1::{Dict, Value};
use std::cell::RefCell;
use std::rc::Rc;

/// A preference store that is kept in memory only.
#[derive(Default)]
pub struct InMemoryPrefStore {
    /// The preference values.
    prefs: RefCell<PrefValueMap>,
    /// The observers, in the order they were added. Observers may be added or
    /// removed while they are notified, as `ObserverList` with reentrancy
    /// allows, so the list is copied before each notification.
    observers: RefCell<Vec<Rc<dyn PrefStoreObserver>>>,
}

impl InMemoryPrefStore {
    /// `InMemoryPrefStore()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `ReportValueChanged`: tells every observer that `key` changed. The
    /// observers are called with no borrow held, so they may call back into
    /// this store. An observer that is removed by an earlier call of the same
    /// notification is not called, as with `ObserverList`. An observer added
    /// during the notification is not called in it.
    fn notify_value_changed(&self, key: &str) {
        let observers: Vec<Rc<dyn PrefStoreObserver>> = self.observers.borrow().clone();
        for observer in observers {
            let still_registered = self
                .observers
                .borrow()
                .iter()
                .any(|existing| Rc::ptr_eq(existing, &observer));
            if still_registered {
                observer.on_pref_value_changed(key);
            }
        }
    }
}

impl PrefStore for InMemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.borrow_mut().push(Rc::clone(observer));
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers
            .borrow_mut()
            .retain(|existing| !Rc::ptr_eq(existing, observer));
    }

    fn has_observers(&self) -> bool {
        !self.observers.borrow().is_empty()
    }

    fn is_initialization_complete(&self) -> bool {
        true
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        self.prefs.borrow().get_value(key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.prefs.borrow().as_dict()
    }
}

impl WriteablePrefStore for InMemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        let changed = self.prefs.borrow_mut().set_value(key, value);
        if changed {
            self.report_value_changed(key, flags);
        }
    }

    fn remove_value(&self, key: &str, flags: u32) {
        let removed = self.prefs.borrow_mut().remove_value(key);
        if removed {
            self.report_value_changed(key, flags);
        }
    }

    /// `GetMutableValue`. `visit` runs while the values are borrowed, so it
    /// must not call back into this store.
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

impl PersistentPrefStore for InMemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    /// `ReadPrefsAsync`. The delegate is dropped, as C++ deletes it, and no
    /// error is reported.
    fn read_prefs_async(&self, error_delegate: Option<Box<dyn ReadErrorDelegate>>) {
        drop(error_delegate);
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn is_in_memory_pref_store(&self) -> bool {
        true
    }

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_prefs_s1::writeable_pref_store::DEFAULT_PREF_WRITE_FLAGS;
    use std::cell::Cell;

    const TEST_PREF: &str = "test.pref";

    /// `PrefStoreObserverMock`: records the keys that changed.
    struct ObserverMock {
        changed_keys: RefCell<Vec<String>>,
    }

    impl ObserverMock {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                changed_keys: RefCell::new(Vec::new()),
            })
        }

        /// `VerifyAndResetChangedKey`: checks that exactly `expected` changed,
        /// then clears the list.
        fn verify_and_reset_changed_key(&self, expected: &str) {
            assert_eq!(vec![expected.to_string()], *self.changed_keys.borrow());
            self.changed_keys.borrow_mut().clear();
        }
    }

    impl PrefStoreObserver for ObserverMock {
        fn on_pref_value_changed(&self, key: &str) {
            self.changed_keys.borrow_mut().push(key.to_string());
        }
    }

    fn as_observer(mock: &Rc<ObserverMock>) -> Rc<dyn PrefStoreObserver> {
        Rc::clone(mock) as Rc<dyn PrefStoreObserver>
    }

    #[test]
    fn set_get_value() {
        let store = InMemoryPrefStore::new();
        assert_eq!(None, store.get_value(TEST_PREF));
        let mut visited = false;
        assert!(!store.get_mutable_value(TEST_PREF, &mut |_| visited = true));
        assert!(!visited);

        store.set_value(TEST_PREF, Value::from(42), DEFAULT_PREF_WRITE_FLAGS);
        assert_eq!(Some(Value::from(42)), store.get_value(TEST_PREF));
        let mut seen = None;
        assert!(store.get_mutable_value(TEST_PREF, &mut |value| seen = Some(value.clone())));
        assert_eq!(Some(Value::from(42)), seen);

        store.remove_value(TEST_PREF, DEFAULT_PREF_WRITE_FLAGS);
        assert_eq!(None, store.get_value(TEST_PREF));
        assert!(!store.get_mutable_value(TEST_PREF, &mut |_| {}));
    }

    #[test]
    fn get_mutable_value_changes_the_stored_value() {
        let store = InMemoryPrefStore::new();
        store.set_value(TEST_PREF, Value::from(1), DEFAULT_PREF_WRITE_FLAGS);
        assert!(store.get_mutable_value(TEST_PREF, &mut |value| *value = Value::from(7)));
        assert_eq!(Some(Value::from(7)), store.get_value(TEST_PREF));
    }

    #[test]
    fn get_set_observer() {
        let store = InMemoryPrefStore::new();
        let observer = ObserverMock::new();
        let observer_dyn = as_observer(&observer);
        // Starts with no observers.
        assert!(!store.has_observers());

        // Add one.
        store.add_observer(&observer_dyn);
        assert!(store.has_observers());

        // Remove only observer.
        store.remove_observer(&observer_dyn);
        assert!(!store.has_observers());
    }

    #[test]
    fn call_observer() {
        let store = InMemoryPrefStore::new();
        let observer = ObserverMock::new();
        let observer_dyn = as_observer(&observer);
        // With observer included.
        store.add_observer(&observer_dyn);

        // Triggers on SetValue.
        store.set_value(TEST_PREF, Value::from(42), DEFAULT_PREF_WRITE_FLAGS);
        observer.verify_and_reset_changed_key(TEST_PREF);

        // And RemoveValue.
        store.remove_value(TEST_PREF, DEFAULT_PREF_WRITE_FLAGS);
        observer.verify_and_reset_changed_key(TEST_PREF);

        // But not SetValueSilently.
        store.set_value_silently(TEST_PREF, Value::from(42), DEFAULT_PREF_WRITE_FLAGS);
        assert!(observer.changed_keys.borrow().is_empty());

        // On multiple RemoveValues only the first one triggers observer.
        store.remove_value(TEST_PREF, DEFAULT_PREF_WRITE_FLAGS);
        observer.verify_and_reset_changed_key(TEST_PREF);
        store.remove_value(TEST_PREF, DEFAULT_PREF_WRITE_FLAGS);
        assert!(observer.changed_keys.borrow().is_empty());

        // Doesn't make call on removed observers.
        store.remove_observer(&observer_dyn);
        store.set_value(TEST_PREF, Value::from(42), DEFAULT_PREF_WRITE_FLAGS);
        store.remove_value(TEST_PREF, DEFAULT_PREF_WRITE_FLAGS);
        assert!(observer.changed_keys.borrow().is_empty());
    }

    #[test]
    fn set_value_with_the_same_value_does_not_notify() {
        let store = InMemoryPrefStore::new();
        let observer = ObserverMock::new();
        store.add_observer(&as_observer(&observer));
        store.set_value(TEST_PREF, Value::from(42), DEFAULT_PREF_WRITE_FLAGS);
        observer.verify_and_reset_changed_key(TEST_PREF);
        store.set_value(TEST_PREF, Value::from(42), DEFAULT_PREF_WRITE_FLAGS);
        assert!(observer.changed_keys.borrow().is_empty());
    }

    #[test]
    fn report_value_changed_notifies_even_without_a_change() {
        let store = InMemoryPrefStore::new();
        let observer = ObserverMock::new();
        store.add_observer(&as_observer(&observer));
        store.report_value_changed(TEST_PREF, DEFAULT_PREF_WRITE_FLAGS);
        observer.verify_and_reset_changed_key(TEST_PREF);
    }

    /// An observer that removes itself and adds another one while it is being
    /// notified. The change made during the notification is seen by the copy
    /// of the list, not by the list that changes.
    struct ReentrantObserver {
        store: Rc<InMemoryPrefStore>,
        me: RefCell<Option<Rc<dyn PrefStoreObserver>>>,
        calls: Cell<u32>,
    }

    impl PrefStoreObserver for ReentrantObserver {
        fn on_pref_value_changed(&self, _key: &str) {
            self.calls.set(self.calls.get() + 1);
            if let Some(me) = self.me.borrow().as_ref() {
                self.store.remove_observer(me);
            }
            // Reads the store while it is notifying: no borrow is held.
            let _ = self.store.get_value(TEST_PREF);
        }
    }

    #[test]
    fn observer_can_call_back_into_the_store_while_notified() {
        let store = Rc::new(InMemoryPrefStore::new());
        let observer = Rc::new(ReentrantObserver {
            store: Rc::clone(&store),
            me: RefCell::new(None),
            calls: Cell::new(0),
        });
        let observer_dyn: Rc<dyn PrefStoreObserver> = observer.clone();
        *observer.me.borrow_mut() = Some(Rc::clone(&observer_dyn));
        store.add_observer(&observer_dyn);
        store.set_value(TEST_PREF, Value::from(1), DEFAULT_PREF_WRITE_FLAGS);
        assert_eq!(1, observer.calls.get());
        assert!(!store.has_observers());
        store.set_value(TEST_PREF, Value::from(2), DEFAULT_PREF_WRITE_FLAGS);
        assert_eq!(1, observer.calls.get());
    }

    /// An observer that removes another observer while it is notified.
    struct RemovingObserver {
        store: Rc<InMemoryPrefStore>,
        victim: Rc<dyn PrefStoreObserver>,
    }

    impl PrefStoreObserver for RemovingObserver {
        fn on_pref_value_changed(&self, _key: &str) {
            self.store.remove_observer(&self.victim);
        }
    }

    #[test]
    fn observer_removed_during_notification_is_not_called() {
        let store = Rc::new(InMemoryPrefStore::new());
        let victim = ObserverMock::new();
        let victim_dyn = as_observer(&victim);
        let remover: Rc<dyn PrefStoreObserver> = Rc::new(RemovingObserver {
            store: Rc::clone(&store),
            victim: Rc::clone(&victim_dyn),
        });
        store.add_observer(&remover);
        store.add_observer(&victim_dyn);
        store.set_value(TEST_PREF, Value::from(1), DEFAULT_PREF_WRITE_FLAGS);
        assert!(victim.changed_keys.borrow().is_empty());
    }

    #[test]
    fn initialization() {
        let store = InMemoryPrefStore::new();
        assert!(store.is_initialization_complete());
    }

    #[test]
    fn read_only() {
        let store = InMemoryPrefStore::new();
        assert!(!store.read_only());
    }

    #[test]
    fn get_read_error() {
        let store = InMemoryPrefStore::new();
        assert_eq!(PrefReadError::None, store.get_read_error());
    }

    #[test]
    fn read_prefs() {
        let store = InMemoryPrefStore::new();
        assert_eq!(PrefReadError::None, store.read_prefs());
    }

    #[test]
    fn read_prefs_async_drops_the_delegate_without_reporting() {
        struct Delegate(Rc<Cell<bool>>);
        impl Drop for Delegate {
            fn drop(&mut self) {
                self.0.set(true);
            }
        }
        impl ReadErrorDelegate for Delegate {
            fn on_error(&self, _error: PrefReadError) {
                panic!("no error is reported by an in-memory store");
            }
        }
        let dropped = Rc::new(Cell::new(false));
        let store = InMemoryPrefStore::new();
        store.read_prefs_async(Some(Box::new(Delegate(Rc::clone(&dropped)))));
        assert!(dropped.get());
    }

    #[test]
    fn commit_pending_write_with_callback() {
        // `TestCommitPendingWriteWithCallback`: the reply runs on the queue
        // after the task environment runs its tasks.
        let store = InMemoryPrefStore::new();
        let queue = chromium_base::task::TaskQueue::default();
        let replied = Rc::new(Cell::new(false));
        let replied_in_task = Rc::clone(&replied);
        store.commit_pending_write(
            Some(Box::new(move || replied_in_task.set(true))),
            None,
            &queue,
        );
        assert!(!replied.get());
        queue.run_until_idle();
        assert!(replied.get());
    }

    #[test]
    fn is_in_memory_pref_store() {
        let store = InMemoryPrefStore::new();
        assert!(store.is_in_memory_pref_store());
        assert!(!store.has_read_error_delegate());
        assert!(store.get_filter().is_none());
    }

    #[test]
    fn remove_values_by_prefix() {
        let store = InMemoryPrefStore::new();
        let prefix = "pref";
        let subpref_name1 = "pref.a";
        let subpref_name2 = "pref.b";
        let other_name = "other";

        store.set_value(subpref_name1, Value::from(42), DEFAULT_PREF_WRITE_FLAGS);
        store.set_value(subpref_name2, Value::from(42), DEFAULT_PREF_WRITE_FLAGS);
        store.set_value(other_name, Value::from(42), DEFAULT_PREF_WRITE_FLAGS);

        store.remove_values_by_prefix_silently(prefix);
        assert_eq!(None, store.get_value(subpref_name1));
        assert_eq!(None, store.get_value(subpref_name2));
        assert!(store.get_value(other_name).is_some());
    }

    #[test]
    fn get_values_returns_every_value() {
        let store = InMemoryPrefStore::new();
        store.set_value("a", Value::from(1), DEFAULT_PREF_WRITE_FLAGS);
        store.set_value("b", Value::from("x"), DEFAULT_PREF_WRITE_FLAGS);
        let values = store.get_values();
        assert_eq!(2, values.len());
        assert_eq!(Some(&Value::from(1)), values.get("a"));
        assert_eq!(Some(&Value::from("x")), values.get("b"));
    }
}
