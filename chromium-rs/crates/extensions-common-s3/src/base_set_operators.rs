// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/common/permissions/base_set_operators.h`.
//!
//! The C++ class is a template over the derived set type `T`, which holds
//! the elements by their IDs. Here the set is [`BaseSetOperators`] over the
//! element type, and the element type implements [`SetElement`] in place of
//! the `BaseSetOperatorsTraits` specialisation. The derived set type is not
//! needed, because `Clone()` and the operations return a `BaseSetOperators`.

use std::collections::BTreeMap;
use std::iter::Peekable;

/// What the C++ element type provides: its ID, a copy, and the operations on
/// two elements with the same ID.
pub trait SetElement: Sized {
    /// `ElementIDType`: the identifier of an element, which orders the set.
    type Id: Ord + Copy;

    /// `id()`.
    fn id(&self) -> Self::Id;

    /// `Clone()`.
    fn clone_element(&self) -> Box<Self>;

    /// `Equal(other)`: true if the two elements with the same ID are equal.
    fn equal(&self, other: &Self) -> bool;

    /// `Contains(other)`: true if this element covers `other`.
    fn contains(&self, other: &Self) -> bool;

    /// `Diff(other)`: the part of this element that `other` does not have, or
    /// `None` if nothing is left.
    fn diff(&self, other: &Self) -> Option<Box<Self>>;

    /// `Intersect(other)`: the part of both elements, or `None`.
    fn intersect(&self, other: &Self) -> Option<Box<Self>>;

    /// `Union(other)`: the elements combined.
    fn union(&self, other: &Self) -> Box<Self>;
}

/// `BaseSetOperators<T>`: a set of elements by their IDs, with the set
/// operations that the permission sets share.
#[derive(Debug)]
pub struct BaseSetOperators<E: SetElement> {
    map: BTreeMap<E::Id, Box<E>>,
}

impl<E: SetElement> Default for BaseSetOperators<E> {
    fn default() -> Self {
        Self {
            map: BTreeMap::new(),
        }
    }
}

impl<E: SetElement> PartialEq for BaseSetOperators<E> {
    /// `operator==`.
    fn eq(&self, other: &Self) -> bool {
        self.equal(other)
    }
}

impl<E: SetElement> Eq for BaseSetOperators<E> {}

impl<E: SetElement> BaseSetOperators<E> {
    /// `BaseSetOperators()`: an empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// `begin()` and `end()`: the elements in order of their IDs.
    pub fn iter(&self) -> impl Iterator<Item = &E> + '_ {
        self.map.values().map(Box::as_ref)
    }

    /// `find(id)`: the element with this ID.
    pub fn find(&self, id: E::Id) -> Option<&E> {
        self.map.get(&id).map(Box::as_ref)
    }

    /// `count(id)`: 1 if the set has this ID, else 0.
    pub fn count(&self, id: E::Id) -> usize {
        usize::from(self.map.contains_key(&id))
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// `erase(id)`: removes the element with this ID, and returns how many were
    /// removed.
    pub fn erase(&mut self, id: E::Id) -> usize {
        usize::from(self.map.remove(&id).is_some())
    }

    /// `insert(item)`: adds the element. An element with the same ID is
    /// replaced.
    pub fn insert(&mut self, item: Box<E>) {
        let id = item.id();
        self.map.insert(id, item);
    }

    /// `size()`.
    pub fn size(&self) -> usize {
        self.map.len()
    }

    /// `map()`: the elements by their IDs.
    pub fn map(&self) -> &BTreeMap<E::Id, Box<E>> {
        &self.map
    }

    /// `clear()`.
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// `Clone()`: a deep copy, so that no element is shared.
    pub fn clone_set(&self) -> Self {
        let mut result = Self::new();
        for item in self.iter() {
            result.insert(item.clone_element());
        }
        result
    }

    /// `Equal(rhs)`: the same IDs, with equal elements in the same order.
    pub fn equal(&self, rhs: &Self) -> bool {
        let mut it = self.iter().peekable();
        let mut rhs_it = rhs.iter().peekable();
        while let (Some(item), Some(rhs_item)) = (it.peek().copied(), rhs_it.peek().copied()) {
            if item.id() != rhs_item.id() || !item.equal(rhs_item) {
                return false;
            }
            it.next();
            rhs_it.next();
        }
        it.peek().is_none() && rhs_it.peek().is_none()
    }

    /// `Contains(rhs)`: every element of `rhs` is covered by an element of
    /// this set.
    pub fn contains(&self, rhs: &Self) -> bool {
        let mut it1 = self.iter().peekable();
        let mut it2 = rhs.iter().peekable();
        while let (Some(item1), Some(item2)) = (it1.peek().copied(), it2.peek().copied()) {
            if item1.id() > item2.id() {
                return false;
            } else if item1.id() < item2.id() {
                it1.next();
            } else {
                if !item1.contains(item2) {
                    return false;
                }
                it1.next();
                it2.next();
            }
        }
        it2.peek().is_none()
    }

    /// `Difference(set1, set2, set3)`: `set3` gets the parts of `set1` that
    /// `set2` does not have. `set3` is cleared first.
    pub fn difference(set1: &Self, set2: &Self, set3: &mut Self) {
        set3.clear();
        let mut it1 = set1.iter().peekable();
        let mut it2 = set2.iter().peekable();
        while let (Some(item1), Some(item2)) = (it1.peek().copied(), it2.peek().copied()) {
            if item1.id() < item2.id() {
                set3.insert(item1.clone_element());
                it1.next();
            } else if item1.id() > item2.id() {
                it2.next();
            } else {
                if let Some(diff) = item1.diff(item2) {
                    set3.insert(diff);
                }
                it1.next();
                it2.next();
            }
        }
        for item in it1 {
            set3.insert(item.clone_element());
        }
    }

    /// `Intersection(set1, set2, set3)`: `set3` gets the parts that both sets
    /// have. `set3` is cleared first.
    pub fn intersection(set1: &Self, set2: &Self, set3: &mut Self) {
        set3.clear();
        let mut it1 = set1.iter().peekable();
        let mut it2 = set2.iter().peekable();
        while let (Some(item1), Some(item2)) = (it1.peek().copied(), it2.peek().copied()) {
            if item1.id() < item2.id() {
                it1.next();
            } else if item1.id() > item2.id() {
                it2.next();
            } else {
                if let Some(intersect) = item1.intersect(item2) {
                    set3.insert(intersect);
                }
                it1.next();
                it2.next();
            }
        }
    }

    /// `Union(set1, set2, set3)`: `set3` gets the elements of both sets.
    /// `set3` is cleared first.
    pub fn union(set1: &Self, set2: &Self, set3: &mut Self) {
        set3.clear();
        let mut it1: Peekable<_> = set1.iter().peekable();
        let mut it2: Peekable<_> = set2.iter().peekable();
        loop {
            match (it1.peek().copied(), it2.peek().copied()) {
                (None, _) => {
                    for item in it2 {
                        set3.insert(item.clone_element());
                    }
                    break;
                }
                (_, None) => {
                    for item in it1 {
                        set3.insert(item.clone_element());
                    }
                    break;
                }
                (Some(item1), Some(item2)) => {
                    if item1.id() < item2.id() {
                        set3.insert(item1.clone_element());
                        it1.next();
                    } else if item1.id() > item2.id() {
                        set3.insert(item2.clone_element());
                        it2.next();
                    } else {
                        set3.insert(item1.union(item2));
                        it1.next();
                        it2.next();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `TestPermission` of the C++ test.
    #[derive(Clone, Debug, PartialEq)]
    struct TestPermission {
        id: i32,
    }

    impl TestPermission {
        fn new(id: i32) -> Box<Self> {
            Box::new(Self { id })
        }
    }

    impl SetElement for TestPermission {
        type Id = i32;

        fn id(&self) -> i32 {
            self.id
        }

        fn clone_element(&self) -> Box<Self> {
            Self::new(self.id)
        }

        fn equal(&self, other: &Self) -> bool {
            self.id == other.id
        }

        fn contains(&self, other: &Self) -> bool {
            self.id == other.id
        }

        fn diff(&self, _other: &Self) -> Option<Box<Self>> {
            None
        }

        fn intersect(&self, _other: &Self) -> Option<Box<Self>> {
            Some(self.clone_element())
        }

        fn union(&self, _other: &Self) -> Box<Self> {
            self.clone_element()
        }
    }

    type TestPermissionSet = BaseSetOperators<TestPermission>;

    #[test]
    fn basic() {
        let mut set = TestPermissionSet::new();
        set.insert(TestPermission::new(1));
        set.insert(TestPermission::new(2));
        set.insert(TestPermission::new(2));
        assert_eq!(2, set.size());
        assert_eq!(1, set.count(1));
        assert_eq!(1, set.count(2));
        assert_eq!(0, set.count(3));
        set.erase(1);
        assert_eq!(1, set.size());
        assert_eq!(0, set.count(1));
        assert_eq!(1, set.count(2));
        set.insert(TestPermission::new(1));
        assert_eq!(2, set.size());
        set.clear();
        assert_eq!(0, set.size());
        assert!(set.is_empty());
    }

    #[test]
    fn copy_correctness() {
        let mut set1 = TestPermissionSet::new();
        set1.insert(TestPermission::new(1));
        set1.insert(TestPermission::new(2));
        let mut set2 = set1.clone_set();
        assert_eq!(set1, set2);
        assert_eq!(2, set2.size());
        assert_eq!(1, set2.count(1));
        assert_eq!(1, set2.count(2));
        assert_eq!(0, set2.count(3));
        set2.insert(TestPermission::new(3));
        assert_ne!(set1, set2);
        assert_eq!(3, set2.size());
        assert_eq!(1, set2.count(3));
        // Assigning clears the set, as the C++ regression test requires.
        set2 = set1.clone_set();
        assert_eq!(set1, set2);
        assert_eq!(2, set2.size());
        assert_eq!(1, set2.count(1));
        assert_eq!(1, set2.count(2));
        assert_eq!(0, set2.count(3));
    }

    // Validates that cloning the set (through various methods) does not re-use
    // the underlying items, so it is a "deep" copy.
    #[test]
    fn cloning_does_not_reuse_items() {
        let mut set = TestPermissionSet::new();
        set.insert(TestPermission::new(1));
        set.insert(TestPermission::new(2));
        let validate = |set1: &TestPermissionSet, set2: &TestPermissionSet| {
            // The contents within the set should not have the same underlying
            // elements.
            for e1 in set1.iter() {
                for e2 in set2.iter() {
                    assert!(!std::ptr::eq(e1, e2), "element {} is shared", e1.id());
                }
            }
        };
        {
            let copy = set.clone_set();
            validate(&set, &copy);
        }
        {
            let copy = set.clone_set();
            validate(&set, &copy);
        }
    }

    #[test]
    fn difference_intersection_union() {
        let mut set1 = TestPermissionSet::new();
        set1.insert(TestPermission::new(1));
        set1.insert(TestPermission::new(2));
        let mut set2 = TestPermissionSet::new();
        set2.insert(TestPermission::new(2));
        set2.insert(TestPermission::new(3));

        let mut out = TestPermissionSet::new();
        TestPermissionSet::difference(&set1, &set2, &mut out);
        // The element with ID 2 is removed, since its diff is empty.
        assert_eq!(1, out.size());
        assert_eq!(1, out.count(1));

        TestPermissionSet::intersection(&set1, &set2, &mut out);
        assert_eq!(1, out.size());
        assert_eq!(1, out.count(2));

        TestPermissionSet::union(&set1, &set2, &mut out);
        assert_eq!(3, out.size());
        assert_eq!(1, out.count(1));
        assert_eq!(1, out.count(2));
        assert_eq!(1, out.count(3));
    }

    #[test]
    fn contains_and_equal() {
        let mut big = TestPermissionSet::new();
        big.insert(TestPermission::new(1));
        big.insert(TestPermission::new(2));
        big.insert(TestPermission::new(3));
        let mut small = TestPermissionSet::new();
        small.insert(TestPermission::new(2));
        assert!(big.contains(&small));
        assert!(!small.contains(&big));
        assert!(big.contains(&TestPermissionSet::new()));
        let mut missing = TestPermissionSet::new();
        missing.insert(TestPermission::new(4));
        assert!(!big.contains(&missing));
        assert!(!big.equal(&small));
        assert_eq!(Some(&TestPermission { id: 2 }), small.find(2));
        assert_eq!(None, small.find(1));
    }
}
