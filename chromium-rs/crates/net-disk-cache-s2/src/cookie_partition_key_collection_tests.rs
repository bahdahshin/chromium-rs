// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `cookie_partition_key_collection.rs`, from
//! `cookie_partition_key_collection_unittest.cc`.

#![allow(clippy::mutable_key_type)]

use std::collections::BTreeSet;

use chromium_base::time::Time;
use net_base_s1::schemeful_site::SchemefulSite;
use net_cookies_s2::cookie_partition_key::{AncestorChainBit, CookiePartitionKey};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::*;
use crate::test_support::Fixture;

/// `CookiePartitionKey::FromURLForTesting` with the default cross-site bit.
fn key_for(fixture: &Fixture, url: &GURL) -> CookiePartitionKey {
    key_with_bit(fixture, url, AncestorChainBit::CrossSite)
}

fn key_with_bit(fixture: &Fixture, url: &GURL, bit: AncestorChainBit) -> CookiePartitionKey {
    let env = fixture.env();
    CookiePartitionKey::from_url_for_testing(env.deps, env.suffixes, url, bit, None)
}

fn set_of(keys: &[CookiePartitionKey]) -> BTreeSet<CookiePartitionKey> {
    keys.iter().cloned().collect()
}

#[test]
fn empty_set() {
    let key_collection = CookiePartitionKeyCollection::default();
    assert!(key_collection.is_empty());
    assert!(!key_collection.contains_all_keys());
    assert_eq!(key_collection.partition_keys().len(), 0);
}

#[test]
fn singleton_set() {
    let fixture = Fixture::new(Time::from_time_t(1_700_000_000));
    let key = key_for(&fixture, &gurl("https://www.foo.com"));
    let key_collection = CookiePartitionKeyCollection::from_key(key.clone());
    assert!(!key_collection.is_empty());
    assert!(!key_collection.contains_all_keys());
    assert_eq!(key_collection.partition_keys(), &set_of(&[key]));
}

#[test]
fn multiple_elements() {
    let fixture = Fixture::new(Time::from_time_t(1_700_000_000));
    let foo = key_for(&fixture, &gurl("https://www.foo.com"));
    let bar = key_for(&fixture, &gurl("https://www.bar.com"));
    let key_collection = CookiePartitionKeyCollection::from_keys(set_of(&[foo, bar]));
    assert!(!key_collection.is_empty());
    assert!(!key_collection.contains_all_keys());
    let expected = set_of(&[
        key_for(&fixture, &gurl("https://subdomain.foo.com")),
        key_for(&fixture, &gurl("https://www.bar.com")),
    ]);
    assert_eq!(key_collection.partition_keys(), &expected);
}

#[test]
fn contains_all() {
    let key_collection = CookiePartitionKeyCollection::contains_all();
    assert!(!key_collection.is_empty());
    assert!(key_collection.contains_all_keys());
}

#[test]
fn optional_constructor() {
    let fixture = Fixture::new(Time::from_time_t(1_700_000_000));
    let mut key_collection = CookiePartitionKeyCollection::from_optional_key(None);
    assert!(key_collection.is_empty());
    assert!(!key_collection.contains_all_keys());

    let foo = key_for(&fixture, &gurl("https://www.foo.com"));
    key_collection = CookiePartitionKeyCollection::from_optional_key(Some(foo.clone()));
    assert!(!key_collection.is_empty());
    assert!(!key_collection.contains_all_keys());
    assert_eq!(key_collection.partition_keys(), &set_of(&[foo]));
}

#[test]
fn contains() {
    let fixture = Fixture::new(Time::from_time_t(1_700_000_000));
    let key = key_for(&fixture, &gurl("https://www.foo.com"));
    let other_key = key_for(&fixture, &gurl("https://www.bar.com"));
    let key_not_in_collection = key_for(&fixture, &gurl("https://foobar.com"));
    let different_ancestor_chain_value = key_with_bit(
        &fixture,
        &gurl("https://foo.com"),
        AncestorChainBit::SameSite,
    );

    let cases = [
        (CookiePartitionKeyCollection::default(), key.clone(), false),
        (
            CookiePartitionKeyCollection::from_key(key.clone()),
            key.clone(),
            true,
        ),
        (
            CookiePartitionKeyCollection::from_key(other_key.clone()),
            key.clone(),
            false,
        ),
        (
            CookiePartitionKeyCollection::from_keys(set_of(&[key.clone(), other_key.clone()])),
            key.clone(),
            true,
        ),
        (
            CookiePartitionKeyCollection::from_keys(set_of(&[key.clone(), other_key.clone()])),
            key_not_in_collection,
            false,
        ),
        // Same URL, other CrossSiteAncestorChain value, not in the collection.
        (
            CookiePartitionKeyCollection::from_keys(set_of(&[key.clone(), other_key.clone()])),
            different_ancestor_chain_value,
            false,
        ),
        (
            CookiePartitionKeyCollection::contains_all(),
            key.clone(),
            true,
        ),
    ];
    for (keychain, key, expects_contains) in cases {
        assert_eq!(expects_contains, keychain.contains(&key));
    }
}

#[test]
fn equals() {
    let fixture = Fixture::new(Time::from_time_t(1_700_000_000));
    let empty = CookiePartitionKeyCollection::default();
    let foo = CookiePartitionKeyCollection::from_key(key_for(&fixture, &gurl("https://foo.test")));
    let bar = CookiePartitionKeyCollection::from_key(key_for(&fixture, &gurl("https://bar.test")));
    let all = CookiePartitionKeyCollection::contains_all();

    assert_eq!(empty, empty);
    assert_eq!(foo, foo);
    assert_eq!(bar, bar);
    assert_eq!(all, all);
    assert_ne!(foo, empty);
    assert_ne!(empty, foo);
    assert_ne!(foo, bar);
    assert_ne!(bar, foo);
    assert_ne!(foo, all);
    assert_ne!(all, foo);
}

#[test]
fn considers_ancestor_chain_bit() {
    let fixture = Fixture::new(Time::from_time_t(1_700_000_000));
    let cross_site_key = key_with_bit(
        &fixture,
        &gurl("https://foo.test"),
        AncestorChainBit::CrossSite,
    );
    let same_site_key = key_with_bit(
        &fixture,
        &gurl("https://foo.test"),
        AncestorChainBit::SameSite,
    );
    let cross_site_collection = CookiePartitionKeyCollection::from_key(cross_site_key.clone());
    let same_site_collection = CookiePartitionKeyCollection::from_key(same_site_key.clone());
    let all = CookiePartitionKeyCollection::contains_all();

    // ContainsAll() is not affected by the value of the AncestorChainBit.
    assert!(all.contains(&cross_site_key));
    assert!(all.contains(&same_site_key));

    assert_ne!(cross_site_collection, same_site_collection);
    assert!(!cross_site_collection.contains(&same_site_key));
    assert!(!same_site_collection.contains(&cross_site_key));
}

#[test]
fn matches_site() {
    let fixture = Fixture::new(Time::from_time_t(1_700_000_000));
    let site_url = gurl("https://foo.test");
    let env = fixture.env();
    let site = SchemefulSite::from_url(env.deps, env.suffixes, &site_url);
    let collection = CookiePartitionKeyCollection::matches_site(&site);

    let cases = [
        (
            key_with_bit(&fixture, &site_url, AncestorChainBit::CrossSite),
            true,
        ),
        (
            key_with_bit(&fixture, &site_url, AncestorChainBit::SameSite),
            true,
        ),
        (
            key_with_bit(
                &fixture,
                &gurl("https://example.com"),
                AncestorChainBit::SameSite,
            ),
            false,
        ),
        (
            key_with_bit(
                &fixture,
                &gurl("https://example.com"),
                AncestorChainBit::CrossSite,
            ),
            false,
        ),
    ];
    for (key, expectation) in cases {
        assert_eq!(collection.contains(&key), expectation);
    }
}

#[test]
fn display_matches_operator_output() {
    let fixture = Fixture::new(Time::from_time_t(1_700_000_000));
    assert_eq!(
        CookiePartitionKeyCollection::contains_all().to_string(),
        "(all keys)"
    );
    assert_eq!(CookiePartitionKeyCollection::default().to_string(), "{}");
    let key = key_for(&fixture, &gurl("https://foo.test"));
    let text = CookiePartitionKeyCollection::from_key(key.clone()).to_string();
    assert_eq!(text, format!("{{{key}}}"));
}
