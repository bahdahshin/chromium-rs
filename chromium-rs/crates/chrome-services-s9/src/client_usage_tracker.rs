// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/quota/client_usage_tracker.h` and `.cc`.
//!
//! `ClientUsageTracker` holds per-client usage tracking information and caches
//! bucket usage data. It is not thread-safe, as in the C++: all its methods run
//! on one sequence, and it is shared as an `Rc`.
//!
//! Differences from the C++ that the types show:
//!
//! - The `UsageTracker*` constructor argument is not taken. The C++ class
//!   stores nothing from it and never uses it.
//! - `mojom::QuotaClient` is the trait [`QuotaClient`] here, which has the one
//!   call this class makes. Its `BucketLocator` is the class of
//!   `components-services-s1`, as the mojom typemap gives it in C++.
//! - The `BucketUsageMap` is a `BTreeMap` of [`BucketKey`], which orders by
//!   `CompareBucketLocators`.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;
use components_services_s1::storage::buckets::bucket_locator::{
    BucketLocator, CompareBucketLocators,
};
use sql_s1::quota_callbacks::UsageCallback;
use sql_s1::special_storage_policy::{
    SpecialStoragePolicy, SpecialStoragePolicyObserver, STORAGE_UNLIMITED,
};
use storage_browser_s1::storage_key::{create_first_party, origin_of};
use url_parse_s1::Url;
use url_s3::origin::Origin;

/// The part of `mojom::QuotaClient` that this class calls.
pub trait QuotaClient {
    /// `GetBucketUsage(bucket, callback)`: the usage of `bucket`, as the client
    /// reports it later.
    fn get_bucket_usage(&self, bucket: &BucketLocator, callback: Box<dyn FnOnce(i64)>);
}

/// A bucket locator that orders by `CompareBucketLocators`, which is the
/// comparator of the C++ `BucketUsageMap`.
#[derive(Clone, Debug)]
pub struct BucketKey(pub BucketLocator);

impl BucketKey {
    fn comparator_ordering(&self, other: &Self) -> Ordering {
        let compare = CompareBucketLocators;
        if compare.compare(&self.0, &other.0) {
            Ordering::Less
        } else if compare.compare(&other.0, &self.0) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }
}

impl PartialEq for BucketKey {
    fn eq(&self, other: &Self) -> bool {
        self.comparator_ordering(other) == Ordering::Equal
    }
}

impl Eq for BucketKey {}

impl PartialOrd for BucketKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BucketKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.comparator_ordering(other)
    }
}

/// `ClientUsageTracker::BucketUsageMap`.
pub type BucketUsageMap = BTreeMap<BucketKey, i64>;

/// `ClientUsageTracker::AccumulateInfo`: the totals of one `GetBucketsUsage`.
#[derive(Debug, Default)]
struct AccumulateInfo {
    limited_usage: i64,
    unlimited_usage: i64,
}

/// The barrier of `GetBucketsUsage`: the callback runs once `remaining` calls
/// have been made, as `base::BarrierClosure` does.
struct Barrier {
    remaining: Cell<usize>,
    info: RefCell<AccumulateInfo>,
    callback: RefCell<Option<UsageCallback>>,
}

/// The object that the special storage policy calls. It holds the tracker
/// only weakly.
struct ObserverTarget {
    owner: Weak<ClientUsageTracker>,
}

impl SpecialStoragePolicyObserver for ObserverTarget {
    fn on_granted(&self, origin: &Origin, change_flags: i32) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_granted(origin, change_flags);
        }
    }

    fn on_revoked(&self, origin: &Origin, change_flags: i32) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_revoked(origin, change_flags);
        }
    }

    fn on_cleared(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_cleared();
        }
    }
}

/// Holds per-client usage tracking information and caches bucket usage data.
pub struct ClientUsageTracker {
    client: Rc<dyn QuotaClient>,
    cached_bucket_usage: RefCell<BucketUsageMap>,
    /// Storage Keys that are excluded from quota restrictions.
    non_cached_limited_storage_keys: RefCell<BTreeSet<StorageKey>>,
    non_cached_unlimited_storage_keys: RefCell<BTreeSet<StorageKey>>,
    special_storage_policy: Option<Rc<dyn SpecialStoragePolicy>>,
    /// The observer that is registered with the policy. It is kept here, so
    /// that the same object is removed from the policy on drop.
    observer: Rc<dyn SpecialStoragePolicyObserver>,
}

impl ClientUsageTracker {
    /// `ClientUsageTracker(tracker, client, special_storage_policy)`. The
    /// tracker adds itself as an observer of the policy, if there is one.
    pub fn new(
        client: Rc<dyn QuotaClient>,
        special_storage_policy: Option<Rc<dyn SpecialStoragePolicy>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let observer: Rc<dyn SpecialStoragePolicyObserver> = Rc::new(ObserverTarget {
                owner: weak.clone(),
            });
            if let Some(policy) = &special_storage_policy {
                policy.add_observer(&observer);
            }
            Self {
                client,
                cached_bucket_usage: RefCell::new(BTreeMap::new()),
                non_cached_limited_storage_keys: RefCell::new(BTreeSet::new()),
                non_cached_unlimited_storage_keys: RefCell::new(BTreeSet::new()),
                special_storage_policy,
                observer,
            }
        })
    }

    /// `GetBucketsUsage(buckets, callback)`: computes the total usage and the
    /// unlimited usage of `buckets`. A cached value is used if there is one.
    ///
    /// # Panics
    ///
    /// Panics if `buckets` is empty, as the C++ `CHECK_GT` does.
    pub fn get_buckets_usage(
        self: &Rc<Self>,
        buckets: &BTreeSet<BucketLocator>,
        callback: UsageCallback,
    ) {
        assert!(
            !buckets.is_empty(),
            "GetBucketsUsage needs at least one bucket"
        );
        let barrier = Rc::new(Barrier {
            remaining: Cell::new(buckets.len()),
            info: RefCell::new(AccumulateInfo::default()),
            callback: RefCell::new(Some(callback)),
        });
        for bucket in buckets {
            // Use a cached usage value, if we have one.
            let cached_usage = self.get_cached_bucket_usage(bucket);
            if cached_usage != -1 {
                self.accumulate_buckets_usage(&barrier, bucket, cached_usage);
                continue;
            }
            let weak = Rc::downgrade(self);
            let barrier_for_reply = Rc::clone(&barrier);
            let bucket_for_reply = bucket.clone();
            self.client.get_bucket_usage(
                bucket,
                Box::new(move |usage| {
                    if let Some(this) = weak.upgrade() {
                        this.accumulate_buckets_usage(&barrier_for_reply, &bucket_for_reply, usage);
                    }
                }),
            );
        }
    }

    /// `UpdateBucketUsageCache(bucket, delta)`: reflects an increase by `delta`
    /// to the usage of `bucket`. Ignored if the usage is not cached. `None`
    /// removes the usage from the cache, to be calculated again later.
    pub fn update_bucket_usage_cache(&self, bucket: &BucketLocator, delta: Option<i64>) {
        if !self.is_usage_cache_enabled_for_storage_key(&bucket.storage_key) {
            return;
        }
        let key = BucketKey(bucket.clone());
        let mut cached = self.cached_bucket_usage.borrow_mut();
        let Some(usage) = cached.get_mut(&key) else {
            return;
        };
        match delta {
            Some(delta) => {
                // Constrain `delta` so that the usage does not go below zero.
                *usage = usage.saturating_add(delta.max(usage.saturating_neg()));
            }
            None => {
                cached.remove(&key);
            }
        }
    }

    /// `DeleteBucketCache(bucket)`: deletes `bucket` from the cache if it
    /// exists.
    pub fn delete_bucket_cache(&self, bucket: &BucketLocator) {
        self.cached_bucket_usage
            .borrow_mut()
            .remove(&BucketKey(bucket.clone()));
    }

    /// `GetCachedUsage()`: the total of all cached usage. The sum saturates at
    /// the bounds of `i64`.
    pub fn get_cached_usage(&self) -> i64 {
        self.cached_bucket_usage
            .borrow()
            .values()
            .fold(0i64, |total, usage| total.saturating_add(*usage))
    }

    /// `GetCachedBucketsUsage()`: the cached usage, by bucket.
    pub fn get_cached_buckets_usage(&self) -> std::cell::Ref<'_, BucketUsageMap> {
        self.cached_bucket_usage.borrow()
    }

    /// `SetUsageCacheEnabled(storage_key, enabled)`: sets whether the storage
    /// key is excluded from quota restrictions.
    pub fn set_usage_cache_enabled(&self, storage_key: &StorageKey, enabled: bool) {
        let key = storage_key.clone();
        if enabled {
            self.non_cached_limited_storage_keys
                .borrow_mut()
                .remove(&key);
            self.non_cached_unlimited_storage_keys
                .borrow_mut()
                .remove(&key);
            return;
        }

        // Remove the cached buckets of `storage_key`.
        self.cached_bucket_usage
            .borrow_mut()
            .retain(|bucket, _| bucket.0.storage_key != *storage_key);

        // Exclude `storage_key` from quota restrictions.
        if self.is_storage_unlimited(storage_key) {
            self.non_cached_unlimited_storage_keys
                .borrow_mut()
                .insert(key);
        } else {
            self.non_cached_limited_storage_keys
                .borrow_mut()
                .insert(key);
        }
    }

    /// `IsUsageCacheEnabledForStorageKey`.
    fn is_usage_cache_enabled_for_storage_key(&self, storage_key: &StorageKey) -> bool {
        let key = storage_key.clone();
        !self.non_cached_limited_storage_keys.borrow().contains(&key)
            && !self
                .non_cached_unlimited_storage_keys
                .borrow()
                .contains(&key)
    }

    /// `AccumulateBucketsUsage`: adds the usage of one bucket to the totals of
    /// the barrier. The last call runs the callback.
    fn accumulate_buckets_usage(&self, barrier: &Rc<Barrier>, bucket: &BucketLocator, usage: i64) {
        // Defend against confusing inputs from clients.
        let usage = usage.max(0);
        {
            let mut info = barrier.info.borrow_mut();
            if self.is_storage_unlimited(&bucket.storage_key) {
                info.unlimited_usage = info.unlimited_usage.saturating_add(usage);
            } else {
                info.limited_usage = info.limited_usage.saturating_add(usage);
            }
        }
        if self.is_usage_cache_enabled_for_storage_key(&bucket.storage_key) {
            self.cache_bucket_usage(bucket, usage);
        }
        // The barrier: the last call finishes the callback.
        let remaining = barrier.remaining.get().saturating_sub(1);
        barrier.remaining.set(remaining);
        if remaining == 0 {
            let callback = barrier.callback.borrow_mut().take();
            let info = std::mem::take(&mut *barrier.info.borrow_mut());
            if let Some(callback) = callback {
                Self::finally_send_buckets_usage(callback, info);
            }
        }
    }

    /// `FinallySendBucketsUsage`: runs the callback with the total and the
    /// unlimited usage.
    fn finally_send_buckets_usage(callback: UsageCallback, info: AccumulateInfo) {
        assert!(info.limited_usage >= 0, "CHECK_GE(limited_usage, 0)");
        assert!(info.unlimited_usage >= 0, "CHECK_GE(unlimited_usage, 0)");
        callback((
            info.limited_usage.saturating_add(info.unlimited_usage),
            info.unlimited_usage,
        ));
    }

    /// `CacheBucketUsage(bucket, usage)`: adds or replaces the usage of
    /// `bucket` in the cache.
    fn cache_bucket_usage(&self, bucket: &BucketLocator, new_usage: i64) {
        debug_assert!(self.is_usage_cache_enabled_for_storage_key(&bucket.storage_key));
        self.cached_bucket_usage
            .borrow_mut()
            .insert(BucketKey(bucket.clone()), new_usage);
    }

    /// `GetCachedBucketUsage(bucket)`: the cached usage, or -1 if none is
    /// cached.
    fn get_cached_bucket_usage(&self, bucket: &BucketLocator) -> i64 {
        self.cached_bucket_usage
            .borrow()
            .get(&BucketKey(bucket.clone()))
            .copied()
            .unwrap_or(-1)
    }

    /// `GetBucketUsage(bucket, callback)`: retrieves the usage of `bucket` from
    /// the client, and caches it. The C++ class declares it private, and its
    /// own code does not call it.
    pub fn get_bucket_usage(self: &Rc<Self>, bucket: &BucketLocator, callback: UsageCallback) {
        let weak = Rc::downgrade(self);
        let bucket_for_reply = bucket.clone();
        self.client.get_bucket_usage(
            bucket,
            Box::new(move |usage| {
                if let Some(this) = weak.upgrade() {
                    this.did_get_bucket_usage(&bucket_for_reply, callback, usage);
                }
            }),
        );
    }

    /// `DidGetBucketUsage(bucket, callback, usage)`.
    fn did_get_bucket_usage(&self, bucket: &BucketLocator, callback: UsageCallback, usage: i64) {
        if self.is_usage_cache_enabled_for_storage_key(&bucket.storage_key) {
            self.cache_bucket_usage(bucket, usage);
        }
        let unlimited_usage = if self.is_storage_unlimited(&bucket.storage_key) {
            usage
        } else {
            0
        };
        callback((usage, unlimited_usage));
    }

    /// `OnGranted(origin, change_flags)`: the origin gets unlimited storage.
    fn on_granted(&self, origin: &Origin, change_flags: i32) {
        let key = create_first_party(origin);
        if change_flags & STORAGE_UNLIMITED != 0
            && self
                .non_cached_limited_storage_keys
                .borrow_mut()
                .remove(&key)
        {
            self.non_cached_unlimited_storage_keys
                .borrow_mut()
                .insert(key);
        }
    }

    /// `OnRevoked(origin, change_flags)`: the origin loses unlimited storage.
    fn on_revoked(&self, origin: &Origin, change_flags: i32) {
        let key = create_first_party(origin);
        if change_flags & STORAGE_UNLIMITED != 0
            && self
                .non_cached_unlimited_storage_keys
                .borrow_mut()
                .remove(&key)
        {
            self.non_cached_limited_storage_keys
                .borrow_mut()
                .insert(key);
        }
    }

    /// `OnCleared()`: every unlimited storage key becomes limited.
    fn on_cleared(&self) {
        let mut unlimited = self.non_cached_unlimited_storage_keys.borrow_mut();
        self.non_cached_limited_storage_keys
            .borrow_mut()
            .extend(std::mem::take(&mut *unlimited));
    }

    /// `IsStorageUnlimited(storage_key)`: whether the policy gives the origin of
    /// the key unlimited storage. False if there is no policy.
    fn is_storage_unlimited(&self, storage_key: &StorageKey) -> bool {
        match &self.special_storage_policy {
            Some(policy) => {
                let url = origin_of(storage_key).get_url(&Url::default());
                policy.is_storage_unlimited(&url)
            }
            None => false,
        }
    }
}

impl Drop for ClientUsageTracker {
    fn drop(&mut self) {
        if let Some(policy) = &self.special_storage_policy {
            policy.remove_observer(&self.observer);
        }
    }
}

#[cfg(test)]
mod tests {
    type Reply = Box<dyn FnOnce(i64)>;
    use super::*;
    use sql_s1::special_storage_policy::SpecialStoragePolicyObservers;
    use storage_browser_s1::storage_key::create_from_string_for_testing;
    use url_s2::gurl::GURL;

    /// The fake client. It keeps the requests, and the test answers them.
    #[derive(Default)]
    struct FakeClient {
        requests: RefCell<Vec<BucketLocator>>,
        replies: RefCell<Vec<Reply>>,
    }

    impl QuotaClient for FakeClient {
        fn get_bucket_usage(&self, bucket: &BucketLocator, callback: Box<dyn FnOnce(i64)>) {
            self.requests.borrow_mut().push(bucket.clone());
            self.replies.borrow_mut().push(callback);
        }
    }

    impl FakeClient {
        /// Answers the oldest request that is still waiting.
        fn reply(&self, usage: i64) {
            let callback = self.replies.borrow_mut().remove(0);
            callback(usage);
        }

        fn request_count(&self) -> usize {
            self.requests.borrow().len()
        }
    }

    /// The fake policy. The origin "http://unlimited.com" has unlimited storage.
    #[derive(Default)]
    struct FakePolicy {
        observers: SpecialStoragePolicyObservers,
    }

    impl SpecialStoragePolicy for FakePolicy {
        fn observers(&self) -> &SpecialStoragePolicyObservers {
            &self.observers
        }
        fn is_storage_protected(&self, _origin: &GURL) -> bool {
            false
        }
        fn is_storage_unlimited(&self, origin: &GURL) -> bool {
            origin.spec() == b"http://unlimited.com/"
        }
        fn is_storage_persistent(&self, _origin: &GURL) -> bool {
            false
        }
        fn has_isolated_storage(&self, _origin: &GURL) -> bool {
            false
        }
        fn is_storage_session_only(&self, _origin: &GURL) -> bool {
            false
        }
        fn has_session_only_origins(&self) -> bool {
            false
        }
    }

    fn bucket(origin: &str) -> BucketLocator {
        BucketLocator::for_default_bucket(create_from_string_for_testing(origin))
    }

    type Result = Rc<RefCell<Vec<(i64, i64)>>>;

    fn recorder(result: &Result) -> UsageCallback {
        let result = Rc::clone(result);
        Box::new(move |usage| result.borrow_mut().push(usage))
    }

    #[test]
    fn buckets_usage_waits_for_every_reply() {
        let client = Rc::new(FakeClient::default());
        let tracker = ClientUsageTracker::new(client.clone(), None);
        let result: Result = Rc::new(RefCell::new(Vec::new()));
        let buckets: BTreeSet<BucketLocator> = [bucket("http://a.com"), bucket("http://b.com")]
            .into_iter()
            .collect();

        tracker.get_buckets_usage(&buckets, recorder(&result));
        assert_eq!(client.request_count(), 2);
        assert!(result.borrow().is_empty());

        client.reply(10);
        assert!(result.borrow().is_empty());
        client.reply(5);
        assert_eq!(*result.borrow(), vec![(15, 0)]);
        assert_eq!(tracker.get_cached_usage(), 15);
    }

    #[test]
    fn cached_usage_is_used_without_a_request() {
        let client = Rc::new(FakeClient::default());
        let tracker = ClientUsageTracker::new(client.clone(), None);
        let result: Result = Rc::new(RefCell::new(Vec::new()));
        let buckets: BTreeSet<BucketLocator> = [bucket("http://a.com")].into_iter().collect();

        tracker.get_buckets_usage(&buckets, recorder(&result));
        client.reply(42);
        tracker.get_buckets_usage(&buckets, recorder(&result));

        assert_eq!(client.request_count(), 1);
        assert_eq!(*result.borrow(), vec![(42, 0), (42, 0)]);
    }

    #[test]
    fn unlimited_usage_is_reported_separately() {
        let client = Rc::new(FakeClient::default());
        let policy: Rc<dyn SpecialStoragePolicy> = Rc::new(FakePolicy::default());
        let tracker = ClientUsageTracker::new(client.clone(), Some(policy));
        let result: Result = Rc::new(RefCell::new(Vec::new()));
        let buckets: BTreeSet<BucketLocator> =
            [bucket("http://a.com"), bucket("http://unlimited.com")]
                .into_iter()
                .collect();

        tracker.get_buckets_usage(&buckets, recorder(&result));
        // The buckets are requested in their order, "http://a.com" first.
        client.reply(10);
        client.reply(7);
        assert_eq!(*result.borrow(), vec![(17, 7)]);
    }

    #[test]
    fn negative_reported_usage_is_clamped_to_zero() {
        let client = Rc::new(FakeClient::default());
        let tracker = ClientUsageTracker::new(client.clone(), None);
        let result: Result = Rc::new(RefCell::new(Vec::new()));
        let buckets: BTreeSet<BucketLocator> = [bucket("http://a.com")].into_iter().collect();

        tracker.get_buckets_usage(&buckets, recorder(&result));
        client.reply(-5);
        assert_eq!(*result.borrow(), vec![(0, 0)]);
        assert_eq!(tracker.get_cached_usage(), 0);
    }

    #[test]
    fn update_bucket_usage_cache_clamps_negative_deltas() {
        let client = Rc::new(FakeClient::default());
        let tracker = ClientUsageTracker::new(client.clone(), None);
        let result: Result = Rc::new(RefCell::new(Vec::new()));
        let a = bucket("http://a.com");
        let buckets: BTreeSet<BucketLocator> = [a.clone()].into_iter().collect();
        tracker.get_buckets_usage(&buckets, recorder(&result));
        client.reply(10);

        tracker.update_bucket_usage_cache(&a, Some(5));
        assert_eq!(tracker.get_cached_usage(), 15);
        tracker.update_bucket_usage_cache(&a, Some(-50));
        assert_eq!(tracker.get_cached_usage(), 0);
        tracker.update_bucket_usage_cache(&a, Some(3));
        assert_eq!(tracker.get_cached_usage(), 3);

        // `None` removes the cached usage.
        tracker.update_bucket_usage_cache(&a, None);
        assert!(tracker.get_cached_buckets_usage().is_empty());
    }

    #[test]
    fn update_is_ignored_for_uncached_buckets() {
        let client = Rc::new(FakeClient::default());
        let tracker = ClientUsageTracker::new(client, None);
        tracker.update_bucket_usage_cache(&bucket("http://a.com"), Some(5));
        assert!(tracker.get_cached_buckets_usage().is_empty());
    }

    #[test]
    fn delete_bucket_cache_removes_one_bucket() {
        let client = Rc::new(FakeClient::default());
        let tracker = ClientUsageTracker::new(client.clone(), None);
        let result: Result = Rc::new(RefCell::new(Vec::new()));
        let a = bucket("http://a.com");
        let b = bucket("http://b.com");
        let buckets: BTreeSet<BucketLocator> = [a.clone(), b.clone()].into_iter().collect();
        tracker.get_buckets_usage(&buckets, recorder(&result));
        client.reply(1);
        client.reply(2);

        tracker.delete_bucket_cache(&a);
        let cached = tracker.get_cached_buckets_usage();
        assert_eq!(cached.len(), 1);
        assert_eq!(cached.get(&BucketKey(b)), Some(&2));
    }

    #[test]
    fn disabling_the_cache_drops_the_storage_key() {
        let client = Rc::new(FakeClient::default());
        let tracker = ClientUsageTracker::new(client.clone(), None);
        let result: Result = Rc::new(RefCell::new(Vec::new()));
        let a = bucket("http://a.com");
        let buckets: BTreeSet<BucketLocator> = [a.clone()].into_iter().collect();
        tracker.get_buckets_usage(&buckets, recorder(&result));
        client.reply(9);
        assert_eq!(tracker.get_cached_usage(), 9);

        tracker.set_usage_cache_enabled(&a.storage_key, false);
        assert!(tracker.get_cached_buckets_usage().is_empty());

        // Nothing is cached for the key while the cache is off, so every
        // request goes to the client.
        tracker.get_buckets_usage(&buckets, recorder(&result));
        assert_eq!(client.request_count(), 2);
        client.reply(4);
        assert!(tracker.get_cached_buckets_usage().is_empty());
        assert_eq!(*result.borrow(), vec![(9, 0), (4, 0)]);

        // Enabling it again lets the usage be cached.
        tracker.set_usage_cache_enabled(&a.storage_key, true);
        tracker.get_buckets_usage(&buckets, recorder(&result));
        client.reply(6);
        assert_eq!(tracker.get_cached_usage(), 6);
    }

    #[test]
    fn observer_is_removed_when_the_tracker_is_dropped() {
        let policy = Rc::new(FakePolicy::default());
        let shared: Rc<dyn SpecialStoragePolicy> = policy.clone();
        let client = Rc::new(FakeClient::default());
        let tracker = ClientUsageTracker::new(client, Some(shared));
        drop(tracker);
        // The policy notifies no observer any more, and nothing fails.
        policy.notify_cleared();
        policy.notify_granted(
            &create_first_party_origin("http://unlimited.com"),
            STORAGE_UNLIMITED,
        );
    }

    fn create_first_party_origin(text: &str) -> Origin {
        origin_of(&create_from_string_for_testing(text))
    }
}
