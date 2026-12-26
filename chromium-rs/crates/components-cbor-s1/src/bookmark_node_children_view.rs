// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/bookmark_node_children_view.h`: a
//! read-only, random-access view over the children of a bookmark node.
//!
//! The C++ `BookmarkNode` is not in this crate, so the view is generic over
//! the node type `N`. Its children are `Box<N>`, as the C++ children are
//! `std::unique_ptr<BookmarkNode>`. Only shared references are given out, so
//! a reader cannot reach the nodes mutably.
//!
//! The view borrows the children, so the borrow checker ends it when the
//! children change. The C++ comment says the same.

use std::cmp::Ordering;
use std::ops::{Add, AddAssign, Sub, SubAssign};

/// `BookmarkNodeChildrenView::Iterator`: a position in the children, within
/// the range `position..end`. It yields `&N`.
///
/// At the end, [`Iter::get`] returns `None`.
#[derive(Debug)]
pub struct Iter<'a, N> {
    children: &'a [Box<N>],
    position: usize,
    end: usize,
}

// Manual impls: the iterator holds only shared references, so it does not need
// `N: Clone` or `N: PartialEq`, which the derives would require.
impl<N> Clone for Iter<'_, N> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<N> Copy for Iter<'_, N> {}

impl<N> PartialEq for Iter<'_, N> {
    fn eq(&self, other: &Self) -> bool {
        self.position == other.position
    }
}

impl<N> Eq for Iter<'_, N> {}

impl<N> PartialOrd for Iter<'_, N> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<N> Ord for Iter<'_, N> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.position.cmp(&other.position)
    }
}

impl<'a, N> Iter<'a, N> {
    /// `operator*`: the node at the position, or `None` at the end.
    pub fn get(&self) -> Option<&'a N> {
        if self.position < self.end {
            self.children.get(self.position).map(Box::as_ref)
        } else {
            None
        }
    }

    /// `operator[](n)`: the node `n` positions away, or `None` if that is
    /// outside the range.
    pub fn offset(&self, n: isize) -> Option<&'a N> {
        let position = self.position.checked_add_signed(n)?;
        if position < self.end {
            self.children.get(position).map(Box::as_ref)
        } else {
            None
        }
    }
}

impl<'a, N> Iterator for Iter<'a, N> {
    type Item = &'a N;

    fn next(&mut self) -> Option<&'a N> {
        let item = self.get();
        if item.is_some() {
            self.position += 1;
        }
        item
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.end.saturating_sub(self.position);
        (remaining, Some(remaining))
    }
}

impl<N> ExactSizeIterator for Iter<'_, N> {}

impl<'a, N> DoubleEndedIterator for Iter<'a, N> {
    fn next_back(&mut self) -> Option<&'a N> {
        if self.position >= self.end {
            return None;
        }
        self.end -= 1;
        self.children.get(self.end).map(Box::as_ref)
    }
}

impl<N> Add<isize> for Iter<'_, N> {
    type Output = Self;

    /// `operator+(it, n)`.
    fn add(mut self, n: isize) -> Self {
        self += n;
        self
    }
}

impl<N> AddAssign<isize> for Iter<'_, N> {
    /// `operator+=`. A position before the start stays where it was.
    fn add_assign(&mut self, n: isize) {
        if let Some(position) = self.position.checked_add_signed(n) {
            self.position = position;
        }
    }
}

impl<N> Sub<isize> for Iter<'_, N> {
    type Output = Self;

    /// `operator-(it, n)`.
    fn sub(mut self, n: isize) -> Self {
        self -= n;
        self
    }
}

impl<N> SubAssign<isize> for Iter<'_, N> {
    /// `operator-=`.
    fn sub_assign(&mut self, n: isize) {
        if let Some(position) = self.position.checked_add_signed(n.wrapping_neg()) {
            self.position = position;
        }
    }
}

impl<N> Sub for Iter<'_, N> {
    type Output = isize;

    /// `operator-(lhs, rhs)`: the distance between two positions.
    fn sub(self, rhs: Self) -> isize {
        // Positions are below `isize::MAX` for any slice, so the conversions
        // succeed.
        let lhs = isize::try_from(self.position).unwrap_or(isize::MAX);
        let rhs = isize::try_from(rhs.position).unwrap_or(isize::MAX);
        lhs - rhs
    }
}

/// `BookmarkNodeChildrenView`.
#[derive(Debug)]
pub struct BookmarkNodeChildrenView<'a, N> {
    children: &'a [Box<N>],
}

impl<N> Clone for BookmarkNodeChildrenView<'_, N> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<N> Copy for BookmarkNodeChildrenView<'_, N> {}

impl<N> Default for BookmarkNodeChildrenView<'_, N> {
    /// The empty view.
    fn default() -> Self {
        Self { children: &[] }
    }
}

impl<'a, N> BookmarkNodeChildrenView<'a, N> {
    /// Takes a view of `children`, the children of a node.
    pub fn new(children: &'a [Box<N>]) -> Self {
        Self { children }
    }

    /// `begin`: the first child.
    pub fn begin(&self) -> Iter<'a, N> {
        Iter {
            children: self.children,
            position: 0,
            end: self.children.len(),
        }
    }

    /// `end`: one past the last child.
    pub fn end(&self) -> Iter<'a, N> {
        Iter {
            children: self.children,
            position: self.children.len(),
            end: self.children.len(),
        }
    }

    /// `cbegin`.
    pub fn cbegin(&self) -> Iter<'a, N> {
        self.begin()
    }

    /// `cend`.
    pub fn cend(&self) -> Iter<'a, N> {
        self.end()
    }

    /// `rbegin`: the children from the last to the first, as a reverse
    /// iterator.
    pub fn rbegin(&self) -> std::iter::Rev<Iter<'a, N>> {
        self.begin().rev()
    }

    /// `rend`: the reverse end, which yields nothing.
    pub fn rend(&self) -> std::iter::Rev<Iter<'a, N>> {
        Iter {
            children: self.children,
            position: 0,
            end: 0,
        }
        .rev()
    }

    /// `crbegin`.
    pub fn crbegin(&self) -> std::iter::Rev<Iter<'a, N>> {
        self.rbegin()
    }

    /// `crend`.
    pub fn crend(&self) -> std::iter::Rev<Iter<'a, N>> {
        self.rend()
    }

    /// `empty`.
    pub fn empty(&self) -> bool {
        self.children.is_empty()
    }

    /// `size`.
    pub fn size(&self) -> usize {
        self.children.len()
    }

    /// `operator[]`.
    ///
    /// # Panics
    ///
    /// If `index` is not less than [`BookmarkNodeChildrenView::size`].
    pub fn get_index(&self, index: usize) -> &'a N {
        match self.children.get(index) {
            Some(child) => child.as_ref(),
            None => panic!("index {index} out of range"),
        }
    }

    /// `at`: the same as `operator[]`.
    ///
    /// # Panics
    ///
    /// If `index` is not less than the size.
    pub fn at(&self, index: usize) -> &'a N {
        self.get_index(index)
    }

    /// `front`.
    ///
    /// # Panics
    ///
    /// If the view is empty.
    pub fn front(&self) -> &'a N {
        assert!(!self.empty(), "front of an empty view");
        self.get_index(0)
    }

    /// `back`.
    ///
    /// # Panics
    ///
    /// If the view is empty.
    pub fn back(&self) -> &'a N {
        assert!(!self.empty(), "back of an empty view");
        self.get_index(self.size() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_view() {
        let view: BookmarkNodeChildrenView<'_, u32> = BookmarkNodeChildrenView::default();
        assert!(view.empty());
        assert_eq!(view.size(), 0);
        assert!(view.begin() == view.end());
        assert_eq!(view.begin().next(), None);
    }

    #[test]
    fn iterates_in_order_and_in_reverse() {
        let children: Vec<Box<u32>> = vec![Box::new(1), Box::new(2), Box::new(3)];
        let view = BookmarkNodeChildrenView::new(&children);
        let forward: Vec<u32> = view.begin().copied().collect();
        assert_eq!(forward, vec![1, 2, 3]);
        let backward: Vec<u32> = view.rbegin().copied().collect();
        assert_eq!(backward, vec![3, 2, 1]);
        assert_eq!(view.front(), &1);
        assert_eq!(view.back(), &3);
        assert_eq!(view.at(1), &2);
        assert_eq!(view.end() - view.begin(), 3);
        assert_eq!((view.begin() + 2).get(), Some(&3));
        assert_eq!(view.begin().offset(1), Some(&2));
        assert_eq!((view.end() - 1).get(), Some(&3));
    }

    #[test]
    fn rend_yields_nothing() {
        let children: Vec<Box<u32>> = vec![Box::new(1)];
        let view = BookmarkNodeChildrenView::new(&children);
        assert_eq!(view.rend().count(), 0);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn index_past_the_end_panics() {
        let children: Vec<Box<u32>> = vec![Box::new(1)];
        let view = BookmarkNodeChildrenView::new(&children);
        let _ = view.get_index(1);
    }
}
