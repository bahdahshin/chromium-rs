// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/windows/scoped_d3d_buffers.{h,cc}`.

use std::ops::{Deref, DerefMut};

/// `ScopedD3DBuffer`: a buffer of a D3D decoder or encoder, mapped while the
/// object lives. Implementations must hold the mapping until `commit` is called,
/// and the data is valid until then.
///
/// The C++ class stores the span in a base class field and leaves `Commit` to
/// the subclass. Here the subclass implements the span accessors too.
pub trait ScopedD3DBuffer {
    /// `data()`: the bytes of the buffer.
    fn data(&self) -> &[u8];
    /// `data()`: the bytes of the buffer, for writing.
    fn data_mut(&mut self) -> &mut [u8];
    /// `Commit()`: declares that the buffer has been accessed. Returns whether
    /// the operation succeeds. It is also called when the owner of the buffer
    /// destructs, when the owner is a `ScopedSequenceD3DInputBuffer`.
    fn commit(&mut self) -> bool;
    /// `Commit(written_size)`: like `commit`, but declares that only
    /// `written_size` bytes are used.
    fn commit_with_size(&mut self, written_size: u32) -> bool;
}

/// `D3DInputBuffer`: owns a `ScopedD3DBuffer` that holds the input of an encoder
/// or decoder.
pub struct D3DInputBuffer<'a> {
    buffer: Box<dyn ScopedD3DBuffer + 'a>,
}

impl<'a> D3DInputBuffer<'a> {
    /// Takes ownership of `buffer`.
    pub fn new(buffer: Box<dyn ScopedD3DBuffer + 'a>) -> Self {
        Self { buffer }
    }

    /// The size of the buffer in bytes.
    pub fn size(&self) -> usize {
        self.buffer.data().len()
    }

    /// Whether the buffer has no bytes.
    pub fn empty(&self) -> bool {
        self.buffer.data().is_empty()
    }

    /// `Commit()`: see `ScopedD3DBuffer::commit`.
    #[must_use]
    pub fn commit(&mut self) -> bool {
        self.buffer.commit()
    }
}

/// `ScopedRandomAccessD3DInputBuffer`: an input buffer that the caller fills at
/// any position.
pub struct ScopedRandomAccessD3DInputBuffer<'a> {
    base: D3DInputBuffer<'a>,
}

impl<'a> ScopedRandomAccessD3DInputBuffer<'a> {
    /// Takes ownership of `buffer`.
    pub fn new(buffer: Box<dyn ScopedD3DBuffer + 'a>) -> Self {
        Self {
            base: D3DInputBuffer::new(buffer),
        }
    }

    /// The bytes of the buffer, for writing at any position.
    pub fn data(&mut self) -> &mut [u8] {
        self.base.buffer.data_mut()
    }
}

impl<'a> Deref for ScopedRandomAccessD3DInputBuffer<'a> {
    type Target = D3DInputBuffer<'a>;

    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

impl<'a> DerefMut for ScopedRandomAccessD3DInputBuffer<'a> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

/// `ScopedSequenceD3DInputBuffer`: an input buffer that is filled in order. Its
/// destructor commits the bytes written so far.
pub struct ScopedSequenceD3DInputBuffer<'a> {
    base: D3DInputBuffer<'a>,
    offset: usize,
}

impl<'a> ScopedSequenceD3DInputBuffer<'a> {
    /// Takes ownership of `buffer`. Nothing is written yet.
    pub fn new(buffer: Box<dyn ScopedD3DBuffer + 'a>) -> Self {
        Self {
            base: D3DInputBuffer::new(buffer),
            offset: 0,
        }
    }

    /// The number of bytes written so far.
    pub fn bytes_written(&self) -> usize {
        self.offset
    }

    /// The number of bytes that can still be written.
    ///
    /// # Panics
    ///
    /// Debug builds panic if more bytes were written than the buffer holds (C++
    /// `DCHECK_LE`).
    pub fn bytes_available(&self) -> usize {
        debug_assert!(self.offset <= self.base.size());
        self.base.size() - self.offset
    }

    /// Fills the buffer with as many bytes of `source` as fit, and returns the
    /// number of bytes written in this call.
    #[must_use]
    pub fn write(&mut self, source: &[u8]) -> usize {
        let bytes_to_write = source.len().min(self.bytes_available());
        let start = self.offset;
        self.base.buffer.data_mut()[start..start + bytes_to_write]
            .copy_from_slice(&source[..bytes_to_write]);
        self.offset += bytes_to_write;
        bytes_to_write
    }

    /// `Commit()`: declares that the bytes written so far are used.
    #[must_use]
    pub fn commit(&mut self) -> bool {
        // The C++ narrows the byte count to uint32_t. Buffers of 4 GiB or more
        // are not expected here.
        self.base.buffer.commit_with_size(self.offset as u32)
    }
}

impl Drop for ScopedSequenceD3DInputBuffer<'_> {
    fn drop(&mut self) {
        // The result is not used, as in the C++ destructor.
        let _ = self.base.buffer.commit_with_size(self.offset as u32);
    }
}

impl<'a> Deref for ScopedSequenceD3DInputBuffer<'a> {
    type Target = D3DInputBuffer<'a>;

    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MemoryBuffer`: a buffer in memory. Commit releases the memory.
    struct MemoryBuffer {
        raw_data: Vec<u8>,
    }

    impl MemoryBuffer {
        fn new(size: usize) -> Self {
            Self {
                raw_data: vec![0; size],
            }
        }
    }

    impl ScopedD3DBuffer for MemoryBuffer {
        fn data(&self) -> &[u8] {
            &self.raw_data
        }

        fn data_mut(&mut self) -> &mut [u8] {
            &mut self.raw_data
        }

        fn commit(&mut self) -> bool {
            self.raw_data = Vec::new();
            true
        }

        fn commit_with_size(&mut self, _written_size: u32) -> bool {
            self.commit()
        }
    }

    const K_SIZE: usize = 15;

    #[test]
    fn d3d_input_buffer() {
        let mut input_buffer = D3DInputBuffer::new(Box::new(MemoryBuffer::new(K_SIZE)));
        assert!(!input_buffer.empty());
        assert_eq!(input_buffer.size(), K_SIZE);
        assert!(input_buffer.commit());
    }

    #[test]
    fn scoped_random_access_d3d_input_buffer() {
        let mut buffer = ScopedRandomAccessD3DInputBuffer::new(Box::new(MemoryBuffer::new(K_SIZE)));
        assert!(!buffer.data().is_empty());
        assert!(buffer.commit());
    }

    #[test]
    fn scoped_sequence_d3d_input_buffer() {
        let mut buffer = ScopedSequenceD3DInputBuffer::new(Box::new(MemoryBuffer::new(K_SIZE)));
        assert_eq!(buffer.bytes_written(), 0);
        assert_eq!(buffer.bytes_available(), K_SIZE);

        let data = [0u8, 0, 1];
        assert_eq!(buffer.write(&data), data.len());
        assert_eq!(buffer.bytes_written(), data.len());
        assert_eq!(buffer.bytes_available(), K_SIZE - data.len());
        assert!(buffer.commit());
    }

    #[test]
    fn fill_up_scoped_sequence_d3d_input_buffer() {
        let mut buffer = ScopedSequenceD3DInputBuffer::new(Box::new(MemoryBuffer::new(K_SIZE)));
        let larger_size = K_SIZE + 10;
        let data = vec![0u8; larger_size];
        assert_eq!(buffer.write(&data), K_SIZE);
        assert_eq!(buffer.bytes_written(), K_SIZE);
        assert_eq!(buffer.bytes_available(), 0);
        assert!(buffer.commit());
    }
}
