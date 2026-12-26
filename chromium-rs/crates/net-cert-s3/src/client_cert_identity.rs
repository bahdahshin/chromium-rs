// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/client_cert_identity.h` and `net/ssl/client_cert_identity.cc`.
//!
//! The C++ class `ClientCertIdentity` has a virtual `AcquirePrivateKey`. Here
//! that is the trait [`ClientCertIdentity`], and the data of the C++ base class
//! is [`ClientCertIdentityData`]. A trait's default method gives the certificate.

use std::sync::Arc;

use chromium_base::time::{Clock, Time};
use net_ssl_s1::x509_certificate::{CryptoBuffer, X509Certificate};
use net_url_request_s3::ssl_private_key::SSLPrivateKey;

/// The callback that receives the private key, `OnceCallback<void(scoped_refptr<SSLPrivateKey>)>`.
/// It gets `None` on error.
pub type PrivateKeyCallback = Box<dyn FnOnce(Option<Arc<dyn SSLPrivateKey>>) + Send>;

/// The state of a `ClientCertIdentity`: its certificate.
#[derive(Clone, Debug)]
pub struct ClientCertIdentityData {
    cert: Arc<dyn X509Certificate>,
}

impl ClientCertIdentityData {
    /// `ClientCertIdentity::ClientCertIdentity`.
    pub fn new(cert: Arc<dyn X509Certificate>) -> Self {
        Self { cert }
    }

    /// `ClientCertIdentity::SetIntermediates`. Replaces the certificate with one
    /// that has `intermediates`. `clone_with_different_intermediates` is
    /// `X509Certificate::CloneWithDifferentIntermediates`.
    ///
    /// The C++ sets `cert_` to the result, which may be null, and DCHECKs that
    /// it is not. This port keeps the old certificate when the clone fails, and
    /// debug-asserts that it did not fail.
    pub fn set_intermediates(
        &mut self,
        intermediates: Vec<Arc<dyn CryptoBuffer>>,
        clone_with_different_intermediates: impl FnOnce(
            &dyn X509Certificate,
            Vec<Arc<dyn CryptoBuffer>>,
        ) -> Option<Arc<dyn X509Certificate>>,
    ) {
        let cloned = clone_with_different_intermediates(self.cert.as_ref(), intermediates);
        debug_assert!(cloned.is_some());
        if let Some(cert) = cloned {
            self.cert = cert;
        }
    }
}

/// Represents a client certificate and a promise to retrieve the associated
/// private key, `ClientCertIdentity`.
pub trait ClientCertIdentity: Send + Sync {
    /// The state of the identity.
    fn data(&self) -> &ClientCertIdentityData;

    /// Passes the private key to `private_key_callback` on the same sequence
    /// AcquirePrivateKey is called on, or `None` on error. The callback may be
    /// run synchronously or asynchronously. The caller is responsible for
    /// keeping the identity alive until the callback is run.
    fn acquire_private_key(&self, private_key_callback: PrivateKeyCallback);

    /// Returns the certificate, `ClientCertIdentity::certificate`.
    fn certificate(&self) -> &Arc<dyn X509Certificate> {
        &self.data().cert
    }
}

/// `IdentityOwningPrivateKeyCallback`: keeps `identity` alive until the key
/// callback has run. The C++ `unique_ptr` is released when the function returns,
/// which is after `Run`, so the callback runs first and `identity` is dropped
/// after it.
fn identity_owning_private_key_callback(
    identity: Arc<dyn ClientCertIdentity>,
    private_key_callback: PrivateKeyCallback,
    private_key: Option<Arc<dyn SSLPrivateKey>>,
) {
    private_key_callback(private_key);
    drop(identity);
}

/// `ClientCertIdentity::SelfOwningAcquirePrivateKey`. Keeps `identity` alive
/// until `private_key_callback` runs.
///
/// The C++ takes a `unique_ptr`, which cannot be borrowed for the call and
/// moved into the callback at once. This takes an `Arc` and keeps a second
/// clone in the callback.
pub fn self_owning_acquire_private_key(
    identity: Arc<dyn ClientCertIdentity>,
    private_key_callback: PrivateKeyCallback,
) {
    let owner = Arc::clone(&identity);
    let wrapped: PrivateKeyCallback = Box::new(move |private_key| {
        identity_owning_private_key_callback(owner, private_key_callback, private_key);
    });
    identity.acquire_private_key(wrapped);
}

/// A list of identities, `ClientCertIdentityList`.
pub type ClientCertIdentityList = Vec<Box<dyn ClientCertIdentity>>;

/// Comparator for sorting client certificates by order of preference,
/// `ClientCertIdentitySorter`. `less` returns true if `a` is more preferable than
/// `b`.
///
/// Criteria include:
/// - Prefer certificates that have a longer validity period (later
///   expiration dates)
/// - If equal, prefer certificates that were issued more recently
/// - If equal, prefer shorter chains (if available)
#[derive(Clone, Copy, Debug)]
pub struct ClientCertIdentitySorter {
    now: Time,
}

impl ClientCertIdentitySorter {
    /// `ClientCertIdentitySorter::ClientCertIdentitySorter`. `clock` gives the
    /// time that the validity periods are compared with.
    pub fn new(clock: &dyn Clock) -> Self {
        Self { now: clock.now() }
    }

    /// `ClientCertIdentitySorter::operator()`.
    pub fn less(
        &self,
        a_identity: &dyn ClientCertIdentity,
        b_identity: &dyn ClientCertIdentity,
    ) -> bool {
        let a = a_identity.certificate();
        let b = b_identity.certificate();

        // Certificates that are expired/not-yet-valid are sorted last.
        let a_is_valid = self.now >= a.valid_start() && self.now <= a.valid_expiry();
        let b_is_valid = self.now >= b.valid_start() && self.now <= b.valid_expiry();
        if a_is_valid != b_is_valid {
            return a_is_valid && !b_is_valid;
        }

        // Certificates with longer expirations appear as higher priority (less
        // than) certificates with shorter expirations.
        if a.valid_expiry() != b.valid_expiry() {
            return a.valid_expiry() > b.valid_expiry();
        }

        // If the expiration dates are equivalent, certificates that were issued
        // more recently should be prioritized over older certificates.
        if a.valid_start() != b.valid_start() {
            return a.valid_start() > b.valid_start();
        }

        // Otherwise, prefer client certificates with shorter chains.
        a.intermediate_buffers().len() < b.intermediate_buffers().len()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
    use net_ssl_s1::x509_certificate::{
        CertPrincipal, CryptoBuffer, SignatureAlgorithm, X509Certificate,
    };

    use super::*;

    /// A buffer that holds bytes, for the fake certificates.
    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    /// A certificate with only the fields that the sorter reads. The C++ test
    /// makes real certificates with `CreateSelfSignedCert`, which is not ported
    /// in this crate, so the names and the validity periods are set here.
    #[derive(Debug)]
    struct FakeCert {
        subject: CertPrincipal,
        valid_start: Time,
        valid_expiry: Time,
        buffer: Arc<dyn CryptoBuffer>,
        buffers: Vec<Arc<dyn CryptoBuffer>>,
    }

    impl FakeCert {
        fn new(common_name: &str, valid_start: Time, valid_expiry: Time) -> Self {
            let buffer: Arc<dyn CryptoBuffer> =
                Arc::new(FakeBuffer(common_name.as_bytes().to_vec()));
            Self {
                subject: CertPrincipal {
                    common_name: common_name.to_string(),
                    ..CertPrincipal::default()
                },
                valid_start,
                valid_expiry,
                buffers: vec![Arc::clone(&buffer)],
                buffer,
            }
        }
    }

    impl X509Certificate for FakeCert {
        fn serial_number(&self) -> &[u8] {
            &[1]
        }
        fn subject(&self) -> &CertPrincipal {
            &self.subject
        }
        fn issuer(&self) -> &CertPrincipal {
            &self.subject
        }
        fn valid_start(&self) -> Time {
            self.valid_start
        }
        fn valid_expiry(&self) -> Time {
            self.valid_expiry
        }
        fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
            None
        }
        fn set_valid_start_for_testing(&mut self, time: Time) {
            self.valid_start = time;
        }
        fn set_valid_expiry_for_testing(&mut self, time: Time) {
            self.valid_expiry = time;
        }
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

    /// The identity of the C++ `FakeClientCertIdentity`. Its key is never
    /// acquired in these tests.
    #[derive(Debug)]
    struct FakeIdentity {
        data: ClientCertIdentityData,
    }

    impl ClientCertIdentity for FakeIdentity {
        fn data(&self) -> &ClientCertIdentityData {
            &self.data
        }
        fn acquire_private_key(&self, private_key_callback: PrivateKeyCallback) {
            private_key_callback(None);
        }
    }

    fn identity(cert: FakeCert) -> Box<dyn ClientCertIdentity> {
        Box::new(FakeIdentity {
            data: ClientCertIdentityData::new(Arc::new(cert)),
        })
    }

    #[test]
    fn sort_client_certificates() {
        let clock = TestClock::default();
        let now = clock.now();
        let mut certs = [
            // Expired: valid only at the Unix epoch.
            identity(FakeCert::new("expired", Time::UNIX_EPOCH, Time::UNIX_EPOCH)),
            // Not yet valid.
            identity(FakeCert::new(
                "not yet valid",
                now + TimeDelta::from_days(10),
                now + TimeDelta::from_days(15),
            )),
            identity(FakeCert::new(
                "older cert",
                now - TimeDelta::from_days(5),
                now + TimeDelta::from_days(5),
            )),
            identity(FakeCert::new(
                "newer cert",
                now - TimeDelta::from_days(3),
                now + TimeDelta::from_days(5),
            )),
        ];

        certs.sort_by(|a, b| {
            let sorter = ClientCertIdentitySorter::new(&clock);
            if sorter.less(a.as_ref(), b.as_ref()) {
                std::cmp::Ordering::Less
            } else if sorter.less(b.as_ref(), a.as_ref()) {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });

        let names: Vec<&str> = certs
            .iter()
            .map(|c| c.certificate().subject().common_name.as_str())
            .collect();
        assert_eq!(
            names,
            ["newer cert", "older cert", "not yet valid", "expired"]
        );
    }
}
