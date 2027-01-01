// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `WrapWithPrefixPrefStore`, from `components/prefs/wrap_with_prefix_pref_store.h`
//! and `wrap_with_prefix_pref_store.cc`.
//!
//! The store gives the keys of another store a prefix. Keys without the prefix
//! are not visible through it.
//!
//! The C++ destructor removes the store from the observers of the target. Here
//! the target holds only weak references to its observers, so a dropped store
//! is skipped from then on, and nothing is removed.

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::find_by_dotted_path;
use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use std::cell::RefCell;
use std::rc::Rc;

/// A `PersistentPrefStore` whose keys are all under `path_prefix.`.
///
/// The store is always shared as `Rc`: it observes its target, and the
/// target calls it back.
pub struct WrapWithPrefixPrefStore {
    target_pref_store: Rc<dyn PersistentPrefStore>,
    /// `path_prefix` followed by a dot.
    dotted_prefix: String,
    observers: ObserverList<dyn PrefStoreObserver>,
    /// `None` until `read_prefs_async` is called. `Some(None)` when it was
    /// called with no delegate, as in C++, where the stored pointer is null.
    read_error_delegate: RefCell<Option<Option<Rc<dyn ReadErrorDelegate>>>>,
}

impl WrapWithPrefixPrefStore {
    /// Creates the store and makes it an observer of `target_pref_store`.
    pub fn new(target_pref_store: Rc<dyn PersistentPrefStore>, path_prefix: &str) -> Rc<Self> {
        let store = Rc::new(Self {
            target_pref_store,
            dotted_prefix: format!("{path_prefix}."),
            observers: ObserverList::default(),
            read_error_delegate: RefCell::new(None),
        });
        let as_observer: Rc<dyn PrefStoreObserver> = store.clone();
        store.target_pref_store.add_observer(&as_observer);
        store
    }

    fn add_dotted_prefix(&self, path: &str) -> String {
        format!("{}{path}", self.dotted_prefix)
    }

    /// `path` without the prefix. The caller checks that it has the prefix.
    fn remove_dotted_prefix<'a>(&self, path: &'a str) -> &'a str {
        assert!(self.has_dotted_prefix(path));
        &path[self.dotted_prefix.len()..]
    }

    fn has_dotted_prefix(&self, path: &str) -> bool {
        path.starts_with(&self.dotted_prefix)
    }
}

impl PrefStore for WrapWithPrefixPrefStore {
    fn get_value(&self, key: &str) -> Option<Value> {
        self.target_pref_store
            .get_value(&self.add_dotted_prefix(key))
    }

    /// The values under the prefix, without it. Empty if there are none.
    fn get_values(&self) -> Dict {
        let values = self.target_pref_store.get_values();
        // The prefix without its dot.
        let prefix = &self.dotted_prefix[..self.dotted_prefix.len() - 1];
        find_by_dotted_path(&values, prefix)
            .and_then(Value::as_dict)
            .cloned()
            .unwrap_or_default()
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

    fn is_initialization_complete(&self) -> bool {
        self.target_pref_store.is_initialization_complete()
    }
}

impl WriteablePrefStore for WrapWithPrefixPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.target_pref_store
            .set_value(&self.add_dotted_prefix(key), value, flags);
    }

    fn set_value_silently(&self, key: &str, value: Value, flags: u32) {
        self.target_pref_store
            .set_value_silently(&self.add_dotted_prefix(key), value, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        self.target_pref_store
            .remove_value(&self.add_dotted_prefix(key), flags);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        self.target_pref_store
            .remove_values_by_prefix_silently(&self.add_dotted_prefix(prefix));
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        self.target_pref_store
            .get_mutable_value(&self.add_dotted_prefix(key), visit)
    }

    fn report_value_changed(&self, key: &str, flags: u32) {
        self.target_pref_store
            .report_value_changed(&self.add_dotted_prefix(key), flags);
    }
}

impl PersistentPrefStore for WrapWithPrefixPrefStore {
    fn read_only(&self) -> bool {
        self.target_pref_store.read_only()
    }

    fn get_read_error(&self) -> PrefReadError {
        self.target_pref_store.get_read_error()
    }

    fn read_prefs(&self) -> PrefReadError {
        // The target pref store should have been initialized before this
        // store reads, or its initialization should have failed.
        assert!(
            self.target_pref_store.is_initialization_complete()
                || self.target_pref_store.get_read_error() != PrefReadError::None
        );
        self.target_pref_store.get_read_error()
    }

    fn read_prefs_async(&self, error_delegate: Option<Box<dyn ReadErrorDelegate>>) {
        // The target pref store should either have been initialized or have an
        // ongoing read.
        assert!(
            self.is_initialization_complete()
                || self.get_read_error() != PrefReadError::None
                || self.target_pref_store.has_read_error_delegate()
        );
        let delegate: Option<Rc<dyn ReadErrorDelegate>> = error_delegate.map(Rc::from);
        *self.read_error_delegate.borrow_mut() = Some(delegate.clone());
        let read_error = self.get_read_error();
        if let (true, Some(delegate)) = (read_error != PrefReadError::None, delegate) {
            delegate.on_error(read_error);
        }
    }

    fn schedule_pending_lossy_writes(&self) {
        // This store is only a wrapper and relies on the target pref store being
        // independently notified of this.
    }

    fn on_store_deletion_from_disk(&self) {
        // This store is only a wrapper and relies on the target pref store being
        // independently notified of this.
    }

    fn has_read_error_delegate(&self) -> bool {
        self.read_error_delegate.borrow().is_some()
    }
}

impl PrefStoreObserver for WrapWithPrefixPrefStore {
    fn on_pref_value_changed(&self, key: &str) {
        if !self.has_dotted_prefix(key) {
            return;
        }
        let original_key = self.remove_dotted_prefix(key);
        self.observers
            .notify(|observer| observer.on_pref_value_changed(original_key));
    }

    fn on_initialization_completed(&self, succeeded: bool) {
        let read_error = self.get_read_error();
        // Clone the delegate out, so that no borrow is held while it runs.
        let delegate = self.read_error_delegate.borrow().clone().flatten();
        if let (true, Some(delegate)) = (read_error != PrefReadError::None, delegate) {
            delegate.on_error(read_error);
        }
        self.observers
            .notify(|observer| observer.on_initialization_completed(succeeded));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_value_map::PrefValueMap;
    use components_prefs_s1::writeable_pref_store::DEFAULT_PREF_WRITE_FLAGS;
    use std::cell::Cell;

    const PREFIX: &str = "prefixed";
    const TEST_PREF: &str = "test.pref";
    const PREFIXED_TEST_PREF: &str = "prefixed.test.pref";

    /// A fake of `TestingPrefStore` (`components/prefs/testing_pref_store.h`),
    /// which no crate has. It keeps its values in memory. Async reads can be
    /// blocked until the test allows them.
    struct TestingPrefStore {
        prefs: RefCell<PrefValueMap>,
        observers: ObserverList<dyn PrefStoreObserver>,
        initialized: Cell<bool>,
        read_only: Cell<bool>,
        read_error: Cell<PrefReadError>,
        block_async_read: Cell<bool>,
        pending_async_read: Cell<bool>,
        read_prefs_async_called: Cell<bool>,
        read_error_delegate: RefCell<Option<Rc<dyn ReadErrorDelegate>>>,
    }

    impl TestingPrefStore {
        fn new() -> Self {
            Self {
                prefs: RefCell::default(),
                observers: ObserverList::default(),
                initialized: Cell::new(false),
                read_only: Cell::new(false),
                read_error: Cell::new(PrefReadError::None),
                block_async_read: Cell::new(false),
                pending_async_read: Cell::new(false),
                read_prefs_async_called: Cell::new(false),
                read_error_delegate: RefCell::new(None),
            }
        }

        fn set_string(&self, key: &str, value: &str) {
            self.set_value(
                key,
                Value::String(value.to_string()),
                DEFAULT_PREF_WRITE_FLAGS,
            );
        }

        fn set_read_only(&self, read_only: bool) {
            self.read_only.set(read_only);
        }

        fn set_read_error(&self, error: PrefReadError) {
            self.read_error.set(error);
        }

        /// While blocked, `read_prefs_async` does not finish. Unblocking it
        /// finishes a read that is pending.
        fn set_block_async_read(&self, block: bool) {
            self.block_async_read.set(block);
            if !block && self.pending_async_read.get() {
                self.finish_async_read();
            }
        }

        fn notify_initialization_completed(&self) {
            self.initialized.set(true);
            self.observers
                .notify(|observer| observer.on_initialization_completed(true));
        }

        fn finish_async_read(&self) {
            self.pending_async_read.set(false);
            let delegate = self.read_error_delegate.borrow_mut().take();
            let error = self.read_error.get();
            if let (true, Some(delegate)) = (error != PrefReadError::None, delegate) {
                delegate.on_error(error);
            }
            self.notify_initialization_completed();
        }
    }

    impl PrefStore for TestingPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }

        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }

        fn is_initialization_complete(&self) -> bool {
            self.initialized.get()
        }

        fn get_value(&self, key: &str) -> Option<Value> {
            self.prefs.borrow().get_value(key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.prefs.borrow().as_dict()
        }
    }

    impl WriteablePrefStore for TestingPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            let changed = self.prefs.borrow_mut().set_value(key, value);
            if changed {
                self.report_value_changed(key, flags);
            }
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            self.prefs.borrow_mut().set_value(key, value);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            let removed = self.prefs.borrow_mut().remove_value(key);
            if removed {
                self.report_value_changed(key, flags);
            }
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            self.prefs.borrow_mut().clear_with_prefix(prefix);
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match self.prefs.borrow_mut().get_value_mut(key) {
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
    }

    impl PersistentPrefStore for TestingPrefStore {
        fn read_only(&self) -> bool {
            self.read_only.get()
        }

        fn get_read_error(&self) -> PrefReadError {
            self.read_error.get()
        }

        fn read_prefs(&self) -> PrefReadError {
            self.initialized.set(true);
            self.read_error.get()
        }

        fn read_prefs_async(&self, error_delegate: Option<Box<dyn ReadErrorDelegate>>) {
            self.initialized.set(false);
            self.read_prefs_async_called.set(true);
            *self.read_error_delegate.borrow_mut() = error_delegate.map(Rc::from);
            if self.block_async_read.get() {
                self.pending_async_read.set(true);
            } else {
                self.finish_async_read();
            }
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            self.read_prefs_async_called.get()
        }
    }

    /// Records the calls of a `PrefStore::Observer`.
    #[derive(Default)]
    struct RecordingObserver {
        changed: RefCell<Vec<String>>,
        initialized: RefCell<Vec<bool>>,
    }

    impl PrefStoreObserver for RecordingObserver {
        fn on_pref_value_changed(&self, key: &str) {
            self.changed.borrow_mut().push(key.to_string());
        }

        fn on_initialization_completed(&self, succeeded: bool) {
            self.initialized.borrow_mut().push(succeeded);
        }
    }

    /// Records the errors passed to it.
    struct RecordingDelegate(Rc<RefCell<Vec<PrefReadError>>>);

    impl ReadErrorDelegate for RecordingDelegate {
        fn on_error(&self, error: PrefReadError) {
            self.0.borrow_mut().push(error);
        }
    }

    struct Fixture {
        target: Rc<TestingPrefStore>,
        store: Rc<WrapWithPrefixPrefStore>,
        observer: Rc<RecordingObserver>,
        target_observer: Rc<RecordingObserver>,
    }

    fn fixture() -> Fixture {
        let target = Rc::new(TestingPrefStore::new());
        let store = WrapWithPrefixPrefStore::new(target.clone(), PREFIX);
        let observer = Rc::new(RecordingObserver::default());
        let target_observer = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn PrefStoreObserver> = observer.clone();
        store.add_observer(&observer_dyn);
        let target_observer_dyn: Rc<dyn PrefStoreObserver> = target_observer.clone();
        target.add_observer(&target_observer_dyn);
        Fixture {
            target,
            store,
            observer,
            target_observer,
        }
    }

    fn delegate() -> (Box<dyn ReadErrorDelegate>, Rc<RefCell<Vec<PrefReadError>>>) {
        let errors = Rc::new(RefCell::new(Vec::new()));
        (Box::new(RecordingDelegate(errors.clone())), errors)
    }

    fn string_value(text: &str) -> Value {
        Value::String(text.to_string())
    }

    /// Whether `store` has the string `expected` for `path`.
    fn value_in_store_is(store: &dyn PrefStore, path: &str, expected: &str) -> bool {
        store.get_value(path) == Some(string_value(expected))
    }

    fn value_in_store_is_absent(store: &dyn PrefStore, path: &str) -> bool {
        store.get_value(path).is_none()
    }

    /// The dictionary with one string value at a dotted path.
    fn dict_with(path: &str, value: &str) -> Dict {
        let mut map = PrefValueMap::new();
        map.set_string(path, value);
        map.as_dict()
    }

    #[test]
    fn add_remove_observer() {
        let f = fixture();
        let observer = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn PrefStoreObserver> = observer.clone();
        f.store.add_observer(&observer_dyn);

        // No observer should be notified since the pref is not prefixed.
        f.target.report_value_changed(TEST_PREF, 0);
        assert!(observer.changed.borrow().is_empty());

        f.target.report_value_changed(PREFIXED_TEST_PREF, 0);
        assert_eq!(*observer.changed.borrow(), vec![TEST_PREF.to_string()]);

        f.store.remove_observer(&observer_dyn);
    }

    #[test]
    fn has_observers() {
        let f = fixture();
        assert!(f.store.has_observers());
        let observer: Rc<dyn PrefStoreObserver> = f.observer.clone();
        f.store.remove_observer(&observer);
        assert!(!f.store.has_observers());
    }

    #[test]
    fn is_initialization_complete() {
        let f = fixture();
        assert!(!f.target.is_initialization_complete());
        assert!(!f.store.is_initialization_complete());

        f.target.notify_initialization_completed();

        assert!(f.target.is_initialization_complete());
        assert!(f.store.is_initialization_complete());
        assert_eq!(*f.target_observer.initialized.borrow(), vec![true]);
        assert_eq!(*f.observer.initialized.borrow(), vec![true]);
    }

    #[test]
    fn get_value() {
        let f = fixture();
        assert!(value_in_store_is_absent(f.target.as_ref(), TEST_PREF));
        assert!(value_in_store_is_absent(
            f.target.as_ref(),
            PREFIXED_TEST_PREF
        ));
        assert!(value_in_store_is_absent(f.store.as_ref(), TEST_PREF));

        f.target.set_string(TEST_PREF, "value1");
        assert!(value_in_store_is(f.target.as_ref(), TEST_PREF, "value1"));
        // TEST_PREF is not prefixed and should not be returned by the store.
        assert!(value_in_store_is_absent(f.store.as_ref(), TEST_PREF));

        f.target.set_string(PREFIXED_TEST_PREF, "value2");
        assert!(value_in_store_is(f.store.as_ref(), TEST_PREF, "value2"));
        assert!(value_in_store_is(f.target.as_ref(), TEST_PREF, "value1"));
    }

    #[test]
    fn get_values() {
        let f = fixture();
        assert!(f.target.get_values().is_empty());
        assert!(f.store.get_values().is_empty());

        f.target.set_string(TEST_PREF, "value1");
        assert_eq!(f.target.get_values(), dict_with(TEST_PREF, "value1"));
        assert!(f.store.get_values().is_empty());

        f.target.set_string(PREFIXED_TEST_PREF, "value2");
        // The store returns the values without the prefix.
        assert_eq!(f.store.get_values(), dict_with(TEST_PREF, "value2"));
        assert!(value_in_store_is(f.store.as_ref(), TEST_PREF, "value2"));
    }

    #[test]
    fn set_value() {
        let f = fixture();
        f.store
            .set_value(TEST_PREF, string_value("value"), DEFAULT_PREF_WRITE_FLAGS);

        assert_eq!(*f.observer.changed.borrow(), vec![TEST_PREF.to_string()]);
        assert_eq!(
            *f.target_observer.changed.borrow(),
            vec![PREFIXED_TEST_PREF.to_string()]
        );
        assert!(value_in_store_is(f.store.as_ref(), TEST_PREF, "value"));
        assert!(value_in_store_is_absent(f.target.as_ref(), TEST_PREF));
        // The new pref should be under the prefix.
        assert!(value_in_store_is(
            f.target.as_ref(),
            PREFIXED_TEST_PREF,
            "value"
        ));
    }

    #[test]
    fn set_value_should_not_notify_if_unchanged() {
        let f = fixture();
        f.target.set_string(PREFIXED_TEST_PREF, "value");
        assert!(value_in_store_is(f.store.as_ref(), TEST_PREF, "value"));
        f.observer.changed.borrow_mut().clear();

        f.store
            .set_value(TEST_PREF, string_value("value"), DEFAULT_PREF_WRITE_FLAGS);
        assert!(f.observer.changed.borrow().is_empty());
    }

    #[test]
    fn set_value_silently() {
        let f = fixture();
        f.store
            .set_value_silently(TEST_PREF, string_value("value"), DEFAULT_PREF_WRITE_FLAGS);

        assert!(f.observer.changed.borrow().is_empty());
        assert!(f.target_observer.changed.borrow().is_empty());
        assert!(value_in_store_is(f.store.as_ref(), TEST_PREF, "value"));
        assert!(value_in_store_is_absent(f.target.as_ref(), TEST_PREF));
        // The new pref should be under the prefix.
        assert!(value_in_store_is(
            f.target.as_ref(),
            PREFIXED_TEST_PREF,
            "value"
        ));
    }

    #[test]
    fn get_mutable_value() {
        let f = fixture();
        f.target.set_string(TEST_PREF, "value1");
        // TEST_PREF is not prefixed and should not be returned by the store.
        let mut seen = None;
        assert!(!f
            .store
            .get_mutable_value(TEST_PREF, &mut |value| seen = Some(value.clone())));
        assert_eq!(seen, None);

        f.target.set_string(PREFIXED_TEST_PREF, "value2");
        let mut seen = None;
        assert!(f
            .store
            .get_mutable_value(TEST_PREF, &mut |value| seen = Some(value.clone())));
        assert_eq!(seen, Some(string_value("value2")));

        assert!(f.store.get_mutable_value(TEST_PREF, &mut |value| {
            *value = string_value("value3");
        }));
        assert!(value_in_store_is(f.store.as_ref(), TEST_PREF, "value3"));
        let mut seen = None;
        assert!(f
            .store
            .get_mutable_value(TEST_PREF, &mut |value| seen = Some(value.clone())));
        assert_eq!(seen, Some(string_value("value3")));

        assert!(!value_in_store_is_absent(f.target.as_ref(), TEST_PREF));
    }

    #[test]
    fn report_value_changed() {
        let f = fixture();
        f.store.report_value_changed(TEST_PREF, 0);
        assert_eq!(*f.observer.changed.borrow(), vec![TEST_PREF.to_string()]);
        assert_eq!(
            *f.target_observer.changed.borrow(),
            vec![PREFIXED_TEST_PREF.to_string()]
        );
    }

    #[test]
    fn remove_value() {
        let f = fixture();
        f.target.set_string(TEST_PREF, "value1");
        f.target.set_string(PREFIXED_TEST_PREF, "value2");
        f.observer.changed.borrow_mut().clear();
        f.target_observer.changed.borrow_mut().clear();

        f.store.remove_value(TEST_PREF, 0);

        assert_eq!(*f.observer.changed.borrow(), vec![TEST_PREF.to_string()]);
        assert_eq!(
            *f.target_observer.changed.borrow(),
            vec![PREFIXED_TEST_PREF.to_string()]
        );
        assert!(value_in_store_is_absent(f.store.as_ref(), TEST_PREF));
        assert!(value_in_store_is_absent(
            f.target.as_ref(),
            PREFIXED_TEST_PREF
        ));
        assert!(value_in_store_is(f.target.as_ref(), TEST_PREF, "value1"));
    }

    #[test]
    fn remove_value_should_not_notify_if_absent() {
        let f = fixture();
        assert!(value_in_store_is_absent(f.store.as_ref(), TEST_PREF));
        assert!(value_in_store_is_absent(
            f.target.as_ref(),
            PREFIXED_TEST_PREF
        ));

        f.store.remove_value(TEST_PREF, 0);
        assert!(f.observer.changed.borrow().is_empty());
    }

    #[test]
    fn remove_values_by_prefix_silently() {
        let f = fixture();
        f.target.set_string("test.pref", "value");
        f.target.set_string("prefixed.test.pref", "value1");
        f.target.set_string("prefixed.test.pref2", "value2");

        let mut expected = PrefValueMap::new();
        expected.set_string("test.pref", "value1");
        expected.set_string("test.pref2", "value2");
        assert_eq!(f.store.get_values(), expected.as_dict());

        f.store.remove_values_by_prefix_silently("test");

        assert!(f.store.get_values().is_empty());
        assert_eq!(f.target.get_values(), dict_with("test.pref", "value"));
    }

    #[test]
    fn read_only() {
        let f = fixture();
        f.target.set_read_only(false);
        assert!(!f.target.read_only());
        assert!(!f.store.read_only());

        f.target.set_read_only(true);
        assert!(f.target.read_only());
        assert!(f.store.read_only());
    }

    #[test]
    fn get_read_error() {
        let f = fixture();
        assert_eq!(f.target.get_read_error(), PrefReadError::None);
        assert_eq!(f.store.get_read_error(), PrefReadError::None);

        f.target.set_read_error(PrefReadError::JsonParse);
        assert_eq!(f.target.get_read_error(), PrefReadError::JsonParse);
        assert_eq!(f.store.get_read_error(), PrefReadError::JsonParse);
    }

    #[test]
    fn read_prefs_forwards_read_error() {
        let f = fixture();
        f.target.set_read_error(PrefReadError::JsonParse);

        assert_eq!(f.target.read_prefs(), PrefReadError::JsonParse);
        // Should now forward the read error.
        assert_eq!(f.store.read_prefs(), PrefReadError::JsonParse);
    }

    #[test]
    fn read_prefs_forwards_read_success() {
        let f = fixture();
        f.target.set_read_error(PrefReadError::None);
        assert_eq!(f.target.read_prefs(), PrefReadError::None);
        // Should now forward the read success.
        assert_eq!(f.store.read_prefs(), PrefReadError::None);
    }

    #[test]
    fn read_prefs_async_upon_preexisting_read_prefs_success() {
        let f = fixture();
        assert_eq!(f.target.read_prefs(), PrefReadError::None);
        assert!(f.target.is_initialization_complete());

        let (delegate, errors) = delegate();
        f.store.read_prefs_async(Some(delegate));
        assert!(errors.borrow().is_empty());
    }

    #[test]
    fn read_prefs_async_upon_preexisting_read_prefs_async_success() {
        let f = fixture();
        f.target.read_prefs_async(None);
        assert!(f.target.is_initialization_complete());

        let (delegate, errors) = delegate();
        f.store.read_prefs_async(Some(delegate));
        assert!(errors.borrow().is_empty());
    }

    #[test]
    fn read_prefs_async_forwards_preexisting_read_error() {
        let f = fixture();
        f.target.set_block_async_read(true);
        f.target.read_prefs_async(None);
        f.target.set_read_error(PrefReadError::AccessDenied);
        f.target.set_block_async_read(false);

        let (delegate, errors) = delegate();
        f.store.read_prefs_async(Some(delegate));
        assert_eq!(*errors.borrow(), vec![PrefReadError::AccessDenied]);
    }

    #[test]
    fn read_prefs_async_upon_underlying_read_prefs_async_success() {
        let f = fixture();
        f.target.set_block_async_read(true);
        f.target.read_prefs_async(None);

        let (delegate, errors) = delegate();
        f.store.read_prefs_async(Some(delegate));
        assert!(!f.store.is_initialization_complete());

        f.target.set_block_async_read(false);
        assert!(f.store.is_initialization_complete());
        assert!(errors.borrow().is_empty());
    }

    #[test]
    fn read_prefs_async_forwards_read_error() {
        let f = fixture();
        f.target.set_block_async_read(true);
        f.target.read_prefs_async(None);

        let (delegate, errors) = delegate();
        f.store.read_prefs_async(Some(delegate));
        assert!(errors.borrow().is_empty());

        f.target.set_read_error(PrefReadError::AccessDenied);
        f.target.set_block_async_read(false);
        assert_eq!(*errors.borrow(), vec![PrefReadError::AccessDenied]);
    }

    #[test]
    fn has_read_error_delegate() {
        let f = fixture();
        assert!(!f.store.has_read_error_delegate());

        // The target store's read_prefs_async is a prerequisite.
        f.target.read_prefs_async(None);
        let (delegate, _errors) = delegate();
        f.store.read_prefs_async(Some(delegate));
        assert!(f.store.has_read_error_delegate());
    }

    #[test]
    fn has_read_error_delegate_with_null_delegate() {
        let f = fixture();
        assert!(!f.store.has_read_error_delegate());

        // The target store's read_prefs_async is a prerequisite.
        f.target.read_prefs_async(None);
        f.store.read_prefs_async(None);
        // True even though no delegate was passed.
        assert!(f.store.has_read_error_delegate());
    }

    #[test]
    fn get_value_for_prefixed_key_if_non_existing() {
        let f = fixture();
        f.target.set_string(PREFIXED_TEST_PREF, "value");
        assert!(value_in_store_is_absent(
            f.store.as_ref(),
            PREFIXED_TEST_PREF
        ));
    }

    #[test]
    fn get_value_for_existing_if_existing() {
        let f = fixture();
        f.target.set_string("prefixed.prefixed.test.pref", "value");
        assert!(value_in_store_is(
            f.store.as_ref(),
            PREFIXED_TEST_PREF,
            "value"
        ));
    }

    #[test]
    fn set_value_for_prefixed_key() {
        let f = fixture();
        f.store.set_value(
            PREFIXED_TEST_PREF,
            string_value("value"),
            DEFAULT_PREF_WRITE_FLAGS,
        );
        assert_eq!(
            *f.observer.changed.borrow(),
            vec![PREFIXED_TEST_PREF.to_string()]
        );
        assert!(value_in_store_is(
            f.store.as_ref(),
            PREFIXED_TEST_PREF,
            "value"
        ));
    }

    #[test]
    #[should_panic]
    fn read_prefs_should_crash_if_underlying_store_uninitialized() {
        let f = fixture();
        assert!(!f.target.is_initialization_complete());
        // Not allowed to call read_prefs without the underlying store having
        // been initialized.
        f.store.read_prefs();
    }

    #[test]
    #[should_panic]
    fn read_prefs_async_should_crash_if_underlying_store_uninitialized() {
        let f = fixture();
        assert!(!f.target.is_initialization_complete());
        // Not allowed to call read_prefs_async without the underlying store
        // having been initialized.
        f.store.read_prefs_async(None);
    }
}
