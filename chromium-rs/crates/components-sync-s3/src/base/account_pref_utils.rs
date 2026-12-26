// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/account_pref_utils.h` and `.cc`.
//!
//! The account-keyed prefs are dictionaries whose keys are the Base64 form of
//! a [`GaiaIdHash`]. Each function reads or changes one entry of such a
//! dictionary.
//!
//! The C++ getters return a pointer into the pref. The Rust getters return an
//! owned copy, because [`PrefService::get_dict`] returns an owned dictionary.

use std::collections::HashSet;

use chromium_base::value::Value;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_signin_s1::gaia_id_hash::GaiaIdHash;

/// `GetAccountKeyedPrefValue`: the value stored for `gaia_id_hash`, if any.
pub fn get_account_keyed_pref_value(
    pref_service: &PrefService,
    pref_path: &str,
    gaia_id_hash: &GaiaIdHash,
) -> Option<Value> {
    pref_service
        .get_dict(pref_path)
        .get(&gaia_id_hash.to_base64())
        .cloned()
}

/// `SetAccountKeyedPrefValue`: stores `value` for `gaia_id_hash`.
pub fn set_account_keyed_pref_value(
    pref_service: &PrefService,
    pref_path: &str,
    gaia_id_hash: &GaiaIdHash,
    value: Value,
) {
    ScopedDictPrefUpdate::new(pref_service, pref_path).get(|dict| {
        dict.insert(gaia_id_hash.to_base64(), value);
    });
}

/// `ClearAccountKeyedPrefValue`: removes the value stored for `gaia_id_hash`.
pub fn clear_account_keyed_pref_value(
    pref_service: &PrefService,
    pref_path: &str,
    gaia_id_hash: &GaiaIdHash,
) {
    ScopedDictPrefUpdate::new(pref_service, pref_path).get(|dict| {
        dict.remove(&gaia_id_hash.to_base64());
    });
}

/// `GetAccountKeyedPrefDictEntry`: the entry `key` of the dictionary stored for
/// `gaia_id_hash`. `None` if there is no such dictionary, or no such entry.
pub fn get_account_keyed_pref_dict_entry(
    pref_service: &PrefService,
    pref_path: &str,
    gaia_id_hash: &GaiaIdHash,
    key: &str,
) -> Option<Value> {
    pref_service
        .get_dict(pref_path)
        .get(&gaia_id_hash.to_base64())
        .and_then(Value::as_dict)
        .and_then(|account_values| account_values.get(key))
        .cloned()
}

/// `SetAccountKeyedPrefDictEntry`. A value stored for `gaia_id_hash` that is
/// not a dictionary is replaced by an empty one, as `Dict::EnsureDict` does.
pub fn set_account_keyed_pref_dict_entry(
    pref_service: &PrefService,
    pref_path: &str,
    gaia_id_hash: &GaiaIdHash,
    key: &str,
    value: Value,
) {
    ScopedDictPrefUpdate::new(pref_service, pref_path).get(|dict| {
        let account_entry = dict
            .entry(gaia_id_hash.to_base64())
            .or_insert_with(|| Value::Dict(Default::default()));
        if account_entry.as_dict().is_none() {
            *account_entry = Value::Dict(Default::default());
        }
        if let Some(account_values) = account_entry.as_dict_mut() {
            account_values.insert(key.to_owned(), value);
        }
    });
}

/// `RemoveAccountKeyedPrefDictEntry`: removes the entry `key` from the
/// dictionary stored for `gaia_id_hash`, if there is one.
pub fn remove_account_keyed_pref_dict_entry(
    pref_service: &PrefService,
    pref_path: &str,
    gaia_id_hash: &GaiaIdHash,
    key: &str,
) {
    ScopedDictPrefUpdate::new(pref_service, pref_path).get(|dict| {
        if let Some(account_values) = dict
            .get_mut(&gaia_id_hash.to_base64())
            .and_then(Value::as_dict_mut)
        {
            account_values.remove(key);
        }
    });
}

/// `KeepAccountKeyedPrefValuesOnlyForUsers`: removes the values of every
/// account that is not in `available_gaia_ids`. The pref is written only if
/// something is removed.
pub fn keep_account_keyed_pref_values_only_for_users(
    pref_service: &PrefService,
    pref_path: &str,
    available_gaia_ids: &[GaiaIdHash],
) {
    let available: HashSet<&GaiaIdHash> = available_gaia_ids.iter().collect();

    let removed_identities: Vec<String> = pref_service
        .get_dict(pref_path)
        .keys()
        .filter(|account_id| !available.contains(&GaiaIdHash::from_base64(account_id)))
        .cloned()
        .collect();
    if !removed_identities.is_empty() {
        ScopedDictPrefUpdate::new(pref_service, pref_path).get(|dict| {
            for account_id in &removed_identities {
                dict.remove(account_id);
            }
        });
    }
}
