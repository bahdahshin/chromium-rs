// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/kcer.h` and `kcer.cc`: the public
//! types of Kcer and the `Kcer` interface.
//!
//! The C++ `Kcer` class is abstract. It becomes the trait [`Kcer`]. Its
//! `chaps::KeyPermissions` message is in a `.proto` that is not in this tree,
//! so the trait takes it as the associated type [`Kcer::KeyPermissions`].
//!
//! The `StrongAlias` byte vectors become newtypes, see [`Pkcs11Id`] and the
//! others. `base::expected` is `Result`, `flat_map` and `flat_set` are
//! `BTreeMap` and `BTreeSet`. Callbacks are `Box<dyn FnOnce(..)>`.
//!
//! The `Cert` class is reference counted in C++ and is `Arc<Cert>` here, see
//! [`CertRef`].

pub mod cert_cache;
pub mod helpers;
pub mod kcer_token;
pub mod kcer_utils;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chromium_base::observers::Subscription;
use net_ssl_s1::x509_certificate::X509Certificate;

/// Declares a newtype over `Vec<u8>`, like `base::StrongAlias<.., std::vector<uint8_t>>`.
macro_rules! strong_bytes {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
            pub struct $name(pub Vec<u8>);

            impl $name {
                /// `StrongAlias::value()`.
                pub fn value(&self) -> &[u8] {
                    &self.0
                }

                /// The bytes, consuming the alias.
                pub fn into_inner(self) -> Vec<u8> {
                    self.0
                }
            }
        )*
    };
}

strong_bytes!(
    /// `kcer::Pkcs11Id`.
    Pkcs11Id,
    /// `kcer::Signature`.
    Signature,
    /// `kcer::PublicKeySpki`.
    PublicKeySpki,
    /// `kcer::CertDer`.
    CertDer,
    /// `kcer::Pkcs8PrivateKeyInfoDer`.
    Pkcs8PrivateKeyInfoDer,
    /// `kcer::Pkcs12Blob`.
    Pkcs12Blob,
    /// `kcer::DataToSign`.
    DataToSign,
    /// `kcer::DigestWithPrefix`.
    DigestWithPrefix,
);

/// `kcer::Error`. The values are the C++ values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Error {
    UnknownError = 0,
    NotImplemented = 1,
    NotSupported = 2,
    TokenIsNotAvailable = 3,
    TokenInitializationFailed = 4,
    FailedToGenerateKey = 5,
    FailedToExportPublicKey = 6,
    FailedToEncodePublicKey = 7,
    FailedToImportKey = 8,
    InvalidCertificate = 9,
    FailedToImportCertificate = 10,
    FailedToRemoveCertificate = 11,
    KeyNotFound = 12,
    UnknownKeyType = 13,
    FailedToGetKeyId = 14,
    FailedToReadAttribute = 15,
    FailedToWriteAttribute = 16,
    FailedToParseKeyPermissions = 17,
    UnexpectedSigningScheme = 18,
    KeyDoesNotSupportSigningScheme = 19,
    FailedToSignFailedToDigest = 20,
    FailedToSignFailedToAddPrefix = 21,
    FailedToSignFailedToGetSignatureLength = 22,
    FailedToSign = 23,
    FailedToSignBadSignatureLength = 24,
    FailedToDerEncode = 25,
    InputTooLong = 26,
    FailedToListKeys = 27,
    FailedToRemovePrivateKey = 28,
    FailedToRemovePublicKey = 29,
    FailedToRemoveObjects = 30,
    FailedToCreateSpki = 31,
    FailedToGetPkcs11Id = 32,
    FailedToSearchForObjects = 33,
    Pkcs11SessionFailure = 34,
    BadKeyParams = 35,
    UnexpectedFindResult = 36,
    FailedToDecodeKeyAttributes = 37,
    FailedToRetrieveMechanismList = 38,
    FailedToParseKey = 39,
    FailedToGetIssuerName = 40,
    FailedToGetSubjectName = 41,
    FailedToGetSerialNumber = 42,
    FailedToParsePkcs12 = 43,
    InvalidPkcs12 = 44,
    Pkcs12WrongPassword = 45,
    Pkcs12InvalidMac = 46,
    FailedToMakeCertNickname = 47,
    AlreadyExists = 48,
}

impl Error {
    /// `kMaxValue`, which is `kAlreadyExists`.
    pub const MAX_VALUE: Error = Error::AlreadyExists;
}

/// `kcer::Token`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Token {
    User,
    Device,
}

impl Token {
    /// `kMaxValue`, which is `kDevice`.
    pub const MAX_VALUE: Token = Token::Device;
}

/// `kcer::TokenInfo`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenInfo {
    /// `pkcs11_id`.
    pub pkcs11_id: u32,
    /// `token_name`.
    pub token_name: String,
    /// `module_name`.
    pub module_name: String,
}

/// `kcer::KeyType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyType {
    Rsa,
    Ecc,
}

/// `kcer::RsaModulusLength`. The values are the key lengths in bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RsaModulusLength {
    K1024 = 1024,
    K2048 = 2048,
    K4096 = 4096,
}

/// `kcer::EllipticCurve`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EllipticCurve {
    P256,
}

/// `kcer::SigningScheme`. The values are the `SSL_SIGN_*` values of the
/// TLS signature schemes (RFC 8446). The BoringSSL header is not in this tree,
/// so these values are not compared with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SigningScheme {
    RsaPkcs1Sha1 = 0x0201,
    RsaPkcs1Sha256 = 0x0401,
    RsaPkcs1Sha384 = 0x0501,
    RsaPkcs1Sha512 = 0x0601,
    EcdsaSecp256r1Sha256 = 0x0403,
    EcdsaSecp384r1Sha384 = 0x0503,
    EcdsaSecp521r1Sha512 = 0x0603,
    RsaPssRsaeSha256 = 0x0804,
    RsaPssRsaeSha384 = 0x0805,
    RsaPssRsaeSha512 = 0x0806,
}

/// `kcer::PublicKey`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKey {
    token: Token,
    pkcs11_id: Pkcs11Id,
    pub_key_spki: PublicKeySpki,
}

impl PublicKey {
    /// `PublicKey(Token, Pkcs11Id, PublicKeySpki)`.
    pub fn new(token: Token, pkcs11_id: Pkcs11Id, pub_key_spki: PublicKeySpki) -> Self {
        Self {
            token,
            pkcs11_id,
            pub_key_spki,
        }
    }

    /// `PublicKey::GetToken`.
    pub fn get_token(&self) -> Token {
        self.token
    }

    /// `PublicKey::GetPkcs11Id`.
    pub fn get_pkcs11_id(&self) -> &Pkcs11Id {
        &self.pkcs11_id
    }

    /// `PublicKey::GetSpki`.
    pub fn get_spki(&self) -> &PublicKeySpki {
        &self.pub_key_spki
    }
}

/// `kcer::KeyInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyInfo {
    /// `is_hardware_backed`.
    pub is_hardware_backed: bool,
    /// `key_type`.
    pub key_type: KeyType,
    /// `supported_signing_schemes`.
    pub supported_signing_schemes: Vec<SigningScheme>,
    /// `nickname`.
    pub nickname: Option<String>,
}

/// The `scoped_refptr<const Cert>` of C++.
pub type CertRef = Arc<Cert>;

/// `kcer::Cert`.
#[derive(Debug)]
pub struct Cert {
    token: Token,
    pkcs11_id: Pkcs11Id,
    nickname: String,
    x509_cert: Arc<dyn X509Certificate>,
}

impl Cert {
    /// `Cert(Token, Pkcs11Id, std::string, scoped_refptr<net::X509Certificate>)`.
    pub fn new(
        token: Token,
        pkcs11_id: Pkcs11Id,
        nickname: String,
        x509_cert: Arc<dyn X509Certificate>,
    ) -> Self {
        Self {
            token,
            pkcs11_id,
            nickname,
            x509_cert,
        }
    }

    /// `Cert::GetToken`.
    pub fn get_token(&self) -> Token {
        self.token
    }

    /// `Cert::GetPkcs11Id`.
    pub fn get_pkcs11_id(&self) -> &Pkcs11Id {
        &self.pkcs11_id
    }

    /// `Cert::GetNickname`.
    pub fn get_nickname(&self) -> &str {
        &self.nickname
    }

    /// `Cert::GetX509Cert`.
    pub fn get_x509_cert(&self) -> Arc<dyn X509Certificate> {
        self.x509_cert.clone()
    }
}

/// `kcer::PrivateKeyHandle`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrivateKeyHandle {
    /// `token_`. Not set if the handle has no token yet.
    token: Option<Token>,
    /// `pkcs11_id_`.
    pkcs11_id: Pkcs11Id,
    /// `pub_key_spki_`.
    pub_key_spki: PublicKeySpki,
}

impl PrivateKeyHandle {
    /// `PrivateKeyHandle(const PublicKey&)`.
    pub fn from_public_key(public_key: &PublicKey) -> Self {
        Self {
            token: Some(public_key.get_token()),
            pkcs11_id: public_key.get_pkcs11_id().clone(),
            pub_key_spki: PublicKeySpki::default(),
        }
    }

    /// `PrivateKeyHandle(const Cert&)`.
    pub fn from_cert(cert: &Cert) -> Self {
        Self {
            token: Some(cert.get_token()),
            pkcs11_id: cert.get_pkcs11_id().clone(),
            pub_key_spki: PublicKeySpki::default(),
        }
    }

    /// `PrivateKeyHandle(Token, PublicKeySpki)`.
    pub fn new_with_token(token: Token, pub_key_spki: PublicKeySpki) -> Self {
        Self {
            token: Some(token),
            pkcs11_id: Pkcs11Id::default(),
            pub_key_spki,
        }
    }

    /// `PrivateKeyHandle(PublicKeySpki)`. Without a token.
    pub fn from_spki(pub_key_spki: PublicKeySpki) -> Self {
        Self {
            token: None,
            pkcs11_id: Pkcs11Id::default(),
            pub_key_spki,
        }
    }

    /// `PrivateKeyHandle(Token, PrivateKeyHandle&&)`. Takes the id and the SPKI
    /// of `other`.
    ///
    /// # Panics
    ///
    /// Panics if `other` already has a token (`CHECK` in C++).
    pub fn with_token(token: Token, other: PrivateKeyHandle) -> Self {
        assert!(other.token.is_none(), "CHECK(!other.token_.has_value())");
        Self {
            token: Some(token),
            pkcs11_id: other.pkcs11_id,
            pub_key_spki: other.pub_key_spki,
        }
    }

    /// `PrivateKeyHandle::GetTokenInternal`.
    pub fn get_token_internal(&self) -> Option<Token> {
        self.token
    }

    /// `PrivateKeyHandle::GetPkcs11IdInternal`.
    pub fn get_pkcs11_id_internal(&self) -> &Pkcs11Id {
        &self.pkcs11_id
    }

    /// `PrivateKeyHandle::GetSpkiInternal`.
    pub fn get_spki_internal(&self) -> &PublicKeySpki {
        &self.pub_key_spki
    }

    /// `PrivateKeyHandle::SetPkcs11IdInternal`.
    pub fn set_pkcs11_id_internal(&mut self, pkcs11_id: Pkcs11Id) {
        self.pkcs11_id = pkcs11_id;
    }
}

/// `Kcer::StatusCallback`.
pub type StatusCallback = Box<dyn FnOnce(Result<(), Error>)>;
/// `Kcer::GenerateKeyCallback`.
pub type GenerateKeyCallback = Box<dyn FnOnce(Result<PublicKey, Error>)>;
/// `Kcer::ImportKeyCallback`.
pub type ImportKeyCallback = Box<dyn FnOnce(Result<PublicKey, Error>)>;
/// `Kcer::ExportPkcs12Callback`.
pub type ExportPkcs12Callback = Box<dyn FnOnce(Result<CertDer, Error>)>;
/// `Kcer::ListKeysCallback`.
pub type ListKeysCallback = Box<dyn FnOnce(Vec<PublicKey>, BTreeMap<Token, Error>)>;
/// `Kcer::ListCertsCallback`.
pub type ListCertsCallback = Box<dyn FnOnce(Vec<CertRef>, BTreeMap<Token, Error>)>;
/// `Kcer::DoesKeyExistCallback`.
pub type DoesKeyExistCallback = Box<dyn FnOnce(Result<bool, Error>)>;
/// `Kcer::SignCallback`.
pub type SignCallback = Box<dyn FnOnce(Result<Signature, Error>)>;
/// `Kcer::GetAvailableTokensCallback`.
pub type GetAvailableTokensCallback = Box<dyn FnOnce(BTreeSet<Token>)>;
/// `Kcer::GetTokenInfoCallback`.
pub type GetTokenInfoCallback = Box<dyn FnOnce(Result<TokenInfo, Error>)>;
/// `Kcer::GetKeyInfoCallback`.
pub type GetKeyInfoCallback = Box<dyn FnOnce(Result<KeyInfo, Error>)>;
/// `Kcer::GetKeyPermissionsCallback`. `P` is `chaps::KeyPermissions`.
pub type GetKeyPermissionsCallback<P> = Box<dyn FnOnce(Result<Option<P>, Error>)>;
/// `Kcer::GetCertProvisioningProfileIdCallback`.
pub type GetCertProvisioningProfileIdCallback = Box<dyn FnOnce(Result<Option<String>, Error>)>;
/// `Kcer::GetBrowserEnterpriseClientCertTagCallback`.
pub type GetBrowserEnterpriseClientCertTagCallback = Box<dyn FnOnce(Result<bool, Error>)>;

/// `kcer::Kcer`: the interface of the Kcer service.
pub trait Kcer {
    /// `chaps::KeyPermissions`, a message that is not in this tree.
    type KeyPermissions;

    /// `Kcer::AddObserver`. The callback runs when the observed state changes.
    fn add_observer(&mut self, callback: Box<dyn Fn()>) -> Subscription;

    /// `Kcer::GenerateRsaKey`.
    fn generate_rsa_key(
        &mut self,
        token: Token,
        modulus_length_bits: RsaModulusLength,
        hardware_backed: bool,
        callback: GenerateKeyCallback,
    );

    /// `Kcer::GenerateEcKey`.
    fn generate_ec_key(
        &mut self,
        token: Token,
        curve: EllipticCurve,
        hardware_backed: bool,
        callback: GenerateKeyCallback,
    );

    /// `Kcer::ImportKey`.
    fn import_key(
        &mut self,
        token: Token,
        pkcs8_private_key_info_der: Pkcs8PrivateKeyInfoDer,
        callback: ImportKeyCallback,
    );

    /// `Kcer::ImportCertFromBytes`.
    fn import_cert_from_bytes(&mut self, token: Token, cert_der: CertDer, callback: StatusCallback);

    /// `Kcer::ImportX509Cert`.
    fn import_x509_cert(
        &mut self,
        token: Token,
        cert: Arc<dyn X509Certificate>,
        callback: StatusCallback,
    );

    /// `Kcer::ImportPkcs12Cert`.
    fn import_pkcs12_cert(
        &mut self,
        token: Token,
        pkcs12_blob: Pkcs12Blob,
        password: String,
        hardware_backed: bool,
        mark_as_migrated: bool,
        callback: StatusCallback,
    );

    /// `Kcer::ExportPkcs12Cert`.
    fn export_pkcs12_cert(&mut self, cert: CertRef, callback: ExportPkcs12Callback);

    /// `Kcer::RemoveKeyAndCerts`.
    fn remove_key_and_certs(&mut self, key: PrivateKeyHandle, callback: StatusCallback);

    /// `Kcer::RemoveCert`.
    fn remove_cert(&mut self, cert: CertRef, callback: StatusCallback);

    /// `Kcer::ListKeys`.
    fn list_keys(&mut self, tokens: BTreeSet<Token>, callback: ListKeysCallback);

    /// `Kcer::ListCerts`.
    fn list_certs(&mut self, tokens: BTreeSet<Token>, callback: ListCertsCallback);

    /// `Kcer::DoesPrivateKeyExist`.
    fn does_private_key_exist(&mut self, key: PrivateKeyHandle, callback: DoesKeyExistCallback);

    /// `Kcer::Sign`.
    fn sign(
        &mut self,
        key: PrivateKeyHandle,
        signing_scheme: SigningScheme,
        data: DataToSign,
        callback: SignCallback,
    );

    /// `Kcer::SignRsaPkcs1Raw`.
    fn sign_rsa_pkcs1_raw(
        &mut self,
        key: PrivateKeyHandle,
        digest_with_prefix: DigestWithPrefix,
        callback: SignCallback,
    );

    /// `Kcer::GetAvailableTokens`.
    fn get_available_tokens(&mut self, callback: GetAvailableTokensCallback);

    /// `Kcer::GetTokenInfo`.
    fn get_token_info(&mut self, token: Token, callback: GetTokenInfoCallback);

    /// `Kcer::GetKeyInfo`.
    fn get_key_info(&mut self, key: PrivateKeyHandle, callback: GetKeyInfoCallback);

    /// `Kcer::GetKeyPermissions`.
    fn get_key_permissions(
        &mut self,
        key: PrivateKeyHandle,
        callback: GetKeyPermissionsCallback<Self::KeyPermissions>,
    );

    /// `Kcer::GetCertProvisioningProfileId`.
    fn get_cert_provisioning_profile_id(
        &mut self,
        key: PrivateKeyHandle,
        callback: GetCertProvisioningProfileIdCallback,
    );

    /// `Kcer::GetBrowserEnterpriseClientCertTag`.
    fn get_browser_enterprise_client_cert_tag(
        &mut self,
        key: PrivateKeyHandle,
        callback: GetBrowserEnterpriseClientCertTagCallback,
    );

    /// `Kcer::SetKeyNickname`.
    fn set_key_nickname(
        &mut self,
        key: PrivateKeyHandle,
        nickname: String,
        callback: StatusCallback,
    );

    /// `Kcer::SetKeyPermissions`.
    fn set_key_permissions(
        &mut self,
        key: PrivateKeyHandle,
        key_permissions: Self::KeyPermissions,
        callback: StatusCallback,
    );

    /// `Kcer::SetCertProvisioningProfileId`.
    fn set_cert_provisioning_profile_id(
        &mut self,
        key: PrivateKeyHandle,
        profile_id: String,
        callback: StatusCallback,
    );

    /// `Kcer::SetBrowserEnterpriseClientCertTag`.
    fn set_browser_enterprise_client_cert_tag(
        &mut self,
        key: PrivateKeyHandle,
        callback: StatusCallback,
    );
}
