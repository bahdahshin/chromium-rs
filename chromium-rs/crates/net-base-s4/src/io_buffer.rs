// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/io_buffer.h` and `net/base/io_buffer.cc`.
//!
//! A C++ `IOBuffer` is a reference counted view of bytes. Here the view is the
//! [`IOBuffer`] trait, and the buffers that the C++ subclasses own are plain
//! structs. Shared buffers are `Rc<dyn IOBuffer>`.
//!
//! The C++ `CHECK`s on sizes and offsets are not kept. A size that does not fit
//! in an `int` is reported as `i32::MAX`, and an offset outside the buffer is
//! clamped into it.

use std::cell::OnceCell;
use std::rc::Rc;

/// The part of a buffer that is in use, as a byte span.
pub trait IOBuffer {
    /// The bytes of the buffer, from the start of the view to its end.
    fn span(&self) -> &[u8];

    /// The length of the view. Many methods that take an `IOBuffer` also take a
    /// size, the number of bytes to use from the start of the view.
    fn size(&self) -> i32 {
        i32::try_from(self.span().len()).unwrap_or(i32::MAX)
    }

    /// Stores `data` at the start of a buffer that others already share, as an
    /// asynchronous read does in C++. Returns false, and stores nothing, if the
    /// buffer does not support this or is too small.
    fn fill(&self, _data: &[u8]) -> bool {
        false
    }

    /// The first `count` bytes of the view. A count past the end gives the whole view.
    fn first(&self, count: usize) -> &[u8] {
        let span = self.span();
        span.get(..count).unwrap_or(span)
    }
}

/// Whether a size fits in the `int` that `IOBuffer` sizes use.
pub fn assert_valid_buffer_size(size: usize) -> bool {
    i32::try_from(size).is_ok()
}

/// A buffer of `size` zero bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IOBufferWithSize {
    storage: Vec<u8>,
}

impl IOBufferWithSize {
    /// Creates a buffer of `size` bytes, all zero.
    ///
    /// The C++ buffer is not zeroed. This port zeroes it, so no old data shows.
    pub fn new(size: usize) -> Self {
        Self {
            storage: vec![0; size],
        }
    }

    /// The bytes of the buffer, mutable.
    pub fn span_mut(&mut self) -> &mut [u8] {
        &mut self.storage
    }
}

impl IOBuffer for IOBufferWithSize {
    fn span(&self) -> &[u8] {
        &self.storage
    }
}

/// A buffer of `size` zero bytes that one read can fill while it is shared.
///
/// In C++ the reader writes through the pointer of an `IOBufferWithSize` that
/// its user also holds. This buffer can be filled once, with [`IOBuffer::fill`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FillOnceIOBuffer {
    zeros: Vec<u8>,
    filled: OnceCell<Vec<u8>>,
}

impl FillOnceIOBuffer {
    /// Creates a buffer of `size` bytes, all zero.
    pub fn new(size: usize) -> Self {
        Self {
            zeros: vec![0; size],
            filled: OnceCell::new(),
        }
    }
}

impl IOBuffer for FillOnceIOBuffer {
    fn span(&self) -> &[u8] {
        self.filled.get().unwrap_or(&self.zeros)
    }

    /// False as well if the buffer has been filled before.
    fn fill(&self, data: &[u8]) -> bool {
        if data.len() > self.zeros.len() {
            return false;
        }
        let mut bytes = data.to_vec();
        bytes.resize(self.zeros.len(), 0);
        self.filled.set(bytes).is_ok()
    }
}

/// A buffer that owns a vector of bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VectorIOBuffer {
    vector: Vec<u8>,
}

impl VectorIOBuffer {
    /// Creates a buffer that owns `vector`.
    pub fn new(vector: Vec<u8>) -> Self {
        Self { vector }
    }

    /// Creates a buffer with a copy of `span`.
    pub fn from_span(span: &[u8]) -> Self {
        Self {
            vector: span.to_vec(),
        }
    }

    /// The bytes of the buffer, mutable.
    pub fn span_mut(&mut self) -> &mut [u8] {
        &mut self.vector
    }
}

impl IOBuffer for VectorIOBuffer {
    fn span(&self) -> &[u8] {
        &self.vector
    }
}

/// A buffer that owns a string. The string is kept as bytes, as in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StringIOBuffer {
    string_data: Vec<u8>,
}

impl StringIOBuffer {
    /// Creates a buffer that owns `s`.
    pub fn new(s: Vec<u8>) -> Self {
        Self { string_data: s }
    }

    /// The bytes of the buffer, mutable.
    pub fn span_mut(&mut self) -> &mut [u8] {
        &mut self.string_data
    }
}

impl IOBuffer for StringIOBuffer {
    fn span(&self) -> &[u8] {
        &self.string_data
    }
}

/// A buffer over the bytes of a pickle.
///
/// `base::Pickle` is not in `chromium-base`, so the caller passes the bytes of the
/// pickle, which are what `pickle->data()` and `pickle->size()` give in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PickledIOBuffer {
    pickle: Vec<u8>,
}

impl PickledIOBuffer {
    /// Creates a buffer over the bytes of a pickle.
    pub fn new(pickle: Vec<u8>) -> Self {
        Self { pickle }
    }
}

impl IOBuffer for PickledIOBuffer {
    fn span(&self) -> &[u8] {
        &self.pickle
    }
}

/// A buffer over data that the caller keeps.
///
/// The C++ buffer points at the caller's data without copying it. Safe Rust
/// cannot keep such a reference here, so this port copies the data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WrappedIOBuffer {
    data: Vec<u8>,
}

impl WrappedIOBuffer {
    /// Creates a buffer with a copy of `data`.
    pub fn new(data: &[u8]) -> Self {
        Self {
            data: data.to_vec(),
        }
    }
}

impl IOBuffer for WrappedIOBuffer {
    fn span(&self) -> &[u8] {
        &self.data
    }
}

/// A view of a base buffer that is consumed from the front.
///
/// The view covers the bytes of `base` from the consumed offset up to the
/// `size` given to the constructor.
pub struct DrainableIOBuffer {
    base: Rc<dyn IOBuffer>,
    /// The number of consumed bytes. The name is kept from C++.
    used: usize,
    /// The size given to the constructor, from the start of `base`.
    total: usize,
}

impl DrainableIOBuffer {
    /// Creates a view of the first `size` bytes of `base`.
    ///
    /// `base` should be treated as exclusively owned by the view while it exists.
    pub fn new(base: Rc<dyn IOBuffer>, size: usize) -> Self {
        let total = base.first(size).len();
        Self {
            base,
            used: 0,
            total,
        }
    }

    /// Moves the view past `bytes` more bytes. The view then starts at the first unconsumed byte.
    pub fn did_consume(&mut self, bytes: i32) {
        let bytes = usize::try_from(bytes).unwrap_or(0);
        self.set_offset_usize(self.used.saturating_add(bytes));
    }

    /// The number of unconsumed bytes.
    pub fn bytes_remaining(&self) -> i32 {
        self.size()
    }

    /// The number of consumed bytes.
    pub fn bytes_consumed(&self) -> i32 {
        i32::try_from(self.used).unwrap_or(i32::MAX)
    }

    /// Seeks to `bytes`, an arbitrary point in the buffer.
    pub fn set_offset(&mut self, bytes: i32) {
        let bytes = usize::try_from(bytes).unwrap_or(0);
        self.set_offset_usize(bytes);
    }

    fn set_offset_usize(&mut self, bytes: usize) {
        self.used = bytes.min(self.total);
    }
}

impl IOBuffer for DrainableIOBuffer {
    fn span(&self) -> &[u8] {
        let base = self.base.span();
        let end = self.total.min(base.len());
        let start = self.used.min(end);
        base.get(start..end).unwrap_or(&[])
    }
}

/// A buffer that can grow. The bytes before the offset are kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GrowableIOBuffer {
    real_data: Vec<u8>,
    offset: usize,
}

impl GrowableIOBuffer {
    /// Creates an empty buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Resizes the buffer to `capacity`. A capacity of zero frees the storage.
    pub fn set_capacity(&mut self, capacity: i32) {
        let capacity = usize::try_from(capacity).unwrap_or(0);
        if capacity == 0 {
            self.real_data = Vec::new();
        } else {
            self.real_data.resize(capacity, 0);
        }
        // The offset moves into the new capacity, as set_offset does.
        self.set_offset(i32::try_from(self.offset).unwrap_or(i32::MAX));
    }

    /// The capacity of the buffer.
    pub fn capacity(&self) -> i32 {
        i32::try_from(self.real_data.len()).unwrap_or(i32::MAX)
    }

    /// Moves the start of the view to `offset`, which allows seeking in the data.
    /// An offset outside the buffer is clamped into it.
    pub fn set_offset(&mut self, offset: i32) {
        let offset = usize::try_from(offset).unwrap_or(0);
        self.offset = offset.min(self.real_data.len());
    }

    /// The offset of the view.
    pub fn offset(&self) -> i32 {
        i32::try_from(self.offset).unwrap_or(i32::MAX)
    }

    /// Advances the offset by `bytes`. Negative and oversized values are clamped.
    pub fn did_consume(&mut self, bytes: i32) {
        let bytes = usize::try_from(bytes).unwrap_or(0).min(self.span().len());
        self.offset += bytes;
    }

    /// The number of bytes left in the view.
    pub fn remaining_capacity(&self) -> i32 {
        self.size()
    }

    /// The entire buffer, including the bytes before the offset.
    pub fn everything(&self) -> &[u8] {
        &self.real_data
    }

    /// The entire buffer, including the bytes before the offset, mutable.
    pub fn everything_mut(&mut self) -> &mut [u8] {
        &mut self.real_data
    }

    /// The bytes before the offset.
    pub fn span_before_offset(&self) -> &[u8] {
        self.real_data.get(..self.offset).unwrap_or(&self.real_data)
    }

    /// The bytes after the offset, mutable.
    pub fn span_mut(&mut self) -> &mut [u8] {
        let offset = self.offset.min(self.real_data.len());
        self.real_data.get_mut(offset..).unwrap_or(&mut [])
    }
}

impl IOBuffer for GrowableIOBuffer {
    fn span(&self) -> &[u8] {
        let offset = self.offset.min(self.real_data.len());
        self.real_data.get(offset..).unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Vec<u8> {
        // Includes values above 0x7F, to check that they are unsigned.
        vec![
            0, 0xFF, 1, 0xFE, 2, 0xFD, 3, 0xFC, 4, 0xFB, 5, 0xFA, 6, 0xF9, 7, 0x80,
        ]
    }

    #[test]
    fn fill_once_buffer_shows_the_data_to_all_holders() {
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(4));
        let other = Rc::clone(&buffer);
        assert_eq!(other.span(), [0, 0, 0, 0]);
        assert!(!buffer.fill(&[1, 2, 3, 4, 5]));
        assert_eq!(other.span(), [0, 0, 0, 0]);
        assert!(buffer.fill(&[1, 2, 3]));
        assert_eq!(other.span(), [1, 2, 3, 0]);
        assert!(!buffer.fill(&[9]));
        assert_eq!(other.span(), [1, 2, 3, 0]);
        assert!(!IOBufferWithSize::new(4).fill(&[1]));
    }

    fn compare<B: IOBuffer + ?Sized>(buffer: &B, span: &[u8]) {
        assert_eq!(buffer.span(), span);
        assert_eq!(usize::try_from(buffer.size()).ok(), Some(span.len()));
    }

    #[test]
    fn vector_io_buffer() {
        let original = data();
        let mut buffer = VectorIOBuffer::new(original.clone());
        compare(&buffer, &original);
        // Writing to the buffer changes only the buffer.
        if let Some(first) = buffer.span_mut().first_mut() {
            *first = 9;
        }
        if let Some(last) = buffer.span_mut().last_mut() {
            *last = 0x90;
        }
        let mut expected = original.clone();
        expected[0] = 9;
        expected[15] = 0x90;
        compare(&buffer, &expected);
        assert_eq!(original, data());
        assert_ne!(buffer.span(), original.as_slice());
    }

    #[test]
    fn string_io_buffer() {
        let text = vec![0u8, b'a', b'b', b'c', 0xFF, 0xF0];
        let buffer = StringIOBuffer::new(text.clone());
        compare(&buffer, &text);
    }

    #[test]
    fn drainable_io_buffer_did_consume() {
        let original = data();
        let data_buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(original.clone()));
        // Both the whole buffer, and the buffer without its last value.
        for size in [original.len(), original.len() - 1] {
            let mut buffer = DrainableIOBuffer::new(Rc::clone(&data_buffer), size);
            let span = original.get(..size).unwrap_or(&[]).to_vec();
            compare(&buffer, &span);
            assert_eq!(buffer.bytes_consumed(), 0);
            assert_eq!(buffer.bytes_remaining(), i32::try_from(size).unwrap_or(0));
            buffer.did_consume(1);
            compare(&buffer, &span[1..]);
            assert_eq!(buffer.bytes_consumed(), 1);
            buffer.did_consume(3);
            compare(&buffer, &span[4..]);
            assert_eq!(buffer.bytes_consumed(), 4);
            buffer.did_consume(buffer.size() - 1);
            compare(&buffer, &span[size - 1..]);
            assert_eq!(buffer.bytes_remaining(), 1);
            buffer.did_consume(1);
            compare(&buffer, &[]);
            assert_eq!(buffer.bytes_consumed(), i32::try_from(size).unwrap_or(0));
            assert_eq!(buffer.bytes_remaining(), 0);
        }
    }

    #[test]
    fn drainable_io_buffer_set_offset() {
        let original = data();
        let data_buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(original.clone()));
        for size in [original.len(), original.len() - 1] {
            let mut buffer = DrainableIOBuffer::new(Rc::clone(&data_buffer), size);
            let span = original.get(..size).unwrap_or(&[]).to_vec();
            let size_i32 = i32::try_from(size).unwrap_or(0);
            buffer.set_offset(i32::try_from(size - 1).unwrap_or(0));
            compare(&buffer, &span[size - 1..]);
            assert_eq!(buffer.bytes_remaining(), 1);
            buffer.set_offset(1);
            compare(&buffer, &span[1..]);
            buffer.set_offset(size_i32);
            compare(&buffer, &[]);
            assert_eq!(buffer.bytes_consumed(), size_i32);
            buffer.set_offset(0);
            compare(&buffer, &span);
            buffer.set_offset(4);
            compare(&buffer, &span[4..]);
            assert_eq!(buffer.bytes_consumed(), 4);
        }
    }

    #[test]
    fn drainable_io_buffer_did_consume_and_set_offset() {
        let original = data();
        let data_buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(original.clone()));
        for size in [original.len(), original.len() - 1] {
            let mut buffer = DrainableIOBuffer::new(Rc::clone(&data_buffer), size);
            let span = original.get(..size).unwrap_or(&[]).to_vec();
            buffer.did_consume(i32::try_from(size).unwrap_or(0));
            compare(&buffer, &[]);
            assert_eq!(buffer.bytes_remaining(), 0);
            buffer.set_offset(1);
            compare(&buffer, &span[1..]);
            buffer.did_consume(3);
            compare(&buffer, &span[4..]);
            buffer.set_offset(0);
            compare(&buffer, &span);
            buffer.did_consume(4);
            compare(&buffer, &span[4..]);
            assert_eq!(buffer.bytes_consumed(), 4);
        }
    }

    #[test]
    fn growable_io_buffer_span_before_offset() {
        let mut buffer = GrowableIOBuffer::new();
        buffer.set_capacity(100);
        assert_eq!(buffer.span_before_offset().len(), 0);
        buffer.set_offset(10);
        assert_eq!(buffer.span_before_offset().len(), 10);
        assert_eq!(
            buffer.everything().as_ptr(),
            buffer.span_before_offset().as_ptr()
        );
        buffer.set_offset(100);
        assert_eq!(buffer.span_before_offset().len(), 100);
        assert_eq!(
            buffer.everything().as_ptr(),
            buffer.span_before_offset().as_ptr()
        );
    }

    #[test]
    fn wrapped_io_buffer() {
        let original = data();
        let buffer = WrappedIOBuffer::new(&original);
        compare(&buffer, &original);
    }
}
