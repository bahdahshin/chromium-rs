// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/typed_buffer.h`: a buffer that holds one value of
//! type `T`, made for a length in bytes.
//!
//! The C++ class allocates raw bytes and reads them as a `T`, which may be a
//! struct with a trailing array. Safe Rust cannot read bytes as a value, so the
//! caller builds the `T` with [`TypedBuffer::with_length`], which gets the
//! length. The buffer keeps the length, as the C++ buffer keeps its size.

use std::ops::{Deref, DerefMut};

/// A `TypedBuffer<T>`: a value of `T` made for `length()` bytes. An empty
/// buffer has no value and a length of zero.
pub struct TypedBuffer<T> {
    value: Option<T>,
    length: usize,
}

impl<T> Default for TypedBuffer<T> {
    /// `TypedBuffer()`: an empty buffer.
    fn default() -> Self {
        Self {
            value: None,
            length: 0,
        }
    }
}

impl<T> TypedBuffer<T> {
    /// `TypedBuffer(uint32_t length)`. A length of zero gives an empty buffer,
    /// and `make` is not called. Otherwise `make` builds the value for `length`
    /// bytes.
    pub fn with_length(length: u32, make: impl FnOnce(usize) -> T) -> Self {
        if length == 0 {
            return Self::default();
        }
        let length = usize::try_from(length).unwrap_or(usize::MAX);
        Self {
            value: Some(make(length)),
            length,
        }
    }

    /// `get()`: the value, or `None` if the buffer is empty.
    pub fn get(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// `get()` on a mutable buffer. Returns `None` if the buffer is empty.
    pub fn get_mut(&mut self) -> Option<&mut T> {
        self.value.as_mut()
    }

    /// `length()`: the length in bytes that the buffer was made for. Zero for
    /// an empty buffer.
    pub fn length(&self) -> usize {
        if self.value.is_some() {
            self.length
        } else {
            0
        }
    }

    /// `explicit operator bool`: true if the buffer has a value.
    pub fn has_buffer(&self) -> bool {
        self.value.is_some()
    }

    /// `Swap(TypedBuffer& other)`: exchanges the contents of two buffers.
    pub fn swap(&mut self, other: &mut TypedBuffer<T>) {
        std::mem::swap(self, other);
    }
}

impl<T> Deref for TypedBuffer<T> {
    type Target = T;

    /// `operator*` and `operator->`.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is empty. The C++ `CHECK` is fatal too.
    fn deref(&self) -> &T {
        match &self.value {
            Some(value) => value,
            None => panic!("TypedBuffer is empty"),
        }
    }
}

impl<T> DerefMut for TypedBuffer<T> {
    /// The mutable form of `operator*` and `operator->`.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is empty.
    fn deref_mut(&mut self) -> &mut T {
        match &mut self.value {
            Some(value) => value,
            None => panic!("TypedBuffer is empty"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `struct Data { int data[1]; }`: a variable size vector. The length in
    /// bytes gives the number of ints.
    #[derive(Debug, Default)]
    struct Data {
        data: Vec<i32>,
    }

    fn make_data(length: usize) -> Data {
        Data {
            data: vec![0; length / std::mem::size_of::<i32>()],
        }
    }

    #[test]
    fn empty() {
        let buffer: TypedBuffer<Data> = TypedBuffer::default();
        assert!(buffer.get().is_none());
        assert!(!buffer.has_buffer());
        assert_eq!(buffer.length(), 0);
    }

    #[test]
    fn zero_size() {
        let buffer = TypedBuffer::with_length(0, make_data);
        assert!(buffer.get().is_none());
        assert!(!buffer.has_buffer());
        assert_eq!(buffer.length(), 0);
    }

    #[test]
    fn basic() {
        let mut buffer = TypedBuffer::with_length(
            u32::try_from(std::mem::size_of::<i32>() * 10).unwrap_or(0),
            make_data,
        );
        assert!(buffer.get().is_some());
        assert!(buffer.has_buffer());
        assert_eq!(buffer.length(), std::mem::size_of::<i32>() * 10);

        // The mutable form of `operator*` works.
        buffer.data[9] = 0x1234_5678;

        // The form of `operator->` works.
        assert_eq!(buffer.data[9], 0x1234_5678);
    }

    #[test]
    fn const_typed_buffer() {
        let mut buffer = TypedBuffer::with_length(
            u32::try_from(std::mem::size_of::<i32>() * 10).unwrap_or(0),
            make_data,
        );
        assert!(buffer.get().is_some());
        if let Some(data) = buffer.get_mut() {
            data.data[0] = 0x1234_5678;
        }
        let buffer_reference = &buffer;
        let value = buffer_reference.get().map(|data| data.data[0]);
        assert_eq!(value, Some(0x1234_5678));
    }

    #[test]
    fn pass() {
        let mut left: TypedBuffer<Data> = TypedBuffer::default();
        let mut right = TypedBuffer::with_length(
            u32::try_from(std::mem::size_of::<i32>()).unwrap_or(0),
            make_data,
        );

        assert!(left.get().is_none());
        assert_eq!(left.length(), 0);
        assert!(right.get().is_some());
        assert_eq!(right.length(), std::mem::size_of::<i32>());

        let ptr = right.get().map(|data| data.data.as_ptr());
        // Moving the buffer transfers the value and its length.
        left = std::mem::take(&mut right);

        assert_eq!(left.get().map(|data| data.data.as_ptr()), ptr);
        assert_eq!(left.length(), std::mem::size_of::<i32>());

        // The original object was cleared.
        assert!(right.get().is_none());
        assert_eq!(right.length(), 0);
    }

    #[test]
    fn swap() {
        let mut left = TypedBuffer::with_length(
            u32::try_from(std::mem::size_of::<i32>()).unwrap_or(0),
            make_data,
        );
        let mut right = TypedBuffer::with_length(
            u32::try_from(std::mem::size_of::<i32>() * 2).unwrap_or(0),
            make_data,
        );

        assert!(left.get().is_some());
        assert_eq!(left.length(), std::mem::size_of::<i32>());
        assert!(right.get().is_some());
        assert_eq!(right.length(), std::mem::size_of::<i32>() * 2);

        let raw_left = left.get().map(|data| data.data.as_ptr());
        let raw_right = right.get().map(|data| data.data.as_ptr());
        left.swap(&mut right);

        assert_eq!(left.get().map(|data| data.data.as_ptr()), raw_right);
        assert_eq!(left.length(), std::mem::size_of::<i32>() * 2);
        assert_eq!(right.get().map(|data| data.data.as_ptr()), raw_left);
        assert_eq!(right.length(), std::mem::size_of::<i32>());
    }
}
