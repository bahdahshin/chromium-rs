// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/password_store/password_store_backend.h`:
//! `password_manager::PasswordStoreBackend`.
//!
//! The backend is a trait. The C++ `base::Location` parameters, which only
//! serve tracing, are not ported. The `SmartBubbleStatsStore` and the sync
//! types are associated types, because they belong to other crates. The
//! `base::WeakPtr` of `AsWeakPtr()` is a `std::rc::Weak`.

use std::rc::{Rc, Weak};

use chromium_base::time::Time;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_store_change::PasswordStoreChangeList;
use components_password_manager_s4::browser::password_store::stored_credential::{
    BackendLoginsOrErrorReply, StoredCredential,
};
use url_s2::gurl::GURL;

/// `LoginsReply`: the credentials, without an error.
pub type LoginsReply = Box<dyn FnOnce(Vec<StoredCredential>)>;

/// `LoginsOrErrorReply`.
pub type LoginsOrErrorReply =
    Box<dyn FnOnce(Result<Vec<StoredCredential>, PasswordStoreBackendError>)>;

/// `PasswordChangesOrErrorReply`. The changes are `None` when the backend cannot
/// confirm them, and a re-fetch is then needed.
pub type PasswordChangesOrErrorReply =
    Box<dyn FnOnce(Result<Option<PasswordStoreChangeList>, PasswordStoreBackendError>)>;

/// `PasswordStoreBackend::RemoteChangesReceived`.
pub type RemoteChangesReceived =
    Box<dyn Fn(Result<Option<PasswordStoreChangeList>, PasswordStoreBackendError>)>;

/// The backend of a password store. The store runs its operations on it.
pub trait PasswordStoreBackend {
    /// `SmartBubbleStatsStore`, the store of the smart bubble statistics.
    type SmartBubbleStatsStore: ?Sized;
    /// `syncer::SyncService`.
    type SyncService: ?Sized;
    /// The `syncer::DataTypeControllerDelegate` that
    /// `CreateSyncControllerDelegate()` returns.
    type SyncControllerDelegate: ?Sized;

    /// Initializes the backend. `remote_form_changes_received` gets the changes
    /// from other devices, `sync_enabled_or_disabled_cb` runs when sync is turned on
    /// or off, and `completion` gets whether the backend is ready.
    ///
    /// The C++ name is `InitBackend`; it is kept until PasswordStoreImpl no
    /// longer inherits PasswordStore.
    fn init_backend(
        &mut self,
        remote_form_changes_received: RemoteChangesReceived,
        sync_enabled_or_disabled_cb: Box<dyn Fn()>,
        completion: Box<dyn FnOnce(bool)>,
    );

    /// Shuts down the store asynchronously. `shutdown_completed` runs on the main
    /// thread after the shutdown has concluded, and it is safe to delete the
    /// backend then. Invalidate the weak pointers when this is defined, otherwise
    /// some prefs might be set after the backend is shut down.
    fn shutdown(&mut self, shutdown_completed: Box<dyn FnOnce()>);

    /// Returns the last known error state.
    fn get_error(&mut self) -> ActionableError;

    /// Returns the complete list of credentials, regardless of their blocklist
    /// status. The callback runs on the main sequence.
    fn get_all_logins_async(&mut self, callback: BackendLoginsOrErrorReply);

    /// Returns the complete list of credentials, and fills in affiliation and
    /// branding information for Android credentials.
    fn get_all_logins_with_affiliation_and_branding_async(
        &mut self,
        callback: BackendLoginsOrErrorReply,
    );

    /// Returns the complete list of non-blocklist credentials.
    fn get_autofillable_logins_async(&mut self, callback: BackendLoginsOrErrorReply);

    /// Returns all forms with the same signon_realm as a form in `forms`. If
    /// `include_psl` is true, the PSL-matched forms are included too. If several
    /// forms are given, their results are concatenated.
    ///
    /// The C++ comment says this method should be removed in favour of
    /// `get_grouped_matching_logins_async()`.
    fn fill_matching_logins_async(
        &mut self,
        callback: BackendLoginsOrErrorReply,
        include_psl: bool,
        forms: &[PasswordFormDigest],
    );

    /// Returns all credentials related to `form_digest.signon_realm`: the exact
    /// matches, the PSL matches, the affiliated realms, and the realms of the same
    /// group. Each form is returned once, with all the sources it matched through.
    fn get_grouped_matching_logins_async(
        &mut self,
        form_digest: &PasswordFormDigest,
        callback: BackendLoginsOrErrorReply,
    );

    /// Adds a credential. The completion gets the changes, or `None` when a
    /// re-fetch is needed to know the state of the backend.
    fn add_login_async(&mut self, cred: StoredCredential, callback: PasswordChangesOrErrorReply);

    /// Updates a credential.
    fn update_login_async(&mut self, cred: StoredCredential, callback: PasswordChangesOrErrorReply);

    /// Removes a credential.
    fn remove_login_async(&mut self, cred: StoredCredential, callback: PasswordChangesOrErrorReply);

    /// Removes the credentials created between `delete_begin` and `delete_end`.
    fn remove_logins_created_between_async(
        &mut self,
        delete_begin: Time,
        delete_end: Time,
        callback: PasswordChangesOrErrorReply,
    );

    /// Disables auto sign-in for the origins that `origin_filter` accepts.
    fn disable_auto_sign_in_for_origins_async(
        &mut self,
        origin_filter: &dyn Fn(&GURL) -> bool,
        completion: Box<dyn FnOnce()>,
    );

    /// Returns the smart bubble statistics store, or `None` if there is none.
    fn get_smart_bubble_stats_store(&mut self) -> Option<&mut Self::SmartBubbleStatsStore>;

    /// For the sync codebase only: creates a proxy controller delegate that reacts
    /// to sync events.
    fn create_sync_controller_delegate(&mut self) -> Box<Self::SyncControllerDelegate>;

    /// Propagates the sync initialization event.
    fn on_sync_service_initialized(&mut self, sync_service: &Self::SyncService);

    /// Returns a weak pointer to the instance. Implementations return
    /// `Rc::downgrade(this)`.
    fn as_weak_ptr(this: &Rc<Self>) -> Weak<Self>
    where
        Self: Sized;
}
