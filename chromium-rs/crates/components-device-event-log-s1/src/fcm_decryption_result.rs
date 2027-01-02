// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/fcm/crypto/fcm_decryption_result.{h,cc}`: the result of
//! decrypting an incoming FCM message, and the text that explains it on
//! chrome://gcm-internals/.
//!
//! The values are recorded with UMA, so they must not change. The C++ value
//! `ENUM_SIZE` is not a variant here: the enum has only the results, so a
//! value of the enum always has a text.

/// `fcm::FcmDecryptionResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum FcmDecryptionResult {
    /// The message had not been encrypted by the sender.
    Unencrypted = 0,
    /// The message had been encrypted by the sender, and could successfully be
    /// decrypted for the registration it has been received for. The encryption
    /// scheme used for the message was draft-ietf-webpush-encryption-03.
    DecryptedDraft03 = 1,
    /// The contents of the Encryption HTTP header could not be parsed.
    InvalidEncryptionHeader = 2,
    /// The contents of the Crypto-Key HTTP header could not be parsed.
    InvalidCryptoKeyHeader = 3,
    /// No public/private key-pair was associated with the app_id.
    NoKeys = 4,
    /// The shared secret cannot be derived from the keying material.
    InvalidSharedSecret = 5,
    /// The payload could not be decrypted as AES-128-GCM.
    InvalidPayload = 6,
    /// The message had been encrypted by the sender, and could successfully be
    /// decrypted for the registration it has been received for. The encryption
    /// scheme used for the message was draft-ietf-webpush-encryption-08.
    DecryptedDraft08 = 8,
    /// The payload's length is smaller than the smallest valid message.
    InvalidBinaryHeaderPayloadLength = 9,
    /// The payload's record size is smaller than the smallest valid record + 1.
    InvalidBinaryHeaderRecordSize = 10,
    /// The public key included in the payload does not have the length
    /// corresponding to an uncompressed P-256 ECDH key (65 bytes).
    InvalidBinaryHeaderPublicKeyLength = 11,
    /// The public key included in the message does not adhere to the format of
    /// an uncompressed P-256 ECDH key. (I.e. it must start with 0x04.)
    InvalidBinaryHeaderPublicKeyFormat = 12,
}

/// `ENUM_SIZE`: one more than the highest value of [`FcmDecryptionResult`].
pub const ENUM_SIZE: i32 = FcmDecryptionResult::InvalidBinaryHeaderPublicKeyFormat as i32 + 1;

/// `ToFcmDecryptionResultDetailsString`: the text that explains `result`.
pub fn to_fcm_decryption_result_details_string(result: FcmDecryptionResult) -> String {
    let text = match result {
        FcmDecryptionResult::Unencrypted => "Message was not encrypted",
        FcmDecryptionResult::DecryptedDraft03 => "Message decrypted (draft 03)",
        FcmDecryptionResult::DecryptedDraft08 => "Message decrypted (draft 08)",
        FcmDecryptionResult::InvalidEncryptionHeader => "Invalid format for the Encryption header",
        FcmDecryptionResult::InvalidCryptoKeyHeader => "Invalid format for the Crypto-Key header",
        FcmDecryptionResult::NoKeys => "There are no associated keys with the subscription",
        FcmDecryptionResult::InvalidSharedSecret => {
            "The shared secret cannot be derived from the keying material"
        }
        FcmDecryptionResult::InvalidPayload => "AES-GCM decryption failed",
        FcmDecryptionResult::InvalidBinaryHeaderPayloadLength => {
            "The message payload is smaller than the smallest valid message (104 bytes)"
        }
        FcmDecryptionResult::InvalidBinaryHeaderRecordSize => {
            "The record size indicated in the binary message header is smaller than the \
             smallest valid record size (18 bytes)"
        }
        FcmDecryptionResult::InvalidBinaryHeaderPublicKeyLength => {
            "The public key included in the binary message header must be a valid P-256 \
             ECDH uncompressed point that is 65 bytes in length."
        }
        FcmDecryptionResult::InvalidBinaryHeaderPublicKeyFormat => {
            "The public key included in the binary message header must be a valid P-256 \
             ECDH uncompressed poin that starts with an 0x04 byte."
        }
    };
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_size_is_one_more_than_the_highest_value() {
        assert_eq!(13, ENUM_SIZE);
    }

    #[test]
    fn details_strings() {
        let cases = [
            (
                FcmDecryptionResult::Unencrypted,
                "Message was not encrypted",
            ),
            (
                FcmDecryptionResult::DecryptedDraft03,
                "Message decrypted (draft 03)",
            ),
            (
                FcmDecryptionResult::DecryptedDraft08,
                "Message decrypted (draft 08)",
            ),
            (
                FcmDecryptionResult::InvalidEncryptionHeader,
                "Invalid format for the Encryption header",
            ),
            (
                FcmDecryptionResult::InvalidCryptoKeyHeader,
                "Invalid format for the Crypto-Key header",
            ),
            (
                FcmDecryptionResult::NoKeys,
                "There are no associated keys with the subscription",
            ),
            (
                FcmDecryptionResult::InvalidSharedSecret,
                "The shared secret cannot be derived from the keying material",
            ),
            (
                FcmDecryptionResult::InvalidPayload,
                "AES-GCM decryption failed",
            ),
            (
                FcmDecryptionResult::InvalidBinaryHeaderPayloadLength,
                "The message payload is smaller than the smallest valid message (104 bytes)",
            ),
            (
                FcmDecryptionResult::InvalidBinaryHeaderRecordSize,
                "The record size indicated in the binary message header is smaller than the \
                 smallest valid record size (18 bytes)",
            ),
            (
                FcmDecryptionResult::InvalidBinaryHeaderPublicKeyLength,
                "The public key included in the binary message header must be a valid P-256 \
                 ECDH uncompressed point that is 65 bytes in length.",
            ),
            (
                FcmDecryptionResult::InvalidBinaryHeaderPublicKeyFormat,
                "The public key included in the binary message header must be a valid P-256 \
                 ECDH uncompressed poin that starts with an 0x04 byte.",
            ),
        ];
        for (result, expected) in cases {
            assert_eq!(expected, to_fcm_decryption_result_details_string(result));
        }
    }

    #[test]
    fn values_are_the_uma_values() {
        assert_eq!(0, FcmDecryptionResult::Unencrypted as i32);
        assert_eq!(8, FcmDecryptionResult::DecryptedDraft08 as i32);
        assert_eq!(
            9,
            FcmDecryptionResult::InvalidBinaryHeaderPayloadLength as i32
        );
        assert_eq!(
            12,
            FcmDecryptionResult::InvalidBinaryHeaderPublicKeyFormat as i32
        );
    }
}
