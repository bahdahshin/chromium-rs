// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/x509_util.h` and `net/cert/x509_util.cc`.
//!
//! The C++ builds DER with the BoringSSL `CBB` API and signs with `EVP_PKEY`.
//! Here the DER is built by plain byte functions, and the key operations are
//! the trait [`CertSigningKey`], which the caller supplies. The BoringSSL
//! `pki` parser and the `CRYPTO_BUFFER` pool are not in any crate, so the
//! functions that need them take the parser as a trait or a closure.

use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use crypto_s1::hash::HashKind;
use crypto_s1::primitives::Primitives;
use net_base_s2::hash_value::SHA256HashValue;
use net_base_s3::features::ALLOW_INVALID_CERTIFICATE_SERIAL_NUMBERS;
use net_cert_s2::asn1_util::{extract_spki_from_der_cert, Der};
use net_cert_s2::time_conversions::{
    encode_time_as_generalized_time, DerTimeCodec, GeneralizedTime,
};
use net_ssl_s1::x509_certificate::{
    CertificateList, CryptoBuffer, SignatureAlgorithm, X509Certificate,
};

/// The DER tag of a SEQUENCE.
const TAG_SEQUENCE: u8 = 0x30;
/// The DER tag of a SET.
const TAG_SET: u8 = 0x31;
/// The DER tag of an OBJECT IDENTIFIER.
const TAG_OID: u8 = 0x06;
/// The DER tag of an INTEGER.
const TAG_INTEGER: u8 = 0x02;
/// The DER tag of a BIT STRING.
const TAG_BIT_STRING: u8 = 0x03;
/// The DER tag of an OCTET STRING.
const TAG_OCTET_STRING: u8 = 0x04;
/// The DER tag of a NULL.
const TAG_NULL: u8 = 0x05;
/// The DER tag of a BOOLEAN.
const TAG_BOOLEAN: u8 = 0x01;
/// The DER tag of a UTCTime.
const TAG_UTC_TIME: u8 = 0x17;
/// The DER tag of a GeneralizedTime.
const TAG_GENERALIZED_TIME: u8 = 0x18;
/// The DER tag of a PrintableString.
const TAG_PRINTABLE_STRING: u8 = 0x13;
/// The DER tag of a UTF8String.
const TAG_UTF8_STRING: u8 = 0x0c;
/// `CBS_ASN1_CONTEXT_SPECIFIC | CBS_ASN1_CONSTRUCTED | 0`, the explicit version.
const TAG_VERSION: u8 = 0xa0;
/// `3 | CBS_ASN1_CONTEXT_SPECIFIC | CBS_ASN1_CONSTRUCTED`, the extensions.
const TAG_EXTENSIONS: u8 = 0xa3;

/// The length of a UTCTime value, `bssl::der::kUTCTimeLength`.
const UTC_TIME_LENGTH: usize = 13;
/// The length of a GeneralizedTime value, `bssl::der::kGeneralizedTimeLength`.
const GENERALIZED_TIME_LENGTH: usize = 15;

/// The C++ `kSHA256WithRSAEncryption` OID, 1.2.840.113549.1.1.11.
const SHA256_WITH_RSA_ENCRYPTION: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
/// The C++ `kECDSAWithSHA256` OID, 1.2.840.10045.4.3.2.
const ECDSA_WITH_SHA256: [u8; 8] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
/// The C++ `kCommonName` OID, 2.5.4.3.
const COMMON_NAME: [u8; 3] = [0x55, 0x04, 0x03];
/// The C++ `kCountryName` OID, 2.5.4.6.
const COUNTRY_NAME: [u8; 3] = [0x55, 0x04, 0x06];
/// The C++ `kOrganizationName` OID, 2.5.4.10.
const ORGANIZATION_NAME: [u8; 3] = [0x55, 0x04, 0x0a];
/// The C++ `kOrganizationalUnitName` OID, 2.5.4.11.
const ORGANIZATIONAL_UNIT_NAME: [u8; 3] = [0x55, 0x04, 0x0b];

/// `SSL_SIGN_RSA_PKCS1_SHA1`, the value that the `net-ssl-s1` crate uses for
/// `bssl::SignatureAlgorithm::kRsaPkcs1Sha1`.
pub const RSA_PKCS1_SHA1_SIGNATURE: SignatureAlgorithm = SignatureAlgorithm(0x0201);

/// Supported digest algorithms for signing certificates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigestAlgorithm {
    DigestSha256,
}

/// The kind of key of a certificate signer, as `EVP_PKEY_id` tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyType {
    Rsa,
    Ec,
    /// Any other key type, which cannot sign a certificate here.
    Other,
}

/// A key that signs certificates, the `EVP_PKEY` of the C++ functions. The
/// key operations are in the implementation.
pub trait CertSigningKey {
    /// `EVP_PKEY_id`.
    fn key_type(&self) -> KeyType;
    /// `EVP_marshal_public_key`: the DER SubjectPublicKeyInfo. `None` on error.
    fn marshal_public_key(&self) -> Option<Vec<u8>>;
    /// `EVP_DigestSign` of `data` with `kind`, using this key. `None` on error.
    fn sign(&self, kind: HashKind, data: &[u8]) -> Option<Vec<u8>>;
}

/// The two calls to BoringSSL's `pki` library that the signature functions
/// make on a certificate.
pub trait CertificateSignatureParser {
    /// `bssl::ParseCertificate` followed by `bssl::ParseSignatureAlgorithm` of
    /// the outer signature algorithm. `None` if either fails.
    fn certificate_signature_algorithm(&self, der: &[u8]) -> Option<SignatureAlgorithm>;
    /// `bssl::GetTlsServerEndpointDigestAlgorithm`. `None` if there is none.
    fn tls_server_endpoint_digest_algorithm(
        &self,
        algorithm: SignatureAlgorithm,
    ) -> Option<BsslDigestAlgorithm>;
}

/// `bssl::DigestAlgorithm`, the digests that `pki` knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BsslDigestAlgorithm {
    Md2,
    Md4,
    Md5,
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

/// The parser that `PKCS7_get_raw_certificates` is in BoringSSL.
pub trait Pkcs7Parser {
    /// The certificates of a PKCS#7 SignedData structure, in order. `None` if
    /// the structure does not parse.
    fn raw_certificates(&self, data: &[u8]) -> Option<Vec<Arc<dyn CryptoBuffer>>>;
}

/// The options of `bssl::ParseCertificateOptions`, the fields that this crate
/// sets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParseCertificateOptions {
    pub allow_invalid_serial_numbers: bool,
}

/// What `bssl::ParsedCertificate` gives this crate: the TBS fields that the
/// histograms read.
pub trait ParsedCertificateView {
    /// `tbs().serial_number`, the value without the INTEGER header.
    fn serial_number(&self) -> &[u8];
    /// `tbs().subject_tlv`.
    fn subject_tlv(&self) -> &[u8];
    /// `tbs().issuer_tlv`.
    fn issuer_tlv(&self) -> &[u8];
}

/// Values for the Net.Certificate.SerialNumberType histogram. These values are
/// persisted to logs. Entries should not be renumbered and numeric values should
/// never be reused.
// LINT.IfChange(SerialNumberType)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SerialNumberType {
    Positive = 0,
    Zero = 1,
    Negative = 2,
    Invalid = 3,
}
// LINT.ThenChange(//tools/metrics/histograms/metadata/net/enums.xml:NetCertificateSerialNumberType)

/// Values for the Net.Certificate.RdnAttributeOrder.* histograms. These values
/// are persisted to logs. Entries should not be renumbered and numeric values
/// should never be reused.
// LINT.IfChange(RdnAttributeOrder)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RdnAttributeOrder {
    /// Every RDN contains exactly one attribute.
    AllSingleValued = 0,
    /// At least one RDN contains multiple attributes, and all such RDNs are
    /// sorted in DER SET OF order.
    MultiValuedSorted = 1,
    /// At least one RDN is not sorted in DER SET OF order.
    MultiValuedUnsorted = 2,
}
// LINT.ThenChange(//tools/metrics/histograms/metadata/net/enums.xml:NetCertificateRdnAttributeOrder)

/// An X.509 extension to add to a certificate, `x509_util::Extension`. The C++
/// keeps raw spans of the caller's bytes; here they are copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extension {
    pub oid: Vec<u8>,
    pub critical: bool,
    pub contents: Vec<u8>,
}

impl Extension {
    /// `Extension::Extension(oid, critical, contents)`.
    pub fn new(oid: &[u8], critical: bool, contents: &[u8]) -> Self {
        Self {
            oid: oid.to_vec(),
            critical,
            contents: contents.to_vec(),
        }
    }
}

/// Builds one DER element with `tag` and `content`, with a definite length.
fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    match u8::try_from(content.len()) {
        Ok(short) if short < 0x80 => out.push(short),
        _ => {
            let bytes: Vec<u8> = content
                .len()
                .to_be_bytes()
                .into_iter()
                .skip_while(|&b| b == 0)
                .collect();
            out.push(0x80 | u8::try_from(bytes.len()).unwrap_or(u8::MAX));
            out.extend_from_slice(&bytes);
        }
    }
    out.extend_from_slice(content);
    out
}

/// `CBB_add_asn1_uint64`: the minimal DER INTEGER of `value`.
fn der_uint64(value: u64) -> Vec<u8> {
    let mut bytes: Vec<u8> = value
        .to_be_bytes()
        .into_iter()
        .skip_while(|&b| b == 0)
        .collect();
    if bytes.is_empty() {
        bytes.push(0);
    }
    if bytes.first().is_some_and(|&b| b & 0x80 != 0) {
        bytes.insert(0, 0);
    }
    der_tlv(TAG_INTEGER, &bytes)
}

/// Removes ASCII whitespace from both ends, as `base::TrimWhitespace` does.
fn trim_ascii_whitespace(s: &str) -> &str {
    s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r'))
}

/// Writes the signature algorithm `SEQUENCE` for an OID, `AddSignatureAlgorithm`
/// with an OID.
fn add_signature_algorithm_oid(oid_bytes: &[u8], null_param: bool) -> Vec<u8> {
    let mut content = der_tlv(TAG_OID, oid_bytes);
    if null_param {
        content.extend(der_tlv(TAG_NULL, &[]));
    }
    der_tlv(TAG_SEQUENCE, &content)
}

/// The algorithm of the signature with `key` and `digest_alg`,
/// `AddSignatureAlgorithm` with a key. `None` for an unsupported digest or key.
fn add_signature_algorithm(
    key: &dyn CertSigningKey,
    digest_alg: DigestAlgorithm,
) -> Option<Vec<u8>> {
    if digest_alg != DigestAlgorithm::DigestSha256 {
        return None;
    }
    match key.key_type() {
        // See RFC 4055. RSA always has null parameters.
        KeyType::Rsa => Some(add_signature_algorithm_oid(
            &SHA256_WITH_RSA_ENCRYPTION,
            true,
        )),
        // 1.2.840.10045.4.3.2
        KeyType::Ec => Some(add_signature_algorithm_oid(&ECDSA_WITH_SHA256, false)),
        KeyType::Other => None,
    }
}

/// `ToEVP`: the hash that a digest algorithm uses.
fn to_hash_kind(alg: DigestAlgorithm) -> Option<HashKind> {
    match alg {
        DigestAlgorithm::DigestSha256 => Some(HashKind::Sha256),
    }
}

/// Adds an X.509 Name with the specified distinguished name, `AddName`. The
/// name is determined by parsing `name` as a comma-separated list of type=value
/// pairs, such as "O=Organization, CN=Common Name". Returns the DER Name, or
/// `None` if the name is malformed. The C++ writes into a `CBB` and logs the
/// error; here the log is left out.
///
/// WARNING: This function does not implement the full RFC 4514 syntax for
/// distinguished names. It should only be used if `name` is a constant value.
pub fn add_name(name: &str) -> Option<Vec<u8>> {
    // Split on ',' and drop the empty parts, after trimming each part.
    let attributes: Vec<&str> = name
        .split(',')
        .map(trim_ascii_whitespace)
        .filter(|part| !part.is_empty())
        .collect();
    if attributes.is_empty() {
        return None;
    }

    let mut rdns = Vec::new();
    for attribute in attributes {
        // The parts are not trimmed, and empty parts are kept.
        let parts: Vec<&str> = attribute.split('=').collect();
        let (type_string, value_string) = match parts.as_slice() {
            [type_string, value_string] => (*type_string, *value_string),
            _ => return None,
        };
        let type_bytes: &[u8] = match type_string {
            "CN" => &COMMON_NAME,
            "C" => &COUNTRY_NAME,
            "O" => &ORGANIZATION_NAME,
            "OU" => &ORGANIZATIONAL_UNIT_NAME,
            _ => return None,
        };
        let value_tag = if type_string == "C" {
            TAG_PRINTABLE_STRING
        } else {
            TAG_UTF8_STRING
        };
        let mut attr = der_tlv(TAG_OID, type_bytes);
        attr.extend(der_tlv(value_tag, value_string.as_bytes()));
        // Each attribute is one RDN, a SET with one SEQUENCE.
        rdns.extend(der_tlv(TAG_SET, &der_tlv(TAG_SEQUENCE, &attr)));
    }
    Some(der_tlv(TAG_SEQUENCE, &rdns))
}

/// Converts DER certificates into X509Certificate objects, dropping the ones
/// that do not parse. `create` is `X509Certificate::CreateFromBytes`.
pub fn convert_to_x509_certificates_ignore_errors(
    certs_bytes: &[Vec<u8>],
    create: impl Fn(&[u8]) -> Option<Arc<dyn X509Certificate>>,
) -> CertificateList {
    certs_bytes
        .iter()
        .map(Vec::as_slice)
        .filter_map(&create)
        .collect()
}

/// Parses all the certificates that parse, and drops the others. `parse` is
/// `CreateParsedCertificate` with no error output.
pub fn parse_all_valid_certs<P>(
    x509_certs: &CertificateList,
    parse: impl Fn(Arc<dyn CryptoBuffer>) -> Option<P>,
) -> Vec<P> {
    x509_certs
        .iter()
        .filter_map(|cert| parse(Arc::clone(cert.cert_buffer())))
        .collect()
}

/// Returns true if `time` is in the range of UTCTime, `GeneralizedTime::InUTCTimeRange`.
fn in_utc_time_range(time: &GeneralizedTime) -> bool {
    (1950..2050).contains(&time.year)
}

/// Encodes the value of a UTCTime, `bssl::der::EncodeUTCTime`.
fn encode_utc_time(time: &GeneralizedTime) -> Option<Vec<u8>> {
    if !in_utc_time_range(time) {
        return None;
    }
    let text = format!(
        "{:02}{:02}{:02}{:02}{:02}{:02}Z",
        time.year % 100,
        time.month,
        time.day,
        time.hours,
        time.minutes,
        time.seconds
    );
    (text.len() == UTC_TIME_LENGTH).then(|| text.into_bytes())
}

/// Encodes the value of a GeneralizedTime, `bssl::der::EncodeGeneralizedTime`.
fn encode_generalized_time(time: &GeneralizedTime) -> Option<Vec<u8>> {
    let text = format!(
        "{:04}{:02}{:02}{:02}{:02}{:02}Z",
        time.year, time.month, time.day, time.hours, time.minutes, time.seconds
    );
    (text.len() == GENERALIZED_TIME_LENGTH).then(|| text.into_bytes())
}

/// Adds a RFC 5280 Time value, `CBBAddTime`. Returns the DER element, which is
/// UTCTime when the time is in its range, and GeneralizedTime otherwise.
pub fn cbb_add_time(codec: &dyn DerTimeCodec, time: Time) -> Option<Vec<u8>> {
    let generalized_time = encode_time_as_generalized_time(codec, time)?;
    // Per RFC 5280, 4.1.2.5, times which fit in UTCTime must be encoded as
    // UTCTime rather than GeneralizedTime.
    if in_utc_time_range(&generalized_time) {
        Some(der_tlv(TAG_UTC_TIME, &encode_utc_time(&generalized_time)?))
    } else {
        Some(der_tlv(
            TAG_GENERALIZED_TIME,
            &encode_generalized_time(&generalized_time)?,
        ))
    }
}

/// Hashes `data` with `kind` through `primitives`, as `EVP_Digest` does.
fn digest(primitives: &dyn Primitives, kind: HashKind, data: &[u8]) -> Vec<u8> {
    let mut state = primitives.hash_start(kind);
    state.update(data);
    state.finish()
}

/// Generates a `tls-server-end-point` channel binding for `certificate`,
/// `GetTLSServerEndPointChannelBinding`. Returns the binding, or `None` if it
/// cannot be made. The C++ writes into `token` and this returns the value
/// instead; `token` is left alone on failure in both.
pub fn get_tls_server_end_point_channel_binding(
    certificate_der: &[u8],
    parser: &dyn CertificateSignatureParser,
    primitives: &dyn Primitives,
) -> Option<Vec<u8>> {
    let signature_algorithm = parser.certificate_signature_algorithm(certificate_der)?;
    let binding_digest = parser.tls_server_endpoint_digest_algorithm(signature_algorithm)?;
    let kind = match binding_digest {
        // Legacy digests are not supported, and the parser maps MD5 and SHA-1 to
        // SHA-256. The C++ marks these NOTREACHED. This port returns `None`.
        BsslDigestAlgorithm::Md2
        | BsslDigestAlgorithm::Md4
        | BsslDigestAlgorithm::Md5
        | BsslDigestAlgorithm::Sha1 => return None,
        BsslDigestAlgorithm::Sha256 => HashKind::Sha256,
        BsslDigestAlgorithm::Sha384 => HashKind::Sha384,
        BsslDigestAlgorithm::Sha512 => HashKind::Sha512,
    };
    let digest_bytes = digest(primitives, kind, certificate_der);
    Some(channel_binding_token(&digest_bytes))
}

/// The token of a digest: the prefix and the raw bytes of the digest, which are
/// not text.
fn channel_binding_token(digest_bytes: &[u8]) -> Vec<u8> {
    [b"tls-server-end-point:", digest_bytes].concat()
}

/// Creates a certificate which cannot be used, `CreateUnusableCert`. The caller
/// supplies `key`, which the C++ generates as a P-256 key, and `clock`, which
/// gives the validity period: from 5 minutes ago to 1 hour from now.
///
/// The C++ CHECK-fails when the certificate cannot be made. This returns `None`.
pub fn create_unusable_cert(
    subject: &str,
    key: &dyn CertSigningKey,
    clock: &dyn Clock,
    codec: &dyn DerTimeCodec,
) -> Option<Vec<u8>> {
    const SERIAL: u32 = 1;
    let now = clock.now();
    let not_valid_before = now - TimeDelta::from_minutes(5);
    let not_valid_after = now + TimeDelta::from_hours(1);
    create_self_signed_cert(
        key,
        DigestAlgorithm::DigestSha256,
        subject,
        SERIAL,
        not_valid_before,
        not_valid_after,
        &[],
        codec,
    )
}

/// Creates a certificate signed by `issuer_key` and returns its DER,
/// `CreateCert`. `subject` and `issuer` are names as in [`add_name`]. Returns
/// `None` on any failure, in which case the C++ leaves `der_encoded` unchanged.
#[allow(clippy::too_many_arguments)]
pub fn create_cert(
    subject_key: &dyn CertSigningKey,
    digest_alg: DigestAlgorithm,
    subject: &str,
    serial_number: u32,
    not_valid_before: Time,
    not_valid_after: Time,
    extension_specs: &[Extension],
    issuer: &str,
    issuer_key: &dyn CertSigningKey,
    codec: &dyn DerTimeCodec,
) -> Option<Vec<u8>> {
    // See RFC 5280, section 4.1. First, construct the TBSCertificate.
    let mut tbs_content = der_tlv(TAG_VERSION, &der_uint64(2));
    tbs_content.extend(der_uint64(u64::from(serial_number)));
    // signature
    tbs_content.extend(add_signature_algorithm(issuer_key, digest_alg)?);
    tbs_content.extend(add_name(issuer)?);
    // validity
    let mut validity = cbb_add_time(codec, not_valid_before)?;
    validity.extend(cbb_add_time(codec, not_valid_after)?);
    tbs_content.extend(der_tlv(TAG_SEQUENCE, &validity));
    // subject
    tbs_content.extend(add_name(subject)?);
    // subjectPublicKeyInfo
    tbs_content.extend(subject_key.marshal_public_key()?);

    if !extension_specs.is_empty() {
        let mut extensions = Vec::new();
        for extension_spec in extension_specs {
            let mut extension = der_tlv(TAG_OID, &extension_spec.oid);
            if extension_spec.critical {
                extension.extend(der_tlv(TAG_BOOLEAN, &[0xff]));
            }
            extension.extend(der_tlv(TAG_OCTET_STRING, &extension_spec.contents));
            extensions.extend(der_tlv(TAG_SEQUENCE, &extension));
        }
        tbs_content.extend(der_tlv(TAG_EXTENSIONS, &der_tlv(TAG_SEQUENCE, &extensions)));
    }
    let tbs_cert = der_tlv(TAG_SEQUENCE, &tbs_content);

    // Sign the TBSCertificate and write the entire certificate.
    let hash_kind = to_hash_kind(digest_alg)?;
    let signature = issuer_key.sign(hash_kind, &tbs_cert)?;
    let mut cert_content = tbs_cert;
    cert_content.extend(add_signature_algorithm(issuer_key, digest_alg)?);
    // The bit string has no unused bits.
    let mut bit_string = vec![0u8];
    bit_string.extend(signature);
    cert_content.extend(der_tlv(TAG_BIT_STRING, &bit_string));
    Some(der_tlv(TAG_SEQUENCE, &cert_content))
}

/// Creates a self-signed certificate from `key`, `CreateSelfSignedCert`.
#[allow(clippy::too_many_arguments)]
pub fn create_self_signed_cert(
    key: &dyn CertSigningKey,
    alg: DigestAlgorithm,
    subject: &str,
    serial_number: u32,
    not_valid_before: Time,
    not_valid_after: Time,
    extension_specs: &[Extension],
    codec: &dyn DerTimeCodec,
) -> Option<Vec<u8>> {
    create_cert(
        key,
        alg,
        subject,
        serial_number,
        not_valid_before,
        not_valid_after,
        extension_specs,
        subject,
        key,
        codec,
    )
}

/// Returns a vector with new references to the same buffers, `DupCryptoBuffers`.
pub fn dup_crypto_buffers(buffers: &[Arc<dyn CryptoBuffer>]) -> Vec<Arc<dyn CryptoBuffer>> {
    buffers.to_vec()
}

/// Compares two buffers by their contents, `CryptoBufferEqual`. Two references
/// to the same buffer are equal.
pub fn crypto_buffer_equal(a: &dyn CryptoBuffer, b: &dyn CryptoBuffer) -> bool {
    if std::ptr::addr_eq(a, b) {
        return true;
    }
    crypto_buffer_as_span(a) == crypto_buffer_as_span(b)
}

/// Returns the bytes of `buffer`, `CryptoBufferAsStringPiece`. The C++ returns a
/// string view, which may hold any bytes, so this returns the bytes.
pub fn crypto_buffer_as_string_piece(buffer: &dyn CryptoBuffer) -> &[u8] {
    buffer.bytes()
}

/// Returns the bytes of `buffer`, `CryptoBufferAsSpan`.
pub fn crypto_buffer_as_span(buffer: &dyn CryptoBuffer) -> &[u8] {
    buffer.bytes()
}

/// Creates a certificate from a chain of buffers, `CreateX509CertificateFromBuffers`.
/// The first buffer is the certificate and the others are intermediates. `create`
/// is `X509Certificate::CreateFromBuffer`. Returns `None` for an empty chain, which
/// the C++ marks NOTREACHED.
pub fn create_x509_certificate_from_buffers(
    buffers: &[Arc<dyn CryptoBuffer>],
    create: impl FnOnce(
        Arc<dyn CryptoBuffer>,
        Vec<Arc<dyn CryptoBuffer>>,
    ) -> Option<Arc<dyn X509Certificate>>,
) -> Option<Arc<dyn X509Certificate>> {
    let (first, intermediates) = buffers.split_first()?;
    create(Arc::clone(first), intermediates.to_vec())
}

/// Parses the certificates of a PKCS#7 SignedData structure and appends them to
/// `handles`, `CreateCertBuffersFromPKCS7Bytes`. On failure `handles` is not
/// changed.
pub fn create_cert_buffers_from_pkcs7_bytes(
    data: &[u8],
    parser: &dyn Pkcs7Parser,
    handles: &mut Vec<Arc<dyn CryptoBuffer>>,
) -> bool {
    match parser.raw_certificates(data) {
        Some(certs) => {
            handles.extend(certs);
            true
        }
        None => false,
    }
}

/// Returns the default ParseCertificateOptions for the net stack,
/// `DefaultParseCertificateOptions`. `features` is the feature list to read.
pub fn default_parse_certificate_options(features: &FeatureList) -> ParseCertificateOptions {
    ParseCertificateOptions {
        allow_invalid_serial_numbers: features
            .is_enabled(&ALLOW_INVALID_CERTIFICATE_SERIAL_NUMBERS),
    }
}

/// Returns true if the bytes of `content` are the elements of a DER SET OF in
/// sorted order, as `CBS_is_valid_asn1_set_of`. Each element is compared with
/// its encoding, and the shorter one is padded with zeros to the length of the
/// longer one (X.690, 8.6.6).
fn is_valid_asn1_set_of(content: &[u8]) -> bool {
    let mut parser = Der::new(content);
    let mut previous: Option<&[u8]> = None;
    while parser.has_more() {
        let Some(element) = parser.read_raw_tlv() else {
            return false;
        };
        if let Some(previous) = previous {
            let len = previous.len().max(element.len());
            let padded_prev = previous
                .iter()
                .copied()
                .chain(std::iter::repeat(0))
                .take(len);
            let padded_cur = element
                .iter()
                .copied()
                .chain(std::iter::repeat(0))
                .take(len);
            if padded_prev.gt(padded_cur) {
                return false;
            }
        }
        previous = Some(element);
    }
    true
}

/// Classifies the attribute order of the RDNs in `name_tlv`, or returns `None` if
/// `name_tlv` is not a valid Name. This is used for metrics.
fn get_rdn_attribute_order(name_tlv: &[u8]) -> Option<RdnAttributeOrder> {
    let mut name_parser = Der::new(name_tlv);
    let mut rdn_sequence_parser = name_parser.read_sequence()?;
    if name_parser.has_more() {
        return None;
    }

    let mut order = RdnAttributeOrder::AllSingleValued;
    while rdn_sequence_parser.has_more() {
        let rdn = rdn_sequence_parser.read_tag(TAG_SET)?;
        if !is_valid_asn1_set_of(rdn) {
            return Some(RdnAttributeOrder::MultiValuedUnsorted);
        }

        let mut rdn_parser = Der::new(rdn);
        rdn_parser.read_raw_tlv()?;
        if rdn_parser.has_more() {
            order = RdnAttributeOrder::MultiValuedSorted;
        }
    }
    Some(order)
}

/// Returns true if `value` is a valid DER INTEGER, `bssl::der::IsValidInteger`.
/// Sets `negative` to the sign bit of the first byte. `value` is the content
/// without the header.
fn is_valid_integer(value: &[u8]) -> Option<bool> {
    let (&first, _) = value.split_first()?;
    let negative = (first & 0x80) != 0;
    if let [b0, b1, ..] = value {
        // Redundant leading bytes are not allowed.
        if (*b0 == 0x00 && (*b1 & 0x80) == 0) || (*b0 == 0xff && (*b1 & 0x80) != 0) {
            return None;
        }
    }
    Some(negative)
}

/// Parses a certificate with `parse` and records the Net.Certificate histograms,
/// `CreateParsedCertificate`. `parse` is `ParsedCertificate::Create` with the
/// options from `DefaultParseCertificateOptions`, and `errors` belongs to it.
pub fn create_parsed_certificate<P: ParsedCertificateView>(
    cert_buffer: Arc<dyn CryptoBuffer>,
    parse: impl FnOnce(Arc<dyn CryptoBuffer>, ParseCertificateOptions) -> Option<P>,
    features: &FeatureList,
    histograms: &Histograms,
) -> Option<P> {
    let cert = parse(cert_buffer, default_parse_certificate_options(features))?;

    let serial = cert.serial_number();
    histograms.record(
        "Net.Certificate.SerialNumberLength",
        i64::try_from(serial.len()).unwrap_or(i64::MAX),
    );

    let serial_type = match is_valid_integer(serial) {
        None => SerialNumberType::Invalid,
        Some(true) => SerialNumberType::Negative,
        Some(false) if serial == [0u8] => SerialNumberType::Zero,
        Some(false) => SerialNumberType::Positive,
    };
    histograms.record("Net.Certificate.SerialNumberType", serial_type as i64);

    // `ParsedCertificate::Create` already checked that both names parse.
    if let Some(order) = get_rdn_attribute_order(cert.subject_tlv()) {
        histograms.record("Net.Certificate.RdnAttributeOrder.Subject", order as i64);
    }
    if let Some(order) = get_rdn_attribute_order(cert.issuer_tlv()) {
        histograms.record("Net.Certificate.RdnAttributeOrder.Issuer", order as i64);
    }
    Some(cert)
}

/// Returns the SHA-256 hash of the SubjectPublicKeyInfo of the certificate in
/// `buffer`, `CalculateSha256SpkiHash`.
///
/// # Panics
///
/// Panics if `buffer` does not hold a certificate with a SubjectPublicKeyInfo.
/// The C++ CHECK-fails here as well, so do not use this on untrusted input.
pub fn calculate_sha256_spki_hash(
    buffer: &dyn CryptoBuffer,
    primitives: &dyn Primitives,
) -> SHA256HashValue {
    let Some(spki) = extract_spki_from_der_cert(buffer.bytes()) else {
        panic!("CalculateSha256SpkiHash: the certificate has no SubjectPublicKeyInfo");
    };
    crypto_s1::hash::sha256(primitives, spki)
}

/// Returns true if the signature on the certificate is RSASSA-PKCS1-v1_5 with
/// SHA-1, `HasRsaPkcs1Sha1Signature`. Returns false if the certificate does not
/// parse.
pub fn has_rsa_pkcs1_sha1_signature(
    cert_buffer: &dyn CryptoBuffer,
    parser: &dyn CertificateSignatureParser,
) -> bool {
    parser.certificate_signature_algorithm(cert_buffer.bytes()) == Some(RSA_PKCS1_SHA1_SIGNATURE)
}

/// The largest number of bytes that one base-128 OID component takes for a
/// `u64`, `kMaxBase128Uint64Size`.
const MAX_BASE128_UINT64_SIZE: usize = 10;

/// Parses one DER-encoded OID component, `ParseOidComponent`. Returns `None` if
/// the encoding is not minimal, is truncated, or does not fit in a `u64`.
fn parse_oid_component(component: &[u8]) -> Option<u64> {
    if component.is_empty() || component[0] == 0x80 {
        return None;
    }
    let mut out: u64 = 0;
    let mut rest = component;
    while let Some((&b, tail)) = rest.split_first() {
        // The continuation bit must be set exactly when there are more bytes.
        let continuation_bit = b & 0x80 != 0;
        if continuation_bit == tail.is_empty() {
            return None;
        }
        if out >= (1u64 << 57) {
            // Ensures that `out << 7` does not overflow.
            return None;
        }
        out = (out << 7) | u64::from(b & 0x7f);
        rest = tail;
    }
    Some(out)
}

/// Appends `value` as a minimally encoded base-128 OID component to `out`,
/// `CBB_add_asn1_oid_component`.
fn append_base128_component(out: &mut Vec<u8>, value: u64) {
    let mut groups = [0u8; MAX_BASE128_UINT64_SIZE];
    let mut count = 0;
    let mut v = value;
    loop {
        groups[count] = (v & 0x7f) as u8;
        count += 1;
        v >>= 7;
        if v == 0 {
            break;
        }
    }
    // The groups are least significant first. Write the most significant first,
    // with the continuation bit on every byte but the last.
    for (k, &g) in groups[..count].iter().rev().enumerate() {
        let continuation = if k + 1 < count { 0x80 } else { 0 };
        out.push(g | continuation);
    }
}

/// Returns `oid` with one more component, `AppendOidComponent`.
pub fn append_oid_component(oid: &[u8], component: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(oid.len() + MAX_BASE128_UINT64_SIZE);
    out.extend_from_slice(oid);
    append_base128_component(&mut out, component);
    out
}

/// Returns the one component of `oid` that follows `base`,
/// `LastOidComponentFromBase`. Returns `None` if `oid` does not start with
/// `base`, or if exactly one well-formed component does not follow it.
pub fn last_oid_component_from_base(oid: &[u8], base: &[u8]) -> Option<u64> {
    if base.len() >= oid.len() || !oid.starts_with(base) {
        return None;
    }
    parse_oid_component(&oid[base.len()..])
}

/// The result of `SplitLastOidComponent`, `BaseOidAndComponent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BaseOidAndComponent<'a> {
    /// The bytes of `oid` before the last component. These are not checked to be
    /// valid DER.
    pub base_id: &'a [u8],
    /// The last component of `oid`, as an integer.
    pub last_component: u64,
}

/// Splits `oid` into its base and its last component, `SplitLastOidComponent`.
/// Returns `None` if the last component is not well formed.
pub fn split_last_oid_component(oid: &[u8]) -> Option<BaseOidAndComponent<'_>> {
    if oid.is_empty() {
        return None;
    }
    // Walk back from the second to last byte to the byte before the last
    // component, which is the one without the continuation bit.
    let mut last_component_size = 1;
    while last_component_size < oid.len() {
        let b = oid[oid.len() - last_component_size - 1];
        if b & 0x80 == 0 {
            break;
        }
        last_component_size += 1;
    }
    let split = oid.len() - last_component_size;
    let last_component = parse_oid_component(&oid[split..])?;
    Some(BaseOidAndComponent {
        base_id: &oid[..split],
        last_component,
    })
}

/// Returns the text form of a DER-encoded relative OID, `RelativeOidToString`.
/// Returns an empty string if the encoding is not valid.
pub fn relative_oid_to_string(relative_oid: &[u8]) -> String {
    let mut parts = Vec::new();
    let mut rest = relative_oid;
    while !rest.is_empty() {
        // The component ends at the first byte without the continuation bit.
        let end = rest
            .iter()
            .position(|b| b & 0x80 == 0)
            .map_or(rest.len(), |i| i + 1);
        let Some(value) = parse_oid_component(&rest[..end]) else {
            return String::new();
        };
        parts.push(value.to_string());
        rest = &rest[end..];
    }
    parts.join(".")
}

/// Splits the wire format of `TrustAnchorIdentifiers` into its IDs,
/// `ParseTlsTrustAnchorIDs`. Each ID is a length byte and the relative OID.
/// Returns an empty list if any ID is empty or truncated.
pub fn parse_tls_trust_anchor_ids(wire_ids: &[u8]) -> Vec<Vec<u8>> {
    let mut parsed_ids = Vec::new();
    let mut rest = wire_ids;
    while let Some((&len, tail)) = rest.split_first() {
        let len = usize::from(len);
        if len == 0 || tail.len() < len {
            return Vec::new();
        }
        let (id, tail) = tail.split_at(len);
        parsed_ids.push(id.to_vec());
        rest = tail;
    }
    parsed_ids
}

/// Returns the text form of trust anchor IDs, joined with ", ",
/// `TrustAnchorIDsToString`.
pub fn trust_anchor_ids_to_string(trust_anchor_ids: &[Vec<u8>]) -> String {
    trust_anchor_ids
        .iter()
        .map(|id| relative_oid_to_string(id))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Returns the trust anchor ID of a landmark group, `CreateMtcLandmarkGroupTrustAnchorID`.
pub fn create_mtc_landmark_group_trust_anchor_id(
    ca_id: &[u8],
    log_number: u16,
    landmark_number: u64,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(ca_id.len() + MAX_BASE128_UINT64_SIZE * 3);
    out.extend_from_slice(ca_id);
    append_base128_component(&mut out, 2);
    append_base128_component(&mut out, u64::from(log_number));
    append_base128_component(&mut out, landmark_number);
    out
}

/// Encodes trust anchor IDs as a sorted, length-prefixed list,
/// `EncodeTlsRequestedTrustAnchorIDList`. Panics if an ID is longer than 255
/// bytes, as the C++ `checked_cast` does.
pub fn encode_tls_requested_trust_anchor_id_list(mut trust_anchor_ids: Vec<Vec<u8>>) -> Vec<u8> {
    trust_anchor_ids.sort();
    let mut result = Vec::new();
    for tai in &trust_anchor_ids {
        let len = u8::try_from(tai.len()).expect("trust anchor ID longer than 255 bytes");
        result.push(len);
        result.extend_from_slice(tai);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_binding_token_keeps_the_raw_digest() {
        let digest_bytes: Vec<u8> = (0xE0..=0xFF).collect();
        let token = channel_binding_token(&digest_bytes);
        assert_eq!(token.len(), 21 + 32);
        assert_eq!(
            token.strip_prefix(&b"tls-server-end-point:"[..]),
            Some(&digest_bytes[..])
        );
    }

    #[test]
    fn add_name_encodes_attributes() {
        let name = add_name("C=US, O=Org, CN=Common").unwrap_or_default();
        assert_eq!(name.first(), Some(&TAG_SEQUENCE));
        assert!(name.windows(2).any(|w| w == [TAG_PRINTABLE_STRING, 0x02]));
    }

    #[test]
    fn add_name_rejects_malformed() {
        assert_eq!(add_name(""), None);
        assert_eq!(add_name(" , "), None);
        assert_eq!(add_name("CN"), None);
        assert_eq!(add_name("=x"), None);
        assert_eq!(add_name("X=y"), None);
        assert_eq!(add_name("CN=a=b"), None);
        // Whitespace inside the type is kept, so "CN " is unknown.
        assert_eq!(add_name("CN =x"), None);
    }

    #[test]
    fn der_uint64_minimal() {
        assert_eq!(der_uint64(0), vec![0x02, 0x01, 0x00]);
        assert_eq!(der_uint64(2), vec![0x02, 0x01, 0x02]);
        assert_eq!(der_uint64(0x80), vec![0x02, 0x02, 0x00, 0x80]);
    }

    #[test]
    fn der_tlv_long_form() {
        let content = vec![0u8; 200];
        let out = der_tlv(TAG_OCTET_STRING, &content);
        assert_eq!(out.get(..3), Some(&[0x04, 0x81, 200][..]));
        assert_eq!(out.len(), 203);
    }

    #[test]
    fn set_of_order() {
        // Sorted, with the shorter element padded by zeros.
        assert!(is_valid_asn1_set_of(&[0x02, 0x01, 0x01, 0x02, 0x01, 0x02]));
        assert!(!is_valid_asn1_set_of(&[0x02, 0x01, 0x02, 0x02, 0x01, 0x01]));
        assert!(is_valid_asn1_set_of(&[]));
    }

    #[test]
    fn integer_validity() {
        assert_eq!(is_valid_integer(&[]), None);
        assert_eq!(is_valid_integer(&[0x00, 0x01]), None);
        assert_eq!(is_valid_integer(&[0x00, 0x80]), Some(false));
        // 0xff 0x7f is a negative value with no redundant byte.
        assert_eq!(is_valid_integer(&[0xff, 0x7f]), Some(true));
        assert_eq!(is_valid_integer(&[0xff, 0x80]), None);
        assert_eq!(is_valid_integer(&[0x80]), Some(true));
    }

    #[test]
    fn to_hash_kind_is_sha256() {
        assert_eq!(
            to_hash_kind(DigestAlgorithm::DigestSha256),
            Some(HashKind::Sha256)
        );
    }
}

#[cfg(test)]
mod oid_tests {
    use super::*;

    fn expect_split(base: &[u8], last: u64) -> Option<BaseOidAndComponent<'_>> {
        Some(BaseOidAndComponent {
            base_id: base,
            last_component: last,
        })
    }

    #[test]
    fn last_oid_component_from_base_cases() {
        let base = [0x1, 0x2, 0x3];
        assert_eq!(
            last_oid_component_from_base(&[0x1, 0x2, 0x3, 0x4], &base),
            Some(4)
        );
        assert_eq!(
            last_oid_component_from_base(
                &[0x1, 0x2, 0x3, 0x81, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f],
                &base
            ),
            Some(u64::MAX)
        );
        // Last component is too big.
        assert_eq!(
            last_oid_component_from_base(
                &[0x1, 0x2, 0x3, 0x82, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x0],
                &base
            ),
            None
        );
        // Last component is not minimally encoded.
        assert_eq!(
            last_oid_component_from_base(&[0x1, 0x2, 0x3, 0x80, 0x01], &base),
            None
        );
        // Last component is truncated.
        assert_eq!(
            last_oid_component_from_base(&[0x1, 0x2, 0x3, 0x81], &base),
            None
        );
        // More than one OID component after base.
        assert_eq!(
            last_oid_component_from_base(&[0x1, 0x2, 0x3, 0x4, 0x5], &base),
            None
        );
        // No OID components after base.
        assert_eq!(last_oid_component_from_base(&[0x1, 0x2, 0x3], &base), None);
        // Base doesn't match.
        assert_eq!(
            last_oid_component_from_base(&[0x1, 0x2, 0x4, 0x5], &base),
            None
        );
        // OID shorter than base.
        assert_eq!(last_oid_component_from_base(&[0x1, 0x2], &base), None);
    }

    #[test]
    fn split_last_oid_component_cases() {
        assert_eq!(
            split_last_oid_component(&[0x1, 0x2, 0x3, 0x4]),
            expect_split(&[0x1, 0x2, 0x3], 4)
        );
        assert_eq!(
            split_last_oid_component(&[0x1, 0x2, 0x3, 0x81, 0x4]),
            expect_split(&[0x1, 0x2, 0x3], 0x84)
        );
        assert_eq!(
            split_last_oid_component(&[
                0x1, 0x2, 0x3, 0x81, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f
            ]),
            expect_split(&[0x1, 0x2, 0x3], u64::MAX)
        );
        // Last component is too big.
        assert_eq!(
            split_last_oid_component(&[
                0x1, 0x2, 0x3, 0x82, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x0
            ]),
            None
        );
        // Last component is not minimally encoded.
        assert_eq!(split_last_oid_component(&[0x1, 0x2, 0x3, 0x80, 0x01]), None);
        // Last component is truncated.
        assert_eq!(split_last_oid_component(&[0x1, 0x2, 0x3, 0x81]), None);
        // One-byte base, one-byte last component.
        assert_eq!(
            split_last_oid_component(&[0x3, 0x4]),
            expect_split(&[0x3], 4)
        );
        // Empty base, one-byte last component.
        assert_eq!(split_last_oid_component(&[0x4]), expect_split(&[], 4));
        // Empty base, multi-byte last component.
        assert_eq!(
            split_last_oid_component(&[0x81, 0x4]),
            expect_split(&[], 0x84)
        );
        // Empty input.
        assert_eq!(split_last_oid_component(&[]), None);
    }

    #[test]
    fn parse_tls_trust_anchor_ids_cases() {
        let id1 = vec![0x82, 0xda, 0x4b, 0x30, 0x07];
        let id2 = vec![0x82, 0xda, 0x4b, 0x30, 0x07, 0x7f];
        assert_eq!(
            parse_tls_trust_anchor_ids(&[
                5, 0x82, 0xda, 0x4b, 0x30, 0x07, 6, 0x82, 0xda, 0x4b, 0x30, 0x07, 0x7f,
            ]),
            vec![id1.clone(), id2]
        );
        assert_eq!(
            parse_tls_trust_anchor_ids(&[5, 0x82, 0xda, 0x4b, 0x30, 0x07]),
            vec![id1.clone()]
        );
        // ParseTlsTrustAnchorIDs doesn't care whether the IDs are well-formatted.
        assert_eq!(parse_tls_trust_anchor_ids(&[1, 0xff]).len(), 1);
        // 0-length IDs should be rejected.
        assert!(parse_tls_trust_anchor_ids(&[0]).is_empty());
        // Length of the next ID is larger than the bytes that remain.
        assert!(parse_tls_trust_anchor_ids(&[5, 0x82, 0xda, 0x4b, 0x30, 0x07, 2, 0x01]).is_empty());
    }

    #[test]
    fn trust_anchor_ids_to_string_cases() {
        let ids = vec![
            vec![0x82, 0xda, 0x4b, 0x30, 0x07],
            vec![0x82, 0xda, 0x4b, 0x30, 0x07, 0x7f],
        ];
        assert_eq!(
            trust_anchor_ids_to_string(&ids),
            "44363.48.7, 44363.48.7.127"
        );
    }
}
