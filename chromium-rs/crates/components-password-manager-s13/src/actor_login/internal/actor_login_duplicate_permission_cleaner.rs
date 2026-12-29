// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/internal/actor_login_duplicate_permission_cleaner.{h,cc}`.
//!
//! When a credential is saved for an actor login, the cleaner removes the
//! other permissions and the other password entries that duplicate it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s2::browser::actor_login::actor_login_permission_service::ActorLoginPermissionService;
use components_password_manager_s2::browser::actor_login::actor_login_types::{
    Credential, CredentialType,
};
use components_password_manager_s2::browser::actor_login::federated_permission::FederatedPermission;
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_form, to_password_form,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s5::password_manager_metrics_util::histograms;
use components_password_manager_s8::password_manager_util::{
    get_match_type_of_form, is_credential_weak_match_of_form, GetLoginMatchType,
};
use net_http_s4::external::OnceClosure;
use url_parse_s1::Url;

use crate::closures::{Barrier, ConcurrentCallbacks};

/// Removes the duplicate permissions and password entries of a credential.
pub struct ActorLoginDuplicatePermissionCleaner {
    /// Credential for which the new permission was saved. Its permission
    /// should not be removed.
    credential: Credential,
    profile_store: Option<Rc<dyn PasswordStoreInterface>>,
    account_store: Option<Rc<dyn PasswordStoreInterface>>,
    permission_service: Option<Rc<RefCell<dyn ActorLoginPermissionService>>>,
    /// Callbacks for when the password and federated cleanups are complete. Both
    /// are the same barrier.
    overall_barrier: RefCell<Option<Rc<Barrier>>>,
    pending_password_fetches: Cell<i32>,
    pending_matches: RefCell<Vec<PasswordForm>>,
    /// The cleaner itself, for the replies that call its methods.
    weak_self: Weak<Self>,
}

impl ActorLoginDuplicatePermissionCleaner {
    /// Creates a cleaner for `credential`. The stores and the permission service
    /// are borrowed for the duration of the cleanup.
    pub fn new(
        credential: Credential,
        profile_store: Option<Rc<dyn PasswordStoreInterface>>,
        account_store: Option<Rc<dyn PasswordStoreInterface>>,
        permission_service: Option<Rc<RefCell<dyn ActorLoginPermissionService>>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            credential,
            profile_store,
            account_store,
            permission_service,
            overall_barrier: RefCell::new(None),
            pending_password_fetches: Cell::new(0),
            pending_matches: RefCell::new(Vec::new()),
            weak_self: weak_self.clone(),
        })
    }

    /// `Start()`: runs the cleanup. `done_callback` runs once the password and
    /// the federated cleanups are both complete.
    pub fn start(self: &Rc<Self>, check_federated_credentials: bool, done_callback: OnceClosure) {
        histograms().record(
            "PasswordManager.ActorLogin.DuplicatePermissionCleaner.Invocations",
            1,
        );
        let overall_barrier = Barrier::new(2, done_callback);
        *self.overall_barrier.borrow_mut() = Some(Rc::clone(&overall_barrier));

        let deps = Url::default();
        let request_url = self.credential.request_origin.get_url(&deps);
        let digest = PasswordFormDigest::new(
            components_password_manager_s4::browser::password_form::Scheme::Html,
            String::from_utf8_lossy(request_url.spec()).into_owned(),
            request_url.clone(),
        );
        self.pending_password_fetches.set(0);
        let consumer: Weak<dyn PasswordStoreConsumer> = Rc::downgrade(self) as _;
        if let Some(profile_store) = &self.profile_store {
            profile_store.get_logins(&digest, consumer.clone());
            self.pending_password_fetches
                .set(self.pending_password_fetches.get() + 1);
        }
        if let Some(account_store) = &self.account_store {
            account_store.get_logins(&digest, consumer);
            self.pending_password_fetches
                .set(self.pending_password_fetches.get() + 1);
        }
        if self.pending_password_fetches.get() == 0 {
            self.on_passwords_cleared();
        }
        if check_federated_credentials {
            if let Some(permission_service) = &self.permission_service {
                // The service may answer while its `RefCell` is borrowed for the
                // call. The answer is then kept and handled after the borrow ends,
                // since handling it deletes permissions through the same service.
                let in_call = Rc::new(Cell::new(true));
                let early_reply: Rc<RefCell<Option<Vec<FederatedPermission>>>> =
                    Rc::new(RefCell::new(None));
                let weak = Rc::downgrade(self);
                {
                    let in_call = Rc::clone(&in_call);
                    let early_reply = Rc::clone(&early_reply);
                    permission_service
                        .borrow_mut()
                        .list_permissions_for_embedder_origin(
                            &self.credential.request_origin,
                            Box::new(move |permissions| {
                                if in_call.get() {
                                    *early_reply.borrow_mut() = Some(permissions);
                                    return;
                                }
                                if let Some(cleaner) = weak.upgrade() {
                                    cleaner.on_federated_permissions_listed(permissions);
                                }
                            }),
                        );
                }
                in_call.set(false);
                let reply = early_reply.borrow_mut().take();
                if let Some(permissions) = reply {
                    self.on_federated_permissions_listed(permissions);
                }
            }
        } else {
            self.on_federated_permissions_cleared();
        }
    }

    /// `ClearPasswordPermissions()`: removes the duplicate password entries that
    /// are approved for the actor login, and marks them as not approved.
    fn clear_password_permissions(self: &Rc<Self>) {
        let pending_matches = self.pending_matches.borrow();
        let credential_username = utf16(&self.credential.username);
        let federated_exact_match_exists = self.credential.credential_type
            == CredentialType::Federated
            && pending_matches.iter().any(|candidate| {
                candidate.username_value == credential_username
                    && get_match_type_of_form(candidate) == GetLoginMatchType::Exact
            });
        let mut account_updates: Vec<StoredCredential> = Vec::new();
        let mut profile_updates: Vec<StoredCredential> = Vec::new();
        for form in pending_matches.iter() {
            if self.should_skip_password_credential(form, federated_exact_match_exists) {
                continue;
            }
            let mut updated_form = form.clone();
            updated_form.actor_login_approved = false;
            if updated_form.is_using_account_store() {
                account_updates.push(from_password_form(updated_form));
            } else {
                profile_updates.push(from_password_form(updated_form));
            }
        }
        drop(pending_matches);
        histograms().record(
            "PasswordManager.ActorLogin.DuplicatePermissionCleaner.PasswordsDeleted",
            i64::try_from(account_updates.len() + profile_updates.len()).unwrap_or(i64::MAX),
        );
        let pending_updates =
            usize::from(!account_updates.is_empty()) + usize::from(!profile_updates.is_empty());
        if pending_updates == 0 {
            self.on_passwords_cleared();
            return;
        }
        let weak = Rc::downgrade(self);
        let barrier = Barrier::new(
            pending_updates,
            Box::new(move || {
                if let Some(cleaner) = weak.upgrade() {
                    cleaner.on_passwords_cleared();
                }
            }),
        );
        if !account_updates.is_empty() {
            if let Some(account_store) = &self.account_store {
                account_store.update_logins(account_updates, barrier.signal_closure());
            } else {
                barrier.signal();
            }
        }
        if !profile_updates.is_empty() {
            if let Some(profile_store) = &self.profile_store {
                profile_store.update_logins(profile_updates, barrier.signal_closure());
            } else {
                barrier.signal();
            }
        }
    }

    /// `ShouldSkipPasswordCredential()`.
    fn should_skip_password_credential(
        &self,
        form: &PasswordForm,
        federated_exact_match_exists: bool,
    ) -> bool {
        if !form.actor_login_approved {
            return true;
        }
        let credential_username = utf16(&self.credential.username);
        if self.credential.credential_type == CredentialType::Password
            && form.username_value == credential_username
            && form.signon_realm == self.credential.signon_realm
        {
            return true;
        }
        // Skip password credentials that belong to the same account as the
        // federated credential. This is either an exact match if one exists, or if
        // not, it can be an affiliated match.
        let match_type = get_match_type_of_form(form);
        let is_exact_match = match_type == GetLoginMatchType::Exact;
        let is_affiliated_match = match_type == GetLoginMatchType::Affiliated;
        if self.credential.credential_type == CredentialType::Federated
            && form.username_value == credential_username
        {
            if federated_exact_match_exists && is_exact_match {
                return true;
            }
            if !federated_exact_match_exists && is_affiliated_match {
                return true;
            }
        }
        is_credential_weak_match_of_form(form)
    }

    /// `OnFederatedPermissionsListed()`: removes the federated permissions that
    /// duplicate the credential.
    fn on_federated_permissions_listed(self: &Rc<Self>, permissions: Vec<FederatedPermission>) {
        let concurrent = ConcurrentCallbacks::new();
        let mut deleted_count: i64 = 0;
        let credential_username = utf16(&self.credential.username);
        for permission in &permissions {
            if self.credential.credential_type == CredentialType::Federated
                && permission.matches_federated_credential(&self.credential)
            {
                continue;
            }
            // The permission given for the password credential corresponding to
            // the same account should also not be removed.
            if self.credential.credential_type == CredentialType::Password
                && utf16(&permission.chosen_account_email) == credential_username
            {
                continue;
            }
            if let Some(permission_service) = &self.permission_service {
                permission_service.borrow_mut().delete_permission(
                    &self.credential.request_origin,
                    &permission.chosen_account_email,
                    concurrent.create_callback(),
                );
            }
            deleted_count += 1;
        }
        histograms().record(
            "PasswordManager.ActorLogin.DuplicatePermissionCleaner.FederatedDeleted",
            deleted_count,
        );
        let weak = Rc::downgrade(self);
        concurrent.done(Box::new(move || {
            if let Some(cleaner) = weak.upgrade() {
                cleaner.on_federated_permissions_cleared();
            }
        }));
    }

    /// `OnPasswordsCleared()`.
    fn on_passwords_cleared(&self) {
        self.signal_barrier();
    }

    /// `OnFederatedPermissionsCleared()`.
    fn on_federated_permissions_cleared(&self) {
        self.signal_barrier();
    }

    /// Both cleanups signal the same barrier, which runs the done callback once
    /// both have completed.
    fn signal_barrier(&self) {
        let barrier = self.overall_barrier.borrow().clone();
        if let Some(barrier) = barrier {
            barrier.signal();
        }
    }
}

impl PasswordStoreConsumer for ActorLoginDuplicatePermissionCleaner {
    /// `OnGetPasswordStoreResultsOrErrorFrom()`: collects the matches of one
    /// store, and runs the cleanup once both stores have replied.
    fn on_get_password_store_results_or_error_from(
        &self,
        _store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        if let Ok(results) = results_or_error {
            let mut pending = self.pending_matches.borrow_mut();
            for match_ in &results {
                pending.push(to_password_form(match_));
            }
        }
        self.pending_password_fetches
            .set(self.pending_password_fetches.get() - 1);
        if self.pending_password_fetches.get() == 0 {
            if let Some(cleaner) = self.weak_self.upgrade() {
                cleaner.clear_password_permissions();
            }
        }
    }
}

/// The UTF-16 form of a username, as the password forms store it.
fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
