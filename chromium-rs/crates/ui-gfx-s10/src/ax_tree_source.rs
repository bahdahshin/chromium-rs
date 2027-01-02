// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/accessibility/ax_tree_source.h`: the interface that an accessibility
//! tree exposes to a tree walker. The node type is a handle, chosen by the
//! implementation, and the tree data and node data are the types of the
//! serialized tree.

use ui_color_s1::ax_node_id_forward::AXNodeID;

/// `ToString` of the serialized node data, which `GetDebugString` uses.
pub trait AXNodeDataToString {
    /// The text of the node data, as `ui::AXNodeData::ToString` gives it.
    fn to_string_cc(&self) -> String;
}

/// `ui::AXTreeSource<AXNodeSource, AXTreeDataType, AXNodeDataType>`.
///
/// `EnsureGetFromId` is a provided method that fails when `GetFromId` returns
/// the null node.
pub trait AXTreeSource {
    /// The handle that names a node of the tree. `GetNull` is the value that
    /// `is_null` returns true for.
    type AXNodeSource: Clone;
    /// The data of the tree as a whole.
    type AXTreeDataType;
    /// The serialized data of one node.
    type AXNodeDataType: Default;

    /// `GetTreeData`: fills in the tree data and returns true when the tree
    /// has data.
    fn get_tree_data(&self, data: &mut Self::AXTreeDataType) -> bool;

    /// `GetRoot`.
    fn get_root(&self) -> Self::AXNodeSource;

    /// `GetFromId`: the node with the given ID, or the null node.
    fn get_from_id(&self, id: AXNodeID) -> Self::AXNodeSource;

    /// `EnsureGetFromId`.
    ///
    /// # Panics
    ///
    /// Panics when no node has the ID, as the C++ `CHECK` does.
    fn ensure_get_from_id(&self, id: AXNodeID) -> Self::AXNodeSource {
        let node = self.get_from_id(id);
        assert!(self.is_node_non_null(&node), "node with id {id} not found");
        node
    }

    /// The truth value of `CHECK(node)` in C++: false for the null node.
    fn is_node_non_null(&self, node: &Self::AXNodeSource) -> bool;

    /// `GetId`.
    fn get_id(&self, node: Self::AXNodeSource) -> AXNodeID;

    /// `CacheChildrenIfNeeded`.
    fn cache_children_if_needed(&mut self, node: Self::AXNodeSource);

    /// `GetChildCount`.
    fn get_child_count(&self, node: Self::AXNodeSource) -> usize;

    /// `ChildAt`.
    fn child_at(&self, node: Self::AXNodeSource, index: usize) -> Self::AXNodeSource;

    /// `ClearChildCache`.
    fn clear_child_cache(&mut self, node: Self::AXNodeSource);

    /// `GetParent`.
    fn get_parent(&self, node: Self::AXNodeSource) -> Self::AXNodeSource;

    /// `IsIgnored`.
    fn is_ignored(&self, node: Self::AXNodeSource) -> bool;

    /// `IsEqual`.
    fn is_equal(&self, node1: Self::AXNodeSource, node2: Self::AXNodeSource) -> bool;

    /// `GetNull`: the null node.
    fn get_null(&self) -> Self::AXNodeSource;

    /// `SerializeNode`: writes the data of the node into `out_data`.
    fn serialize_node(&self, node: Self::AXNodeSource, out_data: &mut Self::AXNodeDataType);

    /// `GetDebugString`: the serialized node, as text, from the node data's
    /// `ToString`.
    fn get_debug_string(&self, node: Self::AXNodeSource) -> String
    where
        Self::AXNodeDataType: AXNodeDataToString,
    {
        let mut node_data = Self::AXNodeDataType::default();
        self.serialize_node(node, &mut node_data);
        node_data.to_string_cc()
    }
}
