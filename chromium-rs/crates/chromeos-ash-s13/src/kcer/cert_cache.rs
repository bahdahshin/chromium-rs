// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/cert_cache.h` and `.cc`.

use std::collections::BTreeMap;

use super::{Cert, CertRef};

/// `kcer::internal::CertCache`: a set of certificates that is sorted by their
/// DER encoding, so that a certificate can be found by its bytes.
///
/// C++ `std::set` keeps the first of equal elements, which is kept here with
/// [`BTreeMap::entry`].
#[derive(Debug, Default)]
pub struct CertCache {
    /// The DER bytes of each certificate, and the certificate.
    certs: BTreeMap<Vec<u8>, CertRef>,
}

impl CertCache {
    /// `CertCache()`: an empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// `CertCache(base::span<const scoped_refptr<const Cert>>)`: a cache with
    /// `certs`, in any order. Duplicates are dropped.
    pub fn from_certs(certs: &[CertRef]) -> Self {
        let mut map = BTreeMap::new();
        for cert in certs {
            map.entry(cert_der(cert)).or_insert_with(|| cert.clone());
        }
        Self { certs: map }
    }

    /// `CertCache::FindCert`. Returns the certificate with the same DER bytes as
    /// `cert_der`, or `None`.
    pub fn find_cert(&self, cert_der: &[u8]) -> Option<CertRef> {
        self.certs.get(cert_der).cloned()
    }

    /// `CertCache::GetAllCerts`. The certificates, in the order of their DER bytes.
    pub fn get_all_certs(&self) -> Vec<CertRef> {
        self.certs.values().cloned().collect()
    }
}

/// The DER bytes that the comparator of the C++ uses for `cert`.
fn cert_der(cert: &Cert) -> Vec<u8> {
    cert.get_x509_cert().cert_buffer().bytes().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kcer::{Pkcs11Id, Token};
    use chromium_base::time::Time;
    use net_ssl_s1::x509_certificate::{
        CertPrincipal, CryptoBuffer, SignatureAlgorithm, X509Certificate,
    };
    use std::sync::Arc;

    /// A certificate with the given DER bytes. The C++ tests use `CertBuilder`,
    /// which makes certificates with other contents. The cache only compares
    /// the bytes, so distinct bytes are enough.
    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    #[derive(Debug)]
    struct FakeX509 {
        buffer: Arc<dyn CryptoBuffer>,
        buffers: Vec<Arc<dyn CryptoBuffer>>,
        principal: CertPrincipal,
    }

    impl FakeX509 {
        fn new(der: &[u8]) -> Self {
            let buffer: Arc<dyn CryptoBuffer> = Arc::new(FakeBuffer(der.to_vec()));
            Self {
                buffers: vec![buffer.clone()],
                buffer,
                principal: CertPrincipal::default(),
            }
        }
    }

    impl X509Certificate for FakeX509 {
        fn serial_number(&self) -> &[u8] {
            &[]
        }
        fn subject(&self) -> &CertPrincipal {
            &self.principal
        }
        fn issuer(&self) -> &CertPrincipal {
            &self.principal
        }
        fn valid_start(&self) -> Time {
            Time::default()
        }
        fn valid_expiry(&self) -> Time {
            Time::default()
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
            &self.buffers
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
            false
        }
    }

    fn kcer_cert(der: &[u8]) -> CertRef {
        Arc::new(Cert::new(
            Token::User,
            Pkcs11Id::default(),
            String::new(),
            Arc::new(FakeX509::new(der)),
        ))
    }

    #[test]
    fn empty_cache_then_cert_not_found() {
        let cache = CertCache::new();
        assert!(cache.find_cert(b"cert 0").is_none());
        assert_eq!(cache.get_all_certs().len(), 0);
    }

    #[test]
    fn one_cert() {
        let kcer_cert_0 = kcer_cert(b"cert 0");
        let cache = CertCache::from_certs(std::slice::from_ref(&kcer_cert_0));
        assert!(Arc::ptr_eq(
            &cache.find_cert(b"cert 0").expect("cert 0 is in the cache"),
            &kcer_cert_0
        ));
        assert!(cache.find_cert(b"cert 1").is_none());
        assert_eq!(cache.get_all_certs().len(), 1);
    }

    #[test]
    fn multiple_certs() {
        let kcer_cert_0 = kcer_cert(b"cert 0");
        let kcer_cert_1 = kcer_cert(b"cert 1");
        let kcer_cert_2 = kcer_cert(b"cert 2");
        let kcer_cert_3 = kcer_cert(b"cert 3");
        // Add a lot of duplicates in different order to exercise the comparator.
        let cache = CertCache::from_certs(&[
            kcer_cert_0.clone(),
            kcer_cert_1.clone(),
            kcer_cert_2.clone(),
            kcer_cert_3.clone(),
            kcer_cert_3.clone(),
            kcer_cert_2.clone(),
            kcer_cert_1.clone(),
            kcer_cert_0.clone(),
            kcer_cert_0.clone(),
            kcer_cert_2.clone(),
            kcer_cert_3.clone(),
            kcer_cert_1.clone(),
        ]);
        for (der, expected) in [
            (&b"cert 0"[..], &kcer_cert_0),
            (&b"cert 1"[..], &kcer_cert_1),
            (&b"cert 2"[..], &kcer_cert_2),
            (&b"cert 3"[..], &kcer_cert_3),
        ] {
            let found = cache.find_cert(der).expect("cert is in the cache");
            assert!(Arc::ptr_eq(&found, expected));
        }
        let all = cache.get_all_certs();
        assert_eq!(all.len(), 4);
        for expected in [&kcer_cert_0, &kcer_cert_1, &kcer_cert_2, &kcer_cert_3] {
            assert!(all.iter().any(|cert| Arc::ptr_eq(cert, expected)));
        }
    }
}
