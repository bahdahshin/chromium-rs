// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_cache_unittest.cc`.
//!
//! The C++ tests read `username()` and `password()`. `AuthCredentials` has no
//! accessors in this port, so those checks compare the whole credentials with
//! `equals()` against the expected values.

use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s4::auth::AuthCredentials;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_http_s7::http_auth::auth::{Scheme, Target};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::http_auth_cache::{
    DefaultClock, Entry, HttpAuthCache, MAX_NUM_PATHS_PER_REALM_ENTRY, MAX_NUM_REALM_ENTRIES,
};
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_url, PrivateRegistryFilter,
};

const REALM1: &str = "Realm1";
const REALM2: &str = "Realm2";
const REALM3: &str = "Realm3";
const REALM4: &str = "Realm4";
const REALM5: &str = "Realm5";

fn shp(url: &str) -> SchemeHostPort {
    SchemeHostPort::from_gurl(&Url::default(), &gurl(url))
}

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn creds(username: &str, password: &str) -> AuthCredentials {
    AuthCredentials::from_parts(&u16s(username), &u16s(password))
}

fn nak() -> NetworkAnonymizationKey {
    NetworkAnonymizationKey::default()
}

/// A clock that is set by the test and does not move by itself.
#[derive(Clone, Debug)]
struct FixedClock {
    now: std::rc::Rc<std::cell::Cell<(Time, TimeTicks)>>,
}

impl FixedClock {
    fn new() -> Self {
        let day = TimeDelta::from_days(1);
        Self {
            now: Rc::new(std::cell::Cell::new((
                Time::UNIX_EPOCH + day,
                TimeTicks::default() + day,
            ))),
        }
    }

    /// A clock whose wall time is `now`. The tick clock is separate, as in C++.
    fn at(now: Time) -> Self {
        Self {
            now: Rc::new(std::cell::Cell::new((
                now,
                TimeTicks::default() + TimeDelta::from_days(1),
            ))),
        }
    }

    fn advance(&self, delta: TimeDelta) {
        let (now, ticks) = self.now.get();
        self.now.set((now + delta, ticks + delta));
    }
}

impl Clock for FixedClock {
    fn now(&self) -> Time {
        self.now.get().0
    }

    fn now_ticks(&self) -> TimeTicks {
        self.now.get().1
    }
}

/// `Basic`: adds and looks up entries by realm and by path.
#[test]
fn basic() {
    let scheme_host_port = shp("http://www.google.com");
    let scheme_host_port2 = shp("http://www.foobar.com");
    let mut cache = HttpAuthCache::new(false);

    // Add cache entries for 4 realms: "Realm1", "Realm2", "Realm3" and "Realm4".
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"Basic realm=Realm1",
        &creds("realm1-user", "realm1-password"),
        "/foo/bar/index.html",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM2,
        Scheme::Basic,
        &nak(),
        b"Basic realm=Realm2",
        &creds("realm2-user", "realm2-password"),
        "/foo2/index.html",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM3,
        Scheme::Basic,
        &nak(),
        b"Basic realm=Realm3",
        &creds("realm3-basic-user", "realm3-basic-password"),
        "",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM3,
        Scheme::Digest,
        &nak(),
        b"Digest realm=Realm3",
        &creds("realm3-digest-user", "realm3-digest-password"),
        "/baz/index.html",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM4,
        Scheme::Basic,
        &nak(),
        b"Basic realm=Realm4",
        &creds("realm4-basic-user", "realm4-basic-password"),
        "/",
    );
    cache.add(
        &scheme_host_port2,
        Target::Server,
        REALM5,
        Scheme::Basic,
        &nak(),
        b"Basic realm=Realm5",
        &creds("realm5-user", "realm5-password"),
        "/",
    );
    cache.add(
        &scheme_host_port2,
        Target::Server,
        REALM3,
        Scheme::Basic,
        &nak(),
        b"Basic realm=Realm3",
        &creds("realm3-basic-user", "realm3-basic-password"),
        "",
    );

    // There is no Realm5 in `scheme_host_port`.
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM5,
            Scheme::Basic,
            &nak()
        )
        .is_none());

    // While Realm3 does exist, the scheme is wrong.
    assert!(cache
        .lookup(
            &shp("https://www.google.com"),
            Target::Server,
            REALM3,
            Scheme::Basic,
            &nak()
        )
        .is_none());

    // Realm, scheme ok, authentication scheme wrong.
    assert!(cache
        .lookup(
            &shp("https://www.google.com"),
            Target::Server,
            REALM1,
            Scheme::Digest,
            &nak()
        )
        .is_none());

    // Valid lookup by SchemeHostPort, realm, scheme.
    let entry = cache
        .lookup(
            &shp("http://www.google.com:80"),
            Target::Server,
            REALM3,
            Scheme::Basic,
            &nak(),
        )
        .cloned();
    let entry = entry.expect("Realm3 basic entry");
    assert_eq!(Scheme::Basic, entry.scheme());
    assert_eq!(REALM3, entry.realm());
    assert_eq!(b"Basic realm=Realm3", entry.auth_challenge());
    assert!(entry
        .credentials()
        .equals(&creds("realm3-basic-user", "realm3-basic-password")));

    // Same realm, scheme with different SchemeHostPorts.
    let entry2 = cache
        .lookup(
            &shp("http://www.foobar.com:80"),
            Target::Server,
            REALM3,
            Scheme::Basic,
            &nak(),
        )
        .cloned();
    let entry2 = entry2.expect("Realm3 basic entry of foobar");
    assert_ne!(entry.scheme_host_port(), entry2.scheme_host_port());

    // Valid lookup by SchemeHostPort, realm, scheme when there's a duplicate
    // SchemeHostPort, realm in the cache.
    let entry = cache
        .lookup(
            &shp("http://www.google.com:80"),
            Target::Server,
            REALM3,
            Scheme::Digest,
            &nak(),
        )
        .cloned();
    let entry = entry.expect("Realm3 digest entry");
    assert_eq!(Scheme::Digest, entry.scheme());
    assert_eq!(REALM3, entry.realm());
    assert_eq!(b"Digest realm=Realm3", entry.auth_challenge());
    assert!(entry
        .credentials()
        .equals(&creds("realm3-digest-user", "realm3-digest-password")));

    // Valid lookup by realm.
    let entry = cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM2,
            Scheme::Basic,
            &nak(),
        )
        .cloned();
    let entry = entry.expect("Realm2 basic entry");
    assert_eq!(Scheme::Basic, entry.scheme());
    assert_eq!(REALM2, entry.realm());
    assert_eq!(b"Basic realm=Realm2", entry.auth_challenge());
    assert!(entry
        .credentials()
        .equals(&creds("realm2-user", "realm2-password")));

    // Check that subpaths are recognized.
    let realm2_entry = cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM2,
            Scheme::Basic,
            &nak(),
        )
        .cloned()
        .expect("Realm2 entry");
    let realm4_entry = cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM4,
            Scheme::Basic,
            &nak(),
        )
        .cloned()
        .expect("Realm4 entry");

    // Realm4 applies to '/' and Realm2 applies to '/foo2/'.
    // LookupByPath() should return the closest enclosing path.
    // Positive tests:
    let by_path = |cache: &mut HttpAuthCache, path: &str| {
        cache
            .lookup_by_path(&scheme_host_port, Target::Server, &nak(), path)
            .cloned()
    };
    let e = by_path(&mut cache, "/foo2/index.html").expect("found");
    assert!(realm2_entry.is_equal_for_testing(&e));
    let e = by_path(&mut cache, "/foo2/foobar.html").expect("found");
    assert!(realm2_entry.is_equal_for_testing(&e));
    let e = by_path(&mut cache, "/foo2/bar/index.html").expect("found");
    assert!(realm2_entry.is_equal_for_testing(&e));
    let e = by_path(&mut cache, "/foo2/").expect("found");
    assert!(realm2_entry.is_equal_for_testing(&e));
    let e = by_path(&mut cache, "/foo2").expect("found");
    assert!(realm4_entry.is_equal_for_testing(&e));
    let e = by_path(&mut cache, "/").expect("found");
    assert!(realm4_entry.is_equal_for_testing(&e));

    // Negative tests:
    let e = by_path(&mut cache, "/foo3/index.html").expect("found");
    assert!(!realm2_entry.is_equal_for_testing(&e));
    let e = by_path(&mut cache, "").expect("found");
    assert!(!realm2_entry.is_equal_for_testing(&e));

    // Confirm we find the same realm, different auth scheme by path lookup.
    let realm3_digest_entry = cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM3,
            Scheme::Digest,
            &nak(),
        )
        .cloned()
        .expect("Realm3 digest entry");
    let e = by_path(&mut cache, "/baz/index.html").expect("found");
    assert!(realm3_digest_entry.is_equal_for_testing(&e));
    let e = by_path(&mut cache, "/baz/").expect("found");
    assert!(realm3_digest_entry.is_equal_for_testing(&e));
    let e = by_path(&mut cache, "/baz").expect("found");
    assert!(!realm3_digest_entry.is_equal_for_testing(&e));

    // Lookup using empty path (may be used for proxy).
    let e = by_path(&mut cache, "").expect("found");
    assert_eq!(Scheme::Basic, e.scheme());
    assert_eq!(REALM3, e.realm());
}

/// The address of a cache entry, for the pointer comparisons of the C++ tests.
/// The address is taken right after the lookup, before the cache changes.
fn ptr(entry: Option<&mut Entry>) -> Option<usize> {
    entry.map(|e| std::ptr::from_ref(e) as usize)
}

fn site(url: &str) -> SchemefulSite {
    let graph = RuleList::new(&[], &[]);
    SchemefulSite::from_url(&Url::default(), &graph, &gurl(url))
}

/// `SeparateByTarget`: server and proxy entries are kept apart.
#[test]
fn separate_by_target() {
    let server_user = u16s("server_user");
    let server_pass = u16s("server_pass");
    let proxy_user = u16s("proxy_user");
    let proxy_pass = u16s("proxy_pass");
    let server_path = "/foo/bar/index.html";
    let scheme_host_port = shp("http://www.google.com");
    let mut cache = HttpAuthCache::new(false);
    let server_creds = AuthCredentials::from_parts(&server_user, &server_pass);
    let proxy_creds = AuthCredentials::from_parts(&proxy_user, &proxy_pass);

    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"Basic realm=Realm1",
        &server_creds,
        server_path,
    );
    let entry = cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak(),
        )
        .cloned()
        .expect("server entry");
    assert!(entry.credentials().equals(&server_creds));
    let server_entry_ptr = ptr(cache.lookup(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
    ));
    assert_eq!(
        server_entry_ptr,
        ptr(cache.lookup_by_path(&scheme_host_port, Target::Server, &nak(), server_path))
    );
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Proxy,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup_by_path(&scheme_host_port, Target::Proxy, &nak(), server_path)
        .is_none());

    cache.add(
        &scheme_host_port,
        Target::Proxy,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"Basic realm=Realm1",
        &proxy_creds,
        "/",
    );
    let server_entry_ptr = ptr(cache.lookup(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
    ));
    assert!(server_entry_ptr.is_some());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_some_and(|e| e.credentials().equals(&server_creds)));
    assert_eq!(
        server_entry_ptr,
        ptr(cache.lookup_by_path(&scheme_host_port, Target::Server, &nak(), server_path))
    );
    let proxy_entry_ptr = ptr(cache.lookup(
        &scheme_host_port,
        Target::Proxy,
        REALM1,
        Scheme::Basic,
        &nak(),
    ));
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Proxy,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_some_and(|e| e.credentials().equals(&proxy_creds)));
    assert_eq!(
        proxy_entry_ptr,
        ptr(cache.lookup_by_path(&scheme_host_port, Target::Proxy, &nak(), "/"))
    );

    assert!(cache.remove(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        &server_creds
    ));
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup_by_path(&scheme_host_port, Target::Server, &nak(), server_path)
        .is_none());
    let proxy_entry_ptr = ptr(cache.lookup(
        &scheme_host_port,
        Target::Proxy,
        REALM1,
        Scheme::Basic,
        &nak(),
    ));
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Proxy,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_some_and(|e| e.credentials().equals(&proxy_creds)));
    assert_eq!(
        proxy_entry_ptr,
        ptr(cache.lookup_by_path(&scheme_host_port, Target::Proxy, &nak(), "/"))
    );

    assert!(cache.remove(
        &scheme_host_port,
        Target::Proxy,
        REALM1,
        Scheme::Basic,
        &nak(),
        &proxy_creds
    ));
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup_by_path(&scheme_host_port, Target::Server, &nak(), server_path)
        .is_none());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Proxy,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup_by_path(&scheme_host_port, Target::Proxy, &nak(), "/")
        .is_none());
}

/// `SeparateServersByNetworkAnonymizationKey`.
#[test]
fn separate_servers_by_network_anonymization_key() {
    let key1 = NetworkAnonymizationKey::create_same_site(site("https://foo.test/"));
    let key2 = NetworkAnonymizationKey::create_same_site(site("https://bar.test/"));
    let scheme_host_port = shp("http://www.google.com");
    let path = "/";
    let user1 = u16s("user1");
    let pass1 = u16s("pass1");
    let user2 = u16s("user2");
    let pass2 = u16s("pass2");
    let creds1 = AuthCredentials::from_parts(&user1, &pass1);
    let creds2 = AuthCredentials::from_parts(&user2, &pass2);

    for key_entries_by_network_anonymization_key in [false, true] {
        let mut cache = HttpAuthCache::new(key_entries_by_network_anonymization_key);
        cache.add(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &key1,
            b"Basic realm=Realm1",
            &creds1,
            path,
        );
        let entry_ptr = ptr(cache.lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &key1,
        ));
        assert!(cache
            .lookup(
                &scheme_host_port,
                Target::Server,
                REALM1,
                Scheme::Basic,
                &key1
            )
            .is_some_and(|e| e.credentials().equals(&creds1)));
        assert_eq!(
            entry_ptr,
            ptr(cache.lookup_by_path(&scheme_host_port, Target::Server, &key1, path))
        );
        if key_entries_by_network_anonymization_key {
            assert!(cache
                .lookup(
                    &scheme_host_port,
                    Target::Server,
                    REALM1,
                    Scheme::Basic,
                    &key2
                )
                .is_none());
            assert!(cache
                .lookup_by_path(&scheme_host_port, Target::Server, &key2, path)
                .is_none());
        } else {
            assert_eq!(
                entry_ptr,
                ptr(cache.lookup(
                    &scheme_host_port,
                    Target::Server,
                    REALM1,
                    Scheme::Basic,
                    &key2
                ))
            );
            assert_eq!(
                entry_ptr,
                ptr(cache.lookup_by_path(&scheme_host_port, Target::Server, &key2, path))
            );
        }

        cache.add(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &key2,
            b"Basic realm=Realm1",
            &creds2,
            path,
        );
        let entry2_ptr = ptr(cache.lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &key2,
        ));
        assert!(cache
            .lookup(
                &scheme_host_port,
                Target::Server,
                REALM1,
                Scheme::Basic,
                &key2
            )
            .is_some_and(|e| e.credentials().equals(&creds2)));
        assert_eq!(
            entry2_ptr,
            ptr(cache.lookup_by_path(&scheme_host_port, Target::Server, &key2, path))
        );

        let entry1_ptr = ptr(cache.lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &key1,
        ));
        assert_eq!(
            entry1_ptr,
            ptr(cache.lookup_by_path(&scheme_host_port, Target::Server, &key1, path))
        );
        let expected = if key_entries_by_network_anonymization_key {
            &creds1
        } else {
            &creds2
        };
        assert!(cache
            .lookup(
                &scheme_host_port,
                Target::Server,
                REALM1,
                Scheme::Basic,
                &key1
            )
            .is_some_and(|e| e.credentials().equals(expected)));

        assert!(cache.remove(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &key2,
            &creds2
        ));
        assert!(cache
            .lookup(
                &scheme_host_port,
                Target::Server,
                REALM1,
                Scheme::Basic,
                &key2
            )
            .is_none());
        assert!(cache
            .lookup_by_path(&scheme_host_port, Target::Server, &key2, path)
            .is_none());
        if key_entries_by_network_anonymization_key {
            let entry_ptr = ptr(cache.lookup(
                &scheme_host_port,
                Target::Server,
                REALM1,
                Scheme::Basic,
                &key1,
            ));
            assert!(cache
                .lookup(
                    &scheme_host_port,
                    Target::Server,
                    REALM1,
                    Scheme::Basic,
                    &key1
                )
                .is_some_and(|e| e.credentials().equals(&creds1)));
            assert_eq!(
                entry_ptr,
                ptr(cache.lookup_by_path(&scheme_host_port, Target::Server, &key1, path))
            );
        } else {
            assert!(cache
                .lookup(
                    &scheme_host_port,
                    Target::Server,
                    REALM1,
                    Scheme::Basic,
                    &key1
                )
                .is_none());
            assert!(cache
                .lookup_by_path(&scheme_host_port, Target::Server, &key1, path)
                .is_none());
        }
    }
}

/// `NeverSeparateProxiesByNetworkAnonymizationKey`: proxy entries are the same
/// for every network anonymization key.
#[test]
fn never_separate_proxies_by_network_anonymization_key() {
    let key1 = NetworkAnonymizationKey::create_same_site(site("https://foo.test/"));
    let key2 = NetworkAnonymizationKey::create_same_site(site("https://bar.test/"));
    let scheme_host_port = shp("http://www.google.com");
    let path = "/";
    let creds1 = creds("user1", "pass1");
    let creds2 = creds("user2", "pass2");

    for key_entries_by_network_anonymization_key in [false, true] {
        let mut cache = HttpAuthCache::new(key_entries_by_network_anonymization_key);
        cache.add(
            &scheme_host_port,
            Target::Proxy,
            REALM1,
            Scheme::Basic,
            &key1,
            b"Basic realm=Realm1",
            &creds1,
            path,
        );
        let entry_ptr = ptr(cache.lookup(
            &scheme_host_port,
            Target::Proxy,
            REALM1,
            Scheme::Basic,
            &key1,
        ));
        assert!(cache
            .lookup(
                &scheme_host_port,
                Target::Proxy,
                REALM1,
                Scheme::Basic,
                &key1
            )
            .is_some_and(|e| e.credentials().equals(&creds1)));
        assert_eq!(
            entry_ptr,
            ptr(cache.lookup_by_path(&scheme_host_port, Target::Proxy, &key1, path))
        );
        assert_eq!(
            entry_ptr,
            ptr(cache.lookup(
                &scheme_host_port,
                Target::Proxy,
                REALM1,
                Scheme::Basic,
                &key2
            ))
        );
        assert_eq!(
            entry_ptr,
            ptr(cache.lookup_by_path(&scheme_host_port, Target::Proxy, &key2, path))
        );

        cache.add(
            &scheme_host_port,
            Target::Proxy,
            REALM1,
            Scheme::Basic,
            &key2,
            b"Basic realm=Realm1",
            &creds2,
            path,
        );
        let entry_ptr = ptr(cache.lookup(
            &scheme_host_port,
            Target::Proxy,
            REALM1,
            Scheme::Basic,
            &key2,
        ));
        assert!(cache
            .lookup(
                &scheme_host_port,
                Target::Proxy,
                REALM1,
                Scheme::Basic,
                &key2
            )
            .is_some_and(|e| e.credentials().equals(&creds2)));
        assert_eq!(
            entry_ptr,
            ptr(cache.lookup_by_path(&scheme_host_port, Target::Proxy, &key2, path))
        );
        assert_eq!(
            entry_ptr,
            ptr(cache.lookup(
                &scheme_host_port,
                Target::Proxy,
                REALM1,
                Scheme::Basic,
                &key1
            ))
        );
        assert_eq!(
            entry_ptr,
            ptr(cache.lookup_by_path(&scheme_host_port, Target::Proxy, &key1, path))
        );

        assert!(cache.remove(
            &scheme_host_port,
            Target::Proxy,
            REALM1,
            Scheme::Basic,
            &NetworkAnonymizationKey::default(),
            &creds2
        ));
        assert!(cache
            .lookup(
                &scheme_host_port,
                Target::Proxy,
                REALM1,
                Scheme::Basic,
                &key2
            )
            .is_none());
        assert!(cache
            .lookup_by_path(&scheme_host_port, Target::Proxy, &key2, path)
            .is_none());
        assert!(cache
            .lookup(
                &scheme_host_port,
                Target::Proxy,
                REALM1,
                Scheme::Basic,
                &key1
            )
            .is_none());
        assert!(cache
            .lookup_by_path(&scheme_host_port, Target::Proxy, &key1, path)
            .is_none());
    }
}

/// `SetKeyServerEntriesByNetworkAnonymizationKey`: changing the setting drops
/// the server entries, and keeps the proxy entries.
#[test]
fn set_key_server_entries_by_network_anonymization_key() {
    let scheme_host_port = shp("http://www.google.com");
    let path = "/";
    let creds1 = creds("user1", "pass1");
    let creds2 = creds("user2", "pass2");

    for initially in [false, true] {
        for to in [false, true] {
            let mut cache = HttpAuthCache::new(initially);
            assert_eq!(
                initially,
                cache.key_server_entries_by_network_anonymization_key()
            );
            cache.add(
                &scheme_host_port,
                Target::Proxy,
                REALM1,
                Scheme::Basic,
                &NetworkAnonymizationKey::default(),
                b"Basic realm=Realm1",
                &creds1,
                path,
            );
            cache.add(
                &scheme_host_port,
                Target::Server,
                REALM1,
                Scheme::Basic,
                &NetworkAnonymizationKey::default(),
                b"Basic realm=Realm1",
                &creds2,
                path,
            );
            assert!(cache
                .lookup(
                    &scheme_host_port,
                    Target::Proxy,
                    REALM1,
                    Scheme::Basic,
                    &NetworkAnonymizationKey::default()
                )
                .is_some());
            assert!(cache
                .lookup(
                    &scheme_host_port,
                    Target::Server,
                    REALM1,
                    Scheme::Basic,
                    &NetworkAnonymizationKey::default()
                )
                .is_some());

            cache.set_key_server_entries_by_network_anonymization_key(to);
            assert_eq!(to, cache.key_server_entries_by_network_anonymization_key());

            // AUTH_PROXY credentials always remain in the cache.
            assert!(cache
                .lookup_by_path(
                    &scheme_host_port,
                    Target::Proxy,
                    &NetworkAnonymizationKey::default(),
                    path
                )
                .is_some_and(|e| e.credentials().equals(&creds1)));
            // AUTH_SERVER credentials remain only if the setting does not change.
            let server_entry = cache
                .lookup_by_path(
                    &scheme_host_port,
                    Target::Server,
                    &NetworkAnonymizationKey::default(),
                    path,
                )
                .cloned();
            assert_eq!(initially == to, server_entry.is_some());
            if let Some(entry) = server_entry {
                assert!(entry.credentials().equals(&creds2));
            }
        }
    }
}

/// `AddPath`: the paths of an entry, with the enclosing paths kept.
#[test]
fn add_path() {
    let mut entry = Entry::new();
    entry.add_path("/1/2/3/4/5/x.txt");
    entry.add_path("/1/2/3/4/5/y.txt");
    entry.add_path("/1/2/3/4/5/z.txt");
    assert_eq!(1, entry.paths.len());
    assert_eq!(Some(&"/1/2/3/4/5/".to_owned()), entry.paths.front());

    entry.add_path("/1/XXX/q");
    assert_eq!(2, entry.paths.len());
    assert_eq!(Some(&"/1/XXX/".to_owned()), entry.paths.front());
    assert_eq!(Some(&"/1/2/3/4/5/".to_owned()), entry.paths.back());

    entry.add_path("/1/2/3/4/x.txt");
    assert_eq!(2, entry.paths.len());
    assert_eq!(Some(&"/1/2/3/4/".to_owned()), entry.paths.front());
    assert_eq!(Some(&"/1/XXX/".to_owned()), entry.paths.back());

    entry.add_path("/1/2/3/x");
    assert_eq!(2, entry.paths.len());
    assert_eq!(Some(&"/1/2/3/".to_owned()), entry.paths.front());
    assert_eq!(Some(&"/1/XXX/".to_owned()), entry.paths.back());

    entry.add_path("/index.html");
    assert_eq!(1, entry.paths.len());
    assert_eq!(Some(&"/".to_owned()), entry.paths.front());
}

/// `AddToExistingEntry`: adding to an existing realm keeps its entry and paths.
#[test]
fn add_to_existing_entry() {
    let mut cache = HttpAuthCache::new(false);
    let scheme_host_port = shp("http://www.foobar.com:70");
    let auth_challenge = b"Basic realm=MyRealm";
    let realm = "MyRealm";
    let orig_entry = ptr(Some(cache.add(
        &scheme_host_port,
        Target::Server,
        realm,
        Scheme::Basic,
        &nak(),
        auth_challenge,
        &creds("user1", "password1"),
        "/x/y/z/",
    )));
    cache.add(
        &scheme_host_port,
        Target::Server,
        realm,
        Scheme::Basic,
        &nak(),
        auth_challenge,
        &creds("user2", "password2"),
        "/z/y/x/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        realm,
        Scheme::Basic,
        &nak(),
        auth_challenge,
        &creds("user3", "password3"),
        "/z/y",
    );
    let entry_ptr = ptr(cache.lookup(
        &scheme_host_port,
        Target::Server,
        realm,
        Scheme::Basic,
        &nak(),
    ));
    assert_eq!(orig_entry, entry_ptr);
    let entry = cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            realm,
            Scheme::Basic,
            &nak(),
        )
        .cloned()
        .expect("entry");
    assert!(entry.credentials().equals(&creds("user3", "password3")));
    assert_eq!(2, entry.paths.len());
    assert_eq!(Some(&"/z/".to_owned()), entry.paths.front());
    assert_eq!(Some(&"/x/y/z/".to_owned()), entry.paths.back());
}

/// `Remove`: an entry is removed only when the credentials match.
#[test]
fn remove() {
    let scheme_host_port = shp("http://foobar2.com");
    let mut cache = HttpAuthCache::new(false);
    let alice = creds("alice", "123");
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm1",
        &alice,
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM2,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm2",
        &creds("bob", "princess"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM3,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm3",
        &creds("admin", "password"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM3,
        Scheme::Digest,
        &nak(),
        b"digest realm=Realm3",
        &creds("root", "wilecoyote"),
        "/",
    );

    assert!(!cache.remove(
        &scheme_host_port,
        Target::Server,
        REALM5,
        Scheme::Basic,
        &nak(),
        &alice
    ));
    assert!(!cache.remove(
        &shp("http://foobar2.com:100"),
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        &alice
    ));
    assert!(!cache.remove(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        &creds("alice2", "123")
    ));
    assert!(!cache.remove(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        &creds("alice", "1234")
    ));
    assert!(!cache.remove(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Digest,
        &nak(),
        &alice
    ));
    assert!(cache.remove(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        &alice
    ));
    assert!(!cache.remove(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        &alice
    ));
    assert!(cache.remove(
        &scheme_host_port,
        Target::Server,
        REALM3,
        Scheme::Digest,
        &nak(),
        &creds("root", "wilecoyote")
    ));
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM3,
        Scheme::Digest,
        &nak(),
        b"digest realm=Realm3",
        &creds("root", "wilecoyote"),
        "/",
    );
    assert!(cache.remove(
        &scheme_host_port,
        Target::Server,
        REALM3,
        Scheme::Basic,
        &nak(),
        &creds("admin", "password")
    ));
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM3,
            Scheme::Digest,
            &nak()
        )
        .is_some());
}

/// `30 May 2018 12:00:00` in UTC, as `base::Time::FromString` gives it when
/// the local time zone is UTC.
fn may_30_2018_at(hour: i64, minute: i64, second: i64) -> Time {
    Time::from_time_t(1_527_681_600 + hour * 3600 + minute * 60 + second)
}

/// `DoesUrlMatchFilter`: the registerable domain of the URL, or its host if
/// there is none, is in `domains`.
fn does_url_match_filter(domains: &std::collections::BTreeSet<String>, url: &GURL) -> bool {
    let graph = RuleList::new(&["com"], &[]);
    let registerable_domain = get_domain_and_registry_for_url(
        &Url::default(),
        &graph,
        url,
        PrivateRegistryFilter::IncludePrivateRegistries,
    );
    let key = if registerable_domain.is_empty() {
        String::from_utf8_lossy(url.host()).into_owned()
    } else {
        registerable_domain
    };
    domains.contains(&key)
}

/// `ClearEntriesAddedBetweenNothingToClear`.
#[test]
fn clear_entries_added_between_nothing_to_clear() {
    let mut cache = HttpAuthCache::new(false);
    assert!(!cache.clear_entries_added_between(Time::from_origin(TimeDelta::MIN), Time::MAX, None));
}

/// `ClearAllEntriesNothingToClear`.
#[test]
fn clear_all_entries_nothing_to_clear() {
    let mut cache = HttpAuthCache::new(false);
    assert!(!cache.clear_all_entries());
}

/// `ClearEntriesAddedBetween`: only the entries created in the range go.
#[test]
fn clear_entries_added_between() {
    let scheme_host_port = shp("http://foobar.com");
    let start_time = may_30_2018_at(12, 0, 0);
    let test_clock = FixedClock::at(start_time);
    let mut cache = HttpAuthCache::new(false);
    cache.set_clock_for_testing(Rc::new(test_clock.clone()));

    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm1",
        &creds("alice", "123"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM2,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm2",
        &creds("root", "wilecoyote"),
        "/",
    );
    test_clock.advance(TimeDelta::from_secs(10)); // Time now 12:00:10
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM3,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm3",
        &creds("alice2", "1234"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM4,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm4",
        &creds("username", "password"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM2,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm2",
        &creds("admin", "password"),
        "/baz/",
    );
    test_clock.advance(TimeDelta::from_secs(10)); // Time now 12:00:20
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM5,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm5",
        &creds("alice3", "12345"),
        "/",
    );

    let test_time1 = may_30_2018_at(12, 0, 5);
    let test_time2 = may_30_2018_at(12, 0, 15);
    assert!(cache.clear_entries_added_between(test_time1, test_time2, None));
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_some());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM2,
            Scheme::Basic,
            &nak()
        )
        .is_some());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM5,
            Scheme::Basic,
            &nak()
        )
        .is_some());
    assert!(cache
        .lookup_by_path(&scheme_host_port, Target::Server, &nak(), "/baz/")
        .is_some());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM3,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM4,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(!cache.clear_entries_added_between(test_time1, test_time2, None));

    assert!(cache.clear_entries_added_between(
        start_time - TimeDelta::from_secs(1),
        Time::MAX,
        None
    ));
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM2,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup_by_path(&scheme_host_port, Target::Server, &nak(), "/baz/")
        .is_none());
    assert!(!cache.clear_entries_added_between(
        start_time - TimeDelta::from_secs(1),
        Time::MAX,
        None
    ));
}

/// `ClearEntriesAddedBetweenByFilter`: the URL filter keeps the other host.
#[test]
fn clear_entries_added_between_by_filter() {
    let scheme_host_port_1 = shp("http://foobar.com");
    let scheme_host_port_2 = shp("http://foobar2.com");
    let test_clock = FixedClock::new();
    let mut cache = HttpAuthCache::new(false);
    cache.set_clock_for_testing(Rc::new(test_clock));

    cache.add(
        &scheme_host_port_1,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm1",
        &creds("alice", "123"),
        "/",
    );
    cache.add(
        &scheme_host_port_2,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm1",
        &creds("root", "wilecoyote"),
        "/",
    );

    let domains: std::collections::BTreeSet<String> =
        std::iter::once(String::from_utf8_lossy(scheme_host_port_1.host()).into_owned()).collect();
    let filter = |url: &GURL| does_url_match_filter(&domains, url);
    assert!(cache.clear_entries_added_between(
        Time::from_origin(TimeDelta::MIN),
        Time::MAX,
        Some(&filter)
    ));
    assert!(cache
        .lookup(
            &scheme_host_port_1,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup(
            &scheme_host_port_2,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_some());
    assert!(!cache.clear_entries_added_between(
        Time::from_origin(TimeDelta::MIN),
        Time::MAX,
        Some(&filter)
    ));
}

/// `ClearEntriesAddedBetweenWithAllTimeValues`: the minimum and maximum times
/// with no filter clear everything.
#[test]
fn clear_entries_added_between_with_all_time_values() {
    let scheme_host_port = shp("http://foobar.com");
    let test_clock = FixedClock::new();
    let mut cache = HttpAuthCache::new(false);
    cache.set_clock_for_testing(Rc::new(test_clock.clone()));

    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm1",
        &creds("alice", "123"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM2,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm2",
        &creds("root", "wilecoyote"),
        "/",
    );
    test_clock.advance(TimeDelta::from_secs(10));
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM3,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm3",
        &creds("alice2", "1234"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM4,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm4",
        &creds("username", "password"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM2,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm2",
        &creds("admin", "password"),
        "/baz/",
    );

    assert!(cache.clear_entries_added_between(Time::from_origin(TimeDelta::MIN), Time::MAX, None));
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM2,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup_by_path(&scheme_host_port, Target::Server, &nak(), "/baz/")
        .is_none());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM3,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM4,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(!cache.clear_entries_added_between(Time::from_origin(TimeDelta::MIN), Time::MAX, None));
}

/// `ClearAllEntries`.
#[test]
fn clear_all_entries() {
    let scheme_host_port = shp("http://foobar.com");
    let test_clock = FixedClock::new();
    let mut cache = HttpAuthCache::new(false);
    cache.set_clock_for_testing(Rc::new(test_clock.clone()));

    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm1",
        &creds("alice", "123"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM2,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm2",
        &creds("root", "wilecoyote"),
        "/",
    );
    test_clock.advance(TimeDelta::from_secs(10));
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM3,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm3",
        &creds("alice2", "1234"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM4,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm4",
        &creds("username", "password"),
        "/",
    );
    cache.add(
        &scheme_host_port,
        Target::Server,
        REALM2,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm2",
        &creds("admin", "password"),
        "/baz/",
    );
    test_clock.advance(TimeDelta::from_secs(55));
    assert!(cache.clear_all_entries());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM2,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup_by_path(&scheme_host_port, Target::Server, &nak(), "/baz/")
        .is_none());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM3,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM4,
            Scheme::Basic,
            &nak()
        )
        .is_none());
    assert!(!cache.clear_all_entries());
}

/// `UpdateStaleChallenge`: the nonce count restarts, and only for an existing
/// entry.
#[test]
fn update_stale_challenge() {
    let mut cache = HttpAuthCache::new(false);
    let scheme_host_port = shp("http://foobar2.com");
    let entry = cache.add(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Digest,
        &nak(),
        b"Digest realm=Realm1,nonce=\"s3MzvFhaBAA=4c520af5acd9d8d7ae26947529d18c8eae1e98f4\"",
        &creds("realm-digest-user", "realm-digest-password"),
        "/baz/index.html",
    );
    assert_eq!(2, entry.increment_nonce_count());
    assert_eq!(3, entry.increment_nonce_count());
    assert_eq!(4, entry.increment_nonce_count());

    let update_success = cache.update_stale_challenge(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Digest,
        &nak(),
        b"Digest realm=Realm1,nonce=\"claGgoRXBAA=7583377687842fdb7b56ba0555d175baa0b800e3\",stale=\"true\"",
    );
    assert!(update_success);
    let entry = cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Digest,
            &nak(),
        )
        .expect("entry after update");
    assert_eq!(2, entry.increment_nonce_count());

    let update_failure = cache.update_stale_challenge(
        &scheme_host_port,
        Target::Server,
        REALM2,
        Scheme::Digest,
        &nak(),
        b"Digest realm=Realm2,nonce=\"claGgoRXBAA=7583377687842fdb7b56ba0555d175baa0b800e3\",stale=\"true\"",
    );
    assert!(!update_failure);
}

/// `CopyProxyEntriesFrom`: proxy entries are copied with their paths and
/// nonce counts. Server entries are not copied.
#[test]
fn copy_proxy_entries_from() {
    let scheme_host_port = shp("http://example.com");
    let path = "/some/path";
    let another_path = "/another/path";
    let mut first_cache = HttpAuthCache::new(false);
    first_cache.add(
        &scheme_host_port,
        Target::Proxy,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm1",
        &creds("alice", "123"),
        path,
    );
    first_cache.add(
        &scheme_host_port,
        Target::Proxy,
        REALM2,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm2",
        &creds("alice2", "1234"),
        path,
    );
    first_cache.add(
        &scheme_host_port,
        Target::Proxy,
        REALM3,
        Scheme::Digest,
        &nak(),
        b"digest realm=Realm3",
        &creds("root", "wilecoyote"),
        path,
    );
    let entry = first_cache.add(
        &scheme_host_port,
        Target::Proxy,
        REALM3,
        Scheme::Digest,
        &nak(),
        b"digest realm=Realm3",
        &creds("root", "wilecoyote"),
        another_path,
    );
    assert_eq!(2, entry.increment_nonce_count());
    first_cache.add(
        &scheme_host_port,
        Target::Server,
        REALM1,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm1",
        &creds("alice", "123"),
        path,
    );

    let mut second_cache = HttpAuthCache::new(false);
    second_cache.add(
        &scheme_host_port,
        Target::Proxy,
        REALM3,
        Scheme::Digest,
        &nak(),
        b"digest realm=Realm3",
        &creds("alice2", "1234"),
        path,
    );
    second_cache.add(
        &scheme_host_port,
        Target::Proxy,
        REALM4,
        Scheme::Basic,
        &nak(),
        b"basic realm=Realm4",
        &creds("admin", "root"),
        path,
    );
    second_cache.copy_proxy_entries_from(&first_cache);

    let entry = second_cache
        .lookup(
            &scheme_host_port,
            Target::Proxy,
            REALM1,
            Scheme::Basic,
            &nak(),
        )
        .expect("realm1");
    assert!(entry.credentials().equals(&creds("alice", "123")));
    let entry = second_cache
        .lookup(
            &scheme_host_port,
            Target::Proxy,
            REALM2,
            Scheme::Basic,
            &nak(),
        )
        .expect("realm2");
    assert!(entry.credentials().equals(&creds("alice2", "1234")));
    let entry = second_cache
        .lookup(
            &scheme_host_port,
            Target::Proxy,
            REALM3,
            Scheme::Digest,
            &nak(),
        )
        .expect("realm3");
    assert!(entry.credentials().equals(&creds("root", "wilecoyote")));
    assert_eq!(3, entry.increment_nonce_count());
    let entry = second_cache
        .lookup_by_path(&scheme_host_port, Target::Proxy, &nak(), another_path)
        .expect("another path");
    assert!(entry.credentials().equals(&creds("root", "wilecoyote")));
    let entry = second_cache
        .lookup(
            &scheme_host_port,
            Target::Proxy,
            REALM4,
            Scheme::Basic,
            &nak(),
        )
        .expect("realm4");
    assert!(entry.credentials().equals(&creds("admin", "root")));

    assert!(first_cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_some());
    assert!(second_cache
        .lookup(
            &scheme_host_port,
            Target::Server,
            REALM1,
            Scheme::Basic,
            &nak()
        )
        .is_none());
}

/// The eviction tests of `HttpAuthCacheEvictionTest`.
struct EvictionTest {
    scheme_host_port: SchemeHostPort,
    cache: HttpAuthCache,
}

impl EvictionTest {
    fn new() -> Self {
        Self {
            scheme_host_port: shp("http://www.google.com"),
            cache: HttpAuthCache::new(false),
        }
    }

    fn generate_realm(realm_i: usize) -> String {
        format!("Realm {realm_i}")
    }

    fn generate_path(realm_i: usize, path_i: usize) -> String {
        format!("/{realm_i}/{path_i}/x/y")
    }

    fn add_realm(&mut self, realm_i: usize) {
        self.add_path_to_realm(realm_i, 0);
    }

    fn add_path_to_realm(&mut self, realm_i: usize, path_i: usize) {
        self.cache.add(
            &self.scheme_host_port,
            Target::Server,
            &Self::generate_realm(realm_i),
            Scheme::Basic,
            &nak(),
            b"",
            &creds("username", "password"),
            &Self::generate_path(realm_i, path_i),
        );
    }

    fn check_realm_existence(&mut self, realm_i: usize, exists: bool) {
        let realm = Self::generate_realm(realm_i);
        let entry = self
            .cache
            .lookup(
                &self.scheme_host_port,
                Target::Server,
                &realm,
                Scheme::Basic,
                &nak(),
            )
            .map(|e| e.realm().to_owned());
        if exists {
            assert_eq!(Some(realm), entry);
        } else {
            assert_eq!(None, entry);
        }
    }

    fn check_path_existence(&mut self, realm_i: usize, path_i: usize, exists: bool) {
        let entry = self
            .cache
            .lookup_by_path(
                &self.scheme_host_port,
                Target::Server,
                &nak(),
                &Self::generate_path(realm_i, path_i),
            )
            .map(|e| e.realm().to_owned());
        if exists {
            assert_eq!(Some(Self::generate_realm(realm_i)), entry);
        } else {
            assert_eq!(None, entry);
        }
    }
}

/// `RealmEntryEviction`: the least recently used realm goes when the cache is
/// full.
#[test]
fn realm_entry_eviction() {
    let mut t = EvictionTest::new();
    let test_clock = FixedClock::new();
    t.cache
        .set_tick_clock_for_testing(Rc::new(test_clock.clone()));

    for i in 0..MAX_NUM_REALM_ENTRIES {
        t.add_realm(i);
        test_clock.advance(TimeDelta::from_secs(1));
    }
    for i in 0..MAX_NUM_REALM_ENTRIES {
        t.check_realm_existence(i, true);
        test_clock.advance(TimeDelta::from_secs(1));
    }
    for i in 0..3 {
        t.add_realm(i + MAX_NUM_REALM_ENTRIES);
        test_clock.advance(TimeDelta::from_secs(1));
    }
    for i in 0..3 {
        t.check_realm_existence(i, false);
        test_clock.advance(TimeDelta::from_secs(1));
    }
    for i in 0..MAX_NUM_REALM_ENTRIES {
        t.check_realm_existence(i + 3, true);
        test_clock.advance(TimeDelta::from_secs(1));
    }
    // The C++ test sets a null tick clock here. The cache keeps a clock, so the
    // system clock is set again.
    t.cache.set_tick_clock_for_testing(Rc::new(DefaultClock));
}

/// `RealmPathEviction`: the oldest path of a realm goes when it has too many.
#[test]
fn realm_path_eviction() {
    let mut t = EvictionTest::new();
    for i in 0..MAX_NUM_PATHS_PER_REALM_ENTRY {
        t.add_path_to_realm(0, i);
    }
    for i in 1..MAX_NUM_REALM_ENTRIES {
        t.add_realm(i);
    }
    for i in 0..3 {
        t.add_path_to_realm(0, i + MAX_NUM_PATHS_PER_REALM_ENTRY);
    }
    for i in 0..3 {
        t.check_path_existence(0, i, false);
    }
    for i in 0..MAX_NUM_PATHS_PER_REALM_ENTRY {
        t.check_path_existence(0, i + 3, true);
    }
    for i in 0..MAX_NUM_REALM_ENTRIES {
        t.check_realm_existence(i, true);
    }
}
