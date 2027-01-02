// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `account_id_util`, ported from `account_id_util_unittest.cc`.

use chromium_base::value::{Dict, Value};
use components_user_manager_s1::account_id::{AccountId, AccountType};
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::*;

const USER_EMAIL: &str = "default_account@gmail.com";
const OTHER_EMAIL: &str = "renamed_account@gmail.com";
const GAIA_ID: &str = "fake-gaia-id";

fn gaia_id() -> GaiaId {
    GaiaId::new(GAIA_ID.to_owned())
}

/// The dictionary that `DictValue().Set(...)` builds in the C++ tests.
fn dict(entries: &[(&str, &str)]) -> Dict {
    entries
        .iter()
        .map(|(key, value)| (key.to_string(), Value::String(value.to_string())))
        .collect()
}

#[test]
fn load_google_account_with_gaia_id() {
    let dict = dict(&[
        ("account_type", "google"),
        ("email", USER_EMAIL),
        ("gaia_id", GAIA_ID),
    ]);
    let result = load_account_id(&dict).expect("account id is loaded");
    assert!(result.is_valid());
    assert_eq!(result.get_account_type(), AccountType::Google);
    assert_eq!(result.get_user_email(), USER_EMAIL);
    assert!(result.has_account_id_key());
    assert_eq!(*result.get_gaia_id(), gaia_id());
}

#[test]
fn load_google_account_without_gaia_id() {
    let dict = dict(&[("account_type", "google"), ("email", USER_EMAIL)]);
    let result = load_account_id(&dict).expect("account id is loaded");
    assert!(result.is_valid());
    assert_eq!(result.get_account_type(), AccountType::Google);
    assert_eq!(result.get_user_email(), USER_EMAIL);
    assert!(!result.has_account_id_key());
}

// The C++ test is DISABLED_ on Linux. It is run here as a should-panic test.
#[test]
#[should_panic]
fn load_unknown_account() {
    let dict = dict(&[
        ("account_type", "unknown"),
        ("email", USER_EMAIL),
        ("gaia_id", GAIA_ID),
    ]);
    let _ = load_account_id(&dict);
}

#[test]
fn load_account_email_only() {
    let dict = dict(&[("email", USER_EMAIL)]);
    let result = load_account_id(&dict).expect("account id is loaded");
    assert!(result.is_valid());
    // Assume that accounts are Google accounts by default.
    assert_eq!(result.get_account_type(), AccountType::Google);
    assert_eq!(result.get_user_email(), USER_EMAIL);
    assert!(!result.has_account_id_key());
}

#[test]
fn match_by_correct_email() {
    let dict = dict(&[
        ("account_type", "google"),
        ("email", USER_EMAIL),
        ("gaia_id", GAIA_ID),
    ]);
    let id = AccountId::from_user_email(USER_EMAIL);
    assert!(account_id_matches(&id, &dict));
}

#[test]
fn match_by_incorrect_email() {
    let dict = dict(&[
        ("account_type", "google"),
        ("email", USER_EMAIL),
        ("gaia_id", GAIA_ID),
    ]);
    let id = AccountId::from_user_email(OTHER_EMAIL);
    assert!(!account_id_matches(&id, &dict));
}

#[test]
fn match_by_gaia_id_same_email() {
    let dict = dict(&[
        ("account_type", "google"),
        ("email", USER_EMAIL),
        ("gaia_id", GAIA_ID),
    ]);
    let id = AccountId::from_user_email_gaia_id(USER_EMAIL, gaia_id());
    assert!(account_id_matches(&id, &dict));
}

#[test]
fn match_by_gaia_id_other_email() {
    let dict = dict(&[
        ("account_type", "google"),
        ("email", USER_EMAIL),
        ("gaia_id", GAIA_ID),
    ]);
    let id = AccountId::from_user_email_gaia_id(OTHER_EMAIL, gaia_id());
    assert!(account_id_matches(&id, &dict));
}

#[test]
fn match_by_email_only() {
    let dict = dict(&[("email", USER_EMAIL)]);
    let id = AccountId::from_user_email(USER_EMAIL);
    assert!(account_id_matches(&id, &dict));
}

#[test]
fn store_email_only() {
    let id = AccountId::from_user_email(USER_EMAIL);
    let mut dict = Dict::new();
    store_account_id(&id, &mut dict);
    assert_eq!(dict.get("account_type"), None);
    assert_eq!(dict.get("email").and_then(Value::as_str), Some(USER_EMAIL));
    assert_eq!(dict.get("gaia_id"), None);
}

#[test]
fn store_google_account() {
    let id = AccountId::from_user_email_gaia_id(USER_EMAIL, gaia_id());
    let mut dict = Dict::new();
    store_account_id(&id, &mut dict);
    assert_eq!(
        dict.get("account_type").and_then(Value::as_str),
        Some("google")
    );
    assert_eq!(dict.get("email").and_then(Value::as_str), Some(USER_EMAIL));
    assert_eq!(dict.get("gaia_id").and_then(Value::as_str), Some(GAIA_ID));
}
