// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Converts the Perfetto global node graph to a [`GlobalDumpGraph`]. Port of
//! `global_dump_graph_converter.{h,cc}`.
//!
//! The Perfetto `GlobalNodeGraph` is not part of this crate. [`InputGraph`]
//! is a plain-data copy of its parts that the conversion reads. Its nodes are
//! stored in a list, and children and edges refer to them by index, where the
//! C++ code uses pointers.

use std::collections::BTreeMap;

use crate::graph::{
    GlobalDumpGraph, MemoryAllocatorDumpGuid, NodeId, ProcessId, ProcessRef, ScalarUnits,
};

/// Units of a scalar entry in the input graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputScalarUnits {
    Objects,
    Bytes,
}

/// An entry of an input node. C++ `GlobalNodeGraph::Node::Entry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputEntry {
    /// A scalar with units.
    Scalar { units: InputScalarUnits, value: u64 },
    /// A string value.
    String(String),
}

/// A node of the input graph. C++ `GlobalNodeGraph::Node`.
#[derive(Clone, Debug, PartialEq)]
pub struct InputNode {
    /// The memory allocator node id, as `MemoryAllocatorNodeId::ToUint64()`.
    pub id: u64,
    pub weak: bool,
    pub explicit: bool,
    pub entries: BTreeMap<String, InputEntry>,
    /// Children by name, as indexes into [`InputGraph::nodes`].
    pub children: BTreeMap<String, usize>,
    pub not_owned_sub_size: u64,
    pub not_owning_sub_size: u64,
    pub owned_coefficient: f64,
    pub owning_coefficient: f64,
    pub cumulative_owned_coefficient: f64,
    pub cumulative_owning_coefficient: f64,
}

/// An ownership edge of the input graph. Source and target are indexes into
/// [`InputGraph::nodes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputEdge {
    pub source: usize,
    pub target: usize,
    pub priority: i32,
}

/// The input global node graph: one tree per process, a shared memory tree,
/// and the edges between nodes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputGraph {
    pub nodes: Vec<InputNode>,
    /// The root of each process tree, by pid. `None` models a null process
    /// pointer, and such a process is skipped.
    pub process_roots: BTreeMap<ProcessId, Option<usize>>,
    /// The root of the shared memory tree.
    pub shared_memory_root: usize,
    pub edges: Vec<InputEdge>,
}

/// Why a conversion failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConvertError {
    /// An index does not name a node of the input graph.
    InvalidNode(usize),
    /// An edge end is not a node that was copied. The root of a tree is not
    /// copied, only its descendants are. The C++ code calls `std::map::at`
    /// here, which fails for a missing key.
    EdgeEndpointNotCopied(usize),
}

/// The output node for each input node that was copied. C++
/// `NodePointerPerfettoToChromeMap`.
type PointerMap = BTreeMap<usize, NodeId>;

/// Converts `input` to a new [`GlobalDumpGraph`].
pub fn convert(input: &InputGraph) -> Result<GlobalDumpGraph, ConvertError> {
    let mut pointer_map = PointerMap::new();
    let mut output = GlobalDumpGraph::new();

    copy_and_convert_process_dumps(input, &mut output, &mut pointer_map)?;
    copy_and_convert_shared_memory_graph(input, &mut output, &mut pointer_map)?;
    copy_and_convert_edges(input, &mut output, &pointer_map)?;

    Ok(output)
}

fn copy_and_convert_process_dumps(
    input: &InputGraph,
    output: &mut GlobalDumpGraph,
    pointer_map: &mut PointerMap,
) -> Result<(), ConvertError> {
    for (&process_id, root) in &input.process_roots {
        // A null process is skipped, and gets no graph.
        let Some(root) = *root else {
            continue;
        };

        let output_process = output.create_graph_for_process(process_id);
        copy_and_convert_node_tree(input, root, output, output_process, "", pointer_map)?;
    }
    Ok(())
}

fn copy_and_convert_shared_memory_graph(
    input: &InputGraph,
    output: &mut GlobalDumpGraph,
    pointer_map: &mut PointerMap,
) -> Result<(), ConvertError> {
    let shared = output.shared_memory_graph();
    copy_and_convert_node_tree(
        input,
        input.shared_memory_root,
        output,
        shared,
        "",
        pointer_map,
    )
}

/// Copies the children of the node at `root`, and their children, recursively.
/// The root itself is not copied: only its entries are read as children.
fn copy_and_convert_node_tree(
    input: &InputGraph,
    root: usize,
    output: &mut GlobalDumpGraph,
    output_process: ProcessRef,
    node_path: &str,
    pointer_map: &mut PointerMap,
) -> Result<(), ConvertError> {
    let root_node = input
        .nodes
        .get(root)
        .ok_or(ConvertError::InvalidNode(root))?;

    for (name, &child_index) in &root_node.children {
        let path = format!("{node_path}/{name}");
        let raw_child = input
            .nodes
            .get(child_index)
            .ok_or(ConvertError::InvalidNode(child_index))?;

        let child = output.process_create_node(
            output_process,
            convert_memory_allocator_dump_guid(raw_child.id),
            &path,
            raw_child.weak,
        );

        copy_node_members(raw_child, output.node_mut(child));

        copy_and_convert_node_tree(
            input,
            child_index,
            output,
            output_process,
            &path,
            pointer_map,
        )?;
        // An input node reached twice keeps its first output node, as C++
        // `std::map::emplace` does.
        pointer_map.entry(child_index).or_insert(child);
    }
    Ok(())
}

/// The guid is the node id, as in C++: `MemoryAllocatorDumpGuid(id)`.
fn convert_memory_allocator_dump_guid(id: u64) -> MemoryAllocatorDumpGuid {
    id
}

fn copy_node_members(input: &InputNode, output: &mut crate::graph::Node) {
    for (name, entry) in &input.entries {
        match entry {
            InputEntry::Scalar { units, value } => {
                output.add_entry_scalar(name, convert_scalar_units(*units), *value);
            }
            InputEntry::String(value) => {
                output.add_entry_string(name, value);
            }
        }
    }

    output.set_weak(input.weak);
    output.set_explicit(input.explicit);
    output.add_not_owned_sub_size(input.not_owned_sub_size);
    output.add_not_owning_sub_size(input.not_owning_sub_size);
    output.set_owned_coefficient(input.owned_coefficient);
    output.set_owning_coefficient(input.owning_coefficient);
    output.set_cumulative_owned_coefficient(input.cumulative_owned_coefficient);
    output.set_cumulative_owning_coefficient(input.cumulative_owning_coefficient);
}

fn copy_and_convert_edges(
    input: &InputGraph,
    output: &mut GlobalDumpGraph,
    pointer_map: &PointerMap,
) -> Result<(), ConvertError> {
    for edge in &input.edges {
        let source = lookup(pointer_map, edge.source)?;
        let target = lookup(pointer_map, edge.target)?;
        output.add_node_ownership_edge(source, target, edge.priority);
    }
    Ok(())
}

fn lookup(pointer_map: &PointerMap, index: usize) -> Result<NodeId, ConvertError> {
    pointer_map
        .get(&index)
        .copied()
        .ok_or(ConvertError::EdgeEndpointNotCopied(index))
}

fn convert_scalar_units(input: InputScalarUnits) -> ScalarUnits {
    match input {
        InputScalarUnits::Objects => ScalarUnits::Objects,
        InputScalarUnits::Bytes => ScalarUnits::Bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Entry;

    fn node(id: u64) -> InputNode {
        InputNode {
            id,
            weak: false,
            explicit: false,
            entries: BTreeMap::new(),
            children: BTreeMap::new(),
            not_owned_sub_size: 0,
            not_owning_sub_size: 0,
            owned_coefficient: 1.0,
            owning_coefficient: 1.0,
            cumulative_owned_coefficient: 1.0,
            cumulative_owning_coefficient: 1.0,
        }
    }

    #[test]
    fn convert_test() {
        // Node 0 is the root of process 1, node 1 the root of process 2 and
        // node 2 the root of the shared memory graph. The other nodes are the
        // children of those roots.
        let mut owner = node(1);
        owner.weak = true;
        owner.explicit = true;
        owner.not_owned_sub_size = 100;
        owner.not_owning_sub_size = 200;
        owner.owned_coefficient = 3.0;
        owner.owning_coefficient = 5.0;
        owner.cumulative_owned_coefficient = 7.0;
        owner.cumulative_owning_coefficient = 9.0;
        owner.entries.insert(
            "first".to_owned(),
            InputEntry::Scalar {
                units: InputScalarUnits::Objects,
                value: 123,
            },
        );
        owner
            .entries
            .insert("second".to_owned(), InputEntry::String("string".to_owned()));

        let owned = node(2);
        let shared_child = node(3);

        let mut process_1_root = node(0);
        process_1_root.children.insert("test1".to_owned(), 3);
        let mut process_2_root = node(0);
        process_2_root.children.insert("test2".to_owned(), 4);
        let mut shared_root = node(0);
        shared_root.children.insert("test3".to_owned(), 5);

        let input = InputGraph {
            nodes: vec![
                process_1_root,
                process_2_root,
                shared_root,
                owner,
                owned,
                shared_child,
            ],
            process_roots: BTreeMap::from([(1, Some(0)), (2, Some(1))]),
            shared_memory_root: 2,
            edges: vec![InputEdge {
                source: 3,
                target: 4,
                priority: 99,
            }],
        };

        let output = convert(&input).expect("the input is consistent");

        assert_eq!(output.process_dump_graphs().len(), 2);
        let process_1 = *output.process_dump_graphs().get(&1).expect("pid 1 exists");
        let process_2 = *output.process_dump_graphs().get(&2).expect("pid 2 exists");

        let process_1_root = output.process_root(process_1);
        assert_eq!(output.node(process_1_root).children().len(), 1);
        let node1 = output
            .node(process_1_root)
            .get_child("test1")
            .expect("test1 was copied");
        assert!(output.node(node1).is_weak());
        assert!(output.node(node1).is_explicit());
        assert_eq!(output.node(node1).not_owned_sub_size(), 100);
        assert_eq!(output.node(node1).not_owning_sub_size(), 200);
        assert_eq!(output.node(node1).owned_coefficient(), 3.0);
        assert_eq!(output.node(node1).owning_coefficient(), 5.0);
        assert_eq!(output.node(node1).cumulative_owned_coefficient(), 7.0);
        assert_eq!(output.node(node1).cumulative_owning_coefficient(), 9.0);

        let entries = output.node(node1).entries();
        assert_eq!(entries.len(), 2);
        let first = entries.get("first").expect("first was copied");
        assert!(matches!(first, Entry::Scalar { .. }));
        assert_eq!(first.units(), ScalarUnits::Objects);
        assert_eq!(first.value_uint64(), 123);
        let second = entries.get("second").expect("second was copied");
        assert!(matches!(second, Entry::String(_)));
        assert_eq!(second.value_string(), "string");

        let process_2_root = output.process_root(process_2);
        assert_eq!(output.node(process_2_root).children().len(), 1);
        let node2 = output
            .node(process_2_root)
            .get_child("test2")
            .expect("test2 was copied");

        let edges: Vec<_> = output.edges().collect();
        assert_eq!(edges.len(), 1);
        let edge = edges[0];
        assert_eq!(edge.source(), node1);
        assert_eq!(edge.target(), node2);
        assert_eq!(edge.priority(), 99);

        let shared_root = output.process_root(output.shared_memory_graph());
        assert_eq!(output.node(shared_root).children().len(), 1);
        assert!(output.node(shared_root).get_child("test3").is_some());
    }

    #[test]
    fn null_process_is_skipped() {
        let input = InputGraph {
            nodes: vec![node(0)],
            process_roots: BTreeMap::from([(7, None)]),
            shared_memory_root: 0,
            edges: Vec::new(),
        };
        let output = convert(&input).expect("the input is consistent");
        assert!(output.process_dump_graphs().is_empty());
    }

    #[test]
    fn edge_to_root_is_an_error() {
        // The process root is not copied, so an edge to it cannot be converted.
        let mut root = node(0);
        root.children.insert("child".to_owned(), 1);
        let input = InputGraph {
            nodes: vec![root, node(9)],
            process_roots: BTreeMap::from([(1, Some(0))]),
            shared_memory_root: 0,
            edges: vec![InputEdge {
                source: 1,
                target: 0,
                priority: 1,
            }],
        };
        assert_eq!(
            convert(&input).err(),
            Some(ConvertError::EdgeEndpointNotCopied(0))
        );
    }

    #[test]
    fn invalid_child_index_is_an_error() {
        let mut root = node(0);
        root.children.insert("child".to_owned(), 5);
        let input = InputGraph {
            nodes: vec![root],
            process_roots: BTreeMap::new(),
            shared_memory_root: 0,
            edges: Vec::new(),
        };
        assert_eq!(convert(&input).err(), Some(ConvertError::InvalidNode(5)));
    }
}
