// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/platform_keys/keystore_types.h` and `.cc`.
//!
//! The C++ special member functions are all defaulted, so the Rust types only
//! derive `Clone`, `Default`, `Debug` and `PartialEq`.

/// `KeystoreType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum KeystoreType {
    #[default]
    User = 0,
    Device = 1,
}

/// `KeystoreRsaParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeystoreRsaParams {
    pub modulus_length: u32,
    pub public_exponent: Option<Vec<u8>>,
    /// If true, generate a software-backed key.
    pub sw_backed: bool,
}

/// `KeystoreEcdsaParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeystoreEcdsaParams {
    pub named_curve: String,
}

/// `RsassaPkcs115Params`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RsassaPkcs115Params {
    pub rsa_params: KeystoreRsaParams,
}

/// `RsaOaepParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RsaOaepParams {
    pub rsa_params: KeystoreRsaParams,
}

/// `KeystoreAlgorithm`: `std::variant` of the three parameter types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeystoreAlgorithm {
    RsassaPkcs115(RsassaPkcs115Params),
    RsaOaep(RsaOaepParams),
    Ecdsa(KeystoreEcdsaParams),
}

impl Default for KeystoreAlgorithm {
    /// The C++ `std::variant` default-constructs its first alternative.
    fn default() -> Self {
        KeystoreAlgorithm::RsassaPkcs115(RsassaPkcs115Params::default())
    }
}

/// `KeystoreAlgorithmName`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum KeystoreAlgorithmName {
    #[default]
    Unknown,
    RsassaPkcs115,
    RsaOaep,
    Ecdsa,
}

/// `KeystoreKeyAttributeType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum KeystoreKeyAttributeType {
    #[default]
    Unknown,
    PlatformKeysTag,
}

/// `KeystoreSigningScheme`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum KeystoreSigningScheme {
    #[default]
    Unknown,
    /// The data is PKCS#1 v1.5 padded but not hashed.
    RsassaPkcs1V15None,
    RsassaPkcs1V15Sha1,
    RsassaPkcs1V15Sha256,
    RsassaPkcs1V15Sha384,
    RsassaPkcs1V15Sha512,
    EcdsaSha1,
    EcdsaSha256,
    EcdsaSha384,
    EcdsaSha512,
}

/// `ChallengeAttestationOnlyKeystoreResult`: `base::expected<std::vector<uint8_t>,
/// std::string>`.
pub type ChallengeAttestationOnlyKeystoreResult = Result<Vec<u8>, String>;

/// `KeystoreError`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum KeystoreError {
    // platform_keys errors.
    #[default]
    Unknown,
    AlgorithmNotSupported,
    AlgorithmNotPermittedByCertificate,
    CertificateNotFound,
    CertificateInvalid,
    InputTooLong,
    GrantKeyPermissionForExtension,
    Internal,
    KeyAttributeRetrievalFailed,
    KeyAttributeSettingFailed,
    KeyNotAllowedForOperation,
    KeyNotFound,
    /// An operation was interrupted by shut down.
    ShutDown,
    // NetAdd... are for errors occurred during net::* operations.
    NetAddUserCertFailed,
    NetCertificateDateInvalid,
    NetCertificateInvalid,
    // Keystore errors.
    UnsupportedAlgorithmType,
    UnsupportedKeyTag,
    MojoUnavailable,
    UnsupportedKeyType,
}

/// `KeystoreBinaryResult`.
pub type KeystoreBinaryResult = Result<Vec<u8>, KeystoreError>;

/// `GetCertificatesResult`.
pub type GetCertificatesResult = Result<Vec<Vec<u8>>, KeystoreError>;

/// `KeystoreSelectClientCertificatesResult`.
pub type KeystoreSelectClientCertificatesResult = Result<Vec<Vec<u8>>, KeystoreError>;

/// `GetKeyStoresResult`.
pub type GetKeyStoresResult = Result<Vec<KeystoreType>, KeystoreError>;

/// `GetPublicKeySuccessResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetPublicKeySuccessResult {
    /// The public key of the matching certificate.
    pub public_key: Vec<u8>,
    /// Provides details about the key algorithm.
    pub algorithm_properties: KeystoreAlgorithm,
}

/// `GetPublicKeyResult`.
pub type GetPublicKeyResult = Result<GetPublicKeySuccessResult, KeystoreError>;

/// `KeyTag`: `enum class KeyTag : uint64_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum KeyTag {
    #[default]
    NoTags = 0,
    Corporate = 1,
}

/// `GetKeyTagsResult`.
pub type GetKeyTagsResult = Result<u64, KeystoreError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_match_cpp() {
        assert_eq!(KeystoreType::User as i32, 0);
        assert_eq!(KeystoreType::Device as i32, 1);
        assert_eq!(KeyTag::NoTags as u64, 0);
        assert_eq!(KeyTag::Corporate as u64, 1);
    }

    #[test]
    fn default_algorithm_is_rsassa_pkcs115() {
        assert_eq!(
            KeystoreAlgorithm::default(),
            KeystoreAlgorithm::RsassaPkcs115(RsassaPkcs115Params::default())
        );
    }

    #[test]
    fn results_are_standard_results() {
        let ok: GetKeyTagsResult = Ok(KeyTag::Corporate as u64);
        assert_eq!(ok, Ok(1));
        let err: GetKeyStoresResult = Err(KeystoreError::KeyNotFound);
        assert_eq!(err, Err(KeystoreError::KeyNotFound));
    }
}
