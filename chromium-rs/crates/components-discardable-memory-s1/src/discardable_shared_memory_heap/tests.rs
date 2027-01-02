// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `discardable_shared_memory_heap_unittest.cc`.
//!
//! `base::DiscardableSharedMemory` is replaced by [`FakeMemory`], which keeps
//! its bytes in memory and whose purge is set by the test directly.
//! `ProcessMemoryDump` is replaced by [`FakeDump`], which records the dumps.

use std::cell::Cell;
use std::rc::Rc;

use super::{
    DiscardableSharedMemory, DiscardableSharedMemoryHeap, DumpId, MemoryDumpArgs,
    MemoryDumpLevelOfDetail, ProcessMemoryDump, Span,
};

/// The page size of the tests. `base::GetPageSize()` on x86 Linux.
const PAGE_SIZE: usize = 4096;

/// Shared memory that is kept in a `Vec`, aligned to the page size.
struct FakeMemory {
    storage: Vec<u8>,
    start: usize,
    len: usize,
    resident: Rc<Cell<bool>>,
}

impl FakeMemory {
    /// `CreateAndMap(size)`: memory of `size` bytes that starts on a page.
    fn create_and_map(size: usize, resident: Rc<Cell<bool>>) -> Self {
        let storage = vec![0u8; size + PAGE_SIZE];
        let address = storage.as_ptr() as usize;
        let start = (PAGE_SIZE - address % PAGE_SIZE) % PAGE_SIZE;
        Self {
            storage,
            start,
            len: size,
            resident,
        }
    }
}

impl DiscardableSharedMemory for FakeMemory {
    fn memory(&self) -> &[u8] {
        let Some(bytes) = self.storage.get(self.start..self.start + self.len) else {
            return &[];
        };
        bytes
    }

    fn is_memory_resident(&self) -> bool {
        self.resident.get()
    }

    fn create_shared_memory_ownership_edge(
        &self,
        _dump: DumpId,
        _pmd: &mut dyn ProcessMemoryDump,
        _is_owned: bool,
    ) {
    }
}

/// A `MemoryAllocatorDump` with its entries: (name, units, value).
struct FakeAllocatorDump {
    name: String,
    entries: Vec<(String, String, u64)>,
}

/// A `ProcessMemoryDump` that records its dumps.
struct FakeDump {
    dumps: Vec<FakeAllocatorDump>,
    suballocations: Vec<(DumpId, String)>,
}

impl FakeDump {
    fn new() -> Self {
        Self {
            dumps: Vec::new(),
            suballocations: Vec::new(),
        }
    }

    /// `GetAllocatorDump(name)`.
    fn get_allocator_dump(&self, name: &str) -> Option<&FakeAllocatorDump> {
        self.dumps.iter().find(|dump| dump.name == name)
    }
}

impl ProcessMemoryDump for FakeDump {
    fn create_allocator_dump(&mut self, name: &str) -> DumpId {
        self.dumps.push(FakeAllocatorDump {
            name: name.to_string(),
            entries: Vec::new(),
        });
        DumpId(self.dumps.len() as u64 - 1)
    }

    fn add_scalar(&mut self, dump: DumpId, name: &str, units: &str, value: u64) {
        if let Some(dump) = self.dumps.get_mut(dump.0 as usize) {
            dump.entries
                .push((name.to_string(), units.to_string(), value));
        }
    }

    fn add_suballocation(&mut self, dump: DumpId, name: &str) {
        self.suballocations.push((dump, name.to_string()));
    }

    fn count_resident_bytes(&self, memory: &[u8]) -> Option<usize> {
        Some(memory.len())
    }
}

/// `NullTask`.
fn null_task() {}

fn heap() -> DiscardableSharedMemoryHeap {
    DiscardableSharedMemoryHeap::new(PAGE_SIZE)
}

/// The name of the dump of `heap` in `on_memory_dump`.
fn heap_dump_name(heap: &DiscardableSharedMemoryHeap) -> String {
    format!(
        "discardable/child_0x{:X}",
        heap as *const DiscardableSharedMemoryHeap as usize
    )
}

/// `Grow` of `size` bytes with fresh memory.
fn grow(
    heap: &mut DiscardableSharedMemoryHeap,
    size: usize,
    id: i32,
    deleted: Box<dyn FnOnce()>,
) -> Box<Span> {
    let memory = FakeMemory::create_and_map(size, Rc::new(Cell::new(true)));
    heap.grow(Box::new(memory), size, id, deleted)
}

#[test]
fn basic() {
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    // Initial size should be 0.
    assert_eq!(heap.get_size(), 0);
    // Initial size of free lists should be 0.
    assert_eq!(heap.get_freelist_size(), 0);
    // Free lists are initially empty.
    assert!(heap.search_free_lists(1, 0).is_none());

    let blocks = 10;
    let memory_size = block_size * blocks;
    let mut next_id = 0;
    let new_span = grow(&mut heap, memory_size, next_id, Box::new(null_task));
    next_id += 1;
    let _ = next_id;

    // Size should match |memory_size|.
    assert_eq!(memory_size, heap.get_size());
    // Size of free lists should still be 0.
    assert_eq!(heap.get_freelist_size(), 0);
    // Free list should still be empty as |new_span| is currently in use.
    assert!(heap.search_free_lists(1, 0).is_none());

    // Done using |new_span|. Merge it into the free lists.
    heap.merge_into_free_lists(new_span);

    // Size of free lists should now match |memory_size|.
    assert_eq!(memory_size, heap.get_freelist_size());
    // Free lists should not contain a span that is larger than kBlocks.
    assert!(heap.search_free_lists(blocks + 1, 0).is_none());

    // Free lists should contain a span that satisfies the request for kBlocks.
    let span = heap.search_free_lists(blocks, 0);
    assert!(span.is_some());
    let Some(span) = span else {
        return;
    };

    // Free lists should be empty again.
    assert!(heap.search_free_lists(1, 0).is_none());

    // Merge it into the free lists again.
    heap.merge_into_free_lists(span);
}

#[test]
fn split_and_merge() {
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    let blocks = 6;
    let memory_size = block_size * blocks;
    let new_span = grow(&mut heap, memory_size, 0, Box::new(null_task));

    // Split span into two.
    let leftover = heap.split(&new_span, 3);
    // Merge |leftover| into free lists.
    heap.merge_into_free_lists(leftover);

    // Some of the memory is still in use.
    assert!(heap.search_free_lists(blocks, 0).is_none());

    // Merge |span| into free lists.
    heap.merge_into_free_lists(new_span);

    // Remove a 2 page span from free lists.
    let span1 = heap.search_free_lists(2, blocks);
    assert!(span1.is_some());
    let Some(span1) = span1 else {
        return;
    };

    // Remove another 2 page span from free lists.
    let span2 = heap.search_free_lists(2, blocks);
    assert!(span2.is_some());
    let Some(span2) = span2 else {
        return;
    };

    // Merge |span1| back into free lists.
    heap.merge_into_free_lists(span1);

    // Some of the memory is still in use.
    assert!(heap.search_free_lists(blocks, 0).is_none());

    // Merge |span2| back into free lists.
    heap.merge_into_free_lists(span2);

    // All memory has been returned to the free lists.
    let large_span = heap.search_free_lists(blocks, 0);
    assert!(large_span.is_some());
    let Some(large_span) = large_span else {
        return;
    };

    // Merge it into the free lists again.
    heap.merge_into_free_lists(large_span);
}

#[test]
fn merge_single_block_span() {
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    let blocks = 6;
    let memory_size = block_size * blocks;
    let new_span = grow(&mut heap, memory_size, 0, Box::new(null_task));

    // Split span into two.
    let leftover = heap.split(&new_span, 5);

    // Merge |new_span| into free lists.
    heap.merge_into_free_lists(new_span);

    // Merge |leftover| into free lists.
    heap.merge_into_free_lists(leftover);
}

#[test]
fn grow_test() {
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    let mut next_id = 0;

    let memory1 = FakeMemory::create_and_map(block_size, Rc::new(Cell::new(true)));
    let span = heap.grow(Box::new(memory1), block_size, next_id, Box::new(null_task));
    next_id += 1;
    heap.merge_into_free_lists(span);

    // Remove a span from free lists.
    let span1 = heap.search_free_lists(1, 0);
    assert!(span1.is_some());

    // No more memory available.
    assert!(heap.search_free_lists(1, 0).is_none());

    // Grow free lists using new memory.
    let memory2 = FakeMemory::create_and_map(block_size, Rc::new(Cell::new(true)));
    let span = heap.grow(Box::new(memory2), block_size, next_id, Box::new(null_task));
    let _ = next_id;
    heap.merge_into_free_lists(span);

    // Memory should now be available.
    let span2 = heap.search_free_lists(1, 0);
    assert!(span2.is_some());

    // Merge spans into the free lists again.
    if let Some(span1) = span1 {
        heap.merge_into_free_lists(span1);
    }
    if let Some(span2) = span2 {
        heap.merge_into_free_lists(span2);
    }
}

#[test]
fn release_free_memory() {
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    let span = grow(&mut heap, block_size, 0, Box::new(null_task));

    // Free lists should be empty.
    assert_eq!(heap.get_freelist_size(), 0);

    heap.release_free_memory();

    // Size should still match |block_size|.
    assert_eq!(block_size, heap.get_size());

    heap.merge_into_free_lists(span);
    heap.release_free_memory();

    // Memory should have been released.
    assert_eq!(heap.get_size(), 0);
    assert_eq!(heap.get_freelist_size(), 0);
}

#[test]
fn release_purged_memory() {
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    let resident = Rc::new(Cell::new(true));
    let memory = FakeMemory::create_and_map(block_size, Rc::clone(&resident));
    let span = heap.grow(Box::new(memory), block_size, 0, Box::new(null_task));

    // Purge shared memory. The fake's purge stands in for Unlock and Purge.
    resident.set(false);

    heap.release_purged_memory();

    // Shared memory backing for |span| should be gone.
    assert!(span.shared_memory().is_none());

    // Size should be 0.
    assert_eq!(heap.get_size(), 0);
}

#[test]
fn slack() {
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    let blocks = 6;
    let memory_size = block_size * blocks;
    let span = grow(&mut heap, memory_size, 0, Box::new(null_task));
    heap.merge_into_free_lists(span);

    // No free span that is less or equal to 3 + 1.
    assert!(heap.search_free_lists(3, 1).is_none());
    // No free span that is less or equal to 3 + 2.
    assert!(heap.search_free_lists(3, 2).is_none());
    // No free span that is less or equal to 1 + 4.
    assert!(heap.search_free_lists(1, 4).is_none());

    let span = heap.search_free_lists(1, 5);
    assert!(span.is_some());
    if let Some(span) = span {
        heap.merge_into_free_lists(span);
    }
}

#[test]
fn deleted_callback() {
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    let deleted = Rc::new(Cell::new(false));
    let callback_flag = Rc::clone(&deleted);
    let span = grow(
        &mut heap,
        block_size,
        0,
        Box::new(move || callback_flag.set(true)),
    );
    heap.merge_into_free_lists(span);
    heap.release_free_memory();
    assert!(deleted.get());
}

#[test]
fn create_memory_allocator_dump_test() {
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    let resident = Rc::new(Cell::new(true));
    let memory = FakeMemory::create_and_map(block_size, Rc::clone(&resident));
    let span = heap.grow(Box::new(memory), block_size, 0, Box::new(null_task));

    // Check if allocator dump is created when span exists.
    let mut pmd = FakeDump::new();
    let dump = heap.create_memory_allocator_dump(Some(&span), "discardable/test1", &mut pmd);
    assert!(pmd.get_allocator_dump("discardable/test1").is_some());
    let _ = dump;

    // Purge and release shared memory.
    resident.set(false);
    heap.release_purged_memory();

    // Check that allocator dump is created after memory is purged.
    heap.create_memory_allocator_dump(Some(&span), "discardable/test2", &mut pmd);
    assert!(pmd.get_allocator_dump("discardable/test2").is_some());
}

#[test]
fn on_memory_dump_test() {
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    let mut next_id = 0;
    let args = MemoryDumpArgs {
        level_of_detail: MemoryDumpLevelOfDetail::Background,
    };
    {
        let mut pmd = FakeDump::new();
        heap.on_memory_dump(args, &mut pmd);
        let dump = pmd.get_allocator_dump(&heap_dump_name(&heap));
        assert!(dump.is_some());
        let Some(dump) = dump else {
            return;
        };
        let entries = &dump.entries;
        assert!(entries.contains(&("freelist_size".into(), "bytes".into(), 0)));
        assert!(entries.contains(&("virtual_size".into(), "bytes".into(), 0)));
    }

    let span = grow(&mut heap, block_size, next_id, Box::new(null_task));
    next_id += 1;
    let _ = next_id;
    {
        let mut pmd = FakeDump::new();
        heap.on_memory_dump(args, &mut pmd);
        let dump = pmd.get_allocator_dump(&heap_dump_name(&heap));
        assert!(dump.is_some());
        let Some(dump) = dump else {
            return;
        };
        let entries = &dump.entries;
        assert!(entries.contains(&("freelist_size".into(), "bytes".into(), 0)));
        assert!(entries.contains(&("virtual_size".into(), "bytes".into(), block_size as u64)));
    }
    {
        heap.merge_into_free_lists(span);
        let mut pmd = FakeDump::new();
        heap.on_memory_dump(args, &mut pmd);
        let dump = pmd.get_allocator_dump(&heap_dump_name(&heap));
        assert!(dump.is_some());
        let Some(dump) = dump else {
            return;
        };
        let entries = &dump.entries;
        assert!(entries.contains(&("freelist_size".into(), "bytes".into(), block_size as u64)));
        assert!(entries.contains(&("virtual_size".into(), "bytes".into(), block_size as u64)));
    }
}

#[test]
fn detailed_dumps_dont_contain_redundant_data() {
    let mut heap = heap();
    let args = MemoryDumpArgs {
        level_of_detail: MemoryDumpLevelOfDetail::Detailed,
    };
    let block_size = PAGE_SIZE;
    let span = grow(&mut heap, block_size, 1, Box::new(|| {}));
    let mut pmd = FakeDump::new();
    heap.on_memory_dump(args, &mut pmd);
    let dump = pmd.get_allocator_dump(&heap_dump_name(&heap));
    assert!(dump.is_some());
    let Some(dump) = dump else {
        return;
    };
    let entries = &dump.entries;
    assert!(entries.contains(&("freelist_size".into(), "bytes".into(), 0)));
    // Detailed dumps do not contain virtual size.
    assert!(!entries.contains(&("virtual_size".into(), "bytes".into(), block_size as u64)));
    heap.merge_into_free_lists(span);
}

#[test]
fn slack_wraps_like_size_t() {
    // `blocks + slack` is a `size_t` sum in C++, which wraps. With slack
    // SIZE_MAX, 3 + SIZE_MAX is 2, so no span of 3 blocks or more is found.
    let block_size = PAGE_SIZE;
    let mut heap = heap();
    let span = grow(&mut heap, block_size * 6, 0, Box::new(null_task));
    heap.merge_into_free_lists(span);

    assert!(heap.search_free_lists(3, usize::MAX).is_none());

    let span = heap.search_free_lists(6, 0);
    assert!(span.is_some());
    if let Some(span) = span {
        heap.merge_into_free_lists(span);
    }
}
