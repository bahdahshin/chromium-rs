// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_client_session_cache_unittest.cc`.
//!
//! The C++ tests use BoringSSL sessions and the memory coordinator. Here the
//! sessions are [`FakeSession`], and the memory notifications are direct calls
//! to `on_update_memory_limit` and `on_release_memory`. `base::MemoryLimit` is
//! not ported, so each test gives the scaled size and the threshold that the
//! limit has in the C++ test.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use net_base_s1::ip_address::IPAddress;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::Scheme;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::privacy_mode::PrivacyMode;
use net_base_s5::session_usage::SessionUsage;
use url_parse_s1::{gurl, Url};

use crate::ssl_client_session_cache::{
    Config, Key, MemoryPressureThreshold, SSLClientSessionCache, SslSession, SslSessionRef,
};

const TLS1_2_VERSION: u16 = 0x0303;
const TLS1_3_VERSION: u16 = 0x0304;

/// `SSL_DEFAULT_SESSION_TIMEOUT`: two hours.
const DEFAULT_SESSION_TIMEOUT: u32 = 7200;

/// A session with the fields that the cache reads.
struct FakeSession {
    version: u16,
    time: Cell<u64>,
    timeout: Cell<u32>,
}

impl SslSession for FakeSession {
    fn time(&self) -> u64 {
        self.time.get()
    }

    fn timeout(&self) -> u32 {
        self.timeout.get()
    }

    /// TLS 1.3 sessions are single use, as in BoringSSL.
    fn should_be_single_use(&self) -> bool {
        self.version >= TLS1_3_VERSION
    }

    fn copy_without_early_data(&self) -> Option<SslSessionRef> {
        Some(Rc::new(FakeSession {
            version: self.version,
            time: Cell::new(self.time.get()),
            timeout: Cell::new(self.timeout.get()),
        }))
    }
}

/// `NewSSLSession()`: a session created now, as `SSL_SESSION_new` does.
fn new_ssl_session(version: u16) -> SslSessionRef {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    Rc::new(FakeSession {
        version,
        time: Cell::new(secs),
        timeout: Cell::new(DEFAULT_SESSION_TIMEOUT),
    })
}

/// `MakeTestSession()`: a session created at `now` with the given timeout.
fn make_test_session(now: Time, timeout: TimeDelta) -> SslSessionRef {
    Rc::new(FakeSession {
        version: TLS1_2_VERSION,
        time: Cell::new(u64::try_from(now.to_time_t()).unwrap_or_default()),
        timeout: Cell::new(u32::try_from(timeout.in_secs()).unwrap_or_default()),
    })
}

/// `MakeTestClock()`: a clock set to `Time::FromTimeT(1000000000)`.
#[derive(Clone)]
struct TestClock {
    now: Rc<Cell<Time>>,
}

impl TestClock {
    fn new() -> Self {
        Self {
            now: Rc::new(Cell::new(Time::from_time_t(1_000_000_000))),
        }
    }

    fn now(&self) -> Time {
        self.now.get()
    }

    fn advance(&self, delta: TimeDelta) {
        self.now.set(self.now.get() + delta);
    }
}

impl Clock for TestClock {
    fn now(&self) -> Time {
        self.now.get()
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default() + TimeDelta::from_days(1)
    }
}

/// `MakeTestKey()`: the key for the server `host` on port 443.
fn make_test_key(host: &str) -> Key {
    Key {
        server: HostPortPair::new(host, 443),
        ..Key::default()
    }
}

/// `AddProxyChain()`.
fn add_proxy_chain(key: Key) -> Key {
    Key {
        proxy_chain: ProxyChain::from_scheme_and_host(
            Scheme::Https,
            HostPortPair::new("proxy", 999),
        ),
        proxy_chain_index: 0,
        ..key
    }
}

/// `WithProxyUsage()`.
fn with_proxy_usage(key: Key) -> Key {
    Key {
        session_usage: SessionUsage::Proxy,
        ..key
    }
}

fn site(url: &str) -> SchemefulSite {
    let graph = RuleList::new(&[], &[]);
    SchemefulSite::from_url(&Url::default(), &graph, &gurl(url))
}

/// `session.get() == cache.Lookup(key).get()`, for the sessions that the tests
/// keep. Pointers are compared with `Rc::ptr_eq`.
fn same_session(expected: &SslSessionRef, actual: &Option<SslSessionRef>) -> bool {
    actual
        .as_ref()
        .is_some_and(|actual| Rc::ptr_eq(expected, actual))
}

/// The memory notifications of the tests. The C++ notifies the memory limit
/// and releases the memory in one call, `SimulateMemoryLimitAndRelease`.
fn simulate_memory_limit_and_release(
    cache: &mut SSLClientSessionCache,
    ignore_memory_pressure: bool,
    stateful_memory_pressure: bool,
    scaled_max_entries: usize,
    threshold: MemoryPressureThreshold,
) {
    cache.on_update_memory_limit(stateful_memory_pressure, scaled_max_entries);
    cache.on_release_memory(
        ignore_memory_pressure,
        stateful_memory_pressure,
        scaled_max_entries,
        threshold,
    );
}

/// `Basic`: sessions are stored per key, and proxy keys are separate.
#[test]
fn basic() {
    let mut cache = SSLClientSessionCache::new(Config::default());
    let session1 = new_ssl_session(TLS1_2_VERSION);
    let session2 = new_ssl_session(TLS1_2_VERSION);
    let session3 = new_ssl_session(TLS1_2_VERSION);
    let session4 = new_ssl_session(TLS1_2_VERSION);
    let session5 = new_ssl_session(TLS1_2_VERSION);

    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert_eq!(0, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session1.clone()),
    );
    assert!(same_session(
        &session1,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert_eq!(1, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key2"),
        Some(session2.clone()),
    );
    assert!(same_session(
        &session1,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session2,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert_eq!(2, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session3.clone()),
    );
    assert!(same_session(
        &session3,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session2,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert_eq!(2, cache.size());

    cache.insert(
        cache.generation_number(),
        &add_proxy_chain(make_test_key("key1")),
        Some(session4.clone()),
    );
    assert!(same_session(
        &session3,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session4,
        &cache.lookup(&add_proxy_chain(make_test_key("key1")))
    ));
    assert_eq!(3, cache.size());

    cache.insert(
        cache.generation_number(),
        &with_proxy_usage(make_test_key("key1")),
        Some(session5.clone()),
    );
    assert!(same_session(
        &session3,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session5,
        &cache.lookup(&with_proxy_usage(make_test_key("key1")))
    ));
    assert_eq!(4, cache.size());

    cache.flush();
    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert!(cache.lookup(&make_test_key("key3")).is_none());
    assert!(cache
        .lookup(&add_proxy_chain(make_test_key("key1")))
        .is_none());
    assert!(cache
        .lookup(&with_proxy_usage(make_test_key("key1")))
        .is_none());
    assert_eq!(0, cache.size());
}

/// `BasicSingleUse`: a single use session is removed when it is looked up.
#[test]
fn basic_single_use() {
    let mut cache = SSLClientSessionCache::new(Config::default());
    let session1 = new_ssl_session(TLS1_3_VERSION);
    let session2 = new_ssl_session(TLS1_3_VERSION);
    let session3 = new_ssl_session(TLS1_3_VERSION);

    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert_eq!(0, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session1.clone()),
    );
    assert!(same_session(
        &session1,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert_eq!(0, cache.size());
    assert!(cache.lookup(&make_test_key("key1")).is_none());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session1.clone()),
    );
    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session1.clone()),
    );
    cache.insert(
        cache.generation_number(),
        &make_test_key("key2"),
        Some(session2.clone()),
    );
    assert!(same_session(
        &session1,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session2,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert_eq!(1, cache.size());

    assert!(same_session(
        &session1,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(cache.lookup(&make_test_key("key2")).is_none());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session1.clone()),
    );
    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session3.clone()),
    );
    cache.insert(
        cache.generation_number(),
        &make_test_key("key2"),
        Some(session2.clone()),
    );
    assert!(same_session(
        &session3,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session1,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session2,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert_eq!(0, cache.size());

    cache.flush();
    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert!(cache.lookup(&make_test_key("key3")).is_none());
    assert_eq!(0, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session1.clone()),
    );
    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session2.clone()),
    );
    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session3.clone()),
    );
    assert!(same_session(
        &session3,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session2,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(cache.lookup(&make_test_key("key1")).is_none());
}

/// `MixedUse`: a reusable session behind a single use one.
#[test]
fn mixed_use() {
    let mut cache = SSLClientSessionCache::new(Config::default());
    let session_single = new_ssl_session(TLS1_3_VERSION);
    let session_reuse = new_ssl_session(TLS1_2_VERSION);

    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert_eq!(0, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session_reuse.clone()),
    );
    assert!(same_session(
        &session_reuse,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert_eq!(1, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session_single.clone()),
    );
    assert!(same_session(
        &session_single,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert_eq!(0, cache.size());

    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert_eq!(0, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key2"),
        Some(session_single.clone()),
    );
    cache.insert(
        cache.generation_number(),
        &make_test_key("key2"),
        Some(session_single.clone()),
    );
    assert_eq!(1, cache.size());
    assert!(same_session(
        &session_single,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert!(same_session(
        &session_single,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert_eq!(0, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key2"),
        Some(session_single.clone()),
    );
    cache.insert(
        cache.generation_number(),
        &make_test_key("key2"),
        Some(session_reuse.clone()),
    );
    assert!(same_session(
        &session_reuse,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert!(same_session(
        &session_reuse,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert_eq!(1, cache.size());
}

/// `DoubleInsert`: the same session under two keys.
#[test]
fn double_insert() {
    let mut cache = SSLClientSessionCache::new(Config::default());
    let session = new_ssl_session(TLS1_2_VERSION);

    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert_eq!(0, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session.clone()),
    );
    assert!(same_session(
        &session,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert_eq!(1, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key2"),
        Some(session.clone()),
    );
    assert!(same_session(
        &session,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert_eq!(2, cache.size());

    cache.flush();
    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert_eq!(0, cache.size());
}

/// `MaxEntries`: the least recently used key goes when the cache is full.
#[test]
fn max_entries() {
    let config = Config {
        max_entries: 3,
        ..Config::default()
    };
    let mut cache = SSLClientSessionCache::new(config);
    let session1 = new_ssl_session(TLS1_2_VERSION);
    let session2 = new_ssl_session(TLS1_2_VERSION);
    let session3 = new_ssl_session(TLS1_2_VERSION);
    let session4 = new_ssl_session(TLS1_2_VERSION);

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session1.clone()),
    );
    cache.insert(
        cache.generation_number(),
        &make_test_key("key2"),
        Some(session2.clone()),
    );
    cache.insert(
        cache.generation_number(),
        &make_test_key("key3"),
        Some(session3.clone()),
    );
    assert!(same_session(
        &session1,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session2,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert!(same_session(
        &session3,
        &cache.lookup(&make_test_key("key3"))
    ));
    assert_eq!(3, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key4"),
        Some(session4.clone()),
    );
    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert!(same_session(
        &session4,
        &cache.lookup(&make_test_key("key4"))
    ));
    assert!(same_session(
        &session3,
        &cache.lookup(&make_test_key("key3"))
    ));
    assert!(same_session(
        &session2,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert_eq!(3, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session1.clone()),
    );
    assert!(same_session(
        &session1,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert!(same_session(
        &session2,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert!(same_session(
        &session3,
        &cache.lookup(&make_test_key("key3"))
    ));
    assert!(cache.lookup(&make_test_key("key4")).is_none());
    assert_eq!(3, cache.size());
}

/// `Expiration`: the expired sessions go at the expiration check.
#[test]
fn expiration() {
    const NUM_ENTRIES: usize = 20;
    const EXPIRATION_CHECK_COUNT: usize = 10;
    let timeout = TimeDelta::from_secs(1000);
    let config = Config {
        expiration_check_count: EXPIRATION_CHECK_COUNT,
        ..Config::default()
    };
    let clock = TestClock::new();
    let mut cache = SSLClientSessionCache::new(config);
    cache.set_clock_for_testing(Rc::new(clock.clone()));

    for i in 0..NUM_ENTRIES - 1 {
        let session = make_test_session(clock.now(), timeout);
        cache.insert(
            cache.generation_number(),
            &make_test_key(&i.to_string()),
            Some(session),
        );
    }
    assert_eq!(NUM_ENTRIES - 1, cache.size());

    clock.advance(timeout + timeout);
    let session = make_test_session(clock.now(), timeout);
    cache.insert(
        cache.generation_number(),
        &make_test_key("key"),
        Some(session.clone()),
    );
    assert_eq!(NUM_ENTRIES, cache.size());

    for _ in 0..EXPIRATION_CHECK_COUNT - 1 {
        cache.lookup(&make_test_key("key"));
    }
    assert_eq!(NUM_ENTRIES, cache.size());

    cache.lookup(&make_test_key("key"));
    assert_eq!(1, cache.size());
    assert!(same_session(&session, &cache.lookup(&make_test_key("key"))));
    for i in 0..NUM_ENTRIES - 1 {
        assert!(
            cache.lookup(&make_test_key(&i.to_string())).is_none(),
            "entry {i}"
        );
    }
}

/// `LookupExpirationCheck`: a lookup of an expired session removes it.
#[test]
fn lookup_expiration_check() {
    let config = Config {
        expiration_check_count: 1000,
        ..Config::default()
    };
    let timeout = TimeDelta::from_secs(1000);
    let clock = TestClock::new();
    let mut cache = SSLClientSessionCache::new(config);
    cache.set_clock_for_testing(Rc::new(clock.clone()));

    let mut session = make_test_session(clock.now(), timeout);
    cache.insert(
        cache.generation_number(),
        &make_test_key("key"),
        Some(session.clone()),
    );
    assert!(same_session(&session, &cache.lookup(&make_test_key("key"))));
    assert_eq!(1, cache.size());

    clock.advance(timeout + timeout);
    assert_eq!(1, cache.size());
    assert!(cache.lookup(&make_test_key("key")).is_none());
    assert_eq!(0, cache.size());

    cache.insert(
        cache.generation_number(),
        &make_test_key("key"),
        Some(session.clone()),
    );
    assert!(cache.lookup(&make_test_key("key")).is_none());
    assert_eq!(0, cache.size());

    session = make_test_session(clock.now(), timeout);
    cache.insert(
        cache.generation_number(),
        &make_test_key("key"),
        Some(session.clone()),
    );
    assert!(same_session(&session, &cache.lookup(&make_test_key("key"))));
    assert_eq!(1, cache.size());

    clock.advance(TimeDelta::from_secs(-2));
    assert!(cache.lookup(&make_test_key("key")).is_none());
    assert_eq!(0, cache.size());
}

/// `TestFlushOnMemoryNotifications`: without stateful memory pressure, the
/// moderate threshold removes the expired sessions and the critical one
/// flushes the cache.
#[test]
fn test_flush_on_memory_notifications() {
    let timeout = TimeDelta::from_secs(1000);
    let config = Config {
        expiration_check_count: 1000,
        ..Config::default()
    };
    let clock = TestClock::new();
    let mut cache = SSLClientSessionCache::new(config);
    cache.set_clock_for_testing(Rc::new(clock.clone()));

    let session1 = make_test_session(clock.now(), timeout);
    cache.insert(
        cache.generation_number(),
        &make_test_key("key1"),
        Some(session1.clone()),
    );
    assert!(same_session(
        &session1,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert_eq!(1, cache.size());

    clock.advance(timeout + timeout);
    let session2 = make_test_session(clock.now(), timeout);
    cache.insert(
        cache.generation_number(),
        &make_test_key("key2"),
        Some(session2.clone()),
    );
    assert_eq!(2, cache.size());

    simulate_memory_limit_and_release(
        &mut cache,
        false,
        false,
        0,
        MemoryPressureThreshold::AtOrBelowModerate,
    );
    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert!(cache.lookup(&make_test_key("key2")).is_some());
    assert_eq!(1, cache.size());

    simulate_memory_limit_and_release(
        &mut cache,
        false,
        false,
        0,
        MemoryPressureThreshold::AtOrBelowCritical,
    );
    assert_eq!(0, cache.size());
}

/// `MemoryPressure`: with stateful memory pressure the maximum size follows the
/// memory limit.
#[test]
fn memory_pressure() {
    let config = Config {
        max_entries: 10,
        expiration_check_count: 1000,
    };
    let mut cache = SSLClientSessionCache::new(config);
    assert_eq!(10, cache.max_size());

    for i in 0..10 {
        let session = new_ssl_session(TLS1_2_VERSION);
        cache.insert(
            cache.generation_number(),
            &make_test_key(&i.to_string()),
            Some(session),
        );
    }
    assert_eq!(10, cache.size());

    // The moderate limit scales the 10 entries to 5.
    simulate_memory_limit_and_release(
        &mut cache,
        false,
        true,
        5,
        MemoryPressureThreshold::AtOrBelowModerate,
    );
    assert_eq!(5, cache.max_size());
    assert_eq!(5, cache.size());
    for i in 0..5 {
        assert!(cache.lookup(&make_test_key(&i.to_string())).is_none());
    }
    for i in 5..10 {
        assert!(cache.lookup(&make_test_key(&i.to_string())).is_some());
    }

    // A limit of 0% scales to 0 entries.
    simulate_memory_limit_and_release(
        &mut cache,
        false,
        true,
        0,
        MemoryPressureThreshold::AtOrBelowCritical,
    );
    assert_eq!(0, cache.max_size());
    assert_eq!(0, cache.size());
    {
        let session = new_ssl_session(TLS1_2_VERSION);
        cache.insert(
            cache.generation_number(),
            &make_test_key("67"),
            Some(session),
        );
        assert_eq!(0, cache.size());
    }

    // The default limit scales back to 10 entries.
    simulate_memory_limit_and_release(&mut cache, false, true, 10, MemoryPressureThreshold::Above);
    assert_eq!(10, cache.max_size());
    assert_eq!(0, cache.size());
    for i in 0..10 {
        let session = new_ssl_session(TLS1_2_VERSION);
        cache.insert(
            cache.generation_number(),
            &make_test_key(&i.to_string()),
            Some(session),
        );
    }
    assert_eq!(10, cache.size());
}

/// `IgnoresMemoryPressureWhenFeatureEnabled`: the cache keeps its entries.
#[test]
fn ignores_memory_pressure_when_feature_enabled() {
    let config = Config {
        max_entries: 10,
        ..Config::default()
    };
    let mut cache = SSLClientSessionCache::new(config);
    assert_eq!(10, cache.max_size());
    for i in 0..10 {
        let session = new_ssl_session(TLS1_2_VERSION);
        cache.insert(
            cache.generation_number(),
            &make_test_key(&i.to_string()),
            Some(session),
        );
    }
    assert_eq!(10, cache.size());

    simulate_memory_limit_and_release(
        &mut cache,
        true,
        true,
        0,
        MemoryPressureThreshold::AtOrBelowCritical,
    );
    assert_eq!(10, cache.max_size());
    assert_eq!(10, cache.size());
    assert!(cache.lookup(&make_test_key("0")).is_some());
}

/// `ClearsCacheOnMemoryPressureWhenFeatureDisabled`: a critical limit clears
/// the cache.
#[test]
fn clears_cache_on_memory_pressure_when_feature_disabled() {
    let config = Config {
        max_entries: 10,
        ..Config::default()
    };
    let mut cache = SSLClientSessionCache::new(config);
    assert_eq!(10, cache.max_size());
    for i in 0..10 {
        let session = new_ssl_session(TLS1_2_VERSION);
        cache.insert(
            cache.generation_number(),
            &make_test_key(&i.to_string()),
            Some(session),
        );
    }
    assert_eq!(10, cache.size());

    simulate_memory_limit_and_release(
        &mut cache,
        false,
        true,
        0,
        MemoryPressureThreshold::AtOrBelowCritical,
    );
    assert_eq!(0, cache.max_size());
    assert_eq!(0, cache.size());
    assert!(cache.lookup(&make_test_key("0")).is_none());
}

/// `FlushForServer`: each flush removes the entries of its servers only.
#[test]
fn flush_for_server() {
    let mut cache = SSLClientSessionCache::new(Config::default());
    let site_a = site("https://a.test");
    let site_b = site("https://b.test");

    let key1 = Key {
        server: HostPortPair::new("a.test", 443),
        ..Key::default()
    };
    let session1 = new_ssl_session(TLS1_2_VERSION);
    cache.insert(cache.generation_number(), &key1, Some(session1.clone()));

    let key2 = Key {
        server: HostPortPair::new("a.test", 443),
        dest_ip_addr: Some(IPAddress::ipv4_localhost()),
        network_anonymization_key: NetworkAnonymizationKey::create_same_site(site_b),
        privacy_mode: PrivacyMode::Enabled,
        ..Key::default()
    };
    let session2 = new_ssl_session(TLS1_2_VERSION);
    cache.insert(cache.generation_number(), &key2, Some(session2.clone()));

    let key3 = Key {
        server: HostPortPair::new("a.test", 444),
        ..Key::default()
    };
    let session3 = new_ssl_session(TLS1_2_VERSION);
    cache.insert(cache.generation_number(), &key3, Some(session3.clone()));

    let key4 = Key {
        server: HostPortPair::new("b.test", 443),
        ..Key::default()
    };
    let session4 = new_ssl_session(TLS1_2_VERSION);
    cache.insert(cache.generation_number(), &key4, Some(session4.clone()));

    let key5 = Key {
        server: HostPortPair::new("b.test", 443),
        network_anonymization_key: NetworkAnonymizationKey::create_same_site(site_a),
        ..Key::default()
    };
    let session5 = new_ssl_session(TLS1_2_VERSION);
    cache.insert(cache.generation_number(), &key5, Some(session5.clone()));

    cache.flush_for_servers(&BTreeSet::from([HostPortPair::new("c.test", 443)]));
    assert_eq!(5, cache.size());
    assert!(same_session(&session1, &cache.lookup(&key1)));
    assert!(same_session(&session2, &cache.lookup(&key2)));
    assert!(same_session(&session3, &cache.lookup(&key3)));
    assert!(same_session(&session4, &cache.lookup(&key4)));
    assert!(same_session(&session5, &cache.lookup(&key5)));

    cache.flush_for_servers(&BTreeSet::from([HostPortPair::new("a.test", 443)]));
    assert_eq!(3, cache.size());
    assert!(cache.lookup(&key1).is_none());
    assert!(cache.lookup(&key2).is_none());
    assert!(same_session(&session3, &cache.lookup(&key3)));
    assert!(same_session(&session4, &cache.lookup(&key4)));
    assert!(same_session(&session5, &cache.lookup(&key5)));

    cache.flush_for_servers(&BTreeSet::from([HostPortPair::new("b.test", 443)]));
    assert_eq!(1, cache.size());
    assert!(cache.lookup(&key1).is_none());
    assert!(cache.lookup(&key2).is_none());
    assert!(same_session(&session3, &cache.lookup(&key3)));
    assert!(cache.lookup(&key4).is_none());
    assert!(cache.lookup(&key5).is_none());

    cache.flush_for_servers(&BTreeSet::from([HostPortPair::new("a.test", 444)]));
    assert_eq!(0, cache.size());
    assert!(cache.lookup(&key1).is_none());
    assert!(cache.lookup(&key2).is_none());
    assert!(cache.lookup(&key3).is_none());
    assert!(cache.lookup(&key4).is_none());
    assert!(cache.lookup(&key5).is_none());
}

/// `FlushForServers`: one call with three servers.
#[test]
fn flush_for_servers() {
    let mut cache = SSLClientSessionCache::new(Config::default());
    let site_a = site("https://a.test");
    let site_b = site("https://b.test");

    let key1 = Key {
        server: HostPortPair::new("a.test", 443),
        ..Key::default()
    };
    let session1 = new_ssl_session(TLS1_2_VERSION);
    cache.insert(cache.generation_number(), &key1, Some(session1));

    let key2 = Key {
        server: HostPortPair::new("a.test", 443),
        dest_ip_addr: Some(IPAddress::ipv4_localhost()),
        network_anonymization_key: NetworkAnonymizationKey::create_same_site(site_b),
        privacy_mode: PrivacyMode::Enabled,
        ..Key::default()
    };
    let session2 = new_ssl_session(TLS1_2_VERSION);
    cache.insert(cache.generation_number(), &key2, Some(session2));

    let key3 = Key {
        server: HostPortPair::new("a.test", 444),
        ..Key::default()
    };
    let session3 = new_ssl_session(TLS1_2_VERSION);
    cache.insert(cache.generation_number(), &key3, Some(session3.clone()));

    let key4 = Key {
        server: HostPortPair::new("b.test", 443),
        ..Key::default()
    };
    let session4 = new_ssl_session(TLS1_2_VERSION);
    cache.insert(cache.generation_number(), &key4, Some(session4));

    let key5 = Key {
        server: HostPortPair::new("b.test", 443),
        network_anonymization_key: NetworkAnonymizationKey::create_same_site(site_a),
        ..Key::default()
    };
    let session5 = new_ssl_session(TLS1_2_VERSION);
    cache.insert(cache.generation_number(), &key5, Some(session5));

    cache.flush_for_servers(&BTreeSet::from([
        HostPortPair::new("c.test", 443),
        HostPortPair::new("a.test", 443),
        HostPortPair::new("b.test", 443),
    ]));
    assert_eq!(1, cache.size());
    assert!(cache.lookup(&key1).is_none());
    assert!(cache.lookup(&key2).is_none());
    assert!(same_session(&session3, &cache.lookup(&key3)));
    assert!(cache.lookup(&key4).is_none());
    assert!(cache.lookup(&key5).is_none());
}

/// `InsertStaleConfigId`: an insert with an old generation number is ignored.
#[test]
fn insert_stale_config_id() {
    let mut cache = SSLClientSessionCache::new(Config::default());
    let session1 = new_ssl_session(TLS1_2_VERSION);
    let session2 = new_ssl_session(TLS1_2_VERSION);
    let session3 = new_ssl_session(TLS1_2_VERSION);
    let session4 = new_ssl_session(TLS1_2_VERSION);
    let session5 = new_ssl_session(TLS1_2_VERSION);
    let session6 = new_ssl_session(TLS1_2_VERSION);
    let session7 = new_ssl_session(TLS1_2_VERSION);
    let session8 = new_ssl_session(TLS1_2_VERSION);
    let session9 = new_ssl_session(TLS1_2_VERSION);

    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert_eq!(0, cache.size());

    let generation_number_0 = cache.generation_number();
    cache.insert(
        generation_number_0,
        &make_test_key("key1"),
        Some(session1.clone()),
    );
    assert!(same_session(
        &session1,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert_eq!(1, cache.size());

    cache.flush();
    assert_eq!(0, cache.size());

    cache.insert(generation_number_0, &make_test_key("key1"), Some(session2));
    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert_eq!(0, cache.size());

    let generation_number_1 = cache.generation_number();
    cache.insert(
        generation_number_1,
        &make_test_key("key1"),
        Some(session3.clone()),
    );
    assert!(same_session(
        &session3,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert_eq!(1, cache.size());

    cache.flush();
    assert_eq!(0, cache.size());

    cache.insert(generation_number_0, &make_test_key("key1"), Some(session4));
    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert_eq!(0, cache.size());

    cache.insert(generation_number_1, &make_test_key("key1"), Some(session5));
    assert!(cache.lookup(&make_test_key("key1")).is_none());
    assert_eq!(0, cache.size());

    let generation_number_2 = cache.generation_number();
    cache.insert(
        generation_number_2,
        &make_test_key("key1"),
        Some(session6.clone()),
    );
    assert!(same_session(
        &session6,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert_eq!(1, cache.size());

    cache.insert(
        generation_number_2,
        &make_test_key("key2"),
        Some(session7.clone()),
    );
    assert!(same_session(
        &session7,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert_eq!(2, cache.size());

    cache.flush_for_servers(&BTreeSet::from([HostPortPair::new("key2", 443)]));
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert!(same_session(
        &session6,
        &cache.lookup(&make_test_key("key1"))
    ));
    assert_eq!(1, cache.size());

    cache.insert(generation_number_2, &make_test_key("key2"), Some(session8));
    assert!(cache.lookup(&make_test_key("key2")).is_none());
    assert_eq!(1, cache.size());

    let generation_number_3 = cache.generation_number();
    cache.insert(
        generation_number_3,
        &make_test_key("key2"),
        Some(session9.clone()),
    );
    assert!(same_session(
        &session9,
        &cache.lookup(&make_test_key("key2"))
    ));
    assert_eq!(2, cache.size());
}
