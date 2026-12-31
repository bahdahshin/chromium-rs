// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `password_counter_unittest.cc`.
//!
//! The C++ tests use two `TestPasswordStore`s and a gMock observer. Here the
//! stores are small fakes that keep the logins in a list and send their
//! notifications later, on a queue that `run_until_idle` drains. The observer
//! counts its calls, and a test checks the number of calls of each step.
//!
//! The C++ test `OnLoginsRetained` is compiled only for Android, so it is not
//! ported.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::time::Time;
use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    clone_stored_credential, from_password_form,
};
use components_password_manager_s4::browser::password_store::password_store_change::{
    ChangeType, PasswordStoreChange, PasswordStoreChangeList,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    DataTypeControllerDelegate, OnceClosure, PasswordStoreBackend, PasswordStoreInterface,
    PasswordStoreInterfaceObserver, SyncService,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::{PasswordCounter, PasswordCounterObserver};

/// The text of `u"..."` literals.
fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `CreateTestPasswordForm`: a credential on `https://example.com/`.
fn create_test_password_form(username: &str, password: &str) -> StoredCredential {
    from_password_form(PasswordForm {
        url: gurl("https://example.com/login"),
        signon_realm: "https://example.com/".to_string(),
        username_value: u16s(username),
        password_value: PasswordString::new(u16s(password)),
        ..PasswordForm::default()
    })
}

/// `CreateBlocklistedForm`: a credential that the user blocklisted.
fn create_blocklisted_form(site: &str) -> StoredCredential {
    let url = gurl(site);
    // The signon realm of the blocklisted site is its URL, as the C++ test
    // sets it with `GetWithEmptyPath()`.
    let signon_realm = String::from_utf8_lossy(url.spec()).into_owned();
    from_password_form(PasswordForm {
        url,
        signon_realm,
        blocked_by_user: true,
        ..PasswordForm::default()
    })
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

fn not_used(name: &str) -> ! {
    panic!("the fake of `{name}` is not expected to be called")
}

/// A password store that keeps its logins in a list. Its changes are sent to
/// the observers later, on the queue, one list per operation.
struct FakeStore {
    weak_self: Weak<FakeStore>,
    queue: Queue,
    logins: RefCell<Vec<StoredCredential>>,
    observers: RefCell<Vec<Rc<dyn PasswordStoreInterfaceObserver>>>,
}

impl FakeStore {
    fn new(queue: Queue) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            queue,
            logins: RefCell::new(Vec::new()),
            observers: RefCell::new(Vec::new()),
        })
    }

    /// Adds `credential` without a notification, as a test does before the
    /// counter exists.
    fn add_silently(&self, credential: StoredCredential) {
        self.logins.borrow_mut().push(credential);
    }

    /// Sends `changes` to the observers, later. Nothing is sent for an empty
    /// list.
    fn notify(&self, changes: PasswordStoreChangeList) {
        if changes.is_empty() {
            return;
        }
        let Some(store) = self.weak_self.upgrade() else {
            return;
        };
        self.queue.post(Box::new(move || {
            let observers: Vec<Rc<dyn PasswordStoreInterfaceObserver>> =
                store.observers.borrow().clone();
            for observer in observers {
                observer.on_logins_changed(&*store, &changes);
            }
        }));
    }
}

/// The key of a credential in the fake: signon realm, username and scheme.
fn same_login(a: &StoredCredential, b: &StoredCredential) -> bool {
    a.signon_realm == b.signon_realm && a.username_value == b.username_value && a.scheme == b.scheme
}

impl KeyedService for FakeStore {}

impl PasswordStoreInterface for FakeStore {
    fn get_error(&self) -> ActionableError {
        not_used("get_error")
    }

    fn add_login(&self, form: StoredCredential, _completion: OnceClosure) {
        let change = PasswordStoreChange::new(ChangeType::Add, clone_stored_credential(&form));
        self.logins.borrow_mut().push(form);
        self.notify(vec![change]);
    }

    fn add_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("add_logins")
    }

    fn update_login(&self, form: StoredCredential, _completion: OnceClosure) {
        let mut changes = Vec::new();
        {
            let mut logins = self.logins.borrow_mut();
            if let Some(existing) = logins.iter_mut().find(|login| same_login(login, &form)) {
                *existing = clone_stored_credential(&form);
                changes.push(PasswordStoreChange::new(
                    ChangeType::Update,
                    clone_stored_credential(&form),
                ));
            }
        }
        self.notify(changes);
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
        let mut changes = Vec::new();
        self.logins.borrow_mut().retain(|login| {
            if same_login(login, form) {
                changes.push(PasswordStoreChange::new(
                    ChangeType::Remove,
                    clone_stored_credential(login),
                ));
                false
            } else {
                true
            }
        });
        self.notify(changes);
    }

    fn remove_logins_created_between(
        &self,
        delete_begin: Time,
        delete_end: Time,
        completion: Option<Box<dyn FnOnce(bool)>>,
    ) {
        let mut changes = Vec::new();
        self.logins.borrow_mut().retain(|login| {
            let created = login.date_created;
            if created >= delete_begin && created < delete_end {
                changes.push(PasswordStoreChange::new(
                    ChangeType::Remove,
                    clone_stored_credential(login),
                ));
                false
            } else {
                true
            }
        });
        let removed = !changes.is_empty();
        self.notify(changes);
        if let Some(completion) = completion {
            self.queue.post(Box::new(move || completion(removed)));
        }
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
            .filter(|login| !login.blocked_by_user)
            .map(clone_stored_credential)
            .collect();
        let Some(store) = self.weak_self.upgrade() else {
            return;
        };
        self.queue.post(Box::new(move || {
            if let Some(consumer) = consumer.upgrade() {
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

    fn add_observer(&self, observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        self.observers.borrow_mut().push(observer.clone());
    }

    fn remove_observer(&self, observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        self.observers
            .borrow_mut()
            .retain(|existing| !Rc::ptr_eq(existing, observer));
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

/// `MockObserver`: counts the calls of `OnPasswordCounterChanged`.
#[derive(Default)]
struct CountingObserver {
    calls: Cell<usize>,
}

impl PasswordCounterObserver for CountingObserver {
    fn on_password_counter_changed(&self) {
        self.calls.set(self.calls.get() + 1);
    }
}

/// The fixture of `PasswordCounterTest`: the two stores and the queue.
struct Fixture {
    queue: Queue,
    profile: Rc<FakeStore>,
    account: Rc<FakeStore>,
    observer: Rc<CountingObserver>,
    observer_dyn: Rc<dyn PasswordCounterObserver>,
}

impl Fixture {
    fn new() -> Self {
        let queue = Queue::default();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn PasswordCounterObserver> = observer.clone();
        Self {
            profile: FakeStore::new(queue.clone()),
            account: FakeStore::new(queue.clone()),
            queue,
            observer,
            observer_dyn,
        }
    }

    fn profile_store(&self) -> Rc<dyn PasswordStoreInterface> {
        self.profile.clone()
    }

    fn account_store(&self) -> Rc<dyn PasswordStoreInterface> {
        self.account.clone()
    }

    fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }

    fn calls(&self) -> usize {
        self.observer.calls.get()
    }
}

#[test]
fn empty() {
    let fx = Fixture::new();
    let counter = PasswordCounter::new(Some(fx.profile_store()), Some(fx.account_store()));
    assert_eq!(counter.autofillable_passwords(), 0);
}

#[test]
fn preexisting_passwords() {
    let fx = Fixture::new();
    fx.profile
        .add_silently(create_test_password_form("user1", "123"));
    fx.profile
        .add_silently(create_test_password_form("user2", "12325"));
    fx.account
        .add_silently(create_test_password_form("user3", "123256"));
    fx.run_until_idle();

    let counter = PasswordCounter::new(Some(fx.profile_store()), Some(fx.account_store()));
    counter.add_observer(&fx.observer_dyn);
    assert_eq!(counter.autofillable_passwords(), 0);

    fx.run_until_idle();
    // One notification for each store's results.
    assert_eq!(fx.calls(), 2);
    assert_eq!(counter.autofillable_passwords(), 3);
    counter.remove_observer(&fx.observer_dyn);
}

#[test]
fn add_password_before_init() {
    // The counter should not react to those changes before it gets the full list.
    let fx = Fixture::new();
    fx.profile
        .add_silently(create_test_password_form("user1", "123"));
    fx.profile
        .add_silently(create_test_password_form("user2", "123256"));
    fx.run_until_idle();

    let counter = PasswordCounter::new(Some(fx.profile_store()), None);
    counter.add_observer(&fx.observer_dyn);
    assert_eq!(counter.autofillable_passwords(), 0);

    fx.run_until_idle();
    assert_eq!(fx.calls(), 1);
    assert_eq!(counter.autofillable_passwords(), 2);
    counter.remove_observer(&fx.observer_dyn);
}

#[test]
fn add_password_after_init() {
    let fx = Fixture::new();
    let counter = PasswordCounter::new(Some(fx.profile_store()), Some(fx.account_store()));
    counter.add_observer(&fx.observer_dyn);
    fx.run_until_idle();
    assert_eq!(counter.autofillable_passwords(), 0);
    let before = fx.calls();

    fx.profile
        .add_login(create_test_password_form("user1", "123"), Box::new(|| {}));
    fx.account.add_login(
        create_test_password_form("user2", "123256"),
        Box::new(|| {}),
    );
    fx.run_until_idle();
    assert_eq!(fx.calls() - before, 2);
    assert_eq!(counter.autofillable_passwords(), 2);
    counter.remove_observer(&fx.observer_dyn);
}

#[test]
fn update_login() {
    let fx = Fixture::new();
    fx.profile
        .add_silently(create_test_password_form("user1", "123"));
    fx.account
        .add_silently(create_test_password_form("user2", "123256"));
    fx.run_until_idle();

    let counter = PasswordCounter::new(Some(fx.profile_store()), Some(fx.account_store()));
    counter.add_observer(&fx.observer_dyn);
    fx.run_until_idle();
    assert_eq!(fx.calls(), 2);
    assert_eq!(counter.autofillable_passwords(), 2);

    let before = fx.calls();
    fx.profile.update_login(
        create_test_password_form("user1", "1234567"),
        Box::new(|| {}),
    );
    fx.account.update_login(
        create_test_password_form("user2", "123256789"),
        Box::new(|| {}),
    );
    fx.run_until_idle();
    // An update does not change the count, so nothing is notified.
    assert_eq!(fx.calls(), before);
    assert_eq!(counter.autofillable_passwords(), 2);
    counter.remove_observer(&fx.observer_dyn);
}

#[test]
fn remove_login() {
    let fx = Fixture::new();
    fx.profile
        .add_silently(create_test_password_form("user1", "123"));
    fx.account
        .add_silently(create_test_password_form("user2", "123256"));
    fx.run_until_idle();

    let counter = PasswordCounter::new(Some(fx.profile_store()), Some(fx.account_store()));
    counter.add_observer(&fx.observer_dyn);
    fx.run_until_idle();
    assert_eq!(fx.calls(), 2);
    assert_eq!(counter.autofillable_passwords(), 2);

    let before = fx.calls();
    fx.profile
        .remove_login(&create_test_password_form("user1", "123"));
    fx.run_until_idle();
    assert_eq!(fx.calls() - before, 1);
    assert_eq!(counter.autofillable_passwords(), 1);

    let before = fx.calls();
    fx.account
        .remove_login(&create_test_password_form("user2", "123256"));
    fx.run_until_idle();
    assert_eq!(fx.calls() - before, 1);
    assert_eq!(counter.autofillable_passwords(), 0);
    counter.remove_observer(&fx.observer_dyn);
}

#[test]
fn remove_nonexisting_login() {
    let fx = Fixture::new();
    fx.profile
        .add_silently(create_test_password_form("user1", "123"));
    fx.run_until_idle();

    let counter = PasswordCounter::new(Some(fx.profile_store()), None);
    counter.add_observer(&fx.observer_dyn);
    fx.run_until_idle();
    assert_eq!(fx.calls(), 1);
    assert_eq!(counter.autofillable_passwords(), 1);

    let before = fx.calls();
    fx.profile
        .remove_login(&create_test_password_form("user2", "123"));
    fx.run_until_idle();
    assert_eq!(fx.calls(), before);
    assert_eq!(counter.autofillable_passwords(), 1);
    counter.remove_observer(&fx.observer_dyn);
}

#[test]
fn remove_all_logins() {
    let fx = Fixture::new();
    fx.profile
        .add_silently(create_test_password_form("user1", "123"));
    fx.profile
        .add_silently(create_test_password_form("user2", "123"));
    fx.profile
        .add_silently(create_test_password_form("user3", "123"));
    fx.run_until_idle();

    let counter = PasswordCounter::new(Some(fx.profile_store()), None);
    counter.add_observer(&fx.observer_dyn);
    fx.run_until_idle();
    assert_eq!(counter.autofillable_passwords(), 3);

    let before = fx.calls();
    fx.profile
        .remove_logins_created_between(Time::default(), Time::MAX, None);
    fx.run_until_idle();
    assert_eq!(fx.calls() - before, 1);
    assert_eq!(counter.autofillable_passwords(), 0);
    counter.remove_observer(&fx.observer_dyn);
}

#[test]
fn ignore_blocklisted() {
    let fx = Fixture::new();
    fx.profile
        .add_silently(create_blocklisted_form("https://abc.com/"));
    fx.account
        .add_silently(create_blocklisted_form("https://abc.com/"));
    fx.run_until_idle();

    let counter = PasswordCounter::new(Some(fx.profile_store()), Some(fx.account_store()));
    fx.run_until_idle();
    assert_eq!(counter.autofillable_passwords(), 0);
}

#[test]
fn ignore_add_blocklisted() {
    let fx = Fixture::new();
    let counter = PasswordCounter::new(Some(fx.profile_store()), Some(fx.account_store()));
    counter.add_observer(&fx.observer_dyn);
    fx.run_until_idle();
    assert_eq!(fx.calls(), 2);

    let before = fx.calls();
    fx.profile
        .add_login(create_blocklisted_form("https://abc.com/"), Box::new(|| {}));
    fx.account
        .add_login(create_blocklisted_form("https://abc.com/"), Box::new(|| {}));
    fx.run_until_idle();
    assert_eq!(fx.calls(), before);
    assert_eq!(counter.autofillable_passwords(), 0);
    counter.remove_observer(&fx.observer_dyn);
}

#[test]
fn ignore_delete_blocklisted() {
    let fx = Fixture::new();
    fx.profile
        .add_silently(create_test_password_form("user1", "123"));
    fx.profile
        .add_silently(create_blocklisted_form("https://abc.com/"));

    let counter = PasswordCounter::new(Some(fx.profile_store()), Some(fx.account_store()));
    counter.add_observer(&fx.observer_dyn);
    fx.run_until_idle();
    assert_eq!(fx.calls(), 2);
    assert_eq!(counter.autofillable_passwords(), 1);

    let before = fx.calls();
    fx.profile
        .remove_login(&create_blocklisted_form("https://abc.com/"));
    fx.run_until_idle();
    assert_eq!(fx.calls(), before);
    assert_eq!(counter.autofillable_passwords(), 1);
    counter.remove_observer(&fx.observer_dyn);
}

/// The counter subtracts with the wrap of the C++ `size_t`: a removed
/// autofillable credential that was never counted wraps the count, instead of
/// stopping the process.
#[test]
fn removing_an_uncounted_credential_wraps_like_size_t() {
    let queue = Queue::default();
    let store = FakeStore::new(queue.clone());
    let counter = PasswordCounter::new(Some(store.clone()), None);
    queue.run_until_idle();
    assert_eq!(counter.autofillable_passwords(), 0);
    let changes = vec![PasswordStoreChange::new(
        ChangeType::Remove,
        create_test_password_form("alice", "password"),
    )];
    counter.on_logins_changed(&*store, &changes);
    assert_eq!(counter.autofillable_passwords(), usize::MAX);
}
