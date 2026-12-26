// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/tracked_preference.h`.
//!
//! The C++ `TrackedPreference` is an interface. The two `OnNewValue()` and
//! `EnforceAndReport()` overloads that do not take an encryptor are default
//! methods here, which pass `None`, as the C++ overloads pass `nullptr`. The
//! primary methods have a `_with_encryptor` suffix, since Rust has no
//! overloads.

use chromium_base::value::{Dict, Value};
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;
use services_preferences_tracked_1::pref_hash_store_transaction::PrefHashStoreTransaction;

/// `TrackedPreferenceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackedPreferenceType {
    /// The whole value is hashed as one.
    Atomic,
    /// The value is split, and each part is hashed.
    Split,
}

/// `TrackedPreference`.
pub trait TrackedPreference {
    /// `GetType()`.
    fn get_type(&self) -> TrackedPreferenceType;

    /// `GetReportingId()`: the ID of the preference in reports.
    fn get_reporting_id(&self) -> usize;

    /// The primary `OnNewValue()`. Updates the hashes in the hash store through
    /// `transaction`. `encryptor` is the optional OS-level encryptor used for
    /// an additional encrypted hash.
    fn on_new_value_with_encryptor(
        &self,
        value: Option<&Value>,
        transaction: &mut dyn PrefHashStoreTransaction,
        encryptor: Option<&Encryptor>,
    );

    /// The compatibility `OnNewValue()`, which passes no encryptor.
    fn on_new_value(&self, value: Option<&Value>, transaction: &mut dyn PrefHashStoreTransaction) {
        self.on_new_value_with_encryptor(value, transaction, None);
    }

    /// The primary `EnforceAndReport()`. Verifies the value of this preference
    /// in `pref_store_contents`, and responds to failures according to policy.
    /// Performs validation and reporting without enforcing for
    /// `external_validation_transaction`. Returns the result of the check.
    fn enforce_and_report_with_encryptor(
        &self,
        pref_store_contents: &mut Dict,
        transaction: &mut dyn PrefHashStoreTransaction,
        external_validation_transaction: &mut dyn PrefHashStoreTransaction,
        encryptor: Option<&Encryptor>,
    ) -> bool;

    /// The compatibility `EnforceAndReport()`, which passes no encryptor.
    fn enforce_and_report(
        &self,
        pref_store_contents: &mut Dict,
        transaction: &mut dyn PrefHashStoreTransaction,
        external_validation_transaction: &mut dyn PrefHashStoreTransaction,
    ) -> bool {
        self.enforce_and_report_with_encryptor(
            pref_store_contents,
            transaction,
            external_validation_transaction,
            None,
        )
    }
}
