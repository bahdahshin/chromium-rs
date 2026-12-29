// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/enclave/attestation.{h,cc}`: validates the AMD SEV-SNP
//! attestation of an enclave and returns the firmware versions of the CPU.
//!
//! The attestation is checked top-down, as in the C++: the VCEK certificate,
//! the attestation report, the DICE chain of COSE Web Tokens, the leaf key and
//! the handshake signature.
//!
//! The caller supplies the things that BoringSSL does in C++:
//!
//! - the hashes, through [`Primitives`];
//! - the key parsing and point checks, through [`KeyLibrary`] (`EVP_PKEY` and
//!   `EC_KEY`), where a key is `KeyLibrary::Key`;
//! - the ECDSA and RSA-PSS verifications, through [`AttestationSignatures`].
//!
//! The DER and ASN.1 integer rules are ported here, from the C++ calls
//! `CBS_get_asn1_uint64`, `ECDSA_SIG_parse` and `der::Parser`.

use chromium_proto::device::fido::enclave::proto::evidence::{Evidence, TeePlatform};
use chromium_proto::wire::Message;
use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use components_cbor_s1::values::{MapValue, Value};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s1::hash::{hash, HashKind};
use crypto_s1::primitives::Primitives;
use crypto_s2::keypair::{supported_evp_algorithms, Curve, KeyId, KeyLibrary};
use device_fido_s1::fido_constants::CoseAlgorithmIdentifier;
use device_fido_s2::enclave_attestation_report::{
    AttestationReport, AttestationReportData, EcdsaSignature, GuestPolicy, TcbVersion,
    REPORT_DATA_SIZE,
};
use device_fido_s4::public_key::PublicKey;
use net_cert_s2::asn1_util::{extract_extension_from_der_cert, extract_spki_from_der_cert, Der};

/// The result of a successful attestation validation. This contains firmware
/// versions of the CPU that's running the enclave.
/// See
/// https://www.amd.com/content/dam/amd/en/documents/epyc-technical-docs/specifications/56860.pdf
/// (esp table three) for more details on these values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttestationResult {
    /// The current security version number (SVN) of the secure processor (PSP)
    /// bootloader.
    pub boot_loader: u8,
    /// The current SVN of the PSP operating system.
    pub tee: u8,
    /// The current SVN of the SNP firmware.
    pub snp: u8,
    /// The lowest current patch level of all the CPU cores.
    pub microcode: u8,
}

/// The result of one signature check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureOutcome {
    /// The signature is valid.
    Valid,
    /// The signature does not match the key and the message.
    Invalid,
    /// The check could not be made, as `ECDSA_do_verify` returns a negative
    /// value, or the key cannot be used with the padding.
    Error,
}

/// The signature checks of the attestation, which BoringSSL makes in C++.
/// `K` is the key of the [`KeyLibrary`] that parsed the keys.
pub trait AttestationSignatures<K> {
    /// `ECDSA_do_verify` of the P-256 or P-384 key `key` over `digest`. `r` and
    /// `s` are big-endian integers. A value outside `[1, n - 1]` is
    /// [`SignatureOutcome::Invalid`].
    fn ecdsa_verify(&self, key: &K, digest: &[u8], r: &[u8], s: &[u8]) -> SignatureOutcome;

    /// `EVP_DigestVerify` with SHA-384 and `RSA_PKCS1_PSS_PADDING` of the RSA
    /// key `key` over `message`.
    fn rsa_pss_sha384_verify(&self, key: &K, message: &[u8], signature: &[u8]) -> SignatureOutcome;
}

type Result<T> = std::result::Result<T, &'static str>;

/// `kMilanSPKI`: the first certificate from the download at
/// https://kdsintf.amd.com/vcek/v1/Milan/cert_chain, run through
/// `net::asn1::ExtractSPKIFromDERCert`. This serves as the root of trust.
const MILAN_SPKI: &[u8] = &[
    0x30, 0x82, 0x02, 0x22, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01,
    0x01, 0x05, 0x00, 0x03, 0x82, 0x02, 0x0f, 0x00, 0x30, 0x82, 0x02, 0x0a, 0x02, 0x82, 0x02, 0x01,
    0x00, 0x9d, 0x4d, 0x9d, 0xae, 0xb3, 0x53, 0x7d, 0xb8, 0x4d, 0x40, 0x89, 0x65, 0x7f, 0xe5, 0xb6,
    0xcb, 0xe4, 0x4e, 0x09, 0xb4, 0xb3, 0x21, 0xdd, 0x5a, 0x29, 0x97, 0xed, 0xd9, 0x3f, 0x73, 0x8d,
    0x94, 0x0e, 0xce, 0x31, 0x9c, 0x72, 0x5d, 0x7b, 0x8b, 0x59, 0x88, 0x29, 0x69, 0x7b, 0x35, 0x37,
    0x01, 0xd1, 0x56, 0x17, 0xb7, 0x72, 0x71, 0x65, 0x2c, 0xce, 0x66, 0x3b, 0x23, 0x2c, 0xd5, 0x40,
    0x10, 0xdd, 0x8c, 0x1a, 0x3f, 0x53, 0x89, 0xe7, 0x4b, 0xf9, 0x07, 0xb0, 0x29, 0x95, 0xf4, 0x26,
    0x64, 0x04, 0xb9, 0x88, 0xe6, 0xf9, 0x62, 0xa4, 0xb0, 0xbb, 0x71, 0x81, 0xd2, 0xe9, 0xf4, 0x4e,
    0xc4, 0x64, 0xdc, 0x0d, 0x0e, 0xa5, 0x75, 0xaf, 0x4a, 0x91, 0x3f, 0x9b, 0x41, 0xf0, 0xe5, 0xa4,
    0xc9, 0x06, 0xc8, 0x74, 0xb7, 0xae, 0xe1, 0xa0, 0xb3, 0xee, 0x3f, 0xd2, 0x97, 0x51, 0x64, 0x07,
    0x2b, 0x5e, 0xbf, 0xdb, 0x1b, 0x14, 0x6c, 0xed, 0xed, 0xcc, 0x27, 0x8f, 0x38, 0xbd, 0x9b, 0xb9,
    0xe8, 0xaa, 0xc9, 0x3e, 0xb9, 0x15, 0x41, 0xa7, 0x7f, 0x88, 0x9f, 0x7e, 0x50, 0x3d, 0xd7, 0x23,
    0xf1, 0x87, 0xe5, 0x12, 0x69, 0xc7, 0x04, 0xdb, 0xee, 0x50, 0x32, 0x61, 0x2c, 0x22, 0x4c, 0x5b,
    0xc2, 0x8e, 0x8c, 0xfe, 0xbe, 0xf8, 0xf8, 0x5b, 0xb3, 0x78, 0x82, 0x8a, 0xd2, 0x5c, 0x00, 0xd1,
    0x2d, 0x5b, 0x8a, 0x93, 0x34, 0x5a, 0x0a, 0x5b, 0x70, 0x87, 0x95, 0xb7, 0x12, 0x0a, 0x34, 0xcc,
    0xf0, 0xab, 0x0d, 0x6d, 0x4c, 0x77, 0x03, 0xc7, 0xa4, 0xe4, 0x45, 0x4b, 0x8d, 0x95, 0x87, 0xd6,
    0x9b, 0x7d, 0x13, 0x74, 0xdf, 0xa5, 0x1e, 0x97, 0xc9, 0xf4, 0x0a, 0x9d, 0x8e, 0xa4, 0x97, 0x96,
    0x84, 0x20, 0xfc, 0x1d, 0x5b, 0x77, 0x85, 0x61, 0xaa, 0x82, 0x14, 0xfa, 0xc8, 0xa3, 0xda, 0x50,
    0x4f, 0xa5, 0xae, 0x0d, 0x23, 0xf8, 0x24, 0x26, 0x09, 0x6d, 0x99, 0xde, 0x28, 0xa2, 0x1b, 0x66,
    0x3c, 0xd7, 0x90, 0x9b, 0x77, 0x35, 0x01, 0xb7, 0xd8, 0x4b, 0xa4, 0x60, 0x89, 0x81, 0x6f, 0xd4,
    0x82, 0x92, 0x6f, 0x7e, 0x7d, 0x2e, 0x4b, 0x64, 0x58, 0x3d, 0xa2, 0x3c, 0xee, 0x6c, 0xc5, 0xf7,
    0xf8, 0xd9, 0x01, 0xa1, 0x25, 0xc8, 0xec, 0xe3, 0xef, 0x9c, 0x73, 0x31, 0x8e, 0xea, 0x7d, 0x9b,
    0x0e, 0x6c, 0x7b, 0xa4, 0x14, 0x57, 0xb1, 0xaa, 0xa4, 0x20, 0x36, 0x4c, 0xdc, 0xa9, 0xa2, 0x59,
    0xae, 0x43, 0xe7, 0x00, 0x6b, 0x15, 0x7b, 0x26, 0xa1, 0xc4, 0xf1, 0xd9, 0x7d, 0xa5, 0x67, 0xfe,
    0x63, 0x76, 0xab, 0x6f, 0xef, 0x62, 0x88, 0x50, 0xb0, 0x16, 0xde, 0x25, 0x02, 0x52, 0x70, 0xe4,
    0x3d, 0x02, 0x4d, 0x14, 0xc2, 0xd5, 0x8e, 0x58, 0x58, 0x50, 0xc1, 0x0a, 0xb0, 0x3f, 0xbc, 0x69,
    0xe6, 0x4e, 0x7a, 0x86, 0xf0, 0x2f, 0xa3, 0x8d, 0x40, 0x12, 0xed, 0xc8, 0xe3, 0x47, 0xca, 0xb8,
    0x38, 0xf8, 0x72, 0x0e, 0x62, 0x51, 0x3e, 0x76, 0x82, 0xfd, 0x91, 0xb9, 0xb8, 0xfd, 0x0a, 0xd3,
    0x3e, 0x86, 0xa0, 0xef, 0xf7, 0xb9, 0xe9, 0xfd, 0xc2, 0xab, 0x21, 0x0a, 0xe1, 0xde, 0x80, 0xb4,
    0xe9, 0x39, 0xe1, 0xc4, 0x25, 0x12, 0xab, 0x40, 0x5a, 0xf8, 0x3d, 0x52, 0x30, 0x54, 0xe0, 0x74,
    0xf9, 0xe6, 0xce, 0xe4, 0x58, 0x28, 0xc8, 0xec, 0x38, 0xde, 0x7c, 0x85, 0x0f, 0x95, 0x0a, 0x04,
    0x3c, 0x44, 0x07, 0x80, 0x4a, 0xa3, 0xfd, 0x2e, 0x02, 0x22, 0x87, 0x2d, 0x1b, 0xef, 0x80, 0xb6,
    0xce, 0x45, 0xb5, 0x3c, 0x28, 0x04, 0x48, 0xb3, 0x51, 0x28, 0xa8, 0x48, 0xe6, 0x17, 0xc5, 0x2d,
    0xae, 0x64, 0x16, 0x57, 0x68, 0x54, 0x8f, 0x0c, 0xea, 0xc2, 0xf1, 0xc5, 0x7a, 0x2f, 0x2b, 0x3f,
    0x13, 0x02, 0x03, 0x01, 0x00, 0x01,
];

/// The size of `AttestationReport` in the AMD layout, in bytes.
const ATTESTATION_REPORT_SIZE: usize = 1184;
/// `sizeof(attestation_report.data)`: the signed part of the report.
const ATTESTATION_REPORT_DATA_SIZE: usize = 0x2a0;

/// The COSE algorithm of the keys that the attestation uses: ES256.
const ES256: i32 = CoseAlgorithmIdentifier::Es256 as i32;

/// The map key of the subject public key in the body of a COSE Web Token.
const CWT_SUBJECT_PUBLIC_KEY_KEY: i64 = -4670552;

/// Verifies `signature` over `message` (the SHA-256 digest) by `key`, where
/// `r` and `s` are big-endian. `VerifySignatureFromEC_KEY`.
fn verify_signature_from_ec_key<K>(
    primitives: &dyn Primitives,
    signatures: &dyn AttestationSignatures<K>,
    key: &K,
    message: &[u8],
    r: &[u8],
    s: &[u8],
) -> Result<()> {
    let digest = hash(primitives, HashKind::Sha256, message);
    match signatures.ecdsa_verify(key, &digest, r, s) {
        SignatureOutcome::Valid => Ok(()),
        SignatureOutcome::Error => Err("Error occurred during ECDSA signature verification"),
        SignatureOutcome::Invalid => Err("signature invalid"),
    }
}

/// `VerifyConcatSignatureFromEC_KEY`: `signature` is the 64-byte concatenation
/// of the r and s values.
fn verify_concat_signature_from_ec_key<K>(
    primitives: &dyn Primitives,
    signatures: &dyn AttestationSignatures<K>,
    message: &[u8],
    signature: &[u8],
    key: &K,
) -> Result<()> {
    const P256_FIELD_ELEMENT_BYTES: usize = 32;
    if signature.len() != P256_FIELD_ELEMENT_BYTES * 2 {
        return Err("Invalid signature length; expected 64 bytes");
    }
    let (r, s) = signature
        .split_at_checked(P256_FIELD_ELEMENT_BYTES)
        .ok_or("Invalid signature length; expected 64 bytes")?;
    verify_signature_from_ec_key(primitives, signatures, key, message, r, s)
}

/// Reads one DER INTEGER as `ECDSA_SIG_parse` reads its integers, as far as the
/// author knows BoringSSL: it must be non-negative and minimally encoded. The
/// BoringSSL source is not in the tree, so this is not compared with it. Returns
/// the contents of the INTEGER.
fn read_asn1_bignum<'a>(der: &mut Der<'a>) -> Option<&'a [u8]> {
    let value = der.read_tag(0x02)?;
    let (&first, rest) = value.split_first()?;
    if first & 0x80 != 0 {
        return None;
    }
    // A leading zero is only allowed where the next byte has its high bit set.
    if first == 0 && rest.first().is_some_and(|&next| next & 0x80 == 0) {
        return None;
    }
    Some(value)
}

/// `ECDSA_SIG_parse` on the whole of `signature`, then the check that nothing
/// follows it. Returns the r and s values, big-endian.
fn parse_der_ecdsa_signature(signature: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut top = Der::new(signature);
    let mut sequence = top.read_sequence()?;
    if top.has_more() {
        return None;
    }
    let r = read_asn1_bignum(&mut sequence)?;
    let s = read_asn1_bignum(&mut sequence)?;
    if sequence.has_more() {
        return None;
    }
    Some((r, s))
}

/// `VerifyDERSignatureFromEC_KEY`: `signature` is an ASN.1 ECDSA signature.
fn verify_der_signature_from_ec_key<K>(
    primitives: &dyn Primitives,
    signatures: &dyn AttestationSignatures<K>,
    message: &[u8],
    signature: &[u8],
    key: &K,
) -> Result<()> {
    let (r, s) = parse_der_ecdsa_signature(signature).ok_or("failed to parse ECDSA signature")?;
    verify_signature_from_ec_key(primitives, signatures, key, message, r, s)
}

/// `VerifyHandshakeHash`: `signature` is an ASN.1 ECDSA signature of
/// `"Handshake signature"` followed by `handshake_hash`.
fn verify_handshake_hash<K>(
    primitives: &dyn Primitives,
    signatures: &dyn AttestationSignatures<K>,
    handshake_hash: &[u8],
    signature: &[u8],
    key: &K,
) -> Result<()> {
    // The terminating NUL of the prefix is deliberately included.
    const PREFIX: &[u8] = b"Handshake signature\0";
    let mut message = PREFIX.to_vec();
    message.extend_from_slice(handshake_hash);
    verify_der_signature_from_ec_key(primitives, signatures, &message, signature, key)
}

/// `EC_KEYFromX962`: parses a P-256 point in X9.62 form. Both the
/// uncompressed and the compressed forms are accepted, as `EC_POINT_oct2point`
/// accepts them.
///
/// Difference: if `EC_POINT_oct2point` accepts the one-byte point-at-infinity
/// encoding `0x00` (the BoringSSL source is not in the tree, so this is not
/// verified), the C++ fails later, at a signature check. The [`KeyLibrary`]
/// trait has no constructor for the point at infinity, so this function
/// rejects `0x00` here with `Failed to parse public key`. See the "Differences
/// from the C++" section of the crate documentation.
fn ec_key_from_x962<L: KeyLibrary>(lib: &L, public_key: &[u8]) -> Result<L::Key> {
    let key = match public_key.first() {
        Some(0x04) => lib.ec_uncompressed_point_from_bytes(Curve::P256, public_key),
        Some(0x02) | Some(0x03) => lib.ec_compressed_point_from_bytes(Curve::P256, public_key),
        _ => None,
    };
    key.ok_or("Failed to parse public key")
}

/// `EC_KEYFromCOSE`: parses a P-256 key from a COSE public key.
///
/// The C++ checks the key type and curve with `CHECK`. A key that fails them
/// is returned as the error `failed to parse COSE key` here.
fn ec_key_from_cose<L: KeyLibrary>(lib: &L, cose_bytes: &[u8]) -> Result<L::Key> {
    let cose_val = Reader::read(cose_bytes, None, CBOR_MAX_DEPTH)
        .filter(Value::is_map)
        .ok_or("failed to parse COSE structure")?;
    let pubkey = PublicKey::from_cose_key(lib, ES256, cose_bytes, cose_val.get_map())
        .ok_or("failed to parse COSE key")?;
    let der = pubkey.der_bytes.ok_or("failed to parse COSE key")?;

    // If `ExtractFromCOSEKey` was happy with the key then none of the following
    // should fail.
    let public_key = lib
        .subject_public_key_info_from_bytes(&der, supported_evp_algorithms())
        .ok_or("failed to parse COSE key")?;
    if lib.key_id(&public_key) != KeyId::Ec || lib.ec_curve(&public_key) != Some(Curve::P256) {
        return Err("failed to parse COSE key");
    }
    Ok(public_key)
}

/// `ProcessCWT`: parses `cbor_bytes` as a COSE Web Token. Checks that it is
/// issued by `issuer_public_key` and returns the enclosed public key.
fn process_cwt<L: KeyLibrary, S: AttestationSignatures<L::Key>>(
    primitives: &dyn Primitives,
    lib: &L,
    signatures: &S,
    cbor_bytes: &[u8],
    issuer_public_key: &L::Key,
) -> Result<L::Key> {
    let cwt_value =
        Reader::read(cbor_bytes, None, CBOR_MAX_DEPTH).ok_or("top-level parse failed")?;
    if !cwt_value.is_array() {
        return Err("top-level is not an array");
    }
    let top_level = cwt_value.get_array();
    if top_level.len() != 4 {
        return Err("top-level has incorrect length");
    }
    let (Some(protected_headers_bytes), Some(body), Some(signature)) =
        (top_level.first(), top_level.get(2), top_level.get(3))
    else {
        return Err("top-level has incorrect length");
    };
    if !protected_headers_bytes.is_bytestring()
        || !body.is_bytestring()
        || !signature.is_bytestring()
    {
        return Err("CWT fields are not bytestrings");
    }

    let protected_headers = Reader::read(
        protected_headers_bytes.get_bytestring(),
        None,
        CBOR_MAX_DEPTH,
    )
    .ok_or("failed to parse protected headers")?;
    if !protected_headers.is_map() {
        return Err("protected headers is not a map");
    }
    let protected_headers_map = protected_headers.get_map();
    let algorithm = protected_headers_map
        .get(&Value::Integer(1))
        .ok_or("no key 1 in protected headers")?;
    if !algorithm.is_integer() {
        return Err("protected headers key 1 is not an int");
    }
    if algorithm.get_integer() != i64::from(ES256) {
        return Err("incorrect algorithm in protected headers");
    }

    // Build signed message.
    // See https://www.rfc-editor.org/rfc/rfc8152#section-4.4
    let signed_array = Value::Array(vec![
        Value::String("Signature1".to_owned()),
        Value::ByteString(protected_headers_bytes.get_bytestring().to_vec()),
        Value::ByteString(Vec::new()),
        body.clone(),
    ]);
    let signed_message = signed_array
        .visit(|view| Writer::write(view, DEFAULT_MAX_NESTING_DEPTH))
        .ok_or("failed to serialize signed message")?;

    // Validate signature over the CWT.
    verify_concat_signature_from_ec_key(
        primitives,
        signatures,
        &signed_message,
        signature.get_bytestring(),
        issuer_public_key,
    )?;

    // Get next public key from the body.
    let body_value =
        Reader::read(body.get_bytestring(), None, CBOR_MAX_DEPTH).ok_or("body parse failed")?;
    if !body_value.is_map() {
        return Err("body is not a map");
    }
    let subject_key = body_value
        .get_map()
        .get(&Value::Integer(CWT_SUBJECT_PUBLIC_KEY_KEY))
        .ok_or("no subject public key in body")?;
    if !subject_key.is_bytestring() {
        return Err("subject public key in body is not a bytestring");
    }

    ec_key_from_cose(lib, subject_key.get_bytestring())
}

/// `CheckLeafPublicKey`: `leaf_signature` is the signature of
/// `"Leaf dice signature"` followed by `leaf_public_key_bytes`.
fn check_leaf_public_key<K>(
    primitives: &dyn Primitives,
    signatures: &dyn AttestationSignatures<K>,
    leaf_public_key_bytes: &[u8],
    leaf_signature: &[u8],
    application_signing_key: &K,
) -> Result<()> {
    // The terminating NUL of the context is deliberately included.
    const CONTEXT: &[u8] = b"Leaf dice signature\0";
    let mut leaf_public_key_signed = CONTEXT.to_vec();
    leaf_public_key_signed.extend_from_slice(leaf_public_key_bytes);
    verify_concat_signature_from_ec_key(
        primitives,
        signatures,
        &leaf_public_key_signed,
        leaf_signature,
        application_signing_key,
    )
}

/// `ConvertDottedOidToContentBytes`: the DER content bytes of a dotted OID,
/// without the tag and the length. `OBJ_txt2obj` with no names.
fn convert_dotted_oid_to_content_bytes(dotted_oid: &str) -> Option<Vec<u8>> {
    let arcs = dotted_oid
        .split('.')
        .map(|arc| arc.parse::<u64>().ok())
        .collect::<Option<Vec<u64>>>()?;
    let (&first, rest) = arcs.split_first()?;
    let (&second, rest) = rest.split_first()?;
    if first > 2 || (first < 2 && second >= 40) {
        return None;
    }
    let mut content = Vec::new();
    push_base128(&mut content, first.checked_mul(40)?.checked_add(second)?);
    for &arc in rest {
        push_base128(&mut content, arc);
    }
    Some(content)
}

/// Appends `value` in base 128, most significant group first, with the high
/// bit set on every byte but the last.
fn push_base128(out: &mut Vec<u8>, value: u64) {
    let mut groups = Vec::new();
    let mut remaining = value;
    loop {
        groups.push((remaining & 0x7f) as u8);
        remaining >>= 7;
        if remaining == 0 {
            break;
        }
    }
    for (index, group) in groups.iter().enumerate().rev() {
        let continuation = if index > 0 { 0x80 } else { 0 };
        out.push(group | continuation);
    }
}

/// `ParseAsn1Integer`: a DER INTEGER with the whole of `data`, as
/// `CBS_get_asn1_uint64`. Negative values, non-minimal encodings and values
/// over 64 bits are rejected.
fn parse_asn1_integer(data: &[u8]) -> Option<u64> {
    let mut cbs = Der::new(data);
    let value = cbs.read_tag(0x02)?;
    if cbs.has_more() {
        return None;
    }
    let (&first, rest) = value.split_first()?;
    if first & 0x80 != 0 {
        return None;
    }
    if first == 0 && rest.first().is_some_and(|&next| next & 0x80 == 0) {
        return None;
    }
    // A leading zero that makes the value fit is dropped.
    let digits = if first == 0 { rest } else { value };
    if digits.len() > 8 {
        return None;
    }
    Some(
        digits
            .iter()
            .fold(0u64, |acc, &byte| (acc << 8) | u64::from(byte)),
    )
}

/// `VCEKCertificateExtensions`: the values of the VCEK certificate.
#[derive(Debug, PartialEq, Eq)]
struct VcekCertificateExtensions {
    bootloader: u64,
    tee: u64,
    snp: u64,
    microcode: u64,
    hardware_id: Vec<u8>,
}

/// The contents of the extension `der_oid` of `cert`, which must be present.
fn extract_extension<'a>(cert: &'a [u8], der_oid: &[u8]) -> Result<&'a [u8]> {
    let extension = extract_extension_from_der_cert(cert, der_oid)
        .ok_or("failed to extract required certificate extension")?;
    if !extension.present {
        return Err("required certificate extension missing");
    }
    Ok(extension.contents)
}

/// `ExtractVCEKCertificateExtensions`.
fn extract_vcek_certificate_extensions(cert: &[u8]) -> Result<VcekCertificateExtensions> {
    const BL_SPL_STR: &str = "1.3.6.1.4.1.3704.1.3.1";
    const TEE_SPL_STR: &str = "1.3.6.1.4.1.3704.1.3.2";
    const SNP_SPL_STR: &str = "1.3.6.1.4.1.3704.1.3.3";
    const UCODE_SPL_STR: &str = "1.3.6.1.4.1.3704.1.3.8";
    const HW_ID_STR: &str = "1.3.6.1.4.1.3704.1.4";

    let oid = |dotted: &str| {
        convert_dotted_oid_to_content_bytes(dotted).ok_or("failed to encode extension OID")
    };
    let bl_spl_der = oid(BL_SPL_STR)?;
    let tee_spl_der = oid(TEE_SPL_STR)?;
    let snp_spl_der = oid(SNP_SPL_STR)?;
    let ucode_spl_der = oid(UCODE_SPL_STR)?;
    let hw_id_der = oid(HW_ID_STR)?;

    let bl_contents = extract_extension(cert, &bl_spl_der)?;
    let tee_contents = extract_extension(cert, &tee_spl_der)?;
    let snp_contents = extract_extension(cert, &snp_spl_der)?;
    let ucode_contents = extract_extension(cert, &ucode_spl_der)?;
    let hwid_contents = extract_extension(cert, &hw_id_der)?;

    let bootloader = parse_asn1_integer(bl_contents);
    let tee = parse_asn1_integer(tee_contents);
    let snp = parse_asn1_integer(snp_contents);
    let microcode = parse_asn1_integer(ucode_contents);
    let (Some(bootloader), Some(tee), Some(snp), Some(microcode)) =
        (bootloader, tee, snp, microcode)
    else {
        return Err("failed to parse certificate extension as integer");
    };

    Ok(VcekCertificateExtensions {
        bootloader,
        tee,
        snp,
        microcode,
        hardware_id: hwid_contents.to_vec(),
    })
}

/// `VerifyExtensions`: the values of the VCEK certificate match the CPU's
/// attestation report.
fn verify_extensions(
    report: &AttestationReportData,
    extensions: &VcekCertificateExtensions,
) -> Result<()> {
    let reported_tcb = report.reported_tcb;
    let chip_id = report.chip_id;

    if u64::from(reported_tcb.boot_loader) != extensions.bootloader {
        return Err("Bootloader version mismatch");
    }
    if u64::from(reported_tcb.tee) != extensions.tee {
        return Err("TEE version mismatch");
    }
    if u64::from(reported_tcb.snp) != extensions.snp {
        return Err("SNP version mismatch");
    }
    if u64::from(reported_tcb.microcode) != extensions.microcode {
        return Err("Microcode version mismatch");
    }
    if chip_id.as_slice() != extensions.hardware_id.as_slice() {
        return Err("Hardware ID mismatch");
    }
    Ok(())
}

/// `CheckRootKeyHash`: the SHA-256 of the root DICE key is the first 32 bytes
/// of the report data, and the rest of the report data is zero.
fn check_root_key_hash(
    primitives: &dyn Primitives,
    root_key: &[u8],
    report_data: &[u8; REPORT_DATA_SIZE],
) -> Result<()> {
    let digest = hash(primitives, HashKind::Sha256, root_key);
    const DIGEST_LEN: usize = 32;
    const _: () = assert!(REPORT_DATA_SIZE >= DIGEST_LEN);
    let (report_digest, report_rest) = report_data
        .split_at_checked(DIGEST_LEN)
        .ok_or("root key hash incorrect")?;
    if digest.as_slice() != report_digest {
        return Err("root key hash incorrect");
    }
    // The rest of the report data should be zeros.
    if !report_rest.iter().all(|&b| b == 0) {
        return Err("report data is not zero-padded");
    }
    Ok(())
}

/// `VerifyAttestationReportSignature`: the signature on the CPU's attestation
/// report, which comes from the public key in the VCEK certificate.
fn verify_attestation_report_signature<L: KeyLibrary, S: AttestationSignatures<L::Key>>(
    primitives: &dyn Primitives,
    lib: &L,
    signatures: &S,
    message: &[u8],
    signature: &EcdsaSignature,
    vcek_cert: &[u8],
) -> Result<()> {
    let spki =
        extract_spki_from_der_cert(vcek_cert).ok_or("Failed to extract SPKI from certificate")?;

    let ec_key = lib
        .subject_public_key_info_from_bytes(spki, supported_evp_algorithms())
        .ok_or("Failed to parse public key from SPKI.")?;
    let curve = lib
        .ec_curve(&ec_key)
        .ok_or("Failed to extract EC_KEY from EVP_PKEY.")?;
    if curve != Curve::P384 {
        return Err("certificate public key is not P-384");
    }

    // The integers in AMD's format are little-endian encoded, which is different
    // from nearly all other uses of ECDSA. The 48-byte values are reversed here
    // to get the big-endian form.
    const P384_ELEMENT_BYTES: usize = 48;
    let r_le = signature
        .r
        .get(..P384_ELEMENT_BYTES)
        .ok_or("invalid signature on attestation report")?;
    let s_le = signature
        .s
        .get(..P384_ELEMENT_BYTES)
        .ok_or("invalid signature on attestation report")?;
    let r_be = le_to_be(r_le);
    let s_be = le_to_be(s_le);

    let digest = hash(primitives, HashKind::Sha384, message);
    match signatures.ecdsa_verify(&ec_key, &digest, &r_be, &s_be) {
        SignatureOutcome::Valid => Ok(()),
        SignatureOutcome::Error => Err("Error occurred during ECDSA signature verification"),
        SignatureOutcome::Invalid => Err("invalid signature on attestation report"),
    }
}

/// Reverses a little-endian integer into big-endian order.
fn le_to_be(value: &[u8]) -> Vec<u8> {
    value.iter().rev().copied().collect()
}

/// `CertificateParts`: the "to be signed" part of the VCEK certificate and its
/// signature.
#[derive(Debug, PartialEq, Eq)]
struct CertificateParts<'a> {
    signed_part: &'a [u8],
    signature: &'a [u8],
}

/// `ParseVcekCertificate`: a shallow parse of the VCEK certificate, which
/// returns the "to be signed" (TBS) part and the signature from the issuing
/// certificate.
fn parse_vcek_certificate(der_bytes: &[u8]) -> Result<CertificateParts<'_>> {
    let mut parser = Der::new(der_bytes);
    let mut certificate = parser
        .read_sequence()
        .ok_or("top-level parse failed for VCEK")?;
    if parser.has_more() {
        return Err("VCEK has trailing data");
    }

    let tbs_certificate = certificate
        .read_raw_tlv()
        .ok_or("cannot get TBS from VCEK")?;

    certificate
        .read_sequence()
        .ok_or("cannot get signature algorithm from VCEK")?;
    // This code assumes that the VCEK is signed by RSA PSS so the reported
    // signature algorithm is ignored. If this assumption is incorrect, the
    // signature validation will fail.

    let signature =
        read_bit_string_bytes(&mut certificate).ok_or("cannot get signature from VCEK")?;

    if certificate.has_more() {
        return Err("trailing data inside VCEK certificate");
    }

    Ok(CertificateParts {
        signed_part: tbs_certificate,
        signature,
    })
}

/// Reads a BIT STRING and returns its bytes, without the count of unused bits.
/// The count must be at most 7, and a non-zero count needs a last byte whose
/// unused bits are zero.
fn read_bit_string_bytes<'a>(der: &mut Der<'a>) -> Option<&'a [u8]> {
    let value = der.read_tag(0x03)?;
    let (&unused_bits, bytes) = value.split_first()?;
    if unused_bits > 7 {
        return None;
    }
    if unused_bits != 0 {
        // DER: the unused bits of the last byte are zero (X.690, 11.2.1).
        let mask = (1u8 << unused_bits) - 1;
        if bytes.last()? & mask != 0 {
            return None;
        }
    }
    Some(bytes)
}

/// `VerifyVcekSignature`: the signature on the VCEK certificate by the issuing
/// certificate, which is an RSA-PSS signature.
fn verify_vcek_signature<L: KeyLibrary, S: AttestationSignatures<L::Key>>(
    lib: &L,
    signatures: &S,
    tbs_cert: &[u8],
    signature: &[u8],
    spki: &[u8],
) -> Result<()> {
    let public_key = lib
        .subject_public_key_info_from_bytes(spki, supported_evp_algorithms())
        .filter(|key| lib.key_id(key) == KeyId::Rsa)
        .ok_or("invalid SPKI")?;

    match signatures.rsa_pss_sha384_verify(&public_key, tbs_cert, signature) {
        SignatureOutcome::Valid => Ok(()),
        SignatureOutcome::Invalid => Err("VCEK signature invalid"),
        SignatureOutcome::Error => Err("EVP_DigestVerifyInit failed"),
    }
}

/// `AttestationValues`: the bytestrings of the attestation map. They point into
/// the parsed attestation.
struct AttestationValues<'a> {
    handshake_signature: &'a [u8],
    leaf_public_key_bytes: &'a [u8],
    leaf_signature: &'a [u8],
    evidence_bytes: &'a [u8],
    vcek_cert: &'a [u8],
}

/// The bytestring under the integer `key` of `map`, or `error`.
fn get_bytes_value<'a>(map: &'a MapValue, key: i64, error: &'static str) -> Result<&'a [u8]> {
    match map.get(&Value::Integer(key)) {
        Some(value) if value.is_bytestring() => Ok(value.get_bytestring()),
        _ => Err(error),
    }
}

/// `GetAttestationValues`: extracts the five bytestrings from the attestation
/// CBOR map returned by the enclave.
fn get_attestation_values(attestation_value: &Value) -> Result<AttestationValues<'_>> {
    if !attestation_value.is_map() {
        return Err("attestation is not a map");
    }
    let attestation = attestation_value.get_map();

    let handshake_signature = get_bytes_value(attestation, 0, "missing handshake signature")?;
    let leaf_public_key_bytes = get_bytes_value(attestation, 1, "missing leaf public key")?;
    let leaf_signature = get_bytes_value(attestation, 2, "missing leaf public key signature")?;
    let evidence_bytes = get_bytes_value(attestation, 3, "missing DICE data")?;
    let vcek_cert = get_bytes_value(attestation, 4, "missing VCEK certificate")?;

    Ok(AttestationValues {
        handshake_signature,
        leaf_public_key_bytes,
        leaf_signature,
        evidence_bytes,
        vcek_cert,
    })
}

/// A cursor over the bytes of a packed structure, which reads little-endian
/// fields in order.
struct Cursor<'a> {
    rest: &'a [u8],
}

impl<'a> Cursor<'a> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, tail) = self.rest.split_first_chunk::<N>()?;
        self.rest = tail;
        Some(*head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|bytes| bytes[0])
    }

    fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }

    fn tcb(&mut self) -> Option<TcbVersion> {
        Some(TcbVersion {
            boot_loader: self.u8()?,
            tee: self.u8()?,
            reserved: self.u32()?,
            snp: self.u8()?,
            microcode: self.u8()?,
        })
    }
}

/// Reads an `AttestationReport` from the bytes of the report, field by field,
/// in the AMD layout. The C++ copies the bytes into the structure. Returns
/// `None` if the bytes are too short.
fn parse_attestation_report(bytes: &[u8]) -> Option<AttestationReport> {
    let mut c = Cursor { rest: bytes };
    let data = AttestationReportData {
        version: c.u32()?,
        guest_svn: c.u32()?,
        policy: GuestPolicy {
            abi_minor: c.u8()?,
            abi_major: c.u8()?,
            flags: c.u16()?,
            reserved: c.u32()?,
        },
        family_id: c.take()?,
        image_id: c.take()?,
        vmpl: c.u32()?,
        signature_algo: c.u32()?,
        current_tcb: c.tcb()?,
        platform_info: c.u64()?,
        author_key_en: c.u32()?,
        reserved1: c.u32()?,
        report_data: c.take()?,
        measurement: c.take()?,
        host_data: c.take()?,
        id_key_digest: c.take()?,
        author_key_digest: c.take()?,
        report_id: c.take()?,
        report_id_ma: c.take()?,
        reported_tcb: c.tcb()?,
        reserved2: c.take()?,
        chip_id: c.take()?,
        committed_tcb: c.tcb()?,
        current_build: c.u8()?,
        current_minor: c.u8()?,
        current_major: c.u8()?,
        reserved3: c.u8()?,
        committed_build: c.u8()?,
        committed_minor: c.u8()?,
        committed_major: c.u8()?,
        reserved4: c.u8()?,
        launch_tcb: c.tcb()?,
        reserved5: c.take()?,
    };
    let signature = EcdsaSignature {
        r: c.take()?,
        s: c.take()?,
        reserved: c.take()?,
    };
    Some(AttestationReport { data, signature })
}

/// `ProcessAttestation`: validates the attestation of the enclave, which is a
/// CBOR map, and returns the firmware versions of the CPU.
///
/// `handshake_hash` is the hash of the handshake that the enclave signed.
pub fn process_attestation<L: KeyLibrary, S: AttestationSignatures<L::Key>>(
    primitives: &dyn Primitives,
    lib: &L,
    signatures: &S,
    attestation_bytes: &[u8],
    handshake_hash: &[u8; 32],
) -> Result<AttestationResult> {
    let attestation_value = Reader::read(attestation_bytes, None, CBOR_MAX_DEPTH)
        .ok_or("failed to parse attestation")?;

    let values = get_attestation_values(&attestation_value)?;

    let vcek_parts = parse_vcek_certificate(values.vcek_cert)?;
    verify_vcek_signature(
        lib,
        signatures,
        vcek_parts.signed_part,
        vcek_parts.signature,
        MILAN_SPKI,
    )?;

    let evidence =
        Evidence::decode(values.evidence_bytes).map_err(|_| "failed to parse Evidence proto")?;
    let root_layer = evidence.root_layer();
    if root_layer.platform != TeePlatform::AMD_SEV_SNP {
        return Err("non-SEV platform");
    }
    if evidence.layers.len() != 1 {
        return Err("expected exactly one layer in Evidence");
    }

    let amd_attestation = root_layer.remote_attestation_report.as_slice();
    if amd_attestation.len() != ATTESTATION_REPORT_SIZE {
        return Err("attestation report has incorrect size");
    }
    let attestation_report =
        parse_attestation_report(amd_attestation).ok_or("attestation report has incorrect size")?;

    let vcek_extensions = extract_vcek_certificate_extensions(values.vcek_cert)?;
    verify_extensions(&attestation_report.data, &vcek_extensions)?;

    // See table 22 in
    // https://www.amd.com/content/dam/amd/en/documents/epyc-technical-docs/specifications/56860.pdf
    // for this length. It covers all the non-signature bytes in the attestation
    // report.
    let signed_report = amd_attestation
        .get(..ATTESTATION_REPORT_DATA_SIZE)
        .ok_or("attestation report has incorrect size")?;
    let report_signature = attestation_report.signature;
    verify_attestation_report_signature(
        primitives,
        lib,
        signatures,
        signed_report,
        &report_signature,
        values.vcek_cert,
    )?;

    let root_cose_key = root_layer.eca_public_key.as_slice();
    let report_data = attestation_report.data.report_data;
    check_root_key_hash(primitives, root_cose_key, &report_data)?;
    let root_public_key = ec_key_from_cose(lib, root_cose_key)?;
    let layer = evidence
        .layers
        .first()
        .ok_or("expected exactly one layer in Evidence")?;
    let kernel_public_key = process_cwt(
        primitives,
        lib,
        signatures,
        &layer.eca_certificate,
        &root_public_key,
    )?;
    let application_keys = evidence.application_keys();
    let application_public_key = process_cwt(
        primitives,
        lib,
        signatures,
        &application_keys.signing_public_key_certificate,
        &kernel_public_key,
    )?;
    check_leaf_public_key(
        primitives,
        signatures,
        values.leaf_public_key_bytes,
        values.leaf_signature,
        &application_public_key,
    )?;
    let leaf_public_key = ec_key_from_x962(lib, values.leaf_public_key_bytes)?;
    verify_handshake_hash(
        primitives,
        signatures,
        handshake_hash,
        values.handshake_signature,
        &leaf_public_key,
    )?;

    let reported_tcb = attestation_report.data.reported_tcb;
    Ok(AttestationResult {
        boot_loader: reported_tcb.boot_loader,
        tee: reported_tcb.tee,
        snp: reported_tcb.snp,
        microcode: reported_tcb.microcode,
    })
}

// The tests of this module are in `enclave_attestation_tests.rs`.
#[cfg(test)]
#[path = "enclave_attestation_tests.rs"]
mod tests;
