// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_prefs/user_prefs.{h,cc}`.
//!
//! `UserPrefs` hangs a `PrefService` off a browser context. The C++ context is
//! a `base::SupportsUserData`. No crate provides that type, so [`SupportsUserData`]
//! is the stand-in here, with the same keyed storage. The key is the `TypeId`
//! of [`UserPrefs`], which plays the role of the address of `UserDataKey()`.
//!
//! The C++ `PrefService*` is non-owning. Here it is a `Weak`, so the service is
//! owned by its embedder, as in C++.

use std::any::{Any, TypeId};
use std::rc::{Rc, Weak};

use components_prefs_s2::pref_service::{PrefInitializationStatus, PrefService};

/// `base::SupportsUserData`: an object that holds data by key.
pub trait SupportsUserData {
    /// Stores `data` under `key`, replacing any data there.
    fn set_user_data(&mut self, key: TypeId, data: Box<dyn Any>);

    /// Returns the data stored under `key`, if any.
    fn get_user_data(&self, key: TypeId) -> Option<&dyn Any>;
}

/// `UserDataKey()`: the key of the [`UserPrefs`] data of a context.
fn user_data_key() -> TypeId {
    TypeId::of::<UserPrefs>()
}

/// `user_prefs::UserPrefs`: the `PrefService` of a browser context.
pub struct UserPrefs {
    /// Non-owning; owned by the embedder.
    prefs: Weak<PrefService>,
}

impl UserPrefs {
    /// `UserPrefs(PrefService*)`.
    fn new(prefs: &Rc<PrefService>) -> Self {
        Self {
            prefs: Rc::downgrade(prefs),
        }
    }

    /// `UserPrefs::IsInitialized`: true if there is a `PrefService` attached to
    /// `context`.
    pub fn is_initialized(context: &dyn SupportsUserData) -> bool {
        context.get_user_data(user_data_key()).is_some()
    }

    /// `UserPrefs::ArePrefsLoaded`: true if the `PrefService` of `context` has
    /// finished loading. A context with no service, or a service that is gone,
    /// is not loaded.
    pub fn are_prefs_loaded(context: &dyn SupportsUserData) -> bool {
        if !Self::is_initialized(context) {
            return false;
        }
        let Some(pref_service) = Self::get(context) else {
            return false;
        };
        // Both SUCCESS and CREATED_NEW_PREF_STORE mean the store is loaded and
        // ready to use.
        matches!(
            pref_service.get_initialization_status(),
            PrefInitializationStatus::Success | PrefInitializationStatus::CreatedNewPrefStore
        )
    }

    /// `UserPrefs::Get`: the `PrefService` of `context`. Returns `None` if
    /// there is none, or if it has been dropped.
    ///
    /// The C++ `DCHECK(IsInitialized(context))` is a `debug_assert!` here, and
    /// the C++ `nullptr` return is the `None` of the no-service case.
    pub fn get(context: &dyn SupportsUserData) -> Option<Rc<PrefService>> {
        let data = context.get_user_data(user_data_key());
        debug_assert!(data.is_some(), "UserPrefs::Get without UserPrefs::Set");
        data?.downcast_ref::<UserPrefs>()?.prefs.upgrade()
    }

    /// `UserPrefs::Set`: hangs `prefs` off `context`. Should be called only
    /// once per context.
    pub fn set(context: &mut dyn SupportsUserData, prefs: &Rc<PrefService>) {
        debug_assert!(
            context.get_user_data(user_data_key()).is_none(),
            "UserPrefs::Set called twice for one context"
        );
        context.set_user_data(user_data_key(), Box::new(UserPrefs::new(prefs)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::PrefRegistry;
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::pref_value_store::{PrefStores, PrefValueStore};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s1::{Dict, Value};
    use components_prefs_s2::pref_notifier_impl::PrefNotifierImpl;
    use std::cell::{Cell, RefCell};

    /// `TestingPrefStore`: a user pref store with settable read state.
    ///
    /// The C++ store is a `TestingPrefStore` and the test uses
    /// `SetBlockAsyncRead`, `set_read_error` and `SetInitializationCompleted`.
    /// Those are the fields below. Only the reads and the initialization state
    /// matter to these tests, so the values are never written.
    #[derive(Default)]
    struct TestingPrefStore {
        read_error: Cell<Option<PrefReadError>>,
        block_async_read: Cell<bool>,
        initialized: Cell<bool>,
        observers: RefCell<Vec<Rc<dyn PrefStoreObserver>>>,
    }

    impl TestingPrefStore {
        fn set_block_async_read(&self, block: bool) {
            self.block_async_read.set(block);
        }

        fn set_read_error(&self, error: PrefReadError) {
            self.read_error.set(Some(error));
        }

        fn set_initialization_completed(&self) {
            self.initialized.set(true);
        }

        fn configured_read_error(&self) -> PrefReadError {
            self.read_error.get().unwrap_or(PrefReadError::None)
        }
    }

    impl PrefStore for TestingPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.borrow_mut().push(Rc::clone(observer));
        }

        fn is_initialization_complete(&self) -> bool {
            self.initialized.get()
        }

        fn get_value(&self, _key: &str) -> Option<Value> {
            None
        }

        fn get_values(&self) -> Dict {
            Dict::new()
        }
    }

    impl WriteablePrefStore for TestingPrefStore {
        fn set_value(&self, _key: &str, _value: Value, _flags: u32) {}

        fn remove_value(&self, _key: &str, _flags: u32) {}

        fn get_mutable_value(&self, _key: &str, _visit: &mut dyn FnMut(&mut Value)) -> bool {
            false
        }

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn set_value_silently(&self, _key: &str, _value: Value, _flags: u32) {}

        fn remove_values_by_prefix_silently(&self, _prefix: &str) {}
    }

    impl PersistentPrefStore for TestingPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            self.configured_read_error()
        }

        fn read_prefs(&self) -> PrefReadError {
            self.initialized.set(true);
            self.configured_read_error()
        }

        /// `ReadPrefsAsync`: completes now, unless the read is blocked.
        fn read_prefs_async(&self, error_delegate: Option<Box<dyn ReadErrorDelegate>>) {
            if self.block_async_read.get() {
                return;
            }
            self.initialized.set(true);
            let error = self.configured_read_error();
            if error != PrefReadError::None {
                if let Some(delegate) = error_delegate {
                    delegate.on_error(error);
                }
            }
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// `UserPrefsTest::TestContext`.
    #[derive(Default)]
    struct TestContext {
        data: std::collections::BTreeMap<usize, Box<dyn Any>>,
    }

    impl SupportsUserData for TestContext {
        fn set_user_data(&mut self, key: TypeId, data: Box<dyn Any>) {
            self.data.insert(key_id(key), data);
        }

        fn get_user_data(&self, key: TypeId) -> Option<&dyn Any> {
            self.data.get(&key_id(key)).map(|data| data.as_ref())
        }
    }

    /// A stable number for a `TypeId`, to key the test map with.
    fn key_id(key: TypeId) -> usize {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut hasher);
        hasher.finish() as usize
    }

    /// `UserPrefsTest::CreatePrefService`.
    fn create_pref_service(user_pref_store: Rc<TestingPrefStore>, async_: bool) -> Rc<PrefService> {
        let pref_notifier = Rc::new(PrefNotifierImpl::new());
        let pref_registry = Rc::new(PrefRegistry::new());
        let stores = PrefStores {
            user: Some(user_pref_store.clone() as Rc<dyn PrefStore>),
            ..PrefStores::default()
        };
        let pref_value_store = PrefValueStore::new(stores, pref_notifier.clone());
        PrefService::new(
            pref_notifier,
            pref_value_store,
            user_pref_store as Rc<dyn PersistentPrefStore>,
            pref_registry,
            Rc::new(|_: PrefReadError| {}),
            async_,
        )
    }

    #[test]
    fn are_prefs_loaded() {
        // 1. Initially not initialized.
        {
            let context = TestContext::default();
            assert!(!UserPrefs::is_initialized(&context));
            assert!(!UserPrefs::are_prefs_loaded(&context));
        }
        // 2. Default status is WAITING.
        {
            let store = Rc::new(TestingPrefStore::default());
            store.set_block_async_read(true);
            let prefs = create_pref_service(store, true);
            let mut context = TestContext::default();
            UserPrefs::set(&mut context, &prefs);
            assert!(UserPrefs::is_initialized(&context));
            assert!(!UserPrefs::are_prefs_loaded(&context));
        }
    }

    #[test]
    fn are_prefs_loaded_statuses() {
        // status 1 = SUCCESS
        {
            let store = Rc::new(TestingPrefStore::default());
            store.set_read_error(PrefReadError::None);
            store.set_initialization_completed();
            let prefs = create_pref_service(store, false);
            let mut context = TestContext::default();
            UserPrefs::set(&mut context, &prefs);
            assert!(UserPrefs::are_prefs_loaded(&context));
        }
        // status 2 = CREATED_NEW_PREF_STORE
        {
            let store = Rc::new(TestingPrefStore::default());
            store.set_read_error(PrefReadError::NoFile);
            store.set_initialization_completed();
            let prefs = create_pref_service(store, false);
            let mut context = TestContext::default();
            UserPrefs::set(&mut context, &prefs);
            assert!(UserPrefs::are_prefs_loaded(&context));
        }
        // status 3 = ERROR
        {
            let store = Rc::new(TestingPrefStore::default());
            store.set_read_error(PrefReadError::JsonParse);
            store.set_initialization_completed();
            let prefs = create_pref_service(store, false);
            let mut context = TestContext::default();
            UserPrefs::set(&mut context, &prefs);
            assert!(!UserPrefs::are_prefs_loaded(&context));
        }
    }
}
