// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/uuid_index.h`: a set of bookmark
//! nodes, found by their UUID.
//!
//! The C++ `absl::flat_hash_set` is replaced by a `HashMap` from the UUID to
//! the node. Like the set, it holds at most one node per UUID, and an insert of
//! a UUID that is already there does nothing.

use std::collections::HashMap;
use std::rc::Rc;

use crate::base_uuid::Uuid;
use crate::bookmark_node::BookmarkNode;

/// `NodeUuidEquality`: compares nodes and UUIDs by UUID.
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeUuidEquality;

impl NodeUuidEquality {
    /// `operator()(n1, n2)`.
    pub fn equal_nodes(n1: &BookmarkNode, n2: &BookmarkNode) -> bool {
        n1.uuid() == n2.uuid()
    }

    /// `operator()(n1, uuid2)`.
    pub fn equal_node_and_uuid(n1: &BookmarkNode, uuid2: &Uuid) -> bool {
        n1.uuid() == *uuid2
    }

    /// `operator()(uuid1, n2)`.
    pub fn equal_uuid_and_node(uuid1: &Uuid, n2: &BookmarkNode) -> bool {
        *uuid1 == n2.uuid()
    }
}

/// `UuidIndex`: the nodes, by UUID.
#[derive(Debug, Default)]
pub struct UuidIndex {
    nodes: HashMap<Uuid, Rc<BookmarkNode>>,
}

impl UuidIndex {
    /// An empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts `node` if no node with its UUID is in the index. Returns true
    /// if it was inserted.
    pub fn insert(&mut self, node: Rc<BookmarkNode>) -> bool {
        match self.nodes.entry(node.uuid()) {
            std::collections::hash_map::Entry::Occupied(_) => false,
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(node);
                true
            }
        }
    }

    /// Returns the node with `uuid`, if any.
    pub fn find(&self, uuid: &Uuid) -> Option<&Rc<BookmarkNode>> {
        self.nodes.get(uuid)
    }

    /// Returns true if a node with `uuid` is in the index.
    pub fn contains(&self, uuid: &Uuid) -> bool {
        self.nodes.contains_key(uuid)
    }

    /// Removes the node with `uuid`. Returns true if there was one.
    pub fn erase(&mut self, uuid: &Uuid) -> bool {
        self.nodes.remove(uuid).is_some()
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
