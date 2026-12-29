// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/insecure_credentials_helper.{h,cc}`.
//!
//! Marks a credential as phished, or clears that mark, for the stored
//! credentials that match a reused-password report.
//!
//! The C++ helper deletes itself after its store reply (`base::Owned`). Here a
//! thread-local registry keeps the helper alive until that reply arrives.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s4::browser::password_form::{
    InsecureType, InsecurityMetadata, IsMuted, TriggerBackendNotification,
};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s6::password_reuse_detector::MatchingReusedCredential;
use net_http_s4::external::OnceClosure;

/// The change that the helper applies to the matching credentials.
#[derive(Clone)]
enum Operation {
    /// Marks the matching credentials as phished.
    Add(MatchingReusedCredential),
    /// Clears the phished mark of the matching credentials.
    Remove(MatchingReusedCredential),
}

/// Looks up the credentials of one reused-password report, then applies an
/// operation to them.
struct InsecureCredentialsHelper {
    operation: RefCell<Option<Operation>>,
    store: Rc<dyn PasswordStoreInterface>,
}

thread_local! {
    /// The helpers that wait for a store reply. Each is removed by its reply.
    static PENDING_HELPERS: RefCell<Vec<Rc<InsecureCredentialsHelper>>> =
        const { RefCell::new(Vec::new()) };
}

impl InsecureCredentialsHelper {
    /// Starts `operation` on the credentials of `credential`'s digest.
    fn start(store: &Rc<dyn PasswordStoreInterface>, operation: Operation) {
        let credential = match &operation {
            Operation::Add(credential) | Operation::Remove(credential) => credential.clone(),
        };
        let helper = Rc::new(Self {
            operation: RefCell::new(Some(operation)),
            store: Rc::clone(store),
        });
        let digest = PasswordFormDigest::new(
            components_password_manager_s4::browser::password_form::Scheme::Html,
            credential.signon_realm.clone(),
            credential.url.clone(),
        );
        PENDING_HELPERS.with(|pending| pending.borrow_mut().push(Rc::clone(&helper)));
        let consumer: Weak<dyn PasswordStoreConsumer> = Rc::downgrade(&helper) as _;
        store.get_logins(&digest, consumer);
    }

    /// Applies `operation` to the stored forms that match the credential.
    fn apply(&self, operation: Operation, results: Vec<StoredCredential>) {
        match operation {
            Operation::Add(credential) => {
                for mut form in results {
                    if form.signon_realm == credential.signon_realm
                        && form.username_value == credential.username
                        && !form.password_issues.contains_key(&InsecureType::Phished)
                    {
                        form.password_issues.insert(
                            InsecureType::Phished,
                            InsecurityMetadata::new(
                                now(),
                                IsMuted(false),
                                TriggerBackendNotification(false),
                            ),
                        );
                        self.store.update_login(form, no_op());
                    }
                }
            }
            Operation::Remove(credential) => {
                for mut form in results {
                    if form.signon_realm == credential.signon_realm
                        && form.username_value == credential.username
                        && form.password_issues.contains_key(&InsecureType::Phished)
                    {
                        form.password_issues.remove(&InsecureType::Phished);
                        self.store.update_login(form, no_op());
                    }
                }
            }
        }
    }
}

impl PasswordStoreConsumer for InsecureCredentialsHelper {
    /// `OnGetPasswordStoreResultsOrErrorFrom()`: on a failed lookup the
    /// operation runs with no results.
    fn on_get_password_store_results_or_error_from(
        &self,
        _store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        let results = results_or_error.unwrap_or_default();
        let operation = self.operation.borrow_mut().take();
        if let Some(operation) = operation {
            self.apply(operation, results);
        }
        // The helper is released after its reply, as the C++ `base::Owned` does.
        let this = self as *const Self as usize;
        PENDING_HELPERS.with(|pending| {
            pending
                .borrow_mut()
                .retain(|helper| Rc::as_ptr(helper) as usize != this);
        });
    }
}

/// `base::Time::Now()`, from the system clock.
fn now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// The completion closure of an update that nobody waits for.
fn no_op() -> OnceClosure {
    Box::new(|| {})
}

/// `AddPhishedCredentials()`: marks the stored credentials that match
/// `credential` as phished.
pub fn add_phished_credentials(
    store: &Rc<dyn PasswordStoreInterface>,
    credential: &MatchingReusedCredential,
) {
    InsecureCredentialsHelper::start(store, Operation::Add(credential.clone()));
}

/// `RemovePhishedCredentials()`: clears the phished mark of the stored
/// credentials that match `credential`.
pub fn remove_phished_credentials(
    store: &Rc<dyn PasswordStoreInterface>,
    credential: &MatchingReusedCredential,
) {
    InsecureCredentialsHelper::start(store, Operation::Remove(credential.clone()));
}
