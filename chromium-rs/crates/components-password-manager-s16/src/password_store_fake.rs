// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A `PasswordStoreInterface` for the tests of this crate, with the logins in
//! memory. It stands in for `TestPasswordStore` and `MockPasswordStoreInterface`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::time::Time;
use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::FormPrimaryKey;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::clone_stored_credential;
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    DataTypeControllerDelegate, OnceClosure, PasswordStoreBackend, PasswordStoreInterface,
    PasswordStoreInterfaceObserver, SyncService,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use url_s2::gurl::GURL;

pub(crate) fn not_used(name: &str) -> ! {
    panic!("the fake store method `{name}` is not expected to be called")
}

/// `TestPasswordStore`, with the matching of its logins by realm or by URL,
/// and the affiliation result given by [`FakePasswordStore::set_grouped`].
/// The results of `GetLogins` are delivered by [`FakePasswordStore::run_until_idle`],
/// as the C++ test posts them.
/// A `GetLogins` result, waiting for `run_until_idle`.
pub(crate) type Delivery = (
    Weak<dyn PasswordStoreConsumer>,
    Result<Vec<StoredCredential>, PasswordStoreBackendError>,
);

#[derive(Default)]
pub(crate) struct FakePasswordStore {
    pub(crate) logins: RefCell<Vec<StoredCredential>>,
    /// The result of `GetAutofillableLogins`, delivered at once when set.
    pub(crate) autofillable:
        RefCell<Option<Result<Vec<StoredCredential>, PasswordStoreBackendError>>>,
    /// The `signon_realm`s of the logins removed by `RemoveLogin`.
    pub(crate) removed: RefCell<Vec<String>>,
    /// `(url of the query, url of a grouped login)` pairs.
    grouped: RefCell<Vec<(GURL, GURL)>>,
    next_primary_key: Cell<i32>,
    deliveries: RefCell<VecDeque<Delivery>>,
}

impl FakePasswordStore {
    pub(crate) fn add_login_now(&self, mut credential: StoredCredential) {
        let key = self.next_primary_key.get() + 1;
        self.next_primary_key.set(key);
        credential.primary_key = Some(FormPrimaryKey::new(key));
        self.logins.borrow_mut().push(credential);
    }

    pub(crate) fn set_grouped(&self, query_url: &GURL, grouped_url: &GURL) {
        self.grouped
            .borrow_mut()
            .push((query_url.clone(), grouped_url.clone()));
    }

    /// Runs the posted results, until there are none.
    pub(crate) fn run_until_idle(&self) {
        loop {
            let next = self.deliveries.borrow_mut().pop_front();
            let Some((consumer, result)) = next else {
                return;
            };
            if let Some(consumer) = consumer.upgrade() {
                consumer.on_get_password_store_results_or_error_from(self, result);
            }
        }
    }

    pub(crate) fn logins_snapshot(&self) -> Vec<StoredCredential> {
        self.logins
            .borrow()
            .iter()
            .map(clone_stored_credential)
            .collect()
    }
}

impl KeyedService for FakePasswordStore {}

impl PasswordStoreInterface for FakePasswordStore {
    fn get_error(&self) -> ActionableError {
        not_used("get_error")
    }

    fn add_login(&self, form: StoredCredential, completion: OnceClosure) {
        self.add_login_now(form);
        completion();
    }

    fn add_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("add_logins")
    }

    fn update_login(&self, form: StoredCredential, completion: OnceClosure) {
        let mut logins = self.logins.borrow_mut();
        if let Some(existing) = logins
            .iter_mut()
            .find(|login| login.primary_key.is_some() && login.primary_key == form.primary_key)
        {
            *existing = form;
        }
        drop(logins);
        completion();
    }

    fn update_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("update_logins")
    }

    fn update_login_with_primary_key(
        &self,
        _new_form: StoredCredential,
        _old_primary_key: &StoredCredential,
        _completion: OnceClosure,
    ) {
        not_used("update_login_with_primary_key")
    }

    fn remove_login(&self, form: &StoredCredential) {
        self.removed.borrow_mut().push(form.signon_realm.clone());
    }

    fn remove_logins_created_between(
        &self,
        _delete_begin: Time,
        _delete_end: Time,
        _completion: Option<Box<dyn FnOnce(bool)>>,
    ) {
        not_used("remove_logins_created_between")
    }

    fn disable_auto_sign_in_for_origins(
        &self,
        _origin_filter: &dyn Fn(&GURL) -> bool,
        _completion: Option<OnceClosure>,
    ) {
        not_used("disable_auto_sign_in_for_origins")
    }

    fn unblocklist(&self, _form_digest: &PasswordFormDigest, _completion: Option<OnceClosure>) {
        not_used("unblocklist")
    }

    fn get_logins(&self, form: &PasswordFormDigest, consumer: Weak<dyn PasswordStoreConsumer>) {
        let grouped = self.grouped.borrow();
        let mut results = Vec::new();
        for login in self.logins.borrow().iter() {
            let mut credential = clone_stored_credential(login);
            if login.signon_realm == form.signon_realm || login.url == form.url {
                credential.match_type = Some(MatchType::EXACT);
            } else if grouped
                .iter()
                .any(|(query, grouped)| *query == form.url && *grouped == login.url)
            {
                credential.match_type = Some(MatchType::GROUPED);
            } else {
                continue;
            }
            results.push(credential);
        }
        drop(grouped);
        self.deliveries
            .borrow_mut()
            .push_back((consumer, Ok(results)));
    }

    fn get_autofillable_logins(&self, consumer: Weak<dyn PasswordStoreConsumer>) {
        let result = self
            .autofillable
            .borrow_mut()
            .take()
            .unwrap_or_else(|| not_used("get_autofillable_logins"));
        if let Some(consumer) = consumer.upgrade() {
            consumer.on_get_password_store_results_or_error_from(self, result);
        }
    }

    fn get_all_logins(&self, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_all_logins")
    }

    fn get_all_logins_with_affiliation_and_branding_information(
        &self,
        _consumer: Weak<dyn PasswordStoreConsumer>,
    ) {
        not_used("get_all_logins_with_affiliation_and_branding_information")
    }

    fn add_observer(&self, _observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        not_used("add_observer")
    }

    fn remove_observer(&self, _observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        not_used("remove_observer")
    }

    fn get_smart_bubble_stats_store(
        &self,
    ) -> Rc<RefCell<dyn SmartBubbleStatsStore<dyn PasswordStoreConsumer>>> {
        not_used("get_smart_bubble_stats_store")
    }

    fn create_sync_controller_delegate(&self) -> Box<dyn DataTypeControllerDelegate> {
        not_used("create_sync_controller_delegate")
    }

    fn on_sync_service_initialized(&self, _sync_service: &dyn SyncService) {
        not_used("on_sync_service_initialized")
    }

    fn add_sync_enabled_or_disabled_callback(&self, _callback: Box<dyn Fn()>) -> Subscription {
        not_used("add_sync_enabled_or_disabled_callback")
    }

    fn get_backend_for_testing(&self) -> Option<&dyn PasswordStoreBackend> {
        not_used("get_backend_for_testing")
    }
}
