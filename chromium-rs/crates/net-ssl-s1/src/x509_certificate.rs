// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/x509_certificate.h` as an interface.
//!
//! The `.cc` file is not in this slice. Its parsing and its BoringSSL calls are
//! not ported. So [`X509Certificate`] is a trait, and the caller supplies the
//! implementation. The types and the inline accessors of the header are here.
//! The `CRYPTO_BUFFER` of BoringSSL is the trait [`CryptoBuffer`], and the
//! `bssl::SignatureAlgorithm` enum is [`SignatureAlgorithm`], which holds the
//! BoringSSL value.

use std::fmt::Debug;
use std::sync::Arc;

use chromium_base::time::Time;

/// The name of a certificate subject or issuer. Declared in
/// `net/cert/x509_cert_types.h`, which has no crate yet. Only the fields are
/// here, and the parser is not ported.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CertPrincipal {
    pub common_name: String,
    pub locality_name: String,
    pub state_or_province_name: String,
    pub country_name: String,
    pub organization_names: Vec<String>,
    pub organization_unit_names: Vec<String>,
}

/// A BoringSSL `CRYPTO_BUFFER`, which holds the DER bytes of a certificate.
/// The implementation is elsewhere.
pub trait CryptoBuffer: Debug + Send + Sync {
    /// The bytes of the buffer.
    fn bytes(&self) -> &[u8];
}

/// A BoringSSL `bssl::SignatureAlgorithm`, held as its value. The BoringSSL
/// enum has no crate, and the values are the `SSL_SIGN_*` constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SignatureAlgorithm(pub u16);

/// The type of the public key of a certificate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PublicKeyType {
    #[default]
    Unknown,
    Rsa,
    Ecdsa,
}

/// The certificate formats. A bitwise OR of these values is a format set.
pub const FORMAT_SINGLE_CERTIFICATE: i32 = 1 << 0;
pub const FORMAT_PEM_CERT_SEQUENCE: i32 = 1 << 1;
pub const FORMAT_PKCS7: i32 = 1 << 2;
pub const FORMAT_AUTO: i32 = FORMAT_SINGLE_CERTIFICATE | FORMAT_PEM_CERT_SEQUENCE | FORMAT_PKCS7;

/// Options for the unsafe certificate constructors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnsafeCreateOptions {
    pub printable_string_is_utf8: bool,
}

/// How PrintableString values are parsed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PrintableStringParseMode {
    #[default]
    Default = 0,
    AllowAscii = 1,
    AsUtf8Hack = 2,
}

/// A list of certificates, as `CertificateList` in C++.
pub type CertificateList = Vec<Arc<dyn X509Certificate>>;

/// An X.509 certificate with its chain. The implementation is elsewhere.
///
/// The C++ getters take a const object. Here the test setters take `&mut self`,
/// since Rust cannot change a shared value without interior mutability. The
/// C++ `const_cast` is the same change without the check.
pub trait X509Certificate: Debug + Send + Sync {
    /// The serial number, as DER bytes.
    fn serial_number(&self) -> &[u8];
    /// The subject name.
    fn subject(&self) -> &CertPrincipal;
    /// The issuer name.
    fn issuer(&self) -> &CertPrincipal;
    /// The start of the validity period.
    fn valid_start(&self) -> Time;
    /// The end of the validity period.
    fn valid_expiry(&self) -> Time;
    /// The signature algorithm, if it is known.
    fn signature_algorithm(&self) -> Option<SignatureAlgorithm>;
    /// Sets the start of the validity period. For tests only.
    fn set_valid_start_for_testing(&mut self, time: Time);
    /// Sets the end of the validity period. For tests only.
    fn set_valid_expiry_for_testing(&mut self, time: Time);
    /// The DER bytes of the certificate itself.
    fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer>;
    /// All the buffers, the certificate first, then the intermediates.
    fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>];
    /// The intermediate certificates, which are all buffers after the first.
    fn intermediate_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
        self.cert_buffers().get(1..).unwrap_or(&[])
    }
    /// Returns true if the certificate and `other` have the same DER bytes.
    /// The chain is not compared.
    fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool;
    /// Returns true if the certificate and `other` have the same DER bytes and
    /// the same intermediates.
    fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool;
    /// Returns true if the certificate has expired at the current time.
    fn has_expired(&self) -> bool;
    /// Returns true if `hostname` matches the certificate's names.
    fn verify_name_match(&self, hostname: &str) -> bool;
}
