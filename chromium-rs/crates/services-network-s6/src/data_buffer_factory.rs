// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/data_buffer_factory.{h,cc}`.
//!
//! The interfaces only. `DataBuffer`, `DataBufferList` and `DataBufferFactory`
//! are implemented by the embedder (in C++ by Blink). This crate holds the
//! iterator over a list.

use std::sync::Arc;

/// `network::DataBuffer`: a byte buffer that owns its memory.
pub trait DataBuffer {
    /// `data() const`: the contents of the buffer.
    fn data(&self) -> &[u8];

    /// `data()`: the contents of the buffer, for writing.
    fn data_mut(&mut self) -> &mut [u8];

    /// `Shrink`: shrinks the buffer to `size` bytes. `size` must be at most the
    /// current size. Callers must keep to that rule.
    fn shrink(&mut self, size: u32);

    /// `GetClassIdentifier`: a value that identifies the implementation class,
    /// for downcasting without RTTI.
    fn class_identifier(&self) -> *const ();
}

/// `network::DataBufferList`: a collection of `DataBuffer`s.
pub trait DataBufferList {
    /// `Append`. `buffer` is never null in Rust. Implementations must
    /// reject an empty buffer, as the C++ CHECK-fails on it.
    fn append(&mut self, buffer: Box<dyn DataBuffer>);

    /// `empty()`: whether the collection has no buffers.
    fn is_empty(&self) -> bool {
        self.size() == 0
    }

    /// `size()`: the number of buffers.
    fn size(&self) -> u32;

    /// `Get`: the data of the buffer at `index`, which must be less than
    /// `size()`.
    fn get(&self, index: u32) -> &[u8];

    /// `GetClassIdentifier`.
    fn class_identifier(&self) -> *const ();

    /// `begin()`: an iterator at the first buffer.
    fn begin(&self) -> DataBufferListIterator<'_, Self>
    where
        Self: Sized,
    {
        DataBufferListIterator {
            data_buffer_list: Some(self),
            index: 0,
        }
    }

    /// `end()`: an iterator past the last buffer.
    fn end(&self) -> DataBufferListIterator<'_, Self>
    where
        Self: Sized,
    {
        DataBufferListIterator {
            data_buffer_list: Some(self),
            index: self.size(),
        }
    }
}

/// `network::DataBufferList::Iterator`: a forward iterator over the data of
/// each buffer of a list.
pub struct DataBufferListIterator<'a, L: DataBufferList + ?Sized> {
    data_buffer_list: Option<&'a L>,
    index: u32,
}

impl<L: DataBufferList + ?Sized> Default for DataBufferListIterator<'_, L> {
    /// `Iterator()`: an iterator with no list.
    fn default() -> Self {
        Self {
            data_buffer_list: None,
            index: 0,
        }
    }
}

impl<L: DataBufferList + ?Sized> Clone for DataBufferListIterator<'_, L> {
    fn clone(&self) -> Self {
        Self {
            data_buffer_list: self.data_buffer_list,
            index: self.index,
        }
    }
}

impl<L: DataBufferList + ?Sized> PartialEq for DataBufferListIterator<'_, L> {
    /// `operator==`: the same list and the same index.
    fn eq(&self, other: &Self) -> bool {
        let same_list = match (self.data_buffer_list, other.data_buffer_list) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                std::ptr::eq(a as *const L as *const u8, b as *const L as *const u8)
            }
            _ => false,
        };
        same_list && self.index == other.index
    }
}

impl<L: DataBufferList + ?Sized> Eq for DataBufferListIterator<'_, L> {}

impl<'a, L: DataBufferList + ?Sized> DataBufferListIterator<'a, L> {
    /// `operator++`: moves to the next buffer. An iterator that is at the end
    /// stays there, and so does one with no list.
    pub fn advance(&mut self) {
        if let Some(list) = self.data_buffer_list {
            if self.index < list.size() {
                self.index += 1;
            }
        }
    }

    /// `operator*`: the data of the buffer under the iterator.
    ///
    /// # Panics
    ///
    /// Panics if the iterator has no list or is at the end. The C++ CHECKs
    /// both.
    pub fn current(&self) -> &'a [u8] {
        let list = match self.data_buffer_list {
            Some(list) => list,
            None => panic!("DataBufferList::Iterator has no list"),
        };
        assert!(
            self.index < list.size(),
            "DataBufferList::Iterator is at the end"
        );
        list.get(self.index)
    }
}

/// `network::DataBufferFactory`: creates buffers and lists. Strictly for the
/// Renderer-Accessible HTTP Cache, as in the C++.
pub trait DataBufferFactory {
    /// `CreateDataBuffer`: a buffer with a copy of `data`.
    fn create_data_buffer(&self, data: &[u8]) -> Box<dyn DataBuffer>;

    /// `AllocateDataBuffer`: a buffer of `size` bytes.
    fn allocate_data_buffer(&self, size: u32) -> Box<dyn DataBuffer>;

    /// `CreateDataBufferList`: an empty list.
    fn create_data_buffer_list(&self) -> Box<dyn DataBufferList>;
}

/// A shared factory, as the C++ `scoped_refptr<DataBufferFactory>`.
pub type SharedDataBufferFactory = Arc<dyn DataBufferFactory>;
