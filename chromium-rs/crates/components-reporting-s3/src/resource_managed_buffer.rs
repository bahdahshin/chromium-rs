// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/resources/resource_managed_buffer.h` and
//! `resource_managed_buffer.cc`.

use std::sync::Arc;

use components_reporting_s1::resource_manager::ResourceManager;
use components_reporting_s1::status::{error, Status};

/// Helper class for memory buffer allocation, with memory availability
/// controlled by a resource manager. Calling [`ResourceManagedBuffer::allocate`]
/// does not preserve any existing data in the buffer. Not thread-safe, must be
/// used sequentially.
///
/// The buffer holds its bytes in a `Vec<u8>` and releases its reservation in
/// the resource manager when it is cleared or dropped.
pub struct ResourceManagedBuffer {
    buffer: Vec<u8>,
    memory_resource: Arc<ResourceManager>,
}

impl ResourceManagedBuffer {
    /// Creates an empty buffer that reserves its memory from `memory_resource`.
    pub fn new(memory_resource: Arc<ResourceManager>) -> Self {
        Self {
            buffer: Vec::new(),
            memory_resource,
        }
    }

    /// Releases the previous buffer (if any), reserves `size` bytes from the
    /// resource manager and allocates a zeroed buffer of that size. Returns a
    /// `RESOURCE_EXHAUSTED` status if the reservation fails; the buffer is
    /// empty then.
    pub fn allocate(&mut self, size: usize) -> Status {
        // Lose whatever was allocated before (if any).
        self.clear();

        // Register with resource management.
        if !self.memory_resource.reserve(size as u64) {
            return Status::new(
                error::RESOURCE_EXHAUSTED,
                "Not enough memory for the buffer",
            );
        }

        // Commit memory allocation.
        self.buffer = vec![0; size];
        Status::status_ok().clone()
    }

    /// Releases the memory of the buffer and gives its reservation back.
    pub fn clear(&mut self) {
        if !self.empty() {
            self.memory_resource.discard(self.size() as u64);
            self.buffer = Vec::new();
        }
    }

    /// Returns true if the buffer holds no bytes.
    pub fn empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// Returns all bytes of the buffer.
    pub fn span(&mut self) -> &mut [u8] {
        &mut self.buffer
    }

    /// Returns the bytes from `offset` to the end of the buffer.
    ///
    /// # Panics
    ///
    /// Panics if `offset` is greater than the size of the buffer (the C++
    /// `subspan` checks this with a CHECK).
    pub fn subspan(&mut self, offset: usize) -> &mut [u8] {
        assert!(offset <= self.buffer.len(), "subspan offset out of range");
        &mut self.buffer[offset..]
    }

    /// Returns `size` bytes starting at `offset`.
    ///
    /// # Panics
    ///
    /// Panics if `offset + size` is greater than the size of the buffer (the
    /// C++ `subspan` checks this with a CHECK).
    pub fn subspan_with_size(&mut self, offset: usize, size: usize) -> &mut [u8] {
        let end = offset.checked_add(size);
        assert!(
            end.is_some_and(|end| end <= self.buffer.len()),
            "subspan range out of range"
        );
        &mut self.buffer[offset..offset + size]
    }

    /// Returns the size of the buffer in bytes.
    pub fn size(&self) -> usize {
        self.buffer.len()
    }
}

impl Drop for ResourceManagedBuffer {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: u64 = 1024;

    fn memory() -> Arc<ResourceManager> {
        ResourceManager::new(LIMIT)
    }

    #[test]
    fn successful_alloc_and_clear() {
        let memory_resource = memory();
        let mut buffer = ResourceManagedBuffer::new(Arc::clone(&memory_resource));
        assert!(buffer.allocate(1024).ok());
        assert_eq!(buffer.size(), 1024);
        assert!(!buffer.empty());
        buffer.clear();
        assert_eq!(memory_resource.get_used(), 0);
    }

    #[test]
    fn successful_alloc_and_destruct() {
        let memory_resource = memory();
        {
            let mut buffer = ResourceManagedBuffer::new(Arc::clone(&memory_resource));
            assert!(buffer.allocate(1024).ok());
            assert_eq!(buffer.size(), 1024);
            assert!(!buffer.empty());
        }
        assert_eq!(memory_resource.get_used(), 0);
    }

    #[test]
    fn failed_alloc() {
        let memory_resource = memory();
        let mut buffer = ResourceManagedBuffer::new(Arc::clone(&memory_resource));
        let status = buffer.allocate(2 * 1024);
        assert_eq!(status.code(), error::RESOURCE_EXHAUSTED);
        assert_eq!(status.error_message(), "Not enough memory for the buffer");
        assert!(buffer.empty());
        assert_eq!(memory_resource.get_used(), 0);
    }

    #[test]
    fn successful_alloc_and_fill_in() {
        let memory_resource = memory();
        let mut buffer = ResourceManagedBuffer::new(Arc::clone(&memory_resource));
        assert!(buffer.allocate(1024).ok());
        assert_eq!(buffer.size(), 1024);
        assert!(!buffer.empty());
        let data = b"ABCDEF 0123456789";
        buffer.subspan(512)[..data.len()].copy_from_slice(data);
        assert_eq!(buffer.subspan_with_size(512, data.len()), data.as_slice());
    }

    #[test]
    fn multiple_allocations() {
        let memory_resource = memory();
        let mut buffer = ResourceManagedBuffer::new(Arc::clone(&memory_resource));
        // Every time we allocate something, previous buffer is released.
        for _ in 0..64 {
            assert!(buffer.allocate(1024).ok());
            assert_eq!(buffer.size(), 1024);
            assert!(!buffer.empty());
        }
        buffer.clear();
        assert_eq!(memory_resource.get_used(), 0);
    }

    #[test]
    #[should_panic(expected = "subspan offset out of range")]
    fn subspan_past_end_panics() {
        let mut buffer = ResourceManagedBuffer::new(memory());
        assert!(buffer.allocate(16).ok());
        let _ = buffer.subspan(17);
    }
}
