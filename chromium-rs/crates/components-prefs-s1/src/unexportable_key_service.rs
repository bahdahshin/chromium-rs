// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `UnexportableKeyService`, from
//! `components/unexportable_keys/unexportable_key_service.h`.
//!
//! This is the interface. Implementations are ported elsewhere. Methods that
//! C++ runs asynchronously take a callback, which an implementation calls once.

use crate::background_task_priority::BackgroundTaskPriority;
use crate::service_error::ServiceErrorOr;
use crate::unexportable_key_id::{UnexportableAttestationKeyId, UnexportableSigningKeyId};
use chromium_base::time::Time;
use chromium_mojom::components::unexportable_keys::mojom::unexportable_key_service::AttestationStatement;
use third_party_api::crypto::SignatureKind;

/// Creates, uses and deletes keys that cannot be exported.
pub trait UnexportableKeyService {
    /// Generates a signing key. The first supported algorithm in
    /// `acceptable_algorithms` sets the key type. Calls `callback` with an
    /// error if no hardware supports it, or if creation fails.
    fn generate_signing_key_slowly_async(
        &self,
        acceptable_algorithms: &[SignatureKind],
        priority: BackgroundTaskPriority,
        callback: Box<dyn FnOnce(ServiceErrorOr<UnexportableSigningKeyId>)>,
    );

    /// Imports a signing key from `wrapped_key`, which came from
    /// `get_wrapped_key` on an earlier service. Also moves a key between
    /// services: the source owns the key until this completes.
    #[allow(clippy::wrong_self_convention)]
    fn from_wrapped_signing_key_slowly_async(
        &self,
        wrapped_key: &[u8],
        priority: BackgroundTaskPriority,
        callback: Box<dyn FnOnce(ServiceErrorOr<UnexportableSigningKeyId>)>,
    );

    /// Generates an attestation key, as `generate_signing_key_slowly_async`.
    fn generate_attestation_key_slowly_async(
        &self,
        acceptable_algorithms: &[SignatureKind],
        priority: BackgroundTaskPriority,
        callback: Box<dyn FnOnce(ServiceErrorOr<UnexportableAttestationKeyId>)>,
    );

    /// Imports an attestation key from `wrapped_key`, as
    /// `from_wrapped_signing_key_slowly_async`.
    #[allow(clippy::wrong_self_convention)]
    fn from_wrapped_attestation_key_slowly_async(
        &self,
        wrapped_key: &[u8],
        priority: BackgroundTaskPriority,
        callback: Box<dyn FnOnce(ServiceErrorOr<UnexportableAttestationKeyId>)>,
    );

    /// Lists the signing keys that the OS stores for this service, so that
    /// obsolete ones can be deleted. Returns an empty list on platforms that
    /// do not store keys in the OS.
    fn get_all_keys_for_garbage_collection_slowly_async(
        &self,
        priority: BackgroundTaskPriority,
        callback: Box<dyn FnOnce(ServiceErrorOr<Vec<UnexportableSigningKeyId>>)>,
    );

    /// Signs `data` with the key. The result may come from a recent identical
    /// request.
    fn sign_slowly_async(
        &self,
        key_id: UnexportableSigningKeyId,
        data: &[u8],
        priority: BackgroundTaskPriority,
        callback: Box<dyn FnOnce(ServiceErrorOr<Vec<u8>>)>,
    );

    /// Certifies `signing_key_id` with `attestation_key_id` and `challenge`.
    fn certify_slowly_async(
        &self,
        attestation_key_id: UnexportableAttestationKeyId,
        signing_key_id: UnexportableSigningKeyId,
        challenge: &[u8],
        priority: BackgroundTaskPriority,
        callback: Box<dyn FnOnce(ServiceErrorOr<AttestationStatement>)>,
    );

    /// Deletes the keys. The entries are invalid afterwards, even on error.
    /// Calls `callback` with the number of deleted keys.
    fn delete_keys_slowly_async(
        &self,
        key_ids: &[UnexportableSigningKeyId],
        priority: BackgroundTaskPriority,
        callback: Box<dyn FnOnce(ServiceErrorOr<usize>)>,
    );

    /// Deletes all keys of this service, and calls `callback` with the count.
    fn delete_all_keys_slowly_async(&self, callback: Box<dyn FnOnce(ServiceErrorOr<usize>)>);

    /// The DER SubjectPublicKeyInfo of the key.
    fn get_subject_public_key_info(
        &self,
        key_id: &UnexportableSigningKeyId,
    ) -> ServiceErrorOr<Vec<u8>>;

    /// The key in a form that `from_wrapped_signing_key_slowly_async` accepts.
    fn get_wrapped_key(&self, key_id: &UnexportableSigningKeyId) -> ServiceErrorOr<Vec<u8>>;

    /// The algorithm of the key.
    fn get_algorithm(&self, key_id: &UnexportableSigningKeyId) -> ServiceErrorOr<SignatureKind>;

    /// The tag of the key.
    fn get_key_tag(&self, key_id: &UnexportableSigningKeyId) -> ServiceErrorOr<String>;

    /// When the key was created.
    fn get_creation_time(&self, key_id: &UnexportableSigningKeyId) -> ServiceErrorOr<Time>;
}
