// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/basic_data_buffer_factory.h` and `.cc`.
//!
//! A vector-backed implementation of the data buffer traits in
//! `services_network_s6::data_buffer_factory`.

use services_network_s6::data_buffer_factory::{DataBuffer, DataBufferFactory, DataBufferList};

/// Class identifier of [`BasicDataBuffer`]. Its address is the identity.
static BASIC_DATA_BUFFER_CLASS_IDENTIFIER: u8 = 0;

/// Class identifier of [`BasicDataBufferList`]. Its address is the identity.
static BASIC_DATA_BUFFER_LIST_CLASS_IDENTIFIER: u8 = 0;

/// `DataBuffer` backed by a `Vec<u8>`.
///
/// Instances are created with [`BasicDataBufferFactory`].
pub struct BasicDataBuffer {
    buffer: Vec<u8>,
}

impl BasicDataBuffer {
    fn from_slice(data: &[u8]) -> Self {
        Self {
            buffer: data.to_vec(),
        }
    }

    fn with_size(size: u32) -> Self {
        Self {
            buffer: vec![0u8; size as usize],
        }
    }
}

impl DataBuffer for BasicDataBuffer {
    fn data(&self) -> &[u8] {
        &self.buffer
    }

    fn data_mut(&mut self) -> &mut [u8] {
        &mut self.buffer
    }

    /// Shrinks the buffer to `size` bytes.
    ///
    /// # Panics
    ///
    /// Panics if `size` is larger than the current size, as `CHECK_LE` does.
    fn shrink(&mut self, size: u32) {
        assert!(size as usize <= self.buffer.len());
        self.buffer.truncate(size as usize);
    }

    fn class_identifier(&self) -> *const () {
        std::ptr::addr_of!(BASIC_DATA_BUFFER_CLASS_IDENTIFIER).cast()
    }
}

/// `DataBufferList` backed by a `Vec` of boxed data buffers.
///
/// Instances are created with [`BasicDataBufferFactory`].
#[derive(Default)]
pub struct BasicDataBufferList {
    buffers: Vec<Box<dyn DataBuffer>>,
}

impl DataBufferList for BasicDataBufferList {
    /// Appends `buffer`.
    ///
    /// # Panics
    ///
    /// Panics if the buffer is empty, as `CHECK` does.
    fn append(&mut self, buffer: Box<dyn DataBuffer>) {
        assert!(!buffer.data().is_empty());
        self.buffers.push(buffer);
    }

    /// Returns the number of buffers.
    ///
    /// # Panics
    ///
    /// Panics if the number does not fit in a `u32`, as `base::checked_cast`
    /// does.
    fn size(&self) -> u32 {
        u32::try_from(self.buffers.len()).unwrap_or_else(|_| panic!("too many buffers"))
    }

    /// Returns the bytes of the buffer at `index`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not less than [`DataBufferList::size`], as
    /// `CHECK_LT` does.
    fn get(&self, index: u32) -> &[u8] {
        assert!(index < self.size());
        self.buffers[index as usize].data()
    }

    fn class_identifier(&self) -> *const () {
        std::ptr::addr_of!(BASIC_DATA_BUFFER_LIST_CLASS_IDENTIFIER).cast()
    }
}

/// `DataBufferFactory` for [`BasicDataBuffer`] and [`BasicDataBufferList`].
///
/// Provides a standard, vector-backed implementation for general use in tests
/// or contexts where no custom buffer backing is required.
#[derive(Clone, Copy, Debug, Default)]
pub struct BasicDataBufferFactory;

impl DataBufferFactory for BasicDataBufferFactory {
    fn create_data_buffer(&self, data: &[u8]) -> Box<dyn DataBuffer> {
        Box::new(BasicDataBuffer::from_slice(data))
    }

    fn allocate_data_buffer(&self, size: u32) -> Box<dyn DataBuffer> {
        Box::new(BasicDataBuffer::with_size(size))
    }

    fn create_data_buffer_list(&self) -> Box<dyn DataBufferList> {
        Box::new(BasicDataBufferList::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use services_network_s6::data_buffer_factory::DataBufferListIterator;

    fn factory() -> BasicDataBufferFactory {
        BasicDataBufferFactory
    }

    #[test]
    fn create_with_empty_span() {
        let buffer = factory().create_data_buffer(&[]);
        assert!(buffer.data().is_empty());
        assert_eq!(buffer.data().len(), 0);
    }

    #[test]
    fn create_with_non_empty_span() {
        let buffer = factory().create_data_buffer(&[10, 20, 30]);
        assert_eq!(buffer.data().len(), 3);
        assert_eq!(buffer.data()[0], 10);
        assert_eq!(buffer.data()[2], 30);
    }

    #[test]
    fn allocate_with_zero_size() {
        let buffer = factory().allocate_data_buffer(0);
        assert!(buffer.data().is_empty());
        assert_eq!(buffer.data().len(), 0);
    }

    #[test]
    fn allocate_with_non_zero_size() {
        let buffer = factory().allocate_data_buffer(5);
        assert_eq!(buffer.data().len(), 5);
        assert!(buffer.data().iter().all(|&byte| byte == 0));
    }

    #[test]
    fn mutable_data() {
        let mut buffer = factory().allocate_data_buffer(3);
        {
            let span = buffer.data_mut();
            span[0] = 1;
            span[1] = 2;
            span[2] = 3;
        }
        let const_span = buffer.data();
        assert_eq!(const_span[0], 1);
        assert_eq!(const_span[1], 2);
        assert_eq!(const_span[2], 3);
    }

    #[test]
    fn shrink_to_same_size() {
        let mut buffer = factory().allocate_data_buffer(10);
        buffer.shrink(10);
        assert_eq!(buffer.data().len(), 10);
    }

    #[test]
    fn shrink_to_smaller_size() {
        let mut buffer = factory().create_data_buffer(&[1, 2, 3, 4, 5]);
        buffer.shrink(3);
        assert_eq!(buffer.data().len(), 3);
        assert_eq!(buffer.data()[0], 1);
        assert_eq!(buffer.data()[2], 3);
    }

    #[test]
    fn shrink_to_zero() {
        let mut buffer = factory().allocate_data_buffer(5);
        buffer.shrink(0);
        assert!(buffer.data().is_empty());
    }

    #[test]
    fn empty_state() {
        let buffers = BasicDataBufferList::default();
        assert!(buffers.is_empty());
        assert_eq!(buffers.size(), 0);
        assert!(buffers.begin() == buffers.end());
    }

    #[test]
    fn append_single_buffer() {
        let mut buffers = BasicDataBufferList::default();
        buffers.append(factory().create_data_buffer(&[42]));
        assert!(!buffers.is_empty());
        assert_eq!(buffers.size(), 1);
        let span = buffers.get(0);
        assert_eq!(span.len(), 1);
        assert_eq!(span[0], 42);
    }

    #[test]
    fn append_multiple_buffers() {
        let mut buffers = BasicDataBufferList::default();
        buffers.append(factory().create_data_buffer(&[1, 2]));
        buffers.append(factory().create_data_buffer(&[3]));
        buffers.append(factory().create_data_buffer(&[4, 5, 6]));
        assert_eq!(buffers.size(), 3);
        assert_eq!(buffers.get(0).len(), 2);
        assert_eq!(buffers.get(0)[0], 1);
        assert_eq!(buffers.get(1).len(), 1);
        assert_eq!(buffers.get(1)[0], 3);
        assert_eq!(buffers.get(2).len(), 3);
        assert_eq!(buffers.get(2)[2], 6);
    }

    #[test]
    fn iteration() {
        let mut buffers = BasicDataBufferList::default();
        buffers.append(factory().create_data_buffer(&[10]));
        buffers.append(factory().create_data_buffer(&[20, 30]));
        let mut it = buffers.begin();
        assert!(it != buffers.end());
        assert_eq!(it.current().len(), 1);
        assert_eq!(it.current()[0], 10);
        it.advance();
        assert!(it != buffers.end());
        assert_eq!(it.current().len(), 2);
        assert_eq!(it.current()[0], 20);
        assert_eq!(it.current()[1], 30);
        let prev = it.clone();
        it.advance();
        assert_eq!(prev.current().len(), 2);
        assert!(it == buffers.end());
    }

    #[test]
    fn iterator_copy_and_assign() {
        let mut buffers = BasicDataBufferList::default();
        buffers.append(factory().create_data_buffer(&[99]));
        let it1 = buffers.begin();
        let it2 = it1.clone();
        assert!(it1 == it2);
        let mut it3 = buffers.end();
        assert!(it1 != it3);
        it3 = it1.clone();
        assert!(it1 == it3);
    }

    #[test]
    #[should_panic]
    fn shrink_larger_than_current_size() {
        let mut buffer = factory().allocate_data_buffer(5);
        buffer.shrink(10);
    }

    #[test]
    #[should_panic]
    fn append_empty_buffer() {
        let mut buffers = BasicDataBufferList::default();
        buffers.append(factory().create_data_buffer(&[]));
    }

    #[test]
    #[should_panic]
    fn iterator_dereference_at_end() {
        let buffers = BasicDataBufferList::default();
        let it: DataBufferListIterator<'_, BasicDataBufferList> = buffers.end();
        let _ = it.current();
    }

    #[test]
    fn class_identifiers_are_distinct_and_stable() {
        let buffer = factory().allocate_data_buffer(1);
        let list = BasicDataBufferList::default();
        assert_ne!(buffer.class_identifier(), list.class_identifier());
        assert_eq!(buffer.class_identifier(), buffer.class_identifier());
    }
}
