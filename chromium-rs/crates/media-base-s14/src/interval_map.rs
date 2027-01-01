// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/interval_map.h`.
//!
//! An `IntervalMap<K, V>` maps every key of `K` to a value of `V`. Ranges of
//! keys can be incremented or set in O(log N) plus the number of modified
//! intervals. Adjacent intervals with equal values are merged.

use std::collections::BTreeMap;
use std::ops::AddAssign;

/// The smallest and largest value of a key type, as `std::numeric_limits`
/// gives them.
pub trait NumericLimits: Copy {
    /// The smallest value of the type.
    const LOWEST: Self;
    /// The largest value of the type.
    const HIGHEST: Self;
}

macro_rules! impl_numeric_limits {
    ($($t:ty),*) => {
        $(
            impl NumericLimits for $t {
                const LOWEST: Self = <$t>::MIN;
                const HIGHEST: Self = <$t>::MAX;
            }
        )*
    };
}
impl_numeric_limits!(i8, i16, i32, i64, u8, u16, u32, u64, usize, isize);

/// Simple interval. Interval ends are always non-inclusive. `end <= begin` is
/// a valid but empty interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interval<T> {
    pub begin: T,
    pub end: T,
}

impl<T: Ord + Copy> Interval<T> {
    /// Creates an interval from `begin` and `end`.
    pub fn new(begin: T, end: T) -> Self {
        Self { begin, end }
    }

    /// May return empty intervals (begin >= end).
    pub fn intersect(&self, other: &Interval<T>) -> Interval<T> {
        Interval::new(self.begin.max(other.begin), self.end.min(other.end))
    }

    /// Returns true if `begin >= end`.
    pub fn empty(&self) -> bool {
        self.begin >= self.end
    }
}

/// The value of a key type that the `IntervalMap` stores for a key. The
/// default value is `ValueType()` of the C++ code.
pub trait IntervalValue: Copy + Default + PartialEq + AddAssign {}

impl<T: Copy + Default + PartialEq + AddAssign> IntervalValue for T {}

/// Iterator that points to an interval of an `IntervalMap` where all values
/// are the same. `increment` and `decrement` go to the next or previous
/// interval, which always has a value different from the current interval.
#[derive(Clone, Copy)]
pub struct IntervalMapConstIterator<'a, K, V> {
    map: &'a BTreeMap<K, V>,
    // The key that begins the current interval, or `None` for the end marker.
    key: Option<K>,
}

impl<K, V> PartialEq for IntervalMapConstIterator<'_, K, V>
where
    K: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl<'a, K, V> IntervalMapConstIterator<'a, K, V>
where
    K: Ord + Copy + NumericLimits,
    V: Copy,
{
    fn new(map: &'a BTreeMap<K, V>, key: Option<K>) -> Self {
        Self { map, key }
    }

    /// Returns the beginning of the current interval.
    ///
    /// # Panics
    ///
    /// Panics at the end marker, as the C++ CHECK does.
    pub fn interval_begin(&self) -> K {
        match self.key {
            Some(key) => key,
            None => panic!("IntervalMapConstIterator: interval_begin at end"),
        }
    }

    /// Returns the end of the current interval, non-inclusive.
    ///
    /// # Panics
    ///
    /// Panics at the end marker, as the C++ CHECK does.
    pub fn interval_end(&self) -> K {
        let begin = self.interval_begin();
        match self
            .map
            .range((std::ops::Bound::Excluded(begin), std::ops::Bound::Unbounded))
            .next()
        {
            Some((next, _)) => *next,
            None => K::HIGHEST,
        }
    }

    /// Returns the current interval.
    pub fn interval(&self) -> Interval<K> {
        Interval::new(self.interval_begin(), self.interval_end())
    }

    /// Returns the value associated with the current interval.
    ///
    /// # Panics
    ///
    /// Panics at the end marker, as the C++ CHECK does.
    pub fn value(&self) -> V {
        let begin = self.interval_begin();
        self.map
            .get(&begin)
            .copied()
            .unwrap_or_else(|| panic!("IntervalMapConstIterator: value at end"))
    }

    /// Returns the current interval and its value, as the C++ `operator*` does.
    pub fn item(&self) -> (Interval<K>, V) {
        (self.interval(), self.value())
    }

    /// Goes to the next interval (the C++ `operator++`).
    ///
    /// # Panics
    ///
    /// Panics if already at the end marker.
    pub fn increment(&mut self) {
        let begin = self.interval_begin();
        self.key = self
            .map
            .range((std::ops::Bound::Excluded(begin), std::ops::Bound::Unbounded))
            .next()
            .map(|(k, _)| *k);
    }

    /// Goes to the previous interval (the C++ `operator--`).
    ///
    /// # Panics
    ///
    /// Panics if already at the first interval.
    pub fn decrement(&mut self) {
        self.key = match self.key {
            None => self.map.keys().next_back().copied(),
            Some(key) => {
                let previous = self.map.range(..key).next_back().map(|(k, _)| *k);
                assert!(
                    previous.is_some(),
                    "IntervalMapConstIterator: decrement at begin"
                );
                previous
            }
        };
    }
}

/// Maps every key of `K` to a value of `V`. The default state maps every key
/// to `V::default()`.
#[derive(Debug, Clone)]
pub struct IntervalMap<K, V> {
    map: BTreeMap<K, V>,
}

impl<K, V> Default for IntervalMap<K, V>
where
    K: Ord + Copy + NumericLimits,
    V: IntervalValue,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> IntervalMap<K, V>
where
    K: Ord + Copy + NumericLimits,
    V: IntervalValue,
{
    /// Creates a map in which every value is `V::default()`.
    pub fn new() -> Self {
        let mut map = BTreeMap::new();
        // An explicit entry for the default interval simplifies the code.
        map.insert(K::LOWEST, V::default());
        Self { map }
    }

    /// Returns the underlying map. Private, as in the C++ code.
    fn map(&self) -> &BTreeMap<K, V> {
        &self.map
    }

    /// Returns the value at `k`. Defaults to `V::default()`.
    ///
    /// # Panics
    ///
    /// Panics if `k` is below the smallest key, as the C++ CHECK does.
    pub fn get(&self, k: K) -> V {
        self.find(k).value()
    }

    /// Increases `[from..to)` by `how_much`.
    pub fn increment_interval(&mut self, from: K, to: K, how_much: V) {
        if to <= from || how_much == V::default() {
            return;
        }
        self.make_entry(from);
        self.make_entry(to);
        for (_, value) in self.map.range_mut(from..to) {
            *value += how_much;
        }
        self.remove_duplicates(from);
        // The entry at `to` may have been removed above, so look it up again.
        self.remove_duplicates_at_or_after(to);
    }

    /// Sets `[from..to)` to `how_much`.
    pub fn set_interval(&mut self, from: K, to: K, how_much: V) {
        if to <= from {
            return;
        }
        self.make_entry(from);
        self.make_entry(to);
        if let Some(value) = self.map.get_mut(&from) {
            *value = how_much;
        }
        let inner: Vec<K> = self
            .map
            .range((
                std::ops::Bound::Excluded(from),
                std::ops::Bound::Excluded(to),
            ))
            .map(|(k, _)| *k)
            .collect();
        for key in inner {
            self.map.remove(&key);
        }
        self.remove_duplicates(from);
        self.remove_duplicates_at_or_after(to);
    }

    /// Returns an iterator to the first interval. There is always at least one
    /// interval.
    pub fn begin(&self) -> IntervalMapConstIterator<'_, K, V> {
        IntervalMapConstIterator::new(self.map(), self.map().keys().next().copied())
    }

    /// Returns the end marker iterator.
    pub fn end(&self) -> IntervalMapConstIterator<'_, K, V> {
        IntervalMapConstIterator::new(self.map(), None)
    }

    /// Returns an iterator over every interval and its value, in order.
    pub fn iter(&self) -> impl Iterator<Item = (Interval<K>, V)> + '_ {
        let mut it = Some(self.begin());
        let end = self.end();
        std::iter::from_fn(move || {
            let current = it?;
            if current == end {
                return None;
            }
            let item = current.item();
            let mut next = current;
            next.increment();
            it = Some(next);
            Some(item)
        })
    }

    /// Returns an iterator to the interval containing `k`. Always returns a
    /// valid iterator.
    ///
    /// # Panics
    ///
    /// Panics if `k` is below the smallest key, as the C++ CHECK does.
    pub fn find(&self, k: K) -> IntervalMapConstIterator<'_, K, V> {
        let key = self.map.range(..=k).next_back().map(|(key, _)| *key);
        assert!(
            key.is_some(),
            "IntervalMap::find: key below the smallest key"
        );
        IntervalMapConstIterator::new(self.map(), key)
    }

    /// Returns true if the map holds only the default interval.
    pub fn empty(&self) -> bool {
        self.map.len() == 1
    }

    /// Resets every value to `V::default()`.
    pub fn clear(&mut self) {
        self.map.clear();
        self.map.insert(K::LOWEST, V::default());
    }

    /// Makes an entry for `k`, or reuses the existing one. A new entry copies
    /// the value of the preceding entry, or is `V::default()` if there is none.
    /// Call `remove_duplicates` afterwards.
    fn make_entry(&mut self, k: K) {
        if self.map.contains_key(&k) {
            return;
        }
        let preceding = self.map.range(..k).next_back().map(|(_, v)| *v);
        self.map.insert(k, preceding.unwrap_or_default());
    }

    /// Removes the entry for `k` if it has the same value as its predecessor,
    /// and the entry after `k` if it has the same value as `k`.
    fn remove_duplicates(&mut self, key: K) {
        let Some(&value) = self.map.get(&key) else {
            return;
        };
        let mut first = key;
        let mut second = key;
        let previous = self.map.range(..key).next_back().map(|(k, v)| (*k, *v));
        if let Some((previous_key, previous_value)) = previous {
            if previous_value == value {
                self.map.remove(&key);
                first = previous_key;
                second = previous_key;
            }
        }
        let next = self
            .map
            .range((
                std::ops::Bound::Excluded(second),
                std::ops::Bound::Unbounded,
            ))
            .next()
            .map(|(k, v)| (*k, *v));
        if let Some((next_key, next_value)) = next {
            let first_value = self.map.get(&first).copied();
            if first_value == Some(next_value) {
                self.map.remove(&next_key);
            }
        }
    }

    /// Calls `remove_duplicates` for the first entry at or after `k`, if any.
    fn remove_duplicates_at_or_after(&mut self, k: K) {
        if let Some(key) = self.map.range(k..).next().map(|(key, _)| *key) {
            self.remove_duplicates(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Park-Miller generator of `media/base/test_random.h`.
    struct TestRandom {
        seed: i32,
    }

    impl TestRandom {
        const M: u64 = 2147483647;

        fn new(seed: u32) -> Self {
            let mut seed = (seed & 0x7fff_ffff) as i32;
            if seed == 0 || seed as u64 == Self::M {
                seed = 1;
            }
            Self { seed }
        }

        fn rand(&mut self) -> i32 {
            self.seed = ((self.seed as u64 * 16807) % Self::M) as i32;
            assert!(self.seed > 0);
            self.seed
        }
    }

    const TEST_SIZE: i32 = 16;

    struct SimpleIntervalMap {
        data: Vec<i32>,
    }

    impl SimpleIntervalMap {
        fn new() -> Self {
            Self {
                data: vec![0; TEST_SIZE as usize],
            }
        }

        fn increment_interval(&mut self, from: i32, to: i32, how_much: i32) {
            for i in from..to {
                self.data[i as usize] += how_much;
            }
        }

        fn set_interval(&mut self, from: i32, to: i32, how_much: i32) {
            for i in from..to {
                self.data[i as usize] = how_much;
            }
        }

        fn at(&self, index: i32) -> i32 {
            self.data[index as usize]
        }
    }

    struct Fixture {
        rnd: TestRandom,
        truth: SimpleIntervalMap,
        testee: IntervalMap<i32, i32>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                rnd: TestRandom::new(42),
                truth: SimpleIntervalMap::new(),
                testee: IntervalMap::new(),
            }
        }

        fn increment_interval(&mut self, from: i32, to: i32, how_much: i32) {
            self.truth.increment_interval(from, to, how_much);
            self.testee.increment_interval(from, to, how_much);
            let message = format!("After [{from} - {to}) += {how_much}");
            self.compare(&message);
        }

        fn set_interval(&mut self, from: i32, to: i32, how_much: i32) {
            self.truth.set_interval(from, to, how_much);
            self.testee.set_interval(from, to, how_much);
            let message = format!("After [{from} - {to}) += {how_much}");
            self.compare(&message);
        }

        fn compare(&self, message: &str) {
            for i in 0..TEST_SIZE {
                assert_eq!(self.truth.at(i), self.testee.get(i), " i = {i} {message}");
            }
            assert_eq!(self.testee.get(-1), 0, "{message}");
            assert_eq!(self.testee.get(TEST_SIZE), 0, "{message}");
            let mut prev = 0;
            let mut end_of_last_interval = 0;
            for (range, value) in self.testee.iter() {
                assert!(range.begin < range.end);
                if range.begin == i32::MIN {
                    assert_eq!(0, value);
                } else {
                    assert_eq!(end_of_last_interval, range.begin);
                    assert!(range.begin >= 0, "{message}");
                    assert!(range.begin <= TEST_SIZE, "{message}");
                    assert_ne!(value, prev, "{message}");
                }
                end_of_last_interval = range.end;
                prev = value;
            }
            assert_eq!(prev, 0, "{message}");
        }

        fn clear(&mut self) {
            for j in 0..TEST_SIZE {
                let current = self.truth.at(j);
                self.increment_interval(j, j + 1, -current);
            }
        }
    }

    #[test]
    fn simple_test() {
        let mut f = Fixture::new();
        f.increment_interval(3, 7, 4);
        assert_eq!(0, f.testee.get(0));
        assert_eq!(0, f.testee.get(2));
        assert_eq!(4, f.testee.get(3));
        assert_eq!(4, f.testee.get(5));
        assert_eq!(4, f.testee.get(6));
        assert_eq!(0, f.testee.get(7));
        f.increment_interval(3, 7, -4);
        assert!(f.testee.empty());
    }

    #[test]
    fn simple_increment_test() {
        let mut f = Fixture::new();
        f.increment_interval(3, 7, 1);
        f.increment_interval(6, 10, 2);
        assert_eq!(0, f.testee.get(2));
        assert_eq!(1, f.testee.get(3));
        assert_eq!(1, f.testee.get(5));
        assert_eq!(3, f.testee.get(6));
        assert_eq!(2, f.testee.get(7));
        assert_eq!(2, f.testee.get(9));
        assert_eq!(0, f.testee.get(10));
        f.set_interval(3, 12, 0);
        assert!(f.testee.empty());
    }

    #[test]
    fn increment_join_intervals_test() {
        let mut f = Fixture::new();
        f.increment_interval(3, 5, 1);
        f.increment_interval(7, 8, 1);
        f.increment_interval(9, 11, 1);
        f.increment_interval(5, 7, 1);
        f.increment_interval(8, 9, 1);
        let i = f.testee.find(5);
        assert_eq!(3, i.interval_begin());
        assert_eq!(11, i.interval_end());
        assert_eq!(1, i.value());
    }

    #[test]
    fn set_join_intervals_test() {
        let mut f = Fixture::new();
        f.set_interval(3, 5, 1);
        f.set_interval(7, 8, 1);
        f.set_interval(9, 11, 1);
        f.set_interval(5, 9, 1);
        let i = f.testee.find(5);
        assert_eq!(3, i.interval_begin());
        assert_eq!(11, i.interval_end());
        assert_eq!(1, i.value());
    }

    #[test]
    fn find_test() {
        let mut f = Fixture::new();
        f.increment_interval(5, 6, 1);
        f.increment_interval(1, 10, 2);
        let min_value = i32::MIN;
        let max_value = i32::MAX;
        let mut i = f.testee.find(0);
        assert_eq!(min_value, i.interval_begin());
        assert_eq!(1, i.interval_end());
        assert_eq!(0, i.value());
        i = f.testee.find(4);
        assert_eq!(1, i.interval_begin());
        assert_eq!(5, i.interval_end());
        assert_eq!(2, i.value());
        i = f.testee.find(5);
        assert_eq!(5, i.interval_begin());
        assert_eq!(6, i.interval_end());
        assert_eq!(3, i.value());
        i = f.testee.find(6);
        assert_eq!(6, i.interval_begin());
        assert_eq!(10, i.interval_end());
        assert_eq!(2, i.value());
        i = f.testee.find(9);
        assert_eq!(6, i.interval_begin());
        assert_eq!(10, i.interval_end());
        assert_eq!(2, i.value());
        i = f.testee.find(10);
        assert_eq!(10, i.interval_begin());
        assert_eq!(max_value, i.interval_end());
        assert_eq!(0, i.value());
    }

    #[test]
    fn min_max_int() {
        let min_value = i32::MIN;
        let max_value = i32::MAX;
        let mut testee: IntervalMap<i32, i32> = IntervalMap::new();
        testee.increment_interval(min_value, min_value + 1, 7);
        assert_eq!(7, testee.get(min_value));
        assert_eq!(0, testee.get(min_value + 1));
        let mut i = testee.find(0);
        assert_eq!(min_value + 1, i.interval_begin());
        assert_eq!(max_value, i.interval_end());
        assert_eq!(0, i.value());
        i.decrement();
        assert!(i == testee.find(min_value));
        assert_eq!(min_value, i.interval_begin());
        assert_eq!(min_value + 1, i.interval_end());
        assert_eq!(7, i.value());

        testee.clear();
        testee.increment_interval(max_value - 1, max_value, 7);
        assert_eq!(7, testee.get(max_value - 1));
        assert_eq!(0, testee.get(max_value - 2));
        i = testee.find(0);
        assert_eq!(min_value, i.interval_begin());
        assert_eq!(max_value - 1, i.interval_end());
        assert_eq!(0, i.value());
        i.increment();
        assert!(i == testee.find(max_value - 1));
        assert_eq!(max_value - 1, i.interval_begin());
        assert_eq!(max_value, i.interval_end());
        assert_eq!(7, i.value());

        testee.clear();
        testee.increment_interval(min_value, max_value, 17);
        assert_eq!(17, testee.get(min_value));
        assert_eq!(17, testee.get(0));
        assert_eq!(17, testee.get(max_value - 1));
        i = testee.find(0);
        assert_eq!(min_value, i.interval_begin());
        assert_eq!(max_value, i.interval_end());
        assert_eq!(17, i.value());
        assert!(i == testee.find(max_value - 1));
        assert!(i == testee.find(min_value));
    }

    #[test]
    fn random_increment_test() {
        let mut f = Fixture::new();
        for _ in 0..200 {
            f.clear();
            for _ in 0..200 {
                let begin = f.rnd.rand() % (TEST_SIZE - 1);
                let end = begin + 1 + f.rnd.rand() % (TEST_SIZE - begin - 1);
                let step = if f.rnd.rand() & 32 != 0 { 1 } else { -1 };
                f.increment_interval(begin, end, step);
            }
        }
    }

    #[test]
    fn random_set_test() {
        let mut f = Fixture::new();
        for _ in 0..200 {
            f.clear();
            for _ in 0..200 {
                let begin = f.rnd.rand() % (TEST_SIZE - 1);
                let end = begin + 1 + f.rnd.rand() % (TEST_SIZE - begin - 1);
                let value = f.rnd.rand() & 3;
                f.set_interval(begin, end, value);
            }
        }
    }
}
