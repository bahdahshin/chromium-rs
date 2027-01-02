// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sharing/password_receiver_service_impl_unittest.cc`.
//!
//! The C++ fixture runs the stores and the service on a mock-time task
//! environment. Here the stores post their replies to a [`Scheduler`] that the
//! test runs with `run_until_idle` or `run_one`. A reply is never run while a
//! `RefCell` of the service or a store is borrowed.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::time::{Clock, Time, TestClock};
use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::{
    IncomingPasswordSharingInvitationSpecifics, PasswordSharingInvitationData,
    PasswordSharingInvitationData_PasswordGroupData,
    PasswordSharingInvitationData_PasswordGroupElementData, UserDisplayInfo, UserInfo,
};
use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s15::get_logins_with_affiliations_request_handler::HandlerEnv;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::{to_u16, PasswordForm, Scheme, Store, Type};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_form, to_password_form_owned,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    DataTypeControllerDelegate, OnceClosure, PasswordStoreBackend, PasswordStoreInterface,
    PasswordStoreInterfaceObserver, SyncService,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s5::password_manager_metrics_util::{
    histograms, ProcessIncomingPasswordSharingInvitationResult,
};
use net_base_s1::registry_controlled_domain::RuleList;
use third_party_api::icu::Idna;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use components_password_manager_s15::incoming_password_sharing_invitation_sync_bridge::IncomingInvitationReceiver;

use super::{
    IncomingSyncBridge, PasswordReceiverServiceImpl, ReceiverSyncObserver, ReceiverSyncService,
    MAX_SHARED_CREDENTIALS_PER_INVITATION,
};

const URL: &str = "https://www.test.com/";
const PSL_MATCH_URL: &str = "https://m.test.com/";
const GROUPED_MATCH_URL: &str = "https://grouped.match.com/";
const USERNAME: &str = "username";
const PASSWORD: &str = "password";
const SENDER_EMAIL: &str = "sender@example.com";
const SENDER_NAME: &str = "Sender Name";
const SENDER_PROFILE_IMAGE_URL: &str = "https://sender.com/avatar";
const HISTOGRAM: &str = "PasswordManager.ProcessIncomingPasswordSharingInvitationResult";

/// The scheme values of the `Scheme` enum, as the proto stores them.
fn scheme_value(scheme: Scheme) -> i32 {
    scheme as i32
}

/// The replies of the stores. Each reply is one task, run in the order it was
/// posted, as the task runner of the C++ backend does.
#[derive(Default)]
struct Scheduler {
    pending: RefCell<VecDeque<Box<dyn FnOnce()>>>,
}

impl Scheduler {
    fn post(&self, task: Box<dyn FnOnce()>) {
        self.pending.borrow_mut().push_back(task);
    }

    /// Runs one task. Returns false if there was none.
    fn run_one(&self) -> bool {
        // The borrow ends before the task runs, so that the task may post more.
        let task = self.pending.borrow_mut().pop_front();
        match task {
            Some(task) => {
                task();
                true
            }
            None => false,
        }
    }

    fn run_until_idle(&self) {
        while self.run_one() {}
    }
}

/// The `Idna` of the tests. Hosts in these tests are ASCII.
struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        Some(host.to_vec())
    }
}

/// An `Idna` that converts one non-ASCII host to its punycode form, and keeps
/// every other host. `AsciiIdna` cannot show a difference in the URLs of the
/// service, because its hosts are already ASCII.
struct PunycodeIdna;

impl Idna for PunycodeIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        if host == to_u16("b\u{fc}cher.test").as_slice() {
            return Some(to_u16("xn--bcher-kva.test"));
        }
        Some(host.to_vec())
    }
}

/// `SyncService::IsSyncFeatureEnabled` and `IsAccountStorageActive` for the
/// states that these tests set up. The rules are those of
/// `features::IsAccountStorageActive`: an account storage user is signed in
/// with `kSignin` and has passwords selected, and a sync user is signed in
/// with `kSync`.
struct FakeSync {
    consent: Cell<Option<Consent>>,
    passwords_selected: Cell<bool>,
    /// The observers that were added with `add_observer` and not removed.
    observers: RefCell<Vec<Weak<RefCell<dyn ReceiverSyncObserver>>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Consent {
    Signin,
    Sync,
}

impl FakeSync {
    fn new() -> Self {
        Self {
            consent: Cell::new(None),
            passwords_selected: Cell::new(true),
            observers: RefCell::new(Vec::new()),
        }
    }

    /// The number of observers that are still added.
    fn observer_count(&self) -> usize {
        self.observers
            .borrow()
            .iter()
            .filter(|observer| observer.strong_count() > 0)
            .count()
    }

    /// `SyncService::Shutdown`: every observer is told, as in
    /// `SyncServiceObserver::OnSyncShutdown`. The list is copied first, so an
    /// observer can remove itself while it is told.
    fn shut_down(self: &Rc<Self>) {
        let service: Rc<dyn ReceiverSyncService> = self.clone();
        let observers: Vec<_> = self
            .observers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for observer in observers {
            observer.borrow_mut().on_sync_shutdown(&service);
        }
    }

    fn set_signed_in(&self, consent: Consent) {
        self.consent.set(Some(consent));
    }

    fn set_passwords_selected(&self, selected: bool) {
        self.passwords_selected.set(selected);
    }
}

impl ReceiverSyncService for FakeSync {
    fn is_account_storage_active(&self) -> bool {
        self.consent.get() == Some(Consent::Signin) && self.passwords_selected.get()
    }

    fn is_sync_feature_enabled(&self) -> bool {
        self.consent.get() == Some(Consent::Sync)
    }

    fn add_observer(&self, observer: Weak<RefCell<dyn ReceiverSyncObserver>>) {
        self.observers.borrow_mut().push(observer);
    }

    fn remove_observer(&self, observer: &Weak<RefCell<dyn ReceiverSyncObserver>>) {
        let mut observers = self.observers.borrow_mut();
        let before = observers.len();
        observers.retain(|added| !Weak::ptr_eq(added, observer));
        assert_eq!(observers.len() + 1, before, "the observer was added");
    }
}

/// An expectation that the affiliation lookup of `digest_realm` returns the
/// affiliated and grouped realms.
struct AffiliationExpectation {
    digest_realm: String,
    affiliated: Vec<String>,
    grouped: Vec<String>,
}

/// The state of a store. The store is shared through [`FakeStore`].
struct StoreState {
    scheduler: Rc<Scheduler>,
    logins: RefCell<Vec<PasswordForm>>,
    affiliations: RefCell<Vec<AffiliationExpectation>>,
}

/// A password store of the tests. `get_logins` and `add_login` answer through
/// the scheduler, and the answer for a `get_logins` is computed when the query
/// is made.
#[derive(Clone)]
struct FakeStore(Rc<StoreState>);

impl FakeStore {
    fn new(scheduler: &Rc<Scheduler>) -> Self {
        Self(Rc::new(StoreState {
            scheduler: Rc::clone(scheduler),
            logins: RefCell::new(Vec::new()),
            affiliations: RefCell::new(Vec::new()),
        }))
    }

    fn as_store(&self) -> Rc<dyn PasswordStoreInterface> {
        Rc::new(self.clone())
    }

    /// `ExpectCallToGetAffiliatedAndGrouped` for the realm of `digest`.
    fn expect_affiliated_and_grouped(
        &self,
        digest: &PasswordFormDigest,
        affiliated: &[&str],
        grouped: &[&str],
    ) {
        self.0
            .affiliations
            .borrow_mut()
            .push(AffiliationExpectation {
                digest_realm: digest.signon_realm.clone(),
                affiliated: affiliated.iter().map(|s| s.to_string()).collect(),
                grouped: grouped.iter().map(|s| s.to_string()).collect(),
            });
    }

    /// `GetAllLoginsSync`: the stored credentials, by signon realm.
    fn all_logins(&self) -> BTreeMap<String, Vec<PasswordForm>> {
        let mut logins: BTreeMap<String, Vec<PasswordForm>> = BTreeMap::new();
        for form in self.0.logins.borrow().iter() {
            logins
                .entry(form.signon_realm.clone())
                .or_default()
                .push(form.clone());
        }
        logins
    }

    /// The credentials that a query for `digest` finds, with the match type of
    /// the affiliated and grouped ones.
    fn results_for(&self, digest: &PasswordFormDigest) -> Vec<StoredCredential> {
        let affiliations = self.0.affiliations.borrow();
        let expectation = affiliations
            .iter()
            .find(|expectation| expectation.digest_realm == digest.signon_realm);
        let mut results = Vec::new();
        for form in self.0.logins.borrow().iter() {
            if form.signon_realm == digest.signon_realm {
                results.push(from_password_form(form.clone()));
                continue;
            }
            let Some(expectation) = expectation else {
                continue;
            };
            let match_type = if expectation.affiliated.contains(&form.signon_realm) {
                MatchType::AFFILIATED
            } else if expectation.grouped.contains(&form.signon_realm) {
                MatchType::GROUPED
            } else {
                continue;
            };
            let mut credential = from_password_form(form.clone());
            credential.match_type = Some(match_type);
            results.push(credential);
        }
        results
    }
}

fn not_used(name: &str) -> ! {
    panic!("the fake of `{name}` is not expected to be called")
}

impl KeyedService for FakeStore {}

impl PasswordStoreInterface for FakeStore {
    fn get_error(&self) -> ActionableError {
        ActionableError::NoError
    }

    fn add_login(&self, form: StoredCredential, completion: OnceClosure) {
        let state = Rc::clone(&self.0);
        self.0.scheduler.post(Box::new(move || {
            state.logins.borrow_mut().push(to_password_form_owned(form));
            completion();
        }));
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

    fn remove_login(&self, _form: &StoredCredential) {
        not_used("remove_login")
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

    fn get_logins(&self, form: &PasswordFormDigest, consumer: Weak<dyn PasswordStoreConsumer>) {
        let results = self.results_for(form);
        let store = self.clone();
        self.0.scheduler.post(Box::new(move || {
            if let Some(consumer) = consumer.upgrade() {
                consumer.on_get_password_store_results_or_error_from(&store, Ok(results));
            }
        }));
    }

    fn get_autofillable_logins(&self, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_autofillable_logins")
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

    fn on_sync_service_initialized(&self, _sync_service: &dyn SyncService) {
        not_used("on_sync_service_initialized")
    }

    fn add_sync_enabled_or_disabled_callback(&self, _callback: Box<dyn Fn()>) -> Subscription {
        not_used("add_sync_enabled_or_disabled_callback")
    }

    fn get_backend_for_testing(&self) -> Option<&dyn PasswordStoreBackend> {
        not_used("get_backend_for_testing")
    }

    fn create_sync_controller_delegate(&self) -> Box<dyn DataTypeControllerDelegate> {
        not_used("create_sync_controller_delegate")
    }
}

/// `ExpectUniqueSample` of the histogram of the invitation result. The samples
/// recorded before the check was made are not counted.
struct HistogramCheck {
    start: usize,
}

impl HistogramCheck {
    fn new() -> Self {
        Self {
            start: histograms().samples(HISTOGRAM).len(),
        }
    }

    fn expect_unique_sample(
        &self,
        sample: ProcessIncomingPasswordSharingInvitationResult,
        count: usize,
    ) {
        let samples = histograms().samples(HISTOGRAM);
        let recorded = &samples[self.start..];
        assert_eq!(recorded, vec![sample as i64; count].as_slice());
    }
}

/// The service, its stores and its sync service of one test.
struct Fixture {
    scheduler: Rc<Scheduler>,
    sync: Rc<FakeSync>,
    profile_store: FakeStore,
    account_store: FakeStore,
    service: Option<Rc<RefCell<PasswordReceiverServiceImpl>>>,
}

impl Fixture {
    fn new() -> Self {
        Self::with_idna(Rc::new(AsciiIdna))
    }

    /// The fixture with the given IDNA support, which the service uses for
    /// every URL of an invitation.
    fn with_idna(idna: Rc<dyn Idna>) -> Self {
        let scheduler = Rc::new(Scheduler::default());
        let sync = Rc::new(FakeSync::new());
        sync.set_signed_in(Consent::Sync);
        let profile_store = FakeStore::new(&scheduler);
        let account_store = FakeStore::new(&scheduler);
        let env = HandlerEnv {
            idna,
            suffixes: Rc::new(RuleList::new(&["com"], &[])),
        };
        let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
        let service = PasswordReceiverServiceImpl::new(
            None,
            Some(profile_store.as_store()),
            Some(account_store.as_store()),
            env,
            clock,
        );
        let sync_service: Rc<dyn ReceiverSyncService> = sync.clone();
        service
            .borrow_mut()
            .on_sync_service_initialized(sync_service);
        Self {
            scheduler,
            sync,
            profile_store,
            account_store,
            service: Some(service),
        }
    }

    fn service(&self) -> &Rc<RefCell<PasswordReceiverServiceImpl>> {
        self.service.as_ref().expect("the service is alive")
    }

    fn run_until_idle(&self) {
        self.scheduler.run_until_idle();
    }

    /// `ProcessIncomingSharingInvitation`.
    fn process(&self, invitation: IncomingPasswordSharingInvitationSpecifics) {
        PasswordReceiverServiceImpl::receive_invitation(self.service(), invitation);
    }

    /// `AddLoginAndWait`.
    fn add_login_and_wait(&self, store: &FakeStore, form: PasswordForm) {
        store.add_login(from_password_form(form), Box::new(|| {}));
        self.run_until_idle();
    }

    /// `expected_password_store_for_syncing` on the platforms that are not
    /// Android: the profile store.
    fn expected_store_for_syncing(&self) -> &FakeStore {
        &self.profile_store
    }

    /// `unexpected_password_store_for_syncing` on the platforms that are not
    /// Android: the account store.
    fn unexpected_store_for_syncing(&self) -> &FakeStore {
        &self.account_store
    }

    /// `DestroyServicesLikeProfileShutdown`. The stores have no backend to shut
    /// down, so only the sync shutdown and the release of the service are
    /// modelled. Replies that are pending still run.
    fn destroy_services_like_profile_shutdown(&mut self) {
        let sync_service: Rc<dyn ReceiverSyncService> = self.sync.clone();
        if let Some(service) = self.service.as_ref() {
            service.borrow_mut().on_sync_shutdown(&sync_service);
        }
        self.service = None;
    }
}

/// `CreateIncomingSharingInvitation`: one credential group with one element.
fn create_incoming_sharing_invitation() -> IncomingPasswordSharingInvitationSpecifics {
    IncomingPasswordSharingInvitationSpecifics {
        sender_info: Some(UserInfo {
            user_display_info: Some(UserDisplayInfo {
                email: Some(SENDER_EMAIL.to_string()),
                display_name: Some(SENDER_NAME.to_string()),
                profile_image_url: Some(SENDER_PROFILE_IMAGE_URL.to_string()),
                ..Default::default()
            }),
            ..Default::default()
        }),
        client_only_unencrypted_data: Some(PasswordSharingInvitationData {
            password_group_data: Some(PasswordSharingInvitationData_PasswordGroupData {
                username_value: Some(USERNAME.to_string()),
                password_value: Some(PASSWORD.to_string()),
                element_data: vec![PasswordSharingInvitationData_PasswordGroupElementData {
                    origin: Some(URL.to_string()),
                    signon_realm: Some(URL.to_string()),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The element `index` of the credential group of `invitation`.
fn element_mut(
    invitation: &mut IncomingPasswordSharingInvitationSpecifics,
    index: usize,
) -> &mut PasswordSharingInvitationData_PasswordGroupElementData {
    let group = invitation
        .client_only_unencrypted_data
        .as_mut()
        .and_then(|data| data.password_group_data.as_mut())
        .expect("the invitation has a group");
    &mut group.element_data[index]
}

/// The credential group of `invitation`.
fn group_mut(
    invitation: &mut IncomingPasswordSharingInvitationSpecifics,
) -> &mut PasswordSharingInvitationData_PasswordGroupData {
    invitation
        .client_only_unencrypted_data
        .as_mut()
        .and_then(|data| data.password_group_data.as_mut())
        .expect("the invitation has a group")
}

/// `CreatePasswordForm`.
fn create_password_form() -> PasswordForm {
    PasswordForm {
        url: gurl(URL),
        signon_realm: URL.to_string(),
        username_value: to_u16(USERNAME),
        password_value: PasswordString::new(to_u16(PASSWORD)),
        ..Default::default()
    }
}

fn spec_of(form: &PasswordForm) -> String {
    std::str::from_utf8(form.url.spec())
        .expect("a spec is ASCII")
        .to_string()
}

fn utf16_to_string(text: &[u16]) -> String {
    String::from_utf16(text).expect("test text is valid UTF-16")
}

/// `mutable_sender_info()->mutable_user_display_info()->set_email(email)`: sets
/// only the sender email, and leaves the other sender fields unset.
fn set_sender_email(invitation: &mut IncomingPasswordSharingInvitationSpecifics, email: &str) {
    invitation.sender_info = Some(UserInfo {
        user_display_info: Some(UserDisplayInfo {
            email: Some(email.to_string()),
            ..Default::default()
        }),
        ..Default::default()
    });
}

/// `PasswordFormToIncomingSharingInvitation`: an invitation for `form`, without
/// sender information.
fn password_form_to_incoming_sharing_invitation(
    form: &PasswordForm,
) -> IncomingPasswordSharingInvitationSpecifics {
    IncomingPasswordSharingInvitationSpecifics {
        client_only_unencrypted_data: Some(PasswordSharingInvitationData {
            password_group_data: Some(PasswordSharingInvitationData_PasswordGroupData {
                username_value: Some(utf16_to_string(&form.username_value)),
                password_value: Some(utf16_to_string(&form.password_value.value())),
                element_data: vec![PasswordSharingInvitationData_PasswordGroupElementData {
                    origin: Some(spec_of(form)),
                    signon_realm: Some(form.signon_realm.clone()),
                    username_element: Some(utf16_to_string(&form.username_element)),
                    password_element: Some(utf16_to_string(&form.password_element)),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `GetInvitationOrigin`: the origin of the first element of the invitation.
fn invitation_origin(invitation: &IncomingPasswordSharingInvitationSpecifics) -> String {
    invitation
        .client_only_unencrypted_data
        .as_ref()
        .and_then(|data| data.password_group_data.as_ref())
        .and_then(|group| group.element_data.first())
        .and_then(|element| element.origin.clone())
        .unwrap_or_default()
}

/// The credentials that the store keeps under `realm`, as one list.
fn logins_at(logins: &BTreeMap<String, Vec<PasswordForm>>, realm: &str) -> Vec<PasswordForm> {
    logins.get(realm).cloned().unwrap_or_default()
}

/// The fields of `CreateIncomingSharingInvitation` that the C++ tests check
/// for a credential that was auto approved. The dates are not compared, as
/// they come from the clock.
fn assert_received_credential(forms: &[PasswordForm], realm: &str, icon_url: &str) {
    assert_eq!(forms.len(), 1);
    let form = &forms[0];
    assert_eq!(form.signon_realm, realm);
    assert_eq!(form.username_value, to_u16(USERNAME));
    assert_eq!(form.password_value.value(), to_u16(PASSWORD));
    assert_eq!(form.r#type, Type::ReceivedViaSharing);
    assert_eq!(form.sender_email, to_u16(SENDER_EMAIL));
    assert_eq!(form.sender_name, to_u16(SENDER_NAME));
    assert_eq!(
        form.sender_profile_image_url,
        gurl(SENDER_PROFILE_IMAGE_URL)
    );
    assert!(form.skip_zero_click);
    assert!(!form.sharing_notification_displayed);
    assert_eq!(form.icon_url, gurl(icon_url));
}

#[test]
fn should_accept_incoming_invitation_when_store_is_empty() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let invitation = create_incoming_sharing_invitation();

    fixture.process(invitation.clone());
    fixture.run_until_idle();

    let logins = fixture.expected_store_for_syncing().all_logins();
    let origin = invitation_origin(&invitation);
    assert!(logins.contains_key(&origin));
    let stored = logins_at(&logins, &origin);
    assert_eq!(stored.len(), 1);
    let form = &stored[0];
    assert_eq!(form.signon_realm, URL);
    assert_eq!(form.username_value, to_u16(USERNAME));
    assert_eq!(form.password_value.value(), to_u16(PASSWORD));
    assert_eq!(form.r#type, Type::ReceivedViaSharing);
    assert_eq!(form.sender_email, to_u16(SENDER_EMAIL));
    assert_eq!(form.sender_name, to_u16(SENDER_NAME));
    assert_eq!(
        form.sender_profile_image_url,
        gurl(SENDER_PROFILE_IMAGE_URL)
    );
    assert!(form.skip_zero_click);
    assert!(!form.sharing_notification_displayed);

    assert!(fixture
        .unexpected_store_for_syncing()
        .all_logins()
        .is_empty());
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
        1,
    );
}

#[test]
fn should_ignore_incoming_invitation_when_password_already_exists() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let mut existing_password = create_password_form();
    // Marked as generated, so that it is not overwritten by a password of type
    // ReceivedViaSharing.
    existing_password.r#type = Type::Generated;
    existing_password.in_store = Store::PROFILE_STORE;
    fixture.add_login_and_wait(
        fixture.expected_store_for_syncing(),
        existing_password.clone(),
    );

    let invitation = password_form_to_incoming_sharing_invitation(&existing_password);
    fixture.process(invitation.clone());
    fixture.run_until_idle();

    let logins = fixture.expected_store_for_syncing().all_logins();
    let origin = invitation_origin(&invitation);
    assert!(logins.contains_key(&origin));
    assert_eq!(logins_at(&logins, &origin), vec![existing_password]);
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::CredentialsExistWithSamePassword,
        1,
    );
}

#[test]
fn should_ignore_incoming_invitation_when_conflicting_password_exists() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let password = create_password_form();
    let invitation = password_form_to_incoming_sharing_invitation(&password);

    let mut conflicting_password = password.clone();
    conflicting_password.r#type = Type::ReceivedViaSharing;
    conflicting_password.password_value = PasswordString::new(to_u16("AnotherPassword"));
    conflicting_password.in_store = Store::PROFILE_STORE;
    fixture.add_login_and_wait(
        fixture.expected_store_for_syncing(),
        conflicting_password.clone(),
    );

    fixture.process(invitation.clone());
    fixture.run_until_idle();

    let logins = fixture.expected_store_for_syncing().all_logins();
    let origin = invitation_origin(&invitation);
    assert!(logins.contains_key(&origin));
    assert_eq!(logins_at(&logins, &origin), vec![conflicting_password]);
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::SharedCredentialsExistWithSameSenderAndDifferentPassword,
        1,
    );
}

#[test]
fn should_accept_invitation_for_non_syncing_user_with_account_storage_enabled() {
    let fixture = Fixture::new();
    assert!(fixture.profile_store.all_logins().is_empty());
    assert!(fixture.account_store.all_logins().is_empty());

    // A non-syncing user with account storage.
    fixture.sync.set_signed_in(Consent::Signin);
    assert!(fixture.sync.is_account_storage_active());

    fixture.process(create_incoming_sharing_invitation());
    fixture.run_until_idle();

    assert!(fixture.profile_store.all_logins().is_empty());
    assert_eq!(
        fixture
            .account_store
            .all_logins()
            .values()
            .map(Vec::len)
            .sum::<usize>(),
        1
    );
}

#[test]
fn should_not_accept_invitation_for_non_syncing_user_with_account_storage_disabled() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    assert!(fixture.profile_store.all_logins().is_empty());
    assert!(fixture.account_store.all_logins().is_empty());

    // A signed-in user that disabled account storage.
    fixture.sync.set_signed_in(Consent::Signin);
    fixture.sync.set_passwords_selected(false);
    assert!(!fixture.sync.is_account_storage_active());

    fixture.process(create_incoming_sharing_invitation());
    fixture.run_until_idle();

    assert!(fixture.profile_store.all_logins().is_empty());
    assert!(fixture.account_store.all_logins().is_empty());
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::NoPasswordStore,
        1,
    );
}

/// The shared-credential cases of the C++ file. The sender and the password
/// of the existing credential decide the result.
#[test]
fn should_record_when_shared_password_already_exists_with_different_password() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let existing_password = create_password_form();
    fixture.add_login_and_wait(
        fixture.expected_store_for_syncing(),
        existing_password.clone(),
    );

    let mut invitation = password_form_to_incoming_sharing_invitation(&existing_password);
    group_mut(&mut invitation).password_value = Some("another_password".to_string());
    fixture.process(invitation);
    fixture.run_until_idle();

    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::CredentialsExistWithDifferentPassword,
        1,
    );
}

/// The four sender and password combinations of an existing shared credential.
#[test]
fn should_record_when_shared_password_already_exists_as_shared_from_sender() {
    struct Case {
        same_sender: bool,
        same_password: bool,
        expected: ProcessIncomingPasswordSharingInvitationResult,
    }
    let cases = [
        Case {
            same_sender: true,
            same_password: true,
            expected: ProcessIncomingPasswordSharingInvitationResult::SharedCredentialsExistWithSameSenderAndSamePassword,
        },
        Case {
            same_sender: false,
            same_password: true,
            expected: ProcessIncomingPasswordSharingInvitationResult::SharedCredentialsExistWithDifferentSenderAndSamePassword,
        },
        Case {
            same_sender: true,
            same_password: false,
            expected: ProcessIncomingPasswordSharingInvitationResult::SharedCredentialsExistWithSameSenderAndDifferentPassword,
        },
        Case {
            same_sender: false,
            same_password: false,
            expected: ProcessIncomingPasswordSharingInvitationResult::SharedCredentialsExistWithDifferentSenderAndDifferentPassword,
        },
    ];
    for case in cases {
        let fixture = Fixture::new();
        let histogram = HistogramCheck::new();
        let mut existing_password = create_password_form();
        existing_password.r#type = Type::ReceivedViaSharing;
        existing_password.sender_email = to_u16("user@example.com");
        fixture.add_login_and_wait(
            fixture.expected_store_for_syncing(),
            existing_password.clone(),
        );

        let mut invitation = password_form_to_incoming_sharing_invitation(&existing_password);
        let sender = if case.same_sender {
            "user@example.com"
        } else {
            "another_user@example.com"
        };
        set_sender_email(&mut invitation, sender);
        if !case.same_password {
            group_mut(&mut invitation).password_value = Some("another_password".to_string());
        }
        fixture.process(invitation);
        fixture.run_until_idle();

        histogram.expect_unique_sample(case.expected, 1);
    }
}

#[test]
fn should_ignore_password_updates_from_same_sender() {
    let fixture = Fixture::new();
    let mut existing_password = create_password_form();
    existing_password.r#type = Type::ReceivedViaSharing;
    existing_password.sender_email = to_u16("user@example.com");
    fixture.add_login_and_wait(
        fixture.expected_store_for_syncing(),
        existing_password.clone(),
    );

    // The same credentials with a different password from the same sender.
    let mut invitation = password_form_to_incoming_sharing_invitation(&existing_password);
    let group = group_mut(&mut invitation);
    group.password_value = Some("new_password".to_string());
    set_sender_email(&mut invitation, "user@example.com");
    fixture.process(invitation.clone());
    fixture.run_until_idle();

    // The password value stays as it was.
    let logins = fixture.expected_store_for_syncing().all_logins();
    let origin = invitation_origin(&invitation);
    assert!(logins.contains_key(&origin));
    let stored = logins_at(&logins, &origin);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].username_value, to_u16(USERNAME));
    assert_eq!(stored[0].password_value.value(), to_u16(PASSWORD));
    assert_eq!(stored[0].r#type, Type::ReceivedViaSharing);
}

#[test]
fn should_add_all_credentials_in_invitation() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let mut invitation = create_incoming_sharing_invitation();
    // Another origin in the same invitation.
    group_mut(&mut invitation).element_data.push(
        PasswordSharingInvitationData_PasswordGroupElementData {
            origin: Some(PSL_MATCH_URL.to_string()),
            signon_realm: Some(PSL_MATCH_URL.to_string()),
            ..Default::default()
        },
    );

    fixture.process(invitation);
    fixture.run_until_idle();

    // Both origins in the modern format are stored.
    let logins = fixture.expected_store_for_syncing().all_logins();
    assert_eq!(logins.len(), 2);
    assert_received_credential(&logins_at(&logins, URL), URL, "");
    assert_received_credential(&logins_at(&logins, PSL_MATCH_URL), PSL_MATCH_URL, "");
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
        2,
    );
}

#[test]
fn should_ignore_invalid_password_form() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let mut existing_password = create_password_form();
    existing_password.password_value = PasswordString::new(Vec::new());

    fixture.process(password_form_to_incoming_sharing_invitation(
        &existing_password,
    ));
    fixture.run_until_idle();

    assert!(fixture.expected_store_for_syncing().all_logins().is_empty());
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvalidInvitation,
        1,
    );
}

#[test]
fn should_ignore_grouped_credentials() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let mut existing_password = create_password_form();
    existing_password.scheme = Scheme::Html;
    existing_password.url = gurl(GROUPED_MATCH_URL);
    existing_password.signon_realm = spec_of(&existing_password);
    existing_password.in_store = Store::PROFILE_STORE;
    fixture.add_login_and_wait(
        fixture.expected_store_for_syncing(),
        existing_password.clone(),
    );

    let shared_form = create_password_form();
    let digest = PasswordFormDigest::from_password_form(&shared_form);
    fixture
        .expected_store_for_syncing()
        .expect_affiliated_and_grouped(&digest, &[URL], &[GROUPED_MATCH_URL]);

    // The invitation is for the same stored passwords.
    let invitation = password_form_to_incoming_sharing_invitation(&shared_form);
    fixture.process(invitation.clone());
    fixture.run_until_idle();

    // The grouped credential is ignored, so the invitation is accepted.
    let logins = fixture.expected_store_for_syncing().all_logins();
    assert!(logins.contains_key(&invitation_origin(&invitation)));
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
        1,
    );
}

#[test]
fn should_ignore_invitation_with_mismatched_origin_and_signon_realm() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let mut invitation = create_incoming_sharing_invitation();
    element_mut(&mut invitation, 0).signon_realm = Some("https://malicious.com/".to_string());

    fixture.process(invitation);

    assert!(fixture.expected_store_for_syncing().all_logins().is_empty());
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvalidInvitation,
        1,
    );
}

struct IconUrlTestCase {
    test_name: &'static str,
    input_url: String,
    expected_url: &'static str,
}

/// `PasswordReceiverServiceImplIconUrlTest`: the avatar of the element is kept
/// only when it has the origin of the credential.
#[test]
fn icon_url() {
    let cases = [
        IconUrlTestCase {
            test_name: "AcceptSameOrigin",
            input_url: "https://www.test.com/favicon.ico".to_string(),
            expected_url: "https://www.test.com/favicon.ico",
        },
        IconUrlTestCase {
            test_name: "ClearCrossOrigin",
            input_url: "https://attacker-beacon.test/track.png".to_string(),
            expected_url: "",
        },
        IconUrlTestCase {
            test_name: "ClearInvalid",
            input_url: "javascript:alert(1)".to_string(),
            expected_url: "",
        },
        IconUrlTestCase {
            test_name: "ClearOversized",
            input_url: format!("https://www.test.com/{}", "a".repeat(2048)),
            expected_url: "",
        },
    ];
    for case in cases {
        let fixture = Fixture::new();
        let histogram = HistogramCheck::new();
        let mut invitation = create_incoming_sharing_invitation();
        element_mut(&mut invitation, 0).avatar_url = Some(case.input_url.clone());

        fixture.process(invitation.clone());
        fixture.run_until_idle();

        let logins = fixture.expected_store_for_syncing().all_logins();
        assert!(
            logins.contains_key(&invitation_origin(&invitation)),
            "{}",
            case.test_name
        );
        assert_received_credential(&logins_at(&logins, URL), URL, case.expected_url);
        histogram.expect_unique_sample(
            ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
            1,
        );
    }
}

#[test]
fn should_accept_valid_android_credential() {
    let android_origin = "android://hash_value@com.example.android.app";
    let android_signon_realm = "android://hash_value@com.example.android.app/";
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let mut invitation = create_incoming_sharing_invitation();
    let element = element_mut(&mut invitation, 0);
    element.origin = Some(android_origin.to_string());
    element.signon_realm = Some(android_signon_realm.to_string());
    element.scheme = Some(scheme_value(Scheme::Html));

    fixture.process(invitation);
    fixture.run_until_idle();

    let logins = fixture.expected_store_for_syncing().all_logins();
    assert!(logins.contains_key(android_signon_realm));
    let stored = logins_at(&logins, android_signon_realm);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].signon_realm, android_signon_realm);
    assert_eq!(stored[0].url, gurl(android_origin));
    assert_eq!(stored[0].scheme, Scheme::Html);
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
        1,
    );
}

#[test]
fn should_accept_http_basic_credential_with_matching_origin() {
    let basic_signon_realm = "https://www.test.com/ProtectedRealm";
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let mut invitation = create_incoming_sharing_invitation();
    let element = element_mut(&mut invitation, 0);
    element.scheme = Some(scheme_value(Scheme::Basic));
    element.origin = Some("https://www.test.com/login".to_string());
    element.signon_realm = Some(basic_signon_realm.to_string());

    fixture.process(invitation);
    fixture.run_until_idle();

    let logins = fixture.expected_store_for_syncing().all_logins();
    assert!(logins.contains_key(basic_signon_realm));
    let stored = logins_at(&logins, basic_signon_realm);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].signon_realm, basic_signon_realm);
    assert_eq!(stored[0].scheme, Scheme::Basic);
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
        1,
    );
}

#[test]
fn should_accept_empty_sender_profile_image_url() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let mut invitation = create_incoming_sharing_invitation();
    if let Some(info) = invitation
        .sender_info
        .as_mut()
        .and_then(|info| info.user_display_info.as_mut())
    {
        info.profile_image_url = None;
    }

    fixture.process(invitation);
    fixture.run_until_idle();

    assert_eq!(fixture.expected_store_for_syncing().all_logins().len(), 1);
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
        1,
    );
}

struct InvalidOriginRealmTestCase {
    test_name: &'static str,
    scheme: Scheme,
    origin: &'static str,
    signon_realm: &'static str,
}

/// `PasswordReceiverServiceImplInvalidOriginRealmTest`: every case is rejected
/// as an invalid invitation.
#[test]
fn invalid_origin_realm_rejects_invitation() {
    let long_origin = format!("https://www.test.com/{}", "a".repeat(2048));
    let cases = [
        InvalidOriginRealmTestCase {
            test_name: "JavascriptScheme",
            scheme: Scheme::Html,
            origin: "javascript:void(0)",
            signon_realm: "https://www.test.com/",
        },
        InvalidOriginRealmTestCase {
            test_name: "DataScheme",
            scheme: Scheme::Html,
            origin: "data:text/html,test",
            signon_realm: "data:text/html,test",
        },
        InvalidOriginRealmTestCase {
            test_name: "FileScheme",
            scheme: Scheme::Html,
            origin: "file:///etc/hosts",
            signon_realm: "file:///etc/hosts",
        },
        InvalidOriginRealmTestCase {
            test_name: "ChromeScheme",
            scheme: Scheme::Html,
            origin: "chrome://settings/",
            signon_realm: "chrome://settings/",
        },
        InvalidOriginRealmTestCase {
            test_name: "BasicSchemeMismatchedSignonRealm",
            scheme: Scheme::Basic,
            origin: "https://www.test.com/login",
            signon_realm: "https://other.test/realm",
        },
        InvalidOriginRealmTestCase {
            test_name: "DigestSchemeMismatchedSignonRealm",
            scheme: Scheme::Digest,
            origin: "https://www.test.com/login",
            signon_realm: "https://other.test/realm",
        },
        InvalidOriginRealmTestCase {
            test_name: "HttpOriginWithInvalidSignonRealm",
            scheme: Scheme::Basic,
            origin: "https://www.test.com/",
            signon_realm: "not-a-valid-url",
        },
        InvalidOriginRealmTestCase {
            test_name: "AndroidOriginMismatchedAndroidRealm",
            scheme: Scheme::Html,
            origin: "android://hash_one@com.example.one/",
            signon_realm: "android://hash_two@com.example.two/",
        },
        InvalidOriginRealmTestCase {
            test_name: "AndroidOriginWithHttpsRealm",
            scheme: Scheme::Html,
            origin: "android://hash_one@com.example.one/",
            signon_realm: "https://www.test.com/",
        },
        InvalidOriginRealmTestCase {
            test_name: "HttpsOriginWithAndroidRealm",
            scheme: Scheme::Html,
            origin: "https://www.test.com/",
            signon_realm: "android://hash_one@com.example.one/",
        },
        InvalidOriginRealmTestCase {
            test_name: "AndroidOriginWithNonHtmlScheme",
            scheme: Scheme::Basic,
            origin: "android://hash_one@com.example.one/",
            signon_realm: "android://hash_one@com.example.one/",
        },
        InvalidOriginRealmTestCase {
            test_name: "MalformedAndroidOrigin",
            scheme: Scheme::Html,
            origin: "android://missing_package",
            signon_realm: "android://missing_package",
        },
    ];
    for case in cases {
        let fixture = Fixture::new();
        let histogram = HistogramCheck::new();
        let mut invitation = create_incoming_sharing_invitation();
        let element = element_mut(&mut invitation, 0);
        element.scheme = Some(scheme_value(case.scheme));
        element.origin = Some(case.origin.to_string());
        element.signon_realm = Some(case.signon_realm.to_string());

        fixture.process(invitation);
        fixture.run_until_idle();

        assert!(
            fixture.expected_store_for_syncing().all_logins().is_empty(),
            "{}",
            case.test_name
        );
        histogram.expect_unique_sample(
            ProcessIncomingPasswordSharingInvitationResult::InvalidInvitation,
            1,
        );
    }

    // OversizedOrigin: the origin is longer than the limit.
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let mut invitation = create_incoming_sharing_invitation();
    let element = element_mut(&mut invitation, 0);
    element.scheme = Some(scheme_value(Scheme::Html));
    element.origin = Some(long_origin);
    fixture.process(invitation);
    fixture.run_until_idle();
    assert!(
        fixture.expected_store_for_syncing().all_logins().is_empty(),
        "OversizedOrigin"
    );
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvalidInvitation,
        1,
    );
}

#[test]
fn should_ignore_invitation_with_invalid_sender_profile_image_url() {
    let long_url = format!("https://sender.com/{}", "a".repeat(2048));
    let invalid_urls = [
        "javascript:void(0)".to_string(),
        "data:image/png;base64,AAAA".to_string(),
        "file:///tmp/avatar.png".to_string(),
        "chrome://settings/".to_string(),
        "not-a-url".to_string(),
        long_url,
    ];
    for invalid_url in invalid_urls {
        let fixture = Fixture::new();
        let histogram = HistogramCheck::new();
        let mut invitation = create_incoming_sharing_invitation();
        if let Some(info) = invitation
            .sender_info
            .as_mut()
            .and_then(|info| info.user_display_info.as_mut())
        {
            info.profile_image_url = Some(invalid_url.clone());
        }

        fixture.process(invitation);
        fixture.run_until_idle();

        assert!(
            fixture.expected_store_for_syncing().all_logins().is_empty(),
            "{invalid_url}"
        );
        histogram.expect_unique_sample(
            ProcessIncomingPasswordSharingInvitationResult::InvalidInvitation,
            1,
        );
    }
}

#[test]
fn should_ignore_invitation_with_invalid_scheme_value() {
    for invalid_scheme in [-1, 5, 999] {
        let fixture = Fixture::new();
        let histogram = HistogramCheck::new();
        let mut invitation = create_incoming_sharing_invitation();
        element_mut(&mut invitation, 0).scheme = Some(invalid_scheme);

        fixture.process(invitation);
        fixture.run_until_idle();

        assert!(
            fixture.expected_store_for_syncing().all_logins().is_empty(),
            "{invalid_scheme}"
        );
        histogram.expect_unique_sample(
            ProcessIncomingPasswordSharingInvitationResult::InvalidInvitation,
            1,
        );
    }
}

#[test]
fn should_ignore_invitation_with_oversized_sender_email() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    let mut invitation = create_incoming_sharing_invitation();
    if let Some(info) = invitation
        .sender_info
        .as_mut()
        .and_then(|info| info.user_display_info.as_mut())
    {
        info.email = Some(format!("{}@example.com", "a".repeat(1025)));
    }

    fixture.process(invitation);
    fixture.run_until_idle();

    assert!(fixture.expected_store_for_syncing().all_logins().is_empty());
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvalidInvitation,
        1,
    );
}

/// An invitation of `count` credentials, one per origin.
fn invitation_with_elements(count: usize) -> IncomingPasswordSharingInvitationSpecifics {
    let mut invitation = create_incoming_sharing_invitation();
    group_mut(&mut invitation).element_data = (0..count)
        .map(|i| {
            let url = format!("https://site{i}.test/");
            PasswordSharingInvitationData_PasswordGroupElementData {
                origin: Some(url.clone()),
                signon_realm: Some(url),
                ..Default::default()
            }
        })
        .collect();
    invitation
}

#[test]
fn should_accept_invitation_at_max_element_count() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();

    fixture.process(invitation_with_elements(
        MAX_SHARED_CREDENTIALS_PER_INVITATION,
    ));
    fixture.run_until_idle();

    assert_eq!(
        fixture.expected_store_for_syncing().all_logins().len(),
        MAX_SHARED_CREDENTIALS_PER_INVITATION
    );
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
        MAX_SHARED_CREDENTIALS_PER_INVITATION,
    );
}

#[test]
fn should_ignore_invitation_exceeding_max_element_count() {
    let fixture = Fixture::new();
    let histogram = HistogramCheck::new();

    fixture.process(invitation_with_elements(
        MAX_SHARED_CREDENTIALS_PER_INVITATION + 1,
    ));
    fixture.run_until_idle();

    assert!(fixture.expected_store_for_syncing().all_logins().is_empty());
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvalidInvitation,
        1,
    );
}

/// A credential that is written while the service is destroyed must not crash.
/// The histogram is recorded before the write is queued, so one task is run
/// first, and then the service is destroyed before the write's reply runs.
#[test]
fn destroyed_while_add_login_in_flight() {
    let mut fixture = Fixture::new();
    let histogram = HistogramCheck::new();
    // Let the store settle before the invitation is processed, as the C++ test does.
    fixture.run_until_idle();

    fixture.process(create_incoming_sharing_invitation());
    // The store's query reply records the histogram and queues the write.
    assert!(fixture.scheduler.run_one());
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
        1,
    );

    fixture.destroy_services_like_profile_shutdown();
    // The write's reply runs after the service is gone. It must do nothing.
    fixture.run_until_idle();
}

// `OnSyncServiceInitialized` adds the receiver as an observer of the sync
// service, as `sync_service_->AddObserver(this)`.
#[test]
fn sync_service_initialization_adds_the_receiver_as_observer() {
    let fixture = Fixture::new();
    assert_eq!(fixture.sync.observer_count(), 1);
}

// `OnSyncShutdown` removes the observer and forgets the sync service.
#[test]
fn sync_shutdown_removes_the_receiver_as_observer() {
    let fixture = Fixture::new();
    fixture.sync.shut_down();
    assert_eq!(fixture.sync.observer_count(), 0);
    assert!(fixture.service().borrow().sync_service.is_none());
}

/// The service converts the URLs of an invitation with the IDNA support of the
/// environment, as the C++ `GURL` does. A host outside ASCII is accepted when
/// it converts, so the stored origin is the punycode form.
#[test]
fn should_accept_invitation_with_internationalized_origin() {
    let fixture = Fixture::with_idna(Rc::new(PunycodeIdna));
    let histogram = HistogramCheck::new();
    let mut invitation = create_incoming_sharing_invitation();
    element_mut(&mut invitation, 0).origin = Some("https://b\u{fc}cher.test/".to_string());
    element_mut(&mut invitation, 0).signon_realm = Some("https://b\u{fc}cher.test/".to_string());

    fixture.process(invitation);
    fixture.run_until_idle();

    let logins = fixture.expected_store_for_syncing().all_logins();
    let forms: Vec<&PasswordForm> = logins.values().flatten().collect();
    assert_eq!(forms.len(), 1);
    assert_eq!(spec_of(forms[0]), "https://xn--bcher-kva.test/");
    histogram.expect_unique_sample(
        ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
        1,
    );
}

/// A sync bridge that keeps the receiver it is given, as the real bridge does.
#[derive(Default)]
struct KeepingBridge {
    receiver: Option<Rc<RefCell<dyn IncomingInvitationReceiver>>>,
}

impl IncomingSyncBridge for KeepingBridge {
    fn set_password_receiver_service(
        &mut self,
        service: Rc<RefCell<dyn IncomingInvitationReceiver>>,
    ) {
        self.receiver = Some(service);
    }

    fn controller_delegate(
        &self,
    ) -> Weak<
        dyn components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate<
            ActivationResponse = (),
        >,
    > {
        unreachable!("the controller delegate is not asked for in this test")
    }
}

/// The bridge of the service does not keep the service alive: the service owns
/// the bridge, so the bridge must hold the receiver weakly.
#[test]
fn sync_bridge_does_not_keep_the_service_alive() {
    let bridge = Rc::new(RefCell::new(KeepingBridge::default()));
    let bridge_dyn: Rc<RefCell<dyn IncomingSyncBridge>> = bridge.clone();
    let env = HandlerEnv {
        idna: Rc::new(AsciiIdna),
        suffixes: Rc::new(RuleList::new(&["com"], &[])),
    };
    let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
    let service = PasswordReceiverServiceImpl::new(Some(bridge_dyn), None, None, env, clock);
    // The bridge still holds its receiver, which must not own the service.
    assert!(bridge.borrow().receiver.is_some());
    let weak = Rc::downgrade(&service);
    drop(service);
    assert!(weak.upgrade().is_none());
}
