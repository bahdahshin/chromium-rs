// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/inspect/ax_tree_indexer.h`.
//!
//! The C++ class is a template over the node type, the two functions and the
//! comparison. Here the two functions are closures, and the comparison is
//! `Ord`.

use std::collections::BTreeMap;

/// `AXTreeIndexer`: gives each node of a tree its DOM id and its line index in
/// the formatted tree.
pub struct AXTreeIndexer<A, GetDomId, GetChildren>
where
    A: Ord + Clone,
    GetDomId: Fn(&A) -> String,
    GetChildren: Fn(&A) -> Vec<A>,
{
    get_dom_id: GetDomId,
    get_children: GetChildren,
    node_to_identifier: BTreeMap<A, NodeIdentifier>,
}

/// The line index and the DOM id of one node.
#[derive(Clone, Debug, PartialEq, Eq)]
struct NodeIdentifier {
    line_index: String,
    id: String,
}

impl<A, GetDomId, GetChildren> AXTreeIndexer<A, GetDomId, GetChildren>
where
    A: Ord + Clone,
    GetDomId: Fn(&A) -> String,
    GetChildren: Fn(&A) -> Vec<A>,
{
    /// Indexes the tree below `node`, which gets the id `document`.
    pub fn new(node: A, get_dom_id: GetDomId, get_children: GetChildren) -> Self {
        let mut indexer = Self {
            get_dom_id,
            get_children,
            node_to_identifier: BTreeMap::new(),
        };
        let mut counter = 0;
        indexer.build(&node, &mut counter);
        indexer
    }

    /// `IndexBy(node)`: the line index of `node`, or `:unknown` if the node is
    /// not in the tree.
    pub fn index_by(&self, node: &A) -> String {
        match self.node_to_identifier.get(node) {
            Some(identifier) => identifier.line_index.clone(),
            None => ":unknown".to_string(),
        }
    }

    /// `NodeBy(identifier)`: the node whose line index or DOM id is
    /// `identifier`, in key order. The C++ gives a default node when there is
    /// none, and this gives `None`.
    pub fn node_by(&self, identifier: &str) -> Option<A> {
        self.node_to_identifier
            .iter()
            .find(|(_, item)| item.line_index == identifier || item.id == identifier)
            .map(|(node, _)| node.clone())
    }

    /// `Build(node, counter)`: numbers `node` and, below it, its children in
    /// order.
    fn build(&mut self, node: &A, counter: &mut i32) {
        let id = if *counter == 0 {
            "document".to_string()
        } else {
            (self.get_dom_id)(node)
        };
        *counter += 1;
        let line_index = format!(":{counter}");
        // `std::map::insert` keeps an entry that is already there, so the
        // first identifier of a node stays.
        self.node_to_identifier
            .entry(node.clone())
            .or_insert(NodeIdentifier { line_index, id });
        for child in (self.get_children)(node) {
            self.build(&child, counter);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    // A tree given as a map from a node to its children.
    fn children_of(tree: &BTreeMap<u32, Vec<u32>>, node: &u32) -> Vec<u32> {
        tree.get(node).cloned().unwrap_or_default()
    }

    #[test]
    fn numbers_nodes_in_preorder() {
        let tree = BTreeMap::from([(1, vec![2, 3]), (2, vec![4])]);
        let indexer = AXTreeIndexer::new(
            1u32,
            |node| format!("id{node}"),
            |node| children_of(&tree, node),
        );
        assert_eq!(indexer.index_by(&1), ":1");
        assert_eq!(indexer.index_by(&2), ":2");
        assert_eq!(indexer.index_by(&4), ":3");
        assert_eq!(indexer.index_by(&3), ":4");
        assert_eq!(indexer.index_by(&99), ":unknown");
        assert_eq!(indexer.node_by(":3"), Some(4));
        assert_eq!(indexer.node_by("id3"), Some(3));
        assert_eq!(indexer.node_by("missing"), None);
    }

    #[test]
    fn root_is_document() {
        let indexer = AXTreeIndexer::new(7u32, |node| format!("id{node}"), |_| Vec::new());
        assert_eq!(indexer.node_by("document"), Some(7));
        assert_eq!(indexer.index_by(&7), ":1");
    }
}
