// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/insertion_ordered_set.h`.

use std::collections::BTreeSet;

/// Keeps a set of unique elements, while preserving the insertion order.
/// [`InsertionOrderedSet::vector`] gives the elements in that order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertionOrderedSet<T: Ord + Clone> {
    set: BTreeSet<T>,
    vector: Vec<T>,
}

impl<T: Ord + Clone> InsertionOrderedSet<T> {
    /// Creates an empty set.
    pub fn new() -> Self {
        Self {
            set: BTreeSet::new(),
            vector: Vec::new(),
        }
    }

    /// `insert`: adds `elem` if it is not already in the set.
    pub fn insert(&mut self, elem: &T) {
        if self.set.insert(elem.clone()) {
            // The element was not already in the container.
            self.vector.push(elem.clone());
        }
    }

    /// `clear`.
    pub fn clear(&mut self) {
        self.set.clear();
        self.vector.clear();
    }

    /// `empty`.
    pub fn is_empty(&self) -> bool {
        self.vector.is_empty()
    }

    /// `size`.
    pub fn len(&self) -> usize {
        self.vector.len()
    }

    /// `vector()`: the elements in insertion order.
    pub fn vector(&self) -> &[T] {
        &self.vector
    }

    /// `set()`: the elements, sorted.
    pub fn set(&self) -> &BTreeSet<T> {
        &self.set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_one_element() {
        let mut set = InsertionOrderedSet::new();
        set.insert(&1);
        assert_eq!(1, set.set().len());
        assert_eq!(1, set.vector().len());
        assert!(set.set().contains(&1));
        assert_eq!(1, set.vector()[0]);
    }

    #[test]
    fn insert_two_distinct_elements() {
        let mut set = InsertionOrderedSet::new();
        set.insert(&1);
        set.insert(&2);
        assert_eq!(2, set.set().len());
        assert_eq!(2, set.vector().len());
        assert!(set.set().contains(&1));
        assert!(set.set().contains(&2));
        assert_eq!(&[1, 2], set.vector());
    }

    #[test]
    fn insert_two_identical_elements() {
        let mut set = InsertionOrderedSet::new();
        set.insert(&1);
        set.insert(&1);
        assert_eq!(1, set.set().len());
        assert_eq!(1, set.vector().len());
        assert!(set.set().contains(&1));
        assert_eq!(1, set.vector()[0]);
    }

    #[test]
    fn empty() {
        let mut set = InsertionOrderedSet::new();
        assert!(set.is_empty());
        set.insert(&1);
        assert!(!set.is_empty());
    }

    #[test]
    fn clear() {
        let mut set = InsertionOrderedSet::new();
        set.insert(&1);
        assert!(!set.is_empty());
        set.clear();
        assert!(set.is_empty());
    }
}
