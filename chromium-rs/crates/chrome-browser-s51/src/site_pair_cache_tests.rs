// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `site_pair_cache.rs`, ported from `site_pair_cache_unittest.cc`.

use super::*;
use net_base_s1::registry_controlled_domain::RuleList;
use url_parse_s1::{gurl, Url};

const HOST_A: &str = "a.test";
const HOST_B: &str = "b.test";
const HOST_C: &str = "c.test";
const HOST_A_SUBDOMAIN: &str = "foo.a.test";
const HOST_B_SUBDOMAIN: &str = "bar.b.test";
const IPV4_ADDR: &str = "127.0.0.1";
const IPV6_ADDR: &str = "::1";
const LOCALHOST: &str = "localhost";

/// The suffix list of the tests. `test` is a public suffix, so that
/// `foo.a.test` and `a.test` share a site, as they do with Chromium's list.
fn graph() -> RuleList {
    RuleList::new(&["test"], &[])
}

/// `OriginFromHost`: `url::Origin::Create(GURL("https://" + host))`.
fn origin_from_host(host: &str) -> Origin {
    Origin::create(&Url::default(), &gurl(&format!("https://{host}")))
}

#[test]
fn insert() {
    let origin_a = origin_from_host(HOST_A);
    let mut cache = SitePairCache::new();
    assert!(cache.insert(
        &Url::default(),
        &graph(),
        &origin_a,
        &origin_from_host(HOST_B)
    ));
    // A different <site, site> pair is not present yet.
    assert!(cache.insert(
        &Url::default(),
        &graph(),
        &origin_a,
        &origin_from_host(HOST_C)
    ));
}

#[test]
fn insert_subdomains() {
    let deps = Url::default();
    let graph = graph();
    let origin_a = origin_from_host(HOST_A);
    let origin_b = origin_from_host(HOST_B);
    let origin_a_sub = origin_from_host(HOST_A_SUBDOMAIN);
    let origin_b_sub = origin_from_host(HOST_B_SUBDOMAIN);
    let mut cache = SitePairCache::new();
    assert!(cache.insert(&deps, &graph, &origin_a, &origin_b_sub));
    // All same-site variants of the <HOST_A, HOST_B> pair should already be
    // present in the cache.
    assert!(!cache.insert(&deps, &graph, &origin_a, &origin_b_sub));
    assert!(!cache.insert(&deps, &graph, &origin_a, &origin_b));
    assert!(!cache.insert(&deps, &graph, &origin_a_sub, &origin_b));
    assert!(!cache.insert(&deps, &graph, &origin_a_sub, &origin_b_sub));
}

#[test]
fn insert_ordering() {
    let deps = Url::default();
    let graph = graph();
    let origin_a = origin_from_host(HOST_A);
    let origin_b = origin_from_host(HOST_B);
    let mut cache = SitePairCache::new();
    assert!(cache.insert(&deps, &graph, &origin_a, &origin_b));
    // Order of the keys matters.
    assert!(cache.insert(&deps, &graph, &origin_b, &origin_a));
}

#[test]
fn insert_opaque() {
    let deps = Url::default();
    let graph = graph();
    let origin_a = origin_from_host(HOST_A);
    let opaque = Origin::new();
    let mut cache = SitePairCache::new();
    assert!(cache.insert(&deps, &graph, &origin_a, &opaque));
    assert!(!cache.insert(&deps, &graph, &origin_a, &opaque));
    let origin_a_sub = origin_from_host(HOST_A_SUBDOMAIN);
    assert!(!cache.insert(&deps, &graph, &origin_a_sub, &opaque));
    // Different opaque origins are handled independently.
    let opaque2 = Origin::new();
    assert!(cache.insert(&deps, &graph, &origin_a, &opaque2));
    assert!(!cache.insert(&deps, &graph, &origin_a, &opaque2));
}

#[test]
fn insert_no_registrable_domain() {
    let deps = Url::default();
    let graph = graph();
    let v4 = origin_from_host(IPV4_ADDR);
    let v6 = origin_from_host(IPV6_ADDR);
    let localhost = origin_from_host(LOCALHOST);
    let mut cache = SitePairCache::new();
    assert!(cache.insert(&deps, &graph, &v4, &v6));
    assert!(!cache.insert(&deps, &graph, &v4, &v6));
    assert!(cache.insert(&deps, &graph, &v6, &localhost));
}

#[test]
fn clear() {
    let deps = Url::default();
    let graph = graph();
    let origin_a = origin_from_host(HOST_A);
    let origin_b = origin_from_host(HOST_B);
    let mut cache = SitePairCache::new();
    assert!(cache.insert(&deps, &graph, &origin_a, &origin_b));
    assert!(!cache.insert(&deps, &graph, &origin_a, &origin_b));
    cache.clear();
    assert!(cache.insert(&deps, &graph, &origin_a, &origin_b));
}
