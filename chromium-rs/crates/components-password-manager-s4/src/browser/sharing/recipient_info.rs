// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sharing/recipient_info.h`
//! and `recipient_info.cc`.

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey;

/// `password_manager::PublicKey`: the public key of a recipient.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublicKey {
    /// Base64 representation of the 32 byte X25519 public key.
    pub key: String,
    /// The key version.
    pub key_version: u32,
}

impl PublicKey {
    /// `PublicKey::ToProto()`.
    ///
    /// # Panics
    ///
    /// Panics if `key` is not valid base64, as the C++ `CHECK` does.
    pub fn to_proto(&self) -> CrossUserSharingPublicKey {
        // The bytes of the x25519 key may not be valid UTF-8, so the key is kept
        // as base64 text and decoded here.
        let decoded = base64_decode(&self.key);
        assert!(decoded.is_some(), "the public key is not valid base64");
        CrossUserSharingPublicKey {
            version: Some(self.key_version as i32),
            x25519_public_key: decoded,
            ..CrossUserSharingPublicKey::default()
        }
    }

    /// `PublicKey::FromProto(proto_public_key)`.
    pub fn from_proto(proto_public_key: &CrossUserSharingPublicKey) -> Self {
        Self {
            key: base64_encode(proto_public_key.x25519_public_key()),
            key_version: proto_public_key.version() as u32,
        }
    }
}

/// `password_manager::RecipientInfo`: a user who can receive shared passwords.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecipientInfo {
    /// The user identifier of the recipient (an obfuscated Gaia ID).
    pub user_id: String,
    /// The user name of the recipient, for display in the UI.
    pub user_name: String,
    /// The email address of the recipient, for display in the UI.
    pub email: String,
    /// The URL of the profile picture of the recipient, for display in the UI.
    pub profile_image_url: String,
    /// The public key of the recipient.
    pub public_key: PublicKey,
}
