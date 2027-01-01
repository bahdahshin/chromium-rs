// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/storage/public/cpp/big_io_buffer.h` and
//! `big_io_buffer.cc`.
//!
//! A `BigIOBuffer` is an `IOBuffer` that owns a `mojo_base::BigBuffer`. The
//! C++ class sets the span of the base class to the bytes of the buffer, and
//! clears it when the buffer is taken back.
//!
//! The C++ `BigBuffer` is either bytes in this process or shared memory that
//! is mapped into it. This crate has no mapping of shared memory, so the
//! storage is the trait [`BigBufferStorage`]. The implementation for the
//! generated `BigBuffer` gives the bytes of a `Bytes` buffer. For a
//! `SharedMemory` buffer it gives `None`, and the span of the `IOBuffer` is
//! empty. A caller that can map the memory supplies its own implementation.

use chromium_mojom::mojo::public::mojom::base::big_buffer::BigBuffer;

use net_base_s4::io_buffer::IOBuffer;

/// The storage of a `BigIOBuffer`: a buffer of bytes that a `BigIOBuffer`
/// owns and gives back.
pub trait BigBufferStorage: Sized {
    /// The bytes of the buffer, or `None` when they are not in this process.
    fn bytes(&self) -> Option<&[u8]>;

    /// A buffer of `size` zero bytes. `mojo_base::BigBuffer(size)` makes
    /// shared memory above 64 KiB and leaves inline bytes uninitialized; here
    /// the bytes are zero at every size.
    fn with_size(size: usize) -> Self;

    /// The state that a `mojo_base::BigBuffer` has after it is moved from: its
    /// storage type is `kInvalidBuffer`.
    fn moved_from() -> Self;
}

impl BigBufferStorage for BigBuffer {
    fn bytes(&self) -> Option<&[u8]> {
        match self {
            BigBuffer::Bytes(bytes) => Some(bytes),
            BigBuffer::SharedMemory(_) | BigBuffer::InvalidBuffer(_) => None,
        }
    }

    fn with_size(size: usize) -> Self {
        BigBuffer::Bytes(vec![0; size])
    }

    /// `InvalidBuffer` is a union member with an unused `bool`, set to
    /// `false` here.
    fn moved_from() -> Self {
        BigBuffer::InvalidBuffer(false)
    }
}

/// An `IOBuffer` that owns its storage, as `storage::BigIOBuffer` does.
#[derive(Debug)]
pub struct BigIoBuffer<B: BigBufferStorage> {
    /// The owned buffer. It is the empty buffer once it has been taken.
    buffer: B,
}

impl<B: BigBufferStorage> BigIoBuffer<B> {
    /// Owns `buffer`. The span of the `IOBuffer` is the bytes of `buffer`.
    pub fn new(buffer: B) -> Self {
        Self { buffer }
    }

    /// A buffer of `size` zero bytes, as `BigIOBuffer(size_t)` makes.
    pub fn with_size(size: usize) -> Self {
        Self::new(B::with_size(size))
    }

    /// Gives the buffer back. The span of this `IOBuffer` is empty from now on.
    /// A second call gives the moved-from buffer, as a moved-from `BigBuffer`
    /// does.
    pub fn take_buffer(&mut self) -> B {
        std::mem::replace(&mut self.buffer, B::moved_from())
    }
}

impl<B: BigBufferStorage> IOBuffer for BigIoBuffer<B> {
    fn span(&self) -> &[u8] {
        self.buffer.bytes().unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_size_is_zeroed() {
        let buffer = BigIoBuffer::<BigBuffer>::with_size(4);
        assert_eq!(buffer.size(), 4);
        assert_eq!(buffer.span(), &[0, 0, 0, 0]);
    }

    #[test]
    fn span_is_the_bytes_of_the_buffer() {
        let buffer = BigIoBuffer::new(BigBuffer::Bytes(vec![1, 2, 255, 0]));
        assert_eq!(buffer.size(), 4);
        assert_eq!(buffer.span(), &[1, 2, 255, 0]);
    }

    #[test]
    fn take_buffer_clears_the_span_and_returns_the_bytes() {
        let mut buffer = BigIoBuffer::new(BigBuffer::Bytes(vec![7, 8, 9]));
        assert_eq!(buffer.take_buffer(), BigBuffer::Bytes(vec![7, 8, 9]));
        assert_eq!(buffer.size(), 0);
        assert!(buffer.span().is_empty());
        // A second take gives the moved-from buffer, which is invalid.
        assert_eq!(buffer.take_buffer(), BigBuffer::InvalidBuffer(false));
    }

    #[test]
    fn take_buffer_of_zero_size() {
        let mut buffer = BigIoBuffer::<BigBuffer>::with_size(0);
        assert_eq!(buffer.size(), 0);
        assert_eq!(buffer.take_buffer(), BigBuffer::Bytes(Vec::new()));
        assert_eq!(buffer.take_buffer(), BigBuffer::InvalidBuffer(false));
    }

    #[test]
    fn bytes_that_are_not_utf8_are_kept() {
        let data = vec![0xff, 0xfe, 0x00, 0x80];
        let mut buffer = BigIoBuffer::new(BigBuffer::Bytes(data.clone()));
        assert_eq!(buffer.span(), data.as_slice());
        assert_eq!(buffer.take_buffer(), BigBuffer::Bytes(data));
    }

    #[test]
    fn shared_memory_has_no_span_and_is_returned_intact() {
        let region =
            chromium_mojom::mojo::public::mojom::base::big_buffer::BigBufferSharedMemoryRegion {
                buffer_handle: chromium_mojom::bindings::Handle(7),
                size: 16,
            };
        let mut buffer = BigIoBuffer::new(BigBuffer::SharedMemory(region));
        assert_eq!(buffer.size(), 0);
        assert!(buffer.span().is_empty());
        let taken = buffer.take_buffer();
        assert!(matches!(taken, BigBuffer::SharedMemory(ref r) if r.size == 16));
    }
}
