// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/password_store_context_tracker.h/.cc`.

use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;

/// Remembers the password store of each browser context while the context
/// shuts down, so that the store can be told when the context is destroyed.
///
/// The C++ keys are context addresses that are never dereferenced. Here they
/// are `usize` values. The store is held weakly, because the factory owns it.
#[derive(Default)]
pub struct PasswordStoreContextTracker {
    stores: BTreeMap<usize, Weak<dyn PasswordStoreInterface>>,
}

impl PasswordStoreContextTracker {
    /// Creates an empty tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Must be called during the first shutdown phase of `context`, while the
    /// factory still owns `store`. `store` may be `None` if no store was
    /// created for `context`, and then nothing is recorded.
    ///
    /// # Panics
    ///
    /// Panics if a store is already recorded for `context`, as the C++ CHECK
    /// does.
    pub fn on_context_shutdown(
        &mut self,
        context: usize,
        store: Option<&Rc<dyn PasswordStoreInterface>>,
    ) {
        let Some(store) = store else {
            return;
        };
        let previous = self.stores.insert(context, Rc::downgrade(store));
        assert!(
            previous.is_none(),
            "a store is already recorded for this context"
        );
    }

    /// Must be called during the second shutdown phase of `context`, before
    /// the factory releases its reference to the store. Tells the store that
    /// its context is destroyed.
    pub fn on_context_destroyed(&mut self, context: usize) {
        let Some(store) = self.stores.remove(&context) else {
            return;
        };
        if let Some(store) = store.upgrade() {
            store.on_context_destroyed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    use chromium_base::observers::Subscription;
    use chromium_base::time::Time;
    use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
    use components_feature_engagement_s1::keyed_service::KeyedService;
    use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
    use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
    use components_password_manager_s4::browser::password_store::password_store_interface::{
        DataTypeControllerDelegate, OnceClosure, PasswordStoreBackend, PasswordStoreInterfaceObserver,
        SyncService,
    };
    use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
    use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
    use url_s2::gurl::GURL;

    /// A store that counts the calls of `on_context_destroyed`. The other
    /// methods are not used by the tracker, so they panic when called.
    #[derive(Default)]
    struct ContextAwareStore {
        context_destroyed_calls: Cell<usize>,
    }

    impl ContextAwareStore {
        fn new() -> Rc<Self> {
            Rc::new(Self::default())
        }

        fn context_destroyed_calls(&self) -> usize {
            self.context_destroyed_calls.get()
        }
    }

    impl KeyedService for ContextAwareStore {}

    impl PasswordStoreInterface for ContextAwareStore {
        fn on_context_destroyed(&self) {
            self.context_destroyed_calls
                .set(self.context_destroyed_calls.get() + 1);
        }

        fn get_error(&self) -> ActionableError {
            unused("get_error")
        }
        fn add_login(&self, _form: StoredCredential, _completion: OnceClosure) {
            unused("add_login")
        }
        fn add_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
            unused("add_logins")
        }
        fn update_login(&self, _form: StoredCredential, _completion: OnceClosure) {
            unused("update_login")
        }
        fn update_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
            unused("update_logins")
        }
        fn update_login_with_primary_key(
            &self,
            _new_form: StoredCredential,
            _old_primary_key: &StoredCredential,
            _completion: OnceClosure,
        ) {
            unused("update_login_with_primary_key")
        }
        fn remove_login(&self, _form: &StoredCredential) {
            unused("remove_login")
        }
        fn remove_logins_created_between(
            &self,
            _delete_begin: Time,
            _delete_end: Time,
            _completion: Option<Box<dyn FnOnce(bool)>>,
        ) {
            unused("remove_logins_created_between")
        }
        fn disable_auto_sign_in_for_origins(
            &self,
            _origin_filter: &dyn Fn(&GURL) -> bool,
            _completion: Option<OnceClosure>,
        ) {
            unused("disable_auto_sign_in_for_origins")
        }
        fn unblocklist(&self, _form_digest: &PasswordFormDigest, _completion: Option<OnceClosure>) {
            unused("unblocklist")
        }
        fn get_logins(
            &self,
            _form: &PasswordFormDigest,
            _consumer: Weak<dyn PasswordStoreConsumer>,
        ) {
            unused("get_logins")
        }
        fn get_autofillable_logins(&self, _consumer: Weak<dyn PasswordStoreConsumer>) {
            unused("get_autofillable_logins")
        }
        fn get_all_logins(&self, _consumer: Weak<dyn PasswordStoreConsumer>) {
            unused("get_all_logins")
        }
        fn get_all_logins_with_affiliation_and_branding_information(
            &self,
            _consumer: Weak<dyn PasswordStoreConsumer>,
        ) {
            unused("get_all_logins_with_affiliation_and_branding_information")
        }
        fn add_observer(&self, _observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
            unused("add_observer")
        }
        fn remove_observer(&self, _observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
            unused("remove_observer")
        }
        fn get_smart_bubble_stats_store(
            &self,
        ) -> Rc<RefCell<dyn SmartBubbleStatsStore<dyn PasswordStoreConsumer>>> {
            unused("get_smart_bubble_stats_store")
        }
        fn create_sync_controller_delegate(&self) -> Box<dyn DataTypeControllerDelegate> {
            unused("create_sync_controller_delegate")
        }
        fn on_sync_service_initialized(&self, _sync_service: &dyn SyncService) {
            unused("on_sync_service_initialized")
        }
        fn add_sync_enabled_or_disabled_callback(&self, _callback: Box<dyn Fn()>) -> Subscription {
            unused("add_sync_enabled_or_disabled_callback")
        }
        fn get_backend_for_testing(&self) -> Option<&dyn PasswordStoreBackend> {
            unused("get_backend_for_testing")
        }
    }

    fn unused(name: &str) -> ! {
        panic!("{name} is not used by PasswordStoreContextTracker")
    }

    fn as_store(store: &Rc<ContextAwareStore>) -> Rc<dyn PasswordStoreInterface> {
        store.clone()
    }

    #[test]
    fn notifies_store_on_context_destroyed() {
        let store = ContextAwareStore::new();
        let shared = as_store(&store);
        let mut tracker = PasswordStoreContextTracker::new();
        let context = 1usize;
        tracker.on_context_shutdown(context, Some(&shared));
        assert_eq!(store.context_destroyed_calls(), 0);
        tracker.on_context_destroyed(context);
        assert_eq!(store.context_destroyed_calls(), 1);
    }

    #[test]
    fn notifies_only_store_of_destroyed_context() {
        // The stores must outlive the tracker, which still points to `store1`.
        let store1 = ContextAwareStore::new();
        let store2 = ContextAwareStore::new();
        let shared1 = as_store(&store1);
        let shared2 = as_store(&store2);
        let mut tracker = PasswordStoreContextTracker::new();
        let context1 = 1usize;
        let context2 = 2usize;
        tracker.on_context_shutdown(context1, Some(&shared1));
        tracker.on_context_shutdown(context2, Some(&shared2));
        tracker.on_context_destroyed(context2);
        assert_eq!(store1.context_destroyed_calls(), 0);
        assert_eq!(store2.context_destroyed_calls(), 1);
    }

    #[test]
    fn notifies_store_only_once() {
        let store = ContextAwareStore::new();
        let shared = as_store(&store);
        let mut tracker = PasswordStoreContextTracker::new();
        let context = 1usize;
        tracker.on_context_shutdown(context, Some(&shared));
        tracker.on_context_destroyed(context);
        tracker.on_context_destroyed(context);
        assert_eq!(store.context_destroyed_calls(), 1);
    }

    #[test]
    fn ignores_context_without_store() {
        let mut tracker = PasswordStoreContextTracker::new();
        let context = 1usize;
        tracker.on_context_shutdown(context, None);
        tracker.on_context_destroyed(context);
    }
}
