// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/bookmark_node_iterator.h` and
//! `bookmark_node_iterator.cc`.
//!
//! The C++ iterator keeps raw pointers to the nodes on its stack. Here each
//! stack entry keeps a copy of the `Rc`s of the children of one node, so the
//! iterator holds no borrow of the tree. The tree must not be changed during a
//! traversal, as in C++; a change would not be seen by the iterator.

use std::rc::Rc;

use crate::bookmark_node::BookmarkNode;

/// `BookmarkNodeIterator::PruneCallback`: returns true for a node whose subtree
/// must be skipped.
pub type PruneCallback = Rc<dyn Fn(&BookmarkNode) -> bool>;

/// One level of the traversal: the children of a node, and the next one.
struct Position {
    children: Vec<Rc<BookmarkNode>>,
    index: usize,
}

/// Depth-first pre-order iterator over the descendants of a `BookmarkNode`,
/// excluding the root itself.
pub struct BookmarkNodeIterator {
    positions: Vec<Position>,
    prune: Option<PruneCallback>,
}

impl BookmarkNodeIterator {
    /// `BookmarkNodeIterator(root)`.
    pub fn new(root: &BookmarkNode) -> Self {
        Self::with_prune(root, None)
    }

    /// `BookmarkNodeIterator(root, prune)`. `prune` is evaluated on each
    /// candidate node. If it returns true, that node and its descendants are
    /// skipped.
    pub fn with_prune(root: &BookmarkNode, prune: Option<PruneCallback>) -> Self {
        let mut iterator = Self {
            positions: Vec::new(),
            prune,
        };
        let children: Vec<Rc<BookmarkNode>> = root.children().clone();
        if !children.is_empty() {
            iterator.positions.push(Position { children, index: 0 });
            iterator.advance_to_next_valid_position();
        }
        iterator
    }

    /// `has_next()`: true if there are more descendants to visit.
    pub fn has_next(&self) -> bool {
        !self.positions.is_empty()
    }

    /// `Next()`: returns the next descendant. Named `next_node` so that it is not
    /// taken for `Iterator::next`.
    ///
    /// # Panics
    ///
    /// If `has_next()` is false (CHECK).
    pub fn next_node(&mut self) -> Rc<BookmarkNode> {
        assert!(
            self.has_next(),
            "BookmarkNodeIterator::next with no node left"
        );
        let result = {
            let top = self.positions.last_mut();
            let Some(top) = top else {
                unreachable!("has_next() was checked above");
            };
            let Some(result) = top.children.get(top.index) else {
                unreachable!("the stack only keeps positions inside the children");
            };
            let result = Rc::clone(result);
            top.index += 1;
            result
        };

        let children: Vec<Rc<BookmarkNode>> = result.children().clone();
        if !children.is_empty() {
            self.positions.push(Position { children, index: 0 });
        }

        self.advance_to_next_valid_position();
        result
    }

    /// `AdvanceToNextValidPosition()`: pops the finished levels, and skips the
    /// pruned children, until the top of the stack is a node to visit.
    fn advance_to_next_valid_position(&mut self) {
        while let Some(top) = self.positions.last_mut() {
            if top.index >= top.children.len() {
                self.positions.pop();
                continue;
            }
            let Some(candidate) = top.children.get(top.index) else {
                unreachable!("index is below the length");
            };
            let pruned = match &self.prune {
                Some(prune) => prune(candidate),
                None => false,
            };
            if pruned {
                top.index += 1;
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base_uuid::Uuid;
    use chromium_base::time::TestClock;
    use url_s2::gurl::GURL;

    fn clock() -> TestClock {
        TestClock::default()
    }

    fn create_folder(id: i64) -> Rc<BookmarkNode> {
        BookmarkNode::new(
            id,
            Uuid::generate_random_v4([id as u8; 16]),
            GURL::default(),
            &clock(),
        )
    }

    fn create_url_node(id: i64) -> Rc<BookmarkNode> {
        BookmarkNode::new(
            id,
            Uuid::generate_random_v4([id as u8; 16]),
            url_parse_s1::gurl("https://example.com"),
            &clock(),
        )
    }

    fn collect_ids(iterator: &mut BookmarkNodeIterator) -> Vec<i64> {
        let mut ids = Vec::new();
        while iterator.has_next() {
            ids.push(iterator.next_node().id());
        }
        ids
    }

    // `BookmarkNodeIteratorTest.EmptyRoot`.
    #[test]
    fn empty_root() {
        let root = create_folder(0);
        let mut iterator = BookmarkNodeIterator::new(&root);
        assert!(!iterator.has_next());
        assert!(collect_ids(&mut iterator).is_empty());
    }

    // `BookmarkNodeIteratorTest.PreOrderTraversal`.
    #[test]
    fn pre_order_traversal() {
        // 0 -> [1 -> [2, 3], 4 -> [], 5]
        let root = create_folder(0);
        let f1 = root.add(create_folder(1));
        f1.add(create_url_node(2));
        f1.add(create_url_node(3));
        root.add(create_folder(4));
        root.add(create_url_node(5));

        let mut iterator = BookmarkNodeIterator::new(&root);
        assert_eq!(collect_ids(&mut iterator), vec![1, 2, 3, 4, 5]);
    }

    // `BookmarkNodeIteratorTest.PrunesMatchingSubtrees`.
    #[test]
    fn prunes_matching_subtrees() {
        // 0 -> [1 (pruned) -> [2], 3 -> [4 (pruned), 5], 6 (pruned)]
        let root = create_folder(0);
        let f1 = root.add(create_folder(1));
        f1.add(create_url_node(2));
        let f3 = root.add(create_folder(3));
        f3.add(create_url_node(4));
        f3.add(create_url_node(5));
        root.add(create_url_node(6));

        let prune: PruneCallback =
            Rc::new(|node: &BookmarkNode| node.id() == 1 || node.id() == 4 || node.id() == 6);
        let mut iterator = BookmarkNodeIterator::with_prune(&root, Some(prune));
        assert_eq!(collect_ids(&mut iterator), vec![3, 5]);
    }

    // `BookmarkNodeIteratorTest.PrunesAllChildren`.
    #[test]
    fn prunes_all_children() {
        let root = create_folder(0);
        root.add(create_url_node(1));
        root.add(create_folder(2));

        let prune: PruneCallback = Rc::new(|_: &BookmarkNode| true);
        let iterator = BookmarkNodeIterator::with_prune(&root, Some(prune));
        assert!(!iterator.has_next());
    }
}
