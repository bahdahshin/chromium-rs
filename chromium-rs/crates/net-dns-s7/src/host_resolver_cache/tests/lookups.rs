// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `CacheAResult` to `LookupNameIsCanonicalized` of
//! `net/dns/host_resolver_cache_unittest.cc`.

use super::*;

#[test]
fn cache_a_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let endpoints = vec![endpoint(1, 2, 3, 4), endpoint(2, 3, 4, 5)];
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        data_box(name, A, expiration, timed, Source::Dns, endpoints.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let want = Want {
        name,
        qtype: A,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    let hit = cache.lookup(name, &key, NO_NETWORK, A, DNS, Some(false));
    check_data(hit.expect("a hit"), &want, &endpoints, &[], &[]);
    let hit = cache.lookup(name, &key, NO_NETWORK, UNSPECIFIED, DNS, Some(false));
    check_data(hit.expect("a hit"), &want, &endpoints, &[], &[]);
    let hit = cache.lookup(name, &key, NO_NETWORK, A, ANY, Some(false));
    check_data(hit.expect("a hit"), &want, &endpoints, &[], &[]);
    let hit = cache.lookup(name, &key, NO_NETWORK, A, DNS, None);
    check_data(hit.expect("a hit"), &want, &endpoints, &[], &[]);

    assert!(cache
        .lookup(name, &key, NO_NETWORK, AAAA, DNS, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, A, SYSTEM, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, A, DNS, Some(true))
        .is_none());

    let stale = cache
        .lookup_stale(name, &key, NO_NETWORK, A, DNS, Some(false))
        .expect("a stale hit");
    check_not_stale(&stale);
    check_data(stale.result, &want, &endpoints, &[], &[]);
    let stale = cache
        .lookup_stale(name, &key, NO_NETWORK, UNSPECIFIED, DNS, Some(false))
        .expect("a stale hit");
    check_not_stale(&stale);
    check_data(stale.result, &want, &endpoints, &[], &[]);
    let stale = cache
        .lookup_stale(name, &key, NO_NETWORK, A, ANY, Some(false))
        .expect("a stale hit");
    check_not_stale(&stale);
    check_data(stale.result, &want, &endpoints, &[], &[]);
    let stale = cache
        .lookup_stale(name, &key, NO_NETWORK, A, DNS, None)
        .expect("a stale hit");
    check_not_stale(&stale);
    check_data(stale.result, &want, &endpoints, &[], &[]);

    assert!(cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, DNS, Some(false))
        .is_none());
    assert!(cache
        .lookup_stale(name, &key, NO_NETWORK, A, SYSTEM, Some(false))
        .is_none());
    assert!(cache
        .lookup_stale(name, &key, NO_NETWORK, A, DNS, Some(true))
        .is_none());
}

#[test]
fn cache_partitions_by_target_network() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let endpoints = vec![endpoint(1, 2, 3, 4)];
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let want = Want {
        name,
        qtype: A,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    let key = anonymous();

    // After caching for NETWORK_100, only lookups for NETWORK_100 succeed.
    cache.set(
        data_box(name, A, expiration, timed, Source::Dns, endpoints.clone()),
        &key,
        NETWORK_100,
        DNS,
        false,
    );
    check_data(
        cache
            .lookup(name, &key, NETWORK_100, A, DNS, Some(false))
            .expect("a hit"),
        &want,
        &endpoints,
        &[],
        &[],
    );
    assert!(cache
        .lookup(name, &key, NETWORK_200, A, DNS, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, A, DNS, Some(false))
        .is_none());

    // Then if the same result is also cached for NETWORK_200, only lookups for
    // NETWORK_100 and NETWORK_200 succeed.
    cache.set(
        data_box(name, A, expiration, timed, Source::Dns, endpoints.clone()),
        &key,
        NETWORK_200,
        DNS,
        false,
    );
    check_data(
        cache
            .lookup(name, &key, NETWORK_200, A, DNS, Some(false))
            .expect("a hit"),
        &want,
        &endpoints,
        &[],
        &[],
    );
    assert!(cache
        .lookup(name, &key, NO_NETWORK, A, DNS, Some(false))
        .is_none());
}

#[test]
fn cache_aaaa_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let endpoints = vec![ipv6_endpoint("::1"), ipv6_endpoint("2001:DB8::4")];
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        data_box(
            name,
            AAAA,
            expiration,
            timed,
            Source::Dns,
            endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let want = Want {
        name,
        qtype: AAAA,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, DNS, Some(false))
            .expect("a hit"),
        &want,
        &endpoints,
        &[],
        &[],
    );
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, UNSPECIFIED, DNS, Some(false))
            .expect("a hit"),
        &want,
        &endpoints,
        &[],
        &[],
    );
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, ANY, Some(false))
            .expect("a hit"),
        &want,
        &endpoints,
        &[],
        &[],
    );
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, DNS, None)
            .expect("a hit"),
        &want,
        &endpoints,
        &[],
        &[],
    );

    assert!(cache
        .lookup(name, &key, NO_NETWORK, A, DNS, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, AAAA, SYSTEM, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, AAAA, DNS, Some(true))
        .is_none());

    for (query_type, source, secure) in [
        (AAAA, DNS, Some(false)),
        (UNSPECIFIED, DNS, Some(false)),
        (AAAA, ANY, Some(false)),
        (AAAA, DNS, None),
    ] {
        let stale = cache
            .lookup_stale(name, &key, NO_NETWORK, query_type, source, secure)
            .expect("a stale hit");
        check_not_stale(&stale);
        check_data(stale.result, &want, &endpoints, &[], &[]);
    }

    assert!(cache
        .lookup_stale(name, &key, NO_NETWORK, A, DNS, Some(false))
        .is_none());
    assert!(cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, SYSTEM, Some(false))
        .is_none());
    assert!(cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, DNS, Some(true))
        .is_none());
}

#[test]
fn cache_https_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let metadatas = vec![
        (2, metadata(&["h2", "h3"], name)),
        (1, metadata(&["h2"], name)),
    ];
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        metadata_box(
            name,
            HTTPS,
            expiration,
            timed,
            Source::Dns,
            metadatas.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let want = Want {
        name,
        qtype: HTTPS,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    check_metadata(
        cache
            .lookup(name, &key, NO_NETWORK, HTTPS, DNS, Some(false))
            .expect("a hit"),
        &want,
        &metadatas,
    );
    check_metadata(
        cache
            .lookup(name, &key, NO_NETWORK, UNSPECIFIED, DNS, Some(false))
            .expect("a hit"),
        &want,
        &metadatas,
    );
    check_metadata(
        cache
            .lookup(name, &key, NO_NETWORK, HTTPS, ANY, Some(false))
            .expect("a hit"),
        &want,
        &metadatas,
    );
    check_metadata(
        cache
            .lookup(name, &key, NO_NETWORK, HTTPS, DNS, None)
            .expect("a hit"),
        &want,
        &metadatas,
    );

    assert!(cache
        .lookup(name, &key, NO_NETWORK, A, DNS, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, HTTPS, SYSTEM, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, HTTPS, DNS, Some(true))
        .is_none());

    for (query_type, source, secure) in [
        (HTTPS, DNS, Some(false)),
        (UNSPECIFIED, DNS, Some(false)),
        (HTTPS, ANY, Some(false)),
        (HTTPS, DNS, None),
    ] {
        let stale = cache
            .lookup_stale(name, &key, NO_NETWORK, query_type, source, secure)
            .expect("a stale hit");
        check_not_stale(&stale);
        check_metadata(stale.result, &want, &metadatas);
    }

    assert!(cache
        .lookup_stale(name, &key, NO_NETWORK, A, DNS, Some(false))
        .is_none());
    assert!(cache
        .lookup_stale(name, &key, NO_NETWORK, HTTPS, SYSTEM, Some(false))
        .is_none());
    assert!(cache
        .lookup_stale(name, &key, NO_NETWORK, HTTPS, DNS, Some(true))
        .is_none());
}

/// Domain names containing scheme or port are not handled differently from
/// other names: an entry is found only with the exact same name.
#[test]
fn respects_scheme_and_port_in_name() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name_with_scheme = "_411._https.foo.test";
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        metadata_box(
            name_with_scheme,
            HTTPS,
            expiration,
            timed,
            Source::Dns,
            vec![(4, metadata(&["foo"], name_with_scheme))],
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let name_without_scheme = "foo.test";
    cache.set(
        metadata_box(
            name_without_scheme,
            HTTPS,
            expiration,
            timed,
            Source::Dns,
            vec![(7, metadata(&["bar"], name_without_scheme))],
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let got = cache
        .lookup(name_with_scheme, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a hit");
    check_metadata(
        got,
        &Want {
            name: name_with_scheme,
            qtype: HTTPS,
            source: Source::Dns,
            expiration: Some(expiration),
            timed_expiration: Some(timed),
        },
        &[(4, metadata(&["foo"], name_with_scheme))],
    );
    let got = cache
        .lookup(
            name_without_scheme,
            &key,
            NO_NETWORK,
            UNSPECIFIED,
            ANY,
            None,
        )
        .expect("a hit");
    check_metadata(
        got,
        &Want {
            name: name_without_scheme,
            qtype: HTTPS,
            source: Source::Dns,
            expiration: Some(expiration),
            timed_expiration: Some(timed),
        },
        &[(7, metadata(&["bar"], name_without_scheme))],
    );
}

#[test]
fn cache_https_alias_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let target = "target.test";
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        alias_box(name, HTTPS, expiration, timed, Source::Dns, target),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let want = Want {
        name,
        qtype: HTTPS,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    check_alias(
        cache
            .lookup(name, &key, NO_NETWORK, HTTPS, DNS, Some(false))
            .expect("a hit"),
        &want,
        target,
    );
    check_alias(
        cache
            .lookup(name, &key, NO_NETWORK, UNSPECIFIED, DNS, Some(false))
            .expect("a hit"),
        &want,
        target,
    );
    check_alias(
        cache
            .lookup(name, &key, NO_NETWORK, HTTPS, ANY, Some(false))
            .expect("a hit"),
        &want,
        target,
    );
    check_alias(
        cache
            .lookup(name, &key, NO_NETWORK, HTTPS, DNS, None)
            .expect("a hit"),
        &want,
        target,
    );

    assert!(cache
        .lookup(name, &key, NO_NETWORK, A, DNS, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, HTTPS, SYSTEM, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, HTTPS, DNS, Some(true))
        .is_none());
}

#[test]
fn results_can_be_updated() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let name2 = "goo.test";
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    let endpoints1 = vec![ipv6_endpoint("::1")];
    cache.set(
        data_box(
            name,
            AAAA,
            expiration,
            timed,
            Source::Dns,
            endpoints1.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    cache.set(
        data_box(
            name2,
            AAAA,
            expiration,
            timed,
            Source::Dns,
            endpoints1.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let want1 = Want {
        name,
        qtype: AAAA,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    let want2 = Want {
        name: name2,
        qtype: AAAA,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a hit"),
        &want1,
        &endpoints1,
        &[],
        &[],
    );
    check_data(
        cache
            .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a hit"),
        &want2,
        &endpoints1,
        &[],
        &[],
    );

    // Updating `name` replaces its endpoints, and leaves `name2` alone.
    let endpoints2 = vec![ipv6_endpoint("2001:DB8::4")];
    cache.set(
        data_box(
            name,
            AAAA,
            expiration,
            timed,
            Source::Dns,
            endpoints2.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a hit"),
        &want1,
        &endpoints2,
        &[],
        &[],
    );
    check_data(
        cache
            .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a hit"),
        &want2,
        &endpoints1,
        &[],
        &[],
    );
}

#[test]
fn update_can_replace_wildcard() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        alias_box(
            name,
            UNSPECIFIED,
            expiration,
            timed,
            Source::Dns,
            "target1.test",
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(cache.lookup(name, &key, NO_NETWORK, A, ANY, None).is_some());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, AAAA, ANY, None)
        .is_some());

    cache.set(
        alias_box(name, A, expiration, timed, Source::Dns, "target2.test"),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    // After the update the most recent entry is not a wildcard, so the lookup
    // succeeds only for the specific type.
    let want = Want {
        name,
        qtype: A,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    check_alias(
        cache
            .lookup(name, &key, NO_NETWORK, A, ANY, None)
            .expect("a hit"),
        &want,
        "target2.test",
    );
    assert!(cache
        .lookup(name, &key, NO_NETWORK, AAAA, ANY, None)
        .is_none());
}

#[test]
fn wildcard_update_can_replace_specifics() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        alias_box(name, A, expiration, timed, Source::Dns, "target1.test"),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    cache.set(
        alias_box(name, AAAA, expiration, timed, Source::Dns, "target2.test"),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let want_a = Want {
        name,
        qtype: A,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    let want_aaaa = Want {
        name,
        qtype: AAAA,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    check_alias(
        cache
            .lookup(name, &key, NO_NETWORK, A, ANY, None)
            .expect("a hit"),
        &want_a,
        "target1.test",
    );
    check_alias(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, ANY, None)
            .expect("a hit"),
        &want_aaaa,
        "target2.test",
    );
    assert!(cache
        .lookup(name, &key, NO_NETWORK, HTTPS, ANY, None)
        .is_none());

    // A wildcard result replaces both specific results.
    cache.set(
        alias_box(
            name,
            UNSPECIFIED,
            expiration,
            timed,
            Source::Dns,
            "target3.test",
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    let want_wild = Want {
        name,
        qtype: UNSPECIFIED,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    for query_type in [A, AAAA, HTTPS] {
        check_alias(
            cache
                .lookup(name, &key, NO_NETWORK, query_type, ANY, None)
                .expect("a hit"),
            &want_wild,
            "target3.test",
        );
    }
}

#[test]
fn lookup_name_is_canonicalized() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "fOO.test";
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        data_box(
            name,
            AAAA,
            expiration,
            timed,
            Source::Dns,
            vec![ipv6_endpoint("2001:DB8::4")],
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(cache
        .lookup("FOO.TEST", &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
}

/// Two entries with the same criteria except for the source, both insecure:
/// a wildcard lookup returns the most recently set one.
#[test]
fn prefer_more_recent_insecure_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let (exp, timed) = (fx.now_ticks() + ttl(), fx.now() + ttl());
    let new_endpoints = vec![ipv6_endpoint("2001:DB8::8")];
    let old_endpoints = vec![ipv6_endpoint("2001:DB8::7")];
    let key = anonymous();
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, old_endpoints.clone()),
        &key,
        NO_NETWORK,
        SYSTEM,
        false,
    );
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, new_endpoints.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let want = Want {
        name,
        qtype: AAAA,
        source: Source::Dns,
        expiration: Some(exp),
        timed_expiration: Some(timed),
    };
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, ANY, Some(false))
            .expect("a hit"),
        &want,
        &new_endpoints,
        &[],
        &[],
    );
    // The other result is still found by a more specific lookup.
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, SYSTEM, Some(false))
            .expect("a hit"),
        &want,
        &old_endpoints,
        &[],
        &[],
    );
}

/// As above, with both results secure.
#[test]
fn prefer_more_recent_secure_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let (exp, timed) = (fx.now_ticks() + ttl(), fx.now() + ttl());
    let new_endpoints = vec![ipv6_endpoint("2001:DB8::8")];
    let old_endpoints = vec![ipv6_endpoint("2001:DB8::7")];
    let key = anonymous();
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, old_endpoints.clone()),
        &key,
        NO_NETWORK,
        SYSTEM,
        true,
    );
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, new_endpoints.clone()),
        &key,
        NO_NETWORK,
        DNS,
        true,
    );

    let want = Want {
        name,
        qtype: AAAA,
        source: Source::Dns,
        expiration: Some(exp),
        timed_expiration: Some(timed),
    };
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, ANY, Some(true))
            .expect("a hit"),
        &want,
        &new_endpoints,
        &[],
        &[],
    );
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, SYSTEM, Some(true))
            .expect("a hit"),
        &want,
        &old_endpoints,
        &[],
        &[],
    );
}

/// Entries of mixed secureness: a wildcard lookup returns the most recently set
/// secure result, and more specific lookups still find the others.
#[test]
fn prefer_more_secure_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let (exp, timed) = (fx.now_ticks() + ttl(), fx.now() + ttl());
    let insecure_endpoints = vec![ipv6_endpoint("2001:DB8::4")];
    let secure_endpoints = vec![ipv6_endpoint("2001:DB8::8")];
    let old_secure_endpoints = vec![ipv6_endpoint("2001:DB8::7")];
    let key = anonymous();

    // The secure results are added first, so that they are not the most
    // recently added ones.
    cache.set(
        data_box(
            name,
            AAAA,
            exp,
            timed,
            Source::Dns,
            old_secure_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        SYSTEM,
        true,
    );
    cache.set(
        data_box(
            name,
            AAAA,
            exp,
            timed,
            Source::Dns,
            secure_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        true,
    );
    cache.set(
        data_box(
            name,
            AAAA,
            exp,
            timed,
            Source::Dns,
            insecure_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let want = Want {
        name,
        qtype: AAAA,
        source: Source::Dns,
        expiration: Some(exp),
        timed_expiration: Some(timed),
    };
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, ANY, None)
            .expect("a hit"),
        &want,
        &secure_endpoints,
        &[],
        &[],
    );
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, ANY, Some(false))
            .expect("a hit"),
        &want,
        &insecure_endpoints,
        &[],
        &[],
    );
    check_data(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, SYSTEM, None)
            .expect("a hit"),
        &want,
        &old_secure_endpoints,
        &[],
        &[],
    );
}
