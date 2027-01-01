// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/data_buffer.h`: a buffer of bytes with a timestamp and a
//! duration, or an end of stream marker.
//!
//! The C++ class is reference counted (`scoped_refptr<DataBuffer>`). This port
//! is a plain value: its methods that change the buffer take `&mut self`, and
//! callers that share a buffer wrap it in `Rc` or `Arc`.

use chromium_base::time::TimeDelta;

/// `DataBuffer::DataBufferType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataBufferType {
    /// A buffer with data.
    Normal,
    /// The end of the stream: no data, no timestamp.
    EndOfStream,
}

/// `media::DataBuffer`.
///
/// Most accessors panic on an end of stream buffer, as the C++ `CHECK`s do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataBuffer {
    timestamp: TimeDelta,
    duration: TimeDelta,
    /// The storage. Its length is the capacity.
    data: Vec<u8>,
    /// The number of valid bytes at the start of `data`.
    size: usize,
    is_end_of_stream: bool,
}

impl DataBuffer {
    /// Constructs an empty buffer with a capacity of `capacity` bytes. The
    /// bytes are zero, where C++ leaves them uninitialized.
    pub fn new(capacity: usize) -> Self {
        Self {
            timestamp: TimeDelta::ZERO,
            duration: TimeDelta::ZERO,
            data: vec![0; capacity],
            size: 0,
            is_end_of_stream: false,
        }
    }

    /// Constructs a filled buffer that keeps `buffer`, with a size of
    /// `buffer.len()`.
    ///
    /// # Panics
    ///
    /// Panics if `buffer` is empty (a C++ `CHECK` on its data pointer).
    pub fn from_array(buffer: Vec<u8>) -> Self {
        assert!(!buffer.is_empty(), "CHECK(data_.data())");
        let size = buffer.len();
        Self {
            timestamp: TimeDelta::ZERO,
            duration: TimeDelta::ZERO,
            data: buffer,
            size,
            is_end_of_stream: false,
        }
    }

    /// `DataBuffer::CopyFrom`: a buffer with a copy of `data`.
    ///
    /// # Panics
    ///
    /// Panics if `data` is empty (a C++ `CHECK`).
    pub fn copy_from(data: &[u8]) -> Self {
        assert!(!data.is_empty(), "CHECK(!data.empty())");
        Self {
            timestamp: TimeDelta::ZERO,
            duration: TimeDelta::ZERO,
            data: data.to_vec(),
            size: data.len(),
            is_end_of_stream: false,
        }
    }

    /// `DataBuffer::CreateEOSBuffer`: a buffer that marks the end of the
    /// stream.
    pub fn create_eos_buffer() -> Self {
        Self {
            timestamp: TimeDelta::ZERO,
            duration: TimeDelta::ZERO,
            data: Vec::new(),
            size: 0,
            is_end_of_stream: true,
        }
    }

    /// Creates a buffer of the given type, as the C++ private constructor
    /// taking a `DataBufferType` does.
    pub fn with_type(data_buffer_type: DataBufferType) -> Self {
        match data_buffer_type {
            DataBufferType::Normal => Self::new(0),
            DataBufferType::EndOfStream => Self::create_eos_buffer(),
        }
    }

    /// Fills the buffer with zeros.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer.
    pub fn fill_with_zeroes(&mut self) {
        self.check_not_end_of_stream();
        self.data.fill(0);
    }

    /// The timestamp, which is zero until it is set.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer.
    pub fn timestamp(&self) -> TimeDelta {
        self.check_not_end_of_stream();
        self.timestamp
    }

    /// Sets the timestamp.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer.
    pub fn set_timestamp(&mut self, timestamp: TimeDelta) {
        self.check_not_end_of_stream();
        self.timestamp = timestamp;
    }

    /// The duration, which is zero until it is set.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer.
    pub fn duration(&self) -> TimeDelta {
        self.check_not_end_of_stream();
        self.duration
    }

    /// Sets the duration.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer.
    pub fn set_duration(&mut self, duration: TimeDelta) {
        self.check_not_end_of_stream();
        self.duration = duration;
    }

    /// The capacity of the buffer, set at construction.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer.
    pub fn capacity(&self) -> usize {
        self.check_not_end_of_stream();
        self.data.len()
    }

    /// Adds `data` after the valid bytes, and updates the size. The caller
    /// makes sure there is room for it.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer, or if `data` does not fit in the
    /// free space.
    pub fn append(&mut self, data: &[u8]) {
        self.check_not_end_of_stream();
        let start = self.size;
        let end = start.checked_add(data.len());
        let Some(target) = end.and_then(|end| self.data.get_mut(start..end)) else {
            panic!("append: the data does not fit in the free space");
        };
        target.copy_from_slice(data);
        self.size += data.len();
    }

    /// The valid bytes of the buffer.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer.
    pub fn data(&self) -> &[u8] {
        self.check_not_end_of_stream();
        self.data.get(..self.size).unwrap_or(&[])
    }

    /// All the bytes of the buffer, including the ones that are not valid yet.
    /// Take care to write before reading the uninitialized part.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer.
    pub fn writable_data(&mut self) -> &mut [u8] {
        self.check_not_end_of_stream();
        &mut self.data
    }

    /// The number of valid bytes.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer.
    pub fn size(&self) -> usize {
        self.check_not_end_of_stream();
        self.size
    }

    /// Sets the number of valid bytes. It may not be more than the capacity.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer, or if `size` is more than the
    /// capacity (a C++ `CHECK_LE`).
    pub fn set_size(&mut self, size: usize) {
        self.check_not_end_of_stream();
        assert!(size <= self.data.len(), "CHECK_LE(size, data.size())");
        self.size = size;
    }

    /// True for the end of stream buffer.
    pub fn end_of_stream(&self) -> bool {
        self.is_end_of_stream
    }

    fn check_not_end_of_stream(&self) {
        assert!(!self.is_end_of_stream, "CHECK(!end_of_stream())");
    }
}

#[cfg(test)]
#[path = "data_buffer_tests.rs"]
mod tests;
