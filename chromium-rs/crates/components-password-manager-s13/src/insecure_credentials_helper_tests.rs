// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the insecure credentials helper, ported from
//! `insecure_credentials_helper_unittest.cc`.

use std::rc::Rc;

use components_password_manager_s4::browser::password_form::{
    InsecureType, InsecurityMetadata, IsMuted, PasswordForm, Scheme, TriggerBackendNotification,
};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_forms, to_password_form,
};
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s6::password_reuse_detector::MatchingReusedCredential;
use url_parse_s1::gurl;

use crate::insecure_credentials_helper::{add_phished_credentials, remove_phished_credentials};
use crate::test_fakes::FakeStore;

/// `CreateForm()`: a form whose URL is `signon_realm`.
fn create_form(signon_realm: &str, username: &str, password: &str) -> PasswordForm {
    PasswordForm {
        signon_realm: signon_realm.to_owned(),
        url: gurl(signon_realm),
        username_value: username.encode_utf16().collect(),
        password_value:
            components_password_manager_s1::browser::password_string::PasswordString::new(
                password.encode_utf16().collect(),
            ),
        ..PasswordForm::default()
    }
}

/// `MakeCredential()`.
fn make_credential(signon_realm: &str, username: &str) -> MatchingReusedCredential {
    MatchingReusedCredential::new(
        signon_realm.to_owned(),
        gurl(signon_realm),
        username.encode_utf16().collect(),
        Default::default(),
    )
}

/// The phished mark that the helper sets. The time is checked against the time
/// of the update, since it is `Time::Now()` in the C++ test.
fn phished_metadata() -> InsecurityMetadata {
    InsecurityMetadata::new(
        chromium_base::time::Time::default(),
        IsMuted(false),
        TriggerBackendNotification(false),
    )
}

/// The digest of the `GetLogins()` that the helper makes for `signon_realm`.
fn digest(signon_realm: &str) -> PasswordFormDigest {
    PasswordFormDigest::new(Scheme::Html, signon_realm.to_owned(), gurl(signon_realm))
}

/// `ExpectGetLogins()`: checks that the helper asked for the logins of `signon_realm`
/// once.
fn assert_get_logins(store: &FakeStore, signon_realm: &str) {
    assert_eq!(store.get_logins_count_for(&digest(signon_realm)), 1);
}

/// `SimulateStoreRepliedWithResults()`: the store answers the newest request of
/// `signon_realm` with `forms`.
fn simulate_store_replied(store: &FakeStore, signon_realm: &str, forms: &[PasswordForm]) {
    let consumer = store
        .newest_consumer_for(&digest(signon_realm))
        .expect("GetLogins was called")
        .upgrade()
        .expect("the helper is alive");
    consumer.on_get_password_store_results_or_error_from(
        store,
        Ok(from_password_forms(forms.to_vec())),
    );
}

/// The forms of the `UpdateLogin()` calls, as password forms.
fn updates(store: &FakeStore) -> Vec<PasswordForm> {
    store
        .update_login_calls
        .borrow()
        .iter()
        .map(to_password_form)
        .collect()
}

/// `UpdateLogin(EqStoredCredential(expected))`: `expected` must be among the updates.
/// Its phished time is taken from the update, since the helper uses the current time.
fn assert_updated(store: &FakeStore, mut expected: PasswordForm) {
    let found = updates(store).into_iter().any(|update| {
        if let Some(metadata) = update.password_issues.get(&InsecureType::Phished) {
            if let Some(expected_metadata) =
                expected.password_issues.get_mut(&InsecureType::Phished)
            {
                expected_metadata.create_time = metadata.create_time;
            }
        }
        update == expected
    });
    assert!(found, "no UpdateLogin matches {expected:?}");
}

/// `UpdateLogin` is not called.
fn assert_no_update(store: &FakeStore) {
    assert!(store.update_login_calls.borrow().is_empty());
}

fn fresh_store() -> (Rc<FakeStore>, Rc<dyn PasswordStoreInterface>) {
    let store = Rc::new(FakeStore::default());
    let dynamic: Rc<dyn PasswordStoreInterface> = store.clone();
    (store, dynamic)
}

#[test]
fn update_login_called_for_the_right_form_add() {
    let (store, dynamic) = fresh_store();
    let forms = vec![
        create_form("http://example.com", "username1", ""),
        create_form("http://example.com", "username2", ""),
        create_form("http://foo.com", "username2", ""),
    ];
    let mut expected_form = forms[0].clone();
    expected_form
        .password_issues
        .insert(InsecureType::Phished, phished_metadata());
    add_phished_credentials(
        &dynamic,
        &make_credential("http://example.com", "username1"),
    );
    assert_get_logins(&store, "http://example.com");
    simulate_store_replied(&store, "http://example.com", &forms);
    assert_updated(&store, expected_form);
    assert_eq!(store.update_login_calls.borrow().len(), 1);
}

#[test]
fn update_login_called_for_the_right_form_remove() {
    let (store, dynamic) = fresh_store();
    let mut forms = vec![
        create_form("http://example.com", "username1", ""),
        create_form("http://example.com", "username2", ""),
        create_form("http://foo.com", "username2", ""),
    ];
    forms[0]
        .password_issues
        .insert(InsecureType::Phished, phished_metadata());
    remove_phished_credentials(
        &dynamic,
        &make_credential("http://example.com", "username1"),
    );
    assert_get_logins(&store, "http://example.com");
    simulate_store_replied(&store, "http://example.com", &forms);
    assert_updated(&store, create_form("http://example.com", "username1", ""));
    assert_eq!(store.update_login_calls.borrow().len(), 1);
}

#[test]
fn update_login_called_for_all_matching_forms_add() {
    let (store, dynamic) = fresh_store();
    add_phished_credentials(&dynamic, &make_credential("http://example.com", "username"));
    assert_get_logins(&store, "http://example.com");
    let mut expected_first = create_form("http://example.com", "username", "password1");
    expected_first
        .password_issues
        .insert(InsecureType::Phished, phished_metadata());
    let mut expected_second = create_form("http://example.com", "username", "password2");
    expected_second
        .password_issues
        .insert(InsecureType::Phished, phished_metadata());
    simulate_store_replied(
        &store,
        "http://example.com",
        &[
            create_form("http://example.com", "username", "password1"),
            create_form("http://example.com", "username", "password2"),
        ],
    );
    assert_eq!(store.update_login_calls.borrow().len(), 2);
    assert_updated(&store, expected_first);
    assert_updated(&store, expected_second);
}

#[test]
fn update_login_called_for_all_matching_forms_remove() {
    let (store, dynamic) = fresh_store();
    let mut forms = vec![
        create_form("http://example.com", "username", "password1"),
        create_form("http://example.com", "username", "password2"),
        create_form("http://foo.com", "username", "password2"),
    ];
    forms[0]
        .password_issues
        .insert(InsecureType::Phished, phished_metadata());
    forms[1]
        .password_issues
        .insert(InsecureType::Phished, phished_metadata());
    remove_phished_credentials(&dynamic, &make_credential("http://example.com", "username"));
    assert_get_logins(&store, "http://example.com");
    simulate_store_replied(&store, "http://example.com", &forms);
    assert_eq!(store.update_login_calls.borrow().len(), 2);
    assert_updated(
        &store,
        create_form("http://example.com", "username", "password2"),
    );
    assert_updated(
        &store,
        create_form("http://example.com", "username", "password1"),
    );
}

#[test]
fn update_called_only_if_issue_was_not_phished_before_add() {
    let (store, dynamic) = fresh_store();
    let mut forms = vec![
        create_form("http://example.com", "username1", ""),
        create_form("http://example.com", "username2", ""),
    ];
    add_phished_credentials(
        &dynamic,
        &make_credential("http://example.com", "username1"),
    );
    assert_get_logins(&store, "http://example.com");
    // An entry for the phished mark that is already set (without a time) is
    // not changed again.
    forms[0]
        .password_issues
        .insert(InsecureType::Phished, InsecurityMetadata::default());
    simulate_store_replied(&store, "http://example.com", &forms);
    assert_no_update(&store);
}

#[test]
fn update_called_only_if_issue_was_phished_before_remove() {
    let (store, dynamic) = fresh_store();
    let forms = vec![
        create_form("http://example.com", "username1", ""),
        create_form("http://example.com", "username2", ""),
    ];
    remove_phished_credentials(
        &dynamic,
        &make_credential("http://example.com", "username1"),
    );
    assert_get_logins(&store, "http://example.com");
    simulate_store_replied(&store, "http://example.com", &forms);
    assert_no_update(&store);
}
