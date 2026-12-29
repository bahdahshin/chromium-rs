// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `http_credentials_cleaner_unittest.cc`.
//!
//! The C++ test uses a real `TestPasswordStore` and a real `NetworkContext`
//! with `AddHSTS`. Here the store is a small fake that answers from a list, and
//! the HSTS query answers from a list of hosts. Both answer later, from a queue
//! that `run_until_idle` drains, as the C++ task environment does.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::observers::Subscription;
use chromium_base::time::{Clock, Time, TestClock, TimeDelta};
use chromium_base::value::Value;
use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    clone_stored_credential, from_password_form, to_password_form,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    DataTypeControllerDelegate, OnceClosure, PasswordStoreBackend, PasswordStoreInterface,
    PasswordStoreInterfaceObserver, SyncService,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_password_manager_s1::common::password_manager_pref_names::LAST_TIME_OBSOLETE_HTTP_CREDENTIALS_REMOVED;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_password_manager_s2::browser::hsts_query::{HstsCallback, HstsResult};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use super::{HstsQuery, HttpCredentialCleaner, HttpCredentialType, HTTP_CREDENTIALS_HISTOGRAM};
use crate::credentials_cleaner::{CredentialsCleaner, CredentialsCleanerObserver};
use crate::remote_actor_credential_saving_controller::tests::prefs_support::MemoryPrefStore;

/// The text of `u"..."` literals.
fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// The tasks that the fakes post. `run_until_idle` runs them, and the tasks
/// they post, until none is left.
#[derive(Clone, Default)]
struct Queue(Rc<RefCell<VecDeque<OnceClosure>>>);

impl Queue {
    fn post(&self, task: OnceClosure) {
        self.0.borrow_mut().push_back(task);
    }

    fn run_until_idle(&self) {
        loop {
            // The borrow ends with this statement, before the task runs.
            let next = self.0.borrow_mut().pop_front();
            match next {
                Some(task) => task(),
                None => break,
            }
        }
    }
}

/// The HSTS answers of the fake network service. A host in `hsts_hosts` has
/// HSTS. The answer comes later, on the queue.
struct FakeHsts {
    hsts_hosts: RefCell<Vec<Vec<u8>>>,
    queue: Queue,
}

impl HstsQuery for FakeHsts {
    fn post_hsts_query(&self, origin: &Origin, callback: HstsCallback) {
        let answer = if self
            .hsts_hosts
            .borrow()
            .iter()
            .any(|host| host.as_slice() == origin.host())
        {
            HstsResult::Yes
        } else {
            HstsResult::No
        };
        self.queue.post(Box::new(move || callback(answer)));
    }
}

fn not_used(name: &str) -> ! {
    panic!("the fake of `{name}` is not expected to be called")
}

/// The password store of the test. It keeps the logins in a list and answers
/// `get_autofillable_logins` later, on the queue.
struct FakeStore {
    weak_self: Weak<FakeStore>,
    queue: Queue,
    logins: RefCell<Vec<StoredCredential>>,
}

impl FakeStore {
    fn new(queue: Queue) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            queue,
            logins: RefCell::new(Vec::new()),
        })
    }

    /// `GetAllLoginsSync`: all the logins as forms, in the order they were added.
    fn all_logins(&self) -> Vec<PasswordForm> {
        self.logins.borrow().iter().map(to_password_form).collect()
    }

    fn add_form(&self, form: PasswordForm) {
        self.logins.borrow_mut().push(from_password_form(form));
    }
}

impl KeyedService for FakeStore {}

impl PasswordStoreInterface for FakeStore {
    fn get_error(&self) -> ActionableError {
        not_used("get_error")
    }

    fn add_login(&self, form: StoredCredential, _completion: OnceClosure) {
        self.logins.borrow_mut().push(form);
    }

    fn add_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("add_logins")
    }

    fn update_login(&self, _form: StoredCredential, _completion: OnceClosure) {
        not_used("update_login")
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
        let target = to_password_form(form);
        self.logins
            .borrow_mut()
            .retain(|login| to_password_form(login) != target);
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

    fn get_logins(&self, _form: &PasswordFormDigest, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_logins")
    }

    fn get_autofillable_logins(&self, consumer: Weak<dyn PasswordStoreConsumer>) {
        let logins: Vec<StoredCredential> = self
            .logins
            .borrow()
            .iter()
            .map(clone_stored_credential)
            .collect();
        let store = self.weak_self.upgrade();
        self.queue.post(Box::new(move || {
            if let (Some(consumer), Some(store)) = (consumer.upgrade(), store) {
                consumer.on_get_password_store_results_or_error_from(&*store, Ok(logins));
            }
        }));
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

/// Counts the completions of the clean-up.
#[derive(Default)]
struct CountingObserver {
    completed: Cell<usize>,
}

impl CredentialsCleanerObserver for CountingObserver {
    fn cleaning_completed(&self) {
        self.completed.set(self.completed.get() + 1);
    }
}

/// A preference service with the one pref of the clean-up, whose default is
/// `last_time_seconds`.
fn make_prefs(last_time_seconds: f64) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    registry.register_preference(
        LAST_TIME_OBSOLETE_HTTP_CREDENTIALS_REMOVED,
        Value::Double(last_time_seconds),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

/// The fixture: the store, the HSTS answers, the clock and the histograms.
struct Fixture {
    queue: Queue,
    store: Rc<FakeStore>,
    hsts: Rc<FakeHsts>,
    clock: TestClock,
    histograms: Histograms,
}

impl Fixture {
    fn new() -> Self {
        let queue = Queue::default();
        Self {
            store: FakeStore::new(queue.clone()),
            hsts: Rc::new(FakeHsts {
                hsts_hosts: RefCell::new(Vec::new()),
                queue: queue.clone(),
            }),
            queue,
            clock: TestClock::default(),
            histograms: Histograms::default(),
        }
    }

    fn cleaner(&self, prefs: Rc<PrefService>) -> Rc<HttpCredentialCleaner> {
        let store: Rc<dyn PasswordStoreInterface> = self.store.clone();
        HttpCredentialCleaner::new(
            store,
            self.hsts.clone(),
            prefs,
            Rc::new(self.clock.clone()) as Rc<dyn Clock>,
            self.histograms.clone(),
        )
    }
}

/// `ReportHttpMigrationMetrics` of the C++ test: whether the HTTP credential
/// is compared with a conflicting, an equivalent, or no matching HTTPS
/// credential.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Expected {
    Conflicting,
    Equivalent,
    NoMatching,
}

/// One `TestCase` of `kCases`.
#[derive(Clone, Copy, Debug)]
struct TestCase {
    is_hsts_enabled: bool,
    http_form_scheme: Scheme,
    same_signon_realm: bool,
    same_scheme: bool,
    same_username: bool,
    same_password: bool,
    expected: Expected,
}

const fn case(
    is_hsts_enabled: bool,
    http_form_scheme: Scheme,
    same_signon_realm: bool,
    same_scheme: bool,
    same_username: bool,
    same_password: bool,
    expected: Expected,
) -> TestCase {
    TestCase {
        is_hsts_enabled,
        http_form_scheme,
        same_signon_realm,
        same_scheme,
        same_username,
        same_password,
        expected,
    }
}

/// `kCases` of the C++ test.
const CASES: [TestCase; 20] = {
    use Expected::{Conflicting, Equivalent, NoMatching};
    use Scheme::{Basic, Html};
    [
        case(true, Html, false, true, true, true, NoMatching),
        case(true, Html, true, false, true, true, NoMatching),
        case(true, Html, true, true, false, true, NoMatching),
        case(true, Html, true, true, true, false, Conflicting),
        case(true, Html, true, true, true, true, Equivalent),
        case(false, Html, false, true, true, true, NoMatching),
        case(false, Html, true, false, true, true, NoMatching),
        case(false, Html, true, true, false, true, NoMatching),
        case(false, Html, true, true, true, false, Conflicting),
        case(false, Html, true, true, true, true, Equivalent),
        case(true, Basic, false, true, true, true, NoMatching),
        case(true, Basic, true, false, true, true, NoMatching),
        case(true, Basic, true, true, false, true, NoMatching),
        case(true, Basic, true, true, true, false, Conflicting),
        case(true, Basic, true, true, true, true, Equivalent),
        case(false, Basic, false, true, true, true, NoMatching),
        case(false, Basic, true, false, true, true, NoMatching),
        case(false, Basic, true, true, false, true, NoMatching),
        case(false, Basic, true, true, true, false, Conflicting),
        case(false, Basic, true, true, true, true, Equivalent),
    ]
};

/// The histogram value of the outcome, as the C++ test computes it:
/// `expected * 2 + is_hsts`.
fn expected_histogram_type(test: TestCase) -> HttpCredentialType {
    match (test.expected, test.is_hsts_enabled) {
        (Expected::Conflicting, false) => HttpCredentialType::HasConflictingHttpsWithoutHsts,
        (Expected::Conflicting, true) => HttpCredentialType::HasConflictingHttpsWithHsts,
        (Expected::Equivalent, false) => HttpCredentialType::HasEquivalentHttpsWithoutHsts,
        (Expected::Equivalent, true) => HttpCredentialType::HasEquivalentHttpsWithHsts,
        (Expected::NoMatching, false) => HttpCredentialType::HasNoMatchingHttpsWithoutHsts,
        (Expected::NoMatching, true) => HttpCredentialType::HasNoMatchingHttpsWithHsts,
    }
}

fn form(
    url: &str,
    signon_realm: &str,
    username: &str,
    password: &str,
    scheme: Scheme,
) -> PasswordForm {
    PasswordForm {
        url: gurl(url),
        signon_realm: signon_realm.to_string(),
        scheme,
        username_value: u16s(username),
        password_value: PasswordString::new(u16s(password)),
        ..PasswordForm::default()
    }
}

/// `ReportHttpMigrationMetrics`: one HTTP credential and one HTTPS credential,
/// as the table of the test describes them.
#[test]
fn report_http_migration_metrics() {
    const SIGNON_REALM: [&str; 2] = ["https://example.org/realm/", "https://example.org/"];
    const USERNAME: [&str; 2] = ["user0", "user1"];
    const PASSWORD: [&str; 2] = ["pass0", "pass1"];

    for test in CASES {
        let fx = Fixture::new();
        let http_form = form(
            "http://example.org/",
            "http://example.org/",
            USERNAME[1],
            PASSWORD[1],
            test.http_form_scheme,
        );
        fx.store.add_form(http_form.clone());

        let https_scheme = if test.same_scheme {
            test.http_form_scheme
        } else if test.http_form_scheme == Scheme::Basic {
            Scheme::Html
        } else {
            Scheme::Basic
        };
        let https_form = form(
            "https://example.org/",
            SIGNON_REALM[usize::from(test.same_signon_realm)],
            USERNAME[usize::from(test.same_username)],
            PASSWORD[usize::from(test.same_password)],
            https_scheme,
        );
        fx.store.add_form(https_form);

        if test.is_hsts_enabled {
            fx.hsts
                .hsts_hosts
                .borrow_mut()
                .push(b"example.org".to_vec());
        }
        let passwords_before_cleaning = fx.store.all_logins();

        let prefs = make_prefs(0.0);
        let cleaner = fx.cleaner(prefs);
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn CredentialsCleanerObserver> = observer.clone();
        cleaner.start_cleaning(Rc::downgrade(&observer_dyn));
        fx.queue.run_until_idle();

        assert_eq!(observer.completed.get(), 1, "{test:?}");
        assert_eq!(
            fx.histograms.samples(HTTP_CREDENTIALS_HISTOGRAM),
            vec![expected_histogram_type(test) as i64],
            "{test:?}"
        );

        let current_store = fx.store.all_logins();
        if test.is_hsts_enabled && test.expected != Expected::Conflicting {
            // HTTP credentials have to be removed.
            assert!(!current_store
                .iter()
                .any(|login| login.signon_realm == "http://example.org/"));
            // For no matching case https credentials were added and for an
            // equivalent case they already existed.
            assert!(current_store
                .iter()
                .any(|login| login.signon_realm == "https://example.org/"));
        } else {
            // HSTS not enabled or credentials have different passwords, so nothing
            // should change in the password store.
            assert_eq!(current_store, passwords_before_cleaning, "{test:?}");
        }
    }
}

/// `StartCleanUpTest`: the clean-up starts only when the last one is at least
/// `CLEAN_UP_DELAY_IN_DAYS` days old, and it records the time when it ends.
#[test]
fn start_clean_up() {
    for should_start_clean_up in [false, true] {
        let fx = Fixture::new();
        let now = fx.clock.now();
        let mut last_time = (now - TimeDelta::from_secs(10 * 60) - Time::UNIX_EPOCH).in_secs_f64();
        if should_start_clean_up {
            // Simulate that the clean-up was performed
            // (CLEAN_UP_DELAY_IN_DAYS + 1) days ago.
            last_time =
                (now - TimeDelta::from_secs(24 * 60 * 60 * 91) - Time::UNIX_EPOCH).in_secs_f64();
        }
        let prefs = make_prefs(last_time);
        if !should_start_clean_up {
            continue;
        }

        let cleaner = fx.cleaner(prefs.clone());
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn CredentialsCleanerObserver> = observer.clone();
        assert!(cleaner.needs_cleaning());
        cleaner.start_cleaning(Rc::downgrade(&observer_dyn));
        fx.queue.run_until_idle();
        assert_eq!(observer.completed.get(), 1);
        assert_ne!(
            prefs.get_double(LAST_TIME_OBSOLETE_HTTP_CREDENTIALS_REMOVED),
            last_time
        );
    }
}

#[test]
fn needs_cleaning_is_false_after_ten_minutes() {
    let fx = Fixture::new();
    let last_time =
        (fx.clock.now() - TimeDelta::from_secs(10 * 60) - Time::UNIX_EPOCH).in_secs_f64();
    let cleaner = fx.cleaner(make_prefs(last_time));
    assert!(!cleaner.needs_cleaning());
}
