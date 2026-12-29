// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/readback_buffer_shadow_tracker.h` and `.cc`.
//!
//! The tracker keeps a shadow copy of the buffers that the GPU writes and the
//! client reads back. The shadow memory comes from the
//! [`MappedMemoryManager`]. C++ returns raw `Buffer*` and `WeakPtr<Buffer>`;
//! here a buffer is an `Rc<Buffer>`, and the list of written buffers holds
//! `Weak<Buffer>`. The fields that change are `Cell`s and `RefCell`s, so the
//! buffer methods take `&self`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use gpu_command_buffer_s2::mapped_memory::{MappedBlock, MappedMemoryManager};
use gpu_command_buffer_s3::gl2_types::GLuint;

use crate::gpu::command_buffer::client::gles2_cmd_helper::GLES2CmdHelper;

/// The result of `Buffer::Alloc`, which has out parameters in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AllocResult {
    /// The return value: the size of the buffer.
    pub size: u32,
    /// `*shm_id`.
    pub shm_id: i32,
    /// `*shm_offset`.
    pub shm_offset: u32,
    /// `*already_allocated`: true when the readback memory was there already.
    pub already_allocated: bool,
}

/// A part of a shared memory block: the `base::span<uint8_t>` that
/// `MapReadbackShm` returns. It is the range `[start, start + len)` of the
/// block.
#[derive(Clone)]
pub struct MappedSpan {
    block: MappedBlock,
    start: u32,
    len: u32,
}

impl MappedSpan {
    /// `size()` of the span.
    pub fn len(&self) -> u32 {
        self.len
    }

    /// `empty()` of the span.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Reads `len` bytes at `offset` of the span. None when the range is not
    /// in the span.
    pub fn read(&self, offset: u32, len: u32) -> Option<Vec<u8>> {
        let end = u64::from(offset) + u64::from(len);
        if end > u64::from(self.len) {
            return None;
        }
        self.block.read(self.start.checked_add(offset)?, len)
    }

    /// Writes `data` at `offset` of the span. False when the range is not in
    /// the span.
    pub fn write(&self, offset: u32, data: &[u8]) -> bool {
        let Ok(len) = u32::try_from(data.len()) else {
            return false;
        };
        let end = u64::from(offset) + u64::from(len);
        if end > u64::from(self.len) {
            return false;
        }
        match self.start.checked_add(offset) {
            Some(at) => self.block.write(at, data),
            None => false,
        }
    }
}

/// `ReadbackBufferShadowTracker::Buffer`.
pub struct Buffer<'a> {
    buffer_id: GLuint,
    mapped_memory: &'a MappedMemoryManager,
    helper: Rc<RefCell<GLES2CmdHelper>>,
    shm_id: Cell<i32>,
    shm_offset: Cell<u32>,
    /// `readback_buffer_`. An empty block is the empty span.
    readback_buffer: RefCell<MappedBlock>,
    /// `serial_of_last_write_`. It is updated right after creation.
    serial_of_last_write: Cell<u64>,
    serial_of_readback_data: Cell<u64>,
    size: Cell<u32>,
    is_mapped: Cell<bool>,
}

impl<'a> Buffer<'a> {
    /// `Buffer(buffer_id, mapped_memory, helper)`.
    pub fn new(
        buffer_id: GLuint,
        mapped_memory: &'a MappedMemoryManager,
        helper: Rc<RefCell<GLES2CmdHelper>>,
    ) -> Self {
        Self {
            buffer_id,
            mapped_memory,
            helper,
            shm_id: Cell::new(0),
            shm_offset: Cell::new(0),
            readback_buffer: RefCell::new(MappedBlock::empty()),
            serial_of_last_write: Cell::new(1),
            serial_of_readback_data: Cell::new(0),
            size: Cell::new(0),
            is_mapped: Cell::new(false),
        }
    }

    /// `Alloc(shm_id, shm_offset, already_allocated)`: allocates the readback
    /// memory when there is none. A failed allocation gives shared memory ID
    /// -1 and offset 0.
    pub fn alloc(&self) -> AllocResult {
        let already_allocated = !self.readback_buffer.borrow().is_empty();
        if !already_allocated {
            let block = self.mapped_memory.alloc(self.size.get());
            self.shm_id.set(block.shm_id());
            self.shm_offset.set(block.offset());
            let failed = block.is_empty();
            *self.readback_buffer.borrow_mut() = block;
            if failed {
                self.shm_id.set(-1);
                self.shm_offset.set(0);
            }
        }
        AllocResult {
            size: self.size.get(),
            shm_id: self.shm_id.get(),
            shm_offset: self.shm_offset.get(),
            already_allocated,
        }
    }

    /// `Free()`: frees the readback memory when the token that the helper
    /// inserts now has passed.
    pub fn free(&self) {
        let block = self.readback_buffer.borrow().clone();
        if !block.is_empty() {
            let token = self.helper.borrow_mut().insert_token();
            self.mapped_memory.free_pending_token(&block, token);
        }
        *self.readback_buffer.borrow_mut() = MappedBlock::empty();
    }

    /// `MapReadbackShm(offset, map_size)`: the readback memory from `offset`,
    /// for `map_size` bytes. None (the empty span of C++) when the data is not
    /// the last write, when there is no memory, or when the range is outside
    /// the buffer. A map that is already mapped is a DCHECK.
    ///
    /// # Panics
    ///
    /// Debug builds panic when the buffer is already mapped, and when
    /// `map_size` is more than the size (the DCHECK of `size_ >= map_size`).
    pub fn map_readback_shm(&self, offset: u32, map_size: u32) -> Option<MappedSpan> {
        debug_assert!(!self.is_mapped.get());
        if self.serial_of_readback_data.get() != self.serial_of_last_write.get() {
            return None;
        }
        let block = self.readback_buffer.borrow().clone();
        if block.is_empty() {
            return None;
        }
        if map_size > self.size.get() {
            return None;
        }
        debug_assert!(self.size.get() >= map_size);
        if offset > self.size.get() - map_size {
            return None;
        }
        self.is_mapped.set(true);
        Some(MappedSpan {
            block,
            start: offset,
            len: map_size,
        })
    }

    /// `UnmapReadbackShm()`: frees the readback memory, and reports whether the
    /// buffer was mapped.
    pub fn unmap_readback_shm(&self) -> bool {
        self.free();
        let was_mapped = self.is_mapped.get();
        self.is_mapped.set(false);
        was_mapped
    }

    /// `UpdateSerialTo(serial)`: the readback data is now at `serial`.
    ///
    /// # Panics
    ///
    /// Debug builds panic unless `serial` is later than the readback serial
    /// (the DCHECK).
    pub fn update_serial_to(&self, serial: u64) {
        debug_assert!(self.serial_of_readback_data.get() < serial);
        self.serial_of_readback_data.set(serial);
    }

    /// `AsWeakPtr()`: a weak reference to the buffer. The buffer must be in an
    /// `Rc`, which is how the tracker holds it.
    pub fn as_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `id()`.
    pub fn id(&self) -> GLuint {
        self.buffer_id
    }

    /// `size()`.
    pub fn size(&self) -> u32 {
        self.size.get()
    }
}

impl Drop for Buffer<'_> {
    /// `~Buffer()`: frees the readback memory.
    fn drop(&mut self) {
        self.free();
    }
}

/// `ReadbackBufferShadowTracker::BufferList`.
pub type BufferList<'a> = Vec<Weak<Buffer<'a>>>;

/// `ReadbackBufferShadowTracker`.
pub struct ReadbackBufferShadowTracker<'a> {
    buffers: BTreeMap<GLuint, Rc<Buffer<'a>>>,
    buffers_written_but_not_fenced: BufferList<'a>,
    buffer_shadow_serial: u64,
    mapped_memory: &'a MappedMemoryManager,
    helper: Rc<RefCell<GLES2CmdHelper>>,
}

impl<'a> ReadbackBufferShadowTracker<'a> {
    /// `ReadbackBufferShadowTracker(mapped_memory, helper)`.
    pub fn new(
        mapped_memory: &'a MappedMemoryManager,
        helper: Rc<RefCell<GLES2CmdHelper>>,
    ) -> Self {
        Self {
            buffers: BTreeMap::new(),
            buffers_written_but_not_fenced: Vec::new(),
            buffer_shadow_serial: 1,
            mapped_memory,
            helper,
        }
    }

    /// `GetOrCreateBuffer(id, size)`: the buffer with this ID. A buffer that
    /// exists is freed first, then it is marked as written.
    pub fn get_or_create_buffer(&mut self, id: GLuint, size: GLuint) -> Rc<Buffer<'a>> {
        let buffer = match self.buffers.get(&id) {
            Some(buffer) => {
                buffer.free();
                buffer.clone()
            }
            None => {
                let buffer = Rc::new(Buffer::new(id, self.mapped_memory, self.helper.clone()));
                self.buffers.insert(id, buffer.clone());
                buffer
            }
        };
        buffer.size.set(size);
        self.on_buffer_write(id);
        buffer
    }

    /// `GetBuffer(id)`.
    pub fn get_buffer(&self, id: GLuint) -> Option<Rc<Buffer<'a>>> {
        self.buffers.get(&id).cloned()
    }

    /// `RemoveBuffer(id)`: un-tracks a buffer. The buffer is dropped when the
    /// last reference goes away, which frees its readback memory.
    pub fn remove_buffer(&mut self, id: GLuint) {
        self.buffers.remove(&id);
    }

    /// `OnBufferWrite(id)`: the buffer was written at the current serial, and
    /// it is added to the list of unfenced buffers, once.
    pub fn on_buffer_write(&mut self, id: GLuint) {
        // A buffer that is not tracked is ignored.
        let Some(buffer) = self.buffers.get(&id).cloned() else {
            return;
        };
        debug_assert!(buffer.serial_of_last_write.get() <= self.buffer_shadow_serial);
        buffer.serial_of_last_write.set(self.buffer_shadow_serial);
        let listed = self
            .buffers_written_but_not_fenced
            .iter()
            .any(|weak| weak.upgrade().is_some_and(|b| Rc::ptr_eq(&b, &buffer)));
        if !listed {
            self.buffers_written_but_not_fenced
                .push(buffer.as_weak_ptr());
        }
    }

    /// `TakeUnfencedBufferList()`: returns the unfenced buffers, and leaves the
    /// list empty.
    pub fn take_unfenced_buffer_list(&mut self) -> BufferList<'a> {
        std::mem::take(&mut self.buffers_written_but_not_fenced)
    }

    /// `GetUnfencedBufferList()`.
    pub fn get_unfenced_buffer_list(&self) -> &BufferList<'a> {
        &self.buffers_written_but_not_fenced
    }

    /// `buffer_shadow_serial()`.
    pub fn buffer_shadow_serial(&self) -> u64 {
        self.buffer_shadow_serial
    }

    /// `IncrementSerial()`.
    pub fn increment_serial(&mut self) {
        self.buffer_shadow_serial += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::command_buffer::client::client_test_helper::setup;

    /// `kCommandBufferSizeBytes` of the test: 1024 bytes of ring buffer.
    const RING_BUFFER_SIZE: u32 = 1024;

    /// `AllocFails`: `Buffer::Alloc` gives the shared memory ID -1 and offset 0,
    /// and the size, when `MappedMemoryManager::Alloc` fails.
    #[test]
    fn alloc_fails() {
        let (_context_lost, helper) = setup(RING_BUFFER_SIZE);
        let mapped_memory = MappedMemoryManager::new(helper.clone(), 1024);
        let mut tracker = ReadbackBufferShadowTracker::new(&mapped_memory, helper);

        let buffer_id: GLuint = 1;
        let size: GLuint = 64;
        tracker.get_or_create_buffer(buffer_id, size);

        // Make Alloc fail by setting a very small limit.
        mapped_memory.set_max_allocated_bytes(1);
        let buffer = tracker.get_buffer(buffer_id).expect("buffer is tracked");
        let result = buffer.alloc();
        assert_eq!(result.size, size);
        assert_eq!(result.shm_id, -1);
        assert_eq!(result.shm_offset, 0);
        assert!(!result.already_allocated);
    }
}
