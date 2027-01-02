// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/crypto/message_payload_parser.h` and `.cc`.

use components_device_event_log_s1::fcm_decryption_result::FcmDecryptionResult;

/// The salt of a message: 16 bytes.
const SALT_SIZE: usize = 16;
/// An uncompressed P-256 point: 65 bytes.
const UNCOMPRESSED_POINT_SIZE: usize = 65;
/// The smallest record: 18 bytes.
const MINIMUM_RECORD_SIZE: u32 = 18;
/// Salt, record size (4 bytes), key length (1 byte), key and one record.
const MINIMUM_MESSAGE_SIZE: usize = SALT_SIZE
    + std::mem::size_of::<u32>()
    + std::mem::size_of::<u8>()
    + UNCOMPRESSED_POINT_SIZE
    + MINIMUM_RECORD_SIZE as usize;

/// `MessagePayloadParser`: parses the binary header of a message that is
/// encrypted with draft-ietf-webpush-encryption-03.
///
/// The fields hold bytes, not text: the salt, the key and the ciphertext are
/// binary data.
#[derive(Debug)]
pub struct MessagePayloadParser {
    is_valid: bool,
    failure_reason: Option<FcmDecryptionResult>,
    salt: Vec<u8>,
    record_size: u32,
    public_key: Vec<u8>,
    ciphertext: Vec<u8>,
}

impl MessagePayloadParser {
    /// `MessagePayloadParser(message)`.
    pub fn new(message: &[u8]) -> Self {
        let mut parser = Self {
            is_valid: false,
            failure_reason: None,
            salt: Vec::new(),
            record_size: 0,
            public_key: Vec::new(),
            ciphertext: Vec::new(),
        };
        parser.parse(message);
        parser
    }

    fn parse(&mut self, message: &[u8]) {
        if message.len() < MINIMUM_MESSAGE_SIZE {
            self.failure_reason = Some(FcmDecryptionResult::InvalidBinaryHeaderPayloadLength);
            return;
        }

        // The length was checked above, so the reads below stay in range.
        let Some((salt, rest)) = message.split_at_checked(SALT_SIZE) else {
            return;
        };
        self.salt = salt.to_vec();

        let Some((record_size_bytes, rest)) = rest.split_at_checked(4) else {
            return;
        };
        let Ok(record_size_array) = <[u8; 4]>::try_from(record_size_bytes) else {
            return;
        };
        self.record_size = u32::from_be_bytes(record_size_array);
        if self.record_size < MINIMUM_RECORD_SIZE {
            self.failure_reason = Some(FcmDecryptionResult::InvalidBinaryHeaderRecordSize);
            return;
        }

        let Some((&public_key_length, rest)) = rest.split_first() else {
            return;
        };
        if usize::from(public_key_length) != UNCOMPRESSED_POINT_SIZE {
            self.failure_reason = Some(FcmDecryptionResult::InvalidBinaryHeaderPublicKeyLength);
            return;
        }

        let Some((public_key, ciphertext)) = rest.split_at_checked(UNCOMPRESSED_POINT_SIZE) else {
            return;
        };
        if public_key.first() != Some(&0x04) {
            self.failure_reason = Some(FcmDecryptionResult::InvalidBinaryHeaderPublicKeyFormat);
            return;
        }
        self.public_key = public_key.to_vec();
        self.ciphertext = ciphertext.to_vec();
        debug_assert!(self.ciphertext.len() >= MINIMUM_RECORD_SIZE as usize);
        self.is_valid = true;
    }

    /// `IsValid()`: whether the parser holds a valid message.
    pub fn is_valid(&self) -> bool {
        self.is_valid
    }

    /// `GetFailureReason()`. Gives the reason when the message is not valid,
    /// and `None` when it is valid (the C++ only allows the call in that case).
    pub fn failure_reason(&self) -> Option<FcmDecryptionResult> {
        self.failure_reason
    }

    /// `salt()`: the 16-byte salt.
    ///
    /// # Panics
    ///
    /// Panics if the message is not valid.
    pub fn salt(&self) -> &[u8] {
        assert!(self.is_valid, "salt() called on an invalid message");
        &self.salt
    }

    /// `record_size()`: the record size of the message.
    ///
    /// # Panics
    ///
    /// Panics if the message is not valid.
    pub fn record_size(&self) -> u32 {
        assert!(self.is_valid, "record_size() called on an invalid message");
        self.record_size
    }

    /// `public_key()`: the sender's ECDH public key, in uncompressed form.
    ///
    /// # Panics
    ///
    /// Panics if the message is not valid.
    pub fn public_key(&self) -> &[u8] {
        assert!(self.is_valid, "public_key() called on an invalid message");
        &self.public_key
    }

    /// `ciphertext()`: the ciphertext, at least one record long.
    ///
    /// # Panics
    ///
    /// Panics if the message is not valid.
    pub fn ciphertext(&self) -> &[u8] {
        assert!(self.is_valid, "ciphertext() called on an invalid message");
        &self.ciphertext
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SALT_OFFSET: usize = 0;
    const RECORD_SIZE_OFFSET: usize = 16;
    const PUBLIC_KEY_LENGTH_OFFSET: usize = 20;
    const PUBLIC_KEY_OFFSET: usize = 21;
    const PUBLIC_KEY_SIZE: usize = 65;
    const CIPHERTEXT_SIZE: usize = 18;

    const VALID_MESSAGE: [u8; 104] = [
        // salt (16 bytes)
        0x59, 0xFD, 0x35, 0x97, 0x3B, 0xF3, 0x66, 0xA7, 0xEB, 0x8D, 0x44, 0x1E, 0xCB, 0x4D, 0xFC,
        0xD8, // rs (4 bytes, in network byte order)
        0x00, 0x00, 0x00, 0x12, // idlen (1 byte)
        0x41, // public key (65 bytes, must start with 0x04)
        0x04, 0x35, 0x02, 0x67, 0xB9, 0x10, 0x8F, 0x9B, 0xF1, 0x85, 0xF5, 0x1B, 0xD7, 0xA4, 0xEF,
        0xBD, 0x28, 0xB3, 0x11, 0x40, 0xBA, 0xD0, 0xEE, 0xB2, 0x97, 0xDA, 0x6A, 0x93, 0x2D, 0x26,
        0x45, 0xBD, 0xB2, 0x9A, 0x9F, 0xB8, 0x19, 0xD8, 0x21, 0x6F, 0x66, 0xE3, 0xF6, 0x0B, 0x74,
        0xB2, 0x28, 0x38, 0xDC, 0xA7, 0x8A, 0x58, 0x0D, 0x56, 0x47, 0x3E, 0xD0, 0x5B, 0x5C, 0x93,
        0x4E, 0xB3, 0x89, 0x87, 0x64, // payload (18 bytes)
        0x3F, 0xD8, 0x95, 0x2C, 0xA2, 0x11, 0xBD, 0x7B, 0x57, 0xB2, 0x00, 0xBD, 0x57, 0x68, 0x3F,
        0xF0, 0x14, 0x57,
    ];

    #[test]
    fn valid_message() {
        let parser = MessagePayloadParser::new(&VALID_MESSAGE);
        assert!(parser.is_valid());
        assert_eq!(parser.failure_reason(), None);

        let salt = &VALID_MESSAGE[SALT_OFFSET..SALT_OFFSET + SALT_SIZE];
        assert_eq!(parser.salt().len(), SALT_SIZE);
        assert_eq!(parser.salt(), salt);

        assert_eq!(parser.record_size(), 18);

        let public_key = &VALID_MESSAGE[PUBLIC_KEY_OFFSET..PUBLIC_KEY_OFFSET + PUBLIC_KEY_SIZE];
        assert_eq!(parser.public_key().len(), PUBLIC_KEY_SIZE);
        assert_eq!(parser.public_key(), public_key);

        let ciphertext_start = PUBLIC_KEY_OFFSET + PUBLIC_KEY_SIZE;
        let ciphertext = &VALID_MESSAGE[ciphertext_start..ciphertext_start + CIPHERTEXT_SIZE];
        assert_eq!(parser.ciphertext().len(), CIPHERTEXT_SIZE);
        assert_eq!(parser.ciphertext(), ciphertext);
    }

    #[test]
    fn minimum_message_size() {
        let parser = MessagePayloadParser::new(&VALID_MESSAGE[..VALID_MESSAGE.len() / 2]);
        assert!(!parser.is_valid());
        assert_eq!(
            parser.failure_reason(),
            Some(FcmDecryptionResult::InvalidBinaryHeaderPayloadLength)
        );
    }

    #[test]
    fn minimum_record_size() {
        let mut message = VALID_MESSAGE;
        // A record size of 11, which is below the minimum of 18.
        message[RECORD_SIZE_OFFSET..RECORD_SIZE_OFFSET + 4].copy_from_slice(&11u32.to_be_bytes());
        let parser = MessagePayloadParser::new(&message);
        assert!(!parser.is_valid());
        assert_eq!(
            parser.failure_reason(),
            Some(FcmDecryptionResult::InvalidBinaryHeaderRecordSize)
        );
    }

    #[test]
    fn invalid_public_key_length() {
        let mut message = VALID_MESSAGE;
        message[PUBLIC_KEY_LENGTH_OFFSET] = 42;
        let parser = MessagePayloadParser::new(&message);
        assert!(!parser.is_valid());
        assert_eq!(
            parser.failure_reason(),
            Some(FcmDecryptionResult::InvalidBinaryHeaderPublicKeyLength)
        );
    }

    #[test]
    fn invalid_public_key_format() {
        let mut message = VALID_MESSAGE;
        // Replaces the first byte of the key, which signals the point format.
        message[PUBLIC_KEY_OFFSET] = 0x42;
        let parser = MessagePayloadParser::new(&message);
        assert!(!parser.is_valid());
        assert_eq!(
            parser.failure_reason(),
            Some(FcmDecryptionResult::InvalidBinaryHeaderPublicKeyFormat)
        );
    }

    #[test]
    #[should_panic]
    fn accessor_panics_on_invalid_message() {
        let parser = MessagePayloadParser::new(&[]);
        let _ = parser.salt();
    }
}
