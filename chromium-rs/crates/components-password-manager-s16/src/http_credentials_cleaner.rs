// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/http_credentials_cleaner.h`
//! and `.cc`.
//!
//! The C++ `base::Time::Now()` is the `clock`, and the histogram is the
//! `Histograms` stand-in of `chromium_base`. The HSTS query of the C++ code
//! is the [`HstsQuery`] trait. Its production implementation is
//! [`NetworkContextHstsQuery`], which calls
//! `hsts_query::post_hsts_query_for_host_and_network_context`.
//!
//! The C++ class holds `this` in a `base::WeakPtrFactory`, for the store
//! callback and the HSTS callbacks. Here [`HttpCredentialCleaner::new`]
//! returns an `Rc`, and those callbacks hold a `Weak` of it.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s1::common::password_manager_pref_names::LAST_TIME_OBSOLETE_HTTP_CREDENTIALS_REMOVED;
use components_password_manager_s13::http_password_store_migrator::HttpPasswordStoreMigrator;
use components_password_manager_s2::browser::hsts_query::{
    post_hsts_query_for_host_and_network_context, HstsCallback, HstsResult,
};
use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme};
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_form, to_password_forms,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s8::password_manager_util::get_signon_realm_with_protocol_excluded;
use components_prefs_s2::pref_service::PrefService;
use net_http_s4::external::SequencedTaskRunner;
use url_parse_s1::Url;
use url_s3::origin::Origin;

use crate::credentials_cleaner::{
    remove_non_http_or_https_forms, CredentialsCleaner, CredentialsCleanerObserver,
};

/// The histogram of the outcome of each HTTP credential.
pub const HTTP_CREDENTIALS_HISTOGRAM: &str = "PasswordManager.HttpCredentials2";

/// `HttpCredentialCleaner::HttpCredentialType`. The values are recorded in the
/// histogram, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum HttpCredentialType {
    /// There is a conflicting HTTPS credential, and HSTS is not enabled.
    HasConflictingHttpsWithoutHsts = 0,
    /// There is a conflicting HTTPS credential, and HSTS is enabled.
    HasConflictingHttpsWithHsts = 1,
    /// There is an equivalent HTTPS credential, and HSTS is not enabled.
    HasEquivalentHttpsWithoutHsts = 2,
    /// There is an equivalent HTTPS credential, and HSTS is enabled.
    HasEquivalentHttpsWithHsts = 3,
    /// There is no matching HTTPS credential, and HSTS is not enabled.
    HasNoMatchingHttpsWithoutHsts = 4,
    /// There is no matching HTTPS credential, and HSTS is enabled.
    HasNoMatchingHttpsWithHsts = 5,
}

/// The time that should pass in order to do the clean-up again, in days.
pub const CLEAN_UP_DELAY_IN_DAYS: i64 = 90;

/// `HSTS` query of the HTTP credentials. The C++ code calls
/// `PostHSTSQueryForHostAndNetworkContext`, which needs a network context.
/// The callback runs later, not inside this call.
pub trait HstsQuery {
    /// Asks whether `origin` has HSTS. `callback` gets the answer once.
    fn post_hsts_query(&self, origin: &Origin, callback: HstsCallback);
}

/// The production [`HstsQuery`]: it asks the network context that
/// `network_context_getter` returns. It is `None` when the owner of the
/// network context is gone.
pub struct NetworkContextHstsQuery {
    task_runner: Rc<dyn SequencedTaskRunner>,
    network_context_getter: Box<dyn Fn() -> Option<Rc<dyn NetworkContext>>>,
}

impl NetworkContextHstsQuery {
    /// `network_context_getter` is `base::RepeatingCallback<NetworkContext*()>`.
    pub fn new(
        task_runner: Rc<dyn SequencedTaskRunner>,
        network_context_getter: Box<dyn Fn() -> Option<Rc<dyn NetworkContext>>>,
    ) -> Self {
        Self {
            task_runner,
            network_context_getter,
        }
    }
}

impl HstsQuery for NetworkContextHstsQuery {
    fn post_hsts_query(&self, origin: &Origin, callback: HstsCallback) {
        let network_context = (self.network_context_getter)();
        post_hsts_query_for_host_and_network_context(
            &*self.task_runner,
            origin,
            network_context.as_deref(),
            callback,
        );
    }
}

/// `FormKey`: the signon realm without the protocol, the scheme and the
/// username of a form.
type FormKey = (String, Scheme, Vec<u16>);

/// Cleans up the HTTP credentials of the store: an HTTP credential that HSTS
/// upgrades is removed when an HTTPS credential with the same password exists,
/// and moved to HTTPS when no HTTPS credential exists.
pub struct HttpCredentialCleaner {
    weak_self: Weak<HttpCredentialCleaner>,
    /// The credentials are cleaned in this store.
    store: Rc<dyn PasswordStoreInterface>,
    hsts: Rc<dyn HstsQuery>,
    /// Records the time (in seconds) when the clean-up was performed.
    prefs: Rc<PrefService>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    /// Map from the `FormKey` of HTTPS forms to the passwords of that key.
    https_credentials_map: RefCell<BTreeMap<FormKey, BTreeSet<Vec<u16>>>>,
    /// Receives the completion of the clean-up. Set by `start_cleaning`.
    observer: RefCell<Option<Weak<dyn CredentialsCleanerObserver>>>,
    /// The number of HTTP credentials whose HSTS answers were received.
    processed_results: Cell<usize>,
    /// The number of HTTP credentials from the store.
    total_http_credentials: Cell<usize>,
}

impl HttpCredentialCleaner {
    /// `HttpCredentialCleaner(store, network_context_getter, prefs)`. The
    /// HSTS queries, the clock and the histograms are the other arguments.
    pub fn new(
        store: Rc<dyn PasswordStoreInterface>,
        hsts: Rc<dyn HstsQuery>,
        prefs: Rc<PrefService>,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            store,
            hsts,
            prefs,
            clock,
            histograms,
            https_credentials_map: RefCell::new(BTreeMap::new()),
            observer: RefCell::new(None),
            processed_results: Cell::new(0),
            total_http_credentials: Cell::new(0),
        })
    }

    /// `OnGetPasswordStoreResultsOrErrorFrom`.
    fn on_get_results(
        &self,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        let Ok(results) = results_or_error else {
            self.cleaning_completed();
            return;
        };
        // Non HTTP or HTTPS credentials are ignored, in particular Android or
        // federated credentials.
        for form in remove_non_http_or_https_forms(to_password_forms(results)) {
            let key: FormKey = (
                get_signon_realm_with_protocol_excluded(&form).to_string(),
                form.scheme,
                form.username_value.clone(),
            );
            if form.url.scheme_is(b"http") {
                let origin = Origin::create(&Url::default(), &form.url);
                let weak = self.weak_self.clone();
                let key_for_callback = key.clone();
                self.hsts.post_hsts_query(
                    &origin,
                    Box::new(move |result| {
                        if let Some(cleaner) = weak.upgrade() {
                            cleaner.on_hsts_query_result(form, key_for_callback, result);
                        }
                    }),
                );
                self.total_http_credentials
                    .set(self.total_http_credentials.get() + 1);
            } else {
                // HTTPS.
                self.https_credentials_map
                    .borrow_mut()
                    .entry(key)
                    .or_default()
                    .insert(form.password_value.value());
            }
        }
        // This is needed in case of empty `results`.
        self.set_pref_if_done();
    }

    /// `OnHSTSQueryResult`. The `Cleanup` of the C++ code is the call of
    /// `set_pref_if_done` at the end, which also runs on the early return.
    fn on_hsts_query_result(&self, form: PasswordForm, key: FormKey, hsts_result: HstsResult) {
        self.processed_results.set(self.processed_results.get() + 1);
        self.apply_hsts_result(&form, &key, hsts_result);
        self.set_pref_if_done();
    }

    fn apply_hsts_result(&self, form: &PasswordForm, key: &FormKey, hsts_result: HstsResult) {
        if hsts_result == HstsResult::Error {
            return;
        }
        let is_hsts = hsts_result == HstsResult::Yes;
        let password = form.password_value.value();
        // None: no HTTPS credential has this key. Some(true): one has the same
        // password. Some(false): one has another password.
        let matching = self
            .https_credentials_map
            .borrow()
            .get(key)
            .map(|passwords| passwords.contains(&password));
        match matching {
            None => {
                // Credentials are not migrated yet.
                self.histograms.record(
                    HTTP_CREDENTIALS_HISTOGRAM,
                    if is_hsts {
                        HttpCredentialType::HasNoMatchingHttpsWithHsts
                    } else {
                        HttpCredentialType::HasNoMatchingHttpsWithoutHsts
                    } as i64,
                );
                if is_hsts {
                    // Migrate credentials to HTTPS, by moving them.
                    self.store.add_login(
                        from_password_form(HttpPasswordStoreMigrator::migrate_http_form_to_https(
                            form,
                        )),
                        Box::new(|| {}),
                    );
                    self.store.remove_login(&from_password_form(form.clone()));
                }
            }
            Some(true) => {
                // The password store contains the same credentials (signon_realm,
                // scheme, username and password) on HTTPS version of the form.
                self.histograms.record(
                    HTTP_CREDENTIALS_HISTOGRAM,
                    if is_hsts {
                        HttpCredentialType::HasEquivalentHttpsWithHsts
                    } else {
                        HttpCredentialType::HasEquivalentHttpsWithoutHsts
                    } as i64,
                );
                if is_hsts {
                    // This HTTP credential is no more used.
                    self.store.remove_login(&from_password_form(form.clone()));
                }
            }
            Some(false) => {
                self.histograms.record(
                    HTTP_CREDENTIALS_HISTOGRAM,
                    if is_hsts {
                        HttpCredentialType::HasConflictingHttpsWithHsts
                    } else {
                        HttpCredentialType::HasConflictingHttpsWithoutHsts
                    } as i64,
                );
            }
        }
    }

    /// `SetPrefIfDone`: after all HTTP credentials are processed, records the
    /// time and informs the observer.
    fn set_pref_if_done(&self) {
        if self.processed_results.get() != self.total_http_credentials.get() {
            return;
        }
        let seconds = (self.clock.now() - Time::UNIX_EPOCH).in_secs_f64();
        self.prefs
            .set_double(LAST_TIME_OBSOLETE_HTTP_CREDENTIALS_REMOVED, seconds);
        self.cleaning_completed();
    }

    fn cleaning_completed(&self) {
        let observer = self.observer.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(observer) = observer {
            observer.cleaning_completed();
        }
    }
}

impl CredentialsCleaner for HttpCredentialCleaner {
    /// `NeedsCleaning`: whether the last clean-up is at least
    /// [`CLEAN_UP_DELAY_IN_DAYS`] days old.
    fn needs_cleaning(&self) -> bool {
        let last_seconds = self
            .prefs
            .get_double(LAST_TIME_OBSOLETE_HTTP_CREDENTIALS_REMOVED);
        let last = Time::UNIX_EPOCH + TimeDelta::from_secs_f64(last_seconds);
        (self.clock.now() - last).in_days() >= CLEAN_UP_DELAY_IN_DAYS
    }

    /// `StartCleaning(observer)`: reads the autofillable logins of the store.
    fn start_cleaning(&self, observer: Weak<dyn CredentialsCleanerObserver>) {
        debug_assert!(self.observer.borrow().is_none());
        *self.observer.borrow_mut() = Some(observer);
        let consumer: Weak<dyn PasswordStoreConsumer> = self.weak_self.clone();
        self.store.get_autofillable_logins(consumer);
    }
}

impl PasswordStoreConsumer for HttpCredentialCleaner {
    fn on_get_password_store_results_or_error_from(
        &self,
        _store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        self.on_get_results(results_or_error);
    }
}

#[cfg(test)]
mod tests;
