// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/public/graph/node_data_describer.h`.
//!
//! The node classes (`FrameNode`, `PageNode`, ...) are not in any crate, so
//! the interface takes them as associated types that the implementor names.

use std::marker::PhantomData;

use chromium_base::value::Dict;

/// A node of any type, for `NodeDataDescriber::describe_node_data`. The C++
/// overloads of `DescribeNodeData` pick the type of the argument; here the
/// caller wraps the node in the matching variant.
pub enum NodeRef<'a, D: NodeDataDescriber + ?Sized> {
    /// `FrameNode`.
    Frame(&'a D::FrameNode),
    /// `PageNode`.
    Page(&'a D::PageNode),
    /// `ProcessNode`.
    Process(&'a D::ProcessNode),
    /// `SystemNode`.
    System(&'a D::SystemNode),
    /// `WorkerNode`.
    Worker(&'a D::WorkerNode),
}

/// `NodeDataDescriber`: decodes node-private data into a dictionary for
/// display.
pub trait NodeDataDescriber {
    /// The frame node class.
    type FrameNode: ?Sized;
    /// The page node class.
    type PageNode: ?Sized;
    /// The process node class.
    type ProcessNode: ?Sized;
    /// The system node class.
    type SystemNode: ?Sized;
    /// The worker node class.
    type WorkerNode: ?Sized;

    /// `DescribeFrameNodeData`.
    fn describe_frame_node_data(&self, node: &Self::FrameNode) -> Dict;

    /// `DescribePageNodeData`.
    fn describe_page_node_data(&self, node: &Self::PageNode) -> Dict;

    /// `DescribeProcessNodeData`.
    fn describe_process_node_data(&self, node: &Self::ProcessNode) -> Dict;

    /// `DescribeSystemNodeData`.
    fn describe_system_node_data(&self, node: &Self::SystemNode) -> Dict;

    /// `DescribeWorkerNodeData`.
    fn describe_worker_node_data(&self, node: &Self::WorkerNode) -> Dict;

    /// `DescribeNodeData`: calls the typed method for the node's type.
    fn describe_node_data(&self, node: NodeRef<'_, Self>) -> Dict
    where
        Self: Sized,
    {
        match node {
            NodeRef::Frame(node) => self.describe_frame_node_data(node),
            NodeRef::Page(node) => self.describe_page_node_data(node),
            NodeRef::Process(node) => self.describe_process_node_data(node),
            NodeRef::System(node) => self.describe_system_node_data(node),
            NodeRef::Worker(node) => self.describe_worker_node_data(node),
        }
    }
}

/// `NodeDataDescriberDefaultImpl`: a describer without state, which returns an
/// empty dictionary for every node, as the C++ `.cc` does
/// (`components/performance_manager/graph/node_data_describer.cc`).
///
/// The node classes are not in any crate, so the describer names them with the
/// type parameters `F` (frame), `P` (page), `Pr` (process), `S` (system) and
/// `W` (worker). Each may be any type, including an unsized one.
pub struct NodeDataDescriberDefaultImpl<F: ?Sized, P: ?Sized, Pr: ?Sized, S: ?Sized, W: ?Sized>(
    PhantomData<NodeTypes<F, P, Pr, S, W>>,
);

/// The node types of a describer, as a function type so that `PhantomData`
/// does not own them.
type NodeTypes<F, P, Pr, S, W> = fn(&F, &P, &Pr, &S, &W);

impl<F: ?Sized, P: ?Sized, Pr: ?Sized, S: ?Sized, W: ?Sized>
    NodeDataDescriberDefaultImpl<F, P, Pr, S, W>
{
    /// `NodeDataDescriberDefaultImpl()`.
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<F: ?Sized, P: ?Sized, Pr: ?Sized, S: ?Sized, W: ?Sized> Default
    for NodeDataDescriberDefaultImpl<F, P, Pr, S, W>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<F: ?Sized, P: ?Sized, Pr: ?Sized, S: ?Sized, W: ?Sized> NodeDataDescriber
    for NodeDataDescriberDefaultImpl<F, P, Pr, S, W>
{
    type FrameNode = F;
    type PageNode = P;
    type ProcessNode = Pr;
    type SystemNode = S;
    type WorkerNode = W;

    fn describe_frame_node_data(&self, _node: &F) -> Dict {
        Dict::new()
    }

    fn describe_page_node_data(&self, _node: &P) -> Dict {
        Dict::new()
    }

    fn describe_process_node_data(&self, _node: &Pr) -> Dict {
        Dict::new()
    }

    fn describe_system_node_data(&self, _node: &S) -> Dict {
        Dict::new()
    }

    fn describe_worker_node_data(&self, _node: &W) -> Dict {
        Dict::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FrameNode;
    struct PageNode;
    struct ProcessNode;
    struct SystemNode;
    struct WorkerNode;

    type Describer =
        NodeDataDescriberDefaultImpl<FrameNode, PageNode, ProcessNode, SystemNode, WorkerNode>;

    #[test]
    fn default_impl_describes_every_node_as_an_empty_dict() {
        let describer = Describer::new();
        assert!(describer.describe_frame_node_data(&FrameNode).is_empty());
        assert!(describer.describe_page_node_data(&PageNode).is_empty());
        assert!(describer
            .describe_process_node_data(&ProcessNode)
            .is_empty());
        assert!(describer.describe_system_node_data(&SystemNode).is_empty());
        assert!(describer.describe_worker_node_data(&WorkerNode).is_empty());
    }

    #[test]
    fn default_impl_describe_node_data_dispatches_by_type() {
        let describer = Describer::default();
        assert!(describer
            .describe_node_data(NodeRef::Frame(&FrameNode))
            .is_empty());
        assert!(describer
            .describe_node_data(NodeRef::Page(&PageNode))
            .is_empty());
        assert!(describer
            .describe_node_data(NodeRef::Process(&ProcessNode))
            .is_empty());
        assert!(describer
            .describe_node_data(NodeRef::System(&SystemNode))
            .is_empty());
        assert!(describer
            .describe_node_data(NodeRef::Worker(&WorkerNode))
            .is_empty());
    }
}
