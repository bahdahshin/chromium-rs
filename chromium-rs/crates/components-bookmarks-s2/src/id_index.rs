// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/id_index.h`: a set of bookmark nodes,
//! found by their integer ID.
//!
//! The C++ `absl::flat_hash_set` is replaced by a `HashMap` from the ID to the
//! node. Like the set, it holds at most one node per ID, and an insert of an
//! ID that is already there does nothing. `NodeIdHash` is not ported: the
//! `HashMap` hashes the IDs itself, and the order of the iteration is not part
//! of the C++ contract.

use std::collections::HashMap;
use std::rc::Rc;

use crate::bookmark_node::BookmarkNode;

/// `NodeIdEquality`: compares nodes and IDs by integer ID.
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeIdEquality;

impl NodeIdEquality {
    /// `operator()(n1, n2)`.
    pub fn equal_nodes(n1: &BookmarkNode, n2: &BookmarkNode) -> bool {
        n1.id() == n2.id()
    }

    /// `operator()(n1, id2)`.
    pub fn equal_node_and_id(n1: &BookmarkNode, id2: i64) -> bool {
        n1.id() == id2
    }

    /// `operator()(id1, n2)`.
    pub fn equal_id_and_node(id1: i64, n2: &BookmarkNode) -> bool {
        id1 == n2.id()
    }
}

/// `IdIndex`: the nodes, by ID.
#[derive(Debug, Default)]
pub struct IdIndex {
    nodes: HashMap<i64, Rc<BookmarkNode>>,
}

impl IdIndex {
    /// An empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts `node` if no node with its ID is in the index. Returns true if
    /// it was inserted.
    pub fn insert(&mut self, node: Rc<BookmarkNode>) -> bool {
        match self.nodes.entry(node.id()) {
            std::collections::hash_map::Entry::Occupied(_) => false,
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(node);
                true
            }
        }
    }

    /// Returns the node with `id`, if any.
    pub fn find(&self, id: i64) -> Option<&Rc<BookmarkNode>> {
        self.nodes.get(&id)
    }

    /// Returns true if a node with `id` is in the index.
    pub fn contains(&self, id: i64) -> bool {
        self.nodes.contains_key(&id)
    }

    /// Removes the node with `id`. Returns true if there was one.
    pub fn erase(&mut self, id: i64) -> bool {
        self.nodes.remove(&id).is_some()
    }

    /// The number of nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// True if there are no nodes.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The nodes, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = &Rc<BookmarkNode>> {
        self.nodes.values()
    }
}
