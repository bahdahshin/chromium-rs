// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/two_qwac_unittest.cc`, with the header builder of
//! `net/test/two_qwac_cert_binding_builder.cc`.
//!
//! The C++ builder makes real certificates with `net::CertBuilder` and signs
//! the header. This builder makes minimal DER certificates, which carry only
//! the parts that `TwoQwacCertBinding` reads: the serial number, the issuer,
//! the validity, the subject and the SubjectPublicKeyInfo. Its signature is 64
//! zero bytes, which are not a signature. So the tests that verify a signature
//! with a real verifier are not in this file.
//!
//! The fakes below stand in for `X509Certificate::CreateFromBuffer` and for
//! the public-key operations of `JwsCrypto`.

use super::*;

use chromium_base::strings::base64_encode;
use chromium_base::time::Time;
use crypto_s1::reference::ReferencePrimitives;
use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, SignatureAlgorithm};

/// The tag of a DER SEQUENCE.
const TAG_SEQUENCE: u8 = 0x30;
/// The tag of a DER INTEGER.
const TAG_INTEGER: u8 = 0x02;

/// Encodes one DER TLV with a definite length of up to 65535 bytes.
fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let len = content.len();
    let mut out = vec![tag];
    if len < 0x80 {
        out.push(len as u8);
    } else if len <= 0xFF {
        out.extend_from_slice(&[0x81, len as u8]);
    } else {
        out.extend_from_slice(&[0x82, (len >> 8) as u8, len as u8]);
    }
    out.extend_from_slice(content);
    out
}

/// The kind of the leaf key of a builder. The marker is the value of the
/// INTEGER in the fake SubjectPublicKeyInfo, see [`fake_spki`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeafKey {
    /// A P-256 key, as for ES256.
    EcP256,
    /// A P-384 key, which ES256 does not accept.
    EcP384,
    /// An RSA key, as for RS256 and PS256.
    Rsa,
}

impl LeafKey {
    fn marker(self) -> u8 {
        match self {
            Self::EcP256 => 1,
            Self::EcP384 => 2,
            Self::Rsa => 3,
        }
    }
}

/// A fake SubjectPublicKeyInfo, `SEQUENCE { INTEGER marker }`. Its marker says
/// which kind of key it is.
fn fake_spki(key: LeafKey) -> Vec<u8> {
    tlv(TAG_SEQUENCE, &tlv(TAG_INTEGER, &[key.marker()]))
}

/// The kind of key of a fake SubjectPublicKeyInfo from [`fake_spki`].
fn fake_spki_kind(spki: &[u8]) -> Option<SpkiKeyKind> {
    match spki {
        [TAG_SEQUENCE, 0x03, TAG_INTEGER, 0x01, 1] => Some(SpkiKeyKind::EcP256),
        [TAG_SEQUENCE, 0x03, TAG_INTEGER, 0x01, 2] => Some(SpkiKeyKind::Other),
        [TAG_SEQUENCE, 0x03, TAG_INTEGER, 0x01, 3] => Some(SpkiKeyKind::Rsa),
        _ => None,
    }
}

/// A minimal DER certificate: the TBSCertificate has the serial number, the
/// signature algorithm, the issuer, the validity, the subject and the SPKI, in
/// the order that the ASN.1 reader of `net_cert_s2` walks. Its fields are
/// empty, except the serial number.
fn fake_cert_der(spki: &[u8], serial: u8) -> Vec<u8> {
    let mut tbs = tlv(TAG_INTEGER, &[serial]);
    tbs.extend(tlv(TAG_SEQUENCE, &[])); // The signature algorithm.
    tbs.extend(tlv(TAG_SEQUENCE, &[])); // The issuer.
    tbs.extend(tlv(TAG_SEQUENCE, &[])); // The validity.
    tbs.extend(tlv(TAG_SEQUENCE, &[])); // The subject.
    tbs.extend_from_slice(spki);
    tlv(TAG_SEQUENCE, &tlv(TAG_SEQUENCE, &tbs))
}

/// A certificate buffer, the DER bytes.
#[derive(Debug)]
struct FakeBuffer(Vec<u8>);

impl CryptoBuffer for FakeBuffer {
    fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// A certificate that holds its DER bytes. Only the buffer is read by the
/// binding.
#[derive(Debug)]
struct FakeCert {
    buffer: Arc<dyn CryptoBuffer>,
    subject: CertPrincipal,
    issuer: CertPrincipal,
}

impl X509Certificate for FakeCert {
    fn serial_number(&self) -> &[u8] {
        &[]
    }
    fn subject(&self) -> &CertPrincipal {
        &self.subject
    }
    fn issuer(&self) -> &CertPrincipal {
        &self.issuer
    }
    fn valid_start(&self) -> Time {
        Time::UNIX_EPOCH
    }
    fn valid_expiry(&self) -> Time {
        Time::UNIX_EPOCH
    }
    fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
        None
    }
    fn set_valid_start_for_testing(&mut self, _time: Time) {}
    fn set_valid_expiry_for_testing(&mut self, _time: Time) {}
    fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
        &self.buffer
    }
    fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
        std::slice::from_ref(&self.buffer)
    }
    fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
        self.buffer.bytes() == other.cert_buffer().bytes()
    }
    fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
        self.equals_excluding_chain(other)
    }
    fn has_expired(&self) -> bool {
        false
    }
    fn verify_name_match(&self, _hostname: &str) -> bool {
        true
    }
}

/// `X509Certificate::CreateFromBuffer` for the minimal certificates of this
/// file. The leaf must have a SubjectPublicKeyInfo that can be found, which
/// rejects a truncated DER such as the base64 text `MIID`. The intermediates
/// are kept as they are.
struct FakeFactory;

impl X509CertFactory for FakeFactory {
    fn create_from_buffers(
        &self,
        leaf: &[u8],
        _intermediates: &[Vec<u8>],
    ) -> Option<Arc<dyn X509Certificate>> {
        extract_spki_from_der_cert(leaf)?;
        Some(Arc::new(FakeCert {
            buffer: Arc::new(FakeBuffer(leaf.to_vec())),
            subject: CertPrincipal::default(),
            issuer: CertPrincipal::default(),
        }))
    }
}

/// The public-key operations for the fake keys. The ES256 signature is
/// converted from the raw R and S to DER as `ConvertEcdsaRawSignatureToDer`
/// does, for a P-256 key.
///
/// The signature verifier is not in this file. The tests that reach it are not
/// ported, so `verify` panics if it is called.
struct FakeJwsCrypto;

impl JwsCrypto for FakeJwsCrypto {
    fn spki_key_kind(&self, spki: &[u8]) -> Option<SpkiKeyKind> {
        fake_spki_kind(spki)
    }

    fn ecdsa_p256_raw_to_der(&self, _spki: &[u8], raw_signature: &[u8]) -> Option<Vec<u8>> {
        // A P-256 raw signature is 32 bytes of R and 32 bytes of S.
        if raw_signature.len() != 64 {
            return None;
        }
        let (r, s) = raw_signature.split_at(32);
        let mut content = der_integer(r);
        content.extend(der_integer(s));
        Some(tlv(TAG_SEQUENCE, &content))
    }

    fn verify(
        &self,
        _kind: SignatureKind,
        _spki: &[u8],
        _message: &[u8],
        _signature: &[u8],
    ) -> bool {
        panic!("the signature verifier is not part of these tests")
    }
}

/// The DER INTEGER of an unsigned big-endian number, with the leading zero
/// bytes removed and a zero byte added when the high bit is set.
fn der_integer(unsigned: &[u8]) -> Vec<u8> {
    let first_nonzero = unsigned.iter().position(|&b| b != 0);
    let trimmed = match first_nonzero {
        Some(index) => &unsigned[index..],
        None => &[0u8][..],
    };
    let mut content = Vec::with_capacity(trimmed.len() + 1);
    if trimmed[0] & 0x80 != 0 {
        content.push(0);
    }
    content.extend_from_slice(trimmed);
    tlv(TAG_INTEGER, &content)
}

/// `TwoQwacCertBindingBuilder`. The header is built as the C++ builder builds
/// it, and the signature is 64 zero bytes.
struct TwoQwacCertBindingBuilder {
    sig_alg: JwsSigAlg,
    leaf_key: LeafKey,
    hash_alg: HashKind,
    bound_certs: Vec<Vec<u8>>,
    header_overrides: Dict,
}

impl TwoQwacCertBindingBuilder {
    fn new() -> Self {
        Self {
            sig_alg: JwsSigAlg::EcdsaP256Sha256,
            leaf_key: LeafKey::EcP256,
            hash_alg: HashKind::Sha256,
            // The C++ builder sets two bogus values.
            bound_certs: vec![b"one".to_vec(), b"two".to_vec()],
            header_overrides: Dict::new(),
        }
    }

    /// `SetJwsSigAlg`: sets the algorithm and makes the key for it.
    fn set_jws_sig_alg(&mut self, sig_alg: JwsSigAlg) {
        self.sig_alg = sig_alg;
        self.leaf_key = match sig_alg {
            JwsSigAlg::RsaPkcs1Sha256 | JwsSigAlg::RsaPssSha256 => LeafKey::Rsa,
            JwsSigAlg::EcdsaP256Sha256 => LeafKey::EcP256,
        };
    }

    /// Sets the leaf key to P-384, as the InvalidEcdsaCurve test does.
    fn set_leaf_key_p384(&mut self) {
        self.leaf_key = LeafKey::EcP384;
    }

    fn set_hash_alg(&mut self, hash_alg: HashKind) {
        self.hash_alg = hash_alg;
    }

    fn set_bound_certs(&mut self, bound_certs: Vec<Vec<u8>>) {
        self.bound_certs = bound_certs;
    }

    /// `SetHeaderOverrides`: replaces the overrides, which are merged into the
    /// header.
    fn set_header_overrides(&mut self, header_overrides: Dict) {
        self.header_overrides = header_overrides;
    }

    fn sig_alg_name(&self) -> &'static str {
        match self.sig_alg {
            JwsSigAlg::RsaPkcs1Sha256 => "RS256",
            JwsSigAlg::RsaPssSha256 => "PS256",
            JwsSigAlg::EcdsaP256Sha256 => "ES256",
        }
    }

    fn hash_alg_name(&self) -> &'static str {
        match self.hash_alg {
            HashKind::Sha256 => "S256",
            HashKind::Sha384 => "S384",
            HashKind::Sha512 => "S512",
        }
    }

    /// `GenerateX5cHeaderValue`: the leaf and the root, as standard base64.
    fn x5c_header_value(&self) -> Value {
        let leaf = fake_cert_der(&fake_spki(self.leaf_key), 1);
        let root = fake_cert_der(&fake_spki(LeafKey::Rsa), 2);
        Value::List(vec![
            Value::String(base64_encode(&leaf)),
            Value::String(base64_encode(&root)),
        ])
    }

    /// `GenerateSigDHeaderValue`: the digest of the base64url of each bound
    /// certificate.
    fn sig_d_header_value(&self) -> Dict {
        let mut hash_v = Vec::new();
        let mut pars = Vec::new();
        for bound_cert in &self.bound_certs {
            let encoded = base64url_encode(bound_cert, false);
            let mut digest = vec![0u8; digest_size_for_hash_kind(self.hash_alg)];
            hash_into(
                &ReferencePrimitives,
                self.hash_alg,
                encoded.as_bytes(),
                &mut digest,
            );
            hash_v.push(Value::String(base64url_encode(&digest, false)));
            pars.push(Value::String(String::new()));
        }
        let mut sig_d = Dict::new();
        sig_d.insert(
            "mId".to_owned(),
            Value::from("http://uri.etsi.org/19182/ObjectIdByURIHash"),
        );
        sig_d.insert("hashM".to_owned(), Value::from(self.hash_alg_name()));
        sig_d.insert("pars".to_owned(), Value::List(pars));
        sig_d.insert("hashV".to_owned(), Value::List(hash_v));
        sig_d
    }

    /// `GetHeader`: the base64url of the JSON header.
    fn get_header(&self) -> String {
        let mut header = Dict::new();
        header.insert("alg".to_owned(), Value::from(self.sig_alg_name()));
        header.insert("cty".to_owned(), Value::from("TLS-Certificate-Binding-v1"));
        header.insert("x5c".to_owned(), self.x5c_header_value());
        header.insert("sigD".to_owned(), Value::Dict(self.sig_d_header_value()));
        merge(&mut header, self.header_overrides.clone());
        base64url_encode(header_json(&header).as_bytes(), false)
    }

    /// `GetSignature`: the base64url of 64 zero bytes, which is not a
    /// signature.
    fn get_signature(&self) -> String {
        base64url_encode(&[0u8; 64], false)
    }

    /// `GetJWS`: the header, an empty payload and the signature.
    fn get_jws(&self) -> String {
        format!("{}..{}", self.get_header(), self.get_signature())
    }
}

/// The JSON of a header, with sorted keys, as the C++ builder writes it.
fn header_json(header: &Dict) -> String {
    Value::Dict(header.clone()).to_json()
}

/// `DictValue::Merge`: the entries of `source` replace those of `target`, and
/// dictionaries are merged into dictionaries recursively.
fn merge(target: &mut Dict, source: Dict) {
    for (key, value) in source {
        match value {
            Value::Dict(source_nested) if matches!(target.get(&key), Some(Value::Dict(_))) => {
                if let Some(Value::Dict(nested)) = target.get_mut(&key) {
                    merge(nested, source_nested);
                }
            }
            value => {
                target.insert(key, value);
            }
        }
    }
}

/// A list of strings.
fn strings(items: &[&str]) -> Value {
    Value::List(items.iter().map(|s| Value::from(*s)).collect())
}

/// A dictionary of one entry.
fn dict_with(key: &str, value: Value) -> Dict {
    let mut dict = Dict::new();
    dict.insert(key.to_owned(), value);
    dict
}

/// The parse error of `jws`, which must fail.
fn parse_error(jws: &str) -> String {
    TwoQwacCertBinding::parse(jws, &FakeFactory)
        .map(|_| ())
        .expect_err("parse fails")
}

#[test]
fn minimal_valid_binding() {
    // Build a header that has the minimally required set of parameters.
    let jws = TwoQwacCertBindingBuilder::new().get_jws();
    assert!(TwoQwacCertBinding::parse(&jws, &FakeFactory).is_ok());
}

#[test]
fn maximal_valid_binding() {
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    // Set all of the optional fields in the header.
    let mut overrides = Dict::new();
    let mut kid = Dict::new();
    kid.insert("random key".to_owned(), Value::from("random value"));
    kid.insert(
        "kids can have".to_owned(),
        Value::from("whatever they want"),
    );
    overrides.insert("kid".to_owned(), Value::Dict(kid));
    overrides.insert("x5t#S256".to_owned(), Value::from("base64urlhashA"));
    overrides.insert("iat".to_owned(), Value::Int(12345));
    overrides.insert("exp".to_owned(), Value::Double(67.89));
    overrides.insert("crit".to_owned(), strings(&["sigD"]));
    overrides.insert(
        "sigD".to_owned(),
        Value::Dict(dict_with(
            "ctys",
            strings(&["content-type1", "content-type2"]),
        )),
    );
    binding_builder.set_header_overrides(overrides);
    let jws = binding_builder.get_jws();

    assert!(TwoQwacCertBinding::parse(&jws, &FakeFactory).is_ok());
}

#[test]
fn rs256_valid_sig_alg() {
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    binding_builder.set_header_overrides(dict_with("alg", Value::from("RS256")));
    let jws = binding_builder.get_jws();
    let cert_binding = TwoQwacCertBinding::parse(&jws, &FakeFactory).expect("parse succeeds");
    assert_eq!(cert_binding.header().sig_alg, JwsSigAlg::RsaPkcs1Sha256);
}

#[test]
fn ps256_valid_sig_alg() {
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    binding_builder.set_header_overrides(dict_with("alg", Value::from("PS256")));
    let jws = binding_builder.get_jws();
    let cert_binding = TwoQwacCertBinding::parse(&jws, &FakeFactory).expect("parse succeeds");
    assert_eq!(cert_binding.header().sig_alg, JwsSigAlg::RsaPssSha256);
}

#[test]
fn invalid_sig_alg() {
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    binding_builder.set_header_overrides(dict_with("alg", Value::from("RSA1_5")));
    let jws = binding_builder.get_jws();
    assert!(!jws.is_empty());
    assert_eq!(parse_error(&jws), "header parsing error: unsupported alg");
}

// Test failure when the JWS header isn't a JSON object.
#[test]
fn jws_header_not_object() {
    let header = "[]";
    let jws = format!("{}..", base64url_encode(header.as_bytes(), false));
    assert_eq!(parse_error(&jws), "header parsing error: JSON not a dict");
}

// Test failure when the JWS header isn't JSON.
#[test]
fn jws_header_not_json() {
    let header = "AAA";
    let jws = format!("{}..", base64url_encode(header.as_bytes(), false));
    assert_eq!(
        parse_error(&jws),
        "header parsing error: JSON parsing error"
    );
}

// Test failure when the JWS header isn't valid base64url.
#[test]
fn jws_header_not_base64() {
    // The header is encoded as "A", which is too short to be base64url.
    assert_eq!(parse_error("A.."), "base64 decoding header error");
}

// Test failure when the JWS payload is non-empty.
#[test]
fn jws_payload_non_empty() {
    let header_b64 = TwoQwacCertBindingBuilder::new().get_header();
    // A JWS consisting of a valid header, a payload (base64url-encoded as
    // "AAAA") and an empty signature.
    let jws = format!("{header_b64}.AAAA.");
    assert_eq!(parse_error(&jws), "payload is non-empty");
}

// Test failure when the JWS signature is not valid base64url.
#[test]
fn jws_signature_not_base64() {
    let header_b64 = TwoQwacCertBindingBuilder::new().get_header();
    let jws = format!("{header_b64}..A");
    assert_eq!(parse_error(&jws), "base64 decoding signature error");
}

// Test failure when the JWS consists of 2 components instead of 3.
#[test]
fn jws_has_2_components() {
    let header_b64 = TwoQwacCertBindingBuilder::new().get_header();
    let jws = format!("{header_b64}.AAAA");
    assert!(TwoQwacCertBinding::parse(&jws, &FakeFactory).is_err());
    assert_eq!(parse_error(&jws), "wrong number of components");
}

// Test failure when the JWS consists of 4 components instead of 3.
#[test]
fn jws_has_4_components() {
    let header_b64 = TwoQwacCertBindingBuilder::new().get_header();
    let jws = format!("{header_b64}..AAAA.AAAA");
    assert_eq!(parse_error(&jws), "wrong number of components");
}

#[test]
fn invalid_fields() {
    let tests: Vec<(&str, Value, &str)> = vec![
        // "alg" expects a string.
        ("alg", Value::Int(1), "alg missing or not a string"),
        // "alg" expects a supported signature algorithm from the IANA
        // registry. "none" is in the registry but we will never support it.
        ("alg", Value::from("none"), "unsupported alg"),
        // "cty" expects a string.
        ("cty", Value::Int(1), "cty missing or not a string"),
        // "cty" expects a specific value for its string.
        (
            "cty",
            Value::from("TLS-Certificate-Binding-v2"),
            "unsupported cty",
        ),
        // "x5t#S256" expects a string. It is ignored if it is a string,
        // otherwise it hits the unexpected members failure case.
        ("x5t#S256", Value::Int(1), "header has unexpected members"),
        // "x5c" expects a list.
        (
            "x5c",
            Value::from("wrong type"),
            "x5c missing or not a list",
        ),
        // "x5c" expects strings in its list.
        (
            "x5c",
            Value::List(vec![Value::Int(1)]),
            "x5c element not a string",
        ),
        // "x5c" expects base64 strings in its list. Test with a base64url (but
        // not regular base64) string.
        ("x5c", strings(&["M-_A"]), "x5c element base64 decode error"),
        // "x5c" expects the base64 strings in its list to be valid X.509
        // certificates. This string is valid base64, but is a (very) truncated
        // X.509 certificate.
        ("x5c", strings(&["MIID"]), "x5c cert parsing error"),
        // "iat" expects an int (when used for 2-QWACs). A double is rejected.
        ("iat", Value::Double(1.0), "header has unexpected members"),
        // "exp" expects a numeric value. The "exp" is ignored if it is a
        // number, otherwise it hits the unexpected members failure case.
        (
            "exp",
            Value::from("wrong type"),
            "header has unexpected members",
        ),
        // "crit", if present, can only contain "sigD".
        (
            "crit",
            strings(&["sigD", "x5c"]),
            "crit contains non sigD element(s)",
        ),
        // "crit" expects a list.
        ("crit", Value::from("wrong type"), "crit not a list"),
        // "sigD" expects an object.
        ("sigD", Value::List(vec![]), "sigD missing or not a dict"),
        // The 2-QWAC TLS Certificate Binding JAdES profile only allows
        // specific fields in the JWS header, and "x5u" is not one of them.
        (
            "x5u",
            Value::from("X.509 URL"),
            "header has unexpected members",
        ),
    ];

    for (header_key, value, expected_error) in tests {
        let mut binding_builder = TwoQwacCertBindingBuilder::new();
        binding_builder.set_header_overrides(dict_with(header_key, value));
        let jws = binding_builder.get_jws();
        let error = TwoQwacCertBinding::parse(&jws, &FakeFactory)
            .map(|_| ())
            .expect_err(header_key);
        assert_eq!(
            error,
            format!("header parsing error: {expected_error}"),
            "{header_key}"
        );
    }
}

#[test]
fn sig_d_header_param() {
    // Each case changes the entries of the sigD of the builder, and says
    // whether the header is valid. The error is ignored when it is valid.
    type Entries = Vec<(&'static str, Value)>;
    let tests: Vec<(&str, Entries, bool, &str)> = vec![
        (
            "wrong mId",
            vec![(
                "mId",
                Value::from("http://uri.etsi.org/19182/ObjectIdByURI"),
            )],
            false,
            "sigD: invalid mId",
        ),
        (
            "wrong mId type",
            vec![("mId", Value::Int(1))],
            false,
            "sigD: mId missing or not a string",
        ),
        (
            "wrong pars type",
            vec![("pars", Value::Int(1))],
            false,
            "sigD: pars missing or not a list",
        ),
        (
            "SHA-256 supported",
            vec![("hashM", Value::from("S256"))],
            true,
            "",
        ),
        (
            "SHA-384 supported",
            vec![("hashM", Value::from("S384"))],
            true,
            "",
        ),
        (
            "SHA-512 supported",
            vec![("hashM", Value::from("S512"))],
            true,
            "",
        ),
        (
            "Other hashM values not supported",
            vec![("hashM", Value::from("SHA1"))],
            false,
            "sigD: unsupported hashM",
        ),
        (
            "wrong hashM type",
            vec![("hashM", Value::Int(1))],
            false,
            "sigD: hashM missing or not a string",
        ),
        (
            // "pars" and "hashV" must have the same length.
            "wrong type in pars list",
            vec![
                ("pars", Value::List(vec![Value::Int(1)])),
                ("hashV", strings(&["fakehash"])),
            ],
            false,
            "sigD: pars element not a string",
        ),
        (
            // hashV list elements are base64url encoded with no padding.
            "disallowed base64 padding in hashV",
            vec![
                ("pars", strings(&["URL"])),
                ("hashV", strings(&["fakehashAA=="])),
            ],
            false,
            "sigD: hashV element base64 decode error",
        ),
        (
            // A base64url input (with no padding) is malformed if its length
            // mod 4 is 1.
            "bad base64url encoding in hashV",
            vec![
                ("pars", strings(&["URL"])),
                ("hashV", strings(&["fakehash1"])),
            ],
            false,
            "sigD: hashV element base64 decode error",
        ),
        (
            "wrong type in hashV list",
            vec![
                ("pars", strings(&["URL"])),
                ("hashV", Value::List(vec![Value::Int(1)])),
            ],
            false,
            "sigD: hashV element not a string",
        ),
        (
            "wrong hashV type",
            vec![("hashV", Value::Int(1))],
            false,
            "sigD: hashV missing or not a list",
        ),
        (
            // "ctys" must have the same length as "pars" and "hashV".
            "correct ctys type",
            vec![
                ("pars", strings(&["URL"])),
                ("hashV", strings(&["fakehash"])),
                ("ctys", strings(&["content type"])),
            ],
            true,
            "",
        ),
        (
            "wrong ctys type",
            vec![("ctys", Value::from("wrong type"))],
            false,
            "sigD: ctys not a list",
        ),
        (
            "wrong type inside ctys list",
            vec![
                ("pars", strings(&["URL"])),
                ("hashV", strings(&["fakehash"])),
                ("ctys", Value::List(vec![Value::Int(1)])),
            ],
            false,
            "sigD: ctys element not a string",
        ),
        (
            "pars length mismatch",
            vec![
                ("pars", strings(&["URL", "URL 2"])),
                ("hashV", strings(&["fakehash"])),
                ("ctys", strings(&["content type"])),
            ],
            false,
            "sigD: hashV count doesn't match pars count",
        ),
        (
            "hashV length mismatch",
            vec![
                ("pars", strings(&["URL"])),
                ("hashV", strings(&["fakehash", "hashfake"])),
                ("ctys", strings(&["content type"])),
            ],
            false,
            "sigD: hashV count doesn't match pars count",
        ),
        (
            "ctys length mismatch",
            vec![
                ("pars", strings(&["URL"])),
                ("hashV", strings(&["fakehash"])),
                ("ctys", strings(&["content type", "content type"])),
            ],
            false,
            "sigD: ctys count doesn't match pars count",
        ),
        (
            "unknown member in sigD",
            vec![("spURI", Value::from("URL"))],
            false,
            "sigD has unexpected members",
        ),
    ];

    for (name, entries, valid, expected_error) in tests {
        let mut sig_d = Dict::new();
        for (key, value) in entries {
            sig_d.insert(key.to_owned(), value);
        }
        let mut binding_builder = TwoQwacCertBindingBuilder::new();
        binding_builder.set_header_overrides(dict_with("sigD", Value::Dict(sig_d)));
        let jws = binding_builder.get_jws();
        let result = TwoQwacCertBinding::parse(&jws, &FakeFactory);
        assert_eq!(result.is_ok(), valid, "{name}");
        if let Err(error) = result {
            assert_eq!(
                error,
                format!("header parsing error: {expected_error}"),
                "{name}"
            );
        }
    }
}

#[test]
fn der_encoded_signature_rejected_for_es256() {
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    binding_builder.set_jws_sig_alg(JwsSigAlg::EcdsaP256Sha256);

    let raw_sig = base64url_decode(
        &binding_builder.get_signature(),
        Base64UrlDecodePolicy::DisallowPadding,
    );
    let raw_sig = raw_sig.expect("the signature decodes");
    assert_eq!(raw_sig.len(), 64);

    let der_sig = FakeJwsCrypto
        .ecdsa_p256_raw_to_der(&fake_spki(LeafKey::EcP256), &raw_sig)
        .expect("the raw signature converts");

    let jws = format!(
        "{}..{}",
        binding_builder.get_header(),
        base64url_encode(&der_sig, false)
    );

    let cert_binding = TwoQwacCertBinding::parse(&jws, &FakeFactory).expect("parse succeeds");
    assert_eq!(cert_binding.header().sig_alg, JwsSigAlg::EcdsaP256Sha256);
    assert!(!cert_binding.verify_signature(&FakeJwsCrypto));
}

#[test]
fn invalid_ecdsa_curve() {
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    // Set "ES256" as the JWS signature algorithm.
    binding_builder.set_jws_sig_alg(JwsSigAlg::EcdsaP256Sha256);
    // Set the leaf cert to use a P-384 key.
    binding_builder.set_leaf_key_p384();

    let jws = binding_builder.get_jws();

    let cert_binding = TwoQwacCertBinding::parse(&jws, &FakeFactory).expect("parse succeeds");
    assert_eq!(cert_binding.header().sig_alg, JwsSigAlg::EcdsaP256Sha256);
    // Since the key uses the wrong curve, the signature verification fails.
    assert!(!cert_binding.verify_signature(&FakeJwsCrypto));
}

#[test]
fn bound_cert_present() {
    let bound_cert = fake_cert_der(&fake_spki(LeafKey::Rsa), 3);
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    binding_builder.set_bound_certs(vec![bound_cert.clone()]);
    let jws = binding_builder.get_jws();
    let cert_binding = TwoQwacCertBinding::parse(&jws, &FakeFactory).expect("parse succeeds");

    assert!(cert_binding.binds_tls_cert(&ReferencePrimitives, &bound_cert));
}

#[test]
fn multiple_bound_certs() {
    let bound_cert1 = fake_cert_der(&fake_spki(LeafKey::Rsa), 3);
    let bound_cert2 = fake_cert_der(&fake_spki(LeafKey::EcP256), 4);
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    binding_builder.set_bound_certs(vec![bound_cert1.clone(), bound_cert2.clone()]);
    let jws = binding_builder.get_jws();
    let cert_binding = TwoQwacCertBinding::parse(&jws, &FakeFactory).expect("parse succeeds");

    assert!(cert_binding.binds_tls_cert(&ReferencePrimitives, &bound_cert1));
    assert!(cert_binding.binds_tls_cert(&ReferencePrimitives, &bound_cert2));
}

#[test]
fn unbound_cert_not_found() {
    let bound_cert = fake_cert_der(&fake_spki(LeafKey::Rsa), 3);
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    binding_builder.set_bound_certs(vec![bound_cert]);
    let jws = binding_builder.get_jws();
    let cert_binding = TwoQwacCertBinding::parse(&jws, &FakeFactory).expect("parse succeeds");

    let unbound_cert = fake_cert_der(&fake_spki(LeafKey::Rsa), 5);
    assert!(!cert_binding.binds_tls_cert(&ReferencePrimitives, &unbound_cert));
}

#[test]
fn bound_cert_present_sha384() {
    let bound_cert = fake_cert_der(&fake_spki(LeafKey::Rsa), 3);
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    binding_builder.set_bound_certs(vec![bound_cert.clone()]);
    binding_builder.set_hash_alg(HashKind::Sha384);
    let jws = binding_builder.get_jws();
    let cert_binding = TwoQwacCertBinding::parse(&jws, &FakeFactory).expect("parse succeeds");

    assert!(cert_binding.binds_tls_cert(&ReferencePrimitives, &bound_cert));
}

#[test]
fn bound_cert_present_sha512() {
    let bound_cert = fake_cert_der(&fake_spki(LeafKey::Rsa), 3);
    let mut binding_builder = TwoQwacCertBindingBuilder::new();
    binding_builder.set_bound_certs(vec![bound_cert.clone()]);
    binding_builder.set_hash_alg(HashKind::Sha512);
    let jws = binding_builder.get_jws();
    let cert_binding = TwoQwacCertBinding::parse(&jws, &FakeFactory).expect("parse succeeds");

    assert!(cert_binding.binds_tls_cert(&ReferencePrimitives, &bound_cert));
}
