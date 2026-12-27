// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/hls/media_segment.{h,cc}`.
//!
//! The C++ objects are reference counted (`scoped_refptr`). Here they are
//! `Rc`, and the mutable parts of `EncryptionData` are in cells, since the
//! object is shared. The AES-CBC decryption that the C++ calls through
//! `crypto::aes_cbc::Decrypt` is taken as the `Primitives` trait of
//! `crypto-s1`.

use std::cell::{Ref, RefCell};
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use crypto_s1::aes_cbc::BLOCK_SIZE;
use crypto_s1::primitives::Primitives;
use media_formats_s2::types::{ByteRange, DecimalInteger};
use media_formats_s3::tags::{XKeyTagKeyFormat, XKeyTagMethod};
use sql_s2::security_metadata::SecurityMetadata;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `hls::types::HexRepr<128>::Container`: the two 64-bit units of an IV, most
/// significant first.
pub type IvContainer = Option<(u64, u64)>;

/// `MediaSegment::InitializationSegment`.
#[derive(Debug)]
pub struct InitializationSegment {
    uri: GURL,
    byte_range: Option<ByteRange>,
}

impl InitializationSegment {
    /// `InitializationSegment(GURL uri, std::optional<types::ByteRange>)`.
    pub fn new(uri: GURL, byte_range: Option<ByteRange>) -> Self {
        Self { uri, byte_range }
    }

    /// `GetUri`: the URI, resolved against the playlist URI, of the resource
    /// containing the initialization segment.
    pub fn get_uri(&self) -> &GURL {
        &self.uri
    }

    /// `GetByteRange`: the range, if the initialization segment is a subrange
    /// of its resource.
    pub fn get_byte_range(&self) -> Option<ByteRange> {
        self.byte_range
    }
}

/// `MediaSegment::EncryptionData`.
#[derive(Debug)]
pub struct EncryptionData {
    uri: GURL,
    method: XKeyTagMethod,
    iv: IvContainer,
    format: XKeyTagKeyFormat,
    /// Used for clear key AES128 and AES256 full segment encryption.
    key: RefCell<Vec<u8>>,
    /// Not all security keys come from web requests, so this isn't required.
    security_metadata: RefCell<Option<SecurityMetadata>>,
}

impl EncryptionData {
    /// `EncryptionData(GURL uri, XKeyTagMethod, XKeyTagKeyFormat, IVContainer)`.
    pub fn new(
        uri: GURL,
        method: XKeyTagMethod,
        format: XKeyTagKeyFormat,
        iv: IvContainer,
    ) -> Self {
        Self {
            uri,
            method,
            iv,
            format,
            key: RefCell::new(Vec::new()),
            security_metadata: RefCell::new(None),
        }
    }

    /// `GetUri`.
    pub fn get_uri(&self) -> &GURL {
        &self.uri
    }

    /// `GetMethod`.
    pub fn get_method(&self) -> XKeyTagMethod {
        self.method
    }

    /// `GetKey`: a copy of the key, empty until it is imported.
    pub fn get_key(&self) -> Vec<u8> {
        self.key.borrow().clone()
    }

    /// `GetKeyFormat`.
    pub fn get_key_format(&self) -> XKeyTagKeyFormat {
        self.format
    }

    /// `NeedsKeyFetch`: true until the key has been imported.
    pub fn needs_key_fetch(&self) -> bool {
        self.key.borrow().is_empty()
    }

    /// `GetIV`: the initialization vector, if it exists. If there is no IV,
    /// but the format is `kIdentity`, the media sequence number is the IV.
    pub fn get_iv(&self, media_sequence_number: DecimalInteger) -> IvContainer {
        if self.format == XKeyTagKeyFormat::Identity && self.iv.is_none() {
            return Some((0, media_sequence_number));
        }
        self.iv
    }

    /// `GetIVStr`: the IV as the 16 bytes that the crypto library takes: the
    /// most significant unit first, each unit big endian.
    pub fn get_iv_str(&self, media_sequence_number: DecimalInteger) -> Option<[u8; BLOCK_SIZE]> {
        let (msb, lsb) = self.get_iv(media_sequence_number)?;
        let mut iv = [0u8; BLOCK_SIZE];
        iv[..8].copy_from_slice(&msb.to_be_bytes());
        iv[8..].copy_from_slice(&lsb.to_be_bytes());
        Some(iv)
    }

    /// `ImportKey`: when `uri` is fetched, its raw data is the key.
    pub fn import_key(&self, key_content: &[u8]) {
        *self.key.borrow_mut() = key_content.to_vec();
    }

    /// `ImportKeySecurity`: the security metadata of the request that gave
    /// this key.
    pub fn import_key_security(&self, metadata: SecurityMetadata) {
        *self.security_metadata.borrow_mut() = Some(metadata);
    }

    /// `GetSecurityMetadata`.
    pub fn get_security_metadata(&self) -> Ref<'_, Option<SecurityMetadata>> {
        self.security_metadata.borrow()
    }
}

/// The arguments of `MediaSegment::MediaSegment`, in the C++ order.
#[derive(Debug)]
pub struct MediaSegmentArgs {
    /// The approximate duration of this media segment.
    pub duration: TimeDelta,
    pub media_sequence_number: DecimalInteger,
    pub discontinuity_sequence_number: DecimalInteger,
    pub uri: GURL,
    pub manifest_origin: Origin,
    pub initialization_segment: Option<Rc<InitializationSegment>>,
    pub encryption_data: Option<Rc<EncryptionData>>,
    pub byte_range: Option<ByteRange>,
    pub bitrate: Option<DecimalInteger>,
    pub has_discontinuity: bool,
    pub is_gap: bool,
    pub has_new_init_segment: bool,
    pub has_new_encryption_data: bool,
    pub program_date_time: Option<Time>,
}

/// `MediaSegment`.
#[derive(Debug)]
pub struct MediaSegment {
    duration: TimeDelta,
    media_sequence_number: DecimalInteger,
    discontinuity_sequence_number: DecimalInteger,
    uri: GURL,
    manifest_origin: Origin,
    initialization_segment: Option<Rc<InitializationSegment>>,
    encryption_data: Option<Rc<EncryptionData>>,
    byte_range: Option<ByteRange>,
    bitrate: Option<DecimalInteger>,
    has_discontinuity: bool,
    is_gap: bool,
    has_new_init_segment: bool,
    has_new_encryption_data: bool,
    program_date_time: Option<Time>,
}

/// `KeyIsValidSize`: HLS allows 128- and 256-bit keys, but not 192-bit.
fn key_is_valid_size(key: &[u8]) -> bool {
    key.len() == 16 || key.len() == 32
}

impl MediaSegment {
    /// `MediaSegment(...)`.
    pub fn new(args: MediaSegmentArgs) -> Self {
        Self {
            duration: args.duration,
            media_sequence_number: args.media_sequence_number,
            discontinuity_sequence_number: args.discontinuity_sequence_number,
            uri: args.uri,
            manifest_origin: args.manifest_origin,
            initialization_segment: args.initialization_segment,
            encryption_data: args.encryption_data,
            byte_range: args.byte_range,
            bitrate: args.bitrate,
            has_discontinuity: args.has_discontinuity,
            is_gap: args.is_gap,
            has_new_init_segment: args.has_new_init_segment,
            has_new_encryption_data: args.has_new_encryption_data,
            program_date_time: args.program_date_time,
        }
    }

    /// `GetDuration`.
    pub fn get_duration(&self) -> TimeDelta {
        self.duration
    }

    /// `GetMediaSequenceNumber`.
    pub fn get_media_sequence_number(&self) -> DecimalInteger {
        self.media_sequence_number
    }

    /// `GetDiscontinuitySequenceNumber`.
    pub fn get_discontinuity_sequence_number(&self) -> DecimalInteger {
        self.discontinuity_sequence_number
    }

    /// `GetUri`: the URI of the media resource, resolved against the playlist
    /// URI. Unless `IsGap`, it is valid and non-empty.
    pub fn get_uri(&self) -> &GURL {
        &self.uri
    }

    /// `GetManifestOrigin`: the origin of the manifest this segment was parsed
    /// from.
    pub fn get_manifest_origin(&self) -> &Origin {
        &self.manifest_origin
    }

    /// `GetInitializationSegment`: `None` if this segment has none.
    pub fn get_initialization_segment(&self) -> Option<Rc<InitializationSegment>> {
        self.initialization_segment.clone()
    }

    /// `HasNewInitSegment`: whether the initialization segment differs from
    /// the one of the segment before this.
    pub fn has_new_init_segment(&self) -> bool {
        self.has_new_init_segment
    }

    /// `GetEncryptionData`: `None` if this segment has none.
    pub fn get_encryption_data(&self) -> Option<Rc<EncryptionData>> {
        self.encryption_data.clone()
    }

    /// `HasNewEncryptionData`.
    pub fn has_new_encryption_data(&self) -> bool {
        self.has_new_encryption_data
    }

    /// `GetByteRange`: the range, if this segment is a subrange of its resource.
    pub fn get_byte_range(&self) -> Option<ByteRange> {
        self.byte_range
    }

    /// `HasDiscontinuity`: whether there is a decoding discontinuity between
    /// the previous segment and this one.
    pub fn has_discontinuity(&self) -> bool {
        self.has_discontinuity
    }

    /// `IsGap`: the resource is absent and must not be fetched.
    pub fn is_gap(&self) -> bool {
        self.is_gap
    }

    /// `GetBitRate`: the approximate bitrate, in bits per second (+-10%).
    pub fn get_bit_rate(&self) -> Option<DecimalInteger> {
        self.bitrate
    }

    /// `GetProgramDateTime`: the absolute program date and time of this
    /// segment, if any.
    pub fn get_program_date_time(&self) -> Option<Time> {
        self.program_date_time
    }

    /// `GetPlaintextStreamSource`: converts `src` to plaintext with the
    /// cryptographic properties of this segment. Returns `None` where the C++
    /// returns `false`.
    ///
    /// When there is nothing to decrypt, the result is `src`. When the segment
    /// is decrypted, the plaintext is kept in `mem`, which is the backing store
    /// of the result, as the C++ does.
    pub fn get_plaintext_stream_source<'a>(
        &self,
        src: &'a [u8],
        mem: &'a mut Vec<u8>,
        crypto: &dyn Primitives,
    ) -> Option<&'a [u8]> {
        let Some(encryption_data) = self.encryption_data.as_ref() else {
            return Some(src);
        };

        match encryption_data.get_method() {
            XKeyTagMethod::None => Some(src),
            XKeyTagMethod::Aes128 | XKeyTagMethod::Aes256 => {
                let iv = encryption_data.get_iv_str(self.media_sequence_number)?;
                let key = encryption_data.get_key();
                if !key_is_valid_size(&key) {
                    return None;
                }
                let plaintext = crypto.aes_cbc_decrypt(&key, &iv, src)?;
                *mem = plaintext;
                Some(mem.as_slice())
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_formats_s2::source_string::resolved_source_string_create;
    use media_formats_s2::types::HexRepr;
    use sql_s2::hls_source_string::SubstitutionState;

    /// `IVType::Parse` of a 128-bit hexadecimal string, as the tuple format.
    fn parse_iv(text: &'static [u8]) -> IvContainer {
        let source = resolved_source_string_create(1, 1, text, SubstitutionState::NoSubstitutions);
        let units = HexRepr::<128>::parse(source, false, true).ok()?;
        match units.as_slice() {
            [msb, lsb] => Some((*msb, *lsb)),
            _ => None,
        }
    }

    #[test]
    fn encryption_data_iv_export() {
        let iv = parse_iv(b"0x73757065727365637265746D65737367");
        assert!(iv.is_some());
        let data = EncryptionData::new(
            url_parse_s1::gurl("https://example.com"),
            XKeyTagMethod::Aes128,
            XKeyTagKeyFormat::Identity,
            iv,
        );
        let expected = b"supersecretmessg";
        assert_eq!(
            data.get_iv_str(0).map(|iv| iv.to_vec()).as_deref(),
            Some(&expected[..])
        );
    }

    #[test]
    fn encryption_data_iv_export_from_seq_num() {
        let data = EncryptionData::new(
            url_parse_s1::gurl("https://example.com"),
            XKeyTagMethod::Aes128,
            XKeyTagKeyFormat::Identity,
            None,
        );
        assert_eq!(data.get_iv_str(63).map(|iv| iv[15]), Some(63));
    }
}
