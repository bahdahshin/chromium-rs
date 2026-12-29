// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/buffer_tracker.h` and `.cc`.
//!
//! The tracker owns the client buffers of one context. A buffer has the
//! shared memory block that holds its data, which comes from the
//! [`MappedMemoryManager`]. C++ returns raw `Buffer*` pointers; here
//! [`BufferTracker::create_buffer`] and [`BufferTracker::get_buffer`] return a
//! shared `Rc<Buffer>`, so a buffer that a caller still holds after
//! `remove_buffer` stays valid (its fields are not freed). The fields that
//! the C++ code sets are `Cell`s, so the setters take `&self`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpu_command_buffer_s2::mapped_memory::{MappedBlock, MappedMemoryManager};
use gpu_command_buffer_s3::gl2_types::{GLenum, GLsizeiptr, GLuint};

/// `BufferTracker::Buffer`.
pub struct Buffer {
    id: GLuint,
    size: Cell<u32>,
    shm_id: Cell<i32>,
    shm_offset: Cell<u32>,
    /// The `address_` of the C++ code. An empty block is the null address.
    address: RefCell<MappedBlock>,
    mapped: Cell<bool>,
    last_usage_token: Cell<i32>,
    last_async_upload_token: Cell<u32>,
}

impl Buffer {
    /// `Buffer(id, size, shm_id, shm_offset, address)`.
    pub fn new(id: GLuint, size: u32, shm_id: i32, shm_offset: u32, address: MappedBlock) -> Self {
        Self {
            id,
            size: Cell::new(size),
            shm_id: Cell::new(shm_id),
            shm_offset: Cell::new(shm_offset),
            address: RefCell::new(address),
            mapped: Cell::new(false),
            last_usage_token: Cell::new(0),
            last_async_upload_token: Cell::new(0),
        }
    }

    /// `id()`.
    pub fn id(&self) -> GLenum {
        self.id
    }

    /// `size()`.
    pub fn size(&self) -> u32 {
        self.size.get()
    }

    /// `shm_id()`.
    pub fn shm_id(&self) -> i32 {
        self.shm_id.get()
    }

    /// `shm_offset()`.
    pub fn shm_offset(&self) -> u32 {
        self.shm_offset.get()
    }

    /// `address()`: the shared memory block. It is empty for the null address.
    pub fn address(&self) -> MappedBlock {
        self.address.borrow().clone()
    }

    /// `set_mapped(mapped)`.
    pub fn set_mapped(&self, mapped: bool) {
        self.mapped.set(mapped);
    }

    /// `mapped()`.
    pub fn mapped(&self) -> bool {
        self.mapped.get()
    }

    /// `set_last_usage_token(token)`.
    pub fn set_last_usage_token(&self, token: i32) {
        self.last_usage_token.set(token);
    }

    /// `last_usage_token()`.
    pub fn last_usage_token(&self) -> i32 {
        self.last_usage_token.get()
    }

    /// `set_last_async_upload_token(async_token)`.
    pub fn set_last_async_upload_token(&self, async_token: u32) {
        self.last_async_upload_token.set(async_token);
    }

    /// `last_async_upload_token()`.
    pub fn last_async_upload_token(&self) -> GLuint {
        self.last_async_upload_token.get()
    }

    /// The reset that `FreePendingToken`, `Unmanage` and `Free` make: the size,
    /// the shared memory and the tokens go to zero, and the address is null.
    /// The shared memory ID goes to 0, not -1, as in the C++ code.
    fn reset_after_release(&self) {
        self.size.set(0);
        self.shm_id.set(0);
        self.shm_offset.set(0);
        *self.address.borrow_mut() = MappedBlock::empty();
        self.last_usage_token.set(0);
        self.last_async_upload_token.set(0);
    }
}

/// `BufferTracker`: the buffers of one context, by their client ID.
pub struct BufferTracker<'a> {
    mapped_memory: &'a MappedMemoryManager,
    buffers: HashMap<GLuint, Rc<Buffer>>,
}

impl<'a> BufferTracker<'a> {
    /// `BufferTracker(manager)`.
    pub fn new(manager: &'a MappedMemoryManager) -> Self {
        Self {
            mapped_memory: manager,
            buffers: HashMap::new(),
        }
    }

    /// `CreateBuffer(id, size)`: makes a buffer and allocates its shared
    /// memory. A size of zero allocates nothing. When the allocation fails the
    /// buffer has a null address, and its size is still the requested size.
    ///
    /// The size is converted to the 32-bit `unsigned int` of the C++ code, and
    /// the high bits are dropped, as the implicit conversion in C++ does.
    ///
    /// The buffer is returned even when `id` is already in use. Then it is not
    /// put in the map, as in C++, where the insert fails.
    ///
    /// # Panics
    ///
    /// Debug builds panic when `id` is 0 or `size` is negative (the DCHECKs).
    pub fn create_buffer(&mut self, id: GLuint, size: GLsizeiptr) -> Rc<Buffer> {
        debug_assert_ne!(id, 0);
        debug_assert!(size >= 0);

        let block = if size != 0 {
            self.mapped_memory.alloc(size as u32)
        } else {
            MappedBlock::empty()
        };
        let buffer = Rc::new(Buffer::new(
            id,
            size as u32,
            block.shm_id(),
            block.offset(),
            block,
        ));

        let inserted = match self.buffers.entry(id) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(buffer.clone());
                true
            }
            std::collections::hash_map::Entry::Occupied(_) => false,
        };
        debug_assert!(inserted);
        buffer
    }

    /// `GetBuffer(client_id)`: the buffer with this ID, if there is one.
    pub fn get_buffer(&self, client_id: GLuint) -> Option<Rc<Buffer>> {
        self.buffers.get(&client_id).cloned()
    }

    /// `RemoveBuffer(client_id)`: removes the buffer and frees its shared memory
    /// at once. Nothing happens for an unknown ID.
    pub fn remove_buffer(&mut self, client_id: GLuint) {
        if let Some(buffer) = self.buffers.remove(&client_id) {
            let address = buffer.address();
            if !address.is_empty() {
                self.mapped_memory.free(&address);
            }
        }
    }

    /// `FreePendingToken(buffer, token)`: frees the shared memory when the
    /// token has passed, and clears the buffer.
    pub fn free_pending_token(&self, buffer: &Buffer, token: i32) {
        let address = buffer.address();
        if !address.is_empty() {
            self.mapped_memory.free_pending_token(&address, token);
        }
        buffer.reset_after_release();
    }

    /// `Unmanage(buffer)`: clears the buffer without freeing its shared memory.
    /// The memory stays allocated, and the caller frees it.
    pub fn unmanage(&self, buffer: &Buffer) {
        buffer.reset_after_release();
    }

    /// `Free(buffer)`: frees the shared memory now, and clears the buffer.
    pub fn free(&self, buffer: &Buffer) {
        let address = buffer.address();
        if !address.is_empty() {
            self.mapped_memory.free(&address);
        }
        buffer.reset_after_release();
    }
}

impl Drop for BufferTracker<'_> {
    /// `~BufferTracker()`: removes every buffer.
    fn drop(&mut self) {
        while let Some(&id) = self.buffers.keys().next() {
            self.remove_buffer(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::command_buffer::client::client_test_helper::setup;
    use gpu_command_buffer_s2::mapped_memory::NO_LIMIT;

    /// `kCommandBufferSizeBytes`: 400 entries of 4 bytes.
    const COMMAND_BUFFER_SIZE_BYTES: u32 = 400 * 4;

    /// The fixture of `BufferTrackerTest`: the manager, and the flag that
    /// makes the fake command buffer lose its context.
    struct Fixture {
        context_lost: Rc<std::cell::Cell<bool>>,
        manager: MappedMemoryManager,
    }

    fn fixture() -> Fixture {
        let (context_lost, helper) = setup(COMMAND_BUFFER_SIZE_BYTES);
        Fixture {
            context_lost,
            manager: MappedMemoryManager::new(helper, NO_LIMIT),
        }
    }

    #[test]
    fn basic() {
        let fx = fixture();
        let mut tracker = BufferTracker::new(&fx.manager);
        let id1: GLuint = 123;
        let id2: GLuint = 124;
        let size: GLsizeiptr = 64;

        // Check we can create a Buffer.
        let buffer = tracker.create_buffer(id1, size);
        // Check we can get the same Buffer.
        let same = tracker.get_buffer(id1).expect("buffer is tracked");
        assert!(Rc::ptr_eq(&buffer, &same));
        // Check mapped memory address.
        assert!(!buffer.address().is_empty());
        // Check shared memory was allocated.
        assert_eq!(fx.manager.num_chunks(), 1);
        // Check we get nothing for a non-existent buffer.
        assert!(tracker.get_buffer(id2).is_none());
        // Check we can delete the buffer.
        tracker.remove_buffer(id1);
        // Check shared memory was freed.
        fx.manager.free_unused();
        assert_eq!(fx.manager.num_chunks(), 0);
        // Check we get nothing for a non-existent buffer.
        assert!(tracker.get_buffer(id1).is_none());
    }

    #[test]
    fn zero_size() {
        let fx = fixture();
        let mut tracker = BufferTracker::new(&fx.manager);
        let id: GLuint = 123;

        // Check we can create a Buffer with zero size.
        let buffer = tracker.create_buffer(id, 0);
        // Check mapped memory address.
        assert!(buffer.address().is_empty());
        // Check no shared memory was allocated.
        assert_eq!(fx.manager.num_chunks(), 0);
        // Check we can delete the buffer.
        tracker.remove_buffer(id);
    }

    #[test]
    fn lost_context() {
        let fx = fixture();
        let mut tracker = BufferTracker::new(&fx.manager);
        let id: GLuint = 123;
        let size: GLsizeiptr = 64;

        fx.context_lost.set(true);
        // Check we can create a Buffer after losing the context.
        let buffer = tracker.create_buffer(id, size);
        // Check the size.
        assert_eq!(buffer.size(), 64);
        // Check mapped memory address.
        assert!(buffer.address().is_empty());
        // Check no shared memory was allocated.
        assert_eq!(fx.manager.num_chunks(), 0);
        // Check we can delete the buffer.
        tracker.remove_buffer(id);
    }

    #[test]
    fn unmanage() {
        let fx = fixture();
        let mut tracker = BufferTracker::new(&fx.manager);
        let id: GLuint = 123;
        let size: GLsizeiptr = 64;

        let buffer = tracker.create_buffer(id, size);
        assert_eq!(fx.manager.bytes_in_use(), size as usize);
        let mem = buffer.address();
        tracker.unmanage(&buffer);
        tracker.remove_buffer(id);
        // The memory is still in use: the tracker did not free it.
        assert_eq!(fx.manager.bytes_in_use(), size as usize);
        fx.manager.free(&mem);
        assert_eq!(fx.manager.bytes_in_use(), 0);
    }

    #[test]
    fn free_clears_the_buffer_and_frees_its_memory() {
        let fx = fixture();
        let mut tracker = BufferTracker::new(&fx.manager);
        let id: GLuint = 7;
        let buffer = tracker.create_buffer(id, 64);
        tracker.free(&buffer);
        // The memory was freed, and the fields are reset.
        assert_eq!(fx.manager.bytes_in_use(), 0);
        assert_eq!(buffer.size(), 0);
        assert_eq!(buffer.shm_id(), 0);
        assert_eq!(buffer.shm_offset(), 0);
        assert!(buffer.address().is_empty());
        // The buffer is still tracked until it is removed.
        assert!(tracker.get_buffer(id).is_some());
        tracker.remove_buffer(id);
    }

    #[test]
    fn buffer_setters_and_getters() {
        let buffer = Buffer::new(9, 16, 3, 32, MappedBlock::empty());
        assert_eq!(buffer.id(), 9);
        assert!(!buffer.mapped());
        buffer.set_mapped(true);
        assert!(buffer.mapped());
        buffer.set_last_usage_token(-5);
        assert_eq!(buffer.last_usage_token(), -5);
        buffer.set_last_async_upload_token(77);
        assert_eq!(buffer.last_async_upload_token(), 77);
        assert_eq!(buffer.shm_id(), 3);
        assert_eq!(buffer.shm_offset(), 32);
    }
}
