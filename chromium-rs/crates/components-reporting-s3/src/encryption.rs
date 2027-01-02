// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/encryption/encryption.{h,cc}` (`Encryptor`).
//!
//! Each record is encrypted with a symmetric key that is derived from a shared
//! secret. The secret comes from a new X25519 key of the encryptor and the
//! asymmetric public key that the server gave. The record is sealed with
//! ChaCha20-Poly1305, and the public value of the new key is sent with it.
//!
//! The cryptography is taken from [`Primitives`]. The asymmetric key is kept
//! by a sequence of its own, and the results are delivered on the thread pool,
//! as in the C++ code.

use std::sync::{Arc, Mutex, PoisonError};

use chromium_proto::components::reporting::proto::synced::record::{
    EncryptedRecord, EncryptionInfo,
};
use components_reporting_s1::status::{error, Status};
use components_services_s2::reporting_errors::{DataLossErrorReason, UMA_DATA_LOSS_ERROR_REASON};
use components_services_s5::primitives::{
    compute_shared_secret, perform_symmetric_encryption, produce_symmetric_key, Primitives,
    KEY_SIZE,
};
use components_skills_s1::statusor::StatusOr;

use crate::sequenced_runner::{post_to_thread_pool, SequencedTaskRunner};

/// Public key id, as defined by Keystore.
pub type PublicKeyId = i32;

/// A callback that receives the result of an operation.
pub type Callback<T> = Box<dyn FnOnce(T) + Send + 'static>;

/// The sink of the `UmaHistogramEnumeration` calls of the encryptor: the
/// histogram name and the sample. The C++ histograms are global. The sink is
/// shared between threads here, so it cannot be a `Histograms` of
/// `chromium_base`, which is not `Send`.
pub type UmaSink = Arc<dyn Fn(&str, i64) + Send + Sync + 'static>;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn key_size_mismatch(actual: usize) -> Status {
    Status::new(
        error::INTERNAL,
        format!("Asymmetric key size mismatch, expected={KEY_SIZE} actual={actual}"),
    )
}

/// `reporting::Encryptor`.
pub struct Encryptor<P> {
    primitives: Arc<P>,
    uma: UmaSink,
    // Public key used for asymmetric encryption of the symmetric key, and its
    // id. Only the sequence of the encryptor reads or writes it.
    asymmetric_key: Mutex<Option<(Vec<u8>, PublicKeyId)>>,
    // Sequential task runner for all asymmetric_key activities: update, read.
    asymmetric_key_sequenced_task_runner: SequencedTaskRunner,
}

/// Encryption record handle, returned by [`Encryptor::open_record`]. Collects
/// pieces of data with [`Handle::add_to_record`] and encrypts them in
/// [`Handle::close_record`], which consumes the handle.
pub struct Handle<P> {
    // Accumulated data to encrypt.
    record: Vec<u8>,
    encryptor: Arc<Encryptor<P>>,
}

impl<P: Primitives + Send + Sync + 'static> Encryptor<P> {
    /// `Encryptor::Create`: a new encryptor that uses `primitives`. Data losses
    /// are recorded with `uma`.
    pub fn create(primitives: Arc<P>, uma: UmaSink) -> StatusOr<Arc<Self>> {
        Ok(Arc::new(Self {
            primitives,
            uma,
            asymmetric_key: Mutex::new(None),
            asymmetric_key_sequenced_task_runner: SequencedTaskRunner::new(),
        }))
    }

    /// Creates a record that collects data to encrypt. Hands the handle over to
    /// `cb`.
    pub fn open_record(self: &Arc<Self>, cb: Callback<StatusOr<Handle<P>>>) {
        cb(Ok(Handle {
            record: Vec::new(),
            encryptor: Arc::clone(self),
        }));
    }

    /// Delivers the public asymmetric key and its id. The key is stored on the
    /// sequence, and `response_cb` gets OK without waiting for the update. To
    /// affect a record, the update must happen before its
    /// [`Handle::close_record`].
    pub fn update_asymmetric_key(
        self: &Arc<Self>,
        new_public_key: &[u8],
        new_public_key_id: PublicKeyId,
        response_cb: Callback<Status>,
    ) {
        if new_public_key.is_empty() {
            response_cb(Status::new(
                error::INVALID_ARGUMENT,
                "Provided key is empty",
            ));
            return;
        }

        // Schedule key update on the sequenced task runner.
        let me = Arc::clone(self);
        let new_public_key = new_public_key.to_vec();
        self.asymmetric_key_sequenced_task_runner
            .post_task(move || {
                *lock(&me.asymmetric_key) = Some((new_public_key, new_public_key_id));
            });

        // Response OK not waiting for the update.
        response_cb(Status::default());
    }

    /// Retrieves the current public key and its id. The result is delivered on
    /// the thread pool.
    pub fn retrieve_asymmetric_key(
        self: &Arc<Self>,
        cb: Callback<StatusOr<(Vec<u8>, PublicKeyId)>>,
    ) {
        // Schedule key retrieval on the sequenced task runner.
        let me = Arc::clone(self);
        self.asymmetric_key_sequenced_task_runner
            .post_task(move || {
                let current = lock(&me.asymmetric_key).clone();
                let result = match current {
                    Some(key) => Ok(key),
                    None => Err(Status::new(error::NOT_FOUND, "Asymmetric key not set").into()),
                };
                // Schedule response on regular thread pool.
                post_to_thread_pool(move || cb(result));
            });
    }
}

impl<P: Primitives + Send + Sync + 'static> Handle<P> {
    /// Appends `data` to the record. The callback gets an OK status.
    pub fn add_to_record(&mut self, data: &[u8], cb: Callback<Status>) {
        // Append new data to the record.
        self.record.extend_from_slice(data);
        cb(Status::default());
    }

    /// Closes and encrypts the record. The callback gets the encrypted record,
    /// or an error status if the asymmetric key is not available or cannot be
    /// used. The handle is consumed.
    pub fn close_record(self, cb: Callback<StatusOr<EncryptedRecord>>) {
        // Retrieves asymmetric public key to use.
        let encryptor = Arc::clone(&self.encryptor);
        encryptor.retrieve_asymmetric_key(Box::new(move |asymmetric_key_result| {
            produce_encrypted_record(self, cb, asymmetric_key_result);
        }));
    }
}

/// `Handle::ProduceEncryptedRecord`: builds the encrypted record from the
/// asymmetric key that was retrieved. The handle is dropped at the end.
fn produce_encrypted_record<P: Primitives + Send + Sync + 'static>(
    handle: Handle<P>,
    cb: Callback<StatusOr<EncryptedRecord>>,
    asymmetric_key_result: StatusOr<(Vec<u8>, PublicKeyId)>,
) {
    // Validate and accept asymmetric peer key.
    let (peer_key, public_key_id) = match asymmetric_key_result {
        Ok(key) => key,
        Err(status) => {
            cb(Err(status));
            return;
        }
    };
    let peer_pubkey = match <[u8; KEY_SIZE]>::try_from(peer_key.as_slice()) {
        Ok(key) => key,
        Err(_) => {
            cb(Err(key_size_mismatch(peer_key.len()).into()));
            return;
        }
    };

    let encryptor = &handle.encryptor;
    let primitives = &*encryptor.primitives;

    // Compute shared secret, and the public value that is sent with the record.
    let mut out_shared_secret = [0u8; KEY_SIZE];
    let mut out_generated_public_value = [0u8; KEY_SIZE];
    if !compute_shared_secret(
        primitives,
        &peer_pubkey,
        &mut out_shared_secret,
        &mut out_generated_public_value,
    ) {
        cb(Err(Status::new(
            error::DATA_LOSS,
            "Curve25519 shared secret not derived",
        )
        .into()));
        (encryptor.uma)(
            UMA_DATA_LOSS_ERROR_REASON,
            DataLossErrorReason::FailedToCreateEncryptionKey as i64,
        );
        return;
    }

    // Produce symmetric key from shared secret using HKDF.
    let mut out_symmetric_key = [0u8; KEY_SIZE];
    produce_symmetric_key(primitives, &out_shared_secret, &mut out_symmetric_key);

    // Perform symmetric encryption with the shared secret as a ChaCha20-Poly1305 key.
    let mut encrypted_wrapped_record = Vec::new();
    if !perform_symmetric_encryption(
        primitives,
        &out_symmetric_key,
        &handle.record,
        &mut encrypted_wrapped_record,
    ) {
        cb(Err(Status::new(
            error::INTERNAL,
            "Symmetric encryption failed",
        )
        .into()));
        return;
    }

    let encrypted_record = EncryptedRecord {
        encrypted_wrapped_record: Some(encrypted_wrapped_record),
        encryption_info: Some(EncryptionInfo {
            public_key_id: Some(i64::from(public_key_id)),
            encryption_key: Some(out_generated_public_value.to_vec()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cb(Ok(encrypted_record));
}
