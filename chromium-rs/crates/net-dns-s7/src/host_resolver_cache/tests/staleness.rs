// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `net/dns/host_resolver_cache_unittest.cc`, see `super`.

use super::*;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::schemeful_site::SchemefulSite;

#[test]
fn lookup_ignores_expired_results() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name1 = "foo.test";
    let ttl1 = TimeDelta::from_minutes(2);
    let endpoints1 = vec![ipv6_endpoint("::1")];
    let key = anonymous();
    let (exp1, timed1) = (fx.now_ticks() + ttl1, fx.now() + ttl1);
    cache.set(
        data_box(name1, AAAA, exp1, timed1, Source::Dns, endpoints1.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let name2 = "bar.test";
    let ttl2 = TimeDelta::from_minutes(4);
    let endpoints2 = vec![ipv6_endpoint("2001:DB8::4")];
    let (exp2, timed2) = (fx.now_ticks() + ttl2, fx.now() + ttl2);
    cache.set(
        data_box(name2, AAAA, exp2, timed2, Source::Dns, endpoints2.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let want1 = Want {
        name: name1,
        qtype: AAAA,
        source: Source::Dns,
        expiration: Some(exp1),
        timed_expiration: Some(timed1),
    };
    let want2 = Want {
        name: name2,
        qtype: AAAA,
        source: Source::Dns,
        expiration: Some(exp2),
        timed_expiration: Some(timed2),
    };
    check_data(
        cache
            .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a hit"),
        &want1,
        &endpoints1,
        &[],
        &[],
    );
    check_not_stale(
        &cache
            .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );
    check_data(
        cache
            .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a hit"),
        &want2,
        &endpoints2,
        &[],
        &[],
    );
    check_not_stale(
        &cache
            .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );

    // Just before the first expiration both results are active.
    fx.clock.advance(ttl1 - TimeDelta::from_millis(1));
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    check_not_stale(
        &cache
            .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    check_not_stale(
        &cache
            .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );

    // Just after the first expiration, the first result is stale and the
    // second is still valid.
    fx.clock.advance(TimeDelta::from_millis(2));
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_data(stale.result, &want1, &endpoints1, &[], &[]);
    assert!(stale.is_stale());
    check_approx(stale.expired_by, TimeDelta::from_millis(1));
    assert!(!stale.stale_by_generation);
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    check_not_stale(
        &cache
            .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );

    // Just before the second expiration, the first is still stale and the
    // second still valid.
    fx.clock.advance(ttl2 - ttl1 - TimeDelta::from_millis(2));
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    assert!(stale.is_stale());
    check_approx(
        stale.expired_by,
        TimeDelta::from_minutes(2) - TimeDelta::from_millis(1),
    );
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    check_not_stale(
        &cache
            .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );

    // After the second expiration both results are stale.
    fx.clock.advance(TimeDelta::from_millis(2));
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_approx(
        stale.expired_by,
        TimeDelta::from_minutes(2) + TimeDelta::from_millis(1),
    );
    assert!(!stale.stale_by_generation);
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_data(stale.result, &want2, &endpoints2, &[], &[]);
    assert!(stale.is_stale());
    check_approx(stale.expired_by, TimeDelta::from_millis(1));
    assert!(!stale.stale_by_generation);
}

#[test]
fn expired_results_can_be_updated() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let endpoints = vec![ipv6_endpoint("::1")];
    let key = anonymous();

    // The expiration is before now, so the entry starts out expired.
    let (exp, timed) = (
        fx.now_ticks() - TimeDelta::from_millis(1),
        fx.now() - TimeDelta::from_millis(1),
    );
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, endpoints.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(cache
        .lookup(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_approx(stale.expired_by, TimeDelta::from_millis(1));
    assert!(!stale.stale_by_generation);

    let ttl = TimeDelta::from_secs(45);
    let (exp, timed) = (fx.now_ticks() + ttl, fx.now() + ttl);
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, endpoints.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(cache
        .lookup(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    check_not_stale(
        &cache
            .lookup_stale(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );

    // The new entry expires after its new TTL.
    fx.clock.advance(ttl + TimeDelta::from_millis(1));
    assert!(cache
        .lookup(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_approx(stale.expired_by, TimeDelta::from_millis(1));
    assert!(!stale.stale_by_generation);
}

#[test]
fn lookup_ignores_results_marked_stale() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name1 = "foo.test";
    let name2 = "bar.test";
    let endpoints1 = vec![ipv6_endpoint("::1")];
    let endpoints2 = vec![ipv6_endpoint("2001:DB8::4")];
    let key = anonymous();
    let (exp, timed) = (fx.now_ticks() + ttl(), fx.now() + ttl());
    cache.set(
        data_box(name1, AAAA, exp, timed, Source::Dns, endpoints1.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    cache.set(
        data_box(name2, AAAA, exp, timed, Source::Dns, endpoints2.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    check_not_stale(
        &cache
            .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    check_not_stale(
        &cache
            .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );

    // Both entries are now stale by generation.
    cache.make_all_results_stale();
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_stale(&stale, None, true);
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_stale(&stale, None, true);

    // A new entry is active, and the old ones stay stale.
    let name3 = "foo3.test";
    let endpoints3 = vec![ipv6_endpoint("2001:DB8::2")];
    let (exp, timed) = (fx.now_ticks() + ttl(), fx.now() + ttl());
    cache.set(
        data_box(name3, AAAA, exp, timed, Source::Dns, endpoints3.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(cache
        .lookup(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_stale(&stale, None, true);
    assert!(cache
        .lookup(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_stale(&stale, None, true);
    check_data(
        cache
            .lookup(name3, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a hit"),
        &Want {
            name: name3,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(exp),
            timed_expiration: Some(timed),
        },
        &endpoints3,
        &[],
        &[],
    );
    check_not_stale(
        &cache
            .lookup_stale(name3, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );
}

#[test]
fn marked_stale_results_can_be_updated() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let ttl = TimeDelta::from_minutes(6);
    let endpoints = vec![ipv6_endpoint("::1")];
    let key = anonymous();
    let (exp, timed) = (fx.now_ticks() + ttl, fx.now() + ttl);
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, endpoints.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    cache.make_all_results_stale();
    assert!(cache
        .lookup(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    check_stale(
        &cache
            .lookup_stale(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
        None,
        true,
    );

    let (exp, timed) = (fx.now_ticks() + ttl, fx.now() + ttl);
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, endpoints.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(cache
        .lookup(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    check_not_stale(
        &cache
            .lookup_stale(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );
}

/// The network anonymization key of a same-site frame at `url`.
fn same_site_key(url: &str) -> NetworkAnonymizationKey {
    let deps = url_parse_s1::Url::default();
    let site = SchemefulSite::from_url(&deps, &RuleList::new(&[], &[]), &url_parse_s1::gurl(url));
    NetworkAnonymizationKey::create_same_site(site)
}

#[test]
fn respects_network_anonymization_key() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let ttl = TimeDelta::from_minutes(5);
    let endpoints1 = vec![ipv6_endpoint("2001:DB8::4")];
    let endpoints2 = vec![ipv6_endpoint("2001:DB8::10")];
    let (exp, timed) = (fx.now_ticks() + ttl, fx.now() + ttl);
    let key1 = same_site_key("https://site1.test/");
    let key2 = same_site_key("https://site2.test/");
    let want = Want {
        name,
        qtype: AAAA,
        source: Source::Dns,
        expiration: Some(exp),
        timed_expiration: Some(timed),
    };

    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, endpoints1.clone()),
        &key1,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(cache
        .lookup(name, &key1, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup_stale(name, &key1, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    assert!(cache
        .lookup(name, &key2, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    assert!(cache
        .lookup_stale(name, &key2, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());

    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, endpoints2.clone()),
        &key2,
        NO_NETWORK,
        DNS,
        false,
    );
    check_data(
        cache
            .lookup(name, &key1, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a hit"),
        &want,
        &endpoints1,
        &[],
        &[],
    );
    check_not_stale(
        &cache
            .lookup_stale(name, &key1, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );
    check_data(
        cache
            .lookup(name, &key2, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a hit"),
        &want,
        &endpoints2,
        &[],
        &[],
    );
    check_not_stale(
        &cache
            .lookup_stale(name, &key2, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );
}

/// A newly added entry is the most up-to-date one, so an unexpired entry that
/// is replaced by an expired one becomes expired.
#[test]
fn update_to_stale() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let endpoints = vec![ipv6_endpoint("::1")];
    let key = anonymous();
    let (exp, timed) = (
        fx.now_ticks() + TimeDelta::from_hours(2),
        fx.now() + TimeDelta::from_hours(2),
    );
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, endpoints.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(cache
        .lookup(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_some());
    check_not_stale(
        &cache
            .lookup_stale(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
            .expect("a stale hit"),
    );

    let (exp, timed) = (
        fx.now_ticks() - TimeDelta::from_secs(1),
        fx.now() - TimeDelta::from_secs(1),
    );
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, endpoints.clone()),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(cache
        .lookup(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let stale = cache
        .lookup_stale(name, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_approx(stale.expired_by, TimeDelta::from_secs(1));
    assert!(!stale.stale_by_generation);
}

/// Even though `lookup_stale` can return stale results, a wildcard lookup
/// that matches several entries prefers a non-stale one.
#[test]
fn lookup_stale_prefers_non_stale_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let stale_endpoints = vec![ipv6_endpoint("2001:DB8::7")];
    let active_endpoints = vec![ipv6_endpoint("2001:DB8::8")];
    let key = anonymous();
    let stale_exp = fx.now_ticks() - TimeDelta::from_secs(4);
    let stale_timed = fx.now() - TimeDelta::from_secs(4);
    let active_exp = fx.now_ticks() + TimeDelta::from_minutes(3);
    let active_timed = fx.now() + TimeDelta::from_minutes(3);
    cache.set(
        data_box(
            name,
            AAAA,
            active_exp,
            active_timed,
            Source::Dns,
            active_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    cache.set(
        data_box(
            name,
            AAAA,
            stale_exp,
            stale_timed,
            Source::Dns,
            stale_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        SYSTEM,
        true,
    );

    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, ANY, None)
        .expect("a hit");
    check_not_stale(&got);
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(active_exp),
            timed_expiration: Some(active_timed),
        },
        &active_endpoints,
        &[],
        &[],
    );

    // The other result is still found by a more specific lookup.
    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, SYSTEM, None)
        .expect("a hit");
    assert!(got.is_stale());
    assert!(got.expired_by.is_some());
    assert!(!got.stale_by_generation);
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(stale_exp),
            timed_expiration: Some(stale_timed),
        },
        &stale_endpoints,
        &[],
        &[],
    );
}

/// As above with an insecure lookup. No secure results exist, so the first
/// non-stale result ends the search.
#[test]
fn insecure_lookup_stale_prefers_non_stale_result() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let stale_endpoints = vec![ipv6_endpoint("2001:DB8::7")];
    let active_endpoints = vec![ipv6_endpoint("2001:DB8::8")];
    let key = anonymous();
    let active_exp = fx.now_ticks() + TimeDelta::from_minutes(3);
    let active_timed = fx.now() + TimeDelta::from_minutes(3);
    cache.set(
        data_box(
            name,
            AAAA,
            fx.now_ticks() - TimeDelta::from_secs(4),
            fx.now() - TimeDelta::from_secs(4),
            Source::Dns,
            stale_endpoints,
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    cache.set(
        data_box(
            name,
            AAAA,
            active_exp,
            active_timed,
            Source::Dns,
            active_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        SYSTEM,
        false,
    );

    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, ANY, Some(false))
        .expect("a hit");
    check_not_stale(&got);
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(active_exp),
            timed_expiration: Some(active_timed),
        },
        &active_endpoints,
        &[],
        &[],
    );
}

/// Stale results are ranked by staleness generation first: the entry from the
/// newest generation is the least stale.
#[test]
fn lookup_stale_prefers_least_stale_by_generation() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let more_stale_endpoints = vec![ipv6_endpoint("2001:DB8::7")];
    let less_stale_endpoints = vec![ipv6_endpoint("2001:DB8::8")];
    let key = anonymous();
    let more_stale_exp = fx.now_ticks() + TimeDelta::from_secs(4);
    let more_stale_timed = fx.now() + TimeDelta::from_secs(4);
    cache.set(
        data_box(
            name,
            AAAA,
            more_stale_exp,
            more_stale_timed,
            Source::Dns,
            more_stale_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        true,
    );
    cache.make_all_results_stale();
    let less_stale_exp = fx.now_ticks() - TimeDelta::from_minutes(3);
    let less_stale_timed = fx.now() - TimeDelta::from_minutes(3);
    cache.set(
        data_box(
            name,
            AAAA,
            less_stale_exp,
            less_stale_timed,
            Source::Dns,
            less_stale_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        SYSTEM,
        false,
    );

    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, ANY, None)
        .expect("a hit");
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(less_stale_exp),
            timed_expiration: Some(less_stale_timed),
        },
        &less_stale_endpoints,
        &[],
        &[],
    );
    check_stale(&got, Some(TimeDelta::from_minutes(3)), false);

    // The other result is still found by a more specific lookup.
    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, DNS, None)
        .expect("a hit");
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(more_stale_exp),
            timed_expiration: Some(more_stale_timed),
        },
        &more_stale_endpoints,
        &[],
        &[],
    );
    check_stale(&got, None, true);
}

/// Among results of the same generation, the one that expired least long ago
/// wins.
#[test]
fn lookup_stale_prefers_least_stale_by_expiration() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let less_stale_endpoints = vec![ipv6_endpoint("2001:DB8::8")];
    let more_stale_endpoints = vec![ipv6_endpoint("2001:DB8::7")];
    let key = anonymous();
    let less_stale_exp = fx.now_ticks() - TimeDelta::from_minutes(3);
    let less_stale_timed = fx.now() - TimeDelta::from_minutes(3);
    let more_stale_exp = fx.now_ticks() - TimeDelta::from_hours(1);
    let more_stale_timed = fx.now() - TimeDelta::from_hours(1);
    cache.set(
        data_box(
            name,
            AAAA,
            less_stale_exp,
            less_stale_timed,
            Source::Dns,
            less_stale_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        SYSTEM,
        false,
    );
    cache.set(
        data_box(
            name,
            AAAA,
            more_stale_exp,
            more_stale_timed,
            Source::Dns,
            more_stale_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        true,
    );

    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, ANY, None)
        .expect("a hit");
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(less_stale_exp),
            timed_expiration: Some(less_stale_timed),
        },
        &less_stale_endpoints,
        &[],
        &[],
    );
    check_stale(&got, Some(TimeDelta::from_minutes(3)), false);

    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, DNS, None)
        .expect("a hit");
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(more_stale_exp),
            timed_expiration: Some(more_stale_timed),
        },
        &more_stale_endpoints,
        &[],
        &[],
    );
    check_stale(&got, Some(TimeDelta::from_hours(1)), false);
}

/// Among stale results of the same generation and expiration, the secure one
/// wins.
#[test]
fn lookup_stale_prefers_most_secure() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let secure_endpoints = vec![ipv6_endpoint("2001:DB8::8")];
    let insecure_endpoints = vec![ipv6_endpoint("2001:DB8::7")];
    let key = anonymous();
    let (exp, timed) = (
        fx.now_ticks() - TimeDelta::from_minutes(3),
        fx.now() - TimeDelta::from_minutes(3),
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
            insecure_endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, ANY, None)
        .expect("a hit");
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(exp),
            timed_expiration: Some(timed),
        },
        &secure_endpoints,
        &[],
        &[],
    );
    assert!(got.is_stale());
    assert!(got.expired_by.is_some());
    assert!(!got.stale_by_generation);

    // The insecure result is still found by a more specific lookup.
    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, DNS, None)
        .expect("a hit");
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(exp),
            timed_expiration: Some(timed),
        },
        &insecure_endpoints,
        &[],
        &[],
    );
    assert!(got.is_stale());
    assert!(got.expired_by.is_some());
    assert!(!got.stale_by_generation);
}

/// As above with results that are not stale: a non-stale secure result ends
/// the search.
#[test]
fn lookup_stale_prefers_most_secure_non_stale() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let insecure_endpoints = vec![ipv6_endpoint("2001:DB8::7")];
    let secure_endpoints = vec![ipv6_endpoint("2001:DB8::8")];
    let key = anonymous();
    let (exp, timed) = (
        fx.now_ticks() + TimeDelta::from_minutes(3),
        fx.now() + TimeDelta::from_minutes(3),
    );
    cache.set(
        data_box(name, AAAA, exp, timed, Source::Dns, insecure_endpoints),
        &key,
        NO_NETWORK,
        DNS,
        false,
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
        SYSTEM,
        true,
    );

    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, ANY, None)
        .expect("a hit");
    check_not_stale(&got);
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(exp),
            timed_expiration: Some(timed),
        },
        &secure_endpoints,
        &[],
        &[],
    );
}

/// Equally stale results: the most recently set one wins.
#[test]
fn lookup_stale_prefers_more_recent() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let old_endpoints = vec![ipv6_endpoint("2001:DB8::8")];
    let new_endpoints = vec![ipv6_endpoint("2001:DB8::7")];
    let key = anonymous();
    let (exp, timed) = (
        fx.now_ticks() - TimeDelta::from_minutes(3),
        fx.now() - TimeDelta::from_minutes(3),
    );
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
    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, ANY, None)
        .expect("a hit");
    check_data(got.result, &want, &new_endpoints, &[], &[]);
    assert!(got.is_stale());
    assert!(got.expired_by.is_some());
    assert!(!got.stale_by_generation);

    // The other result is still found by a more specific lookup.
    let got = cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, SYSTEM, None)
        .expect("a hit");
    check_data(got.result, &want, &old_endpoints, &[], &[]);
    assert!(got.is_stale());
    assert!(got.expired_by.is_some());
    assert!(!got.stale_by_generation);
}
