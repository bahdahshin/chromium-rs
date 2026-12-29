// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `gpu/command_buffer/client/mapped_memory_unittest.cc`.
//!
//! The C++ test runs the commands through `CommandBufferDirectLocked` and an
//! `AsyncAPIMock`. Here the fake command buffer below runs the two commands
//! that matter (SetToken and Noop) the same way, and it keeps the flush count.
//! The chunks use process memory instead of shared memory: the tests do not
//! use the memory as shared memory.

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use gpu_command_buffer_s1::buffer::{make_memory_buffer, Buffer};
use gpu_command_buffer_s1::command_buffer::{in_range, CommandBuffer, State};
use gpu_command_buffer_s1::constants::error::ContextLostReason;
use gpu_command_buffer_s1::constants::TransferBufferAllocationOption;
use gpu_command_buffer_s1::context_result::ContextResult;

use super::{MappedMemoryManager, MemoryChunk, NO_LIMIT};
use crate::cmd_buffer_helper::CommandBufferHelper;
use crate::fenced_allocator::{State as AllocState, INVALID_OFFSET};

const BUFFER_SIZE: u32 = 1024;
const SHM_ID: i32 = 123;

/// The commands that the service runs in the fake: the entries of the buffer.
#[derive(Default)]
struct Service {
    buffers: HashMap<i32, Rc<Buffer>>,
    last_id: i32,
    current: Option<Rc<Buffer>>,
    set_get_buffer_count: u32,
    /// The service's get offset, in entries.
    get: i32,
    /// The put offset that the client gave on the last flush.
    client_put: i32,
    /// The total number of entries in the current buffer.
    total_entries: i32,
    token: i32,
    flush_count: i32,
    /// `LockFlush()`: flushes do not run commands until the client waits.
    locked: bool,
}

impl Service {
    /// Runs commands from get up to `target`. Noops are skipped, and SetToken
    /// sets the token.
    fn run_until(&mut self, target: i32) {
        let Some(buffer) = self.current.clone() else {
            return;
        };
        let mut steps = 0;
        while self.get != target && steps < 2 * self.total_entries + 4 {
            steps += 1;
            let Some(header) = read_entry(&buffer, self.get) else {
                return;
            };
            let size = ((header & 0x001F_FFFF) as i32).max(1);
            let command = header >> 21;
            if command == 1 {
                // SetToken: the token is the entry after the header.
                if let Some(token) = read_entry(&buffer, self.get + 1) {
                    self.token = token as i32;
                }
            }
            self.get += size;
            if self.get >= self.total_entries {
                self.get -= self.total_entries;
            }
        }
    }
}

fn read_entry(buffer: &Buffer, entry: i32) -> Option<u32> {
    let offset = u32::try_from(entry).ok()?.checked_mul(4)?;
    let bytes = buffer.read_bytes(offset, 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// The command buffer of the tests. It has a shared `Service`, which the
/// tests read.
struct FakeCommandBuffer(Rc<RefCell<Service>>);

impl CommandBuffer for FakeCommandBuffer {
    fn get_last_state(&mut self) -> State {
        let s = self.0.borrow();
        State {
            get_offset: s.get,
            token: s.token,
            set_get_buffer_count: s.set_get_buffer_count,
            ..State::default()
        }
    }

    fn flush(&mut self, put_offset: i32) {
        let mut s = self.0.borrow_mut();
        s.flush_count += 1;
        s.client_put = put_offset;
        if !s.locked {
            s.run_until(put_offset);
        }
    }

    fn ordering_barrier(&mut self, put_offset: i32) {
        self.flush(put_offset);
    }

    fn wait_for_token_in_range(&mut self, start: i32, end: i32) -> State {
        {
            let mut s = self.0.borrow_mut();
            if !in_range(start, end, s.token) {
                let client_put = s.client_put;
                s.run_until(client_put);
            }
        }
        self.get_last_state()
    }

    fn wait_for_get_offset_in_range(
        &mut self,
        set_get_buffer_count: u32,
        start: i32,
        end: i32,
    ) -> State {
        {
            let mut s = self.0.borrow_mut();
            if !(in_range(start, end, s.get) && set_get_buffer_count == s.set_get_buffer_count) {
                let client_put = s.client_put;
                s.run_until(client_put);
            }
        }
        self.get_last_state()
    }

    fn set_get_buffer(&mut self, transfer_buffer_id: i32) {
        let mut s = self.0.borrow_mut();
        s.current = s.buffers.get(&transfer_buffer_id).cloned();
        s.total_entries = s
            .current
            .as_ref()
            .map_or(0, |buffer| (buffer.size() / 4) as i32);
        s.set_get_buffer_count += 1;
        s.get = 0;
        s.client_put = 0;
    }

    fn create_transfer_buffer(
        &mut self,
        size: u32,
        alignment: u32,
        _option: TransferBufferAllocationOption,
    ) -> (Option<Rc<Buffer>>, i32) {
        let mut s = self.0.borrow_mut();
        s.last_id += 1;
        let id = s.last_id;
        let buffer = make_memory_buffer(size, alignment);
        s.buffers.insert(id, buffer.clone());
        (Some(buffer), id)
    }

    fn destroy_transfer_buffer(&mut self, id: i32) {
        self.0.borrow_mut().buffers.remove(&id);
    }

    fn force_lost_context(&mut self, _reason: ContextLostReason) {}
}

/// The helper and the service of one test.
struct Fixture {
    service: Rc<RefCell<Service>>,
    helper: Rc<RefCell<CommandBufferHelper>>,
}

fn setup() -> Fixture {
    let service = Rc::new(RefCell::new(Service::default()));
    let mut helper = CommandBufferHelper::new(Box::new(FakeCommandBuffer(service.clone())));
    assert_eq!(helper.initialize(BUFFER_SIZE), ContextResult::Success);
    Fixture {
        service,
        helper: Rc::new(RefCell::new(helper)),
    }
}

fn get_token(fx: &Fixture) -> i32 {
    fx.service.borrow().token
}

fn flush_count(fx: &Fixture) -> i32 {
    fx.service.borrow().flush_count
}

fn insert_token(fx: &Fixture) -> i32 {
    fx.helper.borrow_mut().insert_token()
}

fn new_manager(fx: &Fixture, limit: usize) -> MappedMemoryManager {
    MappedMemoryManager::new(fx.helper.clone(), limit)
}

#[test]
fn memory_chunk_basic() {
    let fx = setup();
    let buffer = make_memory_buffer(BUFFER_SIZE, 0);
    let mut chunk = MemoryChunk::new(SHM_ID, buffer, fx.helper.clone());
    const SIZE: u32 = 16;
    assert_eq!(SHM_ID, chunk.shm_id());
    assert_eq!(BUFFER_SIZE, chunk.get_largest_free_size_without_waiting());
    assert_eq!(BUFFER_SIZE, chunk.get_largest_free_size_with_waiting());
    assert_eq!(BUFFER_SIZE, chunk.get_size());

    let span = chunk.alloc(SIZE);
    assert!(!span.is_empty());
    assert!(span.offset() + SIZE <= BUFFER_SIZE);
    assert_eq!(
        BUFFER_SIZE - SIZE,
        chunk.get_largest_free_size_without_waiting()
    );
    assert_eq!(
        BUFFER_SIZE - SIZE,
        chunk.get_largest_free_size_with_waiting()
    );
    assert_eq!(BUFFER_SIZE, chunk.get_size());
    chunk.free(&span);
    assert_eq!(BUFFER_SIZE, chunk.get_largest_free_size_without_waiting());
    assert_eq!(BUFFER_SIZE, chunk.get_largest_free_size_with_waiting());

    let span2 = chunk.alloc(SIZE);
    assert!(!span2.is_empty());
    assert!(span2.offset() + SIZE <= BUFFER_SIZE);
    assert_eq!(
        BUFFER_SIZE - SIZE,
        chunk.get_largest_free_size_without_waiting()
    );
    assert_eq!(
        BUFFER_SIZE - SIZE,
        chunk.get_largest_free_size_with_waiting()
    );
    chunk.free(&span2);
    assert_eq!(BUFFER_SIZE, chunk.get_largest_free_size_without_waiting());
    assert_eq!(BUFFER_SIZE, chunk.get_largest_free_size_with_waiting());
}

#[test]
fn basic() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const SIZE: u32 = 1024;
    // Check we can alloc.
    let span1 = manager.alloc(SIZE);
    assert!(!span1.is_empty());
    assert_ne!(-1, span1.shm_id());
    assert_eq!(0, span1.offset());

    // If we free and realloc the same size we get the same memory.
    manager.free(&span1);
    let span2 = manager.alloc(SIZE);
    assert_eq!(span1.address(), span2.address());
    assert_eq!(span1.shm_id(), span2.shm_id());
    assert_eq!(span1.offset(), span2.offset());

    // If we allocate again we get different shared memory.
    let span3 = manager.alloc(SIZE);
    assert!(!span3.is_empty());
    assert_ne!(span2.address(), span3.address());
    assert_ne!(span2.shm_id(), span3.shm_id());
    assert_eq!(0, span3.offset());

    // Free 3 and allocate 2 half size blocks.
    manager.free(&span3);
    let span4 = manager.alloc(SIZE / 2);
    let span5 = manager.alloc(SIZE / 2);
    assert!(!span4.is_empty());
    assert!(!span5.is_empty());
    assert_eq!(span3.shm_id(), span4.shm_id());
    assert_eq!(span4.shm_id(), span5.shm_id());
    assert_eq!(0, span4.offset());
    assert_eq!(SIZE / 2, span5.offset());
    manager.free(&span4);
    manager.free(&span2);
    manager.free(&span5);
}

#[test]
fn free_pending_token() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const SIZE: u32 = 128;
    const ALLOC_COUNT: usize = (BUFFER_SIZE / SIZE * 2) as usize;

    // Allocate several buffers across multiple chunks.
    let mut buffers = Vec::new();
    for _ in 0..ALLOC_COUNT {
        let block = manager.alloc(SIZE);
        assert!(!block.is_empty());
        assert_ne!(block.shm_id(), -1);
        assert_ne!(block.offset(), INVALID_OFFSET);
        buffers.push(block);
    }

    // Free one successful allocation, pending a fence.
    let token = insert_token(&fx);
    manager.free_pending_token(&buffers[0], token);
    // The helper and the service are hooked up so that the service runs nothing
    // until the client waits, so the token has not passed yet.
    assert!(token > get_token(&fx));
    // Force the service to read up to the token.
    fx.helper.borrow_mut().finish();
    // The token has passed.
    assert!(token <= get_token(&fx));

    // This allocation uses the spot just freed.
    let new_span = manager.alloc(SIZE);
    assert!(!new_span.is_empty());
    assert_eq!(new_span.address(), buffers[0].address());
    assert_ne!(new_span.shm_id(), -1);
    assert_ne!(new_span.offset(), INVALID_OFFSET);

    // Free everything.
    manager.free(&new_span);
    for block in &buffers[1..] {
        manager.free(block);
    }
}

#[test]
fn free_unused() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    fx.service.borrow_mut().locked = true;
    const ALLOC_SIZE: u32 = 2048;
    manager.set_chunk_size_multiple(ALLOC_SIZE * 2);
    let span1 = manager.alloc(ALLOC_SIZE);
    let span2 = manager.alloc(ALLOC_SIZE);
    assert!(!span1.is_empty());
    assert!(!span2.is_empty());
    // span1 and span2 fit in one chunk.
    assert_eq!(1, manager.num_chunks());

    let span3 = manager.alloc(ALLOC_SIZE);
    assert!(!span3.is_empty());
    // span3 needs another chunk.
    assert_eq!(2, manager.num_chunks());

    // Nothing to free, both chunks are in use.
    manager.free_unused();
    assert_eq!(2, manager.num_chunks());
    manager.free(&span3);
    assert_eq!(2, manager.num_chunks());

    // The second chunk is no longer in use, it can be removed.
    manager.free_unused();
    assert_eq!(1, manager.num_chunks());

    let token = insert_token(&fx);
    manager.free_pending_token(&span1, token);
    // The token has not passed yet, as above.
    assert!(token > get_token(&fx));
    assert_eq!(1, manager.num_chunks());
    let old_flush_count = flush_count(&fx);

    // The remaining chunk is still busy, so it is not freed.
    manager.free_unused();
    assert_eq!(1, manager.num_chunks());
    // This must not have caused a flush or a finish.
    assert!(token > get_token(&fx));
    assert_eq!(old_flush_count, flush_count(&fx));

    manager.free(&span2);
    assert_eq!(1, manager.num_chunks());

    // The remaining chunk is free pending a token, so its shared memory is
    // released.
    manager.free_unused();
    assert_eq!(0, manager.num_chunks());
    // This triggers a flush, but it does not wait: the token has not passed.
    assert_eq!(old_flush_count + 1, flush_count(&fx));
    assert!(token > get_token(&fx));
}

#[test]
fn chunk_size_multiple() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const SIZE: u32 = 1024;
    manager.set_chunk_size_multiple(SIZE * 2);

    // Allocations smaller than the chunk size multiple share a chunk.
    let span1 = manager.alloc(SIZE);
    let span2 = manager.alloc(SIZE);
    let span3 = manager.alloc(SIZE);
    assert!(!span1.is_empty());
    assert!(!span2.is_empty());
    assert!(!span3.is_empty());
    assert_ne!(-1, span1.shm_id());
    assert_eq!(span1.shm_id(), span2.shm_id());
    assert_ne!(span2.shm_id(), span3.shm_id());
    assert_eq!(0, span1.offset());
    assert_eq!(SIZE, span2.offset());
    assert_eq!(0, span3.offset());
    manager.free(&span1);
    manager.free(&span2);
    manager.free(&span3);
}

#[test]
fn unused_memory_limit() {
    let fx = setup();
    const CHUNK_SIZE: u32 = 2048;
    // Reset the manager with a memory limit.
    let manager = new_manager(&fx, CHUNK_SIZE as usize);
    manager.set_chunk_size_multiple(CHUNK_SIZE);

    // Allocate one chunk worth of memory.
    let span1 = manager.alloc(CHUNK_SIZE);
    assert!(!span1.is_empty());
    assert_ne!(-1, span1.shm_id());
    assert_eq!(0, span1.offset());

    // Allocate a chunk worth again. All the memory is in use, so a second chunk
    // is allocated, exceeding the limit.
    let span2 = manager.alloc(CHUNK_SIZE);
    assert!(!span2.is_empty());
    assert_ne!(-1, span2.shm_id());
    assert_eq!(0, span2.offset());
    assert_eq!(2 * CHUNK_SIZE as usize, manager.allocated_memory());
    manager.free(&span1);
    manager.free(&span2);
}

#[test]
fn memory_limit_with_reuse() {
    let fx = setup();
    const SIZE: u32 = 1024;
    // Reset the manager with a memory limit.
    let manager = new_manager(&fx, SIZE as usize);
    const CHUNK_SIZE: u32 = 2 * 1024;
    manager.set_chunk_size_multiple(CHUNK_SIZE);

    // Allocate half a chunk worth of memory.
    let span1 = manager.alloc(SIZE);
    assert!(!span1.is_empty());
    assert_ne!(-1, span1.shm_id());
    assert_eq!(0, span1.offset());

    // Allocate half a chunk worth again. The same chunk is used.
    let span2 = manager.alloc(SIZE);
    assert!(!span2.is_empty());
    assert_ne!(-1, span2.shm_id());
    assert_eq!(SIZE, span2.offset());

    // Free one allocation, pending a fence.
    let token = insert_token(&fx);
    manager.free_pending_token(&span2, token);
    // The token has not passed, since nothing ran.
    assert!(token > get_token(&fx));

    // The free memory can only be claimed by waiting for the token, and the
    // memory limit has been met.
    let span3 = manager.alloc(SIZE);
    assert!(!span3.is_empty());
    assert_ne!(-1, span3.shm_id());
    // It reuses the space of the second allocation.
    assert_eq!(SIZE, span3.offset());
    // One chunk is allocated.
    assert_eq!(CHUNK_SIZE as usize, manager.allocated_memory());
    manager.free(&span1);
    manager.free(&span3);
}

#[test]
fn max_allocation_test() {
    let fx = setup();
    const SIZE: u32 = 1024;
    // Reset the manager with a memory limit.
    let manager = new_manager(&fx, SIZE as usize);
    const LIMIT: u32 = 512;
    manager.set_chunk_size_multiple(LIMIT);

    // Allocate twice the limit worth of memory: this is not bounded yet.
    let span1 = manager.alloc(LIMIT);
    assert!(!span1.is_empty());
    assert_ne!(-1, span1.shm_id());
    assert_eq!(0, span1.offset());
    let span2 = manager.alloc(LIMIT);
    assert!(!span2.is_empty());
    assert_ne!(-1, span2.shm_id());
    assert_eq!(0, span2.offset());

    manager.set_max_allocated_bytes(LIMIT as usize);
    // A new allocation now fails. The C++ leaves its out parameters alone, so
    // the failed block has no chunk.
    let span3 = manager.alloc(LIMIT);
    assert!(span3.is_empty());
    assert_eq!(-1, span3.shm_id());
    manager.free(&span2);

    // A new allocation is over the limit, but reuses the freed space.
    let span4 = manager.alloc(LIMIT);
    assert!(!span4.is_empty());
    assert_eq!(span2.shm_id(), span4.shm_id());
    assert_eq!(span2.offset(), span4.offset());
    manager.free(&span1);
    manager.free(&span4);
}

#[test]
fn alloc_dedicated_chunk_basic() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const SIZE: u32 = 16;
    let chunk1 = manager.alloc_dedicated_chunk(SIZE);
    assert!(chunk1.valid());
    assert_eq!(SIZE, chunk1.span().size());
    assert_eq!(1, manager.num_chunks());
    assert!(manager.allocated_memory() > 0);
    assert_eq!(
        manager.allocated_memory(),
        manager.dedicated_memory_for_testing()
    );

    // A regular alloc must not sub-allocate into the dedicated chunk.
    let span2 = manager.alloc(SIZE);
    assert!(!span2.is_empty());
    assert_ne!(chunk1.shm_id(), span2.shm_id());
    assert_eq!(2, manager.num_chunks());
    manager.free(&span2);
}

#[test]
fn alloc_dedicated_chunk_multiple() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const SIZE: u32 = 16;
    let mut chunk1 = manager.alloc_dedicated_chunk(SIZE);
    let mut chunk2 = manager.alloc_dedicated_chunk(SIZE);
    assert!(chunk1.valid());
    assert!(chunk2.valid());
    assert_ne!(chunk1.shm_id(), chunk2.shm_id());
    assert_ne!(chunk1.span().address(), chunk2.span().address());
    assert_eq!(2, manager.num_chunks());
    chunk1.reset();
    assert_eq!(1, manager.num_chunks());
    chunk2.reset();
    assert_eq!(0, manager.num_chunks());
}

#[test]
fn alloc_dedicated_chunk_respects_max_allocated_bytes() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const SIZE: u32 = 1024;
    manager.set_max_allocated_bytes(SIZE as usize / 2);
    let chunk = manager.alloc_dedicated_chunk(SIZE);
    assert!(!chunk.valid());
    assert_eq!(0, manager.num_chunks());

    // The limit is also checked when it is lowered below the existing allocations.
    manager.set_max_allocated_bytes(NO_LIMIT);
    let existing = manager.alloc_dedicated_chunk(SIZE);
    assert!(existing.valid());
    manager.set_max_allocated_bytes(SIZE as usize / 2);
    let over_limit = manager.alloc_dedicated_chunk(16);
    assert!(!over_limit.valid());
}

#[test]
fn alloc_dedicated_chunk_respects_max_dedicated_bytes() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const SIZE: u32 = 1024;
    manager.set_max_dedicated_bytes_for_testing(SIZE as usize / 2);
    let chunk = manager.alloc_dedicated_chunk(SIZE);
    assert!(!chunk.valid());
    assert_eq!(0, manager.num_chunks());
    assert_eq!(0, manager.dedicated_memory_for_testing());

    // A regular alloc is not affected by the limit on dedicated chunks.
    let pooled = manager.alloc(SIZE);
    assert!(!pooled.is_empty());
    manager.free(&pooled);

    // The limit is also checked when it is lowered below the existing dedicated
    // allocations.
    manager.set_max_dedicated_bytes_for_testing(NO_LIMIT);
    let existing = manager.alloc_dedicated_chunk(SIZE);
    assert!(existing.valid());
    manager.set_max_dedicated_bytes_for_testing(SIZE as usize / 2);
    let over_limit = manager.alloc_dedicated_chunk(16);
    assert!(!over_limit.valid());
}

#[test]
fn remove_dedicated_chunk() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const SIZE: u32 = 16;
    let mut chunk = manager.alloc_dedicated_chunk(SIZE);
    assert!(chunk.valid());
    assert_eq!(1, manager.num_chunks());
    assert!(manager.allocated_memory() > 0);
    assert_eq!(
        manager.allocated_memory(),
        manager.dedicated_memory_for_testing()
    );
    chunk.reset();
    assert_eq!(0, manager.num_chunks());
    assert_eq!(0, manager.allocated_memory());
    assert_eq!(0, manager.dedicated_memory_for_testing());
}

#[test]
fn remove_dedicated_chunk_does_not_affect_other_chunks() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const SIZE: u32 = 16;
    let mut dedicated_chunk = manager.alloc_dedicated_chunk(SIZE);
    assert!(dedicated_chunk.valid());
    let pooled = manager.alloc(SIZE);
    assert!(!pooled.is_empty());
    assert_eq!(2, manager.num_chunks());

    dedicated_chunk.reset();
    assert_eq!(1, manager.num_chunks());
    assert_eq!(0, manager.dedicated_memory_for_testing());
    // The pooled chunk and its allocation are still usable.
    assert_eq!(
        AllocState::InUse,
        manager.get_pointer_status_for_test(&pooled, None)
    );
    manager.free(&pooled);
}

#[test]
fn remove_dedicated_chunk_checks_is_dedicated() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const SIZE: u32 = 16;
    let block = manager.alloc(SIZE);
    assert!(!block.is_empty());
    // The C++ death test. The panic is caught, so that the block can be freed.
    let shm_id = block.shm_id();
    let result = catch_unwind(AssertUnwindSafe(|| manager.remove_dedicated_chunk(shm_id)));
    assert!(result.is_err());
    manager.free(&block);
}

#[test]
fn remove_dedicated_chunk_checks_shm_id_exists() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    let result = catch_unwind(AssertUnwindSafe(|| manager.remove_dedicated_chunk(12345)));
    assert!(result.is_err());
}

#[test]
fn chunk_size_alignment_overflow() {
    let fx = setup();
    let manager = new_manager(&fx, NO_LIMIT);
    const CHUNK_MULTIPLE: u32 = 2 * 1024 * 1024;
    manager.set_chunk_size_multiple(CHUNK_MULTIPLE);
    // A size near UINT32_MAX that overflows when it is rounded up to the chunk
    // size multiple.
    let span = manager.alloc(0xFFF0_0000);
    assert!(span.is_empty());
    assert_eq!(-1, span.shm_id());
    assert_eq!(0, manager.num_chunks());
}
