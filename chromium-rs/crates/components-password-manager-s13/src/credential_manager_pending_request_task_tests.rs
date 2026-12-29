// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the pending `navigator.credentials.get()` request, ported from
//! `credential_manager_pending_request_task_unittest.cc`.
//!
//! The C++ tests use real test password stores. Here the stores are fakes, and
//! the harness delivers their replies with the forms the stores hold. The C++
//! `TEST_P` tests for `kDeviceReauthRefactor` run both values of the feature,
//! as `for_each_refactor_setting` does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use components_autofill_s6::components::password_manager::core::common::credential_manager_types::{
    CredentialInfo, CredentialMediationRequirement, CredentialType,
};
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme, Store};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_forms,
};
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use net_cert_s2::cert_status_flags::CertStatus;
use net_http_s4::external::SequencedTaskRunner;
use url_parse_s1::{gurl, Url};
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::credential_manager_pending_request_task::{
    CredentialManagerPendingRequestClient, CredentialManagerPendingRequestTask,
    CredentialManagerPendingRequestTaskDelegate, SendCredentialCallback,
};
use crate::form_fetcher_impl::{FormFetcherClient, FormFetcherLogger};
use crate::test_fakes::{not_used, FakeStore, FakeTaskRunner};

const ORIGIN: &str = "http://www.example.com/";

fn u(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `GetFormDigest()`.
fn form_digest() -> PasswordFormDigest {
    PasswordFormDigest::new(Scheme::Html, ORIGIN.to_owned(), gurl(ORIGIN))
}

/// The client of the request. Its stores are the fake stores of the test.
#[derive(Default)]
struct FakeClient {
    profile: Option<Rc<FakeStore>>,
    account: RefCell<Option<Rc<FakeStore>>>,
    task_runner: Rc<FakeTaskRunner>,
    reauth_required: Cell<bool>,
    /// The value of `kDeviceReauthRefactor`.
    refactor_enabled: Cell<bool>,
    /// Calls of `IsReauthBeforeFillingRequired`.
    reauth_refactor_calls: Cell<u32>,
    /// Calls of `IsReauthBeforeFillingRequiredLegacy`.
    reauth_legacy_calls: Cell<u32>,
    auto_signin_notified: RefCell<Vec<Vec<PasswordForm>>>,
    prompted: RefCell<Vec<Vec<PasswordForm>>>,
    events: Rc<RefCell<Vec<&'static str>>>,
}

impl FormFetcherClient for FakeClient {
    fn logger(&self) -> Option<Box<dyn FormFetcherLogger + '_>> {
        None
    }

    fn profile_password_store(&self) -> Option<Rc<dyn PasswordStoreInterface>> {
        self.profile
            .clone()
            .map(|store| store as Rc<dyn PasswordStoreInterface>)
    }

    fn account_password_store(&self) -> Option<Rc<dyn PasswordStoreInterface>> {
        self.account
            .borrow()
            .clone()
            .map(|store| store as Rc<dyn PasswordStoreInterface>)
    }

    fn is_account_storage_active(&self) -> bool {
        self.account.borrow().is_some()
    }

    fn network_context(
        &self,
    ) -> Option<
        Rc<dyn chromium_mojom::services::network::public::mojom::network_context::NetworkContext>,
    > {
        None
    }

    fn task_runner(&self) -> Rc<dyn SequencedTaskRunner> {
        self.task_runner.clone()
    }
}

impl CredentialManagerPendingRequestClient for FakeClient {
    fn main_frame_cert_status(&self) -> CertStatus {
        CertStatus::default()
    }

    fn is_filling_enabled(&self, _origin: &Origin) -> bool {
        true
    }

    fn has_actor_task_on_tab(&self) -> bool {
        false
    }

    fn is_device_reauth_refactor_enabled(&self) -> bool {
        self.refactor_enabled.get()
    }

    fn is_reauth_before_filling_required(&self) -> bool {
        self.reauth_refactor_calls
            .set(self.reauth_refactor_calls.get() + 1);
        self.reauth_required.get()
    }

    fn is_reauth_before_filling_required_legacy(&self) -> bool {
        self.reauth_legacy_calls
            .set(self.reauth_legacy_calls.get() + 1);
        self.reauth_required.get()
    }

    fn should_show_auto_sign_in_prompt_first_run_experience(&self) -> bool {
        // The test profile has seen the first-run experience.
        false
    }

    fn password_was_autofilled(
        &self,
        _non_federated_matches: &[components_password_manager_s4::browser::password_store::stored_credential::StoredCredential],
        _origin: &Origin,
        _federated_matches: &[components_password_manager_s4::browser::password_store::stored_credential::StoredCredential],
        _was_autofilled_on_pageload: bool,
    ) {
    }

    fn notify_user_auto_signin(&self, forms: Vec<PasswordForm>, _origin: &Origin) {
        self.events.borrow_mut().push("notify");
        self.auto_signin_notified.borrow_mut().push(forms);
    }

    fn notify_user_could_be_auto_signed_in(&self, _form: PasswordForm) {
        not_used("notify_user_could_be_auto_signed_in")
    }

    fn prompt_user_to_choose_credentials(
        &self,
        forms: Vec<PasswordForm>,
        _origin: &Origin,
        _callback: Box<dyn FnOnce(Option<PasswordForm>)>,
    ) -> bool {
        self.prompted.borrow_mut().push(forms);
        true
    }
}

/// The delegate of the request.
struct FakeDelegate {
    client: Rc<FakeClient>,
    origin: Origin,
    zero_click: Cell<bool>,
    zero_click_calls: Cell<usize>,
    sent: RefCell<Vec<CredentialType>>,
    events: Rc<RefCell<Vec<&'static str>>>,
    /// Runs in `send_credential()`, as the C++ test drops the task there.
    on_send: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl CredentialManagerPendingRequestTaskDelegate for FakeDelegate {
    fn is_zero_click_allowed(&self) -> bool {
        self.zero_click_calls.set(self.zero_click_calls.get() + 1);
        self.zero_click.get()
    }

    fn origin(&self) -> Origin {
        self.origin.clone()
    }

    fn client(&self) -> Rc<dyn CredentialManagerPendingRequestClient> {
        self.client.clone()
    }

    fn send_credential(&self, _send_callback: SendCredentialCallback, credential: CredentialInfo) {
        self.events.borrow_mut().push("send");
        self.sent.borrow_mut().push(credential.credential_type);
        let on_send = self.on_send.borrow_mut().take();
        if let Some(on_send) = on_send {
            on_send();
        }
    }

    fn send_password_form(
        &self,
        _send_callback: SendCredentialCallback,
        _mediation: CredentialMediationRequirement,
        _form: Option<&PasswordForm>,
    ) {
        not_used("send_password_form")
    }
}

/// `PasswordForm` in `store`, with the store set as the real store sets it.
fn in_store(mut form: PasswordForm, store: Store) -> PasswordForm {
    form.in_store = store;
    form
}

/// The objects of one test.
struct Harness {
    client: Rc<FakeClient>,
    delegate: Rc<FakeDelegate>,
    profile_forms: Vec<PasswordForm>,
    account_forms: Vec<PasswordForm>,
    /// The form of the test, `form_` in the C++ fixture.
    form: PasswordForm,
    events: Rc<RefCell<Vec<&'static str>>>,
}

impl Harness {
    fn new() -> Self {
        let profile = Rc::new(FakeStore::default());
        let account = Rc::new(FakeStore::default());
        let events = Rc::new(RefCell::new(Vec::new()));
        let client = Rc::new(FakeClient {
            profile: Some(profile.clone()),
            account: RefCell::new(Some(account.clone())),
            events: events.clone(),
            ..FakeClient::default()
        });
        let origin = Origin::create(&Url::default(), &gurl(ORIGIN));
        let delegate = Rc::new(FakeDelegate {
            client: client.clone(),
            origin,
            zero_click: Cell::new(false),
            zero_click_calls: Cell::new(0),
            sent: RefCell::new(Vec::new()),
            events: events.clone(),
            on_send: RefCell::new(None),
        });
        let form = PasswordForm {
            username_value: u("Username"),
            password_value: PasswordString::new(u("Password")),
            url: gurl(ORIGIN),
            signon_realm: ORIGIN.to_owned(),
            scheme: Scheme::Html,
            skip_zero_click: false,
            match_type: Some(MatchType::EXACT),
            ..PasswordForm::default()
        };
        Self {
            client,
            delegate,
            profile_forms: Vec::new(),
            account_forms: Vec::new(),
            form,
            events,
        }
    }

    /// The form of the test, stored in the profile store.
    fn add_profile(&mut self, form: PasswordForm) {
        self.profile_forms.push(form);
    }

    /// The form of the test, stored in the account store.
    fn add_account(&mut self, form: PasswordForm) {
        self.account_forms.push(form);
    }

    /// Creates the request. Its replies are delivered by `deliver()`.
    fn create(
        &self,
        mediation: CredentialMediationRequirement,
        include_passwords: bool,
        federations: &[Origin],
    ) -> Rc<CredentialManagerPendingRequestTask> {
        let delegate: Rc<dyn CredentialManagerPendingRequestTaskDelegate> = self.delegate.clone();
        CredentialManagerPendingRequestTask::new(
            delegate,
            Box::new(|_info: CredentialInfo| {}),
            mediation,
            include_passwords,
            federations,
            form_digest(),
        )
    }

    /// The stores answer the request with their forms, as the C++ stores do
    /// once the request has asked them.
    fn deliver(&self) {
        type Entry<'a> = (Option<Rc<FakeStore>>, &'a [PasswordForm], Store);
        let stores: [Entry; 2] = [
            (
                self.client.profile.clone(),
                &self.profile_forms,
                Store::PROFILE_STORE,
            ),
            (
                self.client.account.borrow().clone(),
                &self.account_forms,
                Store::ACCOUNT_STORE,
            ),
        ];
        for (store, forms, kind) in stores {
            let Some(store) = store else { continue };
            let forms: Vec<PasswordForm> = forms
                .iter()
                .cloned()
                .map(|form| in_store(form, kind))
                .collect();
            let consumer = store
                .newest_consumer_for(&form_digest())
                .expect("GetLogins was called")
                .upgrade()
                .expect("the request is alive");
            consumer.on_get_password_store_results_or_error_from(
                &*store,
                Ok(from_password_forms(forms)),
            );
        }
    }

    /// `CredentialManagerPendingRequestTask task(...)`, then `RunAllPendingTasks()`.
    fn run(
        &self,
        mediation: CredentialMediationRequirement,
        include_passwords: bool,
        federations: &[Origin],
    ) -> Rc<CredentialManagerPendingRequestTask> {
        let task = self.create(mediation, include_passwords, federations);
        self.deliver();
        task
    }

    fn prompted(&self) -> Vec<Vec<PasswordForm>> {
        self.client.prompted.borrow().clone()
    }

    fn assert_prompted_unordered(&self, expected: &[PasswordForm]) {
        let prompted = self.prompted();
        assert_eq!(prompted.len(), 1, "the chooser is shown once");
        assert_unordered(&prompted[0], expected);
    }

    fn sent(&self) -> Vec<CredentialType> {
        self.delegate.sent.borrow().clone()
    }
}

/// `UnorderedPasswordFormElementsAre()`: the forms are the same, in any order.
fn assert_unordered(actual: &[PasswordForm], expected: &[PasswordForm]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} != {expected:?}");
    let mut remaining: Vec<&PasswordForm> = expected.iter().collect();
    for form in actual {
        let index = remaining
            .iter()
            .position(|candidate| *candidate == form)
            .unwrap_or_else(|| panic!("unexpected form {form:?} in {actual:?}"));
        remaining.remove(index);
    }
}

#[test]
fn only_profile_store() {
    let mut h = Harness::new();
    h.client.account.borrow_mut().take();
    h.add_profile(in_store(h.form.clone(), Store::PROFILE_STORE));
    h.add_profile(in_store(h.form.clone(), Store::PROFILE_STORE));
    let _ = h.run(CredentialMediationRequirement::Optional, true, &[]);
    // Both forms come from the profile store, and the form is shown once.
    let expected = vec![in_store(h.form.clone(), Store::PROFILE_STORE)];
    let prompted = h.prompted();
    assert_eq!(prompted.len(), 1);
    assert_eq!(prompted[0].len(), 1, "{:?}", prompted[0]);
    assert_unordered(&prompted[0], &expected);
}

#[test]
fn same_username_different_passwords_in_both_stores() {
    let mut h = Harness::new();
    let mut profile_form = h.form.clone();
    profile_form.password_value = PasswordString::new(u("ProfilePassword"));
    let mut account_form = h.form.clone();
    account_form.password_value = PasswordString::new(u("AccountPassword"));
    h.add_profile(profile_form.clone());
    h.add_account(account_form.clone());
    let _ = h.run(CredentialMediationRequirement::Optional, true, &[]);
    h.assert_prompted_unordered(&[
        in_store(profile_form, Store::PROFILE_STORE),
        in_store(account_form, Store::ACCOUNT_STORE),
    ]);
}

#[test]
fn same_username_same_passwords_in_both_stores() {
    let mut h = Harness::new();
    h.add_profile(h.form.clone());
    h.add_account(h.form.clone());
    let _ = h.run(CredentialMediationRequirement::Optional, true, &[]);
    h.assert_prompted_unordered(&[in_store(
        h.form.clone(),
        Store::PROFILE_STORE | Store::ACCOUNT_STORE,
    )]);
}

/// The federated form of the tests: a federation at `https://google.com/`.
fn set_federated(form: &mut PasswordForm) {
    form.federation_origin =
        SchemeHostPort::from_gurl(&Url::default(), &gurl("https://google.com/"));
    form.password_value = PasswordString::new(Vec::new());
    form.signon_realm = "federation://www.example.com/google.com".to_owned();
}

#[test]
fn same_federated_credentials_in_both_stores() {
    let mut h = Harness::new();
    let mut profile_form = h.form.clone();
    set_federated(&mut profile_form);
    let mut account_form = profile_form.clone();
    h.add_profile(profile_form);
    h.add_account(account_form.clone());
    let _ = h.run(
        CredentialMediationRequirement::Optional,
        false,
        &[Origin::create(
            &Url::default(),
            &gurl("https://google.com/"),
        )],
    );
    account_form.in_store = Store::ACCOUNT_STORE;
    h.assert_prompted_unordered(&[account_form]);
}

#[test]
fn filter_federated_credentials_excludes_non_matching_origins() {
    let mut h = Harness::new();
    let mut federated = h.form.clone();
    set_federated(&mut federated);
    h.add_profile(federated);
    let federations = [
        Origin::create(&Url::default(), &gurl("https://other.example/")),
        Origin::create(&Url::default(), &gurl("http://google.com/")),
        Origin::create(&Url::default(), &gurl("https://google.com:8443/")),
        Origin::default(),
    ];
    let _ = h.run(
        CredentialMediationRequirement::Optional,
        false,
        &federations,
    );
    assert!(h.prompted().is_empty());
    assert_eq!(h.sent(), vec![CredentialType::Empty]);
}

#[test]
fn filter_federated_credentials_keeps_matching_origin() {
    let mut h = Harness::new();
    let mut federated = h.form.clone();
    federated.federation_origin =
        SchemeHostPort::from_gurl(&Url::default(), &gurl("https://google.com/"));
    federated.password_value = PasswordString::new(Vec::new());
    federated.signon_realm = "federation://www.example.com/google.com".to_owned();
    h.add_profile(federated.clone());
    let federations = [Origin::create(
        &Url::default(),
        &gurl("https://google.com/auth"),
    )];
    let _ = h.run(
        CredentialMediationRequirement::Optional,
        false,
        &federations,
    );
    h.assert_prompted_unordered(&[in_store(federated, Store::PROFILE_STORE)]);
}

#[test]
fn autosignin_for_exactly_matching_form() {
    let mut h = Harness::new();
    h.add_profile(h.form.clone());
    h.delegate.zero_click.set(true);
    let _ = h.run(CredentialMediationRequirement::Optional, true, &[]);
    let notified = h.client.auto_signin_notified.borrow().clone();
    assert_eq!(notified.len(), 1);
    assert_unordered(
        &notified[0],
        &[in_store(h.form.clone(), Store::PROFILE_STORE)],
    );
    assert!(h.prompted().is_empty());
    assert_eq!(h.delegate.zero_click_calls.get(), 1);
}

#[test]
fn autosignin_notifies_after_sending_credential() {
    let mut h = Harness::new();
    h.add_profile(h.form.clone());
    h.delegate.zero_click.set(true);
    let slot: Rc<RefCell<Option<Rc<CredentialManagerPendingRequestTask>>>> = Rc::default();
    let dropper = slot.clone();
    *h.delegate.on_send.borrow_mut() = Some(Box::new(move || {
        dropper.borrow_mut().take();
    }));
    let task = h.create(CredentialMediationRequirement::Optional, true, &[]);
    *slot.borrow_mut() = Some(task);
    h.deliver();
    // The request was dropped while it sent the credential, then it notified.
    assert!(slot.borrow().is_none());
    assert_eq!(*h.events.borrow(), vec!["send", "notify"]);
}

#[test]
fn no_autosignin_for_psl_matches() {
    let mut h = Harness::new();
    h.delegate.zero_click.set(true);
    let mut psl_form = h.form.clone();
    psl_form.signon_realm = "http://m.example.com/".to_owned();
    psl_form.match_type = Some(MatchType::PSL);
    h.add_profile(psl_form.clone());
    let _ = h.run(CredentialMediationRequirement::Optional, true, &[]);
    assert!(h.client.auto_signin_notified.borrow().is_empty());
    h.assert_prompted_unordered(&[in_store(psl_form, Store::PROFILE_STORE)]);
}

#[test]
fn no_autosignin_if_exact_and_psl_match() {
    let mut h = Harness::new();
    h.delegate.zero_click.set(true);
    let mut psl_form = h.form.clone();
    psl_form.username_value = u("admin");
    psl_form.signon_realm = "http://m.example.com/".to_owned();
    psl_form.match_type = Some(MatchType::PSL);
    h.add_profile(h.form.clone());
    h.add_profile(psl_form.clone());
    let _ = h.run(CredentialMediationRequirement::Optional, true, &[]);
    assert!(h.client.auto_signin_notified.borrow().is_empty());
    h.assert_prompted_unordered(&[
        in_store(h.form.clone(), Store::PROFILE_STORE),
        in_store(psl_form, Store::PROFILE_STORE),
    ]);
}

/// Runs `body` for both values of `kDeviceReauthRefactor`, as the `TEST_P` of
/// `CredentialManagerPendingRequestTaskReauthTest` does.
fn for_each_refactor_setting(mut body: impl FnMut(bool)) {
    body(false);
    body(true);
}

/// Checks which reauth check the task called: the refactored check when the
/// feature is enabled, the legacy check otherwise.
fn assert_reauth_checks(client: &FakeClient, refactor: bool) {
    assert_eq!(client.reauth_refactor_calls.get(), u32::from(refactor));
    assert_eq!(client.reauth_legacy_calls.get(), u32::from(!refactor));
}

#[test]
fn silent_request_fails_if_biometric_reauth_enabled() {
    for_each_refactor_setting(|refactor| {
        let mut h = Harness::new();
        h.client.refactor_enabled.set(refactor);
        h.client.reauth_required.set(true);
        h.add_profile(h.form.clone());
        let _ = h.run(CredentialMediationRequirement::Silent, true, &[]);
        assert!(h.client.auto_signin_notified.borrow().is_empty());
        assert!(h.prompted().is_empty());
        assert_eq!(h.sent(), vec![CredentialType::Empty]);
        assert_reauth_checks(&h.client, refactor);
    });
}

#[test]
fn no_autosignin_if_biometric_reauth_enabled() {
    for_each_refactor_setting(|refactor| {
        let mut h = Harness::new();
        h.client.refactor_enabled.set(refactor);
        h.client.reauth_required.set(true);
        h.add_profile(h.form.clone());
        let _ = h.run(CredentialMediationRequirement::Optional, true, &[]);
        assert!(h.client.auto_signin_notified.borrow().is_empty());
        h.assert_prompted_unordered(&[in_store(h.form.clone(), Store::PROFILE_STORE)]);
        assert_eq!(h.delegate.zero_click_calls.get(), 0);
        assert_reauth_checks(&h.client, refactor);
    });
}
