// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormFetcherImpl`, ported from `form_fetcher_impl_unittest.cc`.
//!
//! The fixture keeps the C++ fixture's stores, client and fetcher. The
//! `GetLogins()` calls are recorded by [`FakeStore`], and the tests answer them
//! through the consumer of the call, as the C++ tests answer through the
//! fetcher. Each C++ `TEST_P` runs once with an account store and once without.

use std::cell::{Cell, RefCell, RefMut};
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use components_password_manager_s1::browser::password_store::interactions_stats::InteractionsStats;
use components_password_manager_s1::browser::password_store::password_store_backend_error::{
    PasswordStoreBackendError, PasswordStoreBackendErrorType,
};
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::{
    InsecureType, InsecurityMetadata, IsMuted, PasswordForm, Scheme, Store,
    TriggerBackendNotification,
};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_form, from_password_forms,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s8::form_fetcher::{Consumer, FormFetcher, MatchedFormType, State};
use components_signin_s1::gaia_id_hash::GaiaIdHash;
use crypto_s1::reference::ReferencePrimitives;
use google_apis_gaia_s1::gaia_id::GaiaId;
use url_parse_s1::{gurl, Url};
use url_s3::scheme_host_port::SchemeHostPort;

use crate::form_fetcher_impl::FormFetcherImpl;
use crate::http_password_store_migrator::HttpPasswordStoreMigrator;
use crate::test_fakes::{
    FakeFormFetcherClient, FakeNetworkContext, FakeStore, FakeTaskRunner, Reply,
};
use net_http_s4::external::SequencedTaskRunner;

const TEST_HTTP_URL: &str = "http://example.in/";
const TEST_HTTP_ACTION_URL: &str = "http://login.example.org/";
const TEST_HTTPS_URL: &str = "https://example.in/";
const TEST_HTTPS_ACTION_URL: &str = "https://login.example.org/";
const TEST_FEDERATED_REALM: &str = "federation://example.in/accounts.google.com";
const TEST_FEDERATION_URL: &str = "https://accounts.google.com/";
const TEST_GROUPED_URL: &str = "https://grouped.match.com/";
const TEST_ANDROID_FACET_URI: &str = "android://hash@com.example.android/";

/// The `base::Time::Now()` of the tests. Only equality of the times matters.
fn now() -> Time {
    Time::from_time_t(1_700_000_000)
}

fn u(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn scheme_host_port(url: &str) -> SchemeHostPort {
    SchemeHostPort::from_gurl(&Url::default(), &gurl(url))
}

/// `CreateHTMLForm()`.
fn create_html_form(
    origin_url: &str,
    username: &str,
    password: &str,
    date_last_used: Time,
) -> PasswordForm {
    PasswordForm {
        scheme: Scheme::Html,
        url: gurl(origin_url),
        signon_realm: origin_url.to_owned(),
        username_value: u(username),
        password_value: PasswordString::new(u(password)),
        date_last_used,
        match_type: Some(MatchType::EXACT),
        ..PasswordForm::default()
    }
}

/// `CreateLeakedCredential()`.
fn create_leaked_credential(
    form: &PasswordForm,
    insecurity_metadata: &InsecurityMetadata,
    store: Store,
) -> PasswordForm {
    let mut compromised = form.clone();
    compromised.password_issues.clear();
    compromised
        .password_issues
        .insert(InsecureType::Leaked, insecurity_metadata.clone());
    compromised.in_store = store;
    compromised.match_type = Some(MatchType::EXACT);
    compromised
}

/// `CreateNonFederated()`: a dummy non-federated form.
fn create_non_federated(username: &str, date_last_used: Time) -> PasswordForm {
    let mut form = create_html_form(TEST_HTTPS_URL, username, "password", date_last_used);
    form.action = gurl(TEST_HTTPS_ACTION_URL);
    form.match_type = Some(MatchType::EXACT);
    form
}

fn create_non_federated_default() -> PasswordForm {
    create_non_federated("user", now())
}

/// `CreateHTTPNonFederated()`.
fn create_http_non_federated() -> PasswordForm {
    let mut form = create_html_form(TEST_HTTP_URL, "user", "password", now());
    form.action = gurl(TEST_HTTP_ACTION_URL);
    form.match_type = Some(MatchType::EXACT);
    form
}

/// `CreateFederated()`.
fn create_federated(username: &str, date_last_used: Time) -> PasswordForm {
    let mut form = create_non_federated(username, date_last_used);
    form.signon_realm = TEST_FEDERATED_REALM.to_owned();
    form.password_value = PasswordString::new(Vec::new());
    form.federation_origin = scheme_host_port(TEST_FEDERATION_URL);
    form.match_type = Some(MatchType::EXACT);
    form
}

fn create_federated_default() -> PasswordForm {
    create_federated("user", now())
}

/// `CreateAndroidFederated()`.
fn create_android_federated(username: &str, date_last_used: Time) -> PasswordForm {
    let mut form = create_html_form(
        "android://hash@com.example.android/",
        username,
        "",
        date_last_used,
    );
    form.federation_origin = scheme_host_port(TEST_FEDERATION_URL);
    form.match_type = Some(MatchType::AFFILIATED);
    form
}

fn create_android_federated_default() -> PasswordForm {
    create_android_federated("user", now())
}

/// `CreateBlocked()`: a dummy blocked form.
fn create_blocked() -> PasswordForm {
    let mut form = create_html_form(TEST_HTTPS_URL, "", "", now());
    form.blocked_by_user = true;
    form
}

fn create_blocked_psl() -> PasswordForm {
    let mut form = create_blocked();
    form.match_type = Some(MatchType::PSL);
    form
}

fn create_grouped() -> PasswordForm {
    let mut form = create_html_form(TEST_GROUPED_URL, "user", "password", now());
    form.match_type = Some(MatchType::GROUPED);
    form
}

fn create_grouped_app() -> PasswordForm {
    let mut form = create_html_form(TEST_ANDROID_FACET_URI, "user", "password", now());
    form.match_type = Some(MatchType::GROUPED);
    form
}

fn leaked_metadata() -> InsecurityMetadata {
    InsecurityMetadata {
        create_time: Time::default(),
        is_muted: IsMuted(false),
        trigger_notification_from_backend: TriggerBackendNotification(true),
    }
}

/// The digest of the `http://example.in/` origin, as the fixture uses it.
fn http_digest() -> PasswordFormDigest {
    PasswordFormDigest::new(Scheme::Html, TEST_HTTP_URL.to_owned(), gurl(TEST_HTTP_URL))
}

/// The digest of the `https://example.in/` origin.
fn https_digest() -> PasswordFormDigest {
    PasswordFormDigest::new(
        Scheme::Html,
        TEST_HTTPS_URL.to_owned(),
        gurl(TEST_HTTPS_URL),
    )
}

/// Compares the stored credentials with `expected`, ignoring the order, as
/// `UnorderedElementsAre` does. Duplicates count.
fn assert_unordered(actual: &[StoredCredential], expected: &[PasswordForm]) {
    let expected: Vec<StoredCredential> =
        expected.iter().cloned().map(from_password_form).collect();
    assert_eq!(
        actual.len(),
        expected.len(),
        "actual: {actual:?}\nexpected: {expected:?}"
    );
    let mut unmatched: Vec<&StoredCredential> = expected.iter().collect();
    for credential in actual {
        let position = unmatched
            .iter()
            .position(|candidate| *candidate == credential);
        match position {
            Some(position) => {
                unmatched.swap_remove(position);
            }
            None => panic!("unexpected credential {credential:?} in {actual:?}"),
        }
    }
}

/// `EXPECT_THAT(..., IsEmpty())`.
fn assert_empty(actual: &[StoredCredential]) {
    assert!(actual.is_empty(), "expected no credentials, got {actual:?}");
}

/// A consumer that counts its `OnFetchCompleted()` calls.
#[derive(Default)]
struct MockConsumer {
    completed: Cell<usize>,
}

impl Consumer for MockConsumer {
    fn on_fetch_completed(&self) {
        self.completed.set(self.completed.get() + 1);
    }
}

/// The results of a store reply: credentials, or a backend error.
type Results = Result<Vec<PasswordForm>, PasswordStoreBackendError>;

fn ok(forms: Vec<PasswordForm>) -> Results {
    Ok(forms)
}

fn backend_error() -> PasswordStoreBackendError {
    PasswordStoreBackendError::new(PasswordStoreBackendErrorType::AuthErrorResolvable)
}

/// Delivers `results` to the newest `GetLogins()` of `store` for `digest`, as the
/// store does: through the consumer that the call gave.
fn deliver_to(store: &FakeStore, digest: &PasswordFormDigest, results: Results) {
    let consumer = store
        .newest_consumer_for(digest)
        .expect("GetLogins was called")
        .upgrade()
        .expect("the consumer is alive");
    let results = results.map(from_password_forms);
    consumer.on_get_password_store_results_or_error_from(store, results);
}

/// Whether the newest `GetLogins()` of `store` for `digest` has a live consumer.
fn has_live_get_logins(store: &FakeStore, digest: &PasswordFormDigest) -> bool {
    store
        .newest_consumer_for(digest)
        .is_some_and(|consumer| consumer.upgrade().is_some())
}

/// The slot of the fetcher of a fixture. Consumers that the test adds can reach
/// the fetcher through it, as the C++ tests do with the fixture member.
type FetcherSlot = Rc<RefCell<Option<Box<dyn FormFetcher>>>>;

/// The fixture of the `FormFetcherImpl` tests: the stores, the client and the
/// fetcher. A `TEST_P` of the C++ file runs with and without the account store.
struct Fixture {
    task_runner: Rc<FakeTaskRunner>,
    client: Rc<FakeFormFetcherClient>,
    digest: PasswordFormDigest,
    slot: FetcherSlot,
    consumer: Rc<MockConsumer>,
}

impl Fixture {
    /// `FormFetcherImplTestBase(create_profile_store, create_account_store)`.
    fn new(create_profile_store: bool, create_account_store: bool) -> Self {
        let task_runner = Rc::new(FakeTaskRunner::default());
        let client = Rc::new(FakeFormFetcherClient {
            profile_store: create_profile_store.then(|| Rc::new(FakeStore::default())),
            account_store: create_account_store.then(|| Rc::new(FakeStore::default())),
            account_storage_active: Cell::new(false),
            network_context: Some(Rc::new(FakeNetworkContext::new(Reply::Answer(false)))),
            task_runner: task_runner.clone(),
            log_messages: None,
        });
        let digest = http_digest();
        let fetcher: Box<dyn FormFetcher> =
            Box::new(FormFetcherImpl::new(digest.clone(), client.clone(), false));
        Self {
            task_runner,
            client,
            digest,
            slot: Rc::new(RefCell::new(Some(fetcher))),
            consumer: Rc::new(MockConsumer::default()),
        }
    }

    /// `form_fetcher_ = std::make_unique<FormFetcherImpl>(digest, &client_, migrate)`.
    fn replace_fetcher(&mut self, digest: PasswordFormDigest, should_migrate: bool) {
        self.replace_fetcher_with_filter(digest, should_migrate, true);
    }

    /// As [`Fixture::replace_fetcher`], and sets `filter_grouped_credentials`.
    fn replace_fetcher_with_filter(
        &mut self,
        digest: PasswordFormDigest,
        should_migrate: bool,
        filter_grouped_credentials: bool,
    ) {
        *self.slot.borrow_mut() = None;
        self.digest = digest.clone();
        let mut fetcher = FormFetcherImpl::new(digest, self.client.clone(), should_migrate);
        fetcher.set_filter_grouped_credentials(filter_grouped_credentials);
        *self.slot.borrow_mut() = Some(Box::new(fetcher));
    }

    /// The fetcher of the fixture.
    fn fetcher(&self) -> RefMut<'_, Box<dyn FormFetcher>> {
        RefMut::map(self.slot.borrow_mut(), |slot| {
            slot.as_mut().expect("the fetcher is alive")
        })
    }

    fn profile(&self) -> &Rc<FakeStore> {
        self.client.profile_store.as_ref().expect("a profile store")
    }

    fn account(&self) -> &Rc<FakeStore> {
        self.client
            .account_store
            .as_ref()
            .expect("an account store")
    }

    /// `Fetch()`: starts the fetch and runs the posted tasks.
    fn fetch(&self) {
        self.fetcher().fetch();
        self.task_runner.run_until_idle();
    }

    /// `DeliverPasswordStoreResults()`: answers the fetch of each store.
    fn deliver(&self, profile_results: Results, account_results: Results) {
        if let Some(store) = &self.client.profile_store {
            deliver_to(store, &self.digest, profile_results);
        }
        if let Some(store) = &self.client.account_store {
            deliver_to(store, &self.digest, account_results);
        }
    }

    /// `form_fetcher_->AddConsumer(&consumer_)`.
    fn add_consumer(&self) {
        self.add(&self.consumer.clone());
    }

    /// `AddConsumer()` of any consumer.
    fn add(&self, consumer: &Rc<MockConsumer>) {
        let consumer: Rc<dyn Consumer> = consumer.clone();
        self.fetcher().add_consumer(consumer);
    }

    /// `RemoveConsumer()` of any consumer.
    fn remove(&self, consumer: &Rc<MockConsumer>) {
        let consumer: Rc<dyn Consumer> = consumer.clone();
        self.fetcher().remove_consumer(&consumer);
    }

    /// `store_consumer()->OnGetSiteStatistics(stats)`: answers the newest
    /// `GetSiteStats()` of the profile store.
    fn deliver_site_stats(&self, stats: Vec<InteractionsStats>) {
        let consumer = {
            let requests = self.profile().smart_bubble_stats.borrow();
            let (_, consumer) = requests
                .site_stats_requests
                .last()
                .expect("GetSiteStats was called");
            consumer.upgrade().expect("the consumer is alive")
        };
        consumer.on_get_site_statistics(stats);
    }
}

/// Runs `test` for both `TEST_P` parameters: without and with an account store.
fn for_each_account_store_setting(test: impl Fn(bool)) {
    test(false);
    test(true);
}

/// A consumer whose `OnFetchCompleted()` runs a script once.
#[derive(Default)]
struct ScriptedConsumer {
    completed: Cell<usize>,
    on_complete: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl Consumer for ScriptedConsumer {
    fn on_fetch_completed(&self) {
        self.completed.set(self.completed.get() + 1);
        let script = self.on_complete.borrow_mut().take();
        if let Some(script) = script {
            script();
        }
    }
}

/// A consumer that owns the fetcher, as `MockOwningConsumer` does.
struct OwningConsumer {
    fetcher: RefCell<Option<Box<dyn FormFetcher>>>,
    completed: Cell<usize>,
}

impl Consumer for OwningConsumer {
    fn on_fetch_completed(&self) {
        self.completed.set(self.completed.get() + 1);
        // The fetcher is destroyed here, as in the C++ `owning_consumer.reset()`.
        let fetcher = self.fetcher.borrow_mut().take();
        drop(fetcher);
    }
}

// `FormFetcherImplTest` (TEST_P, run with and without the account store).

#[test]
fn no_store_results() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.add_consumer();
        assert_eq!(f.consumer.completed.get(), 0);
        assert_eq!(f.fetcher().get_state(), State::Waiting);
        let fetcher = f.fetcher();
        assert_empty(fetcher.get_non_federated_matches());
        assert_empty(fetcher.get_all_relevant_matches());
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn empty() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.add_consumer();
        f.deliver(ok(vec![]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_empty(fetcher.get_non_federated_matches());
        assert_empty(fetcher.get_all_relevant_matches());
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn non_federated() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        let non_federated = create_non_federated_default();
        f.add_consumer();
        f.deliver(ok(vec![non_federated.clone()]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_unordered(
            fetcher.get_non_federated_matches(),
            std::slice::from_ref(&non_federated),
        );
        assert_unordered(fetcher.get_all_relevant_matches(), &[non_federated]);
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn non_federated_other_schemas_only() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        let mut non_federated = create_non_federated_default();
        non_federated.scheme = Scheme::Other;
        f.add_consumer();
        f.deliver(ok(vec![non_federated.clone()]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_unordered(fetcher.get_non_federated_matches(), &[non_federated]);
        assert_empty(fetcher.get_all_relevant_matches());
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn federated() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        let federated = create_federated_default();
        let android_federated = create_android_federated_default();
        f.add_consumer();
        f.deliver(
            ok(vec![federated.clone(), android_federated.clone()]),
            ok(vec![]),
        );
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_empty(fetcher.get_non_federated_matches());
        assert_empty(fetcher.get_all_relevant_matches());
        assert_unordered(
            fetcher.get_federated_matches(),
            &[federated, android_federated],
        );
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn blocked() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.add_consumer();
        f.deliver(ok(vec![create_blocked()]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_empty(fetcher.get_non_federated_matches());
        assert_empty(fetcher.get_all_relevant_matches());
        assert_empty(fetcher.get_federated_matches());
        assert!(fetcher.is_blocklisted());
    });
}

#[test]
fn blocked_psl() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.add_consumer();
        f.deliver(ok(vec![create_blocked_psl()]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn blocked_different_scheme() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.add_consumer();
        let mut blocked_http_auth = create_blocked();
        blocked_http_auth.scheme = Scheme::Basic;
        f.deliver(ok(vec![blocked_http_auth]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn filters_grouped_credentials() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        assert_eq!(
            f.fetcher().get_preferred_or_potential_matched_form_type(),
            None
        );
        f.fetch();
        f.add_consumer();
        let non_federated = create_non_federated_default();
        f.deliver(
            ok(vec![non_federated.clone(), create_grouped()]),
            ok(vec![]),
        );
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_unordered(
            fetcher.get_non_federated_matches(),
            std::slice::from_ref(&non_federated),
        );
        assert_unordered(fetcher.get_all_relevant_matches(), &[non_federated]);
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
        assert_eq!(
            fetcher.get_preferred_or_potential_matched_form_type(),
            Some(MatchedFormType::ExactMatch)
        );
    });
}

#[test]
fn returns_grouped_credentials_if_configured() {
    for_each_account_store_setting(|with_account| {
        let mut f = Fixture::new(true, with_account);
        f.replace_fetcher_with_filter(http_digest(), false, false);
        assert_eq!(
            f.fetcher().get_preferred_or_potential_matched_form_type(),
            None
        );
        f.fetch();
        f.add_consumer();
        let grouped_app = create_grouped_app();
        f.deliver(ok(vec![grouped_app.clone()]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_unordered(
            fetcher.get_non_federated_matches(),
            std::slice::from_ref(&grouped_app),
        );
        assert_unordered(fetcher.get_all_relevant_matches(), &[grouped_app]);
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
        assert_eq!(
            fetcher.get_preferred_or_potential_matched_form_type(),
            Some(MatchedFormType::GroupedApp)
        );
    });
}

#[test]
fn returns_multiple_grouped_credentials_if_configured() {
    for_each_account_store_setting(|with_account| {
        let mut f = Fixture::new(true, with_account);
        f.replace_fetcher_with_filter(http_digest(), false, false);
        assert_eq!(
            f.fetcher().get_preferred_or_potential_matched_form_type(),
            None
        );
        f.fetch();
        f.add_consumer();
        let grouped = create_grouped();
        let grouped_app = create_grouped_app();
        f.deliver(ok(vec![grouped_app.clone(), grouped.clone()]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_unordered(
            fetcher.get_non_federated_matches(),
            &[grouped.clone(), grouped_app.clone()],
        );
        assert_unordered(fetcher.get_all_relevant_matches(), &[grouped, grouped_app]);
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
        assert_eq!(
            fetcher.get_preferred_or_potential_matched_form_type(),
            Some(MatchedFormType::GroupedApp)
        );
    });
}

#[test]
fn prioritises_grouped_website_over_grouped_app_when_grouped_credentials_are_filtered() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        assert_eq!(
            f.fetcher().get_preferred_or_potential_matched_form_type(),
            None
        );
        f.fetch();
        f.add_consumer();
        f.deliver(ok(vec![create_grouped_app(), create_grouped()]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_empty(fetcher.get_non_federated_matches());
        assert_empty(fetcher.get_all_relevant_matches());
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
        assert_eq!(
            fetcher.get_preferred_or_potential_matched_form_type(),
            Some(MatchedFormType::GroupedWebsites)
        );
    });
}

#[test]
fn mixed() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        let mut federated1 = create_federated_default();
        federated1.username_value = u("user");
        let mut federated2 = create_federated_default();
        federated2.username_value = u("user_B");
        let mut federated3 = create_android_federated_default();
        federated3.username_value = u("user_B");
        let mut non_federated1 = create_non_federated_default();
        non_federated1.username_value = u("user");
        let mut non_federated2 = create_non_federated_default();
        non_federated2.username_value = u("user_C");
        let mut non_federated3 = create_non_federated_default();
        non_federated3.username_value = u("user_D");
        non_federated3.scheme = Scheme::Other;
        f.add_consumer();
        f.deliver(
            ok(vec![
                federated1.clone(),
                federated2.clone(),
                federated3.clone(),
                non_federated1.clone(),
                non_federated2.clone(),
                non_federated3.clone(),
                create_blocked(),
            ]),
            ok(vec![]),
        );
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_unordered(
            fetcher.get_non_federated_matches(),
            &[
                non_federated1.clone(),
                non_federated2.clone(),
                non_federated3,
            ],
        );
        assert_unordered(
            fetcher.get_all_relevant_matches(),
            &[non_federated1, non_federated2],
        );
        assert_unordered(
            fetcher.get_federated_matches(),
            &[federated1, federated2, federated3],
        );
        assert!(fetcher.is_blocklisted());
    });
}

#[test]
fn filtered() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        let mut federated = create_federated_default();
        federated.username_value = u("user");
        let mut non_federated1 = create_non_federated_default();
        non_federated1.username_value = u("user");
        let mut non_federated2 = create_non_federated_default();
        non_federated2.username_value = u("user_C");
        f.add_consumer();
        f.deliver(
            ok(vec![
                federated.clone(),
                non_federated1.clone(),
                non_federated2.clone(),
            ]),
            ok(vec![]),
        );
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_eq!(fetcher.get_state(), State::NotWaiting);
        assert_unordered(
            fetcher.get_non_federated_matches(),
            &[non_federated1.clone(), non_federated2.clone()],
        );
        assert_unordered(
            fetcher.get_all_relevant_matches(),
            &[non_federated1, non_federated2],
        );
        assert_unordered(fetcher.get_federated_matches(), &[federated]);
    });
}

#[test]
fn stats() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.add_consumer();
        f.deliver_site_stats(vec![InteractionsStats::default()]);
        assert_eq!(f.fetcher().get_interactions_stats().len(), 1);
    });
}

#[test]
fn insecure_credentials() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.add_consumer();
        let mut form = create_non_federated_default();
        form.password_issues
            .insert(InsecureType::Leaked, leaked_metadata());
        f.deliver(ok(vec![form.clone()]), ok(vec![]));
        let expected = create_leaked_credential(&form, &leaked_metadata(), Store::NOT_SET);
        assert_unordered(f.fetcher().get_insecure_credentials(), &[expected]);
    });
}

#[test]
fn update_reentrance() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.add_consumer();
        f.fetch();
        let form_a = create_non_federated("a@gmail.com", now());
        f.deliver(ok(vec![form_a]), ok(vec![]));
        // The first results are stale: the fetch starts again.
        assert_eq!(f.consumer.completed.get(), 0);
        assert_eq!(f.profile().get_logins_count_for(&f.digest), 2);
        let form_b = create_non_federated("b@gmail.com", now());
        let form_c = create_non_federated("c@gmail.com", now());
        f.deliver(ok(vec![form_b.clone(), form_c.clone()]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        assert_unordered(f.fetcher().get_non_federated_matches(), &[form_b, form_c]);
    });
}

#[test]
fn fetch_statistics() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        let stats = InteractionsStats {
            origin_domain: gurl(TEST_HTTP_URL),
            username_value: u("some username"),
            dismissal_count: 5,
            update_time: Time::default(),
        };
        f.fetch();
        let requested_origin = f
            .profile()
            .smart_bubble_stats
            .borrow()
            .site_stats_requests
            .last()
            .map(|(origin, _)| origin.clone())
            .expect("GetSiteStats was called");
        assert_eq!(requested_origin, stats.origin_domain);
        f.deliver_site_stats(vec![stats.clone()]);
        assert_eq!(f.fetcher().get_interactions_stats(), &[stats]);
    });
}

#[test]
fn do_not_try_to_migrate_http_passwords_on_https_sites() {
    for_each_account_store_setting(|with_account| {
        let mut f = Fixture::new(true, with_account);
        f.replace_fetcher(http_digest(), true);
        f.add_consumer();
        let http_form = create_http_non_federated();
        let federated_form = create_federated_default();
        f.fetch();
        assert_eq!(f.profile().get_logins_count_for(&http_digest()), 1);
        f.deliver(ok(vec![]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        {
            let fetcher = f.fetcher();
            assert_empty(fetcher.get_non_federated_matches());
            assert_empty(fetcher.get_federated_matches());
            assert!(!fetcher.is_blocklisted());
        }
        f.fetch();
        f.deliver(ok(vec![http_form.clone()]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 2);
        {
            let fetcher = f.fetcher();
            assert_unordered(
                fetcher.get_non_federated_matches(),
                std::slice::from_ref(&http_form),
            );
            assert_empty(fetcher.get_federated_matches());
            assert!(!fetcher.is_blocklisted());
        }
        f.fetch();
        f.deliver(
            ok(vec![http_form.clone(), federated_form.clone()]),
            ok(vec![]),
        );
        assert_eq!(f.consumer.completed.get(), 3);
        let fetcher = f.fetcher();
        assert_unordered(fetcher.get_non_federated_matches(), &[http_form]);
        assert_unordered(fetcher.get_federated_matches(), &[federated_form]);
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn do_not_try_to_migrate_http_passwords_on_non_html_forms() {
    for_each_account_store_setting(|with_account| {
        let mut f = Fixture::new(true, with_account);
        let https_url = gurl(TEST_HTTPS_URL);
        f.replace_fetcher(
            PasswordFormDigest::new(
                Scheme::Basic,
                String::from_utf8_lossy(
                    https_url
                        .deprecated_get_origin_as_url(&Url::default())
                        .spec(),
                )
                .into_owned(),
                https_url,
            ),
            true,
        );
        f.add_consumer();
        f.fetch();
        f.deliver(ok(vec![]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        assert_eq!(f.profile().get_logins_count_for(&http_digest()), 0);
        let fetcher = f.fetcher();
        assert_empty(fetcher.get_non_federated_matches());
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn do_not_try_to_migrate_http_passwords_if_backend_error() {
    for_each_account_store_setting(|with_account| {
        let mut f = Fixture::new(true, with_account);
        f.replace_fetcher(https_digest(), true);
        f.add_consumer();
        f.fetch();
        f.deliver(Err(backend_error()), Err(backend_error()));
        assert_eq!(f.consumer.completed.get(), 1);
        assert_eq!(f.profile().get_logins_count_for(&http_digest()), 0);
        let fetcher = f.fetcher();
        assert_empty(fetcher.get_non_federated_matches());
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn migrates_http_passwords_and_keeps_blocklist_when_https_only_blocklisted() {
    for_each_account_store_setting(|with_account| {
        let mut f = Fixture::new(true, with_account);
        f.replace_fetcher(https_digest(), true);
        let http_form = create_http_non_federated();
        let https_form = HttpPasswordStoreMigrator::migrate_http_form_to_https(&http_form);
        let blocked_form = create_blocked();
        f.fetch();
        f.add_consumer();
        f.deliver(ok(vec![blocked_form.clone()]), ok(vec![blocked_form]));
        assert_eq!(f.fetcher().get_state(), State::Waiting);
        assert!(has_live_get_logins(f.profile(), &http_digest()));
        if with_account {
            assert!(has_live_get_logins(f.account(), &http_digest()));
        }
        deliver_to(f.profile(), &http_digest(), ok(vec![http_form]));
        if with_account {
            deliver_to(f.account(), &http_digest(), ok(vec![]));
        }
        assert_eq!(f.consumer.completed.get(), 1);
        let fetcher = f.fetcher();
        assert_unordered(fetcher.get_non_federated_matches(), &[https_form]);
        assert!(fetcher.is_blocklisted());
    });
}

#[test]
fn does_not_migrate_http_passwords_when_https_has_usable_and_blocklisted_credentials() {
    for_each_account_store_setting(|with_account| {
        let mut f = Fixture::new(true, with_account);
        f.replace_fetcher(https_digest(), true);
        let https_forms = vec![create_blocked(), create_non_federated_default()];
        f.fetch();
        f.add_consumer();
        assert_eq!(f.profile().get_logins_count_for(&http_digest()), 0);
        f.deliver(ok(https_forms.clone()), ok(https_forms));
        assert_eq!(f.consumer.completed.get(), 1);
        assert_eq!(f.profile().get_logins_count_for(&http_digest()), 0);
    });
}

#[test]
fn does_not_migrate_http_passwords_when_https_has_federated_and_blocklisted_credentials() {
    for_each_account_store_setting(|with_account| {
        let mut f = Fixture::new(true, with_account);
        f.replace_fetcher(https_digest(), true);
        let https_forms = vec![create_blocked(), create_federated_default()];
        f.fetch();
        f.add_consumer();
        assert_eq!(f.profile().get_logins_count_for(&http_digest()), 0);
        f.deliver(ok(https_forms.clone()), ok(https_forms));
        assert_eq!(f.consumer.completed.get(), 1);
        assert_eq!(f.profile().get_logins_count_for(&http_digest()), 0);
    });
}

#[test]
fn try_to_migrate_http_passwords_on_https_sites() {
    for_each_account_store_setting(|with_account| {
        let mut f = Fixture::new(true, with_account);
        f.replace_fetcher(https_digest(), true);
        let https_form = create_non_federated_default();
        let mut http_form = https_form.clone();
        http_form.url = gurl(TEST_HTTP_URL);
        http_form.signon_realm = TEST_HTTP_URL.to_owned();
        f.add_consumer();
        f.fetch();
        f.deliver(ok(vec![]), ok(vec![]));
        assert!(has_live_get_logins(f.profile(), &http_digest()));
        if with_account {
            assert!(has_live_get_logins(f.account(), &http_digest()));
        }
        assert!(f.profile().add_login_calls.borrow().is_empty());
        let expected_add = from_password_form(https_form.clone());
        deliver_to(f.profile(), &http_digest(), ok(vec![http_form]));
        if with_account {
            deliver_to(f.account(), &http_digest(), ok(vec![]));
        }
        {
            let added = f.profile().add_login_calls.borrow();
            assert_eq!(added.len(), 1);
            assert!(added[0] == expected_add);
        }
        assert_eq!(f.consumer.completed.get(), 1);
        assert_unordered(
            f.fetcher().get_non_federated_matches(),
            std::slice::from_ref(&https_form),
        );
        assert_empty(f.fetcher().get_federated_matches());
        assert!(!f.fetcher().is_blocklisted());

        // Now the HTTPS site has its own credentials, so nothing is migrated.
        f.fetch();
        assert_eq!(f.profile().get_logins_count_for(&http_digest()), 1);
        f.deliver(ok(vec![https_form.clone()]), ok(vec![https_form.clone()]));
        assert_eq!(f.consumer.completed.get(), 2);
        assert_eq!(f.profile().add_login_calls.borrow().len(), 1);
        let fetcher = f.fetcher();
        if with_account {
            assert_unordered(
                fetcher.get_non_federated_matches(),
                &[https_form.clone(), https_form.clone()],
            );
        } else {
            assert_unordered(
                fetcher.get_non_federated_matches(),
                std::slice::from_ref(&https_form),
            );
        }
        assert_empty(fetcher.get_federated_matches());
        assert!(!fetcher.is_blocklisted());
        drop(fetcher);

        let federated_form = create_federated_default();
        f.fetch();
        f.deliver(
            ok(vec![https_form.clone(), federated_form.clone()]),
            ok(vec![https_form.clone(), federated_form.clone()]),
        );
        assert_eq!(f.consumer.completed.get(), 3);
        let fetcher = f.fetcher();
        if with_account {
            assert_unordered(
                fetcher.get_non_federated_matches(),
                &[https_form.clone(), https_form],
            );
            assert_unordered(
                fetcher.get_federated_matches(),
                &[federated_form.clone(), federated_form],
            );
        } else {
            assert_unordered(fetcher.get_non_federated_matches(), &[https_form]);
            assert_unordered(fetcher.get_federated_matches(), &[federated_form]);
        }
        assert!(!fetcher.is_blocklisted());
    });
}

#[test]
fn state_is_waiting_during_migration() {
    for_each_account_store_setting(|with_account| {
        let mut f = Fixture::new(true, with_account);
        f.replace_fetcher(https_digest(), true);
        let https_form = create_non_federated_default();
        let mut http_form = https_form.clone();
        http_form.url = gurl(TEST_HTTP_URL);
        http_form.signon_realm = TEST_HTTP_URL.to_owned();
        f.fetch();
        assert_eq!(f.fetcher().get_state(), State::Waiting);
        f.deliver(ok(vec![]), ok(vec![]));
        assert_eq!(f.fetcher().get_state(), State::Waiting);
        assert!(has_live_get_logins(f.profile(), &http_digest()));
        let expected_add = from_password_form(https_form);
        deliver_to(f.profile(), &http_digest(), ok(vec![http_form]));
        if with_account {
            deliver_to(f.account(), &http_digest(), ok(vec![]));
        }
        assert!(f.profile().add_login_calls.borrow()[0] == expected_add);
        assert_eq!(f.fetcher().get_state(), State::NotWaiting);
    });
}

#[test]
fn clone_empty_results() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.deliver(ok(vec![]), ok(vec![]));
        let calls_before = f.profile().get_logins_count_for(&f.digest);
        let clone = f.fetcher().clone_fetcher();
        assert_eq!(f.profile().get_logins_count_for(&f.digest), calls_before);
        assert_eq!(clone.get_state(), State::NotWaiting);
        assert_empty_interactions(clone.get_interactions_stats());
        assert!(clone.get_insecure_credentials().is_empty());
        assert!(clone.get_federated_matches().is_empty());
        assert!(f.fetcher().get_non_federated_matches().is_empty());
        assert!(f.fetcher().get_all_relevant_matches().is_empty());
        let mut clone = clone;
        let consumer = Rc::new(MockConsumer::default());
        let as_consumer: Rc<dyn Consumer> = consumer.clone();
        clone.add_consumer(as_consumer);
        f.task_runner.run_until_idle();
        assert_eq!(consumer.completed.get(), 1);
    });
}

fn assert_empty_interactions(stats: &[InteractionsStats]) {
    assert!(stats.is_empty(), "expected no statistics, got {stats:?}");
}

#[test]
fn clone_non_empty_results() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        let non_federated = create_non_federated_default();
        let mut federated = create_federated_default();
        federated
            .password_issues
            .insert(InsecureType::Leaked, leaked_metadata());
        let android_federated = create_android_federated_default();
        f.deliver(
            ok(vec![
                non_federated.clone(),
                federated.clone(),
                android_federated.clone(),
            ]),
            ok(vec![]),
        );
        assert_unordered(
            f.fetcher().get_non_federated_matches(),
            std::slice::from_ref(&non_federated),
        );
        assert_unordered(
            f.fetcher().get_all_relevant_matches(),
            std::slice::from_ref(&non_federated),
        );
        assert_unordered(
            f.fetcher().get_federated_matches(),
            &[federated.clone(), android_federated.clone()],
        );
        assert_unordered(
            f.fetcher().get_insecure_credentials(),
            std::slice::from_ref(&federated),
        );
        assert!(!f.fetcher().is_blocklisted());
        let calls_before = f.profile().get_logins_count_for(&f.digest);
        let mut clone = f.fetcher().clone_fetcher();
        *f.slot.borrow_mut() = None;
        assert_eq!(f.profile().get_logins_count_for(&f.digest), calls_before);
        assert_eq!(clone.get_state(), State::NotWaiting);
        assert_empty_interactions(clone.get_interactions_stats());
        assert_unordered(clone.get_non_federated_matches(), &[non_federated]);
        assert_unordered(
            clone.get_federated_matches(),
            &[federated.clone(), android_federated],
        );
        assert_unordered(clone.get_insecure_credentials(), &[federated]);
        let consumer = Rc::new(MockConsumer::default());
        let as_consumer: Rc<dyn Consumer> = consumer.clone();
        clone.add_consumer(as_consumer);
        f.task_runner.run_until_idle();
        assert_eq!(consumer.completed.get(), 1);
    });
}

#[test]
fn clone_stats() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.deliver(ok(vec![]), ok(vec![]));
        f.deliver_site_stats(vec![InteractionsStats::default()]);
        let clone = f.fetcher().clone_fetcher();
        assert_eq!(clone.get_interactions_stats().len(), 1);
    });
}

#[test]
fn clone_insecure() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        let mut form = create_non_federated_default();
        form.password_issues
            .insert(InsecureType::Leaked, leaked_metadata());
        f.deliver(ok(vec![form.clone()]), ok(vec![]));
        let clone = f.fetcher().clone_fetcher();
        assert_unordered(clone.get_insecure_credentials(), &[form]);
    });
}

#[test]
fn remove_consumer() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        f.add_consumer();
        f.remove(&f.consumer.clone());
        f.deliver(ok(vec![]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 0);
    });
}

#[test]
fn fetch_while_pending_async_notification() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        assert_eq!(f.fetcher().get_state(), State::NotWaiting);
        f.add_consumer();
        f.fetch();
        assert_eq!(f.fetcher().get_state(), State::Waiting);
        assert_eq!(f.consumer.completed.get(), 0);
        f.deliver(ok(vec![]), ok(vec![]));
        assert_eq!(f.consumer.completed.get(), 1);
        assert_eq!(f.fetcher().get_state(), State::NotWaiting);
        let second = Rc::new(MockConsumer::default());
        f.add(&second);
        f.task_runner.run_until_idle();
        assert_eq!(second.completed.get(), 1);
        assert_eq!(f.consumer.completed.get(), 1);
        f.remove(&second);
        f.remove(&f.consumer.clone());
    });
}

#[test]
fn destroy_fetcher_from_consumer() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        let fetcher = f.slot.borrow_mut().take().expect("the fetcher");
        let owning = Rc::new(OwningConsumer {
            fetcher: RefCell::new(Some(fetcher)),
            completed: Cell::new(0),
        });
        {
            let mut guard = owning.fetcher.borrow_mut();
            let fetcher = guard.as_mut().expect("the fetcher");
            let owning_dyn: Rc<dyn Consumer> = owning.clone();
            fetcher.add_consumer(owning_dyn);
            fetcher.add_consumer(f.consumer.clone());
        }
        f.deliver(ok(vec![]), ok(vec![]));
        assert_eq!(owning.completed.get(), 1);
        assert!(owning.fetcher.borrow().is_none());
        assert_eq!(f.consumer.completed.get(), 0);
    });
}

#[test]
fn destroy_fetcher_while_waiting_runs_destruction_callback() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        f.fetch();
        assert_eq!(f.fetcher().get_state(), State::Waiting);
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        let subscription = f
            .fetcher()
            .register_destruction_callback(Box::new(move || flag.set(true)));
        *f.slot.borrow_mut() = None;
        assert!(called.get());
        drop(subscription);
    });
}

#[test]
fn reset_destruction_subscription_skips_callback() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        let subscription = f
            .fetcher()
            .register_destruction_callback(Box::new(move || flag.set(true)));
        drop(subscription);
        *f.slot.borrow_mut() = None;
        assert!(!called.get());
    });
}

#[test]
fn profile_backend_error_resets_on_new_fetch() {
    for_each_account_store_setting(|with_account| {
        let f = Fixture::new(true, with_account);
        assert_eq!(f.fetcher().get_profile_store_backend_error(), None);
        f.fetch();
        f.deliver(Err(backend_error()), ok(vec![]));
        assert_eq!(
            f.fetcher().get_profile_store_backend_error(),
            Some(backend_error())
        );
        f.fetch();
        f.deliver(ok(vec![create_non_federated_default()]), ok(vec![]));
        assert_eq!(f.fetcher().get_profile_store_backend_error(), None);
    });
}

// `MultiStoreFormFetcherTest` (TEST_F, with both stores).

#[test]
fn cloning_multi_store_fetcher_clones_state() {
    let f = Fixture::new(true, true);
    f.fetch();
    f.client.account_storage_active.set(true);
    let mut blocked = create_blocked();
    blocked.in_store = Store::ACCOUNT_STORE;
    f.deliver(ok(vec![]), ok(vec![blocked]));
    assert_eq!(f.fetcher().get_state(), State::NotWaiting);
    assert!(f.fetcher().is_blocklisted());
    let clone = f.fetcher().clone_fetcher();
    *f.slot.borrow_mut() = Some(clone);
    assert_eq!(f.fetcher().get_state(), State::NotWaiting);
    assert!(f.fetcher().is_blocklisted());
}

#[test]
fn cloning_multi_store_fetcher_resumes_fetch() {
    let f = Fixture::new(true, true);
    f.fetch();
    f.client.account_storage_active.set(true);
    let clone = f.fetcher().clone_fetcher();
    *f.slot.borrow_mut() = Some(clone);
    assert_eq!(f.fetcher().get_state(), State::Waiting);
    assert!(!f.fetcher().is_blocklisted());
    let mut blocked = create_blocked();
    blocked.in_store = Store::ACCOUNT_STORE;
    f.deliver(ok(vec![]), ok(vec![blocked]));
    assert_eq!(f.fetcher().get_state(), State::NotWaiting);
    assert!(f.fetcher().is_blocklisted());
}

#[test]
fn merge_from_both_stores() {
    let last_used_now = Time::default();
    let last_used_yesterday = last_used_now - TimeDelta::from_days(1);
    let f = Fixture::new(true, true);
    f.fetch();
    let federated1 = create_federated("user", last_used_now);
    let federated2 = create_federated("user_B", last_used_now);
    let federated3 = create_android_federated("user_B", last_used_now);
    let non_federated1 = create_non_federated("user", last_used_yesterday);
    let non_federated2 = create_non_federated("user_C", last_used_yesterday);
    let non_federated3 = create_non_federated("user_D", last_used_now);
    let blocked = create_blocked();
    f.add_consumer();
    deliver_to(
        f.profile(),
        &f.digest,
        ok(vec![
            federated1.clone(),
            federated2.clone(),
            non_federated1.clone(),
            blocked,
        ]),
    );
    assert_eq!(f.fetcher().get_state(), State::Waiting);
    assert_eq!(f.consumer.completed.get(), 0);
    deliver_to(
        f.account(),
        &f.digest,
        ok(vec![
            federated3.clone(),
            non_federated2.clone(),
            non_federated3.clone(),
        ]),
    );
    assert_eq!(f.consumer.completed.get(), 1);
    let fetcher = f.fetcher();
    assert_eq!(fetcher.get_state(), State::NotWaiting);
    assert_unordered(
        fetcher.get_non_federated_matches(),
        &[non_federated1, non_federated2, non_federated3.clone()],
    );
    assert_unordered(
        fetcher.get_federated_matches(),
        &[federated1, federated2, federated3],
    );
    assert!(fetcher.is_blocklisted());
    assert!(fetcher.get_preferred_match() == Some(&from_password_form(non_federated3)));
}

#[test]
fn blocked_entry_in_the_account_store() {
    let f = Fixture::new(true, true);
    f.fetch();
    let mut blocked = create_blocked();
    blocked.in_store = Store::ACCOUNT_STORE;
    f.deliver(ok(vec![blocked]), ok(vec![]));
    f.client.account_storage_active.set(true);
    assert!(f.fetcher().is_blocklisted());
    f.client.account_storage_active.set(false);
    assert!(!f.fetcher().is_blocklisted());
}

#[test]
fn blocked_entry_in_the_profile_store() {
    let f = Fixture::new(true, true);
    f.fetch();
    let mut blocked = create_blocked();
    blocked.in_store = Store::PROFILE_STORE;
    f.deliver(ok(vec![blocked]), ok(vec![]));
    f.client.account_storage_active.set(true);
    assert!(!f.fetcher().is_blocklisted());
    f.client.account_storage_active.set(false);
    assert!(f.fetcher().is_blocklisted());
}

#[test]
fn moving_to_account_store_is_blocked() {
    let f = Fixture::new(true, true);
    f.fetch();
    let user = GaiaIdHash::from_gaia_id(&ReferencePrimitives, &GaiaId::new("user".to_owned()));
    let another_user = GaiaIdHash::from_gaia_id(
        &ReferencePrimitives,
        &GaiaId::new("another_user".to_owned()),
    );
    let mut blocked_form = create_html_form("www.url.com", "username1", "pass", now());
    blocked_form.in_store = Store::PROFILE_STORE;
    blocked_form.moving_blocked_for_list.push(user.clone());
    let mut unblocked_form = create_html_form("www.url.com", "username2", "pass", now());
    unblocked_form.in_store = Store::PROFILE_STORE;
    let mut psl_form = create_html_form("psl.url.com", "psl_username", "pass", now());
    psl_form.match_type = Some(MatchType::PSL);
    psl_form.in_store = Store::PROFILE_STORE;
    psl_form.moving_blocked_for_list.push(user.clone());
    f.deliver(
        ok(vec![
            blocked_form.clone(),
            unblocked_form.clone(),
            psl_form.clone(),
        ]),
        ok(vec![]),
    );
    let fetcher = f.fetcher();
    assert!(fetcher.is_moving_blocked(&user, &blocked_form.username_value));
    assert!(!fetcher.is_moving_blocked(&user, &unblocked_form.username_value));
    assert!(!fetcher.is_moving_blocked(&another_user, &blocked_form.username_value));
    assert!(!fetcher.is_moving_blocked(&user, &psl_form.username_value));
}

#[test]
fn multi_store_insecure_credentials() {
    let f = Fixture::new(true, true);
    f.fetch();
    let mut profile_form = create_html_form("www.url.com", "username1", "pass", now());
    profile_form
        .password_issues
        .insert(InsecureType::Leaked, leaked_metadata());
    profile_form.in_store = Store::PROFILE_STORE;
    let mut account_form = create_html_form("www.url.com", "username1", "pass", now());
    account_form
        .password_issues
        .insert(InsecureType::Leaked, leaked_metadata());
    account_form.in_store = Store::ACCOUNT_STORE;
    f.deliver(
        ok(vec![profile_form.clone()]),
        ok(vec![account_form.clone()]),
    );
    assert_unordered(
        f.fetcher().get_insecure_credentials(),
        &[profile_form, account_form],
    );
}

#[test]
fn account_backend_error_resets_on_new_fetch() {
    let f = Fixture::new(true, true);
    assert_eq!(f.fetcher().get_profile_store_backend_error(), None);
    f.fetch();
    f.deliver(ok(vec![]), Err(backend_error()));
    assert_eq!(
        f.fetcher().get_account_store_backend_error(),
        Some(backend_error())
    );
    f.fetch();
    f.deliver(ok(vec![]), ok(vec![create_non_federated_default()]));
    assert_eq!(f.fetcher().get_profile_store_backend_error(), None);
}

// `NoStoreFormFetcherTest` (TEST_F, without any store).

#[test]
fn no_store_test() {
    let f = Fixture::new(false, false);
    f.add_consumer();
    f.task_runner.run_until_idle();
    assert_eq!(f.consumer.completed.get(), 1);
    f.fetch();
    assert_eq!(f.consumer.completed.get(), 2);
    let fetcher = f.fetcher();
    assert_eq!(fetcher.get_state(), State::NotWaiting);
    assert_empty(fetcher.get_non_federated_matches());
    assert_empty(fetcher.get_federated_matches());
    assert!(!fetcher.is_blocklisted());
    assert_eq!(fetcher.get_profile_store_backend_error(), None);
    assert_eq!(fetcher.get_account_store_backend_error(), None);
}

/// `Fetch()` and `FindMatchesAndNotifyConsumers()` write their messages to the
/// logger, when logging is active. The results of each store are counted, and
/// the number of unique matched credentials is logged.
#[test]
fn writes_progress_messages_to_logger() {
    let messages = Rc::new(RefCell::new(Vec::new()));
    let profile = Rc::new(FakeStore::default());
    let client = Rc::new(FakeFormFetcherClient {
        profile_store: Some(profile.clone()),
        account_store: None,
        account_storage_active: Cell::new(false),
        network_context: Some(Rc::new(FakeNetworkContext::new(Reply::Answer(false)))),
        task_runner: Rc::new(FakeTaskRunner::default()),
        log_messages: Some(Rc::clone(&messages)),
    });
    let digest = http_digest();
    let mut fetcher = FormFetcherImpl::new(digest.clone(), client, false);
    fetcher.fetch();
    deliver_to(&profile, &digest, ok(vec![]));
    assert_eq!(
        *messages.borrow(),
        [
            "message FetchMethod",
            "number FormFetcherState 1",
            "message OnGetStoreResultsMethod",
            "results profile 0",
            "results account 0",
            "number NumberOfUniqueMatchedCredentials 0",
        ]
    );
}

#[test]
fn remove_consumer_before_async_notification() {
    let f = Fixture::new(false, false);
    assert_eq!(f.fetcher().get_state(), State::NotWaiting);
    let consumer = Rc::new(MockConsumer::default());
    f.add(&consumer);
    f.remove(&consumer);
    drop(consumer);
    f.task_runner.run_until_idle();
}

#[test]
fn remove_first_consumer_before_async_notification_notifies_remaining() {
    let f = Fixture::new(false, false);
    assert_eq!(f.fetcher().get_state(), State::NotWaiting);
    let consumer_a = Rc::new(MockConsumer::default());
    let consumer_b = Rc::new(MockConsumer::default());
    let intervening = Rc::new(Cell::new(false));
    f.add(&consumer_a);
    let flag = intervening.clone();
    f.task_runner.post_task(Box::new(move || flag.set(true)));
    f.add(&consumer_b);
    f.remove(&consumer_a);
    drop(consumer_a);
    f.task_runner.run_until_idle();
    assert!(intervening.get());
    assert_eq!(consumer_b.completed.get(), 1);
    f.remove(&consumer_b);
}

#[test]
fn remove_self_during_async_notification_notifies_remaining() {
    let f = Fixture::new(false, false);
    assert_eq!(f.fetcher().get_state(), State::NotWaiting);
    let consumer_a = Rc::new(ScriptedConsumer::default());
    let consumer_b = Rc::new(MockConsumer::default());
    let slot = f.slot.clone();
    let a_for_removal = consumer_a.clone();
    *consumer_a.on_complete.borrow_mut() = Some(Box::new(move || {
        let a: Rc<dyn Consumer> = a_for_removal;
        slot.borrow_mut()
            .as_mut()
            .expect("the fetcher")
            .remove_consumer(&a);
    }));
    f.add(&consumer_b);
    let a: Rc<dyn Consumer> = consumer_a.clone();
    f.fetcher().add_consumer(a);
    f.task_runner.run_until_idle();
    assert_eq!(consumer_a.completed.get(), 1);
    assert_eq!(consumer_b.completed.get(), 1);
    f.remove(&consumer_b);
}

#[test]
fn destroy_fetcher_during_async_notification_skips_remaining() {
    let f = Fixture::new(false, false);
    assert_eq!(f.fetcher().get_state(), State::NotWaiting);
    let consumer_a = Rc::new(ScriptedConsumer::default());
    let consumer_b = Rc::new(MockConsumer::default());
    let slot = f.slot.clone();
    *consumer_a.on_complete.borrow_mut() = Some(Box::new(move || {
        let fetcher = slot.borrow_mut().take();
        drop(fetcher);
    }));
    let a: Rc<dyn Consumer> = consumer_a.clone();
    f.fetcher().add_consumer(a);
    f.add(&consumer_b);
    f.task_runner.run_until_idle();
    assert_eq!(consumer_a.completed.get(), 1);
    assert_eq!(consumer_b.completed.get(), 0);
}

#[test]
fn destruction_callback_can_delete_queued_consumer() {
    let f = Fixture::new(false, false);
    assert_eq!(f.fetcher().get_state(), State::NotWaiting);
    let holder: Rc<RefCell<Option<Rc<MockConsumer>>>> =
        Rc::new(RefCell::new(Some(Rc::new(MockConsumer::default()))));
    let consumer = holder.borrow().clone().expect("a consumer");
    let destroyed = holder.clone();
    let subscription = f.fetcher().register_destruction_callback(Box::new(move || {
        destroyed.borrow_mut().take();
    }));
    f.add(&consumer);
    drop(consumer);
    *f.slot.borrow_mut() = None;
    assert!(holder.borrow().is_none());
    f.task_runner.run_until_idle();
    drop(subscription);
}
