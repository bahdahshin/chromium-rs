// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/dawn_client_memory_transfer_service.h` and
//! `.cc`: the memory that Dawn's wire client uses for buffers, from the
//! shared transfer buffers of the mapped memory manager.
//!
//! Dawn is not in the workspace. Its `dawn::wire::client::MemoryTransferService`
//! and its `MemoryHandle` are the traits [`MemoryTransferService`] and
//! [`MemoryHandle`] here. The handles give back their memory when they are
//! dropped, as the C++ destructors do, through a weak reference to the service.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use gpu_command_buffer_s1::constants::TransferBufferAllocationOption;
use gpu_command_buffer_s1::dawn_memory_transfer_handle::{
    MemoryTransferHandle, TransferBufferType,
};

use crate::cmd_buffer_helper::CommandBufferHelper;
use crate::mapped_memory::{MappedBlock, MappedMemoryManager, ScopedDedicatedChunk};

/// `sizeof(MemoryTransferHandle)` in the C++ layout: four 32-bit fields. The
/// serialized handle has the same layout.
pub const SERIALIZED_MEMORY_TRANSFER_HANDLE_SIZE: usize = 16;

/// `kMinSize`: dedicated transfer buffers are used for buffers of at least 4 MB.
const DEDICATED_MIN_SIZE: usize = 4 * 1024 * 1024;

/// `dawn::wire::client::MemoryTransferService::MemoryHandleUse`. This file only
/// tests for `MappedBuffer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryHandleUse {
    /// `MappedBuffer`: the memory of a buffer that is mapped.
    MappedBuffer,
}

/// `dawn::wire::client::MemoryTransferService::MemoryHandle`: the memory that
/// Dawn writes and reads, and how it is sent to the service.
pub trait MemoryHandle {
    /// `IsInitialized()`: false when the memory may hold old data.
    fn is_initialized(&self) -> bool;

    /// `GetSerializeCreateSize()`.
    fn get_serialize_create_size(&self) -> usize;

    /// `SerializeCreate(serialize_space)`. The space has
    /// `get_serialize_create_size()` bytes.
    fn serialize_create(&self, serialize_space: &mut [u8]);

    /// `GetData()`: the memory that Dawn uses.
    fn get_data(&self) -> MappedBlock;

    /// `GetSerializeDataUpdateSize(offset, size)`.
    fn get_serialize_data_update_size(&self, offset: usize, size: usize) -> usize;

    /// `SerializeDataUpdate(serialize_data, offset, size)`.
    fn serialize_data_update(&self, serialize_data: &mut [u8], offset: usize, size: usize);

    /// `DeserializeDataUpdate(deserialize_data, offset, size)`. Returns false if
    /// the range is not in the memory.
    fn deserialize_data_update(&self, deserialize_data: &[u8], offset: usize, size: usize) -> bool;
}

/// `dawn::wire::client::MemoryTransferService`: creates the memory handles.
pub trait MemoryTransferService {
    /// `CreateMemoryHandle(size, memory_handle_use)`. It may fail, and then
    /// returns None.
    fn create_memory_handle(
        &self,
        size: usize,
        memory_handle_use: MemoryHandleUse,
    ) -> Option<Box<dyn MemoryHandle>>;
}

/// The state of the service, which the handles give memory back to.
struct ServiceState {
    mapped_memory: MappedMemoryManager,
    /// Blocks to free after the next flush.
    free_blocks: Vec<MappedBlock>,
    /// Dedicated chunks to destroy after the next flush.
    free_dedicated_chunks: Vec<ScopedDedicatedChunk>,
    /// If disconnected, new handles are never created.
    disconnected: bool,
    /// If false, dedicated transfer buffers are never allocated.
    enable_dedicated_transfer_buffer: bool,
    /// `VMAllocationGranularity()`: the dedicated chunks are rounded up to it.
    vm_allocation_granularity: usize,
}

/// `DawnClientMemoryTransferService`.
pub struct DawnClientMemoryTransferService {
    state: Rc<RefCell<ServiceState>>,
}

/// `CanUseDedicatedTransferBuffer`.
fn can_use_dedicated_transfer_buffer(
    enable_dedicated_transfer_buffer: bool,
    memory_handle_use: MemoryHandleUse,
    size: usize,
) -> bool {
    // A dedicated chunk is its own shared memory region, rounded up to the
    // allocation granularity, and it is never sub-allocated or reused. Small
    // allocations stay in the pool.
    enable_dedicated_transfer_buffer
        && memory_handle_use == MemoryHandleUse::MappedBuffer
        && size >= DEDICATED_MIN_SIZE
}

/// `SerializeMemoryTransferHandle(serialize_space, handle)`. The C++ CHECKs
/// the size of the space; the alignment of a byte slice is not checked here.
fn serialize_memory_transfer_handle(serialize_space: &mut [u8], handle: &MemoryTransferHandle) {
    assert_eq!(
        serialize_space.len(),
        SERIALIZED_MEMORY_TRANSFER_HANDLE_SIZE,
        "the serialize space must be sizeof(MemoryTransferHandle)"
    );
    let words = [
        handle.size,
        handle.shm_id as u32,
        handle.shm_offset,
        handle.type_ as u32,
    ];
    for (chunk, word) in serialize_space.chunks_exact_mut(4).zip(words) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
}

impl ServiceState {
    /// `MarkHandleFree(ptr)`.
    fn mark_handle_free(&mut self, block: MappedBlock) {
        self.free_blocks.push(block);
    }

    /// `MarkDedicatedChunkFree(chunk)`.
    fn mark_dedicated_chunk_free(&mut self, chunk: ScopedDedicatedChunk) {
        self.free_dedicated_chunks.push(chunk);
    }
}

impl DawnClientMemoryTransferService {
    /// `DawnClientMemoryTransferService(mapped_memory, enable_dedicated)`.
    /// `vm_allocation_granularity` is `base::SysInfo::VMAllocationGranularity()`,
    /// which the caller gives.
    pub fn new(
        mapped_memory: MappedMemoryManager,
        enable_dedicated_transfer_buffer: bool,
        vm_allocation_granularity: usize,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(ServiceState {
                mapped_memory,
                free_blocks: Vec::new(),
                free_dedicated_chunks: Vec::new(),
                disconnected: false,
                enable_dedicated_transfer_buffer,
                vm_allocation_granularity,
            })),
        }
    }

    /// `AllocateSharedTransferBuffer(size, handle)`: a block of a shared
    /// transfer buffer, and the metadata in `handle`. Empty on failure.
    fn allocate_shared_transfer_buffer(
        &self,
        size: usize,
        handle: &mut MemoryTransferHandle,
    ) -> MappedBlock {
        let state = self.state.borrow();
        let Ok(size_u32) = u32::try_from(size) else {
            return MappedBlock::empty();
        };
        if state.disconnected {
            return MappedBlock::empty();
        }
        handle.size = size_u32;
        handle.type_ = TransferBufferType::Shared;

        // If the size is zero, allocate one byte, so that later calls do not fail.
        let alloc_size = if size == 0 { 1 } else { size_u32 };
        let block = state
            .mapped_memory
            .alloc_with_option(alloc_size, TransferBufferAllocationOption::ReturnNullOnOOM);
        if let Some((shm_id, shm_offset)) = block.address() {
            handle.shm_id = shm_id;
            handle.shm_offset = shm_offset;
        }
        block
    }

    /// `AllocateDedicatedChunk(size)`: a whole chunk for this allocation,
    /// rounded up to the allocation granularity. Invalid on failure.
    fn allocate_dedicated_chunk(&self, size: usize) -> ScopedDedicatedChunk {
        let state = self.state.borrow();
        debug_assert!(size > 0);
        debug_assert!(!state.disconnected);
        // The chunk size is a multiple of the granularity, which the WebGPU feature
        // SharedBufferMemoryHostPointer requires.
        let alignment = state.vm_allocation_granularity;
        // Reject sizes that would overflow when they are rounded up.
        if alignment == 0 || size > (u32::MAX as usize) - alignment + 1 {
            return ScopedDedicatedChunk::default();
        }
        let aligned_size = size.div_ceil(alignment) * alignment;
        let Ok(aligned_size) = u32::try_from(aligned_size) else {
            return ScopedDedicatedChunk::default();
        };
        state.mapped_memory.alloc_dedicated_chunk(aligned_size)
    }

    /// `FreeHandles(helper)`: frees the memory of the handles that were
    /// dropped, once the commands that use it have been flushed. The token
    /// that is inserted here is what they wait for.
    pub fn free_handles(&self, helper: &Rc<RefCell<CommandBufferHelper>>) {
        let to_free = std::mem::take(&mut self.state.borrow_mut().free_blocks);
        if !to_free.is_empty() {
            let token = helper.borrow_mut().insert_token();
            let mapped_memory = self.state.borrow().mapped_memory.clone();
            for block in &to_free {
                mapped_memory.free_pending_token(block, token);
            }
        }
        // Each of these issues an ordering barrier followed by an out-of-band
        // DestroyTransferBuffer, so the commands that use them are already in the
        // command buffer. They are dropped without the state borrowed.
        let dedicated = std::mem::take(&mut self.state.borrow_mut().free_dedicated_chunks);
        drop(dedicated);
    }

    /// `Disconnect()`: from now on, no handle is created.
    pub fn disconnect(&self) {
        self.state.borrow_mut().disconnected = true;
    }
}

impl MemoryTransferService for DawnClientMemoryTransferService {
    /// `CreateMemoryHandle(size, memory_handle_use)`.
    fn create_memory_handle(
        &self,
        size: usize,
        memory_handle_use: MemoryHandleUse,
    ) -> Option<Box<dyn MemoryHandle>> {
        let enable = {
            let state = self.state.borrow();
            if state.disconnected {
                return None;
            }
            state.enable_dedicated_transfer_buffer
        };
        if can_use_dedicated_transfer_buffer(enable, memory_handle_use, size) {
            let chunk = self.allocate_dedicated_chunk(size);
            if chunk.valid() {
                return Some(Box::new(MemoryHandleImplWithDedicatedChunk {
                    chunk,
                    requested_size: size,
                    service: Rc::downgrade(&self.state),
                }));
            }
            // Fall back to a shared transfer buffer if the dedicated chunk could not
            // be allocated.
        }

        let mut handle = MemoryTransferHandle {
            size: 0,
            shm_id: 0,
            shm_offset: 0,
            type_: TransferBufferType::Shared,
        };
        let buffer = self.allocate_shared_transfer_buffer(size, &mut handle);
        if buffer.is_empty() {
            return None;
        }
        Some(Box::new(MemoryHandleImpl {
            buffer,
            handle,
            service: Rc::downgrade(&self.state),
        }))
    }
}

/// `MemoryHandleImpl`: a handle on a block of a shared transfer buffer.
struct MemoryHandleImpl {
    buffer: MappedBlock,
    handle: MemoryTransferHandle,
    service: Weak<RefCell<ServiceState>>,
}

impl Drop for MemoryHandleImpl {
    /// `~MemoryHandleImpl()`. The memory can be freed only once the service has
    /// consumed it, so the block is put on the list for the next flush.
    fn drop(&mut self) {
        if let Some(service) = self.service.upgrade() {
            service.borrow_mut().mark_handle_free(self.buffer.clone());
        }
    }
}

impl MemoryHandle for MemoryHandleImpl {
    /// The shared transfer buffer may be reused from a pool and hold old data.
    fn is_initialized(&self) -> bool {
        false
    }

    fn get_serialize_create_size(&self) -> usize {
        SERIALIZED_MEMORY_TRANSFER_HANDLE_SIZE
    }

    fn serialize_create(&self, serialize_space: &mut [u8]) {
        serialize_memory_transfer_handle(serialize_space, &self.handle);
    }

    fn get_data(&self) -> MappedBlock {
        self.buffer.clone()
    }

    /// No data is serialized, since the memory is shared.
    fn get_serialize_data_update_size(&self, _offset: usize, _size: usize) -> usize {
        0
    }

    /// No data is serialized, since the memory is shared.
    fn serialize_data_update(&self, serialize_data: &mut [u8], offset: usize, size: usize) {
        debug_assert_eq!(
            serialize_data.len(),
            self.get_serialize_data_update_size(offset, size)
        );
    }

    fn deserialize_data_update(
        &self,
        deserialize_data: &[u8],
        offset: usize,
        _size: usize,
    ) -> bool {
        let buffer_size = self.buffer.size() as usize;
        if offset > buffer_size || deserialize_data.len() > buffer_size - offset {
            return false;
        }
        // No data is deserialized, since the memory is shared.
        debug_assert!(deserialize_data.is_empty());
        true
    }
}

/// `MemoryHandleImplWithDedicatedChunk`: a handle on a dedicated chunk.
struct MemoryHandleImplWithDedicatedChunk {
    chunk: ScopedDedicatedChunk,
    requested_size: usize,
    service: Weak<RefCell<ServiceState>>,
}

impl Drop for MemoryHandleImplWithDedicatedChunk {
    /// `~MemoryHandleImplWithDedicatedChunk()`. Destroying the chunk destroys its
    /// transfer buffer, which must wait until the wire commands that use it are
    /// in the command buffer.
    fn drop(&mut self) {
        let chunk = std::mem::take(&mut self.chunk);
        if let Some(service) = self.service.upgrade() {
            service.borrow_mut().mark_dedicated_chunk_free(chunk);
        }
    }
}

impl MemoryHandle for MemoryHandleImplWithDedicatedChunk {
    /// A dedicated chunk is always a new shared memory region, which is zeroed.
    fn is_initialized(&self) -> bool {
        true
    }

    fn get_serialize_create_size(&self) -> usize {
        SERIALIZED_MEMORY_TRANSFER_HANDLE_SIZE
    }

    fn serialize_create(&self, serialize_space: &mut [u8]) {
        // A dedicated chunk is never sub-allocated, so the allocation starts at
        // offset 0. The size is the requested size, not the rounded chunk size.
        let Ok(size) = u32::try_from(self.requested_size) else {
            return;
        };
        serialize_memory_transfer_handle(
            serialize_space,
            &MemoryTransferHandle {
                size,
                shm_id: self.chunk.shm_id(),
                shm_offset: 0,
                type_: TransferBufferType::Dedicated,
            },
        );
    }

    fn get_data(&self) -> MappedBlock {
        let requested = u32::try_from(self.requested_size).unwrap_or(u32::MAX);
        self.chunk.span().first(requested)
    }

    /// No data is serialized, since the memory is shared.
    fn get_serialize_data_update_size(&self, _offset: usize, _size: usize) -> usize {
        0
    }

    /// No data is serialized, since the memory is shared.
    fn serialize_data_update(&self, serialize_data: &mut [u8], offset: usize, size: usize) {
        debug_assert_eq!(
            serialize_data.len(),
            self.get_serialize_data_update_size(offset, size)
        );
    }

    fn deserialize_data_update(
        &self,
        deserialize_data: &[u8],
        offset: usize,
        _size: usize,
    ) -> bool {
        if offset > self.requested_size || deserialize_data.len() > self.requested_size - offset {
            return false;
        }
        // No data is deserialized, since the memory is shared.
        debug_assert!(deserialize_data.is_empty());
        true
    }
}
