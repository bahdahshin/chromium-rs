// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/mapped_memory.h` and `.cc`: the manager of the
//! shared memory that the client gives the service. It hands out blocks from
//! chunks of transfer buffers, and gives dedicated chunks to large requests.
//!
//! The C++ returns spans, and passes pointers back to free them. Here a
//! [`MappedBlock`] is the span: it names the chunk, the offset and the size,
//! and it keeps the buffer, so that the memory can be read and written. The
//! manager is a shared handle, since the dedicated chunks and the scoped
//! pointers give it back when they are released, as the C++ raw pointers do.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::mem::size_of;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU32, Ordering};

use gpu_command_buffer_s1::buffer::{get_buffer_guid_for_tracing, Buffer};
use gpu_command_buffer_s1::constants::TransferBufferAllocationOption;
use third_party_api::crypto::Digest;

use crate::cmd_buffer_helper::CommandBufferHelper;
use crate::fenced_allocator::{
    FencedAllocatorWrapper, Offset, State, ALLOC_ALIGNMENT, INVALID_OFFSET,
};
use crate::memory_dump::{
    MemoryDumpArgs, MemoryDumpLevelOfDetail, ProcessMemoryDump, NAME_SIZE, UNITS_BYTES,
};

/// The process-unique IDs of the managers, for the names of their dumps. The
/// first one is 0, as `base::AtomicSequenceNumber` gives.
static NEXT_MAPPED_MEMORY_MANAGER_TRACING_ID: AtomicU32 = AtomicU32::new(0);

/// A block of a chunk: the `base::span<uint8_t>` of the C++ API. It names the
/// chunk (`shm_id`) and the offset in it, and it holds the buffer. An empty
/// block is what the C++ returns when an allocation fails.
#[derive(Clone, Default)]
pub struct MappedBlock {
    buffer: Option<Rc<Buffer>>,
    shm_id: i32,
    offset: u32,
    size: u32,
}

impl MappedBlock {
    /// An empty block.
    pub fn empty() -> Self {
        Self {
            buffer: None,
            shm_id: -1,
            offset: 0,
            size: 0,
        }
    }

    /// `empty()`: true for an empty block. A block of size 0 is empty too.
    pub fn is_empty(&self) -> bool {
        self.buffer.is_none() || self.size == 0
    }

    /// `size()`: the size of the block, in bytes.
    pub fn size(&self) -> u32 {
        if self.is_empty() {
            0
        } else {
            self.size
        }
    }

    /// The shared memory ID of the chunk.
    pub fn shm_id(&self) -> i32 {
        self.shm_id
    }

    /// `shm_offset`: the offset of the block in its chunk.
    pub fn offset(&self) -> u32 {
        self.offset
    }

    /// `data()`: the address of the block, as the pair of the chunk and the
    /// offset. None for an empty block.
    pub fn address(&self) -> Option<(i32, u32)> {
        (!self.is_empty()).then_some((self.shm_id, self.offset))
    }

    /// The buffer that the block is in.
    pub fn buffer(&self) -> Option<&Rc<Buffer>> {
        self.buffer.as_ref()
    }

    /// `first(len)`: the first `len` bytes of the block, or all of it when it
    /// is shorter.
    pub fn first(&self, len: u32) -> MappedBlock {
        let mut block = self.clone();
        block.size = len.min(self.size());
        block
    }

    /// Reads `len` bytes at `offset` of the block. None if the range is not in
    /// the block.
    pub fn read(&self, offset: u32, len: u32) -> Option<Vec<u8>> {
        let end = u64::from(offset) + u64::from(len);
        if self.is_empty() || end > u64::from(self.size) {
            return None;
        }
        self.buffer
            .as_ref()?
            .read_bytes(self.offset.checked_add(offset)?, len)
    }

    /// Writes `data` at `offset` of the block. Returns false if the range is
    /// not in the block.
    pub fn write(&self, offset: u32, data: &[u8]) -> bool {
        let Ok(len) = u32::try_from(data.len()) else {
            return false;
        };
        let end = u64::from(offset) + u64::from(len);
        if self.is_empty() || end > u64::from(self.size) {
            return false;
        }
        match (self.buffer.as_ref(), self.offset.checked_add(offset)) {
            (Some(buffer), Some(at)) => buffer.write_bytes(at, data),
            _ => false,
        }
    }
}

/// `MemoryChunk`: a transfer buffer that blocks are sub-allocated from.
pub struct MemoryChunk {
    shm_id: i32,
    shm: Rc<Buffer>,
    allocator: FencedAllocatorWrapper,
    helper: Rc<RefCell<CommandBufferHelper>>,
}

impl MemoryChunk {
    /// `MemoryChunk(shm_id, shm, helper)`.
    pub fn new(shm_id: i32, shm: Rc<Buffer>, helper: Rc<RefCell<CommandBufferHelper>>) -> Self {
        let allocator = FencedAllocatorWrapper::new(shm.size());
        Self {
            shm_id,
            shm,
            allocator,
            helper,
        }
    }

    /// `GetLargestFreeSizeWithoutWaiting()`.
    pub fn get_largest_free_size_without_waiting(&mut self) -> u32 {
        let mut helper = self.helper.borrow_mut();
        self.allocator.get_largest_free_size(&mut helper)
    }

    /// `GetLargestFreeSizeWithWaiting()`.
    pub fn get_largest_free_size_with_waiting(&self) -> u32 {
        self.allocator.get_largest_free_or_pending_size()
    }

    /// `GetSize()`: the size of the chunk.
    pub fn get_size(&self) -> u32 {
        self.shm.size()
    }

    /// `shm_id()`.
    pub fn shm_id(&self) -> i32 {
        self.shm_id
    }

    /// `shared_memory()`.
    pub fn shared_memory(&self) -> &Rc<Buffer> {
        &self.shm
    }

    /// `Alloc(size)`: a block of the chunk, or an empty block when there is no
    /// room.
    pub fn alloc(&mut self, size: u32) -> MappedBlock {
        let offset = {
            let mut helper = self.helper.borrow_mut();
            self.allocator.alloc(&mut helper, size)
        };
        match offset {
            Some(offset) => MappedBlock {
                buffer: Some(self.shm.clone()),
                shm_id: self.shm_id,
                offset,
                size,
            },
            None => MappedBlock::empty(),
        }
    }

    /// `GetOffset(pointer)`: the offset of the block in the chunk. An empty
    /// block gives [`INVALID_OFFSET`], as the C++ null pointer does.
    pub fn get_offset(&self, block: &MappedBlock) -> Offset {
        if block.is_empty() {
            INVALID_OFFSET
        } else {
            block.offset
        }
    }

    /// `IsInChunk(pointer)`: true if the block is in this chunk.
    pub fn is_in_chunk(&self, block: &MappedBlock) -> bool {
        !block.is_empty() && block.shm_id == self.shm_id
    }

    /// `Free(pointer)`.
    pub fn free(&mut self, block: &MappedBlock) {
        self.allocator.free(block.offset);
    }

    /// `FreePendingToken(pointer, token)`.
    pub fn free_pending_token(&mut self, block: &MappedBlock, token: i32) {
        self.allocator.free_pending_token(block.offset, token);
    }

    /// `FreeUnused()`.
    pub fn free_unused(&mut self) {
        let mut helper = self.helper.borrow_mut();
        self.allocator.free_unused(&mut helper);
    }

    /// `GetFreeSize()`.
    pub fn get_free_size(&mut self) -> u32 {
        let mut helper = self.helper.borrow_mut();
        self.allocator.get_free_size(&mut helper)
    }

    /// `InUseOrFreePending()`.
    pub fn in_use_or_free_pending(&self) -> bool {
        self.allocator.in_use_or_free_pending()
    }

    /// `bytes_in_use()`.
    pub fn bytes_in_use(&self) -> u32 {
        self.allocator.bytes_in_use()
    }

    /// `GetPointerStatusForTest(pointer, token_if_pending)`.
    pub fn get_pointer_status_for_test(
        &self,
        block: &MappedBlock,
        token_if_pending: Option<&mut i32>,
    ) -> State {
        self.allocator
            .get_pointer_status_for_test(block.offset, token_if_pending)
    }
}

/// `MappedMemoryManager::MemoryLimit::kNoLimit`.
pub const NO_LIMIT: usize = 0;

/// The state of a manager, shared by its handles, the dedicated chunks and the
/// scoped pointers.
struct Inner {
    helper: Rc<RefCell<CommandBufferHelper>>,
    /// The size a chunk is rounded up to.
    chunk_size_multiple: u32,
    /// Chunks that can be sub-allocated from and reused. They are never
    /// dedicated.
    chunks: Vec<MemoryChunk>,
    /// Chunks from `alloc_dedicated_chunk`, keyed by shm ID.
    dedicated_chunks: BTreeMap<i32, Rc<Buffer>>,
    allocated_memory: usize,
    max_free_bytes: usize,
    max_allocated_bytes: usize,
    dedicated_memory_for_testing: usize,
    max_dedicated_bytes: usize,
    /// A process-unique ID that names the memory dumps of this manager.
    tracing_id: u32,
}

impl Drop for Inner {
    /// `~MappedMemoryManager()`: destroys the transfer buffers of the chunks.
    fn drop(&mut self) {
        // The dedicated chunks hold a weak reference to the manager, so they
        // must all be gone when it is destroyed.
        debug_assert!(self.dedicated_chunks.is_empty());
        let mut helper = self.helper.borrow_mut();
        helper.ordering_barrier();
        for chunk in &self.chunks {
            helper
                .command_buffer()
                .destroy_transfer_buffer(chunk.shm_id());
        }
    }
}

/// `MappedMemoryManager`: allocates blocks of shared memory for the client.
#[derive(Clone)]
pub struct MappedMemoryManager {
    inner: Rc<RefCell<Inner>>,
}

impl MappedMemoryManager {
    /// `MappedMemoryManager(helper, unused_memory_reclaim_limit)`. When the
    /// unused memory is over the limit, the pending memory is reclaimed before
    /// more is allocated.
    pub fn new(
        helper: Rc<RefCell<CommandBufferHelper>>,
        unused_memory_reclaim_limit: usize,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                helper,
                chunk_size_multiple: ALLOC_ALIGNMENT,
                chunks: Vec::new(),
                dedicated_chunks: BTreeMap::new(),
                allocated_memory: 0,
                max_free_bytes: unused_memory_reclaim_limit,
                max_allocated_bytes: NO_LIMIT,
                dedicated_memory_for_testing: 0,
                max_dedicated_bytes: NO_LIMIT,
                tracing_id: NEXT_MAPPED_MEMORY_MANAGER_TRACING_ID.fetch_add(1, Ordering::Relaxed),
            })),
        }
    }

    /// `chunk_size_multiple()`.
    pub fn chunk_size_multiple(&self) -> u32 {
        self.inner.borrow().chunk_size_multiple
    }

    /// `set_chunk_size_multiple(multiple)`. It is a power of two, and at least
    /// the allocation alignment.
    pub fn set_chunk_size_multiple(&self, multiple: u32) {
        debug_assert!(multiple.is_power_of_two());
        debug_assert!(multiple >= ALLOC_ALIGNMENT);
        self.inner.borrow_mut().chunk_size_multiple = multiple;
    }

    /// `max_allocated_bytes()`.
    pub fn max_allocated_bytes(&self) -> usize {
        self.inner.borrow().max_allocated_bytes
    }

    /// `set_max_allocated_bytes(max)`.
    pub fn set_max_allocated_bytes(&self, max_allocated_bytes: usize) {
        self.inner.borrow_mut().max_allocated_bytes = max_allocated_bytes;
    }

    /// `set_max_dedicated_bytes_for_testing(max)`: caps the total size of the
    /// dedicated chunks. `alloc_dedicated_chunk` fails once the cap is reached.
    pub fn set_max_dedicated_bytes_for_testing(&self, max_dedicated_bytes: usize) {
        self.inner.borrow_mut().max_dedicated_bytes = max_dedicated_bytes;
    }

    /// `Alloc(size, shm_id, shm_offset)` with the default option, which loses
    /// the context on out of memory. Returns an empty block on failure.
    pub fn alloc(&self, size: u32) -> MappedBlock {
        self.alloc_with_option(size, TransferBufferAllocationOption::LoseContextOnOOM)
    }

    /// `Alloc(size, shm_id, shm_offset, option)`. With `ReturnNullOnOOM` it
    /// returns an empty block on out of memory, instead of losing the context.
    pub fn alloc_with_option(
        &self,
        size: u32,
        option: TransferBufferAllocationOption,
    ) -> MappedBlock {
        let inner = &mut *self.inner.borrow_mut();
        if (size as usize) <= inner.allocated_memory {
            let mut total_bytes_in_use = 0usize;
            // See if any of the chunks can satisfy this request.
            for chunk in inner.chunks.iter_mut() {
                chunk.free_unused();
                total_bytes_in_use += chunk.bytes_in_use() as usize;
                if chunk.get_largest_free_size_without_waiting() >= size {
                    let block = chunk.alloc(size);
                    debug_assert!(!block.is_empty());
                    return block;
                }
            }

            // If there is a memory limit, and the total free memory is larger than
            // the limit, wait for the memory that is pending a token.
            if inner.max_free_bytes != NO_LIMIT
                && inner.allocated_memory - total_bytes_in_use >= inner.max_free_bytes
            {
                for chunk in inner.chunks.iter_mut() {
                    if chunk.get_largest_free_size_with_waiting() >= size {
                        let block = chunk.alloc(size);
                        debug_assert!(!block.is_empty());
                        return block;
                    }
                }
            }
        }

        if inner.max_allocated_bytes != NO_LIMIT
            && (inner.allocated_memory > inner.max_allocated_bytes
                || size as usize > inner.max_allocated_bytes - inner.allocated_memory)
        {
            return MappedBlock::empty();
        }

        // Make a new chunk to satisfy the request. The size is rounded up to the
        // chunk size multiple, and that must not overflow.
        let multiple = inner.chunk_size_multiple;
        let Some(safe_chunk_size) = size
            .checked_add(multiple - 1)
            .map(|rounded| rounded & !(multiple - 1))
        else {
            return MappedBlock::empty();
        };
        let (shm, id) = {
            let mut helper = inner.helper.borrow_mut();
            helper
                .command_buffer()
                .create_transfer_buffer(safe_chunk_size, 0, option)
        };
        if id < 0 {
            return MappedBlock::empty();
        }
        let Some(shm) = shm else {
            return MappedBlock::empty();
        };
        let chunk = MemoryChunk::new(id, shm, inner.helper.clone());
        inner.allocated_memory += chunk.get_size() as usize;
        inner.chunks.push(chunk);
        let Some(last) = inner.chunks.last_mut() else {
            return MappedBlock::empty();
        };
        last.alloc(size)
    }

    /// `AllocTyped<T>(count, shm_id, shm_offset, option)`. The block holds the
    /// bytes of `count` elements of `T`: Rust does not view the bytes as a
    /// slice of `T`, so the caller decodes them with [`MappedBlock::read`].
    pub fn alloc_typed<T: Copy>(
        &self,
        count: u32,
        option: TransferBufferAllocationOption,
    ) -> MappedBlock {
        let Some(byte_size) = count.checked_mul(size_of::<T>() as u32) else {
            return MappedBlock::empty();
        };
        self.alloc_with_option(byte_size, option)
    }

    /// `AllocDedicatedChunk(size)`: a chunk for one allocation, which is at
    /// offset 0. It is released when the returned handle is. Returns an invalid
    /// handle on failure.
    pub fn alloc_dedicated_chunk(&self, size: u32) -> ScopedDedicatedChunk {
        let mut inner = self.inner.borrow_mut();
        let inner = &mut *inner;
        if inner.max_allocated_bytes != NO_LIMIT
            && (inner.allocated_memory > inner.max_allocated_bytes
                || size as usize > inner.max_allocated_bytes - inner.allocated_memory)
        {
            return ScopedDedicatedChunk::default();
        }
        if inner.max_dedicated_bytes != NO_LIMIT
            && (inner.dedicated_memory_for_testing > inner.max_dedicated_bytes
                || size as usize > inner.max_dedicated_bytes - inner.dedicated_memory_for_testing)
        {
            return ScopedDedicatedChunk::default();
        }

        // Make a new chunk, so that the offset is always 0.
        let (shm, id) = {
            let mut helper = inner.helper.borrow_mut();
            helper.command_buffer().create_transfer_buffer(
                size,
                0,
                TransferBufferAllocationOption::ReturnNullOnOOM,
            )
        };
        if id < 0 {
            return ScopedDedicatedChunk::default();
        }
        let Some(shm) = shm else {
            return ScopedDedicatedChunk::default();
        };
        let shm_size = shm.size() as usize;
        let block = MappedBlock {
            buffer: Some(shm.clone()),
            shm_id: id,
            offset: 0,
            size,
        };
        inner.allocated_memory += shm_size;
        inner.dedicated_memory_for_testing += shm_size;
        inner.dedicated_chunks.insert(id, shm);
        ScopedDedicatedChunk::new(block, id, self)
    }

    /// `Free(pointer)`: frees a block of a chunk.
    pub fn free(&self, block: &MappedBlock) {
        let inner = &mut *self.inner.borrow_mut();
        match inner
            .chunks
            .iter_mut()
            .find(|chunk| chunk.is_in_chunk(block))
        {
            Some(chunk) => chunk.free(block),
            // NOTREACHED: the block is in no chunk.
            None => debug_assert!(false, "the block is in no chunk"),
        }
    }

    /// `RemoveDedicatedChunk(shm_id)`: destroys a dedicated chunk and its
    /// transfer buffer. The commands that use `shm_id` must already be in the
    /// command buffer. It is called by the handle of the chunk, and can be
    /// called early.
    ///
    /// # Panics
    ///
    /// Panics if `shm_id` is not a dedicated chunk.
    pub fn remove_dedicated_chunk(&self, shm_id: i32) {
        let inner = &mut *self.inner.borrow_mut();
        assert!(
            inner.dedicated_chunks.contains_key(&shm_id),
            "shm_id {shm_id} is not a dedicated chunk"
        );
        // The destroy is sent out of band. Without the barrier it could reach the
        // service before the commands with `shm_id` still waiting in the buffer.
        let mut helper = inner.helper.borrow_mut();
        helper.ordering_barrier();
        helper.command_buffer().destroy_transfer_buffer(shm_id);
        drop(helper);
        let Some(shm) = inner.dedicated_chunks.remove(&shm_id) else {
            return;
        };
        let size = shm.size() as usize;
        inner.allocated_memory -= size;
        inner.dedicated_memory_for_testing -= size;
    }

    /// `FreePendingToken(pointer, token)`: frees a block once the token has
    /// passed.
    pub fn free_pending_token(&self, block: &MappedBlock, token: i32) {
        let inner = &mut *self.inner.borrow_mut();
        match inner
            .chunks
            .iter_mut()
            .find(|chunk| chunk.is_in_chunk(block))
        {
            Some(chunk) => chunk.free_pending_token(block, token),
            // NOTREACHED: the block is in no chunk.
            None => debug_assert!(false, "the block is in no chunk"),
        }
    }

    /// `FreeUnused()`: frees the chunks that are no longer used, and reclaims
    /// the memory whose tokens have passed.
    pub fn free_unused(&self) {
        let inner = &mut *self.inner.borrow_mut();
        let mut i = 0;
        while i < inner.chunks.len() {
            inner.chunks[i].free_unused();
            if inner.chunks[i].bytes_in_use() == 0 {
                if inner.chunks[i].in_use_or_free_pending() {
                    inner.helper.borrow_mut().ordering_barrier();
                }
                let shm_id = inner.chunks[i].shm_id();
                inner
                    .helper
                    .borrow_mut()
                    .command_buffer()
                    .destroy_transfer_buffer(shm_id);
                inner.allocated_memory -= inner.chunks[i].get_size() as usize;
                inner.chunks.remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// `OnMemoryDump(args, pmd)`. `digest` names the buffers that have no
    /// shared memory, and `tracing_process_id` is the process of the tracing
    /// library.
    pub fn on_memory_dump(
        &self,
        args: MemoryDumpArgs,
        digest: &dyn Digest,
        tracing_process_id: u64,
        pmd: &mut dyn ProcessMemoryDump,
    ) -> bool {
        let inner = &mut *self.inner.borrow_mut();
        if args.level_of_detail == MemoryDumpLevelOfDetail::Background {
            let dump_name = format!("gpu/mapped_memory/manager_0x{:x}", inner.tracing_id);
            let dump = pmd.create_allocator_dump(&dump_name);
            pmd.add_scalar(dump, NAME_SIZE, UNITS_BYTES, inner.allocated_memory as u64);
            // Nothing more is needed in a background dump.
            return true;
        }

        for chunk in inner.chunks.iter_mut() {
            let free_size = chunk.get_free_size();
            let shm_id = chunk.shm_id();
            let size = chunk.get_size();
            let shared_memory = chunk.shared_memory().clone();
            dump_chunk(
                pmd,
                digest,
                tracing_process_id,
                inner.tracing_id,
                shm_id,
                size,
                free_size,
                &shared_memory,
            );
        }
        for (shm_id, shm) in inner.dedicated_chunks.iter() {
            dump_chunk(
                pmd,
                digest,
                tracing_process_id,
                inner.tracing_id,
                *shm_id,
                shm.size(),
                0,
                shm,
            );
        }
        true
    }

    /// `num_chunks()`: the chunks, dedicated ones included.
    pub fn num_chunks(&self) -> usize {
        let inner = self.inner.borrow();
        inner.chunks.len() + inner.dedicated_chunks.len()
    }

    /// `bytes_in_use()`.
    pub fn bytes_in_use(&self) -> usize {
        let inner = self.inner.borrow();
        let mut bytes_in_use = 0usize;
        for chunk in &inner.chunks {
            bytes_in_use += chunk.bytes_in_use() as usize;
        }
        for shm in inner.dedicated_chunks.values() {
            bytes_in_use += shm.size() as usize;
        }
        bytes_in_use
    }

    /// `allocated_memory()`.
    pub fn allocated_memory(&self) -> usize {
        self.inner.borrow().allocated_memory
    }

    /// `dedicated_memory_for_testing()`.
    pub fn dedicated_memory_for_testing(&self) -> usize {
        self.inner.borrow().dedicated_memory_for_testing
    }

    /// `GetPointerStatusForTest(pointer, token_if_pending)`. A block that is in
    /// no chunk is reported as free.
    pub fn get_pointer_status_for_test(
        &self,
        block: &MappedBlock,
        token_if_pending: Option<&mut i32>,
    ) -> State {
        let inner = &mut *self.inner.borrow_mut();
        match inner.chunks.iter().find(|chunk| chunk.is_in_chunk(block)) {
            Some(chunk) => chunk.get_pointer_status_for_test(block, token_if_pending),
            None => State::Free,
        }
    }
}

/// Writes the dump of one chunk, and its ownership edges.
#[allow(clippy::too_many_arguments)]
fn dump_chunk(
    pmd: &mut dyn ProcessMemoryDump,
    digest: &dyn Digest,
    tracing_process_id: u64,
    tracing_id: u32,
    shm_id: i32,
    size: u32,
    free_size: u32,
    shared_memory: &Buffer,
) {
    let dump_name = format!("gpu/mapped_memory/manager_0x{tracing_id:x}/chunk_0x{shm_id:x}");
    let dump = pmd.create_allocator_dump(&dump_name);
    pmd.add_scalar(dump, NAME_SIZE, UNITS_BYTES, u64::from(size));
    pmd.add_scalar(dump, "free_size", UNITS_BYTES, u64::from(free_size));
    let shared_memory_guid = shared_memory.backing().get_guid();
    const IMPORTANCE: i32 = 2;
    if !shared_memory_guid.is_zero() {
        pmd.create_shared_memory_ownership_edge(dump, shared_memory_guid, IMPORTANCE);
    } else {
        let guid = get_buffer_guid_for_tracing(digest, tracing_process_id, shm_id);
        pmd.create_shared_global_allocator_dump(guid);
        pmd.add_ownership_edge(dump, guid, IMPORTANCE);
    }
}

/// `ScopedDedicatedChunk`: a dedicated chunk, which is destroyed when the
/// handle is released or dropped. An invalid handle is the default.
#[derive(Default)]
pub struct ScopedDedicatedChunk {
    block: MappedBlock,
    shm_id: i32,
    manager: Option<Weak<RefCell<Inner>>>,
}

impl ScopedDedicatedChunk {
    /// `ScopedDedicatedChunk(span, shm_id, manager)`.
    fn new(block: MappedBlock, shm_id: i32, manager: &MappedMemoryManager) -> Self {
        Self {
            block,
            shm_id,
            manager: Some(Rc::downgrade(&manager.inner)),
        }
    }

    /// `valid()`: true unless the handle is empty.
    pub fn valid(&self) -> bool {
        self.manager.is_some()
    }

    /// `shm_id()`. -1 for an invalid handle.
    pub fn shm_id(&self) -> i32 {
        self.shm_id
    }

    /// `span()`: the block of the chunk. Empty for an invalid handle.
    pub fn span(&self) -> MappedBlock {
        self.block.clone()
    }

    /// `Reset()`: releases the chunk early. It is safe on an empty handle.
    pub fn reset(&mut self) {
        let Some(manager) = self.manager.take() else {
            return;
        };
        self.block = MappedBlock::empty();
        let shm_id = self.shm_id;
        self.shm_id = -1;
        if let Some(inner) = manager.upgrade() {
            MappedMemoryManager { inner }.remove_dedicated_chunk(shm_id);
        }
    }
}

impl Drop for ScopedDedicatedChunk {
    /// `~ScopedDedicatedChunk()`.
    fn drop(&mut self) {
        self.reset();
    }
}

/// `ScopedMappedMemoryPtr`: a block that is freed, pending its token, when the
/// pointer is released or dropped.
pub struct ScopedMappedMemoryPtr {
    buffer: MappedBlock,
    shm_id: i32,
    shm_offset: u32,
    flush_after_release: bool,
    helper: Rc<RefCell<CommandBufferHelper>>,
    mapped_memory_manager: MappedMemoryManager,
}

impl ScopedMappedMemoryPtr {
    /// `ScopedMappedMemoryPtr(size, helper, manager)`. It allocates `size`
    /// bytes, or none when `size` is 0.
    pub fn new(
        size: u32,
        helper: Rc<RefCell<CommandBufferHelper>>,
        mapped_memory_manager: MappedMemoryManager,
    ) -> Self {
        let mut ptr = Self {
            buffer: MappedBlock::empty(),
            shm_id: 0,
            shm_offset: 0,
            flush_after_release: false,
            helper,
            mapped_memory_manager,
        };
        ptr.reset(size);
        ptr
    }

    /// `valid()`: true when there is a block.
    pub fn valid(&self) -> bool {
        !self.buffer.is_empty()
    }

    /// `SetFlushAfterRelease(flush)`.
    pub fn set_flush_after_release(&mut self, flush_after_release: bool) {
        self.flush_after_release = flush_after_release;
    }

    /// `size()`.
    pub fn size(&self) -> u32 {
        self.buffer.size()
    }

    /// `shm_id()`.
    pub fn shm_id(&self) -> i32 {
        self.shm_id
    }

    /// `offset()`: the offset of the block in its chunk.
    pub fn offset(&self) -> u32 {
        self.shm_offset
    }

    /// `address()`: the address of the block, as the pair of the chunk and the
    /// offset. None when the pointer is null.
    pub fn address(&self) -> Option<(i32, u32)> {
        self.buffer.address()
    }

    /// `as_byte_span()`: the block.
    pub fn as_byte_span(&self) -> MappedBlock {
        self.buffer.clone()
    }

    /// `Release()`: frees the block, pending a token. If the flag is set, the
    /// helper is flushed afterwards.
    pub fn release(&mut self) {
        if self.valid() {
            let token = self.helper.borrow_mut().insert_token();
            self.mapped_memory_manager
                .free_pending_token(&self.buffer, token);
            self.buffer = MappedBlock::empty();
            self.shm_id = 0;
            self.shm_offset = 0;
            if self.flush_after_release {
                self.helper.borrow_mut().flush();
            }
        }
    }

    /// `Reset(new_size)`: releases the block, and allocates `new_size` bytes if
    /// it is not 0.
    pub fn reset(&mut self, new_size: u32) {
        self.release();
        if new_size != 0 {
            self.buffer = self.mapped_memory_manager.alloc(new_size);
            if let Some((shm_id, offset)) = self.buffer.address() {
                self.shm_id = shm_id;
                self.shm_offset = offset;
            }
        }
    }
}

impl Drop for ScopedMappedMemoryPtr {
    /// `~ScopedMappedMemoryPtr()`.
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
#[path = "mapped_memory_tests.rs"]
mod tests;
