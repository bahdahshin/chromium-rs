// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/components/certificate_provider/certificate_info.h` and `.cc`.

use std::sync::Arc;

use net_ssl_s1::x509_certificate::X509Certificate;

/// Holds all information of a certificate that must be synchronously available
/// to implement `net::SSLPrivateKey`.
///
/// The certificate is `None` where the C++ `scoped_refptr` is null, as in a
/// default-constructed value.
#[derive(Clone, Debug, Default)]
pub struct CertificateInfo {
    pub certificate: Option<Arc<dyn X509Certificate>>,
    /// The supported signature algorithms, using TLS 1.3's `SignatureScheme`
    /// values. See the `net::SSLPrivateKey` documentation for details.
    pub supported_algorithms: Vec<u16>,
}

impl PartialEq for CertificateInfo {
    /// Two values are equal when their certificates have the same DER bytes
    /// and their supported algorithms are equal. A value without a certificate
    /// is equal only to another value without one.
    ///
    /// The C++ compares the SHA-256 fingerprints of the DER bytes. Equal DER
    /// bytes have equal fingerprints, and two different encodings do not share
    /// a SHA-256 hash in practice, so the result is the same.
    fn eq(&self, other: &Self) -> bool {
        let same_certificate = match (&self.certificate, &other.certificate) {
            (Some(a), Some(b)) => a.cert_buffer().bytes() == b.cert_buffer().bytes(),
            (None, None) => true,
            _ => false,
        };
        same_certificate && self.supported_algorithms == other.supported_algorithms
    }
}

/// `CertificateInfoList`.
pub type CertificateInfoList = Vec<CertificateInfo>;
