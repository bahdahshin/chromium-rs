// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/base/byte_queue.h` and `.cc`, the part that the offset queue and the
//! elementary stream parser use. No crate had this class, so it is ported here.

/// `kDefaultQueueSize` of `byte_queue.cc`.
const DEFAULT_QUEUE_SIZE: usize = 1024;

/// `media::ByteQueue`: a queue of bytes. Pushed bytes go to the end, popped
/// bytes leave from the front. The data is kept in one buffer, which is moved
/// or grown when it does not fit.
#[derive(Debug)]
pub struct ByteQueue {
    /// `offset_`: where the data starts in `buffer`.
    offset: usize,
    /// `buffer_`: the storage. Its length is the capacity.
    buffer: Vec<u8>,
    /// The length of `data_`, which starts at `offset`.
    data_len: usize,
}

impl Default for ByteQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl ByteQueue {
    /// `ByteQueue()`: a queue with a buffer of `kDefaultQueueSize` bytes.
    pub fn new() -> Self {
        Self {
            offset: 0,
            buffer: vec![0; DEFAULT_QUEUE_SIZE],
            data_len: 0,
        }
    }

    /// `Reset()`: empties the queue. The buffer is kept.
    pub fn reset(&mut self) {
        self.offset = 0;
        self.data_len = 0;
    }

    /// `Push(data)`: appends `data`. Returns false when a larger buffer cannot
    /// be allocated, and the queue is unchanged then.
    ///
    /// # Panics
    ///
    /// Panics when the size of the buffer cannot be grown by a quarter more
    /// (the C++ `ValueOrDie`).
    #[must_use]
    pub fn push(&mut self, data: &[u8]) -> bool {
        debug_assert!(!data.is_empty());
        let size_needed = self.data_len + data.len();
        if size_needed > self.buffer.len() {
            let grown = self
                .buffer
                .len()
                .checked_add(self.buffer.len() / 4)
                .expect_checked("byte queue size overflows");
            let new_size = size_needed.max(grown);
            let mut new_buffer: Vec<u8> = Vec::new();
            if new_buffer.try_reserve_exact(new_size).is_err() {
                return false;
            }
            new_buffer.resize(new_size, 0);
            new_buffer[..self.data_len].copy_from_slice(self.data());
            self.buffer = new_buffer;
            self.offset = 0;
        } else if self.offset + size_needed > self.buffer.len() {
            // Move the data to the front of the buffer.
            self.buffer
                .copy_within(self.offset..self.offset + self.data_len, 0);
            self.offset = 0;
        }
        let start = self.offset + self.data_len;
        self.buffer[start..start + data.len()].copy_from_slice(data);
        self.data_len = size_needed;
        true
    }

    /// `Pop(count)`: removes `count` bytes from the front.
    ///
    /// # Panics
    ///
    /// Panics when `count` is negative or more than the data (the C++ `DCHECK`
    /// and `checked_cast`).
    pub fn pop(&mut self, count: i32) {
        let count = usize::try_from(count).expect_checked("negative pop count");
        assert!(count <= self.data_len, "pop past the end of the data");
        self.offset += count;
        self.data_len -= count;
        if self.offset == self.buffer.len() {
            debug_assert_eq!(self.data_len, 0);
            self.offset = 0;
        }
    }

    /// `Data()`: the bytes in the queue.
    pub fn data(&self) -> &[u8] {
        &self.buffer[self.offset..self.offset + self.data_len]
    }
}

/// A checked conversion that stops the program, as the C++ `CHECK` does.
pub(crate) trait ExpectChecked<T> {
    /// Returns the value, or panics with `message`.
    fn expect_checked(self, message: &str) -> T;
}

impl<T> ExpectChecked<T> for Option<T> {
    fn expect_checked(self, message: &str) -> T {
        match self {
            Some(value) => value,
            None => panic!("{message}"),
        }
    }
}

impl<T, E: std::fmt::Debug> ExpectChecked<T> for Result<T, E> {
    fn expect_checked(self, message: &str) -> T {
        match self {
            Ok(value) => value,
            Err(error) => panic!("{message}: {error:?}"),
        }
    }
}
