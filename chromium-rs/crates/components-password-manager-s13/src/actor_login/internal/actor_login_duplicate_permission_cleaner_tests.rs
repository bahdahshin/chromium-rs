// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the actor login cleanup, ported from
//! `actor_login_duplicate_permission_cleaner_unittest.cc`.
//!
//! The C++ test uses a real password store and an affiliation service. Here the
//! tests deliver the store's replies themselves, with the forms the C++ store
//! would return, so the affiliation service is not needed. The cleanup of
//! password entries and federated permissions is the code under test.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s2::browser::actor_login::actor_login_permission_service::{
    ActorLoginPermissionService, DeletePermissionResult, GrantPermissionResult,
    ListPermissionsResult,
};
use components_password_manager_s2::browser::actor_login::actor_login_types::{
    Credential, CredentialType, FederationDetail,
};
use components_password_manager_s2::browser::actor_login::federated_permission::FederatedPermission;
use components_password_manager_s2::browser::actor_login::internal::actor_login_permission_cleaning_service::ActorLoginPermissionCleaningService;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme, Store};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::to_password_form;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s5::password_manager_metrics_util::histograms;
use url_parse_s1::{gurl, Url};
use url_s3::origin::Origin;

use super::actor_login_permission_cleaning_service_impl::ActorLoginPermissionCleaningServiceImpl;
use crate::test_fakes::FakeStore;

const KIND: &str = "https://example.com/login";
const INVOCATIONS: &str = "PasswordManager.ActorLogin.DuplicatePermissionCleaner.Invocations";
const PASSWORDS_DELETED: &str =
    "PasswordManager.ActorLogin.DuplicatePermissionCleaner.PasswordsDeleted";
const FEDERATED_DELETED: &str =
    "PasswordManager.ActorLogin.DuplicatePermissionCleaner.FederatedDeleted";

fn u(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// The permission service fake. Its `list_permissions_for_embedder_origin()`
/// answers with `permissions` at once. Its `delete_permission()` answers `true`
/// at once, or keeps the callback while `hold_deletes` is set.
#[derive(Default)]
struct FakePermissionService {
    permissions: Vec<FederatedPermission>,
    list_calls: Vec<Origin>,
    deletes: Vec<String>,
    hold_deletes: bool,
    held_deletes: Vec<DeletePermissionResult>,
}

impl KeyedService for FakePermissionService {}

impl ActorLoginPermissionService for FakePermissionService {
    fn list_permissions(
        &mut self,
        _origins: &[components_password_manager_s2::browser::actor_login::actor_login_permission_service::FederatedOrigins],
        _callback: ListPermissionsResult,
    ) {
        crate::test_fakes::not_used("list_permissions")
    }

    fn list_permissions_for_embedder_origin(
        &mut self,
        embedder_origin: &Origin,
        callback: ListPermissionsResult,
    ) {
        self.list_calls.push(embedder_origin.clone());
        callback(self.permissions.clone());
    }

    fn list_all_permissions(&mut self, _callback: ListPermissionsResult) {
        crate::test_fakes::not_used("list_all_permissions")
    }

    fn delete_permission(
        &mut self,
        _embedder_origin: &Origin,
        display_name: &str,
        callback: DeletePermissionResult,
    ) {
        self.deletes.push(display_name.to_owned());
        if self.hold_deletes {
            self.held_deletes.push(callback);
        } else {
            callback(true);
        }
    }

    fn grant_permission(
        &mut self,
        _permission: &FederatedPermission,
        _callback: GrantPermissionResult,
    ) {
        crate::test_fakes::not_used("grant_permission")
    }
}

/// The objects of one test. There is one profile store and no account store.
struct Harness {
    store: Rc<FakeStore>,
    permissions: Rc<RefCell<FakePermissionService>>,
    service: ActorLoginPermissionCleaningServiceImpl,
    origin: Origin,
}

impl Harness {
    fn new() -> Self {
        let store = Rc::new(FakeStore::default());
        let permissions = Rc::new(RefCell::new(FakePermissionService::default()));
        let dyn_permissions: Rc<RefCell<dyn ActorLoginPermissionService>> = permissions.clone();
        let dyn_store: Rc<dyn components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface> = store.clone();
        let service =
            ActorLoginPermissionCleaningServiceImpl::new(dyn_permissions, Some(dyn_store), None);
        Self {
            store,
            permissions,
            service,
            origin: Origin::create(&Url::default(), &gurl(KIND)),
        }
    }

    /// The digest that the cleanup asks the store for: the origin of the request.
    fn digest(signon_realm: &str) -> PasswordFormDigest {
        PasswordFormDigest::new(Scheme::Html, signon_realm.to_owned(), gurl(signon_realm))
    }

    /// The store answers the newest `GetLogins()` for `signon_realm` with `forms`.
    fn reply(&self, signon_realm: &str, forms: Vec<PasswordForm>) {
        let consumer = self
            .store
            .newest_consumer_for(&Self::digest(signon_realm))
            .expect("GetLogins was called")
            .upgrade()
            .expect("the cleaner is alive");
        let stored = components_password_manager_s4::browser::password_store::password_form_converters::from_password_forms(forms);
        consumer.on_get_password_store_results_or_error_from(&*self.store, Ok(stored));
    }

    /// `ClearConflictingPermissions()`: returns whether the done callback ran.
    fn clear(&mut self, credential: &Credential, check_federated: bool) -> Rc<Cell<bool>> {
        let done = Rc::new(Cell::new(false));
        let done_flag = done.clone();
        self.service.clear_conflicting_permissions(
            credential,
            check_federated,
            Box::new(move || done_flag.set(true)),
        );
        done
    }

    /// The usernames of the forms that were updated, each with its approval.
    fn updated(&self) -> Vec<(String, bool)> {
        self.store
            .update_login_calls
            .borrow()
            .iter()
            .map(to_password_form)
            .map(|form| {
                (
                    String::from_utf16_lossy(&form.username_value),
                    form.actor_login_approved,
                )
            })
            .collect()
    }
}

fn password_form(
    signon_realm: &str,
    url: &str,
    username: &str,
    match_type: MatchType,
    approved: bool,
) -> PasswordForm {
    PasswordForm {
        url: gurl(url),
        signon_realm: signon_realm.to_owned(),
        username_value: u(username),
        password_value: PasswordString::new(u("pass")),
        actor_login_approved: approved,
        match_type: Some(match_type),
        in_store: Store::PROFILE_STORE,
        ..PasswordForm::default()
    }
}

fn password_credential(origin: &Origin, username: &str, signon_realm: &str) -> Credential {
    Credential {
        id: Default::default(),
        username: username.to_owned(),
        source_site_or_app: String::new(),
        signon_realm: signon_realm.to_owned(),
        request_origin: origin.clone(),
        display_origin: String::new(),
        credential_type: CredentialType::Password,
        immediately_available_to_login: false,
        has_persistent_permission: false,
        federation_detail: None,
    }
}

fn federated_credential(origin: &Origin, username: &str) -> Credential {
    Credential {
        credential_type: CredentialType::Federated,
        federation_detail: Some(FederationDetail {
            account_id: "excluded_id".to_owned(),
            ..FederationDetail::default()
        }),
        ..password_credential(origin, username, "")
    }
}

fn permission(email: &str, account_id: &str, embedder: &Origin) -> FederatedPermission {
    FederatedPermission {
        chosen_account_id: account_id.to_owned(),
        chosen_account_email: email.to_owned(),
        rp_embedder_origin: embedder.clone(),
        ..FederatedPermission::default()
    }
}

/// The two permissions of the federated tests: the excluded account, which is
/// kept, and another account, which is deleted.
fn excluded_and_other_permissions(origin: &Origin, excluded: &str) -> Vec<FederatedPermission> {
    vec![
        permission(excluded, "excluded_id", origin),
        permission("other@example.com", "other_id", origin),
    ]
}

fn assert_histogram(name: &str, sample: i64) {
    assert_eq!(histograms().total(name), 1, "one sample of {name}");
    assert_eq!(
        histograms().count(name, sample),
        1,
        "sample {sample} of {name}"
    );
}

#[test]
fn keeps_excluded_password_permission_and_its_federated_match_if_password_saved() {
    let mut h = Harness::new();
    let exclude = "user1@gmail.com";
    let realm = "https://example.com/";
    let form1 = password_form(realm, KIND, exclude, MatchType::EXACT, true);
    let form2 = password_form(realm, KIND, "user2", MatchType::EXACT, true);
    h.permissions.borrow_mut().permissions = vec![
        permission(exclude, "old_id", &h.origin),
        permission("new@example.com", "new_id", &h.origin),
    ];
    let credential = password_credential(&h.origin, exclude, realm);
    let done = h.clear(&credential, true);
    h.reply(realm, vec![form1, form2]);
    assert!(done.get());
    assert_eq!(
        h.permissions.borrow().deletes,
        vec!["new@example.com".to_owned()]
    );
    assert_eq!(h.updated(), vec![("user2".to_owned(), false)]);
    assert_histogram(INVOCATIONS, 1);
    assert_histogram(PASSWORDS_DELETED, 1);
    assert_histogram(FEDERATED_DELETED, 1);
}

#[test]
fn keeps_federated_permission_and_password_exact_match_if_federated_saved() {
    let mut h = Harness::new();
    let excluded = "user1@gmail.com";
    let realm = "https://example.com/";
    let affiliated_realm = "https://affiliated.com/";
    let exact = password_form(realm, KIND, excluded, MatchType::EXACT, true);
    let affiliated = password_form(
        affiliated_realm,
        "https://affiliated.com/login",
        excluded,
        MatchType::AFFILIATED,
        true,
    );
    h.permissions.borrow_mut().permissions = excluded_and_other_permissions(&h.origin, excluded);
    let credential = federated_credential(&h.origin, excluded);
    let done = h.clear(&credential, true);
    h.reply(realm, vec![exact, affiliated]);
    assert!(done.get());
    assert_eq!(
        h.permissions.borrow().deletes,
        vec!["other@example.com".to_owned()]
    );
    // The exact match is kept, the affiliated match is cleared.
    assert_eq!(h.updated(), vec![(excluded.to_owned(), false)]);
    assert_eq!(
        h.store.update_login_calls.borrow()[0].signon_realm,
        affiliated_realm
    );
}

#[test]
fn keeps_federated_permission_and_password_affiliated_match_if_federated_saved() {
    let mut h = Harness::new();
    let excluded = "user1@gmail.com";
    let realm = "https://example.com/";
    let affiliated_realm = "https://affiliated.com/";
    let affiliated = password_form(
        affiliated_realm,
        "https://example.com/login",
        excluded,
        MatchType::AFFILIATED,
        true,
    );
    h.permissions.borrow_mut().permissions = excluded_and_other_permissions(&h.origin, excluded);
    let credential = federated_credential(&h.origin, excluded);
    let done = h.clear(&credential, true);
    h.reply(realm, vec![affiliated]);
    assert!(done.get());
    assert_eq!(
        h.permissions.borrow().deletes,
        vec!["other@example.com".to_owned()]
    );
    // With no exact match, the affiliated match of the same account is kept.
    assert!(h.updated().is_empty());
}

#[test]
fn clears_same_username_different_signon_realm_password_credential() {
    let mut h = Harness::new();
    let excluded_realm = "https://example.com/";
    let other_realm = "https://affiliated.com/";
    let exact = password_form(excluded_realm, KIND, "user1", MatchType::EXACT, true);
    let affiliated = password_form(
        other_realm,
        "https://affiliated.com/login",
        "user1",
        MatchType::AFFILIATED,
        true,
    );
    let credential = password_credential(&h.origin, "user1", excluded_realm);
    let done = h.clear(&credential, true);
    h.reply(excluded_realm, vec![exact, affiliated]);
    assert!(done.get());
    assert_eq!(h.updated(), vec![("user1".to_owned(), false)]);
    assert_eq!(
        h.store.update_login_calls.borrow()[0].signon_realm,
        other_realm
    );
}

#[test]
fn does_not_touch_psl_and_grouped_matches() {
    let mut h = Harness::new();
    let realm = "https://example.com/";
    let psl = password_form(
        "https://psl.example.com/",
        "https://psl.example.com/login",
        "user2",
        MatchType::PSL,
        true,
    );
    let grouped = password_form(
        "https://grouped.com/",
        "https://grouped.com/login",
        "user2",
        MatchType::GROUPED,
        true,
    );
    let credential = password_credential(&h.origin, "user1", realm);
    let done = h.clear(&credential, true);
    h.reply(realm, vec![psl, grouped]);
    assert!(done.get());
    assert!(h.store.update_login_calls.borrow().is_empty());
}

#[test]
fn service_destroyed_while_update_logins_in_flight() {
    let mut h = Harness::new();
    let realm = "https://example.com/";
    let form1 = password_form(realm, KIND, "user1@gmail.com", MatchType::EXACT, true);
    let form2 = password_form(realm, KIND, "user2@gmail.com", MatchType::EXACT, true);
    h.store.hold_updates.set(true);
    let credential = password_credential(&h.origin, "user1@gmail.com", realm);
    let done = h.clear(&credential, false);
    h.reply(realm, vec![form1, form2]);
    // The update is in flight: the service goes away, then the update finishes.
    h.service.shutdown();
    drop(h.service);
    let completions: Vec<_> = h
        .store
        .held_update_completions
        .borrow_mut()
        .drain(..)
        .collect();
    for completion in completions {
        completion();
    }
    assert!(!done.get());
}

#[test]
fn service_destroyed_while_delete_permission_in_flight() {
    let mut h = Harness::new();
    let realm = "https://example.com/";
    h.permissions.borrow_mut().permissions =
        vec![permission("other@example.com", "other_id", &h.origin)];
    h.permissions.borrow_mut().hold_deletes = true;
    let credential = password_credential(&h.origin, "user1@gmail.com", realm);
    let done = h.clear(&credential, true);
    h.reply(realm, Vec::new());
    assert!(!done.get());
    assert_eq!(
        h.permissions.borrow().deletes,
        vec!["other@example.com".to_owned()]
    );
    h.service.shutdown();
    drop(h.service);
    let held: Vec<_> = h.permissions.borrow_mut().held_deletes.drain(..).collect();
    for callback in held {
        callback(true);
    }
    assert!(!done.get());
}

#[test]
fn shutdown_clears_store_and_ignores_post_shutdown_calls() {
    let mut h = Harness::new();
    let realm = "https://example.com/";
    let credential = password_credential(&h.origin, "user1@gmail.com", realm);
    h.service.shutdown();
    let done = h.clear(&credential, true);
    assert!(!done.get());
    assert!(h.permissions.borrow().list_calls.is_empty());
}
