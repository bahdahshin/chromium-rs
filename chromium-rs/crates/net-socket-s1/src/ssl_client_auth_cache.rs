// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_client_auth_cache.h` and
//! `net/ssl/ssl_client_auth_cache.cc`.
//!
//! The C++ `base::Time::Now()` in `Add` is a parameter here, because
//! `chromium-base` has no system clock. The C++ `scoped_refptr<SSLPrivateKey>`
//! is kept as `Arc<dyn Any + Send + Sync>`: `SSLPrivateKey` is in
//! `net-url-request-s3`, which depends on this crate. The cache calls nothing on
//! the key, so the caller downcasts it.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chromium_base::time::Time;
use net_base_s2::host_port_pair::HostPortPair;
use net_ssl_s1::x509_certificate::X509Certificate;

/// A client private key, as `SSLPrivateKey` is held in the cache.
pub type SSLPrivateKeyRef = Arc<dyn Any + Send + Sync>;

/// What the cache holds for a server: the `certificate` and `private_key`
/// output parameters of `SSLClientAuthCache::Lookup`. Either may be `None`.
/// A `None` certificate is the decision not to send one.
#[derive(Clone, Default)]
pub struct CachedClientAuth {
    /// The client certificate, or `None` for no certificate.
    pub certificate: Option<Arc<dyn X509Certificate>>,
    /// The private key of the certificate.
    pub private_key: Option<SSLPrivateKeyRef>,
}

/// One cached decision.
#[derive(Clone)]
struct AuthCacheValue {
    certificate: Option<Arc<dyn X509Certificate>>,
    private_key: Option<SSLPrivateKeyRef>,
    added_time: Time,
}

/// `SSLClientAuthCache`: a simple cache of client certificate decisions, keyed
/// by server host and port.
#[derive(Default)]
pub struct SSLClientAuthCache {
    // The C++ `std::map`, which is sorted by key.
    cache: BTreeMap<HostPortPair, AuthCacheValue>,
}

impl SSLClientAuthCache {
    /// Creates an empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Looks up the client certificate preference for `server`. Returns `None`
    /// when there is no preference, which means client certificate requests
    /// are reported as `ERR_SSL_CLIENT_AUTH_CERT_NEEDED`.
    pub fn lookup(&self, server: &HostPortPair) -> Option<CachedClientAuth> {
        self.cache.get(server).map(|value| CachedClientAuth {
            certificate: value.certificate.clone(),
            private_key: value.private_key.clone(),
        })
    }

    /// Adds a client certificate and key for `server`, overwriting any entry for
    /// it. `now` is the time the decision was added. A `None` certificate
    /// records a decision that no certificate is sent.
    pub fn add(
        &mut self,
        server: &HostPortPair,
        certificate: Option<Arc<dyn X509Certificate>>,
        private_key: Option<SSLPrivateKeyRef>,
        now: Time,
    ) {
        self.cache.insert(
            server.clone(),
            AuthCacheValue {
                certificate,
                private_key,
                added_time: now,
            },
        );
        // As in the C++, there is no maximum number of entries.
    }

    /// Removes the decision for `server`. Returns true if one was removed.
    pub fn remove(&mut self, server: &HostPortPair) -> bool {
        self.cache.remove(server).is_some()
    }

    /// Removes all decisions.
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// Returns all the servers that have a decision.
    pub fn get_cached_servers(&self) -> BTreeSet<HostPortPair> {
        self.cache.keys().cloned().collect()
    }

    /// Returns the servers whose decisions were added between `begin_time`
    /// (inclusive) and `end_time` (exclusive). Looking up a decision does not
    /// change when it was added.
    pub fn get_cached_servers_added_between(
        &self,
        begin_time: Time,
        end_time: Time,
    ) -> BTreeSet<HostPortPair> {
        self.cache
            .iter()
            .filter(|(_, value)| value.added_time >= begin_time && value.added_time < end_time)
            .map(|(key, _)| key.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use net_base_s2::host_port_pair::HostPortPair;
    use net_ssl_s1::x509_certificate::CertPrincipal;
    use net_ssl_s1::x509_certificate::CryptoBuffer;
    use net_ssl_s1::x509_certificate::SignatureAlgorithm;

    // The C++ tests import PEM files (ok_cert.pem and others) and use a real
    // key. The cache does not parse certificates or call keys: the tests check
    // which entry is returned, so each certificate here is a distinct object
    // with its own bytes, and each key is a marker.

    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    /// A certificate that holds only its bytes.
    #[derive(Debug)]
    struct FakeCert {
        buffers: Vec<Arc<dyn CryptoBuffer>>,
        principal: CertPrincipal,
    }

    impl FakeCert {
        fn create(name: &str) -> Arc<dyn X509Certificate> {
            Arc::new(Self {
                buffers: vec![Arc::new(FakeBuffer(name.as_bytes().to_vec()))],
                principal: CertPrincipal::default(),
            })
        }
    }

    impl X509Certificate for FakeCert {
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
            Time::UNIX_EPOCH
        }
        fn valid_expiry(&self) -> Time {
            Time::UNIX_EPOCH
        }
        fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
            None
        }
        fn set_valid_start_for_testing(&mut self, _time: Time) {}
        fn set_valid_expiry_for_testing(&mut self, _time: Time) {}
        fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
            &self.buffers[0]
        }
        fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
            &self.buffers
        }
        fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
            self.cert_buffer().bytes() == other.cert_buffer().bytes()
        }
        fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
            self.cert_buffers().len() == other.cert_buffers().len()
                && self.equals_excluding_chain(other)
        }
        fn has_expired(&self) -> bool {
            false
        }
        fn verify_name_match(&self, _hostname: &str) -> bool {
            false
        }
    }

    #[derive(Debug)]
    struct MockKey;

    fn mock_key() -> Option<SSLPrivateKeyRef> {
        Some(Arc::new(MockKey))
    }

    /// True when `cached` is the certificate `expected`, the same object.
    fn is_cert(
        cached: &Option<Arc<dyn X509Certificate>>,
        expected: &Arc<dyn X509Certificate>,
    ) -> bool {
        cached
            .as_ref()
            .is_some_and(|cached| Arc::ptr_eq(cached, expected))
    }

    fn server(host: &str, port: u16) -> HostPortPair {
        HostPortPair::new(host, port)
    }

    #[test]
    fn lookup_add_remove() {
        let mut cache = SSLClientAuthCache::new();
        let server1 = server("foo1", 443);
        let cert1 = FakeCert::create("ok_cert");
        let server2 = server("foo2", 443);
        let cert2 = FakeCert::create("expired_cert");
        let cert3 = FakeCert::create("root_ca_cert");
        let now = Time::UNIX_EPOCH;

        // Lookup non-existent client certificate.
        assert!(cache.lookup(&server1).is_none());

        // Add client certificate for server1.
        cache.add(&server1, Some(cert1.clone()), mock_key(), now);
        let cached = cache.lookup(&server1).expect("server1 is cached");
        assert!(is_cert(&cached.certificate, &cert1));

        // Add client certificate for server2.
        cache.add(&server2, Some(cert2.clone()), mock_key(), now);
        let cached = cache.lookup(&server1).expect("server1 is cached");
        assert!(is_cert(&cached.certificate, &cert1));
        let cached = cache.lookup(&server2).expect("server2 is cached");
        assert!(is_cert(&cached.certificate, &cert2));

        // Overwrite the client certificate for server1.
        cache.add(&server1, Some(cert3.clone()), mock_key(), now);
        let cached = cache.lookup(&server1).expect("server1 is cached");
        assert!(is_cert(&cached.certificate, &cert3));
        let cached = cache.lookup(&server2).expect("server2 is cached");
        assert!(is_cert(&cached.certificate, &cert2));

        // Remove client certificate of server1.
        assert!(cache.remove(&server1));
        assert!(cache.lookup(&server1).is_none());
        let cached = cache.lookup(&server2).expect("server2 is cached");
        assert!(is_cert(&cached.certificate, &cert2));

        // Remove non-existent client certificate.
        assert!(!cache.remove(&server1));
        assert!(cache.lookup(&server1).is_none());
        let cached = cache.lookup(&server2).expect("server2 is cached");
        assert!(is_cert(&cached.certificate, &cert2));
    }

    // Check that if the server differs only by port number, it is considered
    // a separate server.
    #[test]
    fn lookup_with_port() {
        let mut cache = SSLClientAuthCache::new();
        let server1 = server("foo", 443);
        let cert1 = FakeCert::create("ok_cert");
        let server2 = server("foo", 8443);
        let cert2 = FakeCert::create("expired_cert");
        let now = Time::UNIX_EPOCH;

        cache.add(&server1, Some(cert1.clone()), mock_key(), now);
        cache.add(&server2, Some(cert2.clone()), mock_key(), now);

        let cached = cache.lookup(&server1).expect("server1 is cached");
        assert!(is_cert(&cached.certificate, &cert1));
        let cached = cache.lookup(&server2).expect("server2 is cached");
        assert!(is_cert(&cached.certificate, &cert2));
    }

    // Check that the a nullptr certificate, indicating the user has declined to
    // send a certificate, is properly cached.
    #[test]
    fn lookup_null_preference() {
        let mut cache = SSLClientAuthCache::new();
        let server1 = server("foo", 443);
        let cert1 = FakeCert::create("ok_cert");
        let now = Time::UNIX_EPOCH;

        cache.add(&server1, None, mock_key(), now);
        // The decision is found, and it is that no certificate is sent.
        let cached = cache.lookup(&server1).expect("server1 is cached");
        assert!(cached.certificate.is_none());

        // Remove the existing cached certificate.
        assert!(cache.remove(&server1));
        assert!(cache.lookup(&server1).is_none());

        // Add a new preference for a specific certificate.
        cache.add(&server1, Some(cert1.clone()), mock_key(), now);
        let cached = cache.lookup(&server1).expect("server1 is cached");
        assert!(is_cert(&cached.certificate, &cert1));

        // Replace the specific preference with a nullptr certificate.
        cache.add(&server1, None, mock_key(), now);
        let cached = cache.lookup(&server1).expect("server1 is cached");
        assert!(cached.certificate.is_none());
    }

    // Check that the Clear() method removes all cache entries.
    #[test]
    fn clear() {
        let mut cache = SSLClientAuthCache::new();
        let server1 = server("foo", 443);
        let cert1 = FakeCert::create("ok_cert");
        let now = Time::UNIX_EPOCH;
        cache.add(&server1, Some(cert1.clone()), mock_key(), now);
        let server2 = server("foo2", 443);
        cache.add(&server2, None, mock_key(), now);

        // Demonstrate the set up is correct.
        let cached = cache.lookup(&server1).expect("server1 is cached");
        assert!(is_cert(&cached.certificate, &cert1));
        let cached = cache.lookup(&server2).expect("server2 is cached");
        assert!(cached.certificate.is_none());

        cache.clear();

        // Check that we no longer have entries for either server.
        assert!(cache.lookup(&server1).is_none());
        assert!(cache.lookup(&server2).is_none());
    }

    // Check that get_cached_servers_added_between() returns the servers whose
    // decisions were added in the time range, using the time of the latest add().
    // The C++ test uses a mock clock. Here the time is given to add().
    #[test]
    fn get_cached_servers_added_between() {
        let start = Time::UNIX_EPOCH;
        let mut cache = SSLClientAuthCache::new();
        let server1 = server("foo1", 443);
        let server2 = server("foo2", 443);
        let server3 = server("foo3", 443);

        cache.add(&server1, None, None, start);
        cache.add(&server2, None, None, start + TimeDelta::from_hours(1));
        cache.add(&server3, None, None, start + TimeDelta::from_hours(2));

        let all = cache.get_cached_servers_added_between(
            Time::from_origin(TimeDelta::MIN),
            Time::from_origin(TimeDelta::MAX),
        );
        assert_eq!(
            all,
            BTreeSet::from([server1.clone(), server2.clone(), server3.clone()])
        );

        // The begin time is inclusive and the end time is exclusive.
        let only2 = cache.get_cached_servers_added_between(
            start + TimeDelta::from_hours(1),
            start + TimeDelta::from_hours(2),
        );
        assert_eq!(only2, BTreeSet::from([server2.clone()]));

        // Looking up a decision does not change when it was added.
        assert!(cache.lookup(&server2).is_some());
        let after3 = cache.get_cached_servers_added_between(
            start + TimeDelta::from_hours(3),
            Time::from_origin(TimeDelta::MAX),
        );
        assert_eq!(after3, BTreeSet::new());

        // Replacing a decision updates when it was added.
        cache.add(&server1, None, None, start + TimeDelta::from_hours(3));
        let before1 = cache.get_cached_servers_added_between(
            Time::from_origin(TimeDelta::MIN),
            start + TimeDelta::from_hours(1),
        );
        assert_eq!(before1, BTreeSet::new());
        let after3 = cache.get_cached_servers_added_between(
            start + TimeDelta::from_hours(3),
            Time::from_origin(TimeDelta::MAX),
        );
        assert_eq!(after3, BTreeSet::from([server1]));
    }
}
