// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/crypto/gcm_message_cryptographer.h` and
//! `.cc`.
//!
//! Messages delivered through GCM may be encrypted according to the IETF Web
//! Push protocol, in two versions of the draft. This module encrypts and
//! decrypts such messages with AEAD_AES_128_GCM and a 16-byte tag.
//!
//! The primitives are supplied by the caller: HKDF-SHA256 through
//! [`crypto_s1::primitives::Primitives`], and AES-128-GCM through
//! [`crypto_s2::aead::AeadLibrary`]. The logic around them (the info strings,
//! the record padding and the size checks) is in this module.

use crypto_s1::hash::HashKind;
use crypto_s1::primitives::Primitives;
use crypto_s2::aead::{self, AeadLibrary, Algorithm};

/// The default record size of httpbis-encryption-encoding-06.
const DEFAULT_RECORD_SIZE: usize = 4096;

/// Key size, in bytes, of a valid AEAD_AES_128_GCM key.
const CONTENT_ENCRYPTION_KEY_SIZE: usize = 16;

/// Size, in bytes, of the nonce for a record. It must be at least the size of
/// a `u64`, which the record sequence number uses in draft-03 and later.
const NONCE_SIZE: usize = 12;

/// Size, in bytes, of the authentication tag included in the messages.
const AUTHENTICATION_TAG_BYTES: usize = 16;

/// Salt size, in bytes, that is used together with the key to create a unique
/// content encryption key for a given message.
const SALT_SIZE: usize = 16;

/// The size of an uncompressed P-256 point, which the keys must have.
const UNCOMPRESSED_P256_POINT_SIZE: usize = 65;

/// The size of the ECDH shared secret.
const ECDH_SHARED_SECRET_SIZE: usize = 32;

/// The size of the authentication secret.
const AUTH_SECRET_SIZE: usize = 16;

/// Version of the encryption scheme desired by the consumer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    /// <https://tools.ietf.org/html/draft-ietf-webpush-encryption-03>
    Draft03,
    /// <https://tools.ietf.org/html/draft-ietf-webpush-encryption-08> (WGLC)
    Draft08,
}

/// Type of encoding to produce in
/// [`EncryptionScheme::generate_info_for_content_encoding`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodingType {
    ContentEncryptionKey,
    Nonce,
}

/// The keying material of one message. The C++ methods take these five
/// strings as separate arguments.
#[derive(Clone, Copy, Debug)]
pub struct MessageKeys<'a> {
    /// The recipient's key as an uncompressed P-256 EC point.
    pub recipient_public_key: &'a [u8],
    /// The sender's key as an uncompressed P-256 EC point.
    pub sender_public_key: &'a [u8],
    /// The 32-byte shared secret between the key pairs.
    pub ecdh_shared_secret: &'a [u8],
    /// The 16-byte prearranged secret between recipient and sender.
    pub auth_secret: &'a [u8],
    /// The 16-byte salt unique to the message.
    pub salt: &'a [u8],
}

/// The part of the encryption scheme that differs between the two drafts. The
/// C++ `GCMMessageCryptographer::EncryptionScheme`.
pub trait EncryptionScheme {
    /// Derives the pseudo random key (PRK) to use for deriving the content
    /// encryption key and the nonce.
    fn derive_pseudo_random_key(
        &self,
        primitives: &dyn Primitives,
        recipient_public_key: &[u8],
        sender_public_key: &[u8],
        ecdh_shared_secret: &[u8],
        auth_secret: &[u8],
    ) -> Vec<u8>;

    /// Generates the info string used for generating the content encryption key
    /// and the nonce used for the cryptographic transformation.
    fn generate_info_for_content_encoding(
        &self,
        encoding_type: EncodingType,
        recipient_public_key: &[u8],
        sender_public_key: &[u8],
    ) -> Vec<u8>;

    /// Creates an encryption record to contain the given `plaintext`.
    fn create_record(&self, plaintext: &[u8]) -> Vec<u8>;

    /// Validates that `ciphertext_size` is valid following the scheme.
    fn validate_ciphertext_size(&self, ciphertext_size: usize, record_size: usize) -> bool;

    /// Verifies that the padding included in `record` is valid and removes it
    /// from the slice. Returns whether the padding was valid. On failure the
    /// slice may already have been advanced, as in the C++ code.
    fn validate_and_remove_padding(&self, record: &mut &[u8]) -> bool;
}

/// Encrypts and decrypts messages of one version of the Web Push scheme.
///
/// The C++ class stores the scheme in a `unique_ptr`. Here it is a boxed trait
/// object, and the primitives are borrowed from the caller.
pub struct GcmMessageCryptographer<'a, A: AeadLibrary> {
    primitives: &'a dyn Primitives,
    aead: &'a A,
    encryption_scheme: Box<dyn EncryptionScheme>,
}

/// The direction of a record transformation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Encrypt,
    Decrypt,
}

impl<'a, A: AeadLibrary> GcmMessageCryptographer<'a, A> {
    /// Size, in bytes, of the authentication tag included in the messages.
    pub const AUTHENTICATION_TAG_BYTES: usize = AUTHENTICATION_TAG_BYTES;

    /// Salt size, in bytes, that is used together with the key to create a
    /// unique content encryption key for a given message.
    pub const SALT_SIZE: usize = SALT_SIZE;

    /// Creates a new cryptographer for `version` of the encryption scheme.
    pub fn new(version: Version, primitives: &'a dyn Primitives, aead: &'a A) -> Self {
        let encryption_scheme: Box<dyn EncryptionScheme> = match version {
            Version::Draft03 => Box::new(WebPushEncryptionDraft03),
            Version::Draft08 => Box::new(WebPushEncryptionDraft08),
        };
        Self {
            primitives,
            aead,
            encryption_scheme,
        }
    }

    /// Encrypts `plaintext`. Returns the record size to advertise and the
    /// ciphertext, or `None` if encryption failed.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if the sizes of the keys are not the sizes of
    /// the scheme (65, 65, 32, 16 and 16 bytes).
    pub fn encrypt(&self, keys: &MessageKeys<'_>, plaintext: &[u8]) -> Option<(usize, Vec<u8>)> {
        check_key_sizes(keys);

        let prk = self.encryption_scheme.derive_pseudo_random_key(
            self.primitives,
            keys.recipient_public_key,
            keys.sender_public_key,
            keys.ecdh_shared_secret,
            keys.auth_secret,
        );
        let content_encryption_key = self.derive_content_encryption_key(
            keys.recipient_public_key,
            keys.sender_public_key,
            &prk,
            keys.salt,
        );
        let nonce = self.derive_nonce(
            keys.recipient_public_key,
            keys.sender_public_key,
            &prk,
            keys.salt,
        );

        let record = self.encryption_scheme.create_record(plaintext);
        let encrypted_record =
            self.transform_record(Direction::Encrypt, &record, &content_encryption_key, &nonce)?;

        // The advertised record size must be at least one more than the padded
        // plaintext to ensure only one record.
        let record_size = DEFAULT_RECORD_SIZE.max(record.len() + 1);
        Some((record_size, encrypted_record))
    }

    /// Decrypts `ciphertext`, which was encrypted into a record of
    /// `record_size` bytes. Returns the plaintext, or `None` if decryption or
    /// the padding check failed.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if the sizes of the keys are not the sizes of
    /// the scheme.
    pub fn decrypt(
        &self,
        keys: &MessageKeys<'_>,
        ciphertext: &[u8],
        record_size: usize,
    ) -> Option<Vec<u8>> {
        check_key_sizes(keys);

        if record_size <= 1 {
            // The C++ logs "Invalid record size passed." here.
            return None;
        }

        let prk = self.encryption_scheme.derive_pseudo_random_key(
            self.primitives,
            keys.recipient_public_key,
            keys.sender_public_key,
            keys.ecdh_shared_secret,
            keys.auth_secret,
        );
        let content_encryption_key = self.derive_content_encryption_key(
            keys.recipient_public_key,
            keys.sender_public_key,
            &prk,
            keys.salt,
        );
        let nonce = self.derive_nonce(
            keys.recipient_public_key,
            keys.sender_public_key,
            &prk,
            keys.salt,
        );

        if !self
            .encryption_scheme
            .validate_ciphertext_size(ciphertext.len(), record_size)
        {
            return None;
        }

        let decrypted_record = self.transform_record(
            Direction::Decrypt,
            ciphertext,
            &content_encryption_key,
            &nonce,
        )?;
        debug_assert!(!decrypted_record.is_empty());

        let mut record: &[u8] = &decrypted_record;
        if !self
            .encryption_scheme
            .validate_and_remove_padding(&mut record)
        {
            return None;
        }
        Some(record.to_vec())
    }

    /// Runs AES-128-GCM over `input` in the given direction. Returns `None`
    /// if the tag does not verify when decrypting.
    fn transform_record(
        &self,
        direction: Direction,
        input: &[u8],
        key: &[u8],
        nonce: &[u8],
    ) -> Option<Vec<u8>> {
        const NO_ASSOCIATED_DATA: &[u8] = &[];
        match direction {
            Direction::Encrypt => Some(aead::seal(
                self.aead,
                Algorithm::Aes128Gcm,
                key,
                input,
                nonce,
                NO_ASSOCIATED_DATA,
            )),
            Direction::Decrypt => aead::open(
                self.aead,
                Algorithm::Aes128Gcm,
                key,
                input,
                nonce,
                NO_ASSOCIATED_DATA,
            ),
        }
    }

    /// Derives the content encryption key from `ecdh_shared_secret` and `salt`.
    fn derive_content_encryption_key(
        &self,
        recipient_public_key: &[u8],
        sender_public_key: &[u8],
        ecdh_shared_secret: &[u8],
        salt: &[u8],
    ) -> Vec<u8> {
        let info = self.encryption_scheme.generate_info_for_content_encoding(
            EncodingType::ContentEncryptionKey,
            recipient_public_key,
            sender_public_key,
        );
        hkdf_sha256(
            self.primitives,
            ecdh_shared_secret,
            salt,
            &info,
            CONTENT_ENCRYPTION_KEY_SIZE,
        )
    }

    /// Derives the nonce from `ecdh_shared_secret` and `salt`.
    ///
    /// The draft-httpbis-encryption-encoding-02 XOR with the record sequence
    /// number is not applied: Web Push has a single record per message.
    fn derive_nonce(
        &self,
        recipient_public_key: &[u8],
        sender_public_key: &[u8],
        ecdh_shared_secret: &[u8],
        salt: &[u8],
    ) -> Vec<u8> {
        let info = self.encryption_scheme.generate_info_for_content_encoding(
            EncodingType::Nonce,
            recipient_public_key,
            sender_public_key,
        );
        hkdf_sha256(self.primitives, ecdh_shared_secret, salt, &info, NONCE_SIZE)
    }
}

/// Checks the sizes of the keying material, as the C++ DCHECKs do.
fn check_key_sizes(keys: &MessageKeys<'_>) {
    debug_assert_eq!(
        keys.recipient_public_key.len(),
        UNCOMPRESSED_P256_POINT_SIZE
    );
    debug_assert_eq!(keys.sender_public_key.len(), UNCOMPRESSED_P256_POINT_SIZE);
    debug_assert_eq!(keys.ecdh_shared_secret.len(), ECDH_SHARED_SECRET_SIZE);
    debug_assert_eq!(keys.auth_secret.len(), AUTH_SECRET_SIZE);
    debug_assert_eq!(keys.salt.len(), SALT_SIZE);
}

/// The C++ `HkdfSha256` helper: HKDF with SHA-256 that returns `size` bytes.
fn hkdf_sha256(
    primitives: &dyn Primitives,
    secret: &[u8],
    salt: &[u8],
    info: &[u8],
    size: usize,
) -> Vec<u8> {
    let mut result = vec![0u8; size];
    crypto_s1::kdf::hkdf(
        primitives,
        HashKind::Sha256,
        secret,
        salt,
        info,
        &mut result,
    );
    result
}

/// Appends `key` preceded by its length as a two-octet big-endian integer.
///
/// # Panics
///
/// Panics if `key` is longer than 65535 bytes, as the C++ `checked_cast` does.
fn push_length_prefixed_key(out: &mut Vec<u8>, key: &[u8]) {
    assert!(
        key.len() <= usize::from(u16::MAX),
        "public key too long for a two-octet length"
    );
    let length = u16::try_from(key.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(key);
}

/// Draft 03 of the Web Push Encryption standard.
///
/// <https://tools.ietf.org/html/draft-ietf-webpush-encryption-03>
/// <https://tools.ietf.org/html/draft-ietf-httpbis-encryption-encoding-02>
struct WebPushEncryptionDraft03;

impl EncryptionScheme for WebPushEncryptionDraft03 {
    fn derive_pseudo_random_key(
        &self,
        primitives: &dyn Primitives,
        _recipient_public_key: &[u8],
        _sender_public_key: &[u8],
        ecdh_shared_secret: &[u8],
        auth_secret: &[u8],
    ) -> Vec<u8> {
        // The info string includes the NUL terminator, as in the C++ code.
        const INFO: &[u8] = b"Content-Encoding: auth\0";
        hkdf_sha256(
            primitives,
            ecdh_shared_secret,
            auth_secret,
            INFO,
            ECDH_SHARED_SECRET_SIZE,
        )
    }

    /// The info parameter for an HKDF value, as defined by
    /// draft-ietf-webpush-encryption-03:
    ///
    /// ```text
    /// cek_info = "Content-Encoding: aesgcm" || 0x00 || context
    /// nonce_info = "Content-Encoding: nonce" || 0x00 || context
    ///
    /// context = "P-256" || 0x00 ||
    ///           length(recipient_public) || recipient_public ||
    ///           length(sender_public) || sender_public
    /// ```
    ///
    /// The lengths are two-octet unsigned integers in network byte order.
    fn generate_info_for_content_encoding(
        &self,
        encoding_type: EncodingType,
        recipient_public_key: &[u8],
        sender_public_key: &[u8],
    ) -> Vec<u8> {
        let mut info = b"Content-Encoding: ".to_vec();
        match encoding_type {
            EncodingType::ContentEncryptionKey => info.extend_from_slice(b"aesgcm"),
            EncodingType::Nonce => info.extend_from_slice(b"nonce"),
        }
        info.push(0x00);
        info.extend_from_slice(b"P-256");
        info.push(0x00);
        push_length_prefixed_key(&mut info, recipient_public_key);
        push_length_prefixed_key(&mut info, sender_public_key);
        info
    }

    /// Draft-03 puts the padding at the beginning of the message: a two-octet
    /// padding length, then that many zero octets. No padding is added here.
    fn create_record(&self, plaintext: &[u8]) -> Vec<u8> {
        let mut record = Vec::with_capacity(2 + plaintext.len());
        record.extend_from_slice(&[0x00, 0x00]);
        record.extend_from_slice(plaintext);
        record
    }

    fn validate_ciphertext_size(&self, ciphertext_size: usize, record_size: usize) -> bool {
        ciphertext_size >= 2 + AUTHENTICATION_TAG_BYTES
            && ciphertext_size <= record_size + AUTHENTICATION_TAG_BYTES
    }

    fn validate_and_remove_padding(&self, record: &mut &[u8]) -> bool {
        // Records must hold the two-octet padding length.
        if record.len() < 2 {
            return false;
        }
        let padding_length = (usize::from(record[0]) << 8) | usize::from(record[1]);
        *record = &record[2..];

        if padding_length > record.len() {
            return false;
        }
        if record[..padding_length].iter().any(|&byte| byte != 0) {
            return false;
        }
        *record = &record[padding_length..];
        true
    }
}

/// Draft 08 of the Web Push Encryption standard.
///
/// <https://tools.ietf.org/html/draft-ietf-webpush-encryption-08>
/// <https://tools.ietf.org/html/draft-ietf-httpbis-encryption-encoding-07>
struct WebPushEncryptionDraft08;

impl EncryptionScheme for WebPushEncryptionDraft08 {
    fn derive_pseudo_random_key(
        &self,
        primitives: &dyn Primitives,
        recipient_public_key: &[u8],
        sender_public_key: &[u8],
        ecdh_shared_secret: &[u8],
        auth_secret: &[u8],
    ) -> Vec<u8> {
        debug_assert_eq!(recipient_public_key.len(), UNCOMPRESSED_P256_POINT_SIZE);
        debug_assert_eq!(sender_public_key.len(), UNCOMPRESSED_P256_POINT_SIZE);

        // The info string includes the NUL terminator, as in the C++ code.
        let mut info = b"WebPush: info\0".to_vec();
        info.extend_from_slice(recipient_public_key);
        info.extend_from_slice(sender_public_key);
        hkdf_sha256(
            primitives,
            ecdh_shared_secret,
            auth_secret,
            &info,
            ECDH_SHARED_SECRET_SIZE,
        )
    }

    /// The public keys are in the PRK in draft 08, so the info string has only
    /// the encoding type.
    fn generate_info_for_content_encoding(
        &self,
        encoding_type: EncodingType,
        _recipient_public_key: &[u8],
        _sender_public_key: &[u8],
    ) -> Vec<u8> {
        let mut info = b"Content-Encoding: ".to_vec();
        match encoding_type {
            EncodingType::ContentEncryptionKey => info.extend_from_slice(b"aes128gcm"),
            EncodingType::Nonce => info.extend_from_slice(b"nonce"),
        }
        info.push(0x00);
        info
    }

    /// Draft 08 puts the padding after the plaintext: a delimiter octet 0x02
    /// for the final record. No further padding is added.
    fn create_record(&self, plaintext: &[u8]) -> Vec<u8> {
        let mut record = Vec::with_capacity(plaintext.len() + 1);
        record.extend_from_slice(plaintext);
        record.push(0x02);
        record
    }

    fn validate_ciphertext_size(&self, ciphertext_size: usize, record_size: usize) -> bool {
        ciphertext_size > AUTHENTICATION_TAG_BYTES
            && ciphertext_size <= record_size + AUTHENTICATION_TAG_BYTES
    }

    fn validate_and_remove_padding(&self, record: &mut &[u8]) -> bool {
        let length = record.len();
        debug_assert!(length >= 1);

        // Scan from the end: zero octets are padding, and the first 0x02 is the
        // delimiter. Any other octet makes the record invalid.
        let mut padding_length = 1;
        while padding_length <= length {
            let offset = length - padding_length;
            let Some(&octet) = record.get(offset) else {
                return false;
            };
            if octet == 0x02 {
                break;
            }
            if octet != 0x00 {
                return false;
            }
            padding_length += 1;
        }

        // No delimiter was found.
        if padding_length > length {
            return false;
        }
        *record = &record[..length - padding_length];
        true
    }
}

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
