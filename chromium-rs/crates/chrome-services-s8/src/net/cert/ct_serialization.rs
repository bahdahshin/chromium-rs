// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The functions of `net/cert/ct_serialization.{h,cc}` that the CT extractor
//! and the CT log verifier use: the TLS encoding of SCTs, of signed entries and
//! of the signed data of an SCT.
//!
//! `ct_serialization.cc` is in no slice, so only these functions are here.
//! Not ported: `EncodeTreeLeaf` and `EncodeTreeHeadSignature`, which take a
//! `MerkleTreeLeaf` and a `SignedTreeHead` that the extractor does not use.
//!
//! The C++ reads with `CBS` and writes with `CBB`. The reader here refuses
//! what `CBS_get_u16_length_prefixed` refuses, and the writers refuse what
//! `CBB_add_u16_length_prefixed` and `CBB_add_u24_length_prefixed` refuse: a
//! length that does not fit in the prefix.

use std::sync::Arc;

use chromium_base::time::{Time, TimeDelta};
use net_cert_s2::signed_certificate_timestamp::{
    DigitallySigned, EntryType, SignedCertificateTimestamp, SignedEntryData, Version,
};

/// `kLogIdLength`: the SHA-256 of the log's public key.
pub const LOG_ID_LENGTH: usize = 32;

/// `SIGNATURE_TYPE_CERTIFICATE_TIMESTAMP`.
const SIGNATURE_TYPE_CERTIFICATE_TIMESTAMP: u8 = 0;

/// The largest value of a 24-bit length prefix.
const MAX_U24_LENGTH: usize = 0xFF_FFFF;
/// The largest value of a 16-bit length prefix.
const MAX_U16_LENGTH: usize = 0xFFFF;

/// A read position in TLS data, `CBS` with the TLS reads of the C++ code.
/// A read that fails does not move the position.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TlsReader<'a> {
    data: &'a [u8],
}

impl<'a> TlsReader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    /// The bytes that are left, `CBS_data`.
    pub(crate) fn remaining(&self) -> &'a [u8] {
        self.data
    }

    /// `CBS_len`.
    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    /// `CBS_get_u8`.
    fn get_u8(&mut self) -> Option<u8> {
        let (&first, rest) = self.data.split_first()?;
        self.data = rest;
        Some(first)
    }

    /// `CBS_get_u16`, big-endian.
    fn get_u16(&mut self) -> Option<u16> {
        let bytes = self.get_bytes(2)?;
        Some(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    /// `CBS_get_u64`, big-endian.
    fn get_u64(&mut self) -> Option<u64> {
        let bytes = self.get_bytes(8)?;
        let mut array = [0u8; 8];
        array.copy_from_slice(bytes);
        Some(u64::from_be_bytes(array))
    }

    /// `CBS_get_bytes`: exactly `count` bytes.
    fn get_bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let bytes = self.data.get(..count)?;
        self.data = self.data.get(count..)?;
        Some(bytes)
    }

    /// `CBS_get_u16_length_prefixed`: a 16-bit length, then that many bytes.
    fn get_u16_length_prefixed(&mut self) -> Option<&'a [u8]> {
        let mut rest = *self;
        let length = rest.get_u16()?;
        let contents = rest.get_bytes(usize::from(length))?;
        *self = rest;
        Some(contents)
    }
}

/// `ReadSCTList`: an SCT list, a 16-bit length, then items that each have a
/// 16-bit length. An empty item is refused.
fn read_sct_list<'a>(input: &mut TlsReader<'a>) -> Option<Vec<&'a [u8]>> {
    let mut sct_list_data = TlsReader::new(input.get_u16_length_prefixed()?);
    let mut result = Vec::new();
    while sct_list_data.len() != 0 {
        let item = sct_list_data.get_u16_length_prefixed()?;
        if item.is_empty() {
            return None;
        }
        result.push(item);
    }
    Some(result)
}

/// `DecodeSCTList`: splits a TLS encoded SCT list into its SCTs, which are
/// still encoded. The whole input must be used, and the list must have at
/// least one SCT. On failure the result is `None`.
pub fn decode_sct_list(input: &[u8]) -> Option<Vec<&[u8]>> {
    let mut input_cbs = TlsReader::new(input);
    let result = read_sct_list(&mut input_cbs)?;
    if input_cbs.len() != 0 || result.is_empty() {
        return None;
    }
    Some(result)
}

/// `DecodeDigitallySigned` on the CBS. The signature scheme is not checked
/// here: an unknown scheme is refused when the signature is verified.
fn read_digitally_signed(input: &mut TlsReader<'_>) -> Option<DigitallySigned> {
    let signature_scheme = input.get_u16()?;
    let signature_data = input.get_u16_length_prefixed()?;
    Some(DigitallySigned {
        signature_scheme,
        signature_data: signature_data.to_vec(),
    })
}

/// `DecodeDigitallySigned(std::string_view*)`. On success `input` is moved
/// past the signature. On failure `input` is moved past the bytes that were
/// read before the failure, as the C++ does.
pub fn decode_digitally_signed(input: &mut &[u8]) -> Option<DigitallySigned> {
    let mut input_cbs = TlsReader::new(input);
    let result = read_digitally_signed(&mut input_cbs);
    *input = input_cbs.remaining();
    result
}

/// `EncodeDigitallySigned`: the scheme, then the signature with its 16-bit
/// length. Returns `None` if the signature is too long for its prefix.
pub fn encode_digitally_signed(input: &DigitallySigned) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    output.extend_from_slice(&input.signature_scheme.to_be_bytes());
    append_u16_prefixed(&mut output, &input.signature_data)?;
    Some(output)
}

/// `ReadTimeSinceEpoch`: a 64-bit count of milliseconds since the Unix epoch.
/// A count above the largest signed 64-bit value is refused.
fn read_time_since_epoch(input: &mut TlsReader<'_>) -> Option<Time> {
    let time_since_epoch = input.get_u64()?;
    let signed = i64::try_from(time_since_epoch).ok()?;
    Some(Time::UNIX_EPOCH + milliseconds(signed))
}

/// `base::Milliseconds(int64_t)`: the product is saturated to the range of a
/// `TimeDelta`.
fn milliseconds(value: i64) -> TimeDelta {
    TimeDelta::from_millis(value)
}

/// `WriteTimeSinceEpoch`: the milliseconds from the Unix epoch to `timestamp`,
/// as a 64-bit value. A time before the epoch wraps, as the C++ conversion of
/// the signed count to `uint64_t` does.
fn append_time_since_epoch(output: &mut Vec<u8>, timestamp: Time) {
    let time_since_epoch = (timestamp - Time::UNIX_EPOCH).in_millis();
    output.extend_from_slice(&(time_since_epoch as u64).to_be_bytes());
}

/// Appends `contents` with a 16-bit length prefix. Returns `None` if it is too
/// long for the prefix.
fn append_u16_prefixed(output: &mut Vec<u8>, contents: &[u8]) -> Option<()> {
    if contents.len() > MAX_U16_LENGTH {
        return None;
    }
    let length = u16::try_from(contents.len()).ok()?;
    output.extend_from_slice(&length.to_be_bytes());
    output.extend_from_slice(contents);
    Some(())
}

/// Appends `contents` with a 24-bit length prefix. Returns `None` if it is too
/// long for the prefix.
fn append_u24_prefixed(output: &mut Vec<u8>, contents: &[u8]) -> Option<()> {
    if contents.len() > MAX_U24_LENGTH {
        return None;
    }
    let length = contents.len() as u32;
    output.extend_from_slice(&length.to_be_bytes()[1..]);
    output.extend_from_slice(contents);
    Some(())
}

/// `EncodeAsn1CertSignedEntry`: the certificate with a 24-bit length.
fn encode_asn1_cert_signed_entry(input: &SignedEntryData, output: &mut Vec<u8>) -> Option<()> {
    append_u24_prefixed(output, &input.leaf_certificate)
}

/// `EncodePrecertSignedEntry`: the issuer key hash, then the TBSCertificate
/// with a 24-bit length.
fn encode_precert_signed_entry(input: &SignedEntryData, output: &mut Vec<u8>) -> Option<()> {
    output.extend_from_slice(&input.issuer_key_hash);
    append_u24_prefixed(output, &input.tbs_certificate)
}

/// `EncodeSignedEntry`: the entry type as a 16-bit value, then the entry. An
/// entry that is too long for its prefix is refused.
pub fn encode_signed_entry(input: &SignedEntryData) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    let entry_type: u16 = match input.entry_type {
        EntryType::X509 => 0,
        EntryType::Precert => 1,
    };
    output.extend_from_slice(&entry_type.to_be_bytes());
    match input.entry_type {
        EntryType::X509 => encode_asn1_cert_signed_entry(input, &mut output)?,
        EntryType::Precert => encode_precert_signed_entry(input, &mut output)?,
    }
    Some(output)
}

/// `EncodeV1SCTSignedData`: the data that a log signs for an SCT of version 1.
/// `serialized_log_entry` is an entry that `encode_signed_entry` returned, and
/// it is copied unchanged.
pub fn encode_v1_sct_signed_data(
    timestamp: Time,
    serialized_log_entry: &[u8],
    extensions: &[u8],
) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    output.push(Version::V1.0 as u8);
    output.push(SIGNATURE_TYPE_CERTIFICATE_TIMESTAMP);
    append_time_since_epoch(&mut output, timestamp);
    output.extend_from_slice(serialized_log_entry);
    append_u16_prefixed(&mut output, extensions)?;
    Some(output)
}

/// `DecodeSignedCertificateTimestamp`: reads one SCT of version 1 from the
/// front of `input`, and moves `input` past it. On failure `input` is not
/// moved and the result is `None`.
pub fn decode_signed_certificate_timestamp(
    input: &mut &[u8],
) -> Option<Arc<SignedCertificateTimestamp>> {
    let mut input_cbs = TlsReader::new(input);
    let version = input_cbs.get_u8()?;
    if version != Version::V1.0 as u8 {
        return None;
    }
    let log_id = input_cbs.get_bytes(LOG_ID_LENGTH)?;
    let timestamp = read_time_since_epoch(&mut input_cbs)?;
    let extensions = input_cbs.get_u16_length_prefixed()?;
    let signature = read_digitally_signed(&mut input_cbs)?;
    let result = SignedCertificateTimestamp {
        version: Version::V1,
        log_id: log_id.to_vec(),
        timestamp,
        extensions: extensions.to_vec(),
        signature,
        origin: Default::default(),
        log_description: Vec::new(),
    };
    *input = input_cbs.remaining();
    Some(Arc::new(result))
}

/// `EncodeSignedCertificateTimestamp`: writes a version 1 SCT. The C++ checks
/// the version and the log ID length only with `DCHECK`. Here an SCT of
/// another version, or with a log ID that is not `LOG_ID_LENGTH` bytes, gives
/// `None`.
pub fn encode_signed_certificate_timestamp(input: &SignedCertificateTimestamp) -> Option<Vec<u8>> {
    if input.version != Version::V1 || input.log_id.len() != LOG_ID_LENGTH {
        return None;
    }
    let mut output = Vec::new();
    output.push(Version::V1.0 as u8);
    output.extend_from_slice(&input.log_id);
    append_time_since_epoch(&mut output, input.timestamp);
    append_u16_prefixed(&mut output, &input.extensions)?;
    output.extend_from_slice(&encode_digitally_signed(&input.signature)?);
    Some(output)
}

/// `EncodeSCTListForTesting`: a list of encoded SCTs, each with a 16-bit
/// length, and the whole list with a 16-bit length.
pub fn encode_sct_list_for_testing(scts: &[Vec<u8>]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    for sct in scts {
        let mut item = Vec::new();
        append_u16_prefixed(&mut item, sct)?;
        body.extend_from_slice(&item);
    }
    let mut output = Vec::new();
    append_u16_prefixed(&mut output, &body)?;
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_sct_list_refuses_an_empty_item_and_trailing_bytes() {
        // One item of one byte, then two bytes of trailing data.
        assert_eq!(decode_sct_list(&[0, 3, 0, 1, 7]), Some(vec![&[7u8][..]]));
        assert_eq!(decode_sct_list(&[0, 2, 0, 0]), None);
        assert_eq!(decode_sct_list(&[0, 3, 0, 1, 7, 9]), None);
        assert_eq!(decode_sct_list(&[0, 0]), None);
    }

    #[test]
    fn encode_digitally_signed_uses_16_bit_prefixes() {
        let signature = DigitallySigned {
            signature_scheme: 0x0403,
            signature_data: vec![1, 2],
        };
        let encoded = encode_digitally_signed(&signature);
        assert_eq!(encoded, Some(vec![4, 3, 0, 2, 1, 2]));
        let mut input = encoded.as_deref().unwrap_or_default();
        assert_eq!(decode_digitally_signed(&mut input), Some(signature));
        assert!(input.is_empty());
    }

    #[test]
    fn encode_signed_entry_uses_24_bit_prefixes() {
        let entry = SignedEntryData {
            entry_type: EntryType::X509,
            leaf_certificate: vec![5; 3],
            ..Default::default()
        };
        assert_eq!(
            encode_signed_entry(&entry),
            Some(vec![0, 0, 0, 0, 3, 5, 5, 5])
        );
    }

    #[test]
    fn encode_sct_list_round_trips_through_decode() {
        let scts = vec![vec![1u8, 2], vec![3u8]];
        let encoded = encode_sct_list_for_testing(&scts).unwrap_or_default();
        let decoded = decode_sct_list(&encoded).unwrap_or_default();
        assert_eq!(decoded, vec![&[1u8, 2][..], &[3u8][..]]);
    }

    #[test]
    fn decode_signed_certificate_timestamp_test_vector() {
        use crate::net::cert::ct_test_util::{
            hex, TEST_KEY_ID, TEST_SCT_SIGNATURE_DATA, TEST_SIGNED_CERTIFICATE_TIMESTAMP,
        };
        let encoded = hex(TEST_SIGNED_CERTIFICATE_TIMESTAMP);
        let mut input = encoded.as_slice();
        let sct = decode_signed_certificate_timestamp(&mut input).unwrap_or_default();
        assert!(input.is_empty());
        assert_eq!(sct.log_id, hex(TEST_KEY_ID));
        assert_eq!(
            sct.timestamp,
            Time::UNIX_EPOCH + TimeDelta::from_millis(1_365_181_456_089)
        );
        assert_eq!(sct.signature.signature_scheme, 0x0403);
        assert_eq!(sct.signature.signature_data, hex(TEST_SCT_SIGNATURE_DATA));
        assert_eq!(encode_signed_certificate_timestamp(&sct), Some(encoded));
    }

    #[test]
    fn decode_signed_certificate_timestamp_leaves_input_on_failure() {
        use crate::net::cert::ct_test_util::{hex, TEST_SIGNED_CERTIFICATE_TIMESTAMP};
        let encoded = hex(TEST_SIGNED_CERTIFICATE_TIMESTAMP);
        let truncated = &encoded[..encoded.len() - 1];
        let mut input = truncated;
        assert!(decode_signed_certificate_timestamp(&mut input).is_none());
        assert_eq!(input, truncated);
    }

    #[test]
    fn decode_digitally_signed_test_vector() {
        use crate::net::cert::ct_test_util::{hex, TEST_DIGITALLY_SIGNED, TEST_SCT_SIGNATURE_DATA};
        let encoded = hex(TEST_DIGITALLY_SIGNED);
        let mut input = encoded.as_slice();
        let signature = decode_digitally_signed(&mut input).unwrap_or_default();
        assert!(input.is_empty());
        assert_eq!(signature.signature_scheme, 0x0403);
        assert_eq!(signature.signature_data, hex(TEST_SCT_SIGNATURE_DATA));
        assert_eq!(encode_digitally_signed(&signature), Some(encoded));
    }

    #[test]
    fn encode_precert_entry_matches_rfc_6962_layout() {
        use crate::net::cert::ct_test_util::{
            hex, precert_log_entry, DEFAULT_DER_TBS_CERT, DEFAULT_ISSUER_KEY_HASH,
        };
        let issuer: [u8; 32] = hex(DEFAULT_ISSUER_KEY_HASH).try_into().unwrap_or([0; 32]);
        let tbs = hex(DEFAULT_DER_TBS_CERT);
        let entry = SignedEntryData {
            entry_type: EntryType::Precert,
            issuer_key_hash: issuer,
            tbs_certificate: tbs.clone(),
            ..Default::default()
        };
        assert_eq!(
            encode_signed_entry(&entry),
            Some(precert_log_entry(&issuer, &tbs))
        );
    }
}
