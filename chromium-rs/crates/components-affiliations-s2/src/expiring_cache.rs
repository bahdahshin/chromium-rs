// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/one_time_tokens/core/browser/util/expiring_cache.h`.
//!
//! The C++ class is a template over the item, the timestamp getter and the
//! projection. Here they are type parameters with the same roles: `get_timestamp`
//! gives the creation time of an item, and `projection` gives the key that two
//! items are compared by. The current time comes from a [`Clock`] passed to the
//! constructor, where the C++ reads `base::TimeTicks::Now()`.

use std::rc::Rc;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `one_time_tokens::ExpiringCache`: a list of items, oldest first, where
/// items expire `max_age` after their creation time.
pub struct ExpiringCache<T, K, GetTimestamp, Projection>
where
    K: PartialEq,
    GetTimestamp: Fn(&T) -> TimeTicks,
    Projection: Fn(&T) -> K,
{
    /// `items_`: tokens sorted from oldest to newest.
    items: Vec<T>,
    max_age: TimeDelta,
    clock: Rc<dyn Clock>,
    get_timestamp: GetTimestamp,
    projection: Projection,
}

impl<T, K, GetTimestamp, Projection> ExpiringCache<T, K, GetTimestamp, Projection>
where
    K: PartialEq,
    GetTimestamp: Fn(&T) -> TimeTicks,
    Projection: Fn(&T) -> K,
{
    /// `ExpiringCache(max_age, get_timestamp_fn, projection_fn)`.
    pub fn new(
        max_age: TimeDelta,
        clock: Rc<dyn Clock>,
        get_timestamp: GetTimestamp,
        projection: Projection,
    ) -> Self {
        Self {
            items: Vec::new(),
            max_age,
            clock,
            get_timestamp,
            projection,
        }
    }

    /// `PurgeExpiredAndAdd(item)`: purges the expired items and adds `item` if
    /// no item has the same key. Returns true if it was added.
    pub fn purge_expired_and_add(&mut self, item: T) -> bool {
        self.purge_expired();
        let key = (self.projection)(&item);
        if self
            .items
            .iter()
            .any(|existing| (self.projection)(existing) == key)
        {
            return false;
        }
        // Insert the new item while maintaining the sort order (oldest to
        // newest). Among items with the same timestamp, the new item goes first,
        // as `std::ranges::lower_bound` places it.
        let timestamp = (self.get_timestamp)(&item);
        let index = self
            .items
            .partition_point(|existing| (self.get_timestamp)(existing) < timestamp);
        self.items.insert(index, item);
        true
    }

    /// `PurgeExpiredAndGetItems()`: purges the expired items and returns the
    /// remaining items.
    pub fn purge_expired_and_get_items(&mut self) -> &[T] {
        self.purge_expired();
        &self.items
    }

    /// `GetItems()`: returns all the items, without filtering for expiration.
    pub fn get_items(&self) -> &[T] {
        &self.items
    }

    /// `TakeItems()`: purges the expired items, then returns the remaining items
    /// and clears the cache.
    pub fn take_items(&mut self) -> Vec<T> {
        self.purge_expired();
        std::mem::take(&mut self.items)
    }

    /// `PurgeExpired()`: removes the items that are older than `max_age`.
    fn purge_expired(&mut self) {
        let now = self.clock.now_ticks();
        let max_age = self.max_age;
        let get_timestamp = &self.get_timestamp;
        self.items
            .retain(|item| !(now - get_timestamp(item) > max_age));
    }
}
