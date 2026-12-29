// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `device/fido/discoverable_credential_metadata.h` that
//! `fido_authenticator.h` needs: the `DiscoverableCredentialMetadata` record.
//! Its functions are in the `.cc` file, which is not in this slice.

use chromium_base::time::Time;
use device_fido_s1::fido_transport_protocol::FidoTransportProtocolSet;
use device_fido_s1::fido_types::AuthenticatorType;
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;

/// `device::DiscoverableCredentialMetadata`: a credential that may be
/// available silently, with its credential ID and user information.
#[derive(Clone, Debug, PartialEq)]
pub struct DiscoverableCredentialMetadata {
    /// The authenticator that holds the credential.
    pub source: AuthenticatorType,
    /// The relying party ID.
    pub rp_id: String,
    /// The credential ID.
    pub cred_id: Vec<u8>,
    /// The user of the credential.
    pub user: PublicKeyCredentialUserEntity,
    /// Set to true for credentials that the system created by itself.
    pub system_created: bool,
    /// The localized display name of the credential provider, as reported by
    /// the operating system.
    pub provider_name: Option<String>,
    /// True when the credential came from Apple Passwords.
    pub is_apple_passwords: bool,
    /// The transports that the platform reports for the credential. May be
    /// empty.
    pub transports: FidoTransportProtocolSet,
    /// When the passkey was last asserted. `None` for platform credentials
    /// that do not say.
    pub last_used_time: Option<Time>,
}

impl DiscoverableCredentialMetadata {
    /// The constructor that takes the source, the relying party, the credential
    /// ID, the user, the provider name and the last use time. The C++ default
    /// for the last use time is `base::Time()`, which the caller passes as
    /// `Some(Time::default())`.
    pub fn new(
        source: AuthenticatorType,
        rp_id: String,
        cred_id: Vec<u8>,
        user: PublicKeyCredentialUserEntity,
        provider_name: Option<String>,
        last_used_time: Option<Time>,
    ) -> Self {
        Self {
            source,
            rp_id,
            cred_id,
            user,
            system_created: false,
            provider_name,
            is_apple_passwords: false,
            transports: FidoTransportProtocolSet::new(),
            last_used_time,
        }
    }
}

impl Default for DiscoverableCredentialMetadata {
    /// The default constructor: source `kOther`, and no other values.
    fn default() -> Self {
        Self {
            source: AuthenticatorType::Other,
            rp_id: String::new(),
            cred_id: Vec::new(),
            user: PublicKeyCredentialUserEntity::default(),
            system_created: false,
            provider_name: None,
            is_apple_passwords: false,
            transports: FidoTransportProtocolSet::new(),
            last_used_time: None,
        }
    }
}
