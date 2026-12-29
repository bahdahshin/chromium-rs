// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `net/dns/host_resolver_cache_unittest.cc`, see `super`.

use super::*;

/// CNAME results are received with the results of other query types, so they
/// are cached for the queried type, here AAAA.
#[test]
fn cache_cname_alias_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let target = "target.test";
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        alias_box(name, AAAA, expiration, timed, Source::Dns, target),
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
    check_alias(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, DNS, Some(false))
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
            .lookup(name, &key, NO_NETWORK, AAAA, ANY, Some(false))
            .expect("a hit"),
        &want,
        target,
    );
    check_alias(
        cache
            .lookup(name, &key, NO_NETWORK, AAAA, DNS, None)
            .expect("a hit"),
        &want,
        target,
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
}

/// An alias cached under the UNSPECIFIED type matches every query type.
#[test]
fn cache_wildcard_alias() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let target = "target.test";
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        alias_box(name, UNSPECIFIED, expiration, timed, Source::Dns, target),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let want = Want {
        name,
        qtype: UNSPECIFIED,
        source: Source::Dns,
        expiration: Some(expiration),
        timed_expiration: Some(timed),
    };
    for query_type in [UNSPECIFIED, A, AAAA, HTTPS, DnsQueryType::Txt] {
        check_alias(
            cache
                .lookup(name, &key, NO_NETWORK, query_type, ANY, None)
                .expect("a hit"),
            &want,
            target,
        );
    }
}

#[test]
fn cache_error_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let expiration = fx.now_ticks() + ttl();
    let timed = fx.now() + ttl();
    let key = anonymous();
    cache.set(
        error_box(
            name,
            AAAA,
            Some(expiration),
            Some(timed),
            Source::Dns,
            net_base_s2::net_error_list::ERR_NAME_NOT_RESOLVED,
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
    let error = net_base_s2::net_error_list::ERR_NAME_NOT_RESOLVED;
    for (query_type, source, secure) in [
        (AAAA, DNS, Some(false)),
        (UNSPECIFIED, DNS, Some(false)),
        (AAAA, ANY, Some(false)),
        (AAAA, DNS, None),
    ] {
        check_error(
            cache
                .lookup(name, &key, NO_NETWORK, query_type, source, secure)
                .expect("a hit"),
            &want,
            error,
        );
    }

    assert!(cache
        .lookup(name, &key, NO_NETWORK, A, DNS, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, AAAA, SYSTEM, Some(false))
        .is_none());
    assert!(cache
        .lookup(name, &key, NO_NETWORK, AAAA, DNS, Some(true))
        .is_none());
}
