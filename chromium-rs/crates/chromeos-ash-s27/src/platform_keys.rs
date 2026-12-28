// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/platform_keys/platform_keys.{h,cc}`.
//!
//! The BoringSSL key calls and the X.509 parser of `net` are not in any crate
//! that this one can use for them. They are the traits [`CertificateBackend`]
//! and [`PublicKeyBackend`], which the caller supplies. All the logic of the
//! C++ file around these calls is here.
//!
//! The C++ `IntersectCertificates` runs on the thread pool and replies on the
//! calling sequence. Here a thread runs the work, and the reply is posted to
//! a [`RemotePoster`] of the caller's [`TaskQueue`].
//!
//! [`TaskQueue`]: chromium_base::task::TaskQueue

use std::collections::BTreeMap;
use std::sync::Arc;

use chromeos_ash_s19::keystore_types::KeystoreError;
use chromeos_ash_s21::keystore_service_util::{
    KeystoreDict, KeystoreDictValue, WEB_CRYPTO_ECDSA, WEB_CRYPTO_NAMED_CURVE_P256,
    WEB_CRYPTO_RSASSA_PKCS1V15,
};
use chromium_base::task::RemotePoster;
use crypto_s1::evp::{public_key_from_bytes, KeyCodec};
use net_base_s2::net_error_list::{
    ERR_ADD_USER_CERT_FAILED, ERR_CERT_DATE_INVALID, ERR_CERT_INVALID,
};
use net_base_s2::net_errors::error_to_string;
use net_cert_s2::asn1_util::extract_spki_from_der_cert;
use net_ssl_s1::x509_certificate::{
    CertificateList, CryptoBuffer, PublicKeyType, UnsafeCreateOptions, X509Certificate,
};

/// `platform_keys::KeyType`. Supported key types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyType {
    RsassaPkcs1V15,
    Ecdsa,
    RsaOaep,
}

/// `platform_keys::SymKeyType`. Supported symmetric key types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SymKeyType {
    AesCbc,
    Hmac,
    Sp800Kdf,
}

/// `platform_keys::KeyAttributeType`. Supported key attribute types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyAttributeType {
    CertificateProvisioningId,
    KeyPermissions,
    PlatformKeysTag,
}

/// `platform_keys::HashAlgorithm`. Supported hash algorithms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HashAlgorithm {
    /// `HASH_ALGORITHM_NONE`: the value if no hash function is selected.
    None,
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

/// `platform_keys::OperationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OperationType {
    Encrypt,
    Decrypt,
}

/// `platform_keys::TokenId`. A token is a store for keys or certs and can
/// provide cryptographic operations. ChromeOS provides itself a user token and
/// conditionally a system wide token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenId {
    User,
    System,
}

/// `platform_keys::Status`. The service possible statuses. Every platform keys
/// service operation callback is passed one of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Status {
    #[default]
    Success,
    ErrorAlgorithmNotSupported,
    ErrorAlgorithmNotPermittedByCertificate,
    ErrorCertificateNotFound,
    ErrorCertificateInvalid,
    ErrorInputTooLong,
    ErrorGrantKeyPermissionForExtension,
    ErrorInternal,
    ErrorKeyAttributeRetrievalFailed,
    ErrorKeyAttributeSettingFailed,
    ErrorKeyNotAllowedForOperation,
    ErrorKeyNotFound,
    ErrorShutDown,
    // NetError* are for errors occurred during net::* operations.
    NetErrorAddUserCertFailed,
    NetErrorCertificateDateInvalid,
    NetErrorCertificateInvalid,
}

/// `StatusToString`. The texts must not change, since extensions may hardcode
/// them.
pub fn status_to_string(status: Status) -> String {
    match status {
        Status::Success => "The operation was successfully executed.".to_owned(),
        Status::ErrorAlgorithmNotSupported => "Algorithm not supported.".to_owned(),
        Status::ErrorAlgorithmNotPermittedByCertificate => {
            "The requested Algorithm is not permitted by the certificate.".to_owned()
        }
        Status::ErrorCertificateNotFound => "Certificate could not be found.".to_owned(),
        Status::ErrorCertificateInvalid => {
            "Certificate is not a valid X.509 certificate.".to_owned()
        }
        Status::ErrorInputTooLong => "Input too long.".to_owned(),
        Status::ErrorGrantKeyPermissionForExtension => {
            "Tried to grant permission for a key although prohibited (either key is a \
             corporate key or this account is managed)."
                .to_owned()
        }
        Status::ErrorInternal => "Internal Error.".to_owned(),
        Status::ErrorKeyAttributeRetrievalFailed => {
            "Key attribute value retrieval failed.".to_owned()
        }
        Status::ErrorKeyAttributeSettingFailed => "Setting key attribute value failed.".to_owned(),
        Status::ErrorKeyNotAllowedForOperation => {
            "This key is not allowed for this operation.".to_owned()
        }
        Status::ErrorKeyNotFound => "Key not found.".to_owned(),
        Status::ErrorShutDown => "Delegate shut down.".to_owned(),
        Status::NetErrorAddUserCertFailed => error_to_string(ERR_ADD_USER_CERT_FAILED),
        Status::NetErrorCertificateDateInvalid => error_to_string(ERR_CERT_DATE_INVALID),
        Status::NetErrorCertificateInvalid => error_to_string(ERR_CERT_INVALID),
    }
}

/// `StatusToKeystoreError`. The status must not be [`Status::Success`], as the
/// DCHECK says. A success gives [`KeystoreError::Unknown`] in a release build.
pub fn status_to_keystore_error(status: Status) -> KeystoreError {
    debug_assert!(status != Status::Success);
    match status {
        Status::Success => KeystoreError::Unknown,
        Status::ErrorAlgorithmNotSupported => KeystoreError::AlgorithmNotSupported,
        Status::ErrorAlgorithmNotPermittedByCertificate => {
            KeystoreError::AlgorithmNotPermittedByCertificate
        }
        Status::ErrorCertificateNotFound => KeystoreError::CertificateNotFound,
        Status::ErrorCertificateInvalid => KeystoreError::CertificateInvalid,
        Status::ErrorInputTooLong => KeystoreError::InputTooLong,
        Status::ErrorGrantKeyPermissionForExtension => {
            KeystoreError::GrantKeyPermissionForExtension
        }
        Status::ErrorInternal => KeystoreError::Internal,
        Status::ErrorKeyAttributeRetrievalFailed => KeystoreError::KeyAttributeRetrievalFailed,
        Status::ErrorKeyAttributeSettingFailed => KeystoreError::KeyAttributeSettingFailed,
        Status::ErrorKeyNotAllowedForOperation => KeystoreError::KeyNotAllowedForOperation,
        Status::ErrorKeyNotFound => KeystoreError::KeyNotFound,
        Status::ErrorShutDown => KeystoreError::ShutDown,
        Status::NetErrorAddUserCertFailed => KeystoreError::NetAddUserCertFailed,
        Status::NetErrorCertificateDateInvalid => KeystoreError::NetCertificateDateInvalid,
        Status::NetErrorCertificateInvalid => KeystoreError::NetCertificateInvalid,
    }
}

/// `StatusFromKeystoreError`.
///
/// # Panics
///
/// Panics for the errors that only the keystore has, as the C++ `NOTREACHED`
/// does: [`KeystoreError::Unknown`], `UnsupportedAlgorithmType`,
/// `UnsupportedKeyTag`, `MojoUnavailable` and `UnsupportedKeyType`.
pub fn status_from_keystore_error(error: KeystoreError) -> Status {
    match error {
        KeystoreError::Unknown
        | KeystoreError::UnsupportedAlgorithmType
        | KeystoreError::UnsupportedKeyTag
        | KeystoreError::MojoUnavailable
        | KeystoreError::UnsupportedKeyType => {
            // Keystore specific errors shouldn't be passed here.
            unreachable!("keystore specific error {error:?} passed as a platform keys status")
        }
        KeystoreError::AlgorithmNotSupported => Status::ErrorAlgorithmNotSupported,
        KeystoreError::AlgorithmNotPermittedByCertificate => {
            Status::ErrorAlgorithmNotPermittedByCertificate
        }
        KeystoreError::CertificateNotFound => Status::ErrorCertificateNotFound,
        KeystoreError::CertificateInvalid => Status::ErrorCertificateInvalid,
        KeystoreError::InputTooLong => Status::ErrorInputTooLong,
        KeystoreError::GrantKeyPermissionForExtension => {
            Status::ErrorGrantKeyPermissionForExtension
        }
        KeystoreError::Internal => Status::ErrorInternal,
        KeystoreError::KeyAttributeRetrievalFailed => Status::ErrorKeyAttributeRetrievalFailed,
        KeystoreError::KeyAttributeSettingFailed => Status::ErrorKeyAttributeSettingFailed,
        KeystoreError::KeyNotAllowedForOperation => Status::ErrorKeyNotAllowedForOperation,
        KeystoreError::KeyNotFound => Status::ErrorKeyNotFound,
        KeystoreError::ShutDown => Status::ErrorShutDown,
        KeystoreError::NetAddUserCertFailed => Status::NetErrorAddUserCertFailed,
        KeystoreError::NetCertificateDateInvalid => Status::NetErrorCertificateDateInvalid,
        KeystoreError::NetCertificateInvalid => Status::NetErrorCertificateInvalid,
    }
}

/// `KeystoreErrorToString`. The texts must not change, since extensions may
/// hardcode them.
///
/// # Panics
///
/// Panics for [`KeystoreError::UnsupportedKeyTag`], as the C++ `NOTREACHED`
/// does. See [`status_from_keystore_error`].
pub fn keystore_error_to_string(error: KeystoreError) -> String {
    // Handle Keystore specific errors.
    match error {
        KeystoreError::Unknown => "Unknown keystore error.".to_owned(),
        KeystoreError::UnsupportedAlgorithmType => "Algorithm type is not supported.".to_owned(),
        KeystoreError::MojoUnavailable => "The OS is too old.".to_owned(),
        KeystoreError::UnsupportedKeyType => "Key type is not supported.".to_owned(),
        // Handle platform_keys errors.
        _ => status_to_string(status_from_keystore_error(error)),
    }
}

/// `GetSubjectPublicKeyInfo`. Returns the DER encoding of the X.509 Subject
/// Public Key Info of the certificate, or nothing if the certificate does not
/// parse.
pub fn get_subject_public_key_info(certificate: &dyn X509Certificate) -> Vec<u8> {
    extract_spki_from_der_cert(certificate.cert_buffer().bytes())
        .map(<[u8]>::to_vec)
        .unwrap_or_default()
}

/// The calls on certificates of `net::X509Certificate` that the functions here
/// make and that the `net_ssl_s1` trait does not have: the parser and the
/// static key information.
pub trait CertificateBackend {
    /// `net::X509Certificate::CreateFromBytesUnsafeOptions`. Returns `None` if
    /// the bytes are not a certificate.
    fn create_from_bytes_unsafe(
        &self,
        der: &[u8],
        options: UnsafeCreateOptions,
    ) -> Option<Arc<dyn X509Certificate>>;

    /// `net::X509Certificate::GetPublicKeyInfo`. Returns the size of the key in
    /// bits and the type of the key of the certificate in `cert_buffer`.
    fn get_public_key_info(&self, cert_buffer: &dyn CryptoBuffer) -> (usize, PublicKeyType);
}

/// The kind of an `EVP_PKEY`, as `EVP_PKEY_id` gives it for the cases that the
/// functions here handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    /// `EVP_PKEY_RSA`.
    Rsa,
    /// `EVP_PKEY_EC`.
    Ec,
    /// Any other type of key.
    Other,
}

/// The `EVP_PKEY` calls of BoringSSL that the functions here make. The keys are
/// parsed with [`KeyCodec`], as `crypto::evp::PublicKeyFromBytes` does.
pub trait PublicKeyBackend: KeyCodec {
    /// `EVP_PKEY_id`.
    fn key_kind(&self, key: &Self::Key) -> KeyKind;

    /// `BN_get_word` of the public exponent of an RSA key. Returns all ones if
    /// the exponent does not fit in one word, as BoringSSL does. Returns `None`
    /// if the key is not RSA.
    fn rsa_public_exponent(&self, key: &Self::Key) -> Option<u64>;

    /// Returns whether the named curve of an EC key is `NID_X9_62_prime256v1`.
    /// Returns `None` if the key is not EC.
    fn ec_curve_is_p256(&self, key: &Self::Key) -> Option<bool>;

    /// `EVP_PKEY_bits`: the size of the key in bits. Can be negative.
    fn key_bits(&self, key: &Self::Key) -> i32;
}

/// `VerifyRSAPublicExponent`: the public exponent must be 65537. Returns false
/// if the key is not RSA.
fn verify_rsa_public_exponent<B: PublicKeyBackend>(backend: &B, key: &B::Key) -> bool {
    backend.rsa_public_exponent(key) == Some(65537)
}

/// Returns true if the key is an EC key on the P-256 curve, the only one that is
/// supported.
fn is_supported_ec_key<B: PublicKeyBackend>(backend: &B, key: &B::Key) -> bool {
    backend.ec_curve_is_p256(key) == Some(true)
}

/// `GetPublicKey`. Obtains the type and the size in bits of the public key in
/// `certificate`. Only RSA with the exponent 65537 and EC with the P-256 curve
/// are accepted. If the key is accepted, sets `key_type` and `key_size_bits` and
/// returns true. Otherwise returns false and does not change the outputs.
pub fn get_public_key<B>(
    backend: &B,
    certificate: &dyn X509Certificate,
    key_type: &mut PublicKeyType,
    key_size_bits: &mut usize,
) -> bool
where
    B: CertificateBackend + PublicKeyBackend,
{
    let (key_size_bits_tmp, key_type_tmp) =
        backend.get_public_key_info(&**certificate.cert_buffer());

    // Both checks of the C++: an unknown type, and a type that is not RSA or EC.
    if !matches!(key_type_tmp, PublicKeyType::Rsa | PublicKeyType::Ecdsa) {
        return false;
    }

    let spki = get_subject_public_key_info(certificate);
    let Some(pkey) = public_key_from_bytes(backend, &spki) else {
        return false;
    };

    match backend.key_kind(&pkey) {
        KeyKind::Rsa => {
            if !verify_rsa_public_exponent(backend, &pkey) {
                return false;
            }
        }
        KeyKind::Ec => {
            if !is_supported_ec_key(backend, &pkey) {
                return false;
            }
        }
        KeyKind::Other => return false,
    }

    *key_type = key_type_tmp;
    *key_size_bits = key_size_bits_tmp;
    true
}

/// `GetPublicKeyBySpki`. Obtains the type and the size in bits of the public key
/// in `spki`. The same rules as [`get_public_key`] apply. The size is
/// `EVP_PKEY_bits`, saturated to zero for a negative value.
pub fn get_public_key_by_spki<B: PublicKeyBackend>(
    backend: &B,
    spki: &[u8],
    key_type: &mut PublicKeyType,
    key_size_bits: &mut usize,
) -> bool {
    let Some(pkey) = public_key_from_bytes(backend, spki) else {
        return false;
    };
    let key_type_tmp = match backend.key_kind(&pkey) {
        KeyKind::Rsa => {
            if !verify_rsa_public_exponent(backend, &pkey) {
                return false;
            }
            PublicKeyType::Rsa
        }
        KeyKind::Ec => {
            if !is_supported_ec_key(backend, &pkey) {
                return false;
            }
            PublicKeyType::Ecdsa
        }
        KeyKind::Other => return false,
    };

    *key_type = key_type_tmp;
    *key_size_bits = usize::try_from(backend.key_bits(&pkey)).unwrap_or(0);
    true
}

/// `IntersectOnWorkerThread`. Returns the certificates of `certs1` that have the
/// same DER bytes as a certificate of `certs2`, in the order of `certs1`.
///
/// The C++ compares SHA-256 fingerprints. Here the DER bytes are compared
/// directly. Two different certificates do not have equal bytes, so the result
/// is the same as the fingerprint comparison, unless SHA-256 has a collision.
fn intersect_on_worker_thread(
    certs1: &CertificateList,
    certs2: &CertificateList,
) -> CertificateList {
    // Later certificates with the same bytes replace earlier ones, as the C++
    // map assignment does.
    let by_der: BTreeMap<&[u8], &Arc<dyn X509Certificate>> = certs2
        .iter()
        .map(|cert2| (cert2.cert_buffer().bytes(), cert2))
        .collect();

    let mut intersection = CertificateList::new();
    for cert1 in certs1 {
        if let Some(cert2) = by_der.get(cert1.cert_buffer().bytes()) {
            debug_assert!(cert1.equals_excluding_chain(&***cert2));
            intersection.push(Arc::clone(cert1));
        }
    }
    intersection
}

/// `IntersectCertificates`. Intersects `certs1` and `certs2` on a worker thread.
/// The intersection keeps the order of `certs1`. The callback runs on the queue
/// of `reply_to`, which the caller runs.
pub fn intersect_certificates(
    certs1: &CertificateList,
    certs2: &CertificateList,
    reply_to: &RemotePoster,
    callback: impl FnOnce(Box<CertificateList>) + Send + 'static,
) {
    let certs1 = certs1.clone();
    let certs2 = certs2.clone();
    let reply_to = reply_to.clone();
    std::thread::spawn(move || {
        let intersection = intersect_on_worker_thread(&certs1, &certs2);
        reply_to.post(move || callback(Box::new(intersection)));
    });
}

/// `platform_keys::GetPublicKeyAndAlgorithmOutput`.
#[derive(Debug, Default)]
pub struct GetPublicKeyAndAlgorithmOutput {
    pub status: Status,
    /// Only set if `status` is [`Status::Success`].
    pub public_key: Vec<u8>,
    /// Only set if `status` is [`Status::Success`].
    pub algorithm: KeystoreDict,
}

/// `GetPublicKeyAndAlgorithm`: parses the certificate, checks that its key fits
/// `algorithm_name`, and builds the Web Crypto algorithm dictionary.
pub fn get_public_key_and_algorithm<B>(
    backend: &B,
    possibly_invalid_cert_der: &[u8],
    algorithm_name: &str,
) -> GetPublicKeyAndAlgorithmOutput
where
    B: CertificateBackend + PublicKeyBackend,
{
    let mut output = GetPublicKeyAndAlgorithmOutput::default();

    if possibly_invalid_cert_der.is_empty() {
        output.status = Status::ErrorCertificateInvalid;
        return output;
    }

    // Allow UTF-8 inside PrintableStrings in client certificates. See
    // crbug.com/770323 and crbug.com/788655.
    let options = UnsafeCreateOptions {
        printable_string_is_utf8: true,
    };
    let Some(cert_x509) = backend.create_from_bytes_unsafe(possibly_invalid_cert_der, options)
    else {
        output.status = Status::ErrorCertificateInvalid;
        return output;
    };

    let mut key_info = PublicKeyInfo {
        public_key_spki_der: get_subject_public_key_info(&*cert_x509),
        ..PublicKeyInfo::default()
    };
    if !get_public_key(
        backend,
        &*cert_x509,
        &mut key_info.key_type,
        &mut key_info.key_size_bits,
    ) {
        output.status = Status::ErrorAlgorithmNotSupported;
        return output;
    }

    let check_result = check_key_type_and_algorithm(key_info.key_type, algorithm_name);
    if check_result != Status::Success {
        output.status = check_result;
        return output;
    }

    let algorithm = build_web_crypto_algorithm_dictionary(&key_info);
    debug_assert!(algorithm.is_some());
    output.algorithm = algorithm.unwrap_or_default();

    output.public_key = key_info.public_key_spki_der;
    output.status = Status::Success;
    output
}

/// `platform_keys::PublicKeyInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublicKeyInfo {
    /// The X.509 Subject Public Key Info of the key in DER encoding.
    pub public_key_spki_der: Vec<u8>,
    /// The type of the key. Unknown until it is set.
    pub key_type: PublicKeyType,
    /// The size of the key in bits.
    pub key_size_bits: usize,
}

/// `CheckKeyTypeAndAlgorithm`. Checks that the key type is valid, that the
/// algorithm is supported, and that they are compatible. Returns
/// [`Status::Success`] if they are, or the reason if they are not.
pub fn check_key_type_and_algorithm(key_type: PublicKeyType, algorithm_name: &str) -> Status {
    if !matches!(key_type, PublicKeyType::Rsa | PublicKeyType::Ecdsa) {
        return Status::ErrorAlgorithmNotSupported;
    }

    if algorithm_name != WEB_CRYPTO_RSASSA_PKCS1V15 && algorithm_name != WEB_CRYPTO_ECDSA {
        return Status::ErrorAlgorithmNotSupported;
    }

    if key_type != get_key_type_for_algorithm(algorithm_name) {
        return Status::ErrorAlgorithmNotPermittedByCertificate;
    }

    Status::Success
}

/// `GetKeyTypeForAlgorithm`. The only supported combinations are an RSA key with
/// RSASSA-PKCS1-v1_5, and an EC key with ECDSA. Returns `Unknown` for any other
/// algorithm name.
pub fn get_key_type_for_algorithm(algorithm_name: &str) -> PublicKeyType {
    if algorithm_name == WEB_CRYPTO_RSASSA_PKCS1V15 {
        return PublicKeyType::Rsa;
    }
    if algorithm_name == WEB_CRYPTO_ECDSA {
        return PublicKeyType::Ecdsa;
    }
    PublicKeyType::Unknown
}

/// `BuildWebCryptoAlgorithmDictionary`. Builds the partial Web Crypto algorithm
/// of an RSA or EC key. Returns `None` for any other key type.
pub fn build_web_crypto_algorithm_dictionary(key_info: &PublicKeyInfo) -> Option<KeystoreDict> {
    match key_info.key_type {
        PublicKeyType::Rsa => {
            let mut result = KeystoreDict::new();
            build_web_crypto_rsa_algorithm_dictionary(key_info, &mut result);
            Some(result)
        }
        PublicKeyType::Ecdsa => {
            let mut result = KeystoreDict::new();
            build_web_crypto_ecdsa_algorithm_dictionary(key_info, &mut result);
            Some(result)
        }
        PublicKeyType::Unknown => None,
    }
}

/// `BuildWebCryptoRSAAlgorithmDictionary`. The key must be RSA, as the CHECK
/// says. The public exponent is always 65537, which
/// `get_public_key` enforces.
///
/// # Panics
///
/// Panics if the key is not RSA.
pub fn build_web_crypto_rsa_algorithm_dictionary(
    key_info: &PublicKeyInfo,
    algorithm: &mut KeystoreDict,
) {
    assert_eq!(
        key_info.key_type,
        PublicKeyType::Rsa,
        "BuildWebCryptoRSAAlgorithmDictionary needs an RSA key"
    );
    algorithm.insert(
        "name".to_owned(),
        KeystoreDictValue::String(WEB_CRYPTO_RSASSA_PKCS1V15.to_owned()),
    );
    // `static_cast<int>` of the size: the value wraps like the C++ cast.
    algorithm.insert(
        "modulusLength".to_owned(),
        KeystoreDictValue::Int(key_info.key_size_bits as i32),
    );

    // Equals 65537.
    algorithm.insert(
        "publicExponent".to_owned(),
        KeystoreDictValue::Blob(vec![0x01, 0x00, 0x01]),
    );
}

/// `BuildWebCryptoEcdsaAlgorithmDictionary`. The key must be EC, as the CHECK
/// says.
///
/// # Panics
///
/// Panics if the key is not ECDSA.
pub fn build_web_crypto_ecdsa_algorithm_dictionary(
    key_info: &PublicKeyInfo,
    algorithm: &mut KeystoreDict,
) {
    assert_eq!(
        key_info.key_type,
        PublicKeyType::Ecdsa,
        "BuildWebCryptoEcdsaAlgorithmDictionary needs an EC key"
    );
    algorithm.insert(
        "name".to_owned(),
        KeystoreDictValue::String(WEB_CRYPTO_ECDSA.to_owned()),
    );

    // Only P-256 named curve is supported.
    algorithm.insert(
        "namedCurve".to_owned(),
        KeystoreDictValue::String(WEB_CRYPTO_NAMED_CURVE_P256.to_owned()),
    );
}

/// `platform_keys::ClientCertificateRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientCertificateRequest {
    /// The types of certificates requested, sorted in order of the server's
    /// preference.
    pub certificate_key_types: Vec<PublicKeyType>,
    /// Distinguished names of the certificate authorities allowed by the
    /// server. Each entry is a DER-encoded X.509 DistinguishedName.
    pub certificate_authorities: Vec<Vec<u8>>,
}
