// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/resource_attribution/graph_change.{h,cc}`.
//!
//! `performance_manager::Node` and `performance_manager::ProcessNode` are in no
//! crate, so the nodes are type parameters `N` and `P`. The C++ raw pointers may
//! be null, so they are `Option<&N>` and `Option<&P>`.
//!
//! `base::Process::Priority` is in no crate either, so it is
//! [`ProcessPriority`], with the values of `base/process/process.h`.

use url_s3::origin::Origin;

/// `base::Process::Priority`, with the values of `base/process/process.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ProcessPriority {
    /// `kBestEffort`: the lowest priority. `kMinValue` is the same value.
    BestEffort = 0,
    /// `kUserVisible`.
    UserVisible = 1,
    /// `kUserBlocking`: the highest priority. `kMaxValue` is the same value.
    UserBlocking = 2,
}

/// `resource_attribution::NoGraphChange`: a change that has no effect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoGraphChange;

/// `resource_attribution::GraphChangeUpdateOrigin`: a node changed its origin.
pub struct GraphChangeUpdateOrigin<'a, N: ?Sized> {
    /// The node that changed. `None` if the C++ pointer is null.
    pub node: Option<&'a N>,
    /// The origin before the change, if there was one.
    pub previous_origin: Option<Origin>,
}

impl<'a, N: ?Sized> GraphChangeUpdateOrigin<'a, N> {
    /// `GraphChangeUpdateOrigin(const Node* node, std::optional<url::Origin>
    /// previous_origin)`.
    pub fn new(node: Option<&'a N>, previous_origin: Option<Origin>) -> Self {
        Self {
            node,
            previous_origin,
        }
    }
}

impl<N: ?Sized> Clone for GraphChangeUpdateOrigin<'_, N> {
    fn clone(&self) -> Self {
        Self {
            node: self.node,
            previous_origin: self.previous_origin.clone(),
        }
    }
}

impl<N: ?Sized> std::fmt::Debug for GraphChangeUpdateOrigin<'_, N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphChangeUpdateOrigin")
            .field("node_is_set", &self.node.is_some())
            .field("previous_origin", &self.previous_origin)
            .finish()
    }
}

/// `resource_attribution::GraphChangeUpdateProcessPriority`: a process changed
/// its priority.
pub struct GraphChangeUpdateProcessPriority<'a, P: ?Sized> {
    /// The process node. `None` if the C++ pointer is null.
    pub process_node: Option<&'a P>,
    /// The priority before the change.
    pub previous_priority: ProcessPriority,
}

impl<P: ?Sized> Clone for GraphChangeUpdateProcessPriority<'_, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P: ?Sized> Copy for GraphChangeUpdateProcessPriority<'_, P> {}

impl<'a, P: ?Sized> GraphChangeUpdateProcessPriority<'a, P> {
    /// `GraphChangeUpdateProcessPriority(const ProcessNode*, Priority)`.
    pub fn new(process_node: Option<&'a P>, previous_priority: ProcessPriority) -> Self {
        Self {
            process_node,
            previous_priority,
        }
    }
}

/// `resource_attribution::GraphChange`: one of the changes of the graph.
pub enum GraphChange<'a, N: ?Sized, P: ?Sized> {
    /// `NoGraphChange`.
    NoGraphChange(NoGraphChange),
    /// `GraphChangeUpdateOrigin`.
    UpdateOrigin(GraphChangeUpdateOrigin<'a, N>),
    /// `GraphChangeUpdateProcessPriority`.
    UpdateProcessPriority(GraphChangeUpdateProcessPriority<'a, P>),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A node of the test graph.
    struct Node {
        name: &'static str,
    }

    #[test]
    fn origin_change_keeps_the_node_and_the_previous_origin() {
        let node = Node { name: "frame" };
        let origin = Origin::default();
        let change: GraphChange<'_, Node, Node> = GraphChange::UpdateOrigin(
            GraphChangeUpdateOrigin::new(Some(&node), Some(origin.clone())),
        );
        let GraphChange::UpdateOrigin(update) = change else {
            panic!("the change is an origin update");
        };
        assert_eq!(update.node.map(|node| node.name), Some("frame"));
        assert_eq!(update.previous_origin, Some(origin));
    }

    #[test]
    fn origin_change_without_previous_origin_or_node() {
        let update: GraphChangeUpdateOrigin<'_, Node> = GraphChangeUpdateOrigin::new(None, None);
        assert!(update.node.is_none());
        assert!(update.previous_origin.is_none());
        let copy = update.clone();
        assert!(copy.node.is_none());
    }

    #[test]
    fn priority_change_keeps_the_process_and_the_previous_priority() {
        let process = Node { name: "process" };
        let update =
            GraphChangeUpdateProcessPriority::new(Some(&process), ProcessPriority::UserVisible);
        let change: GraphChange<'_, Node, Node> = GraphChange::UpdateProcessPriority(update);
        let GraphChange::UpdateProcessPriority(update) = change else {
            panic!("the change is a priority update");
        };
        assert_eq!(update.process_node.map(|p| p.name), Some("process"));
        assert_eq!(update.previous_priority, ProcessPriority::UserVisible);
    }

    #[test]
    fn priority_values_and_order() {
        // The values of `base::Process::Priority`.
        assert_eq!(ProcessPriority::BestEffort as i32, 0);
        assert_eq!(ProcessPriority::UserVisible as i32, 1);
        assert_eq!(ProcessPriority::UserBlocking as i32, 2);
        assert!(ProcessPriority::BestEffort < ProcessPriority::UserBlocking);
    }

    #[test]
    fn no_graph_change_is_a_unit_value() {
        let change: GraphChange<'_, Node, Node> = GraphChange::NoGraphChange(NoGraphChange);
        assert!(matches!(change, GraphChange::NoGraphChange(NoGraphChange)));
    }
}
