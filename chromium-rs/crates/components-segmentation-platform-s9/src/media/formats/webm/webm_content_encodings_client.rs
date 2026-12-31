// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/webm_content_encodings_client.{h,cc}`.
//!
//! Differences from the C++:
//! - `ContentEncoding` is defined here, not taken from
//!   `media_parsers_s1::webm_content_encodings`. The `scope` of that port is an
//!   enum with one value per flag, so it cannot hold the combined values that
//!   the C++ accepts (for example `AllFrameContents | TrackPrivateData`). Here
//!   `scope` is the bit mask. The other enums are the ones of that port.
//! - The `MEDIA_LOG` messages are written to the `MediaLog` of
//!   `media-base-s6`, with the same text. The C++ `LOG` messages are not ported.
//! - The C++ `DCHECK`s on the element order are checked at run time. The C++
//!   `content_encodings()` accessor returns `None` here before the list is
//!   ready, instead of checking with a `DCHECK`.
//! - `ContentEncodings` is `Vec<ContentEncoding>`, not a vector of
//!   `unique_ptr`s.

use media_base_s4::media_log_message_levels::MediaLogMessageLevel;
use media_base_s6::media_log::MediaLog;
use media_parsers_s1::webm_content_encodings::{CipherMode, EncryptionAlgo, Type, ORDER_INVALID};
use webm_parser::constants::{
    ID_AES_SETTINGS_CIPHER_MODE, ID_CONTENT_ENCODING, ID_CONTENT_ENCODINGS,
    ID_CONTENT_ENCODING_ORDER, ID_CONTENT_ENCODING_SCOPE, ID_CONTENT_ENCODING_TYPE,
    ID_CONTENT_ENCRYPTION, ID_CONTENT_ENC_AES_SETTINGS, ID_CONTENT_ENC_ALGO, ID_CONTENT_ENC_KEY_ID,
};
use webm_parser::parser::WebMParserClient;

/// `ContentEncoding::kScopeInvalid`.
pub const SCOPE_INVALID: i64 = 0;
/// `ContentEncoding::kScopeAllFrameContents`.
pub const SCOPE_ALL_FRAME_CONTENTS: i64 = 1;
/// `ContentEncoding::kScopeTrackPrivateData`.
pub const SCOPE_TRACK_PRIVATE_DATA: i64 = 2;
/// `ContentEncoding::kScopeNextContentEncodingData`.
pub const SCOPE_NEXT_CONTENT_ENCODING_DATA: i64 = 4;
/// `ContentEncoding::kScopeMax`.
pub const SCOPE_MAX: i64 = 7;

/// `ContentEncoding`: one ContentEncoding element of a WebM track. `scope` is
/// a bit mask of the `SCOPE_*` values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentEncoding {
    order: i64,
    scope: i64,
    encoding_type: Type,
    encryption_algo: EncryptionAlgo,
    encryption_key_id: Vec<u8>,
    cipher_mode: CipherMode,
}

impl Default for ContentEncoding {
    fn default() -> Self {
        ContentEncoding {
            order: ORDER_INVALID,
            scope: SCOPE_INVALID,
            encoding_type: Type::Invalid,
            encryption_algo: EncryptionAlgo::Invalid,
            encryption_key_id: Vec::new(),
            cipher_mode: CipherMode::Invalid,
        }
    }
}

impl ContentEncoding {
    pub fn order(&self) -> i64 {
        self.order
    }

    pub fn scope(&self) -> i64 {
        self.scope
    }

    pub fn encoding_type(&self) -> Type {
        self.encoding_type
    }

    pub fn encryption_algo(&self) -> EncryptionAlgo {
        self.encryption_algo
    }

    pub fn encryption_key_id(&self) -> &[u8] {
        &self.encryption_key_id
    }

    pub fn cipher_mode(&self) -> CipherMode {
        self.cipher_mode
    }
}

/// `WebMContentEncodingsClient`: reads the ContentEncodings element of a
/// WebM track.
#[derive(Debug, Default)]
pub struct WebMContentEncodingsClient {
    /// The `MediaLog` that the messages go to. `None` drops them.
    media_log: Option<MediaLog>,
    cur_content_encoding: Option<ContentEncoding>,
    content_encryption_encountered: bool,
    content_encodings: Vec<ContentEncoding>,
    /// Whether `content_encodings` is ready. For debugging purpose in the C++.
    content_encodings_ready: bool,
}

impl WebMContentEncodingsClient {
    /// `WebMContentEncodingsClient::WebMContentEncodingsClient`. The messages go
    /// to a clone of `media_log`, if there is one.
    pub fn new(media_log: Option<&MediaLog>) -> Self {
        Self {
            media_log: MediaLog::clone_safely(media_log),
            ..Self::default()
        }
    }

    /// `WebMContentEncodingsClient::content_encodings`. `None` until the
    /// ContentEncodings element has been read.
    pub fn content_encodings(&self) -> Option<&[ContentEncoding]> {
        if self.content_encodings_ready {
            Some(&self.content_encodings)
        } else {
            None
        }
    }
}

/// `MEDIA_LOG(ERROR, media_log_)`: writes `message` to `media_log`, if there
/// is one. A free function, so that the callers can keep a borrow of another
/// field of the client.
fn log_error(media_log: Option<&MediaLog>, message: &str) {
    if let Some(media_log) = media_log {
        media_log.add_message(MediaLogMessageLevel::Error, message);
    }
}

impl WebMParserClient for WebMContentEncodingsClient {
    /// `WebMContentEncodingsClient::OnListStart`. A list that comes in the
    /// wrong place is rejected.
    fn on_list_start(&mut self, id: u32) -> bool {
        if id == ID_CONTENT_ENCODINGS {
            if self.cur_content_encoding.is_some() || self.content_encryption_encountered {
                return false;
            }
            self.content_encodings.clear();
            self.content_encodings_ready = false;
            return true;
        }
        if id == ID_CONTENT_ENCODING {
            if self.cur_content_encoding.is_some() || self.content_encryption_encountered {
                return false;
            }
            self.cur_content_encoding = Some(ContentEncoding::default());
            return true;
        }
        if id == ID_CONTENT_ENCRYPTION {
            if self.cur_content_encoding.is_none() {
                return false;
            }
            if self.content_encryption_encountered {
                log_error(
                    self.media_log.as_ref(),
                    "Unexpected multiple ContentEncryption.",
                );
                return false;
            }
            self.content_encryption_encountered = true;
            return true;
        }
        if id == ID_CONTENT_ENC_AES_SETTINGS {
            return self.cur_content_encoding.is_some();
        }
        log_error(
            self.media_log.as_ref(),
            &format!("Unsupported element {id}"),
        );
        false
    }

    /// `WebMContentEncodingsClient::OnListEnd`. The defaults of the missing
    /// elements are set here.
    fn on_list_end(&mut self, id: u32) -> bool {
        if id == ID_CONTENT_ENCODINGS {
            // The ContentEncoding element is mandatory.
            if self.content_encodings.is_empty() {
                log_error(self.media_log.as_ref(), "Missing ContentEncoding.");
                return false;
            }
            self.content_encodings_ready = true;
            return true;
        }
        if id == ID_CONTENT_ENCODING {
            let Some(cur) = self.cur_content_encoding.as_mut() else {
                return false;
            };

            // Specify default values to missing mandatory elements.
            if cur.order == ORDER_INVALID {
                // The default order is 0, which is only valid on the first
                // ContentEncoding.
                if !self.content_encodings.is_empty() {
                    log_error(self.media_log.as_ref(), "Missing ContentEncodingOrder.");
                    return false;
                }
                cur.order = 0;
            }
            if cur.scope == SCOPE_INVALID {
                cur.scope = SCOPE_ALL_FRAME_CONTENTS;
            }
            if cur.encoding_type == Type::Invalid {
                cur.encoding_type = Type::Compression;
            }

            // Elements that are valid in the spec but not supported yet.
            if cur.encoding_type == Type::Compression {
                log_error(self.media_log.as_ref(), "ContentCompression not supported.");
                return false;
            }

            // Enforce the mandatory elements without default values.
            if cur.encoding_type != Type::Encryption {
                return false;
            }
            if !self.content_encryption_encountered {
                log_error(
                    self.media_log.as_ref(),
                    "ContentEncodingType is encryption but ContentEncryption is missing.",
                );
                return false;
            }

            if let Some(done) = self.cur_content_encoding.take() {
                self.content_encodings.push(done);
            }
            self.content_encryption_encountered = false;
            return true;
        }
        if id == ID_CONTENT_ENCRYPTION {
            let Some(cur) = self.cur_content_encoding.as_mut() else {
                return false;
            };
            // The default value of an absent ContentEncAlgo.
            if cur.encryption_algo == EncryptionAlgo::Invalid {
                cur.encryption_algo = EncryptionAlgo::NotEncrypted;
            }
            return true;
        }
        if id == ID_CONTENT_ENC_AES_SETTINGS {
            let Some(cur) = self.cur_content_encoding.as_mut() else {
                return false;
            };
            if cur.cipher_mode == CipherMode::Invalid {
                cur.cipher_mode = CipherMode::Ctr;
            }
            return true;
        }
        log_error(
            self.media_log.as_ref(),
            &format!("Unsupported element {id}"),
        );
        false
    }

    /// `WebMContentEncodingsClient::OnUInt`.
    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        let content_count = self.content_encodings.len() as i64;
        let Some(cur) = self.cur_content_encoding.as_mut() else {
            return false;
        };

        if id == ID_CONTENT_ENCODING_ORDER {
            if cur.order != ORDER_INVALID {
                log_error(
                    self.media_log.as_ref(),
                    "Unexpected multiple ContentEncodingOrder.",
                );
                return false;
            }
            // The order starts with 0 and counts upwards.
            if value != content_count {
                log_error(self.media_log.as_ref(), "Unexpected ContentEncodingOrder.");
                return false;
            }
            cur.order = value;
            return true;
        }
        if id == ID_CONTENT_ENCODING_SCOPE {
            if cur.scope != SCOPE_INVALID {
                log_error(
                    self.media_log.as_ref(),
                    "Unexpected multiple ContentEncodingScope.",
                );
                return false;
            }
            if value == SCOPE_INVALID || value > SCOPE_MAX {
                log_error(self.media_log.as_ref(), "Unexpected ContentEncodingScope.");
                return false;
            }
            if value & SCOPE_NEXT_CONTENT_ENCODING_DATA != 0 {
                log_error(
                    self.media_log.as_ref(),
                    "Encoded next ContentEncoding is not supported.",
                );
                return false;
            }
            cur.scope = value;
            return true;
        }
        if id == ID_CONTENT_ENCODING_TYPE {
            if cur.encoding_type != Type::Invalid {
                log_error(
                    self.media_log.as_ref(),
                    "Unexpected multiple ContentEncodingType.",
                );
                return false;
            }
            // The compression type is not supported.
            if value == Type::Compression as i64 {
                log_error(self.media_log.as_ref(), "ContentCompression not supported.");
                return false;
            }
            if value != Type::Encryption as i64 {
                log_error(
                    self.media_log.as_ref(),
                    &format!("Unexpected ContentEncodingType {value}."),
                );
                return false;
            }
            cur.encoding_type = Type::Encryption;
            return true;
        }
        if id == ID_CONTENT_ENC_ALGO {
            if cur.encryption_algo != EncryptionAlgo::Invalid {
                log_error(
                    self.media_log.as_ref(),
                    "Unexpected multiple ContentEncAlgo.",
                );
                return false;
            }
            let algo = match value {
                0 => EncryptionAlgo::NotEncrypted,
                1 => EncryptionAlgo::Des,
                2 => EncryptionAlgo::TripleDes,
                3 => EncryptionAlgo::Twofish,
                4 => EncryptionAlgo::Blowfish,
                5 => EncryptionAlgo::Aes,
                _ => {
                    log_error(
                        self.media_log.as_ref(),
                        &format!("Unexpected ContentEncAlgo {value}."),
                    );
                    return false;
                }
            };
            cur.encryption_algo = algo;
            return true;
        }
        if id == ID_AES_SETTINGS_CIPHER_MODE {
            if cur.cipher_mode != CipherMode::Invalid {
                log_error(
                    self.media_log.as_ref(),
                    "Unexpected multiple AESSettingsCipherMode.",
                );
                return false;
            }
            if value != CipherMode::Ctr as i64 {
                log_error(
                    self.media_log.as_ref(),
                    &format!("Unexpected AESSettingsCipherMode {value}."),
                );
                return false;
            }
            cur.cipher_mode = CipherMode::Ctr;
            return true;
        }
        log_error(
            self.media_log.as_ref(),
            &format!("Unsupported element {id}"),
        );
        false
    }

    /// `WebMContentEncodingsClient::OnBinary`.
    fn on_binary(&mut self, id: u32, data: &[u8]) -> bool {
        let Some(cur) = self.cur_content_encoding.as_mut() else {
            return false;
        };
        if id != ID_CONTENT_ENC_KEY_ID {
            log_error(
                self.media_log.as_ref(),
                &format!("Unsupported element {id}"),
            );
            return false;
        }
        if !cur.encryption_key_id.is_empty() {
            log_error(
                self.media_log.as_ref(),
                "Unexpected multiple ContentEncKeyID",
            );
            return false;
        }
        if data.is_empty() {
            log_error(self.media_log.as_ref(), "Invalid ContentEncKeyID size: 0");
            return false;
        }
        cur.encryption_key_id = data.to_vec();
        true
    }
}

#[cfg(test)]
mod tests {
    //! The tests of `webm_content_encodings_client_unittest.cc`. The C++
    //! `MockMediaLog` checks of the error messages are not ported; each test
    //! keeps the input and checks the parse result.

    use std::sync::{Arc, Mutex};

    use chromium_base::value::Value;
    use media_base_s4::media_log_record::MediaLogRecord;
    use media_base_s6::media_log::MediaLogBackend;
    use webm_parser::parser::WebMListParser;

    use super::*;

    /// The texts of the messages that a log receives, in order.
    type Messages = Arc<Mutex<Vec<String>>>;

    /// A log backend that keeps the text of each message.
    struct RecordingBackend(Messages);

    impl MediaLogBackend for RecordingBackend {
        fn add_log_record_locked(&mut self, record: MediaLogRecord) {
            for value in record.params.values() {
                if let Value::String(text) = value {
                    if let Ok(mut messages) = self.0.lock() {
                        messages.push(text.clone());
                    }
                }
            }
        }
    }

    /// A root log, and the messages that it receives.
    fn new_log() -> (MediaLog, Messages) {
        let messages: Messages = Arc::new(Mutex::new(Vec::new()));
        let log = MediaLog::with_backend(Box::new(RecordingBackend(messages.clone())));
        (log, messages)
    }

    /// Checks that `expected` was one of the messages.
    fn expect_message(messages: &Messages, expected: &str) {
        let received = messages.lock().map(|m| m.clone()).unwrap_or_default();
        assert!(
            received.iter().any(|message| message == expected),
            "expected {expected:?} in {received:?}"
        );
    }

    /// Parses `buf` as the ContentEncodings list. `None` when the parse fails
    /// (the C++ `-1`), otherwise the number of bytes parsed.
    fn parse(client: &mut WebMContentEncodingsClient, buf: &[u8]) -> Option<usize> {
        let mut parser =
            WebMListParser::new(ID_CONTENT_ENCODINGS, client).expect("the list id is valid");
        parser.parse(buf).ok()
    }

    #[test]
    fn empty_content_encodings() {
        let (log, messages) = new_log();
        let mut client = WebMContentEncodingsClient::new(Some(&log));
        let content_encodings = [
            0x6D, 0x80, 0x80, // ContentEncodings (size = 0)
        ];
        assert_eq!(parse(&mut client, &content_encodings), None);
        expect_message(&messages, "Missing ContentEncoding.");
    }

    #[test]
    fn empty_content_encoding() {
        let mut client = WebMContentEncodingsClient::new(None);
        let content_encodings = [
            0x6D, 0x80, 0x83, // ContentEncodings (size = 3)
            0x63, 0x40, 0x80, //   ContentEncoding (size = 0)
        ];
        assert_eq!(parse(&mut client, &content_encodings), None);
    }

    #[test]
    fn single_content_encoding() {
        let mut client = WebMContentEncodingsClient::new(None);
        let content_encodings = [
            0x6D, 0x80, 0xA1, // ContentEncodings (size = 33)
            0x62, 0x40, 0x9e, //   ContentEncoding (size = 30)
            0x50, 0x31, 0x81, 0x00, //     ContentEncodingOrder (size = 1)
            0x50, 0x32, 0x81, 0x01, //     ContentEncodingScope (size = 1)
            0x50, 0x33, 0x81, 0x01, //     ContentEncodingType (size = 1)
            0x50, 0x35, 0x8F, //     ContentEncryption (size = 15)
            0x47, 0xE1, 0x81, 0x05, //       ContentEncAlgo (size = 1)
            0x47, 0xE2, 0x88, //       ContentEncKeyID (size = 8)
            0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA,
        ];
        assert_eq!(
            parse(&mut client, &content_encodings),
            Some(content_encodings.len())
        );

        let encodings = client.content_encodings().expect("the list is ready");
        assert_eq!(encodings.len(), 1);
        assert_eq!(encodings[0].order(), 0);
        assert_eq!(encodings[0].scope(), SCOPE_ALL_FRAME_CONTENTS);
        assert_eq!(encodings[0].encoding_type(), Type::Encryption);
        assert_eq!(encodings[0].encryption_algo(), EncryptionAlgo::Aes);
        assert_eq!(encodings[0].encryption_key_id().len(), 8);
    }

    #[test]
    fn multiple_content_encoding() {
        let mut client = WebMContentEncodingsClient::new(None);
        let content_encodings = [
            0x6D, 0x80, 0xC2, // ContentEncodings (size = 66)
            0x62, 0x40, 0x9e, //   ContentEncoding (size = 30)
            0x50, 0x31, 0x81, 0x00, //     ContentEncodingOrder (size = 1)
            0x50, 0x32, 0x81, 0x03, //     ContentEncodingScope (size = 1)
            0x50, 0x33, 0x81, 0x01, //     ContentEncodingType (size = 1)
            0x50, 0x35, 0x8F, //     ContentEncryption (size = 15)
            0x47, 0xE1, 0x81, 0x05, //       ContentEncAlgo (size = 1)
            0x47, 0xE2, 0x88, //       ContentEncKeyID (size = 8)
            0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0x62, 0x40,
            0x9e, //   ContentEncoding (size = 30)
            0x50, 0x31, 0x81, 0x01, //     ContentEncodingOrder (size = 1)
            0x50, 0x32, 0x81, 0x03, //     ContentEncodingScope (size = 1)
            0x50, 0x33, 0x81, 0x01, //     ContentEncodingType (size = 1)
            0x50, 0x35, 0x8F, //     ContentEncryption (size = 15)
            0x47, 0xE1, 0x81, 0x01, //       ContentEncAlgo (size = 1)
            0x47, 0xE2, 0x88, //       ContentEncKeyID (size = 8)
            0xBB, 0xBB, 0xBB, 0xBB, 0xBB, 0xBB, 0xBB, 0xBB,
        ];
        assert_eq!(
            parse(&mut client, &content_encodings),
            Some(content_encodings.len())
        );

        let encodings = client.content_encodings().expect("the list is ready");
        assert_eq!(encodings.len(), 2);
        for (i, encoding) in encodings.iter().enumerate() {
            assert_eq!(encoding.order(), i as i64);
            assert_eq!(
                encoding.scope(),
                SCOPE_ALL_FRAME_CONTENTS | SCOPE_TRACK_PRIVATE_DATA
            );
            assert_eq!(encoding.encoding_type(), Type::Encryption);
            let expected_algo = if i == 0 {
                EncryptionAlgo::Aes
            } else {
                EncryptionAlgo::Des
            };
            assert_eq!(encoding.encryption_algo(), expected_algo);
            assert_eq!(encoding.encryption_key_id().len(), 8);
        }
    }

    #[test]
    fn default_values() {
        let mut client = WebMContentEncodingsClient::new(None);
        let content_encodings = [
            0x6D, 0x80, 0x8A, // ContentEncodings (size = 10)
            0x62, 0x40, 0x87, //   ContentEncoding (size = 7)
            //     ContentEncodingOrder missing
            //     ContentEncodingScope missing
            0x50, 0x33, 0x81, 0x01, //     ContentEncodingType (size = 1)
            0x50, 0x35,
            0x80, //     ContentEncryption (size = 0)
                  //     ContentEncAlgo missing
        ];
        assert_eq!(
            parse(&mut client, &content_encodings),
            Some(content_encodings.len())
        );

        let encodings = client.content_encodings().expect("the list is ready");
        assert_eq!(encodings.len(), 1);
        assert_eq!(encodings[0].order(), 0);
        assert_eq!(encodings[0].scope(), SCOPE_ALL_FRAME_CONTENTS);
        assert_eq!(encodings[0].encoding_type(), Type::Encryption);
        assert_eq!(encodings[0].encryption_algo(), EncryptionAlgo::NotEncrypted);
        assert!(encodings[0].encryption_key_id().is_empty());
    }

    #[test]
    fn content_encodings_client_reuse() {
        let mut client = WebMContentEncodingsClient::new(None);
        let content_encodings = [
            0x6D, 0x80, 0xA1, // ContentEncodings (size = 33)
            0x62, 0x40, 0x9e, //   ContentEncoding (size = 30)
            0x50, 0x31, 0x81, 0x00, //     ContentEncodingOrder (size = 1)
            0x50, 0x32, 0x81, 0x01, //     ContentEncodingScope (size = 1)
            0x50, 0x33, 0x81, 0x01, //     ContentEncodingType (size = 1)
            0x50, 0x35, 0x8F, //     ContentEncryption (size = 15)
            0x47, 0xE1, 0x81, 0x05, //       ContentEncAlgo (size = 1)
            0x47, 0xE2, 0x88, //       ContentEncKeyID (size = 8)
            0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA,
        ];
        let size = content_encodings.len();
        {
            let mut parser = WebMListParser::new(ID_CONTENT_ENCODINGS, &mut client)
                .expect("the list id is valid");
            // Parse for the first time, then reset and parse again.
            assert_eq!(parser.parse(&content_encodings).ok(), Some(size));
            parser.reset();
            assert_eq!(parser.parse(&content_encodings).ok(), Some(size));
        }

        let encodings = client.content_encodings().expect("the list is ready");
        assert_eq!(encodings.len(), 1);
        assert_eq!(encodings[0].order(), 0);
        assert_eq!(encodings[0].scope(), SCOPE_ALL_FRAME_CONTENTS);
        assert_eq!(encodings[0].encoding_type(), Type::Encryption);
        assert_eq!(encodings[0].encryption_algo(), EncryptionAlgo::Aes);
        assert_eq!(encodings[0].encryption_key_id().len(), 8);
    }

    #[test]
    fn invalid_content_encoding_order() {
        let (log, messages) = new_log();
        let mut client = WebMContentEncodingsClient::new(Some(&log));
        let content_encodings = [
            0x6D, 0x80, 0x8E, // ContentEncodings (size = 14)
            0x62, 0x40, 0x8B, //   ContentEncoding (size = 11)
            0x50, 0x31, 0x81, 0xEE, //     ContentEncodingOrder (size = 1), invalid
            0x50, 0x33, 0x81, 0x01, //     ContentEncodingType (size = 1)
            0x50, 0x35, 0x80, //     ContentEncryption (size = 0)
        ];
        assert_eq!(parse(&mut client, &content_encodings), None);
        expect_message(&messages, "Unexpected ContentEncodingOrder.");
    }

    #[test]
    fn invalid_content_encoding_scope() {
        let (log, messages) = new_log();
        let mut client = WebMContentEncodingsClient::new(Some(&log));
        let content_encodings = [
            0x6D, 0x80, 0x8E, // ContentEncodings (size = 14)
            0x62, 0x40, 0x8B, //   ContentEncoding (size = 11)
            0x50, 0x32, 0x81, 0xEE, //     ContentEncodingScope (size = 1), invalid
            0x50, 0x33, 0x81, 0x01, //     ContentEncodingType (size = 1)
            0x50, 0x35, 0x80, //     ContentEncryption (size = 0)
        ];
        assert_eq!(parse(&mut client, &content_encodings), None);
        expect_message(&messages, "Unexpected ContentEncodingScope.");
    }

    #[test]
    fn invalid_content_encoding_type() {
        let (log, messages) = new_log();
        let mut client = WebMContentEncodingsClient::new(Some(&log));
        let content_encodings = [
            0x6D, 0x80, 0x8E, // ContentEncodings (size = 14)
            0x62, 0x40, 0x8B, //   ContentEncoding (size = 11)
            0x50, 0x33, 0x81, 0x00, //     ContentEncodingType (size = 1), invalid
            0x50, 0x35, 0x80, //     ContentEncryption (size = 0)
        ];
        assert_eq!(parse(&mut client, &content_encodings), None);
        expect_message(&messages, "ContentCompression not supported.");
    }

    #[test]
    fn missing_content_encryption() {
        let (log, messages) = new_log();
        let mut client = WebMContentEncodingsClient::new(Some(&log));
        let content_encodings = [
            0x6D, 0x80, 0x87, // ContentEncodings (size = 7)
            0x62, 0x40, 0x84, //   ContentEncoding (size = 4)
            0x50, 0x33, 0x81,
            0x01, //     ContentEncodingType (size = 1)
                  //     ContentEncryption missing
        ];
        assert_eq!(parse(&mut client, &content_encodings), None);
        expect_message(
            &messages,
            "ContentEncodingType is encryption but ContentEncryption is missing.",
        );
    }

    #[test]
    fn invalid_content_enc_algo() {
        let (log, messages) = new_log();
        let mut client = WebMContentEncodingsClient::new(Some(&log));
        let content_encodings = [
            0x6D, 0x80, 0x99, // ContentEncodings (size = 25)
            0x62, 0x40, 0x96, //   ContentEncoding (size = 22)
            0x50, 0x33, 0x81, 0x01, //     ContentEncodingType (size = 1)
            0x50, 0x35, 0x8F, //     ContentEncryption (size = 15)
            0x47, 0xE1, 0x81, 0xEE, //       ContentEncAlgo (size = 1), invalid
            0x47, 0xE2, 0x88, //       ContentEncKeyID (size = 8)
            0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA,
        ];
        assert_eq!(parse(&mut client, &content_encodings), None);
        expect_message(&messages, "Unexpected ContentEncAlgo 238.");
    }

    #[test]
    fn scope_values_are_checked_as_in_cpp() {
        // The C++ rejects 0, values above kScopeMax, and any value with the
        // next-content-encoding bit. A value of 1 to 3 is stored as it is.
        let mut client = WebMContentEncodingsClient::new(None);
        client.cur_content_encoding = Some(ContentEncoding::default());
        for rejected in [SCOPE_INVALID, 4, 5, 6, SCOPE_MAX, SCOPE_MAX + 1] {
            assert!(!client.on_uint(ID_CONTENT_ENCODING_SCOPE, rejected));
        }
        assert!(client.on_uint(ID_CONTENT_ENCODING_SCOPE, 3));
        let cur = client
            .cur_content_encoding
            .take()
            .expect("the encoding is open");
        assert_eq!(cur.scope(), 3);
    }
}
