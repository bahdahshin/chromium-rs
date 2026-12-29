// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/ct_objects_extractor.{h,cc}`.
//!
//! The C++ reads DER with BoringSSL's `CBS` and writes it with `CBB`. This
//! module has a small reader and writer with the same rules: a tag or length
//! must match exactly, a long-form length must be minimal, indefinite lengths
//! and high tag numbers are refused, and a short write uses the minimal length.
//!
//! The SHA-256 of the issuer key is taken from a `Digest` argument, since the
//! hash is a library call.

use net_base_s2::hash_value::SHA256HashValue;
use net_cert_s2::asn1_util::extract_spki_from_der_cert;
use net_cert_s2::signed_certificate_timestamp::{EntryType, SignedEntryData};
use third_party_api::crypto::{Digest, HashKind};

/// `kEmbeddedSCTOid`: the wire form of the OID 1.3.6.1.4.1.11129.2.4.2, the
/// embedded SCT list extension of RFC 6962 section 3.3.
pub const EMBEDDED_SCT_OID: &[u8] = &[0x2B, 0x06, 0x01, 0x04, 0x01, 0xD6, 0x79, 0x02, 0x04, 0x02];

/// The DER tags that the extractor reads.
const TAG_BOOLEAN: u8 = 0x01;
const TAG_OBJECT: u8 = 0x06;
const TAG_OCTET_STRING: u8 = 0x04;
const TAG_SEQUENCE: u8 = 0x30;
/// `CBS_ASN1_CONTEXT_SPECIFIC | CBS_ASN1_CONSTRUCTED | 0`.
const TAG_VERSION: u8 = 0xA0;
/// `CBS_ASN1_CONTEXT_SPECIFIC | 1`.
const TAG_ISSUER_UNIQUE_ID: u8 = 0x81;
/// `CBS_ASN1_CONTEXT_SPECIFIC | 2`.
const TAG_SUBJECT_UNIQUE_ID: u8 = 0x82;
/// `CBS_ASN1_CONTEXT_SPECIFIC | CBS_ASN1_CONSTRUCTED | 3`.
const TAG_EXTENSIONS: u8 = 0xA3;

/// One DER element, with its header.
#[derive(Clone, Copy, Debug)]
pub(super) struct Element<'a> {
    /// The whole element: header and contents.
    pub(super) full: &'a [u8],
    /// The contents only.
    pub(super) contents: &'a [u8],
}

/// A read position in DER data, `CBS`. It is copied to save a position.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cbs<'a> {
    data: &'a [u8],
}

impl<'a> Cbs<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    /// The bytes that are left, `CBS_len`.
    pub(super) fn len(&self) -> usize {
        self.data.len()
    }

    /// `CBS_get_any_asn1_element`: the next element of any tag.
    pub(super) fn get_any_element(&mut self) -> Option<Element<'a>> {
        let tag = *self.data.first()?;
        // High tag numbers are not supported.
        if tag & 0x1F == 0x1F {
            return None;
        }
        let length_byte = *self.data.get(1)?;
        let (length, header_len) = if length_byte < 0x80 {
            (usize::from(length_byte), 2)
        } else {
            let num_bytes = usize::from(length_byte & 0x7F);
            // Indefinite lengths and lengths above four bytes are refused.
            if num_bytes == 0 || num_bytes > 4 {
                return None;
            }
            let digits = self.data.get(2..2 + num_bytes)?;
            // A long form must have no leading zero, and must be needed.
            if digits.first() == Some(&0) {
                return None;
            }
            let length = digits.iter().try_fold(0usize, |acc, &digit| {
                acc.checked_mul(256)?.checked_add(usize::from(digit))
            })?;
            if length < 0x80 {
                return None;
            }
            (length, 2 + num_bytes)
        };
        let total = header_len.checked_add(length)?;
        let full = self.data.get(..total)?;
        let contents = full.get(header_len..)?;
        self.data = self.data.get(total..)?;
        Some(Element { full, contents })
    }

    /// `CBS_get_asn1_element`: the next element, which must have `tag`.
    pub(super) fn get_asn1_element(&mut self, tag: u8) -> Option<Element<'a>> {
        if self.data.first() != Some(&tag) {
            return None;
        }
        self.get_any_element()
    }

    /// `CBS_get_asn1`: the contents of the next element, which must have `tag`.
    pub(super) fn get_asn1(&mut self, tag: u8) -> Option<&'a [u8]> {
        self.get_asn1_element(tag).map(|element| element.contents)
    }

    /// `CBS_peek_asn1_tag`.
    fn peek_asn1_tag(&self, tag: u8) -> bool {
        self.data.first() == Some(&tag)
    }
}

/// `SkipOptionalElement`: skips the next element if it has `tag`. Fails only
/// if it has `tag` and is malformed.
fn skip_optional_element(cbs: &mut Cbs<'_>, tag: u8) -> bool {
    !cbs.peek_asn1_tag(tag) || cbs.get_asn1(tag).is_some()
}

/// `SkipElements`: skips `count` elements of any tag.
fn skip_elements(cbs: &mut Cbs<'_>, count: usize) -> bool {
    (0..count).all(|_| cbs.get_any_element().is_some())
}

/// `SkipTBSCertificateToExtensions`: skips a TBSCertificate body to just
/// before its extensions.
fn skip_tbs_certificate_to_extensions(tbs_cert: &mut Cbs<'_>) -> bool {
    skip_optional_element(tbs_cert, TAG_VERSION)
        // serialNumber through subjectPublicKeyInfo.
        && skip_elements(tbs_cert, 6)
        && skip_optional_element(tbs_cert, TAG_ISSUER_UNIQUE_ID)
        && skip_optional_element(tbs_cert, TAG_SUBJECT_UNIQUE_ID)
}

/// The bytes of `outer` before `inner`, and the bytes after it. `inner` must lie
/// inside `outer`. Returns `None` otherwise.
fn split_around<'a>(outer: &'a [u8], inner: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let start = (inner.as_ptr() as usize).checked_sub(outer.as_ptr() as usize)?;
    let end = start.checked_add(inner.len())?;
    Some((outer.get(..start)?, outer.get(end..)?))
}

/// `FindExtensionElement`: the full element of the extension with `oid` in
/// `extensions`, which holds the contents of a SEQUENCE of extensions. An
/// extension that is repeated makes the search fail.
fn find_extension_element<'a>(extensions: Cbs<'a>, oid: &[u8]) -> Option<&'a [u8]> {
    let mut extensions_copy = extensions;
    let mut found = None;
    while extensions_copy.len() > 0 {
        let extension_element = extensions_copy.get_asn1_element(TAG_SEQUENCE)?;
        let mut extension = Cbs::new(extension_element.contents);
        let extension_oid = extension.get_asn1(TAG_OBJECT)?;
        if extension_oid == oid {
            if found.is_some() {
                return None;
            }
            found = Some(extension_element.full);
        }
    }
    found
}

/// `ParseSCTListFromExtensions`: the SignedCertificateTimestampList of the
/// extension with `oid`, as the encoded list.
fn parse_sct_list_from_extensions(extensions: Cbs<'_>, oid: &[u8]) -> Option<Vec<u8>> {
    let extension_element = find_extension_element(extensions, oid)?;
    let extension_contents = Cbs::new(extension_element).get_asn1(TAG_SEQUENCE)?;
    let mut extension = Cbs::new(extension_contents);
    let _extension_oid = extension.get_asn1(TAG_OBJECT)?;
    // Skip the optional critical element.
    if !skip_optional_element(&mut extension, TAG_BOOLEAN) {
        return None;
    }
    // The extension value is stored in an OCTET STRING.
    let value_contents = extension.get_asn1(TAG_OCTET_STRING)?;
    if extension.len() != 0 {
        return None;
    }
    // The extension value itself is an OCTET STRING with the serialized SCT list.
    let mut value = Cbs::new(value_contents);
    let sct_list = value.get_asn1(TAG_OCTET_STRING)?;
    if value.len() != 0 {
        return None;
    }
    Some(sct_list.to_vec())
}

/// Writes a DER element with the minimal length, as `CBB_flush` does.
fn der_element(tag: u8, contents: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    match u8::try_from(contents.len()) {
        Ok(short) if short < 0x80 => out.push(short),
        _ => {
            let length_bytes: Vec<u8> = contents
                .len()
                .to_be_bytes()
                .into_iter()
                .skip_while(|&byte| byte == 0)
                .collect();
            if let Ok(count) = u8::try_from(length_bytes.len()) {
                out.push(0x80 | count);
            }
            out.extend_from_slice(&length_bytes);
        }
    }
    out.extend_from_slice(contents);
    out
}

/// `ExtractEmbeddedSCTList`: the encoded SCT list of an X.509 leaf certificate,
/// from the extension with `EMBEDDED_SCT_OID`. The list is not decoded.
pub fn extract_embedded_sct_list(cert: &[u8]) -> Option<Vec<u8>> {
    let mut cert_cbs = Cbs::new(cert);
    let cert_body = cert_cbs.get_asn1(TAG_SEQUENCE)?;
    if cert_cbs.len() != 0 {
        return None;
    }
    let mut body = Cbs::new(cert_body);
    let tbs_body = body.get_asn1(TAG_SEQUENCE)?;
    let mut tbs_cert = Cbs::new(tbs_body);
    if !skip_tbs_certificate_to_extensions(&mut tbs_cert) {
        return None;
    }
    // Extract the extensions list.
    let extensions_wrap_contents = tbs_cert.get_asn1(TAG_EXTENSIONS)?;
    let mut extensions_wrap = Cbs::new(extensions_wrap_contents);
    let extensions = extensions_wrap.get_asn1(TAG_SEQUENCE)?;
    if extensions_wrap.len() != 0 || tbs_cert.len() != 0 {
        return None;
    }
    parse_sct_list_from_extensions(Cbs::new(extensions), EMBEDDED_SCT_OID)
}

/// `GetPrecertSignedEntry`: the PrecertChain log entry of `leaf`, whose
/// embedded SCT extension is removed from its TBSCertificate. `issuer` is the
/// certificate that signed it. On success `result` holds the entry, and the
/// function returns true. The result is reset first.
pub fn get_precert_signed_entry(
    digest: &dyn Digest,
    leaf: &[u8],
    issuer: &[u8],
    result: &mut SignedEntryData,
) -> bool {
    result.reset();

    // Parse the TBSCertificate.
    let mut cert_cbs = Cbs::new(leaf);
    let Some(cert_body) = cert_cbs.get_asn1(TAG_SEQUENCE) else {
        return false;
    };
    if cert_cbs.len() != 0 {
        return false;
    }
    let mut body = Cbs::new(cert_body);
    let Some(tbs_body) = body.get_asn1(TAG_SEQUENCE) else {
        return false;
    };
    let tbs_copy = Cbs::new(tbs_body);
    let mut tbs_cert = tbs_copy;
    if !skip_tbs_certificate_to_extensions(&mut tbs_cert) {
        return false;
    }
    // Everything parsed or skipped so far is copied to the new TBSCertificate.
    let prefix_len = tbs_copy.len() - tbs_cert.len();
    let Some(prefix) = tbs_body.get(..prefix_len) else {
        return false;
    };

    // Parse the extensions list and find the SCT extension. The reference
    // implementation does not make precerts for certificates without the
    // extension, and neither does this port.
    let Some(extensions_wrap_contents) = tbs_cert.get_asn1(TAG_EXTENSIONS) else {
        return false;
    };
    let mut extensions_wrap = Cbs::new(extensions_wrap_contents);
    let Some(extensions) = extensions_wrap.get_asn1(TAG_SEQUENCE) else {
        return false;
    };
    if extensions_wrap.len() != 0 || tbs_cert.len() != 0 {
        return false;
    }
    let Some(sct_extension) = find_extension_element(Cbs::new(extensions), EMBEDDED_SCT_OID) else {
        return false;
    };

    // Copy all extensions except the embedded SCT extension.
    let Some((before, _)) = split_around(extensions, sct_extension) else {
        return false;
    };
    let Some((_, after)) = split_around(extensions, sct_extension) else {
        return false;
    };
    let mut new_extensions = before.to_vec();
    new_extensions.extend_from_slice(after);

    let mut new_tbs_contents = prefix.to_vec();
    new_tbs_contents.extend(der_element(
        TAG_EXTENSIONS,
        &der_element(TAG_SEQUENCE, &new_extensions),
    ));
    let tbs_certificate = der_element(TAG_SEQUENCE, &new_tbs_contents);

    // Extract the issuer's public key.
    let Some(issuer_key) = extract_spki_from_der_cert(issuer) else {
        return false;
    };
    let Ok(issuer_key_hash) =
        SHA256HashValue::try_from(digest.hash(HashKind::Sha256, issuer_key).as_slice())
    else {
        return false;
    };

    // Fill in the SignedEntryData.
    result.entry_type = EntryType::Precert;
    result.tbs_certificate = tbs_certificate;
    result.issuer_key_hash = issuer_key_hash;
    true
}

/// `GetX509SignedEntry`: the X509Chain log entry of `leaf`, which is not
/// expected to have an embedded SCT. The result is reset first.
pub fn get_x509_signed_entry(leaf: &[u8], result: &mut SignedEntryData) -> bool {
    result.reset();
    result.entry_type = EntryType::X509;
    result.leaf_certificate = leaf.to_vec();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::cert::ct_log_verifier::CtLogVerifier;
    use crate::net::cert::ct_serialization::{
        decode_sct_list, decode_signed_certificate_timestamp,
    };
    use crate::net::cert::ct_test_util::*;
    use chromium_base::strings::{base64_decode_forgiving, hex_decode};
    use chromium_base::time::{Time, TimeDelta};
    use net_cert_s2::signed_certificate_timestamp::{SignedCertificateTimestamp, Version};
    use std::sync::Arc;
    use third_party_api::crypto::SignatureKind;

    // The certificates and the issuer key hash of `net/test/ct_test_util.cc` and
    // `net/data/ssl/certificates/ct-test-embedded-cert.pem`. The PEM body of the
    // precertificate chain is the leaf and its issuer.
    const PRECERT_CHAIN_PEM_0: &str = "MIIDWTCCAsKgAwIBAgIBBzANBgkqhkiG9w0BAQUFADBVMQswCQYDVQQGEwJHQjEkMCIGA1UEChMbQ2VydGlmaWNhdGUgVHJhbnNwYXJlbmN5IENBMQ4wDAYDVQQIEwVXYWxlczEQMA4GA1UEBxMHRXJ3IFdlbjAeFw0xMjA2MDEwMDAwMDBaFw0yMjA2MDEwMDAwMDBaMFIxCzAJBgNVBAYTAkdCMSEwHwYDVQQKExhDZXJ0aWZpY2F0ZSBUcmFuc3BhcmVuY3kxDjAMBgNVBAgTBVdhbGVzMRAwDgYDVQQHEwdFcncgV2VuMIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQC+75jnwmh3rjhfdTJaDB0ym+3xj6r015a/BH634c4VyVui+A7kWL19uG+KSyUhkaeb1wDDjpwDibRc1NyaEgqyHgy0HNDnKAWkEM2cW9tdSSdyba8XEPYBhzd+olsaHjnu0LiBGdwVTcaPfajjDK8VijPmyVCfSgWwFAn/Xdh+tQIDAQABo4IBOjCCATYwHQYDVR0OBBYEFCAxVBryXAX/2GWLaEN5T16QNve0MH0GA1UdIwR2MHSAFF+diA3Ic+ZU1PgN2OawwSS0R8NVoVmkVzBVMQswCQYDVQQGEwJHQjEkMCIGA1UEChMbQ2VydGlmaWNhdGUgVHJhbnNwYXJlbmN5IENBMQ4wDAYDVQQIEwVXYWxlczEQMA4GA1UEBxMHRXJ3IFdlboIBADAJBgNVHRMEAjAAMIGKBgorBgEEAdZ5AgQCBHwEegB4AHYA3xwuwRUAlFJHqWFoMl3cXHlZ6PfG04j8AC4LvT9012QAAAE92yffkwAABAMARzBFAiBIL2dRrzXbplQ2vh/WZA89v5pBQpSVkkUwKI+j5eI+BgIhAOTtwNs6xXKx4vXoq2poBlOYfc9BAn3+/6EFUZ2J7b8IMA0GCSqGSIb3DQEBBQUAA4GBAIoMS+8JnUeSea+goo5on5HhxEIb4tJpoupspOghXd7dyhUEoR58h8S3foDw6XkDUmjyfKIOFmgErlVvMWmB+Wo5Srer/T4lWsAERRP+dlcMZ5Wr5HAxM9MD+J86+mu8/FFzGd/ZW5NCQSEfY0A1w9B4MHpoxgdaLiDInza4kQyg";
    const PRECERT_CHAIN_PEM_1: &str = "MIIC0DCCAjmgAwIBAgIBADANBgkqhkiG9w0BAQUFADBVMQswCQYDVQQGEwJHQjEkMCIGA1UEChMbQ2VydGlmaWNhdGUgVHJhbnNwYXJlbmN5IENBMQ4wDAYDVQQIEwVXYWxlczEQMA4GA1UEBxMHRXJ3IFdlbjAeFw0xMjA2MDEwMDAwMDBaFw0yMjA2MDEwMDAwMDBaMFUxCzAJBgNVBAYTAkdCMSQwIgYDVQQKExtDZXJ0aWZpY2F0ZSBUcmFuc3BhcmVuY3kgQ0ExDjAMBgNVBAgTBVdhbGVzMRAwDgYDVQQHEwdFcncgV2VuMIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDVimhTYhCicRmTbneDIRgcKkATxtB7jHbrkVfT0PtLO1FuzsvRyY2RxS90P6tjXVUJnNE6uvMa5UFEJFGnTHgW8iQ8+EjPKDHM5nugSlojgZ88ujfmJNnDvbKZuDnd/iYx0ss6hPx7srXFL8/BT/9Ab1zURmnLsvfP34b7arnRsQIDAQABo4GvMIGsMB0GA1UdDgQWBBRfnYgNyHPmVNT4DdjmsMEktEfDVTB9BgNVHSMEdjB0gBRfnYgNyHPmVNT4DdjmsMEktEfDVaFZpFcwVTELMAkGA1UEBhMCR0IxJDAiBgNVBAoTG0NlcnRpZmljYXRlIFRyYW5zcGFyZW5jeSBDQTEOMAwGA1UECBMFV2FsZXMxEDAOBgNVBAcTB0VydyBXZW6CAQAwDAYDVR0TBAUwAwEB/zANBgkqhkiG9w0BAQUFAAOBgQAGCMxKbWTyIF4UbASydvkrDvqUpdryOvw4BmBtOZDQoeojPUApV2lGOwRmYef6HReZFSCa6i4Kd1F2QRIn18ADB8dHDmFYT9czQiRyf1HWkLxHqd81TbD26yWVXeGJPE3VICskovPkQNJ0tU4b03YmnKliibduyqQQkOFPOwqULg==";
    const DEFAULT_DER_CERT_HEX: &str = "308202ca30820233a003020102020106300d06092a864886f70d01010505003055310b300906035504061302474231243022060355040a131b4365727469666963617465205472616e73706172656e6379204341310e300c0603550408130557616c65733110300e060355040713074572772057656e301e170d3132303630313030303030305a170d3232303630313030303030305a3052310b30090603550406130247423121301f060355040a13184365727469666963617465205472616e73706172656e6379310e300c0603550408130557616c65733110300e060355040713074572772057656e30819f300d06092a864886f70d010101050003818d0030818902818100b1fa37936111f8792da2081c3fe41925008531dc7f2c657bd9e1de4704160b4c9f19d54ada4470404c1c51341b8f1f7538dddd28d9aca48369fc5646ddcc7617f8168aae5b41d43331fca2dadfc804d57208949061f9eef902ca47ce88c644e000f06eeeccabdc9dd2f68a22ccb09dc76e0dbc73527765b1a37a8c676253dcc10203010001a381ac3081a9301d0603551d0e041604146a0d982a3b62c44b6d2ef4e9bb7a01aa9cb798e2307d0603551d230476307480145f9d880dc873e654d4f80dd8e6b0c124b447c355a159a4573055310b300906035504061302474231243022060355040a131b4365727469666963617465205472616e73706172656e6379204341310e300c0603550408130557616c65733110300e060355040713074572772057656e82010030090603551d1304023000300d06092a864886f70d010105050003818100171cd84aac414a9a030f22aac8f688b081b2709b848b4e5511406cd707fed028597a9faefc2eee2978d633aaac14ed3235197da87e0f71b8875f1ac9e78b281749ddedd007e3ecf50645f8cbf667256cd6a1647b5e13203bb8582de7d6696f656d1c60b95f456b7fcf338571908f1c69727d24c4fccd249295795814d1dac0e6";
    const DEFAULT_ISSUER_KEY_HASH_HEX: &str =
        "02adddca08b8bf9861f035940c940156d8350fdff899a6239c6bd77255b8f8fc";

    fn decode_pem(body: &str) -> Vec<u8> {
        base64_decode_forgiving(body).unwrap_or_default()
    }

    fn precert_chain() -> (Vec<u8>, Vec<u8>) {
        (
            decode_pem(PRECERT_CHAIN_PEM_0),
            decode_pem(PRECERT_CHAIN_PEM_1),
        )
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    #[test]
    fn extract_precert() {
        let (leaf, issuer) = precert_chain();
        let mut entry = SignedEntryData::default();
        assert!(get_precert_signed_entry(
            &Sha256Digest,
            &leaf,
            &issuer,
            &mut entry
        ));
        assert_eq!(entry.entry_type, EntryType::Precert);
        // The precert log entry has no leaf certificate.
        assert!(entry.leaf_certificate.is_empty());
        // The issuer key hash is the hash of the issuer's public key.
        let expected = hex_decode(DEFAULT_ISSUER_KEY_HASH_HEX).unwrap_or_default();
        assert_eq!(expected.as_slice(), entry.issuer_key_hash.as_slice());
    }

    #[test]
    fn extract_ordinary_x509_cert() {
        let der = hex_decode(DEFAULT_DER_CERT_HEX).unwrap_or_default();
        let mut entry = SignedEntryData::default();
        assert!(get_x509_signed_entry(&der, &mut entry));
        assert_eq!(entry.entry_type, EntryType::X509);
        // The X509 log entry has no TBSCertificate.
        assert!(entry.tbs_certificate.is_empty());
        // The leaf certificate is the whole DER certificate, of 718 bytes.
        assert_eq!(entry.leaf_certificate.len(), 718);
    }

    #[test]
    fn precert_tbs_has_no_embedded_sct_extension() {
        let (leaf, issuer) = precert_chain();
        let mut entry = SignedEntryData::default();
        assert!(get_precert_signed_entry(
            &Sha256Digest,
            &leaf,
            &issuer,
            &mut entry
        ));
        // The embedded SCT extension is removed, and the rest is kept.
        assert!(!contains(&entry.tbs_certificate, EMBEDDED_SCT_OID));
        assert!(contains(&leaf, EMBEDDED_SCT_OID));
        assert!(entry.tbs_certificate.len() < leaf.len());
    }

    #[test]
    fn extract_embedded_sct_list_from_leaf() {
        let (leaf, _) = precert_chain();
        let sct_list = extract_embedded_sct_list(&leaf);
        assert!(sct_list.is_some_and(|list| !list.is_empty()));
        // A certificate without the extension gives no list.
        let der = hex_decode(DEFAULT_DER_CERT_HEX).unwrap_or_default();
        assert!(extract_embedded_sct_list(&der).is_none());
    }

    #[test]
    fn der_element_uses_minimal_lengths() {
        assert_eq!(der_element(0x04, &[1, 2]), vec![0x04, 2, 1, 2]);
        let long = vec![0u8; 0x80];
        let encoded = der_element(0x04, &long);
        assert_eq!(&encoded[..3], &[0x04, 0x81, 0x80]);
        let parsed = Cbs::new(&encoded).get_asn1(0x04);
        assert_eq!(parsed.map(<[u8]>::len), Some(0x80));
    }

    #[test]
    fn cbs_refuses_non_minimal_and_indefinite_lengths() {
        assert!(Cbs::new(&[0x04, 0x81, 0x05, 1, 2, 3, 4, 5])
            .get_any_element()
            .is_none());
        assert!(Cbs::new(&[0x04, 0x80, 0x00, 0x00])
            .get_any_element()
            .is_none());
        assert!(Cbs::new(&[0x04, 0x82, 0x00, 0x80])
            .get_any_element()
            .is_none());
        assert!(Cbs::new(&[0x1F, 0x01, 0x00]).get_any_element().is_none());
    }

    /// `ExtractEmbeddedSCT`: the SCT list of `cert`, decoded to its one SCT.
    fn extract_embedded_sct(cert: &[u8]) -> Arc<SignedCertificateTimestamp> {
        let sct_list = extract_embedded_sct_list(cert).expect("the embedded SCT list");
        let parsed = decode_sct_list(&sct_list).expect("the SCT list decodes");
        assert_eq!(parsed.len(), 1);
        let mut input = parsed[0];
        decode_signed_certificate_timestamp(&mut input).expect("the SCT decodes")
    }

    fn expected_timestamp() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_millis(1_365_181_456_275)
    }

    #[test]
    fn extract_embedded_sct_test() {
        let (leaf, _) = precert_chain();
        let sct = extract_embedded_sct(&leaf);
        assert_eq!(sct.version, Version::V1);
        assert_eq!(sct.log_id, test_public_key_id());
        assert_eq!(sct.timestamp, expected_timestamp());
    }

    #[test]
    fn extract_embedded_sct_list_with_uids() {
        // The certificate has issuerUniqueID and subjectUniqueID fields, which
        // the extractor skips (crbug.com/1199744).
        let cert = base64(EMBEDDED_WITH_UIDS_PEM_BODY);
        let sct = extract_embedded_sct(&cert);
        assert_eq!(sct.version, Version::V1);
        assert_eq!(sct.log_id, test_public_key_id());
        assert_eq!(sct.timestamp, expected_timestamp());
    }

    #[test]
    fn extracted_sct_verifies() {
        let (leaf, issuer) = precert_chain();
        let sct = extract_embedded_sct(&leaf);
        assert_eq!(
            sct.signature.signature_data,
            hex(TEST_SCT_PRECERT_SIGNATURE_DATA)
        );

        let mut entry = SignedEntryData::default();
        assert!(get_precert_signed_entry(
            &Sha256Digest,
            &leaf,
            &issuer,
            &mut entry
        ));

        // The signed input of RFC 6962, written out from the entry. The fake
        // verifier accepts only this input, with the extracted signature.
        let log_entry = precert_log_entry(&entry.issuer_key_hash, &entry.tbs_certificate);
        let signed_input = v1_sct_signed_input(1_365_181_456_275, &log_entry, &[]);
        let verifier = AcceptOnly {
            kind: SignatureKind::EcdsaSha256,
            key: test_public_key(),
            data: signed_input.clone(),
            signature: sct.signature.signature_data.clone(),
        };

        let log = CtLogVerifier::create(&Sha256Digest, &test_public_key(), "testlog".to_string())
            .expect("the test key is a P-256 key");
        assert_eq!(log.key_id(), test_public_key_id().as_slice());
        assert!(log.verify(&verifier, &entry, &sct));

        // A different timestamp in the signed input is not what the log signed.
        let other_input = v1_sct_signed_input(1_365_181_456_276, &log_entry, &[]);
        let other = AcceptOnly {
            data: other_input,
            ..verifier
        };
        assert!(!log.verify(&other, &entry, &sct));
    }

    #[test]
    fn complementary_sct_verifies() {
        let sct = x509_cert_sct();
        let cert = der_encoded_x509_cert();

        let mut entry = SignedEntryData::default();
        assert!(get_x509_signed_entry(&cert, &mut entry));

        let log_entry = x509_log_entry(&cert);
        let verifier = AcceptOnly {
            kind: SignatureKind::EcdsaSha256,
            key: test_public_key(),
            data: v1_sct_signed_input(1_365_181_456_089, &log_entry, &[]),
            signature: sct.signature.signature_data.clone(),
        };

        let log = CtLogVerifier::create(&Sha256Digest, &test_public_key(), "testlog".to_string())
            .expect("the test key is a P-256 key");
        assert!(log.verify(&verifier, &entry, &sct));
    }
}
