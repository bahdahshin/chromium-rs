// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `device/fido/credential_management.h` that
//! `fido_authenticator.h` needs: the response types of the credential
//! management commands. The request types, the `Parse` functions and the
//! `EnumerateRPsResponse` are not in this slice.

use device_fido_s1::fido_constants::LARGE_BLOB_KEY_LENGTH;
use device_fido_s3::pin::EmptyResponse;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
use device_fido_s5::public_key_credential_rp_entity::PublicKeyCredentialRpEntity;

/// `device::CredentialsMetadataResponse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CredentialsMetadataResponse {
    pub num_existing_credentials: usize,
    pub num_estimated_remaining_credentials: usize,
}

/// `device::EnumerateCredentialsResponse`: one discoverable credential of a
/// relying party.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumerateCredentialsResponse {
    pub user: PublicKeyCredentialUserEntity,
    pub credential_id: PublicKeyCredentialDescriptor,
    pub credential_count: usize,
    pub large_blob_key: Option<[u8; LARGE_BLOB_KEY_LENGTH]>,
}

/// `device::AggregatedEnumerateCredentialsResponse`: the credentials of one
/// relying party.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AggregatedEnumerateCredentialsResponse {
    pub rp: PublicKeyCredentialRpEntity,
    pub credentials: Vec<EnumerateCredentialsResponse>,
}

impl AggregatedEnumerateCredentialsResponse {
    /// `AggregatedEnumerateCredentialsResponse(PublicKeyCredentialRpEntity)`:
    /// the relying party, with no credentials yet.
    pub fn new(rp: PublicKeyCredentialRpEntity) -> Self {
        Self {
            rp,
            credentials: Vec::new(),
        }
    }
}

/// `device::DeleteCredentialResponse`.
pub type DeleteCredentialResponse = EmptyResponse;

/// `device::UpdateUserInformationResponse`.
pub type UpdateUserInformationResponse = EmptyResponse;
