// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `PrefHashStoreTransaction` interface from
//! `services/preferences/tracked/pref_hash_store_transaction.h`. The header is
//! not in this slice. `services-network-s5` has its own partial port of it, as
//! INDEX.tsv lists, but this crate does not depend on that crate, so only the
//! interface is here. It is needed by `PrefHashStore::begin_transaction`.

use chromium_base::value::{Dict, Value};
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::TrackedPreferenceValidationDelegate_ValueState as ValueState;

/// `PrefHashStoreTransaction`: a series of operations on one hash store.
pub trait PrefHashStoreTransaction {
    /// The suffix to be appended to UMA histograms for the store in this
    /// transaction.
    fn get_store_uma_suffix(&self) -> &'static str;

    /// Checks `initial_value` against the existing stored value hash.
    fn check_value(
        &self,
        path: &str,
        initial_value: Option<&Value>,
        reporting_id: Option<usize>,
    ) -> ValueState;

    /// Stores an HMAC of the current `value` of the preference at `path`.
    fn store_hmac(&mut self, path: &str, value: Option<&Value>);

    /// Checks `initial_split_value` against the existing stored hashes for the
    /// split preference at `path`. `invalid_keys` must be empty at the start. It
    /// is filled with the keys that are unknown or changed, and only when the
    /// result is `CHANGED_HMAC`.
    fn check_split_value(
        &self,
        path: &str,
        initial_split_value: Option<&Dict>,
        invalid_keys: &mut Vec<String>,
        reporting_id: Option<usize>,
    ) -> ValueState;

    /// Stores HMACs for the `split_value` of the split preference at `path`.
    fn store_split_hmac(&mut self, path: &str, split_value: Option<&Dict>);

    /// Whether the store has any authenticator (HMAC or encrypted hash) for the
    /// preference at `path`.
    fn has_authenticator(&self, path: &str) -> bool;

    /// Sets the authentication data for the preference at `path`. A string
    /// imports an HMAC of the value. A dictionary sets the `mac` and
    /// `encrypted_hash` entries, and clears the ones it does not have.
    fn import_auth_data(&mut self, path: &str, auth_data: &Value);

    /// Removes all authenticators at `path`, if any exist.
    fn clear_authenticators(&mut self, path: &str);

    /// Whether the super HMAC was verified at the start of this transaction.
    fn is_super_hmac_valid(&self) -> bool;

    /// Forces a valid super HMAC to be stored when this transaction ends.
    /// Returns true if this changes the store contents.
    fn stamp_super_hmac(&mut self) -> bool;

    /// Records the result of verifying the super encrypted hash to UMA. A
    /// no-op if the store does not use one or no encryptor was given.
    fn record_super_encrypted_hash_result(&self);

    /// Removes the encrypted hash for the authenticator path `path`.
    fn clear_encrypted_hash(&mut self, path: &str);

    /// Stores the OS-encrypted hash of the preference at `path` and `value`.
    /// Requires an encryptor.
    fn store_encrypted_hash(&mut self, path: &str, value: Option<&Value>);

    /// Stores the OS-encrypted hashes for the split preference at `path`.
    /// Requires an encryptor.
    fn store_split_encrypted_hash(&mut self, path: &str, value: Option<&Dict>);

    /// The stored OS-encrypted hash (Base64) for `path`, if any.
    fn get_encrypted_hash(&self, path: &str) -> Option<String>;

    /// The stored legacy HMAC for `path`, if any.
    fn get_hmac(&self, path: &str) -> Option<String>;

    /// Whether an OS-encrypted hash is stored for `path`, as an atomic hash or
    /// as hashes of a split dictionary.
    fn has_encrypted_hash(&self, path: &str) -> bool;
}
