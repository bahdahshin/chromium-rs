// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/signin_prefs_accessor.{h,cc}`.
//!
//! The privileged accessor for the single-account dictionary
//! (`signin.accounts_metadata_dict`) and the multi-account list
//! (`signin.multiple_accounts_metadata_list`). Every key-based read, write and
//! clear is checked against [`SigninPrefsRegistry`]. The C++ `CHECK`s are
//! `assert!`s here, so a failed check panics.
//!
//! Differences from the C++:
//! - `GetAccountPrefsDict()` and `GetMultipleAccountsPrefsList()` return a
//!   copy. The C++ returns a reference into the pref store, which the Rust
//!   pref service does not give out.
//! - A pref that is not a dictionary or list is read as empty, as the C++
//!   `PrefService::GetDict` does. `PrefService::get_dict` in this tree panics
//!   on that, so this port reads the value and checks its type itself.
//! - `PassKey` is the token of [`crate::signin_prefs_registry`]. The C++ key
//!   also admits `SigninPrefs` and the internals handler. `SigninPrefs` is in
//!   `components-signin-s8`, which is not ported yet, so this port does not
//!   have those callers.
//! - `ScopedDictPrefUpdate` and `ScopedListPrefUpdate` take a closure in Rust
//!   (`get`), which holds the update for the length of the closure.
//! - The destructor is `= default` in the C++, so no `Drop` impl is written.
//! - The copy constructor is deleted in the C++, and the type is not `Clone`.

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_base::value::{Dict, List, Value};
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s1::ValueType;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::{ScopedDictPrefUpdate, ScopedListPrefUpdate};
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use components_signin_s4::signin_prefs_keys as keys;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::signin_prefs_registry::{PassKey, PrefDescriptor, SigninPrefsRegistry};

/// `kSigninAccountPrefs`: the dictionary of single-account metadata, keyed by
/// individual `GaiaId`s.
const SIGNIN_ACCOUNT_PREFS: &str = "signin.accounts_metadata_dict";

/// `kMultipleAccountsMetadataList`: metadata keyed by a sorted set of at least
/// two distinct `GaiaId`s. Each entry is
/// `{ "gaia_ids": [...], "prefs": { ... } }`.
const MULTIPLE_ACCOUNTS_METADATA_LIST: &str = "signin.multiple_accounts_metadata_list";

/// `kMultiAccountGaiaIdsKey`.
const MULTI_ACCOUNT_GAIA_IDS_KEY: &str = "gaia_ids";

/// `kMultiAccountPrefsKey`.
const MULTI_ACCOUNT_PREFS_KEY: &str = "prefs";

/// `CHECK`: panics with `what` if `value` is `None`.
#[track_caller]
fn must<T>(value: Option<T>, what: &str) -> T {
    match value {
        Some(value) => value,
        None => panic!("CHECK failed: {what}"),
    }
}

/// `FormatPrefPathForCheck`.
fn format_pref_path_for_check(parents: &[&str], key: &str) -> String {
    if parents.is_empty() {
        return key.to_string();
    }
    format!("{}/{key}", parents.join("/"))
}

/// `RequireRegisteredPref`: the descriptor for `(parents, key)`. Panics if the
/// pref is not registered in the scope that was asked for.
#[track_caller]
fn require_registered_pref(
    pass_key: PassKey,
    parents: &[&str],
    key: &str,
    expected_is_multiple_accounts: bool,
) -> &'static PrefDescriptor {
    let (found, other_scope) = if expected_is_multiple_accounts {
        (
            SigninPrefsRegistry::find_multiple_accounts(pass_key, parents, key),
            SigninPrefsRegistry::find(pass_key, parents, key),
        )
    } else {
        (
            SigninPrefsRegistry::find(pass_key, parents, key),
            SigninPrefsRegistry::find_multiple_accounts(pass_key, parents, key),
        )
    };
    match found {
        Some(pref_def) => pref_def,
        None if other_scope.is_some() => panic!(
            "Scope mismatch for SigninPrefs key: {}",
            format_pref_path_for_check(parents, key)
        ),
        None => panic!(
            "Unregistered SigninPrefs key: {}",
            format_pref_path_for_check(parents, key)
        ),
    }
}

/// `CheckRegisteredPrefType`.
#[track_caller]
fn check_registered_pref_type(
    pass_key: PassKey,
    parents: &[&str],
    key: &str,
    expected_type: ValueType,
    expected_is_timestamp: bool,
    expected_is_multiple_accounts: bool,
) {
    let pref_def = require_registered_pref(pass_key, parents, key, expected_is_multiple_accounts);
    assert!(
        pref_def.value_type == expected_type,
        "Type mismatch for SigninPrefs key: {}",
        format_pref_path_for_check(parents, key)
    );
    assert!(
        pref_def.is_timestamp == expected_is_timestamp,
        "Timestamp mismatch for SigninPrefs key: {}",
        format_pref_path_for_check(parents, key)
    );
}

/// `base::DictValue::FindInt`: only an integer value counts.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    match dict.get(key) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

/// `base::DictValue::FindBool`: only a boolean value counts.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    match dict.get(key) {
        Some(Value::Bool(value)) => Some(*value),
        _ => None,
    }
}

/// `base::DictValue::FindDict`.
fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key).and_then(Value::as_dict)
}

/// `base::DictValue::FindDict`, mutable.
fn find_dict_mut<'a>(dict: &'a mut Dict, key: &str) -> Option<&'a mut Dict> {
    dict.get_mut(key).and_then(Value::as_dict_mut)
}

/// `base::DictValue::FindList`.
fn find_list<'a>(dict: &'a Dict, key: &str) -> Option<&'a List> {
    dict.get(key).and_then(Value::as_list)
}

/// `base::DictValue::EnsureDict`: the dictionary at `key`. A value that is not
/// a dictionary is replaced by an empty one.
fn ensure_dict<'a>(dict: &'a mut Dict, key: &str) -> &'a mut Dict {
    let slot = dict
        .entry(key.to_string())
        .or_insert_with(|| Value::Dict(Dict::new()));
    if !matches!(slot, Value::Dict(_)) {
        *slot = Value::Dict(Dict::new());
    }
    let Value::Dict(nested) = slot else {
        unreachable!("the slot was just made a dictionary");
    };
    nested
}

/// `EnsureNestedDict`: the dictionary at `parents`, created where missing.
fn ensure_nested_dict<'a>(mut dict: &'a mut Dict, parents: &[&str]) -> &'a mut Dict {
    for parent in parents {
        dict = ensure_dict(dict, parent);
    }
    dict
}

/// `FindNestedDict`: the dictionary at `parents`, or `None` if one of them is
/// missing.
fn find_nested_dict<'a>(dict: Option<&'a Dict>, parents: &[&str]) -> Option<&'a Dict> {
    let mut dict = dict;
    for parent in parents {
        dict = find_dict(dict?, parent);
    }
    dict
}

/// The dictionary at `parents`, for a write that must find it (`CHECK`).
#[track_caller]
fn require_nested_dict_mut<'a>(mut dict: Option<&'a mut Dict>, parents: &[&str]) -> &'a mut Dict {
    for parent in parents {
        let current = must(dict, "dictionary on the path of a registered pref");
        dict = find_dict_mut(current, parent);
    }
    must(dict, "dictionary on the path of a registered pref")
}

/// `IncrementIntInDict`: adds one to the integer at `key`, clamped at the
/// maximum, and returns the new value.
fn increment_int_in_dict(dict: &mut Dict, key: &str) -> i32 {
    let new_value = find_int(dict, key).unwrap_or(0).saturating_add(1);
    dict.insert(key.to_string(), Value::Int(new_value));
    new_value
}

/// `ValidateMultipleAccountsKey`.
#[track_caller]
fn validate_multiple_accounts_key(gaia_ids: &BTreeSet<GaiaId>) {
    assert!(
        gaia_ids.len() >= 2,
        "a multi-account key has at least two IDs"
    );
    for gaia_id in gaia_ids {
        assert!(!gaia_id.empty(), "a multi-account key has no empty ID");
    }
}

/// `IsValidMultipleAccountsGaiaIdsList`: at least two strings, none empty,
/// strictly increasing.
fn is_valid_multiple_accounts_gaia_ids_list(gaia_ids_list: Option<&List>) -> bool {
    let Some(gaia_ids_list) = gaia_ids_list else {
        return false;
    };
    if gaia_ids_list.len() < 2 {
        return false;
    }
    let mut previous: Option<&str> = None;
    for entry in gaia_ids_list {
        let Some(current) = entry.as_str() else {
            return false;
        };
        if current.is_empty() || previous.is_some_and(|previous| previous >= current) {
            return false;
        }
        previous = Some(current);
    }
    true
}

/// `MatchesMultipleAccountsEntry`: the entry lists exactly `gaia_ids`, in
/// order.
fn matches_multiple_accounts_entry(entry_dict: &Dict, gaia_ids: &BTreeSet<GaiaId>) -> bool {
    let Some(entry_gaia_ids) = find_list(entry_dict, MULTI_ACCOUNT_GAIA_IDS_KEY) else {
        return false;
    };
    if entry_gaia_ids.len() != gaia_ids.len() {
        return false;
    }
    entry_gaia_ids
        .iter()
        .zip(gaia_ids)
        .all(|(entry_value, gaia_id)| entry_value.as_str() == Some(gaia_id.as_str()))
}

/// `FindMultipleAccountsPrefsDict`: the prefs of the entry for `gaia_ids`.
///
/// Only the first entry for `gaia_ids` is looked at, as in the C++: if that
/// entry has no prefs dictionary, the result is `None`, even if a later entry
/// for the same accounts has one.
fn find_multiple_accounts_prefs_dict(entries: &List, gaia_ids: &BTreeSet<GaiaId>) -> Option<Dict> {
    let entry_dict = entries
        .iter()
        .filter_map(Value::as_dict)
        .find(|entry_dict| matches_multiple_accounts_entry(entry_dict, gaia_ids))?;
    find_dict(entry_dict, MULTI_ACCOUNT_PREFS_KEY).cloned()
}

/// `EnsureMultipleAccountsPrefsDict`: the prefs of the entry for `gaia_ids`,
/// which is appended if it does not exist yet.
fn ensure_multiple_accounts_prefs_dict<'a>(
    entries: &'a mut List,
    gaia_ids: &BTreeSet<GaiaId>,
) -> &'a mut Dict {
    let position = entries.iter().position(|entry_value| {
        entry_value
            .as_dict()
            .is_some_and(|entry_dict| matches_multiple_accounts_entry(entry_dict, gaia_ids))
    });
    let index = match position {
        Some(index) => index,
        None => {
            let mut new_entry = Dict::new();
            let gaia_id_list: List = gaia_ids
                .iter()
                .map(|gaia_id| Value::String(gaia_id.as_str().to_string()))
                .collect();
            new_entry.insert(
                MULTI_ACCOUNT_GAIA_IDS_KEY.to_string(),
                Value::List(gaia_id_list),
            );
            new_entry.insert(
                MULTI_ACCOUNT_PREFS_KEY.to_string(),
                Value::Dict(Dict::new()),
            );
            entries.push(Value::Dict(new_entry));
            entries.len() - 1
        }
    };
    let entry_dict = must(
        entries.get_mut(index).and_then(Value::as_dict_mut),
        "the entry was just found or appended",
    );
    ensure_dict(entry_dict, MULTI_ACCOUNT_PREFS_KEY)
}

/// `IsValidMultipleAccountsEntry`.
fn is_valid_multiple_accounts_entry(entry_value: &Value) -> bool {
    let Some(entry_dict) = entry_value.as_dict() else {
        return false;
    };
    is_valid_multiple_accounts_gaia_ids_list(find_list(entry_dict, MULTI_ACCOUNT_GAIA_IDS_KEY))
        && find_dict(entry_dict, MULTI_ACCOUNT_PREFS_KEY).is_some()
}

/// `ShouldKeepMultipleAccountsEntry`: a valid entry whose accounts are all in
/// `gaia_ids_to_keep`.
fn should_keep_multiple_accounts_entry(
    entry_value: &Value,
    gaia_ids_to_keep: &BTreeSet<GaiaId>,
) -> bool {
    if !is_valid_multiple_accounts_entry(entry_value) {
        return false;
    }
    let Some(entry_dict) = entry_value.as_dict() else {
        return false;
    };
    let Some(entry_gaia_ids) = find_list(entry_dict, MULTI_ACCOUNT_GAIA_IDS_KEY) else {
        return false;
    };
    entry_gaia_ids.iter().all(|entry| match entry.as_str() {
        Some(gaia_id) => gaia_ids_to_keep.contains(&GaiaId::new(gaia_id.to_string())),
        None => false,
    })
}

/// `HasAnyPrunableMultipleAccountsEntry`.
fn has_any_prunable_multiple_accounts_entry(
    entries: &List,
    gaia_ids_to_keep: &BTreeSet<GaiaId>,
) -> bool {
    entries
        .iter()
        .any(|entry_value| !should_keep_multiple_accounts_entry(entry_value, gaia_ids_to_keep))
}

/// `HasDeprecatedSigninPref`.
fn has_deprecated_signin_pref(prefs_dict: &Dict) -> bool {
    keys::DEPRECATED_SIGNIN_PREFS
        .iter()
        .any(|deprecated_pref| prefs_dict.contains_key(*deprecated_pref))
}

/// `NeedsMultipleAccountsMigration`.
fn needs_multiple_accounts_migration(entries: &List) -> bool {
    entries.iter().any(|entry_value| {
        if !is_valid_multiple_accounts_entry(entry_value) {
            return true;
        }
        let prefs_dict = entry_value
            .as_dict()
            .and_then(|entry_dict| find_dict(entry_dict, MULTI_ACCOUNT_PREFS_KEY));
        match prefs_dict {
            Some(prefs_dict) => prefs_dict.is_empty() || has_deprecated_signin_pref(prefs_dict),
            None => true,
        }
    })
}

/// `MigrateCrossDeviceHistoryPromoShownAfterDismissal`: replaces the
/// deprecated `shown_after_dismissal` flag of the cross-device history promo
/// with an explicit `dismissed_count`.
fn migrate_cross_device_history_promo_shown_after_dismissal(account_dict: &mut Dict) {
    let Some(history_dict) =
        find_dict_mut(account_dict, keys::CROSS_DEVICE_PROMO_PREFS).and_then(|promo_dict| {
            find_dict_mut(promo_dict, keys::CROSS_DEVICE_PROMO_HISTORY_DICT_KEY)
        })
    else {
        return;
    };
    let Some(shown_after_dismissal) =
        history_dict.remove(keys::DEPRECATED_CROSS_DEVICE_PROMO_SHOWN_AFTER_DISMISSAL_KEY)
    else {
        return;
    };
    let migrated_dismissed_count = if shown_after_dismissal.as_bool().unwrap_or(false) {
        2
    } else if history_dict.contains_key(keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY) {
        1
    } else {
        0
    };
    let dismissed_count =
        find_int(history_dict, keys::CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY).unwrap_or(0);
    if migrated_dismissed_count > dismissed_count {
        history_dict.insert(
            keys::CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY.to_string(),
            Value::Int(migrated_dismissed_count),
        );
    }
}

/// `PruneSingleAccountPrefs`: removes the single-account dictionaries that are
/// not in `gaia_ids_to_keep`. Returns how many were removed.
fn prune_single_account_prefs(
    pref_service: &PrefService,
    gaia_ids_to_keep: &BTreeSet<GaiaId>,
) -> usize {
    let accounts_prefs_to_remove: Vec<String> = account_prefs_of(pref_service)
        .into_keys()
        .filter(|account_key| !gaia_ids_to_keep.contains(&GaiaId::new(account_key.clone())))
        .collect();
    if accounts_prefs_to_remove.is_empty() {
        return 0;
    }
    ScopedDictPrefUpdate::new(pref_service, SIGNIN_ACCOUNT_PREFS).get(|root| {
        for account_prefs_to_remove in &accounts_prefs_to_remove {
            root.remove(account_prefs_to_remove);
        }
    });
    accounts_prefs_to_remove.len()
}

/// `PruneMultipleAccountsPrefs`: removes the entries that refer to an account
/// that is not kept.
fn prune_multiple_accounts_prefs(pref_service: &PrefService, gaia_ids_to_keep: &BTreeSet<GaiaId>) {
    if !has_any_prunable_multiple_accounts_entry(
        &multiple_accounts_list_of(pref_service),
        gaia_ids_to_keep,
    ) {
        return;
    }
    ScopedListPrefUpdate::new(pref_service, MULTIPLE_ACCOUNTS_METADATA_LIST).get(|entries| {
        entries.retain(|entry_value| {
            should_keep_multiple_accounts_entry(entry_value, gaia_ids_to_keep)
        });
    });
}

/// The single-account dictionary. A value that is not a dictionary reads as
/// empty.
fn account_prefs_of(pref_service: &PrefService) -> Dict {
    match pref_service.get_value(SIGNIN_ACCOUNT_PREFS) {
        Value::Dict(dict) => dict,
        _ => Dict::new(),
    }
}

/// The multi-account list. A value that is not a list reads as empty.
fn multiple_accounts_list_of(pref_service: &PrefService) -> List {
    match pref_service.get_value(MULTIPLE_ACCOUNTS_METADATA_LIST) {
        Value::List(list) => list,
        _ => List::new(),
    }
}

/// `PrefService::FindPreference(path)->IsUserControlled()`. Panics if `path`
/// is not registered.
#[track_caller]
fn is_user_controlled(pref_service: &PrefService, path: &str) -> bool {
    match pref_service.find_preference(path) {
        Some(pref) => pref.is_user_controlled(),
        None => panic!("pref is not registered: {path}"),
    }
}

/// `SigninPrefsAccessor`: the privileged accessor for the metadata prefs.
pub struct SigninPrefsAccessor<'a> {
    pref_service: &'a PrefService,
}

impl<'a> SigninPrefsAccessor<'a> {
    /// `SigninPrefsAccessor::SigninPrefsAccessor`.
    pub fn new(pref_service: &'a PrefService, _pass_key: PassKey) -> Self {
        Self { pref_service }
    }

    /// `SigninPrefsAccessor::RegisterProfilePrefs`.
    pub fn register_profile_prefs(registry: &PrefRegistrySimple, _pass_key: PassKey) {
        registry.register_dictionary_pref(SIGNIN_ACCOUNT_PREFS, NO_REGISTRATION_FLAGS);
        registry.register_list_pref(MULTIPLE_ACCOUNTS_METADATA_LIST, NO_REGISTRATION_FLAGS);
    }

    /// `SigninPrefsAccessor::ObserveChanges`: `callback` runs on a change of
    /// either metadata pref.
    pub fn observe_changes(
        registrar: &PrefChangeRegistrar,
        callback: Rc<dyn Fn()>,
        _pass_key: PassKey,
    ) {
        registrar.add_closure(SIGNIN_ACCOUNT_PREFS, Rc::clone(&callback));
        registrar.add_closure(MULTIPLE_ACCOUNTS_METADATA_LIST, callback);
    }

    /// `SigninPrefsAccessor::MigrateObsoleteAccountPrefs`.
    pub fn migrate_obsolete_account_prefs(&self) {
        ScopedDictPrefUpdate::new(self.pref_service, SIGNIN_ACCOUNT_PREFS).get(|root| {
            // Corrupted (non-dict) entries are removed after the loop, as
            // removing while iterating is not allowed.
            let mut corrupted_account_keys: Vec<String> = Vec::new();
            for (account_key, account_value) in root.iter_mut() {
                let Some(account_dict) = account_value.as_dict_mut() else {
                    corrupted_account_keys.push(account_key.clone());
                    continue;
                };
                for deprecated_pref in keys::DEPRECATED_SIGNIN_PREFS {
                    account_dict.remove(deprecated_pref);
                }
                migrate_cross_device_history_promo_shown_after_dismissal(account_dict);
            }
            for corrupted_account_key in &corrupted_account_keys {
                root.remove(corrupted_account_key);
            }
        });
    }

    /// `SigninPrefsAccessor::MigrateObsoleteMultipleAccountsPrefs`.
    pub fn migrate_obsolete_multiple_accounts_prefs(&self) {
        if !is_user_controlled(self.pref_service, MULTIPLE_ACCOUNTS_METADATA_LIST)
            || !needs_multiple_accounts_migration(&multiple_accounts_list_of(self.pref_service))
        {
            return;
        }
        ScopedListPrefUpdate::new(self.pref_service, MULTIPLE_ACCOUNTS_METADATA_LIST).get(
            |entries| {
                for entry_value in entries.iter_mut() {
                    if !is_valid_multiple_accounts_entry(entry_value) {
                        continue;
                    }
                    let Some(prefs_dict) = entry_value
                        .as_dict_mut()
                        .and_then(|entry_dict| find_dict_mut(entry_dict, MULTI_ACCOUNT_PREFS_KEY))
                    else {
                        continue;
                    };
                    for deprecated_pref in keys::DEPRECATED_SIGNIN_PREFS {
                        prefs_dict.remove(deprecated_pref);
                    }
                }
                // Removes the corrupted entries and the ones left with no prefs.
                entries.retain(|entry_value| {
                    is_valid_multiple_accounts_entry(entry_value)
                        && entry_value
                            .as_dict()
                            .and_then(|entry_dict| find_dict(entry_dict, MULTI_ACCOUNT_PREFS_KEY))
                            .is_some_and(|prefs_dict| !prefs_dict.is_empty())
                });
            },
        );
    }

    /// `SigninPrefsAccessor::GetAccountPrefsDict`, as a copy.
    pub fn get_account_prefs_dict(&self) -> Dict {
        account_prefs_of(self.pref_service)
    }

    /// `SigninPrefsAccessor::GetMultipleAccountsPrefsList`, as a copy.
    pub fn get_multiple_accounts_prefs_list(&self) -> List {
        multiple_accounts_list_of(self.pref_service)
    }

    /// `SigninPrefsAccessor::HasAccountPrefs`.
    pub fn has_account_prefs(&self, gaia_id: &GaiaId) -> bool {
        account_prefs_of(self.pref_service).contains_key(gaia_id.as_str())
    }

    /// `SigninPrefsAccessor::RemoveAllAccountPrefsExcept`.
    pub fn remove_all_account_prefs_except(&self, gaia_ids_to_keep: &BTreeSet<GaiaId>) -> usize {
        let removed_single_accounts_count =
            prune_single_account_prefs(self.pref_service, gaia_ids_to_keep);
        prune_multiple_accounts_prefs(self.pref_service, gaia_ids_to_keep);
        removed_single_accounts_count
    }

    /// Runs `update` on the dictionary of `gaia_id` at `parents`, creating the
    /// dictionaries that are missing. The update is one pref write.
    fn update_account_dict<R>(
        &self,
        gaia_id: &GaiaId,
        parents: &[&str],
        update: impl FnOnce(&mut Dict) -> R,
    ) -> R {
        ScopedDictPrefUpdate::new(self.pref_service, SIGNIN_ACCOUNT_PREFS).get(|root| {
            let account_dict = ensure_dict(root, gaia_id.as_str());
            update(ensure_nested_dict(account_dict, parents))
        })
    }

    /// Runs `read` on the dictionary of `gaia_id` at `parents`, or on `None`
    /// if one of them is missing. The pref is not written.
    fn read_account_dict<R>(
        &self,
        gaia_id: &GaiaId,
        parents: &[&str],
        read: impl FnOnce(Option<&Dict>) -> R,
    ) -> R {
        let root = account_prefs_of(self.pref_service);
        let account_dict = root.get(gaia_id.as_str()).and_then(Value::as_dict);
        read(find_nested_dict(account_dict, parents))
    }

    /// `SigninPrefsAccessor::IncrementIntPref`.
    pub fn increment_int_pref(&self, gaia_id: &GaiaId, key: &str, parents: &[&str]) -> i32 {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        check_registered_pref_type(PassKey::new(), parents, key, ValueType::Int, false, false);
        self.update_account_dict(gaia_id, parents, |dict| increment_int_in_dict(dict, key))
    }

    /// `SigninPrefsAccessor::GetIntPref`.
    pub fn get_int_pref(&self, gaia_id: &GaiaId, key: &str, parents: &[&str]) -> i32 {
        self.maybe_get_int_pref(gaia_id, key, parents).unwrap_or(0)
    }

    /// `SigninPrefsAccessor::MaybeGetIntPref`.
    pub fn maybe_get_int_pref(&self, gaia_id: &GaiaId, key: &str, parents: &[&str]) -> Option<i32> {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        check_registered_pref_type(PassKey::new(), parents, key, ValueType::Int, false, false);
        self.read_account_dict(gaia_id, parents, |dict| {
            dict.and_then(|dict| find_int(dict, key))
        })
    }

    /// `SigninPrefsAccessor::SetIntPref`.
    pub fn set_int_pref(&self, gaia_id: &GaiaId, key: &str, value: i32, parents: &[&str]) {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        check_registered_pref_type(PassKey::new(), parents, key, ValueType::Int, false, false);
        self.update_account_dict(gaia_id, parents, |dict| {
            dict.insert(key.to_string(), Value::Int(value));
        });
    }

    /// `SigninPrefsAccessor::SetBooleanPref`.
    pub fn set_boolean_pref(&self, gaia_id: &GaiaId, key: &str, value: bool, parents: &[&str]) {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        check_registered_pref_type(PassKey::new(), parents, key, ValueType::Bool, false, false);
        self.update_account_dict(gaia_id, parents, |dict| {
            dict.insert(key.to_string(), Value::Bool(value));
        });
    }

    /// `SigninPrefsAccessor::GetBooleanPref`.
    pub fn get_boolean_pref(&self, gaia_id: &GaiaId, key: &str, parents: &[&str]) -> bool {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        check_registered_pref_type(PassKey::new(), parents, key, ValueType::Bool, false, false);
        self.read_account_dict(gaia_id, parents, |dict| {
            dict.is_some_and(|dict| find_bool(dict, key).unwrap_or(false))
        })
    }

    /// `SigninPrefsAccessor::SetStringPref`.
    pub fn set_string_pref(&self, gaia_id: &GaiaId, key: &str, value: &str, parents: &[&str]) {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        check_registered_pref_type(
            PassKey::new(),
            parents,
            key,
            ValueType::String,
            false,
            false,
        );
        self.update_account_dict(gaia_id, parents, |dict| {
            dict.insert(key.to_string(), Value::String(value.to_string()));
        });
    }

    /// `SigninPrefsAccessor::SetTimePref`.
    pub fn set_time_pref(&self, gaia_id: &GaiaId, key: &str, value: Time, parents: &[&str]) {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        check_registered_pref_type(PassKey::new(), parents, key, ValueType::String, true, false);
        self.update_account_dict(gaia_id, parents, |dict| {
            dict.insert(key.to_string(), time_to_value(value));
        });
    }

    /// `SigninPrefsAccessor::GetTimePref`.
    pub fn get_time_pref(&self, gaia_id: &GaiaId, key: &str, parents: &[&str]) -> Option<Time> {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        check_registered_pref_type(PassKey::new(), parents, key, ValueType::String, true, false);
        self.read_account_dict(gaia_id, parents, |dict| {
            dict.and_then(|dict| dict.get(key)).and_then(value_to_time)
        })
    }

    /// `SigninPrefsAccessor::SetValue`.
    pub fn set_value(&self, gaia_id: &GaiaId, key: &str, value: Value, parents: &[&str]) {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        require_registered_pref(PassKey::new(), parents, key, false);
        assert!(
            SigninPrefsRegistry::is_valid_value(PassKey::new(), parents, key, &value),
            "Invalid value for SigninPrefs key: {}",
            format_pref_path_for_check(parents, key)
        );
        self.update_account_dict(gaia_id, parents, |dict| {
            dict.insert(key.to_string(), value);
        });
    }

    /// `SigninPrefsAccessor::ClearPref`. Returns true if the key existed.
    pub fn clear_pref(&self, gaia_id: &GaiaId, key: &str, parents: &[&str]) -> bool {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        require_registered_pref(PassKey::new(), parents, key, false);
        // Nothing is written when the key is absent, so that no change
        // notification is sent. Only a value that the user pref store holds
        // can be removed through `ScopedDictPrefUpdate`.
        if !is_user_controlled(self.pref_service, SIGNIN_ACCOUNT_PREFS) {
            return false;
        }
        let present = self.read_account_dict(gaia_id, parents, |dict| {
            dict.is_some_and(|dict| dict.contains_key(key))
        });
        if !present {
            return false;
        }
        ScopedDictPrefUpdate::new(self.pref_service, SIGNIN_ACCOUNT_PREFS).get(|root| {
            let dict = require_nested_dict_mut(find_dict_mut(root, gaia_id.as_str()), parents);
            dict.remove(key).is_some()
        })
    }

    /// `SigninPrefsAccessor::ClearPrefForAllAccounts`. Returns the number of
    /// accounts from which the key was removed.
    pub fn clear_pref_for_all_accounts(&self, key: &str, parents: &[&str]) -> usize {
        require_registered_pref(PassKey::new(), parents, key, false);
        if !is_user_controlled(self.pref_service, SIGNIN_ACCOUNT_PREFS) {
            return 0;
        }
        let root = account_prefs_of(self.pref_service);
        let accounts_to_clear: Vec<String> = root
            .iter()
            .filter(|(_, account_value)| {
                find_nested_dict(account_value.as_dict(), parents)
                    .is_some_and(|dict| dict.contains_key(key))
            })
            .map(|(account_key, _)| account_key.clone())
            .collect();
        if accounts_to_clear.is_empty() {
            return 0;
        }
        ScopedDictPrefUpdate::new(self.pref_service, SIGNIN_ACCOUNT_PREFS).get(|root| {
            for account_key in &accounts_to_clear {
                let dict = require_nested_dict_mut(find_dict_mut(root, account_key), parents);
                assert!(dict.remove(key).is_some(), "the key was just found");
            }
        });
        accounts_to_clear.len()
    }

    /// `SigninPrefsAccessor::IncrementMultipleAccountsIntPref`.
    pub fn increment_multiple_accounts_int_pref(
        &self,
        gaia_ids: &BTreeSet<GaiaId>,
        key: &str,
    ) -> i32 {
        validate_multiple_accounts_key(gaia_ids);
        check_registered_pref_type(PassKey::new(), &[], key, ValueType::Int, false, true);
        ScopedListPrefUpdate::new(self.pref_service, MULTIPLE_ACCOUNTS_METADATA_LIST).get(
            |entries| {
                let dict = ensure_multiple_accounts_prefs_dict(entries, gaia_ids);
                increment_int_in_dict(dict, key)
            },
        )
    }

    /// `SigninPrefsAccessor::GetMultipleAccountsIntPref`.
    pub fn get_multiple_accounts_int_pref(&self, gaia_ids: &BTreeSet<GaiaId>, key: &str) -> i32 {
        validate_multiple_accounts_key(gaia_ids);
        check_registered_pref_type(PassKey::new(), &[], key, ValueType::Int, false, true);
        find_multiple_accounts_prefs_dict(&multiple_accounts_list_of(self.pref_service), gaia_ids)
            .and_then(|dict| find_int(&dict, key))
            .unwrap_or(0)
    }

    /// `SigninPrefsAccessor::SetMultipleAccountsBooleanPref`.
    pub fn set_multiple_accounts_boolean_pref(
        &self,
        gaia_ids: &BTreeSet<GaiaId>,
        key: &str,
        value: bool,
    ) {
        validate_multiple_accounts_key(gaia_ids);
        check_registered_pref_type(PassKey::new(), &[], key, ValueType::Bool, false, true);
        ScopedListPrefUpdate::new(self.pref_service, MULTIPLE_ACCOUNTS_METADATA_LIST).get(
            |entries| {
                let dict = ensure_multiple_accounts_prefs_dict(entries, gaia_ids);
                dict.insert(key.to_string(), Value::Bool(value));
            },
        );
    }

    /// `SigninPrefsAccessor::GetMultipleAccountsBooleanPref`.
    pub fn get_multiple_accounts_boolean_pref(
        &self,
        gaia_ids: &BTreeSet<GaiaId>,
        key: &str,
    ) -> bool {
        validate_multiple_accounts_key(gaia_ids);
        check_registered_pref_type(PassKey::new(), &[], key, ValueType::Bool, false, true);
        find_multiple_accounts_prefs_dict(&multiple_accounts_list_of(self.pref_service), gaia_ids)
            .and_then(|dict| find_bool(&dict, key))
            .unwrap_or(false)
    }

    /// `SigninPrefsAccessor::SetMultipleAccountsTimePref`.
    pub fn set_multiple_accounts_time_pref(
        &self,
        gaia_ids: &BTreeSet<GaiaId>,
        key: &str,
        value: Time,
    ) {
        validate_multiple_accounts_key(gaia_ids);
        check_registered_pref_type(PassKey::new(), &[], key, ValueType::String, true, true);
        ScopedListPrefUpdate::new(self.pref_service, MULTIPLE_ACCOUNTS_METADATA_LIST).get(
            |entries| {
                let dict = ensure_multiple_accounts_prefs_dict(entries, gaia_ids);
                dict.insert(key.to_string(), time_to_value(value));
            },
        );
    }

    /// `SigninPrefsAccessor::GetMultipleAccountsTimePref`.
    pub fn get_multiple_accounts_time_pref(
        &self,
        gaia_ids: &BTreeSet<GaiaId>,
        key: &str,
    ) -> Option<Time> {
        validate_multiple_accounts_key(gaia_ids);
        check_registered_pref_type(PassKey::new(), &[], key, ValueType::String, true, true);
        find_multiple_accounts_prefs_dict(&multiple_accounts_list_of(self.pref_service), gaia_ids)
            .and_then(|dict| dict.get(key).and_then(value_to_time))
    }

    /// `SigninPrefsAccessor::ClearMultipleAccountsPrefForAllEntries`. Returns
    /// the number of entries from which `key` was removed.
    pub fn clear_multiple_accounts_pref_for_all_entries(&self, key: &str) -> usize {
        require_registered_pref(PassKey::new(), &[], key, true);
        if !is_user_controlled(self.pref_service, MULTIPLE_ACCOUNTS_METADATA_LIST) {
            return 0;
        }
        let entries = multiple_accounts_list_of(self.pref_service);
        let has_match = entries.iter().any(|entry_value| {
            entry_value
                .as_dict()
                .and_then(|entry_dict| find_dict(entry_dict, MULTI_ACCOUNT_PREFS_KEY))
                .is_some_and(|prefs_dict| prefs_dict.contains_key(key))
        });
        if !has_match {
            return 0;
        }
        ScopedListPrefUpdate::new(self.pref_service, MULTIPLE_ACCOUNTS_METADATA_LIST).get(
            |entries| {
                let mut removed_count = 0;
                for entry_value in entries.iter_mut() {
                    let prefs_dict = entry_value
                        .as_dict_mut()
                        .and_then(|entry_dict| find_dict_mut(entry_dict, MULTI_ACCOUNT_PREFS_KEY));
                    if let Some(prefs_dict) = prefs_dict {
                        if prefs_dict.remove(key).is_some() {
                            removed_count += 1;
                        }
                    }
                }
                // Removes the entries whose prefs became empty.
                entries.retain(|entry_value| {
                    !entry_value
                        .as_dict()
                        .and_then(|entry_dict| find_dict(entry_dict, MULTI_ACCOUNT_PREFS_KEY))
                        .is_some_and(Dict::is_empty)
                });
                removed_count
            },
        )
    }

    /// `SigninPrefsAccessor::SetDeprecatedPrefForTesting`.
    pub fn set_deprecated_pref_for_testing(&self, gaia_id: &GaiaId) {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        ScopedDictPrefUpdate::new(self.pref_service, SIGNIN_ACCOUNT_PREFS).get(|root| {
            let account_dict = ensure_dict(root, gaia_id.as_str());
            account_dict.insert(keys::DEPRECATED_TESTING_PREF.to_string(), Value::Int(123));
        });
    }

    /// `SigninPrefsAccessor::GetDeprecatedPrefForTesting`.
    pub fn get_deprecated_pref_for_testing(&self, gaia_id: &GaiaId) -> Option<i32> {
        assert!(!gaia_id.empty(), "gaia_id must not be empty");
        let root = account_prefs_of(self.pref_service);
        let account_dict = root.get(gaia_id.as_str()).and_then(Value::as_dict)?;
        find_int(account_dict, keys::DEPRECATED_TESTING_PREF)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(values: &[&str]) -> BTreeSet<GaiaId> {
        values
            .iter()
            .map(|value| GaiaId::new(value.to_string()))
            .collect()
    }

    /// An entry for `gaia_ids`, with `prefs` as its prefs dictionary if any.
    fn entry(gaia_ids: &[&str], prefs: Option<Dict>) -> Value {
        let mut dict = Dict::new();
        let list: List = gaia_ids
            .iter()
            .map(|value| Value::String(value.to_string()))
            .collect();
        dict.insert(MULTI_ACCOUNT_GAIA_IDS_KEY.to_string(), Value::List(list));
        if let Some(prefs) = prefs {
            dict.insert(MULTI_ACCOUNT_PREFS_KEY.to_string(), Value::Dict(prefs));
        }
        Value::Dict(dict)
    }

    #[test]
    fn finds_the_prefs_of_the_entry_for_the_accounts() {
        let mut prefs = Dict::new();
        prefs.insert("count".to_string(), Value::Int(3));
        let entries: List = vec![entry(&["1", "3"], None), entry(&["1", "2"], Some(prefs))];
        let found = find_multiple_accounts_prefs_dict(&entries, &ids(&["1", "2"]));
        assert_eq!(
            found.as_ref().and_then(|dict| find_int(dict, "count")),
            Some(3)
        );
    }

    /// As in the C++, the first entry for the accounts decides. A later entry
    /// with prefs is not used when the first one has no prefs dictionary.
    #[test]
    fn first_matching_entry_without_prefs_decides() {
        let mut prefs = Dict::new();
        prefs.insert("count".to_string(), Value::Int(3));
        let entries: List = vec![entry(&["1", "2"], None), entry(&["1", "2"], Some(prefs))];
        assert!(find_multiple_accounts_prefs_dict(&entries, &ids(&["1", "2"])).is_none());
    }
}
