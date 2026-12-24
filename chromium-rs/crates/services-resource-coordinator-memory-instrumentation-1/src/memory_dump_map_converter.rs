// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Converts per-process memory dumps to the Perfetto raw memory node map. Port
//! of `memory_dump_map_converter.{h,cc}`.
//!
//! `ProcessMemoryDump` and the Perfetto `RawProcessMemoryNode` types are not
//! part of this crate. The structs below are plain-data copies of the parts
//! the conversion reads and writes.

use std::collections::BTreeMap;

use crate::graph::ProcessId;

/// Flag of an allocator dump that marks it as weak. C++
/// `MemoryAllocatorDump::kWeak`.
pub const MEMORY_ALLOCATOR_DUMP_WEAK: u32 = 1 << 0;

/// `base::trace_event::MemoryDumpLevelOfDetail`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelOfDetail {
    Background,
    Light,
    Detailed,
}

/// The value of an allocator dump entry or of a raw memory node entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryValue {
    Uint64(u64),
    String(String),
}

/// An entry of an allocator dump. `units` is a free-form string such as
/// "bytes" or "objects".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllocatorDumpEntry {
    pub name: String,
    pub units: String,
    pub value: EntryValue,
}

/// A `base::trace_event::MemoryAllocatorDump`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryAllocatorDump {
    pub absolute_name: String,
    pub level_of_detail: LevelOfDetail,
    /// The guid, as `MemoryAllocatorDumpGuid::ToUint64()`.
    pub guid: u64,
    /// A bit set of the `MEMORY_ALLOCATOR_DUMP_*` flags.
    pub flags: u32,
    pub entries: Vec<AllocatorDumpEntry>,
}

/// A `ProcessMemoryDump::MemoryAllocatorDumpEdge`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryAllocatorDumpEdge {
    pub source: u64,
    pub target: u64,
    pub importance: i32,
    pub overridable: bool,
}

/// A `base::trace_event::ProcessMemoryDump`, as far as the conversion needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessMemoryDump {
    pub level_of_detail: LevelOfDetail,
    /// The allocator dumps by name. The key is not used again: the output is
    /// keyed by the same name.
    pub allocator_dumps: BTreeMap<String, MemoryAllocatorDump>,
    /// The edges in the order the C++ `allocator_dumps_edges()` map iterates
    /// them. The C++ key is not needed by the conversion.
    pub allocator_dumps_edges: Vec<MemoryAllocatorDumpEdge>,
}

/// Flags of a raw memory graph node. C++ `RawMemoryGraphNode::Flags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawNodeFlags {
    Default,
    Weak,
}

/// An entry of a raw memory graph node. C++ `RawMemoryGraphNode::MemoryNodeEntry`.
pub type RawMemoryNodeEntry = AllocatorDumpEntry;

/// A raw memory graph node. C++ `RawMemoryGraphNode`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawMemoryGraphNode {
    pub absolute_name: String,
    pub level_of_detail: LevelOfDetail,
    pub guid: u64,
    pub entries: Vec<RawMemoryNodeEntry>,
    pub flags: RawNodeFlags,
}

/// An edge between raw memory nodes. C++ `MemoryGraphEdge`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryGraphEdge {
    pub source: u64,
    pub target: u64,
    pub importance: i32,
    pub overridable: bool,
}

/// The raw memory nodes and edges of one process. C++ `RawProcessMemoryNode`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawProcessMemoryNode {
    pub level_of_detail: LevelOfDetail,
    /// Nodes by absolute name.
    pub allocator_nodes: BTreeMap<String, RawMemoryGraphNode>,
    /// Edges by source node id. The first edge with a given source is kept.
    pub allocator_node_edges: BTreeMap<u64, MemoryGraphEdge>,
}

/// The raw node map for all processes. C++
/// `GraphProcessor::RawMemoryNodeMap`.
pub type RawMemoryNodeMap = BTreeMap<ProcessId, RawProcessMemoryNode>;

/// Converts the per-process dumps (a C++ `MemoryDumpMap`) to a
/// [`RawMemoryNodeMap`]. A null dump is skipped.
pub fn convert(input: &BTreeMap<ProcessId, Option<&ProcessMemoryDump>>) -> RawMemoryNodeMap {
    let mut output = RawMemoryNodeMap::new();

    for (&process_id, process_dump) in input {
        // A null dump is skipped, and gets no entry in the output.
        let Some(process_dump) = process_dump else {
            continue;
        };
        output.insert(process_id, convert_process_memory_dump(process_dump));
    }

    output
}

fn convert_process_memory_dump(input: &ProcessMemoryDump) -> RawProcessMemoryNode {
    RawProcessMemoryNode {
        level_of_detail: input.level_of_detail,
        allocator_nodes: convert_allocator_dumps(input),
        allocator_node_edges: convert_allocator_dump_edges(input),
    }
}

fn convert_allocator_dumps(input: &ProcessMemoryDump) -> BTreeMap<String, RawMemoryGraphNode> {
    input
        .allocator_dumps
        .iter()
        .map(|(name, dump)| (name.clone(), convert_memory_allocator_dump(dump)))
        .collect()
}

fn convert_memory_allocator_dump(input: &MemoryAllocatorDump) -> RawMemoryGraphNode {
    // The C++ code clears the flags and then sets them. The net effect is
    // that only the weak flag is set when the input has it.
    let flags = if input.flags & MEMORY_ALLOCATOR_DUMP_WEAK != 0 {
        RawNodeFlags::Weak
    } else {
        RawNodeFlags::Default
    };

    RawMemoryGraphNode {
        absolute_name: input.absolute_name.clone(),
        level_of_detail: input.level_of_detail,
        guid: input.guid,
        entries: input.entries.clone(),
        flags,
    }
}

fn convert_allocator_dump_edges(input: &ProcessMemoryDump) -> BTreeMap<u64, MemoryGraphEdge> {
    let mut output = BTreeMap::new();
    for edge in &input.allocator_dumps_edges {
        // C++ `std::map::emplace` keeps the first edge for a source.
        output
            .entry(edge.source)
            .or_insert_with(|| MemoryGraphEdge {
                source: edge.source,
                target: edge.target,
                importance: edge.importance,
                overridable: edge.overridable,
            });
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The effect of `CreateAllocatorDump(name)`, with the given entry added.
    fn dump(name: &str, guid: u64, flags: u32, entry: AllocatorDumpEntry) -> MemoryAllocatorDump {
        MemoryAllocatorDump {
            absolute_name: name.to_owned(),
            level_of_detail: LevelOfDetail::Detailed,
            guid,
            flags,
            entries: vec![entry],
        }
    }

    fn bytes(value: u64) -> AllocatorDumpEntry {
        AllocatorDumpEntry {
            name: "size".to_owned(),
            units: "bytes".to_owned(),
            value: EntryValue::Uint64(value),
        }
    }

    fn objects(value: u64) -> AllocatorDumpEntry {
        AllocatorDumpEntry {
            name: "size".to_owned(),
            units: "objects".to_owned(),
            value: EntryValue::Uint64(value),
        }
    }

    #[test]
    fn convert_test() {
        // The first process has a dump with a bytes entry, an edge to a
        // second dump, and a weak shared dump with guid 1. The names are
        // those of CreateAllocatorDump and CreateWeakSharedGlobalAllocatorDump.
        let source1_guid = 0x100;
        let target1_guid = 0x200;
        let pmd1 = ProcessMemoryDump {
            level_of_detail: LevelOfDetail::Detailed,
            allocator_dumps: BTreeMap::from([
                (
                    "test1/test2/test3".to_owned(),
                    dump("test1/test2/test3", source1_guid, 0, bytes(10)),
                ),
                (
                    "target1".to_owned(),
                    dump("target1", target1_guid, 0, objects(0)),
                ),
                (
                    "global/1".to_owned(),
                    dump("global/1", 1, MEMORY_ALLOCATOR_DUMP_WEAK, objects(0)),
                ),
            ]),
            allocator_dumps_edges: vec![MemoryAllocatorDumpEdge {
                source: source1_guid,
                target: target1_guid,
                importance: 10,
                overridable: false,
            }],
        };

        // The second process has one dump with an objects entry.
        let pmd2 = ProcessMemoryDump {
            level_of_detail: LevelOfDetail::Light,
            allocator_dumps: BTreeMap::from([(
                "test1/test4/test5".to_owned(),
                dump("test1/test4/test5", 0x300, 0, objects(1)),
            )]),
            allocator_dumps_edges: Vec::new(),
        };

        let process_dumps = BTreeMap::from([(1, Some(&pmd1)), (2, Some(&pmd2))]);

        let output = convert(&process_dumps);

        assert_eq!(output.len(), 2);
        let process_1 = output.get(&1).expect("pid 1 was converted");
        assert_eq!(process_1.allocator_nodes.len(), 3);
        let source = process_1
            .allocator_nodes
            .get("test1/test2/test3")
            .expect("the dump was converted");
        assert_eq!(source.entries.len(), 1);
        let entry = &source.entries[0];
        assert_eq!(entry.value, EntryValue::Uint64(10));
        assert_eq!(entry.units, "bytes");
        assert_eq!(source.flags, RawNodeFlags::Default);

        assert!(process_1.allocator_nodes.contains_key("target1"));
        let global = process_1
            .allocator_nodes
            .get("global/1")
            .expect("the weak dump was converted");
        assert_eq!(global.flags, RawNodeFlags::Weak);

        let edge = process_1
            .allocator_node_edges
            .get(&source1_guid)
            .expect("the edge was converted");
        assert_eq!(edge.target, target1_guid);
        assert_eq!(edge.importance, 10);

        let process_2 = output.get(&2).expect("pid 2 was converted");
        assert_eq!(process_2.allocator_nodes.len(), 1);
        let dump2 = process_2
            .allocator_nodes
            .get("test1/test4/test5")
            .expect("the dump was converted");
        assert_eq!(dump2.entries.len(), 1);
        let entry2 = &dump2.entries[0];
        assert_eq!(entry2.units, "objects");
        assert_eq!(entry2.value, EntryValue::Uint64(1));
    }

    #[test]
    fn null_dump_is_skipped() {
        let process_dumps: BTreeMap<ProcessId, Option<&ProcessMemoryDump>> =
            BTreeMap::from([(5, None)]);
        assert!(convert(&process_dumps).is_empty());
    }
}
