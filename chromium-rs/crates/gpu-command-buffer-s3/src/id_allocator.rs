// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/id_allocator.h` and `id_allocator.cc`.
//!
//! The used IDs are kept as ranges, `first_id -> last_id`, in a `BTreeMap`
//! like the C++ `std::map`. The map always holds the entry `0 -> 0`, so that
//! the entry before any valid ID exists. The C++ iterator steps (`--it`, `++it`)
//! are written as range queries on the map.

use std::collections::BTreeMap;
use std::ops::Bound;

/// `gpu::ResourceId`.
pub type ResourceId = u32;

/// `gpu::kInvalidResource`: the ID that is never allocated.
pub const INVALID_RESOURCE: ResourceId = 0;

/// `gpu::IdAllocator`: allocates and frees IDs, and merges adjacent ranges.
#[derive(Debug)]
pub struct IdAllocator {
    /// first_id -> last_id mapping.
    used_ids: BTreeMap<ResourceId, ResourceId>,
}

impl Default for IdAllocator {
    fn default() -> Self {
        Self::new()
    }
}

impl IdAllocator {
    /// `IdAllocator()`.
    pub fn new() -> Self {
        // Simplify the code by making sure that lower_bound(id) never returns
        // the beginning of the map, if id is valid (eg != kInvalidResource).
        let mut used_ids = BTreeMap::new();
        used_ids.insert(0, 0);
        Self { used_ids }
    }

    /// `AllocateID()`: allocates one new ID, or returns `INVALID_RESOURCE`.
    pub fn allocate_id(&mut self) -> ResourceId {
        self.allocate_id_range(1)
    }

    /// `AllocateIDAtOrAbove(desired_id)`. Allocates an ID starting at or above
    /// `desired_id`. It may wrap if it starts near the limit.
    pub fn allocate_id_at_or_above(&mut self, desired_id: ResourceId) -> ResourceId {
        if desired_id == 0 || desired_id == 1 {
            return self.allocate_id_range(1);
        }

        // C++: `current` is the first range that starts at or after
        // `desired_id`, and `next` is the range after `current`.
        let lower = self.lower_bound(desired_id);
        let (current_first, mut last_id, next) = match lower {
            Some((first, last)) if first <= desired_id => (first, last, self.successor(first)),
            // `--current`: the range before the first one that starts after
            // `desired_id`. The map always holds the entry 0.
            _ => match self.predecessor(desired_id) {
                Some((first, last)) => (first, last, lower),
                None => return INVALID_RESOURCE,
            },
        };

        debug_assert!(desired_id >= current_first);
        if desired_id.wrapping_sub(1) <= last_id {
            // Append to current range.
            last_id = last_id.wrapping_add(1);
            if last_id == 0 {
                // The increment overflowed.
                return self.allocate_id_range(1);
            }
            self.set_last(current_first, last_id);
            if let Some((next_first, next_last)) = next {
                if next_first.wrapping_sub(1) == last_id {
                    // Merge with next range.
                    self.set_last(current_first, next_last);
                    self.used_ids.remove(&next_first);
                }
            }
            return last_id;
        } else if let Some((next_first, next_last)) = next {
            if next_first.wrapping_sub(1) == desired_id {
                // Prepend to next range.
                self.used_ids.remove(&next_first);
                self.used_ids.insert(desired_id, next_last);
                return desired_id;
            }
        }

        self.used_ids.insert(desired_id, desired_id);
        desired_id
    }

    /// `AllocateIDRange(range)`: allocates `range` contiguous IDs, and returns
    /// the first one, or `INVALID_RESOURCE` when the allocation failed.
    pub fn allocate_id_range(&mut self, range: u32) -> ResourceId {
        debug_assert!(range > 0);
        let Some((mut current_first, _)) = self.used_ids.first_key_value().map(|(k, v)| (*k, *v))
        else {
            return INVALID_RESOURCE;
        };
        let mut next = self.successor(current_first);
        while let Some((next_first, _)) = next {
            let current_last = self.last_of(current_first);
            if next_first.wrapping_sub(current_last) > range {
                break;
            }
            current_first = next_first;
            next = self.successor(next_first);
        }

        let first_id = self.last_of(current_first).wrapping_add(1);
        let last_id = first_id.wrapping_add(range).wrapping_sub(1);
        if first_id == 0 || last_id < first_id {
            return INVALID_RESOURCE;
        }

        self.set_last(current_first, last_id);
        if let Some((next_first, next_last)) = next {
            if next_first.wrapping_sub(1) == last_id {
                // Merge with next range.
                self.set_last(current_first, next_last);
                self.used_ids.remove(&next_first);
            }
        }
        first_id
    }

    /// `MarkAsUsed(id)`. Returns false if the ID was already used.
    pub fn mark_as_used(&mut self, id: ResourceId) -> bool {
        debug_assert!(id != INVALID_RESOURCE);
        let lower = self.lower_bound(id);
        if let Some((first, _)) = lower {
            if first == id {
                return false;
            }
        }
        let next = lower;
        let Some((current_first, current_last)) = self.predecessor(id) else {
            return false;
        };
        if current_last >= id {
            return false;
        }
        debug_assert!(current_first < id && current_last < id);

        if current_last.wrapping_add(1) == id {
            // Append to current range.
            self.set_last(current_first, id);
            if let Some((next_first, next_last)) = next {
                if next_first.wrapping_sub(1) == id {
                    // Merge with next range.
                    self.set_last(current_first, next_last);
                    self.used_ids.remove(&next_first);
                }
            }
            true
        } else if let Some((next_first, next_last)) = next.filter(|(f, _)| f.wrapping_sub(1) == id)
        {
            // Prepend to next range.
            self.used_ids.remove(&next_first);
            self.used_ids.insert(id, next_last);
            true
        } else {
            self.used_ids.insert(id, id);
            true
        }
    }

    /// `FreeID(id)`.
    pub fn free_id(&mut self, id: ResourceId) {
        self.free_id_range(id, 1);
    }

    /// `FreeIDRange(first_id, range)`: frees `range` contiguous IDs from
    /// `first_id`. Freeing the ID 0 is ignored.
    pub fn free_id_range(&mut self, mut first_id: ResourceId, mut range: u32) {
        if range == 0 || (first_id == 0 && range == 1) {
            return;
        }
        if first_id == 0 {
            first_id += 1;
            range -= 1;
        }

        let mut last_id = first_id.wrapping_add(range).wrapping_sub(1);
        if last_id < first_id {
            last_id = u32::MAX;
        }

        loop {
            // The last range that starts at or before `last_id`. The entry 0
            // always qualifies, and it ends before `first_id`.
            let Some((current_first, current_last)) = self
                .used_ids
                .range(..=last_id)
                .next_back()
                .map(|(k, v)| (*k, *v))
            else {
                return;
            };
            if current_last < first_id {
                return;
            }
            if current_first >= first_id {
                self.used_ids.remove(&current_first);
                if last_id < current_last {
                    self.used_ids.insert(last_id + 1, current_last);
                }
            } else if current_last <= last_id {
                self.set_last(current_first, first_id - 1);
            } else {
                debug_assert!(current_first < first_id && current_last > last_id);
                self.set_last(current_first, first_id - 1);
                self.used_ids.insert(last_id + 1, current_last);
            }
        }
    }

    /// `InUse(id)`: whether the ID is allocated.
    pub fn in_use(&self, id: ResourceId) -> bool {
        if id == INVALID_RESOURCE {
            return false;
        }
        if let Some((first, _)) = self.lower_bound(id) {
            if first == id {
                return true;
            }
        }
        match self.predecessor(id) {
            Some((_, last)) => last >= id,
            None => false,
        }
    }

    /// `lower_bound(id)`: the first range that starts at or after `id`.
    fn lower_bound(&self, id: ResourceId) -> Option<(ResourceId, ResourceId)> {
        self.used_ids.range(id..).next().map(|(k, v)| (*k, *v))
    }

    /// The range before the first one that starts at or after `id`: the
    /// last range that starts before `id`.
    fn predecessor(&self, id: ResourceId) -> Option<(ResourceId, ResourceId)> {
        self.used_ids.range(..id).next_back().map(|(k, v)| (*k, *v))
    }

    /// The range after the one that starts at `first`.
    fn successor(&self, first: ResourceId) -> Option<(ResourceId, ResourceId)> {
        self.used_ids
            .range((Bound::Excluded(first), Bound::Unbounded))
            .next()
            .map(|(k, v)| (*k, *v))
    }

    /// The last ID of the range that starts at `first`. It is 0 when there
    /// is no such range, which the callers never ask for.
    fn last_of(&self, first: ResourceId) -> ResourceId {
        self.used_ids
            .get(&first)
            .copied()
            .unwrap_or(INVALID_RESOURCE)
    }

    /// Sets the last ID of the range that starts at `first`.
    fn set_last(&mut self, first: ResourceId, last: ResourceId) {
        if let Some(value) = self.used_ids.get_mut(&first) {
            *value = last;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocate_id_starts_at_one_and_counts_up() {
        let mut ids = IdAllocator::new();
        assert_eq!(ids.allocate_id(), 1);
        assert_eq!(ids.allocate_id(), 2);
        assert_eq!(ids.allocate_id(), 3);
        assert!(ids.in_use(2));
        assert!(!ids.in_use(4));
    }

    #[test]
    fn invalid_id_is_never_in_use() {
        let ids = IdAllocator::new();
        assert!(!ids.in_use(INVALID_RESOURCE));
    }

    #[test]
    fn free_then_allocate_reuses_space_in_a_gap() {
        let mut ids = IdAllocator::new();
        assert_eq!(ids.allocate_id_range(5), 1);
        ids.free_id(3);
        assert!(!ids.in_use(3));
        assert!(ids.in_use(2));
        assert!(ids.in_use(4));
        assert_eq!(ids.allocate_id(), 3);
        assert!(ids.in_use(3));
    }

    #[test]
    fn free_id_range_ignores_zero_and_empty_ranges() {
        let mut ids = IdAllocator::new();
        assert_eq!(ids.allocate_id_range(2), 1);
        ids.free_id_range(0, 1);
        ids.free_id_range(1, 0);
        assert!(ids.in_use(1));
        assert!(ids.in_use(2));
    }

    #[test]
    fn free_id_range_splits_a_range() {
        let mut ids = IdAllocator::new();
        assert_eq!(ids.allocate_id_range(10), 1);
        ids.free_id_range(4, 2);
        for id in 1..=10 {
            assert_eq!(ids.in_use(id), !(4..=5).contains(&id), "id {id}");
        }
    }

    #[test]
    fn mark_as_used_reports_already_used_ids() {
        let mut ids = IdAllocator::new();
        assert!(ids.mark_as_used(5));
        assert!(!ids.mark_as_used(5));
        assert!(ids.mark_as_used(6));
        assert!(ids.mark_as_used(4));
        assert!(ids.in_use(4));
        assert!(ids.in_use(6));
        assert!(!ids.in_use(3));
        assert!(!ids.mark_as_used(INVALID_RESOURCE.wrapping_add(4)));
    }

    #[test]
    fn allocate_at_or_above_skips_used_ids() {
        let mut ids = IdAllocator::new();
        assert!(ids.mark_as_used(10));
        assert_eq!(ids.allocate_id_at_or_above(10), 11);
        assert!(ids.in_use(11));
        assert_eq!(ids.allocate_id_at_or_above(0), 1);
        assert_eq!(ids.allocate_id_at_or_above(50), 50);
    }

    #[test]
    fn allocate_id_range_fails_when_it_wraps() {
        let mut ids = IdAllocator::new();
        assert!(ids.mark_as_used(u32::MAX));
        assert_eq!(ids.allocate_id_range(u32::MAX), INVALID_RESOURCE);
    }
}
