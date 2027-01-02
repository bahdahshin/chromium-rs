// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/resources/resource_id.{h,cc}`.

use std::collections::{BTreeMap, BTreeSet};

/// `viz::ResourceId`: a `base::IdTypeU32`. Zero is the invalid id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceId(u32);

/// `kInvalidResourceId`.
pub const K_INVALID_RESOURCE_ID: ResourceId = ResourceId(0);

/// `kNumReservedResourceIds`.
pub const K_NUM_RESERVED_RESOURCE_IDS: u32 = 3000;

/// `kVizReservedRangeStartId`.
pub const K_VIZ_RESERVED_RANGE_START_ID: ResourceId =
    ResourceId(u32::MAX - K_NUM_RESERVED_RESOURCE_IDS);

impl ResourceId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// `GetUnsafeValue()`.
    pub const fn get_unsafe_value(self) -> u32 {
        self.0
    }
}

/// `ResourceIdSet`: a `base::flat_set`, kept sorted.
pub type ResourceIdSet = BTreeSet<ResourceId>;

/// `ResourceIdGenerator`: hands out ids from `start_id` upwards, and starts
/// again at `start_id` before the reserved range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceIdGenerator {
    start_id: u32,
    next_id: u32,
}

impl Default for ResourceIdGenerator {
    fn default() -> Self {
        Self {
            start_id: 1,
            next_id: 1,
        }
    }
}

impl ResourceIdGenerator {
    /// # Panics
    ///
    /// Debug builds panic unless `start_id` is valid and below the reserved
    /// range (`DCHECK`).
    pub fn new(start_id: u32) -> Self {
        debug_assert!(start_id > K_INVALID_RESOURCE_ID.get_unsafe_value());
        debug_assert!(start_id < K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value());
        Self {
            start_id,
            next_id: start_id,
        }
    }

    /// `GenerateNextId()`.
    pub fn generate_next_id(&mut self) -> ResourceId {
        if ResourceId(self.next_id) >= K_VIZ_RESERVED_RANGE_START_ID {
            self.next_id = self.start_id;
        }
        let result = ResourceId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        debug_assert!(result < K_VIZ_RESERVED_RANGE_START_ID);
        result
    }

    /// `PeekNextValueForTesting()`: the next value, without incrementing it.
    /// It does not consider the reserved range.
    pub fn peek_next_value_for_testing(&self) -> ResourceId {
        ResourceId(self.next_id)
    }
}

/// `ResourceIdHasher`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ResourceIdHasher;

impl ResourceIdHasher {
    pub fn hash(&self, resource_id: &ResourceId) -> usize {
        resource_id.get_unsafe_value() as usize
    }
}

/// `ReservedResourceIdTracker`: hands out ids from the reserved range, and
/// counts how many references each one has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReservedResourceIdTracker {
    next_id: u32,
    id_ref_counts: BTreeMap<ResourceId, i32>,
}

impl Default for ReservedResourceIdTracker {
    fn default() -> Self {
        Self {
            next_id: K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value(),
            id_ref_counts: BTreeMap::new(),
        }
    }
}

impl ReservedResourceIdTracker {
    /// `AllocId(initial_ref_count)`.
    ///
    /// # Panics
    ///
    /// Panics when all reserved ids are in use (`CHECK_LT`).
    pub fn alloc_id(&mut self, initial_ref_count: i32) -> ResourceId {
        assert!((self.id_ref_counts.len() as u64) < K_NUM_RESERVED_RESOURCE_IDS as u64);
        // There is at least one free id, so this loop ends.
        while self.id_ref_counts.contains_key(&ResourceId(self.next_id)) {
            if self.next_id == u32::MAX {
                self.next_id = K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value();
            } else {
                self.next_id += 1;
            }
        }
        debug_assert!(self.next_id >= K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value());
        let id = ResourceId(self.next_id);
        self.id_ref_counts.insert(id, initial_ref_count);
        id
    }

    /// `RefId(id, count)`.
    ///
    /// # Panics
    ///
    /// Panics when `id` is not tracked (`CHECK`).
    pub fn ref_id(&mut self, id: ResourceId, count: i32) {
        let refs = self.id_ref_counts.get_mut(&id);
        assert!(refs.is_some());
        if let Some(refs) = refs {
            *refs = refs.wrapping_add(count);
        }
    }

    /// `UnrefId(id, count)`: returns true if there are no more refs to `id`.
    ///
    /// # Panics
    ///
    /// Panics when `id` is not tracked, or when it has fewer than `count`
    /// refs (`CHECK`).
    pub fn unref_id(&mut self, id: ResourceId, count: i32) -> bool {
        let refs = self.id_ref_counts.get_mut(&id);
        assert!(refs.is_some());
        let Some(refs) = refs else {
            return false;
        };
        assert!(*refs >= count);
        *refs = refs.wrapping_sub(count);
        if *refs == 0 {
            self.id_ref_counts.remove(&id);
            return true;
        }
        false
    }

    /// `IsTracked(id)`.
    pub fn is_tracked(&self, id: ResourceId) -> bool {
        self.id_ref_counts.contains_key(&id)
    }

    /// `set_next_id_for_test`.
    pub fn set_next_id_for_test(&mut self, next_id: u32) {
        self.next_id = next_id;
    }

    /// `id_ref_counts_size_for_testing()`.
    pub fn id_ref_counts_size_for_testing(&self) -> usize {
        self.id_ref_counts.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_range_constants() {
        assert_eq!(0, K_INVALID_RESOURCE_ID.get_unsafe_value());
        assert_eq!(3000, K_NUM_RESERVED_RESOURCE_IDS);
        assert_eq!(
            u32::MAX - 3000,
            K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value()
        );
    }

    #[test]
    fn generator_wraps_before_reserved_range() {
        let mut generator = ResourceIdGenerator::new(1);
        assert_eq!(ResourceId(1), generator.generate_next_id());
        assert_eq!(ResourceId(2), generator.generate_next_id());
        assert_eq!(ResourceId(3), generator.peek_next_value_for_testing());

        let mut near_end =
            ResourceIdGenerator::new(K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value() - 1);
        assert_eq!(
            ResourceId(K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value() - 1),
            near_end.generate_next_id()
        );
        // The next value is in the reserved range, so the generator starts over.
        assert_eq!(
            ResourceId(K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value() - 1),
            near_end.generate_next_id()
        );
    }

    #[test]
    fn default_generator_starts_at_one() {
        let mut generator = ResourceIdGenerator::default();
        assert_eq!(ResourceId(1), generator.generate_next_id());
    }

    #[test]
    fn tracker_alloc_ref_unref() {
        let mut tracker = ReservedResourceIdTracker::default();
        let first = tracker.alloc_id(2);
        assert_eq!(K_VIZ_RESERVED_RANGE_START_ID, first);
        assert!(tracker.is_tracked(first));
        tracker.ref_id(first, 1);
        assert!(!tracker.unref_id(first, 2));
        assert!(tracker.is_tracked(first));
        assert!(tracker.unref_id(first, 1));
        assert!(!tracker.is_tracked(first));
        assert_eq!(0, tracker.id_ref_counts_size_for_testing());
    }

    #[test]
    fn tracker_skips_tracked_ids_and_wraps() {
        let mut tracker = ReservedResourceIdTracker::default();
        let a = tracker.alloc_id(1);
        tracker.set_next_id_for_test(a.get_unsafe_value());
        let b = tracker.alloc_id(1);
        assert_eq!(ResourceId(a.get_unsafe_value() + 1), b);

        tracker.set_next_id_for_test(u32::MAX);
        let c = tracker.alloc_id(1);
        assert_eq!(ResourceId(u32::MAX), c);
        // The start of the range (a) and the next id (b) are taken, so the
        // search wraps around and finds the id after b.
        let d = tracker.alloc_id(1);
        assert_eq!(ResourceId(a.get_unsafe_value() + 2), d);
    }

    #[test]
    #[should_panic]
    fn unref_below_zero_panics() {
        let mut tracker = ReservedResourceIdTracker::default();
        let id = tracker.alloc_id(1);
        let _ = tracker.unref_id(id, 2);
    }

    #[test]
    fn set_is_sorted() {
        let mut set = ResourceIdSet::new();
        set.insert(ResourceId(3));
        set.insert(ResourceId(1));
        assert_eq!(
            vec![ResourceId(1), ResourceId(3)],
            set.into_iter().collect::<Vec<_>>()
        );
    }
}
