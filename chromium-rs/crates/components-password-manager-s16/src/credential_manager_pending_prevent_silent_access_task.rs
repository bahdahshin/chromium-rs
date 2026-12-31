// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/credential_manager_pending_prevent_silent_access_task.h`
//! and `.cc`.
//!
//! The C++ `raw_ptr` delegate is a [`Weak`] pointer here. The consumer is held
//! by the stores as a `Weak` pointer, as the C++ code holds a `base::WeakPtr`,
//! so [`CredentialManagerPendingPreventSilentAccessTask::new`] returns an `Rc`.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s6::password_store_util::get_logins_or_empty_list_on_failure;

/// `CredentialManagerPendingPreventSilentAccessTaskDelegate`: retrieves the
/// stores, and finishes the mediation.
pub trait CredentialManagerPendingPreventSilentAccessTaskDelegate {
    /// Retrieves the profile `PasswordStoreInterface`.
    fn get_profile_password_store(&self) -> Rc<dyn PasswordStoreInterface>;

    /// Retrieves the account `PasswordStoreInterface`. `None` when there is no
    /// account store.
    fn get_account_password_store(&self) -> Option<Rc<dyn PasswordStoreInterface>>;

    /// Finishes the mediation tasks.
    fn done_requiring_user_mediation(&self);
}

/// Notifies the password stores that a list of origins require user mediation.
///
/// Every store request is answered through the [`PasswordStoreConsumer`] impl
/// of this type. The delegate is called once all the requests are answered.
pub struct CredentialManagerPendingPreventSilentAccessTask {
    weak_self: Weak<CredentialManagerPendingPreventSilentAccessTask>,
    /// Weak, as in the C++ code: a delegate that is gone is not called.
    delegate: Weak<dyn CredentialManagerPendingPreventSilentAccessTaskDelegate>,
    /// Number of password store requests to be resolved.
    pending_requests: Cell<i32>,
}

impl CredentialManagerPendingPreventSilentAccessTask {
    /// Creates a task for `delegate`, in an `Rc`, so that the stores can hold a
    /// `Weak` pointer to it.
    pub fn new(
        delegate: Weak<dyn CredentialManagerPendingPreventSilentAccessTaskDelegate>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            delegate,
            pending_requests: Cell::new(0),
        })
    }

    /// Adds an origin to require user mediation.
    pub fn add_origin(&self, form_digest: &PasswordFormDigest) {
        let Some(delegate) = self.delegate.upgrade() else {
            return;
        };
        let consumer: Weak<dyn PasswordStoreConsumer> = self.weak_self.clone();
        delegate
            .get_profile_password_store()
            .get_logins(form_digest, consumer.clone());
        self.pending_requests.set(self.pending_requests.get() + 1);
        if let Some(account_store) = delegate.get_account_password_store() {
            account_store.get_logins(form_digest, consumer);
            self.pending_requests.set(self.pending_requests.get() + 1);
        }
    }
}

impl PasswordStoreConsumer for CredentialManagerPendingPreventSilentAccessTask {
    fn on_get_password_store_results_or_error_from(
        &self,
        store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        let results = get_logins_or_empty_list_on_failure(results_or_error);
        for mut form in results {
            if form.match_type == Some(MatchType::GROUPED) || form.blocked_by_user {
                continue;
            }
            if !form.skip_zero_click {
                form.skip_zero_click = true;
                store.update_login(form, Box::new(|| {}));
            }
        }
        self.pending_requests.set(self.pending_requests.get() - 1);
        if self.pending_requests.get() == 0 {
            if let Some(delegate) = self.delegate.upgrade() {
                delegate.done_requiring_user_mediation();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    use crate::password_store_fake::FakePasswordStore;
    use components_password_manager_s1::browser::password_string::PasswordString;
    use components_password_manager_s4::browser::password_form::Scheme;
    use components_password_manager_s8::password_manager_util::get_signon_realm;
    use url_s2::gurl::GURL;

    const URL: &str = "https://www.example.com/";
    const UNRELATED_URL: &str = "https://www.foo.com/";
    const GROUPED_MATCH_URL: &str = "https://www.grouped.com/";

    fn gurl(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    fn digest_of(url: &GURL) -> PasswordFormDigest {
        PasswordFormDigest::new(Scheme::Html, get_signon_realm(url), url.clone())
    }

    /// `CredentialManagerPendingPreventSilentAccessTaskDelegateMock`.
    struct FakeDelegate {
        profile_store: Rc<FakePasswordStore>,
        account_store: Option<Rc<FakePasswordStore>>,
        done_calls: Cell<u32>,
    }

    impl CredentialManagerPendingPreventSilentAccessTaskDelegate for FakeDelegate {
        fn get_profile_password_store(&self) -> Rc<dyn PasswordStoreInterface> {
            self.profile_store.clone()
        }

        fn get_account_password_store(&self) -> Option<Rc<dyn PasswordStoreInterface>> {
            self.account_store
                .clone()
                .map(|store| store as Rc<dyn PasswordStoreInterface>)
        }

        fn done_requiring_user_mediation(&self) {
            self.done_calls.set(self.done_calls.get() + 1);
        }
    }

    /// `PasswordStoreLoginsUpdateHelper`: records the `skip_zero_click` of the
    /// logins of each result.
    #[derive(Default)]
    struct LoginsRecorder {
        results: RefCell<Vec<Vec<bool>>>,
    }

    impl PasswordStoreConsumer for LoginsRecorder {
        fn on_get_password_store_results_or_error_from(
            &self,
            _store: &dyn PasswordStoreInterface,
            results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
        ) {
            let results = results_or_error.expect("the fake store does not fail");
            self.results.borrow_mut().push(
                results
                    .iter()
                    .map(|credential| credential.skip_zero_click)
                    .collect(),
            );
        }
    }

    fn credential(url: &GURL, username: &str) -> StoredCredential {
        StoredCredential {
            signon_realm: get_signon_realm(url),
            url: url.clone(),
            username_value: username.encode_utf16().collect(),
            password_value: PasswordString::new("password".encode_utf16().collect()),
            ..Default::default()
        }
    }

    struct Fixture {
        profile_store: Rc<FakePasswordStore>,
        account_store: Rc<FakePasswordStore>,
        delegate: Rc<FakeDelegate>,
    }

    impl Fixture {
        fn new(with_account_store: bool) -> Self {
            let profile_store = Rc::new(FakePasswordStore::default());
            let account_store = Rc::new(FakePasswordStore::default());
            let delegate = Rc::new(FakeDelegate {
                profile_store: profile_store.clone(),
                account_store: with_account_store.then(|| account_store.clone()),
                done_calls: Cell::new(0),
            });
            Self {
                profile_store,
                account_store,
                delegate,
            }
        }

        fn task(&self) -> Rc<CredentialManagerPendingPreventSilentAccessTask> {
            let delegate: Rc<dyn CredentialManagerPendingPreventSilentAccessTaskDelegate> =
                self.delegate.clone();
            CredentialManagerPendingPreventSilentAccessTask::new(Rc::downgrade(&delegate))
        }
    }

    /// Asks `store` for the logins of `digest`, and returns the `skip_zero_click`
    /// of each login of the single result.
    fn skip_flags_of(store: &FakePasswordStore, digest: &PasswordFormDigest) -> Vec<bool> {
        let recorder = Rc::new(LoginsRecorder::default());
        let consumer: Rc<dyn PasswordStoreConsumer> = recorder.clone();
        store.get_logins(digest, Rc::downgrade(&consumer));
        store.run_until_idle();
        let results = recorder.results.borrow();
        assert_eq!(results.len(), 1);
        results[0].clone()
    }

    #[test]
    fn notifies_delegate_profile_store_only() {
        let fixture = Fixture::new(false);
        let task = fixture.task();
        task.add_origin(&digest_of(&gurl(URL)));
        fixture.profile_store.run_until_idle();
        assert_eq!(fixture.delegate.done_calls.get(), 1);
    }

    #[test]
    fn notifies_delegate_once_for_profile_and_account_stores() {
        let fixture = Fixture::new(true);
        let task = fixture.task();
        task.add_origin(&digest_of(&gurl(URL)));
        fixture.profile_store.run_until_idle();
        fixture.account_store.run_until_idle();
        assert_eq!(fixture.delegate.done_calls.get(), 1);
    }

    #[test]
    fn same_domain_sets_skip_zero_click() {
        let fixture = Fixture::new(false);
        let form = credential(&gurl(URL), "username");
        fixture.profile_store.add_login_now(form);
        let task = fixture.task();
        let form = &fixture.profile_store.logins_snapshot()[0];
        let digest =
            PasswordFormDigest::new(Scheme::Html, form.signon_realm.clone(), form.url.clone());
        task.add_origin(&digest);
        fixture.profile_store.run_until_idle();
        assert_eq!(skip_flags_of(&fixture.profile_store, &digest), vec![true]);
    }

    #[test]
    fn different_domain_has_no_form_updates() {
        let fixture = Fixture::new(false);
        fixture
            .profile_store
            .add_login_now(credential(&gurl(URL), "username"));
        let task = fixture.task();
        task.add_origin(&digest_of(&gurl(UNRELATED_URL)));
        fixture.profile_store.run_until_idle();
        let digest = digest_of(&gurl(URL));
        assert_eq!(skip_flags_of(&fixture.profile_store, &digest), vec![false]);
    }

    #[test]
    fn ignores_grouped_credentials() {
        let fixture = Fixture::new(false);
        let grouped_url = gurl(GROUPED_MATCH_URL);
        fixture
            .profile_store
            .add_login_now(credential(&grouped_url, "username"));
        let digest = digest_of(&gurl(URL));
        // Registers the grouped domain as weakly affiliated with `URL`.
        fixture.profile_store.set_grouped(&gurl(URL), &grouped_url);
        let task = fixture.task();
        task.add_origin(&digest);
        fixture.profile_store.run_until_idle();
        let query = digest_of(&grouped_url);
        assert_eq!(skip_flags_of(&fixture.profile_store, &query), vec![false]);
    }

    #[test]
    fn ignores_blocked_credentials() {
        let fixture = Fixture::new(false);
        let mut form = StoredCredential {
            signon_realm: URL.to_string(),
            url: gurl(URL),
            ..Default::default()
        };
        form.blocked_by_user = true;
        let query =
            PasswordFormDigest::new(Scheme::Html, form.signon_realm.clone(), form.url.clone());
        fixture.profile_store.add_login_now(form);
        let task = fixture.task();
        task.add_origin(&digest_of(&gurl(URL)));
        fixture.profile_store.run_until_idle();
        assert_eq!(skip_flags_of(&fixture.profile_store, &query), vec![false]);
    }
}
