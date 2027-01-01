// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/discardable_memory/common/discardable_shared_memory_heap.{h,cc}`.
//!
//! The heap keeps spans of blocks of discardable shared memory, and free lists
//! of the spans that are not in use. Each span is shared between the caller
//! that holds it and the heap's tables, as the C++ raw pointers are.

use std::cell::{Ref, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// `base::trace_event::MemoryDumpLevelOfDetail`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MemoryDumpLevelOfDetail {
    /// `kBackground`.
    Background,
    /// `kLight`.
    #[default]
    Light,
    /// `kDetailed`.
    Detailed,
}

/// `base::trace_event::MemoryDumpArgs`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryDumpArgs {
    /// `level_of_detail`.
    pub level_of_detail: MemoryDumpLevelOfDetail,
}

/// Names a `MemoryAllocatorDump` of a [`ProcessMemoryDump`], as the pointer
/// `base::trace_event::MemoryAllocatorDump*` does in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DumpId(pub u64);

/// `MemoryAllocatorDump::kNameSize`.
const NAME_SIZE: &str = "size";
/// `MemoryAllocatorDump::kNameObjectCount`.
const NAME_OBJECT_COUNT: &str = "object_count";
/// `MemoryAllocatorDump::kUnitsBytes`.
const UNITS_BYTES: &str = "bytes";
/// `MemoryAllocatorDump::kUnitsObjects`.
const UNITS_OBJECTS: &str = "objects";

/// The calls that the heap makes on `base::trace_event::ProcessMemoryDump`.
pub trait ProcessMemoryDump {
    /// `CreateAllocatorDump(name)`.
    fn create_allocator_dump(&mut self, name: &str) -> DumpId;
    /// `MemoryAllocatorDump::AddScalar(name, units, value)` on `dump`.
    fn add_scalar(&mut self, dump: DumpId, name: &str, units: &str, value: u64);
    /// `AddSuballocation(dump->guid(), name)`.
    fn add_suballocation(&mut self, dump: DumpId, name: &str);
    /// `ProcessMemoryDump::CountResidentBytes(memory)`: the number of resident
    /// bytes of `memory`, or `None` if the system cannot tell.
    fn count_resident_bytes(&self, memory: &[u8]) -> Option<usize>;
}

/// The calls that the heap makes on `base::DiscardableSharedMemory`.
pub trait DiscardableSharedMemory {
    /// `memory()`: the whole mapping.
    fn memory(&self) -> &[u8];
    /// `IsMemoryResident()`.
    fn is_memory_resident(&self) -> bool;
    /// `CreateSharedMemoryOwnershipEdge(dump, pmd, is_owned)`.
    fn create_shared_memory_ownership_edge(
        &self,
        dump: DumpId,
        pmd: &mut dyn ProcessMemoryDump,
        is_owned: bool,
    );
}

/// The identity of a span in the heap's table: the address of its shared
/// memory (0 for none), and its first block.
type SpanKey = (usize, usize);

/// The address of shared memory, used as its identity in the tables.
fn address_of(memory: &Rc<dyn DiscardableSharedMemory>) -> usize {
    Rc::as_ptr(memory) as *const () as usize
}

/// The state of a span, shared by the caller and the heap.
struct SpanData {
    /// `shared_memory_`. Set to `None` when the heap releases the memory.
    shared_memory: Option<Rc<dyn DiscardableSharedMemory>>,
    /// Bytes per block, which is the page size.
    block_size: usize,
    first_block: usize,
    num_blocks: usize,
    is_locked: bool,
    /// Where the span is in the free lists: the list index and the sequence
    /// number that orders the list. `None` while the span is in use.
    free_list: Option<(usize, u64)>,
}

impl SpanData {
    /// `IsInFreeList`: whether the span is in a free list.
    fn in_free_list(&self) -> bool {
        self.free_list.is_some()
    }

    /// `SpanBeginKey`.
    fn begin_key(&self) -> SpanKey {
        (
            self.shared_memory.as_ref().map_or(0, address_of),
            self.first_block,
        )
    }

    /// `SpanEndKey`. Uses wrapping arithmetic as the `size_t` of C++ does.
    fn end_key(&self) -> SpanKey {
        (
            self.shared_memory.as_ref().map_or(0, address_of),
            self.first_block
                .wrapping_add(self.num_blocks)
                .wrapping_sub(1),
        )
    }
}

fn span_begin_key(span: &Span) -> SpanKey {
    span.data.borrow().begin_key()
}

fn span_end_key(span: &Span) -> SpanKey {
    span.data.borrow().end_key()
}

/// `DiscardableSharedMemoryHeap::Span`: a run of blocks in one segment.
///
/// A span is owned by the caller while it is in use, and by the heap while it
/// is in a free list.
pub struct Span {
    data: Rc<RefCell<SpanData>>,
}

impl Span {
    /// `Span(shared_memory, first_block, num_blocks)`.
    fn new(
        shared_memory: Option<Rc<dyn DiscardableSharedMemory>>,
        block_size: usize,
        first_block: usize,
        num_blocks: usize,
    ) -> Self {
        Self {
            data: Rc::new(RefCell::new(SpanData {
                shared_memory,
                block_size,
                first_block,
                num_blocks,
                is_locked: false,
                free_list: None,
            })),
        }
    }

    /// `shared_memory()`. `None` once the heap has released the memory.
    pub fn shared_memory(&self) -> Option<Rc<dyn DiscardableSharedMemory>> {
        self.data.borrow().shared_memory.clone()
    }

    /// `set_is_locked`.
    pub fn set_is_locked(&mut self, is_locked: bool) {
        self.data.borrow_mut().is_locked = is_locked;
    }

    /// `first_block()`.
    pub fn first_block(&self) -> usize {
        self.data.borrow().first_block
    }

    /// `num_blocks()`.
    pub fn num_blocks(&self) -> usize {
        self.data.borrow().num_blocks
    }

    /// `memory()`: the bytes of the shared memory that this span covers.
    ///
    /// The C++ returns a mutable span. This returns a shared borrow, because the
    /// heap reads the memory only. Returns an empty slice when the heap has
    /// released the memory.
    ///
    /// # Panics
    ///
    /// Panics if the span lies outside the shared memory, as `subspan` does in
    /// C++.
    pub fn memory(&self) -> Ref<'_, [u8]> {
        Ref::map(self.data.borrow(), span_memory)
    }
}

fn span_memory(data: &SpanData) -> &[u8] {
    let Some(shared_memory) = data.shared_memory.as_deref() else {
        return &[];
    };
    let start = data.first_block.saturating_mul(data.block_size);
    let len = data.num_blocks.saturating_mul(data.block_size);
    let Some(end) = start.checked_add(len) else {
        panic!("span lies outside its shared memory");
    };
    let Some(bytes) = shared_memory.memory().get(start..end) else {
        panic!("span lies outside its shared memory");
    };
    bytes
}

/// `DiscardableSharedMemoryHeap::ScopedMemorySegment`: one piece of shared
/// memory that the heap has grown by.
struct ScopedMemorySegment {
    shared_memory: Rc<dyn DiscardableSharedMemory>,
    size: usize,
    id: i32,
    deleted_callback: Box<dyn FnOnce()>,
}

impl ScopedMemorySegment {
    /// `IsUsed`.
    fn is_used(&self, heap: &DiscardableSharedMemoryHeap) -> bool {
        heap.is_memory_used(&self.shared_memory, self.size)
    }

    /// `IsResident`.
    fn is_resident(&self, heap: &DiscardableSharedMemoryHeap) -> bool {
        heap.is_memory_resident(&self.shared_memory)
    }

    /// `ContainsSpan`.
    fn contains_span(&self, span: &Span) -> bool {
        span.shared_memory()
            .is_some_and(|memory| address_of(&memory) == address_of(&self.shared_memory))
    }

    /// `CreateMemoryAllocatorDump` of the segment.
    fn create_memory_allocator_dump(
        &self,
        heap: &DiscardableSharedMemoryHeap,
        span: &Span,
        name: &str,
        pmd: &mut dyn ProcessMemoryDump,
    ) -> DumpId {
        let num_blocks = span.num_blocks();
        let dump = pmd.create_allocator_dump(name);
        pmd.add_scalar(
            dump,
            NAME_SIZE,
            UNITS_BYTES,
            heap.blocks_to_size(num_blocks) as u64,
        );
        pmd.add_suballocation(
            dump,
            &format!("discardable/segment_{}/allocated_objects", self.id),
        );
        dump
    }

    /// `OnMemoryDump` of the segment.
    fn on_memory_dump(&self, heap: &DiscardableSharedMemoryHeap, pmd: &mut dyn ProcessMemoryDump) {
        heap.segment_on_memory_dump(&self.shared_memory, self.size, self.id, pmd);
    }

    /// The destructor: releases the memory in the heap, then runs the callback.
    fn destroy(self, heap: &mut DiscardableSharedMemoryHeap) {
        heap.release_memory(&self.shared_memory, self.size);
        (self.deleted_callback)();
    }
}

/// Implements a heap of discardable shared memory. An array of free lists
/// is used to keep track of free blocks.
pub struct DiscardableSharedMemoryHeap {
    block_size: usize,
    num_blocks: usize,
    num_free_blocks: usize,
    /// Vector of memory segments.
    memory_segments: Vec<ScopedMemorySegment>,
    /// Maps the first and last block of each region of shared memory to its
    /// span. Spans are shared with the caller, which holds the span while it
    /// is in use.
    spans: BTreeMap<SpanKey, Rc<RefCell<SpanData>>>,
    /// The free lists. For i < 255, the kth list holds runs of k + 1 blocks.
    /// The last list holds runs of 256 blocks or more. Each list is ordered by
    /// the sequence number of its spans, so the last entry is the tail.
    free_spans: Vec<BTreeMap<u64, Box<Span>>>,
    /// The next sequence number for a span that is appended to a free list.
    next_sequence: u64,
}

/// The number of free lists.
const FREE_LIST_COUNT: usize = 256;

impl DiscardableSharedMemoryHeap {
    /// The default constructor. `page_size` is `base::GetPageSize()`, which
    /// must be a power of two.
    pub fn new(page_size: usize) -> Self {
        debug_assert_ne!(page_size, 0);
        debug_assert!(page_size.is_power_of_two());
        Self {
            block_size: page_size,
            num_blocks: 0,
            num_free_blocks: 0,
            memory_segments: Vec::new(),
            spans: BTreeMap::new(),
            free_spans: (0..FREE_LIST_COUNT).map(|_| BTreeMap::new()).collect(),
            next_sequence: 0,
        }
    }

    /// `Grow`: grows the heap by `shared_memory`, and returns a span for the
    /// new memory. `size` must be a multiple of the block size, and the memory
    /// must be aligned to it. `deleted_callback` runs when the memory is
    /// released.
    ///
    /// # Panics
    ///
    /// Panics if the new span's keys are already in the heap, as `CHECK` does.
    pub fn grow(
        &mut self,
        shared_memory: Box<dyn DiscardableSharedMemory>,
        size: usize,
        id: i32,
        deleted_callback: Box<dyn FnOnce()>,
    ) -> Box<Span> {
        let shared_memory: Rc<dyn DiscardableSharedMemory> = Rc::from(shared_memory);
        // Memory must be aligned to block size.
        debug_assert_eq!(
            shared_memory.memory().as_ptr() as usize % self.block_size,
            0
        );
        debug_assert_eq!(size % self.block_size, 0);

        let scoped_memory_segment = ScopedMemorySegment {
            shared_memory: Rc::clone(&shared_memory),
            size,
            id,
            deleted_callback,
        };
        let span = Box::new(Span::new(
            Some(Rc::clone(&shared_memory)),
            self.block_size,
            0,
            self.size_to_blocks(size),
        ));
        assert!(!self.spans.contains_key(&span_begin_key(&span)));
        assert!(!self.spans.contains_key(&span_end_key(&span)));
        self.register_span(&span);
        self.num_blocks = self.num_blocks.wrapping_add(span.num_blocks());
        // Start tracking if segment is resident by adding it to |memory_segments_|.
        self.memory_segments.push(scoped_memory_segment);
        span
    }

    /// `MergeIntoFreeLists`: merges `span` into the free lists, coalescing it
    /// with the neighbouring free spans when possible.
    pub fn merge_into_free_lists(&mut self, span: Box<Span>) {
        // First add length of |span| to |num_free_blocks_|.
        self.num_free_blocks = self.num_free_blocks.wrapping_add(span.num_blocks());

        // Merge with previous span if possible.
        let mut begin_key = span_begin_key(&span);
        begin_key.1 = begin_key.1.wrapping_sub(1);
        if let Some(prev_data) = self.spans.get(&begin_key).cloned() {
            if prev_data.borrow().in_free_list() {
                let prev = self.remove_from_free_list(&prev_data);
                debug_assert_eq!(
                    prev.first_block().wrapping_add(prev.num_blocks()),
                    span.first_block()
                );
                self.unregister_span(&prev);
                if span.num_blocks() > 1 {
                    self.spans.remove(&span_begin_key(&span));
                }
                {
                    let mut data = span.data.borrow_mut();
                    data.first_block = data.first_block.wrapping_sub(prev.num_blocks());
                    data.num_blocks = data.num_blocks.wrapping_add(prev.num_blocks());
                }
                self.spans
                    .insert(span_begin_key(&span), Rc::clone(&span.data));
            }
        }

        // Merge with next span if possible.
        let mut end_key = span_end_key(&span);
        end_key.1 = end_key.1.wrapping_add(1);
        if let Some(next_data) = self.spans.get(&end_key).cloned() {
            if next_data.borrow().in_free_list() {
                let next = self.remove_from_free_list(&next_data);
                debug_assert_eq!(
                    next.first_block(),
                    span.first_block().wrapping_add(span.num_blocks())
                );
                self.unregister_span(&next);
                if span.num_blocks() > 1 {
                    self.spans.remove(&span_end_key(&span));
                }
                {
                    let mut data = span.data.borrow_mut();
                    data.num_blocks = data.num_blocks.wrapping_add(next.num_blocks());
                }
                self.spans
                    .insert(span_end_key(&span), Rc::clone(&span.data));
            }
        }

        self.insert_into_free_list(span);
    }

    /// `Split`: splits an allocated `span` into a span of `blocks` blocks, which
    /// `span` becomes, and a leftover span of the other blocks, which is
    /// returned.
    ///
    /// # Panics
    ///
    /// Panics unless `0 < blocks < span.num_blocks()`, as `CHECK` does.
    pub fn split(&mut self, span: &Span, blocks: usize) -> Box<Span> {
        debug_assert_ne!(blocks, 0);
        let (shared_memory, first_block, num_blocks) = {
            let data = span.data.borrow();
            (
                data.shared_memory.clone(),
                data.first_block,
                data.num_blocks,
            )
        };
        assert!(blocks < num_blocks);
        let leftover = Box::new(Span::new(
            shared_memory,
            self.block_size,
            first_block.wrapping_add(blocks),
            num_blocks.wrapping_sub(blocks),
        ));
        assert!(leftover.num_blocks() == 1 || !self.spans.contains_key(&span_begin_key(&leftover)));
        self.register_span(&leftover);
        span.data.borrow_mut().num_blocks = blocks;
        self.spans.insert(span_end_key(span), Rc::clone(&span.data));
        leftover
    }

    /// `SearchFreeLists`: finds a free span for `blocks` blocks. The span is
    /// taken out of the free lists and carved to `blocks`. A span is used if it
    /// is no bigger than `blocks + slack`.
    ///
    /// # Panics
    ///
    /// Panics if `blocks` is 0, as `CHECK` does.
    pub fn search_free_lists(&mut self, blocks: usize, slack: usize) -> Option<Box<Span>> {
        assert_ne!(blocks, 0);
        let mut length = blocks;
        let max_length = blocks.wrapping_add(slack);

        // Search array of free lists for a suitable span.
        while length < FREE_LIST_COUNT {
            if let Some(tail) = self.free_list(length - 1).last_key_value() {
                // Return the most recently used span located in tail.
                let data = Rc::clone(&tail.1.data);
                return Some(self.carve(&data, blocks));
            }
            // Return early after surpassing |max_length|.
            length += 1;
            if length > max_length {
                return None;
            }
        }

        // Search overflow free list for a suitable span. Starting with the most
        // recently used span located in tail and moving towards head.
        let candidate = self
            .free_list(FREE_LIST_COUNT - 1)
            .values()
            .rev()
            .find(|span| {
                let num_blocks = span.num_blocks();
                num_blocks >= blocks && num_blocks <= max_length
            })
            .map(|span| Rc::clone(&span.data));
        candidate.map(|data| self.carve(&data, blocks))
    }

    /// `ReleaseFreeMemory`: releases the segments that are not in use.
    pub fn release_free_memory(&mut self) {
        // Release all free segments after putting the used segments first.
        let segments = std::mem::take(&mut self.memory_segments);
        let mut used = Vec::new();
        let mut free = Vec::new();
        for segment in segments {
            if segment.is_used(self) {
                used.push(segment);
            } else {
                free.push(segment);
            }
        }
        self.memory_segments = used;
        for segment in free {
            segment.destroy(self);
        }
    }

    /// `ReleasePurgedMemory`: releases the segments that are not resident.
    pub fn release_purged_memory(&mut self) {
        // Release all purged segments after putting the resident segments first.
        let segments = std::mem::take(&mut self.memory_segments);
        let mut resident = Vec::new();
        let mut purged = Vec::new();
        for segment in segments {
            if segment.is_resident(self) {
                resident.push(segment);
            } else {
                purged.push(segment);
            }
        }
        self.memory_segments = resident;
        for segment in purged {
            segment.destroy(self);
        }
    }

    /// `GetSize`: the total bytes of memory in the heap.
    pub fn get_size(&self) -> usize {
        self.blocks_to_size(self.num_blocks)
    }

    /// `GetFreelistSize`: the bytes of memory in the free lists.
    pub fn get_freelist_size(&self) -> usize {
        self.blocks_to_size(self.num_free_blocks)
    }

    /// `OnMemoryDump`: dumps the memory statistics for chrome://tracing.
    /// Always returns `true`.
    pub fn on_memory_dump(&self, args: MemoryDumpArgs, pmd: &mut dyn ProcessMemoryDump) -> bool {
        // Keep track of some metrics that are specific to the
        // DiscardableSharedMemoryHeap, which aren't covered by the individual dumps
        // for each segment below.
        let total_dump = pmd.create_allocator_dump(&format!(
            "discardable/child_0x{:X}",
            self as *const Self as usize
        ));
        pmd.add_scalar(
            total_dump,
            "freelist_size",
            UNITS_BYTES,
            self.blocks_to_size(self.num_free_blocks) as u64,
        );

        if args.level_of_detail == MemoryDumpLevelOfDetail::Background {
            // These metrics (size and virtual size) are also reported by each
            // individual segment. If we report both, then the counts are artificially
            // inflated in detailed dumps, depending on aggregation (for instance, in
            // about:tracing's UI).
            pmd.add_scalar(
                total_dump,
                NAME_SIZE,
                UNITS_BYTES,
                self.blocks_to_size(self.num_blocks.wrapping_sub(self.num_free_blocks)) as u64,
            );
            pmd.add_scalar(
                total_dump,
                "virtual_size",
                UNITS_BYTES,
                self.blocks_to_size(self.num_blocks) as u64,
            );
            if let Some(resident_size) = self.get_resident_size(pmd) {
                pmd.add_scalar(
                    total_dump,
                    "resident_size",
                    UNITS_BYTES,
                    resident_size as u64,
                );
            }
        } else {
            // This iterates over all the memory allocated by the heap, and calls
            // |OnMemoryDump| for each. It does not contain any information about the
            // DiscardableSharedMemoryHeap itself.
            for segment in &self.memory_segments {
                segment.on_memory_dump(self, pmd);
            }
        }
        true
    }

    /// `CreateMemoryAllocatorDump`: a dump for `span` with its size. A `None`
    /// span, or one whose memory was released, gives a dump of size 0.
    ///
    /// # Panics
    ///
    /// Panics if the span is not in a segment of this heap, as `CHECK` does.
    pub fn create_memory_allocator_dump(
        &self,
        span: Option<&Span>,
        name: &str,
        pmd: &mut dyn ProcessMemoryDump,
    ) -> DumpId {
        let Some(span) = span.filter(|span| span.shared_memory().is_some()) else {
            let dump = pmd.create_allocator_dump(name);
            pmd.add_scalar(dump, NAME_SIZE, UNITS_BYTES, 0);
            return dump;
        };
        let Some(segment) = self
            .memory_segments
            .iter()
            .find(|segment| segment.contains_span(span))
        else {
            panic!("span is not in a segment of the heap");
        };
        segment.create_memory_allocator_dump(self, span, name, pmd)
    }

    /// `InsertIntoFreeList`: appends `span` to the free list for its size.
    fn insert_into_free_list(&mut self, span: Box<Span>) {
        debug_assert!(span.data.borrow().free_list.is_none());
        let (num_blocks, index) = {
            let data = span.data.borrow();
            (
                data.num_blocks,
                data.num_blocks.min(FREE_LIST_COUNT).wrapping_sub(1),
            )
        };
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        span.data.borrow_mut().free_list = Some((index, sequence));
        debug_assert!(num_blocks > 0);
        self.free_list_mut(index).insert(sequence, span);
    }

    /// `RemoveFromFreeList`: takes `span` out of its free list.
    fn remove_from_free_list(&mut self, data: &Rc<RefCell<SpanData>>) -> Box<Span> {
        let position = data.borrow().free_list;
        debug_assert!(position.is_some());
        let span = match position {
            Some((index, sequence)) => {
                data.borrow_mut().free_list = None;
                self.free_list_mut(index).remove(&sequence)
            }
            None => None,
        };
        span.unwrap_or_else(|| {
            Box::new(Span {
                data: Rc::clone(data),
            })
        })
    }

    /// `Carve`: takes `span` out of the free lists, and gives back its first
    /// `blocks` blocks. The rest goes back to the free lists.
    fn carve(&mut self, span: &Rc<RefCell<SpanData>>, blocks: usize) -> Box<Span> {
        let serving = self.remove_from_free_list(span);
        let extra = serving.num_blocks().wrapping_sub(blocks);
        if extra != 0 {
            let (shared_memory, first_block) = {
                let data = serving.data.borrow();
                (data.shared_memory.clone(), data.first_block)
            };
            let mut leftover = Box::new(Span::new(
                shared_memory,
                self.block_size,
                first_block.wrapping_add(blocks),
                extra,
            ));
            leftover.set_is_locked(false);
            assert!(extra == 1 || !self.spans.contains_key(&span_begin_key(&leftover)));
            self.register_span(&leftover);
            // No need to coalesce as the previous span of |leftover| was just split
            // and the next span of |leftover| was not previously coalesced with
            // |span|.
            self.insert_into_free_list(leftover);
            serving.data.borrow_mut().num_blocks = blocks;
            self.spans
                .insert(span_end_key(&serving), Rc::clone(&serving.data));
        }

        // |serving| is no longer in the free list, remove its length from
        // |num_free_blocks_|.
        assert!(self.num_free_blocks >= serving.num_blocks());
        self.num_free_blocks -= serving.num_blocks();
        serving
    }

    /// `RegisterSpan`.
    fn register_span(&mut self, span: &Span) {
        self.spans
            .insert(span_begin_key(span), Rc::clone(&span.data));
        if span.num_blocks() > 1 {
            self.spans.insert(span_end_key(span), Rc::clone(&span.data));
        }
    }

    /// `UnregisterSpan`.
    ///
    /// # Panics
    ///
    /// Panics if the span is not registered under its keys, as `CHECK` does.
    fn unregister_span(&mut self, span: &Span) {
        self.check_registered(span_begin_key(span), span);
        self.spans.remove(&span_begin_key(span));
        if span.num_blocks() > 1 {
            self.check_registered(span_end_key(span), span);
            self.spans.remove(&span_end_key(span));
        }
    }

    /// `CHECK_EQ(spans_[key], span)`.
    fn check_registered(&self, key: SpanKey, span: &Span) {
        let registered = self
            .spans
            .get(&key)
            .is_some_and(|data| Rc::ptr_eq(data, &span.data));
        assert!(registered, "span is not registered in the heap");
    }

    /// `IsMemoryUsed`.
    fn is_memory_used(&self, shared_memory: &Rc<dyn DiscardableSharedMemory>, size: usize) -> bool {
        let blocks = self.size_to_blocks(size);
        let Some(span) = self.spans.get(&(address_of(shared_memory), 0)) else {
            panic!("segment has no first span");
        };
        let (num_blocks, in_free_list) = {
            let data = span.borrow();
            (data.num_blocks, data.in_free_list())
        };
        assert!(num_blocks <= blocks);
        // Memory is used if first span is not in free list or shorter than segment.
        !in_free_list || num_blocks != blocks
    }

    /// `IsMemoryResident`.
    fn is_memory_resident(&self, shared_memory: &Rc<dyn DiscardableSharedMemory>) -> bool {
        shared_memory.is_memory_resident()
    }

    /// `ReleaseMemory`: removes the spans of a segment from the heap.
    fn release_memory(&mut self, shared_memory: &Rc<dyn DiscardableSharedMemory>, size: usize) {
        let mut offset = 0usize;
        let end = self.size_to_blocks(size);
        while offset < end {
            let Some(data) = self
                .spans
                .get(&(address_of(shared_memory), offset))
                .cloned()
            else {
                panic!("segment has no span at an offset");
            };
            let span = Span {
                data: Rc::clone(&data),
            };
            self.unregister_span(&span);
            data.borrow_mut().shared_memory = None;
            let num_blocks = span.num_blocks();
            offset = offset.wrapping_add(num_blocks);
            assert!(self.num_blocks >= num_blocks);
            self.num_blocks -= num_blocks;
            // If |span| is in the free list, remove it and update |num_free_blocks_|.
            if data.borrow().in_free_list() {
                debug_assert!(self.num_free_blocks >= num_blocks);
                self.num_free_blocks = self.num_free_blocks.saturating_sub(num_blocks);
                drop(self.remove_from_free_list(&data));
            }
        }
    }

    /// `OnMemoryDump(shared_memory, size, segment_id, pmd)` of the heap.
    fn segment_on_memory_dump(
        &self,
        shared_memory: &Rc<dyn DiscardableSharedMemory>,
        size: usize,
        segment_id: i32,
        pmd: &mut dyn ProcessMemoryDump,
    ) {
        let mut allocated_objects_count = 0u64;
        let mut allocated_objects_size_in_blocks = 0usize;
        let mut locked_objects_size_in_blocks = 0usize;
        let mut offset = 0usize;
        let end = self.size_to_blocks(size);
        while offset < end {
            let Some(span) = self.spans.get(&(address_of(shared_memory), offset)) else {
                panic!("segment has no span at an offset");
            };
            let (num_blocks, in_free_list, is_locked) = {
                let data = span.borrow();
                (data.num_blocks, data.in_free_list(), data.is_locked)
            };
            if !in_free_list {
                allocated_objects_size_in_blocks =
                    allocated_objects_size_in_blocks.wrapping_add(num_blocks);
                locked_objects_size_in_blocks = locked_objects_size_in_blocks
                    .wrapping_add(if is_locked { num_blocks } else { 0 });
                allocated_objects_count += 1;
            }
            offset = offset.wrapping_add(num_blocks);
        }

        let segment_dump_name = format!("discardable/segment_{segment_id}");
        let segment_dump = pmd.create_allocator_dump(&segment_dump_name);
        pmd.add_scalar(segment_dump, "virtual_size", UNITS_BYTES, size as u64);

        let obj_dump = pmd.create_allocator_dump(&format!("{segment_dump_name}/allocated_objects"));
        pmd.add_scalar(
            obj_dump,
            NAME_OBJECT_COUNT,
            UNITS_OBJECTS,
            allocated_objects_count,
        );
        pmd.add_scalar(
            obj_dump,
            NAME_SIZE,
            UNITS_BYTES,
            self.blocks_to_size(allocated_objects_size_in_blocks) as u64,
        );
        pmd.add_scalar(
            obj_dump,
            "locked_size",
            UNITS_BYTES,
            self.blocks_to_size(locked_objects_size_in_blocks) as u64,
        );
        // The memory is owned by the client process (current).
        shared_memory.create_shared_memory_ownership_edge(segment_dump, pmd, true);
    }

    /// `GetResidentSize`: the resident bytes of the free spans, or `None` if
    /// the system cannot tell for one of them.
    fn get_resident_size(&self, pmd: &dyn ProcessMemoryDump) -> Option<usize> {
        let mut resident_size = 0usize;
        // Each free list holds spans. Visit each of them.
        for span_list in &self.free_spans {
            for span in span_list.values() {
                let resident_in_span = {
                    let memory = span.memory();
                    pmd.count_resident_bytes(&memory)?
                };
                resident_size = resident_size.saturating_add(resident_in_span);
            }
        }
        Some(resident_size)
    }

    /// `BlocksToSize`.
    fn blocks_to_size(&self, blocks: usize) -> usize {
        self.block_size.saturating_mul(blocks)
    }

    /// `SizeToBlocks`.
    fn size_to_blocks(&self, size: usize) -> usize {
        size / self.block_size
    }

    /// The free list `index`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not a free list, which cannot happen.
    fn free_list(&self, index: usize) -> &BTreeMap<u64, Box<Span>> {
        let Some(list) = self.free_spans.get(index) else {
            panic!("no free list {index}");
        };
        list
    }

    /// The free list `index`, for changes.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not a free list, which cannot happen.
    fn free_list_mut(&mut self, index: usize) -> &mut BTreeMap<u64, Box<Span>> {
        let Some(list) = self.free_spans.get_mut(index) else {
            panic!("no free list {index}");
        };
        list
    }
}

impl Drop for DiscardableSharedMemoryHeap {
    /// The destructor: releases every segment, then checks that no memory is
    /// left.
    fn drop(&mut self) {
        let segments = std::mem::take(&mut self.memory_segments);
        for segment in segments {
            segment.destroy(self);
        }
        debug_assert_eq!(self.num_blocks, 0);
        debug_assert_eq!(self.num_free_blocks, 0);
        debug_assert!(self.free_spans.iter().all(BTreeMap::is_empty));
    }
}

#[cfg(test)]
mod tests;
