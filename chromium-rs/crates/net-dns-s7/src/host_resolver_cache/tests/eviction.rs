// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `net/dns/host_resolver_cache_unittest.cc`, see `super`.

use super::*;

/// Adds `name` with the endpoint `endpoint`, expiring `offset` from now.
fn add_with_offset(
    fx: &Fixture,
    cache: &mut HostResolverCache,
    name: &str,
    offset: TimeDelta,
    endpoint: IPEndPoint,
    source: HostResolverSource,
    secure: bool,
) {
    cache.set(
        data_box(
            name,
            AAAA,
            fx.now_ticks() + offset,
            fx.now() + offset,
            Source::Dns,
            vec![endpoint],
        ),
        &anonymous(),
        NO_NETWORK,
        source,
        secure,
    );
}

#[test]
fn evict_stale_results() {
    let fx = Fixture::new();
    let mut cache = fx.cache_with_max(2);
    let key = anonymous();
    let (name1, name2, name3) = ("foo1.test", "foo2.test", "foo3.test");
    add_with_offset(
        &fx,
        &mut cache,
        name1,
        TimeDelta::from_minutes(11),
        ipv6_endpoint("::1"),
        DNS,
        false,
    );
    cache.make_all_results_stale();
    add_with_offset(
        &fx,
        &mut cache,
        name2,
        TimeDelta::from_minutes(-4),
        ipv6_endpoint("2001:DB8::4"),
        DNS,
        false,
    );

    // `name1` is stale by generation, and `name2` by expiration.
    check_stale(
        &cache
            .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
        None,
        true,
    );
    let got = cache
        .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    assert!(got.is_stale());
    assert!(got.expired_by.is_some());
    assert!(!got.stale_by_generation);

    // The third entry makes the cache over-full, and both stale entries are
    // evicted, which leaves the third one.
    add_with_offset(
        &fx,
        &mut cache,
        name3,
        TimeDelta::from_minutes(8),
        ipv6_endpoint("2001:DB8::5"),
        DNS,
        false,
    );
    assert!(cache
        .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    assert!(cache
        .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    assert!(cache
        .lookup(name3, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert_eq!(cache.size_for_testing(), 1);
}

#[test]
fn evict_soonest_to_expire_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache_with_max(2);
    let key = anonymous();
    let (name1, name2, name3) = ("foo1.test", "foo2.test", "foo3.test");
    add_with_offset(
        &fx,
        &mut cache,
        name1,
        TimeDelta::from_minutes(11),
        ipv6_endpoint("::1"),
        DNS,
        false,
    );
    add_with_offset(
        &fx,
        &mut cache,
        name2,
        TimeDelta::from_minutes(4),
        ipv6_endpoint("2001:DB8::4"),
        DNS,
        false,
    );
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());

    // `name2` expires soonest, so it is evicted.
    add_with_offset(
        &fx,
        &mut cache,
        name3,
        TimeDelta::from_minutes(8),
        ipv6_endpoint("2001:DB8::5"),
        DNS,
        false,
    );
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    assert!(cache
        .lookup(name3, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
}

/// Equally soon to expire: the less secure result is evicted.
#[test]
fn evict_least_secure_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache_with_max(2);
    let key = anonymous();
    let (name1, name2, name3) = ("foo1.test", "foo2.test", "foo3.test");
    add_with_offset(
        &fx,
        &mut cache,
        name1,
        TimeDelta::from_minutes(2),
        ipv6_endpoint("::1"),
        DNS,
        true,
    );
    add_with_offset(
        &fx,
        &mut cache,
        name2,
        TimeDelta::from_minutes(2),
        ipv6_endpoint("2001:DB8::4"),
        DNS,
        false,
    );
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());

    add_with_offset(
        &fx,
        &mut cache,
        name3,
        TimeDelta::from_minutes(8),
        ipv6_endpoint("2001:DB8::5"),
        DNS,
        false,
    );
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    assert!(cache
        .lookup(name3, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
}

/// Equally soon to expire and equally secure: the oldest result is evicted.
#[test]
fn evict_oldest_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache_with_max(2);
    let key = anonymous();
    let (name1, name2, name3) = ("foo1.test", "foo2.test", "foo3.test");
    add_with_offset(
        &fx,
        &mut cache,
        name1,
        TimeDelta::from_minutes(2),
        ipv6_endpoint("::1"),
        DNS,
        false,
    );
    add_with_offset(
        &fx,
        &mut cache,
        name2,
        TimeDelta::from_minutes(2),
        ipv6_endpoint("2001:DB8::4"),
        DNS,
        false,
    );
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());

    add_with_offset(
        &fx,
        &mut cache,
        name3,
        TimeDelta::from_minutes(8),
        ipv6_endpoint("2001:DB8::5"),
        DNS,
        false,
    );
    assert!(cache
        .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup(name3, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
}

/// The expiration that counts for eviction is the monotonic one. Here the third
/// result expires in one minute by ticks, and in eight by wall time, so it is
/// the soonest to expire and is evicted.
#[test]
fn evict_latest_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache_with_max(2);
    let key = anonymous();
    let (name1, name2, name3) = ("foo1.test", "foo2.test", "foo3.test");
    add_with_offset(
        &fx,
        &mut cache,
        name1,
        TimeDelta::from_minutes(2),
        ipv6_endpoint("::1"),
        DNS,
        false,
    );
    add_with_offset(
        &fx,
        &mut cache,
        name2,
        TimeDelta::from_minutes(2),
        ipv6_endpoint("2001:DB8::4"),
        DNS,
        false,
    );
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());

    cache.set(
        data_box(
            name3,
            AAAA,
            fx.now_ticks() + TimeDelta::from_minutes(1),
            fx.now() + TimeDelta::from_minutes(8),
            Source::Dns,
            vec![ipv6_endpoint("2001:DB8::5")],
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup_stale(name3, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
}
