// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/pref_hash_store.h` and `.cc`: the
//! `PrefHashStore` interface.

use std::sync::Arc;

use chromium_base::value::{Dict, Value};
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;

use crate::hash_store_contents::HashStoreContents;
use crate::pref_hash_store_transaction::PrefHashStoreTransaction;

/// `PrefHashStore`. The overloads of C++ are methods with different names
/// here: the `Value` overload keeps the name, and the `DictValue` overload
/// ends in `_dict`.
pub trait PrefHashStore {
    /// Returns a transaction that can perform a series of operations on the
    /// hash store. `storage` may be the backing store, so it must outlive the
    /// returned transaction. `encryptor` may be `None`.
    fn begin_transaction<'a>(
        &self,
        storage: &'a mut dyn HashStoreContents,
        encryptor: Option<Arc<Encryptor>>,
    ) -> Box<dyn PrefHashStoreTransaction + 'a>;

    /// `BeginTransaction(storage)`: the same as `begin_transaction` with no
    /// encryptor.
    fn begin_transaction_without_encryptor<'a>(
        &self,
        storage: &'a mut dyn HashStoreContents,
    ) -> Box<dyn PrefHashStoreTransaction + 'a> {
        self.begin_transaction(storage, None)
    }

    /// Computes the HMAC for `path` and `value` in this store.
    fn compute_hmac(&self, path: &str, value: Option<&Value>) -> String;

    /// Computes the HMACs for `path` and the keys of `split_values`.
    fn compute_split_hmacs(&self, path: &str, split_values: Option<&Dict>) -> Dict;

    /// Computes the OS-encrypted hash for `path` and `value`.
    fn compute_encrypted_hash(
        &self,
        path: &str,
        value: Option<&Value>,
        encryptor: &Encryptor,
    ) -> String;

    /// Computes the OS-encrypted hash for `path` and the dictionary `dict`.
    fn compute_encrypted_hash_dict(
        &self,
        path: &str,
        dict: Option<&Dict>,
        encryptor: &Encryptor,
    ) -> String;

    /// Computes the OS-encrypted hashes for a dictionary split across keys.
    fn compute_split_encrypted_hashes(
        &self,
        path: &str,
        split_values: Option<&Dict>,
        encryptor: &Encryptor,
    ) -> Dict;
}
