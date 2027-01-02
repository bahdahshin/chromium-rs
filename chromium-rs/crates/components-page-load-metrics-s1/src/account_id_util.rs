// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_manager/account_id_util.{h,cc}`.
//!
//! The C++ stores the fields of an `AccountId` in a `base::DictValue`. Here the
//! dictionary is a `chromium_base::value::Dict`. The C++ `NOTREACHED()` for an
//! account type text that is not known is a panic.

use chromium_base::value::{Dict, Value};
use components_user_manager_s1::account_id::{
    account_type_to_string, string_to_account_type, AccountId, AccountType,
};
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `kCanonicalEmail`: key of canonical e-mail value.
pub const CANONICAL_EMAIL: &str = "email";

/// `kGAIAIdKey`: key of obfuscated GAIA id value.
pub const GAIA_ID_KEY: &str = "gaia_id";

/// `kAccountTypeKey`: key of account type.
pub const ACCOUNT_TYPE_KEY: &str = "account_type";

/// The string value of `key` in `dict`, if it is a string.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// `AccountId::StringToAccountType`, where the C++ has `NOTREACHED()` for a text
/// that is not a known account type.
fn string_to_account_type_checked(account_type_string: &str) -> AccountType {
    match string_to_account_type(account_type_string) {
        Some(account_type) => account_type,
        None => panic!("NOTREACHED: unknown account type text"),
    }
}

/// Attempts to construct `AccountId` based on provided `dict`.
/// Resulting `AccountId` is not guaranteed to be fully resolved.
pub fn load_account_id(dict: &Dict) -> Option<AccountId> {
    let email = find_string(dict, CANONICAL_EMAIL);
    let gaia_id = find_string(dict, GAIA_ID_KEY);
    let mut account_type = AccountType::Google;
    if let Some(account_type_string) = find_string(dict, ACCOUNT_TYPE_KEY) {
        account_type = string_to_account_type_checked(account_type_string);
    }

    match account_type {
        AccountType::Google => {
            if email.is_some() || gaia_id.is_some() {
                return Some(AccountId::from_user_email_gaia_id(
                    email.unwrap_or(""),
                    GaiaId::new(gaia_id.unwrap_or("").to_owned()),
                ));
            }
            None
        }
        AccountType::Unknown => panic!("NOTREACHED: Unknown account type"),
    }
}

/// Returns true if `account_id` matches the data in the dict.
/// Note that match by id takes precedence over matching by e-mail.
pub fn account_id_matches(account_id: &AccountId, dict: &Dict) -> bool {
    if account_id.get_account_type() != AccountType::Unknown {
        if let Some(account_type) = find_string(dict, ACCOUNT_TYPE_KEY) {
            if account_id.get_account_type() != string_to_account_type_checked(account_type) {
                return false;
            }
        }
    }

    // C++ note: if the gaia id is present but doesn't match,
    // this function should likely be returning false, even if the e-mail
    // matches.
    match account_id.get_account_type() {
        AccountType::Google => {
            if let Some(gaia_id) = find_string(dict, GAIA_ID_KEY) {
                if *account_id.get_gaia_id() == GaiaId::new(gaia_id.to_owned()) {
                    return true;
                }
            }
        }
        AccountType::Unknown => {}
    }

    if let Some(email) = find_string(dict, CANONICAL_EMAIL) {
        if account_id.get_user_email() == email {
            return true;
        }
    }
    false
}

/// Stores data relevant to `account_id` to `dict`.
pub fn store_account_id(account_id: &AccountId, dict: &mut Dict) {
    if !account_id.get_user_email().is_empty() {
        dict.insert(
            CANONICAL_EMAIL.to_owned(),
            Value::String(account_id.get_user_email().to_owned()),
        );
    }

    match account_id.get_account_type() {
        AccountType::Google => {
            if !account_id.get_gaia_id().empty() {
                dict.insert(
                    GAIA_ID_KEY.to_owned(),
                    Value::String(account_id.get_gaia_id().as_str().to_owned()),
                );
            }
        }
        AccountType::Unknown => return,
    }

    dict.insert(
        ACCOUNT_TYPE_KEY.to_owned(),
        Value::String(account_type_to_string(account_id.get_account_type()).to_owned()),
    );
}

#[cfg(test)]
mod tests;
