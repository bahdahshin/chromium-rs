// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/asn1_util.h` and `net/cert/asn1_util.cc`.
//!
//! The C++ code reads DER with the `bssl::der::Parser` of BoringSSL. This
//! crate does not depend on BoringSSL, so the small reader [`Der`] below does
//! the same work. Its rules: a tag has one byte, or several if its number is 31
//! or more; tag number 0 of the universal class is not allowed; a length is
//! definite, minimal (a long form must be needed, and must not start with a zero
//! byte) and has at most four bytes after the first;
//! an element must lie wholly inside its parent. The BoringSSL source is not in
//! the source tree, so these rules are stated here and not checked against it.
//!
//! Strings that the C++ code takes as `std::string_view` are `&[u8]` here,
//! since a certificate is any sequence of bytes. Out parameters become return
//! values: `None` is a `false` result, and the `Some` value holds the outputs.

use std::fmt;

const TAG_BOOLEAN: u8 = 0x01;
const TAG_INTEGER: u8 = 0x02;
const TAG_BITSTRING: u8 = 0x03;
const TAG_OCTET_STRING: u8 = 0x04;
const TAG_OID: u8 = 0x06;
const TAG_SEQUENCE: u8 = 0x30;
// CBS_ASN1_CONSTRUCTED | CBS_ASN1_CONTEXT_SPECIFIC | n, for n = 0 and n = 3.
const TAG_CONTEXT_0: u8 = 0xA0;
const TAG_CONTEXT_3: u8 = 0xA3;
// CBS_ASN1_CONTEXT_SPECIFIC | n, for n = 1 and n = 2.
const TAG_CONTEXT_PRIMITIVE_1: u8 = 0x81;
const TAG_CONTEXT_PRIMITIVE_2: u8 = 0x82;

/// The DER encoding of the `id-ce-...` draft extension OID of
/// `HasCanSignHttpExchangesDraftExtension`.
const CAN_SIGN_HTTP_EXCHANGES_DRAFT_OID: [u8; 10] =
    [0x2B, 0x06, 0x01, 0x04, 0x01, 0xd6, 0x79, 0x02, 0x01, 0x16];
/// The DER encoding of NULL, the only value that the draft extension may have.
const NULL_VALUE: [u8; 2] = [0x05, 0x00];

/// A DER reader over a byte string, the counterpart of `bssl::der::Parser`.
///
/// Every read takes the element from the front of the input. A failed read
/// returns `None`. The callers of this module stop at the first failure, so
/// the state after a failure is not used.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Der<'a> {
    rest: &'a [u8],
}

impl fmt::Debug for Der<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Der")
            .field("len", &self.rest.len())
            .finish()
    }
}

/// The header of one element: its tag, the length of its value, and the
/// length of its header.
struct Header {
    value_len: usize,
    header_len: usize,
}

/// The largest tag number that BoringSSL reads, `CBS_ASN1_TAG_NUMBER_MASK`.
const MAX_TAG_NUMBER: u64 = (1 << 29) - 1;
/// The most length bytes that BoringSSL reads after the first one.
const MAX_LENGTH_BYTES: usize = 4;

/// Returns the number of bytes in the tag at the start of `data`. A tag number of
/// 31 or more follows the first byte in base 128, and must be minimal.
fn parse_tag_len(data: &[u8]) -> Option<usize> {
    let (&first, rest) = data.split_first()?;
    if first & 0x1F != 0x1F {
        // The universal tag number 0 is reserved, constructed or not.
        return (first & !0x20 != 0).then_some(1);
    }
    let mut number: u64 = 0;
    for (index, &byte) in rest.iter().enumerate() {
        if index == 0 && byte == 0x80 {
            return None;
        }
        number = (number << 7) | u64::from(byte & 0x7F);
        if number > MAX_TAG_NUMBER {
            return None;
        }
        if byte & 0x80 == 0 {
            return (number >= 0x1F).then_some(index + 2);
        }
    }
    None
}

/// Reads the header of the element at the start of `data`.
fn parse_header(data: &[u8]) -> Option<Header> {
    let tag_len = parse_tag_len(data)?;
    let after_tag = data.get(tag_len..)?;
    let (&first_len_byte, after_first) = after_tag.split_first()?;
    if first_len_byte < 0x80 {
        return Some(Header {
            value_len: usize::from(first_len_byte),
            header_len: tag_len + 1,
        });
    }
    // 0x80 is the indefinite form, which DER does not allow.
    if first_len_byte == 0x80 {
        return None;
    }
    let num_bytes = usize::from(first_len_byte & 0x7F);
    if num_bytes > MAX_LENGTH_BYTES {
        return None;
    }
    let len_bytes = after_first.get(..num_bytes)?;
    // A zero byte at the start of a long length is not minimal.
    if len_bytes.first() == Some(&0) {
        return None;
    }
    let mut value_len: usize = 0;
    for &byte in len_bytes {
        value_len = value_len.checked_mul(256)?.checked_add(usize::from(byte))?;
    }
    // A length below 0x80 must use the short form.
    if value_len < 0x80 {
        return None;
    }
    Some(Header {
        value_len,
        header_len: tag_len + 1 + num_bytes,
    })
}

impl<'a> Der<'a> {
    /// Makes a reader over `data`.
    pub fn new(data: &'a [u8]) -> Self {
        Der { rest: data }
    }

    /// Returns true if bytes are left to read.
    pub fn has_more(&self) -> bool {
        !self.rest.is_empty()
    }

    /// Reads one element of any tag and returns its whole encoding, header
    /// included.
    pub fn read_raw_tlv(&mut self) -> Option<&'a [u8]> {
        let header = parse_header(self.rest)?;
        let total = header.header_len.checked_add(header.value_len)?;
        let tlv = self.rest.get(..total)?;
        self.rest = self.rest.get(total..)?;
        Some(tlv)
    }

    /// Reads one element with `tag` and returns its value, without the header.
    /// Returns `None` if the next element has another tag.
    pub fn read_tag(&mut self, tag: u8) -> Option<&'a [u8]> {
        if self.rest.first() != Some(&tag) {
            return None;
        }
        let header = parse_header(self.rest)?;
        let start = header.header_len;
        let end = start.checked_add(header.value_len)?;
        let value = self.rest.get(start..end)?;
        self.rest = self.rest.get(end..)?;
        Some(value)
    }

    /// Reads a SEQUENCE and returns a reader over its contents.
    pub fn read_sequence(&mut self) -> Option<Der<'a>> {
        self.read_tag(TAG_SEQUENCE).map(Der::new)
    }

    /// Skips one element with `tag`. Returns false if the next element has
    /// another tag.
    pub fn skip_tag(&mut self, tag: u8) -> bool {
        self.read_tag(tag).is_some()
    }

    /// Skips one element with `tag` if it is next. Returns `None` if the element
    /// is malformed, and otherwise whether it was present.
    pub fn skip_optional_tag(&mut self, tag: u8) -> Option<bool> {
        if self.rest.first() == Some(&tag) {
            self.read_tag(tag)?;
            Some(true)
        } else {
            Some(false)
        }
    }

    /// Reads one element with `tag` if it is next. Returns `None` if the element
    /// is malformed; `Some(None)` if the next element has another tag.
    pub fn read_optional_tag(&mut self, tag: u8) -> Option<Option<&'a [u8]>> {
        if self.rest.first() == Some(&tag) {
            self.read_tag(tag).map(Some)
        } else {
            Some(None)
        }
    }
}

/// Reads a DER BOOLEAN value. Only 0x00 and 0xFF are accepted.
fn parse_bool(value: &[u8]) -> Option<bool> {
    match value {
        [0x00] => Some(false),
        [0xFF] => Some(true),
        _ => None,
    }
}

/// An extension read by [`parse_extension`]: the OID, the critical flag and the
/// value.
struct ParsedExtension<'a> {
    oid: &'a [u8],
    critical: bool,
    value: &'a [u8],
}

/// Parses one `Extension` element, the `ParseExtension` of BoringSSL:
/// `SEQUENCE { extnID OID, critical BOOLEAN DEFAULT FALSE, extnValue OCTET STRING }`.
fn parse_extension(tlv: &[u8]) -> Option<ParsedExtension<'_>> {
    let mut outer = Der::new(tlv);
    let mut ext = outer.read_sequence()?;
    if outer.has_more() {
        return None;
    }
    let oid = ext.read_tag(TAG_OID)?;
    let critical = match ext.read_optional_tag(TAG_BOOLEAN)? {
        Some(value) => parse_bool(value)?,
        None => false,
    };
    let value = ext.read_tag(TAG_OCTET_STRING)?;
    if ext.has_more() {
        return None;
    }
    Some(ParsedExtension {
        oid,
        critical,
        value,
    })
}

/// Moves `tbs_certificate` to the issuer field. Returns false if the
/// certificate is malformed.
fn seek_to_issuer<'a>(cert: &'a [u8]) -> Option<Der<'a>> {
    let mut parser = Der::new(cert);
    let mut certificate = parser.read_sequence()?;
    if parser.has_more() {
        return None;
    }
    let mut tbs_certificate = certificate.read_sequence()?;
    // The version, which is optional.
    tbs_certificate.skip_optional_tag(TAG_CONTEXT_0)?;
    if !tbs_certificate.skip_tag(TAG_INTEGER) {
        return None;
    }
    // The signature algorithm.
    if !tbs_certificate.skip_tag(TAG_SEQUENCE) {
        return None;
    }
    Some(tbs_certificate)
}

/// Moves to the subject field. Returns false if the certificate is malformed.
fn seek_to_subject(cert: &[u8]) -> Option<Der<'_>> {
    let mut tbs_certificate = seek_to_issuer(cert)?;
    // The issuer.
    if !tbs_certificate.skip_tag(TAG_SEQUENCE) {
        return None;
    }
    // The validity.
    if !tbs_certificate.skip_tag(TAG_SEQUENCE) {
        return None;
    }
    Some(tbs_certificate)
}

/// Moves to the SubjectPublicKeyInfo field. Returns false if the certificate is
/// malformed.
fn seek_to_spki(cert: &[u8]) -> Option<Der<'_>> {
    let mut tbs_certificate = seek_to_subject(cert)?;
    if !tbs_certificate.skip_tag(TAG_SEQUENCE) {
        return None;
    }
    Some(tbs_certificate)
}

/// Moves to the extensions. The outer `None` is a malformed certificate.
/// `Some(None)` means the certificate has no extensions. Otherwise the value is a
/// reader over the extension list.
fn seek_to_extensions(cert: &[u8]) -> Option<Option<Der<'_>>> {
    let mut tbs_cert_parser = seek_to_spki(cert)?;
    // The SubjectPublicKeyInfo.
    if !tbs_cert_parser.skip_tag(TAG_SEQUENCE) {
        return None;
    }
    // The issuer and subject unique IDs, which are optional.
    tbs_cert_parser.skip_optional_tag(TAG_CONTEXT_PRIMITIVE_1)?;
    tbs_cert_parser.skip_optional_tag(TAG_CONTEXT_PRIMITIVE_2)?;
    let extensions = tbs_cert_parser.read_optional_tag(TAG_CONTEXT_3)?;
    let Some(extensions) = extensions else {
        return Some(None);
    };
    let mut explicit_extensions_parser = Der::new(extensions);
    let extensions_parser = explicit_extensions_parser.read_sequence()?;
    if explicit_extensions_parser.has_more() {
        return None;
    }
    Some(Some(extensions_parser))
}

/// Finds the extension with `extension_oid`. The outer `None` is a malformed
/// certificate. Otherwise the value says whether the extension is present, and
/// holds it when it is.
fn extract_extension_with_oid<'a>(
    cert: &'a [u8],
    extension_oid: &[u8],
) -> Option<Option<ParsedExtension<'a>>> {
    let mut extensions = match seek_to_extensions(cert)? {
        Some(extensions) => extensions,
        None => return Some(None),
    };
    while extensions.has_more() {
        let extension_tlv = extensions.read_raw_tlv()?;
        let extension = parse_extension(extension_tlv)?;
        if extension.oid == extension_oid {
            return Some(Some(extension));
        }
    }
    Some(None)
}

/// Returns the subject of a DER certificate, the whole TLV, as
/// `ExtractSubjectFromDERCert`.
pub fn extract_subject_from_der_cert(cert: &[u8]) -> Option<&[u8]> {
    let mut parser = seek_to_subject(cert)?;
    parser.read_raw_tlv()
}

/// Returns the issuer and the subject of a DER certificate, as
/// `ExtractIssuerAndSubjectFromDERCert`. Both are whole TLVs.
pub fn extract_issuer_and_subject_from_der_cert(cert: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut parser = seek_to_issuer(cert)?;
    let issuer = parser.read_raw_tlv()?;
    if !parser.skip_tag(TAG_SEQUENCE) {
        return None;
    }
    let subject = parser.read_raw_tlv()?;
    Some((issuer, subject))
}

/// Returns the SubjectPublicKeyInfo of a DER certificate, the whole TLV, as
/// `ExtractSPKIFromDERCert`.
pub fn extract_spki_from_der_cert(cert: &[u8]) -> Option<&[u8]> {
    let mut parser = seek_to_spki(cert)?;
    parser.read_raw_tlv()
}

/// Returns the subjectPublicKey bits of an SubjectPublicKeyInfo, as
/// `ExtractSubjectPublicKeyFromSPKI`. The result includes the unused-bits byte
/// of the BIT STRING.
pub fn extract_subject_public_key_from_spki(spki: &[u8]) -> Option<&[u8]> {
    let mut parser = Der::new(spki);
    let mut spki_parser = parser.read_sequence()?;
    if !spki_parser.skip_tag(TAG_SEQUENCE) {
        return None;
    }
    spki_parser.read_tag(TAG_BITSTRING)
}

/// Returns true if the certificate has the draft extension that allows it to
/// sign HTTP exchanges, with the value NULL. As
/// `HasCanSignHttpExchangesDraftExtension`.
pub fn has_can_sign_http_exchanges_draft_extension(cert: &[u8]) -> bool {
    match extract_extension_with_oid(cert, &CAN_SIGN_HTTP_EXCHANGES_DRAFT_OID) {
        Some(Some(extension)) => extension.value == NULL_VALUE,
        _ => false,
    }
}

/// Returns the certificate signature algorithm and the TBS signature algorithm
/// of a DER certificate, as the two TLVs. As `ExtractSignatureAlgorithmsFromDERCert`.
pub fn extract_signature_algorithms_from_der_cert(cert: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut parser = Der::new(cert);
    let mut certificate = parser.read_sequence()?;
    let mut tbs_certificate = certificate.read_sequence()?;
    // The version, which is optional.
    tbs_certificate.skip_optional_tag(TAG_CONTEXT_0)?;
    if !tbs_certificate.skip_tag(TAG_INTEGER) {
        return None;
    }
    let tbs_algorithm = tbs_certificate.read_raw_tlv()?;
    let cert_algorithm = certificate.read_raw_tlv()?;
    Some((cert_algorithm, tbs_algorithm))
}

/// The result of [`extract_extension_from_der_cert`] for a found extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtensionFromDerCert<'a> {
    /// The extension is present.
    pub present: bool,
    /// The extension is marked critical. False if it is absent.
    pub critical: bool,
    /// The value of the extension. Empty if it is absent.
    pub contents: &'a [u8],
}

/// Looks up an extension by OID, as `ExtractExtensionFromDERCert`. The outer
/// `None` is a malformed certificate.
pub fn extract_extension_from_der_cert<'a>(
    cert: &'a [u8],
    extension_oid: &[u8],
) -> Option<ExtensionFromDerCert<'a>> {
    match extract_extension_with_oid(cert, extension_oid)? {
        None => Some(ExtensionFromDerCert {
            present: false,
            critical: false,
            contents: &[],
        }),
        Some(extension) => Some(ExtensionFromDerCert {
            present: true,
            critical: extension.critical,
            contents: extension.value,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_tlv_reads_tags_of_several_bytes() {
        // [APPLICATION 201] with a value of two bytes, then one more byte.
        let mut der = Der::new(&[0x5F, 0x81, 0x49, 0x02, 0xAA, 0xBB, 0x05]);
        assert_eq!(
            der.read_raw_tlv(),
            Some(&[0x5F, 0x81, 0x49, 0x02, 0xAA, 0xBB][..])
        );
        assert!(der.has_more());
        for bad in [
            // Not minimal, number below 31, cut short, too large, reserved.
            &[0x5F, 0x80, 0x49, 0x00][..],
            &[0x5F, 0x1E, 0x00],
            &[0x5F, 0x81],
            &[0x5F, 0x82, 0x80, 0x80, 0x80, 0x00, 0x00],
            &[0x00, 0x00],
            &[0x20, 0x00],
        ] {
            assert_eq!(Der::new(bad).read_raw_tlv(), None, "{bad:?}");
        }
    }

    #[test]
    fn length_has_at_most_four_more_bytes() {
        let bad = [0x04, 0x85, 0x01, 0x00, 0x00, 0x00, 0x00];
        assert!(parse_header(&bad).is_none());
        let header = parse_header(&[0x04, 0x84, 0x01, 0x00, 0x00, 0x00]);
        assert_eq!(header.map(|h| h.value_len), Some(1 << 24));
    }

    /// Encodes one element with a short length (below 0x80).
    fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
        assert!(content.len() < 0x80);
        let mut out = vec![tag, content.len() as u8];
        out.extend_from_slice(content);
        out
    }

    fn seq(parts: &[Vec<u8>]) -> Vec<u8> {
        tlv(TAG_SEQUENCE, &parts.concat())
    }

    /// A certificate with the fields that this module reads. The issuer is
    /// `Issuer`, the subject `Subject`, and the SPKI holds the key bits `KEY`.
    fn make_cert(extensions: Option<Vec<u8>>, cert_alg: &[u8], tbs_alg: &[u8]) -> Vec<u8> {
        let version = tlv(TAG_CONTEXT_0, &tlv(TAG_INTEGER, &[2]));
        let serial = tlv(TAG_INTEGER, &[1]);
        let issuer = seq(&[tlv(0x31, b"Issuer")]);
        let validity = seq(&[tlv(0x17, b"a"), tlv(0x17, b"b")]);
        let subject = seq(&[tlv(0x31, b"Subject")]);
        let spki = seq(&[
            seq(&[tlv(TAG_OID, &[0x2A])]),
            tlv(TAG_BITSTRING, b"\x00KEY"),
        ]);
        let mut tbs_parts = vec![
            version,
            serial,
            seq(&[tlv(TAG_OID, tbs_alg)]),
            issuer,
            validity,
            subject,
            spki,
        ];
        if let Some(ext) = extensions {
            tbs_parts.push(ext);
        }
        let tbs = seq(&tbs_parts);
        seq(&[
            tbs,
            seq(&[tlv(TAG_OID, cert_alg)]),
            tlv(TAG_BITSTRING, b"\x00sig"),
        ])
    }

    fn extension(oid: &[u8], critical: Option<bool>, value: &[u8]) -> Vec<u8> {
        let mut parts = vec![tlv(TAG_OID, oid)];
        if let Some(c) = critical {
            parts.push(tlv(TAG_BOOLEAN, &[if c { 0xFF } else { 0x00 }]));
        }
        parts.push(tlv(TAG_OCTET_STRING, value));
        seq(&parts)
    }

    fn extensions_block(items: &[Vec<u8>]) -> Vec<u8> {
        tlv(TAG_CONTEXT_3, &seq(items))
    }

    #[test]
    fn extracts_subject_issuer_and_spki() {
        let cert = make_cert(None, &[0x11], &[0x22]);
        assert_eq!(
            extract_subject_from_der_cert(&cert),
            Some(seq(&[tlv(0x31, b"Subject")]).as_slice())
        );
        let (issuer, subject) =
            extract_issuer_and_subject_from_der_cert(&cert).unwrap_or((&[][..], &[][..]));
        assert_eq!(issuer, seq(&[tlv(0x31, b"Issuer")]).as_slice());
        assert_eq!(subject, seq(&[tlv(0x31, b"Subject")]).as_slice());
        let spki = extract_spki_from_der_cert(&cert).unwrap_or(&[]);
        assert_eq!(spki[0], TAG_SEQUENCE);
        assert_eq!(
            extract_subject_public_key_from_spki(spki),
            Some(b"\x00KEY".as_slice())
        );
    }

    #[test]
    fn signature_algorithms() {
        let cert = make_cert(None, &[0x11], &[0x22]);
        let (cert_alg, tbs_alg) =
            extract_signature_algorithms_from_der_cert(&cert).unwrap_or((&[][..], &[][..]));
        assert_eq!(cert_alg, seq(&[tlv(TAG_OID, &[0x11])]).as_slice());
        assert_eq!(tbs_alg, seq(&[tlv(TAG_OID, &[0x22])]).as_slice());
    }

    #[test]
    fn extension_lookup() {
        let ku = extension(&[0x55, 0x1D, 0x0F], Some(true), &[0x03, 0x02, 0x05]);
        let other = extension(&[0x55, 0x1D, 0x13], None, &[0x30, 0x00]);
        let cert = make_cert(Some(extensions_block(&[ku, other])), &[0x11], &[0x22]);

        let found = extract_extension_from_der_cert(&cert, &[0x55, 0x1D, 0x0F]);
        assert_eq!(
            found,
            Some(ExtensionFromDerCert {
                present: true,
                critical: true,
                contents: &[0x03, 0x02, 0x05],
            })
        );
        let basic = extract_extension_from_der_cert(&cert, &[0x55, 0x1D, 0x13]);
        assert_eq!(
            basic,
            Some(ExtensionFromDerCert {
                present: true,
                critical: false,
                contents: &[0x30, 0x00],
            })
        );
        let missing = extract_extension_from_der_cert(&cert, &[0x55, 0x1D, 0x25]);
        assert_eq!(
            missing,
            Some(ExtensionFromDerCert {
                present: false,
                critical: false,
                contents: &[],
            })
        );
    }

    #[test]
    fn no_extensions_is_absent_not_error() {
        let cert = make_cert(None, &[0x11], &[0x22]);
        let found = extract_extension_from_der_cert(&cert, &[0x55, 0x1D, 0x0F]);
        assert_eq!(found.map(|f| f.present), Some(false));
    }

    #[test]
    fn can_sign_http_exchanges() {
        let ext = extension(&CAN_SIGN_HTTP_EXCHANGES_DRAFT_OID, None, &NULL_VALUE);
        let cert = make_cert(Some(extensions_block(&[ext])), &[0x11], &[0x22]);
        assert!(has_can_sign_http_exchanges_draft_extension(&cert));

        let wrong_value = extension(&CAN_SIGN_HTTP_EXCHANGES_DRAFT_OID, None, &[0x04, 0x00]);
        let cert = make_cert(Some(extensions_block(&[wrong_value])), &[0x11], &[0x22]);
        assert!(!has_can_sign_http_exchanges_draft_extension(&cert));

        let cert = make_cert(None, &[0x11], &[0x22]);
        assert!(!has_can_sign_http_exchanges_draft_extension(&cert));
    }

    #[test]
    fn rejects_trailing_data_and_malformed_input() {
        let mut cert = make_cert(None, &[0x11], &[0x22]);
        cert.push(0x00);
        assert_eq!(extract_subject_from_der_cert(&cert), None);
        assert_eq!(extract_subject_from_der_cert(&[]), None);
        assert_eq!(extract_subject_from_der_cert(&[0x30, 0x80]), None);
    }

    #[test]
    fn rejects_non_minimal_length() {
        // 0x81 0x05 is a long form for a value below 0x80.
        assert_eq!(parse_header(&[0x04, 0x81, 0x05]).map(|h| h.value_len), None);
        // A long form that starts with a zero byte.
        assert_eq!(
            parse_header(&[0x04, 0x82, 0x00, 0x90]).map(|h| h.value_len),
            None
        );
        // A long form that is minimal.
        assert_eq!(
            parse_header(&[0x04, 0x81, 0x90]).map(|h| h.value_len),
            Some(0x90)
        );
    }

    #[test]
    fn truncated_length_is_rejected_not_read() {
        // The length says 0x7F00 bytes, but only 2 follow.
        let data = [0x04, 0x82, 0x7F, 0x00, 0x01, 0x02];
        let mut der = Der::new(&data);
        assert_eq!(der.read_raw_tlv(), None);
        // A length with more bytes than usize can hold is rejected.
        let huge = [0x04, 0x89, 1, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(Der::new(&huge).read_raw_tlv(), None);
    }

    #[test]
    fn boolean_must_be_zero_or_ff() {
        assert_eq!(parse_bool(&[0xFF]), Some(true));
        assert_eq!(parse_bool(&[0x00]), Some(false));
        assert_eq!(parse_bool(&[0x01]), None);
        assert_eq!(parse_bool(&[0xFF, 0xFF]), None);
    }
}
