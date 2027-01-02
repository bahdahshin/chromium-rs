// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `expiring_cache`, with the inputs and expected values of
//! `expiring_cache_unittest.cc`. The C++ tests use a mock clock that
//! `FastForwardBy` moves, which is the [`TestClock`] here.

use std::rc::Rc;

use chromium_base::time::{Clock, TestClock, TimeDelta, TimeTicks};

use crate::expiring_cache::ExpiringCache;

fn max_age() -> TimeDelta {
    TimeDelta::from_secs(10)
}

#[derive(Clone, Debug)]
struct TestOneTimeToken {
    value: String,
    timestamp: TimeTicks,
}

/// Compares tokens by value only, ignoring the timestamp, as the C++ `operator==`.
impl PartialEq for TestOneTimeToken {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl TestOneTimeToken {
    fn new(value: &str, timestamp: TimeTicks) -> Self {
        Self {
            value: value.to_string(),
            timestamp,
        }
    }
}

/// An item without equality: its key is the `key` field.
#[derive(Clone, Debug)]
struct ItemWithoutEquality {
    key: String,
    payload: i32,
    timestamp: TimeTicks,
}

/// The key of an item with a composite key: type, value and sender.
#[derive(Clone, Debug, PartialEq)]
struct CompositeKey {
    kind: String,
    value: String,
    sender: Option<String>,
}

#[derive(Clone, Debug)]
struct ItemWithCompositeKey {
    kind: String,
    value: String,
    sender: Option<String>,
    arrival_time: TimeTicks,
}

type TokenCache = ExpiringCache<
    TestOneTimeToken,
    TestOneTimeToken,
    fn(&TestOneTimeToken) -> TimeTicks,
    fn(&TestOneTimeToken) -> TestOneTimeToken,
>;

struct Fixture {
    clock: TestClock,
    cache: TokenCache,
}

fn token_timestamp(token: &TestOneTimeToken) -> TimeTicks {
    token.timestamp
}

/// `TestOneTimeToken::operator==` compares the value only, so the projection
/// is the value, ignoring the timestamp.
fn token_key(token: &TestOneTimeToken) -> TestOneTimeToken {
    TestOneTimeToken {
        value: token.value.clone(),
        timestamp: TimeTicks::default(),
    }
}

impl Fixture {
    fn new() -> Self {
        let clock = TestClock::default();
        let cache = ExpiringCache::new(
            max_age(),
            Rc::new(clock.clone()) as Rc<dyn Clock>,
            token_timestamp as fn(&TestOneTimeToken) -> TimeTicks,
            token_key as fn(&TestOneTimeToken) -> TestOneTimeToken,
        );
        Self { clock, cache }
    }

    fn fast_forward(&self, delta: TimeDelta) {
        self.clock.advance(delta);
    }
}

fn now(fixture: &Fixture) -> TimeTicks {
    fixture.clock.now_ticks()
}

#[test]
fn purge_expired_and_add_add_new_item() {
    let mut f = Fixture::new();
    let item = TestOneTimeToken::new("token1", now(&f));
    assert!(f.cache.purge_expired_and_add(item.clone()));
    assert_eq!(f.cache.purge_expired_and_get_items(), &[item]);
}

#[test]
fn purge_expired_and_add_add_existing_item() {
    let mut f = Fixture::new();
    let item = TestOneTimeToken::new("token1", now(&f));
    assert!(f.cache.purge_expired_and_add(item.clone()));
    assert!(!f.cache.purge_expired_and_add(item.clone()));
    assert_eq!(f.cache.purge_expired_and_get_items(), &[item]);
}

#[test]
fn purge_expired_and_add_add_existing_item_with_different_timestamp() {
    let mut f = Fixture::new();
    let first_time = now(&f);
    let item = TestOneTimeToken::new("token1", first_time);
    assert!(f.cache.purge_expired_and_add(item));
    f.fast_forward(TimeDelta::from_secs(1));
    let second_time = now(&f);
    let item2 = TestOneTimeToken::new("token1", second_time);
    assert!(!f.cache.purge_expired_and_add(item2));
    let items = f.cache.purge_expired_and_get_items();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].timestamp, first_time);
    assert_eq!(items[0].value, "token1");
}

#[test]
fn purge_expired_and_add_add_item_after_expired() {
    let mut f = Fixture::new();
    let item1 = TestOneTimeToken::new("token1", now(&f));
    assert!(f.cache.purge_expired_and_add(item1));
    f.fast_forward(max_age() + TimeDelta::from_secs(1));
    let item2 = TestOneTimeToken::new("token2", now(&f));
    assert!(f.cache.purge_expired_and_add(item2.clone()));
    assert_eq!(f.cache.purge_expired_and_get_items(), &[item2]);
}

#[test]
fn purge_expired_and_get_items_empty() {
    let mut f = Fixture::new();
    assert!(f.cache.purge_expired_and_get_items().is_empty());
}

#[test]
fn purge_expired_and_get_items_with_items() {
    let mut f = Fixture::new();
    let item1 = TestOneTimeToken::new("token1", now(&f));
    f.cache.purge_expired_and_add(item1.clone());
    f.fast_forward(TimeDelta::from_secs(1));
    let item2 = TestOneTimeToken::new("token2", now(&f));
    f.cache.purge_expired_and_add(item2.clone());
    assert_eq!(f.cache.purge_expired_and_get_items(), &[item1, item2]);
}

#[test]
fn purge_expired_and_get_items_with_expired_items() {
    let mut f = Fixture::new();
    let item1 = TestOneTimeToken::new("token1", now(&f));
    f.cache.purge_expired_and_add(item1);
    f.fast_forward(TimeDelta::from_secs(5));
    let item2 = TestOneTimeToken::new("token2", now(&f));
    f.cache.purge_expired_and_add(item2.clone());
    f.fast_forward(TimeDelta::from_secs(6));
    assert_eq!(f.cache.purge_expired_and_get_items(), &[item2]);
}

#[test]
fn items_are_sorted_by_time() {
    let mut f = Fixture::new();
    let now = now(&f);
    let item2 = TestOneTimeToken::new("token2", now);
    let item3 = TestOneTimeToken::new("token3", now + TimeDelta::from_secs(1));
    let item1 = TestOneTimeToken::new("token1", now - TimeDelta::from_secs(1));
    assert!(f.cache.purge_expired_and_add(item2.clone()));
    assert!(f.cache.purge_expired_and_add(item3.clone()));
    assert!(f.cache.purge_expired_and_add(item1.clone()));
    assert_eq!(
        f.cache.purge_expired_and_get_items(),
        &[item1, item2, item3]
    );
}

#[test]
fn items_does_not_purge_expired_items() {
    let mut f = Fixture::new();
    let item1 = TestOneTimeToken::new("token1", now(&f));
    f.cache.purge_expired_and_add(item1.clone());
    f.fast_forward(TimeDelta::from_secs(2));
    let item2 = TestOneTimeToken::new("token2", now(&f));
    f.cache.purge_expired_and_add(item2.clone());
    // Fast forward so item1 is expired, but item2 is not expired.
    f.fast_forward(max_age() - TimeDelta::from_secs(1));
    // item1 is expired, but get_items() still returns it, because no purging
    // method was called.
    assert_eq!(f.cache.get_items(), &[item1.clone(), item2.clone()]);
    // The items stay in the cache after another get_items() call.
    assert_eq!(f.cache.get_items(), &[item1, item2.clone()]);
    // Only a purging method removes expired items.
    assert_eq!(f.cache.purge_expired_and_get_items(), &[item2]);
}

#[test]
fn take_items() {
    let mut f = Fixture::new();
    let item1 = TestOneTimeToken::new("token1", now(&f));
    f.cache.purge_expired_and_add(item1);
    f.fast_forward(TimeDelta::from_secs(2));
    let item2 = TestOneTimeToken::new("token2", now(&f));
    f.cache.purge_expired_and_add(item2.clone());
    // Fast forward so item1 is expired, but item2 is not expired.
    f.fast_forward(max_age() - TimeDelta::from_secs(1));
    // take_items returns only item2, as item1 is expired.
    assert_eq!(f.cache.take_items(), vec![item2]);
    // The cache is empty now.
    assert!(f.cache.get_items().is_empty());
}

#[test]
fn take_items_empty() {
    let mut f = Fixture::new();
    assert!(f.cache.take_items().is_empty());
    assert!(f.cache.get_items().is_empty());
}

#[test]
fn custom_projection_without_equality() {
    let clock = TestClock::default();
    let mut cache = ExpiringCache::new(
        max_age(),
        Rc::new(clock.clone()) as Rc<dyn Clock>,
        |item: &ItemWithoutEquality| item.timestamp,
        |item: &ItemWithoutEquality| item.key.clone(),
    );
    let item1 = ItemWithoutEquality {
        key: "k1".to_string(),
        payload: 1,
        timestamp: clock.now_ticks(),
    };
    assert!(cache.purge_expired_and_add(item1));
    let item2 = ItemWithoutEquality {
        key: "k1".to_string(),
        payload: 2,
        timestamp: clock.now_ticks(),
    };
    assert!(!cache.purge_expired_and_add(item2));
    let item3 = ItemWithoutEquality {
        key: "k2".to_string(),
        payload: 3,
        timestamp: clock.now_ticks(),
    };
    assert!(cache.purge_expired_and_add(item3));
    let payloads: Vec<i32> = cache
        .purge_expired_and_get_items()
        .iter()
        .map(|item| item.payload)
        .collect();
    // All three items have the same timestamp. The new item goes before the
    // items with an equal timestamp (`lower_bound`), so item 3 comes first.
    assert_eq!(payloads, vec![3, 1]);
}

#[test]
fn composite_projection_excluding_timestamp() {
    let clock = TestClock::default();
    let mut cache = ExpiringCache::new(
        max_age(),
        Rc::new(clock.clone()) as Rc<dyn Clock>,
        |item: &ItemWithCompositeKey| item.arrival_time,
        |item: &ItemWithCompositeKey| CompositeKey {
            kind: item.kind.clone(),
            value: item.value.clone(),
            sender: item.sender.clone(),
        },
    );
    let now = clock.now_ticks();
    let token =
        |kind: &str, value: &str, sender: Option<&str>, at: TimeTicks| ItemWithCompositeKey {
            kind: kind.to_string(),
            value: value.to_string(),
            sender: sender.map(str::to_string),
            arrival_time: at,
        };
    assert!(cache.purge_expired_and_add(token("sms", "123456", Some("Google"), now)));
    // Same key attributes but a different arrival timestamp is a duplicate.
    assert!(!cache.purge_expired_and_add(token(
        "sms",
        "123456",
        Some("Google"),
        now + TimeDelta::from_secs(1)
    )));
    // Same type and value but different sender is not a duplicate.
    assert!(cache.purge_expired_and_add(token(
        "sms",
        "123456",
        Some("OtherSender"),
        now + TimeDelta::from_secs(2)
    )));
    // Different value is not a duplicate.
    assert!(cache.purge_expired_and_add(token(
        "sms",
        "654321",
        Some("Google"),
        now + TimeDelta::from_secs(3)
    )));
    // Different type is not a duplicate.
    assert!(cache.purge_expired_and_add(token(
        "email",
        "123456",
        Some("Google"),
        now + TimeDelta::from_secs(4)
    )));
    assert_eq!(cache.purge_expired_and_get_items().len(), 4);
}
