// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/x509_util_nss.{h,cc}`: certificate conversion and
//! nicknames for NSS certificates.
//!
//! NSS is a third-party library and is not in any crate. The NSS calls that this
//! file makes are the [`NssLibrary`] trait, and the NSS certificate and slot
//! are the traits [`NssCertificate`] and [`NssSlot`]. The logic around the calls
//! is ported here.
//!
//! `CERTName` is a plain struct, [`CertName`], because the logic reads its
//! relative distinguished names directly.

use std::ptr;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::time::Time;
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use net_cert_s3::x509_util::crypto_buffer_as_span;
use net_cert_s4::cert_type::CertType;
use net_ssl_s1::x509_certificate::{
    CertificateList, CryptoBuffer, UnsafeCreateOptions, X509Certificate,
};

/// `SHA256HashValue`.
pub type Sha256HashValue = [u8; 32];

/// The UPN OID, `1.3.6.1.4.1.311.20.2.3` (Microsoft UPN) in DER content form.
pub const UPN_OID: [u8; 10] = [0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x14, 0x02, 0x03];

/// An NSS certificate, `CERTCertificate`. Its DER bytes and names are read here.
pub trait NssCertificate {
    /// `derCert`: the DER encoding of the certificate.
    fn der_cert(&self) -> &[u8];

    /// `derSubject`: the DER encoding of the subject name.
    fn der_subject(&self) -> &[u8];

    /// `subject`: the decoded subject name.
    fn subject(&self) -> &CertName;

    /// `issuer`: the decoded issuer name.
    fn issuer(&self) -> &CertName;

    /// `slot`: the token that holds the certificate, if any.
    fn slot(&self) -> Option<&dyn NssSlot>;
}

/// A reference-counted NSS certificate. `ScopedCERTCertificate` in C++.
pub type ScopedCertificate = Rc<dyn NssCertificate>;

/// `ScopedCERTCertificateList`.
pub type ScopedCertificateList = Vec<ScopedCertificate>;

/// A PKCS#11 slot, `PK11SlotInfo`.
pub trait NssSlot {
    /// `PK11_IsInternalKeySlot`.
    fn is_internal_key_slot(&self) -> bool;

    /// `PK11_GetTokenName`.
    fn token_name(&self) -> Vec<u8>;
}

/// A relative distinguished name attribute, `CERTAVA`. The value is the DER
/// encoding, as NSS stores it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ava {
    /// `CERT_GetAVATag`.
    pub tag: AvaTag,
    /// `value`: the encoded value.
    pub value: Vec<u8>,
}

/// The OID tags of attributes that this file looks for. `CERT_GetAVATag` returns
/// one of these, or `Other` for any other attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvaTag {
    CommonName,
    OrganizationName,
    OrganizationalUnitName,
    Other,
}

/// A relative distinguished name, `CERTRDN`: a set of attributes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rdn {
    pub avas: Vec<Ava>,
}

/// A distinguished name, `CERTName`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CertName {
    pub rdns: Vec<Rdn>,
}

/// A general name in a subject alternative name extension, `CERTGeneralName`,
/// as far as this file reads them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GeneralName {
    /// `certRFC822Name`: the bytes of the name.
    Rfc822(Vec<u8>),
    /// `certOtherName`: the OID and the DER encoding of the name.
    OtherName { oid: Vec<u8>, name: Vec<u8> },
    /// Any other name type.
    Other,
}

/// The NSS calls of this file. An implementation wraps the NSS library. The
/// certificate database and the key slots are behind it.
pub trait NssLibrary {
    /// `crypto::EnsureNSSInit` followed by `NSS_IsInitialized`.
    fn ensure_initialized(&self) -> bool;

    /// `CERT_NewTempCertificate` with a copy of `der`, in the default
    /// certificate database. Returns `None` on failure.
    fn new_temp_certificate(&self, der: &[u8]) -> Option<ScopedCertificate>;

    /// `CERT_DecodeAVAValue`: the decoded value, or `None` if it does not
    /// decode.
    fn decode_ava_value(&self, value: &[u8]) -> Option<Vec<u8>>;

    /// `SEC_CertNicknameConflict` in the default certificate database: true if
    /// the nickname is used by a certificate with another subject.
    fn nickname_conflict(&self, nickname: &[u8], subject_der: &[u8]) -> bool;

    /// `PK11_FindPrivateKeyFromCert` and `PK11_GetPrivateKeyNickname`: the
    /// nickname of the private key of `cert` in `slot`, if it has one.
    fn private_key_nickname(
        &self,
        cert: &dyn NssCertificate,
        slot: &dyn NssSlot,
    ) -> Option<Vec<u8>>;

    /// `CERT_MakeCANickname`.
    fn ca_nickname(&self, cert: &dyn NssCertificate) -> Vec<u8>;

    /// `CERT_GetFirstEmailAddress`.
    fn first_email_address(&self, cert: &dyn NssCertificate) -> Option<Vec<u8>>;

    /// `CERT_GetCertTimes`: the validity period, or `None` on failure.
    fn cert_times(&self, cert: &dyn NssCertificate) -> Option<(Time, Time)>;

    /// `CERT_FindCertExtension` for the subject alternative name: the encoded
    /// extension value, or `None` if the certificate has no such extension.
    fn find_subject_alt_name_extension(&self, cert: &dyn NssCertificate) -> Option<Vec<u8>>;

    /// `CERT_DecodeAltNameExtension`: the general names, in order, or `None`
    /// if the extension does not decode.
    fn decode_alt_name_extension(&self, extension: &[u8]) -> Option<Vec<GeneralName>>;

    /// `SEC_QuickDERDecodeItem` with `SEC_UTF8StringTemplate`: the string
    /// bytes, or `None` if `der` is not a UTF-8 string.
    fn decode_utf8_string(&self, der: &[u8]) -> Option<Vec<u8>>;
}

/// `x509_util::SECItemAsSpan`. An NSS `SECItem` is a byte string.
pub fn secitem_as_span(item: &[u8]) -> &[u8] {
    item
}

/// `x509_util::CERTCertificateAsSpan`: the DER encoding of `nss_cert`.
pub fn cert_certificate_as_span(nss_cert: &dyn NssCertificate) -> &[u8] {
    secitem_as_span(nss_cert.der_cert())
}

/// `IsSameCertificate(CERTCertificate*, CERTCertificate*)`: the same object, or
/// the same DER encoding.
pub fn is_same_certificate(a: &dyn NssCertificate, b: &dyn NssCertificate) -> bool {
    if ptr::addr_eq(a, b) {
        return true;
    }
    cert_certificate_as_span(a) == cert_certificate_as_span(b)
}

/// `IsSameCertificate(CERTCertificate*, const X509Certificate*)`.
pub fn is_same_certificate_with_x509(a: &dyn NssCertificate, b: &dyn X509Certificate) -> bool {
    is_same_certificate_with_crypto_buffer(a, b.cert_buffer().as_ref())
}

/// `IsSameCertificate(const X509Certificate*, CERTCertificate*)`.
pub fn is_same_x509_with_certificate(a: &dyn X509Certificate, b: &dyn NssCertificate) -> bool {
    is_same_certificate_with_x509(b, a)
}

/// `IsSameCertificate(CERTCertificate*, const CRYPTO_BUFFER*)`.
pub fn is_same_certificate_with_crypto_buffer(
    a: &dyn NssCertificate,
    b: &dyn CryptoBuffer,
) -> bool {
    cert_certificate_as_span(a) == crypto_buffer_as_span(b)
}

/// `IsSameCertificate(const CRYPTO_BUFFER*, CERTCertificate*)`.
pub fn is_same_crypto_buffer_with_certificate(
    a: &dyn CryptoBuffer,
    b: &dyn NssCertificate,
) -> bool {
    is_same_certificate_with_crypto_buffer(b, a)
}

/// `CreateCERTCertificateFromBytes`. Returns `None` if NSS is not initialized or
/// the DER does not parse.
pub fn create_cert_certificate_from_bytes(
    nss: &dyn NssLibrary,
    data: &[u8],
) -> Option<ScopedCertificate> {
    if !nss.ensure_initialized() {
        return None;
    }
    nss.new_temp_certificate(data)
}

/// `CreateCERTCertificateFromX509Certificate`.
pub fn create_cert_certificate_from_x509_certificate(
    nss: &dyn NssLibrary,
    cert: &dyn X509Certificate,
) -> Option<ScopedCertificate> {
    create_cert_certificate_from_bytes(nss, crypto_buffer_as_span(cert.cert_buffer().as_ref()))
}

/// `CreateCERTCertificateListFromX509Certificate` with an
/// `InvalidIntermediateBehavior`. An invalid intermediate is skipped when
/// `fail_on_invalid_intermediate` is false, and fails the whole list when it is
/// true.
pub fn create_cert_certificate_list_from_x509_certificate(
    nss: &dyn NssLibrary,
    cert: &dyn X509Certificate,
    fail_on_invalid_intermediate: bool,
) -> ScopedCertificateList {
    let mut nss_chain: ScopedCertificateList = Vec::new();
    let Some(nss_cert) = create_cert_certificate_from_x509_certificate(nss, cert) else {
        return Vec::new();
    };
    nss_chain.push(nss_cert);
    for intermediate in cert.intermediate_buffers() {
        match create_cert_certificate_from_bytes(nss, crypto_buffer_as_span(intermediate.as_ref()))
        {
            Some(nss_intermediate) => nss_chain.push(nss_intermediate),
            None => {
                if fail_on_invalid_intermediate {
                    return Vec::new();
                }
                // C++ logs "error parsing intermediate" and goes on.
            }
        }
    }
    nss_chain
}

/// `CreateCERTCertificateListFromX509Certificate(cert)`, with
/// `InvalidIntermediateBehavior::kFail`.
pub fn create_cert_certificate_list_from_x509_certificate_failing(
    nss: &dyn NssLibrary,
    cert: &dyn X509Certificate,
) -> ScopedCertificateList {
    create_cert_certificate_list_from_x509_certificate(nss, cert, true)
}

/// `DupCERTCertificate`: a new reference to the same certificate.
pub fn dup_cert_certificate(cert: &ScopedCertificate) -> ScopedCertificate {
    Rc::clone(cert)
}

/// `DupCERTCertificateList`.
pub fn dup_cert_certificate_list(certs: &ScopedCertificateList) -> ScopedCertificateList {
    certs.iter().map(dup_cert_certificate).collect()
}

/// `GetDEREncoded`: the DER bytes, or `None` if the certificate has none.
pub fn get_der_encoded(cert: &dyn NssCertificate) -> Option<Vec<u8>> {
    if cert.der_cert().is_empty() {
        return None;
    }
    Some(cert_certificate_as_span(cert).to_vec())
}

/// `CalculateFingerprint256`: the SHA-256 of the DER encoding. `primitives` is
/// the SHA-256 implementation.
pub fn calculate_fingerprint256(
    primitives: &dyn Primitives,
    cert: &dyn NssCertificate,
) -> Sha256HashValue {
    debug_assert!(!cert.der_cert().is_empty());
    sha256(primitives, cert_certificate_as_span(cert))
}

/// `DecodeAVAValue`: the decoded value of `ava`, or empty if it does not decode.
fn decode_ava_value(nss: &dyn NssLibrary, ava: &Ava) -> Vec<u8> {
    nss.decode_ava_value(&ava.value).unwrap_or_default()
}

/// `GetUniqueNicknameForSlot`: `nickname`, with a number added until no other
/// certificate with another subject uses it. A token prefix is added for
/// non-internal slots.
fn get_unique_nickname_for_slot(
    nss: &dyn NssLibrary,
    nickname: &[u8],
    subject_der: &[u8],
    slot: Option<&dyn NssSlot>,
) -> Vec<u8> {
    let mut index: i32 = 2;
    let mut new_name = nickname.to_vec();
    let mut token_name: Vec<u8> = Vec::new();

    let Some(slot) = slot else {
        return new_name;
    };

    let mut temp_nickname = new_name.clone();
    if !slot.is_internal_key_slot() {
        token_name = slot.token_name();
        token_name.push(b':');
        temp_nickname = [token_name.as_slice(), new_name.as_slice()].concat();
    }
    while nss.nickname_conflict(&temp_nickname, subject_der) {
        // StringPrintf("%s #%d", nickname, index++)
        new_name = [nickname, format!(" #{index}").as_bytes()].concat();
        index += 1;
        temp_nickname = [token_name.as_slice(), new_name.as_slice()].concat();
    }
    new_name
}

/// `GetDefaultNickname`: the nickname for a new certificate, by its type.
fn get_default_nickname(
    nss: &dyn NssLibrary,
    nss_cert: &dyn NssCertificate,
    cert_type: CertType,
) -> Vec<u8> {
    if cert_type == CertType::User {
        if let Some(slot) = nss_cert.slot() {
            if let Some(private_key_nickname) = nss.private_key_nickname(nss_cert, slot) {
                return private_key_nickname;
            }
        }
    }

    match cert_type {
        CertType::Ca => nss.ca_nickname(nss_cert),
        CertType::User => {
            let mut subject_name = get_cert_name_display_name(nss, nss_cert.subject());
            if subject_name.is_empty() {
                if let Some(email) = nss.first_email_address(nss_cert) {
                    subject_name = email;
                }
            }
            // StringPrintf("%s's %s ID", subject, issuer)
            [
                subject_name.as_slice(),
                b"'s ",
                get_cert_name_display_name(nss, nss_cert.issuer()).as_slice(),
                b" ID",
            ]
            .concat()
        }
        CertType::Server => get_cert_name_display_name(nss, nss_cert.subject()),
        CertType::Other => Vec::new(),
    }
}

/// `GetDefaultUniqueNickname`: the default nickname, made unique in `slot`.
pub fn get_default_unique_nickname(
    nss: &dyn NssLibrary,
    nss_cert: &dyn NssCertificate,
    cert_type: CertType,
    slot: Option<&dyn NssSlot>,
) -> Vec<u8> {
    get_unique_nickname_for_slot(
        nss,
        &get_default_nickname(nss, nss_cert, cert_type),
        nss_cert.der_subject(),
        slot,
    )
}

/// `GetCERTNameDisplayName`: the common name, else the organization, else the
/// organizational unit. Empty if none of them is present.
pub fn get_cert_name_display_name(nss: &dyn NssLibrary, name: &CertName) -> Vec<u8> {
    let mut ou_ava: Option<&Ava> = None;
    let mut o_ava: Option<&Ava> = None;
    for rdn in &name.rdns {
        for ava in &rdn.avas {
            match ava.tag {
                AvaTag::CommonName => return decode_ava_value(nss, ava),
                AvaTag::OrganizationName => {
                    if o_ava.is_none() {
                        o_ava = Some(ava);
                    }
                }
                AvaTag::OrganizationalUnitName => {
                    if ou_ava.is_none() {
                        ou_ava = Some(ava);
                    }
                }
                AvaTag::Other => {}
            }
        }
    }
    if let Some(ava) = o_ava {
        return decode_ava_value(nss, ava);
    }
    if let Some(ava) = ou_ava {
        return decode_ava_value(nss, ava);
    }
    Vec::new()
}

/// `GetRFC822SubjectAltNames`: the rfc822Name entries of the subject
/// alternative name. Empty if there is no such extension.
pub fn get_rfc822_subject_alt_names(
    nss: &dyn NssLibrary,
    cert_handle: &dyn NssCertificate,
) -> Vec<Vec<u8>> {
    let Some(extension) = nss.find_subject_alt_name_extension(cert_handle) else {
        return Vec::new();
    };
    let Some(names) = nss.decode_alt_name_extension(&extension) else {
        return Vec::new();
    };
    names
        .into_iter()
        .filter_map(|name| match name {
            GeneralName::Rfc822(bytes) => Some(bytes),
            _ => None,
        })
        .collect()
}

/// `GetUPNSubjectAltNames`: the UTF-8 values of the UPN other names in the
/// subject alternative name. Empty if there is no such extension.
pub fn get_upn_subject_alt_names(
    nss: &dyn NssLibrary,
    cert_handle: &dyn NssCertificate,
) -> Vec<Vec<u8>> {
    let Some(extension) = nss.find_subject_alt_name_extension(cert_handle) else {
        return Vec::new();
    };
    let Some(names) = nss.decode_alt_name_extension(&extension) else {
        return Vec::new();
    };
    let mut upns = Vec::new();
    for name in names {
        if let GeneralName::OtherName { oid, name } = name {
            if secitem_as_span(&oid) == UPN_OID {
                if let Some(decoded) = nss.decode_utf8_string(&name) {
                    upns.push(decoded);
                }
            }
        }
    }
    upns
}

/// `GetValidityTimes`: the not-before and not-after times, or `None` if NSS
/// cannot read them.
pub fn get_validity_times(nss: &dyn NssLibrary, cert: &dyn NssCertificate) -> Option<(Time, Time)> {
    nss.cert_times(cert)
}

/// The `X509Certificate` calls of this file that are not in any crate yet: the
/// constructors from buffers and the PEM encoding. `net-ssl-s1` has the trait
/// `X509Certificate` but not these calls.
pub trait X509Certificates {
    /// `X509Certificate::CreateFromBufferUnsafeOptions`. Returns `None` where
    /// C++ returns a null `scoped_refptr`.
    fn create_from_buffer_unsafe_options(
        &self,
        cert_handle: Arc<dyn CryptoBuffer>,
        intermediates: Vec<Arc<dyn CryptoBuffer>>,
        options: UnsafeCreateOptions,
    ) -> Option<Arc<dyn X509Certificate>>;

    /// `X509Certificate::CreateCertificateListFromBytes`. `format` is a set of
    /// the `FORMAT_*` values of `net-ssl-s1`.
    fn create_certificate_list_from_bytes(&self, data: &[u8], format: i32) -> CertificateList;

    /// `X509Certificate::GetPEMEncodedFromDER`: the PEM text, or `None` on
    /// failure.
    fn get_pem_encoded_from_der(&self, der: &[u8]) -> Option<String>;
}

/// `mozilla_security_manager::ImportUserCert`, from
/// `net/third_party/mozilla_security_manager/nsNSSCertificateDB.h`.
pub trait MozillaSecurityManager {
    /// Imports `cert` as a user certificate into `preferred_slot`, or the
    /// default slot if it is `None`. Returns the `SECStatus` of NSS.
    fn import_user_cert(
        &self,
        cert: &dyn NssCertificate,
        preferred_slot: Option<&dyn NssSlot>,
    ) -> i32;
}

/// A DER buffer, `CRYPTO_BUFFER`. The BoringSSL pool is not in any crate.
#[derive(Debug)]
struct DerCryptoBuffer(Vec<u8>);

impl CryptoBuffer for DerCryptoBuffer {
    fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// `x509_util::CreateCryptoBuffer(span)`.
fn create_crypto_buffer(data: &[u8]) -> Arc<dyn CryptoBuffer> {
    Arc::new(DerCryptoBuffer(data.to_vec()))
}

/// `CreateX509CertificateFromCERTCertificate(nss_cert, nss_chain, options)`.
/// Returns `None` if the certificate or an intermediate is null or has no DER
/// encoding, or if the `X509Certificate` constructor fails.
pub fn create_x509_certificate_from_cert_certificate_with_chain_and_options(
    x509: &dyn X509Certificates,
    nss_cert: Option<&dyn NssCertificate>,
    nss_chain: &[Option<&dyn NssCertificate>],
    options: UnsafeCreateOptions,
) -> Option<Arc<dyn X509Certificate>> {
    let nss_cert = nss_cert.filter(|cert| !cert.der_cert().is_empty())?;
    let cert_handle = create_crypto_buffer(cert_certificate_as_span(nss_cert));
    let mut intermediates = Vec::with_capacity(nss_chain.len());
    for &intermediate in nss_chain {
        let intermediate = intermediate.filter(|cert| !cert.der_cert().is_empty())?;
        intermediates.push(create_crypto_buffer(cert_certificate_as_span(intermediate)));
    }
    x509.create_from_buffer_unsafe_options(cert_handle, intermediates, options)
}

/// `CreateX509CertificateFromCERTCertificate(nss_cert, nss_chain)`, with the
/// default `UnsafeCreateOptions`.
pub fn create_x509_certificate_from_cert_certificate_with_chain(
    x509: &dyn X509Certificates,
    nss_cert: Option<&dyn NssCertificate>,
    nss_chain: &[Option<&dyn NssCertificate>],
) -> Option<Arc<dyn X509Certificate>> {
    create_x509_certificate_from_cert_certificate_with_chain_and_options(
        x509,
        nss_cert,
        nss_chain,
        UnsafeCreateOptions::default(),
    )
}

/// `CreateX509CertificateFromCERTCertificate(cert)`: a certificate without an
/// intermediate chain.
pub fn create_x509_certificate_from_cert_certificate(
    x509: &dyn X509Certificates,
    nss_cert: Option<&dyn NssCertificate>,
) -> Option<Arc<dyn X509Certificate>> {
    create_x509_certificate_from_cert_certificate_with_chain(x509, nss_cert, &[])
}

/// `CreateX509CertificateListFromCERTCertificates`. Returns an empty list if any
/// certificate cannot be converted.
pub fn create_x509_certificate_list_from_cert_certificates(
    x509: &dyn X509Certificates,
    certs: &ScopedCertificateList,
) -> CertificateList {
    let mut result = Vec::with_capacity(certs.len());
    for cert in certs {
        let Some(x509_cert) = create_x509_certificate_from_cert_certificate(x509, Some(&**cert))
        else {
            return Vec::new();
        };
        result.push(x509_cert);
    }
    result
}

/// `CreateCERTCertificateListFromBytes`. Returns an empty list if the bytes do
/// not parse or any certificate cannot be converted.
pub fn create_cert_certificate_list_from_bytes(
    nss: &dyn NssLibrary,
    x509: &dyn X509Certificates,
    data: &[u8],
    format: i32,
) -> ScopedCertificateList {
    let certs = x509.create_certificate_list_from_bytes(data, format);
    let mut nss_chain = Vec::with_capacity(certs.len());
    for cert in &certs {
        let Some(nss_cert) = create_cert_certificate_from_x509_certificate(nss, &**cert) else {
            return Vec::new();
        };
        nss_chain.push(nss_cert);
    }
    nss_chain
}

/// `GetPEMEncoded`: the PEM text of the certificate, or `None` if it has no DER
/// encoding or the PEM encoding fails.
pub fn get_pem_encoded(x509: &dyn X509Certificates, cert: &dyn NssCertificate) -> Option<String> {
    if cert.der_cert().is_empty() {
        return None;
    }
    x509.get_pem_encoded_from_der(cert_certificate_as_span(cert))
}

/// `ImportUserCert(cert, preferred_slot)`. Returns the `SECStatus` of the
/// security manager.
pub fn import_user_cert(
    manager: &dyn MozillaSecurityManager,
    cert: &dyn NssCertificate,
    preferred_slot: Option<&dyn NssSlot>,
) -> i32 {
    manager.import_user_cert(cert, preferred_slot)
}

#[cfg(test)]
mod tests;
