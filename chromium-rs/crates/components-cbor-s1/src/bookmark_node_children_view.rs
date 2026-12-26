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
//!
//! Differences from the C++:
//! - `rbegin()` is `begin().rev()`, so it yields all the children from the last
//!   to the first. `rend()` is an empty reverse iterator, not a position of
//!   the range. Reverse iterators have no `==` in Rust, so the C++ comparisons
//!   of `rbegin()` with `rend()` are not ported as comparisons.
//! - `Iter::offset` returns `None` outside the range, where C++ `operator[]`
//!   on an iterator has no check. A `+=` or `-=` that would move the position
//!   before the first child leaves the position unchanged.
//! - The `CHECK` of `operator[]`, `front()` and `back()` is a panic.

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

impl<N> Default for Iter<'_, N> {
    /// `Iterator()`: an iterator over no children.
    fn default() -> Self {
        Self {
            children: &[],
            position: 0,
            end: 0,
        }
    }
}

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

impl<'a, N> Add<Iter<'a, N>> for isize {
    type Output = Iter<'a, N>;

    /// `operator+(n, it)`.
    fn add(self, it: Iter<'a, N>) -> Iter<'a, N> {
        it + self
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

    /// A stand-in for `BookmarkNode`: the view is generic over the node type,
    /// and the tests only need an id to tell the nodes apart. The C++ tests
    /// compare node pointers; these compare the ids of the same nodes.
    #[derive(Debug, PartialEq)]
    struct TestNode {
        id: i64,
    }

    fn node(id: i64) -> Box<TestNode> {
        Box::new(TestNode { id })
    }

    fn ids<'a, I: Iterator<Item = &'a TestNode>>(nodes: I) -> Vec<i64> {
        nodes.map(|node| node.id).collect()
    }

    fn panics<R>(f: impl FnOnce() -> R) -> bool {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err()
    }

    fn is_copy<T: Copy>() {}

    // `BookmarkNodeChildrenViewTest.DefaultConstructed`.
    #[test]
    fn default_constructed() {
        is_copy::<BookmarkNodeChildrenView<'_, TestNode>>();
        is_copy::<Iter<'_, TestNode>>();

        let view: BookmarkNodeChildrenView<'_, TestNode> = BookmarkNodeChildrenView::default();
        assert!(view.empty());
        assert_eq!(0, view.size());
        assert!(view.begin() == view.end());
        assert!(view.cbegin() == view.cend());
        assert_eq!(0, view.rbegin().count());
        assert_eq!(0, view.rend().count());
        assert_eq!(0, view.crbegin().count());
        assert_eq!(0, view.crend().count());
        assert_eq!(0, view.begin().count());

        let default_it1: Iter<'_, TestNode> = Iter::default();
        let default_it2: Iter<'_, TestNode> = Iter::default();
        assert!(default_it1 == default_it2);
        assert_eq!(0, default_it1 - default_it2);
    }

    // `BookmarkNodeChildrenViewTest.EmptyNode`.
    #[test]
    fn empty_node() {
        let children: Vec<Box<TestNode>> = Vec::new();

        let view = BookmarkNodeChildrenView::new(&children);
        assert!(view.empty());
        assert_eq!(0, view.size());
        assert!(view.begin() == view.end());
        assert_eq!(0, view.begin().count());
    }

    // `BookmarkNodeChildrenViewTest.ElementAccessAndConstness`.
    #[test]
    fn element_access_and_constness() {
        let children = vec![node(1), node(2), node(3)];

        let view = BookmarkNodeChildrenView::new(&children);
        let _: &TestNode = view.get_index(0);
        let _: &TestNode = view.at(0);
        let _: &TestNode = view.front();
        let _: &TestNode = view.back();
        let _: Option<&TestNode> = view.begin().get();

        assert!(!view.empty());
        assert_eq!(3, view.size());
        assert_eq!(1, view.front().id);
        assert_eq!(3, view.back().id);
        assert_eq!(1, view.get_index(0).id);
        assert_eq!(2, view.get_index(1).id);
        assert_eq!(3, view.get_index(2).id);
        assert_eq!(1, view.at(0).id);
        assert_eq!(2, view.at(1).id);
        assert_eq!(3, view.at(2).id);
    }

    // `BookmarkNodeChildrenViewTest.ForwardAndReverseIteration`.
    #[test]
    fn forward_and_reverse_iteration() {
        let children = vec![node(1), node(2), node(3)];

        let view = BookmarkNodeChildrenView::new(&children);
        assert_eq!(vec![1, 2, 3], ids(view.begin()));

        assert!(view.begin() == view.cbegin());
        assert!(view.end() == view.cend());
        // Reverse iterators have no `==` here, so the sequences they give are
        // compared instead.
        assert_eq!(ids(view.rbegin()), ids(view.crbegin()));
        assert_eq!(ids(view.rend()), ids(view.crend()));

        let reversed = ids(view.rbegin());
        assert_eq!(vec![3, 2, 1], reversed);
    }

    // `BookmarkNodeChildrenViewTest.RandomAccessIteratorOperations`.
    #[test]
    fn random_access_iterator_operations() {
        let children = vec![node(1), node(2), node(3)];

        let view = BookmarkNodeChildrenView::new(&children);
        let copy_view = view;
        // `Copy` makes the assignment a copy of the view.
        let assigned_view = view;
        assert!(copy_view.begin() == assigned_view.begin());
        assert!(copy_view.end() == assigned_view.end());

        let mut it = view.begin();
        assert_eq!(1, it.get().expect("first").id);
        assert_eq!(1, it.offset(0).expect("first").id);
        assert_eq!(2, it.offset(1).expect("second").id);
        assert_eq!(3, it.offset(2).expect("third").id);

        // Pre- and post-increment / decrement. `it++` returns the old position.
        let prev = it;
        it.next();
        assert_eq!(1, prev.get().expect("prev").id);
        assert_eq!(2, it.get().expect("it").id);
        it.next();
        assert_eq!(3, it.get().expect("++it").id);
        let after = it;
        it -= 1;
        assert_eq!(3, after.get().expect("after").id);
        assert_eq!(2, it.get().expect("it").id);
        it -= 1;
        assert_eq!(1, it.get().expect("--it").id);

        // Arithmetic and relational operators.
        assert_eq!(3, (it + 2).get().expect("it + 2").id);
        assert_eq!(3, (2 + it).get().expect("2 + it").id);
        it += 2;
        assert_eq!(3, it.get().expect("it").id);
        assert_eq!(2, (it - 1).get().expect("it - 1").id);
        it -= 1;
        assert_eq!(2, it.get().expect("it").id);

        assert_eq!(3, view.end() - view.begin());
        assert_eq!(-3, view.begin() - view.end());
        assert!(view.begin() < it);
        assert!(view.begin() <= view.begin());
        assert!(view.end() > it);
        assert!(view.end() >= view.end());
        assert!(view.begin() != view.end());
    }

    // `BookmarkNodeChildrenViewTest.RangesAndBorrowedRange`.
    #[test]
    fn ranges_and_borrowed_range() {
        let children = vec![node(1), node(2), node(3)];

        // The iterator borrows the children, not the view, so it stays valid
        // after the view it came from is gone. This is the borrowed range.
        let view_iterator_outlives_view = {
            let view = BookmarkNodeChildrenView::new(&children);
            view.begin()
        };
        assert_eq!(1, view_iterator_outlives_view.get().expect("first").id);

        // `std::ranges::find` over a temporary view: the iterator found is
        // usable after the view is gone.
        let view = BookmarkNodeChildrenView::new(&children);
        let mut found = view.begin();
        while found.get().is_some_and(|child| child.id != 2) {
            found.next();
        }
        assert!(found != view.end());
        assert_eq!(2, found.get().expect("found").id);
        assert_eq!(1, found - view.begin());

        assert_eq!(vec![3, 2, 1], ids(view.rbegin()));
    }

    // `BookmarkNodeChildrenViewTest.OutOfBoundsCheckDeath`.
    #[test]
    fn out_of_bounds_check_death() {
        let empty_children: Vec<Box<TestNode>> = Vec::new();
        let empty_view = BookmarkNodeChildrenView::new(&empty_children);
        assert!(panics(|| empty_view.front()));
        assert!(panics(|| empty_view.back()));
        assert!(panics(|| empty_view.get_index(0)));
        assert!(panics(|| empty_view.at(0)));

        let children = vec![node(1)];
        let view = BookmarkNodeChildrenView::new(&children);
        assert!(panics(|| view.get_index(1)));
        assert!(panics(|| view.at(1)));
    }
}
