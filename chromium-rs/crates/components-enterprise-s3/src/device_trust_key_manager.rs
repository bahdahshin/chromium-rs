// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/device_trust/core/device_trust_key_manager.h`.
//!
//! The interface is a trait. Its callbacks are boxed `FnOnce`s.

use chromium_proto::components::policy::proto::device_management_backend::BrowserPublicKeyUploadRequest_KeyTrustLevel as KeyTrustLevel;
use crypto_obsolete_s1::sign::SignatureKind;

/// `DeviceTrustKeyManager::KeyRotationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyRotationResult {
    Success = 0,
    Failure = 1,
    Cancellation = 2,
}

/// `DeviceTrustKeyManager::PermanentFailure`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermanentFailure {
    /// A 409 was returned when the key was first uploaded: a key already exists
    /// remotely and an admin must clear it.
    CreationUploadConflict = 0,
    /// The browser lacks permissions to set up the Device Trust connector.
    InsufficientPermissions = 1,
    /// A platform requirement was not met.
    OsRestriction = 2,
    /// Something is missing from the installation.
    InvalidInstallation = 3,
}

/// `DeviceTrustKeyManager::KeyMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyMetadata {
    pub trust_level: KeyTrustLevel,
    pub algorithm: SignatureKind,
    /// The SubjectPublicKeyInfo of the key. It is binary data.
    pub spki_bytes: Vec<u8>,
    pub synchronization_response_code: Option<i32>,
    pub permanent_failure: Option<PermanentFailure>,
}

impl Default for KeyMetadata {
    fn default() -> Self {
        Self {
            trust_level: KeyTrustLevel::default(),
            algorithm: SignatureKind::RsaPkcs1Sha1,
            spki_bytes: Vec::new(),
            synchronization_response_code: None,
            permanent_failure: None,
        }
    }
}

/// `DeviceTrustKeyManager`: starts the creation and rotation of the signing key,
/// caches it, and gives access to its methods.
pub trait DeviceTrustKeyManager {
    /// `StartInitialization()`: loads the key or starts its creation. It may be
    /// called again, for example on policy updates.
    fn start_initialization(&mut self);

    /// `RotateKey()`: updates the serialized key, uploads it with `nonce`, and
    /// then updates the cached key. `callback` gets the outcome. The nonce is
    /// bytes, as the C++ `std::string` may hold any.
    fn rotate_key(&mut self, nonce: &[u8], callback: Box<dyn FnOnce(KeyRotationResult) + '_>);

    /// `ExportPublicKeyAsync()`: exports the SubjectPublicKeyInfo of the public
    /// key. The C++ keeps these DER bytes in a `std::string`, so they are bytes
    /// here too.
    fn export_public_key_async(&mut self, callback: Box<dyn FnOnce(Option<Vec<u8>>) + '_>);

    /// `SignStringAsync()`: signs `data` with the signing key. `data` is bytes:
    /// the C++ takes a `std::string`, which may hold any bytes.
    fn sign_string_async(&mut self, data: &[u8], callback: Box<dyn FnOnce(Option<Vec<u8>>) + '_>);

    /// `GetLoadedKeyMetadata()`: the metadata of the loaded key, if any.
    fn get_loaded_key_metadata(&self) -> Option<KeyMetadata>;

    /// `HasPermanentFailure()`: true after a failure that retrying cannot fix.
    /// It lasts until the browser restarts.
    fn has_permanent_failure(&self) -> bool;
}
