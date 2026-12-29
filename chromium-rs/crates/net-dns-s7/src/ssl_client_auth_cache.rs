// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `net/ssl/ssl_client_auth_cache.h` and
//! `net/ssl/ssl_client_auth_cache.cc`: the client certificate decisions per
//! server.
//!
//! The cache is generic over the certificate and the private key, so that a
//! test can use simple types. The default types are the traits of the other
//! crates.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::Time;
use net_base_s2::host_port_pair::HostPortPair;
use net_ssl_s1::x509_certificate::X509Certificate;
use net_url_request_s3::ssl_private_key::SSLPrivateKey;

/// `SSLClientAuthCache::AuthCacheValue`.
struct AuthCacheValue<C: ?Sized, K: ?Sized> {
    /// `None` is the decision not to send any certificate.
    certificate: Option<Rc<C>>,
    private_key: Option<Rc<K>>,
    added_time: Time,
}

/// The certificate and private key cached for a server. Either can be `None`.
pub type CachedDecision<C, K> = (Option<Rc<C>>, Option<Rc<K>>);

/// `net::SSLClientAuthCache`: a cache of client certificate decisions, by the
/// server's host and port.
pub struct SSLClientAuthCache<C: ?Sized = dyn X509Certificate, K: ?Sized = dyn SSLPrivateKey> {
    /// Entries by server. `BTreeMap` keeps the keys sorted, as `std::map` does.
    cache: BTreeMap<HostPortPair, AuthCacheValue<C, K>>,
}

impl<C: ?Sized, K: ?Sized> Default for SSLClientAuthCache<C, K> {
    fn default() -> Self {
        Self {
            cache: BTreeMap::new(),
        }
    }
}

impl<C: ?Sized, K: ?Sized> SSLClientAuthCache<C, K> {
    /// `SSLClientAuthCache::SSLClientAuthCache`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SSLClientAuthCache::Lookup`. Returns `None` if no decision is cached.
    /// Otherwise returns the cached certificate and private key. Either can be
    /// `None`: a `None` certificate is the decision not to send a certificate.
    pub fn lookup(&self, server: &HostPortPair) -> Option<CachedDecision<C, K>> {
        let value = self.cache.get(server)?;
        Some((value.certificate.clone(), value.private_key.clone()))
    }

    /// `SSLClientAuthCache::Add`. Replaces any earlier decision for `server`.
    /// `now` is recorded as the time the decision was added: the C++ uses
    /// `base::Time::Now()`, which the caller gives here.
    pub fn add(
        &mut self,
        server: &HostPortPair,
        client_cert: Option<Rc<C>>,
        private_key: Option<Rc<K>>,
        now: Time,
    ) {
        self.cache.insert(
            server.clone(),
            AuthCacheValue {
                certificate: client_cert,
                private_key,
                added_time: now,
            },
        );
        // As in the C++, the number of entries is not limited.
    }

    /// `SSLClientAuthCache::Remove`. Returns true if a decision was removed.
    pub fn remove(&mut self, server: &HostPortPair) -> bool {
        self.cache.remove(server).is_some()
    }

    /// `SSLClientAuthCache::Clear`.
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// `SSLClientAuthCache::GetCachedServers`: the servers with a cached
    /// decision, in sorted order.
    pub fn get_cached_servers(&self) -> BTreeSet<HostPortPair> {
        self.cache.keys().cloned().collect()
    }

    /// `SSLClientAuthCache::GetCachedServersAddedBetween`: the servers whose
    /// decisions were added at or after `begin_time` and before `end_time`.
    /// Looking up a decision does not change when it was added.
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

    /// A stand-in certificate. The cache only compares identity, as the tests
    /// of the C++ compare the pointers.
    #[derive(Debug, PartialEq)]
    struct FakeCert(&'static str);

    #[derive(Debug)]
    struct FakeKey;

    type Cache = SSLClientAuthCache<FakeCert, FakeKey>;

    fn server(host: &str, port: u16) -> HostPortPair {
        HostPortPair::new(host, port)
    }

    fn key() -> Option<Rc<FakeKey>> {
        Some(Rc::new(FakeKey))
    }

    fn cert(name: &'static str) -> Option<Rc<FakeCert>> {
        Some(Rc::new(FakeCert(name)))
    }

    /// The certificate that the lookup returns, or `None` on a cache miss.
    fn cached_cert(cache: &Cache, server: &HostPortPair) -> Option<Option<Rc<FakeCert>>> {
        cache.lookup(server).map(|(certificate, _)| certificate)
    }

    fn at(hours: i64) -> Time {
        Time::UNIX_EPOCH + chromium_base::time::TimeDelta::from_hours(hours)
    }

    #[test]
    fn lookup_add_remove() {
        let mut cache = Cache::new();
        let server1 = server("foo1", 443);
        let server2 = server("foo2", 443);
        let server3 = server("foo3", 443);
        let now = at(0);

        // Lookup non-existent client certificate.
        assert!(cache.lookup(&server1).is_none());

        // Add client certificate for server1.
        cache.add(&server1, cert("ok_cert"), key(), now);
        assert_eq!(
            Some(cert("ok_cert").unwrap()),
            cached_cert(&cache, &server1).unwrap()
        );

        // Add client certificate for server2.
        cache.add(&server2, cert("expired_cert"), key(), now);
        assert_eq!(
            Some(Rc::new(FakeCert("ok_cert"))),
            cached_cert(&cache, &server1).unwrap()
        );
        assert_eq!(
            Some(Rc::new(FakeCert("expired_cert"))),
            cached_cert(&cache, &server2).unwrap()
        );

        // Overwrite the client certificate for server1.
        cache.add(&server1, cert("root_ca_cert"), key(), now);
        assert_eq!(
            Some(Rc::new(FakeCert("root_ca_cert"))),
            cached_cert(&cache, &server1).unwrap()
        );
        assert_eq!(
            Some(Rc::new(FakeCert("expired_cert"))),
            cached_cert(&cache, &server2).unwrap()
        );

        // Remove client certificate of server1.
        assert!(cache.remove(&server1));
        assert!(cache.lookup(&server1).is_none());
        assert_eq!(
            Some(Rc::new(FakeCert("expired_cert"))),
            cached_cert(&cache, &server2).unwrap()
        );

        // Remove non-existent client certificate.
        assert!(!cache.remove(&server1));
        assert!(cache.lookup(&server1).is_none());
        assert_eq!(
            Some(Rc::new(FakeCert("expired_cert"))),
            cached_cert(&cache, &server2).unwrap()
        );
        // The certificate of server3 was never added.
        assert!(cache.lookup(&server3).is_none());
    }

    /// Check that if the server differs only by port number, it is considered
    /// a separate server.
    #[test]
    fn lookup_with_port() {
        let mut cache = Cache::new();
        let server1 = server("foo", 443);
        let server2 = server("foo", 8443);
        cache.add(&server1, cert("ok_cert"), key(), at(0));
        cache.add(&server2, cert("expired_cert"), key(), at(0));

        assert_eq!(
            Some(Rc::new(FakeCert("ok_cert"))),
            cached_cert(&cache, &server1).unwrap()
        );
        assert_eq!(
            Some(Rc::new(FakeCert("expired_cert"))),
            cached_cert(&cache, &server2).unwrap()
        );
    }

    /// A `None` certificate, which means the user has declined to send a
    /// certificate, is cached.
    #[test]
    fn lookup_null_preference() {
        let mut cache = Cache::new();
        let server1 = server("foo", 443);
        cache.add(&server1, None, key(), at(0));

        // The cached certificate is `None`: the user declined to send one.
        assert_eq!(Some(None), cached_cert(&cache, &server1));

        // Remove the existing cached certificate.
        assert!(cache.remove(&server1));
        assert!(cache.lookup(&server1).is_none());

        // Add a new preference for a specific certificate.
        cache.add(&server1, cert("ok_cert"), key(), at(0));
        assert_eq!(
            Some(Rc::new(FakeCert("ok_cert"))),
            cached_cert(&cache, &server1).unwrap()
        );

        // Replace the specific preference with a `None` certificate.
        cache.add(&server1, None, key(), at(0));
        assert_eq!(Some(None), cached_cert(&cache, &server1));
    }

    /// `Clear()` removes all cache entries.
    #[test]
    fn clear() {
        let mut cache = Cache::new();
        let server1 = server("foo", 443);
        cache.add(&server1, cert("ok_cert"), key(), at(0));
        let server2 = server("foo2", 443);
        cache.add(&server2, None, key(), at(0));

        // Demonstrate the set up is correct.
        assert_eq!(
            Some(Rc::new(FakeCert("ok_cert"))),
            cached_cert(&cache, &server1).unwrap()
        );
        assert_eq!(Some(None), cached_cert(&cache, &server2));

        cache.clear();

        // Check that there are no entries for either server.
        assert!(cache.lookup(&server1).is_none());
        assert!(cache.lookup(&server2).is_none());
    }

    /// `GetCachedServersAddedBetween()` returns the servers whose decisions
    /// were added in the time range, using the time of the latest `add()`.
    #[test]
    fn get_cached_servers_added_between() {
        let start = at(0);
        let mut cache = Cache::new();
        let server1 = server("foo1", 443);
        let server2 = server("foo2", 443);
        let server3 = server("foo3", 443);

        cache.add(&server1, None, key(), start);
        cache.add(
            &server2,
            None,
            key(),
            start + chromium_base::time::TimeDelta::from_hours(1),
        );
        cache.add(
            &server3,
            None,
            key(),
            start + chromium_base::time::TimeDelta::from_hours(2),
        );

        assert_eq!(
            BTreeSet::from([server1.clone(), server2.clone(), server3.clone()]),
            cache.get_cached_servers_added_between(Time::UNIX_EPOCH, at(1000))
        );

        // The begin time is inclusive and the end time is exclusive.
        assert_eq!(
            BTreeSet::from([server2.clone()]),
            cache.get_cached_servers_added_between(at(1), at(2))
        );

        // Looking up a decision does not change when it was added.
        assert!(cache.lookup(&server2).is_some());
        assert_eq!(
            BTreeSet::new(),
            cache.get_cached_servers_added_between(at(3), at(1000))
        );

        // Replacing a decision updates when it was added.
        cache.add(&server1, None, key(), at(3));
        assert_eq!(
            BTreeSet::new(),
            cache.get_cached_servers_added_between(Time::UNIX_EPOCH, at(1))
        );
        assert_eq!(
            BTreeSet::from([server1]),
            cache.get_cached_servers_added_between(at(3), at(1000))
        );
    }
}
