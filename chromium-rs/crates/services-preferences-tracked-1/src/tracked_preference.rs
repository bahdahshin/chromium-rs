// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/tracked_preference.h`.
//!
//! `services-device-s2` also has this interface, but it depends on this
//! crate, so this crate has its own copy with the same shape. The
//! `enforce_and_report` and `on_new_value` overloads that take an encryptor
//! are `_with_encryptor` methods here, and the others pass `None`.
//! `enforce_and_report` takes the external validation transaction as an
//! `Option`, as the C++ takes a possibly null pointer.

use chromium_base::value::{Dict, Value};
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;

use crate::pref_hash_store_transaction::PrefHashStoreTransaction;

/// `TrackedPreferenceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackedPreferenceType {
    /// `ATOMIC`: the whole value is hashed as one.
    Atomic,
    /// `SPLIT`: each key of the dictionary is hashed.
    Split,
}

/// `TrackedPreference`.
pub trait TrackedPreference {
    /// `GetType()`.
    fn get_type(&self) -> TrackedPreferenceType;

    /// `GetReportingId()`.
    fn get_reporting_id(&self) -> usize;

    /// `OnNewValue()` with an encryptor. Stores the new authenticators of
    /// `value` in `transaction`.
    fn on_new_value_with_encryptor(
        &self,
        value: Option<&Value>,
        transaction: &mut dyn PrefHashStoreTransaction,
        encryptor: Option<&Encryptor>,
    );

    /// `OnNewValue()` without an encryptor.
    fn on_new_value(&self, value: Option<&Value>, transaction: &mut dyn PrefHashStoreTransaction) {
        self.on_new_value_with_encryptor(value, transaction, None);
    }

    /// `EnforceAndReport()` with an encryptor. Checks the value in
    /// `pref_store_contents`, resets it if the policy says so, and stores the
    /// new authenticators. `external_validation_transaction` is only checked
    /// and updated, never enforced. Returns true if the value was reset.
    fn enforce_and_report_with_encryptor(
        &self,
        pref_store_contents: &mut Dict,
        transaction: &mut dyn PrefHashStoreTransaction,
        external_validation_transaction: Option<&mut dyn PrefHashStoreTransaction>,
        encryptor: Option<&Encryptor>,
    ) -> bool;

    /// `EnforceAndReport()` without an encryptor.
    fn enforce_and_report(
        &self,
        pref_store_contents: &mut Dict,
        transaction: &mut dyn PrefHashStoreTransaction,
        external_validation_transaction: Option<&mut dyn PrefHashStoreTransaction>,
    ) -> bool {
        self.enforce_and_report_with_encryptor(
            pref_store_contents,
            transaction,
            external_validation_transaction,
            None,
        )
    }
}
