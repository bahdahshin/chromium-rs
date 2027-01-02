// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/encryption/encryption_module_interface.h` and
//! `.cc`.
//!
//! The C++ class is reference counted and thread safe. Here it is owned by one
//! thread, like the rest of the crate's callbacks: the key timestamp is an
//! `Rc<Cell<_>>` that the update callback shares with the object. The feature
//! state is passed in as a [`FeatureList`] instead of the global one, and the
//! clock is passed in as a [`Clock`] instead of `base::TimeTicks::Now()`.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_proto::components::reporting::proto::synced::record::EncryptedRecord;
use components_reporting_s1::status::{error, Status};

use crate::statusor::{ErrorStatus, StatusOr};

/// `reporting::kEncryptedReportingFeature`, enabled by default.
pub const ENCRYPTED_REPORTING_FEATURE: Feature = Feature {
    name: "EncryptedReporting",
    enabled_by_default: true,
};

/// `EncryptionModuleInterface::PublicKeyId`: public key id, as defined by
/// Keystore.
pub type PublicKeyId = i32;

/// The part of `EncryptionModuleInterface` that each module implements: the
/// `...Impl` virtual methods of the C++ class.
pub trait EncryptionModuleImpl {
    /// `EncryptRecordImpl`. Called only when the encryption key is set.
    fn encrypt_record_impl(&self, record: &[u8], cb: Box<dyn FnOnce(StatusOr<EncryptedRecord>)>);

    /// `UpdateAsymmetricKeyImpl`. The base class records the time of the key
    /// update when `response_cb` is called with an OK status.
    fn update_asymmetric_key_impl(
        &mut self,
        new_public_key: &[u8],
        new_public_key_id: PublicKeyId,
        response_cb: Box<dyn FnOnce(Status)>,
    );
}

/// `reporting::EncryptionModuleInterface`.
pub struct EncryptionModuleInterface<I: EncryptionModuleImpl> {
    imp: I,
    clock: Rc<dyn Clock>,
    /// `last_encryption_key_update_`. The null time means that no key is set.
    last_encryption_key_update: Rc<Cell<TimeTicks>>,
    /// `renew_encryption_key_period_`.
    renew_encryption_key_period: TimeDelta,
}

impl<I: EncryptionModuleImpl> EncryptionModuleInterface<I> {
    /// `EncryptionModuleInterface(renew_encryption_key_period)`. The C++
    /// default is one day.
    pub fn new(imp: I, clock: Rc<dyn Clock>, renew_encryption_key_period: TimeDelta) -> Self {
        Self {
            imp,
            clock,
            last_encryption_key_update: Rc::new(Cell::new(TimeTicks::default())),
            renew_encryption_key_period,
        }
    }

    /// The C++ default of `renew_encryption_key_period`: `base::Days(1)`.
    pub fn default_renew_encryption_key_period() -> TimeDelta {
        TimeDelta::from_days(1)
    }

    /// `EncryptionModuleInterface::is_enabled`: whether `kEncryptedReporting`
    /// is enabled in `features`.
    pub fn is_enabled(features: &FeatureList) -> bool {
        features.is_enabled(&ENCRYPTED_REPORTING_FEATURE)
    }

    /// `EncryptRecord`. When the feature is off, the record is passed through
    /// unencrypted, with no `encryption_info`. When the key is not set yet,
    /// `cb` gets a `NOT_FOUND` error.
    pub fn encrypt_record(
        &self,
        features: &FeatureList,
        record: &[u8],
        cb: Box<dyn FnOnce(StatusOr<EncryptedRecord>)>,
    ) {
        if !Self::is_enabled(features) {
            // Encryptor disabled. The encryption info is not set.
            let encrypted_record = EncryptedRecord {
                encrypted_wrapped_record: Some(record.to_vec()),
                ..Default::default()
            };
            cb(Ok(encrypted_record));
            return;
        }
        // Encryptor enabled: start encryption of the record as a whole.
        if !self.has_encryption_key() {
            // Encryption key is not available.
            cb(Err(ErrorStatus::new(Status::new(
                error::NOT_FOUND,
                "Cannot encrypt record - no key",
            ))));
            return;
        }
        // Encryption key is available, encrypt.
        self.imp.encrypt_record_impl(record, cb);
    }

    /// `UpdateAsymmetricKey`. Records the time of the update when the module
    /// reports success.
    pub fn update_asymmetric_key(
        &mut self,
        new_public_key: &[u8],
        new_public_key_id: PublicKeyId,
        response_cb: Box<dyn FnOnce(Status)>,
    ) {
        let last_update = Rc::clone(&self.last_encryption_key_update);
        let clock = Rc::clone(&self.clock);
        self.imp.update_asymmetric_key_impl(
            new_public_key,
            new_public_key_id,
            Box::new(move |status: Status| {
                if status.ok() {
                    last_update.set(clock.now_ticks());
                }
                response_cb(status);
            }),
        );
    }

    /// `has_encryption_key`. The result is lazy, as in C++: it can be `false`
    /// for a while after the key has been set.
    pub fn has_encryption_key(&self) -> bool {
        !self.last_encryption_key_update.get().is_null()
    }

    /// `need_encryption_key`: `true` if the key is not set, or is older than
    /// the renewal period.
    pub fn need_encryption_key(&self) -> bool {
        !self.has_encryption_key()
            || self.last_encryption_key_update.get() + self.renew_encryption_key_period
                < self.clock.now_ticks()
    }

    /// The implementation, for the module's own use and for tests.
    pub fn imp(&self) -> &I {
        &self.imp
    }

    /// The implementation, mutable.
    pub fn imp_mut(&mut self) -> &mut I {
        &mut self.imp
    }
}
