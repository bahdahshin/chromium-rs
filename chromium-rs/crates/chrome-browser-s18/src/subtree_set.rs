// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/subtree_set.h` and `subtree_set.cc`.

use std::collections::HashMap;

use storage_browser_s1::file_path::FilePath;
use storage_browser_s1::file_system_util::VirtualPath;

/// `SubtreeSet::Node`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    contained_as_subtree_root: bool,
    number_of_subtrees_below: usize,
}

impl Node {
    fn new(contained_as_subtree_root: bool, number_of_subtrees_below: usize) -> Node {
        Node {
            contained_as_subtree_root,
            number_of_subtrees_below,
        }
    }
}

impl Default for Node {
    fn default() -> Node {
        Node::new(false, 0)
    }
}

/// `sync_file_system::SubtreeSet`: a set of file system subtrees, where no
/// subtree contains another.
#[derive(Clone, Debug, Default)]
pub struct SubtreeSet {
    /// Contains the root of subtrees and all upward node to root. Each subtree
    /// root has `contained_as_subtree_root` set to true. The keys are the
    /// normalized path bytes.
    inclusive_ancestors_of_subtree_roots: HashMap<Vec<u8>, Node>,
}

impl SubtreeSet {
    /// `SubtreeSet::SubtreeSet()`.
    pub fn new() -> SubtreeSet {
        SubtreeSet::default()
    }

    /// `SubtreeSet::empty()`.
    pub fn empty(&self) -> bool {
        self.inclusive_ancestors_of_subtree_roots.is_empty()
    }

    /// Returns true if the subtree induced by `subtree_root` is disjoint with
    /// all subtrees in the container.
    pub fn is_disjoint_with(&self, subtree_root: &FilePath) -> bool {
        let normalized_subtree_root = VirtualPath::get_normalized_file_path(subtree_root);

        // Check if `subtree_root` contains any of subtrees in the container.
        if self
            .inclusive_ancestors_of_subtree_roots
            .contains_key(&normalized_subtree_root)
        {
            return false;
        }

        let mut path = FilePath::from_bytes(normalized_subtree_root);
        while !VirtualPath::is_root_path(&path) {
            path = VirtualPath::dir_name(&path);

            if let Some(found) = self.inclusive_ancestors_of_subtree_roots.get(path.value()) {
                return !found.contained_as_subtree_root;
            }
        }

        true
    }

    /// Returns true and inserts the subtree induced by `subtree_root` if the
    /// subtree is disjoint with all subtrees in the container.
    ///
    /// # Panics
    ///
    /// Panics if an ancestor of the new root is itself a subtree root. The
    /// disjointness check above rules that out, as the C++ `CHECK` does.
    pub fn insert(&mut self, subtree_root: &FilePath) -> bool {
        let normalized_subtree_root = VirtualPath::get_normalized_file_path(subtree_root);

        if !self.is_disjoint_with(subtree_root) {
            return false;
        }
        self.inclusive_ancestors_of_subtree_roots
            .insert(normalized_subtree_root.clone(), Node::new(true, 1));

        let mut path = FilePath::from_bytes(normalized_subtree_root);
        while !VirtualPath::is_root_path(&path) {
            path = VirtualPath::dir_name(&path);
            let node = self
                .inclusive_ancestors_of_subtree_roots
                .entry(path.value().to_vec())
                .or_default();
            assert!(
                !node.contained_as_subtree_root,
                "SubtreeSet: an ancestor is a subtree root"
            );
            node.number_of_subtrees_below += 1;
        }

        true
    }

    /// Erases the subtree induced by `subtree_root` from the container.
    /// Returns true if this erases the subtree.
    ///
    /// # Panics
    ///
    /// Panics where the C++ `CHECK` fails: the subtree must have no other
    /// subtree below it, and no ancestor may be a subtree root.
    pub fn erase(&mut self, subtree_root: &FilePath) -> bool {
        let normalized_subtree_root = VirtualPath::get_normalized_file_path(subtree_root);

        match self
            .inclusive_ancestors_of_subtree_roots
            .get(&normalized_subtree_root)
        {
            Some(found) if found.contained_as_subtree_root => {
                assert_eq!(
                    found.number_of_subtrees_below, 1,
                    "SubtreeSet: a subtree root has subtrees below it"
                );
            }
            _ => return false,
        }
        self.inclusive_ancestors_of_subtree_roots
            .remove(&normalized_subtree_root);

        let mut path = FilePath::from_bytes(normalized_subtree_root);
        while !VirtualPath::is_root_path(&path) {
            path = VirtualPath::dir_name(&path);

            let Some(found) = self
                .inclusive_ancestors_of_subtree_roots
                .get_mut(path.value())
            else {
                unreachable!("SubtreeSet: an ancestor of a subtree root is missing");
            };

            assert!(
                !found.contained_as_subtree_root,
                "SubtreeSet: an ancestor is a subtree root"
            );
            found.number_of_subtrees_below -= 1;
            if found.number_of_subtrees_below == 0 {
                self.inclusive_ancestors_of_subtree_roots
                    .remove(path.value());
            }
        }

        true
    }

    /// Returns the number of subtrees, which the root node counts.
    pub fn size(&self) -> usize {
        match self
            .inclusive_ancestors_of_subtree_roots
            .get(VirtualPath::ROOT)
        {
            Some(found) => found.number_of_subtrees_below,
            None => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fpl(path: &str) -> FilePath {
        FilePath::from_utf8_unsafe(path)
    }

    #[test]
    fn insert_and_erase() {
        let mut subtrees = SubtreeSet::new();

        assert_eq!(subtrees.size(), 0);
        assert!(subtrees.insert(&fpl("/a/b/c")));
        assert!(!subtrees.insert(&fpl("/a/b")));
        assert!(!subtrees.insert(&fpl("/a/b/c")));
        assert!(!subtrees.insert(&fpl("/a/b/c/d")));
        assert!(subtrees.insert(&fpl("/a/b/d")));
        assert!(!subtrees.insert(&fpl("/")));

        assert_eq!(subtrees.size(), 2);

        assert!(!subtrees.erase(&fpl("/")));
        assert!(!subtrees.erase(&fpl("/a")));
        assert!(subtrees.erase(&fpl("/a/b/c")));

        assert_eq!(subtrees.size(), 1);

        assert!(subtrees.insert(&fpl("/a/b/c/d")));

        assert_eq!(subtrees.size(), 2);
    }

    #[test]
    fn empty_and_disjoint() {
        let mut subtrees = SubtreeSet::new();
        assert!(subtrees.empty());
        assert!(subtrees.is_disjoint_with(&fpl("/x")));
        assert!(subtrees.insert(&fpl("/x/y")));
        assert!(!subtrees.empty());
        assert!(!subtrees.is_disjoint_with(&fpl("/x")));
        assert!(!subtrees.is_disjoint_with(&fpl("/x/y/z")));
        assert!(subtrees.is_disjoint_with(&fpl("/x/yy")));
        assert!(subtrees.erase(&fpl("/x/y")));
        assert!(subtrees.empty());
        assert_eq!(subtrees.size(), 0);
    }
}
