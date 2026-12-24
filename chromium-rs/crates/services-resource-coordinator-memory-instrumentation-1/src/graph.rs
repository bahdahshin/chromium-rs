// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Graph of processed memory dumps, one graph per process and one for the
//! shared memory space. Port of `graph.h` and `graph.cc`.
//!
//! The C++ code uses raw pointers between nodes and edges, owned by an arena.
//! Here the arena is a pair of vectors, and nodes, edges and processes are
//! referred to by index. Ids are only created by a [`GlobalDumpGraph`] and
//! stay valid for that graph, because nodes and edges are never removed.

use std::collections::{BTreeMap, BTreeSet};

/// `base::ProcessId` (`pid_t` on Linux).
pub type ProcessId = i32;

/// `base::kNullProcessId`.
pub const NULL_PROCESS_ID: ProcessId = 0;

/// `base::trace_event::MemoryAllocatorDumpGuid`. A guid of 0 is "empty".
pub type MemoryAllocatorDumpGuid = u64;

/// Index of a node in a [`GlobalDumpGraph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(usize);

/// Index of an edge in a [`GlobalDumpGraph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeId(usize);

/// Index of a process graph in a [`GlobalDumpGraph`]. The shared memory graph
/// is also a process graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessRef(usize);

/// `GlobalDumpGraph::Node::Entry::ScalarUnits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarUnits {
    Objects,
    Bytes,
}

/// Auxiliary data about a node, stored under a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// C++ type `kUInt64`: a scalar with units.
    Scalar { units: ScalarUnits, value: u64 },
    /// C++ type `kString`.
    String(String),
}

impl Entry {
    /// The units of a scalar. A string entry reports `Objects`, as the C++
    /// constructor for string entries does.
    pub fn units(&self) -> ScalarUnits {
        match self {
            Entry::Scalar { units, .. } => *units,
            Entry::String(_) => ScalarUnits::Objects,
        }
    }

    /// The integer value. A string entry reports 0, as in C++.
    pub fn value_uint64(&self) -> u64 {
        match self {
            Entry::Scalar { value, .. } => *value,
            Entry::String(_) => 0,
        }
    }

    /// The string value. A scalar entry reports "", as in C++.
    pub fn value_string(&self) -> &str {
        match self {
            Entry::Scalar { .. } => "",
            Entry::String(value) => value,
        }
    }
}

/// An ownership edge: `source` owns `target`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    source: NodeId,
    target: NodeId,
    priority: i32,
}

impl Edge {
    pub fn source(&self) -> NodeId {
        self.source
    }

    pub fn target(&self) -> NodeId {
        self.target
    }

    pub fn priority(&self) -> i32 {
        self.priority
    }
}

/// A node of a dump graph. Its path is the chain of child names from the
/// process root.
#[derive(Clone, Debug)]
pub struct Node {
    process: ProcessRef,
    parent: Option<NodeId>,
    guid: MemoryAllocatorDumpGuid,
    entries: BTreeMap<String, Entry>,
    children: BTreeMap<String, NodeId>,
    explicit: bool,
    weak: bool,
    not_owning_sub_size: u64,
    not_owned_sub_size: u64,
    owned_coefficient: f64,
    owning_coefficient: f64,
    cumulative_owned_coefficient: f64,
    cumulative_owning_coefficient: f64,
    owns_edge: Option<EdgeId>,
    owned_by_edges: Vec<EdgeId>,
}

impl Node {
    fn new(process: ProcessRef, parent: Option<NodeId>) -> Self {
        Node {
            process,
            parent,
            guid: 0,
            entries: BTreeMap::new(),
            children: BTreeMap::new(),
            explicit: false,
            weak: false,
            not_owning_sub_size: 0,
            not_owned_sub_size: 0,
            // The coefficients start at 1, as in the C++ class.
            owned_coefficient: 1.0,
            owning_coefficient: 1.0,
            cumulative_owned_coefficient: 1.0,
            cumulative_owning_coefficient: 1.0,
            owns_edge: None,
            owned_by_edges: Vec::new(),
        }
    }

    /// The process graph this node belongs to.
    pub fn process(&self) -> ProcessRef {
        self.process
    }

    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    pub fn is_weak(&self) -> bool {
        self.weak
    }

    pub fn set_weak(&mut self, weak: bool) {
        self.weak = weak;
    }

    pub fn is_explicit(&self) -> bool {
        self.explicit
    }

    pub fn set_explicit(&mut self, explicit: bool) {
        self.explicit = explicit;
    }

    pub fn not_owned_sub_size(&self) -> u64 {
        self.not_owned_sub_size
    }

    /// Adds with wrap-around, as the C++ `uint64_t` addition does.
    pub fn add_not_owned_sub_size(&mut self, addition: u64) {
        self.not_owned_sub_size = self.not_owned_sub_size.wrapping_add(addition);
    }

    pub fn not_owning_sub_size(&self) -> u64 {
        self.not_owning_sub_size
    }

    /// Adds with wrap-around, as the C++ `uint64_t` addition does.
    pub fn add_not_owning_sub_size(&mut self, addition: u64) {
        self.not_owning_sub_size = self.not_owning_sub_size.wrapping_add(addition);
    }

    pub fn owned_coefficient(&self) -> f64 {
        self.owned_coefficient
    }

    pub fn set_owned_coefficient(&mut self, value: f64) {
        self.owned_coefficient = value;
    }

    pub fn owning_coefficient(&self) -> f64 {
        self.owning_coefficient
    }

    pub fn set_owning_coefficient(&mut self, value: f64) {
        self.owning_coefficient = value;
    }

    pub fn cumulative_owned_coefficient(&self) -> f64 {
        self.cumulative_owned_coefficient
    }

    pub fn set_cumulative_owned_coefficient(&mut self, value: f64) {
        self.cumulative_owned_coefficient = value;
    }

    pub fn cumulative_owning_coefficient(&self) -> f64 {
        self.cumulative_owning_coefficient
    }

    pub fn set_cumulative_owning_coefficient(&mut self, value: f64) {
        self.cumulative_owning_coefficient = value;
    }

    pub fn guid(&self) -> MemoryAllocatorDumpGuid {
        self.guid
    }

    pub fn set_guid(&mut self, guid: MemoryAllocatorDumpGuid) {
        self.guid = guid;
    }

    /// The edge where this node is the owner, if any.
    pub fn owns_edge(&self) -> Option<EdgeId> {
        self.owns_edge
    }

    /// Edges where this node is owned, in the order they were added.
    pub fn owned_by_edges(&self) -> &[EdgeId] {
        &self.owned_by_edges
    }

    pub fn children(&self) -> &BTreeMap<String, NodeId> {
        &self.children
    }

    pub fn entries(&self) -> &BTreeMap<String, Entry> {
        &self.entries
    }

    /// The direct child with the given name, if any.
    pub fn get_child(&self, name: &str) -> Option<NodeId> {
        self.children.get(name).copied()
    }

    /// Adds the child under `name`. An existing child with that name is kept,
    /// as C++ `std::map::emplace` does.
    pub fn insert_child(&mut self, name: &str, node: NodeId) {
        self.children.entry(name.to_owned()).or_insert(node);
    }

    /// Adds a scalar entry. An existing entry with that name is kept, as
    /// C++ `std::map::emplace` does.
    pub fn add_entry_scalar(&mut self, name: &str, units: ScalarUnits, value: u64) {
        self.entries
            .entry(name.to_owned())
            .or_insert(Entry::Scalar { units, value });
    }

    /// Adds a string entry. An existing entry with that name is kept.
    pub fn add_entry_string(&mut self, name: &str, value: &str) {
        self.entries
            .entry(name.to_owned())
            .or_insert_with(|| Entry::String(value.to_owned()));
    }
}

/// A graph of dumps for each process, and for the shared memory space. The
/// graph owns all its nodes and edges.
#[derive(Debug)]
pub struct GlobalDumpGraph {
    nodes: Vec<Node>,
    // Stored in the order added. The C++ forward_list puts the newest first,
    // and `edges()` reverses this to match.
    edges: Vec<Edge>,
    processes: Vec<Process>,
    nodes_by_guid: BTreeMap<MemoryAllocatorDumpGuid, NodeId>,
    shared_memory_graph: ProcessRef,
    process_dump_graphs: BTreeMap<ProcessId, ProcessRef>,
}

/// A process graph: its pid and the root node of its tree.
#[derive(Debug)]
struct Process {
    pid: ProcessId,
    root: NodeId,
}

impl Default for GlobalDumpGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl GlobalDumpGraph {
    pub fn new() -> Self {
        let mut graph = GlobalDumpGraph {
            nodes: Vec::new(),
            edges: Vec::new(),
            processes: Vec::new(),
            nodes_by_guid: BTreeMap::new(),
            // Set below, once the process exists.
            shared_memory_graph: ProcessRef(0),
            process_dump_graphs: BTreeMap::new(),
        };
        graph.shared_memory_graph = graph.new_process(NULL_PROCESS_ID);
        graph
    }

    /// Returns the graph for `process_id`, creating it if needed. If the pid
    /// already has a graph, that graph is returned (C++ `emplace` keeps the
    /// existing entry).
    pub fn create_graph_for_process(&mut self, process_id: ProcessId) -> ProcessRef {
        if let Some(existing) = self.process_dump_graphs.get(&process_id) {
            return *existing;
        }
        let process = self.new_process(process_id);
        self.process_dump_graphs.insert(process_id, process);
        process
    }

    /// Creates a process graph that is not in `process_dump_graphs`. The
    /// shared memory graph and the tests use these.
    fn new_process(&mut self, pid: ProcessId) -> ProcessRef {
        let process = ProcessRef(self.processes.len());
        let root = self.push_node(process, None);
        self.processes.push(Process { pid, root });
        process
    }

    fn push_node(&mut self, process: ProcessRef, parent: Option<NodeId>) -> NodeId {
        let id = NodeId(self.nodes.len());
        self.nodes.push(Node::new(process, parent));
        id
    }

    /// Adds an edge where `owner` owns `owned`. If `owner` already owns an
    /// edge, the new edge replaces it, as the C++ setter does.
    pub fn add_node_ownership_edge(&mut self, owner: NodeId, owned: NodeId, priority: i32) {
        let edge = EdgeId(self.edges.len());
        self.edges.push(Edge {
            source: owner,
            target: owned,
            priority,
        });
        self.nodes[owner.0].owns_edge = Some(edge);
        self.nodes[owned.0].owned_by_edges.push(edge);
    }

    /// Creates a child of `parent` named `name`, and returns it.
    pub fn create_child(&mut self, parent: NodeId, name: &str) -> NodeId {
        let process = self.nodes[parent.0].process;
        let child = self.push_node(process, Some(parent));
        self.nodes[parent.0].insert_child(name, child);
        child
    }

    /// True if `node` is `possible_parent` or lies below it in the tree.
    pub fn is_descendent_of(&self, node: NodeId, possible_parent: NodeId) -> bool {
        let mut current = Some(node);
        while let Some(id) = current {
            if id == possible_parent {
                return true;
            }
            current = self.nodes[id.0].parent;
        }
        false
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0]
    }

    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id.0]
    }

    pub fn edge(&self, id: EdgeId) -> &Edge {
        &self.edges[id.0]
    }

    /// All edges, newest first, as the C++ `edges()` list does.
    pub fn edges(&self) -> impl Iterator<Item = &Edge> {
        self.edges.iter().rev()
    }

    pub fn nodes_by_guid(&self) -> &BTreeMap<MemoryAllocatorDumpGuid, NodeId> {
        &self.nodes_by_guid
    }

    pub fn shared_memory_graph(&self) -> ProcessRef {
        self.shared_memory_graph
    }

    pub fn process_dump_graphs(&self) -> &BTreeMap<ProcessId, ProcessRef> {
        &self.process_dump_graphs
    }

    pub fn process_pid(&self, process: ProcessRef) -> ProcessId {
        self.processes[process.0].pid
    }

    pub fn process_root(&self, process: ProcessRef) -> NodeId {
        self.processes[process.0].root
    }

    /// Creates the node at `path` in `process` and marks it explicit. Missing
    /// nodes on the way are created. An empty path segment is skipped, as
    /// C++ `StringTokenizer` skips empty tokens by default.
    pub fn process_create_node(
        &mut self,
        process: ProcessRef,
        guid: MemoryAllocatorDumpGuid,
        path: &str,
        weak: bool,
    ) -> NodeId {
        let mut current = self.processes[process.0].root;
        for key in path.split('/').filter(|key| !key.is_empty()) {
            let parent = current;
            current = match self.nodes[parent.0].get_child(key) {
                Some(child) => child,
                None => {
                    let child = self.push_node(process, Some(parent));
                    self.nodes[parent.0].insert_child(key, child);
                    child
                }
            };
        }

        // The final node gets the given weakness, and is explicit.
        let node = &mut self.nodes[current.0];
        node.weak = weak;
        node.explicit = true;
        node.guid = guid;

        // A guid of 0 is empty, and is not indexed. The first node with a
        // guid keeps it in the index.
        if guid != 0 {
            self.nodes_by_guid.entry(guid).or_insert(current);
        }
        current
    }

    /// The node at `path` in `process`, or None if it does not exist.
    pub fn process_find_node(&self, process: ProcessRef, path: &str) -> Option<NodeId> {
        let mut current = self.processes[process.0].root;
        for key in path.split('/').filter(|key| !key.is_empty()) {
            current = self.nodes[current.0].get_child(key)?;
        }
        Some(current)
    }

    /// Roots in visiting order: process graphs from the highest pid down,
    /// then the shared memory graph.
    fn root_nodes(&self) -> Vec<NodeId> {
        let mut roots = Vec::new();
        for process in self.process_dump_graphs.values().rev() {
            roots.push(self.processes[process.0].root);
        }
        roots.push(self.processes[self.shared_memory_graph.0].root);
        roots
    }

    /// Yields nodes so that each node comes after its parent and after the
    /// nodes it is owned by.
    pub fn visit_in_depth_first_pre_order(&self) -> PreOrderIterator<'_> {
        PreOrderIterator {
            graph: self,
            to_visit: self.root_nodes(),
            visited: BTreeSet::new(),
        }
    }

    /// Yields nodes so that each node comes after its children and after the
    /// nodes that own it.
    pub fn visit_in_depth_first_post_order(&self) -> PostOrderIterator<'_> {
        PostOrderIterator {
            graph: self,
            to_visit: self.root_nodes(),
            visited: BTreeSet::new(),
            path: Vec::new(),
        }
    }
}

/// Depth-first pre-order walk. See
/// [`GlobalDumpGraph::visit_in_depth_first_pre_order`].
#[derive(Debug)]
pub struct PreOrderIterator<'a> {
    graph: &'a GlobalDumpGraph,
    to_visit: Vec<NodeId>,
    visited: BTreeSet<NodeId>,
}

impl Iterator for PreOrderIterator<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        while let Some(node_id) = self.to_visit.pop() {
            // A node that was already visited is not visited again.
            if self.visited.contains(&node_id) {
                continue;
            }
            let node = self.graph.node(node_id);

            // Wait until the node that this node owns has been visited. The
            // node is dropped here. It is pushed again when that node is
            // visited, because the owned node's owners are pushed then.
            if let Some(edge) = node.owns_edge {
                let target = self.graph.edge(edge).target;
                if !self.visited.contains(&target) {
                    continue;
                }
            }

            // Wait until the parent has been visited.
            if let Some(parent) = node.parent {
                if !self.visited.contains(&parent) {
                    continue;
                }
            }

            // Push children last to first, so the first child is popped first.
            for &child in node.children.values().rev() {
                self.to_visit.push(child);
            }

            // Push owners, in the same way as the children.
            for &edge in node.owned_by_edges.iter().rev() {
                let source = self.graph.edge(edge).source;
                self.to_visit.push(source);
            }

            self.visited.insert(node_id);
            return Some(node_id);
        }
        None
    }
}

/// Depth-first post-order walk. See
/// [`GlobalDumpGraph::visit_in_depth_first_post_order`].
#[derive(Debug)]
pub struct PostOrderIterator<'a> {
    graph: &'a GlobalDumpGraph,
    to_visit: Vec<NodeId>,
    visited: BTreeSet<NodeId>,
    path: Vec<NodeId>,
}

impl Iterator for PostOrderIterator<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        while let Some(node_id) = self.to_visit.pop() {
            // A node that was already visited is not visited again.
            if self.visited.contains(&node_id) {
                continue;
            }

            // The node is at the top of the path. Its children and owners
            // have all been visited, so it is done.
            if self.path.last() == Some(&node_id) {
                self.visited.insert(node_id);
                self.path.pop();
                return Some(node_id);
            }

            // The C++ code checks here that the node is not already on the
            // path, which would mean a cycle. The check is a DCHECK, so the
            // release behaviour is kept: the node is pushed again without
            // stopping. See the crate documentation.
            self.path.push(node_id);

            // Put the node back so that it is yielded after its children and
            // owners.
            self.to_visit.push(node_id);

            for &child in self.graph.node(node_id).children.values().rev() {
                self.to_visit.push(child);
            }

            for &edge in self.graph.node(node_id).owned_by_edges.iter().rev() {
                let source = self.graph.edge(edge).source;
                self.to_visit.push(source);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY_GUID: MemoryAllocatorDumpGuid = 0;

    #[test]
    fn create_container_for_process() {
        let mut global_dump_graph = GlobalDumpGraph::new();

        let dump = global_dump_graph.create_graph_for_process(10);

        assert_eq!(
            global_dump_graph.process_dump_graphs().get(&10),
            Some(&dump)
        );
    }

    #[test]
    fn add_node_ownership_edge() {
        let mut global_dump_graph = GlobalDumpGraph::new();
        let shared = global_dump_graph.shared_memory_graph();
        let owner = global_dump_graph.push_node(shared, None);
        let owned = global_dump_graph.push_node(shared, None);

        global_dump_graph.add_node_ownership_edge(owner, owned, 1);

        let edge = global_dump_graph.edges().next().copied();
        let edge = edge.expect("one edge was added");
        assert_eq!(edge.source(), owner);
        assert_eq!(edge.target(), owned);
        assert_eq!(edge.priority(), 1);
    }

    #[test]
    fn visit_in_depth_first_post_order() {
        let mut graph = GlobalDumpGraph::new();
        let process_1 = graph.create_graph_for_process(1);
        let process_2 = graph.create_graph_for_process(2);

        let c1 = graph.process_create_node(process_1, EMPTY_GUID, "c1", false);
        let c2 = graph.process_create_node(process_1, EMPTY_GUID, "c2", false);
        let c2_c1 = graph.process_create_node(process_1, EMPTY_GUID, "c2/c1", false);
        let c2_c2 = graph.process_create_node(process_1, EMPTY_GUID, "c2/c2", false);

        let c3 = graph.process_create_node(process_2, EMPTY_GUID, "c3", false);
        let c3_c1 = graph.process_create_node(process_2, EMPTY_GUID, "c3/c1", false);
        let c3_c2 = graph.process_create_node(process_2, EMPTY_GUID, "c3/c2", false);

        // |c3_c2| owns |c2_c2|.
        graph.add_node_ownership_edge(c3_c2, c2_c2, 1);

        // Owners and children come before the node itself.
        let shared_root = graph.process_root(graph.shared_memory_graph());
        let process_1_root = graph.process_root(process_1);
        let process_2_root = graph.process_root(process_2);
        let mut iterator = graph.visit_in_depth_first_post_order();
        assert_eq!(iterator.next(), Some(shared_root));
        assert_eq!(iterator.next(), Some(c1));
        assert_eq!(iterator.next(), Some(c2_c1));
        assert_eq!(iterator.next(), Some(c3_c2));
        assert_eq!(iterator.next(), Some(c2_c2));
        assert_eq!(iterator.next(), Some(c2));
        assert_eq!(iterator.next(), Some(process_1_root));
        assert_eq!(iterator.next(), Some(c3_c1));
        assert_eq!(iterator.next(), Some(c3));
        assert_eq!(iterator.next(), Some(process_2_root));
        assert_eq!(iterator.next(), None);
    }

    #[test]
    fn visit_in_depth_first_pre_order() {
        let mut graph = GlobalDumpGraph::new();
        let process_1 = graph.create_graph_for_process(1);
        let process_2 = graph.create_graph_for_process(2);

        let c1 = graph.process_create_node(process_1, EMPTY_GUID, "c1", false);
        let c2 = graph.process_create_node(process_1, EMPTY_GUID, "c2", false);
        let c2_c1 = graph.process_create_node(process_1, EMPTY_GUID, "c2/c1", false);
        let c2_c2 = graph.process_create_node(process_1, EMPTY_GUID, "c2/c2", false);

        let c3 = graph.process_create_node(process_2, EMPTY_GUID, "c3", false);
        let c3_c1 = graph.process_create_node(process_2, EMPTY_GUID, "c3/c1", false);
        let c3_c2 = graph.process_create_node(process_2, EMPTY_GUID, "c3/c2", false);

        // |c2_c2| owns |c3_c2|. This is the opposite of the post-order test.
        graph.add_node_ownership_edge(c2_c2, c3_c2, 1);

        // The node comes first, then its owners and children.
        let shared_root = graph.process_root(graph.shared_memory_graph());
        let process_1_root = graph.process_root(process_1);
        let process_2_root = graph.process_root(process_2);
        let mut iterator = graph.visit_in_depth_first_pre_order();
        assert_eq!(iterator.next(), Some(shared_root));
        assert_eq!(iterator.next(), Some(process_1_root));
        assert_eq!(iterator.next(), Some(c1));
        assert_eq!(iterator.next(), Some(c2));
        assert_eq!(iterator.next(), Some(c2_c1));
        assert_eq!(iterator.next(), Some(process_2_root));
        assert_eq!(iterator.next(), Some(c3));
        assert_eq!(iterator.next(), Some(c3_c1));
        assert_eq!(iterator.next(), Some(c3_c2));
        assert_eq!(iterator.next(), Some(c2_c2));
        assert_eq!(iterator.next(), None);
    }

    #[test]
    fn create_and_find_node() {
        let mut global_dump_graph = GlobalDumpGraph::new();
        let graph = global_dump_graph.new_process(1);

        let first = global_dump_graph.process_create_node(graph, 1, "simple/test/1", false);
        let second = global_dump_graph.process_create_node(graph, 2, "simple/test/2", false);
        let third = global_dump_graph.process_create_node(graph, 3, "simple/other/1", false);
        let fourth = global_dump_graph.process_create_node(graph, 4, "complex/path", false);
        let fifth = global_dump_graph.process_create_node(graph, 5, "complex/path/child/1", false);

        assert_eq!(
            global_dump_graph.process_find_node(graph, "simple/test/1"),
            Some(first)
        );
        assert_eq!(
            global_dump_graph.process_find_node(graph, "simple/test/2"),
            Some(second)
        );
        assert_eq!(
            global_dump_graph.process_find_node(graph, "simple/other/1"),
            Some(third)
        );
        assert_eq!(
            global_dump_graph.process_find_node(graph, "complex/path"),
            Some(fourth)
        );
        assert_eq!(
            global_dump_graph.process_find_node(graph, "complex/path/child/1"),
            Some(fifth)
        );

        let nodes_by_guid = global_dump_graph.nodes_by_guid();
        assert_eq!(nodes_by_guid.get(&1), Some(&first));
        assert_eq!(nodes_by_guid.get(&2), Some(&second));
        assert_eq!(nodes_by_guid.get(&3), Some(&third));
        assert_eq!(nodes_by_guid.get(&4), Some(&fourth));
        assert_eq!(nodes_by_guid.get(&5), Some(&fifth));
    }

    #[test]
    fn create_node_parent() {
        let mut global_dump_graph = GlobalDumpGraph::new();
        let graph = global_dump_graph.new_process(1);

        let parent = global_dump_graph.process_create_node(graph, 1, "simple", false);
        let child = global_dump_graph.process_create_node(graph, 1, "simple/child", false);

        let root = global_dump_graph.process_root(graph);
        assert_eq!(global_dump_graph.node(parent).parent(), Some(root));
        assert_eq!(global_dump_graph.node(child).parent(), Some(parent));
    }

    #[test]
    fn weak_and_explicit() {
        let mut global_dump_graph = GlobalDumpGraph::new();
        let graph = global_dump_graph.new_process(1);

        let first = global_dump_graph.process_create_node(graph, 1, "simple/test/1", true);
        let second = global_dump_graph.process_create_node(graph, 2, "simple/test/2", false);

        assert!(global_dump_graph.node(first).is_weak());
        assert!(!global_dump_graph.node(second).is_weak());

        assert!(global_dump_graph.node(first).is_explicit());
        assert!(global_dump_graph.node(second).is_explicit());

        let parent = global_dump_graph
            .process_find_node(graph, "simple/test")
            .expect("created with the child");
        assert!(!global_dump_graph.node(parent).is_weak());
        assert!(!global_dump_graph.node(parent).is_explicit());

        let grandparent = global_dump_graph
            .process_find_node(graph, "simple")
            .expect("created with the child");
        assert!(!global_dump_graph.node(grandparent).is_weak());
        assert!(!global_dump_graph.node(grandparent).is_explicit());
    }

    #[test]
    fn get_child() {
        let mut global_dump_graph = GlobalDumpGraph::new();
        let shared = global_dump_graph.shared_memory_graph();
        let node = global_dump_graph.push_node(shared, None);

        assert_eq!(global_dump_graph.node(node).get_child("test"), None);

        let child = global_dump_graph.push_node(shared, Some(node));
        global_dump_graph
            .node_mut(node)
            .insert_child("child", child);
        assert_eq!(global_dump_graph.node(node).get_child("child"), Some(child));
    }

    #[test]
    fn insert_child() {
        let mut global_dump_graph = GlobalDumpGraph::new();
        let shared = global_dump_graph.shared_memory_graph();
        let node = global_dump_graph.push_node(shared, None);

        assert_eq!(global_dump_graph.node(node).get_child("test"), None);

        let child = global_dump_graph.push_node(shared, Some(node));
        global_dump_graph
            .node_mut(node)
            .insert_child("child", child);
        assert_eq!(global_dump_graph.node(node).get_child("child"), Some(child));
    }

    #[test]
    fn add_entry() {
        let mut global_dump_graph = GlobalDumpGraph::new();
        let shared = global_dump_graph.shared_memory_graph();
        let node = global_dump_graph.push_node(shared, None);

        global_dump_graph
            .node_mut(node)
            .add_entry_scalar("scalar", ScalarUnits::Bytes, 100);
        assert_eq!(global_dump_graph.node(node).entries().len(), 1);

        global_dump_graph
            .node_mut(node)
            .add_entry_string("string", "data");
        assert_eq!(global_dump_graph.node(node).entries().len(), 2);

        let entries = global_dump_graph.node(node).entries();
        let scalar = entries.get("scalar").expect("added above");
        assert_eq!(scalar.units(), ScalarUnits::Bytes);
        assert_eq!(scalar.value_uint64(), 100);

        let string = entries.get("string").expect("added above");
        assert_eq!(string.value_string(), "data");
    }
}
