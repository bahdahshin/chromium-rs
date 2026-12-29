// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `form_saver_impl_unittest.cc`.
//!
//! The C++ tests set gMock expectations on a `MockPasswordStoreInterface`. The
//! fake store here records each store call, and a test checks the whole list
//! of calls in order: the main write first, then the clean-up calls.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::time::{Clock, Time, TestClock, TimeDelta};
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
use components_autofill_s8::form_field_data::FormFieldData;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::{AlternativeElement, PasswordForm};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::to_password_form;
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    DataTypeControllerDelegate, OnceClosure, PasswordStoreBackend, PasswordStoreInterface,
    PasswordStoreInterfaceObserver, SyncService,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s8::password_manager_util::make_normalized_blocklisted_form;
use components_regional_capabilities_s1::url_env::UrlEnv;
use net_base_s1::registry_controlled_domain::RuleList;
use third_party_api::icu::Idna;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::{FormSaverEnv, FormSaverImpl};
use components_password_manager_s5::form_saver::FormSaver;

/// The text of `u"..."` literals.
fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `GURL::spec()` as a `String`. The URLs of these tests are ASCII.
fn spec_of(url: &GURL) -> String {
    String::from_utf8(url.spec().to_vec()).unwrap_or_default()
}

/// `Idna` that maps every host to itself, as the tests need no punycode.
struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        Some(host.to_vec())
    }
}

/// `CreateObserved()`: a dummy observed form with some basic arbitrary values.
fn create_observed() -> PasswordForm {
    let mut form = PasswordForm::default();
    form.url = gurl("https://example.in");
    form.signon_realm = spec_of(&form.url);
    form.action = gurl("https://login.example.org");
    form
}

/// `CreatePending()`: a dummy pending form with the given username, password
/// and match type.
fn create_pending(username: &str, password: &str, match_type: MatchType) -> PasswordForm {
    let mut form = create_observed();
    form.username_value = u16s(username);
    form.password_value = PasswordString::new(u16s(password));
    form.match_type = Some(match_type);
    form
}

fn pending_exact(username: &str, password: &str) -> PasswordForm {
    create_pending(username, password, MatchType::EXACT)
}

/// Sets the URL and the signon realm of a match, as the tests do.
fn with_url(mut form: PasswordForm, url: &str) -> PasswordForm {
    form.url = gurl(url);
    form.signon_realm = spec_of(&form.url);
    form
}

/// The key that `UpdateReplace` is given in the tests.
fn replace_old_key() -> PasswordForm {
    pending_exact("some_other_username", "1234")
}

/// One store call, recorded with its forms as `PasswordForm`s.
#[derive(Clone, Debug, PartialEq)]
enum Call {
    Add(PasswordForm),
    Update(PasswordForm),
    UpdateWithKey(Box<PasswordForm>, PasswordForm),
    Remove(PasswordForm),
    Unblocklist(String),
}

/// `MockPasswordStoreInterface` for `FormSaverImpl`. It records the calls and
/// keeps nothing else. The completions are not run, as the mock does not run
/// them either.
#[derive(Default)]
struct RecordingStore {
    calls: RefCell<Vec<Call>>,
}

impl RecordingStore {
    fn record(&self, call: Call) {
        self.calls.borrow_mut().push(call);
    }
}

fn not_used(name: &str) -> ! {
    panic!("the fake of `{name}` is not expected to be called")
}

impl KeyedService for RecordingStore {}

impl PasswordStoreInterface for RecordingStore {
    fn get_error(&self) -> ActionableError {
        not_used("get_error")
    }

    fn add_login(&self, form: StoredCredential, _completion: OnceClosure) {
        self.record(Call::Add(to_password_form(&form)));
    }

    fn add_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("add_logins")
    }

    fn update_login(&self, form: StoredCredential, _completion: OnceClosure) {
        self.record(Call::Update(to_password_form(&form)));
    }

    fn update_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("update_logins")
    }

    fn update_login_with_primary_key(
        &self,
        new_form: StoredCredential,
        old_primary_key: &StoredCredential,
        _completion: OnceClosure,
    ) {
        self.record(Call::UpdateWithKey(
            Box::new(to_password_form(&new_form)),
            to_password_form(old_primary_key),
        ));
    }

    fn remove_login(&self, form: &StoredCredential) {
        self.record(Call::Remove(to_password_form(form)));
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

    fn unblocklist(&self, form_digest: &PasswordFormDigest, _completion: Option<OnceClosure>) {
        self.record(Call::Unblocklist(form_digest.signon_realm.clone()));
    }

    fn get_logins(&self, _form: &PasswordFormDigest, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_logins")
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

/// The three operations that `FormSaverImplSaveTest` runs (`SaveOperation`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum SaveOperation {
    Save,
    Update,
    ReplaceUpdate,
}

const ALL_OPERATIONS: [SaveOperation; 3] = [
    SaveOperation::Save,
    SaveOperation::Update,
    SaveOperation::ReplaceUpdate,
];

/// The fixture of `FormSaverImplTest`.
struct Fixture {
    store: Rc<RecordingStore>,
    clock: TestClock,
    saver: FormSaverImpl,
}

impl Fixture {
    fn new() -> Self {
        let store = Rc::new(RecordingStore::default());
        let clock = TestClock::default();
        let store_dyn: Rc<dyn PasswordStoreInterface> = store.clone();
        let env = FormSaverEnv {
            idna: Rc::new(AsciiIdna) as Rc<dyn Idna>,
            suffixes: Rc::new(RuleList::new(&["com", "org", "example", "in"], &[])),
            clock: Rc::new(clock.clone()) as Rc<dyn Clock>,
        };
        Self {
            store,
            clock,
            saver: FormSaverImpl::new(store_dyn, env),
        }
    }

    fn now(&self) -> Time {
        self.clock.now()
    }

    fn calls(&self) -> Vec<Call> {
        self.store.calls.borrow().clone()
    }

    /// `SaveCredential` of the fixture: runs the operation of `op`.
    fn run(
        &mut self,
        op: SaveOperation,
        pending: PasswordForm,
        matches: &[&PasswordForm],
        old_password: &[u16],
    ) {
        match op {
            SaveOperation::Save => self.saver.save(pending, matches, old_password),
            SaveOperation::Update => self.saver.update(pending, matches, old_password),
            SaveOperation::ReplaceUpdate => {
                self.saver
                    .update_replace(pending, matches, old_password, &replace_old_key())
            }
        }
    }

    /// The main call that `op` must make for `pending`, as `SaveCredential`
    /// of the C++ fixture expects it.
    fn main_call(&self, op: SaveOperation, pending: &PasswordForm, old_password: &[u16]) -> Call {
        let mut expected = pending.clone();
        match op {
            SaveOperation::Save => {
                expected.date_password_modified = self.now();
                Call::Add(expected)
            }
            SaveOperation::Update => {
                if pending.password_value != *old_password {
                    expected.date_password_modified = self.now();
                }
                Call::Update(expected)
            }
            SaveOperation::ReplaceUpdate => {
                expected.date_password_modified = self.now();
                Call::UpdateWithKey(Box::new(expected), replace_old_key())
            }
        }
    }

    /// Runs `op` and checks that the calls are the main call followed by
    /// `clean_up`.
    fn save_and_expect(
        &mut self,
        op: SaveOperation,
        pending: PasswordForm,
        matches: &[&PasswordForm],
        old_password: &[u16],
        clean_up: Vec<Call>,
    ) {
        let mut expected = vec![self.main_call(op, &pending, old_password)];
        expected.extend(clean_up);
        self.run(op, pending, matches, old_password);
        assert_eq!(self.calls(), expected);
    }
}

/// `Write_EmptyStore`: pushes the credential without any matches.
#[test]
fn write_empty_store() {
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let pending = pending_exact("nameofuser", "wordToP4a55");
        fx.save_and_expect(op, pending, &[], &[], vec![]);
    }
}

/// `Write_EmptyStoreWithPending`: the pending credential is one of the matches.
#[test]
fn write_empty_store_with_pending() {
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let pending = pending_exact("nameofuser", "wordToP4a55");
        let old = pending.password_value.value();
        let matches = [&pending];
        fx.save_and_expect(op, pending.clone(), &matches, &old, vec![]);
    }
}

/// `Write_EmptyStoreWithPendingOldPassword`: the match has the old password and
/// the same unique key as the pending form, so it is not updated.
#[test]
fn write_empty_store_with_pending_old_password() {
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let stored = pending_exact("nameofuser", "old_password");
        let old = stored.password_value.value();
        let pending = pending_exact("nameofuser", "new_password");
        fx.save_and_expect(op, pending, &[&stored], &old, vec![]);
    }
}

/// `Write_AndDeleteEmptyUsernameCredentials`: an empty-username credential
/// with the same password is removed.
#[test]
fn write_and_delete_empty_username_credentials() {
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let pending = pending_exact("nameofuser", "wordToP4a55");
        let mut non_empty_username = pending.clone();
        non_empty_username.username_value = u16s("othername");
        let mut no_username = pending.clone();
        no_username.username_value.clear();
        let matches = [&non_empty_username, &no_username];
        let clean_up = vec![Call::Remove(no_username.clone())];
        fx.save_and_expect(op, pending, &matches, &[], clean_up);
    }
}

/// `Write_AndDoNotDeleteEmptyUsernameCredentialsWithDifferentPassword`.
#[test]
fn write_and_do_not_delete_empty_username_credentials_with_different_password() {
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let pending = pending_exact("nameofuser", "wordToP4a55");
        let mut no_username = pending.clone();
        no_username.username_value.clear();
        no_username.password_value = PasswordString::new(u16s("abcd"));
        fx.save_and_expect(op, pending, &[&no_username], &[], vec![]);
    }
}

/// `Write_EmptyUsernameWillNotCauseDeletion`: a credential without username
/// does not remove a credential with a username and the same password.
#[test]
fn write_empty_username_will_not_cause_deletion() {
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let pending = pending_exact("", "wordToP4a55");
        let mut with_username = pending.clone();
        with_username.username_value = u16s("nameofuser");
        fx.save_and_expect(op, pending, &[&with_username], &[], vec![]);
    }
}

/// `Write_AndDoNotDeleteEmptyUsernamePSLCredentials`: PSL matches are exempt.
#[test]
fn write_and_do_not_delete_empty_username_psl_credentials() {
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let pending = pending_exact("nameofuser", "wordToP4a55");
        let stored = pending.clone();
        let mut no_username_psl = pending.clone();
        no_username_psl.username_value.clear();
        no_username_psl.match_type = Some(MatchType::PSL);
        let matches = [&stored, &no_username_psl];
        fx.save_and_expect(op, pending, &matches, &[], vec![]);
    }
}

/// `Write_AndDoNotDeleteEmptyUsernameGroupedCredentials`: grouped matches are
/// exempt.
#[test]
fn write_and_do_not_delete_empty_username_grouped_credentials() {
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let pending = pending_exact("nameofuser", "wordToP4a55");
        let no_username_grouped = with_url(
            create_pending("", "wordToP4a55", MatchType::GROUPED),
            "https://grouped.example.org",
        );
        fx.save_and_expect(op, pending, &[&no_username_grouped], &[], vec![]);
    }
}

/// `Write_AndDoNotDeleteNonEmptyUsernameCredentials`.
#[test]
fn write_and_do_not_delete_non_empty_username_credentials() {
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let pending = pending_exact("nameofuser", "wordToP4a55");
        let mut other_username = pending.clone();
        other_username.username_value = u16s("other username");
        fx.save_and_expect(op, pending, &[&other_username], &[], vec![]);
    }
}

/// `Write_AndUpdatePasswordValuesOnExactMatch`: a duplicate is updated.
#[test]
fn write_and_update_password_values_on_exact_match() {
    const OLD: &str = "old_password";
    const NEW: &str = "new_password";
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let duplicate = with_url(
            pending_exact("nameofuser", OLD),
            "https://example.in/somePath",
        );
        let mut expected_update = duplicate.clone();
        expected_update.password_value = PasswordString::new(u16s(NEW));
        expected_update.date_password_modified = fx.now();
        let pending = pending_exact("nameofuser", NEW);
        let clean_up = vec![Call::Update(expected_update)];
        fx.save_and_expect(op, pending, &[&duplicate], &u16s(OLD), clean_up);
    }
}

/// `Write_AndUpdatePasswordValuesOnPSLMatch`: a PSL duplicate is updated.
#[test]
fn write_and_update_password_values_on_psl_match() {
    const OLD: &str = "old_password";
    const NEW: &str = "new_password";
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let duplicate = with_url(
            create_pending("nameofuser", OLD, MatchType::PSL),
            "https://www.example.in",
        );
        let mut expected_update = duplicate.clone();
        expected_update.password_value = PasswordString::new(u16s(NEW));
        expected_update.date_password_modified = fx.now();
        let pending = pending_exact("nameofuser", NEW);
        let clean_up = vec![Call::Update(expected_update)];
        fx.save_and_expect(op, pending, &[&duplicate], &u16s(OLD), clean_up);
    }
}

/// `Write_AndDoNotUpdatePasswordValuesOnGroupedMatch`.
#[test]
fn write_and_do_not_update_password_values_on_grouped_match() {
    const OLD: &str = "old_password";
    const NEW: &str = "new_password";
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let grouped = with_url(
            create_pending("nameofuser", OLD, MatchType::GROUPED),
            "https://grouped.example.org",
        );
        let pending = pending_exact("nameofuser", NEW);
        fx.save_and_expect(op, pending, &[&grouped], &u16s(OLD), vec![]);
    }
}

/// `Write_AndUpdatePasswordValuesOnAffiliatedAndGroupedMatch`: an affiliated
/// and grouped match is still updated.
#[test]
fn write_and_update_password_values_on_affiliated_and_grouped_match() {
    const OLD: &str = "old_password";
    const NEW: &str = "new_password";
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let duplicate = with_url(
            create_pending(
                "nameofuser",
                OLD,
                MatchType::AFFILIATED | MatchType::GROUPED,
            ),
            "https://affiliated.example.org",
        );
        let mut expected_update = duplicate.clone();
        expected_update.password_value = PasswordString::new(u16s(NEW));
        expected_update.date_password_modified = fx.now();
        let pending = pending_exact("nameofuser", NEW);
        let clean_up = vec![Call::Update(expected_update)];
        fx.save_and_expect(op, pending, &[&duplicate], &u16s(OLD), clean_up);
    }
}

/// `Write_AndUpdatePasswordValuesOnPSLAndGroupedMatch`: a PSL and grouped
/// match is still updated.
#[test]
fn write_and_update_password_values_on_psl_and_grouped_match() {
    const OLD: &str = "old_password";
    const NEW: &str = "new_password";
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let duplicate = with_url(
            create_pending("nameofuser", OLD, MatchType::PSL | MatchType::GROUPED),
            "https://www.example.in",
        );
        let mut expected_update = duplicate.clone();
        expected_update.password_value = PasswordString::new(u16s(NEW));
        expected_update.date_password_modified = fx.now();
        let pending = pending_exact("nameofuser", NEW);
        let clean_up = vec![Call::Update(expected_update)];
        fx.save_and_expect(op, pending, &[&duplicate], &u16s(OLD), clean_up);
    }
}

/// `Write_UpdatePropagatesBackup`: the backup password is copied to the match.
#[test]
fn write_update_propagates_backup() {
    const OLD: &str = "old_password";
    const NEW: &str = "new_password";
    const BACKUP: &str = "backup_password";
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let mut pending = pending_exact("nameofuser", NEW);
        let clock = fx.clock.clone();
        pending.set_password_backup_note(&u16s(BACKUP), &clock);
        pending.date_password_modified = fx.now() - TimeDelta::from_secs(1);

        let duplicate = with_url(
            create_pending("nameofuser", OLD, MatchType::PSL),
            "https://www.example.in",
        );

        let mut expected_update = duplicate.clone();
        expected_update.password_value = PasswordString::new(u16s(NEW));
        expected_update.set_password_backup_note(&pending.get_password_backup().unwrap(), &clock);
        expected_update.date_password_modified = fx.now();
        let clean_up = vec![Call::Update(expected_update)];
        fx.save_and_expect(op, pending, &[&duplicate], &u16s(OLD), clean_up);
    }
}

/// `Write_UpdateDeletesAllAffectedBackups`: the backups of the matches are
/// deleted when no new backup is given.
#[test]
fn write_update_deletes_all_affected_backups() {
    const OLD: &str = "old_password";
    const NEW: &str = "new_password";
    const BACKUP: &str = "backup_password";
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let mut pending = pending_exact("nameofuser", NEW);
        pending.date_password_modified = fx.now() - TimeDelta::from_secs(1);
        let clock = fx.clock.clone();

        let mut match_1 = with_url(
            create_pending("nameofuser", OLD, MatchType::PSL),
            "https://www.example.in",
        );
        match_1.set_password_backup_note(&u16s(BACKUP), &clock);
        let mut match_2 = with_url(
            create_pending("nameofuser", OLD, MatchType::PSL),
            "https://account.example.in",
        );
        match_2.set_password_backup_note(&u16s(BACKUP), &clock);

        let mut expected_update_1 = match_1.clone();
        expected_update_1.password_value = PasswordString::new(u16s(NEW));
        expected_update_1.delete_password_backup_note();
        expected_update_1.date_password_modified = fx.now();
        let mut expected_update_2 = match_2.clone();
        expected_update_2.password_value = PasswordString::new(u16s(NEW));
        expected_update_2.delete_password_backup_note();
        expected_update_2.date_password_modified = fx.now();
        let clean_up = vec![
            Call::Update(expected_update_1),
            Call::Update(expected_update_2),
        ];
        fx.save_and_expect(op, pending, &[&match_1, &match_2], &u16s(OLD), clean_up);
    }
}

/// `Write_UpdatePropagatesActorPermission`: the actor login permission of the
/// pending form is copied to the match.
#[test]
fn write_update_propagates_actor_permission() {
    const OLD: &str = "old_password";
    const NEW: &str = "new_password";
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let mut pending = pending_exact("nameofuser", NEW);
        pending.actor_login_approved = true;
        pending.date_password_modified = fx.now() - TimeDelta::from_secs(1);

        let duplicate = with_url(
            create_pending("nameofuser", OLD, MatchType::PSL),
            "https://www.example.in",
        );

        let mut expected_update = duplicate.clone();
        expected_update.password_value = PasswordString::new(u16s(NEW));
        expected_update.actor_login_approved = true;
        expected_update.date_password_modified = fx.now();
        let clean_up = vec![Call::Update(expected_update)];
        fx.save_and_expect(op, pending, &[&duplicate], &u16s(OLD), clean_up);
    }
}

/// `Write_UpdateDoesNotDeletePermission`: the actor login permission of the
/// match is kept when the pending form does not have it.
#[test]
fn write_update_does_not_delete_permission() {
    const OLD: &str = "old_password";
    const NEW: &str = "new_password";
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let mut pending = pending_exact("nameofuser", NEW);
        pending.date_password_modified = fx.now() - TimeDelta::from_secs(1);

        let mut duplicate = with_url(
            create_pending("nameofuser", OLD, MatchType::PSL),
            "https://www.example.in",
        );
        duplicate.actor_login_approved = true;

        let mut expected_update = duplicate.clone();
        expected_update.password_value = PasswordString::new(u16s(NEW));
        expected_update.date_password_modified = fx.now();
        let clean_up = vec![Call::Update(expected_update)];
        fx.save_and_expect(op, pending, &[&duplicate], &u16s(OLD), clean_up);
    }
}

/// `Write_AndUpdatePasswordValues_IgnoreNonMatches`: matches that differ in
/// username or password are not updated.
#[test]
fn write_and_update_password_values_ignore_non_matches() {
    const OLD: &str = "old_password";
    const NEW: &str = "new_password";
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let mut pending = pending_exact("nameofuser", OLD);

        let mut different_username = pending.clone();
        different_username.username_value = u16s("someuser");
        let mut different_password = pending.clone();
        different_password.password_value = PasswordString::new(u16s("some_password"));
        let mut empty_username = pending.clone();
        empty_username.username_value.clear();
        let matches = [&different_username, &different_password, &empty_username];

        pending.password_value = PasswordString::new(u16s(NEW));
        fx.save_and_expect(op, pending, &matches, &u16s(OLD), vec![]);
    }
}

/// `FormDataSanitized`: on saving, the form data is sanitized.
#[test]
fn form_data_sanitized() {
    for op in ALL_OPERATIONS {
        let mut fx = Fixture::new();
        let mut pending = pending_exact("nameofuser", "wordToP4a55");
        let mut field = FormFieldData::default();
        field.set_name(u16s("name"));
        field.set_form_control_type(FormControlType::kInputPassword);
        field.set_value(u16s("value"));
        field.set_label(u16s("label"));
        field.set_placeholder(u16s("placeholder"));
        field.set_id_attribute(u16s("id"));
        field.set_name_attribute(u16s("name"));
        field.set_css_classes(u16s("css_classes"));
        pending.form_data.set_fields(vec![field]);

        fx.run(op, pending, &[], &[]);
        let saved = match fx.calls().into_iter().next() {
            Some(Call::Add(form)) | Some(Call::Update(form)) => form,
            Some(Call::UpdateWithKey(form, _)) => *form,
            other => panic!("unexpected call {other:?}"),
        };

        assert_eq!(saved.form_data.fields().len(), 1);
        let saved_field = &saved.form_data.fields()[0];
        assert_eq!(saved_field.name(), &u16s("name")[..]);
        assert_eq!(
            saved_field.form_control_type(),
            FormControlType::kInputPassword
        );
        assert!(saved_field.value().is_empty());
        assert!(saved_field.label().is_empty());
        assert!(saved_field.placeholder().is_empty());
        assert!(saved_field.id_attribute().is_empty());
        assert!(saved_field.name_attribute().is_empty());
        assert!(saved_field.css_classes().is_empty());
    }
}

/// `Blocklist`: sets the right properties and calls the store.
#[test]
fn blocklist() {
    let mut fx = Fixture::new();
    let mut observed = create_observed();
    observed.blocked_by_user = false;
    observed.username_value = u16s("user1");
    observed.username_element = u16s("user");
    observed.password_value = PasswordString::new(u16s("12345"));
    observed.password_element = u16s("password");
    observed.all_alternative_usernames = vec![AlternativeElement {
        value: u16s("user2"),
        field_renderer_id: Default::default(),
        name: u16s("field"),
    }];
    observed.url = gurl("https://www.example.com/foobar");

    let idna = AsciiIdna;
    let rules = RuleList::new(&["com", "org", "example", "in"], &[]);
    let env = UrlEnv::new(&idna, &rules);
    let mut blocklisted =
        make_normalized_blocklisted_form(PasswordFormDigest::from_password_form(&observed), &env);
    blocklisted.date_created = fx.now();

    let result = fx
        .saver
        .blocklist(PasswordFormDigest::from_password_form(&observed));
    assert_eq!(fx.calls(), vec![Call::Add(blocklisted.clone())]);
    assert_eq!(result, blocklisted);
}

/// `Remove`: the call is relayed to the store.
#[test]
fn remove() {
    let mut fx = Fixture::new();
    let form = pending_exact("nameofuser", "wordToP4a55");
    fx.saver.remove(&form);
    assert_eq!(fx.calls(), vec![Call::Remove(form)]);
}

/// `Unblocklist`: the digest is relayed to the store.
#[test]
fn unblocklist_is_relayed() {
    let mut fx = Fixture::new();
    let form = pending_exact("nameofuser", "wordToP4a55");
    fx.saver
        .unblocklist(&PasswordFormDigest::from_password_form(&form));
    assert_eq!(
        fx.calls(),
        vec![Call::Unblocklist(form.signon_realm.clone())]
    );
}

/// `Clone()`: the copy writes to the same store.
#[test]
fn clone_saver_writes_to_the_same_store() {
    let mut fx = Fixture::new();
    let mut copy = fx.saver.clone_saver();
    let form = pending_exact("nameofuser", "wordToP4a55");
    copy.remove(&form);
    assert_eq!(fx.calls(), vec![Call::Remove(form)]);
}
