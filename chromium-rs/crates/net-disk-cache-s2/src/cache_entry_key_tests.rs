// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `cache_entry_key.rs`, from `cache_entry_key_unittest.cc`.

use std::collections::HashSet;

use chromium_base::feature::FeatureList;
use net_base_s3::features::RENDERER_ACCESSIBLE_HTTP_CACHE;

use super::*;

fn key(s: &str) -> CacheEntryKey {
    CacheEntryKey::new(s.to_owned(), &FeatureList::default())
}

#[test]
fn default_constructor() {
    let key = CacheEntryKey::default();
    assert_eq!(key.string(), "");
}

#[test]
fn value_constructor() {
    let value = "my_key";
    let key = key(value);
    assert_eq!(key.string(), value);
}

#[test]
fn copy_constructor() {
    let value = "my_key";
    let key1 = key(value);
    let key2 = key1.clone();
    assert_eq!(key1.string(), value);
    assert_eq!(key2.string(), value);
    // The copy is equal, and it shares the data.
    assert_eq!(key1, key2);
}

#[test]
fn move_constructor() {
    let value = "my_key";
    let key1 = key(value);
    let key2 = key1;
    assert_eq!(key2.string(), value);
}

#[test]
fn copy_assignment() {
    let value1 = "key1";
    let value2 = "key2";
    let key1 = key(value1);
    let mut key2 = key(value2);
    assert_ne!(key1, key2);
    key2 = key1.clone();
    assert_eq!(key1.string(), value1);
    assert_eq!(key2.string(), value1);
    assert_eq!(key1, key2);
}

#[test]
fn move_assignment() {
    let value1 = "key1";
    let value2 = "key2";
    let key1 = key(value1);
    let mut key2 = key(value2);
    assert_ne!(key1, key2);
    key2 = key1;
    // The moved-to key has the original value.
    assert_eq!(key2.string(), value1);
}

#[test]
fn comparison_operators() {
    let key_a = key("a");
    let key_a_copy = key("a");
    let key_b = key("b");
    let empty_key = key("");

    // Operator==.
    assert_eq!(key_a, key_a_copy);
    assert!(key_a != key_b);
    assert!(key_a != empty_key);
    assert_eq!(CacheEntryKey::default(), empty_key);

    // Operator<.
    assert!(key_a < key_b);
    assert!(empty_key < key_a);
    assert!(!(key_b < key_a));
    assert!(!(key_a < key_a));
    assert!(!(key_a < key_a_copy));
}

#[test]
fn less_than_operator_fast_path() {
    // Two keys that share the data: an object is not less than itself.
    let value = "my_key";
    let key1 = key(value);
    let key2 = key1.clone();
    assert_eq!(key1, key2);
    assert!(!(key1 < key2));
    assert!(!(key2 < key1));

    // Two keys with different data and the same string.
    let key3 = key(value);
    assert_eq!(key1, key3);
    assert!(!(key1 < key3));
    assert!(!(key3 < key1));
}

#[test]
fn std_hash() {
    let mut key_set = HashSet::new();
    let key1 = key("key1");
    let key2 = key("key2");
    let key1_copy = key("key1");

    assert!(key_set.insert(key1.clone()));
    assert_eq!(key_set.len(), 1);
    assert!(key_set.insert(key2.clone()));
    assert_eq!(key_set.len(), 2);

    // A duplicate is not inserted.
    assert!(!key_set.insert(key1_copy.clone()));
    assert_eq!(key_set.len(), 2);

    assert!(key_set.contains(&key1));
    assert!(key_set.contains(&key2));
    assert!(key_set.contains(&key1_copy));
    assert!(!key_set.contains(&key("non_existent_key")));
}

#[test]
fn resource_url_access_enabled() {
    let mut features = FeatureList::default();
    features.set_enabled(&RENDERER_ACCESSIBLE_HTTP_CACHE, true);
    let key = CacheEntryKey::new("0/0/https://example.com/".to_owned(), &features);
    assert_eq!(key.resource_url(), "https://example.com/");
    assert_eq!(key.resource_url_hash().value(), -66026148);
}

#[test]
#[should_panic]
fn resource_url_access_disabled() {
    let mut features = FeatureList::default();
    features.set_enabled(&RENDERER_ACCESSIBLE_HTTP_CACHE, false);
    let key = CacheEntryKey::new("0/0/https://example.com/".to_owned(), &features);
    let _ = key.resource_url();
}

#[test]
#[should_panic]
fn resource_url_hash_access_disabled() {
    let mut features = FeatureList::default();
    features.set_enabled(&RENDERER_ACCESSIBLE_HTTP_CACHE, false);
    let key = CacheEntryKey::new("0/0/https://example.com/".to_owned(), &features);
    let _ = key.resource_url_hash();
}
