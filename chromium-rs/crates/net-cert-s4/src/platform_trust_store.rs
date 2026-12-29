// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/internal/platform_trust_store.h` and
//! `net/cert/internal/platform_trust_store.cc`.
//!
//! The C++ `PlatformTrustStore` derives from `bssl::TrustStore`, which is
//! BoringSSL's `pki` library and is not in any crate. This port holds only the
//! part that is specific to `net`: enumerating the user added certificates.
//! The trust value type is a parameter, since `bssl::CertificateTrust` is
//! defined by that library.

/// `PlatformTrustStore::CertWithTrust`: a certificate, as DER bytes, and its
/// trust setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CertWithTrust<T> {
    pub cert_bytes: Vec<u8>,
    pub trust: T,
}

impl<T> CertWithTrust<T> {
    /// `CertWithTrust(std::vector<uint8_t> cert_bytes, bssl::CertificateTrust trust)`.
    pub fn new(cert_bytes: Vec<u8>, trust: T) -> Self {
        Self { cert_bytes, trust }
    }
}

/// `net::PlatformTrustStore`: a trust store that can list all the certificates
/// that the user added. The `bssl::TrustStore` part is supplied by the caller.
pub trait PlatformTrustStore {
    /// The trust setting of a certificate, `bssl::CertificateTrust`.
    type Trust;

    /// `GetAllUserAddedCerts`: every certificate that the user added, with its
    /// trust setting.
    fn get_all_user_added_certs(&mut self) -> Vec<CertWithTrust<Self::Trust>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Vec<CertWithTrust<u8>>);

    impl PlatformTrustStore for Fixed {
        type Trust = u8;

        fn get_all_user_added_certs(&mut self) -> Vec<CertWithTrust<u8>> {
            self.0.clone()
        }
    }

    #[test]
    fn lists_user_added_certs() {
        let mut store = Fixed(vec![CertWithTrust::new(vec![1, 2], 3)]);
        let certs = store.get_all_user_added_certs();
        assert_eq!(1, certs.len());
        assert_eq!(vec![1, 2], certs[0].cert_bytes);
        assert_eq!(3, certs[0].trust);
        let copy = certs[0].clone();
        assert_eq!(certs[0], copy);
    }
}
