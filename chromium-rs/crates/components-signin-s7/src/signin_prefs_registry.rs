// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/signin_prefs_registry.{h,cc}`.
//!
//! The schema of the per-account preferences of `SigninPrefs`: which keys
//! exist, how they are nested and which type each one holds. The
//! `static_assert`s of the C++ are `const` assertions here, evaluated by the
//! compiler.
//!
//! Differences from the C++:
//! - The parents are stored in a fixed array of `MAX_PARENT_DEPTH` entries, as
//!   in the C++, and `parent_keys()` returns the used part as a slice.
//! - `base::PassKey` is replaced by [`PassKey`], a token with a crate-private
//!   constructor. Outside this crate, only [`SigninPrefsRegistry::create_pass_key_for_testing`]
//!   makes a key, as the C++ `CreatePassKeyForTesting()` does for tests. The
//!   C++ `base::PassKey` also names the classes that may hold a key, and this
//!   token does not.
//! - The Android-only entry `kDeviceSignalsPermanentConsentReceived` is not
//!   in the table, because this port is built for Linux.

use chromium_base::value::Value;
use components_prefs_s1::ValueType;
use components_prefs_s2::value_conv::value_to_time;
use components_signin_s4::signin_prefs_keys as keys;

/// `base::PassKey<SigninPrefsAccessor, SigninPrefsInternalsHandler,
/// SigninPrefsRegistry>`: the token that lets the caller use the registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassKey(());

impl PassKey {
    /// Makes a key. Only this crate can make one, so only code in this crate
    /// can call the registry.
    pub(crate) const fn new() -> Self {
        Self(())
    }
}

/// `SigninPrefsRegistry::kMaxParentDepth`: the most enclosing dictionaries a
/// registered pref can have.
pub const MAX_PARENT_DEPTH: usize = 2;

/// `SigninPrefsRegistry::PrefDescriptor`: describes one per-account pref.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrefDescriptor {
    /// A single dictionary key. It may contain '.', which is not a separator
    /// in this API.
    pub key: &'static str,
    /// Enclosing dictionary keys, outermost first, in a fixed array of
    /// `MAX_PARENT_DEPTH` entries. Unused entries are empty. The C++ keeps the
    /// same array (`parent_keys_storage`).
    pub parent_keys_storage: [&'static str; MAX_PARENT_DEPTH],
    /// The type of the value (`base::Value::Type` in the C++).
    pub value_type: ValueType,
    /// True if the value is a time, stored as a string.
    pub is_timestamp: bool,
}

impl PrefDescriptor {
    /// `PrefDescriptor::parent_keys`: the enclosing keys, without the unused
    /// entries.
    pub fn parent_keys(&self) -> &[&'static str] {
        let count = self.parent_count();
        self.parent_keys_storage.get(..count).unwrap_or(&[])
    }

    /// The number of enclosing keys, which is the number of leading non-empty
    /// entries of the storage.
    const fn parent_count(&self) -> usize {
        let mut count = 0;
        while count < MAX_PARENT_DEPTH && !self.parent_keys_storage[count].is_empty() {
            count += 1;
        }
        count
    }
}

/// `ToParentStorage`: copies `parents` into the fixed array. Registering a pref
/// with more than `MAX_PARENT_DEPTH` enclosing keys fails to compile, as in
/// the C++ `static_assert`.
const fn to_parent_storage(parents: &[&'static str]) -> [&'static str; MAX_PARENT_DEPTH] {
    assert!(
        parents.len() <= MAX_PARENT_DEPTH,
        "Raise SigninPrefsRegistry::kMaxParentDepth"
    );
    let mut storage = [""; MAX_PARENT_DEPTH];
    let mut i = 0;
    while i < parents.len() {
        storage[i] = parents[i];
        i += 1;
    }
    storage
}

const fn leaf(key: &'static str, value_type: ValueType) -> PrefDescriptor {
    PrefDescriptor {
        key,
        parent_keys_storage: [""; MAX_PARENT_DEPTH],
        value_type,
        is_timestamp: false,
    }
}

const fn timestamp(key: &'static str) -> PrefDescriptor {
    PrefDescriptor {
        key,
        parent_keys_storage: [""; MAX_PARENT_DEPTH],
        value_type: ValueType::String,
        is_timestamp: true,
    }
}

const fn nested(
    key: &'static str,
    parent_keys: &'static [&'static str],
    value_type: ValueType,
) -> PrefDescriptor {
    PrefDescriptor {
        key,
        parent_keys_storage: to_parent_storage(parent_keys),
        value_type,
        is_timestamp: false,
    }
}

const fn nested_timestamp(
    key: &'static str,
    parent_keys: &'static [&'static str],
) -> PrefDescriptor {
    PrefDescriptor {
        key,
        parent_keys_storage: to_parent_storage(parent_keys),
        value_type: ValueType::String,
        is_timestamp: true,
    }
}

/// `kRegisteredSigninPrefs`: all active single-account prefs, stored in
/// `signin.accounts_metadata_dict`.
pub const REGISTERED_SIGNIN_PREFS: &[PrefDescriptor] = &[
    timestamp(keys::CHROME_LAST_SIGNIN_TIME),
    timestamp(keys::CHROME_LAST_SIGNOUT_TIME),
    leaf(keys::CHROME_SIGNIN_INTERCEPTION_USER_CHOICE, ValueType::Int),
    timestamp(keys::CHROME_SIGNIN_INTERCEPTION_LAST_BUBBLE_DECLINE_TIME),
    leaf(
        keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
        ValueType::Int,
    ),
    leaf(
        keys::CHROME_SIGNIN_INTERCEPTION_DISMISS_COUNT,
        ValueType::Int,
    ),
    leaf(keys::CROSS_DEVICE_PROMO_PREFS, ValueType::Dict),
    nested(
        keys::CROSS_DEVICE_PROMO_HISTORY_DICT_KEY,
        &keys::CROSS_DEVICE_PROMO_ROOT_PARENTS,
        ValueType::Dict,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
        &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY,
        &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested_timestamp(
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_BOOKMARK_SAVE_DICT_KEY,
        &keys::CROSS_DEVICE_PROMO_ROOT_PARENTS,
        ValueType::Dict,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
        &keys::CROSS_DEVICE_BOOKMARK_SAVE_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY,
        &keys::CROSS_DEVICE_BOOKMARK_SAVE_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested_timestamp(
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        &keys::CROSS_DEVICE_BOOKMARK_SAVE_PROMO_PARENTS,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_PASSWORD_SAVE_DICT_KEY,
        &keys::CROSS_DEVICE_PROMO_ROOT_PARENTS,
        ValueType::Dict,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
        &keys::CROSS_DEVICE_PASSWORD_SAVE_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY,
        &keys::CROSS_DEVICE_PASSWORD_SAVE_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested_timestamp(
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        &keys::CROSS_DEVICE_PASSWORD_SAVE_PROMO_PARENTS,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_ADDRESS_SAVE_DICT_KEY,
        &keys::CROSS_DEVICE_PROMO_ROOT_PARENTS,
        ValueType::Dict,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
        &keys::CROSS_DEVICE_ADDRESS_SAVE_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY,
        &keys::CROSS_DEVICE_ADDRESS_SAVE_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested_timestamp(
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        &keys::CROSS_DEVICE_ADDRESS_SAVE_PROMO_PARENTS,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_PAYMENT_SAVE_DICT_KEY,
        &keys::CROSS_DEVICE_PROMO_ROOT_PARENTS,
        ValueType::Dict,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
        &keys::CROSS_DEVICE_PAYMENT_SAVE_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY,
        &keys::CROSS_DEVICE_PAYMENT_SAVE_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested_timestamp(
        keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
        &keys::CROSS_DEVICE_PAYMENT_SAVE_PROMO_PARENTS,
    ),
    leaf(keys::PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT, ValueType::Int),
    leaf(keys::ADDRESS_SIGN_IN_PROMO_SHOWN_COUNT, ValueType::Int),
    leaf(keys::BOOKMARK_SIGN_IN_PROMO_SHOWN_COUNT, ValueType::Int),
    leaf(keys::AUTOFILL_SIGN_IN_PROMO_DISMISS_COUNT, ValueType::Int),
    leaf(
        keys::BOOKMARK_MANAGER_SIGN_IN_PROMO_SHOWN_COUNT,
        ValueType::Int,
    ),
    leaf(
        keys::BOOKMARK_MANAGER_SIGN_IN_PROMO_DISMISS_COUNT,
        ValueType::Int,
    ),
    leaf(
        keys::SEARCH_AI_MODE_SIGN_IN_PROMO_SHOWN_COUNT,
        ValueType::Int,
    ),
    leaf(
        keys::SEARCH_AI_MODE_SIGN_IN_PROMO_DISMISS_COUNT,
        ValueType::Int,
    ),
    timestamp(keys::SEARCH_AI_MODE_SIGN_IN_PROMO_LAST_IMPRESSION_TIME),
    leaf(
        keys::EXTENSIONS_EXPLICIT_BROWSER_SIGNIN_ENABLED,
        ValueType::Bool,
    ),
    leaf(
        keys::BOOKMARKS_EXPLICIT_BROWSER_SIGNIN_ENABLED,
        ValueType::Bool,
    ),
    leaf(
        keys::BOOKMARK_BATCH_UPLOAD_PROMO_DISMISS_COUNT,
        ValueType::Int,
    ),
    timestamp(keys::BOOKMARK_BATCH_UPLOAD_PROMO_LAST_DISMISS_TIME),
    timestamp(keys::POLICY_DISCLAIMER_LAST_REGISTRATION_FAILURE_TIME),
    leaf(keys::AVATAR_BUTTON_PROMO_COUNT_DICTIONARY, ValueType::Dict),
    nested(
        keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_USED_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::AVATAR_BUTTON_BATCH_UPLOAD_PROMO_SHOWN_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::AVATAR_BUTTON_BATCH_UPLOAD_PROMO_USED_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::AVATAR_BUTTON_BATCH_UPLOAD_BOOKMARK_PROMO_SHOWN_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::AVATAR_BUTTON_BATCH_UPLOAD_BOOKMARK_PROMO_USED_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::AVATAR_BUTTON_BATCH_UPLOAD_WINDOWS10_DEPRECIATION_PROMO_SHOWN_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::AVATAR_BUTTON_BATCH_UPLOAD_WINDOWS10_DEPRECIATION_PROMO_USED_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::AVATAR_BUTTON_SIGNIN_PROMO_SHOWN_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested(
        keys::AVATAR_BUTTON_SIGNIN_PROMO_USED_COUNT,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
        ValueType::Int,
    ),
    nested_timestamp(
        keys::AVATAR_BUTTON_SIGNIN_PROMO_LAST_SHOWN_TIME,
        &keys::AVATAR_BUTTON_PROMO_PARENTS,
    ),
    leaf(keys::ACCOUNT_METRICS_ID, ValueType::Int),
    leaf(keys::ACCOUNT_METRICS_ID_IS_CAPPED, ValueType::Bool),
    leaf(keys::ACCOUNT_SWITCHING_TAG, ValueType::Int),
    timestamp(keys::ACCOUNT_SWITCHING_TIME),
    leaf(
        keys::ACCOUNT_SWITCHING_SOURCE_ACCOUNT_HASH,
        ValueType::String,
    ),
    leaf(keys::GOOGLE_WEB_ACTIVE_DAYS_BITMASK, ValueType::Int),
    timestamp(keys::GOOGLE_WEB_LAST_ACTIVE_DAY),
    leaf(
        keys::BATCH_UPLOAD_LAST_UPLOAD_REMAINING_LOCAL_DATA_COUNT,
        ValueType::Int,
    ),
    leaf(
        keys::HISTORY_PAGE_HISTORY_SYNC_PROMO_SHOWN_COUNT,
        ValueType::Int,
    ),
    leaf(
        keys::HISTORY_PAGE_HISTORY_SYNC_PROMO_SHOWN_AFTER_DISMISSAL,
        ValueType::Bool,
    ),
    timestamp(keys::HISTORY_PAGE_HISTORY_SYNC_PROMO_LAST_DISMISSED_TIMESTAMP),
];

/// `kRegisteredMultipleAccountsSigninPrefs`: the prefs of the entries of
/// `signin.multiple_accounts_metadata_list`.
pub const REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS: &[PrefDescriptor] = &[
    leaf(
        keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT,
        ValueType::Int,
    ),
    leaf(
        keys::ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH,
        ValueType::Bool,
    ),
    timestamp(keys::ACCOUNT_SWITCHING_SWITCH_BACK_WINDOW_START_TIME),
    leaf(keys::ACCOUNT_SWITCHING_SWITCH_BACK_COUNT, ValueType::Int),
];

// The compile-time checks of the C++ (`VALIDATE_SIGNIN_PREFS_REGISTRY`). They
// are `const fn`s over the tables, so a bad table does not build.

const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn str_starts_with(s: &str, prefix: &str) -> bool {
    let (s, prefix) = (s.as_bytes(), prefix.as_bytes());
    if prefix.len() > s.len() {
        return false;
    }
    let mut i = 0;
    while i < prefix.len() {
        if s[i] != prefix[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// True if `a` and `b` have the same enclosing keys, in the same order.
const fn same_parents(
    a_storage: &[&str; MAX_PARENT_DEPTH],
    a_count: usize,
    b_storage: &[&str; MAX_PARENT_DEPTH],
    b_count: usize,
) -> bool {
    if a_count != b_count {
        return false;
    }
    let mut i = 0;
    while i < a_count {
        if !str_eq(a_storage[i], b_storage[i]) {
            return false;
        }
        i += 1;
    }
    true
}

/// `FindPrefDescriptor`: the descriptor for `(parents, key)`, if registered.
pub fn find_pref_descriptor<'a>(
    prefs: &'a [PrefDescriptor],
    parents: &[&str],
    key: &str,
) -> Option<&'a PrefDescriptor> {
    prefs
        .iter()
        .find(|pref| pref.key == key && pref.parent_keys() == parents)
}

/// `FindPrefDescriptor`, for the checks: the descriptor whose enclosing keys
/// are the first `parent_count` entries of `parents`.
const fn find_const(
    prefs: &[PrefDescriptor],
    parents: &[&str; MAX_PARENT_DEPTH],
    parent_count: usize,
    key: &str,
) -> Option<PrefDescriptor> {
    let mut i = 0;
    while i < prefs.len() {
        let pref = &prefs[i];
        if str_eq(pref.key, key)
            && same_parents(
                &pref.parent_keys_storage,
                pref.parent_count(),
                parents,
                parent_count,
            )
        {
            return Some(*pref);
        }
        i += 1;
    }
    None
}

/// `HasNonEmptyUniqueKeys`.
const fn has_non_empty_unique_keys(prefs: &[PrefDescriptor]) -> bool {
    let mut i = 0;
    while i < prefs.len() {
        if prefs[i].key.is_empty() {
            return false;
        }
        let mut j = i + 1;
        while j < prefs.len() {
            if str_eq(prefs[i].key, prefs[j].key)
                && same_parents(
                    &prefs[i].parent_keys_storage,
                    prefs[i].parent_count(),
                    &prefs[j].parent_keys_storage,
                    prefs[j].parent_count(),
                )
            {
                return false;
            }
            j += 1;
        }
        i += 1;
    }
    true
}

/// `TimestampsAreStrings`.
const fn timestamps_are_strings(prefs: &[PrefDescriptor]) -> bool {
    let mut i = 0;
    while i < prefs.len() {
        if prefs[i].is_timestamp && !matches!(prefs[i].value_type, ValueType::String) {
            return false;
        }
        i += 1;
    }
    true
}

/// `ParentsAreRegisteredDicts`: every enclosing key is a registered dict.
const fn parents_are_registered_dicts(prefs: &[PrefDescriptor]) -> bool {
    let mut i = 0;
    while i < prefs.len() {
        let storage = &prefs[i].parent_keys_storage;
        let count = prefs[i].parent_count();
        let mut depth = 0;
        while depth < count {
            // The enclosing keys that are outside the one at `depth`.
            let mut prefix = [""; MAX_PARENT_DEPTH];
            let mut k = 0;
            while k < depth {
                prefix[k] = storage[k];
                k += 1;
            }
            match find_const(prefs, &prefix, depth, storage[depth]) {
                Some(parent) if matches!(parent.value_type, ValueType::Dict) => {}
                _ => return false,
            }
            depth += 1;
        }
        i += 1;
    }
    true
}

/// `ParentKeysStorageHasNoGaps`: the enclosing keys are at the start of the
/// fixed array, with no empty entry before a non-empty one.
const fn parent_keys_storage_has_no_gaps(prefs: &[PrefDescriptor]) -> bool {
    let mut i = 0;
    while i < prefs.len() {
        let storage = &prefs[i].parent_keys_storage;
        let mut seen_empty = false;
        let mut k = 0;
        while k < MAX_PARENT_DEPTH {
            if storage[k].is_empty() {
                seen_empty = true;
            } else if seen_empty {
                return false;
            }
            k += 1;
        }
        i += 1;
    }
    true
}

/// `DeprecatedPrefsAreUnregistered`.
const fn deprecated_prefs_are_unregistered(
    prefs: &[PrefDescriptor],
    deprecated_keys: &[&str],
) -> bool {
    let mut i = 0;
    while i < deprecated_keys.len() {
        let mut j = 0;
        while j < prefs.len() {
            if str_eq(prefs[j].key, deprecated_keys[i]) {
                return false;
            }
            j += 1;
        }
        i += 1;
    }
    true
}

/// `NoDottedKeyShadowsDict`: no key `dict.x` next to a registered dict `dict`
/// at the same level, which would make the path of the tab ambiguous.
const fn no_dotted_key_shadows_dict(prefs: &[PrefDescriptor]) -> bool {
    let mut i = 0;
    while i < prefs.len() {
        if matches!(prefs[i].value_type, ValueType::Dict) {
            let dict = &prefs[i];
            let mut j = 0;
            while j < prefs.len() {
                let other = &prefs[j];
                let shadows = i != j
                    && other.key.len() > dict.key.len()
                    && str_starts_with(other.key, dict.key)
                    && other.key.as_bytes()[dict.key.len()] == b'.'
                    && same_parents(
                        &dict.parent_keys_storage,
                        dict.parent_count(),
                        &other.parent_keys_storage,
                        other.parent_count(),
                    );
                if shadows {
                    return false;
                }
                j += 1;
            }
        }
        i += 1;
    }
    true
}

/// `TypesAreSet`: every descriptor has one of the value types the registry
/// allows (bool, int, string, dict).
const fn types_are_set(prefs: &[PrefDescriptor]) -> bool {
    let mut i = 0;
    while i < prefs.len() {
        if !matches!(
            prefs[i].value_type,
            ValueType::Bool | ValueType::Int | ValueType::String | ValueType::Dict
        ) {
            return false;
        }
        i += 1;
    }
    true
}

const _: () = {
    assert!(has_non_empty_unique_keys(REGISTERED_SIGNIN_PREFS));
    assert!(types_are_set(REGISTERED_SIGNIN_PREFS));
    assert!(timestamps_are_strings(REGISTERED_SIGNIN_PREFS));
    assert!(parent_keys_storage_has_no_gaps(REGISTERED_SIGNIN_PREFS));
    assert!(parents_are_registered_dicts(REGISTERED_SIGNIN_PREFS));
    assert!(deprecated_prefs_are_unregistered(
        REGISTERED_SIGNIN_PREFS,
        &keys::DEPRECATED_SIGNIN_PREFS
    ));
    assert!(no_dotted_key_shadows_dict(REGISTERED_SIGNIN_PREFS));
    assert!(has_non_empty_unique_keys(
        REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS
    ));
    assert!(types_are_set(REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS));
    assert!(timestamps_are_strings(
        REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS
    ));
    assert!(parent_keys_storage_has_no_gaps(
        REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS
    ));
    assert!(parents_are_registered_dicts(
        REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS
    ));
    assert!(deprecated_prefs_are_unregistered(
        REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS,
        &keys::DEPRECATED_SIGNIN_PREFS
    ));
    assert!(no_dotted_key_shadows_dict(
        REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS
    ));
};

/// `IsValidValueForRegistry`.
fn is_valid_value_for_registry(
    prefs: &[PrefDescriptor],
    parents: &[&str],
    key: &str,
    value: &Value,
) -> bool {
    // Intermediate container dictionaries cannot be set as leaf values.
    if matches!(value, Value::Dict(_)) {
        return false;
    }
    let Some(pref_def) = find_pref_descriptor(prefs, parents, key) else {
        return false;
    };
    if pref_def.value_type != ValueType::of(value) {
        return false;
    }
    if pref_def.is_timestamp && value_to_time(value).is_none() {
        return false;
    }
    true
}

/// `SigninPrefsRegistry`: the static schema of the per-account prefs.
pub struct SigninPrefsRegistry;

impl SigninPrefsRegistry {
    /// `SigninPrefsRegistry::CreatePassKeyForTesting`.
    pub fn create_pass_key_for_testing() -> PassKey {
        PassKey::new()
    }

    /// `SigninPrefsRegistry::GetAll`: all single-account prefs.
    pub fn get_all(_pass_key: PassKey) -> &'static [PrefDescriptor] {
        REGISTERED_SIGNIN_PREFS
    }

    /// `SigninPrefsRegistry::Find`: the single-account descriptor for
    /// `(parents, key)`, or `None` if it is not registered.
    pub fn find(
        _pass_key: PassKey,
        parents: &[&str],
        key: &str,
    ) -> Option<&'static PrefDescriptor> {
        find_pref_descriptor(REGISTERED_SIGNIN_PREFS, parents, key)
    }

    /// `SigninPrefsRegistry::IsValidValue`: true if `(parents, key)` is a
    /// registered leaf of the same type as `value`, and `value` is a time if
    /// the pref is a timestamp.
    pub fn is_valid_value(_pass_key: PassKey, parents: &[&str], key: &str, value: &Value) -> bool {
        is_valid_value_for_registry(REGISTERED_SIGNIN_PREFS, parents, key, value)
    }

    /// `SigninPrefsRegistry::GetAllMultipleAccounts`.
    pub fn get_all_multiple_accounts(_pass_key: PassKey) -> &'static [PrefDescriptor] {
        REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS
    }

    /// `SigninPrefsRegistry::FindMultipleAccounts`.
    pub fn find_multiple_accounts(
        _pass_key: PassKey,
        parents: &[&str],
        key: &str,
    ) -> Option<&'static PrefDescriptor> {
        find_pref_descriptor(REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS, parents, key)
    }

    /// `SigninPrefsRegistry::IsValidMultipleAccountsValue`.
    pub fn is_valid_multiple_accounts_value(
        _pass_key: PassKey,
        parents: &[&str],
        key: &str,
        value: &Value,
    ) -> bool {
        is_valid_value_for_registry(
            REGISTERED_MULTIPLE_ACCOUNTS_SIGNIN_PREFS,
            parents,
            key,
            value,
        )
    }
}
