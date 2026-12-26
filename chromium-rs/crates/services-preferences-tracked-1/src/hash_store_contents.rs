// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/hash_store_contents.h`. The
//! interface only: the implementations are in other files.

use std::collections::BTreeMap;

use chromium_base::value::{Dict, Value};

/// `HashStoreContents`. The getters that return an output in C++ return an
/// `Option` here: `Some` where C++ returns true and writes the output.
pub trait HashStoreContents {
    /// Returns true if this implementation can be copied via `make_copy`.
    fn is_copyable(&self) -> bool;

    /// Returns a copy of this store. Only called on implementations that
    /// return true from `is_copyable`.
    ///
    /// # Panics
    /// Panics if the implementation is not copyable.
    fn make_copy(&self) -> Box<dyn HashStoreContents>;

    /// Returns the suffix to be appended to UMA histograms for this store
    /// type. It is empty or one of the values in histograms.xml's
    /// TrackedPreferencesExternalValidators.
    fn get_uma_suffix(&self) -> &'static str;

    /// Discards all data related to this hash store.
    fn reset(&mut self);

    /// The authenticator validating the atomic preference at `path`, if one
    /// was read.
    fn get_atomic_pref_authenticator(&self, path: &str) -> Option<String>;

    /// The authenticators validating the split preference at `path`, if they
    /// were read.
    fn get_split_pref_authenticators(&self, path: &str) -> Option<BTreeMap<String, String>>;

    /// Sets the authenticator validating the atomic preference at `path`.
    fn set_atomic_pref_authenticator(&mut self, path: &str, value: &str);

    /// Sets the authenticator validating the split preference at `path` and
    /// `split_path`.
    fn set_split_pref_authenticator(&mut self, path: &str, split_path: &str, value: &str);

    /// Sets the authenticator for the preference at `path`. For a split
    /// preference `in_value` is a dictionary of authenticators keyed like the
    /// split preference. For an atomic preference it is a string.
    fn import_authenticator(&mut self, path: &str, in_value: &Value);

    /// Removes the authenticator (or authenticators) at `path`. Returns true
    /// if there was an entry that was removed.
    fn remove_authenticator(&mut self, path: &str) -> bool;

    /// Returns true if this store supports super authenticators.
    fn supports_super_authenticator(&self) -> bool;

    /// The stored authenticators. Only needed if the store supports super
    /// authenticators.
    fn get_contents(&self) -> Option<&Dict>;

    /// The super HMAC stored by `set_super_hmac`, or empty.
    fn get_super_hmac(&self) -> String;

    /// Stores a super HMAC value for this hash store.
    fn set_super_hmac(&mut self, super_hmac: &str);

    /// The super encrypted hash stored by `set_super_encrypted_hash`, or
    /// empty.
    fn get_super_encrypted_hash(&self) -> String;

    /// Stores a super encrypted hash value for this hash store.
    fn set_super_encrypted_hash(&mut self, super_encrypted_hash: &str);
}
