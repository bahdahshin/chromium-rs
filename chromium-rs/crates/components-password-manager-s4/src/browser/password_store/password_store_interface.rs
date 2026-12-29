// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/password_store_interface.h`
//! and `password_store_interface.cc`.
//!
//! The C++ `base::OnceClosure` arguments are `Box<dyn FnOnce()>`, and the
//! `base::DoNothing()` default is a closure that does nothing. The
//! `base::NullCallback()` default is `None`. The `base::Location` argument is
//! for logging and is left out. The `RefcountedKeyedService` base class is the
//! `KeyedService` supertrait, and the store is shared as an `Rc`.
//!
//! Syncer types and the backend are other slices. They appear here as the marker
//! traits [`DataTypeControllerDelegate`], [`SyncService`] and
//! [`PasswordStoreBackend`], which only name the types that the store returns or
//! takes.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::time::Time;
use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use url_s2::gurl::GURL;

use crate::browser::password_form_digest::PasswordFormDigest;

use super::password_store_change::PasswordStoreChangeList;
use super::password_store_consumer::PasswordStoreConsumer;
use super::stored_credential::StoredCredential;

/// `base::OnceClosure`.
pub type OnceClosure = Box<dyn FnOnce()>;

/// `IsAccountStore`: `base::StrongAlias<class IsAccountStoreTag, bool>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IsAccountStore(pub bool);

impl IsAccountStore {
    /// `kProfileStore`.
    pub const PROFILE_STORE: IsAccountStore = IsAccountStore(false);
    /// `kAccountStore`.
    pub const ACCOUNT_STORE: IsAccountStore = IsAccountStore(true);
}

/// `syncer::DataTypeControllerDelegate`. The sync slice implements it.
pub trait DataTypeControllerDelegate {}

/// `syncer::SyncService`. The sync slice implements it.
pub trait SyncService {}

/// `PasswordStoreBackend`. The backend slice implements it.
pub trait PasswordStoreBackend {}

/// `PasswordStoreInterface::Observer`: notified when the password data changes.
///
/// The C++ destructor of an observer is not virtual, and an observer is held
/// as an `Rc`.
pub trait PasswordStoreInterfaceObserver {
    /// Notifies the observer that the password data changed, for example by an
    /// add or an update. `changes` does not always list the removed entries. Use
    /// `on_logins_retained` to check the shown passwords.
    fn on_logins_changed(
        &self,
        store: &dyn PasswordStoreInterface,
        changes: &PasswordStoreChangeList,
    );

    /// Notifies the observer of the complete list of passwords and blocklisted
    /// sites.
    fn on_logins_retained(
        &self,
        store: &dyn PasswordStoreInterface,
        retained_credentials: &[StoredCredential],
    );

    /// Notifies the observer that the error state of the store may have changed.
    /// The default does nothing.
    fn on_error_state_changed(
        &self,
        _store: &dyn PasswordStoreInterface,
        _changed_error: ActionableError,
    ) {
    }

    /// Notifies the observer that `store` is shutting down. The default does
    /// nothing.
    fn on_password_store_shutdown(&self, _store: &dyn PasswordStoreInterface) {}
}

/// `password_manager::PasswordStoreInterface`: the store of the passwords.
pub trait PasswordStoreInterface: KeyedService {
    /// The error state that is a necessary condition to offer saving passwords.
    fn get_error(&self) -> ActionableError;

    /// Adds `form` to the store. `completion` runs after the form is added.
    fn add_login(&self, form: StoredCredential, completion: OnceClosure);

    /// Adds all `forms` to the store. `completion` runs after they are added.
    fn add_logins(&self, forms: Vec<StoredCredential>, completion: OnceClosure);

    /// Updates the matching credential. If a primary key field is updated, use
    /// `update_login_with_primary_key`.
    fn update_login(&self, form: StoredCredential, completion: OnceClosure);

    /// Updates all matching credentials. `completion` runs after the update.
    fn update_logins(&self, forms: Vec<StoredCredential>, completion: OnceClosure);

    /// Updates the credential whose primary key fields are `old_primary_key`.
    fn update_login_with_primary_key(
        &self,
        new_form: StoredCredential,
        old_primary_key: &StoredCredential,
        completion: OnceClosure,
    );

    /// Removes the matching credential.
    fn remove_login(&self, form: &StoredCredential);

    /// Removes all logins created in the given date range. `completion` gets
    /// `true` if any login was removed.
    fn remove_logins_created_between(
        &self,
        delete_begin: Time,
        delete_end: Time,
        completion: Option<Box<dyn FnOnce(bool)>>,
    );

    /// Sets the `skip_zero_click` flag of all credentials that `origin_filter`
    /// accepts.
    fn disable_auto_sign_in_for_origins(
        &self,
        origin_filter: &dyn Fn(&GURL) -> bool,
        completion: Option<OnceClosure>,
    );

    /// Unblocklists the login with `form_digest`, by deleting its blocklisted
    /// entries.
    fn unblocklist(&self, form_digest: &PasswordFormDigest, completion: Option<OnceClosure>);

    /// Searches for the matching credentials and notifies `consumer` on completion.
    fn get_logins(&self, form: &PasswordFormDigest, consumer: Weak<dyn PasswordStoreConsumer>);

    /// Gets all credentials that are not blocklisted, and notifies `consumer`.
    fn get_autofillable_logins(&self, consumer: Weak<dyn PasswordStoreConsumer>);

    /// Gets all credentials, blocklisted or not, and notifies `consumer`.
    fn get_all_logins(&self, consumer: Weak<dyn PasswordStoreConsumer>);

    /// Gets all credentials, and fills in the affiliation and branding information
    /// of the Android credentials, and notifies `consumer`.
    fn get_all_logins_with_affiliation_and_branding_information(
        &self,
        consumer: Weak<dyn PasswordStoreConsumer>,
    );

    /// Adds an observer of the password data.
    fn add_observer(&self, observer: &Rc<dyn PasswordStoreInterfaceObserver>);

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn PasswordStoreInterfaceObserver>);

    /// Returns the store of the smart bubble statistics of the websites.
    fn get_smart_bubble_stats_store(
        &self,
    ) -> Rc<RefCell<dyn SmartBubbleStatsStore<dyn PasswordStoreConsumer>>>;

    /// Creates the controller delegate that the sync code uses. Must be called
    /// on the UI thread.
    fn create_sync_controller_delegate(&self) -> Box<dyn DataTypeControllerDelegate>;

    /// Propagates the initialization of the sync service.
    fn on_sync_service_initialized(&self, sync_service: &dyn SyncService);

    /// Calls `callback` whenever sync is enabled or disabled. The subscription
    /// removes the callback when it is dropped.
    fn add_sync_enabled_or_disabled_callback(&self, callback: Box<dyn Fn()>) -> Subscription;

    /// Returns the backend, for the tests only.
    fn get_backend_for_testing(&self) -> Option<&dyn PasswordStoreBackend>;

    /// Called by the factory that owns the store during the second phase of the
    /// shutdown. The default does nothing.
    fn on_context_destroyed(&self) {}
}
