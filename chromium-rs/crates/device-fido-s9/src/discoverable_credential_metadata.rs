// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/discoverable_credential_metadata.h` and
//! `device/fido/discoverable_credential_metadata.cc`: information about a
//! credential that may be available silently, namely its credential ID and its
//! user information.

use chromium_base::time::Time;
use device_fido_s1::fido_transport_protocol::FidoTransportProtocolSet;
use device_fido_s1::fido_types::AuthenticatorType;
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;

/// `device::DiscoverableCredentialMetadata`.
#[derive(Clone, Debug)]
pub struct DiscoverableCredentialMetadata {
    /// `source`. The default is `AuthenticatorType::kOther`.
    pub source: AuthenticatorType,
    /// `rp_id`.
    pub rp_id: String,
    /// `cred_id`.
    pub cred_id: Vec<u8>,
    /// `user`.
    pub user: PublicKeyCredentialUserEntity,
    /// `system_created` is set to true for credentials that were created
    /// automatically by the system. This can happen on Windows where (at least)
    /// a credential for login.microsoft.com can be auto-created for users.
    pub system_created: bool,
    /// The localized display name of the credential provider reported by the OS
    /// API. On macOS 14+, AuthenticationServices populates this for *all*
    /// credentials, including Apple's built-in manager ("Passwords" on macOS 15+,
    /// "iCloud Keychain" on macOS 14) as well as third-party credential provider
    /// extensions ("1Password", "Bitwarden", etc.). On Windows (webauthn.dll
    /// v8+), this is populated only for third-party plugin authenticators and is
    /// nullopt for built-in Windows Hello.
    pub provider_name: Option<String>,
    /// True when the credential originated from Apple Passwords, as opposed to
    /// another provider. This affects what icon will be shown for this
    /// credential in UI.
    pub is_apple_passwords: bool,
    /// The transports that this credential supports, as reported by the
    /// platform API. May be empty if the platform does not provide transport
    /// information.
    pub transports: FidoTransportProtocolSet,
    /// Time when this passkey was last successfully asserted. Can be nullopt for
    /// platform provided credentials.
    pub last_used_time: Option<Time>,
}

impl DiscoverableCredentialMetadata {
    /// `DiscoverableCredentialMetadata(source, rp_id, cred_id, user,
    /// provider_name, last_used_time)`. The C++ default of `last_used_time` is
    /// `base::Time()`, which is passed here as `Some(Time::default())`.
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
    /// The default constructor. Every member has its default value, and
    /// `last_used_time` is nullopt.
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

impl PartialEq for DiscoverableCredentialMetadata {
    /// `operator==`: compares only the RP ID, the credential ID and the user.
    fn eq(&self, other: &Self) -> bool {
        self.rp_id == other.rp_id && self.cred_id == other.cred_id && self.user == other.user
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: &[u8]) -> PublicKeyCredentialUserEntity {
        PublicKeyCredentialUserEntity {
            id: id.to_vec(),
            ..Default::default()
        }
    }

    #[test]
    fn default_has_no_last_used_time_and_other_source() {
        let m = DiscoverableCredentialMetadata::default();
        assert_eq!(m.source, AuthenticatorType::Other);
        assert_eq!(m.last_used_time, None);
        assert!(!m.system_created);
        assert!(!m.is_apple_passwords);
        assert!(m.provider_name.is_none());
        assert!(m.transports.is_empty());
    }

    #[test]
    fn constructor_stores_its_arguments() {
        let m = DiscoverableCredentialMetadata::new(
            AuthenticatorType::ChromeOs,
            "example.com".to_string(),
            vec![1, 2, 3],
            user(&[9]),
            Some("Provider".to_string()),
            Some(Time::default()),
        );
        assert_eq!(m.source, AuthenticatorType::ChromeOs);
        assert_eq!(m.rp_id, "example.com");
        assert_eq!(m.cred_id, vec![1, 2, 3]);
        assert_eq!(m.user.id, vec![9]);
        assert_eq!(m.provider_name.as_deref(), Some("Provider"));
        assert_eq!(m.last_used_time, Some(Time::default()));
        assert!(!m.system_created);
    }

    #[test]
    fn equality_ignores_source_and_flags() {
        let a = DiscoverableCredentialMetadata::new(
            AuthenticatorType::ChromeOs,
            "a.com".to_string(),
            vec![1],
            user(&[2]),
            None,
            None,
        );
        let mut b = a.clone();
        b.source = AuthenticatorType::Phone;
        b.system_created = true;
        b.is_apple_passwords = true;
        b.last_used_time = None;
        assert!(a == b);

        b.cred_id = vec![7];
        assert!(a != b);
    }

    #[test]
    fn equality_compares_rp_id_and_user() {
        let a = DiscoverableCredentialMetadata::new(
            AuthenticatorType::Other,
            "a.com".to_string(),
            vec![1],
            user(&[2]),
            None,
            None,
        );
        let mut other_rp = a.clone();
        other_rp.rp_id = "b.com".to_string();
        assert!(a != other_rp);

        let mut other_user = a.clone();
        other_user.user = user(&[3]);
        assert!(a != other_user);
    }
}
