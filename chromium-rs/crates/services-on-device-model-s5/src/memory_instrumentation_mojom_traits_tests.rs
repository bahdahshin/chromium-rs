// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of memory_instrumentation_mojom_traits_unittest.cc.
//!
//! The C++ tests serialize each value to a mojo message and read it back. Here
//! each value goes through `to_mojom` and `from_mojom`, which are the functions
//! that the generated code calls, without the message layer.

use chromium_base::token::UnguessableToken;
use crypto_s1::reference::ReferencePrimitives;

use crate::trace_event::{
    Entry, EntryValue, MemoryAllocatorDump, MemoryAllocatorDumpEdge, MemoryAllocatorDumpGuid,
    MemoryDumpArgs, MemoryDumpLevelOfDetail, MemoryDumpRequestArgs, MemoryDumpType,
    ProcessMemoryDump,
};

fn token() -> UnguessableToken {
    UnguessableToken::deserialize(1, 2).expect("non-zero token")
}

#[test]
fn memory_dump_request_args() {
    let input = MemoryDumpRequestArgs::new(
        10,
        MemoryDumpType::SummaryOnly,
        MemoryDumpLevelOfDetail::Detailed,
    );
    let output = MemoryDumpRequestArgs::from_mojom(input.to_mojom());
    assert_eq!(10, output.dump_guid);
    assert_eq!(MemoryDumpType::SummaryOnly, output.dump_type);
    assert_eq!(MemoryDumpLevelOfDetail::Detailed, output.level_of_detail);
}

#[test]
fn memory_allocator_dump_edge() {
    let input = MemoryAllocatorDumpEdge {
        source: MemoryAllocatorDumpGuid::new(42),
        target: MemoryAllocatorDumpGuid::new(43),
        importance: -99,
        overridable: true,
    };
    let output = MemoryAllocatorDumpEdge::from_mojom(input.to_mojom());
    assert_eq!(42, output.source.to_uint64());
    assert!(input.source == output.source);
    assert_eq!(43, output.target.to_uint64());
    assert!(input.target == output.target);
    assert_eq!(-99, output.importance);
    assert!(output.overridable);
}

#[test]
fn memory_allocator_dump_edge_with_string_ids() {
    let primitives = ReferencePrimitives;
    let input = MemoryAllocatorDumpEdge {
        source: MemoryAllocatorDumpGuid::from_string(&primitives, "string1"),
        target: MemoryAllocatorDumpGuid::from_string(&primitives, "string2"),
        importance: 0,
        overridable: false,
    };
    let output = MemoryAllocatorDumpEdge::from_mojom(input.to_mojom());
    assert!(input.source == output.source);
    assert_eq!(input.source.to_string_hex(), output.source.to_string_hex());
    assert!(input.target == output.target);
    assert_eq!(input.target.to_string_hex(), output.target.to_string_hex());
    assert_eq!(0, output.importance);
    assert!(!output.overridable);
}

#[test]
fn memory_allocator_dump_entry() {
    let input1 = Entry::new_uint64("name_uint64", "units_uint64", 42);
    let output1 = Entry::from_mojom(input1.to_mojom());
    assert_eq!("name_uint64", output1.name);
    assert_eq!("units_uint64", output1.units);
    assert_eq!(EntryValue::Uint64(42), output1.value);

    let input1 = Entry::new_string("name_string", "units_string", ".");
    let output1 = Entry::from_mojom(input1.to_mojom());
    assert_eq!("name_string", output1.name);
    assert_eq!("units_string", output1.units);
    assert_eq!(EntryValue::String(".".to_owned()), output1.value);

    // The C++ test moves the entry through the traits as well.
    let input2 = Entry::new_string("name_moved", "units_moved", "!");
    let output2 = Entry::from_mojom(input2.to_mojom());
    let output1 = output2;
    assert_eq!("name_moved", output1.name);
    assert_eq!("units_moved", output1.units);
    assert_eq!(EntryValue::String("!".to_owned()), output1.value);
}

#[test]
fn memory_allocator_dump() {
    let mut input = MemoryAllocatorDump::new(
        "absolute/name",
        MemoryDumpLevelOfDetail::Detailed,
        MemoryAllocatorDumpGuid::new(42),
    );
    input.add_scalar("size", "bytes", 10);
    input.add_scalar("count", "number", 20);
    input.set_flags(MemoryAllocatorDump::WEAK);
    let output = MemoryAllocatorDump::from_mojom(input.to_mojom());
    assert_eq!(42, output.guid().to_uint64());
    assert_eq!("absolute/name", output.absolute_name());
    assert_eq!(MemoryAllocatorDump::WEAK, output.flags());
    assert_eq!(10, output.get_size_internal());
    assert_eq!(MemoryDumpLevelOfDetail::Detailed, output.level_of_detail());
    assert!(output
        .entries()
        .contains(&Entry::new_uint64("size", "bytes", 10)));
    assert!(output
        .entries()
        .contains(&Entry::new_uint64("count", "number", 20)));
}

#[test]
fn process_memory_dump() {
    let primitives = ReferencePrimitives;
    let mut input = ProcessMemoryDump::new(
        MemoryDumpArgs::new(MemoryDumpLevelOfDetail::Detailed),
        token(),
    );
    let mad1 = input.create_allocator_dump("mad/1", &primitives);
    let mad1_id = mad1.guid();
    mad1.add_scalar("size", "bytes", 10);
    mad1.add_scalar("count", "number", 11);
    let mad2 = input.create_allocator_dump("mad/2", &primitives);
    let mad2_id = mad2.guid();
    mad2.add_scalar("size", "bytes", 20);
    let mad3 = input.create_allocator_dump("mad/3", &primitives);
    mad3.add_scalar("count", "number", 31);
    input.add_ownership_edge(mad2_id, mad1_id, -42);
    let mad_shg = input.create_shared_global_allocator_dump(MemoryAllocatorDumpGuid::new(1));
    mad_shg.add_string("shared_name", "url", "!");
    let mad_wshg = input.create_weak_shared_global_allocator_dump(MemoryAllocatorDumpGuid::new(2));
    mad_wshg.add_string("shared_weak_name", "url", ".");

    let output = ProcessMemoryDump::from_mojom(input.to_mojom(), token());
    assert_eq!(
        MemoryDumpLevelOfDetail::Detailed,
        output.dump_args().level_of_detail
    );

    let dumps = output.allocator_dumps();
    {
        let mad = dumps.get("mad/1").expect("mad/1");
        assert!(mad
            .entries()
            .contains(&Entry::new_uint64("size", "bytes", 10)));
        assert!(mad
            .entries()
            .contains(&Entry::new_uint64("count", "number", 11)));
    }
    {
        let mad = dumps.get("mad/2").expect("mad/2");
        assert_eq!(1, mad.entries().len());
        assert!(mad
            .entries()
            .contains(&Entry::new_uint64("size", "bytes", 20)));
    }
    {
        let mad = dumps.get("mad/3").expect("mad/3");
        assert_eq!(1, mad.entries().len());
        assert!(mad
            .entries()
            .contains(&Entry::new_uint64("count", "number", 31)));
    }
    {
        let mad = dumps.get("global/1").expect("global/1");
        assert_eq!(0, mad.flags() & MemoryAllocatorDump::WEAK);
        assert_eq!(1, mad.entries().len());
        assert!(mad
            .entries()
            .contains(&Entry::new_string("shared_name", "url", "!")));
    }
    {
        let mad = dumps.get("global/2").expect("global/2");
        assert_ne!(0, mad.flags() & MemoryAllocatorDump::WEAK);
        assert_eq!(1, mad.entries().len());
        assert!(mad
            .entries()
            .contains(&Entry::new_string("shared_weak_name", "url", ".")));
    }

    let edges = output.allocator_dumps_edges();
    {
        let edge = edges.get(&mad2_id).expect("edge of mad/2");
        assert_eq!(
            MemoryAllocatorDumpEdge {
                source: mad2_id,
                target: mad1_id,
                importance: -42,
                overridable: false,
            },
            *edge
        );
    }
    assert_eq!(None, edges.get(&MemoryAllocatorDumpGuid::new(1)));
}

#[test]
fn process_memory_dump_round_trip_keeps_entry_order() {
    // The mojom round trip keeps the entries of each dump in their order.
    let primitives = ReferencePrimitives;
    let mut input =
        ProcessMemoryDump::new(MemoryDumpArgs::new(MemoryDumpLevelOfDetail::Light), token());
    let mad = input.create_allocator_dump("a", &primitives);
    mad.add_scalar("size", "bytes", 5);
    mad.add_scalar("size", "bytes", 9);
    let output = ProcessMemoryDump::from_mojom(input.to_mojom(), token());
    let mad = output.get_allocator_dump("a").expect("a");
    assert_eq!(5, mad.get_size_internal());
    assert_eq!(
        vec![
            Entry::new_uint64("size", "bytes", 5),
            Entry::new_uint64("size", "bytes", 9),
        ],
        mad.entries().to_vec()
    );
}

#[test]
fn create_allocator_dump_guid_stops_at_nul() {
    // C++ GetDumpId formats the name with c_str(), so the GUID of a name with a
    // NUL byte is the GUID of the part before the NUL.
    let primitives = ReferencePrimitives;
    let args = MemoryDumpArgs::new(MemoryDumpLevelOfDetail::Light);
    let mut plain = ProcessMemoryDump::new(args, token());
    let guid_plain = plain.create_allocator_dump("a", &primitives).guid();
    let mut with_nul = ProcessMemoryDump::new(args, token());
    let mad = with_nul.create_allocator_dump("a\0b", &primitives);
    assert_eq!("a\0b", mad.absolute_name());
    assert_eq!(guid_plain, mad.guid());
}
