// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/secure_message_delegate.h` and
//! `.cc`.
//!
//! The C++ uses the messages of `third_party/securemessage/proto`, which is not
//! in the source tree. The enum types `securemessage::EncScheme` and
//! `securemessage::SigScheme`, and the `securemessage::Header` message, are
//! associated types of [`SecureMessageDelegate`]. The caller gives them.
//!
//! Keys, payloads and metadata are binary in C++ `std::string`s, so they are
//! `Vec<u8>` here. Key identifiers are text, and are `String`.

/// `SecureMessageDelegate::CreateOptions`. The C++ leaves the enum fields
/// uninitialized; here they start with the default of the enum type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateOptions<EncScheme, SigScheme> {
    /// The scheme used to encrypt the message.
    pub encryption_scheme: EncScheme,
    /// The scheme used to sign the message.
    pub signature_scheme: SigScheme,
    /// Additional data that is used as part of the signature computation but
    /// not included in the message contents.
    pub associated_data: Vec<u8>,
    /// Plain-text data included in the message header.
    pub public_metadata: Vec<u8>,
    /// Identifies the key to use for verifying the message signature.
    pub verification_key_id: String,
    /// Identifies the key to use for decrypting the message.
    pub decryption_key_id: String,
}

impl<EncScheme: Default, SigScheme: Default> Default for CreateOptions<EncScheme, SigScheme> {
    fn default() -> Self {
        Self {
            encryption_scheme: EncScheme::default(),
            signature_scheme: SigScheme::default(),
            associated_data: Vec::new(),
            public_metadata: Vec::new(),
            verification_key_id: String::new(),
            decryption_key_id: String::new(),
        }
    }
}

/// `SecureMessageDelegate::UnwrapOptions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnwrapOptions<EncScheme, SigScheme> {
    /// The scheme used to decrypt the message.
    pub encryption_scheme: EncScheme,
    /// The scheme used to verify the message signature.
    pub signature_scheme: SigScheme,
    /// Additional data that is used as part of the signature computation but
    /// not included in the message contents.
    pub associated_data: Vec<u8>,
}

impl<EncScheme: Default, SigScheme: Default> Default for UnwrapOptions<EncScheme, SigScheme> {
    fn default() -> Self {
        Self {
            encryption_scheme: EncScheme::default(),
            signature_scheme: SigScheme::default(),
            associated_data: Vec::new(),
        }
    }
}

/// `GenerateKeyPairCallback`: the public key and the private key.
pub type GenerateKeyPairCallback = Box<dyn FnOnce(Vec<u8>, Vec<u8>)>;

/// `DeriveKeyCallback`: the derived symmetric key.
pub type DeriveKeyCallback = Box<dyn FnOnce(Vec<u8>)>;

/// `CreateSecureMessageCallback`: the serialized message, or an empty vector on
/// failure.
pub type CreateSecureMessageCallback = Box<dyn FnOnce(Vec<u8>)>;

/// `UnwrapSecureMessageCallback`: whether the message was verified, the payload
/// and the header. The payload and the header are empty unless the message was
/// verified.
pub type UnwrapSecureMessageCallback<Header> = Box<dyn FnOnce(bool, Vec<u8>, Header)>;

/// `SecureMessageDelegate`: the asynchronous cryptography of secure messages.
pub trait SecureMessageDelegate {
    /// `securemessage::EncScheme`.
    type EncScheme: Clone + Default;
    /// `securemessage::SigScheme`.
    type SigScheme: Clone + Default;
    /// `securemessage::Header`. The default is used when unwrapping fails.
    type Header: Default;

    /// Generates a new asymmetric key pair.
    fn generate_key_pair(&self, callback: GenerateKeyPairCallback);

    /// Derives a symmetric key from our private key and the remote device's
    /// public key.
    fn derive_key(&self, private_key: &[u8], public_key: &[u8], callback: DeriveKeyCallback);

    /// Creates a new secure message with `payload`, given `key` and
    /// `create_options`.
    fn create_secure_message(
        &self,
        payload: &[u8],
        key: &[u8],
        create_options: &CreateOptions<Self::EncScheme, Self::SigScheme>,
        callback: CreateSecureMessageCallback,
    );

    /// Unwraps `serialized_message`, given `key` and `unwrap_options`.
    fn unwrap_secure_message(
        &self,
        serialized_message: &[u8],
        key: &[u8],
        unwrap_options: &UnwrapOptions<Self::EncScheme, Self::SigScheme>,
        callback: UnwrapSecureMessageCallback<Self::Header>,
    );
}
