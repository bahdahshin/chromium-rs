// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cast/common/mod_util.h`: finds the oldest and the previous
//! entries of a map whose keys are sequence numbers that wrap around.
//!
//! The C++ templates take any map. The only user keys its map by `uint64_t`,
//! so these functions take a `BTreeMap<u64, V>`. The iterators are the keys.

use std::collections::BTreeMap;

/// The half of the key space that counts as "before": keys in the lower half
/// of the range are older than keys in the upper half.
const HALF: u64 = u64::MAX >> 1;

/// `ModMapOldest`: the key of the oldest entry, or `None` when the map is
/// empty. When the first key is in the lower half of the range, the entry that
/// follows the upper half is the oldest.
pub fn mod_map_oldest<V>(map: &BTreeMap<u64, V>) -> Option<u64> {
    let mut ret = *map.keys().next()?;
    if ret < HALF {
        // The keys wrap, so the oldest entry is the first one past
        // `HALF * 3`. The C++ unsigned multiplication wraps around.
        let boundary = HALF.wrapping_mul(3);
        if let Some((&key, _)) = map
            .range((
                std::ops::Bound::Excluded(boundary),
                std::ops::Bound::Unbounded,
            ))
            .next()
        {
            ret = key;
        }
    }
    Some(ret)
}

/// `ModMapPrevious`: the key of the entry before `i`, or `None` when there is
/// none. The entry before the first one is the last one, which counts as
/// before it only when the difference of the keys is in the lower half.
///
/// # Panics
///
/// Panics when the map is empty, as the C++ `DCHECK` checks.
pub fn mod_map_previous<V>(map: &BTreeMap<u64, V>, i: u64) -> Option<u64> {
    assert!(!map.is_empty());
    let ret = match map.range(..i).next_back() {
        Some((&key, _)) => key,
        // `i` is the first entry, so the previous one is the last entry.
        None => match map.keys().next_back() {
            Some(&key) => key,
            None => return None,
        },
    };
    if i == ret {
        return None;
    }
    if i.wrapping_sub(ret) > HALF {
        return None;
    }
    Some(ret)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oldest_of_an_empty_map_is_none() {
        let map: BTreeMap<u64, ()> = BTreeMap::new();
        assert_eq!(mod_map_oldest(&map), None);
    }

    #[test]
    fn oldest_is_the_first_key_when_it_is_in_the_upper_half() {
        let mut map = BTreeMap::new();
        map.insert(HALF + 1, ());
        map.insert(HALF + 5, ());
        assert_eq!(mod_map_oldest(&map), Some(HALF + 1));
    }

    #[test]
    fn oldest_wraps_to_the_first_key_after_the_boundary() {
        let boundary = HALF.wrapping_mul(3);
        let mut map = BTreeMap::new();
        map.insert(1, ());
        map.insert(2, ());
        map.insert(boundary + 1, ());
        // The small keys are newer than the key past the boundary.
        assert_eq!(mod_map_oldest(&map), Some(boundary + 1));
    }

    #[test]
    fn oldest_stays_the_first_key_when_nothing_is_past_the_boundary() {
        let mut map = BTreeMap::new();
        map.insert(1, ());
        map.insert(2, ());
        assert_eq!(mod_map_oldest(&map), Some(1));
    }

    #[test]
    fn previous_of_the_first_entry_is_the_last_one_when_close() {
        let mut map = BTreeMap::new();
        map.insert(10, ());
        map.insert(20, ());
        // The last entry is 20, and 10 - 20 wraps to a large value, so the
        // previous entry of 10 is not 20.
        assert_eq!(mod_map_previous(&map, 10), None);
        // The previous entry of 20 is 10.
        assert_eq!(mod_map_previous(&map, 20), Some(10));
    }

    #[test]
    fn previous_of_a_single_entry_is_none() {
        let mut map = BTreeMap::new();
        map.insert(7, ());
        assert_eq!(mod_map_previous(&map, 7), None);
    }

    #[test]
    fn previous_of_a_later_entry_wraps_to_the_last_one() {
        let mut map = BTreeMap::new();
        map.insert(5, ());
        map.insert(9, ());
        // The entry before 5 is the last entry, 9, and the difference 5 - 9
        // wraps to a value in the upper half, so it is not accepted.
        assert_eq!(mod_map_previous(&map, 5), None);
        assert_eq!(mod_map_previous(&map, 9), Some(5));
    }
}
