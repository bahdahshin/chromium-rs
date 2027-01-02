// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/encryption/decryption.{h,cc}`
//! (`reporting::test::Decryptor`).
//!
//! The C++ class is meant for tests and for the reporting server. It keeps
//! private keys by public key id, recreates the shared secret from a private
//! key and a peer public value, and decrypts records with the symmetric key.
//! Its key methods run on a sequence of their own, as in the C++ code.

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use components_reporting_s1::status::{error, Status};
use components_services_s5::primitives::{produce_symmetric_key, KEY_SIZE};
use components_skills_s1::statusor::StatusOr;

use crate::encryption::{Callback, PublicKeyId};
use crate::rand_util::random_below;
use crate::sequenced_runner::{post_to_thread_pool, SequencedTaskRunner};
use crate::testing_primitives::{
    perform_symmetric_decryption, restore_shared_secret, KeyPrimitives,
};

/// `Decryptor::KeyInfo`. The C++ time stamp is not kept: nothing reads it, as
/// the C++ drop of outdated keys is not implemented.
struct KeyInfo {
    private_key: Vec<u8>,
}

/// `reporting::test::Decryptor`.
pub struct Decryptor<P> {
    primitives: Arc<P>,
    // Private keys by the id of their public key. Only the sequence of the
    // decryptor reads or writes them.
    keys: Mutex<BTreeMap<PublicKeyId, KeyInfo>>,
    // Sequential task runner for all key activities: recording, lookup.
    keys_sequenced_task_runner: SequencedTaskRunner,
}

/// Decryption record handle, returned by [`Decryptor::open_record`]. Collects
/// pieces of data with [`Handle::add_to_record`] and decrypts them in
/// [`Handle::close_record`], which consumes the handle.
pub struct Handle<P> {
    // Shared secret based on which symmetric key is produced.
    shared_secret: Vec<u8>,
    // Accumulated data to decrypt.
    record: Vec<u8>,
    decryptor: Arc<Decryptor<P>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<P: KeyPrimitives + Send + Sync + 'static> Decryptor<P> {
    /// `Decryptor::Create`: a new decryptor that uses `primitives`.
    pub fn create(primitives: Arc<P>) -> Arc<Self> {
        Arc::new(Self {
            primitives,
            keys: Mutex::new(BTreeMap::new()),
            keys_sequenced_task_runner: SequencedTaskRunner::new(),
        })
    }

    /// Creates a record that collects data to decrypt with `shared_secret`.
    /// Hands the handle over to `cb`.
    pub fn open_record(self: &Arc<Self>, shared_secret: &[u8], cb: Callback<StatusOr<Handle<P>>>) {
        cb(Ok(Handle {
            shared_secret: shared_secret.to_vec(),
            record: Vec::new(),
            decryptor: Arc::clone(self),
        }));
    }

    /// Recreates the shared secret from the local private key and the peer
    /// public value.
    pub fn decrypt_secret(
        &self,
        private_key: &[u8],
        peer_public_value: &[u8],
    ) -> StatusOr<Vec<u8>> {
        // Verify the keys.
        let Ok(key) = <[u8; KEY_SIZE]>::try_from(private_key) else {
            return Err(Status::new(
                error::FAILED_PRECONDITION,
                format!(
                    "Private key size mismatch, expected={} actual={}",
                    KEY_SIZE,
                    private_key.len()
                ),
            )
            .into());
        };
        let Ok(peer_pubkey) = <[u8; KEY_SIZE]>::try_from(peer_public_value) else {
            return Err(Status::new(
                error::FAILED_PRECONDITION,
                format!(
                    "Public key size mismatch, expected={} actual={}",
                    KEY_SIZE,
                    peer_public_value.len()
                ),
            )
            .into());
        };
        // Compute shared secret.
        let mut out_shared_value = [0u8; KEY_SIZE];
        if !restore_shared_secret(&*self.primitives, &key, &peer_pubkey, &mut out_shared_value) {
            return Err(Status::new(
                error::FAILED_PRECONDITION,
                "Curve25519 shared secret not restored",
            )
            .into());
        }
        Ok(out_shared_value.to_vec())
    }

    /// Records a key pair. Only the private key is stored. Returns the key id,
    /// through `cb`, after the sequence has stored the key.
    pub fn record_key_pair(
        self: &Arc<Self>,
        private_key: &[u8],
        public_key: &[u8],
        cb: Callback<StatusOr<PublicKeyId>>,
    ) {
        let me = Arc::clone(self);
        let private_key = private_key.to_vec();
        let public_key = public_key.to_vec();
        self.keys_sequenced_task_runner.post_task(move || {
            let result: StatusOr<PublicKeyId> = if private_key.len() != KEY_SIZE {
                Err(Status::new(
                    error::FAILED_PRECONDITION,
                    format!(
                        "Private key size mismatch, expected={} actual={}",
                        KEY_SIZE,
                        private_key.len()
                    ),
                )
                .into())
            } else if public_key.len() != KEY_SIZE {
                Err(Status::new(
                    error::FAILED_PRECONDITION,
                    format!(
                        "Public key size mismatch, expected={} actual={}",
                        KEY_SIZE,
                        public_key.len()
                    ),
                )
                .into())
            } else {
                // A random number is the public key id, for testing purposes
                // only. In production the server gives the id as an `int32`.
                let public_key_id = random_below(i32::MAX as u64) as PublicKeyId;
                let mut keys = lock(&me.keys);
                match keys.entry(public_key_id) {
                    Entry::Occupied(_) => Err(Status::new(
                        error::ALREADY_EXISTS,
                        format!(
                            "Public key='{}' already recorded",
                            String::from_utf8_lossy(&public_key)
                        ),
                    )
                    .into()),
                    Entry::Vacant(slot) => {
                        slot.insert(KeyInfo { private_key });
                        Ok(public_key_id)
                    }
                }
            };
            // The response is scheduled on a generic thread pool.
            post_to_thread_pool(move || cb(result));
        });
    }

    /// Retrieves the private key that matches `public_key_id`, through `cb`.
    pub fn retrieve_matching_private_key(
        self: &Arc<Self>,
        public_key_id: PublicKeyId,
        cb: Callback<StatusOr<Vec<u8>>>,
    ) {
        let me = Arc::clone(self);
        self.keys_sequenced_task_runner.post_task(move || {
            let result: StatusOr<Vec<u8>> = match lock(&me.keys).get(&public_key_id) {
                Some(key_info) => {
                    assert_eq!(
                        key_info.private_key.len(),
                        KEY_SIZE,
                        "stored private key has the wrong size"
                    );
                    Ok(key_info.private_key.clone())
                }
                None => Err(Status::new(error::NOT_FOUND, "Matching key not found").into()),
            };
            // The response is scheduled on a generic thread pool.
            post_to_thread_pool(move || cb(result));
        });
    }
}

impl<P: KeyPrimitives + Send + Sync + 'static> Handle<P> {
    /// Adds a piece of encrypted data to the record. The callback gets an OK
    /// status.
    pub fn add_to_record(&mut self, data: &[u8], cb: Callback<Status>) {
        // Add piece of data to the record.
        self.record.extend_from_slice(data);
        cb(Status::default());
    }

    /// Closes the record and decrypts it. The callback gets the decrypted data
    /// or an error status. The handle is consumed.
    ///
    /// A shared secret that is not `KEY_SIZE` bytes long is reported as an
    /// error.
    pub fn close_record(mut self, cb: Callback<StatusOr<Vec<u8>>>) {
        // Produce symmetric key from shared secret using HKDF.
        // Since the original keys were only used once, no salt and context is needed.
        let Ok(shared_secret) = <[u8; KEY_SIZE]>::try_from(self.shared_secret.as_slice()) else {
            cb(Err(Status::new(
                error::INVALID_ARGUMENT,
                format!(
                    "Shared secret size mismatch, expected={} actual={}",
                    KEY_SIZE,
                    self.shared_secret.len()
                ),
            )
            .into()));
            return;
        };
        let mut out_symmetric_key = [0u8; KEY_SIZE];
        produce_symmetric_key(
            &*self.decryptor.primitives,
            &shared_secret,
            &mut out_symmetric_key,
        );
        let record = std::mem::take(&mut self.record);
        let result = match perform_symmetric_decryption(
            &*self.decryptor.primitives,
            &out_symmetric_key,
            &record,
        ) {
            Some(decrypted) => Ok(decrypted),
            // The C++ test helper asserts here. The error reaches the caller instead.
            None => Err(Status::new(error::INTERNAL, "Symmetric decryption failed").into()),
        };
        cb(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_primitives::FakePrimitives;

    #[test]
    fn decrypt_secret_rejects_wrong_sizes() {
        let decryptor = Decryptor::create(Arc::new(FakePrimitives));
        let err = decryptor
            .decrypt_secret(&[0u8; 31], &[0u8; KEY_SIZE])
            .unwrap_err();
        assert_eq!(err.code(), error::FAILED_PRECONDITION);
        assert_eq!(
            err.message(),
            "Private key size mismatch, expected=32 actual=31"
        );
        let err = decryptor
            .decrypt_secret(&[0u8; KEY_SIZE], &[0u8; 33])
            .unwrap_err();
        assert_eq!(err.code(), error::FAILED_PRECONDITION);
        assert_eq!(
            err.message(),
            "Public key size mismatch, expected=32 actual=33"
        );
    }
}
