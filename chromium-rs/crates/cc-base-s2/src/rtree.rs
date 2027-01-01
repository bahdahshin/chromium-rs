// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/rtree.h`. The C++ file is a template with no `.cc`.
//!
//! The nodes are kept in one `Vec`. A C++ `Node*` is an index into it. Leaf
//! entries (level 0) carry a payload; inner entries carry the index of their
//! child node. The trees built here have the same shape as in C++.

use std::collections::BTreeMap;

use ui_gfx_s2::geometry::rect::Rect;

const K_MIN_CHILDREN: usize = 6;
const K_MAX_CHILDREN: usize = 11;

/// `RTree<T>::Branch`. `subtree` is set for inner entries, `payload` for leaf
/// entries. The root is a branch with no payload.
#[derive(Clone, Debug)]
struct Branch<T> {
    subtree: Option<usize>,
    payload: Option<T>,
    bounds: Rect,
}

impl<T> Branch<T> {
    /// `Branch()`: no subtree, no payload, and empty bounds.
    fn empty() -> Self {
        Self {
            subtree: None,
            payload: None,
            bounds: Rect::default(),
        }
    }

    /// `Branch(payload, bounds)`: a leaf entry.
    fn leaf(payload: T, bounds: Rect) -> Self {
        Self {
            subtree: None,
            payload: Some(payload),
            bounds,
        }
    }
}

/// `RTree<T>::Node`.
#[derive(Debug)]
struct Node<T> {
    level: u16,
    children: Vec<Branch<T>>,
}

/// `cc::RTree<T>`: a static R-tree of rects, built once and searched many
/// times. Results come back in the order the items were given.
#[derive(Debug)]
pub struct RTree<T> {
    num_data_elements: usize,
    nodes: Vec<Node<T>>,
    root: Branch<T>,
    has_valid_bounds: bool,
}

impl<T> Default for RTree<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// The number of nodes for `count` entries, as `BuildDirect` and `Build`
/// compute it.
fn node_count_for(count: usize) -> usize {
    let mut node_count = 0;
    let mut n = count;
    while n > 1 {
        n = n.div_ceil(K_MAX_CHILDREN);
        node_count += n;
    }
    node_count
}

/// The `remainder` of the group sizes: the number of entries that the first
/// group takes less than the maximum, as in `BuildLevel0MultiLeaf`.
fn initial_remainder(count: usize) -> usize {
    let remainder = count % K_MAX_CHILDREN;
    if remainder == 0 || remainder >= K_MIN_CHILDREN {
        0
    } else {
        K_MIN_CHILDREN - remainder
    }
}

/// The number of entries of the next group, and the updated remainder.
fn next_increment(remainder: &mut usize) -> usize {
    let mut increment_by = K_MAX_CHILDREN;
    if *remainder != 0 {
        if *remainder <= K_MAX_CHILDREN - K_MIN_CHILDREN {
            increment_by -= *remainder;
            *remainder = 0;
        } else {
            increment_by = K_MIN_CHILDREN;
            *remainder -= K_MAX_CHILDREN - K_MIN_CHILDREN;
        }
    }
    increment_by
}

/// Returns the next index at or after `input_index` whose bounds are not
/// empty, and moves `input_index` past it.
fn next_index<B: Fn(usize) -> Rect>(input_index: &mut usize, bounds_getter: &B) -> usize {
    while bounds_getter(*input_index).is_empty() {
        *input_index += 1;
    }
    let index = *input_index;
    *input_index += 1;
    index
}

/// The union of `rects`, the way `PackLeafNode` and `BuildRecursive` compute
/// it: the first rect's position, and the largest right and bottom. The
/// result is `(bounds, overflowed)`, where `overflowed` is true when the
/// union does not fit in an `int` width or height.
fn union_bounds(first: Rect, rects: &[Rect]) -> (Rect, bool) {
    let mut x = first.x();
    let mut y = first.y();
    let mut right = first.right();
    let mut bottom = first.bottom();
    for rect in rects {
        x = x.min(rect.x());
        y = y.min(rect.y());
        right = right.max(rect.right());
        bottom = bottom.max(rect.bottom());
    }
    let mut bounds = first;
    bounds.set_rect(x, y, right.saturating_sub(x), bottom.saturating_sub(y));
    let overflow = bounds.right() != right || bounds.bottom() != bottom;
    (bounds, overflow)
}

impl<T> RTree<T> {
    /// `RTree()`: an empty tree.
    pub fn new() -> Self {
        Self {
            num_data_elements: 0,
            nodes: Vec::new(),
            root: Branch::empty(),
            has_valid_bounds: true,
        }
    }

    /// `has_valid_bounds()`. False when a union of bounds overflowed. Searches
    /// then visit every entry.
    pub const fn has_valid_bounds(&self) -> bool {
        self.has_valid_bounds
    }

    /// `bounds()`: the bounds of all entries, or `None` when they overflowed.
    /// An empty tree has empty bounds.
    pub fn bounds(&self) -> Option<Rect> {
        if self.has_valid_bounds {
            Some(self.root.bounds)
        } else {
            None
        }
    }

    /// `Search` with a result handler. The handler is called with each payload
    /// whose bounds intersect `query`, in tree order.
    ///
    /// # Panics
    ///
    /// Panics if the tree is not empty and its root is missing or a child
    /// index is out of range. Both are invariants of `build`.
    pub fn search_with_handler<F>(&self, query: &Rect, mut result_handler: F)
    where
        F: FnMut(&T, &Rect),
    {
        self.visit(query, &mut result_handler);
    }

    /// `Search(query, results, rects)`: clears `results` and `rects`, then
    /// pushes the payloads, and the bounds when `rects` is given.
    ///
    /// # Panics
    ///
    /// See `search_with_handler`.
    pub fn search(&self, query: &Rect, results: &mut Vec<T>, mut rects: Option<&mut Vec<Rect>>)
    where
        T: Clone,
    {
        results.clear();
        if let Some(rects) = rects.as_deref_mut() {
            rects.clear();
        }
        self.visit(query, &mut |payload: &T, rect: &Rect| {
            results.push(payload.clone());
            if let Some(rects) = rects.as_deref_mut() {
                rects.push(*rect);
            }
        });
    }

    /// `SearchRefs`: references to the payloads that intersect `query`.
    ///
    /// # Panics
    ///
    /// See `search_with_handler`.
    pub fn search_refs<'a>(&'a self, query: &Rect) -> Vec<&'a T> {
        let mut results: Vec<&'a T> = Vec::new();
        self.visit(query, &mut |payload: &'a T, _rect: &Rect| {
            results.push(payload)
        });
        results
    }

    /// `GetAllBoundsForTracing`: the bounds of every leaf, by payload. When a
    /// payload is in more than one leaf, the last one in tree order wins.
    ///
    /// # Panics
    ///
    /// See `search_with_handler`.
    pub fn get_all_bounds_for_tracing(&self) -> BTreeMap<T, Rect>
    where
        T: Ord + Clone,
    {
        let mut results = BTreeMap::new();
        if self.num_data_elements > 0 {
            let root = self.root_node();
            self.get_all_bounds_recursive(root, &mut results);
        }
        results
    }

    /// `Build(items)` with the index of each item as its payload.
    pub fn build(&mut self, items: &[Rect])
    where
        T: From<usize>,
    {
        self.build_direct(items.len(), |index| items[index], |index| T::from(index));
    }

    /// `Build(bounds, payloads)`. The two slices must have the same length.
    ///
    /// # Panics
    ///
    /// Panics if the slices differ in length, or if the tree is not empty.
    pub fn build_from_spans(&mut self, bounds: &[Rect], payloads: &[T])
    where
        T: Clone,
    {
        assert_eq!(bounds.len(), payloads.len());
        self.build_direct(
            bounds.len(),
            |index| bounds[index],
            |index| payloads[index].clone(),
        );
    }

    /// `Build(item_count, bounds_getter, payload_getter)`. Empty bounds are
    /// skipped. Each payload is kept with its bounds.
    pub fn build_from_functions<B, P>(
        &mut self,
        item_count: usize,
        bounds_getter: B,
        payload_getter: P,
    ) where
        B: Fn(usize) -> Rect,
        P: Fn(usize) -> T,
    {
        debug_assert_eq!(0, self.num_data_elements);
        let mut branches: Vec<Branch<T>> = Vec::with_capacity(item_count);
        for index in 0..item_count {
            let bounds = bounds_getter(index);
            if bounds.is_empty() {
                continue;
            }
            branches.push(Branch::leaf(payload_getter(index), bounds));
        }
        self.num_data_elements = branches.len();

        if self.num_data_elements == 1 {
            let bounds = branches
                .first()
                .map_or_else(Rect::default, |branch| branch.bounds);
            let children = branches;
            let node = self.push_node(0, children);
            self.root = Branch {
                subtree: Some(node),
                payload: None,
                bounds,
            };
        } else if self.num_data_elements > 1 {
            let node_count = node_count_for(self.num_data_elements);
            self.nodes.reserve_exact(node_count);
            self.root = self.build_recursive(branches, 0);
        }
        assert_eq!(self.nodes.len(), self.expected_node_count());
    }

    /// The node count that the build reserved for. Used to check the build,
    /// as the C++ `CHECK_EQ(nodes_.size(), nodes_size)` does.
    fn expected_node_count(&self) -> usize {
        match self.num_data_elements {
            0 => 0,
            1 => 1,
            count => node_count_for(count),
        }
    }

    /// `BuildDirect`: the same as `build_from_functions`, except that the
    /// leaves are packed into groups by `build_level0`.
    fn build_direct<B, P>(&mut self, item_count: usize, bounds_getter: B, payload_getter: P)
    where
        B: Fn(usize) -> Rect,
        P: Fn(usize) -> T,
    {
        assert_eq!(0, self.num_data_elements);
        let count = (0..item_count)
            .filter(|&index| !bounds_getter(index).is_empty())
            .count();
        self.num_data_elements = count;
        if count == 0 {
            return;
        }
        self.nodes
            .reserve_exact(self.expected_node_count_for(count));
        self.build_level0(count, &bounds_getter, &payload_getter);
        assert_eq!(self.nodes.len(), self.expected_node_count_for(count));
    }

    fn expected_node_count_for(&self, count: usize) -> usize {
        if count == 1 {
            1
        } else {
            node_count_for(count)
        }
    }

    /// `BuildLevel0`.
    fn build_level0<B, P>(&mut self, count: usize, bounds_getter: &B, payload_getter: &P)
    where
        B: Fn(usize) -> Rect,
        P: Fn(usize) -> T,
    {
        if count == 1 {
            let mut index = 0;
            while bounds_getter(index).is_empty() {
                index += 1;
            }
            let rect = bounds_getter(index);
            let node = self.push_node(0, vec![Branch::leaf(payload_getter(index), rect)]);
            self.root = Branch {
                subtree: Some(node),
                payload: None,
                bounds: rect,
            };
            return;
        }
        if count <= K_MAX_CHILDREN {
            let mut input_index = 0;
            self.root = self.pack_leaf_node(count, &mut input_index, bounds_getter, payload_getter);
            return;
        }
        self.build_level0_multi_leaf(count, bounds_getter, payload_getter);
    }

    /// `BuildLevel0MultiLeaf`.
    fn build_level0_multi_leaf<B, P>(&mut self, count: usize, bounds_getter: &B, payload_getter: &P)
    where
        B: Fn(usize) -> Rect,
        P: Fn(usize) -> T,
    {
        let mut remainder = initial_remainder(count);
        let mut branches: Vec<Branch<T>> = Vec::with_capacity(count.div_ceil(K_MAX_CHILDREN));
        let mut input_index = 0;
        let mut remaining = count;
        while remaining > 0 {
            let increment_by = next_increment(&mut remainder);
            let group_size = increment_by.min(remaining);
            branches.push(self.pack_leaf_node(
                group_size,
                &mut input_index,
                bounds_getter,
                payload_getter,
            ));
            remaining -= group_size;
        }
        self.root = self.build_recursive(branches, 1);
    }

    /// `PackLeafNode`: one leaf node of `group_size` entries, and the branch
    /// that points to it.
    fn pack_leaf_node<B, P>(
        &mut self,
        group_size: usize,
        input_index: &mut usize,
        bounds_getter: &B,
        payload_getter: &P,
    ) -> Branch<T>
    where
        B: Fn(usize) -> Rect,
        P: Fn(usize) -> T,
    {
        let first_index = next_index(input_index, bounds_getter);
        let first_rect = bounds_getter(first_index);
        let mut children = vec![Branch::leaf(payload_getter(first_index), first_rect)];
        let mut rest = Vec::with_capacity(group_size.saturating_sub(1));
        for _ in 1..group_size {
            let index = next_index(input_index, bounds_getter);
            let rect = bounds_getter(index);
            rest.push(rect);
            children.push(Branch::leaf(payload_getter(index), rect));
        }
        let (bounds, overflow) = union_bounds(first_rect, &rest);
        self.has_valid_bounds &= !overflow;
        let subtree = self.push_node(0, children);
        Branch {
            subtree: Some(subtree),
            payload: None,
            bounds,
        }
    }

    /// `BuildRecursive`: groups the branches into nodes of `level`, and then
    /// repeats one level up, until one branch is left.
    fn build_recursive(&mut self, branches: Vec<Branch<T>>, level: u16) -> Branch<T> {
        if branches.len() == 1 {
            return branches.into_iter().next().unwrap_or_else(Branch::empty);
        }

        let mut remainder = initial_remainder(branches.len());
        let mut new_branches: Vec<Branch<T>> =
            Vec::with_capacity(branches.len().div_ceil(K_MIN_CHILDREN));
        let mut pending = branches.into_iter();
        while let Some(first) = pending.next() {
            let increment_by = next_increment(&mut remainder);
            let first_bounds = first.bounds;
            let mut children = vec![first];
            let mut rest = Vec::with_capacity(increment_by.saturating_sub(1));
            for _ in 1..increment_by {
                match pending.next() {
                    Some(branch) => {
                        rest.push(branch.bounds);
                        children.push(branch);
                    }
                    None => break,
                }
            }
            let (bounds, overflow) = union_bounds(first_bounds, &rest);
            self.has_valid_bounds &= !overflow;
            let subtree = self.push_node(level, children);
            new_branches.push(Branch {
                subtree: Some(subtree),
                payload: None,
                bounds,
            });
        }
        self.build_recursive(new_branches, level + 1)
    }

    /// Appends a node and returns its index.
    fn push_node(&mut self, level: u16, children: Vec<Branch<T>>) -> usize {
        let index = self.nodes.len();
        self.nodes.push(Node { level, children });
        index
    }

    /// The root node.
    ///
    /// # Panics
    ///
    /// Panics if the root has no node. `build` always sets one when the tree
    /// is not empty.
    fn root_node(&self) -> &Node<T> {
        self.child_node(&self.root)
    }

    /// The node of an inner branch.
    ///
    /// # Panics
    ///
    /// Panics if the branch has no subtree, or the index is out of range.
    fn child_node(&self, branch: &Branch<T>) -> &Node<T> {
        let Some(node) = branch.subtree.and_then(|index| self.nodes.get(index)) else {
            panic!("RTree: inner branch without a subtree");
        };
        node
    }

    /// The visit shared by all searches. It calls `handler` for every hit.
    fn visit<'a, F>(&'a self, query: &Rect, handler: &mut F)
    where
        F: FnMut(&'a T, &Rect),
    {
        if self.num_data_elements == 0 {
            return;
        }
        let root = self.root_node();
        if !self.has_valid_bounds {
            self.search_recursive_fallback(root, query, handler);
        } else if query.intersects(&self.root.bounds) {
            self.search_recursive(root, query, handler);
        }
    }

    /// `SearchRecursive`: the children whose bounds intersect `query`.
    fn search_recursive<'a, F>(&'a self, node: &'a Node<T>, query: &Rect, handler: &mut F)
    where
        F: FnMut(&'a T, &Rect),
    {
        for child in &node.children {
            if !query.intersects(&child.bounds) {
                continue;
            }
            if node.level == 0 {
                // Leaf entries always have a payload.
                if let Some(payload) = &child.payload {
                    handler(payload, &child.bounds);
                }
            } else {
                self.search_recursive(self.child_node(child), query, handler);
            }
        }
    }

    /// `SearchRecursiveFallback`: like `search_recursive`, but inner children
    /// are searched without their bounds being checked. Used when the bounds
    /// overflowed.
    fn search_recursive_fallback<'a, F>(&'a self, node: &'a Node<T>, query: &Rect, handler: &mut F)
    where
        F: FnMut(&'a T, &Rect),
    {
        for child in &node.children {
            if node.level == 0 {
                if query.intersects(&child.bounds) {
                    if let Some(payload) = &child.payload {
                        handler(payload, &child.bounds);
                    }
                }
            } else {
                self.search_recursive(self.child_node(child), query, handler);
            }
        }
    }

    /// `GetAllBoundsRecursive`.
    fn get_all_bounds_recursive(&self, node: &Node<T>, results: &mut BTreeMap<T, Rect>)
    where
        T: Ord + Clone,
    {
        for child in &node.children {
            if node.level == 0 {
                if let Some(payload) = &child.payload {
                    results.insert(payload.clone(), child.bounds);
                }
            } else {
                self.get_all_bounds_recursive(self.child_node(child), results);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RTree;
    use std::collections::BTreeMap;
    use ui_gfx_s2::geometry::rect::Rect;

    fn search_and_verify_refs(rtree: &RTree<usize>, query: &Rect, results: &mut Vec<usize>) {
        rtree.search(query, results, None);
        // Perform the same query with SearchRefs and make sure it matches Search.
        let ref_results = rtree.search_refs(query);
        assert_eq!(ref_results.len(), results.len());
        for (reference, value) in ref_results.iter().zip(results.iter()) {
            assert_eq!(**reference, *value);
        }
    }

    fn search_and_verify_bounds<T: Clone>(
        rtree: &RTree<T>,
        query: &Rect,
        results: &mut Vec<T>,
        rects: &mut Vec<Rect>,
    ) {
        rtree.search(query, results, Some(rects));
        assert_eq!(results.len(), rects.len());
        for rect in rects.iter() {
            assert!(rect.intersects(query));
        }
    }

    #[test]
    fn reserve_nodes_does_not_fail() {
        // Every size from 0 to 999 must pass the node count check in build.
        for i in 0..1000 {
            let rects: Vec<Rect> = (0..i).map(|j| Rect::from_xywh(j, i, 1, 1)).collect();
            let mut rtree = RTree::<usize>::new();
            rtree.build(&rects);
        }
    }

    #[test]
    fn no_overlap() {
        let mut rects = Vec::new();
        for y in 0..50 {
            for x in 0..50 {
                rects.push(Rect::from_xywh(x, y, 1, 1));
            }
        }
        let mut rtree = RTree::<usize>::new();
        rtree.build(&rects);

        let mut results = Vec::new();
        search_and_verify_refs(&rtree, &Rect::from_xywh(0, 0, 50, 50), &mut results);
        assert_eq!(2500, results.len());
        // The results have to be sorted.
        for (i, value) in results.iter().enumerate() {
            assert_eq!(*value, i);
        }

        search_and_verify_refs(&rtree, &Rect::from_xywh(0, 0, 50, 49), &mut results);
        assert_eq!(2450, results.len());
        for (i, value) in results.iter().enumerate() {
            assert_eq!(*value, i);
        }

        search_and_verify_refs(&rtree, &Rect::from_xywh(5, 6, 1, 1), &mut results);
        assert_eq!(1, results.len());
        assert_eq!(6 * 50 + 5, results[0]);
    }

    #[test]
    fn overlap() {
        let mut rects = Vec::new();
        for h in 1..=50 {
            for w in 1..=50 {
                rects.push(Rect::from_xywh(0, 0, w, h));
            }
        }
        let mut rtree = RTree::<usize>::new();
        rtree.build(&rects);

        let mut results = Vec::new();
        search_and_verify_refs(&rtree, &Rect::from_xywh(0, 0, 1, 1), &mut results);
        assert_eq!(2500, results.len());
        // Both the checks for the elements assume elements are sorted.
        for (i, value) in results.iter().enumerate() {
            assert_eq!(*value, i);
        }

        search_and_verify_refs(&rtree, &Rect::from_xywh(0, 49, 1, 1), &mut results);
        assert_eq!(50, results.len());
        for (i, value) in results.iter().enumerate() {
            assert_eq!(2450 + i, *value);
        }
    }

    #[test]
    fn sorted_results() {
        // This test verifies that all queries return sorted elements.
        let mut rects = Vec::new();
        for y in 0..50 {
            for x in 0..50 {
                rects.push(Rect::from_xywh(x, y, 1, 1));
                rects.push(Rect::from_xywh(x, y, 2, 2));
                rects.push(Rect::from_xywh(x, y, 3, 3));
            }
        }
        let mut rtree = RTree::<usize>::new();
        rtree.build(&rects);

        let verify_sorted = |results: &[usize]| {
            for pair in results.windows(2) {
                assert!(pair[0] < pair[1]);
            }
        };
        for y in 0..50 {
            for x in 0..50 {
                let mut results = Vec::new();
                search_and_verify_refs(&rtree, &Rect::from_xywh(x, y, 1, 1), &mut results);
                verify_sorted(&results);
                search_and_verify_refs(&rtree, &Rect::from_xywh(x, y, 50, 1), &mut results);
                verify_sorted(&results);
                search_and_verify_refs(&rtree, &Rect::from_xywh(x, y, 1, 50), &mut results);
                verify_sorted(&results);
            }
        }
    }

    #[test]
    fn get_bounds_empty() {
        let rtree = RTree::<usize>::new();
        assert_eq!(Some(Rect::default()), rtree.bounds());
        assert!(rtree.get_all_bounds_for_tracing().is_empty());
    }

    #[test]
    fn get_bounds_non_overlapping() {
        let rects = vec![Rect::from_xywh(5, 6, 7, 8), Rect::from_xywh(11, 12, 13, 14)];
        let mut rtree = RTree::<usize>::new();
        rtree.build(&rects);
        assert_eq!(Some(Rect::from_xywh(5, 6, 19, 20)), rtree.bounds());
        let expected: BTreeMap<usize, Rect> = [(0, rects[0]), (1, rects[1])].into_iter().collect();
        assert_eq!(expected, rtree.get_all_bounds_for_tracing());
    }

    #[test]
    fn get_bounds_overlapping() {
        let rects = vec![Rect::from_xywh(0, 0, 10, 10), Rect::from_xywh(5, 5, 5, 5)];
        let mut rtree = RTree::<usize>::new();
        rtree.build(&rects);
        assert_eq!(Some(Rect::from_xywh(0, 0, 10, 10)), rtree.bounds());
        let expected: BTreeMap<usize, Rect> = [(0, rects[0]), (1, rects[1])].into_iter().collect();
        assert_eq!(expected, rtree.get_all_bounds_for_tracing());
    }

    #[test]
    fn get_bounds_with_empty_rect() {
        let rects = vec![Rect::default(), Rect::from_xywh(5, 5, 5, 5)];
        let mut rtree = RTree::<usize>::new();
        rtree.build(&rects);
        assert_eq!(Some(Rect::from_xywh(5, 5, 5, 5)), rtree.bounds());
        let expected: BTreeMap<usize, Rect> = [(1, rects[1])].into_iter().collect();
        assert_eq!(expected, rtree.get_all_bounds_for_tracing());
    }

    #[test]
    fn payload() {
        let data: Vec<(Rect, f32)> = vec![
            (Rect::from_xywh(10, 10, 10, 10), 40.0),
            (Rect::from_xywh(0, 0, 10, 10), 10.0),
            (Rect::from_xywh(0, 10, 10, 10), 30.0),
            (Rect::from_xywh(10, 0, 10, 10), 20.0),
        ];
        let mut rtree = RTree::<f32>::new();
        rtree.build_from_functions(data.len(), |index| data[index].0, |index| data[index].1);

        let mut results: Vec<f32> = Vec::new();
        let mut refs: Vec<f32> = rtree
            .search_refs(&Rect::from_xywh(0, 0, 1, 1))
            .into_iter()
            .copied()
            .collect();
        assert_eq!(1, refs.len());
        assert_eq!(10.0, refs[0]);
        rtree.search(&Rect::from_xywh(0, 0, 1, 1), &mut results, None);
        assert_eq!(results, refs);

        // Search with bounds.
        let mut rects = Vec::new();
        search_and_verify_bounds(
            &rtree,
            &Rect::from_xywh(0, 0, 1, 1),
            &mut results,
            &mut rects,
        );
        assert_eq!(1, results.len());
        assert_eq!(results.len(), rects.len());
        assert_eq!(10.0, results[0]);
        assert_eq!(Rect::from_xywh(0, 0, 10, 10), rects[0]);

        refs = rtree
            .search_refs(&Rect::from_xywh(5, 5, 10, 10))
            .into_iter()
            .copied()
            .collect();
        assert_eq!(4, refs.len());
        // Items returned should be in the order they were inserted.
        assert_eq!(40.0, refs[0]);
        assert_eq!(10.0, refs[1]);
        assert_eq!(30.0, refs[2]);
        assert_eq!(20.0, refs[3]);
    }

    #[test]
    fn invalid_bounds() {
        let rects = vec![
            Rect::from_xywh(-i32::MAX, -i32::MAX, i32::MAX, i32::MAX),
            Rect::from_xywh(100, 100, 10, 10),
        ];
        let mut rtree = RTree::<usize>::new();
        rtree.build(&rects);
        assert!(!rtree.has_valid_bounds());
        assert_eq!(None, rtree.bounds());
    }

    fn invalid_bounds_rects() -> Vec<Rect> {
        vec![
            Rect::from_xywh(-i32::MAX, -i32::MAX, i32::MAX, i32::MAX),
            Rect::from_xywh(100, 100, 10, 10),
            Rect::from_xywh(105, 105, 10, 10),
            Rect::from_xywh(-50, -50, 10, 10),
            Rect::from_xywh(i32::MAX - 100, i32::MAX - 100, 10, 10),
        ]
    }

    #[test]
    fn invalid_bounds_search() {
        let rects = invalid_bounds_rects();
        let mut rtree = RTree::<usize>::new();
        rtree.build(&rects);
        assert!(!rtree.has_valid_bounds());

        // Searching should still work.
        let mut found = Vec::new();
        search_and_verify_refs(
            &rtree,
            &Rect::from_xywh(0, 0, i32::MAX, i32::MAX),
            &mut found,
        );
        assert_eq!(vec![1, 2, 4], found);
        search_and_verify_refs(
            &rtree,
            &Rect::from_xywh(-i32::MAX, -i32::MAX, i32::MAX, i32::MAX),
            &mut found,
        );
        assert_eq!(vec![0, 3], found);
        search_and_verify_refs(
            &rtree,
            &Rect::from_xywh(-50, -50, i32::MAX, i32::MAX),
            &mut found,
        );
        assert_eq!(vec![0, 1, 2, 3, 4], found);
    }

    #[test]
    fn invalid_bounds_get_all_bounds() {
        let rects = invalid_bounds_rects();
        let mut rtree = RTree::<usize>::new();
        rtree.build(&rects);
        assert!(!rtree.has_valid_bounds());

        // Getting all bounds should still work.
        let all_bounds = rtree.get_all_bounds_for_tracing();
        let expected: BTreeMap<usize, Rect> = rects.iter().copied().enumerate().collect();
        assert_eq!(expected, all_bounds);
    }

    #[test]
    fn build_from_spans_matches_functor_build() {
        for count in [0usize, 1, 5, 11, 12, 23, 100, 1500] {
            for include_empty in [false, true] {
                let mut rects = Vec::with_capacity(count);
                let mut payloads: Vec<usize> = Vec::with_capacity(count);
                for i in 0..count {
                    if include_empty && i % 3 == 0 {
                        rects.push(Rect::from_xywh(0, 0, 0, 0));
                    } else {
                        rects.push(Rect::from_xywh(
                            ((i * 7) % 100) as i32,
                            ((i * 13) % 100) as i32,
                            10,
                            10,
                        ));
                    }
                    payloads.push(i * 16);
                }

                let mut span_tree = RTree::<usize>::new();
                span_tree.build_from_spans(&rects, &payloads);
                let mut functor_tree = RTree::<usize>::new();
                functor_tree.build_from_functions(rects.len(), |i| rects[i], |i| payloads[i]);

                assert_eq!(span_tree.bounds(), functor_tree.bounds());
                assert_eq!(
                    span_tree.has_valid_bounds(),
                    functor_tree.has_valid_bounds()
                );
                assert_eq!(
                    span_tree.get_all_bounds_for_tracing(),
                    functor_tree.get_all_bounds_for_tracing()
                );

                let query = Rect::from_xywh(20, 20, 40, 40);
                let mut span_results = Vec::new();
                let mut functor_results = Vec::new();
                span_tree.search(&query, &mut span_results, None);
                functor_tree.search(&query, &mut functor_results, None);
                assert_eq!(span_results, functor_results);
            }
        }
    }

    #[test]
    fn build_from_spans_multi_leaf_invalid_bounds() {
        let max = i32::MAX;
        for include_empty in [false, true] {
            let mut rects = Vec::new();
            let mut payloads: Vec<usize> = Vec::new();
            // Use more than kMaxChildren (11) non-empty rects so that
            // BuildLevel0 takes the multi-leaf path and its overflow detection.
            for i in 0..15 {
                if include_empty && i == 2 {
                    rects.push(Rect::from_xywh(0, 0, 0, 0));
                } else if i == 9 {
                    rects.push(Rect::from_xywh(-max, -max, max, max));
                } else {
                    rects.push(Rect::from_xywh(i * 10, i * 10, 20, 20));
                }
                payloads.push(i as usize * 8);
            }

            let mut span_tree = RTree::<usize>::new();
            span_tree.build_from_spans(&rects, &payloads);
            let mut functor_tree = RTree::<usize>::new();
            functor_tree.build_from_functions(rects.len(), |i| rects[i], |i| payloads[i]);

            assert!(!span_tree.has_valid_bounds());
            assert!(!functor_tree.has_valid_bounds());
            assert_eq!(None, span_tree.bounds());
            assert_eq!(span_tree.bounds(), functor_tree.bounds());
            assert_eq!(
                span_tree.get_all_bounds_for_tracing(),
                functor_tree.get_all_bounds_for_tracing()
            );

            let query = Rect::from_xywh(10, 10, 120, 120);
            let mut span_results = Vec::new();
            let mut functor_results = Vec::new();
            span_tree.search(&query, &mut span_results, None);
            functor_tree.search(&query, &mut functor_results, None);
            assert_eq!(span_results, functor_results);
            assert!(!span_results.is_empty());
        }
    }

    #[test]
    fn large_tree_does_not_crash() {
        // 11^6 + 1 = 1,771,562. This specific number was reported to cause a
        // math error in the node_count calculation.
        const LARGE_NODE_COUNT: usize = 1_771_562;
        let rects: Vec<Rect> = (0..LARGE_NODE_COUNT)
            .map(|i| Rect::from_xywh(i as i32, 0, 1, 1))
            .collect();
        let mut rtree = RTree::<usize>::new();
        // This must not fail the node count check in build.
        rtree.build(&rects);
        assert!(rtree.has_valid_bounds());
    }

    /// A small deterministic generator for the inputs of the fuzz-style test.
    struct Lcg(u64);

    impl Lcg {
        fn next_u32(&mut self) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 32) as u32
        }

        /// An arbitrary `i32`, with the extreme values more often than chance.
        fn next_i32(&mut self) -> i32 {
            match self.next_u32() % 8 {
                0 => i32::MIN,
                1 => i32::MAX,
                2 => 0,
                _ => self.next_u32() as i32,
            }
        }
    }

    #[test]
    fn build_does_not_crash_on_arbitrary_rects() {
        // The C++ is a fuzz test over arbitrary rects. Here the same check runs
        // on a fixed set of generated inputs, including the extreme values.
        let mut generator = Lcg(0x5eed);
        for _ in 0..300 {
            let len = (generator.next_u32() % 60) as usize;
            let rects: Vec<Rect> = (0..len)
                .map(|_| {
                    Rect::from_xywh(
                        generator.next_i32(),
                        generator.next_i32(),
                        generator.next_i32(),
                        generator.next_i32(),
                    )
                })
                .collect();
            let mut rtree = RTree::<usize>::new();
            rtree.build(&rects);
            let mut results = Vec::new();
            rtree.search(&Rect::from_xywh(-10, -10, 100, 100), &mut results, None);
            let _ = rtree.bounds();
            let _ = rtree.get_all_bounds_for_tracing();
        }
    }
}
