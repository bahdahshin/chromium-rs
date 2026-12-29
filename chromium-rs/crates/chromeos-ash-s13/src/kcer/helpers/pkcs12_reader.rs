// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/helpers/pkcs12_reader.h` and `.cc`.
//!
//! `Pkcs12Reader` reads PKCS#12 files, X.509 certificates and NSS slots. Those
//! are BoringSSL and NSS objects, which are not in this tree. The calls that
//! the C++ makes on them are the trait [`Pkcs12Library`], and the status codes,
//! the order of the checks and the byte handling are ported here.
//!
//! The C++ `Pkcs12Reader` has virtual methods so that tests can replace it. The
//! Rust reader is generic over the library instead.
//!
//! X.509 objects that the C++ holds with `bssl::UniquePtr` are the associated
//! type [`Pkcs12Library::X509`]. Names are returned as owned bytes, where the
//! C++ returns a span that is valid as long as the certificate lives. A label
//! that is not UTF-8 is converted with `String::from_utf8_lossy`, since the
//! label becomes a `String`.

use crate::kcer::helpers::key_helper::{
    get_ec_public_key_bytes, is_key_ec_type, is_key_rsa_type, make_pkcs11_id_for_ec_key,
    secitem_to_bytes, EcKey, PKey,
};
use crate::kcer::CertDer;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use net_ssl_s1::x509_certificate::X509Certificate;

/// `kcer::internal::Pkcs12ReaderStatusCode`. The values are the C++ values.
/// The value 35 is not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pkcs12ReaderStatusCode {
    Success = 0,
    CreateKeyFailed = 1,
    CertificateDataMissed = 2,
    CreateCertFailed = 3,
    KeyDataMissed = 4,
    KeyExtractionFailed = 5,
    ChapsSessionMissed = 6,
    Pkcs12CertDerMissed = 7,
    Pkcs12CertDerFailed = 8,
    Pkcs12CertIssuerNameMissed = 9,
    Pkcs12CertIssuerDerNameFailed = 10,
    Pkcs12CertSubjectNameMissed = 11,
    Pkcs12CertSubjectNameDerFailed = 12,
    Pkcs12CertSerialNumberMissed = 13,
    Pkcs12CertSerialNumberDerFailed = 14,
    KeyAttrDataMissing = 15,
    FailureDuringCertImport = 16,
    FailedToParsePkcs12Data = 17,
    MissedPkcs12Data = 18,
    Pkcs12LabelCreationFailed = 19,
    Pkcs12FindCertsWithSubjectFailed = 20,
    Pkcs12NoValidCertificatesFound = 21,
    Pkcs12NoNicknamesWasExtracted = 22,
    Pkcs12ReachedMaxAttemptForUniqueness = 23,
    Pkcs12MissedNickname = 24,
    MissedSlotInfo = 25,
    Pkcs12NotSupportedKeyType = 26,
    Pkcs12CnExtractionFailed = 27,
    EcKeyExtractionFailed = 28,
    RsaCkaIdExtractionFailed = 29,
    PKeyExtractionFailed = 30,
    RsaKeyExtractionFailed = 31,
    Pkcs12RsaModulusEmpty = 32,
    EcKeyBytesEmpty = 33,
    EcCkaIdExtractionFailed = 34,
    Pkcs12WrongPassword = 36,
    Pkcs12InvalidMac = 37,
    Pkcs12InvalidFile = 38,
    Pkcs12UnsupportedFile = 39,
    AlreadyExists = 40,
}

/// `Pkcs12ReaderCertSearchType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pkcs12ReaderCertSearchType {
    /// `kDerType`: the key is found with `PK11_FindKeyByDERCert`.
    DerType,
    /// `kPlainType`: the key is found with `PK11_FindPrivateKeyFromCert`.
    PlainType,
}

/// `kcer::internal::CertData`: a certificate that is ready to be imported.
#[derive(Debug)]
pub struct CertData<X> {
    /// `x509`.
    pub x509: X,
    /// `nickname`.
    pub nickname: String,
    /// `cert_der`.
    pub cert_der: CertDer,
}

/// `kcer::internal::KeyData`: a private key, and its PKCS#11 id.
#[derive(Debug)]
pub struct KeyData<K> {
    /// `key`. Not set if there is no key.
    pub key: Option<K>,
    /// `cka_id_value`.
    pub cka_id_value: Vec<u8>,
}

impl<K> Default for KeyData<K> {
    fn default() -> Self {
        Self {
            key: None,
            cka_id_value: Vec::new(),
        }
    }
}

/// The reason of a PKCS#8 error, as the BoringSSL error queue gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pkcs8Reason {
    /// `PKCS8_R_INCORRECT_PASSWORD`.
    IncorrectPassword,
    /// `PKCS8_R_MISSING_MAC`.
    MissingMac,
    /// `PKCS8_R_BAD_PKCS12_DATA`.
    BadPkcs12Data,
    /// `PKCS8_R_BAD_PKCS12_VERSION`.
    BadPkcs12Version,
    /// `PKCS8_R_PKCS12_PUBLIC_KEY_INTEGRITY_NOT_SUPPORTED`.
    PublicKeyIntegrityNotSupported,
    /// Any other PKCS#8 reason.
    Other,
}

/// The error of [`Pkcs12Library::parse_pkcs12`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pkcs12ParseError {
    /// The error is from another library than PKCS#8, or there is no key.
    NotPkcs8Library,
    /// A PKCS#8 error with its reason.
    Pkcs8(Pkcs8Reason),
}

/// The result of `X509_get_issuer_name` or `X509_get_subject_name` with
/// `X509_NAME_get0_der`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameDer {
    /// The certificate has no such name (the name pointer is null).
    NoName,
    /// `X509_NAME_get0_der` failed.
    DerFailed,
    /// The DER bytes of the name.
    Der(Vec<u8>),
}

/// The result of `X509_NAME_get_text_by_NID` for the common name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameText {
    /// The certificate has no subject name.
    NoSubject,
    /// The common name could not be read.
    CnFailed,
    /// The common name, as the bytes of the text.
    Cn(Vec<u8>),
}

/// The BoringSSL, NSS and X.509 calls of `Pkcs12Reader`. `X509` is `X509*`,
/// `PKey` is `EVP_PKEY` and `Slot` is `PK11SlotInfo`.
pub trait Pkcs12Library {
    /// `X509*`.
    type X509;
    /// `EVP_PKEY`.
    type PKey: PKey;
    /// `PK11SlotInfo*`.
    type Slot;

    /// The SHA-1 primitive for the PKCS#11 id of EC keys.
    fn obsolete_primitives(&self) -> &dyn ObsoletePrimitives;

    /// `PKCS12_get_key_and_certs` with `CBS_init`. On success, returns the key
    /// and the certificates. Returns the BoringSSL error otherwise.
    fn parse_pkcs12(
        &self,
        pkcs12_data: &[u8],
        password: &str,
    ) -> Result<(Self::PKey, Vec<Self::X509>), Pkcs12ParseError>;

    /// `i2d_X509`: the DER encoding of `cert`, `None` if it fails or is empty.
    fn i2d_x509(&self, cert: &Self::X509) -> Option<Vec<u8>>;

    /// `X509_get_issuer_name` with `X509_NAME_get0_der`.
    fn issuer_name_der(&self, cert: &Self::X509) -> NameDer;

    /// `X509_get_subject_name` with `X509_NAME_get0_der`.
    fn subject_name_der(&self, cert: &Self::X509) -> NameDer;

    /// `i2d_ASN1_INTEGER` of the serial number. `None` if it fails.
    fn serial_number_der(&self, cert: &Self::X509) -> Option<Vec<u8>>;

    /// `X509_alias_get0`: the alias of the certificate, if it has one.
    fn alias(&self, cert: &Self::X509) -> Option<Vec<u8>>;

    /// `X509_NAME_get_text_by_NID` with `NID_commonName`, the full text.
    fn subject_common_name(&self, cert: &Self::X509) -> NameText;

    /// `PK11_FindRawCertsWithSubject`: the DER certificates in `slot` with the
    /// subject `subject_der`. `None` if the search fails.
    fn find_raw_certs_with_subject(
        &self,
        slot: &Self::Slot,
        subject_der: &[u8],
    ) -> Option<Vec<Vec<u8>>>;

    /// `PK11_FindCertsFromNickname`, as `IsCertWithNicknameInSlots` reads it:
    /// true if the search returns a list.
    fn find_certs_from_nickname(&self, nickname: &str) -> bool;

    /// `PK11_FindKeyByDERCert` or `PK11_FindPrivateKeyFromCert`, for the
    /// certificate `cert` in `slot`: true if a private key is found.
    fn does_key_for_cert_exist(
        &self,
        slot: &Self::Slot,
        cert_type: Pkcs12ReaderCertSearchType,
        cert: &dyn X509Certificate,
    ) -> bool;

    /// `EVP_PKEY_get0_RSA` and `RSA_get0_n`. `None` if the key is not an RSA
    /// key. `Some(None)` if the modulus is null.
    fn rsa_key_modulus(&self, key: &Self::PKey) -> Option<Option<Vec<u8>>>;

    /// `EVP_PKEY_get0_EC_KEY`. `None` if there is no EC key.
    fn ec_key<'a>(&'a self, key: &'a Self::PKey) -> Option<&'a dyn EcKey>;

    /// `PK11_MakeIDFromPubKey` with the modulus, then `SECItemToBytes`'s input.
    /// `None` if it fails.
    fn make_id_from_pub_key_nss(&self, modulus: &[u8]) -> Option<Vec<u8>>;

    /// `X509_get_pubkey`. `None` if the certificate has no public key.
    fn x509_public_key(&self, cert: &Self::X509) -> Option<Self::PKey>;

    /// `EVP_PKEY_cmp` with the result 1, which means the keys are equal.
    fn pkey_equal(&self, key: &Self::PKey, other: &Self::PKey) -> bool;

    /// `d2i_X509`. `None` if the DER data cannot be parsed.
    fn d2i_x509(&self, der: &[u8]) -> Option<Self::X509>;

    /// `PK11_FindCertFromDERCert`: true if `cert` is in `slot`.
    fn is_cert_in_slot(&self, slot: &Self::Slot, cert: &dyn X509Certificate) -> bool;
}

/// The size of the buffer that `GetLabel` gives `X509_NAME_get_text_by_NID`.
const CN_BUFFER_SIZE: usize = 512;

/// The common name as `GetLabel` reads it from its buffer: at most
/// `CN_BUFFER_SIZE - 1` bytes, up to the first NUL byte.
fn cn_as_c_string(text: &[u8]) -> &[u8] {
    let limited = text.get(..CN_BUFFER_SIZE - 1).unwrap_or(text);
    let end = limited
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(limited.len());
    limited.get(..end).unwrap_or(&[])
}

/// `BignumToBytes`. The big-endian bytes of `bignum`, without leading zeros.
/// Empty for a null or zero number.
pub fn bignum_to_bytes(bignum: Option<&[u8]>) -> Vec<u8> {
    bignum.map(<[u8]>::to_vec).unwrap_or_default()
}

/// `kcer::internal::Pkcs12Reader`.
pub struct Pkcs12Reader<L: Pkcs12Library> {
    library: L,
}

impl<L: Pkcs12Library> Pkcs12Reader<L> {
    /// `Pkcs12Reader()`. The C++ initialises NSS here, which is not done.
    pub fn new(library: L) -> Self {
        Self { library }
    }

    /// The library that the reader uses.
    pub fn library(&self) -> &L {
        &self.library
    }

    /// `Pkcs12Reader::GetPkcs12KeyAndCerts`.
    pub fn get_pkcs12_key_and_certs(
        &self,
        pkcs12_data: &[u8],
        password: &str,
    ) -> Result<(L::PKey, Vec<L::X509>), Pkcs12ReaderStatusCode> {
        if pkcs12_data.is_empty() {
            return Err(Pkcs12ReaderStatusCode::MissedPkcs12Data);
        }
        self.library
            .parse_pkcs12(pkcs12_data, password)
            .map_err(|error| match error {
                Pkcs12ParseError::NotPkcs8Library => {
                    Pkcs12ReaderStatusCode::FailedToParsePkcs12Data
                }
                Pkcs12ParseError::Pkcs8(reason) => match reason {
                    Pkcs8Reason::IncorrectPassword => Pkcs12ReaderStatusCode::Pkcs12WrongPassword,
                    Pkcs8Reason::MissingMac => Pkcs12ReaderStatusCode::Pkcs12InvalidMac,
                    Pkcs8Reason::BadPkcs12Data => Pkcs12ReaderStatusCode::Pkcs12InvalidFile,
                    Pkcs8Reason::BadPkcs12Version | Pkcs8Reason::PublicKeyIntegrityNotSupported => {
                        Pkcs12ReaderStatusCode::Pkcs12UnsupportedFile
                    }
                    Pkcs8Reason::Other => Pkcs12ReaderStatusCode::FailedToParsePkcs12Data,
                },
            })
    }

    /// `Pkcs12Reader::GetDerEncodedCert`. The DER encoding of `cert`.
    pub fn get_der_encoded_cert(
        &self,
        cert: Option<&L::X509>,
    ) -> Result<Vec<u8>, Pkcs12ReaderStatusCode> {
        let cert = cert.ok_or(Pkcs12ReaderStatusCode::CertificateDataMissed)?;
        match self.library.i2d_x509(cert) {
            Some(der) if !der.is_empty() => Ok(der),
            _ => Err(Pkcs12ReaderStatusCode::Pkcs12CertDerFailed),
        }
    }

    /// `Pkcs12Reader::GetIssuerNameDer`.
    pub fn get_issuer_name_der(
        &self,
        cert: Option<&L::X509>,
    ) -> Result<Vec<u8>, Pkcs12ReaderStatusCode> {
        let cert = cert.ok_or(Pkcs12ReaderStatusCode::CertificateDataMissed)?;
        match self.library.issuer_name_der(cert) {
            NameDer::NoName => Err(Pkcs12ReaderStatusCode::Pkcs12CertIssuerNameMissed),
            NameDer::DerFailed => Err(Pkcs12ReaderStatusCode::Pkcs12CertIssuerDerNameFailed),
            NameDer::Der(der) => Ok(der),
        }
    }

    /// `Pkcs12Reader::GetSubjectNameDer`.
    pub fn get_subject_name_der(
        &self,
        cert: Option<&L::X509>,
    ) -> Result<Vec<u8>, Pkcs12ReaderStatusCode> {
        let cert = cert.ok_or(Pkcs12ReaderStatusCode::CertificateDataMissed)?;
        match self.library.subject_name_der(cert) {
            NameDer::NoName => Err(Pkcs12ReaderStatusCode::Pkcs12CertSubjectNameMissed),
            NameDer::DerFailed => Err(Pkcs12ReaderStatusCode::Pkcs12CertSubjectNameDerFailed),
            NameDer::Der(der) => Ok(der),
        }
    }

    /// `Pkcs12Reader::FindRawCertsWithSubject`. The DER certificates in `slot`
    /// with the subject `required_subject_name`.
    pub fn find_raw_certs_with_subject(
        &self,
        slot: Option<&L::Slot>,
        required_subject_name: &[u8],
    ) -> Result<Vec<Vec<u8>>, Pkcs12ReaderStatusCode> {
        let slot = slot.ok_or(Pkcs12ReaderStatusCode::MissedSlotInfo)?;
        if required_subject_name.is_empty() {
            return Err(Pkcs12ReaderStatusCode::Pkcs12CertSubjectNameMissed);
        }
        self.library
            .find_raw_certs_with_subject(slot, required_subject_name)
            .ok_or(Pkcs12ReaderStatusCode::Pkcs12FindCertsWithSubjectFailed)
    }

    /// `Pkcs12Reader::GetSerialNumberDer`.
    pub fn get_serial_number_der(
        &self,
        cert: Option<&L::X509>,
    ) -> Result<Vec<u8>, Pkcs12ReaderStatusCode> {
        let cert = cert.ok_or(Pkcs12ReaderStatusCode::CertificateDataMissed)?;
        self.library
            .serial_number_der(cert)
            .ok_or(Pkcs12ReaderStatusCode::Pkcs12CertSerialNumberDerFailed)
    }

    /// `Pkcs12Reader::GetLabel`. The alias of the certificate, or else its
    /// common name. A label that is not UTF-8 is converted lossily.
    pub fn get_label(&self, cert: Option<&L::X509>) -> Result<String, Pkcs12ReaderStatusCode> {
        let cert = cert.ok_or(Pkcs12ReaderStatusCode::CertificateDataMissed)?;
        if let Some(alias) = self.library.alias(cert) {
            return Ok(String::from_utf8_lossy(&alias).into_owned());
        }
        match self.library.subject_common_name(cert) {
            NameText::NoSubject => Err(Pkcs12ReaderStatusCode::Pkcs12CertSubjectNameMissed),
            NameText::CnFailed => Err(Pkcs12ReaderStatusCode::Pkcs12CnExtractionFailed),
            NameText::Cn(text) => Ok(String::from_utf8_lossy(cn_as_c_string(&text)).into_owned()),
        }
    }

    /// `Pkcs12Reader::IsCertWithNicknameInSlots`.
    pub fn is_cert_with_nickname_in_slots(
        &self,
        nickname: &str,
    ) -> Result<bool, Pkcs12ReaderStatusCode> {
        if nickname.is_empty() {
            return Err(Pkcs12ReaderStatusCode::Pkcs12MissedNickname);
        }
        Ok(self.library.find_certs_from_nickname(nickname))
    }

    /// `Pkcs12Reader::DoesKeyForCertExist`.
    pub fn does_key_for_cert_exist(
        &self,
        slot: Option<&L::Slot>,
        cert_type: Pkcs12ReaderCertSearchType,
        cert: Option<&dyn X509Certificate>,
    ) -> Pkcs12ReaderStatusCode {
        let Some(cert) = cert else {
            return Pkcs12ReaderStatusCode::CertificateDataMissed;
        };
        let Some(slot) = slot else {
            return Pkcs12ReaderStatusCode::MissedSlotInfo;
        };
        if self.library.does_key_for_cert_exist(slot, cert_type, cert) {
            Pkcs12ReaderStatusCode::Success
        } else {
            Pkcs12ReaderStatusCode::KeyDataMissed
        }
    }

    /// `Pkcs12Reader::EnrichKeyData`. Fills in the PKCS#11 id of the key.
    pub fn enrich_key_data(&self, key_data: &mut KeyData<L::PKey>) -> Pkcs12ReaderStatusCode {
        let Some(key) = key_data.key.as_ref() else {
            return Pkcs12ReaderStatusCode::KeyDataMissed;
        };
        if is_key_rsa_type(Some(key)) {
            let Some(modulus) = self.library.rsa_key_modulus(key) else {
                return Pkcs12ReaderStatusCode::RsaKeyExtractionFailed;
            };
            let modulus_bytes = bignum_to_bytes(modulus.as_deref());
            if modulus_bytes.is_empty() {
                return Pkcs12ReaderStatusCode::Pkcs12RsaModulusEmpty;
            }
            let cka_id = self.library.make_id_from_pub_key_nss(&modulus_bytes);
            key_data.cka_id_value = secitem_to_bytes(cka_id.as_deref());
            if key_data.cka_id_value.is_empty() {
                return Pkcs12ReaderStatusCode::RsaCkaIdExtractionFailed;
            }
            return Pkcs12ReaderStatusCode::Success;
        }
        if is_key_ec_type(Some(key)) {
            let Some(ec_key) = self.library.ec_key(key) else {
                return Pkcs12ReaderStatusCode::EcKeyExtractionFailed;
            };
            let public_bytes = get_ec_public_key_bytes(Some(ec_key));
            if public_bytes.is_empty() {
                return Pkcs12ReaderStatusCode::EcKeyBytesEmpty;
            }
            key_data.cka_id_value =
                make_pkcs11_id_for_ec_key(self.library.obsolete_primitives(), &public_bytes);
            if key_data.cka_id_value.is_empty() {
                return Pkcs12ReaderStatusCode::EcCkaIdExtractionFailed;
            }
            return Pkcs12ReaderStatusCode::Success;
        }
        Pkcs12ReaderStatusCode::Pkcs12NotSupportedKeyType
    }

    /// `Pkcs12Reader::CheckRelation`. `Ok(())` if `cert` holds the public key
    /// of `key_data`. The C++ gives `kPkcs12NoValidCertificatesFound` and
    /// `is_related` false for a different key, which is `Err` here.
    pub fn check_relation(
        &self,
        key_data: &KeyData<L::PKey>,
        cert: Option<&L::X509>,
    ) -> Result<(), Pkcs12ReaderStatusCode> {
        let key = key_data
            .key
            .as_ref()
            .ok_or(Pkcs12ReaderStatusCode::KeyDataMissed)?;
        let cert = cert.ok_or(Pkcs12ReaderStatusCode::CertificateDataMissed)?;
        let public_key = self
            .library
            .x509_public_key(cert)
            .ok_or(Pkcs12ReaderStatusCode::PKeyExtractionFailed)?;
        if !(is_key_rsa_type(Some(key)) || is_key_ec_type(Some(key))) {
            return Err(Pkcs12ReaderStatusCode::Pkcs12NotSupportedKeyType);
        }
        if self.library.pkey_equal(key, &public_key) {
            Ok(())
        } else {
            Err(Pkcs12ReaderStatusCode::Pkcs12NoValidCertificatesFound)
        }
    }

    /// `Pkcs12Reader::GetCertFromDerData`.
    pub fn get_cert_from_der_data(&self, der: &[u8]) -> Result<L::X509, Pkcs12ReaderStatusCode> {
        if der.is_empty() {
            return Err(Pkcs12ReaderStatusCode::Pkcs12NoValidCertificatesFound);
        }
        self.library
            .d2i_x509(der)
            .ok_or(Pkcs12ReaderStatusCode::CreateCertFailed)
    }

    /// `Pkcs12Reader::IsCertInSlot`.
    pub fn is_cert_in_slot(
        &self,
        slot: Option<&L::Slot>,
        cert: Option<&dyn X509Certificate>,
    ) -> Result<bool, Pkcs12ReaderStatusCode> {
        let cert = cert.ok_or(Pkcs12ReaderStatusCode::CertificateDataMissed)?;
        let slot = slot.ok_or(Pkcs12ReaderStatusCode::MissedSlotInfo)?;
        Ok(self.library.is_cert_in_slot(slot, cert))
    }
}

/// A fake [`Pkcs12Library`] for the tests of this crate. The C++ tests use
/// BoringSSL and NSS on real PKCS#12 files, which are not in this tree.
#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::kcer::helpers::key_helper::{EcKey, PKey, EVP_PKEY_EC, EVP_PKEY_RSA};
    use crypto_s1::primitives::{HashState, HmacState};
    use net_ssl_s1::x509_certificate::CryptoBuffer;
    use std::cell::RefCell;
    use std::sync::Arc;

    /// A certificate of the fake library.
    #[derive(Debug, Clone, Default)]
    pub(crate) struct FakeX509 {
        /// The DER encoding. Empty if `i2d` should fail.
        pub(crate) der: Vec<u8>,
        /// The subject DER. `None` for no subject.
        pub(crate) subject: Option<Vec<u8>>,
        /// The issuer DER, or `None` for no issuer.
        pub(crate) issuer: Option<Vec<u8>>,
        /// The alias, if any.
        pub(crate) alias: Option<Vec<u8>>,
        /// The common name, or `None` for a failure.
        pub(crate) common_name: Option<Vec<u8>>,
        /// The public key, if any.
        pub(crate) public_key: Option<FakePKey>,
    }

    /// A key of the fake library.
    #[derive(Debug, Clone)]
    pub(crate) struct FakePKey {
        /// `EVP_PKEY_base_id`.
        pub(crate) base_id: i32,
        /// The RSA modulus, see [`Pkcs12Library::rsa_key_modulus`].
        pub(crate) modulus: Option<Option<Vec<u8>>>,
        /// The EC key, if the key is an EC key.
        pub(crate) ec: Option<FakeEcKey>,
        /// An identity of the key, so that equal keys compare equal.
        pub(crate) identity: Vec<u8>,
    }

    impl PKey for FakePKey {
        fn base_id(&self) -> i32 {
            self.base_id
        }
    }

    /// An EC key of the fake library.
    #[derive(Debug, Clone)]
    pub(crate) struct FakeEcKey {
        /// The uncompressed public point, or `None`.
        pub(crate) public_point: Option<Vec<u8>>,
    }

    impl EcKey for FakeEcKey {
        fn public_point_uncompressed(&self) -> Option<Vec<u8>> {
            self.public_point.clone()
        }
        fn group_order_bits(&self) -> Option<usize> {
            None
        }
        fn private_key_bytes(&self) -> Option<Vec<u8>> {
            None
        }
        fn marshal_curve_name(&self) -> Option<Vec<u8>> {
            None
        }
    }

    /// The fake library. `parse` is what `parse_pkcs12` returns, and `slot_certs`
    /// are the certificates in the slot.
    pub(crate) struct FakeLibrary {
        pub(crate) parse: Result<(FakePKey, Vec<FakeX509>), Pkcs12ParseError>,
        pub(crate) slot_certs: Vec<Vec<u8>>,
        pub(crate) nickname_present: bool,
        pub(crate) key_in_slot: bool,
        pub(crate) make_id: RefCell<Vec<Vec<u8>>>,
    }

    impl FakeLibrary {
        pub(crate) fn new() -> Self {
            Self {
                parse: Err(Pkcs12ParseError::NotPkcs8Library),
                slot_certs: Vec::new(),
                nickname_present: false,
                key_in_slot: false,
                make_id: RefCell::new(Vec::new()),
            }
        }
    }

    /// SHA-1 from the reference implementation of `crypto-s1`, for the PKCS#11
    /// id of long EC points.
    #[derive(Clone, Default)]
    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            crypto_s1::reference::digest(crypto_s1::reference::Alg::Sha1, &self.data)
        }

        fn digest_size(&self) -> usize {
            20
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    /// The primitives of the fake library. Only SHA-1 is used.
    pub(crate) struct FakePrimitives;

    impl ObsoletePrimitives for FakePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1::default())
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    /// The fake library's `X509_NAME_get0_der` view of a name.
    fn name_der(name: &Option<Vec<u8>>) -> NameDer {
        match name {
            Some(der) => NameDer::Der(der.clone()),
            None => NameDer::NoName,
        }
    }

    impl Pkcs12Library for FakeLibrary {
        type X509 = FakeX509;
        type PKey = FakePKey;
        type Slot = ();

        fn obsolete_primitives(&self) -> &dyn ObsoletePrimitives {
            &FakePrimitives
        }

        fn parse_pkcs12(
            &self,
            _pkcs12_data: &[u8],
            _password: &str,
        ) -> Result<(FakePKey, Vec<FakeX509>), Pkcs12ParseError> {
            self.parse.clone()
        }

        fn i2d_x509(&self, cert: &FakeX509) -> Option<Vec<u8>> {
            if cert.der.is_empty() {
                None
            } else {
                Some(cert.der.clone())
            }
        }

        fn issuer_name_der(&self, cert: &FakeX509) -> NameDer {
            name_der(&cert.issuer)
        }

        fn subject_name_der(&self, cert: &FakeX509) -> NameDer {
            name_der(&cert.subject)
        }

        fn serial_number_der(&self, cert: &FakeX509) -> Option<Vec<u8>> {
            Some(cert.der.clone())
        }

        fn alias(&self, cert: &FakeX509) -> Option<Vec<u8>> {
            cert.alias.clone()
        }

        fn subject_common_name(&self, cert: &FakeX509) -> NameText {
            if cert.subject.is_none() {
                return NameText::NoSubject;
            }
            match &cert.common_name {
                Some(cn) => NameText::Cn(cn.clone()),
                None => NameText::CnFailed,
            }
        }

        fn find_raw_certs_with_subject(
            &self,
            _slot: &(),
            _subject_der: &[u8],
        ) -> Option<Vec<Vec<u8>>> {
            Some(self.slot_certs.clone())
        }

        fn find_certs_from_nickname(&self, _nickname: &str) -> bool {
            self.nickname_present
        }

        fn does_key_for_cert_exist(
            &self,
            _slot: &(),
            _cert_type: Pkcs12ReaderCertSearchType,
            _cert: &dyn X509Certificate,
        ) -> bool {
            self.key_in_slot
        }

        fn rsa_key_modulus(&self, key: &FakePKey) -> Option<Option<Vec<u8>>> {
            if key.base_id != EVP_PKEY_RSA {
                return None;
            }
            key.modulus.clone()
        }

        fn ec_key<'a>(&'a self, key: &'a FakePKey) -> Option<&'a dyn EcKey> {
            key.ec.as_ref().map(|ec| ec as &dyn EcKey)
        }

        fn make_id_from_pub_key_nss(&self, modulus: &[u8]) -> Option<Vec<u8>> {
            self.make_id.borrow_mut().push(modulus.to_vec());
            // The fake id is the modulus with its first byte moved to the end.
            let mut id = modulus.to_vec();
            if !id.is_empty() {
                id.rotate_left(1);
            }
            Some(id)
        }

        fn x509_public_key(&self, cert: &FakeX509) -> Option<FakePKey> {
            cert.public_key.clone()
        }

        fn pkey_equal(&self, key: &FakePKey, other: &FakePKey) -> bool {
            key.identity == other.identity
        }

        fn d2i_x509(&self, der: &[u8]) -> Option<FakeX509> {
            // The fake DER is the certificate's identity, with the subject
            // equal to the DER.
            if der.starts_with(b"bad") {
                return None;
            }
            Some(FakeX509 {
                der: der.to_vec(),
                subject: Some(der.to_vec()),
                ..FakeX509::default()
            })
        }

        fn is_cert_in_slot(&self, _slot: &(), cert: &dyn X509Certificate) -> bool {
            let der = cert.cert_buffer().bytes();
            self.slot_certs.iter().any(|slot_der| slot_der == der)
        }
    }

    /// An X.509 certificate for the slot tests, with only its DER bytes.
    #[derive(Debug)]
    pub(crate) struct FakeX509Certificate {
        buffer: Arc<dyn CryptoBuffer>,
        principal: net_ssl_s1::x509_certificate::CertPrincipal,
    }

    /// The DER bytes of a [`FakeX509Certificate`].
    #[derive(Debug)]
    struct FakeDer(Vec<u8>);

    impl CryptoBuffer for FakeDer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    impl FakeX509Certificate {
        /// A certificate with the DER bytes `der`.
        pub(crate) fn new(der: &[u8]) -> Self {
            Self {
                buffer: Arc::new(FakeDer(der.to_vec())),
                principal: net_ssl_s1::x509_certificate::CertPrincipal::default(),
            }
        }
    }

    impl X509Certificate for FakeX509Certificate {
        fn serial_number(&self) -> &[u8] {
            &[]
        }
        fn subject(&self) -> &net_ssl_s1::x509_certificate::CertPrincipal {
            &self.principal
        }
        fn issuer(&self) -> &net_ssl_s1::x509_certificate::CertPrincipal {
            &self.principal
        }
        fn valid_start(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::default()
        }
        fn valid_expiry(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::default()
        }
        fn signature_algorithm(&self) -> Option<net_ssl_s1::x509_certificate::SignatureAlgorithm> {
            None
        }
        fn set_valid_start_for_testing(&mut self, _time: chromium_base::time::Time) {}
        fn set_valid_expiry_for_testing(&mut self, _time: chromium_base::time::Time) {}
        fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
            &self.buffer
        }
        fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
            &[]
        }
        fn equals_excluding_chain(&self, _other: &dyn X509Certificate) -> bool {
            false
        }
        fn equals_including_chain(&self, _other: &dyn X509Certificate) -> bool {
            false
        }
        fn has_expired(&self) -> bool {
            false
        }
        fn verify_name_match(&self, _hostname: &str) -> bool {
            false
        }
    }

    /// An RSA key with `modulus`.
    pub(crate) fn rsa_key(modulus: Option<Vec<u8>>, identity: &[u8]) -> FakePKey {
        FakePKey {
            base_id: EVP_PKEY_RSA,
            modulus: Some(modulus),
            ec: None,
            identity: identity.to_vec(),
        }
    }

    /// An EC key with `public_point`.
    pub(crate) fn ec_key(public_point: Option<Vec<u8>>, identity: &[u8]) -> FakePKey {
        FakePKey {
            base_id: EVP_PKEY_EC,
            modulus: None,
            ec: Some(FakeEcKey { public_point }),
            identity: identity.to_vec(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{ec_key, rsa_key, FakeLibrary, FakeX509, FakeX509Certificate};
    use super::*;

    fn reader(library: FakeLibrary) -> Pkcs12Reader<FakeLibrary> {
        Pkcs12Reader::new(library)
    }

    fn key_data(key: Option<test_support::FakePKey>) -> KeyData<test_support::FakePKey> {
        KeyData {
            key,
            cka_id_value: Vec::new(),
        }
    }

    #[test]
    fn bignum_to_bytes_null_and_zero_are_empty() {
        assert!(bignum_to_bytes(None).is_empty());
        assert!(bignum_to_bytes(Some(&[])).is_empty());
    }

    #[test]
    fn bignum_to_bytes_keeps_the_value() {
        assert_eq!(bignum_to_bytes(Some(&[0x01, 0x02])), vec![0x01, 0x02]);
    }

    /// `MaxBigNumConvertedCorrectly`: the bytes of 0xFFFFFFFFFFFFFFFF. The
    /// C++ number comes from `BN_set_u64`, and [`bignum_to_bytes`] takes its
    /// bytes, so the input is the big-endian bytes of the number.
    #[test]
    fn max_bignum_converted_correctly() {
        assert_eq!(
            bignum_to_bytes(Some(&[0xFF; 8])),
            vec![0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]
        );
    }

    /// `BigNumWithFrontZerosConvertedCorrectly`: the number 0x100 has the bytes
    /// 0x01 0x00, without leading zeros.
    #[test]
    fn bignum_with_front_zeros_converted_correctly() {
        assert_eq!(bignum_to_bytes(Some(&[0x01, 0x00])), vec![0x01, 0x00]);
    }

    #[test]
    fn empty_pkcs12_data_is_missing() {
        let reader = reader(FakeLibrary::new());
        assert_eq!(
            reader.get_pkcs12_key_and_certs(&[], "pw").err(),
            Some(Pkcs12ReaderStatusCode::MissedPkcs12Data)
        );
    }

    #[test]
    fn pkcs8_errors_map_to_status_codes() {
        let cases = [
            (
                Pkcs12ParseError::Pkcs8(Pkcs8Reason::IncorrectPassword),
                Pkcs12ReaderStatusCode::Pkcs12WrongPassword,
            ),
            (
                Pkcs12ParseError::Pkcs8(Pkcs8Reason::MissingMac),
                Pkcs12ReaderStatusCode::Pkcs12InvalidMac,
            ),
            (
                Pkcs12ParseError::Pkcs8(Pkcs8Reason::BadPkcs12Data),
                Pkcs12ReaderStatusCode::Pkcs12InvalidFile,
            ),
            (
                Pkcs12ParseError::Pkcs8(Pkcs8Reason::BadPkcs12Version),
                Pkcs12ReaderStatusCode::Pkcs12UnsupportedFile,
            ),
            (
                Pkcs12ParseError::Pkcs8(Pkcs8Reason::PublicKeyIntegrityNotSupported),
                Pkcs12ReaderStatusCode::Pkcs12UnsupportedFile,
            ),
            (
                Pkcs12ParseError::Pkcs8(Pkcs8Reason::Other),
                Pkcs12ReaderStatusCode::FailedToParsePkcs12Data,
            ),
            (
                Pkcs12ParseError::NotPkcs8Library,
                Pkcs12ReaderStatusCode::FailedToParsePkcs12Data,
            ),
        ];
        for (parse_error, expected) in cases {
            let mut library = FakeLibrary::new();
            library.parse = Err(parse_error);
            let reader = reader(library);
            assert_eq!(
                reader.get_pkcs12_key_and_certs(&[1, 2, 3], "pw").err(),
                Some(expected),
                "{parse_error:?}"
            );
        }
    }

    #[test]
    fn pkcs12_success_returns_key_and_certs() {
        let mut library = FakeLibrary::new();
        library.parse = Ok((rsa_key(Some(vec![1]), b"k"), vec![FakeX509::default()]));
        let reader = reader(library);
        let (key, certs) = reader
            .get_pkcs12_key_and_certs(&[1, 2, 3], "pw")
            .expect("parsing succeeds");
        assert_eq!(key.identity, b"k".to_vec());
        assert_eq!(certs.len(), 1);
    }

    #[test]
    fn der_encoded_cert_null_and_failure() {
        let reader = reader(FakeLibrary::new());
        assert_eq!(
            reader.get_der_encoded_cert(None).err(),
            Some(Pkcs12ReaderStatusCode::CertificateDataMissed)
        );
        let empty = FakeX509::default();
        assert_eq!(
            reader.get_der_encoded_cert(Some(&empty)).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12CertDerFailed)
        );
        let cert = FakeX509 {
            der: vec![0x30, 0x00],
            ..FakeX509::default()
        };
        assert_eq!(
            reader.get_der_encoded_cert(Some(&cert)),
            Ok(vec![0x30, 0x00])
        );
    }

    #[test]
    fn issuer_and_subject_names() {
        let reader = reader(FakeLibrary::new());
        // A new certificate has empty issuer and subject names, which are
        // valid DER (an empty SEQUENCE). The C++ returns success for them.
        let new_cert = FakeX509 {
            issuer: Some(vec![0x30, 0x00]),
            subject: Some(vec![0x30, 0x00]),
            ..FakeX509::default()
        };
        assert_eq!(
            reader.get_issuer_name_der(Some(&new_cert)),
            Ok(vec![0x30, 0x00])
        );
        assert_eq!(
            reader.get_subject_name_der(Some(&new_cert)),
            Ok(vec![0x30, 0x00])
        );
        let cert = FakeX509 {
            issuer: None,
            subject: Some(vec![5]),
            ..FakeX509::default()
        };
        assert_eq!(
            reader.get_issuer_name_der(Some(&cert)).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12CertIssuerNameMissed)
        );
        assert_eq!(reader.get_subject_name_der(Some(&cert)), Ok(vec![5]));
        assert_eq!(
            reader.get_subject_name_der(None).err(),
            Some(Pkcs12ReaderStatusCode::CertificateDataMissed)
        );
        let no_issuer_der = FakeX509 {
            issuer: Some(vec![]),
            ..FakeX509::default()
        };
        assert_eq!(
            reader.get_issuer_name_der(Some(&no_issuer_der)),
            Ok(Vec::new())
        );
    }

    #[test]
    fn serial_number_der_of_new_certificate_succeeds() {
        let reader = reader(FakeLibrary::new());
        // A new certificate has no serial number set, the C++ still succeeds.
        let new_cert = FakeX509::default();
        assert!(reader.get_serial_number_der(Some(&new_cert)).is_ok());
    }

    #[test]
    fn find_raw_certs_checks_slot_and_subject() {
        let reader = reader(FakeLibrary::new());
        assert_eq!(
            reader.find_raw_certs_with_subject(None, &[1]).err(),
            Some(Pkcs12ReaderStatusCode::MissedSlotInfo)
        );
        assert_eq!(
            reader.find_raw_certs_with_subject(Some(&()), &[]).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12CertSubjectNameMissed)
        );
    }

    #[test]
    fn label_uses_alias_then_common_name() {
        let reader = reader(FakeLibrary::new());
        let aliased = FakeX509 {
            alias: Some(b"alias".to_vec()),
            ..FakeX509::default()
        };
        assert_eq!(reader.get_label(Some(&aliased)), Ok("alias".to_string()));

        let named = FakeX509 {
            subject: Some(vec![1]),
            common_name: Some(b"cn".to_vec()),
            ..FakeX509::default()
        };
        assert_eq!(reader.get_label(Some(&named)), Ok("cn".to_string()));

        let failed = FakeX509 {
            subject: Some(vec![1]),
            common_name: None,
            ..FakeX509::default()
        };
        assert_eq!(
            reader.get_label(Some(&failed)).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12CnExtractionFailed)
        );

        // A new certificate has an empty subject name and no common name. The
        // C++ gives CN extraction failed, and an empty label.
        let new_cert = FakeX509 {
            subject: Some(vec![0x30, 0x00]),
            ..FakeX509::default()
        };
        assert_eq!(
            reader.get_label(Some(&new_cert)).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12CnExtractionFailed)
        );

        let no_subject = FakeX509::default();
        assert_eq!(
            reader.get_label(Some(&no_subject)).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12CertSubjectNameMissed)
        );
    }

    #[test]
    fn label_common_name_is_cut_at_511_bytes() {
        let reader = reader(FakeLibrary::new());
        let long = FakeX509 {
            subject: Some(vec![1]),
            common_name: Some(vec![b'a'; 600]),
            ..FakeX509::default()
        };
        let label = reader.get_label(Some(&long)).expect("label is read");
        assert_eq!(label.len(), 511);
        let with_nul = FakeX509 {
            subject: Some(vec![1]),
            common_name: Some(b"ab\0cd".to_vec()),
            ..FakeX509::default()
        };
        assert_eq!(reader.get_label(Some(&with_nul)), Ok("ab".to_string()));
    }

    #[test]
    fn nickname_in_slots_needs_a_nickname() {
        let mut library = FakeLibrary::new();
        library.nickname_present = true;
        let reader = reader(library);
        assert_eq!(
            reader.is_cert_with_nickname_in_slots("").err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12MissedNickname)
        );
        assert_eq!(reader.is_cert_with_nickname_in_slots("name"), Ok(true));
    }

    #[test]
    fn enrich_rsa_key_data_uses_modulus() {
        let reader = reader(FakeLibrary::new());
        let mut data = key_data(Some(rsa_key(Some(vec![0x11, 0x22, 0x33]), b"k")));
        assert_eq!(
            reader.enrich_key_data(&mut data),
            Pkcs12ReaderStatusCode::Success
        );
        // The fake id rotates the modulus by one byte.
        assert_eq!(data.cka_id_value, vec![0x22, 0x33, 0x11]);
    }

    #[test]
    fn enrich_rsa_key_data_empty_modulus() {
        let reader = reader(FakeLibrary::new());
        let mut data = key_data(Some(rsa_key(None, b"k")));
        assert_eq!(
            reader.enrich_key_data(&mut data),
            Pkcs12ReaderStatusCode::Pkcs12RsaModulusEmpty
        );
        let mut empty = key_data(Some(rsa_key(Some(Vec::new()), b"k")));
        assert_eq!(
            reader.enrich_key_data(&mut empty),
            Pkcs12ReaderStatusCode::Pkcs12RsaModulusEmpty
        );
    }

    #[test]
    fn enrich_ec_key_data_hashes_long_points() {
        let reader = reader(FakeLibrary::new());
        let mut short = key_data(Some(ec_key(Some(vec![4, 1, 2]), b"k")));
        assert_eq!(
            reader.enrich_key_data(&mut short),
            Pkcs12ReaderStatusCode::Success
        );
        assert_eq!(short.cka_id_value, vec![4, 1, 2]);

        // A point longer than a SHA-1 digest gives the digest as the id.
        let point: Vec<u8> = (0..65u8).collect();
        let mut long = key_data(Some(ec_key(Some(point.clone()), b"k")));
        assert_eq!(
            reader.enrich_key_data(&mut long),
            Pkcs12ReaderStatusCode::Success
        );
        let expected = crypto_s1::reference::digest(crypto_s1::reference::Alg::Sha1, &point);
        assert_eq!(long.cka_id_value.len(), 20);
        assert_eq!(long.cka_id_value, expected);

        let mut empty = key_data(Some(ec_key(None, b"k")));
        assert_eq!(
            reader.enrich_key_data(&mut empty),
            Pkcs12ReaderStatusCode::EcKeyBytesEmpty
        );
    }

    #[test]
    fn enrich_without_key_or_of_unknown_type() {
        let reader = reader(FakeLibrary::new());
        let mut missing = key_data(None);
        assert_eq!(
            reader.enrich_key_data(&mut missing),
            Pkcs12ReaderStatusCode::KeyDataMissed
        );
        let mut other = key_data(Some(test_support::FakePKey {
            base_id: 0,
            modulus: None,
            ec: None,
            identity: Vec::new(),
        }));
        assert_eq!(
            reader.enrich_key_data(&mut other),
            Pkcs12ReaderStatusCode::Pkcs12NotSupportedKeyType
        );
    }

    #[test]
    fn check_relation_matches_public_key() {
        let mut library = FakeLibrary::new();
        library.parse = Ok((rsa_key(Some(vec![1]), b"same"), Vec::new()));
        let reader = reader(library);
        let data = key_data(Some(rsa_key(Some(vec![1]), b"same")));
        let related = FakeX509 {
            public_key: Some(rsa_key(Some(vec![1]), b"same")),
            ..FakeX509::default()
        };
        assert_eq!(reader.check_relation(&data, Some(&related)), Ok(()));

        let unrelated = FakeX509 {
            public_key: Some(rsa_key(Some(vec![1]), b"other")),
            ..FakeX509::default()
        };
        assert_eq!(
            reader.check_relation(&data, Some(&unrelated)).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12NoValidCertificatesFound)
        );
    }

    #[test]
    fn check_relation_common_errors() {
        let reader = reader(FakeLibrary::new());
        let data = key_data(Some(rsa_key(Some(vec![1]), b"k")));
        assert_eq!(
            reader
                .check_relation(&key_data(None), Some(&FakeX509::default()))
                .err(),
            Some(Pkcs12ReaderStatusCode::KeyDataMissed)
        );
        assert_eq!(
            reader.check_relation(&data, None).err(),
            Some(Pkcs12ReaderStatusCode::CertificateDataMissed)
        );
        assert_eq!(
            reader
                .check_relation(&data, Some(&FakeX509::default()))
                .err(),
            Some(Pkcs12ReaderStatusCode::PKeyExtractionFailed)
        );
        // A key of an unknown type, with a certificate that has a public key.
        let unknown = key_data(Some(test_support::FakePKey {
            base_id: 0,
            modulus: None,
            ec: None,
            identity: Vec::new(),
        }));
        let with_key = FakeX509 {
            public_key: Some(rsa_key(Some(vec![1]), b"k")),
            ..FakeX509::default()
        };
        assert_eq!(
            reader.check_relation(&unknown, Some(&with_key)).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12NotSupportedKeyType)
        );
    }

    #[test]
    fn cert_from_der_data() {
        let reader = reader(FakeLibrary::new());
        assert_eq!(
            reader.get_cert_from_der_data(&[]).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12NoValidCertificatesFound)
        );
        assert_eq!(
            reader.get_cert_from_der_data(b"bad").err(),
            Some(Pkcs12ReaderStatusCode::CreateCertFailed)
        );
        assert!(reader.get_cert_from_der_data(b"good").is_ok());
    }

    #[test]
    fn does_key_for_cert_exist_checks_arguments() {
        let mut library = FakeLibrary::new();
        library.key_in_slot = true;
        let reader = reader(library);
        let cert = FakeX509Certificate::new(b"cert");
        assert_eq!(
            reader.does_key_for_cert_exist(
                Some(&()),
                Pkcs12ReaderCertSearchType::DerType,
                Some(&cert)
            ),
            Pkcs12ReaderStatusCode::Success
        );
        assert_eq!(
            reader.does_key_for_cert_exist(Some(&()), Pkcs12ReaderCertSearchType::PlainType, None),
            Pkcs12ReaderStatusCode::CertificateDataMissed
        );
        assert_eq!(
            reader.does_key_for_cert_exist(
                None,
                Pkcs12ReaderCertSearchType::PlainType,
                Some(&cert)
            ),
            Pkcs12ReaderStatusCode::MissedSlotInfo
        );
        let mut missing = FakeLibrary::new();
        missing.key_in_slot = false;
        let reader = Pkcs12Reader::new(missing);
        assert_eq!(
            reader.does_key_for_cert_exist(
                Some(&()),
                Pkcs12ReaderCertSearchType::DerType,
                Some(&cert)
            ),
            Pkcs12ReaderStatusCode::KeyDataMissed
        );
    }

    #[test]
    fn serial_number_der_null_cert() {
        let reader = reader(FakeLibrary::new());
        assert_eq!(
            reader.get_serial_number_der(None).err(),
            Some(Pkcs12ReaderStatusCode::CertificateDataMissed)
        );
    }

    #[test]
    fn check_relation_ec_key_matches_public_key() {
        let mut library = FakeLibrary::new();
        library.parse = Ok((ec_key(Some(vec![4]), b"ec"), Vec::new()));
        let reader = reader(library);
        let data = key_data(Some(ec_key(Some(vec![4]), b"ec")));
        let related = FakeX509 {
            public_key: Some(ec_key(Some(vec![4]), b"ec")),
            ..FakeX509::default()
        };
        assert_eq!(reader.check_relation(&data, Some(&related)), Ok(()));

        // An RSA public key, and another EC key, are not related to the key.
        let rsa_cert = FakeX509 {
            public_key: Some(rsa_key(Some(vec![4]), b"rsa")),
            ..FakeX509::default()
        };
        assert_eq!(
            reader.check_relation(&data, Some(&rsa_cert)).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12NoValidCertificatesFound)
        );
        let other_ec = FakeX509 {
            public_key: Some(ec_key(Some(vec![4]), b"other")),
            ..FakeX509::default()
        };
        assert_eq!(
            reader.check_relation(&data, Some(&other_ec)).err(),
            Some(Pkcs12ReaderStatusCode::Pkcs12NoValidCertificatesFound)
        );
    }

    #[test]
    fn cert_in_slot_checks_arguments() {
        let mut library = FakeLibrary::new();
        library.slot_certs = vec![b"cert".to_vec()];
        let reader = reader(library);
        let present = FakeX509Certificate::new(b"cert");
        assert_eq!(reader.is_cert_in_slot(Some(&()), Some(&present)), Ok(true));
        let absent = FakeX509Certificate::new(b"other");
        assert_eq!(reader.is_cert_in_slot(Some(&()), Some(&absent)), Ok(false));
        assert_eq!(
            reader.is_cert_in_slot(None, Some(&present)).err(),
            Some(Pkcs12ReaderStatusCode::MissedSlotInfo)
        );
        assert_eq!(
            reader.is_cert_in_slot(Some(&()), None).err(),
            Some(Pkcs12ReaderStatusCode::CertificateDataMissed)
        );
    }
}
