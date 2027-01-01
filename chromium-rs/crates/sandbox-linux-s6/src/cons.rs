// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/bpf_dsl/cons.h`.
//!
//! Immutable cons lists. A list is a shared, possibly empty pointer to a
//! cell. Several lists can share a common tail.

use std::ptr;
use std::sync::Arc;

/// A possibly empty pointer to a cons cell. `None` is the empty list (nil).
pub type List<T> = Option<Arc<Cell<T>>>;

/// Returns the empty list, `cons::List<Foo>()` in C++.
pub fn nil<T>() -> List<T> {
    None
}

/// Prepends `head` to `tail`, `Cons(head, tail)` in C++.
pub fn cons<T>(head: T, tail: List<T>) -> List<T> {
    Some(Arc::new(Cell::new(head, tail)))
}

/// One cell of a cons list: a head value and a (possibly empty) tail.
#[derive(Debug)]
pub struct Cell<T> {
    head: T,
    tail: List<T>,
}

impl<T> Cell<T> {
    /// Creates a cell from a head and a tail.
    pub fn new(head: T, tail: List<T>) -> Self {
        Self { head, tail }
    }

    /// Returns this cell's head element.
    pub fn head(&self) -> &T {
        &self.head
    }

    /// Returns this cell's tail element.
    pub fn tail(&self) -> &List<T> {
        &self.tail
    }
}

/// Returns an iterator at the first element of `list`.
pub fn begin<T>(list: &List<T>) -> ListIterator<'_, T> {
    ListIterator::new(list)
}

/// Returns an iterator at the past-the-end position of a list (nil).
pub fn end<T>(_list: &List<T>) -> ListIterator<'_, T> {
    ListIterator::end()
}

/// A forward iterator over a cons list. It borrows the list it walks.
#[derive(Debug)]
pub struct ListIterator<'a, T> {
    cell: Option<&'a Cell<T>>,
}

impl<'a, T> ListIterator<'a, T> {
    /// Creates an iterator that points at the first element of `list`.
    pub fn new(list: &'a List<T>) -> Self {
        Self {
            cell: list.as_deref(),
        }
    }

    /// Creates the past-the-end iterator.
    pub fn end() -> Self {
        Self { cell: None }
    }

    /// Returns the element this iterator points at, or `None` at the end.
    ///
    /// The C++ `operator*` on the past-the-end iterator is not defined; here
    /// it returns `None`.
    pub fn get(&self) -> Option<&'a T> {
        self.cell.map(Cell::head)
    }

    /// Moves to the next element, `operator++` in C++. Moving past the end
    /// keeps the iterator at the end.
    pub fn advance(&mut self) {
        self.cell = self.cell.and_then(|cell| cell.tail().as_deref());
    }
}

impl<T> Clone for ListIterator<'_, T> {
    fn clone(&self) -> Self {
        Self { cell: self.cell }
    }
}

impl<T> PartialEq for ListIterator<'_, T> {
    /// Two iterators are equal when they point at the same cell, as C++
    /// compares the shared pointers.
    fn eq(&self, other: &Self) -> bool {
        match (self.cell, other.cell) {
            (None, None) => true,
            (Some(a), Some(b)) => ptr::eq(a, b),
            _ => false,
        }
    }
}

impl<'a, T> Iterator for ListIterator<'a, T> {
    type Item = &'a T;

    /// Returns the current element and moves past it, as a range-based for
    /// loop does over the C++ iterator.
    fn next(&mut self) -> Option<&'a T> {
        let head = self.get()?;
        self.advance();
        Some(head)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn join(char_list: &List<char>) -> String {
        let mut res = String::new();
        for ch in begin(char_list) {
            res.push(*ch);
        }
        res
    }

    #[test]
    fn basic() {
        let ba = cons('b', cons('a', nil()));
        assert_eq!("ba", join(&ba));

        let cba = cons('c', ba.clone());
        let dba = cons('d', ba.clone());
        assert_eq!("cba", join(&cba));
        assert_eq!("dba", join(&dba));
    }

    #[test]
    fn iterator_reaches_end_and_stays_there() {
        let list = cons(1u32, cons(2, nil()));
        let mut it = begin(&list);
        assert_eq!(it.get(), Some(&1));
        it.advance();
        assert_eq!(it.get(), Some(&2));
        it.advance();
        assert!(it == end(&list));
        assert_eq!(it.get(), None);
        it.advance();
        assert!(it == end(&list));
    }

    #[test]
    fn empty_list_begins_at_end() {
        let list: List<u8> = nil();
        assert!(begin(&list) == end(&list));
    }

    #[test]
    fn shared_tail_keeps_its_own_elements() {
        let tail = cons(7u8, nil());
        let a = cons(1u8, tail.clone());
        let b = cons(2u8, tail.clone());
        let a_items: Vec<u8> = begin(&a).copied().collect();
        let b_items: Vec<u8> = begin(&b).copied().collect();
        assert_eq!(a_items, vec![1, 7]);
        assert_eq!(b_items, vec![2, 7]);
    }
}
